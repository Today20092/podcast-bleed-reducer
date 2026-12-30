//! Track level matching through analysis, audition and export, on synthetic speakers with bleed.
use rust_app::{
    AuditionMode, AutomixParameters, EditorAnalysisResult, EffectiveEnvelopes,
    PreparedAnalysisAudio, PreparedAudio, Project, SupervisedRenderSnapshot, TICKS_PER_SECOND,
    TimeRange,
};
use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
};

const SECONDS: usize = 23;
/// When only speaker 0, then only speaker 1, talks. Both talk from 19 to 22 seconds.
const SOLO: [Range<f64>; 2] = [1.0..9.0, 10.0..18.0];

struct Scene {
    rates: [u32; 2],
    /// Recording level of each microphone.
    mics: [f32; 2],
    bleed: f32,
    /// How long speaker 1 talks alone. Shorter speech also leaves out the overlap.
    second_speaker: f64,
    /// A sharp sound while speaker 0 talks, as a full-scale fraction.
    click: f32,
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            rates: [48_000, 44_100],
            mics: [1.0, 0.2],
            bleed: 0.15,
            second_speaker: 8.0,
            click: 0.0,
        }
    }
}

struct Session {
    root: PathBuf,
    project: Project,
    analysis: Arc<EditorAnalysisResult>,
    effective: Arc<EffectiveEnvelopes>,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn copies(project: &Project, root: &Path) -> Vec<PreparedAnalysisAudio> {
    let prepare = |path: &PathBuf| {
        rust_app::prepare_analysis_audio_in(path, &root.join("copies"), None).unwrap()
    };
    project.source_paths().iter().map(prepare).collect()
}
fn analyze(project: &Project, audio: &[PreparedAnalysisAudio]) -> Arc<EditorAnalysisResult> {
    rust_app::EditorAnalysisWorker::default()
        .analyze_acoustic_evidence(project, audio, &AtomicU8::new(0), &AtomicBool::new(false))
        .unwrap()
}

impl Scene {
    fn open(self) -> Session {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "cleanslate-level-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut state = 7654321_u32;
        let noise: Vec<f32> = (0..SECONDS * 16_000)
            .map(|_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                ((state >> 8) as f32 / 16777216.0 - 0.5) * 0.2
            })
            .collect();
        let talks = [SOLO[0].clone(), 10.0..10.0 + self.second_speaker];
        let paths = [0, 1].map(|track| {
            let path = root.join(format!("speaker-{track}.wav"));
            let mut format = bwavfile::WaveFmt::new_pcm_mono(self.rates[track], 32);
            format.tag = 3;
            let rate = self.rates[track] as usize;
            let samples: Vec<f32> = (0..rate * SECONDS)
                .map(|frame| {
                    let time = frame as f64 / rate as f64;
                    let index = frame * 16_000 / rate;
                    let voice = |speaker: usize| {
                        let overlap = self.second_speaker >= 8.0 && (19.0..22.0).contains(&time);
                        let on = talks[speaker].contains(&time) || overlap;
                        noise[(index + speaker * 700) % noise.len()] * if on { 1.0 } else { 1e-4 }
                    };
                    let click = if track == 0 && frame == rate * 5 {
                        self.click
                    } else {
                        0.0
                    };
                    (voice(track) + self.bleed * voice(1 - track)) * self.mics[track] + click
                })
                .collect();
            let mut writer = bwavfile::WaveWriter::create(&path, format)
                .unwrap()
                .audio_frame_writer()
                .unwrap();
            writer.write_frames(&samples).unwrap();
            writer.end().unwrap();
            path
        });
        let mut project = Project::create(root.join("project.cleanslate"), paths.to_vec()).unwrap();
        project.set_supplied_alignment(true).unwrap();
        let ticks = |seconds: f64| (seconds * TICKS_PER_SECOND as f64) as u64;
        let second = self.second_speaker.min(4.0);
        for (start, end, speaker) in [
            (0.0, 0.75, None),
            (2.0, 6.0, Some(0)),
            (10.0, 10.0 + second, Some(1)),
        ] {
            let speakers = speaker.map(|s: usize| project.sources[s].speaker_id);
            project
                .add_reference_label(
                    TimeRange::new(ticks(start), ticks(end)).unwrap(),
                    speakers.into_iter().collect(),
                    &[],
                )
                .unwrap();
        }
        let analysis = analyze(&project, &copies(&project, &root));
        let effective = analysis
            .install(&mut project, &mut Default::default(), None)
            .unwrap();
        Session {
            root,
            project,
            analysis,
            effective,
        }
    }
}

impl Session {
    fn levels(&self) -> [(Option<f32>, Option<f32>); 2] {
        [0, 1].map(|track| {
            let level = self.effective.levels[track];
            (level.speech_lufs, level.gain_db)
        })
    }
    /// The exported samples of every track.
    fn export(&self) -> Vec<Vec<f32>> {
        let output = self.root.join("export");
        let _ = std::fs::remove_dir_all(&output);
        let generation = rust_app::RenderGeneration::default();
        let snapshot =
            SupervisedRenderSnapshot::capture(&self.project, &self.analysis, &self.effective)
                .unwrap();
        rust_app::prepare_render(
            &self.project,
            &self.analysis,
            &self.effective,
            &snapshot,
            &output,
            rust_app::ExportEncoding::Float32,
            &AtomicU8::new(0),
            None,
        )
        .unwrap()
        .publish(&self.project, &generation, generation.current(), None)
        .unwrap();
        [0, 1]
            .map(|track| read(&output.join(format!("0{}-speaker-{track}.wav", track + 1))))
            .to_vec()
    }
}

fn read(path: &Path) -> Vec<f32> {
    let mut reader = bwavfile::WaveReader::open(path).unwrap();
    let frames = reader.frame_length().unwrap() as usize;
    let mut samples = vec![0.0_f32; frames];
    let mut reader = reader.audio_frame_reader().unwrap();
    assert_eq!(reader.read_frames(&mut samples).unwrap() as usize, frames);
    samples
}

/// Loudness and true peak in dB, by the standard's own whole-programme measurement.
fn measure(samples: &[f32], rate: u32) -> (f64, f64) {
    let mode = ebur128::Mode::I | ebur128::Mode::TRUE_PEAK;
    let mut meter = ebur128::EbuR128::new(1, rate, mode).unwrap();
    meter.add_frames_f32(samples).unwrap();
    (
        meter.loudness_global().unwrap(),
        20.0 * meter.true_peak(0).unwrap().log10(),
    )
}
fn seconds(samples: &[f32], rate: u32, range: Range<f64>) -> &[f32] {
    let frame = |time: f64| (time * f64::from(rate)) as usize;
    &samples[frame(range.start)..frame(range.end)]
}

#[test]
fn exported_speakers_are_equally_loud_whatever_their_mic_level_and_rate() {
    let scene = Scene::default();
    let rates = scene.rates;
    let session = scene.open();
    let exports = session.export();
    for track in 0..2 {
        let source = read(&session.project.sources[track].path);
        let (own, _) = measure(
            seconds(&source, rates[track], SOLO[track].clone()),
            rates[track],
        );
        let (lufs, gain) = session.levels()[track];
        assert!(
            (f64::from(lufs.unwrap()) - own).abs() < 0.3,
            "{lufs:?} {own}"
        );
        let speech = seconds(&exports[track], rates[track], SOLO[track].clone());
        let (speech, _) = measure(speech, rates[track]);
        let (whole, peak) = measure(&exports[track], rates[track]);
        assert!(
            (speech + 19.0).abs() < 0.25,
            "speaker {track} speaks at {speech}"
        );
        assert!(
            (whole + 19.0).abs() < 0.25,
            "track {track} measures {whole}"
        );
        assert!(peak <= -1.0 && gain.unwrap() > 0.0);
    }
}

#[test]
fn audition_plays_exactly_what_is_exported_and_original_is_untouched() {
    let session = Scene {
        rates: [48_000; 2],
        ..Scene::default()
    }
    .open();
    assert!(session.effective.envelopes[1].level() > 2.0);
    let sources = session.project.source_paths();
    let exports = session.export();
    let audio = PreparedAudio::prepare_for_rate(&sources, 48_000, &AtomicBool::new(false)).unwrap();
    // Speech of each, the change between them, and overlap.
    for (mode, tracks) in [
        (AuditionMode::Processed, exports),
        (
            AuditionMode::Original,
            sources.iter().map(|path| read(path)).collect(),
        ),
    ] {
        for start in [1, 9, 11, 20] {
            let mut playback = audio
                .playback(
                    session.effective.envelopes.clone(),
                    mode,
                    1.0,
                    start * TICKS_PER_SECOND,
                    (start + 1) * TICKS_PER_SECOND,
                )
                .unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            let mut played = 0;
            while !playback.is_finished() {
                let before = playback.position_frame();
                let Some(sample) = playback.next() else { break };
                if playback.position_frame() == before {
                    assert!(std::time::Instant::now() < deadline);
                    std::thread::yield_now();
                    continue;
                }
                let expected = tracks[0][before] + tracks[1][before];
                assert!((sample - expected).abs() < 1e-6, "{mode:?} frame {before}");
                played += 1;
            }
            assert!(played > 47_000, "{mode:?} played {played}");
        }
    }
}

#[test]
fn bleed_does_not_change_what_a_track_measures() {
    let measured = [0.02, 0.25].map(|bleed| {
        let session = Scene {
            bleed,
            ..Scene::default()
        }
        .open();
        session.levels().map(|(lufs, _)| lufs.unwrap())
    });
    for track in 0..2 {
        let change = measured[0][track] - measured[1][track];
        assert!(change.abs() < 0.2, "{measured:?}");
    }
}

#[test]
fn a_peak_lowers_both_tracks_together_instead_of_being_limited() {
    let scene = Scene {
        click: 0.9,
        ..Scene::default()
    };
    let rates = scene.rates;
    let session = scene.open();
    let exports = session.export();
    let [first, second] = [0, 1].map(|track| {
        let speech = seconds(&exports[track], rates[track], SOLO[track].clone());
        measure(speech, rates[track])
    });
    assert!((first.0 - second.0).abs() < 0.5, "{first:?} {second:?}");
    assert!(first.0 < -20.0, "the click needs a lower target");
    assert!(first.1 <= -0.95 && first.1 > -1.5, "true peak {}", first.1);
}

#[test]
fn a_track_with_too_little_speech_is_reported_and_left_alone() {
    let session = Scene {
        second_speaker: 1.5,
        ..Scene::default()
    }
    .open();
    let [first, second] = session.levels();
    assert!(first.0.is_some() && first.1.is_some());
    assert_eq!(second, (None, None));
    assert_eq!(session.effective.envelopes[1].level(), 1.0);
}

#[test]
fn older_projects_stay_off_and_the_switch_is_one_undoable_sound_change() {
    let session = Scene::default().open();
    let path = session.project.path().to_owned();
    assert!(
        session.project.parameters().level_match,
        "on for new projects"
    );
    let mut saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let removed = saved["parameters"]
        .as_object_mut()
        .unwrap()
        .remove("level_match");
    assert_eq!(removed, Some(true.into()));
    std::fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();

    let mut project = Project::open(&path).unwrap();
    let mut cache = rust_app::EffectiveEnvelopeCache::default();
    let mut evaluate = |project: &Project| {
        let parameters = project.parameters();
        session
            .analysis
            .evaluate(project, parameters, &mut cache, None)
            .unwrap()
    };
    let off = evaluate(&project);
    assert!(off.levels.is_empty() && off.envelopes.iter().all(|e| e.level() == 1.0));
    assert_ne!(off.cache_key, session.effective.cache_key);

    project
        .set_parameters(AutomixParameters {
            level_match: true,
            ..project.parameters()
        })
        .unwrap();
    let on = evaluate(&project);
    assert_eq!(on.levels, session.effective.levels);
    assert_eq!(on.reused_tracks, 2, "the fades are not built again");
    assert!(!on.envelopes[1].shares_curve(&off.envelopes[1]));
    project.undo_sound().unwrap();
    assert_eq!(evaluate(&project).cache_key, off.cache_key);
}

#[test]
fn loudness_is_kept_with_the_analysis_copy_and_measured_again_only_when_missing() {
    let session = Scene::default().open();
    let profiles = || -> Vec<PathBuf> {
        std::fs::read_dir(session.root.join("copies"))
            .unwrap()
            .map(|copy| copy.unwrap().path().join("loudness.bin"))
            .collect()
    };
    let stored: Vec<_> = profiles()
        .iter()
        .map(|p| std::fs::read(p).unwrap())
        .collect();
    assert_eq!(stored.len(), 2);
    for damage in [None, Some(b"damaged".as_slice())] {
        for path in profiles() {
            match damage {
                None => std::fs::remove_file(path).unwrap(),
                Some(bytes) => std::fs::write(path, bytes).unwrap(),
            }
        }
        let analysis = analyze(&session.project, &copies(&session.project, &session.root));
        let again = analysis
            .evaluate(
                &session.project,
                session.project.parameters(),
                &mut Default::default(),
                None,
            )
            .unwrap();
        assert_eq!(again.levels, session.effective.levels);
        let restored: Vec<_> = profiles()
            .iter()
            .map(|p| std::fs::read(p).unwrap())
            .collect();
        assert_eq!(restored, stored);
    }
}
