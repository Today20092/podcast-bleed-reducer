# Automatic ownership synthetic baseline report

Date: 2026-12-30  
Ticket: [02 — Room fixtures and a baseline report](../../.scratch/automatic-ownership/issues/02-room-fixtures-and-baseline.md)  
Source commit: `c34e697ed5128558e815aa9cc8f3b3021d0cf591`

> **Important:** Synthetic noise fixtures test signal geometry, regressions, and pipeline behavior only. **Synthetic audio does not prove quality on real recordings.**

## Hardware and commands

- **Host:** Windows, `AMD Ryzen 9 3950X 16-Core Processor`, `39.9 GiB RAM`
- **Toolchain:** Rust `1.101.0` (`rust-toolchain.toml`), shared local build cache (`scripts/local-build-settings.ps1`, `-j 1`, `--locked --offline`)
- **Commands:**

```powershell
$settings = & ./scripts/local-build-settings.ps1
& ./scripts/resource-guard.ps1 -FilePath cargo -ArgumentList (
    @('test', '--test', 'session_ownership') + $settings.CargoArguments +
    @('--', 'room_fixtures_match_intended_delays_levels_and_echo_tails', '--nocapture'))
& ./scripts/resource-guard.ps1 -FilePath cargo -ArgumentList (
    @('test', '--test', 'session_ownership') + $settings.CargoArguments +
    @('--', 'print_room_fixture_baseline_report', '--ignored', '--nocapture'))
```

Both commands exited `0`. Fixture self-checks ran in `4.82 s` (receipt `20261230-032526-696f19e597fd4aa99eef33968c2cdd4b.json`) and baseline printing ran in `6.35 s` (receipt `20261230-032547-1d09e23649684c11b268b3886189475b.json`).

## Fixtures

All fixtures are generated in code in `tests/common/supervised_fixture.rs` at 16 kHz mono float32 with deterministic seeded noise and exact `TruthInterval` annotations. No recordings are committed.

| Case | Tracks | Key property |
| --- | --- | --- |
| `echo_300ms` | 2 | Bleed convolved with a 300 ms exponentially decaying room impulse response (`RT60 = 300 ms`, direct onset + early reflections). |
| `fixed_channel_latency_5ms` | 2 | Track 1 delayed by `+80` samples (`+5 ms`) relative to track 0 while acoustic bleed takes `+24` samples (`+1.5 ms`), so track 0 receives both speakers first (`+104` and `+56` samples). |
| `loud_neighbor_1_1x` | 2 | Speaker 0 bleeds into track 1 (`0.30 × 0.55 = 0.165`) louder than speaker 1's local voice (`0.15`). |
| `two_into_third` | 3 | Speakers 0 and 1 bleed simultaneously into track 2 (`0.25` each at `+16` and `+48` samples) while speaker 2 is silent. |
| `moved_mic` | 2 | Bleed gain and lag jump halfway through (`t = 4 s`): track 0→1 changes from `0.15 / +16` to `0.55 / +64` samples; track 1→0 changes from `0.15 / +16` to `0.25 / +48` samples. |
| `quiet_overlap_{0_25,0_15,0_08}` | 2 | Existing `session_gain(quiet_gain)` two-track fixture with second-speaker overlap gain at `0.25`, `0.15`, and `0.08`. |

## Measured held-out baseline results

Midpoint ownership probability estimates, temporal states (`Owned` / `Absent`), wanted-speech cuts, and bleed leaks from `SessionOwnershipCache` + `TemporalOwnershipCache` with default settings:

| Case | Held-out interval | True active | Probabilities | Temporal states | Wanted cuts | Bleed leaks |
| --- | --- | --- | --- | --- | ---: | ---: |
| `echo_300ms` | `heldout_solo0` | `[0]` | `[0.866, 0.029]` | `[Owned, Absent]` | 0 | 0 |
| `echo_300ms` | `echo_tail` | `[]` | `[0.000, 1.000]` | `[Absent, Owned]` | 0 | **1** |
| `fixed_channel_latency_5ms` | `heldout_solo0` | `[0]` | `[0.889, 0.012]` | `[Owned, Absent]` | 0 | 0 |
| `fixed_channel_latency_5ms` | `heldout_solo1` | `[1]` | `[0.016, 0.901]` | `[Absent, Owned]` | 0 | 0 |
| `loud_neighbor_1_1x` | `heldout_solo0` | `[0]` | `[0.950, 0.034]` | `[Owned, Absent]` | 0 | 0 |
| `loud_neighbor_1_1x` | `heldout_overlap` | `[0, 1]` | `[0.182, 0.104]` | `[Absent, Absent]` | **2** | 0 |
| `two_into_third` | `two_into_third` | `[0, 1]` | `[0.412, 0.500, 0.082]` | `[Absent, Absent, Absent]` | **2** | 0 |
| `moved_mic` | `solo0_moved` | `[0]` | `[0.576, 0.176]` | `[Owned, Absent]` | 0 | 0 |
| `moved_mic` | `solo1_moved` | `[1]` | `[0.037, 0.875]` | `[Absent, Owned]` | 0 | 0 |
| `quiet_overlap_0_25` | `quiet_overlap` | `[0, 1]` | `[0.956, 0.156]` | `[Owned, Absent]` | **1** | 0 |
| `quiet_overlap_0_15` | `quiet_overlap` | `[0, 1]` | `[0.979, 0.146]` | `[Owned, Absent]` | **1** | 0 |
| `quiet_overlap_0_08` | `quiet_overlap` | `[0, 1]` | `[0.988, 0.142]` | `[Owned, Absent]` | **1** | 0 |

Note on `moved_mic`: temporal state stayed correct at midpoint, but moving the microphone degraded ownership separation sharply relative to the first half (speaker 0 fell from `0.989` to `0.576`; track 1 bleed rose from `0.023` to `0.176`).

## Recorded `#[ignore]` failure tests

| Ignored test (`tests/session_ownership.rs`) | Observed failure | Target ticket |
| --- | --- | --- |
| `echo_tail_does_not_keep_absent_track_open` | Silent track 1 stays `Owned` (`p=1.000`) during the 300 ms echo tail. | `08` |
| `loud_neighbor_overlap_keeps_both_tracks_owned` | Both tracks drop to `Absent` (`[0.182, 0.104]`) during overlap. | `09`, `12` |
| `two_into_third_keeps_talkers_owned_and_third_absent` | Both active talkers drop to `Absent` (`[0.412, 0.500]`). | `09`, `12` |
| `quiet_overlap_at_0_25_and_0_15_keeps_quiet_speaker_owned` | Quiet speaker 1 drops to `Absent` (`0.156` at `0.25`, `0.146` at `0.15`). | `09` |
| `unlabelled_quiet_overlap_remains_a_quality_qualification_gate` (existing) | Quiet speaker 1 drops to `Absent` (`0.142` at `0.08`). | `09`, `14` |
