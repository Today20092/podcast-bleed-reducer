# Show which speaker examples analysis rejected

Status: done
Readiness: ready-for-agent
Type: task
Blocked by: none

## Accepted scope

Owner-requested work recovered from the snapshot. When analysis refuses to run
because some speaker or room-tone examples are unusable, the owner could not
tell which ones: the message named internal reference numbers. The editor
must point at them:

- List each rejected example in red in the speaker examples, marked "needs
  fixing".
- Draw rejected examples in the error color on the timeline.
- Under "Preview failed", list each rejected example with Show and Delete.
- Write the readiness messages in plain words with times (`m:ss`) instead of
  reference numbers, and say how to fix each problem: a missing solo example,
  missing room tone, an example made before the sources changed, or an example
  too quiet on its speaker's track.
- Keep the marks while the next analysis runs. Clear them when an analysis
  accepts the examples or another project opens.

Do not change which examples readiness accepts.

## Acceptance

- [x] Readiness reports the rejected example ids with the plain message.
- [x] The analysis session keeps the rejected ids across the next run and clears
      them when the examples pass.
- [x] `scripts/check.ps1 -Local` passes.
- [x] Native visual check of the red marks, or an explicit limitation, recorded.

## Results

2026-12-16, PR #67 (head `24a7fd1` before this record):

- Readiness: `tests/reference_labels.rs::references_require_current_usable_solos_and_room_tone` asserts `failed_labels == [bad]` and the plain "example at 0:00–0:00 is too quiet" message.
- Session: `analysis_session::tests::rejected_examples_stay_marked_until_an_analysis_accepts_them` asserts that the ids are kept while the next run works and cleared once a run accepts the examples, and that the error starts with "Your examples need fixing".
- `tests/editor_workflow.rs` now expects the rewritten message ("examples need fixing") instead of the old word "reference". That stale assertion was the CI failure on `4e06fdc`.
- `scripts/check.ps1` (full mode, a superset of `-Local`) passed in CI on windows-x64, linux-x64, macos-x64 and macos-arm64 at `24a7fd1`. The local run was skipped because the build lock was shared.
- Native visual check: not done. No window-automation tool was available. Following the owner's choice for ticket 118 the same day, the PR merges on test proof. The red timeline marks and the "needs fixing" rows are covered by state tests only, not by pixels.

## Comments

2026-12-16: Recovered from `origin/wip/development-snapshot-2026-12-16`
(commit e07f452), where it had no ticket. That snapshot built it on the old base
f7284da and kept the ids in the app; it never reached `main`. On `main` the
ids come from `EditorAnalysisWorker` and live in `AnalysisSession`, which owns
the worker.
