# Stop working storage from growing on every export and reopen

Status: claimed
Assignee: t3/f2ee52a9-export-storage
Readiness: ready-for-agent
Type: bug
Blocked by: none

## Scope

From the 2026-12-16 repository audit, finding 2. Each Export writes a full float render into `Work/<hash of project path>/renders/`, and no code deletes old renders. Opening a named project copies it to a new local session path, so its `Work/<hash>` and the analysis audio cache under it start empty on every reopen.

- After a render is accepted, delete render folders in the app's private `Work` storage that no current project points to. Never touch source folders, export destinations, or a folder another running CleanSlate might still use.
- Keep the analysis audio cache by source fingerprint under the storage root, so a reopened project reuses it, if that keying is safe.

## Acceptance

- A test shows that after a second accepted render only the accepted render folder remains, and that a recent folder of another process survives.
- A test or measurement shows a reopened project reuses decoded analysis audio.
- Disk numbers from a real export of synthetic audio, before and after.
- `scripts/check.ps1 -Local` passes.
