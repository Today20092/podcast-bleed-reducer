//! Reference labels, their conflicts, and whether prepared audio supports them.
//! Readiness runs on Analyze workers, never audio or UI callbacks.
use super::{Project, SourceBinding, SpeakerId, TrackId, all_current, invalid};
use crate::{
    PreparedAnalysisAudio, RenderBlocker, Rounding, SourceTimebase, TICKS_PER_SECOND, TimeRange,
    example_suggestions::DraftExample,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    io,
    sync::atomic::AtomicBool,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceLabel {
    pub id: u64,
    pub range: TimeRange,
    pub active_speakers: Vec<SpeakerId>,
    pub sources: Vec<SourceBinding>,
    // Retained detector room-floor adapter. New room labels apply to all tracks.
    #[serde(default)]
    pub reference_track: Option<TrackId>,
}

impl Project {
    pub fn reference_labels(&self) -> &[ReferenceLabel] {
        &self.references
    }

    pub fn reference_label_is_current(&self, label: &ReferenceLabel) -> bool {
        label.sources.len() == self.sources.len()
            && all_current(&self.current_tracks(), &label.sources)
    }

    /// A copy for training only, with automatic examples among the owner's. It is never saved,
    /// and decisions come from the original, so an automatic example cannot force its range.
    pub(crate) fn with_draft_examples(&self, drafts: &[DraftExample]) -> io::Result<Self> {
        let mut copy = self.clone();
        let last = self.references.iter().map(|label| label.id).max();
        for (id, draft) in (last.unwrap_or(0) + 1..).zip(drafts) {
            copy.references.push(ReferenceLabel {
                id,
                range: draft.range,
                active_speakers: draft.speaker.into_iter().collect(),
                sources: self.bindings(),
                reference_track: None,
            });
        }
        copy.validate_references()?;
        Ok(copy)
    }

    /// Saves automatic examples as the owner's, in one undo step.
    pub(crate) fn confirm_draft_examples(&mut self, drafts: &[DraftExample]) -> io::Result<()> {
        let labels = self.with_draft_examples(drafts)?.references;
        self.replace_reference_labels(labels)
    }

    pub fn replace_reference_labels(&mut self, labels: Vec<ReferenceLabel>) -> io::Result<()> {
        let current = self.current_tracks();
        if labels.iter().any(|l| !all_current(&current, &l.sources)) {
            return Err(invalid(
                "Sources changed; new labels require current source bindings after relink and review.",
            ));
        }
        self.transaction(|next| {
            if next.references == labels {
                return Ok(());
            }
            next.reference_history.record(next.references.clone());
            next.next_reference_id = next.next_reference_id.max(
                labels
                    .iter()
                    .map(|label| label.id)
                    .max()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or_else(|| invalid("Reference ID overflow."))?,
            );
            next.references = labels;
            next.invalidate("Reference labels changed; Analyze is required.");
            Ok(())
        })
    }

    pub fn add_reference_label(
        &mut self,
        range: TimeRange,
        mut active_speakers: Vec<SpeakerId>,
        replacing: &[u64],
    ) -> io::Result<u64> {
        if replacing.iter().collect::<HashSet<_>>().len() != replacing.len()
            || replacing
                .iter()
                .any(|id| !self.references.iter().any(|label| label.id == *id))
        {
            return Err(invalid(
                "Reference replacement must name existing unique label IDs.",
            ));
        }
        active_speakers.sort_unstable();
        let id = self.next_reference_id.max(
            self.references
                .iter()
                .map(|label| label.id)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or_else(|| invalid("Reference ID overflow."))?,
        );
        let mut labels: Vec<_> = self
            .references
            .iter()
            .filter(|label| !replacing.contains(&label.id))
            .cloned()
            .collect();
        labels.push(ReferenceLabel {
            id,
            range,
            active_speakers,
            sources: self.bindings(),
            reference_track: None,
        });
        self.replace_reference_labels(labels)?;
        Ok(id)
    }

    pub fn remove_reference_label(&mut self, id: u64) -> io::Result<()> {
        if !self.references.iter().any(|label| label.id == id) {
            return Err(invalid("Unknown reference label."));
        }
        self.replace_reference_labels(
            self.references
                .iter()
                .filter(|label| label.id != id)
                .cloned()
                .collect(),
        )
    }

    pub fn can_undo_reference_labels(&self) -> bool {
        self.reference_history.next(false).is_some()
    }

    pub fn undo_reference_labels(&mut self) -> io::Result<bool> {
        self.restore_reference_history(false)
    }

    pub fn redo_reference_labels(&mut self) -> io::Result<bool> {
        self.restore_reference_history(true)
    }

    fn restore_reference_history(&mut self, redo: bool) -> io::Result<bool> {
        let Some(labels) = self.reference_history.next(redo).cloned() else {
            return Ok(false);
        };
        let current = self.current_tracks();
        if labels.iter().any(|l| !all_current(&current, &l.sources)) {
            return Err(invalid(
                "Source recordings changed; review before undoing bound labels.",
            ));
        }
        self.transaction(|next| {
            next.reference_history.step(redo, next.references.clone());
            next.references = labels;
            next.invalidate("Reference labels changed; Analyze is required.");
            Ok(())
        })?;
        Ok(true)
    }

    pub(super) fn validate_references(&self) -> io::Result<()> {
        let mut labels = HashSet::new();
        for label in &self.references {
            if label.id == 0 || !labels.insert(label.id) {
                return Err(invalid("Reference IDs must be nonzero and unique."));
            }
            self.validate_bindings(&label.sources, label.range)?;
            if label.range.end - label.range.start < TICKS_PER_SECOND / 4 {
                return Err(invalid("References require at least 0.25 seconds."));
            }
            if label
                .active_speakers
                .iter()
                .any(|id| !self.sources.iter().any(|source| source.speaker_id == *id))
                || label.active_speakers.iter().collect::<HashSet<_>>().len()
                    != label.active_speakers.len()
            {
                return Err(invalid("Invalid active speaker set."));
            }
            if label
                .reference_track
                .is_some_and(|id| self.source(id).is_err())
            {
                return Err(invalid("Invalid reference track."));
            }
            if label.active_speakers.iter().any(|id| {
                !self.sources.iter().any(|source| {
                    source.speaker_id == *id
                        && label
                            .sources
                            .iter()
                            .any(|binding| binding.track == source.track_id)
                })
            }) {
                return Err(invalid(
                    "Active speakers must be bound to their dedicated source tracks.",
                ));
            }
        }
        for (index, label) in self.references.iter().enumerate() {
            for other in &self.references[index + 1..] {
                if label.range.start < other.range.end && other.range.start < label.range.end {
                    let mut left = label.active_speakers.clone();
                    left.sort_unstable();
                    let mut right = other.active_speakers.clone();
                    right.sort_unstable();
                    if left != right {
                        return Err(invalid(
                            "Contradictory overlapping references require explicit replacement.",
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityReview {
    pub speaker: Option<SpeakerId>,
    pub label: Option<u64>,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeakerMapping {
    pub channels: BTreeMap<SpeakerId, Option<usize>>,
    pub issues: Vec<IdentityReview>,
    pub readiness: ReferenceReadiness,
    pub cache_key: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReferenceReadiness {
    pub missing_speakers: Vec<SpeakerId>,
    pub room_tone: bool,
    pub usable_labels: Vec<u64>,
    pub issues: Vec<String>,
    /// Examples the editor should mark for correction.
    #[serde(default)]
    pub failed_labels: Vec<u64>,
}
impl ReferenceReadiness {
    pub fn ready(&self) -> bool {
        self.missing_speakers.is_empty() && self.room_tone && self.issues.is_empty()
    }
}

pub fn reference_readiness(
    project: &Project,
    audio: &[PreparedAnalysisAudio],
    cancelled: Option<&AtomicBool>,
) -> Result<ReferenceReadiness, RenderBlocker> {
    if audio.len() != project.sources.len()
        || audio.iter().zip(&project.sources).any(|(audio, source)| {
            audio.identity.sample_rate != 16_000
                || audio.identity.source_fingerprint != source.fingerprint
                || audio.identity.source != source.metadata
        })
    {
        return Err(RenderBlocker("Reference audio differs from the current source bindings; prepare current analysis copies.".into()));
    }
    let mut result = ReferenceReadiness {
        missing_speakers: project
            .sources
            .iter()
            .map(|source| source.speaker_id)
            .collect(),
        room_tone: false,
        usable_labels: vec![],
        issues: vec![],
        failed_labels: vec![],
    };
    let mut floors: Vec<Option<f64>> = vec![None; audio.len()];
    for label in project
        .reference_labels()
        .iter()
        .filter(|label| label.active_speakers.is_empty())
    {
        crate::storage::check_cancelled(cancelled)?;
        if !project.reference_label_is_current(label) {
            result.issues.push(format!(
                "The example at {} was made before the source files changed. Delete it and mark that range again.",
                clock(label.range.start)
            ));
            result.failed_labels.push(label.id);
            continue;
        }
        for (track, source) in project.sources.iter().enumerate() {
            if label.reference_track.is_none_or(|id| id == source.track_id) {
                let rms = reference_rms(&audio[track], label, cancelled)?;
                floors[track] = Some(floors[track].map_or(rms, |old| old.max(rms)));
            }
        }
        result.usable_labels.push(label.id);
    }
    result.room_tone = !floors.is_empty() && floors.iter().all(Option::is_some);
    for label in project
        .reference_labels()
        .iter()
        .filter(|label| !label.active_speakers.is_empty())
    {
        crate::storage::check_cancelled(cancelled)?;
        if !project.reference_label_is_current(label) {
            result.issues.push(format!(
                "The example at {} was made before the source files changed. Delete it and mark that range again.",
                clock(label.range.start)
            ));
            result.failed_labels.push(label.id);
            continue;
        }
        let mut usable = true;
        for speaker in &label.active_speakers {
            let track = project
                .sources
                .iter()
                .position(|source| source.speaker_id == *speaker)
                .ok_or_else(|| RenderBlocker("Unknown reference speaker.".into()))?;
            let rms = reference_rms(&audio[track], label, cancelled)?;
            if rms < 1e-7 || floors[track].is_some_and(|floor| rms <= floor.max(1e-8) * 2.0) {
                result.issues.push(format!(
                    "The Speaker {0} example at {1}–{2} is too quiet on Speaker {0}'s track: it is not clearly louder than your room-tone examples. Move it to a spot where Speaker {0} is talking clearly, or untick Speaker {0} if they are silent there.",
                    speaker.0,
                    clock(label.range.start),
                    clock(label.range.end)
                ));
                result.failed_labels.push(label.id);
                usable = false;
            }
        }
        if usable {
            result.usable_labels.push(label.id);
            if label.active_speakers.len() == 1 {
                result
                    .missing_speakers
                    .retain(|speaker| *speaker != label.active_speakers[0]);
            }
        }
    }
    Ok(result)
}

/// `m:ss` for user-facing messages.
fn clock(time: crate::TimePosition) -> String {
    let seconds = time / TICKS_PER_SECOND;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn reference_rms(
    audio: &PreparedAnalysisAudio,
    label: &ReferenceLabel,
    cancelled: Option<&AtomicBool>,
) -> Result<f64, RenderBlocker> {
    let grid = SourceTimebase::new(audio.identity.sample_rate, audio.identity.frame_count)?;
    let mut start = grid.frame_at_time(label.range.start, Rounding::Ceil)? as usize;
    let end = grid.frame_at_time(label.range.end, Rounding::Floor)? as usize;
    let mut count = 0_u64;
    let mut mean = 0.0;
    let mut square = 0.0;
    let mut reader = audio.reader()?;
    while start < end {
        crate::storage::check_cancelled(cancelled)?;
        let next = start.saturating_add(4096).min(end);
        for &sample in reader.read(start..next)? {
            count += 1;
            let delta = f64::from(sample) - mean;
            mean += delta / count as f64;
            square += delta * (f64::from(sample) - mean);
        }
        start = next;
    }
    if count == 0 {
        return Err(RenderBlocker(
            "Reference contains no complete analysis samples.".into(),
        ));
    }
    Ok((square / count as f64).max(0.0).sqrt())
}
