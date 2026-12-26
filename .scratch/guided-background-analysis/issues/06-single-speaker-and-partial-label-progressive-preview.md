# 06: Partial-label and single-track progressive workflow polish

**Parent:** [00: Guided Labeling & Progressive Background Analysis](00-parent-guided-background-analysis.md)

**What to build:** Edge cases around partial labeling and single-track sessions behave predictably and transparently: 1-track sessions calibrate and auto-analyze cleanly with just 1 speech example + 1 room-tone example, multi-track sessions clearly explain what remains when only some speakers are labeled, and deleting a label below the minimum threshold degrades gracefully without losing work or allowing stale exports.

**Blocked by:** 02: Per-speaker calibration checklist and instant per-label quality feedback; 03: Automatic debounced background analysis on label changes (ADR-0006 amendment)

Status: claimed
Assignee: t3/9546b080

## UX & Behavioral Contract

- **Single-track sessions**:
  - Verify and ensure 1-track sessions require only 1 usable solo speech example + 1 room-tone example (no cross-track bleed expectations), display clean single-speaker checklist wording, and trigger automatic background analysis identically to multi-track sessions.
- **Partial multi-track labeling**:
  - When a user labels Speaker 1 (and optionally Room tone) on a 3-track session, clearly show progress (`"1 of 3 speakers + room tone marked — analysis will start automatically once Speaker 2 and Speaker 3 have 1 example each"`) so the user understands *why* automatic analysis has not started yet and exactly what will trigger it.
- **Deleting or invalidating below minimum threshold**:
  - If the user deletes or edits the last solo example for a speaker (or the last room-tone example) after a previous analysis already completed:
    - Cancel any in-flight background analysis.
    - Keep the previous completed preview visible (clearly marked stale) rather than abruptly wiping the timeline or crashing.
    - Keep Final Render / Export blocked with an explicit message naming the single missing item that will resume automatic analysis.
    - As soon as the user restores that missing example (or clicks Undo), automatically resume background analysis.
- **Undo/Redo integration**:
  - Undoing or redoing reference-label edits cleanly re-evaluates checklist readiness and triggers debounced background analysis when ready.

## Acceptance criteria

- [ ] 1-track sessions complete checklist validation and automatic background analysis with 1 speech + 1 room-tone example (covered by integration test).
- [ ] Multi-track sessions with partial labels show accurate remaining-speaker progress and do not attempt doomed analysis runs until minimum readiness is met.
- [ ] Deleting the last required example for a speaker or room tone cancels in-flight analysis, marks the previous preview stale, blocks export, and automatically resumes analysis upon restoration or Undo (covered by state-transition tests).
- [ ] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly.

## Comments
