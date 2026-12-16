# Measure how fast the editor draws waveforms now

Status: ready-for-agent
Type: test
Blocked by: none

## Scope

Measure frame times for zoom, scroll and playback in the editor on a long multitrack project (for example 4 tracks, 2 hours). Decide whether cached waveform drawing or switching the view by zoom level (overview vs single-sample, as Audacity does) is worth doing.

Background: [FOSS timeline editors and DAWs](../../../docs/research/foss-timeline-editors-and-daws.md).

## Acceptance

- [ ] Repeatable measurement procedure recorded so ticket 03 can rerun it.
- [ ] Frame times recorded for zoom, scroll and playback.
- [ ] Recommendation recorded: cache, zoom-level views, both or neither.
