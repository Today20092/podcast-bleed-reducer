# Check how accurate the playhead is

Status: ready-for-agent
Type: test
Blocked by: none

## Scope

Measure drift between the playhead shown during rodio playback and the actual sample position. Decide whether rtrb with a direct cpal callback is needed.

Background: [FOSS timeline editors and DAWs](../../../docs/research/foss-timeline-editors-and-daws.md).

## Acceptance

- [ ] Drift measured at the start, middle and end of a long project.
- [ ] Decision recorded: keep rodio, or move to rtrb + cpal, with the reason.
