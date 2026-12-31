# Issue intake and triage automation

Status: claimed
Assignee: t3/406caed8
Readiness: ready-for-agent
Type: feature
Blocked by: none
Spec: [Support intake](../spec.md)

## Goal

The GitHub issue forms and labels collect the right evidence with the bundle, and incoming issues get labeled and asked for missing facts without maintainer work.

## Scope

- Update `.github/ISSUE_TEMPLATE/bug-report.yml`:
  - replace "No diagnostic export is currently available" with a short instruction: Help → Report a problem → Save bundle, attach the zip; if startup fails, the folder/CLI fallback from `docs/support-intake.md`; privacy reminder (bundle is redacted, review before attaching);
  - add a field for the diagnostic bundle attachment/confirmation and optionally the crash signature;
  - keep steps/expected/actual first and required; keep existing fields consistent with ticket 02 manifest names.
- Update `design-feedback.yml`/`feature-proposal.yml` only where a link to Report a problem helps; keep blank issues allowed per `docs/agents/issue-tracker.md`.
- Labels: define area labels matching the app's stages (import/startup, playback, examples/analysis, editing/UI, saving, export, diagnostics) and triage labels from `docs/agents/triage-labels.md`.
- A GitHub Action on opened/edited issues: apply area label from the form's stage field when present; if steps/expected/actual or bundle confirmation is missing on a bug report, apply `needs-info` and post one polite checklist comment (no repeat spam on edits); remove `needs-info` when filled. Keep logic small and testable; put scripts in `.github/scripts/` with a test script.
- Document the triage flow and labels in `docs/agents/issue-tracker.md` (or a linked page) and keep the privacy wording identical to ticket 04's preview.

## Acceptance

- [x] Bug form asks for steps, expected, actual first, then bundle/signature with privacy note and fallback.
- [x] Action labels new bug issues by stage and requests missing fields once; tests for the action script pass locally.
- [x] Labels exist (documented list the owner creates or a small setup script) and docs agree with the form and the app.
- [x] Workflow YAML is valid; record checks in ticket.

## Comments

- 2026-12-31 (t3/406caed8): Updated `.github/ISSUE_TEMPLATE/bug-report.yml` (steps/expected/actual first and required, optional bundle confirmation checkbox, optional crash signature, privacy wording and `docs/support-intake.md` startup fallback; added the diagnostics stage option). Linked the bug form from `design-feedback.yml` and `feature-proposal.yml`; blank issues remain enabled. Added `.github/labels.json` (seven `area:*` labels and five triage labels), `.github/scripts/sync-labels.mjs` (owner runs `node .github/scripts/sync-labels.mjs` with `gh` auth to create/update them), `.github/workflows/issue-triage.yml` on `issues: [opened, edited]`, `.github/scripts/triage-issue.mjs` and `.github/scripts/test-triage-issue.mjs`. Documented the flow and label map in `docs/agents/issue-tracker.md`.
- Checks: `node --test .github/scripts/test-triage-issue.mjs` -> 9 tests pass (form order/labels, stage mapping, area relabel, missing fields, one comment dedup, needs-info removal, non-bug issues untouched, mocked runner end-to-end). All `.github/**/*.yml` parsed with PyYAML 6.0.5 via `uv run --no-project --with pyyaml python` -> all OK. `node --check` on the three scripts and JSON parse of `labels.json` -> OK. `pwsh -NoProfile -File scripts/test-ci.ps1` -> pass.
- Limitations: the workflow was not run on GitHub from this worktree; the runner test mocks the GitHub API. Labels must be created on the repository by the owner with the sync script. `docs/support-intake.md` is owned by another ticket and is linked assuming it exists. Privacy wording is the spec wording; align with ticket 04's preview wording when both land.
