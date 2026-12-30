//! Sparse source-aware envelopes; shared by display, audition and delivery.
use crate::{
    RenderBlocker, Rounding, SourceTimebase, TemporalOwnership, TemporalTrackState, TrackId,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub const EFFECTIVE_ENVELOPE_RECIPE: &str =
    "finite-smootherstep5-zero-fades-mute-live-bounded-gap-source-time-halfopen-v6";

/// The recipe that identifies a sound, with or without level matching.
pub(crate) fn sound_recipe(level_match: bool) -> std::borrow::Cow<'static, str> {
    if level_match {
        format!(
            "{EFFECTIVE_ENVELOPE_RECIPE}/{}",
            crate::speech_level::LEVEL_MATCH_RECIPE
        )
        .into()
    } else {
        EFFECTIVE_ENVELOPE_RECIPE.into()
    }
}

/// Linear attenuation on this envelope's source-frame grid, with project-time queries.
/// Every gain query answers from this curve, between zero and unity. The constant track
/// [`Self::level`] is separate and is part of the processed sound.
/// The current effective-envelope path evaluates the automatic gain curve;
/// legacy point envelopes retain their sample-grid interpolation behavior.
/// See the [effective-envelope contract](https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/effective-envelopes.md).
#[derive(Clone, Debug, PartialEq)]
pub struct GainEnvelope {
    pub(crate) effective: Option<std::sync::Arc<EffectiveTrackEnvelope>>,
    pub(crate) sample_count: usize,
    pub(crate) sample_rate: u32,
    pub(crate) points: Vec<GainPoint>,
    /// Linear track gain from level matching; unity without it.
    pub(crate) level: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GainPoint {
    pub(crate) sample: usize,
    pub(crate) gain: f32,
    pub(crate) alpha: f32,
    pub(crate) target: f32,
}

impl GainPoint {
    fn gain_at(self, sample: usize) -> f32 {
        if self.gain == self.target {
            return self.target;
        }
        let elapsed = sample.saturating_sub(self.sample) as f32;
        self.target + (self.gain - self.target) * (1.0 - self.alpha).powf(elapsed)
    }
}

/// Result of an exact source-frame extrema query with an indexed edge budget.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoundedGainBounds {
    /// Exact lower and upper linear gain in the clipped half-open range.
    Bounds(f32, f32),
    /// The clipped source range is empty or cannot be converted.
    Empty,
    /// The indexed candidate count exceeds the caller's budget.
    TooDense,
}

impl GainEnvelope {
    pub(crate) fn from_effective(
        grid: crate::SourceTimebase,
        effective: std::sync::Arc<EffectiveTrackEnvelope>,
    ) -> Result<Self, RenderBlocker> {
        Ok(Self {
            sample_count: usize::try_from(grid.frame_count)
                .map_err(|_| RenderBlocker("Envelope source is too large.".into()))?,
            sample_rate: grid.sample_rate,
            points: vec![],
            effective: Some(effective),
            level: 1.0,
        })
    }
    /// Construct constant linear gain on a grid of `sample_count` frames at `sample_rate` Hz.
    /// Reject invalid/unrepresentable grids and nonfinite or out-of-range gains (`[0, 1]`).
    pub fn constant_at_rate(
        sample_count: usize,
        sample_rate: u32,
        gain: f32,
    ) -> Result<Self, RenderBlocker> {
        crate::SourceTimebase::new(sample_rate, sample_count as u64)?;
        if !gain.is_finite() || !(0.0..=1.0).contains(&gain) {
            return Err(RenderBlocker(
                "envelope gain must be finite attenuation".into(),
            ));
        }
        Ok(Self {
            effective: None,
            sample_count,
            sample_rate,
            points: vec![GainPoint {
                sample: 0,
                gain,
                alpha: 0.0,
                target: gain,
            }],
            level: 1.0,
        })
    }
    /// Constant linear gain of the whole track from level matching, on top of the curve.
    /// It can exceed unity.
    pub fn level(&self) -> f32 {
        self.level
    }
    /// Frames per second for sample-index queries, independent of the analysis grid.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    /// Exclusive source end in project ticks, rounded up on non-exact grids.
    pub fn duration(&self) -> crate::TimePosition {
        self.source_grid()
            .duration()
            .expect("validated envelope grid")
    }
    /// Coordinate grid for this envelope's sample indices; no resampling is implied.
    pub fn source_grid(&self) -> crate::SourceTimebase {
        crate::SourceTimebase {
            sample_rate: self.sample_rate,
            frame_count: self.sample_count as u64,
        }
    }
    /// Query linear gain at project ticks, returning unity at or beyond the source end.
    /// Effective envelopes evaluate the shared time-domain curve directly; legacy point
    /// envelopes round down to a source frame before using [`Self::gain_at`].
    pub fn gain_at_time(&self, time: crate::TimePosition) -> f32 {
        if let Some(effective) = &self.effective {
            return effective.gain_at_time(time);
        }
        self.source_grid()
            .frame_at_time(time, crate::Rounding::Floor)
            .ok()
            .and_then(|sample| usize::try_from(sample).ok())
            .filter(|&sample| sample < self.sample_count)
            .map_or(1.0, |sample| self.gain_at(sample))
    }
    /// Sampled minimum/maximum for an ordered half-open project-time interval.
    /// Endpoints are capped at the source duration, then start rounds down and end up
    /// before [`Self::gain_bounds`] is queried. `None` means that converted/clipped sample
    /// range is empty or conversion failed. Ordering is checked after conversion, so even
    /// equal off-grid endpoints can cover a sample; validate a time range before calling
    /// when strict time-domain nonemptiness is required.
    pub fn gain_bounds_time(
        &self,
        start: crate::TimePosition,
        end: crate::TimePosition,
    ) -> Option<(f32, f32)> {
        let duration = self.duration();
        let start = usize::try_from(
            self.source_grid()
                .frame_at_time(start.min(duration), crate::Rounding::Floor)
                .ok()?,
        )
        .ok()?;
        let end = usize::try_from(
            self.source_grid()
                .frame_at_time(end.min(duration), crate::Rounding::Ceil)
                .ok()?,
        )
        .ok()?;
        self.gain_bounds(start, end)
    }
    /// Turn consecutive source frames into processed sound: the curve, then the track level.
    pub(crate) fn apply(
        &self,
        sample_rate: u32,
        frame: u64,
        samples: &mut [f32],
        cursor: &mut GainCursor,
    ) -> Result<(), RenderBlocker> {
        self.apply_curve(sample_rate, frame, samples, cursor)?;
        if self.level != 1.0 {
            for sample in samples {
                *sample *= self.level;
            }
        }
        Ok(())
    }
    /// Multiply consecutive frames of a source at `sample_rate` Hz by [`Self::gain_at_time`],
    /// the first being source frame `frame`. Constant spans need one lookup, not one per frame.
    pub(crate) fn apply_curve(
        &self,
        sample_rate: u32,
        mut frame: u64,
        mut samples: &mut [f32],
        cursor: &mut GainCursor,
    ) -> Result<(), RenderBlocker> {
        // Frames are the caller's, so only their conversion to ticks is bounded here.
        let clock = SourceTimebase {
            sample_rate,
            frame_count: u64::MAX,
        };
        let Some(effective) = &self.effective else {
            for sample in samples {
                let time = clock.time_at_frame(frame, Rounding::Floor)?;
                // Past its own grid the envelope is unity, as in `gain_at_time`.
                if let Ok(index) = self.source_grid().frame_at_time(time, Rounding::Floor)
                    && index < self.sample_count as u64
                {
                    *sample *= self.gain_at_sequential(index as usize, cursor);
                }
                frame += 1;
            }
            return Ok(());
        };
        // Whole ticks per frame at every common rate; other rates round each frame.
        let step = crate::TICKS_PER_SECOND
            .is_multiple_of(u64::from(sample_rate.max(1)))
            .then(|| crate::TICKS_PER_SECOND / u64::from(sample_rate.max(1)));
        while !samples.is_empty() {
            let mut time = clock.time_at_frame(frame, Rounding::Floor)?;
            let span = *cursor.seek(effective, time);
            // The first frame at or after a tick is also the first whose floored tick reaches it.
            let count = if cursor.end == u64::MAX {
                samples.len()
            } else {
                let next = crate::timebase::first_frame_at(sample_rate, cursor.end)?;
                usize::try_from(next - frame).map_or(samples.len(), |n| n.min(samples.len()))
            };
            let (current, rest) = samples.split_at_mut(count);
            if let GainSpan::Constant(gain) = span {
                for sample in current {
                    *sample *= gain;
                }
            } else {
                for (index, sample) in current.iter_mut().enumerate() {
                    *sample *= span.gain(time);
                    time = match step {
                        Some(step) => time + step,
                        None => clock.time_at_frame(frame + index as u64 + 1, Rounding::Floor)?,
                    };
                }
            }
            frame += count as u64;
            samples = rest;
        }
        Ok(())
    }
    /// Query the same source-frame coordinate as [`Self::gain_at`], retaining the gain span
    /// between calls for playback.
    /// Effective envelopes return unity after the source; legacy points extrapolate.
    pub fn gain_at_sequential(&self, sample: usize, cursor: &mut GainCursor) -> f32 {
        if let Some(effective) = &self.effective {
            if sample >= self.sample_count {
                return 1.0;
            }
            return self
                .source_grid()
                .time_at_frame(sample as u64, crate::Rounding::Floor)
                .map_or(1.0, |time| cursor.seek(effective, time).gain(time));
        }
        if self.points.is_empty() {
            return 1.0;
        }
        let cursor = &mut cursor.point;
        if *cursor >= self.points.len() || sample < self.points[*cursor].sample {
            *cursor = self
                .points
                .partition_point(|point| point.sample <= sample)
                .saturating_sub(1);
        }
        while *cursor + 1 < self.points.len() && self.points[*cursor + 1].sample <= sample {
            *cursor += 1;
        }
        self.points[*cursor].gain_at(sample)
    }
    #[cfg(test)]
    pub(crate) fn constant(sample_count: usize, gain: f32) -> Self {
        Self {
            effective: None,
            sample_rate: crate::timebase::DETECTOR_SAMPLE_RATE,
            sample_count,
            points: vec![GainPoint {
                sample: 0,
                gain,
                alpha: 0.0,
                target: gain,
            }],
            level: 1.0,
        }
    }

    /// Query linear gain at a frame index on [`Self::source_grid`], not project ticks.
    /// Effective envelopes convert that frame to project ticks (rounding down) and return
    /// unity for `sample >= sample_count`. Legacy point envelopes continue their last
    /// segment beyond the end, so callers needing source-bounded values should use only
    /// indices in `0..sample_count` or use [`Self::gain_at_time`].
    pub fn gain_at(&self, sample: usize) -> f32 {
        if let Some(effective) = &self.effective {
            if sample >= self.sample_count {
                return 1.0;
            }
            return self
                .source_grid()
                .time_at_frame(sample as u64, crate::Rounding::Floor)
                .map_or(1.0, |time| effective.gain_at_time(time));
        }
        let next = self.points.partition_point(|point| point.sample <= sample);
        self.points
            .get(next.saturating_sub(1))
            .map_or(1.0, |point| point.gain_at(sample))
    }

    /// Whether both are the same prepared curve at the same level, without walking it. Tracks an
    /// edit leaves alone keep their curve; one rebuilt with equal values counts as different.
    pub fn shares_curve(&self, other: &Self) -> bool {
        self.level == other.level
            && match (&self.effective, &other.effective) {
                (Some(a), Some(b)) => {
                    Arc::ptr_eq(a, b) && self.source_grid() == other.source_grid()
                }
                (None, None) => self == other,
                _ => false,
            }
    }

    /// Number of source frames; valid in-source sample indices are `0..sample_count`.
    pub fn sample_count(&self) -> usize {
        self.sample_count
    }

    /// Exact gain extrema in `[start, end)` on the envelope's source-frame grid.
    /// Clip the end to [`Self::sample_count`]; return `None` if no source frames remain.
    pub fn gain_bounds(&self, start: usize, end: usize) -> Option<(f32, f32)> {
        if let Some(effective) = &self.effective {
            return effective.bounds(self.source_grid(), start, end);
        }
        let end = end.min(self.sample_count);
        if start >= end {
            return None;
        }
        let first = self.points.partition_point(|point| point.sample <= start);
        let last = self.points.partition_point(|point| point.sample < end);
        let mut bounds = (self.gain_at(start), self.gain_at(start));
        // One-pole segments are monotonic. Include both sides of every retarget.
        for sample in std::iter::once(end - 1).chain(
            self.points[first..last]
                .iter()
                .flat_map(|point| [point.sample - 1, point.sample]),
        ) {
            let gain = self.gain_at(sample);
            bounds = (bounds.0.min(gain), bounds.1.max(gain));
        }
        Some(bounds)
    }

    /// Query exact extrema while limiting the indexed candidate edges inspected.
    /// The budget counts effective-envelope edges (including interval endpoints)
    /// or legacy retargets strictly inside the clipped range, not output points.
    pub fn gain_bounds_bounded(
        &self,
        start: usize,
        end: usize,
        max_edges: usize,
    ) -> BoundedGainBounds {
        let end = end.min(self.sample_count);
        if start >= end {
            return BoundedGainBounds::Empty;
        }
        let count = if let Some(effective) = &self.effective {
            let Some(count) = effective.bounds_edge_count(self.source_grid(), start, end) else {
                return BoundedGainBounds::Empty;
            };
            count
        } else {
            let first = self.points.partition_point(|point| point.sample <= start);
            let last = self.points.partition_point(|point| point.sample < end);
            last - first
        };
        if count > max_edges {
            return BoundedGainBounds::TooDense;
        }
        self.gain_bounds(start, end)
            .map_or(BoundedGainBounds::Empty, |(low, high)| {
                BoundedGainBounds::Bounds(low, high)
            })
    }
}

#[cfg(test)]
mod envelope_tests {
    use super::*;

    #[test]
    fn sequential_gain_matches_random_access_across_seeks() {
        let envelope = GainEnvelope {
            level: 1.0,
            effective: None,
            sample_rate: crate::timebase::DETECTOR_SAMPLE_RATE,
            sample_count: 6000,
            points: vec![
                GainPoint {
                    sample: 0,
                    gain: 1.0,
                    alpha: 0.001,
                    target: 0.1,
                },
                GainPoint {
                    sample: 2000,
                    gain: 0.22,
                    alpha: 0.02,
                    target: 1.0,
                },
                GainPoint {
                    sample: 3100,
                    gain: 1.0,
                    alpha: 0.0,
                    target: 1.0,
                },
            ],
        };
        let mut cursor = GainCursor::default();
        for sample in (0..6000).chain(1990..3200).chain(0..20) {
            assert_eq!(
                envelope.gain_at_sequential(sample, &mut cursor),
                envelope.gain_at(sample)
            );
        }
    }

    #[test]
    fn bounded_gain_queries_refuse_legacy_retargets_before_evaluating() {
        let envelope = GainEnvelope {
            level: 1.0,
            sample_count: 40,
            sample_rate: crate::timebase::DETECTOR_SAMPLE_RATE,
            effective: None,
            points: vec![
                GainPoint {
                    sample: 0,
                    gain: 0.25,
                    alpha: 0.0,
                    target: 0.25,
                },
                GainPoint {
                    sample: 10,
                    gain: 0.75,
                    alpha: 0.0,
                    target: 0.75,
                },
                GainPoint {
                    sample: 20,
                    gain: 0.5,
                    alpha: 0.0,
                    target: 0.5,
                },
            ],
        };
        assert_eq!(
            envelope.gain_bounds_bounded(0, 40, 1),
            BoundedGainBounds::TooDense
        );
        assert_eq!(
            envelope.gain_bounds_bounded(0, 40, 2),
            BoundedGainBounds::Bounds(0.25, 0.75)
        );
        assert_eq!(
            envelope.gain_bounds_bounded(10, 20, 0),
            BoundedGainBounds::Bounds(0.75, 0.75)
        );
        assert_eq!(
            envelope.gain_bounds_bounded(20, usize::MAX, 0),
            BoundedGainBounds::Bounds(0.5, 0.5)
        );
        for (start, end) in [(40, 50), (20, 20), (20, 10)] {
            assert_eq!(
                envelope.gain_bounds_bounded(start, end, 0),
                BoundedGainBounds::Empty
            );
        }
    }
}

#[cfg(test)]
mod span_tests {
    use super::*;

    /// The plain definition, one search per frame.
    fn reference(envelope: &EffectiveTrackEnvelope, time: u64) -> f32 {
        if time >= envelope.automatic.duration {
            return 1.0;
        }
        envelope
            .automatic
            .segments
            .iter()
            .find(|segment| time < segment.end)
            .map_or(1.0, |segment| segment.gain(time))
    }

    fn envelope(grid: SourceTimebase, seed: u64) -> GainEnvelope {
        // Irregular ticks, so edges fall between frames at every rate.
        let mut state = seed;
        let mut random = move |limit: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % limit
        };
        let duration = grid.duration().unwrap();
        let mut segments = vec![];
        let (mut start, mut level) = (0, 1.0);
        while start < duration {
            let end = duration.min(start + 1 + random(duration / 12));
            let to = [level, 0.1, 1.0, 0.0][random(4) as usize];
            segments.push(FadeSegment {
                start,
                end,
                from: level,
                to,
            });
            (start, level) = (end, to);
        }
        let automatic = Arc::new(AutomaticEnvelope {
            duration,
            segments,
            preserved: vec![],
        });
        let effective = EffectiveTrackEnvelope::prepare(automatic, grid, None).unwrap();
        GainEnvelope::from_effective(grid, effective).unwrap()
    }

    #[test]
    fn applied_spans_match_the_layered_definition_at_every_frame_and_rate() {
        for (seed, rate) in [44_100, 48_000, 96_000, 7_919, 44_099, 11_025]
            .into_iter()
            .enumerate()
        {
            let grid = SourceTimebase::new(rate, 20_011).unwrap();
            let envelope = envelope(grid, seed as u64 * 7_919 + 11);
            let effective = envelope.effective.as_ref().unwrap();
            let expected: Vec<f32> = (0..grid.frame_count)
                .map(|frame| {
                    let time = grid.time_at_frame(frame, Rounding::Floor).unwrap();
                    let gain = effective.gain_at_time(time);
                    assert_eq!(gain.to_bits(), reference(effective, time).to_bits());
                    gain
                })
                .collect();
            for block in [1, 333, 20_011] {
                let mut samples = vec![1.0; expected.len()];
                let mut cursor = GainCursor::default();
                for (index, samples) in samples.chunks_mut(block).enumerate() {
                    envelope
                        .apply(rate, (index * block) as u64, samples, &mut cursor)
                        .unwrap();
                }
                assert!(samples == expected, "rate {rate}, blocks of {block}");
            }
            let mut cursor = GainCursor::default();
            for frame in (0..20_011).step_by(7).chain((0..20_020).rev().step_by(11)) {
                assert_eq!(
                    envelope.gain_at_sequential(frame, &mut cursor),
                    envelope.gain_at(frame)
                );
            }
        }
    }

    #[test]
    fn empty_envelopes_are_unity_everywhere() {
        let legacy = GainEnvelope {
            level: 1.0,
            effective: None,
            sample_count: 0,
            sample_rate: 48_000,
            points: vec![],
        };
        let grid = SourceTimebase::new(48_000, 10).unwrap();
        let automatic = Arc::new(AutomaticEnvelope {
            duration: grid.duration().unwrap(),
            segments: vec![],
            preserved: vec![],
        });
        assert_eq!(automatic.gain_at_time(0), 1.0);
        let effective = EffectiveTrackEnvelope::prepare(automatic, grid, None).unwrap();
        let effective = GainEnvelope::from_effective(grid, effective).unwrap();
        for envelope in [legacy, effective] {
            let mut samples = [0.5; 20];
            let mut cursor = GainCursor::default();
            envelope
                .apply(48_000, 0, &mut samples, &mut cursor)
                .unwrap();
            assert_eq!(samples, [0.5; 20]);
            assert_eq!(envelope.gain_at(3), 1.0);
            assert_eq!(envelope.gain_at_sequential(3, &mut cursor), 1.0);
            assert_eq!(envelope.gain_at_time(3), 1.0);
        }
    }

    #[test]
    fn legacy_points_apply_on_their_own_grid() {
        let envelope = GainEnvelope {
            level: 1.0,
            effective: None,
            sample_count: 900,
            sample_rate: 16_000,
            points: vec![
                GainPoint {
                    sample: 0,
                    gain: 1.0,
                    alpha: 0.0,
                    target: 1.0,
                },
                GainPoint {
                    sample: 400,
                    gain: 0.9,
                    alpha: 0.01,
                    target: 0.1,
                },
            ],
        };
        let grid = SourceTimebase::new(44_100, 3_000).unwrap();
        let mut samples = vec![1.0; 3_000];
        envelope
            .apply(44_100, 0, &mut samples, &mut GainCursor::default())
            .unwrap();
        for (frame, sample) in samples.into_iter().enumerate() {
            let time = grid.time_at_frame(frame as u64, Rounding::Floor).unwrap();
            assert_eq!(sample, envelope.gain_at_time(time));
        }
    }
}

#[cfg(test)]
mod zoom_tests {
    use super::*;

    #[test]
    #[ignore = "timed production zoom-data workload; run with --ignored --nocapture"]
    fn three_track_zoom_drawing_budget() {
        let duration = crate::TICKS_PER_SECOND * 600;
        let automatic = Arc::new(AutomaticEnvelope {
            duration,
            segments: (0..1200)
                .map(|i| FadeSegment {
                    start: i * crate::TICKS_PER_SECOND / 2,
                    end: (i + 1) * crate::TICKS_PER_SECOND / 2,
                    from: if i % 2 == 0 { 1.0 } else { 0.1 },
                    to: if i % 2 == 0 { 0.1 } else { 1.0 },
                })
                .collect(),
            preserved: vec![],
        });
        let envelopes: Vec<_> = [44100, 48000, 96000]
            .into_iter()
            .map(|rate| {
                let grid = SourceTimebase::new(rate, u64::from(rate) * 600).unwrap();
                crate::GainEnvelope::from_effective(
                    grid,
                    EffectiveTrackEnvelope::prepare(automatic.clone(), grid, None).unwrap(),
                )
                .unwrap()
            })
            .collect();
        let mut viewport = crate::timeline::TimelineViewport::new(duration);
        let mut times = vec![];
        let width = 1900.0;
        for i in 0..24 {
            viewport.zoom_at(950.0, width, if i < 12 { 1.0 } else { -1.0 });
            let start = std::time::Instant::now();
            for envelope in &envelopes {
                for _ in 0..3 {
                    std::hint::black_box(crate::visible_gain_buckets(&viewport, width, envelope));
                }
            }
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        let median = times[times.len() / 2];
        eprintln!(
            "Three-track 10-minute, 1900-column production zoom-data preparation: median {median:.2} ms, max {:.2} ms",
            times[times.len() - 1]
        );
        assert!(
            median < 16.7,
            "zoom data alone exceeds a 60 Hz frame budget: {median:.2} ms"
        );
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GainFadeSettings {
    pub attenuation: f32,
    /// How long before speech the opening fade has finished.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lead: u64,
    pub fade_in: u64,
    pub fade_out: u64,
    #[serde(default = "default_minimum_gap")]
    pub minimum_gap: u64,
}
fn is_zero(value: &u64) -> bool {
    *value == 0
}
fn default_minimum_gap() -> u64 {
    crate::TICKS_PER_SECOND * 768 / 1000
}
impl Default for GainFadeSettings {
    fn default() -> Self {
        Self {
            attenuation: 0.1,
            lead: crate::TICKS_PER_SECOND * 30 / 1000,
            fade_in: crate::TICKS_PER_SECOND / 20,
            fade_out: crate::TICKS_PER_SECOND / 2,
            minimum_gap: default_minimum_gap(),
        }
    }
}
/// Gain over part of an effective envelope, free of any further lookup.
#[derive(Clone, Copy, Debug)]
enum GainSpan {
    Constant(f32),
    Fade(FadeSegment),
}
impl GainSpan {
    fn gain(&self, time: u64) -> f32 {
        match self {
            Self::Constant(gain) => *gain,
            Self::Fade(fade) => fade.gain(time),
        }
    }
}

/// Remembers the gain span last used, so consecutive queries do not search for it again.
/// Keep one cursor per envelope; seeks in either direction are handled.
#[derive(Clone, Debug)]
pub struct GainCursor {
    /// Retarget in force for legacy point envelopes.
    point: usize,
    span: GainSpan,
    start: u64,
    end: u64,
}
impl Default for GainCursor {
    fn default() -> Self {
        Self {
            point: 0,
            span: GainSpan::Constant(1.0),
            start: 0,
            end: 0,
        }
    }
}
impl GainCursor {
    fn seek(&mut self, envelope: &EffectiveTrackEnvelope, time: u64) -> &GainSpan {
        if !(self.start..self.end).contains(&time) {
            (self.span, self.end) = envelope.span_at(time);
            self.start = time;
        }
        &self.span
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FadeSegment {
    start: u64,
    end: u64,
    from: f32,
    to: f32,
}
impl FadeSegment {
    fn gain(&self, time: u64) -> f32 {
        if time <= self.start {
            return self.from;
        }
        if time >= self.end {
            return self.to;
        }
        if self.from == self.to {
            return self.from;
        }
        let u = (time - self.start) as f64 / (self.end - self.start) as f64;
        // Zero endpoint slope and curvature soften joins to constant gain and adjacent fades.
        let shape = (u * u * u * (u * (6.0 * u - 15.0) + 10.0)).clamp(0.0, 1.0);
        (f64::from(self.from) + (f64::from(self.to) - f64::from(self.from)) * shape) as f32
    }
}
#[cfg(test)]
mod fade_tests {
    use super::FadeSegment;

    #[test]
    fn s_fades_are_bounded_monotonic_and_flat_at_both_endpoints() {
        for (from, to) in [(1.0, 0.0), (0.0, 1.0), (1.0, 0.17), (0.17, 1.0)] {
            let fade = FadeSegment {
                start: 100,
                end: 1_000_100,
                from,
                to,
            };
            assert_eq!(fade.gain(0), from);
            assert_eq!(fade.gain(fade.start), from);
            assert_eq!(fade.gain(fade.end), to);
            assert_eq!(fade.gain(fade.end + 1), to);
            assert_eq!(fade.gain(fade.start + 500_000), (from + to) / 2.0);
            let mut previous = from;
            for offset in (0..=1_000_000).step_by(100) {
                let gain = fade.gain(fade.start + offset);
                assert!(gain.is_finite() && (from.min(to)..=from.max(to)).contains(&gain));
                assert!((gain - previous) * (to - from) >= 0.0);
                previous = gain;
            }
            let h = 1_000;
            let first = fade.gain(fade.start + h);
            let second = fade.gain(fade.start + 2 * h);
            let penultimate = fade.gain(fade.end - h);
            let before_penultimate = fade.gain(fade.end - 2 * h);
            assert!((first - from).abs() < 1e-7);
            assert!((to - penultimate).abs() < 1e-7);
            assert!((second - 2.0 * first + from).abs() < 2e-7);
            assert!((to - 2.0 * penultimate + before_penultimate).abs() < 2e-7);
            assert!(
                (fade.gain(fade.start + 250_000) - (from + (to - from) * 0.103_515_625)).abs()
                    < 1e-7
            );
        }
        let flat = FadeSegment {
            start: 100,
            end: 200,
            from: 0.17,
            to: 0.17,
        };
        assert_eq!(flat.gain(150), 0.17);
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct AutomaticEnvelope {
    duration: u64,
    segments: Vec<FadeSegment>,
    preserved: Vec<(u64, u64)>,
}
fn rounded_range(grid: SourceTimebase, start: u64, end: u64) -> Result<(u64, u64), RenderBlocker> {
    Ok((
        grid.time_at_frame(grid.frame_at_time(start, Rounding::Floor)?, Rounding::Floor)?,
        grid.time_at_frame(grid.frame_at_time(end, Rounding::Ceil)?, Rounding::Ceil)?
            .min(grid.duration()?),
    ))
}
impl AutomaticEnvelope {
    pub fn from_ownership(
        ownership: &TemporalOwnership,
        track: TrackId,
        grid: SourceTimebase,
        settings: GainFadeSettings,
        cancelled: Option<&AtomicBool>,
    ) -> Result<Self, RenderBlocker> {
        crate::storage::check_cancelled(cancelled)?;
        let duration = grid.duration()?;
        let invalid =
            || RenderBlocker("Invalid finite envelope settings or source duration.".into());
        let transition = settings
            .fade_in
            .checked_add(settings.fade_out)
            .and_then(|fades| fades.checked_add(settings.lead))
            .ok_or_else(invalid)?;
        if !settings.attenuation.is_finite()
            || !(0.0..=1.0).contains(&settings.attenuation)
            || duration == 0
            || duration > ownership.duration
        {
            return Err(invalid());
        }
        let track = ownership
            .tracks
            .iter()
            .position(|id| *id == track)
            .ok_or_else(|| RenderBlocker("Unknown envelope track.".into()))?;
        let mut preserved: Vec<(u64, u64)> = vec![];
        let mut position = 0;
        let mut human_absence = false;
        let mut previous_preserved_end = 0;
        for (index, region) in ownership.regions().iter().enumerate() {
            if index % 1024 == 0 {
                crate::storage::check_cancelled(cancelled)?;
            }
            if region.start != position
                || region.end <= region.start
                || region.end > ownership.duration
                || region.states.len() != ownership.tracks.len()
            {
                return Err(RenderBlocker(
                    "Ownership regions must completely cover the recording in order.".into(),
                ));
            }
            position = region.end;
            if region.start >= duration {
                continue;
            }
            if region.human_truth && region.states[track] == TemporalTrackState::Absent {
                human_absence = true;
            }
            if region.states[track] != TemporalTrackState::Absent {
                let (start, end) = rounded_range(grid, region.start, region.end.min(duration))?;
                if let Some(previous) = preserved.last_mut().filter(|previous| {
                    start <= previous.1
                        || start - previous.1 <= 1
                        || (!human_absence
                            && region.start.saturating_sub(previous_preserved_end)
                                < settings.minimum_gap)
                }) {
                    previous.1 = previous.1.max(end);
                } else {
                    preserved.push((start, end));
                }
                human_absence = false;
                previous_preserved_end = region.end;
            }
        }
        if position != ownership.duration {
            return Err(RenderBlocker(
                "Ownership regions do not cover the recording tail.".into(),
            ));
        }
        let mut segments = vec![];
        let mut append = |start, end, from, to| {
            if start < end {
                segments.push(FadeSegment {
                    start,
                    end,
                    from,
                    to,
                });
            }
        };
        let mut cursor = 0;
        for &(start, end) in &preserved {
            if cursor < start {
                let gap = start - cursor;
                if gap <= 1 {
                    append(cursor, start, 1.0, 1.0);
                    append(start, end, 1.0, 1.0);
                    cursor = end;
                    continue;
                }
                // Fit fades and lead inside absence instead of preserving the entire short gap.
                let fit = |time: u64| {
                    if gap < transition {
                        (u128::from(gap) * u128::from(time) / u128::from(transition)) as u64
                    } else {
                        time
                    }
                };
                let close = fit(settings.fade_out);
                let full = start - fit(settings.lead);
                let open = settings.fade_in.min(full - cursor - close);
                append(cursor, cursor + close, 1.0, settings.attenuation);
                append(
                    cursor + close,
                    full - open,
                    settings.attenuation,
                    settings.attenuation,
                );
                append(full - open, full, settings.attenuation, 1.0);
                append(full, start, 1.0, 1.0);
            }
            append(start, end, 1.0, 1.0);
            cursor = end;
        }
        if cursor < duration {
            let close = settings.fade_out.min(duration - cursor);
            append(cursor, cursor + close, 1.0, settings.attenuation);
            append(
                cursor + close,
                duration,
                settings.attenuation,
                settings.attenuation,
            );
        }
        crate::storage::check_cancelled(cancelled)?;
        Ok(Self {
            duration,
            segments,
            preserved,
        })
    }
    pub fn gain_at_time(&self, time: u64) -> f32 {
        if time >= self.duration {
            return 1.0;
        }
        self.segments
            .get(self.segments.partition_point(|s| s.end <= time))
            .map_or(1.0, |segment| segment.gain(time))
    }
    pub fn segment_count(&self) -> usize {
        self.segments.len()
    }
    pub fn gain_bounds_time(&self, start: u64, end: u64) -> Option<(f32, f32)> {
        let end = end.min(self.duration);
        if start >= end {
            return None;
        }
        let mut bounds = (1.0_f32, 0.0_f32);
        let first = self
            .segments
            .partition_point(|segment| segment.end <= start);
        for segment in self.segments[first..]
            .iter()
            .take_while(|segment| segment.start < end)
        {
            for time in [start.max(segment.start), (end - 1).min(segment.end)] {
                let gain = segment.gain(time);
                bounds.0 = bounds.0.min(gain);
                bounds.1 = bounds.1.max(gain);
            }
        }
        Some(bounds)
    }
    pub fn duration(&self) -> u64 {
        self.duration
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EffectiveTrackEnvelope {
    automatic: Arc<AutomaticEnvelope>,
    grid: SourceTimebase,
    edges: Vec<u64>,
}
impl EffectiveTrackEnvelope {
    fn prepare(
        automatic: Arc<AutomaticEnvelope>,
        grid: SourceTimebase,
        previous: Option<&Arc<Self>>,
    ) -> Result<Arc<Self>, RenderBlocker> {
        // Compare the source grid and automatic curve before reusing the dense edge list.
        if let Some(previous) = previous
            && previous.grid == grid
            && Arc::ptr_eq(&previous.automatic, &automatic)
        {
            return Ok(previous.clone());
        }
        let mut edges: Vec<_> = automatic
            .segments
            .iter()
            .flat_map(|s| [s.start, s.end])
            .collect();
        edges.sort_unstable();
        edges.dedup();
        Ok(Arc::new(Self {
            automatic,
            grid,
            edges,
        }))
    }
    /// The gain in force at `time` and the first later tick at which another span takes over.
    fn span_at(&self, time: u64) -> (GainSpan, u64) {
        if time >= self.automatic.duration {
            return (GainSpan::Constant(1.0), u64::MAX);
        }
        let end = self.automatic.duration;
        let segments = &self.automatic.segments;
        let Some(segment) = segments.get(segments.partition_point(|s| s.end <= time)) else {
            return (GainSpan::Constant(1.0), end);
        };
        (
            if segment.from == segment.to {
                GainSpan::Constant(segment.from)
            } else {
                GainSpan::Fade(*segment)
            },
            segment.end.min(end),
        )
    }
    pub(crate) fn gain_at_time(&self, time: u64) -> f32 {
        self.span_at(time).0.gain(time)
    }
    pub(crate) fn bounds_edge_count(
        &self,
        grid: SourceTimebase,
        start: usize,
        end: usize,
    ) -> Option<usize> {
        let start_time = grid.time_at_frame(start as u64, Rounding::Floor).ok()?;
        let end_time = grid.time_at_frame(end as u64, Rounding::Ceil).ok()?;
        let first = self.edges.partition_point(|edge| *edge < start_time);
        let last = self.edges.partition_point(|edge| *edge <= end_time);
        Some(last - first)
    }
    pub(crate) fn bounds(
        &self,
        grid: SourceTimebase,
        start: usize,
        end: usize,
    ) -> Option<(f32, f32)> {
        let end = end.min(grid.frame_count as usize);
        if start >= end {
            return None;
        }
        let time = |frame| grid.time_at_frame(frame as u64, Rounding::Floor).ok();
        let mut bounds = (1.0_f32, 0.0_f32);
        let mut include = |gain: f32| bounds = (bounds.0.min(gain), bounds.1.max(gain));
        include(self.gain_at_time(time(start)?));
        include(self.gain_at_time(time(end - 1)?));
        let start_time = time(start)?;
        let end_time = grid.time_at_frame(end as u64, Rounding::Ceil).ok()?;
        let first = self.edges.partition_point(|edge| *edge < start_time);
        for &edge in self.edges[first..]
            .iter()
            .take_while(|&&edge| edge <= end_time)
        {
            for rounding in [Rounding::Floor, Rounding::Ceil] {
                let frame = usize::try_from(grid.frame_at_time(edge, rounding).ok()?).ok()?;
                for candidate in [frame.saturating_sub(1), frame, frame.saturating_add(1)] {
                    if candidate >= start && candidate < end {
                        include(self.gain_at_time(time(candidate)?));
                    }
                }
            }
        }
        Some(bounds)
    }
}
#[derive(Clone, Debug)]
pub struct EffectiveEnvelopes {
    pub cache_key: String,
    pub analysis_current: bool,
    pub envelopes: Arc<[crate::GainEnvelope]>,
    pub automatic: Vec<Arc<AutomaticEnvelope>>,
    /// What level matching measured and applied, per track; empty while it is off.
    pub levels: Vec<crate::TrackLevel>,
    /// Tracks whose complete effective preparation was retained from the preceding result.
    pub reused_tracks: usize,
}
#[derive(Clone, Default)]
pub struct EffectiveEnvelopeCache {
    accepted: Option<Arc<EffectiveEnvelopes>>,
    builds: u64,
    automatic: Option<(String, Vec<Arc<AutomaticEnvelope>>)>,
    automatic_builds: u64,
    effective: Vec<Arc<EffectiveTrackEnvelope>>,
}
impl EffectiveEnvelopeCache {
    pub fn last_completed(&self) -> Option<&Arc<EffectiveEnvelopes>> {
        self.accepted.as_ref()
    }
    pub fn builds(&self) -> u64 {
        self.builds
    }
    pub fn automatic_builds(&self) -> u64 {
        self.automatic_builds
    }
    /// `loudness` holds a profile of every source to match track levels, or `None` to leave them.
    /// [`crate::EditorAnalysisResult::evaluate`] chooses it from the project's setting.
    pub fn update(
        &mut self,
        project: &crate::Project,
        ownership: &TemporalOwnership,
        settings: GainFadeSettings,
        loudness: Option<&[Arc<crate::LoudnessProfile>]>,
        cancelled: Option<&AtomicBool>,
    ) -> Result<Arc<EffectiveEnvelopes>, RenderBlocker> {
        crate::storage::check_cancelled(cancelled)?;
        project
            .require_alignment()
            .map_err(|e| RenderBlocker(e.to_string()))?;
        project
            .validate_interactive_sources()
            .map_err(|e| RenderBlocker(e.to_string()))?;
        if !ownership.sources_match(project) {
            return Err(RenderBlocker("Automatic ownership belongs to different source audio; Analyze current recordings.".into()));
        }
        let analysis_current = ownership.analysis_matches(project);
        let key = crate::storage::sha256_hex(
            serde_json::to_vec(&(
                sound_recipe(loudness.is_some()),
                &ownership.cache_key,
                analysis_current,
                settings,
            ))
            .map_err(|e| RenderBlocker(e.to_string()))?,
        );
        if let Some(old) = &self.accepted
            && old.cache_key == key
        {
            project
                .validate_interactive_sources()
                .map_err(|e| RenderBlocker(e.to_string()))?;
            crate::storage::check_cancelled(cancelled)?;
            return Ok(old.clone());
        }
        let automatic_key = crate::storage::sha256_hex(
            serde_json::to_vec(&(
                EFFECTIVE_ENVELOPE_RECIPE,
                &ownership.cache_key,
                crate::SessionOwnership::source_identity(project),
                settings,
            ))
            .map_err(|e| RenderBlocker(e.to_string()))?,
        );
        let reused_automatic = self
            .automatic
            .as_ref()
            .filter(|(key, _)| key == &automatic_key);
        let automatic = if let Some((_, automatic)) = reused_automatic {
            automatic.clone()
        } else {
            project
                .sources
                .iter()
                .map(|source| {
                    AutomaticEnvelope::from_ownership(
                        ownership,
                        source.track_id,
                        source.metadata.grid,
                        settings,
                        cancelled,
                    )
                    .map(Arc::new)
                })
                .collect::<Result<Vec<_>, _>>()?
        };
        let new_automatic = reused_automatic.is_none();
        let levels = loudness
            .map(|profiles| {
                let tracks = project
                    .sources
                    .iter()
                    .zip(&automatic)
                    .map(|(source, automatic)| {
                        let profile = profiles
                            .iter()
                            .find(|profile| profile.fingerprint == source.fingerprint)
                            .ok_or_else(|| {
                                RenderBlocker(
                                    "Track loudness is not measured yet; Analyze again.".into(),
                                )
                            })?;
                        Ok((source.track_id, &**profile, &**automatic))
                    })
                    .collect::<Result<Vec<_>, RenderBlocker>>()?;
                crate::speech_level::match_levels(ownership, tracks)
            })
            .transpose()?
            .unwrap_or_default();
        let mut envelopes = vec![];
        let mut effective_tracks = vec![];
        let mut reused_tracks = 0;
        for (index, (source, auto)) in project.sources.iter().zip(&automatic).enumerate() {
            crate::storage::check_cancelled(cancelled)?;
            let previous = self.effective.get(index);
            let effective =
                EffectiveTrackEnvelope::prepare(auto.clone(), source.metadata.grid, previous)?;
            if previous.is_some_and(|old| Arc::ptr_eq(old, &effective)) {
                reused_tracks += 1;
            }
            let mut envelope =
                crate::GainEnvelope::from_effective(source.metadata.grid, effective.clone())?;
            if let Some(gain) = levels.get(index).and_then(|level| level.gain_db) {
                envelope.level = 10.0_f32.powf(gain / 20.0);
            }
            envelopes.push(envelope);
            effective_tracks.push(effective);
        }
        project
            .validate_interactive_sources()
            .map_err(|e| RenderBlocker(e.to_string()))?;
        crate::storage::check_cancelled(cancelled)?;
        let result = Arc::new(EffectiveEnvelopes {
            cache_key: key,
            analysis_current,
            envelopes: envelopes.into(),
            automatic,
            levels,
            reused_tracks,
        });
        if new_automatic {
            self.automatic_builds += 1;
        }
        self.automatic = Some((automatic_key, result.automatic.clone()));
        self.effective = effective_tracks;
        self.builds += 1;
        self.accepted = Some(result.clone());
        Ok(result)
    }
}
