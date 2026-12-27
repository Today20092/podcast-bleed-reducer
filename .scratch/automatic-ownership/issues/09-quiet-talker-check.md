# Detect a quiet talker under bleed

Status: open
Readiness: ready-for-agent
Type: feature
Blocked by: 05, 08
Spec: [Automatic ownership](../spec.md)

## Goal

Notice when a microphone holds more than the expected bleed, because its own person is speaking softly while someone else talks. This is the gap ADR-0006 and the ignored test record.

## Scope

- Add up the bleed expected from all other tracks plus room noise, and compare it with what the microphone recorded. Today's `excess_db` looks at one other track at a time, so two people leaking together are not combined.
- Give the model the ratio of actual to expected sound, and how steadily it holds over nearby frames. WebRTC's near-end detector uses the same idea with trigger and hold counters. Write our own implementation.
- Mark it unavailable when the expected bleed is unknown for a track that is talking.
- `MAX_FEATURES`, `feature_names` and `OWNERSHIP_FEATURE_RECIPE` change together.
- The [adoption rule](../spec.md#rules-for-every-ticket) decides whether this merges.

## Acceptance

- [ ] `unlabelled_quiet_overlap_remains_a_quality_qualification_gate` passes with its `#[ignore]` removed.
- [ ] The fixture with two people leaking into a third microphone creates no false owner.
- [ ] Results on the set from 01, before and after, are recorded for quiet speech, overlap and bleed, with the adoption outcome.
- [ ] The owner listens to Original, Processed and Removed on overlap from one real recording and records the result.
- [ ] `scripts/check.ps1 -Local` passes, and the [model recipe](../../../docs/supervised-ownership-models.md) is updated if adopted.

## References

WebRTC AEC3 [near-end detector](https://webrtc.googlesource.com/src/+/refs/heads/main/modules/audio_processing/aec3/dominant_nearend_detector.h) and [residual echo estimator](https://webrtc.googlesource.com/src/+/refs/heads/main/modules/audio_processing/aec3/residual_echo_estimator.h), [Auphonic Multitrack](https://auphonic.com/help/algorithms/multitrack.html).
