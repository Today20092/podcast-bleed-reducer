# Show which speaker examples analysis rejected

Status: claimed
Assignee: t3/69e22c80-d283c317e4ce9c58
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

- [ ] Readiness reports the rejected example ids with the plain message.
- [ ] The analysis session keeps the rejected ids across the next run and clears
      them when the examples pass.
- [ ] `scripts/check.ps1 -Local` passes.
- [ ] Native visual check of the red marks, or an explicit limitation, recorded.

## Results

## Comments

2026-12-16: Recovered from `origin/wip/development-snapshot-2026-12-16`
(commit e07f452), where it had no ticket. That snapshot built it on the old base
f7284da and kept the ids in the app; it never reached `main`. On `main` the
ids come from `EditorAnalysisWorker` and live in `AnalysisSession`, which owns
the worker.
