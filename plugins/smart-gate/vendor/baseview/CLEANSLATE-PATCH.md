# Windows delayed redraw correction

Unmodified base: crates.io baseview 0.4.1, registry SHA256
`4179c1b5e41cec78a6b000eaa8317ddbc2556124dabc7344ff1df89d566cc517`.
Upstream: https://github.com/RustAudio/baseview. Original MIT/Apache licenses remain.

The sole behavioral patch preserves the millisecond delay posted by WindowWaker
in BV_REQUEST_REDRAW's wparam. Zero remains immediate; positive delays use the
existing delayed timer path. Upstream discarded wparam, making an egui idle
request_repaint_after(250ms) immediately eligible again. Native post-interaction
observation then exposed multiple outstanding delayed wakes; the window now
retains only the earliest delayed-redraw deadline and retires it on immediate
redraw/delivery. User timers, poll timers and the 15 ms redraw pacer are unchanged.
Conversion and earliest-deadline regressions also compile in Smart Gate tests.

Remove this override when an adopted upstream version preserves delayed wakes.
