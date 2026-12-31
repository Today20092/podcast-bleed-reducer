# Measure the evidence for a short reply under louder bleed

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Implementation readiness: ready-for-agent
Type: test
Blocked by: none

## Scope

Extend [142](142-synthetic-quiet-reply-evidence.md) with a test-only comparison.
Evaluate whether sound beyond the expected bleed can distinguish a 280 ms reply
from ordinary bleed. Include two speakers leaking into a silent third mic.
No changes to production decisions, models, caches or exports. This does not
complete the real-recording and listening gates in the [automatic ownership
specification](../../automatic-ownership/spec.md).

## Acceptance

- [x] Trace the baseline miss and compare a test-only prediction with known synthetic truth.
- [x] Include bleed-only controls and document limits and any false detections.
- [x] Run focused and local checks. Keep the original failing regression intact.

## Comments

### 2026-12-31 · Synthetic measurements

Base `4f17ce3d`. The detector gave the guest a score of 0.181 at the midpoint
of the reply, below the default 0.2 low threshold. It marked that mic absent.
The median excess of the fitted residual rose from −7.95 dB before the reply
to +109.31 dB during it, then fell to −7.94 dB. This is relative to the tiny
residual of a nearly exact synthetic copy. It is not a change in playback level.

The separate test-only estimate learns a power ratio for each path from solo
examples. It adds the room floor once and scales each path by the current
source power above its floor. The inputs are independent noise signals.
The test supplies the competing mics and the time windows. It never uses
the held-out intervals for calibration.

| Case | Measured power divided by predicted power | Interpretation |
| --- | ---: | --- |
| Before and after the reply | 1.000 and 1.000 | Ordinary bleed accounts for the sound. |
| 280 ms reply, interior window | 1.526 | The guest mic contains extra sound. |
| Silent third mic, two voices leaking | 1.990 with one source, 0.997 with both | Missing a source can look like a stronger reply. |
| Moved microphone | 13.432 | The old level estimate fails. A new delay search finds a copy at 64 samples with R² rounding to 1.000, versus 0.640 during the reply. |
| Echo during speech and after it ends | 1.015 and about 320,228 | The ratio explodes when the reference drops to the room floor while the echo continues. |

**Decision.** Do not use excess power alone as a trigger. Check all competing
sources, delay and recent room energy. Treat stale or near-silent predictions as
unavailable. Test whether sustained independent sound distinguishes a reply.
No classifier was trained and no detection rate was measured. The original
ignored regression stays in place until the detector actually preserves the
reply. Real recordings with independent labels and listening remain necessary.

Both diagnostics passed via `scripts/check.ps1 -Local -Test quiet_reply`.
The full `scripts/check.ps1 -Local` run, including the echo case, passed
(512 tests plus one model test, 29 ignored). The all-targets receipt
`20261231-010745-908345b3821a4ffdbdf8b7c9283fb74d` contains the measurements.
