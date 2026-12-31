# Releases

This page owns versions, release channels, candidates and publication. [Branch and build workflow](branch-workflow.md#when-github-makes-packages) owns what triggers each package build.

Preparing a release needs a release ticket. Promotion, tagging and publication each need the owner's authorization for that release.

## Release channels

Desktop releases use `vVERSION` tags, with the version from `Cargo.toml` and `Cargo.lock`, and the [portable-release.yml](../.github/workflows/portable-release.yml) workflow.

The release list also holds `smart-gate-v0.1.0`, a preview of a [paused plugin](product-workspaces.md). Keep it as a prerelease so that GitHub marks a desktop release as **Latest**. Find the current desktop release by its tag:

```powershell
gh release list --limit 100 --json tagName,isDraft,isPrerelease,publishedAt --jq '[.[] | select(.tagName | test("^v[0-9]"))]'
gh run list --workflow portable-release.yml --limit 5
```

Run these before preparing a release. A draft or a running release belongs to another task, so leave it alone. The version in `Cargo.toml` can be ahead of the published one while a draft waits. The app's update check and the README download table read only desktop `v` tags.

## Desktop packages

| Build system | Package | Target |
| --- | --- | --- |
| Windows x64 | `CleanSlate-VERSION-windows-x64.zip` | Windows 11, x86-64-v3 CPU |
| Mac Apple Silicon (paused) | `CleanSlate-VERSION-macos-arm64.dmg` | macOS 13+ |
| Ubuntu 24.04 x64 (paused) | `CleanSlate-VERSION-linux-x64.AppImage` | x86-64-v3 CPU, glibc 2.39+, desktop and audio system |

**From 2.0.0, releases are for Windows only** (owner, 2026-12-30). The package holds the [Blood window](../blood-ui/README.md) and the engine as `cleanslate_engine.dll`. Mac and Linux keep their 1.0.0 downloads until that window is checked there. `scripts/package.ps1` still builds the Iced window on both. CI tests Windows and Linux. Mac checks are manual while Mac releases are paused.

Each download has an adjacent `.sha256` file. Replace `VERSION` with the Cargo
version without `v`. Windows needs the bundled DLLs; Mac bundles its support files
inside `CleanSlate.app`; Linux bundles them inside the AppImage. Analysis needs no
runtime model download. Windows is unsigned; Mac is ad-hoc signed, not notarized.

On 2026-12-16 the owner dropped Intel Macs (`x86_64-apple-darwin`) to adopt `ort`
2.0.0-rc.15, whose prebuilt ONNX Runtime no longer ships for Intel macOS and needs an
x86-64-v3 CPU (AVX2: Intel Haswell, AMD Zen or newer) on Windows and Linux.
v1.0.0 is the last release with a `macos-x64` package. The same `ort` release links
against glibc 2.38+ and a newer libstdc++, so Linux packages now build on Ubuntu 24.04
and need glibc 2.39+ (Ubuntu 24.04 or newer); v1.0.0 is the last release for Ubuntu 22.04.

## Versioning and stability

The desktop app has been stable since 1.0.0, which the owner accepted on 2026-10-22.

Stable means we recommend and maintain the documented workflow: import synchronized microphone tracks, provide speaker examples, analyze, audition, save the project, and export processed audio. It does not promise perfect detection on every recording. Keep listening review, aligned-input requirements, known sound limitations, signing status and platform-specific testing evidence visible. Package CI success and hands-on desktop/audio qualification are separate evidence. Formal independent comparisons and whole-session benchmarks remain unestablished.

### Choose a version

Use [Semantic Versioning 2.0.0](https://semver.org/). For this desktop application, the public compatibility contract is the documented workflow and supported inputs/exports, existing saved projects, speaker examples and persisted preferences. Preserve these across compatible updates; migrate stored data safely when its representation changes. Internal format or implementation changes alone do not require a major version when compatibility is preserved. Compatibility does not promise identical reanalysis results after a documented algorithm fix or improvement; preserve saved speaker examples and explain consequential sound changes.

**Decision for 2.0.0 (owner, 2026-12-25 and 2026-12-30):** removing gain editing on 2026-12-16 is an incompatible change, so the version is 2.0.0. `2.0.0-beta.1` stayed a draft, and the owner chose to release 2.0.0 directly with the new window. Its release notes carry the [recovery steps](effective-envelopes.md#projects-with-manual-gain-edits). 1.1.0 was never published: the owner deleted its draft on 2026-12-25 and kept the `v1.1.0` tag as history, so that number is not reused.

| Change | Version after 1.0.0 | Selection rule |
| --- | --- | --- |
| Compatible bug fix or small UI refinement | `1.0.1` | Existing functionality and saved data remain usable. |
| Compatible new functionality | `1.1.0` | New capabilities preserve the compatibility contract. Reset patch to zero. |
| Incompatible change | `2.0.0` | A deliberate break to the contract requires a major version, migration/recovery guidance and release notes. Reset minor and patch to zero. |

Choose the highest required increment in the batch. Documentation-only changes can accompany the next release without creating an application release. Stable versions have no suffix. Use `-alpha.N` for an incomplete experimental candidate, `-beta.N` for a workflow ready for broader testing, and `-rc.N` for a stable-release candidate awaiting final verification. These labels describe the candidate's readiness; they are not mandatory stages. Stable does not mean development stops or that future polish requires a major version.

### Per-release checklist

Copy this into the release ticket and record actual results and omissions. It applies to each owner-authorized release; it is not a feature backlog or a request to rebuild published packages. Owner-closed 14 and retired 15/25 are historical evidence, not tickets to reopen.

- [ ] Identify the intended source commit/version and tested build. Run the appropriate current source/package checks; retain checksums, dependency/model notices and truthful platform/support limits.
- [ ] Verify the actual downloaded final package in clean offline Windows: launch, embedded inference, interactive import/audition, save/reopen/relink and validated export. Exercise supported codecs/rates and advertised session limits as appropriate for the change; distinguish synthetic self-checks from physical use.
- [ ] Check real-device playback and applicable source/edit/cancellation/export safeguards. Reuse recorded GUI acceptance from 23; report unavailable checks and known limitations rather than claiming they passed.
- [ ] Verify each advertised native package on its own platform before making new platform-qualification claims. Existing experimental packages do not establish fresh cross-platform hardware acceptance.
- [ ] Get the owner's authorization for promotion/tagging/publication; keep alpha/stable wording aligned with actual evidence. Current owner acceptance does not claim frozen independent comparisons, whole-session benchmarks or absence of the known quiet-overlap limitation. A future benchmark project needs its own requested scope.

### Editor regression coverage

2026-10-22: the owner closed implemented GUI polish (23), adjustable shortcuts (41) and Catch up (42) after accepting the shipped application. The following retained checklists supply recurring, change-appropriate release coverage rather than open feature tickets. Unperformed checks are not passing evidence and do not require recreating the existing release.

- [GUI/import/playback checklist](../.scratch/offline-supervised-editor/issues/23-gui-frontend-polish.md#current-remaining-work--2026-10-20): contrast, themes, narrow/wide/enlarged text, focus and state coverage; import ordering/progress/cache/queue/cancellation/failure isolation; shortcut-reference readability; playback loops, perceived delay, clicks/dropouts and device recovery. This includes the unmet checks carried from 38/39/40.
- [Shortcut checklist](../.scratch/offline-supervised-editor/issues/41-adjustable-keyboard-shortcuts.md#acceptance-checks): labeling keys and repeat suppression, remapping/capture/conflicts, restart persistence and recovery, context/text ownership, Center/Lock, tooltip placement and the zoom/fit preference matrix.
- [Catch-up checklist](../.scratch/offline-supervised-editor/issues/42-playhead-catch-up-scroll.md#acceptance-checks): repeated catches and layer alignment, animation interruptions, middle-drag/reanchor/cancellation, mode overrides, narrow/wide/zoom/resize and recording bounds. The later persistent Catch up correction supersedes its original manual-pan-off policy.

Each original unchecked item and its recorded evidence remain in the linked closed ticket. Select relevant checks for a future change, record results in that change's ticket or release receipt, and report omissions honestly.

## Prepare a candidate

1. Finish the release ticket and review the diff. Exclude recordings, projects,
   caches, private captures and build artifacts. Keep approved documentation screenshots.
   Update `Cargo.toml` and `Cargo.lock` to the same unused version selected using
   the policy above. Update the release notes and current README and help wording,
   and keep earlier notes, tags and receipts intact. The packaged README substitutes
   version and platform from the build; do not hard-code a version in that template.
2. Run `./scripts/check.ps1 -Local` for the shared Windows cache/profile, or
   `./scripts/check.ps1` in hosted/native packaging environments. Ignored tests must be
   accounted for separately; a green test command does not imply listening approval.
3. Commit the reviewed source and docs. Build from that commit:

   ```powershell
   pwsh -File scripts/package.ps1 -Version VERSION
   pwsh -File scripts/check-package.ps1 -Package dist/CleanSlate-VERSION-windows-x64
   ```

Run the same `pwsh -File scripts/package.ps1 -Version VERSION` command natively on
each target system. On Mac, set `MACOSX_DEPLOYMENT_TARGET=13.0` for all builds/tests.
On Ubuntu 24.04 install `libasound2-dev libdbus-1-dev libssl-dev pkg-config patchelf
desktop-file-utils libfuse2t64`. Install PowerShell 7 and the pinned Rust 1.101.0 compiler
on every build system. Cross-compiling is not a substitute for the native checks.

The script builds with `scripts/release.toml`. Windows packaging bundles Microsoft's
app-local C++ runtime DLLs from the licensed Visual Studio Build Tools installation,
collects dependency/model license texts, checks the exact file inventory and hashes,
and runs the shipped executable's offline analysis/save/reopen/render/cancellation
self-check. The download, SHA-256 file and internal build manifest identify the candidate.
The manifest's dirty flag covers application, build and documentation inputs;
local `.scratch` test reports and ignored recordings are outside that scope.
Inspect PE imports after dependency changes: every non-system DLL must be included.
If a dependency adds a redistributable DLL, package and license it before publishing.

Mac packaging writes `Info.plist`, rejects unresolved non-system dylibs, ad-hoc
signs the `.app`, builds a DMG, then mounts it read-only and checks that exact package.
It does not use an Apple Developer ID or notarization. Linux packaging downloads a
pinned, SHA-256-verified linuxdeploy tool, bundles linked libraries and their Ubuntu
copyright records, and creates an AppImage. Its extracted file inventory and the
actual AppImage offline self-check must both pass. The desktop, audio server and
graphics drivers remain system requirements.

`pwsh -File scripts/test-packaging.ps1` exercises package corruption, missing and
unexpected files, traversal, duplicate paths and download-link generation.
`check-package.ps1 -IntegrityOnly` checks files/hashes without starting an executable,
including packages for another OS. It does not replace the default native self-check.

## Test the extracted ZIP

Check the published ZIP's SHA-256, extract it into a fresh writable folder, and run
`scripts/check-package.ps1` against that extracted folder.

Use Windows Sandbox with networking disabled and only the candidate folder mapped
read-only. Map a separate empty results folder writable for the self-check report.
`pwsh -File scripts/sandbox-smoke.ps1 -Package <extracted-folder>` creates this
configuration and launches the self-check followed by the GUI. Inspect the report
in the newly created `.scratch/release-checks/sandbox/<run>/smoke.txt`; a launched
window alone is not a pass. Check `failure.txt` if the executable fails to start.
Run `CleanSlate.exe --package-self-check --report <results-path>` and require PASS.
Open the GUI, import synthetic/public test audio, label room tone and solo speech,
Analyze, save/reopen, audition and export. No Rust, Python, developer caches or model
downloads should be needed. If Sandbox is unavailable, record that check as pending
and use another clean Windows 11 x64 machine before publishing.

Then audition representative original/processed/removed audio on the host, including
quiet wanted speech and overlap. Record the candidate hash, OS, observations and
remaining limitations in the release ticket. The automated synthetic smoke test
verifies packaging mechanics; it does not establish real-recording audio quality.

## Build drafts on GitHub

Merge the release PR into `main` after its checks pass and the owner approves. These
commands start a release, so run them only with the owner's authorization to tag this
version. Fetch `main`, confirm that `origin/main` is the reviewed commit, replace
`VERSION`, and check that the tag does not already exist before creating it:

```powershell
git fetch origin
git tag -a vVERSION origin/main -m "CleanSlate VERSION"
git push origin vVERSION
```

`.github/workflows/portable-release.yml` runs on version tags. It installs the pinned
compiler and Blood, runs checks/tests and packages on Windows x64. An upload job runs
only after that succeeds, then prepares a **draft release** with the download and its
checksum. Plain stable versions use
stable release notes and clear the prerelease flag; suffixed versions remain
prereleases with alpha notes. It never publishes
automatically. A rerun uploads
replacement assets to the existing draft; a published release is never overwritten.

Manual dispatch accepts `release_tag`. With **build_only** checked, it builds the
selected branch and saves workflow artifacts without creating/updating a release.
This is the default diagnostic mode. Uncheck it to rebuild an existing draft tag;
the workflow checks out that tag, so its build identity matches the release.
CI caches Rust dependencies and build outputs, including after a failed check,
and reports Windows application fault events if a test process crashes.
Playback preparation unit tests use a fixed output rate without sound hardware;
real device enumeration and listening still require a Windows GUI check.

Download and clean-test the actual GitHub packages before publication: their binaries can
differ from the local build. In GitHub's Releases page, review the draft's version,
assets, checksum and limitations. For stable versions, clear **Set as a pre-release**
and select it as the latest release; retain the prerelease flag for a suffixed
candidate. Publish only after package verification and owner authorization.
Then verify the public downloads and record the result in the release ticket.
Do not move a published tag or replace published assets; select the next version
under the semantic-versioning policy.

Test each Mac DMG on its matching architecture without build tools or caches. Open
the app through Finder, import test audio, Analyze, save/reopen, audition and export.
Test the Linux AppImage on a clean Ubuntu 24.04 desktop and a newer desktop, including
the normal executable launch and `--appimage-extract-and-run` fallback. Headless
CI self-checks verify analysis and delivery, not real sound-device playback.

Release notes must state the attached platforms, signing status, offline acoustic
workflow and any pending desktop/listening/performance checks. For stable versions,
complete the versioning policy's per-release checks, retain known
limits and identify actual package/hardware evidence without treating omitted
qualification as passing.

## Keep README downloads current

`.github/workflows/release-downloads.yml` updates only the README's marked download
table when a release is published, edited or deleted. It queries actual published
assets, including prereleases, and selects the newest available package and checksum
for each platform. Drafts and missing assets never produce download links. This
avoids GitHub's `latest/download` shortcut, which does not select alpha prereleases.
The workflow proposes that table through a PR to the default branch and explicitly
dispatches native checks. Merge the checked PR. It does not publish releases.

Use `pwsh -File scripts/update-downloads.ps1` to refresh the same table locally,
or dispatch **Update published download links** after changing release assets.

## Release history

These receipts record what was tested and published on their dates. They are not instructions.

- [1.1.0](research/stable1.1-release-receipt-2026-10-23.md), prepared as a draft and never published (draft deleted 2026-12-25), with its [artifact access record](research/stable1.1-artifact-access-2026-10-26.md)
- [1.0.0](research/stable1-release-receipt-2026-10-22.md), the first stable release
- [0.1.0-alpha.8](research/alpha8-release-receipt-2026-10-22.md), the last prerelease. Alpha.7 failed the dependency-license gate and was not published.
