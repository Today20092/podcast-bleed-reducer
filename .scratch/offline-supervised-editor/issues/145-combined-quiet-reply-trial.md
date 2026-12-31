# Try combined bleed, timing and echo as a quiet-reply safeguard

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Implementation readiness: ready-for-agent
Type: test
Blocked by: none

## Scope

Run a test-only candidate against the decisions in 2.0. Learn from room and
solo references only. Combine expected bleed from the other mics, compare
delayed copies and account for sound persisting after a source stops. Score
the proposed extra protections without changing existing decisions or saved
data. This experiment does not qualify production changes to the model.

## Acceptance

- [x] Run the candidate across whole synthetic sessions without giving it
      evaluation labels or a list of competing speakers.
- [x] Compare missed speech before and after and count extra bleed-only
      protections, including echo, a moved mic and two leaking voices.
- [x] Include a separate variation, report failures, and run local checks.
      Keep the existing known-failure tests and real listening gates intact.

## Comments

### 2026-12-31 · Decision after the real recording check

Keep the 2.0 detector. The owner paused further changes. See
[ticket 147](147-quiet-reply-recording-review.md) and the
[recording results](../../../docs/research/quiet-reply-trial-2026-12-31.md)
before considering either setting again.

### 2026-12-31 · Result on synthetic signals

We took the sensitive setting forward for the real recording check. Both policies
run in [the test module](../../../tests/common/reply_guard.rs). Neither
changes the desktop engine, cache, project or render path.

| Policy | Wanted frames marked absent (502 total) | New protections on inactive mics (314 frames) |
| --- | ---: | ---: |
| Current acoustic decisions | 186 | — |
| Conservative | 129 | 0 |
| Sensitive | 22 | 0 |

The unit is one full 32 ms frame on one mic inside a held-out interval.
Two people talking at once contribute two decisions. These are decisions
before fades and gain, not seconds of audible dialogue lost. Only an
`Absent` decision can change. Of the 314 inactive frames, 302 were absent.
The other 12 were already preserved on echo tails and remain so. The
experiment cannot remove existing echo.

| Held-out case | Baseline misses | Recovered, conservative | Recovered, sensitive |
| --- | ---: | ---: | ---: |
| 280 ms reply | 8 | 0 | 8 |
| Separate 320 ms reply with reflections | 9 | 0 | 9 |
| Longer overlap with reflections | 15 | 0 | 15 |
| Two voices leaking into a third mic | 56 | 28 | 56 |
| Loud neighbor | 54 | 18 | 54 |
| Moved mic | 11 | 0 | 0 |
| Quiet overlap at gains 0.25, 0.15, 0.08 | 33 | 11 | 22 |

The lowest gain accounts for the remaining 11 quiet-overlap misses.
Bleed-only windows on either side of the short reply and the latency
controls gained no extra protections.

### Method and limits

The calibration uses one room interval and one solo per mic. The candidate
adds the predicted powers of the other mics, carrying their recent peaks
forward with a 0.65 decay per frame. It looks for three consecutive frames
of excess power and checks for delayed waveform copies within ±16 ms.
The two settings were fixed before scoring. Conservative needs more than
2× expected power and rejects absolute correlation of 0.75 or more.
Sensitive needs more than 1.26× and rejects squared correlation of 0.95
or more. Both thresholds change together, so the results cannot isolate
the contribution of each change. Missing calibration gives no prediction.

The extra challenge used different seeds, delays and reflections. Like
the other nine sessions it uses shaped noise, not real speakers. These
tests use complete small clips in memory and a brute-force lag search.
They do not establish acceptable runtime, listening quality or safety on
episodes. Before adoption, follow the [real recording and listening
requirements](../../automatic-ownership/spec.md#rules-for-every-ticket).

Reproduce from base `4f17ce3d` with this patch. Set
`$env:RUST_TEST_NOCAPTURE = '1'`, run
`pwsh -File scripts/check.ps1 -Local -Test quiet_reply_trial` and read the
`TRIAL` lines in the guard receipt's sibling log. Both focused tests passed.
The full `scripts/check.ps1 -Local` run reproduced all 47 rows with
512 passing tests plus one model test and 29 ignored. All-targets receipt
`20261231-014522-44cbd39c5e734ea8937497bd848db278`.
