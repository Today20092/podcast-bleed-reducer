//! Source imports for the open Project: inspection, channel choices, queued
//! recordings and whole-session loads.
//!
//! Owns every import worker and its cancellation. `poll` commits accepted
//! recordings to the Project and reports what the window has to show.
use crate::{
    AudioSource, AutomixParameters, Project, RenderState, SourceMetadata, TimePosition,
    import::{Event, Job},
    timeline::TimelineViewport,
    validate_export,
    waveform_cache::{self, WaveformCache},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

pub(crate) const MAX_TRACKS: usize = 8;

/// Replaces the whole session from disk. New recordings go through `reserve`.
pub(crate) enum SourceRequest {
    Open(PathBuf),
    Relink(usize, PathBuf),
    Validate,
}

pub(crate) struct ImportChoice {
    pub source: AudioSource,
    pub selected: bool,
}

pub(crate) struct LoadedSession {
    pub project: Project,
    pub warnings: Vec<String>,
    pub export_error: Option<String>,
}

pub(crate) enum ImportUpdate {
    /// The only message worth showing now.
    Error(String),
    /// Added to the messages already shown.
    Notice(String),
    /// Rows or waveforms changed.
    Redraw,
    /// The timeline must cover this duration; `first` starts a new timeline.
    Extent { duration: TimePosition, first: bool },
    /// Nothing is left to choose.
    CloseDialog,
    /// One validated recording is now part of the Project.
    SourcesAccepted(Vec<WaveformCache>),
    /// Replaces the Project, its waveforms and everything derived from them.
    SessionLoaded {
        session: Box<LoadedSession>,
        waveforms: Vec<WaveformCache>,
    },
    /// A load or inspection ended with nothing else queued.
    Settled,
}

type InspectedSource = (AudioSource, Option<SourceMetadata>);
type InspectionResult = Result<Vec<InspectedSource>, String>;

struct SourceInspection {
    paths: Vec<PathBuf>,
    result: mpsc::Receiver<InspectionResult>,
    cancelled: Arc<AtomicBool>,
}

impl Drop for SourceInspection {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

enum SourceEvent {
    Paths(Vec<PathBuf>),
    Waveform(usize, WaveformCache),
    Stage(&'static str),
    Prepared,
    Finished(Result<Box<LoadedSession>, String>),
}

pub(crate) struct SourceLoading {
    paths: Vec<PathBuf>,
    pub waveforms: Vec<WaveformCache>,
    pub timeline: TimelineViewport,
    pub stage: &'static str,
    events: mpsc::Receiver<SourceEvent>,
    publish: Option<mpsc::Sender<()>>,
    /// The short project save has started and can no longer be cancelled.
    pub committing: bool,
}

#[derive(Default)]
pub(crate) struct ImportSession {
    /// Channels of the last inspected files, waiting for the user's selection.
    pub choices: Vec<ImportChoice>,
    jobs: Vec<Job>,
    next_id: u64,
    pending: Vec<PathBuf>,
    due: Option<Instant>,
    inspection: Option<SourceInspection>,
    loading: Option<SourceLoading>,
    metadata: Vec<(AudioSource, SourceMetadata)>,
    metadata_failed: Vec<PathBuf>,
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

/// A file already in use may return only to add more of its channels.
fn can_add(path: &Path, existing: &[PathBuf], project: Option<&Project>) -> bool {
    !existing.iter().any(|old| same_path(old, path))
        || project.is_some_and(|project| {
            project
                .sources
                .iter()
                .any(|source| source.channel.is_some() && same_path(&source.path, path))
        })
}

fn contains_channel(project: Option<&Project>, source: &AudioSource) -> bool {
    project.is_some_and(|project| {
        project
            .sources
            .iter()
            .any(|s| s.path == source.path && s.channel == source.channel)
    })
}

impl ImportSession {
    pub(crate) fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    pub(crate) fn loading(&self) -> Option<&SourceLoading> {
        self.loading.as_ref()
    }

    /// Files wait for inspection behind the current work.
    pub(crate) fn has_pending_files(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.loading.is_some()
            // An accepted recording only saves its waveform for a later opening.
            || self
                .jobs
                .iter()
                .any(|job| !job.accepted && (job.events.is_some() || job.error.is_none()))
            || self.inspection.is_some()
            || !self.pending.is_empty()
            || !self.choices.is_empty()
    }

    /// Accepted tracks plus those still being validated or waiting for a retry.
    pub(crate) fn reserved_track_count(&self, project: Option<&Project>) -> usize {
        project.map_or(0, |p| p.sources.len())
            + self
                .jobs
                .iter()
                .filter(|j| !j.accepted)
                .map(|j| j.sources.len())
                .sum::<usize>()
    }

    pub(crate) fn loading_paths(&self, project: Option<&Project>) -> Vec<PathBuf> {
        if let Some(inspection) = &self.inspection {
            let mut paths = inspection.paths.clone();
            paths.extend(self.pending.iter().cloned());
            return paths;
        }
        let mut paths = self.loading.as_ref().map_or_else(
            || project.map_or_else(Vec::new, Project::source_paths),
            |loading| loading.paths.clone(),
        );
        for job in self.jobs.iter().filter(|job| !job.accepted) {
            paths.extend(job.sources.iter().map(|source| source.path.clone()));
        }
        paths.extend(self.pending.iter().cloned());
        paths
    }

    /// Collect files for one inspection. Returns false when none can be added.
    pub(crate) fn queue(
        &mut self,
        paths: impl IntoIterator<Item = PathBuf>,
        project: Option<&Project>,
    ) -> bool {
        let existing = self.loading_paths(project);
        let mut additions: Vec<_> = paths
            .into_iter()
            .filter(|path| {
                path.extension().is_some_and(|ext| {
                    [
                        "wav", "bwf", "aif", "aiff", "flac", "mp3", "m4a", "mp4", "ogg",
                    ]
                    .iter()
                    .any(|format| ext.eq_ignore_ascii_case(format))
                })
            })
            .filter(|path| can_add(path, &existing, project))
            .collect();
        additions.sort_by_key(|path| path.to_string_lossy().to_lowercase());
        additions.dedup_by(|a, b| same_path(a, b));
        if additions.is_empty() {
            return false;
        }
        self.pending.extend(additions);
        self.pending
            .sort_by_key(|path| path.to_string_lossy().to_lowercase());
        // A desktop multi-file drop arrives as separate events. Collect the burst
        // before starting one source pass, without delaying placeholder rows.
        self.due = Some(Instant::now() + Duration::from_millis(150));
        true
    }

    /// Skip the wait that collects one multi-file drop: these files were chosen together.
    pub(crate) fn inspect_now(&mut self) {
        if self.due.is_some() {
            self.due = Some(Instant::now());
        }
    }

    pub(crate) fn selected_channels<'a>(
        &'a self,
        project: Option<&'a Project>,
    ) -> impl Iterator<Item = &'a AudioSource> {
        self.choices
            .iter()
            .filter(move |c| c.selected && !contains_channel(project, &c.source))
            .map(|c| &c.source)
    }

    /// Reserve the selected channels, or say what is wrong with the selection.
    pub(crate) fn confirm_channels(
        &mut self,
        project: Option<&Project>,
    ) -> Result<Vec<ImportUpdate>, String> {
        let additions: Vec<_> = self.selected_channels(project).cloned().collect();
        if additions.is_empty() || self.reserved_track_count(project) + additions.len() > MAX_TRACKS
        {
            return Err(
                "Select at least one channel, with at most eight tracks in the project.".into(),
            );
        }
        if additions.iter().any(|s| {
            s.name.as_ref().is_some_and(|name| {
                name.trim().is_empty() || name.len() > 256 || name.chars().any(char::is_control)
            })
        }) {
            return Err("Track names require 1 to 256 bytes without control characters.".into());
        }
        self.choices.clear();
        Ok(self.reserve(additions, project))
    }

    /// Give each recording a provisional row and start validating them all.
    pub(crate) fn reserve(
        &mut self,
        additions: Vec<AudioSource>,
        project: Option<&Project>,
    ) -> Vec<ImportUpdate> {
        if self.reserved_track_count(project) + additions.len() > MAX_TRACKS || additions.is_empty()
        {
            return vec![ImportUpdate::Error("Import blocked: accepted and pending tracks together must fit the eight-track limit.".into())];
        }
        if additions.iter().any(|s| {
            self.jobs.iter().any(|j| {
                j.sources
                    .iter()
                    .any(|old| old.path == s.path && old.channel == s.channel)
            })
        }) {
            return vec![ImportUpdate::Error("These channels are already accepted or reserved. Retry or remove their existing rows.".into())];
        }
        let mut recordings: Vec<Vec<AudioSource>> = vec![];
        for source in additions {
            if let Some(recording) = recordings.iter_mut().find(|r| r[0].path == source.path) {
                recording.push(source);
            } else {
                recordings.push(vec![source]);
            }
        }
        let mut updates = vec![];
        for recording in recordings {
            self.next_id += 1;
            let metadata = recording
                .iter()
                .map(|source| self.metadata_for(source))
                .collect::<Result<Vec<_>, _>>();
            let job = match metadata {
                Ok(metadata) => {
                    let mut job = Job::from_metadata(self.next_id, recording, metadata);
                    if let Some(waveform) = job.waveforms.first() {
                        updates.push(ImportUpdate::Extent {
                            duration: waveform.duration(),
                            first: project.is_none() && self.jobs.is_empty(),
                        });
                    }
                    job.start();
                    job
                }
                Err(error) => Job::failed(self.next_id, recording, error.to_string()),
            };
            self.jobs.push(job);
        }
        updates.push(ImportUpdate::CloseDialog);
        updates
    }

    fn metadata_for(&self, source: &AudioSource) -> Result<SourceMetadata, crate::RenderBlocker> {
        if self.metadata_failed.contains(&source.path) {
            return Err(crate::RenderBlocker(
                "Source metadata could not be read. Check the file, then Retry or Remove.".into(),
            ));
        }
        self.metadata
            .iter()
            .rev()
            .find(|(known, _)| known.path == source.path && known.channel == source.channel)
            .map_or_else(|| source.metadata(None), |(_, metadata)| Ok(*metadata))
    }

    fn has_active_or_queued_jobs(&self) -> bool {
        self.inspection.is_some()
            || !self.pending.is_empty()
            || self
                .jobs
                .iter()
                .any(|job| !job.accepted && job.error.is_none() && job.ready.is_none())
    }

    pub(crate) fn remove(&mut self, id: u64) {
        self.jobs.retain(|job| job.id != id || job.accepted);
    }

    pub(crate) fn retry(&mut self, id: u64) {
        if let Some(job) = self
            .jobs
            .iter_mut()
            .find(|job| job.id == id && !job.accepted && job.error.is_some())
        {
            job.retry();
            job.start();
        }
    }

    /// Drop everything that is not yet part of the Project, except a session load.
    pub(crate) fn cancel_queue(&mut self) {
        self.jobs.retain(|job| job.accepted);
        for job in &mut self.jobs {
            job.cancelled.store(true, Ordering::Relaxed);
            job.events = None;
            job.status = "Ready".into();
        }
        self.cancel_inspection();
    }

    fn cancel_inspection(&mut self) {
        self.pending.clear();
        self.inspection = None;
        self.due = None;
        self.choices.clear();
    }

    /// Abandon a load or channel choice. Returns false once the project save started.
    pub(crate) fn cancel_loading(&mut self) -> bool {
        if self
            .loading
            .as_ref()
            .is_some_and(|loading| loading.committing)
        {
            return false;
        }
        self.loading = None;
        self.cancel_inspection();
        true
    }

    /// Prepare a replacement session off the window thread.
    pub(crate) fn load(
        &mut self,
        request: SourceRequest,
        project: Option<&Project>,
    ) -> Result<(), String> {
        let mut paths = project.map_or_else(Vec::new, Project::source_paths);
        match &request {
            SourceRequest::Open(_) => paths.clear(),
            SourceRequest::Relink(index, path) => {
                if let Some(source) = paths.get_mut(*index) {
                    *source = path.clone();
                }
            }
            SourceRequest::Validate => {}
        }
        let project = project.cloned();
        let (sender, events) = mpsc::channel();
        let (publish, accepted) = mpsc::channel();
        crate::worker_lifetime::spawn("cleanslate-import", move || {
            let result = load_sources(request, project, &sender).and_then(|mut loaded| {
                // Preparation cannot change the saved project. Only the session's
                // acceptance starts the short, noncancelable atomic publication.
                sender
                    .send(SourceEvent::Prepared)
                    .map_err(|_| "Import cancelled".to_string())?;
                accepted
                    .recv()
                    .map_err(|_| "Import cancelled".to_string())?;
                loaded
                    .project
                    .publish_prepared()
                    .map_err(|error| error.to_string())?;
                loaded.project.save_in_background();
                Ok(Box::new(loaded))
            });
            let _ = sender.send(SourceEvent::Finished(result));
        })
        .map_err(|error| format!("Could not start source loading: {error}"))?;
        self.loading = Some(SourceLoading {
            paths,
            waveforms: vec![],
            timeline: TimelineViewport::default(),
            stage: "Opening audio",
            events,
            publish: Some(publish),
            committing: false,
        });
        Ok(())
    }

    /// Accept finished work into `project` and start whatever is due.
    pub(crate) fn poll(
        &mut self,
        project: &mut Option<Project>,
        parameters: AutomixParameters,
    ) -> Vec<ImportUpdate> {
        let mut updates = vec![];
        self.poll_jobs(project, parameters, &mut updates);
        self.poll_inspection(project.as_ref(), &mut updates);
        // The window installs a loaded Project before queued files are compared with it.
        if !self.poll_loading(&mut updates) {
            self.inspect_due(project.as_ref(), &mut updates);
        }
        updates
    }

    fn poll_jobs(
        &mut self,
        project: &mut Option<Project>,
        parameters: AutomixParameters,
        updates: &mut Vec<ImportUpdate>,
    ) {
        // Bounded event work keeps navigation responsive even when a worker is faster than drawing.
        for job in &mut self.jobs {
            for _ in 0..4 {
                let Some(event) = job.events.as_ref().map(mpsc::Receiver::try_recv) else {
                    break;
                };
                match event {
                    Ok(Event::Metadata(waveforms)) => {
                        if let Some(waveform) = waveforms.first() {
                            updates.push(ImportUpdate::Extent {
                                duration: waveform.duration(),
                                first: false,
                            });
                        }
                        updates.push(ImportUpdate::Redraw);
                        job.waveforms = waveforms;
                    }
                    Ok(Event::Preview(waveforms)) => {
                        updates.push(ImportUpdate::Redraw);
                        job.waveforms = waveforms;
                        job.stage_percent = None;
                        job.status = "Coarse preview · not yet validated".into();
                    }
                    Ok(Event::Progress(stage, done, total)) => {
                        job.status = stage.into();
                        job.stage_percent = (total > 0)
                            .then(|| (100.0 * done.min(total) as f64 / total as f64).round() as u8);
                    }
                    Ok(Event::Ready(identities, waveforms)) => {
                        job.stage_percent = None;
                        job.waveforms = waveforms;
                        job.ready = Some(identities);
                        job.status = "Validated · waiting for remaining tracks".into();
                        updates.push(ImportUpdate::Redraw);
                    }
                    Ok(Event::Finished(result)) => {
                        job.events = None;
                        if job.accepted {
                            job.status = "Ready".into();
                        } else if job.ready.is_some() {
                            job.status = "Validated · waiting for remaining tracks".into();
                        } else {
                            let error = result.err().unwrap_or_else(|| {
                                "Import finished without validated audio".into()
                            });
                            updates.push(ImportUpdate::Notice(format!("Import blocked: {error}")));
                            job.error = Some(error);
                            job.status = "Failed · Retry or Remove".into();
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        job.events = None;
                        if !job.accepted && job.ready.is_none() {
                            job.error = Some("Import worker stopped unexpectedly; Retry.".into());
                        }
                    }
                }
            }
        }
        self.accept_ready_jobs(project, parameters, updates);
    }

    fn accept_ready_jobs(
        &mut self,
        project: &mut Option<Project>,
        parameters: AutomixParameters,
        updates: &mut Vec<ImportUpdate>,
    ) {
        if self.has_active_or_queued_jobs() {
            return;
        }
        let mut accepted_waveforms = vec![];
        for job in &mut self.jobs {
            if job.accepted {
                continue;
            }
            let Some(identities) = job.ready.take() else {
                continue;
            };
            let path = project
                .as_ref()
                .map_or_else(crate::storage::new_project, |p| Ok(p.path().to_owned()));
            let first = project.as_ref().map_or(0, |p| p.sources.len());
            match path.and_then(|path| {
                Project::accept_recording(project.as_ref(), path, identities, parameters)
            }) {
                Ok(accepted) => {
                    job.track_ids = accepted.sources[first..]
                        .iter()
                        .map(|s| s.track_id)
                        .collect();
                    *project = Some(accepted);
                    accepted_waveforms.extend(std::mem::take(&mut job.waveforms));
                    job.accepted = true;
                    job.status = if job.events.is_none() {
                        "Ready".into()
                    } else {
                        "Ready · saving waveform cache".into()
                    };
                }
                Err(error) => {
                    job.error = Some(error.to_string());
                    updates.push(ImportUpdate::Notice(format!("Import blocked: {error}")));
                    updates.push(ImportUpdate::Redraw);
                    job.status = "Failed · Retry or Remove".into();
                    job.cancelled.store(true, Ordering::Relaxed);
                    job.events = None;
                }
            }
        }
        if !accepted_waveforms.is_empty() {
            if let Some(project) = project.as_mut() {
                project.save_in_background();
            }
            updates.push(ImportUpdate::Redraw);
            updates.push(ImportUpdate::SourcesAccepted(accepted_waveforms));
        }
    }

    fn poll_inspection(&mut self, project: Option<&Project>, updates: &mut Vec<ImportUpdate>) {
        let Some(inspection) = &self.inspection else {
            return;
        };
        let result = match inspection.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Source inspection stopped unexpectedly.".into())
            }
        };
        self.inspection = None;
        updates.push(ImportUpdate::Redraw);
        let inputs = match result {
            Ok(inputs) => inputs,
            Err(error) => {
                updates.push(ImportUpdate::Error(error));
                return;
            }
        };
        let inputs: Vec<_> = inputs
            .into_iter()
            .map(|(source, metadata)| {
                if let Some(metadata) = metadata {
                    self.metadata_failed.retain(|p| *p != source.path);
                    self.metadata.push((source.clone(), metadata));
                } else {
                    self.metadata_failed.push(source.path.clone());
                }
                source
            })
            .collect();
        if inputs.iter().any(|s| s.channel.is_some()) {
            self.choices = inputs
                .into_iter()
                .map(|mut source| {
                    if source.name.is_none() {
                        source.name = Some(source.display_name());
                    }
                    ImportChoice {
                        selected: !contains_channel(project, &source),
                        source,
                    }
                })
                .collect();
        } else {
            updates.extend(self.reserve(inputs, project));
        }
    }

    /// Returns true when a load ended, successfully or not.
    fn poll_loading(&mut self, updates: &mut Vec<ImportUpdate>) -> bool {
        while let Some(loading) = &mut self.loading {
            let result = match loading.events.try_recv() {
                Ok(SourceEvent::Paths(paths)) => {
                    loading.paths = paths;
                    continue;
                }
                Ok(SourceEvent::Stage(stage)) => {
                    loading.stage = stage;
                    continue;
                }
                Ok(SourceEvent::Prepared) => {
                    loading.committing = true;
                    loading.stage = "Finishing import · saving project";
                    if let Some(publish) = loading.publish.take() {
                        let _ = publish.send(());
                    }
                    continue;
                }
                Ok(SourceEvent::Waveform(index, waveform)) => {
                    if index == loading.waveforms.len() {
                        if index == 0 {
                            loading.timeline.set_total_samples(waveform.duration());
                        }
                        loading.waveforms.push(waveform);
                        updates.push(ImportUpdate::Redraw);
                    }
                    continue;
                }
                Err(mpsc::TryRecvError::Empty) => return false,
                Ok(SourceEvent::Finished(result)) => result,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err("Source loader stopped unexpectedly.".into())
                }
            };
            let waveforms = std::mem::take(&mut loading.waveforms);
            self.loading = None;
            updates.push(ImportUpdate::Redraw);
            updates.push(match result {
                Ok(session) => ImportUpdate::SessionLoaded { session, waveforms },
                Err(error) => ImportUpdate::Error(error),
            });
            if self.pending.is_empty() {
                updates.push(ImportUpdate::Settled);
            }
            return true;
        }
        false
    }

    fn inspect_due(&mut self, project: Option<&Project>, updates: &mut Vec<ImportUpdate>) {
        if self.loading.is_some()
            || self.inspection.is_some()
            || !self.choices.is_empty()
            || self.due.is_none_or(|due| Instant::now() < due)
        {
            return;
        }
        self.due = None;
        let mut paths = project.map_or_else(Vec::new, Project::source_paths);
        let mut additions: Vec<_> = std::mem::take(&mut self.pending)
            .into_iter()
            .filter(|path| can_add(path, &paths, project))
            .collect();
        // A later file of a split recorder take is already read as part of its first file.
        let continuations: Vec<_> = paths
            .iter()
            .chain(&additions)
            .flat_map(|path| crate::split_take::parts(path).into_iter().skip(1))
            .collect();
        additions.retain(|path| !continuations.iter().any(|part| same_path(part, path)));
        if additions.is_empty() {
            updates.push(ImportUpdate::Settled);
            return;
        }
        paths.extend(additions.iter().cloned());
        let (sender, result) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        if let Err(error) = crate::worker_lifetime::spawn("cleanslate-import", move || {
            let _ = sender.send(inspect(additions, &worker_cancelled));
        }) {
            updates.push(ImportUpdate::CloseDialog);
            updates.push(ImportUpdate::Error(format!(
                "Could not start source inspection: {error}"
            )));
            return;
        }
        self.inspection = Some(SourceInspection {
            paths,
            result,
            cancelled,
        });
    }
}

fn inspect(paths: Vec<PathBuf>, cancelled: &AtomicBool) -> InspectionResult {
    let mut inputs = vec![];
    for path in paths {
        let Ok(metadata) = SourceMetadata::read_cancellable(&path, Some(cancelled)) else {
            inputs.push((AudioSource::mono(path), None));
            continue;
        };
        if metadata.channels > 1 {
            let selected = SourceMetadata {
                channels: 1,
                ..metadata
            };
            let sources = crate::wav_channel_sources(&path).map_err(|e| e.to_string())?;
            inputs.extend(sources.into_iter().map(|source| (source, Some(selected))));
        } else {
            inputs.push((AudioSource::mono(path), Some(metadata)));
        }
    }
    Ok(inputs)
}

// All source reads, validation, hashing, cache persistence and saved-review reads
// belong to this worker. The window thread only receives display data and a finished session.
const GAIN_EDIT_NOTICE: &str = "This project has manual gain edits or protections. CleanSlate no longer applies them: gain is now automatic only. Before it saves over that project file, it keeps an untouched copy beside it, named *.gain-edits-backup.cleanslate.";

fn load_sources(
    request: SourceRequest,
    project: Option<Project>,
    sender: &mpsc::Sender<SourceEvent>,
) -> Result<LoadedSession, String> {
    let mut project = project;
    let opening = matches!(request, SourceRequest::Open(_));
    if !opening && let Some(project) = &mut project {
        project.defer_save();
    }
    let partial_relink = if let SourceRequest::Relink(index, path) = &request {
        // A replacement can be checked independently while other missing or
        // changed sources still await the user's relink decisions.
        let mut source = project
            .as_ref()
            .and_then(|p| p.sources.get(*index))
            .ok_or("Unknown source track")?
            .audio_source();
        source.path = path.clone();
        crate::validate_audio_sources(&[source], None)
            .map_err(|error| format!("Import blocked: {error}"))?;
        project.as_ref().is_some_and(|project| {
            project
                .sources
                .iter()
                .enumerate()
                .any(|(other, source)| other != *index && !source.available)
        })
    } else {
        false
    };
    let mut local_project_notice = None;
    if let SourceRequest::Open(path) = &request {
        let mut opened = Project::open(path).map_err(|error| error.to_string())?;
        if opened
            .localize_for_editing()
            .map_err(|error| error.to_string())?
        {
            local_project_notice = Some(format!(
                "Working project saved locally at {}. Original media and project were left untouched.",
                opened.path().display()
            ));
        }
        project = Some(opened);
    }
    let gain_edit_notice = project
        .as_ref()
        .filter(|project| opening && project.had_gain_edits())
        .map(|_| GAIN_EDIT_NOTICE.to_owned());
    let mut inputs = project
        .as_ref()
        .map_or_else(Vec::new, Project::audio_sources);
    if let SourceRequest::Relink(index, path) = &request {
        inputs
            .get_mut(*index)
            .ok_or("Source track is not in this session.")?
            .path = path.clone();
    }
    let paths: Vec<_> = inputs.iter().map(|s| s.path.clone()).collect();
    let _ = sender.send(SourceEvent::Paths(paths.clone()));
    if paths.is_empty() {
        return Err("No source tracks were selected.".into());
    }
    if inputs.len() > 8 {
        return Err("Import blocked: session requires one to eight speaker tracks.".into());
    }
    let _ = sender.send(SourceEvent::Stage("Loading waveforms"));
    let waveform_result = waveform_cache::load_source_waveforms(&inputs, |index, waveform| {
        let _ = sender.send(SourceEvent::Waveform(index, waveform.clone()));
    });
    let mut warnings: Vec<_> = local_project_notice.into_iter().collect();
    // A saved session with missing sources must still open so it can be relinked.
    if opening || partial_relink {
        if let Err(error) = waveform_result {
            warnings.push(format!("Waveforms unavailable: {error}"));
        }
    } else {
        waveform_result.map_err(|error| format!("Import blocked: {error}"))?;
        let _ = sender.send(SourceEvent::Stage("Validating audio"));
        warnings = crate::validate_audio_sources(&inputs, None)
            .map_err(|error| format!("Import blocked: {error}"))?
            .warnings;
    }
    warnings.extend(gain_edit_notice);
    let _ = sender.send(SourceEvent::Stage("Saving source identities"));
    match request {
        SourceRequest::Relink(index, path) => {
            let project = project.as_mut().ok_or("No session to relink.")?;
            project
                .relink(index, path)
                .map_err(|error| error.to_string())?;
            if !partial_relink {
                project
                    .mark_validated()
                    .map_err(|error| error.to_string())?;
            } else {
                warnings.push("Replacement saved. Relink the remaining unavailable sources to complete validation.".into());
            }
        }
        SourceRequest::Validate => project
            .as_mut()
            .ok_or("No session to validate.")?
            .mark_validated()
            .map_err(|error| error.to_string())?,
        SourceRequest::Open(_) => {}
    }
    let project = project.ok_or("No session was loaded.")?;
    let export_error = if matches!(project.render(), RenderState::Current { .. }) {
        validate_export(&project)
            .err()
            .map(|error| error.to_string())
    } else {
        None
    };
    Ok(LoadedSession {
        project,
        warnings,
        export_error,
    })
}

/// Stands in for the load worker so a test decides when each event arrives.
#[cfg(test)]
pub(crate) struct LoadProbe {
    events: mpsc::Sender<SourceEvent>,
    published: mpsc::Receiver<()>,
}

#[cfg(test)]
impl LoadProbe {
    pub(crate) fn waveform(&self, index: usize, waveform: WaveformCache) {
        self.send(SourceEvent::Waveform(index, waveform));
    }
    pub(crate) fn stage(&self, stage: &'static str) {
        self.send(SourceEvent::Stage(stage));
    }
    pub(crate) fn prepared(&self) {
        self.send(SourceEvent::Prepared);
    }
    pub(crate) fn fail(&self, error: &str) {
        self.send(SourceEvent::Finished(Err(error.into())));
    }
    fn send(&self, event: SourceEvent) {
        assert!(self.events.send(event).is_ok(), "the load was abandoned");
    }
    /// The session accepted the prepared project and allowed its save.
    pub(crate) fn publication_allowed(&self) -> bool {
        self.published.try_recv().is_ok()
    }
}

#[cfg(test)]
impl ImportSession {
    /// Hold one recording's events so its peers can finish first on any machine.
    pub(crate) fn hold_events(&mut self, index: usize) -> mpsc::Receiver<Event> {
        self.jobs[index].events.take().expect("recording started")
    }

    pub(crate) fn stall_loading(&mut self, timeline: TimelineViewport) -> LoadProbe {
        let (events, receiver) = mpsc::channel();
        let (publish, published) = mpsc::channel();
        self.loading = Some(SourceLoading {
            paths: vec![],
            waveforms: vec![],
            timeline,
            stage: "Loading waveforms",
            events: receiver,
            publish: Some(publish),
            committing: false,
        });
        LoadProbe { events, published }
    }
    /// An inspection that stays busy until the returned sender reports or drops.
    pub(crate) fn stall_inspection(&mut self) -> mpsc::Sender<InspectionResult> {
        let (sender, result) = mpsc::channel();
        self.inspection = Some(SourceInspection {
            paths: vec![],
            result,
            cancelled: Arc::default(),
        });
        sender
    }
    pub(crate) fn pending(&self) -> &[PathBuf] {
        &self.pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_io::multichannel_tests::{root, write_poly};

    fn write_mono(path: &Path) {
        let mut frames =
            bwavfile::WaveWriter::create(path, bwavfile::WaveFmt::new_pcm_mono(48_000, 16))
                .unwrap()
                .audio_frame_writer()
                .unwrap();
        frames.write_frames(&[0.0_f32; 4800]).unwrap();
        frames.end().unwrap();
    }

    /// Runs the session to rest and names the updates other than redraws.
    fn settle(session: &mut ImportSession, project: &mut Option<Project>) -> Vec<&'static str> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut seen = vec![];
        while session.is_busy() && session.choices.is_empty() {
            session.inspect_now();
            for update in session.poll(project, AutomixParameters::default()) {
                seen.push(match update {
                    ImportUpdate::Error(_) => "error",
                    ImportUpdate::Notice(_) => "notice",
                    ImportUpdate::CloseDialog => "close",
                    ImportUpdate::SourcesAccepted(_) => "accepted",
                    ImportUpdate::SessionLoaded { session, .. } => {
                        *project = Some(session.project);
                        "loaded"
                    }
                    ImportUpdate::Settled => "settled",
                    ImportUpdate::Redraw | ImportUpdate::Extent { .. } => continue,
                });
            }
            assert!(Instant::now() < deadline, "import did not finish");
            std::thread::sleep(Duration::from_millis(1));
        }
        seen
    }

    #[test]
    fn files_are_inspected_accepted_once_and_reloaded() {
        let root = root();
        let source = root.join("voice.wav");
        write_mono(&source);
        let mut session = ImportSession::default();
        let mut project = None;
        assert!(!session.queue([root.join("notes.txt")], None));
        assert!(session.queue([source.clone(), source.clone()], None));
        assert_eq!(session.pending(), std::slice::from_ref(&source));
        assert_eq!(settle(&mut session, &mut project), ["close", "accepted"]);
        assert_eq!(
            project.as_ref().unwrap().source_paths(),
            std::slice::from_ref(&source)
        );
        assert!(!session.queue([source], project.as_ref()));

        let request = SourceRequest::Open(project.as_ref().unwrap().path().to_owned());
        session.load(request, project.as_ref()).unwrap();
        assert!(session.loading().is_some());
        assert_eq!(settle(&mut session, &mut project), ["loaded", "settled"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn channels_wait_for_a_choice_and_respect_the_track_limit() {
        let root = root();
        let poly = root.join("poly.wav");
        write_poly(&poly, 3, 32, 4800);
        let mut session = ImportSession::default();
        let mut project = None;
        session.queue([poly], None);
        assert!(settle(&mut session, &mut project).is_empty());
        assert_eq!(session.choices.len(), 3);
        for choice in &mut session.choices {
            choice.selected = false;
        }
        assert!(session.confirm_channels(None).is_err());
        session.choices[1].selected = true;
        assert!(session.confirm_channels(None).is_ok());
        assert_eq!(settle(&mut session, &mut project), ["accepted"]);
        assert_eq!(project.as_ref().unwrap().sources.len(), 1);

        let many = (0..MAX_TRACKS)
            .map(|index| AudioSource::mono(root.join(format!("{index}.wav"))))
            .collect();
        assert!(matches!(
            session.reserve(many, project.as_ref())[..],
            [ImportUpdate::Error(_)]
        ));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn multi_file_import_waits_for_all_tracks_before_accepting_in_order() {
        let root = root();
        let a = root.join("track-a.wav");
        let b = root.join("track-b.wav");
        let c = root.join("track-c.wav");
        write_mono(&a);
        write_mono(&b);
        write_mono(&c);
        let mut session = ImportSession::default();
        let mut project = None;
        session.reserve(
            vec![
                AudioSource::mono(a.clone()),
                AudioSource::mono(b.clone()),
                AudioSource::mono(c.clone()),
            ],
            None,
        );
        let deadline = Instant::now() + Duration::from_secs(20);
        assert!(session.jobs().iter().all(|job| job.events.is_some()));
        let mut first = Some(session.hold_events(0));
        let mut accepted_counts = vec![];
        while session.is_busy() {
            for update in session.poll(&mut project, AutomixParameters::default()) {
                if let ImportUpdate::SourcesAccepted(waveforms) = update {
                    accepted_counts.push(waveforms.len());
                }
            }
            if first.is_some() && session.jobs()[1..].iter().all(|job| job.ready.is_some()) {
                assert!(project.is_none());
                session.jobs[0].events = first.take();
            }
            assert!(Instant::now() < deadline, "import did not finish");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(first.is_none());
        assert_eq!(accepted_counts, [3]);
        assert_eq!(project.as_ref().unwrap().source_paths(), [a, b, c]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelling_remaining_job_accepts_already_ready_tracks() {
        let root = root();
        let a = root.join("first.wav");
        let b = root.join("second.wav");
        write_mono(&a);
        write_mono(&b);
        let mut session = ImportSession::default();
        let mut project = None;
        session.reserve(
            vec![AudioSource::mono(a.clone()), AudioSource::mono(b)],
            None,
        );
        let deadline = Instant::now() + Duration::from_secs(20);
        let second = session.hold_events(1);
        while session.jobs()[0].ready.is_none() {
            let _ = session.poll(&mut project, AutomixParameters::default());
            assert!(Instant::now() < deadline, "first job did not validate");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(project.is_none());
        let second_id = session.jobs()[1].id;
        session.remove(second_id);
        drop(second);
        let updates = session.poll(&mut project, AutomixParameters::default());
        assert!(
            updates
                .iter()
                .any(|u| matches!(u, ImportUpdate::SourcesAccepted(w) if w.len() == 1))
        );
        assert_eq!(session.jobs().len(), 1);
        assert!(session.jobs()[0].accepted);
        assert_eq!(project.as_ref().unwrap().source_paths(), [a]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelled_work_never_reaches_the_project() {
        let root = root();
        let source = root.join("voice.wav");
        write_mono(&source);
        let mut session = ImportSession::default();
        let mut project = None;
        session.reserve(vec![AudioSource::mono(source)], None);
        let flag = session.jobs()[0].cancelled.clone();
        session.cancel_queue();
        assert!(flag.load(Ordering::Relaxed) && !session.is_busy());
        assert!(settle(&mut session, &mut project).is_empty() && project.is_none());

        let load = session.stall_loading(TimelineViewport::default());
        assert!(session.cancel_loading());
        assert!(!load.publication_allowed());

        // Once the save is allowed it must finish, so it can no longer be cancelled.
        let load = session.stall_loading(TimelineViewport::default());
        load.prepared();
        session.poll(&mut project, AutomixParameters::default());
        assert!(load.publication_allowed() && !session.cancel_loading());
        load.fail("disk full");
        assert_eq!(settle(&mut session, &mut project), ["error", "settled"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_prepared_load_leaves_the_saved_project_alone() {
        let root = root();
        let (a, b) = (root.join("a.wav"), root.join("b.wav"));
        write_mono(&a);
        write_mono(&b);
        let project = Project::create(root.join("prior.cleanslate"), vec![a]).unwrap();
        let saved = std::fs::read(project.path()).unwrap();
        let (sender, _events) = mpsc::channel();
        let loaded = load_sources(
            SourceRequest::Relink(0, b.clone()),
            Some(project.clone()),
            &sender,
        )
        .unwrap();
        assert_eq!(loaded.project.source_paths(), [b]);
        assert_eq!(
            std::fs::read(project.path()).unwrap(),
            saved,
            "Preparing a result that Cancel may discard must not publish it"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "reads the owner's full 1.85 GB Zoom poly WAV"]
    fn full_multichannel_zoom_import() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("test-audio/261005-T001.WAV");
        let before = crate::storage::fingerprint_cancellable(&path, None).unwrap();
        let inputs = crate::wav_channel_sources(&path).unwrap();
        assert_eq!(
            inputs
                .iter()
                .map(crate::AudioSource::display_name)
                .collect::<Vec<_>>(),
            ["Tr5", "Tr6", "Tr7"]
        );
        let root = root();
        let project =
            crate::Project::create_from_sources(root.join("zoom.cleanslate"), inputs).unwrap();
        let (sender, events) = mpsc::channel();
        let started = std::time::Instant::now();
        let loaded = load_sources(SourceRequest::Validate, Some(project), &sender).unwrap();
        let waveforms: Vec<_> = events
            .try_iter()
            .filter_map(|event| {
                if let SourceEvent::Waveform(_, waveform) = event {
                    Some(waveform)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(waveforms.len(), 3);
        for waveform in &waveforms {
            assert_eq!(waveform.sample_rate, 48_000);
            assert_eq!(waveform.sample_count, 154_128_376);
        }
        loaded.project.require_alignment().unwrap();
        crate::Project::open(loaded.project.path())
            .unwrap()
            .validate_sources()
            .unwrap();
        assert_eq!(
            crate::storage::fingerprint_cancellable(&path, None).unwrap(),
            before
        );
        eprintln!(
            "Zoom full import, waveforms, validation and reopen: {:.2}s",
            started.elapsed().as_secs_f64()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
