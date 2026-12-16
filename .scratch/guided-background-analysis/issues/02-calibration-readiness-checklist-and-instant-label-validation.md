# 02: Per-speaker calibration checklist and instant per-label quality feedback

**Parent:** [00: Guided Labeling & Progressive Background Analysis](00-parent-guided-background-analysis.md)

**What to build:** Users no longer have to guess how many examples to mark or wait until Analyze fails to discover a bad label: the Speaker examples section shows a clear per-speaker + room-tone checklist explaining the exact starting goal (1 clear solo example per speaker + 1 quiet room-tone moment), and each label is checked immediately upon creation or resize for length, level clarity, and source validity.

**Blocked by:** 01: Background pre-computation of fixed analysis audio, acoustic facts, and Silero VAD

Status: done
Assignee: t3/e9f62d75

## UX & Behavioral Contract

- **Answer "how many should I make?" at the point of decision**:
  - Replace the plain `"Examples needed: ..."` sentence with a compact **calibration checklist** listing each speaker and Room tone with clear state:
    - Needed (e.g., `Speaker 2 · mark 1 clear solo moment (~2s+)`)
    - Ready (e.g., `Speaker 1 · 1 example (3.4s) ✓`)
    - Needs fixing (e.g., `Speaker 2 · example too quiet — resize or move`)
  - Include one short, reassuring line explaining the rule: *"Start with 1 clear solo example per speaker and 1 quiet moment. You can add more anytime if you hear mistakes."*
- **Instant per-label quality feedback**:
  - As soon as a reference label is added, resized, or its speakers are changed, run a fast, non-blocking check (using pre-computed 16 kHz analysis audio when ready, or falling back to waveform/source bounds until 16 kHz prep completes, then re-checking automatically once 16 kHz audio finishes):
    - Flag labels too short to provide usable training frames (e.g. `< 0.15s` / fewer than 3 complete 32 ms frames).
    - Flag solo/overlap labels whose speaker RMS is not clearly above the calibrated room-tone floor (matching `reference_readiness` rules).
    - Flag stale labels created before a source change.
  - Surface the specific, actionable reason directly beside the affected label in the examples list and highlight it on the timeline — never waiting until a full Analyze run fails.
  - Re-evaluate existing speech labels automatically when a room-tone label is added or edited (since room tone establishes the floor comparison).
- **Predictable focus**: Preserve the user's timeline scroll/zoom and selection when feedback updates.

## Acceptance criteria

- [x] Calibration checklist displays each assigned speaker and Room tone with live count, total duration, and clear needed/ready/needs-fixing state.
- [x] Creating or resizing a too-short or too-quiet reference label flags it immediately with an actionable explanation and timeline highlight without requiring a manual Analyze click.
- [x] Adding or updating a room-tone label automatically re-validates existing speech labels against the updated noise floor.
- [x] Labels created while 16 kHz pre-computation (ticket `01`) is still running are re-checked automatically as soon as 16 kHz audio becomes available.
- [x] Unit/UI tests cover checklist states, instant too-short/too-quiet detection, and room-tone re-validation.
- [x] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly.

## Comments

- 2026-12-16 results: per the owner's design "B" decision of the same day, the checklist became a chip in each track header plus a room-tone chip above the tracks (until the sound dock exists); count shows on the chip, duration and reason on hover and in the examples list. The "too short" check needs no code because saving requires 0.25 s. `scripts/check.ps1 -Local` passed on `c746434` (02 and 03 together). Tests: `states_follow_saved_and_checked_examples`, `examples_are_checked_as_they_change_without_analyzing`. Window check with a debug build of `c746434` (SHA-256 `966B76854D8F4B9203FC617393DF5E217F71D56117F56482727101D776C078F4`) on 4-second synthetic projects: "Fix example", "Mark a solo moment" and "Room tone" chips and the red timeline example showed as expected. Not checked by hand: chip clicks, tooltips, example resize, light theme, narrow window, keyboard.
