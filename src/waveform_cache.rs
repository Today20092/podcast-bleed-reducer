//! Rebuildable peak levels for drawing long recordings at any zoom.
use crate::{
    RenderBlocker,
    storage::{SourceStamp, atomic_save, sha256_digest},
    timebase::{Rounding, SourceTimebase, TimePosition},
    timeline::TimelineViewport,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const BASE_BUCKET: usize = 256;
/// Leads every cache file; the last byte is the layout version.
const WAVEFORM_CACHE_MAGIC: &[u8; 8] = b"CSPEAKS\x04";
const DIGEST_BYTES: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct WaveformCache {
    pub sample_count: usize,
    pub sample_rate: u32,
    levels: Vec<WaveformLevel>,
    /// Base buckets already refined from decoded audio.
    refined: usize,
}

/// Sample extremes over one drawn span of a recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisiblePeak {
    pub start: TimePosition,
    pub end: TimePosition,
    pub min: f32,
    pub max: f32,
}

#[derive(Clone, Debug, PartialEq)]
struct WaveformLevel {
    samples_per_bucket: usize,
    peaks: Vec<(f32, f32)>,
}

pub struct WaveformBuilder {
    peaks: Vec<(f32, f32)>,
    current: (f32, f32),
    used: usize,
    sample_count: usize,
}

impl Default for WaveformBuilder {
    fn default() -> Self {
        Self {
            peaks: Vec::new(),
            current: (f32::INFINITY, f32::NEG_INFINITY),
            used: 0,
            sample_count: 0,
        }
    }
}

impl WaveformBuilder {
    pub fn push(&mut self, samples: &[f32]) {
        self.sample_count += samples.len();
        for &sample in samples {
            self.current.0 = self.current.0.min(sample);
            self.current.1 = self.current.1.max(sample);
            self.used += 1;
            if self.used == BASE_BUCKET {
                self.peaks.push(self.current);
                self.current = (f32::INFINITY, f32::NEG_INFINITY);
                self.used = 0;
            }
        }
    }

    pub fn refine_preview(&self, preview: &mut WaveformCache) {
        preview.refine_prefix(&self.peaks);
    }

    pub fn finish(mut self, sample_rate: u32) -> WaveformCache {
        if self.used != 0 {
            self.peaks.push(self.current);
        }
        WaveformCache::from_peaks(self.peaks, self.sample_count, sample_rate)
    }
}

/// Identifies the audio behind the base peaks that follow it in a cache file.
#[derive(Deserialize, PartialEq, Serialize)]
struct CacheHeader<'a> {
    fingerprint: std::borrow::Cow<'a, str>,
    decoder_recipe: std::borrow::Cow<'a, str>,
    source: crate::SourceMetadata,
}

impl WaveformCache {
    fn refine_prefix(&mut self, detailed: &[(f32, f32)]) {
        let level = &mut self.levels[0];
        let complete = detailed.len() * BASE_BUCKET / level.samples_per_bucket;
        let complete = complete.min(level.peaks.len());
        for (index, peak) in level
            .peaks
            .iter_mut()
            .enumerate()
            .take(complete)
            .skip(self.refined)
        {
            let first = index * level.samples_per_bucket / BASE_BUCKET;
            let last = ((index + 1) * level.samples_per_bucket)
                .div_ceil(BASE_BUCKET)
                .min(detailed.len());
            *peak = detailed[first..last].iter().fold(
                (f32::INFINITY, f32::NEG_INFINITY),
                |(min, max), &(low, high)| (min.min(low), max.max(high)),
            );
        }
        self.refined = self.refined.max(complete);
    }
    pub fn skeleton(metadata: crate::SourceMetadata) -> Self {
        Self {
            sample_count: metadata.grid.frame_count as usize,
            sample_rate: metadata.grid.sample_rate,
            levels: vec![WaveformLevel {
                samples_per_bucket: BASE_BUCKET,
                peaks: vec![],
            }],
            refined: 0,
        }
    }

    pub fn coarse(peaks: Vec<(f32, f32)>, metadata: crate::SourceMetadata, bucket: usize) -> Self {
        Self {
            sample_count: metadata.grid.frame_count as usize,
            sample_rate: metadata.grid.sample_rate,
            levels: vec![WaveformLevel {
                samples_per_bucket: bucket,
                peaks,
            }],
            refined: 0,
        }
    }
    #[cfg(test)]
    pub(crate) fn from_samples(samples: &[f32], sample_rate: u32) -> Self {
        let mut builder = WaveformBuilder::default();
        builder.push(samples);
        builder.finish(sample_rate)
    }

    fn from_peaks(peaks: Vec<(f32, f32)>, sample_count: usize, sample_rate: u32) -> Self {
        let mut samples_per_bucket = BASE_BUCKET;
        let mut levels = vec![WaveformLevel {
            samples_per_bucket,
            peaks,
        }];
        while let Some(finer) = levels.last().filter(|level| level.peaks.len() > 1) {
            let peaks = finer
                .peaks
                .chunks(2)
                .map(|pair| {
                    pair.iter()
                        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), peak| {
                            (min.min(peak.0), max.max(peak.1))
                        })
                })
                .collect();
            samples_per_bucket *= 2;
            levels.push(WaveformLevel {
                samples_per_bucket,
                peaks,
            });
        }
        Self {
            sample_count,
            sample_rate,
            levels,
            refined: 0,
        }
    }

    pub fn duration(&self) -> TimePosition {
        self.time_at_frame(self.sample_count)
    }

    fn time_at_frame(&self, frame: usize) -> TimePosition {
        self.grid()
            .time_at_frame(frame.min(self.sample_count) as u64, Rounding::Ceil)
            .expect("validated waveform time")
    }

    fn grid(&self) -> SourceTimebase {
        SourceTimebase::new(self.sample_rate.max(1), self.sample_count as u64)
            .expect("validated waveform grid")
    }

    fn frame_at_time(&self, time: TimePosition, rounding: Rounding) -> usize {
        self.grid()
            .frame_at_time(time.min(self.duration()), rounding)
            .expect("bounded waveform time") as usize
    }

    fn level(&self, samples_per_pixel: usize) -> &WaveformLevel {
        self.levels
            .iter()
            .rev()
            .find(|level| level.samples_per_bucket <= samples_per_pixel.max(BASE_BUCKET))
            .unwrap_or(&self.levels[0])
    }

    /// Bounded min/max columns for the visible range, coarse enough for `width`.
    pub fn visible_peaks(&self, viewport: &TimelineViewport, width: f32) -> Vec<VisiblePeak> {
        let (level, visible) = self.visible_level(viewport, width);
        visible
            .map(|index| {
                let sample = index * level.samples_per_bucket;
                let (min, max) = level.peaks[index];
                VisiblePeak {
                    start: self.time_at_frame(sample),
                    end: self.time_at_frame(
                        sample
                            .saturating_add(level.samples_per_bucket)
                            .min(self.sample_count),
                    ),
                    min,
                    max,
                }
            })
            .collect()
    }

    fn visible_level(
        &self,
        viewport: &TimelineViewport,
        width: f32,
    ) -> (&WaveformLevel, std::ops::Range<usize>) {
        let start = self.frame_at_time(viewport.start().max(0.0) as u64, Rounding::Floor);
        let end = self.frame_at_time(
            (viewport.start() + viewport.visible_samples()).ceil() as u64,
            Rounding::Ceil,
        );
        let target = ((end - start) as f64 / width.max(1.0) as f64).ceil() as usize;
        let level = self.level(target);
        let first = (start / level.samples_per_bucket).min(level.peaks.len());
        let last = end
            .div_ceil(level.samples_per_bucket)
            .min(level.peaks.len());
        (level, first..last)
    }
}

/// `None` leaves waveforms usable but uncached.
fn shared_cache_root() -> Option<PathBuf> {
    Some(crate::storage::root().ok()?.join("waveforms-v3"))
}

pub fn import_cache(fingerprint: &str, source: crate::SourceMetadata) -> Option<WaveformCache> {
    read_cache(&shared_cache_root()?, fingerprint, source)
}

pub fn save_import_cache(
    fingerprint: &str,
    source: crate::SourceMetadata,
    waveform: &WaveformCache,
) {
    if let Some(root) = shared_cache_root() {
        write_cache(&root, fingerprint, source, waveform);
    }
}

fn cache_header(fingerprint: &str, source: crate::SourceMetadata) -> CacheHeader<'_> {
    CacheHeader {
        fingerprint: fingerprint.into(),
        decoder_recipe: crate::analysis_audio::AUDIO_DECODER_RECIPE.into(),
        source,
    }
}

fn read_cache(
    root: &Path,
    fingerprint: &str,
    source: crate::SourceMetadata,
) -> Option<WaveformCache> {
    let bytes = fs::read(root.join(format!("{fingerprint}.peaks"))).ok()?;
    let (body, digest) = bytes.split_last_chunk::<DIGEST_BYTES>()?;
    if sha256_digest(body) != *digest {
        return None;
    }
    let (header_length, body) = body
        .strip_prefix(WAVEFORM_CACHE_MAGIC)?
        .split_first_chunk::<4>()?;
    let (header, peaks) = body.split_at_checked(u32::from_le_bytes(*header_length) as usize)?;
    let header: CacheHeader = serde_json::from_slice(header).ok()?;
    let (peaks, remainder) = peaks.as_chunks::<8>();
    let sample_count = usize::try_from(source.grid.frame_count).ok()?;
    if header != cache_header(fingerprint, source)
        || !remainder.is_empty()
        || peaks.len() != sample_count.div_ceil(BASE_BUCKET)
    {
        return None;
    }
    let peaks = peaks
        .iter()
        .map(|pair| {
            let [a, b, c, d, e, f, g, h] = *pair;
            let (min, max) = (
                f32::from_le_bytes([a, b, c, d]),
                f32::from_le_bytes([e, f, g, h]),
            );
            (min.is_finite() && max.is_finite() && min <= max).then_some((min, max))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(WaveformCache::from_peaks(
        peaks,
        sample_count,
        source.grid.sample_rate,
    ))
}

/// Stores the base peaks; coarser levels are cheaper to rebuild than to read.
/// Waveforms remain usable when the rebuildable cache cannot be saved.
fn write_cache(
    root: &Path,
    fingerprint: &str,
    source: crate::SourceMetadata,
    waveform: &WaveformCache,
) {
    let Ok(header) = serde_json::to_vec(&cache_header(fingerprint, source)) else {
        return;
    };
    let peaks = &waveform.levels[0].peaks;
    let mut bytes = Vec::with_capacity(
        WAVEFORM_CACHE_MAGIC.len() + 4 + header.len() + peaks.len() * 8 + DIGEST_BYTES,
    );
    bytes.extend_from_slice(WAVEFORM_CACHE_MAGIC);
    bytes.extend_from_slice(&(header.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&header);
    for (min, max) in peaks {
        bytes.extend_from_slice(&min.to_le_bytes());
        bytes.extend_from_slice(&max.to_le_bytes());
    }
    let digest = sha256_digest(&bytes);
    bytes.extend_from_slice(&digest);
    if fs::create_dir_all(root).is_ok()
        && atomic_save(&root.join(format!("{fingerprint}.peaks")), &bytes).is_ok()
    {
        // Versions up to 3 stored the same waveform as JSON, about four times larger.
        let _ = fs::remove_file(root.join(format!("{fingerprint}.json")));
    }
}

#[cfg(test)]
pub fn load_or_build(
    project_path: &Path,
    sources: &[PathBuf],
) -> Result<Vec<WaveformCache>, RenderBlocker> {
    load_or_build_progress(project_path, sources, |_, _| {})
}

#[cfg(test)]
pub fn load_or_build_progress(
    _project_path: &Path,
    sources: &[PathBuf],
    ready: impl FnMut(usize, &WaveformCache),
) -> Result<Vec<WaveformCache>, RenderBlocker> {
    load_source_waveforms(
        &sources
            .iter()
            .cloned()
            .map(crate::AudioSource::mono)
            .collect::<Vec<_>>(),
        ready,
    )
}

pub fn load_source_waveforms(
    sources: &[crate::AudioSource],
    ready: impl FnMut(usize, &WaveformCache),
) -> Result<Vec<WaveformCache>, RenderBlocker> {
    load_source_waveforms_in(shared_cache_root().as_deref(), sources, ready)
}

#[cfg(test)]
fn load_or_build_progress_in(
    cache_root: &Path,
    sources: &[PathBuf],
    ready: impl FnMut(usize, &WaveformCache),
) -> Result<Vec<WaveformCache>, RenderBlocker> {
    load_source_waveforms_in(
        Some(cache_root),
        &sources
            .iter()
            .cloned()
            .map(crate::AudioSource::mono)
            .collect::<Vec<_>>(),
        ready,
    )
}

fn load_source_waveforms_in(
    cache_root: Option<&Path>,
    sources: &[crate::AudioSource],
    mut ready: impl FnMut(usize, &WaveformCache),
) -> Result<Vec<WaveformCache>, RenderBlocker> {
    let stamps = sources
        .iter()
        .map(SourceStamp::read_source)
        .collect::<Result<Vec<_>, _>>()?;
    let fingerprints = crate::AudioSource::fingerprints(sources, None);
    let waveforms = sources
        .iter()
        .zip(fingerprints)
        .enumerate()
        .map(|(index, (path, fingerprint))| {
            let fingerprint = fingerprint?;
            let source = path.metadata(None)?;
            if source.channels != 1 {
                return Err(RenderBlocker("Waveforms require a mono source.".into()));
            }
            if let Some(waveform) =
                cache_root.and_then(|root| read_cache(root, &fingerprint, source))
            {
                ready(index, &waveform);
                return Ok(waveform);
            }
            let mut builder = WaveformBuilder::default();
            let decoded = crate::audio_io::decode_source_chunks(path, None, |_, samples| {
                builder.push(samples);
                Ok(())
            })?;
            let waveform = builder.finish(decoded.metadata.grid.sample_rate);
            if decoded.metadata != source || SourceStamp::read_source(path)? != stamps[index] {
                return Err(RenderBlocker(
                    "Source changed while loading waveforms; import again.".into(),
                ));
            }
            if let Some(root) = cache_root {
                write_cache(root, &fingerprint, source, &waveform);
            }
            ready(index, &waveform);
            Ok(waveform)
        })
        .collect::<Result<Vec<_>, RenderBlocker>>()?;
    let finished_stamps = sources
        .iter()
        .map(SourceStamp::read_source)
        .collect::<Result<Vec<_>, _>>()?;
    if finished_stamps != stamps {
        return Err(RenderBlocker(
            "Source changed while loading waveforms; import again.".into(),
        ));
    }
    Ok(waveforms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bwavfile::{WaveFmt, WaveWriter};

    #[test]
    fn empty_and_zero_rate_recordings_have_no_peaks_to_draw() {
        for rate in [0, 48_000] {
            let cache = WaveformCache::from_samples(&[], rate);
            assert_eq!(cache.duration(), 0);
            assert!(
                cache
                    .visible_peaks(&TimelineViewport::new(0), 800.0)
                    .is_empty()
            );
        }
    }

    #[test]
    fn channel_peaks_and_persisted_cache_do_not_alias_shared_file_paths() {
        let root = crate::audio_io::multichannel_tests::root();
        let path = root.join("poly.wav");
        crate::audio_io::multichannel_tests::write_poly(&path, 3, 32, 30_001);
        let mut inputs = crate::wav_channel_sources(&path).unwrap();
        let cache = root.join("peaks");
        let waveforms = load_source_waveforms_in(Some(&cache), &inputs, |_, _| {}).unwrap();
        for (waveform, value) in waveforms.iter().zip([0.25, -0.5, 0.75]) {
            assert_eq!(waveform.sample_count, 30_001);
            assert!(
                waveform.levels[0]
                    .peaks
                    .iter()
                    .all(|peak| *peak == (value, value))
            );
        }
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 3);
        inputs.reverse();
        let cached = load_source_waveforms_in(Some(&cache), &inputs, |_, _| {}).unwrap();
        assert_eq!(cached[0].levels[0].peaks, waveforms[2].levels[0].peaks);
        assert_eq!(cached[2].levels[0].peaks, waveforms[0].levels[0].peaks);
        fs::remove_dir_all(root).unwrap();
    }

    fn wav(path: &Path, samples: &[f32]) {
        let writer = WaveWriter::create(path, WaveFmt::new_pcm_mono(48_000, 16)).unwrap();
        let mut frames = writer.audio_frame_writer().unwrap();
        frames.write_frames(samples).unwrap();
        frames.end().unwrap();
    }

    #[test]
    fn streaming_waveform_preserves_chunk_boundaries_and_only_refines_complete_buckets() {
        let mut samples = vec![2.0; 256];
        samples[255] = 3.0;
        samples.extend(vec![-2.0; 256]);
        samples[511] = -3.0;
        samples.extend([4.0; 3]);
        let mut builder = WaveformBuilder::default();
        let mut preview = WaveformCache::from_peaks(vec![(0.0, 0.0); 3], 515, 48_000);
        let mut start = 0;
        for end in [255, 256, 257, 511, 515] {
            builder.push(&samples[start..end]);
            builder.refine_preview(&mut preview);
            assert_eq!(
                preview.levels[0].peaks[0],
                if end < 256 { (0.0, 0.0) } else { (2.0, 3.0) }
            );
            assert_eq!(
                preview.levels[0].peaks[1],
                if end < 512 { (0.0, 0.0) } else { (-3.0, -2.0) }
            );
            assert_eq!(preview.levels[0].peaks[2], (0.0, 0.0));
            start = end;
        }
        let cache = builder.finish(48_000);
        assert_eq!(cache.sample_count, 515);
        assert_eq!(cache.sample_rate, 48_000);
        assert_eq!(
            cache.levels[0].peaks,
            [(2.0, 3.0), (-3.0, -2.0), (4.0, 4.0)]
        );
    }

    #[test]
    fn streaming_waveform_finishes_empty_and_exact_buckets_without_an_extra_tail() {
        for count in [0, 256, 512] {
            let mut builder = WaveformBuilder::default();
            builder.push(&[]);
            builder.push(&vec![0.25; count]);
            let cache = builder.finish(44_100);
            assert_eq!(cache.sample_count, count);
            assert_eq!(cache.sample_rate, 44_100);
            assert_eq!(cache.levels[0].peaks, vec![(0.25, 0.25); count / 256]);
            assert_eq!(
                cache.levels.last().unwrap().peaks,
                if count == 0 {
                    vec![]
                } else {
                    vec![(0.25, 0.25)]
                }
            );
        }
    }

    #[test]
    fn cache_preserves_peaks_at_close_and_full_session_levels() {
        let mut samples = vec![0.0; BASE_BUCKET * 8];
        samples[20] = -0.75;
        samples[21] = 0.9;
        let cache = WaveformCache::from_samples(&samples, 48_000);
        assert_eq!(cache.level(BASE_BUCKET).peaks[0], (-0.75, 0.9));
        let full = cache.level(samples.len());
        assert_eq!(full.peaks, vec![(-0.75, 0.9)]);
    }

    #[test]
    fn every_level_preserves_peaks_outside_full_scale() {
        for peak in [(1.5, 2.0), (-2.0, -1.5)] {
            let cache = WaveformCache::from_peaks(vec![peak; 5], BASE_BUCKET * 5, 48_000);
            assert_eq!(cache.levels.len(), 4);
            assert!(
                cache
                    .levels
                    .iter()
                    .all(|level| level.peaks.iter().all(|&found| found == peak))
            );
        }
    }

    #[test]
    fn two_hour_visible_peak_drawing_work_is_bounded_at_mixed_native_rates() {
        let mut elapsed = std::time::Duration::ZERO;
        for rate in [44_100, 48_000, 96_000] {
            let samples = rate as usize * 7200;
            let cache = WaveformCache::from_peaks(
                vec![(-0.2, 0.4); samples.div_ceil(BASE_BUCKET)],
                samples,
                rate,
            );
            let mut viewport = TimelineViewport::new(cache.duration());
            let start = std::time::Instant::now();
            for _ in 0..100 {
                let (level, range) = cache.visible_level(&viewport, 1000.0);
                assert!(range.len() <= 2002);
                let peak = level.peaks[range]
                    .iter()
                    .fold((0.0_f32, 0.0_f32), |(lo, hi), &(min, max)| {
                        (lo.min(min), hi.max(max))
                    });
                assert_eq!(peak, (-0.2, 0.4));
                viewport.zoom_at(500.0, 1000.0, 1.0);
                viewport.pan_by_pixels(-30.0, 1000.0);
            }
            elapsed += start.elapsed();
        }
        eprintln!(
            "300 two-hour mixed-rate production visible peak queries/navigation: {elapsed:?}"
        );
    }

    #[test]
    fn waveform_cache_is_shared_across_project_names_and_track_order() {
        let root =
            std::env::temp_dir().join(format!("cleanslate-shared-waveform-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let first = root.join("first.wav");
        let second = root.join("second.wav");
        wav(&first, &[0.0, 0.8, -0.6, 0.0]);
        wav(&second, &[0.0, 0.2]);
        let project = root.join("first-project.cleanslate");
        let waveforms = load_or_build(&project, &[first.clone(), second.clone()]).unwrap();
        assert!(
            !project.with_extension("waveforms.json").exists(),
            "Project names must not create duplicate waveform sidecars"
        );
        let reordered =
            load_or_build(&root.join("second-project.cleanslate"), &[second, first]).unwrap();
        assert_eq!(waveforms[0].sample_count, reordered[1].sample_count);
        assert_eq!(waveforms[1].sample_count, reordered[0].sample_count);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn persisted_cache_reloads_and_invalidates_with_its_source() {
        let root = std::env::temp_dir().join(format!("cleanslate-waveform-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let source = root.join("voice.wav");
        let cache_root = root.join("cache");
        wav(&source, &[0.0, 0.8, -0.6, 0.0]);
        let first =
            load_or_build_progress_in(&cache_root, std::slice::from_ref(&source), |_, _| {})
                .unwrap();
        let cache_path = fs::read_dir(&cache_root)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let saved = fs::metadata(&cache_path).unwrap().modified().unwrap();
        assert_eq!(
            load_or_build_progress_in(&cache_root, std::slice::from_ref(&source), |_, _| {})
                .unwrap()[0]
                .sample_count,
            4
        );
        assert_eq!(
            fs::metadata(&cache_path).unwrap().modified().unwrap(),
            saved,
            "Warm reuse must not rebuild/rewrite the waveform"
        );
        let moved = root.join("moved.wav");
        fs::copy(&source, &moved).unwrap();
        let moved_cache = load_or_build_progress_in(&cache_root, &[moved], |_, _| {}).unwrap();
        assert_eq!(
            moved_cache[0].level(BASE_BUCKET).peaks,
            first[0].level(BASE_BUCKET).peaks
        );
        assert_eq!(
            fs::read_dir(&cache_root).unwrap().count(),
            1,
            "Identical moved audio shares one cache entry"
        );
        let valid = fs::read(&cache_path).unwrap();
        let mut obsolete = valid.clone();
        obsolete[7] = 99;
        let mut corrupt = valid.clone();
        let peak = valid.len() - DIGEST_BYTES - 1;
        corrupt[peak] ^= 0x40;
        for damaged in [&obsolete[..], &corrupt, &valid[..valid.len() - 1], b"{}"] {
            fs::write(&cache_path, damaged).unwrap();
            let legacy = cache_path.with_extension("json");
            fs::write(&legacy, b"{\"version\":3}").unwrap();
            let rebuilt =
                load_or_build_progress_in(&cache_root, std::slice::from_ref(&source), |_, _| {})
                    .unwrap();
            assert_eq!(rebuilt[0].levels[0].peaks, first[0].levels[0].peaks);
            assert_eq!(fs::read(&cache_path).unwrap(), valid);
            assert!(
                !legacy.exists(),
                "A rebuilt entry replaces its JSON version"
            );
        }
        fs::remove_file(&source).unwrap();
        wav(&source, &[0.0, 0.2]);
        let changed =
            load_or_build_progress_in(&cache_root, std::slice::from_ref(&source), |_, _| {})
                .unwrap();
        assert_eq!(first[0].sample_count, 4);
        assert_eq!(changed[0].sample_count, 2);
        assert_eq!(fs::read_dir(&cache_root).unwrap().count(), 2);
        let unavailable_cache = root.join("cache-is-a-file");
        fs::write(&unavailable_cache, b"unwritable cache directory").unwrap();
        assert_eq!(
            load_or_build_progress_in(&unavailable_cache, &[source], |_, _| {}).unwrap()[0]
                .sample_count,
            2
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "visual evidence uses the local canonical reference session"]
    fn canonical_reference_waveforms_are_detailed_and_aligned() {
        let sources = [
            PathBuf::from(r"C:\Users\User\Downloads\00005603_A01.wav"),
            PathBuf::from(r"C:\Users\User\Downloads\00005603_A02.wav"),
            PathBuf::from(r"C:\Users\User\Downloads\00005603_A03.wav"),
        ];
        assert!(sources.iter().all(|path| path.is_file()));
        let root = std::env::temp_dir().join("cleanslate-canonical-waveform-evidence");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let caches = load_or_build(&root.join("session.cleanslate"), &sources).unwrap();
        assert_eq!(caches.len(), sources.len());
        assert!(
            caches
                .iter()
                .all(|cache| cache.sample_count == caches[0].sample_count)
        );
        assert!(caches.iter().all(|cache| {
            cache
                .level(BASE_BUCKET)
                .peaks
                .iter()
                .any(|(min, max)| *min < 0.0 && *max > 0.0)
        }));
        fs::remove_dir_all(root).unwrap();
    }
}
