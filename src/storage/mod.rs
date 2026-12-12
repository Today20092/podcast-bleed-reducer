//! Filesystem durability, working storage, recoverable reads and source integrity.
mod atomic;
mod hash;
mod paths;
mod reader;
mod source_stamp;

pub(crate) use atomic::{AtomicOutput, atomic_save};
pub(crate) use hash::{fingerprint_cancellable, fingerprint_progress, json_sha256, sha256_hex};
pub(crate) use paths::{is_local_project, new_project, working_directory};
pub(crate) use reader::{SourceReader, context};
pub use source_stamp::SourceStamp;
