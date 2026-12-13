//! Original, Processed and Removed playback of the open Project.
//!
//! Owns the audio preparation, the output device and the live playback handle,
//! plus the monitoring state an example audition borrows and gives back. The
//! window owns the timeline and moves it from what `progress` reports.
use crate::{
    AnalysisPreview, GainEnvelope, Project, RenderBlocker, TimePosition, TimeRange,
    audition::{AuditionMode, AuditionOutput, AuditionPreparation, LiveAudition, PreparedAudio},
};
use std::{
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

type Span = (TimePosition, TimePosition);

/// Monitoring to restore when the example popup closes.
struct ReferenceAudition {
    mode: AuditionMode,
    solo: u64,
    range: TimeRange,
    source_generation: u64,
    paused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Playback {
    Playing(TimePosition),
    Finished(TimePosition),
    /// The output device stopped; every handle to it is already released.
    Failed,
}

pub(crate) struct AuditionSession {
    pub mode: AuditionMode,
    pub monitor_db: f32,
    /// One bit for each soloed track; zero plays them all.
    pub solo: u64,
    reference: Option<ReferenceAudition>,
    preparation: AuditionPreparation,
    /// Plays as soon as the preparation finishes.
    waiting: Option<Span>,
    requested_at: Option<Instant>,
    active: Option<LiveAudition>,
    idle: Option<LiveAudition>,
    output: Option<Rc<AuditionOutput>>,
}

impl Default for AuditionSession {
    fn default() -> Self {
        Self {
            mode: AuditionMode::Original,
            monitor_db: -6.0,
            solo: 0,
            reference: None,
            preparation: AuditionPreparation::default(),
            waiting: None,
            requested_at: None,
            active: None,
            idle: None,
            output: None,
        }
    }
}

impl AuditionSession {
    pub(crate) fn is_playing(&self) -> bool {
        self.active.is_some()
    }

    /// Playback was requested and starts when its audio is ready.
    pub(crate) fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// A preparation worker still runs.
    pub(crate) fn is_preparing(&self) -> bool {
        self.preparation.is_busy()
    }

    /// Worth showing only once the wait is noticeable.
    pub(crate) fn status(&self) -> Option<&'static str> {
        if !self
            .requested_at
            .is_some_and(|started| started.elapsed() >= Duration::from_millis(150))
        {
            return None;
        }
        if self.waiting.is_some() && self.preparation.is_requested() {
            Some("Preparing audio…")
        } else if self.active.as_ref().is_some_and(LiveAudition::is_buffering) {
            Some("Buffering audio…")
        } else {
            None
        }
    }

    /// Prepare audio ahead of the first Play.
    pub(crate) fn prepare(&mut self, project: &Project) {
        self.preparation.request_sources(project.audio_sources());
    }

    /// Release the previous Project's audio and device.
    pub(crate) fn reset(&mut self) {
        self.preparation.cancel();
        self.waiting = None;
        if let Some(active) = self.active.take() {
            active.stop();
        }
        self.idle = None;
        self.output = None;
        self.requested_at = None;
    }

    /// Tracks joined the Project. Returns true when current playback continues without them.
    pub(crate) fn sources_added(&mut self, project: &Project, source_generation: u64) -> bool {
        if let Some(reference) = &mut self.reference {
            reference.source_generation = source_generation;
        }
        self.preparation.invalidate();
        if self.active.is_none() {
            self.prepare(project);
        }
        self.active.is_some()
    }

    /// Play `selection`, or everything from `playhead`.
    pub(crate) fn start(
        &mut self,
        project: &Project,
        preview: Option<&AnalysisPreview>,
        playhead: TimePosition,
        selection: Option<Span>,
    ) -> Result<(), RenderBlocker> {
        let envelopes = crate::editor_audition_envelopes(project, preview, self.mode)?;
        let (start, end) = selection.map_or_else(
            || {
                let end = envelopes.iter().map(GainEnvelope::duration).max();
                (playhead, end.unwrap_or(playhead))
            },
            |(a, b)| (a.min(b), a.max(b)),
        );
        self.park();
        self.requested_at = Some(Instant::now());
        let sources = project.audio_sources();
        if let Some(prepared) = self.preparation.ready_sources(&sources) {
            self.waiting = None;
            self.preparation.cancel();
            return self.play(prepared, envelopes, TimeRange { start, end });
        }
        self.waiting = Some((start, end));
        if !self.preparation.is_requested() {
            self.preparation.request_sources(sources);
        }
        Ok(())
    }

    fn play(
        &mut self,
        prepared: PreparedAudio,
        envelopes: Arc<[GainEnvelope]>,
        range: TimeRange,
    ) -> Result<(), RenderBlocker> {
        let looped = self.reference.is_some();
        let monitor = monitor_gain(self.monitor_db);
        if let Some(idle) = self.idle.take()
            && idle.restart(
                &prepared,
                envelopes.clone(),
                self.mode,
                monitor,
                range,
                self.solo,
                looped,
            )?
        {
            self.active = Some(idle);
            return Ok(());
        }
        self.active = Some(LiveAudition::start_on_output(
            &mut self.output,
            prepared,
            envelopes,
            self.mode,
            monitor,
            range,
            self.solo,
            looped,
        )?);
        Ok(())
    }

    /// Stop the active playback but keep its stream for a quick restart.
    fn park(&mut self) {
        if let Some(active) = self.active.take() {
            active.stop();
            self.idle = Some(active);
        }
    }

    pub(crate) fn stop(&mut self) {
        if let Some(reference) = &mut self.reference {
            reference.paused = true;
        }
        self.waiting = None;
        self.preparation.cancel();
        self.park();
    }

    pub(crate) fn seek(&mut self, position: TimePosition) {
        if let Some(range) = &mut self.waiting {
            range.0 = position.min(range.1);
        }
        if let Some(active) = &self.active {
            active.seek(position);
        }
    }

    /// An example always plays the original, and other modes need a preview.
    pub(crate) fn set_mode(&mut self, mode: AuditionMode, has_preview: bool) {
        if self.reference.is_some() || (mode != AuditionMode::Original && !has_preview) {
            return;
        }
        self.mode = mode;
        if let Some(active) = &self.active {
            active.set_mode(mode);
        }
    }

    pub(crate) fn set_monitor(&mut self, db: f32) {
        if let Some(active) = &self.active
            && active.set_monitor(monitor_gain(db)).is_err()
        {
            return;
        }
        self.monitor_db = db;
    }

    pub(crate) fn is_soloed(&self, track: usize) -> bool {
        self.solo & crate::audition::solo_bit(track) != 0
    }

    pub(crate) fn toggle_solo(&mut self, track: usize) {
        if self.reference.is_some() {
            return;
        }
        self.solo ^= crate::audition::solo_bit(track);
        if let Some(active) = &self.active {
            active.set_solo(self.solo);
        }
    }

    pub(crate) fn replace_envelopes(&self, envelopes: Arc<[GainEnvelope]>) {
        if let Some(active) = &self.active {
            active.replace_envelopes(envelopes);
        }
    }

    /// Start waiting playback once its audio is ready. Returns what went wrong.
    pub(crate) fn poll(
        &mut self,
        project: Option<&Project>,
        preview: Option<&AnalysisPreview>,
    ) -> Option<String> {
        let result = self.preparation.poll()?;
        let waiting = self.waiting.take();
        let prepared = match result {
            Ok(prepared) => prepared,
            Err(error) if waiting.is_some() => return Some(error.to_string()),
            Err(error) => return Some(format!("Playback unavailable: {error}")),
        };
        let ((start, end), project) = waiting.zip(project)?;
        let envelopes = match crate::editor_audition_envelopes(project, preview, self.mode) {
            Ok(envelopes) => envelopes,
            Err(error) => return Some(error.to_string()),
        };
        if !prepared.is_current_sources(&project.audio_sources())
            || !project
                .source_stamps()
                .is_ok_and(|sources| prepared.matches_sources(&sources))
        {
            self.preparation.invalidate();
            return Some("Sources changed; prepare the session again before audition.".into());
        }
        self.play(prepared, envelopes, TimeRange { start, end })
            .err()
            .map(|error| error.to_string())
    }

    /// Where the active playback is. Finished playback is parked by this call.
    pub(crate) fn progress(&mut self) -> Option<Playback> {
        let active = self.active.as_ref()?;
        if active.failed() {
            self.active = None;
            self.idle = None;
            self.output = None;
            self.preparation.invalidate();
            return Some(Playback::Failed);
        }
        let position = active.position();
        if active.is_finished() {
            self.park();
            return Some(Playback::Finished(position));
        }
        Some(Playback::Playing(position))
    }

    /// Borrow monitoring for one example: original audio, every track, looped.
    pub(crate) fn begin_reference(&mut self, range: TimeRange, source_generation: u64) {
        self.reference = Some(ReferenceAudition {
            mode: self.mode,
            solo: self.solo,
            range,
            source_generation,
            paused: false,
        });
        self.mode = AuditionMode::Original;
        self.solo = 0;
    }

    pub(crate) fn has_reference(&self) -> bool {
        self.reference.is_some()
    }

    /// None without an example audition.
    pub(crate) fn reference_paused(&self) -> Option<bool> {
        self.reference.as_ref().map(|reference| reference.paused)
    }

    /// The example being heard is still the one selected on the same sources.
    pub(crate) fn reference_is_current(&self, source_generation: u64, range: Option<Span>) -> bool {
        self.reference.as_ref().is_none_or(|reference| {
            reference.source_generation == source_generation
                && range == Some((reference.range.start, reference.range.end))
        })
    }

    /// Give the borrowed monitoring back, after the window stopped playback.
    pub(crate) fn end_reference(&mut self) {
        if let Some(reference) = self.reference.take() {
            self.mode = reference.mode;
            self.solo = reference.solo;
        }
    }

    /// Pause or resume a playing example. Returns false when nothing plays.
    pub(crate) fn toggle_pause(&mut self) -> bool {
        let Some(active) = &self.active else {
            return false;
        };
        active.toggle_pause();
        if let Some(reference) = &mut self.reference {
            reference.paused = !reference.paused;
        }
        true
    }

    /// Mark a stopped example as playing again. Returns false without one.
    pub(crate) fn resume_reference(&mut self) -> bool {
        if let Some(reference) = &mut self.reference {
            reference.paused = false;
        }
        self.reference.is_some()
    }
}

fn monitor_gain(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

#[cfg(test)]
impl AuditionSession {
    pub(crate) fn waiting(&self) -> Option<Span> {
        self.waiting
    }
    /// Playback that waits for audio nobody prepares, so no test opens a device.
    pub(crate) fn wait_for(&mut self, range: Option<Span>) {
        self.waiting = range;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod fixture {
        use crate as rust_app;
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/common/supervised_fixture.rs"
        ));
    }

    fn drain(session: &mut AuditionSession, project: &Project) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut errors = vec![];
        while session.is_preparing() {
            errors.extend(session.poll(Some(project), None));
            assert!(Instant::now() < deadline, "audio preparation did not end");
            std::thread::sleep(Duration::from_millis(1));
        }
        errors
    }

    #[test]
    fn waiting_playback_seeks_stops_and_never_starts_late() {
        let (root, project, _audio) = fixture::session();
        let mut session = AuditionSession::default();
        session
            .start(&project, None, 10, Some((600, 17)))
            .expect("original playback needs no analysis");
        assert!(session.is_preparing() && !session.is_playing());
        assert_eq!(session.waiting(), Some((17, 600)));
        session.seek(40);
        assert_eq!(session.waiting(), Some((40, 600)));
        session.seek(900);
        assert_eq!(session.waiting(), Some((600, 600)));
        session.stop();
        assert!(!session.is_waiting());
        assert!(drain(&mut session, &project).is_empty());
        assert!(!session.is_playing(), "cancelled audio must stay silent");
        assert_eq!(session.progress(), None);

        session.mode = AuditionMode::Processed;
        assert!(
            session.start(&project, None, 0, None).is_err(),
            "processed playback needs a preview"
        );
        assert!(!session.is_waiting());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn changed_sources_are_rejected_after_preparation() {
        let (root, project, _audio) = fixture::session();
        let mut session = AuditionSession::default();
        session.start(&project, None, 0, None).unwrap();
        // The preparation read the original files; the Project now points elsewhere.
        let replacement = root.join("replacement.wav");
        std::fs::copy(&project.sources[0].path, &replacement).unwrap();
        let mut changed = project.clone();
        changed.sources[0].path = replacement;
        let errors = drain(&mut session, &changed);
        assert!(
            errors.iter().any(|e| e.contains("Sources changed")),
            "{errors:?}"
        );
        assert!(!session.is_playing() && !session.is_waiting());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_example_borrows_monitoring_and_gives_it_back() {
        let mut session = AuditionSession::default();
        session.set_mode(AuditionMode::Removed, false);
        assert_eq!(session.mode, AuditionMode::Original);
        session.set_mode(AuditionMode::Removed, true);
        session.toggle_solo(1);
        session.set_monitor(-12.0);

        session.begin_reference(TimeRange { start: 3, end: 9 }, 4);
        assert_eq!((session.mode, session.solo), (AuditionMode::Original, 0));
        session.set_mode(AuditionMode::Processed, true);
        session.toggle_solo(0);
        assert_eq!((session.mode, session.solo), (AuditionMode::Original, 0));
        assert!(session.reference_is_current(4, Some((3, 9))));
        assert!(!session.reference_is_current(5, Some((3, 9))));
        assert!(!session.reference_is_current(4, Some((3, 10))));

        session.stop();
        assert_eq!(session.reference_paused(), Some(true));
        assert!(!session.toggle_pause() && session.resume_reference());
        assert_eq!(session.reference_paused(), Some(false));
        session.end_reference();
        assert_eq!((session.mode, session.solo), (AuditionMode::Removed, 0b10));
        assert_eq!(session.monitor_db, -12.0);
        assert!(!session.resume_reference());
    }
}
