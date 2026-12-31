use crate::{RenderBlocker, parallel::try_map, storage::check_cancelled};
use ort::{environment::Environment, inputs, session::Session, value::TensorRef};
use std::{
    ops::Range,
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
    },
};

pub(crate) const SPEECH_PROBABILITY: f32 = 0.5;
pub(crate) const ENERGY_MARGIN_DB: f32 = 6.0;
pub(crate) const SOURCE_FRAME: usize = 1_536;
pub(crate) const MODEL_FRAME: usize = 512;
const CONTEXT: usize = 64;
/// The encoder reads each frame, its context and a mirrored end through four windows.
const WINDOWS: usize = 4;
const WINDOW_SAMPLES: usize = 256;
const WINDOW_STEP: usize = 128;
/// The encoder computes this many frames in one matrix product; see `scripts/split-silero.py`.
const GROUP: usize = 8;
const HIDDEN: usize = 128;
/// Identity of `assets/silero_vad.onnx`, whose weights the two models below share.
pub(crate) const MODEL_SHA256: &str =
    "1a153a22f4509e292a94e67d6f9b85e8deb25b4988682b7e174c65279d8788e3";
/// Describes each frame by itself, so batches of frames run on every core.
const ENCODER: &[u8] = include_bytes!("../assets/silero_encoder.onnx");
/// Carries the LSTM state from frame to frame, so each track runs in order.
const DECODER: &[u8] = include_bytes!("../assets/silero_decoder.onnx");
/// Frames in one encoder run: 2 s of audio, about 3 ms of work.
const BATCH: usize = 64;
/// Batches of each track encoded together; bounds the features held to about 2 MB per track.
const PASS: usize = 64;

#[derive(Debug)]
pub(crate) struct DetectorFacts {
    /// Temporary 48 kHz envelope-coordinate adapter; evidence itself uses 16 kHz.
    /// This is never the native source frame count.
    pub sample_count: usize,
    pub probabilities: Vec<Vec<f32>>,
    pub energies: Vec<Vec<f32>>,
    pub noise_floors: Vec<f32>,
}

/// Speech probabilities and frame levels of every track.
pub(crate) fn prepare_analysis_tracks(
    tracks: &[crate::PreparedAnalysisAudio],
    sample_count: usize,
    progress: &AtomicU8,
    cancelled: Option<&AtomicBool>,
    feedback: &(dyn Fn(&str) + Sync),
) -> Result<DetectorFacts, RenderBlocker> {
    let probabilities = speech_probabilities(tracks, sample_count, progress, cancelled, feedback)?;
    let energies = try_map(tracks, |source| {
        let mut reader = source.reader()?;
        let available = reader.frame_count();
        (0..sample_count.div_ceil(SOURCE_FRAME))
            .map(|frame| {
                check_cancelled(cancelled)?;
                let start = (frame * MODEL_FRAME).min(available);
                let voiced = reader.read(start..(start + MODEL_FRAME).min(available))?;
                let power = voiced.iter().map(|s| s * s).sum::<f32>() / voiced.len().max(1) as f32;
                Ok(10.0 * power.max(1e-20).log10())
            })
            .collect::<Result<Vec<_>, RenderBlocker>>()
    })?;
    Ok(DetectorFacts {
        sample_count,
        probabilities,
        noise_floors: noise_floors(&energies),
        energies,
    })
}

/// Speech probability of every 32 ms of each track, silent past the end of a shorter one.
pub(crate) fn speech_probabilities(
    tracks: &[crate::PreparedAnalysisAudio],
    sample_count: usize,
    progress: &AtomicU8,
    cancelled: Option<&AtomicBool>,
    feedback: &(dyn Fn(&str) + Sync),
) -> Result<Vec<Vec<f32>>, RenderBlocker> {
    let frame_count = sample_count.div_ceil(SOURCE_FRAME);
    let completed = AtomicUsize::new(0);
    let seconds = |frames: usize| frames * MODEL_FRAME / 16_000;
    Silero::default().probabilities(tracks.len(), frame_count, |track, range, samples| {
        check_cancelled(cancelled)?;
        // The previous frame supplies context and was already counted in its own batch.
        let frames = range.len() / MODEL_FRAME - usize::from(range.start > 0);
        let done = completed.fetch_add(frames, Ordering::Relaxed) + frames;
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
        progress.fetch_max(
            (20 + 50 * done / (tracks.len() * frame_count)) as u8,
            Ordering::Relaxed,
        );
        samples.copy_from_slice(tracks[track].reader()?.read_padded(range)?);
        Ok(())
    })
}

#[cfg(test)]
#[test]
fn no_tracks_or_no_audio_yield_empty_facts() {
    let facts = prepare_analysis_tracks(&[], 0, &AtomicU8::new(0), None, &|_| {}).unwrap();
    assert!(facts.probabilities.is_empty());
    assert!(noise_floors(&[]).is_empty());
    assert_eq!(noise_floors(&[vec![]]), [f32::INFINITY]);
    let silent = Silero::default()
        .probabilities(1, 0, |_, _, _| unreachable!("no frame to read"))
        .unwrap();
    assert_eq!(silent, [Vec::<f32>::new()]);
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

/// The speech detector: stateless encoder runs shared by all tracks, then one decoder per track.
#[derive(Default)]
pub(crate) struct Silero {
    /// Idle encoder sessions; a session runs one batch at a time.
    encoders: Mutex<Vec<Session>>,
    encoder_runs: AtomicUsize,
}

/// One track's decoder with the state it carries between frames.
struct Decoder {
    session: Session,
    state: [f32; 2 * HIDDEN],
    probabilities: Vec<f32>,
}

enum Work<'a> {
    Decode(&'a mut Decoder, Vec<Vec<f32>>),
    Encode(usize, Range<usize>),
}

impl Silero {
    /// Speech probability of each frame of `tracks` recordings. `read` fills a track's 16 kHz
    /// samples of the given range, in any order and from any thread.
    pub(crate) fn probabilities(
        &self,
        tracks: usize,
        frame_count: usize,
        read: impl Fn(usize, Range<usize>, &mut [f32]) -> Result<(), RenderBlocker> + Sync,
    ) -> Result<Vec<Vec<f32>>, RenderBlocker> {
        if frame_count == 0 {
            return Ok(vec![vec![]; tracks]);
        }
        let mut decoders = (0..tracks)
            .map(|_| {
                Ok(Decoder {
                    session: session(DECODER)?,
                    state: [0.0; 2 * HIDDEN],
                    probabilities: Vec::with_capacity(frame_count),
                })
            })
            .collect::<Result<Vec<_>, RenderBlocker>>()?;
        let mut encoded: Vec<Vec<Vec<f32>>> = vec![vec![]; tracks];
        // Every pass decodes what the previous one encoded, so the last pass only decodes.
        for pass in 0..=frame_count.div_ceil(BATCH * PASS) {
            let start = pass * BATCH * PASS;
            let end = (start + BATCH * PASS).min(frame_count);
            let decode = decoders
                .iter_mut()
                .zip(&mut encoded)
                .map(|(decoder, features)| Work::Decode(decoder, std::mem::take(features)));
            let encode = (0..tracks).flat_map(|track| {
                (start..end)
                    .step_by(BATCH)
                    .map(move |first| Work::Encode(track, first..(first + BATCH).min(end)))
            });
            let results = try_map(
                decode.chain(encode).collect::<Vec<_>>(),
                |work| match work {
                    Work::Decode(decoder, features) => {
                        features.iter().try_for_each(|batch| decoder.run(batch))?;
                        Ok(None)
                    }
                    Work::Encode(track, frames) => {
                        let features =
                            self.encode(frames, |range, into| read(track, range, into))?;
                        Ok(Some((track, features)))
                    }
                },
            )?;
            for (track, features) in results.into_iter().flatten() {
                encoded[track].push(features);
            }
        }
        Ok(decoders.into_iter().map(|d| d.probabilities).collect())
    }

    /// The features of consecutive frames. Each frame starts with the end of the one before it.
    fn encode(
        &self,
        frames: Range<usize>,
        read: impl Fn(Range<usize>, &mut [f32]) -> Result<(), RenderBlocker>,
    ) -> Result<Vec<f32>, RenderBlocker> {
        let count = frames.len();
        // One earlier frame supplies the context; silence precedes the recording.
        let mut samples = vec![0.0; (count + 1) * MODEL_FRAME];
        let earlier = usize::from(frames.start > 0);
        read(
            (frames.start - earlier) * MODEL_FRAME..frames.end * MODEL_FRAME,
            &mut samples[(1 - earlier) * MODEL_FRAME..],
        )?;
        let rows = count.next_multiple_of(GROUP) * WINDOWS;
        let mut windows = Vec::with_capacity(rows * WINDOW_SAMPLES);
        for frame in 1..=count {
            let start = frame * MODEL_FRAME;
            let mut padded = [0.0; CONTEXT + MODEL_FRAME + CONTEXT];
            let (frame, mirrored) = padded.split_at_mut(CONTEXT + MODEL_FRAME);
            frame.copy_from_slice(&samples[start - CONTEXT..start + MODEL_FRAME]);
            for (end, sample) in mirrored.iter_mut().zip(frame.iter().rev().skip(1)) {
                *end = *sample;
            }
            for window in 0..WINDOWS {
                windows.extend_from_slice(&padded[window * WINDOW_STEP..][..WINDOW_SAMPLES]);
            }
        }
        windows.resize(rows * WINDOW_SAMPLES, 0.0);
        let idle = || self.encoders.lock().unwrap_or_else(PoisonError::into_inner);
        let ready = idle().pop();
        let mut encoder = match ready {
            Some(encoder) => encoder,
            None => session(ENCODER)?,
        };
        self.encoder_runs.fetch_add(1, Ordering::Relaxed);
        let features = {
            let outputs = encoder
                .run(inputs![
                    "windows" => tensor([rows / WINDOWS, WINDOWS, WINDOW_SAMPLES], &windows)?
                ])
                .map_err(detector_error)?;
            let (_, features) = outputs["features"]
                .try_extract_tensor::<f32>()
                .map_err(detector_error)?;
            features.get(..count * HIDDEN).map(<[f32]>::to_vec)
        };
        idle().push(encoder);
        features.ok_or_else(|| {
            RenderBlocker("Silero detector returned an unexpected feature shape.".into())
        })
    }
}

impl Decoder {
    fn run(&mut self, features: &[f32]) -> Result<(), RenderBlocker> {
        let count = features.len() / HIDDEN;
        let outputs = self
            .session
            .run(inputs![
                "features" => tensor([count, 1, HIDDEN], features)?,
                "state" => tensor([2, 1, HIDDEN], &self.state)?
            ])
            .map_err(detector_error)?;
        let (_, probabilities) = outputs["output"]
            .try_extract_tensor::<f32>()
            .map_err(detector_error)?;
        let (_, state) = outputs["stateN"]
            .try_extract_tensor::<f32>()
            .map_err(detector_error)?;
        if probabilities.len() != count {
            return Err(RenderBlocker(
                "Silero detector returned an unexpected probability shape.".into(),
            ));
        }
        if probabilities.iter().any(|p| !p.is_finite()) || state.len() != self.state.len() {
            return Err(RenderBlocker(
                "Silero detector returned invalid speech evidence.".into(),
            ));
        }
        self.probabilities.extend_from_slice(probabilities);
        self.state.copy_from_slice(state);
        Ok(())
    }
}

fn tensor<const N: usize>(
    shape: [usize; N],
    values: &[f32],
) -> Result<TensorRef<'_, f32>, RenderBlocker> {
    TensorRef::from_array_view((shape, values)).map_err(detector_error)
}

/// Callers fan out over sessions, so one run stays on its thread.
fn session(model: &[u8]) -> Result<Session, RenderBlocker> {
    Session::builder(environment()?)
        .map_err(start_error)?
        .with_intra_threads(1)
        .map_err(start_error)?
        .commit_from_memory(model)
        .map_err(start_error)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The published model, run one frame at a time as its authors do.
    fn published(samples: &[f32], frame_count: usize) -> Vec<f32> {
        const INPUT: usize = CONTEXT + MODEL_FRAME;
        let mut session = session(include_bytes!("../assets/silero_vad.onnx")).unwrap();
        let rate = ort::value::Tensor::from_array((
            Vec::<usize>::new(),
            vec![16_000_i64].into_boxed_slice(),
        ))
        .unwrap();
        let mut state = [0.0_f32; 2 * HIDDEN];
        let mut audio = [0.0_f32; INPUT];
        (0..frame_count)
            .map(|frame| {
                audio.copy_within(MODEL_FRAME.., 0);
                for (index, sample) in audio[CONTEXT..].iter_mut().enumerate() {
                    *sample = samples.get(frame * MODEL_FRAME + index).map_or(0.0, |s| *s);
                }
                let outputs = session
                    .run(inputs![
                        "input" => tensor([1, INPUT], &audio).unwrap(),
                        "state" => tensor([2, 1, HIDDEN], &state).unwrap(),
                        "sr" => &rate
                    ])
                    .unwrap();
                let (_, next) = outputs["stateN"].try_extract_tensor::<f32>().unwrap();
                state.copy_from_slice(next);
                outputs["output"].try_extract_tensor::<f32>().unwrap().1[0]
            })
            .collect()
    }

    #[test]
    fn batched_speech_probabilities_match_the_published_model() {
        let model = include_bytes!("../assets/silero_vad.onnx");
        assert_eq!(crate::storage::sha256_hex(model), MODEL_SHA256);
        // Voiced bursts, noise and silence across several windows; the last frame is partial.
        let frame_count = BATCH * PASS + 3 * BATCH + 5;
        let tracks: Vec<Vec<f32>> = [110.0_f32, 190.0]
            .iter()
            .enumerate()
            .map(|(track, pitch)| {
                let mut noise = 1_u32 + track as u32;
                (0..frame_count * MODEL_FRAME - 100)
                    .map(|i| {
                        noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let time = i as f32 / 16_000.0;
                        let speaking = (time * 0.7 + track as f32).sin().max(0.0);
                        // Harmonics shaped by the formants of an open vowel.
                        let voice: f32 = (1..30)
                            .map(|h| pitch * h as f32)
                            .map(|hz| {
                                let gain: f32 = [700.0, 1_200.0, 2_600.0]
                                    .iter()
                                    .map(|formant| 1.0 / (1.0 + ((hz - formant) / 90.0).powi(2)))
                                    .sum();
                                gain * (std::f32::consts::TAU * hz * time).sin()
                            })
                            .sum();
                        speaking * voice * 0.1 + (noise >> 16) as f32 / 65_536.0 * 0.004
                    })
                    .collect()
            })
            .collect();
        let silero = Silero::default();
        let split = silero
            .probabilities(tracks.len(), frame_count, |track, range, into| {
                for (sample, index) in into.iter_mut().zip(range) {
                    *sample = tracks[track].get(index).copied().unwrap_or(0.0);
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(split.len(), tracks.len());
        for (track, (samples, split)) in tracks.iter().zip(&split).enumerate() {
            let published = published(samples, frame_count);
            let highest = published.iter().copied().fold(0.0, f32::max);
            assert!(highest > 0.2, "the state must move: highest {highest}");
            assert!(published.iter().any(|p| *p < 0.1));
            assert_eq!(split.len(), published.len());
            for (frame, (&actual, expected)) in split.iter().zip(published).enumerate() {
                // Apple Silicon rounds the batched matrix products differently.
                let matches = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                    (actual - expected).abs() <= 1e-6
                        && (actual >= SPEECH_PROBABILITY) == (expected >= SPEECH_PROBABILITY)
                } else {
                    actual.to_bits() == expected.to_bits()
                };
                assert!(
                    matches,
                    "track {track}, frame {frame}: {actual} vs {expected}"
                );
            }
        }
        // One run per frame is what made speech detection the longest wait of an import.
        assert_eq!(
            silero.encoder_runs.load(Ordering::Relaxed),
            tracks.len() * frame_count.div_ceil(64)
        );
    }
}
