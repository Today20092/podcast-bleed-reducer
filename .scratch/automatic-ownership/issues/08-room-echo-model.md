# Learn how the room echoes

Status: open
Readiness: ready-for-agent
Type: feature
Blocked by: 01, 02
Spec: [Automatic ownership](../spec.md)

## Goal

Predict bleed in echoey rooms. `src/acoustic_transfer.rs` fits two filter taps at one delay, which cannot describe an echo that lasts a few hundred milliseconds.

## Scope

- Try the smallest candidate first: a longer regularized filter in the time domain with the existing `nalgebra`. Try a frequency-domain model (RTF or CTF) only if that misses the acceptance below.
- Raise the sampling limit with the filter length. `slices` reads at most 2,048 samples (128 ms) per stretch, and `GUARD` allows 196 samples of history. Keep training and held-out samples separate.
- A candidate replaces the current fit only when it wins on held-out solo audio, as `qualify` already requires. Short examples must fall back to the current fit.
- Keep evidence bounded: no full-session audio in memory and no file reads per frame.
- Give the acoustic recipe a new `ACOUSTIC_RECIPE` string.
- The [adoption rule](../spec.md#rules-for-every-ticket) decides whether this merges.

## Acceptance

- [ ] On the echo fixture, held-out explained energy rises from the baseline in 02, and overlap still shows unexplained sound.
- [ ] Fixtures without echo keep their current fit and decisions.
- [ ] Tests cover too little solo audio, a changed microphone position, cancellation and nonfinite input.
- [ ] Results on the set from 01, before and after, are recorded with the adoption outcome, analysis time and peak memory.
- [ ] `scripts/check.ps1 -Local` passes, and [acoustic evidence](../../../docs/acoustic-evidence.md) is updated if adopted.

## References

[RTF, arXiv:1411.2744](https://arxiv.org/abs/1411.2744), [CTF, arXiv:1711.07911](https://arxiv.org/abs/1711.07911).
