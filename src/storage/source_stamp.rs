//! Cheap change detection for source recordings between full fingerprints.
use crate::RenderBlocker;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SourceStamp {
    path: PathBuf,
    bytes: u64,
    modified_nanos: u128,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    channel: Option<u16>,
}

impl SourceStamp {
    pub fn read(path: &Path) -> Result<Self, RenderBlocker> {
        // A take split across files changes when any of its files does.
        let (mut bytes, mut modified_nanos) = (0, 0);
        for part in crate::split_take::parts(path) {
            let metadata = fs::metadata(part)?;
            bytes += metadata.len();
            modified_nanos = modified_nanos.max(
                metadata
                    .modified()?
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos(),
            );
        }
        Ok(Self {
            path: path.into(),
            bytes,
            modified_nanos,
            channel: None,
        })
    }

    /// Whether the stamped file is still as it was, for a stamp of a whole file.
    pub(crate) fn is_current(&self) -> bool {
        Self::read(&self.path).is_ok_and(|now| now == *self)
    }

    pub(crate) fn read_source(source: &crate::AudioSource) -> Result<Self, RenderBlocker> {
        let mut stamp = Self::read(&source.path)?;
        stamp.channel = source.channel;
        Ok(stamp)
    }
}

pub(crate) fn source_stamps(paths: &[PathBuf]) -> Result<Vec<SourceStamp>, RenderBlocker> {
    paths.iter().map(|path| SourceStamp::read(path)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::split_take::tests::write_part;
    use std::time::Duration;

    #[test]
    fn a_split_take_stamp_covers_every_part_and_a_lone_file_stamps_itself() {
        let root = crate::audio_io::multichannel_tests::root();
        let (first, second) = (root.join("take_0001.wav"), root.join("take_0002.wav"));
        write_part(&first, 1_000, &[0.1, 0.2]);
        let lone = SourceStamp::read(&first).unwrap();
        assert_eq!(lone.bytes, fs::metadata(&first).unwrap().len());

        write_part(&second, 1_002, &[0.3]);
        let take = SourceStamp::read(&first).unwrap();
        assert_eq!(
            take.bytes,
            lone.bytes + fs::metadata(&second).unwrap().len()
        );
        assert!(!lone.is_current());

        // Same size, newer write time: only the later part changed.
        let later = fs::metadata(&second).unwrap().modified().unwrap() + Duration::from_secs(10);
        fs::File::options()
            .write(true)
            .open(&second)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(!take.is_current());
        assert_eq!(SourceStamp::read(&first).unwrap().bytes, take.bytes);
        fs::remove_dir_all(root).unwrap();
    }
}
