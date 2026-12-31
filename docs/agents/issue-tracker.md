# Issue tracker: Local Markdown

Issues and specs for this repo live as markdown files in `.scratch/`.

Public bug reports, design feedback and feature proposals enter through [GitHub Issues](https://github.com/Today20092/podcast-bleed-reducer/issues/new/choose). GitHub is the public intake and discussion channel; accepted specifications and implementation tickets remain in this local Markdown tracker. Link the public issue from the accepted ticket and the resulting PR. See [contributing](../../CONTRIBUTING.md) for the newcomer workflow.

The sole active roadmap is `.scratch/offline-supervised-migration/map.md`. Its resolved architecture decisions lead to implementation issues in `.scratch/offline-supervised-editor/issues/`.

## Public GitHub intake and triage

Public issue forms live in `.github/ISSUE_TEMPLATE/`. Blank issues stay enabled (`config.yml`). The bug report asks for steps, expected and actual results first, then the diagnostic bundle confirmation and an optional crash signature.

In the 2.0 window, save the diagnostic bundle with **Report a problem → Save bundle**, review the preview and attach the zip. The Iced window only links to the issue page. The diagnostic bundle is text-only and redacted before saving; it never contains audio, project or recording names, usernames, home or project paths, or file contents. Review the preview before attaching it. If startup fails, [support intake](../support-intake.md) documents the diagnostic folder and the `CleanSlate.exe --diagnostic-bundle <path>` fallback. Written steps are still enough to start if no bundle can be made.

`.github/workflows/issue-triage.yml` runs `.github/scripts/triage-issue.mjs` when an issue is opened or edited:

- It maps the form's **Where does the problem occur?** answer to one `area:*` label and replaces a previous area label when the stage changes.
- On a bug report, if steps, expected, actual or the bundle confirmation is missing, it adds `needs-info` and posts one checklist comment marked `<!-- cleanslate-triage:needs-info -->`. Later edits do not repeat the comment.
- When those fields are filled, it removes `needs-info`. Blank issues and other templates are left alone.
- When an issue carries a crash signature (`[crash:<signature>]` in the title or body, or the crash signature field), it searches open issues for the same signature (`is:issue is:open in:title,body`). If an earlier open issue exists, it adds `duplicate-crash` and posts one comment linking the first (lowest-numbered) open issue, marked `<!-- cleanslate-triage:duplicate-crash -->`; later edits do not repeat it, and the issue is never closed automatically. If the search API fails or is rate-limited, it falls back to listing open issues, and a failure there is logged without blocking the rest of triage.

Area labels follow the app stages:

| Form stage | Label |
| --- | --- |
| Installation or startup; Import or project loading | `area:import-startup` |
| Playback | `area:playback` |
| Speaker examples or analysis | `area:analysis` |
| Gain curve or other UI | `area:editing-ui` |
| Project saving | `area:saving` |
| Export | `area:export` |
| Diagnostics, crash report or bundle | `area:diagnostics` |
| Other or unknown | none |

Public issues also use the triage labels in [triage-labels.md](triage-labels.md): `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `duplicate-crash` and `wontfix`.

The canonical label list is `.github/labels.json`. A maintainer creates or updates the labels on GitHub with `node .github/scripts/sync-labels.mjs` (add `--repo owner/name` when `GITHUB_REPOSITORY` is unset; it uses `gh` authentication). Run the action tests locally with `node --test .github/scripts/test-triage-issue.mjs`.

## Conventions

- One feature per directory: `.scratch/<feature-slug>/`
- The spec is `.scratch/<feature-slug>/spec.md`
- Implementation issues are one file per ticket at `.scratch/<feature-slug>/issues/<NN>-<slug>.md`, numbered from `01` — never a single combined tickets file
- Triage state is recorded as a `Status:` line near the top of each issue file (see `triage-labels.md` for the role strings)
- Comments and conversation history append to the bottom of the file under a `## Comments` heading
- Implementation readiness uses the canonical triage labels. Claim an unblocked implementation ticket with `scripts/ticket.ps1 claim` before work (see [Coordination](#coordination-across-worktrees)); it writes `Status: claimed` and `Assignee:`. Use `Status: done` only after its scoped acceptance checks pass. `Blocked by: NN, NN` refers to sibling implementation tickets and requires all to be `done`. Readiness alone does not clear dependencies.
- Consolidation closes a duplicate with `Status: superseded` and `Consolidated into: NN` (or a relative path to the continuing checklist). Preserve its specification/results and transfer every unmet check to the named open ticket or recurring procedure. Superseded does not mean its checks passed; update active dependencies explicitly rather than treating superseded as done.
- `Status: deferred` parks an unapproved future proposal outside the active queue. Retain its scope and reopening conditions; deferred does not mean implemented or rejected.

## Coordination across worktrees

Markdown is the record of scope, status and dependencies. It is per branch, so `scripts/ticket.ps1` also keeps one reservation per claimed ticket in the shared Git directory (`cleanslate-claims/`). Every worktree of this clone sees it at once. Requires PowerShell 7.

```powershell
scripts/ticket.ps1 status                                  # unfinished tickets; -All, a number, or -Json
scripts/ticket.ps1 claim 94 -Owner t3/<thread-id>
scripts/ticket.ps1 handoff 94 -Owner t3/<thread-id> -To t3/<next-thread-id>
scripts/ticket.ps1 release 94 -Owner t3/<thread-id>
```

Use one unique owner name per session, never a shared name such as `Codex`. Run `git fetch` first: the scripts work offline and compare with the last fetched `origin/main`. Another computer or clone does not see these reservations. Other trackers need `-Tracker .scratch/<feature-slug>/issues`.

| State | Meaning |
| --- | --- |
| `available` | Open, `ready-for-agent`, dependencies done in this worktree, unclaimed |
| `blocked` | Waits for the listed tickets. If they are done on `main`, update this branch |
| `claimed`, `handoff` | Held by the shown owner, or offered to the named receiver |
| `elsewhere` | An unmerged worktree or `main` has a newer claimed or closed version |
| `not-ready`, `invalid` | Triage is incomplete, or the ticket needs repair; neither can be claimed |

- **Finish:** set `Status: done` and commit. After the PR merges, fetch and run `release`. Until then the reservation stops a second implementation.
- **Give up:** `release` a claimed ticket; it returns to `open`.
- **Hand off:** commit everything, including the ticket, record the next step under `## Comments`, then run `handoff`. The receiver merges that branch and runs `claim`. The ticket is held throughout; the sender can run `claim` again to cancel before acceptance.
- **Interrupted claim:** the same owner runs the same `claim` again in the same worktree. If that worktree is gone, the owner claims from one that contains the reserved branch's commits.
- **Dead session:** age never frees a claim. With the repository owner's approval, hand the ticket off in the dead session's name from its worktree. Do not delete reservation files.
- **Markdown claim without a reservation** (made before this tool): its assignee, or the repository owner, confirms that work stopped, sets `Status: open`, then claims normally.
- **Overnight runs:** the [overnight runner](../overnight-runner.md) uses the same reservations as `overnight/<run_id>`. After reviewing a run, hand off or release with that owner name.

### Worktrees

`scripts/worktrees.ps1 status` lists every worktree and each reason to keep it. `cleanup` is a dry run. `cleanup -Path <worktree> -Apply` removes one worktree marked `finished`: merged into `main`, with no local or ignored files, reservation, lock or active overnight run. It never forces a removal and keeps the branch. Worktrees from T3 Code, Claude or Codex are always kept; remove those from the host.

`scripts/test-coordination.ps1` checks both scripts in a disposable repository.

## When a skill says "publish to the issue tracker"

Create a new file under `.scratch/<feature-slug>/` (creating the directory if needed).

## When a skill says "fetch the relevant ticket"

Read the file at the referenced path. The user will normally pass the path or the issue number directly.

## Wayfinding operations

Used by `/wayfinder`. The **map** is a file with one **child** file per ticket.

- **Map**: `.scratch/<effort>/map.md` — the Notes / Decisions-so-far / Fog body.
- **Child ticket**: `.scratch/<effort>/issues/NN-<slug>.md`, numbered from `01`, with the question in the body. A `Type:` line records the ticket type (`research`/`prototype`/`grilling`/`task`); a `Status:` line records `claimed`/`resolved`.
- **Blocking**: a `Blocked by: NN, NN` line near the top. A ticket is unblocked when every file it lists is `resolved`.
- **Frontier**: scan `.scratch/<effort>/issues/` for files that are open, unblocked, and unclaimed; first by number wins.
- **Claim**: set `Status: claimed` and save before any work. `ticket.ps1` covers implementation trackers, not wayfinder questions.
- **Resolve**: append the answer under an `## Answer` heading, set `Status: resolved`, then append a context pointer (gist + link) to the map's Decisions-so-far in `map.md`.
