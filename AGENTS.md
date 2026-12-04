# CleanSlate

## Active work

Before planning or implementation, read [.scratch/offline-supervised-migration/map.md](.scratch/offline-supervised-migration/map.md) and the [accepted specification](.scratch/offline-supervised-migration/spec.md). This is the sole active roadmap. The implementation sequence and dependencies live in [.scratch/offline-supervised-migration/implementation.md](.scratch/offline-supervised-migration/implementation.md); build tickets live in `.scratch/offline-supervised-editor/issues/`.

Choose an unblocked implementation ticket, claim it before editing, and complete its scoped acceptance checks before marking it done. `ready-for-agent` describes specification readiness; every `Blocked by` dependency must be done first. Record results in the ticket. See [tracker conventions](docs/agents/issue-tracker.md) and [triage labels](docs/agents/triage-labels.md) when updating issues.

For ticket inventories, use context-mode to extract only status, dependencies, and scope before returning results.

For GUI changes, read [the GUI development guide](docs/gui-development.md) and use [scripts/gui-dev.ps1](scripts/gui-dev.ps1).

## Maintainability

For Rust implementation and review, use [Google Rust Guidelines](https://github.com/Today20092/skills/tree/main/skills/engineering/google-rust-guidelines). [Installation and usage](CONTRIBUTING.md#google-rust-guidelines) are optional setup; if unavailable, read the canonical skill and its relevant references directly. Apply its general Rust guidance within this repository's accepted scope and architecture; Google platform rules apply only to matching targets. Record substantive exceptions rather than introducing unrelated style migrations.

For every project change, optimize for the lifetime cost of understanding, testing, and safely changing the code. Choose the smallest coherent solution; file count and diff size are not quality targets.

- Fix root causes in the layer that owns the behavior. Update all affected callers, interfaces, tests, fixtures, and documentation, even when the solution spans multiple files.
- Keep responsibilities clear and reuse established project patterns. Size the design to current requirements and demonstrated extension needs.
- Perform refactoring needed to make the requested change maintainable within its accepted scope. Record unrelated cleanup separately.
- Verify changed behavior and relevant failure cases with appropriate checks. Explain consequential design tradeoffs and remaining limitations when handing off the change.
- For a temporary workaround, document its constraint, consequences, and the concrete condition for replacing it. Use a `shortcut:` comment beside the affected code and record any deferred work in the relevant ticket.

## Architecture and discovery

Read [CONTEXT.md](CONTEXT.md) and [ADR-0006](docs/adr/0006-offline-supervised-editable-envelopes.md) before changing domain behavior. Consult the [active implementation tracker](.scratch/offline-supervised-migration/implementation.md) for current implementation status. Preserve source validation, cancellation, safe exports and shared envelope evaluation while migrating.

Discover code through the graph: search symbols using supported filters, trace their callers/callees, then fetch snippets by qualified symbol. Index this checkout if coverage is absent or reflects an old branch/worktree. Use text search for literals, non-code records or graph gaps.

When discovering tools, retrieve only the metadata needed for the task. Before selecting or changing dependencies, fetch current library/API documentation through Context7.

## Repository

For version selection, release-status wording or release preparation, read the [versioning and stability policy](docs/releasing.md#versioning-and-stability). It defines the compatibility promise and stable-release transition.

`main` is the only long-lived desktop branch. Each task gets its own scoped branch and PR into `main`, in a worktree the host manages (a T3 Code thread on the main checkout moves itself with `t3_worktree_handoff`). Commit work in progress instead of stashing: stashes are shared by every worktree. End every code task with a commit and a PR to `main`, unasked; watch the four-platform checks and fix failures until they pass. Merge only when the owner asks, with a merge commit (`gh pr merge --auto --merge` queues it). Use `git pull --ff-only` to advance a local `main`.

Use `scripts/gui-dev.ps1` for GUI builds and `scripts/check.ps1 -Local` for local checks; both share the application-data Cargo target, pinned toolchain and development profile, so every worktree reuses one cache. Keep incremental compilation and coordinate builds through Cargo's target lock. Record the source commit and executable path; preserve the tested executable before retiring a cache or worktree.

Release publication is a separate owner-authorized step. A deliberate pushed `v*` tag triggers the four-platform draft-package workflow; a feature/main merge alone does not. For cross-platform development packages, manually dispatch that workflow on the branch with `build_only: true` and a release_tag matching Cargo's current version; inspect its checked Actions artifacts. Verify all native packages and release acceptance before publishing a draft. See [branch and release workflow](docs/branch-workflow.md) for the inventory, package triggers and promotion checks.

Before cutting a release, run `gh release list` and `gh run list --workflow portable-release.yml`: a draft or running release belongs to another thread.

Use commit `6a60cc2` as the frozen detector comparison baseline when the acceptance tickets require it.
