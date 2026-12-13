# 08: Zero-I/O UI view(), targeted canvas caching, and idle-aware subscriptions

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** The editor UI renders at smooth, consistent frame rates with low idle CPU usage: `view()` never touches the filesystem or computes SHA-256 digests, waveform and gain `canvas::Cache` layers are invalidated only when their own inputs change, playhead redraws do not allocate label strings or rebuild unused waveform paths, and paused/idle states do not spin VSync or 100 Hz timers.

**Blocked by:** 07: Responsive project transactions, coalesced drags, and bounded undo history

**Status:** done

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

- [x] `CleanSlateApp::view()` performs zero filesystem syscalls (`fs::metadata`) and zero SHA-256 hashes (verified by code audit and unit/state tests for cached readiness flags).
- [x] Unit tests verify unrelated UI messages (e.g., `ShortcutHintInput`, `MonitorGain`, `SoloTrack`, `TrackName`, playhead seek) do not invalidate static waveform or automatic-envelope cache revisions.
- [x] Dragging a manual gain point invalidates only the edited track's effective curve, not other tracks' waveforms or automatic envelopes.
- [x] `TimelineCanvas::draw` does not evaluate `gain_bounds_time` when displaying `Original` only, and playhead overlay redraws perform zero label string allocations.
- [x] Paused reference audition does not subscribe to `window::frames()`.
- [x] Before/after `editor_benchmark` / `preview_benchmark` measurements are recorded in Comments.
- [x] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` build pass cleanly.

## Comments

Done on `perf/desktop-performance-reliability-1`.

- `view()` reads a `Readiness` value stored on the app. It is recomputed after a message that can change it, after project or result changes, and by the periodic source check. `view()` no longer calls `validate_interactive_sources()`, `original_envelopes()` or `analysis_matches`. A click on Export still runs the live check.
- The blanket `drawing_revision` is gone. Each canvas compares its own inputs (viewport, theme, envelope, protections, labels), so there is no list of messages to keep in step. Only new waveform data bumps `waveform_revision`.
- The gain canvas caches the automatic and effective curves separately. The waveform canvas caches shading, waveform and labels separately; the playhead, drag handles, zoom region and selection frame stay uncached.
- Original and processed paths are built only when shown.
- `Arc<[GainEnvelope]>` is shared by `EffectiveEnvelopes`, `AnalysisPreview` and `LiveAudition`.
- A paused reference example and a minimized window do not subscribe to frames. Background polling is 50 to 100 ms, with a 40 ms one-shot for a pending edit.

Skipped: the `tutorial::Spotlight` item. The tutorial no longer exists in the source, and the one remaining `invalidate_layout()` (`gui_disclosure.rs`) runs only while a disclosure animates.

Tests: `unrelated_messages_keep_every_cached_canvas_layer`, `dragging_a_gain_point_redraws_only_the_edited_tracks_effective_curve`, `view_readiness_is_cached_until_the_sources_are_checked_again`, `idle_work_and_paused_examples_do_not_spin_the_window`. Whole root suite green, `cargo clippy --locked --all-targets -- -D warnings` and `cargo fmt --check` clean. `check.ps1` itself and the GUI build were not run for this ticket alone.

Measurements: unoptimized dev build, synthetic session of 3 tracks, 10 minutes, 48 kHz, 40 reference labels, 1900 px wide. Other builds were running on the machine. Baseline is `7e32162`, so "after" includes ticket 07.

| Waveform and gain canvases, all tracks (`pan-drawing-probe`, median / p95) | Before | After |
| --- | --- | --- |
| Frame after an unrelated message | about 31 / 33 ms (every message forced a full rebuild) | 0.071 / 0.112 ms |
| Panning (2 runs) | 28.6 / 31.0 and 28.8 / 31.7 ms | 28.5 / 30.2 and 28.9 / 31.2 ms |
| Locked follow (2 runs) | 31.2 / 32.9 and 30.7 / 32.8 ms | 32.3 / 34.6 and 31.8 / 33.9 ms |

The probe has no direct "unrelated message" mode for the old code; the before value is its full-rebuild time, which is what the old revision bump caused. Moving the viewport still rebuilds everything, so panning does not improve and locked follow is 3 to 4 % slower. Both exceed the 16.7 ms budget in this unoptimized build, before and after.

`preview_benchmark --project 10`: gain edit median 3.88 to 3.30 ms (p95 5.00 to 3.60), warm analysis 27.4 to 27.8 s, project load 5.47 to 5.18 s. One run each, so treat the small differences as noise. This ticket does not change analysis. Cold analysis was not compared, because the second run reused the first run's cache.

`scripts/check.ps1 -Local` and `scripts/gui-dev.ps1 -BuildOnly` passed on the merged branch. In the real app, a 10-minute 4-track project opened, analyzed and redrew correctly, and an idle window used no measurable processor time over 5 seconds.
