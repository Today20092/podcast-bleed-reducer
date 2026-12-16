# Stop MSVC telemetry from holding the build guard

Status: open
Readiness: needs-triage
Type: bug
Blocked by: none
Related: 109

## Scope

On 2026-12-16 one guarded Cargo run held the machine-wide build lock for its full 30-minute timeout after Cargo had finished, because `VCTIP.EXE` (MSVC telemetry, started by the linker) stayed inside the run's job object. Every other session waited behind it.

## Acceptance

- [ ] Reproduce: a guarded build whose link step starts `VCTIP.EXE` keeps the lock after Cargo exits.
- [ ] Fix it, for example by turning off MSVC telemetry for guarded builds (`VSCMD_SKIP_SENDTELEMETRY=1`) or by not waiting on known telemetry processes. Keep the guarantee that compiler processes are cleaned up.
- [ ] `scripts/test-coordination.ps1` (or the guard's own tests) covers the case.
