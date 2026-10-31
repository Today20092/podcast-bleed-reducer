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
        Ok(())
    }
    fn editor_closed(&mut self) {
        self.end_range_gesture();
        self.context = None;
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut nice_plug_egui::Frame) {
        self.show(ui);
    }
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
                (ui.available_height() - 40.0).max(224.0),
            ),
            egui::Sense::hover(),
        );
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4.0, PLOT);
        let left = rect.left() + 14.0;
        let right = rect.right() - 120.0;
        let width = right - left;
        let bottom = rect.bottom() - 82.0;
        let gain_top = rect.top() + 25.0;
        let gain_height = 40.0;
        let wave_top = gain_top + gain_height + 46.0;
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
            let mut previous: Option<Pos2> = None;
            for (i, bin) in self.bins.iter().enumerate() {
                let Some(bin) = bin else {
                    previous = None;
                    continue;
                };
                let peak = if input { bin.input } else { bin.output };
                let y = bottom - ((db(peak) + 90.0) / 90.0).clamp(0.0, 1.0) * wave_height;
                let point = Pos2::new(left + i as f32 * step, y);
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
                    p.line_segment([old, point], Stroke::new(1.0, color));
                }
                previous = Some(point);
            }
            p.add(egui::Shape::mesh(mesh));
        }
        let mut previous = None;
        let mut peak_reduction = (0.0_f32, Pos2::ZERO);
        let mut gain_mesh = egui::epaint::Mesh::default();
        for (i, bin) in self.bins.iter().enumerate() {
            let Some(bin) = bin else {
                previous = None;
                continue;
            };
            let value = reduction(bin.gain);
            let point = Pos2::new(left + i as f32 * step, gain_top + value / 6.0 * gain_height);
            if value > peak_reduction.0 {
                peak_reduction = (value, point);
            }
            if let Some(old) = previous {
                p.line_segment([old, point], Stroke::new(1.7, REDUCTION));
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
            previous = Some(point);
        }
        p.add(egui::Shape::mesh(gain_mesh));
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
            Pos2::new(rect.right() - 74.0, bottom + 39.0),
            Align2::CENTER_BOTTOM,
            "dBFS",
            MUTED,
        );
        text(
            Pos2::new(rect.right() - 23.0, bottom + 39.0),
            Align2::CENTER_BOTTOM,
            "dB",
            MUTED,
        );
        let pod = Rect::from_min_size(
            Pos2::new(left, rect.bottom() - 47.0),
            egui::vec2(width, 39.0),
        );
        p.line_segment(
            [pod.left_top(), pod.right_top()],
            Stroke::new(1.0, Color32::from_rgb(45, 52, 60)),
        );
        text(
            Pos2::new(pod.left(), pod.center().y),
            Align2::LEFT_CENTER,
            "Range",
            MUTED,
        );
        let mut range = self.params.range.value();
        let response = ui.put(
            Rect::from_min_size(
                Pos2::new(pod.left() + 56.0, pod.top() + 7.0),
                egui::vec2(250.0, 28.0),
            ),
            egui::Slider::new(&mut range, 0.0..=6.0)
                .fixed_decimals(2)
                .update_while_editing(false)
                .suffix(" dB"),
        );
        let held = ui.input(|input| input.pointer.any_down() && input.focused);
        if response.changed()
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
            self.end_range_gesture();
        }
        if width > 590.0 {
            text(
                Pos2::new(pod.right(), pod.center().y),
                Align2::RIGHT_CENTER,
                "Maximum attenuation",
                MUTED,
            );
        }
        response.on_hover_text(
            "Maximum reduction, 0–6 dB. Drag the slider or value; Shift-drag for precision. Click the number to type; Enter confirms, Escape cancels. Tab and arrow keys also adjust the slider.",
        );
        ui.advance_cursor_after_rect(rect);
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
            self.graph(ui, current, fresh, applied);
            ui.horizontal(|ui| {
                let mut bypass = self.params.bypass.value();
                let response = ui.add(egui::Button::new("Bypass").selected(bypass));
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
                    ui.add_enabled(consent & CONSENT_MASK != Consent::Unavailable as u64,
                        egui::Button::new(action).selected(armed))
                }).inner;
                if response.clicked() {
                    let next = if armed { Consent::Ready } else { Consent::Armed };
                    let _ = self.consent.compare_exchange(consent, (consent & !CONSENT_MASK) | next as u64, Ordering::AcqRel, Ordering::Acquire);
                }
                response.on_hover_text(format!("{}\nExperimental speech gating, up to the selected Range. Consent is temporary and is never restored from a project.\nFixed timing: 300 ms hold, 5 ms opening, 250 ms closing; evidence expires after 100 ms.", self.status()))
                    .on_disabled_hover_text("Gate unavailable. Activate the plugin at 44.1, 48 or 96 kHz; original audio is preserved.");
                ui.separator();
                if ui.add(egui::Button::new(egui::RichText::new("Freeze").color(if self.frozen { WAITING } else { MUTED })).selected(self.frozen)).on_hover_text("Freeze history only. Live meters and audio processing continue.").clicked() {
                    self.frozen = !self.frozen;
                    if !self.frozen { self.snapshot_sequence = None; }
                }
                ui.separator();
                if ui.add(egui::Button::new(egui::RichText::new("Original").color(if self.show_original { Color32::from_rgb(228, 231, 235) } else { INPUT })).selected(self.show_original)).on_hover_text("Show original peak history. Display only; does not change audio.").clicked() {
                    self.show_original = !self.show_original;
                }
                if ui.add(egui::Button::new(egui::RichText::new("Processed").color(OUTPUT)).selected(self.show_processed)).on_hover_text("Show processed peak history. Display only; does not change audio.").clicked() {
                    self.show_processed = !self.show_processed;
                }
            });
        });
        let interval = if fresh && !self.frozen {
            16
        } else if fresh {
            33
        } else {
            250
        };
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(interval));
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
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(640.0, 440.0))),
                time: Some(time),
                events,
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
    fn range_drag_is_one_host_gesture_and_close_ends_it() {
        let (ctx, mut panel, host) = fixture();
        let output = draw(&ctx, &mut panel, 0.0, vec![]);
        let start = text_center(&output, "Range") + egui::vec2(78.0, 0.0);
        draw(&ctx, &mut panel, 0.1, pointer(start, true));
        draw(
            &ctx,
            &mut panel,
            0.2,
            vec![egui::Event::PointerMoved(start + egui::vec2(30.0, 0.0))],
        );
        draw(
            &ctx,
            &mut panel,
            0.3,
            pointer(start + egui::vec2(30.0, 0.0), false),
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
