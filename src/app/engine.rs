//! The app without its window, for the Blood interface trial. Every action goes through the same
//! messages as the buttons, so validation, undo and analysis stay in one place.
use super::{CleanSlateApp, Message, PlaybackScroll, TimelineEvent, startup};
use crate::{SpeakerId, TICKS_PER_SECOND, shortcuts::Command, timeline::TimelineViewport};

/// What the owner can do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stage {
    Loading = 0,
    Working = 1,
    Draft = 2,
    Ready = 3,
    /// Someone must be marked by hand.
    NeedsHelp = 4,
    Problem = 5,
}

pub struct Engine(CleanSlateApp);

impl Engine {
    pub fn open(project: std::path::PathBuf) -> Self {
        let mut app = startup(Some(project));
        app.playback_scroll = PlaybackScroll::Off;
        Self(app)
    }

    fn send(&mut self, message: Message) {
        // Tasks only open native dialogs, which no message sent here does.
        let _ = self.0.update(message);
    }

    /// Collect background work and the playback position. Call it several times a second.
    pub fn tick(&mut self) {
        self.send(Message::Tick);
        self.send(Message::PlaybackFrame);
    }

    pub fn stage(&self) -> Stage {
        let analysis = &self.0.analysis;
        if self.0.project.is_none() || self.0.imports.is_busy() {
            return if self.0.messages.is_empty() || self.0.imports.is_busy() {
                Stage::Loading
            } else {
                Stage::Problem
            };
        }
        if analysis.is_busy()
            || analysis.awaits_auto()
            || analysis.is_preparing()
            || analysis.is_checking()
        {
            Stage::Working
        } else if analysis.error.is_some() {
            Stage::Problem
        } else if analysis.is_draft() {
            Stage::Draft
        } else if self.0.export_available() {
            Stage::Ready
        } else {
            Stage::NeedsHelp
        }
    }

    /// The running step, or the reason nothing can run.
    pub fn status(&self) -> String {
        let analysis = &self.0.analysis;
        let problem = analysis.error.clone().or(self.0.calibration_error.clone());
        problem
            .or_else(|| analysis.running().map(|run| run.stage()))
            .or_else(|| analysis.preparation_stage())
            .or_else(|| self.0.messages.first().cloned())
            .unwrap_or_default()
    }

    pub fn tracks(&self) -> usize {
        self.0.project.as_ref().map_or(0, |p| p.sources.len())
    }

    pub fn track_name(&self, track: usize) -> String {
        let source = self.0.project.as_ref().and_then(|p| p.sources.get(track));
        source.map_or_else(String::new, |source| source.display_name())
    }

    pub fn duration(&self) -> f64 {
        self.0.timeline.total_samples() as f64 / TICKS_PER_SECOND as f64
    }

    pub fn position(&self) -> f64 {
        self.0.timeline.playhead() as f64 / TICKS_PER_SECOND as f64
    }

    /// Fill `levels` with the loudest sample (0 to 1) in equal steps from `start` to `end` seconds.
    /// Returns false while the waveform is loading.
    pub fn levels(&self, track: usize, start: f64, end: f64, levels: &mut [f32]) -> bool {
        levels.fill(0.0);
        let Some(waveform) = self.0.waveforms.get(track) else {
            return false;
        };
        let (start, end) = (ticks(start), ticks(end));
        if end <= start || levels.is_empty() {
            return false;
        }
        let mut view = TimelineViewport::new(self.0.timeline.total_samples());
        view.fit_range(start, end);
        let steps = levels.len();
        for peak in waveform.visible_peaks(&view, steps as f32) {
            let at = peak.start.saturating_sub(start) as u128 * steps as u128;
            let step = (at / (end - start) as u128) as usize;
            if let Some(level) = levels.get_mut(step) {
                *level = level.max(peak.max.abs()).max(peak.min.abs()).min(1.0);
            }
        }
        true
    }

    /// Fill `gains` with how far each step is turned down: 1 is untouched, 0 is silent.
    /// Returns false while there is no result.
    pub fn gains(&self, track: usize, start: f64, end: f64, gains: &mut [f32]) -> bool {
        gains.fill(1.0);
        let preview = self.0.analysis.preview.as_ref();
        let Some(envelope) = preview.and_then(|preview| preview.envelopes.get(track)) else {
            return false;
        };
        let step = (end - start) / gains.len().max(1) as f64;
        for (index, gain) in gains.iter_mut().enumerate() {
            *gain = envelope.gain_at_time(ticks(start + step * (index as f64 + 0.5)));
        }
        true
    }

    pub fn is_playing(&self) -> bool {
        self.0.audition.is_playing() || self.0.audition.is_waiting()
    }

    pub fn play(&mut self, playing: bool) {
        self.send(if playing {
            Message::Audition
        } else {
            Message::Stop
        });
    }

    pub fn seek(&mut self, seconds: f64) {
        self.send(Message::Timeline(TimelineEvent::Seek(ticks(seconds))));
    }

    /// Hear the cleaned sound, or the recording as it was.
    pub fn hear_cleaned(&mut self, cleaned: bool) {
        self.send(if cleaned {
            Message::Processed
        } else {
            Message::Original
        });
    }

    pub fn attenuation(&self) -> f32 {
        self.0.preview_parameters.attenuation_db
    }

    pub fn set_attenuation(&mut self, db: f32) {
        self.send(Message::Attenuation(db));
        self.send(Message::RefreshPreview);
    }

    /// Accept what the draft was made from.
    pub fn accept_draft(&mut self) {
        self.send(Message::InvokeAction(Command::ConfirmExamples));
    }

    /// Say who talks between two times; nobody is room tone. Replaces what was said there before.
    pub fn say_who_talks(&mut self, start: f64, end: f64, tracks: &[usize]) -> bool {
        let Some(project) = &self.0.project else {
            return false;
        };
        let speakers: Vec<SpeakerId> = tracks
            .iter()
            .filter_map(|&track| project.sources.get(track))
            .map(|source| source.speaker_id)
            .collect();
        if speakers.len() != tracks.len() {
            return false;
        }
        self.0.selected_example = None;
        self.0.reference_speakers = speakers;
        self.0.capture_calibration_range(ticks(start), ticks(end));
        self.send(Message::SaveReference(true));
        self.0.calibration_error.is_none()
    }

    pub fn undo(&mut self) {
        self.send(Message::UndoReferences);
    }

    pub fn marks(&self) -> usize {
        let project = self.0.project.as_ref();
        project.map_or(0, |project| project.reference_labels().len())
    }
}

fn ticks(seconds: f64) -> crate::TimePosition {
    (seconds.max(0.0) * TICKS_PER_SECOND as f64) as crate::TimePosition
}
