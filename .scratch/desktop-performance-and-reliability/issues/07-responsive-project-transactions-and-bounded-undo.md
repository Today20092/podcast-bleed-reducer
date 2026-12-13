# 07: Responsive project transactions, coalesced drags, and bounded undo history

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Dragging sound parameter dials or manual gain points feels instant and creates one clean undo step per drag instead of freezing the UI thread with synchronous `fsync` writes on every mouse pixel, project transactions stop performing redundant disk `stat()` calls and 3× JSON serializations, and undo/redo history stays bounded in memory.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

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

- [ ] Dragging a sound dial through many intermediate values produces zero `atomic_save`/`sync_all` calls during the drag and commits exactly one undo entry on release.
- [ ] Dragging a manual gain point updates preview smoothly without per-pixel JSON+SHA-256 constraint hashing and commits one undo entry on release.
- [ ] `Project::content_identity()` produces the exact same SHA-256 digest as before via streaming serialization without constructing `serde_json::Value` or calling `.unwrap()`.
- [ ] `rebuild_runtime()` queries each source's filesystem metadata at most once per pass regardless of reference/protection count.
- [ ] Undo stacks enforce their cap (evicting oldest entries) and are not duplicated into background worker snapshots.
- [ ] Explicit `Save`, `Save As`, and safe-close flush pending recovery writes synchronously before completing.
- [ ] `scripts/check.ps1 -Local` passes cleanly.

## Comments
