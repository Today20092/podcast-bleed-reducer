use rust_app::{EditorAnalysisIdentity, Project, TICKS_PER_SECOND, TimeRange};
#[path = "common/supervised_fixture.rs"]
mod fixture;

#[test]
fn analysis_rechecks_source_bytes_even_when_the_stamp_is_unchanged() {
    use std::sync::atomic::{AtomicBool, AtomicU8};
    let (root, project, _) = fixture::session();
    let path = &project.source_paths()[0];
    let stamp = rust_app::SourceStamp::read(path).unwrap();
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let result = worker.analyze_with_feedback(
        &project,
        &root.join("copies"),
        &AtomicU8::new(0),
        &AtomicBool::new(false),
        &|message| {
            if message == "Checking whole-recording speaker activity" {
                let modified = std::fs::metadata(path).unwrap().modified().unwrap();
                let mut bytes = std::fs::read(path).unwrap();
                bytes[1024] ^= 1;
                std::fs::write(path, bytes).unwrap();
                std::fs::File::options()
                    .write(true)
                    .open(path)
                    .unwrap()
                    .set_modified(modified)
                    .unwrap();
                assert_eq!(rust_app::SourceStamp::read(path).unwrap(), stamp);
            }
        },
    );
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("Source audio changed")
    );
    assert!(worker.last_completed().is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn analysis_feedback_reaches_inside_preparation_and_speech_detection() {
    use std::sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
    };
    let (root, project, _) = fixture::session();
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let progress = AtomicU8::new(0);
    let cancel = AtomicBool::new(false);
    let messages = Mutex::new(Vec::<String>::new());
    let feedback = |message: &str| messages.lock().unwrap().push(message.into());
    let first = worker
        .analyze_with_feedback(
            &project,
            &root.join("feedback-copies"),
            &progress,
            &cancel,
            &feedback,
        )
        .unwrap();
    let observed = messages.lock().unwrap();
    for stage in [
        "Checking source audio integrity",
        "2 tracks · decoded 00:",
        "Detecting speech · 2 tracks · 00:",
        "Learning speaker activity",
        "Applying learned speaker activity",
        "Checking whole-recording speaker activity",
        "Building the gain preview",
    ] {
        assert!(
            observed.iter().any(|message| message.contains(stage)),
            "Missing {stage}: {observed:?}"
        );
    }
    drop(observed);
    messages.lock().unwrap().clear();
    let stats = worker.stats();
    let warm = worker
        .analyze_with_feedback(
            &project,
            &root.join("feedback-copies"),
            &progress,
            &cancel,
            &feedback,
        )
        .unwrap();
    assert_eq!(worker.stats(), stats);
    assert_eq!(first.ownership.cache_key, warm.ownership.cache_key);
    assert!(
        !messages
            .lock()
            .unwrap()
            .iter()
            .any(|message| message.contains("decoded") || message.starts_with("Detecting speech"))
    );
    let cancelled = worker.analyze_with_feedback(
        &project,
        &root.join("cancelled-copies"),
        &progress,
        &cancel,
        &|message| {
            if message.contains("decoded") {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(
        cancelled
            .unwrap_err()
            .to_string()
            .to_lowercase()
            .contains("cancel")
    );
    assert!(std::sync::Arc::ptr_eq(
        worker.last_completed().unwrap(),
        &warm
    ));
    assert!(
        !root
            .join("cancelled-copies")
            .read_dir()
            .unwrap()
            .any(|entry| entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp"))
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn acoustic_analysis_trains_every_track_and_applies_beyond_reference_ranges() {
    let (root, mut project, audio) = fixture::session_gain(0.0);
    let mut parameters = project.parameters();
    parameters.close_ms = 50.0;
    project.set_parameters(parameters).unwrap();
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let progress = std::sync::atomic::AtomicU8::new(0);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let result = worker
        .analyze_acoustic_evidence(&project, &audio, &progress, &cancel)
        .unwrap();
    assert_eq!(
        result.ownership.models.as_ref().unwrap().models.len(),
        project.sources.len()
    );
    let probe = TICKS_PER_SECOND * 31 / 10;
    assert!(
        project
            .reference_labels()
            .iter()
            .all(|label| !(label.range.start <= probe && probe < label.range.end))
    );
    assert_eq!(
        result.temporal.states_at(probe).unwrap()[1],
        rust_app::TemporalTrackState::Absent
    );
    assert_eq!(
        result.temporal.states_at(probe).unwrap()[0],
        rust_app::TemporalTrackState::Owned
    );
    let stats = worker.stats();
    let repeated = worker
        .analyze_acoustic_evidence(&project, &audio, &progress, &cancel)
        .unwrap();
    assert_eq!(worker.stats(), stats);
    assert_eq!(repeated.ownership.cache_key, result.ownership.cache_key);
    let mut envelopes = rust_app::EffectiveEnvelopeCache::default();
    let effective = result.install(&mut project, &mut envelopes, None).unwrap();
    assert_eq!(effective.envelopes[0].gain_at_time(probe), 1.0);
    assert!(effective.envelopes[1].gain_at_time(probe) < 0.5);
    let identity = rust_app::EditorAnalysisIdentity::capture(&project).unwrap();
    project.set_supplied_alignment(false).unwrap();
    assert!(!identity.matches(&project));
    assert!(result.install(&mut project, &mut envelopes, None).is_err());
    project.save().unwrap();
    assert!(
        rust_app::Project::open(project.path())
            .unwrap()
            .require_alignment()
            .is_err()
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn acoustic_analysis_preserves_explicit_quiet_overlap_and_rejects_canceled_install() {
    let (root, mut project, audio) = fixture::session_gain(0.03);
    let range = TimeRange::new(TICKS_PER_SECOND * 33 / 10, TICKS_PER_SECOND * 36 / 10).unwrap();
    project
        .add_reference_label(
            range,
            project.sources.iter().map(|s| s.speaker_id).collect(),
            &[],
        )
        .unwrap();
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let progress = std::sync::atomic::AtomicU8::new(0);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let result = worker
        .analyze_acoustic_evidence(&project, &audio, &progress, &cancel)
        .unwrap();
    let mut cache = rust_app::EffectiveEnvelopeCache::default();
    let effective = result.install(&mut project, &mut cache, None).unwrap();
    for time in [range.start, TICKS_PER_SECOND * 7 / 2, range.end - 1] {
        assert!(
            effective
                .envelopes
                .iter()
                .all(|envelope| envelope.gain_at_time(time) == 1.0)
        );
    }
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(
        worker
            .analyze_acoustic_evidence(&project, &audio, &progress, &cancel)
            .is_err()
    );
    assert!(std::sync::Arc::ptr_eq(
        worker.last_completed().unwrap(),
        &result
    ));
    assert!(
        result
            .install(&mut project, &mut cache, Some(&cancel))
            .is_err()
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn completed_job_wakes_long_cancellation_timer_without_claiming_a_cancel() {
    let (root, project, audio) = fixture::session();
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let progress = std::sync::atomic::AtomicU8::new(95);
    let (result, timing) = rust_app::measure_editor_cancellation(
        &progress,
        55,
        std::time::Duration::from_secs(600),
        |cancel| worker.analyze_acoustic_evidence(&project, &audio, &progress, cancel),
    )
    .unwrap();
    assert!(result.is_ok());
    assert!(!timing.cancelled);
    assert!(!timing.job_active_at_request);
    assert!(timing.requested_progress.is_none());
    assert!(timing.return_after_request_ms.is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn timed_public_job_cancellation_retains_previous_completed_analysis() {
    let (root, mut project, audio) = fixture::session_at_rates([96000, 96000]);
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let progress = std::sync::atomic::AtomicU8::new(0);
    let previous = worker
        .analyze_acoustic_evidence(
            &project,
            &audio,
            &progress,
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
    project
        .add_reference_label(
            TimeRange::new(TICKS_PER_SECOND * 33 / 10, TICKS_PER_SECOND * 36 / 10).unwrap(),
            project.sources.iter().map(|s| s.speaker_id).collect(),
            &[],
        )
        .unwrap();
    progress.store(0, std::sync::atomic::Ordering::Relaxed);
    let (result, timing) = rust_app::measure_editor_cancellation(
        &progress,
        55,
        std::time::Duration::from_millis(1),
        |cancel| {
            // This short recording can finish before a timed request, so wait for the request.
            progress.store(55, std::sync::atomic::Ordering::Relaxed);
            while !cancel.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::yield_now();
            }
            worker.analyze_acoustic_evidence(&project, &audio, &progress, cancel)
        },
    )
    .unwrap();
    assert!(result.is_err());
    assert!(timing.cancelled);
    assert!(timing.requested_progress.is_some_and(|p| p >= 55));
    assert!(
        timing
            .return_after_request_ms
            .is_some_and(|ms| ms.is_finite() && ms >= 0.0)
    );
    assert!(std::sync::Arc::ptr_eq(
        worker.last_completed().unwrap(),
        &previous
    ));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn analysis_stage_measurements_describe_the_shared_completed_worker() {
    let (root, project, audio) = fixture::session();
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let result = worker
        .analyze_acoustic_evidence(
            &project,
            &audio,
            &std::sync::atomic::AtomicU8::new(0),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
    let stages = serde_json::to_value(&result.timings).unwrap();
    for value in stages.as_object().unwrap().values() {
        assert!(value.as_f64().is_some_and(|ms| ms.is_finite() && ms >= 0.0));
    }
    assert!(result.timings.ownership_ms > 0.0);
    assert!(result.timings.temporal_ms > 0.0);
    assert!(result.timings.overview_ms > 0.0);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn supervised_review_correction_batch_analysis_and_save_share_one_pipeline() {
    let (root, mut project, audio) = fixture::session();
    let progress = std::sync::atomic::AtomicU8::new(0);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let first = worker
        .analyze_acoustic_evidence(&project, &audio, &progress, &cancel)
        .unwrap();
    let mut cache = rust_app::EffectiveEnvelopeCache::default();
    let prior = first.install(&mut project, &mut cache, None).unwrap();
    assert!(first.temporal.warnings.is_empty());
    let mut review_temporal = (*first.temporal).clone();
    review_temporal.warnings.push(rust_app::TemporalWarning {
        start: TICKS_PER_SECOND * 3,
        end: TICKS_PER_SECOND * 13 / 4,
        tracks: vec![project.sources[0].track_id],
        reason: "Synthetic navigation warning".into(),
    });
    let mut review = rust_app::legacy::ReviewWorkspace::from_ownership(&review_temporal);
    assert!(!review.warnings.is_empty());
    review.set_comparison(rust_app::legacy::Comparison::Processed);
    review.select_warning(0);
    assert_eq!(review.playhead(), review.warnings[0].start);
    assert!(!review.highlighted_tracks().is_empty());
    assert_eq!(review.comparison(), rust_app::legacy::Comparison::Processed);
    project
        .set_review_state(
            review.selected_key().unwrap(),
            rust_app::ReviewState::Reviewed,
        )
        .unwrap();
    let before = worker.stats();
    project
        .add_reference_label(
            TimeRange::new(TICKS_PER_SECOND * 3, TICKS_PER_SECOND * 13 / 4).unwrap(),
            project
                .sources
                .iter()
                .map(|source| source.speaker_id)
                .collect(),
            &[],
        )
        .unwrap();
    project
        .add_reference_label(
            TimeRange::new(TICKS_PER_SECOND * 7 / 2, TICKS_PER_SECOND * 15 / 4).unwrap(),
            project
                .sources
                .iter()
                .map(|source| source.speaker_id)
                .collect(),
            &[],
        )
        .unwrap();
    assert_eq!(
        worker.stats().model_fits,
        before.model_fits,
        "Label batches never automatically run inference"
    );
    assert!(matches!(
        project.result(),
        rust_app::ResultState::Stale { .. }
    ));
    assert!(std::sync::Arc::ptr_eq(
        &prior,
        cache.last_completed().unwrap()
    ));
    let next = worker
        .analyze_acoustic_evidence(&project, &audio, &progress, &cancel)
        .unwrap();
    assert_eq!(
        worker.stats().fixed_vad_preparations,
        before.fixed_vad_preparations
    );
    let current = next.install(&mut project, &mut cache, None).unwrap();
    let stats = worker.stats();
    let edited = next
        .evaluate(&project, project.parameters(), &mut cache, None)
        .unwrap();
    let preview = next.preview(&project, &edited);
    for mode in [
        rust_app::AuditionMode::Original,
        rust_app::AuditionMode::Processed,
        rust_app::AuditionMode::Removed,
    ] {
        assert!(rust_app::editor_audition_envelopes(&project, Some(&preview), mode).is_ok());
    }
    project.save().unwrap();
    let loaded = Project::open(project.path()).unwrap();
    assert_eq!(loaded.reference_labels(), project.reference_labels());
    assert_eq!(worker.stats().probability_passes, stats.probability_passes);
    assert!(current.analysis_current);
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(
        worker
            .analyze_acoustic_evidence(&project, &audio, &progress, &cancel)
            .is_err()
    );
    assert!(std::sync::Arc::ptr_eq(
        worker.last_completed().unwrap(),
        &next
    ));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "creates an editable local project from the owner-authorized synchronized files"]
fn prepare_owner_recording_without_inventing_reference_truth() {
    let root = std::path::Path::new(
        r"C:\Users\User\Documents\Codex\2026-08-14\podcast-automix-rust-gui\test-audio",
    );
    let destination = root.join("261005-supervised.cleanslate");
    assert!(!destination.exists(), "Keep any existing owner edits");
    let mut project = Project::create(
        &destination,
        (1..=3)
            .map(|i| root.join(format!("261005-channel-{i}.wav")))
            .collect(),
    )
    .unwrap();
    project.set_supplied_alignment(true).unwrap();
    assert!(project.reference_labels().is_empty());
    project.save().unwrap();
    eprintln!(
        "Prepared owner project: {}. Original playback is ready; solo and room references remain for the owner.",
        destination.display()
    );
}

#[test]
fn two_hour_overview_retains_brief_activity_and_bounds_visible_work() {
    let duration = TICKS_PER_SECOND * 7200;
    let frames = duration.div_ceil(rust_app::OWNERSHIP_FRAME_TICKS) as usize;
    let rows = (0..frames)
        .map(|i| rust_app::TemporalEvidence {
            probability: Some(if i == frames / 2 { 0.95 } else { 0.01 }),
            raw_speech: Some(if i == frames / 2 { 0.95 } else { 0.01 }),
            assigned_activity: Some(if i == frames / 2 { 0.95 } else { 0.01 }),
            preservation_reason: None,
        })
        .collect();
    let grid = rust_app::TemporalEvidenceGrid::new(
        vec![rust_app::TrackId(1)],
        duration,
        vec![rows],
        vec![0.01; frames],
    )
    .unwrap();
    let temporal = rust_app::TemporalOwnershipCache::default()
        .optimize_evidence(&grid, rust_app::TemporalSettings::default(), None)
        .unwrap();
    let overview = rust_app::OwnershipOverview::new(&temporal).unwrap();
    let viewport = rust_app::timeline::TimelineViewport::new(duration);
    let bands = overview.visible_bands(0, &viewport, 1000.0);
    assert!(bands.len() <= 1000);
    assert!(
        bands
            .iter()
            .any(|band| band.state == rust_app::OverviewState::MixedOrUncertain),
        "A brief utterance must remain visible inside an overview pixel"
    );
    let interaction = std::time::Instant::now();
    for rate in [44100, 48000, 96000, 47999] {
        let envelope =
            rust_app::GainEnvelope::constant_at_rate(7200 * rate as usize, rate, 0.25).unwrap();
        let mut navigated = viewport.clone();
        navigated.zoom_at(500.0, 1000.0, 5.0);
        navigated.pan_by_pixels(-100.0, 1000.0);
        for _ in 0..25 {
            assert!(rust_app::visible_gain_buckets(&navigated, 1000.0, &envelope).len() <= 1000);
            assert!(overview.visible_bands(0, &navigated, 1000.0).len() <= 1000);
        }
    }
    eprintln!(
        "Two-hour mixed-rate visible interaction kernels (100 gain/overview queries plus navigation): {:?}",
        interaction.elapsed()
    );
}

#[test]
fn supervised_completion_composes_latest_edits_and_rejects_obsolete_or_failed_installation() {
    let (root, mut project, audio) = fixture::session();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let progress = std::sync::atomic::AtomicU8::new(0);
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let completed = worker
        .analyze_acoustic_evidence(&project, &audio, &progress, &cancel)
        .unwrap();
    let before = worker.stats();
    let mut cache = rust_app::EffectiveEnvelopeCache::default();
    let accepted = completed.install(&mut project, &mut cache, None).unwrap();
    assert!(matches!(
        project.result(),
        rust_app::ResultState::Current { .. }
    ));
    assert!(
        project
            .analysis_recipe()
            .unwrap()
            .feature_recipe
            .starts_with(rust_app::EDITOR_ANALYSIS_RECIPE)
    );
    assert_eq!(worker.stats().probability_passes, before.probability_passes);
    assert_eq!(worker.stats().model_fits, before.model_fits);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let locked = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(project.path())
            .unwrap();
        assert!(completed.install(&mut project, &mut cache, None).is_err());
        assert!(std::sync::Arc::ptr_eq(
            cache.last_completed().unwrap(),
            &accepted
        ));
        drop(locked);
    }
    project
        .add_reference_label(
            TimeRange::new(TICKS_PER_SECOND * 7 / 2, TICKS_PER_SECOND * 15 / 4).unwrap(),
            project.sources.iter().map(|s| s.speaker_id).collect(),
            &[],
        )
        .unwrap();
    assert!(completed.install(&mut project, &mut cache, None).is_err());
    assert!(std::sync::Arc::ptr_eq(
        cache.last_completed().unwrap(),
        &accepted
    ));
    assert!(matches!(
        project.result(),
        rust_app::ResultState::Stale { .. }
    ));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn analysis_commit_identity_ignores_gain_but_rejects_new_truth_and_alignment() {
    let directory =
        std::env::temp_dir().join(format!("cleanslate-editor-identity-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("source.wav");
    let data_bytes = 48000_u32 * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&48000_u32.to_le_bytes());
    bytes.extend_from_slice(&96000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_bytes.to_le_bytes());
    bytes.resize(bytes.len() + data_bytes as usize, 0);
    std::fs::write(&source, bytes).unwrap();
    let mut project = Project::create(directory.join("session.cleanslate"), vec![source]).unwrap();
    assert!(project.require_alignment().is_err());
    let early_original =
        rust_app::editor_audition_envelopes(&project, None, rust_app::AuditionMode::Original)
            .expect("Original playback needs neither timing confirmation nor references");
    assert_eq!(early_original[0].gain_at(47999), 1.0);
    assert!(
        project.require_alignment().is_err(),
        "Audition must not declare synchronization"
    );
    project.set_supplied_alignment(true).unwrap();
    let original = rust_app::original_envelopes(&project).unwrap();
    assert_eq!(original[0].sample_rate(), 48000);
    assert_eq!(original[0].sample_count(), 48000);
    assert_eq!(original[0].gain_at(47999), 1.0);
    let preview = rust_app::AnalysisPreview {
        stems: project.source_paths(),
        envelopes: [rust_app::GainEnvelope::constant_at_rate(48000, 48000, 0.25).unwrap()].into(),
        parameters: project.parameters(),
    };
    for mode in [
        rust_app::AuditionMode::Original,
        rust_app::AuditionMode::Processed,
        rust_app::AuditionMode::Removed,
    ] {
        let behind_mode =
            rust_app::editor_audition_envelopes(&project, Some(&preview), mode).unwrap();
        assert_eq!(
            behind_mode[0].gain_at(24000),
            0.25,
            "Comparison mode must retain the same effective curve"
        );
    }
    assert!(
        rust_app::editor_audition_envelopes(&project, None, rust_app::AuditionMode::Processed)
            .is_err()
    );
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let progress = std::sync::atomic::AtomicU8::new(0);
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let error = worker
        .analyze(&project, &directory.join("cache"), &progress, &cancel)
        .unwrap_err();
    assert!(error.to_string().contains("examples need fixing"));
    assert!(worker.last_completed().is_none());
    let snapshot = EditorAnalysisIdentity::capture(&project).unwrap();
    assert!(snapshot.matches(&project));
    let mut parameters = project.parameters();
    parameters.attenuation_db = -12.0;
    project.set_parameters(parameters).unwrap();
    assert!(
        snapshot.matches(&project),
        "Gain changes compose with completed analysis"
    );
    project
        .add_reference_label(
            TimeRange::new(0, TICKS_PER_SECOND / 4).unwrap(),
            vec![],
            &[],
        )
        .unwrap();
    assert!(
        !snapshot.matches(&project),
        "A delayed result cannot overwrite new human truth"
    );
    let snapshot = EditorAnalysisIdentity::capture(&project).unwrap();
    project.set_supplied_alignment(false).unwrap();
    assert!(
        !snapshot.matches(&project),
        "Withdrawing alignment blocks installation"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn background_preparation_without_labels_warms_analyze_and_cancels_cleanly() {
    use std::sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
    };
    let (root, project, _) = fixture::session();
    let mut unlabeled = project.clone();
    for id in unlabeled
        .reference_labels()
        .iter()
        .map(|label| label.id)
        .collect::<Vec<_>>()
    {
        unlabeled.remove_reference_label(id).unwrap();
    }
    let mut worker = rust_app::EditorAnalysisWorker::default();
    let cancel = AtomicBool::new(false);
    let cache = root.join("prepared-copies");

    // Cancelled preparation installs nothing.
    let cancelled = worker.prepare_fixed_evidence(&unlabeled, &cache, &cancel, &|message| {
        if message.starts_with("Detecting speech") {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(
        cancelled
            .unwrap_err()
            .to_string()
            .to_lowercase()
            .contains("cancel")
    );
    assert_eq!(worker.stats(), rust_app::OwnershipCacheStats::default());

    // Fixed evidence needs no examples, and Analyze then reuses all of it.
    cancel.store(false, Ordering::Relaxed);
    worker
        .prepare_fixed_evidence(&unlabeled, &cache, &cancel, &|_| {})
        .unwrap();
    let prepared = worker.stats();
    assert_eq!(prepared.fixed_vad_preparations, 1);
    assert_eq!(prepared.fixed_acoustic_preparations, 1);
    assert_eq!(prepared.model_fits, 0);
    let messages = Mutex::new(Vec::<String>::new());
    worker
        .analyze_with_feedback(&project, &cache, &AtomicU8::new(0), &cancel, &|message| {
            messages.lock().unwrap().push(message.into())
        })
        .unwrap();
    let analyzed = worker.stats();
    assert_eq!(analyzed.fixed_vad_preparations, 1);
    assert_eq!(analyzed.fixed_acoustic_preparations, 1);
    assert_eq!(analyzed.model_fits, 2);
    let messages = messages.into_inner().unwrap();
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("decoded") || message.starts_with("Detecting speech")),
        "{messages:?}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

/// Analyze wait with and without background preparation, on the synthetic session of
/// VERIFICATION.md: two aligned 48 kHz tracks with 15 % bleed, speakers at 0–4 s and 5–9 s of
/// every 10 s. `CLEANSLATE_PREPARED_SECONDS` sets the length (default 120 s).
#[test]
#[ignore = "timing measurement; run alone with --nocapture"]
fn measure_analyze_wait_with_background_preparation() {
    use std::sync::atomic::{AtomicBool, AtomicU8};
    let seconds: usize =
        std::env::var("CLEANSLATE_PREPARED_SECONDS").map_or(120, |value| value.parse().unwrap());
    let root = std::env::temp_dir().join(format!("cleanslate-prepared-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let rate = 48_000_u32;
    let mut state = [1_u32, 2];
    let mut noise = |track: usize| {
        state[track] = state[track]
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (state[track] >> 8) as f32 / 16_777_216.0 - 0.5
    };
    let frames = seconds * rate as usize;
    let mut tracks = [Vec::with_capacity(frames), Vec::with_capacity(frames)];
    for frame in 0..frames {
        let phase = (frame / rate as usize) % 10;
        let a = noise(0) * 0.3 * f32::from(u8::from(phase < 4));
        let b = noise(1) * 0.3 * f32::from(u8::from((5..9).contains(&phase)));
        tracks[0].push(a + 0.15 * b + 0.0003 * noise(0));
        tracks[1].push(b + 0.15 * a + 0.0003 * noise(1));
    }
    let mut paths = vec![];
    for (track, samples) in tracks.iter().enumerate() {
        let path = root.join(format!("speaker-{}.wav", track + 1));
        let mut format = bwavfile::WaveFmt::new_pcm_mono(rate, 32);
        format.tag = 3;
        let mut writer = bwavfile::WaveWriter::create(&path, format)
            .unwrap()
            .audio_frame_writer()
            .unwrap();
        writer.write_frames(samples).unwrap();
        writer.end().unwrap();
        paths.push(path);
    }
    let mut project = Project::create(root.join("project.cleanslate"), paths).unwrap();
    project.set_supplied_alignment(true).unwrap();
    let at = |s: f64| (s * TICKS_PER_SECOND as f64) as u64;
    for (start, end, speaker) in [
        (0.25, 3.75, Some(0)),
        (5.25, 8.75, Some(1)),
        (4.25, 4.75, None),
    ] {
        let speakers = speaker.map_or(vec![], |track: usize| {
            vec![project.sources[track].speaker_id]
        });
        project
            .add_reference_label(TimeRange::new(at(start), at(end)).unwrap(), speakers, &[])
            .unwrap();
    }
    let cancel = AtomicBool::new(false);
    let run = |prepared: bool, index: usize| {
        let cache = root.join(format!("cache-{prepared}-{index}"));
        let mut worker = rust_app::EditorAnalysisWorker::default();
        if prepared {
            worker
                .prepare_fixed_evidence(&project, &cache, &cancel, &|_| {})
                .unwrap();
        }
        let started = std::time::Instant::now();
        worker
            .analyze(&project, &cache, &AtomicU8::new(0), &cancel)
            .unwrap();
        let elapsed = started.elapsed().as_secs_f64();
        std::fs::remove_dir_all(cache).unwrap();
        elapsed
    };
    run(false, 0);
    let (mut cold, mut warm) = (vec![], vec![]);
    for index in 1..=5 {
        cold.push(run(false, index));
        warm.push(run(true, index));
    }
    let median = |values: &mut Vec<f64>| {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    };
    println!("seconds={seconds} rate={rate} tracks=2");
    println!("analyze without preparation: {cold:.3?}");
    println!("analyze after preparation:   {warm:.3?}");
    println!(
        "median without {:.3} s, after {:.3} s",
        median(&mut cold),
        median(&mut warm)
    );
    std::fs::remove_dir_all(root).unwrap();
}
