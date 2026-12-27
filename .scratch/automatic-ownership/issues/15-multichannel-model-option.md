# Option B: a model that hears every microphone

Status: open
Readiness: needs-info
Type: research
Blocked by: 13
Spec: [Automatic ownership](../spec.md)

## Goal

Find out whether a small model that listens to all microphones together beats the current detector on overlap. The result is a report and a trained prototype, not a shipped feature.

Waits for the owner's choice in 13.

## Scope

- Look first for a published multi-microphone model with weights whose license allows use. The research found papers and no such weights.
- If none exists, estimate the training data, compute and upkeep, and ask the owner before training.
- Training data comes from licensed speech with simulated rooms and bleed. [arXiv:2402.09797](https://arxiv.org/abs/2402.09797) trains with synthetic re-recordings. Users' recordings are never used.
- The model accepts one to eight tracks, exports to ONNX and runs in the existing `ort` runtime.
- Training runs on a machine suited to it, not in the application repository's CI.

## Acceptance

- [ ] The report gives data sources and licenses, training cost, model size, CPU time and the scores on the recordings from 01 under the [adoption rule](../spec.md#rules-for-every-ticket).
- [ ] It recommends shipping or stopping, and a shipping recommendation comes with a new specification and tickets.

## References

[Cross-talk robust multichannel VAD](https://arxiv.org/abs/2402.09797), [TS-VAD](https://arxiv.org/abs/2005.07272), [cross-channel TS-VAD](https://arxiv.org/abs/2202.02687).
