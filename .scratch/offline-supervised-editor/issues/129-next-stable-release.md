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
