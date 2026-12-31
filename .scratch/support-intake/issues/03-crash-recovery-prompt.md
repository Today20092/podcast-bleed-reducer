# Crash recovery prompt and startup-failure path

Status: open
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

- [ ] Simulated crash (marker left) shows one report prompt on next start; clean exit does not.
- [ ] Repeated crash does not nag on every launch.
- [ ] Startup failure before window writes a record that the next launch offers.
- [ ] Focused tests and `scripts/check.ps1 -Local -Fast` pass; Blood screen check passes if UI changed.
