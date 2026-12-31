use rust_app::support::{
    Diagnostics, LogLevel, NameKind, build_bundle,
    report::{
        BUG_FORM_URL, REPORT_STAGES, ReportForm, issue_link, issue_link_with_limit, report_text,
        save_bundle_at,
    },
};
use std::{
    collections::BTreeMap,
    fs,
    io::Read as _,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const FIXTURE_RECORDING: &str = r"C:\Users\AliceW\Music\The Secret Show\episode 42.wav";
const FIXTURE_PROJECT: &str = r"C:\Users\AliceW\Documents\Private Client\notes.cleanslate";
const PRIVATE_STRINGS: &[&str] = &[
    "AliceW",
    "Secret Show",
    "episode 42",
    "Private Client",
    "notes.cleanslate",
];

fn temp_dir(name: &str) -> std::path::PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "cleanslate-support-report-{name}-{}-{nonce}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn seeded_diagnostics(dir: &Path) -> Diagnostics {
    {
        let diagnostics = Diagnostics::open(dir).unwrap();
        diagnostics.register_name(NameKind::Recording, "The Secret Show");
        diagnostics.log(
            LogLevel::Info,
            "import",
            &format!("Could not open {FIXTURE_RECORDING} or project {FIXTURE_PROJECT}"),
        );
        diagnostics.breadcrumb("analysis", "finished", Some(Duration::from_millis(42)));
        diagnostics
            .record_fatal("startup", &format!("boom at {FIXTURE_RECORDING}"))
            .unwrap();
    }
    Diagnostics::open(dir).unwrap()
}

fn form() -> ReportForm {
    ReportForm {
        steps: "Open the app\nImport two files".into(),
        expected: "The tracks load".into(),
        actual: "The window closes".into(),
        stage: 2,
    }
}

fn assert_no_private(text: &str) {
    for private in PRIVATE_STRINGS {
        assert!(
            !text.contains(private),
            "private value {private} leaked: {text}"
        );
    }
}

fn read_zip(path: &Path) -> BTreeMap<String, String> {
    let bytes = fs::read(path).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut entries = BTreeMap::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        entries.insert(name, text);
    }
    entries
}

#[test]
fn form_validation_and_issue_url_follow_the_bug_form() {
    let dir = temp_dir("url");
    let diagnostics = Diagnostics::open(&dir).unwrap();
    let bundle = build_bundle(&diagnostics, "", "", None);

    let mut empty = ReportForm::default();
    assert_eq!(empty.missing(), vec!["steps", "expected", "actual"]);
    assert!(!empty.is_valid());
    empty.steps = "  \n".into();
    empty.expected = "works".into();
    empty.actual = "fails".into();
    assert_eq!(empty.missing(), vec!["steps"]);
    empty.steps = "open".into();
    assert!(empty.is_valid());

    let valid = form();
    assert_eq!(valid.stage_label(), "Playback");
    let link = issue_link_with_limit(&valid, &bundle, BUG_FORM_URL, 6000);
    assert!(!link.too_long);
    assert!(
        link.url
            .starts_with(&format!("{BUG_FORM_URL}?template=bug-report.yml"))
    );
    assert!(
        link.url
            .contains("steps=Open%20the%20app%0AImport%20two%20files")
    );
    assert!(link.url.contains("expected=The%20tracks%20load"));
    assert!(link.url.contains("actual=The%20window%20closes"));
    assert!(
        link.url
            .contains(concat!("version=", env!("CARGO_PKG_VERSION")))
    );
    assert!(link.url.contains("platform="));
    assert!(link.url.contains("installation="));
    assert!(link.url.contains("stage=Playback"));
    assert!(!link.url.contains(' '));
    assert!(!link.url.contains('\n'));

    let template = include_str!("../.github/ISSUE_TEMPLATE/bug-report.yml");
    for stage in REPORT_STAGES {
        assert!(template.contains(&format!("- {stage}")), "missing {stage}");
    }

    let mut long = form();
    long.steps = "very long step detail ".repeat(200);
    let fallback = issue_link_with_limit(&long, &bundle, BUG_FORM_URL, 450);
    assert!(fallback.too_long);
    assert!(fallback.url.len() <= 450);
    assert!(fallback.url.contains("template=bug-report.yml"));
    assert!(fallback.url.contains("context="));
    assert!(fallback.url.contains("copied%20to%20the%20clipboard"));
    assert!(!fallback.url.contains("steps="));
    let text = report_text(&long, &bundle);
    assert!(text.contains(long.steps.trim()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn crash_signature_is_in_the_title_and_form_field() {
    let dir = temp_dir("crash");
    let diagnostics = seeded_diagnostics(&dir);
    let bundle = build_bundle(&diagnostics, "", "", None);
    let signature = bundle.signature().expect("crash signature").to_owned();
    let tag = format!("[crash:{signature}]");
    let encoded = tag
        .replace('[', "%5B")
        .replace(']', "%5D")
        .replace(':', "%3A");
    let link = issue_link(&form(), &bundle);
    assert!(!link.too_long);
    assert!(
        link.url.contains("CleanSlate%20bug%20report"),
        "{}",
        link.url
    );
    assert!(link.url.contains(&encoded), "{}", link.url);
    assert!(
        link.url.contains(&format!("crash_signature={encoded}")),
        "{}",
        link.url
    );
    assert_eq!(link.url.matches(&encoded).count(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn preview_lists_the_same_files_and_free_text_stays_out_of_diagnostics() {
    let base = temp_dir("bundle");
    let diagnostics_dir = base.join("diagnostics");
    let diagnostics = seeded_diagnostics(&diagnostics_dir);
    let bundle = build_bundle(&diagnostics, "Direct3D12", "Example Adapter", Some(1.25));

    let markers = [
        "FREETEXT-STEPS-MARKER",
        "FREETEXT-EXPECTED-MARKER",
        "FREETEXT-ACTUAL-MARKER",
    ];
    let mut report = form();
    report.steps = format!("{} Open the app", markers[0]);
    report.expected = markers[1].into();
    report.actual = markers[2].into();
    let text = report_text(&report, &bundle);
    for marker in markers {
        assert!(text.contains(marker), "preview is missing form text");
    }
    for file in bundle.files() {
        assert!(text.contains(file.name), "preview is missing {}", file.name);
        assert!(
            text.contains(&file.text),
            "preview is missing {} text",
            file.name
        );
    }

    let zip_path = base.join("bundle.zip");
    save_bundle_at(&bundle, &zip_path).unwrap();
    let entries = read_zip(&zip_path);
    let mut names: Vec<&str> = bundle.files().iter().map(|file| file.name).collect();
    let archive_names: Vec<&str> = entries.keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(archive_names, names);
    names = bundle.files().iter().map(|file| file.name).collect();
    for file in bundle.files() {
        assert_eq!(entries[file.name], file.text);
    }
    for entry in entries.values() {
        assert_no_private(entry);
        for marker in markers {
            assert!(!entry.contains(marker), "{marker} leaked into the bundle");
        }
    }
    let manifest: serde_json::Value = serde_json::from_str(&entries["manifest.json"]).unwrap();
    assert_eq!(
        manifest["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect::<Vec<_>>(),
        names
    );

    for file in ["clean.log", "clean.log.1", "clean.log.2"] {
        if let Ok(log) = fs::read_to_string(diagnostics_dir.join(file)) {
            for marker in markers {
                assert!(!log.contains(marker), "{marker} leaked into {file}");
            }
        }
    }
    if let Ok(crashes) = fs::read_dir(diagnostics_dir.join("crashes")) {
        for entry in crashes.flatten() {
            let crash = fs::read_to_string(entry.path()).unwrap();
            for marker in markers {
                assert!(
                    !crash.contains(marker),
                    "{marker} leaked into a crash record"
                );
            }
            assert_no_private(&crash);
        }
    }

    let again = save_bundle_at(&bundle, &zip_path);
    assert!(again.is_err());
    assert!(again.unwrap_err().contains("already exists"));
    let _ = fs::remove_dir_all(&base);
}
