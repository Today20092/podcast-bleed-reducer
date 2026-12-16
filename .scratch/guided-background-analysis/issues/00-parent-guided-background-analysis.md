# 00: Parent — Guided Labeling & Progressive Background Analysis

**Type:** parent
**Status:** ready-for-agent
**Scope:** CleanSlate Desktop (`rust-app`) — pre-computing label-independent analysis evidence, guiding users on how many examples to mark, instant per-label quality validation, automatic debounced background analysis, post-analysis calibration health / uncertain-spot guidance, and optional editable starting suggestions.
**Out of scope:** Changing the core logistic ownership model architecture or Silero VAD weights, silently promoting unverified auto-guesses into authoritative human references, weakening export staleness/source-validation gates, or plugin workspaces.

## UX Intent & Problem Statement

Today, CleanSlate's supervised calibration workflow forces users to guess:

1. **How many examples to mark before analyzing** — the inspector only lists missing speakers/room tone, with no clarity on minimum vs. recommended examples or whether a label they just drew is usable.
2. **Delayed failure discovery** — `reference_readiness` (too quiet, too short, stale) only runs *after* clicking Analyze and waiting for 16 kHz audio preparation.
3. **Cold wait on Analyze** — label-independent work (`16 kHz analysis audio`, `JointFacts`, `FixedVad`) sits idle while the user auditions and marks examples, then blocks when Analyze is clicked.
4. **Manual re-analyze loop with no stopping cue** — users must decide when to click Analyze and have no signal after analysis about whether their calibration is already strong or where another example would actually improve borderline regions.

### Target User Outcomes

- Users know immediately that **1 clear solo example per speaker + 1 quiet room-tone moment** is enough to start, and see instant feedback if any example is too short or too quiet.
- Heavy label-independent evidence runs in the background right after import, so once the minimum examples exist, CleanSlate **analyzes automatically in the background** (and updates automatically as labels change) without interrupting playback.
- After analysis, users get a clear signal: either they're ready to audition, or they can jump directly to a specific uncertain/uncalibrated spot where another example will help.

## Architecture & ADR-0006 Contract

Implementing agents must:

1. Read `AGENTS.md`, `CONTEXT.md`, `docs/adr/0006-offline-supervised-editable-envelopes.md`, and `docs/ownership-explained.md`.
2. Preserve every ADR-0006 safety invariant:
   - Human reference labels remain the sole authoritative training/constraint truth (suggestions are never auto-committed without explicit user acceptance).
   - Cancelled or failed background runs never overwrite the last completed analysis preview.
   - Final render and export remain blocked whenever analysis is pending, running, stale, or incomplete.
   - Original, Processed, and Removed audition stay uninterrupted while background analysis updates.
3. Amend `docs/adr/0006-offline-supervised-editable-envelopes.md` in ticket `03` to record the transition from manual-only Analyze to debounced background analysis with manual override.
4. Use CleanSlate domain vocabulary from `CONTEXT.md` (reference label, room tone, local ownership, analysis preview, effective envelope, final render).
5. Verify each child ticket with focused unit/UI tests and `scripts/check.ps1 -Local` (plus `scripts/gui-dev.ps1` for GUI tickets), recording results under `## Comments`.

## Child Ticket Graph

| # | Ticket | Area | Blocked by | Status |
| --- | --- | --- | --- | --- |
| 01 | [Background pre-computation of fixed analysis audio, acoustic facts, and Silero VAD](01-background-fixed-evidence-precomputation.md) | Engine & Worker | None | `ready-for-agent` |
| 02 | [Per-speaker calibration checklist and instant per-label quality feedback](02-calibration-readiness-checklist-and-instant-label-validation.md) | Calibration UX | 01 | `ready-for-agent` |
| 03 | [Automatic debounced background analysis on label changes (ADR-0006 amendment)](03-automatic-debounced-background-analysis.md) | Progressive Analysis | 01, 02 | `ready-for-agent` |
| 04 | [Post-analysis calibration health summary and "Jump to uncertain spot" guidance](04-calibration-health-and-uncertain-spot-guidance.md) | Refinement UX | 03 | `ready-for-agent` |
| 05 | [One-click editable suggestions for initial room tone and solo speaker examples](05-assisted-starting-example-suggestions.md) | Assisted Calibration | 01, 02 | `ready-for-agent` |
| 06 | [Partial-label and single-track progressive workflow polish](06-single-speaker-and-partial-label-progressive-preview.md) | Edge Cases & States | 02, 03 | `ready-for-agent` |

## Execution Frontier

- **Wave 1 (unblocked immediately):** `01`
- **Wave 2:** `02` (after `01`)
- **Wave 3:** `03` (after `01`, `02`), `05` (after `01`, `02`)
- **Wave 4:** `04` (after `03`), `06` (after `02`, `03`)

*(Note: Performance tickets `02` and `04` in `.scratch/desktop-performance-and-reliability/issues/` substantially accelerate the fixed pre-computation and refit loop, but are not hard blockers for this UX track.)*

## Parent Acceptance Criteria

- [ ] All child tickets `01`–`06` are `Status: done` with recorded verification evidence.
- [ ] A new session reaches its first live Processed/Removed preview automatically after marking 1 clear solo example per speaker and 1 room-tone example, without guessing label counts or waiting on cold VAD after labeling.
- [ ] `docs/adr/0006-offline-supervised-editable-envelopes.md` and `docs/ownership-explained.md` accurately reflect the progressive background analysis workflow.
- [ ] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly on `development`.

## Comments

- 2026-12-11: Created from UX-intent and algorithm workflow review of CleanSlate Desktop calibration and analysis.
