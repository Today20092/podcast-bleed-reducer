# 06: Extract headless `import_session` and `analysis_session` modules from `src/app.rs`

**Parent:** [00: CleanSlate Desktop Architecture Deepening & Seam Cleanup](00-parent-codebase-architecture-improvements.md)

**What to build:** Source import orchestration and supervised Analysis preview / Effective envelope lifecycle are extracted out of the 105-field `CleanSlateApp` god-module into two deep, headless state-machine modules (`import_session` and `analysis_session`) behind narrow interfaces that own their own workers, cancellation tokens, and generation counters.

**Blocked by:** 02: Separate headless Waveform cache from Iced `TimelineCanvas` adapter; 03: Quarantine legacy detector/review pipeline and decouple active ADR-0006 modules; 05: Organize `Project` into cohesive submodules and generic `UndoStack<T>`

**Status:** done

## Architectural Rationale (`codebase-design`)

- **Problem**: `src/app.rs` (~13,100 lines, 77 recent commits) orchestrates source inspection, multichannel WAV selection, import job queues, `EditorAnalysisWorker`, `EffectiveEnvelopeCache`, staleness tracking, debounce timers, and generation counters directly on `CleanSlateApp`. Understanding or testing import or analysis transitions requires loading the entire Iced app struct and maintaining `#[cfg(test)]`-only `Message` variants.
- **Deepening**:
  - **`import_session` module**: Owns `pending_imports`, `source_inspection`, `import_choices`, `import_jobs`, `source_loading`, and worker cancellation/polling behind a small headless interface returning typed domain events (e.g., `ImportUpdate::SourcesAccepted`, `ImportUpdate::WaveformsUpdated`, `ImportUpdate::Error`).
  - **`analysis_session` module**: Owns `EditorAnalysisWorker`, `supervised_result`, `EffectiveEnvelopeCache`, `effective_result`, `preview`, `preview_processing`, `preview_generation`, debounce state, and `reference_stale` behind a small headless interface (`request_analysis`, `update_parameters`, `preview_gain_edit`, `poll`, `cancel`, `is_busy`, `current_snapshot`).
  - `CleanSlateApp` delegates to these two modules and maps their typed outputs into UI view state.
- **Locality & Testability**: Generation gating, cancellation, and staleness invariants live directly beside the state they protect; "the interface is the test surface" — headless unit tests exercise import and analysis lifecycles without constructing Iced state.

## Acceptance criteria

- [x] `import_session` and `analysis_session` are headless modules (zero Iced imports) owning their worker handles, cancellation tokens, and generation counters.
- [x] `CleanSlateApp` delegates import and analysis lifecycle transitions to `import_session` and `analysis_session`, preserving safe-close busy/cancellation checks (`is_busy()` / `cancel()`).
- [x] Headless tests directly exercise `import_session` and `analysis_session` (including cancellation, generation superseding, and staleness transitions) without constructing `CleanSlateApp`.
- [x] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly.

## Comments

**2026-12-12, done.** Commit `23bc8e1`. `ImportSession` and `AnalysisSession` run without the window, with 7 headless tests. Removed an unreachable whole-session "add channels" load path.

Merged in https://github.com/Today20092/podcast-bleed-reducer/pull/41 (merge commit `5a74e78d9b6a05da1baf87742901c261d4d6c0bf`).

Checks on the final tree, for all slices together: 401 tests passed, 20 ignored, 0 failed; Clippy clean with all features and headless; four-platform CI green. `scripts/check.ps1 -Local` passed in full on the merged tree. Built with `scripts/gui-dev.ps1` and used in the real window with synthetic speech: import, examples, Analyze, playback, Mute, export and reopening.
