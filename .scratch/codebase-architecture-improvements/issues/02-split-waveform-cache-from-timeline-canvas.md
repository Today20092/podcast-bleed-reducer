# 02: Separate headless Waveform cache from Iced `TimelineCanvas` adapter

**Parent:** [00: CleanSlate Desktop Architecture Deepening & Seam Cleanup](00-parent-codebase-architecture-improvements.md)

**What to build:** The 2,173-line `src/waveform.rs` is split cleanly at the headless-vs-GUI seam into a purely headless `waveform_cache` module (peak building, mipmap levels, cache persistence) and a `#[cfg(feature = "desktop-ui")]` `timeline_canvas` Iced adapter module, removing dead-code suppressions and stopping headless domain code from depending on GUI canvas definitions.

**Blocked by:** 01: Consolidate storage, atomic writes, hashing, and source stamps into one deep `storage` module

**Status:** done

## Architectural Rationale (`codebase-design`)

- **Problem**: `src/waveform.rs` combines headless peak building/caching (`WaveformCache`, `WaveformBuilder`, disk persistence) with an 850-line Iced `TimelineCanvas` widget, `ZoomDrag`, and pointer interaction handling. Because both live in one file, `src/lib.rs` has to suppress dead-code warnings on non-GUI builds (`#[cfg_attr(not(feature = "desktop-ui"), allow(dead_code))]`) and navigating Waveform cache persistence requires wading through Iced drawing code.
- **Deepening**:
  - Keep `waveform_cache` headless and feature-gate-free: peak building, streaming refinement, mipmap queries, and cache load/save using `storage`.
  - Move `TimelineCanvas`, `TimelineCanvasState`, `WaveformDisplay`, `ExampleEvent`, and `ZoomDrag` into a `#[cfg(feature = "desktop-ui")]` `timeline_canvas` UI adapter module.
- **Locality & Testability**: Headless waveform cache tests run cleanly without `desktop-ui`; canvas rendering/interaction lives in its own focused UI adapter.

## Acceptance criteria

- [x] `waveform_cache` contains zero Iced imports or UI-only types and compiles cleanly with `--no-default-features` without `#[allow(dead_code)]`.
- [x] `TimelineCanvas` and related Iced drawing/interaction types live in a `#[cfg(feature = "desktop-ui")]` `timeline_canvas` module.
- [x] Non-destructive Waveform cache semantics (incomplete cache displays as loading, never silence) and all existing waveform/multichannel tests pass unchanged.
- [x] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` pass cleanly.

## Comments

**2026-12-12, done.** Commit `e43fb91`. `src/waveform_cache.rs` is headless; `src/timeline_canvas.rs` holds the Iced drawing.

Merged in https://github.com/Today20092/podcast-bleed-reducer/pull/41 (merge commit `5a74e78d9b6a05da1baf87742901c261d4d6c0bf`).

Checks on the final tree, for all slices together: 401 tests passed, 20 ignored, 0 failed; Clippy clean with all features and headless; four-platform CI green. `scripts/check.ps1 -Local` passed in full on the merged tree. Built with `scripts/gui-dev.ps1` and used in the real window with synthetic speech: import, examples, Analyze, playback, Mute, export and reopening.
