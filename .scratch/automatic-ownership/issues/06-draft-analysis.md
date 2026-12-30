# Analyze a draft from automatic examples

Status: claimed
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
- [ ] The ticket records time from import to playable draft on the workload of [performance ticket 04](../../desktop-performance-and-reliability/issues/04-fast-parallel-vad-and-ownership-analysis.md), if available.
- [ ] `scripts/check.ps1 -Local` passes.

## References

[ADR-0006](../../../docs/adr/0006-offline-supervised-editable-envelopes.md), [guided analysis 03](../../guided-background-analysis/issues/03-automatic-debounced-background-analysis.md), [pseudo-labeling, arXiv:2106.04764](https://arxiv.org/abs/2106.04764).
