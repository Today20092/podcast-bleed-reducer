# Check automatic examples by voice

Status: open
Readiness: ready-for-agent
Type: feature
Blocked by: 06, 10
Spec: [Automatic ownership](../spec.md)

## Goal

Reject an automatic example that belongs to the wrong person before it teaches the model something false.

If 10 recommended no model, close this ticket as `done` with the outcome "not adopted".

## Scope

- Add the chosen model behind one module in the existing `ort` runtime, with its filterbank step, license notice and packaging or download as decided in 10. A download is verified by SHA-256, can be cancelled, and is never needed to open or export a project.
- For each track, compare its automatic examples with each other and with the other tracks' examples. Drop outliers. If the set does not agree, offer no draft example for that speaker.
- When the owner's own examples exist for a speaker, they define the voiceprint.
- Work without the model: when it is absent or fails, behavior is the same as after 07.
- Voiceprints exist only during analysis. They stay out of the project, exports, logs and diagnostic files.
- Amend ADR-0006, which says no voice-identity embedding is required, and update the README if a download is added.

## Acceptance

- [ ] A wrong-speaker example planted among correct ones is rejected, and correct ones survive on the recordings from 01.
- [ ] Two similar voices lead to fewer examples, not swapped speakers.
- [ ] Tests cover a missing, damaged and cancelled model file, and a scan of a saved project finds no voiceprint.
- [ ] The package check covers the model and its notice on all three platforms.
- [ ] Time from import to draft is recorded with and without the check.
- [ ] `scripts/check.ps1 -Local` passes.
