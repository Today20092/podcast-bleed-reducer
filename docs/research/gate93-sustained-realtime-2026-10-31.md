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
