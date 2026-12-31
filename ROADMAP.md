# CleanSlate roadmap

CleanSlate focuses on offline bleed reduction for podcasters with a dedicated microphone per speaker. Tracks must already be synchronized. The goal is a useful first pass by itself, then listening and small corrections before export.

This page is the public overview, last reviewed on 2026-12-30. The [active map](.scratch/offline-supervised-migration/map.md), [accepted specification](.scratch/offline-supervised-migration/spec.md) and [implementation tracker](.scratch/offline-supervised-migration/implementation.md) remain authoritative for scope, dependencies and acceptance. Dates and ticket numbers do not imply delivery deadlines.

## Products

| Product | Purpose | Development |
| --- | --- | --- |
| **CleanSlate Desktop** | The standalone app for offline bleed reduction | `main` |
| **CleanSlate Smart Gate** | Single microphone speech gating for live production | Paused; [0.1.0 preview](docs/smart-gate.md) stays available |
| **CleanSlate Podcast** | Multitrack labeling, analysis and bleed reduction inside a DAW | Paused; never released |

The owner paused both plugins on 2026-12-14 to rethink them. [Paused plugins](docs/product-workspaces.md) says where their source and tickets are.

## Now: 2.0

2.0 replaces the desktop window with a simpler one in four steps, and the app finds the example moments by itself. The [release notes](docs/release-notes.md) list the changes. [Ticket 129](.scratch/offline-supervised-editor/issues/129-next-stable-release.md) tracks the release.

## Next for the new window

These have no date:

- Mac and Linux. They stay on 1.0.0 until the new window is checked there.
- Your own shortcuts, a light theme, one WAV with all tracks and a choice of WAV format, which 1.0.0 has.
- An update check, dropping files on the window, and names for the tracks.

## Planned after 2.0: six items

On 2026-12-30 the owner approved starting six post-2.0 items in this order. All are
**planned, not started**; there is no delivery date. Items 1, 3 and 6 reuse existing
[automatic ownership](.scratch/automatic-ownership/spec.md) tickets, with their human
listening/evaluation gates and adoption rule intact and no duplicate tickets. Items 2,
4 and 5 have new local tickets. None of this changes 2.0 or its scope.

1. **Protect quiet interruptions, laughter and short replies.** Existing
   [ticket 09: Detect a quiet talker under bleed](.scratch/automatic-ownership/issues/09-quiet-talker-check.md).
   Its quiet-overlap measure, wanted-speech rule, owner listening check and adoption
   gate stay as written.
2. **Find risky cuts and jump to them.** New
   [ticket 139: Find risky cuts and jump to them](.scratch/offline-supervised-editor/issues/139-risky-cuts.md).
   Claimed for a source investigation only; nothing is implemented.
3. **Learn the room acoustics.** Existing
   [ticket 08: Learn how the room echoes](.scratch/automatic-ownership/issues/08-room-echo-model.md).
4. **Warn when tracks seem out of sync.** New
   [ticket 140: Warn when tracks seem out of sync](.scratch/offline-supervised-editor/issues/140-out-of-sync-warnings.md).
   A warning only: manual alignment stays in your editor and nothing is retimed.
5. **Compare two strengths on the same passage as it plays.** New
   [ticket 141: Compare two strengths on the same passage as it plays](.scratch/offline-supervised-editor/issues/141-instant-strength-comparison.md).
   A temporary listening comparison; project sound and export stay on the current setting.
6. **Optional local voice recognition for loud neighbors.** Existing
   [ticket 10: Choose the voiceprint model](.scratch/automatic-ownership/issues/10-choose-voiceprint-model.md),
   [ticket 11: Check automatic examples by voice](.scratch/automatic-ownership/issues/11-voiceprint-check-examples.md)
   and [ticket 12: Use voiceprints for unclear moments](.scratch/automatic-ownership/issues/12-voiceprint-unclear-moments.md).
   Optional, local, and subject to the model/licence decision and adoption rule there.

The first part of the automatic ownership work, a result without any marked example, is
already in 2.0. The remaining automatic-ownership items above cover echoey rooms, quiet
overlap and an optional voiceprint check. A larger overlap model (tier 4, tickets 13–15)
follows only if those leave audible mistakes. None of these tickets promises unmeasured
sound quality.

## Future possibilities

These ideas need investigation and an agreed specification before implementation. They have no delivery date and are not release requirements. [Plugin discovery 67](.scratch/offline-supervised-editor/issues/67-live-clap-vst3-discovery.md) is retained as history; its Smart Gate and Podcast follow-up is paused. The [product opportunities research](docs/research/podcast-bleed-product-opportunities-2026-10-22.md) records additional proposals for discussion.

The [feature idea table](docs/roadmap-ideas.md) captures the owner's proposals and interview decisions. Its 2026-10-11 synchronization deferral is kept as history; the 2026-12-30 warning-only exception and the remaining deferral are stated here. I05–I14 and initial settings/help/themes now have accepted scoped specifications and build tickets listed above, with overlay editing separated for design. Automatic synchronization, guided alignment, time stretching and drift correction remain deferred by owner decision; only the advisory out-of-sync warning in post-2.0 item 4 is planned. Plugin exploration and later customization still require decisions before implementation commitments.

### Alignment and drift correction: external, deferred

On 2026-10-11, the owner chose to leave alignment and drift correction to the user's audio or video editor. CleanSlate continues to require already-synchronized tracks. On 2026-12-30 the owner added an advisory out-of-sync warning as post-2.0 item 4 ([ticket 140](.scratch/offline-supervised-editor/issues/140-out-of-sync-warnings.md)): warning only, manual alignment stays external, and nothing is retimed. Automatic synchronization, guided alignment, time stretching and drift correction remain deferred; no implementation of those is planned from this discussion. The [research findings](docs/research/synchronization-and-drift.md) remain available if a concrete need justifies revisiting the idea.

### Usage video

Planned: a short video of the 2.0 steps for GitHub and YouTube. The owner records it (2026-12-30). It replaces the 1.0 walkthrough in the README and on the website.

| Part | What it shows |
| --- | --- |
| 1 | The problem: a voice, and the same voice as bleed in another microphone |
| 2 | Choose the tracks, and the app cleans up by itself |
| 3 | Original, Cleaned and Removed |
| 4 | Check the examples: yes, yes, and one fix |
| 5 | Export, and the files in the editor |

An in-app tutorial was rejected on 2026-12-16. Do not plan or build one.

### Reporting problems from the app

Explore a Help action that opens the GitHub issue forms, followed by an optional local diagnostic report users can preview, copy or export. The report should provide useful version, platform and failure information even when analysis is broken. Audio, transcripts, personal file paths and other private content should be excluded by default. Users would decide what to share and submit the issue themselves.

### Other proposals

An [advanced training panel](.scratch/offline-supervised-editor/issues/17-advanced-training-panel.md) is parked as a deferred proposal outside the active queue; implementation remains unapproved. Further ideas are welcome, including problems we have missed in the recording or editing workflow. The current focus remains bleed reduction and editable attenuation; use your usual audio editor for other production tasks.

## Help decide what comes next

Use [GitHub Issues](https://github.com/Today20092/podcast-bleed-reducer/issues/new/choose) to report bugs, confusing flows, listening results or unmet recording needs. Describe the problem and desired result before prescribing a solution. See [contributing](CONTRIBUTING.md) for the proposal and implementation workflow.
