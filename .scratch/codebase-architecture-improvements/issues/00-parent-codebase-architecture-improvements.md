# 00: Parent — CleanSlate Desktop Architecture Deepening & Seam Cleanup

**Type:** parent
**Status:** done
**Scope:** CleanSlate Desktop (`rust-app`) — deepening shallow/fragmented modules, separating headless workflow state machines from the `src/app.rs` Iced adapter, quarantining superseded legacy detector/review seams, consolidating storage/delivery seams, and curating the crate root interface.
**Out of scope:** Behavioral/algorithmic changes, changing `PROJECT_SCHEMA_VERSION = 1` serialization layout, altering ADR-0006 guarantees, or modifying separate plugin workspaces.

## Architectural Objective & Vocabulary

This effort applies the `codebase-design` principles (**module**, **interface**, **depth**, **seam**, **adapter**, **leverage**, **locality**, the deletion test, and "the interface is the test surface") using CleanSlate's domain glossary (`CONTEXT.md`) while respecting `docs/adr/0006-offline-supervised-editable-envelopes.md`.

### Core Friction Being Resolved

1. **God-module orchestration (`src/app.rs`, 77 recent commits, ~13k lines)** — `CleanSlateApp` mixes 7+ unrelated responsibilities (source import, supervised analysis, reference labeling, gain editing, live audition, final render/export, and Iced chrome) in one 105-field struct and 135-variant `Message` enum, forcing tests to construct the full Iced app and carry `#[cfg(test)]`-only `Message` variants.
2. **Legacy-to-live seam leakage** — `src/engine.rs`, `src/prepared_analysis.rs`, `src/joint_detector.rs`, `src/calibration.rs`, and `src/review.rs` leak superseded detector/review code into the active ADR-0006 pipeline (60+ active call sites import `prepared_analysis::check_cancelled`; `supervised_render.rs` builds a throwaway `ReviewWorkspace` just to group warnings).
3. **Inverted & fragmented infrastructure seams** — `atomic_save` and `fingerprint_*` live in `project.rs`, `AtomicOutput` lives in `audio_io.rs`, `SourceStamp` lives in the 2,173-line Iced `waveform.rs` canvas file, and Final render/WAV delivery is split across four tightly coupled files.
4. **Flat crate-root interface** — `src/lib.rs` glob-exports 18 internal modules (`pub use ...::*;`), hiding true seams alongside trivial pass-through files (`ownership_model.rs`, `button_action.rs`) that fail the deletion test.

## Constraints for Implementing Agents

1. **Behavior-preserving refactors**: Unless a ticket explicitly notes deleting dead `#[cfg(test)]`-only glue, preserve all runtime behavior, ADR-0006 invariants (source validation, cancellation, safe publication, effective-envelope parity), `PROJECT_SCHEMA_VERSION = 1` JSON compatibility, and commit `6a60cc2` baseline comparison binaries (`detector_quality`, `ownership_diagnose`, `ownership_evaluate`, `preview_benchmark`).
2. **Test through the deepened interface**: Migrate/add headless tests directly against each new deep module's interface rather than adding shallow pass-through wrappers.
3. **Verify every slice green**: Run `scripts/check.ps1 -Local` (and `scripts/gui-dev.ps1` where GUI adapters are touched) before marking any ticket `Status: done`, and record results under `## Comments`.

## Child Ticket Graph

| # | Ticket | Area | Blocked by | Status |
| --- | --- | --- | --- | --- |
| 01 | [Consolidate storage, atomic writes, hashing, and source stamps into one deep `storage` module](01-consolidate-storage-and-integrity-seam.md) | Storage & Integrity Seam | None | `done` |
| 02 | [Separate headless Waveform cache from Iced `TimelineCanvas` adapter](02-split-waveform-cache-from-timeline-canvas.md) | Waveform & GUI Seam | 01 | `done` |
| 03 | [Quarantine legacy detector/review pipeline and decouple active ADR-0006 modules](03-quarantine-legacy-detector-and-review-seams.md) | Legacy Quarantine | 01 | `done` |
| 04 | [Deepen Final render, export settings, and WAV delivery into one cohesive module](04-deepen-final-render-and-export-delivery-module.md) | Final Render & Delivery | 01, 03 | `done` |
| 05 | [Organize `Project` into cohesive submodules and generic `UndoStack<T>`](05-organize-project-submodules-and-generic-undo.md) | Project Aggregate | 01 | `done` |
| 06 | [Extract headless `import_session` and `analysis_session` modules from `src/app.rs`](06-extract-headless-import-and-analysis-sessions.md) | Headless App Seams (Part 1) | 02, 03, 05 | `done` |
| 07 | [Extract headless `audition_session` and `export_session` modules from `src/app.rs`](07-extract-headless-audition-and-export-sessions.md) | Headless App Seams (Part 2) | 04, 06 | `done` |
| 08 | [Curate `src/lib.rs` interface and inline trivial pass-through modules](08-curate-crate-root-interface-and-inline-pass-throughs.md) | Crate Interface Contract | 02, 03, 04, 05, 06, 07 | `done` |

## Execution Frontier

- **Wave 1 (unblocked immediately):** `01`
- **Wave 2:** `02`, `03`, `05` (all parallel after `01`)
- **Wave 3:** `04` (after `01`, `03`)
- **Wave 4:** `06` (after `02`, `03`, `05`)
- **Wave 5:** `07` (after `04`, `06`)
- **Wave 6:** `08` (final contract cleanup after `02`–`07`)

## Parent Acceptance Criteria

- [x] All child tickets `01`–`08` are `Status: done` with recorded verification evidence.
- [x] `src/app.rs` acts as a thin Iced adapter delegating Session import, Analysis preview, Live audition, and Final render/export orchestration to headless modules tested directly through their interfaces.
- [x] Zero active ADR-0006 modules import `prepared_analysis`, legacy `engine::run*`, or `ReviewWorkspace`.
- [x] `src/lib.rs` exposes an explicit, curated domain interface with zero wildcard (`pub use ...::*;`) re-exports of internal modules.
- [ ] `scripts/check.ps1 -Local`, all binaries (`src/bin/*`), and `scripts/gui-dev.ps1` pass cleanly on `development`.

## Comments

- 2026-12-11: Created from codebase-architecture deepening audit using `improve-codebase-architecture` and `codebase-design`.

**2026-12-12, done.** All eight slices are merged. Decision: the work was based on `main`, not `development`. Not changed: choosing Save or Discard in the close prompt leaves the app open; ticket 119 owns that bug. The last acceptance box stays open: the checks ran on the `main` tree, and `development` does not contain this merge yet.

Merged in https://github.com/Today20092/podcast-bleed-reducer/pull/41 (merge commit `5a74e78d9b6a05da1baf87742901c261d4d6c0bf`).

Checks on the final tree, for all slices together: 401 tests passed, 20 ignored, 0 failed; Clippy clean with all features and headless; four-platform CI green. `scripts/check.ps1 -Local` passed in full on the merged tree. Built with `scripts/gui-dev.ps1` and used in the real window with synthetic speech: import, examples, Analyze, playback, Mute, export and reopening.
