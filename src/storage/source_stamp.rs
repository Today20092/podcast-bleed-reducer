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

    /// The stamp of this file renamed to `path`, if its size and modification time held.
    pub(crate) fn moved(&self, path: &Path) -> Option<Self> {
        Self::read(path)
            .ok()
            .filter(|moved| (moved.bytes, moved.modified_nanos) == (self.bytes, self.modified_nanos))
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
