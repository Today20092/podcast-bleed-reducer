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

- [x] Every split-take change on the snapshot branch is on `main` or listed as missing and landed.
- [x] A test shows a source stamp changes when any part of a take changes.
- [x] A test shows later parts are not imported twice, whether selected with the first part or after it.
- [x] A test shows a lone WAV still imports and stamps as before.
- [ ] `scripts/check.ps1 -Local` passes, including `cargo clippy --all-targets`.

## Comments

2026-12-16, t3/b9fe8b5a: compared `origin/main` (`9b3b513`) with
`origin/wip/development-snapshot-2026-12-16`. `main` already has every
split-take behavior from the snapshot, and more:

- `src/split_take.rs`: `main` is a superset. It adds the early return when no
  next part exists, the `checked_add` timecode overflow guard, and the
  `overflowing_timecode_ends_the_take` and
  `only_numbered_wav_names_are_candidates` tests. The snapshot lacks them.
- Stamp summing over parts: on `main` in `src/storage/source_stamp.rs`
  (the snapshot had it in `src/waveform.rs`).
- Import filter for later parts: on `main` in
  `ImportSession::inspect_due` (`src/import_session.rs`); the snapshot had it in
  `src/app.rs`.
- `SourceReader::len()` and its callers: on `main` in `src/storage/reader.rs`,
  `src/media.rs` and `src/project.rs`.
- `pan-drawing-probe` no longer includes `waveform.rs` on `main`, so the
  snapshot's compile failure does not apply.

No production code changed. Added tests:

- `storage::source_stamp::tests::a_split_take_stamp_covers_every_part_and_a_lone_file_stamps_itself`:
  a lone WAV stamps its own size; adding a second part changes the stamp; a
  newer write time on the second part alone (same size) makes the stamp stale.
- `import_session::tests::later_parts_of_a_split_take_are_never_imported_on_their_own`:
  queuing both parts imports only the first; queuing the second part after the
  first was imported adds nothing.
- Lone-WAV import is covered by the existing
  `files_are_inspected_accepted_once_and_reloaded`.

`scripts/check.ps1 -Local -Test split_take`: 6 passed, 0 ignored.
