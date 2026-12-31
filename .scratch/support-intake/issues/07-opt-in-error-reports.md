# Opt-in automatic error reports (T3-style)

Status: done
Assignee: t3/406caed8
Readiness: ready-for-agent
Type: feature
Blocked by: 01, 02, 06
Spec: [Support intake](../spec.md)

## Goal

Prepare the T3 Code pattern for automatic error reports without changing CleanSlate's pull-not-push default: Off by default, previewed, minimal content, and a receiver chosen by the owner.

## Scope

- Setting in app settings/diagnostics: **Automatic error reports**: `Off` (default) / `Ask me` / `Automatic`. Off stops collecting/sending and drops any queued report. Ask me queues reports and offers them in the next-launch/report prompt for explicit approval.
- Content sent or queued matches the T3 defect rule: error class, crash signature, app frames, app version/commit, OS/arch. Never the panic message text, full stack, paths, usernames, project/recording names or user's form text. Show a preview of the exact payload in the setting.
- Delivery: disabled until the owner configures a receiver endpoint (HTTPS URL in a build/release setting or user setting). With no endpoint, `Automatic` behaves like `Ask me` (local only) and says so; no background network call to any third-party service. If the owner later picks a receiver (relay/OTLP-style), the same payload is posted with bounded retries and queue cap.
- Privacy docs: add a section to the diagnostics doc and issue template/README wording that automatic reports are off by default and what they contain. Env var or config override to force Off (e.g. `CLEANSLATE_ERROR_REPORTS=off` / `DO_NOT_TRACK=1`), matching T3's precedence idea.
- Tests: default Off, no network attempted when Off or unconfigured, payload contains only allowed fields with the sensitive fixture, queue drops on Off, preview equals payload.

## Acceptance

- [x] Setting exists and defaults to Off; changing it persists; Off drops queued reports.
- [x] Payload test proves no message text, stack, paths or names leave the machine.
- [x] No endpoint configured means local only and clear UI text; no third-party call is made.
- [x] Docs updated; focused tests and `scripts/check.ps1 -Local -Fast` pass; record evidence in ticket.

## Comments

Implemented 2026-12-31 (t3/406caed8) with the Rust engine as single owner:

- `src/support/error_reports.rs`: `ErrorReportSetting` (`Off` default / `Ask me` / `Automatic`) persisted with the local queue in `diagnostics/error-reports.json`; payload strictly limited to `error_class`, `signature`, `app_frames`, `app_version`, `commit` (optional), `os`, `arch` (no message, location, full backtrace, breadcrumbs, pid, timestamp, tag, paths, names or form text); queue cap 20; exact JSON preview equals the posted body; Off clears and refuses collection; env overrides `CLEANSLATE_ERROR_REPORTS=off` and `DO_NOT_TRACK=1` force Off, drop the queue, reject enabling and show the forced state; HTTPS-only receiver endpoint from build/runtime `CLEANSLATE_ERROR_REPORT_ENDPOINT`, release `package-manifest.json` `error_report_endpoint`, or user config `endpoint`; no default/third-party endpoint; Automatic without an endpoint is local-only like Ask me; delivery posts JSON with at most 3 attempts, never called when Off/Ask me/unconfigured; approval sends one queued report; automatic flush runs on launch in a background worker only when Automatic and configured.
- `src/support/mod.rs` and `recovery.rs`: crash records queue the sanitized payload after the crash record is written when the effective setting is not Off; pruning enforces queue caps and Off drops; launch starts the gated automatic flush.
- `crates/engine-ffi/src/lib.rs`: `cs_error_report_number` (effective mode, forced off, endpoint configured, queue count), `cs_error_report_set`, `cs_error_report_text` (exact preview / status or last action), `cs_error_report_act` (0 approve/send, 1 discard); recovery prompt/text/action also offer a pending queued report for review at next launch without changing the existing crash-prompt behavior.
- `blood-ui/engine.blood`, `main.blood`, `main_tests.blood`: error-report settings screen reachable from Report a problem (**Error reports**), Off / Ask me / Automatic choices, clear local-only no-endpoint and forced-off text, exact payload preview, queue count, **Approve and send** only when an endpoint is configured, **Discard queued**; sample screens and 2 new screen-rules tests.
- Docs: [support intake](../spec.md) → `docs/support-intake.md` Automatic error reports section, README Good-to-know bullet and bug-form privacy sentence.

Checks run:
- `pwsh -NoProfile -File scripts/check.ps1 -Local -Test error_reports` — 7 passed (default Off/persistence/queue drop, capped queue and allowed-fields payload with realistic private fixture, preview equals posted body + no-endpoint no-attempt, bounded automatic retries, env override logic, endpoint validation/status, discard).
- `pwsh -NoProfile -File scripts/check.ps1 -Local -Test env_overrides_force_off` — 2 passed, including integration test setting real `CLEANSLATE_ERROR_REPORTS=off` and `DO_NOT_TRACK=1` and proving queue drop/rejection.
- `pwsh -NoProfile -File scripts/check.ps1 -Local -Fast` — fmt, strict Clippy and 371 lib tests passed (13 ignored).
- `cargo test -p cleanslate-engine` via resource guard/local settings — 1 passed (FFI default Off, persistence, queue, exact preview fields/privacy, unconfigured approval not attempted, Automatic local-only text, queued recovery prompt, Off drop, invalid mode); `cargo clippy -p cleanslate-engine --all-targets -- -D warnings` — clean.
- `cargo test --test support_report --test support_bundle --test support_error_reports` via resource guard/local settings — 6 passed.
- Blood: built `cleanslate-engine` into the shared target and copied DLL/lib into `blood-ui/engine` (`blood-ui/check.ps1` reads `target/debug` while this shell uses the shared build cache), then `blood check` ok and `blood test` — 33 passed, 0 failed (including 2 new error-report screen/state tests).
- `node --test .github/scripts/test-triage-issue.mjs` — 14 passed.
- `git diff --check` — clean.

Limitations: The Iced window has no Automatic error reports screen yet; the setting is owned/persisted by the engine and shown in the shipped Blood window. There is no in-app endpoint entry field or network integration test against a real HTTPS receiver; payload/retry/queue delivery is tested with injected delivery closures, endpoint validation rejects non-HTTPS, and the actual `ureq` HTTPS POST path was not exercised against a live endpoint. The background automatic flush runs at launch (not immediately while the app stays open after a captured panic), and automatic delivery intentionally stops at the first failing report until the next launch or approval.
