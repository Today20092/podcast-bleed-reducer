# 10: Production panic hardening, NaN guards, and domain edge-case reliability

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Production UI, CLI, VAD, import, timeline, gain-editing, preset, and render/export publish paths do not panic on malformed/empty inputs, NaN pointer/viewport values, Unicode preset renames, or poisoned publish locks, aligning error handling and concurrency contracts with Google Rust Guidelines.

**Blocked by:** None (can start immediately)

**Status:** done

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

- [x] Regression tests pass for: bad CLI `--report` usage (non-zero exit, no panic), empty-track/0-frame VAD & joint-detector inputs, `TimelineViewport` NaN inputs and `visible > total_samples`, `GainPointDrag::move_to` boundary collisions, Unicode case-only `Presets::rename` (e.g. `"Übung"` -> `"übung"`), multi-speaker `failed_labels` deduplication, and poisoned `RenderGeneration` refusing publish.
- [x] No unchecked `.unwrap()` / slice indexing remains in the listed production UI/CLI/analysis/project paths.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

### GUI, timeline, presets, import and project part

Done on `perf/desktop-performance-reliability-1`. The vad, acoustics, legacy, delivery, `main.rs`, updater and `WaveformCache` items are separate work, so the status stays open.

- `app.rs` and `app/presets.rs`: the listed `unwrap()`, `expect()` and index uses are guarded (`InsertGainPoint`, reference menu, `SaveTrackName`, export settings, speaker shortcuts, preset apply and view). A ninth speaker appears in the reference menu without a shortcut instead of causing a panic.
- `timeline.rs`: `zoom_at` and `pan_by_pixels` ignore non-finite input. Every scroll limit goes through `last_start()`, which never drops below zero.
- `sound.rs`: renaming a preset by case alone works for non-ASCII names, and its `unwrap()` calls are gone.
- `gain_editor.rs`: `hit_gain_point` also searches points up to 9 px outside the view.
- `import.rs`: an empty source list is an error. `editor_workflow.rs`: a zero sample rate no longer divides by zero.
- `status_line` (`app.rs`) and `ignore_poison` (`editor_benchmark.rs`) document why those locks tolerate poisoning.

Done earlier in ticket 07: `GainPointDrag::move_to` and the `project/constraints.rs` guards.

Not changed: there is no `failed_labels` list any more; `reference_readiness` decides once per label, so a multi-speaker label cannot appear twice. The tutorial no longer exists. `u64 as usize` casts stay in my files, because every supported target is 64-bit and the cast loses nothing there.

Tests: `non_finite_input_and_an_oversized_view_leave_a_usable_viewport`, the `Übung` to `übung` case in the preset test, `an_empty_selection_is_an_error_instead_of_a_panic`, `a_gain_point_just_outside_the_view_can_still_be_grabbed`.

### Analysis, delivery and command line part

- Speech detection, both detectors, acoustics, temporal evidence and the waveform cache accept empty or shorter input without indexing past the end.
- `quantile` computes its index in `f64` and clamps it.
- A publication that panicked leaves its lock poisoned, and every later render or export in that session is refused with a message to restart. Counting edits still works.
- `u64 as usize` casts stay. `timebase.rs` stops the build on any target that is not 64-bit, so they cannot lose anything.
- `--report` without a path, or with one that cannot be written, prints an error and exits with code 2.

Tests: `missing_or_shorter_evidence_is_never_indexed`, `no_tracks_or_no_audio_yield_empty_facts`, `empty_and_zero_rate_recordings_have_no_peaks_to_draw`, `a_panicked_publication_refuses_every_later_one`, and the `--report` tests in `tests/package.rs`.

`scripts/check.ps1 -Local` and `scripts/gui-dev.ps1 -BuildOnly` passed on the merged branch.
