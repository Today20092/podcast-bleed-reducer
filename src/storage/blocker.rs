//! The shared refusal and cancellation results of every worker.
use std::{
    fmt, io,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Debug)]
pub struct RenderBlocker(pub String);

impl fmt::Display for RenderBlocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RenderBlocker {}

impl From<io::Error> for RenderBlocker {
    fn from(value: io::Error) -> Self {
        Self(value.to_string())
    }
}

impl From<bwavfile::Error> for RenderBlocker {
    fn from(value: bwavfile::Error) -> Self {
        match value {
            bwavfile::Error::IOError(error) => Self(error.to_string()),
            error => Self(error.to_string()),
        }
    }
}

pub(crate) fn check_cancelled(cancelled: Option<&AtomicBool>) -> Result<(), RenderBlocker> {
    if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        Err(RenderBlocker("Operation cancelled".into()))
    } else {
        Ok(())
    }
}
