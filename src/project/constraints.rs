//! Manual gain edits and protections, and the drafts that change them.
use super::{
    Project, RenderState, SourceBinding, SourceIdentity, TrackId, all_current, invalid, io_error,
};
use crate::{RenderBlocker, TimePosition, TimeRange};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, io};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Protection {
    pub track: Option<usize>,
    pub start: crate::TimePosition,
    pub end: crate::TimePosition,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnvelopePoint {
    pub time: TimePosition,
    pub gain: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ManualGainEdit {
    pub id: u64,
    pub source: SourceBinding,
    pub points: Vec<EnvelopePoint>,
    #[serde(default)]
    pub interpolation: ManualInterpolation,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ManualInterpolation {
    #[default]
    Linear,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GainConstraints {
    pub manual_edits: Vec<ManualGainEdit>,
    pub protections: Vec<BoundProtection>,
}

#[derive(Clone, Debug)]
pub struct GainEditDraft {
    pub constraints: GainConstraints,
    base: GainConstraints,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GainRegionAction {
    Preserve,
    Attenuate(f32),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundProtection {
    pub track: Option<TrackId>,
    pub range: TimeRange,
    pub sources: Vec<SourceBinding>,
}

#[derive(Clone, Debug)]
pub struct GainPointDrag {
    draft: GainEditDraft,
    edit: usize,
    point: usize,
    duration: u64,
}

impl GainPointDrag {
    pub fn begin(
        project: &Project,
        track: TrackId,
        id: u64,
        point: usize,
    ) -> Result<Self, RenderBlocker> {
        let draft = project.begin_gain_edit();
        let edit = draft
            .constraints
            .manual_edits
            .iter()
            .position(|edit| edit.id == id && edit.source.track == track)
            .ok_or_else(|| RenderBlocker("Choose a manual envelope point.".into()))?;
        if point >= draft.constraints.manual_edits[edit].points.len() {
            return Err(RenderBlocker("Manual point is unavailable.".into()));
        }
        project
            .validate_gain_edit(&draft)
            .map_err(|e| RenderBlocker(e.to_string()))?;
        let duration = project
            .sources
            .iter()
            .find(|s| s.track_id == track)
            .ok_or_else(|| RenderBlocker("Track is unavailable.".into()))?
            .metadata
            .grid
            .duration()?;
        Ok(Self {
            draft,
            edit,
            point,
            duration,
        })
    }
    pub fn move_to(&mut self, time: u64, gain: f32) -> Result<(), RenderBlocker> {
        if !gain.is_finite() || !(0.0..=1.0).contains(&gain) {
            return Err(RenderBlocker("Gain must be finite attenuation.".into()));
        }
        let points = &mut self.draft.constraints.manual_edits[self.edit].points;
        let lower = if self.point == 0 {
            0
        } else {
            points[self.point - 1].time.saturating_add(1)
        };
        let upper = if self.point + 1 == points.len() {
            self.duration
        } else {
            points[self.point + 1].time.saturating_sub(1)
        };
        if lower > upper {
            return Err(RenderBlocker(
                "There is no room between the neighboring points.".into(),
            ));
        }
        points[self.point] = EnvelopePoint {
            time: time.clamp(lower, upper),
            gain,
        };
        Ok(())
    }
    pub fn draft(&self) -> &GainEditDraft {
        &self.draft
    }
    pub(crate) fn track(&self) -> TrackId {
        self.draft.constraints.manual_edits[self.edit].source.track
    }
    pub fn finish(self) -> GainEditDraft {
        self.draft
    }
}

impl Project {
    pub fn protections(&self) -> &[Protection] {
        if self.sources.iter().all(SourceIdentity::stamp_is_current) {
            &self.protections
        } else {
            &[]
        }
    }

    pub fn manual_gain_edits(&self) -> &[ManualGainEdit] {
        &self.manual_edits
    }

    pub fn recorded_protections(&self) -> &[BoundProtection] {
        &self.bound_protections
    }

    pub fn replace_manual_gain_edits(&mut self, edits: Vec<ManualGainEdit>) -> io::Result<()> {
        self.replace_gain_constraints(GainConstraints {
            manual_edits: edits,
            protections: self.bound_protections.clone(),
        })
    }

    pub fn gain_constraints(&self) -> GainConstraints {
        GainConstraints {
            manual_edits: self.manual_edits.clone(),
            protections: self.bound_protections.clone(),
        }
    }

    pub fn begin_gain_edit(&self) -> GainEditDraft {
        let base = self.gain_constraints();
        GainEditDraft {
            constraints: base.clone(),
            base,
        }
    }

    /// A region action is a draft so conflicting records can be explicitly replaced before one commit.
    pub fn region_gain_edit(
        &self,
        track: TrackId,
        range: TimeRange,
        action: GainRegionAction,
    ) -> io::Result<GainEditDraft> {
        let source = self.source(track)?;
        let binding = SourceBinding {
            track,
            fingerprint: source.fingerprint.clone(),
        };
        let mut draft = self.begin_gain_edit();
        match action {
            GainRegionAction::Preserve => draft.constraints.protections.push(BoundProtection {
                track: Some(track),
                range,
                sources: vec![binding],
            }),
            GainRegionAction::Attenuate(gain) => {
                if !gain.is_finite() || !(0.0..=1.0).contains(&gain) {
                    return Err(invalid("Region gain must be finite attenuation."));
                }
                let id = draft
                    .constraints
                    .manual_edits
                    .iter()
                    .map(|edit| edit.id)
                    .max()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or_else(|| invalid("Manual gain edit IDs exhausted."))?;
                draft.constraints.manual_edits.push(ManualGainEdit {
                    id,
                    source: binding,
                    points: vec![
                        EnvelopePoint {
                            time: range.start,
                            gain,
                        },
                        EnvelopePoint {
                            time: range.end,
                            gain,
                        },
                    ],
                    interpolation: ManualInterpolation::Linear,
                });
            }
        }
        Ok(draft)
    }

    pub fn validate_gain_edit(&self, draft: &GainEditDraft) -> io::Result<()> {
        if draft.base != self.gain_constraints() {
            return Err(invalid(
                "Gain constraints changed during this edit; start a new drag.",
            ));
        }
        self.validate_gain_constraints(&draft.constraints)
    }

    pub fn validate_gain_constraints(&self, constraints: &GainConstraints) -> io::Result<()> {
        let current = self.current_tracks();
        if constraints
            .manual_edits
            .iter()
            .any(|e| !all_current(&current, std::slice::from_ref(&e.source)))
            || constraints
                .protections
                .iter()
                .any(|p| !all_current(&current, &p.sources))
        {
            return Err(invalid(
                "Gain constraints require current, reviewed source bindings.",
            ));
        }
        self.validate_constraints(&constraints.manual_edits, &constraints.protections)
    }

    pub fn commit_gain_edit(&mut self, draft: GainEditDraft) -> io::Result<()> {
        self.validate_gain_edit(&draft)?;
        self.replace_gain_constraints(draft.constraints)
    }

    pub fn replace_gain_constraints(&mut self, constraints: GainConstraints) -> io::Result<()> {
        self.validate_gain_constraints(&constraints)?;
        if self.gain_constraints() == constraints {
            return Ok(());
        }
        self.transaction(|next| {
            next.gain_history.record(next.gain_constraints());
            next.manual_edits = constraints.manual_edits;
            next.bound_protections = constraints.protections;
            next.render = RenderState::Stale;
            Ok(())
        })
    }

    pub fn undo_gain_edit(&mut self) -> io::Result<bool> {
        self.restore_gain_history(false)
    }

    pub fn redo_gain_edit(&mut self) -> io::Result<bool> {
        self.restore_gain_history(true)
    }

    fn restore_gain_history(&mut self, redo: bool) -> io::Result<bool> {
        let Some(constraints) = self.gain_history.next(redo).cloned() else {
            return Ok(false);
        };
        self.validate_gain_constraints(&constraints)?;
        self.transaction(|next| {
            next.gain_history.step(redo, next.gain_constraints());
            next.manual_edits = constraints.manual_edits;
            next.bound_protections = constraints.protections;
            next.render = RenderState::Stale;
            Ok(())
        })?;
        Ok(true)
    }

    pub fn replace_protections(&mut self, protections: Vec<Protection>) -> io::Result<()> {
        let mut bound = vec![];
        for protection in protections {
            let track = protection
                .track
                .map(|index| {
                    self.sources
                        .get(index)
                        .map(|s| s.track_id)
                        .ok_or_else(|| invalid("Unknown protection track."))
                })
                .transpose()?;
            let bindings: Vec<_> = self
                .bindings()
                .into_iter()
                .filter(|b| track.is_none_or(|id| b.track == id))
                .collect();
            if bindings.iter().any(|b| !self.binding_current(b)) {
                return Err(invalid("New protections require current source bindings."));
            }
            let end = if protection.end == u64::MAX {
                bindings
                    .iter()
                    .map(|b| {
                        self.source(b.track)?
                            .metadata
                            .grid
                            .duration()
                            .map_err(io_error)
                    })
                    .collect::<io::Result<Vec<_>>>()?
                    .into_iter()
                    .min()
                    .unwrap_or(0)
            } else {
                protection.end
            };
            bound.push(BoundProtection {
                track,
                range: TimeRange::new(protection.start, end).map_err(io_error)?,
                sources: bindings,
            });
        }
        self.replace_gain_constraints(GainConstraints {
            manual_edits: self.manual_edits.clone(),
            protections: bound,
        })
    }

    fn add_protections(&mut self, added: Vec<Protection>) -> io::Result<()> {
        if self.bound_protections.len() != self.protections.len() {
            return Err(invalid(
                "Review dormant protections before replacing manual constraints.",
            ));
        }
        let mut all = self.protections.clone();
        all.extend(added);
        self.replace_protections(all)
    }

    pub fn protect_track(&mut self, track: usize) -> io::Result<()> {
        self.add_protections(vec![Protection {
            track: Some(track),
            start: 0,
            end: u64::MAX,
        }])
    }

    pub fn protect_range(&mut self, start: TimePosition, end: TimePosition) -> io::Result<()> {
        self.add_protections(vec![Protection {
            track: None,
            start,
            end,
        }])
    }

    pub fn protect_region(
        &mut self,
        tracks: &[usize],
        start: TimePosition,
        end: TimePosition,
    ) -> io::Result<()> {
        self.add_protections(
            tracks
                .iter()
                .map(|&track| Protection {
                    track: Some(track),
                    start,
                    end,
                })
                .collect(),
        )
    }

    /// Check a draft that is still being dragged. `GainPointDrag::begin` checked its sources and
    /// base, and the commit checks them again.
    pub(crate) fn validate_dragged_gain(&self, draft: &GainEditDraft) -> io::Result<()> {
        self.validate_constraints(
            &draft.constraints.manual_edits,
            &draft.constraints.protections,
        )
    }

    pub(super) fn validate_constraints(
        &self,
        manual_edits: &[ManualGainEdit],
        protections: &[BoundProtection],
    ) -> io::Result<()> {
        for protection in protections {
            self.validate_bindings(&protection.sources, protection.range)?;
            if protection
                .track
                .is_some_and(|id| !protection.sources.iter().any(|b| b.track == id))
            {
                return Err(invalid("Protection binding does not include its track."));
            }
        }
        let mut edits = HashSet::new();
        let mut ranges: Vec<(TrackId, TimeRange)> = vec![];
        for edit in manual_edits {
            let [first, .., last] = edit.points.as_slice() else {
                return Err(invalid("Manual edit IDs/points are invalid."));
            };
            if edit.id == 0 || !edits.insert(edit.id) {
                return Err(invalid("Manual edit IDs/points are invalid."));
            }
            let range = TimeRange::new(first.time, last.time).map_err(io_error)?;
            self.validate_bindings(std::slice::from_ref(&edit.source), range)?;
            if edit
                .points
                .iter()
                .any(|p| !p.gain.is_finite() || !(0.0..=1.0).contains(&p.gain))
                || edit.points.windows(2).any(|p| p[0].time >= p[1].time)
            {
                return Err(invalid(
                    "Manual envelope points must be ordered, finite and attenuation-only.",
                ));
            }
            for protection in protections {
                if protection.track.is_none_or(|t| t == edit.source.track)
                    && protection
                        .sources
                        .iter()
                        .any(|binding| binding.track == edit.source.track)
                    && protection.range.start < range.end
                    && range.start < protection.range.end
                {
                    return Err(invalid(
                        "Conflicting manual edit and protection require explicit replacement.",
                    ));
                }
            }
            ranges.push((edit.source.track, range));
        }
        ranges.sort_unstable_by_key(|(track, range)| (*track, range.start));
        if ranges
            .windows(2)
            .any(|pair| pair[0].0 == pair[1].0 && pair[1].1.start < pair[0].1.end)
        {
            return Err(invalid(
                "Overlapping manual edits require explicit replacement.",
            ));
        }
        Ok(())
    }
}
