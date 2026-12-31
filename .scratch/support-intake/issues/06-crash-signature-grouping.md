# Crash-signature grouping

Status: open
Readiness: ready-for-agent
Type: feature
Blocked by: 01, 05
Spec: [Support intake](../spec.md)

## Goal

The same crash does not become twenty issues. Reports carry a stable signature and triage points duplicates to the first issue.

## Scope

- Engine: finalize the crash signature from ticket 01 (stable across runs and versions where the crash site is unchanged; based on error class/panic message kind and application stack frames, not memory addresses). Show it in the bundle manifest, the copied report and the prefilled issue title/body (e.g. `[crash:<signature>]`).
- GitHub Action (extend ticket 05's action): on new issues containing a crash signature, search open issues for the same signature; if found, add a duplicate comment linking the first issue and a label (e.g. `duplicate-crash`), leave the issue open unless the owner closes it; never close automatically.
- Keep an index/label fallback that works without search API limits (e.g. search via GitHub API with `in:body` query and error handling).
- Tests: signature stability across runs/distinct sites (engine), action script dedup behavior with mocked issue lists, no duplicate comment on second edit.

## Acceptance

- [ ] Same crash gives the same signature across runs; different crash sites differ; addresses/timestamps do not change it.
- [ ] New issue with a known signature gets one duplicate comment and label; a novel signature gets none.
- [ ] Signature appears in bundle manifest and copied report.
- [ ] Focused tests pass; workflow valid; record evidence in ticket.
