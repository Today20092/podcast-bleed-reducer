# Use cached waveform drawing in the editor

Status: ready-for-agent
Type: task
Blocked by: 01, 02

## Scope

Only if tickets 01 and 02 show a clear win: make editor zoom and scroll smoother by caching drawn waveforms. Copied maolan code keeps its BSD-2 notice under docs/licenses.

Background: [FOSS timeline editors and DAWs](../../../docs/research/foss-timeline-editors-and-daws.md).

## Acceptance

- [ ] Ticket 02's measurement shows the improvement.
- [ ] Waveforms stay correct after edits, zoom changes and window resizes.
- [ ] BSD-2 notice added for any copied code.
- [ ] Built and checked through scripts/gui-dev.ps1.
