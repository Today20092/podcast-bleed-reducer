# CleanSlate

CleanSlate turns down microphone bleed in recorded podcasts. The owner labels speech, the app analyzes offline, and the owner listens, adjusts the sound dials and exports. Two plugins, Smart Gate and Podcast, are [paused](docs/product-workspaces.md).

## Layout

| Path | Contents |
| --- | --- |
| `src/`, `crates/ownership-model/` | Rust/Iced desktop app, offline engine, shared ownership model |
| `tests/`, `tests/fixtures/` | Integration tests and synthetic audio |
| `scripts/`, `.github/workflows/` | Builds, checks, packaging and CI |
| `docs/` | Guides. `docs/research/` holds dated evidence |
| `.scratch/` | Accepted specification, tickets and roadmap records, tracked in Git |

## Claim the work

The [map](.scratch/offline-supervised-migration/map.md) is the sole active roadmap. Before planning or implementation, read the newest entries at the top of the map and the parts of the [accepted specification](.scratch/offline-supervised-migration/spec.md) that cover your task. The [implementation sequence](.scratch/offline-supervised-migration/implementation.md) gives status and dependencies, and build tickets live in `.scratch/offline-supervised-editor/issues/`.

1. Choose an unblocked implementation ticket. Every `Blocked by` ticket must be done; `ready-for-agent` only says the specification is ready.
2. Claim it before editing: `scripts/ticket.ps1 claim <NN> -Owner t3/<thread-id>`.
3. Complete its scoped acceptance checks and record the results in the ticket before marking it done.

A small documentation fix needs no ticket: record its scope and checks in the PR. Larger documentation changes and small code fixes follow the same steps. See the [tracker conventions](docs/agents/issue-tracker.md) and [triage labels](docs/agents/triage-labels.md) when updating tickets. List unfinished tickets with `scripts/ticket.ps1 status`. Some efforts keep their own `.scratch/<feature>/issues/`; pass `-Tracker` to the script for those.

## Route the task

Routes add up: read **every** row that matches, not only the closest one. Then run every matching check in [VERIFICATION.md](VERIFICATION.md).

| Task touches | Also read |
| --- | --- |
| Docs or agent guidance | The page you are changing and the pages that link to it |
| Domain, audio, gain, project or export behavior | [CONTEXT.md](CONTEXT.md) and [ADR-0006](docs/adr/0006-offline-supervised-editable-envelopes.md) |
| GUI | [GUI development](docs/gui-development.md), and use [scripts/gui-dev.ps1](scripts/gui-dev.ps1). For a new command or button, [actions and shortcuts](docs/agents/actions-and-shortcuts.md). |
| The website in `site/` or its workflow | [Website](docs/website.md) |
| Smart Gate, Podcast or another plugin | [Paused plugins](docs/product-workspaces.md). The source is not on `main`; plugin work needs the owner to reopen it. |
| Build scripts, CI, branches or worktrees | [Branch and build workflow](docs/branch-workflow.md) |
| Updater or update signing | [Update signing](docs/update-signing.md). The private key stays with the owner, outside the repository and CI. |
| Version choice, release-status wording or a release | [Releases](docs/releasing.md), including its [versioning and stability policy](docs/releasing.md#versioning-and-stability) |
| Detector comparison | Commit `6a60cc2` is the frozen baseline when the acceptance ticket requires it. See the [benchmark protocol](VERIFICATION.md#benchmark-protocol). |

For planning, review, handoffs, or turning a correction into a regression test, use [working practices](docs/agents/working-practices.md).

## Current and historical

Code, the accepted specification, ADRs and the guides linked above describe today. Each policy has one home, so link to it instead of copying it.

The map and implementation sequence are dated logs: the newest entry on a topic wins. `docs/research/`, `docs/owner-verification.md`, closed tickets and release receipts are evidence of what was true on their date. Cite them as evidence and take instructions from the current guides.

## Invariants

- Originals are read-only. Never modify, move or replace a source recording.
- Preserve source validation, cancellation and safe exports. Audition and export share one effective-envelope evaluation.
- Gain is automatic only. Opening an older project never destroys its manual gain records: keep an untouched backup before the first overwrite.
- Recordings, personal projects, caches and builds stay out of commits.

## Change the code

- Build and test through `scripts/check.ps1`, not bare `cargo`, which skips the build guard and shared cache. While editing use `-Local -Fast` or `-Local -Test <name>`; run `-Local` before the PR. See [local check modes](docs/development.md#local-check-modes).
- Fix the root cause in the layer that owns the behavior. Update its callers, tests, fixtures and docs in the same change.
- Choose the smallest coherent solution, judged by the lifetime cost of understanding, testing and changing it. Reuse established project patterns. Record unrelated cleanup separately.
- Discover code with `rg` and targeted reads. Use the code graph for cross-module callers and impact, and index this checkout first if its coverage is absent or from an old branch.
- For Rust, apply the [Google Rust Guidelines](CONTRIBUTING.md#google-rust-guidelines) within the accepted scope and architecture. Google platform rules apply only to matching targets. Record substantive exceptions.
- Fetch current library documentation through Context7 before selecting or changing a dependency.
- Mark a temporary workaround with a `shortcut:` comment that names its limit, consequences and the condition for replacing it. Record the deferred work in the ticket.

## Finish the task

Work on a scoped branch from current `main`, in its own worktree. Commit work in progress instead of stashing: stashes are shared by every worktree. End every code or docs task with a commit and a PR to `main`, unasked. Watch the checks and fix failures until they pass. Merge only when the owner asks, with a merge commit. [Branch and build workflow](docs/branch-workflow.md) has the commands.

Promotion, tagging and publishing are separate steps, and each needs the owner's authorization for that release. Pushing a `v*` tag starts a release workflow. Before preparing a release, [look for a draft or running release](docs/releasing.md#release-channels): it belongs to another task. For development packages, dispatch the workflow with `build_only: true`.

Record the source commit and executable path of a tested build. Preserve that executable before retiring a cache or worktree.

Report what you ran, what it showed, which checks you skipped, consequential design tradeoffs and remaining limitations.
