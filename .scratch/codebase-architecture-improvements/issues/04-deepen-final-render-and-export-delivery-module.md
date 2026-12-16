# 04: Deepen Final render, export settings, and WAV delivery into one cohesive module

**Parent:** [00: CleanSlate Desktop Architecture Deepening & Seam Cleanup](00-parent-codebase-architecture-improvements.md)

**What to build:** The four tightly coupled files responsible for Final render and validated WAV delivery (`supervised_render.rs`, `export.rs`, `export_settings.rs`, and `wav_delivery.rs`) are deepened into one cohesive `delivery` module with private submodules and a small, self-contained interface that encapsulates `RenderGeneration`, RIFF 4 GiB validation, lossless float32 staging, and integer TPDF dither.

**Blocked by:** 01: Consolidate storage, atomic writes, hashing, and source stamps into one deep `storage` module; 03: Quarantine legacy detector/review pipeline and decouple active ADR-0006 modules

**Status:** done

## Architectural Rationale (`codebase-design`)

- **Problem**: One domain concept — Final render and validated WAV delivery — is fragmented across four files that reach into each other's internals: `export.rs` parses `supervised_render`'s `report.json`, accesses `RenderGeneration.0` directly, duplicates RIFF 4 GiB checks already in `export_settings::check_riff_size`, and is the sole caller of `wav_delivery::encode_delivery`.
- **Deepening**: Consolidate into one deep `delivery` module (`src/delivery/mod.rs` with private `settings.rs`, `render.rs`, `wav_encoder.rs`) presenting a narrow interface: `ExportSettings`, `RenderGeneration` (with private inner mutex), `SupervisedRenderSnapshot`, `prepare_render`, `prepare_export`, and `publish`.
- **Locality & Testability**: All two-phase render-then-deliver invariants (never dither twice, single RIFF-limit check, generation-gated atomic commit, source re-validation) sit in one place and are tested directly through the `delivery` interface.

## Acceptance criteria

- [x] `supervised_render.rs`, `export.rs`, `export_settings.rs`, and `wav_delivery.rs` are consolidated into one `delivery` module with private submodules and encapsulated `RenderGeneration` internals.
- [x] RIFF 4 GiB size validation is defined once and shared by both planning and encoding paths.
- [x] All ADR-0006 Final render / export invariants (lossless float32 intermediate before integer TPDF dither, cancellation, generation gating, atomic publication, bit-exact WAV delivery) pass existing and migrated tests.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

**2026-12-12, done.** Commit `5e20389`. `src/delivery/` owns the Final render, export settings and WAV encoding.

Merged in https://github.com/Today20092/podcast-bleed-reducer/pull/41 (merge commit `5a74e78d9b6a05da1baf87742901c261d4d6c0bf`).

Checks on the final tree, for all slices together: 401 tests passed, 20 ignored, 0 failed; Clippy clean with all features and headless; four-platform CI green. `scripts/check.ps1 -Local` passed in full on the merged tree. Built with `scripts/gui-dev.ps1` and used in the real window with synthetic speech: import, examples, Analyze, playback, Mute, export and reopening.
