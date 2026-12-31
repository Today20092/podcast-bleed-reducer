# In-app Report a problem flow

Status: open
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

- [ ] A user can complete the flow and get a prefilled GitHub issue URL, or save bundle + copy text, without network.
- [ ] Preview lists the same files/fields contained in the saved zip.
- [ ] Free-form text never enters logs, breadcrumbs or the bundle.
- [ ] Blood tests/checks pass; focused Rust/engine tests pass; record evidence in ticket.
