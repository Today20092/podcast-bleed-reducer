//! Joint evidence is prepared once; calibration and controls only derive decisions.
use super::{CalibrationKind, Decision, OwnershipSettings, Region, detector::preserve_nearby};
use crate::{
    AutomixParameters, RenderBlocker,
    acoustics::speech_band::{PairFacts, SpeechBandFacts},
    storage::check_cancelled,
    vad::DetectorFacts,
};
use std::sync::atomic::AtomicBool;

const FRAME: usize = 1536;

#[derive(Clone, Copy, Debug)]
struct Leakage {
    level_db: f32,
    residual_db: f32,
}

#[derive(Debug)]
pub(crate) struct JointFacts {
    band: SpeechBandFacts,
    floors: Vec<f32>,
    leakage: Vec<Vec<Option<Leakage>>>,
}

impl JointFacts {
    pub(crate) fn retained_bytes(&self) -> usize {
        (self.band.levels.iter().map(Vec::capacity).sum::<usize>()
            + self.floors.capacity()
            + self
                .band
                .pairs
                .iter()
                .map(|p| p.explained.capacity())
                .sum::<usize>())
            * std::mem::size_of::<f32>()
            + self
                .leakage
                .iter()
                .map(|v| v.capacity() * std::mem::size_of::<Option<Leakage>>())
                .sum::<usize>()
    }
    #[cfg(test)]
    pub(crate) fn prepare(
        tracks: &[&[f32]],
        cancelled: Option<&AtomicBool>,
    ) -> Result<Self, RenderBlocker> {
        Ok(Self::from_band(SpeechBandFacts::prepare(
            tracks, cancelled,
        )?))
    }

    pub(crate) fn prepare_analysis_tracks(
        tracks: &[crate::PreparedAnalysisAudio],
        cancelled: Option<&AtomicBool>,
    ) -> Result<Self, RenderBlocker> {
        Ok(Self::from_band(SpeechBandFacts::prepare_analysis_tracks(
            tracks, cancelled,
        )?))
    }

    fn from_band(band: SpeechBandFacts) -> Self {
        let track_count = band.levels.len();
        let frames = band.levels.first().map_or(0, Vec::len);
        let floors = band
            .levels
            .iter()
            .map(|v| quantile(v.clone(), 0.1).max(-120.0))
            .collect();
        let mut result = Self {
            band,
            floors,
            leakage: vec![vec![None; track_count]; track_count],
        };
        for pair in &result.band.pairs {
            for (source, target) in [(pair.a, pair.b), (pair.b, pair.a)] {
                let selected = (0..frames).filter(|&frame| {
                    result.band.levels[source][frame] > result.floors[source] + 6.0
                        && result.band.levels[target][frame] - result.band.levels[source][frame]
                            < -8.0
                        && pair.explained[frame] >= 0.25
                });
                result.leakage[source][target] = result.learn(pair, source, target, selected);
            }
        }
        result
    }

    fn learn(
        &self,
        pair: &PairFacts,
        source: usize,
        target: usize,
        frames: impl Iterator<Item = usize>,
    ) -> Option<Leakage> {
        let mut levels = Vec::new();
        let mut residuals = Vec::new();
        for frame in frames {
            let difference = self.band.levels[target][frame] - self.band.levels[source][frame];
            levels.push(difference);
            residuals.push(difference + db((1.0 - pair.explained[frame]).max(1e-5)));
        }
        (levels.len() >= 3).then(|| Leakage {
            level_db: quantile(levels, 0.5),
            residual_db: quantile(residuals, 0.5),
        })
    }

    pub(crate) fn regions(
        &self,
        facts: &DetectorFacts,
        parameters: AutomixParameters,
        settings: &OwnershipSettings,
        cancelled: Option<&AtomicBool>,
    ) -> Result<Vec<Region>, RenderBlocker> {
        check_cancelled(cancelled)?;
        // Sources may differ by one sample, so either side can hold one frame more.
        let frames = self.band.levels.first().map_or(0, Vec::len);
        let frames = facts
            .probabilities
            .iter()
            .fold(frames, |frames, track| frames.min(track.len()));
        let tracks = self.band.levels.len();
        let mut floors = self.floors.clone();
        let mut leakage = self.leakage.clone();
        let mut room = vec![Vec::new(); tracks];
        let mut solo = vec![Vec::new(); tracks];
        // Engine/cache boundaries validate source identity and ranges before this call.
        for example in &settings.examples {
            let start = crate::timebase::detector_frame(example.start, crate::Rounding::Ceil)?;
            let end = crate::timebase::detector_frame(example.end, crate::Rounding::Floor)?;
            let selected = start.div_ceil(FRAME)..end / FRAME;
            match example.kind {
                CalibrationKind::RoomTone => {
                    room[example.track].extend(selected.map(|f| self.band.levels[example.track][f]))
                }
                CalibrationKind::SoloSpeech => solo[example.track].extend(selected),
            }
        }
        for track in 0..tracks {
            if !room[track].is_empty() {
                floors[track] = quantile(std::mem::take(&mut room[track]), 0.5).max(-120.0);
            }
            solo[track].sort_unstable();
            solo[track].dedup();
            if !solo[track].is_empty()
                && solo[track]
                    .iter()
                    .filter(|&&f| self.band.levels[track][f] > -100.0)
                    .count()
                    < 3
            {
                return Err(RenderBlocker(
                    "solo-speech example contains no usable speech-band energy".into(),
                ));
            }
        }
        for pair in &self.band.pairs {
            for (source, target) in [(pair.a, pair.b), (pair.b, pair.a)] {
                if !solo[source].is_empty() {
                    // Do not treat unrelated audible sound in a declared solo
                    // example as the room's tolerated copy residual.
                    let audible: Vec<_> = solo[source]
                        .iter()
                        .copied()
                        .filter(|&f| {
                            self.band.levels[source][f] > -100.0
                                && self.band.levels[target][f] > floors[target] + 6.0
                        })
                        .map(|f| pair.explained[f])
                        .collect();
                    if audible.len() >= 3 && quantile(audible, 0.5) < 0.1 {
                        return Err(RenderBlocker(format!(
                            "Solo-speech example for track {} does not show clear copied speech on track {}. Choose a clearer solo interval or remove this example.",
                            source + 1,
                            target + 1
                        )));
                    }
                    leakage[source][target] = self.learn(
                        pair,
                        source,
                        target,
                        solo[source]
                            .iter()
                            .copied()
                            .filter(|&f| self.band.levels[source][f] > -100.0),
                    );
                    // A known direct microphone overrides the opposite automatic level ordering.
                    if solo[target].is_empty() {
                        leakage[target][source] = None;
                    }
                }
            }
        }
        let mut active = vec![vec![false; frames]; tracks];
        let mut copied = vec![vec![false; frames]; tracks];
        let mut speech = vec![false; frames];
        for frame in 0..frames {
            if frame % 1024 == 0 {
                check_cancelled(cancelled)?;
            }
            speech[frame] =
                (0..tracks).any(|t| facts.probabilities[t][frame] >= parameters.speech_sensitivity);
            for track in 0..tracks {
                active[track][frame] = facts.probabilities[track][frame]
                    >= parameters.speech_sensitivity
                    && self.band.levels[track][frame]
                        > floors[track] + parameters.bleed_discrimination_db;
            }
            for pair in &self.band.pairs {
                for (source, target) in [(pair.a, pair.b), (pair.b, pair.a)] {
                    if let Some(model) = leakage[source][target] {
                        let difference =
                            self.band.levels[target][frame] - self.band.levels[source][frame];
                        let residual = difference + db((1.0 - pair.explained[frame]).max(1e-5));
                        // Unlabelled overlap cannot teach its own suppression threshold.
                        // Only a declared solo example can establish acoustic residual.
                        let residual_is_safe = !solo[source].is_empty()
                            || pair.explained[frame] >= 0.9999
                            || self.band.levels[source][frame] + residual
                                <= floors[target] + parameters.bleed_discrimination_db;
                        // Cross-microphone speech alone is not a target voice.
                        // A correlated copy with excess independent residual is:
                        // preserve it even when the quieter voice misses its own VAD.
                        let source_has_voice = facts.probabilities[source][frame]
                            >= parameters.speech_sensitivity
                            && self.band.levels[source][frame]
                                > floors[source] + parameters.bleed_discrimination_db;
                        if source_has_voice
                            && self.band.levels[source][frame] + residual > floors[target] + parameters.bleed_discrimination_db
                            // A rough acoustic fit cannot distinguish room variation
                            // from a new voice below VAD. Require a well-fit example.
                            && model.residual_db <= model.level_db - 10.0
                            && residual > model.residual_db + 3.0
                        {
                            active[target][frame] = true;
                        }
                        if source_has_voice
                            && residual_is_safe
                            && pair.explained[frame] >= 0.25
                            && (!solo[source].is_empty() || difference < -8.0)
                            && difference <= model.level_db + 3.0
                            && residual <= model.residual_db + 3.0
                        {
                            copied[target][frame] = true;
                        }
                    }
                }
            }
        }
        for track in 0..tracks {
            check_cancelled(cancelled)?;
            // A single isolated copied frame does not close a microphone.
            let stable: Vec<_> = (0..frames)
                .map(|f| {
                    copied[track][f]
                        && (f > 0 && copied[track][f - 1] || f + 1 < frames && copied[track][f + 1])
                })
                .collect();
            for (f, &copy) in stable.iter().enumerate() {
                active[track][f] &= !copy;
            }
            let padding = (parameters.speech_padding_ms / 32.0).round() as usize;
            active[track] = preserve_nearby(&active[track], padding);
            // Apply padding after removing copied candidates. A track's own
            // nearby independent/ambiguous speech must retain its word boundaries.
        }
        let mut regions: Vec<Region> = Vec::new();
        for frame in 0..frames {
            if frame % 1024 == 0 {
                check_cancelled(cancelled)?;
            }
            let owners: Vec<_> = (0..tracks).filter(|&t| active[t][frame]).collect();
            let decision = if !owners.is_empty() {
                Decision::Owned(owners)
            } else if !speech[frame]
                && (0..tracks).all(|t| {
                    self.band.levels[t][frame] <= floors[t] + parameters.bleed_discrimination_db
                })
            {
                Decision::NoSpeech
            } else {
                Decision::Uncertain
            };
            let end = ((frame + 1) * FRAME).min(facts.sample_count);
            if let Some(previous) = regions.last_mut()
                && previous.decision == decision
            {
                previous.end = crate::timebase::detector_time(end);
            } else {
                regions.push(Region {
                    start: crate::timebase::detector_time(frame * FRAME),
                    end: crate::timebase::detector_time(end),
                    decision,
                });
            }
        }
        Ok(regions)
    }
}

fn db(power: f32) -> f32 {
    10.0 * power.max(1e-20).log10()
}

fn quantile(mut values: Vec<f32>, fraction: f32) -> f32 {
    if values.is_empty() {
        return -200.0;
    }
    let last = values.len() - 1;
    let index = ((last as f64 * f64::from(fraction)) as usize).min(last);
    *values.select_nth_unstable_by(index, f32::total_cmp).1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_shorter_evidence_is_never_indexed() {
        let regions = |tracks: &[&[f32]], facts: &DetectorFacts| {
            JointFacts::prepare(tracks, None)
                .unwrap()
                .regions(
                    facts,
                    AutomixParameters::default(),
                    &OwnershipSettings::default(),
                    None,
                )
                .unwrap()
        };
        let empty = |tracks| DetectorFacts {
            sample_count: 0,
            probabilities: vec![vec![]; tracks],
            energies: vec![vec![]; tracks],
            noise_floors: vec![f32::INFINITY; tracks],
        };
        assert!(regions(&[], &empty(0)).is_empty());
        assert!(regions(&[&[], &[]], &empty(2)).is_empty());

        // Speech evidence for one frame, sound for one sample more.
        let sound = vec![0.1; FRAME + 1];
        let mut short = facts(&[&sound[..FRAME], &sound[..FRAME]]);
        short.sample_count = FRAME;
        let found = regions(&[&sound, &sound], &short);
        assert_eq!(
            found.last().unwrap().end,
            crate::timebase::detector_time(FRAME)
        );
    }

    fn signal(count: usize, phase: f32) -> Vec<f32> {
        (0..count)
            .map(|i| {
                if i < 48_000 {
                    0.0
                } else {
                    let t = i as f32;
                    0.15 * ((t * 0.071 + phase).sin()
                        + 0.4 * (t * 0.019 + (t * 0.0007).sin() + phase).sin())
                }
            })
            .collect()
    }

    fn facts(tracks: &[&[f32]]) -> DetectorFacts {
        DetectorFacts {
            sample_count: tracks[0].len(),
            probabilities: tracks
                .iter()
                .map(|_| vec![0.99; tracks[0].len().div_ceil(1536)])
                .collect(),
            energies: tracks
                .iter()
                .map(|samples| {
                    samples
                        .chunks(1536)
                        .map(|frame| {
                            10.0 * (frame.iter().map(|x| x * x).sum::<f32>() / frame.len() as f32)
                                .max(1e-20)
                                .log10()
                        })
                        .collect()
                })
                .collect(),
            noise_floors: vec![-100.0; tracks.len()],
        }
    }

    #[test]
    fn delayed_inverted_speech_copy_loses_ownership() {
        let direct = signal(144_000, 0.0);
        let copy: Vec<_> = (0..direct.len())
            .map(|i| -0.25 * direct.get(i.wrapping_sub(156)).copied().unwrap_or(0.0))
            .collect();
        let tracks = [direct.as_slice(), copy.as_slice()];
        let regions = JointFacts::prepare(&tracks, None)
            .unwrap()
            .regions(
                &facts(&tracks),
                AutomixParameters::default(),
                &OwnershipSettings {
                    enabled: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(
            regions
                .iter()
                .find(|r| r.start <= crate::timebase::detector_time(96_000)
                    && r.end > crate::timebase::detector_time(96_000))
                .unwrap()
                .decision,
            Decision::Owned(vec![0])
        );
    }

    #[test]
    fn solo_example_resolves_reversed_recording_gain_and_preserves_quiet_overlap() {
        use crate::legacy::{CalibrationExample, CalibrationKind};
        let direct = signal(240_000, 0.0);
        let copy: Vec<_> = (0..direct.len())
            .map(|i| {
                1.6 * direct.get(i.wrapping_sub(114)).copied().unwrap_or(0.0)
                    + if i >= 144_000 {
                        0.06 * (i as f32 * 0.047).sin()
                    } else {
                        0.0
                    }
            })
            .collect();
        let tracks = [direct.as_slice(), copy.as_slice()];
        let joint = JointFacts::prepare(&tracks, None).unwrap();
        let settings = OwnershipSettings {
            enabled: true,
            examples: vec![CalibrationExample {
                kind: CalibrationKind::SoloSpeech,
                track: 0,
                start: crate::timebase::detector_time(60_000),
                end: crate::timebase::detector_time(120_000),
            }],
            ..Default::default()
        };
        let mut evidence = facts(&tracks);
        // Quiet independent speech can fall below its own microphone's VAD threshold.
        evidence.probabilities[1].fill(0.01);
        let regions = joint
            .regions(&evidence, AutomixParameters::default(), &settings, None)
            .unwrap();
        let at = |sample| {
            &regions
                .iter()
                .find(|r| {
                    r.start <= crate::timebase::detector_time(sample)
                        && r.end > crate::timebase::detector_time(sample)
                })
                .unwrap()
                .decision
        };
        assert_eq!(at(96_000), &Decision::Owned(vec![0]));
        assert_eq!(at(192_000), &Decision::Owned(vec![0, 1]));
    }

    #[test]
    fn guided_filtered_bleed_is_reduced_while_a_quiet_third_speaker_stays_owned() {
        use crate::legacy::{CalibrationExample, CalibrationKind};
        let direct = signal(144_000, 0.0);
        let mut low = 0.0;
        let copy: Vec<_> = (0..direct.len())
            .map(|i| {
                low += 0.06 * (direct.get(i.wrapping_sub(162)).copied().unwrap_or(0.0) - low);
                -0.2 * low
            })
            .collect();
        let quiet: Vec<_> = (0..direct.len())
            .map(|i| {
                if i < 96_000 {
                    0.0
                } else {
                    0.007 * (i as f32 * 0.047).sin()
                }
            })
            .collect();
        let tracks = [direct.as_slice(), copy.as_slice(), quiet.as_slice()];
        let joint = JointFacts::prepare(&tracks, None).unwrap();
        let settings = OwnershipSettings {
            enabled: true,
            examples: vec![CalibrationExample {
                kind: CalibrationKind::SoloSpeech,
                track: 0,
                start: crate::timebase::detector_time(60_000),
                end: crate::timebase::detector_time(84_000),
            }],
            ..Default::default()
        };
        let regions = joint
            .regions(
                &facts(&tracks),
                AutomixParameters::default(),
                &settings,
                None,
            )
            .unwrap();
        assert_eq!(
            regions
                .iter()
                .find(|r| r.start <= crate::timebase::detector_time(96_000)
                    && r.end > crate::timebase::detector_time(96_000))
                .unwrap()
                .decision,
            Decision::Owned(vec![0, 2])
        );
    }

    #[test]
    fn room_tone_teaches_a_floor_when_automatic_background_estimate_is_too_high() {
        use crate::legacy::{CalibrationExample, CalibrationKind};
        let track: Vec<_> = (0..144_000)
            .map(|i| (i as f32 * 0.047).sin() * if i < 12_000 { 0.001 } else { 0.03 })
            .collect();
        let tracks = [track.as_slice()];
        let joint = JointFacts::prepare(&tracks, None).unwrap();
        let settings = OwnershipSettings {
            enabled: true,
            examples: vec![CalibrationExample {
                kind: CalibrationKind::RoomTone,
                track: 0,
                start: crate::timebase::detector_time(0),
                end: crate::timebase::detector_time(12_000),
            }],
            ..Default::default()
        };
        let at = |regions: Vec<Region>| {
            regions
                .into_iter()
                .find(|r| {
                    r.start <= crate::timebase::detector_time(96_000)
                        && r.end > crate::timebase::detector_time(96_000)
                })
                .unwrap()
                .decision
        };
        assert_eq!(
            at(joint
                .regions(
                    &facts(&tracks),
                    AutomixParameters::default(),
                    &OwnershipSettings::default(),
                    None
                )
                .unwrap()),
            Decision::Uncertain
        );
        assert_eq!(
            at(joint
                .regions(
                    &facts(&tracks),
                    AutomixParameters::default(),
                    &settings,
                    None
                )
                .unwrap()),
            Decision::Owned(vec![0])
        );
    }

    #[test]
    fn cancelled_feature_work_and_derivation_do_not_return_partial_decisions() {
        let track = signal(48_000, 0.0);
        let tracks = [track.as_slice()];
        let cancelled = AtomicBool::new(true);
        assert!(JointFacts::prepare(&tracks, Some(&cancelled)).is_err());
        let joint = JointFacts::prepare(&tracks, None).unwrap();
        assert!(
            joint
                .regions(
                    &facts(&tracks),
                    AutomixParameters::default(),
                    &OwnershipSettings::default(),
                    Some(&cancelled)
                )
                .is_err()
        );
    }

    #[test]
    fn automatic_estimation_cannot_learn_persistent_independent_speech_as_bleed() {
        let direct = signal(144_000, 0.0);
        let mixed: Vec<_> = (0..direct.len())
            .map(|i| {
                0.2 * direct.get(i.wrapping_sub(120)).copied().unwrap_or(0.0)
                    + if i >= 48_000 {
                        0.015 * (i as f32 * 0.047).sin()
                    } else {
                        0.0
                    }
            })
            .collect();
        let tracks = [direct.as_slice(), mixed.as_slice()];
        let joint = JointFacts::prepare(&tracks, None).unwrap();
        let regions = joint
            .regions(
                &facts(&tracks),
                AutomixParameters::default(),
                &OwnershipSettings::default(),
                None,
            )
            .unwrap();
        assert_eq!(
            regions
                .iter()
                .find(|r| r.start <= crate::timebase::detector_time(96_000)
                    && r.end > crate::timebase::detector_time(96_000))
                .unwrap()
                .decision,
            Decision::Owned(vec![0, 1])
        );
    }

    #[test]
    fn quiet_voice_shaped_overlap_survives_gain_polarity_delay_and_room_noise() {
        use crate::legacy::{CalibrationExample, CalibrationKind};
        let direct = signal(240_000, 0.0);
        for (scale, delay, voice_level) in [
            (0.15, 48usize, 0.006),
            (-0.4, 156, 0.006),
            (1.6, 480, 0.006),
            (0.15, 120, 0.12),
        ] {
            let mut seed = 17u32;
            let mixed: Vec<_> = (0..direct.len())
                .map(|i| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let noise = (seed as f64 / u32::MAX as f64 - 0.5) as f32 * 0.000002;
                    let end = if voice_level > 0.1 { 168_000 } else { 120_000 };
                    let voice = if (96_000..end).contains(&i) {
                        let t = i as f32 / 48_000.0;
                        // Harmonics with a pulsing envelope stand in for a quiet laugh/voice.
                        voice_level
                            * (1.0 + 0.1 * (t * 27.0).sin())
                            * ((t * 1297.0).sin() + 0.3 * (t * 2594.0).sin())
                    } else {
                        0.0
                    };
                    scale * direct.get(i.wrapping_sub(delay)).copied().unwrap_or(0.0)
                        + voice
                        + noise
                })
                .collect();
            let tracks = [direct.as_slice(), mixed.as_slice()];
            let mut evidence = facts(&tracks);
            evidence.probabilities[0][..30].fill(0.0);
            evidence.probabilities[1].fill(0.01);
            let settings = OwnershipSettings {
                enabled: true,
                examples: vec![CalibrationExample {
                    kind: CalibrationKind::SoloSpeech,
                    track: 0,
                    start: crate::timebase::detector_time(60_000),
                    end: crate::timebase::detector_time(84_000),
                }],
                ..Default::default()
            };
            let regions = JointFacts::prepare(&tracks, None)
                .unwrap()
                .regions(&evidence, AutomixParameters::default(), &settings, None)
                .unwrap();
            let at = |sample| {
                &regions
                    .iter()
                    .find(|r| {
                        r.start <= crate::timebase::detector_time(sample)
                            && r.end > crate::timebase::detector_time(sample)
                    })
                    .unwrap()
                    .decision
            };
            assert_eq!(
                at(9_600),
                &Decision::NoSpeech,
                "scale={scale} delay={delay}"
            );
            assert_eq!(
                at(if voice_level > 0.1 { 144_000 } else { 108_000 }),
                &Decision::Owned(vec![0, 1]),
                "scale={scale} delay={delay}"
            );
            assert_eq!(
                at(228_000),
                &Decision::Owned(vec![0]),
                "scale={scale} delay={delay}"
            );
        }
    }

    #[test]
    fn solo_example_with_independent_sound_does_not_train_a_copy_model() {
        use crate::legacy::{CalibrationExample, CalibrationKind};
        let direct = signal(144_000, 0.0);
        let independent: Vec<_> = (0..direct.len())
            .map(|i| {
                if i >= 48_000 {
                    0.03 * (i as f32 * 0.047).sin()
                } else {
                    0.0
                }
            })
            .collect();
        let tracks = [direct.as_slice(), independent.as_slice()];
        let settings = OwnershipSettings {
            enabled: true,
            examples: vec![CalibrationExample {
                kind: CalibrationKind::SoloSpeech,
                track: 0,
                start: crate::timebase::detector_time(60_000),
                end: crate::timebase::detector_time(84_000),
            }],
            ..Default::default()
        };
        let result = JointFacts::prepare(&tracks, None).unwrap().regions(
            &facts(&tracks),
            AutomixParameters::default(),
            &settings,
            None,
        );
        assert!(result.unwrap_err().to_string().contains("clearer solo"));
    }

    #[test]
    fn another_microphones_speech_does_not_turn_room_noise_into_an_owner() {
        let direct = signal(192_000, 0.0);
        let noise: Vec<_> = (0..direct.len())
            .map(|i| {
                if i >= 48_000 {
                    0.001 * (i as f32 * 0.037).sin()
                } else {
                    0.0
                }
            })
            .collect();
        let tracks = [direct.as_slice(), noise.as_slice()];
        let mut evidence = facts(&tracks);
        evidence.probabilities[1].fill(0.01);
        let regions = JointFacts::prepare(&tracks, None)
            .unwrap()
            .regions(
                &evidence,
                AutomixParameters::default(),
                &OwnershipSettings::default(),
                None,
            )
            .unwrap();
        assert_eq!(
            regions
                .iter()
                .find(|r| r.start <= crate::timebase::detector_time(144_000)
                    && r.end > crate::timebase::detector_time(144_000))
                .unwrap()
                .decision,
            Decision::Owned(vec![0])
        );
    }

    #[test]
    fn short_independent_interjection_gets_padding_and_recovers_before_onset() {
        use crate::legacy::{CalibrationExample, CalibrationKind};
        let direct = signal(240_000, 0.0);
        for filter_step in [1.0, 0.02] {
            for interjection_samples in [1_536, 3_072] {
                let end = 144_000 + interjection_samples;
                let mut low = 0.0;
                let copy: Vec<_> = (0..direct.len())
                    .map(|i| {
                        low += filter_step
                            * (direct.get(i.wrapping_sub(156)).copied().unwrap_or(0.0) - low);
                        -0.25 * low
                            + if (144_000..end).contains(&i) {
                                0.08 * (i as f32 * 0.047).sin()
                            } else {
                                0.0
                            }
                    })
                    .collect();
                let tracks = [direct.as_slice(), copy.as_slice()];
                let settings = OwnershipSettings {
                    enabled: true,
                    examples: vec![CalibrationExample {
                        kind: CalibrationKind::SoloSpeech,
                        track: 0,
                        start: crate::timebase::detector_time(60_000),
                        end: crate::timebase::detector_time(84_000),
                    }],
                    ..Default::default()
                };
                let regions = JointFacts::prepare(&tracks, None)
                    .unwrap()
                    .regions(
                        &facts(&tracks),
                        AutomixParameters::default(),
                        &settings,
                        None,
                    )
                    .unwrap();
                let envelope = crate::legacy::engine::gain_envelope(
                    1,
                    direct.len(),
                    &regions,
                    &[],
                    10.0_f32.powf(-18.0 / 20.0),
                    50.0 * 48.0,
                    500.0 * 48.0,
                );
                assert!(
                    envelope.gain_at(96_000) < 0.5,
                    "target must be attenuated before interjection"
                );
                assert!(
                    (144_000..end).all(|s| envelope.gain_at(s) > 0.999),
                    "brief wanted onset must recover before the syllable"
                );
                let protected = crate::legacy::engine::gain_envelope(
                    1,
                    direct.len(),
                    &regions,
                    &[crate::Protection {
                        track: Some(1),
                        start: crate::timebase::detector_time(144_000),
                        end: crate::timebase::detector_time(end),
                    }],
                    10.0_f32.powf(-18.0 / 20.0),
                    50.0 * 48.0,
                    500.0 * 48.0,
                );
                assert!((144_000..end).all(|s| protected.gain_at(s) == 1.0));
            }
        }
    }

    #[test]
    fn independent_speech_padding_preserves_short_copied_gaps_in_overlap() {
        use crate::legacy::{CalibrationExample, CalibrationKind};
        let direct = signal(192_000, 0.0);
        let mixed: Vec<_> = (0..direct.len())
            .map(|i| {
                -0.25 * direct.get(i.wrapping_sub(156)).copied().unwrap_or(0.0)
                    + if (84_000..96_000).contains(&i) || (120_000..132_000).contains(&i) {
                        0.08 * (i as f32 * 0.047).sin()
                    } else {
                        0.0
                    }
            })
            .collect();
        let tracks = [direct.as_slice(), mixed.as_slice()];
        let settings = OwnershipSettings {
            enabled: true,
            examples: vec![CalibrationExample {
                kind: CalibrationKind::SoloSpeech,
                track: 0,
                start: crate::timebase::detector_time(48_000),
                end: crate::timebase::detector_time(67_200),
            }],
            ..Default::default()
        };
        let regions = JointFacts::prepare(&tracks, None)
            .unwrap()
            .regions(
                &facts(&tracks),
                AutomixParameters::default(),
                &settings,
                None,
            )
            .unwrap();
        assert_eq!(
            regions
                .iter()
                .find(|r| r.start <= crate::timebase::detector_time(108_000)
                    && r.end > crate::timebase::detector_time(108_000))
                .unwrap()
                .decision,
            Decision::Owned(vec![0, 1])
        );
        assert_eq!(
            regions
                .iter()
                .find(|r| r.start <= crate::timebase::detector_time(168_000)
                    && r.end > crate::timebase::detector_time(168_000))
                .unwrap()
                .decision,
            Decision::Owned(vec![0])
        );
    }

    #[test]
    #[ignore = "read-only reference development diagnostics"]
    fn reference_calibration_diagnostics() {
        use crate::legacy::{CalibrationExample, CalibrationKind};
        let full = std::env::var_os("OWNERSHIP_DIAGNOSTIC_FULL").is_some();
        let prefix = if full {
            "chopshow podcast 155"
        } else {
            "00005603"
        };
        let offset = if full { 8_973_765 } else { 0 };
        let (start, end) = if full {
            (828.0, 831.0)
        } else {
            (288.773, 303.136)
        };
        let paths: Vec<_> = (1..=3)
            .map(|t| {
                std::path::PathBuf::from(format!("C:/Users/User/Downloads/{prefix}_A0{t}.wav"))
            })
            .collect();
        let (stems, _) = crate::legacy::engine::load_and_validate(&paths).unwrap();
        let tracks: Vec<_> = stems.iter().map(|s| s.samples.as_slice()).collect();
        let joint = JointFacts::prepare(&tracks, None).unwrap();
        let examples = [(0, 7.386, 7.770), (2, 5.802, 6.186), (1, 66.099, 66.611)].map(
            |(track, start, end)| CalibrationExample {
                kind: CalibrationKind::SoloSpeech,
                track,
                start: crate::timebase::detector_time(offset + (start * 48000.0) as usize),
                end: crate::timebase::detector_time(offset + (end * 48000.0) as usize),
            },
        );
        println!("floors {:?}", joint.floors);
        for pair in &joint.band.pairs {
            for (source, target) in [(pair.a, pair.b), (pair.b, pair.a)] {
                let example = examples.iter().find(|e| e.track == source).unwrap();
                let model = joint
                    .learn(
                        pair,
                        source,
                        target,
                        crate::timebase::detector_frame(example.start, crate::Rounding::Ceil)
                            .unwrap()
                            .div_ceil(FRAME)
                            ..crate::timebase::detector_frame(example.end, crate::Rounding::Floor)
                                .unwrap()
                                / FRAME,
                    )
                    .unwrap();
                println!("model {source}->{target}: {model:?}");
                let (
                    mut all,
                    mut correlation_pass,
                    mut level_pass,
                    mut residual_pass,
                    mut copied,
                    mut run,
                    mut longest,
                ) = (0, 0, 0, 0, 0, 0, 0);
                let mut differences = Vec::new();
                let mut explained = Vec::new();
                for frame in (start * 48000.0) as usize / FRAME..(end * 48000.0) as usize / FRAME {
                    let difference =
                        joint.band.levels[target][frame] - joint.band.levels[source][frame];
                    let residual = difference + db((1.0 - pair.explained[frame]).max(1e-5));
                    all += 1;
                    differences.push(difference);
                    explained.push(pair.explained[frame]);
                    correlation_pass += usize::from(pair.explained[frame] >= 0.25);
                    level_pass += usize::from(difference <= model.level_db + 3.0);
                    residual_pass += usize::from(residual <= model.residual_db + 3.0);
                    if pair.explained[frame] >= 0.25
                        && difference <= model.level_db + 3.0
                        && residual <= model.residual_db + 3.0
                    {
                        copied += 1;
                        run += 1;
                        longest = longest.max(run);
                    } else {
                        run = 0;
                    }
                }
                println!(
                    "{source}->{target} frames={all} correlation_pass={correlation_pass} level_pass={level_pass} residual_pass={residual_pass} copy_pass={copied} longest_run_frames={longest} median_level_difference={} median_explained={}",
                    quantile(differences, 0.5),
                    quantile(explained, 0.5)
                );
            }
        }
    }

    #[test]
    #[ignore = "bounded synthetic feature timing; run with --ignored --nocapture"]
    fn bounded_joint_feature_benchmark() {
        use std::{hint::black_box, time::Instant};
        let seed = signal(144_000, 0.0);
        let direct: Vec<_> = seed.into_iter().cycle().take(1_440_000).collect();
        let copy: Vec<_> = (0..direct.len())
            .map(|i| -0.2 * direct.get(i.wrapping_sub(120)).copied().unwrap_or(0.0))
            .collect();
        let quiet: Vec<_> = direct
            .iter()
            .enumerate()
            .map(|(i, &x)| {
                if x == 0.0 {
                    0.0
                } else {
                    0.01 * (i as f32 * 0.047).sin()
                }
            })
            .collect();
        let tracks = [direct.as_slice(), copy.as_slice(), quiet.as_slice()];
        let started = Instant::now();
        let joint = JointFacts::prepare(&tracks, None).unwrap();
        let preparation = started.elapsed();
        let facts = facts(&tracks);
        let mut warm = Vec::new();
        for padding in 0..20 {
            let started = Instant::now();
            black_box(
                joint
                    .regions(
                        &facts,
                        AutomixParameters {
                            speech_padding_ms: padding as f32 * 32.0,
                            ..Default::default()
                        },
                        &OwnershipSettings::default(),
                        None,
                    )
                    .unwrap(),
            );
            warm.push(started.elapsed());
        }
        warm.sort();
        println!(
            "synthetic_seconds=30 tracks=3 preparation={preparation:?} feature_payload_bytes={} warm_p95={:?}",
            joint.retained_bytes(),
            warm[18]
        );
        assert!(joint.retained_bytes() < 30_000);
    }
}
