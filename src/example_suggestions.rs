//! Candidate starting examples, read from the label-independent evidence. No widgets.
//! A suggestion is only a range to listen to: it becomes an example when the owner accepts it.
use crate::{OWNERSHIP_FRAME_TICKS, Project, SpeakerId, TimeRange, acoustics::SpeechBandFacts};

/// Speech detection at or below this on every track counts as nobody talking.
const QUIET_SPEECH: f32 = 0.1;
/// Room tone sits at least this far under each track's loud level, in dB.
const QUIET_DROP: f32 = 20.0;
/// Levels at or below this are digital silence, which says nothing about the room.
const SILENT_DB: f32 = -110.0;
/// Speech detection at or above this counts as that speaker clearly talking.
const CLEAR_SPEECH: f32 = 0.8;
/// Speech detection at or above this may be a voice.
const LIKELY_SPEECH: f32 = 0.5;
/// A solo talker's track is at least this much louder than every other track, in dB.
const DOMINANCE: f32 = 6.0;
/// Another track is audible this far above its floor, in dB.
const AUDIBLE: f32 = 10.0;
/// A track that never pauses has no floor to measure. It is assumed this far under the
/// loud level, in dB, so constant speech is not mistaken for the room.
const FLOOR_DROP: f32 = 30.0;
/// Audible speech that shares less than this with the talker's track is another person.
const UNRELATED: f32 = 0.15;
/// Correlation is judged over this many frames on each side (about 0.3 seconds in all).
const CORRELATION_REACH: usize = 4;
/// Arrival delays this close count as the same place, in 8 kHz samples (0.5 ms).
const SAME_DELAY: i16 = 4;
/// A delay is usual for a talker when at least one in this many blocks has it.
const USUAL_SHARE: usize = 4;
/// Sound the talker does not explain may rise this much over that talker's cleanest span,
/// in dB. More is a second, quieter voice.
const RESIDUAL_RISE: f32 = 6.0;
/// Pauses between words up to this long stay inside one solo span (about 0.13 seconds).
const MAX_GAP: usize = 4;
/// 1.5 to 3.0 seconds of room tone and 2.0 to 4.0 seconds of solo speech, in 32 ms frames.
const ROOM_FRAMES: (usize, usize) = (47, 93);
const SOLO_FRAMES: (usize, usize) = (63, 125);
/// Solo spans for each track, at least an eighth of the recording apart.
const MAX_SOLOS: usize = 4;
const SPACING: usize = 8;
const BLOCK: usize = SpeechBandFacts::BLOCK_FRAMES;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExampleSuggestions {
    pub room_tone: Option<TimeRange>,
    /// One entry for each track: moments where only its speaker talks, the best first.
    pub solos: Vec<Vec<TimeRange>>,
}

/// An automatic example that may train a draft. Never a `ReferenceLabel`: it is not saved,
/// cannot be undone and does not decide its own range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DraftExample {
    /// The only person talking, or `None` for room tone.
    pub speaker: Option<SpeakerId>,
    pub range: TimeRange,
}

/// Frames `start..end` and how clean they are.
#[derive(Clone, Copy, Debug)]
struct Span {
    score: f32,
    start: usize,
    end: usize,
}

impl From<Span> for TimeRange {
    fn from(span: Span) -> Self {
        Self {
            start: span.start as u64 * OWNERSHIP_FRAME_TICKS,
            end: span.end as u64 * OWNERSHIP_FRAME_TICKS,
        }
    }
}

impl ExampleSuggestions {
    /// `speech` holds one row of speech probabilities for each track in ownership frames, and
    /// `duration` is the length of the shortest source. Nothing clean enough gives nothing.
    pub(crate) fn find(speech: &[Vec<f32>], band: &SpeechBandFacts, duration: u64) -> Self {
        let levels = &band.levels;
        let tracks = speech.len().min(levels.len());
        let frames = speech
            .iter()
            .chain(levels)
            .map(Vec::len)
            .min()
            .filter(|_| tracks > 0)
            .unwrap_or(0)
            .min((duration / OWNERSHIP_FRAME_TICKS) as usize);
        let loud: Vec<f32> = levels
            .iter()
            .map(|levels| percentile(levels[..frames].to_vec(), 99))
            .collect();
        let room_tone = spans(
            frames,
            ROOM_FRAMES,
            0,
            |frame| {
                let drop = speech.iter().zip(levels).zip(&loud).try_fold(
                    f32::INFINITY,
                    |least, ((speech, levels), loud)| {
                        (speech[frame] <= QUIET_SPEECH && levels[frame] > SILENT_DB)
                            .then(|| least.min(loud - levels[frame]))
                    },
                )?;
                (drop >= QUIET_DROP).then_some(drop)
            },
            |_| false,
        )
        .first()
        .map(|&span| span.into());
        let floors = speech
            .iter()
            .zip(levels)
            .zip(&loud)
            .map(|((speech, levels), loud)| {
                let quiet: Vec<f32> = speech[..frames]
                    .iter()
                    .zip(levels)
                    .filter(|(speech, level)| **speech <= QUIET_SPEECH && **level > SILENT_DB)
                    .map(|(_, level)| *level)
                    .collect();
                if quiet.len() < ROOM_FRAMES.0 {
                    loud - FLOOR_DROP
                } else {
                    percentile(quiet, 50)
                }
            })
            .collect();
        let evidence = Evidence {
            speech,
            band,
            floors,
            frames,
        };
        let solos = evidence
            .solos()
            .into_iter()
            .map(|spans| spread(spans, frames / SPACING))
            .collect();
        Self { room_tone, solos }
    }
}

impl ExampleSuggestions {
    fn solos_of(&mut self, project: &Project, speaker: SpeakerId) -> Option<&mut Vec<TimeRange>> {
        let mut sources = project.sources.iter();
        let track = sources.position(|source| source.speaker_id == speaker)?;
        self.solos.get_mut(track)
    }

    /// Stops offering `example`. Returns whether it was offered.
    pub(crate) fn dismiss(&mut self, project: &Project, example: DraftExample) -> bool {
        let Some(speaker) = example.speaker else {
            return self.room_tone.take_if(|r| *r == example.range).is_some();
        };
        let Some(solos) = self.solos_of(project, speaker) else {
            return false;
        };
        let before = solos.len();
        solos.retain(|range| *range != example.range);
        solos.len() < before
    }

    /// Automatic examples for exactly what `missing` names. `None` when nothing is missing or
    /// something has no safe example. The owner's examples always win over an automatic one.
    pub(crate) fn drafts(
        &self,
        project: &Project,
        missing: &crate::ReferenceReadiness,
    ) -> Option<Vec<DraftExample>> {
        if missing.ready() || !missing.issues.is_empty() {
            return None;
        }
        let free = |range: &TimeRange| {
            project
                .reference_labels()
                .iter()
                .all(|label| label.range.end <= range.start || range.end <= label.range.start)
        };
        let mut drafts = vec![];
        if !missing.room_tone {
            let range = self.room_tone.filter(free)?;
            drafts.push(DraftExample {
                speaker: None,
                range,
            });
        }
        for &speaker in &missing.missing_speakers {
            let track = project
                .sources
                .iter()
                .position(|source| source.speaker_id == speaker)?;
            let before = drafts.len();
            let solos = self.solos.get(track)?.iter().copied().filter(free);
            drafts.extend(solos.map(|range| DraftExample {
                speaker: Some(speaker),
                range,
            }));
            if drafts.len() == before {
                return None;
            }
        }
        Some(drafts)
    }
}

struct Evidence<'a> {
    speech: &'a [Vec<f32>],
    band: &'a SpeechBandFacts,
    floors: Vec<f32>,
    frames: usize,
}

impl Evidence<'_> {
    /// Every track's safe solo spans, the best first.
    fn solos(&self) -> Vec<Vec<Span>> {
        let tracks = self.floors.len();
        let mut solos: Vec<Vec<Span>> = (0..tracks)
            .map(|track| {
                let levels = &self.band.levels;
                spans(
                    self.frames,
                    SOLO_FRAMES,
                    MAX_GAP,
                    |frame| {
                        let others = self
                            .others(track)
                            .map(|other| levels[other][frame])
                            .fold(-120.0_f32, f32::max);
                        let dominance = (levels[track][frame] - others).min(60.0);
                        (self.speech[track][frame] >= CLEAR_SPEECH && dominance >= DOMINANCE)
                            .then_some(dominance)
                    },
                    |frame| {
                        self.others(track)
                            .any(|other| self.other_talks(track, other, frame))
                    },
                )
            })
            .collect();
        let usual: Vec<Vec<Vec<i16>>> = (0..tracks)
            .map(|track| {
                (0..tracks)
                    .map(|other| match other == track {
                        true => vec![],
                        false => self.usual_delays(track, other, &solos[track]),
                    })
                    .collect()
            })
            .collect();
        // Two people whose sound arrives alike cannot be told apart by it.
        let alike = |track: usize, other: usize| {
            let theirs = &usual[other][track];
            usual[track][other]
                .iter()
                .any(|delay| theirs.iter().any(|theirs| same_delay(*delay, -theirs)))
        };
        for (track, spans) in solos.iter_mut().enumerate() {
            spans.retain(|span| {
                self.others(track).all(|other| {
                    let heard = self.heard_delays(track, other, span);
                    let usual = &usual[track][other];
                    let agreeing = heard
                        .iter()
                        .flatten()
                        .filter(|delay| usual.iter().any(|usual| same_delay(**delay, *usual)));
                    heard.is_empty() || !alike(track, other) && agreeing.count() * 2 >= heard.len()
                })
            });
            for other in self.others(track) {
                let residuals: Vec<f32> = spans
                    .iter()
                    .map(|span| self.residual(track, other, span))
                    .collect();
                let cleanest = residuals.iter().copied().fold(f32::INFINITY, f32::min);
                let mut residuals = residuals.iter();
                spans.retain(|_| {
                    residuals
                        .next()
                        .is_some_and(|residual| *residual <= cleanest + RESIDUAL_RISE)
                });
            }
        }
        solos
    }

    fn others(&self, track: usize) -> impl Iterator<Item = usize> + use<> {
        (0..self.floors.len()).filter(move |other| *other != track)
    }

    fn audible(&self, track: usize, frame: usize) -> bool {
        self.band.levels[track][frame] > (self.floors[track] + AUDIBLE).max(SILENT_DB)
    }

    /// Speech on `other` that `track` does not account for: louder there, or unrelated.
    fn other_talks(&self, track: usize, other: usize, frame: usize) -> bool {
        if self.speech[other][frame] < LIKELY_SPEECH {
            return false;
        }
        if self.audible(other, frame)
            && self.band.levels[other][frame] > self.band.levels[track][frame]
        {
            return true;
        }
        let near = frame.saturating_sub(CORRELATION_REACH)
            ..(frame + CORRELATION_REACH + 1).min(self.frames);
        let audible = near.clone().filter(|frame| self.audible(other, *frame));
        let shared = &self.band.explained_correlation(track, other)[near.clone()];
        audible.count() * 2 >= near.len()
            && shared.iter().sum::<f32>() < UNRELATED * near.len() as f32
    }

    /// The arrival delay of each block in `span` where `other` hears something.
    fn heard_delays(&self, track: usize, other: usize, span: &Span) -> Vec<Option<i16>> {
        (span.start.div_ceil(BLOCK)..span.end / BLOCK)
            .filter(|block| {
                let frames = block * BLOCK..(block + 1) * BLOCK;
                frames.filter(|frame| self.audible(other, *frame)).count() * 2 >= BLOCK
            })
            .map(|block| self.band.arrival_delay_samples(track, other, block))
            .collect()
    }

    /// The delays that keep coming back while `track` talks alone. A strong reflection can
    /// win over the direct sound, so one voice may have two. One block proves nothing.
    fn usual_delays(&self, track: usize, other: usize, spans: &[Span]) -> Vec<i16> {
        let delays: Vec<i16> = spans
            .iter()
            .flat_map(|span| self.heard_delays(track, other, span))
            .flatten()
            .collect();
        let near = |center: &i16| {
            let agreeing = delays.iter().filter(|delay| same_delay(**delay, *center));
            agreeing.count()
        };
        let mut usual: Vec<i16> = delays
            .iter()
            .copied()
            .filter(|center| near(center) >= (delays.len() / USUAL_SHARE).max(2))
            .collect();
        usual.sort_unstable();
        usual.dedup();
        usual
    }

    /// How far below `track` the sound on `other` sits that `track` does not explain, in dB.
    fn residual(&self, track: usize, other: usize, span: &Span) -> f32 {
        let explained = self.band.explained_correlation(track, other);
        let ratios = (span.start..span.end)
            .map(|frame| {
                let unexplained = (1.0 - explained[frame]).max(1e-4);
                (self.band.levels[other][frame] + 10.0 * unexplained.log10())
                    .max(self.floors[other] + AUDIBLE)
                    - self.band.levels[track][frame]
            })
            .collect();
        percentile(ratios, 50)
    }
}

fn same_delay(a: i16, b: i16) -> bool {
    (a - b).abs() <= SAME_DELAY
}

/// The value `percent` of the way up the sorted `values`, or 0 for none.
fn percentile(mut values: Vec<f32>, percent: usize) -> f32 {
    values.sort_by(f32::total_cmp);
    values
        .get(values.len() * percent / 100)
        .copied()
        .unwrap_or(0.0)
}

/// The best spans whose middles are at least `spacing` frames apart.
fn spread(spans: Vec<Span>, spacing: usize) -> Vec<TimeRange> {
    let mut kept: Vec<Span> = vec![];
    for span in spans {
        let middle = |span: &Span| (span.start + span.end) / 2;
        if kept.len() < MAX_SOLOS
            && kept
                .iter()
                .all(|other| middle(other).abs_diff(middle(&span)) >= spacing)
        {
            kept.push(span);
        }
    }
    kept.into_iter().map(TimeRange::from).collect()
}

/// Spans of `length.0..=length.1` frames, the best mean score first and the earliest on a tie.
/// `score` is `Some` for a frame that qualifies. Up to `gap` other frames in a row stay
/// inside a span and score nothing, but a frame that `breaks` always ends it. A long run
/// gives its middle, away from its edges.
fn spans(
    frames: usize,
    length: (usize, usize),
    gap: usize,
    score: impl Fn(usize) -> Option<f32>,
    breaks: impl Fn(usize) -> bool,
) -> Vec<Span> {
    let breaks: Vec<bool> = (0..frames).map(breaks).collect();
    let scores: Vec<Option<f32>> = (0..frames)
        .map(|frame| score(frame).filter(|_| !breaks[frame]))
        .collect();
    let mut found: Vec<Span> = vec![];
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
        while frame < frames && frame - end <= gap && !breaks[frame] {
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
        found.push(Span {
            score: scores[first..first + take].iter().flatten().sum::<f32>() / take as f32,
            start: first,
            end: first + take,
        });
    }
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TICKS_PER_SECOND, acoustics::PairFacts};

    #[allow(dead_code)]
    mod fixture {
        use crate as rust_app;
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/common/supervised_fixture.rs"
        ));
    }

    /// One track's frames from `(count, value)` parts.
    fn row<T: Copy>(parts: &[(usize, T)]) -> Vec<T> {
        parts
            .iter()
            .flat_map(|&(count, value)| std::iter::repeat_n(value, count))
            .collect()
    }

    /// `delays` says when tracks 0 and 1 share their sound and how much earlier 0 hears it.
    fn find(
        speech: &[Vec<f32>],
        levels: &[Vec<f32>],
        delays: &[(usize, Option<i16>)],
    ) -> ExampleSuggestions {
        let delays = row(delays);
        let pairs = (levels.len() == 2)
            .then(|| PairFacts {
                a: 0,
                b: 1,
                explained: delays.iter().map(|d| d.map_or(0.0, |_| 0.8)).collect(),
                block_lags: delays.iter().step_by(BLOCK).copied().collect(),
            })
            .into_iter()
            .collect();
        let band = SpeechBandFacts {
            levels: levels.to_vec(),
            pairs,
        };
        ExampleSuggestions::find(speech, &band, u64::MAX)
    }

    fn frames(start: u64, end: u64) -> TimeRange {
        TimeRange {
            start: start * OWNERSHIP_FRAME_TICKS,
            end: end * OWNERSHIP_FRAME_TICKS,
        }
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
        let heard = |second| [(100, Some(20)), (80, None), (120, second), (100, None)];
        let found = find(&speech, &levels, &heard(Some(-20)));
        assert_eq!(found.room_tone, Some(frames(100, 180)));
        assert_eq!(found.solos, [[frames(0, 100)], [frames(180, 300)]]);

        // Both voices arriving alike, or bleed that matches nothing, proves no solo.
        for second in [Some(20), Some(17)] {
            let alike = find(&speech, &levels, &heard(second));
            assert_eq!(alike.solos, [const { Vec::<TimeRange>::new() }; 2]);
        }
        let unrelated = find(&speech, &levels, &heard(None));
        assert_eq!(unrelated.solos, [vec![frames(0, 100)], vec![]]);
    }

    #[test]
    fn a_reflection_gives_one_voice_two_delays_and_a_stranger_ends_a_solo() {
        let speech = [row(&[(160, 0.95)]), row(&[(160, 0.9)])];
        let levels = [row(&[(160, -20.0)]), row(&[(160, -35.0)])];
        let reflected = find(&speech, &levels, &[(80, Some(25)), (80, Some(15))]);
        assert_eq!(reflected.solos, [vec![frames(17, 142)], vec![]]);
        // Most of this run is one voice, but its end has speech the talker does not explain.
        let joined = find(&speech, &levels, &[(96, Some(25)), (64, None)]);
        assert_eq!(joined.solos[0].len(), 1);
        assert!(joined.solos[0][0].end <= frames(0, 100).end, "{joined:?}");
    }

    #[test]
    fn spans_keep_to_the_length_limits() {
        // Long runs give their middle: at most 4 seconds of speech and 3 of room tone.
        let found = find(
            &[row(&[(200, 0.95), (200, 0.0)])],
            &[row(&[(200, -20.0), (200, -60.0)])],
            &[],
        );
        assert_eq!(found.solos, [[frames(37, 162)]]);
        assert_eq!(found.room_tone, Some(frames(253, 346)));

        // 1.3 seconds of speech and 1 second of quiet are too short to offer.
        let brief = find(
            &[row(&[(40, 0.95), (30, 0.0), (40, 0.95), (30, 0.0)])],
            &[row(&[(40, -20.0), (30, -60.0), (40, -20.0), (30, -60.0)])],
            &[],
        );
        assert_eq!(brief, nothing(1));
    }

    #[test]
    fn solos_are_spread_over_the_recording_with_the_best_first() {
        // Eight solos of 80 frames, each louder than the last: neighbors are a tenth apart.
        let parts = |quiet: f32, loud: &dyn Fn(usize) -> f32| {
            row(&(0..8)
                .flat_map(|n| [(80, loud(n)), (20, quiet)])
                .collect::<Vec<_>>())
        };
        let speech = [parts(0.0, &|_| 0.95), parts(0.0, &|_| 0.0)];
        let levels = [
            parts(-60.0, &|n| -30.0 + n as f32),
            parts(-60.0, &|_| -60.0),
        ];
        let band = SpeechBandFacts {
            levels: levels.to_vec(),
            pairs: vec![PairFacts {
                a: 0,
                b: 1,
                explained: vec![0.0; 800],
                block_lags: vec![None; 100],
            }],
        };
        // Bleed under the room floor needs no delay.
        let all = ExampleSuggestions::find(&speech, &band, u64::MAX);
        assert_eq!(
            all.solos[0],
            [
                frames(700, 780),
                frames(600, 680),
                frames(500, 580),
                frames(400, 480)
            ]
        );
        assert!(all.solos[1].is_empty());
        // Nothing is taken from beyond the end of the shortest source.
        let short = ExampleSuggestions::find(&speech, &band, frames(0, 350).end);
        assert_eq!(short.solos[0][0], frames(200, 280));
    }

    #[test]
    fn the_cleanest_room_tone_wins() {
        let found = find(
            &[row(&[(60, 0.02), (100, 0.95), (60, 0.02)])],
            &[row(&[(60, -45.0), (100, -20.0), (60, -70.0)])],
            &[],
        );
        assert_eq!(found.room_tone, Some(frames(160, 220)));
    }

    #[test]
    fn bleed_is_not_a_solo_and_short_pauses_stay_inside_one() {
        // Speaker 2's track hears speaker 1 clearly, but 15 dB quieter.
        let speech = [
            row(&[(30, 0.95), (3, 0.2), (27, 0.95), (3, 0.2), (37, 0.95)]),
            row(&[(100, 0.9)]),
        ];
        let levels = [row(&[(100, -20.0)]), row(&[(100, -35.0)])];
        let found = find(&speech, &levels, &[(100, Some(20))]);
        assert_eq!(found.solos, [vec![frames(0, 100)], vec![]]);
        assert_eq!(found.room_tone, None);

        // A longer pause ends the span, and neither half is long enough.
        let paused = find(
            &[row(&[(50, 0.95), (6, 0.2), (44, 0.95)])],
            &[row(&[(100, -20.0)])],
            &[],
        );
        assert_eq!(paused, nothing(1));
    }

    fn nothing(solos: usize) -> ExampleSuggestions {
        ExampleSuggestions {
            room_tone: None,
            solos: vec![vec![]; solos],
        }
    }

    #[test]
    fn crosstalk_silence_and_steady_noise_offer_nothing() {
        let crosstalk = find(
            &[row(&[(300, 0.95)]), row(&[(300, 0.95)])],
            &[row(&[(300, -20.0)]), row(&[(300, -21.0)])],
            &[(300, None)],
        );
        assert_eq!(crosstalk, nothing(2));
        let one = |speech, level| find(&[row(&[(300, speech)])], &[row(&[(300, level)])], &[]);
        assert_eq!(one(0.0, -120.0), nothing(1));
        assert_eq!(one(0.02, -50.0), nothing(1));
        // Speech between stretches of digital silence has no room tone to offer.
        let gated = find(
            &[row(&[(100, 0.0), (100, 0.95), (100, 0.0)])],
            &[row(&[(100, -120.0), (100, -20.0), (100, -120.0)])],
            &[],
        );
        assert_eq!(gated.room_tone, None);
        assert_eq!(find(&[], &[], &[]), nothing(0));
        // A muted microphone hears nobody, so it cannot contradict a solo.
        let muted = find(
            &[row(&[(100, 0.95)]), row(&[(100, 0.0)])],
            &[row(&[(100, -20.0)]), row(&[(100, -120.0)])],
            &[(100, None)],
        );
        assert_eq!(muted.solos, [vec![frames(0, 100)], vec![]]);
    }

    /// The worst speech detector: it hears a voice on every track where anything is audible.
    fn eager_speech(band: &SpeechBandFacts) -> Vec<Vec<f32>> {
        let heard = |level: &f32| if *level > -60.0 { 0.95 } else { 0.0 };
        let rows = band.levels.iter();
        rows.map(|row| row.iter().map(heard).collect()).collect()
    }

    /// The fixtures' solos last about a second, so their evidence is played this much slower.
    const SLOWER: usize = 4;

    fn slower(band: SpeechBandFacts) -> SpeechBandFacts {
        fn repeat<T: Copy>(row: &[T]) -> Vec<T> {
            row.iter()
                .flat_map(|&value| std::iter::repeat_n(value, SLOWER))
                .collect()
        }
        SpeechBandFacts {
            levels: band.levels.iter().map(|row| repeat(row)).collect(),
            pairs: band
                .pairs
                .iter()
                .map(|pair| PairFacts {
                    a: pair.a,
                    b: pair.b,
                    explained: repeat(&pair.explained),
                    block_lags: repeat(&pair.block_lags),
                })
                .collect(),
        }
    }

    #[test]
    fn no_fixture_solo_holds_another_voice() {
        // Which speakers must get a solo. In the echoey room no delay can be trusted, the loud
        // neighbor's own solo is not 6 dB clear, and the last room gives both voices one delay.
        for (name, room, found) in [
            ("echo", fixture::echo_session(), vec![false, false]),
            (
                "latency",
                fixture::fixed_channel_latency_session(),
                vec![true, true],
            ),
            (
                "loud neighbor",
                fixture::loud_neighbor_session(),
                vec![false, true],
            ),
            (
                "two into third",
                fixture::two_into_third_session(),
                vec![true, true, true],
            ),
            ("moved mic", fixture::moved_mic_session(), vec![true, true]),
            (
                "quiet overlap",
                fixture::quiet_overlap_session(0.08),
                vec![false, false],
            ),
        ] {
            let band = SpeechBandFacts::prepare_analysis_tracks(&room.audio, None).unwrap();
            let band = slower(band);
            let solos = ExampleSuggestions::find(&eager_speech(&band), &band, u64::MAX).solos;
            for (track, solos) in solos.iter().enumerate() {
                for solo in solos {
                    let slow = SLOWER as u64;
                    let touched = |truth: &&fixture::TruthInterval| {
                        solo.start < truth.end * slow && solo.end > truth.start * slow
                    };
                    let truth: Vec<_> = room.truth.iter().filter(touched).collect();
                    assert!(
                        !truth.is_empty() && truth.iter().all(|truth| truth.active == [track]),
                        "{name}: track {track} {solo:?} covers {truth:?}"
                    );
                }
            }
            let given: Vec<bool> = solos.iter().map(|solos| !solos.is_empty()).collect();
            assert_eq!(given, found, "{name}");
            std::fs::remove_dir_all(room.root).unwrap();
        }
    }

    /// Two microphones 3 ms apart. `second` gives speaker 1's gain in each second.
    fn two_voices(first: &[f32], second: &[f32]) -> Vec<Vec<TimeRange>> {
        const RATE: usize = 48_000;
        const APART: usize = RATE * 3 / 1000;
        let voice = |gains: &[f32], seed| -> Vec<f32> {
            let noise = fixture::seeded_noise(gains.len() * RATE, seed, 0.2);
            let gain = |sample: usize| gains[sample / RATE].max(1e-4);
            let samples = noise.iter().enumerate();
            samples.map(|(i, sample)| sample * gain(i)).collect()
        };
        let voices = [voice(first, 11), voice(second, 22)];
        let mut tracks = voices.clone();
        fixture::delay_into(&voices[1], APART, 0.1, &mut tracks[0]);
        fixture::delay_into(&voices[0], APART, 0.2, &mut tracks[1]);
        let tracks: Vec<&[f32]> = tracks.iter().map(Vec::as_slice).collect();
        let band = SpeechBandFacts::prepare(&tracks, None).unwrap();
        ExampleSuggestions::find(&eager_speech(&band), &band, u64::MAX).solos
    }

    #[test]
    fn a_quiet_second_voice_is_not_a_solo() {
        let first = row(&[(1, 0.0), (4, 1.0), (6, 0.0), (4, 1.0)]);
        for quiet in [0.25, 0.15, 0.08] {
            let second = row(&[(6, 0.0), (4, 1.0), (1, 0.0), (4, quiet)]);
            let solos = two_voices(&first, &second);
            for (solos, (start, end)) in solos.iter().zip([(1, 5), (6, 10)]) {
                assert_eq!(solos.len(), 1, "gain {quiet}: {solos:?}");
                // The first and last frame may straddle the edge.
                assert!(
                    solos[0].start + OWNERSHIP_FRAME_TICKS > start * TICKS_PER_SECOND
                        && solos[0].end < end * TICKS_PER_SECOND + OWNERSHIP_FRAME_TICKS,
                    "gain {quiet}: {solos:?}"
                );
            }
        }
    }

    #[test]
    fn constant_overlap_has_no_solo() {
        let talking = [1.0; 20];
        assert_eq!(two_voices(&talking, &talking), nothing(2).solos);
        assert_eq!(two_voices(&talking, &[0.4; 20]), nothing(2).solos);
    }
}
