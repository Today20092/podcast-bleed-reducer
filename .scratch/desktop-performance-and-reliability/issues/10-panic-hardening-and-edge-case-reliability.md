# 10: Production panic hardening, NaN guards, and domain edge-case reliability

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Production UI, CLI, VAD, import, timeline, gain-editing, preset, and render/export publish paths do not panic on malformed/empty inputs, NaN pointer/viewport values, Unicode preset renames, or poisoned publish locks, aligning error handling and concurrency contracts with Google Rust Guidelines.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

## Scope & Notes

- **Eliminate production `.unwrap()` / `.expect()` / unchecked indexing**:
  - `src/main.rs`: Replace `.expect()` on `--report` path argument and `fs::write` with stderr error reporting and non-zero exit code.
  - `src/app.rs` & `src/app/tutorial.rs` & `src/waveform.rs`: Guard `InsertGainPoint` (`edit.points.first()` / `.last()`), `workspace` reference menu (`Command::speaker(index)` for `>8` sources), `SaveTrackName` / `export_settings_view` (`self.project` checks), `tutorial::TARGETS` / `TUTORIAL_STEPS` bounds, and `WaveformCache` (`time_at_frame`, `grid`, `frame_at_time`, `level` empty/zero-rate guards).
  - `src/vad.rs`, `src/import.rs`, `src/joint_detector.rs`, `src/acoustics.rs`, `src/project.rs`: Guard empty `tracks`/`sources`/`levels`, zero `frame_count` division-by-zero (`tracks.len() * frame_count`, `sorted[sorted.len() / 5]`), empty ONNX output tensor (`probability.first()`), `acoustics.rs` frame-index bounds against track length, and `project.rs` `edit.points.last()` via slice pattern matching.
- **Numeric, viewport, editing & preset edge cases**:
  - `src/timeline.rs`: Reject non-finite inputs in `zoom_at` and `pan_by_pixels` (preventing permanent `NaN` viewport poisoning), and clamp with `maximum.max(0.0)` in `follow_playhead_at`, `show_range`, `fit_range`, and `center_playhead` to prevent `f64::clamp` `min > max` panics.
  - `src/editor_workflow.rs`: Use `saturating_add(1)` / `saturating_sub(1)` in `GainPointDrag::move_to` and return `Err` if `lower > upper`; guard `sample_rate.max(1)` in progress formatting.
  - `src/sound.rs`: Fix `Presets::rename` Unicode case-folding mismatch (`old.to_lowercase() == new.to_lowercase()`, matching `load`/`contains_name`/`store`) and remove its `.unwrap()` calls so renaming non-ASCII presets by case neither rejects falsely nor corrupts state.
  - `src/gain_editor.rs` & `src/references.rs`: Expand `hit_gain_point` time window by the 9 px hit radius at viewport edges; deduplicate `failed_labels` for multi-speaker labels; guard empty `floors` in `room_tone` check.
  - Replace unchecked `u64 as usize` narrowing casts and unclamped float-to-index casts (`joint_detector::quantile`) with checked `usize::try_from` / clamped `f64` math.
- **Lock-poisoning contracts (Google Rust Guidelines)**:
  - `src/supervised_render.rs` & `src/export.rs`: Stop using `PoisonError::into_inner()` on `RenderGeneration(Mutex<u64>)`; return a `RenderBlocker` error on poisoned lock during publish/invalidation so a panicked commit cannot publish inconsistent state.
  - `src/app.rs` & `src/editor_benchmark.rs`: Wrap any intentionally poison-tolerant single-field status strings in a small helper with an explicit documented contract, or propagate cleanly.

## Acceptance criteria

- [ ] Regression tests pass for: bad CLI `--report` usage (non-zero exit, no panic), empty-track/0-frame VAD & joint-detector inputs, `TimelineViewport` NaN inputs and `visible > total_samples`, `GainPointDrag::move_to` boundary collisions, Unicode case-only `Presets::rename` (e.g. `"Übung"` -> `"übung"`), multi-speaker `failed_labels` deduplication, and poisoned `RenderGeneration` refusing publish.
- [ ] No unchecked `.unwrap()` / slice indexing remains in the listed production UI/CLI/analysis/project paths.
- [ ] `scripts/check.ps1 -Local` passes cleanly.

## Comments
