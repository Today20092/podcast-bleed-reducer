//! Final render and WAV delivery for the open Project.
//!
//! Owns the export choices, both background workers, their cancellation and the
//! render generation that stops a sound edit from being published as if it were
//! current.
use crate::{
    ExportSettings, Project, PublishedSupervisedRender, RenderBlocker, RenderGeneration,
    RenderState, SourceStamp, SupervisedRenderSnapshot, analysis_session::CurrentAnalysis,
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
};

pub(crate) struct ExportDialog {
    pub settings: ExportSettings,
    pub destination: Option<PathBuf>,
}

/// A delivery to start as soon as its render is accepted.
pub(crate) type Delivery = (PathBuf, ExportSettings);

/// A worker ended.
pub(crate) struct ExportUpdate {
    pub message: String,
    pub deliver: Option<Delivery>,
}

struct Rendering {
    cancelled: Arc<AtomicBool>,
    progress: Arc<AtomicU8>,
    result: mpsc::Receiver<Result<PublishedSupervisedRender, String>>,
    snapshot: SupervisedRenderSnapshot,
    generation: u64,
    then: Option<Delivery>,
}

impl Drop for Rendering {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

struct Saving {
    cancelled: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<PathBuf, String>>,
}

impl Drop for Saving {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(crate) struct ExportSession {
    pub dialog: Option<ExportDialog>,
    /// Why the prepared WAV files cannot be delivered.
    pub error: Option<String>,
    generation: Arc<RenderGeneration>,
    rendering: Option<Rendering>,
    saving: Option<Saving>,
    /// Files the accepted render hashed, so the delivery it hands over need not hash them again.
    verified: Vec<SourceStamp>,
}

impl ExportSession {
    pub(crate) fn is_busy(&self) -> bool {
        self.rendering.is_some() || self.saving.is_some()
    }

    /// Percent of the running Final render.
    pub(crate) fn render_progress(&self) -> Option<u8> {
        self.rendering
            .as_ref()
            .map(|rendering| rendering.progress.load(Ordering::Relaxed))
    }

    pub(crate) fn is_rendering(&self) -> bool {
        self.rendering.is_some()
    }

    pub(crate) fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// The sound changed; a render or delivery already running may not publish.
    pub(crate) fn invalidate(&self) {
        self.generation.invalidate();
    }

    /// Ask both workers to stop. They still report, so the window learns the outcome.
    pub(crate) fn cancel(&mut self) {
        self.verified.clear();
        if let Some(rendering) = &mut self.rendering {
            rendering.then = None;
            rendering.cancelled.store(true, Ordering::Relaxed);
        }
        if let Some(saving) = &self.saving {
            saving.cancelled.store(true, Ordering::Relaxed);
        }
    }

    /// Render private WAV files from `current`, then optionally deliver them.
    pub(crate) fn prepare_render(
        &mut self,
        project: &Project,
        current: CurrentAnalysis,
        then: Option<Delivery>,
    ) -> Result<(), String> {
        let CurrentAnalysis {
            analysis,
            effective,
            snapshot,
        } = current;
        self.verified.clear();
        let project = project.clone();
        let gate = self.generation.clone();
        let generation = gate.current();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let destination = crate::storage::working_directory(project.path())
            .map_err(|error| error.to_string())?
            .join("renders")
            .join(format!("{}-{generation}-{nonce}", std::process::id()));
        let cancelled = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU8::new(0));
        let (sender, result) = mpsc::channel();
        let worker_cancel = cancelled.clone();
        let worker_progress = progress.clone();
        let worker_snapshot = snapshot.clone();
        crate::worker_lifetime::spawn("cleanslate-export", move || {
            let completed = (|| {
                // Publication compares the saved project file with this snapshot.
                project.flush_recovery()?;
                crate::prepare_render(
                    &project,
                    &analysis,
                    &effective,
                    &worker_snapshot,
                    &destination,
                    crate::ExportEncoding::Float32,
                    &worker_progress,
                    Some(&worker_cancel),
                )?
                .publish(&project, &gate, generation, Some(&worker_cancel))
            })()
            .map_err(|error: RenderBlocker| error.to_string());
            let _ = sender.send(completed);
        })
        .map_err(|error| format!("Could not start WAV preparation: {error}"))?;
        self.rendering = Some(Rendering {
            cancelled,
            progress,
            result,
            snapshot,
            generation,
            then,
        });
        Ok(())
    }

    /// Copy the prepared WAV files to `destination` in the order shown to the user.
    pub(crate) fn export_to(
        &mut self,
        project: &Project,
        (destination, settings): Delivery,
        source_order: Vec<usize>,
    ) -> Result<(), String> {
        let project = project.clone();
        let gate = self.generation.clone();
        let generation = gate.current();
        let verified = std::mem::take(&mut self.verified);
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancelled.clone();
        let (sender, result) = mpsc::channel();
        crate::worker_lifetime::spawn("cleanslate-export", move || {
            let completed = (|| {
                project.flush_recovery()?;
                crate::delivery::prepare_verified_export(
                    &project,
                    &destination,
                    settings,
                    &source_order,
                    &verified,
                    Some(&worker_cancel),
                )?
                .publish(&project, &gate, generation, Some(&worker_cancel))?;
                Ok(destination)
            })()
            .map_err(|error: RenderBlocker| error.to_string());
            let _ = sender.send(completed);
        })
        .map_err(|error| format!("Could not start WAV saving: {error}"))?;
        self.saving = Some(Saving { cancelled, result });
        Ok(())
    }

    /// Accept a finished render into `project`, or report a finished delivery.
    pub(crate) fn poll(&mut self, project: Option<&mut Project>) -> Option<ExportUpdate> {
        if let Some(saving) = &self.saving {
            let message = match received(&saving.result, "Saving WAV files stopped unexpectedly")? {
                Ok(destination) => format!("WAV files saved to {}", destination.display()),
                Err(error) => format!("WAV files were not saved: {error}"),
            };
            self.saving = None;
            return Some(ExportUpdate {
                message,
                deliver: None,
            });
        }
        let completed = received(
            &self.rendering.as_ref()?.result,
            "WAV preparation stopped unexpectedly",
        )?;
        let mut rendering = self.rendering.take()?;
        let mut deliver = None;
        let message = match completed {
            Err(error) => format!("WAV files could not be prepared: {error}"),
            Ok(artifact) => match project.filter(|project| {
                !rendering.cancelled.load(Ordering::Relaxed)
                    && self.generation.current() == rendering.generation
                    && rendering.snapshot.matches(project)
            }) {
                None => {
                    "Settings changed during WAV preparation. Previous output is still available."
                        .into()
                }
                Some(project) => {
                    let verified = artifact.verified().to_vec();
                    match artifact.accept(project) {
                        Err(error) => format!("WAV preparation failed validation: {error}"),
                        Ok(()) => {
                            self.check_prepared(project);
                            deliver = rendering.then.take();
                            if deliver.is_some() {
                                self.verified = verified;
                            }
                            "WAV files prepared · ready to save".into()
                        }
                    }
                }
            },
        };
        Some(ExportUpdate { message, deliver })
    }

    // Strong source/report/payload verification runs on the delivery worker.
    fn check_prepared(&mut self, project: &Project) {
        self.error = project
            .validate_interactive_sources()
            .err()
            .map(|error| error.to_string());
    }

    /// The prepared WAV files exist and nothing blocks their delivery.
    pub(crate) fn is_ready(&self, project: &Project) -> bool {
        !self.is_busy()
            && self.error.is_none()
            && project.sources.iter().all(|source| source.available)
            && matches!(project.render(), RenderState::Current { identity } if identity.is_file())
    }
}

/// None while the worker runs; a worker that vanished becomes `stopped`.
fn received<T>(
    receiver: &mpsc::Receiver<Result<T, String>>,
    stopped: &str,
) -> Option<Result<T, String>> {
    match receiver.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Err(stopped.into())),
    }
}

#[cfg(test)]
impl ExportSession {
    /// A delivery that never reports, plus its cancellation flag.
    pub(crate) fn stall(&mut self) -> Arc<AtomicBool> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let (sender, result) = mpsc::channel();
        std::mem::forget(sender);
        self.saving = Some(Saving {
            cancelled: cancelled.clone(),
            result,
        });
        cancelled
    }
    pub(crate) fn abandon(&mut self) {
        self.saving = None;
        self.rendering = None;
    }
    pub(crate) fn generation(&self) -> Arc<RenderGeneration> {
        self.generation.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EditorAnalysisWorker, analysis_session::AnalysisSession};
    use std::time::{Duration, Instant};

    mod fixture {
        use crate as rust_app;
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/common/supervised_fixture.rs"
        ));
    }

    fn analyzed() -> (PathBuf, Project, AnalysisSession) {
        let (root, mut project, audio) = fixture::session();
        let analysis = EditorAnalysisWorker::default()
            .analyze_acoustic_evidence(&project, &audio, &AtomicU8::new(0), &AtomicBool::new(false))
            .unwrap();
        let effective = analysis
            .install(&mut project, &mut Default::default(), None)
            .unwrap();
        let session = AnalysisSession::with_result(analysis, effective);
        (root, project, session)
    }

    fn settle(session: &mut ExportSession, project: &mut Project) -> ExportUpdate {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(update) = session.poll(Some(&mut *project)) {
                return update;
            }
            assert!(Instant::now() < deadline, "export did not finish");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn hashes(path: &std::path::Path) -> usize {
        let hashed = crate::storage::HASHED.lock().unwrap();
        hashed.iter().filter(|hashed| *hashed == path).count()
    }

    #[test]
    fn a_render_hands_over_its_delivery_and_saves_the_files() {
        let (root, mut project, analysis) = analyzed();
        let sources: Vec<_> = project.source_paths();
        let before: Vec<_> = sources.iter().map(|path| hashes(path)).collect();
        let mut session = ExportSession::default();
        assert!(!session.is_ready(&project));
        let destination = root.join("delivery");
        let current = analysis.current_snapshot(&project, false).unwrap();
        session
            .prepare_render(
                &project,
                current,
                Some((destination.clone(), ExportSettings::default())),
            )
            .unwrap();
        assert!(session.is_busy() && session.render_progress().is_some());
        let update = settle(&mut session, &mut project);
        assert_eq!(update.message, "WAV files prepared · ready to save");
        assert!(session.is_ready(&project));

        let delivery = update.deliver.expect("the queued delivery follows");
        session.export_to(&project, delivery, vec![0, 1]).unwrap();
        assert!(session.is_saving() && !session.is_ready(&project));
        let update = settle(&mut session, &mut project);
        assert!(
            update.message.starts_with("WAV files saved"),
            "{}",
            update.message
        );
        assert!(destination.is_dir() && !session.is_busy());

        // The render hashed every source and rendered file; its delivery hashes none again.
        for (path, before) in sources.iter().zip(before) {
            assert_eq!(hashes(path), before + 1, "{}", path.display());
        }
        let record = project.render_record().unwrap();
        let rendered = record.report.parent().unwrap();
        for file in &record.files {
            // The render hashed it at its staging path, so the published path shows delivery's.
            assert_eq!(hashes(&rendered.join(&file.name)), 0, "{}", file.name);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn edited_or_cancelled_sound_is_never_published() {
        let (root, mut project, analysis) = analyzed();
        let saved = serde_json::to_value(&project).unwrap();
        let mut session = ExportSession::default();
        for cancel in [false, true] {
            let current = analysis.current_snapshot(&project, false).unwrap();
            let delivery = (root.join("unwanted"), ExportSettings::default());
            session
                .prepare_render(&project, current, Some(delivery))
                .unwrap();
            if cancel {
                session.cancel();
            } else {
                session.invalidate();
            }
            let update = settle(&mut session, &mut project);
            assert!(update.deliver.is_none(), "{}", update.message);
            assert_eq!(serde_json::to_value(&project).unwrap(), saved);
            assert!(!root.join("unwanted").exists() && !session.is_busy());
        }

        let flag = session.stall();
        session.cancel();
        assert!(
            flag.load(Ordering::Relaxed) && session.is_busy(),
            "closing still waits for the worker to acknowledge"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
