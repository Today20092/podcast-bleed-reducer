# Automatic ownership: fewer hand-marked examples, fewer mistakes to fix

Status: accepted direction, 2026-12-27. Work starts when the owner asks for it.
Tracker: `.scratch/automatic-ownership/issues` (`scripts/ticket.ps1 status -Tracker .scratch/automatic-ownership/issues`)

2026-12-30 owner sequencing: the owner approved starting the six post-2.0 items in order. This tracker's tickets 09, 08 and 10–12 are planned for items 1, 3 and 6; new desktop tickets 139–141 cover items 2, 4 and 5. The human evaluation gates, owner listening checks and adoption rule in this specification stay intact.

## Owner decision

On 2026-12-27 the owner accepted all four tiers of the [automation research](../../docs/research/automation-and-diarization-models-2026-12-27.md) for later implementation. Tier 4 keeps the condition the research gave it: build it only if tiers 1 to 3 still leave mistakes the owner can hear.

[ADR-0006](../../docs/adr/0006-offline-supervised-editable-envelopes.md) still describes today's app. Tickets 06, 11 and 14 change parts of it, and each one amends it in the same pull request as its code.

## Problem

Analysis is already fast: a 4-track, 600-second session took 8.91 s cold in [performance ticket 04](../desktop-performance-and-reliability/issues/04-fast-parallel-vad-and-ownership-analysis.md). The time goes into two steps the owner does by hand:

1. **Approving examples.** Each speaker's solo and the room tone must be accepted one at a time before the first result.
2. **Fixing mistakes.** Echoey rooms, quiet overlap, moved microphones and loud neighbors still produce wrong decisions.

## Tiers

| Tier | Feature | Problem it solves | Extra download | Tickets |
| --- | --- | --- | --- | --- |
| 0 | Evaluation recordings, room fixtures and a baseline | Nobody can tell whether a change helps | none | 01, 02 |
| 1 | Heard-first check and automatic draft | Approving examples one by one | none | 03 to 07 |
| 2 | Room echo model and quiet-talker check | Bleed is hard to predict in echoey rooms, and quiet speech is mistaken for it | none | 08, 09 |
| 3 | Voiceprint check | Loudness and timing are fooled by a loud neighbor or a moved microphone | about 26 to 30 MB | 10 to 12 |
| 4 | Overlap specialist, conditional | Overlap that tiers 1 to 3 still get wrong | 107 MB for option A | 13 to 15 |

## Tickets

| # | Ticket | Blocked by |
| --- | --- | --- |
| 01 | [Choose evaluation recordings and label them](issues/01-evaluation-recordings.md) (owner) | none |
| 02 | [Room fixtures and a baseline report](issues/02-room-fixtures-and-baseline.md) | none |
| 03 | [Keep the arrival delay between microphones](issues/03-keep-arrival-delay.md) | 02 |
| 04 | [Choose better automatic examples](issues/04-better-automatic-examples.md) | 03 |
| 05 | [Use arrival delay as an ownership clue](issues/05-arrival-delay-ownership-clue.md) | 01, 03 |
| 06 | [Analyze a draft from automatic examples](issues/06-draft-analysis.md) | 04 |
| 07 | [Show, confirm and correct the draft](issues/07-draft-in-the-editor.md) | 06 |
| 08 | [Learn how the room echoes](issues/08-room-echo-model.md) | 01, 02 |
| 09 | [Detect a quiet talker under bleed](issues/09-quiet-talker-check.md) | 05, 08 |
| 10 | [Choose the voiceprint model](issues/10-choose-voiceprint-model.md) | 01 |
| 11 | [Check automatic examples by voice](issues/11-voiceprint-check-examples.md) | 06, 10 |
| 12 | [Use voiceprints for unclear moments](issues/12-voiceprint-unclear-moments.md) | 09, 10 |
| 13 | [Decide whether tier 4 is needed](issues/13-decide-tier-4.md) (owner) | 07, 09, 11, 12 |
| 14 | [Option A: NVIDIA diarization as an optional clue](issues/14-nvidia-overlap-option.md) | 13 |
| 15 | [Option B: a model that hears every microphone](issues/15-multichannel-model-option.md) | 13 |

Start with 01 and 02. They can run at the same time. After them, 03, 04, 06 and 07 give the largest saving in hand work and do not wait for 01.

Tickets 05, 09 and 12 each change the feature row and `OWNERSHIP_FEATURE_RECIPE`, so their dependencies put them in sequence.

## Rules for every ticket

1. **Trust boundary.** Only the owner creates a `ReferenceLabel`. An automatic example is a separate type that never enters `Project::reference_labels()`, the undo history or the saved project until the owner confirms it.
2. **Drafts cannot be exported.** Final render keeps requiring a current analysis made from confirmed examples.
3. **Wanted speech wins.** Any new cut of wanted speech or overlap rejects a change, whatever bleed it removes. Missing or unusable evidence is marked unavailable and is never read as silence.
4. **Adoption rule for detection changes (05, 08, 09, 12, 14, 15).** Fix the settings before scoring. Compare with the build before the ticket on the evaluation set from 01, under the [benchmark protocol](../../VERIFICATION.md#benchmark-protocol). Adopt only with no new wanted-speech cut and a measured improvement in the ticket's problem. Otherwise record the numbers in the ticket, leave the algorithm out of `main` and close it as `done` with the outcome "not adopted". Dependents read that outcome before they start.
5. **Speed.** Report cold and warm analysis time and peak memory on the workload named by the ticket. A cold increase above 10% needs the owner's approval.
6. **Recipes.** Changed evidence, features or model inputs get a new recipe string, so stale caches and saved models are rejected rather than reused. An older project still opens and re-analyzes.
7. **Legacy detector.** `src/legacy/joint_detector.rs` shares `SpeechBandFacts`. Its output must stay identical.
8. **Privacy.** Analysis stays on the computer. Recordings, labels, voiceprints and private file names stay out of commits, reports and pull requests.
9. **Documents.** A merged behavior change updates [acoustic evidence](../../docs/acoustic-evidence.md), the [model recipe](../../docs/supervised-ownership-models.md), [How it works](../../docs/ownership-explained.md) or the [editor workflow](../../docs/editor-workflow.md), whichever describes it.

## Defaults chosen here

The owner can change these before the ticket named starts.

| Default | Ticket |
| --- | --- |
| A draft plays but does not export. One action confirms all its examples. | 06, 07 |
| A voiceprint exists only during analysis and is never saved in the project. | 11, 12 |
| Ticket 10 recommends bundling or downloading the voiceprint model, and the owner decides. | 10 |
| A cold-analysis increase above 10% needs approval. | all |

## Out of scope

- Transcription. Cohere Transcribe 2 Nano does not attribute words to speakers and averages the microphones to mono.
- Sortformer v2.1 (four speakers at most) and Nemotron 3.5 Transcribe (needs an 80 GB GPU).
- Voice separation, automatic alignment/retiming and drift correction (the separate advisory out-of-sync warning in ticket 140 does not process audio), plugins, cloud processing, and training on users' recordings.

## Findings that correct the research

Reading the code and sources for these tickets changed three points:

- **Arrival order is not always "own microphone first".** Wireless links and recorders can add a fixed delay to one channel. Compare a delay with the delays learned for that pair of microphones, and do not trust its sign alone (03 to 05).
- **The current echo fit sees too little audio.** `acoustic_transfer.rs` trains on at most 2,048 samples (128 ms) per stretch of solo speech. A longer echo model needs more, so the sampling must change along with the filter (08).
- **Voiceprint models do not take raw audio.** WeSpeaker's own [ONNX example](https://github.com/wenet-e2e/wespeaker/blob/master/wespeaker/bin/infer_onnx.py) feeds an 80-band filterbank with its mean removed. The app needs that step in Rust (10).

## References

Full comparison, sizes and the citation audit: [automation research](../../docs/research/automation-and-diarization-models-2026-12-27.md). Links below were opened on 2026-12-27.

| Topic | Source | Tickets |
| --- | --- | --- |
| Arrival delay (GCC-PHAT) | [arXiv:2208.04654](https://arxiv.org/abs/2208.04654), a learned extension that describes the classic method | 03 |
| Learning from automatic labels | [arXiv:2106.04764](https://arxiv.org/abs/2106.04764) | 04, 06 |
| Asking about the most uncertain spots | [Settles 2009](https://burrsettles.com/pub/settles.activelearning.pdf), [arXiv:2009.00236](https://arxiv.org/abs/2009.00236) | 07 |
| Room transfer functions | RTF [arXiv:1411.2744](https://arxiv.org/abs/1411.2744), CTF [arXiv:1711.07911](https://arxiv.org/abs/1711.07911) | 08 |
| Echo and near-end detection | WebRTC AEC3 [residual echo](https://webrtc.googlesource.com/src/+/refs/heads/main/modules/audio_processing/aec3/residual_echo_estimator.h), [near-end detector](https://webrtc.googlesource.com/src/+/refs/heads/main/modules/audio_processing/aec3/dominant_nearend_detector.h) | 09 |
| Comparable product | [Auphonic Multitrack](https://auphonic.com/help/algorithms/multitrack.html) | 09 |
| Voiceprint models | [WeSpeaker](https://github.com/wenet-e2e/wespeaker) ([paper](https://arxiv.org/abs/2210.17016)), [CAM++](https://arxiv.org/abs/2303.00332), [3D-Speaker](https://github.com/modelscope/3D-Speaker), [ONNX files](https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models) | 10 to 12 |
| NVIDIA diarization | [Model card](https://huggingface.co/nvidia/Nemotron-3-Diarization), [paper](https://arxiv.org/abs/2611.12246), [runtime](https://github.com/NVIDIA/NeMo-Speech.cpp), [removal record](../../docs/research/nemotron.md) | 14 |
| Matching voices to tracks | [Linear sum assignment](https://docs.scipy.org/doc/scipy/reference/generated/scipy.optimize.linear_sum_assignment.html) | 14 |
| Multi-microphone models | [arXiv:2402.09797](https://arxiv.org/abs/2402.09797), [TS-VAD](https://arxiv.org/abs/2005.07272), [cross-channel TS-VAD](https://arxiv.org/abs/2202.02687) | 15 |
