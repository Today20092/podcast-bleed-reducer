# Fix the native restart envelope reclamation timeout

Status: claimed
Assignee: t3/a75dd5a9
Readiness: ready-for-agent
Type: bug
Blocked by: none
Related: fabfilter-performance/03

## Scope

The real-device probe `audition::tests::native_restart_reclaims_envelopes_outside_sample_production` (ignored by default; needs a default audio output) fails on `main`. It last passed on 2026-10-21 (ticket `fabfilter-performance/03`).

## Evidence

2026-12-16, Windows, default output, run through `scripts/resource-guard.ps1`:

- `main` at `1bffc8f` (rodio 0.21): the stream opens and delivers its first buffer before and after `restart`. The test then panics with `envelope reclamation timeout` (src/audition.rs:1401). `live.replace_envelopes` after a restart never frees the previous envelope within 5 seconds.
- rodio 0.23 (PR #65 before merge): the same failure, at the same step.

Without reclamation, every restart or gain edit during playback may keep an old envelope alive until playback stops.

## Acceptance

- [ ] Find when reclamation stopped (bisect between 2026-10-21 and `1bffc8f` with the probe).
- [ ] Fix the cause without weakening the probe.
- [ ] The probe passes on a real output device. Record the device and commit here.
