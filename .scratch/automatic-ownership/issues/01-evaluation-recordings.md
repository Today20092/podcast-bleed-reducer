# Choose evaluation recordings and label them

Status: open
Readiness: ready-for-human
Type: task
Blocked by: none
Spec: [Automatic ownership](../spec.md)

## Goal

A small private set of real recordings with answers the owner wrote before seeing any results. Later tickets use it to decide whether a change helps.

## Scope

- Choose at least three recordings that differ: a quiet room, an echoey room, and one with much overlap or a moved microphone. The [three-track test recording](../../offline-supervised-editor/local-test-data.md) can be one of them.
- In each, mark stretches to keep (`preserve`) and stretches that are only bleed (`bleed`). Cover quiet speech, short interjections, overlap and a loud neighbor.
- Keep these labels apart from the examples used for analysis. The [evaluation tools](../../../docs/release-evaluation.md) reject any that touch.
- Write one frozen manifest per recording in the format that guide describes. An agent can write the manifests from the owner's times.
- Recordings, labels and manifests stay in the Git-ignored `test-audio/` folder.

## Acceptance

- [ ] `ownership_evaluate` accepts every manifest with the current build.
- [ ] This ticket records, without names or paths, each recording's track count, length, room type and number of labels per case.
- [ ] The owner confirms the labels were written without looking at results.
