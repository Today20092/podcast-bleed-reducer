# Release 2.1.0 with problem reports

Status: claimed
Assignee: t3/406caed8-163e-4659-94b7-4b64ff3a14ad
Implementation readiness: ready-for-agent
Type: release
Blocked by: none
Related: 129

## Scope

Prepare 2.1.0 from current `main`. It adds the [support intake](../../support-intake/spec.md) work of #120: Report a problem, the crash banner, the diagnostic bundle and automatic error reports. New compatible functionality makes this a minor version under the [versioning policy](../../../docs/releasing.md#choose-a-version). Windows only, like 2.0.0.

The owner authorized the preparation on 2026-12-31. Tagging and publication need a separate approval.

## Acceptance

- [x] The version is 2.1.0 everywhere the package reads it, with new release notes. The 2.0.0 notes stay available.
- [x] The receiver accepts every report the app can send.
- [x] In the packaged app: open Report a problem, the crash banner and Automatic error reports, and deliver a report of a real failure to the receiver.
- [ ] `check.ps1 -Local`, `blood-ui/check.ps1`, `package.ps1` and `check-package.ps1` pass.
- [ ] After approval: tag, verify the GitHub draft package, publish, merge the download update.

## Comments

### 2026-12-31 · Candidate

Found while testing the package, fixed here:

- Release packages have no symbols, so every shared crash report held the same placeholder frame. The frame now names the source line. Signatures do not change.
- The receiver refused frames over 300 characters and error classes over 40; the app sends up to 512 and 64. Fixed, tested and deployed (`aafeaebe`).
- #121 raised `vite-plus` without its core package, so the receiver no longer deployed. Both versions match again.
- The issue labels did not exist on GitHub. Created with `sync-labels.mjs`.
- Windows cannot draw `exclamationmark.bubble`; the report buttons use `bubble.left`.
- `tests/support_report.rs` had version 2.0.0 written in it.

Hands-on check of `dist/CleanSlate-2.1.0-windows-x64/CleanSlate.exe`, built from `64513844`, with separate application data:

- Report a problem, the crash banner (after a recorded failure and after a forced close) and Automatic error reports opened and worked with real mouse and keyboard messages. A normal close cleared the running marker.
- With Automatic on, the packaged engine library failed for real (`cs_open` with invalid text, called from a script). The next start of the app sent the report, and the receiver stored it with `crates/engine-ffi/src/lib.rs:131:9`. Both test reports were deleted afterwards.
- `--diagnostic-bundle` wrote a bundle without names, folders or the computer name.
- The fields of the GitHub link match the bug form. **Open GitHub issue**, **Save bundle** and **Copy report** were not clicked: they use the owner's browser, a system dialog and the clipboard. Tests cover them.

`check.ps1 -Local` passed on `ba86d897`. Not done: Windows Sandbox, listening, a two-hour session and a screen reader. `vp check` still reports three type-assertion lint findings in the receiver. A panic inside a dependency names no source line, because its path is redacted.
