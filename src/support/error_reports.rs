//! Opt-in automatic error reports: the setting, a small local queue, the minimal payload
//! and delivery to a receiver chosen by the owner.
//!
//! The payload matches the T3 defect rule: only error class, crash signature, application
//! frames, app version/commit and OS/architecture. Panic messages, full stacks, paths,
//! usernames, project or recording names and free-form report text never enter a payload.
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::{
    CrashRecord, Diagnostics, build_identity, current, package_manifest, read_crash_record,
};

/// Setting and local queue file under the diagnostic folder.
pub const STORE_FILE: &str = "error-reports.json";
/// Most queued reports kept on this computer.
pub const QUEUE_LIMIT: usize = 20;
/// Delivery attempts for one report before it stays queued.
pub const POST_ATTEMPTS: usize = 3;
/// Environment override that forces error reports off.
pub const SETTING_ENV: &str = "CLEANSLATE_ERROR_REPORTS";
/// Standard do-not-track environment override.
pub const DO_NOT_TRACK_ENV: &str = "DO_NOT_TRACK";
/// Runtime receiver endpoint setting.
pub const ENDPOINT_ENV: &str = "CLEANSLATE_ERROR_REPORT_ENDPOINT";
/// Optional build/release receiver endpoint.
const BUILD_ENDPOINT: Option<&str> = option_env!("CLEANSLATE_ERROR_REPORT_ENDPOINT");
const ENDPOINT_MAX_LEN: usize = 512;
const APP_FRAME_LIMIT: usize = 20;
const APP_FRAME_CHARS: usize = 512;

/// Owner choice for Automatic error reports. Off is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorReportSetting {
    #[default]
    Off,
    AskMe,
    Automatic,
}

impl ErrorReportSetting {
    pub fn code(self) -> i32 {
        match self {
            Self::Off => 0,
            Self::AskMe => 1,
            Self::Automatic => 2,
        }
    }

    pub fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Off),
            1 => Some(Self::AskMe),
            2 => Some(Self::Automatic),
            _ => None,
        }
    }
}

/// The only fields that can leave the machine for an automatic error report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorReportPayload {
    pub error_class: String,
    pub signature: String,
    pub app_frames: Vec<String>,
    pub app_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    pub os: String,
    pub arch: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ErrorReportStore {
    #[serde(default)]
    setting: ErrorReportSetting,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    endpoint: Option<String>,
    #[serde(default)]
    queue: Vec<ErrorReportPayload>,
}

/// Outcome of one automatic flush. `attempts` counts HTTP attempts, `sent` successful reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlushOutcome {
    pub sent: usize,
    pub attempts: usize,
}

fn store_path(dir: &Path) -> PathBuf {
    dir.join(STORE_FILE)
}

fn read_store(dir: &Path) -> ErrorReportStore {
    let Ok(bytes) = fs::read(store_path(dir)) else {
        return ErrorReportStore::default();
    };
    if bytes.len() > 1024 * 1024 {
        return ErrorReportStore::default();
    }
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn write_store(dir: &Path, store: &ErrorReportStore) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(store).map_err(|error| error.to_string())?;
    if let Err(error) = fs::create_dir_all(dir) {
        return Err(error.to_string());
    }
    crate::storage::atomic_save(&store_path(dir), &bytes).map_err(|error| error.to_string())
}

fn is_off_value(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "off" | "0" | "false" | "no"
    )
}

fn is_do_not_track(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn forced_off_from(setting: Option<&str>, do_not_track: Option<&str>) -> bool {
    setting.is_some_and(is_off_value) || do_not_track.is_some_and(is_do_not_track)
}

/// True when an environment setting forces error reports off.
pub fn forced_off() -> bool {
    forced_off_from(
        std::env::var(SETTING_ENV).ok().as_deref(),
        std::env::var(DO_NOT_TRACK_ENV).ok().as_deref(),
    )
}

fn effective_setting_from(
    saved: ErrorReportSetting,
    setting_env: Option<&str>,
    do_not_track: Option<&str>,
) -> ErrorReportSetting {
    if forced_off_from(setting_env, do_not_track) {
        ErrorReportSetting::Off
    } else {
        saved
    }
}

/// Accept only HTTPS receiver URLs without whitespace, control characters or userinfo.
pub fn validate_endpoint(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > ENDPOINT_MAX_LEN {
        return None;
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return None;
    }
    if !trimmed.to_ascii_lowercase().starts_with("https://") {
        return None;
    }
    let authority = trimmed["https://".len()..].split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.contains('\\') {
        return None;
    }
    Some(trimmed.to_owned())
}

fn resolve_endpoint(store: &ErrorReportStore) -> Option<String> {
    std::env::var(ENDPOINT_ENV)
        .ok()
        .or_else(|| BUILD_ENDPOINT.map(str::to_owned))
        .or_else(|| {
            package_manifest().and_then(|value| {
                value
                    .get("error_report_endpoint")
                    .and_then(|field| field.as_str())
                    .map(str::to_owned)
            })
        })
        .or_else(|| store.endpoint.clone())
        .and_then(|value| validate_endpoint(&value))
}

/// Effective setting for a diagnostics folder, including environment overrides.
pub fn effective_setting(diagnostics: &Diagnostics) -> ErrorReportSetting {
    let setting_env = std::env::var(SETTING_ENV).ok();
    let do_not_track = std::env::var(DO_NOT_TRACK_ENV).ok();
    effective_setting_from(
        read_store(diagnostics.dir()).setting,
        setting_env.as_deref(),
        do_not_track.as_deref(),
    )
}

/// Stored setting for a diagnostics folder, before environment overrides.
pub fn saved_setting(diagnostics: &Diagnostics) -> ErrorReportSetting {
    read_store(diagnostics.dir()).setting
}

/// Configured HTTPS receiver endpoint, if any. Never falls back to a third-party service.
pub fn endpoint(diagnostics: &Diagnostics) -> Option<String> {
    resolve_endpoint(&read_store(diagnostics.dir()))
}

pub fn endpoint_configured(diagnostics: &Diagnostics) -> bool {
    endpoint(diagnostics).is_some()
}

pub fn queued(diagnostics: &Diagnostics) -> Vec<ErrorReportPayload> {
    read_store(diagnostics.dir()).queue
}

/// Change the setting and persist it. Off drops any queued report.
pub fn set_setting(
    diagnostics: &Diagnostics,
    setting: ErrorReportSetting,
) -> Result<ErrorReportSetting, String> {
    if forced_off() {
        return Err(
            "Error reports are forced off by the CLEANSLATE_ERROR_REPORTS or DO_NOT_TRACK environment setting."
                .into(),
        );
    }
    let mut store = read_store(diagnostics.dir());
    store.setting = setting;
    if setting == ErrorReportSetting::Off {
        store.queue.clear();
    }
    write_store(diagnostics.dir(), &store)?;
    Ok(setting)
}

/// Set or clear the user-configured receiver endpoint. Only HTTPS URLs are accepted.
pub fn set_endpoint(diagnostics: &Diagnostics, value: Option<&str>) -> Result<(), String> {
    let mut store = read_store(diagnostics.dir());
    store.endpoint = match value {
        Some(value) => Some(
            validate_endpoint(value)
                .ok_or_else(|| "The receiver endpoint must be an HTTPS URL.".to_owned())?,
        ),
        None => None,
    };
    write_store(diagnostics.dir(), &store)
}

fn sanitize_label(value: &str, limit: usize, fallback: &str) -> String {
    let clean: String = value
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        .take(limit)
        .collect();
    if clean.is_empty() {
        fallback.to_owned()
    } else {
        clean
    }
}

fn sanitize_frame(value: &str) -> String {
    let clean: String = value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(APP_FRAME_CHARS)
        .collect();
    clean.trim().to_owned()
}

/// Build the only payload allowed to leave the machine from a local crash record.
pub fn payload_from_crash(record: &CrashRecord) -> ErrorReportPayload {
    let app_frames = record
        .app_frames
        .iter()
        .take(APP_FRAME_LIMIT)
        .map(|frame| sanitize_frame(frame))
        .filter(|frame| !frame.is_empty())
        .collect();
    ErrorReportPayload {
        error_class: sanitize_label(&record.error_class, 64, "error"),
        signature: sanitize_label(&record.signature, 64, "unknown"),
        app_frames,
        app_version: sanitize_label(&record.app_version, 40, env!("CARGO_PKG_VERSION")),
        commit: record
            .commit
            .as_deref()
            .map(|commit| sanitize_label(commit, 80, ""))
            .filter(|commit| !commit.is_empty()),
        os: sanitize_label(&record.os, 32, std::env::consts::OS),
        arch: sanitize_label(&record.arch, 32, std::env::consts::ARCH),
    }
}

fn template_payload() -> ErrorReportPayload {
    let (commit, _) = build_identity();
    ErrorReportPayload {
        error_class: String::new(),
        signature: String::new(),
        app_frames: Vec::new(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        commit,
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
    }
}

/// Exact JSON body that is previewed and posted for a payload.
pub fn payload_json(payload: &ErrorReportPayload) -> String {
    serde_json::to_string_pretty(payload).unwrap_or_else(|_| "{}".to_owned())
}

/// Preview of the next queued report's exact payload, or the payload shape when none is queued.
pub fn payload_preview(diagnostics: &Diagnostics) -> String {
    let store = read_store(diagnostics.dir());
    if let Some(first) = store.queue.first() {
        return payload_json(first);
    }
    for path in diagnostics.crash_files() {
        if let Some(record) = read_crash_record(&path) {
            return payload_json(&payload_from_crash(&record));
        }
    }
    payload_json(&template_payload())
}

/// Human-readable explanation of the effective setting, endpoint state and queue.
pub fn status_text(diagnostics: &Diagnostics) -> String {
    let count = queued(diagnostics).len();
    let mut text = if forced_off() {
        "Error reports are forced off by an environment setting. Nothing is collected, queued or sent."
            .to_owned()
    } else {
        match (
            effective_setting(diagnostics),
            endpoint_configured(diagnostics),
        ) {
            (ErrorReportSetting::Off, _) => {
                "Error reports are off. Nothing is collected or sent, and any queued report is deleted."
                    .to_owned()
            }
            (ErrorReportSetting::AskMe, false) => {
                "Ask me keeps crash reports on this computer for you to review. No receiver endpoint is configured, so nothing is sent."
                    .to_owned()
            }
            (ErrorReportSetting::AskMe, true) => {
                "Ask me keeps crash reports on this computer for you to review before anything is sent."
                    .to_owned()
            }
            (ErrorReportSetting::Automatic, false) => {
                "No receiver endpoint is configured, so Automatic behaves like Ask me: crash reports stay on this computer for review and nothing is sent."
                    .to_owned()
            }
            (ErrorReportSetting::Automatic, true) => {
                "Automatic sends new crash reports to the configured receiver with bounded retries."
                    .to_owned()
            }
        }
    };
    if count > 0 {
        text.push_str(&format!(" {count} report(s) are queued on this computer."));
    }
    text
}

/// Queue a crash report when the effective setting is not Off. Off drops any queued report.
pub(super) fn queue_crash(diagnostics: &Diagnostics, record: &CrashRecord) {
    let dir = diagnostics.dir();
    if effective_setting(diagnostics) == ErrorReportSetting::Off {
        enforce(diagnostics);
        return;
    }
    let payload = payload_from_crash(record);
    let mut store = read_store(dir);
    store.queue.push(payload);
    if store.queue.len() > QUEUE_LIMIT {
        let remove = store.queue.len() - QUEUE_LIMIT;
        store.queue.drain(..remove);
    }
    let _ = write_store(dir, &store);
}

/// Keep the queue bounded and drop it whenever the effective setting is Off.
pub(super) fn enforce(diagnostics: &Diagnostics) {
    let dir = diagnostics.dir();
    let mut store = read_store(dir);
    let mut changed = false;
    if effective_setting(diagnostics) == ErrorReportSetting::Off && !store.queue.is_empty() {
        store.queue.clear();
        changed = true;
    }
    if store.queue.len() > QUEUE_LIMIT {
        let remove = store.queue.len() - QUEUE_LIMIT;
        store.queue.drain(..remove);
        changed = true;
    }
    if changed {
        let _ = write_store(dir, &store);
    }
}

fn post_with_retries(
    post: &mut impl FnMut(&str, &str) -> Result<(), String>,
    endpoint: &str,
    body: &str,
) -> Result<usize, String> {
    let mut last_error = String::new();
    for attempt in 1..=POST_ATTEMPTS {
        match post(endpoint, body) {
            Ok(()) => return Ok(attempt),
            Err(error) => last_error = error,
        }
    }
    Err(if last_error.is_empty() {
        "delivery failed".to_owned()
    } else {
        last_error
    })
}

/// Deliver the oldest queued report after the owner's explicit approval.
pub fn approve_next(diagnostics: &Diagnostics) -> (i32, String) {
    approve_next_with(diagnostics, &mut post_https)
}

pub(crate) fn approve_next_with(
    diagnostics: &Diagnostics,
    post: &mut impl FnMut(&str, &str) -> Result<(), String>,
) -> (i32, String) {
    if effective_setting(diagnostics) == ErrorReportSetting::Off {
        return (0, "Error reports are off; nothing was sent.".to_owned());
    }
    let dir = diagnostics.dir();
    let mut store = read_store(dir);
    let Some(payload) = store.queue.first().cloned() else {
        return (0, "No crash report is queued.".to_owned());
    };
    let Some(endpoint) = resolve_endpoint(&store) else {
        return (
            2,
            "No receiver endpoint is configured; nothing was sent.".to_owned(),
        );
    };
    let body = payload_json(&payload);
    match post_with_retries(post, &endpoint, &body) {
        Ok(attempts) => {
            store.queue.remove(0);
            let _ = write_store(dir, &store);
            (
                1,
                format!("Sent the crash report to the configured receiver (attempt {attempts})."),
            )
        }
        Err(error) => (3, format!("Could not send the crash report: {error}")),
    }
}

/// Remove every queued report. Returns true when at least one was queued.
pub fn discard_queue(diagnostics: &Diagnostics) -> bool {
    let dir = diagnostics.dir();
    let mut store = read_store(dir);
    if store.queue.is_empty() {
        return false;
    }
    store.queue.clear();
    let _ = write_store(dir, &store);
    true
}

/// Send queued reports when the setting is Automatic and an endpoint is configured.
pub fn flush_automatic(diagnostics: &Diagnostics) -> FlushOutcome {
    flush_automatic_with(diagnostics, &mut post_https)
}

fn post_https(endpoint: &str, body: &str) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .timeout_connect(Some(Duration::from_secs(5)))
        .user_agent(concat!("CleanSlate/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let response = agent
        .post(endpoint)
        .header("Content-Type", "application/json")
        .send(body)
        .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(format!("receiver returned HTTP {status}"))
    }
}

pub(crate) fn flush_automatic_with(
    diagnostics: &Diagnostics,
    post: &mut impl FnMut(&str, &str) -> Result<(), String>,
) -> FlushOutcome {
    if effective_setting(diagnostics) != ErrorReportSetting::Automatic
        || !endpoint_configured(diagnostics)
    {
        return FlushOutcome::default();
    }
    let dir = diagnostics.dir();
    let mut store = read_store(dir);
    let Some(endpoint) = resolve_endpoint(&store) else {
        return FlushOutcome::default();
    };
    let mut outcome = FlushOutcome::default();
    while let Some(payload) = store.queue.first().cloned() {
        let body = payload_json(&payload);
        match post_with_retries(post, &endpoint, &body) {
            Ok(attempts) => {
                outcome.attempts += attempts;
                outcome.sent += 1;
                store.queue.remove(0);
                let _ = write_store(dir, &store);
            }
            Err(_) => {
                outcome.attempts += POST_ATTEMPTS;
                break;
            }
        }
    }
    outcome
}

/// Start a background flush at launch when Automatic and an endpoint are configured.
pub(super) fn maybe_flush_automatic(diagnostics: &Diagnostics) {
    if effective_setting(diagnostics) != ErrorReportSetting::Automatic
        || !endpoint_configured(diagnostics)
        || queued(diagnostics).is_empty()
    {
        return;
    }
    let dir = diagnostics.dir().to_path_buf();
    let _ = std::thread::Builder::new()
        .name("cleanslate-error-reports".into())
        .spawn(move || {
            let mut store = read_store(&dir);
            if store.setting != ErrorReportSetting::Automatic || forced_off() {
                return;
            }
            let Some(endpoint) = resolve_endpoint(&store) else {
                return;
            };
            if store.queue.is_empty() {
                return;
            }
            while let Some(payload) = store.queue.first().cloned() {
                let body = payload_json(&payload);
                let mut post = post_https;
                if post_with_retries(&mut post, &endpoint, &body).is_err() {
                    break;
                }
                store.queue.remove(0);
                let _ = write_store(&dir, &store);
            }
        });
}

// Global wrappers over the installed diagnostics used by the Blood window and FFI.

fn current_diagnostics() -> Option<std::sync::Arc<Diagnostics>> {
    current()
}

pub fn current_effective() -> ErrorReportSetting {
    current_diagnostics().map_or(ErrorReportSetting::Off, |diagnostics| {
        effective_setting(&diagnostics)
    })
}

pub fn current_forced_off() -> bool {
    forced_off()
}

pub fn current_endpoint_configured() -> bool {
    current_diagnostics().is_some_and(|diagnostics| endpoint_configured(&diagnostics))
}

pub fn current_queued_count() -> i32 {
    current_diagnostics().map_or(0, |diagnostics| {
        queued(&diagnostics).len().min(i32::MAX as usize) as i32
    })
}

pub fn current_has_pending() -> bool {
    current_effective() != ErrorReportSetting::Off && current_queued_count() > 0
}

pub fn current_payload_preview() -> String {
    current_diagnostics().map_or_else(
        || payload_json(&template_payload()),
        |diagnostics| payload_preview(&diagnostics),
    )
}

pub fn current_status_text() -> String {
    current_diagnostics().map_or_else(
        || {
            if forced_off() {
                "Error reports are forced off by an environment setting. Nothing is collected, queued or sent."
                    .to_owned()
            } else {
                "Error reports are off. Nothing is collected or sent, and any queued report is deleted."
                    .to_owned()
            }
        },
        |diagnostics| status_text(&diagnostics),
    )
}

pub fn current_set_setting(setting: ErrorReportSetting) -> Result<ErrorReportSetting, String> {
    let Some(diagnostics) = current_diagnostics() else {
        return Err("Diagnostic storage is unavailable.".into());
    };
    set_setting(&diagnostics, setting)
}

pub fn current_approve_next() -> (i32, String) {
    match current_diagnostics() {
        Some(diagnostics) => approve_next(&diagnostics),
        None => (0, "Diagnostic storage is unavailable.".into()),
    }
}

pub fn current_discard_queue() -> bool {
    current_diagnostics().is_some_and(|diagnostics| discard_queue(&diagnostics))
}

pub fn current_queued_signature() -> Option<String> {
    let diagnostics = current_diagnostics()?;
    queued(&diagnostics)
        .first()
        .map(|payload| payload.signature.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::{NameKind, read_crash_record};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    const FIXTURE_RECORDING: &str = r"C:\Users\AliceW\Music\The Secret Show\episode 42.wav";
    const FIXTURE_PROJECT: &str =
        r"C:\Users\AliceW\Documents\Private Client\interview-notes.cleanslate";
    const FIXTURE_TOKEN: &str = "ghp_1234567890abcdefghijklmnopqrstuvwxyz";
    const PRIVATE_STRINGS: &[&str] = &[
        "AliceW",
        "Secret Show",
        "episode 42",
        "Private Client",
        "interview-notes",
        FIXTURE_TOKEN,
        "private panic message marker",
        "PRIVATE FORM TEXT",
    ];
    const ALLOWED_FIELDS: &[&str] = &[
        "error_class",
        "signature",
        "app_frames",
        "app_version",
        "commit",
        "os",
        "arch",
    ];

    fn temp_dir(name: &str) -> PathBuf {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanslate-error-reports-{name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sensitive_message() -> String {
        format!(
            "private panic message marker at {FIXTURE_RECORDING} project {FIXTURE_PROJECT} \
             token {FIXTURE_TOKEN} for AliceW The Secret Show"
        )
    }

    fn record_sensitive_crash(diagnostics: &Diagnostics) -> CrashRecord {
        diagnostics.register_name(NameKind::Recording, "The Secret Show");
        let path = diagnostics
            .record_fatal("startup", &sensitive_message())
            .expect("crash record");
        read_crash_record(&path).expect("readable crash record")
    }

    fn assert_no_private(text: &str) {
        for private in PRIVATE_STRINGS {
            assert!(
                !text.contains(private),
                "private value {private} leaked: {text}"
            );
        }
    }

    #[test]
    fn setting_defaults_to_off_persists_and_off_drops_the_queue() {
        let dir = temp_dir("persist");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        assert_eq!(saved_setting(&diagnostics), ErrorReportSetting::Off);
        assert_eq!(effective_setting(&diagnostics), ErrorReportSetting::Off);
        assert_eq!(queued(&diagnostics).len(), 0);

        record_sensitive_crash(&diagnostics);
        assert_eq!(
            queued(&diagnostics).len(),
            0,
            "off must not collect reports"
        );

        assert_eq!(
            set_setting(&diagnostics, ErrorReportSetting::AskMe).unwrap(),
            ErrorReportSetting::AskMe
        );
        record_sensitive_crash(&diagnostics);
        assert_eq!(queued(&diagnostics).len(), 1);
        drop(diagnostics);

        let reopened = Diagnostics::open(&dir).unwrap();
        assert_eq!(saved_setting(&reopened), ErrorReportSetting::AskMe);
        assert_eq!(queued(&reopened).len(), 1, "queue survives restart");

        set_setting(&reopened, ErrorReportSetting::Off).unwrap();
        assert_eq!(queued(&reopened).len(), 0, "off drops the queue");
        drop(reopened);

        let after = Diagnostics::open(&dir).unwrap();
        assert_eq!(saved_setting(&after), ErrorReportSetting::Off);
        assert_eq!(queued(&after).len(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn queue_is_capped_and_payload_has_only_allowed_fields() {
        let dir = temp_dir("payload");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        set_setting(&diagnostics, ErrorReportSetting::AskMe).unwrap();
        for _ in 0..(QUEUE_LIMIT + 5) {
            record_sensitive_crash(&diagnostics);
        }
        let reports = queued(&diagnostics);
        assert_eq!(reports.len(), QUEUE_LIMIT, "queue respects its cap");
        let preview = payload_preview(&diagnostics);
        assert_eq!(preview, payload_json(&reports[0]), "preview is exact");

        let value: serde_json::Value = serde_json::from_str(&preview).unwrap();
        let object = value.as_object().unwrap();
        for key in object.keys() {
            assert!(
                ALLOWED_FIELDS.contains(&key.as_str()),
                "unexpected payload field {key}"
            );
        }
        for required in [
            "error_class",
            "signature",
            "app_frames",
            "app_version",
            "os",
            "arch",
        ] {
            assert!(object.contains_key(required), "missing {required}");
        }
        assert_eq!(object["error_class"], "startup");
        assert_eq!(object["signature"].as_str().unwrap().len(), 64);
        assert_eq!(object["app_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(object["os"], std::env::consts::OS);
        assert_eq!(object["arch"], std::env::consts::ARCH);
        assert_no_private(&preview);
        for text in [
            "\"message\"",
            "\"backtrace\"",
            "\"location\"",
            "\"breadcrumbs\"",
            "\"pid\"",
            "\"timestamp\"",
            "\"tag\"",
            "\"steps\"",
            "\"actual\"",
            "PRIVATE FORM TEXT",
        ] {
            assert!(
                !preview.contains(text),
                "unexpected field/text {text} in {preview}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_equals_the_posted_body_and_approval_needs_an_endpoint() {
        let dir = temp_dir("post");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        set_setting(&diagnostics, ErrorReportSetting::AskMe).unwrap();
        record_sensitive_crash(&diagnostics);
        record_sensitive_crash(&diagnostics);
        let preview = payload_preview(&diagnostics);

        let mut calls = 0usize;
        let (code, _) = approve_next_with(&diagnostics, &mut |_, _| {
            calls += 1;
            Ok(())
        });
        assert_eq!(code, 2, "unconfigured approval sends nothing");
        assert_eq!(calls, 0, "no network attempt without an endpoint");
        assert_eq!(queued(&diagnostics).len(), 2);

        set_endpoint(&diagnostics, Some("https://reports.example.invalid/crash")).unwrap();
        let mut bodies = Vec::new();
        let (code, _) = approve_next_with(&diagnostics, &mut |endpoint, body| {
            assert_eq!(endpoint, "https://reports.example.invalid/crash");
            bodies.push(body.to_owned());
            Ok(())
        });
        assert_eq!(code, 1);
        assert_eq!(bodies, vec![preview], "posted body equals the preview");
        assert_no_private(&bodies[0]);
        assert_eq!(
            queued(&diagnostics).len(),
            1,
            "one report approved at a time"
        );

        let (code, _) = approve_next_with(&diagnostics, &mut |_, _| Err("offline".into()));
        assert_eq!(code, 3);
        assert_eq!(
            queued(&diagnostics).len(),
            1,
            "failed delivery stays queued"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn automatic_posts_with_bounded_retries_and_only_when_configured() {
        let dir = temp_dir("automatic");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        record_sensitive_crash(&diagnostics);

        let mut calls = 0usize;
        let off = flush_automatic_with(&diagnostics, &mut |_, _| {
            calls += 1;
            Ok(())
        });
        assert_eq!(off, FlushOutcome::default());
        assert_eq!(calls, 0, "off makes no network attempt");

        set_setting(&diagnostics, ErrorReportSetting::AskMe).unwrap();
        record_sensitive_crash(&diagnostics);
        let ask = flush_automatic_with(&diagnostics, &mut |_, _| {
            calls += 1;
            Ok(())
        });
        assert_eq!(ask, FlushOutcome::default());
        assert_eq!(calls, 0, "ask me never sends without approval");

        set_setting(&diagnostics, ErrorReportSetting::Automatic).unwrap();
        let unconfigured = flush_automatic_with(&diagnostics, &mut |_, _| {
            calls += 1;
            Ok(())
        });
        assert_eq!(unconfigured, FlushOutcome::default());
        assert_eq!(calls, 0, "no endpoint makes no network attempt");

        set_endpoint(&diagnostics, Some("https://reports.example.invalid/crash")).unwrap();
        record_sensitive_crash(&diagnostics);
        let queued_before = queued(&diagnostics).len();
        let mut attempts = 0usize;
        let sent = flush_automatic_with(&diagnostics, &mut |_, _| {
            attempts += 1;
            Ok(())
        });
        assert_eq!(attempts, queued_before, "one attempt per queued report");
        assert_eq!(sent.sent, queued_before);
        assert_eq!(queued(&diagnostics).len(), 0);

        record_sensitive_crash(&diagnostics);
        let mut failing = 0usize;
        let failed = flush_automatic_with(&diagnostics, &mut |_, _| {
            failing += 1;
            Err("offline".into())
        });
        assert_eq!(failed.attempts, POST_ATTEMPTS, "retries are bounded");
        assert_eq!(failing, POST_ATTEMPTS);
        assert_eq!(failed.sent, 0);
        assert_eq!(queued(&diagnostics).len(), 1, "failed report stays queued");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn env_overrides_force_off_and_drop_the_queue() {
        assert!(forced_off_from(Some("off"), None));
        assert!(forced_off_from(Some("OFF"), None));
        assert!(forced_off_from(None, Some("1")));
        assert!(forced_off_from(Some("automatic"), Some("1")));
        assert!(!forced_off_from(Some("automatic"), Some("0")));
        assert!(!forced_off_from(None, None));
        assert_eq!(
            effective_setting_from(ErrorReportSetting::Automatic, Some("off"), None),
            ErrorReportSetting::Off
        );
        assert_eq!(
            effective_setting_from(ErrorReportSetting::AskMe, None, Some("1")),
            ErrorReportSetting::Off
        );
        assert_eq!(
            effective_setting_from(ErrorReportSetting::AskMe, None, None),
            ErrorReportSetting::AskMe
        );

        // Prune/enforce with the real override set drops queued reports.
        let dir = temp_dir("env");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        set_setting(&diagnostics, ErrorReportSetting::AskMe).unwrap();
        record_sensitive_crash(&diagnostics);
        assert_eq!(queued(&diagnostics).len(), 1);
        let path = store_path(&dir);
        let mut store: ErrorReportStore =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(store.queue.len(), 1);
        // Simulate effective Off by writing setting Off and enforcing.
        store.setting = ErrorReportSetting::Off;
        write_store(&dir, &store).unwrap();
        enforce(&diagnostics);
        store = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(store.queue.is_empty(), "enforce drops queue when off");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn endpoint_validation_requires_https_and_status_explains_local_only() {
        assert_eq!(
            validate_endpoint(" https://reports.example.invalid/crash "),
            Some("https://reports.example.invalid/crash".into())
        );
        for invalid in [
            "",
            "http://reports.example.invalid/crash",
            "https://",
            "https://user@reports.example.invalid/crash",
            "https://reports.example.invalid/crash path",
            "reports.example.invalid",
        ] {
            assert!(validate_endpoint(invalid).is_none(), "{invalid}");
        }

        let dir = temp_dir("status");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        let off = status_text(&diagnostics);
        assert!(off.contains("off") && off.contains("Nothing is collected or sent"));
        set_setting(&diagnostics, ErrorReportSetting::Automatic).unwrap();
        let automatic = status_text(&diagnostics);
        assert!(
            automatic.contains("No receiver endpoint is configured")
                && automatic.contains("behaves like Ask me")
                && automatic.contains("nothing is sent"),
            "{automatic}"
        );
        set_endpoint(&diagnostics, Some("http://insecure.invalid")).unwrap_err();
        assert!(set_endpoint(&diagnostics, Some("https://reports.example.invalid")).is_ok());
        assert!(endpoint_configured(&diagnostics));
        assert!(status_text(&diagnostics).contains("configured receiver"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn discard_removes_queued_reports() {
        let dir = temp_dir("discard");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        set_setting(&diagnostics, ErrorReportSetting::AskMe).unwrap();
        assert!(!discard_queue(&diagnostics));
        record_sensitive_crash(&diagnostics);
        assert_eq!(queued(&diagnostics).len(), 1);
        assert!(discard_queue(&diagnostics));
        assert!(queued(&diagnostics).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
