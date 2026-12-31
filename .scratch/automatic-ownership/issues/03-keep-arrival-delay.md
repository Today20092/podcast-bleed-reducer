# Keep the arrival delay between microphones

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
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

- [x] Tests cover both track orders, both directions, zero delay, the fixed-latency fixture, silence and an out-of-range delay.
- [x] `explained`, the levels and the legacy joint detector's output are identical to the build before this change.
- [x] The ticket records delay error on each fixture, analysis time before and after, and memory per hour for eight tracks.
- [x] `scripts/check.ps1 -Local` passes.

## Comments

### Implementation
- Added `block_lags: Vec<Option<i16>>` to `PairFacts` in `src/acoustics/speech_band.rs`, storing the signed 8 kHz arrival delay per 256 ms block (positive = track `a` heard the sound before track `b`).
- Reused the existing full `-MAX_LAG..=MAX_LAG` `step=16` coarse scan without duplicating coarse work, preserving `Iterator::max_by`'s last-equal-max tie-break for `explained`. Refined the top-4 finite coarse lags at `step=1` (`±1` around each candidate, keeping first equal max) in `refine_block_lag`. Unusable blocks return `None` for `< 32` common samples, mean-square power `< 1e-10`, peak correlation `< 0.25`, non-finite correlation, or peaks pinned at `±MAX_LAG`.
- Added `pair_index` asserting `a != b`, clamped `correlation` upper bound to both `a.len()` and `b.len()`, and added `block_count`, `arrival_delay_samples` (using `checked_neg` when `a > b`), `arrival_delay_ms`, and `arrival_delay_at_frame`.
- Updated `docs/acoustic-evidence.md`. No ownership decisions changed.
- Added `#[cfg(test)] pub(crate) use joint_detector::JointFacts;` in `src/legacy/mod.rs` to verify legacy detector parity from `speech_band::tests`.

### Delay accuracy on Ticket `02` fixtures (8 kHz samples)
| Fixture | Measured block lags (8 kHz) | Ground truth (8 kHz) | Error |
| --- | --- | --- | --- |
| `echo_300ms` | all `None` | smeared 300 ms RIR (`r² < 0.25`) | expected `None` (echo targeted by `08`) |
| `fixed_channel_latency_5ms` | S0 `+52`, S1 `+28` | S0 `+52`, S1 `+28` | `0` samples |
| `loud_neighbor_1_1x` | S0 `+12`, S1 `-12` | S0 `+12`, S1 `-12` | `0` samples |
| `two_into_third` | `(0,1)` `+16/-16`, `(0,2)` `+8/+8`, `(1,2)` `-8/+24` | exact solo lags (`16`, `8`, `-8`, `24`); overlap shifts to `-16` | `0` samples on solos |
| `moved_mic` | first half `+8/-8`, second half `+32/-24` | `+8/-8`, `+32/-24` | `0` samples |
| `quiet_overlap_0_08` | `0` across active blocks | `0` | `0` samples |

### Parity, timing, and memory
- **Parity:** All 6 fixtures matched pre-change SHA-256 digests bit-for-bit for both `levels`/`explained` and `JointFacts::regions`:
  - `echo_300ms`: `band=6fd35304…`, `legacy=4069a5cf…`
  - `fixed_channel_latency_5ms`: `band=eccc2202…`, `legacy=0ef6d8fe…`
  - `loud_neighbor_1_1x`: `band=0c402c12…`, `legacy=422258a8…`
  - `two_into_third`: `band=e68b5e57…`, `legacy=897cc4e7…`
  - `moved_mic`: `band=56d2ca4d…`, `legacy=c7a60b16…`
  - `quiet_overlap_0_08`: `band=c5dd7056…`, `legacy=c62e5847…`
- **Speech-band preparation timing (5-run median across all 6 fixtures combined, `print_speech_band_timing_and_parity`):**
  - Before: `36.127 ms` (runs: `36.127, 34.278, 34.210, 37.615, 43.542 ms`, receipt `20261230-045139-a220191a6a1a40a191cae60b910ce4dd.json`)
  - After: `58.567 ms` (runs: `56.465, 57.449, 58.891, 58.567, 59.700 ms`, receipt `20261230-054516-3c6fabe368a74905a37b1b441739e78b.json`)
  - Delta: `+22.440 ms` total (`~3.7 ms` per fixture for `step=1` refinement of top-4 lags + block power checks).
- **8-track, 1-hour memory:** `28 pairs × ceil(3600 / 0.256) blocks × size_of::<Option<i16>>()` = `28 × 14063 × 4` = `1,575,056` bytes (`~1.50 MiB`).
- **Tests & Oracle:** `acoustics::speech_band::tests` (`3 passed, 0 failed, 1 ignored`, `4.80 s`, receipt `20261230-052400-6bfb2bbb71bf4db58c6dd0019e5b653e.json`), including `arrival_delay_oracle_laws_reach_and_calibration` (`SplitMix64(0x5EED_0003)`, 220 randomized cases vs brute-force `step=1` reference model, reach assertions across all edge/polarity/silence/partial cases, and 4 calibration mutation checks).

### Full check

Checked together with 04 at `7627c186`: every command of `scripts/check.ps1 -Local` passed. `test --all-targets`: 478 passed, 0 failed, 27 ignored in 39 suites, receipt `20261230-150252-a0a3a8b5fea3455087a24527242afe54.json`.

## References

[GCC-PHAT, arXiv:2208.04654](https://arxiv.org/abs/2208.04654), [acoustic evidence](../../../docs/acoustic-evidence.md).
