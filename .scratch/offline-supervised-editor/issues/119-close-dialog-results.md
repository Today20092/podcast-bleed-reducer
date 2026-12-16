# Honor Save and Discard in the native close dialog

Status: claimed
Assignee: Codex
Readiness: ready-for-agent
Type: task
Blocked by: none

## Accepted scope

Owner reports that choosing No/Discard after closing leaves CleanSlate open.
Handle native and custom-label dialog results in the shared close/restart flow.
Preserve cancellation, failed-save handling and active-worker protection.

## Acceptance

- [ ] Reproduce the native No result being treated as Cancel.
- [ ] Check Yes/Save, No/Discard, Cancel and unexpected results.
- [ ] Run focused lifecycle tests and build through gui-dev.ps1.

## Results

Context-mode tools are unavailable. Existing tutorial/export edits are preserved.
