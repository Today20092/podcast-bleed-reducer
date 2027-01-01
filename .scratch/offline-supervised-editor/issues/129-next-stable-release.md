# Ship the next stable release from main

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Readiness: ready-for-agent
Type: release
Blocked by: none
Related: 74

## Scope

Release current `main` as the next stable version. It replaces [74](74-stable-1.1-release.md), whose `v1.1.0` tag and draft identify October source. Follow [Releases](../../../docs/releasing.md) to choose the version and run the release.

The owner authorized promotion, tagging and publication of 2.0.0 as a manual Windows download. The new window has no updater. No private key was used.

## Acceptance

- [x] Choose the version under the versioning policy, and decide what happens to the old `v1.1.0` draft and tag.
- [x] Verify the final Windows package, checksum and self-check. Disclose physical checks that were not run.
- [x] Publish and verify the manual download. Descriptor signing does not apply to 2.0.0 per the December 30 decision.
- [x] Merge the generated download update and record the source and package identities.

## Comments

### 2026-12-31 · Stable release

- [#115](https://github.com/Today20092/podcast-bleed-reducer/pull/115) merged as `7ba64866`. Verified the README and deployed site link to the same 2.0.0 Windows ZIP and checksum. Mac and Linux still link to 1.0.0.

- [2.0.0](https://github.com/Today20092/podcast-bleed-reducer/releases/tag/v2.0.0) was published as latest from `f3bd17df5a347a6bd98966ef3e724a8382523a08` ([#112](https://github.com/Today20092/podcast-bleed-reducer/pull/112)). The [release job](https://github.com/Today20092/podcast-bleed-reducer/actions/runs/52907184880) passed. The manifest identifies a clean Windows x64 build.
- `CleanSlate-2.0.0-windows-x64.zip` is 16,066,974 bytes, SHA-256 `59dd7f7af6a62f646e79b297511045f79eb8c285d932c6f4e5acf86ebdfe9356`. The public ZIP, checksum and unsigned descriptor matched the downloaded draft byte for byte. The descriptor's manifest digest matched the extracted manifest.
- Tested `CleanSlate-2.0.0-windows-x64/CleanSlate.exe` from that ZIP. The native package check passed. Windows Sandbox with networking disabled reported PASS for offline inference, analysis, project save/reopen, render and cancellation. Verified the import screen opened.
- The tests used synthetic audio. No new hardware listening, interactive file selection, relinking, two-hour session or screen reader test on the final ZIP. Overlapping quiet speech can still be suppressed. No Mac or Linux package for this release.
- [#114](https://github.com/Today20092/podcast-bleed-reducer/pull/114) shared both screenshots and the workflow artwork between the README and website.

### Preparation

- 2026-12-25 owner decisions: version 2.0.0, starting with `2.0.0-beta.1`. The unpublished `v1.1.0` draft was deleted (`gh release delete v1.1.0`); the `v1.1.0` tag stays. The owner asked for a beta first. This ticket stays open for the stable 2.0.0 release.
- 2026-12-26 draft built: tag `v2.0.0-beta.1` on `72f33e7` (release run 51899465496, all three package jobs and the draft step succeeded). The release is a draft prerelease and is not published. Downloaded files match their published SHA-256:
  - `CleanSlate-2.0.0-beta.1-windows-x64.zip` `e785046f95f75893d6ec5e49006f02fec8947dc1aa6048ad40f3ce7b8fd5832f`
  - `CleanSlate-2.0.0-beta.1-macos-arm64.dmg` `e0e5d8c08ed839757e6387725f39bf5f6048f0e3722a6a627d56adca6ed0105b`
  - `CleanSlate-2.0.0-beta.1-linux-x64.AppImage` `c07ba859722dded85d086d2527bd6a0ab9335b6343608cfde37bb3a3b88b3ca2`
  - The Windows descriptor `…windows-x64.zip.update.json` names the same ZIP hash and is unsigned.
  - The Mac package first failed to link (`___isPlatformVersionAtLeast`); PR #101 fixed it before the tag.
  - Not run: clean offline Windows launch, Windows Sandbox smoke test, import/audition/save/export by hand, real-device playback, listening, and any hands-on Mac or Linux check. The packages passed only the automated self-checks in CI.
- 2026-12-30 owner decision: release 2.0.0 now with the Blood window, "update the README, … update the repository, merge everything", and update the pictures. Windows only. No public version has an updater and the new window has none, so 2.0.0 needs no signature: the unsigned descriptor stays with the draft files and nothing reads it.
- 2026-12-30 candidate `c593ff7b`, before the speed work is merged:
  - `scripts/check.ps1 -Local` passes. `scripts/test-ci.ps1`, `test-release-status.ps1` and `test-packaging.ps1` pass. Website: 4 tests, `astro check` and build pass.
  - `scripts/package.ps1 -Version 2.0.0` makes a 17 MB ZIP and `check-package.ps1` passes. Unzipped with only `System32` on the path, the self-check passes. The program has the icon, version 2.0.0 and no console window.
  - Windows Sandbox without network and graphics card: the self-check passes and the window opens (`scripts/sandbox-smoke.ps1` now saves a picture of it).
  - Real window with a synthetic three-person podcast (computer voices): the analysis found 10 examples and one track per person. C moves the play line to the mouse, holding it follows, letting go stops. That costs 4 % of one core when stopped and 14 % while playing.
- 2026-12-30 Windows CI on `17552c3e`: reproduced the missing `abi` receipt with an empty Blood cache. The shared PR and release installer now runs `blood pkg fetch` in `blood-ui`. Tested the installer with a fresh cache and the pinned 0.0.25 ZIP. It verified 11 packages without changing `package.lock`. `blood check`, all 26 window tests and `scripts/test-ci.ps1` passed. Separate follow-up outside the CI fix: `blood lint` flags the existing empty string fallback for malformed UTF-8 in `engine_text`.
- 2026-12-30 pre-release fixes on top of `69b51c64`: require a successful recovery save even after failed analysis, report export and folder errors, cancel an in-progress export, and return to listening after success. Five engine tests passed with `scripts/check.ps1 -Local -Test app::engine::tests`, including a failed save and retry, cancelled render, blocked destination, second export and missing folder. All 27 Blood interface tests passed, including controls at 960 × 540. The separate Iced build passed with `scripts/gui-dev.ps1 -BuildOnly`.
- 2026-12-30 integrated candidate `9e3b9430`: `scripts/check.ps1 -Local` passed. The all-targets run had 507 passes and 28 ignored tests, including opt-in measurements. The ownership model passed its separate test. Both import regressions, failure before a late Cancel and cancellation without partial output passed. The Blood check, 27 interface tests and the rebuilt executable's offline self-check passed. Inspected the saving and saved screens at 960 × 540. The [engine comparison](../../../docs/research/engine-waits-2026-12-30.md) found identical WAVs across both builds on the three-track session. No new physical listening test. Final GitHub package verification is still pending.
- 2026-12-31: the local Windows ZIP from `933a1cd8` passed package checks after bundling the pinned Tear repository's shared MIT license. Verified the ZIP SHA-256 `9aacd2173fcdd46828709f8e6936279a1e53bb1953883060cd35c52f20ae7b69`, the three notices and the extracted app with only System32 on PATH. Tested executable in this checkout: `dist/CleanSlate-2.0.0-windows-x64/CleanSlate.exe`.
- 2026-12-31 owner direction: do not wait for hosted Mac checks. Keep Windows and Linux in PR checks and direct Mac reports to the bug form. The Apple Silicon probability comparison on `933a1cd8` differed by at most 0.000000328 on the first reported track. The manual Mac test now allows 0.000001 absolute error and requires the same default threshold decision. Other targets retain bit equality. No runtime changes. `scripts/test-ci.ps1` passed with the two required platforms. The revised test has not been run on Mac.
