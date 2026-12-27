# Choose better automatic examples

Status: open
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

- [ ] On every fixture from 02, no automatic solo contains another person's speech, including the loud-neighbor and fixed-latency cases.
- [ ] A session with constant overlap yields no solo.
- [ ] Single-track sessions behave as before.
- [ ] If 01 is done, the ticket records how many automatic spans on real recordings are correct. If not, it says the thresholds are untuned on real recordings.
- [ ] `scripts/check.ps1 -Local` passes.

## References

[Guided analysis 05](../../guided-background-analysis/issues/05-assisted-starting-example-suggestions.md), [pseudo-labeling, arXiv:2106.04764](https://arxiv.org/abs/2106.04764).
