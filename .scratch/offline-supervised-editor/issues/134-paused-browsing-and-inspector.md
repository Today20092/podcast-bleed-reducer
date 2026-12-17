# Browse while paused and simplify the inspector

Status: done
Assignee: t3/2e82a31c-762a-400e-be06-b4b9b56984fe
Implementation readiness: ready-for-agent
Type: feature
Blocked by: none

Owner feedback on Design B. Keep Catch up selected while browsing paused,
reveal an offscreen playhead on Play, preserve Lock and active following.
Replace repeated example actions with icons and hints, streamline the sound
controls and remove routine instructions. Preserve errors and recovery actions.
Verify with a paused pan regression, local suite and synthetic desktop checks.

## Verification

2026-12-17 — The paused pan test reproduced the snap back to zero before
the fix. scripts/check.ps1 -Local passed (446 all-target tests plus one
ownership test, 21 ignored), including pan release, cancellation, Play from
either side and Lock. The final -Local -Fast run passed with 289 tests.

Built 6723278 via scripts/gui-dev.ps1 -BuildOnly and saved
%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/ticket-134-6723278/rust-app.exe
(SHA-256 1783C96B4B0CA468F9A399D5C25E164E96E0544EAC09D20B62A78E70E85469C9).
In a synthetic two-mic Windows session, four expanded rows fit at 1380 × 1050.
With Catch up on, wheel zoom and middle pan left 0.9–2.2 s visible while
stopped at zero. Play immediately revealed the cursor in 0–1.3 s.
Checked dark on this build and both themes on 7c2dc0a. No listening,
Ctrl+wheel or enlarged-text check.
