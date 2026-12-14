# Paused plugins

The owner paused both plugins, Smart Gate and Podcast, on 2026-12-14 to rethink them and possibly restructure. CleanSlate Desktop is the only active product. Do not start, build or release plugin work until the owner reopens it.

The plugin source is no longer on `main`. The tag [`archive/plugins-2026-12-14`](https://github.com/Today20092/podcast-bleed-reducer/tree/archive/plugins-2026-12-14) is the last `main` commit that had it, with its CI and packaging workflow.

| Product | Where the source is | Tickets, all deferred |
| --- | --- | --- |
| Smart Gate, live gate for one microphone | The tag: `plugins/juce-gate`, `plugins/smart-gate`, `plugins/gate-detector`. [0.1.0](smart-gate.md) stays downloadable as it is. | 85, 93, 94, 114, 115, 116, 117 |
| Podcast, multitrack bleed reduction in a DAW | Branch `codex/ticket-103-podcast-2026-12-11`: `plugins/podcast`. The tag has only its `plugins/fl-probe` prototype. | 75, 76, 78, 80, 81, 82, 83, 86, 103 |

These GitHub branches hold plugin work that never reached `main`. Keep them:

| Branch | Contents |
| --- | --- |
| `codex/ticket-93-117-2026-12-11` | Smart Gate fix for gain jumps when Depth is automated. Also holds the finished desktop build-guard work for ticket 109, which is not paused. |
| `codex/ticket-103-podcast-2026-12-11` | Latest Podcast plugin, with an unverified focus-ring change |
| `codex/smart-gate-gui-polish` | Earlier egui Smart Gate window and WAV preview |
| `codex/gate-realtime-measurement` | Smart Gate real-time checks |
| `codex/smartgate-native-analysis` | Host-check fixtures |
| `smart-gate-activity-blend-2` | First version of the activity blend |

The `backup/*`, `codex/plugin-smart-gate` and `codex/plugin-podcast` branches are older snapshots.

## Resume a plugin

1. Get the owner's decision on direction and structure first.
2. Start a branch from current `main`. To reuse the old source, run `git restore --source archive/plugins-2026-12-14 -- plugins`, then restore the plugin parts of `.github/` and `scripts/test-ci.ps1` from the same tag.
3. Reopen only the tickets that still match the new direction.

`crates/ownership-model` and the library build without `desktop-ui` stay on `main`. The desktop app uses the model, and Podcast builds on both.

Earlier plans and evidence: [product split](plugin-products.md), [UI contract](design/plugin-ui-contract.md), [host matrix](plugin-host-matrix.md), [overnight plan](plugin-overnight-plan.md), [Smart Gate activity decision](adr/0007-smart-gate-activity-blend.md) and `docs/research/`. Research on other companies' plugins is in the owner's private `cleanslate-private-research` repository. Keep new notes of that kind there, not here.
