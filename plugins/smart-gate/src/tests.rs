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
        egui::Shape::Text(text) if text.galley.job.text == "Arm experimental gate" => {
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
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Text(text) if text.galley.job.text == "Bypassed · original audio"
    )));
    for _ in 0..2 {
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
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.job.text == "Not prepared · original audio"
        )),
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
                egui::Shape::Text(text) if text.galley.job.text == "Arm experimental gate" => {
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
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.job.text == "Processing unavailable · original audio"
        )),
        "the editor must report callback fallback, rather than only armed consent"
    );
    let mut valid_audio = vec![vec![0.0001; 1536]];
    process_test_block(&mut gate, &mut valid_audio);
    assert!(valid_audio[0].iter().all(|sample| *sample == 0.0001));
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Text(text) if text.galley.job.text == "Processing unavailable · original audio"
    )), "valid audio alone must not hide a latched processing fault");
    gate.reset();
    assert!(!gate.experimental_armed());
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.job.text == "Not armed · original audio"
        )),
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
    let has_status = |output: &egui::FullOutput, expected: &str| {
        output.shapes.iter().any(|shape| {
            matches!(
                &shape.shape,
                egui::Shape::Text(text) if text.galley.job.text == expected
            )
        })
    };
    let waiting = "Waiting for current detection data · original audio";
    let current = "Last block · current detection data";
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        has_status(&output, waiting),
        "temporary consent is not proof that detection data has arrived"
    );
    for _ in 0..2 {
        let mut audio = vec![vec![0.0001; 1536]];
        process_test_block(&mut gate, &mut audio);
        assert!(audio[0].iter().all(|sample| *sample == 0.0001));
    }
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        has_status(&output, current),
        "real detection data can be current while the gain still preserves original audio"
    );
    gate.reset();
    assert!(!gate.experimental_armed());
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(has_status(&output, "Not armed · original audio"));
    assert!(!has_status(&output, current));
    gate.arm_experimental();
    let output = draw_gate_panel(&context, &mut panel, Vec::new());
    assert!(
        has_status(&output, waiting),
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
            let status = output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.job.text == expected
                && shape.clip_rect.contains_rect(egui::Rect::from_min_size(text.pos, text.galley.size()))
        ));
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
                "{name} status must be drawn within the declared editor size"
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
    for (time, expected) in [(0.0, "Attenuating"), (0.3, "No recent audio callback")] {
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
    assert_eq!(policy.next_gain(30_720, true), 1.0);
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

#[test]
fn realtime_audio_queue_overflow_preserves_input_and_reset_recovers_current_gain() {
    use std::time::{Duration, Instant};

    let mut gate = SmartGate::default();
    Arc::get_mut(&mut gate.params).unwrap().bypass = BoolParam::new("Bypass", false).make_bypass();
    assert!(gate.activate(
        &SmartGate::AUDIO_IO_LAYOUTS[1],
        &BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: None,
            max_buffer_size: 128,
            process_mode: ProcessMode::Realtime,
        },
        &mut ActivationHost
    ));
    let original = vec![vec![1.0 / 8192.0; 128]];
    let mut audio = original.clone();
    let period = Duration::from_secs_f64(128.0 / 48_000.0);
    gate.arm_experimental();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        audio.clone_from(&original);
        process_test_block(&mut gate, &mut audio);
        if gate.detection_state.load(Ordering::Acquire) == DetectionState::Current as u8 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "initial inference never became Current"
        );
        std::thread::sleep(period);
    }
    while gate
        .engine
        .as_ref()
        .unwrap()
        .realtime_observation()
        .worker
        .audio_pending
        != 0
    {
        assert!(Instant::now() < deadline, "initial audio did not drain");
        std::thread::sleep(Duration::from_millis(1));
    }
    let pause = gate.engine.as_ref().unwrap().pause_worker_for_test();
    assert_eq!(
        gate.engine
            .as_ref()
            .unwrap()
            .realtime_observation()
            .worker
            .audio_pending,
        0
    );
    for _ in 0..32 {
        audio.clone_from(&original);
        process_test_block(&mut gate, &mut audio);
        assert_ne!(
            gate.detection_state.load(Ordering::Acquire),
            DetectionState::Failed as u8
        );
    }
    let full = gate.engine.as_ref().unwrap().realtime_observation();
    assert_eq!(full.worker.audio_pending, 32);
    assert!(!full.worker.failed);
    audio.clone_from(&original);
    process_test_block(&mut gate, &mut audio);
    assert_eq!(audio, original, "overflow must preserve the rejected block");
    let fault = gate.engine.as_ref().unwrap().realtime_observation();
    assert!(fault.callback_fault && fault.worker.failed);
    assert_eq!(fault.worker.fault_generation, full.worker.generation);
    assert_eq!(
        gate.detection_state.load(Ordering::Acquire),
        DetectionState::Failed as u8
    );
    process_test_block(&mut gate, &mut audio);
    assert_eq!(
        audio, original,
        "latched overflow must preserve subsequent input"
    );
    drop(pause);
    let deadline = Instant::now() + Duration::from_secs(2);
    while gate
        .engine
        .as_ref()
        .unwrap()
        .realtime_observation()
        .worker
        .audio_pending
        != 0
    {
        assert!(
            Instant::now() < deadline,
            "faulted audio did not drain after release"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    gate.reset();
    process_test_block(&mut gate, &mut audio);
    assert_eq!(
        audio, original,
        "reset must revoke consent and preserve input"
    );
    gate.arm_experimental();
    process_test_block(&mut gate, &mut audio);
    assert_eq!(
        gate.detection_state.load(Ordering::Acquire),
        DetectionState::Waiting as u8
    );
    assert_eq!(audio, original, "fresh epoch starts without old gain");
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        std::thread::sleep(period);
        audio.clone_from(&original);
        process_test_block(&mut gate, &mut audio);
        let state = gate.detection_state.load(Ordering::Acquire);
        assert_ne!(
            state,
            DetectionState::Failed as u8,
            "reset did not recover worker"
        );
        if state == DetectionState::Current as u8
            && audio[0].iter().any(|sample| *sample < original[0][0])
        {
            assert!(
                audio[0]
                    .iter()
                    .all(|sample| sample.is_finite() && *sample > 0.0)
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "reset never recovered fresh Current attenuation"
        );
    }
    gate.deactivate();
}

#[test]
#[ignore = "Sustained realtime observation: run alone with --ignored --test-threads=1"]
fn sustained_realtime_callback_timing_and_fault_fallback_observation() {
    use std::time::{Duration, Instant};

    const RATE: usize = 48_000;
    const REFERENCE: f32 = 1.0 / 8192.0;
    let micros = |duration: Duration| duration.as_secs_f64() * 1_000_000.0;
    let percentiles = |rows: &[[f64; 6]], column: usize| {
        if rows.is_empty() {
            return None;
        }
        let mut values: Vec<_> = rows.iter().map(|row| row[column]).collect();
        values.sort_by(f64::total_cmp);
        Some(
            [0.5, 0.95, 0.99, 1.0].map(|p| values[((values.len() - 1) as f64 * p).ceil() as usize]),
        )
    };
    let snapshot_json = |snapshot: &crate::engine::RealtimeObservation| {
        serde_json::json!({
            "callback_fault": snapshot.callback_fault, "source_position": snapshot.source_position,
            "worker_failed": snapshot.worker.failed, "thread_finished": snapshot.worker.thread_finished,
            "stopping": snapshot.worker.stopping, "capacity": snapshot.worker.capacity,
            "audio_pending": snapshot.worker.audio_pending, "events_pending": snapshot.worker.events_pending,
            "generation": snapshot.worker.generation, "fault_generation": snapshot.worker.fault_generation,
            "processed_samples": snapshot.worker.processed_samples,
        })
    };
    for channels in [1, 2] {
        for frames in [128, 256, 1024] {
            let mut gate = SmartGate::default();
            Arc::get_mut(&mut gate.params).unwrap().bypass =
                BoolParam::new("Bypass", false).make_bypass();
            let prepared = Instant::now();
            assert!(gate.activate(
                &SmartGate::AUDIO_IO_LAYOUTS[if channels == 1 { 1 } else { 0 }],
                &BufferConfig {
                    sample_rate: RATE as f32,
                    min_buffer_size: None,
                    max_buffer_size: frames as u32,
                    process_mode: ProcessMode::Realtime,
                },
                &mut ActivationHost
            ));
            let preparation_ms = prepared.elapsed().as_secs_f64() * 1000.0;
            gate.arm_experimental();
            let callbacks = (RATE * 5).div_ceil(frames);
            let warmup_callbacks = (RATE / 2).div_ceil(frames);
            let period = Duration::from_secs_f64(frames as f64 / RATE as f64);
            let budget_us = micros(period);
            let mut original = vec![vec![REFERENCE; frames]; channels];
            let mut audio = original.clone();
            let mut samples = Vec::with_capacity(callbacks);
            let mut state_counts = [0_u64; 3]; // Waiting, Current, Failed published feedback.
            let mut attenuated_samples = 0_u64;
            let mut min_gain = 1.0_f32;
            let mut first_failure = None;
            let began = Instant::now();
            for callback in 0..callbacks {
                if channels == 2 {
                    for (frame, sample) in original[1].iter_mut().enumerate() {
                        let position = callback * frames + frame;
                        *sample = if position % 257 == 0 {
                            REFERENCE / 2.0
                        } else if position % 251 == 0 {
                            -REFERENCE / 4.0
                        } else {
                            0.0
                        };
                    }
                }
                audio.clone_from(&original);
                let scheduled =
                    began + Duration::from_secs_f64((callback * frames) as f64 / RATE as f64);
                if let Some(delay) = scheduled.checked_duration_since(Instant::now()) {
                    std::thread::sleep(delay);
                }
                let woke = Instant::now();
                let state_before = gate.detection_state.load(Ordering::Acquire);
                let before = gate.engine.as_ref().unwrap().realtime_observation();
                let guard = timed_process_test_block(&mut gate, &mut audio);
                let finished = Instant::now();
                let state = gate.detection_state.load(Ordering::Acquire);
                if state == DetectionState::Failed as u8 && first_failure.is_none() {
                    first_failure = Some((
                        callback,
                        before,
                        gate.engine.as_ref().unwrap().realtime_observation(),
                    ));
                }
                samples.push([
                    micros(guard),
                    micros(finished.duration_since(woke)),
                    micros(woke.saturating_duration_since(scheduled)),
                    micros(finished.saturating_duration_since(scheduled + period)),
                    f64::from(state_before),
                    f64::from(state),
                ]);
                for frame in 0..frames {
                    let gain = audio[0][frame] / REFERENCE;
                    assert!(gain.is_finite() && (0.50..=1.0).contains(&gain));
                    if channels == 2 {
                        assert_eq!(
                            audio[1][frame].to_bits(),
                            (original[1][frame] * gain).to_bits(),
                            "Sustained stereo marker shifted at callback {callback}, frame {frame}"
                        );
                    }
                    min_gain = min_gain.min(gain);
                    attenuated_samples += u64::from(gain < 1.0);
                }
                let index = if state == DetectionState::Waiting as u8 {
                    0
                } else if state == DetectionState::Current as u8 {
                    1
                } else {
                    assert_eq!(state, DetectionState::Failed as u8);
                    2
                };
                state_counts[index] += 1;
            }
            let wall_seconds = began.elapsed().as_secs_f64();

            // Separate a new NaN detection from an already-latched fallback.
            // This recovery phase uses relative sleeps: no overdue catch-up burst.
            gate.reset();
            gate.arm_experimental();
            let mut recovered_current = false;
            let mut recovery_callbacks = 0;
            for _ in 0..RATE.div_ceil(frames) {
                audio.clone_from(&original);
                process_test_block(&mut gate, &mut audio);
                recovery_callbacks += 1;
                if gate.detection_state.load(Ordering::Acquire) == DetectionState::Current as u8 {
                    recovered_current = true;
                    break;
                }
                std::thread::sleep(period);
            }
            let nan_before = gate.engine.as_ref().unwrap().realtime_observation();
            audio.clone_from(&original);
            audio[0][frames / 2] = f32::from_bits(0x7fc0_1234);
            let invalid_bits: Vec<Vec<_>> = audio
                .iter()
                .map(|channel| channel.iter().map(|sample| sample.to_bits()).collect())
                .collect();
            let fault_us = micros(timed_process_test_block(&mut gate, &mut audio));
            let nan_after = gate.engine.as_ref().unwrap().realtime_observation();
            for (channel, expected) in audio.iter().zip(&invalid_bits) {
                assert_eq!(
                    channel
                        .iter()
                        .map(|sample| sample.to_bits())
                        .collect::<Vec<_>>(),
                    *expected
                );
            }
            assert_eq!(
                gate.detection_state.load(Ordering::Acquire),
                DetectionState::Failed as u8
            );
            audio.clone_from(&original);
            let latched_fault_us = micros(timed_process_test_block(&mut gate, &mut audio));
            assert_eq!(audio, original, "A latched fault must preserve later input");
            gate.reset();
            assert!(!gate.experimental_armed(), "Reset must revoke consent");
            audio.clone_from(&original);
            process_test_block(&mut gate, &mut audio);
            assert_eq!(audio, original, "Reset must preserve input before rearming");
            gate.arm_experimental();
            let rearmed_first_us = micros(timed_process_test_block(&mut gate, &mut audio));
            assert_eq!(
                audio, original,
                "A new epoch starts without old attenuation"
            );
            let teardown = Instant::now();
            gate.deactivate();
            let teardown_ms = teardown.elapsed().as_secs_f64() * 1000.0;

            let warm = &samples[warmup_callbacks..];
            let warm_current: Vec<_> = warm
                .iter()
                .copied()
                .filter(|row| {
                    row[5] == f64::from(DetectionState::Current as u8)
                        && row[4] != f64::from(DetectionState::Failed as u8)
                })
                .collect();
            let warm_waiting: Vec<_> = warm
                .iter()
                .copied()
                .filter(|row| row[5] == f64::from(DetectionState::Waiting as u8))
                .collect();
            let warm_failed: Vec<_> = warm
                .iter()
                .copied()
                .filter(|row| {
                    row[4] == f64::from(DetectionState::Failed as u8)
                        && row[5] == f64::from(DetectionState::Failed as u8)
                })
                .collect();
            let mut observation = serde_json::json!({
                "schema_version": 2, "rate": RATE, "channels": channels, "block_frames": frames,
                "callbacks": callbacks, "source_frames": callbacks * frames,
                "warmup_callbacks": warmup_callbacks, "buffer_budget_us": budget_us,
                "wall_seconds": wall_seconds, "preparation_ms": preparation_ms, "teardown_ms": teardown_ms,
                "span": "actual Rust process + debug allocation guard; buffer wrapping excluded",
                "raw_columns": ["guard_us", "helper_plus_observer_us", "wake_late_us", "finish_late_us", "state_before", "state_after"],
                "state_codes": { "waiting": DetectionState::Waiting as u8, "current": DetectionState::Current as u8, "failed": DetectionState::Failed as u8 },
                "observer": "cfg(test) read-only existing flags; before-callback snapshot outside guard; fields are not transactional",
                "cold": samples[0], "warm_guard_us_p50_p95_p99_max": percentiles(warm, 0),
                "warm_helper_us_p50_p95_p99_max": percentiles(warm, 1),
                "warm_wake_late_us_p50_p95_p99_max": percentiles(warm, 2),
                "warm_finish_late_us_p50_p95_p99_max": percentiles(warm, 3),
                "warm_compute_budget_exceedances": warm.iter().filter(|row| row[0] > budget_us).count(),
                "warm_scheduled_finish_misses": warm.iter().filter(|row| row[3] > 0.0).count(),
                "qualification": "observed fixture only; no universal realtime deadline or speech-quality proof"
            });
            let diagnostic = serde_json::json!({
                "warm_current_callbacks": warm_current.len(),
                "warm_current_guard_us_p50_p95_p99_max": percentiles(&warm_current, 0),
                "warm_waiting_callbacks": warm_waiting.len(),
                "warm_waiting_guard_us_p50_p95_p99_max": percentiles(&warm_waiting, 0),
                "warm_failed_early_return_callbacks": warm_failed.len(),
                "warm_failed_guard_us_p50_p95_p99_max": percentiles(&warm_failed, 0),
                "first_failure": first_failure.map(|(callback, before, after)| serde_json::json!({
                    "callback": callback, "before": snapshot_json(&before), "after": snapshot_json(&after)
                })),
                "published_state_callbacks_waiting_current_failed": state_counts,
                "attenuated_samples": attenuated_samples, "min_gain": min_gain,
                "fault_guard_us": fault_us, "latched_fault_guard_us": latched_fault_us,
                "rearmed_first_guard_us": rearmed_first_us, "samples": samples,
                "recovered_current_before_nan": recovered_current, "recovery_callbacks": recovery_callbacks,
                "nan_phase_qualified_for_new_detection": recovered_current && !nan_before.callback_fault && !nan_before.worker.failed,
                "nan_before": snapshot_json(&nan_before), "nan_after": snapshot_json(&nan_after),
            });
            observation
                .as_object_mut()
                .unwrap()
                .extend(diagnostic.as_object().unwrap().clone());
            eprintln!("GATE_REALTIME_OBSERVATION {observation}");
        }
    }
}

fn process_test_block(gate: &mut SmartGate, audio: &mut [Vec<f32>]) {
    let _ = timed_process_test_block(gate, audio);
}

fn timed_process_test_block(gate: &mut SmartGate, audio: &mut [Vec<f32>]) -> std::time::Duration {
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
    let started = std::time::Instant::now();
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
    let elapsed = started.elapsed();
    assert!(matches!(status, ProcessStatus::Normal));
    elapsed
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
