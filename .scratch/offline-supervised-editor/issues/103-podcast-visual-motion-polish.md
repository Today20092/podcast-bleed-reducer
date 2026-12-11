# Podcast visual, motion and performance refinement

2026-10-30 reconciliation: retained clean scoped tip `2b0595f` is newer than
the historical results below. Inline shared numeric controls at `90d30da` /
`da703a5` already passed public UI RED/GREEN, all 73 tests, strict Clippy,
formatting and six CPU captures, as recorded in that branch's report. Remaining
work includes seek/hidden/interruption coverage, 110 ms indicators, bounded
Analysis gain, final comparisons/native qualification and review. No heavy
work ran today: coordinator preflight was below fixed memory requirements.
See [resumption](../../../docs/research/implement-spec-resumption-2026-10-30.md).
Status remains claimed; no broader acceptance is newly checked.

Status: claimed
Assignee: Claude implement-spec 2026-12-11
Readiness: ready-for-agent
Type: task
Blocked by: 96, 102
Related: 80, 84, 90, 101

## Scope and acceptance

Implement the owner's FabFilter/sonible quality target in the existing Podcast editor using the shared contract and 102's original visual study. Preserve the complete capture/label/Analyze/audition/recovery workflow; the waveform remains the main work surface.

- [ ] Replace default-looking control density with deliberate type/spacing, restrained sections, readable numeric controls, source/gain layering, a stable playhead and visible selection/focus. Keep actions reachable at 720×560 and 1000×680, 100/150/200% DPI, eight tracks and all readiness/error states.
- [ ] Implement 90's interruption-safe Catch up and visual value smoothing, useful meter/playhead feedback and reduced motion. Immediate audio/automation changes remain independent of visual interpolation. Do not smooth away captured audio transients or human-label boundaries.
- [ ] No ongoing animation when the editor is closed/hidden or when settled; schedule only current visible work, bounded by display width and visible lanes. Preserve keyboard, focus, hover help, selection and scroll semantics.
- [ ] Compare the same pre/post fixtures and build profile: event-to-state, peak/geometry/tessellation work, allocations, per-instance memory/CPU, idle/playback/resize and simultaneous instances. Treat 60 Hz as a presentation target, not a passed result. Report p50/p95/p99 and misses; measure native presentation separately from CPU geometry.
- [ ] Verify unchanged effective-envelope/format/state/automation behavior with relevant existing checks. Keep native listening/PDC/export acceptance separate; no 80 closure by screenshots or synthetic timing.
- [ ] Preserve tested source/artifacts and compact/full/DPI captures; independent Standards/Spec review before integration. Use existing guarded product scripts, one compiler job globally, no new GUI dependency without a demonstrated blocker and a separately measured integration proof.

## Results

2026-10-30 fresh CPU comparison: test-only `b5052b2` passes the unchanged waveform
case against untouched `d2b30c91`, plus separate gain and actual egui dispatch
cases. Matched source/lock/profile/tool identities and raw samples are preserved
under `%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/podcast103/20261030-cpu-b5052b2/`.
Waveform p99 totals are .991→.939 ms compact and 1.355→1.259 ms full; small sample
differences do not establish improvement. Gain-refresh p99 is 2.274/4.686 ms;
worst observed warm gain-case total is 6.253 ms. No 40-sample warm case exceeds
the 16.667 ms CPU budget. These are correlated CPU spans, not presented frames.
Strict lint/formatting and focused benchmarks pass. Registration-only `72cdbe5`
keeps the new timing cases out of ordinary parallel suites. Native presentation,
allocation counts, per-instance CPU/memory and listening/PDC/export remain open.

2026-10-30 normal native regression: artifact source `b41d51e`, evidence tip
`9d700cb`, preserves ordinary DLL SHA256
`d8b796862e9c0547d1c82a568708044bc8a64f42fd42023bb59e618e07eba6e2`
and its named normal ABI hosts outside the cache. Verified runtime files/notices
are beside both uninstalled format binaries. Receipt `230706-9133d720` passes
the actual normal CLAP and VST3 pair: Podcast state/foreign-Probe checks and
two-instance/channel/rate/buffer/transport cases. VST3 creates/releases an editor
without a window. No acceptance driver is exported. Full Session VST3 restoration,
runtime isolation, native presentation, listening/PDC/export and comparable
performance remain unqualified; 103 stays claimed. The overwritten cache DLL
is not the tested artifact; preserved candidate hashes are authoritative.

2026-10-30 bounded gain continuation: core `9881369` and UI `d3ebcbe` pass all
86 actual Podcast tests, strict library/test Clippy, formatting and independent
Standards/Spec reviews. The additive projection snapshots immutable analysis,
queries outside processing locks and rechecks source verification/revision;
visible columns have an eight-edge exact budget. Stale, unverified and dense
detail never becomes invented unity. UI meshes preserve gaps, legend avoids
human labels, and compact footer overflow is corrected. Source peaks and
Analyze-required sound semantics remain unchanged. Test-only fixture `b41d51e`
then passes all 24 ready/unverified/dense/stale compact/full 100/150/200% CPU
gallery cases with coherent production messages; representative images were
visually inspected. These are CPU geometry/capture results, not native DPI,
presentation or comparable performance acceptance. Last-Arc destruction is
outside the query budget. Normal DLL/format regression and performance work
continue; 103 stays claimed. See the
[continuation record](../../../docs/research/implement-spec-continuation-2026-10-30.md).

2026-10-30 independent review correction: actual native-adapter body source
`d16ef0d` stops hidden timed repaints before context/setter/workspace access,
reuses session cancellation and clears only the legacy drag anchor. A thin
trait forwarder reaches the tested frame-independent body. Actual caller RED
`222330-4d1e078d` fails before the guard; final actual-product suite
`222421-34b240de` passes all 80 tests and strict library/test Clippy
`222430-97e25e45` passes. Visible playback/idle polling resumes correctly;
committed selection/history stay intact. Root source review found no further
issue. Preserved executable SHA256:
`276f90b0115cb952533d49865528d9f6aa309bae83850ec8ac3223731ec2c87f`.
Component/adapter evidence does not establish native window delivery or broader
103 acceptance. Bounded Analysis gain remains next; ticket stays claimed.

2026-10-30 hidden-workspace continuation: product source `72727be` on
`Today20092/podcast-seek-resume` passes all 79 tests from the actual
`plugins/podcast/Cargo.toml` target, strict library/test Clippy, formatting and
diff checks. Hidden Catch up and stale primary-selection regressions fail before
the fix; the invisible component now reuses close cancellation before layout,
queries or animation. Selection, Alt zoom and Middle pan interruption are
covered while viewport, committed selection and follow are retained.
Final suite receipt `215915-cfa01c351edc438c9a969c1ece2dd43d` reports 79 passed
in 1.35 seconds; strict Clippy `215918-fb1a2b08882e4e77a2cd6be1bdf6141f`
passes in 3.91 seconds. Checks use the timeout-only policy without memory gates.
Earlier legacy-manifest lint and zero-match test attempts do not qualify the
product; these actual-target results supersede them. Native visibility,
bounded gain display and broader acceptance remain open; 103 stays claimed.

### Tested continuation — 2026-10-30

Scoped `Today20092/podcast-seek-resume` now contains backward-seek cancellation
`595d0aa`, close-animation cancellation `fa1f3f4` and shared gesture cancellation
`4083b0f`. The last slice passes all 76 library tests and formatting with finalized
guarded receipts, no remaining job PIDs and verified cleanup. Actual pointer
tests cover selection, Alt range zoom and middle pan across component close/reopen;
selection/follow and the interrupted viewport remain correct. Source review of
the Panel forwarding is separate from native callback delivery/hidden scheduling.
The preserved executable SHA256 is
`9516b908db9c592c7db73bebb10505a99c5fc85c0efefeb1e5c795cfa66a48e8`, under
`%LOCALAPPDATA%/CleanSlate/Podcast/Workflow103Checkpoints/20261030-gesture-close-green/`.
The selected target uses 109's documented pinned-linker workaround; no default
build policy changed. Indicators, bounded Analysis gain, final comparable captures,
strict checks and native acceptance remain open. Shared bounded-query work is
[110](110-bounded-exact-gain-query.md); this ticket stays claimed.

Current machine-green motion source `671c4b5c556bef51a6b1ccb53055f09e2943f274`: all 72 tests, formatting and targeted strict normal Clippy pass in receipt `20261027-105758-d786de06357743d2bef92408eb328502`. The finite 250 ms slide, local Reduced motion snap/stop behavior and existing navigation timing case are verified. The owner-authorized warm profile is fixed at 8 GiB start / 3 GiB running reserve / 2.5 GiB owned cap / 600 seconds, with immediate native physical >=8 / commit >=6 GiB preflight; script defaults are unchanged. Peak owned commit 1,801,764,864 bytes, minimum physical 11,908,128,768 bytes, minimum commit headroom 8,564,899,840 bytes, exit 0 and cleanup verified. A prior linker failure was repaired by reversible quarantine of the exact failed Podcast test incremental leaf, preserving other caches/dependencies and tested binaries; exact paths and receipts are in the report. The green test executable/source hash is preserved outside the worktree. This is not a normal plugin build or 103 completion. The heavy slot was released to 93; no further compiler/renderer/packaging work follows without coordinator grant.

Remaining: hidden/seek/interruption completion, 110 ms indicators, actual visual refinement preserving the full 96 workflow, final comparable performance/captures, relevant format checks and independent review. Status remains claimed and all broader acceptance unchecked; permanent base is still `13e6dfd`. Native 80 and blocked 81–83 remain unchanged. Historical checkpoints below are retained rather than rewritten.

While 93 owns the compiler, one next compact public UI RED was prepared (unrun): actual shared -18 dB / 22 ms / 120 ms controls plus Analyze and stale readiness must be visible without opening details. Inline-value behavior has not been implemented. Authorized pure styling refinements to header/audition/separators/Analyze are drafted but unverified; no compiler/indexer/renderer ran. The green motion source remains `671c4b5`, distinct from this pending visual/test draft. A bounded source-valid published Analysis gain view was proposed before any data/curve implementation.

After the coordinator returned the slot and approved the bounded Analysis gain seam, the single inline-values RED attempt on clean `a97e96b` was stopped during compilation: receipt `20261027-111158-855e01bb4f334fbe8c6cfc62f06f73fd`, `resource-blocked` / `low-commit-running`, cleanup verified. Same-process preflight passed; minimum commit headroom reached 3,207,901,184 bytes (2.99 GiB <3 GiB running reserve), minimum physical 9,217,495,040 bytes, peak owned commit 1,716,113,408 bytes. Fixed 8/3/2.5 GiB / 600-second warm profile stayed unchanged. No test executed, no semantic RED is claimed, no behavior implementation or retry followed. No compiler/helper remains. Visual WIP is unchanged; last qualified motion source remains `671c4b5`. Status remains claimed/unmerged; all broader acceptance stays unchecked.

Claimed 2026-10-27 from permanent Podcast tip 13e6dfd after 96 integration and 102 completion. Scope uses the existing egui/Session seams and shared visual contract; no framework migration. Gate 93 owns the sole heavy slot: only document/source inspection and one first RED test may be prepared until the coordinator grants execution. No production implementation or renderer/compiler execution has started. Native ticket 80 and dependencies 81–83 remain unchanged.

Coordinator subsequently granted the sole heavy slot. First public-egui/Session Catch up test produced semantic RED (instant jump) then GREEN for a finite 250 ms eased slide with selection/host transport unchanged. Comparable eight-track generated native-PCM baseline records cold and 40 warm query/draw/tessellation samples, p50/p95/p99, mesh counts/capacity at compact/full sizes. No visual refinement, reduced-motion implementation, gain/processing change or native/FPS qualification has landed. Context7 quota was exhausted; pinned egui 0.37 source supplied API documentation.

The next reduced-motion/stop regression could not execute: unchanged guard `20261027-102017-498887ecffda405da9a8ede99fe30316.json` stopped compilation on low system commit headroom (7.74 GiB, below 8 GiB running reserve), with cleanup verified. No semantic RED or GREEN is claimed for that test, and no reduced-motion implementation followed. No retry or threshold relaxation occurred. Keep all acceptance unchecked; finite-motion checkpoint still needs interruption/seek/hidden/reduced-motion completion, formatting, full relevant checks, visual slices and comparisons, final artifacts/captures and independent review. [Checkpoint and raw baseline](../../../docs/research/podcast-ui-polish-2026-10-27.md).

2026-10-27 owner-authorized resumption used the new ticket-specific outer compiler profile documented by canonical `0408d03`: 10 GiB physical start / 5 GiB running reserve / 4 GiB owned cap / 1,200 seconds, with one >=9 GiB commit-headroom preflight. Script defaults stayed unchanged. The single preflight passed at 12.84 GiB physical / 9.68 GiB commit headroom. The immediate guarded launch refused before process creation at 9.60 GiB physical and 5.57 GiB commit headroom: receipt `20261027-104400-65063aac05df4a0d8e23c0a16c8469fe.json`, `resource-blocked` / `low-memory-before-start`, process null, peak owned commit zero, cleanup verified. No compiler or test ran, no source implementation changed, and no retry/lower threshold followed. The reduced-motion/stop test remains unexecuted; status remains claimed and all acceptance unchecked.

A coordinator-reviewed new resource state authorized one fresh attempt under the same fixed profile. Immediate same-process preflight passed; `20261027-104941-ef7d976aada64eafb74aab5e726ae6dd` executed the prepared test and confirmed semantic RED: missing Reduced motion control. A narrow local checkbox/snap implementation followed. Its GREEN compile was then stopped by `20261027-105059-5c1c52f2990e4219a2f278b360beed45` for `low-commit-running` before any test executed; cleanup verified and no compiler/helper remains. The reduced-motion implementation is preserved but unverified; no visual refinement followed and no retry occurred. Exact successful-RED and stopped-GREEN resource measurements are in the report. Status remains claimed; no integration or native qualification.

## Comments

2026-12-11 (Claude implement-spec 2026-12-11): the coordinator reassigned this
ticket from the stale October Codex claim. Blocked, no code changed. The
integration branch `codex/implement-spec-2026-12-11` (development, `f7284da`)
contains no `plugins/podcast`; no commit reachable from it ever touched that
path. The Podcast product lives only on its permanent lane `codex/plugin-podcast`
(`13e6dfd`, per [product boundaries](../../../docs/plugin-products.md)), and the
scoped 103 work is 47 commits ahead of it on `Today20092/podcast-seek-resume`
(`d9d0918`). Building 103 on the integration branch would mean importing the
whole Podcast product into development, which the product-boundary decision
rules out. Before work can resume, the coordinator or owner must choose one:
(a) continue on `Today20092/podcast-seek-resume` and integrate into
`codex/plugin-podcast`, outside the implement-spec integration branch; or
(b) authorize moving the Podcast product into development. Remaining acceptance
is unchanged: indicators, bounded Analysis gain display, visual refinement,
comparable native presentation/CPU/memory captures and independent review.
Native DPI/presentation, listening, PDC and export stay owner work. Status
remains claimed.
