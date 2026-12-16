# Test a DAWproject export

Status: ready-for-agent
Type: prototype
Blocked by: none

## Scope

Write a test-only exporter that saves one project's tracks and gain envelopes as a .dawproject file. Curved fades are exported as many short straight-line points, because DAWproject supports only hold and linear automation. Check the file against the official schema.

Background: [FOSS timeline editors and DAWs](../../../docs/research/foss-timeline-editors-and-daws.md).

## Acceptance

- [ ] Exported file passes the official DAWproject schema.
- [ ] Sampled fades stay within an agreed gain error of the original curves.
- [ ] If a DAWproject-capable DAW is available, the file opens there; otherwise say it was schema-checked only.
