use rust_app::{
    AcousticEvidenceCache, OwnershipTrainingSettings, SessionOwnershipCache, TICKS_PER_SECOND,
    TimeRange,
};
#[path = "common/supervised_fixture.rs"]
mod fixture;
#[path = "common/reply_guard.rs"]
mod quiet_reply_trial;
use fixture::{session, session_gain};

#[test]
#[ignore = "Known acoustic quiet-overlap gap; independent qualification remains ticket 14"]
fn unlabelled_quiet_overlap_remains_a_quality_qualification_gate() {
    let (root, project, audio) = session_gain(0.08);
    let result = SessionOwnershipCache::default()
        .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
        .unwrap();
    let estimates = result.estimates_at(TICKS_PER_SECOND * 7 / 2).unwrap();
    let qualifies = estimates[1].probability.is_some_and(|p| p > 0.3);
    std::fs::remove_dir_all(root).unwrap();
    assert!(
        qualifies,
        "Quiet unlabelled overlap must remain above absence threshold: {estimates:?}"
    );
}

#[test]
fn held_out_episode_keeps_overlap_independent_and_rejects_solo_bleed() {
    let (root, project, audio) = session();
    let mut cache = SessionOwnershipCache::default();
    let result = cache
        .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
        .unwrap();
    let solo = result.estimates_at(TICKS_PER_SECOND * 31 / 10).unwrap();
    assert!(
        solo[0].probability.unwrap() > 0.8,
        "Unlabeled held-out direct solo: {solo:?}"
    );
    assert!(
        solo[1].probability.unwrap() < 0.2,
        "VAD on bleed must not become the assigned person's ownership: {solo:?}"
    );
    let overlap = result.estimates_at(TICKS_PER_SECOND * 7 / 2).unwrap();
    assert!(
        overlap
            .iter()
            .all(|estimate| estimate.probability.is_some_and(|p| p > 0.3)),
        "Each track retains its own probability in overlap: {overlap:?}"
    );
    assert!(
        overlap
            .iter()
            .map(|estimate| estimate.probability.unwrap())
            .sum::<f32>()
            > 1.0
    );
    assert_eq!(cache.stats().fixed_vad_preparations, 1);
    let grid = result.temporal_evidence(&project).unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &project,
            &result,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    let inspection = grid.evidence_at(TICKS_PER_SECOND * 31 / 10).unwrap();
    assert_eq!(inspection[0].probability, solo[0].probability);
    assert!(
        inspection
            .iter()
            .all(|row| row.raw_speech.is_some() && row.assigned_activity.is_none())
    );
    let mut changed_provenance = (*result).clone();
    changed_provenance.cache_key = "f".repeat(64);
    let changed_temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &project,
            &changed_provenance,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    assert_ne!(
        changed_temporal.cache_key, temporal.cache_key,
        "Upstream analysis identity remains part of the temporal artifact even with identical numeric evidence."
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn labels_retrain_models_while_fixed_evidence_and_saved_models_reuse_safely() {
    let (root, mut project, audio) = session();
    let mut cache = SessionOwnershipCache::default();
    let before = cache
        .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
        .unwrap();
    let fits = cache.stats().model_fits;
    let warm = cache
        .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
        .unwrap();
    assert!(std::sync::Arc::ptr_eq(&before, &warm));
    assert_eq!(cache.stats().model_fits, fits);
    project
        .add_reference_label(
            TimeRange::new(TICKS_PER_SECOND * 3 / 4, TICKS_PER_SECOND * 5 / 4).unwrap(),
            vec![project.sources[0].speaker_id],
            &[],
        )
        .unwrap();
    let after = cache
        .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
        .unwrap();
    assert!(
        before.temporal_evidence(&project).is_err(),
        "Old owner estimates must not acquire new human truth implicitly."
    );
    assert_ne!(before.cache_key, after.cache_key);
    assert_eq!(cache.stats().fixed_vad_preparations, 1);
    for (a, b) in before
        .models
        .as_ref()
        .unwrap()
        .models
        .iter()
        .zip(&after.models.as_ref().unwrap().models)
    {
        assert_eq!(
            a.model.diagnostics().rows,
            b.model.diagnostics().rows,
            "Repeated physical truth is not another training example"
        );
    }
    assert_eq!(
        before.estimates_at(TICKS_PER_SECOND * 7 / 2).unwrap()[0].probability,
        after.estimates_at(TICKS_PER_SECOND * 7 / 2).unwrap()[0].probability
    );
    let models = rust_app::SessionOwnershipModels::from_json(
        &after.models.as_ref().unwrap().to_json().unwrap(),
    )
    .unwrap();
    let mut restored = SessionOwnershipCache::default();
    restored.restore_models(models).unwrap();
    let rebuilt = restored
        .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
        .unwrap();
    assert_eq!(
        restored.stats().model_fits,
        0,
        "A compatible persisted small model rebuilds probabilities without training"
    );
    for (a, b) in after
        .estimates_at(TICKS_PER_SECOND * 7 / 2)
        .unwrap()
        .iter()
        .zip(rebuilt.estimates_at(TICKS_PER_SECOND * 7 / 2).unwrap())
    {
        assert!((a.probability.unwrap() - b.probability.unwrap()).abs() < 1e-6);
    }
    let cancelled = std::sync::atomic::AtomicBool::new(true);
    assert!(
        cache
            .analyze_acoustic(
                &project,
                &audio,
                OwnershipTrainingSettings::default(),
                Some(&cancelled)
            )
            .is_err()
    );
    assert_eq!(cache.last_completed().unwrap().cache_key, after.cache_key);
    assert!(
        cache
            .analyze_acoustic(
                &project,
                &audio,
                OwnershipTrainingSettings {
                    max_iterations: 1,
                    ..Default::default()
                },
                None
            )
            .is_err()
    );
    assert_eq!(cache.last_completed().unwrap().cache_key, after.cache_key);
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut source = std::fs::OpenOptions::new()
            .write(true)
            .open(&project.source_paths()[0])
            .unwrap();
        source.seek(SeekFrom::End(-4)).unwrap();
        source.write_all(&0.125_f32.to_le_bytes()).unwrap();
    }
    assert!(
        cache
            .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
            .is_err()
    );
    assert_eq!(cache.last_completed().unwrap().cache_key, after.cache_key);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn changed_finite_saved_parameters_reject_reuse_and_retain_prior_completed_result() {
    let (root, mut project, audio) = session();
    let mut accepted = SessionOwnershipCache::default();
    let original = accepted
        .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
        .unwrap();
    project
        .add_reference_label(
            TimeRange::new(TICKS_PER_SECOND * 3 / 4, TICKS_PER_SECOND * 5 / 4).unwrap(),
            vec![project.sources[0].speaker_id],
            &[],
        )
        .unwrap();
    let current = SessionOwnershipCache::default()
        .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
        .unwrap();
    for parameter in ["coefficient", "intercept", "mask"] {
        let mut json: serde_json::Value =
            serde_json::from_str(&current.models.as_ref().unwrap().to_json().unwrap()).unwrap();
        if parameter == "coefficient" {
            let value = json["models"][0]["model"]["coefficients"][0]
                .as_f64()
                .unwrap();
            json["models"][0]["model"]["coefficients"][0] = serde_json::json!(value + 5.0);
        } else if parameter == "intercept" {
            let value = json["models"][0]["model"]["intercept"].as_f64().unwrap();
            json["models"][0]["model"]["intercept"] = serde_json::json!(value + 5.0);
        } else {
            json["models"][0]["model"]["retained"]
                .as_array_mut()
                .unwrap()
                .remove(0);
            json["models"][0]["model"]["coefficients"]
                .as_array_mut()
                .unwrap()
                .remove(0);
        }
        let decoded = rust_app::SessionOwnershipModels::from_json(&json.to_string());
        if parameter == "mask" {
            assert!(decoded.is_err());
            assert_eq!(
                accepted.last_completed().unwrap().cache_key,
                original.cache_key
            );
            continue;
        }
        let tampered = decoded.unwrap();
        accepted.restore_models(tampered).unwrap();
        assert!(
            accepted
                .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
                .is_err(),
            "Stored diagnostics cannot validate changed {parameter} against current human truth"
        );
        assert_eq!(
            accepted.last_completed().unwrap().cache_key,
            original.cache_key
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn explicit_quiet_overlap_reference_preserves_speech_even_below_loud_bleed() {
    let (root, mut project, audio) = session_gain(0.08);
    project
        .add_reference_label(
            TimeRange::new(TICKS_PER_SECOND * 13 / 4, TICKS_PER_SECOND * 15 / 4).unwrap(),
            project
                .sources
                .iter()
                .map(|source| source.speaker_id)
                .collect(),
            &[],
        )
        .unwrap();
    let result = SessionOwnershipCache::default()
        .analyze_acoustic(&project, &audio, OwnershipTrainingSettings::default(), None)
        .unwrap();
    let estimates = result.estimates_at(TICKS_PER_SECOND * 7 / 2).unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &project,
            &result,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    assert!(
        temporal
            .states_at(TICKS_PER_SECOND * 7 / 2)
            .unwrap()
            .iter()
            .all(|state| *state == rust_app::TemporalTrackState::Owned),
        "Explicit human overlap truth must preserve both speakers: {estimates:?}"
    );
    assert!(
        estimates
            .iter()
            .all(|estimate| estimate.probability.is_none_or(f32::is_finite))
    );
    std::fs::remove_dir_all(root).unwrap();
}

fn evaluate_fixture(fixture: &fixture::RoomFixture) -> String {
    let ownership = SessionOwnershipCache::default()
        .analyze_acoustic(
            &fixture.project,
            &fixture.audio,
            OwnershipTrainingSettings::default(),
            None,
        )
        .unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &fixture.project,
            &ownership,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    let mut lines = vec![];
    for interval in &fixture.truth {
        let mid = interval.start + (interval.end - interval.start) / 2;
        let estimates = ownership.estimates_at(mid).unwrap();
        let states = temporal.states_at(mid).unwrap();
        let probs: Vec<String> = estimates
            .iter()
            .map(|e| e.probability.map_or("none".into(), |p| format!("{p:.3}")))
            .collect();
        let wanted_cuts: usize = interval
            .active
            .iter()
            .filter(|&&track| states[track] == rust_app::TemporalTrackState::Absent)
            .count();
        let bleed_leaks: usize = (0..fixture.project.sources.len())
            .filter(|track| {
                !interval.active.contains(track)
                    && states[*track] == rust_app::TemporalTrackState::Owned
            })
            .count();
        lines.push(format!(
            "  {} ({}) active={:?} probs=[{}] states={:?} wanted_cuts={} bleed_leaks={}",
            interval.label,
            if interval.evaluation_only {
                "eval"
            } else {
                "train"
            },
            interval.active,
            probs.join(", "),
            states,
            wanted_cuts,
            bleed_leaks
        ));
    }
    lines.join("\n")
}

#[test]
fn room_fixtures_match_intended_delays_levels_and_echo_tails() {
    let echo = fixture::echo_session();
    let bleed_rms = fixture::rms_over_ms(&echo.audio[1], 700, 1800);
    let tail_rms = fixture::rms_over_ms(&echo.audio[1], 2050, 2280);
    let floor_rms = fixture::rms_over_ms(&echo.audio[1], 50, 400);
    assert!(
        bleed_rms > floor_rms * 10.0,
        "echo bleed={bleed_rms} floor={floor_rms}"
    );
    assert!(
        tail_rms > floor_rms * 3.0,
        "echo tail={tail_rms} floor={floor_rms}"
    );
    assert!(
        tail_rms < bleed_rms,
        "echo tail={tail_rms} must decay below bleed={bleed_rms}"
    );
    std::fs::remove_dir_all(echo.root).unwrap();

    let latency = fixture::fixed_channel_latency_session();
    let (lag_s0, r2_s0) =
        fixture::measure_delay_samples(&latency.audio[0], &latency.audio[1], 600, 1400, 160);
    let (lag_s1, r2_s1) =
        fixture::measure_delay_samples(&latency.audio[0], &latency.audio[1], 2100, 2900, 160);
    assert_eq!(lag_s0, 104, "r2_s0={r2_s0}");
    // Track 0 hears speaker 1 at +24 samples while track 1 hears speaker 1 at +80 samples,
    // so track 0 receives BOTH speakers first (positive lag on both).
    assert_eq!(lag_s1, 56, "r2_s1={r2_s1}");
    assert!(r2_s0 > 0.9 && r2_s1 > 0.9);
    std::fs::remove_dir_all(latency.root).unwrap();

    let loud = fixture::loud_neighbor_session();
    let bleed_on_mic1 = fixture::rms_over_ms(&loud.audio[1], 600, 1400);
    let local_on_mic1 = fixture::rms_over_ms(&loud.audio[1], 2100, 2900);
    assert!(
        bleed_on_mic1 > local_on_mic1,
        "bleed_on_mic1={bleed_on_mic1} must exceed local_on_mic1={local_on_mic1}"
    );
    std::fs::remove_dir_all(loud.root).unwrap();

    let third = fixture::two_into_third_session();
    assert_eq!(third.project.sources.len(), 3);
    let (lag_02, r2_02) =
        fixture::measure_delay_samples(&third.audio[0], &third.audio[2], 600, 1400, 160);
    let (lag_12, r2_12) =
        fixture::measure_delay_samples(&third.audio[1], &third.audio[2], 1900, 2700, 160);
    assert_eq!(lag_02, 16, "r2_02={r2_02}");
    assert_eq!(lag_12, 48, "r2_12={r2_12}");
    let bleed_third = fixture::rms_over_ms(&third.audio[2], 4400, 5200);
    let floor_third = fixture::rms_over_ms(&third.audio[2], 50, 400);
    assert!(bleed_third > floor_third * 100.0);
    std::fs::remove_dir_all(third.root).unwrap();

    let moved = fixture::moved_mic_session();
    let (lag_before, _) =
        fixture::measure_delay_samples(&moved.audio[0], &moved.audio[1], 600, 1700, 160);
    let (lag_after, _) =
        fixture::measure_delay_samples(&moved.audio[0], &moved.audio[1], 4600, 5700, 160);
    let rms_before = fixture::rms_over_ms(&moved.audio[1], 600, 1700);
    let rms_after = fixture::rms_over_ms(&moved.audio[1], 4600, 5700);
    assert_eq!(lag_before, 16);
    assert_eq!(lag_after, 64);
    assert!(
        rms_after > rms_before * 2.5,
        "rms_after={rms_after} rms_before={rms_before}"
    );
    std::fs::remove_dir_all(moved.root).unwrap();

    for gain in [0.25_f32, 0.15, 0.08] {
        let q = fixture::quiet_overlap_session(gain);
        let solo1 = fixture::rms_over_ms(&q.audio[1], 2100, 2700);
        let overlap1 = fixture::rms_over_ms(&q.audio[1], 3350, 3650);
        assert!(
            overlap1 < solo1,
            "gain={gain} overlap1={overlap1} solo1={solo1}"
        );
        std::fs::remove_dir_all(q.root).unwrap();
    }
}

#[test]
#[ignore = "Prints baseline ownership numbers for automatic-ownership ticket 02"]
fn print_room_fixture_baseline_report() {
    let cases = [
        ("echo_300ms", fixture::echo_session()),
        (
            "fixed_channel_latency_5ms",
            fixture::fixed_channel_latency_session(),
        ),
        ("loud_neighbor_1_1x", fixture::loud_neighbor_session()),
        ("two_into_third", fixture::two_into_third_session()),
        ("moved_mic", fixture::moved_mic_session()),
        ("quiet_overlap_0_25", fixture::quiet_overlap_session(0.25)),
        ("quiet_overlap_0_15", fixture::quiet_overlap_session(0.15)),
        ("quiet_overlap_0_08", fixture::quiet_overlap_session(0.08)),
    ];
    for (name, f) in cases {
        println!("CASE {name}\n{}", evaluate_fixture(&f));
        std::fs::remove_dir_all(f.root).unwrap();
    }
}

#[test]
#[ignore = "Known echo-tail bleed leak (p=1.000 on silent track 1); targeted by automatic-ownership ticket 08"]
fn echo_tail_does_not_keep_absent_track_open() {
    let f = fixture::echo_session();
    let ownership = SessionOwnershipCache::default()
        .analyze_acoustic(
            &f.project,
            &f.audio,
            OwnershipTrainingSettings::default(),
            None,
        )
        .unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &f.project,
            &ownership,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    let tail = f.truth.iter().find(|t| t.label == "echo_tail").unwrap();
    let mid = tail.start + (tail.end - tail.start) / 2;
    let states = temporal.states_at(mid).unwrap();
    std::fs::remove_dir_all(f.root).unwrap();
    assert_eq!(states[1], rust_app::TemporalTrackState::Absent);
}

#[test]
#[ignore = "Known loud-neighbor overlap cut (both tracks Absent); targeted by automatic-ownership ticket 09 and 12"]
fn loud_neighbor_overlap_keeps_both_tracks_owned() {
    let f = fixture::loud_neighbor_session();
    let ownership = SessionOwnershipCache::default()
        .analyze_acoustic(
            &f.project,
            &f.audio,
            OwnershipTrainingSettings::default(),
            None,
        )
        .unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &f.project,
            &ownership,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    let overlap = f
        .truth
        .iter()
        .find(|t| t.label == "heldout_overlap")
        .unwrap();
    let mid = overlap.start + (overlap.end - overlap.start) / 2;
    let states = temporal.states_at(mid).unwrap();
    std::fs::remove_dir_all(f.root).unwrap();
    assert!(
        states
            .iter()
            .all(|s| *s == rust_app::TemporalTrackState::Owned),
        "{states:?}"
    );
}

#[test]
#[ignore = "Known two-into-third overlap cut (active tracks Absent); targeted by automatic-ownership ticket 09 and 12"]
fn two_into_third_keeps_talkers_owned_and_third_absent() {
    let f = fixture::two_into_third_session();
    let ownership = SessionOwnershipCache::default()
        .analyze_acoustic(
            &f.project,
            &f.audio,
            OwnershipTrainingSettings::default(),
            None,
        )
        .unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &f.project,
            &ownership,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    let eval = f
        .truth
        .iter()
        .find(|t| t.label == "two_into_third")
        .unwrap();
    let mid = eval.start + (eval.end - eval.start) / 2;
    let states = temporal.states_at(mid).unwrap();
    std::fs::remove_dir_all(f.root).unwrap();
    assert_eq!(
        states,
        [
            rust_app::TemporalTrackState::Owned,
            rust_app::TemporalTrackState::Owned,
            rust_app::TemporalTrackState::Absent
        ]
    );
}

#[test]
fn short_reply_fixture_distinguishes_wanted_speech_from_leaked_copy() {
    let f = fixture::short_reply_session();
    let floor_t1 = fixture::rms_over_ms(&f.audio[1], 50, 350);
    let bleed_t1 = fixture::rms_over_ms(&f.audio[1], 4300, 4550);
    let local_reply = fixture::rms_over_ms(&f.audio[1], 4850, 5050);
    let reply_mix = fixture::rms_over_ms(&f.audio[1], 3820, 4060);
    let leak_t0 = fixture::rms_over_ms(&f.audio[0], 4850, 5050);
    let floor_t0 = fixture::rms_over_ms(&f.audio[0], 50, 350);
    assert!(
        bleed_t1 > local_reply * 1.2,
        "bleed={bleed_t1} must be louder than the quiet reply={local_reply}"
    );
    assert!(
        reply_mix > bleed_t1 * 1.1,
        "reply={reply_mix} must add meaningful energy over bleed={bleed_t1}"
    );
    assert!(
        local_reply > floor_t1 * 20.0 && leak_t0 > floor_t0 * 20.0,
        "wanted reply={local_reply}/floor={floor_t1} and leaked copy={leak_t0}/floor={floor_t0} must be meaningful"
    );
    let reply = f
        .truth
        .iter()
        .find(|t| t.label == "heldout_short_reply")
        .unwrap();
    let leaked = f
        .truth
        .iter()
        .find(|t| t.label == "heldout_leaked_reply")
        .unwrap();
    assert_eq!(reply.active, [0, 1]);
    assert_eq!(leaked.active, [1]);
    assert!(reply.evaluation_only && leaked.evaluation_only);
    std::fs::remove_dir_all(f.root).unwrap();
}

#[test]
fn explicit_short_reply_labels_preserve_wanted_speech_and_reject_leak_only_copy() {
    let f = fixture::short_reply_session();
    let mut project = f.project.clone();
    for label in ["heldout_short_reply", "heldout_leaked_reply"] {
        let interval = f.truth.iter().find(|t| t.label == label).unwrap();
        let speakers = interval
            .active
            .iter()
            .map(|&track| project.sources[track].speaker_id)
            .collect();
        project
            .add_reference_label(
                TimeRange::new(interval.start, interval.end).unwrap(),
                speakers,
                &[],
            )
            .unwrap();
    }
    let ownership = SessionOwnershipCache::default()
        .analyze_acoustic(
            &project,
            &f.audio,
            OwnershipTrainingSettings::default(),
            None,
        )
        .unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &project,
            &ownership,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    for label in ["heldout_short_reply", "heldout_leaked_reply"] {
        let interval = f.truth.iter().find(|t| t.label == label).unwrap();
        let mid = interval.start + (interval.end - interval.start) / 2;
        let expected: Vec<_> = (0..2)
            .map(|track| {
                if interval.active.contains(&track) {
                    rust_app::TemporalTrackState::Owned
                } else {
                    rust_app::TemporalTrackState::Absent
                }
            })
            .collect();
        assert_eq!(
            temporal.states_at(mid).unwrap(),
            expected,
            "label={label} must preserve wanted speech and keep leak-only copies absent"
        );
        assert!(
            ownership
                .estimates_at(mid)
                .unwrap()
                .iter()
                .all(|e| e.probability.is_none_or(f32::is_finite))
        );
    }
    std::fs::remove_dir_all(f.root).unwrap();
}

#[test]
#[ignore = "Known quiet-reply cut under louder bleed; targeted by automatic-ownership ticket 09"]
fn unlabelled_short_reply_under_louder_bleed_stays_owned() {
    let f = fixture::short_reply_session();
    let ownership = SessionOwnershipCache::default()
        .analyze_acoustic(
            &f.project,
            &f.audio,
            OwnershipTrainingSettings::default(),
            None,
        )
        .unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &f.project,
            &ownership,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    let reply = f
        .truth
        .iter()
        .find(|t| t.label == "heldout_short_reply")
        .unwrap();
    let reply_mid = reply.start + (reply.end - reply.start) / 2;
    let reply_states = temporal.states_at(reply_mid).unwrap();
    let reply_estimates = ownership.estimates_at(reply_mid).unwrap();
    std::fs::remove_dir_all(f.root).unwrap();
    assert_eq!(
        reply_states,
        [
            rust_app::TemporalTrackState::Owned,
            rust_app::TemporalTrackState::Owned
        ],
        "quiet reply under louder bleed must stay owned: states={reply_states:?} estimates={reply_estimates:?}"
    );
}

#[test]
fn unlabelled_leaked_short_reply_copy_stays_absent() {
    let f = fixture::short_reply_session();
    let ownership = SessionOwnershipCache::default()
        .analyze_acoustic(
            &f.project,
            &f.audio,
            OwnershipTrainingSettings::default(),
            None,
        )
        .unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &f.project,
            &ownership,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    let leaked = f
        .truth
        .iter()
        .find(|t| t.label == "heldout_leaked_reply")
        .unwrap();
    let leaked_mid = leaked.start + (leaked.end - leaked.start) / 2;
    let leaked_states = temporal.states_at(leaked_mid).unwrap();
    let leaked_estimates = ownership.estimates_at(leaked_mid).unwrap();
    std::fs::remove_dir_all(f.root).unwrap();
    assert_eq!(
        leaked_states,
        [
            rust_app::TemporalTrackState::Absent,
            rust_app::TemporalTrackState::Owned
        ],
        "leak-only reply copy must stay absent and wanted reply owned: states={leaked_states:?} estimates={leaked_estimates:?}"
    );
}

#[test]
#[ignore = "Known quiet-overlap cut at gain 0.25 and 0.15; targeted by automatic-ownership ticket 09 (0.08 covered by unlabelled_quiet_overlap_remains_a_quality_qualification_gate)"]
fn quiet_overlap_at_0_25_and_0_15_keeps_quiet_speaker_owned() {
    for gain in [0.25_f32, 0.15] {
        let f = fixture::quiet_overlap_session(gain);
        let ownership = SessionOwnershipCache::default()
            .analyze_acoustic(
                &f.project,
                &f.audio,
                OwnershipTrainingSettings::default(),
                None,
            )
            .unwrap();
        let temporal = rust_app::TemporalOwnershipCache::default()
            .optimize(
                &f.project,
                &ownership,
                rust_app::TemporalSettings::default(),
                None,
            )
            .unwrap();
        let eval = f.truth.iter().find(|t| t.label == "quiet_overlap").unwrap();
        let mid = eval.start + (eval.end - eval.start) / 2;
        let states = temporal.states_at(mid).unwrap();
        std::fs::remove_dir_all(f.root).unwrap();
        assert_eq!(
            states[1],
            rust_app::TemporalTrackState::Owned,
            "gain={gain} states={states:?}"
        );
    }
}

/// Compare the detector's existing pairwise evidence on interior 32 ms frames.
/// Keep the baseline decision in the report so a later fix can change it.
#[test]
fn quiet_reply_bleed_excess_diagnostic() {
    let f = fixture::short_reply_session();
    let acoustics = AcousticEvidenceCache::default()
        .analyze(&f.project, &f.audio, None)
        .unwrap();
    let ownership = SessionOwnershipCache::default()
        .analyze_acoustic(
            &f.project,
            &f.audio,
            OwnershipTrainingSettings::default(),
            None,
        )
        .unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize(
            &f.project,
            &ownership,
            rust_app::TemporalSettings::default(),
            None,
        )
        .unwrap();
    let ms = TICKS_PER_SECOND / 1000;
    let median_excess = |target: usize, start: u64, end: u64| {
        let mut excess = Vec::new();
        for t in (start * ms..end * ms).step_by(rust_app::OWNERSHIP_FRAME_TICKS as usize) {
            let features = acoustics.features_at(t).unwrap();
            // Exactly one other microphone in this fixture.
            let bleed = features[target].bleed[0];
            let db = bleed.excess_residual_db.unwrap();
            assert!(db.is_finite());
            excess.push(db);
        }
        excess.sort_by(f32::total_cmp);
        let median = excess[excess.len() / 2];
        let mid = (start + end) * ms / 2;
        let p = ownership.estimates_at(mid).unwrap()[target]
            .probability
            .unwrap();
        let state = temporal.states_at(mid).unwrap()[target];
        println!(
            "mic {target} {start}..{end} ms: median residual excess {median:.2} dB, midpoint p={p:.3} {state:?}"
        );
        median
    };
    let reply = median_excess(1, 3808, 4064);
    let before = median_excess(1, 3424, 3776);
    let after = median_excess(1, 4096, 4576);
    let copy = median_excess(0, 4832, 5056);
    std::fs::remove_dir_all(f.root).unwrap();
    assert!(reply > 0.0 && reply > before.max(after).max(copy));
}

/// Test-only estimate for uncorrelated sources. Measure the power transfer during
/// each solo, then scale it by that source's power during the test interval.
/// The caller supplies the competing microphones; this is not a speaker detector.
fn bleed_power_ratio(
    f: &fixture::RoomFixture,
    target: usize,
    sources: &[(usize, &str)],
    window: (u64, u64),
) -> Option<f32> {
    let interval = |name: &str| {
        let t = f
            .truth
            .iter()
            .find(|t| t.label == name && !t.evaluation_only)?;
        let ms = TICKS_PER_SECOND / 1000;
        Some((t.start / ms, t.end / ms))
    };
    let power =
        |track: usize, (start, end)| fixture::rms_over_ms(&f.audio[track], start, end).powi(2);
    let room = interval("room")?;
    let floor = power(target, room);
    let mut expected = floor;
    for &(source, solo) in sources {
        let reference = interval(solo)?;
        let source_floor = power(source, room);
        let direct = power(source, reference) - source_floor;
        let leaked = power(target, reference) - floor;
        if direct <= 0.0 || leaked <= 0.0 {
            return None;
        }
        expected += (power(source, window) - source_floor).max(0.0) * leaked / direct;
    }
    let ratio = power(target, window) / expected;
    (expected > 0.0 && ratio.is_finite()).then_some(ratio)
}

#[test]
fn quiet_reply_power_controls() {
    let f = fixture::short_reply_session();
    let host = &[(0, "solo0")];
    let before = bleed_power_ratio(&f, 1, host, (3424, 3776)).unwrap();
    let reply = bleed_power_ratio(&f, 1, host, (3808, 4064)).unwrap();
    let after = bleed_power_ratio(&f, 1, host, (4096, 4576)).unwrap();
    let (_, reply_match) = fixture::measure_delay_samples(&f.audio[0], &f.audio[1], 3808, 4064, 96);
    assert_eq!(
        bleed_power_ratio(&f, 1, &[(0, "missing")], (3808, 4064)),
        None
    );
    std::fs::remove_dir_all(f.root).unwrap();
    println!(
        "measured/expected power: before={before:.3} reply={reply:.3} after={after:.3}, delayed match R²={reply_match:.3}"
    );
    assert!(reply > before.max(after));

    // Two voices reaching a silent mic can give a bigger apparent excess than the reply.
    let f = fixture::two_into_third_session();
    let overlap = (4350, 5250);
    let one = bleed_power_ratio(&f, 2, host, overlap).unwrap();
    let both = bleed_power_ratio(&f, 2, &[(0, "solo0"), (1, "solo1")], overlap).unwrap();
    std::fs::remove_dir_all(f.root).unwrap();
    println!("silent third mic: one source={one:.3} both={both:.3}");
    assert!(one > reply && (both - 1.0).abs() < (one - 1.0).abs());
    assert!(both < reply);

    // The old transfer underestimates the louder bleed after the mic moves.
    // A fresh delay search still finds a near-perfect copy of the other mic.
    let f = fixture::moved_mic_session();
    let moved = bleed_power_ratio(&f, 1, &[(0, "solo0_first")], (4550, 5700)).unwrap();
    let (lag, moved_match) =
        fixture::measure_delay_samples(&f.audio[0], &f.audio[1], 4550, 5700, 96);
    std::fs::remove_dir_all(f.root).unwrap();
    println!("moved mic: ratio={moved:.3} delayed match R²={moved_match:.3} lag={lag} samples");
    assert!(moved > reply && moved_match > reply_match);

    // After the direct sound stops, the room can still carry its echo.
    // A simultaneous power estimate alone mistakes that tail for new sound.
    let f = fixture::echo_session();
    let steady = bleed_power_ratio(&f, 1, host, (4250, 5150)).unwrap();
    let tail = bleed_power_ratio(&f, 1, host, (5220, 5480)).unwrap();
    std::fs::remove_dir_all(f.root).unwrap();
    println!("echo: steady={steady:.3} tail={tail:.3}");
    assert!(tail > steady.max(reply));
}
