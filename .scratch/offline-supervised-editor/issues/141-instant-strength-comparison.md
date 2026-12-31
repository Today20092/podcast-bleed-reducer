# Compare two strengths on the same passage as it plays

Status: open
Implementation readiness: ready-for-agent
Type: feature
Blocked by: none

Owner request, 2026-12-30 (post-2.0 item 5 of 6): compare two attenuation strengths
back-to-back on the same passage while it plays, without stopping, seeking or exporting.
The comparison is a temporary listening aid; it never changes the project's sound or
output.

## Goal

Let the owner hear strength A (the project's current sound settings and effective
envelope) and strength B (a temporary alternative attenuation on the same project,
tracks, examples and source audio) at the same playhead while playback continues.
Toggling A/B applies the chosen live envelope immediately and returns to A exactly.
Leaving the comparison discards B; no state from B is written to the project, undo,
recovery or export.

## Required behavior

- Provide one clear compare control on the Blood listening screen when a current
  processed result exists. A is always the current project's effective envelope. B is a
  temporary copy of the project's sound settings with a different attenuation strength
  (finite dB or the existing Mute choice); fades, lead, ignored gap and level matching
  stay as A unless the owner changes the project's own settings. The owner can choose
  B's strength before or during comparison.
- While playing, switching A/B replaces the live envelope set in place: the playhead,
  transport state, selection/loop context, track Solo mask, monitoring gain and
  Processed mode do not restart or seek. Switching while paused only changes which
  envelope is shown/heard on the next play. Use the existing shared `GainEnvelope`
  evaluation and live playback envelope replacement, not a rendered file or a second
  audio engine. No DSP, envelope math, recipe, cache key or export format changes.
- The compare control shows which strength is active (A or B and its value). While B is
  active, leaving the listening screen, choosing Original/Removed, changing the
  project's sound settings/undo, changing examples or sources, starting export,
  starting another recording or closing either restores A or discards B without saving
  it. B is never the project's parameters, never an undo step, never written to
  recovery or a named project, and never used by export or `RenderSnapshot`.
- Comparison requires a current preview; with no result, stale result, active rebuild or
  Original audio only, disable the control and explain why. `settle_sound` and the
  existing sound-dial undo path continue to apply only to A's project settings.

## Failure cases to cover

- No result, stale result, running analysis/rebuild, draft result (B still never
  persists), export in progress, source/examples changed, undo/redo while B is active.
- Choosing Original or Removed while B is active; toggling A/B rapidly while playing or
  paused; seeking or looping during comparison; reaching the end of the recording;
  stopping playback while B is active; closing or opening another recording while B is
  active.
- Attenuation/Mute boundaries (finite limits and exact silence), level matching on/off,
  one track, eight tracks, mixed native rates and two-hour sessions with bounded memory.
  No full-session rendered or duplicated audio copy; both envelope sets reuse retained
  analysis and existing envelope structures.

## Acceptance criteria

- [ ] Rust tests show A produces the same processed samples/effective envelopes and
  export snapshot as before this feature, and B differs only by the selected attenuation
  strength on the same source/timeline. Switching to B and back restores A exactly.
- [ ] Playback-state tests prove A/B switching while playing does not stop, seek,
  re-prepare the session or change mode/solo/monitor, and that Original/Removed exits
  comparison safely. Rapid toggles leave no stale B active.
- [ ] Tests prove project parameters, undo stack, recovery/project JSON, analysis
  recipes/cache keys and exported WAV bytes are identical before, during and after using
  B; closing or reopening with B active restores A. Export always uses the project's
  current A settings, never B.
- [ ] Sound-setting, example and source changes while comparing invalidate B cleanly;
  the existing sound dial/undo behavior remains unchanged. Stale/no-result cases are
  explicit and unavailable.
- [ ] Engine, C FFI and Blood interface tests cover compare state/values, keyboard and
  button behavior, and sample screens; `blood-ui/check.ps1` and
  `scripts/check.ps1 -Local` pass.
- [ ] Measure switch latency/preparation cost and memory on the representative eight-track
  two-hour case (or closest fixture/profile) and record the numbers. No unmeasured
  click-free or audible-quality promise.
- [ ] The owner toggles A/B several times while playing on a real recording and records
  whether it is useful for judging strength; no listening result is claimed here.
- [ ] Update the editor workflow/CONTEXT docs where comparison is described.

## Source notes (2026-12-30)

- Current preview and live updates: `Message::DragSound` updates
  `preview_parameters` and queues a preview rebuild after the 40 ms edit debounce
  (`src/app.rs:3903-3909`, `src/analysis_session.rs:21-22, 494-497`);
  `AnalysisSession::rebuild` re-evaluates envelopes from retained analysis
  (`src/analysis_session.rs:745-763`) and `envelopes_changed` sends them to audition
  (`src/app.rs:1781-1803`).
- Playback can already replace an envelope set without seeking:
  `AuditionSession::replace_envelopes` (`src/audition_session.rs:254-258`) pushes an
  `Arc<[GainEnvelope]>` through the audio controls (`src/audition.rs:598-604`). The
  Blood screen exposes Original/Cleaned/Removed only (`blood-ui/main.blood:538-546,
  1467-1470`) and the engine service has no comparison state
  (`blood-ui/engine.blood:4-17`; `crates/engine-ffi/src/lib.rs:66-203`). A/B should
  precompute or retain the two envelope sets and swap them through that same path,
  never seek or restart playback.
- `GainEnvelope.level` is the constant track-level-matching gain separate from the
  automatic curve (`src/effective_envelope.rs:111-115, 1256-1260`); B must keep A's
  level unless the owner changes project settings, and export must continue to use A.
- `Engine::hear`, `play`, `seek`, `turn_sound` and `settle_sound`
  (`src/app/engine.rs:383-434`) are the Blood entry points; `settle_sound` commits an
  undo step today, so B needs a separate temporary state rather than reusing that
  commit path.

## Comments

2026-12-30: Filed as planned post-2.0 work by the owner's six-item decision. No source
or UI change is included in this planning task.
