# Keep the arrival delay between microphones

Status: open
Readiness: ready-for-agent
Type: task
Blocked by: 02
Spec: [Automatic ownership](../spec.md)

## Goal

Record which microphone heard a sound first, and by how much. `prepare_blocks` in `src/acoustics/speech_band.rs` already finds this delay for every 256 ms block and then discards it.

## Scope

- Store the signed delay for each block in `PairFacts`, with an accessor that takes tracks in either order and flips the sign. Today a positive `lag` means track `a` heard the sound before track `b`.
- Make unusable delays distinguishable: silence, weak correlation, or a peak at the edge of the ±12 ms search.
- Measure how accurate the delay is on the fixtures from 02. The search compares only every 16th sample, so a block estimate can be noisy. Improve it only if the fixtures show a need: first refine around the best coarse delay, then consider GCC-PHAT, which needs an FFT dependency.
- No ownership decision changes in this ticket.

## Acceptance

- [ ] Tests cover both track orders, both directions, zero delay, the fixed-latency fixture, silence and an out-of-range delay.
- [ ] `explained`, the levels and the legacy joint detector's output are identical to the build before this change.
- [ ] The ticket records delay error on each fixture, analysis time before and after, and memory per hour for eight tracks.
- [ ] `scripts/check.ps1 -Local` passes.

## References

[GCC-PHAT, arXiv:2208.04654](https://arxiv.org/abs/2208.04654), [acoustic evidence](../../../docs/acoustic-evidence.md).
