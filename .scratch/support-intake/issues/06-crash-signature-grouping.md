# Crash-signature grouping

Status: claimed
Assignee: t3/406caed8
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

- [x] Same crash gives the same signature across runs; different crash sites differ; addresses/timestamps do not change it.
- [x] New issue with a known signature gets one duplicate comment and label; a novel signature gets none.
- [x] Signature appears in bundle manifest and copied report.
- [x] Focused tests pass; workflow valid; record evidence in ticket.

## Comments

- 2026-12-31 (t3/406caed8): Finalized signature v2 in `src/support/mod.rs`: SHA-256 of version family, error class, normalized site, normalized application frames and normalized message kind (long digit runs, timestamps, `0x` addresses, `::h...` symbol hashes and `.llvm.` suffixes normalized out). Added `crash_tag` (`[crash:<signature>]`) and `issue_prefill(title, body, signature)` for prefilled issue titles/bodies. Bundle `manifest.json` now includes `crash_tag` alongside `crash_signature`; `crash.txt` prints `Signature: [crash:<signature>]`; `DiagnosticBundle::preview()` (copied report/preview text) starts with `Crash signature: [crash:<signature>]` and exposes `signature()`.
- Extended `.github/scripts/triage-issue.mjs`: detects signatures from `[crash:<sig>]` in title/body or the crash signature form field; searches open issues via `/search/issues` (`is:issue is:open in:title,body`), falls back to listing open issues when search fails or is rate-limited, links the lowest-numbered matching open issue with one `<!-- cleanslate-triage:duplicate-crash -->` comment and the `duplicate-crash` label, skips repeat comments/searches on edits, and never changes issue state or closes anything. Added `duplicate-crash` to `.github/labels.json`; updated workflow comment, `docs/support-intake.md` and `docs/agents/issue-tracker.md`.
- Tests: `node --test .github/scripts/test-triage-issue.mjs` -> 14 passed (form/labels, signature extraction, duplicate planning with PR/closed/self cases, runner duplicate once + no close, search-failure fallback to open issue listing, novel signature no-op). `pwsh -NoProfile -File scripts/check.ps1 -Local -Test signature` -> 4 passed (stable across runs/distinct classes, address/timestamp/hash independence, distinct sites/frames/message kinds, tag/prefill). `pwsh -NoProfile -File scripts/check.ps1 -Local -Test bundle` -> 5 passed (bundle manifest `crash_tag`, `crash.txt` signature tag, preview tag, CLI preview). `pwsh -NoProfile -File scripts/check.ps1 -Local -Fast` -> fmt, clippy and 354 lib tests passed (13 ignored). `node --check` on both scripts, JSON parse of `labels.json`, and all `.github/**/*.yml` parsed with PyYAML -> OK.
- Limitations: the workflow and search API were not run against GitHub from this worktree (mocked runner tests). The in-app Report a problem UI/prefilled URL (ticket 04) is not present yet; it should call `issue_prefill`/`crash_tag` in the engine. Signature now uses v2 with normalized frames/message, so crash records made before this change have different signatures.
