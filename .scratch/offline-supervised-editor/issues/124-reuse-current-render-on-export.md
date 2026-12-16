# Reuse a current render on Export and hash each file once

Status: claimed
Assignee: t3/f2ee52a9-export-storage
Readiness: ready-for-agent
Type: bug
Blocked by: none

## Scope

From the 2026-12-16 repository audit, finding 5. One Export click always writes a new float render, even when the accepted render still matches the project. The render step and the delivery step then each hash every source with SHA-256, decode compressed sources for metadata, and hash the whole render again.

- Export reuses the accepted render when it is still current. The existing render state (`Project::render`, the render record snapshot and the export readiness check) decides this; no second staleness mechanism.
- When Export does render first, the delivery that follows does not hash a source or a rendered file again if its stamp is unchanged since the render hashed it.
- Safe exports hold: delivery still checks the render record, the report hash, the source stamps and the render generation before publishing. Audition and export keep one effective-envelope evaluation.

## Acceptance

- A test shows a second Export with nothing changed writes no new render and still delivers.
- A test shows a render followed by its delivery hashes each source and each rendered file once.
- Timing from a real export of synthetic audio, before and after.
- `scripts/check.ps1 -Local` passes.
