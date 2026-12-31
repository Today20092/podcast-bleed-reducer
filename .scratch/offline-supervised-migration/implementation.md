# Offline supervised editor implementation sequence

2026-12-30 [Post-2.0 priorities and tickets](../../ROADMAP.md#planned-after-20). The list gives product priorities. Each ticket's dependencies still determine build order. The first investigation for [139](../offline-supervised-editor/issues/139-risky-cuts.md) identifies candidate evidence and the next fixture checks. [140](../offline-supervised-editor/issues/140-out-of-sync-warnings.md) and [141](../offline-supervised-editor/issues/141-instant-strength-comparison.md) cover sync warnings and temporary strength comparisons.

2026-12-27 OWNER DECISION, automatic ownership: the four tiers of the [automation research](../../docs/research/automation-and-diarization-models-2026-12-27.md) are accepted for later work under the [automatic ownership specification](../automatic-ownership/spec.md), with 15 tickets in `.scratch/automatic-ownership/issues`. Nothing is started. When the owner starts it, begin with 01 (owner) and 02 (agent), then 03, 04, 06 and 07. The specification holds the dependency table.

2026-12-16 OWNER DECISION, gain editing removed ([132](../offline-supervised-editor/issues/132-remove-gain-editing.md)): the gain-point mode, gain points, selected-range and point edits, their commands, shortcuts and undo, and the Preserve and Attenuate protections are removed. Automatic envelopes, the sound dials and their undo, speaker examples, Solo, audition and export stay. Older projects open, and keep an untouched backup before the first overwrite. Status is in the ticket. The next release version needs the owner's decision.

2026-12-16: [72](../offline-supervised-editor/issues/72-project-sponsorship-donations.md) is done. Its startup message, keyboard, compact-window and theme checks passed, and destinations match across GUI, README and GitHub funding. Dialog scrolling now works: an inactive focus scope no longer blocks scroll requests.

2026-12-16 OWNER DECISIONS: [22](../offline-supervised-editor/issues/22-local-storage-cleanup.md) is done; the retired 12.6 GiB recovery `target` was deleted with the owner's approval. [74](../offline-supervised-editor/issues/74-stable-1.1-release.md) is superseded by [129](../offline-supervised-editor/issues/129-next-stable-release.md), a release from current `main` that waits for the owner. The time-saved stage of 72 moves to deferred [130](../offline-supervised-editor/issues/130-time-saved-feedback.md). Active work is the desktop app: 72, 100, 109 and 129.

2026-12-16: Owner-requested export feedback, [118](../offline-supervised-editor/issues/118-export-feedback.md), recovered from `origin/wip/development-snapshot-2026-12-16` and ported to `ExportSession` on `main`: a persistent completion or failure notice beside the export controls. The owner's SD-card error was not reproduced; storage behavior is unchanged.

2026-12-16: Two trackers recovered from an unlanded snapshot join the record. [Guided background analysis](../guided-background-analysis/issues/00-parent-guided-background-analysis.md) is ready-for-agent and is being implemented at the owner's request. [Codebase architecture improvements](../codebase-architecture-improvements/issues/00-parent-codebase-architecture-improvements.md) records refactors already on `main` (`src/storage`, `src/delivery`, `src/legacy`). The owner rejected the first-run tutorial (ticket 112); it was removed and must not return.

2026-12-14 OWNER DECISION, plugins paused: Smart Gate and Podcast are set aside to be rethought. Tickets 75, 76, 78, 80, 81, 82, 83, 85, 86, 93, 94, 103, 114, 115, 116 and 117 are deferred, and the plugin source left `main`. This supersedes every plugin entry below. [Paused plugins](../../docs/product-workspaces.md) lists the restore tag, branches and how to resume. Active work is the desktop app: 22, 72, 74, 100 and 109.

2026-10-31 Smart Gate draft completion plan (ticket planning, not execution):

1. Existing93: finish the actual detector/worker/audio foundation.
2. [114](../offline-supervised-editor/issues/114-smart-gate-algorithm-parameter-contract.md):
   settle the original vocal/podcast algorithm and full parameter contract;
   can be planned alongside93.
3. [115](../offline-supervised-editor/issues/115-smart-gate-processing-controls.md):
   implement that complete processing/control contract after93 and114.
4. [116](../offline-supervised-editor/issues/116-smart-gate-working-plugin-delivery.md):
   verify and deliver the actual working VST3/CLAP candidate after115.
5. Existing94: separately refine/wire the GUI against the stable backend;
   reconcile its expanded dependencies after114 is accepted.

114–116 are draft needs-triage tickets, not new AFK-ready work. Research recommends
the existing Silero v6.2 weights plus independently defined gate DSP, not copying
the vendor's extracted models. Numeric defaults, feature boundaries and GUI
contract must be fixed in114. Keep verification focused on actual changed audio,
parameter/state behavior and a short listening check. No code, build or GUI work
was started by this planning update. Earlier memory-guard records below remain
historical under completed111 and the owner's later overrides.

2026-10-28 Gate 93 checkpoint: scoped worker `64c5525` / callback `af4d921` pass 17 library tests, formatting and strict library/test Clippy after actual worker/stereo/callback RED/GREEN. Owner-authorized unused tool-server cleanup restored warm-test headroom; guards remained unchanged. [Current report](../../docs/research/smart-gate-resumption-2026-10-28.md) preserves the tested executable and receipts. Native compilation preflight 9.76/7.82 GiB fails the separate 10/9 GiB requirement, so no larger build/host ran. Native arming/readiness, realtime deadline/allocation, CLAP/VST3/PDC/runtime packaging and listening remain; 93 claimed, 94 blocked, no permanent-lane integration. Earlier pass-through statements apply to historical source/native candidates.

2026-10-28 [Google Rust correction scope](rust-guidelines-corrections.md) is implemented: 104–107 done, combined 618aed8 four-platform GREEN, Standards 0 / Spec 0, integrated 31e2c33. [Verification and cleanup receipt](../../docs/research/rust-guidelines-corrections-2026-10-28.md) retains actual RED/GREEN sources, the refused local default-policy check and remaining in-use worktree archives; no local build/native/listening or release qualification is claimed. Earlier ready/pending descriptions of this batch are historical.

2026-10-27 approved desktop audit correction batch: [spec](rust-guidelines-corrections.md), tickets [104](../offline-supervised-editor/issues/104-recover-worker-start-failures.md), [105](../offline-supervised-editor/issues/105-share-derived-acoustic-evidence.md), [106](../offline-supervised-editor/issues/106-document-updater-unsafe-contracts.md), [107](../offline-supervised-editor/issues/107-document-timing-model-contracts.md). All have no ticket blockers. Use isolated worker branches based on codex/rust-guidelines-corrections; coordinate one guarded compiler globally, complete scoped acceptance and independent Standards/Spec review before closure. No release/plugin integration or optional style migration is authorized by this batch.

2026-10-27 next resumption follows the protected app-recovery checkpoint, not another threshold reduction: fixed warm 8/3/2.5 GiB profile, native preflight>=8physical/>=6commit, one compiler. Motion source671c4b5 is72-test/targetedClippy/fmt green; Gate policybb9e1a4 is8-library-test/fmt green, no callback integration. Current103tip8ce5a62 is unverified visual WIP; prepared worker RED remains unrun. Stop at the3GiBfloor. Completed-agent archival did not reclaim tool-server memory; preserve all code/worktrees and verify the one app recovery before continuing. See [memory findings](../../docs/research/cleanslate-memory-recovery-2026-10-27.md).

2026-10-27 newly authorized resource profile for resumed 93/103 checks: 10 GiB physical start / 5 GiB physical-and-commit running reserve / 4 GiB owned cap, 1200 s, commit preflight at least 9 GiB, one Cargo job globally. Owner explicitly permits a reduced reserve; this supersedes earlier no-relaxation text only for this bounded attempt. Preserve all old receipts/source distinctions. 103 gets the first compiler batch; 93 may prepare but cannot compile until explicit handoff. Stop on any new resource failure without a threshold-lowering loop.

2026-10-27 post-reboot execution frontier: 96 done/integrated at permanent Podcast `13e6dfd`; scoped 93 state/arming source `c66f8ba` passes six library tests but callback remains unity and all engine qualification is open. Scoped 103 partial motion `d2b30c9` passes its first targeted Catch up test and baseline fixture; reduced-motion/stop tests remain unexecuted in `603fc7e`, final clean checkpoint `bb9ceb3`, not for integration. The next compilation hit low-commit-running at 7.74 GiB (<8 GiB reserve) with 1.65 GiB owned peak; cleanup verified and all heavy work stopped without retry. Resume from explicit green/unverified distinctions after a safe resource change. 94, native 80 and 81–83 remain blocked/unqualified as documented; recovery heartbeat deleted.

2026-10-27 96 completed and independently integrated into permanent Podcast at `13e6dfd` (tested source `6070569`, 70 tests, strict Clippy, normal CLAP/VST3 checks, refreshed six captures and verified artifact copies). 103 becomes eligible from that exact product tip; do not import the desktop branch. 93 retains the only heavy slot until explicit handoff, so 103 preparation must remain non-compiling. Native 80/81–83 and standalone runtime/performance limits remain unchanged.

2026-10-27 boot recovery verified: new boot `2026-10-27T13:48:55.5000000Z`, initial physical/commit availability 17.03/17.70 GiB. Recovery heartbeat deleted. 96 owns the only guarded compiler slot; 93 preparation remains non-compiling until explicit handoff. Complete scoped tests/source/artifact/capture preservation and review before product-lane integration or closure. Existing native/listening and quality limits remain unchanged.

2026-10-27 new implement-spec pass: the default guard refused startup before any process at 3.59 GiB free physical / 1.30 GiB commit headroom, receipt `20261027-093309-2983749bfe4e46f383b2142619d5ba65.json`. Keep compiler defaults unchanged and do not loop retries. Podcast `6070569` / Gate `d734bbd` are retained; no product merge or ticket closure. The completed [bounded deployment audit](../../docs/research/gate93-runtime-packaging-2026-10-27.md) identifies static ORT's DirectML/MSVC prerequisites, incomplete preserved detector packaging and required candidate-local loader/notice checks in 93. No runtime/link strategy is selected. Existing CI runs desktop checks and is not a substitute for the pending product-specific validation as configured.

2026-10-27 visual refinement: owner requests FabFilter/sonible-quality appearance, animation and performance. 102 completes an original animated study plus frozen compact/full renders and bounded checks; it does not ship a GUI or change frameworks. Implement the strengthened contract under Gate 94 after 93, and Podcast 103 after final 96 verification/integration. Preserve immediate audio/automation behavior, independent visual motion, bounded visible work and native pre/post CPU/memory/presentation evidence. Latest physical availability 13.93 GiB kept compilers stopped; lightweight artifact generation does not relax the heavy policy.

2026-10-27 Gate claim: 93 has only a read-only design/claim checkpoint `d734bbd` on `codex/smart-gate-realtime-93`; no implementation or heavy work. Resume with state restore/default-bypass/explicit-arm tests before bounded inference and gain policy once resources permit. Permanent Gate remains `c7513c8`; 94 is still blocked. No ORT deployment or live speech preservation qualification is implied.

2026-10-27 resource checkpoint: 96 stays claimed at `6070569`; reviewed source fix `47e83bb` is not merged into the permanent Podcast lane pending its corrected focused regression, Clippy, build and refreshed captures. The final guard attempt launched no process at 13.82 GiB physical RAM (<14 GiB start). Prior 69-test/ABI/driver evidence and external artifacts remain valid for their identified earlier source only. No further heavy retry or reboot; resume the [recorded checks](../../docs/research/podcast-workflow-acceptance-2026-10-27.md) when policy permits, then review/integrate. 80/81–83 and Gate 93/94 retain their dependencies/qualification limits.

2026-10-27 extension closure: 101 is done with pinned Clay/Raven source, licences and integration risks, plus seven exact Downloads-to-extracted-artifact identity chains and verified manual UI references. Keep current egui work; possible Iced comparison remains conditional on a concrete limitation. No framework build, migration or comparative performance/native-host acceptance occurred. The reopened status below is superseded; 96 remains independent.

2026-10-27 scope extension: 101 is claimed again for the owner's additional Clay/Raven research and Downloads sonible reconciliation. Its initial evidence remains accepted; these additions are independent of ongoing 96 and do not switch frameworks.

2026-10-27 research completion: [101](../offline-supervised-editor/issues/101-plugin-gui-framework-and-vendor-stack-research.md) is done with a cited open-source GUI comparison and exact-hash bounded vendor stack evidence. The recommendation retains current egui delivery, with a narrowly specified Iced editor prototype as a possible later comparison; no framework migration is selected. Ongoing 96 correctness/qualification continues. Earlier claimed-101 text below is historical.

2026-10-27 independent research frontier: [101 — Open-source plugin GUI framework and vendor stack research](../offline-supervised-editor/issues/101-plugin-gui-framework-and-vendor-stack-research.md) is claimed from the owner's request. It compares current primary documentation/licenses and bounded vendor artifact evidence before recommending any migration prototype. Ongoing plugin correctness work continues; no framework switch is implied.

2026-10-26 implementation follow-up: [100 — Project save location and parameter presets](../offline-supervised-editor/issues/100-project-save-location-and-parameter-presets.md) is implemented and claimed by Codex for remaining native acceptance. Full local checks: 378 passed / 20 existing ignored; strict Clippy, fixtures, GUI build and executable self-check passed. Standard Save / Save As preserves independent recovery and protects against forged destination metadata; factory/custom four-control presets share validation and undo. The extension guide and ticket record evidence. Computer-use permission is pending; complete or explicitly waive the unchecked native matrix before marking done.

## Current implementation checkpoint — 2026-10-26

2026-10-27: 92 is done for bounded category smoke coverage and causal/technical feasibility. Final reviewed implementation `1ddff266aa8d993c73b1c941eb89b912106534d8` and closure are integrated by verified fast-forward into permanent Gate `c7513c8d0f2cc975ce81393bf42623a135047738`; Podcast identity remains integrated at `da9b297`. Nine tickets are complete in this batch: 88, 89, 90, 91, 92, 95, 97, 98 and 99. Ticket 93 is unblocked only for a default-bypassed, explicitly armed engineering prototype with conservative original fallback. Low whisper/laughter responses remain a strong preservation risk; callback/native-host/PDC/sound qualification remains open. Ticket 94 remains blocked by 93; 96 is claimed and in progress. Desktop receives tracker/evidence only. Earlier counts and claimed/blocked descriptions below are historical where superseded here.

Post-reboot update: 91 is done after standard guarded tests/strict Clippy/build and actual CLAP/VST3 identity/state/bypass/pass-through/coexistence plus preserved-probe regression acceptance. Tested source 10180cb and candidate hash/path are in ticket 91. The authorized reboot restored compiler headroom; its one follow-up resumed and was deleted. Gate remains a pass-through prototype; 92 detector feasibility is now unblocked. The earlier claimed/blocking description below is historical for 91; 95 remains claimed.

Completed on development: 88 resource guard, 89 bounded reference ledger, 90 original UI contract/mockups, 97 format/host matrix, 98 desktop/updater audit and 99 resumable command coordinator. See the [handoff](../../docs/research/implementation-progress-2026-10-26.md) and individual tickets for acceptance evidence and limitations.

91 Smart Gate and 95 Podcast have source prepared on their own feature branches, not merged into their permanent product branches. Both stay claimed until actual compilation, unit/event/state and format checks pass under the unchanged resource policy. Thus 92–94 and 96 remain dependency-blocked; 81–83 still require actual completion of 80. Source preparation and successful metadata are not product qualification. 74 artifact verification remains blocked by local transfer HTTP 403, with signing/publication and prior owner-only checks still separate. No real overnight coordinator run or schedule was started.

## Prepared plugin and overnight leaf queue — 2026-10-25

Read [the overnight runbook](../../docs/plugin-overnight-plan.md) and [machine queue](../plugin-products/overnight-queue.json). Leaf tickets [88](../offline-supervised-editor/issues/88-memory-bounded-execution.md) and [99](../offline-supervised-editor/issues/99-overnight-checkpoint-runner.md) implement/test the resource guard and resumable execution before unattended heavy work. [89](../offline-supervised-editor/issues/89-plugin-reference-rea.md) → [90](../offline-supervised-editor/issues/90-plugin-ui-design-contract.md) supplies bounded REA and original designs. Gate: [91](../offline-supervised-editor/issues/91-smart-gate-product-identity.md) → [92](../offline-supervised-editor/issues/92-single-input-detector-feasibility.md) → [93](../offline-supervised-editor/issues/93-smart-gate-realtime-engine.md) → [94](../offline-supervised-editor/issues/94-smart-gate-interface.md), with UI depending on 90. Podcast: [95](../offline-supervised-editor/issues/95-podcast-product-identity.md) → [96](../offline-supervised-editor/issues/96-podcast-workflow-and-acceptance.md), also depending on 90, retains 80 acceptance then 81–83. [97](../offline-supervised-editor/issues/97-plugin-format-host-coverage.md) resolves host/VST2 coverage; [98](../offline-supervised-editor/issues/98-desktop-update-readiness.md) audits desktop/update residuals. All exact dependencies are in the tickets; readiness never bypasses them. This queue is prepared, not started.

# 2026-10-25 product split amendment

The owner accepts three products and independent plugin workspaces. [87](../offline-supervised-editor/issues/87-separate-plugin-products-workspaces.md) owns source-preserving organization; [85](../offline-supervised-editor/issues/85-smart-gate-plugin.md) owns the single-input live Smart Gate and [86](../offline-supervised-editor/issues/86-podcast-plugin.md) owns the post-production Podcast plugin. See [product boundaries](../../docs/plugin-products.md). This supersedes combined-mode product plans without closing unfinished runtime checks. Desktop retains `development` and its existing queue; plugin changes stay on `codex/plugin-smart-gate` and `codex/plugin-podcast`.

Podcast continues 80's outstanding native sound/export/PDC/save checks before the existing blocked 81–83 sequence. Navigation 84 remains done. Smart Gate starts with separate identity and detector/latency design before single-input gating; shared code/format test infrastructure may be reused, not assumptions about offline ownership quality. VST3/CLAP primary and VST2 desired legacy coverage retain adapter/licensing/native-host gates. No published-package change.

2026-10-25 [84](../offline-supervised-editor/issues/84-plugin-waveform-navigation-performance.md) scoped completion: installed 0.0.6 **94CF0D** now has native FL quick-drag/keyboard/zoom/pan/follow functional evidence in addition to 59 tests. The receipt records unsupported native gesture combinations and presentation/quality limits. This supersedes the final-native-check pending entries below; 80's broader acceptance and 81–83 dependencies are unchanged.

2026-10-25 final [84](../offline-supervised-editor/issues/84-plugin-waveform-navigation-performance.md) installation: checked 0.0.6 **94CF0D** is published and both Common Files links match. The separate test-host file lock is cleared and prior output preserved. Final native interaction acceptance remains pending; the following publication-blocked entry is historical.

2026-10-25 owner-reported plugin navigation/lag: [84](../offline-supervised-editor/issues/84-plugin-waveform-navigation-performance.md) is claimed and unblocked for this corrective work without waiting for 80's native acceptance. [Receipt](../../docs/research/plugin-navigation-delivery-2026-10-25.md) records 59 passing tests, measured batching/index work and preliminary native FL evidence. Final 0.0.6 publication/native retest awaits release of the host's loaded-file lock; follow-ups 81–83 keep their existing dependencies.

2026-10-25 checked Session 0.0.5: [80](../offline-supervised-editor/issues/80-plugin-session-capture-analysis.md) implements source-time capture/cache, exact validation, eight-participant shared labeling and maintained desktop analysis, replacing the paired streaming recipe as the new workspace's analysis path. [Delivery receipt](../../docs/research/plugin-session-delivery-2026-10-25.md) records all automated checks and linked artifact identity; owner native acceptance remains required. Follow-ups 81–83 cover host sound/override integration, reusable analysis and metadata/recovery after 80. Vendor installation is not a dependency. Old 0.0.4 state/streaming behavior remains a compatibility path, not the Session implementation.

2026-10-24 accepted plugin scope: [Q1–Q19 are confirmed](plugin-modes-interview.md). Next Session work must separate persistent source-time/cache identity from transport safety epochs, add scoped instance discovery/control and up-to-eight-track ownership using the desktop analysis approach. Live Mic is a separate later detector/gate contract. Do not treat 0.0.4's 30-second rolling history or paired energy/coherence recipe as fulfilling this scope. sonible public-reference findings are recorded; installed-build research remains dependent on the owner obtaining those artifacts and is not evidence of recovered internal algorithms.

2026-10-24 ticket 78 waveform candidate: the owner confirms retrospective frozen-history selection. Version 0.0.4 implements the new editor and bounded history/label persistence with 28 tests, actual format hosts, strict Clippy and inspected full/compact offscreen renders passing. See [delivery receipt](../../docs/research/plugin-history-delivery-2026-10-24.md); linked outputs are updated and prior builds preserved. Owner native appearance/interaction and real audio/export checks remain required before closing 78. This does not qualify CLAP attenuation, VST2 or other platforms.

2026-10-24 plugin UI correction: owner rejects ticket 78's 0.0.3 form editor and requests waveform history inside the plugin with the full application's visual workflow. The [installed FabFilter REA investigation](https://github.com/Today20092/cleanslate-private-research/blob/main/docs/research/plugin-waveform-ui-2026-10-24.md) records evidence and a proposed retrospective-selection design. Ticket 78 stays open; rebuild the interaction rather than treating the delivered capture form as accepted. Current binaries/DSP remain unchanged by this research pass.

2026-10-24 supervised plugin listening candidate: [78](../offline-supervised-editor/issues/78-supervised-plugin-listening-build.md) delivers Windows VST3 0.0.3 with an embedded editor, bounded room/solo/overlap calibration, the shared desktop logistic trainer, a separately versioned streaming feature recipe and delayed attenuation/monitoring. All 18 plugin tests, both actual format hosts, strict Clippy, 371 repository/shared tests, GUI BuildOnly and desktop self-check pass. Existing development links now serve the checked binary; prior outputs are preserved. Owner native editor/listening/PDC/save-reopen/export acceptance remains open. CLAP includes editor/calibration/diagnostics but attenuation is disabled pending native export qualification; VST2 and other platforms remain follow-ups. This prototype does not claim desktop feature/quality parity or a release.

2026-10-24 lightweight plugin validation: [77](../offline-supervised-editor/issues/77-headless-plugin-checks.md) is done. Every probe build now runs actual CLAP and VST3 headless processing checks before publishing to development links. No routine DAW sessions are required. Ten unit tests and both ABI hosts pass; the known CLAP export mismatch is safely reproduced but unresolved in 76. Broader VST3/CLAP platform packaging/calibration/inference remain future work under 67; owner defers AAX/AU and retains VST2 as a legacy target.

2026-10-24 shared-audio proof: [76](../offline-supervised-editor/issues/76-fl-studio-shared-audio.md) is claimed, with the version 0.0.2 software checks complete and native queue qualification pending. Existing owner-tested timing in 75 supplies its prerequisite; 75's broader matrix stays open. The tested candidate is published to the existing development links after prior-build preservation. No attenuation/model or desktop code changed. Next step is owner playback/export evidence for validated PCM windows before connecting calibration.

2026-10-24 plugin host proof: owner-authorized [75](../offline-supervised-editor/issues/75-fl-studio-plugin-prototype.md) is claimed and unblocked for the first FL Studio Windows pass-through prototype under discovery [67](../offline-supervised-editor/issues/67-live-clap-vst3-discovery.md). This is a separate experimental Cargo workspace, with no desktop audio changes. VST3/CLAP build first; VST2 remains a requested target with adapter/licensing unresolved. Native FL acceptance belongs to the owner at their request.

2026-10-23 updater delivery: [73](../offline-supervised-editor/issues/73-github-release-in-place-updates.md) is done for the accepted Windows-first/manual-fallback scope: signed whole-package installation, safe close, worker draining, journaled helper/rollback, startup health and explicit cleanup. Checks passed 370 tests (20 ignored), strict Clippy, script fixtures, nine packaged Windows cases and the production-key GUI/offline self-check. The [receipt](../../docs/research/portable-updater-delivery-2026-10-23.md) records hashes and limits. Public 1.0.0 still requires a future trusted manual bootstrap replacement; no release/version bump occurred. This supersedes earlier updater preparation-only notes.

2026-10-23 purchase-stage integration: owner-accepted [72](../offline-supervised-editor/issues/72-project-sponsorship-donations.md) is committed to development after 359 passing tests (20 ignored), strict Clippy, script fixtures, GUI build and executable self-check. The [receipt](../../docs/research/support-purchase-delivery-2026-10-23.md) records source/build identity and appearance acceptance. The later savings stage and unperformed checks keep the whole ticket open. No version bump or publication is included.

2026-10-23 verification: 72's optional purchase stage passed final local checks (359 passed, 20 ignored), strict Clippy, script fixtures, GUI BuildOnly and package self-check; see the [receipt](../../docs/research/support-purchase-delivery-2026-10-23.md). Whole-ticket acceptance stays open for native/checkout review and savings feedback. Ticket 73 now records an accepted Windows-first/manual-fallback boundary and ready-for-agent implementation design; runtime work remains outstanding. Ticket 67's two prototype goals and short-example workflow are confirmed, with detailed host proofs still open.

2026-10-23 follow-up decisions: 72's optional purchase stage is implemented in the working tree with Ko-fi/GitHub Sponsors, registered commands, first-launch dismissal, roadmap and funding copy; retain its later time-savings stage as incomplete. Ticket 67 has an owner-confirmed two-prototype workflow based on short DAW examples rather than a required full capture pass. Ticket 73 has an accepted Windows-first/manual-fallback boundary and a concrete signed-package/recovery proposal. Neither plugin nor updater runtime is implemented; scoped proofs/checks and accepted implementation readiness still govern work.

2026-10-23 owner requested work on discovery 67 and features 72/73. Tickets 72/73 are claimed for preparation; readiness still requires payment/recipient decisions (72) and a concrete package/authenticity/recovery design (73). Ticket 67 separates live solo OBS gating from offline DAW multitrack analysis and remains an interview, outside the accepted offline engine implementation queue. Do not treat claimed discovery as a completed specification or reopen the finished stable release batch.

2026-10-22 stable publication: ticket 71 is done after main promotion, all four tagged native packages, artifact/checksum verification and explicit owner authorization. Stable v1.0.0 is public; the publication-triggered README update is merged only after required checks. The [receipt](../../docs/research/stable1-release-receipt-2026-10-22.md) records identities and limits. Cleanup 22 remains the only active implementation item in this queue; proposals/discovery remain separate. This supersedes earlier pending-release statements and counts.

2026-10-22 owner-requested ticket additions: sponsorship 72 and whole-package GitHub updating 73 are recorded below as unclaimed proposals. Neither changes the stable preparation batch or claims implementation readiness.

2026-10-22 owner-authorized stable preparation: [71](../offline-supervised-editor/issues/71-stable-1.0-main-promotion.md) is claimed for stable 1.0.0 metadata/docs/automation and a checked development-to-main merge PR. It adds one active release task to the existing cleanup queue. The earlier menu/action acceptance and owner instruction against further computer control remain in force; public package status must remain factual.

2026-10-22 owner-accepted development integration: menu redesign 60, registered actions/shortcuts 63 and toolbar icon cleanup 69 are done. The owner approved the development appearance and explicitly waived further computer control. The [combined receipt](../../docs/research/menu-actions-integration-2026-10-22.md) records software checks, source/executable identity and unperformed native automation. This supersedes their earlier pending-owner/ready states; no release is published.

2026-10-22 release policy: [68 — Semantic versioning and stable release policy](../offline-supervised-editor/issues/68-semver-release-policy.md) records the owner-accepted 1.0.0 target and the [release guide's compatibility/versioning rules](../../docs/releasing.md#versioning-and-stability). This is a documentation task; the currently published alpha.8 identity and existing feature queue are unchanged. A release-specific preparation ticket will own version metadata, current public copy, automation readiness and publication checks.

2026-10-22 alpha.8 shipped: [v0.1.0-alpha.8](https://github.com/Today20092/podcast-bleed-reducer/releases/tag/v0.1.0-alpha.8) publishes annotated tag source `24361a2aa201fb7e22258f44a2a1be4626d58ce1`, promoted by PR 18 into main/development. Source CI run 39741751147 passed all four targets: Windows 353 tests, each Mac/Linux target 349, zero failures and 20 ignored each, strict Clippy, formatting and script fixtures. Packaging run 39742979614 passed every native package/check job. All eight downloaded assets passed checksums and identity against the tested Actions artifacts. Windows Sandbox interactive export and classification save/reopen passed; the host package advanced in all three listening modes without device errors. Ticket 64 is done and removed from the active count; broader qualification/future work remains open.

2026-10-22 packaging amendment: ticket 64 now targets alpha.8. Alpha.7's four source checks passed, but its native package collector correctly rejected missing zune-core/zune-jpeg license texts. Exact upstream Zlib notices now cover both dependencies, verified against all four desktop metadata graphs. Failed alpha.7 source/tag evidence is retained; screenshots and editor behavior remain current.

2026-10-22 release queue: owner-approved release preparation 64 governs the alpha.8 release, including the documentation/screenshots prepared with alpha.7 and the corrected dependency notices. Documentation/capture work 20/65/66 is complete. Open verification tickets 23/41/42 retain broader unperformed checks; owner acceptance covers the reviewed appearance and release intent, not unmeasured gestures/platforms. Future work 60/63 stays outside this batch. Older no-release-authorized statements below are historical and superseded.

2026-10-22 owner-requested future work: [63](../offline-supervised-editor/issues/63-registered-actions-shortcut-contract.md) is one separate ready-for-agent ticket with no blockers for a shared action/shortcut registration contract and enforcement. The immediate Catch up command uses the current registry in 42; implementing the new contract is deferred to this ticket.

2026-10-22 correction delivered: 42 preserves Catch up through manual navigation/example inspection and registers customizable Shift+C; only explicit mode controls disable it. 62's aligned timing rows are done, with native compact/wide verification. The rebuilt app is open. These owner requests supersede the earlier pan-to-manual policy; 42 retains its wider native/owner acceptance checks.

2026-10-22 second GUI review: 62 is done for waveform icon controls/status simplification (59/61 done). Owner-requested 42's animated edge catch-up is implemented with REA Pro-L 2 evidence (34 done), remaining claimed for owner motion-feel acceptance and the full native interaction matrix. Combined 352 tests, strict Clippy, script fixtures and GUI build passed; compact/wide, Light/Dark and repeated native catch checks are recorded in the tickets. The development app is open. Ordinary playback defaults to Catch up beside Lock; manual pan/explicit Unlock leaves manual view. This supersedes historical unimplemented-42 notes below.

2026-10-22 owner follow-up: implementation tickets [59](../offline-supervised-editor/issues/59-transport-header-cleanup.md) (fixed icon transport, full-window centering, concise header) and [61](../offline-supervised-editor/issues/61-dial-smoothing-waveform-display.md) (visual dial interpolation and Original/Processed/Both waveform display) are done on development with dependencies 58/57 done. All 343 tests, strict Clippy, script fixtures and GUI build passed; the tickets record compact/wide native checks and remaining physical/appearance limits. New ticket [60](../offline-supervised-editor/issues/60-rea-plugin-menu-design.md) specifies future REA research and menu redesign; it is separate from this implementation pass.

2026-10-21 development integration: owner-authorized merge `1235ca1` integrates the full reviewed control/icon/performance batch into development. [Ticket09](../fabfilter-performance/issues/09-development-integration.md) closes integration with 339 passing tests (20 ignored), strict Clippy, script fixtures, GUI build, both executable self-checks and a verified launch. See [the development build receipt](../../docs/research/development-integration-2026-10-21.md). This supersedes the isolated-delivery state below; owner desktop testing is next, with main/release promotion still a separate decision.

2026-10-21 completed isolated performance extension: all eight [FabFilter follow-up tickets](../fabfilter-performance/spec.md) are done at their owner-confirmed software/report boundaries. Integrated source `e2f5184` passed 339 tests (20 ignored), strict all-target/all-feature Clippy, script fixtures, GUI build and both executable self-checks. Native import/restart and minimized/restore/end checks passed; the review's restart-lifetime defect has real-device RED/GREEN evidence. The [final receipt](../../docs/research/fabfilter-performance-final-review-2026-10-21.md) preserves measurements, build identity and explicit physical/wide-canvas limits. Eight temporary implementer worktrees/branches are removed after integration and executable preservation. The owner requested keeping `codex/fabfilter-performance` isolated for review; development/main and the queue below remain unchanged.

## Current queue — reconciled 2026-10-22

For the 11 claims that predate ticket reservations, see [claim reconciliation, 2026-12-12](../offline-supervised-editor/claim-reconciliation.md).

The owner closed implemented work after alpha.8, then accepted menu/action/toolbar tickets 60/63/69 and the stable 1.0.0 release under completed ticket 71. The queue retains cleanup 22, with 2 deferred proposals; live-plugin discovery is outside this queue. GUI polish (23), adjustable shortcuts (41) and Catch up (42) are released and owner-closed. Unperformed native qualification checks from closed tickets remain recorded in the [recurring editor verification procedure](../../docs/branch-workflow.md#editor-regression-coverage); closure does not claim those checks passed.

| Ticket | Remaining work | State |
| --- | --- | --- |
| [22](../offline-supervised-editor/issues/22-local-storage-cleanup.md) | Remove the retired recovery build target; Git cleanup is already verified | Claimed; cleanup remains |

[17 — Advanced training panel](../offline-supervised-editor/issues/17-advanced-training-panel.md) and [35 — Waveform-overlay editing](../offline-supervised-editor/issues/35-waveform-automation-editor-design.md) remain deferred.

Completed tickets are removed from this active table. Their files retain specifications, source/build evidence and historical limits. Release preparation 64 and documentation/screenshots 20/65/66 are done. Retired 15/25 and qualification carried from 23/41/42 route to the [per-release checklist](../../docs/branch-workflow.md#release-checklist); 27 routes to completed 20, and 38/39/40 retain their implementation history through completed 23. Ticket 14 remains owner-closed. This current queue supersedes earlier dated counts and pending-owner statements above and below. Tracker/link checks only were run for this reconciliation.

## New proposals — 2026-10-22

| Ticket | Scope | State |
| --- | --- | --- |
| [72](../offline-supervised-editor/issues/72-project-sponsorship-donations.md) | GUI/startup, README/GitHub donations and sponsorship; eventual honest time-saved estimates | Needs info: exact recipient URLs and savings assumptions |
| [73](../offline-supervised-editor/issues/73-github-release-in-place-updates.md) | User-confirmed whole-package updates from GitHub with rollback and user-data preservation | Needs triage: platform/package/trust/recovery design |

These are separate from the two deferred proposals and the active implementation queue above. Readiness and any later dependencies must be resolved before claiming implementation; creating these records does not implement either feature.

## Historical implementation record

2026-10-20: [55 — Shared streaming waveform construction](../offline-supervised-editor/issues/55-streaming-waveform-construction.md) is done and merged into development at `102fee9`. The waveform module owns chunk ingestion, prefix refinement and cache completion for import and reopening. Two-axis review found no actionable issues. Workflow/packaging fixtures, formatting, strict Clippy, 280 tests (18 ignored), GUI build and native self-check passed. Test compilation required a command-only four-codegen-unit override after rustc memory failures; no project configuration changed. The tested executable/receipt are preserved outside the checkout, and temporary branches/worktree are removed. No unrelated ticket or release/main promotion is included.

2026-10-20: [54 — Shared local builds and development cleanup](../offline-supervised-editor/issues/54-local-build-consolidation.md) is done after shared-settings/workflow checks, strict Clippy, 278 passing tests (18 ignored), GUI build and native self-checks. Primary development is consolidated, old feature branches retired and the frozen baseline preserved. Use scripts/check.ps1 -Local and scripts/gui-dev.ps1 for the shared cache/profile. Local integration and batch PRs to main supersede the earlier mandatory per-feature-PR policy; one unused recovery cache remains a documented manual-cleanup exception.

2026-10-20: [51 — Removable media and export](../offline-supervised-editor/issues/51-removable-media-export.md) is done for the owner-approved direct SD-card workflow: local working storage, read-only originals, independent destination folders, contextual I/O errors and bounded read recovery. Full and final publication checks, strict Clippy, GUI build and native self-check passed. Physical SD interruption/write-lock and listening checks remain unclaimed; independent release qualification is unchanged.

Status: accepted implementation plan, 2026-10-08

2026-10-20 backlog reconciliation: [41 — Adjustable shortcuts](../offline-supervised-editor/issues/41-adjustable-keyboard-shortcuts.md) and [42 — Catch-up scrolling](../offline-supervised-editor/issues/42-playhead-catch-up-scroll.md) are accepted, unclaimed build specifications retained during development integration. Check each dependency before claiming; coordinate shared viewport changes, with ticket 42 taking precedence for locked middle-pan behavior. No implementation is claimed.

2026-10-20 owner follow-up: [53 — Development integration](../offline-supervised-editor/issues/53-development-integration.md) combines completed feature branches and records the shared development/release policy. Feature work starts from development; batch promotion to main and release publication remain separate steps.

2026-10-20 owner follow-up: [52 — Analysis progress feedback](../offline-supervised-editor/issues/52-analysis-progress-feedback.md) is done after the separate GUI build, 144 relevant tests, formatting/diff checks and strict all-target/all-feature Clippy passed. The supervised job reports preparation/speech-detection work and completed-stage timings. Full-recording speed and native visual/listening checks remain unmeasured; performance qualification in tickets 14/15 remains open.

2026-10-17 owner-requested documentation: [49 — README walkthrough video](../offline-supervised-editor/issues/49-readme-walkthrough-video.md) adds the newer transcript-reviewed video as the primary demo while retaining the alpha demo link. Documentation only; no application or release change.

2026-10-17 owner-approved identity: [48 — Application icon and GitHub branding](../offline-supervised-editor/issues/48-application-icon-branding.md) is done, with Windows GUI/resource checks, the embedded-icon test and packaging regressions passing. [PR 12](https://github.com/Today20092/podcast-bleed-reducer/pull/12) carries native application icons and the README logo; hosted checks gate integration. Audio behavior and release qualification remain unchanged.

2026-10-11 owner extension: [ticket 30](../offline-supervised-editor/issues/30-algorithm-documentation-coherence.md) aligns the README, reader explanation, model and temporal contracts, architecture and historical records with the current acoustic editor. This is documentation work; it changes no algorithm or release qualification.

2026-10-11 owner extension: [ticket 28](../offline-supervised-editor/issues/28-export-settings-multichannel-wav.md) is done for the agreed Export dialog, per-project encoding preference, separate or multichannel WAV delivery, size estimates, final integer dither and overload safeguards. Its ticket records code, tests and GUI checks. This completes export scope, not independent audio-quality or stable release qualification.

2026-10-11 owner extension: [ticket 29](../offline-supervised-editor/issues/29-contributor-documentation-intake.md) covers the README origin story, contributor guide, public roadmap and GitHub issue forms. The [public roadmap](../../ROADMAP.md) summarizes current priorities without replacing this tracker. Automatic synchronization and in-app support reporting are exploratory possibilities, not implementation commitments or release requirements.

2026-10-11 owner extension: [ticket 27](../offline-supervised-editor/issues/27-documentation-diagrams.md)
replaces all seven Mermaid documentation diagrams with GUI-matched SVGs and
accessible HTML sources. Static checks pass; browser review remains pending.

2026-10-10 owner extension: [ticket 26](../offline-supervised-editor/issues/26-cross-platform-release-packages.md)
is done: Windows, both Mac variants and Linux alpha 2 packages are public, with
verified direct README downloads (2026-10-11).
Draft/manual publication and the existing stable qualification gates remain active.

2026-10-09 owner override: Nemotron is removed from the application and shipping
package. Tickets 05/06 and native mapping portions of 07 are historical retired
implementation; acoustic ownership and source/output safeguards remain active.
25. [Package the acoustic-only Windows portable alpha](../offline-supervised-editor/issues/25-portable-acoustic-alpha.md).
    Claimed for unsigned `v0.1.0-alpha.1`, local clean-machine checks and future
    GitHub draft releases. Explicitly unqualified alpha; independent of stable gates 14/15.

2026-10-09 completion update: ticket 16 is done following owner workflow acceptance of integrated checkpoint 6991d39. Its prior pending owner-workflow status below is historical. Owner preparation timing was not measured; audio-quality and release gates remain in tickets 14 and 15.

The architecture is [specified here](spec.md). The six wayfinder child tickets resolve architecture decisions; the fifteen tickets below are build work, not additional unresolved product decisions. Dependency fields, not this list alone, govern execution.

1. [Establish the accepted development baseline](../offline-supervised-editor/issues/01-establish-baseline.md)
2. [Introduce a source-aware timebase and versioned project contract](../offline-supervised-editor/issues/02-timebase-project-contract.md)
3. [Decode common mono formats and prepare aligned analysis copies](../offline-supervised-editor/issues/03-import-analysis-copies.md)
4. [Carry native rates through playback and WAV rendering](../offline-supervised-editor/issues/04-native-rate-playback-render.md)
5. [Install and verify the required Nemotron model and native runtime](../offline-supervised-editor/issues/05-model-runtime-acquisition.md)
6. [Retain complete Nemotron evidence for long recordings](../offline-supervised-editor/issues/06-nemotron-long-recordings.md)
7. [Edit reference labels and resolve diarization speaker identities](../offline-supervised-editor/issues/07-reference-labels-identity.md)
8. [Fit session acoustic evidence from trusted references](../offline-supervised-editor/issues/08-session-acoustic-evidence.md)
9. [Train independent supervised ownership models](../offline-supervised-editor/issues/09-session-ownership-model.md)
10. [Optimize ownership regions with conservative uncertainty](../offline-supervised-editor/issues/10-temporal-ownership-review.md)
11. [Compose editable exponential envelopes with protected overrides](../offline-supervised-editor/issues/11-effective-envelope-edits.md)
12. [Expose ownership review and envelope editing in Iced](../offline-supervised-editor/issues/12-editor-review-envelope-ui.md)
13. [Make audition and final exports use the same current envelope](../offline-supervised-editor/issues/13-current-preview-export-parity.md)
14. [Evaluate independent quality and long-session performance](../offline-supervised-editor/issues/14-independent-release-evaluation.md)
15. [Qualify the Windows offline release](../offline-supervised-editor/issues/15-windows-release-qualification.md)
16. [Make playback and reference labeling flow directly from the tracks](../offline-supervised-editor/issues/16-gui-editing-workflow.md)
18. [Use S-shaped automatic fades for transparent attenuation](../offline-supervised-editor/issues/18-s-shaped-automatic-fades.md). Authorized on 2026-10-09; dependencies 11/13 are done. Supersedes ticket 11's exponential curve while preserving its other contracts. Listening acceptance remains ticket 14.
19. [Add a podcast-editor workflow diagram to the README](../offline-supervised-editor/issues/19-readme-workflow-diagram.md). Authorized on 2026-10-09; documentation only, with no implementation dependencies.

2026-10-09 owner feedback adds only ticket 16, consolidating GUI decisions 07–11. Its dependencies 12/13 are done; it is the next owner-workflow implementation ticket when implementation is authorized. Acoustic-first evaluation from decision 12 is folded into existing ticket 14, following the usable GUI candidate. Numerical numbering is historical, not execution order. Ticket 15 remains blocked by quality/listening qualification; completing ticket 16 does not qualify a release.

21. [Import synchronized channels from a multichannel WAV](../offline-supervised-editor/issues/21-multichannel-wav-import.md). Owner confirmed and authorized on 2026-10-09; dependencies 02/03/04/13 are done. Implementation and scoped acceptance checks are done, including the owner's complete Zoom WAV. This extends the input boundary and preserves mono downstream processing; it does not qualify a release.

## Deferred backlog

24. [Start a new project from the GUI](../offline-supervised-editor/issues/24-new-project-action.md). Owner authorized a subagent implementation on 2026-10-09. Adds a New project action with explicit discard confirmation and an empty workspace while preserving saved projects and source audio. Dependencies 16/21 and scoped tests, checks and development build are done; the button was visually verified in the reopened app.

23. [Polish application text and visual hierarchy](../offline-supervised-editor/issues/23-gui-frontend-polish.md). Owner confirmed the full frontend polish brief on 2026-10-09: restrained dark styling, clearer typography and plain language throughout, contextual gesture help and useful layout changes. Dependencies 16/21 are done; claimed by Codex. No audio behavior changes or release qualification.


20. [Add editor-first documentation visuals after the GUI is settled](../offline-supervised-editor/issues/20-editor-first-documentation-visuals.md). README/workflow screenshots and the solo/overlap/room, bleed and S-shaped fade teaching figures are implemented. Remaining gain composition, gain-edit/preservation captures, interactive-delivery triage and the common viewer review (including former 27) are tracked together here. Not a new release requirement.

17. [Add an advanced training panel](../offline-supervised-editor/issues/17-advanced-training-panel.md). Requested on 2026-10-09 for future work only. Needs triage and explicit implementation authorization; it is not part of current GUI work or a new release requirement.

## Adjustable shortcut follow-up

The owner extended ticket 41 with Center playhead and Lock / Unlock keyboard access and delayed shortcut tooltips on command controls. Include these in the same binding definitions, Settings, reference and acceptance checks.

Ticket 41 also preserves lock across user zoom/fit actions by default and adds an off-by-default `Unlock playhead when zooming` local preference. Cover every distinct zoom entry point and both lock states in acceptance checks.

2026-10-20 dependency reconciliation: [ticket 41 — Adjustable keyboard shortcuts](../offline-supervised-editor/issues/41-adjustable-keyboard-shortcuts.md) remains specification-ready and unimplemented on development. Dependencies 31/34/37 are done; 39's prerequisite reference software is integrated and its manual checks now live in 23. Add S as the default for saving examples, local remapping with context-aware conflicts and matching shortcut hints when implementation is requested; scoped acceptance still governs completion.

## Existing work reconciliation

Ownership `6a60cc2` contains the responsive editor plus later calibration/cache/safety work. Prior ticket statuses are inconsistent with implemented code: six MVP implementation tickets are marked done, while responsive and guided-ownership tickets include ready/triage states despite existing implementation/evidence. Establish-baseline work reconciles their records and carries acceptance gaps forward; do not rebuild imports, transport, waveform caching, safe output handling or protection mechanics merely because an old issue is open.

The owner requested repository cleanup on 2026-10-08. The primary checkout now contains this developed code and the new roadmap on `codex/offline-supervised`. Superseded issue folders and branches have been removed; their history/records are in the external recovery snapshot. Continue only these fifteen build specifications. Ticket 01 records completed baseline checks and editor launch; later quality and release acceptance remain pending.

The historical ownership detector is a comparison baseline, not accepted truth. Preserve rejected experiments and reports as provenance, outside the shipping implementation. No build ticket is complete until its scoped checks pass.
