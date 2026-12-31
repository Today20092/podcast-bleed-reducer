//! Supervised analysis and the effective envelopes of the open Project.
//!
//! Owns the worker, its cancellation and the generations that decide whether a
//! finished result may still be installed. The window reads the display fields and
//! asks for transitions; it never decides which result is current.
use crate::{
    AnalysisPreview, AutomixParameters, EditorAnalysisIdentity, EditorAnalysisResult,
    EditorAnalysisWorker, EffectiveEnvelopeCache, EffectiveEnvelopes, GainEnvelope,
    PreparedAnalysisAudio, Project, ReferenceLabel, ReferenceReadiness, RenderBlocker, SourceStamp,
    SupervisedRenderSnapshot, example_suggestions::DraftExample,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// Sound edits arrive continuously while a control is dragged; examples may be edited in a burst.
pub(crate) const EDIT_DEBOUNCE: Duration = Duration::from_millis(40);

pub(crate) type AnalysisTimings = [(&'static str, f64); 6];

/// What changed in the session; the new state is in its display fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnalysisUpdate {
    /// A worker result was accepted as the current analysis.
    Installed,
    /// Envelopes were rebuilt from the retained analysis.
    Rebuilt,
    /// A draft from automatic examples is ready to hear. The project is untouched.
    Drafted,
}

/// What a worker run is for.
enum Work {
    /// Only the evidence that needs no examples.
    Prepare,
    /// Ownership, with these automatic examples for whoever the owner has not marked.
    Analyze(Vec<DraftExample>),
}

/// Everything a Final render needs, captured while it is known to be current.
pub(crate) struct CurrentAnalysis {
    pub analysis: Arc<EditorAnalysisResult>,
    pub effective: Arc<EffectiveEnvelopes>,
    pub snapshot: SupervisedRenderSnapshot,
}

/// Preparation runs report `Ok(None)`; only an analysis run carries a result.
type Completed = (
    Result<Option<Arc<EditorAnalysisResult>>, String>,
    EditorAnalysisWorker,
);

pub(crate) struct AnalysisRun {
    started_at: Instant,
    feedback: Arc<Mutex<String>>,
    cancelled: Arc<AtomicBool>,
    generation: u64,
    source_generation: u64,
    sources: Vec<SourceStamp>,
    snapshot: EditorAnalysisIdentity,
    draft: bool,
    result: mpsc::Receiver<Completed>,
}

impl AnalysisRun {
    pub(crate) fn elapsed(&self) -> Duration {
        self.started_at.elapsed()
    }
    pub(crate) fn stage(&self) -> String {
        self.feedback
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Drop for AnalysisRun {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// A running check of the examples against the analysis copies.
struct ExampleCheck {
    labels: Vec<ReferenceLabel>,
    source_generation: u64,
    cancelled: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<ReferenceReadiness, RenderBlocker>>,
    thread: std::thread::JoinHandle<()>,
}

impl Drop for ExampleCheck {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(crate) struct AnalysisSession {
    /// Analysis copies of the current sources, held here while the worker is busy.
    audio: Option<Arc<Vec<PreparedAnalysisAudio>>>,
    checking: Option<ExampleCheck>,
    /// The examples last checked, and what the check said about them unless it failed.
    checked: Option<crate::editor_workflow::CheckedExamples>,
    /// Candidate starting examples from the prepared evidence. Never saved: accepting one
    /// in the window makes an ordinary example.
    pub(crate) suggestions: crate::example_suggestions::ExampleSuggestions,
    /// When to consider running analysis without being asked.
    auto_at: Option<Instant>,
    /// These examples were already analyzed, or the user cancelled; wait for an edit.
    settled: bool,
    auto_paused: bool,
    /// An edit or another job is in progress; automatic analysis waits.
    auto_held: bool,
    pub(crate) preview: Option<AnalysisPreview>,
    pub(crate) result: Option<Arc<EditorAnalysisResult>>,
    pub(crate) effective: Option<Arc<EffectiveEnvelopes>>,
    pub(crate) timings: Option<AnalysisTimings>,
    /// The last analysis or gain-edit failure shown beside the preview.
    pub(crate) error: Option<String>,
    /// Sources or examples changed since the installed analysis.
    pub(crate) stale: bool,
    /// Sound shown while a dial is dragged, before the Project stores it.
    draft: Option<AutomixParameters>,
    running: Option<AnalysisRun>,
    /// Label-independent evidence being prepared on the worker before anyone asks to Analyze.
    preparing: Option<(AnalysisRun, std::thread::JoinHandle<()>)>,
    /// The source generation whose fixed evidence was prepared or analyzed.
    prepared: Option<u64>,
    /// Unit tests share audio fixtures they delete; they opt in to background preparation.
    #[cfg(test)]
    auto_prepare: bool,
    due: Option<Instant>,
    requested: bool,
    generation: u64,
    source_generation: u64,
    worker: EditorAnalysisWorker,
    /// Examples the last finished analysis rejected; kept while the next one runs.
    rejected_examples: Vec<u64>,
    cache: EffectiveEnvelopeCache,
}

impl AnalysisSession {
    /// The analysis the user waits for, including preparation an Analyze request waits behind.
    pub(crate) fn running(&self) -> Option<&AnalysisRun> {
        self.running.as_ref().or(self
            .preparing
            .as_ref()
            .map(|(run, _)| run)
            .filter(|_| self.requested))
    }

    /// The stage of background preparation nobody waits for yet.
    pub(crate) fn preparation_stage(&self) -> Option<String> {
        self.preparing
            .as_ref()
            .filter(|_| !self.requested)
            .map(|(run, _)| run.stage())
    }

    pub(crate) fn is_preparing(&self) -> bool {
        self.preparing.is_some()
    }

    /// Start preparing the fixed evidence of usable sources, once per accepted source set.
    pub(crate) fn prepare(&mut self, project: &Project) {
        #[cfg(test)]
        if !self.auto_prepare {
            return;
        }
        if self.running.is_some()
            || self.preparing.is_some()
            || self.prepared == Some(self.source_generation)
            || !project.pending_source_reviews().is_empty()
            || project.sources.iter().any(|source| !source.available)
            || EditorAnalysisIdentity::capture(project).is_err()
        {
            return;
        }
        // A start failure is left to Analyze, which reports it where the user acts on it.
        if let Ok(run) = self.spawn(project, Work::Prepare) {
            self.preparing = Some(run);
        }
        self.prepared = Some(self.source_generation);
    }

    /// Cancel background preparation and wait for its thread, so close is not kept busy.
    pub(crate) fn stop_preparation(&mut self) {
        if let Some((run, thread)) = self.preparing.take() {
            run.cancel();
            let _ = thread.join();
            self.prepared = None;
        }
        if let Some(mut check) = self.checking.take() {
            check.cancelled.store(true, Ordering::Relaxed);
            let thread = std::mem::replace(&mut check.thread, std::thread::spawn(|| {}));
            let _ = thread.join();
        }
    }

    /// A worker is running or an accepted edit still has to reach the envelopes.
    pub(crate) fn is_busy(&self) -> bool {
        self.running.is_some() || self.due.is_some()
    }

    /// The next thing to happen is the end of an edit burst.
    pub(crate) fn awaits_debounce(&self) -> bool {
        self.running.is_none() && self.due.is_some()
    }

    /// Changes whenever the accepted source set does.
    pub(crate) fn source_generation(&self) -> u64 {
        self.source_generation
    }

    pub(crate) fn rejected_examples(&self) -> &[u64] {
        &self.rejected_examples
    }

    /// The latest finished check. Edited examples have new IDs, so they are not in it.
    pub(crate) fn example_report(&self) -> Option<&ReferenceReadiness> {
        self.checked
            .as_ref()
            .and_then(|(_, report)| report.as_ref())
    }

    pub(crate) fn is_checking(&self) -> bool {
        self.checking.is_some()
    }

    /// Check changed examples off the UI thread, once analysis copies exist.
    pub(crate) fn check_examples(&mut self, project: &Project) {
        let labels = project.reference_labels();
        let Some(audio) = self.audio.clone() else {
            return;
        };
        if self.checking.as_ref().is_some_and(|c| c.labels == labels) {
            return;
        }
        if self
            .checked
            .as_ref()
            .is_some_and(|(seen, _)| seen == labels)
        {
            self.checking = None;
            return;
        }
        let labels = labels.to_vec();
        let project = project.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let (sender, result) = mpsc::channel();
        // A start failure leaves the examples unchecked; Analyze checks them again.
        if let Ok(thread) = crate::worker_lifetime::spawn("cleanslate-examples", move || {
            let _ = sender.send(crate::reference_readiness(
                &project,
                &audio,
                Some(&worker_cancelled),
            ));
        }) {
            self.checking = Some(ExampleCheck {
                labels,
                source_generation: self.source_generation,
                cancelled,
                result,
                thread,
            });
        }
    }

    fn finish_check(&mut self) {
        let Some(check) = &self.checking else {
            return;
        };
        let report = match check.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            report => report.ok().and_then(Result::ok),
        };
        let mut check = self.checking.take().unwrap();
        if check.source_generation == self.source_generation {
            self.install_check((std::mem::take(&mut check.labels), report));
        }
    }

    fn install_check(&mut self, checked: crate::editor_workflow::CheckedExamples) {
        if let Some(report) = &checked.1 {
            self.rejected_examples.clone_from(&report.failed_labels);
        }
        self.checked = Some(checked);
        // Opened or freshly prepared examples have no edit to debounce.
        self.auto_at.get_or_insert_with(Instant::now);
    }

    pub(crate) fn auto_update(&self) -> bool {
        !self.auto_paused
    }

    pub(crate) fn set_auto_update(&mut self, on: bool) {
        self.auto_paused = !on;
        if let Some(run) = self.running.as_ref().filter(|run| run.draft && !on) {
            run.cancel();
            self.settled = false;
        }
        self.auto_at = on.then(Instant::now);
    }

    pub(crate) fn hold_auto(&mut self, held: bool) {
        self.auto_held = held;
    }

    /// Automatic analysis is scheduled and nothing else keeps the window polling.
    pub(crate) fn awaits_auto(&self) -> bool {
        self.auto_at.is_some()
    }

    fn launch_auto(&mut self, project: &Project) {
        if self.auto_held
            || self.checking.is_some()
            || self.auto_at.is_none_or(|due| Instant::now() < due)
        {
            return;
        }
        self.auto_at = None;
        let report = self
            .checked
            .as_ref()
            .filter(|(labels, _)| labels == project.reference_labels())
            .and_then(|(_, report)| report.as_ref());
        let Some(report) = report else { return };
        if self.auto_paused
            || self.settled
            || !project.pending_source_reviews().is_empty()
            || project.sources.iter().any(|source| !source.available)
            || EditorAnalysisIdentity::capture(project).is_err()
        {
            return;
        }
        if report.ready() {
            self.request_analysis(project);
        } else if !self.is_busy()
            && self.preparing.is_none()
            && self.result.as_ref().is_none_or(|result| result.is_draft())
            && let Some(drafts) = self.suggestions.drafts(project, report)
            // Nobody asked for a draft, so a failed start leaves today's prompts alone.
            && let Ok((run, _)) = self.spawn(project, Work::Analyze(drafts))
        {
            self.settled = true;
            self.running = Some(run);
        }
    }

    /// The automatic examples behind the current draft; none unless one is shown.
    pub(crate) fn draft_examples(&self) -> &[DraftExample] {
        match &self.result {
            Some(result) if !self.stale => &result.drafts,
            _ => &[],
        }
    }

    /// The owner dismissed an automatic example. A draft made with it is out of date.
    pub(crate) fn suggestions_changed(&mut self) {
        if self.is_draft() || self.running.as_ref().is_some_and(|run| run.draft) {
            self.mark_stale();
        }
    }

    /// The preview was made with automatic examples.
    pub(crate) fn is_draft(&self) -> bool {
        self.result.as_ref().is_some_and(|result| result.is_draft())
    }

    fn forget_examples(&mut self) {
        self.settled = false;
        self.auto_at = None;
        self.audio = None;
        self.checking = None;
        self.checked = None;
        self.suggestions = Default::default();
    }

    pub(crate) fn envelopes(&self) -> Option<Arc<[GainEnvelope]>> {
        self.effective.as_ref().map(|e| e.envelopes.clone())
    }

    /// Forget everything derived from the previous Project and its sources.
    pub(crate) fn reset(&mut self, project: Option<&Project>) {
        self.stale = project.is_some_and(|project| {
            !project.reference_labels().is_empty()
                || matches!(project.result(), crate::ResultState::Stale { .. })
        });
        self.requested = false;
        self.draft = None;
        self.error = None;
        self.timings = None;
        self.rejected_examples.clear();
        self.clear_results();
        self.cache = EffectiveEnvelopeCache::default();
        self.source_generation += 1;
        self.generation += 1;
        self.due = None;
        self.preparing = None;
        self.forget_examples();
        if let Some(running) = &self.running {
            running.cancel();
        }
    }

    /// A validated recording joined the Project; earlier evidence no longer covers it.
    pub(crate) fn sources_added(&mut self) {
        self.source_generation += 1;
        self.suspend();
        self.clear_results();
        self.error = None;
        self.timings = None;
        self.forget_examples();
        self.stale = true;
    }

    /// Stop work that a source load is about to replace, keeping the shown preview.
    pub(crate) fn suspend(&mut self) {
        self.due = None;
        self.generation += 1;
        if self.running.take().is_some_and(|run| run.draft) {
            // Nobody asked for the draft, so nobody would ask for it again.
            self.settled = false;
            self.auto_at = Some(Instant::now());
        }
        // A cancelled load keeps these sources, so their preparation starts again.
        if self.preparing.take().is_some() {
            self.prepared = None;
        }
    }

    fn clear_results(&mut self) {
        self.preview = None;
        self.result = None;
        self.effective = None;
    }

    /// An example changed. Completed fixed evidence can be reused, but a result of
    /// this generation cannot install.
    pub(crate) fn mark_stale(&mut self) {
        self.stale = true;
        self.error = None;
        self.requested = false;
        self.generation = self.generation.wrapping_add(1);
        self.due = None;
        self.settled = false;
        self.auto_at = Some(Instant::now() + EDIT_DEBOUNCE);
        // Its examples are out of date; the worker returns with its fixed evidence.
        if let Some(running) = &self.running {
            running.cancel();
        }
    }

    pub(crate) fn cancel(&mut self) {
        self.settled = true;
        self.generation = self.generation.wrapping_add(1);
        self.requested = false;
        self.due = None;
        if let Some(running) = &self.running {
            running.cancel();
        }
    }

    /// Run supervised analysis; only this starts inference.
    pub(crate) fn request_analysis(&mut self, project: &Project) -> Option<AnalysisUpdate> {
        self.requested = true;
        self.refresh(project)
    }

    /// Bring the preview up to date now, where an analysis exists or was requested.
    pub(crate) fn refresh(&mut self, project: &Project) -> Option<AnalysisUpdate> {
        self.draft = None;
        self.queue(project, Duration::ZERO);
        self.launch(project)
    }

    /// Rebuild the preview once the current burst of sound edits settles.
    pub(crate) fn update_parameters(&mut self, project: &Project) {
        self.draft = None;
        self.queue(project, EDIT_DEBOUNCE);
    }

    /// Show sound that is still being dragged; the Project keeps its stored parameters.
    pub(crate) fn preview_parameters(&mut self, project: &Project, parameters: AutomixParameters) {
        self.draft = Some(parameters);
        self.queue(project, EDIT_DEBOUNCE);
    }

    fn queue(&mut self, project: &Project, delay: Duration) {
        if self.stale && self.preview.is_none() && !self.requested {
            return;
        }
        // Drag events belong to the next coalesced snapshot. Keep the current
        // snapshot installable until that boundary, even under continuous input.
        let replaces = delay.is_zero() && self.requested;
        if replaces {
            self.generation += 1;
        }
        let due = Instant::now() + delay;
        let first = self.due.is_none();
        self.due = Some(self.due.map_or(due, |old| old.min(due)));
        self.error = None;
        if let Some(running) = &self.running {
            // Parameter edits must not cancel initial source inference. At 70,
            // analyze has retained its facts and cancellation can preserve them.
            // Source files are read once per burst of edits; `finish` checks them again.
            if replaces || first && project.source_stamps().as_ref().ok() != Some(&running.sources)
            {
                running.cancel();
            }
        }
    }

    fn launch(&mut self, project: &Project) -> Option<AnalysisUpdate> {
        if self.running.is_some() || self.due.is_none_or(|due| Instant::now() < due) {
            return None;
        }
        if !self.requested {
            self.due = None;
            return self.rebuild(project).then_some(AnalysisUpdate::Rebuilt);
        }
        if self.preparing.is_some() {
            // Analyze continues from the evidence the preparation is producing.
            return None;
        }
        self.due = None;
        self.requested = false;
        match self.spawn(project, Work::Analyze(vec![])) {
            Ok((run, _)) => {
                self.prepared = Some(self.source_generation);
                self.settled = true;
                self.timings = None;
                self.running = Some(run);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        None
    }

    fn spawn(
        &mut self,
        project: &Project,
        work: Work,
    ) -> Result<(AnalysisRun, std::thread::JoinHandle<()>), String> {
        let snapshot =
            EditorAnalysisIdentity::capture(project).map_err(|error| error.to_string())?;
        let prepare_only = matches!(work, Work::Prepare);
        let draft = matches!(&work, Work::Analyze(drafts) if !drafts.is_empty());
        if !prepare_only {
            self.generation += 1;
        }
        let sources = project.source_stamps().map_err(|error| error.to_string())?;
        let cache_directory = crate::storage::working_directory(project.path())
            .map_err(|error| error.to_string())?
            .join("analysis-cache");
        let source_project = project.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let mut worker = std::mem::take(&mut self.worker);
        let feedback = Arc::new(Mutex::new(
            match work {
                Work::Prepare => "Preparing audio for analysis",
                Work::Analyze(_) => "Starting analysis",
            }
            .into(),
        ));
        let worker_feedback = feedback.clone();
        let (sender, result) = mpsc::channel();
        let thread = crate::worker_lifetime::spawn("cleanslate-analysis", move || {
            let report = |message: &str| {
                *worker_feedback.lock().unwrap_or_else(|e| e.into_inner()) = message.into();
            };
            let completed = match &work {
                Work::Prepare => worker
                    .prepare_fixed_evidence(
                        &source_project,
                        &cache_directory,
                        &worker_cancelled,
                        &report,
                    )
                    .map(|()| None),
                Work::Analyze(drafts) => worker
                    .analyze_with_drafts(
                        &source_project,
                        drafts,
                        &cache_directory,
                        &AtomicU8::new(0),
                        &worker_cancelled,
                        &report,
                    )
                    .map(Some),
            }
            .map_err(|e| {
                // The folder helps diagnose storage failures, not example feedback.
                if !prepare_only && worker.examples_rejected() {
                    e.to_string()
                } else {
                    format!("{e} (working folder '{}')", cache_directory.display())
                }
            });
            let _ = sender.send((completed, worker));
        })
        .map_err(|error| format!("Could not start analysis: {error}"))?;
        let run = AnalysisRun {
            started_at: Instant::now(),
            feedback,
            cancelled,
            generation: self.generation,
            source_generation: self.source_generation,
            sources,
            snapshot,
            draft,
            result,
        };
        Ok((run, thread))
    }

    /// Accept finished work, then start whatever is due.
    pub(crate) fn poll(&mut self, project: Option<&mut Project>) -> Option<AnalysisUpdate> {
        let Some(project) = project else {
            self.finish(None);
            self.due = None;
            return None;
        };
        self.finish_preparation();
        self.finish_check();
        self.check_examples(project);
        #[cfg(test)]
        let automatic = self.auto_prepare;
        #[cfg(not(test))]
        let automatic = true;
        if automatic {
            self.launch_auto(project);
        }
        let installed = self.finish(Some(&mut *project));
        let launched = self.launch(project);
        installed.or(launched)
    }

    /// Take the worker back once preparation ends; its outcome only warms the worker's caches.
    fn finish_preparation(&mut self) {
        let Some((run, _)) = &self.preparing else {
            return;
        };
        let worker = match run.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Ok((completed, worker)) => Some((completed.is_ok(), worker)),
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        let (run, _) = self.preparing.take().unwrap();
        if let Some((prepared, mut worker)) = worker
            && run.source_generation == self.source_generation
        {
            self.audio = worker.audio();
            if let Some(checked) = worker.take_checked() {
                self.install_check(checked);
            }
            // A failed preparation leaves the evidence of earlier sources in the worker.
            if prepared {
                self.suggestions = worker.suggestions().unwrap_or_default();
            }
            self.worker = worker;
        }
    }

    fn finish(&mut self, project: Option<&mut Project>) -> Option<AnalysisUpdate> {
        let result = match self.running.as_ref()?.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return None,
            result => result,
        };
        let run = self.running.take()?;
        let superseded = run.cancelled.load(Ordering::Relaxed) || run.generation != self.generation;
        let Ok((completed, worker)) = result else {
            if !superseded && !run.draft {
                self.error =
                    Some("Analysis worker stopped unexpectedly; previous preview retained.".into());
            }
            return None;
        };
        if run.source_generation == self.source_generation {
            // A superseded run saw older examples; the check covers the current ones.
            if !superseded {
                self.rejected_examples = worker.rejected_examples().to_vec();
            }
            self.audio = worker.audio().or(self.audio.take());
            self.worker = worker;
        }
        let project = project.filter(|project| !superseded && run.snapshot.matches(project))?;
        let analysis = match completed {
            Ok(Some(analysis)) => analysis,
            Ok(None) => return None,
            Err(_) if run.draft => return None,
            Err(error) => {
                self.error = Some(error);
                self.stale = true;
                return None;
            }
        };
        let effective = if run.draft {
            None
        } else {
            match analysis.install(project, &mut self.cache, None) {
                Ok(effective) => Some(effective),
                Err(error) => {
                    self.error = Some(error.to_string());
                    return None;
                }
            }
        };
        let timings = &analysis.timings;
        self.timings = Some([
            ("Total analysis", run.elapsed().as_secs_f64()),
            ("Source checks", timings.source_validation_ms / 1000.0),
            ("Audio preparation", timings.audio_preparation_ms / 1000.0),
            ("Examples", timings.reference_readiness_ms / 1000.0),
            ("Speaker analysis", timings.ownership_ms / 1000.0),
            (
                "Timeline",
                (timings.temporal_ms + timings.overview_ms) / 1000.0,
            ),
        ]);
        let Some(effective) = effective else {
            self.result = Some(analysis);
            return self.rebuild(project).then_some(AnalysisUpdate::Drafted);
        };
        self.preview = Some(analysis.preview(project, &effective));
        self.effective = Some(effective);
        self.result = Some(analysis);
        self.stale = false;
        self.error = None;
        Some(AnalysisUpdate::Installed)
    }

    /// Re-evaluate envelopes from the retained analysis. Returns whether they changed.
    pub(crate) fn rebuild(&mut self, project: &Project) -> bool {
        let Some(analysis) = &self.result else {
            return false;
        };
        let parameters = self.draft.unwrap_or(project.parameters());
        match analysis.evaluate(project, parameters, &mut self.cache, None) {
            Ok(effective) => {
                self.stale = !effective.analysis_current;
                self.preview = Some(analysis.preview(project, &effective));
                self.effective = Some(effective);
                true
            }
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }

    /// Whether the installed analysis and envelopes describe the project's current sources.
    pub(crate) fn can_render(&self, project: &Project) -> bool {
        !self.stale
            && !self.is_draft()
            && self
                .result
                .as_ref()
                .zip(self.effective.as_ref())
                .is_some_and(|(analysis, effective)| {
                    SupervisedRenderSnapshot::capture(project, analysis, effective).is_ok()
                })
    }

    /// Capture the analysis for a Final render, or say what must be finished first.
    pub(crate) fn current_snapshot(
        &self,
        project: &Project,
        editing: bool,
    ) -> Result<CurrentAnalysis, String> {
        let (Some(analysis), Some(effective)) = (&self.result, &self.effective) else {
            return Err("Final export requires current supervised analysis.".into());
        };
        if analysis.is_draft() {
            return Err(crate::editor_workflow::DRAFT_EXPORT.into());
        }
        if self.stale || editing || self.is_busy() {
            return Err("Finish editing and run Analyze before preparing WAV files.".into());
        }
        let snapshot = SupervisedRenderSnapshot::capture(project, analysis, effective)
            .map_err(|error| error.to_string())?;
        Ok(CurrentAnalysis {
            analysis: analysis.clone(),
            effective: effective.clone(),
            snapshot,
        })
    }

    /// The saved render can be delivered without another analysis.
    pub(crate) fn is_current(&self, project: &Project) -> bool {
        !self.stale
            && !self.is_draft()
            && !self.is_busy()
            && self
                .result
                .as_ref()
                .is_some_and(|result| result.snapshot.matches(project))
            && self.effective.as_ref().is_some_and(|e| e.analysis_current)
    }
}

#[cfg(test)]
impl AnalysisSession {
    pub(crate) fn with_result(
        analysis: Arc<EditorAnalysisResult>,
        effective: Arc<EffectiveEnvelopes>,
    ) -> Self {
        Self {
            result: Some(analysis),
            effective: Some(effective),
            ..Self::default()
        }
    }
    /// A worker that never reports, plus its cancellation flag.
    pub(crate) fn stall(&mut self) -> Arc<AtomicBool> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let (sender, result) = mpsc::channel();
        std::mem::forget(sender);
        self.running = Some(AnalysisRun {
            started_at: Instant::now(),
            feedback: Arc::default(),
            cancelled: cancelled.clone(),
            generation: self.generation,
            source_generation: self.source_generation,
            sources: vec![],
            snapshot: EditorAnalysisIdentity {
                key: String::new(),
                project: Default::default(),
            },
            draft: false,
            result,
        });
        cancelled
    }
    pub(crate) fn preparing_with_auto_start() -> Self {
        Self {
            auto_prepare: true,
            ..Self::default()
        }
    }
    pub(crate) fn worker_stats(&self) -> crate::OwnershipCacheStats {
        self.worker.stats()
    }
    pub(crate) fn inference_passes(&self) -> u64 {
        self.worker.stats().probability_passes
    }
    pub(crate) fn generations(&self) -> (u64, u64) {
        (self.generation, self.source_generation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TICKS_PER_SECOND, TimeRange};

    mod fixture {
        use crate as rust_app;
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/common/supervised_fixture.rs"
        ));
    }

    fn settle(session: &mut AnalysisSession, project: &mut Project) -> Vec<AnalysisUpdate> {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut updates = vec![];
        while session.is_busy() {
            updates.extend(session.poll(Some(&mut *project)));
            assert!(Instant::now() < deadline, "{:?}", session.error);
            std::thread::sleep(Duration::from_millis(2));
        }
        updates
    }

    /// Polls until preparation, checks and automatic analysis rest; counts installed analyses.
    fn idle(session: &mut AnalysisSession, project: &mut Project) -> usize {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut installed = 0;
        while session.is_preparing()
            || session.is_checking()
            || session.awaits_auto()
            || session.is_busy()
        {
            installed +=
                usize::from(session.poll(Some(&mut *project)) == Some(AnalysisUpdate::Installed));
            assert!(Instant::now() < deadline, "{:?}", session.error);
            std::thread::sleep(Duration::from_millis(2));
        }
        installed
    }

    #[test]
    fn analysis_installs_then_sound_and_example_edits_drive_staleness() {
        let (root, mut project, _audio) = fixture::session();
        let mut session = AnalysisSession::default();
        session.reset(Some(&project));
        assert!(session.stale, "saved examples still need an analysis");
        assert_eq!(session.refresh(&project), None);
        assert!(!session.is_busy(), "only an explicit request may analyze");

        session.request_analysis(&project);
        assert!(session.is_busy());
        assert!(session.current_snapshot(&project, false).is_err());
        assert_eq!(
            settle(&mut session, &mut project),
            [AnalysisUpdate::Installed]
        );
        assert!(session.is_current(&project) && session.timings.is_some());
        assert!(session.current_snapshot(&project, false).is_ok());
        assert!(session.current_snapshot(&project, true).is_err());

        let before = session.envelopes();
        let mut parameters = project.parameters();
        parameters.attenuation_db = -40.0;
        project.set_parameters(parameters).unwrap();
        session.update_parameters(&project);
        assert_eq!(
            settle(&mut session, &mut project),
            [AnalysisUpdate::Rebuilt]
        );
        assert_ne!(session.envelopes(), before);
        assert!(session.is_current(&project));

        // The level switch takes the same path; the worker is not needed again.
        for on in [false, true] {
            parameters.level_match = on;
            project.set_parameters(parameters).unwrap();
            session.update_parameters(&project);
            assert_eq!(
                settle(&mut session, &mut project),
                [AnalysisUpdate::Rebuilt]
            );
            let levels = &session.effective.as_ref().unwrap().levels;
            assert_eq!(levels.len(), if on { 2 } else { 0 });
            assert!(session.current_snapshot(&project, false).is_ok());
        }

        project
            .add_reference_label(
                TimeRange::new(3 * TICKS_PER_SECOND, 13 * TICKS_PER_SECOND / 4).unwrap(),
                vec![project.sources[0].speaker_id],
                &[],
            )
            .unwrap();
        session.mark_stale();
        assert!(session.stale && !session.is_current(&project));
        assert!(session.preview.is_some(), "the last preview stays visible");

        session.sources_added();
        assert!(session.stale && session.preview.is_none() && session.envelopes().is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reset_sources_added_and_mark_stale_clear_stale_errors() {
        let mut session = AnalysisSession {
            error: Some("stale failure".into()),
            timings: Some([("Total", 1.0); 6]),
            ..Default::default()
        };
        session.mark_stale();
        assert!(session.error.is_none());
        assert!(session.timings.is_some());

        session.error = Some("stale failure".into());
        session.sources_added();
        assert!(session.error.is_none());
        assert!(session.timings.is_none());

        session.error = Some("stale failure".into());
        session.timings = Some([("Total", 2.0); 6]);
        session.reset(None);
        assert!(session.error.is_none());
        assert!(session.timings.is_none());
    }

    #[test]
    fn rejected_examples_stay_marked_until_an_analysis_accepts_them() {
        let (root, mut project, _audio) = fixture::session();
        // Speaker 0 is silent from 0.25 to 0.5 seconds.
        let quiet = project
            .add_reference_label(
                TimeRange::new(TICKS_PER_SECOND / 4, TICKS_PER_SECOND / 2).unwrap(),
                vec![project.sources[0].speaker_id],
                &[],
            )
            .unwrap();
        let mut session = AnalysisSession::default();
        session.request_analysis(&project);
        settle(&mut session, &mut project);
        assert_eq!(session.rejected_examples(), [quiet]);
        let error = session.error.clone().unwrap();
        assert!(
            error.starts_with("Your examples need fixing") && error.contains("0:00–0:00"),
            "{error}"
        );

        project.remove_reference_label(quiet).unwrap();
        session.mark_stale();
        session.request_analysis(&project);
        assert_eq!(
            session.rejected_examples(),
            [quiet],
            "kept while the next run works"
        );
        settle(&mut session, &mut project);
        assert!(session.rejected_examples().is_empty() && session.error.is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelled_and_superseded_work_cannot_install() {
        let (root, mut project, _audio) = fixture::session();
        let mut session = AnalysisSession::default();
        session.request_analysis(&project);
        session.cancel();
        assert_eq!(settle(&mut session, &mut project), []);
        assert!(session.preview.is_none() && session.error.is_none());

        // An example edit lets the worker finish for its cache, but not install.
        session.request_analysis(&project);
        session.mark_stale();
        assert_eq!(settle(&mut session, &mut project), []);
        assert!(session.stale && session.preview.is_none() && session.error.is_none());

        // A repeated request replaces the first run instead of queueing behind its result.
        session.request_analysis(&project);
        let first = session.running.as_ref().unwrap().cancelled.clone();
        session.request_analysis(&project);
        assert!(first.load(Ordering::Relaxed));
        assert_eq!(
            settle(&mut session, &mut project),
            [AnalysisUpdate::Installed]
        );

        let flag = session.stall();
        session.reset(Some(&project));
        assert!(flag.load(Ordering::Relaxed));
        let flag = session.stall();
        session.suspend();
        assert!(flag.load(Ordering::Relaxed) && !session.is_busy());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn opened_sources_prepare_in_background_and_analyze_reuses_them() {
        let (root, mut project, _audio) = fixture::session();
        let mut session = AnalysisSession::preparing_with_auto_start();
        session.reset(Some(&project));
        session.prepare(&project);
        assert!(session.is_preparing() && !session.is_busy());
        assert!(
            session.running().is_none(),
            "nobody waits for preparation yet"
        );
        assert!(session.preparation_stage().is_some());

        // A cancelled Analyze request leaves the preparation running.
        session.request_analysis(&project);
        assert!(session.running().is_some() && session.preparation_stage().is_none());
        session.cancel();
        assert!(session.running().is_none() && session.is_preparing());

        // Analyze waits for the preparation, then starts from its evidence.
        session.request_analysis(&project);
        assert_eq!(
            settle(&mut session, &mut project),
            [AnalysisUpdate::Installed]
        );
        assert!(!session.is_preparing());
        let stats = session.worker_stats();
        assert_eq!(stats.fixed_vad_preparations, 1);
        assert_eq!(stats.fixed_acoustic_preparations, 1);
        assert_eq!(session.suggestions.solos.len(), project.sources.len());
        session.prepare(&project);
        assert!(
            !session.is_preparing(),
            "analyzed sources need no preparation"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn examples_are_checked_as_they_change_without_analyzing() {
        let (root, mut project, _audio) = fixture::session();
        let mut session = AnalysisSession::preparing_with_auto_start();
        session.reset(Some(&project));
        session.prepare(&project);
        let checked = |session: &mut AnalysisSession, project: &mut Project| {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                session.poll(Some(&mut *project));
                if !session.is_preparing() && !session.is_checking() {
                    return session.example_report().unwrap().clone();
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        assert!(checked(&mut session, &mut project).ready());

        // Speaker 0 is silent here.
        let quiet = project
            .add_reference_label(
                TimeRange::new(TICKS_PER_SECOND / 4, TICKS_PER_SECOND / 2).unwrap(),
                vec![project.sources[0].speaker_id],
                &[],
            )
            .unwrap();
        session.mark_stale();
        assert_eq!(checked(&mut session, &mut project).failed_labels, [quiet]);
        assert_eq!(session.rejected_examples(), [quiet]);
        assert!(session.result.is_none(), "checking never analyzes");

        project.remove_reference_label(quiet).unwrap();
        assert!(checked(&mut session, &mut project).ready());
        assert!(session.rejected_examples().is_empty());
        session.reset(Some(&project));
        assert!(session.example_report().is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn examples_start_and_update_analysis_without_a_request() {
        let (root, mut project, _audio) = fixture::session();
        let mut session = AnalysisSession::preparing_with_auto_start();
        session.reset(Some(&project));
        session.prepare(&project);
        assert_eq!(idle(&mut session, &mut project), 1);
        assert!(session.is_current(&project));

        // Rapid edits coalesce into one run, and export stays blocked meanwhile.
        for start in [6, 7] {
            project
                .add_reference_label(
                    TimeRange::new(
                        start * TICKS_PER_SECOND / 4,
                        (start + 1) * TICKS_PER_SECOND / 4,
                    )
                    .unwrap(),
                    vec![],
                    &[],
                )
                .unwrap();
            session.mark_stale();
            assert!(session.auto_at.unwrap() <= Instant::now() + EDIT_DEBOUNCE);
            session.poll(Some(&mut project));
            assert!(session.running().is_none(), "debounced");
            assert!(session.current_snapshot(&project, false).is_err());
            assert!(session.preview.is_some(), "the last preview stays");
        }
        assert_eq!(idle(&mut session, &mut project), 1);
        assert!(session.current_snapshot(&project, false).is_ok());

        // Paused: edits leave the preview stale until resumed.
        session.set_auto_update(false);
        let added = project.reference_labels().last().unwrap().id;
        project.remove_reference_label(added).unwrap();
        session.mark_stale();
        assert_eq!(idle(&mut session, &mut project), 0);
        assert!(session.stale && !session.is_current(&project));
        session.set_auto_update(true);
        assert_eq!(idle(&mut session, &mut project), 1);

        // A cancelled run is not restarted until the examples change.
        project.undo_reference_labels().unwrap();
        session.mark_stale();
        session.cancel();
        assert_eq!(idle(&mut session, &mut project), 0);
        assert!(session.stale);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn one_track_analyzes_itself_from_one_speech_and_one_room_tone_example() {
        let (root, two_tracks, _audio) = fixture::session();
        let mut project = Project::create(
            root.join("one-track.cleanslate"),
            two_tracks.source_paths()[..1].to_vec(),
        )
        .unwrap();
        project.set_supplied_alignment(true).unwrap();
        let speaker = project.sources[0].speaker_id;
        let mut session = AnalysisSession::preparing_with_auto_start();
        session.reset(Some(&project));
        session.prepare(&project);
        assert_eq!(idle(&mut session, &mut project), 0);

        // Room tone alone is not enough, and no doomed run is attempted.
        project
            .add_reference_label(
                TimeRange::new(0, TICKS_PER_SECOND / 4).unwrap(),
                vec![],
                &[],
            )
            .unwrap();
        session.mark_stale();
        assert_eq!(idle(&mut session, &mut project), 0);
        let report = session.example_report().unwrap();
        assert!(report.room_tone && report.missing_speakers == [speaker]);
        assert!(session.result.is_none() && session.error.is_none());

        // The track's speaker talks from 0.5 to 1.5 seconds.
        project
            .add_reference_label(
                TimeRange::new(TICKS_PER_SECOND / 2, TICKS_PER_SECOND * 3 / 2).unwrap(),
                vec![speaker],
                &[],
            )
            .unwrap();
        session.mark_stale();
        assert_eq!(idle(&mut session, &mut project), 1, "{:?}", session.error);
        assert!(session.example_report().unwrap().ready());
        assert!(session.is_current(&project));
        assert!(session.current_snapshot(&project, false).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The two-speaker fixture without the owner's examples, and what the picker would offer.
    fn unmarked() -> (
        std::path::PathBuf,
        Project,
        crate::example_suggestions::ExampleSuggestions,
    ) {
        let (root, mut project, _audio) = fixture::session();
        let range = |speakers: &[crate::SpeakerId]| {
            let mut labels = project.reference_labels().iter();
            let label = labels.find(|label| label.active_speakers == speakers);
            label.unwrap().range
        };
        let suggestions = crate::example_suggestions::ExampleSuggestions {
            room_tone: Some(range(&[])),
            solos: project
                .sources
                .iter()
                .map(|source| vec![range(&[source.speaker_id])])
                .collect(),
        };
        project.replace_reference_labels(vec![]).unwrap();
        (root, project, suggestions)
    }

    /// Polls until the evidence and checks rest, with `suggestions` in place of the picker's.
    fn drafted(
        session: &mut AnalysisSession,
        project: &mut Project,
        suggestions: &crate::example_suggestions::ExampleSuggestions,
    ) -> Vec<AnalysisUpdate> {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut updates = vec![];
        while session.is_preparing()
            || session.is_checking()
            || session.awaits_auto()
            || session.is_busy()
        {
            // Preparation replaces these with what it finds in the short fixture.
            session.suggestions = suggestions.clone();
            session.hold_auto(session.is_preparing());
            updates.extend(session.poll(Some(&mut *project)));
            assert!(Instant::now() < deadline, "{:?}", session.error);
            std::thread::sleep(Duration::from_millis(2));
        }
        updates
    }

    #[test]
    fn a_draft_plays_without_touching_the_project_and_cannot_be_exported() {
        let (root, mut project, suggestions) = unmarked();
        let saved = std::fs::read(project.path()).unwrap();
        let before = project.result().clone();
        let mut session = AnalysisSession::preparing_with_auto_start();
        session.reset(Some(&project));
        session.prepare(&project);
        assert_eq!(
            drafted(&mut session, &mut project, &suggestions),
            [AnalysisUpdate::Drafted]
        );
        assert!(session.is_draft() && session.preview.is_some() && !session.stale);
        let draft = session.result.clone().unwrap();
        assert_eq!(draft.drafts.len(), 3);
        assert!(!draft.temporal.regions().iter().any(|r| r.human_truth));
        assert!(session.worker.last_completed().is_none());

        // Nothing of it is in the project, on disk or in its undo history.
        assert_eq!(std::fs::read(project.path()).unwrap(), saved);
        assert!(project.reference_labels().is_empty());
        assert_eq!(project.result(), &before);

        assert!(!session.can_render(&project) && !session.is_current(&project));
        let refused = session.current_snapshot(&project, false).err().unwrap();
        assert!(refused.contains("Confirm the examples"), "{refused}");
        let mut envelopes = EffectiveEnvelopeCache::default();
        assert!(draft.install(&mut project, &mut envelopes, None).is_err());
        assert_eq!(project.result(), &before);

        // Sound dials work on a draft and leave it one.
        let heard = session.envelopes();
        let mut parameters = project.parameters();
        parameters.attenuation_db = -40.0;
        project.set_parameters(parameters).unwrap();
        session.update_parameters(&project);
        assert_eq!(
            settle(&mut session, &mut project),
            [AnalysisUpdate::Rebuilt]
        );
        assert!(session.is_draft() && session.envelopes() != heard);

        // The owner's own example replaces that speaker's automatic one.
        let speaker = project.sources[0].speaker_id;
        project
            .add_reference_label(suggestions.solos[0][0], vec![speaker], &[])
            .unwrap();
        session.mark_stale();
        assert_eq!(
            drafted(&mut session, &mut project, &suggestions),
            [AnalysisUpdate::Drafted]
        );
        let mixed = session.result.clone().unwrap();
        assert!(mixed.drafts.iter().all(|d| d.speaker != Some(speaker)));
        assert_eq!(mixed.drafts.len(), 2);

        // Once the owner has marked everything, the ordinary analysis runs and can export.
        // Undo steps through the owner's edits only.
        assert!(project.undo_reference_labels().unwrap());
        assert!(project.undo_reference_labels().unwrap());
        assert_eq!(project.reference_labels().len(), 3);
        session.mark_stale();
        assert_eq!(
            drafted(&mut session, &mut project, &suggestions),
            [AnalysisUpdate::Installed]
        );
        assert!(!session.is_draft() && session.can_render(&project));
        assert!(session.current_snapshot(&project, false).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_wrong_draft_example_does_not_force_its_range() {
        let (root, mut project, mut suggestions) = unmarked();
        // Beside the correct examples, speaker 1 is said to talk where only speaker 0 does.
        let wrong = TimeRange::new(3 * TICKS_PER_SECOND, 13 * TICKS_PER_SECOND / 4).unwrap();
        suggestions.solos[1].push(wrong);
        let mut session = AnalysisSession::preparing_with_auto_start();
        session.reset(Some(&project));
        session.prepare(&project);
        drafted(&mut session, &mut project, &suggestions);
        let states = |session: &AnalysisSession| {
            let temporal = &session.result.as_ref().unwrap().temporal;
            temporal.states_at(wrong.start + TICKS_PER_SECOND / 8)
        };
        let draft = states(&session).unwrap();
        assert!(session.is_draft());
        let result = session.result.as_ref().unwrap();
        assert!(!result.temporal.regions().iter().any(|r| r.human_truth));
        // The same range marked by the owner decides exactly what they said.
        let speaker = project.sources[1].speaker_id;
        project
            .add_reference_label(wrong, vec![speaker], &[])
            .unwrap();
        session.mark_stale();
        drafted(&mut session, &mut project, &suggestions);
        let told = states(&session).unwrap();
        use crate::TemporalTrackState::{Absent, Owned};
        assert_eq!(told, [Absent, Owned]);
        assert_ne!(draft, told);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn drafts_stop_with_the_session_and_fail_quietly() {
        let (root, mut project, suggestions) = unmarked();
        let started = |session: &mut AnalysisSession, project: &mut Project| {
            session.set_auto_update(true);
            session.hold_auto(false);
            session.mark_stale();
            let deadline = Instant::now() + Duration::from_secs(30);
            while session.running.is_none() {
                session.suggestions = suggestions.clone();
                session.poll(Some(&mut *project));
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            let run = session.running.as_ref().unwrap();
            assert!(run.draft);
            run.cancelled.clone()
        };
        let mut session = AnalysisSession::preparing_with_auto_start();
        session.reset(Some(&project));
        session.set_auto_update(false);
        session.prepare(&project);
        assert_eq!(drafted(&mut session, &mut project, &suggestions), []);
        assert!(session.result.is_none(), "Auto-update is off");

        for stop in [
            AnalysisSession::cancel as fn(&mut AnalysisSession),
            |session: &mut AnalysisSession| session.set_auto_update(false),
        ] {
            let cancelled = started(&mut session, &mut project);
            stop(&mut session);
            assert!(cancelled.load(Ordering::Relaxed));
            assert_eq!(drafted(&mut session, &mut project, &suggestions), []);
            assert!(session.result.is_none() && session.error.is_none());
        }
        // A source load that is itself cancelled gives the draft back.
        let cancelled = started(&mut session, &mut project);
        session.suspend();
        assert!(cancelled.load(Ordering::Relaxed) && session.running.is_none());
        assert_eq!(
            drafted(&mut session, &mut project, &suggestions),
            [AnalysisUpdate::Drafted]
        );
        // Changed sources drop it.
        let cancelled = started(&mut session, &mut project);
        session.reset(Some(&project));
        assert!(cancelled.load(Ordering::Relaxed) && !session.is_draft());
        settle(&mut session, &mut project);
        session.prepare(&project);
        session.set_auto_update(false);
        assert_eq!(drafted(&mut session, &mut project, &suggestions), []);

        // Digital silence as room tone is fine, but nobody talks in this solo.
        let mut silent = suggestions.clone();
        silent.solos[0] = vec![suggestions.room_tone.unwrap()];
        silent.room_tone = Some(suggestions.solos[0][0]);
        session.set_auto_update(true);
        session.mark_stale();
        assert_eq!(drafted(&mut session, &mut project, &silent), []);
        assert!(session.result.is_none() && session.error.is_none());
        started(&mut session, &mut project);
        assert_eq!(
            drafted(&mut session, &mut project, &suggestions),
            [AnalysisUpdate::Drafted]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_deleted_last_example_keeps_the_stale_preview_until_it_is_restored() {
        let (root, mut project, _audio) = fixture::session();
        let mut session = AnalysisSession::preparing_with_auto_start();
        session.reset(Some(&project));
        session.prepare(&project);
        assert_eq!(idle(&mut session, &mut project), 1);
        let preview = session.preview.clone();
        assert!(preview.is_some());
        let speaker = project.sources[1].speaker_id;
        let example = |project: &Project, speakers: &[crate::SpeakerId]| {
            project
                .reference_labels()
                .iter()
                .find(|label| label.active_speakers == speakers)
                .unwrap()
                .id
        };
        // Blocked: nothing ran, the last preview is shown stale and cannot be exported.
        let blocked = |session: &mut AnalysisSession, project: &mut Project| {
            assert_eq!(idle(session, project), 0, "an example is missing");
            assert!(session.stale && session.error.is_none());
            assert_eq!(session.preview, preview);
            assert!(!session.can_render(project));
            assert!(session.current_snapshot(project, false).is_err());
            session.example_report().unwrap().clone()
        };
        let resumed = |session: &mut AnalysisSession, project: &mut Project| {
            assert!(session.running().is_none(), "debounced");
            assert_eq!(idle(session, project), 1, "{:?}", session.error);
            assert!(session.is_current(project));
            assert!(session.current_snapshot(project, false).is_ok());
        };

        // Deleting a speaker's only solo example cancels the run in flight.
        session.request_analysis(&project);
        let in_flight = session.running.as_ref().unwrap().cancelled.clone();
        project
            .remove_reference_label(example(&project, &[speaker]))
            .unwrap();
        session.mark_stale();
        assert!(in_flight.load(Ordering::Relaxed));
        assert_eq!(
            blocked(&mut session, &mut project).missing_speakers,
            [speaker]
        );

        // Undo restores the example and analysis resumes; redo removes it again.
        assert!(project.undo_reference_labels().unwrap());
        session.mark_stale();
        resumed(&mut session, &mut project);
        assert!(project.redo_reference_labels().unwrap());
        session.mark_stale();
        assert_eq!(
            blocked(&mut session, &mut project).missing_speakers,
            [speaker]
        );
        assert!(project.undo_reference_labels().unwrap());
        session.mark_stale();
        resumed(&mut session, &mut project);

        // The only room-tone example, restored by marking it again.
        project
            .remove_reference_label(example(&project, &[]))
            .unwrap();
        session.mark_stale();
        let report = blocked(&mut session, &mut project);
        assert!(!report.room_tone && report.missing_speakers.is_empty());
        project
            .add_reference_label(
                TimeRange::new(0, TICKS_PER_SECOND / 4).unwrap(),
                vec![],
                &[],
            )
            .unwrap();
        session.mark_stale();
        resumed(&mut session, &mut project);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn source_changes_and_close_cancel_preparation() {
        let (root, project, _audio) = fixture::session();
        let mut session = AnalysisSession::preparing_with_auto_start();
        let preparation = |session: &mut AnalysisSession| {
            session.prepare(&project);
            session.preparing.as_ref().unwrap().0.cancelled.clone()
        };
        let opened = preparation(&mut session);
        session.reset(Some(&project));
        assert!(opened.load(Ordering::Relaxed) && !session.is_preparing());

        // A source load stops preparation; when it is cancelled, preparation starts again.
        let loading = preparation(&mut session);
        session.suspend();
        assert!(loading.load(Ordering::Relaxed) && !session.is_preparing());

        let closing = preparation(&mut session);
        session.stop_preparation();
        assert!(closing.load(Ordering::Relaxed) && !session.is_preparing());

        // Unaligned sources are not prepared.
        let mut unaligned = project.clone();
        unaligned.set_supplied_alignment(false).unwrap();
        session.reset(Some(&unaligned));
        session.prepare(&unaligned);
        assert!(!session.is_preparing());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn worker_start_failure_reports_and_stays_idle() {
        let (root, project, _audio) = fixture::session();
        let mut session = AnalysisSession::default();
        crate::worker_lifetime::fail_next_spawn();
        session.request_analysis(&project);
        assert!(!session.is_busy());
        assert!(session.error.as_deref().unwrap().contains("start analysis"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
