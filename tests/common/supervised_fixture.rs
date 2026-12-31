use rust_app::{PreparedAnalysisAudio, Project, TICKS_PER_SECOND, TimeRange};
use std::path::PathBuf;
#[allow(dead_code)]
pub fn sha256_hex(bytes: impl AsRef<[u8]>) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
pub fn session() -> (PathBuf, Project, Vec<PreparedAnalysisAudio>) {
    session_gain(1.0)
}
pub fn session_gain(quiet_gain: f32) -> (PathBuf, Project, Vec<PreparedAnalysisAudio>) {
    session_rates_gain([16000, 16000], quiet_gain)
}
// Shared by several integration binaries; only delivery tests need mixed rates.
#[allow(dead_code)]
pub fn session_at_rates(rates: [u32; 2]) -> (PathBuf, Project, Vec<PreparedAnalysisAudio>) {
    session_rates_gain(rates, 1.0)
}
fn session_rates_gain(
    rates: [u32; 2],
    quiet_gain: f32,
) -> (PathBuf, Project, Vec<PreparedAnalysisAudio>) {
    static NEXT_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "cleanslate-ownership-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&root).unwrap();
    let mut state = 7654321_u32;
    let noise: Vec<f32> = (0..64_000)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state >> 8) as f32 / 16777216.0 - 0.5) * 0.2
        })
        .collect();
    let mut paths = vec![];
    for (track, &rate) in rates.iter().enumerate() {
        let path = root.join(format!("speaker-{track}.wav"));
        let mut format = bwavfile::WaveFmt::new_pcm_mono(rate, 32);
        format.tag = 3;
        let mut writer = bwavfile::WaveWriter::create(&path, format)
            .unwrap()
            .audio_frame_writer()
            .unwrap();
        let samples: Vec<_> = (0..rate as usize * 4)
            .map(|frame| {
                let i = frame * 16000 / rate as usize;
                let a = noise[i];
                let b = noise[(i + 700) % noise.len()];
                let active_a = (8000..24000).contains(&i) || (48000..60000).contains(&i);
                let active_b = (32000..44000).contains(&i) || (52000..60000).contains(&i);
                let (a, b) = (
                    if active_a { a } else { a * 0.0001 },
                    if active_b {
                        b * if i >= 52000 { quiet_gain } else { 1.0 }
                    } else {
                        b * 0.0001
                    },
                );
                if track == 0 { a + 0.1 * b } else { b + 0.2 * a }
            })
            .collect();
        writer.write_frames(&samples).unwrap();
        writer.end().unwrap();
        paths.push(path);
    }
    let mut project = Project::create(root.join("project.cleanslate"), paths).unwrap();
    project.set_supplied_alignment(true).unwrap();
    project
        .add_reference_label(
            TimeRange::new(0, TICKS_PER_SECOND / 4).unwrap(),
            vec![],
            &[],
        )
        .unwrap();
    for (track, (start, end)) in [
        (TICKS_PER_SECOND / 2, TICKS_PER_SECOND * 3 / 2),
        (2 * TICKS_PER_SECOND, TICKS_PER_SECOND * 11 / 4),
    ]
    .into_iter()
    .enumerate()
    {
        project
            .add_reference_label(
                TimeRange::new(start, end).unwrap(),
                vec![project.sources[track].speaker_id],
                &[],
            )
            .unwrap();
    }
    let audio: Vec<_> = project
        .source_paths()
        .iter()
        .map(|path| rust_app::prepare_analysis_audio_in(path, &root.join("copies"), None).unwrap())
        .collect();
    (root, project, audio)
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct TruthInterval {
    pub label: &'static str,
    pub start: u64,
    pub end: u64,
    pub active: Vec<usize>,
    pub evaluation_only: bool,
}

#[allow(dead_code)]
pub struct RoomFixture {
    pub root: PathBuf,
    pub project: Project,
    pub audio: Vec<PreparedAnalysisAudio>,
    pub truth: Vec<TruthInterval>,
    pub sample_rate: u32,
}

#[allow(dead_code)]
fn next_root() -> PathBuf {
    static NEXT_ROOM: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "cleanslate-room-fixture-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT_ROOM.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&root).unwrap();
    root
}

#[allow(dead_code)]
pub fn seeded_noise(len: usize, mut state: u32, peak: f32) -> Vec<f32> {
    (0..len)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            ((state >> 8) as f32 / 16777216.0 - 0.5) * 2.0 * peak
        })
        .collect()
}

#[allow(dead_code)]
pub fn delay_into(signal: &[f32], delay_samples: usize, gain: f32, out: &mut [f32]) {
    for (i, slot) in out.iter_mut().enumerate() {
        if i >= delay_samples {
            *slot += signal[i - delay_samples] * gain;
        }
    }
}

#[allow(dead_code)]
fn write_room_fixture(
    sample_rate: u32,
    tracks: Vec<Vec<f32>>,
    truth: Vec<TruthInterval>,
) -> RoomFixture {
    let root = next_root();
    let mut paths = vec![];
    for (track, samples) in tracks.iter().enumerate() {
        let path = root.join(format!("speaker-{track}.wav"));
        let mut format = bwavfile::WaveFmt::new_pcm_mono(sample_rate, 32);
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
    for interval in truth.iter().filter(|interval| !interval.evaluation_only) {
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
    let audio: Vec<_> = project
        .source_paths()
        .iter()
        .map(|path| rust_app::prepare_analysis_audio_in(path, &root.join("copies"), None).unwrap())
        .collect();
    RoomFixture {
        root,
        project,
        audio,
        truth,
        sample_rate,
    }
}

#[allow(dead_code)]
fn ticks_ms(ms: u64) -> u64 {
    ms * TICKS_PER_SECOND / 1000
}

#[allow(dead_code)]
fn active_envelope(
    len: usize,
    sample_rate: u32,
    active_ms: &[(u64, u64, f32)],
    raw: &[f32],
) -> Vec<f32> {
    let mut out = vec![0.0_f32; len];
    for i in 0..len {
        let ms = i as u64 * 1000 / u64::from(sample_rate);
        let gain = active_ms
            .iter()
            .find(|&&(start, end, _)| (start..end).contains(&ms))
            .map_or(0.0001, |&(_, _, g)| g);
        out[i] = raw[i] * gain;
    }
    out
}

#[allow(dead_code)]
fn room_impulse_response(
    sample_rate: u32,
    decay_ms: usize,
    delay_samples: usize,
    target_rms_gain: f32,
) -> Vec<f32> {
    let taps = sample_rate as usize * decay_ms / 1000;
    let mut rir = vec![0.0_f32; delay_samples + taps];
    let raw = seeded_noise(taps, 918273645, 1.0);
    // RT60 over `decay_ms`: amplitude decays by 60 dB (1e-3) across `taps`.
    let decay_rate = 6.907_755_f32 / taps.max(1) as f32;
    for i in 0..taps {
        rir[delay_samples + i] = raw[i] * (-decay_rate * i as f32).exp();
    }
    // Strong direct reflection tap at the acoustic onset.
    rir[delay_samples] = 1.0;
    for &(offset_ms, weight) in &[(18, 0.45_f32), (47, 0.28), (95, 0.16), (170, 0.08)] {
        let idx = delay_samples + sample_rate as usize * offset_ms / 1000;
        if idx < rir.len() {
            rir[idx] += weight;
        }
    }
    let energy: f32 = rir.iter().map(|v| v * v).sum();
    let scale = target_rms_gain / energy.sqrt().max(1e-12);
    for v in &mut rir {
        *v *= scale;
    }
    rir
}

#[allow(dead_code)]
fn convolve_into(signal: &[f32], rir: &[f32], out: &mut [f32]) {
    for (n, slot) in out.iter_mut().enumerate() {
        let max_k = rir.len().min(n + 1);
        let mut acc = 0.0_f32;
        for (k, &h) in rir.iter().take(max_k).enumerate() {
            acc += signal[n - k] * h;
        }
        *slot += acc;
    }
}

/// Echoey room: bleed passes through a 300 ms decaying impulse response.
#[allow(dead_code)]
pub fn echo_session() -> RoomFixture {
    let rate = 16_000_u32;
    let len = rate as usize * 6;
    let s0 = active_envelope(
        len,
        rate,
        &[(500, 2000, 1.0), (4200, 5200, 1.0)],
        &seeded_noise(len, 100001, 0.2),
    );
    let s1 = active_envelope(
        len,
        rate,
        &[(2500, 4000, 1.0)],
        &seeded_noise(len, 200002, 0.2),
    );
    let rir01 = room_impulse_response(rate, 300, 16, 0.30);
    let rir10 = room_impulse_response(rate, 300, 24, 0.25);
    let mut t0 = s0.clone();
    let mut t1 = s1.clone();
    convolve_into(&s1, &rir10, &mut t0);
    convolve_into(&s0, &rir01, &mut t1);
    let truth = vec![
        TruthInterval {
            label: "room",
            start: ticks_ms(0),
            end: ticks_ms(450),
            active: vec![],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo0",
            start: ticks_ms(550),
            end: ticks_ms(1950),
            active: vec![0],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo1",
            start: ticks_ms(2550),
            end: ticks_ms(3950),
            active: vec![1],
            evaluation_only: false,
        },
        TruthInterval {
            label: "heldout_solo0",
            start: ticks_ms(4250),
            end: ticks_ms(5150),
            active: vec![0],
            evaluation_only: true,
        },
        TruthInterval {
            label: "echo_tail",
            start: ticks_ms(5220),
            end: ticks_ms(5480),
            active: vec![],
            evaluation_only: true,
        },
    ];
    write_room_fixture(rate, vec![t0, t1], truth)
}

/// Fixed channel latency: track 1 is delayed by +5 ms (+80 samples at 16 kHz) while
/// acoustic bleed takes +1.5 ms (+24 samples), so track 0 receives both speakers first.
#[allow(dead_code)]
pub fn fixed_channel_latency_session() -> RoomFixture {
    let rate = 16_000_u32;
    let len = rate as usize * 6;
    let channel_latency = 80_usize;
    let acoustic_delay = 24_usize;
    let s0 = active_envelope(
        len,
        rate,
        &[(500, 1500, 1.0), (3500, 4500, 1.0)],
        &seeded_noise(len, 300003, 0.2),
    );
    let s1 = active_envelope(
        len,
        rate,
        &[(2000, 3000, 1.0), (4700, 5700, 1.0)],
        &seeded_noise(len, 400004, 0.2),
    );
    let mut t0 = s0.clone();
    delay_into(&s1, acoustic_delay, 0.22, &mut t0);
    let mut t1 = vec![0.0_f32; len];
    delay_into(&s1, channel_latency, 1.0, &mut t1);
    delay_into(&s0, channel_latency + acoustic_delay, 0.22, &mut t1);
    let truth = vec![
        TruthInterval {
            label: "room",
            start: ticks_ms(0),
            end: ticks_ms(450),
            active: vec![],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo0",
            start: ticks_ms(550),
            end: ticks_ms(1450),
            active: vec![0],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo1",
            start: ticks_ms(2050),
            end: ticks_ms(2950),
            active: vec![1],
            evaluation_only: false,
        },
        TruthInterval {
            label: "heldout_solo0",
            start: ticks_ms(3550),
            end: ticks_ms(4450),
            active: vec![0],
            evaluation_only: true,
        },
        TruthInterval {
            label: "heldout_solo1",
            start: ticks_ms(4750),
            end: ticks_ms(5650),
            active: vec![1],
            evaluation_only: true,
        },
    ];
    write_room_fixture(rate, vec![t0, t1], truth)
}

/// Loud neighbor: speaker 0 bleeds into mic 1 louder (1.1x) than speaker 1's local voice.
#[allow(dead_code)]
pub fn loud_neighbor_session() -> RoomFixture {
    let rate = 16_000_u32;
    let len = rate as usize * 6;
    let s0 = active_envelope(
        len,
        rate,
        &[(500, 1500, 1.0), (3500, 4500, 1.0), (4700, 5700, 1.0)],
        &seeded_noise(len, 500005, 0.30),
    );
    let s1 = active_envelope(
        len,
        rate,
        &[(2000, 3000, 1.0), (4700, 5700, 1.0)],
        &seeded_noise(len, 600006, 0.15),
    );
    let mut t0 = s0.clone();
    delay_into(&s1, 24, 0.10, &mut t0);
    let mut t1 = s1.clone();
    delay_into(&s0, 24, 0.55, &mut t1);
    let truth = vec![
        TruthInterval {
            label: "room",
            start: ticks_ms(0),
            end: ticks_ms(450),
            active: vec![],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo0",
            start: ticks_ms(550),
            end: ticks_ms(1450),
            active: vec![0],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo1",
            start: ticks_ms(2050),
            end: ticks_ms(2950),
            active: vec![1],
            evaluation_only: false,
        },
        TruthInterval {
            label: "heldout_solo0",
            start: ticks_ms(3550),
            end: ticks_ms(4450),
            active: vec![0],
            evaluation_only: true,
        },
        TruthInterval {
            label: "heldout_overlap",
            start: ticks_ms(4750),
            end: ticks_ms(5650),
            active: vec![0, 1],
            evaluation_only: true,
        },
    ];
    write_room_fixture(rate, vec![t0, t1], truth)
}

/// Two people leaking into a third microphone at once while speaker 2 is silent.
#[allow(dead_code)]
pub fn two_into_third_session() -> RoomFixture {
    let rate = 16_000_u32;
    let len = rate as usize * 6;
    let s0 = active_envelope(
        len,
        rate,
        &[(500, 1500, 1.0), (4300, 5300, 1.0)],
        &seeded_noise(len, 700007, 0.2),
    );
    let s1 = active_envelope(
        len,
        rate,
        &[(1800, 2800, 1.0), (4300, 5300, 1.0)],
        &seeded_noise(len, 800008, 0.2),
    );
    let s2 = active_envelope(
        len,
        rate,
        &[(3100, 4100, 1.0)],
        &seeded_noise(len, 900009, 0.2),
    );
    let mut t0 = s0.clone();
    delay_into(&s1, 32, 0.12, &mut t0);
    delay_into(&s2, 32, 0.12, &mut t0);
    let mut t1 = s1.clone();
    delay_into(&s0, 32, 0.12, &mut t1);
    delay_into(&s2, 32, 0.12, &mut t1);
    let mut t2 = s2.clone();
    delay_into(&s0, 16, 0.25, &mut t2);
    delay_into(&s1, 48, 0.25, &mut t2);
    let truth = vec![
        TruthInterval {
            label: "room",
            start: ticks_ms(0),
            end: ticks_ms(450),
            active: vec![],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo0",
            start: ticks_ms(550),
            end: ticks_ms(1450),
            active: vec![0],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo1",
            start: ticks_ms(1850),
            end: ticks_ms(2750),
            active: vec![1],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo2",
            start: ticks_ms(3150),
            end: ticks_ms(4050),
            active: vec![2],
            evaluation_only: false,
        },
        TruthInterval {
            label: "two_into_third",
            start: ticks_ms(4350),
            end: ticks_ms(5250),
            active: vec![0, 1],
            evaluation_only: true,
        },
    ];
    write_room_fixture(rate, vec![t0, t1, t2], truth)
}

/// Microphone moved halfway through: bleed gain and delay jump at 4 seconds.
#[allow(dead_code)]
pub fn moved_mic_session() -> RoomFixture {
    let rate = 16_000_u32;
    let len = rate as usize * 8;
    let mid = rate as usize * 4;
    let s0 = active_envelope(
        len,
        rate,
        &[(500, 1750, 1.0), (4500, 5750, 1.0)],
        &seeded_noise(len, 111111, 0.2),
    );
    let s1 = active_envelope(
        len,
        rate,
        &[(2250, 3500, 1.0), (6250, 7500, 1.0)],
        &seeded_noise(len, 222222, 0.2),
    );
    let mut t0 = s0.clone();
    let mut t1 = s1.clone();
    for i in 0..len {
        let (g01, d01, g10, d10) = if i < mid {
            (0.15_f32, 16_usize, 0.15_f32, 16_usize)
        } else {
            (0.55_f32, 64_usize, 0.25_f32, 48_usize)
        };
        if i >= d01 {
            t1[i] += s0[i - d01] * g01;
        }
        if i >= d10 {
            t0[i] += s1[i - d10] * g10;
        }
    }
    let truth = vec![
        TruthInterval {
            label: "room",
            start: ticks_ms(0),
            end: ticks_ms(450),
            active: vec![],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo0_first",
            start: ticks_ms(550),
            end: ticks_ms(1700),
            active: vec![0],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo1_first",
            start: ticks_ms(2300),
            end: ticks_ms(3450),
            active: vec![1],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo0_moved",
            start: ticks_ms(4550),
            end: ticks_ms(5700),
            active: vec![0],
            evaluation_only: true,
        },
        TruthInterval {
            label: "solo1_moved",
            start: ticks_ms(6300),
            end: ticks_ms(7450),
            active: vec![1],
            evaluation_only: true,
        },
    ];
    write_room_fixture(rate, vec![t0, t1], truth)
}

/// Quiet overlap at adjustable second-speaker gain (e.g. 0.25, 0.15, 0.08).
#[allow(dead_code)]
pub fn quiet_overlap_session(quiet_gain: f32) -> RoomFixture {
    let (root, project, audio) = session_gain(quiet_gain);
    let truth = vec![
        TruthInterval {
            label: "room",
            start: 0,
            end: TICKS_PER_SECOND / 4,
            active: vec![],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo0",
            start: TICKS_PER_SECOND / 2,
            end: TICKS_PER_SECOND * 3 / 2,
            active: vec![0],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo1",
            start: 2 * TICKS_PER_SECOND,
            end: TICKS_PER_SECOND * 11 / 4,
            active: vec![1],
            evaluation_only: false,
        },
        TruthInterval {
            label: "heldout_solo0",
            start: ticks_ms(3000),
            end: ticks_ms(3220),
            active: vec![0],
            evaluation_only: true,
        },
        TruthInterval {
            label: "quiet_overlap",
            start: ticks_ms(3300),
            end: ticks_ms(3700),
            active: vec![0, 1],
            evaluation_only: true,
        },
    ];
    RoomFixture {
        root,
        project,
        audio,
        truth,
        sample_rate: 16_000,
    }
}

/// Loud speaker 0, quieter speaker 1, and short quiet replies under louder bleed.
/// A short reply also appears while speaker 0 is silent so its copy on track 0 is leak-only.
#[allow(dead_code)]
pub fn short_reply_session() -> RoomFixture {
    let rate = 16_000_u32;
    let len = rate as usize * 8;
    let s0 = active_envelope(
        len,
        rate,
        &[(500, 1600, 1.0), (3400, 4600, 1.0)],
        &seeded_noise(len, 121212, 0.30),
    );
    let s1 = active_envelope(
        len,
        rate,
        &[(2000, 3000, 0.55), (3800, 4080, 0.55), (4800, 5080, 0.55)],
        &seeded_noise(len, 232323, 0.16),
    );
    let mut t0 = s0.clone();
    delay_into(&s1, 16, 0.15, &mut t0);
    let mut t1 = s1.clone();
    delay_into(&s0, 24, 0.40, &mut t1);
    let truth = vec![
        TruthInterval {
            label: "room",
            start: ticks_ms(0),
            end: ticks_ms(450),
            active: vec![],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo0",
            start: ticks_ms(550),
            end: ticks_ms(1450),
            active: vec![0],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo1",
            start: ticks_ms(2050),
            end: ticks_ms(2950),
            active: vec![1],
            evaluation_only: false,
        },
        TruthInterval {
            label: "bleed_before_reply",
            start: ticks_ms(3424),
            end: ticks_ms(3776),
            active: vec![0],
            evaluation_only: true,
        },
        TruthInterval {
            label: "heldout_short_reply",
            start: ticks_ms(3800),
            end: ticks_ms(4080),
            active: vec![0, 1],
            evaluation_only: true,
        },
        TruthInterval {
            label: "bleed_after_reply",
            start: ticks_ms(4096),
            end: ticks_ms(4576),
            active: vec![0],
            evaluation_only: true,
        },
        TruthInterval {
            label: "heldout_leaked_reply",
            start: ticks_ms(4800),
            end: ticks_ms(5080),
            active: vec![1],
            evaluation_only: true,
        },
    ];
    write_room_fixture(rate, vec![t0, t1], truth)
}

/// Sample-accurate RMS amplitude over a millisecond range of a prepared analysis track.
#[allow(dead_code)]
pub fn rms_over_ms(audio: &PreparedAnalysisAudio, start_ms: u64, end_ms: u64) -> f32 {
    let start = (start_ms * 16) as usize;
    let end = (end_ms * 16) as usize;
    let samples = audio.read_frames(start..end).unwrap();
    let energy: f64 = samples.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
    (energy / samples.len().max(1) as f64).sqrt() as f32
}

/// Cross-correlation lag (samples at 16 kHz) maximizing correlation of `a[i]` with `b[i + lag]`.
/// Positive lag means `a` heard the sound before `b`.
#[allow(dead_code)]
pub fn measure_delay_samples(
    a: &PreparedAnalysisAudio,
    b: &PreparedAnalysisAudio,
    start_ms: u64,
    end_ms: u64,
    max_lag: isize,
) -> (isize, f32) {
    let start = (start_ms * 16) as usize;
    let end = (end_ms * 16) as usize;
    let sa = a.read_frames(start..end).unwrap();
    let sb = b.read_frames(start..end).unwrap();
    best_delay(&sa, &sb, max_lag)
}

pub(super) fn best_delay(sa: &[f32], sb: &[f32], max_lag: isize) -> (isize, f32) {
    let mut best = (0_isize, 0.0_f32);
    for lag in -max_lag..=max_lag {
        let s = (-lag).max(0) as usize;
        let e = sa.len().min(sb.len().saturating_sub(lag.max(0) as usize));
        if e <= s {
            continue;
        }
        let (mut xx, mut yy, mut xy) = (0.0_f64, 0.0_f64, 0.0_f64);
        for i in s..e {
            let x = f64::from(sa[i]);
            let y = f64::from(sb[(i as isize + lag) as usize]);
            xx += x * x;
            yy += y * y;
            xy += x * y;
        }
        let r2 = (xy * xy / (xx * yy).max(1e-30)).clamp(0.0, 1.0) as f32;
        if r2 > best.1 {
            best = (lag, r2);
        }
    }
    best
}

/// Host bleeds loudly into mic 1 while a brief quiet guest reply is local to mic 1.
#[allow(dead_code)]
pub fn reply_challenge_session() -> RoomFixture {
    let rate = 16_000_u32;
    let len = rate as usize * 8;
    let s0 = active_envelope(
        len,
        rate,
        &[
            (600, 1600, 1.0),
            (3400, 4400, 1.0),
            (5100, 6000, 1.0),
            (6500, 7600, 1.0),
        ],
        &seeded_noise(len, 313131, 0.30),
    );
    let s1 = active_envelope(
        len,
        rate,
        &[(2000, 3000, 0.55), (5300, 5800, 0.55), (7000, 7320, 0.55)],
        &seeded_noise(len, 424242, 0.16),
    );
    let rir10 = room_impulse_response(rate, 180, 32, 0.14);
    let rir01 = room_impulse_response(rate, 220, 26, 0.45);
    let mut t0 = s0.clone();
    let mut t1 = s1.clone();
    convolve_into(&s1, &rir10, &mut t0);
    convolve_into(&s0, &rir01, &mut t1);
    let truth = vec![
        TruthInterval {
            label: "room",
            start: ticks_ms(0),
            end: ticks_ms(450),
            active: vec![],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo0",
            start: ticks_ms(600),
            end: ticks_ms(1600),
            active: vec![0],
            evaluation_only: false,
        },
        TruthInterval {
            label: "solo1",
            start: ticks_ms(2000),
            end: ticks_ms(3000),
            active: vec![1],
            evaluation_only: false,
        },
        TruthInterval {
            label: "heldout_bleed_alone",
            start: ticks_ms(3400),
            end: ticks_ms(4400),
            active: vec![0],
            evaluation_only: true,
        },
        TruthInterval {
            label: "reflection_tail",
            start: ticks_ms(4440),
            end: ticks_ms(4620),
            active: vec![],
            evaluation_only: true,
        },
        TruthInterval {
            label: "heldout_overlap",
            start: ticks_ms(5300),
            end: ticks_ms(5800),
            active: vec![0, 1],
            evaluation_only: true,
        },
        TruthInterval {
            label: "challenge_reply",
            start: ticks_ms(7000),
            end: ticks_ms(7320),
            active: vec![0, 1],
            evaluation_only: true,
        },
    ];
    write_room_fixture(rate, vec![t0, t1], truth)
}
