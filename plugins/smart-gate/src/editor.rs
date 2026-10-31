use crate::{
    CONSENT_MASK, Consent, DetectionState, GateParams,
    history::{BINS, Bin},
};
use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke};
use nice_plug::context::gui::GuiContext;
use nice_plug_egui::NiceEguiApp;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
const INPUT: Color32 = Color32::from_rgb(125, 140, 155);
const OUTPUT: Color32 = Color32::from_rgb(78, 215, 190);
const REDUCTION: Color32 = Color32::from_rgb(191, 164, 244);
const MUTED: Color32 = Color32::from_rgb(173, 185, 198);
const PANEL: Color32 = Color32::from_rgb(32, 34, 38);
const PLOT: Color32 = Color32::from_rgb(18, 21, 27);
const WAITING: Color32 = Color32::from_rgb(222, 189, 128);
const ERROR: Color32 = Color32::from_rgb(249, 151, 125);
pub struct Panel {
    params: Arc<GateParams>,
    consent: Arc<AtomicU64>,
    detection_state: Arc<AtomicU8>,
    context: Option<GuiContext>,
    last_meter: u64,
    last_update: f64,
    generation: u64,
    bins: [Option<Bin>; BINS],
    frozen: bool,
    show_original: bool,
    show_processed: bool,
    snapshot_sequence: Option<u64>,
    range_gesture: bool,
    meter_levels: [f32; 2],
    last_frame: f64,
    range_start: f32,
    range_cancelled: bool,
    resize_start: Option<egui::Vec2>,
    display_sequence: f64,
    history_offset: f32,
    reduced_motion: bool,
    observation: Option<crate::ui_observation::Observation>,
}
impl Panel {
    pub fn new(
        params: Arc<GateParams>,
        consent: Arc<AtomicU64>,
        detection_state: Arc<AtomicU8>,
    ) -> Self {
        Self {
            params,
            consent,
            detection_state,
            context: None,
            last_meter: 0,
            last_update: f64::NEG_INFINITY,
            generation: 0,
            bins: [None; BINS],
            frozen: false,
            show_original: true,
            show_processed: true,
            snapshot_sequence: None,
            range_gesture: false,
            meter_levels: [0.0; 2],
            last_frame: 0.0,
            range_start: 6.0,
            range_cancelled: false,
            resize_start: None,
            display_sequence: 0.0,
            history_offset: 0.0,
            reduced_motion: !system_animations_enabled(),
            observation: None,
        }
    }
}
impl NiceEguiApp for Panel {
    fn build(
        &mut self,
        context: egui::Context,
        gui: GuiContext,
        _: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        style(&context);
        self.context = Some(gui);
        self.observation = crate::ui_observation::Observation::from_environment();
        Ok(())
    }
    fn editor_closed(&mut self) {
        self.end_range_gesture();
        self.context = None;
        if let Some(observation) = self.observation.take() {
            observation.finish();
        }
        println!("SMART_GATE_EDITOR_CLOSED: gestures retired");
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut nice_plug_egui::Frame) {
        let started = std::time::Instant::now();
        self.show(ui);
        let rect = Rect::from_min_size(
            ui.max_rect().right_bottom() - egui::vec2(16.0, 16.0),
            egui::vec2(16.0, 16.0),
        );
        let response = ui.interact(rect, ui.scope_id().with("resize"), egui::Sense::drag());
        if response.drag_started() {
            self.resize_start = Some(ui.max_rect().size());
        }
        if response.dragged()
            && let Some(start) = self.resize_start
        {
            let size = (start + response.total_drag_delta().unwrap_or_default())
                .max(egui::vec2(640.0, 440.0));
            ui.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }
        if response.drag_stopped() {
            self.resize_start = None;
        }
        nice_plug_egui::resizable_window::paint_resize_corner(ui, &response);
        if let Some(observation) = &mut self.observation {
            observation.record(started);
        }
    }
    fn resized(&mut self, size: nice_plug_egui::baseview::WindowSize) {
        println!(
            "SMART_GATE_EDITOR_RESIZED: logical={}x{}, physical={}x{}, scale={}",
            size.logical.width,
            size.logical.height,
            size.physical.width,
            size.physical.height,
            size.scale_factor
        );
    }
}

fn system_animations_enabled() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, flags: u32) -> i32;
        }
        let mut enabled = 1_i32;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL into valid stack storage.
        unsafe {
            if SystemParametersInfoW(4162, 0, &mut enabled, 0) != 0 {
                return enabled != 0;
            }
        }
    }
    true
}
pub(crate) fn style(context: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.override_text_color = Some(Color32::from_rgb(228, 231, 235));
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(52, 57, 64);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(65, 75, 79);
    visuals.widgets.active.bg_fill = Color32::from_rgb(48, 95, 84);
    visuals.selection.bg_fill = Color32::from_rgb(38, 80, 72);
    visuals.selection.stroke = Stroke::new(2.0, Color32::from_rgb(154, 197, 255));
    context.set_visuals(visuals);
    context.style_mut_of(egui::Theme::Dark, |style| {
        style.animation_time = 0.12;
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(13.0));
    });
}

fn tonal_surface(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::epaint::Mesh::default();
    for (point, color) in [
        (rect.left_top(), top),
        (rect.right_top(), top),
        (rect.right_bottom(), bottom),
        (rect.left_bottom(), bottom),
    ] {
        mesh.colored_vertex(point, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}

fn switch(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    color: Color32,
    width: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
    });
    let duration = ui.style().animation_time;
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() || response.has_focus(),
        duration,
    );
    let active = ui
        .ctx()
        .animate_bool_with_time(response.id.with("selected"), selected, duration);
    let color = if ui.is_enabled() {
        color
    } else {
        MUTED.gamma_multiply(0.45)
    };
    let p = ui.painter();
    p.rect_filled(rect, 4.0, Color32::from_rgb(24, 28, 33));
    p.rect_filled(
        rect.shrink(1.0),
        3.0,
        color.gamma_multiply(
            active * 0.13
                + hover * 0.08
                + if response.is_pointer_button_down_on() {
                    0.10
                } else {
                    0.0
                },
        ),
    );
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected {
                color
            } else {
                Color32::from_rgb(65, 72, 81)
            },
        ),
    );
    if response.has_focus() {
        p.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, Color32::from_rgb(154, 197, 255)),
            egui::StrokeKind::Inside,
        );
    }
    let icon = rect.left_center() + egui::vec2(13.0, 0.0);
    let stroke = Stroke::new(1.3, if selected { color } else { MUTED });
    if label == "Freeze" {
        for x in [-2.0, 2.0] {
            p.line_segment(
                [icon + egui::vec2(x, -4.0), icon + egui::vec2(x, 4.0)],
                stroke,
            );
        }
    } else if label == "Bypass" {
        let points = (0..=20)
            .map(|i| {
                let a = 0.6 + i as f32 / 20.0 * (std::f32::consts::TAU - 1.2);
                icon + egui::vec2(a.sin(), -a.cos()) * 4.5
            })
            .collect();
        p.add(egui::Shape::line(points, stroke));
        p.line_segment([icon + egui::vec2(0.0, -6.0), icon], stroke);
    } else if label.ends_with("gate") {
        p.add(egui::Shape::convex_polygon(
            vec![
                icon + egui::vec2(-3.0, -4.0),
                icon + egui::vec2(4.0, 0.0),
                icon + egui::vec2(-3.0, 4.0),
            ],
            stroke.color,
            Stroke::NONE,
        ));
    } else {
        let points = [
            (-5.0, 0.0),
            (-3.0, 0.0),
            (-1.0, -4.0),
            (1.0, 4.0),
            (3.0, -2.0),
            (5.0, 0.0),
        ]
        .into_iter()
        .map(|(x, y)| icon + egui::vec2(x, y))
        .collect();
        p.add(egui::Shape::line(points, stroke));
    }
    p.text(
        rect.center() + egui::vec2(6.0, 0.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        if selected || hover > 0.0 {
            Color32::from_rgb(231, 236, 240)
        } else {
            MUTED
        },
    );
    response
}
fn reduction(gain: f32) -> f32 {
    if gain.is_finite() && gain > 0.0 {
        (-20.0 * gain.log10()).clamp(0.0, 6.0)
    } else {
        0.0
    }
}
fn db(peak: f32) -> f32 {
    if peak > 0.0 {
        20.0 * peak.log10()
    } else {
        -120.0
    }
}
impl Panel {
    fn graph(&mut self, ui: &mut egui::Ui, current: Option<Bin>, fresh: bool, applied: f32) {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(
                ui.available_width(),
                (ui.available_height() - 126.0).max(190.0),
            ),
            egui::Sense::hover(),
        );
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, PLOT);
        tonal_surface(&p, rect, PLOT, Color32::from_rgb(29, 32, 38));
        let left = rect.left() + 14.0;
        let right = rect.right() - 120.0;
        let width = right - left;
        let bottom = rect.bottom() - 30.0;
        let gain_top = rect.top() + 25.0;
        let gain_height = 26.0;
        let wave_top = gain_top + gain_height + 32.0;
        let wave_height = bottom - wave_top;
        let text = |position, align, label: &str, color| {
            p.text(position, align, label, FontId::proportional(12.0), color);
        };
        text(
            Pos2::new(left, rect.top() + 7.0),
            Align2::LEFT_TOP,
            "Applied reduction",
            REDUCTION,
        );
        text(
            Pos2::new(right, gain_top),
            Align2::RIGHT_BOTTOM,
            "0 dB",
            REDUCTION,
        );
        text(
            Pos2::new(right, gain_top + gain_height),
            Align2::RIGHT_TOP,
            "−6 dB",
            REDUCTION,
        );
        for second in 0..=5 {
            let x = right - width * second as f32 / 5.12;
            p.line_segment(
                [Pos2::new(x, gain_top), Pos2::new(x, bottom)],
                Stroke::new(1.0, Color32::from_rgb(36, 41, 50)),
            );
            let label = if second == 0 {
                if self.frozen {
                    "Held"
                } else if fresh {
                    "Now"
                } else {
                    "Last"
                }
                .into()
            } else {
                format!("−{second}s")
            };
            text(
                Pos2::new(x, bottom + 21.0),
                Align2::CENTER_BOTTOM,
                &label,
                MUTED,
            );
        }
        for level in [0, -18, -36, -54, -72, -90] {
            let y = bottom - (level as f32 + 90.0) / 90.0 * wave_height;
            p.line_segment(
                [Pos2::new(left, y), Pos2::new(right, y)],
                Stroke::new(1.0, Color32::from_rgb(40, 45, 54)),
            );
            text(
                Pos2::new(right - 4.0, y - 2.0),
                Align2::RIGHT_BOTTOM,
                &format!("{level}"),
                MUTED,
            );
        }
        let step = width / BINS as f32;
        for (visible, input, color) in [
            (self.show_original, true, INPUT),
            (self.show_processed, false, OUTPUT),
        ] {
            if !visible {
                continue;
            }
            let mut mesh = egui::epaint::Mesh::default();
            let mut outline = Vec::with_capacity(BINS);
            let mut previous: Option<Pos2> = None;
            for (i, bin) in self.bins.iter().enumerate() {
                let Some(bin) = bin else {
                    previous = None;
                    if !outline.is_empty() {
                        p.add(egui::Shape::line(
                            std::mem::take(&mut outline),
                            Stroke::new(1.0, color),
                        ));
                    }
                    continue;
                };
                let peak = if input { bin.input } else { bin.output };
                let y = bottom - ((db(peak) + 90.0) / 90.0).clamp(0.0, 1.0) * wave_height;
                let point = Pos2::new(
                    (left + (i as f32 + self.history_offset) * step).min(right),
                    y,
                );
                if let Some(old) = previous {
                    let base = mesh.vertices.len() as u32;
                    let top_color = Color32::from_rgba_unmultiplied(
                        color.r(),
                        color.g(),
                        color.b(),
                        if input { 150 } else { 175 },
                    );
                    let base_color =
                        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 24);
                    mesh.colored_vertex(old, top_color);
                    mesh.colored_vertex(point, top_color);
                    mesh.colored_vertex(Pos2::new(point.x, bottom), base_color);
                    mesh.colored_vertex(Pos2::new(old.x, bottom), base_color);
                    mesh.add_triangle(base, base + 1, base + 2);
                    mesh.add_triangle(base, base + 2, base + 3);
                }
                outline.push(point);
                previous = Some(point);
            }
            p.add(egui::Shape::mesh(mesh));
            p.add(egui::Shape::line(outline, Stroke::new(1.0, color)));
        }
        let mut previous: Option<Pos2> = None;
        let mut peak_reduction = (0.0_f32, Pos2::ZERO);
        let mut gain_mesh = egui::epaint::Mesh::default();
        let mut gain_outline = Vec::with_capacity(BINS);
        for (i, bin) in self.bins.iter().enumerate() {
            let Some(bin) = bin else {
                previous = None;
                if !gain_outline.is_empty() {
                    p.add(egui::Shape::line(
                        std::mem::take(&mut gain_outline),
                        Stroke::new(1.7, REDUCTION),
                    ));
                }
                continue;
            };
            let value = reduction(bin.gain);
            let point = Pos2::new(
                (left + (i as f32 + self.history_offset) * step).min(right),
                gain_top + value / 6.0 * gain_height,
            );
            if value > peak_reduction.0 {
                peak_reduction = (value, point);
            }
            if let Some(old) = previous {
                let base = gain_mesh.vertices.len() as u32;
                let shade = Color32::from_rgba_unmultiplied(191, 164, 244, 18);
                for point in [
                    Pos2::new(old.x, gain_top),
                    Pos2::new(point.x, gain_top),
                    point,
                    old,
                ] {
                    gain_mesh.colored_vertex(point, shade);
                }
                gain_mesh.add_triangle(base, base + 1, base + 2);
                gain_mesh.add_triangle(base, base + 2, base + 3);
            }
            gain_outline.push(point);
            previous = Some(point);
        }
        p.add(egui::Shape::mesh(gain_mesh));
        p.add(egui::Shape::line(gain_outline, Stroke::new(1.7, REDUCTION)));
        if peak_reduction.0 >= 0.1 {
            let position = Pos2::new(
                peak_reduction.1.x.clamp(left + 35.0, right - 35.0),
                gain_top + gain_height + 8.0,
            );
            text(
                position,
                Align2::CENTER_TOP,
                &format!("−{:.1} dB peak", peak_reduction.0),
                REDUCTION,
            );
        }
        text(
            Pos2::new(left + 4.0, wave_top - 19.0),
            Align2::LEFT_TOP,
            if self.show_original {
                "Original"
            } else {
                "Original hidden"
            },
            if self.show_original { INPUT } else { MUTED },
        );
        text(
            Pos2::new(left + 112.0, wave_top - 19.0),
            Align2::LEFT_TOP,
            if self.show_processed {
                "Processed"
            } else {
                "Processed hidden"
            },
            if self.show_processed { OUTPUT } else { MUTED },
        );
        if self.detection_state.load(Ordering::Acquire) == DetectionState::Failed as u8 {
            text(
                Pos2::new((left + right) / 2.0, wave_top + wave_height / 2.0),
                Align2::CENTER_CENTER,
                "Gate unavailable · original audio is preserved",
                ERROR,
            );
        } else if self.bins.iter().all(Option::is_none) {
            text(
                Pos2::new((left + right) / 2.0, wave_top + wave_height / 2.0),
                Align2::CENTER_CENTER,
                "Play audio in your host to see the signal",
                MUTED,
            );
        }
        for (i, name, peak, color) in [
            (0, "IN", current.map_or(0.0, |b| b.input), INPUT),
            (1, "OUT", current.map_or(0.0, |b| b.output), OUTPUT),
            (2, "GR", applied, REDUCTION),
        ] {
            let x = rect.right() - 98.0 + i as f32 * 34.0;
            text(
                Pos2::new(x + 7.0, rect.top() + 8.0),
                Align2::CENTER_TOP,
                name,
                MUTED,
            );
            let bar = Rect::from_min_max(
                Pos2::new(x, if i == 2 { gain_top } else { wave_top }),
                Pos2::new(x + 10.0, bottom),
            );
            p.rect_filled(bar, 2.0, Color32::from_rgb(41, 47, 55));
            let level = if i == 2 {
                applied / 6.0
            } else {
                self.meter_levels[i]
            };
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(
                        bar.left(),
                        if i == 2 {
                            bar.top()
                        } else {
                            bar.bottom() - bar.height() * level
                        },
                    ),
                    Pos2::new(
                        bar.right(),
                        if i == 2 {
                            bar.top() + bar.height() * level
                        } else {
                            bar.bottom()
                        },
                    ),
                ),
                2.0,
                if i != 2 && peak > 1.0 && fresh {
                    Color32::from_rgb(249, 129, 113)
                } else {
                    color
                },
            );
            let label = if i == 2 {
                format!("{applied:.1}")
            } else if fresh && peak > 0.000001 {
                format!("{:.0}", db(peak))
            } else {
                "−∞".into()
            };
            text(
                Pos2::new(x + 5.0, bottom + 5.0),
                Align2::CENTER_TOP,
                &label,
                MUTED,
            );
        }
        text(
            Pos2::new(rect.right() - 74.0, bottom + 30.0),
            Align2::CENTER_BOTTOM,
            "dBFS",
            MUTED,
        );
        text(
            Pos2::new(rect.right() - 23.0, bottom + 30.0),
            Align2::CENTER_BOTTOM,
            "dB",
            MUTED,
        );
        ui.advance_cursor_after_rect(rect);
    }

    fn range(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let center = rect.left_center() + egui::vec2(58.0, 0.0);
        let dial = Rect::from_center_size(center, egui::vec2(102.0, 102.0));
        let response = ui.interact(
            dial,
            ui.scope_id().with("range-dial"),
            egui::Sense::click_and_drag(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::slider(ui.is_enabled(), self.params.range.value() as f64, "Range")
        });
        let mut range = self.params.range.value();
        if response.drag_started() {
            self.range_start = range;
            self.range_cancelled = false;
            response.request_focus();
        }
        if response.dragged() && !self.range_cancelled {
            let delta = ui.input(|i| i.pointer.delta());
            let precision = ui.input(|i| if i.modifiers.shift { 0.005 } else { 0.04 });
            range = (range + (delta.x - delta.y) * precision).clamp(0.0, 6.0);
        }
        if response.has_focus() {
            let step = ui.input(|i| if i.modifiers.shift { 0.01 } else { 0.1 });
            if ui.input(|i| {
                i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::ArrowRight)
            }) {
                range = (range + step).min(6.0);
            }
            if ui.input(|i| {
                i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::ArrowLeft)
            }) {
                range = (range - step).max(0.0);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) && self.range_gesture {
            range = self.range_start;
            self.range_cancelled = true;
        }
        if response.hovered() && !ui.input(|i| i.pointer.any_down()) {
            let wheel: f32 = ui.input(|i| {
                i.raw
                    .events
                    .iter()
                    .filter_map(|event| {
                        if let egui::Event::MouseWheel { unit, delta, .. } = event {
                            Some(
                                delta.y
                                    * match unit {
                                        egui::MouseWheelUnit::Point => 1.0,
                                        egui::MouseWheelUnit::Line => 40.0,
                                        egui::MouseWheelUnit::Page => 100.0,
                                    },
                            )
                        } else {
                            None
                        }
                    })
                    .sum()
            });
            let step = ui.input(|i| if i.modifiers.shift { 0.001 } else { 0.01 });
            range = (range + wheel * step).clamp(0.0, 6.0);
        }
        if response.double_clicked() {
            range = 6.0;
        }
        let p = ui.painter();
        let hover = ui.ctx().animate_bool_with_time(
            response.id.with("hover"),
            response.hovered() || response.has_focus(),
            ui.style().animation_time,
        );
        p.circle_filled(
            center + egui::vec2(0.0, 3.0),
            46.0,
            Color32::from_black_alpha(90),
        );
        p.circle_filled(center, 45.0, Color32::from_rgb(13, 17, 21));
        p.circle_stroke(
            center,
            44.0,
            Stroke::new(1.0 + hover, Color32::from_rgb(89, 107, 113)),
        );
        p.circle_filled(
            center - egui::vec2(0.0, 0.7),
            39.0,
            Color32::from_rgb(78, 86, 93),
        );
        p.circle_filled(
            center + egui::vec2(0.0, 0.8),
            38.0,
            Color32::from_rgb(16, 20, 25),
        );
        p.circle_filled(center, 37.0, Color32::from_rgb(42, 47, 52));
        p.circle_filled(
            center + egui::vec2(0.0, 1.5),
            35.0,
            Color32::from_rgb(32, 36, 42),
        );
        let arc = |value: f32| {
            (0..=64)
                .map(|i| {
                    let angle = std::f32::consts::PI * (0.75 + 1.5 * value * i as f32 / 64.0);
                    center + egui::vec2(angle.cos(), angle.sin()) * 43.0
                })
                .collect::<Vec<_>>()
        };
        p.add(egui::Shape::line(
            arc(1.0),
            Stroke::new(3.0, Color32::from_rgb(57, 65, 72)),
        ));
        p.add(egui::Shape::line(
            arc(range / 6.0),
            Stroke::new(3.0, OUTPUT),
        ));
        let angle = std::f32::consts::PI * (0.75 + 1.5 * range / 6.0);
        p.circle_filled(
            center + egui::vec2(angle.cos(), angle.sin()) * 33.0,
            2.0,
            OUTPUT,
        );
        p.text(
            center + egui::vec2(0.0, -15.0),
            Align2::CENTER_CENTER,
            "Range",
            FontId::proportional(12.0),
            MUTED,
        );
        let entry = ui
            .scope(|ui| {
                ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                ui.put(
                    Rect::from_center_size(center + egui::vec2(0.0, 5.0), egui::vec2(59.0, 25.0)),
                    egui::DragValue::new(&mut range)
                        .range(0.0..=6.0)
                        .speed(0.01)
                        .fixed_decimals(2)
                        .update_while_editing(false),
                )
            })
            .inner;
        ui.painter().text(
            center + egui::vec2(0.0, 24.0),
            Align2::CENTER_CENTER,
            "dB",
            FontId::proportional(11.0),
            MUTED,
        );
        ui.painter().text(
            Pos2::new(rect.left() + 124.0, center.y - 13.0),
            Align2::LEFT_CENTER,
            "Maximum attenuation",
            FontId::proportional(14.0),
            Color32::from_rgb(229, 232, 236),
        );
        ui.painter().text(
            Pos2::new(rect.left() + 124.0, center.y + 12.0),
            Align2::LEFT_CENTER,
            "0 — 6 dB",
            FontId::proportional(12.0),
            MUTED,
        );
        let held = ui.input(|input| input.pointer.any_down() && input.focused);
        if range != self.params.range.value()
            && range.is_finite()
            && let Some(context) = &self.context
        {
            let setter = context.param_setter();
            if !self.range_gesture {
                setter.begin_set_parameter(&self.params.range);
            }
            setter.set_parameter(&self.params.range, range);
            self.range_gesture = true;
        }
        if !held {
            self.range_cancelled = false;
            self.end_range_gesture();
        } else if self.range_cancelled {
            self.end_range_gesture();
        }
        entry.on_hover_text("Click to enter an exact value. Enter confirms; Escape cancels. Drag for fine adjustment.");
        response.on_hover_text(
            "Maximum reduction, 0–6 dB. Drag the dial vertically or horizontally; Shift for precision. Wheel and arrow keys adjust. Double-click the dial to reset to 6 dB. Click the number to type; Enter confirms, Escape cancels.",
        );
    }
    fn end_range_gesture(&mut self) {
        if self.range_gesture {
            if let Some(context) = &self.context {
                context.param_setter().end_set_parameter(&self.params.range);
            }
            self.range_gesture = false;
        }
    }
    pub(crate) fn status(&self) -> &'static str {
        let state = self.consent.load(Ordering::Acquire) & CONSENT_MASK;
        if state == Consent::Unavailable as u64 {
            "Not prepared · original audio"
        } else if self.detection_state.load(Ordering::Acquire) == DetectionState::Failed as u8 {
            "Processing unavailable · original audio"
        } else if self.params.bypass.value() {
            "Bypassed · original audio"
        } else if state == Consent::Armed as u64 {
            if self.detection_state.load(Ordering::Acquire) == DetectionState::Current as u8 {
                "Last block · current detection data"
            } else {
                "Waiting for current detection data · original audio"
            }
        } else {
            "Not armed · original audio"
        }
    }

    pub(crate) fn show(&mut self, ui: &mut egui::Ui) {
        style(ui.ctx());
        if self.reduced_motion {
            ui.ctx()
                .style_mut_of(egui::Theme::Dark, |s| s.animation_time = 0.0);
        }
        ui.painter().rect_filled(ui.max_rect(), 0.0, PANEL);
        let now = ui.input(|input| input.time);
        let packet = self.params.meter.load(Ordering::Relaxed);
        if packet != self.last_meter {
            self.last_meter = packet;
            self.last_update = now;
        }
        let fresh = packet != 0 && now - self.last_update < 0.25;
        let enabled = !self.params.bypass.value()
            && self.consent.load(Ordering::Acquire) & CONSENT_MASK == Consent::Armed as u64;
        let applied = if enabled && fresh {
            reduction(f32::from_bits(packet as u32))
        } else {
            0.0
        };
        let generation = self.params.history.generation.load(Ordering::SeqCst);
        if generation != self.generation {
            self.generation = generation;
            self.bins.fill(None);
            self.frozen = false;
            self.snapshot_sequence = None;
        }
        let latest = self.params.history.latest.load(Ordering::SeqCst);
        if !self.frozen && self.snapshot_sequence != Some(latest) {
            for (i, bin) in self.bins.iter_mut().enumerate() {
                *bin = self
                    .params
                    .history
                    .read(latest.saturating_sub((BINS - 1 - i) as u64));
            }
            self.snapshot_sequence = Some(latest);
        }
        let current = self.params.history.read(latest);
        let elapsed = (now - self.last_frame).clamp(0.0, 0.25) as f32;
        self.last_frame = now;
        if !self.frozen && fresh && !self.reduced_motion {
            if (latest as f64 - self.display_sequence).abs() > 4.0 {
                self.display_sequence = latest as f64;
            }
            self.display_sequence =
                (self.display_sequence + elapsed as f64 * 100.0).min(latest as f64);
            self.history_offset = (latest as f64 - self.display_sequence) as f32;
        } else if !self.frozen {
            self.history_offset = 0.0;
        }
        for (i, peak) in [
            current.map_or(0.0, |b| b.input),
            current.map_or(0.0, |b| b.output),
        ]
        .into_iter()
        .enumerate()
        {
            let target = ((db(peak) + 90.0) / 90.0).clamp(0.0, 1.0);
            self.meter_levels[i] = if !fresh {
                0.0
            } else {
                target.max(self.meter_levels[i] * (-elapsed / 0.18).exp())
            };
        }
        egui::Frame::NONE.inner_margin(egui::Margin::same(8)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
            let (header, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 58.0), egui::Sense::hover());
            let p = ui.painter();
            tonal_surface(p, header, Color32::from_rgb(45, 51, 57), PANEL);
            let crest = vec![header.left_top(), header.left_top() + egui::vec2(232.0, 0.0), header.left_top() + egui::vec2(292.0, 46.0), header.left_bottom(), header.left_top()];
            p.add(egui::Shape::convex_polygon(crest, Color32::from_rgb(37, 44, 49), Stroke::NONE));
            p.text(header.left_top() + egui::vec2(16.0, 7.0), Align2::LEFT_TOP, "CleanSlate", FontId::proportional(14.0), OUTPUT);
            p.text(header.left_top() + egui::vec2(15.0, 23.0), Align2::LEFT_TOP, "Smart Gate", FontId::proportional(25.0), Color32::from_rgb(238, 241, 244));
            let controls = Rect::from_min_max(Pos2::new(header.right() - 306.0, header.top() + 13.0), header.right_bottom());
            ui.scope_builder(egui::UiBuilder::new().max_rect(controls), |ui| { ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if switch(ui, "Original", self.show_original, INPUT, 98.0).on_hover_text("Show original peak history. Display only.").clicked() { self.show_original = !self.show_original; }
                if switch(ui, "Processed", self.show_processed, OUTPUT, 108.0).on_hover_text("Show processed peak history. Display only.").clicked() { self.show_processed = !self.show_processed; }
                if switch(ui, "Freeze", self.frozen, WAITING, 92.0).on_hover_text("Freeze history only. Audio and meters continue.").clicked() { self.frozen = !self.frozen; if !self.frozen { self.snapshot_sequence = None; } }
            }); });
            self.graph(ui, current, fresh, applied);
            let (deck, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 110.0), egui::Sense::hover());
            tonal_surface(ui.painter(), deck, Color32::from_rgb(37, 42, 48), Color32::from_rgb(27, 31, 36));
            self.range(ui, deck);
            let action_rect = Rect::from_min_max(Pos2::new(deck.right() - 270.0, deck.top() + 19.0), deck.right_bottom());
            ui.scope_builder(egui::UiBuilder::new().max_rect(action_rect), |ui| { ui.horizontal(|ui| {
                let mut bypass = self.params.bypass.value();
                let response = switch(ui, "Bypass", bypass, WAITING, 110.0);
                if response.clicked() { bypass = !bypass; }
                if response.clicked() && let Some(context) = &self.context {
                    let setter = context.param_setter();
                    setter.begin_set_parameter(&self.params.bypass);
                    setter.set_parameter(&self.params.bypass, bypass);
                    setter.end_set_parameter(&self.params.bypass);
                }
                response.on_hover_text("Original audio. Enabling the gate does not turn Bypass off.");
                let consent = self.consent.load(Ordering::Acquire);
                let armed = consent & CONSENT_MASK == Consent::Armed as u64;
                let action = if armed { "Disable gate" } else { "Enable gate" };
                let response = ui.push_id(consent & !CONSENT_MASK, |ui| {
                    ui.add_enabled_ui(consent & CONSENT_MASK != Consent::Unavailable as u64,
                        |ui| switch(ui, action, armed, OUTPUT, 140.0)).inner
                }).inner;
                if response.clicked() {
                    let next = if armed { Consent::Ready } else { Consent::Armed };
                    let _ = self.consent.compare_exchange(consent, (consent & !CONSENT_MASK) | next as u64, Ordering::AcqRel, Ordering::Acquire);
                }
                response.on_hover_text(format!("{}\nExperimental speech gating, up to the selected Range. Consent is temporary and is never restored from a project.\nFixed timing: 300 ms hold, 5 ms opening, 250 ms closing; evidence expires after 100 ms.", self.status()))
                    .on_disabled_hover_text("Gate unavailable. Activate the plugin at 44.1, 48 or 96 kHz; original audio is preserved.");
            }); });
            let state = if self.params.bypass.value() { "Original audio · bypass saved" } else if !enabled { "Gate disabled · original audio" } else if self.detection_state.load(Ordering::Acquire) == DetectionState::Failed as u8 { "Gate unavailable · original audio" } else if !fresh { "Waiting for audio" } else { "Experimental gate enabled" };
            ui.painter().text(Pos2::new(deck.right() - 270.0, deck.top() + 72.0), Align2::LEFT_CENTER, state, FontId::proportional(11.0), MUTED);
        });
        if fresh {
            // The Windows adapter owns its paced redraw timer; a second delay halves cadence.
            ui.ctx().request_repaint();
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::context::PluginApi;
    use nice_plug::context::gui::GuiContextInner;
    use nice_plug::params::Param;
    use nice_plug::params::internals::ParamPtr;
    use nice_plug::plugin::PluginState;
    use std::sync::Mutex;

    struct Host {
        params: Arc<GateParams>,
        events: Mutex<Vec<&'static str>>,
    }
    impl GuiContextInner for Host {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Vst3
        }
        unsafe fn raw_begin_set_parameter(&self, param: ParamPtr) {
            assert!(param == self.params.range.as_ptr() || param == self.params.bypass.as_ptr());
            self.events.lock().unwrap().push("begin");
        }
        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, value: f32) {
            assert!(param == self.params.range.as_ptr() || param == self.params.bypass.as_ptr());
            assert!(value.is_finite() && (0.0..=1.0).contains(&value));
            self.events.lock().unwrap().push("set");
            // SAFETY: Host retains both parameters and validates the pointer above.
            unsafe {
                param._internal_set_normalized_value(value);
            }
        }
        unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {
            self.events.lock().unwrap().push("end");
        }
        fn get_state(&self) -> PluginState {
            panic!("UI test does not serialize")
        }
        fn set_state(&self, _: PluginState) {
            panic!("UI test does not restore")
        }
        fn request_restart(&self) {
            panic!("UI must not restart processing")
        }
    }
    fn fixture() -> (egui::Context, Panel, Arc<Host>) {
        let params = Arc::new(GateParams::default());
        let host = Arc::new(Host {
            params: params.clone(),
            events: Mutex::new(Vec::new()),
        });
        let mut panel = Panel::new(
            params,
            Arc::new(AtomicU64::new(Consent::Ready as u64)),
            Arc::new(AtomicU8::new(DetectionState::Waiting as u8)),
        );
        panel.context = Some(GuiContext::new(host.clone()));
        (egui::Context::default(), panel, host)
    }
    fn draw(
        ctx: &egui::Context,
        panel: &mut Panel,
        time: f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        draw_modifiers(ctx, panel, time, events, egui::Modifiers::NONE)
    }
    fn draw_modifiers(
        ctx: &egui::Context,
        panel: &mut Panel,
        time: f64,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(640.0, 440.0))),
                time: Some(time),
                events: std::iter::once(egui::Event::ModifiersChanged(modifiers))
                    .chain(events)
                    .collect(),
                ..Default::default()
            },
            |ui| panel.show(ui),
        );
        output.textures_delta.clear();
        output
    }
    fn text_center(output: &egui::FullOutput, label: &str) -> Pos2 {
        output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == label => {
                    Some(t.pos + t.galley.size() / 2.0)
                }
                _ => None,
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing {label}: {:?}",
                    output
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::Shape::Text(t) => Some(&t.galley.job.text),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                )
            })
    }
    fn pointer(pos: Pos2, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }
    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn dial_shift_rebases_and_escape_suppresses_the_remaining_drag() {
        let (ctx, mut panel, host) = fixture();
        let output = draw(&ctx, &mut panel, 0.0, vec![]);
        let start = text_center(&output, "Range") + egui::vec2(-36.0, 0.0);
        draw(&ctx, &mut panel, 0.1, pointer(start, true));
        draw(
            &ctx,
            &mut panel,
            0.2,
            vec![egui::Event::PointerMoved(start + egui::vec2(0.0, 20.0))],
        );
        let coarse = host.params.range.value();
        draw_modifiers(
            &ctx,
            &mut panel,
            0.3,
            vec![egui::Event::PointerMoved(start + egui::vec2(0.0, 21.0))],
            egui::Modifiers::SHIFT,
        );
        assert!(
            (host.params.range.value() - (coarse - 0.005)).abs() < 0.001,
            "Shift changes only the next delta, never the gesture origin"
        );
        draw(&ctx, &mut panel, 0.4, vec![key(egui::Key::Escape)]);
        assert_eq!(host.params.range.value(), 6.0);
        draw(
            &ctx,
            &mut panel,
            0.5,
            vec![egui::Event::PointerMoved(start + egui::vec2(0.0, 60.0))],
        );
        assert_eq!(
            host.params.range.value(),
            6.0,
            "motion after Escape cannot reopen the gesture"
        );
        draw(&ctx, &mut panel, 0.6, pointer(start, false));
        assert!(
            !panel.range_cancelled,
            "release restores normal gesture ownership for the next value drag"
        );
        assert_eq!(
            host.events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| **e == "end")
                .count(),
            1
        );
    }

    #[test]
    fn outer_dial_wheel_is_one_immediate_gesture() {
        let (ctx, mut panel, host) = fixture();
        let output = draw(&ctx, &mut panel, 0.0, vec![]);
        let point = text_center(&output, "Range") + egui::vec2(-36.0, 0.0);
        draw(
            &ctx,
            &mut panel,
            0.1,
            vec![egui::Event::PointerMoved(point)],
        );
        draw(
            &ctx,
            &mut panel,
            0.2,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -10.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            }],
        );
        assert!((host.params.range.value() - 5.9).abs() < 0.001);
        assert_eq!(*host.events.lock().unwrap(), ["begin", "set", "end"]);
    }

    #[test]
    fn range_drag_is_one_host_gesture_and_close_ends_it() {
        let (ctx, mut panel, host) = fixture();
        let output = draw(&ctx, &mut panel, 0.0, vec![]);
        let start = text_center(&output, "Range") + egui::vec2(-36.0, 0.0);
        draw(&ctx, &mut panel, 0.1, pointer(start, true));
        draw(
            &ctx,
            &mut panel,
            0.2,
            vec![egui::Event::PointerMoved(start + egui::vec2(-30.0, 0.0))],
        );
        draw(
            &ctx,
            &mut panel,
            0.3,
            pointer(start + egui::vec2(-30.0, 0.0), false),
        );
        let events = host.events.lock().unwrap().clone();
        assert_eq!(
            events.iter().filter(|e| **e == "begin").count(),
            1,
            "one drag is one automation gesture"
        );
        assert_eq!(events.last(), Some(&"end"));
        assert!(host.params.range.value() < 6.0);
        host.events.lock().unwrap().clear();
        draw(&ctx, &mut panel, 0.4, pointer(start, true));
        draw(
            &ctx,
            &mut panel,
            0.5,
            vec![egui::Event::PointerMoved(start + egui::vec2(0.0, 20.0))],
        );
        panel.editor_closed();
        assert_eq!(
            host.events.lock().unwrap().last(),
            Some(&"end"),
            "close cannot leave host touch active"
        );
        assert!(!panel.range_gesture);
    }

    #[test]
    fn range_exact_entry_commits_and_escape_preserves_value() {
        let (ctx, mut panel, host) = fixture();
        let output = draw(&ctx, &mut panel, 0.0, vec![]);
        let value = text_center(&output, "6.00");
        draw(&ctx, &mut panel, 0.1, pointer(value, true));
        draw(&ctx, &mut panel, 0.2, pointer(value, false));
        draw(
            &ctx,
            &mut panel,
            0.3,
            vec![egui::Event::Text("2.75".into())],
        );
        assert_eq!(host.params.range.value(), 6.0, "draft is not audio");
        draw(&ctx, &mut panel, 0.4, vec![key(egui::Key::Enter)]);
        assert!((host.params.range.value() - 2.75).abs() < 0.001);
        let output = draw(&ctx, &mut panel, 0.5, vec![]);
        let value = text_center(&output, "2.75");
        draw(&ctx, &mut panel, 0.6, pointer(value, true));
        draw(&ctx, &mut panel, 0.7, pointer(value, false));
        draw(
            &ctx,
            &mut panel,
            0.8,
            vec![egui::Event::Text("5.5".into()), key(egui::Key::Escape)],
        );
        draw(&ctx, &mut panel, 0.9, vec![]);
        assert!(
            (host.params.range.value() - 2.75).abs() < 0.001,
            "Escape cancels a draft"
        );
        assert_eq!(*host.events.lock().unwrap(), ["begin", "set", "end"]);
        let output = draw(&ctx, &mut panel, 1.0, vec![]);
        let value = text_center(&output, "2.75");
        draw(&ctx, &mut panel, 1.1, pointer(value, true));
        draw(&ctx, &mut panel, 1.2, pointer(value, false));
        draw(
            &ctx,
            &mut panel,
            1.3,
            vec![egui::Event::Text("1.25".into())],
        );
        panel.editor_closed();
        assert!(
            (host.params.range.value() - 2.75).abs() < 0.001,
            "closing never commits the exact-entry draft"
        );
    }

    #[test]
    fn frozen_and_stopped_history_never_claim_now_and_reset_retires_freeze() {
        let (ctx, mut panel, _) = fixture();
        let output = draw(&ctx, &mut panel, 0.0, vec![]);
        text_center(&output, "Last");
        let freeze = text_center(&output, "Freeze");
        draw(&ctx, &mut panel, 0.1, pointer(freeze, true));
        draw(&ctx, &mut panel, 0.2, pointer(freeze, false));
        let output = draw(&ctx, &mut panel, 0.3, vec![]);
        text_center(&output, "Held");
        assert!(panel.frozen);
        assert_eq!(panel.params.range.value(), 6.0);
        assert!(
            panel.params.bypass.value(),
            "display controls cannot change saved parameters"
        );
        panel.params.history.clear();
        let output = draw(&ctx, &mut panel, 0.4, vec![]);
        text_center(&output, "Last");
        assert!(!panel.frozen);
        assert!(panel.bins.iter().all(Option::is_none));
    }

    #[test]
    #[ignore = "local CPU geometry observation; no presentation FPS or DSP benchmark"]
    fn ui_cpu_geometry_observation() {
        for mode in ["empty-idle", "retained-stopped", "frozen-live", "live"] {
            let (ctx, mut panel, _) = fixture();
            if mode != "empty-idle" {
                // Synthetic bounded geometry workload, separate from real-audio captures.
                for (i, bin) in panel.bins.iter_mut().enumerate() {
                    let input = 0.001 + (i as f32 * 0.05).sin().abs() * 0.7;
                    *bin = Some(Bin {
                        input,
                        output: input * 0.7,
                        gain: 0.7,
                    });
                }
                panel.snapshot_sequence = Some(0);
                panel.frozen = mode == "frozen-live";
            }
            let mut times = Vec::new();
            let mut primitives = 0;
            for frame in 0..260 {
                if matches!(mode, "live" | "frozen-live") {
                    panel.params.meter.store(
                        ((frame + 1) << 32) | u64::from(1.0_f32.to_bits()),
                        Ordering::Relaxed,
                    );
                }
                let start = std::time::Instant::now();
                let output = draw(&ctx, &mut panel, frame as f64 / 60.0, vec![]);
                primitives = ctx.tessellate(output.shapes, 1.0).len();
                if frame >= 20 {
                    times.push(start.elapsed().as_secs_f64() * 1000.0);
                }
            }
            times.sort_by(f64::total_cmp);
            println!(
                "UI_CPU {mode}: median_ms={:.3} p95_ms={:.3} max_ms={:.3} primitives={primitives}; 640x440 1x 240 frames, CPU run_ui+tessellate only",
                times[120], times[228], times[239]
            );
        }
    }
}
