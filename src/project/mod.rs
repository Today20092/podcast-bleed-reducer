//! The durable session aggregate: sources, human decisions and current-result identity.
mod constraints;
mod persistence;
mod recovery;
mod references;

pub use constraints::{
    BoundProtection, EnvelopePoint, GainConstraints, GainEditDraft, GainPointDrag,
    GainRegionAction, ManualGainEdit, ManualInterpolation, Protection,
};
pub use references::{ReferenceLabel, ReferenceReadiness, SpeakerMapping, reference_readiness};

use crate::legacy::{CalibrationExample, CalibrationKind, OwnershipSettings};
use crate::{AutomixParameters, SourceMetadata, SourceStamp, TICKS_PER_SECOND, TimeRange};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

pub const PROJECT_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum WorkflowStep {
    #[default]
    Import,
    Validate,
    Process,
    Review,
    Export,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RenderState {
    None,
    Current { identity: PathBuf },
    Stale,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ReviewState {
    Unreviewed,
    Reviewed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TrackId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SpeakerId(pub u64);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SourceIdentity {
    pub track_id: TrackId,
    pub speaker_id: SpeakerId,
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub fingerprint: String,
    pub metadata: SourceMetadata,
    #[serde(skip, default)]
    pub available: bool,
    #[serde(skip)]
    loaded_stamp: Option<SourceStamp>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceBinding {
    pub track: TrackId,
    pub fingerprint: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisRecipe {
    pub decoder: String,
    pub resampler: String,
    pub feature_recipe: String,
    pub model_sha256: Option<String>,
    pub runtime_sha256: Option<String>,
    pub mix_recipe: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResultState {
    None,
    Current { identity: String },
    Stale { identity: String },
}

const UNDO_LIMIT: usize = 100;

/// Undo and redo snapshots of one kind of decision. Runtime only: projects never save it.
/// Entries are shared, so a rollback or worker copy of the Project never copies their contents.
#[derive(Clone, Debug)]
struct UndoStack<T> {
    undo: VecDeque<Arc<T>>,
    redo: VecDeque<Arc<T>>,
}
impl<T> Default for UndoStack<T> {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: VecDeque::new(),
        }
    }
}
impl<T: Clone> UndoStack<T> {
    /// Remember the value a new edit replaces; redo is no longer reachable.
    fn record(&mut self, previous: T) {
        if self.undo.len() == UNDO_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(Arc::new(previous));
        self.redo.clear();
    }
    /// The value an undo (or redo) would restore, so callers can refuse a stale one.
    fn next(&self, redo: bool) -> Option<&T> {
        if redo { &self.redo } else { &self.undo }
            .back()
            .map(Arc::as_ref)
    }
    /// Take the value to restore and keep `current` reachable in the other direction.
    fn step(&mut self, redo: bool, current: T) -> Option<T> {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let restored = from.pop_back()?;
        to.push_back(Arc::new(current));
        Some(Arc::unwrap_or_clone(restored))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    schema_version: u32,
    ticks_per_second: u64,
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    deferred_save: bool,
    /// Present in the window's Project: edits reach the recovery file without blocking.
    #[serde(skip)]
    recovery: Option<Arc<recovery::RecoveryWriter>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    named_destination: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recovery_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    named_snapshot: Option<String>,
    #[serde(skip)]
    unsaved_changes: bool,
    #[serde(skip)]
    save_warning: Option<String>,
    pub sources: Vec<SourceIdentity>,
    #[serde(default)]
    supplied_alignment: bool,
    #[serde(default, rename = "nemotron_enabled", skip_serializing)]
    legacy_native_analysis: bool,
    references: Vec<ReferenceLabel>,
    #[serde(default)]
    next_reference_id: u64,
    #[serde(skip)]
    reference_history: UndoStack<Vec<ReferenceLabel>>,
    #[serde(skip)]
    gain_history: UndoStack<GainConstraints>,
    #[serde(skip)]
    sound_history: UndoStack<AutomixParameters>,
    manual_edits: Vec<ManualGainEdit>,
    bound_protections: Vec<BoundProtection>,
    pending_rebind: Vec<TrackId>,
    parameters: AutomixParameters,
    ownership_enabled: bool,
    #[serde(skip)]
    ownership: OwnershipSettings,
    #[serde(skip)]
    protections: Vec<Protection>,
    #[serde(skip)]
    runtime_order: Vec<TrackId>,
    #[serde(skip)]
    calibration_notice: Option<String>,
    review_states: BTreeMap<String, ReviewState>,
    analysis_recipe: Option<AnalysisRecipe>,
    result: ResultState,
    render: RenderState,
    last_render: Option<PathBuf>,
    render_sources: Vec<SourceBinding>,
    #[serde(default)]
    render_record: Option<crate::delivery::RenderRecord>,
    step: WorkflowStep,
    #[serde(default)]
    export_encoding: crate::ExportEncoding,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn io_error(error: crate::RenderBlocker) -> io::Error {
    invalid(error.to_string())
}
fn all_current(current: &[(TrackId, &str)], bindings: &[SourceBinding]) -> bool {
    bindings
        .iter()
        .all(|b| current.contains(&(b.track, b.fingerprint.as_str())))
}
fn valid_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Project {
    pub fn create(path: impl Into<PathBuf>, paths: Vec<PathBuf>) -> io::Result<Self> {
        Self::create_from_sources(
            path,
            paths.into_iter().map(crate::AudioSource::mono).collect(),
        )
    }

    pub fn create_from_sources(
        path: impl Into<PathBuf>,
        inputs: Vec<crate::AudioSource>,
    ) -> io::Result<Self> {
        let sources = SourceIdentity::read_all(inputs, 1)?;
        Self::create_identities(path.into(), sources, false)
    }

    fn create_identities(
        path: PathBuf,
        sources: Vec<SourceIdentity>,
        deferred_save: bool,
    ) -> io::Result<Self> {
        let mut project = Self {
            schema_version: PROJECT_SCHEMA_VERSION,
            ticks_per_second: TICKS_PER_SECOND,
            recovery_path: Some(path.clone()),
            path,
            deferred_save,
            recovery: None,
            named_destination: None,
            named_snapshot: None,
            unsaved_changes: true,
            save_warning: None,
            sources,
            supplied_alignment: false,
            export_encoding: crate::ExportEncoding::default(),
            legacy_native_analysis: false,
            references: vec![],
            next_reference_id: 1,
            reference_history: UndoStack::default(),
            gain_history: UndoStack::default(),
            sound_history: UndoStack::default(),
            manual_edits: vec![],
            bound_protections: vec![],
            pending_rebind: vec![],
            parameters: AutomixParameters::default(),
            ownership_enabled: true,
            ownership: OwnershipSettings::default(),
            protections: vec![],
            runtime_order: vec![],
            calibration_notice: None,
            review_states: BTreeMap::new(),
            analysis_recipe: None,
            result: ResultState::None,
            render: RenderState::None,
            last_render: None,
            render_sources: vec![],
            render_record: None,
            step: WorkflowStep::Validate,
        };
        project.rebuild_runtime()?;
        project.save()?;
        Ok(project)
    }

    fn transaction(&mut self, change: impl FnOnce(&mut Self) -> io::Result<()>) -> io::Result<()> {
        let mut next = self.clone();
        change(&mut next)?;
        next.validate_contract()?;
        next.rebuild_runtime()?;
        next.unsaved_changes =
            next.named_snapshot.is_none() || Some(next.content_identity()?) != next.named_snapshot;
        next.save_validated()?;
        *self = next;
        Ok(())
    }

    fn source(&self, id: TrackId) -> io::Result<&SourceIdentity> {
        self.sources
            .iter()
            .find(|s| s.track_id == id)
            .ok_or_else(|| invalid("Unknown track ID."))
    }
    fn bindings(&self) -> Vec<SourceBinding> {
        self.sources
            .iter()
            .map(|s| SourceBinding {
                track: s.track_id,
                fingerprint: s.fingerprint.clone(),
            })
            .collect()
    }
    fn binding_current(&self, binding: &SourceBinding) -> bool {
        self.source(binding.track).is_ok_and(|s| {
            s.available
                && s.fingerprint == binding.fingerprint
                && !self.pending_rebind.contains(&s.track_id)
                && s.stamp_is_current()
        })
    }
    /// Tracks `binding_current` would accept now, reading each source's stamp once.
    fn current_tracks(&self) -> Vec<(TrackId, &str)> {
        self.sources
            .iter()
            .filter(|s| {
                s.available && !self.pending_rebind.contains(&s.track_id) && s.stamp_is_current()
            })
            .map(|s| (s.track_id, s.fingerprint.as_str()))
            .collect()
    }
    fn validate_bindings(&self, bindings: &[SourceBinding], range: TimeRange) -> io::Result<()> {
        TimeRange::new(range.start, range.end).map_err(io_error)?;
        if bindings.is_empty()
            || bindings
                .iter()
                .map(|b| b.track)
                .collect::<HashSet<_>>()
                .len()
                != bindings.len()
        {
            return Err(invalid("Source bindings must be nonempty and unique."));
        }
        for binding in bindings {
            let source = self.source(binding.track)?;
            if !valid_hash(&binding.fingerprint) {
                return Err(invalid("Malformed source fingerprint."));
            }
            // Changed-source records are kept dormant until review; their old bounds can
            // exceed replacement audio. Explicit rebinding must validate the new bounds.
            if source.fingerprint == binding.fingerprint
                && range.end > source.metadata.grid.duration().map_err(io_error)?
            {
                return Err(invalid("Human decision is outside its bound source."));
            }
        }
        Ok(())
    }

    fn validate_contract(&self) -> io::Result<()> {
        if self.schema_version != PROJECT_SCHEMA_VERSION
            || self.ticks_per_second != TICKS_PER_SECOND
        {
            return Err(invalid(
                "Unsupported project schema or timebase. Start a fresh project.",
            ));
        }
        if self.sources.is_empty() || self.sources.len() > 8 {
            return Err(invalid("A session requires one to eight tracks."));
        }
        let mut tracks = HashSet::new();
        let mut speakers = HashSet::new();
        let mut audio_sources = HashSet::new();
        for source in &self.sources {
            if source.track_id.0 == 0
                || source.speaker_id.0 == 0
                || !tracks.insert(source.track_id)
                || !speakers.insert(source.speaker_id)
            {
                return Err(invalid(
                    "Track and speaker IDs must be nonzero and one-to-one.",
                ));
            }
            if !valid_hash(&source.fingerprint)
                || source.metadata.channels != 1
                || source.metadata.grid.frame_count == 0
            {
                return Err(invalid(
                    "Source identity must describe nonempty mono audio.",
                ));
            }
            source.metadata.grid.duration().map_err(io_error)?;
            if source.channel.is_some() && !audio_sources.insert((&source.path, source.channel)) {
                return Err(invalid("A source channel may only be imported once."));
            }
            if source.name.as_ref().is_some_and(|name| {
                name.trim().is_empty() || name.len() > 256 || name.chars().any(char::is_control)
            }) {
                return Err(invalid(
                    "Track names require 1 to 256 bytes without control characters.",
                ));
            }
        }
        if self.pending_rebind.iter().any(|id| !tracks.contains(id))
            || self.pending_rebind.iter().collect::<HashSet<_>>().len() != self.pending_rebind.len()
        {
            return Err(invalid("Invalid pending source review IDs."));
        }
        if self
            .render_sources
            .iter()
            .any(|binding| !tracks.contains(&binding.track) || !valid_hash(&binding.fingerprint))
            || self
                .render_sources
                .iter()
                .map(|binding| binding.track)
                .collect::<HashSet<_>>()
                .len()
                != self.render_sources.len()
            || (matches!(self.render, RenderState::Current { .. })
                && self.render_sources.len() != self.sources.len())
        {
            return Err(invalid("Render identity has invalid source bindings."));
        }
        self.parameters.validate().map_err(io_error)?;
        self.validate_references()?;
        self.validate_constraints(&self.manual_edits, &self.bound_protections)?;
        if let Some(recipe) = &self.analysis_recipe
            && (recipe.decoder.is_empty()
                || recipe.resampler.is_empty()
                || recipe.feature_recipe.is_empty()
                || recipe.mix_recipe.is_empty()
                || recipe.model_sha256.as_ref().is_some_and(|h| !valid_hash(h))
                || recipe
                    .runtime_sha256
                    .as_ref()
                    .is_some_and(|h| !valid_hash(h)))
        {
            return Err(invalid("Invalid analysis recipe provenance."));
        }
        if matches!(&self.result, ResultState::Current{identity}|ResultState::Stale{identity} if identity.is_empty())
        {
            return Err(invalid("Result identity cannot be empty."));
        }
        Ok(())
    }

    fn rebuild_runtime(&mut self) -> io::Result<()> {
        self.runtime_order = self.sources.iter().map(|s| s.track_id).collect();
        let current = self.current_tracks();
        let protections = self
            .bound_protections
            .iter()
            .filter(|p| all_current(&current, &p.sources))
            .flat_map(|p| {
                let tracks: Vec<_> = if p.track.is_none() && p.sources.len() == self.sources.len() {
                    vec![None]
                } else {
                    p.sources
                        .iter()
                        .filter(|binding| p.track.is_none_or(|id| id == binding.track))
                        .map(|binding| {
                            self.sources
                                .iter()
                                .position(|source| source.track_id == binding.track)
                        })
                        .collect()
                };
                tracks.into_iter().map(|track| Protection {
                    track,
                    start: p.range.start,
                    end: p.range.end,
                })
            })
            .collect();
        let ready = self.sources.iter().all(|s| s.available) && self.pending_rebind.is_empty();
        let mut examples = vec![];
        if ready {
            for label in &self.references {
                if label.sources.len() != self.sources.len()
                    || !all_current(&current, &label.sources)
                {
                    continue;
                }
                if label.active_speakers.is_empty() {
                    for (track, source) in self.sources.iter().enumerate() {
                        if label.reference_track.is_none_or(|id| id == source.track_id) {
                            examples.push(CalibrationExample {
                                kind: CalibrationKind::RoomTone,
                                track,
                                start: label.range.start,
                                end: label.range.end,
                            });
                        }
                    }
                } else if label.active_speakers.len() == 1 {
                    let track = self
                        .sources
                        .iter()
                        .position(|s| s.speaker_id == label.active_speakers[0])
                        .ok_or_else(|| invalid("Unknown speaker."))?;
                    examples.push(CalibrationExample {
                        kind: CalibrationKind::SoloSpeech,
                        track,
                        start: label.range.start,
                        end: label.range.end,
                    });
                }
            }
        }
        self.protections = protections;
        self.ownership = OwnershipSettings {
            enabled: self.ownership_enabled,
            examples,
            sources: self
                .sources
                .iter()
                .filter_map(|s| s.loaded_stamp.clone())
                .collect(),
        };
        Ok(())
    }

    fn invalidate(&mut self, reason: &str) {
        self.calibration_notice = Some(reason.into());
        self.render = RenderState::Stale;
        if let ResultState::Current { identity } = &self.result {
            self.result = ResultState::Stale {
                identity: identity.clone(),
            };
        }
    }

    pub fn source_paths(&self) -> Vec<PathBuf> {
        self.sources.iter().map(|s| s.path.clone()).collect()
    }
    pub fn audio_sources(&self) -> Vec<crate::AudioSource> {
        self.sources
            .iter()
            .map(SourceIdentity::audio_source)
            .collect()
    }

    pub(crate) fn source_stamps(&self) -> Result<Vec<SourceStamp>, crate::RenderBlocker> {
        self.sources
            .iter()
            .map(|s| SourceStamp::read_source(&s.audio_source()))
            .collect()
    }

    pub fn rename_track(&mut self, index: usize, name: String) -> io::Result<()> {
        let name = name.trim().to_owned();
        if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
            return Err(invalid(
                "Track names require 1 to 256 bytes without control characters.",
            ));
        }
        self.transaction(|next| {
            next.sources
                .get_mut(index)
                .ok_or_else(|| invalid("Unknown source track."))?
                .name = Some(name);
            next.invalidate("Track name changed; Analyze before final export.");
            Ok(())
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn export_encoding(&self) -> crate::ExportEncoding {
        self.export_encoding
    }

    pub fn set_export_encoding(&mut self, encoding: crate::ExportEncoding) -> io::Result<()> {
        self.transaction(|next| {
            next.export_encoding = encoding;
            Ok(())
        })
    }

    pub(crate) fn sound_identity(&self) -> io::Result<String> {
        let data = serde_json::to_vec(&(
            crate::effective_envelope::EFFECTIVE_ENVELOPE_RECIPE,
            &self.sources,
            self.supplied_alignment,
            &self.references,
            self.gain_constraints(),
            self.parameters,
            &self.analysis_recipe,
            &self.result,
        ))
        .map_err(invalid_json)?;
        Ok(crate::storage::sha256_hex(data))
    }
    pub(crate) fn delivery_identity(&self) -> io::Result<String> {
        Ok(crate::storage::sha256_hex(
            serde_json::to_vec(&(
                self.sound_identity()?,
                &self.render,
                &self.render_record,
                self.export_encoding,
            ))
            .map_err(invalid_json)?,
        ))
    }
    pub(crate) fn render_record(&self) -> Option<&crate::delivery::RenderRecord> {
        self.render_record.as_ref()
    }
    pub(crate) fn install_render_record(
        &mut self,
        record: crate::delivery::RenderRecord,
    ) -> io::Result<()> {
        self.transaction(|next| {
            if !record.snapshot.matches(next) {
                return Err(invalid("Render snapshot is no longer current."));
            }
            next.render = RenderState::Current {
                identity: record.report.clone(),
            };
            next.last_render = Some(record.report.clone());
            next.render_sources = next.bindings();
            next.render_record = Some(record);
            next.step = WorkflowStep::Review;
            Ok(())
        })
    }
    pub fn step(&self) -> WorkflowStep {
        self.step
    }
    pub fn parameters(&self) -> AutomixParameters {
        self.parameters
    }
    pub fn ownership_settings(&self) -> &OwnershipSettings {
        &self.ownership
    }
    pub fn calibration_notice(&self) -> Option<&str> {
        self.calibration_notice.as_deref()
    }
    pub fn pending_source_reviews(&self) -> &[TrackId] {
        &self.pending_rebind
    }
    pub fn result(&self) -> &ResultState {
        &self.result
    }
    pub fn analysis_recipe(&self) -> Option<&AnalysisRecipe> {
        self.analysis_recipe.as_ref()
    }

    pub fn supplied_alignment(&self) -> bool {
        self.supplied_alignment
    }

    pub fn set_supplied_alignment(&mut self, declared: bool) -> io::Result<()> {
        self.transaction(|next| {
            if next.supplied_alignment != declared {
                next.supplied_alignment = declared;
                next.invalidate("Supplied alignment declaration changed; verify the synchronized source timeline.");
            }
            Ok(())
        })
    }

    pub fn require_alignment(&self) -> io::Result<()> {
        crate::audio_io::validate_source_metadata(
            &self
                .sources
                .iter()
                .map(|source| source.metadata)
                .collect::<Vec<_>>(),
        )
        .and_then(|validation| {
            validation.require_alignment(
                self.supplied_alignment
                    || self
                        .sources
                        .iter()
                        .all(|s| s.channel.is_some() && s.path == self.sources[0].path),
            )
        })
        .map_err(io_error)
    }
    pub fn review_states(&self) -> &BTreeMap<String, ReviewState> {
        &self.review_states
    }
    pub fn render(&self) -> &RenderState {
        static STALE: RenderState = RenderState::Stale;
        if matches!(self.render, RenderState::Current { .. }) && !self.render_bindings_current() {
            &STALE
        } else {
            &self.render
        }
    }
    pub fn review_identity(&self) -> Option<&Path> {
        self.render_bindings_current()
            .then_some(self.last_render.as_deref())
            .flatten()
    }

    fn render_bindings_current(&self) -> bool {
        if self
            .render_record
            .as_ref()
            .is_some_and(|record| !record.snapshot.matches(self))
        {
            return false;
        }
        self.render_sources
            .iter()
            .map(|b| b.track)
            .eq(self.sources.iter().map(|s| s.track_id))
            && all_current(&self.current_tracks(), &self.render_sources)
    }

    /// Strong validation at source loading, Analyze and final delivery boundaries;
    /// interactive edits use stamps instead of hashing a recording on each drag.
    pub fn validate_sources(&self) -> io::Result<()> {
        self.validate_sources_cancellable(None)
    }

    pub fn validate_sources_cancellable(
        &self,
        cancelled: Option<&std::sync::atomic::AtomicBool>,
    ) -> io::Result<()> {
        if !self.pending_rebind.is_empty() {
            return Err(invalid(
                "Review and rebind changed sources before analysis or export.",
            ));
        }
        let inputs = self.audio_sources();
        let mut current = true;
        for (source, fingerprint) in self
            .sources
            .iter()
            .zip(crate::AudioSource::fingerprints(&inputs, cancelled))
        {
            current &= source.available && fingerprint? == source.fingerprint;
        }
        // Metadata of compressed audio needs a full decode, so tracks run together.
        if !current
            || crate::parallel::try_map(&inputs, |source| source.metadata(cancelled))
                .map_err(io_error)?
                .iter()
                .ne(self.sources.iter().map(|source| &source.metadata))
        {
            return Err(invalid(
                "Source audio changed; relink and review its bound decisions.",
            ));
        }
        Ok(())
    }

    pub fn set_ownership_settings(&mut self, settings: OwnershipSettings) -> io::Result<()> {
        if !settings.examples.is_empty() {
            let stamps = self
                .sources
                .iter()
                .map(|s| SourceStamp::read_source(&s.audio_source()).map_err(io_error))
                .collect::<io::Result<Vec<_>>>()?;
            if settings.sources != stamps
                || self
                    .sources
                    .iter()
                    .zip(&stamps)
                    .any(|(s, stamp)| !s.available || s.loaded_stamp.as_ref() != Some(stamp))
                || !self.pending_rebind.is_empty()
            {
                return Err(invalid(
                    "Sources changed; relink and review before adding references.",
                ));
            }
        }
        let mut references = vec![];
        for (index, example) in settings.examples.iter().enumerate() {
            let source = self
                .sources
                .get(example.track)
                .ok_or_else(|| invalid("Unknown calibration track."))?;
            references.push(ReferenceLabel {
                id: index as u64 + 1,
                range: TimeRange::new(example.start, example.end).map_err(io_error)?,
                active_speakers: if example.kind == CalibrationKind::SoloSpeech {
                    vec![source.speaker_id]
                } else {
                    vec![]
                },
                sources: self.bindings(),
                reference_track: Some(source.track_id),
            });
        }
        self.transaction(|next| {
            next.references = references;
            next.ownership_enabled = settings.enabled;
            next.invalidate("Reference labels changed; Analyze is required.");
            Ok(())
        })
    }
    pub(crate) fn validate_interactive_sources(&self) -> io::Result<()> {
        if self.current_tracks().len() != self.sources.len() {
            return Err(invalid(
                "Sources changed; relink and review before applying envelopes.",
            ));
        }
        Ok(())
    }
    pub fn mark_validated(&mut self) -> io::Result<()> {
        self.transaction(|next| {
            next.step = WorkflowStep::Process;
            Ok(())
        })
    }
    pub fn set_parameters(&mut self, parameters: AutomixParameters) -> io::Result<()> {
        crate::SoundSettings::from(parameters).validate()?;
        if self.parameters == parameters {
            return Ok(());
        }
        self.transaction(|next| {
            next.sound_history.record(next.parameters);
            next.parameters = parameters;
            next.render = RenderState::Stale;
            Ok(())
        })
    }
    pub fn apply_sound(&mut self, sound: crate::SoundSettings) -> io::Result<bool> {
        sound.validate()?;
        let parameters = sound.apply_to(self.parameters);
        let changed = parameters != self.parameters;
        self.set_parameters(parameters)?;
        Ok(changed)
    }
    pub fn can_undo_sound(&self) -> bool {
        self.sound_history.next(false).is_some()
    }
    pub fn can_redo_sound(&self) -> bool {
        self.sound_history.next(true).is_some()
    }
    pub fn undo_sound(&mut self) -> io::Result<()> {
        self.restore_sound(false)
    }
    pub fn redo_sound(&mut self) -> io::Result<()> {
        self.restore_sound(true)
    }
    fn restore_sound(&mut self, redo: bool) -> io::Result<()> {
        self.transaction(|next| {
            if let Some(parameters) = next.sound_history.step(redo, next.parameters) {
                next.parameters = parameters;
                next.render = RenderState::Stale;
            }
            Ok(())
        })
    }
    pub fn mark_render_stale(&mut self) -> io::Result<()> {
        self.transaction(|next| {
            next.render = RenderState::Stale;
            Ok(())
        })
    }
    pub fn set_review_state(
        &mut self,
        warning: impl Into<String>,
        state: ReviewState,
    ) -> io::Result<()> {
        self.transaction(|next| {
            next.review_states.insert(warning.into(), state);
            Ok(())
        })
    }
    pub fn mark_render_current(&mut self, identity: impl Into<PathBuf>) -> io::Result<()> {
        self.transaction(|next| {
            if !next.pending_rebind.is_empty()
                || next
                    .sources
                    .iter()
                    .any(|s| !s.available || !s.stamp_is_current())
            {
                return Err(invalid("Sources require review before accepting a render."));
            }
            let identity = identity.into();
            next.last_render = Some(identity.clone());
            next.render = RenderState::Current { identity };
            next.render_sources = next.bindings();
            next.step = WorkflowStep::Review;
            Ok(())
        })
    }
    pub fn set_result(
        &mut self,
        result: ResultState,
        recipe: Option<AnalysisRecipe>,
    ) -> io::Result<()> {
        self.transaction(|next| {
            next.result = result;
            next.analysis_recipe = recipe;
            Ok(())
        })
    }

    pub fn relink(&mut self, index: usize, path: PathBuf) -> io::Result<()> {
        let old = self
            .sources
            .get(index)
            .ok_or_else(|| invalid("Unknown source track."))?;
        let input = crate::AudioSource {
            path,
            channel: old.channel,
            name: old.name.clone(),
        };
        let replacement = SourceIdentity {
            track_id: old.track_id,
            speaker_id: old.speaker_id,
            ..SourceIdentity::read_all(vec![input], 1)?.remove(0)
        };
        let changed =
            replacement.fingerprint != old.fingerprint || replacement.metadata != old.metadata;
        self.transaction(|next|{
            let id=replacement.track_id;next.sources[index]=replacement;
            if changed { next.supplied_alignment = false; }
            if changed && !next.pending_rebind.contains(&id){next.pending_rebind.push(id);}
            if changed {next.invalidate("Replacement audio differs; recorded decisions are dormant until explicitly reviewed and rebound.");}
            next.step=WorkflowStep::Validate;Ok(())
        })
    }
    pub fn review_and_rebind_source(&mut self, track: TrackId) -> io::Result<()> {
        let source = self.source(track)?;
        let mut current = crate::AudioSource::fingerprints(&[source.audio_source()], None);
        if !source.available || !source.matches_disk(&current.remove(0)) {
            return Err(invalid("Relink current audio before source review."));
        }
        let fingerprint = source.fingerprint.clone();
        self.transaction(|next| {
            for label in &mut next.references {
                for binding in &mut label.sources {
                    if binding.track == track {
                        binding.fingerprint = fingerprint.clone();
                    }
                }
            }
            for protection in &mut next.bound_protections {
                for binding in &mut protection.sources {
                    if binding.track == track {
                        binding.fingerprint = fingerprint.clone();
                    }
                }
            }
            for edit in &mut next.manual_edits {
                if edit.source.track == track {
                    edit.source.fingerprint = fingerprint.clone();
                }
            }
            next.pending_rebind.retain(|&id| id != track);
            next.invalidate("Source decisions rebound after explicit review; Analyze is required.");
            Ok(())
        })
    }
    pub fn reorder_tracks(&mut self, order: &[TrackId]) -> io::Result<()> {
        if order.len() != self.sources.len()
            || order.iter().collect::<HashSet<_>>().len() != order.len()
        {
            return Err(invalid("Track order must include each track once."));
        }
        let sources = order
            .iter()
            .map(|&id| self.source(id).cloned())
            .collect::<io::Result<Vec<_>>>()?;
        self.transaction(|next| {
            next.sources = sources;
            next.invalidate("Track order changed; source-bound results require regeneration.");
            Ok(())
        })
    }
    pub fn add_sources(&mut self, paths: Vec<PathBuf>) -> io::Result<()> {
        self.add_audio_sources(paths.into_iter().map(crate::AudioSource::mono).collect())
    }

    pub fn add_audio_sources(&mut self, inputs: Vec<crate::AudioSource>) -> io::Result<()> {
        let first = self
            .sources
            .iter()
            .map(|s| s.track_id.0.max(s.speaker_id.0))
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| invalid("Track ID overflow."))?;
        let sources = SourceIdentity::read_all(inputs, first)?;
        self.transaction(|next| {
            next.sources.extend(sources);
            next.supplied_alignment = false;
            next.step = WorkflowStep::Process;
            next.invalidate("Session tracks changed; Analyze is required.");
            Ok(())
        })
    }

    /// Publish worker-validated identities against the live project, preserving intervening edits.
    pub(crate) fn accept_recording(
        current: Option<&Self>,
        path: PathBuf,
        mut sources: Vec<SourceIdentity>,
        parameters: AutomixParameters,
    ) -> io::Result<Self> {
        let first = current.map_or(0, |p| {
            p.sources
                .iter()
                .map(|s| s.track_id.0.max(s.speaker_id.0))
                .max()
                .unwrap_or(0)
        });
        for (index, source) in sources.iter_mut().enumerate() {
            if !source.stamp_is_current() {
                return Err(invalid("Source changed before import acceptance; retry."));
            }
            let id = first
                .checked_add(index as u64 + 1)
                .ok_or_else(|| invalid("Track ID overflow"))?;
            source.track_id = TrackId(id);
            source.speaker_id = SpeakerId(id);
        }
        let mut next = if let Some(current) = current {
            current.clone()
        } else {
            Self::create_identities(path, sources.clone(), true)?
        };
        if next
            .sources
            .iter()
            .any(|s| !s.available || !s.stamp_is_current())
        {
            return Err(invalid(
                "Existing source changed; relink before accepting this recording.",
            ));
        }
        let mut metadata = next.sources.iter().map(|s| s.metadata).collect::<Vec<_>>();
        if current.is_some() {
            metadata.extend(sources.iter().map(|s| s.metadata));
        }
        crate::audio_io::validate_source_metadata(&metadata).map_err(io_error)?;
        next.defer_save();
        if current.is_some() {
            next.sources.extend(sources);
        }
        if current.is_none() {
            next.parameters = parameters;
        }
        next.supplied_alignment = false;
        next.step = WorkflowStep::Process;
        next.invalidate("Session tracks changed; Analyze is required.");
        next.validate_contract()?;
        next.rebuild_runtime()?;
        next.publish_prepared()?;
        Ok(next)
    }
}

impl SourceIdentity {
    pub(crate) fn prepared(
        source: crate::AudioSource,
        metadata: SourceMetadata,
        fingerprint: String,
        stamp: SourceStamp,
    ) -> Self {
        Self {
            track_id: TrackId(0),
            speaker_id: SpeakerId(0),
            path: source.path,
            channel: source.channel,
            name: source.name,
            metadata,
            fingerprint,
            available: true,
            loaded_stamp: Some(stamp),
        }
    }
    pub fn audio_source(&self) -> crate::AudioSource {
        crate::AudioSource {
            path: self.path.clone(),
            channel: self.channel,
            name: self.name.clone(),
        }
    }

    pub fn display_name(&self) -> String {
        self.audio_source().display_name()
    }

    fn stamp_is_current(&self) -> bool {
        #[cfg(test)]
        tests::STAMP_CHECKS.with(|count| count.set(count.get() + 1));
        self.loaded_stamp.as_ref().is_some_and(|stamp| {
            SourceStamp::read_source(&self.audio_source()).is_ok_and(|current| current == *stamp)
        })
    }
    /// Reads the current identity of each file, numbering tracks and speakers from `first`.
    fn read_all(inputs: Vec<crate::AudioSource>, first: u64) -> io::Result<Vec<Self>> {
        let stamps = inputs
            .iter()
            .map(|source| SourceStamp::read_source(source).map_err(io_error))
            .collect::<io::Result<Vec<_>>>()?;
        let fingerprints = crate::AudioSource::fingerprints(&inputs, None);
        inputs
            .into_iter()
            .zip(stamps)
            .zip(fingerprints)
            .enumerate()
            .map(|(index, ((source, stamp), fingerprint))| {
                let id = first
                    .checked_add(index as u64)
                    .ok_or_else(|| invalid("Track ID overflow."))?;
                let metadata = source.metadata(None).map_err(io_error)?;
                if SourceStamp::read_source(&source).map_err(io_error)? != stamp {
                    return Err(invalid("Source changed while recording its identity."));
                }
                Ok(Self {
                    track_id: TrackId(id),
                    speaker_id: SpeakerId(id),
                    ..Self::prepared(source, metadata, fingerprint?, stamp)
                })
            })
            .collect()
    }
    fn matches_disk(&self, fingerprint: &io::Result<String>) -> bool {
        fingerprint
            .as_ref()
            .is_ok_and(|fingerprint| *fingerprint == self.fingerprint)
            && self
                .audio_source()
                .metadata(None)
                .is_ok_and(|m| m == self.metadata)
    }
}
fn invalid_json(error: serde_json::Error) -> io::Error {
    invalid(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        pub(super) static STAMP_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn project(root: &Path) -> Project {
        let sources = ["a.wav", "b.wav"].map(|name| {
            let path = root.join(name);
            let format = bwavfile::WaveFmt::new_pcm_mono(48_000, 16);
            let mut frames = bwavfile::WaveWriter::create(&path, format)
                .unwrap()
                .audio_frame_writer()
                .unwrap();
            frames.write_frames(&[0.0_f32; 96_000]).unwrap();
            frames.end().unwrap();
            path
        });
        Project::create(root.join("session.cleanslate"), sources.to_vec()).unwrap()
    }

    fn edits(project: &Project, gain: f32, count: u64) -> Vec<ManualGainEdit> {
        (0..count)
            .map(|index| ManualGainEdit {
                id: index + 1,
                source: project.bindings()[0].clone(),
                points: vec![
                    EnvelopePoint {
                        time: index * 100,
                        gain,
                    },
                    EnvelopePoint {
                        time: index * 100 + 50,
                        gain: 0.1,
                    },
                ],
                interpolation: ManualInterpolation::Linear,
            })
            .collect()
    }

    #[test]
    fn content_identity_keeps_the_digest_saved_by_earlier_versions() {
        let root = crate::audio_io::multichannel_tests::root();
        let mut project = project(&root);
        project
            .replace_manual_gain_edits(edits(&project, 0.3, 3))
            .unwrap();
        project
            .add_reference_label(
                TimeRange::new(0, TICKS_PER_SECOND).unwrap(),
                vec![project.sources[0].speaker_id],
                &[],
            )
            .unwrap();
        project
            .set_review_state("Überprüfung \"1\"", ReviewState::Reviewed)
            .unwrap();
        project.save_as(&root.join("named.cleanslate")).unwrap();
        let mut value = serde_json::to_value(&project).unwrap();
        for key in ["named_destination", "recovery_path", "named_snapshot"] {
            assert!(value.as_object_mut().unwrap().remove(key).is_some());
        }
        let before = crate::storage::sha256_hex(serde_json::to_vec(&value).unwrap());
        assert_eq!(project.content_identity().unwrap(), before);
        assert!(
            !Project::open(root.join("named.cleanslate"))
                .unwrap()
                .has_unsaved_changes()
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rebuilding_reads_each_source_stamp_once_however_many_records_are_bound() {
        let root = crate::audio_io::multichannel_tests::root();
        let mut project = project(&root);
        for start in 0..8 {
            let start = start * TICKS_PER_SECOND / 8;
            project
                .protect_range(start, start + TICKS_PER_SECOND / 8)
                .unwrap();
            project
                .add_reference_label(
                    TimeRange::new(start, start + TICKS_PER_SECOND / 2).unwrap(),
                    vec![],
                    &[],
                )
                .unwrap();
        }
        STAMP_CHECKS.with(|count| count.set(0));
        project.rebuild_runtime().unwrap();
        assert_eq!(STAMP_CHECKS.with(std::cell::Cell::get), 2);
        assert_eq!(project.protections.len(), 8);
        assert!(!project.ownership.examples.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn undo_is_capped_and_shared_with_copies_of_the_project() {
        let mut history = UndoStack::default();
        for value in 0..UNDO_LIMIT + 20 {
            history.record(value);
        }
        let copy = history.clone();
        assert!(Arc::ptr_eq(&history.undo[0], &copy.undo[0]));
        for expected in (20..UNDO_LIMIT + 20).rev() {
            assert_eq!(history.step(false, 0), Some(expected));
        }
        assert_eq!(history.step(false, 0), None);
        assert_eq!(history.redo.len(), UNDO_LIMIT);
    }

    #[test]
    fn background_edits_reach_the_recovery_file_on_flush_and_reject_invalid_ones() {
        let root = crate::audio_io::multichannel_tests::root();
        let mut project = project(&root);
        project.save_in_background();
        for step in 0..20 {
            let mut parameters = project.parameters();
            parameters.attenuation_db = -10.0 - step as f32;
            project.set_parameters(parameters).unwrap();
        }
        let mut broken = edits(&project, 0.5, 1);
        broken[0].points.truncate(1);
        assert!(project.replace_manual_gain_edits(broken).is_err());
        assert!(project.manual_gain_edits().is_empty());
        project.flush_recovery().unwrap();
        let saved = Project::open(project.path()).unwrap();
        assert_eq!(saved.parameters().attenuation_db, -29.0);

        // Save As waits for queued recovery work, then saves the same state by name.
        let mut parameters = project.parameters();
        parameters.open_ms = 75.0;
        project.set_parameters(parameters).unwrap();
        let named = root.join("named.cleanslate");
        project.save_as(&named).unwrap();
        assert!(!project.recovery_needs_attention());
        for path in [named.as_path(), project.path()] {
            assert_eq!(Project::open(path).unwrap().parameters().open_ms, 75.0);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn undo_stack_restores_both_ways_and_a_new_edit_drops_redo() {
        let mut history = UndoStack::default();
        assert_eq!(history.step(false, 9), None);
        assert_eq!(history.next(true), None, "an empty step records nothing");
        history.record(1);
        history.record(2);
        assert_eq!(history.step(false, 3), Some(2));
        assert_eq!(history.next(true), Some(&3));
        assert_eq!(history.step(true, 2), Some(3));
        assert_eq!(history.step(false, 3), Some(2));
        history.record(2);
        assert_eq!(history.next(true), None);
        assert_eq!(history.next(false), Some(&2));
    }
}
