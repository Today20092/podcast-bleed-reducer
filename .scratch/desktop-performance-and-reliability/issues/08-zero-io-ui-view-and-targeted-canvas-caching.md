# 08: Zero-I/O UI view(), targeted canvas caching, and idle-aware subscriptions

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** The editor UI renders at smooth, consistent frame rates with low idle CPU usage: `view()` never touches the filesystem or computes SHA-256 digests, waveform and gain `canvas::Cache` layers are invalidated only when their own inputs change, playhead redraws do not allocate label strings or rebuild unused waveform paths, and paused/idle states do not spin VSync or 100 Hz timers.

**Blocked by:** 07: Responsive project transactions, coalesced drags, and bounded undo history

**Status:** ready-for-agent

## Scope & Notes

- **Zero disk I/O and zero hashing in `CleanSlateApp::view()` (`app.rs`)**:
  - Cache derived readiness state (`analysis_matches`, `can_prepare_export`, `can_audition_original`) on `CleanSlateApp` whenever `project`, `supervised_result`, `effective_result`, or source validation changes, eliminating the 4–5× `validate_interactive_sources()` (`fs::metadata` + JSON + SHA-256) and `original_envelopes()` calls per frame across `workspace_status`, `calibration_controls`, `export_controls`, and `workspace`.
  - Eliminate the duplicate `self.can_prepare_export()` call in `export_controls`.
- **Targeted `canvas::Cache` invalidation (`app.rs`, `waveform.rs`, `gain_editor.rs`)**:
  - Replace the blanket `!matches!(message, Message::Tick)` bump of `drawing_revision` with targeted revisions (e.g., viewport revision, per-track waveform revision, per-track automatic-envelope revision, per-track effective-envelope revision, selection/example revision).
  - Unrelated messages (`ShortcutHintInput`, `MonitorGain`, `SoloTrack`, `Original`/`Processed`/`Removed` when not affecting static geometry, `TrackName`/`SoundText` typing, panel/menu toggles, playhead seeks) must not clear static waveform or automatic-envelope caches.
  - In `GainCanvas`, cache the automatic envelope curve/buckets independently from the editable effective envelope so dragging a manual gain point only redraws the edited track's effective curve.
- **Trim wasted canvas & layout work (`waveform.rs`, `gain_editor.rs`, `app.rs`, `app/tutorial.rs`)**:
  - In `TimelineCanvas::draw`, skip building `original` `canvas::Path` when not displayed and skip building `processed` `canvas::Path` (and its per-bucket `gain_bounds_time` queries) when `display == WaveformDisplay::Original`.
  - Move static reference-label bars and formatted label strings out of the uncached playhead overlay into a cached layer so 60–240 Hz playhead redraws only paint the playhead and active drag handles (zero per-frame label `String`/`Vec` allocations).
  - Share `Arc<[GainEnvelope]>` across `EffectiveEnvelopes`, `AnalysisPreview`, and `LiveAudition` instead of cloning `Vec<GainEnvelope>` twice on every preview/drag update.
  - In `GainCanvas`, reuse `state.hovered_point` in `mouse_interaction()` instead of running `hit_gain_point()` twice per mouse move, and hoist `speaker_id` lookup out of the `reference_labels` draw loop.
  - In `tutorial::Spotlight::update`, stop calling `shell.invalidate_layout()` on passive `CursorMoved` events.
- **Idle-aware subscriptions (`app.rs`)**:
  - Gate `window::frames()` on `!self.reference_audition.as_ref().is_some_and(|s| s.paused)` so paused reference audition does not spin at 60–240 Hz.
  - Replace 10 ms `Message::Tick` polling during long background operations with event-driven subscriptions (or throttle progress polling to 50–100 ms with a one-shot timer for debounced `preview_pending`).

## Acceptance criteria

- [ ] `CleanSlateApp::view()` performs zero filesystem syscalls (`fs::metadata`) and zero SHA-256 hashes (verified by code audit and unit/state tests for cached readiness flags).
- [ ] Unit tests verify unrelated UI messages (e.g., `ShortcutHintInput`, `MonitorGain`, `SoloTrack`, `TrackName`, playhead seek) do not invalidate static waveform or automatic-envelope cache revisions.
- [ ] Dragging a manual gain point invalidates only the edited track's effective curve, not other tracks' waveforms or automatic envelopes.
- [ ] `TimelineCanvas::draw` does not evaluate `gain_bounds_time` when displaying `Original` only, and playhead overlay redraws perform zero label string allocations.
- [ ] Paused reference audition does not subscribe to `window::frames()`.
- [ ] Before/after `editor_benchmark` / `preview_benchmark` measurements are recorded in Comments.
- [ ] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` build pass cleanly.

## Comments
