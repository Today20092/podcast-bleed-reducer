use super::*;
use nice_plug::context::process::SendEventError;
use nice_plug::midi::PluginNoteEvent;
use nice_plug::plugin::ParamValue;
use std::collections::BTreeMap;

#[test]
fn a_new_experimental_gate_starts_bypassed() {
    let gate = SmartGate::default();
    assert!(gate.params.bypass.value());
}

#[test]
fn experimental_arming_requires_a_prepared_active_gate() {
    let mut gate = SmartGate::default();
    gate.arm_experimental();
    assert!(
        !gate.experimental_armed(),
        "an unprepared gate cannot accept experimental arming"
    );
    assert!(gate.activate(
        &SmartGate::AUDIO_IO_LAYOUTS[1],
        &BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: None,
            max_buffer_size: 1536,
            process_mode: ProcessMode::Offline,
        },
        &mut ActivationHost
    ));
    assert!(!gate.experimental_armed(), "activation is not consent");
    gate.arm_experimental();
    assert!(gate.experimental_armed());
    gate.deactivate();
    assert!(!gate.experimental_armed());
    gate.arm_experimental();
    assert!(
        !gate.experimental_armed(),
        "deactivated gate must require successful preparation before rearming"
    );
}

#[test]
fn editor_arming_requires_a_click_and_keeps_bypass_enabled() {
    let mut gate = SmartGate::default();
    assert!(gate.activate(
        &SmartGate::AUDIO_IO_LAYOUTS[1],
        &BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: None,
            max_buffer_size: 1536,
            process_mode: ProcessMode::Offline,
        },
        &mut ActivationHost
    ));
    let context = egui::Context::default();
    let mut panel = editor::Panel::new(
        Arc::clone(&gate.params),
        Arc::clone(&gate.consent),
        Arc::clone(&gate.detection_state),
    );
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        !gate.experimental_armed(),
        "opening the editor is not consent"
    );
    let button = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.job.text == "Enable gate" => {
            Some(text.pos + text.galley.size() / 2.0)
        }
        _ => None,
    });
    let position = button.expect("the actual editor must expose explicit experimental arming");
    for pressed in [true, false] {
        draw_gate_panel(
            &context,
            &mut panel,
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
    assert!(
        gate.experimental_armed(),
        "the explicit editor click must arm"
    );
    assert!(
        gate.params.bypass.value(),
        "consent must not disable bypass"
    );
    draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(panel.status() == "Bypassed · original audio");
    let mut arm_focused = false;
    for _ in 0..20 {
        arm_focused = context
            .memory(|memory| memory.focused())
            .and_then(|id| context.read_response(id))
            .is_some_and(|response| response.rect.contains(position));
        if arm_focused {
            break;
        }
        for pressed in [true, false] {
            draw_gate_panel(
                &context,
                &mut panel,
                vec![egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
    }
    assert!(
        arm_focused,
        "explicit arming must remain keyboard reachable"
    );
    for expected in [false, true] {
        for pressed in [true, false] {
            draw_gate_panel(
                &context,
                &mut panel,
                vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        assert_eq!(
            gate.experimental_armed(),
            expected,
            "focused Enter toggles consent"
        );
    }
    gate.deactivate();
    draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        panel.status() == "Not prepared · original audio",
        "the editor must report unavailable preparation after deactivation"
    );
}

#[test]
fn editor_lifecycle_interruptions_cancel_an_in_flight_arming_click() {
    for interruption in ["reset", "reactivate"] {
        let mut gate = SmartGate::default();
        let config = BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: None,
            max_buffer_size: 1536,
            process_mode: ProcessMode::Offline,
        };
        assert!(gate.activate(
            &SmartGate::AUDIO_IO_LAYOUTS[1],
            &config,
            &mut ActivationHost
        ));
        let context = egui::Context::default();
        let mut panel = editor::Panel::new(
            Arc::clone(&gate.params),
            Arc::clone(&gate.consent),
            Arc::clone(&gate.detection_state),
        );
        let output = draw_gate_panel(&context, &mut panel, Vec::new());
        let position = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == "Enable gate" => {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                _ => None,
            })
            .expect("explicit arming control");
        let pointer = |pressed| {
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        draw_gate_panel(&context, &mut panel, pointer(true));
        if interruption == "reset" {
            gate.reset();
        } else {
            gate.deactivate();
            assert!(gate.activate(
                &SmartGate::AUDIO_IO_LAYOUTS[1],
                &config,
                &mut ActivationHost
            ));
        }
        draw_gate_panel(&context, &mut panel, pointer(false));
        assert!(
            !gate.experimental_armed(),
            "{interruption} must retire a gesture begun before the lifecycle change"
        );
        for pressed in [true, false] {
            draw_gate_panel(&context, &mut panel, pointer(pressed));
        }
        assert!(
            gate.experimental_armed(),
            "a fresh click after {interruption} may arm"
        );
    }
}

#[test]
fn editor_reports_original_fallback_when_an_armed_callback_faults() {
    let mut gate = SmartGate::default();
    Arc::get_mut(&mut gate.params).unwrap().bypass = BoolParam::new("Bypass", false).make_bypass();
    assert!(gate.activate(
        &SmartGate::AUDIO_IO_LAYOUTS[1],
        &BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: None,
            max_buffer_size: 1536,
            process_mode: ProcessMode::Offline,
        },
        &mut ActivationHost
    ));
    gate.arm_experimental();
    let mut audio = vec![vec![f32::from_bits(0x7fc0_1234)]];
    process_test_block(&mut gate, &mut audio);
    assert_eq!(audio[0][0].to_bits(), 0x7fc0_1234);
    assert!(
        gate.experimental_armed(),
        "consent is separate from processing health"
    );
    let context = egui::Context::default();
    let mut panel = editor::Panel::new(
        Arc::clone(&gate.params),
        Arc::clone(&gate.consent),
        Arc::clone(&gate.detection_state),
    );
    draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        panel.status() == "Processing unavailable · original audio",
        "the editor must report callback fallback, rather than only armed consent"
    );
    let mut valid_audio = vec![vec![0.0001; 1536]];
    process_test_block(&mut gate, &mut valid_audio);
    assert!(valid_audio[0].iter().all(|sample| *sample == 0.0001));
    draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        panel.status() == "Processing unavailable · original audio",
        "valid audio alone must not hide a latched processing fault"
    );
    gate.reset();
    assert!(!gate.experimental_armed());
    draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        panel.status() == "Not armed · original audio",
        "successful engine reset must publish recovered original-audio state"
    );
}

#[test]
fn editor_distinguishes_waiting_from_current_last_block_data_and_reset() {
    let mut gate = SmartGate::default();
    Arc::get_mut(&mut gate.params).unwrap().bypass = BoolParam::new("Bypass", false).make_bypass();
    assert!(gate.activate(
        &SmartGate::AUDIO_IO_LAYOUTS[1],
        &BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: None,
            max_buffer_size: 1536,
            process_mode: ProcessMode::Offline,
        },
        &mut ActivationHost
    ));
    gate.arm_experimental();
    let context = egui::Context::default();
    let mut panel = editor::Panel::new(
        Arc::clone(&gate.params),
        Arc::clone(&gate.consent),
        Arc::clone(&gate.detection_state),
    );
    let has_status = |panel: &editor::Panel, expected: &str| panel.status() == expected;
    let waiting = "Waiting for current detection data · original audio";
    let current = "Last block · current detection data";
    draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        has_status(&panel, waiting),
        "temporary consent is not proof that detection data has arrived"
    );
    for block in 0..2 {
        let mut audio = vec![vec![0.0001; 1536]];
        process_test_block(&mut gate, &mut audio);
        if block == 0 {
            // The first detector frame is not available until sample 1536.
            assert!(audio[0].iter().all(|sample| *sample == 0.0001));
        } else {
            // A quiet score on the Voice line closes. Hold does not delay that first close.
            assert!(audio[0][0] < 0.0001);
            assert!(audio[0].last().unwrap() < &audio[0][0]);
            assert!(
                audio[0]
                    .iter()
                    .all(|sample| sample.is_finite() && *sample > 0.0)
            );
        }
    }
    draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        has_status(&panel, current),
        "real detection data can be current once the quiet score has closed the gate"
    );
    gate.reset();
    assert!(!gate.experimental_armed());
    draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(has_status(&panel, "Not armed · original audio"));
    assert!(!has_status(&panel, current));
    gate.arm_experimental();
    draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        has_status(&panel, waiting),
        "rearming after reset cannot revive the preceding stream's detection data"
    );
}

fn draw_gate_panel(
    context: &egui::Context,
    panel: &mut editor::Panel,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 440.0),
            )),
            events,
            ..Default::default()
        },
        |ui| panel.show(ui),
    );
    output.textures_delta.clear();
    output
}

#[test]
fn actual_gate_editor_states_remain_visible_at_declared_size() {
    for (width, height) in [(640, 440), (1000, 620)] {
        for (name, expected) in [
            ("unprepared", "Not prepared · original audio"),
            ("bypassed", "Bypassed · original audio"),
            (
                "armed",
                "Waiting for current detection data · original audio",
            ),
            ("current", "Last block · current detection data"),
            ("faulted", "Processing unavailable · original audio"),
        ] {
            let mut gate = SmartGate::default();
            if name != "unprepared" {
                if matches!(name, "armed" | "current" | "faulted") {
                    Arc::get_mut(&mut gate.params).unwrap().bypass =
                        BoolParam::new("Bypass", false).make_bypass();
                }
                assert!(gate.activate(
                    &SmartGate::AUDIO_IO_LAYOUTS[1],
                    &BufferConfig {
                        sample_rate: 48_000.0,
                        min_buffer_size: None,
                        max_buffer_size: 1536,
                        process_mode: ProcessMode::Offline,
                    },
                    &mut ActivationHost
                ));
                if matches!(name, "armed" | "current" | "faulted") {
                    gate.arm_experimental();
                }
                if name == "faulted" {
                    let mut audio = vec![vec![f32::from_bits(0x7fc0_1234)]];
                    process_test_block(&mut gate, &mut audio);
                    assert_eq!(audio[0][0].to_bits(), 0x7fc0_1234);
                }
                if name == "current" {
                    for block in 0..120 {
                        let mut audio = vec![
                            (0..1536)
                                .map(|i| {
                                    let sample = block * 1536 + i;
                                    if block < 85 {
                                        (sample as f32 * 0.018).sin()
                                            * (sample as f32 * 0.00013).sin().abs()
                                            * 0.7
                                    } else {
                                        0.0001
                                    }
                                })
                                .collect(),
                        ];
                        process_test_block(&mut gate, &mut audio);
                    }
                }
            }
            let context = egui::Context::default();
            editor::style(&context);
            let mut panel = editor::Panel::new(
                Arc::clone(&gate.params),
                Arc::clone(&gate.consent),
                Arc::clone(&gate.detection_state),
            );
            let mut content = egui::Rect::NOTHING;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width as f32, height as f32),
                    )),
                    ..Default::default()
                },
                |ui| {
                    panel.show(ui);
                    content = ui.min_rect();
                },
            );
            let status = panel.status() == expected;
            assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if ["CleanSlate Smart Gate", "Experimental speech gate", "Reduction", "Fixed:", "Mono / stereo"]
                    .iter().any(|prefix| text.galley.job.text.starts_with(prefix)))),
                "the signal view must not regain the removed header or footer copy");
            let graph = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.fill == egui::Color32::from_rgb(18, 21, 27) => {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .expect("actual signal graph");
            let arm = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text)
                        if matches!(
                            text.galley.job.text.as_str(),
                            "Enable gate" | "Disable gate"
                        ) =>
                    {
                        Some(text.pos)
                    }
                    _ => None,
                })
                .expect("actual arm control");
            assert!(
                arm.y >= graph.bottom(),
                "controls must not overlap the signal graph"
            );
            if let Ok(directory) = std::env::var("CLEANSLATE_PLUGIN_CAPTURES") {
                std::fs::create_dir_all(&directory).unwrap();
                crate::editor_capture::write_capture(
                    &context,
                    &mut output,
                    &std::path::Path::new(&directory)
                        .join(format!("gate-{name}-{width}x{height}.ppm")),
                    width,
                    height,
                )
                .unwrap();
            } else {
                output.textures_delta.clear();
            }
            assert!(content.right() <= width as f32 && content.bottom() <= height as f32);
            assert!(
                status,
                "{name} status must remain available in the gate-control hint"
            );
        }
    }
}

#[test]
fn applied_reduction_display_expires_when_audio_callbacks_stop() {
    let params = Arc::new(GateParams {
        bypass: BoolParam::new("Bypass", false).make_bypass(),
        meter: AtomicU64::new((1_u64 << 32) | u64::from(0.501_187_2_f32.to_bits())),
        ..GateParams::default()
    });
    let consent = Arc::new(AtomicU64::new(Consent::Armed as u64));
    let mut panel = editor::Panel::new(
        params.clone(),
        consent,
        Arc::new(AtomicU8::new(DetectionState::Current as u8)),
    );
    let context = egui::Context::default();
    for (time, expected) in [(0.0, "6.0"), (0.3, "0.0")] {
        let mut output = context.run_ui(
            egui::RawInput {
                time: Some(time),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640.0, 440.0),
                )),
                ..Default::default()
            },
            |ui| panel.show(ui),
        );
        output.textures_delta.clear();
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.job.text == expected)));
    }
}

#[test]
fn restoring_any_saved_gate_state_requires_fresh_explicit_arming() {
    for schema in ["1", "2", "999", "\"invalid\""] {
        let mut saved = PluginState {
            version: SmartGate::VERSION.into(),
            params: BTreeMap::from([(BYPASS_ID.into(), ParamValue::Bool(false))]),
            fields: BTreeMap::from([(STATE_KEY.into(), schema.into())]),
        };
        SmartGate::filter_state(&mut saved);
        assert!(matches!(saved.params[BYPASS_ID], ParamValue::Bool(true)));
    }
}

#[test]
fn experimental_arming_is_explicit_temporary_and_cleared_by_reset() {
    let mut gate = SmartGate::default();
    assert!(gate.activate(
        &SmartGate::AUDIO_IO_LAYOUTS[1],
        &BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: None,
            max_buffer_size: 1536,
            process_mode: ProcessMode::Offline,
        },
        &mut ActivationHost
    ));
    assert!(!gate.experimental_armed());
    gate.arm_experimental();
    assert!(gate.experimental_armed());
    assert_eq!(gate.params.serialize_fields().len(), 1);
    gate.reset();
    assert!(!gate.experimental_armed());
}

#[test]
fn fresh_absence_can_attenuate_but_expiring_evidence_returns_to_original() {
    use crate::gain::GainPolicy;
    use cleanslate_gate_detector::Event;

    let mut gain = GainPolicy::new(48_000).unwrap();
    gain.reset(7);
    let mut last_available = 0;
    let mut reduced = 1.0;
    for position in 0..30_720 {
        if position > 0 && position % 1536 == 0 {
            last_available = position;
            gain.observe(Event {
                epoch: 7,
                end_16k: position / 3,
                available_at: position,
                probability: 0.0,
            });
        }
        reduced = gain.next_gain(position, true);
    }
    // -6 dB is the prototype's finite floor, not a speech-preservation claim.
    assert!((reduced - 0.501_187_2).abs() < 0.000_01);
    let expiry = last_available + 4800;
    for position in 30_720..expiry {
        gain.next_gain(position, true);
    }
    assert_eq!(gain.next_gain(expiry, true), 1.0);
    assert_eq!(gain.next_gain(expiry + 1, true), 1.0);
}

#[test]
fn release_above_200_ms_is_honored() {
    use cleanslate_gate_detector::Event;
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_range_db(60.0);
    policy.set_timing(0.1, 0.0, 5.0, 500.0);
    policy.reset(0);
    let mut value = 1.0;
    for position in 0..12_000 {
        if position > 0 && position % 1_536 == 0 {
            policy.observe(Event {
                epoch: 0,
                end_16k: position / 3,
                available_at: position,
                probability: 0.0,
            });
        }
        value = policy.next_gain(position, true);
    }
    assert!(
        value > 0.4 && value < 0.7,
        "gain after 218 ms of closing: {value}"
    );
}

#[test]
fn gate_timing_and_full_depth_follow_the_selected_controls() {
    use cleanslate_gate_detector::Event;
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_range_db(60.0);
    policy.set_timing(0.1, 0.0, 10.0, 20.0);
    policy.reset(0);
    let mut value = 1.0;
    for position in 0..6_144 {
        if position > 0 && position % 1_536 == 0 {
            policy.observe(Event {
                epoch: 0,
                end_16k: position / 3,
                available_at: position,
                probability: 0.0,
            });
        }
        value = policy.next_gain(position, true);
    }
    assert_eq!(value, 0.0);
    policy.observe(Event {
        epoch: 0,
        end_16k: 2_048,
        available_at: 6_144,
        probability: 1.0,
    });
    assert!(policy.next_gain(6_144, true) < 1.0);
    for position in 6_145..6_624 {
        value = policy.next_gain(position, true);
    }
    assert_eq!(value, 1.0);
}

/// Silence evidence every 32 ms at 48 kHz; `probability(position)` picks each score.
fn drive_policy(
    policy: &mut gain::GainPolicy,
    positions: std::ops::Range<u64>,
    probability: impl Fn(u64) -> f32,
    mut each: impl FnMut(&mut gain::GainPolicy, u64, f32),
) {
    use cleanslate_gate_detector::Event;
    for position in positions {
        if position > 0 && position % 1_536 == 0 {
            policy.observe(Event {
                epoch: 0,
                end_16k: position / 3,
                available_at: position,
                probability: probability(position),
            });
        }
        let value = policy.next_gain(position, true);
        each(policy, position, value);
    }
}

#[test]
fn rapid_range_and_timing_automation_never_steps_the_gain() {
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_range_db(60.0);
    policy.set_timing(0.1, 0.0, 1.0, 1.0);
    policy.reset(0);
    // The fastest 1 ms ramps at 48 kHz move at most 1/48 per sample.
    let bound = 1.0 / 48.0 + 1.0e-6;
    let mut last = 1.0_f32;
    drive_policy(
        &mut policy,
        0..48_000,
        |_| 0.0,
        |policy, position, value| {
            assert!(value.is_finite() && (0.0..=1.0).contains(&value));
            assert!(
                (value - last).abs() <= bound,
                "gain stepped {last} -> {value} at {position}"
            );
            last = value;
            if position % 64 == 63 {
                let block = position / 64;
                policy.set_range_db([60.0, 0.0, 6.0, 30.0][(block % 4) as usize]);
                let ms = [1.0, 1_000.0, 5.0][(block % 3) as usize];
                policy.set_timing(0.1, 0.0, ms, ms);
            }
        },
    );
}

#[test]
fn chattering_scores_stay_open_through_the_hold() {
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_range_db(60.0);
    policy.set_timing(0.1, 300.0, 5.0, 250.0);
    policy.reset(0);
    // Speech and silence alternate every detector window, as in fast cross-talk.
    drive_policy(
        &mut policy,
        0..96_000,
        |position| {
            if (position / 1_536) % 2 == 1 {
                1.0
            } else {
                0.0
            }
        },
        |_, position, value| {
            assert_eq!(value, 1.0, "chatter attenuated at {position}");
        },
    );
}

#[test]
fn range_limits_actual_gain_and_round_trips_without_arming() {
    use cleanslate_gate_detector::Event;
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_range_db(3.0);
    let mut last = 1.0;
    for position in 0..30_720 {
        if position > 0 && position % 1536 == 0 {
            policy.observe(Event {
                epoch: 0,
                end_16k: position / 3,
                available_at: position,
                probability: 0.0,
            });
        }
        last = policy.next_gain(position, true);
    }
    assert!((last - 10.0_f32.powf(-3.0 / 20.0)).abs() < 0.00001);
    policy.set_range_db(0.0);
    // Default 5 ms attack: back to unity within 240 samples, never in one step.
    let first = policy.next_gain(30_720, true);
    assert!(first > last && first < 1.0);
    let mut value = first;
    for position in 30_721..30_960 {
        value = policy.next_gain(position, true);
    }
    assert_eq!(value, 1.0);
    for value in [3.0, f32::NAN, -1.0, 7.0] {
        let mut state = PluginState {
            version: SmartGate::VERSION.into(),
            params: BTreeMap::from([("smart_gate_range".into(), ParamValue::F32(value))]),
            fields: BTreeMap::new(),
        };
        SmartGate::filter_state(&mut state);
        assert!(matches!(state.params[BYPASS_ID], ParamValue::Bool(true)));
        assert_eq!(state.params.contains_key("smart_gate_range"), value == 3.0);
    }
}

#[test]
fn detection_freshness_matches_exact_source_expiry_and_invalid_reset_boundaries() {
    use crate::gain::GainPolicy;
    use cleanslate_gate_detector::Event;

    for (rate, available_at, expiry) in [
        (44_100, 1412, 4410),
        (48_000, 1536, 4800),
        (96_000, 3072, 9600),
    ] {
        let mut gain = GainPolicy::new(rate).unwrap();
        gain.reset(7);
        assert_eq!(gain.evidence_age(available_at), None);
        let event = Event {
            epoch: 7,
            end_16k: 512,
            available_at,
            probability: 0.0,
        };
        gain.observe(event);
        assert_eq!(
            gain.evidence_age(available_at - 1),
            None,
            "future evidence cannot describe an earlier sample"
        );
        assert_eq!(gain.evidence_age(available_at), Some(0));
        assert_eq!(
            gain.evidence_age(available_at + expiry - 1),
            Some(expiry - 1)
        );
        assert_eq!(gain.evidence_age(available_at + expiry), None);
        assert_eq!(gain.next_gain(available_at + expiry, true), 1.0);
        gain.reset(8);
        assert_eq!(gain.evidence_age(available_at), None);
        gain.observe(event);
        assert_eq!(
            gain.evidence_age(available_at),
            None,
            "preceding epoch is not current data"
        );
        gain.reset(7);
        gain.observe(Event {
            probability: f32::NAN,
            ..event
        });
        assert_eq!(gain.evidence_age(available_at), None);
    }
}

#[test]
fn quiet_confidence_opens_a_previously_attenuated_gate_within_five_ms() {
    use crate::gain::GainPolicy;
    use cleanslate_gate_detector::Event;

    let mut gain = GainPolicy::new(48_000).unwrap();
    gain.reset(7);
    let mut value = 1.0;
    for position in 0..30_960 {
        if position > 0 && position % 1536 == 0 {
            gain.observe(Event {
                epoch: 7,
                end_16k: position / 3,
                available_at: position,
                probability: if position < 30_720 { 0.0 } else { 0.14 },
            });
        }
        value = gain.next_gain(position, true);
        if position == 30_719 {
            assert!((value - 0.501_187_2).abs() < 0.000_01);
        }
    }
    assert_eq!(value, 1.0);
}

#[test]
fn offline_worker_reset_discards_old_evidence_and_delivers_the_new_epoch() {
    use crate::worker::WorkerBridge;

    for rate in [44_100, 48_000, 96_000] {
        let frames = (512_u64 * u64::from(rate)).div_ceil(16_000);
        let silence = vec![0.0; frames as usize];
        let mut worker = WorkerBridge::prepare(rate, 1, ProcessMode::Offline).unwrap();
        worker.reset(7);
        assert!(worker.submit(&silence, None));
        assert!(worker.wait_until_processed(frames));
        // Leave epoch 7's real detector event queued when starting a new stream.
        for epoch in [8, 9] {
            worker.reset(epoch);
            assert!(worker.pop_event().is_none(), "old evidence survived reset");
            assert!(worker.submit(&silence, None));
            assert!(worker.wait_until_processed(frames));
            let fresh = worker
                .pop_event()
                .expect("fresh evidence after bounded offline wait");
            assert_eq!(fresh.epoch, epoch, "wrong stream at {rate} Hz");
            assert_eq!(fresh.end_16k, 512);
            assert_eq!(fresh.available_at, frames);
            assert!(fresh.probability.is_finite());
            assert!(worker.pop_event().is_none());
            // Queue another event so each reset rejects an undrained result.
            assert!(worker.submit(&silence, None));
            assert!(worker.wait_until_processed(frames * 2));
        }
    }
}

#[test]
fn mono_worker_matches_direct_detector_across_host_block_sizes() {
    use crate::worker::WorkerBridge;
    use cleanslate_gate_detector::Detector;

    let source: Vec<f32> = (0..4608).map(|i| (i as f32 * 0.07).sin() * 0.1).collect();
    let mut direct = Detector::new(48_000).unwrap();
    direct.reset();
    let mut expected = Vec::new();
    direct
        .push(&source, |mut event| {
            event.epoch = 51;
            expected.push(event);
        })
        .unwrap();
    for block in [127, 512, 1536] {
        let mut worker = WorkerBridge::prepare(48_000, 1, ProcessMode::Offline).unwrap();
        worker.reset(51);
        let mut processed = 0;
        for samples in source.chunks(block) {
            assert!(worker.submit(samples, None));
            processed += samples.len() as u64;
            assert!(worker.wait_until_processed(processed));
        }
        let actual: Vec<_> = std::iter::from_fn(|| worker.pop_event()).collect();
        assert_eq!(actual, expected, "host block size {block}");
    }
}

#[test]
fn worker_faults_hide_queued_evidence_until_reset_even_when_epoch_is_reused() {
    use crate::worker::WorkerBridge;

    let mut worker = WorkerBridge::prepare(48_000, 1, ProcessMode::Offline).unwrap();
    for invalid in [vec![f32::NAN], vec![0.0; 8193]] {
        worker.reset(7);
        assert!(worker.submit(&[0.0; 1536], None));
        assert!(worker.wait_until_processed(1536));
        assert!(!worker.submit(&invalid, None));
        assert!(worker.failed());
        assert!(worker.pop_event().is_none());
        assert!(!worker.submit(&[0.0; 1536], None));
        worker.reset(7);
        assert!(!worker.failed());
        assert!(worker.submit(&[0.0; 1536], None));
        assert!(worker.wait_until_processed(1536));
        let fresh = worker
            .pop_event()
            .expect("reset should recover worker inference");
        assert_eq!(fresh.epoch, 7);
        assert_eq!(fresh.end_16k, 512);
    }
}

#[test]
fn stereo_worker_uses_both_channels_without_phase_cancellation() {
    use crate::worker::WorkerBridge;
    use cleanslate_gate_detector::Detector;

    let right: Vec<f32> = (0..4608).map(|i| (i as f32 * 0.07).sin() * 0.1).collect();
    for left in [
        vec![0.0; right.len()],
        right.iter().map(|sample| -sample).collect(),
    ] {
        let mut left_detector = Detector::new(48_000).unwrap();
        let mut right_detector = Detector::new(48_000).unwrap();
        let mut left_events = Vec::new();
        let mut right_events = Vec::new();
        left_detector
            .push(&left, |event| left_events.push(event))
            .unwrap();
        right_detector
            .push(&right, |event| right_events.push(event))
            .unwrap();
        let mut worker = WorkerBridge::prepare(48_000, 2, ProcessMode::Offline).unwrap();
        worker.reset(4);
        for (i, (l, r)) in left.chunks(1536).zip(right.chunks(1536)).enumerate() {
            assert!(worker.submit(l, Some(r)));
            assert!(worker.wait_until_processed((i as u64 + 1) * 1536));
        }
        for (l, r) in left_events.iter().zip(right_events) {
            let event = worker.pop_event().expect("stereo evidence");
            assert_eq!(event.epoch, 4);
            assert_eq!(event.end_16k, l.end_16k);
            assert_eq!(event.available_at, l.available_at);
            assert_eq!(event.probability, l.probability.max(r.probability));
        }
        assert!(worker.pop_event().is_none());
    }
}

#[test]
fn worker_result_overflow_requires_reset_and_realtime_wait_never_arms_a_fault() {
    use crate::worker::WorkerBridge;

    let mut worker = WorkerBridge::prepare(48_000, 1, ProcessMode::Offline).unwrap();
    worker.reset(4);
    for frame in 1..=32 {
        assert!(worker.submit(&[0.0; 1536], None));
        assert!(worker.wait_until_processed(frame * 1536));
    }
    assert!(worker.submit(&[0.0; 1536], None));
    assert!(!worker.wait_until_processed(33 * 1536));
    assert!(worker.failed());
    assert!(worker.pop_event().is_none());
    worker.reset(5);
    assert!(worker.submit(&[0.0; 1536], None));
    assert!(worker.wait_until_processed(1536));
    assert_eq!(worker.pop_event().unwrap().epoch, 5);
    drop(worker);

    let worker = WorkerBridge::prepare(48_000, 1, ProcessMode::Realtime).unwrap();
    assert!(!worker.wait_until_processed(1536));
    assert!(
        !worker.failed(),
        "realtime must return without entering the offline wait"
    );
}

#[test]
fn gate_has_distinct_stable_format_and_state_identity() {
    assert_eq!(SmartGate::CLAP_ID, "org.cleanslate.smart-gate");
    assert_eq!(SmartGate::VST3_CLASS_ID, *b"CleanSlateGate01");
    assert_ne!(SmartGate::CLAP_ID, "org.cleanslate.fl-probe");
    assert_ne!(SmartGate::VST3_CLASS_ID, *b"CleanSlateProbe1");
    let gate = SmartGate::default();
    assert_eq!(gate.params.serialize_fields()[STATE_KEY], "2");
    assert_eq!(gate.params.param_map().len(), 2);
    assert_eq!(gate.params.param_map()[0].0, BYPASS_ID);
    assert_eq!(gate.params.param_map()[1].0, "smart_gate_range");
}

#[test]
fn own_foreign_or_future_state_restores_to_safe_bypass() {
    let state = PluginState {
        version: SmartGate::VERSION.into(),
        params: BTreeMap::from([(BYPASS_ID.into(), ParamValue::Bool(false))]),
        fields: GateParams::default().serialize_fields(),
    };
    let wire = serde_json::to_vec(&state).unwrap();
    let mut restored: PluginState = serde_json::from_slice(&wire).unwrap();
    SmartGate::filter_state(&mut restored);
    assert!(matches!(restored.params[BYPASS_ID], ParamValue::Bool(true)));
    assert_eq!(restored.fields, GateParams::default().serialize_fields());
    for fields in [
        BTreeMap::new(),
        BTreeMap::from([(STATE_KEY.into(), "2".into())]),
        BTreeMap::from([(STATE_KEY.into(), "\"invalid\"".into())]),
    ] {
        let mut foreign = PluginState {
            version: "0.0.6".into(),
            params: BTreeMap::from([("probe_group".into(), ParamValue::I32(1))]),
            fields,
        };
        SmartGate::filter_state(&mut foreign);
        assert_eq!(foreign.params.len(), 1);
        assert!(matches!(foreign.params[BYPASS_ID], ParamValue::Bool(true)));
        assert_eq!(foreign.fields, GateParams::default().serialize_fields());
    }
}

#[test]
fn mono_stereo_and_bypass_preserve_every_input_bit_without_host_work() {
    for channels in [1, 2] {
        for frames in [0, 1, 17, 1024] {
            for bypass in [false, true] {
                let pattern = [0.0, -0.0, 0.25, -1.0, f32::from_bits(0x7fc0_1234)];
                let mut audio: Vec<Vec<f32>> = (0..channels)
                    .map(|channel| {
                        (0..frames)
                            .map(|i| pattern[(i + channel) % pattern.len()])
                            .collect()
                    })
                    .collect();
                let expected: Vec<Vec<u32>> = audio
                    .iter()
                    .map(|c| c.iter().map(|x| x.to_bits()).collect())
                    .collect();
                let mut buffer = Buffer::default();
                // The channel storage remains live, equally sized and exclusively borrowed until buffer drops.
                unsafe {
                    buffer.set_slices(frames, |slices| {
                        slices.extend(audio.iter_mut().map(Vec::as_mut_slice))
                    });
                }
                let mut gate = SmartGate::default();
                Arc::get_mut(&mut gate.params).unwrap().bypass =
                    BoolParam::new("Bypass", bypass).make_bypass();
                let mut aux = AuxiliaryBuffers {
                    inputs: &mut [],
                    outputs: &mut [],
                };
                assert!(matches!(
                    gate.process(&mut buffer, &mut aux, &mut UnusedHost),
                    ProcessStatus::Normal
                ));
                let actual: Vec<Vec<u32>> = buffer
                    .as_slice()
                    .iter()
                    .map(|c| c.iter().map(|x| x.to_bits()).collect())
                    .collect();
                assert_eq!(actual, expected);
            }
        }
    }
}

#[test]
fn explicitly_armed_offline_callback_applies_one_finite_gain_and_reset_restores_original() {
    for channels in [1, 2] {
        let mut gate = SmartGate::default();
        Arc::get_mut(&mut gate.params).unwrap().bypass =
            BoolParam::new("Bypass", false).make_bypass();
        let layout = &SmartGate::AUDIO_IO_LAYOUTS[if channels == 1 { 1 } else { 0 }];
        assert!(gate.activate(
            layout,
            &BufferConfig {
                sample_rate: 48_000.0,
                min_buffer_size: None,
                max_buffer_size: 1536,
                process_mode: ProcessMode::Offline,
            },
            &mut ActivationHost
        ));
        gate.reset();
        let original: Vec<Vec<f32>> = (0..channels)
            .map(|channel| vec![if channel == 0 { 0.0001 } else { -0.0001 }; 1536])
            .collect();
        let mut audio = original.clone();
        process_test_block(&mut gate, &mut audio);
        assert_eq!(audio, original, "unarmed audio must stay original");
        gate.arm_experimental();
        for _ in 0..32 {
            audio.clone_from(&original);
            process_test_block(&mut gate, &mut audio);
        }
        let gain = audio[0][1535] / original[0][1535];
        let packet = gate.params.meter.load(Ordering::Relaxed);
        assert_ne!(
            packet >> 32,
            0,
            "callback must publish a fresh meter packet"
        );
        assert!((f32::from_bits(packet as u32) - gain).abs() < 0.00001);
        assert!(
            (0.50..0.51).contains(&gain),
            "armed absence did not reach finite reduction: {gain}"
        );
        for channel in 0..channels {
            assert_eq!(audio[channel][1535] / original[channel][1535], gain);
        }
        Arc::get_mut(&mut gate.params).unwrap().bypass =
            BoolParam::new("Bypass", true).make_bypass();
        audio.clone_from(&original);
        process_test_block(&mut gate, &mut audio);
        assert_eq!(audio, original, "bypass overrides explicit arming");
        assert_eq!(
            f32::from_bits(gate.params.meter.load(Ordering::Relaxed) as u32),
            1.0
        );
        Arc::get_mut(&mut gate.params).unwrap().bypass =
            BoolParam::new("Bypass", false).make_bypass();
        audio.clone_from(&original);
        audio[0][500] = f32::from_bits(0x7fc0_1234);
        process_test_block(&mut gate, &mut audio);
        for channel in 0..channels {
            for frame in 0..1536 {
                let expected = if channel == 0 && frame == 500 {
                    0x7fc0_1234
                } else {
                    original[channel][frame].to_bits()
                };
                assert_eq!(
                    audio[channel][frame].to_bits(),
                    expected,
                    "invalid input must stay original"
                );
            }
        }
        audio.clone_from(&original);
        process_test_block(&mut gate, &mut audio);
        assert_eq!(
            audio, original,
            "faults preserve subsequent input until reset"
        );
        gate.reset();
        audio.clone_from(&original);
        process_test_block(&mut gate, &mut audio);
        assert_eq!(
            audio, original,
            "reset must disarm and preserve original audio"
        );
        gate.deactivate();
    }
}

#[test]
fn offline_callback_gain_is_independent_of_host_block_size() {
    let source = vec![0.0001_f32; 32_768];
    let mut rendered = Vec::new();
    for block in [127, 1536, 32_768] {
        let mut gate = SmartGate::default();
        Arc::get_mut(&mut gate.params).unwrap().bypass =
            BoolParam::new("Bypass", false).make_bypass();
        assert!(gate.activate(
            &SmartGate::AUDIO_IO_LAYOUTS[1],
            &BufferConfig {
                sample_rate: 48_000.0,
                min_buffer_size: None,
                max_buffer_size: 32_768,
                process_mode: ProcessMode::Offline,
            },
            &mut ActivationHost
        ));
        gate.reset();
        gate.arm_experimental();
        let mut result = Vec::new();
        for samples in source.chunks(block) {
            let mut audio = vec![samples.to_vec()];
            process_test_block(&mut gate, &mut audio);
            result.extend_from_slice(&audio[0]);
        }
        assert!(
            result.last().unwrap() < source.last().unwrap(),
            "all-original output is not gating"
        );
        rendered.push(result);
    }
    assert_eq!(rendered[0], rendered[1]);
    assert_eq!(rendered[0], rendered[2]);
}

#[test]
fn prepared_realtime_callbacks_preserve_initial_bypass_fault_and_reset_audio() {
    for rate in [44_100, 48_000, 96_000] {
        for channels in [1, 2] {
            let mut gate = SmartGate::default();
            Arc::get_mut(&mut gate.params).unwrap().bypass =
                BoolParam::new("Bypass", false).make_bypass();
            assert!(gate.activate(
                &SmartGate::AUDIO_IO_LAYOUTS[if channels == 1 { 1 } else { 0 }],
                &BufferConfig {
                    sample_rate: rate as f32,
                    min_buffer_size: None,
                    max_buffer_size: 256,
                    process_mode: ProcessMode::Realtime,
                },
                &mut ActivationHost
            ));
            let original: Vec<Vec<f32>> = (0..channels)
                .map(|channel| vec![if channel == 0 { 0.0001 } else { -0.0001 }; 256])
                .collect();
            let mut audio = original.clone();
            gate.arm_experimental();
            process_test_block(&mut gate, &mut audio);
            // 256 source samples cannot yet complete a detector frame at these rates.
            assert_eq!(
                audio, original,
                "initial realtime evidence must preserve input"
            );
            Arc::get_mut(&mut gate.params).unwrap().bypass =
                BoolParam::new("Bypass", true).make_bypass();
            process_test_block(&mut gate, &mut audio);
            assert_eq!(audio, original, "bypass must preserve input");
            Arc::get_mut(&mut gate.params).unwrap().bypass =
                BoolParam::new("Bypass", false).make_bypass();
            audio[0][127] = f32::from_bits(0x7fc0_1234);
            process_test_block(&mut gate, &mut audio);
            for channel in 0..channels {
                for frame in 0..256 {
                    let expected = if channel == 0 && frame == 127 {
                        0x7fc0_1234
                    } else {
                        original[channel][frame].to_bits()
                    };
                    assert_eq!(audio[channel][frame].to_bits(), expected);
                }
            }
            audio.clone_from(&original);
            process_test_block(&mut gate, &mut audio);
            assert_eq!(
                audio, original,
                "fault fallback must preserve subsequent input"
            );
            gate.reset();
            process_test_block(&mut gate, &mut audio);
            assert_eq!(audio, original, "reset must disarm and preserve input");
            gate.arm_experimental();
            process_test_block(&mut gate, &mut audio);
            assert_eq!(
                audio, original,
                "new realtime epoch starts at original audio"
            );
            gate.deactivate();
        }
    }
}

#[test]
fn armed_offline_stereo_markers_stay_at_their_source_sample_at_supported_rates() {
    const REFERENCE: f32 = 1.0 / 8192.0;
    for rate in [44_100, 48_000, 96_000] {
        let mut gate = SmartGate::default();
        Arc::get_mut(&mut gate.params).unwrap().bypass =
            BoolParam::new("Bypass", false).make_bypass();
        assert!(gate.activate(
            &SmartGate::AUDIO_IO_LAYOUTS[0],
            &BufferConfig {
                sample_rate: rate as f32,
                min_buffer_size: None,
                max_buffer_size: 256,
                process_mode: ProcessMode::Offline,
            },
            &mut ActivationHost
        ));
        gate.arm_experimental();
        let source: Vec<f32> = (0..rate * 3 / 4)
            .map(|frame| {
                if frame % 257 == 0 {
                    REFERENCE / 2.0
                } else if frame % 251 == 0 {
                    -REFERENCE / 4.0
                } else {
                    0.0
                }
            })
            .collect();
        let mut last_gain = 1.0;
        for markers in source.chunks(256) {
            let mut audio = vec![vec![REFERENCE; markers.len()], markers.to_vec()];
            process_test_block(&mut gate, &mut audio);
            for (frame, original) in markers.iter().enumerate() {
                // A power-of-two reference recovers the exact shared gain without rounding.
                let gain = audio[0][frame] / REFERENCE;
                assert!((0.50..=1.0).contains(&gain));
                assert_eq!(audio[1][frame].to_bits(), (original * gain).to_bits());
                last_gain = gain;
            }
        }
        assert!(last_gain < 0.6, "alignment must exercise attenuated audio");
        gate.deactivate();
    }
}

fn process_test_block(gate: &mut SmartGate, audio: &mut [Vec<f32>]) {
    let allocation_checks_enabled = cfg!(debug_assertions);
    assert!(
        allocation_checks_enabled,
        "callback allocation coverage requires debug assertions"
    );
    let frames = audio[0].len();
    let mut buffer = Buffer::default();
    // SAFETY: all channels have equal lengths and remain exclusively borrowed until buffer drops.
    unsafe {
        buffer.set_slices(frames, |slices| {
            slices.extend(audio.iter_mut().map(Vec::as_mut_slice))
        });
    }
    // The existing nice-plug allocator guards only this callback thread.
    // Buffer setup, assertions, model preparation and teardown stay outside.
    let status = nice_assert_no_alloc::assert_no_alloc(|| {
        gate.process(
            &mut buffer,
            &mut AuxiliaryBuffers {
                inputs: &mut [],
                outputs: &mut [],
            },
            &mut UnusedHost,
        )
    });
    assert!(matches!(status, ProcessStatus::Normal));
}

struct ActivationHost;
impl ActivateContext<SmartGate> for ActivationHost {
    fn plugin_api(&self) -> PluginApi {
        panic!("Gate activation must be host independent")
    }
    fn execute(&self, _: ()) {
        panic!("Gate owns its inference worker")
    }
    fn set_latency_samples(&self, samples: u32) {
        assert_eq!(samples, 0);
    }
    fn set_current_voice_capacity(&self, _: u32) {
        panic!("Gate has no voices")
    }
}

struct UnusedHost;
impl ProcessContext<SmartGate> for UnusedHost {
    fn plugin_api(&self) -> PluginApi {
        panic!("pass-through must not query the host")
    }
    fn execute_background(&self, _: ()) {
        panic!("pass-through must not schedule work")
    }
    fn execute_gui(&self, _: ()) {
        panic!("pass-through must not schedule work")
    }
    fn transport(&self) -> &Transport {
        panic!("pass-through must not depend on transport")
    }
    fn next_event(&mut self) -> Option<PluginNoteEvent<SmartGate>> {
        panic!("pass-through must not consume events")
    }
    fn try_send_event(
        &mut self,
        _: PluginNoteEvent<SmartGate>,
    ) -> Result<(), (PluginNoteEvent<SmartGate>, SendEventError)> {
        panic!("pass-through must not emit events")
    }
    fn set_latency_samples(&self, _: u32) {
        panic!("pass-through has no runtime latency change")
    }
    fn request_restart(&self) {
        panic!("pass-through must not restart the host")
    }
    fn set_current_voice_capacity(&self, _: u32) {
        panic!("pass-through has no voices")
    }
}

fn speech_event(position: u64, probability: f32) -> cleanslate_gate_detector::Event {
    cleanslate_gate_detector::Event {
        epoch: 0,
        end_16k: position / 3,
        available_at: position,
        probability,
    }
}

fn drive(
    bias: f32,
    samples: u64,
    probability_at: impl Fn(u64) -> f32,
    peak_at: impl Fn(u64) -> f32,
) -> f32 {
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_level_bias(bias);
    let mut value = 1.0;
    for position in 0..samples {
        policy.note_peak(peak_at(position));
        if position > 0 && position % 1536 == 0 {
            policy.observe(speech_event(position, probability_at(position)));
        }
        value = policy.next_gain(position, true);
    }
    value
}

#[test]
fn level_bias_zero_matches_the_speech_only_gate() {
    let mut speech = gain::GainPolicy::new(48_000).unwrap();
    let mut shaped = gain::GainPolicy::new(48_000).unwrap();
    shaped.set_level_bias(0.0);
    for position in 0..20_000_u64 {
        shaped.note_peak(if position % 800 < 200 { 0.9 } else { 0.001 });
        if position > 0 && position % 1536 == 0 {
            let event = speech_event(position, if position < 8_000 { 0.0 } else { 0.2 });
            speech.observe(event);
            shaped.observe(event);
        }
        assert_eq!(
            speech.next_gain(position, true),
            shaped.next_gain(position, true)
        );
    }
}

#[test]
fn loud_steady_nonspeech_closes_as_level_bias_rises() {
    let open = drive(0.0, 30_000, |_| 0.5, |_| 0.4);
    let closed = drive(1.0, 30_000, |_| 0.5, |_| 0.4);
    assert_eq!(open, 1.0);
    assert!(
        closed < 0.55,
        "a loud tone with no quieter pause should stay closed when bias is high, gain {closed}"
    );
}

#[test]
fn twelve_db_above_a_pause_is_full_scale() {
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    let quiet = 0.02_f32;
    let full = quiet * 10.0_f32.powf(12.0 / 20.0);
    for position in 0..48_000 {
        policy.note_peak(if position < 24_000 { quiet } else { full });
    }
    let score = policy.level_score();
    assert!(
        (score - 1.0).abs() < 0.01,
        "+12 dB over the pause should score 1, got {score}"
    );
}

#[test]
fn sustained_phrase_above_a_pause_stays_open() {
    let quiet = 0.02_f32;
    let phrase = quiet * 10.0_f32.powf(8.0 / 20.0);
    let pause = 48_000_u64;
    let gain = drive(
        1.0,
        pause + 48_000 * 4,
        |_| 0.0,
        |position| {
            if position < pause { quiet } else { phrase }
        },
    );
    assert_eq!(
        gain, 1.0,
        "a phrase 8 dB above the pause should stay open, gain {gain}"
    );
}

#[test]
fn quiet_start_does_not_spend_the_hold() {
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_range_db(60.0);
    policy.set_timing(0.57, 300.0, 5.0, 250.0);
    policy.reset(0);
    let mut value = 1.0;
    for position in 0..8_000 {
        if position > 0 && position % 1_536 == 0 {
            policy.observe(speech_event(position, 0.20));
        }
        value = policy.next_gain(position, true);
    }
    assert!(
        value < 0.95,
        "hold follows speech, so a quiet start must already be closing, gain {value}"
    );
}

#[test]
fn activity_under_the_voice_line_closes() {
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_range_db(21.0);
    policy.set_timing(0.57, 0.0, 5.0, 20.0);
    policy.reset(0);
    let mut value = 1.0;
    for position in 0..8_000 {
        if position > 0 && position % 1_536 == 0 {
            policy.observe(speech_event(position, 0.30));
        }
        value = policy.next_gain(position, true);
    }
    let floor = 10.0_f32.powf(-21.0 / 20.0);
    assert!(
        (value - floor).abs() < 0.05,
        "a speech score under the Voice line must reach Depth, gain {value}"
    );
}

#[test]
fn a_few_db_above_a_pause_opens_at_voice_0_39() {
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_level_bias(1.0);
    policy.set_timing(0.39, 300.0, 5.0, 250.0);
    let quiet = 0.02_f32;
    let phrase = quiet * 10.0_f32.powf(6.0 / 20.0);
    let mut value = 0.0;
    for position in 0..48_000 * 5 {
        policy.note_peak(if position < 48_000 { quiet } else { phrase });
        if position > 0 && position % 1536 == 0 {
            policy.observe(speech_event(position, 0.0));
        }
        value = policy.next_gain(position, true);
    }
    assert_eq!(
        value, 1.0,
        "6 dB above the pause should stay open at Voice 0.39, gain {value}"
    );
}

#[test]
fn a_near_floor_hum_is_absorbed_and_closes() {
    let quiet = 0.02_f32;
    let hum = quiet * 10.0_f32.powf(1.5 / 20.0);
    let pause = 48_000_u64;
    let gain = drive(
        1.0,
        pause + 48_000 * 8,
        |_| 0.0,
        |position| {
            if position < pause { quiet } else { hum }
        },
    );
    assert!(
        gain < 0.55,
        "a hum 1.5 dB above the pause should be absorbed into the floor, gain {gain}"
    );
}

#[test]
fn a_room_pause_closes_after_digital_silence_latched_the_floor() {
    let mut policy = gain::GainPolicy::new(48_000).unwrap();
    policy.set_level_bias(1.0);
    policy.set_timing(0.10, 0.0, 5.0, 1.0);
    let speech = 10.0_f32.powf(-20.0 / 20.0);
    let room = 10.0_f32.powf(-50.0 / 20.0);
    let mut value = 1.0;
    for position in 0..48_000 * 4 {
        let peak = if position < 9_600 {
            0.0
        } else if position < 48_000 * 2 {
            speech
        } else {
            room
        };
        policy.note_peak(peak);
        if position > 0 && position % 1536 == 0 {
            policy.observe(speech_event(position, 0.0));
        }
        value = policy.next_gain(position, true);
    }
    let score = policy.level_score();
    assert!(
        score == 0.0,
        "a room-tone pause should leave the ceiling, score {score}"
    );
    assert!(
        value < 0.55,
        "a room-tone pause should close at full bias, gain {value}"
    );
}

#[test]
fn quiet_speech_like_score_stays_closed_as_level_bias_rises() {
    let probability_at = |position: u64| if position < 30_000 { 0.0 } else { 0.5 };
    let opened = drive(0.0, 36_000, probability_at, |_| 0.02);
    let held = drive(1.0, 36_000, probability_at, |_| 0.02);
    assert_eq!(opened, 1.0);
    assert!(
        held < 0.55,
        "a quiet score at the noise floor should not open when bias is high, gain {held}"
    );
}

#[test]
fn clip_gain_does_not_retune_level_activity() {
    fn scores(scale: f32) -> [f32; 2] {
        let mut policy = gain::GainPolicy::new(48_000).unwrap();
        policy.set_level_bias(1.0);
        let mut marks = [0.0; 2];
        for position in 0..2_400_u64 {
            let peak = if position < 2_000 { 0.01 } else { 0.5 };
            policy.note_peak(peak * scale);
            if position == 1_999 {
                marks[0] = policy.level_score();
            }
            if position == 2_399 {
                marks[1] = policy.level_score();
            }
        }
        marks
    }
    let quiet = scores(0.05);
    let loud = scores(4.0);
    assert_eq!(quiet[0], loud[0]);
    assert!((quiet[1] - loud[1]).abs() < 1.0e-5);
    assert!(quiet[1] > quiet[0]);
}

#[test]
fn fault_or_stale_evidence_stays_unity_when_the_level_is_high() {
    use cleanslate_gate_detector::Event;

    let mut faulted = gain::GainPolicy::new(48_000).unwrap();
    faulted.set_level_bias(1.0);
    faulted.reset(7);
    faulted.observe(Event {
        epoch: 7,
        end_16k: 512,
        available_at: 1_536,
        probability: f32::NAN,
    });
    let mut value = 0.0;
    for position in 0..5_000_u64 {
        faulted.note_peak(if position < 100 { 0.001 } else { 0.9 });
        value = faulted.next_gain(position, true);
    }
    assert!(faulted.level_score() > 0.5);
    assert_eq!(value, 1.0);

    let mut stale = gain::GainPolicy::new(48_000).unwrap();
    stale.set_level_bias(1.0);
    stale.reset(0);
    let mut value = 1.0;
    for position in 0..7_000_u64 {
        stale.note_peak(if position < 1_600 { 0.001 } else { 0.9 });
        if position == 1_536 {
            stale.observe(speech_event(position, 0.0));
        }
        value = stale.next_gain(position, false);
    }
    assert_eq!(value, 1.0);
    assert_eq!(stale.next_gain(1_536 + 4_800, true), 1.0);
}
