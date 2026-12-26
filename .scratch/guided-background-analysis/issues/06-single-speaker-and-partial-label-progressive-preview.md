# 06: Partial-label and single-track progressive workflow polish

**Parent:** [00: Guided Labeling & Progressive Background Analysis](00-parent-guided-background-analysis.md)

**What to build:** Edge cases around partial labeling and single-track sessions behave predictably and transparently: 1-track sessions calibrate and auto-analyze cleanly with just 1 speech example + 1 room-tone example, multi-track sessions clearly explain what remains when only some speakers are labeled, and deleting a label below the minimum threshold degrades gracefully without losing work or allowing stale exports.

**Blocked by:** 02: Per-speaker calibration checklist and instant per-label quality feedback; 03: Automatic debounced background analysis on label changes (ADR-0006 amendment)

Status: done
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

- 2026-12-25 (t3/9546b080): Results. No local build, test or GUI check was run, on the owner's instruction for this machine: CI on the pull request is the first compile and the first run of these tests, so the fourth acceptance check (`scripts/check.ps1 -Local`, `scripts/gui-dev.ps1`) is still open.
  - Already true, now covered by tests: readiness needs one solo example for each track's speaker plus room tone and nothing between tracks, so one track needs 1 + 1; automatic analysis only starts once the background check of the current examples is ready (`launch_auto`), so partial labels never start a run; `mark_stale` cancels the run in flight, keeps the last preview, marks it stale and schedules the debounced run; Remove, Undo and Redo of examples all go through it; Export is unavailable while the analysis is stale.
  - Changed: `example_status::progress` builds the progress line from the cached readiness (speaker count, speakers without a solo example, room tone), and `next_action` shows it in place of "Add a room-tone example." and "Add a clear speech example for each speaker.". With Auto-update off it says "Analyze is ready once …". A one-track session gets wording without a count or speaker number, and its chip and prompt say "speech" instead of "solo moment". `Readiness.missing_speakers` now holds speaker IDs instead of display strings. `docs/editor-workflow.md` describes the line and the deleted-example behaviour.
  - New tests: `example_status::tests::progress_names_what_analysis_still_waits_for`; `analysis_session::tests::one_track_analyzes_itself_from_one_speech_and_one_room_tone_example`; `analysis_session::tests::a_deleted_last_example_keeps_the_stale_preview_until_it_is_restored`; `app` test `deleting_the_last_example_blocks_export_and_names_it_until_undo`. The polling helper `idle` of the ticket 03 test is now shared by these tests.
  - Not changed: the Analyze button still runs on request with examples missing and reports which are missing; the preview is retained.
  - Open risk: no test analyzed a one-track project before. If the one-track test fails in CI, the failure message is the analysis error and shows what one track lacks.
- 2026-12-25 CI: PR #95 checks passed on `1176551` for linux-x64, macos-arm64 and windows-x64 (build, clippy and tests). No local build, `scripts/gui-dev.ps1` window check or listening check was run, on the owner's instruction.
