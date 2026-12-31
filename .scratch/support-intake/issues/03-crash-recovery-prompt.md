# Crash recovery prompt and startup-failure path

Status: done
Assignee: t3/406caed8
Readiness: ready-for-agent
Type: feature
Blocked by: 01, 02
Spec: [Support intake](../spec.md)

## Goal

When the app closed unexpectedly, the next launch offers to report it with the evidence ready. When it fails before the window opens, the user can still get a bundle and open an issue.

## Scope

- Write an "app running" marker at startup and clear it on a clean exit. If the marker is present on the next start, show one non-blocking prompt: "CleanSlate closed unexpectedly last time. Report it?" with actions to create/open the report flow (ticket 04) preloaded with the latest crash and bundle, or dismiss.
- Crash-loop protection: if the app crashed repeatedly in a short window, show the prompt at most once per crash signature/version until a newer crash appears; never block startup or trap the user in a loop.
- Startup failures before the GUI exists (e.g. installation lock failure, fatal init error): write a crash record to the diagnostics folder; on the next successful launch the unexpected-exit prompt offers it. Provide the CLI bundle path from ticket 02 as the documented fallback.
- Prune old markers/crashes so stale records do not prompt forever.
- UI entry: the prompt is shown in the shipped Blood window (and the Iced window if it already has a simple dialog surface; otherwise engine + Blood only and note it). Keep the prompt dismissible and never blocking playback/project loading.
- Tests: unexpected-exit marker detection, clean-exit clears marker, prompt shown once, crash-loop suppression, startup failure recorded, dismissal persists.

## Acceptance

- [x] Simulated crash (marker left) shows one report prompt on next start; clean exit does not.
- [x] Repeated crash does not nag on every launch.
- [x] Startup failure before window writes a record that the next launch offers.
- [x] Focused tests and `scripts/check.ps1 -Local -Fast` pass; Blood screen check passes if UI changed.

## Comments

Implemented 2026-12-31 in `src/support/recovery.rs` (engine single owner): `running.json` written by `begin_run` and removed by `finish_clean`; next-launch detection uses the newest crash record key (signature + app version) or `unexpected-exit` + version when no crash exists; `recovery.json` remembers the key so the same crash/version prompts once until a newer signature/version appears; stale markers (>30 days) are pruned alongside existing crash pruning. `cs_open` records startup failures for invalid paths or panics and starts the session; `cs_close` clears the marker only when the engine reports a clean save/close. The Iced entry point records/clears the marker and records installation-lock and health-check startup failures, but shows no recovery dialog (window prompt is Blood only, per the ticket's accepted engine + Blood option).

FFI (`crates/engine-ffi/src/lib.rs`): `cs_recovery_prompt`, `cs_recovery_text` (question and redacted prefill) and `cs_recovery_act` (0 opens the report form preloaded with the crash text/stage and the newest crash in the bundle; 1 dismisses). Blood (`blood-ui/main.blood`, `main_tests.blood`, `engine.blood`): dismissible non-modal banner over the normal screen with **Report it** / **Dismiss**; preloaded report state; sample screen and tests. Docs updated in `docs/support-intake.md`. Also added a stable `rust_app::support::crash_record` fallback app frame when optimized Windows backtraces resolve no app frames, keeping the existing panic-record test reliable.

Checks run:
- `pwsh -NoProfile -File scripts/check.ps1 -Local -Test recovery` — 15 passed (7 new recovery unit tests plus matching existing tests).
- `pwsh -NoProfile -File scripts/check.ps1 -Local -Fast` — fmt, clippy and 364 lib tests passed (13 ignored).
- `cargo test -p cleanslate-engine` via `resource-guard.ps1` + `local-build-settings.ps1` — 1 passed (report FFI test extended for recovery prompt/text/action).
- `cargo clippy -p cleanslate-engine --all-targets -- -D warnings` via guard/local settings — passed.
- `cargo test -p rust-app --test support_report --test support_bundle` via guard/local settings — 5 passed.
- `blood-ui/check.ps1` could not copy its DLL because this shell sets `CARGO_TARGET_DIR=C:\cargo-target` while the script reads `target/debug`; ran its exact build + copy-up + `blood check` and `blood test` steps manually against the shared target: `blood check` ok, `blood test` 31 passed, 0 failed (including 2 new crash-recovery UI/state tests).
- `git diff --check` — clean.

Limitations: The Iced window does not show the recovery prompt (no simple non-blocking dialog surface; Blood only). The real Blood window crash/restart flow was not clicked through interactively here; covered by engine unit tests, FFI test and Blood headless screen/state tests. Save-dialog/crash-loop behavior on a real killed process is simulated in tests via marker/crash files.
