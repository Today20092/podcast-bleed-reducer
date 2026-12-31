//! Test-only, additive protection of short replies. Inputs are small, aligned 16 kHz
//! fixtures. A missing calibration means no prediction, never proof of silence.
use super::fixture;
use std::ops::Range;

const FRAME: usize = 512; // 32 ms
const MIN_POWER: f64 = 1e-9; // −90 dBFS
const TAIL: f64 = 0.65; // per frame, about 39 dB of decay in 0.67 s
const HOLD: usize = 3;

// Two policies fixed before scoring: require about 3 dB or 1 dB extra power.
// The second only vetoes near-identical copies. Match scores are squared.
const POLICIES: [(f64, f32); 2] = [(2.0, 0.75 * 0.75), (1.26, 0.95)];

fn power(samples: &[f32]) -> f64 {
    samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64
}

fn protect(
    audio: &[Vec<f32>],
    room: Range<usize>,
    solos: &[Range<usize>],
) -> Option<Vec<Vec<[bool; 2]>>> {
    let count = audio.len();
    let len = audio.first()?.len();
    if count != solos.len()
        || room.is_empty()
        || room.end > len
        || audio
            .iter()
            .any(|t| t.len() != len || t.iter().any(|v| !v.is_finite()))
    {
        return None;
    }
    let floor: Vec<_> = audio.iter().map(|t| power(&t[room.clone()])).collect();
    let mut paths = vec![vec![0.0; count]; count];
    for (source, solo) in solos.iter().enumerate() {
        if solo.is_empty() || solo.end > len {
            return None;
        }
        let net = |mic: usize| (power(&audio[mic][solo.clone()]) - floor[mic]).max(0.0);
        let direct = net(source);
        if direct < MIN_POWER.max(4.0 * floor[source]) {
            return None;
        }
        for (target, row) in paths.iter_mut().enumerate() {
            if target != source {
                row[source] = net(target) / direct;
            }
        }
    }

    let mut keep = vec![vec![[false; 2]; len.div_ceil(FRAME)]; count];
    let mut envelope = vec![0.0_f64; count];
    let mut levels = vec![0.0; count];
    let mut runs = vec![[0_usize; 2]; count];
    // Leave any partial final frame to the normal detector.
    for frame in 0..len / FRAME {
        let range = frame * FRAME..(frame + 1) * FRAME;
        for (i, signal) in audio.iter().enumerate() {
            levels[i] = power(&signal[range.clone()]);
            envelope[i] = (levels[i] - floor[i]).max(TAIL * envelope[i]);
        }
        for (target, row) in paths.iter().enumerate() {
            let expected =
                floor[target] + row.iter().zip(&envelope).map(|(g, p)| g * p).sum::<f64>();
            if levels[target] <= MIN_POWER.max(POLICIES[1].0 * expected) {
                runs[target] = [0; 2];
                continue;
            }
            // The lag may have changed since the solo, e.g. after moving a mic.
            let mut best = 0.0_f32;
            for (i, other) in audio.iter().enumerate() {
                if i != target && levels[i] > MIN_POWER {
                    let (_, r2) = fixture::best_delay(
                        &audio[target][range.clone()],
                        &other[range.clone()],
                        (FRAME / 2) as isize,
                    );
                    best = best.max(r2);
                }
            }
            for (policy, (factor, veto)) in POLICIES.iter().copied().enumerate() {
                let run = &mut runs[target][policy];
                if levels[target] > factor * expected && best < veto {
                    *run += 1;
                    if *run >= HOLD {
                        for flags in &mut keep[target][frame + 1 - HOLD..=frame] {
                            flags[policy] = true;
                        }
                    }
                } else {
                    *run = 0;
                }
            }
        }
    }
    Some(keep)
}

#[test]
fn unavailable_calibration_abstains() {
    let mut audio = vec![vec![0.0; 2048]; 2];
    let solos = [512..1024, 1024..1536];
    audio[0][solos[0].clone()].fill(0.2);
    assert!(protect(&audio, 0..512, &solos).is_none());
    audio[1][solos[1].clone()].fill(0.1);
    assert!(protect(&audio, 0..512, &solos[..1]).is_none());
    assert!(protect(&audio, 0..0, &solos).is_none());
    audio[1][1700] = f32::NAN;
    assert!(protect(&audio, 0..512, &solos).is_none());
}

#[test]
fn compare_held_out_decisions() {
    use rust_app::{
        OWNERSHIP_FRAME_TICKS as STEP, SessionOwnershipCache, TemporalOwnershipCache,
        TemporalTrackState,
    };
    for (case, make) in [
        (
            "short",
            fixture::short_reply_session as fn() -> fixture::RoomFixture,
        ),
        ("challenge", fixture::reply_challenge_session),
        ("two", fixture::two_into_third_session),
        ("moved", fixture::moved_mic_session),
        ("echo", fixture::echo_session),
        ("latency", fixture::fixed_channel_latency_session),
        ("neighbor", fixture::loud_neighbor_session),
        ("quiet25", || fixture::quiet_overlap_session(0.25)),
        ("quiet15", || fixture::quiet_overlap_session(0.15)),
        ("quiet08", || fixture::quiet_overlap_session(0.08)),
    ] {
        let f = make();
        let audio: Vec<_> = f
            .audio
            .iter()
            .map(|a| {
                assert_eq!(a.identity.sample_rate, 16000);
                // The analysis reader limits each request to 65,536 samples.
                let len = a.identity.frame_count as usize;
                let mut samples = Vec::with_capacity(len);
                for start in (0..len).step_by(65_536) {
                    samples.extend(a.read_frames(start..(start + 65_536).min(len)).unwrap());
                }
                samples
            })
            .collect();
        let reference = |active: &[usize]| {
            let r = f
                .truth
                .iter()
                .find(|r| !r.evaluation_only && r.active == active)
                .unwrap();
            let sample = |t: u64| (t * 16000 / rust_app::TICKS_PER_SECOND) as usize;
            sample(r.start)..sample(r.end)
        };
        let solos: Vec<_> = (0..audio.len()).map(|i| reference(&[i])).collect();
        let extra = protect(&audio, reference(&[]), &solos).unwrap();
        let ownership = SessionOwnershipCache::default()
            .analyze_acoustic(&f.project, &f.audio, Default::default(), None)
            .unwrap();
        let baseline = TemporalOwnershipCache::default()
            .optimize(&f.project, &ownership, Default::default(), None)
            .unwrap();
        std::fs::remove_dir_all(f.root).unwrap();

        // Score every full frame within each held-out interval, for every mic.
        // Only Absent can change. UncertainUnity already preserves the audio.
        for interval in f.truth.iter().filter(|r| r.evaluation_only) {
            let frames = interval.start.div_ceil(STEP)..interval.end / STEP;
            assert!(!frames.is_empty());
            for (mic, flags) in extra.iter().enumerate() {
                let wanted = interval.active.contains(&mic);
                let mut absent = 0;
                let mut added = [0; 2];
                for frame in frames.clone() {
                    if baseline.states_at(frame * STEP).unwrap()[mic] == TemporalTrackState::Absent
                    {
                        absent += 1;
                        for (total, keep) in added.iter_mut().zip(flags[frame as usize]) {
                            *total += usize::from(keep);
                        }
                    }
                }
                let total = frames.end - frames.start;
                println!(
                    "TRIAL {case} {} mic={mic} wanted={wanted} frames={total} absent={absent} added={added:?}",
                    interval.label
                );
                if !wanted {
                    assert_eq!(added, [0, 0], "unwanted opening in {case}, mic {mic}");
                }
                if mic == 1 && matches!(interval.label, "heldout_short_reply" | "challenge_reply") {
                    // This must keep working even if the baseline stops missing the guest.
                    assert!(wanted);
                    assert!(
                        frames.clone().all(|frame| flags[frame as usize][1]),
                        "missed part of the guest reply in {case}"
                    );
                }
            }
        }
    }
}
