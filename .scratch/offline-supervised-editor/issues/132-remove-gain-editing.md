# Remove gain editing

Status: done
Assignee: t3/b96427c2-3a9d-4e10-9cd1-880f7d84bdeb
Implementation readiness: ready-for-agent
Type: feature
Blocked by: none

## Scope

Owner decision, 2026-12-16: CleanSlate no longer needs gain editing. Remove it from the UI and code: the "Edit gain points" mode, gain points, selected-range and point gain edits, their commands, shortcuts and undo/redo, and the Preserve and Attenuate protections (treated as part of gain editing). Remove the code, tests and docs that only serve these.

Keep automatic gain envelopes, the attenuation, fade and gap dials and their undo, speaker examples and their undo, Solo, and audition and export sharing one envelope evaluation.

This supersedes the earlier invariant that manual gain edits and protections survive reanalysis, save and reopen, and part of [ADR-0006](../../../docs/adr/0006-offline-supervised-editable-envelopes.md).

## Acceptance

- [x] No gain-editing UI, command or shortcut remains.
- [x] A project with manual edits or protections opens, is backed up untouched before its first overwrite, and the user is told in plain words. A test covers this.
- [x] The matching checks in VERIFICATION.md pass.

## Release note

Removing a saved-data feature is incompatible under [releasing](../../../docs/releasing.md#versioning-and-stability). The next release version needs the owner's decision. No version was changed.

## Comments

2026-12-16 results: `scripts/check.ps1 -Local` passed on Windows (fmt, strict Clippy, headless check, script checks, 437 tests in the all-targets pass with 0 failed and 20 ignored, ownership-model tests). `manual_gain_edits_from_older_releases_are_backed_up_before_the_first_overwrite` covers the backup. Not run: a hands-on GUI pass, audition by ear, and macOS or Linux.
