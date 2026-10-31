# Smart Gate visual polish and responsive motion

Status: claimed
Assignee: Orca supervised GUI implementation owner
Readiness: ready-for-agent
Type: task
Blocked by: 90
Related: 85, 93, 94

2026-10-31 owner authorizes parallel GUI work before 93 completes. Full scope and
acceptance are maintained by the coordinator at
`C:/Users/User/orca/workspaces/podcast-automix-rust-gui/lusca/.scratch/offline-supervised-editor/issues/117-smart-gate-gui-polish.md`.
Read that complete ticket and the delivered orchestration Task before editing.

Own UI/editor files and focused visual checks only. Preserve the existing DSP,
host identities, state/arming safety, installed links and other products. Do not
add functional-looking controls for unimplemented DSP. Keep CleanSlate original
and use the FabFilter/sonible research for hierarchy, motion and interaction.
Record source/artifact hashes, rendered/native observations and limitations.

## Results

First iteration implemented in `08530970b9693c7b0a3b77d6649af79585cf2ed6`.
The [result report](../../../docs/research/smart-gate-gui-polish-result.md) records
the preserved candidate/host/capture hashes, exact runnable preview, 34 passing
checks, strict Clippy and both CLAP/VST3 coexistence passes. Final actual-widget
CPU evidence covers seven states at 640×440/1000×620 and 100/150% scale. The
independent reviewer closed the two concrete visual findings after regeneration.

Native full-size open/normal close/reopen is logged, but occluded screenshots and
unavailable CUA prevented native input qualification. Actual editor constraints
reject the compact native preview; compact/DPI remain CPU-render evidence.
Whole-host idle CPU was about 0.65 core in one five-second observation, without
isolated attribution or matched native baseline. Native input, compact/DPI,
hidden scheduling and performance acceptance remain open for coordinator/owner
review; this result does not clear DSP93/115 or authorize a release/install change.
