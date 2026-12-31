# Diagnostic core: redacted log, breadcrumbs and crash record

Status: open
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

- [ ] Triggering a test panic writes a crash record with redacted message, app frames and signature; no private fixture string appears.
- [ ] Log and breadcrumbs rotate/prune within caps; entries redact paths and names before writing.
- [ ] Both GUI entry points install the hooks; normal startup adds no visible UI change.
- [ ] Focused tests pass and `scripts/check.ps1 -Local -Fast` passes; ticket records commands and results.
