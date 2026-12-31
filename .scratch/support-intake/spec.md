# Support intake: report, bundle, crash capture and triage

Status: draft, 2026-12-31. Awaiting owner review before implementation.
Tracker: `.scratch/support-intake/issues` (`scripts/ticket.ps1 status -Tracker .scratch/support-intake/issues`)

## Owner request

On 2026-12-31 the owner asked for the tools most apps have to keep the app improving:

- start the GitHub repository and open issues from inside the app, report bugs, and capture crashes;
- a local zip package the user can create and share;
- the owner accepted suggestions 1 to 6 in rank order, plus the crash and feedback approach used in [T3 Code](https://github.com/pingdotgg/t3code).

The work is split into seven tickets. Rank order is the owner's order of value; implementation order follows dependencies (01 first).

## What the app has today

- Help menu → **GitHub** and **Report a bug** open the GitHub repo and issue chooser; **Copy version info** copies version, platform, graphics backend/adapter, window scale (`src/app.rs`, `version_info_with_graphics`).
- `.github/ISSUE_TEMPLATE/bug-report.yml` asks for steps, expected, actual, version, platform, installation, stage and optional context. It states "No diagnostic export is currently available".
- No logs, no crash records, no breadcrumbs, no zip bundle, no automatic error reporting.
- CleanSlate 2.0 on Windows ships the Blood window over the Rust engine (`blood-ui/` calling `crates/engine-ffi/`); the Iced window in `src/` is kept for Mac/Linux builds and tests.
- The app stores state under the platform `LOCALAPPDATA/CleanSlate` folder (`src/storage/paths.rs`).

## What T3 Code does (reference, checked 2026-12-31)

Source: `pingdotgg/t3code` on `main` (`docs/user/telemetry.md`, `apps/server/src/feedback/`, `apps/server/src/observability/DefectReporter.ts`, `packages/shared/src/telemetryScrub`).

| Idea | How T3 does it | What CleanSlate takes |
| --- | --- | --- |
| Privacy levels | Off / Minimal (default) / Full; Off stops usage events, error reports and agent feedback, drops the queue. | **No usage telemetry.** Only an opt-in crash-report setting in ticket 07, Off by default. |
| Defect report content | At Full, a defect reports only error class and application stack frames; the message and stack stay local. | Same rule for any shared crash signature or error report. |
| Agent feedback | `t3_feedback` tool lets an agent file a report; user sees a card and approves Send; Automatic omits conversation and text. Local store, `t3 feedback list`. | No in-app agent today. CleanSlate copies the **approval card** idea: the user previews the report before anything is sent, and reports stay local until they choose GitHub or save. |
| Mobile crash reports | Local crash log; user copies or shares it; review before sending. | Ticket 03 next-launch prompt plus a local crash record. |
| Scrubbing | Shared scrubber caps text and removes paths/identifiers before storage. | Ticket 01 redaction rules; ticket 02 tests with realistic private paths and names. |

CleanSlate has no server to receive automatic reports. Ticket 07 prepares the setting and local record; delivery stays disabled until the owner chooses a receiver.

## Problem

When something fails, the user has to describe version, platform, what they did and what broke, and the owner has no log, crash record or error text to work from. The bug form asks for details nobody can find in the app, and there is no way to attach evidence without also risking private paths and recording names.

## Design rules

- **Pull, not push.** Nothing leaves the machine unless the user chooses to copy, save or open GitHub.
- **Redact before writing.** Logs, breadcrumbs, crash records and bundles never contain audio, project names, recording names, usernames, home or project paths, or file contents. Paths become placeholders such as `<recording>`, `<project>`, `<user>`. Realistic-sensitive-fixture tests prove it.
- **Repro outranks logs.** The report asks steps, expected and actual first; the bundle supplements them.
- **Degrade gracefully.** A broken engine, corrupt project or missing graphics info must not stop the bundle from being made. Startup failures before the window opens still write a crash record.
- **One owner.** The Rust engine owns diagnostics (log, breadcrumbs, crash record, redaction, bundle, signature). Front ends only call it. No parallel implementation in Blood UI.
- **Small and bounded.** Log and breadcrumb ring buffers have fixed caps; bundles are text-only zips with size limits; old records are pruned.
- **Existing entry points win.** Reuse Help menu / Report a bug / Copy version info, the existing issue forms, the existing storage paths and the `issue-tracker.md` public-intake rule.

## Project layout

| Piece | Where | Owner ticket |
| --- | --- | --- |
| Log, breadcrumbs, panic/startup crash record, redaction, pruning | Rust engine (`src/support/` or a small module wired into `src/lib.rs` and engine start) | 01 |
| Signature (fingerprint) | Same module | 01 or 06 |
| Diagnostic bundle zip + preview | Same module, exposed as CLI and engine call | 02 |
| Next-launch prompt and startup-failure path | Engine state marker + Blood UI prompt; CLI fallback | 03 |
| Report a problem form and GitHub handoff | Blood UI (`blood-ui/main.blood`, `main_tests.blood`, `engine.blood`) through `crates/engine-ffi/`; Iced menu keeps its existing links | 04 |
| Bug form, labels, triage Action | `.github/` | 05, 06 |
| Opt-in error report setting | Engine + Blood UI + docs | 07 |

## Tickets

| # | Ticket | Owner suggestion | Blocked by |
| --- | --- | --- | --- |
| 01 | [Diagnostic core: redacted log, breadcrumbs and crash record](issues/01-diagnostic-core.md) | 4 (foundation) | none |
| 02 | [Diagnostic bundle zip with preview](issues/02-diagnostic-bundle.md) | 2 | 01 |
| 03 | [Crash recovery prompt and startup-failure path](issues/03-crash-recovery-prompt.md) | 3 | 01, 02 |
| 04 | [In-app Report a problem flow](issues/04-report-problem-flow.md) | 1 | 02 |
| 05 | [Issue intake and triage automation](issues/05-issue-intake-triage.md) | 5 | none |
| 06 | [Crash-signature grouping](issues/06-crash-signature-grouping.md) | 6 | 01, 05 |
| 07 | [Opt-in automatic error reports (T3-style)](issues/07-opt-in-error-reports.md) | T3 reference | 01, 02, 06 |

## Out of scope

- Usage analytics, session replay, user IDs, automatic agent feedback in the app.
- Audio, screenshots or project files in the bundle.
- A CleanSlate server or relay. Ticket 07 stops at the local record and a configured receiver setting.
- Changing release, signing or updater policy.

## Verification

Every ticket lists its own checks. Code tickets follow `AGENTS.md`, run `scripts/check.ps1 -Local` (or the focused mode while editing), and end with a PR. Workflow-only tickets (05, 06 Action) validate the workflow YAML and test label/dedup logic locally where possible. Redaction and bundle tests use a realistic sensitive fixture (paths, names, usernames) and assert both presence of useful evidence and absence of private data.
