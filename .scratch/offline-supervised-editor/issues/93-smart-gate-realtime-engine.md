# Single-input gate DSP and actual-format checks

2026-10-30 resumption: scoped branch is preserved at documentation checkpoint
`0e8de06` after callback source `af4d921`. One same-process native preflight
found 4.77 GiB physical / 3.66 GiB commit, below fixed warm 8/6 and native 10/9
requirements. No compiler/index/inference/host launched and no retry occurred.
See [resumption](../../../docs/research/implement-spec-resumption-2026-10-30.md).
93 remains claimed; 94 remains blocked; no new acceptance is claimed.

Status: claimed
Assignee: Claude implement-spec 2026-12-11
Readiness: ready-for-agent
Type: task
Blocked by: 92
Related: 85, 86

## Scope and acceptance

2026-10-31 planning handoff: retain this ticket as the detector/worker and
actual-audio foundation. The proposed [114 control contract](114-smart-gate-algorithm-parameter-contract.md),
[115 processing expansion](115-smart-gate-processing-controls.md) and
[116 candidate delivery](116-smart-gate-working-plugin-delivery.md) separate the
new research-derived feature set from this existing work. Foundation fixes can
be planned in parallel with 114. Draft tickets do not qualify the latest plugin
or restart implementation. Existing acceptance/results below remain authoritative.

Implement the detector/result contract accepted in 92 in the Gate workspace. Keep confidence estimation separate from gain policy. Single-input mono/stereo must apply one consistent envelope without peer dependence; document channel-selection/downmix semantics.

Acceptance:
- [ ] Bounded preparation/worker inference and gain application with no unbounded callback waits, filesystem work or allocations; explain scheduling and missed-deadline fallback.
- [ ] Confidence open/close hysteresis, attack/hold/release and finite attenuation, state-safe bypass and truthful readiness; choose/document conservative defaults from measured speech fixtures, not vendor parameter guesses.
- [ ] Preserve input on invalid/missing/stale evidence; no random gain jumps, NaNs or discontinuities on resets/state/rate changes.
- [ ] Report actual latency/tail consistently to each adapter and validate sample alignment/PDC in the lightweight hosts.
- [ ] Deterministic envelope tests cover silence, short speech, quiet starts/tails, chatter, rapid parameter changes and mono/stereo; actual CLAP/VST3 hosts exercise lifecycle/state/automation/offline processing.
- [ ] Record memory/deadline/audio-integrity evidence and remaining subjective listening needs. Do not advertise OBS/VST2 support until 97 verifies the integration path.
- [ ] Inspect the inference-linked artifact's actual native imports, stage verified runtime prerequisites/applicable notices, and validate CLAP/VST3 loading/inference from candidate paths without Cargo-cache, developer PATH or incidental host-module assistance. Embedded model bytes alone do not make the native runtime self-contained.

## Results

2026-10-30 callback instrumentation continuation: tested source `3c2e529`,
format/evidence tip `25d384b` and consolidated `dcc573b` pass all 27 library
tests, strict library/test/example Clippy, formatting and diff checks. Direct
Rust callbacks now use the existing allocator assertion with an explicit debug
profile precondition. Prepared realtime lifecycle/fallback, existing armed
offline processing and marked stereo alignment at 44.1/48/96 kHz pass without
monitored Rust allocator violations. No semantic allocation RED was observed.
Worker/foreign allocators, sustained realtime deadlines, armed ABI and native
host PDC remain unqualified. No production engine code changed in this slice;
the preserved native candidate's source/hash remains unchanged. Evidence:
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-callback-allocation/`.
Ticket stays claimed and 94 remains blocked.

2026-10-30 scoped native checkpoint: Gate DLL source `2e3adbf` builds and its
uninstalled candidate is staged by `ef94023` with pinned DirectML, four verified
MSVC redistributables and notices for both formats. Receipts distinguish plugin
source, packaging source and expected plugin hash. Loader hosts `cdf5ce0` compile,
pass strict example Clippy/formatting and pass actual isolated CLAP/VST3 positive
and missing-sidecar cases in `223232-8c628442`. Both positives load the pinned
candidate DirectML; both negatives explicitly reject an outside runtime (exit
42). An independently reviewed regression corrected the original invalid
any-failure negative checker. Three previously absent CRTs load from the
candidate; VCRUNTIME140 is already loaded from System32. This proves the explicit
engineering-host search strategy, not ordinary DAW deployment, independent CRT
loading or armed inference. No installed link, prior candidate or release changed.
Full provenance and remaining work are in the
[continuation record](../../../docs/research/implement-spec-continuation-2026-10-30.md).
93 stays claimed and 94 remains blocked.

### Resumed readiness verification

Gate behavior `57e2cc2`, checkpoint `8f95ba8`, passes 25 tests, strict
library/test Clippy and formatting. Waiting/current/failed feedback describes the
last processed block and reuses the audio policy's exact evidence-age check.
Real callback/render tests and deterministic expiry/future/invalid/reset cases
cover all supported rates. Five actual 640×440 CPU captures were inspected.
Artifacts and receipts are preserved under
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-readiness/`;
test executable SHA256:
`332ae4b4530de6f04c7341226957819572821c81adc6d1eeb17d0de4834d8d38`.
Native wake, timing, isolated deployment, ABI arming/PDC and listening remain
unqualified. 93 stays claimed and 94 blocked. Native candidate work uses a
separate scoped worktree and does not change installed links.

### Tested consent continuation — 2026-10-30

Scoped `Today20092/gate93-resume` source `146b057` exposes temporary Arm/Disarm
through the actual Panel UI while preserving bypass. Actual pointer, Tab/Enter,
reset/deactivate/reactivate and preparation-copy regressions pass with all 20
library tests and formatting. Lifecycle generation retires a pre-reset click;
consent does not claim processing readiness. Final guarded runs have exit 0,
no remaining job PIDs and verified cleanup. The tested executable SHA256 is
`6aed9cfcea707f193fefd0865f65cc5b15e116e1a3b859d78da0a6aadedd1194`, under
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-editor-consent/`.
The source's CLAP description was corrected after that compile as a text-only
change; no new native plugin artifact or metadata qualification is claimed.
Callback fault/stale readiness, isolated runtime deployment, actual-format
arming/inference, deadlines/PDC and listening remain open. 93 stays claimed and
94 blocked. Selected-target compilation uses 109's pinned-linker workaround.

### Resumed all-target check — 2026-10-30

Fresh preflight recovered to 26.26 GiB physical / 28.69 GiB commit with no
compiler processes. On unchanged source `0e8de06`, the guarded all-target test
log reports 17 library tests passed and both example test targets passed (zero
tests). The guard did not finalize after test completion; scoped Ctrl-C ended
its session. No finalized success/cleanup receipt exists. Guard PID 17488 and
its observed conhost 18364 were gone afterwards, no compiler remained, and the
global heavy-task mutex was successfully acquired/released. The next build
attempt had safely refused that still-held mutex; no native candidate was built.
See [check evidence](../../../docs/research/gate93-check-2026-10-30.md).
Status remains claimed; native arming, runtime packaging, host/PDC/deadline and
listening acceptance remain open, and 94 remains blocked.

### Callback/worker checkpoint — 2026-10-28

Owner-authorized cleanup stopped verified unused REA/Astro/shadcn tool servers
without closing applications/services or changing the memory guard. Worker
`64c5525` and callback `af4d921` are committed/clean on scoped
`codex/smart-gate-realtime-93`; no permanent Gate or desktop integration.
The callback now applies real finite gain through the existing embedded detector,
independent stereo confidence and one shared envelope. This supersedes earlier
unity-callback descriptions for current source, not the preserved native build.

All 17 library tests, formatting and strict library/test Clippy pass. Real
missing-worker, stereo and callback RED/GREEN slices plus block-size, fault,
reset and queue checks are recorded in the
[current receipt](../../../docs/research/smart-gate-resumption-2026-10-28.md).
Final test receipt `20261028-182205-dba42bf392524f4eafb4aa44cc386e83` and Clippy
`20261028-182304-6e43b8120a4947c9aa8aaba04dd7a279` verify cleanup. The tested
executable/hash is preserved in the report. No dependency changed.

Native compilation preflight stopped at 9.76 GiB physical / 7.82 GiB commit,
below the separate 10/9 GiB requirements. No native build/host or new candidate
was produced. Arming remains Rust API/test-only; native arming/readiness,
callback allocation/deadline, all-rate/CLAP/VST3/PDC/runtime packaging and
listening checks remain open. Exact original fallback/default bypass remain;
whisper/laughter/onset preservation is not qualified. 93 stays claimed, 94 blocked.

### Resumption — 2026-10-28

The owner requested continuing Smart Gate and permits additional sonible research
if needed. Existing static research is sufficient for this worker/DSP slice; no
new vendor execution or investigation is required. Ticket 93 remains claimed on
`codex/smart-gate-realtime-93` in the retained `smart-gate-identity-91` worktree.
The next change is the prepared worker epoch-reset regression, followed by its
smallest passing worker implementation before any callback connection.

Native preflight measured 7.51 GiB available physical / 6.52 GiB commit headroom
with no compiler processes. Physical memory is below the fixed 8 GiB warm-build
minimum; no compiler, indexer, inference or host was launched. Preserve the
8/3/2.5 GiB / 600-second policy and >=6 GiB commit preflight; no lower threshold
or automatic retry. Source/test preparation may continue, but no new semantic
RED/GREEN or runtime acceptance is claimed. Last tested policy stays `bb9e1a4`.

The pending worker regression now covers all three supported rates and repeated
resets with undrained results; it is unrun and the worker module remains absent.
[Resumption boundary and next slices](../../../docs/research/smart-gate-resumption-2026-10-28.md)
record the affected callers/checks, graph coverage gap and runtime requirements.

Latest source checkpoint is `bb9e1a4efcceec168e461813cf3373fd8d882ed2`, not yet integrated: eight library tests and formatting pass for state safety and a finite gain policy with .10 open/.01 close, .14 quiet-confidence opening, bounded ramps and exact original at evidence expiry. [Policy receipts/limits](../../../docs/research/smart-gate-gain-policy-93.md). Callback still passes through; worker/inference/actual-format/offline/packaging/UI acceptance remains unchecked. A single worker epoch-reset RED is prepared but unrun, backed up outside the repo; no worker implementation. Further compilation stopped on the shared 3 GiB commit reserve during 103; [resource recovery checkpoint](../../../docs/research/cleanslate-memory-recovery-2026-10-27.md) records the owned tool-server footprint and protected app-recovery plan.

2026-10-27 post-reboot partial implementation: tested state-safety checkpoint `c66f8ba5dfc77a1aa8d1232e27c2c5fb77d2884d` on the scoped branch makes default and restored states bypassed, adds nonpersistent explicit arming, and clears it on reset. Three recorded RED/GREEN slices end with six passing library tests and formatting. The callback is still unity; worker/gain, inference deployment, format/PDC/offline checks and native UI are not implemented or qualified. A single subsequent gain-policy RED is prepared but unrun; retain it separately from this green checkpoint. No permanent Gate integration or ticket closure.

All heavy work stopped after the shared-resource failure in 103: receipt `20261027-102017-498887ecffda405da9a8ede99fe30316.json` reports 7.74 GiB commit headroom below the unchanged 8 GiB running reserve, peak owned job commit 1.65 GiB and verified cleanup. No further compiler, retry or reboot. Continue only after a new safe resource state permits the default guard; do not count proposed gain behavior as tested.

2026-10-27 bounded deployment audit is complete; no implementation/source change. [Verified runtime findings](../../../docs/research/gate93-runtime-packaging-2026-10-27.md) establish static ORT 1.22.0 in the retained 92 build, with ordinary DirectML/MSVC imports and no onnxruntime.dll import. The model is already embedded. The preserved detector executable folder lacks DirectML.dll; hash preservation is not standalone deployment qualification. Current pass-through Gate is not linked to ORT and remains unaffected. The current Gate staging script omits the future native prerequisites and existing model/runtime/dependency notices. DirectML-specific redistribution terms and actual DAW DLL search behavior remain unverified; no dependency/link strategy was selected and no GPU-provider execution is claimed.

The latest default guard readiness attempt refused startup before launching any process: `20261027-093309-2983749bfe4e46f383b2142619d5ba65.json`, 3.59 GiB available physical / 1.30 GiB commit headroom, cleanup verified. No compiler, native host, deep engine/index, heavy retry, service restart or additional reboot ran. Retain `codex/smart-gate-realtime-93` at doc-only `d734bbd`; resume test-first state/arming, worker/DSP and isolated packaging checks only when safe resources permit. 93 stays claimed and 94 stays blocked.

Post-reboot preservation supersedes that earlier doc-only tip: the scoped branch is clean at `c66f8ba` and its [state checkpoint report](../../../docs/research/gate93-state-checkpoint-2026-10-27.md) records three RED/GREEN slices and six library tests. The next unrun gain test is outside the worktree at `C:/Users/User/.codex/project-recovery/gate93-unrun-gain-red-2026-10-27.patch`, SHA256 `3a7bb8ddaa7d39909f371e2d5a210c5728431d69cddb703df93da0ed647b1776`; patch application check passes, compilation/execution never occurred. No worker/gain production source was written. All acceptance remains unchecked and permanent Gate remains `c7513c8`.

Claimed 2026-10-27 after 92 acceptance, scoped branch
`codex/smart-gate-realtime-93` from permanent Gate `c7513c8` in the retained Gate
worktree. Read-only discovery found that current Gate state is schema 1 with
Bypass default false and the callback is still pass-through; both state migration
and actual-format assertions must change deliberately before introducing DSP.
The first test-first seam is the public `PluginState` restore/parameter boundary:
new instances and every v1/unknown/malformed state must remain bypassed/unarmed;
saved state must never implicitly enable experimental gating. Product IDs and
probe compatibility remain stable. No test or implementation source was written
in this checkpoint.

The 92 inference path allocates synchronously and must stay on a bounded worker,
with preallocated epoch/source-time queues and finite callback work. Stereo must
avoid opposite-phase cancellation and apply one envelope; exact channel policy,
worker-delivery budget, fixed host latency/PDC and tail need explicit engineering
tests before being selected. Invalid, missing, stale, overflowed or late evidence
must preserve original audio. Whisper/laughter response from 92 remains a strong
preservation risk, requiring default bypass and explicit experimental arming.

Graph search found no Smart Gate coverage in the indexed primary project; no
index was started while another product owned the heavy slot. Named Gate files
were read for the coverage gap. ORT runtime packaging/link mode has **not** been
inspected or established; do not assume DLL mode or standalone deployment.

Further source/test work is deferred after the coordinator's verified standard
guard denial at 13.8205 GiB available physical memory, below the unchanged 14 GiB
start threshold: receipt
`%LOCALAPPDATA%/CleanSlate/BuildReceipts/20261027-004212-5e39d1247dc343ac804ddb95ca04accd.json`.
No compiler, test, index, native host, resource re-poll, dependency change,
callback/DSP edit or installed artifact action was attempted for 93. This is a
claim/design checkpoint, not implemented or qualified gating; 94 remains blocked.


## Comments

### 2026-12-11 — reassigned audit and range-automation fix (Claude implement-spec 2026-12-11)

The coordinator reassigned the stale claim. I audited each acceptance item against `development` @
`f7284da` (`plugins/smart-gate`, `plugins/juce-gate`). The older branches
(`codex/smart-gate-realtime-93`, `Today20092/gate93-resume`, `codex/gate-native-runtime`,
`codex/gate-realtime-measurement`, `smart-gate-activity-blend-2`) lack most of what development now has.
The only unmerged engine work worth noting is the overflow-recovery tests on
`codex/gate-realtime-measurement` (`f2178f4`). Development already has its own
overflow/reset test (`worker_result_overflow_requires_reset_and_realtime_wait_never_arms_a_fault`).

Item status on development:

1. Bounded worker/gain: met in source, but no sustained-deadline evidence.
   `worker.rs` uses fixed SPSC atomic queues (32 × 256-sample records). The realtime
   callback never waits. Only offline rendering waits, for at most 500 ms, then
   keeps the original audio. Missing or overflowed evidence keeps the input unchanged. Tests cover
   overflow, faults, resets and block sizes. Rust allocation checks run only
   through the nice-plug path (`assert_process_allocs`). Nothing has checked the JUCE→FFI
   callback for allocations or deadlines under sustained load. **Not proven.**
2. Hysteresis: **diverges from shipped behavior.** Release commit `e4496af` set
   `close_threshold = open_threshold` ("the gold Voice line is the decision"). ADR 0007
   also rejects a separate tolerance control. Hold, attack, release, finite Depth,
   bypass and readiness are present. The owner must decide whether item 2 now means
   "single Voice line + Hold" or whether hysteresis should come back.
3. Preserve input on bad evidence: tests cover invalid, stale, future and reset
   evidence. **Fixed here:** with the gate closed, raising Depth toward 0 dB
   snapped the gain in one sample (RED: `gain stepped 0 -> 1 at 1664`). The gain now rises toward the
   new floor at the attack rate. Known limit, unchanged and documented in `gain.rs`: a detector
   fault deliberately steps straight to unity.
4. Latency/tail: the JUCE adapter publishes lookahead latency and keeps it while bypassed
   (`publishLatency`, `getTailLengthSeconds`). No host has measured PDC or sample
   alignment for the JUCE VST3. **Native/owner work.**
5. Deterministic tests: development covered silence, quiet starts and tails, stereo and
   block sizes. Two tests were added here:
   `rapid_range_and_timing_automation_never_steps_the_gain` (RED→GREEN) and
   `chattering_scores_stay_open_through_the_hold` (characterization; it passed
   on first run). Lifecycle, state, automation and offline rendering of the shipped JUCE VST3
   in a real host have not been run. **Native/owner work.**
6. Memory, deadline and audio-integrity evidence and subjective listening: **owner work.**
7. Native imports and staging: `smart-gate-vst3.yml` copies `cleanslate_smart_gate.dll`
   and any `onnxruntime*.dll`. Nobody has inspected the DLL's imports, and DirectML is not
   staged. The earlier audit found the DLL imports DirectML, so a clean
   machine may silently load it from System32. **Open:** inspect the release
   DLL's imports, then decide what to stage. This needs a release build plus a check on a clean machine.

Checks: smart-gate `cargo test --lib` 49 passed (the RED run before the fix had 48 passed and 1 failed).
`rustfmt --check` passes on the edited files. Unrelated rustfmt debt that was already on development in `engine.rs` and
`ffi.rs` was left untouched. 93 stays **claimed**. Items 1, 2, 4, 5, 6 and 7 stay open,
so **94 remains blocked**.
