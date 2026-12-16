# Skip other products' release tags in the update check

Status: done
Readiness: ready-for-agent
Type: bug
Blocked by: none
Related: 73, 98

## Scope

The published prerelease `smart-gate-v0.1.0` (a paused plugin preview, see [releases](../../../docs/releasing.md)) makes every in-app update check fail with `Malformed release version: smart-gate-v0.1.0`: `select_release` in `src/updater.rs` errors on any tag that is not `v<semver>`. Desktop releases use `vVERSION` tags only.

Also fix the rustdoc links that point at the deleted `development` branch (`src/effective_envelope.rs`, `crates/ownership-model/src/lib.rs`).

Acceptance:
- [x] A regression test with `smart-gate-v0.1.0` plus a newer `v` release selects the `v` release on both channels.
- [x] Malformed `v` tags (`v01.0.0`, `vnext`) and channel mismatches still fail closed.
- [x] No `blob/development` links remain.
- [x] `scripts/check.ps1 -Local` passes.

## Results

2026-12-16: done in PR #69 (head `101b20d`).

- Regression test in `updater::tests`: `smart-gate-v0.1.0` next to `v1.1.0` selects `v1.1.0` with and without prereleases; `vnext` still errors. The existing malformed-tag and channel-mismatch cases are unchanged and pass.
- `git grep blob/development` finds no matches outside `docs/research` and `.scratch`.
- `scripts/check.ps1` (full mode, a superset of `-Local`) passed in CI on windows-x64, linux-x64, macos-x64 and macos-arm64. The local run was skipped because the shared build lock stayed busy.
