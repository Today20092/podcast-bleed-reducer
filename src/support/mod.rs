//! Private local diagnostics: a redacted rotating log, breadcrumb ring buffer and crash
//! records for panics and fatal startup errors.
//!
//! Everything is written under `<app data>/diagnostics/` and redacted before it reaches
//! disk. Nothing here sends anything anywhere; later bundle and report features read
//! these files and hand a preview to the user first.
mod bundle;
pub mod error_reports;
mod recovery;
mod redact;
pub mod report;

pub use bundle::{
    BUNDLE_FORMAT_VERSION, BUNDLE_LOG_MAX_BYTES, BUNDLE_MAX_BYTES, BundleFile, DiagnosticBundle,
    build_bundle, cli, version_info, version_info_with_graphics,
};
pub use recovery::{PROMPT_MESSAGE, RecoveryPrompt, begin_run, finish_clean};

use std::{
    backtrace::Backtrace,
    collections::VecDeque,
    fmt::Write as _,
    fs, io,
    io::Write as _,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Once, OnceLock, PoisonError, atomic::AtomicBool},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

pub use redact::NameKind;
use redact::Redactor;

/// Largest single log file. The current file rotates to `clean.log.1` before passing this.
pub const LOG_MAX_BYTES: u64 = 256 * 1024;
/// Current log plus its rotated copies (`clean.log`, `clean.log.1`, `clean.log.2`).
pub const LOG_MAX_FILES: usize = 3;
/// Recent high-level actions kept in memory and copied into crash records.
pub const BREADCRUMB_LIMIT: usize = 64;
/// Oldest crash records beyond this count are pruned.
pub const CRASH_MAX_FILES: usize = 20;
/// Crash records older than this are pruned.
pub const CRASH_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);

const LOG_NAME: &str = "clean.log";
const CRASH_SUFFIX: &str = ".json";
const CRASH_PREFIX: &str = "crash-";
const CRASH_DIR: &str = "crashes";
const RAW_MESSAGE_LIMIT: usize = 32 * 1024;
const CRASH_MESSAGE_LIMIT: usize = 8 * 1024;
const LOG_MESSAGE_LIMIT: usize = 4 * 1024;
const RAW_BACKTRACE_LIMIT: usize = 128 * 1024;
const CRASH_BACKTRACE_LIMIT: usize = 64 * 1024;
const APP_FRAME_LIMIT: usize = 20;
const FRAME_LIMIT: usize = 512;
const LABEL_LIMIT: usize = 120;

static GLOBAL: OnceLock<Option<Arc<Diagnostics>>> = OnceLock::new();
static PANIC_HOOK: Once = Once::new();

thread_local! {
    static ACTIONS: std::cell::RefCell<Vec<(&'static str, Instant)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

impl LogLevel {
    fn as_str(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

/// One high-level action and its outcome. Contains no user text, paths or file contents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Breadcrumb {
    /// Milliseconds since diagnostics started.
    pub elapsed_ms: u64,
    pub kind: String,
    pub outcome: String,
    pub duration_ms: Option<u64>,
}

/// Local crash record. The message, backtrace and breadcrumbs are already redacted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrashRecord {
    pub schema_version: u8,
    pub timestamp: String,
    pub app_version: String,
    pub version_family: String,
    pub commit: Option<String>,
    pub tag: Option<String>,
    pub os: String,
    pub arch: String,
    pub error_class: String,
    pub message: String,
    pub location: Option<String>,
    /// Hash of version family, error class and crash site. Stable for the same site.
    pub signature: String,
    /// Application frames only. Ticket 07 may share these with the signature and class.
    pub app_frames: Vec<String>,
    /// Full redacted stack. Stays local.
    pub backtrace: String,
    pub breadcrumbs: Vec<Breadcrumb>,
    pub pid: u32,
}

struct LogState {
    path: PathBuf,
    size: u64,
}

/// The single owner of local diagnostic files. Later bundle/report code reads from it.
pub struct Diagnostics {
    dir: PathBuf,
    started: Instant,
    redactor: Redactor,
    log: Mutex<LogState>,
    breadcrumbs: Mutex<VecDeque<Breadcrumb>>,
    session_started: AtomicBool,
}

impl Diagnostics {
    /// Open (or create) a diagnostics folder and prune old files.
    pub fn open(dir: impl AsRef<Path>) -> io::Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir)?;
        let log_path = dir.join(LOG_NAME);
        let size = fs::metadata(&log_path).map(|meta| meta.len()).unwrap_or(0);
        let diagnostics = Self {
            dir,
            started: Instant::now(),
            redactor: Redactor::from_environment(),
            log: Mutex::new(LogState {
                path: log_path,
                size,
            }),
            breadcrumbs: Mutex::new(VecDeque::new()),
            session_started: AtomicBool::new(false),
        };
        diagnostics.prune();
        {
            let mut log = diagnostics
                .log
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if log.size >= LOG_MAX_BYTES {
                rotate_logs(&diagnostics.dir);
                log.size = 0;
            }
        }
        Ok(diagnostics)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn crashes_dir(&self) -> PathBuf {
        self.dir.join(CRASH_DIR)
    }

    pub fn redact(&self, text: &str) -> String {
        self.redactor.redact(text)
    }

    /// Teach redaction a recording or project name known by the app.
    pub fn register_name(&self, kind: NameKind, name: &str) {
        self.redactor.add_name(kind, name);
    }

    /// Append a redacted line to the rotating log.
    pub fn log(&self, level: LogLevel, category: &str, message: &str) {
        let category = self.label(category, 32, "general");
        let message = self.redactor.redact(&bound(message, RAW_MESSAGE_LIMIT));
        let message = single_line(&bound(&message, LOG_MESSAGE_LIMIT));
        let mut line = String::new();
        let _ = writeln!(
            line,
            "{} [{}] [{}] {}",
            utc_iso_now(),
            level.as_str(),
            category,
            message
        );
        self.write_log_line(&line);
    }

    /// Record one high-level action. `kind` and `outcome` are short labels, never free text.
    pub fn breadcrumb(&self, kind: &str, outcome: &str, duration: Option<Duration>) {
        let kind = self.label(kind, LABEL_LIMIT, "action");
        let outcome = self.label(outcome, LABEL_LIMIT, "");
        let entry = Breadcrumb {
            elapsed_ms: millis(self.started.elapsed()),
            kind,
            outcome,
            duration_ms: duration.map(millis),
        };
        let mut breadcrumbs = self
            .breadcrumbs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        breadcrumbs.push_back(entry);
        while breadcrumbs.len() > BREADCRUMB_LIMIT {
            breadcrumbs.pop_front();
        }
    }

    pub fn breadcrumbs(&self) -> Vec<Breadcrumb> {
        self.breadcrumbs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    fn label(&self, value: &str, limit: usize, fallback: &str) -> String {
        let redacted = self.redactor.redact(value);
        let clean: String = redacted
            .chars()
            .filter(|ch| !ch.is_control())
            .take(limit)
            .collect();
        let clean = clean.trim();
        if clean.is_empty() {
            fallback.to_owned()
        } else {
            clean.to_owned()
        }
    }

    fn write_log_line(&self, line: &str) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        let length = line.len() as u64;
        if log.size > 0 && log.size.saturating_add(length) > LOG_MAX_BYTES {
            rotate_logs(&self.dir);
            log.size = 0;
        }
        let written = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log.path)
            .and_then(|mut file| file.write_all(line.as_bytes()));
        if written.is_ok() {
            log.size = log.size.saturating_add(length);
        }
    }

    /// Report an explicit fatal error (startup failure, broken engine) and capture a stack.
    #[track_caller]
    pub fn record_fatal(&self, error_class: &str, message: &str) -> Option<PathBuf> {
        let caller = std::panic::Location::caller().to_string();
        let backtrace = Backtrace::force_capture().to_string();
        self.write_crash(error_class, message, &backtrace, None, Some(&caller))
    }

    fn record_panic(
        &self,
        message: &str,
        site: Option<&str>,
        location: Option<&str>,
    ) -> Option<PathBuf> {
        let backtrace = Backtrace::force_capture().to_string();
        self.write_crash("panic", message, &backtrace, site, location)
    }

    fn write_crash(
        &self,
        error_class: &str,
        message: &str,
        raw_backtrace: &str,
        panic_site: Option<&str>,
        raw_location: Option<&str>,
    ) -> Option<PathBuf> {
        let class = self.label(error_class, 64, "error").to_ascii_lowercase();
        let message = self.redactor.redact(&bound(message, RAW_MESSAGE_LIMIT));
        let message = bound(&message, CRASH_MESSAGE_LIMIT);
        let backtrace = self
            .redactor
            .redact(&bound(raw_backtrace, RAW_BACKTRACE_LIMIT));
        let backtrace = bound(&backtrace, CRASH_BACKTRACE_LIMIT);
        let frames = parse_frames(&backtrace);
        let mut app_frames: Vec<String> = frames
            .into_iter()
            .filter(|frame| is_app_frame(frame))
            .map(|frame| bound(&frame, FRAME_LIMIT))
            .take(APP_FRAME_LIMIT)
            .collect();
        let location = raw_location.map(|location| bound(&self.redactor.redact(location), 300));
        if app_frames.is_empty() {
            // Release packages have no symbols. Name the source line instead, or no shared report
            // says where the app failed. Signatures ignore the part after " | at ".
            let source = normalize_slashes(location.as_deref().unwrap_or("unknown"));
            app_frames.push(format!("0: rust_app::support::crash_record | at {source}"));
        }
        let site = if let Some(site) = panic_site {
            normalize_slashes(&self.redactor.redact(site))
        } else if let Some(symbol) = app_frames.first().map(|frame| frame_symbol(frame)) {
            symbol.to_owned()
        } else {
            message.clone()
        };
        let version = env!("CARGO_PKG_VERSION");
        let version_family = version_family(version);
        let signature = crash_signature(&version_family, &class, &site, &app_frames, &message);
        let (commit, tag) = build_identity();
        let record = CrashRecord {
            schema_version: 1,
            timestamp: utc_iso_now(),
            app_version: version.to_owned(),
            version_family,
            commit,
            tag,
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            error_class: class,
            message,
            location,
            signature: signature.clone(),
            app_frames,
            backtrace,
            breadcrumbs: self.snapshot_breadcrumbs(),
            pid: std::process::id(),
        };
        let bytes = serde_json::to_vec_pretty(&record).ok()?;
        let crashes = self.crashes_dir();
        fs::create_dir_all(&crashes).ok()?;
        let stamp = utc_stamp_millis(SystemTime::now());
        let short_signature = signature.get(..12).unwrap_or(&signature);
        for attempt in 0..16_u32 {
            let name = format!(
                "{CRASH_PREFIX}{stamp}-{}-{attempt}-{short_signature}{CRASH_SUFFIX}",
                std::process::id()
            );
            let path = crashes.join(name);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    if file.write_all(&bytes).is_err() {
                        let _ = fs::remove_file(&path);
                        return None;
                    }
                    error_reports::queue_crash(self, &record);
                    return Some(path);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(_) => return None,
            }
        }
        None
    }

    fn snapshot_breadcrumbs(&self) -> Vec<Breadcrumb> {
        match self.breadcrumbs.try_lock() {
            Ok(breadcrumbs) => breadcrumbs.iter().cloned().collect(),
            Err(std::sync::TryLockError::Poisoned(error)) => {
                error.into_inner().iter().cloned().collect()
            }
            Err(std::sync::TryLockError::WouldBlock) => Vec::new(),
        }
    }

    /// Delete logs and crash records beyond the caps and old crash records.
    pub fn prune(&self) {
        self.prune_logs();
        self.prune_crashes();
        recovery::prune_marker(self);
        error_reports::enforce(self);
    }

    fn prune_logs(&self) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let Some(index) = name.strip_prefix("clean.log.") else {
                continue;
            };
            let Ok(number) = index.parse::<usize>() else {
                continue;
            };
            if number >= LOG_MAX_FILES {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    fn prune_crashes(&self) {
        let dir = self.crashes_dir();
        let Ok(entries) = fs::read_dir(&dir) else {
            return;
        };
        let mut crashes: Vec<(String, PathBuf, i64)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_str()?.to_owned();
                if !name.starts_with(CRASH_PREFIX) || !name.ends_with(CRASH_SUFFIX) {
                    return None;
                }
                let path = entry.path();
                let millis = crash_timestamp_millis(&name).unwrap_or_else(|| {
                    fs::metadata(&path)
                        .ok()
                        .and_then(|meta| meta.modified().ok())
                        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                        .map(|age| age.as_millis() as i64)
                        .unwrap_or(i64::MAX)
                });
                Some((name, path, millis))
            })
            .collect();
        crashes.sort_by(|a, b| a.0.cmp(&b.0));
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|age| age.as_millis() as i64)
            .unwrap_or(0);
        let max_age = CRASH_MAX_AGE.as_millis() as i64;
        let mut kept = Vec::new();
        for (name, path, millis) in crashes {
            if now.saturating_sub(millis) > max_age {
                let _ = fs::remove_file(&path);
            } else {
                kept.push((name, path));
            }
        }
        if kept.len() > CRASH_MAX_FILES {
            let remove = kept.len() - CRASH_MAX_FILES;
            for (_, path) in kept.drain(..remove) {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// Crash record files, newest first.
    pub fn crash_files(&self) -> Vec<PathBuf> {
        let dir = self.crashes_dir();
        let Ok(entries) = fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut files: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_str()?.to_owned();
                (name.starts_with(CRASH_PREFIX) && name.ends_with(CRASH_SUFFIX))
                    .then(|| (name, entry.path()))
            })
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        files.into_iter().map(|(_, path)| path).collect()
    }
}

/// Read one crash record written by [`Diagnostics`].
pub fn read_crash_record(path: &Path) -> Option<CrashRecord> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// Install diagnostics and panic/fatal hooks at the default app data location.
/// Calling it again is harmless.
pub fn install() {
    initialize(default_dir());
}

/// Install diagnostics in a specific folder. First call wins; later calls are harmless.
pub fn install_in(dir: &Path) {
    initialize(Some(dir.to_path_buf()));
}

pub fn is_installed() -> bool {
    GLOBAL.get().and_then(Option::as_ref).is_some()
}

/// The installed diagnostics instance, if any.
pub fn current() -> Option<Arc<Diagnostics>> {
    GLOBAL.get().and_then(Option::as_ref).cloned()
}

fn default_dir() -> Option<PathBuf> {
    crate::storage::root()
        .ok()
        .map(|root| root.join("diagnostics"))
}

fn initialize(dir: Option<PathBuf>) -> Option<Arc<Diagnostics>> {
    let mut created = false;
    let value = GLOBAL.get_or_init(|| {
        created = true;
        dir.and_then(|dir| Diagnostics::open(dir).ok())
            .map(Arc::new)
    });
    install_panic_hook();
    if created && let Some(diagnostics) = value {
        diagnostics.log(
            LogLevel::Info,
            "app",
            &format!(
                "CleanSlate {} started ({}/{})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        );
        diagnostics.breadcrumb("app", "started", None);
    }
    value.clone()
}

fn install_panic_hook() {
    PANIC_HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Some(diagnostics) = GLOBAL.get().and_then(Option::as_ref) {
                let message = panic_message(info.payload());
                let site = info
                    .location()
                    .map(|location| format!("{}:{}", location.file(), location.line()));
                let location = info.location().map(|location| {
                    format!(
                        "{}:{}:{}",
                        location.file(),
                        location.line(),
                        location.column()
                    )
                });
                diagnostics.record_panic(&message, site.as_deref(), location.as_deref());
            }
            previous(info);
        }));
    });
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "non-string panic payload".to_owned()
    }
}

/// Global convenience logging; no-op until [`install`] runs at a GUI entry point.
pub fn log(level: LogLevel, category: &str, message: &str) {
    if let Some(diagnostics) = current() {
        diagnostics.log(level, category, message);
    }
}

/// Global convenience breadcrumb; no-op until [`install`] runs at a GUI entry point.
pub fn breadcrumb(kind: &str, outcome: &str, duration: Option<Duration>) {
    if let Some(diagnostics) = current() {
        diagnostics.breadcrumb(kind, outcome, duration);
    }
}

/// Global explicit fatal-error record; no-op until [`install`] runs at a GUI entry point.
#[track_caller]
pub fn record_fatal(error_class: &str, message: &str) -> Option<PathBuf> {
    current()?.record_fatal(error_class, message)
}

/// Tell the installed redactor a loaded project or recording name.
pub fn register_name(kind: NameKind, name: &str) {
    if let Some(diagnostics) = current() {
        diagnostics.register_name(kind, name);
    }
}

/// Remember when a high-level action started on this thread so its outcome gets a duration.
pub fn action_started(kind: &'static str) {
    ACTIONS.with(|actions| {
        let mut actions = actions.borrow_mut();
        actions.retain(|(existing, _)| *existing != kind);
        actions.push((kind, Instant::now()));
    });
}

/// Record the outcome and duration of an action started with [`action_started`].
pub fn action_finished(kind: &'static str, outcome: &str) -> bool {
    let started = ACTIONS.with(|actions| {
        let mut actions = actions.borrow_mut();
        let index = actions
            .iter()
            .rposition(|(existing, _)| *existing == kind)?;
        Some(actions.remove(index).1)
    });
    let Some(started) = started else {
        return false;
    };
    breadcrumb(kind, outcome, Some(started.elapsed()));
    true
}

fn rotate_logs(dir: &Path) {
    for index in (1..LOG_MAX_FILES).rev() {
        let from = if index == 1 {
            dir.join(LOG_NAME)
        } else {
            dir.join(format!("{LOG_NAME}.{}", index - 1))
        };
        let to = dir.join(format!("{LOG_NAME}.{index}"));
        if from.exists() {
            let _ = fs::remove_file(&to);
            let _ = fs::rename(&from, &to);
        }
    }
}

fn bound(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        text.to_owned()
    } else {
        text[..text.floor_char_boundary(limit)].to_owned()
    }
}

fn single_line(text: &str) -> String {
    text.replace('\r', "\\r").replace('\n', "\\n")
}

fn millis(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}

/// Version family keeps signatures stable across patch releases.
pub fn version_family(version: &str) -> String {
    let mut parts = version.split('.');
    match (parts.next(), parts.next()) {
        (Some(major), Some(minor)) => format!("{major}.{minor}"),
        _ => version.to_owned(),
    }
}

/// Grouping tag shown in reports, issue titles and issue bodies.
pub fn crash_tag(signature: &str) -> String {
    format!("[crash:{signature}]")
}

/// Prefilled GitHub issue title and body for a report, marking the crash signature when known.
pub fn issue_prefill(title: &str, body: &str, signature: Option<&str>) -> (String, String) {
    let Some(signature) = signature.map(str::trim).filter(|value| !value.is_empty()) else {
        return (title.to_owned(), body.to_owned());
    };
    let tag = crash_tag(signature);
    let title = title.trim();
    let title = if title.is_empty() {
        tag.clone()
    } else if title.starts_with(&tag) {
        title.to_owned()
    } else {
        format!("{tag} {title}")
    };
    let body = if body.contains(&tag) {
        body.to_owned()
    } else {
        let body = body.trim_end();
        if body.is_empty() {
            format!("### Crash signature\n\n{tag}\n")
        } else {
            format!("{body}\n\n### Crash signature\n\n{tag}\n")
        }
    };
    (title, body)
}

/// Stable crash signature from version family, error class, crash site, application stack
/// frames and normalized message kind. Addresses, offsets, symbol hashes and timestamps do
/// not change it.
pub fn crash_signature(
    version_family: &str,
    error_class: &str,
    site: &str,
    app_frames: &[String],
    message: &str,
) -> String {
    let site = normalize_signature_frame(site);
    let frames = app_frames
        .iter()
        .map(|frame| normalize_signature_frame(frame))
        .filter(|frame| !frame.is_empty())
        .take(APP_FRAME_LIMIT)
        .collect::<Vec<_>>()
        .join("\n");
    let kind = message_kind(message);
    crate::storage::sha256_hex(format!(
        "cleanslate-crash-v2\n{version_family}\n{error_class}\n{site}\n{frames}\n{kind}"
    ))
}

fn normalize_signature_frame(frame: &str) -> String {
    let symbol = frame.split(" | at ").next().unwrap_or(frame).trim();
    let symbol = symbol
        .split_once(':')
        .filter(|(index, _)| index.chars().all(|ch| ch.is_ascii_digit()))
        .map_or(symbol, |(_, rest)| rest.trim());
    let text = normalize_slashes(symbol);
    let text = replace_timestamps(&text);
    let text = replace_hex_literals(&text);
    let text = strip_symbol_hash(&text);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn message_kind(message: &str) -> String {
    let text = replace_timestamps(message);
    let text = replace_hex_literals(&text);
    let mut out = String::new();
    let mut in_digits = false;
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            if !in_digits {
                out.push_str("<n>");
                in_digits = true;
            }
        } else {
            in_digits = false;
            out.push(ch);
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    bound(&collapsed, 200)
}

fn replace_hex_literals(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let is_hex = bytes[index..].starts_with(b"0x") || bytes[index..].starts_with(b"0X");
        if is_hex {
            let start = index;
            index += 2;
            while index < bytes.len() && bytes[index].is_ascii_hexdigit() {
                index += 1;
            }
            if index > start + 2 {
                out.push_str("<addr>");
                continue;
            }
            out.push_str(&text[start..index]);
            continue;
        }
        let ch = text[index..].chars().next().expect("char boundary");
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn strip_symbol_hash(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find("::h") {
        let after = index + 3;
        let hash_len = rest[after..]
            .bytes()
            .take_while(|byte| byte.is_ascii_hexdigit())
            .count();
        if (8..=20).contains(&hash_len) {
            out.push_str(&rest[..index]);
            rest = &rest[after + hash_len..];
        } else {
            out.push_str(&rest[..after]);
            rest = &rest[after..];
        }
    }
    out.push_str(rest);
    if let Some(index) = out.find(".llvm.") {
        out.truncate(index);
    }
    out
}

fn replace_timestamps(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        if text.as_bytes()[index].is_ascii_digit()
            && let Some(length) = timestamp_len(&text[index..])
        {
            out.push_str("<timestamp>");
            index += length;
            continue;
        }
        let ch = text[index..].chars().next().expect("char boundary");
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

fn timestamp_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let digit = |index: usize| bytes.get(index).is_some_and(u8::is_ascii_digit);
    // Date or date-time: YYYY-MM-DD[T HH:MM:SS(.fff)?Z|+HH:MM].
    if digit(0) && digit(1) && digit(2) && digit(3) && bytes.get(4) == Some(&b'-') {
        if !(digit(5) && digit(6) && bytes.get(7) == Some(&b'-') && digit(8) && digit(9)) {
            return None;
        }
        let mut length = 10;
        if matches!(bytes.get(10), Some(b'T' | b't' | b' ')) && digit(11) && digit(12) {
            let time_len = clock_len(&bytes[11..])?;
            length = 11 + time_len;
            if bytes.get(length) == Some(&b'.') {
                let mut fraction = length + 1;
                while digit(fraction) {
                    fraction += 1;
                }
                if fraction > length + 1 {
                    length = fraction;
                }
            }
            if matches!(bytes.get(length), Some(b'Z' | b'z')) {
                length += 1;
            } else if matches!(bytes.get(length), Some(b'+' | b'-'))
                && digit(length + 1)
                && digit(length + 2)
                && bytes.get(length + 3) == Some(&b':')
                && digit(length + 4)
                && digit(length + 5)
            {
                length += 6;
            }
        }
        return Some(length);
    }
    // Time only: HH:MM:SS.
    let time_len = clock_len(bytes)?;
    Some(time_len)
}

fn clock_len(bytes: &[u8]) -> Option<usize> {
    let digit = |index: usize| bytes.get(index).is_some_and(u8::is_ascii_digit);
    if digit(0)
        && digit(1)
        && bytes.get(2) == Some(&b':')
        && digit(3)
        && digit(4)
        && bytes.get(5) == Some(&b':')
        && digit(6)
        && digit(7)
    {
        Some(8)
    } else {
        None
    }
}

fn build_identity() -> (Option<String>, Option<String>) {
    let commit = std::env::var("CLEANSLATE_SOURCE_COMMIT")
        .ok()
        .or_else(|| option_env!("CLEANSLATE_BUILD_COMMIT").map(str::to_owned))
        .or_else(package_manifest_commit)
        .and_then(|value| identity_field(&value, 80));
    let tag = std::env::var("CLEANSLATE_RELEASE_TAG")
        .ok()
        .or_else(|| option_env!("CLEANSLATE_BUILD_TAG").map(str::to_owned))
        .and_then(|value| identity_field(&value, 40));
    (commit, tag)
}

fn package_manifest_commit() -> Option<String> {
    let value = package_manifest()?;
    value.get("commit")?.as_str().map(str::to_owned)
}

fn package_manifest() -> Option<serde_json::Value> {
    let exe = std::env::current_exe().ok()?;
    let manifest = exe.parent()?.join("package-manifest.json");
    let bytes = fs::read(manifest).ok()?;
    if bytes.len() > 512 * 1024 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn identity_field(value: &str, limit: usize) -> Option<String> {
    let clean: String = value
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        .take(limit)
        .collect();
    (!clean.is_empty()).then_some(clean)
}

fn normalize_slashes(path: &str) -> String {
    path.replace('\\', "/")
}

fn parse_frames(backtrace: &str) -> Vec<String> {
    let mut frames = Vec::new();
    let mut current: Option<String> = None;
    for line in backtrace.lines() {
        let trimmed = line.trim();
        if is_frame_header(trimmed) {
            if let Some(frame) = current.take() {
                frames.push(frame);
            }
            current = Some(trimmed.to_owned());
        } else if let Some(frame) = current.as_mut()
            && trimmed.starts_with("at ")
        {
            frame.push_str(" | ");
            frame.push_str(trimmed);
        }
    }
    if let Some(frame) = current {
        frames.push(frame);
    }
    frames
}

fn is_frame_header(trimmed: &str) -> bool {
    let Some((number, rest)) = trimmed.split_once(':') else {
        return false;
    };
    !number.is_empty()
        && number.bytes().all(|byte| byte.is_ascii_digit())
        && !rest.trim().is_empty()
}

fn frame_symbol(frame: &str) -> &str {
    let header = frame.split(" | ").next().unwrap_or(frame);
    match header.split_once(':') {
        Some((number, rest))
            if !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            rest.trim()
        }
        _ => header.trim(),
    }
}

fn is_app_frame(frame: &str) -> bool {
    let symbol = frame_symbol(frame);
    if symbol.contains("rust_app::") || symbol.contains("cleanslate_") {
        return true;
    }
    frame.split(" | at ").nth(1).is_some_and(|location| {
        let location = normalize_slashes(location.trim().trim_start_matches("at "));
        let location = location.trim_start_matches("./");
        location.starts_with("src/")
            || location.starts_with("crates/")
            || location.starts_with("tests/")
    })
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = (year - era * 400) as u64;
    let month_prime = if month > 2 { month - 3 } else { month + 9 } as u64;
    let day_of_year = (153 * month_prime + 2) / 5 + u64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era as i64 - 719_468
}

fn utc_parts(time: SystemTime) -> (i64, u32, u32, u64, u64, u64) {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map(|age| age.as_secs() as i64)
        .unwrap_or(0);
    let days = seconds.div_euclid(86_400);
    let seconds_of_day = seconds.rem_euclid(86_400) as u64;
    let (year, month, day) = civil_from_days(days);
    (
        year,
        month,
        day,
        seconds_of_day / 3600,
        (seconds_of_day % 3600) / 60,
        seconds_of_day % 60,
    )
}

fn utc_iso_now() -> String {
    let (year, month, day, hour, minute, second) = utc_parts(SystemTime::now());
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn utc_stamp_millis(time: SystemTime) -> String {
    let millis = time
        .duration_since(UNIX_EPOCH)
        .map(|age| age.as_millis() as i64)
        .unwrap_or(0);
    let days = millis.div_euclid(86_400_000);
    let remainder = millis.rem_euclid(86_400_000) as u64;
    let (year, month, day) = civil_from_days(days);
    let seconds = remainder / 1000;
    let millis_part = remainder % 1000;
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}{millis_part:03}Z",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

fn crash_timestamp_millis(name: &str) -> Option<i64> {
    let stamp = name.strip_prefix(CRASH_PREFIX)?.split('-').next()?;
    let bytes = stamp.as_bytes();
    if bytes.len() != 19 || bytes[8] != b'T' || bytes[18] != b'Z' {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| -> Option<u32> {
        let text = stamp.get(range)?;
        text.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| text.parse::<u32>().ok())?
    };
    let year = digits(0..4)? as i64;
    let month = digits(4..6)?;
    let day = digits(6..8)?;
    let hour = digits(9..11)? as i64;
    let minute = digits(11..13)? as i64;
    let second = digits(13..15)? as i64;
    let millis = digits(15..18)? as i64;
    let days = days_from_civil(year, month, day);
    Some(days * 86_400_000 + (hour * 3600 + minute * 60 + second) * 1000 + millis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    const FIXTURE_WINDOWS_RECORDING: &str = r"C:\Users\AliceW\Music\The Secret Show\episode 42.wav";
    const FIXTURE_UNIX_RECORDING: &str = "/home/alicew/recordings/the-secret-show/episode 42.flac";
    const FIXTURE_WINDOWS_PROJECT: &str =
        r"C:\Users\AliceW\Documents\Private Client\interview-notes.cleanslate";
    const FIXTURE_UNIX_PROJECT: &str = "/Users/alicew/Documents/other-private.cleanslate";
    const FIXTURE_OTHER_PATH: &str = r"C:\Users\AliceW\Documents\Private Client\notes.txt";
    const FIXTURE_TOKEN: &str = "ghp_1234567890abcdefghijklmnopqrstuvwxyz";
    const PRIVATE_STRINGS: &[&str] = &[
        "AliceW",
        "alicew",
        "Secret Show",
        "secret-show",
        "episode 42",
        "Private Client",
        "interview-notes",
        "other-private",
        "notes.txt",
        FIXTURE_TOKEN,
    ];

    fn temp_dir(name: &str) -> PathBuf {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cleanslate-support-{name}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fixture_message() -> String {
        format!(
            "Could not open {FIXTURE_WINDOWS_RECORDING} or {FIXTURE_UNIX_RECORDING}; \
             project {FIXTURE_WINDOWS_PROJECT} or {FIXTURE_UNIX_PROJECT}; \
             notes {FIXTURE_OTHER_PATH}; user AliceW; token {FIXTURE_TOKEN}; \
             recording name The Secret Show"
        )
    }

    fn assert_no_private(text: &str) {
        for private in PRIVATE_STRINGS {
            assert!(
                !text.contains(private),
                "private value {private} leaked in: {text}"
            );
        }
    }

    #[test]
    fn logs_and_breadcrumbs_redact_before_writing() {
        let dir = temp_dir("redact");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        diagnostics.register_name(NameKind::Recording, "The Secret Show");
        let message = fixture_message();
        diagnostics.log(LogLevel::Info, "import", &message);
        // Standalone username after a path has taught the redactor this user.
        diagnostics.log(LogLevel::Warn, "project", "user AliceW clicked Save");
        diagnostics.breadcrumb("import", "finished", Some(Duration::from_millis(17)));
        diagnostics.breadcrumb("export", &message, Some(Duration::from_millis(9)));
        let fatal = diagnostics.record_fatal("startup", &message).unwrap();
        let fatal_record = read_crash_record(&fatal).unwrap();
        assert_eq!(fatal_record.error_class, "startup");
        assert!(fatal_record.signature.len() == 64);
        assert!(fatal_record.message.contains("<recording>"));
        assert!(fatal_record.message.contains("<project>"));
        assert!(fatal_record.message.contains("<path>"));
        assert!(fatal_record.message.contains("<user>"));
        assert!(fatal_record.message.contains("<token>"));
        assert_no_private(&fatal_record.message);

        let crumbs = diagnostics.breadcrumbs();
        assert_eq!(crumbs.len(), 2);
        assert_eq!(crumbs[0].kind, "import");
        assert_eq!(crumbs[0].outcome, "finished");
        assert_eq!(crumbs[0].duration_ms, Some(17));
        assert!(crumbs[0].elapsed_ms <= crumbs[1].elapsed_ms);
        assert!(
            crumbs[1].outcome.contains("<recording>") || crumbs[1].outcome.contains("<project>")
        );
        let crumbs_json = serde_json::to_string(&crumbs).unwrap();
        assert_no_private(&crumbs_json);

        let log_text = fs::read_to_string(dir.join(LOG_NAME)).unwrap();
        assert!(log_text.contains("[INFO] [import]"), "{log_text}");
        assert!(log_text.contains("<recording>"), "{log_text}");
        assert!(log_text.contains("<user>"), "{log_text}");
        assert_no_private(&log_text);
        let fatal_text = fs::read_to_string(fatal).unwrap();
        assert_no_private(&fatal_text);
        assert!(fatal_text.contains("\"breadcrumbs\""));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_rotates_within_size_and_file_caps() {
        let dir = temp_dir("rotate");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        let filler = "x".repeat(3900);
        for index in 0..400 {
            diagnostics.log(LogLevel::Info, "test", &format!("{index} {filler}"));
        }
        let mut log_files: Vec<PathBuf> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(LOG_NAME))
            })
            .collect();
        log_files.sort();
        assert!(log_files.len() >= 2, "expected rotation: {log_files:?}");
        assert!(log_files.len() <= LOG_MAX_FILES, "{log_files:?}");
        for path in &log_files {
            let size = fs::metadata(path).unwrap().len();
            assert!(size <= LOG_MAX_BYTES, "{} is {size} bytes", path.display());
        }
        let newest = fs::read_to_string(dir.join(LOG_NAME)).unwrap();
        assert!(newest.contains("399"), "latest line missing");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_prunes_rotated_logs_and_old_or_excess_crashes() {
        let dir = temp_dir("prune");
        for index in 1..=9 {
            fs::write(dir.join(format!("{LOG_NAME}.{index}")), b"old log").unwrap();
        }
        fs::write(dir.join(LOG_NAME), b"current log").unwrap();
        let crashes = dir.join(CRASH_DIR);
        fs::create_dir_all(&crashes).unwrap();
        fs::write(
            crashes.join("crash-20200101T000000000Z-1-0-000000000000.json"),
            b"{}",
        )
        .unwrap();
        let now = SystemTime::now();
        for index in 0..(CRASH_MAX_FILES + 7) {
            let stamp = utc_stamp_millis(now - Duration::from_secs(index as u64 + 1));
            let name = format!("crash-{stamp}-{}-0-{index:012}.json", std::process::id());
            fs::write(crashes.join(name), b"{}").unwrap();
        }
        let diagnostics = Diagnostics::open(&dir).unwrap();
        for index in 1..LOG_MAX_FILES {
            assert!(dir.join(format!("{LOG_NAME}.{index}")).exists());
        }
        for index in LOG_MAX_FILES..=9 {
            assert!(!dir.join(format!("{LOG_NAME}.{index}")).exists());
        }
        let files = diagnostics.crash_files();
        assert_eq!(files.len(), CRASH_MAX_FILES, "{files:?}");
        let names: Vec<String> = files
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert!(
            !names
                .iter()
                .any(|name| name.starts_with("crash-20200101T000000000Z")),
            "aged crash kept"
        );
        // The newest record survived; the oldest recent ones beyond the cap were removed.
        let newest_stamp = utc_stamp_millis(now - Duration::from_secs(1));
        assert!(names.iter().any(|name| name.contains(&newest_stamp)));
        assert!(names.iter().all(|name| name
            != &format!(
                "crash-{}-{}-0-000000000025.json",
                utc_stamp_millis(now - Duration::from_secs(26)),
                std::process::id()
            )));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn breadcrumb_ring_is_bounded_and_ordered() {
        let dir = temp_dir("breadcrumbs");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        for index in 0..(BREADCRUMB_LIMIT + 10) {
            diagnostics.breadcrumb(
                "import",
                &format!("step-{index}"),
                Some(Duration::from_millis(index as u64)),
            );
        }
        let crumbs = diagnostics.breadcrumbs();
        assert_eq!(crumbs.len(), BREADCRUMB_LIMIT);
        assert_eq!(crumbs[0].outcome, "step-10");
        assert_eq!(crumbs[0].duration_ms, Some(10));
        assert_eq!(
            crumbs.last().unwrap().outcome,
            format!("step-{}", BREADCRUMB_LIMIT + 9)
        );
        assert!(crumbs[0].elapsed_ms <= crumbs.last().unwrap().elapsed_ms);
        let _ = fs::remove_dir_all(&dir);
    }

    #[inline(never)]
    fn panic_at_fixture_site_a(payload: &str) -> ! {
        panic!("site-marker-a {payload}");
    }

    #[inline(never)]
    fn panic_at_fixture_site_b(payload: &str) -> ! {
        panic!("site-marker-b {payload}");
    }

    #[test]
    fn panics_write_redacted_crash_records_with_stable_signatures() {
        let dir = temp_dir("panic-hook");
        install_in(&dir);
        // Installing twice must be harmless.
        install_in(&dir);
        assert!(is_installed());
        let diagnostics = current().expect("installed diagnostics");
        diagnostics.register_name(NameKind::Recording, "The Secret Show");
        let message = fixture_message();
        diagnostics.breadcrumb("analysis", "started", None);
        diagnostics.breadcrumb("analysis", "finished", Some(Duration::from_millis(42)));

        for _ in 0..2 {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                panic_at_fixture_site_a(&message)
            }));
            assert!(result.is_err());
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            panic_at_fixture_site_b(&message)
        }));
        assert!(result.is_err());

        let records: Vec<CrashRecord> = diagnostics
            .crash_files()
            .iter()
            .filter_map(|path| read_crash_record(path))
            .collect();
        let site_a: Vec<&CrashRecord> = records
            .iter()
            .filter(|record| record.message.contains("site-marker-a"))
            .collect();
        let site_b: Vec<&CrashRecord> = records
            .iter()
            .filter(|record| record.message.contains("site-marker-b"))
            .collect();
        assert_eq!(site_a.len(), 2, "expected one record per panic at site A");
        assert_eq!(site_b.len(), 1, "expected one record at site B");
        assert_eq!(site_a[0].signature, site_a[1].signature);
        assert_ne!(site_a[0].signature, site_b[0].signature);
        assert_eq!(site_a[0].signature.len(), 64);

        let record = site_a[0];
        assert_eq!(record.schema_version, 1);
        assert_eq!(record.app_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(
            record.version_family,
            version_family(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(record.os, std::env::consts::OS);
        assert_eq!(record.arch, std::env::consts::ARCH);
        assert_eq!(record.error_class, "panic");
        assert!(record.message.contains("<recording>"), "{}", record.message);
        assert!(record.message.contains("<project>"), "{}", record.message);
        assert!(record.message.contains("<path>"), "{}", record.message);
        assert!(record.message.contains("<user>"), "{}", record.message);
        assert!(record.message.contains("<token>"), "{}", record.message);
        assert_no_private(&record.message);
        assert!(record.location.is_some());
        assert!(
            record
                .app_frames
                .iter()
                .any(|frame| frame.contains("rust_app::support")),
            "app frames: {:?}",
            record.app_frames
        );
        assert!(
            record.backtrace.contains("rust_app::"),
            "{}",
            record.backtrace
        );
        assert_no_private(&record.backtrace);
        assert!(record.breadcrumbs.iter().any(|crumb| {
            crumb.kind == "analysis" && crumb.outcome == "finished" && crumb.duration_ms == Some(42)
        }));

        for path in diagnostics.crash_files() {
            let raw = fs::read_to_string(&path).unwrap();
            assert_no_private(&raw);
            let _ = path;
        }
        let log_text = fs::read_to_string(dir.join(LOG_NAME)).unwrap_or_default();
        assert_no_private(&log_text);
        let _ = fs::remove_dir_all(&dir);
    }

    #[inline(never)]
    fn fatal_at_fixture_site(diagnostics: &Diagnostics) -> CrashRecord {
        let path = diagnostics
            .record_fatal("engine-start", "Engine start failed for <recording>")
            .unwrap();
        read_crash_record(&path).unwrap()
    }

    #[test]
    fn same_crash_has_same_signature_across_runs_and_different_classes_differ() {
        let dir_a = temp_dir("signature-a");
        let dir_b = temp_dir("signature-b");
        let diagnostics_a = Diagnostics::open(&dir_a).unwrap();
        let diagnostics_b = Diagnostics::open(&dir_b).unwrap();
        let mut records = Vec::new();
        for _ in 0..2 {
            records.push(fatal_at_fixture_site(&diagnostics_a));
        }
        records.push(fatal_at_fixture_site(&diagnostics_b));
        assert_eq!(records[0].signature, records[1].signature);
        assert_eq!(records[0].signature, records[2].signature);
        assert_eq!(records[0].signature.len(), 64);
        let other_class = diagnostics_a
            .record_fatal("export", "Engine start failed for <recording>")
            .unwrap();
        let other_class = read_crash_record(&other_class).unwrap();
        assert_ne!(records[0].signature, other_class.signature);
        let _ = fs::remove_dir_all(&dir_a);
        let _ = fs::remove_dir_all(&dir_b);
    }

    #[test]
    fn crash_without_symbols_names_the_source_line() {
        let dir = temp_dir("no-symbols");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        let record = |line: &str| {
            let location = format!(r"src\app\engine.rs:{line}");
            let path = diagnostics
                .write_crash("startup", "failed", "0: cs_tick", None, Some(&location))
                .unwrap();
            read_crash_record(&path).unwrap()
        };
        let (first, moved) = (record("12:5"), record("99:5"));
        assert_eq!(
            first.app_frames,
            ["0: rust_app::support::crash_record | at src/app/engine.rs:12:5"]
        );
        assert_eq!(first.signature, moved.signature);

        let caller = fatal_at_fixture_site(&diagnostics).location.unwrap();
        assert!(
            normalize_slashes(&caller).starts_with("src/support/mod.rs:"),
            "{caller}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn crash_signature_ignores_addresses_timestamps_and_symbol_hashes() {
        let frames_a = vec![
            "0: rust_app::audio::mix::h0123456789abcdef | at src/audio/mix.rs:42:7".to_owned(),
            "1: rust_app::render::run | at src/render.rs:9:1".to_owned(),
        ];
        let frames_b = vec![
            "0: rust_app::audio::mix::hfedcba9876543210 | at src/audio/mix.rs:42:7".to_owned(),
            "1: rust_app::render::run | at src/render.rs:9:1".to_owned(),
        ];
        let message_a = "timed out after 120 ms at 0x7ffde000 on 2026-12-31T10:00:00Z";
        let message_b = "timed out after 480 ms at 0x7ffdf123 on 2026-12-31T11:22:33.250Z";
        let signature_a =
            crash_signature("2.0", "panic", "src/audio/mix.rs:42", &frames_a, message_a);
        let signature_b =
            crash_signature("2.0", "panic", "src/audio/mix.rs:42", &frames_b, message_b);
        assert_eq!(signature_a, signature_b);

        let other_site =
            crash_signature("2.0", "panic", "src/audio/mix.rs:99", &frames_a, message_a);
        assert_ne!(signature_a, other_site);
        let other_frames = crash_signature(
            "2.0",
            "panic",
            "src/audio/mix.rs:42",
            &frames_a[..1],
            message_a,
        );
        assert_ne!(signature_a, other_frames);
        let other_kind = crash_signature(
            "2.0",
            "panic",
            "src/audio/mix.rs:42",
            &frames_a,
            "out of memory",
        );
        assert_ne!(signature_a, other_kind);
        let other_class =
            crash_signature("2.0", "error", "src/audio/mix.rs:42", &frames_a, message_a);
        assert_ne!(signature_a, other_class);
    }

    #[test]
    fn crash_tag_and_issue_prefill_expose_the_signature() {
        let signature = "a".repeat(64);
        assert_eq!(crash_tag(&signature), format!("[crash:{signature}]"));
        let (title, body) = issue_prefill("App closes on export", "", Some(&signature));
        assert_eq!(title, format!("[crash:{signature}] App closes on export"));
        assert!(body.contains(&format!("[crash:{signature}]")), "{body}");
        let (same_title, same_body) = issue_prefill(&title, &body, Some(&signature));
        assert_eq!(same_title, title);
        assert_eq!(same_body, body);
        let (plain_title, plain_body) = issue_prefill("Title", "Body", None);
        assert_eq!(plain_title, "Title");
        assert_eq!(plain_body, "Body");
    }

    #[test]
    fn diagnostic_bundle_zip_is_redacted_text_with_manifest_fields_and_preview() {
        use std::io::Read as _;

        let base = temp_dir("bundle");
        let dir = base.join("diagnostics");
        let diagnostics = Diagnostics::open(&dir).unwrap();
        diagnostics.register_name(NameKind::Recording, "The Secret Show");
        let message = fixture_message();
        diagnostics.log(LogLevel::Info, "import", &message);
        diagnostics.log(LogLevel::Warn, "project", "user AliceW clicked Save");
        diagnostics.breadcrumb("analysis", "finished", Some(Duration::from_millis(42)));
        diagnostics.breadcrumb("export", "failed", Some(Duration::from_millis(9)));
        diagnostics.breadcrumb("import", "finished", Some(Duration::from_millis(17)));
        diagnostics
            .record_fatal("offline-update", &message)
            .unwrap();
        std::thread::sleep(Duration::from_millis(5));
        let fatal = diagnostics.record_fatal("startup", &message).unwrap();
        let record = read_crash_record(&fatal).unwrap();

        let bundle = build_bundle(&diagnostics, "Direct3D12", "Example Adapter", Some(1.25));
        let path = base.join("bundle.zip");
        bundle.write_zip(&path).unwrap();
        let zip_bytes = fs::read(&path).unwrap();
        assert!(
            zip_bytes.len() <= BUNDLE_MAX_BYTES,
            "{} bytes",
            zip_bytes.len()
        );

        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).unwrap();
        let mut entries = std::collections::BTreeMap::new();
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).unwrap();
            let name = file.name().unwrap().into_owned();
            assert!(
                matches!(
                    name.as_str(),
                    "manifest.json"
                        | "environment.txt"
                        | "log.txt"
                        | "breadcrumbs.txt"
                        | "crash.txt"
                        | "timings.txt"
                ),
                "unexpected entry {name}"
            );
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            assert_no_private(&text);
            entries.insert(name, text);
        }
        for required in [
            "manifest.json",
            "environment.txt",
            "log.txt",
            "breadcrumbs.txt",
            "crash.txt",
            "timings.txt",
        ] {
            assert!(entries.contains_key(required), "missing {required}");
        }

        let manifest: serde_json::Value = serde_json::from_str(&entries["manifest.json"]).unwrap();
        assert_eq!(manifest["bundle_format_version"], BUNDLE_FORMAT_VERSION);
        assert_eq!(manifest["app_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(
            manifest["version_family"],
            version_family(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(manifest["os"], std::env::consts::OS);
        assert_eq!(manifest["arch"], std::env::consts::ARCH);
        let created = manifest["created_utc"].as_str().unwrap();
        assert!(
            created.len() == 20 && created.ends_with('Z'),
            "unexpected timestamp {created}"
        );
        let installation = manifest["installation"].as_str().unwrap();
        assert!(matches!(
            installation,
            "release-package" | "built-from-source" | "unknown"
        ));
        assert!(manifest.get("commit").is_some());
        assert_eq!(manifest["crash_included"], true);
        assert_eq!(manifest["crash_signature"], record.signature.as_str());
        assert_eq!(
            manifest["crash_tag"],
            format!("[crash:{}]", record.signature).as_str()
        );
        let listed: Vec<&str> = manifest["files"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|value| value.as_str())
            .collect();
        assert!(listed.contains(&"manifest.json"));
        assert!(listed.contains(&"crash.txt"));

        let environment = &entries["environment.txt"];
        assert!(
            environment.contains(env!("CARGO_PKG_VERSION")),
            "{environment}"
        );
        assert!(environment.contains("Platform:"), "{environment}");
        assert!(environment.contains("Graphics backend: Direct3D12"));
        assert!(environment.contains("Graphics adapter: Example Adapter"));
        assert!(environment.contains("Window scale: 1.25x"));
        assert!(environment.contains("Display refresh: unavailable"));
        assert!(environment.contains("Installation:"));

        let log = &entries["log.txt"];
        assert!(log.contains("[INFO] [import]"), "{log}");
        assert!(log.contains("<recording>"), "{log}");
        assert!(log.contains("<project>"), "{log}");
        assert!(log.contains("<user>"), "{log}");
        assert!(log.contains("<path>"), "{log}");

        let breadcrumbs = &entries["breadcrumbs.txt"];
        assert!(
            breadcrumbs.contains("analysis finished 42ms"),
            "{breadcrumbs}"
        );
        assert!(breadcrumbs.contains("export failed 9ms"), "{breadcrumbs}");

        let timings = &entries["timings.txt"];
        assert!(timings.contains("kind=analysis outcome=finished duration_ms=42"));
        assert!(timings.contains("kind=export outcome=failed duration_ms=9"));
        assert!(!timings.contains("import"), "{timings}");

        // Only the newest crash is included.
        let crash = &entries["crash.txt"];
        assert!(crash.contains(&record.signature), "{crash}");
        assert!(
            crash.contains(&format!("Signature: [crash:{}]", record.signature)),
            "{crash}"
        );
        assert!(crash.contains("Error class: startup"), "{crash}");
        assert!(!crash.contains("Error class: offline-update"), "{crash}");
        assert_eq!(crash.matches("Signature:").count(), 1, "{crash}");
        assert!(crash.contains("Application frames:"), "{crash}");

        let preview = bundle.preview();
        assert_eq!(bundle.signature(), Some(record.signature.as_str()));
        assert!(
            preview.contains(&format!("Crash signature: [crash:{}]", record.signature)),
            "{preview}"
        );
        for (name, text) in &entries {
            assert!(preview.contains(name), "{name} missing from preview");
            assert!(
                preview.contains(text.as_str()),
                "{name} text differs from preview"
            );
        }
        assert_no_private(&preview);

        // An existing bundle file is never replaced.
        let before = fs::read(&path).unwrap();
        assert!(bundle.write_zip(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        let _ = fs::remove_dir_all(&base);
    }
}
