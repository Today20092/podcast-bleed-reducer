# Try maolan's waveform widgets on our renderer

Status: ready-for-agent
Type: prototype
Blocked by: none

## Scope

Build a throwaway example (outside the shipped app) that draws one real CleanSlate track with maolan's BSD-2 waveform and cached-canvas widgets on iced 0.14 using the tiny-skia renderer CleanSlate pins. Answer whether they work as-is, work with changes, or need wgpu.

Background: [FOSS timeline editors and DAWs](../../../docs/research/foss-timeline-editors-and-daws.md).

## Acceptance

- [ ] Example draws a real track's waveform with visible range and playhead.
- [ ] Verdict recorded: works / works with changes (list them) / needs wgpu.
- [ ] Example and any build output removed or kept out of the shipped crate.
