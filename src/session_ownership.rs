//! Trusted-reference ownership models, separate from fixed extractors and gain edits.
use crate::{
    AcousticEvidenceCache, AnalysisAudioIdentity, CalibrationHealth, OwnershipModel,
    OwnershipTrainingExample, OwnershipTrainingSettings, PreparedAnalysisAudio, Project,
    RenderBlocker, SpeakerId, SpeakerMapping, TICKS_PER_SECOND, TrackId, TransferStatus,
    acoustics::{SessionAcoustics, verify_payloads},
    parallel::{finish, try_map},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8},
    },
};

impl From<cleanslate_ownership_model::RenderBlocker> for crate::RenderBlocker {
    fn from(error: cleanslate_ownership_model::RenderBlocker) -> Self {
        Self(error.0)
    }
}
pub const OWNERSHIP_FEATURE_RECIPE: &str =
    "acoustic-raw-silero-acoustic08-uniontruth-centers-fulltime-classcap2048-trackbound-v3";
pub const OWNERSHIP_FRAME_TICKS: u64 = TICKS_PER_SECOND * 32 / 1000;
const BLOCK: usize = 1024;
/// Speech, two levels and five bleed values for each of seven other tracks.
const MAX_FEATURES: usize = 3 + 5 * 7;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct OwnershipCacheStats {
    pub fixed_vad_preparations: u64,
    pub fixed_acoustic_preparations: u64,
    pub model_fits: u64,
    pub probability_passes: u64,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct TrackOwnershipModel {
    pub track: TrackId,
    pub speaker: SpeakerId,
    pub model: OwnershipModel,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SessionOwnershipModels {
    pub recipe: String,
    pub cache_key: String,
    pub mapping_key: String,
    pub acoustic_key: String,
    pub fixed_vad_key: String,
    pub sources: Vec<AnalysisAudioIdentity>,
    pub source_tracks: Vec<TrackId>,
    pub models: Vec<TrackOwnershipModel>,
}
impl SessionOwnershipModels {
    pub fn to_json(&self) -> Result<String, RenderBlocker> {
        self.validate()?;
        serde_json::to_string(self).map_err(|e| RenderBlocker(e.to_string()))
    }
    pub fn from_json(json: &str) -> Result<Self, RenderBlocker> {
        let result: Self = serde_json::from_str(json).map_err(|e| RenderBlocker(e.to_string()))?;
        result.validate()?;
        Ok(result)
    }
    fn validate(&self) -> Result<(), RenderBlocker> {
        if self.recipe != OWNERSHIP_FEATURE_RECIPE
            || self.models.is_empty()
            || self.models.len() > 8
            || self.sources.len() < self.models.len()
            || self.sources.len() > 8
            || self.source_tracks.len() != self.sources.len()
            || self
                .source_tracks
                .iter()
                .enumerate()
                .any(|(i, track)| self.source_tracks[..i].contains(track))
            || self
                .models
                .iter()
                .any(|model| !self.source_tracks.contains(&model.track))
            || [
                &self.cache_key,
                &self.mapping_key,
                &self.acoustic_key,
                &self.fixed_vad_key,
            ]
            .iter()
            .any(|key| key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()))
            || self.models.iter().enumerate().any(|(i, m)| {
                self.models[..i]
                    .iter()
                    .any(|other| other.track == m.track || other.speaker == m.speaker)
            })
        {
            return Err(RenderBlocker(
                "Invalid source-bound ownership model metadata.".into(),
            ));
        }
        for model in &self.models {
            model.model.to_json()?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct OwnershipEstimate {
    pub track: TrackId,
    pub probability: Option<f32>,
    pub preservation_reason: Option<String>,
}
#[derive(Clone, Debug)]
pub struct SessionOwnership {
    pub cache_key: String,
    pub duration: u64,
    pub models: Option<SessionOwnershipModels>,
    /// Where another example would help; guidance only.
    pub health: CalibrationHealth,
    tracks: Vec<TrackId>,
    probabilities: Vec<Vec<f32>>,
    warnings: Vec<Vec<u8>>,
    unresolved: Option<String>,
    reference_identity: String,
    raw_speech: Vec<Vec<f32>>,
    assigned_activity: Vec<Vec<Option<f32>>>,
    global_activity: Vec<f32>,
    acoustic_only: bool,
}
impl SessionOwnership {
    pub(crate) fn source_identity(project: &Project) -> String {
        crate::storage::json_sha256(&serde_json::json!(
            project
                .sources
                .iter()
                .map(|s| (s.track_id, &s.fingerprint, s.metadata))
                .collect::<Vec<_>>()
        ))
    }
    /// Current trusted truth and source bindings, excluding gain or manual edits.
    pub(crate) fn reference_identity(project: &Project) -> String {
        crate::storage::json_sha256(
            &serde_json::json!({"sources":project.sources.iter().map(|s|(s.track_id,s.speaker_id,&s.fingerprint,s.metadata.grid)).collect::<Vec<_>>(),"references":project.reference_labels()}),
        )
    }
    pub fn temporal_evidence(
        &self,
        project: &Project,
    ) -> Result<crate::TemporalEvidenceGrid, RenderBlocker> {
        self.temporal_evidence_cancellable(project, None)
    }
    pub fn temporal_evidence_cancellable(
        &self,
        project: &Project,
        cancelled: Option<&AtomicBool>,
    ) -> Result<crate::TemporalEvidenceGrid, RenderBlocker> {
        crate::storage::check_cancelled(cancelled)?;
        if self.reference_identity != Self::reference_identity(project) {
            return Err(RenderBlocker(
                "Ownership analysis does not match current sources and references.".into(),
            ));
        }
        let mut rows = vec![Vec::with_capacity(self.frame_count()); self.tracks.len()];
        for frame in 0..self.frame_count() {
            if frame % 1024 == 0 {
                crate::storage::check_cancelled(cancelled)?;
            }
            for (track, estimate) in self
                .estimates_at(frame as u64 * OWNERSHIP_FRAME_TICKS)?
                .into_iter()
                .enumerate()
            {
                rows[track].push(crate::TemporalEvidence {
                    probability: estimate.probability,
                    raw_speech: self
                        .raw_speech
                        .get(track)
                        .and_then(|r| r.get(frame))
                        .copied(),
                    assigned_activity: self
                        .assigned_activity
                        .get(track)
                        .and_then(|r| r.get(frame))
                        .copied()
                        .flatten(),
                    preservation_reason: estimate.preservation_reason,
                });
            }
        }
        let mut result = crate::TemporalEvidenceGrid::new(
            self.tracks.clone(),
            self.duration,
            rows,
            if self.global_activity.is_empty() {
                vec![0.0; self.frame_count()]
            } else {
                self.global_activity.clone()
            },
        )?;
        result.bind_upstream_identity(&self.cache_key);
        result.set_acoustic_only(self.acoustic_only);
        crate::storage::check_cancelled(cancelled)?;
        Ok(result)
    }
    pub fn frame_count(&self) -> usize {
        self.duration.div_ceil(OWNERSHIP_FRAME_TICKS) as usize
    }
    pub fn estimates_at(&self, time: u64) -> Result<Vec<OwnershipEstimate>, RenderBlocker> {
        if time >= self.duration {
            return Err(RenderBlocker(
                "Ownership estimate is outside the native recording.".into(),
            ));
        }
        let frame = (time / OWNERSHIP_FRAME_TICKS) as usize;
        Ok(self
            .tracks
            .iter()
            .enumerate()
            .map(|(track, &id)| {
                let warning = self
                    .warnings
                    .get(track)
                    .and_then(|rows| rows.get(frame))
                    .copied()
                    .unwrap_or(1);
                let reason = self.unresolved.clone().or_else(|| match warning {
                    1 => Some("Incomplete source-time evidence; preserve this region.".into()),
                    2 => Some("Poor or changing bleed evidence; preserve for review.".into()),
                    3 => Some(
                        "Assigned speaker identity is missing or ambiguous; preserve for review."
                            .into(),
                    ),
                    _ => None,
                });
                OwnershipEstimate {
                    track: id,
                    probability: if self.unresolved.is_some() || warning == 1 || warning == 3 {
                        None
                    } else {
                        self.probabilities
                            .get(track)
                            .and_then(|rows| rows.get(frame))
                            .copied()
                    },
                    preservation_reason: reason,
                }
            })
            .collect())
    }
}
type Verification<'scope> = std::thread::ScopedJoinHandle<'scope, Result<(), RenderBlocker>>;
struct FixedVad {
    key: String,
    probabilities: Vec<Vec<f32>>,
}
#[derive(Default)]
pub struct SessionOwnershipCache {
    acoustics: AcousticEvidenceCache,
    vad: Option<Arc<FixedVad>>,
    models: Option<Arc<SessionOwnershipModels>>,
    accepted: Option<Arc<SessionOwnership>>,
    stats: OwnershipCacheStats,
}
impl SessionOwnershipCache {
    pub fn stats(&self) -> OwnershipCacheStats {
        OwnershipCacheStats {
            fixed_acoustic_preparations: self.acoustics.stats().fixed_preparations,
            ..self.stats
        }
    }
    /// Reads the label-independent evidence of `audio` ahead of Analyze. Evidence is installed
    /// only after the payloads verify again and the caller accepts it, so a cancelled or failed
    /// run leaves the cache as it was.
    pub(crate) fn prepare_fixed(
        &mut self,
        project: &Project,
        audio: &[PreparedAnalysisAudio],
        cancelled: Option<&AtomicBool>,
        feedback: &(dyn Fn(&str) + Sync),
        accept: impl FnOnce() -> Result<(), RenderBlocker>,
    ) -> Result<(), RenderBlocker> {
        crate::storage::check_cancelled(cancelled)?;
        feedback("Measuring acoustic relationships between tracks");
        let (acoustics, vad) = std::thread::scope(|scope| {
            let intact = scope.spawn(|| verify_payloads(audio, cancelled));
            let acoustics =
                scope.spawn(|| self.acoustics.fixed_evidence(project, audio, cancelled));
            let vad = self.fixed_vad(audio, cancelled, feedback);
            finish(intact)?;
            Ok::<_, RenderBlocker>((finish(acoustics)?, vad?))
        })?;
        verify_payloads(audio, cancelled)?;
        accept()?;
        crate::storage::check_cancelled(cancelled)?;
        self.acoustics.install_fixed(acoustics);
        self.install_vad(vad);
        Ok(())
    }
    /// Candidate starting examples, once speech detection and acoustic levels are installed.
    pub(crate) fn suggestions(&self) -> Option<crate::example_suggestions::ExampleSuggestions> {
        let vad = self.vad.as_ref()?;
        let (band, duration) = self.acoustics.fixed_band()?;
        Some(crate::example_suggestions::ExampleSuggestions::find(
            &vad.probabilities,
            band,
            duration,
        ))
    }
    fn fixed_vad(
        &self,
        audio: &[PreparedAnalysisAudio],
        cancelled: Option<&AtomicBool>,
        feedback: &(dyn Fn(&str) + Sync),
    ) -> Result<Arc<FixedVad>, RenderBlocker> {
        let key = crate::storage::json_sha256(
            &serde_json::json!({"recipe":"silero-direct16k512-v1","model_sha256":crate::vad::MODEL_SHA256,"runtime_build":"ort2.0.0-rc.10","sources":audio.iter().map(|a|(&a.identity,a.audio_sha256())).collect::<Vec<_>>()}),
        );
        if let Some(vad) = &self.vad
            && vad.key == key
        {
            return Ok(vad.clone());
        }
        let count = audio
            .iter()
            .map(|a| a.identity.frame_count)
            .max()
            .unwrap_or(0)
            .checked_mul(3)
            .and_then(|count| usize::try_from(count).ok())
            .ok_or_else(|| RenderBlocker("VAD time coordinate overflow.".into()))?;
        let probabilities =
            crate::vad::speech_probabilities(audio, count, &AtomicU8::new(0), cancelled, feedback)?;
        if probabilities
            .iter()
            .flatten()
            .any(|p| !p.is_finite() || !(0.0..=1.0).contains(p))
        {
            return Err(RenderBlocker(
                "Fixed VAD contains invalid probability evidence.".into(),
            ));
        }
        Ok(Arc::new(FixedVad { key, probabilities }))
    }
    fn install_vad(&mut self, vad: Arc<FixedVad>) {
        if self.vad.as_ref().is_none_or(|old| old.key != vad.key) {
            self.stats.fixed_vad_preparations += 1;
        }
        self.vad = Some(vad);
    }
    pub fn last_completed(&self) -> Option<&Arc<SessionOwnership>> {
        self.accepted.as_ref()
    }
    /// Restores a structurally validated cache; Analyze still checks every current identity.
    pub fn restore_models(&mut self, models: SessionOwnershipModels) -> Result<(), RenderBlocker> {
        models.validate()?;
        self.models = Some(Arc::new(models));
        Ok(())
    }
    pub fn analyze_acoustic(
        &mut self,
        project: &Project,
        audio: &[PreparedAnalysisAudio],
        settings: OwnershipTrainingSettings,
        cancelled: Option<&AtomicBool>,
    ) -> Result<Arc<SessionOwnership>, RenderBlocker> {
        self.analyze_acoustic_with_feedback(project, audio, settings, cancelled, &|_| {})
    }

    pub(crate) fn analyze_acoustic_with_feedback(
        &mut self,
        project: &Project,
        audio: &[PreparedAnalysisAudio],
        settings: OwnershipTrainingSettings,
        cancelled: Option<&AtomicBool>,
        feedback: &(dyn Fn(&str) + Sync),
    ) -> Result<Arc<SessionOwnership>, RenderBlocker> {
        crate::storage::check_cancelled(cancelled)?;
        feedback("Measuring acoustic relationships between tracks");
        // The payloads are hashed before and after they are read; learning runs beside both.
        std::thread::scope(|scope| {
            let intact = scope.spawn(|| verify_payloads(audio, cancelled));
            let result =
                self.analyze_payloads((project, audio), settings, cancelled, feedback, || {
                    scope.spawn(|| verify_payloads(audio, cancelled))
                });
            if let Err(error) = finish(intact) {
                self.discard_evidence(cancelled);
                return Err(error);
            }
            result
        })
    }

    /// Drops evidence read from payloads that failed their check. A check that was only
    /// cancelled says nothing against evidence that earlier runs verified.
    fn discard_evidence(&mut self, cancelled: Option<&AtomicBool>) {
        if crate::storage::check_cancelled(cancelled).is_ok() {
            self.acoustics.discard();
            self.vad = None;
            self.accepted = None;
        }
    }

    /// `verify_again` hashes the payloads once more, after everything here has read them.
    fn analyze_payloads<'scope>(
        &mut self,
        (project, audio): (&Project, &[PreparedAnalysisAudio]),
        settings: OwnershipTrainingSettings,
        cancelled: Option<&AtomicBool>,
        feedback: &(dyn Fn(&str) + Sync),
        verify_again: impl FnOnce() -> Verification<'scope>,
    ) -> Result<Arc<SessionOwnership>, RenderBlocker> {
        let (acoustics, _) = self.acoustics.derive(project, audio, cancelled)?;
        let mapping = SpeakerMapping {
            channels: project
                .sources
                .iter()
                .map(|s| (s.speaker_id, None))
                .collect(),
            issues: vec![],
            readiness: crate::reference_readiness(project, audio, cancelled)?,
            cache_key: crate::storage::json_sha256(
                &serde_json::json!({"recipe":"human-assigned-acoustic-v1","references":SessionOwnership::reference_identity(project)}),
            ),
        };
        if !mapping.readiness.ready() {
            return Err(RenderBlocker(format!(
                "Ownership references need correction: {:?}",
                mapping.readiness.issues
            )));
        }
        let duration = project
            .sources
            .iter()
            .map(|source| source.metadata.grid.duration())
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .max()
            .unwrap_or(0);
        let key = crate::storage::json_sha256(
            &serde_json::json!({"recipe":OWNERSHIP_FEATURE_RECIPE,"model":cleanslate_ownership_model::OWNERSHIP_MODEL_RECIPE,"mapping":mapping.cache_key,"acoustics":acoustics.cache_key,"settings":settings}),
        );
        if let Some(accepted) = &self.accepted
            && accepted.cache_key == key
        {
            return Ok(accepted.clone());
        }
        let vad = self.fixed_vad(audio, cancelled, feedback)?;
        self.install_vad(vad.clone());
        // Every read is complete, so one check proves all evidence came from verified audio.
        let intact = verify_again();
        let vad_key = vad.key.clone();
        feedback("Learning speaker activity from your examples");
        let (truth, anchors) = truth_frames(project)?;
        let selected: Vec<_> = project
            .sources
            .iter()
            .map(|source| selected_training_frames(&truth, &anchors, source.speaker_id))
            .collect();
        let frames = duration.div_ceil(OWNERSHIP_FRAME_TICKS) as usize;
        let mut examples: Vec<Vec<OwnershipTrainingExample>> = vec![vec![]; project.sources.len()];
        let mut row = [0.0; MAX_FEATURES];
        for start in (0..frames).step_by(BLOCK) {
            crate::storage::check_cancelled(cancelled)?;
            let end = (start + BLOCK).min(frames);
            for (frame, active) in truth.range(start..end) {
                acoustics.frame_at(*frame as u64 * OWNERSHIP_FRAME_TICKS)?;
                for (track, source) in project.sources.iter().enumerate() {
                    if !selected[track].contains(frame) {
                        continue;
                    }
                    examples[track].push(OwnershipTrainingExample {
                        features: features(track, &vad, &acoustics, *frame, &mut row)?.to_vec(),
                        owns_speech: active.contains(&source.speaker_id),
                    });
                }
            }
        }
        let names = feature_names(project);
        let cached = self.models.as_ref().filter(|models| {
            models.cache_key == key
                && models.mapping_key == mapping.cache_key
                && models.acoustic_key == acoustics.cache_key
                && models.fixed_vad_key == vad_key
                && models.sources == audio.iter().map(|a| a.identity.clone()).collect::<Vec<_>>()
                && models.source_tracks
                    == project
                        .sources
                        .iter()
                        .map(|s| s.track_id)
                        .collect::<Vec<_>>()
                && project.sources.iter().enumerate().all(|(i, source)| {
                    let model = models
                        .models
                        .iter()
                        .find(|model| model.track == source.track_id);
                    model.is_some_and(|model| {
                        model.speaker == source.speaker_id
                            && model.model.matches_recipe(&names[i], settings)
                    })
                })
        });
        let mut new_fits = 0;
        let model_set = if let Some(models) = cached {
            for model in &models.models {
                let track = project
                    .sources
                    .iter()
                    .position(|source| source.track_id == model.track)
                    .unwrap();
                model
                    .model
                    .validate_truth_rows(&capped_rows(&examples[track]))?;
            }
            models.as_ref().clone()
        } else {
            let mut models = vec![];
            for (track, source) in project.sources.iter().enumerate() {
                crate::storage::check_cancelled(cancelled)?;
                let rows = capped_rows(&examples[track]);
                let model =
                    OwnershipModel::train(names[track].clone(), &rows, settings, cancelled)?;
                models.push(TrackOwnershipModel {
                    track: source.track_id,
                    speaker: source.speaker_id,
                    model,
                });
                new_fits += 1;
            }
            SessionOwnershipModels {
                recipe: OWNERSHIP_FEATURE_RECIPE.into(),
                cache_key: key.clone(),
                mapping_key: mapping.cache_key.clone(),
                acoustic_key: acoustics.cache_key.clone(),
                fixed_vad_key: vad_key,
                sources: audio.iter().map(|a| a.identity.clone()).collect(),
                source_tracks: project
                    .sources
                    .iter()
                    .map(|source| source.track_id)
                    .collect(),
                models,
            }
        };
        let mut result = SessionOwnership {
            cache_key: key,
            duration,
            models: Some(model_set),
            health: CalibrationHealth::default(),
            tracks: project.sources.iter().map(|s| s.track_id).collect(),
            probabilities: vec![],
            warnings: vec![],
            unresolved: None,
            reference_identity: SessionOwnership::reference_identity(project),
            raw_speech: vad.probabilities.clone(),
            assigned_activity: vec![vec![None; frames]; audio.len()],
            global_activity: (0..frames)
                .map(|frame| {
                    vad.probabilities
                        .iter()
                        .filter_map(|rows| rows.get(frame))
                        .copied()
                        .fold(0.0, f32::max)
                })
                .collect(),
            acoustic_only: true,
        };
        feedback("Applying learned speaker activity across the recording");
        let models = &result.models.as_ref().unwrap().models;
        (result.probabilities, result.warnings) =
            try_map(project.sources.iter().enumerate(), |(track, source)| {
                let predictor = models
                    .iter()
                    .find(|model| model.track == source.track_id)
                    .unwrap()
                    .model
                    .predictor()?;
                let mut row = [0.0; MAX_FEATURES];
                let mut probabilities = Vec::with_capacity(frames);
                let mut warnings = Vec::with_capacity(frames);
                for frame in 0..frames {
                    if frame % BLOCK == 0 {
                        crate::storage::check_cancelled(cancelled)?;
                    }
                    if acoustics
                        .frame_at(frame as u64 * OWNERSHIP_FRAME_TICKS)
                        .is_err()
                    {
                        probabilities.push(0.0);
                        warnings.push(1);
                        continue;
                    }
                    let x = features(track, &vad, &acoustics, frame, &mut row)?;
                    let probability = predictor.estimate(x).ok_or_else(|| {
                        RenderBlocker("Ownership inference features are invalid.".into())
                    })?;
                    probabilities.push(probability as f32);
                    warnings.push(0);
                }
                Ok((probabilities, warnings))
            })?
            .into_iter()
            .unzip();
        let unreliable_bleed = project
            .sources
            .iter()
            .flat_map(|talker| {
                project
                    .sources
                    .iter()
                    .map(move |microphone| (talker, microphone))
            })
            .filter(|(talker, microphone)| {
                talker.track_id != microphone.track_id
                    && acoustics
                        .transfer(talker.track_id, microphone.track_id)
                        .is_none_or(|fit| matches!(fit.status, TransferStatus::Unreliable))
            })
            .map(|(talker, microphone)| (talker.speaker_id, microphone.speaker_id))
            .collect();
        let labeled: Vec<_> = project
            .reference_labels()
            .iter()
            .map(|label| label.range)
            .collect();
        result.health = CalibrationHealth::new(
            unreliable_bleed,
            &result.probabilities,
            &result.raw_speech,
            &labeled,
        );
        feedback("Verifying analysis audio before accepting speaker activity");
        if let Err(error) = finish(intact) {
            self.discard_evidence(cancelled);
            return Err(error);
        }
        crate::storage::check_cancelled(cancelled)?;
        self.stats.model_fits += new_fits;
        self.stats.probability_passes += 1;
        self.models = Some(Arc::new(result.models.as_ref().unwrap().clone()));
        let result = Arc::new(result);
        self.accepted = Some(result.clone());
        Ok(result)
    }
}
type TruthFrames = BTreeMap<usize, Vec<SpeakerId>>;
fn truth_frames(project: &Project) -> Result<(TruthFrames, BTreeSet<usize>), RenderBlocker> {
    let mut intervals: Vec<_> = project
        .reference_labels()
        .iter()
        .map(|label| {
            (
                (label.range.start.div_ceil(OWNERSHIP_FRAME_TICKS)) as usize,
                (label.range.end / OWNERSHIP_FRAME_TICKS) as usize,
                label.active_speakers.clone(),
            )
        })
        .collect();
    intervals.sort_by_key(|row| row.0);
    let mut unions: Vec<(usize, usize, Vec<SpeakerId>)> = vec![];
    for (start, end, active) in intervals {
        if let Some(previous) = unions
            .last_mut()
            .filter(|previous| start <= previous.1 && active == previous.2)
        {
            previous.1 = previous.1.max(end);
        } else {
            unions.push((start, end, active));
        }
    }
    let mut truth = BTreeMap::new();
    let mut anchors = BTreeSet::new();
    for (start, end, active) in unions {
        let count = end.saturating_sub(start).min(2048);
        if count > 0 {
            anchors.insert(start + (end - start) / 2);
        }
        for i in 0..count {
            let frame = start + i * (end - start) / count;
            if truth
                .insert(frame, active.clone())
                .is_some_and(|old| old != active)
            {
                return Err(RenderBlocker("Contradictory human ownership truth; replace the overlapping reference explicitly.".into()));
            }
        }
    }
    Ok((truth, anchors))
}
fn selected_training_frames(
    truth: &TruthFrames,
    anchors: &BTreeSet<usize>,
    speaker: SpeakerId,
) -> BTreeSet<usize> {
    let mut selected = BTreeSet::new();
    for owns in [false, true] {
        let class: Vec<_> = truth
            .iter()
            .filter(|(_, active)| active.contains(&speaker) == owns)
            .map(|(&frame, _)| frame)
            .collect();
        let count = class.len().min(2048);
        let centers: Vec<_> = class
            .iter()
            .copied()
            .filter(|frame| anchors.contains(frame))
            .collect();
        let center_count = centers.len().min(count);
        let mut chosen = BTreeSet::new();
        for i in 0..center_count {
            chosen.insert(centers[i * centers.len() / center_count]);
        }
        let remaining = count - chosen.len();
        let others: Vec<_> = class
            .iter()
            .copied()
            .filter(|frame| !chosen.contains(frame))
            .collect();
        for i in 0..remaining {
            chosen.insert(others[i * others.len() / remaining]);
        }
        selected.extend(chosen);
    }
    selected
}
fn capped_rows(rows: &[OwnershipTrainingExample]) -> Vec<OwnershipTrainingExample> {
    let mut result = vec![];
    for owns in [false, true] {
        let class: Vec<_> = rows.iter().filter(|row| row.owns_speech == owns).collect();
        let count = class.len().min(2048);
        for i in 0..count {
            result.push(class[i * class.len() / count].clone());
        }
    }
    result
}
/// Writes one recipe-space row into `row` and returns its used part.
fn features<'a>(
    track: usize,
    vad: &FixedVad,
    acoustics: &SessionAcoustics,
    frame: usize,
    row: &'a mut [f64; MAX_FEATURES],
) -> Result<&'a [f64], RenderBlocker> {
    let raw = vad
        .probabilities
        .get(track)
        .and_then(|p| p.get(frame))
        .ok_or_else(|| {
            RenderBlocker("Missing fixed speech evidence; preserve for review.".into())
        })?;
    let mut dimensions = 0;
    let values = std::iter::once(*raw).chain(acoustics.normalized_features(track, frame));
    for (slot, value) in row.iter_mut().zip(values) {
        *slot = f64::from(value);
        dimensions += 1;
    }
    let values = &row[..dimensions];
    if values.iter().any(|v| !v.is_finite()) {
        return Err(RenderBlocker("Ownership feature is not finite.".into()));
    }
    Ok(values)
}
fn feature_names(project: &Project) -> Vec<Vec<String>> {
    project
        .sources
        .iter()
        .map(|source| {
            let mut names = vec![
                "raw_vad".into(),
                "local_noise_relative_db/60".into(),
                "relative_dominance_db/60".into(),
            ];
            for other in project
                .sources
                .iter()
                .filter(|other| other.track_id != source.track_id)
            {
                for name in [
                    "explanation",
                    "expected_db/60",
                    "excess_db/60",
                    "reliability",
                    "identified_mask",
                ] {
                    names.push(format!("track{}:{name}", other.track_id.0));
                }
            }
            names
        })
        .collect()
}
