# Room fixtures and a baseline report

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Readiness: ready-for-agent
Type: task
Blocked by: none
Spec: [Automatic ownership](../spec.md)

## Goal

Repeatable synthetic sessions for the problems tiers 1 to 3 target, and the current build's numbers on them.

## Scope

- Extend `tests/common/supervised_fixture.rs`, which already builds a two-track session with adjustable quiet overlap (`session_gain`). Generate the audio in code and commit no recordings.
- Add these cases, each with exact truth:
  - echo: bleed through a decaying room response of about 200 to 400 ms
  - fixed channel latency: one track delayed by a few milliseconds, as a wireless link adds
  - loud neighbor: bleed as loud as the local voice, or louder
  - two people leaking into a third microphone at once
  - a microphone moved halfway through: bleed level and delay change
  - quiet overlap at several levels, including the 0.08 gain of the ignored gap test
- Record ownership estimates and wanted-speech cuts for each case in a dated report in `docs/research/`.

## Acceptance

- [x] Each case has a test that checks the fixture itself, such as measured delay and level.
- [x] Known failures are recorded as numbers in the report, and as `#[ignore]` tests that name the ticket meant to fix them.
- [x] The report gives the source commit, commands and hardware. It says that synthetic audio does not prove quality on real recordings.
- [x] `scripts/check.ps1 -Local` passes.

## Comments

- Added synthetic fixtures (`echo_300ms`, `fixed_channel_latency_5ms`, `loud_neighbor_1_1x`, `two_into_third`, `moved_mic`, `quiet_overlap_{0_25,0_15,0_08}`) with exact `TruthInterval` annotations and public `read_frames`-based measurement helpers in `tests/common/supervised_fixture.rs`.
- Added fixture self-check (`room_fixtures_match_intended_delays_levels_and_echo_tails`), baseline report printer (`print_room_fixture_baseline_report`, `#[ignore]`), and 4 `#[ignore]` failure tests naming tickets `08`, `09`, `12` (alongside the existing `0.08` quiet-overlap gate test) in `tests/session_ownership.rs`.
- Baseline numbers recorded on commit `c34e697ed5128558e815aa9cc8f3b3021d0cf591` in [docs/research/2026-12-30-automatic-ownership-baseline.md](../../../docs/research/2026-12-30-automatic-ownership-baseline.md).
- `scripts/check.ps1 -Local` passed (`1m13s` warm cache): all 9 script/action checks, `cargo fmt --check`, `cargo clippy --all-targets --all-features -D warnings`, headless `cargo check --lib --no-default-features`, `rust-app --all-targets` (`463 passed; 0 failed; 26 ignored` across 39 suites, receipt `20261230-042454-627cba2264344ff78e1c09d7651a7a6b.json`), and `cleanslate-ownership-model` (`1 passed; 0 failed`, receipt `20261230-042540-406697aa8c1a4ae78c032c047848d973.json`).
- Note: synthetic audio validates fixture geometry and baseline regressions only; it does not prove quality on real recordings.

## References

`tests/session_ownership.rs` (`unlabelled_quiet_overlap_remains_a_quality_qualification_gate`), [benchmark protocol](../../../VERIFICATION.md#benchmark-protocol).
