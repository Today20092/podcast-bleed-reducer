//! Explicit supervised jobs and current-result installation, independent of widgets.
use crate::{Project, RenderBlocker, SessionOwnership, example_suggestions::DraftExample};
use std::{
    path::Path,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
};

/// Current automatic gain, ready to draw and audition.
#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisPreview {
    pub stems: Vec<std::path::PathBuf>,
    pub envelopes: Arc<[crate::GainEnvelope]>,
    pub parameters: crate::AutomixParameters,
}

pub const EDITOR_ANALYSIS_RECIPE: &str =
    "offline-supervised-acoustic-model09-temporal10-live-gap-v4";

/// Why a draft cannot be exported, and what to do about it.
pub(crate) const DRAFT_EXPORT: &str =
    "This preview is a draft made from automatic examples. Confirm the examples before exporting.";

pub fn original_envelopes(project: &Project) -> Result<Vec<crate::GainEnvelope>, RenderBlocker> {
    crate::audio_io::validate_source_metadata(
        &project
            .sources
            .iter()
            .map(|source| source.metadata)
            .collect::<Vec<_>>(),
    )?;
    project
        .validate_interactive_sources()
        .map_err(|e| RenderBlocker(e.to_string()))?;
    project
        .sources
        .iter()
        .map(|source| {
            crate::GainEnvelope::constant_at_rate(
                usize::try_from(source.metadata.grid.frame_count)
                    .map_err(|_| RenderBlocker("Source is too large for playback.".into()))?,
                source.metadata.grid.sample_rate,
                1.0,
            )
        })
        .collect()
}

pub fn editor_audition_envelopes(
    project: &Project,
    preview: Option<&crate::AnalysisPreview>,
    mode: crate::AuditionMode,
) -> Result<Arc<[crate::GainEnvelope]>, RenderBlocker> {
    if let Some(preview) = preview {
        if preview.stems != project.source_paths()
            || preview.envelopes.len() != project.sources.len()
            || preview
                .envelopes
                .iter()
                .zip(&project.sources)
                .any(|(envelope, source)| envelope.source_grid() != source.metadata.grid)
        {
            return Err(RenderBlocker(
                "Preview sources changed; Analyze again before comparison.".into(),
            ));
        }
        project
            .validate_interactive_sources()
            .map_err(|e| RenderBlocker(e.to_string()))?;
        return Ok(preview.envelopes.clone());
    }
    if mode != crate::AuditionMode::Original {
        return Err(RenderBlocker(
            "Analyze before Processed or Removed playback.".into(),
        ));
    }
    original_envelopes(project).map(Into::into)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorAnalysisIdentity {
    pub key: String,
    pub project: std::path::PathBuf,
}

#[derive(Clone, Debug)]
pub struct EditorAnalysisResult {
    pub snapshot: EditorAnalysisIdentity,
    pub ownership: Arc<SessionOwnership>,
    pub temporal: Arc<crate::TemporalOwnership>,
    pub overview: crate::OwnershipOverview,
    pub recipe: crate::AnalysisRecipe,
    pub timings: EditorAnalysisTimings,
    /// Loudness of every source, in no particular order.
    loudness: Vec<Arc<crate::LoudnessProfile>>,
    /// The automatic examples this result learned from. Any at all make it a draft: it can be
    /// played, but never installed in a project or exported.
    pub(crate) drafts: Vec<DraftExample>,
}

/// Wall-clock observations only; these never participate in sound or cache identity.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct EditorAnalysisTimings {
    pub source_validation_ms: f64,
    pub audio_preparation_ms: f64,
    pub reference_readiness_ms: f64,
    pub ownership_ms: f64,
    pub temporal_ms: f64,
    pub overview_ms: f64,
}

#[derive(Default)]
pub struct EditorAnalysisWorker {
    ownership: crate::SessionOwnershipCache,
    temporal: crate::TemporalOwnershipCache,
    accepted: Option<Arc<EditorAnalysisResult>>,
    rejected_examples: Vec<u64>,
    examples_rejected: bool,
    audio: Option<Arc<Vec<crate::PreparedAnalysisAudio>>>,
    checked: Option<CheckedExamples>,
}
/// Examples and what the check against the analysis copies said about them.
pub(crate) type CheckedExamples = (
    Vec<crate::ReferenceLabel>,
    Option<crate::ReferenceReadiness>,
);

impl EditorAnalysisWorker {
    /// The check of the examples that preparation ends with.
    pub(crate) fn take_checked(&mut self) -> Option<CheckedExamples> {
        self.checked.take()
    }
    /// The analysis copies of the last sources this worker read.
    pub(crate) fn audio(&self) -> Option<Arc<Vec<crate::PreparedAnalysisAudio>>> {
        self.audio.clone()
    }
    /// Candidate starting examples, once the fixed evidence is prepared.
    pub(crate) fn suggestions(&self) -> Option<crate::example_suggestions::ExampleSuggestions> {
        self.ownership.suggestions()
    }
    /// Examples the last readiness check rejected; empty once they pass.
    pub fn rejected_examples(&self) -> &[u64] {
        &self.rejected_examples
    }
    /// Whether the last run stopped because the examples need fixing.
    pub fn examples_rejected(&self) -> bool {
        self.examples_rejected
    }
    pub fn last_completed(&self) -> Option<&Arc<EditorAnalysisResult>> {
        self.accepted.as_ref()
    }
    pub fn stats(&self) -> crate::OwnershipCacheStats {
        self.ownership.stats()
    }
    pub fn analyze(
        &mut self,
        project: &Project,
        cache: &Path,
        progress: &AtomicU8,
        cancel: &AtomicBool,
    ) -> Result<Arc<EditorAnalysisResult>, RenderBlocker> {
        self.analyze_with_feedback(project, cache, progress, cancel, &|_| {})
    }

    /// Prepares the label-independent evidence of the current sources, the 16 kHz analysis
    /// copies, acoustic facts and speech detection, so a later Analyze of the same sources
    /// starts from them. Needs no examples; a cancelled or failed run installs nothing.
    pub fn prepare_fixed_evidence(
        &mut self,
        project: &Project,
        cache: &Path,
        cancel: &AtomicBool,
        feedback: &(dyn Fn(&str) + Sync),
    ) -> Result<(), RenderBlocker> {
        EditorAnalysisIdentity::capture(project)?;
        SourceCheck::beside(project, cancel, feedback, |sources| {
            let audio = Arc::new(prepare_source_audio(
                project, sources, cache, cancel, feedback,
            )?);
            let accept = || {
                sources.accept()?;
                self.audio = Some(audio.clone());
                Ok(())
            };
            self.ownership
                .prepare_fixed(project, &audio, Some(cancel), feedback, accept)?;
            let report = crate::reference_readiness(project, &audio, Some(cancel));
            self.checked = Some((project.reference_labels().to_vec(), report.ok()));
            Ok(())
        })
    }

    /// Reports observed work; recording-time progress is not a wall-clock ETA.
    pub fn analyze_with_feedback(
        &mut self,
        project: &Project,
        cache: &Path,
        progress: &AtomicU8,
        cancel: &AtomicBool,
        feedback: &(dyn Fn(&str) + Sync),
    ) -> Result<Arc<EditorAnalysisResult>, RenderBlocker> {
        self.analyze_with_drafts(project, &[], cache, progress, cancel, feedback)
    }

    /// Analyzes with automatic examples beside the owner's. Any draft makes the result one.
    pub(crate) fn analyze_with_drafts(
        &mut self,
        project: &Project,
        drafts: &[DraftExample],
        cache: &Path,
        progress: &AtomicU8,
        cancel: &AtomicBool,
        feedback: &(dyn Fn(&str) + Sync),
    ) -> Result<Arc<EditorAnalysisResult>, RenderBlocker> {
        self.examples_rejected = false;
        let snapshot = EditorAnalysisIdentity::capture(project)?;
        SourceCheck::beside(project, cancel, feedback, |sources| {
            self.analyze_checked(
                (project, drafts, snapshot),
                sources,
                cache,
                progress,
                cancel,
                feedback,
            )
        })
    }

    fn analyze_checked(
        &mut self,
        (project, drafts, snapshot): (&Project, &[DraftExample], EditorAnalysisIdentity),
        sources: &SourceCheck,
        cache: &Path,
        progress: &AtomicU8,
        cancel: &AtomicBool,
        feedback: &(dyn Fn(&str) + Sync),
    ) -> Result<Arc<EditorAnalysisResult>, RenderBlocker> {
        let mut timings = EditorAnalysisTimings::default();
        progress.store(5, Ordering::Relaxed);
        let stage = std::time::Instant::now();
        let audio = Arc::new(prepare_source_audio(
            project, sources, cache, cancel, feedback,
        )?);
        self.audio = Some(audio.clone());
        timings.audio_preparation_ms = stage.elapsed().as_secs_f64() * 1000.0;
        let stage = std::time::Instant::now();
        feedback("Checking speaker and room-tone examples");
        let trained = project
            .with_draft_examples(drafts)
            .map_err(|e| RenderBlocker(e.to_string()))?;
        let readiness = crate::reference_readiness(&trained, &audio, Some(cancel))?;
        timings.reference_readiness_ms = stage.elapsed().as_secs_f64() * 1000.0;
        // Changed sources explain more than what is wrong with the examples of the old ones.
        if !readiness.ready() {
            sources.accept()?;
        }
        let own = |id: &u64| project.reference_labels().iter().any(|l| l.id == *id);
        self.rejected_examples = readiness.failed_labels.clone();
        self.rejected_examples.retain(own);
        if !readiness.ready() {
            self.examples_rejected = true;
            let mut problems = readiness.issues.clone();
            for speaker in &readiness.missing_speakers {
                problems.push(format!(
                    "Speaker {0} has no usable solo example. Select a range where only Speaker {0} talks and save it with only Speaker {0} ticked.",
                    speaker.0
                ));
            }
            if !readiness.room_tone {
                problems.push("Room tone is missing on at least one track. Select a range where nobody talks and save it with no speaker ticked.".into());
            }
            return Err(RenderBlocker(format!(
                "Your examples need fixing (problem examples are red on the timeline):\n• {}",
                problems.join("\n• ")
            )));
        }
        self.analyze_evidence(
            (project, &trained, drafts),
            &audio,
            (snapshot, timings),
            Some(sources),
            (progress, cancel, feedback),
        )
    }
    pub fn analyze_acoustic_evidence(
        &mut self,
        project: &Project,
        audio: &[crate::PreparedAnalysisAudio],
        progress: &AtomicU8,
        cancel: &AtomicBool,
    ) -> Result<Arc<EditorAnalysisResult>, RenderBlocker> {
        let snapshot = EditorAnalysisIdentity::capture(project)?;
        self.analyze_evidence(
            (project, project, &[]),
            audio,
            (snapshot, EditorAnalysisTimings::default()),
            None,
            (progress, cancel, &|_| {}),
        )
    }
    /// `trained` is `project` with `drafts` among its examples. Without a running check of the
    /// sources, they are hashed before the result is accepted.
    fn analyze_evidence(
        &mut self,
        (project, trained, drafts): (&Project, &Project, &[DraftExample]),
        audio: &[crate::PreparedAnalysisAudio],
        observed: (EditorAnalysisIdentity, EditorAnalysisTimings),
        sources: Option<&SourceCheck>,
        (progress, cancel, feedback): Control<'_>,
    ) -> Result<Arc<EditorAnalysisResult>, RenderBlocker> {
        let (snapshot, mut timings) = observed;
        progress.store(55, Ordering::Relaxed);
        let stage = std::time::Instant::now();
        let ownership = self.ownership.analyze_acoustic_with_feedback(
            trained,
            audio,
            crate::OwnershipTrainingSettings::default(),
            Some(cancel),
            feedback,
        )?;
        timings.ownership_ms = stage.elapsed().as_secs_f64() * 1000.0;
        progress.store(80, Ordering::Relaxed);
        let stage = std::time::Instant::now();
        feedback("Checking whole-recording speaker activity");
        let settings = crate::TemporalSettings {
            preserved_gap_frames: 0,
            ..crate::TemporalSettings::default()
        };
        // Only the owner's examples decide their ranges, so this reads `project`.
        let grid = ownership.temporal_evidence_cancellable(trained, Some(cancel))?;
        let checked_ms = std::cell::Cell::new(0.0);
        let temporal = self.temporal.optimize_checked_evidence(
            project,
            &grid,
            settings,
            Some(cancel),
            || {
                let stage = std::time::Instant::now();
                match sources {
                    Some(sources) => sources.accept()?,
                    None => project.validate_sources_cancellable(Some(cancel))?,
                }
                checked_ms.set(stage.elapsed().as_secs_f64() * 1000.0);
                Ok(())
            },
        )?;
        // What the result still had to wait for; the rest of the check ran beside the analysis.
        timings.source_validation_ms = checked_ms.get();
        timings.temporal_ms = stage.elapsed().as_secs_f64() * 1000.0 - checked_ms.get();
        let recipe = crate::AnalysisRecipe {
            decoder: crate::AUDIO_DECODER_RECIPE.into(),
            resampler: crate::ANALYSIS_RESAMPLER_RECIPE.into(),
            feature_recipe: format!(
                "{EDITOR_ANALYSIS_RECIPE}/{}",
                crate::OWNERSHIP_FEATURE_RECIPE
            ),
            model_sha256: None,
            runtime_sha256: None,
            mix_recipe: "individual-native-tracks-acoustic-v1".into(),
        };
        crate::storage::check_cancelled(Some(cancel))?;
        if !snapshot.matches(project) {
            return Err(RenderBlocker(
                "Sources or references changed before analysis completed.".into(),
            ));
        }
        let stage = std::time::Instant::now();
        feedback("Building the gain preview");
        let overview = crate::OwnershipOverview::new_cancellable(&temporal, Some(cancel))?;
        timings.overview_ms = stage.elapsed().as_secs_f64() * 1000.0;
        if !snapshot.matches(project) {
            return Err(RenderBlocker(
                "Sources or references changed before analysis completed.".into(),
            ));
        }
        let result = Arc::new(EditorAnalysisResult {
            snapshot,
            ownership,
            temporal,
            overview,
            recipe,
            timings,
            loudness: audio.iter().filter_map(|a| a.loudness.clone()).collect(),
            drafts: drafts.to_vec(),
        });
        if !result.is_draft() {
            self.accepted = Some(result.clone());
        }
        progress.store(95, Ordering::Relaxed);
        Ok(result)
    }
}

/// Progress, cancellation and stage messages of one run.
type Control<'a> = (&'a AtomicU8, &'a AtomicBool, &'a (dyn Fn(&str) + Sync));

/// The full hash of every source, read beside work that needs only the fingerprints recorded
/// in the project. Nothing that work produced is saved or accepted before the hash agrees.
struct SourceCheck<'a> {
    project: &'a Project,
    cancel: &'a AtomicBool,
    /// Read before the hash started.
    stamps: Vec<crate::SourceStamp>,
    hashed: OnceLock<Result<(), String>>,
}
impl<'a> SourceCheck<'a> {
    /// Runs `work` while the sources are hashed. Changed sources are the error to report even
    /// when `work` failed on them first.
    fn beside<T>(
        project: &'a Project,
        cancel: &'a AtomicBool,
        feedback: &(dyn Fn(&str) + Sync),
        work: impl FnOnce(&Self) -> Result<T, RenderBlocker>,
    ) -> Result<T, RenderBlocker> {
        crate::storage::check_cancelled(Some(cancel))?;
        feedback("Checking source audio integrity");
        let check = Self {
            project,
            cancel,
            stamps: project.source_stamps()?,
            hashed: OnceLock::new(),
        };
        std::thread::scope(|scope| {
            scope.spawn(|| check.confirm());
            let result = work(&check);
            if result.is_err() {
                check.confirm()?;
            }
            result
        })
    }

    /// Waits until every source has the fingerprint recorded in the project.
    fn confirm(&self) -> Result<(), RenderBlocker> {
        let hash = || self.project.validate_sources_cancellable(Some(self.cancel));
        self.hashed
            .get_or_init(|| hash().map_err(|error| error.to_string()))
            .clone()
            .map_err(RenderBlocker)
    }

    /// Confirms the hash, and that no source changed since before it was read.
    fn accept(&self) -> Result<(), RenderBlocker> {
        self.confirm()?;
        if self.project.source_stamps()? != self.stamps {
            return Err(RenderBlocker(
                "Source audio changed; relink and review its bound decisions.".into(),
            ));
        }
        Ok(())
    }
}

fn prepare_source_audio(
    project: &Project,
    check: &SourceCheck,
    cache: &Path,
    cancel: &AtomicBool,
    feedback: &(dyn Fn(&str) + Sync),
) -> Result<Vec<crate::PreparedAnalysisAudio>, RenderBlocker> {
    let tracks = project.sources.len();
    let label = format!("Preparing/checking analysis audio · {tracks} tracks");
    feedback(&label);
    // Tracks decode together; their average is the position in the recording.
    let decoded_seconds = AtomicU64::new(0);
    let total = project
        .sources
        .iter()
        .map(|source| source.metadata.grid)
        .map(|grid| grid.frame_count / u64::from(grid.sample_rate.max(1)))
        .max()
        .unwrap_or(0);
    let sources: Vec<_> = project.sources.iter().zip(&check.stamps).collect();
    crate::parallel::try_map(sources, |(source, stamp)| {
        let mut counted = 0;
        crate::analysis_audio::prepare_fingerprinted_source_in(
            &source.audio_source(),
            (&source.fingerprint, stamp),
            &cache.join("audio"),
            crate::ANALYSIS_SAMPLE_RATE,
            Some(cancel),
            &|| check.confirm(),
            &mut |rate, frames| {
                let seconds = frames / u64::from(rate.max(1));
                if seconds > counted {
                    let added = seconds - counted;
                    counted = seconds;
                    let position = (decoded_seconds.fetch_add(added, Ordering::Relaxed) + added)
                        / tracks as u64;
                    feedback(&format!(
                        "{label} · decoded {:02}:{:02} / {:02}:{:02}",
                        position / 60,
                        position % 60,
                        total / 60,
                        total % 60
                    ));
                }
            },
        )
    })
}

pub fn project_fade_settings(project: &Project) -> Result<crate::GainFadeSettings, RenderBlocker> {
    fade_settings(project.parameters())
}

pub(crate) fn fade_settings(
    parameters: crate::AutomixParameters,
) -> Result<crate::GainFadeSettings, RenderBlocker> {
    let duration = |ms: f32| -> Result<u64, RenderBlocker> {
        if !ms.is_finite() || !(0.0..=60000.0).contains(&ms) {
            return Err(RenderBlocker(
                "Fade durations must be finite and between 0 and 60000 ms.".into(),
            ));
        }
        crate::time_from_seconds(f64::from(ms) / 1000.0, crate::Rounding::Ceil)
    };
    Ok(crate::GainFadeSettings {
        attenuation: parameters.attenuation_gain(),
        lead: duration(parameters.lead_ms)?,
        fade_in: duration(parameters.open_ms)?,
        fade_out: duration(parameters.close_ms)?,
        minimum_gap: duration(parameters.minimum_gap_ms)?,
    })
}

impl EditorAnalysisResult {
    /// Whether any example it learned from is automatic.
    pub fn is_draft(&self) -> bool {
        !self.drafts.is_empty()
    }
    /// The effective envelopes and track levels of this analysis with `parameters`. Display,
    /// audition and rendering all come from here.
    pub fn evaluate(
        &self,
        project: &Project,
        parameters: crate::AutomixParameters,
        envelopes: &mut crate::EffectiveEnvelopeCache,
        cancel: Option<&AtomicBool>,
    ) -> Result<Arc<crate::EffectiveEnvelopes>, RenderBlocker> {
        envelopes.update(
            project,
            &self.temporal,
            fade_settings(parameters)?,
            parameters.level_match.then_some(&self.loudness[..]),
            cancel,
        )
    }
    /// Gain changes made during the job are reapplied from the current project.
    pub fn install(
        &self,
        project: &mut Project,
        envelopes: &mut crate::EffectiveEnvelopeCache,
        cancel: Option<&AtomicBool>,
    ) -> Result<Arc<crate::EffectiveEnvelopes>, RenderBlocker> {
        if self.is_draft() {
            return Err(RenderBlocker(DRAFT_EXPORT.into()));
        }
        if !self.snapshot.matches(project) {
            return Err(RenderBlocker(
                "Analysis is obsolete; current sources and references require Analyze.".into(),
            ));
        }
        let mut staged = envelopes.clone();
        let result = self.evaluate(project, project.parameters(), &mut staged, cancel)?;
        if !result.analysis_current {
            return Err(RenderBlocker("Supervised analysis is not current.".into()));
        }
        crate::storage::check_cancelled(cancel)?;
        project
            .set_result(
                crate::ResultState::Current {
                    identity: self.temporal.cache_key.clone(),
                },
                Some(self.recipe.clone()),
            )
            .map_err(|e| RenderBlocker(e.to_string()))?;
        *envelopes = staged;
        Ok(result)
    }
    pub fn preview(
        &self,
        project: &Project,
        effective: &crate::EffectiveEnvelopes,
    ) -> crate::AnalysisPreview {
        crate::AnalysisPreview {
            stems: project.source_paths(),
            envelopes: effective.envelopes.clone(),
            parameters: project.parameters(),
        }
    }
}
impl EditorAnalysisIdentity {
    pub fn capture(project: &Project) -> Result<Self, RenderBlocker> {
        project
            .require_alignment()
            .map_err(|e| RenderBlocker(e.to_string()))?;
        project
            .validate_interactive_sources()
            .map_err(|e| RenderBlocker(e.to_string()))?;
        Ok(Self {
            project: project.path().into(),
            key: crate::storage::sha256_hex(
                serde_json::to_vec(&(
                    EDITOR_ANALYSIS_RECIPE,
                    SessionOwnership::reference_identity(project),
                    project.supplied_alignment(),
                ))
                .map_err(|e| RenderBlocker(e.to_string()))?,
            ),
        })
    }
    pub fn matches(&self, project: &Project) -> bool {
        Self::capture(project).as_ref().ok() == Some(self)
    }
}
