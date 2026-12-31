//! Frozen speech-and-energy detector over 48 kHz samples.
use super::{Decision, Region};
use crate::{
    RenderBlocker,
    storage::check_cancelled,
    vad::{DetectorFacts, MODEL_FRAME, SOURCE_FRAME, Silero, noise_floors},
};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[cfg(test)]
const PRESERVATION_FRAMES: usize = 16;

// Bump whenever model, preprocessing, energy calculation or frame alignment changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Preprocessing {
    #[default]
    Legacy,
    AntiAlias,
}

impl Preprocessing {
    // Recipe labels for the frozen-detector comparison path, not editor preparation.
    pub(crate) fn identity(self) -> &'static str {
        match self {
            Self::Legacy => "silero-v5-1A153A22/stride3-rms1536-v1",
            Self::AntiAlias => "silero-v5-1A153A22/blackman127-fc7000-centered-zero-rms1536-v1",
        }
    }
}

// 127-tap, unity-DC Blackman-windowed sinc at 7 kHz. Centering compensates
// the 63-source-sample delay; zero extension applies only at file boundaries.
// Read across 1536-sample model frames so the filter never resets between them.
struct AntiAlias {
    taps: [f32; 127],
}

impl AntiAlias {
    fn new() -> Self {
        let mut taps = std::array::from_fn(|i| {
            let x = i as f64 - 63.0;
            let cutoff = 7_000.0 / 48_000.0;
            let sinc = if x == 0.0 {
                2.0 * cutoff
            } else {
                (std::f64::consts::TAU * cutoff * x).sin() / (std::f64::consts::PI * x)
            };
            let phase = std::f64::consts::TAU * i as f64 / 126.0;
            (sinc * (0.42 - 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos())) as f32
        });
        let sum: f32 = taps.iter().sum();
        for tap in &mut taps {
            *tap /= sum;
        }
        Self { taps }
    }

    fn sample(&self, samples: &[f32], center: usize) -> f32 {
        let mut sum = samples.get(center).copied().unwrap_or(0.0) * self.taps[63];
        for distance in 1..=63 {
            let left = center.checked_sub(distance).and_then(|i| samples.get(i));
            let right = samples.get(center + distance);
            sum += (left.copied().unwrap_or(0.0) + right.copied().unwrap_or(0.0))
                * self.taps[63 + distance];
        }
        sum
    }
}

pub(crate) fn prepare(
    tracks: &[&[f32]],
    progress: &AtomicU8,
    cancelled: Option<&AtomicBool>,
    preprocessing: Preprocessing,
) -> Result<DetectorFacts, RenderBlocker> {
    let sample_count = tracks.first().map_or(0, |track| track.len());
    let frame_count = sample_count.div_ceil(SOURCE_FRAME);
    let mut probabilities = Vec::with_capacity(tracks.len());
    let mut energies = Vec::with_capacity(tracks.len());
    for (track, samples) in tracks.iter().enumerate() {
        probabilities.push(silero(samples, frame_count, preprocessing, |frame| {
            check_cancelled(cancelled)?;
            progress.store(
                (20 + 50 * (track * frame_count + frame) / (tracks.len() * frame_count)) as u8,
                Ordering::Relaxed,
            );
            Ok(())
        })?);
        energies.push(
            samples
                .chunks(SOURCE_FRAME)
                .map(|frame| {
                    let rms = (frame.iter().map(|sample| sample * sample).sum::<f32>()
                        / frame.len() as f32)
                        .sqrt();
                    20.0 * rms.max(1.0e-10).log10()
                })
                .collect::<Vec<_>>(),
        );
    }
    Ok(DetectorFacts {
        sample_count,
        probabilities,
        noise_floors: noise_floors(&energies),
        energies,
    })
}

impl DetectorFacts {
    pub(crate) fn regions(
        &self,
        speech_probability: f32,
        energy_margin_db: f32,
        preservation_frames: usize,
    ) -> Vec<Region> {
        let Self {
            sample_count,
            probabilities,
            energies,
            noise_floors,
        } = self;
        let frame_count = sample_count.div_ceil(SOURCE_FRAME);
        let active = probabilities
            .iter()
            .enumerate()
            .map(|(track, probability)| {
                preserve_nearby(
                    &(0..frame_count)
                        .map(|frame| {
                            probability[frame] >= speech_probability
                                && energies[track][frame] >= noise_floors[track] + energy_margin_db
                        })
                        .collect::<Vec<_>>(),
                    preservation_frames,
                )
            })
            .collect::<Vec<_>>();

        let mut regions: Vec<Region> = Vec::new();
        for frame in 0..frame_count {
            let speech = (0..probabilities.len())
                .filter(|&track| probabilities[track][frame] >= speech_probability)
                .collect::<Vec<_>>();
            let owners = (0..probabilities.len())
                .filter(|&track| active[track][frame])
                .collect::<Vec<_>>();
            let decision = if !owners.is_empty() {
                Decision::Owned(owners)
            } else if speech.is_empty()
                && energies
                    .iter()
                    .enumerate()
                    .all(|(track, energy)| energy[frame] < noise_floors[track] + energy_margin_db)
            {
                Decision::NoSpeech
            } else {
                Decision::Uncertain
            };
            let start = frame * SOURCE_FRAME;
            let end = ((frame + 1) * SOURCE_FRAME).min(*sample_count);
            if let Some(previous) = regions.last_mut()
                && previous.decision == decision
            {
                previous.end = crate::timebase::detector_time(end);
            } else {
                regions.push(Region {
                    start: crate::timebase::detector_time(start),
                    end: crate::timebase::detector_time(end),
                    decision,
                });
            }
        }
        regions
    }
}

pub(crate) fn preserve_nearby(detected: &[bool], preservation_frames: usize) -> Vec<bool> {
    let mut preserved = detected.to_vec();
    let spread = |cells: &mut dyn Iterator<Item = (&bool, &mut bool)>| {
        // Frames left to preserve after the most recent detection.
        let mut remaining = 0;
        for (&active, preserved) in cells {
            if active {
                remaining = preservation_frames;
            } else if remaining > 0 {
                remaining -= 1;
                *preserved = true;
            }
        }
    };
    spread(&mut detected.iter().zip(&mut preserved));
    spread(&mut detected.iter().zip(&mut preserved).rev());
    preserved
}

fn silero(
    samples: &[f32],
    frame_count: usize,
    preprocessing: Preprocessing,
    checkpoint: impl Fn(usize) -> Result<(), RenderBlocker> + Sync,
) -> Result<Vec<f32>, RenderBlocker> {
    let filter = (preprocessing == Preprocessing::AntiAlias).then(AntiAlias::new);
    let read = |_, range: std::ops::Range<usize>, into: &mut [f32]| {
        checkpoint(range.start / MODEL_FRAME)?;
        for (sample, index) in into.iter_mut().zip(range) {
            let center = index * 3;
            *sample = if let Some(filter) = &filter {
                filter.sample(samples, center)
            } else {
                samples.get(center).copied().unwrap_or(0.0)
            };
        }
        Ok(())
    };
    Ok(Silero::default()
        .probabilities(1, frame_count, read)?
        .remove(0))
}

#[cfg(test)]
mod tests {
    use super::{PRESERVATION_FRAMES, preserve_nearby};

    #[test]
    fn filtered_decimation_preserves_speech_band_and_rejects_aliases_without_time_shift() {
        let filter = super::AntiAlias::new();
        let rms = |frequency: f32| {
            let samples: Vec<_> = (0..48_001)
                .map(|i| {
                    (std::f64::consts::TAU * f64::from(frequency) * i as f64 / 48_000.0 + 0.37)
                        .sin() as f32
                })
                .collect();
            let power: f64 = (100..15_900)
                .map(|i| f64::from(filter.sample(&samples, i * 3)).powi(2))
                .sum();
            (power / 15_800.0).sqrt()
        };
        for frequency in [100.0, 1_000.0, 6_000.0] {
            assert!((rms(frequency) * 2.0_f64.sqrt() - 1.0).abs() < 0.01);
        }
        for frequency in [8_000.0, 9_000.0, 12_000.0, 20_000.0] {
            assert!(rms(frequency) < 0.001, "alias at {frequency} Hz");
        }
        let mut impulse = vec![0.0; 3_073];
        impulse[1_536] = 1.0;
        let output: Vec<_> = (0..impulse.len().div_ceil(3))
            .map(|i| filter.sample(&impulse, i * 3))
            .collect();
        assert_eq!(output.len(), 1_025);
        assert_eq!(
            output
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap()
                .0,
            512
        );
        assert!((filter.sample(&vec![1.0; 200], 99) - 1.0).abs() < 1.0e-6);
        assert_eq!(filter.sample(&[], 0), 0.0);
        assert!(filter.sample(&[1.0], 0).is_finite());
    }

    #[test]
    fn preserves_short_gaps_and_boundaries_around_detected_speech() {
        let mut detected = vec![false; 40];
        detected[20] = true;
        let preserved = preserve_nearby(&detected, PRESERVATION_FRAMES);
        assert!(preserved[4]);
        assert!(preserved[36]);
        assert!(!preserved[3]);
        assert!(!preserved[37]);
    }

    #[test]
    fn linear_preservation_matches_the_window_definition() {
        let mut random = 7_u32;
        for length in [0, 1, 5, 64] {
            for padding in [0, 1, 3, 100, usize::MAX] {
                let detected: Vec<bool> = (0..length)
                    .map(|_| {
                        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        random >> 29 == 0
                    })
                    .collect();
                let expected: Vec<bool> = (0..length)
                    .map(|frame: usize| {
                        let end = frame.saturating_add(padding).saturating_add(1).min(length);
                        detected[frame.saturating_sub(padding)..end].contains(&true)
                    })
                    .collect();
                assert_eq!(preserve_nearby(&detected, padding), expected);
            }
        }
    }
}
