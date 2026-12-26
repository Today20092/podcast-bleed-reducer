//! What each speaker's and room tone's examples still need. No widgets.
use crate::{Project, ReferenceReadiness, SpeakerId, TICKS_PER_SECOND};

#[derive(Debug, PartialEq)]
pub(crate) enum ExampleState {
    /// No solo example, or no room tone, yet.
    Needed,
    /// Saved, but not checked against the audio yet.
    Saved(u64),
    Usable(u64),
    Failed {
        id: u64,
        reason: String,
    },
}

pub(crate) struct ExampleStatus {
    /// Solo examples of a speaker, or room-tone examples.
    pub count: usize,
    pub seconds: f64,
    pub state: ExampleState,
}

/// Why the check rejected an example. `reference_readiness` pushes issues and IDs in pairs.
pub(crate) fn reason(report: &ReferenceReadiness, id: u64) -> Option<String> {
    report
        .failed_labels
        .iter()
        .zip(&report.issues)
        .find(|(failed, _)| **failed == id)
        .map(|(_, issue)| issue.clone())
}

/// The status of `speaker`, or of room tone for `None`.
pub(crate) fn example_status(
    project: &Project,
    speaker: Option<SpeakerId>,
    report: Option<&ReferenceReadiness>,
) -> ExampleStatus {
    let (mut count, mut ticks, mut first, mut usable, mut failed) = (0, 0, None, None, None);
    for label in project.reference_labels() {
        let involved = match speaker {
            Some(speaker) => label.active_speakers.contains(&speaker),
            None => label.active_speakers.is_empty(),
        };
        if !involved {
            continue;
        }
        if !project.reference_label_is_current(label) {
            failed.get_or_insert((
                label.id,
                "Made before the source files changed. Delete it and mark that range again."
                    .to_owned(),
            ));
            continue;
        }
        // An overlap can fail on another speaker's track only.
        if let Some(report) = report
            && let Some(speaker) = speaker
        {
            let own = format!("The Speaker {} example", speaker.0);
            if let Some((_, issue)) = report
                .failed_labels
                .iter()
                .zip(&report.issues)
                .find(|(id, issue)| **id == label.id && issue.starts_with(&own))
            {
                failed.get_or_insert((label.id, issue.clone()));
            }
        }
        if label.active_speakers.len() <= 1 {
            count += 1;
            ticks += label.range.end - label.range.start;
            first.get_or_insert(label.id);
            if report.is_some_and(|report| report.usable_labels.contains(&label.id)) {
                usable.get_or_insert(label.id);
            }
        }
    }
    let state = match (failed, usable, first) {
        (Some((id, reason)), ..) => ExampleState::Failed { id, reason },
        (None, Some(id), _) => ExampleState::Usable(id),
        (None, None, Some(id)) => ExampleState::Saved(id),
        (None, None, None) => ExampleState::Needed,
    };
    ExampleStatus {
        count,
        seconds: ticks as f64 / TICKS_PER_SECOND as f64,
        state,
    }
}

/// What is marked so far, and what analysis still waits for. `None` once every speaker
/// and room tone have an example. `missing` lists the speakers without a solo example.
pub(crate) fn progress(
    speakers: usize,
    missing: &[SpeakerId],
    room_tone: bool,
    automatic: bool,
) -> Option<String> {
    if missing.is_empty() && room_tone {
        return None;
    }
    // One track has nobody to tell apart, so it gets no count and no speaker number.
    let single = speakers == 1;
    let mut marked = match (single, missing.is_empty()) {
        (true, true) => "Speech".to_owned(),
        (true, false) => String::new(),
        (false, _) => format!(
            "{} of {speakers} speakers",
            speakers.saturating_sub(missing.len())
        ),
    };
    if room_tone {
        marked.push_str(if marked.is_empty() {
            "Room tone"
        } else {
            " + room tone"
        });
    }
    if marked.is_empty() {
        marked.push_str("Nothing");
    }
    let names: Vec<_> = missing
        .iter()
        .map(|speaker| format!("Speaker {}", speaker.0))
        .collect();
    let mut waiting = match names.as_slice() {
        [] => vec![],
        [_] if single => vec!["speech has 1 example".to_owned()],
        [one] => vec![format!("{one} has 1 example")],
        [first @ .., last] => vec![format!(
            "{} and {last} have 1 example each",
            first.join(", ")
        )],
    };
    if !room_tone {
        waiting.push("room tone is marked".to_owned());
    }
    Some(format!(
        "{marked} marked — {} once {}",
        if automatic {
            "analysis will start automatically"
        } else {
            "Analyze is ready"
        },
        waiting.join(" and ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TimeRange;

    mod fixture {
        use crate as rust_app;
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/common/supervised_fixture.rs"
        ));
    }

    #[test]
    fn states_follow_saved_and_checked_examples() {
        let (root, mut project, audio) = fixture::session();
        let speakers = [project.sources[0].speaker_id, project.sources[1].speaker_id];
        let check = |project: &Project| crate::reference_readiness(project, &audio, None).unwrap();
        let state = |project: &Project, speaker, report: Option<&ReferenceReadiness>| {
            example_status(project, speaker, report).state
        };
        let report = check(&project);
        for speaker in [Some(speakers[0]), Some(speakers[1]), None] {
            assert!(matches!(
                state(&project, speaker, None),
                ExampleState::Saved(_)
            ));
            assert!(matches!(
                state(&project, speaker, Some(&report)),
                ExampleState::Usable(_)
            ));
        }

        // Only speaker 0 is silent here, so an overlap example fails for speaker 0 alone.
        let overlap = project
            .add_reference_label(
                TimeRange::new(TICKS_PER_SECOND / 4, TICKS_PER_SECOND / 2).unwrap(),
                speakers.to_vec(),
                &[],
            )
            .unwrap();
        let report = check(&project);
        let failed: Vec<_> = speakers
            .iter()
            .filter(|speaker| {
                matches!(
                    state(&project, Some(**speaker), Some(&report)),
                    ExampleState::Failed { id, .. } if id == overlap
                )
            })
            .collect();
        assert!(failed.contains(&&speakers[0]), "{:?}", report.issues);
        assert!(reason(&report, overlap).is_some());

        for id in project
            .reference_labels()
            .iter()
            .map(|label| label.id)
            .collect::<Vec<_>>()
        {
            project.remove_reference_label(id).unwrap();
        }
        assert_eq!(state(&project, None, Some(&report)), ExampleState::Needed);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn progress_names_what_analysis_still_waits_for() {
        let speakers = [SpeakerId(1), SpeakerId(2), SpeakerId(3)];
        assert_eq!(progress(3, &[], true, true), None);
        assert_eq!(
            progress(3, &speakers[1..], true, true).unwrap(),
            "1 of 3 speakers + room tone marked — analysis will start automatically once Speaker 2 and Speaker 3 have 1 example each"
        );
        assert_eq!(
            progress(3, &speakers, false, true).unwrap(),
            "0 of 3 speakers marked — analysis will start automatically once Speaker 1, Speaker 2 and Speaker 3 have 1 example each and room tone is marked"
        );
        // Deleting the last example of one speaker names that single item.
        assert_eq!(
            progress(3, &speakers[2..], true, true).unwrap(),
            "2 of 3 speakers + room tone marked — analysis will start automatically once Speaker 3 has 1 example"
        );
        assert_eq!(
            progress(3, &[], false, false).unwrap(),
            "3 of 3 speakers marked — Analyze is ready once room tone is marked"
        );

        // One track: no count and no speaker number.
        assert_eq!(progress(1, &[], true, true), None);
        assert_eq!(
            progress(1, &speakers[..1], false, true).unwrap(),
            "Nothing marked — analysis will start automatically once speech has 1 example and room tone is marked"
        );
        assert_eq!(
            progress(1, &speakers[..1], true, true).unwrap(),
            "Room tone marked — analysis will start automatically once speech has 1 example"
        );
        assert_eq!(
            progress(1, &[], false, true).unwrap(),
            "Speech marked — analysis will start automatically once room tone is marked"
        );
    }
}
