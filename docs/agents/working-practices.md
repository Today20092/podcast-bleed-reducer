# Working practices for agents

## Skills by stage

Use a skill when its condition holds and it is installed. Otherwise follow the repository guides. Small, clear tasks need none.

| Stage | Condition | Skill |
| --- | --- | --- |
| Plan | The request has open decisions only the owner can make | `grilling` |
| Plan | A term or decision belongs in CONTEXT.md or an ADR | `domain-modeling` |
| Plan | A module interface or seam changes | `codebase-design` |
| Plan | A GUI state or flow needs to be seen before it is specified | `prototype` |
| Plan | A control, label, empty state or flow changes | `ux-intent` |
| Build | Any Rust | `google-rust-guidelines` |
| Build | New behavior or a bug fix with a testable seam | `tdd` |
| Build | A bug without a known cause, or a slowdown | `diagnosing-bugs` |
| Verify | A timing, memory or quality number will be reported | `benchmark-checklist` |
| Review | Files, project data, worker messages or the plugin C interface are validated in a new place | `principle-boundary-discipline` |
| Review | A change that touches audio, storage, export or more than one module | `code-review` |
| Hand over | Opening a PR | `file-pr` |
| Improve | The same mistake happened twice, or the owner corrected an agent | `trust-ladder` |
| Improve | Editing AGENTS.md or anything in `docs/agents/` | `writing-for-agents` |
| Release | The versioning policy itself changes | `project-versioning` |

Skills that publish to an issue tracker use [the local tracker](issue-tracker.md).

## Handoffs

The next agent sees only committed files, the ticket and the PR. Commit work in progress on the task branch, then record in the ticket, or in the PR when there is no ticket:

1. **State**: branch, head commit, worktree path and whether anything is uncommitted.
2. **Done**: acceptance items met, each with the command run and its result.
3. **Open**: items not met, checks not run and why, and known failures with their output.
4. **Next**: the first concrete step, and any decision waiting on the owner.
5. **Artifacts**: the executable or report path, its source commit and its hash, when someone must test it.

The handoff is complete when an agent with no access to this conversation could take the next step. Delegated work needs the same care in the other direction: give the goal, the files owned, the base commit and the acceptance checks.

## Turn a correction into a regression test

When the owner or a reviewer corrects behavior:

1. Reproduce it at the lowest layer that shows it, using [synthetic audio](../../VERIFICATION.md#synthetic-session), not a private recording.
2. Write the test and watch it fail for the reported reason.
3. Fix the cause and watch it pass. Search for the same mistake in sibling callers.
4. Name the test after the behavior it protects and put it beside the existing tests for that area.

If a test cannot catch it, use the next option that can: a compile-time contract such as `scripts/test-action-contract.ps1`, a script fixture run by `scripts/check.ps1`, then a hands-on item in [VERIFICATION.md](../../VERIFICATION.md). Add a line to AGENTS.md only when none of those work. A preference about sound or appearance is recorded in the ticket as the owner's decision, with the setting or value they accepted.
