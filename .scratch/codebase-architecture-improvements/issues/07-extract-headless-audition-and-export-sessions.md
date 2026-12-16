# 07: Extract headless `audition_session` and `export_session` modules from `src/app.rs`

**Parent:** [00: CleanSlate Desktop Architecture Deepening & Seam Cleanup](00-parent-codebase-architecture-improvements.md)

**What to build:** Live Original/Processed/Removed audition orchestration and Final render/export orchestration are extracted out of `CleanSlateApp` into two deep, headless modules (`audition_session` and `export_session`), leaving `src/app.rs` as a slim Iced adapter with `#[cfg(test)]`-only `Message` variants removed where headless interfaces cover the test surface.

**Blocked by:** 04: Deepen Final render, export settings, and WAV delivery into one cohesive module; 06: Extract headless `import_session` and `analysis_session` modules from `src/app.rs`

**Status:** done

## Architectural Rationale (`codebase-design`)

- **Problem**: After ticket `06`, `CleanSlateApp` still directly manages live playback handles (`audition`, `idle_audition`, `audition_output`, `audition_preparation`, `audition_mode`, `monitor_db`, `reference_audition`) and Final render/export staging (`processing`, `exporting`, `export_dialog`, `pending_export`, `export_outcome`, `render_generation`), plus a 51-line `src/app/project_files.rs` `impl CleanSlateApp` split that isn't a real seam.
- **Deepening**:
  - **`audition_session` module**: Owns `AuditionPreparation`, `AuditionOutput`, active/idle `LiveAudition`, `AuditionMode`, `monitor_db`, solo state, and `ReferenceAudition` behind a small headless interface (`start`, `stop`, `seek`, `set_mode`, `set_monitor`, `replace_envelopes`, `poll`, `is_playing`).
  - **`export_session` module**: Owns `ExportDialog` state, `RenderGeneration`, Final render and export worker handles, cancellation, and `export_outcome` acknowledgment behind a small headless interface (`prepare_render`, `export_to`, `invalidate`, `poll`, `cancel`, `is_busy`).
  - Remove `#[cfg(test)]`-only `Message` variants that existed only to poke internal orchestration state, moving those tests onto the headless session interfaces.
  - Fold or cleanly align `src/app/project_files.rs` with the slimmed Iced adapter.
- **Locality & Leverage**: `CleanSlateApp` becomes a focused Iced UI adapter mapping view layout and user input onto four deep headless session modules (`import_session`, `analysis_session`, `audition_session`, `export_session`).

## Acceptance criteria

- [x] `audition_session` and `export_session` are headless modules (zero Iced imports) owning their playback/export handles, generation gates, and cancellation tokens.
- [x] `CleanSlateApp` delegates audition and export lifecycle operations to these modules while preserving safe-close worker draining and export-acknowledgment gating.
- [x] Obsolete `#[cfg(test)]`-only `Message` variants in `src/app.rs` are removed in favor of direct tests on the headless session interfaces.
- [x] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly.

## Comments

**2026-12-12, done.** Commit `5226ece`. `AuditionSession` and `ExportSession` run without the window, with 5 headless tests.

Merged in https://github.com/Today20092/podcast-bleed-reducer/pull/41 (merge commit `5a74e78d9b6a05da1baf87742901c261d4d6c0bf`).

Checks on the final tree, for all slices together: 401 tests passed, 20 ignored, 0 failed; Clippy clean with all features and headless; four-platform CI green. `scripts/check.ps1 -Local` passed in full on the merged tree. Built with `scripts/gui-dev.ps1` and used in the real window with synthetic speech: import, examples, Analyze, playback, Mute, export and reopening.
