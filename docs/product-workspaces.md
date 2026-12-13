# Product workspace guide

The [product overview](plugin-products.md) describes the product boundaries and qualification limits. The [active map](../.scratch/offline-supervised-migration/map.md) and product tickets record current work and acceptance; this guide is navigation, not a release receipt.

| Product | Source and role |
| --- | --- |
| Desktop | `main`: standalone GUI in `src/` and the shared offline engine. Releases are deliberate `v*` tags on `main`. |
| Smart Gate | `main`: `plugins/juce-gate`, `plugins/smart-gate` and `plugins/gate-detector`. Releases are deliberate `smart-gate-v*` tags. See the [user guide](smart-gate.md) and [ticket 85](../.scratch/offline-supervised-editor/issues/85-smart-gate-plugin.md). |
| Podcast | In development and not on `main`. `main` has only its `plugins/fl-probe` prototype. `plugins/podcast` is on later Podcast branches; GitHub's copy is `backup/podcast-seek-resume-2026-10-31`. See [ticket 86](../.scratch/offline-supervised-editor/issues/86-podcast-plugin.md). |

Start new work on a scoped branch from current `main`, as the [branch workflow](branch-workflow.md) describes. Podcast work that needs `plugins/podcast` continues from the branch its ticket names. Run `git worktree list`, `git branch -a` and `git status --short` in the relevant checkout to locate current work and inspect its state; do not assume a named temporary worktree is the latest source. The remote `codex/plugin-smart-gate` and `codex/plugin-podcast` branches are backups from 2026-10-25 and are behind the sources above. Compare commits and uncommitted files before relying on any remote backup.

Desktop and Podcast use `crates/ownership-model` and the offline engine; Smart Gate uses its own gate detector. Integrate focused shared fixes through a PR to `main`, verify desktop behavior, and bring those commits into the Podcast branches that need them. Keep product-specific host adapters, UI and builds with their product source; do not merge a whole product branch merely to obtain a shared fix. See [code and integration boundaries](plugin-products.md#code-and-integration-boundaries).

For desktop builds use [gui-dev.ps1](../scripts/gui-dev.ps1), and for local checks use [check.ps1](../scripts/check.ps1) with `-Local`. Plugin build and host-check scripts live with the relevant product source; inspect that checkout's scripts and ticket for current commands and artifacts. Record the source commit and executable or artifact path when testing. A build or prototype host check does not qualify a plugin for release.

Before integration or cleanup, inspect each checkout's status, commits and untracked files; preserve local changes and tested artifacts, and coordinate with their owner. Integrate tested, scoped commits through a PR to `main`, or into the Podcast branch its ticket names, then test the combined result. Merge later revisions again before rebuilding. Push intended backup branches deliberately after verifying their contents; do not overwrite another person's work. Retire a temporary worktree only after its work and artifacts are preserved. See the [branch workflow](branch-workflow.md) for integration and [Releases](releasing.md) for release procedures; tagging and publication require separate authorization.
