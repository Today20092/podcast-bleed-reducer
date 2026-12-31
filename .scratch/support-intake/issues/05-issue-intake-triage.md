# Issue intake and triage automation

Status: open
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

- [ ] Bug form asks for steps, expected, actual first, then bundle/signature with privacy note and fallback.
- [ ] Action labels new bug issues by stage and requests missing fields once; tests for the action script pass locally.
- [ ] Labels exist (documented list the owner creates or a small setup script) and docs agree with the form and the app.
- [ ] Workflow YAML is valid; record checks in ticket.
