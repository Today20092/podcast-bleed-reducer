//! Speech-band level and inter-microphone correlation facts in 32 ms frames.
use crate::{RenderBlocker, storage::check_cancelled};
use std::sync::atomic::AtomicBool;

const BAND_FRAME: usize = 256; // 32 ms at 8 kHz.
const BLOCK_FRAMES: usize = 8;
const MAX_LAG: isize = 96; // 12 ms at 8 kHz, either polarity and direction.

#[derive(Debug)]
pub(crate) struct PairFacts {
    pub(crate) a: usize,
    pub(crate) b: usize,
    pub(crate) explained: Vec<f32>,
}

#[derive(Debug)]
pub(crate) struct SpeechBandFacts {
    pub(crate) levels: Vec<Vec<f32>>,
    pub(crate) pairs: Vec<PairFacts>,
}

impl SpeechBandFacts {
    pub(crate) fn levels(&self, track: usize) -> &[f32] {
        &self.levels[track]
    }
    pub(crate) fn explained_correlation(&self, a: usize, b: usize) -> Option<&[f32]> {
        self.pairs
            .iter()
            .find(|pair| (pair.a == a && pair.b == b) || (pair.a == b && pair.b == a))
            .map(|pair| pair.explained.as_slice())
    }
    #[cfg(test)]
    pub(crate) fn prepare(
        tracks: &[&[f32]],
        cancelled: Option<&AtomicBool>,
    ) -> Result<Self, RenderBlocker> {
        Self::prepare_blocks(
            tracks.len(),
            tracks[0].len(),
            48_000,
            cancelled,
            |track, start, end| Ok(tracks[track][start..end].to_vec()),
        )
    }

    pub(crate) fn prepare_analysis_tracks(
        tracks: &[crate::PreparedAnalysisAudio],
        cancelled: Option<&AtomicBool>,
    ) -> Result<Self, RenderBlocker> {
        Self::prepare_blocks(
            tracks.len(),
            tracks
                .iter()
                .map(|track| track.identity.frame_count as usize)
                .max()
                .unwrap_or(0),
            16_000,
            cancelled,
            |track, start, end| {
                let available = tracks[track].identity.frame_count as usize;
                let mut samples =
                    tracks[track].read_frames(start.min(available)..end.min(available))?;
                // Analysis-only boundary extension, never a change to source PCM.
                samples.resize(end - start, 0.0);
                Ok(samples)
            },
        )
    }

    fn prepare_blocks(
        track_count: usize,
        sample_count: usize,
        sample_rate: u32,
        cancelled: Option<&AtomicBool>,
        mut read: impl FnMut(usize, usize, usize) -> Result<Vec<f32>, RenderBlocker>,
    ) -> Result<Self, RenderBlocker> {
        let source_frame = sample_rate as usize * 32 / 1000;
        let decimation = sample_rate as usize / 8_000;
        let frames = sample_count.div_ceil(source_frame);
        let mut levels = vec![Vec::with_capacity(frames); track_count];
        let mut pairs: Vec<_> = (0..track_count)
            .flat_map(|a| {
                (a + 1..track_count).map(move |b| PairFacts {
                    a,
                    b,
                    explained: Vec::with_capacity(frames),
                })
            })
            .collect();
        let mut filters: Vec<_> = (0..track_count)
            .map(|_| BandFilter::new(sample_rate))
            .collect();
        // Only a 256 ms filtered block is live. No full-session sidechain PCM.
        for start in (0..sample_count).step_by(source_frame * BLOCK_FRAMES) {
            check_cancelled(cancelled)?;
            let end = (start + source_frame * BLOCK_FRAMES).min(sample_count);
            let band: Vec<Vec<f32>> = filters
                .iter_mut()
                .enumerate()
                .map(|(track, filter)| -> Result<Vec<f32>, RenderBlocker> {
                    let samples = read(track, start, end)?;
                    let filtered: Vec<_> = samples
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &x)| {
                            let y = filter.sample(x);
                            (i % decimation == 0).then_some(y)
                        })
                        .collect();
                    levels[track].extend(filtered.chunks(BAND_FRAME).map(|frame| {
                        (10.0
                            * (frame.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>()
                                / frame.len() as f64)
                                .max(1e-12)
                                .log10()) as f32
                    }));
                    Ok(filtered)
                })
                .collect::<Result<_, _>>()?;
            if band.iter().flatten().any(|x| !x.is_finite()) {
                return Err(RenderBlocker(
                    "speech-band preparation produced nonfinite evidence".into(),
                ));
            }
            for pair in &mut pairs {
                check_cancelled(cancelled)?;
                let a = &band[pair.a];
                let b = &band[pair.b];
                // ponytail: one lag per 256 ms block; faster-moving microphones
                // need shorter blocks or multiple lag candidates.
                let lag = (-MAX_LAG..=MAX_LAG)
                    .map(|lag| (lag, correlation(a, b, 0, a.len(), lag, 16)))
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or(0, |(lag, _)| lag);
                for frame in 0..a.len().div_ceil(BAND_FRAME) {
                    let left = (frame * BAND_FRAME).saturating_sub(BAND_FRAME);
                    let right = ((frame + 2) * BAND_FRAME).min(a.len());
                    let explained = (lag - 1..=lag + 1)
                        .map(|l| correlation(a, b, left, right, l, 1))
                        .fold(0.0_f32, f32::max);
                    pair.explained.push(explained);
                }
            }
        }
        if levels.iter().flatten().any(|x| !x.is_finite()) {
            return Err(RenderBlocker("speech-band levels are nonfinite".into()));
        }
        Ok(Self { levels, pairs })
    }
}

fn correlation(a: &[f32], b: &[f32], start: usize, end: usize, lag: isize, step: usize) -> f32 {
    let start = start.max((-lag).max(0) as usize);
    let end = end.min(b.len().saturating_sub(lag.max(0) as usize));
    if end.saturating_sub(start) < 32 {
        return 0.0;
    }
    let (mut xx, mut yy, mut xy) = (0.0_f64, 0.0_f64, 0.0_f64);
    for i in (start..end).step_by(step) {
        let (x, y) = (f64::from(a[i]), f64::from(b[(i as isize + lag) as usize]));
        xx += x * x;
        yy += y * y;
        xy += x * y;
    }
    (xy * xy / (xx * yy).max(1e-30)).clamp(0.0, 1.0) as f32
}

struct BandFilter {
    high: Biquad,
    low: Biquad,
}

impl BandFilter {
    fn new(sample_rate: u32) -> Self {
        Self {
            high: Biquad::new(150.0, true, sample_rate),
            low: Biquad::new(3000.0, false, sample_rate),
        }
    }
    fn sample(&mut self, x: f32) -> f32 {
        self.low.sample(self.high.sample(x))
    }
}

struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    state: [f32; 2],
}

impl Biquad {
    fn new(hz: f32, high: bool, sample_rate: u32) -> Self {
        let w = std::f32::consts::TAU * hz / sample_rate as f32;
        let c = w.cos();
        let alpha = w.sin() / 2.0_f32.sqrt();
        let b = if high {
            [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0]
        } else {
            [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0]
        };
        Self {
            b: b.map(|v| v / (1.0 + alpha)),
            a: [-2.0 * c / (1.0 + alpha), (1.0 - alpha) / (1.0 + alpha)],
            state: [0.0; 2],
        }
    }
    fn sample(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.state[0];
        self.state[0] = self.b[1] * x - self.a[0] * y + self.state[1];
        self.state[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}
