# 01: Consolidate storage, atomic writes, hashing, and source stamps into one deep `storage` module

**Parent:** [00: CleanSlate Desktop Architecture Deepening & Seam Cleanup](00-parent-codebase-architecture-improvements.md)

**What to build:** All filesystem durability, working-directory resolution, atomic file/directory publication, cancellable content hashing, and source-stamp inspection live behind one deep `storage` module interface instead of being scattered across `project.rs`, `audio_io.rs`, `waveform.rs`, `storage.rs`, and `storage_io.rs`.

**Blocked by:** None (can start immediately)

**Status:** done

## Architectural Rationale (`codebase-design`)

- **Problem**: `storage.rs` (77 prod lines) and `storage_io.rs` are split across a shallow seam, while `atomic_save` and `fingerprint_cancellable`/`fingerprint_progress` sit at the bottom of `project.rs`, `AtomicOutput` sits in `audio_io.rs`, and `SourceStamp` sits in the 2,173-line Iced `waveform.rs` file. This creates inverted dependencies (`appearance.rs` and `sound.rs` import `project::atomic_save`; headless modules import `waveform::SourceStamp`) and forces 14+ files to hand-roll hex SHA-256 helpers.
- **Deepening**: Consolidate into one cohesive `storage` module (with private submodules if helpful, e.g., `atomic`, `hash`, `paths`, `source_stamp`) owning:
  - OS working-directory resolution (`LOCALAPPDATA\CleanSlate`, macOS Application Support, XDG) and local-project guards
  - `atomic_save` and `AtomicOutput` (staged directory publication)
  - `SourceReader`, Windows error-guidance context, and `SourceStamp`
  - Cancellable file fingerprinting and shared SHA-256 hex/JSON-digest helpers
- **Locality & Leverage**: Eliminates inverted dependencies across `appearance`, `sound`, `waveform`, `export`, and `supervised_render`; gives every durability and source-integrity invariant one authoritative home.

## Acceptance criteria

- [x] `atomic_save`, `AtomicOutput`, `SourceStamp`, `SourceReader`, cancellable fingerprinting, and shared SHA-256 hex digest helpers live behind the `storage` module interface.
- [x] `storage_io.rs` is folded into `storage` (no shallow two-file split).
- [x] `appearance.rs`, `sound.rs`, `waveform.rs`, `export.rs`, and `supervised_render.rs` no longer import persistence or hashing helpers from `project.rs` or `audio_io.rs`.
- [x] Existing OS working-directory paths, Windows error guidance, and non-fallback-to-source-folder invariants remain unchanged (verified by existing + moved unit tests).
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

**2026-12-12, done.** Commit `1263776`. `src/storage/` owns atomic writes, hashing, working directories and source stamps.

Merged in https://github.com/Today20092/podcast-bleed-reducer/pull/41 (merge commit `5a74e78d9b6a05da1baf87742901c261d4d6c0bf`).

Checks on the final tree, for all slices together: 401 tests passed, 20 ignored, 0 failed; Clippy clean with all features and headless; four-platform CI green. `scripts/check.ps1 -Local` passed in full on the merged tree. Built with `scripts/gui-dev.ps1` and used in the real window with synthetic speech: import, examples, Analyze, playback, Mute, export and reopening.
