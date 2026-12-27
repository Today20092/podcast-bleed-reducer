# Option A: NVIDIA diarization as an optional clue

Status: open
Readiness: needs-info
Type: feature
Blocked by: 13
Spec: [Automatic ownership](../spec.md)

## Goal

Use Nemotron-3-Diarization as one more clue for overlap, only for users who ask for it.

Waits for the owner's choice in 13. The owner removed this model on 2026-10-09 because it showed no benefit over acoustic analysis, so a return has to prove one.

## Scope

- Prove the benefit first, outside the application: run the model on the recordings from 01 and score it as an added clue. Stop if it does not beat the current build on the mistakes listed in 13.
- It takes one mono channel and returns up to eight unnamed speakers. Match them to tracks with linear sum assignment over level and arrival delay. Leave a voice unmatched when the match is weak.
- Its output is one feature beside the acoustic evidence. It decides nothing alone.
- It needs a second native runtime, NeMo-Speech.cpp, and a 107 MB download. Keep both optional and separate from the main package.
- Review the OpenMDW 1.1 terms for redistribution, and amend ADR-0006.

## Acceptance

- [ ] The [adoption rule](../spec.md#rules-for-every-ticket) is met on the recordings from 01 before any application code merges.
- [ ] CPU time is measured on a two-hour session. The runtime publishes no CPU figure for this model.
- [ ] Without the download, the application and its packages behave as before.
- [ ] Tests cover fewer voices than tracks, more voices than tracks, and a person who never speaks.

## References

[Model card](https://huggingface.co/nvidia/Nemotron-3-Diarization), [paper](https://arxiv.org/abs/2611.12246), [runtime](https://github.com/NVIDIA/NeMo-Speech.cpp), [removal record](../../../docs/research/nemotron.md) with the pinned revisions, [linear sum assignment](https://docs.scipy.org/doc/scipy/reference/generated/scipy.optimize.linear_sum_assignment.html).
