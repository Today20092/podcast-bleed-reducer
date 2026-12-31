#[cfg(test)]
use crate::storage::source_stamps;
use crate::{
    GainCursor, GainEnvelope, RenderBlocker,
    analysis_audio::AnalysisReader,
    storage::SourceStamp,
    timebase::{Rounding, SourceTimebase, TimePosition, TimeRange},
};
use crossbeam_queue::ArrayQueue;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::Duration,
};

const CONTROL_BLOCK: usize = 256;
/// Blocks of 4096 frames that exist per stream, waiting, playing or being refilled.
const PLAYBACK_BLOCKS: usize = 6;
/// No frame, for an atomic frame index.
const NONE: usize = usize::MAX;

#[cfg(test)]
thread_local! {
    static PLAYBACK_WORK: std::cell::Cell<[usize; 3]> = const { std::cell::Cell::new([0; 3]) };
}
#[cfg(test)]
fn count_playback_work(index: usize) {
    PLAYBACK_WORK.with(|counts| {
        let mut value = counts.get();
        value[index] += 1;
        counts.set(value);
    });
}

#[derive(Clone)]
pub struct PreparedAudio {
    stamps: Vec<SourceStamp>,
    sample_rate: u32,
    stems: Arc<Vec<crate::PreparedAnalysisAudio>>,
    sources: Vec<crate::AudioSource>,
}

impl PreparedAudio {
    pub fn transport(
        &self,
        envelopes: impl Into<Arc<[GainEnvelope]>>,
        mode: AuditionMode,
        monitor: f32,
        range: TimeRange,
    ) -> Result<AuditionPlayback, RenderBlocker> {
        let mut playback = self.playback(envelopes, mode, monitor, range.start, range.end)?;
        playback.source.persistent = true;
        Ok(playback)
    }
    pub fn duration(&self) -> TimePosition {
        SourceTimebase::new(self.sample_rate, self.frame_count() as u64)
            .expect("validated preparation grid")
            .duration()
            .expect("validated duration")
    }
    pub fn playback(
        &self,
        envelopes: impl Into<Arc<[GainEnvelope]>>,
        mode: AuditionMode,
        monitor: f32,
        start: TimePosition,
        end: TimePosition,
    ) -> Result<AuditionPlayback, RenderBlocker> {
        let grid = SourceTimebase::new(self.sample_rate, self.frame_count() as u64)?;
        if start > end || end > grid.duration()? {
            return Err(RenderBlocker("invalid audition range".into()));
        }
        let start = grid.frame_at_time(start, Rounding::Floor)? as usize;
        let end = grid.frame_at_time(end, Rounding::Ceil)? as usize;
        AuditionSource::prepare_stream(
            self.clone(),
            Arc::new(Controls::new(mode, monitor, start, envelopes)?),
            end,
        )
    }
    pub fn prepare_for_rate(
        paths: &[PathBuf],
        rate: u32,
        cancelled: &AtomicBool,
    ) -> Result<Self, RenderBlocker> {
        Self::prepare_at_rate(paths, None, rate, cancelled)
    }
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    pub fn frame_count(&self) -> usize {
        self.stems
            .iter()
            .map(|audio| audio.identity.frame_count as usize)
            .max()
            .unwrap_or_default()
    }
    pub fn read_frames(
        &self,
        range: std::ops::Range<usize>,
    ) -> Result<Vec<Vec<f32>>, RenderBlocker> {
        if range.start > range.end || range.len() > 65_536 || range.end > self.frame_count() {
            return Err(RenderBlocker(
                "playback read must be bounded and inside the prepared grid".into(),
            ));
        }
        self.stems
            .iter()
            .map(|audio| {
                let end = (audio.identity.frame_count as usize).min(range.end);
                let start = range.start.min(end);
                let mut samples = audio.read_frames(start..end)?;
                // Only the common playback rounding tail is extended; native delivery never is.
                samples.resize(range.len(), 0.0);
                Ok(samples)
            })
            .collect()
    }
    pub(crate) fn matches_sources(&self, sources: &[SourceStamp]) -> bool {
        self.stamps == sources
    }

    #[cfg(test)]
    fn prepare(
        paths: &[PathBuf],
        cached: Option<Self>,
        cancelled: &AtomicBool,
    ) -> Result<Self, RenderBlocker> {
        Self::prepare_at_rate(paths, cached, 48_000, cancelled)
    }
    fn prepare_at_rate(
        paths: &[PathBuf],
        cached: Option<Self>,
        rate: u32,
        cancelled: &AtomicBool,
    ) -> Result<Self, RenderBlocker> {
        Self::prepare_sources_for_rate(
            &paths
                .iter()
                .cloned()
                .map(crate::AudioSource::mono)
                .collect::<Vec<_>>(),
            cached,
            rate,
            cancelled,
        )
    }

    pub fn prepare_sources_for_rate(
        inputs: &[crate::AudioSource],
        cached: Option<Self>,
        rate: u32,
        cancelled: &AtomicBool,
    ) -> Result<Self, RenderBlocker> {
        let check_cancelled = || {
            if cancelled.load(Ordering::Relaxed) {
                Err(RenderBlocker("audio preparation cancelled".into()))
            } else {
                Ok(())
            }
        };
        check_cancelled()?;
        let stamps = inputs
            .iter()
            .map(SourceStamp::read_source)
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(cached) = cached
            && cached.stamps == stamps
            && cached.sample_rate == rate
        {
            return Ok(cached);
        }
        #[cfg(test)]
        count_playback_work(0);
        let cache = crate::storage::root()?.join("playback-audio-v1");
        let fingerprints = crate::AudioSource::fingerprints(inputs, Some(cancelled));
        let stems = crate::parallel::try_map(
            inputs
                .iter()
                .zip(&stamps)
                .zip(fingerprints)
                .collect::<Vec<_>>(),
            |((source, stamp), fingerprint)| {
                check_cancelled()?;
                crate::analysis_audio::prepare_fingerprinted_source_in(
                    source,
                    (&fingerprint?, stamp),
                    &cache,
                    rate,
                    Some(cancelled),
                    &|| Ok(()),
                    &mut |_, _| {},
                )
            },
        )?;
        check_cancelled()?;
        crate::audio_io::validate_source_metadata(
            &stems
                .iter()
                .map(|audio| audio.identity.source)
                .collect::<Vec<_>>(),
        )?;
        let prepared = Self {
            stamps,
            sample_rate: rate,
            stems: Arc::new(stems),
            sources: inputs.to_vec(),
        };
        if !prepared.is_current_sources(inputs) {
            return Err(RenderBlocker(
                "sources changed during audio preparation".into(),
            ));
        }
        Ok(prepared)
    }

    #[cfg(test)]
    pub(crate) fn is_current(&self, paths: &[PathBuf]) -> bool {
        self.is_current_sources(
            &paths
                .iter()
                .cloned()
                .map(crate::AudioSource::mono)
                .collect::<Vec<_>>(),
        )
    }

    pub(crate) fn is_current_sources(&self, inputs: &[crate::AudioSource]) -> bool {
        self.sources
            .iter()
            .zip(inputs)
            .all(|(a, b)| a.path == b.path && a.channel == b.channel)
            && inputs.len() == self.sources.len()
            && inputs
                .iter()
                .map(SourceStamp::read_source)
                .collect::<Result<Vec<_>, _>>()
                .is_ok_and(|stamps| stamps == self.stamps)
    }
}

struct PreparationJob {
    generation: u64,
    retain_cache: bool,
    cancelled: Arc<AtomicBool>,
    result: Receiver<Result<PreparedAudio, RenderBlocker>>,
}

/// One worker and one shared session of PCM, regardless of repeated Play requests.
#[derive(Default)]
pub(crate) struct AuditionPreparation {
    generation: u64,
    cache: Option<PreparedAudio>,
    job: Option<PreparationJob>,
    pending: Option<Vec<crate::AudioSource>>,
}

// Keep CPAL's Windows enumerator on the GUI thread; headless tests never probe hardware.
fn preparation_output_rate() -> Result<u32, RenderBlocker> {
    #[cfg(not(test))]
    {
        use rodio::cpal::traits::{DeviceTrait, HostTrait};
        let device = rodio::cpal::default_host()
            .default_output_device()
            .ok_or_else(|| RenderBlocker("audio output unavailable: no default device".into()))?;
        device
            .default_output_config()
            .map(|config| config.sample_rate())
            .map_err(|error| {
                RenderBlocker(format!("audio output configuration unavailable: {error}"))
            })
    }
    #[cfg(test)]
    {
        Ok(48_000)
    }
}

impl AuditionPreparation {
    pub(crate) fn ready_sources(&self, sources: &[crate::AudioSource]) -> Option<PreparedAudio> {
        let cached = self.cache.as_ref()?;
        let rate = preparation_output_rate().ok()?;
        Some(cached)
            .filter(|audio| audio.sample_rate == rate && audio.is_current_sources(sources))
            .cloned()
    }
    #[cfg(test)]
    pub(crate) fn request(&mut self, paths: Vec<PathBuf>) {
        self.request_sources(paths.into_iter().map(crate::AudioSource::mono).collect());
    }

    pub(crate) fn request_sources(&mut self, paths: Vec<crate::AudioSource>) {
        self.cancel();
        self.pending = Some(paths);
        self.launch();
    }

    pub(crate) fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = None;
        if let Some(job) = &self.job {
            job.cancelled.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn invalidate(&mut self) {
        self.cancel();
        self.cache = None;
        if let Some(job) = &mut self.job {
            job.retain_cache = false;
        }
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.job.is_some() || self.pending.is_some()
    }

    pub(crate) fn is_requested(&self) -> bool {
        self.pending.is_some()
            || self
                .job
                .as_ref()
                .is_some_and(|job| job.generation == self.generation)
    }

    fn launch(&mut self) {
        if self.job.is_some() {
            return;
        }
        let Some(paths) = self.pending.take() else {
            return;
        };
        let output_rate = preparation_output_rate();
        let cached = self.cache.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let (sender, result) = mpsc::channel();
        let launch_error = sender.clone();
        if let Err(error) = crate::worker_lifetime::spawn("cleanslate-audition", move || {
            // A cancelled warm request may still return its validated PCM to the cache.
            // Generation checks prevent that result from starting playback.
            let prepared = (|| {
                let rate = output_rate?;
                match cached {
                    Some(cached)
                        if cached.is_current_sources(&paths) && cached.sample_rate == rate =>
                    {
                        Ok(cached)
                    }
                    cached => PreparedAudio::prepare_sources_for_rate(
                        &paths,
                        cached,
                        rate,
                        &worker_cancelled,
                    ),
                }
            })();
            let _ = sender.send(prepared);
        }) {
            let _ = launch_error.send(Err(RenderBlocker(format!(
                "Could not start audio preparation; press Play to retry: {error}"
            ))));
        }
        self.job = Some(PreparationJob {
            generation: self.generation,
            retain_cache: true,
            cancelled: Arc::clone(&cancelled),
            result,
        });
    }

    pub(crate) fn poll(&mut self) -> Option<Result<PreparedAudio, RenderBlocker>> {
        let job = self.job.as_ref()?;
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                Err(RenderBlocker("audio preparation worker stopped".into()))
            }
        };
        let current = job.generation == self.generation;
        if job.retain_cache
            && let Ok(prepared) = &result
        {
            self.cache = Some(prepared.clone());
        }
        self.job = None;
        if current {
            Some(result)
        } else {
            self.launch();
            None
        }
    }
}

impl Drop for AuditionPreparation {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuditionMode {
    #[default]
    Original,
    Processed,
    Removed,
}

/// `gain` is the curve and `level` the constant track gain. Removed is what the curve takes away,
/// at the recorded level.
fn audition_sample(source: f32, gain: f32, level: f32, mode: AuditionMode, monitor: f32) -> f32 {
    let sample = match mode {
        AuditionMode::Original => source,
        AuditionMode::Processed => source * gain * level,
        AuditionMode::Removed => source * (1.0 - gain),
    };
    sample * monitor
}

/// Transport change the device thread applies whole, at its next sample.
#[derive(Clone, Copy)]
struct Transport {
    range: Option<(usize, usize, bool)>,
    seek: Option<usize>,
}

/// State shared by the control side, the device thread and the playback worker. The device
/// thread only loads and stores atomics here and moves values through lock-free queues: it
/// never waits, allocates or frees. Values it has finished with go back to the worker.
struct Controls {
    position: AtomicUsize,
    generation: AtomicUsize,
    requested: AtomicUsize,
    end: AtomicUsize,
    running: AtomicBool,
    underruns: AtomicUsize,
    commands: AtomicUsize,
    first_buffer_command: AtomicUsize,
    applied_command: AtomicUsize,
    mode: AtomicU8,
    solo: AtomicU64,
    /// Bits of the linear monitor gain.
    monitor: AtomicU32,
    /// First frame of the repeated range, or [`NONE`].
    loop_start: AtomicUsize,
    /// Where an unapplied command will move the playhead, and the end it will play to.
    target: AtomicUsize,
    target_end: AtomicUsize,
    envelope_count: AtomicUsize,
    /// Single-slot mailboxes: a newer value replaces one the device has not taken.
    transport: ArrayQueue<Transport>,
    envelopes: ArrayQueue<Arc<[GainEnvelope]>>,
    ready: ArrayQueue<PlaybackBlock>,
    used: ArrayQueue<PlaybackBlock>,
    used_envelopes: ArrayQueue<Arc<[GainEnvelope]>>,
    cancelled: AtomicBool,
    worker_stopped: AtomicBool,
    worker: OnceLock<std::thread::Thread>,
}

fn valid_monitor(gain: f32) -> Result<f32, RenderBlocker> {
    if gain.is_finite() && (0.0..=1.0).contains(&gain) {
        Ok(gain)
    } else {
        Err(RenderBlocker("monitor gain must be finite headroom".into()))
    }
}

/// The bit of `track` in a solo mask; tracks past the mask have none and cannot be soloed.
pub(crate) fn solo_bit(track: usize) -> u64 {
    u32::try_from(track)
        .ok()
        .and_then(|track| 1_u64.checked_shl(track))
        .unwrap_or(0)
}

impl Controls {
    fn new(
        mode: AuditionMode,
        monitor: f32,
        position: usize,
        envelopes: impl Into<Arc<[GainEnvelope]>>,
    ) -> Result<Self, RenderBlocker> {
        let controls = Self {
            position: AtomicUsize::new(position),
            generation: AtomicUsize::new(0),
            requested: AtomicUsize::new(position),
            end: AtomicUsize::new(0),
            running: AtomicBool::new(true),
            underruns: AtomicUsize::new(0),
            commands: AtomicUsize::new(0),
            first_buffer_command: AtomicUsize::new(usize::MAX),
            applied_command: AtomicUsize::new(0),
            mode: AtomicU8::new(mode as u8),
            solo: AtomicU64::new(0),
            monitor: AtomicU32::new(valid_monitor(monitor)?.to_bits()),
            loop_start: AtomicUsize::new(NONE),
            target: AtomicUsize::new(position),
            target_end: AtomicUsize::new(0),
            envelope_count: AtomicUsize::new(0),
            transport: ArrayQueue::new(1),
            envelopes: ArrayQueue::new(1),
            ready: ArrayQueue::new(PLAYBACK_BLOCKS),
            used: ArrayQueue::new(PLAYBACK_BLOCKS),
            used_envelopes: ArrayQueue::new(64),
            cancelled: AtomicBool::new(false),
            worker_stopped: AtomicBool::new(false),
            worker: OnceLock::new(),
        };
        controls.replace_envelopes(envelopes);
        Ok(controls)
    }
    fn position_frame(&self) -> usize {
        if self.applied_command.load(Ordering::Acquire) == self.commands.load(Ordering::Acquire) {
            self.position.load(Ordering::Relaxed)
        } else {
            self.target.load(Ordering::Relaxed)
        }
    }
    fn seek(&self, frame: usize) {
        let frame = frame.min(self.target_end.load(Ordering::Relaxed));
        // A range change the device has not taken yet still applies, from the new frame.
        let range = self.transport.pop().and_then(|pending| pending.range);
        self.command(
            Transport {
                range,
                seek: Some(frame),
            },
            frame,
        );
    }
    fn restart(
        &self,
        grid: SourceTimebase,
        range: TimeRange,
        repeating: bool,
    ) -> Result<(), RenderBlocker> {
        if range.start >= range.end || range.end > grid.duration()? {
            return Err(RenderBlocker("invalid audition range".into()));
        }
        let start = grid.frame_at_time(range.start, Rounding::Floor)? as usize;
        let end = grid.frame_at_time(range.end, Rounding::Ceil)? as usize;
        self.target_end.store(end, Ordering::Relaxed);
        self.command(
            Transport {
                range: Some((start, end, repeating)),
                seek: None,
            },
            start,
        );
        self.running.store(true, Ordering::Release);
        self.wake_worker();
        Ok(())
    }
    fn command(&self, transport: Transport, target: usize) {
        self.target.store(target, Ordering::Relaxed);
        self.transport.force_push(transport);
        self.commands.fetch_add(1, Ordering::AcqRel);
    }
    fn is_finished(&self) -> bool {
        self.applied_command.load(Ordering::Acquire) == self.commands.load(Ordering::Acquire)
            && self.loop_start.load(Ordering::Relaxed) == NONE
            && self.position.load(Ordering::Relaxed) >= self.end.load(Ordering::Acquire)
    }
    fn set_mode(&self, mode: AuditionMode) {
        self.mode.store(mode as u8, Ordering::Relaxed);
    }
    fn mode(&self) -> AuditionMode {
        match self.mode.load(Ordering::Relaxed) {
            mode if mode == AuditionMode::Processed as u8 => AuditionMode::Processed,
            mode if mode == AuditionMode::Removed as u8 => AuditionMode::Removed,
            _ => AuditionMode::Original,
        }
    }
    fn set_monitor(&self, gain: f32) -> Result<(), RenderBlocker> {
        self.monitor
            .store(valid_monitor(gain)?.to_bits(), Ordering::Relaxed);
        Ok(())
    }
    fn set_solo(&self, solo: u64) {
        self.solo.store(solo, Ordering::Relaxed);
    }
    fn set_loop(&self, start: Option<usize>) {
        self.loop_start
            .store(start.unwrap_or(NONE), Ordering::Relaxed);
    }
    fn loop_start(&self) -> Option<usize> {
        Some(self.loop_start.load(Ordering::Relaxed)).filter(|start| *start != NONE)
    }
    fn replace_envelopes(&self, envelopes: impl Into<Arc<[GainEnvelope]>>) {
        let envelopes = envelopes.into();
        self.envelope_count
            .store(envelopes.len(), Ordering::Relaxed);
        // A snapshot the device never took is freed here.
        self.envelopes.force_push(envelopes);
    }
    /// Never blocks; a wake-up before the worker parks makes its next park return at once.
    fn wake_worker(&self) {
        if let Some(worker) = self.worker.get() {
            worker.unpark();
        }
    }
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        self.wake_worker();
    }
}

/// Equal-length samples of every track. The worker owns a fixed set of these and refills them.
#[derive(Default)]
struct PlaybackBlock {
    generation: usize,
    start: usize,
    tracks: Vec<Vec<f32>>,
    failure: Option<RenderBlocker>,
}
impl PlaybackBlock {
    fn frames(&self) -> usize {
        self.tracks.first().map_or(0, Vec::len)
    }
    fn fill(
        &mut self,
        prepared: &PreparedAudio,
        readers: &mut Vec<AnalysisReader>,
        range: std::ops::Range<usize>,
    ) -> Result<(), RenderBlocker> {
        // Files stay open between blocks, and reopen after a failure.
        if readers.len() != prepared.stems.len() {
            *readers = prepared
                .stems
                .iter()
                .map(crate::PreparedAnalysisAudio::reader)
                .collect::<Result<_, _>>()?;
        }
        self.tracks.resize_with(readers.len(), Vec::new);
        for (samples, reader) in self.tracks.iter_mut().zip(readers) {
            samples.clear();
            samples.extend_from_slice(reader.read_padded(range.clone())?);
        }
        Ok(())
    }
}

/// Reads ahead of the device until cancelled, parked whenever there is nothing to do.
fn feed_playback(prepared: &PreparedAudio, controls: &Controls) {
    let mut free: Vec<_> = (0..PLAYBACK_BLOCKS)
        .map(|_| PlaybackBlock::default())
        .collect();
    let mut readers = Vec::new();
    let mut generation = usize::MAX;
    let (mut position, mut end) = (0, 0);
    while !controls.cancelled.load(Ordering::Acquire) {
        while controls.used_envelopes.pop().is_some() {}
        while let Some(block) = controls.used.pop() {
            free.push(block);
        }
        let current = controls.generation.load(Ordering::Acquire);
        if generation != current {
            generation = current;
            end = controls.end.load(Ordering::Acquire);
            position = controls.requested.load(Ordering::Acquire).min(end);
        }
        if !controls.running.load(Ordering::Acquire) || position == end {
            std::thread::park();
            continue;
        }
        let Some(mut block) = free.pop() else {
            std::thread::park();
            continue;
        };
        let next = position.saturating_add(4096).min(end);
        block.generation = generation;
        block.start = position;
        block.failure = block.fill(prepared, &mut readers, position..next).err();
        position = if block.failure.is_some() {
            readers.clear();
            end
        } else {
            next
        };
        // The queue holds every block there is, so it has room for this one.
        let _ = controls.ready.push(block);
    }
}

/// Device iterator: bounded worker-fed PCM, with silence and a frozen playhead
/// on underrun. Decoding, hashing, resampling and file reads stay on workers.
struct AuditionSource {
    persistent: bool,
    command_generation: usize,
    loop_start: Option<usize>,
    sample_rate: rodio::SampleRate,
    block: Option<PlaybackBlock>,
    controls: Arc<Controls>,
    end: usize,
    position: usize,
    remaining: usize,
    mode: AuditionMode,
    solo: u64,
    monitor: f32,
    envelopes: Arc<[GainEnvelope]>,
    /// One per prepared track.
    cursors: Vec<GainCursor>,
    /// Samples already mixed under the current settings, the first being frame `mixed_start`.
    mixed: [f32; CONTROL_BLOCK],
    mixed_start: usize,
    mixed_count: usize,
    failure: Option<RenderBlocker>,
    worker_stopped_error: Option<RenderBlocker>,
}

/// Ends the worker without waiting for it: a read from a slow disk must not hold up the window.
struct PlaybackWorker(Arc<Controls>);
impl Drop for PlaybackWorker {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

/// Headless audition iterator and its off-device worker lifetime. The editor
/// transfers only the private source to rodio and keeps the worker owner.
pub struct AuditionPlayback {
    grid: SourceTimebase,
    source: AuditionSource,
    worker: PlaybackWorker,
}
impl AuditionPlayback {
    pub fn is_finished(&self) -> bool {
        self.source.failure.is_some() || self.source.controls.is_finished()
    }
    pub fn restart(&mut self, range: TimeRange, repeating: bool) -> Result<(), RenderBlocker> {
        self.source.controls.restart(self.grid, range, repeating)
    }
    pub fn stop(&self) {
        self.source.controls.running.store(false, Ordering::Release);
    }
    pub fn set_loop(&mut self, enabled: bool) {
        self.source.loop_start = enabled
            .then(|| self.source.controls.requested.load(Ordering::Acquire))
            .filter(|start| *start < self.source.end);
        self.source.controls.set_loop(self.source.loop_start);
    }
    pub fn position_frame(&self) -> usize {
        self.source.position_frame()
    }
    pub fn position(&self) -> TimePosition {
        self.grid
            .time_at_frame(self.position_frame() as u64, Rounding::Floor)
            .expect("bounded playback position")
    }
    pub fn seek(&self, time: TimePosition) {
        let frame = self
            .grid
            .frame_at_time(
                time.min(self.grid.duration().expect("validated duration")),
                Rounding::Floor,
            )
            .expect("bounded seek") as usize;
        self.source.controls.seek(frame);
    }
    pub fn set_mode(&self, mode: AuditionMode) {
        self.source.controls.set_mode(mode);
    }
    pub fn set_monitor(&self, gain: f32) -> Result<(), RenderBlocker> {
        self.source.controls.set_monitor(gain)
    }
    pub fn replace_envelopes(&self, envelopes: impl Into<Arc<[GainEnvelope]>>) {
        self.source.controls.replace_envelopes(envelopes);
    }
    pub fn error(&self) -> Option<&RenderBlocker> {
        self.source.error()
    }
}
impl Iterator for AuditionPlayback {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.source.next()
    }
}

impl AuditionSource {
    fn prepare_stream(
        prepared: PreparedAudio,
        controls: Arc<Controls>,
        end: usize,
    ) -> Result<AuditionPlayback, RenderBlocker> {
        let sample_rate = prepared.sample_rate;
        let grid = SourceTimebase::new(sample_rate, prepared.frame_count() as u64)
            .expect("validated playback grid");
        controls.end.store(end, Ordering::Release);
        controls.target_end.store(end, Ordering::Release);
        let tracks = prepared.stems.len();
        let worker_controls = Arc::clone(&controls);
        let worker = crate::worker_lifetime::spawn_untracked("cleanslate-playback", move || {
            /// Tells the device if the worker ever ends, even by a panic.
            struct Stopped<'a>(&'a Controls);
            impl Drop for Stopped<'_> {
                fn drop(&mut self) {
                    self.0.worker_stopped.store(true, Ordering::Release);
                }
            }
            let stopped = Stopped(&worker_controls);
            feed_playback(&prepared, stopped.0);
        })
        .map_err(|error| {
            RenderBlocker(format!(
                "Could not start playback; press Play to retry: {error}"
            ))
        })?;
        // Nothing parks for good before this: the worker reads ahead as soon as it starts.
        let _ = controls.worker.set(worker.thread().clone());
        #[cfg(test)]
        count_playback_work(2);
        let source = Self {
            persistent: false,
            command_generation: 0,
            loop_start: controls.loop_start(),
            sample_rate: rodio::SampleRate::new(sample_rate).expect("validated playback grid"),
            block: None,
            end,
            position: controls.position.load(Ordering::Relaxed),
            remaining: 0,
            mode: controls.mode(),
            solo: controls.solo.load(Ordering::Relaxed),
            monitor: f32::from_bits(controls.monitor.load(Ordering::Relaxed)),
            envelopes: controls.envelopes.pop().unwrap_or_default(),
            cursors: vec![GainCursor::default(); tracks],
            mixed: [0.0; CONTROL_BLOCK],
            mixed_start: 0,
            mixed_count: 0,
            failure: None,
            worker_stopped_error: Some(RenderBlocker("playback worker stopped".into())),
            controls: Arc::clone(&controls),
        };
        Ok(AuditionPlayback {
            grid,
            source,
            worker: PlaybackWorker(controls),
        })
    }
    /// Take the newest settings. Runs at each control block and at once for a new command.
    fn refresh(&mut self, command: usize) {
        if let Some(change) = self.controls.transport.pop() {
            let mut target = change.seek;
            if let Some((start, end, repeating)) = change.range {
                self.end = end;
                self.controls.end.store(end, Ordering::Release);
                target.get_or_insert(start);
                self.controls.set_loop(repeating.then_some(start));
            }
            if let Some(target) = target {
                self.jump(target.min(self.end));
            }
        }
        self.command_generation = command;
        self.controls
            .applied_command
            .store(command, Ordering::Release);
        self.mode = self.controls.mode();
        self.loop_start = self.controls.loop_start();
        self.solo = self.controls.solo.load(Ordering::Relaxed);
        self.monitor = f32::from_bits(self.controls.monitor.load(Ordering::Relaxed));
        // Without room to hand the old snapshot back, keep using it until the next control block.
        if !self.controls.used_envelopes.is_full()
            && let Some(envelopes) = self.controls.envelopes.pop()
        {
            let old = std::mem::replace(&mut self.envelopes, envelopes);
            let _ = self.controls.used_envelopes.push(old);
            self.cursors.fill(GainCursor::default());
            self.controls.wake_worker();
        }
        self.mixed_count = 0;
        self.remaining = CONTROL_BLOCK;
    }
    /// Move the playhead and have the worker read from there.
    fn jump(&mut self, position: usize) {
        self.position = position;
        self.mixed_count = 0;
        self.controls.requested.store(position, Ordering::Release);
        self.controls.generation.fetch_add(1, Ordering::AcqRel);
        self.controls.position.store(position, Ordering::Relaxed);
        self.retire_block();
        self.controls.wake_worker();
    }
    fn retire_block(&mut self) {
        if let Some(block) = self.block.take() {
            // The queue holds every block there is, so this cannot fail.
            let _ = self.controls.used.push(block);
            self.controls.wake_worker();
        }
    }
    /// Install the block holding the current position, if the worker has delivered it.
    fn advance_block(&mut self) {
        let generation = self.controls.generation.load(Ordering::Acquire);
        while self.failure.is_none() {
            if let Some(block) = &mut self.block {
                let current = block.generation == generation;
                if current && block.failure.is_some() {
                    self.failure = block.failure.take();
                } else if current
                    && block.start <= self.position
                    && self.position - block.start < block.frames()
                {
                    return;
                }
                self.retire_block();
            }
            // Read before the queue, so a worker's last block is never mistaken for a missing one.
            let stopped = self.controls.worker_stopped.load(Ordering::Acquire);
            self.block = self.controls.ready.pop();
            if self.block.is_none() {
                if stopped {
                    self.failure = self.worker_stopped_error.take();
                }
                return;
            }
        }
    }
    /// Mix as many frames as the settings, the range and the current block allow.
    fn mix(&mut self) {
        let Some(block) = &self.block else { return };
        let offset = self.position - block.start;
        let count = self
            .remaining
            .min(self.end - self.position)
            .min(block.frames() - offset);
        let mixed = &mut self.mixed[..count];
        mixed.fill(0.0);
        for (track, samples) in block.tracks.iter().enumerate() {
            if self.solo != 0 && self.solo & solo_bit(track) == 0 {
                continue;
            }
            let mut gains = [1.0; CONTROL_BLOCK];
            let level = self.envelopes.get(track).map_or(1.0, GainEnvelope::level);
            if self.mode != AuditionMode::Original
                && let Some(envelope) = self.envelopes.get(track)
                && let Err(error) = envelope.apply_curve(
                    self.sample_rate.get(),
                    self.position as u64,
                    &mut gains[..count],
                    &mut self.cursors[track],
                )
            {
                self.failure = Some(error);
                return;
            }
            for ((mixed, &sample), gain) in mixed.iter_mut().zip(&samples[offset..]).zip(gains) {
                *mixed += audition_sample(sample, gain, level, self.mode, self.monitor);
            }
        }
        self.mixed_start = self.position;
        self.mixed_count = count;
    }
    pub fn position_frame(&self) -> usize {
        self.controls.position_frame()
    }
    pub fn error(&self) -> Option<&RenderBlocker> {
        self.failure.as_ref()
    }
}

impl Drop for AuditionSource {
    fn drop(&mut self) {
        self.controls.cancel();
    }
}

impl Iterator for AuditionSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        #[cfg(test)]
        let _sample_call = tests::SampleCall::enter();
        if self.persistent && !self.controls.running.load(Ordering::Acquire) {
            return Some(0.0);
        }
        let command = self.controls.commands.load(Ordering::Acquire);
        if self.remaining == 0 || self.command_generation != command {
            self.refresh(command);
        }
        if self.position >= self.end
            && self.failure.is_none()
            && let Some(start) = self.loop_start
        {
            self.jump(start);
            self.remaining = CONTROL_BLOCK;
        }
        if self.position >= self.end || self.failure.is_some() {
            return (self.persistent && self.failure.is_none()).then_some(0.0);
        }
        if !(self.mixed_start..self.mixed_start + self.mixed_count).contains(&self.position) {
            self.advance_block();
            self.mix();
            if self.failure.is_some() {
                return None;
            }
            if self.block.is_none() {
                // A stalled worker never advances any track or performs I/O on this thread.
                self.controls.underruns.fetch_add(1, Ordering::Relaxed);
                self.remaining = 0;
                return Some(0.0);
            }
        }
        let sample = self.mixed[self.position - self.mixed_start];
        self.position += 1;
        if self.controls.first_buffer_command.load(Ordering::Relaxed) != self.command_generation {
            self.controls
                .first_buffer_command
                .store(self.command_generation, Ordering::Release);
        }
        self.remaining -= 1;
        self.controls
            .position
            .store(self.position, Ordering::Relaxed);
        Some(sample)
    }
}

impl Source for AuditionSource {
    fn current_span_len(&self) -> Option<usize> {
        if self.persistent || self.loop_start.is_some() {
            None
        } else {
            Some(self.end.saturating_sub(self.position))
        }
    }
    fn channels(&self) -> rodio::ChannelCount {
        rodio::ChannelCount::MIN
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(
            self.current_span_len()? as f64 / f64::from(self.sample_rate.get()),
        ))
    }
}

#[derive(PartialEq, Eq)]
struct OutputConfiguration {
    device: rodio::cpal::DeviceId,
    rate: u32,
    channels: u16,
    format: rodio::cpal::SampleFormat,
}

fn output_configuration() -> Result<OutputConfiguration, RenderBlocker> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let device = rodio::cpal::default_host()
        .default_output_device()
        .ok_or_else(|| RenderBlocker("audio output unavailable: no default device".into()))?;
    let config = device.default_output_config().map_err(|error| {
        RenderBlocker(format!("audio output configuration unavailable: {error}"))
    })?;
    Ok(OutputConfiguration {
        device: device
            .id()
            .map_err(|error| RenderBlocker(format!("audio output unavailable: {error}")))?,
        rate: config.sample_rate(),
        channels: config.channels(),
        format: config.sample_format(),
    })
}

pub(crate) struct AuditionOutput {
    stream: MixerDeviceSink,
    configuration: OutputConfiguration,
    failed: Arc<AtomicBool>,
}

pub(crate) struct LiveAudition {
    buffering_started: std::cell::Cell<std::time::Instant>,
    grid: SourceTimebase,
    output: Rc<AuditionOutput>,
    prepared: PreparedAudio,
    player: Player,
    controls: Arc<Controls>,
    _worker: PlaybackWorker,
}

impl LiveAudition {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_on_output(
        output: &mut Option<Rc<AuditionOutput>>,
        prepared: PreparedAudio,
        envelopes: impl Into<Arc<[GainEnvelope]>>,
        mode: AuditionMode,
        monitor: f32,
        range: TimeRange,
        solo: u64,
        repeating: bool,
    ) -> Result<Self, RenderBlocker> {
        let grid = SourceTimebase::new(prepared.sample_rate, prepared.frame_count() as u64)?;
        let start =
            grid.frame_at_time(range.start.min(grid.duration()?), Rounding::Floor)? as usize;
        let end = grid.frame_at_time(range.end.min(grid.duration()?), Rounding::Ceil)? as usize;
        let configuration = output_configuration()?;
        if configuration.rate != prepared.sample_rate {
            return Err(RenderBlocker(
                "output rate changed; prepare audio again".into(),
            ));
        }
        if output.as_ref().is_none_or(|output| {
            output.configuration != configuration || output.failed.load(Ordering::Acquire)
        }) {
            *output = None;
            #[cfg(test)]
            count_playback_work(1);
            let failed = Arc::new(AtomicBool::new(false));
            let error_flag = Arc::clone(&failed);
            let rate = rodio::SampleRate::new(prepared.sample_rate)
                .ok_or_else(|| RenderBlocker("prepared audio has no sample rate".into()))?;
            let mut stream = DeviceSinkBuilder::from_default_device()
                .map(|builder| {
                    builder
                        .with_sample_rate(rate)
                        .with_error_callback(move |_| {
                            error_flag.store(true, Ordering::Release);
                        })
                })
                .and_then(DeviceSinkBuilder::open_stream)
                .map_err(|error| {
                    RenderBlocker(format!(
                        "audio output unavailable; check device and press Play to retry: {error}"
                    ))
                })?;
            stream.log_on_drop(false);
            *output = Some(Rc::new(AuditionOutput {
                stream,
                configuration,
                failed,
            }));
        }
        let output = Rc::clone(output.as_ref().expect("available output"));
        let player = Player::connect_new(output.stream.mixer());
        let end = end.min(prepared.frame_count());
        let controls = Arc::new(Controls::new(mode, monitor, start.min(end), envelopes)?);
        controls.set_solo(solo);
        controls.set_loop((repeating && start < end).then_some(start));
        let AuditionPlayback {
            mut source, worker, ..
        } = AuditionSource::prepare_stream(prepared.clone(), Arc::clone(&controls), end)?;
        source.persistent = true;
        player.append(source);
        player.play();
        Ok(Self {
            buffering_started: std::cell::Cell::new(std::time::Instant::now()),
            grid,
            output,
            prepared,
            player,
            controls,
            _worker: worker,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restart(
        &self,
        prepared: &PreparedAudio,
        envelopes: impl Into<Arc<[GainEnvelope]>>,
        mode: AuditionMode,
        monitor: f32,
        range: TimeRange,
        solo: u64,
        repeating: bool,
    ) -> Result<bool, RenderBlocker> {
        if self.failed()
            || self.prepared.stamps != prepared.stamps
            || self.prepared.sources != prepared.sources
            || self.prepared.sample_rate != prepared.sample_rate
            || self.output.configuration != output_configuration()?
        {
            return Ok(false);
        }
        self.controls.set_monitor(monitor)?;
        self.player.pause();
        self.controls.set_mode(mode);
        self.controls.set_solo(solo);
        self.controls.replace_envelopes(envelopes);
        self.controls.restart(self.grid, range, repeating)?;
        self.buffering_started.set(std::time::Instant::now());
        self.player.play();
        Ok(true)
    }

    pub(crate) fn failed(&self) -> bool {
        self.output.failed.load(Ordering::Acquire) || self.player.empty()
    }

    pub(crate) fn is_buffering(&self) -> bool {
        self.buffering_started.get().elapsed() >= Duration::from_millis(150)
            && !self.player.is_paused()
            && self.controls.first_buffer_command.load(Ordering::Acquire)
                != self.controls.commands.load(Ordering::Acquire)
    }

    pub(crate) fn set_mode(&self, mode: AuditionMode) {
        self.controls.set_mode(mode);
    }
    pub(crate) fn set_monitor(&self, gain: f32) -> Result<(), RenderBlocker> {
        self.controls.set_monitor(gain)
    }
    pub(crate) fn set_solo(&self, solo: u64) {
        self.controls.set_solo(solo);
    }
    pub(crate) fn replace_envelopes(&self, envelopes: impl Into<Arc<[GainEnvelope]>>) {
        let envelopes = envelopes.into();
        // Added recordings join on the next start; the active stream keeps its source snapshot.
        if self.controls.envelope_count.load(Ordering::Relaxed) == envelopes.len() {
            self.controls.replace_envelopes(envelopes);
        }
    }
    pub(crate) fn position(&self) -> TimePosition {
        self.grid
            .time_at_frame(self.controls.position_frame() as u64, Rounding::Floor)
            .expect("bounded playback position")
    }
    pub(crate) fn seek(&self, position: TimePosition) {
        let frame = self
            .grid
            .frame_at_time(
                position.min(self.grid.duration().expect("validated playback grid")),
                Rounding::Floor,
            )
            .expect("bounded playback seek");
        self.controls.seek(frame as usize);
        self.buffering_started.set(std::time::Instant::now());
    }
    pub(crate) fn is_finished(&self) -> bool {
        self.controls.is_finished() || self.player.empty()
    }
    pub(crate) fn stop(&self) {
        self.controls.running.store(false, Ordering::Release);
        self.player.pause();
    }
    pub(crate) fn toggle_pause(&self) {
        self.buffering_started.set(std::time::Instant::now());
        if self.player.is_paused() {
            self.player.play();
        } else {
            self.player.pause();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn playback_worker_start_failure_is_retryable_without_losing_prepared_audio() {
        let prepared = prepared_samples(&[vec![0.25; 512]], "start-failure");
        crate::worker_lifetime::fail_next_spawn();
        let result = prepared.playback(vec![], AuditionMode::Original, 1.0, 0, prepared.duration());
        assert!(result.err().unwrap().to_string().contains("start playback"));
        assert_eq!(prepared.read_frames(0..1).unwrap(), vec![vec![0.25]]);
        let playback = prepared
            .playback(vec![], AuditionMode::Original, 1.0, 0, prepared.duration())
            .unwrap();
        drop(playback);
    }

    #[test]
    fn preparation_worker_start_failure_settles_and_retains_cached_audio() {
        let cached = prepared_samples(&[vec![0.25; 512]], "preparation-start-failure");
        let mut preparation = AuditionPreparation {
            generation: 0,
            cache: Some(cached.clone()),
            job: None,
            pending: None,
        };
        crate::worker_lifetime::fail_next_spawn();
        preparation.request_sources(cached.sources.clone());
        let error = preparation.poll().unwrap().err().unwrap();
        assert!(error.to_string().contains("start audio preparation"));
        assert!(!preparation.is_busy());
        assert!(Arc::ptr_eq(
            &cached.stems,
            &preparation.cache.as_ref().unwrap().stems
        ));
    }

    // Track one live envelope allocation, including frees on the device thread.
    // All allocator operations still use System; the marker never allocates.
    struct ObservedAllocator;
    #[global_allocator]
    static ALLOCATOR: ObservedAllocator = ObservedAllocator;
    static WATCHED_ENVELOPE: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);
    static ENVELOPE_FREED: AtomicBool = AtomicBool::new(false);
    static FREED_IN_SAMPLE: AtomicBool = AtomicBool::new(false);
    thread_local! {
        static IN_SAMPLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub(super) struct SampleCall(bool);
    impl SampleCall {
        pub(super) fn enter() -> Self {
            Self(IN_SAMPLE.with(|inside| inside.replace(true)))
        }
    }
    impl Drop for SampleCall {
        fn drop(&mut self) {
            IN_SAMPLE.with(|inside| inside.set(self.0));
        }
    }

    // SAFETY: pointers and layouts are forwarded unchanged to System. Observation
    // uses only atomics and a const-initialized, destructor-free thread local.
    unsafe impl std::alloc::GlobalAlloc for ObservedAllocator {
        unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
            unsafe { std::alloc::GlobalAlloc::alloc(&std::alloc::System, layout) }
        }
        unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
            unsafe { std::alloc::GlobalAlloc::alloc_zeroed(&std::alloc::System, layout) }
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
            unsafe { std::alloc::GlobalAlloc::realloc(&std::alloc::System, ptr, layout, size) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
            let watched = WATCHED_ENVELOPE
                .compare_exchange(ptr as usize, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok();
            let inside = watched && IN_SAMPLE.try_with(|inside| inside.get()).unwrap_or(false);
            unsafe { std::alloc::GlobalAlloc::dealloc(&std::alloc::System, ptr, layout) }
            if watched {
                FREED_IN_SAMPLE.store(inside, Ordering::Relaxed);
                ENVELOPE_FREED.store(true, Ordering::Release);
            }
        }
    }

    #[test]
    #[ignore = "requires a real default audio output"]
    fn native_restart_reclaims_envelopes_outside_sample_production() {
        use rodio::cpal::traits::{DeviceTrait, HostTrait};
        let device = rodio::cpal::default_host().default_output_device().unwrap();
        let rate = device.default_output_config().unwrap().sample_rate();
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import/mono96000.wav");
        let prepared =
            PreparedAudio::prepare_for_rate(&[path], rate, &AtomicBool::new(false)).unwrap();
        let envelope =
            || vec![GainEnvelope::constant_at_rate(prepared.frame_count(), rate, 0.5).unwrap()];
        let range = TimeRange {
            start: 0,
            end: prepared.duration(),
        };
        let mut output = None;
        let first = envelope();
        // The snapshot copies the Vec's elements and frees its buffer, but keeps each
        // envelope's points: they are freed only when the snapshot itself is.
        let pointer = first[0].points.as_ptr() as usize;
        let live = LiveAudition::start_on_output(
            &mut output,
            prepared.clone(),
            first,
            AuditionMode::Processed,
            0.0,
            range,
            0,
            true,
        )
        .unwrap();
        let wait_for_buffer = || {
            let command = live.controls.commands.load(Ordering::Acquire);
            let started = Instant::now();
            while live.controls.first_buffer_command.load(Ordering::Acquire) != command {
                assert!(
                    started.elapsed() < Duration::from_secs(5),
                    "native buffer timeout"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        wait_for_buffer();
        live.stop();
        ENVELOPE_FREED.store(false, Ordering::Relaxed);
        FREED_IN_SAMPLE.store(false, Ordering::Relaxed);
        WATCHED_ENVELOPE.store(pointer, Ordering::Relaxed);
        assert!(
            live.restart(
                &prepared,
                envelope(),
                AuditionMode::Processed,
                0.0,
                range,
                0,
                true
            )
            .unwrap()
        );
        wait_for_buffer();
        // A subsequent ordinary control edit also releases a retained snapshot.
        live.replace_envelopes(envelope());
        let started = Instant::now();
        while !ENVELOPE_FREED.load(Ordering::Acquire) {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "envelope reclamation timeout"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        live.stop();
        let inside = FREED_IN_SAMPLE.load(Ordering::Relaxed);
        println!(
            "NATIVE_RESTART device={:?} rate={rate} freed=true freed_in_sample={inside}",
            device.id()
        );
        assert!(
            !inside,
            "restart freed the previous envelope inside sample production"
        );
    }

    #[test]
    #[ignore = "owner-device timing; set CLEANSLATE_PLAYBACK_BENCH_SOURCE"]
    fn owner_selection_start_timings() {
        let path = PathBuf::from(std::env::var("CLEANSLATE_PLAYBACK_BENCH_SOURCE").unwrap());
        let inputs = (0..3)
            .map(|channel| crate::AudioSource {
                path: path.clone(),
                channel: Some(channel),
                name: None,
            })
            .collect::<Vec<_>>();
        use rodio::cpal::traits::{DeviceTrait, HostTrait};
        let device = rodio::cpal::default_host().default_output_device().unwrap();
        let rate = device.default_output_config().unwrap().sample_rate();
        println!("DEVICE {:?} rate={rate}", device.id());
        let timer = std::time::Instant::now();
        let prepared =
            PreparedAudio::prepare_sources_for_rate(&inputs, None, rate, &AtomicBool::new(false))
                .unwrap();
        println!("PREPARE {:.3}ms", timer.elapsed().as_secs_f64() * 1000.0);
        let mut output = None;
        let mut live: Option<LiveAudition> = None;
        let initial_work = PLAYBACK_WORK.with(|counts| counts.get());
        for trial in 0..24 {
            let start = (trial % 6) as u64 * crate::TICKS_PER_SECOND;
            let end = start + crate::TICKS_PER_SECOND;
            let timer = std::time::Instant::now();
            let audio = PreparedAudio::prepare_sources_for_rate(
                &inputs,
                Some(prepared.clone()),
                rate,
                &AtomicBool::new(false),
            )
            .unwrap();
            let cache_ms = timer.elapsed().as_secs_f64() * 1000.0;
            if let Some(live) = &live {
                assert!(
                    live.restart(
                        &audio,
                        vec![],
                        AuditionMode::Original,
                        0.0,
                        TimeRange { start, end },
                        0,
                        trial % 2 == 0
                    )
                    .unwrap()
                );
            } else {
                live = Some(
                    LiveAudition::start_on_output(
                        &mut output,
                        audio,
                        vec![],
                        AuditionMode::Original,
                        0.0,
                        TimeRange { start, end },
                        0,
                        trial % 2 == 0,
                    )
                    .unwrap(),
                );
            }
            let live = live.as_ref().unwrap();
            let attach_ms = timer.elapsed().as_secs_f64() * 1000.0;
            let command = live.controls.commands.load(Ordering::Acquire);
            while live.controls.first_buffer_command.load(Ordering::Acquire) != command {
                assert!(timer.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(1));
            }
            println!(
                "START {trial} cache_ms={cache_ms:.3} attach_ms={attach_ms:.3} first_ms={:.3}",
                timer.elapsed().as_secs_f64() * 1000.0
            );
            let underruns = live.controls.underruns.load(Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(350));
            println!(
                "STEADY {trial} underruns={}",
                live.controls.underruns.load(Ordering::Relaxed) - underruns
            );
            live.stop();
        }
        let final_work = PLAYBACK_WORK.with(|counts| counts.get());
        assert_eq!(
            final_work[0] - initial_work[0],
            0,
            "warm full-source preparations"
        );
        assert_eq!(
            final_work[1] - initial_work[1],
            1,
            "one initial device stream"
        );
        assert_eq!(
            final_work[2] - initial_work[2],
            1,
            "one source worker for every range"
        );
        println!(
            "WORK preparations={} opens={} workers={} underruns={}",
            final_work[0] - initial_work[0],
            final_work[1] - initial_work[1],
            final_work[2] - initial_work[2],
            live.as_ref()
                .unwrap()
                .controls
                .underruns
                .load(Ordering::Relaxed)
        );
        let failed = live.take().unwrap();
        // Inject the same boundary signal set by CPAL's error callback.
        failed.output.failed.store(true, Ordering::Release);
        assert!(failed.failed());
        let range = TimeRange {
            start: 0,
            end: crate::TICKS_PER_SECOND,
        };
        assert!(
            !failed
                .restart(
                    &prepared,
                    vec![],
                    AuditionMode::Original,
                    0.0,
                    range,
                    0,
                    false
                )
                .unwrap()
        );
        assert_eq!(PLAYBACK_WORK.with(|counts| counts.get()[1]), final_work[1]);
        drop(failed);
        let retried = LiveAudition::start_on_output(
            &mut output,
            prepared,
            vec![],
            AuditionMode::Original,
            0.0,
            range,
            0,
            false,
        )
        .unwrap();
        assert!(!retried.failed());
        assert_eq!(
            PLAYBACK_WORK.with(|counts| counts.get()[1]),
            final_work[1] + 1
        );
        retried.stop();
        println!("DEVICE_FAILURE explicit retry opened exactly one replacement stream");
    }

    #[test]
    fn selected_loop_repeats_half_open_range_without_finishing() {
        let prepared = prepared_samples(&[vec![0.1, 0.2, 0.3, 0.4]], "selected-loop");
        let grid = SourceTimebase::new(48_000, 4).unwrap();
        let mut playback = prepared
            .playback(
                vec![],
                AuditionMode::Original,
                0.5,
                grid.time_at_frame(1, Rounding::Ceil).unwrap(),
                grid.time_at_frame(3, Rounding::Floor).unwrap(),
            )
            .unwrap();
        playback.set_loop(true);
        for _ in 0..3 {
            assert!((next_at(&mut playback, 1).unwrap() - 0.1).abs() < 0.0001);
            assert!((next_at(&mut playback, 2).unwrap() - 0.15).abs() < 0.0001);
        }
        let mut tiny = prepared
            .playback(
                vec![],
                AuditionMode::Original,
                0.5,
                grid.time_at_frame(1, Rounding::Ceil).unwrap(),
                grid.time_at_frame(2, Rounding::Floor).unwrap(),
            )
            .unwrap();
        tiny.set_loop(true);
        for _ in 0..8 {
            assert!((next_at(&mut tiny, 1).unwrap() - 0.1).abs() < 0.0001);
        }
        tiny.set_loop(false);
        assert!(tiny.next().is_none());
    }

    #[test]
    fn ready_transport_restarts_ranges_after_stop_and_completion() {
        let prepared = prepared_samples(&[vec![0.1, 0.2, 0.3, 0.4]], "ready-restart");
        let grid = SourceTimebase::new(48_000, 4).unwrap();
        let range = |a, b| TimeRange {
            start: grid.time_at_frame(a, Rounding::Floor).unwrap(),
            end: grid.time_at_frame(b, Rounding::Floor).unwrap(),
        };
        let mut playback = prepared
            .transport(vec![], AuditionMode::Original, 1.0, range(0, 2))
            .unwrap();
        assert_eq!(next_at(&mut playback, 0), Some(0.1));
        assert_eq!(next_at(&mut playback, 1), Some(0.2));
        assert_eq!(playback.next(), Some(0.0));
        assert!(playback.is_finished());
        playback.restart(range(3, 4), false).unwrap();
        assert!(
            !playback.is_finished(),
            "a GUI tick before callback must not stop the new range"
        );
        assert_eq!(playback.position_frame(), 3);
        assert_eq!(playback.position(), range(3, 4).start);
        assert_eq!(next_at(&mut playback, 3), Some(0.4));
        playback.stop();
        let position = playback.position_frame();
        assert_eq!(playback.next(), Some(0.0));
        assert_eq!(playback.position_frame(), position);
        playback.restart(range(1, 3), true).unwrap();
        for _ in 0..3 {
            assert_eq!(next_at(&mut playback, 1), Some(0.2));
            assert_eq!(next_at(&mut playback, 2), Some(0.3));
        }
        assert!(playback.restart(range(3, 2), false).is_err());
    }

    #[test]
    fn replacing_range_discards_an_older_pending_seek() {
        let prepared = prepared_samples(&[vec![0.1, 0.2, 0.3, 0.4]], "seek-replacement");
        let grid = SourceTimebase::new(48_000, 4).unwrap();
        let time = |frame| grid.time_at_frame(frame, Rounding::Floor).unwrap();
        let mut playback = prepared
            .transport(
                vec![],
                AuditionMode::Original,
                1.0,
                TimeRange {
                    start: time(0),
                    end: time(4),
                },
            )
            .unwrap();
        playback.seek(time(3));
        playback
            .restart(
                TimeRange {
                    start: time(1),
                    end: time(2),
                },
                false,
            )
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            let sample = playback.next().unwrap();
            if sample != 0.0 {
                assert_eq!(sample, 0.2);
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
    }

    #[test]
    fn seek_after_range_replacement_uses_the_new_range_bounds() {
        let prepared = prepared_samples(&[vec![0.1, 0.2, 0.3, 0.4]], "seek-new-bounds");
        let grid = SourceTimebase::new(48_000, 4).unwrap();
        let time = |frame| grid.time_at_frame(frame, Rounding::Floor).unwrap();
        let mut playback = prepared
            .transport(
                vec![],
                AuditionMode::Original,
                1.0,
                TimeRange {
                    start: time(0),
                    end: time(2),
                },
            )
            .unwrap();
        playback
            .restart(
                TimeRange {
                    start: time(2),
                    end: time(4),
                },
                false,
            )
            .unwrap();
        playback.seek(time(3));
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            let sample = playback.next().unwrap();
            if sample != 0.0 {
                assert_eq!(sample, 0.4);
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
    }

    fn prepared_samples(stems: &[Vec<f32>], name: &str) -> PreparedAudio {
        let root = std::env::temp_dir().join(format!("audition-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let paths: Vec<_> = stems
            .iter()
            .enumerate()
            .map(|(track, samples)| {
                let path = root.join(format!("{track}.wav"));
                let mut format = bwavfile::WaveFmt::new_pcm_mono(48_000, 32);
                format.tag = 3;
                let mut writer = bwavfile::WaveWriter::create(&path, format)
                    .unwrap()
                    .audio_frame_writer()
                    .unwrap();
                writer.write_frames(samples).unwrap();
                writer.end().unwrap();
                path
            })
            .collect();
        let prepared =
            PreparedAudio::prepare_for_rate(&paths, 48_000, &AtomicBool::new(false)).unwrap();
        std::fs::remove_dir_all(root).unwrap();
        prepared
    }
    fn next_at(source: &mut AuditionPlayback, frame: usize) -> Option<f32> {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            let sample = source.next();
            if sample.is_none() || source.position_frame() == frame + 1 {
                return sample;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
    }

    #[test]
    fn preparation_reuses_audio_and_rejects_changed_sources_and_cancellation() {
        let directory = std::env::temp_dir().join(format!("audition-cache-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("voice.wav");
        let write = |samples: &[f32]| {
            let writer =
                bwavfile::WaveWriter::create(&path, bwavfile::WaveFmt::new_pcm_mono(48_000, 16))
                    .unwrap();
            let mut frames = writer.audio_frame_writer().unwrap();
            frames.write_frames(samples).unwrap();
            frames.end().unwrap();
        };
        write(&[0.25; 512]);
        let paths = vec![path.clone()];
        let cancelled = AtomicBool::new(false);
        let first = PreparedAudio::prepare(&paths, None, &cancelled).unwrap();
        let preview_sources = source_stamps(&paths).unwrap();
        assert!(first.matches_sources(&preview_sources));
        let second = PreparedAudio::prepare(&paths, Some(first.clone()), &cancelled).unwrap();
        assert!(Arc::ptr_eq(&first.stems, &second.stems));
        let inputs = paths
            .iter()
            .cloned()
            .map(crate::AudioSource::mono)
            .collect::<Vec<_>>();
        let changed_rate = PreparedAudio::prepare_sources_for_rate(
            &inputs,
            Some(second.clone()),
            24_000,
            &cancelled,
        )
        .unwrap();
        assert_eq!(changed_rate.sample_rate(), 24_000);
        assert_eq!(changed_rate.frame_count(), 256);
        let mut preparation = AuditionPreparation::default();
        assert!(preparation.ready_sources(&inputs).is_none());
        preparation.cache = Some(second.clone());
        let ready = preparation.ready_sources(&inputs).unwrap();
        assert!(Arc::ptr_eq(&second.stems, &ready.stems));
        preparation.cache = Some(changed_rate.clone());
        assert!(preparation.ready_sources(&inputs).is_none());
        preparation.cache = Some(second.clone());
        assert!(!Arc::ptr_eq(&second.stems, &changed_rate.stems));
        let rate_cache = PreparedAudio::prepare_sources_for_rate(
            &inputs,
            Some(changed_rate.clone()),
            24_000,
            &cancelled,
        )
        .unwrap();
        assert!(Arc::ptr_eq(&changed_rate.stems, &rate_cache.stems));
        write(&[0.5; 1024]);
        assert!(preparation.ready_sources(&inputs).is_none());
        assert!(!first.is_current(&paths));
        let changed = PreparedAudio::prepare(&paths, Some(second), &cancelled).unwrap();
        assert_eq!(changed.stems[0].identity.frame_count, 1024);
        assert!(!changed.matches_sources(&preview_sources));
        assert!(!Arc::ptr_eq(&first.stems, &changed.stems));
        cancelled.store(true, Ordering::Relaxed);
        assert!(PreparedAudio::prepare(&paths, Some(changed), &cancelled).is_err());
        cancelled.store(false, Ordering::Relaxed);
        std::fs::remove_file(&path).unwrap();
        assert!(PreparedAudio::prepare(&paths, Some(first), &cancelled).is_err());
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn modes_are_complementary_and_monitor_gain_is_mode_neutral() {
        let source = 0.8;
        let gain = 0.25;
        let monitor = 0.5;
        assert_eq!(
            audition_sample(source, gain, 1.0, AuditionMode::Original, monitor),
            0.4
        );
        let processed = audition_sample(source, gain, 1.0, AuditionMode::Processed, monitor);
        let removed = audition_sample(source, gain, 1.0, AuditionMode::Removed, monitor);
        assert_eq!(processed, 0.1);
        assert_eq!(removed, 0.3);
        assert_eq!(processed + removed, 0.4);
    }

    #[test]
    fn mode_and_envelope_changes_preserve_position() {
        let envelopes = vec![GainEnvelope::constant(1024, 0.5)];
        let controls = Arc::new(Controls::new(AuditionMode::Processed, 1.0, 0, envelopes).unwrap());
        let mut source = AuditionSource::prepare_stream(
            prepared_samples(&[vec![1.0; 1024]], "changes"),
            Arc::clone(&controls),
            1024,
        )
        .unwrap();
        assert!((0..CONTROL_BLOCK).all(|frame| next_at(&mut source, frame) == Some(0.5)));
        let position = controls.position.load(Ordering::Relaxed);
        controls.replace_envelopes(vec![GainEnvelope::constant(1024, 0.25)]);
        assert_eq!(controls.position.load(Ordering::Relaxed), position);
        assert!(
            (CONTROL_BLOCK..CONTROL_BLOCK * 2)
                .all(|frame| next_at(&mut source, frame) == Some(0.25))
        );
        let position = controls.position.load(Ordering::Relaxed);
        controls.set_mode(AuditionMode::Removed);
        assert_eq!(controls.position.load(Ordering::Relaxed), position);
        assert_eq!(next_at(&mut source, CONTROL_BLOCK * 2), Some(0.75));
    }

    #[test]
    fn playback_starts_in_the_chosen_mode_solo_and_monitor() {
        let prepared = prepared_samples(&[vec![1.0; 2048], vec![1.0; 2048]], "first-buffer");
        for (mode, expected) in [
            (AuditionMode::Processed, 0.125),
            (AuditionMode::Removed, 0.375),
        ] {
            let envelopes = vec![GainEnvelope::constant(2048, 0.25); 2];
            let controls = Arc::new(Controls::new(mode, 0.5, 0, envelopes).unwrap());
            controls.set_solo(2);
            let source =
                AuditionSource::prepare_stream(prepared.clone(), Arc::clone(&controls), 2048)
                    .unwrap();
            // Before anything is refreshed, so the very first buffer cannot differ.
            assert_eq!(
                (
                    source.source.mode,
                    source.source.solo,
                    source.source.monitor
                ),
                (mode, 2, 0.5)
            );
            let polling = AtomicBool::new(true);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    while polling.load(Ordering::Relaxed) {
                        std::hint::black_box((controls.position_frame(), controls.is_finished()));
                        controls.set_mode(mode);
                    }
                });
                let mut source = source;
                for _ in 0..2048 {
                    let sample = source.next().unwrap();
                    assert!(sample == 0.0 || sample == expected, "{mode:?}: {sample}");
                }
                polling.store(false, Ordering::Relaxed);
            });
        }
    }

    #[test]
    fn monitor_outside_headroom_is_refused_and_distant_tracks_have_no_solo_bit() {
        for gain in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            assert!(Controls::new(AuditionMode::Original, gain, 0, vec![]).is_err());
            let controls = Controls::new(AuditionMode::Original, 0.5, 0, vec![]).unwrap();
            assert!(controls.set_monitor(gain).is_err());
            assert_eq!(controls.monitor.load(Ordering::Relaxed), 0.5_f32.to_bits());
        }
        assert_eq!((solo_bit(0), solo_bit(63)), (1, 1 << 63));
        assert_eq!((solo_bit(64), solo_bit(usize::MAX)), (0, 0));
    }

    #[test]
    fn the_worker_fills_its_blocks_once_then_sleeps_until_playback_needs_more() {
        let prepared = prepared_samples(&[vec![0.5; 4096 * 20]], "idle-worker");
        let duration = prepared.duration();
        let mut playback = prepared
            .playback(vec![], AuditionMode::Original, 1.0, 0, duration)
            .unwrap();
        let controls = Arc::clone(&playback.source.controls);
        let settle = |expected: usize| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while controls.ready.len() != expected {
                assert!(Instant::now() < deadline, "{} ready", controls.ready.len());
                std::thread::yield_now();
            }
        };
        settle(PLAYBACK_BLOCKS);
        assert!(controls.used.is_empty());
        // Playing to the end reuses those blocks: none is ever added or lost.
        for frame in 0..4096 * 20 {
            assert_eq!(next_at(&mut playback, frame), Some(0.5));
        }
        assert_eq!(playback.next(), None);
        assert!(controls.ready.len() + controls.used.len() <= PLAYBACK_BLOCKS);
        playback.seek(0);
        assert_eq!(next_at(&mut playback, 0), Some(0.5));
        settle(PLAYBACK_BLOCKS - 1);
        drop(playback);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !controls.worker_stopped.load(Ordering::Acquire) {
            assert!(
                Instant::now() < deadline,
                "a parked worker ends when dropped"
            );
            std::thread::yield_now();
        }
    }

    #[test]
    fn solo_combinations_update_live_without_seeking_in_all_modes() {
        for mode in [
            AuditionMode::Original,
            AuditionMode::Processed,
            AuditionMode::Removed,
        ] {
            let envelopes = vec![GainEnvelope::constant(2048, 0.25); 3];
            let controls = Arc::new(Controls::new(mode, 0.5, 0, envelopes).unwrap());
            let mut playback = AuditionSource::prepare_stream(
                prepared_samples(
                    &[vec![0.2; 2048], vec![0.4; 2048], vec![0.8; 2048]],
                    &format!("solo-{mode:?}"),
                ),
                Arc::clone(&controls),
                2048,
            )
            .unwrap();
            for (block, (solo, sum)) in [(0, 1.4), (1, 0.2), (5, 1.0), (2, 0.4), (0, 1.4)]
                .into_iter()
                .enumerate()
            {
                let position = controls.position.load(Ordering::Relaxed);
                controls.set_solo(solo);
                assert_eq!(controls.position.load(Ordering::Relaxed), position);
                let expected = audition_sample(sum, 0.25, 1.0, mode, 0.5);
                for frame in block * CONTROL_BLOCK..(block + 1) * CONTROL_BLOCK {
                    assert!((next_at(&mut playback, frame).unwrap() - expected).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn cancelled_and_relinked_preparations_never_deliver_old_results() {
        let mut preparation = AuditionPreparation::default();
        let wait = |preparation: &mut AuditionPreparation| {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut delivered = vec![];
            while preparation.is_busy() {
                if let Some(result) = preparation.poll() {
                    delivered.push(result);
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            delivered
        };
        preparation.request(vec![PathBuf::from("missing-audition-source.wav")]);
        assert!(preparation.is_requested());
        preparation.cancel();
        assert!(preparation.is_busy());
        assert!(!preparation.is_requested());
        assert!(wait(&mut preparation).is_empty());
        preparation.request(vec![]);
        preparation.request(vec![PathBuf::from("missing-relinked-source.wav")]);
        assert!(preparation.is_requested());
        let results = wait(&mut preparation);
        assert_eq!(results.len(), 1);
        assert!(results[0].is_err());
        assert!(!preparation.is_requested());
        preparation.request(vec![]);
        preparation.invalidate();
        assert!(wait(&mut preparation).is_empty());
    }

    #[test]
    fn cancelled_warm_requests_retain_the_shared_pcm() {
        let directory = std::env::temp_dir().join(format!("audition-warm-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("voice.wav");
        let writer =
            bwavfile::WaveWriter::create(&path, bwavfile::WaveFmt::new_pcm_mono(48_000, 16))
                .unwrap();
        let mut frames = writer.audio_frame_writer().unwrap();
        frames.write_frames(&[0.25_f32; 512]).unwrap();
        frames.end().unwrap();
        let mut preparation = AuditionPreparation::default();
        let wait = |preparation: &mut AuditionPreparation| {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while preparation.is_busy() {
                preparation.poll();
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
        };
        preparation.request(vec![path.clone()]);
        wait(&mut preparation);
        let first = Arc::clone(&preparation.cache.as_ref().unwrap().stems);
        preparation.request(vec![path.clone()]);
        preparation.cancel();
        wait(&mut preparation);
        assert!(Arc::ptr_eq(
            &first,
            &preparation.cache.as_ref().unwrap().stems
        ));
        preparation.request(vec![path.clone()]);
        preparation.request(vec![path.clone()]);
        wait(&mut preparation);
        assert!(Arc::ptr_eq(
            &first,
            &preparation.cache.as_ref().unwrap().stems
        ));
        preparation.request(vec![path]);
        preparation.invalidate();
        wait(&mut preparation);
        assert!(preparation.cache.is_none());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn selection_seek_and_monitoring_match_sample_oracle_in_every_mode() {
        let stems = Arc::new(vec![
            (0..1500)
                .map(|i| (i as f32 * 0.13).sin())
                .collect::<Vec<_>>(),
            vec![0.25; 1500],
        ]);
        let envelopes = vec![
            GainEnvelope::constant(1500, 0.25),
            GainEnvelope::constant(1500, 0.5),
        ];
        for mode in [
            AuditionMode::Original,
            AuditionMode::Processed,
            AuditionMode::Removed,
        ] {
            let controls = Arc::new(Controls::new(mode, 0.5, 123, envelopes.clone()).unwrap());
            let mut source = AuditionSource::prepare_stream(
                prepared_samples(&stems, "selection"),
                Arc::clone(&controls),
                1400,
            )
            .unwrap();
            for position in 123..123 + CONTROL_BLOCK {
                let expected = stems
                    .iter()
                    .zip(&envelopes)
                    .map(|(samples, envelope)| {
                        audition_sample(
                            samples[position],
                            envelope.gain_at(position),
                            1.0,
                            mode,
                            0.5,
                        )
                    })
                    .sum::<f32>();
                assert_eq!(next_at(&mut source, position), Some(expected));
            }
            controls.seek(17);
            for position in 17..1400 {
                let expected = stems
                    .iter()
                    .zip(&envelopes)
                    .map(|(samples, envelope)| {
                        audition_sample(
                            samples[position],
                            envelope.gain_at(position),
                            1.0,
                            mode,
                            0.5,
                        )
                    })
                    .sum::<f32>();
                assert_eq!(next_at(&mut source, position), Some(expected));
            }
            assert_eq!(source.next(), None);
            assert_eq!(controls.position.load(Ordering::Relaxed), 1400);
        }
    }
}
#[test]
fn native_96khz_audition_requires_the_source_time_adapter() {
    let source =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import/mono96000.wav");
    assert!(PreparedAudio::prepare(&[source], None, &AtomicBool::new(false)).is_ok());
}
