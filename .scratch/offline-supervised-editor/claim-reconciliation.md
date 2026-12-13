# Claims without reservations — 2026-12-12

[PR #44](https://github.com/Today20092/podcast-bleed-reducer/pull/44) adds ticket reservations. These 11 tickets were claimed before it, so they have none. This page is a snapshot of `main` at `5a74e78` and the local branches on one computer. It changes no claim: each ticket file stays authoritative.

A missing reservation does not mean work stopped. Only the assignee or the repository owner can free a claim.

| Ticket | Assignee on `main` | Newer unmerged record | What the owner must settle |
| --- | --- | --- | --- |
| [22](issues/22-local-storage-cleanup.md) | Codex | None found | Permit or decline deleting the one named recovery `target`, then record the reclaimed bytes |
| [72](issues/72-project-sponsorship-donations.md) | Codex | None found | Four open checks: startup copy, failure-path tests, the savings stage and the results record |
| [75](issues/75-fl-studio-plugin-prototype.md) | Codex | Only the 2026-10-25 prototype commit `44cbf43` | FL Studio qualification by the owner |
| [76](issues/76-fl-studio-shared-audio.md) | Codex | Same as 75 | FL Studio playback, loop, reopen and export traces by the owner |
| [78](issues/78-supervised-plugin-listening-build.md) | Codex | Same as 75 | Native editor check, and owner acceptance of setup, sound and export |
| [80](issues/80-plugin-session-capture-analysis.md) | Codex | Same as 75 | Native FL Studio acceptance; the ticket says to keep it claimed until then |
| [93](issues/93-smart-gate-realtime-engine.md) | Codex (Gate realtime prototype) | `codex/ticket-93-117-2026-12-11`: claimed by `Claude implement-spec 2026-12-11` | Land or hand off that branch. Seven checks are open on `main`, and 94 waits for this ticket |
| [100](issues/100-project-save-location-and-parameter-presets.md) | Codex | `codex/ticket-100-2026-12-11`: claimed by `Claude implement-spec 2026-12-11` | Land or hand off that branch, then finish the native GUI checks |
| [103](issues/103-podcast-visual-motion-polish.md) | Codex | Two that disagree. `codex/ticket-103-podcast-2026-12-11` holds the product work under `Codex`; the 93/117 and 100 branches reassign it to `Claude implement-spec 2026-12-11` | Choose one owner and branch before anyone continues |
| [109](issues/109-resource-guard-completion.md) | Codex guard implementer | `done` on the 93/117 and 100 branches, commits `359bd6a` and `fcdf928` | Review and land both commits. Do not reimplement it; `main` stays claimed until then |
| [117](issues/117-smart-gate-gui-polish.md) | Orca supervised GUI track | `codex/ticket-93-117-2026-12-11`: claimed by `Claude implement-spec 2026-12-11` | Decide between superseding it with the JUCE window, moving its unmet checks to 94, and porting the GUI polish branch |

## To reconcile one ticket

1. Find the newest record. Compare `main` with every branch and worktree that changed the ticket, and look for uncommitted work.
2. Ask the assignee, or the repository owner, to confirm that work stopped. Age, a generic name such as `Codex` and a missing worktree are not confirmation.
3. Preserve the unmerged commits, then land them or base the next branch on them.
4. If all acceptance checks passed, the owner records the evidence and sets `Status: done`. No new claim is needed.
5. If work remains, the owner sets `Status: open` and records the confirmation under `## Comments`. Once PR #44 has merged, the next session claims it with `scripts/ticket.ps1` and a unique owner name.

Ticket 100 needs one more edit at step 5: the script in PR #44 accepts only `none` or ticket numbers in `Blocked by`, so move its trailing note to the body.
