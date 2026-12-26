# 05: One-click editable suggestions for initial room tone and solo speaker examples

**Parent:** [00: Guided Labeling & Progressive Background Analysis](00-parent-guided-background-analysis.md)

**What to build:** Once background fixed evidence (`FixedVad` + `JointFacts`) is ready on a session that is still missing room tone or a speaker's solo example, CleanSlate proposes 1 clear candidate quiet moment and 1 clear candidate solo moment per missing speaker that the user can audition and accept with one click — removing the tedious manual hunt for initial examples while keeping human confirmation authoritative.

**Blocked by:** 01: Background pre-computation of fixed analysis audio, acoustic facts, and Silero VAD; 02: Per-speaker calibration checklist and instant per-label quality feedback

Status: claimed
Assignee: t3/9546b080

## UX & Behavioral Contract

- **Candidate discovery from existing fixed evidence (zero new ML models)**:
  - **Candidate room tone**: find the cleanest contiguous ~1.5–3.0 s span where all tracks have very low `FixedVad` speech probability and low speech-band energy (`JointFacts`).
  - **Candidate solo speaker**: for each speaker missing a solo example, find a high-confidence ~2.0–4.0 s span where that track has high `FixedVad` speech probability and strong positive relative dominance over all other tracks (and low `FixedVad`/energy on other tracks relative to dominance).
  - If no sufficiently clean candidate exists (e.g., constant crosstalk or silence), omit the suggestion cleanly rather than proposing a bad span.
- **Explicit human confirmation (ADR-0006 trust boundary)**:
  - Suggestions are **never** silently saved as `ReferenceLabel`s or used to train the ownership model until the user explicitly accepts them.
  - Display each suggestion inline next to its missing checklist item (from ticket `02`) and optionally as a subtle dashed ghost range on the timeline when hovered/focused, with three clear actions: **Play** (auditions that range), **Accept** (commits it as a normal editable `ReferenceLabel`, which triggers ticket `03`'s background analysis), and **Dismiss** (hides or cycles to the next candidate).
  - Once accepted, the label behaves identically to a manually drawn label (resizable, editable, undoable, persisted in the project).

## Acceptance criteria

- [ ] Candidate finder deterministically identifies valid room-tone and per-speaker solo spans from `FixedVad` + `JointFacts` on multi-track fixtures, returning `None` when no clean span exists.
- [ ] Suggestions are strictly non-authoritative until accepted: unaccepted suggestions never enter `Project::reference_labels()`, training rows, or saved project files.
- [ ] Users can **Play**, **Accept**, or **Dismiss** each suggestion directly from the calibration checklist; accepting creates a standard undoable `ReferenceLabel` and updates the checklist immediately.
- [ ] Accepting a suggestion preserves timeline focus and integrates cleanly with ticket `02` validation and ticket `03` automatic background analysis.
- [ ] Unit tests cover candidate selection accuracy on synthetic solo/bleed/room-tone fixtures, empty/noisy fallback (`None`), and non-persistence of unaccepted suggestions.
- [ ] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly.

## Comments
