use crate::appearance::colors;
use iced::{
    Color, Element, Theme,
    widget::{Space, container, stack, svg},
};

#[derive(Clone, Copy)]
pub(crate) enum ToolbarIcon {
    Waveform(crate::timeline_canvas::WaveformDisplay),
    Keyboard,
    CatchUp,
    Lock { locked: bool },
    Center,
    Meters { at_playhead: bool },
    Undo,
    Redo,
    Locate,
    Delete,
    Refresh,
    Reset,
    Info,
    Previous,
    Play,
    Pause,
    Stop,
}

impl ToolbarIcon {
    pub(crate) fn view<Message: 'static>(self, tint: Option<Color>) -> Element<'static, Message> {
        let bytes: &'static [u8] = match self {
            Self::Undo => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 4 3 10l6 6M3 10h11a6 6 0 0 1 6 6v3"/></svg>"#,
            Self::Redo => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="m15 4 6 6-6 6m6-6H10a6 6 0 0 0-6 6v3"/></svg>"#,
            Self::Locate => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2v5m0 10v5M2 12h5m10 0h5M20 12a8 8 0 1 1-16 0 8 8 0 1 1 16 0M11 12h2"/></svg>"#,
            Self::Delete => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7"/></svg>"#,
            Self::Refresh => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20 4v6h-6M4 20v-6h6M4 9a8.5 8.5 0 0 1 16 1M20 15a8.5 8.5 0 0 1-16-1"/></svg>"#,
            Self::Reset => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4v6h6M3 10a9 9 0 1 1 2 8"/></svg>"#,
            Self::Info => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 11v5m0-9v.5"/></svg>"#,
            Self::Waveform(crate::timeline_canvas::WaveformDisplay::Original) => {
                include_bytes!("../assets/ui/waveform-original.svg")
            }
            Self::Waveform(crate::timeline_canvas::WaveformDisplay::Processed) => {
                include_bytes!("../assets/ui/waveform-processed.svg")
            }
            Self::Waveform(crate::timeline_canvas::WaveformDisplay::Both) => {
                include_bytes!("../assets/ui/waveform-both.svg")
            }
            Self::Keyboard => br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round"><rect x="1.5" y="5" width="21" height="14" rx="3"/><path d="M5 9h.1M8.5 9h.1M12 9h.1M15.5 9h.1M19 9h.1M5 12h.1M8.5 12h.1M12 12h.1M15.5 12h.1M19 12h.1M8 15.3h8"/></svg>"#,
            Self::CatchUp => include_bytes!("../assets/lucide/arrow-right-to-line.svg"),
            Self::Lock { locked: true } => include_bytes!("../assets/lucide/lock-keyhole.svg"),
            Self::Lock { locked: false } => {
                include_bytes!("../assets/lucide/lock-keyhole-open.svg")
            }
            Self::Center => include_bytes!("../assets/lucide/fold-horizontal.svg"),
            Self::Meters { .. } => include_bytes!("../assets/lucide/audio-lines.svg"),
            Self::Previous => include_bytes!("../assets/lucide/skip-back.svg"),
            Self::Play => include_bytes!("../assets/lucide/play.svg"),
            Self::Pause => include_bytes!("../assets/lucide/pause.svg"),
            Self::Stop => include_bytes!("../assets/lucide/square.svg"),
        };
        let icon = svg(svg::Handle::from_memory(bytes))
            .width(20)
            .height(20)
            .style(move |theme: &Theme, _| svg::Style {
                color: Some(tint.unwrap_or_else(|| colors(theme).text)),
            });
        if let Self::Meters { at_playhead } = self {
            let marker =
                container(Space::new().width(1).height(16)).style(|theme| container::Style {
                    background: Some(colors(theme).focus.into()),
                    ..container::Style::default()
                });
            let marker = container(marker).width(24).center_y(20);
            let marker = if at_playhead {
                marker.align_left(24)
            } else {
                marker.align_right(24)
            };
            // Keep the existing placement cue separate from the upstream artwork.
            stack![container(icon).center_x(24), marker].into()
        } else {
            icon.into()
        }
    }
}
