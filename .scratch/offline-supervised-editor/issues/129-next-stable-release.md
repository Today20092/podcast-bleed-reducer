# Ship the next stable release from main

Status: open
Readiness: ready-for-human
Type: release
Blocked by: none
Related: 74

## Scope

Release current `main` as the next stable version. It replaces [74](74-stable-1.1-release.md), whose `v1.1.0` tag and draft identify October source. Follow [Releases](../../../docs/releasing.md) to choose the version and run the release.

Each step needs the owner's authorization for this release: promotion, tagging and publishing. The owner signs the Windows descriptor privately in their own terminal. The private key and its password never enter the repository, CI or an agent session.

## Acceptance

- [ ] Choose the version under the versioning policy, and decide what happens to the old `v1.1.0` draft and tag.
- [ ] Verify the final native packages, checksums and the Windows package self-check. Disclose physical checks that were not run.
- [ ] The owner signs the exact checked Windows descriptor. Verify the pinned key and publish all verified assets.
- [ ] Merge the generated download update and record the source and package identities.

## Comments

- 2026-12-25 owner decisions: version 2.0.0, starting with `2.0.0-beta.1`. The unpublished `v1.1.0` draft was deleted (`gh release delete v1.1.0`); the `v1.1.0` tag stays. The owner asked for a beta first. This ticket stays open for the stable 2.0.0 release.
- 2026-12-26 draft built: tag `v2.0.0-beta.1` on `72f33e7` (release run 51899465496, all three package jobs and the draft step succeeded). The release is a draft prerelease and is not published. Downloaded files match their published SHA-256:
  - `CleanSlate-2.0.0-beta.1-windows-x64.zip` `e785046f95f75893d6ec5e49006f02fec8947dc1aa6048ad40f3ce7b8fd5832f`
  - `CleanSlate-2.0.0-beta.1-macos-arm64.dmg` `e0e5d8c08ed839757e6387725f39bf5f6048f0e3722a6a627d56adca6ed0105b`
  - `CleanSlate-2.0.0-beta.1-linux-x64.AppImage` `c07ba859722dded85d086d2527bd6a0ab9335b6343608cfde37bb3a3b88b3ca2`
  - The Windows descriptor `…windows-x64.zip.update.json` names the same ZIP hash and is unsigned.
  - The Mac package first failed to link (`___isPlatformVersionAtLeast`); PR #101 fixed it before the tag.
  - Not run: clean offline Windows launch, Windows Sandbox smoke test, import/audition/save/export by hand, real-device playback, listening, and any hands-on Mac or Linux check. The packages passed only the automated self-checks in CI.
