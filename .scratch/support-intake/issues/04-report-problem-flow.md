# In-app Report a problem flow

Status: done
Assignee: t3/406caed8
Readiness: ready-for-agent
Type: feature
Blocked by: 02
Spec: [Support intake](../spec.md)

## Goal

From inside the app, a user can describe a problem, attach the diagnostic bundle, and either open a prefilled GitHub issue or save the bundle and copy the text for another way to share.

## Scope

- Entry point in the shipped app: a **Report a problem** action next to the existing help/links (Blood window panel/menu; `blood-ui/main.blood`, `main_tests.blood`, `engine.blood` + `crates/engine-ffi/`). Reuse existing help/GitHub links rather than duplicating them. The Iced Help menu keeps its current GitHub / Report a bug / Copy version info links; add the new flow there only if the same engine calls make it trivial.
- Form fields first: what happened (steps), expected, actual, optional email ignored/never stored; area/stage selector matching the issue template; free text kept in memory only until the user copies/submits, never written to logs or bundles.
- Preview: show exactly what the bundle and copied report will contain (redacted text from ticket 02) before sending.
- Primary action **Open GitHub issue**: build the prefilled bug-form URL with the report fields (within safe URL length; if too long, copy the report text to clipboard and open the form with a note). Use the existing public issue chooser / bug form URL.
- Fallback actions: **Save bundle** (zip to a user-chosen or default path) and **Copy report** (text + bundle location/instructions). Works offline and without a browser.
- Never send anything automatically. Clipboard failures show a manual copy path.
- Tests: URL construction and length fallback, form validation (steps/expected/actual required like the issue form), preview matches bundle, no free text leaked into diagnostic files, Blood screen rules tests for the new panel.

## Acceptance

- [x] A user can complete the flow and get a prefilled GitHub issue URL, or save bundle + copy text, without network.
- [x] Preview lists the same files/fields contained in the saved zip.
- [x] Free-form text never enters logs, breadcrumbs or the bundle.
- [x] Blood tests/checks pass; focused Rust/engine tests pass; record evidence in ticket.

## Comments

Implemented in `src/support/report.rs` (form validation, template-matching stages, prefilled bug-form URL with 6000-byte fallback, preview/copied report text, bundle save, clipboard and browser helpers), `crates/engine-ffi/src/lib.rs` (`cs_report_set`, `cs_report_set_stage`, `cs_report_missing`, `cs_report_text`, `cs_report_act`, async save dialog result polled by `cs_tick`), `blood-ui/engine.blood`, `blood-ui/main.blood` (**Report a problem** screen from import, listen and problem screens, fields first, stage choices, preview, Open GitHub issue / Save bundle / Copy report, manual copy path on clipboard failure) and `blood-ui/main_tests.blood`. Docs and issue template wording updated to match the 2.0 window.

Checks run:
- `scripts/check.ps1 -Local -Fast` — fmt, strict clippy, lib tests passed (357 passed, 13 ignored).
- `cargo test -p rust-app --test support_report` via `scripts/resource-guard.ps1` + `scripts/local-build-settings.ps1` — 3 passed (URL encoding/length fallback, crash signature prefill, preview matches saved zip and free text absent from log/crash/bundle).
- `cargo test -p cleanslate-engine` via resource guard/local settings (`report_ffi`) — 1 passed; `cargo clippy -p cleanslate-engine --all-targets -- -D warnings` passed.
- `blood-ui/check.ps1` — `blood check` and `blood test` passed (29 passed, 0 failed).
- `node --test .github/scripts/test-triage-issue.mjs` — 14 passed.

Limitations: Save bundle opens the system save dialog on a worker thread without an owner window handle (may appear behind the window on some setups); Windows clipboard/ShellExecute and the real save dialog were not clicked through in a running GUI window here (unit/FFI/headless checks only).
