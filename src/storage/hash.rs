//! SHA-256 identities for files, bytes and JSON values.
use super::SourceReader;
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read},
    path::Path,
    sync::atomic::Ordering,
};

pub(crate) fn sha256_hex(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn json_sha256(value: &serde_json::Value) -> String {
    sha256_hex(value.to_string())
}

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
