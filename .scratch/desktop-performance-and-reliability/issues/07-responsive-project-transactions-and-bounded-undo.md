# 07: Responsive project transactions, coalesced drags, and bounded undo history

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Dragging sound parameter dials or manual gain points feels instant and creates one clean undo step per drag instead of freezing the UI thread with synchronous `fsync` writes on every mouse pixel, project transactions stop performing redundant disk `stat()` calls and 3× JSON serializations, and undo/redo history stays bounded in memory.

**Blocked by:** None (can start immediately)

**Status:** done

## Scope & Notes

- **Coalesced dial & gain-point drags (`app.rs`, `parameter_dial.rs`, `effective_envelope.rs`)**:
  - During continuous `ParameterDial` drag (`on_change`), update `preview_parameters` and schedule debounced live envelope preview without calling `project.set_parameters()` on every intermediate tick; commit a single coalesced `project.set_parameters()` transaction (and undo entry) on `on_release` (`Message::RefreshPreview`) or discrete wheel/keyboard/reset edits.
  - During `GainPointDrag` move events, update the dragged track's `EffectiveTrackEnvelope` preview incrementally without JSON-serializing/SHA-256-hashing all `GainConstraints` or re-cloning full `manual_edits`/`protections` on every cursor pixel; commit once on drag end.
  - Avoid calling `project.source_stamps()` (synchronous `fs::metadata` on all audio files) on every drag tick inside `queue_preview`.
- **Fast `Project::transaction()` & zero-DOM `content_identity()` (`project.rs`)**:
  - Cache each source's `stamp_is_current()` once per `rebuild_runtime()` pass instead of calling `fs::metadata()` once per binding per protection and reference label.
  - Avoid running `validate_contract()` twice in `transaction() -> save() -> saved_bytes()`.
  - Replace `content_identity()`'s `serde_json::to_value` DOM + key removal + `serde_json::to_vec` + `.as_object_mut().unwrap()` with a borrowed `Serialize` wrapper struct writing directly into a streaming `Sha256` `io::Write` adapter (zero DOM allocation, zero intermediate `Vec<u8>`, no `unwrap()`).
  - Offload routine recovery autosaves (`atomic_save` + `sync_all()`) to a serialized background persistence worker (coalescing rapid saves and draining/flushing synchronously on explicit `Save`, `Save As`, and safe close) while preserving rollback-on-validation-error semantics.
- **Bounded undo/redo stacks (`project.rs`)**:
  - Cap `reference_undo`/`redo`, `gain_undo`/`redo`, and `sound_undo`/`redo` to a sensible maximum depth (e.g., 100 entries) using `VecDeque`.
  - Avoid cloning undo/redo history inside `Project::transaction()` rollback snapshots and when cloning project state for background workers.

## Acceptance criteria

- [x] Dragging a sound dial through many intermediate values produces zero `atomic_save`/`sync_all` calls during the drag and commits exactly one undo entry on release.
- [x] Dragging a manual gain point updates preview smoothly without per-pixel JSON+SHA-256 constraint hashing and commits one undo entry on release.
- [ ] `Project::content_identity()` produces the exact same SHA-256 digest as before via streaming serialization without constructing `serde_json::Value` or calling `.unwrap()`.
- [x] `rebuild_runtime()` queries each source's filesystem metadata at most once per pass regardless of reference/protection count.
- [x] Undo stacks enforce their cap (evicting oldest entries) and are not duplicated into background worker snapshots.
- [x] Explicit `Save`, `Save As`, and safe-close flush pending recovery writes synchronously before completing.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

Done on `perf/desktop-performance-reliability-1`.

- Dials send `DragSound` while moving: only the preview changes. The release sends one `set_parameters`, so one undo entry and one save. Save, Open and close settle a drag that never got its release.
- A gain-point drag rebuilds the edited track only (`EffectiveEnvelopes::with_track_draft`) and checks the draft without cloning the project. A draft result is never export-current; the commit rebuilds with full validation.
- Source stamps are read once per burst of edits, and once per source in `rebuild_runtime`.
- `transaction` runs `validate_contract` once. `save()` still validates for other callers.
- Recovery saves run on one background writer per project that keeps only the newest pending snapshot. Save, Save As, Open, safe close and both export workers flush it first. A failed save is shown in the messages, and a flush returns it.
- Undo is capped at 100 entries in a `VecDeque`. Entries are shared by project clones, so rollback and worker snapshots copy pointers, not edits.

Not done as written: `content_identity` streams into SHA-256 without the intermediate `Vec<u8>` and without `unwrap()`, but still builds a `serde_json::Value`. Saved projects store a digest of the `Value` form, which sorts keys at every nested level and widens `f32` to `f64`. Writing the project directly changes that digest and would mark every saved project as modified. Removing the `Value` needs a custom sorting serializer; a drag now computes the digest once, not per tick, so the gain did not justify it. A test compares the digest with the old computation.

Tests: `content_identity_keeps_the_digest_saved_by_earlier_versions`, stamp-count, undo-cap, background save/flush/Save As and rollback tests in `src/project`; `dragging_a_dial_previews_and_saves_one_undoable_edit_on_release`; `dragging_gain_rebuilds_only_its_track_until_the_commit`; `queued_snapshots_coalesce_and_flush_publishes_the_newest`. The full root suite and clippy passed (library: 246 passed, 11 ignored; 239 passed before).

The `content_identity` box stays open on purpose: it still builds a `serde_json::Value`, because the saved digest depends on that key order. It no longer calls `unwrap()`, and a test pins the digest to the old one.

Checked in the real app: dragging the attenuation dial from -18 to -9 dB moved the curves and left one undo step, which restored -18 dB in the recovery file.

`scripts/check.ps1 -Local` and `scripts/gui-dev.ps1 -BuildOnly` passed on the merged branch.
