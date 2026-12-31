# Support diagnostics

CleanSlate keeps a small private record of what the app did and what failed, so a bug report can show the version, recent steps and error without exposing recordings, project names or personal paths. By default nothing is sent anywhere automatically: reports are local until you choose to copy, save or open GitHub. Automatic error reports are an opt-in setting, off by default, and stay local unless a receiver endpoint is configured.

## Diagnostic folder

The Rust engine owns all diagnostic files under the application data folder:

| Platform | Folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\CleanSlate\diagnostics\` |
| macOS | `~/Library/Application Support/io.github.Today20092.CleanSlate/diagnostics/` |
| Linux | `$XDG_DATA_HOME/cleanslate/diagnostics/` or `~/.local/share/cleanslate/diagnostics/` |

The folder holds:

- `clean.log`, `clean.log.1`, `clean.log.2`: the current and two rotated logs. Each file is capped at 256 KiB; older rotated files are deleted at startup and on rotation.
- `crashes/crash-<timestamp>-<pid>-<attempt>-<signature>.json`: one record per Rust panic or explicit fatal error. At most 20 records are kept, and records older than 30 days are deleted at startup.

A crash record contains the app version, version family, OS and architecture, commit or tag when available, error class, redacted message, redacted source location, a stable crash signature, application stack frames, the full redacted backtrace and a copy of the latest 64 breadcrumbs. The signature is a SHA-256 hash of the version family (major.minor), error class, crash site, application stack frames and normalized message kind (digits, timestamps, memory addresses and symbol hashes are normalized out). The same crash keeps the same signature across repeated runs and patch releases, different crash sites differ, and addresses or timestamps never change it. Reports show the signature as `[crash:<signature>]`; the engine exposes that tag and the prefilled issue title/body helper (`crash_tag`, `issue_prefill`).

The breadcrumb ring buffer keeps the latest 64 high-level actions with a time offset, kind, outcome and optional duration: import, analysis, export, project open/save and settings changed by name only. It never stores audio, file contents or free text the user typed.

## Privacy rules

Redaction happens before anything is written to disk. Log lines, breadcrumb labels and crash messages and backtraces replace private values with stable placeholders:

- `<user>` for usernames and home directories;
- `<project>` for `.cleanslate` project paths and registered project names;
- `<recording>` for audio file paths and registered recording names;
- `<path>` for other absolute paths;
- `<token>` for token-like strings, bearer values and `token=`, `password=` style assignments.

The home and user directories come from the environment and from paths seen at runtime. The app can also register loaded recording and project names with the diagnostics module. Raw private values never reach a diagnostic file. Diagnostics never include audio, project contents, screenshots or the text a person typed.

The full redacted backtrace stays in the local crash record. A future shared report may include only the error class, application frames and signature.

## Entry points and hooks

Both GUI entry points install the diagnostics hooks:

- the Iced binary calls `rust_app::support::install()` first in `src/main.rs`;
- the Blood window calls `rust_app::support::install()` in `cs_open` in `crates/engine-ffi/src/lib.rs`, before the engine starts.

Installing again is harmless. Startup only creates or prunes files under the diagnostic folder, so the window looks the same as before. A panic or explicit fatal error records a crash file even when it happens before the window opens.

## Unexpected exit prompt

A GUI run writes `diagnostics/running.json` when it opens and removes it on a clean exit. If that marker is still there on the next start, or a newer crash record was never offered, the engine returns one prompt for the Blood window: **CleanSlate closed unexpectedly last time. Report it?** It appears as a dismissible banner over the normal screen, so it never blocks playback, project loading or the rest of the window.

- **Report it** opens the report flow with **Actual behavior** prefilled from the redacted crash message and signature, and the newest crash included in the bundle.
- **Dismiss** hides the banner. The engine remembers the crash signature and app version in `diagnostics/recovery.json`, so the same crash is offered at most once; a newer crash signature or app version prompts once again. Repeated unexpected exits without a crash record are also offered once per version.
- Markers older than 30 days, crash records older than 30 days and crash records beyond the 20 newest are pruned.
- Startup failures before the window opens (for example the installation lock failure or an engine open failure) write a startup crash record. The next successful launch offers it even when no running marker was written. When the window will not open at all, the `--diagnostic-bundle` CLI fallback below still works.
- The shipped Blood window shows the prompt. The Iced window records the marker, startup failures and clean exits, but has no prompt dialog of its own.

## Diagnostic bundle

The engine turns the local diagnostic record into one text-only zip. It never contains audio, screenshots, project files or raw paths, and it is only created when the user saves it or runs the CLI fallback. A plain-text preview of the exact same contents is available to the UI and printed by the CLI before anything is shared.

| Entry | Contents |
| --- | --- |
| `manifest.json` | `bundle_format_version` (`1`), `created_utc` (UTC ISO timestamp), `app_version`, `version_family`, `commit` and `tag` (or `null`), `os`, `arch`, `installation` (`release-package`, `built-from-source` or `unknown`), `crash_included`, `crash_signature` and `crash_tag` (`[crash:<signature>]`) or `null`, and the list of `files` in the zip. |
| `environment.txt` | Version summary with build commit when known, platform (`os (arch)`), graphics backend and adapter, window scale, display refresh when available (otherwise `unavailable`), and installation type. |
| `log.txt` | Tail of the current and rotated redacted logs, capped at 128 KiB. |
| `breadcrumbs.txt` | Latest 64 redacted high-level actions with elapsed time, kind, outcome and optional duration. When the live buffer is empty or only has the startup marker (for example in the CLI fallback after a restart), the newest crash record's breadcrumb copy is used. |
| `crash.txt` | Only the newest crash record, when one exists: timestamp, version, platform, error class, signature as `Signature: [crash:<signature>]`, redacted message and location, application frames and redacted backtrace. Omitted when there is no crash record. The plain-text preview (also the copied report text) puts `Crash signature: [crash:<signature>]` at the top when a crash is included. |
| `timings.txt` | Recent `analysis` and `export` breadcrumbs that have a duration, with outcome and duration in milliseconds, or a line saying none were recorded. |

The whole zip is capped at 512 KiB (each entry has its own smaller cap), and the bundle is built from the already-redacted files under the diagnostic folder, so the same privacy rules apply.

## Bundle CLI fallback

When the window cannot open, the app creates the same bundle without starting the GUI:

```powershell
# Packaged Windows build (2.0); source builds use rust-app.exe
.\CleanSlate.exe --diagnostic-bundle <path>
```

The zip is written to `<path>` and the preview is printed to standard output when a console is attached. An existing file is never replaced; choose a new path. Exit codes are `0` for success, `2` when the path is missing, and `1` for any write or diagnostic-folder failure. The app reads the diagnostic folder listed at the top of this page, so the same redaction and caps apply.

## Report a problem in the app

The Blood 2.0 window opens the flow from **Report a problem** on the import and listening screens, and from the problem screen. Steps to reproduce, Expected behavior and Actual behavior come first, followed by the same "Where does the problem occur?" choices as the bug form. All three text fields are required to open the GitHub issue; the optional email field of older issue forms is not collected or stored.

Free text stays in memory only and is never written to logs, breadcrumbs, crash records or the bundle. The **Preview** shows exactly the report text and the redacted bundle files that will be copied or saved.

- **Open GitHub issue** opens the public bug form with the fields prefilled from the issue template query. If the fields would make the URL longer than 6000 bytes, the app copies the report text to the clipboard and opens the form with a note to paste it into the fields instead.
- **Save bundle** writes the zip through the same bundle builder and preview shown above using the system save dialog. An existing file is never replaced.
- **Copy report** copies the form text, the bundle file list and the bundle preview. Both fallback actions work offline and without a browser.

Nothing is sent automatically; the user still reviews and submits the GitHub form. If the clipboard cannot be written, the app keeps the report text in the Preview and shows the manual copy path. The Iced window keeps its existing **Help → Report a problem** link to the issue chooser, **GitHub** and **Copy version info**. Do not attach recordings, `.cleanslate` projects or other personal files to a public issue.

## Automatic error reports

The engine owns an **Automatic error reports** setting in `diagnostics/error-reports.json` with three choices:

| Setting | Behavior |
| --- | --- |
| `Off` (default) | Nothing is collected, queued or sent. Any queued report is deleted. |
| `Ask me` | A crash report is kept locally in the queue (at most 20). The next-launch prompt opens the **Error reports** review screen with the exact payload. The **Report a problem** screen also reaches it and waits for explicit approval before anything is sent. |
| `Automatic` | Same local queue, plus sending to the configured receiver with at most 3 delivery attempts per report. With no receiver endpoint it behaves like `Ask me`, stays local only, and the setting says so. |

The payload is strictly limited to the fields below. It never includes panic message text, the full stack trace, file or project paths, usernames, project or recording names, breadcrumbs or the text typed into the report form:

```json
{
  "error_class": "panic",
  "signature": "<64 hex characters>",
  "app_frames": ["0: rust_app::support::crash_record | at src/app.rs:2877:17"],
  "app_version": "2.0.0",
  "commit": "<build commit when known>",
  "os": "windows",
  "arch": "x86_64"
}
```

Release packages have no symbols, so the single frame names the line of CleanSlate source code that failed. Builds with symbols list the application functions.

The exact JSON body is previewed in the setting and is the same body that approval or automatic delivery posts. Release packages carry `error_report_endpoint` in `package-manifest.json`, pointing at the owner's Cloudflare Worker receiver in [infra/support-receiver](../infra/support-receiver/README.md) (`https://support-receiver.ayoub-abedrabbo.workers.dev/v1/reports`), which validates the fields and stores each report in KV for 90 days. Source builds have no default endpoint; set `CLEANSLATE_ERROR_REPORT_ENDPOINT` at build time or runtime, edit `error_report_endpoint` in a local `package-manifest.json`, or use the `endpoint` field in `diagnostics/error-reports.json`. No third-party service is called and no endpoint is used unless one of these is set.

Environment overrides force error reports off without changing the saved setting: `CLEANSLATE_ERROR_REPORTS=off` or `DO_NOT_TRACK=1`. While either override is active the engine collects nothing, drops any queued report, refuses to enable the setting and shows the forced-off state in the window. `Off` and a missing endpoint never trigger a network request.
