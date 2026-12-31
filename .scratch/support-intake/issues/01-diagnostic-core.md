# Diagnostic core: redacted log, breadcrumbs and crash record

Status: claimed
Assignee: t3/406caed8
Readiness: ready-for-agent
Type: feature
Blocked by: none
Spec: [Support intake](../spec.md)

## Goal

The engine keeps a small, private, local record of what the app did and what failed, so a report can show version, recent steps and the error without exposing the user's files.

## Scope

- A diagnostics module in the Rust engine (single owner), usable by the Iced binary, the Blood engine path and `crates/engine-ffi/` where needed.
- Rotating local log with a fixed size cap and bounded file count, under the existing app data location (`src/storage/paths.rs`, e.g. `LOCALAPPDATA/CleanSlate/diagnostics/` on Windows; mac/Linux equivalents).
- Breadcrumb ring buffer of recent high-level actions and outcomes (import started/finished, analysis started/finished/failed/cancelled, export started/finished/failed, project open/save, settings changed by name only). Each entry has time offset, kind, outcome and duration; never file contents, audio data or free text the user typed.
- Redaction performed before anything is written: replace home/user directories, project and recording paths and names, usernames, and any token-like strings with stable placeholders (`<user>`, `<project>`, `<recording>`, `<path>`). The raw values must not reach disk.
- Crash record on panic (Rust panic hook) and on explicit fatal-error reporting: app version, commit/tag if available, OS/arch, error class, message with redaction, stack/backtrace with only application frames emphasized, and a crash signature (fingerprint) that is stable for the same crash site and version family. Full stack stays local; ticket 07 may share only class + app frames + signature.
- Pruning: old crashes and rotated logs beyond the caps are deleted at startup.
- Hooks installed by every entry point that runs the GUI (Iced `src/main.rs` and Blood engine startup). Installing twice must be harmless.
- Tests with a realistic sensitive fixture (Windows and Unix-style paths, recording names, a username) asserting: useful log/breadcrumb/crash fields are present, private values never appear in written files, caps hold, and signature is stable across repeated panics and differs between distinct sites.
- Document the diagnostic folder and privacy rules in a short doc (e.g. `docs/support-intake.md` or existing diagnostics page) linked from the issue template later (ticket 05).

## Acceptance

- [x] Triggering a test panic writes a crash record with redacted message, app frames and signature; no private fixture string appears.
- [x] Log and breadcrumbs rotate/prune within caps; entries redact paths and names before writing.
- [x] Both GUI entry points install the hooks; normal startup adds no visible UI change.
- [x] Focused tests pass and `scripts/check.ps1 -Local -Fast` passes; ticket records commands and results.

## Comments

- Implemented `src/support/` (single owner `Diagnostics`): rotating redacted log (`clean.log` + 2 rotated, 256 KiB each), 64-entry breadcrumb ring, panic hook and explicit `record_fatal`, crash JSON with stable signature (version family + class + site), emphasized app frames, full redacted backtrace, commit/tag metadata, startup pruning (20 crash files, 30 days), and redaction (`<user>`, `<project>`, `<recording>`, `<path>`, `<token>`). Wired app breadcrumbs for import, analysis, export, project open/save and settings changed by name; recording/project names are registered on load. Hooks install from `src/main.rs` and `cs_open` in `crates/engine-ffi/src/lib.rs` (idempotent). Added `docs/support-intake.md` with folder, privacy rules and upcoming bundle/CLI fallback (`--diagnostic-bundle <path>`).
- Ran `pwsh -NoProfile -File scripts/check.ps1 -Local -Test support::` -> 8 passed (5 diagnostics + 3 redaction tests with the sensitive fixture).
- Ran `pwsh -NoProfile -File scripts/check.ps1 -Local -Fast` -> fmt/clippy pass, 348 lib tests passed, 13 ignored (one earlier run hit the existing Windows `updater::transaction::tests::parent_wait_ignores_path_casing_and_closes_its_handle_on_unwind` handle-release flake; rerun passed).
- Ran `pwsh -NoProfile -File scripts/check.ps1 -Local` -> all script checks, fmt, clippy, headless `--no-default-features` check, all non-ignored tests and ownership-model tests passed.
- Not verified: hands-on Blood UI startup (UI unchanged; hook call is one line in `cs_open`); bundle zip and `--diagnostic-bundle` CLI are left to ticket 02, only documented here.
