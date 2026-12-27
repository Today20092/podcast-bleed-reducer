# Show, confirm and correct the draft

Status: open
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

- [ ] Tests cover confirm all, undo of confirm all, correct one, dismiss one, and the export message.
- [ ] The draft state is clear without color, by keyboard, and in both themes at the compact window size.
- [ ] `scripts/check.ps1 -Local` passes, and a [GUI development](../../../docs/gui-development.md) window check is recorded.
- [ ] The owner goes from import to a confirmed result on one real recording and records the number of actions before and after.
- [ ] The [editor workflow](../../../docs/editor-workflow.md) describes the draft.

## References

[Guided analysis 04](../../guided-background-analysis/issues/04-calibration-health-and-uncertain-spot-guidance.md), [active learning survey](https://burrsettles.com/pub/settles.activelearning.pdf), [deep active learning, arXiv:2009.00236](https://arxiv.org/abs/2009.00236).
