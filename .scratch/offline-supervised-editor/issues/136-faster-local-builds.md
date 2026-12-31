# Make local builds fast and let them run beside other projects

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Readiness: ready-for-agent
Type: task
Blocked by: 131
Related: 88, 111

## Owner decision, 2026-12-30

Build with the PC's real capacity (16 cores, 40 GB RAM) and beside the other projects and agents on it. A build may overlap another project's when 8 GB of memory is free.

## Cause

- `-j 1` (2026-10-20, `d9af762a`, no reason recorded) also held code generation to one core.
- The guard refused to start while any other compiler ran (2026-10-26, ticket 88).
- Two runs stopped with `containment-escape` after 10 and 18 minutes. A reused process ID is the likely cause, but this is not proven.

## Scope

- The scripts pass no `-j`. The job count belongs to the PC: `build.jobs` in `~/.cargo/config.toml`.
- The guard allows overlap at 8 GB free memory and can wait for its turn. The scripts wait up to 30 minutes.
- The guard holds a handle to each process it tracks, so Windows cannot reuse its ID.

## Acceptance

- [x] App build times at the same commit, dependencies already compiled, one run each:

| Setting | Build | Peak memory |
| --- | --- | --- |
| `-j 1` (before) | 191 s | 1.5 to 2.3 GB |
| 10 jobs | 62 s | 2.0 GB |
| 16 jobs (chosen) | 52 s | 2.0 GB |

- [x] The full test build has its own limit. It links 39 test programs, and each link takes over 1 GB:

| `test --all-targets` | Peak memory | Lowest free memory | Result |
| --- | --- | --- | --- |
| 16 jobs | 21.6 GB | 6 MB | two links failed; the PC was out of memory |
| 4 jobs (chosen) | 5.8 GB | 7.8 GB | 283 s, 478 passed |

- [x] Tests cover overlap refused, overlap allowed, waiting, and that a foreign process survives.
- [x] `test-resource-guard`, `test-resource-guard-completion`, `test-overnight-runner`, `test-local-build`, `test-check` and `test-ci` pass.
- [x] `scripts/check.ps1 -Local` passes at `b8d42c7a`: 462 passed, 0 failed, receipt `20261230-151916-5c759033503742fda0ad712a5fcf87bc.json`.
