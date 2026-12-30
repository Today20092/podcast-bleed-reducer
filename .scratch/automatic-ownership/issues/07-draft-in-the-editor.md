# Show, confirm and correct the draft

Status: claimed
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Readiness: ready-for-agent
Type: feature
Blocked by: 06
Spec: [Automatic ownership](../spec.md)

## Goal

The owner imports, hears a draft, checks it and confirms it, instead of approving each example before hearing anything.

## Scope

- Label the preview plainly as a draft made from automatic examples. Show the automatic examples on the timeline in a style distinct from the owner's.
- One action confirms all automatic examples. It saves them through the existing `SaveReference` validation as one undo step, and the normal analysis then runs.
- Each example can also be played, accepted, corrected or dismissed on its own. Marking a speaker by hand replaces that speaker's automatic examples.
- Export stays unavailable for a draft and says what to do next.
- "Next uncertain spot" works on a draft.
- Register new commands as [actions and shortcuts](../../../docs/agents/actions-and-shortcuts.md) requires.

## Acceptance

- [x] Tests cover confirm all, undo of confirm all, correct one, dismiss one, and the export message.
- [x] The draft state is clear without color, by keyboard, and in both themes at the compact window size.
- [x] `scripts/check.ps1 -Local` passes, and a [GUI development](../../../docs/gui-development.md) window check is recorded.
- [ ] The owner goes from import to a confirmed result on one real recording and records the number of actions before and after.
- [x] The [editor workflow](../../../docs/editor-workflow.md) describes the draft.

## Comments

### Result, 2026-12-30

- Window check on a copy of a real 10-minute, 3-track session without examples, commit `bc4ad3cd`: maximized and at 980×940, dark. The draft heading, "Confirm 10 automatic examples", the dashed outlines and the export note all show, and nothing is cut off. That check found the list heading saying "Examples · 0"; it now says "0 + 10 automatic".
- Both themes at the compact 960×900 are drawn by `a_draft_is_confirmed_corrected_or_dismissed_and_never_exported`, which also finds the words on screen.
- Keyboard: "Confirm automatic examples" is a registered command that takes a shortcut in Settings. It has no default key.
- Still open: the owner's own run from import to a confirmed result, with the number of actions before and after.

### Full check

Checked at `3a63c513`, together with 06: every command of `scripts/check.ps1 -Local` passed. Tests: 483 passed, 0 failed, 27 ignored in 41 suites, receipt `20261230-154336-7657739fc6a24aff8e80d4fb623a4d3c.json`.

## References

[Guided analysis 04](../../guided-background-analysis/issues/04-calibration-health-and-uncertain-spot-guidance.md), [active learning survey](https://burrsettles.com/pub/settles.activelearning.pdf), [deep active learning, arXiv:2009.00236](https://arxiv.org/abs/2009.00236).
