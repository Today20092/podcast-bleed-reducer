⚠️ DEGRADED: single-context (supervised read-only task prohibits non-Orca delegation; native Assessment A only).

# Smart Gate visual baseline and quality brief

2026-10-31 · GUI117 · Operate mode · target `plugins/smart-gate/src/editor.rs`.

## Evidence and limits

Editor source base: `a6ca1f6`. Checkout observed at `53153d9d20bdd119ad26bbbc72d1f98ba861288f`; its only difference from that base is the coordinator's GUI117 claim record. Observed editor SHA256: `52bb718e36115735ddfef50420bbc18d321402640ae38fa6fa49970f2be4a5c4`. This assessment precedes the implementation owner's changes.

Impeccable context loaded successfully; applied critique and Operate guidance. Product authority is the existing `plugins/smart-gate/PRODUCT.md`, `DESIGN.md` and `docs/design/plugin-ui-contract.md`. This report supplements the implementation owner's brief; it does not replace it. No builds, native host launches, runtime interaction, performance sampling, REA, dependency changes or production edits were performed. Graph lookup found Panel and the CPU test drawing helper; source reads filled graph filtering gaps.

| Evidence | Exact location | What it establishes |
|---|---|---|
| Inspected historical CPU render, full | `C:/Users/User/AppData/Local/CleanSlate/GateBlendCaptures/gate-current-1000x620.png` | Large signal canvas, gray/teal filled history, purple reduction, in-graph Range; old header/status/footer layout. PNG timestamp 2026-10-31 00:49:38 local. No source receipt beside image. |
| Inspected historical CPU render, compact | `C:/Users/User/AppData/Local/CleanSlate/GateBlendCaptures/gate-current-640x440.png` | Actual visible control/graph overlap in this historical image. PNG timestamp 00:47:48; cannot attribute overlap to current source. |
| Later retained CPU outputs, not visually inspected here | Same directory: `gate-{armed,bypassed,current,faulted,unprepared}-{1000x620,640x440}.ppm` | Files exist with later 00:54–00:55 timestamps; not interchangeable with the older PNGs, and not native evidence. |
| Current source | `plugins/smart-gate/src/editor.rs`, especially `Panel::graph`, `Panel::show`, `Panel::status` | Header/footer removal, third GR meter, 8 px inset, cursor-advance fix, 512-bin display, freshness and refresh policy. These are source expectations, not verified current pixels. |
| Historical native observation, secondhand | `C:/Users/User/orca/workspaces/podcast-automix-rust-gui/lusca/docs/research/smart-gate-waveform-editor-2026-10-31.md` | Reports actual editor capture and Freeze interaction after occlusion/host-size problems. Does not give a source-matched screenshot path; no independent native acceptance here. |
| Inspected smart:gate manual illustration | `C:/Users/User/Documents/Codex/Investigations/plugin-reference-89-manuals/manual-smartgate-page6.png` | Graph dominance, distinct activity/gate-state/signal layers, contextual controls and edge meters. Manufacturer illustration, not a live capture. |
| Inspected Pro-L 2 overview | `C:/Users/User/AppData/Local/Temp/cleanslate-fabfilter-ui-20261024/Pro-L 2/Html/images/overview@2x.jpg` | Broad level history, sparse reduction tags, edge metering, compact control layer. Manufacturer illustration. |
| Inspected Pro-Q 4 overview | `C:/Users/User/AppData/Local/Temp/cleanslate-fabfilter-ui-20261024/Pro-Q 4/Html/images/overview@2x.jpg` | Quiet guides, foreground data, small contextual pod within a dominant graph. Frequency-domain controls are inapplicable here. |

Reference provenance: `C:/Users/User/orca/workspaces/podcast-automix-rust-gui/lusca/docs/research/smartgate-native-reference-2026-10-31.md` records smart:gate 1.0.1 binary SHA256 `edeb18dcb0b7557123cc46036fd17b2d08cbd45d3bf1cb882e4b5a8a4a35f95c` and retained REA evidence `ev_b492a411c3bd3af57cf93f003629f2b891b6daaef387b5702dd5eac7c5c0ab79`. That record supplies identity, not this review's fresh binary verification. No vendor runtime, keyboard, motion or sound behavior was inferred from the illustrations.

A matching baseline was requested through the coordinator. Before settlement, the builder supplied fresh actual-widget CPU renders attributed to `a6ca1f6`, both visually inspected:

- `C:/Users/User/AppData/Local/CleanSlate/Gui117/before/gate-current-640x440.png`, SHA256 `969d1c99a8279e52f577c73f0e985e1da45ede4d1ea891226e7746d19afde3a5`.
- `C:/Users/User/AppData/Local/CleanSlate/Gui117/before/gate-current-1000x620.png`, SHA256 `2ab68710db46e43b8a3347827a915534376eea79c06343dcfe02adeca422bdbd`.

These confirm the compact overlap is fixed, footer/header removal succeeds, and the shared graph fills the editor at both sizes. The compact toolbar has room, with no visible collision. The GR column is visually strong and full-height at 6 dB; its scale differs from the adjacent level history. The pod obscures the low-level historical region, especially in compact view. The processed fill is attractive but largely masks coincident source data. Scale labels around the reduction/signal boundary are crowded; keep their units and strip ownership unmistakable. Builder source attribution is accepted for this baseline; full executable/source receipt remains the builder's responsibility. Native DPI, focus, host automation gestures, fault recovery and motion remain unverified. A screenshot cannot establish 60 FPS, audio quality or detector superiority.

## Intended outcome

A podcast/vocal editor should answer, in order: what signal arrived, what actually changed, and how much reduction is allowed. The existing gray source / teal processed / purple applied-reduction language is a specific, credible CleanSlate identity. Preserve it and the single-canvas composition; do not copy artwork, branded controls, sonible profiles/activity estimates or FabFilter EQ nodes. No toolkit migration is warranted by this evidence.

Keep one dominant signal view, a shallow applied-reduction strip on the same time axis, and IN/OUT/GR at the right. Range is the one precise working sound control; Bypass and temporary Enable/Disable gate retain their distinct safety semantics. Display controls remain visibly separate from processing controls. Fixed detector/timing values belong in contextual help, not fake editable knobs. Respect the owner's removal of permanent title, banner and footer copy; communicate exceptional state locally.

Representative review sizes: 1000×620 logical default and 640×440 compact, each at 100%, 150% and 200% display scale where the native host supports it. Scaling should preserve hierarchy and readable labels, not merely enlarge a clipped parent. At compact size reserve a stable control row below the graph and keep the meter lane and Range value visible. At full size spend added area on history rather than whitespace or more controls.

## Ranked fixes and concrete visual outcomes

1. **P1 — Make retained time and processing state truthful (source finding).** The right edge always says “Now”, including Freeze and stopped callbacks, while retained bins stop advancing. Enabled gate can also remain bypassed; current status is chiefly hover help. Relabel retained time as relative to the last/frozen sample and give Freeze a clear selected state; keep “live meters” distinct from frozen history. Make the bypassed+enabled combination understandable through the existing controls and keyboard-accessible help, without reintroducing a permanent status footer. A stopped meter clearing to zero must not imply that a retained purple segment is current attenuation. Preserve safe bypass/consent behavior.

2. **P1 — Give meters honest, readable geometry (source finding).** IN/OUT bars start at `gain_top` and end at `bottom - 28`, while signal dB guides map `wave_top..bottom`; equal levels therefore occupy different heights. Either align bars with the signal scale or provide an explicitly independent meter scale. GR has its own 0–6 dB magnitude; its upward fill differs from the downward reduction trace, so label endpoints/direction clearly rather than imply a common scale. Outcome: a glance can compare input/output levels and identify actual reduction without guessing units. Preserve clipping indication and stale-readout clearing.

3. **P2 — Protect trace legibility and compact fit (mixed evidence).** Historical compact PNG overlaps graph, controls and timing text; current source has removed the old text and advances the layout cursor, so this is a regression test obligation, not a fresh failure claim. Range's fixed 265×43 pod still covers lower-left low-level history. Keep its footprint quiet and predictable, avoid axis-label collisions, and retain a clear source outline when teal coincides with gray at unity. Repeated Original/Processed labels inside the graph and below it should earn their space; pair trace identity with visibility selection rather than add another legend box. Outcome: 640×440 remains readable, no controls cover the time ruler, and subtle 0–6 dB differences remain inspectable.

4. **P2 — Finish precision interaction and typographic hierarchy (source risk; native unverified).** Current graph labels use proportional 12 px text, primary controls inherit standard widget styling, and meter numerals can change width. Use the existing font family, stable numeric alignment and a restrained type scale; units should read as support, current values as data, guides as background. Keep quiet guides but verify contrast on native dark rendering. Range must expose exact entry, bounds, clear focus, keyboard steps and predictable cancel/commit. Tab traversal must include Range, Bypass, gate, Freeze and visibility in a logical order. Source currently begins/ends a Range host gesture on each changed response; verify drag automation grouping in a real host before calling this professional precision behavior. Do not hijack DAW transport shortcuts or invent global bindings.

5. **P2 — Reduce unnecessary idle work only with evidence (source finding).** `show()` requests 16 ms while active/unfrozen, 33 ms while frozen/live, and 100 ms when stale. Unfrozen stale frames still read all 512 history positions and rebuild graph geometry. This is a plausible idle cost, not a measured CPU regression. Reuse unchanged history/geometry if profiling warrants it; retain bounded polling or another proven wake mechanism for callbacks, host automation and worker readiness. Outcome: no decorative redraw loop, prompt live updates and no delay in fault/state discovery. Do not change DSP time constants to make visuals smoother.

Strengths to retain: large data area; original/processed/applied-effect distinction; real callback-derived values; bounded history; explicit display-only Freeze; safe temporary consent and saved Bypass. Fresh baseline CPU pixels validate the current source's cleaner hierarchy and compact fit, but do not qualify native interaction.

## Motion and refresh principles

Audio truth updates immediately. Any visual smoothing must be presentation-only and must not hide clipping, stale input, failure or an abrupt bypass. No introductory animation, breathing highlights or continuously animated controls. Use brief local hover/focus transitions only if they add feedback; do not add animation simply to meet a design style. Freeze holds history while actual meters continue. Reset/generation changes must not visually join unrelated histories. No invented samples to fill missing data.

Measure active, frozen-live, stopped and hidden/closed states separately using the same source, host, format, signal, size and scale. Record process CPU, redraw requests and graph preparation separately; none is presented FPS. Check that hidden/closed editor activity actually stops or falls to the host's expected baseline. The current 16/33/100 ms intervals are requests, not frame-rate guarantees. Evaluate responsiveness under a deliberate host load only after a matched idle baseline; no extra compiler or native host is authorized for this review.

## Scoped heuristic assessment

Provisional source/CPU-image assessment, not native usability scores: system status 2/4; domain mapping 3/4; user control 3/4; consistency 2/4; error prevention 3/4; recognition 2/4; efficiency n/a (native keyboard unknown); minimalism 3/4 (fresh baseline is graph-led and uncluttered); error recovery 2/4 (fault text preserves audio but recovery is not explained in-graph); help 2/4 (useful hover details, keyboard access unknown). No aggregate ship score is appropriate across unavailable interaction evidence.

For a first-time podcaster, the main risk is interpreting “Enable gate” as audible processing while Bypass remains on. For an experienced engineer, meter-scale mismatch and uncertain automation gesture grouping undermine trust. For a keyboard/low-vision user, hover-only details and unverified native focus are acceptance gaps. Five named controls plus a Range control are manageable when grouped by processing versus display; their count does not justify adding menus or hiding the primary flow.

## After-change review checklist

- Record source commit plus dirty diff, editor source hash, plugin/host executable paths and hashes, format, capture time, logical size and DPI. Retain baseline and after images separately; identify CPU renders explicitly.
- Inspect matching native 1000×620 and 640×440 captures: no clipped labels, overlapping controls, lost meter units, or Range/time-ruler collisions; no unrequested permanent banner/footer.
- Cover unavailable preparation, ready/disarmed, enabled+Bypass, enabled/current at unity and actual attenuation, Range 0 and 6 dB, fault, stopped callbacks, Freeze with live meters, both traces hidden, and reset/reopen. Mark states unavailable while DSP93 remains unfinished; do not fabricate them.
- Verify current meters clear after the defined 250 ms freshness boundary while retained history remains visibly historical; inspect frozen time wording and discontinuities after reset.
- Verify gray/teal separation at unity, small reductions and low levels, plus clearly labeled independent dBFS and GR scales. Do not judge detector accuracy from signal graphics.
- Native keyboard pass: Tab/Shift+Tab order, visible focus, activation, Range exact entry/step/bounds/cancel, disabled gate explanation and focus preservation after lifecycle changes. Verify host drag automation gesture grouping and that typing does not trigger DAW transport unexpectedly.
- Compare idle, live, frozen-live and hidden/closed CPU/redraw evidence with identical conditions. Report measured latency or presentation only if an appropriate instrument actually measured it; retain cancellation and the single-build-owner policy.
- Reinspect actual failure and recovery feedback. Original audio preservation must remain true; a UI improvement does not qualify unfinished DSP93 or full product readiness.

Questions skipped: this is a concrete coordinator-owned review brief with a baseline capture request already sent; no local user prompt is needed.

Skipped: new builds/hosts, native interaction, profiling, listening and fresh vendor analysis. Risk: current-source visual and interaction acceptance remains pending matched captures and a later supervised review.
