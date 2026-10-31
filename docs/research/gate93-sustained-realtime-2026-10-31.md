# Gate sustained realtime observations

This is a device-free Rust callback observation of the default-bypassed
experimental Gate. It does not certify realtime deadlines or speech quality and
does not block GUI iteration. Production source remains the verified engine in
`54dfcf5`; only test/measurement code changes here. No private native ABI arming
hook, new dependency, timer-resolution or thread-priority change was introduced.

## First observation — preserve the unresolved fallback

Source `ad64a7dfef0c6aed385c6eef511d84c2d6494ca7` adds one ignored opt-in test.
At48 kHz it paces mono/stereo128/256/1024-frame callbacks for nominally five
seconds per case. Absolute pacing catches up immediately after late wakes.
Actual process/allocation-guard duration excludes Buffer wrapping; total helper
span and wake/finish lateness are reported separately. Model preparation,
input construction, checks, logging and teardown stay outside the guarded span.

The observation test finishes31.23 seconds with audio-integrity, NaN-payload
retention, latched-fault preservation and reset/disarm/unity assertions passing.
That completed test is **not an all-cases working-realtime pass**: mono128
entered Failed and remained unavailable for719 subsequent callbacks. Other five
cases continued reporting Current after startup and attenuated quiet input to
approximately0.501187. No callback compute span exceeded its buffer duration.

The mono128 late wake at callback1124 was87.383ms; its callback guard was19.835us.
The first latched Failed callback is inferred at1156 from the719-callback suffix.
A128-frame/48k callback submits one queue record;32 records hold85.333ms of
source. The33rd immediate catch-up call therefore strongly suggests bounded
audio-queue exhaustion after that late wake. This remains an inference until
existing failure/queue flags are observed; missing/stale evidence alone returns
Waiting/unity and does not explain Failed.

The original guard percentiles mix working callbacks with cheap Failed early
returns. State counts cover the whole case, not only the warm slice. They cannot
qualify working inference throughput. NaN injection after mono128 was already
Failed only proves payload retention in fallback, not fresh NaN detection.
Reset/rearm assertions prove consent revocation/unity but not recovered Current
inference. The diagnostic follow-up must separate those cases and preserve this
original failure rather than replace it with a cleaner run.

Root reports that GUI-preview PID28124 started during the original compile/run
window; its launch evidence identifier is
`GuiPreviews/SmartGate/launches/896e2cc5a094469d8d466208a8588340`.
The user subsequently closed it. This is a possible scheduling confound, not a
proven explanation or reason to discard the Failed observation. No universal
128-frame defect or universal timing pass is established.

The functional suite passes27 tests/one ignored in9.68 seconds. Strict
library/tests/examples Clippy passes2.33 seconds; formatting/diff checks pass.
No Rust callback allocation violation was observed. All four timeout-only
receipts finalize root0, no remaining recorded job PIDs and cleanup verified.
No RAM preflight/reserve/cap was used; the existing descendant-accounting caveat
remains.

Preserved exact test executable, compile/measurement/functional/Clippy receipts
and raw logs plus parsed `summary.json`:
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/realtime-observation-80d0a63cac104539bc7a3b3447948dcb/`.
Executable SHA256:
`586a25a97358c4f0085c0b10a5d951ef22ed777d04997a93ae39e771ab0f6417`.
The first run is immutable evidence for the diagnostic follow-up.

## Controlled diagnostic follow-up

Source `c5dd0120803b94541e19e0f4ad4c0863f1c0a768` adds only test-build
observations. Existing engine/worker flags are read outside the timed callback;
no production behavior, parameter/format API, GUI or installed artifact changes.
Raw rows now include before/after published state, and warm timings separate
Current, Waiting and already-Failed callbacks. A first-failure snapshot retains
callback fault, worker latch/thread/stop state, queue depth/capacity, generation
and processed/source progress. Its atomic fields are not a transactional view;
they cannot uniquely identify a detector error after a queue has drained.

The initial `fff690a` compile failed at the JSON macro recursion limit (exit101,
cleanup verified). Serialization was split into two objects instead of changing
crate recursion settings. The corrected compile passes in23.87 guarded seconds.
The repeat-start inventory at2026-10-31T04:09:01.1476361Z contains no Cargo,
rustc or Smart Gate host process. This is an observation, not exclusion of the
owner's independent GUI work throughout the run.

The six-case observation passes in31.60 seconds (33.28 guarded), with zero Failed
states, compute-budget exceedances or scheduled finish misses. Therefore no
first-failure snapshot was produced in this repeat. All warm callbacks were
Current; no cheap Failed returns contribute to the following timings:

| Channels | Frames | Warm Current callbacks | Guard p99 / max, us |
| --- | --- | --- | --- |
| 1 | 128 | 1687 | 19.346 / 202.540 |
| 1 | 256 | 844 | 19.835 / 45.886 |
| 1 | 1024 | 211 | 33.105 / 38.762 |
| 2 | 128 | 1687 | 17.949 / 82.832 |
| 2 | 256 | 844 | 19.346 / 58.247 |
| 2 | 1024 | 211 | 33.664 / 35.549 |

Maximum warm wake lateness across these cases is1.093ms, substantially below
the original87.383ms. The callback span still excludes asynchronous inference;
these observations do not prove universal realtime throughput or OS deadlines.
Before each NaN phase, reset/rearm reaches a fresh Current epoch in13/7/3
callbacks for128/256/1024 frames. Every case then changes callback_fault from
false to true while worker_failed remains false, publishes Failed, preserves
every original NaN/input bit, retains unity fallback on a later finite block,
and verifies reset revokes consent followed by rearmed initial unity. This
qualifies new nonfinite-input rejection separately from the original already-Failed
mono128 NaN phase.

Functional27 pass/one ignored (9.35s), strict library/tests/examples Clippy
passes (1.84s), and affected-file rustfmt/diff checks pass. Corrected compile,
measurement, functional and lint receipts all end root0, no recorded remaining
job PIDs, cleanup verified; no owned-helper intervention was needed.

Separate immutable evidence, raw rows, parsed summary, start inventories and
exact executable:
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/realtime-diagnostic-a0f1d08b4a2d4e1091a04a7bd50f1388/`.
Executable SHA256:
`4a69cb737d3a1a604650863fd306c00544cf5796119de27ff6d1885decc417df`.

The original mono128 latched failure remains unresolved. Its late-wake/catch-up
sequence and32-record effective85.33ms backlog are consistent with queue
overflow, but the original lacks a first-cause record and this repeat does not
reproduce it. No production fix or definitive causal claim is justified by
these samples. The default-bypassed GUI prototype remains distinct from release
qualification, listening/quality acceptance and sustained loaded-host evidence.

## Deterministic audio-queue overflow and recovery

Source `f2178f4` closes a narrower coverage gap. Existing tests reject an
oversized8193-sample worker submission and overflow the result queue, recovering
an offline event afterward. Neither fills the audio queue with actual128-frame
realtime callbacks nor proves recovery to Current gain application.

The new ordinary test runs the actual SmartGate process/allocation guard after
fresh Current inference. A cfg(test)-only pause request/ack stops the consumer
before its next pop. After observing an empty acknowledged pause, exactly32
finite128-frame callback records are accepted and the observed queue depth is32.
The next valid callback latches the worker generation fault and publishes Failed;
its entire input and the next finite block remain unchanged. This controlled
trigger needs no ambiguous first-cause marker or timing-dependent overload.

The RAII pause guard releases during unwinding, and the worker also exits a
pause on stop, allowing teardown even while a guard exists. All pause flags,
waits and engine forwarding are compiled only for tests; allocation, waiting and
logging are absent from the callback. After release, a bounded wait observes old
faulted records drain. Reset revokes consent; explicit rearm first reports
Waiting/unity, then real inference reaches fresh Current with positive finite
gain below unity. Existing recovery works; no production behavior fix is needed.

Focused test passes0.65s and the full functional suite passes28/one ignored
in10.66s. Strict lib/tests/examples Clippy passes12.11s; rustfmt/diff pass.
Compile/focused/functional/lint guards take26.97/1.57/11.41/15.68s respectively,
all root0, no recorded remaining job PIDs, cleanup verified, and no recorded
competing processes. No GUI/canonical/installed files were changed.

Preserved exact executable and receipts:
`%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/gate93/audio-overflow-023020307863477ea4ad34aa46d2f690/`.
Executable SHA256:
`e678a5a60d8b64db4ab9d14f9da0bd0cfc72b907eba64b81d35d7edafff02f7c`.

This proves protected fallback and explicit recovery for a deliberately full
audio queue. It does not retrospectively identify the original scheduling
incident's cause, promise recovery without explicit reset, or qualify sustained
loaded-host realtime performance. The original and controlled observational
receipts remain separate and unchanged.
