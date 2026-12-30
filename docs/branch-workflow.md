# Branches, worktrees and local builds

This page owns branch, worktree, local build and CI-trigger policy. [Releases](releasing.md) owns versions, candidates and publication. [Verification](../VERIFICATION.md) owns which checks a change needs.

## Where work happens

`main` is the only long-lived desktop branch and GitHub's default. The `development` branch was retired on 2026-11-21, so a page that still names it as a base is out of date. The plugins are paused and their source is not on `main`; [paused plugins](product-workspaces.md) lists the tag and branches to keep.

Run `git worktree list` to find checkouts; their paths differ by computer. Before editing, confirm that yours starts at current `main`:

```powershell
git status --short --branch
git fetch origin
git log --oneline HEAD..origin/main
```

The last command prints nothing when your branch contains all of `main`. If another checkout is on an old branch or has uncommitted edits, leave it as it is and work in your own worktree. A detached checkout of `6a60cc2` is comparison evidence, not a place to work.

## Everyday work

1. Claim the task's [ticket](../AGENTS.md#claim-the-work) and work on its own scoped branch from current `main`, in a worktree the host manages. A T3 Code thread on the main checkout moves itself with `t3_worktree_handoff` before editing. Builds use the shared cache below, so a new worktree needs no separate dependency step.
2. Commit work in progress instead of using `git stash`: stashes are shared by every worktree.
3. End every code or docs task with a commit and a PR to `main`, without being asked. Opening a PR is safe: a merge publishes nothing.
4. The three-platform checks run on the PR; a PR that changes only Markdown, `docs/` or `.scratch/` skips them. The required check is `ci-ok`. Watch it and fix failures until it passes. Add the desktop and audio review the ticket requires and the matching checks from [Verification](../VERIFICATION.md).
5. Merge only when the owner asks, with a merge commit. To merge without waiting, queue it with `gh pr merge --auto --merge`; GitHub merges once `ci-ok` passes. `main` does not require PRs to be up to date: the checks run again on each push to `main`, and a release comes only from a deliberate tag.
6. After the merge, GitHub deletes the branch. Remove the worktree after preserving its needed files and executable. Keep the frozen `6a60cc2` baseline intact.

Pull with `git pull --ff-only` when GitHub has commits absent locally. A PR is a review/merge request, not an application download. Changing branches or merging source does not update an existing executable until you build again.

[Dependabot](../.github/dependabot.yml) opens one monthly minor-and-patch PR per ecosystem (Cargo, GitHub Actions), majors one PR each, with a 7-day cooldown. [Auto-merge](../.github/workflows/dependabot-auto-merge.yml) queues minor and patch PRs to merge once the three checks pass; majors wait for a person.

## One local build cache

On Windows, local builds share `%LOCALAPPDATA%/CleanSlate/BuildCache`, outside every worktree. The canonical GUI executable is `%LOCALAPPDATA%/CleanSlate/BuildCache/debug/rust-app.exe`.

```powershell
# Build the GUI without launching it.
pwsh -NoProfile -File scripts/gui-dev.ps1 -BuildOnly

# Build and launch a separate local copy of the default test project.
pwsh -NoProfile -File scripts/gui-dev.ps1

# Formatting, fixtures, strict Clippy and tests with the same cache/profile.
pwsh -NoProfile -File scripts/check.ps1 -Local
```

For a focused test with the same cache and profile, use [the command in Verification](../VERIFICATION.md#focused-tests).

`rust-toolchain.toml` pins Rust 1.101.0. Keep Cargo.lock and `scripts/gui-dev.toml` consistent. `.cargo/config.toml` builds aws-lc, the updater's TLS crypto, without CPU-jitter seeding, because that seeding aborted the process under heavy load ([ticket 128](../.scratch/offline-supervised-editor/issues/128-parallel-lib-test-crash.md)). Keep it for every build. The shared settings retain locked/offline dependencies, one Cargo job and incremental compilation. Dependency debug information is disabled to reduce disk use; detailed dependency debugging needs an intentional separate configuration. Source changes still need compilation and sometimes linking, but unchanged compatible dependencies can be reused. Cargo locks the shared target while building, so coordinate compilation and close the development executable before rebuilding. `scripts/resource-guard.ps1` lets one guarded build or check run on this computer at a time, across every worktree, so run at most two building agents at once: the rest only wait for the lock.

Because Cargo's workspace fingerprints do not distinguish two worktrees that share one `--target-dir`, switching worktrees can otherwise run another worktree's newer test binary when the current worktree's edited files have older timestamps ([ticket 131](../.scratch/offline-supervised-editor/issues/131-shared-cache-stale-test-binary.md)). Before any guarded `cargo build`, `check`, `clippy`, `test`, `run` or `bench` with `--target-dir`, `scripts/resource-guard.ps1` runs `scripts/shared-cache-worktree.ps1` to compare the normalized working directory against `<target-dir>/.cleanslate-worktree.json`. When switching worktrees (or when the marker is absent on an existing cache), it ensures a valid Cargo `CACHEDIR.TAG`, cleans only the current workspace's packages (`cargo clean --offline --target-dir <dir> -p <pkg> ...`) so compiled external dependencies stay shared, and atomically updates `.cleanslate-worktree.json`. Repeated runs in the same worktree skip cleaning and stay incremental.

CI and release jobs retain their hosted check mode, `scripts/check.ps1`. The local cache is not a release package. Keep needed executables/receipts before cleaning caches; frozen comparison artifacts, original recordings and editable projects are not disposable build outputs.

See [Cargo's build-cache documentation](https://doc.rust-lang.org/cargo/reference/build-cache.html) and [debug-information guidance](https://doc.rust-lang.org/cargo/guide/build-performance.html) for the storage/rebuild tradeoffs.

## When GitHub makes packages

| Action | Current result |
| --- | --- |
| Edit, merge or build locally | Source changes or a local executable only. |
| Merge an ordinary PR | Three-platform checks on `main`; no application release packages. |
| Open/update a PR | Three-platform checks unless it changes only docs; no application release. |
| Manually run **Desktop draft release** on a branch with `build_only: true` | Checked native packages under the Actions run's Artifacts; no release is created or updated. Set release_tag to the current Cargo version with a leading v. |
| Deliberately push a `v*` version tag | Checks and packages three platforms, then prepares one draft after all package jobs succeed. Its stable/prerelease status follows the version tag. |
| Publish the verified draft | Public release assets and the README-download update workflow. |

Use GitHub → Actions → Desktop draft release for build progress/artifacts and GitHub → Releases for draft/public releases. Windows packages are ZIPs, Apple Silicon Mac packages are DMGs, and Linux packages are AppImages; each has a checksum. The workflow is [portable-release.yml](../.github/workflows/portable-release.yml), using [GitHub's documented triggers](https://github.com/github/docs/blob/main/content/actions/reference/workflows-and-actions/events-that-trigger-workflows.md).

There is no automatic release after a particular number of features. See [Releases](releasing.md) for choosing a version and publishing.

## Release checklist

The checklist is in [Releases](releasing.md#per-release-checklist). This heading and the next one remain because other records link to them.

### Editor regression coverage

Moved to [Releases](releasing.md#editor-regression-coverage).

## History

Earlier consolidation measurements are in [ticket 54](../.scratch/offline-supervised-editor/issues/54-local-build-consolidation.md), and the retired `development` integration is in its [receipt](research/development-integration-2026-10-21.md).
