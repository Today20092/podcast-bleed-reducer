use rust_app::legacy::{Comparison, ReviewWorkspace};
use rust_app::{Project, ReviewState};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn temp_dir() -> PathBuf {
    static NEXT_REVIEW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "cleanslate-review-{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT_REVIEW.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    path
}

fn wav(path: &std::path::Path) {
    let writer =
        bwavfile::WaveWriter::create(path, bwavfile::WaveFmt::new_pcm_mono(48_000, 16)).unwrap();
    let mut frames = writer.audio_frame_writer().unwrap();
    frames.write_frames(&[0.0; 100]).unwrap();
    frames.end().unwrap();
}

#[test]
fn report_drives_selection_and_comparison_without_losing_context() {
    let dir = temp_dir();
    let report = dir.join("report.json");
    fs::write(&report, r#"{"regions":[{"start":48000,"end":96000,"decision":"Owned","owners":[0],"affected_track":1,"applied_attenuation_db":-18,"evidence_reasons":["speech and energy agree"],"review_warning":"broad"},{"start":48000,"end":96000,"decision":"Owned","owners":[0],"affected_track":2,"applied_attenuation_db":-18,"evidence_reasons":["speech and energy agree"],"review_warning":"broad"}],"output":{"stems":["01-a.wav","02-b.wav"]}}"#).unwrap();

    let mut review = ReviewWorkspace::open(&report, &[]).unwrap();
    assert_eq!(review.warnings.len(), 1);
    review.select_warning(0);
    assert_eq!(review.playhead(), 48_000);
    assert_eq!(review.selection(), Some((48_000, 96_000)));
    assert_eq!(review.highlighted_tracks(), &[1, 2]);
    review.set_comparison(Comparison::Processed);
    assert_eq!(review.playhead(), 48_000);
    assert_eq!(review.selection(), Some((48_000, 96_000)));
    let source = dir.join("voice.wav");
    wav(&source);
    let mut project = Project::create(dir.join("episode.cleanslate"), vec![source]).unwrap();
    let warning_key = review.warnings[0].key();
    project
        .set_review_state(&warning_key, ReviewState::Reviewed)
        .unwrap();
    assert_eq!(
        Project::open(project.path())
            .unwrap()
            .review_states()
            .get(&warning_key),
        Some(&ReviewState::Reviewed)
    );
    assert_eq!(
        ReviewWorkspace::open(&report, &[]).unwrap().warnings.len(),
        1
    );
    fs::remove_dir_all(dir).unwrap();
}
