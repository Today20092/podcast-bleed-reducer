//! Track level matching: one constant gain per track, so everyone is about equally loud while
//! they speak.
//!
//! The recording is measured once, when its analysis copy is made. Which moments count, and so
//! the gain, comes from the current ownership and envelope every time those are evaluated.
use crate::{
    AutomaticEnvelope, RenderBlocker, Rounding, SourceTimebase, TemporalOwnership,
    TemporalTrackState, TrackId,
};
use serde::Serialize;

/// Names the measurement and the policy below. Change it whenever either would give another gain.
pub(crate) const LEVEL_MATCH_RECIPE: &str =
    "ebur128-0.1.11-owned-100ms-steps-gated-400ms-target-19-raise-24-peak-1-v1";
/// Apple Podcasts asks for -16 LKFS and at most -1 dB true peak. A mono track played on both
/// stereo channels measures 3 dB more than the track alone.
const TARGET_LUFS: f64 = -19.0;
const PEAK_CEILING_DB: f64 = -1.0;
/// Lifts a mic recorded 24 dB too low; more would mostly lift the noise of a nearly silent one.
const MAX_RAISE_DB: f64 = 24.0;
const STEPS_PER_SECOND: u32 = 10;
/// A BS.1770 gating block is 400 ms and starts every 100 ms.
const BLOCK_STEPS: usize = 4;
/// Three seconds, the EBU short-term window. Less speech than that is not a level.
const MIN_BLOCKS: usize = 30;
/// Below this the BS.1770 filters have no valid design.
const MIN_RATE: u32 = 8_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    /// K-weighted mean square; the last step has none when it is incomplete.
    energy: f32,
    /// Linear true peak.
    peak: f32,
}

/// Loudness and true peak of one source at its native rate, for every 100 ms.
#[derive(Clone, Debug, PartialEq)]
pub struct LoudnessProfile {
    pub(crate) fingerprint: String,
    grid: SourceTimebase,
    steps: Vec<Step>,
}

/// What level matching did to one track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct TrackLevel {
    /// Integrated loudness of this track's own speech before any gain. `None` without enough
    /// speech to measure.
    pub speech_lufs: Option<f32>,
    /// Constant gain on the whole track. `None` when not measured: the track is unchanged.
    pub gain_db: Option<f32>,
}

fn energy(lufs: f64) -> f64 {
    10.0_f64.powf((lufs + 0.691) / 10.0)
}
fn decibels(gain: f64) -> f64 {
    20.0 * gain.log10()
}
fn step_frames(rate: u32) -> usize {
    ((rate + STEPS_PER_SECOND / 2) / STEPS_PER_SECOND) as usize
}

/// One value for every 100 ms of native samples, measured as they are decoded.
///
/// Loudness and true peak are separate so that each can have its own thread.
pub(crate) struct StepMeter {
    /// `None` for a rate the meter does not support: the track stays unmeasured, so unchanged.
    measure: Option<Box<Measure>>,
    pending: Vec<f32>,
    step: usize,
    values: Vec<f32>,
}
type Measure = dyn FnMut(&[f32]) -> Result<f32, RenderBlocker> + Send;
impl StepMeter {
    fn new(rate: u32, measure: Option<Box<Measure>>) -> Self {
        Self {
            measure: measure.filter(|_| rate >= MIN_RATE),
            pending: vec![],
            step: step_frames(rate).max(1),
            values: vec![],
        }
    }
    /// K-weighted mean square of every step. An incomplete last step has none.
    pub(crate) fn energy(rate: u32) -> Self {
        let step = step_frames(rate);
        let meter = (rate >= MIN_RATE)
            .then(|| ebur128::EbuR128::new(1, rate, ebur128::Mode::M).ok())
            .flatten();
        Self::new(
            rate,
            meter.map(|mut meter| {
                Box::new(move |samples: &[f32]| {
                    meter.add_frames_f32(samples).map_err(failed)?;
                    Ok(if samples.len() == step {
                        energy(meter.loudness_window(100).map_err(failed)?) as f32
                    } else {
                        0.0
                    })
                }) as Box<Measure>
            }),
        )
    }
    /// Linear true peak of every step, oversampled like `ebur128`: 4 times below 96 kHz, twice
    /// below 192 kHz.
    pub(crate) fn true_peak(rate: u32) -> Self {
        fn oversampled<const TAPS: usize, const FACTOR: usize>() -> Box<Measure> {
            let mut filter = PeakFilter::<TAPS, FACTOR>::new();
            Box::new(move |samples| Ok(filter.peak(samples)))
        }
        let measure = match rate {
            0..96_000 => oversampled::<12, 4>(),
            96_000..192_000 => oversampled::<24, 2>(),
            _ => oversampled::<1, 0>(),
        };
        Self::new(rate, Some(measure))
    }
    pub(crate) fn feed(&mut self, mut samples: &[f32]) -> Result<(), RenderBlocker> {
        let Some(measure) = &mut self.measure else {
            return Ok(());
        };
        while !samples.is_empty() {
            if self.pending.is_empty()
                && let Some((step, rest)) = samples.split_at_checked(self.step)
            {
                self.values.push(measure(step)?);
                samples = rest;
                continue;
            }
            let count = (self.step - self.pending.len()).min(samples.len());
            self.pending.extend_from_slice(&samples[..count]);
            samples = &samples[count..];
            if self.pending.len() == self.step {
                self.values.push(measure(&self.pending)?);
                self.pending.clear();
            }
        }
        Ok(())
    }
    pub(crate) fn finish(mut self) -> Result<Vec<f32>, RenderBlocker> {
        if let Some(measure) = &mut self.measure
            && !self.pending.is_empty()
        {
            self.values.push(measure(&self.pending)?);
        }
        Ok(self.values)
    }
}

/// The interpolation filter `ebur128` 0.1.11 measures true peaks with, eight outputs at a time.
/// Every output adds its taps in the same order, so the peaks keep their bits. A test compares
/// the two.
struct PeakFilter<const TAPS: usize, const FACTOR: usize> {
    /// For each interpolated position, the weight of the newest sample first.
    phases: [[f32; TAPS]; FACTOR],
    /// The samples the next output still reaches back to, then the current ones.
    samples: Vec<f32>,
}
impl<const TAPS: usize, const FACTOR: usize> PeakFilter<TAPS, FACTOR> {
    fn new() -> Self {
        use std::f64::consts::{PI, TAU};
        let taps = (TAPS * FACTOR) as f64;
        Self {
            phases: std::array::from_fn(|phase| {
                std::array::from_fn(|tap| {
                    let position = (tap * FACTOR + phase) as f64;
                    let window = 0.5 * (1.0 - (TAU * position / taps).cos());
                    let distance = position - taps / 2.0;
                    if distance == 0.0 {
                        window as f32
                    } else {
                        let angle = distance * PI / FACTOR as f64;
                        (window * angle.sin() / angle) as f32
                    }
                })
            }),
            samples: vec![0.0; TAPS - 1],
        }
    }
    fn peak(&mut self, step: &[f32]) -> f32 {
        const LANES: usize = 8;
        let mut peaks = [0.0_f32; LANES];
        let mut raise = |values: [f32; LANES]| {
            for (peak, value) in peaks.iter_mut().zip(values) {
                *peak = peak.max(value.abs());
            }
        };
        let (blocks, rest) = step.as_chunks::<LANES>();
        blocks.iter().for_each(|block| raise(*block));
        rest.iter().for_each(|sample| raise([*sample; LANES]));
        self.samples.extend_from_slice(step);
        for phase in &self.phases {
            let mut start = 0;
            while let Some(window) = self.samples.get(start..start + TAPS - 1 + LANES) {
                let mut sums = [0.0_f32; LANES];
                for (tap, weight) in phase.iter().enumerate() {
                    let samples = &window[TAPS - 1 - tap..][..LANES];
                    sums = std::array::from_fn(|lane| sums[lane] + samples[lane] * weight);
                }
                raise(sums);
                start += LANES;
            }
            while let Some(window) = self.samples.get(start..start + TAPS) {
                let newest_first = window.iter().rev();
                let sum = phase
                    .iter()
                    .zip(newest_first)
                    .fold(0.0, |sum, (weight, sample)| sum + sample * weight);
                raise([sum; LANES]);
                start += 1;
            }
        }
        self.samples.drain(..step.len());
        peaks.into_iter().fold(0.0, f32::max)
    }
}
fn failed(error: ebur128::Error) -> RenderBlocker {
    RenderBlocker(format!("Could not measure loudness: {error}"))
}

impl LoudnessProfile {
    /// Joins what an energy and a true peak meter measured on the same samples.
    pub(crate) fn new(
        fingerprint: &str,
        grid: SourceTimebase,
        energies: Vec<f32>,
        peaks: Vec<f32>,
    ) -> Self {
        Self {
            fingerprint: fingerprint.into(),
            grid,
            steps: energies
                .into_iter()
                .zip(peaks)
                .map(|(energy, peak)| Step { energy, peak })
                .collect(),
        }
    }
    /// A digest line, then every step. The digest also covers the recipe and the source.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let steps: Vec<u8> = self
            .steps
            .iter()
            .flat_map(|step| [step.energy, step.peak])
            .flat_map(f32::to_le_bytes)
            .collect();
        let mut bytes = digest(&self.fingerprint, self.grid, &steps).into_bytes();
        bytes.extend(steps);
        bytes
    }
    /// `None` for anything but intact bytes of this source and recipe.
    pub(crate) fn from_bytes(
        bytes: &[u8],
        fingerprint: &str,
        grid: SourceTimebase,
    ) -> Option<Self> {
        let (saved, steps) = bytes.split_at_checked(64)?;
        if saved != digest(fingerprint, grid, steps).as_bytes() {
            return None;
        }
        Some(Self {
            fingerprint: fingerprint.into(),
            grid,
            steps: steps
                .as_chunks::<8>()
                .0
                .iter()
                .map(|&[a, b, c, d, e, f, g, h]| Step {
                    energy: f32::from_le_bytes([a, b, c, d]),
                    peak: f32::from_le_bytes([e, f, g, h]),
                })
                .collect(),
        })
    }
    /// Gated loudness of the steps this track owns, joined as if everything else was cut out.
    fn speech_lufs(
        &self,
        ownership: &TemporalOwnership,
        track: usize,
    ) -> Result<Option<f64>, RenderBlocker> {
        let length = step_frames(self.grid.sample_rate) as u64;
        let duration = self.grid.duration()?;
        let mut speech = vec![];
        let mut regions = ownership.regions().iter().peekable();
        while let Some(region) = regions.next() {
            if region.states[track] != TemporalTrackState::Owned || region.start >= duration {
                continue;
            }
            let mut end = region.end;
            while let Some(next) =
                regions.next_if(|next| next.states[track] == TemporalTrackState::Owned)
            {
                end = next.end;
            }
            let first = self.grid.frame_at_time(region.start, Rounding::Ceil)?;
            let last = self
                .grid
                .frame_at_time(end.min(duration), Rounding::Floor)?;
            let steps = first.div_ceil(length) as usize..(last / length) as usize;
            speech.extend(self.steps.get(steps).unwrap_or_default());
        }
        Ok(integrated(&speech))
    }
    /// Highest true peak left after the envelope, in dB.
    fn peak_db(&self, envelope: &AutomaticEnvelope) -> Result<f64, RenderBlocker> {
        let length = step_frames(self.grid.sample_rate) as u64;
        let mut highest = 0.0_f32;
        for (index, step) in self.steps.iter().enumerate() {
            // The envelope never raises, so a lower step cannot win.
            if step.peak <= highest {
                continue;
            }
            let start = index as u64 * length;
            let end = (start + length).min(self.grid.frame_count);
            let gain = envelope.gain_bounds_time(
                self.grid.time_at_frame(start, Rounding::Floor)?,
                self.grid.time_at_frame(end, Rounding::Ceil)?,
            );
            highest = highest.max(step.peak * gain.map_or(1.0, |(_, high)| high));
        }
        Ok(decibels(f64::from(highest)))
    }
}
fn digest(fingerprint: &str, grid: SourceTimebase, steps: &[u8]) -> String {
    let mut bytes = format!(
        "{LEVEL_MATCH_RECIPE}/{fingerprint}/{}/{}/",
        grid.sample_rate, grid.frame_count
    )
    .into_bytes();
    bytes.extend(steps);
    crate::storage::sha256_hex(bytes)
}

/// BS.1770 integrated loudness: 400 ms blocks above -70 LUFS and above their mean less 10 LU.
fn integrated(steps: &[Step]) -> Option<f64> {
    let blocks: Vec<f64> = steps
        .windows(BLOCK_STEPS)
        .map(|block| block.iter().map(|s| f64::from(s.energy)).sum::<f64>() / BLOCK_STEPS as f64)
        .collect();
    let mean_above = |gate: f64| {
        let (sum, count) = blocks
            .iter()
            .filter(|&&block| block > gate)
            .fold((0.0, 0), |(sum, count), block| (sum + block, count + 1));
        (count > 0).then(|| (sum / f64::from(count), count as usize))
    };
    let absolute = energy(-70.0);
    let (loose, _) = mean_above(absolute)?;
    let (mean, count) = mean_above(absolute.max(loose / 10.0))?;
    (count >= MIN_BLOCKS).then(|| ebur128::energy_to_loudness(mean))
}

/// Gains that bring each `(loudness, peak)` to one target, low enough that no peak passes the
/// ceiling. There is no limiter, so one peaky track lowers everyone and all stay equal.
fn matched_gains(tracks: &[Option<(f64, f64)>]) -> Vec<Option<f64>> {
    let raise = |target: f64, lufs: f64| (target - lufs).min(MAX_RAISE_DB);
    let target = tracks
        .iter()
        .flatten()
        .filter(|(lufs, peak)| peak + raise(TARGET_LUFS, *lufs) > PEAK_CEILING_DB)
        .map(|(lufs, peak)| lufs + PEAK_CEILING_DB - peak)
        .fold(TARGET_LUFS, f64::min);
    tracks
        .iter()
        .map(|track| track.map(|(lufs, _)| raise(target, lufs)))
        .collect()
}

/// Evaluate every track's level from the ownership and envelopes that are being applied.
pub(crate) fn match_levels<'a>(
    ownership: &TemporalOwnership,
    tracks: impl IntoIterator<Item = (TrackId, &'a LoudnessProfile, &'a AutomaticEnvelope)>,
) -> Result<Vec<TrackLevel>, RenderBlocker> {
    let measured = tracks
        .into_iter()
        .map(|(id, profile, envelope)| {
            let track = ownership
                .tracks
                .iter()
                .position(|track| *track == id)
                .ok_or_else(|| RenderBlocker("Unknown level track.".into()))?;
            profile
                .speech_lufs(ownership, track)?
                .map(|lufs| Ok((lufs, profile.peak_db(envelope)?)))
                .transpose()
        })
        .collect::<Result<Vec<_>, RenderBlocker>>()?;
    Ok(measured
        .iter()
        .zip(matched_gains(&measured))
        .map(|(measured, gain)| TrackLevel {
            speech_lufs: measured.map(|(lufs, _)| lufs as f32),
            gain_db: gain.map(|gain| gain as f32),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(rate: u32, samples: &[f32], packet: usize) -> LoudnessProfile {
        let [energies, peaks] =
            [StepMeter::energy(rate), StepMeter::true_peak(rate)].map(|mut m| {
                for packet in samples.chunks(packet) {
                    m.feed(packet).unwrap();
                }
                m.finish().unwrap()
            });
        let grid = SourceTimebase::new(rate, samples.len() as u64).unwrap();
        LoudnessProfile::new("source", grid, energies, peaks)
    }
    fn sine(rate: u32, hz: f64, amplitude: f64, seconds: f64) -> Vec<f32> {
        (0..(f64::from(rate) * seconds) as usize)
            .map(|i| {
                let phase = std::f64::consts::TAU * hz * i as f64 / f64::from(rate);
                (phase.sin() * amplitude) as f32
            })
            .collect()
    }

    #[test]
    fn the_bs1770_reference_tone_reads_minus_3_01_at_every_rate() {
        for rate in [16_000, 44_100, 48_000, 96_000] {
            let tone = profile(rate, &sine(rate, 997.0, 1.0, 5.0), 4_001);
            let lufs = integrated(&tone.steps).unwrap();
            assert!((lufs + 3.01).abs() < 0.05, "{rate} Hz reads {lufs}");
        }
    }

    #[test]
    fn true_peaks_have_the_bits_of_ebur128_at_every_oversampling() {
        let mut noise = 7_u32;
        let samples: Vec<f32> = (0..50_003)
            .map(|i| {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (noise >> 8) as f32 / 8_388_608.0 * (i as f32 * 0.001).sin()
            })
            .collect();
        for rate in [16_000, 44_100, 48_000, 96_000, 192_000] {
            let mut meter =
                ebur128::EbuR128::new(1, rate, ebur128::Mode::M | ebur128::Mode::TRUE_PEAK)
                    .unwrap();
            let expected: Vec<_> = samples
                .chunks(step_frames(rate))
                .map(|step| {
                    meter.add_frames_f32(step).unwrap();
                    (meter.prev_true_peak(0).unwrap() as f32).to_bits()
                })
                .collect();
            let measured = profile(rate, &samples, 4_097).steps;
            let measured: Vec<_> = measured.iter().map(|step| step.peak.to_bits()).collect();
            assert_eq!(measured, expected, "{rate}");
        }
    }

    #[test]
    fn quiet_blocks_are_gated_and_short_or_silent_speech_is_not_measured() {
        let mut samples = sine(48_000, 997.0, 0.1, 5.0);
        let alone = integrated(&profile(48_000, &samples, 48_000).steps).unwrap();
        samples.extend(sine(48_000, 997.0, 0.001, 20.0));
        let with_pause = integrated(&profile(48_000, &samples, 48_000).steps).unwrap();
        assert!((alone - with_pause).abs() < 0.2, "{alone} {with_pause}");

        for samples in [sine(48_000, 997.0, 0.1, 3.0), vec![0.0; 480_000]] {
            assert_eq!(integrated(&profile(48_000, &samples, 999).steps), None);
        }
        assert!(profile(4_000, &[0.5; 40_000], 999).steps.is_empty());
    }

    #[test]
    fn peaks_between_samples_and_in_the_unfinished_last_step_count() {
        // A quarter-rate sine sampled 45 degrees off its crests: samples reach only 0.707.
        let mut samples: Vec<f32> = (0..48_000)
            .map(|i| (std::f64::consts::FRAC_PI_4 * f64::from(2 * i + 1)).sin() as f32)
            .collect();
        let peak = |samples: &[f32]| {
            let steps = profile(48_000, samples, 4_096).steps;
            (steps.len(), steps.last().unwrap().peak)
        };
        let (count, inter_sample) = peak(&samples);
        assert_eq!(count, 10);
        assert!((decibels(f64::from(inter_sample))).abs() < 0.3);
        samples.extend([0.0, 0.0, -1.5, 0.0]);
        let (count, last) = peak(&samples);
        assert_eq!(count, 11);
        assert!(last >= 1.5);
    }

    #[test]
    fn everyone_reaches_the_target_and_an_almost_silent_mic_is_raised_only_so_far() {
        let gains = matched_gains(&[Some((-31.0, -20.0)), Some((-12.0, -4.0)), None]);
        assert_eq!(gains, [Some(12.0), Some(-7.0), None]);
        // The bounded raise keeps its peak under the ceiling, so it lowers nobody else.
        let gains = matched_gains(&[Some((-65.0, -40.0)), Some((-25.0, -10.0))]);
        assert_eq!(gains, [Some(24.0), Some(6.0)]);
    }

    #[test]
    fn one_peaky_track_lowers_every_track_together() {
        let tracks = [(-30.0, -6.0), (-22.0, -10.0), (-15.0, -3.0)];
        let gains = matched_gains(&tracks.map(Some));
        assert_eq!(gains[0], Some(5.0), "stops at the ceiling");
        for ((lufs, peak), gain) in tracks.into_iter().zip(gains) {
            assert_eq!(lufs + gain.unwrap(), -25.0);
            assert!(peak + gain.unwrap() <= PEAK_CEILING_DB);
        }
    }

    #[test]
    fn saved_profiles_return_only_intact_for_the_same_source() {
        let measured = profile(48_000, &sine(48_000, 997.0, 0.5, 1.05), 4_096);
        let bytes = measured.to_bytes();
        let read = |bytes: &[u8], source| LoudnessProfile::from_bytes(bytes, source, measured.grid);
        assert_eq!(read(&bytes, "source"), Some(measured.clone()));
        assert_eq!(read(&bytes, "other"), None);
        assert_eq!(read(&bytes[..bytes.len() - 8], "source"), None);
        assert_eq!(read(b"", "source"), None);
    }
}
