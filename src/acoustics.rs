//! Reference-derived acoustic evidence; never an audio subtractor or ownership decision.
use crate::{
    PreparedAnalysisAudio, Project, RenderBlocker, TICKS_PER_SECOND, TimePosition, TrackId,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, atomic::AtomicBool},
};

pub(crate) mod speech_band;
#[cfg(test)]
pub(crate) use speech_band::PairFacts;
pub(crate) use speech_band::SpeechBandFacts;

pub const ACOUSTIC_RECIPE: &str = "speechband32ms-trusted-scalar-or-heldout-ridge2tap-lag12ms-v2";
const STEP: u64 = TICKS_PER_SECOND * 32 / 1000;
#[derive(Clone, Copy, Debug, Default)]
pub struct AcousticCacheStats {
    pub fixed_preparations: u64,
    pub reference_fits: u64,
}
#[derive(Clone, Debug, serde::Serialize)]
pub enum TransferStatus {
    Reliable,
    BelowRoomFloor,
    Unreliable,
}
#[derive(Clone, Debug, serde::Serialize)]
pub struct AcousticTransfer {
    pub estimator: String,
    pub source: TrackId,
    pub target: TrackId,
    /// Median target-minus-source speech-band power in dB from trusted solos.
    pub level_db: Option<f32>,
    /// Scalar residual power in dB relative to source; FIR excess uses its own held-out baseline.
    pub residual_db: Option<f32>,
    /// Development fit qualification, not a calibrated ownership probability.
    pub reliability: f32,
    pub status: TransferStatus,
    pub reason: Option<String>,
}
#[derive(Debug)]
pub(crate) struct FixedAcoustics {
    key: String,
    band: SpeechBandFacts,
    tracks: Vec<TrackId>,
    duration: TimePosition,
}
#[derive(Clone, Debug)]
pub struct SessionAcoustics {
    pub cache_key: String,
    pub recipe: String,
    pub development_comparisons: Vec<crate::AcousticEstimatorComparison>,
    /// Excess residuals for each direction with a selected two-tap transfer, as in `transfers`.
    fir_features: Vec<Option<Vec<f32>>>,
    fixed: Arc<FixedAcoustics>,
    floors: Vec<f32>,
    /// Ordered by source track, then target track; see `direction`.
    transfers: Vec<AcousticTransfer>,
}
#[derive(Clone, Copy, Debug)]
pub struct BleedFeatures {
    pub source: TrackId,
    pub explanation: f32,
    pub expected_level_db: Option<f32>,
    pub excess_residual_db: Option<f32>,
    pub reliability: f32,
}
#[derive(Clone, Debug)]
pub struct TrackAcousticFeatures {
    pub track: TrackId,
    pub local_noise_relative_db: f32,
    pub relative_dominance_db: f32,
    pub bleed: Vec<BleedFeatures>,
}
impl TrackAcousticFeatures {
    pub fn normalized_values(&self) -> Vec<f32> {
        normalized_levels(self.local_noise_relative_db, self.relative_dominance_db)
            .into_iter()
            .chain(self.bleed.iter().flat_map(BleedFeatures::normalized))
            .collect()
    }
}
fn normalized_levels(local_noise_relative_db: f32, relative_dominance_db: f32) -> [f32; 2] {
    [local_noise_relative_db, relative_dominance_db].map(|db| (db / 60.0).clamp(-2.0, 2.0))
}
impl BleedFeatures {
    fn normalized(&self) -> [f32; 5] {
        [
            self.explanation,
            self.expected_level_db.unwrap_or(0.0) / 60.0,
            self.excess_residual_db.unwrap_or(0.0) / 60.0,
            self.reliability,
            f32::from(self.expected_level_db.is_some()),
        ]
    }
}
impl SessionAcoustics {
    pub fn transfer(&self, source: TrackId, target: TrackId) -> Option<&AcousticTransfer> {
        self.transfers
            .iter()
            .find(|fit| fit.source == source && fit.target == target)
    }
    /// The evidence frame covering `time`.
    pub(crate) fn frame_at(&self, time: TimePosition) -> Result<usize, RenderBlocker> {
        if time >= self.fixed.duration {
            return Err(RenderBlocker(
                "Acoustic feature position is outside the recording.".into(),
            ));
        }
        let frame = (time / STEP) as usize;
        if self.fixed.band.levels(0).get(frame).is_none() {
            return Err(RenderBlocker("No complete acoustic frame covers the terminal analysis roundoff; preserve this source tail.".into()));
        }
        Ok(frame)
    }
    pub fn features_at(
        &self,
        time: TimePosition,
    ) -> Result<Vec<TrackAcousticFeatures>, RenderBlocker> {
        let frame = self.frame_at(time)?;
        Ok(self
            .fixed
            .tracks
            .iter()
            .enumerate()
            .map(|(target, &track)| {
                let (local_noise_relative_db, relative_dominance_db) =
                    self.relative_levels(target, frame);
                TrackAcousticFeatures {
                    track,
                    local_noise_relative_db,
                    relative_dominance_db,
                    bleed: self.bleed(target, frame).collect(),
                }
            })
            .collect())
    }
    /// The values of `TrackAcousticFeatures::normalized_values`, without allocating.
    pub(crate) fn normalized_features(
        &self,
        target: usize,
        frame: usize,
    ) -> impl Iterator<Item = f32> {
        let (noise, dominance) = self.relative_levels(target, frame);
        normalized_levels(noise, dominance).into_iter().chain(
            self.bleed(target, frame)
                .flat_map(|bleed| bleed.normalized()),
        )
    }
    /// Level above the room floor and above the loudest other track.
    fn relative_levels(&self, target: usize, frame: usize) -> (f32, f32) {
        let level = self.fixed.band.levels(target)[frame];
        let competing = (0..self.fixed.tracks.len())
            .filter(|other| *other != target)
            .map(|other| self.fixed.band.levels(other)[frame])
            .fold(-120.0_f32, f32::max);
        (
            (level - self.floors[target]).clamp(-120.0, 120.0),
            (level - competing).clamp(-120.0, 120.0),
        )
    }
    fn bleed(&self, target: usize, frame: usize) -> impl Iterator<Item = BleedFeatures> {
        let band = &self.fixed.band;
        let sources = self.fixed.tracks.iter().enumerate();
        sources
            .filter(move |(source, _)| *source != target)
            .map(move |(source, &id)| {
                let explained = band.explained_correlation(source, target)[frame].clamp(0.0, 1.0);
                let direction = direction(source, target, self.fixed.tracks.len());
                let fit = &self.transfers[direction];
                let residual =
                    band.levels(target)[frame] - band.levels(source)[frame] + db(1.0 - explained);
                BleedFeatures {
                    source: id,
                    explanation: explained,
                    expected_level_db: fit.level_db,
                    excess_residual_db: self.fir_features[direction]
                        .as_ref()
                        .map(|frames| frames[frame])
                        .or_else(|| {
                            fit.residual_db
                                .map(|baseline| (residual - baseline).clamp(-120.0, 120.0))
                        }),
                    reliability: fit.reliability,
                }
            })
    }
}
/// Position of a directed pair when every source lists all other tracks in order.
fn direction(source: usize, target: usize, tracks: usize) -> usize {
    source * (tracks - 1) + target - usize::from(target > source)
}
/// Confirms that each analysis copy still holds the bytes its preparation verified.
pub(crate) fn verify_payloads(
    audio: &[PreparedAnalysisAudio],
    cancelled: Option<&AtomicBool>,
) -> Result<(), RenderBlocker> {
    crate::parallel::try_map(audio, |copy| {
        if crate::storage::fingerprint_cancellable(copy.path(), cancelled)? == copy.audio_sha256() {
            Ok(())
        } else {
            Err(RenderBlocker(
                "Analysis payload changed; regenerate current analysis copies.".into(),
            ))
        }
    })?;
    Ok(())
}
#[derive(Default)]
pub struct AcousticEvidenceCache {
    fixed: Option<Arc<FixedAcoustics>>,
    derived: Option<Arc<SessionAcoustics>>,
    stats: AcousticCacheStats,
}
impl AcousticEvidenceCache {
    pub fn stats(&self) -> AcousticCacheStats {
        self.stats
    }
    /// Reuses immutable completed evidence after revalidating the current sources and labels.
    pub fn analyze(
        &mut self,
        project: &Project,
        audio: &[PreparedAnalysisAudio],
        cancelled: Option<&AtomicBool>,
    ) -> Result<Arc<SessionAcoustics>, RenderBlocker> {
        crate::storage::check_cancelled(cancelled)?;
        verify_payloads(audio, cancelled)?;
        let (result, installed) = self.derive(project, audio, cancelled)?;
        if installed && let Err(error) = verify_payloads(audio, cancelled) {
            self.discard();
            return Err(error);
        }
        Ok(result)
    }
    /// Label-independent facts, reused when complete for these sources, else read from `audio`.
    /// Nothing is installed: the caller verifies the payloads after the read first.
    pub(crate) fn fixed_evidence(
        &self,
        project: &Project,
        audio: &[PreparedAnalysisAudio],
        cancelled: Option<&AtomicBool>,
    ) -> Result<Arc<FixedAcoustics>, RenderBlocker> {
        let key = crate::storage::json_sha256(
            &serde_json::json!({"recipe":ACOUSTIC_RECIPE,"sources":audio.iter().map(|copy|(&copy.identity,copy.audio_sha256())).collect::<Vec<_>>(),"tracks":project.sources.iter().map(|source|source.track_id).collect::<Vec<_>>() }),
        );
        if let Some(fixed) = &self.fixed
            && fixed.key == key
        {
            return Ok(fixed.clone());
        }
        Ok(Arc::new(FixedAcoustics {
            key,
            band: SpeechBandFacts::prepare_analysis_tracks(audio, cancelled)?,
            tracks: project
                .sources
                .iter()
                .map(|source| source.track_id)
                .collect(),
            duration: project
                .sources
                .iter()
                .map(|source| source.metadata.grid.duration())
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .min()
                .unwrap_or(0),
        }))
    }
    /// The installed label-independent facts and the length of the shortest source.
    pub(crate) fn fixed_band(&self) -> Option<(&SpeechBandFacts, u64)> {
        let fixed = self.fixed.as_ref()?;
        Some((&fixed.band, fixed.duration))
    }
    pub(crate) fn install_fixed(&mut self, fixed: Arc<FixedAcoustics>) {
        if self.fixed.as_ref().is_none_or(|old| old.key != fixed.key) {
            self.stats.fixed_preparations += 1;
        }
        self.fixed = Some(fixed);
    }
    /// Drops evidence that was read from audio which later failed verification.
    pub(crate) fn discard(&mut self) {
        self.fixed = None;
        self.derived = None;
    }
    /// Returns the evidence and whether this call derived it. The caller owns payload
    /// verification before the call and after its last read, so one check covers several stages.
    pub(crate) fn derive(
        &mut self,
        project: &Project,
        audio: &[PreparedAnalysisAudio],
        cancelled: Option<&AtomicBool>,
    ) -> Result<(Arc<SessionAcoustics>, bool), RenderBlocker> {
        project.require_alignment()?;
        let readiness = crate::reference_readiness(project, audio, cancelled)?;
        if !readiness.ready() {
            return Err(RenderBlocker(format!(
                "Usable solo references for every speaker and room tone are required: {} missing speakers; {}",
                readiness.missing_speakers.len(),
                readiness.issues.join("; ")
            )));
        }
        let fixed = self.fixed_evidence(project, audio, cancelled)?;
        let derived_key = crate::storage::json_sha256(
            &serde_json::json!({"fixed":fixed.key,"labels":project.reference_labels(),"speakers":project.sources.iter().map(|source|(source.track_id,source.speaker_id)).collect::<Vec<_>>() }),
        );
        if let Some(derived) = &self.derived
            && derived.cache_key == derived_key
        {
            return Ok((derived.clone(), false));
        }
        let mut rooms = vec![vec![]; audio.len()];
        let mut solos = BTreeMap::<TrackId, Vec<usize>>::new();
        let frame_count = fixed.band.levels.first().map_or(0, Vec::len);
        for label in project.reference_labels() {
            let frames = label.range.start.div_ceil(STEP) as usize
                ..((label.range.end / STEP) as usize).min(frame_count);
            if label.active_speakers.is_empty() {
                for (track, source) in project.sources.iter().enumerate() {
                    if label.reference_track.is_none_or(|id| id == source.track_id) {
                        rooms[track]
                            .extend(frames.clone().map(|frame| fixed.band.levels(track)[frame]));
                    }
                }
            } else if let [speaker] = label.active_speakers[..]
                && let Some(source) = project
                    .sources
                    .iter()
                    .find(|source| source.speaker_id == speaker)
            {
                solos.entry(source.track_id).or_default().extend(frames);
            }
        }
        let floors: Vec<_> = rooms
            .into_iter()
            .map(|values| median(values).unwrap_or(-120.0).max(-120.0))
            .collect();
        // Each directed pair reads its own slices, so the fits are independent.
        let directions: Vec<_> = (0..audio.len())
            .flat_map(|source| (0..audio.len()).map(move |target| (source, target)))
            .filter(|(source, target)| source != target)
            .collect();
        let mut qualified = crate::parallel::try_map(directions, |(source, target)| {
            crate::acoustic_transfer::qualify(project, audio, source, target, cancelled)
        })?
        .into_iter();
        let mut transfers = vec![];
        let mut candidates = vec![];
        let mut comparisons = vec![];
        for (source, &id) in fixed.tracks.iter().enumerate() {
            crate::storage::check_cancelled(cancelled)?;
            let mut selected = solos.get(&id).cloned().unwrap_or_default();
            selected.sort_unstable();
            selected.dedup();
            for (target, &other) in fixed
                .tracks
                .iter()
                .enumerate()
                .filter(|(target, _)| *target != source)
            {
                let selected: Vec<_> = selected
                    .iter()
                    .copied()
                    .filter(|&frame| fixed.band.levels(source)[frame] > floors[source] + 6.0)
                    .collect();
                let mut fit = AcousticTransfer {
                    estimator: "unavailable".into(),
                    source: id,
                    target: other,
                    level_db: None,
                    residual_db: None,
                    reliability: 0.0,
                    status: TransferStatus::Unreliable,
                    reason: Some("Insufficient reliable solo acoustic evidence.".into()),
                };
                let explanation = fixed.band.explained_correlation(source, target);
                let levels: Vec<_> = selected
                    .iter()
                    .map(|&frame| {
                        fixed.band.levels(target)[frame] - fixed.band.levels(source)[frame]
                    })
                    .collect();
                if selected.len() >= 3
                    && let Some(level) = median(levels.clone())
                    && let Some(explained) =
                        median(selected.iter().map(|&frame| explanation[frame]).collect())
                {
                    let spread = levels
                        .iter()
                        .map(|value| (value - level).abs())
                        .fold(0.0_f32, f32::max);
                    if selected
                        .iter()
                        .all(|&frame| fixed.band.levels(target)[frame] <= floors[target] + 3.0)
                    {
                        fit.status = TransferStatus::BelowRoomFloor;
                        fit.reliability = 1.0;
                        fit.reason=Some("Leakage is below the measured room floor; a coefficient is not identified.".into());
                    } else if explained >= 0.75
                        && spread <= 6.0
                        && explained * (1.0 - spread / 12.0) >= 0.7
                    {
                        fit.level_db = Some(level.clamp(-120.0, 120.0));
                        fit.residual_db = median(
                            selected
                                .iter()
                                .map(|&frame| {
                                    fixed.band.levels(target)[frame]
                                        - fixed.band.levels(source)[frame]
                                        + db(1.0 - explanation[frame])
                                })
                                .collect(),
                        )
                        .map(|value| value.clamp(-120.0, 120.0));
                        fit.reliability = (explained * (1.0 - spread / 12.0)).clamp(0.0, 1.0);
                        fit.status = TransferStatus::Reliable;
                        fit.estimator = "scalar-with-delayed-pair-evidence".into();
                        fit.reason = None;
                    }
                }
                if let Some(mut candidate) = qualified.next().flatten() {
                    if selected.len() < 3 || matches!(fit.status, TransferStatus::BelowRoomFloor) {
                        candidate.comparison.fir_selected = false;
                    }
                    if candidate.comparison.fir_selected {
                        fit.estimator = "regularized-two-tap-transfer".into();
                        fit.status = TransferStatus::Reliable;
                        fit.reason = None;
                        fit.reliability = candidate.comparison.worst_reference_explained;
                        if fit.level_db.is_none() {
                            fit.level_db = median(levels).map(|value| value.clamp(-120.0, 120.0));
                        }
                        comparisons.push(candidate.comparison.clone());
                        candidates.push((source, target, candidate));
                    } else {
                        comparisons.push(candidate.comparison);
                    }
                }
                transfers.push(fit);
            }
        }
        crate::storage::check_cancelled(cancelled)?;
        if project
            .reference_labels()
            .iter()
            .any(|label| !project.reference_label_is_current(label))
        {
            return Err(RenderBlocker(
                "Source changed during acoustic fitting; relink and review references.".into(),
            ));
        }
        let residuals = crate::acoustic_transfer::residual_frames(audio, &candidates, cancelled)?;
        let mut fir_features = vec![None; transfers.len()];
        for ((source, target, _), frames) in candidates.iter().zip(residuals) {
            fir_features[direction(*source, *target, fixed.tracks.len())] = Some(frames);
        }
        let result = Arc::new(SessionAcoustics {
            development_comparisons: comparisons,
            fir_features,
            cache_key: derived_key,
            recipe: ACOUSTIC_RECIPE.into(),
            fixed: fixed.clone(),
            floors,
            transfers,
        });
        self.install_fixed(fixed);
        self.stats.reference_fits += 1;
        self.derived = Some(result.clone());
        Ok((result, true))
    }
}
fn median(mut values: Vec<f32>) -> Option<f32> {
    if values.is_empty() {
        None
    } else {
        values.sort_by(f32::total_cmp);
        Some(values[values.len() / 2])
    }
}
fn db(power: f32) -> f32 {
    10.0 * power.max(1e-12).log10()
}
