//! Iced waveform and ruler drawing with pointer selection, panning and zoom.
use crate::{
    AnalysisPreview,
    appearance::Appearance,
    example_suggestions::DraftExample,
    timebase::{TICKS_PER_SECOND, TimePosition},
    timeline::{TimelineEvent, TimelineViewport},
    waveform_cache::WaveformCache,
};
use iced::{
    Point, Rectangle, Renderer, Size, Theme, keyboard, mouse,
    widget::{Action, canvas},
};
use std::cell::RefCell;

fn processed_peak((min, max): (f32, f32), (low, high): (f32, f32)) -> (f32, f32) {
    // ponytail: cached peaks lack sample positions, so these are conservative
    // bounds. Use source samples if exact processed extrema become necessary.
    ((min * low).min(min * high), (max * low).max(max * high))
}

type SelectionCallback<'a, Message> = dyn Fn(TimePosition, TimePosition, Point) -> Message + 'a;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExampleEvent {
    Select(u64),
    Resize(u64, crate::TimeRange, bool),
    CancelResize,
}

fn visible_selection_edges(viewport: &TimelineViewport, width: f32) -> [Option<f32>; 2] {
    let Some((start, end)) = viewport.selection().filter(|(start, end)| start < end) else {
        return [None, None];
    };
    if !width.is_finite() || width <= 0.0 {
        return [None, None];
    }
    [start, end].map(|time| {
        let x = viewport.x_for_sample(time, width);
        (0.0..=width).contains(&x).then_some(x)
    })
}

pub(crate) fn draw_selection_edges(
    frame: &mut canvas::Frame,
    viewport: &TimelineViewport,
    color: iced::Color,
    emphasized: bool,
) {
    for x in visible_selection_edges(viewport, frame.width())
        .into_iter()
        .flatten()
    {
        frame.stroke(
            &canvas::Path::line(Point::new(x, 0.0), Point::new(x, frame.height())),
            canvas::Stroke::default()
                .with_color(color)
                .with_width(if emphasized { 2.0 } else { 1.0 }),
        );
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WaveformDisplay {
    Original,
    Processed,
    #[default]
    Both,
}

impl std::fmt::Display for WaveformDisplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Original => "Original",
            Self::Processed => "Processed",
            Self::Both => "Both",
        })
    }
}

pub(crate) struct TimelineCanvas<'a, Message> {
    display: WaveformDisplay,
    track_index: usize,
    revision: u64,
    cache: Option<&'a WaveformCache>,
    viewport: &'a TimelineViewport,
    ruler: bool,
    preview: Option<(&'a AnalysisPreview, usize)>,
    selecting: bool,
    editing_target: bool,
    on_event: Box<dyn Fn(TimelineEvent) -> Message + 'a>,
    on_context: Option<Box<dyn Fn(Point, u64) -> Message + 'a>>,
    on_selection: Option<Box<SelectionCallback<'a, Message>>>,
    examples: &'a [crate::ReferenceLabel],
    selected_example: Option<u64>,
    example_draft: Option<crate::TimeRange>,
    failed_examples: &'a [u64],
    automatic_examples: &'a [DraftExample],
    on_example: Option<Box<dyn Fn(ExampleEvent) -> Message + 'a>>,
}

impl<'a, Message: 'a> TimelineCanvas<'a, Message> {
    pub fn waveform(
        cache: &'a WaveformCache,
        viewport: &'a TimelineViewport,
        on_event: impl Fn(TimelineEvent) -> Message + 'a,
        preview: Option<(&'a AnalysisPreview, usize)>,
        selecting: bool,
    ) -> Self {
        Self {
            display: WaveformDisplay::Both,
            track_index: 0,
            revision: 0,
            cache: Some(cache),
            viewport,
            ruler: false,
            preview,
            selecting,
            editing_target: false,
            on_event: Box::new(on_event),
            on_context: None,
            on_selection: None,
            examples: &[],
            selected_example: None,
            example_draft: None,
            failed_examples: &[],
            automatic_examples: &[],
            on_example: None,
        }
    }

    pub fn ruler(
        viewport: &'a TimelineViewport,
        selecting: bool,
        on_event: fn(TimelineEvent) -> Message,
    ) -> Self {
        Self {
            display: WaveformDisplay::Both,
            track_index: 0,
            revision: 0,
            cache: None,
            viewport,
            ruler: true,
            preview: None,
            selecting,
            editing_target: false,
            on_event: Box::new(on_event),
            on_context: None,
            on_selection: None,
            examples: &[],
            selected_example: None,
            example_draft: None,
            failed_examples: &[],
            automatic_examples: &[],
            on_example: None,
        }
    }
}

impl<'a, Message> TimelineCanvas<'a, Message> {
    pub fn with_track(mut self, index: usize) -> Self {
        self.track_index = index;
        self
    }

    pub fn with_display(mut self, display: WaveformDisplay) -> Self {
        self.display = display;
        self
    }

    pub fn with_editing_target(mut self, editing_target: bool) -> Self {
        self.editing_target = editing_target;
        self
    }

    pub fn with_examples(
        mut self,
        examples: &'a [crate::ReferenceLabel],
        selected: Option<u64>,
        draft: Option<crate::TimeRange>,
        on_example: impl Fn(ExampleEvent) -> Message + 'a,
    ) -> Self {
        self.examples = examples;
        self.selected_example = selected;
        self.example_draft = draft;
        self.on_example = Some(Box::new(on_example));
        self
    }

    /// Examples the last analysis rejected, drawn in the error color.
    pub fn with_failed_examples(mut self, failed: &'a [u64]) -> Self {
        self.failed_examples = failed;
        self
    }

    /// Automatic examples behind a draft, drawn as dashed outlines instead of solid labels.
    pub(crate) fn with_automatic_examples(mut self, automatic: &'a [DraftExample]) -> Self {
        self.automatic_examples = automatic;
        self
    }

    fn example_handle(&self, position: Point, width: f32) -> Option<(u64, crate::TimeRange, bool)> {
        let label = self
            .examples
            .iter()
            .find(|label| Some(label.id) == self.selected_example)?;
        let range = self.example_draft.unwrap_or(label.range);
        let left = self.viewport.x_for_sample(range.start, width);
        let right = self.viewport.x_for_sample(range.end, width);
        if (position.x - left).abs() <= 6.0
            && (position.x - left).abs() <= (position.x - right).abs()
        {
            Some((label.id, range, true))
        } else if (position.x - right).abs() <= 6.0 {
            Some((label.id, range, false))
        } else {
            None
        }
    }

    /// Identifies the waveform data; every other input is compared when drawing.
    pub fn with_revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }
    pub fn with_selection(
        mut self,
        on_selection: impl Fn(TimePosition, TimePosition, Point) -> Message + 'a,
    ) -> Self {
        self.on_selection = Some(Box::new(on_selection));
        self
    }
    pub fn with_context(mut self, on_context: impl Fn(Point, u64) -> Message + 'a) -> Self {
        self.on_context = Some(Box::new(on_context));
        self
    }

    fn envelope(&self) -> Option<&'a crate::GainEnvelope> {
        self.preview
            .and_then(|(preview, track)| preview.envelopes.get(track))
    }

    fn waveform_key(&self, appearance: Appearance) -> WaveformKey {
        WaveformKey {
            view: view(self.viewport),
            appearance,
            display: self.display,
            track_index: self.track_index,
            revision: self.revision,
            envelope: self.envelope().cloned(),
        }
    }

    fn waveform_matches(&self, key: &WaveformKey, appearance: Appearance) -> bool {
        key.view == view(self.viewport)
            && key.appearance == appearance
            && key.display == self.display
            && key.track_index == self.track_index
            && key.revision == self.revision
            && same_curve(key.envelope.as_ref(), self.envelope())
    }

    fn label_key(&self, appearance: Appearance) -> LabelKey {
        LabelKey {
            view: view(self.viewport),
            appearance,
            selection: self.viewport.selection(),
            editing_target: self.editing_target,
            examples: self.examples.to_vec(),
            selected: self.selected_example,
            draft: self.example_draft,
            failed: self.failed_examples.to_vec(),
            automatic: self.automatic_examples.to_vec(),
        }
    }

    fn labels_match(&self, key: &LabelKey, appearance: Appearance) -> bool {
        key.view == view(self.viewport)
            && key.appearance == appearance
            && key.selection == self.viewport.selection()
            && key.editing_target == self.editing_target
            && key.examples == self.examples
            && key.selected == self.selected_example
            && key.draft == self.example_draft
            && key.failed == self.failed_examples
            && key.automatic == self.automatic_examples
    }

    fn draw_attenuation(&self, frame: &mut canvas::Frame, colors: &crate::appearance::Colors) {
        let Some(envelope) = self.envelope() else {
            return;
        };
        let (width, height) = (frame.width(), frame.height());
        let buckets = crate::visible_gain_buckets(self.viewport, width, envelope);
        for (start, end) in crate::editor_drawing::attenuation_spans(&buckets) {
            let left = self.viewport.x_for_sample(start, width).max(0.0);
            let right = self.viewport.x_for_sample(end, width).min(width);
            frame.fill_rectangle(
                Point::new(left, 0.0),
                Size::new((right - left).max(0.0), height),
                colors.attenuation,
            );
        }
    }

    fn draw_ruler(&self, frame: &mut canvas::Frame, colors: &crate::appearance::Colors) {
        let width = frame.width();
        let center = frame.height() / 2.0;
        for tick in 0..=5 {
            let x = width * tick as f32 / 5.0;
            let sample = self.viewport.sample_at(x, width);
            frame.fill_text(canvas::Text {
                content: format!("{:.1}s", sample as f64 / TICKS_PER_SECOND as f64),
                position: Point::new((x + 3.0).min((width - 64.0).max(0.0)), center - 6.0),
                color: colors.muted,
                size: 13.0.into(),
                ..canvas::Text::default()
            });
        }
    }

    fn draw_waveform(&self, frame: &mut canvas::Frame, colors: &crate::appearance::Colors) {
        let Some(cache) = self.cache else { return };
        let (width, height) = (frame.width(), frame.height());
        let center = height / 2.0;
        let peaks = cache.visible_peaks(self.viewport, width);
        let scale = center * 0.9;
        let envelope = self.envelope();
        if self.display != WaveformDisplay::Processed || envelope.is_none() {
            let original = canvas::Path::new(|builder| {
                for peak in &peaks {
                    let x = self.viewport.x_for_sample(peak.start, width);
                    builder.move_to(Point::new(x, center - peak.max * scale));
                    builder.line_to(Point::new(x, center - peak.min * scale));
                }
            });
            frame.stroke(
                &original,
                canvas::Stroke::default()
                    .with_width(1.0)
                    .with_color(colors.source_peak(self.track_index)),
            );
        }
        if let Some(envelope) = envelope {
            if self.display != WaveformDisplay::Original {
                let processed = canvas::Path::new(|builder| {
                    for peak in &peaks {
                        let Some(gains) = envelope.gain_bounds_time(peak.start, peak.end) else {
                            continue;
                        };
                        let level = envelope.level();
                        let (min, max) =
                            processed_peak((peak.min * level, peak.max * level), gains);
                        let x = self.viewport.x_for_sample(peak.start, width);
                        builder.move_to(Point::new(x, center - max * scale));
                        builder.line_to(Point::new(x, center - min * scale));
                    }
                });
                frame.stroke(
                    &processed,
                    canvas::Stroke::default()
                        .with_width(1.4)
                        .with_color(colors.track(self.track_index)),
                );
            }
            let gain_path = canvas::Path::new(|builder| {
                for x in 0..width as usize {
                    let sample = self.viewport.sample_at(x as f32, width);
                    let y = 4.0 + (1.0 - envelope.gain_at_time(sample)) * 18.0;
                    if x == 0 {
                        builder.move_to(Point::new(0.0, y));
                    } else {
                        builder.line_to(Point::new(x as f32, y));
                    }
                }
            });
            frame.stroke(
                &gain_path,
                canvas::Stroke::default()
                    .with_width(2.0)
                    .with_color(colors.gain),
            );
        }
    }

    /// Selection edges and reference labels: everything static above the waveform.
    fn draw_labels(&self, frame: &mut canvas::Frame, colors: &crate::appearance::Colors) {
        let (width, height) = (frame.width(), frame.height());
        draw_selection_edges(
            frame,
            self.viewport,
            colors.active_label,
            self.editing_target || self.ruler,
        );
        if self.editing_target && !self.ruler {
            frame.fill_rectangle(Point::ORIGIN, Size::new(3.0, height), colors.active_label);
        }
        for example in self.automatic_examples {
            let left = self.viewport.x_for_sample(example.range.start, width);
            let right = self.viewport.x_for_sample(example.range.end, width);
            if right < 0.0 || left > width {
                continue;
            }
            let size = Size::new((right - left - 1.0).max(1.0), 21.0);
            frame.stroke(
                &canvas::Path::rectangle(Point::new(left + 0.5, 0.5), size),
                canvas::Stroke {
                    line_dash: canvas::LineDash {
                        segments: &[4.0, 3.0],
                        offset: 0,
                    },
                    ..canvas::Stroke::default()
                        .with_color(colors.active_label)
                        .with_width(1.0)
                },
            );
            if right.min(width) - left.max(0.0) > 65.0 {
                let name = match example.speaker {
                    Some(speaker) => format!("Auto {}", speaker.0),
                    None => "Auto room".into(),
                };
                frame.fill_text(canvas::Text {
                    content: name,
                    position: Point::new(left.max(0.0) + 7.0, 3.0),
                    color: colors.text,
                    size: 13.0.into(),
                    ..Default::default()
                });
            }
        }
        for label in self
            .examples
            .iter()
            .filter(|label| Some(label.id) != self.selected_example)
            .chain(
                self.examples
                    .iter()
                    .filter(|label| Some(label.id) == self.selected_example),
            )
        {
            let selected = Some(label.id) == self.selected_example;
            let range = if selected {
                self.example_draft.unwrap_or(label.range)
            } else {
                label.range
            };
            let left = self.viewport.x_for_sample(range.start, width);
            let right = self.viewport.x_for_sample(range.end, width);
            if right < 0.0 || left > width {
                continue;
            }
            let color = if self.failed_examples.contains(&label.id) {
                colors.error
            } else if selected {
                colors.selected_label
            } else {
                colors.label
            };
            frame.fill_rectangle(
                Point::new(left.max(0.0), 0.0),
                Size::new((right.min(width) - left.max(0.0)).max(1.0), 22.0),
                color,
            );
            let name = if label.active_speakers.is_empty() {
                "Room tone".to_owned()
            } else {
                label
                    .active_speakers
                    .iter()
                    .map(|speaker| speaker.0.to_string())
                    .collect::<Vec<_>>()
                    .join(" + ")
            };
            if right.min(width) - left.max(0.0) > 65.0 {
                let name = if name == "Room tone" {
                    name
                } else {
                    format!("Speaker {name}")
                };
                let characters = ((right.min(width) - left.max(0.0) - 14.0) / 8.0) as usize;
                let content = if name.chars().count() > characters {
                    format!(
                        "{}…",
                        name.chars()
                            .take(characters.saturating_sub(1))
                            .collect::<String>()
                    )
                } else {
                    name
                };
                frame.fill_text(canvas::Text {
                    content,
                    position: Point::new(left.max(0.0) + 7.0, 3.0),
                    color: colors.label_text,
                    size: 14.0.into(),
                    ..Default::default()
                });
            }
        }
    }

    /// Drag handles of the selected label; they follow the pointer, so they stay uncached.
    fn draw_handles(
        &self,
        frame: &mut canvas::Frame,
        colors: &crate::appearance::Colors,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) {
        let Some(label) = self
            .examples
            .iter()
            .find(|label| Some(label.id) == self.selected_example)
        else {
            return;
        };
        let range = self.example_draft.unwrap_or(label.range);
        let left = self.viewport.x_for_sample(range.start, bounds.width);
        let right = self.viewport.x_for_sample(range.end, bounds.width);
        let color = colors.selected_label;
        let hovered_handle = cursor
            .position_in(bounds)
            .and_then(|point| self.example_handle(point, bounds.width))
            .map(|(id, _, left)| (id, left));
        for (x, is_left) in [(left, true), (right, false)] {
            if (0.0..=bounds.width).contains(&x) {
                let hovered = hovered_handle == Some((label.id, is_left));
                frame.stroke(
                    &canvas::Path::line(Point::new(x, 0.0), Point::new(x, bounds.height)),
                    canvas::Stroke::default()
                        .with_color(color)
                        .with_width(if hovered { 2.5 } else { 1.5 }),
                );
                frame.fill_rectangle(
                    Point::new((x - 3.0).clamp(0.0, (bounds.width - 6.0).max(0.0)), 2.0),
                    Size::new(6.0, 18.0_f32.min(bounds.height - 2.0).max(0.0)),
                    color,
                );
                frame.stroke(
                    &canvas::Path::line(
                        Point::new(x.clamp(3.0, (bounds.width - 3.0).max(3.0)), 7.0),
                        Point::new(
                            x.clamp(3.0, (bounds.width - 3.0).max(3.0)),
                            15.0_f32.min(bounds.height),
                        ),
                    ),
                    canvas::Stroke::default()
                        .with_color(colors.label_text)
                        .with_width(1.0),
                );
            }
        }
    }
}

/// Everything the cached waveform geometry is drawn from.
struct WaveformKey {
    view: View,
    appearance: Appearance,
    display: WaveformDisplay,
    track_index: usize,
    revision: u64,
    envelope: Option<crate::GainEnvelope>,
}

/// Everything the cached label geometry is drawn from.
struct LabelKey {
    view: View,
    appearance: Appearance,
    selection: Option<(TimePosition, TimePosition)>,
    editing_target: bool,
    examples: Vec<crate::ReferenceLabel>,
    selected: Option<u64>,
    draft: Option<crate::TimeRange>,
    failed: Vec<u64>,
    automatic: Vec<DraftExample>,
}

pub(crate) type View = (f64, f64, TimePosition);

/// Everything the time-to-pixel mapping depends on; equal views draw alike.
pub(crate) fn view(viewport: &TimelineViewport) -> View {
    (
        viewport.start(),
        viewport.visible_samples(),
        viewport.total_samples(),
    )
}

pub(crate) fn same_curve(a: Option<&crate::GainEnvelope>, b: Option<&crate::GainEnvelope>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.shares_curve(b),
        (None, None) => true,
        _ => false,
    }
}

#[derive(Default)]
pub(crate) struct TimelineCanvasState {
    /// Attenuation shading sits below the selection, the waveform above it; both share a key.
    shading: canvas::Cache,
    waveform: canvas::Cache,
    waveform_key: RefCell<Option<WaveformKey>>,
    labels: canvas::Cache,
    label_key: RefCell<Option<LabelKey>>,
    dragging: bool,
    selection_anchor: Option<TimePosition>,
    anchor_x: f32,
    pan_x: Option<f32>,
    pan_epoch: u64,
    modifiers: keyboard::Modifiers,
    example_drag: Option<(u64, crate::TimeRange, bool)>,
    hovered_example_handle: Option<(u64, bool)>,
    zoom_drag: Option<ZoomDrag>,
}

pub(crate) struct ZoomDrag {
    anchor: TimePosition,
    anchor_x: f32,
    end_x: f32,
}

impl ZoomDrag {
    pub fn begin(viewport: &TimelineViewport, x: f32, width: f32) -> Self {
        Self {
            anchor: crate::editor_drawing::visible_boundary(viewport, x, width),
            anchor_x: x,
            end_x: x,
        }
    }

    pub fn update<Message>(
        drag: &mut Option<Self>,
        event: &canvas::Event,
        viewport: &TimelineViewport,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        on_fit: impl Fn(TimePosition, TimePosition) -> Message,
    ) -> Option<Action<Message>> {
        let current = drag.as_mut()?;
        match event {
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some(point) = cursor.position_from(bounds.position()) {
                    current.end_x = point.x.clamp(0.0, bounds.width);
                }
                Some(Action::request_redraw().and_capture())
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let current = drag.take()?;
                if let Some(point) = cursor.position_from(bounds.position())
                    && (point.x - current.anchor_x).abs() >= 3.0
                {
                    let end =
                        crate::editor_drawing::visible_boundary(viewport, point.x, bounds.width);
                    if current.anchor != end {
                        return Some(
                            Action::publish(on_fit(
                                current.anchor.min(end),
                                current.anchor.max(end),
                            ))
                            .and_capture(),
                        );
                    }
                }
                Some(Action::request_redraw().and_capture())
            }
            canvas::Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
            | canvas::Event::Mouse(mouse::Event::CursorLeft) => {
                *drag = None;
                Some(Action::request_redraw().and_capture())
            }
            _ => Some(Action::capture()),
        }
    }

    pub fn draw(&self, frame: &mut canvas::Frame, height: f32, theme: &Theme) {
        let colors = crate::appearance::colors(theme);
        let position = Point::new(self.anchor_x.min(self.end_x), 0.0);
        let size = Size::new((self.end_x - self.anchor_x).abs(), height);
        frame.fill_rectangle(position, size, colors.zoom);
        frame.stroke(
            &canvas::Path::rectangle(position, size),
            canvas::Stroke::default()
                .with_width(1.0)
                .with_color(colors.focus),
        );
    }
}

impl<Message: 'static> canvas::Program<Message> for TimelineCanvas<'_, Message> {
    type State = TimelineCanvasState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let position = cursor.position_in(bounds);
        // A modal/global release can finish the gesture without delivering this canvas its release.
        if state.pan_x.is_some() && state.pan_epoch != self.viewport.middle_pan_epoch() {
            state.pan_x = None;
        }
        if let canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            state.modifiers = *modifiers;
            return None;
        }
        if state.zoom_drag.is_some() {
            return ZoomDrag::update(
                &mut state.zoom_drag,
                event,
                self.viewport,
                bounds,
                cursor,
                |start, end| (self.on_event)(TimelineEvent::FitRange(start, end)),
            );
        }
        if let Some((id, mut range, left)) = state.example_drag {
            match event {
                canvas::Event::Mouse(mouse::Event::CursorMoved { .. })
                | canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    let x = cursor.position_from(bounds.position())?.x;
                    let time =
                        crate::editor_drawing::visible_boundary(self.viewport, x, bounds.width);
                    let minimum = TICKS_PER_SECOND / 4;
                    if left {
                        range.start = time.min(range.end.saturating_sub(minimum));
                    } else {
                        range.end = time
                            .max(range.start.saturating_add(minimum))
                            .min(self.viewport.total_samples());
                    }
                    let commit =
                        matches!(event, canvas::Event::Mouse(mouse::Event::ButtonReleased(_)));
                    if commit {
                        state.example_drag = None;
                    }
                    return Some(
                        Action::publish((self.on_example.as_ref()?)(ExampleEvent::Resize(
                            id, range, commit,
                        )))
                        .and_capture(),
                    );
                }
                canvas::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                })
                | canvas::Event::Mouse(mouse::Event::CursorLeft) => {
                    state.example_drag = None;
                    return Some(
                        Action::publish((self.on_example.as_ref()?)(ExampleEvent::CancelResize))
                            .and_capture(),
                    );
                }
                _ => return Some(Action::capture()),
            }
        }
        match event {
            canvas::Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
            | canvas::Event::Window(iced::window::Event::Unfocused)
                if state.pan_x.is_some() =>
            {
                state.pan_x = None;
                Some(Action::publish((self.on_event)(TimelineEvent::PanCancel)).and_capture())
            }
            canvas::Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) if state.dragging || state.pan_x.is_some() => {
                state.dragging = false;
                state.selection_anchor = None;
                state.pan_x = None;
                Some(Action::request_redraw().and_capture())
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let time = crate::editor_drawing::visible_boundary(
                    self.viewport,
                    position?.x,
                    bounds.width,
                );
                Some(
                    Action::publish((self.on_context.as_ref()?)(cursor.position()?, time))
                        .and_capture(),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)) => {
                state.pan_x = Some(position?.x);
                state.pan_epoch = self.viewport.middle_pan_epoch();
                Some(Action::publish((self.on_event)(TimelineEvent::PanStart)).and_capture())
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let position = position?;
                if state.modifiers.alt() {
                    state.zoom_drag =
                        Some(ZoomDrag::begin(self.viewport, position.x, bounds.width));
                    return Some(Action::request_redraw().and_capture());
                }
                if let Some(handle) = self.example_handle(position, bounds.width) {
                    state.example_drag = Some(handle);
                    return Some(
                        Action::publish((self.on_example.as_ref()?)(ExampleEvent::Resize(
                            handle.0, handle.1, false,
                        )))
                        .and_capture(),
                    );
                }
                if position.y <= 22.0 {
                    let time = crate::editor_drawing::visible_boundary(
                        self.viewport,
                        position.x,
                        bounds.width,
                    );
                    if let Some(label) = self
                        .examples
                        .iter()
                        .rev()
                        .find(|label| label.range.start <= time && time < label.range.end)
                    {
                        return Some(
                            Action::publish((self.on_example.as_ref()?)(ExampleEvent::Select(
                                label.id,
                            )))
                            .and_capture(),
                        );
                    }
                }
                state.dragging = true;
                state.anchor_x = position.x;
                let sample = self.viewport.sample_at(position.x, bounds.width);
                if self.selecting || !self.ruler {
                    state.selection_anchor = Some(sample);
                }
                Some(Action::publish((self.on_event)(TimelineEvent::Seek(sample))).and_capture())
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.pan_x.is_some() => {
                let x = cursor.position_from(bounds.position())?.x;
                let delta_x = x - state.pan_x.replace(x)?;
                Some(
                    Action::publish((self.on_event)(TimelineEvent::Pan {
                        delta_x,
                        width: bounds.width,
                    }))
                    .and_capture(),
                )
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging => {
                let position = cursor.position_from(bounds.position())?;
                if (position.x - state.anchor_x).abs() < 3.0 {
                    return Some(Action::capture());
                }
                if let Some(anchor) = state.selection_anchor {
                    return Some(
                        Action::publish((self.on_event)(TimelineEvent::Select(
                            anchor,
                            self.viewport.sample_at(position.x, bounds.width),
                        )))
                        .and_capture(),
                    );
                }
                Some(
                    Action::publish((self.on_event)(TimelineEvent::Drag(
                        self.viewport.sample_at(position.x, bounds.width),
                    )))
                    .and_capture(),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.dragging =>
            {
                state.dragging = false;
                let position = cursor.position_from(bounds.position())?;
                if (position.x - state.anchor_x).abs() < 3.0 {
                    state.selection_anchor = None;
                    // Mouse-down already sought; locked scrolling changes the time beneath this pixel.
                    return Some(Action::capture());
                }
                if let Some(anchor) = state.selection_anchor.take() {
                    let end = self.viewport.sample_at(position.x, bounds.width);
                    if anchor == end {
                        return Some(
                            Action::publish((self.on_event)(TimelineEvent::Seek(end)))
                                .and_capture(),
                        );
                    }
                    if let Some(on_selection) = &self.on_selection {
                        return Some(
                            Action::publish(on_selection(
                                anchor.min(end),
                                anchor.max(end),
                                cursor.position()?,
                            ))
                            .and_capture(),
                        );
                    }
                    return Some(
                        Action::publish((self.on_event)(TimelineEvent::Select(anchor, end)))
                            .and_capture(),
                    );
                }
                Some(
                    Action::publish((self.on_event)(TimelineEvent::DragEnd(
                        self.viewport.sample_at(position.x, bounds.width),
                    )))
                    .and_capture(),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle))
                if state.pan_x.is_some() =>
            {
                state.pan_x = None;
                Some(Action::publish((self.on_event)(TimelineEvent::PanEnd)).and_capture())
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let handle = position
                    .and_then(|point| self.example_handle(point, bounds.width))
                    .map(|(id, _, left)| (id, left));
                if handle != state.hovered_example_handle {
                    state.hovered_example_handle = handle;
                    Some(Action::request_redraw())
                } else {
                    None
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorLeft) => {
                state.dragging = false;
                state.selection_anchor = None;
                if state.pan_x.take().is_some() {
                    return Some(
                        Action::publish((self.on_event)(TimelineEvent::PanCancel)).and_capture(),
                    );
                }
                state
                    .hovered_example_handle
                    .take()
                    .map(|_| Action::request_redraw())
            }
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let position = position?;
                let direction = match delta {
                    mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => {
                        *y
                    }
                };
                let event = TimelineEvent::Zoom {
                    cursor_x: position.x,
                    width: bounds.width,
                    direction,
                };
                Some(Action::publish((self.on_event)(event)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let _draw = crate::performance::measure(crate::performance::Metric::WaveformDraw);
        let appearance = crate::appearance::Appearance::from_theme(theme);
        let colors = appearance.colors();
        if !state
            .waveform_key
            .borrow()
            .as_ref()
            .is_some_and(|key| self.waveform_matches(key, appearance))
        {
            *state.waveform_key.borrow_mut() = Some(self.waveform_key(appearance));
            state.shading.clear();
            state.waveform.clear();
        }
        if !state
            .label_key
            .borrow()
            .as_ref()
            .is_some_and(|key| self.labels_match(key, appearance))
        {
            *state.label_key.borrow_mut() = Some(self.label_key(appearance));
            state.labels.clear();
        }
        let shading = state.shading.draw(renderer, bounds.size(), |frame| {
            self.draw_attenuation(frame, &colors);
        });
        let mut selected = canvas::Frame::new(renderer, bounds.size());
        if let Some((start, end)) = self.viewport.selection() {
            let left = self.viewport.x_for_sample(start, bounds.width).max(0.0);
            let right = self
                .viewport
                .x_for_sample(end, bounds.width)
                .min(bounds.width);
            if right > left {
                selected.fill(
                    &canvas::Path::rectangle(
                        Point::new(left, 0.0),
                        Size::new(right - left, bounds.height),
                    ),
                    colors.selection,
                );
            }
        }
        let waveform = state.waveform.draw(renderer, bounds.size(), |frame| {
            let _build = crate::performance::measure(crate::performance::Metric::WaveformRebuild);
            if self.ruler {
                self.draw_ruler(frame, &colors);
            } else {
                self.draw_waveform(frame, &colors);
            }
        });
        let labels = state.labels.draw(renderer, bounds.size(), |frame| {
            self.draw_labels(frame, &colors);
        });
        let mut overlay = canvas::Frame::new(renderer, bounds.size());
        self.draw_handles(&mut overlay, &colors, bounds, cursor);
        let playhead_x = self
            .viewport
            .x_for_sample(self.viewport.playhead(), bounds.width);
        if (0.0..=bounds.width).contains(&playhead_x) {
            overlay.stroke(
                &canvas::Path::line(
                    Point::new(playhead_x, 0.0),
                    Point::new(playhead_x, bounds.height),
                ),
                canvas::Stroke::default()
                    .with_width(2.0)
                    .with_color(colors.playhead),
            );
        }
        if let Some(drag) = &state.zoom_drag {
            drag.draw(&mut overlay, bounds.height, theme);
        }
        vec![
            shading,
            selected.into_geometry(),
            waveform,
            labels,
            overlay.into_geometry(),
        ]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.zoom_drag.is_some() || (state.modifiers.alt() && cursor.is_over(bounds)) {
            mouse::Interaction::Crosshair
        } else if state.example_drag.is_some()
            || cursor
                .position_in(bounds)
                .is_some_and(|point| self.example_handle(point, bounds.width).is_some())
        {
            mouse::Interaction::ResizingHorizontally
        } else if state.dragging || state.pan_x.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_track_invalidates_the_cached_peak_color() {
        let viewport = TimelineViewport::new(100 * TICKS_PER_SECOND);
        let lane = TimelineCanvas::ruler(&viewport, false, |event| event);
        let key = lane.waveform_key(Appearance::Dark);
        assert!(lane.waveform_matches(&key, Appearance::Dark));
        assert!(!lane.with_track(1).waveform_matches(&key, Appearance::Dark));
    }

    #[test]
    fn middle_pan_publishes_phases_and_finishes_outside_the_canvas() {
        use canvas::Program;
        let viewport = TimelineViewport::new(100 * TICKS_PER_SECOND);
        let waveform = TimelineCanvas::ruler(&viewport, false, |event| event);
        let mut state = TimelineCanvasState::default();
        let bounds = Rectangle::new(Point::new(200.0, 100.0), Size::new(100.0, 80.0));
        let press = canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle));
        let release = canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle));
        let cursor = mouse::Cursor::Available(Point::new(220.0, 140.0));
        assert!(matches!(
            waveform
                .update(&mut state, &press, bounds, cursor)
                .unwrap()
                .into_inner()
                .0,
            Some(TimelineEvent::PanStart)
        ));
        let moved = Point::new(245.0, 140.0);
        let movement = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::CursorMoved { position: moved }),
                bounds,
                mouse::Cursor::Available(moved),
            )
            .unwrap()
            .into_inner();
        assert!(
            matches!(movement.0, Some(TimelineEvent::Pan { delta_x, width }) if delta_x == 25.0 && width == 100.0)
        );
        assert_eq!(movement.2, iced::event::Status::Captured);
        assert!(matches!(
            waveform
                .update(
                    &mut state,
                    &release,
                    bounds,
                    mouse::Cursor::Available(Point::new(450.0, 300.0))
                )
                .unwrap()
                .into_inner()
                .0,
            Some(TimelineEvent::PanEnd)
        ));
        assert!(state.pan_x.is_none());
        assert!(
            waveform
                .update(&mut state, &release, bounds, cursor)
                .is_none()
        );
        assert!(state.selection_anchor.is_none());

        let escape = canvas::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            modified_key: keyboard::Key::Named(keyboard::key::Named::Escape),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        });
        for cancellation in [
            escape,
            canvas::Event::Window(iced::window::Event::Unfocused),
            canvas::Event::Mouse(mouse::Event::CursorLeft),
        ] {
            waveform.update(&mut state, &press, bounds, cursor);
            assert!(matches!(
                waveform
                    .update(&mut state, &cancellation, bounds, cursor)
                    .unwrap()
                    .into_inner()
                    .0,
                Some(TimelineEvent::PanCancel)
            ));
            assert!(state.pan_x.is_none());
            assert!(
                waveform
                    .update(&mut state, &release, bounds, cursor)
                    .is_none()
            );
        }
    }

    #[test]
    fn global_middle_pan_cleanup_invalidates_a_canvas_that_missed_release() {
        use canvas::Program;
        let mut viewport = TimelineViewport::new(100 * TICKS_PER_SECOND);
        let mut state = TimelineCanvasState::default();
        let bounds = Rectangle::with_size(Size::new(100.0, 80.0));
        let point = Point::new(40.0, 20.0);
        let cursor = mouse::Cursor::Available(point);
        TimelineCanvas::ruler(&viewport, false, |event| event).update(
            &mut state,
            &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)),
            bounds,
            cursor,
        );
        viewport.begin_middle_pan(crate::timeline::PlaybackScroll::Locked);
        viewport.cancel_middle_pan(crate::timeline::PlaybackScroll::Locked);
        let action = TimelineCanvas::ruler(&viewport, false, |event| event).update(
            &mut state,
            &canvas::Event::Mouse(mouse::Event::CursorMoved { position: point }),
            bounds,
            cursor,
        );
        assert!(action.is_none());
        assert!(state.pan_x.is_none());
    }

    #[test]
    fn selection_edges_only_mark_real_boundaries_inside_the_viewport() {
        let mut viewport = TimelineViewport::new(100 * TICKS_PER_SECOND);
        viewport.fit_range(40 * TICKS_PER_SECOND, 60 * TICKS_PER_SECOND);
        assert_eq!(visible_selection_edges(&viewport, 240.0), [None, None]);
        for (range, expected) in [
            ((10, 50), [None, Some(120.0)]),
            ((50, 90), [Some(120.0), None]),
            ((10, 90), [None, None]),
            ((38, 62), [Some(0.0), Some(240.0)]),
            ((50, 50), [None, None]),
        ] {
            viewport.set_selection(Some((
                range.0 * TICKS_PER_SECOND,
                range.1 * TICKS_PER_SECOND,
            )));
            assert_eq!(visible_selection_edges(&viewport, 240.0), expected);
        }
        viewport.set_selection(Some((40 * TICKS_PER_SECOND, 60 * TICKS_PER_SECOND)));
        for width in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(visible_selection_edges(&viewport, width), [None, None]);
        }
    }

    #[test]
    fn example_handle_hover_redraws_without_editing_or_continuous_frames() {
        use canvas::Program;
        let viewport = TimelineViewport::new(TICKS_PER_SECOND);
        let labels = [crate::ReferenceLabel {
            id: 7,
            range: crate::TimeRange::new(TICKS_PER_SECOND / 4, TICKS_PER_SECOND * 3 / 4).unwrap(),
            active_speakers: vec![],
            sources: vec![],
            reference_track: None,
        }];
        let waveform = TimelineCanvas::ruler(&viewport, false, |event| event).with_examples(
            &labels,
            Some(7),
            None,
            |_| unreachable!(),
        );
        let mut state = TimelineCanvasState::default();
        let bounds = Rectangle::with_size(Size::new(400.0, 80.0));
        let point = Point::new(100.0, 10.0);
        let event = canvas::Event::Mouse(mouse::Event::CursorMoved { position: point });
        let cursor = mouse::Cursor::Available(point);
        let (message, redraw, capture) = waveform
            .update(&mut state, &event, bounds, cursor)
            .unwrap()
            .into_inner();
        assert!(message.is_none());
        assert_eq!(redraw, iced::window::RedrawRequest::NextFrame);
        assert_eq!(capture, iced::event::Status::Ignored);
        assert_eq!(
            waveform.mouse_interaction(&state, bounds, cursor),
            mouse::Interaction::ResizingHorizontally
        );
        assert!(
            waveform
                .update(&mut state, &event, bounds, cursor)
                .is_none()
        );
        assert!(
            waveform
                .update(
                    &mut state,
                    &canvas::Event::Mouse(mouse::Event::CursorLeft),
                    bounds,
                    mouse::Cursor::Unavailable
                )
                .unwrap()
                .into_inner()
                .0
                .is_none()
        );
        assert!(state.example_drag.is_none());
        assert!(state.selection_anchor.is_none());
    }

    #[test]
    fn alt_drag_fits_without_seek_or_label_and_control_wheel_zooms() {
        use canvas::Program;
        let cache = WaveformCache::from_samples(&[0.0; 48000], 48000);
        let mut viewport = TimelineViewport::new(10 * TICKS_PER_SECOND);
        viewport.set_selection(Some((1, 2)));
        let labels = [crate::ReferenceLabel {
            id: 7,
            range: crate::TimeRange::new(2 * TICKS_PER_SECOND, 4 * TICKS_PER_SECOND).unwrap(),
            active_speakers: vec![],
            sources: vec![],
            reference_track: None,
        }];
        let waveform = TimelineCanvas::waveform(&cache, &viewport, |event| event, None, false)
            .with_examples(&labels, Some(7), None, |_| {
                panic!("Alt must precede reference handles")
            })
            .with_selection(|_, _, _| panic!("Alt must not label"));
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(100.0, 80.0));
        let mut state = TimelineCanvasState::default();
        waveform.update(
            &mut state,
            &canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::ALT)),
            bounds,
            mouse::Cursor::Unavailable,
        );
        let start = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                bounds,
                mouse::Cursor::Available(Point::new(20.0, 10.0)),
            )
            .unwrap()
            .into_inner();
        assert!(start.0.is_none());
        let end = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                bounds,
                mouse::Cursor::Available(Point::new(40.0, 10.0)),
            )
            .unwrap()
            .into_inner();
        assert!(
            matches!(end.0, Some(TimelineEvent::FitRange(a, b)) if a.abs_diff(2 * TICKS_PER_SECOND) < 10 && b.abs_diff(4 * TICKS_PER_SECOND) < 10),
            "{end:?}"
        );
        assert_eq!(viewport.selection(), Some((1, 2)));
        let escape = canvas::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            modified_key: keyboard::Key::Named(keyboard::key::Named::Escape),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::ALT,
            text: None,
            repeat: false,
        });
        for cancellation in [escape, canvas::Event::Mouse(mouse::Event::CursorLeft)] {
            waveform.update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                bounds,
                mouse::Cursor::Available(Point::new(20.0, 10.0)),
            );
            let cancel = waveform
                .update(
                    &mut state,
                    &cancellation,
                    bounds,
                    mouse::Cursor::Available(Point::new(40.0, 10.0)),
                )
                .unwrap()
                .into_inner();
            assert!(cancel.0.is_none());
            assert_eq!(cancel.2, iced::event::Status::Captured);
            assert!(
                waveform
                    .update(
                        &mut state,
                        &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                        bounds,
                        mouse::Cursor::Available(Point::new(40.0, 10.0))
                    )
                    .is_none()
            );
        }
        waveform.update(
            &mut state,
            &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(20.0, 10.0)),
        );
        let tiny = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                bounds,
                mouse::Cursor::Available(Point::new(21.0, 10.0)),
            )
            .unwrap()
            .into_inner();
        assert!(tiny.0.is_none());
        waveform.update(
            &mut state,
            &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(20.0, 60.0)),
        );
        waveform.update(
            &mut state,
            &canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(
                keyboard::Modifiers::empty(),
            )),
            bounds,
            mouse::Cursor::Unavailable,
        );
        waveform.update(
            &mut state,
            &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(21.0, 60.0)),
        );
        let normal = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                bounds,
                mouse::Cursor::Available(Point::new(60.0, 60.0)),
            )
            .unwrap()
            .into_inner();
        assert!(matches!(normal.0, Some(TimelineEvent::Seek(_))));
        waveform.update(
            &mut state,
            &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(60.0, 60.0)),
        );
        waveform.update(
            &mut state,
            &canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::CTRL)),
            bounds,
            mouse::Cursor::Unavailable,
        );
        let wheel = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
                }),
                bounds,
                mouse::Cursor::Available(Point::new(20.0, 10.0)),
            )
            .unwrap()
            .into_inner();
        assert!(matches!(wheel.0, Some(TimelineEvent::Zoom { .. })));
    }

    #[test]
    fn example_handles_preview_commit_clamp_and_cancel_without_creating_labels() {
        use canvas::Program;
        #[derive(Debug)]
        enum Input {
            Timeline(TimelineEvent),
            Example(ExampleEvent),
        }
        let ticks = TICKS_PER_SECOND;
        let cache = WaveformCache::from_samples(&[0.0; 48000], 48000);
        let viewport = TimelineViewport::new(ticks);
        let labels = [crate::ReferenceLabel {
            id: 7,
            range: crate::TimeRange::new(ticks / 4, ticks * 3 / 4).unwrap(),
            active_speakers: vec![crate::SpeakerId(1)],
            sources: vec![],
            reference_track: None,
        }];
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(400.0, 80.0));
        let waveform = TimelineCanvas::waveform(&cache, &viewport, Input::Timeline, None, false)
            .with_examples(&labels, Some(7), None, Input::Example);
        let mut state = TimelineCanvasState::default();
        let update = |state: &mut TimelineCanvasState, event, x, y| {
            waveform
                .update(
                    state,
                    &canvas::Event::Mouse(event),
                    bounds,
                    mouse::Cursor::Available(Point::new(x, y)),
                )
                .unwrap()
                .into_inner()
        };
        let press = update(
            &mut state,
            mouse::Event::ButtonPressed(mouse::Button::Left),
            100.0,
            40.0,
        );
        assert!(matches!(
            press.0,
            Some(Input::Example(ExampleEvent::Resize(7, _, false)))
        ));
        let moved = update(
            &mut state,
            mouse::Event::CursorMoved {
                position: Point::new(390.0, 40.0),
            },
            390.0,
            40.0,
        );
        assert!(
            matches!(moved.0, Some(Input::Example(ExampleEvent::Resize(7, range, false))) if range.start == ticks / 2 && range.end == ticks * 3 / 4)
        );
        let release = update(
            &mut state,
            mouse::Event::ButtonReleased(mouse::Button::Left),
            -20.0,
            40.0,
        );
        assert!(
            matches!(release.0, Some(Input::Example(ExampleEvent::Resize(7, range, true))) if range.start == 0 && range.end == ticks * 3 / 4)
        );
        assert_eq!(release.2, iced::event::Status::Captured);
        assert!(state.example_drag.is_none());
        let _ = update(
            &mut state,
            mouse::Event::ButtonPressed(mouse::Button::Left),
            300.0,
            40.0,
        );
        let release = update(
            &mut state,
            mouse::Event::ButtonReleased(mouse::Button::Left),
            450.0,
            40.0,
        );
        assert!(
            matches!(release.0, Some(Input::Example(ExampleEvent::Resize(7, range, true))) if range.end == ticks)
        );
        let _ = update(
            &mut state,
            mouse::Event::ButtonPressed(mouse::Button::Left),
            100.0,
            40.0,
        );
        let cancel = update(&mut state, mouse::Event::CursorLeft, 100.0, 40.0);
        assert!(matches!(
            cancel.0,
            Some(Input::Example(ExampleEvent::CancelResize))
        ));
        let selected = update(
            &mut state,
            mouse::Event::ButtonPressed(mouse::Button::Left),
            200.0,
            10.0,
        );
        assert!(matches!(
            selected.0,
            Some(Input::Example(ExampleEvent::Select(7)))
        ));
        let seek = update(
            &mut state,
            mouse::Event::ButtonPressed(mouse::Button::Left),
            200.0,
            40.0,
        );
        assert!(matches!(
            seek.0,
            Some(Input::Timeline(TimelineEvent::Seek(_)))
        ));
    }

    #[test]
    fn locked_click_seeks_once_even_when_the_view_moves_before_release() {
        use crate::timeline::PlaybackScroll;
        use canvas::Program;
        fn make_canvas<'a>(
            view: &'a TimelineViewport,
            cache: &'a WaveformCache,
            ruler: bool,
        ) -> TimelineCanvas<'a, TimelineEvent> {
            if ruler {
                TimelineCanvas::ruler(view, false, |event| event)
            } else {
                TimelineCanvas::waveform(cache, view, |event| event, None, false)
            }
        }
        let cache = WaveformCache::from_samples(&[0.0; 48000], 48000);
        for ruler in [false, true] {
            for jitter in [0.0, 1.0, -1.0] {
                let mut viewport = TimelineViewport::new(100 * TICKS_PER_SECOND);
                for _ in 0..6 {
                    viewport.zoom_at(0.0, 1000.0, 1.0);
                }
                viewport.seek(viewport.sample_at(250.0, 1000.0));
                viewport.lock_playhead();
                let target = viewport.sample_at(750.0, 1000.0);
                let bounds = Rectangle::new(Point::ORIGIN, Size::new(1000.0, 80.0));
                let mut state = TimelineCanvasState::default();
                let press = make_canvas(&viewport, &cache, ruler)
                    .update(
                        &mut state,
                        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                        bounds,
                        mouse::Cursor::Available(Point::new(750.0, 40.0)),
                    )
                    .unwrap()
                    .into_inner();
                assert!(matches!(press.0, Some(TimelineEvent::Seek(time)) if time == target));
                viewport.seek(target);
                viewport.follow_playhead(PlaybackScroll::Locked);
                assert_ne!(viewport.sample_at(750.0, 1000.0), target);
                let cursor = mouse::Cursor::Available(Point::new(750.0 + jitter, 40.0));
                let moved = make_canvas(&viewport, &cache, ruler)
                    .update(
                        &mut state,
                        &canvas::Event::Mouse(mouse::Event::CursorMoved {
                            position: Point::new(750.0 + jitter, 40.0),
                        }),
                        bounds,
                        cursor,
                    )
                    .unwrap()
                    .into_inner();
                assert!(moved.0.is_none(), "click jitter must not seek again");
                let release = make_canvas(&viewport, &cache, ruler)
                    .update(
                        &mut state,
                        &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                        bounds,
                        cursor,
                    )
                    .unwrap()
                    .into_inner();
                assert!(
                    release.0.is_none(),
                    "release must not remap the click through the shifted view"
                );
                assert_eq!(release.2, iced::event::Status::Captured);
                assert!(!state.dragging);
                assert!(state.selection_anchor.is_none());
            }
        }
    }

    #[test]
    fn plain_waveform_click_seeks_and_drag_release_opens_label_actions() {
        use canvas::Program;
        #[derive(Debug)]
        enum Input {
            Timeline(TimelineEvent),
            Context(Point, u64),
            Selection(TimePosition, TimePosition, Point),
        }
        let cache = WaveformCache::from_samples(&[0.0; 48000], 48000);
        let viewport = TimelineViewport::new(TICKS_PER_SECOND);
        let waveform = TimelineCanvas::waveform(&cache, &viewport, Input::Timeline, None, false)
            .with_context(Input::Context)
            .with_selection(Input::Selection);
        let bounds = Rectangle::new(Point::new(10.0, 20.0), iced::Size::new(100.0, 80.0));
        let mut state = TimelineCanvasState::default();
        let click = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                bounds,
                mouse::Cursor::Available(Point::new(35.0, 40.0)),
            )
            .unwrap()
            .into_inner();
        assert!(
            matches!(click.0, Some(Input::Timeline(TimelineEvent::Seek(a))) if a == TICKS_PER_SECOND/4)
        );
        let drag = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::CursorMoved {
                    position: Point::new(85.0, 40.0),
                }),
                bounds,
                mouse::Cursor::Available(Point::new(85.0, 40.0)),
            )
            .unwrap()
            .into_inner();
        assert!(
            matches!(drag.0, Some(Input::Timeline(TimelineEvent::Select(a,b))) if a == TICKS_PER_SECOND/4 && b == TICKS_PER_SECOND*3/4)
        );
        let context = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                bounds,
                mouse::Cursor::Available(Point::new(85.0, 40.0)),
            )
            .unwrap()
            .into_inner();
        assert!(
            matches!(context.0, Some(Input::Selection(start, end, point)) if start == TICKS_PER_SECOND/4 && end == TICKS_PER_SECOND*3/4 && point == Point::new(85.0,40.0))
        );
        assert_eq!(context.2, iced::event::Status::Captured);
        let context = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
                bounds,
                mouse::Cursor::Available(Point::new(85.0, 40.0)),
            )
            .unwrap()
            .into_inner();
        assert!(
            matches!(context.0, Some(Input::Context(point, time)) if point == Point::new(85.0,40.0) && time == TICKS_PER_SECOND * 3 / 4)
        );
        assert_eq!(context.2, iced::event::Status::Captured);
        let _ = waveform.update(
            &mut state,
            &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(35.0, 40.0)),
        );
        let short_drag = waveform
            .update(
                &mut state,
                &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                bounds,
                mouse::Cursor::Available(Point::new(36.0, 40.0)),
            )
            .unwrap()
            .into_inner();
        assert!(short_drag.0.is_none());
        assert_eq!(short_drag.2, iced::event::Status::Captured);
    }

    #[test]
    fn processed_bucket_bounds_cover_changing_gain_for_both_sample_signs() {
        assert_eq!(processed_peak((-0.8, 0.6), (0.25, 1.0)), (-0.8, 0.6));
        assert_eq!(processed_peak((0.2, 0.8), (0.25, 1.0)), (0.05, 0.8));
        assert_eq!(processed_peak((-0.8, -0.2), (0.25, 1.0)), (-0.8, -0.05));
        assert_eq!(processed_peak((-0.8, 0.6), (0.5, 0.5)), (-0.4, 0.3));
        assert_eq!(processed_peak((0.0, 0.0), (0.25, 1.0)), (0.0, 0.0));
    }
}
