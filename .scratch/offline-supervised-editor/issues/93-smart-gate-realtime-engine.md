# Single-input gate DSP and actual-format checks

Status: claimed
2026-10-31 owner explicitly authorizes waveform/attenuation GUI, usable controls, native inspection and checked development install. Codex claims this bounded continuation; historical 94 dependency does not postpone this owner-requested engineering GUI. Full engine/performance/listening qualification remains separate.
Current slice: Codex — owner-requested applied-reduction feedback and visible engineering controls, 2026-10-31. Full ticket 94 remains dependency-blocked; no native qualification implied.

Final slice verification: 28/28 direct guarded tests pass (`20261031-000559-f0f12021b854427e8da308e2ab51004e.json`); final strict library/test Clippy passes (`20261031-000608-7e246b4d5d904a23ab303cc96d3b61ef.json`). Both guards completed normally. No installation/native qualification.

2026-10-31 feedback slice: callback publishes coherent last-block minimum applied gain and generation in one atomic packet. The actual editor now shows reduction dB / meter / Attenuating, clears stale packets after 250 ms, exposes fixed policy values, and paints the charcoal background explicitly. Existing Bypass/Arm consent and fallback labels remain. All 28 library tests pass, including real mono/stereo callback-to-meter agreement, bypass unity, stale display and five 640×440 state renders. Strict library/test Clippy passes before the final fixture-only texture cleanup; final check recorded by the current session. CPU bypass render visually inspected in `%LOCALAPPDATA%/CleanSlate/GateFeedbackCaptures/`. Cargo compiler guards required explicit cancellation after successful tests because owned VCTIP remained; direct executable verification is separate. Source changes are uncommitted atop `2212416`; no plugin DLL build, installation or native acceptance. Adjustable controls, confidence/input/output displays and full 94 design remain pending. REA tools absent; doctor observed registration drift/missing native engines, without setup writes.
Assignee: Codex (Gate realtime prototype; resumed arming/readiness slice)
Readiness: ready-for-agent
Type: task
Blocked by: 92
Related: 85, 86

## Scope and acceptance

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

### Deterministic realtime audio-queue overflow/recovery — 2026-10-31

Source `f2178f4` adds one actual SmartGate-process regression with a cfg(test)-only
consumer pause/ack/RAII seam:32 finite128-frame records fill the queue, the next
block triggers Failed with original audio preserved, and release/drain/reset/
explicit rearm recovers Waiting then fresh Current and real finite attenuation.
Focused0.65s, full28/one ignored10.66s, strict lib/tests/examples Clippy/fmt pass.
No production queue/capacity/policy or GUI change was needed. See the
[separate evidence](../../../docs/research/gate93-sustained-realtime-2026-10-31.md#deterministic-audio-queue-overflow-and-recovery).
The original scheduling incident remains causally unresolved; no general
realtime or release acceptance is claimed.

### Sustained observation and diagnostic repeat — 2026-10-31

Prepared source `ad64a7d` and diagnostic-only follow-up `c5dd012` are executed;
see [immutable evidence and limits](../../../docs/research/gate93-sustained-realtime-2026-10-31.md).
Original mono128 latched Failed after a large late wake remains an unresolved
failure; queue overflow during catch-up fits the timing but is not established.
The controlled repeat has all six cases Current after warmup, no Failed/misses,
fresh-Current NaN rejection with exact input preservation, and reset/rearm
fallback assertions. Functional27/one ignored, strict lib/tests/examples Clippy,
fmt/diff pass. Read-only snapshots/state-split timing exist only in test builds;
no production or GUI fix was made. This is fixture-specific evidence, not
universal realtime, listening or release acceptance. Ticket remains claimed.

### Sustained realtime observation preparation — 2026-10-31

Claimed scoped measurement worktree `codex/gate-realtime-measurement` from
`54dfcf5`. Reuse the existing prepared SmartGate Rust callback/allocation harness,
not a private format/arming hook. One ignored opt-in measurement will pace
48 kHz mono/stereo128/256/1024-frame callbacks for about five seconds per case,
report callback/guard duration separately from buffer wrapping and wake lateness,
and assert marked audio integrity plus injected NaN/fault/reset fallback after
sustained processing. Timing distributions/misses are observations, not universal
deadline acceptance. No production/dependency/OS timer change. Source preparation
only while the preview/delivery actors own execution; no compile/run yet.

### Local development delivery — 2026-10-30

Follow-up `5f9e327` supports per-format delivery: actual temporary mixed-permission
fixture passes (CLAP denied, VST3 succeeds; ACL restored). The global VST3 Gate
junction is now installed/hash-verified at
`C:/Program Files/Common Files/VST3/CleanSlate Smart Gate.vst3`, supplying FL's
documented discovery location. User CLAP remains. User VST3 duplicate removal
was rejected before execution by automatic approval review (`blocked by policy`),
so the identical-target duplicate remains and is explicitly recorded in
`effective-installation.json`. Probe/Podcast remain unchanged. No native host
was launched or compiler run in this delivery step.

Owner requested making Smart Gate locally usable. After merging verified
native/preview source `54dfcf5`, reviewed helper `648f016` validated the immutable
`2e3adbf` preview, full inventory and safe defaults. Global CLAP permission was
denied; both formats were linked in official per-user plugin directories, with
exact format SHA256 `274eb182915506a685389cc9f0ca19b86e055859ab406f8b318f44efe4568e31`.
Probe/Podcast before/after links and bytes match; no host was closed/launched,
no owner project saved or public release created. Parser, diff and filesystem
delivery/rollback fixtures pass. [Exact installed paths, evidence, FL discovery
caveat and link-only rollback](../../../docs/research/gate93-local-development-delivery-2026-10-30.md).
The later installed-path no-build normal ABI pair passes at delivery source
`be43fea`: user CLAP 2.24 s and global VST3 4.13 s. Receipts
`installed-clap.json` / `installed-vst3.json` in the same delivery evidence folder
record root 0, cleanup verified and no remaining PIDs; private caches and preserved
Probe94cf0d were used. Both formats preserve identity/state/bypass/layout/rate/
unity/latency behavior; VST3 covers realtime/offline. No GUI window or armed audio
was exercised. Actual DAW discovery, native arming and realtime/listening
acceptance remain open; 93 stays claimed.

### User-requested standalone GUI preview — preparation

The owner prioritized using Smart Gate for GUI work. Claimed a small
`--gui-preview <Gate binary>` branch of the existing VST3 host on
`codex/gate-native-runtime`, preserving the bounded `--native-editor` verification
mode. Preview checks the actual default bypass on, leaves consent untouched,
verifies loaded runtime paths before attachment, and opens the same real editor
with a static host label. It activates the component but never starts processing,
renders synthetic buffers or opens an audio device. Keeping processing stopped
also lets the real GUI parameter setter update normally. Preview runs until user
close and returns no armed PASS; normal teardown is shared.

The Podcast actor explicitly released the next compiler slot before this work.
No preview window will be opened by this worker; root owns the checked launch
handoff. Interactive preview must run outside the global compiler mutex, with
bounded startup/READY observation, so GUI editing and subsequent builds can
coexist. Source remains unverified until the focused checks below run.

Clean source `aaf9f44` subsequently compiled the selected VST3 host in 3.58
seconds. Strict example Clippy, formatting and ordinary VST3 coexistence
regression all pass, using the newly installed user Gate VST3 bundle and the
preserved known Probe copy. Successful wrappers record exit 0, empty job PIDs
and verified cleanup. The normal run opens no editor and confirms the original
IDs/state/bypass/mono-stereo/rates/realtime-offline/unity/latency contract remains.

Preserved host/receipts:
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-gui-preview/`.
Compiled source: `aaf9f44ac2ff4292580938efa7971a95a99817e1`.
Host SHA256: `ad5b646877663d2dbd1e2192bf6ea422fe7cc215b35e9b1b7542e34777e8e65e`.
`host-artifact.json` records the exact installed Gate path and both input hashes.
The worker did not launch a GUI window; root received the checked explicit
`--gui-preview` invocation and owns its bounded-startup/interactive handoff.
Live preview presentation and user-close cleanup remain observational until
that run occurs; no armed, realtime deadline or DAW PDC claim is added.

### Native VST3 consent verification preparation — 2026-10-30

Claimed on `codex/gate-native-runtime` after callback evidence `25d384b`.
The optional `smart_gate_vst3_check --native-editor <candidate-binary>` mode is
source preparation only: no new compilation or native window has run. A small
host-owned Win32 parent embeds the real editor and has a separate render-request
button, which never writes consent. Processing starts and passes an unarmed
baseline before the editor is shown; no restart/reset follows the actual arming
click. A dedicated processing thread renders synthetic stereo through the real
ABI; genuine bypass GUI edits use IComponentHandler/IParameterChanges. The normal
coexistence invocation is preserved and shares only the ABI buffer construction.

The draft checks finite/shared gain, marked sample alignment, actual attenuation,
zero reported latency/tail and ordered worker/editor/parent/component teardown.
Win32 signatures/layouts were checked against Microsoft's installed SDK 10.0.22621
headers after Context7 quota exhaustion; compile-time x64 layout checks are
included. No framework/dependency/private arm hook or DPI/global-setting change
was added. See the product README for the bounded explicit invocation. Native
results, physical DPI/presentation and all new host behavior remain unverified;
this draft cannot establish realtime deadlines, ordinary-host PDC or listening
acceptance. CLAP native attachment remains a subsequent slice.

Following the compiler-only grant, selected host compilation exposed an
ambiguous closure Result type and unused import; strict example Clippy then
identified a collapsible conditional. These were fixed narrowly in `1297164`.
The clean final host compiled in 2.59 seconds; strict VST3-example Clippy,
formatting and diff checks pass. Build/check receipts report exit 0, no remaining
job PIDs and verified cleanup. These are compile/lint results, not semantic
native consent evidence.

Preserved executable and receipts:
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-native-editor-c163f73/`.
Exact compiled source: `129716466670a082883cc7dadbb399ca653cc863`.
Host SHA256: `06d49321300e821a4de016ecb3b3db9485025ebfeff997e45ce9b69bc1871f01`.
`host-artifact.json` records the prepared candidate path. No host/window was
executed by this worker; the coordinator owns the real-GUI launch/observation
handoff. The normal invocation also awaits execution after ABI block extraction.

### Native attempt unqualified; normal regression verified — 2026-10-30

The coordinator launched preserved host `1297164` against the prepared candidate.
The first isolated preflight (`abcc1edfa89d4b41bccbd143150e1930`) stopped before
launch because its sanitized PATH omitted Git. The corrected run used
System32 plus Git/cmd, fresh CWD/LOCALAPPDATA and the existing loader policy that
excludes PATH. Its evidence is under
`20261030-native-editor-c163f73/runs/7adcf41afcf445b0a429bfa0a055d691/` in the
preserved native-editor evidence root above.

The actual ABI baseline rendered all 36,000 samples at bit-exact unity and
reported zero latency/tail. The log reached `NATIVE_EDITOR_READY`. Both available
Windows automation backends reported their native pipe unavailable; no consent
click or render request was sent. The host completed its own 120-second timeout,
stopped/detached, verified module paths, and exited 101 with no armed-output
report. The wrapper records empty remaining PIDs and cleanup verified. DirectML
and three CRTs resolved beside the candidate; startup VCRUNTIME140 remained from
System32. This attempt is **UNQUALIFIED** for real consent, native presentation,
armed processing, realtime deadlines, ordinary-host PDC and listening.

The separately authorized normal VST3 regression then passed on the refactored
preserved host with Gate's existing candidate and an immutable evidence copy of
the known Probe 0.0.6 artifact. Probe SHA256 exactly matches the earlier committed
navigation-delivery record:
`94cf0dc682447677e1d942397dfc8aea929c9fe697a5a0035127968dace54aaa`.
Its source/installed paths were only read. Fresh LOCALAPPDATA was scoped/restored;
no GUI mode/window or installation was used by this regression. Final host and
wrapper exits are 0 with the coexistence PASS contract, empty remaining PIDs and
verified cleanup. This verifies IDs/state, bypass, mono/stereo, supported rates,
realtime/offline unity and zero latency after shared ABI-helper extraction.
Inputs, hashes, log and receipt are retained under
`20261030-native-editor-c163f73/normal-regression/97c5cbf5b0074769b5b027fa75241f36/`.
No additional source behavior was changed after these runs.

### Callback allocation/alignment continuation claimed — 2026-10-30

Claimed on `codex/gate-native-runtime` after fast-forwarding consolidated Gate
`dc186c7`. Scope: instrument the existing direct Rust callback helper with the
already-locked allocator checker; add prepared realtime lifecycle/fallback and
marked stereo alignment cases. Preparation only while Podcast owns the compiler;
no new compilation or model/test execution is claimed. This establishes Rust
callback evidence only, not armed ABI, host PDC or realtime deadline acceptance.
Locked offline `cargo metadata --no-deps` confirms the exact existing 1.0.0 dev
dependency and matching root package lock entry; no package was added/downloaded.
The callback/realtime/alignment draft is committed as an explicitly unrun baseline;
compilation, allocation-check instrumentation and behavioral results remain
unverified until the coordinator grants a compiler/test slot.

The coordinator subsequently granted execution. Clean source `3c2e529` adds an
explicit debug-assertions precondition, so another profile cannot silently claim
coverage with nice-plug's allocator instrumentation compiled out. The selected
pinned-LLD test target compiled in 21.75 seconds. Focused prepared realtime,
explicitly armed offline and stereo marker cases all pass, followed by all 27
library tests (2.64 seconds) and strict library/tests/examples Clippy. No monitored
Rust allocator violation occurred, so no semantic allocation RED is claimed.
The assertion shares the existing single allocator crate/TLS state; worker model
allocations occur on its separate thread and remain allowed.

Formatting initially reported only two assertion line wraps and a trailing
comma. Those formatting-only changes were applied; formatting and
`git diff --check` now pass. The tested executable and exact receipts are retained
under `%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-callback-allocation/`.
Test executable SHA256:
`6e4a9fa95f0d4b6589e60101c3ae46f360b5682cac6db286c5f74a5186f9b29e`.
Successful receipts report exit 0, empty remaining job PIDs, cleanup verified
and timeout/serialization-only job flags `0x2000`; no RAM gate or cap was used.

This verifies debug Rust callbacks through existing preparation/consent/reset,
bypass and fault fallback, plus same-sample shared-gain marker alignment at
44.1/48/96 kHz with actual offline attenuation. It does not establish foreign
allocator behavior, realtime inference deadline performance, ordinary-host PDC
or armed CLAP/VST3 acceptance. No native ABI arming was claimed.

### Scoped source consolidation — 2026-10-30

Merged native packaging source `ef94023` into loader/readiness checkpoint
`7505617`, preserving both result histories below. No engine, detector, consent
or feedback implementation changed in this merge. Existing candidate binary
provenance remains `2e3adbf`; packaging/loader source does not require rebuilding
that DLL. Combined 25 library tests and strict example lint are queued for the
next compiler slot. No Desktop or permanent product branch was changed.
Filesystem-only consolidation checks pass: all six affected PowerShell sources
parse, negative-result classification and same-length tamper preflight pass,
and actual verified-runtime/synthetic-plugin packaging fixtures pass without
loading code. Fixture evidence:
`%TEMP%/cleanslate-gate-package-5d992e9e-6d43-47a0-9e04-a5644434328e/`.

### Candidate-loader verification source prepared — 2026-10-30

**Current verified loader checkpoint: `cdf5ce0`.** Both ABI examples compile
(CLAP 2.01 s, VST3 2.43 s), strict example Clippy passes (0.90 s), and formatting
passes. Executables plus build/check/run receipts are preserved at
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-loader-cdf5ce0/`.
Actual four-case rerun against the same `86f0d392624b4b70b3f357e9c7d8914a`
candidate completed in 20.43 s, receipt
`20261030-223232-8c628442b93d48cc9fed04aadbb4a793.json`: exit 0,
`cleanup_verified=true`, no remaining process IDs. Both positive cases load
candidate-local DirectML with the pinned hash. Both negative cases load
`C:/Windows/System32/directml.dll` and explicitly reject that fallback via
`LOADER_RUNTIME_PATH_REJECTED`, exit 42; neither is a generic panic.
Fixture retained at
`%LOCALAPPDATA%/CleanSlate/PluginLoaderChecks/5acdb1f8d52f4a0dbda7f67f882fdfe2/`.
Each positive format's observed `MSVCP140.dll`, `MSVCP140_1.dll` and
`VCRUNTIME140_1.dll` resolve beside its candidate binary; `VCRUNTIME140.dll`
remains preloaded from System32 before/after Gate. Full CRT isolation is still
unqualified. Ordinary DAW discovery, arming, inference and realtime acceptance
remain open. No installed files changed.

Build receipts: `20261030-223224-74a2c362311b4eaf8cdae51599260415` (CLAP),
`20261030-223226-fbaf02596a564965bb48b030977ede80` (VST3),
`20261030-223229-e14175f642c94f9e8f5d59f1e7b2b11f` (Clippy).

Independent review correction: the two original negative controls are
**UNQUALIFIED**. Their generic exit-101 NotFound panics were accepted too broadly
by the runner; positive candidate-local path/hash proof remains valid. The
filesystem classification regression observed RED (`Unclassified exit 101 was
accepted as loader proof`) against the original behavior, then GREEN after
requiring the exact defined marker plus exit code. Source now derives the
expected sidecar from the canonical existing binary's parent without resolving
the intentionally absent sidecar. Fallback paths exit 42 with
`LOADER_RUNTIME_PATH_REJECTED`; only recognized Windows LoadLibrary error 126
can exit 43 with `LOADER_DEPENDENCY_MISSING`. Generic panics/assertions cannot
qualify. These Rust changes are verified by the current checkpoint above.

Follow-up diagnostics (source only): observed DirectML path now prints before
the expected-sidecar lookup, so missing-sidecar fallback paths remain visible.
The same existing CRT module helper reports before/after-Gate paths for all
four CRT imports. That diagnostic change is included in the current verified
checkpoint above. The earlier `80eac5c` checkpoint and its original 20.51 s
receipt remain preserved below for provenance.

Review correction: candidate and loaded runtime hashes are now compared against
the reviewed `docs/licenses/directml-1.15.4-runtime.json` inventory, selectively
preserved from the native-runtime branch. Both format sidecars are validated
before any host runs. `scripts/test-smart-gate-loader-preflight.ps1` passes:
same-length tampered runtime rejected before host execution, without builds or
native plugin loading.

At source `80eac5c`, both updated hosts compile (CLAP 24.94 s, VST3 2.57 s),
strict example Clippy passes (0.87 s), and Cargo formatting passes. Executables
and receipts are preserved at
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-loader-80eac5c/`.
The CLAP compile left its own `vctip.exe` telemetry child alive after Cargo
exited; exact PID/parent/name were verified before stopping only that helper.

Actual isolated invocation's positive path/hash checks passed against candidate
`20261030-native-2e3adbf/candidates/86f0d392624b4b70b3f357e9c7d8914a`
(plugin source `2e3adbf`, packaging source `ef94023`). Receipt
`20261030-222749-bba396a47aa24137b0af417499188ed3.json` completed in 20.51 s:
exit 0, `cleanup_verified=true`, `remaining_process_ids=[]`. Fixture retained at
`%LOCALAPPDATA%/CleanSlate/PluginLoaderChecks/62b21e0e466b4791a9e7243935f124ff/`.
CLAP loaded `smart_gate_clap_check.exe-missing-False/candidate/DirectML.dll`;
VST3 loaded `smart_gate_vst3_check.exe-missing-False/candidate/CleanSlate Smart
Gate.vst3/Contents/x86_64-win/DirectML.dll`, both beneath that fixture and both
matching pinned SHA256
`9c9e6d822561c6c41b90e6994b3e8857cf1d66dbfb1e0c4c799c7c89b4e92da1`.
Both missing-sidecar controls exited 101 at the missing expected sidecar check;
these negatives are UNQUALIFIED because the runner accepted any nonzero exit.
An alternate loaded DirectML was never accepted. This version does not print
the alternate module path before rejecting the missing candidate path.
Both hosts report `VCRUNTIME140.dll` preloaded from
`C:/Windows/System32/vcruntime140.dll`; the other three imported CRT modules
were absent before Gate load. CRT completeness remains unqualified.

Added an explicit `--candidate-loader` mode to both existing ABI hosts and
`scripts/test-smart-gate-loader.ps1` accepting preserved candidate/host paths.
The default coexistence checks remain intact. Dedicated processes exclude
developer PATH/CWD/application-directory search, skip probe loading, reject
preloaded DirectML, check the actual loaded candidate-local module path and
SHA256, and require a missing-sidecar negative control to fail. CRT startup
module paths are reported, not qualified. No dependencies or arming seam added.

PowerShell parser, path-prefix normalization self-check and diff whitespace
check pass; Rust examples were formatted with the pinned rustfmt. Compilation
and actual positive candidate checks passed as recorded above; original
negative controls are unqualified pending explicit classified reruns. Runtime
acceptance is limited to this explicit engineering-host loader strategy.
`AddDllDirectory` is an explicit engineering-host strategy; ordinary DAW runtime
discovery, candidate-local CRT loading, actual armed inference and realtime
qualification remain open.

### Historical native staging preparation — 2026-10-30

Native/runtime continuation is claimed on `codex/gate-native-runtime`, initially
based on `0e56096`, with tested readiness `8f95ba8` merged at `613cbe3` before
any new native build. This sub-slice prepares candidate staging and independent
loader proof. The coordinator subsequently granted filesystem fixtures and the
official DirectML provenance download; no compiler/native host/model/installer
launch has run in this sub-slice. Existing build/host script seams govern tests;
redistributables require verified provenance and applicable notices before staging.

### Verified DirectML staging preparation — 2026-10-30

The no-network `scripts/package-smart-gate.ps1` validates an explicit runtime
directory/receipt against the pinned official NuGet inventory, checks source and
copy hashes, rejects linked ancestors and malformed/duplicate paths, and stages
the runtime beside both CLAP and VST3 native binaries. All three official notice
files and the existing repository notices are retained. New candidates publish
by same-parent atomic rename with no overwrite; earlier candidates remain intact.
The existing build caller now delegates packaging and records the current narrow
unarmed ABI qualification rather than the stale pass-through-only claim.

Official DirectML 1.15.4 archive SHA256 is
`4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9`.
The extracted x64 Windows DLL matches the previously recorded cache hash exactly.
See `docs/research/gate93-directml-provenance-2026-10-30.md` for download, entry
validation, hashes, observed version terms and retained machine-local evidence.
No archive or native binary is committed; no existing cache bytes were changed.

Public-CLI filesystem fixtures used an explicitly supplied verified runtime
directory and a synthetic plugin, without loading either. Happy copy/notice and
corruption cases went RED then GREEN. A self-consistent forged DLL/receipt also
went RED then GREEN after pinning the observed inventory. Missing notice, unknown
version, invalid/duplicate path, input/output junction and new-candidate preservation
checks pass. Final fixture evidence:
`%TEMP%/cleanslate-gate-package-08ad417a-a87d-45b5-bc3b-c9a962d9fd2c/`.
Parent review identified that the standalone VST3 bundle also needs the official
notices alongside its runtime. The added public-CLI assertions failed on missing
bundled `LICENSE.txt`; the helper now retains all four pinned inventory files
beside both format binaries, preserving the three notices when the bundle moves.
GREEN fixture evidence:
`%TEMP%/cleanslate-gate-package-14606d2c-dd13-4192-813e-5687a635ac89/`;
PowerShell source parsing and `git diff --check` also pass.
Existing output-parent refusal fixtures pass with outside sentinels unchanged:
`%TEMP%/cleanslate-gate-output-f559b09c-d6bd-414d-96ee-f9ebd1127dbc/`.

This initial checkpoint completed DirectML staging preparation. The continuation
below adds actual import evidence and the verified MSVC staging inventory.
Candidate-local/sanitized-loader module evidence,
armed native processing and the remaining acceptance above are still required.
The modified full build caller has not been executed; no native build slot was
granted for this slice. Ticket 93 remains claimed.

### Native/import and CRT staging checkpoint — 2026-10-30

After an explicit compiler-slot grant, the actual DLL and both existing ABI
hosts compiled from clean `2e3adbf`. The DLL SHA256 is
`274eb182915506a685389cc9f0ca19b86e055859ab406f8b318f44efe4568e31`.
DLL/VST3 compilation completed normally; CLAP Cargo succeeded but required
coordinator-authorized termination of its sole accounted VCTIP descendant after
exact identity checks. This intervention is separately recorded and is not
normal wrapper completion. All artifacts/receipts are retained outside this
worktree at `%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-native-2e3adbf/`.

Static Gate and transitive runtime imports establish the four required app-local
MSVC DLLs. Existing desktop discovery selects installed VS2022 Build Tools redist
14.44.35112 x64 CRT; all four files have Valid Microsoft signatures and version
14.44.35211.0. Their exact hashes/provenance are pinned. The helper now accepts an
explicit MSVC directory and reuses common reparse/hash/copy verification for both
runtime inventories. The public fixture verifies every CRT beside both format
binaries and rejects missing/tampered CRT bytes, without loading code.

A second notice-reach regression failed on missing VST3 model/dependency notice;
the bundle now retains the project LICENSE and existing notices in
`Contents/Resources/licenses` as well as the outer candidate copies. Final real-
runtime/synthetic-plugin fixture evidence:
`%TEMP%/cleanslate-gate-package-0e855e0d-854d-41ca-b18c-28b809ec88c5/`.
The package API also requires the actual plugin source commit and expected build
artifact SHA256. It records plugin and packaging commits separately and rejects
changed plugin bytes; this keeps an older preserved binary's provenance distinct
from a newer packaging-only revision.
Both baseline hosts statically import VCRUNTIME140.dll before plugin loading;
independent loader qualification must account for this preload. No host/model
execution or installation has run. Compiler slot was released after builds.

### Resumed source-valid detection feedback — 2026-10-30

Verified source `57e2cc2` distinguishes waiting for current detection data from
current data for the last processed source sample. Consent remains independent;
valid absence can be current while output stays at unity. The existing gain age
check is factored once and reused by audio gain and the callback feedback. No
hysteresis, smoothing, delay, or detector algorithm changed. One AtomicU8 replaces
the fault-only snapshot and uses the existing coalesced repaint notifier.

The real callback/Panel regression produced semantic RED in
`20261030-213944-e840e1d4793740b8ac8507214acce4c0.json`, then GREEN. Final
compilation `214310-be0c68770a40429f884d5877353adbda`, all 25 library tests
`214330-f30f94aa579046959e2cd1b8f4bc544e` (1.91 seconds), strict library/test
Clippy `214333-7be0280b36e5443f86b89ddb57c187ad` and formatting
`214335-0c68609802c34132b4c35913fb916f9f` pass. The three supported rates have
explicit last-fresh/first-expired, future evidence, invalid probability, epoch
and reset assertions. An initial bad linker path failed before linking and an
unqualified exact filter selected zero tests; neither is counted as semantic RED.

All jobs used timeout/serialization only, with no RAM preflight or cap. Job
accounting remains observed membership only under 109's documented limitation.
Artifacts and exact receipts are preserved outside the worktree in
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-readiness/`.
Test executable SHA256:
`332ae4b4530de6f04c7341226957819572821c81adc6d1eeb17d0de4834d8d38`.
Five actual styled 640×440 CPU captures (unprepared, bypassed, waiting, current,
faulted) were inspected; status text fits without clipping. Native wake, physical
DPI, realtime worker deadlines, standalone runtime loading and host/PDC/listening
qualification remain unverified. 93 stays claimed; 94 stays blocked.

### Arming/readiness continuation — 2026-10-30

Claimed on `Today20092/gate93-resume` from preserved `d03d3ab`. The first
regression uses the existing public plugin lifecycle and temporary engineering
arming interface: an inactive/deactivated instance cannot arm; a prepared
instance requires explicit consent, and deactivation clears it. This checks
readiness before native editor wiring without constructing a fake native frame.
The existing editor cannot expose consent and still advertises unconditional
pass-through; that wiring remains in this slice, separate from ticket 94 polish.
Test preparation only: no Cargo/native/indexer launch, semantic RED or production
change is claimed while the coordinator owns the execution gate.

After execution grant, shared guard diagnostics were selectively integrated as
`132bc6d` / `bfc1d46`. The default 14 GiB start / 8 GiB reserve / 6 GiB owned cap /
1800-second compiler preflight passed at 19.30 GiB physical / 18.20 GiB commit.
Guard receipt `20261030-192632-16f3ea728de744b785ce25f09c3342f6.json` then refused
before launch because unrelated Android Cargo/rustc processes were active
(Cargo 19340, rustc 19204; a different repository/toolchain). Process ID is null,
peak owned commit is zero and cleanup verified. No compiler/test ran, no semantic
RED is claimed, and no unrelated process was stopped.

The planned invocation uses pinned Rust 1.99.0's existing `rust-lld.exe` only for
the final selected unit-test target via `cargo rustc --lib --profile test` and
the ordinary locked/offline/shared settings. Cargo documents final-target-only
arguments at <https://doc.rust-lang.org/cargo/commands/cargo-rustc.html>.
`shortcut:` this scoped command avoids the MSVC helper completion blocker under
109; replace it with the ordinary product check after verified bounded MSVC
helper completion. No persistent linker setting, toolchain or dependency changes.

The unrelated compiler finished; one fresh same-policy preflight passed at
20.21 GiB physical / 19.55 GiB commit. The final-target-only lld compile completed
normally in 431.64 seconds, receipt
`20261030-192712-6402e179b21c41e49b1f02ea627c2f56.json`: root/command exit 0,
empty job PIDs and cleanup verified; peak owned job commit 989,896,704 bytes,
minimum physical 15,199,465,472 / commit 12,336,652,288 bytes. This is actual
Gate test-target evidence, not a default MSVC/native package fix.

The prepared lifecycle test produced semantic RED (unprepared instance armed)
in `20261030-193445-ecc11a58fcf544948fa0ebb5a96f4bbe.json`; nonzero exit was
propagated with empty remaining job PIDs and cleanup verified. The shared
`arm_experimental` now accepts consent only while its engine is prepared/active.
The earlier temporary-consent/reset test now activates first, preserving its
intended reset/persistence checks. No processing/UI/status behavior was changed.

GREEN compilation `20261030-193511-f5c8d7449ae0480da812e81e7e00b950.json`
completed in 16.18 compiler seconds. Targeted GREEN
`20261030-193537-857b0cab6c04420091cc71e373a9ac29.json` and all 18 tests
`20261030-193549-e7f29a8e46414a82964c846c29a95639.json` pass; the full suite
took 4.95 test seconds, peak job commit 66,461,696 bytes, root/command exit 0,
empty remaining job PIDs and cleanup verified. Inference tests and compilation
used the unchanged default guard, with same-process physical/commit >=14 GiB
preflights. Formatting `20261030-193605-8926ba7cb5ab443abc4ab920bc9b4188.json`
and `git diff --check` pass. New strict Clippy and native hosts were not run.

The tested executable and receipts are retained under
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-lifecycle/`.
Behavioral source is committed at `bdb94e9`; its final documentation comment was
clarified after compilation without changing behavior. Preserved test executable
SHA256: `03a78fb905f0d8092aa5904947d1427aee15c4c42a2a0ce9fa8fff4d011a5134`.
Native editor arming/readiness, fault/stale processing truth, runtime deployment,
deadlines/PDC/listening and the rest of ticket 93 remain open. Ticket 94 stays
blocked. The global compiler slot is released after this bounded slice.

Next public-editor regression is prepared, unrun: opening the prepared editor is
not consent; its explicit Arm experimental gate click must set temporary consent
without clearing saved Bypass. The actual existing UI body is exposed through
`Panel::show(&mut egui::Ui)` with the native trait callback delegating unchanged,
so no native Frame fabrication or renderer dependency is introduced. No arming
button/status implementation or semantic RED is claimed before execution.

The public editor consent slice subsequently reached semantic RED for its missing
Arm control (`20261030-194214-788878c40ab2439d82540b397de5df42.json`), then GREEN
through actual pointer input while preserving Bypass. A public press/reset/release
regression exposed stale rearming (`20261030-194546-be0f340056114915b263e912b4f60a4b.json`).
One atomic consent token now carries its lifecycle generation; egui scopes the
action's identity by that generation and compares the complete observed token.
Reset and deactivate/reactivate retire old gestures, while a fresh click can arm.
Tab/Enter toggles consent through the standard focused widget; no mouse-only
handler, custom renderer or fake native Frame is used. A further RED showed that
bypass hid unavailable preparation (`20261030-194922-b8079c5a1b1b451592934e9d471df793.json`);
the status now reports unavailable preparation before bypass. Consent is never
presented as proof of actual processing; worker fault/stale status is still open.

Final selected-target lld compile `20261030-195006-897be551a91f4806ae3cbe32097daa7d.json`
completed in 12.39 compiler seconds, peak owned job commit 893,108,224 bytes.
All 20 tests pass in 4.90 test seconds
(`20261030-195027-40a07822903d4e5c9a5fae4c83aaa7cd.json`): peak owned job commit
67,395,584 bytes, minimum available physical 22,133,714,944 / commit 21,888,704,512
bytes, root/command exit 0, empty remaining job PIDs and verified cleanup.
Formatting `20261030-195040-a8035e685dbb44beb50e008102fc7fd9.json` and diff checks
pass. Every compiler/inference launch retained the default guard and same-process
>=14/14 GiB preflight. Parent source review found no actionable issue. New strict
Clippy, native editor/hosts, runtime packaging and subjective acceptance were not
run. No product integration, installed-link change or ticket 94 closure follows.

Initial headless test cleanup was corrected to clear unhandled egui texture deltas
before assertions, retaining the aborted fixture evidence without treating it as
a clean RED. Keyboard checks use actual Tab focus before Enter; pointer clicks
alone do not imply keyboard focus. Pinned egui source controls these API details
after Context7 quota and docs.rs access failed. Impeccable context/craft floor and
the existing design contract guided this functional change, without a redesign.

The final test executable and all slice receipts/logs are preserved under
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-editor-consent/`, SHA256
`6aed9cfcea707f193fefd0865f65cc5b15e116e1a3b859d78da0a6aadedd1194`.
After compilation, only the stale CLAP description literal and product/tracker
documentation were corrected; the tested executable retains the earlier metadata.
The next inference-linked native build must qualify its actual metadata and
runtime packaging; the retained native candidate has not been replaced. Ticket remains
claimed; compiler slot released to Podcast before any additional behavior.

Next processing-truth regression is prepared, unrun: after an explicitly armed
callback encounters invalid PCM, the actual editor must report Processing
unavailable / original audio while temporary consent remains distinct and input
bits are preserved. This uses the existing plugin callback and same public editor
body, without writing status internals or synthesizing detector output. No new
status implementation or semantic RED is claimed before execution-slot grant.

Actual-widget visual QA is also prepared, unrun: reuse the existing test-only
egui CPU mesh capture helper for three 640×440 / 1× states (unprepared, bypassed,
armed consent). Native build and capture share the unchanged extracted styling.
The opt-in `CLEANSLATE_PLUGIN_CAPTURES` directory receives PPMs from actual Panel
output, not a recreated diagram. No renderer/dependency or DPI/native claim is
added; the callback-fault regression remains the next execution priority.

### Containment audit and unrun continuation — 2026-10-30

Execution is stopped at the shared ticket 109 containment blocker. All Gate
compiler commands above launched `C:/Users/User/.cargo/bin/cargo.exe`, currently
a symbolic link to `rustup.exe`. No explicit `RUSTC` override was supplied; the
compiler path selected by the historical proxy invocation was not recorded.
Only the final linker was explicitly resolved to the actual pinned 1.99.0
`rust-lld.exe`. Subsequent tiny shared-guard probes found that a rustup launch
chain can escape the intended named job; no such mechanism is inferred solely
from Gate's receipts.

The first Gate compile receipt observed five active job processes and peak job
commit 989,896,704 bytes; the final editor compile observed five and 893,108,224
bytes. Root exit 0, empty final job PIDs and cleanup verification describe the
observed job, not proof that every compiler descendant belonged to it. Historical
per-compiler PID membership was not captured. The earlier compiler/accounting
figures therefore remain observations, not complete containment qualification.
The directly launched test executables did not use rustup; their 18/20 passing
behavioral results and actual job cleanup evidence are unchanged.

Verified consent behavior remains source `146b057` and the separately preserved
20-test executable/hash above (with the documented later metadata-only change).
The following continuation drafts are explicitly **uncompiled and unrun**:
the callback-fault/editor fallback RED; test-only reuse of the existing CPU mesh
capture helper; unchanged extraction of native style setup; and actual 640×440 / 1×
unprepared/bypassed/armed capture fixtures. No callback status implementation,
new capture output, native host/editor qualification, strict Clippy or further
compiler job followed the stop. Keep this incomplete worktree and all preserved
artifacts; 93 remains claimed and 94 remains blocked. Resume only after the shared
containment path is repaired and proved, followed by a new execution-slot grant.

### Owner memory override — 2026-10-30

The owner reports 40 GB RAM and explicitly removes memory guards under accepted
ticket 111 (`df9d707`). This supersedes every older RAM/commit preflight, reserve,
cap and memory-recovery wait above; historical receipts retain their original
measurements. Active Gate instructions/README now state the override. Gate's
build and host wrapper contain no explicit memory arguments or preflight refusal.
The common product `scripts/test-plugin-hosts.ps1` still has the three memory
arguments in this checkpoint and is reserved for the coordinator's shared caller
patch, alongside the revised guard API. Timeouts, global compiler serialization,
cancellation and owned cleanup remain. Shared files/runner and prior UI drafts
were not changed by this policy documentation patch. No build/test/native/capture
execution occurred. Compiler-membership investigation 109 is a separate remaining
blocker; removing memory caps does not establish containment or close 93/94.

Memory-removal integration is now present: core guard `791a5ed` (focused
`ce046a3`), shared host caller `bc95a5a`, and active docs/queue `b13cd31`
(focused `259db7c`). The host caller preserves Gate's `ProbeBinary` arguments and
90-second timeout while dropping the three memory arguments. Runner patch
`2c91266` was skipped because coordinator scripts are intentionally absent from
this product branch; it did not reintroduce them. Coordination remains centralized
in the desktop checkout. The resource-policy documentation conflict retained the
accepted memory-removal text and its separate containment caveat.

Static checks: all 27 product PowerShell scripts parse; no obsolete memory CLI
arguments or memory admission/pressure checks remain in active `scripts/*.ps1`;
`git diff --check` passes. All four shared guard/helper/fixture files have exactly
the coordinator root's SHA256 hashes, so its passing common tests apply to these
identical files without a redundant suite run. No product compiler, inference,
native host, UI capture or new test executed; the prepared UI/callback drafts and
their unverified status are unchanged. Ticket 93 remains claimed, 94 blocked.

### Verified callback-fault feedback and actual editor captures — 2026-10-30

This supersedes the uncompiled/unrun status of the fault/capture drafts above.
Under owner policy 111, no RAM/commit preflight, reserve or job memory cap was
used. The prepared public callback/editor regression produced semantic RED in
`20261030-204415-fef4ebc0312a4744a63c2494c12c666d.json`: invalid input was preserved
and consent remained explicit, but the editor lacked processing-fallback status.
The engine now exposes its existing fault/worker-failure result; the callback
publishes that result through one atomic Boolean, separate from consent. Faults
remain visible while later valid PCM stays original, and reset publishes actual
post-reset engine health. Unprepared state retains priority over fault status;
fault status precedes generic bypass/armed copy. No DSP policy changed.

Pinned egui-baseview source showed that its timer only polls a repaint notifier;
an atomic fault flag alone would leave an idle editor unchanged until input.
SmartGate now shares its existing notifier with the editor and requests repaint
only when processing health changes or consent/lifecycle publication changes.
The callback adds no allocation, locks, polling loop or unconditional repaint.
Native wake behavior is source-reviewed but unqualified because the notifier's
consuming method is private and no native editor was opened.

Final selected-target compile `20261030-205348-c85801da791a4aaea76826a1e45971fd.json`
passes (15.97 compiler seconds). All 23 tests pass in 5.44 test seconds
(`20261030-205419-722aebb51f664060925edc03a2ab4989.json`), including the actual
callback fault/recovery, earlier consent/lifecycle tests, bounded actual-widget
capture checks and the reused CPU renderer's own clipping check. Strict
library/test Clippy `20261030-205508-9e57a8f08b3b494ebb4f669132fbb750.json`,
formatting `20261030-205510-dd64a3bee0b44f64b0f543872e66f36c.json` and diff checks
pass. These receipts report root exit 0, empty recorded job PIDs, cleanup verified
and native job flags `0x2000` (no memory-limit flags). Informational job peaks are
922,767,360 bytes for the compile and 68,288,512 bytes for the full test run.
Actual pinned Cargo/RUSTC and final-target lld paths were selected explicitly;
the known 109 accounting/cleanup limitation is not claimed fixed by these results.

Actual `Panel::show` captures use exactly the native style setup and existing
test-only egui mesh/font renderer. Four 640×440 / 1× states—unprepared, bypassed,
armed and faulted—fit within the declared editor bounds. The faulted capture uses
real invalid PCM through the armed callback, never a forged status flag. PNGs
converted from retained PPMs with the existing ImageMagick executable were
visually inspected; no clipping was observed. These are CPU layout/copy evidence,
not native fonts, DPI negotiation, editor wake timing, FPS or sound acceptance.

The updated test executable, receipts and both original/final capture batches
are preserved under `%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261030-fault-feedback/`.
Executable SHA256: `594e46b5091215be99fe4e7e6903a41640a36e0612e816f987ae034e72001fcb`.
Verified behavioral source: `6dcc337f3bf1644ed427cf3653f71afbfd6647e6`;
the compile receipt's base `e27ca48` plus the now-committed patch identifies that
source. This identity note changes documentation only after the completed checks.
The older 20-test source/executable remain separately preserved above. No normal
plugin candidate, native host, install link, product integration or release was
changed. Stale-evidence feedback, native arming/readiness/wake, runtime deployment,
deadline/PDC/allocations and listening acceptance remain open; 93 is claimed and
94 blocked. The global execution slot is released after this checked slice.

The next readiness regression is prepared, unrun, at the same public callback
and actual Panel seam. Armed consent before any callback must show waiting for
current detection data / original audio. Two real offline blocks then provide
accepted data while the initial hold still preserves original audio; the copy
must describe the last block's current detection data, including valid absence,
without claiming continuous playback, speech presence or quality. Reset/rearm
must return to waiting rather than revive old data. No feedback implementation
or new semantic RED is claimed before the next execution-slot grant.

After that RED, one existing GainPolicy validity predicate should own accepted
event/fault/source-age validity and be reused by gain evaluation and feedback.
The approved deterministic GainPolicy/Event seam can check exact expiry and
unity fallback without scheduling a real worker or forging GUI flags. No new
dependency, callback lock/allocation or duplicated expiry/epoch formula is planned.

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

### Resource preflight — 2026-10-30

Resumption at clean `af4d921` stopped before heavy work: same-process native
memory reported 4.77 GiB available physical / 3.66 GiB commit, below the fixed
warm 8/6 and native 10/9 GiB preflight requirements. No compiler, indexer,
inference, host, retry or threshold change ran. Existing tested source remains
preserved; 93 stays claimed and 94 blocked. [Checkpoint](../../../docs/research/gate93-resume-2026-10-30.md).

### Callback checkpoint — 2026-10-28

The offline mono/stereo callback regression reached real semantic RED (gain
remained 1), then GREEN after activation/preparation and shared envelope
integration. Explicitly armed absence reaches the finite -6 dB floor; one gain
is applied to both channels. Unarmed/bypassed/reset/faulted input stays original,
including invalid sample payload bits. Processing uses fixed 256-sample chunks
and never applies future evidence early. Offline renders match exactly for
127/1536/32768 host blocks. No delay is added to audio; this does not establish
speech-onset preservation or zero detector latency. Activation/preparation and
joining teardown stay outside process/reset; no new dependency.

All 17 library tests pass in `20261028-182205-dba42bf392524f4eafb4aa44cc386e83`;
formatting and strict library/test Clippy pass
(`20261028-182304-6e43b8120a4947c9aa8aaba04dd7a279`). Cleanup is verified.
The tested executable is preserved at
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/20261028-182205/gate-library-tests.exe`,
SHA256 `f278b3b1c43ef26f8d3b7e4c80c8245e7a8be050986073340f1b9777fce11e68`.
It is not a standalone runtime package. Worker checkpoint `64c5525` precedes this
callback slice. Native compilation preflight stopped at 9.76 GiB physical /
7.82 GiB commit, below the separate 10/9 GiB requirements; no native build/host
started. Arming is currently Rust API/test-only; no editor/native arming control,
new candidate, installed link, PDC/deadline or listening qualification is claimed.
93 remains claimed and 94 blocked.

### Worker checkpoint — 2026-10-28

Owner-authorized memory cleanup stopped seven verified unused REA server
processes. Available physical/commit headroom rose 7.77/6.53 -> 8.67/8.55 GiB;
no application/service/cache change or threshold reduction. The pending worker
test reached a missing-module RED, then GREEN; a separate stereo RED preceded
independent-channel/max-confidence implementation. Fixed-capacity atomic SPSC
queues use no unsafe shared storage, mutexes or CAS retry loops. Generation
invalidation rejects queued/in-flight results across repeated/reused public
epochs; input/result overflow and nonfinite input latch a fault until reset.
Model preparation, fallible worker startup and joining teardown stay off callback.
Offline synchronization is bounded to 500 ms and unavailable in realtime mode.

All 15 library tests pass in receipt
`20261028-181617-9484ac1a3da643a4be4279e39a556426`; formatting and strict
library/test Clippy pass (`20261028-181729-24069531cf5f470cb782677fe33e3fa0`).
Cleanup is verified. No dependency changed. This is worker-level evidence:
callback remains unity, and no native-format/PDC/packaging/listening/UI acceptance
is claimed. Ticket stays claimed; 94 stays blocked. Canonical report:
`C:/Users/User/Documents/podcast-automix-rust-gui/docs/research/smart-gate-resumption-2026-10-28.md`.

### Resumption — 2026-10-28

The owner requests continuing 93 and permits sonible research if needed; the
existing evidence is sufficient for this worker/DSP slice. Canonical ownership
remains in the primary development tracker. Current branch is
`codex/smart-gate-realtime-93` at tested policy checkpoint `bb9e1a4`.

The already-applied pending worker regression now covers 44.1/48/96 kHz and
repeated resets with undrained evidence. It is unrun and requires the missing
worker module. Native preflight measured 7.51 GiB available physical / 6.52 GiB
commit, no compiler processes; no compile/index/inference/host followed below
the fixed 8 GiB warm-build start threshold. No new RED/GREEN, callback integration
or product qualification is claimed. No dependency or production source changed.

Continue with the prepared worker RED once memory permits the unchanged
8/3/2.5 GiB / 600-second warm guard and immediate >=6 GiB commit preflight.
Canonical details and next slices are in
`C:/Users/User/Documents/podcast-automix-rust-gui/docs/research/smart-gate-resumption-2026-10-28.md`.

### 2026-10-27 bounded gain-policy checkpoint

The next test-first batch adds a public immutable-Event-to-gain module without
connecting it to the callback. [Policy/checks/limits](../../../docs/research/smart-gate-gain-policy-93.md)
record actual RED/GREEN evidence: fresh absence reaches a finite -6 dB floor,
expired evidence is exact unity, and confidence 0.14 opens a previously reduced
gate within five milliseconds after lowering the demonstrated 0.5 threshold
failure to 0.10. All eight library tests pass. The owner-authorized fixed warm
8/3/2.5 GiB, 600-second profile retains one compiler and native same-process
preflight. The existing 92 path dependency/lock adds no new package identity
outside its locked graph and changes no existing Gate package versions.
No worker, callback gain, inference preparation, actual-format/PDC/offline
processing, loader qualification or UI was implemented. Laughter/whisper
preservation remains unqualified; default bypass and explicit arming remain.
This supersedes the description of the gain test as unrun, not the remaining
acceptance checks. Ticket 93 stays claimed and 94 stays blocked.

### 2026-10-27 resumed state-safety checkpoint

After the coordinator verified the authorized reboot and granted the sole heavy
slot, public state tests were executed before their implementations. New Gate
instances now default to bypass. Every saved state (including schema 1 and the
current schema 2) restores to bypass; restore is never consent to experimental
attenuation. Explicit experimental arming is an atomic, nonpersistent control,
and reset clears it without allocation. Product and bypass parameter IDs remain
unchanged. The editor does not expose arming yet, and the process callback remains
exact pass-through. No detector/runtime dependency or DSP change is included.

Default-bypass RED: `20261027-100331-cf248b739ce84a759f4321b8097603ae`;
GREEN: `20261027-100541-b0ca389701f94c2a88c6fedc202c1ed8`.
State-restore RED: `20261027-100733-6c26ddbc35324b1189b4d65fc3eedb5e`;
GREEN (all five tests): `20261027-101040-b2a0f5ab356442ff99d1d77e9f71ae05`.
Arming/reset public API RED (missing methods):
`20261027-101146-642bb270c4f74b0583e42764c8419e9e`;
GREEN (all six library tests): `20261027-101159-5c74e1b9b9804a589e3e67bd42874f48`.
Guarded formatting passed: `20261027-101309-2b260b28176846199a98fa3ac4ec8e39`.
Receipts/logs are under `%LOCALAPPDATA%/CleanSlate/BuildReceipts/`.
Compilation used the unchanged default 14/8/6 GiB guard, locked/offline Cargo,
one job and the shared pinned profile. A premature GREEN start while the prior
guard still owned a lingering helper was refused before any process launched:
`20261027-100424-1a473574f7a1415a8466c0f7f72700c2` (heavy-task-busy).
The coordinator proved and stopped only the owned VCTIP helpers after compiler
exit. No reserve failure, resource-policy relaxation or reboot was used here.

Graph search again returned no Gate coverage; no index ran. Context7 rejected
the request at quota, so installed pinned nice-plug/core 0.4.2 state/lifecycle
sources supplied the API contract. The canonical primary packaging amendment
and runtime audit were read directly without merging desktop source.

Remaining: bounded worker/epoch queues, gain policy, actual-format state and
automation/PDC/offline/lifecycle checks, allocation/deadline evidence and isolated
runtime staging/loading. The zero-added-latency design is a prospective causal
engineering prototype, not qualified speech-onset preservation. Whisper/laughter
risk remains and default bypass/explicit arming are mandatory. Full host/Clippy
checks have not run for this state-only checkpoint; ticket 93 remains claimed.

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

