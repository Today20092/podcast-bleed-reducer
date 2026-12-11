//! Source-time Session workspace. Transport remains in the host.
use crate::{
    ListenMode, ProbeParams,
    runtime::{GuiState, RuntimeStatus},
    session_mode::{AnalysisGainView, GainDetail, SessionCapture, SessionView},
};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use nice_plug::{context::gui::ParamSetter, prelude::*};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TEXT: Color32 = Color32::from_rgb(228, 231, 235);
const MUTED: Color32 = Color32::from_rgb(173, 181, 192);
const TEAL: Color32 = Color32::from_rgb(111, 190, 183);
const BLUE: Color32 = Color32::from_rgb(119, 155, 199);
const BORDER: Color32 = Color32::from_rgb(61, 67, 76);
const ERROR: Color32 = Color32::from_rgb(219, 139, 139);
// Match the desktop's Analysis gain and attenuation layers.
const GAIN: Color32 = Color32::from_rgb(210, 130, 245);
const ATTENUATION: Color32 = Color32::from_rgb(220, 65, 65);

#[derive(Clone, Copy)]
enum Navigation {
    Fit,
    Selection,
    In,
    Out,
    Earlier,
    Later,
    Center,
}
impl Navigation {
    const ALL: [Self; 7] = [
        Self::Fit,
        Self::Selection,
        Self::Out,
        Self::In,
        Self::Earlier,
        Self::Later,
        Self::Center,
    ];
    fn control(self) -> (&'static str, &'static str, egui::Key) {
        match self {
            Self::Fit => (
                "Fit captured",
                "Fit captured history · Home",
                egui::Key::Home,
            ),
            Self::Selection => ("Fit selection", "Fit selected range · F", egui::Key::F),
            Self::Out => ("Zoom out", "Zoom out · Minus", egui::Key::Minus),
            Self::In => ("Zoom in", "Zoom in · Plus", egui::Key::Plus),
            Self::Earlier => ("Earlier", "Pan earlier · Left", egui::Key::ArrowLeft),
            Self::Later => ("Later", "Pan later · Right", egui::Key::ArrowRight),
            Self::Center => ("Center", "Center on DAW playhead · C", egui::Key::C),
        }
    }
}

#[derive(Default)]
pub struct SessionUi {
    capture_id: usize,
    viewport: Option<(i64, i64)>,
    selection: Option<(i64, i64)>,
    drag_anchor: Option<i64>,
    selection_before_drag: Option<(i64, i64)>,
    overlap: u8,
    clear_armed: bool,
    error: Option<String>,
    replacement: Option<(i64, i64, u8)>,
    last_view: Option<SessionView>,
    last_query: Option<(Option<(i64, i64)>, usize)>,
    last_refresh: Option<Instant>,
    pan_anchor: Option<(f32, i64, i64)>,
    range_zoom: bool,
    zoom_range: Option<(i64, i64)>,
    playhead: Option<i64>,
    follow: u8,
    manual_navigation: Option<Instant>,
    catch_up: Option<CatchUp>,
    reduced_motion: bool,
    sound_indicators: [Option<SoundIndicator>; 3],
    analysis_gain: Option<AnalysisGainView>,
    gain_query: Option<(u64, i64, i64, usize, u8)>,
    gain_refresh: Option<Instant>,
}

struct CatchUp {
    began: f64,
    from: (i64, i64),
    target: (i64, i64),
}

struct SoundIndicator {
    from: f32,
    target: f32,
    began: f64,
}

impl SoundIndicator {
    fn value(&self, now: f64) -> f32 {
        let progress = ((now - self.began) / 0.110).clamp(0.0, 1.0) as f32;
        if progress >= 1.0 {
            self.target
        } else {
            self.from + (self.target - self.from) * (1.0 - (1.0 - progress).powi(3))
        }
    }
}

fn set<P: Param>(setter: Option<&ParamSetter<'_>>, parameter: &P, value: P::Plain) {
    if let Some(setter) = setter {
        setter.begin_set_parameter(parameter);
        setter.set_parameter(parameter, value);
        setter.end_set_parameter(parameter);
    }
}

fn time(sample: i64, rate: u32) -> String {
    let seconds = sample as f64 / f64::from(rate.max(1));
    let magnitude = seconds.abs();
    format!(
        "{}{:02}:{:05.2}",
        if seconds < 0.0 { "−" } else { "" },
        (magnitude / 60.0).floor() as u64,
        magnitude % 60.0,
    )
}

fn label_name(mask: u8) -> String {
    if mask == 0 {
        "Room".into()
    } else {
        (0..8)
            .filter(|&index| mask & (1_u8 << index) != 0)
            .map(|index| format!("Mic {}", index + 1))
            .collect::<Vec<_>>()
            .join(" + ")
    }
}

fn ordered(a: i64, b: i64) -> Option<(i64, i64)> {
    (a != b).then_some((a.min(b), a.max(b)))
}

fn sample_at(x: f32, plot: Rect, start: i64, end: i64) -> i64 {
    let fraction = ((x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0);
    let offset = (f64::from(fraction) * (i128::from(end) - i128::from(start)) as f64).round();
    (i128::from(start) + offset as i128).clamp(i128::from(start), i128::from(end)) as i64
}

impl SessionUi {
    pub(crate) fn editor_closed(&mut self) {
        self.catch_up = None;
        self.sound_indicators = Default::default();
        self.cancel_gesture();
    }

    fn cancel_gesture(&mut self) {
        if self.drag_anchor.take().is_some() {
            self.selection = self.selection_before_drag;
        }
        self.selection_before_drag = None;
        self.pan_anchor = None;
        self.range_zoom = false;
        self.zoom_range = None;
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        params: &ProbeParams,
        setter: Option<&ParamSetter<'_>>,
        state: &GuiState,
    ) {
        if !ui.is_visible() {
            self.editor_closed();
            return;
        }
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, Color32::from_rgb(32, 34, 38));
        // Contract outer margin is 16; vertical stays tighter so compact keeps Analyze reachable.
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| self.body(ui, params, setter, state));
    }

    fn body(
        &mut self,
        ui: &mut egui::Ui,
        params: &ProbeParams,
        setter: Option<&ParamSetter<'_>>,
        state: &GuiState,
    ) {
        let capture = state.capture.lock().clone();
        let identity = capture
            .as_ref()
            .map_or(0, |capture| Arc::as_ptr(capture) as usize);
        if self.capture_id != identity {
            *self = Self {
                capture_id: identity,
                ..Self::default()
            };
        }
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(if cfg!(cleanslate_podcast) {
                    "CleanSlate Podcast"
                } else {
                    "CleanSlate"
                })
                .size(22.0),
            );
            ui.label(egui::RichText::new("Session").color(TEAL));
            ui.add_space((ui.available_width() - 3.0 * 94.0 - 24.0).max(0.0));
            for (mode, title) in [
                (ListenMode::Original, "Original"),
                (ListenMode::Processed, "Processed"),
                (ListenMode::Removed, "Removed"),
            ] {
                if ui
                    .add(
                        egui::Button::new(title)
                            .selected(params.listen.value() == mode)
                            .min_size(egui::vec2(94.0, 30.0)),
                    )
                    .clicked()
                {
                    set(setter, &params.listen, mode);
                }
            }
        });
        ui.add_space(3.0);
        ui.separator();
        #[cfg(cleanslate_podcast)]
        if *params.product_state_rejected.lock() {
            ui.colored_label(ERROR, "State was not loaded: this is not supported Podcast state. The instance was disconnected. Reopen the original project with its original plugin; configure Podcast separately.");
        }
        let mut reassigned = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Group");
            let mut group = params.group.value();
            if ui.add(egui::DragValue::new(&mut group).range(0..=8))
                .on_hover_text("Use the same group on every participating microphone. Zero disconnects this instance.")
                .changed()
            {
                set(setter, &params.group, group);
                reassigned = true;
            }
            ui.label("This microphone");
            let mut member = params.member.value();
            if ui.add(egui::DragValue::new(&mut member).range(1..=8))
                .on_hover_text("Use a different microphone number on each track.")
                .changed()
            {
                set(setter, &params.member, member);
                reassigned = true;
            }
            ui.separator();
            ui.label(egui::RichText::new("Play in your DAW to capture input.").color(MUTED));
        });
        ui.add_space(6.0);
        if reassigned {
            self.viewport = None;
            self.selection = None;
            return;
        }
        if state.status.load(std::sync::atomic::Ordering::Relaxed)
            == RuntimeStatus::Restarting as u8
        {
            self.empty(
                ui,
                "Waiting for the host to reconnect",
                "Save your project and reload the plugin or reopen the project if the host does not reconnect.",
            );
            return;
        }
        let Some(capture) = capture else {
            if let Some(error) = state.error.lock().as_ref() {
                self.empty(ui, "Cannot connect this Session", error);
            } else {
                self.empty(
                    ui,
                    "Connect microphone tracks",
                    "Choose one group and a unique microphone number on each instance.",
                );
            }
            return;
        };
        let columns = (ui.available_width() - 116.0).ceil().clamp(64.0, 2048.0) as usize;
        let position = state.position.load(std::sync::atomic::Ordering::Relaxed);
        let moved_back = self.playhead.is_some_and(|previous| position < previous);
        self.playhead = (position >= 0).then_some(position);
        let playing = state.playing.load(std::sync::atomic::Ordering::Relaxed);
        if !playing
            || moved_back
            || self.follow != 1
            || self.drag_anchor.is_some()
            || self.pan_anchor.is_some()
        {
            self.catch_up = None;
        }
        if playing
            && self
                .manual_navigation
                .is_none_or(|last| last.elapsed() > Duration::from_secs(1))
            && self.drag_anchor.is_none()
            && self.pan_anchor.is_none()
            && let (Some(position), Some((start, end)), Some(last)) =
                (self.playhead, self.viewport, self.last_view.as_ref())
        {
            let rate = last.rate;
            if self.follow == 2 {
                self.set_viewport(rate, position - (end - start) / 2, end - start);
            } else if self.follow == 1
                && self.catch_up.is_none()
                && (position >= end || position < start)
            {
                self.set_viewport(rate, position - (end - start) / 20, end - start);
                if !self.reduced_motion {
                    self.catch_up = Some(CatchUp {
                        began: ui.input(|input| input.time),
                        from: (start, end),
                        target: self.viewport.expect("bounded follow target"),
                    });
                    self.viewport = Some((start, end));
                }
            }
        }
        if let Some(motion) = &self.catch_up {
            let progress = ((ui.input(|input| input.time) - motion.began) / 0.250).clamp(0.0, 1.0);
            let eased = progress * progress * (3.0 - 2.0 * progress);
            let start =
                motion.from.0 + ((motion.target.0 - motion.from.0) as f64 * eased).round() as i64;
            self.viewport = Some((start, start + motion.from.1 - motion.from.0));
            if progress >= 1.0 {
                self.viewport = Some(motion.target);
                self.catch_up = None;
            } else {
                ui.ctx().request_repaint();
            }
        }
        let query = (self.viewport, columns);
        let refresh = self.last_query != Some(query)
            || self
                .last_refresh
                .is_none_or(|last| last.elapsed() >= Duration::from_millis(33));
        let fresh = refresh
            .then(|| {
                capture.view(
                    self.viewport.map(|range| range.0),
                    self.viewport.map(|range| range.1),
                    columns,
                )
            })
            .flatten();
        if fresh.is_some() {
            self.last_query = Some(query);
            self.last_refresh = Some(Instant::now());
        }
        // Capture performs disk work under its lock. Retain the last display instead of flashing empty.
        let view = fresh.or_else(|| self.last_view.take());
        let Some(mut view) = view else {
            self.empty(
                ui,
                "Your session appears here as you play",
                "Captured sections stay at their DAW timestamps across loops and seeks.",
            );
            return;
        };
        ui.scope(|ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Input history");
                for action in Navigation::ALL {
                    let (title, hint, _) = action.control();
                    let available = !matches!(action, Navigation::Selection) || self.selection.is_some();
                    let available = available && (!matches!(action, Navigation::Center) || self.playhead.is_some());
                    if ui.add_enabled(available, egui::Button::new(title).small()).on_hover_text(hint).clicked() {
                        self.navigate(action, &view);
                    }
                }
                ui.label(egui::RichText::new(format!("{} – {}", time(view.start, view.rate), time(view.end, view.rate))).small().color(MUTED));
            });
            // Include the full readiness area and wrapped shared-sound row.
            let reserved = if self.replacement.is_some() { 340.0 } else { 300.0 };
            let height = (ui.available_height() - reserved).clamp(120.0, 390.0);
            egui::ScrollArea::vertical().id_salt("session-lanes").max_height(height).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).scroll_source(egui::scroll_area::ScrollSource { scroll_bar: true, drag: egui::scroll_area::DragScroll::Never, mouse_wheel: false }).auto_shrink([false; 2]).show(ui, |ui| {
                self.waveforms(ui, &view, (view.tracks.len() as f32 * 64.0 + 52.0).max(height), Some(&capture));
            });
            self.navigator(ui, &view);
            ui.horizontal_wrapped(|ui| {
                for (mode, title) in [(0,"Follow off"), (1,"Catch up"), (2,"Lock playhead")] {
                    if ui.selectable_label(self.follow == mode, title).clicked() { self.follow = mode; }
                }
                ui.label(egui::RichText::new("Wheel zoom · Middle-drag pan · Alt-drag range").small().color(MUTED));
            });
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Select visible").on_hover_text("Select the displayed time range. Fit, zoom and navigation buttons also work with the keyboard.").clicked() {
                    self.selection = ordered(view.start, view.end);
                    self.viewport = Some((view.start, view.end));
                }
                if let Some((start, end)) = self.selection {
                    ui.label(egui::RichText::new(format!("Selection  {} – {}", time(start, view.rate), time(end, view.rate))).color(BLUE));
                    if ui.small_button("Clear selection").clicked() {
                        self.selection = None;
                    }
                } else {
                    ui.label(egui::RichText::new("Drag across a waveform to select an example.").color(MUTED));
                }
            });
            let can_label = self.selection.is_some() && !view.busy;
            ui.horizontal(|ui| {
              ui.menu_button("Label selection…", |ui| {
               ui.set_max_width(560.0);
               ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(can_label, egui::Button::new("Room")).clicked() {
                    self.apply_label(&capture, &view, Some(0));
                    ui.close();
                }
                for track in &view.tracks {
                    if track.member < 8 && ui.add_enabled(can_label, egui::Button::new(format!("Mic {} only", track.member + 1))).clicked() {
                        self.apply_label(&capture, &view, Some(1 << track.member));
                        ui.close();
                    }
                }
                if ui.add_enabled(can_label, egui::Button::new("Erase label")).clicked() {
                    self.apply_label(&capture, &view, None);
                    ui.close();
                }
            });
                    ui.label("Overlap");
                    for track in &view.tracks {
                        if track.member >= 8 { continue; }
                        let bit = 1 << track.member;
                        let mut checked = self.overlap & bit != 0;
                        if ui.checkbox(&mut checked, format!("Mic {}", track.member + 1)).changed() {
                            if checked { self.overlap |= bit; } else { self.overlap &= !bit; }
                        }
                    }
                    if ui.add_enabled(can_label && self.overlap.count_ones() >= 2, egui::Button::new("Label overlap")).clicked() {
                        self.apply_label(&capture, &view, Some(self.overlap));
                        ui.close();
                    }
                });
                ui.menu_button(format!("Examples ({})", view.labels.len()), |ui| {
                    egui::ScrollArea::vertical().id_salt("session-examples").max_height(140.0).show(ui, |ui| {
                        for label in &view.labels {
                            ui.horizontal(|ui| {
                                if ui.small_button("Show").clicked() {
                                    self.selection = Some((label.start, label.end));
                                    self.set_viewport(view.rate, label.start.saturating_sub(i64::from(view.rate)), label.end - label.start + 2 * i64::from(view.rate));
                                    ui.close();
                                }
                                ui.label(format!("{}  {} – {}", label_name(label.mask), time(label.start, view.rate), time(label.end, view.rate)));
                                if ui.add_enabled(!view.busy, egui::Button::new("Remove").small()).clicked() {
                                    self.error = capture.label(label.start, label.end, None).err();
                                }
                            });
                        }
                    });
                });
            });
            self.replacement = self.replacement.filter(|(start, end, _)| self.selection == Some((*start, *end)));
            if let Some((start, end, mask)) = self.replacement {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("Replace with {} at {}–{}?", label_name(mask), time(start, view.rate), time(end, view.rate)));
                    if ui.add_enabled(!view.busy, egui::Button::new("Replace examples")).clicked() {
                        self.error = capture.replace_label(start, end, mask).err();
                        self.replacement = None;
                    }
                    if ui.button("Keep examples").clicked() || ui.input(|input| input.key_pressed(egui::Key::Escape)) { self.replacement = None; }
                });
            }
            ui.add_space(5.0);
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!view.busy && !view.labels.is_empty(), egui::Button::new(egui::RichText::new(if view.busy { "Analyzing…" } else { "Analyze session" }).color(Color32::from_rgb(21, 34, 51))).fill(BLUE).min_size(egui::vec2(180.0, 34.0))).clicked() {
                    self.error = capture.analyze(view.settings).err();
                    if self.error.is_none() { view.busy = true; view.ready = false; view.message = "Preparing captured audio for analysis…".into(); }
                }
                if view.busy && ui.button("Cancel analysis").clicked() { capture.cancel_analysis(); }
                let mut enabled = params.enabled.value();
                if ui.add_enabled(view.ready || enabled, egui::Checkbox::new(&mut enabled, "Enable processing")).changed() {
                    set(setter, &params.enabled, enabled);
                }
                ui.label(egui::RichText::new(if view.busy { "Analysis in progress" } else if view.ready { "Analysis ready" } else { "Original audio preserved" }).color(if view.ready { TEAL } else { MUTED }));
            });
            egui::ScrollArea::vertical().id_salt("session-readiness").max_height(42.0).show(ui, |ui| {
            if let Some(error) = &self.error {
                ui.label(egui::RichText::new(error).color(ERROR));
            }
                ui.label(egui::RichText::new(&view.message).small().color(MUTED));
            });
            let mut draft = view.settings;
            ui.horizontal_wrapped(|ui| {
                ui.strong("Shared sound").on_hover_text("Sound changes take effect after Analyze; settings apply to the whole session.");
                for (index, (title, value, min, max, suffix)) in [
                    ("Reduction", &mut draft.reduction_db, -48.0, 0.0, " dB"),
                    ("Fade in", &mut draft.attack_ms, 5.0, 80.0, " ms"),
                    ("Fade out", &mut draft.release_ms, 10.0, 150.0, " ms"),
                ].into_iter().enumerate() {
                    ui.label(title);
                    ui.add(egui::DragValue::new(value).range(min..=max).suffix(suffix).fixed_decimals(1).speed(0.1));
                    self.sound_indicator(ui, index, (*value - min) / (max - min));
                }
            });
            if draft != view.settings {
                self.error = capture.set_settings(draft).err();
            }
            ui.menu_button("Shared sound & cache…", |ui| {
              egui::ScrollArea::vertical().id_salt("session-details").max_height(200.0).show(ui, |ui| {
                if ui.checkbox(&mut self.reduced_motion, "Reduced motion").on_hover_text("Local display preference. Snap indicators and Catch up; audio and shared sound values are unchanged.").changed() && self.reduced_motion
                    && let Some(motion) = self.catch_up.take() {
                        self.viewport = Some(motion.target);
                    }
                ui.label("Sound changes take effect after Analyze.");
                ui.label(egui::RichText::new("Session sound is shared; host automation is not supported in this prototype.").small().color(MUTED));
                ui.label(egui::RichText::new("Analysis uses input channel 1; the same gain is applied to both stereo channels.").small().color(MUTED));
                ui.label(egui::RichText::new("Blank spans have no captured audio. Replayed audio verifies or updates the cache. Unverified regions preserve original audio.").small().color(MUTED));
                if !self.clear_armed {
                    if ui.button("Clear captured cache…").clicked() { self.clear_armed = true; }
                } else {
                    ui.label("Clear this group's captured audio, examples and analysis? Your DAW audio stays intact.");
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!view.busy, egui::Button::new("Clear group cache")).clicked() {
                            self.error = capture.clear().err();
                            if self.error.is_none() {
                                self.viewport = None;
                                self.selection = None;
                                self.overlap = 0;
                                self.clear_armed = false;
                            }
                        }
                        if ui.button("Cancel").clicked() { self.clear_armed = false; }
                    });
                }
              });
            });
        });
        if self.viewport != query.0 {
            ui.ctx().request_repaint();
        }
        self.last_view = Some(view);
    }

    fn empty(&self, ui: &mut egui::Ui, title: &str, detail: &str) {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(
                ui.available_width(),
                ui.available_height().clamp(180.0, 350.0),
            ),
            Sense::hover(),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6.0, Color32::from_rgb(24, 27, 31));
        painter.text(
            rect.center() - egui::vec2(0.0, 18.0),
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(19.0),
            TEXT,
        );
        painter.text(
            rect.center() + egui::vec2(0.0, 17.0),
            Align2::CENTER_CENTER,
            detail,
            FontId::proportional(13.0),
            MUTED,
        );
    }

    fn apply_label(
        &mut self,
        capture: &crate::session_mode::SessionCapture,
        view: &SessionView,
        mask: Option<u8>,
    ) {
        if let Some((start, end)) = self.selection {
            self.error = capture.label(start, end, mask).err();
            self.replacement = mask
                .filter(|mask| {
                    self.error.is_some()
                        && view
                            .labels
                            .iter()
                            .any(|row| row.start < end && row.end > start && row.mask != *mask)
                })
                .map(|mask| (start, end, mask));
        }
    }

    fn sound_indicator(&mut self, ui: &mut egui::Ui, index: usize, target: f32) {
        if !target.is_finite() {
            return;
        }
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
        if !ui.is_rect_visible(rect) {
            self.sound_indicators[index] = None;
            return;
        }
        let target = target.clamp(0.0, 1.0);
        let now = ui.input(|input| input.time);
        let motion = self.sound_indicators[index].get_or_insert(SoundIndicator {
            from: target,
            target,
            began: now,
        });
        if self.reduced_motion {
            motion.from = target;
            motion.target = target;
        } else if motion.target != target {
            motion.from = motion.value(now);
            motion.target = target;
            motion.began = now;
        }
        let value = motion.value(now);
        if motion.from != motion.target && now - motion.began < 0.110 {
            ui.ctx().request_repaint();
        }
        let center = rect.center();
        let angle = (135.0 + value * 270.0).to_radians();
        let direction = egui::vec2(angle.cos(), angle.sin());
        ui.painter()
            .circle_stroke(center, 8.0, Stroke::new(1.0, BORDER));
        ui.painter().line_segment(
            [center + direction * 3.0, center + direction * 7.0],
            Stroke::new(2.0, TEAL),
        );
    }

    fn zoom(&mut self, view: &SessionView, factor: f64) {
        let anchor = self
            .selection
            .map_or((view.start + view.end) / 2, |(a, b)| (a + b) / 2)
            .clamp(view.start, view.end);
        self.zoom_at(view, factor, anchor);
    }

    fn navigate(&mut self, action: Navigation, view: &SessionView) {
        self.catch_up = None;
        match action {
            Navigation::Fit => self.viewport = None,
            Navigation::Selection => {
                if let Some((start, end)) = self.selection {
                    self.set_viewport(view.rate, start, end - start);
                }
            }
            Navigation::In => self.zoom(view, 0.8),
            Navigation::Out => self.zoom(view, 1.25),
            Navigation::Earlier => self.pan(view, -1),
            Navigation::Later => self.pan(view, 1),
            Navigation::Center => {
                if let Some(position) = self.playhead {
                    self.set_viewport(
                        view.rate,
                        position - (view.end - view.start) / 2,
                        view.end - view.start,
                    );
                }
            }
        }
        self.manual_navigation = Some(Instant::now());
    }

    fn navigator(&mut self, ui: &mut egui::Ui, view: &SessionView) {
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 18.0),
            Sense::click_and_drag(),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, Color32::from_rgb(24, 27, 31));
        let total = view.captured_end.max(view.end).max(1);
        let left = rect.left() + rect.width() * view.start as f32 / total as f32;
        let right = rect.left() + rect.width() * view.end as f32 / total as f32;
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(left, rect.top() + 3.0),
                Pos2::new(right.max(left + 4.0), rect.bottom() - 3.0),
            ),
            2.0,
            BORDER,
        );
        if (response.clicked() || response.dragged())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let center = sample_at(pointer.x, rect, 0, total);
            self.set_viewport(
                view.rate,
                center - (view.end - view.start) / 2,
                view.end - view.start,
            );
            self.manual_navigation = Some(Instant::now());
            ui.ctx().request_repaint();
        }
        response.on_hover_text("Captured timeline: click or drag to move the visible range.");
    }

    fn zoom_at(&mut self, view: &SessionView, factor: f64, anchor: i64) {
        let span = (view.end - view.start).max(1) as f64;
        let width = (span * factor).round().clamp(
            f64::from(view.rate.max(1)) / 10.0,
            f64::from(view.rate) * 7200.0,
        ) as i64;
        let fraction = (anchor - view.start) as f64 / span;
        self.set_viewport(
            view.rate,
            anchor - (fraction * width as f64).round() as i64,
            width,
        );
    }

    fn set_viewport(&mut self, rate: u32, start: i64, width: i64) {
        self.catch_up = None;
        let total = i64::from(rate.max(1)) * 7200;
        let width = width.clamp((i64::from(rate) / 10).max(1), total);
        let start = start.clamp(0, total - width);
        self.viewport = Some((start, start + width));
    }

    fn pan(&mut self, view: &SessionView, direction: i64) {
        let shift = ((i128::from(view.end) - i128::from(view.start)) * i128::from(direction) * 4
            / 5)
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
        self.set_viewport(
            view.rate,
            view.start.saturating_add(shift),
            view.end - view.start,
        );
    }

    fn refresh_analysis_gain(
        &mut self,
        capture: &Arc<SessionCapture>,
        view: &SessionView,
        columns: usize,
        member_mask: u8,
    ) {
        if member_mask == 0 {
            self.analysis_gain = None;
            self.gain_query = None;
            return;
        }
        if self
            .analysis_gain
            .as_ref()
            .is_some_and(|gain| !capture.analysis_view_is_current(gain))
        {
            self.analysis_gain = None;
            self.gain_query = None;
        }
        let revision = self.analysis_gain.as_ref().map_or(0, |gain| gain.revision);
        let query = (revision, view.start, view.end, columns, member_mask);
        let changed = self.gain_query != Some(query);
        if changed
            || self
                .gain_refresh
                .is_none_or(|last| last.elapsed() >= Duration::from_millis(33))
        {
            if let Some(gain) = capture.analysis_view(view.start, view.end, columns, member_mask) {
                self.gain_query = Some((gain.revision, view.start, view.end, columns, member_mask));
                self.analysis_gain = Some(gain);
                self.gain_refresh = Some(Instant::now());
            } else if changed {
                self.analysis_gain = None;
                self.gain_query = None;
            }
        }
    }

    fn waveforms(
        &mut self,
        ui: &mut egui::Ui,
        view: &SessionView,
        height: f32,
        capture: Option<&Arc<SessionCapture>>,
    ) {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), height),
            Sense::click_and_drag(),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6.0, Color32::from_rgb(24, 27, 31));
        painter.rect_stroke(rect, 6.0, Stroke::new(1.0, BORDER), StrokeKind::Inside);
        let plot = Rect::from_min_max(
            rect.min + egui::vec2(108.0, 27.0),
            rect.max - egui::vec2(12.0, 25.0),
        );
        if view.start >= view.end || view.tracks.is_empty() || plot.width() < 1.0 {
            return;
        }
        if response.hovered() {
            let (wheel, zoom, modifiers, pointer) = ui.input_mut(|input| {
                let wheel = input.smooth_scroll_delta;
                input.smooth_scroll_delta = Vec2::ZERO;
                (
                    wheel,
                    input.zoom_delta(),
                    input.modifiers,
                    input.pointer.hover_pos(),
                )
            });
            if let Some(pointer) = pointer {
                if wheel != Vec2::ZERO || (zoom - 1.0).abs() > f32::EPSILON {
                    self.manual_navigation = Some(Instant::now());
                }
                if (zoom - 1.0).abs() > f32::EPSILON {
                    self.zoom_at(
                        view,
                        f64::from(1.0 / zoom),
                        sample_at(pointer.x, plot, view.start, view.end),
                    );
                } else if modifiers.shift || wheel.x.abs() > wheel.y.abs() {
                    let pixels = if wheel.x != 0.0 { wheel.x } else { wheel.y };
                    let shift = (-f64::from(pixels) / f64::from(plot.width())
                        * (view.end - view.start) as f64)
                        .round() as i64;
                    self.set_viewport(
                        view.rate,
                        view.start.saturating_add(shift),
                        view.end - view.start,
                    );
                } else if wheel.y != 0.0 {
                    self.zoom_at(
                        view,
                        f64::from((-wheel.y * 0.004).exp()),
                        sample_at(pointer.x, plot, view.start, view.end),
                    );
                }
            }
            if response.double_clicked() {
                self.viewport = None;
            }
        }
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        if response.has_focus() {
            for action in Navigation::ALL {
                if ui
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, action.control().2))
                {
                    self.navigate(action, view);
                }
            }
        }
        response.context_menu(|ui| {
            for action in Navigation::ALL {
                if ui.button(action.control().1).clicked() {
                    self.navigate(action, view);
                    ui.close();
                }
            }
            ui.separator();
            ui.label("Wheel: zoom at pointer");
            ui.label("Shift+wheel / middle-drag: pan");
            ui.label("Alt+drag: zoom range");
        });
        let span = (i128::from(view.end) - i128::from(view.start)) as f64;
        let x = |sample: i64| {
            plot.left()
                + (((i128::from(sample) - i128::from(view.start)) as f64 / span) as f32
                    * plot.width())
        };
        let lane_height = plot.height() / view.tracks.len() as f32;
        let lane_rect = |index: usize| {
            let top = plot.top() + lane_height * index as f32;
            Rect::from_min_max(
                Pos2::new(rect.left(), top),
                Pos2::new(rect.right(), top + lane_height),
            )
        };
        let member_mask = view
            .tracks
            .iter()
            .enumerate()
            .filter(|(index, _)| lane_rect(*index).intersects(ui.clip_rect()))
            .fold(0, |mask, (_, track)| mask | (1 << track.member));
        if let Some(capture) = capture {
            self.refresh_analysis_gain(
                capture,
                view,
                (plot.width().ceil() as usize).clamp(1, 2048),
                member_mask,
            );
        } else {
            self.analysis_gain = None;
            self.gain_query = None;
        }
        let gains = self
            .analysis_gain
            .as_ref()
            .filter(|gain| capture.is_some_and(|capture| capture.analysis_view_is_current(gain)));
        if let Some(gains) = gains.filter(|gains| !gains.tracks.is_empty()) {
            let dense = gains
                .tracks
                .iter()
                .flat_map(|track| &track.columns)
                .any(|column| column.detail == GainDetail::TooDense);
            painter.text(
                Pos2::new(rect.left() + 13.0, rect.top() + 5.0),
                Align2::LEFT_TOP,
                if dense {
                    "Analysis gain\nZoom in for detail"
                } else {
                    "Analysis gain"
                },
                FontId::proportional(11.0),
                GAIN,
            );
        }
        for step in 0..=5 {
            let xx = plot.left() + plot.width() * step as f32 / 5.0;
            painter.line_segment(
                [Pos2::new(xx, plot.top()), Pos2::new(xx, plot.bottom())],
                Stroke::new(1.0, Color32::from_rgb(42, 47, 54)),
            );
            let sample = (i128::from(view.start)
                + (i128::from(view.end) - i128::from(view.start)) * step / 5)
                as i64;
            painter.text(
                Pos2::new(xx, rect.bottom() - 11.0),
                if step == 0 {
                    Align2::LEFT_CENTER
                } else if step == 5 {
                    Align2::RIGHT_CENTER
                } else {
                    Align2::CENTER_CENTER
                },
                time(sample, view.rate),
                FontId::monospace(11.0),
                MUTED,
            );
        }
        for (index, track) in view.tracks.iter().enumerate() {
            let center = plot.top() + lane_height * (index as f32 + 0.5);
            let lane = lane_rect(index);
            if !lane.intersects(ui.clip_rect()) {
                continue;
            }
            let gain = gains
                .and_then(|gains| gains.tracks.iter().find(|gain| gain.member == track.member));
            if let Some(gain) = gain {
                let mut mesh = egui::Mesh::default();
                for column in &gain.columns {
                    if let GainDetail::Bounds(low, _) = column.detail
                        && low < 1.0
                    {
                        mesh.add_colored_rect(
                            Rect::from_min_max(
                                Pos2::new(x(column.start), lane.top()),
                                Pos2::new(x(column.end), lane.bottom()),
                            ),
                            ATTENUATION.gamma_multiply(0.24),
                        );
                    }
                }
                painter.add(egui::Shape::mesh(mesh));
            }
            painter.line_segment(
                [
                    Pos2::new(plot.left(), lane.bottom()),
                    Pos2::new(plot.right(), lane.bottom()),
                ],
                Stroke::new(1.0, Color32::from_rgb(47, 52, 59)),
            );
            let color = if track.verified {
                if index % 2 == 0 { TEAL } else { BLUE }
            } else {
                MUTED.gamma_multiply(0.6)
            };
            painter.text(
                Pos2::new(rect.left() + 13.0, center - 7.0),
                Align2::LEFT_CENTER,
                format!("Mic {}", track.member + 1),
                FontId::proportional(14.0),
                TEXT,
            );
            painter.text(
                Pos2::new(rect.left() + 13.0, center + 10.0),
                Align2::LEFT_CENTER,
                if !track.present {
                    "Not connected"
                } else if track.verified {
                    "Captured input"
                } else {
                    "Replay to verify"
                },
                FontId::proportional(12.0),
                MUTED,
            );
            painter.line_segment(
                [
                    Pos2::new(plot.left(), center),
                    Pos2::new(plot.right(), center),
                ],
                Stroke::new(1.0, BORDER),
            );
            let scale = track.peaks.iter().fold(0.03_f32, |scale, peak| {
                scale.max(peak.min.abs()).max(peak.max.abs())
            });
            let mut mesh = egui::Mesh::default();
            for peak in &track.peaks {
                if peak.end <= view.start
                    || peak.start >= view.end
                    || !peak.min.is_finite()
                    || !peak.max.is_finite()
                {
                    continue;
                }
                let left = x(peak.start.max(view.start)).max(plot.left());
                let right = x(peak.end.min(view.end)).min(plot.right()).max(left + 0.5);
                let top = center - peak.max / scale * lane_height * 0.38;
                let bottom = (center - peak.min / scale * lane_height * 0.38).max(top + 1.0);
                mesh.add_colored_rect(
                    Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom)),
                    color,
                );
            }
            painter.add(egui::Shape::mesh(mesh));
            if let Some(gain) = gain {
                let mut mesh = egui::Mesh::default();
                for column in &gain.columns {
                    if let GainDetail::Bounds(low, high) = column.detail {
                        let top = lane.top() + 7.0 + (1.0 - high) * (lane_height - 14.0);
                        let bottom = lane.top() + 7.0 + (1.0 - low) * (lane_height - 14.0);
                        mesh.add_colored_rect(
                            Rect::from_min_max(
                                Pos2::new(x(column.start), top),
                                Pos2::new(x(column.end), bottom.max(top + 1.0)),
                            ),
                            GAIN,
                        );
                    }
                }
                painter.add(egui::Shape::mesh(mesh));
            }
        }
        for label in &view.labels {
            if label.end <= view.start || label.start >= view.end {
                continue;
            }
            let label_rect = Rect::from_min_max(
                Pos2::new(x(label.start.max(view.start)), rect.top() + 5.0),
                Pos2::new(x(label.end.min(view.end)), plot.top() - 4.0),
            );
            painter.rect_filled(label_rect, 2.0, BLUE.gamma_multiply(0.45));
            if label_rect.width() > 35.0 {
                painter.with_clip_rect(label_rect).text(
                    label_rect.center(),
                    Align2::CENTER_CENTER,
                    label_name(label.mask),
                    FontId::proportional(10.0),
                    TEXT,
                );
            }
        }
        if let Some(position) = self.playhead
            && position >= view.start
            && position <= view.end
        {
            painter.line_segment(
                [
                    Pos2::new(x(position), plot.top()),
                    Pos2::new(x(position), plot.bottom()),
                ],
                Stroke::new(1.5, TEXT),
            );
        }
        // A complete gesture may arrive between redraws; button_down/drag_started_by then miss it.
        let (primary_press, middle_press, primary_release) = ui.input(|input| {
            let mut primary = None;
            let mut middle = None;
            let mut released = None;
            for event in &input.events {
                if let egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                } = event
                {
                    match (*button, *pressed) {
                        (egui::PointerButton::Primary, true) => primary = Some((*pos, *modifiers)),
                        (egui::PointerButton::Middle, true) => middle = Some(*pos),
                        (egui::PointerButton::Primary, false) => released = Some(*pos),
                        _ => {}
                    }
                }
            }
            (primary, middle, released)
        });
        if response.contains_pointer()
            && let Some(origin) = middle_press
            && plot.contains(origin)
        {
            self.pan_anchor = Some((origin.x, view.start, view.end));
        }
        if let Some((origin, start, end)) = self.pan_anchor {
            self.manual_navigation = Some(Instant::now());
            if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
                let shift = (f64::from(origin - pointer.x) / f64::from(plot.width())
                    * (end - start) as f64)
                    .round() as i64;
                self.set_viewport(view.rate, start.saturating_add(shift), end - start);
            }
            if !ui.input(|input| input.pointer.button_down(egui::PointerButton::Middle)) {
                self.pan_anchor = None;
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if response.contains_pointer()
            && let Some((origin, modifiers)) = primary_press
            && plot.contains(origin)
        {
            self.drag_anchor = Some(sample_at(origin.x, plot, view.start, view.end));
            self.selection_before_drag = self.selection;
            self.viewport = Some((view.start, view.end));
            self.range_zoom = modifiers.alt;
            response.request_focus();
        }
        if (response.dragged() || response.drag_stopped() || primary_release.is_some())
            && let (Some(anchor), Some(pointer)) = (
                self.drag_anchor,
                primary_release.or_else(|| ui.input(|input| input.pointer.interact_pos())),
            )
        {
            let range = ordered(anchor, sample_at(pointer.x, plot, view.start, view.end));
            if self.range_zoom {
                self.zoom_range = range;
            } else {
                self.selection = range;
            }
        }
        if primary_release.is_some() && self.drag_anchor.is_some() {
            if self.range_zoom
                && let Some((start, end)) = self.zoom_range.take()
            {
                self.set_viewport(view.rate, start, end - start);
            }
            self.drag_anchor = None;
            self.range_zoom = false;
            self.zoom_range = None;
        }
        if ui.input(|input| input.key_pressed(egui::Key::Escape) || !input.focused) {
            self.cancel_gesture();
        }
        if let Some((start, end)) = self.zoom_range.or(self.selection)
            && end > view.start
            && start < view.end
        {
            let selected = Rect::from_min_max(
                Pos2::new(x(start.max(view.start)), plot.top()),
                Pos2::new(x(end.min(view.end)), plot.bottom()),
            );
            painter.rect_filled(selected, 0.0, BLUE.linear_multiply(0.18));
            painter.rect_stroke(selected, 0.0, Stroke::new(1.0, BLUE), StrokeKind::Inside);
        }
        response.on_hover_text("Wheel: zoom at pointer · Shift+wheel: pan · Middle-drag: pan · Alt+drag: zoom range · Double-click: fit history · Drag: select · Esc: clear");
    }
}

#[cfg(test)]
#[path = "session_editor_cpu_benchmark.rs"]
mod cpu_benchmark;

#[cfg(test)]
mod tests {
    use super::*;

    fn painted_gain_columns(output: &egui::FullOutput) -> usize {
        output
            .shapes
            .iter()
            .map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) => {
                    mesh.vertices
                        .iter()
                        .filter(|vertex| vertex.color == GAIN)
                        .count()
                        / 4
                }
                egui::Shape::Rect(rect) if rect.fill == GAIN => 1,
                _ => 0,
            })
            .sum()
    }

    #[test]
    fn analysis_gain_is_labelled_and_stale_cache_disappears_during_capture_contention() {
        use crate::session_mode::integration_tests::{
            Fixture, direct_capture, publish_display_analysis,
        };
        let fixture = Fixture::new(1);
        direct_capture(fixture.engine(), 0, 0, 8192, false);
        publish_display_analysis(
            fixture.engine(),
            0,
            0,
            rust_app::GainEnvelope::constant_at_rate(8192, 8000, 0.25).unwrap(),
        );
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        let frame = |workspace: &mut SessionUi| {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                    ..Default::default()
                },
                |ui| workspace.show(ui, &probe.params, None, &state),
            );
            let widgets = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some((
                        text.galley.job.text.clone(),
                        Rect::from_min_size(text.pos, text.galley.size()),
                        shape.clip_rect,
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let gain_columns = painted_gain_columns(&output);
            output.textures_delta.clear();
            (widgets, gain_columns)
        };
        let (widgets, gain_columns) = frame(&mut workspace);
        assert!(
            gain_columns > 0 && gain_columns <= 2048,
            "Exact gain bands must be painted with bounded geometry"
        );
        assert!(
            widgets
                .iter()
                .any(|(text, bounds, clip)| text == "Analysis gain" && clip.contains_rect(*bounds)),
            "Verified cached Analysis gain must have a visible legend"
        );
        fixture.with_worker_lock(|| {
            fixture.engine().cancel_analysis();
            let (widgets, gain_columns) = frame(&mut workspace);
            assert_eq!(
                gain_columns, 0,
                "Stale gain geometry must disappear immediately"
            );
            assert!(
                !widgets
                    .iter()
                    .any(|(text, _, _)| text.contains("Analysis gain")),
                "A retained waveform must not retain invalidated gain"
            );
            assert!(
                !workspace.last_view.as_ref().unwrap().tracks[0]
                    .peaks
                    .is_empty()
            );
        });
    }

    #[test]
    fn analysis_gain_visual_states_fit_compact_full_and_scaled_workspaces() {
        use crate::session_mode::integration_tests::{
            Fixture, direct_capture, display_test_envelope, publish_display_analysis,
        };
        let fixture = Fixture::new(1);
        let envelope = display_test_envelope(&fixture);
        fixture.engine().label(0, 8192, Some(1)).unwrap();
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        for mode in ["ready", "unverified", "dense", "stale"] {
            direct_capture(fixture.engine(), 0, 0, 8192, false);
            publish_display_analysis(fixture.engine(), 0, 0, envelope.clone());
            if mode == "unverified" {
                fixture.unverify_display_range(0, 2048, 4096);
            }
            if mode == "stale" {
                let mut settings = fixture.engine().view(None, None, 32).unwrap().settings;
                settings.reduction_db = -18.0;
                fixture.engine().set_settings(settings).unwrap();
            }
            for (size, width, height) in [("compact", 720, 560), ("full", 1000, 680)] {
                for (dpi, scale) in [(100, 1.0), (150, 1.5), (200, 2.0)] {
                    let context = egui::Context::default();
                    crate::editor::style(&context);
                    let mut workspace = SessionUi {
                        capture_id: Arc::as_ptr(fixture.engine()) as usize,
                        viewport: (mode == "dense").then_some((0, 8000 * 7200)),
                        ..Default::default()
                    };
                    let mut input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            egui::vec2(width as f32, height as f32),
                        )),
                        ..Default::default()
                    };
                    input
                        .viewports
                        .get_mut(&egui::ViewportId::ROOT)
                        .unwrap()
                        .native_pixels_per_point = Some(scale);
                    let mut occupied = Rect::NOTHING;
                    let mut output = context.run_ui(input, |ui| {
                        workspace.show(ui, &probe.params, None, &state);
                        occupied = ui.min_rect();
                    });
                    let legend = output.shapes.iter().find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text)
                            if text.galley.job.text.starts_with("Analysis gain") =>
                        {
                            let bounds = Rect::from_min_size(text.pos, text.galley.size());
                            assert!(shape.clip_rect.contains_rect(bounds));
                            assert!(
                                !output.shapes.iter().any(|shape| matches!(&shape.shape,
                                egui::Shape::Rect(rect) if rect.fill == BLUE.gamma_multiply(0.45)
                                    && rect.rect.intersects(bounds))),
                                "Analysis gain legend must not overlap human labels"
                            );
                            Some(text.galley.job.text.clone())
                        }
                        _ => None,
                    });
                    if mode == "stale" {
                        assert!(legend.is_none());
                        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                            egui::Shape::Text(text) if text.galley.job.text.contains("Sound settings changed. Analyze again"))));
                    } else if mode == "dense" {
                        assert_eq!(legend.as_deref(), Some("Analysis gain\nZoom in for detail"));
                        assert_eq!(
                            painted_gain_columns(&output),
                            0,
                            "Dense detail must not fabricate a gain band"
                        );
                    } else {
                        assert_eq!(legend.as_deref(), Some("Analysis gain"));
                    }
                    if let Ok(directory) = std::env::var("CLEANSLATE_PLUGIN_CAPTURES") {
                        std::fs::create_dir_all(&directory).unwrap();
                        crate::editor_capture::write_capture(
                            &context,
                            &mut output,
                            &std::path::Path::new(&directory)
                                .join(format!("analysis-gain-{mode}-{size}-{dpi}.ppm")),
                            (width as f32 * scale) as usize,
                            (height as f32 * scale) as usize,
                        )
                        .unwrap();
                    } else {
                        output.textures_delta.clear();
                    }
                    assert!(
                        occupied.right() <= width as f32 + 1.0,
                        "{mode}/{size}/{dpi}: {occupied:?}"
                    );
                    assert!(
                        occupied.bottom() <= height as f32,
                        "{mode}/{size}/{dpi}: {occupied:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn analysis_gain_queries_and_paints_only_visible_scrolled_lanes() {
        use crate::session_mode::integration_tests::{
            Fixture, direct_capture, publish_display_analysis,
        };
        let fixture = Fixture::new(8);
        for member in 0..8 {
            direct_capture(fixture.engine(), member, 0, 8192, false);
        }
        publish_display_analysis(
            fixture.engine(),
            0,
            0,
            rust_app::GainEnvelope::constant_at_rate(8192, 8000, 0.25).unwrap(),
        );
        let view = fixture.engine().view(Some(0), Some(8192), 32).unwrap();
        for offset in [0.0, 400.0] {
            let context = egui::Context::default();
            let mut workspace = SessionUi::default();
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 190.0))),
                    ..Default::default()
                },
                |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(160.0)
                        .vertical_scroll_offset(offset)
                        .show(ui, |ui| {
                            workspace.waveforms(ui, &view, 564.0, Some(fixture.engine()))
                        });
                },
            );
            let gain_columns = painted_gain_columns(&output);
            output.textures_delta.clear();
            if offset == 0.0 {
                assert!(gain_columns > 0 && gain_columns <= 2048);
                assert_ne!(workspace.gain_query.unwrap().4 & 1, 0);
            } else {
                assert_eq!(gain_columns, 0, "Offscreen gain must not produce geometry");
                assert_eq!(workspace.gain_query.unwrap().4 & 1, 0);
            }
        }
    }

    #[test]
    fn keyboard_focus_ring_is_distinct_from_selected_audition() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        fn focus_rings(
            context: &egui::Context,
            workspace: &mut SessionUi,
            params: &ProbeParams,
            state: &GuiState,
            events: Vec<egui::Event>,
        ) -> Vec<egui::epaint::RectShape> {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                    events,
                    ..Default::default()
                },
                |ui| workspace.show(ui, params, None, state),
            );
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect)
                        if rect.stroke.width >= 2.0
                            && rect.stroke.color == Color32::from_rgb(154, 197, 255) =>
                    {
                        Some(rect.clone())
                    }
                    _ => None,
                })
                .collect()
        }
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 160000, false);
        }
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        let params = &probe.params;
        assert!(
            focus_rings(&context, &mut workspace, params, &state, vec![]).is_empty(),
            "The selected Original audition is not keyboard focus"
        );
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        focus_rings(&context, &mut workspace, params, &state, vec![tab]);
        let rings = focus_rings(&context, &mut workspace, params, &state, vec![]);
        assert_eq!(rings.len(), 1, "Exactly one focused control shows the 2 px ring");
        assert_eq!(rings[0].corner_radius, egui::CornerRadius::same(4));
    }

    fn workspace_frame(
        context: &egui::Context,
        workspace: &mut SessionUi,
        params: &ProbeParams,
        state: &GuiState,
        events: Vec<egui::Event>,
    ) -> Vec<(String, Rect, Rect)> {
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                events,
                ..Default::default()
            },
            |ui| workspace.show(ui, params, None, state),
        );
        let text = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.job.text.clone(),
                    Rect::from_min_size(text.pos, text.galley.size()),
                    shape.clip_rect,
                )),
                _ => None,
            })
            .collect();
        output.textures_delta.clear();
        text
    }

    fn click_control(
        context: &egui::Context,
        workspace: &mut SessionUi,
        params: &ProbeParams,
        state: &GuiState,
        text: &str,
    ) {
        let widgets = workspace_frame(context, workspace, params, state, vec![]);
        let (_, rect, _) = widgets
            .iter()
            .rev()
            .find(|widget| widget.0 == text)
            .unwrap_or_else(|| panic!("Missing control {text}"));
        let pos = rect.center();
        workspace_frame(
            context,
            workspace,
            params,
            state,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        workspace_frame(
            context,
            workspace,
            params,
            state,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }

    #[test]
    fn catch_up_slides_for_250_ms_without_moving_selection_or_host_transport() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 160000, false);
        }
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        workspace.viewport = Some((0, 80000));
        workspace.selection = Some((20000, 30000));
        click_control(&context, &mut workspace, &probe.params, &state, "Catch up");
        state
            .playing
            .store(true, std::sync::atomic::Ordering::Relaxed);
        state
            .position
            .store(150000, std::sync::atomic::Ordering::Relaxed);
        let frame = |workspace: &mut SessionUi, now| {
            let mut output = context.run_ui(
                egui::RawInput {
                    time: Some(now),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                    ..Default::default()
                },
                |ui| workspace.show(ui, &probe.params, None, &state),
            );
            output.textures_delta.clear();
        };
        frame(&mut workspace, 10.0);
        assert_eq!(
            workspace.viewport,
            Some((0, 80000)),
            "Catch up starts at the visible range instead of jumping"
        );
        frame(&mut workspace, 10.125);
        let halfway = workspace.viewport.expect("Catch up retains a viewport");
        assert!(
            halfway.0 > 0 && halfway.0 < 146000,
            "The midpoint must be between the initial range and the 5% inset target: {halfway:?}"
        );
        assert_eq!(halfway.1 - halfway.0, 80000);
        frame(&mut workspace, 10.250);
        assert_eq!(workspace.viewport, Some((146000, 226000)));
        assert_eq!(workspace.selection, Some((20000, 30000)));
        assert_eq!(
            state.position.load(std::sync::atomic::Ordering::Relaxed),
            150000
        );
    }

    #[test]
    fn host_seek_cancels_catch_up_without_changing_selection_or_follow() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 160000, false);
        }
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        workspace.viewport = Some((0, 80000));
        workspace.selection = Some((20000, 30000));
        click_control(&context, &mut workspace, &probe.params, &state, "Catch up");
        state
            .playing
            .store(true, std::sync::atomic::Ordering::Relaxed);
        state
            .position
            .store(150000, std::sync::atomic::Ordering::Relaxed);
        let frame = |workspace: &mut SessionUi, now| {
            let mut output = context.run_ui(
                egui::RawInput {
                    time: Some(now),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                    ..Default::default()
                },
                |ui| workspace.show(ui, &probe.params, None, &state),
            );
            output.textures_delta.clear();
        };
        frame(&mut workspace, 10.0);
        frame(&mut workspace, 10.125);
        let interrupted = workspace
            .viewport
            .expect("Catch up retains its visible range");
        state
            .position
            .store(80000, std::sync::atomic::Ordering::Relaxed);
        frame(&mut workspace, 10.250);
        assert_eq!(
            workspace.viewport,
            Some(interrupted),
            "Seeking inside the visible range cancels the old slide target"
        );
        assert_eq!(workspace.selection, Some((20000, 30000)));
        assert_eq!(workspace.follow, 1, "Seeking retains Catch up mode");
        assert_eq!(
            state.position.load(std::sync::atomic::Ordering::Relaxed),
            80000
        );
    }

    #[test]
    fn closing_editor_cancels_catch_up_without_changing_selection_or_follow() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 160000, false);
        }
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        workspace.viewport = Some((0, 80000));
        workspace.selection = Some((20000, 30000));
        click_control(&context, &mut workspace, &probe.params, &state, "Catch up");
        state
            .playing
            .store(true, std::sync::atomic::Ordering::Relaxed);
        state
            .position
            .store(150000, std::sync::atomic::Ordering::Relaxed);
        let frame = |workspace: &mut SessionUi, now| {
            let mut output = context.run_ui(
                egui::RawInput {
                    time: Some(now),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                    ..Default::default()
                },
                |ui| workspace.show(ui, &probe.params, None, &state),
            );
            output.textures_delta.clear();
        };
        frame(&mut workspace, 10.0);
        frame(&mut workspace, 10.125);
        let interrupted = workspace
            .viewport
            .expect("Catch up retains its visible range");
        workspace.editor_closed();
        frame(&mut workspace, 10.250);
        assert_eq!(
            workspace.viewport,
            Some(interrupted),
            "Reopening must not resume the closed editor's old slide"
        );
        assert_eq!(workspace.selection, Some((20000, 30000)));
        assert_eq!(workspace.follow, 1, "Closing retains Catch up mode");
    }

    #[test]
    fn hidden_workspace_stops_catch_up_without_changing_selection_or_follow() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 160000, false);
        }
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        workspace.viewport = Some((0, 80000));
        workspace.selection = Some((20000, 30000));
        click_control(&context, &mut workspace, &probe.params, &state, "Catch up");
        state
            .playing
            .store(true, std::sync::atomic::Ordering::Relaxed);
        state
            .position
            .store(150000, std::sync::atomic::Ordering::Relaxed);
        let frame = |workspace: &mut SessionUi, now, visible: bool| {
            let mut output = context.run_ui(
                egui::RawInput {
                    time: Some(now),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                    ..Default::default()
                },
                |ui| {
                    if !visible {
                        ui.set_invisible();
                    }
                    workspace.show(ui, &probe.params, None, &state);
                },
            );
            output.textures_delta.clear();
            output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
        };
        frame(&mut workspace, 10.0, true);
        frame(&mut workspace, 10.125, true);
        let interrupted = workspace.viewport;
        frame(&mut workspace, 10.250, false);
        assert_eq!(
            workspace.viewport, interrupted,
            "Hidden work must not advance Catch up"
        );
        frame(&mut workspace, 10.300, false);
        let delay = frame(&mut workspace, 10.350, false);
        assert!(
            delay > Duration::from_millis(20),
            "Hidden playback must not keep requesting frames"
        );
        frame(&mut workspace, 10.400, true);
        assert_eq!(
            workspace.viewport, interrupted,
            "Showing again must not resume the old slide"
        );
        assert_eq!(workspace.selection, Some((20000, 30000)));
        assert_eq!(workspace.follow, 1);
    }

    #[test]
    fn catch_up_reduced_motion_snaps_and_stop_cancels_a_slide() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 160000, false);
        }
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Shared sound & cache…",
        );
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Reduced motion",
        );
        // Close the details popup without changing the user's selected range.
        workspace_frame(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        click_control(&context, &mut workspace, &probe.params, &state, "Catch up");
        workspace.viewport = Some((0, 80000));
        workspace.selection = Some((20000, 30000));
        state
            .playing
            .store(true, std::sync::atomic::Ordering::Relaxed);
        state
            .position
            .store(150000, std::sync::atomic::Ordering::Relaxed);
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        assert_eq!(
            workspace.viewport,
            Some((146000, 226000)),
            "Reduced motion repositions immediately"
        );
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Shared sound & cache…",
        );
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Reduced motion",
        );
        workspace_frame(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        workspace.viewport = Some((0, 80000));
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        assert_eq!(workspace.viewport, Some((0, 80000)));
        state
            .playing
            .store(false, std::sync::atomic::Ordering::Relaxed);
        for _ in 0..30 {
            workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        }
        assert_eq!(
            workspace.viewport,
            Some((0, 80000)),
            "Stop cancels the old target"
        );
        assert_eq!(workspace.selection, Some((20000, 30000)));
        assert_eq!(
            state.position.load(std::sync::atomic::Ordering::Relaxed),
            150000
        );
    }

    #[test]
    fn center_follow_and_fit_controls_preserve_examples_and_host_transport() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 160000, false);
        }
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        state
            .position
            .store(80000, std::sync::atomic::Ordering::Relaxed);
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        workspace.viewport = Some((0, 80000));
        workspace.selection = Some((20000, 30000));
        click_control(&context, &mut workspace, &probe.params, &state, "Center");
        assert_eq!(workspace.viewport, Some((40000, 120000)));
        assert_eq!(
            state.position.load(std::sync::atomic::Ordering::Relaxed),
            80000
        );
        click_control(&context, &mut workspace, &probe.params, &state, "Catch up");
        state
            .playing
            .store(true, std::sync::atomic::Ordering::Relaxed);
        state
            .position
            .store(150000, std::sync::atomic::Ordering::Relaxed);
        // Let the existing one-second manual-navigation suspension expire.
        std::thread::sleep(Duration::from_millis(1050));
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        let now = context.input(|input| input.time);
        let mut output = context.run_ui(
            egui::RawInput {
                time: Some(now + 0.250),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                ..Default::default()
            },
            |ui| workspace.show(ui, &probe.params, None, &state),
        );
        output.textures_delta.clear();
        assert_eq!(workspace.viewport, Some((146000, 226000)));
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Lock playhead",
        );
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        assert_eq!(workspace.viewport, Some((110000, 190000)));
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Follow off",
        );
        state
            .position
            .store(50000, std::sync::atomic::Ordering::Relaxed);
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        assert_eq!(workspace.viewport, Some((110000, 190000)));
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Fit selection",
        );
        assert_eq!(workspace.viewport, Some((20000, 30000)));
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Fit captured",
        );
        workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        assert_eq!(workspace.viewport, None);
        assert_eq!(workspace.selection, Some((20000, 30000)));
        assert_eq!(workspace.last_view.as_ref().unwrap().end, 160000);
        assert_eq!(
            state.position.load(std::sync::atomic::Ordering::Relaxed),
            50000
        );
        assert!(
            fixture
                .engine()
                .view(None, None, 32)
                .unwrap()
                .labels
                .is_empty()
        );
    }

    #[test]
    fn navigator_click_moves_the_view_without_changing_selection() {
        let context = egui::Context::default();
        let view = navigation_view();
        let mut workspace = SessionUi {
            selection: Some((800000, 900000)),
            ..Default::default()
        };
        let frame = |workspace: &mut SessionUi, events| {
            let mut bounds = Rect::NOTHING;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 60.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    bounds = Rect::from_min_size(
                        ui.next_widget_position(),
                        egui::vec2(ui.available_width(), 18.0),
                    );
                    workspace.navigator(ui, &view);
                },
            );
            output.textures_delta.clear();
            bounds
        };
        let rect = frame(&mut workspace, vec![]);
        let pos = rect.center();
        frame(
            &mut workspace,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        frame(
            &mut workspace,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(workspace.viewport, Some((240000, 3120000)));
        assert_eq!(workspace.selection, Some((800000, 900000)));
    }

    #[test]
    fn scrolling_lanes_builds_only_visible_geometry_and_retains_history() {
        let mut view = navigation_view();
        view.tracks = (0..8)
            .map(|member| crate::session_mode::TrackView {
                member,
                present: true,
                verified: true,
                peaks: (0..1000)
                    .map(|column| crate::session_mode::WavePeak {
                        start: view.start + column * 2880,
                        end: view.start + (column + 1) * 2880,
                        min: -0.5,
                        max: 0.5,
                    })
                    .collect(),
            })
            .collect();
        for (offset, expected_first) in [(0.0, "Mic 1"), (400.0, "Mic 6")] {
            let context = egui::Context::default();
            let mut workspace = SessionUi {
                selection: Some((800000, 900000)),
                ..Default::default()
            };
            let mut content_height = 0.0;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 190.0))),
                    ..Default::default()
                },
                |ui| {
                    let scroll = egui::ScrollArea::vertical()
                        .max_height(160.0)
                        .vertical_scroll_offset(offset)
                        .show(ui, |ui| workspace.waveforms(ui, &view, 564.0, None));
                    content_height = scroll.content_size.y;
                },
            );
            let vertices: usize = output
                .shapes
                .iter()
                .map(|shape| match &shape.shape {
                    // Each source lane has 1,000 peak quads; exclude scrollbar/selection chrome.
                    egui::Shape::Mesh(mesh) if mesh.vertices.len() == 1000 * 4 => {
                        mesh.vertices.len()
                    }
                    _ => 0,
                })
                .sum();
            let names = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text.starts_with("Mic ") => {
                        Some(text.galley.job.text.clone())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            output.textures_delta.clear();
            assert!(
                vertices > 0 && vertices <= 3 * 1000 * 4,
                "Offscreen peak meshes must not be built: {vertices}"
            );
            assert!(!names.is_empty());
            assert_eq!(names[0], expected_first);
            assert!(
                names.len() <= 3,
                "Offscreen lane names must not be drawn: {names:?}"
            );
            assert!(content_height >= 564.0);
            assert_eq!(workspace.selection, Some((800000, 900000)));
            assert_eq!(view.tracks.len(), 8);
            assert!(view.tracks.iter().all(|track| track.peaks.len() == 1000));
        }
    }

    fn navigation_view() -> SessionView {
        SessionView {
            rate: 48000,
            start: 480000,
            end: 3360000,
            captured_end: 3360000,
            tracks: vec![crate::session_mode::TrackView {
                member: 0,
                present: true,
                verified: true,
                peaks: vec![],
            }],
            labels: vec![],
            message: String::new(),
            busy: false,
            ready: false,
            settings: crate::session_analysis::Settings::default(),
        }
    }

    fn navigation_frame(
        context: &egui::Context,
        workspace: &mut SessionUi,
        view: &SessionView,
        mut events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> Rect {
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        let mut plot = Rect::NOTHING;
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 440.0))),
                events,
                ..Default::default()
            },
            |ui| {
                let rect = Rect::from_min_size(
                    ui.next_widget_position(),
                    egui::vec2(ui.available_width(), 390.0),
                );
                plot = Rect::from_min_max(
                    rect.min + egui::vec2(108.0, 27.0),
                    rect.max - egui::vec2(12.0, 25.0),
                );
                workspace.waveforms(ui, view, 390.0, None);
            },
        );
        output.textures_delta.clear();
        plot
    }

    #[test]
    fn closing_or_hiding_workspace_cancels_unfinished_pointer_gestures() {
        for hidden in [false, true] {
            for (button, modifiers) in [
                (egui::PointerButton::Primary, egui::Modifiers::NONE),
                (egui::PointerButton::Primary, egui::Modifiers::ALT),
                (egui::PointerButton::Middle, egui::Modifiers::NONE),
            ] {
                let context = egui::Context::default();
                let original_selection = Some((800000, 900000));
                let mut workspace = SessionUi {
                    selection: original_selection,
                    follow: 1,
                    ..Default::default()
                };
                let view = navigation_view();
                navigation_frame(
                    &context,
                    &mut workspace,
                    &view,
                    vec![egui::Event::PointerMoved(Pos2::new(530.0, 200.0))],
                    modifiers,
                );
                navigation_frame(
                    &context,
                    &mut workspace,
                    &view,
                    vec![egui::Event::PointerButton {
                        pos: Pos2::new(530.0, 200.0),
                        button,
                        pressed: true,
                        modifiers,
                    }],
                    modifiers,
                );
                navigation_frame(
                    &context,
                    &mut workspace,
                    &view,
                    vec![egui::Event::PointerMoved(Pos2::new(430.0, 200.0))],
                    modifiers,
                );
                if button == egui::PointerButton::Primary && !modifiers.alt {
                    assert_ne!(workspace.selection, original_selection);
                }
                let interrupted_viewport = workspace.viewport;
                if hidden {
                    let probe = crate::FlProbe::default();
                    let state = GuiState::new();
                    let mut output = context.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                egui::vec2(1000.0, 440.0),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            ui.set_invisible();
                            workspace.show(ui, &probe.params, None, &state);
                        },
                    );
                    output.textures_delta.clear();
                } else {
                    workspace.editor_closed();
                }
                let reopened_context = egui::Context::default();
                navigation_frame(
                    &reopened_context,
                    &mut workspace,
                    &view,
                    vec![
                        egui::Event::PointerMoved(Pos2::new(700.0, 200.0)),
                        egui::Event::PointerButton {
                            pos: Pos2::new(700.0, 200.0),
                            button,
                            pressed: false,
                            modifiers,
                        },
                    ],
                    modifiers,
                );
                assert_eq!(
                    workspace.selection, original_selection,
                    "Closing must cancel {button:?}/{modifiers:?} without committing its draft selection"
                );
                assert_eq!(
                    workspace.viewport, interrupted_viewport,
                    "A release after reopening must not resume {button:?}/{modifiers:?} navigation"
                );
                assert_eq!(workspace.follow, 1);
            }
        }
    }

    #[test]
    fn wheel_zooms_at_pointer_without_changing_selection() {
        let context = egui::Context::default();
        let mut workspace = SessionUi {
            selection: Some((800000, 900000)),
            ..Default::default()
        };
        let view = navigation_view();
        let plot = navigation_frame(
            &context,
            &mut workspace,
            &view,
            vec![egui::Event::PointerMoved(Pos2::new(330.0, 200.0))],
            egui::Modifiers::NONE,
        );
        navigation_frame(
            &context,
            &mut workspace,
            &view,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 120.0),
                modifiers: egui::Modifiers::NONE,
                source: egui::MouseWheelSource::Unknown,
                phase: egui::TouchPhase::Move,
            }],
            egui::Modifiers::NONE,
        );
        let (start, end) = workspace.viewport.expect("wheel must zoom the waveform");
        assert!(end - start < view.end - view.start);
        let fraction = f64::from((330.0 - plot.left()) / plot.width());
        let before = view.start as f64 + fraction * (view.end - view.start) as f64;
        let after = start as f64 + fraction * (end - start) as f64;
        assert!(
            (before - after).abs() <= 2.0,
            "pointer time shifted: {before} / {after}"
        );
        assert_eq!(workspace.selection, Some((800000, 900000)));
    }

    #[test]
    fn zoom_and_pan_keep_the_span_at_timeline_boundaries() {
        let mut workspace = SessionUi::default();
        workspace.set_viewport(48000, -48000, 96000);
        assert_eq!(workspace.viewport, Some((0, 96000)));
        workspace.set_viewport(48000, 48000 * 7200, 96000);
        assert_eq!(
            workspace.viewport,
            Some((48000 * 7200 - 96000, 48000 * 7200))
        );
        let view = navigation_view();
        for _ in 0..30 {
            workspace.zoom_at(&view, 1e30, view.start);
            let (start, end) = workspace.viewport.unwrap();
            assert_eq!((start, end), (0, 48000 * 7200));
        }
    }

    #[test]
    fn middle_pan_and_alt_range_zoom_preserve_existing_example_selection() {
        for button in [egui::PointerButton::Middle, egui::PointerButton::Primary] {
            let context = egui::Context::default();
            let mut workspace = SessionUi {
                selection: Some((800000, 900000)),
                ..Default::default()
            };
            let view = navigation_view();
            let modifiers = if button == egui::PointerButton::Primary {
                egui::Modifiers::ALT
            } else {
                egui::Modifiers::NONE
            };
            navigation_frame(
                &context,
                &mut workspace,
                &view,
                vec![egui::Event::PointerMoved(Pos2::new(330.0, 200.0))],
                modifiers,
            );
            navigation_frame(
                &context,
                &mut workspace,
                &view,
                vec![
                    egui::Event::PointerMoved(Pos2::new(330.0, 200.0)),
                    egui::Event::PointerButton {
                        pos: Pos2::new(330.0, 200.0),
                        button,
                        pressed: true,
                        modifiers,
                    },
                ],
                modifiers,
            );
            navigation_frame(
                &context,
                &mut workspace,
                &view,
                vec![egui::Event::PointerMoved(Pos2::new(530.0, 200.0))],
                modifiers,
            );
            navigation_frame(
                &context,
                &mut workspace,
                &view,
                vec![egui::Event::PointerButton {
                    pos: Pos2::new(530.0, 200.0),
                    button,
                    pressed: false,
                    modifiers,
                }],
                modifiers,
            );
            let (start, end) = workspace
                .viewport
                .unwrap_or_else(|| panic!("{button:?} gesture must navigate"));
            assert_eq!(
                workspace.selection,
                Some((800000, 900000)),
                "{button:?} altered selection"
            );
            if button == egui::PointerButton::Middle {
                assert!(start < view.start);
                assert_eq!(end - start, view.end - view.start);
            } else {
                assert!(start > view.start);
                assert!(end - start < view.end - view.start);
            }
        }
    }

    #[test]
    fn fast_drag_released_between_redraws_still_selects_source_time() {
        let context = egui::Context::default();
        let mut workspace = SessionUi::default();
        let view = navigation_view();
        navigation_frame(
            &context,
            &mut workspace,
            &view,
            vec![egui::Event::PointerMoved(Pos2::new(330.0, 200.0))],
            egui::Modifiers::NONE,
        );
        navigation_frame(
            &context,
            &mut workspace,
            &view,
            vec![
                egui::Event::PointerButton {
                    pos: Pos2::new(330.0, 200.0),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerMoved(Pos2::new(530.0, 200.0)),
                egui::Event::PointerButton {
                    pos: Pos2::new(530.0, 200.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            egui::Modifiers::NONE,
        );
        assert!(
            workspace.selection.is_some(),
            "a drag completed between redraws must not disappear"
        );
        navigation_frame(
            &context,
            &mut workspace,
            &view,
            vec![egui::Event::Key {
                key: egui::Key::F,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        assert_eq!(
            workspace.viewport, workspace.selection,
            "focused F uses the same Fit selection action as the toolbar"
        );
    }

    #[test]
    fn missing_capture_shows_restart_and_binding_errors_before_setup_advice() {
        let probe = crate::FlProbe::default();
        let state = GuiState::new();
        for (status, error, expected) in [
            (
                RuntimeStatus::Restarting,
                None,
                "Waiting for the host to reconnect",
            ),
            (
                RuntimeStatus::Disabled,
                Some("This Session cache is open in another process"),
                "Cannot connect this Session",
            ),
        ] {
            state
                .status
                .store(status as u8, std::sync::atomic::Ordering::Relaxed);
            *state.error.lock() = error.map(str::to_owned);
            let context = egui::Context::default();
            let mut workspace = SessionUi::default();
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 680.0))),
                    ..Default::default()
                },
                |ui| workspace.show(ui, &probe.params, None, &state),
            );
            assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.job.text == expected)),"missing {expected}");
            output.textures_delta.clear();
        }
    }

    #[test]
    fn waveform_render_work_measurement() {
        use crate::session_mode::integration_tests::{Fixture, visual_capture};
        let fixture = Fixture::new(8);
        for member in 0..8 {
            visual_capture(fixture.engine(), member);
        }
        fixture.engine().label(0, 8000, Some(0)).unwrap();
        fixture.engine().label(16000, 24000, Some(1)).unwrap();
        fixture.engine().label(32000, 40000, Some(129)).unwrap();
        for (width, height) in [(720.0, 560.0), (1000.0, 680.0)] {
            let context = egui::Context::default();
            crate::editor::style(&context);
            let mut workspace = SessionUi {
                selection: Some((16000, 24000)),
                playhead: Some(20000),
                ..Default::default()
            };
            let mut samples = Vec::new();
            for frame in 0..41 {
                let query_begin = Instant::now();
                let view = fixture.engine().view(Some(0), Some(64000), 1000).unwrap();
                let query_us = query_begin.elapsed().as_secs_f64() * 1e6;
                let draw_begin = Instant::now();
                let mut output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            egui::vec2(width, height),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(height - 370.0)
                            .show(ui, |ui| workspace.waveforms(ui, &view, 564.0, None));
                    },
                );
                let draw_us = draw_begin.elapsed().as_secs_f64() * 1e6;
                let shapes = output.shapes.len();
                let tess_begin = Instant::now();
                let meshes =
                    context.tessellate(std::mem::take(&mut output.shapes), output.pixels_per_point);
                let tess_us = tess_begin.elapsed().as_secs_f64() * 1e6;
                let (mut vertices, mut indices, mut geometry_bytes) = (0, 0, 0);
                for primitive in &meshes {
                    if let egui::epaint::Primitive::Mesh(mesh) = &primitive.primitive {
                        vertices += mesh.vertices.len();
                        indices += mesh.indices.len();
                        geometry_bytes += mesh.vertices.capacity()
                            * std::mem::size_of::<egui::epaint::Vertex>()
                            + mesh.indices.capacity() * std::mem::size_of::<u32>();
                    }
                }
                let sample = serde_json::json!({"frame":frame,"query_us":query_us,"draw_us":draw_us,"tessellation_us":tess_us,"shapes":shapes,"vertices":vertices,"indices":indices,"retained_mesh_capacity_bytes":geometry_bytes});
                samples.push(sample);
                output.textures_delta.clear();
                std::hint::black_box(meshes);
            }
            let percentile = |field: &str, p: f64| {
                let mut values = samples[1..]
                    .iter()
                    .map(|row| row[field].as_f64().unwrap())
                    .collect::<Vec<_>>();
                values.sort_by(f64::total_cmp);
                values[((values.len() - 1) as f64 * p).ceil() as usize]
            };
            eprintln!(
                "visual fixture {width}x{height}: {}",
                serde_json::json!({"fixture":"eight-native-8khz-varied-v1","columns":1000,"warm_frames":40,"cold":samples[0],"query_us_p50_p95_p99":[percentile("query_us",0.5),percentile("query_us",0.95),percentile("query_us",0.99)],"draw_us_p50_p95_p99":[percentile("draw_us",0.5),percentile("draw_us",0.95),percentile("draw_us",0.99)],"tessellation_us_p50_p95_p99":[percentile("tessellation_us",0.5),percentile("tessellation_us",0.95),percentile("tessellation_us",0.99)],"samples":samples})
            );
        }
    }

    #[test]
    fn selection_maps_to_source_time_and_preserves_reverse_drags() {
        let rect = Rect::from_min_max(Pos2::new(100.0, 0.0), Pos2::new(500.0, 200.0));
        assert_eq!(sample_at(100.0, rect, 480000, 1440000), 480000);
        assert_eq!(sample_at(300.0, rect, 480000, 1440000), 960000);
        assert_eq!(sample_at(900.0, rect, 480000, 1440000), 1440000);
        assert_eq!(sample_at(-100.0, rect, -48000, 0), -48000);
        assert_eq!(ordered(50, 10), Some((10, 50)));
        assert_eq!(ordered(10, 10), None);
        assert_eq!(label_name(0), "Room");
        assert_eq!(label_name(0b10000001), "Mic 1 + Mic 8");
    }

    #[test]
    fn escape_keeps_a_completed_source_time_selection() {
        let context = egui::Context::default();
        let mut workspace = SessionUi {
            selection: Some((800000, 900000)),
            ..Default::default()
        };
        navigation_frame(
            &context,
            &mut workspace,
            &navigation_view(),
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
        );
        assert_eq!(workspace.selection, Some((800000, 900000)));
    }

    #[test]
    fn labeling_popup_requires_replacement_and_shows_gap_recovery() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 8000, false);
        }
        fixture.engine().label(0, 4000, Some(1)).unwrap();
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let frame = |workspace: &mut SessionUi, events| {
            workspace_frame(&context, workspace, &probe.params, &state, events)
        };
        let click = |workspace: &mut SessionUi, text: &str| {
            click_control(&context, workspace, &probe.params, &state, text)
        };
        let mut workspace = SessionUi::default();
        frame(&mut workspace, vec![]);
        workspace.selection = Some((2000, 6000));
        click(&mut workspace, "Label selection…");
        click(&mut workspace, "Mic 2 only");
        assert_eq!(
            fixture.engine().view(None, None, 32).unwrap().labels[0].mask,
            1
        );
        assert_eq!(workspace.replacement, Some((2000, 6000, 2)));
        click(&mut workspace, "Select visible");
        assert!(
            workspace.replacement.is_none(),
            "A different selection must discard the old replacement proposal"
        );
        assert!(
            !frame(&mut workspace, vec![])
                .iter()
                .any(|widget| widget.0 == "Replace examples")
        );
        assert_eq!(
            fixture.engine().view(None, None, 32).unwrap().labels,
            vec![crate::session_analysis::LabelRange {
                start: 0,
                end: 4000,
                mask: 1
            }]
        );
        workspace.selection = Some((2000, 6000));
        click(&mut workspace, "Label selection…");
        click(&mut workspace, "Mic 2 only");
        click(&mut workspace, "Replace examples");
        assert_eq!(
            fixture.engine().view(None, None, 32).unwrap().labels[1].mask,
            2
        );
        workspace.selection = Some((7900, 9000));
        click(&mut workspace, "Label selection…");
        click(&mut workspace, "Room");
        assert!(workspace.replacement.is_none());
        let widgets = frame(&mut workspace, vec![]);
        let (_, rect, clip) = widgets
            .iter()
            .find(|widget| widget.0.contains("gaps cannot be labeled"))
            .expect("Label error must explain recovery");
        assert!(clip.contains_rect(*rect), "Gap recovery must be visible");
    }
    #[test]
    fn sound_indicators_ease_for_110_ms_without_delaying_shared_values() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 160000, false);
        }
        let mut settings = crate::session_analysis::Settings {
            reduction_db: -48.0,
            ..Default::default()
        };
        fixture.engine().set_settings(settings).unwrap();
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        let frame = |workspace: &mut SessionUi, now| {
            let mut output = context.run_ui(
                egui::RawInput {
                    time: Some(now),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                    ..Default::default()
                },
                |ui| workspace.show(ui, &probe.params, None, &state),
            );
            let text: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                    _ => None,
                })
                .collect();
            let cues: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Circle(circle) if circle.radius == 8.0 => {
                        output.shapes.iter().find_map(|shape| match &shape.shape {
                            egui::Shape::LineSegment { points, stroke }
                                if stroke.color == TEAL
                                    && ((points[1] - circle.center).length() - 7.0).abs()
                                        < 0.01 =>
                            {
                                Some((points[1] - circle.center) / 7.0)
                            }
                            _ => None,
                        })
                    }
                    _ => None,
                })
                .collect();
            output.textures_delta.clear();
            (
                text,
                cues,
                output.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            )
        };
        let (_, initial, _) = frame(&mut workspace, 10.0);
        assert_eq!(
            initial.len(),
            3,
            "Each shared numeric control needs a visual cue"
        );
        assert!(
            (initial[0]
                - egui::vec2(
                    -std::f32::consts::FRAC_1_SQRT_2,
                    std::f32::consts::FRAC_1_SQRT_2
                ))
            .length()
                < 0.001
        );
        settings.reduction_db = 0.0;
        fixture.engine().set_settings(settings).unwrap();
        // Shared snapshots refresh at 33 ms; the synthetic animation clock stays explicit.
        std::thread::sleep(Duration::from_millis(35));
        let (text, changed, _) = frame(&mut workspace, 10.0);
        assert!(
            text.windows(2)
                .any(|pair| pair[0] == "0.0" && pair[1] == " dB")
        );
        let shared = fixture.engine().view(None, None, 32).unwrap();
        assert_eq!(shared.settings, settings);
        assert!(
            !shared.ready,
            "Sound changes retain explicit Analyze semantics"
        );
        assert!(
            text.iter()
                .any(|label| label.contains("Sound settings changed. Analyze again"))
        );
        assert!(text.iter().any(|label| label == "Original audio preserved"));
        assert!((changed[0] - initial[0]).length() < 0.001);
        let (_, middle, _) = frame(&mut workspace, 10.055);
        assert!(
            (middle[0] - egui::vec2(0.980785, 0.195090)).length() < 0.001,
            "The 55 ms cue follows the established cubic ease-out: {:?}",
            middle[0]
        );
        let (_, settled, _) = frame(&mut workspace, 10.110);
        assert!(
            (settled[0]
                - egui::vec2(
                    std::f32::consts::FRAC_1_SQRT_2,
                    std::f32::consts::FRAC_1_SQRT_2
                ))
            .length()
                < 0.001
        );
        settings.reduction_db = -48.0;
        fixture.engine().set_settings(settings).unwrap();
        std::thread::sleep(Duration::from_millis(35));
        frame(&mut workspace, 10.200);
        let (_, reversing, _) = frame(&mut workspace, 10.255);
        settings.reduction_db = -24.0;
        fixture.engine().set_settings(settings).unwrap();
        std::thread::sleep(Duration::from_millis(35));
        let (_, retargeted, _) = frame(&mut workspace, 10.255);
        assert!(
            (retargeted[0] - reversing[0]).length() < 0.001,
            "Repeated input retargets from the current visual position"
        );
        let (_, settled, _) = frame(&mut workspace, 10.365);
        assert!((settled[0] - egui::vec2(0.0, -1.0)).length() < 0.001);
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Shared sound & cache…",
        );
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Reduced motion",
        );
        settings.reduction_db = 0.0;
        fixture.engine().set_settings(settings).unwrap();
        std::thread::sleep(Duration::from_millis(35));
        let now = context.input(|input| input.time);
        let (_, snapped, _) = frame(&mut workspace, now);
        assert!(
            (snapped[0]
                - egui::vec2(
                    std::f32::consts::FRAC_1_SQRT_2,
                    std::f32::consts::FRAC_1_SQRT_2
                ))
            .length()
                < 0.001
        );
        workspace_frame(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Shared sound & cache…",
        );
        click_control(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            "Reduced motion",
        );
        workspace_frame(
            &context,
            &mut workspace,
            &probe.params,
            &state,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        settings.reduction_db = -48.0;
        fixture.engine().set_settings(settings).unwrap();
        std::thread::sleep(Duration::from_millis(35));
        let now = context.input(|input| input.time) + 0.1;
        frame(&mut workspace, now);
        let (_, moving, _) = frame(&mut workspace, now + 0.055);
        assert!((moving[0] - initial[0]).length() > 0.1);
        workspace.editor_closed();
        let (_, reopened, _) = frame(&mut workspace, now + 0.055);
        assert!(
            (reopened[0] - initial[0]).length() < 0.001,
            "Reopening snaps to the accepted setting"
        );
        frame(&mut workspace, now + 0.2);
        let (_, _, settled_delay) = frame(&mut workspace, now + 0.3);
        assert!(
            settled_delay > Duration::ZERO,
            "Settled cues must not keep requesting frames"
        );
    }

    #[test]
    fn hidden_sound_controls_do_not_keep_requesting_animation_frames() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 160000, false);
        }
        let mut settings = crate::session_analysis::Settings {
            reduction_db: -48.0,
            ..Default::default()
        };
        fixture.engine().set_settings(settings).unwrap();
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        let mut workspace = SessionUi::default();
        let mut frame = |now, hidden| {
            let mut output = context.run_ui(
                egui::RawInput {
                    time: Some(now),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(720.0, 560.0))),
                    ..Default::default()
                },
                |ui| {
                    if hidden {
                        ui.set_invisible();
                    }
                    workspace.show(ui, &probe.params, None, &state);
                },
            );
            output.textures_delta.clear();
            output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
        };
        frame(10.0, false);
        settings.reduction_db = 0.0;
        fixture.engine().set_settings(settings).unwrap();
        std::thread::sleep(Duration::from_millis(35));
        frame(10.0, true);
        frame(10.020, true);
        assert!(
            frame(10.040, true) > Duration::ZERO,
            "Hidden controls must not drive a visual interpolation clock"
        );
    }

    #[test]
    fn compact_workspace_shows_actual_shared_sound_values_and_analysis_readiness() {
        use crate::session_mode::integration_tests::{Fixture, visual_capture};
        let fixture = Fixture::new(8);
        for member in 0..8 {
            visual_capture(fixture.engine(), member);
        }
        fixture.engine().label(0, 8000, Some(0)).unwrap();
        fixture
            .engine()
            .set_settings(crate::session_analysis::Settings {
                reduction_db: -18.0,
                attack_ms: 22.0,
                release_ms: 120.0,
            })
            .unwrap();
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        crate::editor::style(&context);
        let mut workspace = SessionUi::default();
        let widgets = workspace_frame(&context, &mut workspace, &probe.params, &state, vec![]);
        for expected in [
            "Shared sound",
            "Reduction",
            "Fade in",
            "Fade out",
            "Analyze session",
        ] {
            let (_, bounds, clip) = widgets.iter().find(|(text, _, _)| text.replace('−', "-") == expected)
                .unwrap_or_else(|| panic!("Actual shared control must be visible without opening a menu: {expected}; visible text: {:?}", widgets.iter().map(|widget| &widget.0).collect::<Vec<_>>()));
            assert!(
                clip.contains_rect(*bounds),
                "Shared control must remain reachable at720×560: {expected}"
            );
        }
        // egui paints the editable number and its unit as adjacent text atoms.
        for (value, unit) in [("-18.0", " dB"), ("22.0", " ms"), ("120.0", " ms")] {
            let pair = widgets
                .windows(2)
                .find(|pair| pair[0].0.replace('−', "-") == value && pair[1].0 == unit)
                .unwrap_or_else(|| {
                    panic!("Shared value and unit must be visible together: {value}{unit}")
                });
            for (_, bounds, clip) in pair {
                assert!(
                    clip.contains_rect(*bounds),
                    "Shared value must remain reachable: {value}{unit}"
                );
            }
            assert!((pair[0].1.center().y - pair[1].1.center().y).abs() < 2.0);
        }
        let (_, bounds, clip) = widgets
            .iter()
            .find(|(text, _, _)| text.contains("Sound settings changed. Analyze again"))
            .expect("The actual stale-analysis reason must remain visible beside the controls");
        assert!(clip.contains_rect(*bounds));
        assert!(!fixture.engine().view(None, None, 32).unwrap().ready);
    }

    #[test]
    fn full_session_workspace_renders_actual_shared_capture_and_controls() {
        use crate::session_mode::integration_tests::{Fixture, visual_capture};
        let fixture = Fixture::new(8);
        for member in 0..8 {
            visual_capture(fixture.engine(), member);
        }
        fixture.engine().label(0, 8000, Some(0)).unwrap();
        fixture.engine().label(16000, 24000, Some(129)).unwrap();
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let mut probe = crate::FlProbe::default();
        Arc::get_mut(&mut probe.params).unwrap().group =
            IntParam::new("Session group", 1, IntRange::Linear { min: 0, max: 8 });
        let params = probe.params.clone();
        for (name, width, height, scale) in [
            ("session-workspace-100", 1000, 680, 1.0),
            ("session-workspace-150", 1000, 680, 1.5),
            ("session-workspace-200", 1000, 680, 2.0),
            ("session-workspace-compact-100", 720, 560, 1.0),
            ("session-workspace-compact-150", 720, 560, 1.5),
            ("session-workspace-compact-200", 720, 560, 2.0),
        ] {
            let context = egui::Context::default();
            crate::editor::style(&context);
            let mut workspace = SessionUi::default();
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(width as f32, height as f32),
                )),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let mut output = context.run_ui(input, |ui| {
                workspace.show(ui, &params, None, &state);
                assert!(ui.min_rect().right() <= width as f32 + 1.0);
                assert!(
                    ui.min_rect().bottom() <= height as f32,
                    "workspace controls must remain reachable"
                );
            });
            let analyze = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == "Analyze session" => {
                    Some((shape.clip_rect, text.pos, text.galley.size()))
                }
                _ => None,
            });
            // Contract: 16 logical px outer margin; no visible text touches the editor edge.
            let content = Rect::from_min_max(
                Pos2::new(16.0, 0.0),
                Pos2::new(width as f32 - 16.0, height as f32),
            )
            .expand(0.5);
            for shape in &output.shapes {
                if let egui::Shape::Text(text) = &shape.shape {
                    let visible = Rect::from_min_size(text.pos, text.galley.size())
                        .intersect(shape.clip_rect);
                    assert!(
                        !visible.is_positive() || content.contains_rect(visible),
                        "{:?} at {visible:?} ignores the outer margin at {width}×{height}",
                        text.galley.job.text
                    );
                }
            }
            if let Ok(directory) = std::env::var("CLEANSLATE_PLUGIN_CAPTURES") {
                std::fs::create_dir_all(&directory).unwrap();
                crate::editor_capture::write_capture(
                    &context,
                    &mut output,
                    &std::path::Path::new(&directory).join(format!("{name}.ppm")),
                    (width as f32 * scale) as usize,
                    (height as f32 * scale) as usize,
                )
                .unwrap();
            } else {
                output.textures_delta.clear();
            }
            let analyze = analyze.expect("Analyze must be drawn");
            assert!(
                analyze
                    .0
                    .contains_rect(Rect::from_min_size(analyze.1, analyze.2)),
                "Analyze must be visible at {width}×{height}: {analyze:?}"
            );
        }
    }

    #[test]
    fn capture_worker_contention_retains_the_last_waveform_and_selection() {
        use crate::session_mode::integration_tests::{Fixture, direct_capture};
        let fixture = Fixture::new(2);
        for member in 0..2 {
            direct_capture(fixture.engine(), member, 0, 8000, false);
        }
        let state = GuiState::new();
        *state.capture.lock() = Some(fixture.engine().clone());
        let probe = crate::FlProbe::default();
        let context = egui::Context::default();
        let mut workspace = SessionUi::default();
        let frame = |workspace: &mut SessionUi| {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 680.0))),
                    ..Default::default()
                },
                |ui| workspace.show(ui, &probe.params, None, &state),
            );
            output.textures_delta.clear();
        };
        frame(&mut workspace);
        assert_eq!(workspace.last_view.as_ref().unwrap().tracks.len(), 2);
        workspace.selection = Some((100, 500));
        workspace.last_refresh = None;
        fixture.with_worker_lock(|| frame(&mut workspace));
        assert_eq!(workspace.last_view.as_ref().unwrap().tracks.len(), 2);
        assert_eq!(workspace.selection, Some((100, 500)));
    }

    #[test]
    fn eight_source_time_lanes_render_at_compact_and_full_widths() {
        use crate::{
            session_analysis::{LabelRange, Settings},
            session_mode::{TrackView, WavePeak},
        };
        let view = SessionView {
            rate: 48000,
            start: 480000,
            end: 3360000,
            captured_end: 3360000,
            tracks: (0..8)
                .map(|member| TrackView {
                    member,
                    present: member != 7,
                    verified: member != 6,
                    peaks: (0..300)
                        .filter(|index| !(100..150).contains(index))
                        .map(|index| {
                            let amplitude =
                                0.05 + ((index * 37 + member * 11) % 100) as f32 / 120.0;
                            WavePeak {
                                start: 480000 + index as i64 * 9600,
                                end: 480000 + (index as i64 + 1) * 9600,
                                min: -amplitude,
                                max: amplitude * 0.8,
                            }
                        })
                        .collect(),
                })
                .collect(),
            labels: vec![
                LabelRange {
                    start: 600000,
                    end: 900000,
                    mask: 0,
                },
                LabelRange {
                    start: 2000000,
                    end: 2400000,
                    mask: 129,
                },
            ],
            message: String::new(),
            busy: false,
            ready: false,
            settings: Settings::default(),
        };
        for (name, width) in [
            ("session-timeline", 1000),
            ("session-timeline-compact", 720),
        ] {
            let context = egui::Context::default();
            context.set_visuals(egui::Visuals::dark());
            let mut workspace = SessionUi {
                selection: Some((2500000, 2800000)),
                ..Default::default()
            };
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        Pos2::ZERO,
                        egui::vec2(width as f32, 410.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    workspace.waveforms(ui, &view, 390.0, None);
                    assert!(ui.min_rect().right() <= width as f32 + 1.0);
                    assert!(ui.min_rect().bottom() <= 410.0);
                },
            );
            assert!(!output.shapes.is_empty());
            if let Ok(directory) = std::env::var("CLEANSLATE_PLUGIN_CAPTURES") {
                std::fs::create_dir_all(&directory).unwrap();
                crate::editor_capture::write_capture(
                    &context,
                    &mut output,
                    &std::path::Path::new(&directory).join(format!("{name}.ppm")),
                    width,
                    410,
                )
                .unwrap();
            } else {
                output.textures_delta.clear();
            }
        }
    }
}
