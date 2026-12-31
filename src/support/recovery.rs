//! Crash recovery: an "app running" marker, the next-launch report prompt with
//! crash-loop suppression, and dismissal memory.
//!
//! The marker and prompt state live next to the diagnostics logs and are best-effort:
//! a broken or unwritable file never stops the app from starting.
use std::{
    fs,
    path::PathBuf,
    sync::atomic::Ordering,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{CrashRecord, Diagnostics, bound, crash_tag, read_crash_record};

/// Question shown in the next-launch prompt.
pub const PROMPT_MESSAGE: &str = "CleanSlate closed unexpectedly last time. Report it?";
/// Marker written when the GUI starts and removed on a clean exit.
pub const MARKER_FILE: &str = "running.json";
/// Memory of the last crash signature/version that was offered or dismissed.
pub const PROMPT_STATE_FILE: &str = "recovery.json";
/// A marker older than this is stale and never prompts.
pub const MARKER_MAX_AGE: Duration = super::CRASH_MAX_AGE;
const SCHEMA_VERSION: u8 = 1;
const UNEXPECTED_EXIT: &str = "unexpected-exit";
const PREFILL_LIMIT: usize = 2000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct RunningMarker {
    schema_version: u8,
    app_version: String,
    pid: u32,
    started_unix_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct PromptState {
    schema_version: u8,
    last_signature: Option<String>,
    last_version: Option<String>,
}

/// The one next-launch prompt offered to the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryPrompt {
    pub message: &'static str,
    /// Signature of the crash record offered with the report, when one exists.
    pub signature: Option<String>,
    /// Suggested "Actual behavior" text for the report form, already redacted.
    pub actual: String,
}

struct ExistingMarker {
    marker: Option<RunningMarker>,
    /// Start time from the marker, or the file time when it could not be read.
    observed_unix_ms: u64,
}

struct LatestCrash {
    record: CrashRecord,
}

struct Candidate {
    key_signature: String,
    key_version: String,
    shown_signature: Option<String>,
    crash: Option<CrashRecord>,
}

impl Diagnostics {
    fn marker_path(&self) -> PathBuf {
        self.dir.join(MARKER_FILE)
    }

    fn prompt_state_path(&self) -> PathBuf {
        self.dir.join(PROMPT_STATE_FILE)
    }

    fn read_marker(&self) -> Option<ExistingMarker> {
        let path = self.marker_path();
        let bytes = fs::read(&path).ok()?;
        if bytes.len() <= 16 * 1024
            && let Ok(marker) = serde_json::from_slice::<RunningMarker>(&bytes)
            && marker.schema_version == SCHEMA_VERSION
        {
            return Some(ExistingMarker {
                observed_unix_ms: marker.started_unix_ms,
                marker: Some(marker),
            });
        }
        let observed_unix_ms = fs::metadata(&path)
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |age| age.as_millis() as u64);
        Some(ExistingMarker {
            marker: None,
            observed_unix_ms,
        })
    }

    fn write_marker(&self, now_unix_ms: u64) {
        let marker = RunningMarker {
            schema_version: SCHEMA_VERSION,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            pid: std::process::id(),
            started_unix_ms: now_unix_ms,
        };
        if let Ok(bytes) = serde_json::to_vec_pretty(&marker) {
            let _ = fs::write(self.marker_path(), bytes);
        }
    }

    fn latest_crash(&self) -> Option<LatestCrash> {
        for path in self.crash_files() {
            if let Some(record) = read_crash_record(&path) {
                return Some(LatestCrash { record });
            }
        }
        None
    }

    fn already_prompted(&self, signature: &str, version: &str) -> bool {
        let Ok(bytes) = fs::read(self.prompt_state_path()) else {
            return false;
        };
        if bytes.len() > 16 * 1024 {
            return false;
        }
        serde_json::from_slice::<PromptState>(&bytes).is_ok_and(|state| {
            state.schema_version == SCHEMA_VERSION
                && state.last_signature.as_deref() == Some(signature)
                && state.last_version.as_deref() == Some(version)
        })
    }

    fn save_prompt_state(&self, signature: &str, version: &str) {
        let state = PromptState {
            schema_version: SCHEMA_VERSION,
            last_signature: Some(signature.to_owned()),
            last_version: Some(version.to_owned()),
        };
        if let Ok(bytes) = serde_json::to_vec_pretty(&state) {
            let _ = fs::write(self.prompt_state_path(), bytes);
        }
    }

    /// Start a GUI run: detect the previous unexpected exit, return one prompt when the
    /// crash signature/version has not been offered before, then write this run's marker.
    pub fn begin_run(&self) -> Option<RecoveryPrompt> {
        if self.session_started.swap(true, Ordering::AcqRel) {
            return None;
        }
        super::error_reports::maybe_flush_automatic(self);
        let now = now_unix_ms();
        let current_version = env!("CARGO_PKG_VERSION");
        let existing = self.read_marker();
        let latest = self.latest_crash();
        let candidate = if let Some(crash) = &latest {
            // The newest crash key drives crash-loop suppression whether or not a marker
            // was left; a newer signature or version gets one prompt.
            Some(Candidate {
                key_signature: crash.record.signature.clone(),
                key_version: crash.record.app_version.clone(),
                shown_signature: Some(crash.record.signature.clone()),
                crash: Some(crash.record.clone()),
            })
        } else if let Some(marker) = existing {
            let version = marker
                .marker
                .as_ref()
                .map_or_else(|| current_version.to_owned(), |m| m.app_version.clone());
            Some(Candidate {
                key_signature: UNEXPECTED_EXIT.to_owned(),
                key_version: version,
                shown_signature: None,
                crash: None,
            })
        } else {
            None
        };
        let prompt = candidate.and_then(|candidate| {
            if self.already_prompted(&candidate.key_signature, &candidate.key_version) {
                return None;
            }
            self.save_prompt_state(&candidate.key_signature, &candidate.key_version);
            Some(RecoveryPrompt {
                message: PROMPT_MESSAGE,
                signature: candidate.shown_signature,
                actual: prefill_actual(candidate.crash.as_ref()),
            })
        });
        self.write_marker(now);
        prompt
    }

    /// Clear the running marker after a clean exit.
    pub fn finish_clean(&self) {
        let _ = fs::remove_file(self.marker_path());
    }
}

impl RecoveryPrompt {
    /// Suggested report stage ("Other or unknown") when opened from the prompt.
    pub fn report_stage(&self) -> usize {
        super::report::REPORT_STAGES.len() - 1
    }
}

/// Delete a marker left over from a run older than [`MARKER_MAX_AGE`].
pub(super) fn prune_marker(diagnostics: &Diagnostics) {
    let Some(existing) = diagnostics.read_marker() else {
        return;
    };
    let max_age = MARKER_MAX_AGE.as_millis() as u64;
    if now_unix_ms().saturating_sub(existing.observed_unix_ms) > max_age {
        let _ = fs::remove_file(diagnostics.marker_path());
    }
}

fn prefill_actual(crash: Option<&CrashRecord>) -> String {
    let mut out = String::from("CleanSlate closed unexpectedly last time.");
    if let Some(record) = crash {
        out.push_str("\nCrash signature: ");
        out.push_str(&crash_tag(&record.signature));
        let message = record.message.trim();
        if !message.is_empty() {
            out.push('\n');
            out.push_str(message);
        }
    }
    bound(&out, PREFILL_LIMIT)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |age| age.as_millis() as u64)
}

/// Detect the previous run and return its prompt using the installed diagnostics.
pub fn begin_run() -> Option<RecoveryPrompt> {
    super::current()?.begin_run()
}

/// Clear the running marker after a clean exit using the installed diagnostics.
pub fn finish_clean() {
    if let Some(diagnostics) = super::current() {
        diagnostics.finish_clean();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cleanslate-recovery-{name}-{}-{}",
            std::process::id(),
            now_unix_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn open(dir: &Path) -> Diagnostics {
        Diagnostics::open(dir).unwrap()
    }

    fn write_marker(dir: &Path, started_unix_ms: u64, version: &str) {
        let marker = RunningMarker {
            schema_version: SCHEMA_VERSION,
            app_version: version.to_owned(),
            pid: 1,
            started_unix_ms,
        };
        fs::write(dir.join(MARKER_FILE), serde_json::to_vec(&marker).unwrap()).unwrap();
    }

    #[test]
    fn unexpected_exit_marker_shows_one_prompt_and_clean_exit_does_not() {
        let dir = temp_dir("marker");
        let run = open(&dir);
        assert!(run.begin_run().is_none(), "first run has no previous exit");
        assert!(dir.join(MARKER_FILE).exists());
        // Simulated crash: the marker stays because no clean exit ran.
        drop(run);

        let next = open(&dir);
        let prompt = next.begin_run().expect("unexpected exit prompt");
        assert_eq!(prompt.message, PROMPT_MESSAGE);
        assert!(prompt.actual.contains("closed unexpectedly"));
        assert!(prompt.signature.is_none());
        // Copying the same Diagnostics instance returns no second prompt.
        assert!(next.begin_run().is_none());
        next.finish_clean();
        assert!(!dir.join(MARKER_FILE).exists());
        drop(next);

        // Clean exit cleared the marker, so the next start is quiet.
        let after = open(&dir);
        assert!(after.begin_run().is_none());
        after.finish_clean();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clean_exit_clears_marker_and_marker_with_crash_offers_the_crash() {
        let dir = temp_dir("crash-marker");
        let run = open(&dir);
        assert!(run.begin_run().is_none());
        let crash_path = run.record_fatal("panic", "boom at startup").unwrap();
        let crash = read_crash_record(&crash_path).unwrap();
        drop(run);

        let next = open(&dir);
        let prompt = next.begin_run().expect("crash prompt");
        assert_eq!(prompt.signature.as_deref(), Some(crash.signature.as_str()));
        assert!(prompt.actual.contains(&crash_tag(&crash.signature)));
        assert!(prompt.actual.contains("boom at startup"));
        next.finish_clean();
        assert!(!dir.join(MARKER_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeated_crash_does_not_prompt_again_until_a_newer_crash_appears() {
        let dir = temp_dir("loop");
        let run = open(&dir);
        assert!(run.begin_run().is_none());
        run.record_fatal("panic", "same crash").unwrap();
        drop(run);

        let second = open(&dir);
        assert!(second.begin_run().is_some(), "first crash prompts");
        // Crash again with the same signature before a clean exit.
        second.record_fatal("panic", "same crash").unwrap();
        drop(second);

        let third = open(&dir);
        assert!(
            third.begin_run().is_none(),
            "same crash signature/version must not nag on every launch"
        );
        // A newer distinct crash is offered once.
        third.record_fatal("panic", "different crash site").unwrap();
        drop(third);

        let fourth = open(&dir);
        let prompt = fourth.begin_run().expect("new crash prompts");
        assert!(prompt.actual.contains("different crash site"));
        fourth
            .record_fatal("panic", "different crash site")
            .unwrap();
        fourth.finish_clean();
        drop(fourth);

        let fifth = open(&dir);
        assert!(
            fifth.begin_run().is_none(),
            "repeat of the newer crash is suppressed too"
        );
        fifth.finish_clean();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn repeated_unexpected_exit_without_crash_prompts_once() {
        let dir = temp_dir("loop-no-crash");
        let first = open(&dir);
        assert!(first.begin_run().is_none());
        drop(first);
        let second = open(&dir);
        assert!(second.begin_run().is_some());
        // Killed again without a crash record.
        drop(second);
        let third = open(&dir);
        assert!(third.begin_run().is_none());
        third.finish_clean();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_failure_before_window_is_offered_on_next_launch() {
        let dir = temp_dir("startup-failure");
        let failed = open(&dir);
        let crash_path = failed
            .record_fatal(
                "startup",
                "Another application instance or update is using this installation.",
            )
            .unwrap();
        let crash = read_crash_record(&crash_path).unwrap();
        // No running marker was written: the failure happened before the GUI opened.
        assert!(!dir.join(MARKER_FILE).exists());
        drop(failed);

        let next = open(&dir);
        let prompt = next.begin_run().expect("startup failure prompt");
        assert_eq!(prompt.signature.as_deref(), Some(crash.signature.as_str()));
        assert!(prompt.actual.contains("Another application instance"));
        next.finish_clean();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dismissal_persists_across_the_same_crash_and_version() {
        let dir = temp_dir("dismiss");
        let run = open(&dir);
        assert!(run.begin_run().is_none());
        run.record_fatal("panic", "dismissed crash").unwrap();
        drop(run);

        let shown = open(&dir);
        let prompt = shown.begin_run().expect("prompt shown");
        assert!(prompt.actual.contains("dismissed crash"));
        // Dismissal is recorded before the window answers and stays even without a clean exit.
        drop(shown);

        let again = open(&dir);
        assert!(again.begin_run().is_none());
        assert!(dir.join(PROMPT_STATE_FILE).exists());
        // A newer crash version is a new key and prompts after an older dismissal.
        let mut record = read_crash_record(&again.crash_files()[0]).unwrap();
        record.signature = "b".repeat(64);
        let bytes = serde_json::to_vec(&record).unwrap();
        drop(again);
        let crashes = dir.join("crashes");
        let stamp = super::super::utc_stamp_millis(SystemTime::now());
        fs::write(
            crashes.join(format!("crash-{stamp}-1-0-bbbbbbbbbbbb.json")),
            bytes,
        )
        .unwrap();
        let newer = open(&dir);
        let prompt = newer.begin_run().expect("new signature prompts");
        assert_eq!(prompt.signature.as_deref(), Some("b".repeat(64).as_str()));
        newer.finish_clean();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_marker_and_old_crash_are_pruned_and_do_not_prompt() {
        let dir = temp_dir("stale");
        let old_ms = now_unix_ms() - MARKER_MAX_AGE.as_millis() as u64 - 1000;
        write_marker(&dir, old_ms, "1.0.0");
        fs::create_dir_all(dir.join("crashes")).unwrap();
        fs::write(
            dir.join("crashes/crash-20200101T000000000Z-1-0-000000000000.json"),
            b"{}",
        )
        .unwrap();

        let diagnostics = open(&dir);
        assert!(!dir.join(MARKER_FILE).exists(), "stale marker pruned");
        assert!(diagnostics.crash_files().is_empty(), "old crash pruned");
        assert!(diagnostics.begin_run().is_none());
        diagnostics.finish_clean();
        let _ = fs::remove_dir_all(&dir);
    }
}
