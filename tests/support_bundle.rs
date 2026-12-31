use rust_app::support::{
    BUNDLE_FORMAT_VERSION, BUNDLE_MAX_BYTES, Diagnostics, LogLevel, NameKind, build_bundle,
};
use std::{
    collections::BTreeMap,
    fs,
    io::Read as _,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// Same realistic sensitive fixture as ticket 01 (`src/support/mod.rs` tests).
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

fn temp_dir(name: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "cleanslate-support-bundle-{name}-{}-{nonce}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(target_os = "windows")]
fn app_data_root(base: &Path) -> PathBuf {
    base.join("CleanSlate")
}

#[cfg(target_os = "macos")]
fn app_data_root(base: &Path) -> PathBuf {
    base.join("Library/Application Support/io.github.Today20092.CleanSlate")
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn app_data_root(base: &Path) -> PathBuf {
    base.join("cleanslate")
}

fn configure_app_data(command: &mut Command, base: &Path) {
    #[cfg(target_os = "windows")]
    {
        command.env("LOCALAPPDATA", base);
    }
    #[cfg(target_os = "macos")]
    {
        command.env("HOME", base);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        command.env("XDG_DATA_HOME", base);
    }
}

fn read_zip(path: &Path) -> BTreeMap<String, String> {
    let bytes = fs::read(path).unwrap();
    assert!(
        bytes.len() <= BUNDLE_MAX_BYTES,
        "{} is {} bytes",
        path.display(),
        bytes.len()
    );
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut entries = BTreeMap::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        assert_no_private(&text);
        entries.insert(name, text);
    }
    entries
}

fn seed_diagnostics(diagnostics: &Diagnostics) {
    diagnostics.register_name(NameKind::Recording, "The Secret Show");
    let message = fixture_message();
    diagnostics.log(LogLevel::Info, "import", &message);
    diagnostics.log(LogLevel::Warn, "project", "user AliceW clicked Save");
    diagnostics.breadcrumb("analysis", "finished", Some(Duration::from_millis(42)));
    diagnostics.breadcrumb("export", "failed", Some(Duration::from_millis(9)));
    diagnostics.breadcrumb("import", "finished", Some(Duration::from_millis(17)));
    diagnostics.record_fatal("startup", &message).unwrap();
}

#[test]
fn library_bundle_from_disk_state_redacts_preview_and_honors_caps() {
    let base = temp_dir("library");
    let diagnostics_dir = base.join("diagnostics");
    {
        let diagnostics = Diagnostics::open(&diagnostics_dir).unwrap();
        seed_diagnostics(&diagnostics);
    }
    let diagnostics = Diagnostics::open(&diagnostics_dir).unwrap();
    let bundle = build_bundle(&diagnostics, "Direct3D12", "Example Adapter", Some(1.25));
    let path = base.join("bundle.zip");
    bundle.write_zip(&path).unwrap();
    let entries = read_zip(&path);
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
    assert_eq!(manifest["crash_included"], true);
    assert_eq!(manifest["crash_signature"].as_str().map(str::len), Some(64));
    let signature = manifest["crash_signature"].as_str().unwrap();
    let tag = format!("[crash:{signature}]");
    assert_eq!(manifest["crash_tag"], tag.as_str());
    assert!(entries["crash.txt"].contains(&tag));
    assert!(bundle.preview().contains(&tag));
    assert_eq!(manifest["os"], std::env::consts::OS);
    assert_eq!(manifest["arch"], std::env::consts::ARCH);
    assert_eq!(manifest["app_version"], env!("CARGO_PKG_VERSION"));
    assert!(entries["breadcrumbs.txt"].contains("analysis finished 42ms"));
    assert!(entries["timings.txt"].contains("kind=analysis outcome=finished duration_ms=42"));
    assert!(entries["timings.txt"].contains("kind=export outcome=failed duration_ms=9"));
    assert!(!entries["timings.txt"].contains("import"));

    let preview = bundle.preview();
    assert_no_private(&preview);
    for (name, text) in &entries {
        assert!(preview.contains(name), "{name} missing from preview");
        assert!(
            preview.contains(text.as_str()),
            "{name} differs from preview"
        );
    }
    let before = fs::read(&path).unwrap();
    assert!(bundle.write_zip(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn cli_writes_bundle_prints_preview_and_uses_clear_exit_codes() {
    let base = temp_dir("cli");
    let diagnostics_dir = app_data_root(&base).join("diagnostics");
    fs::create_dir_all(&diagnostics_dir).unwrap();
    seed_diagnostics(&Diagnostics::open(&diagnostics_dir).unwrap());

    let bundle_path = base.join("bundle.zip");
    let mut command = Command::new(env!("CARGO_BIN_EXE_rust-app"));
    configure_app_data(&mut command, &base);
    let output = command
        .args(["--diagnostic-bundle"])
        .arg(&bundle_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "code {:?}, stderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("=== manifest.json ==="), "{stdout}");
    assert!(stdout.contains("=== environment.txt ==="), "{stdout}");
    assert!(stdout.contains("=== log.txt ==="), "{stdout}");
    assert!(stdout.contains("=== breadcrumbs.txt ==="), "{stdout}");
    assert!(stdout.contains("=== crash.txt ==="), "{stdout}");
    assert!(stdout.contains("=== timings.txt ==="), "{stdout}");
    assert_no_private(&stdout);
    let entries = read_zip(&bundle_path);
    let manifest: serde_json::Value = serde_json::from_str(&entries["manifest.json"]).unwrap();
    assert_eq!(manifest["bundle_format_version"], BUNDLE_FORMAT_VERSION);
    assert_eq!(manifest["crash_included"], true);
    assert_eq!(manifest["app_version"], env!("CARGO_PKG_VERSION"));
    assert!(manifest["installation"].as_str().is_some());
    assert!(manifest["created_utc"].as_str().unwrap().ends_with('Z'));
    assert_eq!(manifest["crash_signature"].as_str().map(str::len), Some(64));
    let signature = manifest["crash_signature"].as_str().unwrap();
    assert!(stdout.contains(&format!("Crash signature: [crash:{signature}]")));
    for (name, text) in &entries {
        assert!(
            stdout.contains(text.as_str()),
            "{name} differs from preview"
        );
    }
    assert!(entries["log.txt"].contains("[INFO] [import]"));
    assert!(entries["crash.txt"].contains("Error class: startup"));
    assert!(entries["timings.txt"].contains("kind=analysis outcome=finished duration_ms=42"));

    // Missing path: exit code 2 with a clear message.
    let mut command = Command::new(env!("CARGO_BIN_EXE_rust-app"));
    configure_app_data(&mut command, &base);
    let output = command.arg("--diagnostic-bundle").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--diagnostic-bundle requires a path"),
        "{stderr}"
    );

    // Existing output: exit code 1 and the file is left alone.
    let before = fs::read(&bundle_path).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_rust-app"));
    configure_app_data(&mut command, &base);
    let output = command
        .args(["--diagnostic-bundle"])
        .arg(&bundle_path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("already exists"), "{stderr}");
    assert_eq!(fs::read(&bundle_path).unwrap(), before);
    let _ = fs::remove_dir_all(&base);
}
