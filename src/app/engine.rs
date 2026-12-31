//! The app without its window, for the Blood interface. Every action goes through the same
//! messages as the buttons, so validation, undo and analysis stay in one place.
use super::{
    AUDIO_EXTENSIONS, CleanSlateApp, DialogAnswer, Message, PlaybackScroll, SoundParameter,
    SourceRequest, SuggestionAction, TimelineEvent, available_export_path, dialog_start_directory,
    startup,
};
use crate::{
    SpeakerId, TICKS_PER_SECOND, example_suggestions::DraftExample, shortcuts::Command,
    timeline::TimelineViewport,
};
use iced::window::raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, Win32WindowHandle, WindowHandle,
};
use std::{path::PathBuf, sync::mpsc};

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
    /// Nothing is open.
    Empty = 6,
    Exporting = 7,
    Exported = 8,
}

/// Whose voice is missing before anything can be cleaned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    Track(usize),
    /// A moment when nobody talks.
    Quiet,
}

/// Where an example came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Origin {
    /// Marked or confirmed by the owner.
    Owner = 0,
    /// Found by the app and not confirmed.
    Automatic = 1,
    /// Marked by the owner, but the analysis cannot use it.
    Rejected = 2,
}

/// A part of the recording the analysis learns from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Example {
    /// Names the example until the next change: its label, or below zero for an automatic one.
    pub id: i64,
    pub start: f64,
    pub end: f64,
    /// One bit for each track whose person talks; 0 is nobody.
    pub talking: u32,
    pub origin: Origin,
}

/// The sound settings the owner can turn, in the order the interface numbers them.
const SOUND: [SoundParameter; 5] = [
    SoundParameter::Attenuation,
    SoundParameter::Lead,
    SoundParameter::Open,
    SoundParameter::Close,
    SoundParameter::Gap,
];

pub struct Engine(CleanSlateApp, Option<mpsc::Receiver<Option<DialogAnswer>>>);

impl Engine {
    pub fn open(project: Option<PathBuf>) -> Self {
        let mut app = startup(project);
        app.playback_scroll = PlaybackScroll::Off;
        Self(app, None)
    }

    fn send(&mut self, message: Message) {
        // An open Iced dialog ignores every command, and this window shows none of them.
        self.0.app_dialog = None;
        self.0.import_dialog &= self.0.imports.is_busy();
        // Tasks only open the Iced window's own dialogs, which no message sent here does.
        let _ = self.0.update(message);
    }

    /// Show a system dialog beside the window; `tick` collects its answer.
    fn ask(&mut self, ask: impl FnOnce(rfd::FileDialog) -> Option<DialogAnswer> + Send + 'static) {
        if self.1.is_some() {
            return;
        }
        let (sender, answer) = mpsc::channel();
        let owner = Owner::active();
        let started = crate::worker_lifetime::spawn("cleanslate-dialog", move || {
            let dialog = rfd::FileDialog::new().set_directory(dialog_start_directory());
            let _ = sender.send(ask(match &owner {
                Some(owner) => dialog.set_parent(owner),
                None => dialog,
            }));
        });
        match started {
            Ok(_) => self.1 = Some(answer),
            Err(error) => self.0.messages = vec![error.to_string()],
        }
    }

    /// Ask for the microphone tracks of one recording.
    pub fn choose_tracks(&mut self) {
        self.ask(|dialog| {
            let files = dialog.add_filter("Audio", AUDIO_EXTENSIONS).pick_files()?;
            Some(DialogAnswer::Import(files))
        });
    }

    pub fn choose_project(&mut self) {
        self.ask(|dialog| {
            let dialog = dialog.add_filter("CleanSlate project", &["cleanslate"]);
            Some(DialogAnswer::Open(dialog.pick_file()?))
        });
    }

    /// Reopen the recording that was edited last. Every edit is saved in local storage.
    pub fn continue_last(&mut self) {
        if let Some(project) = crate::storage::latest_project() {
            self.0.begin_source_loading(SourceRequest::Open(project));
        }
    }

    pub fn can_continue(&self) -> bool {
        crate::storage::latest_project().is_some()
    }

    /// Close this recording and start with nothing open. Its saved copy stays.
    pub fn start_over(&mut self) -> bool {
        if !self.0.can_start_new_project() || !self.close() {
            return false;
        }
        self.0.reset_project(true);
        self.0.playback_scroll = PlaybackScroll::Off;
        self.0.messages.clear();
        true
    }

    /// Ask for a folder and write the cleaned tracks into a new folder inside it.
    pub fn export(&mut self) {
        self.0.export.outcome = None;
        self.ask(|dialog| {
            let folder = dialog.pick_folder()?;
            Some(DialogAnswer::ExportDestination(available_export_path(
                &folder,
            )))
        });
        if self.1.is_none() {
            self.0.export.outcome = Some(Err(format!(
                "Could not open the folder picker: {}",
                self.action_message()
            )));
        }
    }

    fn answered(&mut self, answer: DialogAnswer) {
        if let DialogAnswer::ExportDestination(folder) = answer {
            self.0.messages.clear();
            self.send(Message::Export);
            if let Some(dialog) = &mut self.0.export.dialog {
                dialog.destination = Some(folder);
                self.send(Message::SubmitExport);
            }
            if !self.0.export.is_busy() {
                // A rejected submission must not leave an invisible modal blocking input.
                self.0.export.dialog = None;
                let reason = self.0.messages.first().cloned().unwrap_or_else(|| {
                    "The tracks are not ready to save yet. Try again in a moment.".into()
                });
                self.0.export.outcome = Some(Err(reason));
            }
        } else {
            let _ = self.0.dialog_closed(Some(answer));
        }
    }

    /// Show the exported folder in the file manager.
    pub fn show_export(&mut self) {
        self.0.messages.clear();
        let program = match std::env::consts::OS {
            "windows" => "explorer.exe",
            "macos" => "open",
            _ => "xdg-open",
        };
        if let Some(Ok(folder)) = &self.0.export.outcome
            && let Err(error) = std::fs::read_dir(folder)
                .and_then(|_| std::process::Command::new(program).arg(folder).spawn())
        {
            self.0.messages = vec![format!("Could not open the export folder: {error}")];
        }
    }

    pub fn cancel_export(&mut self) {
        if self.0.export.is_busy() {
            self.send(Message::Cancel);
        }
    }

    /// The result belongs to the export screen, not to the next export attempt.
    pub fn dismiss_export(&mut self) {
        if !self.0.export.is_busy() {
            self.0.export.outcome = None;
        }
    }

    pub fn export_error(&self) -> &str {
        match &self.0.export.outcome {
            Some(Err(error)) => error,
            _ => "",
        }
    }

    /// Read immediately after an action, even when analysis has its own error.
    pub fn action_message(&self) -> &str {
        self.0.messages.first().map_or("", String::as_str)
    }

    /// Finish saving before the program ends. Returns false when work was not saved.
    pub fn close(&mut self) -> bool {
        self.play(false);
        self.0.settle_sound_drag();
        let project = self.0.project.as_ref();
        project.is_none_or(|project| match project.flush_recovery() {
            Ok(()) => true,
            Err(error) => {
                self.0.messages = vec![format!("Your latest changes could not be saved: {error}")];
                false
            }
        })
    }

    /// Collect background work and the playback position. Call it several times a second.
    pub fn tick(&mut self) {
        match self.1.as_ref().map(mpsc::Receiver::try_recv) {
            None | Some(Err(mpsc::TryRecvError::Empty)) => {}
            Some(answer) => {
                self.1 = None;
                if let Ok(Some(answer)) = answer {
                    self.answered(answer);
                }
            }
        }
        self.send(Message::Tick);
        self.send(Message::PlaybackFrame);
        // Tracks chosen together come from one recording: use all their channels, on one clock.
        if !self.0.imports.choices.is_empty() {
            self.send(Message::ConfirmChannels);
        }
        if !self.0.imports.is_busy()
            && let Some(project) = &self.0.project
            && !project.supplied_alignment()
            && project.require_alignment().is_err()
        {
            self.send(Message::SuppliedAlignment(true));
        }
    }

    pub fn stage(&self) -> Stage {
        let analysis = &self.0.analysis;
        if self.0.imports.is_busy() {
            return Stage::Loading;
        }
        if self.0.project.is_none() {
            return Stage::Empty;
        }
        if self.0.export.is_busy() {
            return Stage::Exporting;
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
        } else if matches!(self.0.export.outcome, Some(Ok(_))) {
            Stage::Exported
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

    /// What the owner must mark by hand when the app found no clear moment itself.
    pub fn missing(&self) -> Option<Missing> {
        let project = self.0.project.as_ref()?;
        let readiness = &self.0.readiness;
        let track = readiness.missing_speakers.first().and_then(|speaker| {
            let mut sources = project.sources.iter();
            sources.position(|source| source.speaker_id == *speaker)
        });
        track
            .map(Missing::Track)
            .or((!readiness.room_tone).then_some(Missing::Quiet))
    }

    /// Percent of the running export.
    pub fn export_progress(&self) -> u8 {
        self.0.export.render_progress().unwrap_or(100)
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

    /// Hear the recording as it was (0), the cleaned sound (1) or only what was removed (2).
    pub fn hear(&mut self, what: u8) {
        self.send(match what {
            0 => Message::Original,
            1 => Message::Processed,
            _ => Message::Removed,
        });
    }

    /// Hear only this track, or stop doing so. Several tracks can be soloed together.
    pub fn toggle_solo(&mut self, track: usize) {
        self.send(Message::SoloTrack(track));
    }

    pub fn is_soloed(&self, track: usize) -> bool {
        self.0.audition.is_soloed(track)
    }

    /// Attenuation in dB, then in ms: full volume before speech, fade to full volume, fade to reduced volume, ignored gap.
    pub fn sound(&self, setting: usize) -> f32 {
        let setting = SOUND.get(setting);
        setting.map_or(0.0, |setting| setting.value(self.0.preview_parameters))
    }

    /// Turn a sound setting. The result follows at once; [`Self::settle_sound`] saves it.
    pub fn turn_sound(&mut self, setting: usize, value: f32) {
        if let Some(&setting) = SOUND.get(setting) {
            self.send(Message::DragSound(setting, value));
        }
    }

    /// Save the turned settings as one undo step.
    pub fn settle_sound(&mut self) {
        self.0.export.outcome = None;
        self.send(Message::RefreshPreview);
    }

    /// Whether turned-down moments are silent instead of quieter.
    pub fn is_silencing(&self) -> bool {
        self.0.preview_parameters.mute
    }

    pub fn toggle_silencing(&mut self) {
        self.send(Message::Mute);
        self.settle_sound();
    }

    /// Return every sound setting to its normal value, as one undo step.
    pub fn reset_sound(&mut self) {
        // `Message::ResetSound` saves each setting as its own step.
        for setting in SOUND {
            let normal = setting.value(Default::default());
            setting.set(&mut self.0.preview_parameters, normal);
        }
        self.settle_sound();
    }

    pub fn can_undo_sound(&self) -> bool {
        let project = self.0.project.as_ref();
        project.is_some_and(|project| project.can_undo_sound())
    }

    /// Whether every track is brought to the same speech loudness.
    pub fn is_matching_levels(&self) -> bool {
        self.0.preview_parameters.level_match
    }

    pub fn toggle_level_match(&mut self) {
        self.0.preview_parameters.level_match ^= true;
        self.settle_sound();
    }

    /// How many dB a track is raised or lowered to match the others; 0 when it is left alone.
    pub fn level_change(&self, track: usize) -> f32 {
        let result = self.0.analysis.effective.as_ref();
        let level = result.and_then(|result| result.levels.get(track));
        level.and_then(|level| level.gain_db).unwrap_or(0.0)
    }

    pub fn undo_sound(&mut self) {
        self.0.export.outcome = None;
        self.send(Message::InvokeAction(Command::UndoSound));
    }

    /// What the analysis learns from: the owner's examples, then the automatic ones.
    pub fn examples(&self) -> Vec<Example> {
        let Some(project) = &self.0.project else {
            return vec![];
        };
        let bits = |speakers: &[SpeakerId]| {
            let sources = project.sources.iter().take(32).enumerate();
            sources
                .filter(|(_, source)| speakers.contains(&source.speaker_id))
                .fold(0, |bits, (track, _)| bits | 1 << track)
        };
        let seconds = |time| time as f64 / TICKS_PER_SECOND as f64;
        let rejected = self.0.analysis.rejected_examples();
        let owned = project.reference_labels().iter().map(|label| Example {
            id: label.id as i64,
            start: seconds(label.range.start),
            end: seconds(label.range.end),
            talking: bits(&label.active_speakers),
            origin: if rejected.contains(&label.id) {
                Origin::Rejected
            } else {
                Origin::Owner
            },
        });
        let drafts = self.0.analysis.draft_examples().iter();
        let automatic = drafts.zip(1..).map(|(draft, number)| Example {
            id: -number,
            start: seconds(draft.range.start),
            end: seconds(draft.range.end),
            talking: bits(draft.speaker.as_slice()),
            origin: Origin::Automatic,
        });
        owned.chain(automatic).collect()
    }

    fn automatic_example(&self, id: i64) -> Option<DraftExample> {
        let index = usize::try_from(id.checked_neg()?.checked_sub(1)?).ok()?;
        self.0.analysis.draft_examples().get(index).copied()
    }

    /// Stop learning from an example. The app looks for another in place of an automatic one.
    pub fn remove_example(&mut self, id: i64) {
        self.0.export.outcome = None;
        if let Some(example) = self.automatic_example(id) {
            self.send(Message::Suggestion(example, SuggestionAction::Dismiss));
        } else if let Ok(id) = u64::try_from(id) {
            self.send(Message::RemoveReference(id));
        }
    }

    /// Accept what the draft was made from.
    pub fn accept_draft(&mut self) {
        if self.0.analysis.is_draft() {
            self.0.export.outcome = None;
            self.send(Message::InvokeAction(Command::ConfirmExamples));
        }
    }

    /// Say who talks between two times; nobody is room tone. Replaces what was said there before,
    /// and `changed` if this corrects an example.
    pub fn say_who_talks(
        &mut self,
        start: f64,
        end: f64,
        tracks: &[usize],
        changed: Option<i64>,
    ) -> bool {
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
        let automatic = changed.and_then(|id| self.automatic_example(id));
        // A mark by hand replaces that person's unconfirmed automatic examples; keep them all.
        self.accept_draft();
        self.0.export.outcome = None;
        self.0.selected_example = match automatic {
            // Confirming it just gave it a label.
            Some(example) => self.0.project.as_ref().and_then(|project| {
                let mut labels = project.reference_labels().iter();
                let label = labels.find(|label| {
                    label.range == example.range
                        && label.active_speakers == example.speaker.as_slice()
                });
                label.map(|label| label.id)
            }),
            None => changed.and_then(|id| u64::try_from(id).ok()),
        };
        self.0.reference_speakers = speakers;
        self.0.capture_calibration_range(ticks(start), ticks(end));
        self.send(Message::SaveReference(true));
        self.0.calibration_error.is_none()
    }

    pub fn undo(&mut self) {
        self.0.export.outcome = None;
        self.send(Message::UndoReferences);
    }

    pub fn redo(&mut self) {
        self.0.export.outcome = None;
        self.send(Message::RedoReferences);
    }

    pub fn can_undo(&self) -> bool {
        let project = self.0.project.as_ref();
        project.is_some_and(|project| project.can_undo_reference_labels())
    }
}

/// The window a system dialog belongs to, so it opens in front and holds input until it closes.
struct Owner(std::num::NonZeroIsize);

impl Owner {
    #[cfg(windows)]
    fn active() -> Option<Self> {
        // SAFETY: takes no arguments and returns a handle or null.
        let window =
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() } as isize;
        std::num::NonZeroIsize::new(window).map(Self)
    }

    #[cfg(not(windows))]
    fn active() -> Option<Self> {
        None
    }
}

impl HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the window outlives its dialog, which disables it until it closes.
        Ok(unsafe { WindowHandle::borrow_raw(Win32WindowHandle::new(self.0).into()) })
    }
}

impl HasDisplayHandle for Owner {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::windows())
    }
}

fn ticks(seconds: f64) -> crate::TimePosition {
    (seconds.max(0.0) * TICKS_PER_SECOND as f64) as crate::TimePosition
}

#[cfg(test)]
mod speed;
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    mod sequences;

    mod fixture {
        use crate as rust_app;
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/common/supervised_fixture.rs"
        ));
    }

    /// Tick until the engine rests in a stage the owner acts on.
    fn rest(engine: &mut Engine) -> Stage {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            engine.tick();
            let stage = engine.stage();
            let busy = matches!(stage, Stage::Loading | Stage::Working | Stage::Exporting);
            if !busy && !engine.0.readiness_due {
                return stage;
            }
            assert!(
                Instant::now() < deadline,
                "still {stage:?}: {}",
                engine.status()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_recording_goes_from_chosen_tracks_to_exported_files() {
        let (root, project, _) = fixture::session();
        let paths = project.source_paths();
        let originals: Vec<_> = paths.iter().map(|p| std::fs::read(p).unwrap()).collect();
        // A first launch opens the Iced window's purchase message, which this window never shows.
        let app = CleanSlateApp {
            app_dialog: Some(super::super::AppDialog::Support),
            ..CleanSlateApp::default()
        };
        let mut engine = Engine(app, None);
        // Unit tests leave automatic analysis off unless they ask for it.
        engine.0.analysis = crate::analysis_session::AnalysisSession::preparing_with_auto_start();
        assert_eq!(engine.stage(), Stage::Empty);

        engine.answered(DialogAnswer::Import(paths.clone()));
        // Four seconds hold no clear automatic example, so the owner is asked for each voice.
        assert_eq!(rest(&mut engine), Stage::NeedsHelp, "{}", engine.status());
        assert_eq!((engine.tracks(), engine.examples().len()), (2, 0));
        assert_eq!(engine.missing(), Some(Missing::Track(0)));
        assert!(engine.say_who_talks(0.5, 1.5, &[0], None));
        rest(&mut engine);
        assert_eq!(engine.missing(), Some(Missing::Track(1)));
        assert!(engine.say_who_talks(2.0, 2.75, &[1], None));
        rest(&mut engine);
        assert_eq!(engine.missing(), Some(Missing::Quiet));
        assert!(engine.say_who_talks(0.0, 0.25, &[], None));
        assert_eq!(rest(&mut engine), Stage::Ready, "{}", engine.status());
        assert_eq!(engine.missing(), None);

        // An example can be corrected in place, and the sound turned with one undo step.
        let example = engine.examples()[1];
        assert_eq!((example.talking, example.origin), (0b10, Origin::Owner));
        assert!(engine.say_who_talks(2.0, 2.7, &[1], Some(example.id)));
        assert_eq!(engine.examples().len(), 3);
        assert_eq!(engine.examples()[1].end, 2.7);
        assert_eq!(rest(&mut engine), Stage::Ready, "{}", engine.status());
        let quietest = |engine: &Engine| {
            let mut gains = [1.0; 200];
            assert!(engine.gains(1, 0.0, 4.0, &mut gains));
            gains.iter().copied().fold(1.0, f32::min)
        };
        let before = (engine.sound(0), quietest(&engine));
        for db in [-10.0, -8.0, -6.0] {
            engine.turn_sound(0, db);
        }
        engine.settle_sound();
        rest(&mut engine);
        assert_eq!(engine.sound(0), -6.0);
        assert!(quietest(&engine) > before.1);
        engine.undo_sound();
        rest(&mut engine);
        assert_eq!((engine.sound(0), quietest(&engine)), before);
        assert!(!engine.can_undo_sound());

        // New recordings start with every voice at the same loudness.
        assert!(engine.is_matching_levels());
        engine.toggle_level_match();
        rest(&mut engine);
        assert!(!engine.is_matching_levels());
        engine.toggle_level_match();
        rest(&mut engine);
        assert!(engine.is_matching_levels());

        // Full volume can come earlier than the voice.
        let opened = |engine: &Engine| {
            let mut gains = [1.0; 400];
            assert!(engine.gains(1, 0.0, 4.0, &mut gains));
            gains.iter().position(|&gain| gain == 1.0).unwrap()
        };
        engine.turn_sound(1, 0.0);
        engine.settle_sound();
        rest(&mut engine);
        let with_the_voice = opened(&engine);
        engine.turn_sound(1, 200.0);
        engine.settle_sound();
        rest(&mut engine);
        let earlier = with_the_voice - opened(&engine);
        assert!((19..=21).contains(&earlier), "{earlier} steps of 10 ms");
        engine.reset_sound();
        rest(&mut engine);
        assert_eq!(engine.sound(1), 30.0);

        let folder = root.join("out");
        engine.answered(DialogAnswer::ExportDestination(folder.clone()));
        assert_eq!(engine.stage(), Stage::Exporting);
        engine.cancel_export();
        assert_eq!(rest(&mut engine), Stage::Ready);
        assert!(!engine.export_error().is_empty());
        assert!(!folder.exists());

        let saving = engine.0.export.stall();
        engine.cancel_export();
        assert!(saving.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(engine.stage(), Stage::Exporting);
        assert!(!engine.start_over());
        engine.0.export.abandon();

        let blocked = root.join("not-a-folder");
        std::fs::write(&blocked, b"keep").unwrap();
        engine.answered(DialogAnswer::ExportDestination(blocked.join("out")));
        assert_eq!(rest(&mut engine), Stage::Ready);
        assert!(!engine.export_error().is_empty());
        assert_eq!(std::fs::read(blocked).unwrap(), b"keep");

        engine.answered(DialogAnswer::ExportDestination(folder.clone()));
        assert_eq!(rest(&mut engine), Stage::Exported, "{}", engine.status());
        assert!(engine.export_error().is_empty());
        engine.dismiss_export();
        assert_eq!(engine.stage(), Stage::Ready);
        engine.answered(DialogAnswer::ExportDestination(root.join("again")));
        assert_eq!(rest(&mut engine), Stage::Exported);
        std::fs::rename(root.join("again"), root.join("moved")).unwrap();
        engine.show_export();
        assert!(engine.action_message().contains("Could not open"));
        assert_eq!(engine.stage(), Stage::Exported);
        let files = std::fs::read_dir(&folder).unwrap().flatten();
        let wavs = files.filter(|f| f.path().extension().is_some_and(|e| e == "wav"));
        assert_eq!(wavs.count(), 2);
        for (path, original) in paths.iter().zip(&originals) {
            assert_eq!(&std::fs::read(path).unwrap(), original);
        }

        // Another change makes the exported files old.
        let quiet = engine.examples()[2];
        assert_eq!(quiet.talking, 0);
        engine.remove_example(quiet.id);
        assert_eq!(rest(&mut engine), Stage::NeedsHelp, "{}", engine.status());
        engine.undo();
        assert_eq!(rest(&mut engine), Stage::Ready, "{}", engine.status());
        let marked = engine.examples();
        engine.undo();
        assert_ne!(engine.examples(), marked);
        engine.redo();
        assert_eq!(engine.examples(), marked);
        while engine.can_undo() {
            engine.undo();
        }
        assert_eq!(rest(&mut engine), Stage::NeedsHelp, "{}", engine.status());
        assert!(engine.close());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_recovery_blocks_start_over_even_with_an_analysis_error() {
        let (root, mut project, _) = fixture::session();
        let path = project.path().to_owned();
        project.save_in_background();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let mut changed = project.parameters();
        changed.level_match = !changed.level_match;
        project.set_parameters(changed).unwrap();
        let mut app = CleanSlateApp {
            project: Some(project),
            preview_parameters: changed,
            ..Default::default()
        };
        app.analysis.error = Some("Analysis failed".into());
        let mut engine = Engine(app, None);
        assert_eq!(engine.stage(), Stage::Problem);
        assert!(!engine.start_over());
        assert!(engine.action_message().contains("could not be saved"));
        assert_eq!(engine.is_matching_levels(), changed.level_match);
        std::fs::remove_dir(&path).unwrap();
        assert!(engine.start_over());
        assert_eq!(engine.stage(), Stage::Empty);
        assert_eq!(crate::Project::open(&path).unwrap().parameters(), changed);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unusable_choices_are_explained_and_leave_nothing_open() {
        let mut engine = Engine::open(None);
        engine.answered(DialogAnswer::Import(vec!["notes.txt".into()]));
        assert_eq!(engine.stage(), Stage::Empty);
        assert!(!engine.status().is_empty());
        assert!(!engine.say_who_talks(0.0, 1.0, &[0], None));
        engine.start_over();
        assert!(engine.status().is_empty());
    }
}
