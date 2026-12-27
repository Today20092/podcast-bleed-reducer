# Choose the voiceprint model

Status: open
Readiness: ready-for-agent
Type: research
Blocked by: 01
Spec: [Automatic ownership](../spec.md)

## Goal

One small model that can tell "this microphone's person" from "someone else leaking in", or evidence that none can. The result is a dated report in `docs/research/` and a recommendation. No application code merges.

## Candidates

Files from the [sherpa-onnx release](https://github.com/k2-fsa/sherpa-onnx/releases/tag/speaker-recongition-models), as published on 2026-12-27:

| File | Size | SHA-256 |
| --- | --- | --- |
| `wespeaker_en_voxceleb_resnet34.onnx` | 26.5 MB | `6928c40c3b5c695352998c261cb6f2250c4e52a991e324c0f63c2e10fe7c31f8` |
| `wespeaker_en_voxceleb_CAM++.onnx` | 29.3 MB | `00eddc01af58afef93d870df1138e41711619b4b7c1c505b48106ee003daa833` |
| `3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx` | 29.6 MB | `98daf9bcf1c8abf3db374fec4c27a5eda7c58705bb3f180d057b085a72a88bb5` |

## Scope

- Run each through the pinned `ort` version. WeSpeaker's files take an 80-band filterbank (25 ms window, 10 ms step, Hamming) with its mean removed, not raw audio. Check what the 3D-Speaker file expects. Match a Rust version of that step against the reference output.
- On the recordings from 01, compare similarity for the same person, another person speaking directly, and another person as bleed. Bleed is quieter and echoey, so the last case decides. Test spans of 0.5, 1, 2 and 4 seconds.
- Measure load time, time per span and memory on a CPU.
- Check the operators on Windows, macOS and Linux builds.
- Read the licenses of the weights as well as the code. WeSpeaker says its VoxCeleb weights follow the dataset's CC BY 4.0 license, which requires attribution. The 3D-Speaker weights are unconfirmed.
- Compare bundling with an optional download, including the effect on the README's promise that no model download is needed.

## Acceptance

- [ ] The report gives similarity distributions per span length and case, with sample counts, and names the shortest span that separates bleed reliably.
- [ ] It recommends one model or none, with license duties, installer size and speed.
- [ ] The owner's decision on the model, and on bundling or downloading it, is recorded here.

## References

[WeSpeaker paper](https://arxiv.org/abs/2210.17016), [ONNX example](https://github.com/wenet-e2e/wespeaker/blob/master/wespeaker/bin/infer_onnx.py), [model license note](https://github.com/wenet-e2e/wespeaker/blob/master/docs/pretrained.md), [CAM++](https://arxiv.org/abs/2303.00332), [3D-Speaker](https://github.com/modelscope/3D-Speaker).
