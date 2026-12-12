//! Delivery encoding and layout choices, and whether a session fits them.
use crate::{Project, RenderBlocker};
use bwavfile::{Bext, CommonFormat, WaveFmt, WaveWriter};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportEncoding {
    #[default]
    PreserveSource,
    Pcm24,
    Float32,
}

impl std::fmt::Display for ExportEncoding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::PreserveSource => "Preserve source encoding",
            Self::Pcm24 => "24-bit PCM",
            Self::Float32 => "32-bit float",
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportLayout {
    #[default]
    SeparateMono,
    Multichannel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExportSettings {
    pub layout: ExportLayout,
    pub encoding: ExportEncoding,
}

pub(super) fn source_format(
    source: &crate::SourceIdentity,
) -> Result<(WaveFmt, Option<Bext>), RenderBlocker> {
    let mut format = WaveFmt::new_pcm_mono(source.metadata.grid.sample_rate, 32);
    format.tag = 3;
    let mut reader = match crate::audio_io::open_wave(&source.path) {
        Ok(reader) => reader,
        Err(bwavfile::Error::IOError(error)) => return Err(error.into()),
        Err(_) => return Ok((format, None)),
    };
    let native = reader
        .format()
        .map_err(|e| crate::audio_io::wav_error("read source encoding", &source.path, e))?;
    format = WaveFmt::new_pcm_mono(native.sample_rate, native.bits_per_sample);
    if native.common_format() == CommonFormat::IeeeFloatPCM {
        format.tag = 3;
        if native.bits_per_sample == 64 {
            format = WaveFmt::new_pcm_mono(native.sample_rate, 32);
            format.tag = 3;
        }
    }
    Ok((
        format,
        reader
            .broadcast_extension()
            .map_err(|e| crate::audio_io::wav_error("read source timing", &source.path, e))?,
    ))
}

impl ExportEncoding {
    pub(crate) fn format(self, source: WaveFmt) -> WaveFmt {
        match self {
            Self::PreserveSource => source,
            Self::Pcm24 => WaveFmt::new_pcm_mono(source.sample_rate, 24),
            Self::Float32 => {
                let mut format = WaveFmt::new_pcm_mono(source.sample_rate, 32);
                format.tag = 3;
                format
            }
        }
    }
}

impl ExportSettings {
    pub fn validate_layout(&self, project: &Project) -> Result<(), RenderBlocker> {
        if project.sources.is_empty() {
            return Err(RenderBlocker("Import tracks before exporting.".into()));
        }
        if self.layout == ExportLayout::SeparateMono {
            for source in &project.sources {
                let (format, bext) = source_format(source)?;
                check_riff_size(
                    source.metadata.grid.frame_count,
                    self.encoding.format(format),
                    bext.as_ref(),
                )?;
            }
            return Ok(());
        }
        let first = &project.sources[0];
        let (format, bext) = source_format(first)?;
        let format = self.encoding.format(format);
        for source in &project.sources[1..] {
            if source.metadata.grid.sample_rate != first.metadata.grid.sample_rate {
                return Err(RenderBlocker("Multichannel WAV requires matching sample rates. Use separate native-rate WAVs.".into()));
            }
            if source.metadata.grid != first.metadata.grid
                || source.metadata.timing_origin != first.metadata.timing_origin
            {
                return Err(RenderBlocker("Multichannel WAV requires matching frame counts and timing. Use separate WAVs.".into()));
            }
            let (other_format, other_bext) = source_format(source)?;
            let other_format = self.encoding.format(other_format);
            if other_format.common_format() != format.common_format()
                || other_format.bits_per_sample != format.bits_per_sample
            {
                return Err(RenderBlocker("Source encodings differ. Choose 24-bit PCM or 32-bit float for multichannel WAV.".into()));
            }
            if !same_bext(other_bext.as_ref(), bext.as_ref()) {
                return Err(RenderBlocker("Broadcast WAV metadata conflicts. Use separate WAVs to preserve each source's metadata.".into()));
            }
        }
        let mut combined = format;
        combined.block_alignment = combined
            .block_alignment
            .checked_mul(
                u16::try_from(project.sources.len())
                    .map_err(|_| RenderBlocker("Too many channels.".into()))?,
            )
            .ok_or_else(|| RenderBlocker("WAV size overflow.".into()))?;
        check_riff_size(first.metadata.grid.frame_count, combined, bext.as_ref())?;
        Ok(())
    }

    pub fn estimated_audio_bytes(&self, project: &Project) -> Result<u64, RenderBlocker> {
        project.sources.iter().try_fold(0_u64, |total, source| {
            let format = self.encoding.format(source_format(source)?.0);
            source
                .metadata
                .grid
                .frame_count
                .checked_mul(u64::from(format.bits_per_sample / 8))
                .and_then(|bytes| total.checked_add(bytes))
                .ok_or_else(|| RenderBlocker("WAV output size overflow.".into()))
        })
    }
}

fn same_bext(a: Option<&Bext>, b: Option<&Bext>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.description == b.description
                && a.originator == b.originator
                && a.originator_reference == b.originator_reference
                && a.origination_date == b.origination_date
                && a.origination_time == b.origination_time
                && a.time_reference == b.time_reference
                && a.version == b.version
                && a.umid == b.umid
                && a.loudness_value == b.loudness_value
                && a.loudness_range == b.loudness_range
                && a.max_true_peak_level == b.max_true_peak_level
                && a.max_momentary_loudness == b.max_momentary_loudness
                && a.max_short_term_loudness == b.max_short_term_loudness
                && a.coding_history == b.coding_history
        }
        _ => false,
    }
}

pub(crate) fn check_riff_size(
    frames: u64,
    format: WaveFmt,
    bext: Option<&Bext>,
) -> Result<(), RenderBlocker> {
    // Count the writer's JUNK reservation, format and BEXT chunks, including padding.
    let mut header = std::io::Cursor::new(Vec::new());
    {
        let mut writer = WaveWriter::new(&mut header, format)?;
        if let Some(bext) = bext {
            writer.write_broadcast_metadata(bext)?;
        }
        writer.audio_frame_writer()?.end()?;
    }
    if frames
        .checked_mul(u64::from(format.block_alignment))
        .and_then(|v| v.checked_add(v % 2))
        .and_then(|v| v.checked_add(header.get_ref().len() as u64 - 8))
        .is_none_or(|payload| !fits_riff(payload))
    {
        return Err(RenderBlocker(
            "WAV exceeds the supported 32-bit RIFF size. Use separate WAVs or a shorter recording."
                .into(),
        ));
    }
    Ok(())
}

/// The 32-bit RIFF payload limit, shared by planning, staging and encoding.
pub(super) fn fits_riff(payload: u64) -> bool {
    payload < u64::from(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riff_limit_is_the_same_for_a_planned_and_a_measured_file() {
        assert!(fits_riff(u64::from(u32::MAX) - 1));
        assert!(!fits_riff(u64::from(u32::MAX)));
        let format = WaveFmt::new_pcm_mono(48_000, 32);
        let limit = u64::from(u32::MAX) / 4;
        // The writer pads its header so that audio starts on a page boundary.
        assert!(check_riff_size(limit - 16 * 1024, format, None).is_ok());
        assert!(check_riff_size(limit, format, None).is_err());
    }
}
