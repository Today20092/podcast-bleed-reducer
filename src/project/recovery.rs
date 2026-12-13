//! Background recovery saves, so a synced disk write never holds the window thread.
use std::{
    io,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    thread::JoinHandle,
};

/// Writes the newest project bytes; snapshots queued during a write replace each other.
#[derive(Debug, Default)]
pub(super) struct RecoveryWriter {
    file: Mutex<()>,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// Kept after a failed write, so the next edit or flush retries it.
    pending: Option<(PathBuf, Vec<u8>)>,
    writing: bool,
    worker: Option<JoinHandle<()>>,
    error: Option<String>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl RecoveryWriter {
    /// Replace the snapshot that has not been written yet.
    pub(super) fn put(&self, path: PathBuf, bytes: Vec<u8>) {
        lock(&self.state).pending = Some((path, bytes));
    }

    /// Write the pending snapshot soon.
    pub(super) fn start(self: &Arc<Self>) {
        let mut state = lock(&self.state);
        if std::mem::replace(&mut state.writing, true) {
            return;
        }
        let writer = self.clone();
        match crate::worker_lifetime::spawn("cleanslate-recovery", move || writer.drain()) {
            Ok(worker) => state.worker = Some(worker),
            Err(_) => {
                drop(state);
                self.drain();
            }
        }
    }

    fn drain(&self) {
        loop {
            // Held from take to rename: a flush beside the worker cannot publish out of order.
            let _file = lock(&self.file);
            let mut state = lock(&self.state);
            let Some((path, bytes)) = state.pending.take() else {
                state.writing = false;
                return;
            };
            drop(state);
            let result = crate::storage::atomic_save(&path, &bytes);
            let mut state = lock(&self.state);
            state.error = result.err().map(|error| error.to_string());
            if state.error.is_some() && state.pending.is_none() {
                state.pending = Some((path, bytes));
                state.writing = false;
                return;
            }
        }
    }

    /// Return once the newest snapshot is on disk and no writer thread is left.
    pub(super) fn flush(&self) -> io::Result<()> {
        self.drain();
        let worker = lock(&self.state).worker.take();
        if let Some(worker) = worker {
            let _ = worker.join();
        }
        self.take_error()
            .map_or(Ok(()), |e| Err(io::Error::other(e)))
    }

    /// A write is running or its failure has not been shown yet.
    pub(super) fn needs_attention(&self) -> bool {
        let state = lock(&self.state);
        state.writing || state.error.is_some()
    }

    pub(super) fn take_error(&self) -> Option<String> {
        lock(&self.state).error.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_snapshots_coalesce_and_flush_publishes_the_newest() {
        let root = crate::audio_io::multichannel_tests::root();
        let path = root.join("recovery.cleanslate");
        let writer = Arc::new(RecoveryWriter::default());
        for value in 0..200_u32 {
            writer.put(path.clone(), value.to_string().into_bytes());
            writer.start();
        }
        writer.flush().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"199");
        assert!(!writer.needs_attention());

        // A failed write is reported once and retried instead of being dropped.
        let late = root.join("missing").join("recovery.cleanslate");
        writer.put(late.clone(), b"kept".to_vec());
        writer.start();
        assert!(writer.flush().is_err());
        assert!(writer.take_error().is_none());
        std::fs::create_dir(late.parent().unwrap()).unwrap();
        writer.flush().unwrap();
        assert_eq!(std::fs::read(&late).unwrap(), b"kept");
        std::fs::remove_dir_all(root).unwrap();
    }
}
