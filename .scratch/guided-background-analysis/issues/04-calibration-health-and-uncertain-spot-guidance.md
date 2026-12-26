# 04: Post-analysis calibration health summary and "Jump to uncertain spot" guidance

**Parent:** [00: Guided Labeling & Progressive Background Analysis](00-parent-guided-background-analysis.md)

**What to build:** After analysis completes, CleanSlate tells the user whether their current examples are already sufficient or specifically where adding another example will improve results — surfacing uncalibrated bleed pairs and borderline ownership regions with a one-click **"Jump to spot to label"** action so users never guess whether to add more labels.

**Blocked by:** 03: Automatic debounced background analysis on label changes (ADR-0006 amendment)

Status: claimed
Assignee: t3/9546b080

## UX & Behavioral Contract

- **Compute actionable calibration diagnostics from existing analysis outputs** (no extra heavy passes):
  - Inspect `SessionAcoustics` directed `AcousticTransfer` statuses (`TransferStatus::Unreliable` / missing bleed fits between speaker pairs).
  - Inspect completed ownership probabilities for notable **borderline / ambiguous spans** outside already-labeled ranges (contiguous spans where a track's ownership estimate hovers in the `0.2..0.8` hysteresis band with non-trivial speech activity, ranked by duration/ambiguity).
  - Never present raw ML jargon (loss numbers, L2 penalties, gradient norms) as the primary UI; translate into plain user decisions.
- **Calm, decision-focused feedback**:
  - When all bleed pairs are calibrated (or cleanly below room floor) and borderline spans are minimal: show a reassuring one-line status — e.g., *"Calibration looks solid · audition Processed/Removed and add examples only if you hear mistakes."*
  - When specific bleed pairs are `Unreliable` or notable borderline spans exist: show a concise, non-alarming prompt (e.g., *"Speaker 2 bleed into Speaker 1 could use a clearer solo example"* or *"3 borderline spots found — labeling one can sharpen detection"*) paired with a quiet **"Next uncertain spot"** button.
- **Direct action on the timeline**:
  - Clicking **"Next uncertain spot"** centers/zooms the timeline viewport on the candidate span (without overwriting user manual edits or creating a label automatically) so the user can immediately listen and, if needed, mark who is speaking — which then triggers ticket `03`'s background update.
  - Keep this separate from the retired review queue: no mandatory triage list or export blocker — it is purely an optional, helpful navigation aid.

## Acceptance criteria

- [ ] Analysis results include a lightweight, deterministic calibration-health summary identifying unreliable bleed pairs and ranked unlabeled borderline (`0.2..0.8`) spans.
- [ ] Strong calibrations show a calm "ready to audition" reassurance without noisy warnings; weak bleed pairs or borderline spans show plain-language guidance and a **"Next uncertain spot"** button.
- [ ] Clicking **"Next uncertain spot"** navigates the timeline cleanly to the span without mutating project state or blocking export.
- [ ] Adding a reference label over a suggested uncertain spot removes it from the remaining borderline candidates after background re-analysis.
- [ ] Unit tests verify borderline-span ranking, exclusion of already-labeled ranges, and plain-language summary generation.
- [ ] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly.

## Comments
