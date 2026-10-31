# Smart Gate native editor refinement

Operate mode. Refine the original mint/charcoal editor at product base `a6ca1f6`
(ticket claim `53153d9`); retain the host-owned product identity and current real
controls. This is not the future DSP control design.

Hierarchy: aligned original/processed peak histories dominate; a separate purple
strip shows applied reduction; IN/OUT meters share the history's dBFS bounds.
Range has a reserved rail below the history so its value never masks signal.
Saved Bypass and temporary gate consent precede display-only Freeze/visibility.
Compact 640×440 and full 1000×620 use the same vocabulary and readable type.
Mint denotes processed audio/selection, gray original, purple applied reduction,
amber waiting/frozen and coral failure. Text always carries the state too.

Motion thesis: acknowledge hover/selection with the incumbent egui color
transition (120 ms, interruptible). Live level bars attack immediately and decay
over 180 ms for readability; numeric values and actual GR remain immediate.
Failure, bypass and callback expiry snap to truthful state. Freeze stops history,
not meters. Frozen/stopped right edges say Held/Last, never Now.

Budget: at most 512 bins per trace, no extra audio work, dependencies or timers.
Read history only when its sequence/generation changes or Freeze is released.
Request 16 ms while live, 33 ms frozen/live and 250 ms inactive; these are
scheduling requests, not measured presentation FPS. No decorative loops. The
adapter owns closed-window scheduling; native hidden behavior needs observation.
No OS reduced-motion input is exposed by this pinned adapter; avoid spatial
tweening, preserve immediate values, and respect egui's animation-time setting.

Verification must separate CPU widget geometry/raster work, native interaction,
host gesture calls and physical presentation. Vendor images guide hierarchy;
they establish neither our sound quality nor native 60 FPS.
