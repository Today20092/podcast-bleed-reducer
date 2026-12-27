# Automating CleanSlate Ownership Detection and Evaluating Diarization Models

27 December 2026 · Primary-source literature and architecture review · No new builds, runtime timings, or listening checks

The owner accepted the four tiers for later work on 27 December 2026. The [automatic ownership specification](../../.scratch/automatic-ownership/spec.md) and its tickets hold the scope, and its [corrections](../../.scratch/automatic-ownership/spec.md#findings-that-correct-the-research) take precedence over this note.

**Do not add Cohere Transcribe 2 Nano or NVIDIA diarization to CleanSlate's default path.** CleanSlate already solves a narrower, better-posed problem than single-channel speaker diarization: **multi-channel close-talk crosstalk detection** across 1–8 synchronized tracks. General-purpose transcription and mono diarization models discard the microphone geometry CleanSlate already has, add heavy weights or a second runtime, and slow down CPU analysis.

- **Cohere Transcribe 2 Nano** is an automatic speech recognition (ASR) and forced-alignment model (`450M` parameters, `912.1 MB` `model.safetensors`, Apache-2.0) with **no speaker diarization**. It averages multi-channel audio to mono, making it the wrong tool for per-track local ownership.
- **NVIDIA Nemotron-3-Diarization** (`100M` parameters, `107.0 MB` `q8_0.gguf`, OpenMDW-1.1) was **already implemented, tested, and removed on 2026-10-09** ([nemotron.md](nemotron.md), [ADR-0006](../adr/0006-offline-supervised-editable-envelopes.md)) because it did not establish a benefit over acoustic analysis. It takes 16 kHz single-channel mono audio, throwing away synchronized microphone geometry, and requires a second native C++ runtime (`NeMo-Speech.cpp`).
- **NVIDIA Streaming Sortformer v2.1** (`diar_streaming_sortformer_4spk-v2.1`) caps at 4 speakers (CleanSlate supports up to 8 tracks in a [Session](../../CONTEXT.md)).
- **NVIDIA Nemotron 3.5 Transcribe 30B-A4B** is a `34B`-parameter (`4.3B` active) hybrid MoE model targeting `1× H100 80 GB`, out of envelope for a local CPU desktop application.

The highest-leverage path to making CleanSlate require less human input, feel faster end-to-end, and handle reverberant or gain-mismatched recordings better is a **4-tier multi-channel roadmap**:

1. **Tier 1 (zero new models, near-zero runtime cost):** Keep the signed Time Difference of Arrival (`lag`) that [speech_band.rs](../../src/acoustics/speech_band.rs) already computes and discards, and run **zero-click provisional session calibration** (semi-supervised self-training) from upgraded [ExampleSuggestions](../../src/example_suggestions.rs) candidates while keeping unconfirmed estimates distinct from trusted reference labels.
2. **Tier 2 (better DSP features, no neural bloat):** Replace the fixed 2-tap, 12 ms limit in [acoustic_transfer.rs](../../src/acoustic_transfer.rs) with subband Relative Transfer Function (RTF) or Convolutive Transfer Function (CTF) bleed features and WebRTC AEC3-style double-talk / residual-echo features.
3. **Tier 3 (small optional ONNX voice identity in existing `ort`):** Add a lightweight `~26–30 MB` speaker verification embedding model (WeSpeaker ResNet34 or CAM++ ONNX) running inside the existing `ort = "=2.0.0-rc.15"` runtime ([Cargo.toml](../../Cargo.toml)), applied selectively to verify provisional solo spans and disambiguate borderline frames.
4. **Tier 4 (opt-in overlap specialist, only if Tiers 1–3 leave listening gaps):** Either an opt-in downloadable `Nemotron-3-Diarization` (`q8_0.gguf`) mapped automatically to tracks via Linear Sum Assignment (Hungarian matching) over dominance/TDOA overlap, or a compact Multi-Channel Target-Speaker VAD (MC-TS-VAD) operating natively on all 1–8 synchronized tracks.

---

## 1. Where CleanSlate Already Is

### Current pipeline and speed baseline

Under [ADR-0006](../adr/0006-offline-supervised-editable-envelopes.md) and the [supervised ownership model recipe](../supervised-ownership-models.md):

- **Speech detection:** Embedded Silero VAD ([silero_vad.onnx](../../assets/silero_vad.onnx), `2.3 MB`) runs via `ort = "=2.0.0-rc.15"` ([Cargo.toml](../../Cargo.toml), [vad.rs](../../src/vad.rs)) on 16 kHz analysis copies in 32 ms (512-sample) frames, in parallel across tracks.
- **Acoustic evidence:** [speech_band.rs](../../src/acoustics/speech_band.rs) filters each track to 150–3000 Hz, decimates to 8 kHz, and computes 32 ms speech-band levels and pairwise delayed squared correlation (`explained`). [acoustic_transfer.rs](../../src/acoustic_transfer.rs) fits scalar or 2-tap ridge-regularized FIR bleed models from trusted solo reference labels. See [acoustic-evidence.md](../acoustic-evidence.md).
- **Local ownership:** Independent per-track binary L2-regularized logistic regression (`linfa-logistic =0.8.1` in [crates/ownership-model/src/lib.rs](../../crates/ownership-model/src/lib.rs)) evaluates `3 + 5 * (track_count - 1)` inputs (raw Silero score, noise-relative dB, relative dominance dB, plus per-other-track `explanation`, `expected_db`, `excess_db`, `reliability`, and `identified_mask`).
- **Temporal decisions and envelope:** Each track applies `0.8 / 0.2` hysteresis, enforces exact human reference labels, keeps missing or invalid frames at unity, and composes a read-only automatic effective envelope with quintic S-shaped fades.

On CPU, CleanSlate is already fast. In [desktop-performance-and-reliability ticket 04](../../.scratch/desktop-performance-and-reliability/issues/04-fast-parallel-vad-and-ownership-analysis.md), a 4-track, 600 s, 48 kHz PCM24 session analyzed in **8.91 s cold (empty cache) / 5.04 s warm (decoded audio cached)** (down from 24.16 s / 16.26 s), with a **158 MB** peak working set.

That creates an important distinction: **adding a larger neural model makes compute slower, not faster.** Most of the friction users feel today is **human workflow latency** — hunting for initial solo and room-tone reference labels before getting a first preview, and spotting remaining mistakes afterward.

### Automation primitives already on `main`

- **Background pre-computation and debounced auto-update** ([ADR-0006](../adr/0006-offline-supervised-editable-envelopes.md), 2026-12-16 amendment): Label-independent preparation starts on open; analysis re-runs automatically ~600 ms after label changes once each speaker has a solo example and room tone exists.
- **Candidate starting examples** ([example_suggestions.rs](../../src/example_suggestions.rs), [ticket 05](../../.scratch/guided-background-analysis/issues/05-assisted-starting-example-suggestions.md)): `ExampleSuggestions::find` scans fixed speech detection and speech-band levels for 1.5–3.0 s room tone (`speech <= 0.1`, at least `20 dB` under the track's 99th-percentile level, above `-110 dB` digital silence) and 2.0–4.0 s per-speaker solo spans (`speech >= 0.8`, at least `6 dB` dominance over every other track, bridging up to 4 frames). Today these require clicking **Accept** one by one, and they ignore cross-track correlation and arrival delay.
- **Uncertainty-ranked post-analysis guidance** ([calibration_health.rs](../../src/calibration_health.rs), [ticket 04](../../.scratch/guided-background-analysis/issues/04-calibration-health-and-uncertain-spot-guidance.md)): `CalibrationHealth::new` flags `TransferStatus::Unreliable` pairs and ranks up to 5 unlabeled borderline spans (`0.2 < p < 0.8`, `speech >= 0.5`, at least 10 frames) by summed ambiguity `1 - |2p - 1|`, surfaced through **Next uncertain spot**.

### Concrete DSP limits visible in the code

1. **Discarded delay sign in [speech_band.rs](../../src/acoustics/speech_band.rs):** Every 256 ms block scans `lag` across `-96..=96` samples (±12 ms at 8 kHz) to maximize correlation, then discards `lag` and its sign, storing only symmetric `explained` squared correlation in `PairFacts`. As a result, `explained_correlation(a, b)` cannot tell whether sound arrived at microphone `a` first or microphone `b` first.
2. **Two-tap fixed-lag transfer limit in [acoustic_transfer.rs](../../src/acoustic_transfer.rs):** `qualify` fits at most a 2-tap FIR (`RIDGE = 1e-4`, `MAX_LAG = 192` samples or ±12 ms at 16 kHz) and promotes it only when held-out explanation reaches `>= 0.85`, worst reference reaches `>= 0.7`, and residual improvement reaches `>= 3.0 dB`. Two taps cannot model reverberant room impulse responses lasting tens to hundreds of milliseconds.

---

## 2. Primary-Source Evaluation of Models

| Model / family | Size & license | Input geometry | Speaker cap & task | Runtime fit | Verdict for CleanSlate |
| --- | --- | --- | --- | --- | --- |
| [Cohere Transcribe 2 Nano](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano) | `450M` params, `912.1 MB` `model.safetensors`, Apache-2.0 | 16 kHz; **multi-channel averaged to mono** | ASR + forced alignment; **no speaker diarization** | GPU-oriented (`vLLM` 1× H100 benchmarks) | **Reject** for ownership; wrong task and drops channel separation |
| [NVIDIA Nemotron-3-Diarization](https://huggingface.co/nvidia/Nemotron-3-Diarization) | `100M` params, `107.0 MB` `q8_0.gguf` (`198.7 MB` `.nemo`, `397.0 MB` `safetensors`), OpenMDW-1.1 | 16 kHz **single-channel mono** | Up to 8 anonymous arrival-order speakers (10 ms output) | Separate C++ runtime ([NeMo-Speech.cpp](https://github.com/NVIDIA/NeMo-Speech.cpp), Apache-2.0) | **Keep out of default path** (already removed 2026-10-09); candidate only for opt-in Tier 4 |
| [NVIDIA Streaming Sortformer v2.1](https://huggingface.co/nvidia/diar_streaming_sortformer_4spk-v2.1) | Streaming FastConformer + Transformer; NVIDIA Open Model License | 16 kHz single-channel mono | **Max 4 speakers** (4 sigmoid outputs) | NeMo / external export | **Reject**; fails CleanSlate's 8-track limit and superseded by Nemotron-3 |
| [NVIDIA Nemotron 3.5 Transcribe 30B-A4B](https://huggingface.co/nvidia/NVIDIA-Nemotron-3.5-Transcribe-30B-A4B) | `34B` total / `4.3B` active MoE, OpenMDW-1.1 | Audio + prompt to hybrid Mamba-2–Transformer SALM | Speaker-attributed ASR (`cpWER 15.80`) | **1× H100 80 GB** | **Reject**; completely out of local CPU desktop envelope |
| [WeSpeaker](https://github.com/wenet-e2e/wespeaker) / [3D-Speaker](https://github.com/modelscope/3D-Speaker) / [TitaNet](https://arxiv.org/abs/2110.04410) ONNX ([sherpa-onnx releases](https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models)) | `26.5 MB` (`resnet34`), `29.3–29.6 MB` (`CAM++`), `40.3 MB` (`titanet_small`) | Features from 16 kHz audio per speaker/span (WeSpeaker: 80-band filterbank) | Fixed-length speaker verification embeddings | **Reuses existing `ort`** — no second runtime | **Best neural addition** (Tier 3) to verify auto-solos and disambiguate bleed |
| [Cross-channel VAD](https://arxiv.org/abs/2402.09797) / [MC-TS-VAD](https://arxiv.org/abs/2202.02687) | Research architectures (custom training required) | **All synchronized channels jointly** | Per-speaker/channel activity with overlap | ONNX via `ort` once trained | **Best long-term neural architecture** (Tier 4), high data/training cost |

### Cohere Transcribe 2 Nano

According to the [Cohere Transcribe 2 Nano model card](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano), the model pairs a 24-layer FastConformer encoder with a 4-layer grouped-query-attention Transformer decoder, plus a 10 ms boundary alignment head and an 80 ms CTC timestamp head. It reports strong English and multilingual ASR scores (5.77% 9-set / 5.22% 7-set Open ASR Leaderboard WER, 14.92% CHiME-6, and `8,120 RTFx` / `6,115 RTFx` with 80 ms word timestamps under vLLM on one H100).

Two facts rule it out for bleed ownership:

1. Its Limitations section states plainly: **"No speaker diarization. The model does not attribute words to speakers; pair it with an external diarization model for multi-speaker audio."**
2. Its input specification resamples files to 16 kHz and **averages multi-channel audio to mono**.

Running ASR separately on each microphone would still transcribe loud microphone bleed as valid words. Running it on a mono downmix discards which microphone captured the sound. Cohere Transcribe 2 Nano only makes sense if CleanSlate later adds an unrelated transcript-editing feature.

### NVIDIA Nemotron-3-Diarization

[Nemotron-3-Diarization](https://huggingface.co/nvidia/Nemotron-3-Diarization) ([arXiv:2611.12246](https://arxiv.org/abs/2611.12246)) builds on [Sortformer](https://arxiv.org/abs/2409.06656) and [Streaming Sortformer](https://arxiv.org/abs/2507.18446). It uses a pure Transformer encoder over 80 ms stacked mel features with a Conv1D upsampler to emit 10 ms activity probabilities for up to 8 speakers, ordered by arrival time via an Arrival-Order Speaker Cache (AOSC) and FIFO queue.

Key constraints against CleanSlate's architecture:

- **Mono input discards multi-mic cues.** Both the model card and [NeMo-Speech.cpp](https://github.com/NVIDIA/NeMo-Speech.cpp) expect 16 kHz single-channel audio (the CLI downmixes stereo/multichannel WAVs to mono). Its outputs are anonymous `speaker_0..7` streams, not microphone ownership.
- **No published standalone CPU diarization throughput.** `NeMo-Speech.cpp`'s benchmark document reports RTX 4090, DGX Spark (GB10), and Intel i7-11700K CPU numbers for ASR and TTS, not standalone Nemotron-3-Diarization CPU speed. Its `--offline` full-attention pass is also capped at ~6.6 minutes by the positional table; longer sessions use stateful streaming chunks.
- **Prior removal and dual-runtime cost.** CleanSlate already integrated and removed Nemotron-3-Diarization (`f667ed73aee57d40cc39428eb768b4fd87a0a29e`, `q8_0.gguf` SHA-256 `08456d9e...`) on 2026-10-09 ([nemotron.md](nemotron.md)). Re-introducing it brings back a `107.0 MB` weight artifact, a second C++ inference runtime alongside `ort`, and OpenMDW-1.1 redistribution review — without solving channel-to-speaker mapping unless paired with bipartite matching (Tier 4).

### Streaming Sortformer v2.1 and Nemotron 3.5 Transcribe 30B-A4B

- [diar_streaming_sortformer_4spk-v2.1](https://huggingface.co/nvidia/diar_streaming_sortformer_4spk-v2.1) outputs exactly 4 speaker channels (NVIDIA Open Model License), violating CleanSlate's 1–8 track [Session](../../CONTEXT.md) contract.
- [NVIDIA-Nemotron-3.5-Transcribe-30B-A4B](https://huggingface.co/nvidia/NVIDIA-Nemotron-3.5-Transcribe-30B-A4B) is an offline Speech-Augmented Language Model (Mamba-2–Transformer MoE, `34B` total / `4.3B` active parameters, Parallel Expert Encoder, OpenMDW-1.1) targeting `1× H100 80 GB`. Its `15.80` mean cpWER demonstrates strong multi-speaker transcription, not feasibility on an 8 GB CPU laptop.

### Lightweight ONNX speaker verification embeddings

Compact speaker-embedding models published in the [sherpa-onnx speaker-recognition model release](https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models) are much smaller and run inside CleanSlate's **existing `ort` dependency**:

- `wespeaker_en_voxceleb_resnet34.onnx` (`26.5 MB`, [WeSpeaker](https://arxiv.org/abs/2210.17016), [repo](https://github.com/wenet-e2e/wespeaker))
- `wespeaker_en_voxceleb_CAM++.onnx` (`29.3 MB`) and `3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx` (`29.6 MB`, [CAM++](https://arxiv.org/abs/2303.00332), [3D-Speaker](https://github.com/modelscope/3D-Speaker))
- `nemo_en_titanet_small.onnx` (`40.3 MB`, [TitaNet](https://arxiv.org/abs/2110.04410))
- Architectural lineage includes [ECAPA-TDNN](https://arxiv.org/abs/2005.07143) (TDNN with channel attention and statistics pooling); CAM++ targets faster inference than ECAPA-TDNN using context-aware masking.

Unlike mono diarization, fixed-length speaker embeddings complement CleanSlate's acoustic features directly: each microphone's trusted or provisional solo spans yield a speaker voiceprint prototype, and cosine similarity flags whether a suspicious burst matches that microphone's speaker or another person leaking in.

### Multi-channel crosstalk and target-speaker VAD

Research matched to CleanSlate's actual signal geometry processes all synchronized channels together:

- [A cross-talk robust multichannel VAD model (arXiv:2402.09797)](https://arxiv.org/abs/2402.09797) frames adjacent directional mics with heavy bleed explicitly as a multichannel VAD problem rather than single-channel diarization, using playback/re-recording simulation for training data.
- [Target-Speaker Voice Activity Detection (TS-VAD, arXiv:2005.07272)](https://arxiv.org/abs/2005.07272) handles overlapping speech by scoring each speaker conditioned on their voice profile rather than hard clustering.
- [Cross-Channel Attention-Based TS-VAD (arXiv:2202.02687)](https://arxiv.org/abs/2202.02687) extends TS-VAD across synchronized microphone channels with cross-channel self-attention to exploit spatial correlations, unlike mono [SA-EEND](https://arxiv.org/abs/1909.06247).

These match CleanSlate's physics best, but adopting one requires either finding an appropriately licensed multi-channel checkpoint or building a training/simulation corpus. That places them in Tier 4 behind cheaper, lower-risk improvements.

---

## 3. Recommended 4-Tier Automation Roadmap

### Tier 1 — Zero-click provisional calibration and signed TDOA (no new models)

1. **Retain signed TDOA `lag` in [speech_band.rs](../../src/acoustics/speech_band.rs).**
   - `prepare_blocks` already computes the correlation-maximizing lag in `-96..=96` samples (±12 ms at 8 kHz) every 256 ms block and throws it away. Storing signed `lag` alongside `explained` costs almost zero CPU and adds a **preamp-gain-invariant** cue: direct speech normally reaches its own microphone first. A fixed channel latency, such as a wireless link, can shift or reverse that order, so compare delays learned for each pair instead of trusting the sign.
   - If lag search becomes a bottleneck or reverberation smears peaks, replace the 193-lag time-domain scan with FFT-based **GCC-PHAT** (cf. [arXiv:2208.04654](https://arxiv.org/abs/2208.04654)) for sharper delay peaks and `O(N log N)` cost.
2. **Add zero-click provisional session calibration (semi-supervised self-training).**
   - Extend [ExampleSuggestions::find](../../src/example_suggestions.rs) to require consistent outgoing signed TDOA direction and cross-track bleed correlation (not just loudness dominance and Silero score), gathering multiple well-separated high-confidence provisional solo spans per track plus room tone.
   - Run the existing logistic ownership model immediately after background preparation finishes to show a **provisional auto-preview** with zero clicks — conceptually matching pseudo-labeling in [arXiv:2106.04764](https://arxiv.org/abs/2106.04764).
3. **Preserve the [ADR-0006](../adr/0006-offline-supervised-editable-envelopes.md) trust boundary.**
   - Never silently convert provisional auto-labels into user-authored reference labels. Keep them visibly distinct (and optionally gate final export on a quick confirmation or audition check). When a user corrects one spot surfaced by [CalibrationHealth](../../src/calibration_health.rs) — pool-based **uncertainty sampling** ([Settles 2009](https://burrsettles.com/pub/settles.activelearning.pdf), [Deep Active Learning Survey](https://arxiv.org/abs/2009.00236)) — the debounced background loop upgrades the session cleanly.

### Tier 2 — Room-aware bleed transfer and double-talk features (no new models)

- Upgrade [acoustic_transfer.rs](../../src/acoustic_transfer.rs) from a 2-tap fixed-lag FIR to subband STFT **Relative Transfer Function (RTF)** ([arXiv:1411.2744](https://arxiv.org/abs/1411.2744)) or multi-frame **Convolutive Transfer Function (CTF)** ([arXiv:1711.07911](https://arxiv.org/abs/1711.07911)) ratios learned from solo spans. This directly addresses reverberant rooms where a 2-tap filter fails qualification.
- Add **double-talk detection (DTD)** and **residual echo estimation** features modeled on WebRTC AEC3's [dominant_nearend_detector.h](https://webrtc.googlesource.com/src/+/refs/heads/main/modules/audio_processing/aec3/dominant_nearend_detector.h) and [residual_echo_estimator.h](https://webrtc.googlesource.com/src/+/refs/heads/main/modules/audio_processing/aec3/residual_echo_estimator.h). Instead of treating another track's voice as binary bleed or direct speech, compare each track's live spectrum against the predicted bleed spectrum plus comfort/room noise to detect **quiet overlap** (the known gap recorded in [VERIFICATION.md](../../VERIFICATION.md) and [ADR-0006](../adr/0006-offline-supervised-editable-envelopes.md)).
- Adjacent commercial systems validate this direction: [Dan Dugan's automatic microphone mixer (US3992584A)](https://patents.google.com/patent/US3992584A/en) uses continuous signal-ratio gain sharing with no training labels, and [Auphonic Multitrack](https://auphonic.com/help/algorithms/multitrack.html) uses cross-track speaker activity to detect and attenuate correlated bleed across microphones. CleanSlate differs by running offline with non-destructive envelopes and zero wanted-speech clipping.

### Tier 3 — Optional lightweight ONNX speaker verification in `ort`

- Integrate one `~26–30 MB` ONNX model (`wespeaker_en_voxceleb_resnet34.onnx` or `CAM++`) inside the existing `ort` runtime rather than shipping a second C++ engine.
- Keep CPU cost bounded by extracting embeddings only on:
  1. Candidate provisional solo spans during Tier 1 auto-calibration (to reject spans where a loud neighbor mic tricked gain dominance into assigning the wrong speaker), and
  2. Borderline/ambiguous spans (`0.2 < p < 0.8`) or periodic windows to supply cosine-similarity features when mics move or gain changes mid-session.
- Check model licensing, packaging size, and cross-platform `ort` operator compatibility before bundling; consider making the model optional/lazy-downloaded if installer weight matters.

### Tier 4 — Opt-in frame-level overlap diarizer or MC-TS-VAD

Only pursue if Tiers 1–3 leave repeatable listening failures on held-out multi-speaker recordings:

- **Option A — Opt-in `Nemotron-3-Diarization` + Linear Sum Assignment:** Download `q8_0.gguf` only when requested, and automatically map its anonymous `speaker_0..7` channels to CleanSlate's physical tracks using the Hungarian algorithm / **Linear Sum Assignment** (cf. [`scipy.optimize.linear_sum_assignment`](https://docs.scipy.org/doc/scipy/reference/generated/scipy.optimize.linear_sum_assignment.html)) over per-track dominance and signed TDOA overlap matrices. This removes manual speaker-to-track mapping and feeds diarizer activity as one feature alongside acoustic evidence rather than replacing it.
- **Option B — Compact Multi-Channel TS-VAD / crosstalk-robust VAD:** Replace or supplement Silero with a synchronized multi-channel model ([arXiv:2202.02687](https://arxiv.org/abs/2202.02687), [arXiv:2402.09797](https://arxiv.org/abs/2402.09797)) that consumes all 1–8 tracks jointly. This matches the domain physics cleanly, at the cost of collecting/synthesizing realistic podcast bleed data and maintaining a training pipeline.

---

## 4. Evaluation Protocol and Evidence Limits

This document is a **primary-source literature and codebase review only**. No Rust code was edited, no dependencies or model weights were downloaded, and no builds, CPU timings, or owner listening checks were run.

Before adopting any tier above, evaluate baseline and candidate under [VERIFICATION.md#benchmark-protocol](../../VERIFICATION.md#benchmark-protocol) and [release-evaluation.md](../release-evaluation.md):

- Use **held-out real owner recordings** whose truth labels are strictly disjoint from any tuning, manual, or provisional calibration spans.
- Enforce the asymmetric **Release acceptance gate**: **any cut of wanted speech or overlap is a release failure**, regardless of bleed reduction gains.
- Measure bleed attenuation (dB RMS), quiet-overlap preservation, CPU wall-clock time on a **2-hour / 8-track** capacity session, peak RAM, and packaged installer size delta across Windows, macOS, and Linux.
- Leave final sound-quality judgment to an owner listening check comparing Original, Processed, and Removed signal.

---

## 5. Verified Primary Sources and Citation Audit

All 30 external links below were opened and confirmed against primary sources during research on 2026-12-27:

1. `https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano`
2. `https://huggingface.co/nvidia/Nemotron-3-Diarization`
3. `https://arxiv.org/abs/2611.12246`
4. `https://github.com/NVIDIA/NeMo-Speech.cpp`
5. `https://huggingface.co/nvidia/diar_streaming_sortformer_4spk-v2.1`
6. `https://huggingface.co/nvidia/NVIDIA-Nemotron-3.5-Transcribe-30B-A4B`
7. `https://arxiv.org/abs/2409.06656`
8. `https://arxiv.org/abs/2507.18446`
9. `https://arxiv.org/abs/1909.06247`
10. `https://arxiv.org/abs/2005.07272`
11. `https://arxiv.org/abs/2202.02687`
12. `https://arxiv.org/abs/2005.07143`
13. `https://arxiv.org/abs/2303.00332`
14. `https://arxiv.org/abs/2210.17016`
15. `https://arxiv.org/abs/2110.04410`
16. `https://github.com/wenet-e2e/wespeaker`
17. `https://github.com/modelscope/3D-Speaker`
18. `https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models`
19. `https://arxiv.org/abs/2402.09797`
20. `https://arxiv.org/abs/2208.04654`
21. `https://arxiv.org/abs/1411.2744`
22. `https://arxiv.org/abs/1711.07911`
23. `https://webrtc.googlesource.com/src/+/refs/heads/main/modules/audio_processing/aec3/dominant_nearend_detector.h`
24. `https://webrtc.googlesource.com/src/+/refs/heads/main/modules/audio_processing/aec3/residual_echo_estimator.h`
25. `https://patents.google.com/patent/US3992584A/en`
26. `https://auphonic.com/help/algorithms/multitrack.html`
27. `https://arxiv.org/abs/2106.04764`
28. `https://burrsettles.com/pub/settles.activelearning.pdf`
29. `https://arxiv.org/abs/2009.00236`
30. `https://docs.scipy.org/doc/scipy/reference/generated/scipy.optimize.linear_sum_assignment.html`

**Cut citations (5):** The following candidate URLs surfaced in search results were opened, failed confirmation (404, blocked/empty HTML, error page, or unrelated paper), and excluded:

- `auphonic.com/blog/2025/10/08/multitrack-clarity-redefined-introducing-our-new-mic-bleed-remover/` (404)
- `eprints.whiterose.ac.uk/id/eprint/2591/` (unrelated paper)
- `ieeexplore.ieee.org/document/1371636` (empty/blocked HTML)
- `academiccommons.columbia.edu/doi/10.7916/D8SF3140` (error page)
- `arxiv.org/abs/2405.17436` (unrelated paper)
