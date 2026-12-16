# Find the parallel lib-test crash (0xc0000409)

Status: claimed
Assignee: t3/31d27c67
Readiness: ready-for-agent
Type: bug
Blocked by: none
Related: 120

## Scope

On 2026-12-16, during the rubato 5.1 port (PR #75), one local parallel run of `cargo test --lib` on Windows crashed with `0xc0000409` (STATUS_STACK_BUFFER_OVERRUN, also raised by fail-fast aborts) after 257 of 292 tests. A single-threaded rerun and CI on every platform passed. The crashing test was not identified.

## Acceptance

- [ ] Reproduce with repeated parallel runs, and capture the active test names (for example `--test-threads` bisection or `RUST_TEST_THREADS` with `--nocapture`).
- [ ] Fix the cause, or record the evidence if it cannot be reproduced after a set number of runs.
