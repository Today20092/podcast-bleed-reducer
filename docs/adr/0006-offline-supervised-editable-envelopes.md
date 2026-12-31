# Use supervised offline ownership and protected editable envelopes

Status: accepted 2026-10-08, amended by owner decisions on 2026-10-09, 2026-10-20, 2026-12-16, 2026-12-27 and 2026-12-30.

2026-12-16 OWNER DECISION: gain editing is removed. This supersedes every part of this record about manual gain edits, gain points and protections: the envelope is automatic only and read-only. Older projects keep their records in an untouched backup ([projects with manual gain edits](../effective-envelopes.md#projects-with-manual-gain-edits)). The title keeps its original wording. The acoustic editor pipeline is implemented; the owner accepts current sound and performance. Formal independent/long-session measurements remain unperformed rather than an active qualification ticket.

## Current decision

CleanSlate retains its Rust/Iced editor and uses human-reference session calibration, embedded Silero speech detection and independent per-track logistic regression ownership models. Original native-rate sources remain separate from 16 kHz analysis copies. Speech presence is one input to local ownership, not proof that a microphone's assigned person is speaking. Independent estimates allow overlap.

Each track uses 0.8/0.2 ownership hysteresis. Intermediate estimates retain the previous decision; missing or invalid evidence receives unity protection. Exact human labels constrain every marked range after statistical decisions. The current editor has no uncertainty review queue. Users inspect waveforms and compare Original, Processed and Removed, then add labels.

Automatic fades use finite quintic S-shaped curves with exact endpoints and zero endpoint slope and curvature. The live minimum-gap control operates during gain generation and cannot erase explicit human absence. The shared effective-envelope evaluator supplies display, audition and final native-rate rendering.

A source-aware versioned project binds references and results to the recording. Sound dial changes apply immediately without retraining. Stale analysis blocks final export. Source validation, cancellation, safe output publication and source preservation remain required.

Amendment, 2026-12-16 (guided analysis 03): analysis now runs in the background without a request once every speaker has a usable solo example and room tone exists, and again about 600 ms after the examples change. An edit cancels the run it supersedes, and only a result matching the current examples installs. The last completed preview stays audible meanwhile, export stays blocked while the result is stale, running or failed, and a cancelled or failed run waits for another edit. Auto-update can be turned off for the session, and Analyze or Re-analyze remains available. Label-independent evidence is prepared as soon as synchronized sources open.

Amendment, 2026-12-30 (automatic ownership 06, accepted by the owner on 2026-12-27): when an example is missing, background analysis no longer has to wait for it. If the prepared evidence holds a safe [automatic example](../acoustic-evidence.md#automatic-examples) for everything the owner has not marked, a **draft** runs. The owner's examples always win. A draft example trains the models on an in-memory copy of the project, but does not decide its own range, and is never saved, undoable or a reference label. A draft can be heard and never exported. It does not replace the preview of an analysis made from the owner's examples. Without a safe example for everyone, nothing runs and the prompts stay as they were.

Amendment, 2026-12-30 (track level matching, requested by the owner): gain is no longer attenuation only. The envelope still runs from the attenuation floor to unity. After it, each track gets one constant gain for the whole recording, so everyone's speech has about the same loudness. It is still automatic, and there is no compressor, limiter or time-varying leveling. The shared evaluator computes both, so audition and export cannot differ. New projects start with it on; projects saved without the setting open with it off and keep their sound identity. See [track level matching](../effective-envelopes.md#track-level-matching) for the measurement, the target and the reasons.

Nemotron is removed from the application, GUI, dependencies and package. No diarization download, transcript or voice-identity embedding is required. Acoustic analysis runs locally with the included speech detector.

## Reasons and remaining gates

Dedicated microphones and human examples let the application learn this recording's direct-speech and bleed relationships. The removed Nemotron experiment did not establish a benefit that justified retaining its integration. These decisions address known bleed failures while keeping import, transport, caching and safe outputs.

Model estimates and numerical tests do not establish recording quality. On 2026-10-20 the owner accepted current sound/performance and explicitly closed 14 without requiring its remaining formal independent comparisons/benchmarks. Ticket 15 is retired into the [per-release checklist](../branch-workflow.md#release-checklist). Existing evidence limits and the quiet-overlap case remain recorded; owner acceptance is not a claim that unperformed tests passed. Public alpha packages remain experimental.

## Decision history

The initial 2026-10-08 target required Nemotron. The first 2026-10-09 amendment made it optional; the later owner override removed it entirely. Those earlier modes are superseded and recoverable in Git history and the [research note](../research/nemotron.md).

This decision supersedes earlier read-only envelopes, asymptotic-only automatic fades and optional-reference categorical inference. Later owner refinements replace the review queue with direct waveform/audition review and move gap handling into live gain generation.

See the [accepted specification and its amendments](../../.scratch/offline-supervised-migration/spec.md), [decision map](../../.scratch/offline-supervised-migration/map.md), [reader explanation](../ownership-explained.md), [model recipe](../supervised-ownership-models.md) and [temporal policy](../temporal-ownership.md).
