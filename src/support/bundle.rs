//! Text-only diagnostic bundle zip, its readable preview and the engine CLI fallback.
//!
//! Everything here reads the redacted record owned by [`super::Diagnostics`]. No audio,
//! project files, screenshots or raw paths enter a bundle.
use std::{
    fmt::Write as _,
    fs, io,
    io::{Cursor, Write as _},
    path::Path,
};

use serde::Serialize;

use super::{
    Breadcrumb, CrashRecord, Diagnostics, LOG_MAX_FILES, LOG_NAME, build_identity, crash_tag,
    current, package_manifest, read_crash_record, utc_iso_now, version_family,
};

/// Version of the bundle layout and manifest fields.
pub const BUNDLE_FORMAT_VERSION: u32 = 1;
/// Hard cap for the whole zip file.
pub const BUNDLE_MAX_BYTES: usize = 512 * 1024;
/// Largest `log.txt` entry (tail of the current and rotated logs).
pub const BUNDLE_LOG_MAX_BYTES: usize = 128 * 1024;
const MANIFEST_MAX_BYTES: usize = 8 * 1024;
const ENVIRONMENT_MAX_BYTES: usize = 8 * 1024;
const BREADCRUMBS_MAX_BYTES: usize = 32 * 1024;
const CRASH_MAX_BYTES: usize = 96 * 1024;
const TIMINGS_MAX_BYTES: usize = 32 * 1024;

/// One text entry inside the bundle zip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleFile {
    pub name: &'static str,
    pub text: String,
}

/// A complete, already redacted diagnostic bundle. Write it as a zip or show [`Self::preview`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticBundle {
    files: Vec<BundleFile>,
    signature: Option<String>,
}

impl DiagnosticBundle {
    /// Entries in bundle order.
    pub fn files(&self) -> &[BundleFile] {
        &self.files
    }

    /// Crash signature of the included crash record, when there is one.
    pub fn signature(&self) -> Option<&str> {
        self.signature.as_deref()
    }

    /// Readable text of every entry, exactly as it appears in the zip.
    pub fn preview(&self) -> String {
        let mut out = String::from("CleanSlate diagnostic bundle preview\n");
        if let Some(signature) = &self.signature {
            let _ = writeln!(out, "Crash signature: {}", crash_tag(signature));
        }
        for file in &self.files {
            let _ = write!(out, "\n=== {} ===\n{}", file.name, file.text);
            if !out.ends_with('\n') {
                out.push('\n');
            }
        }
        out
    }

    /// Zip entries as bytes, refusing to exceed [`BUNDLE_MAX_BYTES`].
    pub fn zip_bytes(&self) -> io::Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            for file in &self.files {
                writer
                    .start_file(file.name, zip::write::SimpleFileOptions::default())
                    .map_err(io::Error::other)?;
                writer.write_all(file.text.as_bytes())?;
            }
            writer.finish().map_err(io::Error::other)?;
        }
        let bytes = cursor.into_inner();
        if bytes.len() > BUNDLE_MAX_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "diagnostic bundle is {} bytes, above the {BUNDLE_MAX_BYTES} byte cap",
                    bytes.len()
                ),
            ));
        }
        Ok(bytes)
    }

    /// Write the zip to a new file. An existing file is never replaced.
    pub fn write_zip(&self, path: &Path) -> io::Result<()> {
        let bytes = self.zip_bytes()?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    io::Error::new(
                        error.kind(),
                        format!("{} already exists; choose a new path", path.display()),
                    )
                } else {
                    error
                }
            })?;
        if let Err(error) = file.write_all(&bytes) {
            drop(file);
            let _ = fs::remove_file(path);
            return Err(error);
        }
        Ok(())
    }
}

/// Build the current diagnostic bundle from the diagnostics record.
pub fn build_bundle(
    diagnostics: &Diagnostics,
    backend: &str,
    adapter: &str,
    scale: Option<f32>,
) -> DiagnosticBundle {
    let (commit, tag) = build_identity();
    let version = env!("CARGO_PKG_VERSION");
    let installation = installation_kind();
    let crash = diagnostics
        .crash_files()
        .into_iter()
        .next()
        .and_then(|path| read_crash_record(&path));
    let crash_text = crash.as_ref().map(crash_report);
    let live_breadcrumbs = diagnostics.breadcrumbs();
    // After a restart the live ring is empty or only has the startup marker; the newest
    // crash keeps the earlier breadcrumb copy.
    let startup_only = live_breadcrumbs
        .iter()
        .all(|crumb| crumb.kind == "app" && crumb.outcome == "started");
    let breadcrumbs = if startup_only {
        crash
            .as_ref()
            .map(|record| record.breadcrumbs.clone())
            .unwrap_or_default()
    } else {
        live_breadcrumbs
    };

    let mut names = vec![
        "manifest.json",
        "environment.txt",
        "log.txt",
        "breadcrumbs.txt",
    ];
    if crash_text.is_some() {
        names.push("crash.txt");
    }
    names.push("timings.txt");

    let manifest = Manifest {
        bundle_format_version: BUNDLE_FORMAT_VERSION,
        created_utc: utc_iso_now(),
        app_version: version.to_owned(),
        version_family: version_family(version),
        commit,
        tag,
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        installation,
        crash_included: crash.is_some(),
        crash_signature: crash.as_ref().map(|record| record.signature.clone()),
        crash_tag: crash.as_ref().map(|record| crash_tag(&record.signature)),
        files: names,
    };
    let manifest_text = serde_json::to_string_pretty(&manifest)
        .unwrap_or_else(|_| "{\"bundle_format_version\":1}".to_owned());

    let mut files = vec![
        BundleFile {
            name: "manifest.json",
            text: bound_head(&manifest_text, MANIFEST_MAX_BYTES),
        },
        BundleFile {
            name: "environment.txt",
            text: environment_report(diagnostics, backend, adapter, scale, &manifest),
        },
        BundleFile {
            name: "log.txt",
            text: recent_log(diagnostics, BUNDLE_LOG_MAX_BYTES),
        },
        BundleFile {
            name: "breadcrumbs.txt",
            text: breadcrumbs_report(&breadcrumbs),
        },
    ];
    if let Some(crash_text) = crash_text {
        files.push(BundleFile {
            name: "crash.txt",
            text: bound_head(&crash_text, CRASH_MAX_BYTES),
        });
    }
    files.push(BundleFile {
        name: "timings.txt",
        text: timings_report(&breadcrumbs),
    });
    DiagnosticBundle {
        files,
        signature: crash.as_ref().map(|record| record.signature.clone()),
    }
}

/// Minimal manifest-only bundle used when even the temporary diagnostics folder is unavailable.
pub(crate) fn unavailable_bundle() -> DiagnosticBundle {
    let (commit, tag) = build_identity();
    let version = env!("CARGO_PKG_VERSION");
    let manifest = Manifest {
        bundle_format_version: BUNDLE_FORMAT_VERSION,
        created_utc: utc_iso_now(),
        app_version: version.to_owned(),
        version_family: version_family(version),
        commit,
        tag,
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        installation: installation_kind(),
        crash_included: false,
        crash_signature: None,
        crash_tag: None,
        files: vec!["manifest.json"],
    };
    let text = serde_json::to_string_pretty(&manifest)
        .unwrap_or_else(|_| "{\"bundle_format_version\":1}".to_owned());
    DiagnosticBundle {
        files: vec![BundleFile {
            name: "manifest.json",
            text: bound_head(&text, MANIFEST_MAX_BYTES),
        }],
        signature: None,
    }
}

/// CLI entry point: `rust-app --diagnostic-bundle <path>` prints the preview and writes the zip.
/// Exit codes: 0 success, 1 failure, 2 missing path.
pub fn cli() -> Option<i32> {
    let args: Vec<_> = std::env::args_os().collect();
    let mode = args.get(1)?.to_str()?;
    if mode != "--diagnostic-bundle" {
        return None;
    }
    let Some(path) = args.get(2) else {
        eprintln!("--diagnostic-bundle requires a path");
        return Some(2);
    };
    let Some(diagnostics) = current() else {
        eprintln!("Diagnostics are unavailable: could not open the application data folder.");
        return Some(1);
    };
    let bundle = build_bundle(&diagnostics, "", "", None);
    let path = Path::new(path);
    if let Err(error) = bundle.write_zip(path) {
        eprintln!("Could not write diagnostic bundle: {error}");
        return Some(1);
    }
    print!("{}", bundle.preview());
    eprintln!("Diagnostic bundle written to {}", path.display());
    Some(0)
}

/// Version summary used by the About dialog and the diagnostic environment report.
pub fn version_info(version: &str, build: Option<&str>, os: &str, arch: &str) -> String {
    let mut info = format!("CleanSlate {version}");
    if let Some(build) = build {
        info.push_str(&format!("\nBuild: {build}"));
    }
    info.push_str(&format!("\nPlatform: {os} ({arch})"));
    info
}

/// Add observed graphics details, marking missing or path-like values unavailable.
pub fn version_info_with_graphics(
    mut info: String,
    backend: &str,
    adapter: &str,
    scale: Option<f32>,
) -> String {
    fn hardware_field(value: &str) -> String {
        let value: String = value
            .chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect();
        let value = value.trim();
        if value.is_empty()
            || value.contains(":\\")
            || value.contains(":/")
            || value.starts_with('/')
            || value.starts_with("\\\\")
        {
            return "unavailable".into();
        }
        value.to_owned()
    }
    let scale = scale
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .map_or_else(|| "unavailable".into(), |scale| format!("{scale:.2}x"));
    info.push_str(&format!(
        "\nGraphics backend: {}\nGraphics adapter: {}\nWindow scale: {scale}\nDisplay refresh: unavailable (current GUI API)",
        hardware_field(backend),
        hardware_field(adapter),
    ));
    info
}

#[derive(Serialize)]
struct Manifest {
    bundle_format_version: u32,
    created_utc: String,
    app_version: String,
    version_family: String,
    commit: Option<String>,
    tag: Option<String>,
    os: String,
    arch: String,
    installation: &'static str,
    crash_included: bool,
    crash_signature: Option<String>,
    crash_tag: Option<String>,
    files: Vec<&'static str>,
}

fn environment_report(
    diagnostics: &Diagnostics,
    backend: &str,
    adapter: &str,
    scale: Option<f32>,
    manifest: &Manifest,
) -> String {
    let backend = diagnostics.redact(backend);
    let adapter = diagnostics.redact(adapter);
    let mut report = version_info_with_graphics(
        version_info(
            &manifest.app_version,
            manifest.commit.as_deref(),
            &manifest.os,
            &manifest.arch,
        ),
        &backend,
        &adapter,
        scale,
    );
    let _ = write!(report, "\nInstallation: {}", manifest.installation);
    bound_head(&report, ENVIRONMENT_MAX_BYTES)
}

pub(crate) fn installation_kind() -> &'static str {
    if let Some(kind) =
        package_manifest().and_then(|value| value.get("package_kind")?.as_str().map(str::to_owned))
    {
        return if kind == "portable-zip" {
            "release-package"
        } else {
            "unknown"
        };
    }
    if cfg!(debug_assertions) {
        "built-from-source"
    } else {
        "unknown"
    }
}

fn recent_log(diagnostics: &Diagnostics, limit: usize) -> String {
    let dir = diagnostics.dir();
    let mut combined = String::new();
    for index in (1..LOG_MAX_FILES).rev() {
        append_log_file(&mut combined, &dir.join(format!("{LOG_NAME}.{index}")));
    }
    append_log_file(&mut combined, &dir.join(LOG_NAME));
    if combined.trim().is_empty() {
        return "No log entries recorded.\n".to_owned();
    }
    let redacted = diagnostics.redact(&combined);
    bound_tail(&redacted, limit)
}

fn append_log_file(out: &mut String, path: &Path) {
    let Ok(bytes) = fs::read(path) else {
        return;
    };
    let text = String::from_utf8_lossy(&bytes);
    out.push_str(&text);
    if !text.ends_with('\n') {
        out.push('\n');
    }
}

fn crash_report(record: &CrashRecord) -> String {
    let mut out = String::from("Crash record\n");
    let _ = writeln!(out, "Timestamp (UTC): {}", record.timestamp);
    let _ = writeln!(out, "App version: {}", record.app_version);
    let _ = writeln!(out, "Version family: {}", record.version_family);
    if let Some(commit) = &record.commit {
        let _ = writeln!(out, "Commit: {commit}");
    }
    if let Some(tag) = &record.tag {
        let _ = writeln!(out, "Tag: {tag}");
    }
    let _ = writeln!(out, "Platform: {} ({})", record.os, record.arch);
    let _ = writeln!(out, "Error class: {}", record.error_class);
    let _ = writeln!(out, "Signature: {}", crash_tag(&record.signature));
    let _ = writeln!(out, "Message:\n{}", record.message);
    if let Some(location) = &record.location {
        let _ = writeln!(out, "Location: {location}");
    }
    let _ = writeln!(out, "Application frames:");
    if record.app_frames.is_empty() {
        out.push_str("(none)\n");
    } else {
        for frame in &record.app_frames {
            let _ = writeln!(out, "  {frame}");
        }
    }
    let _ = writeln!(out, "Backtrace:\n{}", record.backtrace);
    out
}

fn breadcrumbs_report(crumbs: &[Breadcrumb]) -> String {
    let mut out = String::from("# elapsed_ms kind outcome duration\n");
    if crumbs.is_empty() {
        out.push_str("No recent breadcrumbs recorded.\n");
    }
    for crumb in crumbs {
        let duration = crumb
            .duration_ms
            .map_or_else(|| "-".to_owned(), |ms| format!("{ms}ms"));
        let _ = writeln!(
            out,
            "{}ms {} {} {duration}",
            crumb.elapsed_ms, crumb.kind, crumb.outcome
        );
    }
    bound_head(&out, BREADCRUMBS_MAX_BYTES)
}

fn timings_report(crumbs: &[Breadcrumb]) -> String {
    let mut out = String::from("# Recent analysis and export timings from breadcrumbs\n");
    let mut found = false;
    for crumb in crumbs {
        if !matches!(crumb.kind.as_str(), "analysis" | "export") {
            continue;
        }
        let Some(duration_ms) = crumb.duration_ms else {
            continue;
        };
        found = true;
        let _ = writeln!(
            out,
            "kind={} outcome={} duration_ms={duration_ms} elapsed_ms={}",
            crumb.kind, crumb.outcome, crumb.elapsed_ms
        );
    }
    if !found {
        out.push_str("No recent analysis or export timings.\n");
    }
    bound_head(&out, TIMINGS_MAX_BYTES)
}

fn bound_head(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        text.to_owned()
    } else {
        text[..text.floor_char_boundary(limit)].to_owned()
    }
}

fn bound_tail(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut start = text.len() - limit;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    if start > 0
        && !text[..start].ends_with('\n')
        && let Some(offset) = text[start..].find('\n')
    {
        start += offset + 1;
    }
    text[start..].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn bundle_files(diagnostics: &Diagnostics) -> BTreeMap<&'static str, String> {
        build_bundle(diagnostics, "", "", None)
            .files()
            .iter()
            .map(|file| (file.name, file.text.clone()))
            .collect()
    }

    #[test]
    fn missing_crash_is_omitted_and_timings_say_none() {
        let dir =
            std::env::temp_dir().join(format!("cleanslate-bundle-empty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let diagnostics = Diagnostics::open(&dir).unwrap();
        let files = bundle_files(&diagnostics);
        assert!(files.contains_key("manifest.json"));
        assert!(!files.contains_key("crash.txt"));
        let manifest: serde_json::Value = serde_json::from_str(&files["manifest.json"]).unwrap();
        assert_eq!(manifest["crash_included"], false);
        assert!(manifest["crash_signature"].is_null());
        assert!(manifest["crash_tag"].is_null());
        assert!(files["timings.txt"].contains("No recent analysis or export timings"));
        assert!(files["breadcrumbs.txt"].contains("No recent breadcrumbs recorded"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundle_caps_large_logs_and_breadcrumbs() {
        let dir =
            std::env::temp_dir().join(format!("cleanslate-bundle-caps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let diagnostics = Diagnostics::open(&dir).unwrap();
        let filler = "y".repeat(3900);
        for index in 0..400 {
            diagnostics.log(
                super::super::LogLevel::Info,
                "test",
                &format!("{index} {filler}"),
            );
        }
        for index in 0..(super::super::BREADCRUMB_LIMIT + 5) {
            diagnostics.breadcrumb(
                "analysis",
                &format!("step-{index}"),
                Some(std::time::Duration::from_millis(index as u64)),
            );
        }
        let bundle = build_bundle(&diagnostics, "", "", None);
        let bytes = bundle.zip_bytes().unwrap();
        assert!(bytes.len() <= BUNDLE_MAX_BYTES, "{} bytes", bytes.len());
        let files: BTreeMap<_, _> = bundle
            .files()
            .iter()
            .map(|file| (file.name, file.text.as_str()))
            .collect();
        assert!(files["log.txt"].len() <= BUNDLE_LOG_MAX_BYTES);
        assert!(files["log.txt"].contains("399"), "newest log line was cut");
        let preview = bundle.preview();
        for file in bundle.files() {
            assert!(
                preview.contains(&file.text),
                "{} missing from preview",
                file.name
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
