//! Read-only, bounded host-side decode for the owner's 48 kHz float mono WAV.
use bwavfile::{AudioFrameReader, CommonFormat, WaveReader};
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};

pub struct WavInput<R: Read + Seek = BufReader<File>> {
    reader: AudioFrameReader<R>,
    pub frames: u64,
    pub position: u64,
}
impl WavInput {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file =
            File::open(path).map_err(|e| format!("Cannot open preview WAV read-only: {e}"))?;
        Self::from_reader(BufReader::new(file))
    }
}
impl<R: Read + Seek> WavInput<R> {
    fn from_reader(mut source: R) -> Result<Self, String> {
        let declared_frames =
            riff_frames(&mut source).map_err(|e| format!("Invalid preview WAV data: {e}"))?;
        source.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut reader =
            WaveReader::new(source).map_err(|e| format!("Invalid preview WAV: {e}"))?;
        let format = reader
            .format()
            .map_err(|e| format!("Invalid WAV format: {e}"))?;
        if format.sample_rate != 48_000
            || format.channel_count != 1
            || format.bits_per_sample != 32
            || format.block_alignment != 4
            || format.bytes_per_second != 192_000
            || format.common_format() != CommonFormat::IeeeFloatPCM
        {
            return Err("Preview WAV must be 48 kHz, 32-bit IEEE float, mono; no resampling or format substitution is performed".into());
        }
        let frames = reader
            .frame_length()
            .map_err(|e| format!("Invalid WAV data: {e}"))?;
        if frames == 0 {
            return Err("Preview WAV contains no audio frames".into());
        }
        if frames != declared_frames {
            return Err("WAV decoder and declared data frame counts disagree".into());
        }
        let reader = reader
            .audio_frame_reader()
            .map_err(|e| format!("Cannot read WAV frames: {e}"))?;
        Ok(Self {
            reader,
            frames,
            position: 0,
        })
    }
    pub fn read_block(&mut self, buffer: &mut [f32]) -> Result<usize, String> {
        let expected = (self.frames - self.position).min(buffer.len() as u64) as usize;
        let read = self
            .reader
            .read_frames(&mut buffer[..expected])
            .map_err(|e| format!("Preview WAV is truncated or unreadable: {e}"))?
            as usize;
        if read != expected || buffer[..read].iter().any(|value| !value.is_finite()) {
            return Err("Preview WAV contains incomplete or nonfinite audio samples".into());
        }
        self.position += read as u64;
        Ok(read)
    }
    pub fn restart(&mut self) -> Result<(), String> {
        self.reader
            .locate(0)
            .map_err(|e| format!("Cannot restart preview WAV: {e}"))?;
        self.position = 0;
        Ok(())
    }
}

// bwavfile floors partial data frames; validate RIFF extents before using its decoder.
fn riff_frames<R: Read + Seek>(source: &mut R) -> Result<u64, String> {
    let bytes = source.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    source.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut header = [0_u8; 12];
    source.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" {
        return Err("Expected a RIFF/WAVE file".into());
    }
    let end = u32::from_le_bytes(header[4..8].try_into().unwrap()) as u64 + 8;
    if end > bytes || end < 12 {
        return Err("Truncated or invalid RIFF length".into());
    }
    let mut position = 12_u64;
    while position < end {
        if end - position < 8 {
            return Err("Incomplete RIFF chunk header".into());
        }
        source
            .seek(SeekFrom::Start(position))
            .map_err(|e| e.to_string())?;
        let mut chunk = [0_u8; 8];
        source.read_exact(&mut chunk).map_err(|e| e.to_string())?;
        let size = u32::from_le_bytes(chunk[4..8].try_into().unwrap()) as u64;
        let next = position + 8 + size + size % 2;
        if next > end {
            return Err("Truncated RIFF chunk".into());
        }
        if &chunk[..4] == b"data" {
            if size % 4 != 0 {
                return Err("Data chunk ends with a partial 32-bit sample".into());
            }
            return Ok(size / 4);
        }
        position = next;
    }
    Err("WAV has no data chunk".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
        let data = samples.len() as u32 * 4;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((36 + data).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16_u32.to_le_bytes());
        bytes.extend(3_u16.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * 4).to_le_bytes());
        bytes.extend(4_u16.to_le_bytes());
        bytes.extend(32_u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(data.to_le_bytes());
        for sample in samples {
            bytes.extend(sample.to_le_bytes());
        }
        bytes
    }
    #[test]
    fn real_samples_are_exact_bounded_and_restartable() {
        let samples = [0.25_f32, -0.5, 0.0];
        let mut input = WavInput::from_reader(Cursor::new(wav(&samples, 48_000))).unwrap();
        let mut block = [0.0; 2];
        assert_eq!(input.read_block(&mut block).unwrap(), 2);
        assert_eq!(block, samples[..2]);
        assert_eq!(input.read_block(&mut block).unwrap(), 1);
        assert_eq!(block[0], 0.0);
        assert_eq!(input.read_block(&mut block).unwrap(), 0);
        assert_eq!(input.position, input.frames);
        input.restart().unwrap();
        assert_eq!(input.position, 0);
        assert_eq!(input.read_block(&mut block).unwrap(), 2);
        assert_eq!(block, samples[..2]);
    }
    #[test]
    fn malformed_unsupported_truncated_and_nonfinite_sources_fail() {
        assert!(WavInput::from_reader(Cursor::new(b"not wave".to_vec())).is_err());
        assert!(WavInput::from_reader(Cursor::new(wav(&[0.1], 44_100))).is_err());
        let mut bytes = wav(&[0.1, 0.2], 48_000);
        bytes.truncate(bytes.len() - 2);
        if let Ok(mut input) = WavInput::from_reader(Cursor::new(bytes)) {
            assert!(input.read_block(&mut [0.0; 256]).is_err());
        }
        let mut input = WavInput::from_reader(Cursor::new(wav(&[f32::NAN], 48_000))).unwrap();
        assert!(input.read_block(&mut [0.0; 256]).is_err());
        for partial in [1_u32, 2, 3] {
            let mut bytes = wav(&[0.1], 48_000);
            bytes.extend(std::iter::repeat_n(0, partial as usize));
            bytes[40..44].copy_from_slice(&(4 + partial).to_le_bytes());
            if partial % 2 != 0 {
                bytes.push(0);
            }
            let riff_length = bytes.len() as u32 - 8;
            bytes[4..8].copy_from_slice(&riff_length.to_le_bytes());
            assert!(
                WavInput::from_reader(Cursor::new(bytes)).is_err(),
                "partial trailing {partial} bytes must not be floored"
            );
        }
    }
}
