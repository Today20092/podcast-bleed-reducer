//! Report a problem: form validation, prefilled GitHub issue link, copied report text and
//! clipboard/browser/save helpers.
//!
//! Free-form report text stays in memory (or the clipboard when the user chooses Copy report or
//! the link is too long). It is never passed to [`Diagnostics`] and never written to a diagnostic
//! file or bundle.
use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use super::{DiagnosticBundle, Diagnostics, build_bundle, crash_tag, current, issue_prefill};

/// Public repository bug form.
pub const BUG_FORM_URL: &str = "https://github.com/Today20092/podcast-bleed-reducer/issues/new";
/// Template file name from `.github/ISSUE_TEMPLATE/`.
pub const BUG_TEMPLATE: &str = "bug-report.yml";
/// Conservative cap for the prefilled issue URL.
pub const REPORT_URL_MAX_BYTES: usize = 6000;

/// Stage options in the same order as `.github/ISSUE_TEMPLATE/bug-report.yml`.
pub const REPORT_STAGES: [&str; 9] = [
    "Installation or startup",
    "Import or project loading",
    "Playback",
    "Speaker examples or analysis",
    "Gain curve or other UI",
    "Project saving",
    "Export",
    "Diagnostics, crash report or bundle",
    "Other or unknown",
];

/// Form contents kept in memory only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportForm {
    pub steps: String,
    pub expected: String,
    pub actual: String,
    /// Index into [`REPORT_STAGES`].
    pub stage: usize,
}

impl ReportForm {
    /// Required fields that are empty or only whitespace, in issue-form order.
    pub fn missing(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if self.steps.trim().is_empty() {
            missing.push("steps");
        }
        if self.expected.trim().is_empty() {
            missing.push("expected");
        }
        if self.actual.trim().is_empty() {
            missing.push("actual");
        }
        missing
    }

    /// Bits 0, 1 and 2 for steps, expected and actual when missing.
    pub fn missing_mask(&self) -> u32 {
        let mut mask = 0;
        if self.steps.trim().is_empty() {
            mask |= 1;
        }
        if self.expected.trim().is_empty() {
            mask |= 2;
        }
        if self.actual.trim().is_empty() {
            mask |= 4;
        }
        mask
    }

    pub fn is_valid(&self) -> bool {
        self.missing_mask() == 0 && self.stage < REPORT_STAGES.len()
    }

    pub fn stage_label(&self) -> &'static str {
        REPORT_STAGES
            .get(self.stage)
            .copied()
            .unwrap_or(REPORT_STAGES[REPORT_STAGES.len() - 1])
    }
}

/// Prefilled bug-form link and whether the complete fields did not fit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueLink {
    pub url: String,
    /// True when the form fields were too long for the URL and the report text must be copied
    /// to the clipboard; the link opens the form with a paste note instead.
    pub too_long: bool,
}

/// Readable report text: form fields, the bundle file list and the exact bundle preview.
/// This is what the preview panel shows and what Copy report writes to the clipboard.
pub fn report_text(form: &ReportForm, bundle: &DiagnosticBundle) -> String {
    let mut out = String::from(
        "CleanSlate bug report\nReview this before posting. Nothing has been sent.\n\n",
    );
    let _ = writeln!(out, "Steps to reproduce:\n{}", shown(&form.steps));
    let _ = writeln!(out, "\nExpected behavior:\n{}", shown(&form.expected));
    let _ = writeln!(out, "\nActual behavior:\n{}", shown(&form.actual));
    let _ = writeln!(
        out,
        "\nWhere does the problem occur?:\n{}",
        form.stage_label()
    );
    out.push_str("\nDiagnostic bundle zip files:\n");
    for file in bundle.files() {
        let _ = writeln!(out, "- {}", file.name);
    }
    out.push('\n');
    out.push_str(&bundle.preview());
    out.push_str(
        "\nTo attach the bundle: choose Save bundle in Report a problem and attach the saved zip \
         to the GitHub issue. If the app will not start, run `rust-app --diagnostic-bundle <path>` \
         (see docs/support-intake.md).\n",
    );
    out
}

fn shown(text: &str) -> &str {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        "(not provided)"
    } else {
        trimmed
    }
}

/// Build the prefilled bug-form URL with the field ids from the issue template. When the fields
/// do not fit in the URL length cap, open the form with a paste note and mark `too_long`.
pub fn issue_link(form: &ReportForm, bundle: &DiagnosticBundle) -> IssueLink {
    issue_link_with_limit(form, bundle, BUG_FORM_URL, REPORT_URL_MAX_BYTES)
}

pub fn issue_link_with_limit(
    form: &ReportForm,
    bundle: &DiagnosticBundle,
    base_url: &str,
    limit: usize,
) -> IssueLink {
    let signature = bundle.signature();
    let title = issue_prefill("CleanSlate bug report", "", signature).0;
    let crash_signature = signature.map(crash_tag);
    let version = version_field();
    let platform = format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH);
    let installation = installation_label();
    let stage = form.stage_label();
    let mut params: Vec<(&str, &str)> = vec![
        ("template", BUG_TEMPLATE),
        ("title", &title),
        ("steps", &form.steps),
        ("expected", &form.expected),
        ("actual", &form.actual),
        ("version", &version),
        ("platform", &platform),
        ("installation", installation),
        ("stage", stage),
    ];
    if let Some(tag) = crash_signature.as_deref() {
        params.push(("crash_signature", tag));
    }
    let full = url_with(base_url, &params);
    if full.len() <= limit {
        return IssueLink {
            url: full,
            too_long: false,
        };
    }
    const NOTE: &str = "The report text was too long to fit in this link and was copied to the \
                        clipboard. Paste it into the form fields below.";
    let mut minimal: Vec<(&str, &str)> = vec![
        ("template", BUG_TEMPLATE),
        ("title", &title),
        ("context", NOTE),
    ];
    if let Some(tag) = crash_signature.as_deref() {
        minimal.push(("crash_signature", tag));
    }
    let mut url = url_with(base_url, &minimal);
    if url.len() > limit {
        url = url_with(base_url, &[("template", BUG_TEMPLATE), ("context", NOTE)]);
    }
    if url.len() > limit {
        url = url_with(base_url, &[("template", BUG_TEMPLATE)]);
    }
    IssueLink {
        url,
        too_long: true,
    }
}

fn url_with(base_url: &str, params: &[(&str, &str)]) -> String {
    let mut url = format!("{base_url}?");
    for (index, (key, value)) in params.iter().enumerate() {
        if index > 0 {
            url.push('&');
        }
        let _ = write!(url, "{}={}", encode_component(key), encode_component(value));
    }
    url
}

fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

fn version_field() -> String {
    let version = env!("CARGO_PKG_VERSION");
    let (commit, tag) = super::build_identity();
    if let Some(tag) = tag {
        format!("{version} ({tag})")
    } else if let Some(commit) = commit {
        format!("{version} ({commit})")
    } else {
        version.to_owned()
    }
}

fn installation_label() -> &'static str {
    match super::bundle::installation_kind() {
        "release-package" => "Release package",
        "built-from-source" => "Built from source",
        _ => "Other or unknown",
    }
}

/// Build the bundle from the installed diagnostics, or from an empty temporary folder when the
/// diagnostic folder is unavailable, so a report can still be made.
pub fn current_bundle() -> DiagnosticBundle {
    if let Some(diagnostics) = current() {
        return build_bundle(&diagnostics, "", "", None);
    }
    let fallback = std::env::temp_dir().join(format!(
        "cleanslate-report-diagnostics-{}",
        std::process::id()
    ));
    match Diagnostics::open(&fallback) {
        Ok(diagnostics) => {
            let bundle = build_bundle(&diagnostics, "", "", None);
            drop(diagnostics);
            let _ = fs::remove_dir_all(&fallback);
            bundle
        }
        Err(_) => super::bundle::unavailable_bundle(),
    }
}

/// Default file name offered by Save bundle.
pub fn default_bundle_file_name() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|age| age.as_secs())
        .unwrap_or(0);
    format!("cleanslate-diagnostics-{seconds}.zip")
}

/// Open the system save dialog for a new diagnostic bundle zip.
pub fn choose_bundle_path() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Zip archive", &["zip"])
        .set_file_name(default_bundle_file_name())
        .save_file()
}

/// Write a bundle zip to `path`, never replacing an existing file.
pub fn save_bundle_at(bundle: &DiagnosticBundle, path: &Path) -> Result<(), String> {
    bundle.write_zip(path).map_err(|error| format!("{error}"))
}

/// Copy text to the system clipboard.
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows_clipboard(text)
    }
    #[cfg(target_os = "macos")]
    {
        pipe_to("pbcopy", &[], text)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        pipe_to("wl-copy", &[], text)
            .or_else(|_| pipe_to("xclip", &["-selection", "clipboard"], text))
            .or_else(|_| pipe_to("xsel", &["--clipboard", "--input"], text))
    }
}

#[cfg(target_os = "windows")]
fn windows_clipboard(text: &str) -> Result<(), String> {
    // CF_UNICODETEXT is 13 in Win32.
    const CF_UNICODETEXT: u32 = 13;
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();
    // SAFETY: the clipboard APIs are called on the window thread with a valid UTF-16 buffer and
    // every allocated handle is released on failure; the clipboard owns the handle on success.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("the clipboard is in use".into());
        }
        let result = (|| {
            if EmptyClipboard() == 0 {
                return Err("could not clear the clipboard".into());
            }
            let handle = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if handle.is_null() {
                return Err("could not allocate clipboard memory".into());
            }
            let target = GlobalLock(handle).cast::<u16>();
            if target.is_null() {
                GlobalFree(handle);
                return Err("could not lock clipboard memory".into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
            GlobalUnlock(handle);
            if SetClipboardData(CF_UNICODETEXT, handle).is_null() {
                GlobalFree(handle);
                return Err("could not set the clipboard text".into());
            }
            Ok(())
        })();
        CloseClipboard();
        result
    }
}

#[cfg(any(
    target_os = "macos",
    not(any(target_os = "windows", target_os = "macos"))
))]
fn pipe_to(program: &str, args: &[&str], text: &str) -> Result<(), String> {
    use std::{
        io::Write as _,
        process::{Command, Stdio},
    };
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "clipboard input closed".to_owned())?;
    stdin
        .write_all(text.as_bytes())
        .map_err(|error| error.to_string())?;
    drop(stdin);
    let status = child.wait().map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with {status}"))
    }
}

/// Open a URL in the default browser without a shell interpreting report text.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let operation: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: both strings are NUL-terminated UTF-16 buffers alive for the call.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (result as isize) > 32 {
            Ok(())
        } else {
            Err("The default browser could not be opened.".into())
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        open_with(program, url)
    }
}

#[cfg(not(target_os = "windows"))]
fn open_with(program: &str, url: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let status = Command::new(program)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("The default browser could not be opened.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> ReportForm {
        ReportForm {
            steps: "Open the app\nImport a file".into(),
            expected: "It opens".into(),
            actual: "It closes".into(),
            stage: 2,
        }
    }

    fn bundle() -> DiagnosticBundle {
        let dir =
            std::env::temp_dir().join(format!("cleanslate-report-unit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let diagnostics = Diagnostics::open(&dir).unwrap();
        let bundle = build_bundle(&diagnostics, "", "", None);
        let _ = fs::remove_dir_all(&dir);
        bundle
    }

    #[test]
    fn url_encodes_fields_and_falls_back_when_too_long() {
        let link = issue_link_with_limit(&form(), &bundle(), BUG_FORM_URL, 6000);
        assert!(!link.too_long);
        assert!(link.url.contains("template=bug-report.yml"));
        assert!(
            link.url
                .contains("steps=Open%20the%20app%0AImport%20a%20file")
        );
        assert!(link.url.contains("expected=It%20opens"));
        assert!(link.url.contains("actual=It%20closes"));
        assert!(link.url.contains("stage=Playback"));
        assert!(link.url.contains("installation="));
        assert!(!link.url.contains(' '));

        let mut long = form();
        long.steps = "step detail ".repeat(80);
        let fallback = issue_link_with_limit(&long, &bundle(), BUG_FORM_URL, 400);
        assert!(fallback.too_long);
        assert!(fallback.url.len() <= 400);
        assert!(fallback.url.contains("template=bug-report.yml"));
        assert!(fallback.url.contains("context="));
        assert!(!fallback.url.contains("steps="));
        assert!(fallback.url.contains("copied%20to%20the%20clipboard"));
    }

    #[test]
    fn validation_needs_steps_expected_and_actual() {
        let mut form = ReportForm::default();
        assert_eq!(form.missing(), vec!["steps", "expected", "actual"]);
        assert_eq!(form.missing_mask(), 7);
        form.steps = " \n ".into();
        form.expected = "works".into();
        form.actual = "fails".into();
        assert_eq!(form.missing(), vec!["steps"]);
        assert!(!form.is_valid());
        form.steps = "open".into();
        assert!(form.is_valid());
    }

    #[test]
    fn stage_names_match_issue_template() {
        let template = include_str!("../../.github/ISSUE_TEMPLATE/bug-report.yml");
        for stage in REPORT_STAGES {
            assert!(
                template.contains(&format!("- {stage}")),
                "missing stage {stage}"
            );
        }
    }
}
