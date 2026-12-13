# CleanSlate

CleanSlate turns down microphone bleed in recorded podcasts. The owner labels speech, the app analyzes offline, and the owner listens, edits gain and exports. A separate VST3, Smart Gate, gates one live microphone.

## Layout

| Path | Contents |
| --- | --- |
| `src/`, `crates/ownership-model/` | Rust/Iced desktop app, offline engine, shared ownership model |
| `tests/`, `tests/fixtures/` | Integration tests and synthetic audio |
| `plugins/juce-gate/`, `plugins/smart-gate/` | Smart Gate VST3 shell (JUCE/C++) and its Rust speech-gate library |
| `plugins/gate-detector/`, `plugins/fl-probe/` | Detector feasibility crate and prototype FL Studio probe |
| `scripts/`, `.github/workflows/` | Builds, checks, packaging and CI |
| `docs/` | Guides. `docs/research/` holds dated evidence |
| `.scratch/` | Accepted specification, tickets and roadmap records, tracked in Git |

## Route the task

Read the row that matches, then start. Every row ends with the matching checks in [VERIFICATION.md](VERIFICATION.md).

| Task | Read first |
| --- | --- |
| Docs or agent guidance | The page you are changing and the pages that link to it. No ticket needed. |
| Small fix without a ticket | The affected code and tests. Record scope and checks in the PR. |
| Desktop feature or ticketed work | [Accepted specification](.scratch/offline-supervised-migration/spec.md), the ticket, and [ticket rules](docs/agents/issue-tracker.md). Claim an unblocked ticket before editing. |
| Audio, gain, project or export behavior | Also [CONTEXT.md](CONTEXT.md) and [ADR-0006](docs/adr/0006-offline-supervised-editable-envelopes.md) |
| GUI | [GUI development](docs/gui-development.md). For a new command or button, [actions and shortcuts](docs/agents/actions-and-shortcuts.md). |
| Smart Gate or another plugin | [User guide](docs/smart-gate.md), [product boundaries](docs/plugin-products.md), the plugin's README, and [ADR-0007](docs/adr/0007-smart-gate-activity-blend.md) for gate behavior |
| Build scripts, CI, branches or worktrees | [Branch and build workflow](docs/branch-workflow.md) |
| Version choice or release | [Releases](docs/releasing.md) |
| Choosing the next ticket | Newest entries in the [map](.scratch/offline-supervised-migration/map.md) and [implementation sequence](.scratch/offline-supervised-migration/implementation.md), then the ticket's own `Status` and `Blocked by` |

For planning, review, handoffs, or turning a correction into a regression test, use [working practices](docs/agents/working-practices.md).

## Current and historical

Code, the accepted specification, ADRs and the guides linked above describe today. Each policy has one home, so link to it instead of copying it.

The map and implementation sequence are dated logs: the newest entry on a topic wins. `docs/research/`, `docs/owner-verification.md`, closed tickets and release receipts are evidence of what was true on their date. Cite them as evidence and take instructions from the current guides.

## Invariants

- Originals are read-only. Never modify, move or replace a source recording.
- Keep source validation, cancellation and safe exports working. Audition and export share one effective-envelope evaluation.
- Manual gain edits and protections survive reanalysis, save and reopen.
- Recordings, personal projects, caches and builds stay out of commits.

## Change the code

- Fix the root cause in the layer that owns the behavior. Update its callers, tests, fixtures and docs in the same change.
- Choose the smallest coherent solution, judged by the lifetime cost of understanding, testing and changing it. Record unrelated cleanup separately.
- Discover code with `rg` and targeted reads. Use the code graph for cross-module callers and impact.
- For Rust, apply the [Google Rust Guidelines](CONTRIBUTING.md#google-rust-guidelines) within the accepted architecture and record substantive exceptions.
- Fetch current library documentation through Context7 before selecting or changing a dependency.
- Mark a temporary workaround with a `shortcut:` comment that names its limit and the condition for replacing it.

## Finish the task

Work on a scoped branch from current `main`, in its own worktree. End every code or docs task with a commit and a PR to `main`, unasked. Watch the checks and fix failures until they pass. Merge only when the owner asks. Tagging and publishing need separate owner authorization. [Branch and build workflow](docs/branch-workflow.md) has the commands.

Report what you ran, what it showed, and which checks you skipped.
