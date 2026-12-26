//! Candidate starting examples, read from the label-independent evidence. No widgets.
//! A suggestion is only a range to listen to: it becomes an example when the owner accepts it.
use crate::{OWNERSHIP_FRAME_TICKS, TimeRange};

/// Speech detection at or below this on every track counts as nobody talking.
const QUIET_SPEECH: f32 = 0.1;
/// Room tone sits at least this far under each track's loud level, in dB.
const QUIET_DROP: f32 = 20.0;
/// Levels at or below this are digital silence, which says nothing about the room.
const SILENT_DB: f32 = -110.0;
/// Speech detection at or above this counts as that speaker clearly talking.
const CLEAR_SPEECH: f32 = 0.8;
/// A solo talker's track is at least this much louder than every other track, in dB.
const DOMINANCE: f32 = 6.0;
/// Pauses between words up to this long stay inside one solo span (about 0.13 seconds).
const MAX_GAP: usize = 4;
/// 1.5 to 3.0 seconds of room tone and 2.0 to 4.0 seconds of solo speech, in 32 ms frames.
const ROOM_FRAMES: (usize, usize) = (47, 93);
const SOLO_FRAMES: (usize, usize) = (63, 125);

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExampleSuggestions {
    pub room_tone: Option<TimeRange>,
    /// One entry for each track: a moment where only its speaker talks.
    pub solos: Vec<Option<TimeRange>>,
}

impl ExampleSuggestions {
    /// `speech` and `levels` hold one row of ownership frames for each track: the speech
    /// probability and the speech-band level in dB. Nothing clean enough gives `None`.
    pub(crate) fn find(speech: &[Vec<f32>], levels: &[Vec<f32>]) -> Self {
        let tracks = speech.len().min(levels.len());
        // The last frame can run past the end of the shortest source.
        let frames = speech
            .iter()
            .chain(levels)
            .map(Vec::len)
            .min()
            .filter(|_| tracks > 0)
            .unwrap_or(0)
            .saturating_sub(1);
        let loud: Vec<f32> = levels
            .iter()
            .map(|levels| loud_level(&levels[..frames]))
            .collect();
        let room_tone = best_span(frames, ROOM_FRAMES, 0, |frame| {
            let drop = speech.iter().zip(levels).zip(&loud).try_fold(
                f32::INFINITY,
                |least, ((speech, levels), loud)| {
                    (speech[frame] <= QUIET_SPEECH && levels[frame] > SILENT_DB)
                        .then(|| least.min(loud - levels[frame]))
                },
            )?;
            (drop >= QUIET_DROP).then_some(drop)
        });
        let solos = (0..tracks)
            .map(|track| {
                best_span(frames, SOLO_FRAMES, MAX_GAP, |frame| {
                    let others = levels
                        .iter()
                        .enumerate()
                        .filter(|(other, _)| *other != track)
                        .map(|(_, levels)| levels[frame])
                        .fold(-120.0_f32, f32::max);
                    let dominance = (levels[track][frame] - others).min(60.0);
                    (speech[track][frame] >= CLEAR_SPEECH && dominance >= DOMINANCE)
                        .then_some(dominance)
                })
            })
            .collect();
        Self { room_tone, solos }
    }
}

/// The level only the loudest hundredth of a track's frames reach.
fn loud_level(levels: &[f32]) -> f32 {
    let mut sorted = levels.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() * 99 / 100).copied().unwrap_or(0.0)
}

/// The span of `length.0..=length.1` frames with the best mean score, the earliest on a tie.
/// `score` is `Some` for a frame that qualifies. Up to `gap` other frames in a row stay
/// inside a span and score nothing. A long run gives its middle, away from its edges.
fn best_span(
    frames: usize,
    length: (usize, usize),
    gap: usize,
    score: impl Fn(usize) -> Option<f32>,
) -> Option<TimeRange> {
    let scores: Vec<Option<f32>> = (0..frames).map(score).collect();
    let mut best: Option<(f32, usize, usize)> = None;
    let mut frame = 0;
    while frame < frames {
        if scores[frame].is_none() {
            frame += 1;
            continue;
        }
        let start = frame;
        // One past the last qualifying frame of this run.
        let mut end = frame + 1;
        frame = end;
        while frame < frames && frame - end <= gap {
            if scores[frame].is_some() {
                end = frame + 1;
            }
            frame += 1;
        }
        let run = end - start;
        if run < length.0 {
            continue;
        }
        let take = run.min(length.1);
        let first = start + (run - take) / 2;
        let mean = scores[first..first + take].iter().flatten().sum::<f32>() / take as f32;
        if best.is_none_or(|(score, ..)| mean > score) {
            best = Some((mean, first, first + take));
        }
    }
    best.map(|(_, start, end)| TimeRange {
        start: start as u64 * OWNERSHIP_FRAME_TICKS,
        end: end as u64 * OWNERSHIP_FRAME_TICKS,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One track's frames from `(count, value)` parts, plus the final frame nothing may use.
    fn row(parts: &[(usize, f32)]) -> Vec<f32> {
        let mut row: Vec<f32> = parts
            .iter()
            .flat_map(|&(count, value)| std::iter::repeat_n(value, count))
            .collect();
        row.push(parts.last().map_or(0.0, |part| part.1));
        row
    }

    fn frames(start: u64, end: u64) -> Option<TimeRange> {
        Some(TimeRange {
            start: start * OWNERSHIP_FRAME_TICKS,
            end: end * OWNERSHIP_FRAME_TICKS,
        })
    }

    #[test]
    fn finds_room_tone_and_each_speakers_solo() {
        // Speaker 1 alone with bleed, a quiet stretch, speaker 2 alone, then both together.
        let speech = [
            row(&[(100, 0.95), (80, 0.02), (120, 0.5), (100, 0.95)]),
            row(&[(100, 0.6), (80, 0.02), (120, 0.95), (100, 0.95)]),
        ];
        let levels = [
            row(&[(100, -20.0), (80, -60.0), (120, -40.0), (100, -20.0)]),
            row(&[(100, -35.0), (80, -60.0), (120, -22.0), (100, -21.0)]),
        ];
        let found = ExampleSuggestions::find(&speech, &levels);
        assert_eq!(found.room_tone, frames(100, 180));
        assert_eq!(found.solos, [frames(0, 100), frames(180, 300)]);
        assert_eq!(found, ExampleSuggestions::find(&speech, &levels));
    }

    #[test]
    fn spans_keep_to_the_length_limits() {
        // Long runs give their middle: at most 4 seconds of speech and 3 of room tone.
        let found = ExampleSuggestions::find(
            &[row(&[(200, 0.95), (200, 0.0)])],
            &[row(&[(200, -20.0), (200, -60.0)])],
        );
        assert_eq!(found.solos, [frames(37, 162)]);
        assert_eq!(found.room_tone, frames(253, 346));

        // 1.3 seconds of speech and 1 second of quiet are too short to offer.
        let brief = ExampleSuggestions::find(
            &[row(&[(40, 0.95), (30, 0.0), (40, 0.95), (30, 0.0)])],
            &[row(&[(40, -20.0), (30, -60.0), (40, -20.0), (30, -60.0)])],
        );
        assert_eq!(brief.room_tone, None);
        assert_eq!(brief.solos, [None::<TimeRange>]);
    }

    #[test]
    fn the_cleanest_room_tone_wins() {
        let found = ExampleSuggestions::find(
            &[row(&[(60, 0.02), (100, 0.95), (60, 0.02)])],
            &[row(&[(60, -45.0), (100, -20.0), (60, -70.0)])],
        );
        assert_eq!(found.room_tone, frames(160, 220));
    }

    #[test]
    fn bleed_is_not_a_solo_and_short_pauses_stay_inside_one() {
        // Speaker 2's track hears speaker 1 clearly, but 15 dB quieter.
        let speech = [
            row(&[(30, 0.95), (3, 0.2), (27, 0.95), (3, 0.2), (37, 0.95)]),
            row(&[(100, 0.9)]),
        ];
        let levels = [row(&[(100, -20.0)]), row(&[(100, -35.0)])];
        let found = ExampleSuggestions::find(&speech, &levels);
        assert_eq!(found.solos, [frames(0, 100), None]);
        assert_eq!(found.room_tone, None);

        // A longer pause ends the span, and neither half is long enough.
        let paused = ExampleSuggestions::find(
            &[row(&[(50, 0.95), (6, 0.2), (44, 0.95)])],
            &[row(&[(100, -20.0)])],
        );
        assert_eq!(paused.solos, [None::<TimeRange>]);
    }

    #[test]
    fn crosstalk_silence_and_steady_noise_offer_nothing() {
        let nothing = |solos: usize| ExampleSuggestions {
            room_tone: None,
            solos: vec![None; solos],
        };
        let crosstalk = ExampleSuggestions::find(
            &[row(&[(300, 0.95)]), row(&[(300, 0.95)])],
            &[row(&[(300, -20.0)]), row(&[(300, -21.0)])],
        );
        assert_eq!(crosstalk, nothing(2));
        let silence = ExampleSuggestions::find(&[row(&[(300, 0.0)])], &[row(&[(300, -120.0)])]);
        assert_eq!(silence, nothing(1));
        let noise = ExampleSuggestions::find(&[row(&[(300, 0.02)])], &[row(&[(300, -50.0)])]);
        assert_eq!(noise, nothing(1));
        // Speech between stretches of digital silence has no room tone to offer.
        let gated = ExampleSuggestions::find(
            &[row(&[(100, 0.0), (100, 0.95), (100, 0.0)])],
            &[row(&[(100, -120.0), (100, -20.0), (100, -120.0)])],
        );
        assert_eq!(gated.room_tone, None);
        assert_eq!(ExampleSuggestions::find(&[], &[]), nothing(0));
    }
}
