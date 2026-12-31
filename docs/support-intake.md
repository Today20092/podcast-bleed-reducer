# Support diagnostics

CleanSlate keeps a small private record of what the app did and what failed, so a bug report can show the version, recent steps and error without exposing recordings, project names or personal paths. Nothing is sent anywhere automatically: reports are local until you choose to copy, save or open GitHub.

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

A crash record contains the app version, version family, OS and architecture, commit or tag when available, error class, redacted message, redacted panic location, a stable crash signature, application stack frames, the full redacted backtrace and a copy of the latest 64 breadcrumbs. The signature is a SHA-256 hash of the version family (major.minor), error class and crash site, so the same crash keeps the same signature across repeated runs and patch releases, while different sites differ.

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

## Bundle and CLI fallback

Later tickets add the text-only diagnostic bundle zip with a preview, exposed through **Help → Report a problem → Save bundle** and as the engine CLI fallback `rust-app --diagnostic-bundle <path>` for startup failures where the window cannot open. Bundles use the same redaction and caps, contain no audio or project files, and are only created when the user chooses to save or copy them.

Until those flows land, the manual fallback is to open the diagnostic folder above and share only the text files you have checked. Do not attach recordings, `.cleanslate` projects or other personal files to a public issue.
