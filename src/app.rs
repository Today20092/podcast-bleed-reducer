use crate::{
    AutomixParameters, Project, SpeakerId, TimeRange,
    analysis_session::{AnalysisSession, AnalysisUpdate},
    appearance::{self, Appearance, colors},
    audition::AuditionMode,
    audition_session::{AuditionSession, Playback},
    export_session::{Delivery, ExportDialog, ExportSession},
    gui_controls::button,
    gui_icons::ToolbarIcon,
    import_session::{ImportSession, ImportUpdate, SourceRequest},
    shortcuts::{Binding, Command, Context, DEFINITIONS, Shortcuts},
    timebase::{TICKS_PER_SECOND, TimePosition},
    timeline::{PlaybackScroll, TimelineEvent, TimelineViewport},
    timeline_canvas::{self, ExampleEvent, TimelineCanvas},
    waveform_cache::WaveformCache,
};
use iced::{
    Element, Fill, Length, Subscription, Task, Theme, keyboard,
    widget::{
        Space, canvas, column, container, mouse_area, opaque, progress_bar, responsive, row,
        scrollable, slider, stack, text, text_input,
    },
    window,
};
mod button {
    pub use iced::widget::button::*;
}
mod preference_saves;
mod presets;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[cfg(test)]
fn editor_theme() -> Theme {
    Appearance::Dark.theme()
}

fn secondary_button(theme: &Theme, status: button::Status) -> button::Style {
    let c = colors(theme);
    let mut style = button::secondary(theme, status);
    style.background = Some(iced::Background::Color(match status {
        button::Status::Hovered => c.hover,
        button::Status::Pressed => c.pressed,
        _ => c.control,
    }));
    style.text_color = if status == button::Status::Disabled {
        c.disabled
    } else {
        theme.palette().text
    };
    style.border = iced::Border {
        color: c.border,
        width: 1.0,
        radius: 6.0.into(),
    };
    style.shadow = if matches!(status, button::Status::Pressed | button::Status::Disabled) {
        iced::Shadow::default()
    } else {
        iced::Shadow {
            color: iced::Color {
                a: 0.12,
                ..iced::Color::BLACK
            },
            offset: iced::Vector::new(0.0, 1.0),
            blur_radius: 2.0,
        }
    };
    style
}

fn primary_button(theme: &Theme, status: button::Status) -> button::Style {
    let c = colors(theme);
    if status == button::Status::Disabled {
        return secondary_button(theme, status);
    }
    button::Style {
        background: Some(iced::Background::Color(match status {
            button::Status::Hovered => c.action_hover,
            button::Status::Pressed => c.action_pressed,
            _ => theme.palette().primary,
        })),
        text_color: c.action_text,
        border: iced::Border {
            radius: 6.0.into(),
            ..iced::Border::default()
        },
        shadow: if status == button::Status::Pressed {
            iced::Shadow::default()
        } else {
            iced::Shadow {
                color: iced::Color {
                    a: 0.16,
                    ..iced::Color::BLACK
                },
                offset: iced::Vector::new(0.0, 1.0),
                blur_radius: 3.0,
            }
        },
        ..button::primary(theme, status)
    }
}

fn editor_panel(theme: &Theme) -> container::Style {
    let c = colors(theme);
    container::Style {
        background: Some(c.panel.into()),
        text_color: Some(theme.palette().text),
        border: iced::Border {
            color: c.panel_border,
            width: 1.0,
            radius: 5.0.into(),
        },
        ..container::Style::default()
    }
}

fn inspector_heading(label: &str) -> iced::widget::Text<'_> {
    text(label).size(16).font(iced::Font {
        weight: iced::font::Weight::Semibold,
        ..iced::Font::with_name("Segoe UI")
    })
}

fn inspector_button(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = secondary_button(theme, status);
    style.border.color = colors(theme).panel_border;
    style
}

fn sound_button(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = secondary_button(theme, status);
    style.shadow = iced::Shadow::default();
    if status == button::Status::Active {
        style.background = Some(colors(theme).surface.into());
    }
    style
}

fn dialog_start_directory() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|path| path.join("Documents"))
        .filter(|path| path.is_dir())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
        })
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Lock a status line whose only value is one replaceable string. A writer that panicked left
/// a complete older or newer line, so a poisoned lock is safe to read and overwrite.
fn status_line(status: &Mutex<String>) -> std::sync::MutexGuard<'_, String> {
    status
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

const AUDIO_EXTENSIONS: &[&str] = &[
    "wav", "bwf", "aif", "aiff", "flac", "mp3", "m4a", "mp4", "ogg",
];

fn available_export_path(directory: &std::path::Path) -> PathBuf {
    let mut path = directory.join("CleanSlate export");
    for suffix in 2.. {
        if !path.exists() {
            return path;
        }
        path = directory.join(format!("CleanSlate export {suffix}"));
    }
    unreachable!()
}

fn ownership_summary(speakers: &[SpeakerId], states: &[crate::TemporalTrackState]) -> String {
    use crate::TemporalTrackState::{Owned, UncertainUnity};
    let owners = speakers
        .iter()
        .zip(states)
        .filter(|(_, state)| **state == Owned)
        .map(|(speaker, _)| format!("Speaker {}", speaker.0))
        .collect::<Vec<_>>();
    let uncertain = states.contains(&UncertainUnity);
    let mut summary = if owners.is_empty() {
        if uncertain {
            "Speaker activity uncertain"
        } else {
            "No active speaker"
        }
        .to_string()
    } else {
        format!(
            "{}{}",
            if owners.len() > 1 {
                "Overlap: "
            } else {
                "Active: "
            },
            owners.join(" + ")
        )
    };
    if uncertain && !owners.is_empty() {
        summary.push_str(" · other speakers uncertain");
    }
    summary
}

fn ownership_meter_left(playhead_x: f32, width: f32, meter_width: f32) -> f32 {
    (playhead_x - meter_width / 2.0).clamp(0.0, (width - meter_width).max(0.0))
}

fn example_time(time: TimePosition) -> String {
    let hundredths = (time as u128 * 100 + TICKS_PER_SECOND as u128 / 2) / TICKS_PER_SECOND as u128;
    format!(
        "{}:{:02}.{:02}",
        hundredths / 6000,
        hundredths / 100 % 60,
        hundredths % 100
    )
}

use crate::example_status::ExampleState;

fn example_speakers(label: &crate::ReferenceLabel) -> String {
    if label.active_speakers.is_empty() {
        "Room tone".to_owned()
    } else {
        label
            .active_speakers
            .iter()
            .map(|speaker| format!("Speaker {}", speaker.0))
            .collect::<Vec<_>>()
            .join(" + ")
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod app_menu_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppDialog {
    Settings,
    About,
    Support,
}

#[derive(Debug, Clone)]
enum UpdateOutcome {
    Cleaned(Result<PathBuf, String>),
    Checked(Option<crate::updater::Offer>, Result<PathBuf, String>),
    Downloaded(crate::updater::Prepared),
}
struct UpdateDialog {
    offer: Option<crate::updater::Offer>,
    prepared: Option<crate::updater::Prepared>,
    previous: Option<crate::updater::Prepared>,
    prereleases: bool,
    status: Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
    busy: bool,
    eligibility: Result<PathBuf, String>,
    recovery_requested: bool,
}
impl Default for UpdateDialog {
    fn default() -> Self {
        Self {
            offer: None,
            prepared: None,
            previous: None,
            prereleases: false,
            status: Arc::new(Mutex::new(
                "Choose Check now. No requests run at startup.".into(),
            )),
            cancel: Arc::new(AtomicBool::new(false)),
            busy: false,
            eligibility: Err("Checking installation eligibility…".into()),
            recovery_requested: false,
        }
    }
}

#[cfg(test)]
mod update_close_tests;

#[derive(Debug, Clone, Copy)]
enum AppLink {
    Releases,
    Help,
    GitHub,
    ReportBug,
    Purchase,
    Sponsor,
    Roadmap,
}

impl AppLink {
    fn url(self) -> &'static str {
        match self {
            Self::Releases => crate::updater::RELEASES,
            Self::Purchase => "https://ko-fi.com/ayoubab1",
            Self::Sponsor => "https://github.com/sponsors/Today20092",
            Self::Roadmap => {
                "https://github.com/Today20092/podcast-bleed-reducer/blob/main/ROADMAP.md"
            }
            Self::Help => {
                "https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/editor-workflow.md"
            }
            Self::GitHub => "https://github.com/Today20092/podcast-bleed-reducer",
            Self::ReportBug => {
                "https://github.com/Today20092/podcast-bleed-reducer/issues/new/choose"
            }
        }
    }
}

fn menu_action(index: usize) -> Message {
    if index == 7 {
        return Message::InvokeAction(Command::CheckUpdates);
    }
    if index == 6 {
        return Message::InvokeAction(Command::Support);
    }
    crate::gui_controls::message(legacy_menu_action(index))
}

fn version_info(version: &str, build: Option<&str>, os: &str, arch: &str) -> String {
    let mut info = format!("CleanSlate {version}");
    if let Some(build) = build {
        info.push_str(&format!("\nBuild: {build}"));
    }
    info.push_str(&format!("\nPlatform: {os} ({arch})"));
    info
}

fn version_info_with_graphics(
    mut info: String,
    backend: &str,
    adapter: &str,
    scale: Option<f32>,
) -> String {
    fn hardware_field(value: &str) -> String {
        let value: String = value
            .chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect();
        let value = value.trim();
        if value.is_empty()
            || value.contains(":\\")
            || value.contains(":/")
            || value.starts_with('/')
            || value.starts_with("\\\\")
        {
            return "unavailable".into();
        }
        value.to_owned()
    }
    let scale = scale
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .map_or_else(|| "unavailable".into(), |scale| format!("{scale:.2}x"));
    info.push_str(&format!(
        "\nGraphics backend: {}\nGraphics adapter: {}\nWindow scale: {scale}\nDisplay refresh: unavailable (current GUI API)",
        hardware_field(backend),
        hardware_field(adapter),
    ));
    info
}

fn open_app_link(link: AppLink) -> Result<(), String> {
    use std::process::{Command, Stdio};
    #[cfg(target_os = "windows")]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("powershell.exe");
        // Only the fixed HTTPS allowlist enters this script; no project text.
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!(
                "try {{ Start-Process -FilePath '{}' -ErrorAction Stop }} catch {{ exit 1 }}",
                link.url()
            ),
        ]);
        command.creation_flags(0x08000000);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = Command::new("/usr/bin/open");
        command.arg(link.url());
        command
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut command = {
        let mut command = Command::new("xdg-open");
        command.arg(link.url());
        command
    };
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("The default browser launcher failed. Check your browser association.".into())
    }
}

pub struct CleanSlateApp {
    /// One native dialog at a time; its answer arrives as `Message::DialogClosed`.
    dialog_open: bool,
    preset_dialog: Option<presets::PresetDialog>,
    update_dialog: Option<UpdateDialog>,
    shortcuts: Shortcuts,
    shortcut_capture: Option<(Command, Option<Binding>)>,
    shortcut_hint_generation: u64,
    unlock_playhead_when_zooming: bool,
    appearance: Appearance,
    preferences_path: Option<PathBuf>,
    appearance_error: Option<String>,
    preference_saves: preference_saves::PreferenceSaves,
    settings_selected: usize,
    menu_open: bool,
    menu_selected: usize,
    app_dialog: Option<AppDialog>,
    about_selected: usize,
    support_selected: usize,
    hide_support_intro: bool,
    copy_request: Option<Arc<()>>,
    version_details: Option<String>,
    app_feedback: Option<String>,
    help_open: bool,
    shortcuts_open: bool,
    shortcut_filter: String,
    help_close_selected: bool,
    sound_draft: Option<(SoundParameter, String)>,
    sound_error: Option<String>,
    sound_typing: bool,
    sound_menu: Option<SoundParameter>,
    sound_modifiers: keyboard::Modifiers,
    project: Option<Project>,
    imports: ImportSession,
    import_dialog: bool,
    track_name_draft: Option<(usize, String)>,
    messages: Vec<String>,
    export: ExportSession,
    audition: AuditionSession,
    selecting_range: bool,
    calibrating: bool,
    calibration_timing: bool,
    calibration_selection: Option<(TimePosition, TimePosition)>,
    calibration_error: Option<String>,
    reference_speakers: Vec<SpeakerId>,
    selection_track: Option<usize>,
    reference_menu: Option<(usize, iced::Point)>,
    selected_example: Option<u64>,
    /// Which uncertain spot the next press of Next uncertain spot shows.
    uncertain_spot: usize,
    example_draft: Option<TimeRange>,
    setup_details: bool,
    analysis_details_open: bool,
    waveforms: Vec<WaveformCache>,
    timeline: TimelineViewport,
    playback_scroll: PlaybackScroll,
    meters_at_playhead: bool,
    waveform_display: timeline_canvas::WaveformDisplay,
    /// Changes with the waveform data; canvases compare every other input themselves.
    waveform_revision: u64,
    window_minimized: bool,
    window_visibility_generation: u64,
    preview_parameters: AutomixParameters,
    readiness: Readiness,
    /// Work installed during this update can change `readiness`.
    readiness_due: bool,
    analysis: AnalysisSession,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SoundParameter {
    Attenuation,
    Open,
    Close,
    Gap,
}

impl SoundParameter {
    fn control_id(self) -> &'static str {
        match self {
            Self::Attenuation => "sound-attenuation",
            Self::Open => "sound-open",
            Self::Close => "sound-close",
            Self::Gap => "sound-gap",
        }
    }

    fn value(self, p: AutomixParameters) -> f32 {
        match self {
            Self::Attenuation => p.attenuation_db,
            Self::Open => p.open_ms,
            Self::Close => p.close_ms,
            Self::Gap => p.minimum_gap_ms,
        }
    }
    fn set(self, p: &mut AutomixParameters, value: f32) {
        match self {
            Self::Attenuation => {
                p.attenuation_db = value;
                p.mute = false;
            }
            Self::Open => p.open_ms = value,
            Self::Close => p.close_ms = value,
            Self::Gap => p.minimum_gap_ms = value,
        }
    }
    fn parse(self, value: &str) -> Result<f32, &'static str> {
        value
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|v| {
                let mut parameters = AutomixParameters::default();
                self.set(&mut parameters, *v);
                crate::SoundSettings::from(parameters).validate().is_ok()
            })
            .ok_or(if self == Self::Attenuation {
                "Enter a finite value from −120 to 0 dB."
            } else {
                "Enter a finite value from 0 to 60000 ms."
            })
    }
}

impl Default for CleanSlateApp {
    fn default() -> Self {
        Self {
            dialog_open: false,
            preference_saves: Default::default(),
            preset_dialog: None,
            update_dialog: None,
            appearance: Appearance::Dark,
            shortcuts: Shortcuts::default(),
            shortcut_capture: None,
            shortcut_hint_generation: 0,
            unlock_playhead_when_zooming: false,
            preferences_path: None,
            appearance_error: None,
            settings_selected: 0,
            project: None,
            imports: ImportSession::default(),
            import_dialog: false,
            help_open: false,
            menu_open: false,
            menu_selected: 0,
            app_dialog: None,
            about_selected: 0,
            support_selected: 0,
            hide_support_intro: true,
            copy_request: None,
            version_details: None,
            app_feedback: None,
            shortcuts_open: false,
            shortcut_filter: String::new(),
            help_close_selected: false,
            track_name_draft: None,
            sound_draft: None,
            sound_error: None,
            sound_typing: false,
            sound_menu: None,
            sound_modifiers: keyboard::Modifiers::default(),
            messages: vec![],
            export: ExportSession::default(),
            audition: AuditionSession::default(),
            selecting_range: false,
            calibrating: false,
            calibration_timing: false,
            calibration_selection: None,
            calibration_error: None,
            reference_speakers: vec![],
            selection_track: None,
            reference_menu: None,
            selected_example: None,
            uncertain_spot: 0,
            example_draft: None,
            setup_details: false,
            analysis_details_open: false,
            waveforms: vec![],
            timeline: TimelineViewport::default(),
            playback_scroll: PlaybackScroll::Page,
            meters_at_playhead: true,
            waveform_display: timeline_canvas::WaveformDisplay::Both,
            waveform_revision: 0,
            window_minimized: false,
            window_visibility_generation: 0,
            preview_parameters: AutomixParameters::default(),
            readiness: Readiness::default(),
            readiness_due: false,
            analysis: AnalysisSession::default(),
        }
    }
}

type ImportDisplayRow = (Option<usize>, Option<(usize, usize)>);

/// What the user chose in a native dialog. A cancelled dialog has no answer.
#[derive(Debug, Clone)]
enum DialogAnswer {
    Import(Vec<PathBuf>),
    Open(PathBuf),
    /// Close afterwards, if set; the value asks for a restart.
    Save(PathBuf, Option<bool>),
    NewProject,
    Relink(usize, PathBuf),
    ExportDestination(PathBuf),
    Preset(Command),
    CleanupUpdate,
    Close {
        save: bool,
        restart: bool,
    },
}

/// What to do with the suggested starting example of a speaker, or of room tone.
#[derive(Clone, Copy, Debug)]
enum SuggestionAction {
    Play,
    Accept,
    Dismiss,
}

#[derive(Debug, Clone)]
enum Message {
    RequestClose(bool),
    UpdateAction(Command),
    UpdatePrereleases(bool),
    UpdateFinished(Result<UpdateOutcome, String>),
    UpdateHealth,
    UpdateHealthChecked(Result<(), String>),
    DialogClosed(Option<DialogAnswer>),
    InvokeAction(Command),
    CaptureShortcut(Command),
    ApplyShortcut,
    RestoreShortcut(Command),
    RestoreAllShortcuts,
    UnbindShortcut(Command),
    ShortcutHintInput,
    UnlockOnZoom(bool),
    Appearance(Appearance),
    Menu,
    Settings,
    About,
    OpenLink(AppLink),
    Support,
    HideSupportIntro(bool),
    LinkOpened(AppLink, Result<(), String>),
    CopyVersion,
    CopyProjectPath,
    VersionInfoReady(Arc<()>, String),
    VersionCopied(Arc<()>, bool),
    Help,
    KeyboardShortcuts,
    FilterShortcuts(String),
    CloseHelp,
    ImportChannel(usize, bool),
    ImportChannelName(usize, String),
    ConfirmChannels,
    CancelChannels,
    RemoveImport(u64),
    RetryImport(u64),
    CancelPendingImports,
    EditTrackName(usize),
    TrackName(String),
    SaveTrackName,
    CancelTrackName,
    Example(ExampleEvent),
    ShowExample(u64),
    PlayExample(u64),
    MarkExample(Option<SpeakerId>),
    Suggestion(Option<SpeakerId>, SuggestionAction),
    AutoUpdate(bool),
    TrackTimeline(usize, TimelineEvent),
    CompleteTrackSelection(usize, TimePosition, TimePosition, iced::Point),
    OpenReferenceMenu(usize, iced::Point),
    OpenTimelineMenu(usize, u64, iced::Point),
    DismissReferenceMenu,
    ContextReference(Vec<SpeakerId>, bool),
    SuppliedAlignment(bool),
    ImportStems,
    NewProject,
    OpenProject,
    FileDropped(PathBuf),
    Relink(usize),
    Validate,
    Cancel,
    Tick,
    PlaybackFrame,
    CheckWindowVisibility,
    WindowVisibilityChecked(u64, Option<bool>),
    LockPlayhead,
    CenterPlayhead,
    ToggleMeterPlacement,
    WaveformDisplay(timeline_canvas::WaveformDisplay),
    SoloTrack(usize),
    SetupDetails(bool),
    AnalysisDetails(bool),
    ToggleCatchUp,
    Attenuation(f32),
    EditSound(SoundParameter),
    SoundText(String),
    CommitSound,
    CancelSound,
    CheckSoundFocus,
    SoundFocused(bool),
    SoundTab(bool),
    SoundModifiers(keyboard::Modifiers),
    SoundMenu(SoundParameter),
    ResetSound(SoundParameter),
    Mute,
    OpenTime(f32),
    CloseTime(f32),
    MinimumGap(f32),
    DragSound(SoundParameter, f32),
    RefreshPreview,
    Original,
    Processed,
    Removed,
    Audition,
    Stop,
    Previous,
    MonitorGain(f32),
    KeyPressed(keyboard::Key, keyboard::Modifiers),
    CalibrationTiming(bool),
    ReferenceSpeaker(SpeakerId, bool),
    SaveReference(bool),
    RemoveReference(u64),
    UndoReferences,
    RedoReferences,
    AnalyzeReferences,
    CancelAnalysis,
    RebindSource(usize),
    SaveProject,
    PresetSelected(String),
    PresetName(String),
    Export,
    ExportLayout(crate::ExportLayout),
    ExportEncoding(crate::ExportEncoding),
    ExportDestination,
    CancelExportDialog,
    SubmitExport,
    Timeline(TimelineEvent),
}

// Individually audited exceptions; new actions belong in shortcuts::commands.
macro_rules! legacy_buttons {
    ($($variant:ident $(($($arg:ident: $ty:ty),*))? => $reason:literal),* $(,)?) => {
        #[derive(Clone)]
        enum LegacyButton { $($variant $(($($ty),*))?),* }
        impl crate::gui_controls::ButtonAction<Message> for LegacyButton {
            fn into_message(self) -> Message {
                match self { $(Self::$variant $(($($arg),*))? => {
                    let _reason = $reason;
                    Message::$variant $(($($arg),*))?
                }),* }
            }
        }
    };
}
legacy_buttons! {
    About => "About: Transient dialog, capture or menu navigation.",
    AnalysisDetails(a: bool) => "AnalysisDetails: Text/value editor or disclosure with local input ownership.",
    AnalyzeReferences => "AnalyzeReferences: Legacy command pending migration; existing availability and keyboard binding retained.",
    Appearance(a: Appearance) => "Appearance: Text/value editor or disclosure with local input ownership.",
    ApplyShortcut => "ApplyShortcut: Transient dialog, capture or menu navigation.",
    Audition => "Audition: Legacy command pending migration; existing availability and keyboard binding retained.",
    CalibrationTiming(a: bool) => "CalibrationTiming: Text/value editor or disclosure with local input ownership.",
    Cancel => "Cancel: Legacy command pending migration; existing availability and keyboard binding retained.",
    CancelAnalysis => "CancelAnalysis: Legacy command pending migration; existing availability and keyboard binding retained.",
    CancelChannels => "CancelChannels: Transient dialog, capture or menu navigation.",
    CancelExportDialog => "CancelExportDialog: Transient dialog, capture or menu navigation.",
    CancelPendingImports => "CancelPendingImports: Legacy command pending migration; existing availability and keyboard binding retained.",
    CancelTrackName => "CancelTrackName: Text/value editor or disclosure with local input ownership.",
    CaptureShortcut(a: Command) => "CaptureShortcut: Transient dialog, capture or menu navigation.",
    CloseHelp => "CloseHelp: Transient dialog, capture or menu navigation.",
    ConfirmChannels => "ConfirmChannels: Transient dialog, capture or menu navigation.",
    ContextReference(a: Vec<SpeakerId>, b: bool) => "ContextReference: Explicit item arguments; current source, range and selection validation retained.",
    CopyProjectPath => "CopyProjectPath: Legacy command pending migration; existing availability and keyboard binding retained.",
    CopyVersion => "CopyVersion: Transient dialog, capture or menu navigation.",
    DismissReferenceMenu => "DismissReferenceMenu: Transient dialog, capture or menu navigation.",
    EditSound(a: SoundParameter) => "EditSound: Text/value editor or disclosure with local input ownership.",
    EditTrackName(a: usize) => "EditTrackName: Text/value editor or disclosure with local input ownership.",
    Export => "Export: Legacy command pending migration; existing availability and keyboard binding retained.",
    ExportLayout(value: crate::ExportLayout) => "ExportLayout: Select the transient export layout.",
    ExportEncoding(value: crate::ExportEncoding) => "ExportEncoding: Select the transient export encoding.",
    ExportDestination => "ExportDestination: Transient dialog, capture or menu navigation.",
    ImportStems => "ImportStems: Legacy command pending migration; existing availability and keyboard binding retained.",
    KeyboardShortcuts => "KeyboardShortcuts: Transient dialog, capture or menu navigation.",
    Menu => "Menu: Transient dialog, capture or menu navigation.",
    Mute => "Mute: Text/value editor or disclosure with local input ownership.",
    NewProject => "NewProject: Legacy command pending migration; existing availability and keyboard binding retained.",
    OpenLink(a: AppLink) => "OpenLink: Transient dialog, capture or menu navigation.",
    OpenProject => "OpenProject: Legacy command pending migration; existing availability and keyboard binding retained.",
    Original => "Original: Legacy command pending migration; existing availability and keyboard binding retained.",
    PlayExample(a: u64) => "PlayExample: Explicit item arguments; current source, range and selection validation retained.",
    Previous => "Previous: Legacy command pending migration; existing availability and keyboard binding retained.",
    Processed => "Processed: Legacy command pending migration; existing availability and keyboard binding retained.",
    RebindSource(a: usize) => "RebindSource: Explicit item arguments; current source, range and selection validation retained.",
    RedoReferences => "RedoReferences: Legacy command pending migration; existing availability and keyboard binding retained.",
    Relink(a: usize) => "Relink: Explicit item arguments; current source, range and selection validation retained.",
    RemoveImport(a: u64) => "RemoveImport: Explicit item arguments; current source, range and selection validation retained.",
    RemoveReference(a: u64) => "RemoveReference: Explicit item arguments; current source, range and selection validation retained.",
    Removed => "Removed: Legacy command pending migration; existing availability and keyboard binding retained.",
    ResetSound(a: SoundParameter) => "ResetSound: Text/value editor or disclosure with local input ownership.",
    RestoreAllShortcuts => "RestoreAllShortcuts: Transient dialog, capture or menu navigation.",
    RestoreShortcut(a: Command) => "RestoreShortcut: Transient dialog, capture or menu navigation.",
    RetryImport(a: u64) => "RetryImport: Explicit item arguments; current source, range and selection validation retained.",
    SaveTrackName => "SaveTrackName: Text/value editor or disclosure with local input ownership.",
    Settings => "Settings: Transient dialog, capture or menu navigation.",
    SetupDetails(a: bool) => "SetupDetails: Text/value editor or disclosure with local input ownership.",
    MarkExample(a: Option<SpeakerId>) => "MarkExample: Explicit speaker or room tone; only shows how to mark it.",
    ShowExample(a: u64) => "ShowExample: Explicit item arguments; current source, range and selection validation retained.",
    Suggestion(a: Option<SpeakerId>, b: SuggestionAction) => "Suggestion: Explicit speaker or room tone; the open suggestion is resolved at activation and Accept saves through SaveReference.",
    SoloTrack(a: usize) => "SoloTrack: Explicit item arguments; current source, range and selection validation retained.",
    Stop => "Stop: Legacy command pending migration; existing availability and keyboard binding retained.",
    SubmitExport => "SubmitExport: Transient dialog, capture or menu navigation.",
    UnbindShortcut(a: Command) => "UnbindShortcut: Transient dialog, capture or menu navigation.",
    UndoReferences => "UndoReferences: Legacy command pending migration; existing availability and keyboard binding retained.",
    Validate => "Validate: Legacy command pending migration; existing availability and keyboard binding retained.",
    WaveformDisplay(a: timeline_canvas::WaveformDisplay) => "WaveformDisplay: Text/value editor or disclosure with local input ownership.",
}

/// Derived state that needs source files or digests, so `view` never computes it.
#[derive(Debug, Default, PartialEq)]
struct Readiness {
    /// Speakers without a current solo example.
    missing_speakers: Vec<SpeakerId>,
    room_tone: bool,
    /// The installed analysis still describes the project and its sources.
    analysis_matches: bool,
    /// The analysis and envelopes can be rendered once nothing is running.
    export: bool,
    original_playback: bool,
}

/// A paused example keeps its stream open, but its playhead does not move.
fn draws_playback(playing: bool, minimized: bool, reference_paused: Option<bool>) -> bool {
    playing && !minimized && reference_paused != Some(true)
}

fn missing_references(project: &Project) -> (Vec<SpeakerId>, bool) {
    let current: Vec<_> = project
        .reference_labels()
        .iter()
        .filter(|label| project.reference_label_is_current(label))
        .collect();
    let missing = project
        .sources
        .iter()
        .filter(|source| {
            !current
                .iter()
                .any(|label| label.active_speakers == [source.speaker_id])
        })
        .map(|source| source.speaker_id)
        .collect();
    let room = current.iter().any(|label| label.active_speakers.is_empty());
    (missing, room)
}

struct RegisteredButton(Command);
impl crate::gui_controls::ButtonAction<Message> for RegisteredButton {
    fn into_message(self) -> Message {
        Message::InvokeAction(self.0)
    }
}

fn legacy_menu_action(index: usize) -> LegacyButton {
    match index {
        0 => LegacyButton::Settings,
        1 => LegacyButton::KeyboardShortcuts,
        2 => LegacyButton::OpenLink(AppLink::Help),
        3 => LegacyButton::OpenLink(AppLink::GitHub),
        4 => LegacyButton::OpenLink(AppLink::ReportBug),
        5 => LegacyButton::About,
        _ => LegacyButton::CloseHelp,
    }
}

pub fn run() -> iced::Result {
    crate::performance::start_from_environment();
    let result = iced::application(
        || {
            #[cfg(debug_assertions)]
            let project = std::env::var_os("CLEANSLATE_DEV_PROJECT").map(PathBuf::from);
            #[cfg(not(debug_assertions))]
            let project = None;
            startup(project)
        },
        |app: &mut CleanSlateApp, message| {
            let _update = crate::performance::measure(crate::performance::Metric::AppUpdate);
            let _poll = matches!(message, Message::Tick)
                .then(|| crate::performance::measure(crate::performance::Metric::WorkerPoll));
            app.update(message)
        },
        CleanSlateApp::view,
    )
    .title(
        if cfg!(debug_assertions) && std::env::var_os("CLEANSLATE_DEV_PROJECT").is_some() {
            "CleanSlate - GUI development"
        } else {
            "CleanSlate"
        },
    )
    .theme(CleanSlateApp::theme)
    .default_font(iced::Font::with_name("Segoe UI"))
    .subscription(|app: &CleanSlateApp| {
        let observations = if crate::performance::is_active() {
            iced::event::listen_raw(|event, _, _| {
                crate::performance::observe_event(&event);
                None::<Message>
            })
        } else {
            Subscription::none()
        };
        Subscription::batch([app.subscription(), observations])
    })
    .window(window::Settings {
        exit_on_close_request: false,
        icon: Some(
            window::icon::from_rgba(include_bytes!("../assets/cleanslate.rgba").to_vec(), 64, 64)
                .expect("embedded CleanSlate icon is 64 by 64 RGBA"),
        ),
        maximized: true,
        min_size: Some(iced::Size::new(960.0, 900.0)),
        ..window::Settings::default()
    })
    .run();
    crate::performance::finish();
    result
}

fn startup(project: Option<PathBuf>) -> CleanSlateApp {
    let mut app = CleanSlateApp::default();
    if crate::updater::health_mode() {
        return app;
    }
    match appearance::preference_path() {
        Ok(path) => app.load_preferences(path),
        Err(error) => app.appearance_error = Some(error),
    }
    if let Some(path) = project {
        app.begin_source_loading(SourceRequest::Open(path));
    }
    app
}

fn keyboard_message(
    key: keyboard::Key,
    modifiers: keyboard::Modifiers,
    status: iced::event::Status,
) -> Option<Message> {
    (status == iced::event::Status::Ignored).then_some(Message::KeyPressed(key, modifiers))
}

fn application_keyboard_event(
    event: keyboard::Event,
    status: iced::event::Status,
) -> Option<Message> {
    match event {
        keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat: false,
            ..
        } => keyboard_message(key, modifiers, status),
        _ => None,
    }
}

fn application_input_event(
    event: iced::Event,
    status: iced::event::Status,
    sound_owns_keys: bool,
) -> Option<Message> {
    match event {
        iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Tab | keyboard::key::Named::Escape),
            ..
        }) if sound_owns_keys => None,
        iced::Event::Keyboard(event @ keyboard::Event::KeyPressed { .. }) => {
            application_keyboard_event(event, status)
        }
        iced::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
            Some(Message::SoundModifiers(modifiers))
        }
        _ => None,
    }
}

/// Whether to save before closing; `None` keeps the session open.
/// The plain Windows dialog shows and reports Yes and No instead of the custom labels.
fn save_before_close(choice: &rfd::MessageDialogResult) -> Option<bool> {
    match choice {
        rfd::MessageDialogResult::Yes => Some(true),
        rfd::MessageDialogResult::No => Some(false),
        rfd::MessageDialogResult::Custom(label) if label == "Save" => Some(true),
        rfd::MessageDialogResult::Custom(label) if label == "Discard" => Some(false),
        _ => None,
    }
}

fn recovery_failure(error: &dyn std::fmt::Display) -> String {
    format!(
        "Recent edits could not be saved to the local recovery file. Save the project by name to keep them: {error}"
    )
}

fn compact_workspace(width: f32) -> bool {
    width < 1100.0
}

fn selected_button(theme: &Theme, status: button::Status) -> button::Style {
    let c = colors(theme);
    let mut style = secondary_button(theme, status);
    if status != button::Status::Disabled {
        style.border.color = c.focus;
        style.border.width = 2.0;
        if status == button::Status::Active {
            style.background = Some(c.selection.into());
        }
    }
    style
}

fn quiet_button(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = secondary_button(theme, status);
    if status == button::Status::Active {
        style.background = None;
        style.border.width = 0.0;
    }
    style
}

fn flat_button(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let c = colors(theme);
    button::Style {
        background: match status {
            button::Status::Hovered => Some(c.hover.into()),
            button::Status::Pressed => Some(c.pressed.into()),
            button::Status::Active if selected => Some(c.selection.into()),
            _ => None,
        },
        text_color: if status == button::Status::Disabled {
            c.disabled
        } else {
            c.text
        },
        border: iced::Border {
            radius: 5.0.into(),
            ..iced::Border::default()
        },
        shadow: iced::Shadow::default(),
        ..button::Style::default()
    }
}

fn shortcut_matches(query: &str, name: &str, binding: &str, context: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let terms = format!("{name} {binding} {context}").to_lowercase();
    query.split_whitespace().all(|term| terms.contains(term))
}

fn segment(
    label: &'static str,
    selected: bool,
) -> crate::gui_controls::ControlButton<'static, Message> {
    button(text(label).center())
        .width(Fill)
        .padding([9, 8])
        .selected(selected)
        .style(if selected {
            selected_button
        } else {
            secondary_button
        })
}

fn inspector_icon<'a>(icon: ToolbarIcon) -> crate::gui_controls::ControlButton<'a, Message> {
    button(icon.view(None)).padding(6).style(quiet_button)
}

fn hinted<'a>(
    control: impl Into<Element<'a, Message>>,
    hint: impl Into<String>,
) -> Element<'a, Message> {
    iced::widget::tooltip(
        control,
        container(text(hint.into()).size(13))
            .padding(8)
            .max_width(280)
            .style(editor_panel),
        iced::widget::tooltip::Position::Bottom,
    )
    .delay(Duration::from_millis(400))
    .snap_within_viewport(true)
    .into()
}

fn toolbar_label(icon: ToolbarIcon, label: &str) -> Element<'_, Message> {
    row![icon.view(None), text(label).size(13)]
        .spacing(6)
        .align_y(iced::Center)
        .into()
}

impl CleanSlateApp {
    fn commit_sound(&mut self) {
        let Some((parameter, draft)) = &self.sound_draft else {
            return;
        };
        match parameter.parse(draft) {
            Ok(value) => {
                parameter.set(&mut self.preview_parameters, value);
                self.sound_draft = None;
                self.sound_error = None;
                self.sound_typing = false;
            }
            Err(error) => self.sound_error = Some(error.into()),
        }
    }

    fn sound_value(&self, parameter: SoundParameter, label: &'static str) -> Element<'_, Message> {
        let unit = if parameter == SoundParameter::Attenuation {
            "dB"
        } else {
            "ms"
        };
        let value = if parameter == SoundParameter::Attenuation && self.preview_parameters.mute {
            "Mute".into()
        } else {
            format!("{} {unit}", parameter.value(self.preview_parameters))
        };
        let control: Element<'_, Message> = if let Some((active, draft)) = &self.sound_draft
            && *active == parameter
        {
            row![
                text_input("Value", draft)
                    .id("sound-value")
                    .on_input(Message::SoundText)
                    .on_submit(Message::CommitSound)
                    .width(78),
                text(unit).size(14)
            ]
            .spacing(6)
            .into()
        } else {
            mouse_area(
                button(text(value).size(15))
                    .id(parameter.control_id())
                    .padding([6, 10])
                    .width(108)
                    .style(sound_button)
                    .on_press(LegacyButton::EditSound(parameter)),
            )
            .on_right_press(Message::SoundMenu(parameter))
            .into()
        };
        let mut content = if label.is_empty() {
            column![control]
        } else {
            column![
                row![text(label).size(14), Space::new().width(Fill), control]
                    .spacing(6)
                    .align_y(iced::Center)
            ]
        }
        .spacing(4);
        if self
            .sound_draft
            .as_ref()
            .is_some_and(|(active, _)| *active == parameter)
            && let Some(error) = &self.sound_error
        {
            content = content.push(text(error).size(12).color(self.appearance.colors().error));
        }
        if self.sound_menu == Some(parameter) {
            content = content.push(
                button("Reset to default")
                    .style(secondary_button)
                    .on_press(LegacyButton::ResetSound(parameter)),
            );
        }
        content.into()
    }

    fn sound_dial(&self, parameter: SoundParameter, size: f32) -> Element<'_, Message> {
        use crate::parameter_dial::{DialKind, ParameterDial};
        let (kind, on_change): (DialKind, fn(f32) -> Message) = match parameter {
            SoundParameter::Attenuation => (DialKind::Attenuation, Message::Attenuation),
            SoundParameter::Open => (DialKind::Open, Message::OpenTime),
            SoundParameter::Close => (DialKind::Close, Message::CloseTime),
            SoundParameter::Gap => (DialKind::Gap, Message::MinimumGap),
        };
        canvas(ParameterDial {
            kind,
            value: parameter.value(self.preview_parameters),
            muted: parameter == SoundParameter::Attenuation && self.preview_parameters.mute,
            enabled: self.workspace_input_active(),
            keyboard_enabled: self.sound_draft.is_none() && self.track_name_draft.is_none(),
            on_change,
            on_drag: match parameter {
                SoundParameter::Attenuation => {
                    |value| Message::DragSound(SoundParameter::Attenuation, value)
                }
                SoundParameter::Open => |value| Message::DragSound(SoundParameter::Open, value),
                SoundParameter::Close => |value| Message::DragSound(SoundParameter::Close, value),
                SoundParameter::Gap => |value| Message::DragSound(SoundParameter::Gap, value),
            },
            on_release: Message::RefreshPreview,
            on_reset: Message::ResetSound(parameter),
            on_edit: Message::EditSound(parameter),
        })
        .width(size)
        .height(size)
        .into()
    }

    fn timing_control(
        &self,
        parameter: SoundParameter,
        label: &'static str,
    ) -> Element<'_, Message> {
        row![
            self.sound_dial(parameter, 46.0),
            container(self.sound_value(parameter, label)).width(Fill),
        ]
        .spacing(12)
        .align_y(iced::Center)
        .into()
    }
    fn install_waveforms(&mut self, waveforms: Vec<WaveformCache>) {
        self.close_reference_menu();
        self.selected_example = None;
        self.example_draft = None;
        self.reference_menu = None;
        self.selection_track = None;
        self.calibrating = false;
        self.calibration_selection = None;
        self.calibration_error = None;
        self.reference_speakers.clear();
        self.analysis.reset(self.project.as_ref());
        self.audition.reset();
        if let Some(cache) = waveforms.first() {
            self.timeline.set_total_samples(cache.duration());
        }
        self.waveforms = waveforms;
        self.waveform_revision = self.waveform_revision.wrapping_add(1);
        if let Some(project) = &self.project {
            match crate::original_envelopes(project) {
                Ok(_) => self.audition.prepare(project),
                Err(error) => self.messages.push(format!("Playback unavailable: {error}")),
            }
        }
    }

    fn add_stems(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        if self.export.is_rendering() {
            self.messages =
                vec!["Wait for WAV preparation to finish before importing tracks.".into()];
        } else if self.imports.queue(paths, self.project.as_ref()) {
            self.import_dialog = true;
            self.messages.clear();
        } else {
            self.messages = vec!["No new supported audio tracks were selected".into()];
        }
    }

    fn apply_imports(&mut self, updates: Vec<ImportUpdate>) {
        self.readiness_due |= !updates.is_empty();
        for update in updates {
            match update {
                ImportUpdate::Error(error) => self.messages = vec![error],
                ImportUpdate::Notice(notice) => self.messages.push(notice),
                ImportUpdate::Redraw => {
                    self.waveform_revision = self.waveform_revision.wrapping_add(1);
                }
                ImportUpdate::Extent { duration, first } => {
                    if first {
                        self.timeline.set_total_samples(duration);
                    } else {
                        self.timeline.extend_total_samples(duration);
                    }
                }
                ImportUpdate::CloseDialog => self.import_dialog = false,
                ImportUpdate::SourcesAccepted(waveforms) => self.sources_accepted(waveforms),
                ImportUpdate::SessionLoaded { session, waveforms } => {
                    self.import_dialog = self.imports.has_pending_files();
                    self.preview_parameters = session.project.parameters();
                    self.project = Some(session.project);
                    self.audition.solo = 0;
                    self.messages = session.warnings;
                    self.install_waveforms(waveforms);
                    self.export.error = session.export_error;
                    self.export.outcome = None;
                }
                ImportUpdate::Settled => self.start_preview(),
            }
        }
    }

    fn sources_accepted(&mut self, waveforms: Vec<WaveformCache>) {
        let Some(project) = &self.project else { return };
        self.waveforms.extend(waveforms);
        self.analysis.sources_added();
        if self
            .audition
            .sources_added(project, self.analysis.source_generation())
        {
            self.messages.push(
                "New recording is ready. It joins the mix the next time playback starts.".into(),
            );
        }
        self.export.invalidate();
    }

    fn cancel_pending_imports(&mut self) {
        self.imports.cancel_queue();
        self.import_dialog = false;
    }

    fn begin_source_loading(&mut self, request: SourceRequest) {
        self.cancel_pending_imports();
        if self.imports.loading().is_some() || self.export.is_rendering() {
            return;
        }
        self.settle_sound_drag();
        // The loader may read this project's own recovery file.
        if let Some(project) = &self.project
            && let Err(error) = project.flush_recovery()
        {
            self.messages.push(recovery_failure(&error));
        }
        self.close_reference_menu();
        self.stop_audition();
        self.track_name_draft = None;
        self.sound_draft = None;
        self.sound_error = None;
        self.sound_typing = false;
        self.sound_menu = None;
        self.analysis.suspend();
        match self.imports.load(request, self.project.as_ref()) {
            Ok(()) => self.import_dialog = true,
            Err(error) => self.messages = vec![error],
        }
    }

    fn poll_sources(&mut self) {
        let updates = self
            .imports
            .poll(&mut self.project, self.preview_parameters);
        self.apply_imports(updates);
    }

    /// Show a native dialog without blocking the window thread.
    ///
    /// `ask` runs on the main thread, where macOS needs dialogs to start. Give the dialog the
    /// window as its parent, so the platform keeps input away from the window behind it.
    fn open_dialog<F>(
        &mut self,
        ask: impl FnOnce(&dyn window::Window) -> F + Send + 'static,
    ) -> Task<Message>
    where
        F: Future<Output = Option<DialogAnswer>> + Send + 'static,
    {
        if std::mem::replace(&mut self.dialog_open, true) {
            return Task::none();
        }
        let mut ask = Some(ask);
        window::latest()
            .then(move |id| match (id, ask.take()) {
                (Some(id), Some(ask)) => window::run(id, ask).then(Task::future),
                _ => Task::done(None),
            })
            .map(Message::DialogClosed)
    }

    fn dialog_closed(&mut self, answer: Option<DialogAnswer>) -> Task<Message> {
        self.dialog_open = false;
        match answer {
            None => {}
            Some(DialogAnswer::Import(paths)) => self.add_stems(paths),
            Some(DialogAnswer::Open(path)) => {
                self.begin_source_loading(SourceRequest::Open(path));
            }
            Some(DialogAnswer::Save(path, close)) => {
                if self.write_project(Some(&path))
                    && let Some(restart) = close
                {
                    return self.finish_close(restart);
                }
            }
            Some(DialogAnswer::NewProject) => self.reset_project(true),
            Some(DialogAnswer::Relink(index, path)) => {
                self.begin_source_loading(SourceRequest::Relink(index, path));
            }
            Some(DialogAnswer::ExportDestination(path)) => {
                if let Some(dialog) = &mut self.export.dialog {
                    dialog.destination = Some(path);
                }
            }
            Some(DialogAnswer::Preset(command)) => return self.change_preset(command, true),
            Some(DialogAnswer::CleanupUpdate) => return self.start_update(Command::CleanupUpdate),
            Some(DialogAnswer::Close { save, restart }) => {
                if self.refuse_busy_close() {
                    return Task::none();
                }
                if save {
                    return self.save_project(false, Some(restart));
                }
                return self.finish_close(restart);
            }
        }
        Task::none()
    }

    fn import_stems(&mut self) -> Task<Message> {
        self.open_dialog(|window| {
            let picked = rfd::AsyncFileDialog::new()
                .set_parent(window)
                .set_directory(dialog_start_directory())
                .add_filter("Audio / multichannel WAV", AUDIO_EXTENSIONS)
                .pick_files();
            async move {
                let files = picked.await?;
                Some(DialogAnswer::Import(
                    files.iter().map(|file| file.path().to_path_buf()).collect(),
                ))
            }
        })
    }

    fn theme(&self) -> Theme {
        self.appearance.theme()
    }

    fn export_current(&mut self) {
        if !self.can_prepare_export() {
            return;
        }
        let Some(project) = &self.project else {
            return;
        };
        self.export.dialog = Some(ExportDialog {
            settings: crate::ExportSettings {
                layout: crate::ExportLayout::SeparateMono,
                encoding: project.export_encoding(),
            },
            destination: None,
        });
    }

    /// Checks the source files; `view` uses `export_available` instead.
    fn can_prepare_export(&self) -> bool {
        self.export_unblocked()
            && self
                .project
                .as_ref()
                .is_some_and(|project| self.analysis.current_snapshot(project, false).is_ok())
    }

    fn export_available(&self) -> bool {
        self.export_unblocked() && !self.analysis.is_busy() && self.readiness.export
    }

    fn export_unblocked(&self) -> bool {
        self.imports.loading().is_none()
            && !self.export.is_busy()
            && self
                .project
                .as_ref()
                .is_some_and(|project| project.parameters() == self.preview_parameters)
    }

    /// Read everything `view` shows that needs source files or digests.
    fn refresh_readiness(&mut self) {
        if self
            .project
            .as_ref()
            .is_some_and(|project| project.parameters() != self.preview_parameters)
        {
            // Mid-drag; the message that ends the drag refreshes.
            return;
        }
        let Some(project) = &self.project else {
            self.readiness = Readiness::default();
            return;
        };
        let (missing_speakers, room_tone) = missing_references(project);
        self.readiness = Readiness {
            missing_speakers,
            room_tone,
            analysis_matches: self
                .analysis
                .result
                .as_ref()
                .is_some_and(|result| result.snapshot.matches(project)),
            export: self.analysis.can_render(project),
            original_playback: crate::original_envelopes(project).is_ok(),
        };
        // A source load may replace these sources; preparation resumes once it settles.
        if self.imports.loading().is_none() {
            self.analysis.prepare(project);
        }
        self.analysis.check_examples(project);
    }

    fn submit_export(&mut self) {
        if !self.can_prepare_export() {
            return;
        }
        let Some(dialog) = &self.export.dialog else {
            return;
        };
        let Some(destination) = dialog.destination.clone() else {
            return;
        };
        let settings = dialog.settings;
        let Some(project) = self.project.as_mut() else {
            return;
        };
        if let Err(error) = settings.validate_layout(project) {
            self.messages = vec![error.to_string()];
            return;
        }
        if let Err(error) = project.set_export_encoding(settings.encoding) {
            self.messages = vec![error.to_string()];
            return;
        }
        self.export.dialog = None;
        self.prepare_render(Some((destination, settings)));
    }

    fn prepare_render(&mut self, then: Option<Delivery>) {
        if self.export.is_rendering() {
            return;
        }
        let delivering = then.is_some();
        let started = match &self.project {
            None => Err("Final export requires current supervised analysis.".into()),
            Some(project) => self
                .analysis
                .current_snapshot(project, false)
                .and_then(|current| self.export.prepare_render(project, current, then)),
        };
        if delivering {
            // A new export replaces the previous outcome; a failed start is its outcome.
            self.export.outcome = started.clone().err().map(Err);
        }
        self.messages = vec![match started {
            Ok(()) => "Preparing processed WAV files at the original sample rates.".into(),
            Err(error) => error,
        }];
    }

    fn deliver(&mut self, delivery: Delivery) {
        let started = if !self.export_ready() {
            Err("Prepare WAV files with the current settings before saving.".into())
        } else if let Some(project) = &self.project {
            let source_order = self.export_source_order();
            self.export.export_to(project, delivery, source_order)
        } else {
            return;
        };
        self.messages = vec![match started {
            Ok(()) => "Checking and saving WAV files in the background.".into(),
            Err(error) => {
                self.export.outcome = Some(Err(error.clone()));
                error
            }
        }];
    }

    fn poll_export(&mut self) {
        let Some(update) = self.export.poll(self.project.as_mut()) else {
            return;
        };
        self.readiness_due = true;
        self.messages = vec![update.message];
        if let Some(delivery) = update.deliver {
            self.deliver(delivery);
        }
    }
    fn export_ready(&self) -> bool {
        self.imports.loading().is_none()
            && self.project.as_ref().is_some_and(|project| {
                self.analysis.is_current(project)
                    && project.parameters() == self.preview_parameters
                    && self.export.is_ready(project)
            })
    }

    fn can_start_new_project(&self) -> bool {
        self.imports.loading().is_none() && !self.export.is_busy()
    }

    fn reset_project(&mut self, confirmed: bool) {
        if !confirmed || !self.can_start_new_project() {
            return;
        }
        self.stop_audition();
        self.cancel_pending_imports();
        self.export.invalidate();
        *self = Self {
            appearance: self.appearance,
            shortcuts: self.shortcuts.clone(),
            unlock_playhead_when_zooming: self.unlock_playhead_when_zooming,
            preferences_path: self.preferences_path.clone(),
            appearance_error: self.appearance_error.clone(),
            preference_saves: std::mem::take(&mut self.preference_saves),
            waveform_revision: self.waveform_revision.wrapping_add(1),
            window_visibility_generation: self.window_visibility_generation.wrapping_add(1),
            messages: vec!["New project. Import tracks to begin.".into()],
            ..Self::default()
        };
    }

    /// Store the sound shown by the controls as one undoable edit.
    fn commit_parameters(&mut self) {
        let Some(project) = &mut self.project else {
            return;
        };
        let result = project.set_parameters(self.preview_parameters);
        self.preview_parameters = project.parameters();
        self.analysis.update_parameters(project);
        if let Err(error) = result {
            self.analysis.error = Some(error.to_string());
        }
    }

    /// Saving, loading or closing can interrupt a dial drag before its release arrives.
    fn settle_sound_drag(&mut self) {
        if self
            .project
            .as_ref()
            .is_some_and(|project| project.parameters() != self.preview_parameters)
        {
            self.export.invalidate();
            self.commit_parameters();
        }
    }

    /// Save, after asking for a path if there is none yet. `close` ends the session afterwards.
    fn save_project(&mut self, choose: bool, close: Option<bool>) -> Task<Message> {
        self.settle_sound_drag();
        let Some(project) = &self.project else {
            return Task::none();
        };
        let destination = project.save_destination();
        if !choose && destination.is_some() {
            return match (self.write_project(None), close) {
                (true, Some(restart)) => self.finish_close(restart),
                _ => Task::none(),
            };
        }
        let mut dialog = rfd::AsyncFileDialog::new()
            .add_filter("CleanSlate project", &["cleanslate"])
            .set_file_name("Episode.cleanslate");
        if let Some(parent) = destination.and_then(std::path::Path::parent) {
            dialog = dialog.set_directory(parent);
        }
        if let Some(name) = destination.and_then(std::path::Path::file_name) {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        self.open_dialog(move |window| {
            let picked = dialog.set_parent(window).save_file();
            async move {
                Some(DialogAnswer::Save(
                    picked.await?.path().to_path_buf(),
                    close,
                ))
            }
        })
    }

    /// Write the project to `path`, or to the file it already has. Returns whether it was saved.
    fn write_project(&mut self, path: Option<&std::path::Path>) -> bool {
        self.settle_sound_drag();
        let Some(project) = self.project.as_mut() else {
            return false;
        };
        let result = match path {
            Some(path) => project.save_as(path),
            None => project.save_named(),
        };
        match result {
            Ok(()) => {
                self.messages = project
                    .save_destination()
                    .map(|path| {
                        // Canonical Windows paths carry a `\\?\` prefix; show plain drive paths.
                        let path = path.to_string_lossy();
                        let shown = path
                            .strip_prefix(r"\\?\")
                            .filter(|p| p.as_bytes().get(1) == Some(&b':'))
                            .unwrap_or(&path);
                        format!("Project saved to {shown}")
                    })
                    .into_iter()
                    .collect();
                if let Some(warning) = project.save_warning() {
                    self.messages.push(warning.into());
                }
                true
            }
            Err(error) => {
                self.messages.push(format!(
                    "Project was not saved. Local recovery and work are retained: {error}"
                ));
                false
            }
        }
    }

    fn open_project(&mut self) -> Task<Message> {
        self.open_dialog(|window| {
            let picked = rfd::AsyncFileDialog::new()
                .set_parent(window)
                .set_directory(dialog_start_directory())
                .add_filter("CleanSlate project", &["cleanslate"])
                .pick_file();
            async move { Some(DialogAnswer::Open(picked.await?.path().to_path_buf())) }
        })
    }

    fn validate(&mut self) {
        if self.project.is_some() {
            self.begin_source_loading(SourceRequest::Validate);
        }
    }

    fn start_preview(&mut self) {
        if let Some(project) = &self.project {
            let update = self.analysis.refresh(project);
            self.apply_analysis(update);
        }
    }

    fn apply_analysis(&mut self, update: Option<AnalysisUpdate>) {
        let Some(update) = update else { return };
        self.readiness_due = true;
        if update == AnalysisUpdate::Installed {
            self.messages.clear();
            self.uncertain_spot = 0;
        }
        self.envelopes_changed();
    }

    /// Guidance from the installed analysis; hidden once the examples or sources change.
    fn calibration_health(&self) -> Option<&crate::CalibrationHealth> {
        self.analysis
            .result
            .as_ref()
            .filter(|_| !self.analysis.stale)
            .map(|result| &result.ownership.health)
    }

    fn envelopes_changed(&mut self) {
        if let Some(envelopes) = self.analysis.envelopes() {
            self.audition.replace_envelopes(envelopes);
        }
    }

    fn play(&mut self, selection_only: bool) {
        let Some(project) = &self.project else { return };
        if let Err(error) = self.audition.start(
            project,
            self.analysis.preview.as_ref(),
            self.timeline.playhead(),
            self.timeline.selection().filter(|_| selection_only),
        ) {
            self.messages = vec![error.to_string()];
        } else if !selection_only && self.playback_scroll == PlaybackScroll::Page {
            self.timeline.cancel_catch_up();
            self.timeline.follow_playhead(self.playback_scroll);
        }
    }

    fn begin_reference_audition(&mut self) {
        let Some((start, end)) = self.calibration_selection else {
            return;
        };
        let Ok(range) = TimeRange::new(start, end) else {
            return;
        };
        if end > self.timeline.total_samples() {
            return;
        }
        self.audition
            .begin_reference(range, self.analysis.source_generation());
        self.play(true);
    }

    fn close_reference_menu(&mut self) {
        self.reference_menu = None;
        if self.audition.has_reference() {
            self.stop_audition();
            self.audition.end_reference();
        }
    }

    fn toggle_reference_audition(&mut self) {
        if self.audition.toggle_pause() {
            return;
        }
        if self.audition.is_waiting() {
            self.stop_audition();
        } else if self.audition.resume_reference() {
            self.play(true);
        }
    }

    fn handle_edit_key(
        &mut self,
        key: &keyboard::Key,
        modifiers: keyboard::Modifiers,
    ) -> Option<Task<Message>> {
        use keyboard::{Key, key::Named};
        if self.sound_menu.is_some() {
            if *key == Key::Named(Named::Escape) {
                self.sound_menu = None;
            }
            return Some(Task::none());
        }
        let popup = self.reference_menu.is_some();
        if *key == Key::Named(Named::Escape) {
            if popup {
                self.close_reference_menu();
                return Some(Task::none());
            }
            return None;
        }
        if popup && *key == Key::Named(Named::Enter) && modifiers.is_empty() {
            return Some(self.dispatch_shortcut(Command::SaveExample));
        }
        let context = if popup {
            Context::Popup
        } else {
            Context::Labels
        };
        if let Some(command) = self.shortcuts.resolve(key, modifiers, context) {
            return Some(self.dispatch_shortcut(command));
        }
        popup.then(Task::none)
    }

    fn dispatch_shortcut(&mut self, command: Command) -> Task<Message> {
        use Command::*;
        if !self.action_available(command) {
            return Task::none();
        }
        let message = match command {
            SaveExample => Some(Message::ContextReference(
                self.reference_speakers.clone(),
                false,
            )),
            ClearSpeakers => {
                self.reference_speakers.clear();
                None
            }
            Loop => {
                self.toggle_reference_audition();
                None
            }
            Speaker1 | Speaker2 | Speaker3 | Speaker4 | Speaker5 | Speaker6 | Speaker7
            | Speaker8 => {
                let index = (0..8).find(|&index| Command::speaker(index) == Some(command));
                self.project
                    .as_ref()
                    .zip(index)
                    .and_then(|(project, index)| project.sources.get(index))
                    .map(|source| {
                        Message::ReferenceSpeaker(
                            source.speaker_id,
                            !self.reference_speakers.contains(&source.speaker_id),
                        )
                    })
            }
            Play => Some(
                if self.audition.is_playing() || self.audition.is_waiting() {
                    Message::Stop
                } else {
                    Message::Audition
                },
            ),
            Start => {
                self.seek_to_selection_start();
                None
            }
            Original => Some(Message::Original),
            Processed => Some(Message::Processed),
            Removed => Some(Message::Removed),
            Center => Some(Message::CenterPlayhead),
            Lock => Some(Message::LockPlayhead),
            CatchUp => Some(Message::ToggleCatchUp),
            Meters => Some(Message::ToggleMeterPlacement),
            Help => Some(Message::Help),
            Support => Some(Message::Support),
            Purchase => Some(Message::OpenLink(AppLink::Purchase)),
            Sponsor => Some(Message::OpenLink(AppLink::Sponsor)),
            Roadmap => Some(Message::OpenLink(AppLink::Roadmap)),
            CheckUpdates | DownloadUpdate | RestartUpdate | CancelUpdate | CloseUpdate
            | CleanupUpdate | ManualUpdate | ResumeUpdateRecovery => {
                Some(Message::UpdateAction(command))
            }
            Menu => Some(Message::Menu),
            Reference => Some(Message::KeyboardShortcuts),
            SaveProject => Some(Message::SaveProject),
            SaveProjectAs => {
                return self.save_project(true, None);
            }
            SoundPresets | ApplyPreset | SavePreset | UpdatePreset | RenamePreset
            | DeletePreset | ClosePresets => {
                return self.preset_action(command);
            }
            UndoSound | RedoSound => {
                if let Some(project) = &mut self.project {
                    let result = if command == UndoSound {
                        project.undo_sound()
                    } else {
                        project.redo_sound()
                    };
                    match result {
                        Ok(()) => {
                            self.preview_parameters = project.parameters();
                            self.export.invalidate();
                            self.analysis.update_parameters(project);
                        }
                        Err(error) => self.messages.push(error.to_string()),
                    }
                }
                None
            }
            UndoLabels => Some(Message::UndoReferences),
            RedoLabels => Some(Message::RedoReferences),
            FitRecording | FitSelection => {
                if self.project.is_some() {
                    if command == FitRecording {
                        self.timeline.fit_full();
                        self.user_zoomed();
                    } else if let Some((start, end)) = self.timeline.selection()
                        && start < end
                    {
                        self.timeline.fit_range(start, end);
                        self.user_zoomed();
                    }
                }
                None
            }
            UncertainSpot => {
                let spot = self.calibration_health().and_then(|health| {
                    let spots = &health.uncertain_spots;
                    spots.get(self.uncertain_spot % spots.len().max(1)).copied()
                });
                if let Some(spot) = spot {
                    self.uncertain_spot = self.uncertain_spot.wrapping_add(1);
                    self.timeline.show_range(spot.start, spot.end);
                    // Following the playhead would scroll straight back; audition keeps playing.
                    let playing = self.audition.is_playing() || self.audition.is_waiting();
                    if playing || self.playback_scroll == PlaybackScroll::Locked {
                        self.playback_scroll = PlaybackScroll::Off;
                    }
                    if !playing {
                        self.timeline.seek(spot.start);
                    }
                }
                None
            }
        };
        if let Some(message) = message {
            self.apply(message)
        } else {
            Task::none()
        }
    }

    fn poll_analysis(&mut self) {
        self.analysis.hold_auto(
            self.example_draft.is_some()
                || self.imports.loading().is_some()
                || self.export.is_busy(),
        );
        let update = self.analysis.poll(self.project.as_mut());
        self.apply_analysis(update);
    }
    fn poll_audition(&mut self) {
        let selection = self.timeline.selection();
        if self.audition.has_reference()
            && (self.reference_menu.is_none()
                || self.calibration_selection != selection
                || !self
                    .audition
                    .reference_is_current(self.analysis.source_generation(), selection))
        {
            self.close_reference_menu();
        }
        if let Some(error) = self
            .audition
            .poll(self.project.as_ref(), self.analysis.preview.as_ref())
        {
            self.messages = vec![error];
        }
        self.update_playback_position();
    }

    fn update_playback_position(&mut self) {
        let (position, finished) = match self.audition.progress() {
            None => return,
            Some(Playback::Failed) => {
                self.timeline.cancel_catch_up();
                self.messages =
                    vec!["Audio output stopped. Check the device and press Play to retry.".into()];
                return;
            }
            // Audio and completion checks continue while optional playhead/meter drawing sleeps.
            Some(Playback::Playing(_)) if self.window_minimized => return,
            Some(Playback::Playing(position)) => (position, false),
            Some(Playback::Finished(position)) => (position, true),
        };
        self.timeline.advance_playhead(position);
        self.timeline.follow_playhead(self.playback_scroll);
        if finished {
            self.timeline.cancel_catch_up();
        }
    }

    fn stop_audition(&mut self) {
        self.timeline.cancel_catch_up();
        self.window_visibility_generation = self.window_visibility_generation.wrapping_add(1);
        self.window_minimized = false;
        if self.timeline.is_middle_panning() {
            self.update_playback_position();
        }
        self.audition.stop();
    }

    fn seek_to_selection_start(&mut self) {
        let start = self
            .timeline
            .selection()
            .map_or(0, |range| range.0.min(range.1));
        self.timeline.seek(start);
        self.timeline.follow_playhead(self.playback_scroll);
        self.audition.seek(start);
    }

    fn mark_reference_edit(&mut self) {
        self.analysis.mark_stale();
        self.calibration_error = None;
    }
    /// The open suggestion for `speaker`, or for room tone, while that example is still needed.
    fn suggestion(&self, speaker: Option<SpeakerId>) -> Option<TimeRange> {
        let project = self.project.as_ref()?;
        let suggestions = &self.analysis.suggestions;
        let range = match speaker {
            Some(speaker) => {
                let track = project
                    .sources
                    .iter()
                    .position(|source| source.speaker_id == speaker)?;
                *suggestions.solos.get(track)?
            }
            None => suggestions.room_tone,
        }?;
        let status = crate::example_status::example_status(project, speaker, None);
        (status.state == ExampleState::Needed).then_some(range)
    }
    fn select_example(&mut self, id: u64) {
        self.close_reference_menu();
        self.example_draft = None;
        let Some(project) = &self.project else {
            return;
        };
        let Some(label) = project
            .reference_labels()
            .iter()
            .find(|label| label.id == id)
        else {
            self.selected_example = None;
            self.timeline.set_selection(None);
            return;
        };
        let range = label.range;
        self.reference_speakers = label.active_speakers.clone();
        self.selection_track = Some(0);
        self.selected_example = Some(id);
        self.capture_calibration_range(range.start, range.end);
        self.timeline.set_selection(Some((range.start, range.end)));
    }
    fn reference_conflicts(&self) -> Vec<u64> {
        let Ok((start, end)) = self.calibration_range() else {
            return vec![];
        };
        let mut active = self.reference_speakers.clone();
        active.sort_unstable();
        self.project.as_ref().map_or_else(Vec::new, |project| {
            project
                .reference_labels()
                .iter()
                .filter(|label| {
                    let mut previous = label.active_speakers.clone();
                    previous.sort_unstable();
                    Some(label.id) != self.selected_example
                        && label.range.start < end
                        && start < label.range.end
                        && active != previous
                })
                .map(|label| label.id)
                .collect()
        })
    }
    fn save_reference(&mut self, replace_conflicts: bool) {
        let result = (|| {
            let (start, end) = self.calibration_range()?;
            let replacing = if replace_conflicts {
                self.reference_conflicts()
            } else {
                vec![]
            };
            let project = self
                .project
                .as_mut()
                .ok_or("Import sources before labeling.")?;
            if let Some(id) = self.selected_example {
                let mut labels = project.reference_labels().to_vec();
                labels.retain(|label| !replacing.contains(&label.id));
                let label = labels
                    .iter_mut()
                    .find(|label| label.id == id)
                    .ok_or("Example no longer exists.")?;
                label.range = TimeRange { start, end };
                label.active_speakers = self.reference_speakers.clone();
                label.active_speakers.sort_unstable();
                project
                    .replace_reference_labels(labels)
                    .map(|()| id)
                    .map_err(|error| error.to_string())
            } else {
                project
                    .add_reference_label(
                        TimeRange { start, end },
                        self.reference_speakers.clone(),
                        &replacing,
                    )
                    .map_err(|error| error.to_string())
            }
        })();
        match result {
            Ok(_) => self.mark_reference_edit(),
            Err(error) => self.calibration_error = Some(error),
        }
    }

    fn capture_calibration_range(&mut self, start: TimePosition, end: TimePosition) {
        self.calibration_selection = Some((start.min(end), start.max(end)));
        self.calibration_error = None;
    }

    fn calibration_range(&self) -> Result<(TimePosition, TimePosition), String> {
        let (start, end) = self
            .calibration_selection
            .ok_or("Drag across a waveform to select an example.")?;
        if end <= start {
            return Err("No usable range: the end must be after the start. Drag across the waveform rather than clicking once.".into());
        }
        if end - start < TICKS_PER_SECOND / 4 {
            return Err(
                "Select at least 0.25 seconds. A few seconds is easier to judge by listening."
                    .into(),
            );
        }
        if end > self.timeline.total_samples() {
            return Err("Selected range extends past the end of the recording. Choose times within the waveform.".into());
        }
        Ok((start, end))
    }
}

impl CleanSlateApp {
    fn app_support_open(&self) -> bool {
        self.preset_dialog.is_some()
            || self.help_open
            || self.shortcuts_open
            || self.menu_open
            || self.app_dialog.is_some()
    }

    fn workspace_input_active(&self) -> bool {
        !self.app_support_open()
            && !self.import_dialog
            && self.export.dialog.is_none()
            && self.reference_menu.is_none()
    }

    fn sound_input_owns_keyboard(&self) -> bool {
        self.sound_draft.is_some() && self.workspace_input_active()
    }

    fn editing_track(&self) -> Option<usize> {
        if self.selected_example.is_some() {
            None
        } else {
            self.selection_track
        }
    }

    fn command_name(&self, command: Command) -> &'static str {
        match command {
            Command::Lock if self.playback_scroll == PlaybackScroll::Locked => "Unlock playhead",
            Command::Lock => "Lock playhead",
            Command::SaveExample if self.selected_example.is_some() => "Save changes",
            _ => command.definition().name,
        }
    }

    fn persist_shortcuts(&mut self) {
        let shortcuts = self.shortcuts.clone();
        let unlock = self.unlock_playhead_when_zooming;
        self.appearance_error = None;
        self.save_preference(
            "Preferences changed, but could not be saved.",
            move |path| appearance::save_shortcuts(path, &shortcuts, unlock),
        );
    }

    /// Save in the background. `failure` introduces the error, if there is one.
    fn save_preference(
        &mut self,
        failure: &'static str,
        save: impl FnOnce(&std::path::Path) -> Result<(), String> + Send + 'static,
    ) {
        let error = match self.preferences_path.clone() {
            Some(path) => self
                .preference_saves
                .push(move || save(&path).map_err(|error| format!("{failure} {error}"))),
            None => Some(format!("{failure} No valid user configuration directory.")),
        };
        self.appearance_error = error.or(self.appearance_error.take());
    }

    /// Install finished preference and preset saves. With `wait`, return when all are written.
    fn load_preferences(&mut self, path: PathBuf) {
        (self.appearance, self.appearance_error) = appearance::load(&path);
        let (shortcuts, unlock, error) = appearance::load_shortcuts(&path);
        self.shortcuts = shortcuts;
        self.unlock_playhead_when_zooming = unlock;
        self.appearance_error = self.appearance_error.take().or(error);
        let (hidden, error) = appearance::load_support_intro(&path);
        self.appearance_error = self.appearance_error.take().or(error);
        self.hide_support_intro = hidden.unwrap_or(true);
        if hidden != Some(true) {
            self.app_dialog = Some(AppDialog::Support);
        }
        self.preferences_path = Some(path);
    }

    fn collect_saves(&mut self, wait: bool) {
        if let Some(error) = self.preference_saves.collect(wait) {
            self.appearance_error = Some(error);
        }
        if let Some(dialog) = &mut self.preset_dialog {
            dialog.collect_save(wait);
        }
    }

    fn user_zoomed(&mut self) {
        if self.unlock_playhead_when_zooming && self.playback_scroll == PlaybackScroll::Locked {
            let _ = self.apply(Message::LockPlayhead);
        }
        if self.playback_scroll == PlaybackScroll::Locked {
            self.timeline.follow_playhead(self.playback_scroll);
        }
    }

    fn action_hint(&self, command: Command) -> String {
        let binding = self.shortcuts.hint(command);
        if binding == "Unbound" {
            format!("{} · Unbound", self.command_name(command))
        } else {
            format!("{} · {}", self.command_name(command), binding)
        }
    }

    fn action_available(&self, command: Command) -> bool {
        use Command::*;
        match command {
            ApplyPreset | SavePreset | UpdatePreset | RenamePreset | DeletePreset
            | ClosePresets => return self.preset_available(command),
            SaveProject | SaveProjectAs => {
                return self.project.is_some()
                    && !self.app_support_open()
                    && !self.import_dialog
                    && self.export.dialog.is_none()
                    && self.imports.loading().is_none()
                    && !self.export.is_rendering()
                    && self.sound_draft.is_none()
                    && self.track_name_draft.is_none();
            }
            SoundPresets | UndoSound | RedoSound => {
                return self.project.is_some()
                    && self.workspace_input_active()
                    && self.imports.loading().is_none()
                    && !self.export.is_rendering()
                    && self.sound_draft.is_none()
                    && self.track_name_draft.is_none()
                    && match command {
                        UndoSound => self.project.as_ref().is_some_and(Project::can_undo_sound),
                        RedoSound => self.project.as_ref().is_some_and(Project::can_redo_sound),
                        _ => true,
                    };
            }
            CheckUpdates => {
                return self
                    .update_dialog
                    .as_ref()
                    .is_none_or(|d| !d.busy && d.prepared.is_none());
            }
            DownloadUpdate => {
                return self.update_dialog.as_ref().is_some_and(|d| {
                    !d.busy && d.offer.is_some() && d.prepared.is_none() && d.eligibility.is_ok()
                });
            }
            RestartUpdate | ResumeUpdateRecovery => {
                return self
                    .update_dialog
                    .as_ref()
                    .is_some_and(|d| !d.busy && d.prepared.is_some());
            }
            CleanupUpdate => {
                return self
                    .update_dialog
                    .as_ref()
                    .is_some_and(|d| !d.busy && d.previous.is_some());
            }
            CancelUpdate => return self.update_dialog.as_ref().is_some_and(|d| d.busy),
            CloseUpdate => return self.update_dialog.as_ref().is_some_and(|d| !d.busy),
            UncertainSpot
                if self
                    .calibration_health()
                    .is_none_or(|health| health.uncertain_spots.is_empty()) =>
            {
                return false;
            }
            _ => {}
        }
        if matches!(
            command,
            Command::Center
                | Command::Lock
                | Command::CatchUp
                | Command::Meters
                | Command::UncertainSpot
        ) {
            self.workspace_input_active()
                && self.sound_draft.is_none()
                && self.track_name_draft.is_none()
                && self.shortcut_capture.is_none()
                && self.sound_menu.is_none()
        } else {
            true
        }
    }

    fn action_control<'a>(
        &'a self,
        command: Command,
        control: crate::gui_controls::ControlButton<'a, Message>,
    ) -> Element<'a, Message> {
        self.shortcut_control(
            command,
            control.on_press_maybe(
                self.action_available(command)
                    .then_some(RegisteredButton(command)),
            ),
        )
    }

    fn shortcut_control<'a>(
        &'a self,
        command: Command,
        control: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let label = self.action_hint(command);
        let hint = iced::widget::tooltip(
            control,
            container(text(label).size(13))
                .padding(8)
                .style(editor_panel),
            iced::widget::tooltip::Position::Bottom,
        )
        .delay(Duration::from_millis(600))
        .snap_within_viewport(true);
        crate::gui_controls::shortcut_hint(hint, self.shortcut_hint_generation)
    }

    fn settings_action(&self) -> Message {
        match self.settings_selected {
            0 => Message::Appearance(Appearance::Dark),
            1 => Message::Appearance(Appearance::Light),
            2 => Message::UnlockOnZoom(!self.unlock_playhead_when_zooming),
            3 => Message::RestoreAllShortcuts,
            index => {
                let offset = index - 4;
                match DEFINITIONS.get(offset / 3) {
                    Some(definition) => match offset % 3 {
                        0 => Message::CaptureShortcut(definition.command),
                        1 => Message::RestoreShortcut(definition.command),
                        _ => Message::UnbindShortcut(definition.command),
                    },
                    None => Message::CloseHelp,
                }
            }
        }
    }

    fn close_workers_busy(&self) -> bool {
        crate::worker_lifetime::active()
            || self.export.is_busy()
            || self.analysis.is_busy()
            || self.imports.is_busy()
            || self.audition.is_preparing()
            || self.update_dialog.as_ref().is_some_and(|d| d.busy)
    }
    fn update_status(&mut self, status: String) {
        self.app_feedback = Some(status.clone());
        if let Some(dialog) = &self.update_dialog {
            *status_line(&dialog.status) = status.clone();
        }
        self.messages.push(status);
    }
    fn refuse_busy_close(&mut self) -> bool {
        self.collect_saves(true);
        // Nobody waits for background preparation; Analyze can redo it after reopening.
        self.analysis.stop_preparation();
        let busy = self.close_workers_busy();
        if busy {
            self.update_status("The application is still working. Wait for analysis, export, import and update work to finish, or use their Cancel controls and wait for completion before closing/restarting.".into());
        }
        busy
    }
    fn request_safe_close(&mut self, restart: bool) -> Task<Message> {
        if self.refuse_busy_close() {
            return Task::none();
        }
        if self.dialog_open
            || self.preset_dialog.is_some()
            || self.sound_draft.is_some()
            || self.track_name_draft.is_some()
            || self.example_draft.is_some()
            || self.calibrating
            || self.selecting_range
            || self.import_dialog
            || self.export.dialog.is_some()
        {
            self.update_status("Finish or cancel the current edit/dialog before closing or restarting. Your session remains open.".into());
            return Task::none();
        }
        self.settle_sound_drag();
        if let Some(project) = &self.project
            && let Err(error) = project.flush_recovery()
        {
            self.update_status(recovery_failure(&error));
        }
        if self.project.is_some() {
            return self.open_dialog(move |window| {
                let choice = rfd::AsyncMessageDialog::new().set_parent(window).set_title("Close CleanSlate")
                    .set_description("Save the editable project before closing? Work you already saved is kept either way. Cancel keeps this session open.")
                    .set_buttons(rfd::MessageButtons::YesNoCancelCustom("Save".into(), "Discard".into(), "Cancel".into())).show();
                async move {
                    save_before_close(&choice.await).map(|save| DialogAnswer::Close { save, restart })
                }
            });
        }
        self.finish_close(restart)
    }
    fn finish_close(&mut self, restart: bool) -> Task<Message> {
        if restart {
            let Some(prepared) = self
                .update_dialog
                .as_ref()
                .and_then(|d| d.prepared.as_ref())
            else {
                return Task::none();
            };
            let recover = self
                .update_dialog
                .as_ref()
                .is_some_and(|d| d.recovery_requested);
            let result = if recover {
                crate::updater::launch_recovery(prepared)
            } else {
                crate::updater::launch(prepared)
            };
            if let Err(error) = result {
                self.update_status(error);
                return Task::none();
            }
        }
        self.stop_audition();
        iced::exit()
    }
    fn update_action(&mut self, command: Command) -> Task<Message> {
        use Command::*;
        if command == CloseUpdate {
            if let Some(dialog) = &self.update_dialog
                && dialog.busy
            {
                self.update_status(
                    "Cancel the update and wait for completion before closing this dialog.".into(),
                );
                return Task::none();
            }
            self.update_dialog = None;
            return Task::none();
        }
        if command == ManualUpdate {
            return self.apply(Message::OpenLink(AppLink::Releases));
        }
        if command == RestartUpdate {
            if let Some(dialog) = &mut self.update_dialog {
                dialog.recovery_requested = false;
            }
            return self.request_safe_close(true);
        }
        if command == CancelUpdate {
            if let Some(dialog) = &self.update_dialog {
                dialog.cancel.store(true, Ordering::Relaxed);
            }
            return Task::none();
        }
        if command == ResumeUpdateRecovery {
            if let Some(dialog) = &mut self.update_dialog {
                dialog.recovery_requested = true;
            }
            return self.request_safe_close(true);
        }
        self.menu_open = false;
        self.app_dialog = None;
        self.help_open = false;
        self.shortcuts_open = false;
        let dialog = self.update_dialog.get_or_insert_with(UpdateDialog::default);
        if dialog.busy {
            return Task::none();
        }
        if command == CheckUpdates
            && dialog.prepared.is_none()
            && let Ok(Some(prepared)) = crate::updater::pending()
        {
            *status_line(&dialog.status)="A verified update is already staged. Restart to install it, or resume recovery to retain the current version.".into();
            dialog.prepared = Some(prepared);
            return Task::none();
        }
        if command == CheckUpdates {
            dialog.previous = crate::updater::previous().ok().flatten();
        }
        if command == CleanupUpdate && dialog.previous.is_some() {
            return self.open_dialog(|window| {
                let choice = rfd::AsyncMessageDialog::new().set_parent(window).set_title("Remove previous version?")
                    .set_description("The current package passed startup health checks. Remove the retained previous version and staged download? This ends rollback to that version. Projects, recordings, preferences and caches are retained.")
                    .set_buttons(rfd::MessageButtons::YesNo).show();
                async move {
                    (choice.await == rfd::MessageDialogResult::Yes).then_some(DialogAnswer::CleanupUpdate)
                }
            });
        }
        self.start_update(command)
    }
    fn start_update(&mut self, command: Command) -> Task<Message> {
        use Command::*;
        let Some(dialog) = self.update_dialog.as_mut().filter(|dialog| !dialog.busy) else {
            return Task::none();
        };
        let offer = dialog.offer.clone();
        let previous = dialog.previous.clone();
        if command == CleanupUpdate && previous.is_none() {
            return Task::none();
        }
        if command == DownloadUpdate && offer.is_none() {
            return Task::none();
        }
        dialog.busy = true;
        dialog.cancel = Arc::new(AtomicBool::new(false));
        let cancel = dialog.cancel.clone();
        let status = dialog.status.clone();
        let prereleases = dialog.prereleases;
        let (sender, receiver) = iced::futures::channel::oneshot::channel();
        if let Err(error) = crate::worker_lifetime::spawn("cleanslate-updater", move || {
            let result = if command == CleanupUpdate {
                crate::updater::cleanup(&previous.unwrap())
                    .map(|()| UpdateOutcome::Cleaned(crate::updater::eligible()))
            } else if command == DownloadUpdate {
                crate::updater::download(&offer.unwrap(), &cancel, &mut |message| {
                    *status_line(&status) = message;
                })
                .map(UpdateOutcome::Downloaded)
            } else {
                *status_line(&status) = "Checking GitHub releases…".into();
                let eligibility = crate::updater::eligible();
                crate::updater::check(env!("CARGO_PKG_VERSION"), prereleases, &cancel)
                    .map(|offer| UpdateOutcome::Checked(offer, eligibility))
            };
            let _ = sender.send(result);
        }) {
            return self.apply(Message::UpdateFinished(Err(format!(
                "Could not start update work; the installed application was retained: {error}"
            ))));
        }
        Task::perform(
            async move {
                receiver.await.unwrap_or_else(|_| {
                    Err("Update worker stopped. The installed application was retained.".into())
                })
            },
            Message::UpdateFinished,
        )
    }
    fn update(&mut self, message: Message) -> Task<Message> {
        self.readiness_due |= self.may_change_readiness(&message);
        let task = self.apply(message);
        if std::mem::take(&mut self.readiness_due) {
            self.refresh_readiness();
        }
        task
    }

    /// Frequent messages that cannot change the project, its analysis or its sources.
    /// Finished background work sets `readiness_due` where it is installed.
    fn may_change_readiness(&self, message: &Message) -> bool {
        match message {
            Message::CheckWindowVisibility => !self.audition.is_playing(),
            Message::PlaybackFrame
            | Message::Tick
            | Message::ShortcutHintInput
            | Message::WindowVisibilityChecked(..)
            | Message::MonitorGain(_)
            | Message::SoloTrack(_)
            | Message::SoundText(_)
            | Message::SoundModifiers(_)
            | Message::TrackName(_)
            | Message::DragSound(..)
            | Message::Timeline(_)
            | Message::TrackTimeline(..)
            | Message::Example(ExampleEvent::Resize(_, _, false)) => false,
            _ => true,
        }
    }

    fn apply(&mut self, message: Message) -> Task<Message> {
        if matches!(message, Message::RequestClose(_)) {
            return self.request_safe_close(matches!(message, Message::RequestClose(true)));
        }
        if let Message::UpdateAction(command) = message {
            return self.update_action(command);
        }
        if let Message::UpdatePrereleases(value) = message {
            if let Some(dialog) = &mut self.update_dialog
                && !dialog.busy
            {
                dialog.prereleases = value;
                dialog.offer = None;
            }
            return Task::none();
        }
        if let Message::UpdateFinished(result) = message {
            if let Some(dialog) = &mut self.update_dialog {
                dialog.busy = false;
                let status = match result {
                    Ok(UpdateOutcome::Cleaned(eligibility)) => {
                        dialog.previous = None;
                        dialog.eligibility = eligibility;
                        "Retained previous package and staged download removed. Current application verified.".into()
                    }
                    Ok(UpdateOutcome::Checked(offer, eligibility)) => {
                        let message = if let Some(offer) = &offer {
                            format!("CleanSlate {} is available.", offer.version)
                        } else {
                            "You are up to date for this channel.".into()
                        };
                        dialog.eligibility = eligibility;
                        dialog.offer = offer;
                        message
                    }
                    Ok(UpdateOutcome::Downloaded(prepared)) => {
                        let status = format!(
                            "Verified {}. Restart is your choice. Recovery helper: {}",
                            prepared.version,
                            prepared.recovery.display()
                        );
                        dialog.prepared = Some(prepared);
                        status
                    }
                    Err(error) => error,
                };
                *status_line(&dialog.status) = status;
            }
            return Task::none();
        }
        if matches!(message, Message::UpdateHealth) {
            // It hashes the whole installation and can wait for a connection.
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            if let Err(error) = crate::worker_lifetime::spawn("cleanslate-updater", move || {
                let _ = sender.send(crate::updater::health_acknowledge());
            }) {
                return self.apply(Message::UpdateHealthChecked(Err(error.to_string())));
            }
            return Task::perform(
                async move {
                    receiver
                        .await
                        .unwrap_or_else(|_| Err("The startup health check stopped.".into()))
                },
                Message::UpdateHealthChecked,
            );
        }
        if let Message::UpdateHealthChecked(result) = message {
            if let Err(error) = result {
                self.messages.push(error);
                return iced::exit();
            }
            return Task::none();
        }
        if let Message::DialogClosed(answer) = message {
            return self.dialog_closed(answer);
        }
        if matches!(message, Message::Tick) {
            self.collect_saves(false);
        }
        // A dialog that opens during a dial drag must not swallow the edit it ends with.
        if matches!(message, Message::RefreshPreview) {
            self.settle_sound_drag();
            self.start_preview();
            return Task::none();
        }
        if self.update_dialog.is_some() {
            if let Message::KeyPressed(key, modifiers) = &message
                && let Some(command) = self.shortcuts.resolve(key, *modifiers, Context::Updates)
            {
                return self.dispatch_shortcut(command);
            }
            match &message {
                Message::KeyPressed(keyboard::Key::Named(keyboard::key::Named::Escape), _) => {
                    return self.update_action(Command::CloseUpdate);
                }
                Message::KeyPressed(keyboard::Key::Named(keyboard::key::Named::Tab), modifiers) => {
                    return crate::gui_controls::focus_next(modifiers.shift());
                }
                Message::Tick
                | Message::PlaybackFrame
                | Message::ShortcutHintInput
                | Message::LinkOpened(_, _)
                | Message::OpenLink(_)
                | Message::InvokeAction(_) => {}
                _ => return Task::none(),
            }
        }
        if let Message::PresetSelected(selected) = &message {
            if let Some(dialog) = &mut self.preset_dialog {
                dialog.select(selected);
            }
            return Task::none();
        }
        if let Message::PresetName(name) = &message {
            if let Some(dialog) = &mut self.preset_dialog {
                dialog.edit_name(name);
            }
            return Task::none();
        }
        if self.preset_dialog.is_some() {
            if let Message::KeyPressed(key, modifiers) = &message {
                if let Some(command) = self.shortcuts.resolve(key, *modifiers, Context::Presets) {
                    return self.dispatch_shortcut(command);
                }
                match key {
                    keyboard::Key::Named(keyboard::key::Named::Escape) => {
                        return self.dispatch_shortcut(Command::ClosePresets);
                    }
                    keyboard::Key::Named(keyboard::key::Named::Tab) => {
                        return crate::gui_controls::focus_next(modifiers.shift());
                    }
                    keyboard::Key::Named(
                        named @ (keyboard::key::Named::ArrowUp | keyboard::key::Named::ArrowDown),
                    ) => {
                        if let Some(dialog) = &mut self.preset_dialog {
                            dialog.step(*named == keyboard::key::Named::ArrowDown);
                        }
                        return Task::none();
                    }
                    _ => return Task::none(),
                }
            }
            if !matches!(
                message,
                Message::InvokeAction(_)
                    | Message::Tick
                    | Message::PlaybackFrame
                    | Message::ShortcutHintInput
            ) {
                return Task::none();
            }
        }
        if let Message::HideSupportIntro(hidden) = message {
            self.hide_support_intro = hidden;
            return Task::none();
        }
        match message {
            Message::InvokeAction(command) => {
                return self.dispatch_shortcut(command);
            }
            Message::CheckWindowVisibility => {
                self.update_playback_position();
                self.window_visibility_generation =
                    self.window_visibility_generation.wrapping_add(1);
                let generation = self.window_visibility_generation;
                return window::latest()
                    .and_then(window::is_minimized)
                    .map(move |minimized| Message::WindowVisibilityChecked(generation, minimized));
            }
            Message::WindowVisibilityChecked(generation, minimized) => {
                if generation == self.window_visibility_generation {
                    self.window_minimized = minimized.unwrap_or(false);
                    self.update_playback_position();
                }
                return Task::none();
            }
            _ => {}
        }
        let pan_end = match &message {
            Message::Timeline(TimelineEvent::PanEnd)
            | Message::TrackTimeline(_, TimelineEvent::PanEnd) => Some(false),
            Message::Timeline(TimelineEvent::PanCancel)
            | Message::TrackTimeline(_, TimelineEvent::PanCancel) => Some(true),
            _ => None,
        };
        if let Some(cancel) = pan_end {
            if self.timeline.is_middle_panning() {
                // Read the audio position while follow is suspended, before capturing the new anchor.
                self.update_playback_position();
                // Catch up follows moving audio. A paused drag only changes the view.
                let mode = match self.playback_scroll {
                    PlaybackScroll::Page if !self.audition.is_playing() => PlaybackScroll::Off,
                    mode => mode,
                };
                if cancel {
                    self.timeline.cancel_middle_pan(mode);
                } else {
                    self.timeline.finish_middle_pan(mode);
                }
            }
            return Task::none();
        }
        if matches!(message, Message::ShortcutHintInput) {
            self.shortcut_hint_generation = self.shortcut_hint_generation.wrapping_add(1);
            return Task::none();
        }
        if let Some((command, ref proposed)) = self.shortcut_capture
            && let Message::KeyPressed(key, modifiers) = &message
        {
            if *key == keyboard::Key::Named(keyboard::key::Named::Enter)
                && modifiers.is_empty()
                && proposed.is_some()
            {
                return self.apply(Message::ApplyShortcut);
            }
            if *key == keyboard::Key::Named(keyboard::key::Named::Escape) {
                self.shortcut_capture = None;
                self.app_feedback = None;
            } else {
                match Binding::capture(key, *modifiers) {
                    Ok(binding) => {
                        self.app_feedback = self.shortcuts.validate(command, Some(&binding)).err();
                        self.shortcut_capture = Some((command, Some(binding)));
                    }
                    Err(error) => {
                        self.shortcut_capture = Some((command, None));
                        self.app_feedback = Some(error);
                    }
                }
            }
            return Task::none();
        }
        match &message {
            Message::UnlockOnZoom(unlock) => {
                self.unlock_playhead_when_zooming = *unlock;
                self.persist_shortcuts();
                return Task::none();
            }
            Message::CaptureShortcut(command) if self.app_dialog == Some(AppDialog::Settings) => {
                self.shortcut_capture = Some((*command, None));
                self.app_feedback = None;
                return iced::widget::operation::snap_to(
                    "app-dialog",
                    iced::widget::operation::RelativeOffset::START,
                );
            }
            Message::ApplyShortcut => {
                if let Some((command, Some(binding))) = self.shortcut_capture.clone() {
                    match self.shortcuts.assign(command, Some(binding)) {
                        Ok(()) => {
                            self.shortcut_capture = None;
                            self.app_feedback = None;
                            self.persist_shortcuts();
                        }
                        Err(error) => self.app_feedback = Some(error),
                    }
                }
                return Task::none();
            }
            Message::RestoreShortcut(command) | Message::UnbindShortcut(command) => {
                self.shortcut_capture = None;
                let result = if matches!(message, Message::RestoreShortcut(_)) {
                    self.shortcuts.restore(*command)
                } else {
                    self.shortcuts.assign(*command, None)
                };
                if result.is_ok() {
                    self.persist_shortcuts();
                }
                self.app_feedback = result.err();
                return Task::none();
            }
            Message::RestoreAllShortcuts => {
                self.shortcuts = Shortcuts::default();
                self.shortcut_capture = None;
                self.app_feedback = None;
                self.persist_shortcuts();
                return Task::none();
            }
            _ => {}
        }
        if let Message::Appearance(appearance) = message {
            self.appearance = appearance;
            self.appearance_error = None;
            self.save_preference("Appearance changed, but could not be saved.", move |path| {
                appearance::save(path, appearance)
            });
            return Task::none();
        }
        let copy_reply = match &message {
            Message::VersionInfoReady(request, _) | Message::VersionCopied(request, _) => {
                Some(request)
            }
            _ => None,
        };
        if let Some(request) = copy_reply
            && (self.app_dialog != Some(AppDialog::About)
                || !self
                    .copy_request
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, request)))
        {
            return Task::none();
        }
        if let Message::VersionInfoReady(request, expected) = &message {
            self.version_details = Some(expected.clone());
            self.app_feedback = Some("Copying version information…".into());
            let expected = expected.clone();
            let request = request.clone();
            return iced::clipboard::write::<Message>(expected.clone()).chain(
                iced::clipboard::read().map(move |actual| {
                    Message::VersionCopied(
                        request.clone(),
                        actual.as_deref() == Some(expected.as_str()),
                    )
                }),
            );
        }
        if let Message::VersionCopied(_, copied) = &message {
            self.copy_request = None;
            self.app_feedback = Some(if *copied { "Version information copied." } else { "Could not confirm the copy. Try again or copy the displayed version information manually." }.into());
            return Task::none();
        }
        if self.menu_open || self.app_dialog.is_some() {
            match &message {
                Message::CloseHelp
                | Message::KeyPressed(keyboard::Key::Named(keyboard::key::Named::Escape), _) => {
                    if self.app_dialog == Some(AppDialog::Support) {
                        let hidden = self.hide_support_intro;
                        self.save_preference(
                            "You can keep using CleanSlate, but the purchase-message preference could not be saved.",
                            move |path| appearance::save_support_intro(path, hidden),
                        );
                    }
                    self.menu_open = false;
                    self.app_dialog = None;
                    self.copy_request = None;
                    self.shortcut_capture = None;
                    return Task::none();
                }
                Message::KeyPressed(keyboard::Key::Named(key), modifiers) => {
                    use keyboard::key::Named;
                    match key {
                        Named::Tab | Named::ArrowDown | Named::ArrowUp if self.menu_open => {
                            self.menu_selected = if *key == Named::ArrowUp
                                || (*key == Named::Tab && modifiers.shift())
                            {
                                (self.menu_selected + 8) % 9
                            } else {
                                (self.menu_selected + 1) % 9
                            };
                        }
                        Named::Tab if self.app_dialog == Some(AppDialog::About) => {
                            self.about_selected =
                                (self.about_selected + if modifiers.shift() { 2 } else { 1 }) % 3;
                        }
                        Named::Tab | Named::ArrowDown | Named::ArrowUp
                            if self.app_dialog == Some(AppDialog::Support) =>
                        {
                            self.support_selected = if *key == Named::ArrowUp
                                || (*key == Named::Tab && modifiers.shift())
                            {
                                (self.support_selected + 4) % 5
                            } else {
                                (self.support_selected + 1) % 5
                            };
                            // The links and checkbox end the scrolling body; keep the selection visible in compact windows.
                            return if self.support_selected == 0 {
                                iced::widget::operation::snap_to(
                                    "app-dialog",
                                    iced::widget::operation::RelativeOffset::START,
                                )
                            } else {
                                iced::widget::operation::snap_to_end("app-dialog")
                            };
                        }
                        Named::Enter | Named::Space
                            if self.app_dialog == Some(AppDialog::Support) =>
                        {
                            return self.apply(match self.support_selected {
                                1 => Message::OpenLink(AppLink::Purchase),
                                2 => Message::OpenLink(AppLink::Sponsor),
                                3 => Message::OpenLink(AppLink::Roadmap),
                                4 => Message::HideSupportIntro(!self.hide_support_intro),
                                _ => Message::CloseHelp,
                            });
                        }
                        Named::Tab | Named::ArrowDown | Named::ArrowUp
                            if self.app_dialog == Some(AppDialog::Settings) =>
                        {
                            self.settings_selected = if *key == Named::ArrowUp
                                || (*key == Named::Tab && modifiers.shift())
                            {
                                (self.settings_selected + 4 + DEFINITIONS.len() * 3)
                                    % (5 + DEFINITIONS.len() * 3)
                            } else {
                                (self.settings_selected + 1) % (5 + DEFINITIONS.len() * 3)
                            };
                            return iced::widget::operation::snap_to(
                                "app-dialog",
                                iced::widget::operation::RelativeOffset {
                                    x: 0.0,
                                    y: self.settings_selected.saturating_sub(4) as f32
                                        / (DEFINITIONS.len() * 3) as f32,
                                },
                            );
                        }
                        Named::Enter if self.app_dialog == Some(AppDialog::Settings) => {
                            return self.apply(self.settings_action());
                        }
                        Named::Enter if self.menu_open => {
                            return self.apply(menu_action(self.menu_selected));
                        }
                        Named::Enter
                            if self.app_dialog == Some(AppDialog::About)
                                && self.about_selected == 0 =>
                        {
                            return self.apply(Message::CopyVersion);
                        }
                        Named::Enter
                            if self.app_dialog == Some(AppDialog::About)
                                && self.about_selected == 2 =>
                        {
                            return self.apply(Message::Support);
                        }
                        Named::Enter => return self.apply(Message::CloseHelp),
                        Named::PageDown | Named::ArrowDown | Named::PageUp | Named::ArrowUp => {
                            return iced::widget::operation::scroll_by(
                                "app-dialog",
                                iced::widget::operation::AbsoluteOffset {
                                    x: 0.0,
                                    y: if matches!(key, Named::PageUp | Named::ArrowUp) {
                                        -400.0
                                    } else {
                                        400.0
                                    },
                                },
                            );
                        }
                        Named::Home => {
                            return iced::widget::operation::snap_to(
                                "app-dialog",
                                iced::widget::operation::RelativeOffset::START,
                            );
                        }
                        Named::End => return iced::widget::operation::snap_to_end("app-dialog"),
                        _ => {}
                    }
                    return Task::none();
                }
                Message::KeyPressed(key, modifiers)
                    if self.shortcuts.resolve(key, *modifiers, Context::Labels)
                        == Some(Command::Reference) =>
                {
                    return self.apply(Message::KeyboardShortcuts);
                }
                Message::Settings
                | Message::Appearance(_)
                | Message::About
                | Message::Support
                | Message::KeyboardShortcuts
                | Message::OpenLink(_)
                | Message::LinkOpened(_, _)
                | Message::CopyVersion
                | Message::VersionInfoReady(..)
                | Message::VersionCopied(..)
                | Message::Tick
                | Message::PlaybackFrame => {}
                _ => return Task::none(),
            }
        }
        if self.help_open || self.shortcuts_open {
            match &message {
                Message::KeyPressed(keyboard::Key::Named(keyboard::key::Named::Escape), _)
                | Message::CloseHelp => {
                    self.help_open = false;
                    self.shortcuts_open = false;
                    return Task::none();
                }
                Message::KeyPressed(keyboard::Key::Named(key), _) => {
                    use keyboard::key::Named;
                    let operation = iced::widget::operation::scroll_by;
                    return match key {
                        Named::Tab | Named::ArrowDown | Named::ArrowUp if self.help_open => {
                            self.help_close_selected = !self.help_close_selected;
                            Task::none()
                        }
                        Named::Enter => {
                            return self.apply(
                                if self.shortcuts_open || self.help_close_selected {
                                    Message::CloseHelp
                                } else {
                                    Message::KeyboardShortcuts
                                },
                            );
                        }
                        Named::Tab => Task::none(),
                        Named::PageDown | Named::ArrowDown => operation(
                            "shortcut-reference",
                            iced::widget::operation::AbsoluteOffset {
                                x: 0.0,
                                y: if *key == Named::PageDown { 400.0 } else { 40.0 },
                            },
                        ),
                        Named::PageUp | Named::ArrowUp => operation(
                            "shortcut-reference",
                            iced::widget::operation::AbsoluteOffset {
                                x: 0.0,
                                y: if *key == Named::PageUp { -400.0 } else { -40.0 },
                            },
                        ),
                        Named::Home => iced::widget::operation::snap_to(
                            "shortcut-reference",
                            iced::widget::operation::RelativeOffset::START,
                        ),
                        Named::End => iced::widget::operation::snap_to_end("shortcut-reference"),
                        _ => Task::none(),
                    };
                }
                Message::KeyPressed(key, modifiers)
                    if self.help_open
                        && self.shortcuts.resolve(key, *modifiers, Context::Labels)
                            == Some(Command::Reference) =>
                {
                    return self.apply(Message::KeyboardShortcuts);
                }
                Message::FilterShortcuts(query) if self.shortcuts_open => {
                    self.shortcut_filter = query.clone();
                    return iced::widget::operation::snap_to(
                        "shortcut-reference",
                        iced::widget::operation::RelativeOffset::START,
                    );
                }
                Message::KeyboardShortcuts
                | Message::Support
                | Message::Tick
                | Message::PlaybackFrame => {}
                _ => return Task::none(),
            }
        }
        if self.import_dialog
            && matches!(
                &message,
                Message::KeyPressed(keyboard::Key::Named(keyboard::key::Named::Escape), _)
            )
        {
            return self.apply(Message::CancelChannels);
        }
        if let Message::KeyPressed(keyboard::Key::Named(keyboard::key::Named::Tab), modifiers) =
            &message
            && !self.app_support_open()
            && self.reference_menu.is_none()
            && !self.sound_input_owns_keyboard()
            && (self.track_name_draft.is_none()
                || self.import_dialog
                || self.export.dialog.is_some())
        {
            return crate::gui_controls::focus_next(modifiers.shift());
        }
        if self.export.dialog.is_some() {
            if matches!(
                &message,
                Message::KeyPressed(keyboard::Key::Named(keyboard::key::Named::Escape), _)
            ) {
                self.export.dialog = None;
                return Task::none();
            }
            if !matches!(
                &message,
                Message::ExportLayout(_)
                    | Message::ExportEncoding(_)
                    | Message::ExportDestination
                    | Message::CancelExportDialog
                    | Message::SubmitExport
                    | Message::Tick
                    | Message::PlaybackFrame
            ) {
                return Task::none();
            }
        }
        if matches!(message, Message::PlaybackFrame) {
            self.update_playback_position();
            return Task::none();
        }
        if self.reference_menu.is_some()
            && matches!(
                message,
                Message::TrackTimeline(_, _)
                    | Message::CompleteTrackSelection(_, _, _, _)
                    | Message::Timeline(_)
                    | Message::Example(_)
            )
        {
            return Task::none();
        }
        if self.import_dialog
            && !matches!(
                message,
                Message::FileDropped(_)
                    | Message::ImportChannel(_, _)
                    | Message::ImportChannelName(_, _)
                    | Message::ConfirmChannels
                    | Message::CancelChannels
                    | Message::ImportStems
                    | Message::CancelPendingImports
                    | Message::RemoveImport(_)
                    | Message::RetryImport(_)
                    | Message::Tick
                    | Message::SoundModifiers(_)
            )
        {
            return Task::none();
        }
        if matches!(
            &message,
            Message::AnalyzeReferences
                | Message::Cancel
                | Message::CancelAnalysis
                | Message::Attenuation(_)
                | Message::OpenTime(_)
                | Message::CloseTime(_)
                | Message::MinimumGap(_)
                | Message::SaveReference(_)
                | Message::Example(ExampleEvent::Resize(_, _, true))
                | Message::RemoveReference(_)
                | Message::UndoReferences
                | Message::RedoReferences
                | Message::SuppliedAlignment(_)
                | Message::RebindSource(_)
                | Message::ImportStems
                | Message::OpenProject
                | Message::FileDropped(_)
                | Message::Relink(_)
        ) {
            self.export.invalidate();
        }
        let previous_parameters = self.preview_parameters;
        match message {
            Message::InvokeAction(_)
            | Message::HideSupportIntro(_)
            | Message::PresetSelected(_)
            | Message::PresetName(_) => {
                unreachable!("actions dispatch before input routing")
            }
            Message::ImportChannel(index, selected) => {
                if let Some(choice) = self.imports.choices.get_mut(index) {
                    choice.selected = selected;
                }
            }
            Message::ImportChannelName(index, name) => {
                if let Some(choice) = self.imports.choices.get_mut(index) {
                    choice.source.name = Some(name);
                }
            }
            Message::ConfirmChannels => {
                match self.imports.confirm_channels(self.project.as_ref()) {
                    Ok(updates) => {
                        self.messages.clear();
                        self.apply_imports(updates);
                    }
                    Err(error) => self.messages = vec![error],
                }
            }
            Message::CancelChannels => {
                if self.imports.cancel_loading() {
                    self.import_dialog = false;
                    self.messages.clear();
                }
            }
            Message::CancelPendingImports => self.cancel_pending_imports(),
            Message::RemoveImport(id) => self.imports.remove(id),
            Message::RetryImport(id) => self.imports.retry(id),
            Message::EditTrackName(index) => {
                if let Some(source) = self.project.as_ref().and_then(|p| p.sources.get(index)) {
                    self.track_name_draft = Some((index, source.display_name()));
                    self.messages.clear();
                    return iced::widget::operation::focus("track-name")
                        .chain(iced::widget::operation::select_all("track-name"));
                }
            }
            Message::TrackName(name) => {
                if let Some((_, draft)) = &mut self.track_name_draft {
                    *draft = name;
                }
            }
            Message::SaveTrackName => {
                if let Some((index, name)) = self.track_name_draft.clone()
                    && let Some(project) = self.project.as_mut()
                {
                    match project.rename_track(index, name) {
                        Ok(()) => {
                            self.track_name_draft = None;
                            self.messages.clear();
                            self.export.invalidate();
                            self.mark_reference_edit();
                        }
                        Err(error) => self.messages = vec![error.to_string()],
                    }
                }
            }
            Message::CancelTrackName => {
                self.track_name_draft = None;
                self.messages.clear();
            }
            Message::AutoUpdate(on) => self.analysis.set_auto_update(on),
            Message::MarkExample(speaker) => {
                // One track has nobody else to exclude.
                let single = self
                    .project
                    .as_ref()
                    .is_some_and(|project| project.sources.len() == 1);
                self.messages = vec![match speaker {
                    Some(_) if single => "Drag across a moment of clear speech.".into(),
                    Some(speaker) => format!(
                        "Drag across a moment where only Speaker {} is talking.",
                        speaker.0
                    ),
                    None => "Drag across a quiet moment where nobody is talking.".into(),
                }];
            }
            Message::Suggestion(speaker, action) => {
                if let Some(range) = self.suggestion(speaker) {
                    match action {
                        SuggestionAction::Play => {
                            self.stop_audition();
                            self.close_reference_menu();
                            self.selected_example = None;
                            self.example_draft = None;
                            self.selection_track = None;
                            self.timeline.set_selection(Some((range.start, range.end)));
                            self.timeline.show_range(range.start, range.end);
                            if self.playback_scroll == PlaybackScroll::Locked {
                                self.playback_scroll = PlaybackScroll::Off;
                            }
                            self.timeline.seek(range.start);
                            self.play(true);
                        }
                        SuggestionAction::Accept => {
                            // Saved as a drawn example is; the owner's selection stays as it was.
                            let selected = self.selected_example.take();
                            let selection = self.calibration_selection;
                            let speakers = std::mem::replace(
                                &mut self.reference_speakers,
                                speaker.into_iter().collect(),
                            );
                            self.capture_calibration_range(range.start, range.end);
                            let _ = self.apply(Message::SaveReference(false));
                            self.selected_example = selected;
                            self.calibration_selection = selection;
                            self.reference_speakers = speakers;
                        }
                        SuggestionAction::Dismiss => {
                            let track = self.project.as_ref().and_then(|project| {
                                project
                                    .sources
                                    .iter()
                                    .position(|source| Some(source.speaker_id) == speaker)
                            });
                            let suggestions = &mut self.analysis.suggestions;
                            match track {
                                Some(track) => {
                                    if let Some(solo) = suggestions.solos.get_mut(track) {
                                        *solo = None;
                                    }
                                }
                                None => suggestions.room_tone = None,
                            }
                        }
                    }
                }
            }
            Message::ShowExample(id) | Message::PlayExample(id) => {
                let play = matches!(message, Message::PlayExample(_));
                self.stop_audition();
                self.select_example(id);
                if self.selected_example == Some(id) {
                    if let Some((start, end)) = self.timeline.selection() {
                        self.timeline.show_range(start, end);
                        if self.playback_scroll == PlaybackScroll::Locked {
                            self.playback_scroll = PlaybackScroll::Off;
                        }
                        self.timeline.seek(start);
                    }
                    if play {
                        self.play(true);
                    }
                }
            }
            Message::Example(ExampleEvent::Select(id)) => self.select_example(id),
            Message::Example(ExampleEvent::CancelResize) => {
                self.example_draft = None;
                if let Some(id) = self.selected_example {
                    self.select_example(id);
                }
            }
            Message::Example(ExampleEvent::Resize(id, range, commit)) => {
                if self.selected_example == Some(id) {
                    if commit {
                        let result = (|| {
                            if range.end <= range.start
                                || range.end - range.start < TICKS_PER_SECOND / 4
                            {
                                return Err("Select at least 0.25 seconds.".to_owned());
                            }
                            let project = self
                                .project
                                .as_mut()
                                .ok_or("Import sources before labeling.")?;
                            let mut labels = project.reference_labels().to_vec();
                            let label = labels
                                .iter_mut()
                                .find(|label| label.id == id)
                                .ok_or("Example no longer exists.")?;
                            label.range = range;
                            project
                                .replace_reference_labels(labels)
                                .map_err(|error| error.to_string())
                        })();
                        self.example_draft = None;
                        self.select_example(id);
                        match result {
                            Ok(()) => self.mark_reference_edit(),
                            Err(error) => self.calibration_error = Some(error),
                        }
                    } else {
                        if self.example_draft.is_none() {
                            self.stop_audition();
                            if self.playback_scroll == PlaybackScroll::Locked {
                                self.playback_scroll = PlaybackScroll::Off;
                            }
                        }
                        self.example_draft = Some(range);
                        self.timeline.set_selection(Some((range.start, range.end)));
                    }
                }
            }
            Message::CompleteTrackSelection(track, start, end, point) => {
                let _ = self.apply(Message::TrackTimeline(
                    track,
                    TimelineEvent::Select(start, end),
                ));
                return self.apply(Message::OpenReferenceMenu(track, point));
            }
            Message::TrackTimeline(track, event) => {
                if matches!(
                    event,
                    TimelineEvent::FitRange(_, _) | TimelineEvent::PanStart
                ) || (matches!(event, TimelineEvent::Pan { .. })
                    && self.timeline.is_middle_panning())
                {
                    return self.apply(Message::Timeline(event));
                }
                self.close_reference_menu();
                self.selected_example = None;
                self.example_draft = None;
                self.reference_menu = None;
                if let TimelineEvent::Select(start, end) = event
                    && start == end
                {
                    let _ = self.apply(Message::Timeline(TimelineEvent::Seek(start)));
                }
                let selecting = matches!(event, TimelineEvent::Select(_, _));
                let task = self.apply(Message::Timeline(event));
                if selecting {
                    self.selection_track = Some(track);
                }
                return task;
            }
            Message::OpenReferenceMenu(track, point) => {
                self.close_reference_menu();
                self.selected_example = None;
                self.example_draft = None;
                self.reference_menu = None;
                if self.selection_track == Some(track)
                    && let Some(speaker) = self
                        .project
                        .as_ref()
                        .and_then(|project| project.sources.get(track))
                        .map(|source| source.speaker_id)
                    && let Some((start, end)) = self.timeline.selection()
                    && start < end
                {
                    self.capture_calibration_range(start, end);
                    self.reference_speakers = vec![speaker];
                    self.calibration_error = None;
                    self.reference_menu = Some((track, point));
                    self.begin_reference_audition();
                }
            }
            Message::OpenTimelineMenu(track, time, point) => {
                self.close_reference_menu();
                if let Some(id) = self.project.as_ref().and_then(|project| {
                    project
                        .reference_labels()
                        .iter()
                        .rev()
                        .find(|label| label.range.start <= time && time < label.range.end)
                        .map(|label| label.id)
                }) {
                    self.select_example(id);
                    self.selection_track = Some(track);
                    self.reference_menu = Some((track, point));
                    self.begin_reference_audition();
                    return Task::none();
                }
                return self.apply(Message::OpenReferenceMenu(track, point));
            }
            Message::DismissReferenceMenu => {
                self.close_reference_menu();
            }
            Message::SetupDetails(show) => self.setup_details = show,
            Message::AnalysisDetails(show) => self.analysis_details_open = show,
            Message::ToggleCatchUp => {
                self.timeline.override_middle_pan_anchor();
                self.timeline.cancel_catch_up();
                self.playback_scroll = if self.playback_scroll == PlaybackScroll::Page {
                    PlaybackScroll::Off
                } else {
                    PlaybackScroll::Page
                };
            }
            Message::LockPlayhead => {
                self.timeline.override_middle_pan_anchor();
                if self.playback_scroll == PlaybackScroll::Locked {
                    self.timeline.cancel_catch_up();
                    self.playback_scroll = PlaybackScroll::Off;
                } else {
                    self.timeline.lock_playhead();
                    self.playback_scroll = PlaybackScroll::Locked;
                    self.timeline.follow_playhead(self.playback_scroll);
                }
            }
            Message::CenterPlayhead => self.timeline.center_playhead(),
            Message::ToggleMeterPlacement => self.meters_at_playhead = !self.meters_at_playhead,
            Message::WaveformDisplay(display) => self.waveform_display = display,
            Message::SoloTrack(track) => {
                if self
                    .project
                    .as_ref()
                    .is_some_and(|p| track < p.sources.len())
                {
                    self.audition.toggle_solo(track);
                }
            }
            Message::ContextReference(speakers, replace) => {
                if let Some((track, _)) = self.reference_menu
                    && self.selection_track == Some(track)
                {
                    self.reference_speakers = speakers;
                    let _ = self.apply(Message::SaveReference(replace));
                    if self.calibration_error.is_none() {
                        self.close_reference_menu();
                        self.calibrating = false;
                    }
                }
            }
            Message::ImportStems => return self.import_stems(),
            Message::NewProject => {
                if !self.can_start_new_project() {
                    return Task::none();
                }
                if self.project.is_some() {
                    return self.open_dialog(|window| {
                        let choice = rfd::AsyncMessageDialog::new()
                            .set_parent(window)
                            .set_title("Start a new project?")
                            .set_description("This clears the current workspace. Unsaved changes will be lost. Choose No and save your project first if you want to keep them. Saved projects and source audio stay on disk.")
                            .set_level(rfd::MessageLevel::Warning)
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show();
                        async move {
                            (choice.await == rfd::MessageDialogResult::Yes)
                                .then_some(DialogAnswer::NewProject)
                        }
                    });
                }
                self.reset_project(true);
                return Task::none();
            }
            Message::OpenProject => return self.open_project(),
            Message::FileDropped(path) => {
                if path.extension().is_some_and(|extension| {
                    AUDIO_EXTENSIONS
                        .iter()
                        .any(|supported| extension.eq_ignore_ascii_case(supported))
                }) {
                    self.add_stems([path]);
                } else {
                    self.messages = vec![format!("Ignored non-WAV file: {}", path.display())];
                }
            }
            Message::Relink(index) => {
                let start = self
                    .project
                    .as_ref()
                    .and_then(|project| project.sources.get(index))
                    .and_then(|source| source.path.parent())
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_else(dialog_start_directory);
                return self.open_dialog(move |window| {
                    let picked = rfd::AsyncFileDialog::new()
                        .set_parent(window)
                        .set_directory(start)
                        .add_filter("Mono audio", AUDIO_EXTENSIONS)
                        .pick_file();
                    async move {
                        Some(DialogAnswer::Relink(
                            index,
                            picked.await?.path().to_path_buf(),
                        ))
                    }
                });
            }
            Message::Validate => self.validate(),
            Message::SuppliedAlignment(declared) => {
                if let Some(project) = &mut self.project {
                    if let Err(error) = project.set_supplied_alignment(declared) {
                        self.messages = vec![error.to_string()];
                    } else {
                        self.start_preview();
                    }
                }
            }
            Message::Cancel => {
                self.export.cancel();
            }
            Message::Tick => {
                self.poll_sources();
                if self.imports.loading().is_none() {
                    self.poll_analysis();
                }
                self.poll_audition();
                self.poll_export();
                if let Some(error) = self.project.as_ref().and_then(Project::take_recovery_error) {
                    self.messages.push(recovery_failure(&error));
                }
            }
            Message::PlaybackFrame
            | Message::RequestClose(_)
            | Message::UpdateAction(_)
            | Message::UpdatePrereleases(_)
            | Message::UpdateFinished(_)
            | Message::UpdateHealth
            | Message::UpdateHealthChecked(_)
            | Message::DialogClosed(_)
            | Message::RefreshPreview
            | Message::CheckWindowVisibility
            | Message::WindowVisibilityChecked(_, _)
            | Message::Appearance(_)
            | Message::ShortcutHintInput
            | Message::UnlockOnZoom(_) => unreachable!(),
            Message::CaptureShortcut(_)
            | Message::ApplyShortcut
            | Message::RestoreShortcut(_)
            | Message::RestoreAllShortcuts
            | Message::UnbindShortcut(_) => {}
            Message::EditSound(parameter) => {
                if self.sound_modifiers.control() {
                    return self.apply(Message::ResetSound(parameter));
                }
                let _ = self.apply(Message::CommitSound);
                self.sound_draft = Some((
                    parameter,
                    parameter.value(self.preview_parameters).to_string(),
                ));
                self.sound_error = None;
                self.sound_typing = true;
                self.sound_menu = None;
                return iced::widget::operation::focus("sound-value")
                    .chain(iced::widget::operation::select_all("sound-value"));
            }
            Message::SoundText(value) => {
                if let Some((_, draft)) = &mut self.sound_draft {
                    *draft = value;
                }
                self.sound_typing = true;
                self.sound_error = None;
            }
            Message::CommitSound => self.commit_sound(),
            Message::CancelSound => {
                self.sound_draft = None;
                self.sound_error = None;
                self.sound_typing = false;
            }
            Message::CheckSoundFocus => {
                if self.sound_draft.is_some() {
                    return iced::widget::operation::is_focused("sound-value")
                        .map(Message::SoundFocused);
                }
            }
            Message::SoundFocused(focused) => {
                self.sound_typing = focused;
                if !focused {
                    self.commit_sound();
                }
            }
            Message::SoundTab(reverse) => {
                let origin = self.sound_draft.as_ref().map(|(parameter, _)| *parameter);
                let _ = self.apply(Message::CommitSound);
                self.sound_typing = false;
                let next = crate::gui_controls::focus_next(reverse);
                // Only restore a disappearing input; invalid drafts keep their focus tree.
                return if let Some(parameter) = origin
                    && self.sound_draft.is_none()
                {
                    iced::widget::operation::focus(parameter.control_id()).chain(next)
                } else {
                    next
                };
            }
            Message::SoundModifiers(modifiers) => {
                self.sound_modifiers = modifiers;
                self.selecting_range = modifiers.shift();
            }
            Message::SoundMenu(parameter) => self.sound_menu = Some(parameter),
            Message::ResetSound(parameter) => {
                self.sound_draft = None;
                self.sound_error = None;
                self.sound_typing = false;
                self.sound_menu = None;
                parameter.set(
                    &mut self.preview_parameters,
                    parameter.value(AutomixParameters::default()),
                );
            }
            Message::Mute => {
                self.sound_draft = None;
                self.sound_error = None;
                self.sound_typing = false;
                self.preview_parameters.mute = !self.preview_parameters.mute;
            }
            Message::Attenuation(value) => {
                SoundParameter::Attenuation.set(&mut self.preview_parameters, value)
            }
            Message::OpenTime(value) => self.preview_parameters.open_ms = value,
            Message::CloseTime(value) => self.preview_parameters.close_ms = value,
            Message::MinimumGap(value) => self.preview_parameters.minimum_gap_ms = value,
            Message::DragSound(parameter, value) => {
                parameter.set(&mut self.preview_parameters, value);
                if let Some(project) = &self.project {
                    self.analysis
                        .preview_parameters(project, self.preview_parameters);
                }
                return Task::none();
            }
            Message::Original | Message::Processed | Message::Removed => {
                let mode = match message {
                    Message::Original => AuditionMode::Original,
                    Message::Processed => AuditionMode::Processed,
                    _ => AuditionMode::Removed,
                };
                self.audition
                    .set_mode(mode, self.analysis.preview.is_some());
            }
            Message::Audition => {
                if self.audition.has_reference() {
                    self.toggle_reference_audition();
                } else {
                    self.play(false);
                }
            }
            Message::Stop => {
                self.stop_audition();
            }
            Message::Previous => self.seek_to_selection_start(),
            Message::MonitorGain(value) => self.audition.set_monitor(value),
            Message::KeyPressed(key, modifiers) => {
                if self.sound_typing {
                    return Task::none();
                }
                if self.track_name_draft.is_some() {
                    if key == keyboard::Key::Named(keyboard::key::Named::Escape) {
                        return self.apply(Message::CancelTrackName);
                    }
                    return Task::none();
                }
                if let Some(task) = self.handle_edit_key(&key, modifiers) {
                    return task;
                }
                if key == keyboard::Key::Named(keyboard::key::Named::Escape) {
                    self.timeline.set_selection(None);
                    self.selection_track = None;
                    self.calibration_selection = None;
                    self.selected_example = None;
                    self.example_draft = None;
                }
            }
            Message::CalibrationTiming(enabled) => self.calibration_timing = enabled,
            Message::ReferenceSpeaker(speaker, active) => {
                self.reference_speakers.retain(|id| *id != speaker);
                if active {
                    self.reference_speakers.push(speaker);
                }
            }
            Message::SaveReference(replace) => self.save_reference(replace),
            Message::RemoveReference(id) => {
                if let Some(project) = &mut self.project {
                    match project.remove_reference_label(id) {
                        Ok(()) => {
                            if self.selected_example == Some(id) {
                                self.selected_example = None;
                                self.example_draft = None;
                                self.timeline.set_selection(None);
                            }
                            self.close_reference_menu();
                            self.mark_reference_edit();
                        }
                        Err(error) => self.calibration_error = Some(error.to_string()),
                    }
                }
            }
            Message::UndoReferences | Message::RedoReferences => {
                if let Some(project) = &mut self.project {
                    let result = if matches!(message, Message::UndoReferences) {
                        project.undo_reference_labels()
                    } else {
                        project.redo_reference_labels()
                    };
                    match result {
                        Ok(true) => {
                            self.example_draft = None;
                            if let Some(id) = self.selected_example {
                                self.select_example(id);
                            }
                            self.mark_reference_edit();
                        }
                        Ok(false) => {}
                        Err(error) => self.calibration_error = Some(error.to_string()),
                    }
                }
            }
            Message::AnalyzeReferences => {
                self.analysis_details_open = false;
                if let Some(project) = &self.project {
                    let update = self.analysis.request_analysis(project);
                    self.apply_analysis(update);
                }
            }
            Message::CancelAnalysis => {
                self.analysis.cancel();
                self.messages = vec!["Analysis cancelled; previous preview retained.".into()];
            }
            Message::RebindSource(index) => {
                if let Some(project) = &mut self.project
                    && let Some(source) = project.sources.get(index)
                {
                    let track = source.track_id;
                    match project.review_and_rebind_source(track) {
                        Ok(()) => self.mark_reference_edit(),
                        Err(error) => self.analysis.error = Some(error.to_string()),
                    }
                }
            }
            Message::SaveProject => {
                return self.save_project(false, None);
            }
            Message::Export => self.export_current(),
            Message::ExportLayout(layout) => {
                if let Some(dialog) = &mut self.export.dialog {
                    dialog.settings.layout = layout;
                }
            }
            Message::ExportEncoding(encoding) => {
                if let Some(dialog) = &mut self.export.dialog {
                    dialog.settings.encoding = encoding;
                }
            }
            Message::ExportDestination => {
                return self.open_dialog(|window| {
                    let picked = rfd::AsyncFileDialog::new()
                        .set_parent(window)
                        .set_directory(dialog_start_directory())
                        .pick_folder();
                    async move {
                        Some(DialogAnswer::ExportDestination(available_export_path(
                            picked.await?.path(),
                        )))
                    }
                });
            }
            Message::CancelExportDialog => self.export.dialog = None,
            Message::Help => {
                self.help_open = true;
                self.help_close_selected = false;
            }
            Message::FilterShortcuts(_) => {}
            Message::KeyboardShortcuts => {
                self.shortcut_filter.clear();
                self.shortcut_capture = None;
                self.menu_open = false;
                self.app_dialog = None;
                self.help_open = false;
                self.shortcuts_open = true;
            }
            Message::CloseHelp => {
                self.shortcut_capture = None;
                self.menu_open = false;
                self.app_dialog = None;
                self.copy_request = None;
                self.help_open = false;
                self.shortcuts_open = false;
            }
            Message::Menu => {
                self.menu_open = true;
                self.menu_selected = 0;
                self.app_feedback = None;
            }
            Message::Settings | Message::About | Message::Support => {
                self.help_open = false;
                self.shortcuts_open = false;
                self.copy_request = None;
                self.version_details = None;
                self.settings_selected = if self.appearance == Appearance::Dark {
                    0
                } else {
                    1
                };
                self.menu_open = false;
                self.app_dialog = Some(if matches!(message, Message::Settings) {
                    AppDialog::Settings
                } else if matches!(message, Message::Support) {
                    AppDialog::Support
                } else {
                    AppDialog::About
                });
                self.about_selected = 0;
                self.support_selected = 0;
                self.app_feedback = None;
            }
            Message::OpenLink(link) => {
                self.app_feedback = Some("Opening in your browser…".into());
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                if let Err(error) =
                    crate::worker_lifetime::spawn_untracked("cleanslate-link", move || {
                        let _ = sender.send(open_app_link(link));
                    })
                {
                    return self.apply(Message::LinkOpened(link, Err(error.to_string())));
                }
                return Task::perform(
                    async move {
                        receiver
                            .await
                            .unwrap_or_else(|_| Err("The link launcher stopped.".into()))
                    },
                    move |result| Message::LinkOpened(link, result),
                );
            }
            Message::LinkOpened(link, result) => {
                self.app_feedback = Some(match result {
                    Ok(()) => "Opened in your browser.".into(),
                    Err(error) => format!(
                        "Could not open the link: {error}\nOpen {} manually.",
                        link.url()
                    ),
                })
            }
            Message::CopyVersion => {
                if self.app_dialog == Some(AppDialog::About) && self.copy_request.is_none() {
                    // A retained token cannot be reused by a reopened dialog's newer request.
                    let request = Arc::new(());
                    self.copy_request = Some(request.clone());
                    self.app_feedback = Some("Collecting graphics information…".into());
                    return iced::system::information().then(move |information| {
                        let request = request.clone();
                        window::latest().then(move |id| {
                            let backend = information.graphics_backend.clone();
                            let adapter = information.graphics_adapter.clone();
                            let request = request.clone();
                            let complete = move |scale| {
                                Message::VersionInfoReady(
                                    request.clone(),
                                    version_info_with_graphics(
                                        version_info(
                                            env!("CARGO_PKG_VERSION"),
                                            None,
                                            std::env::consts::OS,
                                            std::env::consts::ARCH,
                                        ),
                                        &backend,
                                        &adapter,
                                        scale,
                                    ),
                                )
                            };
                            match id {
                                Some(id) => {
                                    window::scale_factor(id).map(move |scale| complete(Some(scale)))
                                }
                                None => Task::done(complete(None)),
                            }
                        })
                    });
                }
            }
            Message::CopyProjectPath => {
                if let Some(project) = &self.project {
                    return iced::clipboard::write::<Message>(
                        project
                            .save_destination()
                            .unwrap_or(project.path())
                            .display()
                            .to_string(),
                    );
                }
            }
            Message::VersionInfoReady(..) | Message::VersionCopied(..) => {}
            Message::SubmitExport => self.submit_export(),
            Message::Timeline(event) => match event {
                TimelineEvent::FitRange(start, end) => {
                    if self.project.is_some() && start < end {
                        self.timeline.fit_range(start, end);
                        self.user_zoomed();
                    }
                }
                TimelineEvent::Seek(sample)
                | TimelineEvent::Drag(sample)
                | TimelineEvent::DragEnd(sample) => {
                    self.timeline.seek(sample);
                    self.timeline.follow_playhead(self.playback_scroll);
                    self.audition.seek(sample);
                }
                TimelineEvent::Zoom {
                    cursor_x,
                    width,
                    direction,
                } => {
                    self.timeline.zoom_at(cursor_x, width, direction);
                    if direction != 0.0 {
                        self.user_zoomed();
                    }
                }
                TimelineEvent::Pan { delta_x, width } => {
                    if !self.timeline.is_middle_panning()
                        && self.playback_scroll == PlaybackScroll::Locked
                    {
                        self.playback_scroll = PlaybackScroll::Off;
                    }
                    self.timeline.pan_by_pixels(delta_x, width)
                }
                TimelineEvent::PanStart => {
                    self.timeline.begin_middle_pan(self.playback_scroll);
                }
                TimelineEvent::PanEnd | TimelineEvent::PanCancel => {
                    unreachable!("Pan cleanup runs before modal input guards")
                }
                TimelineEvent::Select(start, end) => {
                    self.selected_example = None;
                    self.example_draft = None;
                    self.selection_track = None;
                    self.reference_menu = None;
                    if self.calibrating {
                        self.capture_calibration_range(start, end);
                    }
                    self.timeline
                        .set_selection(Some((start.min(end), start.max(end))));
                }
            },
        }
        if previous_parameters != self.preview_parameters {
            self.commit_parameters();
        }
        Task::none()
    }

    /// A due preview gets one tick when its debounce ends; running work is polled slowly.
    fn poll_interval(&self) -> Duration {
        if self.analysis.awaits_debounce() {
            crate::analysis_session::EDIT_DEBOUNCE
        } else if self.analysis.is_busy()
            || self.analysis.is_preparing()
            || self.analysis.is_checking()
            || self.analysis.awaits_auto()
            || self.imports.is_busy()
        {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(100)
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let pan_cleanup = if self.timeline.is_middle_panning() {
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Middle,
                )) => Some(Message::Timeline(TimelineEvent::PanEnd)),
                iced::Event::Window(window::Event::Unfocused)
                | iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Message::Timeline(TimelineEvent::PanCancel)),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        let shortcut_hints = iced::event::listen_with(|event, _, _| match event {
            // Reset on release so rebuilding the hint never loses a button's pending click.
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_))
            | iced::Event::Keyboard(keyboard::Event::KeyPressed { .. })
            | iced::Event::Window(window::Event::Unfocused) => Some(Message::ShortcutHintInput),
            _ => None,
        });
        let drops = iced::event::listen_with(if self.sound_input_owns_keyboard() {
            |event, status, _| application_input_event(event, status, true)
        } else {
            |event, status, _| application_input_event(event, status, false)
        });
        let processing = if self.export.is_busy()
            || self.imports.is_busy()
            || self.analysis.is_busy()
            || self.analysis.is_preparing()
            || self.analysis.is_checking()
            || self.analysis.awaits_auto()
            || self.audition.is_preparing()
            || self.update_dialog.as_ref().is_some_and(|d| d.busy)
            || self.preference_saves.is_busy()
            || self.preset_dialog.as_ref().is_some_and(|d| d.is_saving())
            || self
                .project
                .as_ref()
                .is_some_and(Project::recovery_needs_attention)
        {
            iced::time::every(self.poll_interval()).map(|_| Message::Tick)
        } else {
            Subscription::none()
        };
        let playback = if draws_playback(
            self.audition.is_playing(),
            self.window_minimized,
            self.audition.reference_paused(),
        ) {
            window::frames().map(|_| Message::PlaybackFrame)
        } else {
            Subscription::none()
        };
        // Iced has no minimized event. Query only during playback, at two checks per second.
        let visibility = if self.audition.is_playing() {
            iced::time::every(Duration::from_millis(500)).map(|_| Message::CheckWindowVisibility)
        } else {
            Subscription::none()
        };
        let window_changes = iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(
                window::Event::Focused | window::Event::Unfocused | window::Event::Resized(_),
            ) => Some(Message::CheckWindowVisibility),
            _ => None,
        });
        let rename_keys = if self.track_name_draft.is_some() && self.workspace_input_active() {
            // Text inputs capture Escape, so cancellation must also see captured events.
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Message::CancelTrackName),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        let sound_keys = if self.sound_input_owns_keyboard() {
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Message::CancelSound),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Tab),
                    modifiers,
                    ..
                }) => Some(Message::SoundTab(modifiers.shift())),
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_))
                | iced::Event::Keyboard(keyboard::Event::KeyReleased { .. }) => {
                    Some(Message::CheckSoundFocus)
                }
                iced::Event::Window(window::Event::Unfocused) => Some(Message::SoundFocused(false)),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        let import_keys = if self.import_dialog {
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Message::CancelChannels),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        let help_keys = if self.preset_dialog.is_some() {
            iced::event::listen_with(|event, status, _| match event {
                iced::Event::Keyboard(
                    event @ keyboard::Event::KeyPressed {
                        key:
                            keyboard::Key::Named(
                                keyboard::key::Named::Tab | keyboard::key::Named::Escape,
                            ),
                        ..
                    },
                ) if status == iced::event::Status::Captured => {
                    application_keyboard_event(event, iced::event::Status::Ignored)
                }
                _ => None,
            })
        } else if self.app_support_open() {
            iced::event::listen_with(|event, status, _| match event {
                iced::Event::Keyboard(event @ keyboard::Event::KeyPressed { .. })
                    if status == iced::event::Status::Captured =>
                {
                    application_keyboard_event(event, iced::event::Status::Ignored)
                }
                _ => None,
            })
        } else {
            Subscription::none()
        };
        Subscription::batch([
            window::close_requests().map(|_| Message::RequestClose(false)),
            window::open_events().map(|_| Message::UpdateHealth),
            pan_cleanup,
            shortcut_hints,
            drops,
            processing,
            playback,
            visibility,
            window_changes,
            rename_keys,
            sound_keys,
            import_keys,
            help_keys,
        ])
    }

    fn shortcut_reference(&self) -> Element<'_, Message> {
        let mut content = column![
            row![
                text("Keyboard shortcuts").size(24),
                Space::new().width(Fill),
                button("Close    Esc")
                    .style(quiet_button)
                    .on_press(LegacyButton::CloseHelp)
            ]
            .spacing(16),
            text_input("Find a command, key or gesture", &self.shortcut_filter)
                .on_input(Message::FilterShortcuts)
                .padding(10),
        ]
        .spacing(12)
        .width(Fill)
        .padding([0, 12]);
        let mut groups: Vec<(&str, Vec<_>)> = Vec::new();
        for definition in DEFINITIONS {
            let heading = definition.context.name();
            let index = groups
                .iter()
                .position(|(name, _)| *name == heading)
                .unwrap_or_else(|| {
                    groups.push((heading, Vec::new()));
                    groups.len() - 1
                });
            groups[index].1.push((
                self.command_name(definition.command).to_owned(),
                self.shortcuts.hint(definition.command),
                if definition.command == Command::SaveExample {
                    "Enter also confirms.".to_owned()
                } else {
                    String::new()
                },
            ));
        }
        let fixed = [
            (
                "Cancel interaction or clear selection",
                "Escape",
                "Cancel the active edit first; otherwise clear selection.",
            ),
            ("Seek", "Click waveform", ""),
            ("Select range and label speakers", "Drag waveform", ""),
            (
                "Fit temporary range",
                "Alt+drag",
                "Keeps selection, labels and gain. Zoom lock preference applies.",
            ),
            (
                "Zoom around pointer",
                "Wheel | Ctrl+wheel",
                "Preserves lock unless Unlock playhead when zooming is enabled.",
            ),
            (
                "Pan",
                "Middle-button drag",
                "Repositions an existing playhead lock on release.",
            ),
            (
                "Adjust sound parameter",
                "Drag dial | Wheel",
                "Hold Shift for fine adjustment.",
            ),
            (
                "Type exact value",
                "Double-click dial | Click value",
                "Enter saves; Escape cancels.",
            ),
            (
                "Select or resize example",
                "Click label strip | Drag selected handles",
                "Escape cancels resizing.",
            ),
            (
                "Open actions",
                "Right-click waveform | Right-click label",
                "",
            ),
            (
                "Commit value / track name",
                "Enter",
                "Text entry owns its keys.",
            ),
            (
                "Cancel value / track name",
                "Escape",
                "Keeps the last valid value.",
            ),
            (
                "Focus next / previous",
                "Tab | Shift+Tab",
                "Standard widget focus navigation is reserved.",
            ),
            (
                "Reset sound parameter",
                if cfg!(target_os = "macos") {
                    "Command+click | Right-click value"
                } else {
                    "Ctrl+click | Right-click value"
                },
                "",
            ),
            (
                "Confirm / close dialog",
                "Enter | Escape",
                "Dialogs own confirmation and cancellation.",
            ),
            (
                "Scroll reference / credits",
                "PageUp | PageDown | Home | End",
                "",
            ),
        ]
        .into_iter()
        .map(|(action, binding, condition)| {
            (action.to_owned(), binding.to_owned(), condition.to_owned())
        })
        .collect::<Vec<_>>();
        let query = self.shortcut_filter.trim().to_lowercase();
        let mut found = false;
        groups.push(("Mouse, text & dialogs", fixed));
        for (heading, entries) in groups {
            let mut entries = entries
                .into_iter()
                .filter(|(name, binding, note)| {
                    shortcut_matches(&query, name, binding, &format!("{heading} {note}"))
                })
                .peekable();
            if entries.peek().is_none() {
                continue;
            }
            found = true;
            content = content.push(text(heading).size(15).color(self.appearance.colors().muted));
            for (action, binding, condition) in entries {
                content = content.push(
                    responsive(move |size| {
                        let mut description = column![text(action.clone()).size(14)]
                            .spacing(4)
                            .width(Fill);
                        if !condition.is_empty() {
                            description = description.push(text(condition.clone()).size(13).style(
                                |theme: &Theme| text::Style {
                                    color: Some(colors(theme).muted),
                                },
                            ));
                        }
                        let mut bindings = column![].spacing(5);
                        for (alternative_index, alternative) in binding.split(" | ").enumerate() {
                            if alternative_index > 0 {
                                bindings =
                                    bindings.push(text("or").size(12).style(|theme: &Theme| {
                                        text::Style {
                                            color: Some(colors(theme).muted),
                                        }
                                    }));
                            }
                            let visual: Element<'_, Message> =
                                if alternative.to_lowercase().contains("click")
                                    || alternative.to_lowercase().contains("drag")
                                    || alternative.to_lowercase().contains("wheel")
                                    || alternative == "Typing"
                                {
                                    text(alternative.to_owned()).size(13).into()
                                } else {
                                    let mut chord = row![].spacing(4).align_y(iced::Center);
                                    for (index, key) in alternative.split('+').enumerate() {
                                        if index > 0 {
                                            chord = chord.push(text("+").size(12));
                                        }
                                        chord = chord.push(
                                            container(text(key.to_owned()).size(13))
                                                .padding([3, 6])
                                                .style(|theme: &Theme| {
                                                    let c = colors(theme);
                                                    container::Style {
                                                        text_color: Some(c.text),
                                                        background: Some(c.control.into()),
                                                        border: iced::Border {
                                                            color: c.border,
                                                            width: 1.0,
                                                            radius: 3.0.into(),
                                                        },
                                                        ..Default::default()
                                                    }
                                                }),
                                        );
                                    }
                                    chord.wrap().into()
                                };
                            bindings = bindings.push(visual);
                        }
                        let body: Element<'_, Message> = if size.width < 560.0 {
                            column![description, bindings].spacing(8).into()
                        } else {
                            row![description, bindings.width(220)].spacing(20).into()
                        };
                        column![
                            container(body).padding([6, 0]).width(Fill),
                            container(Space::new().height(1))
                                .width(Fill)
                                .style(|theme: &Theme| container::Style {
                                    background: Some(colors(theme).panel_border.into()),
                                    ..Default::default()
                                }),
                        ]
                        .width(Fill)
                        .into()
                    })
                    .height(Length::Shrink),
                );
            }
        }
        if !found {
            content = content.push(text("No matching shortcuts").size(15));
        }
        content.into()
    }

    fn view(&self) -> Element<'_, Message> {
        if self.preset_dialog.is_some() {
            return responsive(move |size| {
                stack![
                    self.workspace(compact_workspace(size.width), size.height, size.width),
                    opaque(
                        container(self.preset_view())
                            .center_x(Fill)
                            .center_y(Fill)
                            .style(|theme| container::Style {
                                background: Some(colors(theme).scrim.into()),
                                ..Default::default()
                            })
                    )
                ]
                .into()
            })
            .into();
        }
        if let Some(dialog) = &self.update_dialog {
            let status = status_line(&dialog.status).clone();
            let mut body = column![
                text("CleanSlate updates").size(24),
                text(format!("Installed: {}", env!("CARGO_PKG_VERSION"))),
                text(status),
                iced::widget::checkbox(dialog.prereleases)
                    .label("Include prereleases for this check")
                    .on_toggle(Message::UpdatePrereleases)
            ]
            .spacing(14);
            if let Some(offer) = &dialog.offer {
                body = body
                    .push(text(format!("Available: {}", offer.version)))
                    .push(text(offer.page()))
                    .push(text(
                        crate::updater::manual_asset(&offer.version).map_or_else(
                            || "No native package is advertised for this architecture.".into(),
                            |name| format!("Manual package: {name}"),
                        ),
                    ))
                    .push(scrollable(text(&offer.notes)).height(180));
            }
            if let Some(prepared) = &dialog.prepared {
                body = body.push(text(format!(
                    "Recovery instructions: {}",
                    prepared.transaction.join("RECOVERY.txt").display()
                )));
            }
            let installable = &dialog.eligibility;
            if let Err(reason) = &installable {
                body = body.push(text(format!("Manual update: {reason}")));
            }
            for (label, command) in [
                ("Check now", Command::CheckUpdates),
                ("Download and verify", Command::DownloadUpdate),
                ("Restart and install", Command::RestartUpdate),
                (
                    "Resume recovery / keep previous version",
                    Command::ResumeUpdateRecovery,
                ),
                ("Cancel download/check", Command::CancelUpdate),
                ("Remove retained previous version", Command::CleanupUpdate),
                ("Manual download", Command::ManualUpdate),
                ("Close", Command::CloseUpdate),
            ] {
                body = body.push(self.action_control(
                    command,
                    button(text(label)).width(Fill).style(secondary_button),
                ));
            }
            return container(scrollable(container(body).padding(24).max_width(680)))
                .center_x(Fill)
                .center_y(Fill)
                .into();
        }
        if self.menu_open || self.app_dialog.is_some() {
            return responsive(|size| {
                let content: Element<'_, Message> = if self.menu_open {
                    let mut items = column![].spacing(4).width(Fill);
                    for (index, label) in ["Settings", "Keyboard shortcuts", "Help", "GitHub", "Report a bug", "About", "Purchase CleanSlate", "Check for updates", "Close"].into_iter().enumerate() {
                        if matches!(index, 2 | 5 | 6) {
                            items = items.push(container(iced::widget::rule::horizontal(1)).padding([6, 12]));
                        }
                        let hint = match index {
                            2..=4 => "↗".into(),
                            1 => self.shortcuts.hint(Command::Reference),
                            6 => self.shortcuts.hint(Command::Support),
                            7 => self.shortcuts.hint(Command::CheckUpdates),
                            8 => "Esc".into(),
                            _ => String::new(),
                        };
                        let selected = index == self.menu_selected;
                        let item = button(row![text(label).width(Fill), text(hint).size(14)].spacing(16).align_y(iced::Center))
                            .width(Fill).padding([10, 12]).keyboard_enabled(false).selected(selected)
                            .style(move |theme, status| flat_button(theme, status, selected));
                        items = items.push(if index == 6 { item.on_press(RegisteredButton(Command::Support)) } else if index==7 {item.on_press(RegisteredButton(Command::CheckUpdates))} else { item.on_press(legacy_menu_action(index)) });
                    }
                    if let Some(feedback) = &self.app_feedback { items = items.push(container(text(feedback).size(14)).padding([6, 12])); }
                    container(scrollable(items).id("app-dialog")).max_height((size.height - 80.0).max(120.0)).into()
                } else if self.app_dialog == Some(AppDialog::Support) {
                    let selected = self.support_selected;
                    let mut body = column![
                        text("Purchase CleanSlate").size(24),
                        text("Free and open source").size(18),
                        text("Every feature is free. An optional purchase supports development, testing and maintenance."),
                        text("Purchases cover today’s version. Roadmap plans can change.").size(14),
                    ].spacing(14);
                    for (index, label, command) in [(1, "Purchase on Ko-fi · choose an amount", Command::Purchase), (2, "Support on GitHub Sponsors · one-time or monthly", Command::Sponsor), (3, "View roadmap", Command::Roadmap)] {
                        body = body.push(button(text(format!("{}{}", if selected == index { "› " } else { "" }, label))).width(Fill).keyboard_enabled(false).selected(selected == index).style(secondary_button).on_press(RegisteredButton(command)));
                    }
                    body = body.push(text("Your browser handles payment. CleanSlate never sees payment details.").size(14))
                        .push(iced::widget::checkbox(self.hide_support_intro).label(if selected == 4 { "› Don't show again" } else { "Don't show again" }).on_toggle(Message::HideSupportIntro));
                    if let Some(feedback) = &self.app_feedback { body = body.push(text(feedback).size(14)); }
                    column![scrollable(body).id("app-dialog").height((size.height - 220.0).clamp(140.0, 560.0)), button(if selected == 0 { "› Continue    Esc" } else { "Continue    Esc" }).keyboard_enabled(false).selected(selected == 0).style(primary_button).on_press(LegacyButton::CloseHelp)].spacing(16).into()
                } else {
                    let about = self.app_dialog == Some(AppDialog::About);
                    let mut body = column![text(if about { "About CleanSlate" } else { "Settings" }).size(24)].spacing(14).width(Fill).padding([0, 12]);
                    if about {
                        body = body.push(text(self.version_details.clone().unwrap_or_else(|| version_info(env!("CARGO_PKG_VERSION"), None, std::env::consts::OS, std::env::consts::ARCH))))
                            .push(text("License: MIT · Copyright © 2026 CleanSlate contributors"))
                            .push(text("CleanSlate is a local, non-destructive podcast automixer."))
                            .push(button(if self.about_selected == 2 { "› Purchase CleanSlate · optional one-time payment" } else { "Purchase CleanSlate · optional one-time payment" }).keyboard_enabled(false).on_press(RegisteredButton(Command::Support)))
                            .push(text("Credits & references").size(18))
                            .push(text("Interface: Iced. Audio playback: Rodio. Decoding: Symphonia and bwavfile. Resampling: Rubato. Ownership models: Linfa, nalgebra and ndarray. Serialization: Serde. Integrity: SHA-2."))
                            .push(text("Speech detection: embedded Silero VAD, used through ONNX Runtime (ort). Silero VAD and ONNX Runtime carry MIT licenses. Bundled runtime notices and each component's licenses remain authoritative; CleanSlate's MIT license does not relicense dependencies."))
                            .push(text("See the distribution's THIRD-PARTY-NOTICES.txt and licenses directory. Model references and runtime notices are recorded in docs/licenses/embedded-model-runtime.txt in the repository."))
                            .push(text("Outline icons: Lucide Icons and Contributors; ISC, with MIT notices for Feather-derived icons."))
                            .push(text(include_str!("../assets/lucide/LICENSE")).size(12))
                            .push(text(include_str!("../LICENSE")).size(12));
                    } else {
                        let mut themes = row![].spacing(4);
                        for (index, appearance, label) in [(0, Appearance::Dark, "Dark"), (1, Appearance::Light, "Light")] {
                            let label = match (self.settings_selected == index, appearance) {
                                (true, Appearance::Dark) => "› Dark",
                                (true, Appearance::Light) => "› Light",
                                _ => label,
                            };
                            themes = themes.push(segment(label, self.appearance == appearance).keyboard_enabled(false).on_press(LegacyButton::Appearance(appearance)));
                        }
                        body = body.push(text("Appearance").size(18)).push(themes);
                        if let Some(error) = &self.appearance_error { body = body.push(text(error).color(self.appearance.colors().error)); }
                        body = body.push(text("Timeline").size(18))
                            .push(iced::widget::checkbox(self.unlock_playhead_when_zooming)
                                .label(if self.settings_selected == 2 { "› Unlock playhead when zooming" } else { "Unlock playhead when zooming" })
                                .on_toggle(Message::UnlockOnZoom));
                        body = body.push(text("Keyboard shortcuts").size(18))
                            .push(text("Change a shortcut, then press Enter to apply or Esc to cancel.").size(14))
                            .push(button(if self.settings_selected == 3 { "› Restore all defaults" } else { "Restore all defaults" }).style(secondary_button).on_press(LegacyButton::RestoreAllShortcuts));
                        if let Some((command, proposed)) = &self.shortcut_capture {
                            body = body.push(text(format!("Changing {} · {}", self.command_name(*command), proposed.as_ref().map_or_else(|| "Press a key…".into(), Binding::label))))
                                .push(button("Apply").on_press_maybe(proposed.as_ref().filter(|binding| self.shortcuts.validate(*command, Some(binding)).is_ok()).map(|_| LegacyButton::ApplyShortcut)));
                        }
                        for (index, definition) in DEFINITIONS.iter().enumerate() {
                            let command = definition.command;
                            let selected = self.settings_selected;
                            let item = row![
                                column![text(self.command_name(command)).size(15),
                                    text(definition.context.name()).size(13).color(self.appearance.colors().muted)].spacing(3).width(Fill),
                                container(text(self.shortcuts.hint(command)).size(14)).padding([4,8]).style(editor_panel),
                                button(if selected == 4 + index * 3 { "› Change" } else { "Change" }).style(secondary_button).on_press(LegacyButton::CaptureShortcut(command)),
                                button(if selected == 5 + index * 3 { "› Restore" } else { "Restore" }).style(quiet_button).on_press(LegacyButton::RestoreShortcut(command)),
                                button(text(format!("{}{}", if selected == 6 + index * 3 { "› " } else { "" }, if command == Command::SaveProject { "Remove extra" } else { "Unbind" }))).style(quiet_button).on_press(LegacyButton::UnbindShortcut(command)),
                            ].spacing(8).align_y(iced::Center);
                            body = body.push(item);
                        }
                    }
                    let mut actions = row![].spacing(12);
                    if about { actions = actions.push(button(if self.about_selected == 0 { "› Copy version info" } else { "Copy version info" }).on_press_maybe(self.copy_request.is_none().then_some(LegacyButton::CopyVersion))); }
                    actions = actions.push(button(if (about && self.about_selected == 1) || (!about && self.settings_selected == 4 + DEFINITIONS.len() * 3) { "› Close    Esc" } else { "Close    Esc" }).on_press(LegacyButton::CloseHelp));
                    let mut panel = column![scrollable(body).id("app-dialog").width(Fill).height((size.height - 220.0).clamp(140.0, 560.0)), actions].spacing(16).width(Fill);
                    if let Some(feedback) = &self.app_feedback { panel = panel.push(text(feedback).size(14)); }
                    panel.into()
                };
                let panel = container(crate::gui_controls::focus_scope(content, false)).padding(if self.menu_open { 12 } else { 24 }).width(Fill).max_width(if self.menu_open { 420 } else { 720 }).style(container::rounded_box);
                if self.menu_open {
                    stack![
                        self.workspace(compact_workspace(size.width), size.height, size.width),
                        opaque(mouse_area(container(Space::new()).width(Fill).height(Fill).style(|theme| container::Style { background: Some(colors(theme).scrim.into()), ..Default::default() })).on_press(Message::CloseHelp)),
                        container(opaque(panel)).padding([62,16]).align_right(Fill).align_top(Fill),
                    ].into()
                } else {
                    stack![self.workspace(compact_workspace(size.width), size.height, size.width), opaque(container(panel).center_x(Fill).center_y(Fill).style(|theme| container::Style { background: Some(colors(theme).scrim.into()), ..Default::default() }))].into()
                }
            }).into();
        }
        if self.help_open || self.shortcuts_open {
            return responsive(|size| {
                let content = if self.shortcuts_open {
                    self.shortcut_reference()
                } else {
                    column![
                        text("Help").size(24),
                        text("↑ ↓  Navigate     Enter  Open     Esc  Close").size(14),
                        self.shortcut_control(
                            Command::Reference,
                            button(text(format!(
                                "{}Keyboard shortcuts    {}",
                                if self.help_close_selected { "" } else { "› " },
                                self.shortcuts.hint(Command::Reference)
                            )))
                            .on_press(LegacyButton::KeyboardShortcuts)
                        ),
                        button(if self.help_close_selected {
                            "› Close"
                        } else {
                            "Close"
                        })
                        .on_press(LegacyButton::CloseHelp)
                    ]
                    .spacing(16)
                    .into()
                };
                stack![
                    self.workspace(compact_workspace(size.width), size.height, size.width),
                    opaque(
                        container(
                            container(
                                scrollable(crate::gui_controls::focus_scope(content, false))
                                    .id("shortcut-reference")
                                    .width(Fill)
                                    .height(
                                        (size.height - 120.0).clamp(
                                            160.0,
                                            if self.help_open { 180.0 } else { 620.0 }
                                        )
                                    )
                            )
                            .padding(24)
                            .width(Fill)
                            .max_width(if self.help_open { 460 } else { 760 })
                            .style(container::rounded_box)
                        )
                        .center_x(Fill)
                        .center_y(Fill)
                        .style(|theme| container::Style {
                            background: Some(colors(theme).scrim.into()),
                            ..Default::default()
                        })
                    )
                ]
                .into()
            })
            .into();
        }
        if let Some(dialog) = &self.export.dialog {
            return stack![
                responsive(|size| self.workspace(
                    compact_workspace(size.width),
                    size.height,
                    size.width
                )),
                opaque(
                    container(
                        container(scrollable(self.export_settings_view(dialog)))
                            .padding(24)
                            .max_width(680)
                            .style(container::rounded_box)
                    )
                    .center_x(Fill)
                    .center_y(Fill)
                    .style(|theme| container::Style {
                        background: Some(colors(theme).scrim.into()),
                        ..Default::default()
                    })
                ),
            ]
            .into();
        }
        if self.import_dialog {
            return responsive(|size| {
                stack![
                    self.workspace(compact_workspace(size.width), size.height, size.width),
                    opaque(
                        container(
                            self.import_settings_view((size.height - 48.0).clamp(160.0, 600.0))
                        )
                        .padding(24)
                        .center_x(Fill)
                        .center_y(Fill)
                        .style(|theme| container::Style {
                            background: Some(colors(theme).scrim.into()),
                            ..Default::default()
                        })
                    )
                ]
                .into()
            })
            .into();
        }
        responsive(|size| {
            let count = self
                .project
                .as_ref()
                .map_or(0, |project| project.sources.len());
            self.workspace(
                compact_workspace(size.width) && count <= 3,
                size.height,
                size.width,
            )
        })
        .into()
    }

    fn import_settings_view(&self, height: f32) -> Element<'_, Message> {
        let selected = self
            .imports
            .selected_channels(self.project.as_ref())
            .count();
        let mut choices = column![].spacing(10);
        if !self.imports.choices.is_empty() {
            let available = crate::import_session::MAX_TRACKS
                .saturating_sub(self.imports.reserved_track_count(self.project.as_ref()));
            if selected > available {
                choices = choices.push(
                    text(format!("Select up to {available} tracks"))
                        .size(14)
                        .color(self.appearance.colors().warning),
                );
            }
        }
        let mut previous = None;
        for (index, choice) in self.imports.choices.iter().enumerate() {
            if previous != Some(&choice.source.path) {
                choices = choices.push(hinted(
                    text(
                        choice
                            .source
                            .path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    )
                    .size(16),
                    choice.source.path.display().to_string(),
                ));
                previous = Some(&choice.source.path);
            }
            let channel = choice
                .source
                .channel
                .map_or_else(|| "Mono".into(), |ch| format!("Ch {}", ch + 1));
            choices = choices.push(
                container(
                    row![
                        iced::widget::checkbox(choice.selected)
                            .on_toggle(move |selected| Message::ImportChannel(index, selected)),
                        text("●").color(self.appearance.colors().track(index)),
                        text_input("Track name", choice.source.name.as_deref().unwrap_or(""))
                            .on_input(move |name| Message::ImportChannelName(index, name))
                            .width(Fill),
                        text(channel).size(14).width(60),
                    ]
                    .spacing(12)
                    .align_y(iced::Center),
                )
                .padding(10)
                .style(editor_panel),
            );
        }
        if self.imports.choices.is_empty() && self.imports.is_busy() {
            choices = choices.push(text(
                self.imports
                    .loading()
                    .map_or("Inspecting source tracks…", |loading| loading.stage),
            ));
            for (index, path) in self
                .imports
                .loading_paths(self.project.as_ref())
                .iter()
                .enumerate()
            {
                choices = choices.push(text(format!("Track {}: {}", index + 1, path.display())));
                if let Some(loading) = self.imports.loading()
                    && let Some(cache) = loading.waveforms.get(index)
                {
                    choices = choices.push(
                        canvas(
                            TimelineCanvas::waveform(
                                cache,
                                &loading.timeline,
                                Message::Timeline,
                                None,
                                false,
                            )
                            .with_display(self.waveform_display)
                            .with_revision(self.waveform_revision),
                        )
                        .width(Fill)
                        .height(56),
                    );
                }
            }
        }
        for message in &self.messages {
            choices = choices.push(text(message));
        }
        let committing = self
            .imports
            .loading()
            .is_some_and(|loading| loading.committing);
        let mut actions = row![
            Space::new().width(Fill),
            button(if committing { "Finishing…" } else { "Cancel" })
                .style(quiet_button)
                .on_press_maybe((!committing).then_some(LegacyButton::CancelChannels))
        ]
        .spacing(12);
        if !self.imports.choices.is_empty() {
            actions = actions.push(
                button("Import")
                    .style(primary_button)
                    .on_press_maybe((selected > 0).then_some(LegacyButton::ConfirmChannels)),
            );
        }
        container(
            column![
                text(if self.imports.choices.is_empty() {
                    "Preparing tracks".into()
                } else if selected == 1 {
                    "Import 1 track".into()
                } else {
                    format!("Import {selected} tracks")
                })
                .size(24),
                scrollable(choices).height(Fill),
                actions
            ]
            .spacing(12),
        )
        .padding(24)
        .width(Fill)
        .max_width(680)
        .height(height)
        .style(container::rounded_box)
        .into()
    }

    fn import_display_rows(&self) -> Vec<ImportDisplayRow> {
        let mut rows = vec![];
        if let Some(project) = &self.project {
            for (index, source) in project.sources.iter().enumerate() {
                if !self
                    .imports
                    .jobs()
                    .iter()
                    .any(|job| job.track_ids.contains(&source.track_id))
                {
                    rows.push((Some(index), None));
                }
            }
        }
        for (job_index, job) in self.imports.jobs().iter().enumerate() {
            for channel in 0..job.sources.len() {
                if job.accepted {
                    if let Some(index) = self.project.as_ref().and_then(|p| {
                        p.sources
                            .iter()
                            .position(|s| s.track_id == job.track_ids[channel])
                    }) {
                        rows.push((Some(index), None));
                    }
                } else {
                    rows.push((None, Some((job_index, channel))));
                }
            }
        }
        rows
    }

    fn export_source_order(&self) -> Vec<usize> {
        self.import_display_rows()
            .into_iter()
            .filter_map(|(accepted, _)| accepted)
            .collect()
    }

    fn workspace_status(&self) -> String {
        if self.imports.is_busy() {
            let queued = self
                .imports
                .jobs()
                .iter()
                .filter(|job| !job.accepted && job.error.is_none() && job.events.is_none())
                .count();
            let stage = self
                .imports
                .jobs()
                .iter()
                .find(|job| job.events.is_some())
                .map_or("Inspecting source metadata", |job| job.status.as_str());
            return format!(
                "{} accepted · {} pending · {queued} queued · {stage}",
                self.project.as_ref().map_or(0, |p| p.sources.len()),
                self.imports
                    .jobs()
                    .iter()
                    .filter(|j| !j.accepted)
                    .map(|j| j.sources.len())
                    .sum::<usize>()
            );
        }
        if self.project.is_none() {
            return "Import tracks to begin".into();
        }
        if self.analysis.running().is_some() {
            return "Analyzing".into();
        }
        if !self.readiness.missing_speakers.is_empty() || !self.readiness.room_tone {
            return "Add speaker and room-tone examples".into();
        }
        if self.analysis.result.is_some() {
            if !self.readiness.analysis_matches {
                return "Analysis needs updating".into();
            }
            return String::new();
        }
        "Examples ready · run Analyze".into()
    }

    fn next_action(&self) -> String {
        let Some(project) = &self.project else {
            return "Open a project or import speaker tracks, including multichannel WAVs.".into();
        };
        if self.analysis.running().is_some() {
            return "Analyzing. Original playback remains available.".into();
        }
        if !project.pending_source_reviews().is_empty()
            || project.sources.iter().any(|source| !source.available)
        {
            return "Review source files below before Analyze or Export.".into();
        }
        if let Some(progress) = crate::example_status::progress(
            project.sources.len(),
            &self.readiness.missing_speakers,
            self.readiness.room_tone,
            self.analysis.auto_update(),
        ) {
            return progress;
        }
        if project.require_alignment().is_err() {
            return "Confirm synchronized recording starts below before Analyze.".into();
        }
        if self.analysis.stale || self.analysis.result.is_none() {
            if !self.analysis.rejected_examples().is_empty() {
                return "Fix the examples marked on the tracks.".into();
            }
            return if self.analysis.auto_update() && self.analysis.error.is_none() {
                "Analysis runs automatically."
            } else {
                "Run Analyze to apply your saved examples."
            }
            .into();
        }
        "Audition Processed or Removed, then export.".into()
    }

    fn analysis_is_next_action(&self) -> bool {
        self.analysis.running().is_none()
            && !self.imports.is_busy()
            && (self.analysis.stale || self.analysis.result.is_none())
            && self.readiness.missing_speakers.is_empty()
            && self.readiness.room_tone
            && self.project.as_ref().is_some_and(|project| {
                project.require_alignment().is_ok()
                    && project.pending_source_reviews().is_empty()
                    && project.sources.iter().all(|source| source.available)
            })
    }

    /// Whether a speaker (or room tone, `None`) has a usable example, and the way to it.
    fn example_chip(&self, speaker: Option<SpeakerId>) -> Element<'_, Message> {
        let Some(project) = &self.project else {
            return Space::new().into();
        };
        let status =
            crate::example_status::example_status(project, speaker, self.analysis.example_report());
        let count = format!(
            "{} example{}",
            status.count,
            if status.count == 1 { "" } else { "s" }
        );
        let detail = format!("{count} · {:.1} s", status.seconds);
        // One track has nobody else to exclude, so its example is plain speech.
        let single = project.sources.len() == 1;
        let (label, hint, message, failed) = match status.state {
            ExampleState::Needed => (
                match speaker {
                    Some(_) if single => "+ Mark speech",
                    Some(_) => "+ Mark a solo moment",
                    None => "+ Room tone",
                }
                .into(),
                match speaker {
                    Some(_) if single => "Mark about 2 seconds of clear speech.",
                    Some(_) => "Mark about 2 seconds where only this speaker talks.",
                    None => "Mark a quiet moment where nobody talks.",
                }
                .into(),
                LegacyButton::MarkExample(speaker),
                false,
            ),
            ExampleState::Saved(id) => (
                if speaker.is_some() {
                    count
                } else {
                    "Room tone".into()
                },
                detail,
                LegacyButton::ShowExample(id),
                false,
            ),
            ExampleState::Usable(id) => (
                if speaker.is_some() {
                    format!("✓ {count}")
                } else {
                    "✓ Room tone".into()
                },
                detail,
                LegacyButton::ShowExample(id),
                false,
            ),
            ExampleState::Failed { id, reason } => (
                if speaker.is_some() {
                    "⚠ Fix example".into()
                } else {
                    "⚠ Fix room tone".into()
                },
                reason,
                LegacyButton::ShowExample(id),
                true,
            ),
        };
        let mut content = text(label).size(13);
        if failed {
            content = content.color(self.appearance.colors().error);
        }
        let chip: Element<'_, Message> = iced::widget::tooltip(
            button(content)
                .padding([3, 10])
                .style(secondary_button)
                .on_press(message),
            container(text(hint).size(13))
                .padding(8)
                .max_width(360)
                .style(editor_panel),
            iced::widget::tooltip::Position::Bottom,
        )
        .into();
        let Some(range) = self.suggestion(speaker) else {
            return chip;
        };
        let action = |action| LegacyButton::Suggestion(speaker, action);
        row![
            chip,
            text(format!("Suggested {}", example_time(range.start)))
                .size(13)
                .color(self.appearance.colors().muted),
            hinted(
                inspector_icon(ToolbarIcon::Play).on_press(action(SuggestionAction::Play)),
                format!(
                    "Play the suggested moment · {}–{}",
                    example_time(range.start),
                    example_time(range.end)
                )
            ),
            hinted(
                button(text("Accept").size(13))
                    .padding([3, 10])
                    .style(secondary_button)
                    .on_press(action(SuggestionAction::Accept)),
                "Save this moment as the example. You can still resize, undo or delete it."
            ),
            hinted(
                button(text("Dismiss").size(13))
                    .padding([3, 10])
                    .style(quiet_button)
                    .on_press(action(SuggestionAction::Dismiss)),
                "Hide this suggestion and mark the example yourself."
            ),
        ]
        .spacing(6)
        .align_y(iced::Center)
        .into()
    }

    /// One line above the tracks while analysis works; nothing otherwise.
    fn analysis_bar(&self) -> Element<'_, Message> {
        let muted = self.appearance.colors().muted;
        if let Some(run) = self.analysis.running() {
            let seconds = run.elapsed().as_secs();
            let title = if self.analysis.preview.is_some() {
                "Updating analysis"
            } else {
                "Analyzing"
            };
            row![
                text(format!("{title} · {}", run.stage()))
                    .size(13)
                    .width(Fill),
                text(format!("{}:{:02}", seconds / 60, seconds % 60))
                    .size(13)
                    .color(muted),
                button(text("Cancel analysis").size(13))
                    .padding([2, 8])
                    .style(secondary_button)
                    .on_press(LegacyButton::CancelAnalysis),
            ]
            .spacing(10)
            .align_y(iced::Center)
            .into()
        } else if let Some(stage) = self.analysis.preparation_stage() {
            text(format!("Getting ready to analyze · {stage}"))
                .size(13)
                .color(muted)
                .into()
        } else {
            Space::new().into()
        }
    }

    fn calibration_controls(&self) -> Element<'_, Message> {
        let Some(project) = &self.project else {
            return column![].into();
        };
        let count = project.reference_labels().len();
        let arrow = if self.calibration_timing {
            "▾"
        } else {
            "▸"
        };
        let analyze: Element<'_, Message> =
            if self.analysis.result.is_some() && !self.analysis_is_next_action() {
                hinted(
                    inspector_icon(ToolbarIcon::Refresh).on_press(LegacyButton::AnalyzeReferences),
                    "Re-analyze",
                )
            } else {
                button(if self.analysis.result.is_some() {
                    "Re-analyze"
                } else {
                    "Analyze"
                })
                .style(if self.analysis_is_next_action() {
                    primary_button
                } else {
                    inspector_button
                })
                .on_press(LegacyButton::AnalyzeReferences)
                .into()
            };
        let mut controls = column![
            row![
                hinted(
                    button(text(format!("{arrow}  Examples  ·  {count}")).size(15))
                        .style(quiet_button)
                        .on_press(LegacyButton::CalibrationTiming(!self.calibration_timing)),
                    "Drag the ends to resize an example. Right-click to change speakers or delete."
                ),
                Space::new().width(Fill),
                self.shortcut_control(
                    Command::UndoLabels,
                    inspector_icon(ToolbarIcon::Undo).on_press(LegacyButton::UndoReferences)
                ),
                self.shortcut_control(
                    Command::RedoLabels,
                    inspector_icon(ToolbarIcon::Redo).on_press(LegacyButton::RedoReferences)
                ),
            ]
            .spacing(4)
            .align_y(iced::Center),
            row![
                iced::widget::checkbox(self.analysis.auto_update())
                    .label("Auto-update")
                    .on_toggle(Message::AutoUpdate)
                    .size(16)
                    .text_size(14),
                Space::new().width(Fill),
                analyze,
            ]
            .align_y(iced::Center),
        ]
        .spacing(6);
        if let Some(health) = self.calibration_health() {
            controls = controls.push(
                text(health.summary())
                    .size(13)
                    .color(self.appearance.colors().muted),
            );
            if !health.uncertain_spots.is_empty() {
                controls = controls.push(
                    self.action_control(
                        Command::UncertainSpot,
                        button(text("Next uncertain spot").size(13))
                            .padding([3, 10])
                            .style(secondary_button),
                    ),
                );
            }
        }
        if let Some(notice) = project.calibration_notice()
            && (!project.pending_source_reviews().is_empty() || !self.readiness.analysis_matches)
        {
            controls = controls.push(text(notice));
        }
        if let Some(error) = &self.calibration_error {
            controls = controls.push(
                text(format!("Example not saved: {error}")).color(self.appearance.colors().error),
            );
        }
        let mut examples = column![].spacing(8);
        if self.calibration_timing {
            if project.reference_labels().is_empty() {
                examples = examples.push(
                    text("No examples yet. Drag across a waveform and choose who is talking.")
                        .size(14),
                );
            }
            for label in project.reference_labels() {
                let failed = self.analysis.rejected_examples().contains(&label.id);
                let palette = self.appearance.colors();
                let duration =
                    (label.range.end - label.range.start) as f64 / TICKS_PER_SECOND as f64;
                let mut item = column![
                    row![
                        column![
                            text(example_speakers(label)).size(14),
                            text(format!(
                                "{}  ·  {duration:.2} s",
                                example_time(label.range.start)
                            ))
                            .size(13)
                            .color(palette.muted),
                        ]
                        .spacing(2)
                        .width(Fill),
                        hinted(
                            inspector_icon(ToolbarIcon::Play)
                                .on_press(LegacyButton::PlayExample(label.id)),
                            "Play example"
                        ),
                        hinted(
                            inspector_icon(ToolbarIcon::Locate)
                                .on_press(LegacyButton::ShowExample(label.id)),
                            format!(
                                "Show on timeline · {}–{}",
                                example_time(label.range.start),
                                example_time(label.range.end)
                            )
                        ),
                        hinted(
                            inspector_icon(ToolbarIcon::Delete)
                                .on_press(LegacyButton::RemoveReference(label.id)),
                            "Delete example"
                        ),
                    ]
                    .spacing(3)
                    .align_y(iced::Center)
                ]
                .spacing(4);
                if failed {
                    let reason = self
                        .analysis
                        .example_report()
                        .and_then(|report| crate::example_status::reason(report, label.id))
                        .unwrap_or_else(|| "Needs fixing".into());
                    item = item.push(text(reason).size(13).color(palette.error));
                }
                examples = examples.push(container(item).padding([4, 6]).width(Fill));
            }
        }
        controls = controls.push(crate::gui_disclosure::reveal(
            container(scrollable(examples).id("speaker-examples")).max_height(220),
            self.calibration_timing,
        ));
        controls.into()
    }

    fn source_controls(&self) -> Element<'_, Message> {
        let Some(project) = &self.project else {
            return column![].into();
        };
        let mut controls = column![
            text("Sources").size(16),
            text(project.save_destination().map_or_else(
                || "Project has not been saved to a chosen location.".into(),
                |path| format!("Project: {}{}", path.display(), if project.has_unsaved_changes() { " · Unsaved changes" } else { " · Saved" }),
            )).size(12),
            text(format!("Local recovery: {}", project.path().display())).size(12),
            button("Copy project path").style(secondary_button).on_press(LegacyButton::CopyProjectPath),
            text("Original audio is read only. Keep its card or drive connected until processing finishes.").size(12),
            button("Recheck source files")
                .style(secondary_button)
                .on_press(LegacyButton::Validate),
        ]
        .spacing(8);
        if let Err(error) = project.require_alignment() {
            controls = controls
                .push(
                    text("Before Analyze: confirm the tracks share the same recording start.")
                        .size(14),
                )
                .push(
                    iced::widget::checkbox(project.supplied_alignment())
                        .label("Tracks are synchronized")
                        .on_toggle(Message::SuppliedAlignment),
                )
                .push(text(error.to_string()).size(14));
        }
        for (index, source) in project.sources.iter().enumerate() {
            let mut source_controls =
                column![text(format!("Speaker {} source", source.speaker_id.0)).size(14)]
                    .spacing(4);
            if !source.available {
                source_controls = source_controls.push(
                    button("Relink source")
                        .style(primary_button)
                        .on_press(LegacyButton::Relink(index)),
                );
            }
            if project.pending_source_reviews().contains(&source.track_id) {
                source_controls = source_controls.push(
                    button("Accept source changes")
                        .style(primary_button)
                        .on_press(LegacyButton::RebindSource(index)),
                );
            }
            if !source.available || project.pending_source_reviews().contains(&source.track_id) {
                controls = controls.push(source_controls);
            }
        }
        controls.into()
    }

    fn export_controls(&self) -> Element<'_, Message> {
        let mut controls = column![].spacing(8);
        if let Some(percent) = self.export.render_progress() {
            controls = controls
                .push(row![
                    text("Preparing WAV files").width(Fill),
                    text(format!("{percent}%"))
                ])
                .push(progress_bar(0.0..=100.0, f32::from(percent)).girth(6))
                .push(
                    button("Cancel export")
                        .style(secondary_button)
                        .on_press(LegacyButton::Cancel),
                );
        } else {
            let available = self.export_available();
            controls = controls.push(
                button(text("Export WAV files").size(16).center())
                    .height(40)
                    .padding([10, 12])
                    .width(Fill)
                    .style(if available {
                        primary_button
                    } else {
                        inspector_button
                    })
                    .on_press_maybe(available.then_some(LegacyButton::Export)),
            );
        }
        if self.export.is_saving() {
            controls = controls.push(text("Checking and saving…")).push(
                button("Cancel saving")
                    .style(secondary_button)
                    .on_press(LegacyButton::Cancel),
            );
        }
        if let Some(outcome) = &self.export.outcome {
            let (heading, detail, color) = match outcome {
                Ok(destination) => (
                    "Export complete",
                    destination.display().to_string(),
                    self.appearance.colors().success,
                ),
                Err(error) => (
                    "Export not completed",
                    format!("{error}\nChoose another destination or try exporting again."),
                    self.appearance.colors().error,
                ),
            };
            controls = controls.push(
                container(
                    column![
                        text(heading).size(18).color(color),
                        text(detail).size(14).wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(6),
                )
                .padding(12)
                .width(Fill)
                .style(move |theme| container::Style {
                    background: Some(colors(theme).panel.into()),
                    border: iced::Border {
                        color,
                        width: 1.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }
        if let Some(error) = &self.export.error {
            controls = controls.push(
                container(scrollable(
                    text(format!("Export blocked: {error}"))
                        .size(14)
                        .color(self.appearance.colors().error),
                ))
                .max_height(100),
            );
        }
        controls.into()
    }

    fn export_settings_view<'a>(&'a self, dialog: &'a ExportDialog) -> Element<'a, Message> {
        let Some(project) = &self.project else {
            return iced::widget::space().into();
        };
        let mut content = column![
            text("Export audio").size(24),
            text(format!(
                "{} tracks  ·  Original sample rates",
                project.sources.len()
            ))
            .size(14)
            .color(self.appearance.colors().muted)
        ]
        .spacing(14);
        let mut tracks = column![].spacing(6);
        for (i, index) in self.export_source_order().into_iter().enumerate() {
            let source = &project.sources[index];
            tracks = tracks.push(
                row![
                    text(format!("{:02}", i + 1))
                        .size(14)
                        .color(self.appearance.colors().track(index)),
                    text(source.display_name()).size(15).width(Fill),
                    hinted(
                        text(format!("{} Hz", source.metadata.grid.sample_rate)).size(14),
                        format!("{} frames", source.metadata.grid.frame_count)
                    )
                ]
                .align_y(iced::Center)
                .spacing(12),
            );
        }
        content = content.push(
            container(tracks)
                .padding(12)
                .width(Fill)
                .style(editor_panel),
        );
        let compatible_grid = project.sources.first().is_some_and(|first| {
            project.sources.iter().all(|s| {
                s.metadata.grid == first.metadata.grid
                    && s.metadata.timing_origin == first.metadata.timing_origin
            })
        });
        let mut layouts = row![].spacing(4);
        for (label, layout) in [
            ("Separate WAV files", crate::ExportLayout::SeparateMono),
            ("One multichannel WAV", crate::ExportLayout::Multichannel),
        ] {
            let enabled = compatible_grid || layout == crate::ExportLayout::SeparateMono;
            layouts = layouts.push(
                segment(label, dialog.settings.layout == layout)
                    .on_press_maybe(enabled.then_some(LegacyButton::ExportLayout(layout))),
            );
        }
        content = content.push(text("Layout").size(18)).push(layouts);
        if !compatible_grid {
            content = content
                .push(text("Multichannel requires matching rates, lengths and timing.").size(14));
        }
        let mut formats = row![].spacing(4);
        for (label, encoding) in [
            ("Source", crate::ExportEncoding::PreserveSource),
            ("24-bit PCM", crate::ExportEncoding::Pcm24),
            ("32-bit float", crate::ExportEncoding::Float32),
        ] {
            formats = formats.push(
                segment(label, dialog.settings.encoding == encoding)
                    .on_press(LegacyButton::ExportEncoding(encoding)),
            );
        }
        let estimate = dialog
            .settings
            .estimated_audio_bytes(project)
            .map(|bytes| format!("About {:.2} MB", bytes as f64 / 1_000_000.0))
            .unwrap_or_else(|e| e.to_string());
        content = content.push(row![text("Format").size(18), hinted(ToolbarIcon::Info.view(None),
            "Source uses 32-bit float for non-WAV and 64-bit float files. Integer output uses dither except during exact silence."),
            Space::new().width(Fill), text(estimate).size(14)].spacing(8).align_y(iced::Center)).push(formats);
        let blocker = dialog.settings.validate_layout(project).err();
        if let Some(error) = &blocker {
            content = content.push(text(error.to_string()));
        }
        content = content.push(
            button(if dialog.destination.is_some() {
                "Change folder…"
            } else {
                "Choose folder…"
            })
            .style(secondary_button)
            .on_press(LegacyButton::ExportDestination),
        );
        content = content.push(
            text(dialog.destination.as_ref().map_or_else(
                || "Files go in a new CleanSlate export folder.".into(),
                |p| p.display().to_string(),
            ))
            .size(14),
        );
        for message in &self.messages {
            content = content.push(text(message).size(14));
        }
        content
            .push(
                row![
                    Space::new().width(Fill),
                    button("Cancel")
                        .style(quiet_button)
                        .on_press(LegacyButton::CancelExportDialog),
                    button("Export WAV").style(primary_button).on_press_maybe(
                        (blocker.is_none()
                            && dialog.destination.is_some()
                            && self.export_available())
                        .then_some(LegacyButton::SubmitExport)
                    )
                ]
                .spacing(12),
            )
            .into()
    }

    fn waveform_canvas<'a>(
        &'a self,
        project: &'a Project,
        index: usize,
        cache: &'a WaveformCache,
    ) -> TimelineCanvas<'a, Message> {
        TimelineCanvas::waveform(
            cache,
            &self.timeline,
            move |event| Message::TrackTimeline(index, event),
            self.analysis
                .preview
                .as_ref()
                .map(|preview| (preview, index)),
            self.selecting_range || self.calibrating,
        )
        .with_revision(self.waveform_revision)
        .with_track(index)
        .with_display(self.waveform_display)
        .with_editing_target(self.editing_track() == Some(index))
        .with_context(move |point, time| Message::OpenTimelineMenu(index, time, point))
        .with_examples(
            project.reference_labels(),
            self.selected_example,
            self.example_draft,
            Message::Example,
        )
        .with_failed_examples(self.analysis.rejected_examples())
        .with_selection(move |start, end, point| {
            Message::CompleteTrackSelection(index, start, end, point)
        })
    }

    fn workspace(&self, compact: bool, _height: f32, width: f32) -> Element<'_, Message> {
        let ownership_stale = self.analysis.stale;
        let ownership_states = self
            .analysis
            .result
            .as_ref()
            .and_then(|analysis| analysis.temporal.states_at(self.timeline.playhead()).ok());
        let ownership_estimates = self.analysis.result.as_ref().and_then(|analysis| {
            analysis
                .ownership
                .estimates_at(self.timeline.playhead())
                .ok()
        });
        let ownership_status = match (&self.project, &self.analysis.result, &ownership_states) {
            (Some(project), Some(_), Some(states)) => {
                let speakers = project
                    .sources
                    .iter()
                    .map(|source| source.speaker_id)
                    .collect::<Vec<_>>();
                let summary = ownership_summary(&speakers, states);
                if ownership_stale {
                    format!("Stale analysis · {summary}")
                } else {
                    summary
                }
            }
            (_, Some(_), None) => "Ownership · outside analyzed audio".into(),
            _ => "Speaker activity · run Analyze to see estimates".into(),
        };
        let welcome = self.project.is_none() && self.imports.jobs().is_empty();
        let header = row![
            column![
                text(
                    self.project
                        .as_ref()
                        .and_then(|project| project
                            .save_destination()
                            .unwrap_or(project.path())
                            .file_stem())
                        .map_or_else(
                            || "Untitled project".into(),
                            |name| name.to_string_lossy().into_owned()
                        )
                )
                .size(20)
            ]
            .extend((!welcome && !self.imports.is_busy()).then(|| {
                text(self.workspace_status())
                    .size(13)
                    .color(self.appearance.colors().muted)
                    .into()
            }))
            .spacing(2)
            .width(Fill),
            self.action_control(Command::Reference, inspector_icon(ToolbarIcon::Keyboard)),
            button("Open project").style(quiet_button).on_press_maybe(
                (!self.imports.is_busy() && !self.export.is_rendering())
                    .then_some(LegacyButton::OpenProject)
            ),
        ]
        .extend(if welcome {
            Vec::new()
        } else {
            vec![
                button("Import tracks")
                    .style(quiet_button)
                    .on_press(LegacyButton::ImportStems)
                    .into(),
                button("New project")
                    .style(quiet_button)
                    .on_press_maybe(
                        self.can_start_new_project()
                            .then_some(LegacyButton::NewProject),
                    )
                    .into(),
                self.action_control(Command::SaveProject, button("Save").style(quiet_button)),
                self.action_control(
                    Command::SaveProjectAs,
                    button("Save as…").style(quiet_button),
                ),
            ]
        })
        .push(
            self.shortcut_control(
                Command::Menu,
                button("Menu")
                    .style(secondary_button)
                    .on_press(LegacyButton::Menu),
            ),
        )
        .spacing(12)
        .align_y(iced::Center);

        let mut timeline_content = column![].spacing(6).height(Fill);
        if self.imports.jobs().iter().any(|job| !job.accepted) {
            let mut banner = row![].spacing(12).align_y(iced::Center);
            if let Some(job) = self
                .imports
                .jobs()
                .iter()
                .find(|job| !job.accepted && job.events.is_some())
            {
                banner = banner.push(hinted(
                    text(job.status.split(" · ").next().unwrap_or_default()).size(15),
                    self.workspace_status(),
                ));
                if let Some(percent) = job.stage_percent {
                    banner = banner
                        .push(
                            progress_bar(0.0..=100.0, f32::from(percent))
                                .girth(6)
                                .length(Fill),
                        )
                        .push(text(format!("{percent}%")).size(14));
                } else {
                    banner = banner.push(Space::new().width(Fill));
                }
            } else {
                banner = banner.push(text("Pending tracks").width(Fill));
            }
            timeline_content = timeline_content.push(
                container(
                    banner.push(hinted(
                        button("Cancel all")
                            .style(quiet_button)
                            .on_press(LegacyButton::CancelPendingImports),
                        "Pending tracks are excluded from Save, Analyze and Export.",
                    )),
                )
                .padding([6, 12])
                .width(Fill)
                .style(editor_panel),
            );
        }
        if let Some(error) = &self.appearance_error {
            timeline_content =
                timeline_content.push(text(error).size(14).color(self.appearance.colors().error));
        }
        if self.project.is_some() || !self.imports.jobs().is_empty() {
            timeline_content = timeline_content.push(
                container(
                    canvas(
                        TimelineCanvas::ruler(
                            &self.timeline,
                            self.selecting_range || self.calibrating,
                            Message::Timeline,
                        )
                        .with_revision(self.waveform_revision),
                    )
                    .width(Fill)
                    .height(28),
                )
                .padding([0, 12]),
            );
            for (lane, (accepted, pending)) in self.import_display_rows().into_iter().enumerate() {
                if let Some((job_index, channel)) = pending {
                    let job = &self.imports.jobs()[job_index];
                    let id = job.id;
                    let mut actions = row![
                        text(job.sources[channel].display_name()).size(14),
                        Space::new().width(Fill),
                        text(if job.events.is_some() {
                            "Preparing"
                        } else if job.error.is_some() {
                            "Failed"
                        } else {
                            "Queued"
                        })
                        .size(14)
                    ]
                    .spacing(8);
                    if job.error.is_some() {
                        actions = actions.push(
                            button("Retry")
                                .style(primary_button)
                                .on_press(LegacyButton::RetryImport(id)),
                        );
                    }
                    actions = actions.push(
                        button(if job.error.is_some() {
                            "Remove"
                        } else {
                            "Cancel"
                        })
                        .style(secondary_button)
                        .on_press(LegacyButton::RemoveImport(id)),
                    );
                    let mut content = column![actions].spacing(6);
                    if let Some(error) = &job.error {
                        content = content
                            .push(text(error).size(14).color(self.appearance.colors().error));
                    }
                    content = content.push(
                        canvas(
                            TimelineCanvas::waveform(
                                &job.waveforms[channel],
                                &self.timeline,
                                Message::Timeline,
                                None,
                                false,
                            )
                            .with_track(lane)
                            .with_display(self.waveform_display)
                            .with_revision(self.waveform_revision),
                        )
                        .width(Fill)
                        .height(Fill),
                    );
                    timeline_content = timeline_content.push(
                        container(content)
                            .padding(4)
                            .height(Length::FillPortion(1))
                            .width(Fill)
                            .style(editor_panel),
                    );
                    continue;
                }
                let (Some(project), Some(index)) = (&self.project, accepted) else {
                    continue;
                };
                let Some(source) = project.sources.get(index) else {
                    continue;
                };
                let filename = source.display_name();
                let mut short_name = filename.chars().take(24).collect::<String>();
                if filename.chars().count() > 24 {
                    short_name.push('…');
                }
                let title: Element<'_, Message> = if let Some((editing, name)) =
                    &self.track_name_draft
                    && *editing == index
                {
                    let mut editor = column![
                        row![
                            text_input("Track name", name)
                                .id("track-name")
                                .size(14)
                                .padding([4, 6])
                                .on_input(Message::TrackName)
                                .on_submit(Message::SaveTrackName)
                                .width(280),
                            button(text("Save").size(14))
                                .style(primary_button)
                                .on_press(LegacyButton::SaveTrackName),
                            button(text("Cancel").size(14))
                                .style(secondary_button)
                                .on_press(LegacyButton::CancelTrackName),
                        ]
                        .spacing(8)
                        .align_y(iced::Center)
                    ]
                    .spacing(4);
                    if !self.messages.is_empty() {
                        editor = editor.push(
                            text(self.messages.join("\n"))
                                .size(13)
                                .color(self.appearance.colors().error),
                        );
                    }
                    editor.into()
                } else {
                    iced::widget::tooltip(
                        button(
                            text(short_name)
                                .size(16)
                                .font(iced::Font {
                                    weight: iced::font::Weight::Semibold,
                                    ..iced::Font::DEFAULT
                                })
                                .color(self.appearance.colors().text),
                        )
                        .style(button::text)
                        .padding([3, 6])
                        .on_press(LegacyButton::EditTrackName(index)),
                        text(format!("Click to rename · {}", source.path.display())).size(14),
                        iced::widget::tooltip::Position::Bottom,
                    )
                    .into()
                };
                let palette = self.appearance.colors();
                let badge = container(
                    text(format!("{:02}", source.speaker_id.0))
                        .size(14)
                        .color(palette.surface),
                )
                .padding([3, 7])
                .style(move |_| container::Style {
                    background: Some(palette.track(index).into()),
                    border: iced::border::rounded(6),
                    ..Default::default()
                });
                let mut header = row![
                    badge,
                    title,
                    button(
                        text(if self.audition.is_soloed(index) {
                            "Solo · on"
                        } else {
                            "Solo"
                        })
                        .size(14)
                    )
                    .style(if self.audition.is_soloed(index) {
                        selected_button
                    } else {
                        secondary_button
                    })
                    .selected(self.audition.is_soloed(index))
                    .on_press(LegacyButton::SoloTrack(index)),
                    self.example_chip(Some(source.speaker_id)),
                    text(if self.editing_track() == Some(index) {
                        "Editing"
                    } else {
                        ""
                    })
                    .size(12)
                    .color(self.appearance.colors().muted),
                    Space::new().width(Fill),
                ]
                .spacing(8)
                .align_y(iced::Center);
                if !source.available {
                    header = header.push(text("Missing source").size(14));
                }
                if project.pending_source_reviews().contains(&source.track_id) {
                    header = header.push(text("Review source").size(14));
                }
                let mut moving_meter: Option<Element<'_, Message>> = None;
                if let Some(estimates) = &ownership_estimates
                    && let Some(estimate) = estimates
                        .iter()
                        .find(|estimate| estimate.track == source.track_id)
                {
                    let state = self.analysis.result.as_ref().and_then(|analysis| {
                        let index = analysis
                            .temporal
                            .tracks
                            .iter()
                            .position(|track| *track == source.track_id)?;
                        ownership_states.as_ref()?.get(index).copied()
                    });
                    let (label, color) = match state {
                        Some(crate::TemporalTrackState::Owned) => {
                            ("Active", self.appearance.colors().success)
                        }
                        Some(crate::TemporalTrackState::Absent) => {
                            ("Inactive", self.appearance.colors().muted)
                        }
                        _ => ("Uncertain", self.appearance.colors().warning),
                    };
                    let meter_label = format!(
                        "{}{label} · {}",
                        if ownership_stale { "Stale · " } else { "" },
                        estimate
                            .probability
                            .map_or_else(|| "unresolved".into(), |p| format!("{:.0}%", p * 100.0))
                    );
                    let probability = estimate.probability.unwrap_or(0.0);
                    let meter = move || {
                        column![
                            text(meter_label.clone()).size(14),
                            progress_bar(0.0..=1.0, probability)
                                .girth(8)
                                .style(move |theme| iced::widget::progress_bar::Style {
                                    bar: color.into(),
                                    ..iced::widget::progress_bar::primary(theme)
                                }),
                        ]
                        .spacing(3)
                        .width(170)
                    };
                    if self.meters_at_playhead {
                        moving_meter = Some(
                            responsive(move |size| {
                                let x = self
                                    .timeline
                                    .x_for_sample(self.timeline.playhead(), size.width);
                                row![
                                    Space::new().width(ownership_meter_left(x, size.width, 170.0)),
                                    meter(),
                                ]
                                .into()
                            })
                            .height(30)
                            .into(),
                        );
                    } else {
                        header = header.push(meter());
                    }
                }
                let waveform: Element<'_, Message> = self.waveforms.get(index).map_or_else(
                    || {
                        container(text("Waveform loading…"))
                            .height(Fill)
                            .center_y(Fill)
                            .into()
                    },
                    |cache| {
                        canvas(self.waveform_canvas(project, index, cache))
                            .width(Fill)
                            .height(Fill)
                            .into()
                    },
                );
                let mut track_content = column![header].spacing(3).height(Fill);
                if let Some(meter) = moving_meter {
                    track_content = track_content.push(meter);
                }
                track_content = track_content.push(waveform);
                timeline_content = timeline_content.push(
                    container(track_content)
                        .padding(4)
                        .height(Length::FillPortion(1))
                        .width(Fill)
                        .style(move |theme| {
                            let mut style = editor_panel(theme);
                            if self.editing_track() == Some(index) {
                                style.border.color = colors(theme).focus;
                                style.border.width = 2.0;
                            }
                            style
                        }),
                );
            }
        }

        if self.project.is_none() {
            let page = if welcome {
                let mut start = column![
                    ToolbarIcon::Meters { at_playhead: false }
                        .view(Some(self.appearance.colors().focus)),
                    text("Drop your speaker tracks").size(26),
                    text("One file per mic, or one multichannel WAV")
                        .size(15)
                        .color(self.appearance.colors().muted),
                    button("Import tracks")
                        .style(primary_button)
                        .padding([10, 24])
                        .on_press(LegacyButton::ImportStems)
                ]
                .width(Fill)
                .align_x(iced::Center)
                .spacing(16);
                for message in self.messages.iter().chain(self.appearance_error.iter()) {
                    start = start.push(text(message).size(14));
                }
                column![
                    header,
                    container(
                        container(scrollable(start).width(Fill).height(Length::Shrink))
                            .max_width(620)
                            .padding(48)
                            .style(editor_panel)
                    )
                    .center_x(Fill)
                    .center_y(Fill)
                ]
            } else {
                for message in &self.messages {
                    timeline_content = timeline_content.push(text(message).size(14));
                }
                column![header, scrollable(timeline_content).height(Fill)]
            };
            return crate::gui_controls::focus_scope(
                container(page.spacing(12))
                    .padding(12)
                    .width(Fill)
                    .height(Fill),
                self.workspace_input_active(),
            );
        }
        let tracks: Element<'_, Message> = timeline_content.into();
        let locked = self.playback_scroll == PlaybackScroll::Locked;
        let catch_up = self.playback_scroll == PlaybackScroll::Page;
        let meter_control = self.action_control(
            Command::Meters,
            button(toolbar_label(
                ToolbarIcon::Meters {
                    at_playhead: self.meters_at_playhead,
                },
                "Meters",
            ))
            .padding([6, 8])
            .height(34)
            .style(|theme, status| flat_button(theme, status, false))
            .hover_outline(false),
        );
        let mut waveform_modes = row![].spacing(4).align_y(iced::Center);
        for mode in [
            timeline_canvas::WaveformDisplay::Original,
            timeline_canvas::WaveformDisplay::Processed,
            timeline_canvas::WaveformDisplay::Both,
        ] {
            let selected = self.waveform_display == mode;
            let control = button(container(ToolbarIcon::Waveform(mode).view(None)).center(Fill))
                .width(32)
                .height(30)
                .padding(5)
                .style(move |theme, status| flat_button(theme, status, selected))
                .hover_outline(false)
                .selected(selected)
                .on_press(LegacyButton::WaveformDisplay(mode));
            waveform_modes = waveform_modes.push(
                iced::widget::tooltip(
                    control,
                    container(text(format!("{mode} waveform")).size(13))
                        .padding(8)
                        .style(editor_panel),
                    iced::widget::tooltip::Position::Bottom,
                )
                .delay(Duration::from_millis(600))
                .snap_within_viewport(true),
            );
        }
        let timeline = column![
            row![
                text("Timeline").size(16).font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::with_name("Segoe UI") }),
                Space::new().width(Fill),
                self.action_control(Command::CatchUp,
                    button(container(ToolbarIcon::CatchUp.view(None)).center(Fill))
                        .padding(6).width(34).height(34)
                        .style(move |theme, status| flat_button(theme, status, catch_up))
                        .hover_outline(false).selected(catch_up)),
                self.action_control(Command::Lock,
                    button(toolbar_label(ToolbarIcon::Lock { locked }, "Lock"))
                        .padding([6, 8]).height(34)
                        .style(move |theme, status| flat_button(theme, status, locked))
                        .hover_outline(false).selected(locked)),
                self.action_control(Command::Center,
                    button(toolbar_label(ToolbarIcon::Center, "Center"))
                        .padding([6, 8]).height(34)
                        .style(|theme, status| flat_button(theme, status, false))
                        .hover_outline(false)),
                meter_control,
                Space::new().width(12),
                waveform_modes,
            ].spacing(8).align_y(iced::Center),
            row![
                // The room-tone chip moves to the sound dock with the layout redesign.
                self.example_chip(None),
                iced::widget::tooltip(
                    text("Drag to mark speech")
                        .size(14).color(self.appearance.colors().muted),
                    container(text("Click to seek. Drag to label speech or room tone.\nWheel to zoom. Ctrl-wheel or middle-drag to pan.\nWhile locked, release a middle-drag to set the new lock position.").size(14))
                        .padding(12).style(editor_panel),
                    iced::widget::tooltip::Position::Bottom,
                ),
            ].spacing(12).align_y(iced::Center),
            self.analysis_bar(),
            tracks,
        ]
        .spacing(10)
        .width(Fill)
        .height(Fill);
        let setup_required = self.project.as_ref().is_some_and(|project| {
            project.require_alignment().is_err()
                || !project.pending_source_reviews().is_empty()
                || project.sources.iter().any(|source| !source.available)
        });
        let preview_state: Element<'_, Message> = if self.analysis.running().is_some() {
            // The bar above the tracks shows progress.
            Space::new().into()
        } else if let Some(error) = &self.analysis.error {
            let mut failed = column![
                text(format!("Preview failed: {error}"))
                    .size(14)
                    .color(self.appearance.colors().error)
            ]
            .spacing(6);
            let rejected = self.analysis.rejected_examples();
            for label in self.project.iter().flat_map(|project| {
                project
                    .reference_labels()
                    .iter()
                    .filter(|label| rejected.contains(&label.id))
            }) {
                failed = failed.push(
                    row![
                        text(format!(
                            "{} · {}–{}",
                            example_speakers(label),
                            example_time(label.range.start),
                            example_time(label.range.end)
                        ))
                        .size(14)
                        .width(Fill),
                        button(text("Show").size(14))
                            .style(button::text)
                            .on_press(LegacyButton::ShowExample(label.id)),
                        button(text("Delete").size(14))
                            .style(button::text)
                            .on_press(LegacyButton::RemoveReference(label.id)),
                    ]
                    .spacing(5)
                    .align_y(iced::Alignment::Center),
                );
            }
            failed.into()
        } else if setup_required {
            inspector_heading("Sources need review")
                .color(self.appearance.colors().warning)
                .into()
        } else if self.analysis.stale {
            text("Analysis needs updating")
                .color(self.appearance.colors().warning)
                .font(iced::Font {
                    weight: iced::font::Weight::Semibold,
                    ..iced::Font::with_name("Segoe UI")
                })
                .into()
        } else if self.analysis.preview.is_some() {
            row![
                container(Space::new().width(5).height(5)).style(|theme| container::Style {
                    background: Some(colors(theme).success.into()),
                    border: iced::Border {
                        radius: 3.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
                text("Ready").size(14).color(self.appearance.colors().muted),
                Space::new().width(Fill),
                button(
                    text(if self.analysis_details_open {
                        "Details ▾"
                    } else {
                        "Details ▸"
                    })
                    .size(13)
                )
                .style(quiet_button)
                .on_press_maybe(
                    self.analysis
                        .timings
                        .as_ref()
                        .map(|_| LegacyButton::AnalysisDetails(!self.analysis_details_open))
                ),
            ]
            .spacing(8)
            .align_y(iced::Center)
            .into()
        } else {
            text("Ready to add examples").into()
        };
        let parameters = &self.preview_parameters;
        let mut setup = column![
            button(if setup_required {
                "Sources · needs review ▾"
            } else if self.setup_details {
                "Sources ▾"
            } else {
                "Sources ▸"
            })
            .style(quiet_button)
            .on_press(LegacyButton::SetupDetails(!self.setup_details))
        ]
        .spacing(12);
        setup = setup.push(crate::gui_disclosure::reveal(
            self.source_controls(),
            self.setup_details || setup_required,
        ));
        let attenuation = row![
            self.sound_dial(SoundParameter::Attenuation, 96.0),
            column![
                inspector_heading("Attenuation"),
                self.sound_value(SoundParameter::Attenuation, ""),
                row![
                    button(text(if parameters.mute { "Mute: on" } else { "Mute" }).size(13))
                        .style(if parameters.mute {
                            selected_button
                        } else {
                            inspector_button
                        })
                        .selected(parameters.mute)
                        .on_press(LegacyButton::Mute),
                    hinted(
                        inspector_icon(ToolbarIcon::Reset)
                            .on_press(LegacyButton::ResetSound(SoundParameter::Attenuation)),
                        "Reset attenuation"
                    ),
                ]
                .spacing(6),
            ]
            .spacing(6)
            .width(Fill),
        ]
        .spacing(14)
        .align_y(iced::Center);
        let transitions = column![
            row![
                inspector_heading("Sound"),
                Space::new().width(Fill),
                self.action_control(
                    Command::SoundPresets,
                    button("Presets…").style(inspector_button)
                ),
                self.action_control(Command::UndoSound, inspector_icon(ToolbarIcon::Undo)),
                self.action_control(Command::RedoSound, inspector_icon(ToolbarIcon::Redo)),
            ]
            .spacing(4)
            .align_y(iced::Center),
            attenuation,
            self.timing_control(SoundParameter::Open, "Fade to full"),
            self.timing_control(SoundParameter::Close, "Fade down"),
            self.timing_control(SoundParameter::Gap, "Ignore gaps <"),
        ]
        .spacing(12);
        let mut inspector_header = column![preview_state].spacing(6);
        if self.analysis.preview.is_none()
            || self.analysis.stale
            || setup_required
            || self.analysis.error.is_some()
            || self.analysis.running().is_some()
        {
            inspector_header = inspector_header.push(
                text(self.next_action())
                    .size(14)
                    .color(self.appearance.colors().muted),
            );
        }
        if self.analysis.preview.is_some()
            && !self.analysis.stale
            && self.analysis.running().is_none()
            && let Some(details) = &self.analysis.timings
        {
            let mut timings = column![].spacing(4);
            for (index, (label, seconds)) in details.iter().enumerate() {
                if index == 1 {
                    timings = timings.push(iced::widget::rule::horizontal(1));
                }
                timings = timings.push(
                    row![
                        text(*label).size(13).width(Fill),
                        text(format!("{seconds:.1} s")).size(13),
                    ]
                    .spacing(12),
                );
            }
            inspector_header = inspector_header.push(crate::gui_disclosure::reveal(
                timings,
                self.analysis_details_open,
            ));
        }
        let mut inspector_status = column![
            container(scrollable(inspector_header))
                .max_height(if self.analysis_details_open {
                    230
                } else if compact {
                    110
                } else {
                    150
                })
                .width(Fill)
        ]
        .spacing(6);
        if !self.messages.is_empty() {
            let updates = self
                .messages
                .iter()
                .rev()
                .fold(column![].spacing(6), |updates, message| {
                    updates.push(text(message).size(13))
                });
            inspector_status = inspector_status.push(
                container(scrollable(updates).id("inspector-feedback"))
                    .max_height(if compact { 52 } else { 72 })
                    .width(Fill),
            );
        }
        let body = column![
            self.calibration_controls(),
            iced::widget::rule::horizontal(1),
            transitions,
            iced::widget::rule::horizontal(1),
            setup,
        ]
        .spacing(18)
        .padding(iced::Padding {
            left: 2.0,
            right: 14.0,
            ..iced::Padding::default()
        });
        let inspector_content: Element<'_, Message> = if compact {
            column![
                row![
                    inspector_status.width(Fill),
                    container(self.export_controls()).width(220),
                ]
                .spacing(12)
                .align_y(iced::Top),
                iced::widget::rule::horizontal(1),
                scrollable(body).height(Fill),
            ]
            .spacing(10)
            .height(240)
            .into()
        } else {
            column![
                inspector_status,
                iced::widget::rule::horizontal(1),
                scrollable(body).height(Fill),
                iced::widget::rule::horizontal(1),
                self.export_controls(),
            ]
            .spacing(12)
            .height(Fill)
            .into()
        };
        let inspector = container(inspector_content)
            .padding(16)
            .width(if compact { Fill } else { Length::Fixed(340.0) })
            .style(editor_panel);
        let can_audition = self.analysis.preview.is_some()
            || self.audition.mode == AuditionMode::Original && self.readiness.original_playback;
        let can_stop = self.audition.is_playing()
            || self.audition.is_waiting()
            || self.audition.is_preparing();
        let playback_icon = if self.audition.reference_paused() == Some(false) {
            ToolbarIcon::Pause
        } else {
            ToolbarIcon::Play
        };
        let mut timestamp = column![text(format!(
            "{:02}:{:06.3}",
            self.timeline.playhead() / TICKS_PER_SECOND / 60,
            (self.timeline.playhead() % (TICKS_PER_SECOND * 60)) as f64 / TICKS_PER_SECOND as f64
        ))];
        if let Some(status) = self.audition.status().or_else(|| {
            self.audition
                .is_preparing()
                .then_some("Preparing playback…")
        }) {
            timestamp = timestamp.push(text(status).size(13));
        }
        let playback = row![
            self.shortcut_control(
                Command::Start,
                button(
                    container(ToolbarIcon::Previous.view(Some(self.appearance.colors().text)))
                        .center(Fill)
                )
                .width(40)
                .height(36)
                .style(secondary_button)
                .on_press(LegacyButton::Previous)
            ),
            self.shortcut_control(
                if self.reference_menu.is_some() {
                    Command::Loop
                } else {
                    Command::Play
                },
                button(
                    container(playback_icon.view(Some(if can_audition {
                        self.appearance.colors().action_text
                    } else {
                        self.appearance.colors().disabled
                    })))
                    .center(Fill)
                )
                .width(40)
                .height(36)
                .style(primary_button)
                .on_press_maybe(can_audition.then_some(LegacyButton::Audition))
            ),
            self.shortcut_control(
                Command::Play,
                button(
                    container(ToolbarIcon::Stop.view(Some(if can_stop {
                        self.appearance.colors().text
                    } else {
                        self.appearance.colors().disabled
                    })))
                    .center(Fill)
                )
                .width(40)
                .height(36)
                .style(secondary_button)
                .on_press_maybe(can_stop.then_some(LegacyButton::Stop))
            ),
        ]
        .spacing(8)
        .align_y(iced::Center);
        let mut listening_modes = row![].spacing(2).align_y(iced::Center);
        for (command, mode, label, message) in [
            (
                Command::Original,
                AuditionMode::Original,
                "Original",
                LegacyButton::Original,
            ),
            (
                Command::Processed,
                AuditionMode::Processed,
                "Processed",
                LegacyButton::Processed,
            ),
            (
                Command::Removed,
                AuditionMode::Removed,
                "Removed",
                LegacyButton::Removed,
            ),
        ] {
            let selected = self.audition.mode == mode;
            let enabled = mode == AuditionMode::Original || self.analysis.preview.is_some();
            listening_modes = listening_modes.push(
                self.shortcut_control(
                    command,
                    button(text(label).size(14).font(iced::Font {
                        weight: if selected {
                            iced::font::Weight::Semibold
                        } else {
                            iced::font::Weight::Normal
                        },
                        ..iced::Font::with_name("Segoe UI")
                    }))
                    .width(98)
                    .height(34)
                    .style(move |theme, status| flat_button(theme, status, selected))
                    .hover_outline(false)
                    .selected(selected)
                    .on_press_maybe(enabled.then_some(message)),
                ),
            );
        }
        let listening = row![
            listening_modes,
            text(format!("Monitor {:+.1} dB", self.audition.monitor_db)),
            slider(-24.0..=6.0, self.audition.monitor_db, Message::MonitorGain)
                .step(1.0_f32)
                .width(120),
        ]
        .spacing(8)
        .align_y(iced::Center);
        let transport: Element<'_, Message> = if width < 1400.0 {
            column![
                row![
                    container(timestamp).width(Fill),
                    playback,
                    Space::new().width(Fill)
                ]
                .align_y(iced::Center),
                container(listening).center_x(Fill),
            ]
            .spacing(10)
            .into()
        } else {
            row![
                container(timestamp).width(Fill),
                playback,
                container(listening).align_right(Fill)
            ]
            .spacing(16)
            .align_y(iced::Center)
            .into()
        };
        let editor: Element<'_, Message> = if compact {
            column![timeline, inspector].spacing(12).height(Fill).into()
        } else {
            row![timeline, inspector].spacing(12).height(Fill).into()
        };

        let ownership_monitor = row![
            text(ownership_status).size(16).width(Fill),
            hinted(
                ToolbarIcon::Info.view(Some(self.appearance.colors().muted)),
                "Bars estimate speaker activity, not volume. Red shading shows reduced volume."
            ),
        ]
        .spacing(8)
        .align_y(iced::Center);
        let base: Element<'_, Message> =
            container(column![header, editor, ownership_monitor, transport].spacing(12))
                .padding(12)
                .width(Fill)
                .height(Fill)
                .into();
        let base = crate::gui_controls::focus_scope(base, self.workspace_input_active());
        let Some(point) = self.reference_menu.map(|(_, point)| point) else {
            return base;
        };
        let overlay = responsive(move |size| {
            let mut menu = column![
                text("Who is talking?").size(16),
                text("None selected = room tone").size(14),
                text(format!(
                    "{} Clear · {} Save · Enter also confirms · Esc Cancel",
                    self.shortcuts.hint(Command::ClearSpeakers),
                    self.shortcuts.hint(Command::SaveExample)
                ))
                .size(13),
                text(format!(
                    "{} Pause / resume · Stop ends audition",
                    self.shortcuts.hint(Command::Loop)
                ))
                .size(13)
            ]
            .spacing(6);
            if let Some(project) = &self.project {
                for (index, source) in project.sources.iter().enumerate() {
                    let speaker = source.speaker_id;
                    let choice = iced::widget::checkbox(self.reference_speakers.contains(&speaker))
                        .label(format!("Speaker {}", speaker.0))
                        .on_toggle(move |active| Message::ReferenceSpeaker(speaker, active));
                    // Only the first eight speakers have a shortcut.
                    let choice: Element<'_, Message> = match Command::speaker(index) {
                        Some(command) => row![
                            container(text(self.shortcuts.hint(command)).size(13))
                                .padding(4)
                                .style(editor_panel),
                            self.shortcut_control(command, choice)
                        ]
                        .spacing(8)
                        .align_y(iced::Center)
                        .into(),
                        None => choice.into(),
                    };
                    menu = menu.push(choice);
                }
                menu = menu.push(
                    row![
                        self.shortcut_control(
                            Command::SaveExample,
                            button(if self.selected_example.is_some() {
                                "Save changes"
                            } else {
                                "Save example"
                            })
                            .style(primary_button)
                            .on_press(LegacyButton::ContextReference(
                                self.reference_speakers.clone(),
                                false
                            ))
                        ),
                        button("Stop")
                            .style(secondary_button)
                            .on_press(LegacyButton::Stop),
                        button("Cancel")
                            .style(secondary_button)
                            .on_press(LegacyButton::DismissReferenceMenu)
                    ]
                    .spacing(8),
                );
                if let Some(id) = self.selected_example {
                    menu = menu.push(
                        text(
                            "Drag the left or right handle on the waveform to adjust this example.",
                        )
                        .size(14),
                    );
                    menu = menu.push(
                        button("Delete example")
                            .style(secondary_button)
                            .on_press(LegacyButton::RemoveReference(id)),
                    );
                }
            }
            if let Some(status) = self.audition.status() {
                menu = menu.push(text(status).size(14));
            } else if self.audition.reference_paused() == Some(true) {
                menu = menu.push(
                    text(format!(
                        "Audition paused · {} resumes",
                        self.shortcuts.hint(Command::Loop)
                    ))
                    .size(14),
                );
            } else if !self.audition.is_playing()
                && let Some(error) = self.messages.first()
            {
                menu = menu.push(text(error).size(14));
            }
            if let Some(error) = &self.calibration_error {
                menu = menu.push(text(format!("Example not saved: {error}")).size(14));
                if !self.reference_conflicts().is_empty() {
                    menu = menu.push(
                        button("Replace conflicting examples")
                            .style(primary_button)
                            .on_press(LegacyButton::ContextReference(
                                self.reference_speakers.clone(),
                                true,
                            )),
                    );
                }
            }
            let panel = container(menu)
                .padding(10)
                .width(320.0_f32.min(size.width))
                .style(editor_panel);
            let positioned =
                iced::widget::float(opaque(panel)).translate(move |bounds, viewport| {
                    iced::Vector::new(
                        point.x.clamp(
                            viewport.x,
                            (viewport.x + viewport.width - bounds.width).max(viewport.x),
                        ) - bounds.x,
                        point.y.clamp(
                            viewport.y,
                            (viewport.y + viewport.height - bounds.height).max(viewport.y),
                        ) - bounds.y,
                    )
                });
            opaque(
                mouse_area(container(positioned).width(Fill).height(Fill))
                    .on_press(Message::DismissReferenceMenu)
                    .on_right_press(Message::DismissReferenceMenu)
                    .on_scroll(|_| Message::DismissReferenceMenu),
            )
        });
        stack![base, overlay].into()
    }
}
