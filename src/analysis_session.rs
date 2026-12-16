//! Supervised analysis and the effective envelopes of the open Project.
//!
//! Owns the worker, its cancellation and the generations that decide whether a
//! finished result may still be installed. The window reads the display fields and
//! asks for transitions; it never decides which result is current.
use crate::{
    AnalysisPreview, AutomixParameters, EditorAnalysisIdentity, EditorAnalysisResult,
    EditorAnalysisWorker, EffectiveEnvelopeCache, EffectiveEnvelopes, GainEnvelope, GainPointDrag,
    Project, SourceStamp, SupervisedRenderSnapshot,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// Sound edits arrive continuously while a control is dragged.
pub(crate) const EDIT_DEBOUNCE: Duration = Duration::from_millis(40);

pub(crate) type AnalysisTimings = [(&'static str, f64); 6];

/// What changed in the session; the new state is in its display fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnalysisUpdate {
    /// A worker result was accepted as the current analysis.
    Installed,
    /// Envelopes were rebuilt from the retained analysis.
    Rebuilt,
}

/// Everything a Final render needs, captured while it is known to be current.
pub(crate) struct CurrentAnalysis {
    pub analysis: Arc<EditorAnalysisResult>,
    pub effective: Arc<EffectiveEnvelopes>,
    pub snapshot: SupervisedRenderSnapshot,
}

type Completed = (
    Result<Arc<EditorAnalysisResult>, String>,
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

#[derive(Default)]
pub(crate) struct AnalysisSession {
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
    due: Option<Instant>,
    requested: bool,
    generation: u64,
    source_generation: u64,
    worker: EditorAnalysisWorker,
    cache: EffectiveEnvelopeCache,
}

impl AnalysisSession {
    pub(crate) fn running(&self) -> Option<&AnalysisRun> {
        self.running.as_ref()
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
        self.clear_results();
        self.cache = EffectiveEnvelopeCache::default();
        self.source_generation += 1;
        self.generation += 1;
        self.due = None;
        if let Some(running) = &self.running {
            running.cancel();
        }
    }

    /// A validated recording joined the Project; earlier evidence no longer covers it.
    pub(crate) fn sources_added(&mut self) {
        self.source_generation += 1;
        self.suspend();
        self.clear_results();
        self.stale = true;
    }

    /// Stop work that a source load is about to replace, keeping the shown preview.
    pub(crate) fn suspend(&mut self) {
        self.due = None;
        self.generation += 1;
        self.running = None;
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
        self.requested = false;
        self.generation = self.generation.wrapping_add(1);
        self.due = None;
    }

    pub(crate) fn cancel(&mut self) {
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
        self.due = None;
        if !self.requested {
            return self.rebuild(project).then_some(AnalysisUpdate::Rebuilt);
        }
        self.requested = false;
        if let Err(error) = self.start(project) {
            self.error = Some(error);
        }
        None
    }

    fn start(&mut self, project: &Project) -> Result<(), String> {
        let snapshot =
            EditorAnalysisIdentity::capture(project).map_err(|error| error.to_string())?;
        self.generation += 1;
        let sources = project.source_stamps().map_err(|error| error.to_string())?;
        // Keyed by source fingerprint, so every copy of a project shares the decoded audio.
        let cache_directory = crate::storage::root()
            .map_err(|error| error.to_string())?
            .join("analysis-cache");
        let source_project = project.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let mut worker = std::mem::take(&mut self.worker);
        let feedback = Arc::new(Mutex::new("Starting analysis".into()));
        let worker_feedback = feedback.clone();
        let (sender, result) = mpsc::channel();
        crate::worker_lifetime::spawn("cleanslate-analysis", move || {
            let completed = worker
                .analyze_with_feedback(
                    &source_project,
                    &cache_directory,
                    &AtomicU8::new(0),
                    &worker_cancelled,
                    &|message| {
                        *worker_feedback.lock().unwrap_or_else(|e| e.into_inner()) = message.into();
                    },
                )
                .map_err(|e| {
                    format!(
                        "Analysis failed (working folder '{}'): {e}",
                        cache_directory.display()
                    )
                });
            let _ = sender.send((completed, worker));
        })
        .map_err(|error| format!("Could not start analysis: {error}"))?;
        self.timings = None;
        self.running = Some(AnalysisRun {
            started_at: Instant::now(),
            feedback,
            cancelled,
            generation: self.generation,
            source_generation: self.source_generation,
            sources,
            snapshot,
            result,
        });
        self.error = None;
        Ok(())
    }

    /// Accept finished work, then start whatever is due.
    pub(crate) fn poll(&mut self, project: Option<&mut Project>) -> Option<AnalysisUpdate> {
        let Some(project) = project else {
            self.finish(None);
            self.due = None;
            return None;
        };
        let installed = self.finish(Some(&mut *project));
        let launched = self.launch(project);
        installed.or(launched)
    }

    fn finish(&mut self, project: Option<&mut Project>) -> Option<AnalysisUpdate> {
        let result = match self.running.as_ref()?.result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return None,
            result => result,
        };
        let run = self.running.take()?;
        let superseded = run.cancelled.load(Ordering::Relaxed) || run.generation != self.generation;
        let Ok((completed, worker)) = result else {
            if !superseded {
                self.error =
                    Some("Analysis worker stopped unexpectedly; previous preview retained.".into());
            }
            return None;
        };
        if run.source_generation == self.source_generation {
            self.worker = worker;
        }
        let project = project.filter(|project| !superseded && run.snapshot.matches(project))?;
        let analysis = match completed {
            Ok(analysis) => analysis,
            Err(error) => {
                self.error = Some(error);
                self.stale = true;
                return None;
            }
        };
        let effective = match analysis.install(project, &mut self.cache, None) {
            Ok(effective) => effective,
            Err(error) => {
                self.error = Some(error.to_string());
                return None;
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
        let result = crate::editor_workflow::fade_settings(parameters).and_then(|settings| {
            self.cache
                .update(project, &analysis.temporal, settings, None)
        });
        match result {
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

    /// Show an uncommitted gain drag. Returns whether the envelopes changed.
    pub(crate) fn preview_gain_drag(&mut self, project: &Project, drag: &GainPointDrag) -> bool {
        let (Some(analysis), Some(shown)) = (&self.result, &self.effective) else {
            return false;
        };
        let Some((index, source)) = project
            .sources
            .iter()
            .enumerate()
            .find(|(_, source)| source.track_id == drag.track())
        else {
            return false;
        };
        let result = project
            .validate_dragged_gain(drag.draft())
            .map_err(crate::RenderBlocker::from)
            .and_then(|()| shown.with_track_draft(index, source, &drag.draft().constraints));
        match result {
            Ok(effective) => {
                if let Some(preview) = &mut self.preview {
                    preview.envelopes = effective.envelopes.clone();
                } else {
                    self.preview = Some(analysis.preview(project, &effective));
                }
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
            result,
        });
        cancelled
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
    fn dragging_gain_rebuilds_only_its_track_until_the_commit() {
        let (root, mut project, _audio) = fixture::session();
        let mut session = AnalysisSession::default();
        session.request_analysis(&project);
        settle(&mut session, &mut project);
        let track = project.sources[0].track_id;
        let range = TimeRange::new(TICKS_PER_SECOND, 2 * TICKS_PER_SECOND).unwrap();
        let edit = project
            .region_gain_edit(track, range, crate::GainRegionAction::Attenuate(0.5))
            .unwrap();
        project.commit_gain_edit(edit).unwrap();
        assert!(session.rebuild(&project));
        let installed = session.effective.clone().unwrap();
        let saved = std::fs::read(project.path()).unwrap();

        let mut drag = GainPointDrag::begin(&project, track, 1, 0).unwrap();
        for step in 1..=50 {
            drag.move_to(TICKS_PER_SECOND + step, 0.5 - step as f32 / 100.0)
                .unwrap();
            assert!(session.preview_gain_drag(&project, &drag));
        }
        let shown = session.effective.clone().unwrap();
        assert_ne!(shown.envelopes[0], installed.envelopes[0]);
        for (before, after) in installed
            .envelopes
            .iter()
            .zip(shown.envelopes.iter())
            .skip(1)
        {
            assert!(Arc::ptr_eq(
                before.effective.as_ref().unwrap(),
                after.effective.as_ref().unwrap()
            ));
        }
        assert!(session.current_snapshot(&project, false).is_err());
        assert_eq!(std::fs::read(project.path()).unwrap(), saved);

        project.commit_gain_edit(drag.finish()).unwrap();
        assert!(session.rebuild(&project));
        assert_eq!(
            session.effective.as_ref().unwrap().envelopes,
            shown.envelopes
        );
        assert!(session.is_current(&project));
        assert!(project.undo_gain_edit().unwrap());
        assert_eq!(project.manual_gain_edits()[0].points[0].gain, 0.5);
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
    fn a_reopened_copy_reuses_the_decoded_analysis_audio() {
        let (root, mut project, _audio) = fixture::session();
        // Every decoded analysis copy of these sources in working storage, with its write time.
        let decoded = |project: &Project| {
            let mut found = vec![];
            let mut folders = vec![crate::storage::root().unwrap()];
            while let Some(folder) = folders.pop() {
                for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        folders.push(path);
                    } else if path.file_name() == Some("identity.json".as_ref())
                        && std::fs::read_to_string(&path).is_ok_and(|identity| {
                            project
                                .sources
                                .iter()
                                .any(|source| identity.contains(&source.fingerprint))
                        })
                    {
                        found.push((path.clone(), entry.metadata().unwrap().modified().unwrap()));
                    }
                }
            }
            found.sort();
            found
        };
        let mut session = AnalysisSession::default();
        session.request_analysis(&project);
        assert_eq!(settle(&mut session, &mut project), [AnalysisUpdate::Installed]);
        let first = decoded(&project);
        assert_eq!(first.len(), project.sources.len());

        // Opening a named project edits a new local copy at a new path.
        let mut reopened = Project::open(project.path()).unwrap();
        assert!(reopened.localize_for_editing().unwrap());
        let mut session = AnalysisSession::default();
        session.request_analysis(&reopened);
        assert_eq!(settle(&mut session, &mut reopened), [AnalysisUpdate::Installed]);
        assert_eq!(decoded(&reopened), first, "no source was decoded again");
        std::fs::remove_dir_all(reopened.path().parent().unwrap()).unwrap();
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
