use rust_app::{
    AutomaticEnvelope, GainFadeSettings, OWNERSHIP_FRAME_TICKS, SourceTimebase, TemporalEvidence,
    TemporalEvidenceGrid, TemporalOwnershipCache, TemporalSettings, TrackId,
};

fn ownership() -> std::sync::Arc<rust_app::TemporalOwnership> {
    ownership_with_offset(0)
}

#[test]
fn zero_fades_and_gap_mute_absence_without_touching_speech() {
    let result = ownership();
    let grid = SourceTimebase::new(48000, 153600).unwrap();
    let envelope = AutomaticEnvelope::from_ownership(
        &result,
        TrackId(1),
        grid,
        GainFadeSettings {
            attenuation: 0.0,
            lead: 0,
            fade_in: 0,
            fade_out: 0,
            minimum_gap: 0,
        },
        None,
    )
    .unwrap();
    assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 42), 0.0);
    assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 30), 1.0);
    assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 85), 0.0);
}
fn ownership_with_offset(offset: usize) -> std::sync::Arc<rust_app::TemporalOwnership> {
    let rows = (0..100)
        .map(|frame| {
            let active = (20 + offset..40 + offset).contains(&frame)
                || (44 + offset..50 + offset).contains(&frame);
            let value = if active { 0.95 } else { 0.01 };
            TemporalEvidence {
                probability: Some(value),
                raw_speech: Some(value),
                assigned_activity: Some(value),
                preservation_reason: None,
            }
        })
        .collect();
    let grid = TemporalEvidenceGrid::new(
        vec![TrackId(1)],
        OWNERSHIP_FRAME_TICKS * 100,
        vec![rows],
        vec![0.01; 100],
    )
    .unwrap();
    TemporalOwnershipCache::default()
        .optimize_evidence(&grid, TemporalSettings::default(), None)
        .unwrap()
}

#[test]
fn default_gap_hold_preserves_brief_absence_between_speech() {
    let result = ownership();
    for rate in [44100, 48000, 96000] {
        let grid = SourceTimebase::new(rate, u64::from(rate) * 32 / 10).unwrap();
        let envelope = AutomaticEnvelope::from_ownership(
            &result,
            TrackId(1),
            grid,
            GainFadeSettings::default(),
            None,
        )
        .unwrap();
        assert_eq!(
            envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 42),
            1.0,
            "a 128 ms bounded gap must be ignored by the default hold"
        );
        assert!(
            envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 85) < 0.2,
            "long absence must still attenuate"
        );
        let short_hold = AutomaticEnvelope::from_ownership(
            &result,
            TrackId(1),
            grid,
            GainFadeSettings {
                minimum_gap: rust_app::TICKS_PER_SECOND / 100,
                ..Default::default()
            },
            None,
        )
        .unwrap();
        assert!(
            short_hold.gain_at_time(OWNERSHIP_FRAME_TICKS * 42) < 0.55,
            "lowering the hold to 10 ms must expose the same 128 ms gap"
        );
        let equal_hold = AutomaticEnvelope::from_ownership(
            &result,
            TrackId(1),
            grid,
            GainFadeSettings {
                minimum_gap: OWNERSHIP_FRAME_TICKS * 4,
                ..Default::default()
            },
            None,
        )
        .unwrap();
        assert!(
            equal_hold.gain_at_time(OWNERSHIP_FRAME_TICKS * 42) < 0.55,
            "a gap exactly the selected duration qualifies for attenuation"
        );
    }
}

#[test]
fn finite_fades_fit_short_absent_gaps_and_preserve_speech_endpoints() {
    let result = ownership();
    let settings = GainFadeSettings {
        attenuation: 0.25,
        lead: 0,
        fade_in: OWNERSHIP_FRAME_TICKS * 4,
        fade_out: OWNERSHIP_FRAME_TICKS * 4,
        minimum_gap: 0,
    };
    let grid = SourceTimebase::new(48000, 153600).unwrap();
    let envelope =
        AutomaticEnvelope::from_ownership(&result, TrackId(1), grid, settings, None).unwrap();
    assert_eq!(envelope.gain_at_time(0), 1.0);
    assert_eq!(envelope.gain_at_time(settings.fade_out), 0.25);
    assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 16), 0.25);
    assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 20), 1.0);
    for frame in (20..40).chain(44..50) {
        assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * frame), 1.0);
    }
    assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 40), 1.0);
    assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 42), 0.25);
    assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 44), 1.0);
    assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 54), 0.25);
    let interior = envelope.gain_at_time(settings.fade_out / 2);
    assert_eq!(interior, 0.625, "S-shaped easing has a symmetric midpoint");
    assert!(
        envelope.segment_count() < 12,
        "representation must scale with edges, not samples"
    );
}

#[test]
fn long_requested_fades_do_not_erase_known_absence() {
    let result = ownership();
    let settings = GainFadeSettings {
        attenuation: 0.1,
        lead: 0,
        fade_in: OWNERSHIP_FRAME_TICKS * 10,
        fade_out: OWNERSHIP_FRAME_TICKS * 35,
        minimum_gap: 0,
    };
    let grid = SourceTimebase::new(48000, 153600).unwrap();
    let envelope =
        AutomaticEnvelope::from_ownership(&result, TrackId(1), grid, settings, None).unwrap();
    let start = OWNERSHIP_FRAME_TICKS * 40;
    let end = OWNERSHIP_FRAME_TICKS * 44;
    let meeting = start + (end - start) * 35 / 45;
    assert_eq!(envelope.gain_at_time(start), 1.0);
    assert_eq!(envelope.gain_at_time(meeting), 0.1);
    assert_eq!(envelope.gain_at_time(end), 1.0);
    assert!(envelope.gain_at_time((start + end) / 2) < 0.5);
    for frame in (20..40).chain(44..50) {
        assert_eq!(envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * frame), 1.0);
    }
}

#[test]
fn full_volume_is_reached_the_chosen_time_before_speech() {
    let result = ownership();
    let settings = GainFadeSettings {
        attenuation: 0.25,
        lead: OWNERSHIP_FRAME_TICKS * 3,
        fade_in: OWNERSHIP_FRAME_TICKS * 4,
        fade_out: OWNERSHIP_FRAME_TICKS * 4,
        minimum_gap: 0,
    };
    let grid = SourceTimebase::new(48000, 153600).unwrap();
    let envelope =
        AutomaticEnvelope::from_ownership(&result, TrackId(1), grid, settings, None).unwrap();
    // Speech starts at frame 20: the fade runs from 13 to 17 and full volume holds from there.
    let frame = |frame: u64| envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * frame);
    assert_eq!((frame(4), frame(13)), (0.25, 0.25));
    assert!(frame(15) > 0.25 && frame(15) < 1.0);
    for full in 17..40 {
        assert_eq!(frame(full), 1.0);
    }
    // The gap from 40 to 44 is shorter than both fades and the lead, so all three shrink alike.
    assert_eq!((frame(40), frame(44)), (1.0, 1.0));
    let gap = OWNERSHIP_FRAME_TICKS * 4;
    let full = OWNERSHIP_FRAME_TICKS * 44 - gap * 3 / 11;
    assert_eq!(envelope.gain_at_time(full + 1), 1.0);
    assert_eq!(
        envelope.gain_at_time(OWNERSHIP_FRAME_TICKS * 40 + gap * 4 / 11),
        0.25
    );
}

fn project() -> (std::path::PathBuf, rust_app::Project) {
    project_at_stamp(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    )
}

fn project_at_stamp(stamp: u128) -> (std::path::PathBuf, rust_app::Project) {
    static NEXT_PROJECT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "envelopes-{}-{}-{}",
        std::process::id(),
        stamp,
        NEXT_PROJECT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("mono.wav");
    let mut writer =
        bwavfile::WaveWriter::create(&path, bwavfile::WaveFmt::new_pcm_mono(48000, 16))
            .unwrap()
            .audio_frame_writer()
            .unwrap();
    writer.write_frames(&vec![0_i16; 153600]).unwrap();
    writer.end().unwrap();
    let mut project =
        rust_app::Project::create(root.join("project.cleanslate"), vec![path]).unwrap();
    project.set_supplied_alignment(true).unwrap();
    (root, project)
}

#[test]
fn parallel_fixtures_keep_sources_independent_when_the_clock_repeats() {
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| project_at_stamp(0));
        let second = scope.spawn(|| project_at_stamp(0));
        (first.join().unwrap(), second.join().unwrap())
    });
    assert_ne!(first.0, second.0);
    std::fs::remove_dir_all(first.0).unwrap();
    rust_app::SourceMetadata::read(&second.1.sources[0].path).unwrap();
    std::fs::remove_dir_all(second.0).unwrap();
}

#[test]
fn live_gap_setting_persists_and_human_absence_remains_authoritative() {
    let (root, mut project) = project();
    let seed = ownership();
    let rows = (0..100)
        .map(|frame| {
            seed.evidence()
                .evidence_at(frame * OWNERSHIP_FRAME_TICKS)
                .unwrap()[0]
                .clone()
        })
        .collect();
    let grid = TemporalEvidenceGrid::new(
        vec![project.sources[0].track_id],
        seed.duration,
        vec![rows],
        vec![0.01; 100],
    )
    .unwrap();
    let current = TemporalOwnershipCache::default()
        .optimize_project_evidence(
            &project,
            &grid,
            TemporalSettings {
                preserved_gap_frames: 0,
                ..Default::default()
            },
            None,
        )
        .unwrap();
    let mut cache = rust_app::EffectiveEnvelopeCache::default();
    let before = cache
        .update(
            &project,
            &current,
            rust_app::project_fade_settings(&project).unwrap(),
            None,
            None,
        )
        .unwrap();
    let middle = OWNERSHIP_FRAME_TICKS * 42;
    assert_eq!(before.envelopes[0].gain_at_time(middle), 1.0);
    project
        .set_parameters(rust_app::AutomixParameters {
            minimum_gap_ms: 10.0,
            ..project.parameters()
        })
        .unwrap();
    let after = cache
        .update(
            &project,
            &current,
            rust_app::project_fade_settings(&project).unwrap(),
            None,
            None,
        )
        .unwrap();
    assert!(after.envelopes[0].gain_at_time(middle) < 0.55);
    assert_ne!(before.cache_key, after.cache_key);
    assert!(
        after.analysis_current,
        "gain hold changes must not require training again"
    );
    assert_eq!(
        rust_app::Project::open(project.path())
            .unwrap()
            .parameters()
            .minimum_gap_ms,
        10.0
    );
    for invalid in [-1.0, 60001.0, f32::NAN] {
        assert!(
            project
                .set_parameters(rust_app::AutomixParameters {
                    minimum_gap_ms: invalid,
                    ..project.parameters()
                })
                .is_err()
        );
    }
    project
        .set_parameters(rust_app::AutomixParameters {
            minimum_gap_ms: 5000.0,
            ..project.parameters()
        })
        .unwrap();
    let range =
        rust_app::TimeRange::new(OWNERSHIP_FRAME_TICKS * 40, OWNERSHIP_FRAME_TICKS * 48).unwrap();
    project
        .replace_reference_labels(vec![rust_app::ReferenceLabel {
            id: 1,
            range,
            active_speakers: vec![],
            reference_track: None,
            sources: vec![rust_app::SourceBinding {
                track: project.sources[0].track_id,
                fingerprint: project.sources[0].fingerprint.clone(),
            }],
        }])
        .unwrap();
    let truth = TemporalOwnershipCache::default()
        .optimize_project_evidence(
            &project,
            &grid,
            TemporalSettings {
                preserved_gap_frames: 0,
                ..Default::default()
            },
            None,
        )
        .unwrap();
    let labeled = cache
        .update(
            &project,
            &truth,
            rust_app::project_fade_settings(&project).unwrap(),
            None,
            None,
        )
        .unwrap();
    let unheld = cache
        .update(
            &project,
            &truth,
            GainFadeSettings {
                minimum_gap: rust_app::TICKS_PER_SECOND / 100,
                ..rust_app::project_fade_settings(&project).unwrap()
            },
            None,
            None,
        )
        .unwrap();
    for frame in 0..100 {
        let time = OWNERSHIP_FRAME_TICKS * frame;
        assert_eq!(
            labeled.envelopes[0].gain_at_time(time),
            unheld.envelopes[0].gain_at_time(time),
            "human room tone must have the same envelope with a 5 second hold as with 10 ms"
        );
    }
    assert!(
        labeled.envelopes[0].gain_at_time(OWNERSHIP_FRAME_TICKS * 47) < 0.2,
        "the room-tone gap must still reach substantial attenuation inside its fitted fades"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn source_grid_rounding_preserves_every_boundary_sample_including_arbitrary_rates() {
    let ownership = ownership_with_offset(1);
    let settings = GainFadeSettings {
        attenuation: 0.125,
        lead: 0,
        fade_in: OWNERSHIP_FRAME_TICKS * 4,
        fade_out: OWNERSHIP_FRAME_TICKS * 4,
        minimum_gap: 0,
    };
    for rate in [44100, 48000, 96000, 47999] {
        let grid = SourceTimebase::new(rate, u64::from(rate) * 32 / 10).unwrap();
        let auto = AutomaticEnvelope::from_ownership(&ownership, TrackId(1), grid, settings, None)
            .unwrap();
        for (start, end) in [(21, 41), (45, 51)] {
            let range = rust_app::TimeRange::new(
                OWNERSHIP_FRAME_TICKS * start,
                OWNERSHIP_FRAME_TICKS * end,
            )
            .unwrap()
            .native_frames(grid)
            .unwrap();
            for sample in range {
                assert_eq!(
                    auto.gain_at_time(
                        grid.time_at_frame(sample as u64, rust_app::Rounding::Floor)
                            .unwrap()
                    ),
                    1.0,
                    "rate {rate}, native sample {sample}"
                );
            }
        }
        assert_eq!(auto.gain_at_time(grid.duration().unwrap()), 1.0);
    }
    assert!(
        AutomaticEnvelope::from_ownership(
            &ownership,
            TrackId(1),
            SourceTimebase::new(48000, 153600).unwrap(),
            GainFadeSettings {
                lead: 0,
                fade_in: 0,
                ..settings
            },
            None
        )
        .is_ok()
    );
}

#[test]
fn automatic_envelopes_have_exact_bounds_and_evaluate_the_same_after_reload() {
    let (root, project) = project();
    let seed = ownership();
    let rows = (0..100)
        .map(|i| {
            seed.evidence()
                .evidence_at(i * OWNERSHIP_FRAME_TICKS)
                .unwrap()[0]
                .clone()
        })
        .collect();
    let grid = TemporalEvidenceGrid::new(
        vec![project.sources[0].track_id],
        seed.duration,
        vec![rows],
        vec![0.01; 100],
    )
    .unwrap();
    let current = TemporalOwnershipCache::default()
        .optimize_project_evidence(&project, &grid, TemporalSettings::default(), None)
        .unwrap();
    let settings = GainFadeSettings {
        attenuation: 0.125,
        lead: 0,
        fade_in: OWNERSHIP_FRAME_TICKS,
        fade_out: OWNERSHIP_FRAME_TICKS,
        minimum_gap: 0,
    };
    let effective = rust_app::EffectiveEnvelopeCache::default()
        .update(&project, &current, settings, None, None)
        .unwrap();
    let envelope = &effective.envelopes[0];
    let reopened = rust_app::Project::open(project.path()).unwrap();
    let restored = rust_app::EffectiveEnvelopeCache::default()
        .update(&reopened, &current, settings, None, None)
        .unwrap();
    assert_eq!(restored.cache_key, effective.cache_key);
    let mut cursor = rust_app::GainCursor::default();
    for frame in (0..153600).step_by(77).chain(100..1000) {
        assert_eq!(
            restored.envelopes[0].gain_at(frame),
            envelope.gain_at(frame)
        );
        assert_eq!(
            envelope.gain_at_sequential(frame, &mut cursor),
            envelope.gain_at(frame)
        );
    }
    for (start, end) in [
        (0, 5000),
        (24575, 30721),
        (82943, 92161),
        (92159, 104449),
        (104448, 110000),
    ] {
        let expected = (start..end)
            .map(|sample| envelope.gain_at(sample))
            .fold((1.0_f32, 0.0_f32), |(lo, hi), g| (lo.min(g), hi.max(g)));
        assert_eq!(envelope.gain_bounds(start, end).unwrap(), expected);
        assert_eq!(
            envelope.gain_bounds_bounded(start, end, usize::MAX),
            rust_app::BoundedGainBounds::Bounds(expected.0, expected.1),
            "bounded queries preserve exact extrema"
        );
    }
    assert_eq!(
        envelope.gain_bounds_bounded(0, 153600, 0),
        rust_app::BoundedGainBounds::TooDense,
        "a zero edge budget refuses a dense effective envelope"
    );
    assert_eq!(
        envelope.gain_bounds_bounded(153600, usize::MAX, 0),
        rust_app::BoundedGainBounds::Empty,
        "source clipping takes precedence over density"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn cancelled_jobs_do_not_install_and_changed_sources_require_explicit_rebind() {
    use std::sync::{Arc, atomic::AtomicBool};
    let (root, project) = project();
    let seed = ownership();
    let rows = (0..100)
        .map(|i| {
            seed.evidence()
                .evidence_at(i * OWNERSHIP_FRAME_TICKS)
                .unwrap()[0]
                .clone()
        })
        .collect();
    let grid = TemporalEvidenceGrid::new(
        vec![project.sources[0].track_id],
        seed.duration,
        vec![rows],
        vec![0.01; 100],
    )
    .unwrap();
    let current = TemporalOwnershipCache::default()
        .optimize_project_evidence(&project, &grid, TemporalSettings::default(), None)
        .unwrap();
    let settings = GainFadeSettings {
        attenuation: 0.25,
        lead: 0,
        fade_in: OWNERSHIP_FRAME_TICKS * 4,
        fade_out: OWNERSHIP_FRAME_TICKS * 4,
        minimum_gap: 0,
    };
    let mut cache = rust_app::EffectiveEnvelopeCache::default();
    let accepted = cache
        .update(&project, &current, settings, None, None)
        .unwrap();
    assert!(
        cache
            .update(
                &project,
                &current,
                GainFadeSettings {
                    attenuation: 0.125,
                    ..settings
                },
                None,
                Some(&AtomicBool::new(true))
            )
            .is_err()
    );
    assert!(Arc::ptr_eq(cache.last_completed().unwrap(), &accepted));
    assert_eq!(cache.automatic_builds(), 1);
    let path = project.sources[0].path.clone();
    let track = project.sources[0].track_id;
    let mut writer =
        bwavfile::WaveWriter::create(&path, bwavfile::WaveFmt::new_pcm_mono(48000, 16))
            .unwrap()
            .audio_frame_writer()
            .unwrap();
    writer.write_frames(&vec![100_i16; 153600]).unwrap();
    writer.end().unwrap();
    assert!(
        cache
            .update(&project, &current, settings, None, None)
            .is_err()
    );
    assert!(Arc::ptr_eq(cache.last_completed().unwrap(), &accepted));
    let mut reopened = rust_app::Project::open(project.path()).unwrap();
    reopened.relink(0, path).unwrap();
    assert_eq!(reopened.pending_source_reviews(), &[track]);
    assert!(
        cache
            .update(&reopened, &current, settings, None, None)
            .is_err()
    );
    reopened.review_and_rebind_source(track).unwrap();
    reopened.set_supplied_alignment(true).unwrap();
    assert!(
        cache
            .update(&reopened, &current, settings, None, None)
            .is_err(),
        "reviewed sources cannot authorize old automatic analysis on changed audio"
    );
    let fresh = TemporalOwnershipCache::default()
        .optimize_project_evidence(&reopened, &grid, TemporalSettings::default(), None)
        .unwrap();
    let rebuilt = cache
        .update(&reopened, &fresh, settings, None, None)
        .unwrap();
    assert!(rebuilt.analysis_current);
    std::fs::remove_dir_all(root).unwrap();
}
