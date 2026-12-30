# Stop the shared build cache running another worktree's test binary

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Readiness: ready-for-agent
Type: bug
Blocked by: none
Related: 100

## Scope

On 2026-12-16, while finishing ticket 100, a guarded `cargo test` in one worktree ran without its new test. Another worktree had built more recently into the shared cache (`%LOCALAPPDATA%/CleanSlate/BuildCache`), and Cargo treated the changed files as up to date, so it ran the other worktree's test binary. Touching the changed files forced a correct rebuild. Every agent that shares the cache is exposed: a test run can pass without running the code under test.

## Acceptance

- [x] Reproduce: build worktree A, then build worktree B with an edit, and show which binary `cargo test` runs. Record Cargo's fingerprint reason (`CARGO_LOG=cargo::core::compiler::fingerprint=info`).
- [x] Fix it so a run always tests its own worktree's source, for example per-worktree fingerprints, or a guard check that the test binary is newer than the worktree's changed sources. Keep one shared dependency cache.
- [x] Document the rule in [Branch and build workflow](../../../docs/branch-workflow.md).

## Reproduction

Reproduced with two disposable `%TEMP%` worktrees (`worktree-a` and `worktree-b`, each depending on a shared local `shared-dep` crate) sharing one `%TEMP%\shared-target` under `cargo 1.101.0 (6b5fa4792 2026-12-16)`:

1. `worktree-b\src\lib.rs` added `tests::worktree_b_new_test` with an older file timestamp than `worktree-a`'s build.
2. `cargo test --offline --target-dir <temp>\shared-target -- --list` in `worktree-a` compiled and ran `<temp>\shared-target\debug\build\demo-app/63a41def3f3e9c8a\out\demo_app-63a41def3f3e9c8a.exe`, listing `tests::existing_test: test` (1 test).
3. Running `cargo test --offline --target-dir <temp>\shared-target -- --list` in `worktree-b` skipped compilation (`Finished test profile in 0.04s`) and executed the same `worktree-a` binary (`demo_app-63a41def3f3e9c8a.exe`), listing only `tests::existing_test: test` and omitting `tests::worktree_b_new_test`.
4. Note on Cargo 1.101.0 logging: `CARGO_LOG=cargo::core::compiler::fingerprint=info` emits no lines because Cargo 1.101.0 moved the module to `cargo::compiler::fingerprint` and logs fresh (up-to-date) decisions at `debug` level. With `CARGO_LOG=cargo::compiler::fingerprint=debug`, Cargo logged:
   - `cargo::compiler::fingerprint: fingerprint at: <temp>\shared-target\debug\build\demo-app/63a41def3f3e9c8a\fingerprint\test-lib-demo_app`
   - `cargo::compiler::fingerprint: max output mtime for "<temp>\\worktree-b" is "<temp>\\shared-target\\debug\\build\\demo-app/63a41def3f3e9c8a\\out\\demo_app-63a41def3f3e9c8a.exe" 13443092255.410756300s`
   - `cargo::compiler::fingerprint: all paths up-to-date relative to "<temp>\\shared-target\\debug\\build\\demo-app/63a41def3f3e9c8a\\fingerprint\\dep-test-lib-demo_app" mtime=13443092254.927959000s`
   - `cargo::compiler::fingerprint: filesystem up-to-date "<temp>\\worktree-b"`

## Resolution

- Added `scripts/shared-cache-worktree.ps1` and called it from `scripts/resource-guard.ps1` (outer mutex-owning runs only, when invoking `cargo` with `build|check|clippy|test|run|bench` and `--target-dir`).
- Tracks the active normalized worktree in `<target-dir>/.cleanslate-worktree.json`. When switching worktrees — or when the marker is missing on an existing cache (covering both Cargo 1.101's `debug/build` layout and classic `debug/.fingerprint` / `debug/deps` / `release` layouts) — ensures a valid UTF-8 (no-BOM) `CACHEDIR.TAG` so `cargo clean` works on pre-existing caches that lack one, cleans only workspace packages (`cargo metadata --no-deps --format-version 1 --offline` + `cargo clean --offline --target-dir <dir> -p <pkg> ...`), and atomically updates `.cleanslate-worktree.json`. External dependencies remain untouched and shared; repeated runs in the same worktree do zero cleaning.
- Added `scripts/test-shared-cache-worktree.ps1` and wired it into `scripts/check.ps1` and `scripts/test-check.ps1`.
- Documented the rule in `docs/branch-workflow.md` under `## One local build cache`.

## Verification

- `scripts/test-shared-cache-worktree.ps1` (both `pwsh` and Windows PowerShell 5.1): `Shared cache worktree isolation tests: pass` (covers A->B switch with older B mtime and `--target-dir=<dir>`, external dep preservation, same-worktree incremental repeat, missing marker + missing `CACHEDIR.TAG` recovery, and non-build `fmt` no-op).
- `scripts/test-local-build.ps1`: `Shared local build settings checks: pass`
- `scripts/test-check.ps1`: `Check mode regression tests: pass`
- `scripts/test-ci.ps1`: `Native PR workflow regression checks: pass`, `Required-check fixtures: pass`, `Protected-branch download automation checks: pass`, `Stable/prerelease draft preparation fixture checks: pass`
- `scripts/test-packaging.ps1`: `Packaging integrity and published-download regression checks: pass`
- `scripts/test-release-status.ps1`: `Release status fixture checks: pass`
- `scripts/test-action-contract.ps1`: `Action contract passed: omitted registration rejected (E0277); explicit registration accepted.`
- `scripts/check.ps1 -Local` (commit `15634e39`): passed (all 10 script/action checks, `cargo fmt --check`, `cargo clippy --all-targets --all-features -D warnings`, headless `cargo check --lib --no-default-features`, `rust-app --all-targets` 462 passed / 0 failed / 21 ignored across 39 suites, receipt `20261230-035748-777cf321af1c472d81304f11d9a80cf5.json`, `cleanslate-ownership-model` 1 passed / 0 failed, receipt `20261230-040116-6a1c0ed66c5d4c80abf3cc49ffb7a754.json`). Verified live creation of `CACHEDIR.TAG` and `.cleanslate-worktree.json` on the shared build cache.
