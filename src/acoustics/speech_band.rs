//! Speech-band level and inter-microphone correlation facts in 32 ms frames.
use crate::{RenderBlocker, parallel::try_map, storage::check_cancelled};
use std::{ops::Range, sync::atomic::AtomicBool};

const BAND_FRAME: usize = 256; // 32 ms at 8 kHz.
const BLOCK_FRAMES: usize = 8;
/// Blocks filtered and correlated together; about 65 s, so fan-out costs stay negligible.
const BATCH_BLOCKS: usize = 256;
/// Blocks one worker correlates at a time.
const PAIR_BLOCKS: usize = 8;
const MAX_LAG: isize = 96; // 12 ms at 8 kHz, either polarity and direction.
const MIN_BLOCK_POWER: f64 = 1e-10;
const MIN_DELAY_CORR: f32 = 0.25;
#[cfg(test)]
const BAND_SAMPLE_RATE_HZ: f32 = 8_000.0;

#[derive(Debug)]
pub(crate) struct PairFacts {
    pub(crate) a: usize,
    pub(crate) b: usize,
    pub(crate) explained: Vec<f32>,
    /// Signed 8 kHz arrival delay per 256 ms block: positive means `a` heard the sound before `b`.
    /// `None` marks silence, weak correlation, or a peak pinned at ±`MAX_LAG`.
    pub(crate) block_lags: Vec<Option<i16>>,
}

#[derive(Debug)]
pub(crate) struct SpeechBandFacts {
    pub(crate) levels: Vec<Vec<f32>>,
    pub(crate) pairs: Vec<PairFacts>,
}

impl SpeechBandFacts {
    /// Frames in one arrival-delay block.
    pub(crate) const BLOCK_FRAMES: usize = BLOCK_FRAMES;
    pub(crate) fn levels(&self, track: usize) -> &[f32] {
        &self.levels[track]
    }
    fn pair_index(&self, a: usize, b: usize) -> usize {
        assert_ne!(a, b, "pair query requires two distinct tracks");
        let (a, b) = (a.min(b), a.max(b));
        let index = a * self.levels.len() - a * (a + 1) / 2 + b - a - 1;
        debug_assert_eq!((self.pairs[index].a, self.pairs[index].b), (a, b));
        index
    }
    /// Per-frame correlation of two different tracks, in either order.
    pub(crate) fn explained_correlation(&self, a: usize, b: usize) -> &[f32] {
        &self.pairs[self.pair_index(a, b)].explained
    }
    /// Number of 256 ms arrival-delay blocks covering the shortest/shared frame grid.
    #[cfg(test)]
    pub(crate) fn block_count(&self) -> usize {
        self.levels
            .first()
            .map_or(0, |row| row.len().div_ceil(BLOCK_FRAMES))
    }
    /// Signed arrival delay in 8 kHz samples for `block`: positive means `a` heard before `b`.
    /// Returns `None` for unusable blocks (silence, weak correlation, edge peak, or out of range).
    pub(crate) fn arrival_delay_samples(&self, a: usize, b: usize, block: usize) -> Option<i16> {
        let lag = self.pairs[self.pair_index(a, b)]
            .block_lags
            .get(block)
            .copied()
            .flatten()?;
        if a < b { Some(lag) } else { lag.checked_neg() }
    }
    /// Signed arrival delay in milliseconds for `block`: positive means `a` heard before `b`.
    #[cfg(test)]
    pub(crate) fn arrival_delay_ms(&self, a: usize, b: usize, block: usize) -> Option<f32> {
        self.arrival_delay_samples(a, b, block)
            .map(|samples| f32::from(samples) * (1000.0 / BAND_SAMPLE_RATE_HZ))
    }
    /// Signed arrival delay in 8 kHz samples covering 32 ms `frame`.
    #[cfg(test)]
    pub(crate) fn arrival_delay_at_frame(&self, a: usize, b: usize, frame: usize) -> Option<i16> {
        self.arrival_delay_samples(a, b, frame / BLOCK_FRAMES)
    }
    #[cfg(test)]
    pub(crate) fn prepare(
        tracks: &[&[f32]],
        cancelled: Option<&AtomicBool>,
    ) -> Result<Self, RenderBlocker> {
        Self::prepare_blocks(
            tracks.to_vec(),
            tracks.first().map_or(0, |track| track.len()),
            48_000,
            cancelled,
            |track, range, use_samples| {
                use_samples(&track[range]);
                Ok(())
            },
        )
    }

    pub(crate) fn prepare_analysis_tracks(
        tracks: &[crate::PreparedAnalysisAudio],
        cancelled: Option<&AtomicBool>,
    ) -> Result<Self, RenderBlocker> {
        Self::prepare_blocks(
            tracks
                .iter()
                .map(crate::PreparedAnalysisAudio::reader)
                .collect::<Result<_, _>>()?,
            tracks
                .iter()
                .map(|track| track.identity.frame_count as usize)
                .max()
                .unwrap_or(0),
            16_000,
            cancelled,
            |reader, range, use_samples| {
                use_samples(reader.read_padded(range)?);
                Ok(())
            },
        )
    }

    fn prepare_blocks<T: Send>(
        tracks: Vec<T>,
        sample_count: usize,
        sample_rate: u32,
        cancelled: Option<&AtomicBool>,
        read: impl Fn(&mut T, Range<usize>, &mut dyn FnMut(&[f32])) -> Result<(), RenderBlocker> + Sync,
    ) -> Result<Self, RenderBlocker> {
        struct Track<T> {
            audio: T,
            filter: BandFilter,
            /// The current batch, one vector per block.
            band: Vec<Vec<f32>>,
            levels: Vec<f32>,
        }
        let track_count = tracks.len();
        let source_frame = sample_rate as usize * 32 / 1000;
        let decimation = sample_rate as usize / 8_000;
        let frames = sample_count.div_ceil(source_frame);
        let mut tracks: Vec<_> = tracks
            .into_iter()
            .map(|audio| Track {
                audio,
                filter: BandFilter::new(sample_rate),
                band: vec![],
                levels: Vec::with_capacity(frames),
            })
            .collect();
        let mut pairs: Vec<_> = (0..track_count)
            .flat_map(|a| {
                (a + 1..track_count).map(move |b| PairFacts {
                    a,
                    b,
                    explained: Vec::with_capacity(frames),
                    block_lags: Vec::with_capacity(frames.div_ceil(BLOCK_FRAMES)),
                })
            })
            .collect();
        let block = source_frame * BLOCK_FRAMES;
        // Only one filtered batch is live. No full-session sidechain PCM.
        for batch in (0..sample_count).step_by(block * BATCH_BLOCKS) {
            let batch_end = (batch + block * BATCH_BLOCKS).min(sample_count);
            try_map(&mut tracks, |track| {
                track.band.clear();
                for start in (batch..batch_end).step_by(block) {
                    check_cancelled(cancelled)?;
                    let end = (start + block).min(batch_end);
                    let mut filtered = Vec::with_capacity((end - start).div_ceil(decimation));
                    read(&mut track.audio, start..end, &mut |samples| {
                        filtered.extend(samples.iter().enumerate().filter_map(|(i, &x)| {
                            let y = track.filter.sample(x);
                            (i % decimation == 0).then_some(y)
                        }));
                    })?;
                    if filtered.iter().any(|x| !x.is_finite()) {
                        return Err(RenderBlocker(
                            "speech-band preparation produced nonfinite evidence".into(),
                        ));
                    }
                    track
                        .levels
                        .extend(filtered.chunks(BAND_FRAME).map(|frame| {
                            (10.0
                                * (frame.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>()
                                    / frame.len() as f64)
                                    .max(1e-12)
                                    .log10()) as f32
                        }));
                    track.band.push(filtered);
                }
                Ok(())
            })?;
            let bands: Vec<_> = tracks.iter().map(|track| &track.band).collect();
            let work: Vec<_> = pairs
                .iter()
                .enumerate()
                .flat_map(|(index, pair)| {
                    let (a, b) = (bands[pair.a], bands[pair.b]);
                    a.chunks(PAIR_BLOCKS)
                        .zip(b.chunks(PAIR_BLOCKS))
                        .map(move |blocks| (index, blocks))
                })
                .collect();
            // Even two microphones must supply independent work for a long recording.
            #[cfg(test)]
            assert_eq!(
                work.len(),
                pairs.len() * (batch_end - batch).div_ceil(8 * block)
            );
            let correlated = try_map(work, |(index, (a, b))| {
                let mut explained = Vec::with_capacity(PAIR_BLOCKS * BLOCK_FRAMES);
                let mut block_lags = Vec::with_capacity(PAIR_BLOCKS);
                for (a, b) in a.iter().zip(b) {
                    check_cancelled(cancelled)?;
                    // ponytail: one lag per 256 ms block; faster-moving microphones
                    // need shorter blocks or multiple lag candidates.
                    let mut lag = 0;
                    let mut lag_corr = f32::NEG_INFINITY;
                    let mut top = [(0_isize, f32::NEG_INFINITY); 4];
                    for candidate in -MAX_LAG..=MAX_LAG {
                        let corr = correlation(a, b, 0, a.len(), candidate, 16);
                        // Match `Iterator::max_by`'s last-equal-max tie-break for `explained`.
                        if corr.total_cmp(&lag_corr) != std::cmp::Ordering::Less {
                            lag = candidate;
                            lag_corr = corr;
                        }
                        if corr.is_finite() && corr > top[3].1 {
                            top[3] = (candidate, corr);
                            top.sort_by(|x, y| y.1.total_cmp(&x.1));
                        }
                    }
                    let candidates: [isize; 4] = top.map(|(candidate, _)| candidate);
                    for frame in 0..a.len().div_ceil(BAND_FRAME) {
                        let left = (frame * BAND_FRAME).saturating_sub(BAND_FRAME);
                        let right = ((frame + 2) * BAND_FRAME).min(a.len());
                        explained.push(
                            (lag - 1..=lag + 1)
                                .map(|l| correlation(a, b, left, right, l, 1))
                                .fold(0.0_f32, f32::max),
                        );
                    }
                    block_lags.push(refine_block_lag(a, b, &candidates));
                }
                Ok((index, explained, block_lags))
            })?;
            for (index, explained, block_lags) in correlated {
                pairs[index].explained.extend(explained);
                pairs[index].block_lags.extend(block_lags);
            }
        }
        let levels: Vec<_> = tracks.into_iter().map(|track| track.levels).collect();
        if levels.iter().flatten().any(|x| !x.is_finite()) {
            return Err(RenderBlocker("speech-band levels are nonfinite".into()));
        }
        Ok(Self { levels, pairs })
    }
}

#[cfg(test)]
fn estimate_block_lag(a: &[f32], b: &[f32]) -> Option<i16> {
    let mut top = [(0_isize, f32::NEG_INFINITY); 4];
    for candidate in -MAX_LAG..=MAX_LAG {
        let corr = correlation(a, b, 0, a.len(), candidate, 16);
        if corr.is_finite() && corr > top[3].1 {
            top[3] = (candidate, corr);
            top.sort_by(|x, y| y.1.total_cmp(&x.1));
        }
    }
    let candidates: [isize; 4] = top.map(|(candidate, _)| candidate);
    refine_block_lag(a, b, &candidates)
}

fn refine_block_lag(a: &[f32], b: &[f32], candidates: &[isize]) -> Option<i16> {
    let common = a.len().min(b.len());
    if common < 32 {
        return None;
    }
    let power = |samples: &[f32]| -> f64 {
        samples
            .iter()
            .take(common)
            .map(|&x| f64::from(x) * f64::from(x))
            .sum::<f64>()
            / common as f64
    };
    if power(a) < MIN_BLOCK_POWER || power(b) < MIN_BLOCK_POWER {
        return None;
    }
    let mut seen = [false; (MAX_LAG * 2 + 1) as usize];
    let mut best = (0_isize, -1.0_f32);
    for &candidate in candidates {
        let left = (candidate - 1).max(-MAX_LAG);
        let right = (candidate + 1).min(MAX_LAG);
        for lag in left..=right {
            let slot = (lag + MAX_LAG) as usize;
            if seen[slot] {
                continue;
            }
            seen[slot] = true;
            let corr = correlation(a, b, 0, common, lag, 1);
            if corr.is_finite() && corr > best.1 {
                best = (lag, corr);
            }
        }
    }
    if !best.1.is_finite() || best.1 < MIN_DELAY_CORR || best.0.abs() == MAX_LAG {
        return None;
    }
    i16::try_from(best.0).ok()
}

fn correlation(a: &[f32], b: &[f32], start: usize, end: usize, lag: isize, step: usize) -> f32 {
    let start = start.max((-lag).max(0) as usize);
    let end = end
        .min(a.len())
        .min(b.len().saturating_sub(lag.max(0) as usize));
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[allow(dead_code)]
    mod fixture {
        use crate as rust_app;
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/common/supervised_fixture.rs"
        ));
    }

    const EXPECTED_PARITY: &[(&str, &str, &str)] = &[
        (
            "echo_300ms",
            "6fd353041535ad9c3ca107558ca9f6970eec1679b6a53f213825e5b00029757c",
            "4069a5cfce24591d3886868ea0004957bf1808f21e883c23452225005362239d",
        ),
        (
            "fixed_channel_latency_5ms",
            "eccc220243138637108147ca03ff6964f6ce31699d132e4d42a9cb13ad4d5a9e",
            "0ef6d8fee2b3f17b15fb78935b9c29b5a7fc49b223c11178462e850985d8afac",
        ),
        (
            "loud_neighbor_1_1x",
            "0c402c12944a99f89eda1fd1e3ac297b8d7124e8fba8f2c155df426f5ac19f17",
            "422258a8bef9d11a0e368c325adf1b294d2a1e3358cd73d702b8e7938eaa33cd",
        ),
        (
            "two_into_third",
            "e68b5e57dc80e439034680b2ad4e7f270cdafa805bda40c70d06d9f58321dc2f",
            "897cc4e72e035d329a18a337c520df6ac027a143b3854f50a5721af1f986a3ba",
        ),
        (
            "moved_mic",
            "56d2ca4d37c445217df0f6bfb9543ab0584309a3b30c63d9de8654bfb03176ee",
            "c7a60b16e7c9e501f61ac24cbec103e9ebb7cf27441748247c10ae47cd1ddc6b",
        ),
        (
            "quiet_overlap_0_08",
            "c5dd7056188aeab72d86d1186ac9a693a13f4d7bd36d7ab340c83b60ef21dd0b",
            "c62e5847ca850ecb961492e585f32b2f35ec9678253dbf3a9ec7cbb44ba60df4",
        ),
    ];

    struct SplitMix64(u64);
    impl SplitMix64 {
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        fn next_f32(&mut self) -> f32 {
            ((self.next_u64() >> 40) as f32) / ((1_u32 << 24) as f32) * 2.0 - 1.0
        }
        fn range_isize(&mut self, low: isize, high: isize) -> isize {
            let span = (high - low + 1) as u64;
            low + (self.next_u64() % span) as isize
        }
    }

    /// Independent brute-force `step = 1` cross-correlation reference model.
    fn reference_block_lag(a: &[f32], b: &[f32]) -> Option<i16> {
        let common = a.len().min(b.len());
        if common < 32 {
            return None;
        }
        let power = |xs: &[f32]| -> f64 {
            xs.iter()
                .take(common)
                .map(|&x| f64::from(x) * f64::from(x))
                .sum::<f64>()
                / common as f64
        };
        if power(a) < MIN_BLOCK_POWER || power(b) < MIN_BLOCK_POWER {
            return None;
        }
        let mut best = (0_isize, -1.0_f32);
        for lag in -MAX_LAG..=MAX_LAG {
            let corr = correlation(a, b, 0, common, lag, 1);
            if corr.is_finite() && corr > best.1 {
                best = (lag, corr);
            }
        }
        if !best.1.is_finite() || best.1 < MIN_DELAY_CORR || best.0.abs() == MAX_LAG {
            return None;
        }
        i16::try_from(best.0).ok()
    }

    fn shift_copy(source: &[f32], lag: isize, gain: f32) -> Vec<f32> {
        let mut out = vec![0.0_f32; source.len()];
        for (i, slot) in out.iter_mut().enumerate() {
            let src = i as isize - lag;
            if (0..source.len() as isize).contains(&src) {
                *slot = source[src as usize] * gain;
            }
        }
        out
    }

    fn check_delay_laws(
        query: &dyn Fn(usize, usize, usize) -> Option<i16>,
        tracks: usize,
        blocks: usize,
    ) -> Result<(), String> {
        for block in 0..blocks {
            for a in 0..tracks {
                for b in 0..tracks {
                    if a == b {
                        continue;
                    }
                    let ab = query(a, b, block);
                    let ba = query(b, a, block);
                    let expected_ba = ab.and_then(i16::checked_neg);
                    if ba != expected_ba {
                        return Err(format!(
                            "antisymmetry violated block={block} ({a},{b})={ab:?} ({b},{a})={ba:?}"
                        ));
                    }
                    if let Some(lag) = ab
                        && (lag == i16::MIN || isize::from(lag).abs() >= MAX_LAG)
                    {
                        return Err(format!(
                            "lag out of strict open range block={block} ({a},{b})={lag}"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn arrival_delay_covers_order_direction_zero_silence_and_out_of_range() {
        let mut rng = SplitMix64(0x1234_5678);
        let len = 48_000 / 2; // 0.5 s at 48 kHz -> ~2 blocks
        let base: Vec<f32> = (0..len).map(|_| rng.next_f32() * 0.2).collect();
        // +24 samples at 8 kHz = +144 samples at 48 kHz.
        let pos = shift_copy(&base, 144, 0.5);
        let inv = shift_copy(&base, -180, -0.4);
        let zero = shift_copy(&base, 0, 0.6);
        let silence = vec![0.0_f32; len];
        let noise: Vec<f32> = (0..len).map(|_| rng.next_f32() * 0.2).collect();
        // Out of range: +110 samples at 8 kHz = +660 samples at 48 kHz.
        let too_far = shift_copy(&base, 660, 0.5);
        let too_far_neg = shift_copy(&base, -660, 0.5);

        let band = SpeechBandFacts::prepare(
            &[
                &base,
                &pos,
                &inv,
                &zero,
                &silence,
                &noise,
                &too_far,
                &too_far_neg,
            ],
            None,
        )
        .unwrap();
        assert_eq!(band.block_count(), 2);
        for block in 0..2 {
            assert_eq!(band.arrival_delay_samples(0, 1, block), Some(24));
            assert_eq!(band.arrival_delay_samples(1, 0, block), Some(-24));
            assert!((band.arrival_delay_ms(0, 1, block).unwrap() - 3.0).abs() <= 0.125);
            assert_eq!(band.arrival_delay_samples(0, 2, block), Some(-30));
            assert_eq!(band.arrival_delay_samples(2, 0, block), Some(30));
            assert_eq!(band.arrival_delay_samples(0, 3, block), Some(0));
            assert_eq!(band.arrival_delay_samples(3, 0, block), Some(0));
            assert_eq!(band.arrival_delay_samples(0, 4, block), None);
            assert_eq!(band.arrival_delay_samples(4, 0, block), None);
            assert_eq!(band.arrival_delay_samples(0, 5, block), None);
            assert_eq!(band.arrival_delay_samples(0, 6, block), None);
            assert_eq!(band.arrival_delay_samples(0, 7, block), None);
        }
        assert_eq!(band.arrival_delay_at_frame(0, 1, 0), Some(24));
        assert_eq!(band.arrival_delay_at_frame(1, 0, BLOCK_FRAMES), Some(-24));
        // i16::MIN stored directly must not panic on reverse lookup.
        let mut edge = SpeechBandFacts::prepare(&[&base, &zero], None).unwrap();
        edge.pairs[0].block_lags[0] = Some(i16::MIN);
        assert_eq!(edge.arrival_delay_samples(1, 0, 0), None);
    }

    #[test]
    fn arrival_delay_parity_and_accuracy_on_room_fixtures() {
        let cases = [
            ("echo_300ms", fixture::echo_session()),
            (
                "fixed_channel_latency_5ms",
                fixture::fixed_channel_latency_session(),
            ),
            ("loud_neighbor_1_1x", fixture::loud_neighbor_session()),
            ("two_into_third", fixture::two_into_third_session()),
            ("moved_mic", fixture::moved_mic_session()),
            ("quiet_overlap_0_08", fixture::quiet_overlap_session(0.08)),
        ];
        for (name, f) in &cases {
            let band = SpeechBandFacts::prepare_analysis_tracks(&f.audio, None).unwrap();
            let (_, expected_band, expected_legacy) = EXPECTED_PARITY
                .iter()
                .find(|(case, ..)| case == name)
                .unwrap();
            // Recorded on Windows x64. Other platforms round the last digit differently.
            if cfg!(all(windows, target_arch = "x86_64")) {
                assert_eq!(
                    band_digest(&band),
                    *expected_band,
                    "{name} speech-band levels/explained diverged"
                );
                assert_eq!(
                    legacy_regions_digest(&f.audio),
                    *expected_legacy,
                    "{name} legacy joint detector diverged"
                );
            }
            check_delay_laws(
                &|a, b, block| band.arrival_delay_samples(a, b, block),
                f.audio.len(),
                band.block_count(),
            )
            .unwrap();
        }
        // Check fixed channel latency fixture: 16 kHz lags (+104, +56) -> 8 kHz (+52, +28).
        let fixed = &cases[1].1;
        let band = SpeechBandFacts::prepare_analysis_tracks(&fixed.audio, None).unwrap();
        let mid_block = |label: &str| {
            let interval = fixed.truth.iter().find(|t| t.label == label).unwrap();
            let mid_tick = interval.start + (interval.end - interval.start) / 2;
            let frame = (mid_tick / crate::OWNERSHIP_FRAME_TICKS) as usize;
            frame / BLOCK_FRAMES
        };
        let d0 = band
            .arrival_delay_samples(0, 1, mid_block("heldout_solo0"))
            .unwrap();
        let d1 = band
            .arrival_delay_samples(0, 1, mid_block("heldout_solo1"))
            .unwrap();
        assert!((d0 - 52).abs() <= 1, "expected ~+52, got {d0}");
        assert!((d1 - 28).abs() <= 1, "expected ~+28, got {d1}");

        for (_, f) in cases {
            std::fs::remove_dir_all(f.root).unwrap();
        }
    }

    #[test]
    fn arrival_delay_oracle_laws_reach_and_calibration() {
        let mut rng = SplitMix64(0x5EED_0003);
        let (mut hit_zero, mut hit_pos, mut hit_neg, mut hit_inv) = (0, 0, 0, 0);
        let (mut hit_silence, mut hit_weak, mut hit_edge, mut hit_partial) = (0, 0, 0, 0);
        let (mut hit_ab, mut hit_ba) = (0, 0);

        for case_idx in 0..220 {
            let block_len = if case_idx % 5 == 0 {
                hit_partial += 1;
                1500
            } else {
                BAND_FRAME * BLOCK_FRAMES
            };
            let mode = case_idx % 7;
            let mut a: Vec<f32> = (0..block_len).map(|_| rng.next_f32() * 0.25).collect();
            let b = match mode {
                0 => {
                    hit_silence += 1;
                    vec![0.0_f32; block_len]
                }
                1 => {
                    hit_weak += 1;
                    (0..block_len).map(|_| rng.next_f32() * 0.25).collect()
                }
                2 => {
                    // Exact edge ±MAX_LAG or out of range (100..=120).
                    let exact_edge = case_idx % 2 == 0;
                    let mag = if exact_edge {
                        MAX_LAG
                    } else {
                        rng.range_isize(MAX_LAG + 4, 120)
                    };
                    let lag = if case_idx % 4 < 2 { mag } else { -mag };
                    let shifted = shift_copy(&a, lag, 0.5);
                    if exact_edge {
                        let raw_peak = (-MAX_LAG..=MAX_LAG)
                            .map(|l| (l, correlation(&a, &shifted, 0, block_len, l, 1)))
                            .max_by(|x, y| x.1.total_cmp(&y.1))
                            .unwrap();
                        if raw_peak.0.abs() == MAX_LAG && raw_peak.1 >= MIN_DELAY_CORR {
                            hit_edge += 1;
                        }
                    }
                    shifted
                }
                3 => {
                    hit_zero += 1;
                    shift_copy(&a, 0, 0.3 + (rng.next_f32().abs()) * 1.2)
                }
                4 => {
                    hit_inv += 1;
                    let lag = rng.range_isize(-60, 60);
                    shift_copy(&a, lag, -0.5)
                }
                _ => {
                    let lag = rng.range_isize(-85, 85);
                    if lag > 0 {
                        hit_pos += 1;
                    } else if lag < 0 {
                        hit_neg += 1;
                    }
                    let gain = 0.05 + rng.next_f32().abs() * 1.95;
                    shift_copy(&a, lag, gain)
                }
            };
            if mode == 0 && case_idx % 14 == 0 {
                a.fill(0.0);
            }
            let prod = estimate_block_lag(&a, &b);
            let ref_lag = reference_block_lag(&a, &b);
            if mode == 2 {
                assert_eq!(
                    prod, None,
                    "out-of-range/edge case {case_idx} must return None"
                );
            } else if mode == 0 || mode == 1 {
                assert_eq!(prod, None, "silence/weak case {case_idx} must return None");
            }
            if let (Some(p), Some(r)) = (prod, ref_lag) {
                assert!(
                    (p - r).abs() <= 1,
                    "case {case_idx}: prod={p} diverged from step=1 ref={r}"
                );
            } else {
                assert_eq!(prod, ref_lag, "case {case_idx}: Option mismatch");
            }
            // Also verify SpeechBandFacts antisymmetry + pair ordering on a 3-track subset.
            if case_idx < 30 {
                let band = SpeechBandFacts {
                    levels: vec![vec![-20.0; BLOCK_FRAMES]; 3],
                    pairs: vec![
                        PairFacts {
                            a: 0,
                            b: 1,
                            explained: vec![0.0; BLOCK_FRAMES],
                            block_lags: vec![prod],
                        },
                        PairFacts {
                            a: 0,
                            b: 2,
                            explained: vec![0.0; BLOCK_FRAMES],
                            block_lags: vec![ref_lag],
                        },
                        PairFacts {
                            a: 1,
                            b: 2,
                            explained: vec![0.0; BLOCK_FRAMES],
                            block_lags: vec![prod.and_then(i16::checked_neg)],
                        },
                    ],
                };
                check_delay_laws(&|x, y, blk| band.arrival_delay_samples(x, y, blk), 3, 1).unwrap();
                hit_ab += usize::from(band.arrival_delay_samples(0, 1, 0) == prod);
                hit_ba += usize::from(
                    band.arrival_delay_samples(1, 0, 0) == prod.and_then(i16::checked_neg),
                );
            }
        }
        assert!(
            hit_zero > 0
                && hit_pos > 0
                && hit_neg > 0
                && hit_inv > 0
                && hit_silence > 0
                && hit_weak > 0
                && hit_edge > 0
                && hit_partial > 0
                && hit_ab > 0
                && hit_ba > 0,
            "oracle reach missing: z={hit_zero} p={hit_pos} n={hit_neg} inv={hit_inv} s={hit_silence} w={hit_weak} e={hit_edge} part={hit_partial} ab={hit_ab} ba={hit_ba}"
        );

        // Calibration mutation checks: verify oracle catches 4 deliberate bugs.
        // 1. Missing sign flip on reverse query (a > b).
        assert!(check_delay_laws(&|_, _, _| Some(12), 2, 1).is_err());
        // 2. Raw max_by without silence rejection returns +MAX_LAG (+96).
        let silent = vec![0.0_f32; 512];
        let mut buggy_lag = (-MAX_LAG..=MAX_LAG)
            .map(|lag| (lag, correlation(&silent, &silent, 0, silent.len(), lag, 16)))
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(lag, _)| lag as i16);
        assert_eq!(buggy_lag, Some(MAX_LAG as i16));
        assert!(
            check_delay_laws(
                &|a, b, _| if a < b {
                    buggy_lag
                } else {
                    buggy_lag.map(|d| -d)
                },
                2,
                1
            )
            .is_err()
        );
        // 3. Sentinel i16::MIN passed through unchecked.
        buggy_lag = Some(i16::MIN);
        assert!(check_delay_laws(&|_, _, _| buggy_lag, 2, 1).is_err());
        // 4. Dropping |lag| == MAX_LAG edge rejection.
        let src: Vec<f32> = (0..2048).map(|_| rng.next_f32() * 0.25).collect();
        let edge_delayed = shift_copy(&src, MAX_LAG, 0.5);
        assert_eq!(estimate_block_lag(&src, &edge_delayed), None);
        let unguarded = (-MAX_LAG..=MAX_LAG)
            .map(|lag| (lag, correlation(&src, &edge_delayed, 0, src.len(), lag, 1)))
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(lag, _)| lag as i16);
        assert!(
            check_delay_laws(
                &|a, b, _| if a < b {
                    unguarded
                } else {
                    unguarded.map(|d| -d)
                },
                2,
                1
            )
            .is_err()
        );
    }

    #[test]
    #[ignore = "Timing and parity snapshot helper for automatic-ownership ticket 03"]
    fn print_speech_band_timing_and_parity() {
        let cases = [
            ("echo_300ms", fixture::echo_session()),
            (
                "fixed_channel_latency_5ms",
                fixture::fixed_channel_latency_session(),
            ),
            ("loud_neighbor_1_1x", fixture::loud_neighbor_session()),
            ("two_into_third", fixture::two_into_third_session()),
            ("moved_mic", fixture::moved_mic_session()),
            ("quiet_overlap_0_08", fixture::quiet_overlap_session(0.08)),
        ];
        for (name, f) in &cases {
            let band = SpeechBandFacts::prepare_analysis_tracks(&f.audio, None).unwrap();
            println!(
                "PARITY {name} band={} legacy={}",
                band_digest(&band),
                legacy_regions_digest(&f.audio)
            );
            for pair in &band.pairs {
                println!(
                    "  PAIR {name} ({},{}) lags={:?}",
                    pair.a, pair.b, pair.block_lags
                );
            }
        }
        let mut runs_ms = Vec::new();
        for run in 0..5 {
            let started = Instant::now();
            for (_, f) in &cases {
                let _band = SpeechBandFacts::prepare_analysis_tracks(&f.audio, None).unwrap();
            }
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            runs_ms.push(elapsed);
            println!("RUN {run} ms={elapsed:.3}");
        }
        runs_ms.sort_by(f64::total_cmp);
        println!("MEDIAN_MS={:.3}", runs_ms[2]);
        for (_, f) in cases {
            std::fs::remove_dir_all(f.root).unwrap();
        }
    }

    fn band_digest(band: &SpeechBandFacts) -> String {
        let mut bytes = Vec::new();
        for row in &band.levels {
            bytes.extend_from_slice(&(row.len() as u64).to_le_bytes());
            for &v in row {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        for pair in &band.pairs {
            bytes.extend_from_slice(&(pair.a as u64).to_le_bytes());
            bytes.extend_from_slice(&(pair.b as u64).to_le_bytes());
            bytes.extend_from_slice(&(pair.explained.len() as u64).to_le_bytes());
            for &v in &pair.explained {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        crate::storage::sha256_hex(&bytes)
    }

    fn legacy_regions_digest(audio: &[crate::PreparedAnalysisAudio]) -> String {
        let joint = crate::legacy::JointFacts::prepare_analysis_tracks(audio, None).unwrap();
        let frames = audio
            .iter()
            .map(|a| (a.identity.frame_count as usize).div_ceil(512))
            .min()
            .unwrap_or(0);
        let sample_count = audio
            .iter()
            .map(|a| a.identity.frame_count as usize)
            .max()
            .unwrap_or(0)
            * 3;
        let facts = crate::vad::DetectorFacts {
            sample_count,
            probabilities: vec![vec![0.9; frames]; audio.len()],
            energies: vec![vec![0.1; frames]; audio.len()],
            noise_floors: vec![-60.0; audio.len()],
        };
        let settings = crate::legacy::OwnershipSettings {
            enabled: true,
            examples: vec![],
            sources: vec![],
        };
        let regions = joint
            .regions(&facts, crate::AutomixParameters::default(), &settings, None)
            .unwrap();
        let rendered = format!("{regions:?}");
        crate::storage::sha256_hex(rendered.as_bytes())
    }
}
