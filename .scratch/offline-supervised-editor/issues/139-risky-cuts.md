# Find risky cuts and jump to them

Status: open
Implementation readiness: ready-for-agent
Type: feature
Blocked by: none

Owner request, 2026-12-30 (post-2.0 item 2 of 6): help the owner find places where
CleanSlate turned sound down or removed a moment that could still contain wanted speech,
such as a quiet interruption, laughter, a short reply or overlap, and jump straight to
them. This is a listening and navigation aid only. Detector fixes belong to the existing
automatic-ownership work in [08](../../automatic-ownership/issues/08-room-echo-model.md),
[09](../../automatic-ownership/issues/09-quiet-talker-check.md) and
[10](../../automatic-ownership/issues/10-choose-voiceprint-model.md) to
[12](../../automatic-ownership/issues/12-voiceprint-unclear-moments.md); this ticket
does not change gain decisions or promise better detection.

## Goal

After a current analysis, let the owner step through moments where the effective
envelope attenuates a track while the analysis still holds speech-like evidence that
could be wanted speech. One action (for example **Next risky cut**, with a previous
action) selects and reveals that moment and lets the owner hear it, so the owner can
judge it and correct an example. It is not a persistent review queue: no saved list,
dismissal, reviewed state or gate to export.

## Required behavior

- Derive candidates only from the installed current analysis: `TemporalOwnership`
  regions/evidence and the automatic/effective envelope, not from a new detector or a
  saved project field. Human-labelled ranges are already decided and are excluded.
- A candidate must be attenuated (automatic absence, not the constant level-matching
  gain and not Original audio) while existing evidence on that track/span still suggests
  possible speech: raw speech detection, global activity, assigned activity or an
  ownership estimate near the decision boundary, including short isolated events.
  Thresholds and ranking must be fixed before measuring and recorded; do not call the
  score a confident probability.
- Merge adjacent frames into one spot. Rank deterministically and let Next/Previous
  move forward/back from the current position, wrapping at the ends. With no result,
  stale result, active rebuild or no candidates, the action does nothing and says why.
- Changing sound dials rebuilds the effective envelopes from the retained analysis;
  candidates update from that rebuild without re-analysis or inference. Changing
  examples or sources marks the analysis stale and removes old candidates until a new
  result is installed.
- Jumping selects and zooms the spot, seeks to its start and plays it as Original (the
  current listening mode is restored on leaving, as opening an example already does).
  Returning is one action; no silence is edited and no label is created automatically.
- No new DSP, envelope math, recipe string, cache key, project schema or export snapshot.
  Effective gains, undo, dirty state and exported WAV bytes must be identical before and
  after using the navigator. No source audio is loaded into a new full-session copy.

## Failure cases to cover

- No project, no result, draft/current result, stale result, analysis running, cancelled
  or failed rebuild, source changed or relinked.
- No candidates; one candidate; adjacent/overlapping candidates; candidates at the
  beginning/end of a track; very short (< 1 s) moments; muted or digitally silent tracks;
  a track with only level-matching change; a human-labelled absence.
- Rapid Next/Previous presses while playback or a spot opens; wrapped navigation;
  keyboard and compact window; opening another recording or closing mid-jump.
- Eight tracks and two hours: bounded scan time, no per-frame allocation storm, and
  cancellation between regions/frames.

## Acceptance criteria

- [ ] Library tests with the existing fixtures in
  `tests/common/supervised_fixture.rs` find candidates covering the known quiet-overlap
  cuts (gains 0.25, 0.15 and 0.08), loud-neighbor overlap and two-into-third overlap
  from the ignored cases in `tests/session_ownership.rs`. Ordinary bleed-only
  attenuation and human-labelled absence do not produce false candidates above the
  recorded test fixtures.
- [ ] Deterministic ordering, merging, wrap, empty and stale behavior are covered;
  changing a sound dial updates candidates from the retained result with no new analysis
  worker pass or inference.
- [ ] A test proves envelopes, cache keys/recipes, project/recovery JSON, undo and
  exported files are unchanged by navigating. Evidence-grid scanning is bounded,
  cancellable and does not copy full-session audio.
- [ ] Engine, C FFI and Blood interface tests cover count/item/Next/Previous, the
  empty/stale states and screen/keyboard behavior; `blood-ui/check.ps1` and
  `scripts/check.ps1 -Local` pass.
- [ ] Measure scan time and peak memory on a representative long session (eight tracks,
  two hours or the closest fixture/profile) and record the numbers. No unmeasured speed
  or accuracy promise.
- [ ] The owner listens to at least one flagged moment and one ordinary cut on a real
  recording and records whether the jump found the intended moment. Results are recorded
  as navigation usefulness, not detector quality.
- [ ] Update the editor workflow/ownership docs where this behavior is described.

## Engineering investigation (2026-12-30)

The following is a source investigation only; nothing below is implemented.

1. **What the installed result already keeps.** `EditorAnalysisResult` retains
   `ownership`, `temporal`, `overview`, `recipe`, `timings`, `loudness` and `drafts`
   (`src/editor_workflow.rs:89-101`). `AnalysisSession` retains `result`, `effective`,
   `preview` and `stale` (`src/analysis_session.rs:123-130`). `TemporalOwnership` exposes
   `regions()` (start/end, per-track `Owned`/`Absent`/`UncertainUnity`, `human_truth`),
   `warnings`/`review_warnings()` and `evidence()` (`src/temporal_ownership.rs:153-238`).
   Each 32 ms evidence frame carries `probability`, `raw_speech`, `assigned_activity`
   and `preservation_reason`, and the grid has `global_activity`
   (`src/temporal_ownership.rs:9-25`; `OWNERSHIP_FRAME_TICKS` is 32 ms in
   `src/session_ownership.rs:24`). `EffectiveEnvelopes.automatic` and `GainEnvelope`
   hold the final curve (`src/effective_envelope.rs:1123-1133`);
   `AutomaticEnvelope::from_ownership` turns ownership regions into preserved and
   attenuated segments (`src/effective_envelope.rs:850-985`).

2. **Why existing warnings and uncertain spots are not risky cuts.**
   `TemporalOwnership.warnings` are created only for `UncertainUnity`/preservation
   reasons; human-truth ranges are clipped out, and uncertain regions stay at unity
   (`src/temporal_ownership.rs:386-414, 501-605`). A risky cut is usually an `Absent`
   region with gain below unity, which has no warning. `CalibrationHealth.uncertain_spots`
   ranks only ownership probabilities between 0.2 and 0.8 with speech above 0.5
   (`src/calibration_health.rs:4-86`) and feeds the old Iced window's **Next uncertain
   spot** action (`src/app.rs:1996-2013`, `src/app/view.rs:1073-1077`). Blood does not
   expose it. Reusing it would miss absent cuts and revive the legacy guidance pattern;
   a single cyclic navigator can borrow the one-button navigation pattern without the
   old list or review state.

3. **Where real risky cuts are already known.** Ignored fixture tests document current
   wanted-speech cuts: quiet overlap at gains 0.25/0.15/0.08, loud-neighbor overlap and
   two-into-third overlap (`tests/session_ownership.rs:7-20, 490-594`). Their truth
   intervals and synthetic rooms live in `tests/common/supervised_fixture.rs`. These
   fixtures let the navigator be measured now while detector work proceeds in 08, 09
   and 10-12. Candidate features must distinguish these cuts from ordinary bleed-only
   attenuation, because the envelope also drops gain wherever `Absent` is correct.
   Note that `GainEnvelope.level` is the constant track-level-matching gain
   (`src/effective_envelope.rs:111-115, 1256-1260`), so screening must use the automatic
   curve/ownership state rather than total linear gain.

4. **Access and performance constraints.** `TemporalEvidenceGrid` fields are private and
   its only public read, `evidence_at(time)`, allocates a `Vec` for one frame
   (`src/temporal_ownership.rs:86-97`). Calling it over two hours at 32 ms frames
   (about 225,000 frames x 8 tracks) would allocate hundreds of thousands of small
   vectors. A crate-internal region/frame iterator or bounded scan method on
   `TemporalOwnership` is the small place to add access, with cancellation and no audio
   copy. Blood currently receives only examples, sampled levels/gains, sound settings and
   scalar numbers (`src/app/engine.rs:344-516`;
   `crates/engine-ffi/src/lib.rs:66-203`; `blood-ui/engine.blood:4-17`). Exposing
   count/item/cycle needs a small engine API, FFI functions and `Engine` declarations;
   jumping can follow `open_example` (`blood-ui/main.blood:1357-1369`) and
   `Engine::seek/hear/play` (`src/app/engine.rs:383-406`).

5. **Practical smallest next step.** Before adding UI or thresholds, write a
   crate-internal read-only candidate extractor over `TemporalOwnership` plus the
   automatic/effective curve: scan non-human attenuated frames for speech-like evidence
   (raw speech/global activity or borderline ownership), merge short gaps and rank with
   fixed simple features (evidence strength, span length, affected tracks). Run it in a
   test or ignored diagnostics test over the six synthetic room fixtures plus clean
   controls, and record candidate count, which known truth cuts it covers, and false
   candidates on ordinary attenuation. Use those results to test navigation in the
   engine and window. Check by listening that a jump reveals the intended moment.

## Comments

2026-12-30: Claimed by `t3/ab022ae7-2f9da5f449631ea9` for the engineering
investigation requested by the owner (post-2.0 item 2). Source investigation and
smallest next step are recorded above. No source, envelope, cache, project, export or
UI change was made, and this ticket is not implemented or done.

2026-12-31: Investigation complete. The implementation is open. Include the
[280 ms reply and its leaked copy](142-synthetic-quiet-reply-evidence.md) in the
first evaluation to check whether the list flags the missed reply and skips the copy.
