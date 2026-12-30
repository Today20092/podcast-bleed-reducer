# Match the speech loudness of all tracks

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Implementation readiness: ready-for-agent
Type: feature
Blocked by: none

Owner request, 2026-12-30: bring each track up or down so that all exported tracks have about the
same loudness, "based on when they're talking". Not limiting, not compressing, and not per phrase,
word or sentence. The interface for it belongs to the new app and is not part of this ticket.

## Acceptance criteria

- One constant gain per track, measured by BS.1770 gated loudness only where its own speaker talks.
- One common target. If a peak would pass -1 dBTP, the target goes down for every track.
- A track with too little speech stays at 0 dB and is reported as not measured.
- Processed audition and export use the same gain. Original does not change.
- A project setting that can be undone: on for new projects, off for files that lack it.
- Measured in the background, cancellable, and kept with the analysis copy.

## Design

[Track level matching](../../../docs/effective-envelopes.md#track-level-matching) has the
measurement, target, peak rule, library choice and reasons. ADR-0006 has the amendment.

## Limits

- The old Iced app has no switch for the setting. New projects there are matched.
- An analysis copy made by an older build is decoded once more the first time it is used.
- A track that needs more than 24 dB ends below the others.

## Comments

2026-12-30: `scripts/check.ps1 -Local` passes: 496 passed, 0 failed, 27 ignored, receipt
`20261230-180530-784e6231d43741648f2ea5c374147456.json`. `tests/speech_level.rs` covers the
criteria above on generated audio, except cancelling during the measurement: that uses the
decoder's existing cancellation, which has its own tests. Measuring 10 minutes of 48 kHz audio took 0.7 s in the
development build. Not done: a listening check, a real recording, and the app opened by hand.
