# Make WAV export completion and failures visible

Status: done
Readiness: ready-for-agent
Type: task
Blocked by: 28, 51

## Accepted scope

Owner request 2026-11-04: completion is too easy to miss in general status text.
Show a persistent, prominent completion notice beside export controls with the
saved destination. Keep failed-export details visible for retry/diagnosis.
Do not claim success before validated publication. Clear an old outcome when a
new export starts or another project opens. Preserve existing export safety.

The owner also reports an SD-card failure; its error text is no longer available.
Inspect the existing removable-media path, but do not infer a hardware cause or
change storage behavior without a reproducer.

## Acceptance

- [x] Controller regression covers pending, success, failure and notice lifetime.
- [x] Focused export checks and GUI development build pass.
- [x] Native visual check, or explicit limitation, recorded.

## Results

2026-12-16, PR #66:

- Controller regression: `app::tests::read_only_originals_and_saved_project_survive_local_analysis_and_destination_retry` covers pending, success, failure, the notice surviving other status messages, and opening a project clearing it; `new_project_cancels_preview_clears_workspace_and_preserves_saved_files` covers a new project clearing it.
- Focused tests through `scripts/resource-guard.ps1`: `cargo test --lib` filtered to those two tests plus `export`: 10 passed, 0 failed. CI (`scripts/check.ps1`, full build and tests) passed on windows-x64, linux-x64, macos-x64 and macos-arm64.
- Native visual check: not done. Limitation accepted by the owner on 2026-12-16: no window-automation tool was available, and the owner chose test proof over handing over the desktop. The tests render `app.view()` in both notice states but do not inspect pixels.

## Comments

2026-12-16: Recovered from `origin/wip/development-snapshot-2026-12-16`
(commit e07f452). That snapshot implemented this ticket on the pre-refactor base
f7284da and recorded it done, but it never reached `main`. Its SD-card finding
still stands as evidence: no failing SD hardware scenario was reproduced, ticket
51 already provides staged publication and contextual errors, and no storage
change was justified. The snapshot code is ported to `main`'s `ExportSession`,
not copied.
