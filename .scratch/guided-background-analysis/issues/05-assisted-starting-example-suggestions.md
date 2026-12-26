# 05: One-click editable suggestions for initial room tone and solo speaker examples

**Parent:** [00: Guided Labeling & Progressive Background Analysis](00-parent-guided-background-analysis.md)

**What to build:** Once background fixed evidence (`FixedVad` + `JointFacts`) is ready on a session that is still missing room tone or a speaker's solo example, CleanSlate proposes 1 clear candidate quiet moment and 1 clear candidate solo moment per missing speaker that the user can audition and accept with one click — removing the tedious manual hunt for initial examples while keeping human confirmation authoritative.

**Blocked by:** 01: Background pre-computation of fixed analysis audio, acoustic facts, and Silero VAD; 02: Per-speaker calibration checklist and instant per-label quality feedback

Status: done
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

- 2026-12-25: Built. `src/example_suggestions.rs` is the pure finder: `ExampleSuggestions::find` reads the fixed speech detection (`FixedVad` probabilities) and the fixed speech-band levels (the `SpeechBandFacts` that `JointFacts` and the acoustic evidence share) in 32 ms frames. Room tone is the 1.5–3.0 s span where every track has speech ≤ 0.1 and sits at least 20 dB under its own loud level (never digital silence), ranked by how far under. A solo is a 2.0–4.0 s span where that track has speech ≥ 0.8 and is at least 6 dB above every other track, pauses up to 4 frames bridged, ranked by mean dominance. A long run gives its middle; nothing clean enough gives `None`. `AnalysisSession.suggestions` receives them when background preparation succeeds and is cleared when the sources change; they are never part of `Project`. A needed example's chip (track header, room-tone chip) is followed by "Suggested <time>" with Play, Accept and Dismiss, through the one `Suggestion` legacy-button entry (explicit speaker or room tone, as `MarkExample`; recorded in `docs/agents/actions-and-shortcuts.md`). Accept sets the range and speaker and applies `SaveReference`, the path of a drawn example, so validation, the undo entry, export invalidation and the automatic-analysis trigger are shared; it restores the owner's selection state and leaves the timeline alone. Play selects the range and uses the selection audition, as Play example does. Dismiss clears that suggestion. New tests: `example_suggestions::tests::{finds_room_tone_and_each_speakers_solo, spans_keep_to_the_length_limits, the_cleanest_room_tone_wins, bleed_is_not_a_solo_and_short_pauses_stay_inside_one, crosstalk_silence_and_steady_noise_offer_nothing}`, `app::tests::suggestions_stay_out_of_the_project_until_accepted` (non-persistence, Dismiss, Accept, undo), and one assertion in `analysis_session::tests::opened_sources_prepare_in_background_and_analyze_reuses_them`. Skipped optional parts: the dashed ghost range on the timeline (Play shows the range as the selection instead) and cycling to another candidate on Dismiss (it hides). Limits: thresholds are untuned against real recordings; a track with no signal at all gets no room-tone suggestion; suggestions come only from background preparation, not from an Analyze that ran first; a dismissed or stale suggestion is not recomputed until the sources are prepared again; Play and the buttons' layout have no test. On the owner's instruction no local build, test, `scripts/check.ps1 -Local` or `scripts/gui-dev.ps1` run was made (only `cargo fmt --all`), so CI on the pull request is the first compile. Docs: `docs/editor-workflow.md`, `docs/gui-development.md`, `docs/agents/actions-and-shortcuts.md`.
- 2026-12-25 CI: PR #95 checks passed on `1176551` for linux-x64, macos-arm64 and windows-x64 (build, clippy and tests). No local build, `scripts/gui-dev.ps1` window check or listening check was run, on the owner's instruction.
