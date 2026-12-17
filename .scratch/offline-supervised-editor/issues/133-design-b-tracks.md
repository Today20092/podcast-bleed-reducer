# Bring Design B to the desktop track lanes

Status: done
Assignee: t3/2e82a31c-762a-400e-be06-b4b9b56984fe
Implementation readiness: ready-for-agent
Type: feature
Blocked by: none

Start the approved desktop redesign with track identity and waveform hierarchy.
Use the Design B mock-up in .scratch/ui-redesign as the visual reference.

## Acceptance criteria

- Match each numbered header to its waveform in both themes, with readable names and explicit example status.
- Keep Solo, rename, source warnings, moving meters and the automatic gain curve. Leave audio and project data unchanged.
- Use proportional text for sound values and typed edits as requested by the owner.
- Check the palette and timeline tests, local checks and a synthetic desktop session.

## Comments

2026-12-17 — Tested source 24e01e1 with scripts/gui-dev.ps1 -BuildOnly.
Saved %LOCALAPPDATA%/CleanSlate/VerifiedBuilds/ticket-133-24e01e1/rust-app.exe
(SHA-256 3865E1F0888A0603A406034C895583E32F1A2AEF14AA9F218D1F9CD5B71E816D).
The two synthetic microphones analyzed automatically. Dark at 1360 × 860 and
light at 980 × 960 showed matched badges and peaks, example counts, Solo,
activity meters, reduction shading and gold curves. Forcing a compact window
to 1100 × 760 below the 900 logical pixel minimum crowded out the peaks.
Revisit shorter windows when replacing the inspector with the dock.

scripts/check.ps1 -Local passed (444 all-target tests plus one ownership test,
21 ignored), including palette contrast, cache invalidation and rename.
git diff --check passed. No listening check or manual source-error, keyboard
or enlarged-text exercise. The remaining Design B screens are separate work.
