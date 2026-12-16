# Stop MSVC telemetry from holding the build guard

Status: done
Assignee: t3/a75dd5a9
Readiness: ready-for-agent
Type: bug
Blocked by: none
Related: 109

## Scope

On 2026-12-16 one guarded Cargo run held the machine-wide build lock for its full 30-minute timeout after Cargo had finished, because `VCTIP.EXE` (MSVC telemetry, started by the linker) stayed inside the run's job object. Every other session waited behind it.

## Acceptance

- [x] Reproduce: a guarded build whose link step starts `VCTIP.EXE` keeps the lock after Cargo exits.
- [x] Fix it, for example by turning off MSVC telemetry for guarded builds (`VSCMD_SKIP_SENDTELEMETRY=1`) or by not waiting on known telemetry processes. Keep the guarantee that compiler processes are cleaned up.
- [ ] `scripts/test-coordination.ps1` (or the guard's own tests) covers the case.

## Results

2026-12-16, `fix/guard-msvc-telemetry`:

- Reproduced: receipt `20261216-023850-708526883f894b1c8426a45ead5cf63c` timed out with `root_exit_code` 0 and one job process left.
- Fix: when the root has exited and every process left in the job is `vctip`, the guard stops waiting and ends the job as usual (`KILL_ON_JOB_CLOSE`). Any other leftover process still keeps the wait, so compiler cleanup is unchanged. The diagnostics line now lists process names.
- Proof on a real relink (`cargo test --lib --no-run` after a source edit): diagnostics `Owned root exited: 0; active job processes: 1; job PIDs: 19024; names: vctip`; receipt `20261216-102046-2b0b7ee7ebee447088d3e22d581b3b67` shows `reason: completed`, `cleanup_verified: true`, 199 s.
- `scripts/test-resource-guard.ps1` and `scripts/test-resource-guard-completion.ps1` pass.
- Third acceptance item not met: no permanent test. A stand-in process launched from Temp or H: leaves the job object, so a fake `vctip` cannot reproduce the case. Only the real linker's `VCTIP.EXE` stays in the job.
