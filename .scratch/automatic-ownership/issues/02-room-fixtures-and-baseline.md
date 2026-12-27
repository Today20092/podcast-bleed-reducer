# Room fixtures and a baseline report

Status: open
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

- [ ] Each case has a test that checks the fixture itself, such as measured delay and level.
- [ ] Known failures are recorded as numbers in the report, and as `#[ignore]` tests that name the ticket meant to fix them.
- [ ] The report gives the source commit, commands and hardware. It says that synthetic audio does not prove quality on real recordings.
- [ ] `scripts/check.ps1 -Local` passes.

## References

`tests/session_ownership.rs` (`unlabelled_quiet_overlap_remains_a_quality_qualification_gate`), [benchmark protocol](../../../VERIFICATION.md#benchmark-protocol).
