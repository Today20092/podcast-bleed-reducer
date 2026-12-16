# Skip other products' release tags in the update check

Status: claimed
Assignee: t3/f2ee52a9-7ce7-46da-8b80-ea38d9d01c29
Readiness: ready-for-agent
Type: bug
Blocked by: none
Related: 73, 98

## Scope

The published prerelease `smart-gate-v0.1.0` (a paused plugin preview, see [releases](../../../docs/releasing.md)) makes every in-app update check fail with `Malformed release version: smart-gate-v0.1.0`: `select_release` in `src/updater.rs` errors on any tag that is not `v<semver>`. Desktop releases use `vVERSION` tags only.

Also fix the rustdoc links that point at the deleted `development` branch (`src/effective_envelope.rs`, `crates/ownership-model/src/lib.rs`).

Acceptance:
- [ ] A regression test with `smart-gate-v0.1.0` plus a newer `v` release selects the `v` release on both channels.
- [ ] Malformed `v` tags (`v01.0.0`, `vnext`) and channel mismatches still fail closed.
- [ ] No `blob/development` links remain.
- [ ] `scripts/check.ps1 -Local` passes.

## Results
