# Make WAV export completion and failures visible

Status: claimed
Assignee: t3/8c0c9961-136266a53b0c44fb
Readiness: ready-for-agent
Type: task
Blocked by: 28, 51

## Accepted scope

Owner request 2026-11-04: completion is too easy to miss in general status text.
Show a persistent, prominent completion notice beside export controls with the
saved destination. Keep failed-export details visible for retry/diagnosis.
Do not claim success before validated publication. Clear an old outcome when a
new export starts or another project opens. Preserve existing export safety.

The owner also reports an SD-card failure; its error text is no longer available.
Inspect the existing removable-media path, but do not infer a hardware cause or
change storage behavior without a reproducer.

## Acceptance

- [ ] Controller regression covers pending, success, failure and notice lifetime.
- [ ] Focused export checks and GUI development build pass.
- [ ] Native visual check, or explicit limitation, recorded.

## Results

## Comments

2026-12-16: Recovered from `origin/wip/development-snapshot-2026-12-16`
(commit e07f452). That snapshot implemented this ticket on the pre-refactor base
f7284da and recorded it done, but it never reached `main`. Its SD-card finding
still stands as evidence: no failing SD hardware scenario was reproduced, ticket
51 already provides staged publication and contextual errors, and no storage
change was justified. The snapshot code is ported to `main`'s `ExportSession`,
not copied.
