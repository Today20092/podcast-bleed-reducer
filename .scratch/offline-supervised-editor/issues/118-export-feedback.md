# Make WAV export completion and failures visible

Status: done
Assignee: Codex
Readiness: ready-for-agent
Type: task
Blocked by: 28, 51 (both done)

## Accepted scope

Owner request 2026-11-04: completion is too easy to miss in general status text.
Show a persistent, prominent completion notice beside export controls with the
saved destination. Keep failed-export details visible for retry/diagnosis.
Do not claim success before validated publication. Clear an old outcome when a
new export starts or another project opens. Preserve existing export safety.

The owner also reports an SD-card failure; its error text is no longer available.
Inspect the existing removable-media path, but do not infer a hardware cause or
change storage behavior without a reproducer.

## Acceptance

- [x] Controller regression covers pending, success, failure and notice lifetime.
- [x] Focused export checks and GUI development build pass.
- [x] Native visual check, or explicit limitation, recorded.

## Results

Work started on development with pre-existing tutorial/editor modifications;
preserve those changes. Context-mode tools are unavailable in this session.

Implemented an independent export outcome beside export controls, using existing
theme success/error colors and a 20px heading. Only the publication worker's
successful result produces completion. Errors from preparation, worker startup
and saving remain visible across unrelated status changes. A new submitted
export, project load or project reset clears the previous outcome.

All library tests pass: 228 passed, 11 existing ignored. The real local-analysis
and destination-retry regression also checks failure visibility, clearing during
retry and the final saved destination. The new controller regression covers
pending publication and persistence across general-message clearing.

Standard scripts/check.ps1 -Local passed its script fixtures and formatting,
then stopped at a pre-existing assign_op_pattern warning in untracked
src/app/tutorial.rs:53. This unrelated tutorial edit is preserved. Initial test
launch also encountered a transient missing iced crate / PowerShell allocation
error; the subsequent build and library run succeeded. No clean RED is claimed.

SD diagnosis: Windows currently lists G: as exFAT with about 79 GB free and F:
as an empty removable slot. The owner could not recover the error text or drive
identity. Existing ticket 51 already provides staged destination publication,
contextual errors and source reconnect handling. No failing SD hardware scenario
was reproduced and no storage change is justified by the available evidence.

Final verification: export/export_settings/native_delivery/supervised_delivery
passed 28 tests; scripts/gui-dev.ps1 -BuildOnly passed in 143.64 seconds.
git diff --check passes. Built source: development f7284da plus existing and
current uncommitted changes. Executable:
C:/Users/User/AppData/Local/CleanSlate/BuildCache/debug/rust-app.exe.
Build receipt: C:/Users/User/AppData/Local/CleanSlate/BuildReceipts/20261104-124210-7c4b5ef57b3e40fd82b0de1c6370b7ba.json.
Executable SHA256: AB929CE181912D046AD23C87748C3FCB6CAD4597A34723FEDBC6DFF181FD675C.
Built executable --package-self-check passes offline inference, analysis,
save/reopen, render and cancellation.

Limitations: native rendered notice/long-path layout and physical SD export were
not exercised. The supplied screenshots establish the incumbent surface; widget
construction and controller/real-publication regressions are automated evidence,
not visual acceptance. No release, installation replacement or storage workaround.
