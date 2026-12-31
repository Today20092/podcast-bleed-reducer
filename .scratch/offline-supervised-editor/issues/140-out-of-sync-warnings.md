# Warn when tracks seem out of sync

Status: open
Implementation readiness: ready-for-agent
Type: feature
Blocked by: none

Owner request, 2026-12-30 (post-2.0 item 4 of 6): tell the owner when tracks seem not to
line up, so they can fix the alignment in their audio or video editor and import the
synchronized files again. This is a warning-only ticket. CleanSlate does not align,
shift, trim, pad, resample or time-stretch sources and never changes the timing of
labels, envelopes, audition or exports. Manual alignment stays external.

## Goal

Surface a clear, honest warning when existing import metadata or acoustic evidence
suggests the tracks may not share one timeline, while keeping the current
already-synchronized input contract and all source validation intact. The warning says
that tracks may be out of sync and what to do; it does not diagnose a fix, calculate a
correction, promise accuracy, or become a render blocker beyond the existing checks.

## Required behavior

- Keep the existing metadata policy in `src/audio_io.rs:validate_source_metadata`
  unchanged: conflicting BEXT timing references and unequal physical durations still
  block; missing timing metadata still shows alignment unverified and requires the
  supplied-alignment declaration; AAC-LC still warns about retained priming/padding.
  Make the relevant warning visible on the Blood listening/import flow, not buried in a
  transient status line.
- Add, only if the evidence below measures usefully, one conservative acoustic advisory
  check using the already-prepared analysis evidence before or alongside analysis. The
  first candidate is the existing per-pair arrival-delay blocks
  (`SpeechBandFacts::arrival_delay_samples` in `src/acoustics/speech_band.rs:18-66`),
  looking for evidence of a persistent timing mismatch across separated shared-speech
  passages. Do not add new DSP, a model, or a second analysis of the audio.
- A warning is advisory and returns when the sources change or are reloaded; it is not
  saved as a project truth, not a review item and not a gate. Missing, weak or ambiguous
  evidence must read as unavailable, never as "in sync" or "out of sync". A warning
  must not be cleared by the supplied-alignment declaration, which only covers missing
  metadata, and must not alter the existing automatic confirmation in
  `src/app/engine.rs:255-265` unless the ticket's owner decision says so.
- Never modify source files, timing metadata, project timeline, playhead, labels,
  envelopes, `RenderSnapshot` or exports. There is no automatic/guided alignment,
  offset estimate UI, drift correction, stretching or retiming.

## Failure cases and false positives

The research in `docs/research/synchronization-and-drift.md` names cases that must not
be mistaken for a clock mismatch: microphone distance/arrival delay, wireless or
recorder latency, strong room reflections and echo tails, a moved microphone, a new
speaker/location, silence or no shared audible signal, a single clap or short clip, and
tracks with no bleed relationship. A fixed channel-latency fixture and the in-sync echo,
moved-microphone and quiet-overlap rooms are normal/known inputs, not proof of drift.
Handle: one track, disconnected/no-shared-audio tracks, very short recordings, muted
tracks, mixed native rates, multichannel channels from one container, source relinking,
cancellation, and a result becoming stale while analysis runs. Never block analysis or
export because the acoustic check is unavailable or unsure.

## Acceptance criteria

- [ ] Metadata warnings appear in the Blood flow for unverified alignment and AAC-LC,
  and conflicting metadata/duration still block exactly as before. No change to
  `require_alignment` or export gating.
- [ ] Synthetic fixtures with a known constant offset and/or drift across separated
  passages produce the warning; in-sync fixtures (including echo, loud-neighbor,
  two-into-third, moved-mic, fixed-channel-latency and room-tone-only) do not produce a
  false warning under the frozen test setup. If no reliable acoustic feature separates
  them, keep metadata-only warnings and record the negative result rather than guessing.
- [ ] Tests prove warning evaluation does not change source bytes, metadata, project
  timeline, labels, envelopes, export snapshot/bytes or undo, and cannot shift or retime
  anything. Missing/ambiguous evidence is explicitly unavailable, not silent approval.
- [ ] Cancellation, stale results, source changes, one-track, short, muted, mixed-rate
  and eight-track cases are covered, with bounded work and no full-session audio copy.
- [ ] Record false-warning/miss counts on the synthetic fixtures and, when available,
  the recordings from automatic-ownership ticket 01. Freeze any threshold before
  scoring; do not promise detection accuracy from unmeasured recordings.
- [ ] The owner checks one intentionally misaligned pair and one correctly aligned
  recording and records whether the warning was understandable and truthful.
- [ ] Engine/FFI/Blood tests and `blood-ui/check.ps1`, `scripts/check.ps1 -Local` pass;
  update the workflow/roadmap docs and the deferral note where this warning is described.

## Source notes (2026-12-30)

- Metadata validation and the supplied-alignment contract:
  `src/audio_io.rs:642-762`, `src/project/mod.rs:595-621`, and the 2026-10-12
  synchronization scope in `.scratch/offline-supervised-migration/spec.md`.
- Blood currently auto-declares supplied alignment in `Engine::tick`
  (`src/app/engine.rs:255-265`) and has no place to show a sync advisory in
  `blood-ui/main.blood`. The old Iced window uses import messages, not a sync check.
- Existing acoustic arrival-delay evidence is already computed as
  `SpeechBandFacts.pairs[].block_lags` during fixed acoustic preparation
  (`src/acoustics.rs:236-274`) and read by example suggestions
  (`src/example_suggestions.rs:314-345`). It is not part of `EditorAnalysisResult`
  (`src/editor_workflow.rs:89-101`), so exposing a bounded read-only summary needs a
  small accessor or separate read from the prepared copies; it must not change the
  ownership features, model recipe, envelopes or analysis identity.
- The 2026-10-11 deferral in `docs/research/synchronization-and-drift.md` and
  `ROADMAP.md` remains for alignment, guided alignment, drift correction and time
  stretching. Only this narrow advisory warning is planned by the 2026-12-30 owner
  decision.
