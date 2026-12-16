//! Filesystem durability, working storage, recoverable reads and source integrity.
mod atomic;
mod blocker;
mod hash;
mod paths;
mod reader;
mod source_stamp;

pub(crate) use atomic::{AtomicOutput, atomic_save};
pub use blocker::RenderBlocker;
pub(crate) use blocker::check_cancelled;
pub(crate) use hash::{
    fingerprint_cancellable, fingerprint_progress, json_sha256, json_stream_sha256, sha256_digest,
    sha256_hex,
};
#[cfg(test)]
pub(crate) use hash::HASHED;
pub(crate) use paths::{is_local_project, new_project, root, working_directory};
pub(crate) use reader::{SourceReader, context};
pub use source_stamp::SourceStamp;
pub(crate) use source_stamp::source_stamps;
