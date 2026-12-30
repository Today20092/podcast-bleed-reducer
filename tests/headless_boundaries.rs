//! Keeps Iced and native dialogs out of the headless sessions and core modules.
//!
//! The `--no-default-features` check rejects references to the app and GUI modules. It cannot
//! reject the `iced` and `rfd` crates, because they are not optional dependencies.
use std::path::{Path, PathBuf};

/// Files that own presentation. Every other source file is headless, including new ones.
const DESKTOP_FILES: [&str; 17] = [
    "app.rs",
    "app/app_menu_tests.rs",
    "app/engine.rs",
    "app/presets.rs",
    "app/tests.rs",
    "app/update_close_tests.rs",
    "app/view.rs",
    "appearance.rs",
    "gui_controls.rs",
    "gui_disclosure.rs",
    "gui_icons.rs",
    "main.rs",
    "parameter_dial.rs",
    "performance.rs",
    "shortcuts.rs",
    "timeline_canvas.rs",
    "updater/transaction.rs",
];

fn rust_files(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// Line numbers whose code names a desktop crate. Line comments do not count.
fn desktop_references(source: &str) -> Vec<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            let code = line.split("//").next().unwrap_or_default();
            code.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| word == "iced" || word.starts_with("iced_") || word == "rfd")
        })
        .map(|(index, _)| index + 1)
        .collect()
}

#[test]
fn headless_modules_do_not_use_iced_or_native_dialogs() {
    let source_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    rust_files(&source_root, &mut files);
    let mut violations = vec![];
    let mut sessions = 0;
    for path in files {
        let name = path
            .strip_prefix(&source_root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if DESKTOP_FILES.contains(&name.as_str()) {
            continue;
        }
        sessions += usize::from(name.ends_with("_session.rs"));
        for line in desktop_references(&std::fs::read_to_string(&path).unwrap()) {
            violations.push(format!("src/{name}:{line}"));
        }
    }
    assert!(sessions >= 4, "the headless session modules were not found");
    assert!(
        violations.is_empty(),
        "headless modules must return data for the app to present; move this code to a desktop \
         module or list a new presentation file in DESKTOP_FILES: {violations:?}"
    );
}

#[test]
fn desktop_references_are_found_in_code_but_not_in_comments() {
    let source = "use iced::Task;\n// iced is absent\nlet policed = 1;\nuse { rfd::FileDialog };\n\
                  fn draw(r: iced_tiny_skia::Renderer) {} // ok";
    assert_eq!(desktop_references(source), [1, 4, 5]);
}
