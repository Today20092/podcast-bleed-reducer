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
    hex(Sha256::digest(bytes))
}

/// Lowercase hex of a finished digest; sha2 0.11 digests no longer implement `LowerHex`.
pub(crate) fn hex(digest: impl AsRef<[u8]>) -> String {
    digest
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn json_sha256(value: &serde_json::Value) -> String {
    sha256_hex(value.to_string())
}

/// The digest of `value` as compact JSON, without holding the text in memory.
pub(crate) fn json_stream_sha256(value: &impl serde::Serialize) -> io::Result<String> {
    // sha2 0.11 hashers no longer implement `io::Write`.
    struct HashWriter(Sha256);
    impl io::Write for HashWriter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.update(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut hash = HashWriter(Sha256::new());
    serde_json::to_writer(&mut hash, value)?;
    Ok(hex(hash.0.finalize()))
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
    Ok(hex(hash.finalize()))
}

#[cfg(test)]
mod tests {
    // Saved projects, cache keys and update manifests store this exact text.
    #[test]
    fn hex_text_matches_the_standard_sha256_vectors() {
        assert_eq!(
            super::sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let value = serde_json::json!({ "a": [1, "b"] });
        assert_eq!(
            super::json_stream_sha256(&value).unwrap(),
            super::json_sha256(&value)
        );
    }
}
