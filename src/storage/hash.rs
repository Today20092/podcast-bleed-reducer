//! SHA-256 identities for files, bytes and JSON values.
use super::SourceReader;
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read},
    path::Path,
    sync::atomic::Ordering,
};

pub(crate) fn sha256_digest(bytes: impl AsRef<[u8]>) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(crate) fn sha256_hex(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn json_sha256(value: &serde_json::Value) -> String {
    sha256_hex(value.to_string())
}

/// The digest of `value` as compact JSON, without holding the text in memory.
pub(crate) fn json_stream_sha256(value: &impl serde::Serialize) -> io::Result<String> {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, value)?;
    Ok(format!("{:x}", hash.finalize()))
}

/// Every file hashed so far, for tests that count reads.
#[cfg(test)]
pub(crate) static HASHED: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

pub(crate) fn fingerprint_cancellable(
    path: &Path,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
) -> io::Result<String> {
    fingerprint_progress(path, cancelled, |_, _| {})
}

pub(crate) fn fingerprint_progress(
    path: &Path,
    cancelled: Option<&std::sync::atomic::AtomicBool>,
    mut progress: impl FnMut(u64, u64),
) -> io::Result<String> {
    #[cfg(test)]
    HASHED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(path.into());
    let mut hash = Sha256::new();
    let mut file = SourceReader::open(path)?;
    let total = file.len();
    let mut completed = 0;
    let mut buffer = [0; 65_536];
    loop {
        if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Source validation cancelled.",
            ));
        }
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        completed += count as u64;
        progress(completed, total);
    }
    Ok(format!("{:x}", hash.finalize()))
}
