# Smart Gate editor

Operate mode. The owner rejected the first stock-widget polish on 2026-10-31.
This revision replaces its composition with an original CleanSlate instrument
panel, informed by the supplied FabFilter Pro-C/Pro-R screenshots' control
proportion, tonal materials and hierarchy. No vendor artwork, logo or resources.

Default logical size is 1000×620; compact layout remains usable at 640×440.
The graph grows with available height. Original peaks are gray, processed peaks
teal, applied reduction purple. Filled input/output level histories rise from
the bottom on a −90..0 dBFS scale, following the owner's Pro-L 2 preference.
Keep actual reduction in a separate upper strip, inspired by smart:gate. Source,
processed signal and reduction share one time axis. Peak reduction receives one
numeric annotation. Put the precise Range dial in the integrated lower control
deck, separate from trace visibility in the product toolbar. Label all scales and
keep detector readiness separate from actual applied attenuation.

Use real host data only. A 512-bin history contains 10 ms peak envelopes across
stereo channels; it is not a sample-exact waveform or a confidence estimate.
No audio produces an empty-state instruction. Stopped callbacks clear live
meters after 250 ms while history remains inspectable. Freeze affects only
the history display. UI interpolation translates existing 10 ms bins without
creating evidence or changing DSP timing. Meters attack immediately and decay
visually over 180 ms; numeric values remain immediate. Hover/selection retarget
over 120 ms; settled controls stop animating. Windows client-area animation
preference disables these transitions and scrolling interpolation.

Keep the signal view inside an 8 px inset. The new owner amendment explicitly
supersedes the previous internal-title removal: a shaped tonal header identifies
CleanSlate Smart Gate, with authored trace and Freeze controls. Quiet graphite
surfaces, beveled dial edges, mint processed signal and violet reduction preserve
CleanSlate identity. Current reduction belongs in the third right-edge GR meter.
Show concise audio state near consent; keep implementation, fixed detector timing
and experimental-consent details in its hint. Actual processing failure remains
inside the graph. No fake preset, A/B, help, neural or unsupported DSP controls.

The lower deck contains the 0–6 dB Range dial and independent saved Bypass and
temporary Enable/Disable gate. Drag vertically/horizontally; Shift changes only
the next delta for fine adjustment. Wheel and focused arrow keys adjust; double
click the outer dial resets to 6 dB. The integrated exact value uses click-to-type,
Enter/blur commit and Escape cancellation. Escape during a dial drag restores
the starting value and suppresses further motion until release. One drag is one
host begin/set/end; close/focus loss retires the gesture. The value updates audio
immediately; animation never delays parameters.
Fixed detector/timing values stay read-only in control hints. Do not draw target,
Impact or multiband controls without corresponding processing.

Reference evidence: the primary checkout's
`docs/research/smartgate-native-reference-2026-10-31.md`, especially fresh REA
record `ev_b492a411c3bd3af57cf93f003629f2b891b6daaef387b5702dd5eac7c5c0ab79`.
The reference establishes shipped structure and control text, not animation
timing or native performance equivalence. New CLAP evidence and source mechanics
are in `docs/research/fabfilter-clap-ui-2026-10-31.md` and
`docs/research/smart-gate-native-ui-mechanics-2026-10-31.md` at repository root.

Native resizing uses the pinned adapter's freely resizable hint with a logical
640×440 minimum, the real host callbacks and an in-editor corner handle. A
same-instance editor reopen remembers size; project/plugin reload uses default
1000×620. No persisted consent or new public parameter IDs are introduced.
The separate preview host labels its local tone fixture explicitly and opens no
audio device. Start/Stop feeds the actual callback at realtime cadence, with safe
default bypass and fresh temporary consent still required for gating.
