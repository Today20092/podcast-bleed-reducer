# Opt-in automatic error reports (T3-style)

Status: open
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

- [ ] Setting exists and defaults to Off; changing it persists; Off drops queued reports.
- [ ] Payload test proves no message text, stack, paths or names leave the machine.
- [ ] No endpoint configured means local only and clear UI text; no third-party call is made.
- [ ] Docs updated; focused tests and `scripts/check.ps1 -Local -Fast` pass; record evidence in ticket.
