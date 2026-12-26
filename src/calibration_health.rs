//! Where another example would help, read from a completed analysis. No widgets.
use crate::{OWNERSHIP_FRAME_TICKS, SpeakerId, TimeRange};

/// The ownership hysteresis band of `TemporalSettings`: estimates inside it decide nothing.
const LOW: f32 = 0.2;
const HIGH: f32 = 0.8;
/// Speech detection at or above this counts as someone talking.
const SPEECH: f32 = 0.5;
/// Borderline frames this close together belong to one spot (about a quarter second).
const MAX_GAP: usize = 8;
/// Shorter spots are too brief to label (about a third of a second).
const MIN_FRAMES: usize = 10;
/// Only the spots most worth labeling are offered, so the guidance stays short.
const MAX_SPOTS: usize = 5;

/// What the examples left unsettled. Navigation help only: it never blocks export.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalibrationHealth {
    /// (talker, microphone) pairs whose bleed the solo examples could not measure.
    pub unreliable_bleed: Vec<(SpeakerId, SpeakerId)>,
    /// Unlabeled speech the analysis could not assign, most worth labeling first.
    pub uncertain_spots: Vec<TimeRange>,
}

impl CalibrationHealth {
    /// `probabilities` and `speech` hold one row of ownership frames for each track.
    pub(crate) fn new(
        unreliable_bleed: Vec<(SpeakerId, SpeakerId)>,
        probabilities: &[Vec<f32>],
        speech: &[Vec<f32>],
        labeled: &[TimeRange],
    ) -> Self {
        let frames = probabilities.iter().map(Vec::len).max().unwrap_or(0);
        let mut is_labeled = vec![false; frames];
        for range in labeled {
            let end = (range.end.div_ceil(OWNERSHIP_FRAME_TICKS) as usize).min(frames);
            let start = ((range.start / OWNERSHIP_FRAME_TICKS) as usize).min(end);
            is_labeled[start..end].fill(true);
        }
        // First frame, one past the last borderline frame, and summed ambiguity.
        let mut spans: Vec<(usize, usize, f32)> = vec![];
        let mut open = false;
        for (frame, &labeled) in is_labeled.iter().enumerate() {
            if labeled {
                open = false;
                continue;
            }
            let ambiguity = probabilities
                .iter()
                .zip(speech)
                .filter_map(|(probabilities, speech)| {
                    let probability = *probabilities.get(frame)?;
                    (probability > LOW
                        && probability < HIGH
                        && speech.get(frame).is_some_and(|speech| *speech >= SPEECH))
                    .then_some(1.0 - (2.0 * probability - 1.0).abs())
                })
                .reduce(f32::max);
            let Some(ambiguity) = ambiguity else {
                continue;
            };
            if let Some(span) = spans
                .last_mut()
                .filter(|span| open && frame - span.1 <= MAX_GAP)
            {
                span.1 = frame + 1;
                span.2 += ambiguity;
            } else {
                spans.push((frame, frame + 1, ambiguity));
            }
            open = true;
        }
        spans.retain(|span| span.1 - span.0 >= MIN_FRAMES);
        spans.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
        spans.truncate(MAX_SPOTS);
        Self {
            unreliable_bleed,
            uncertain_spots: spans
                .into_iter()
                .map(|(start, end, _)| TimeRange {
                    start: start as u64 * OWNERSHIP_FRAME_TICKS,
                    end: end as u64 * OWNERSHIP_FRAME_TICKS,
                })
                .collect(),
        }
    }

    /// What to do next, in the owner's words.
    pub fn summary(&self) -> String {
        let mut lines = vec![];
        match self.unreliable_bleed[..] {
            [] => {}
            [(talker, microphone)] => lines.push(format!(
                "Speaker {} bleed into Speaker {} could use a clearer solo example",
                talker.0, microphone.0
            )),
            _ => {
                let mut talkers: Vec<_> = self
                    .unreliable_bleed
                    .iter()
                    .map(|(talker, _)| talker.0)
                    .collect();
                talkers.sort_unstable();
                talkers.dedup();
                let names: Vec<_> = talkers
                    .iter()
                    .map(|talker| format!("Speaker {talker}"))
                    .collect();
                lines.push(format!(
                    "Bleed from {} could use clearer solo examples",
                    names.join(", ")
                ));
            }
        }
        match self.uncertain_spots.len() {
            0 => {}
            1 => {
                lines.push("1 borderline spot found — labeling it can sharpen detection".to_owned())
            }
            count => lines.push(format!(
                "{count} borderline spots found — labeling one can sharpen detection"
            )),
        }
        if lines.is_empty() {
            "Calibration looks solid · audition Processed/Removed and add examples only if you hear mistakes.".to_owned()
        } else {
            lines.join("\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One track that is talking throughout, with `borderline` frame ranges at `probability`.
    fn health(borderline: &[(usize, usize, f32)], labeled: &[TimeRange]) -> CalibrationHealth {
        let mut probabilities = vec![0.95_f32; 200];
        for &(start, end, probability) in borderline {
            probabilities[start..end].fill(probability);
        }
        CalibrationHealth::new(vec![], &[probabilities], &[vec![1.0; 200]], labeled)
    }

    fn frames(start: u64, end: u64) -> TimeRange {
        TimeRange {
            start: start * OWNERSHIP_FRAME_TICKS,
            end: end * OWNERSHIP_FRAME_TICKS,
        }
    }

    #[test]
    fn borderline_spans_rank_by_duration_and_ambiguity() {
        let health = health(
            &[
                (10, 30, 0.7),
                (60, 80, 0.5),
                (100, 150, 0.7),
                // Too brief to label.
                (180, 185, 0.5),
            ],
            &[],
        );
        assert_eq!(
            health.uncertain_spots,
            [frames(100, 150), frames(60, 80), frames(10, 30)]
        );
    }

    #[test]
    fn quiet_and_decided_frames_are_not_borderline() {
        let decided = CalibrationHealth::new(
            vec![],
            &[vec![0.1; 100], vec![0.9; 100]],
            &[vec![1.0; 100], vec![1.0; 100]],
            &[],
        );
        let quiet = CalibrationHealth::new(vec![], &[vec![0.5; 100]], &[vec![0.1; 100]], &[]);
        assert_eq!(decided, CalibrationHealth::default());
        assert_eq!(quiet, CalibrationHealth::default());
    }

    #[test]
    fn labeled_ranges_leave_the_borderline_candidates() {
        let borderline = [(10, 30, 0.5), (100, 150, 0.5)];
        assert_eq!(health(&borderline, &[]).uncertain_spots.len(), 2);
        let labeled = health(&borderline, &[frames(100, 150)]);
        assert_eq!(labeled.uncertain_spots, [frames(10, 30)]);
        // A label inside a spot keeps only the unlabeled parts long enough to mark.
        let split = health(&borderline, &[frames(105, 145)]);
        assert_eq!(split.uncertain_spots, [frames(10, 30)]);
    }

    #[test]
    fn summary_is_plain_language() {
        let solid = CalibrationHealth::default();
        assert!(solid.summary().starts_with("Calibration looks solid"));

        let pair = CalibrationHealth {
            unreliable_bleed: vec![(SpeakerId(2), SpeakerId(1))],
            uncertain_spots: vec![frames(0, 20)],
        };
        assert_eq!(
            pair.summary(),
            "Speaker 2 bleed into Speaker 1 could use a clearer solo example\n\
             1 borderline spot found — labeling it can sharpen detection"
        );

        let several = CalibrationHealth {
            unreliable_bleed: vec![
                (SpeakerId(3), SpeakerId(1)),
                (SpeakerId(1), SpeakerId(2)),
                (SpeakerId(3), SpeakerId(2)),
            ],
            uncertain_spots: vec![frames(0, 20), frames(40, 60), frames(80, 100)],
        };
        assert_eq!(
            several.summary(),
            "Bleed from Speaker 1, Speaker 3 could use clearer solo examples\n\
             3 borderline spots found — labeling one can sharpen detection"
        );
    }
}
