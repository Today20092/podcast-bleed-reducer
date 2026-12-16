# 03: Quarantine legacy detector/review pipeline and decouple active ADR-0006 modules

**Parent:** [00: CleanSlate Desktop Architecture Deepening & Seam Cleanup](00-parent-codebase-architecture-improvements.md)

**What to build:** Active ADR-0006 modules (acoustics, ownership, temporal decisions, effective envelopes, supervised render, export, and editor workflow) no longer depend on historical detector or review-list modules (`prepared_analysis.rs`, legacy `engine::run*`, `joint_detector::regions`, `calibration.rs`, or `review.rs`), which are quarantined behind a dedicated `legacy` seam for baseline/comparison binaries and historical tests.

**Blocked by:** 01: Consolidate storage, atomic writes, hashing, and source stamps into one deep `storage` module

**Status:** done

## Architectural Rationale (`codebase-design`)

- **Problem**: Two product generations leak across every seam:
  - 60+ active call sites across 13 modules import `crate::prepared_analysis::check_cancelled` solely for a 5-line cancellation helper, coupling the entire active codebase to a superseded `PreviewCache` module.
  - `src/acoustics.rs` imports `joint_detector::JointFacts` solely for 32 ms speech-band levels and pair correlations while ~700 lines of `joint_detector.rs` are the retired heuristic classifier.
  - `src/supervised_render.rs` constructs a throwaway `ReviewWorkspace::from_ownership` from the retired `review.rs` module just to serialize `supervised_warnings` into `report.json`, and `CleanSlateApp` still retains an obsolete `review: Option<ReviewWorkspace>` field.
  - `src/engine.rs` mixes live shared types (`AutomixParameters`, `GainEnvelope`, `RenderBlocker`, `validate_source_metadata`) with the retired batch pipeline (`RunRequest`, `run*`, `Decision`, `Region`, `Protection`).
- **Deepening**:
  - Move `check_cancelled` and `RenderBlocker` into the core `storage`/session seam, and `validate_source_metadata` beside media/audio source validation.
  - Move `GainEnvelope` beside `EffectiveTrackEnvelope` in `effective_envelope.rs` (its live producer) and move the 32 ms speech-band acoustic feature extractor into `acoustics.rs`.
  - Move ownership warning grouping directly onto `TemporalOwnership`, eliminating `supervised_render.rs` and `app.rs` dependencies on `ReviewWorkspace`.
  - Quarantine retired detector/review/batch-run modules behind a clearly named `legacy` seam retained only for `detector_quality`, `ownership_diagnose`, `ownership_evaluate`, `preview_benchmark`, and commit `6a60cc2` baseline checks.
- **Locality & Deletion Test**: Removes accidental cross-generation coupling; an engineer or agent working on the ADR-0006 pipeline never has to read ~2,500 lines of retired detector code.

## Acceptance criteria

- [x] Zero active ADR-0006 modules (`acoustics`, `session_ownership`, `temporal_ownership`, `effective_envelope`, `supervised_render`, `export`, `editor_workflow`, `import`, `audio_io`, `media`, `wav_delivery`, `references`, `app`) import `prepared_analysis`, `calibration`, `review`, or retired `engine::run*` / `joint_detector::regions`.
- [x] `TemporalOwnership` directly supplies grouped warnings for `supervised_render` `report.json` with identical serialized JSON output.
- [x] `AutomixParameters` serde compatibility (including legacy `transition_ms`), `Project` retained `review_states` metadata, and all comparison/release-gate binaries (`src/bin/*`) continue to compile and pass tests.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

**2026-12-12, done.** Commit `9e283fb`. The v0.4.1 engine, calibration, prepared analysis and review live in `src/legacy/`. Comparison and release-gate tools and the saved calibration section of project files still use it.

Merged in https://github.com/Today20092/podcast-bleed-reducer/pull/41 (merge commit `5a74e78d9b6a05da1baf87742901c261d4d6c0bf`).

Checks on the final tree, for all slices together: 401 tests passed, 20 ignored, 0 failed; Clippy clean with all features and headless; four-platform CI green. `scripts/check.ps1 -Local` passed in full on the merged tree. Built with `scripts/gui-dev.ps1` and used in the real window with synthetic speech: import, examples, Analyze, playback, Mute, export and reopening.
