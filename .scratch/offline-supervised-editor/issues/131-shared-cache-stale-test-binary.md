# Stop the shared build cache running another worktree's test binary

Status: open
Readiness: needs-triage
Type: bug
Blocked by: none
Related: 100

## Scope

On 2026-12-16, while finishing ticket 100, a guarded `cargo test` in one worktree ran without its new test. Another worktree had built more recently into the shared cache (`%LOCALAPPDATA%/CleanSlate/BuildCache`), and Cargo treated the changed files as up to date, so it ran the other worktree's test binary. Touching the changed files forced a correct rebuild. Every agent that shares the cache is exposed: a test run can pass without running the code under test.

## Acceptance

- [ ] Reproduce: build worktree A, then build worktree B with an edit, and show which binary `cargo test` runs. Record Cargo's fingerprint reason (`CARGO_LOG=cargo::core::compiler::fingerprint=info`).
- [ ] Fix it so a run always tests its own worktree's source, for example per-worktree fingerprints, or a guard check that the test binary is newer than the worktree's changed sources. Keep one shared dependency cache.
- [ ] Document the rule in [Branch and build workflow](../../../docs/branch-workflow.md).
