# 05: Organize `Project` into cohesive submodules and generic `UndoStack<T>`

**Parent:** [00: CleanSlate Desktop Architecture Deepening & Seam Cleanup](00-parent-codebase-architecture-improvements.md)

**What to build:** `Project` remains CleanSlate's single durable aggregate with unchanged `PROJECT_SCHEMA_VERSION = 1` JSON compatibility, while its 1,857-line implementation is organized into cohesive internal submodules (`persistence`, `constraints` absorbing `GainPointDrag`, and `references` absorbing `reference_readiness`) and its six parallel undo/redo `Vec` fields are unified behind a small generic `UndoStack<T>`.

**Blocked by:** 01: Consolidate storage, atomic writes, hashing, and source stamps into one deep `storage` module

**Status:** done

## Architectural Rationale (`codebase-design`)

- **Problem**: `src/project.rs` mixes durable file/recovery persistence, six copy-pasted undo/redo `Vec` fields (`reference_undo`/`redo`, `gain_undo`/`redo`, `sound_undo`/`redo`), Reference label validation, Manual gain edit & Protection constraints, and source relinking in one file. Meanwhile, `GainPointDrag` lives in `editor_workflow.rs` despite directly mutating `GainEditDraft.constraints.manual_edits`, and `reference_readiness` lives separately in `references.rs` despite operating strictly on `Project`'s `sources` and `reference_labels()`.
- **Deepening**:
  - Split `project` internally into `project/mod.rs` (aggregate state + `UndoStack<T>`), `project/persistence.rs` (open/save/save_as/localize/recovery via `storage`), `project/constraints.rs` (`GainConstraints`, `ManualGainEdit`, `BoundProtection`, `GainEditDraft`, and `GainPointDrag`), and `project/references.rs` (`ReferenceLabel`, overlap/conflict validation, and `reference_readiness`).
  - Replace the six duplicated undo/redo `Vec` fields with `UndoStack<T>` while preserving exact serialized schema compatibility (custom/transparent serde or transient runtime fields matching current behavior).
- **Locality & Leverage**: Gain-edit drafting and Reference label readiness sit right beside the domain data they validate; undo/redo logic is implemented and tested once instead of three times.

## Acceptance criteria

- [x] `src/project/` is organized into `mod.rs`, `persistence.rs`, `constraints.rs` (including `GainPointDrag`), and `references.rs` (including `reference_readiness`).
- [x] All three undo/redo histories share one `UndoStack<T>` implementation with identical undo/redo behavior.
- [x] Existing saved `.cleanslate` project fixtures (`PROJECT_SCHEMA_VERSION = 1`) deserialize and round-trip identically, preserving forged-destination recovery protection and source-bound identity checks.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

**2026-12-12, done.** Commit `f791cc0`. `src/project/` is split into persistence, constraints and references, with one `UndoStack<T>`. Project schema stays at version 1.

Merged in https://github.com/Today20092/podcast-bleed-reducer/pull/41 (merge commit `5a74e78d9b6a05da1baf87742901c261d4d6c0bf`).

Checks on the final tree, for all slices together: 401 tests passed, 20 ignored, 0 failed; Clippy clean with all features and headless; four-platform CI green. `scripts/check.ps1 -Local` passed in full on the merged tree. Built with `scripts/gui-dev.ps1` and used in the real window with synthetic speech: import, examples, Analyze, playback, Mute, export and reopening.
