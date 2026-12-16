# Cover recorder split takes with tests

Status: claimed
Assignee: t3/b9fe8b5a
Readiness: ready-for-agent
Type: task
Blocked by: none

## Scope

Recorders split a long take into files at their file-size limit
(`261207-T001_0001.WAV`, `_0002.WAV`, ...). CleanSlate reads such a take as one
source ([editor workflow](../../../docs/editor-workflow.md)). Commit `b4037f1`
added this; the development snapshot branch
`wip/development-snapshot-2026-12-16` holds an older copy of the same work.

Compare `main` with that branch and land only what `main` lacks. Behavior must
not change when `main` already has it.

## Acceptance

- [ ] Every split-take change on the snapshot branch is on `main` or listed as missing and landed.
- [ ] A test shows a source stamp changes when any part of a take changes.
- [ ] A test shows later parts are not imported twice, whether selected with the first part or after it.
- [ ] A test shows a lone WAV still imports and stamps as before.
- [ ] `scripts/check.ps1 -Local` passes, including `cargo clippy --all-targets`.

## Comments
