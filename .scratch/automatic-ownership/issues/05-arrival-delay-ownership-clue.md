# Use arrival delay as an ownership clue

Status: open
Readiness: ready-for-agent
Type: feature
Blocked by: 01, 03
Spec: [Automatic ownership](../spec.md)

## Goal

Let the ownership models use timing as well as loudness. Timing does not change when someone turns a microphone up.

## Scope

- For each pair, learn the usual delay during each speaker's solo examples. Give the model one value for how close the current delay is to "this track's person" or "the other person", and one availability flag.
- Mark it unavailable when the two learned delays are too close to separate, or the delay in 03 was unusable.
- Add the values in `src/acoustics.rs` and `src/session_ownership.rs`. `MAX_FEATURES`, `feature_names` and `OWNERSHIP_FEATURE_RECIPE` change together.
- The [adoption rule](../spec.md#rules-for-every-ticket) decides whether this merges.

## Acceptance

- [ ] Ownership on the loud-neighbor fixture improves, and the fixed-latency fixture gives the same decisions as the fixture without latency.
- [ ] Raising one track's gain does not change the new values.
- [ ] Saved models with the old recipe are rejected and refitted, and an older project opens.
- [ ] Results on the set from 01, before and after, are recorded with the adoption outcome.
- [ ] `scripts/check.ps1 -Local` passes, and the [model recipe](../../../docs/supervised-ownership-models.md) is updated if adopted.
