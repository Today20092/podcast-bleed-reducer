# Use voiceprints for unclear moments

Status: open
Readiness: ready-for-agent
Type: feature
Blocked by: 09, 10
Spec: [Automatic ownership](../spec.md)

## Goal

Settle moments that loudness, timing and echo leave unclear, such as after a microphone moves.

If 10 recommended no model, close this ticket as `done` with the outcome "not adopted". If 11 has not added the model module, add it here under 11's rules.

## Scope

- Run the model only on spans with speech where the ownership estimate is between 0.2 and 0.8, the band `src/calibration_health.rs` already finds, and only when they are long enough according to 10.
- Compare each span with the voiceprints of this track's person and of the others. The similarity becomes evidence for the decision and never overrides an owner's label.
- During overlap a span holds two voices. A poor match there must not count as proof of bleed.
- Bound the work for a two-hour, eight-track session, and check cancellation between spans.
- The [adoption rule](../spec.md#rules-for-every-ticket) decides whether this merges.

## Acceptance

- [ ] The moved-microphone and loud-neighbor cases improve, and overlap loses no wanted speech.
- [ ] Results on the set from 01, before and after, are recorded with the number of unclear spans, the time spent and the adoption outcome.
- [ ] Without the model, decisions match the build before this ticket.
- [ ] `scripts/check.ps1 -Local` passes, and the [model recipe](../../../docs/supervised-ownership-models.md) is updated if adopted.
