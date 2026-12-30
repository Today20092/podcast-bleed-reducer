# Choose better automatic examples

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Readiness: ready-for-agent
Type: feature
Blocked by: 03
Spec: [Automatic ownership](../spec.md)

## Goal

Automatic examples clean enough to analyze without a person checking each one first.

## Scope

- Extend `ExampleSuggestions::find` in `src/example_suggestions.rs`. Today it picks one solo per track from speech detection and a 6 dB level lead, and ignores correlation and delay.
- Return several well-separated solo spans per track, so a voice is sampled across the recording.
- Require agreement on delay: spans for one track must share a consistent delay to each other microphone, and that delay must differ between speakers. Compare delays with each other. Do not require "own microphone first", because a wireless link can shift a whole channel.
- Where bleed is audible, require correlation with the other tracks. A solo whose bleed is below the room floor stays valid without a delay.
- Return nothing for a speaker without a safe span.
- The current Play, Accept and Dismiss suggestions keep working and use the best span.

## Acceptance

- [x] On every fixture from 02, no automatic solo contains another person's speech, including the loud-neighbor and fixed-latency cases.
- [x] A session with constant overlap yields no solo.
- [x] Single-track sessions behave as before.
- [x] If 01 is done, the ticket records how many automatic spans on real recordings are correct. If not, it says the thresholds are untuned on real recordings.
- [x] `scripts/check.ps1 -Local` passes.

## Comments

### Result, 2026-12-30

- The rules and their limit are in [acoustic evidence](../../../docs/acoustic-evidence.md#automatic-examples).
- Fixtures: no span on the six rooms from 02 touches another person's speech. Their solos last about 1 second and the shortest example is 2, so the tests play the measured evidence four times slower. The echoey room, the loud neighbor's own voice (5 dB clear) and the room where both voices arrive with zero delay give no solo. Full-speed two-microphone sessions cover a second voice at gain 0.25, 0.15 and 0.08, and constant overlap.
- Switching off each rule (level floor, unrelated speech, usual delay, distinct delays, unexplained sound) fails at least one test.
- One track: same spans as before, plus later ones after the best.
- 01 is not done. The thresholds were tuned on **one** real 10-minute, 3-track recording with 18 owner labels, so they are not proven on other rooms. There the picker returns 1, 4 and 4 solos and room tone in 41 ms. One span overlaps an owner label, and it names the right speaker. No span overlaps a label of another speaker. The other eight lie where the owner labeled nothing, so they are unchecked until someone listens.

### Full check

Checked at `7627c186`: every command of `scripts/check.ps1 -Local` passed. `test --all-targets`: 478 passed, 0 failed, 27 ignored in 39 suites, receipt `20261230-150252-a0a3a8b5fea3455087a24527242afe54.json`.

## References

[Guided analysis 05](../../guided-background-analysis/issues/05-assisted-starting-example-suggestions.md), [pseudo-labeling, arXiv:2106.04764](https://arxiv.org/abs/2106.04764).
