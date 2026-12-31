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

- [ ] The version is 2.1.0 everywhere the package reads it, with new release notes. The 2.0.0 notes stay available.
- [ ] The receiver accepts every report the app can send.
- [ ] In the packaged app: open Report a problem, the crash banner and Automatic error reports, and deliver a report of a real failure to the receiver.
- [ ] `check.ps1 -Local`, `blood-ui/check.ps1`, `package.ps1` and `check-package.ps1` pass.
- [ ] After approval: tag, verify the GitHub draft package, publish, merge the download update.

## Comments
