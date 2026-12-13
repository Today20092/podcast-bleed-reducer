//! A recorder take split across files at the recorder's file-size limit
//! (`261207-T001_0001.WAV`, `261207-T001_0002.WAV`, ...) reads as one WAV.
//!
//! A later file continues a take only when it has the same `fmt ` chunk and its
//! BEXT timecode starts exactly where the previous file's audio ends.
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// The joined WAV: a synthesized header followed by each part's audio data.
pub(crate) struct Layout {
    pub(crate) header: Vec<u8>,
    pub(crate) parts: Vec<Part>,
}

pub(crate) struct Part {
    pub(crate) path: PathBuf,
    pub(crate) offset: u64,
    pub(crate) len: u64,
}

struct Wave {
    fmt: Vec<u8>,
    time_reference: Option<u64>,
    data_offset: u64,
    data_len: u64,
}

const MAX_HEADER: u64 = 16 << 20;

fn block_align(fmt: &[u8]) -> u64 {
    u64::from(u16::from_le_bytes([fmt[12], fmt[13]]))
}

/// A WAV whose `data` chunk ends the file, so a later part can continue it.
fn read_wave(path: &Path) -> io::Result<Option<Wave>> {
    let mut file = BufReader::new(File::open(path)?);
    let file_len = file.get_ref().metadata()?.len();
    let mut head = [0; 12];
    file.read_exact(&mut head)?;
    if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
        return Ok(None);
    }
    let (mut fmt, mut time_reference) = (None, None);
    let mut at = 12;
    while at + 8 <= file_len.min(MAX_HEADER) {
        file.seek(SeekFrom::Start(at))?;
        let mut chunk = [0; 8];
        file.read_exact(&mut chunk)?;
        let size = u64::from(u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
        match &chunk[..4] {
            b"fmt " if (16..=1024).contains(&size) => {
                let mut bytes = vec![0; size as usize];
                file.read_exact(&mut bytes)?;
                fmt = Some(bytes);
            }
            b"bext" if size >= 346 => {
                // TimeReference follows Description, Originator, OriginatorReference, date and time.
                file.seek(SeekFrom::Current(338))?;
                let mut bytes = [0; 8];
                file.read_exact(&mut bytes)?;
                time_reference = Some(u64::from_le_bytes(bytes));
            }
            b"data" => {
                let data_offset = at + 8;
                let ends_file = (file_len - data_offset)
                    .checked_sub(size)
                    .is_some_and(|pad| pad <= 1);
                return Ok(fmt
                    .filter(|fmt| {
                        let align = block_align(fmt);
                        ends_file && align > 0 && size % align == 0
                    })
                    .map(|fmt| Wave {
                        fmt,
                        time_reference,
                        data_offset,
                        data_len: size,
                    }));
            }
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    Ok(None)
}

/// `T001_0001.WAV` -> `T001_0002.WAV` in the same folder, if that file exists.
fn next_part(path: &Path) -> Option<PathBuf> {
    let extension = path.extension()?.to_str()?;
    let (prefix, number) = path.file_stem()?.to_str()?.rsplit_once('_')?;
    if !extension.eq_ignore_ascii_case("wav")
        || number.len() != 4
        || !number.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let next = number.parse::<u16>().ok()? + 1;
    let next = path.with_file_name(format!("{prefix}_{next:04}.{extension}"));
    next.is_file().then_some(next)
}

fn chain(path: &Path) -> Vec<(PathBuf, Wave)> {
    // Stamps check sources often: skip reading the header of a file nothing follows.
    if next_part(path).is_none() {
        return vec![];
    }
    let Some(first) = read_wave(path).ok().flatten() else {
        return vec![];
    };
    let mut chain = vec![(path.to_path_buf(), first)];
    while let Some(next) = next_part(&chain[chain.len() - 1].0) {
        let last = &chain[chain.len() - 1].1;
        let Some(wave) = read_wave(&next).ok().flatten() else {
            break;
        };
        let end = last
            .time_reference
            .and_then(|start| start.checked_add(last.data_len / block_align(&last.fmt)));
        if wave.fmt != last.fmt || end.is_none() || end != wave.time_reference {
            break;
        }
        chain.push((next, wave));
    }
    chain
}

/// The files of the take starting at `path`; just `path` when nothing continues it.
pub(crate) fn parts(path: &Path) -> Vec<PathBuf> {
    let chain = chain(path);
    if chain.is_empty() {
        return vec![path.to_path_buf()];
    }
    chain.into_iter().map(|(path, _)| path).collect()
}

/// How to read `path` and its continuation files as one WAV, or `None` for a single file.
pub(crate) fn layout(path: &Path) -> io::Result<Option<Layout>> {
    let chain = chain(path);
    if chain.len() < 2 {
        return Ok(None);
    }
    let first = &chain[0].1;
    let mut original = vec![0; first.data_offset as usize];
    File::open(path)?.read_exact(&mut original)?;
    // Every chunk between `WAVE` and the `data` chunk header, kept as recorded.
    let chunks = &original[12..original.len() - 8];
    let total: u64 = chain.iter().map(|(_, wave)| wave.data_len).sum();
    let rf64 = 4 + chunks.len() as u64 + 8 + total > u64::from(u32::MAX);
    let header = joined_header(chunks, total, block_align(&first.fmt), rf64);
    let parts = chain
        .into_iter()
        .map(|(path, wave)| Part {
            path,
            offset: wave.data_offset,
            len: wave.data_len,
        })
        .collect();
    Ok(Some(Layout { header, parts }))
}

/// `chunks` are the recorded chunks between `WAVE` and the `data` chunk header.
fn joined_header(chunks: &[u8], total: u64, block_align: u64, rf64: bool) -> Vec<u8> {
    let mut header = Vec::with_capacity(chunks.len() + 56);
    if rf64 {
        // Over 4 GiB: RF64 (EBU Tech 3306) carries the sizes in a ds64 chunk.
        header.extend(b"RF64");
        header.extend(u32::MAX.to_le_bytes());
        header.extend(b"WAVE");
        header.extend(b"ds64");
        header.extend(28u32.to_le_bytes());
        header.extend((4 + 36 + chunks.len() as u64 + 8 + total).to_le_bytes());
        header.extend(total.to_le_bytes());
        header.extend((total / block_align).to_le_bytes());
        header.extend(0u32.to_le_bytes());
        header.extend(chunks);
        header.extend(b"data");
        header.extend(u32::MAX.to_le_bytes());
    } else {
        header.extend(b"RIFF");
        header.extend((4 + chunks.len() as u32 + 8 + total as u32).to_le_bytes());
        header.extend(b"WAVE");
        header.extend(chunks);
        header.extend(b"data");
        header.extend((total as u32).to_le_bytes());
    }
    header
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bwavfile::{Bext, WaveFmt, WaveWriter};

    /// Writes a mono float32 WAV whose BEXT timecode starts at `start` frames.
    pub(crate) fn write_part(path: &Path, start: u64, samples: &[f32]) {
        let format = WaveFmt::new_pcm_mono(48_000, 32);
        let format = WaveFmt { tag: 3, ..format };
        let mut writer = WaveWriter::create(path, format).unwrap();
        writer
            .write_broadcast_metadata(&Bext {
                description: String::new(),
                originator: String::new(),
                originator_reference: String::new(),
                origination_date: "2026-12-07".into(),
                origination_time: "20:01:33".into(),
                time_reference: start,
                version: 0,
                umid: None,
                loudness_value: None,
                loudness_range: None,
                max_true_peak_level: None,
                max_momentary_loudness: None,
                max_short_term_loudness: None,
                coding_history: String::new(),
            })
            .unwrap();
        let mut frames = writer.audio_frame_writer().unwrap();
        for sample in samples {
            frames.write_frames(&[*sample]).unwrap();
        }
        frames.end().unwrap();
    }

    fn samples(path: &Path) -> Vec<f32> {
        let reader = crate::audio_io::open_wave(path).unwrap();
        let mut frames = reader.audio_frame_reader().unwrap();
        let mut buffer = [0f32; 1];
        let mut out = vec![];
        while frames.read_frames(&mut buffer).unwrap() > 0 {
            out.push(buffer[0]);
        }
        out
    }

    #[test]
    fn contiguous_parts_read_as_one_wav_and_other_files_stay_separate() {
        let root = crate::audio_io::multichannel_tests::root();
        let first = root.join("261207-T001_0001.WAV");
        write_part(&first, 1_000, &[0.1, 0.2, 0.3]);
        write_part(&root.join("261207-T001_0002.WAV"), 1_003, &[0.4, 0.5]);
        // Its timecode does not continue the take, so it is a separate recording.
        write_part(&root.join("261207-T001_0003.WAV"), 9_000, &[0.9]);

        assert_eq!(samples(&first), [0.1, 0.2, 0.3, 0.4, 0.5]);
        assert_eq!(parts(&first).len(), 2);
        let metadata = crate::SourceMetadata::read(&first).unwrap();
        assert_eq!(metadata.grid.frame_count, 5);
        assert_eq!(
            metadata.timing_origin,
            crate::SourceTimebase::new(48_000, 1_000)
                .unwrap()
                .duration()
                .ok()
        );
        assert_eq!(samples(&root.join("261207-T001_0003.WAV")), [0.9]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn overflowing_timecode_ends_the_take() {
        let root = crate::audio_io::multichannel_tests::root();
        let first = root.join("take_0001.wav");
        write_part(&first, u64::MAX, &[0.1, 0.2]);
        // Where a wrapped sum would place the second file.
        write_part(&root.join("take_0002.wav"), 1, &[0.3]);
        assert_eq!(parts(&first), [first]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_numbered_wav_names_are_candidates() {
        let root = crate::audio_io::multichannel_tests::root();
        for (name, next) in [
            ("take_0001.wav", "take_0002.wav"),
            ("interview.wav", "interview_0002.wav"),
            ("take_001.wav", "take_002.wav"),
            ("take_0001.flac", "take_0002.flac"),
        ] {
            std::fs::write(root.join(next), b"").unwrap();
            let expected = (name == "take_0001.wav").then(|| root.join(next));
            assert_eq!(next_part(&root.join(name)), expected, "{name}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rf64_header_is_readable() {
        let root = crate::audio_io::multichannel_tests::root();
        let first = root.join("take_0001.wav");
        write_part(&first, 0, &[0.1, 0.2]);
        write_part(&root.join("take_0002.wav"), 2, &[0.3]);
        let layout = layout(&first).unwrap().unwrap();
        assert_eq!(&layout.header[..4], b"RIFF");
        // The RF64 form a take over 4 GiB gets, built here for 3 small frames.
        let chunks = &layout.header[12..layout.header.len() - 8];
        let mut bytes = joined_header(chunks, 12, 4, true);
        for part in &layout.parts {
            let file = std::fs::read(&part.path).unwrap();
            bytes.extend(&file[part.offset as usize..(part.offset + part.len) as usize]);
        }
        let joined = root.join("joined.wav");
        std::fs::write(&joined, bytes).unwrap();
        assert_eq!(samples(&joined), [0.1, 0.2, 0.3]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
