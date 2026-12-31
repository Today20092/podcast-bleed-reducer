# Diagnostic bundle zip with preview

Status: claimed
Assignee: t3/406caed8
Readiness: ready-for-agent
Type: feature
Blocked by: 01
Spec: [Support intake](../spec.md)

## Goal

Turn the local diagnostic record into one small zip the user can attach to a GitHub issue, after seeing exactly what it contains.

## Scope

- Bundle builder in the diagnostics module producing a zip (no audio, no screenshots, no project files, no raw paths) containing:
  - `manifest.json` or `manifest.txt`: app version/commit, OS/arch, installation type if known, bundle format version, timestamp (UTC), crash signature if a crash is included;
  - environment report reusing/extending the existing version info (version, platform, graphics backend/adapter, window scale, display refresh when available, unavailable fields marked unavailable);
  - `log.txt` (recent redacted log), `breadcrumbs.txt` (or json), `crash.txt` (latest crash, if any), `timings.txt` (recent analysis/export timings from breadcrumbs).
- Text preview of the bundle contents (same redacted text, not opaque binary) available to the UI and CLI.
- A CLI entry point on the engine binary to write a bundle to a chosen path and print the preview (e.g. `--diagnostic-bundle <path>`), so support is possible when the GUI will not start.
- Optionally include the latest crash record; never include more than the last one unless tiny and capped.
- Redaction tests must inspect the zip contents themselves (unzip in test) with the sensitive fixture from ticket 01; assert size caps and that manifest fields match what the issue template asks for.
- Document the bundle fields and how to make one without the app.

## Acceptance

- [ ] Building a bundle from a fixture state creates a valid zip with manifest, environment, log, breadcrumbs and crash files, under the size cap.
- [ ] Unzipped contents contain no private fixture paths, names or usernames.
- [ ] Preview text matches bundle text and is readable before saving.
- [ ] CLI writes the bundle and exits with clear success/failure codes; focused tests and `scripts/check.ps1 -Local -Fast` pass.
