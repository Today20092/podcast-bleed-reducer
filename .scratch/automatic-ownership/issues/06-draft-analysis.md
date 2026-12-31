# Analyze a draft from automatic examples

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Readiness: ready-for-agent
Type: feature
Blocked by: 04
Spec: [Automatic ownership](../spec.md)

## Goal

After import, the engine produces a playable draft without any marked example. This ticket is the engine; 07 is the interface.

## Scope

- Add a draft example type that is separate from `ReferenceLabel`, and add the term to [CONTEXT.md](../../../CONTEXT.md).
- When background preparation finishes and examples are missing, analyze with the automatic examples from 04. Use the owner's examples for every speaker who has them, and automatic ones only for the rest.
- If any speaker or the room tone has neither, make no draft and keep today's prompts.
- Draft examples train the model but do not force decisions. `src/temporal_ownership.rs` applies every reference label exactly over its range, and a draft example must not get that power.
- Never write a draft to the project. `AnalysisSession::finish` installs its result into `Project`, so a draft needs a path that skips this.
- `can_render` and `current_snapshot` reject a draft.
- A change to the owner's examples cancels the draft run it replaces, as in the existing debounced analysis.
- Amend ADR-0006: it currently starts background analysis only once usable examples exist.

## Acceptance

- [x] Tests prove that a draft leaves the saved project file, `reference_labels()`, undo history and stored results unchanged.
- [x] Tests prove that export is refused for a draft, and allowed after confirmed examples are analyzed.
- [x] A test proves a wrong draft example does not force its range.
- [x] Turning Auto-update off, cancelling, closing and changing sources stop a draft run, and a failed draft leaves the session usable.
- [x] The ticket records time from import to playable draft on the workload of [performance ticket 04](../../desktop-performance-and-reliability/issues/04-fast-parallel-vad-and-ownership-analysis.md), if available.
- [x] `scripts/check.ps1 -Local` passes.

## Comments

### Result, 2026-12-30

- Real recording: a copy of a 10-minute, 3-track session with every example removed. The draft was on screen 21 seconds after the app started (development build, Ryzen 9 3950X, other work running). At 10 seconds speech detection was still running. This is one run of opening a project, not the workload of performance ticket 04, which was not measured.
- It trained on 10 automatic examples: 1, 4 and 4 solos and room tone.
- Whether the draft sounds right is not judged here. That needs the owner's ears and ticket 01.

### Full check

Checked at `3a63c513`, together with 07: every command of `scripts/check.ps1 -Local` passed. Tests: 483 passed, 0 failed, 27 ignored in 41 suites, receipt `20261230-154336-7657739fc6a24aff8e80d4fb623a4d3c.json`.

## References

[ADR-0006](../../../docs/adr/0006-offline-supervised-editable-envelopes.md), [guided analysis 03](../../guided-background-analysis/issues/03-automatic-debounced-background-analysis.md), [pseudo-labeling, arXiv:2106.04764](https://arxiv.org/abs/2106.04764).
