# Record the real quiet-reply trial and pause detector work

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Implementation readiness: ready-for-agent
Type: documentation
Blocked by: none

## Scope

Save the decision and evidence from [trial 145](145-combined-quiet-reply-trial.md).
Keep the existing detector in 2.0. No new detector experiments are scheduled.

## Acceptance

- [x] Link the research note and test code from the trial record and the active map.
- [x] Record the measured tradeoffs, limits and conditions for revisiting the decision.
- [x] Check links and exclude private data and build output.

## Comments

### 2026-12-31 · Paused by owner

Keep the 2.0 algorithm. The sensitive setting recovered 164 synthetic
misses. On the real solo examples the other microphones gained 16.35 dB
while wanted speech gained less than 0.01 dB. The conservative setting
also raised the other mics by 9.78 dB. Neither setting qualified.

Start with the [research note](../../../docs/research/quiet-reply-trial-2026-12-31.md)
and [test implementation](../../../tests/common/reply_guard.rs) at
`f1a219b4`. The note records the real comparison method and its limits.
The [synthetic fixtures](../../../tests/common/supervised_fixture.rs)
and the [case results](145-combined-quiet-reply-trial.md) remain available.
If work resumes, collect independently marked interruptions first.

Verified the local links, checked the staged files for private paths and
recording data, and ran `git diff --cached --check`. All passed.
