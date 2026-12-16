# 08: Curate `src/lib.rs` interface and inline trivial pass-through modules

**Parent:** [00: CleanSlate Desktop Architecture Deepening & Seam Cleanup](00-parent-codebase-architecture-improvements.md)

**What to build:** `src/lib.rs` replaces its 18 wildcard `pub use ...::*;` glob exports with an explicit, curated domain interface, and trivial single-purpose pass-through files (`src/ownership_model.rs` and `src/button_action.rs`) that fail the deletion test are inlined into their owning modules.

**Blocked by:** 02: Separate headless Waveform cache from Iced `TimelineCanvas` adapter; 03: Quarantine legacy detector/review pipeline and decouple active ADR-0006 modules; 04: Deepen Final render, export settings, and WAV delivery into one cohesive module; 05: Organize `Project` into cohesive submodules and generic `UndoStack<T>`; 06: Extract headless `import_session` and `analysis_session` modules from `src/app.rs`; 07: Extract headless `audition_session` and `export_session` modules from `src/app.rs`

**Status:** done

## Architectural Rationale (`codebase-design`)

- **Problem**:
  - `src/lib.rs` glob-exports 18 internal modules into one flat crate root, accidentally exposing every `pub` internal helper as part of the crate interface and obscuring the actual architectural seams.
  - `src/ownership_model.rs` (9 lines) is a pure pass-through re-export of `cleanslate_ownership_model::*` plus one 3-line `From` impl — it fails the deletion test and belongs in `session_ownership.rs`.
  - `src/button_action.rs` (7 lines) is a 2-item micro-module used only by `gui_controls.rs` and `app.rs` — it fails the deletion test and belongs in `gui_controls.rs`.
- **Deepening**:
  - Replace all `pub use ...::*;` globs in `src/lib.rs` with explicit domain re-exports or curated `pub mod` seams (keeping internal benchmark/diagnostic/legacy plumbing out of the flat root namespace).
  - Inline `ownership_model.rs` into `session_ownership.rs` and `button_action.rs` into `gui_controls.rs`.
  - Update `src/bin/*`, `examples/*`, and `tests/*` imports to use the curated seams cleanly.
- **Leverage & AI-navigability**: Reading `src/lib.rs` immediately reveals CleanSlate's real modules and seams instead of a 107-line glob dump.

## Acceptance criteria

- [x] Zero `pub use ...::*;` wildcard re-exports remain in `src/lib.rs`.
- [x] `src/ownership_model.rs` is inlined into `session_ownership.rs` and `src/button_action.rs` is inlined into `gui_controls.rs`.
- [x] All crate binaries (`src/bin/*`), examples (`pan-drawing-probe`), unit tests, and integration tests compile and pass against the curated interface.
- [x] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly.

## Comments

**2026-12-12, done.** Commits `c6470f3` and `69d2156`. `lib.rs` has no wildcard re-exports; unused setters are removed.

Merged in https://github.com/Today20092/podcast-bleed-reducer/pull/41 (merge commit `5a74e78d9b6a05da1baf87742901c261d4d6c0bf`).

Checks on the final tree, for all slices together: 401 tests passed, 20 ignored, 0 failed; Clippy clean with all features and headless; four-platform CI green. `scripts/check.ps1 -Local` passed in full on the merged tree. Built with `scripts/gui-dev.ps1` and used in the real window with synthetic speech: import, examples, Analyze, playback, Mute, export and reopening.
