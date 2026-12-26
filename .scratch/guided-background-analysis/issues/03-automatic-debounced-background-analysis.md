# 03: Automatic debounced background analysis on label changes (ADR-0006 amendment)

**Parent:** [00: Guided Labeling & Progressive Background Analysis](00-parent-guided-background-analysis.md)

**What to build:** Once the user has marked the minimum usable examples (1 solo per speaker + 1 room tone), CleanSlate automatically runs analysis in the background — and re-analyzes automatically after subsequent label additions, resizes, speaker edits, or deletions — so the Processed waveform and audition update smoothly without forcing the user to decide when to click Analyze.

**Blocked by:** 01: Background pre-computation of fixed analysis audio, acoustic facts, and Silero VAD; 02: Per-speaker calibration checklist and instant per-label quality feedback

Status: done
Assignee: t3/e9f62d75

## UX & Behavioral Contract

- **Automatic debounced trigger**:
  - Whenever `reference_readiness` transitions to ready or any reference label / speaker assignment changes while ready, schedule a debounced background analysis (~600 ms after the last edit; never mid-drag while resizing a label edge).
  - If a previous background analysis is still running when the user makes another label edit, cancel the superseded run cleanly and start the new run with the latest snapshot (generation-guarded so older results can never overwrite newer ones).
  - Because ticket `01` pre-computes fixed `JointFacts` and `FixedVad`, label-triggered updates only refit room/bleed transfers, train the small logistic models, and evaluate ownership — keeping updates fast.
- **Uninterrupted workspace & clear stage feedback**:
  - While background analysis is running, keep the last completed Processed waveform and audition available (do not blank the workspace or interrupt Original/Processed/Removed playback).
  - Show a calm, non-blocking status naming the current stage (`"Updating analysis · fitting speaker models…"`), and smoothly swap in the new `AnalysisPreview` + live `EffectiveEnvelopes` on completion.
  - If a background run fails (e.g., model fit rejection), retain the previous completed preview (marked stale) and show the specific recovery guidance without losing user edits.
- **Explicit controls & export safety**:
  - Retain an explicit **Re-analyze** action (e.g., to retry after fixing an issue) and an optional **Auto-update** toggle (on by default) so users doing heavy bulk label cleanup can pause background runs if desired.
  - **Final render and Export remain strictly blocked** while background analysis is pending, running, or stale (preserving ADR-0006 export integrity).
- **Documentation / ADR update**:
  - Amend `docs/adr/0006-offline-supervised-editable-envelopes.md` and `docs/ownership-explained.md` to document debounced automatic background analysis alongside the preserved safety/staleness/export invariants.

## Acceptance criteria

- [x] Adding the final missing minimum example (e.g., last speaker solo or room tone) automatically triggers debounced background analysis without clicking Analyze.
- [x] Rapid label edits coalesce via debounce and cancel superseded in-flight background runs; stale completions are discarded (verified by deterministic generation/cancellation tests).
- [ ] Active playback and the previous completed preview remain uninterrupted while background analysis runs, and live audition envelopes update smoothly when the new result completes.
- [x] Final render and Export are blocked while background analysis is pending, in-flight, or failed/stale (covered by tests).
- [x] Manual Re-analyze and Auto-update pause/resume toggle work predictably.
- [x] `docs/adr/0006-offline-supervised-editable-envelopes.md` and `docs/ownership-explained.md` are updated to match the new contract.
- [x] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly.

## Comments

- 2026-12-16 results: `scripts/check.ps1 -Local` passed on `c746434`. Test `examples_start_and_update_analysis_without_a_request` covers the automatic first run, coalesced edits, export blocking while stale, pause/resume and cancel. Window check (same build as ticket 02): a fully labelled 4-second synthetic project analyzed by itself, showed Re-analyze and enabled Export. Still open: playback staying uninterrupted during an update was not exercised by hand, and no listening check was done, so this ticket stays claimed. The progress line was not observed (the run was too short).
- 2026-12-25 owner decision: the owner waived the hand check of uninterrupted playback during an update and the listening check, so this ticket is done. Neither check was run.
