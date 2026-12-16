use crate::{RenderBlocker, parallel::try_map, storage::check_cancelled};
use ort::{
    environment::Environment,
    inputs,
    session::Session,
    value::{Tensor, TensorRef},
};
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
};

pub(crate) const SPEECH_PROBABILITY: f32 = 0.5;
pub(crate) const ENERGY_MARGIN_DB: f32 = 6.0;
pub(crate) const SOURCE_FRAME: usize = 1_536;
pub(crate) const MODEL_FRAME: usize = 512;
const CONTEXT: usize = 64;
const MODEL: &[u8] = include_bytes!("../assets/silero_vad.onnx");

#[derive(Debug)]
pub(crate) struct DetectorFacts {
    /// Temporary 48 kHz envelope-coordinate adapter; evidence itself uses 16 kHz.
    /// This is never the native source frame count.
    pub sample_count: usize,
    pub probabilities: Vec<Vec<f32>>,
    pub energies: Vec<Vec<f32>>,
    pub noise_floors: Vec<f32>,
}

pub(crate) fn prepare_analysis_tracks(
    tracks: &[crate::PreparedAnalysisAudio],
    sample_count: usize,
    progress: &AtomicU8,
    cancelled: Option<&AtomicBool>,
    feedback: &(dyn Fn(&str) + Sync),
) -> Result<DetectorFacts, RenderBlocker> {
    let frame_count = sample_count.div_ceil(SOURCE_FRAME);
    let completed = AtomicUsize::new(0);
    let seconds = |frames: usize| frames * MODEL_FRAME / 16_000;
    let facts = try_map(tracks, |source| {
        let mut reader = source.reader()?;
        let available = reader.frame_count();
        let mut energies = Vec::with_capacity(frame_count);
        let probabilities = silero_frames(frame_count, |frame, samples| {
            check_cancelled(cancelled)?;
            let done = completed.fetch_add(1, Ordering::Relaxed);
            if done.is_multiple_of(32) {
                // Tracks advance together; their average is the position in the recording.
                let (position, total) = (seconds(done / tracks.len()), seconds(frame_count));
                feedback(&format!(
                    "Detecting speech · {} tracks · {:02}:{:02} / {:02}:{:02}",
                    tracks.len(),
                    position / 60,
                    position % 60,
                    total / 60,
                    total % 60,
                ));
            }
            progress.fetch_max(
                (20 + 50 * done / (tracks.len() * frame_count)) as u8,
                Ordering::Relaxed,
            );
            let start = (frame * MODEL_FRAME).min(available);
            let count = (available - start).min(MODEL_FRAME);
            let voiced = reader.read(start..start + count)?;
            samples[..count].copy_from_slice(voiced);
            samples[count..].fill(0.0);
            let power = voiced.iter().map(|s| s * s).sum::<f32>() / count.max(1) as f32;
            energies.push(10.0 * power.max(1e-20).log10());
            Ok(())
        })?;
        Ok((probabilities, energies))
    })?;
    let (probabilities, energies): (Vec<_>, Vec<_>) = facts.into_iter().unzip();
    Ok(DetectorFacts {
        sample_count,
        probabilities,
        noise_floors: noise_floors(&energies),
        energies,
    })
}

#[cfg(test)]
#[test]
fn no_tracks_or_no_audio_yield_empty_facts() {
    let facts = prepare_analysis_tracks(&[], 0, &AtomicU8::new(0), None, &|_| {}).unwrap();
    assert!(facts.probabilities.is_empty());
    assert!(noise_floors(&[]).is_empty());
    assert_eq!(noise_floors(&[vec![]]), [f32::INFINITY]);
    let silent = silero_frames(0, |_, _| unreachable!("no frame to read")).unwrap();
    assert!(silent.is_empty());
}

/// The energy a fifth of each track stays below; an empty track has no floor to exceed.
pub(crate) fn noise_floors(energies: &[Vec<f32>]) -> Vec<f32> {
    energies
        .iter()
        .map(|track| {
            let mut sorted = track.clone();
            sorted.sort_by(f32::total_cmp);
            sorted
                .get(sorted.len() / 5)
                .copied()
                .unwrap_or(f32::INFINITY)
        })
        .collect()
}

/// Runs the detector over frames that `frame_samples` writes into its 512-sample buffer.
pub(crate) fn silero_frames(
    frame_count: usize,
    mut frame_samples: impl FnMut(usize, &mut [f32]) -> Result<(), RenderBlocker>,
) -> Result<Vec<f32>, RenderBlocker> {
    // Callers run one session per track; a frame is too small to split across more threads.
    let mut session = Session::builder(environment()?)
        .map_err(start_error)?
        .with_intra_threads(1)
        .map_err(start_error)?
        .commit_from_memory(MODEL)
        .map_err(start_error)?;
    let rate = Tensor::from_array((Vec::<usize>::new(), vec![16_000_i64].into_boxed_slice()))
        .map_err(detector_error)?;
    let mut state = [0.0_f32; 256];
    let mut audio = [0.0_f32; CONTEXT + MODEL_FRAME];
    let mut probabilities = Vec::with_capacity(frame_count);
    for frame in 0..frame_count {
        audio.copy_within(MODEL_FRAME.., 0);
        frame_samples(frame, &mut audio[CONTEXT..])?;
        let outputs = session
            .run(inputs![
                "input" => TensorRef::from_array_view(([1_usize, CONTEXT + MODEL_FRAME], &audio[..])).map_err(detector_error)?,
                "state" => TensorRef::from_array_view(([2_usize, 1, 128], &state[..])).map_err(detector_error)?,
                "sr" => &rate
            ])
            .map_err(detector_error)?;
        let (_, probability) = outputs["output"]
            .try_extract_tensor::<f32>()
            .map_err(detector_error)?;
        let (_, next_state) = outputs["stateN"]
            .try_extract_tensor::<f32>()
            .map_err(detector_error)?;
        let &[probability] = probability else {
            return Err(RenderBlocker(
                "Silero detector returned an unexpected probability shape.".into(),
            ));
        };
        if !probability.is_finite() || next_state.len() != state.len() {
            return Err(RenderBlocker(
                "Silero detector returned invalid speech evidence.".into(),
            ));
        }
        probabilities.push(probability);
        state.copy_from_slice(next_state);
    }
    Ok(probabilities)
}

/// The process's ONNX Runtime environment; ort allows only one per process, ever.
fn environment() -> Result<&'static Environment, RenderBlocker> {
    static ENVIRONMENT: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENVIRONMENT
        .get_or_init(|| ort::init().build().map_err(|error| error.to_string()))
        .as_ref()
        .map_err(start_error)
}

fn start_error(error: impl std::fmt::Display) -> RenderBlocker {
    RenderBlocker(format!("Silero detector could not start: {error}"))
}

fn detector_error(error: ort::Error) -> RenderBlocker {
    RenderBlocker(format!("Silero detector failed: {error}"))
}
