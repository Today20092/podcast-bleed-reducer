use crate::{RenderBlocker, storage::check_cancelled};
use ort::{inputs, session::Session, value::Tensor};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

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
    feedback: &dyn Fn(&str),
) -> Result<DetectorFacts, RenderBlocker> {
    use std::io::Read;
    let frame_count = sample_count.div_ceil(SOURCE_FRAME);
    let mut probabilities = Vec::with_capacity(tracks.len());
    let mut energies = Vec::with_capacity(tracks.len());
    for (track, source) in tracks.iter().enumerate() {
        let file = std::fs::File::open(source.path()).map_err(|e| RenderBlocker(e.to_string()))?;
        let mut reader = std::io::BufReader::new(file);
        let mut remaining = source.identity.frame_count as usize;
        let mut energy = Vec::with_capacity(frame_count);
        probabilities.push(silero_frames(frame_count, |frame| {
            check_cancelled(cancelled)?;
            if frame % 32 == 0 {
                let seconds = frame as u64 * MODEL_FRAME as u64 / 16_000;
                let total = source.identity.frame_count / 16_000;
                feedback(&format!(
                    "Detecting speech · track {} of {} · {:02}:{:02} / {:02}:{:02}",
                    track + 1,
                    tracks.len(),
                    seconds / 60,
                    seconds % 60,
                    total / 60,
                    total % 60,
                ));
            }
            progress.store(
                (20 + 50 * (track * frame_count + frame) / (tracks.len() * frame_count)) as u8,
                Ordering::Relaxed,
            );
            let count = remaining.min(MODEL_FRAME);
            let mut bytes = [0_u8; MODEL_FRAME * 4];
            reader
                .read_exact(&mut bytes[..count * 4])
                .map_err(|e| RenderBlocker(e.to_string()))?;
            remaining -= count;
            let samples: Vec<f32> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            let power = samples[..count].iter().map(|s| s * s).sum::<f32>() / count.max(1) as f32;
            energy.push(10.0 * power.max(1e-20).log10());
            Ok(samples)
        })?);
        energies.push(energy);
    }
    let noise_floors = energies
        .iter()
        .map(|track| {
            let mut sorted = track.clone();
            sorted.sort_by(f32::total_cmp);
            sorted[sorted.len() / 5]
        })
        .collect();
    Ok(DetectorFacts {
        sample_count,
        probabilities,
        energies,
        noise_floors,
    })
}

pub(crate) fn silero_frames(
    frame_count: usize,
    mut frame_samples: impl FnMut(usize) -> Result<Vec<f32>, RenderBlocker>,
) -> Result<Vec<f32>, RenderBlocker> {
    let mut session = Session::builder()
        .and_then(|builder| builder.commit_from_memory(MODEL))
        .map_err(|error| RenderBlocker(format!("Silero detector could not start: {error}")))?;
    let mut state = vec![0.0_f32; 256];
    let mut context = vec![0.0_f32; CONTEXT];
    let mut probabilities = Vec::with_capacity(frame_count);
    for frame in 0..frame_count {
        let mut audio = context.clone();
        audio.extend(frame_samples(frame)?);
        context.copy_from_slice(&audio[MODEL_FRAME..]);
        let outputs = session
            .run(inputs![
                "input" => Tensor::from_array((vec![1_usize, MODEL_FRAME + CONTEXT], audio.into_boxed_slice())).map_err(detector_error)?,
                "state" => Tensor::from_array((vec![2_usize, 1, 128], state.into_boxed_slice())).map_err(detector_error)?,
                "sr" => Tensor::from_array((Vec::<usize>::new(), vec![16_000_i64].into_boxed_slice())).map_err(detector_error)?
            ])
            .map_err(detector_error)?;
        let (_, probability) = outputs["output"]
            .try_extract_tensor::<f32>()
            .map_err(detector_error)?;
        let (_, next_state) = outputs["stateN"]
            .try_extract_tensor::<f32>()
            .map_err(detector_error)?;
        probabilities.push(probability[0]);
        state = next_state.to_vec();
    }
    Ok(probabilities)
}

fn detector_error(error: ort::Error) -> RenderBlocker {
    RenderBlocker(format!("Silero detector failed: {error}"))
}
