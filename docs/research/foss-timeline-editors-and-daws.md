# FOSS timeline editors, DAWs and Rust audio libraries

Research date: 2026-12-11. Scope: free and open-source editors, DAWs, audio editors and Rust crates that CleanSlate could (a) depend on, (b) copy code from, or (c) study for timeline UX, waveform rendering and peak caching, envelope editing, undo, project formats and playback. This is research, not a dependency selection. No code was built, run or copied, and no dependency changes are proposed by this note alone.

Method: licence and activity facts come from each project's own repository (licence file, README, source tree, commits and tags through the GitHub or Codeberg API) and from crates.io. "Last commit" is the newest commit on the default branch on the research date. A repository's activity says nothing about the quality or suitability of a particular file.

## Answer first

- The closest technical matches are two young Rust DAWs that already use **iced 0.14 canvas/mesh widgets for waveforms**: [maolan](https://github.com/maolan/maolan) (BSD-2-Clause, code may be copied with attribution) and [generic-daw](https://github.com/generic-daw/generic-daw) (GPL-3.0-only, study only).
- The mature C++ projects (Ardour, Audacity, Tenacity, LMMS, Zrythm, Qtractor, Shotcut, Kdenlive, Olive, Natron) are all GPL or AGPL. They are worth reading for ideas, but no code from them can go into MIT CleanSlate.
- Two LGPL libraries (MLT, libopenshot) could in principle be linked dynamically, but they are video frameworks. Their cost far outweighs their value for an audio-only Rust app.
- [DAWproject](https://github.com/bitwig/dawproject) (MIT spec) is the only open interchange format worth considering for "send this to a DAW" export. It supports only `hold` and `linear` automation interpolation, so CleanSlate's S-shaped fades would have to be sampled into linear points.
- The Rust crates CleanSlate already uses (iced, rodio, symphonia, rubato) remain the right base. No new playback engine is needed for current scope.

## Licence rules for an MIT application

CleanSlate is MIT ([Cargo.toml](../../Cargo.toml)). The categories below are a summary for engineering triage, not legal advice.

| Licence | Depend on it? | Copy code into CleanSlate files? |
|---|---|---|
| MIT, BSD-2/3, ISC, Zlib | Yes | Yes, keep the copyright and licence notice. |
| Apache-2.0 (alone or as `MIT OR Apache-2.0`) | Yes | Yes. With Apache-only code, keep its notice and any `NOTICE` file and mark modified files. Dual-licensed crates can be taken under MIT. |
| MPL-2.0 (Symphonia) | Yes, as an unmodified crate | Copied code stays MPL-2.0 at file level: put it in its own file under MPL, and publish source of changes to that file. Do not paste it into MIT files. |
| LGPL-2.1/3.0 (MLT, libopenshot, peaks.js) | Only as a separately replaceable library: dynamic linking, or static linking plus shipping what users need to relink against a modified library. Rust's default static linking makes this awkward. Distribution must also include the LGPL text and library source offer. | No. Copied code makes the receiving work LGPL. |
| GPL-2.0/3.0 (Ardour, Audacity, LMMS, Qtractor, Kdenlive, Shotcut, Olive, Natron, generic-daw, HexoDSP) | No, not without relicensing CleanSlate under the GPL. | No. Read for ideas, then write an independent implementation from the idea, not from the code. |
| AGPL-3.0 (Zrythm, Meadowlark) | No | No. Same as GPL, plus network-use terms. Zrythm adds Section 7 trademark terms ([licence](https://github.com/zrythm/zrythm/blob/master/LICENSES/LicenseRef-ZrythmLicense.txt)). |

Practical rule for the study-only projects: record which project and file inspired a design, describe the behaviour in the ticket, and implement from that description. Do not keep GPL source open beside the file being written.

## What CleanSlate already has

This frames what is worth borrowing. [src/waveform.rs](../../src/waveform.rs) already builds a multi-level min/max peak cache (`BASE_BUCKET = 256`, `WaveformLevel`, `visible_level`) and persists it with source stamps. The editor already has sparse source-time gain curves, transient drafts that commit one undo command, Catch up/Lock follow modes, and native-rate rendering through one shared evaluator ([editor workflow](../editor-workflow.md#analysis-and-editing)). So the most useful outside ideas are about GPU-side caching of drawn geometry, RMS overlays, envelope hit-testing and gesture details, undo granularity and interchange formats, rather than about basic peak files.

## Rust libraries

All versions and dates are from crates.io on 2026-12-11.

| Crate | Licence | Latest (date) | Status for CleanSlate | Fit |
|---|---|---|---|---|
| [iced](https://crates.io/crates/iced) | MIT | 0.14.0 (2025-12-07); repo last commit 2026-12-10 ([repo](https://github.com/iced-rs/iced)) | Current GUI. `canvas::Cache` and `iced_graphics` mesh caches are what maolan and generic-daw use for waveforms. | In use |
| [symphonia](https://crates.io/crates/symphonia) | MPL-2.0 | 0.6.1 (2026-08-13) | In use (pinned `=0.6.1`). Fine as a dependency; see MPL row above before copying code. | In use |
| [rodio](https://crates.io/crates/rodio) | MIT OR Apache-2.0 | 0.23.0 (2026-10-11) | In use at 0.21. Upgrading is a separate decision; no feature need found here. | In use |
| [cpal](https://crates.io/crates/cpal) | Apache-2.0 | 0.18.2 (2026-08-16) | Under rodio. Use directly only if CleanSlate needs its own output callback (for example a sample-accurate playhead clock). | Medium |
| [rubato](https://crates.io/crates/rubato) | MIT OR Apache-2.0 | 5.1.1 (2026-12-10) | In use, pinned `=0.16.2`. The newer API is built on `audioadapter`; see [synchronization research](synchronization-and-drift.md#candidates-and-dependency-constraints). | In use |
| [audioadapter](https://crates.io/crates/audioadapter) | MIT OR Apache-2.0 | 5.0.0 (2026-07-31) | Only relevant with a rubato upgrade ([repo](https://github.com/HEnquist/audioadapter-rs)). | Low |
| [kira](https://crates.io/crates/kira) | MIT OR Apache-2.0 | 0.12.6 (2026-10-28) | "Expressive audio library for games" ([repo](https://github.com/tesselode/kira)). Game-oriented mixer; does not offer anything CleanSlate's offline evaluator plus rodio lacks. | Low |
| [fundsp](https://crates.io/crates/fundsp) | MIT OR Apache-2.0 | 0.23.0 (2026-01-07) | DSP graph and synthesis ([repo](https://github.com/SamiPerttu/fundsp)). Not needed; CleanSlate's DSP is a gain envelope. | Low |
| [firewheel](https://crates.io/crates/firewheel) | MIT OR Apache-2.0 | 0.15.0 (2026-11-13) | Audio graph engine, now aimed at Bevy ([README](https://github.com/BillyDM/Firewheel/blob/main/README.md)). Study only if a real-time graph is ever needed. | Low |
| [creek](https://crates.io/crates/creek) | MIT OR Apache-2.0 | 1.2.3 (2025-09-22) | Real-time-safe disk streaming. Moved to [Codeberg](https://codeberg.org/Meadowlark/creek); last commit 2025-09-22. Candidate only if playback of very long sessions must stream instead of loading. | Medium-low |
| [rtrb](https://crates.io/crates/rtrb) | MIT OR Apache-2.0 | 0.4.1 (2026-10-25) | Real-time-safe SPSC ring buffer ([repo](https://github.com/mgeier/rtrb)). The standard choice if CleanSlate moves to its own cpal callback; used by generic-daw and maolan-engine. | Medium |
| [basedrop](https://crates.io/crates/basedrop) | MIT/Apache-2.0 | 0.1.3 (2025-10-29) | Deferred deallocation for audio threads ([repo](https://github.com/micahrj/basedrop)). Same condition as rtrb. | Low |
| [dasp](https://crates.io/crates/dasp) | MIT OR Apache-2.0 | 0.11.0 (2020-05-29); repo last commit 2025-09-09 | Sample and frame traits ([repo](https://github.com/RustAudio/dasp)). No release in six years. Not needed. | Low |
| [undo](https://crates.io/crates/undo) | MIT OR Apache-2.0 | 0.52.0 (2025-03-08) | Command-pattern undo/redo with merging ([repo](https://github.com/evenorog/undo)). CleanSlate already has its own undo; read for API ideas (command merging, saved-state marker), not as a migration. | Study |
| [iced_audio](https://crates.io/crates/iced_audio) | MIT | 0.17.1 (2026-09-24) | Knobs, sliders, XY pad, mod-range widgets; 0.17.1 depends on `iced 0.14.0` ([Cargo.toml](https://github.com/iced-rs/iced_audio/blob/main/Cargo.toml)). CleanSlate already has its own dials. Usable directly, or copy the "virtual slider" input logic ([README](https://github.com/iced-rs/iced_audio/blob/main/README.md)). No waveform or timeline widget. | Medium-low |
| [iced_plot](https://crates.io/crates/iced_plot) | MIT | 0.6.0 (2026-12-06) | GPU plotting widget for iced 0.14 ([Cargo.toml](https://github.com/donkeyteethUX/iced_plot/blob/main/Cargo.toml)). New (1,543 downloads). Possible for diagnostics plots, not for the editor lanes. | Low |
| [plotters-iced](https://crates.io/crates/plotters-iced) | MIT | 0.11.0 (2024-09-18) | Targets iced 0.13 ([Cargo.toml](https://github.com/Joylei/plotters-iced/blob/master/Cargo.toml)); incompatible with iced 0.14. | No |
| [egui_plot](https://crates.io/crates/egui_plot) | MIT OR Apache-2.0 | 0.39.0 (2026-12-01) | egui only; cannot be used inside iced. Study its zoom/pan-around-cursor and axis-tick code if needed ([repo](https://github.com/emilk/egui_plot)). | Low |
| [waveform](https://crates.io/crates/waveform) | non-standard | 0.3.2 (2017-09-15) | Abandoned image renderer. Skip. | No |
| [ebur128](https://crates.io/crates/ebur128) | MIT | 0.1.11 (2026-10-26) | EBU R128 loudness ([repo](https://github.com/sdroege/ebur128)). Outside the editor question, but the natural crate if export loudness targets are added. | Medium (future) |
| [nih-plug](https://github.com/robbert-vdh/nih-plug) | ISC framework; VST3 export and many bundled plugins GPL-3.0 ([README](https://github.com/robbert-vdh/nih-plug/blob/master/README.md)) | Not on crates.io (API returns 404); last commit 2026-09-03 | Plugin framework. Relevant only to the plugin research track, and VST3 output brings GPL-3.0. | No (for the app) |
| [dawproject](https://crates.io/crates/dawproject) | MIT OR Apache-2.0 (crates.io); repo reports Apache-2.0 | 0.12.0 (2026-10-27) | Third-party Rust port of DAWproject ([repo](https://github.com/bkbkb-net/dawproject)). See DAWproject below. | Medium (if export to DAW is wanted) |

Not found or not relevant: "Kwavers" exists but is an ultrasound physics simulator ([repo](https://github.com/ryancinsight/kwavers), MIT), not an audio editor. [hexodsp](https://crates.io/crates/hexodsp) is GPL-3.0-or-later, last published 2024-01-04, and its listed repository `github.com/WeirdConstructor/HexoDSP` now returns 404 on GitHub and was not found on Codeberg; its current home could not be verified. It is a modular-synth DSP graph and is not relevant to CleanSlate.

## Rust DAWs and editors

| Project | Licence | Stack | Activity | Fit |
|---|---|---|---|---|
| [maolan](https://github.com/maolan/maolan) and its crates [widgets](https://github.com/maolan/widgets), [engine](https://github.com/maolan/engine), [editor](https://github.com/maolan/editor) | BSD-2-Clause (all four) | iced 0.14 + `iced_wgpu`, `iced_aw`; rtrb, basedrop, audioadapter, rubato 5 ([maolan-widgets deps](https://crates.io/crates/maolan-widgets), [maolan-engine deps](https://crates.io/crates/maolan-engine)) | DAW 0.4.2 released 2026-11-17; widgets last commit 2026-12-08; very small community (1–186 stars) | **High (copy with attribution)** |
| [generic-daw](https://github.com/generic-daw/generic-daw) | GPL-3.0-only | iced (author's fork, branch `generic-daw`), cpal 0.18.2, symphonia 0.6.1, rtrb ([gui](https://github.com/generic-daw/generic-daw/blob/main/generic_daw_gui/Cargo.toml), [core](https://github.com/generic-daw/generic-daw/blob/main/generic_daw_core/Cargo.toml)) | Last commit 2026-12-10, "early-in-development" | **High (study only)** |
| [transit](https://github.com/transit-audio/transit) | MIT OR Apache-2.0 ([Cargo.toml](https://github.com/transit-audio/transit/blob/main/Cargo.toml)) | egui/eframe 0.36, cpal, rtrb, symphonia 0.5 | v0.7.6 released 2026-12-01 | Medium-low (egui, but engine code is copyable) |
| [futureboard-studio](https://github.com/futureboard/futureboard-studio) | MIT | Vendored GPUI, wgpu, fundsp, cpal, rubato 0.16 | Last push 2026-11-25 | Low (GPUI) |
| [Meadowlark](https://codeberg.org/Meadowlark/Meadowlark) | AGPL-3.0 | No code on the main branch; old code in `old` and `dev-(old)` branches ([README](https://github.com/MeadowlarkDAW/Meadowlark/blob/main/README.md)) | Last commit 2025-09-21 on Codeberg | Low |

What to look at:

- **maolan `widgets/src/waveform.rs`** ([source](https://github.com/maolan/widgets/blob/main/src/waveform.rs), 744 lines): an iced `SampleWaveform` widget with visible range, playhead, selection with draggable edges, crossfade handles, markers, and click/scroll/middle-click callbacks. This is the same feature set as CleanSlate's lanes and is BSD-2 licensed.
- **maolan `widgets/src/cached_canvas.rs`** ([source](https://github.com/maolan/widgets/blob/main/src/cached_canvas.rs)): keeps tessellated canvas meshes cached on the `iced_wgpu` side so redraws reuse GPU meshes. It depends on `iced_wgpu` internals, so check it against CleanSlate's renderer setup (CleanSlate also pins `iced_tiny_skia`) before adopting.
- **maolan `widgets/src/curve_editor.rs`** ([source](https://github.com/maolan/widgets/blob/main/src/curve_editor.rs)): a small canvas curve editor (draw a line of points, delete a point, preview while dragging). Simpler than CleanSlate's envelope model; useful for hit-testing and preview patterns.
- **maolan engine `src/history.rs` and `src/engine/automation.rs`** ([tree](https://github.com/maolan/engine/tree/main/src)): undo history and automation in a BSD-licensed Rust engine. Not reviewed line by line.
- **generic-daw `generic_daw_gui/src/widget/clip.rs`** ([source](https://github.com/generic-daw/generic-daw/blob/main/generic_daw_gui/src/widget/clip.rs)): keeps a `mesh::Cache` and a `canvas::Cache` per clip in widget state and clears them in `diff` when the clip changes. This is the most direct example of iced mesh caching for waveforms. GPL: study only.
- **generic-daw `generic_daw_gui/src/widget/playlist.rs` and `seeker.rs`** ([tree](https://github.com/generic-daw/generic-daw/tree/main/generic_daw_gui/src/widget)): arrangement scrolling, zoom and seek bar in iced. GPL: study only.

## C++ DAWs and audio editors (all study only)

| Project | Licence (verified file) | Stack | Activity | Fit |
|---|---|---|---|---|
| [Ardour](https://github.com/Ardour/ardour) (mirror of git.ardour.org) | GPL-2.0-or-later ([COPYING](https://github.com/Ardour/ardour/blob/master/COPYING)) | C++, GTK2 + own canvas | Last commit 2026-12-07; tag 9.11 dated 2026-12-03 | High (ideas) |
| [Audacity](https://github.com/audacity/audacity) | GPL-3.0 overall; files default to GPL-2.0-or-later ([LICENSE.txt](https://github.com/audacity/audacity/blob/master/LICENSE.txt)) | C++; 4.x UI in Qt Quick/QML (`src/projectscene/qml`), legacy libraries under `au3/` | Audacity 4.0.2 released 2026-11-02; last commit 2026-12-11 | High (ideas) |
| [Tenacity](https://codeberg.org/tenacityteam/tenacity) (GitHub is a [mirror](https://github.com/tenacityteam/tenacity)) | GPL-2.0 except `lib-src` ([LICENSE.txt](https://github.com/tenacityteam/tenacity/blob/main/LICENSE.txt)) | C++, wxWidgets (Audacity fork) | v1.3.5 released 2026-07-06; last commit 2026-12-05 | Low (Audacity covers it) |
| [LMMS](https://github.com/LMMS/lmms) | GPL-2.0-or-later (file headers) | C++, Qt | Last commit 2026-12-06; last stable release 1.2.2 (2020-07-04) | Low-medium |
| [Zrythm](https://github.com/zrythm/zrythm) (mirror) | AGPL-3.0-or-later + trademark terms ([licence](https://github.com/zrythm/zrythm/blob/master/LICENSES/LicenseRef-ZrythmLicense.txt)) | C++, moving from GTK to Qt Quick | Last commit 2026-11-30; v1.0.0 2024-11-21, 2.0 alphas since | Low-medium |
| [Qtractor](https://github.com/rncbc/qtractor) | GPL-2.0 (GitHub detection) | C++, Qt | Tag v1.7.0 2026-11-13; last commit 2026-12-11 | Medium (ideas) |

What to look at:

- **Ardour automation (envelope) model and editing.** Data model: [libs/evoral/ControlList.cc](https://github.com/Ardour/ardour/blob/master/libs/evoral/ControlList.cc) (sorted control points, interpolation, thinning) and [libs/ardour/automation_list.cc](https://github.com/Ardour/ardour/blob/master/libs/ardour/automation_list.cc). Drawing and dragging: [gtk2_ardour/automation_line.cc](https://github.com/Ardour/ardour/blob/master/gtk2_ardour/automation_line.cc) and the drag classes in [gtk2_ardour/editor_drag.cc](https://github.com/Ardour/ardour/blob/master/gtk2_ardour/editor_drag.cc). Worth studying for point thinning after a drag, multi-point vertical drags and how a drag is one undoable command.
- **Ardour waveform and peaks.** Peak-file building in [libs/ardour/audiosource.cc](https://github.com/Ardour/ardour/blob/master/libs/ardour/audiosource.cc) ([peak.h](https://github.com/Ardour/ardour/blob/master/libs/ardour/ardour/peak.h)); background-rendered, cached waveform images in [libs/waveview/wave_view.cc](https://github.com/Ardour/ardour/blob/master/libs/waveview/wave_view.cc) and [wave_view_private.cc](https://github.com/Ardour/ardour/blob/master/libs/waveview/wave_view_private.cc). The image cache keyed by zoom and amplitude is the idea to compare against CleanSlate's canvas redraws.
- **Ardour undo.** [libs/pbd/undo.cc](https://github.com/Ardour/ardour/blob/master/libs/pbd/undo.cc) and [command.h](https://github.com/Ardour/ardour/blob/master/libs/pbd/pbd/command.h): named undo transactions grouping several commands.
- **Audacity envelope.** [au3/libraries/au3-mixer/Envelope.cpp](https://github.com/audacity/audacity/blob/master/au3/libraries/au3-mixer/Envelope.cpp) (point storage, linear and dB interpolation, integral for rendering), [au3/src/tracks/ui/EnvelopeHandle.cpp](https://github.com/audacity/audacity/blob/master/au3/src/tracks/ui/EnvelopeHandle.cpp) (hit-testing and dragging) and [au3/src/EnvelopeEditor.cpp](https://github.com/audacity/audacity/blob/master/au3/src/EnvelopeEditor.cpp). Audacity's envelope is the closest UX match to CleanSlate's manual gain points.
- **Audacity waveform caches.** [WaveDataCache.cpp](https://github.com/audacity/audacity/blob/master/au3/libraries/au3-wave-track-paint/waveform/WaveDataCache.cpp), [WaveBitmapCache.cpp](https://github.com/audacity/audacity/blob/master/au3/libraries/au3-wave-track-paint/waveform/WaveBitmapCache.cpp) and [GraphicsDataCache.cpp](https://github.com/audacity/audacity/blob/master/au3/libraries/au3-wave-track-paint/GraphicsDataCache.cpp): a two-stage cache (min/max/RMS data per zoom, then bitmaps). The Audacity 4 painters in [src/projectscene/view/tracksitemsview/au3/](https://github.com/audacity/audacity/tree/master/src/projectscene/view/tracksitemsview/au3) split drawing into min/max/RMS, connecting-dots and individual-samples modes by zoom level. CleanSlate draws min/max only; the RMS band and sample-level mode are the ideas to consider.
- **Audacity undo and project file.** [UndoManager.cpp](https://github.com/audacity/audacity/blob/master/au3/libraries/au3-project-history/UndoManager.cpp) (whole-state snapshots with shared sample blocks) and [ProjectFileIO.cpp](https://github.com/audacity/audacity/blob/master/au3/libraries/au3-project-file-io/ProjectFileIO.cpp) with [SqliteSampleBlock.cpp](https://github.com/audacity/audacity/blob/master/au3/libraries/au3-project-file-io/SqliteSampleBlock.cpp) (the `.aup3` SQLite format). CleanSlate's projects reference sources instead of embedding audio, so only the snapshot-undo idea transfers.
- **LMMS.** [src/core/AutomationClip.cpp](https://github.com/LMMS/lmms/blob/master/src/core/AutomationClip.cpp), [src/core/SampleThumbnailCache.cpp](https://github.com/LMMS/lmms/blob/master/src/core/SampleThumbnailCache.cpp), [src/core/ProjectJournal.cpp](https://github.com/LMMS/lmms/blob/master/src/core/ProjectJournal.cpp). Music-sequencer oriented; less relevant than Ardour.
- **Zrythm.** QML automation arranger ([AutomationArranger.qml](https://github.com/zrythm/zrythm/blob/master/src/frontends/gui/qml/components/arranger/AutomationArranger.qml)) and [WaveformViewer.qml](https://github.com/zrythm/zrythm/blob/master/src/frontends/gui/qml/components/WaveformViewer.qml). The codebase is mid-migration; read Ardour first.
- **Qtractor.** [src/qtractorCurve.cpp](https://github.com/rncbc/qtractor/blob/main/src/qtractorCurve.cpp) (automation curves), [src/qtractorAudioPeak.cpp](https://github.com/rncbc/qtractor/blob/main/src/qtractorAudioPeak.cpp) (peak files), [src/qtractorCommand.cpp](https://github.com/rncbc/qtractor/blob/main/src/qtractorCommand.cpp). Compact single-author code, easier to read than Ardour's.

## Video editors and frameworks

| Project | Licence | Stack | Activity | Fit |
|---|---|---|---|---|
| [MLT](https://github.com/mltframework/mlt) | LGPL-2.1 framework (README: "MLT is a LGPL multimedia framework"); some modules (for example `plusgpl`) are GPL | C | v7.42.0 released 2026-10-03; last commit 2026-12-10 | Low |
| [Shotcut](https://github.com/mltframework/shotcut) | GPL-3.0 | C++/Qt Quick on MLT | v26.11.15 released 2026-11-16 | Medium-low (ideas) |
| [Kdenlive](https://invent.kde.org/multimedia/kdenlive) ([GitHub mirror](https://github.com/KDE/kdenlive)) | Files carry REUSE SPDX headers; timeline model is `GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL` ([timelinemodel.cpp](https://github.com/KDE/kdenlive/blob/master/src/timeline2/model/timelinemodel.cpp)) | C++/Qt Quick on MLT | Tag v26.12.0 dated 2026-12-04 | Medium-low (ideas) |
| [Olive](https://github.com/olive-editor/olive) | GPL-3.0 | C++/Qt | Last commit 2024-12-05; README says "alpha software ... highly unstable" | Low (inactive about two years) |
| [libopenshot](https://github.com/OpenShot/libopenshot) / [openshot-qt](https://github.com/OpenShot/openshot-qt) | LGPL-3.0 / GPL-3.0 | C++ library / Python + Qt UI | Both released 2026-12-07 (v1.3.0 / v4.3.0) | Low |
| [Natron](https://github.com/NatronGitHub/Natron) | GPL-2.0 | C++/Qt node compositor | Last commit 2026-12-11; last release v2.5.0 (2022-11-26) | Very low (compositing, not timelines) |

What to look at:

- **Shotcut**: audio waveform generation off the UI thread in [src/models/audiolevelstask.cpp](https://github.com/mltframework/shotcut/blob/master/src/models/audiolevelstask.cpp); explicit command classes for every timeline edit in [src/commands/timelinecommands.cpp](https://github.com/mltframework/shotcut/blob/master/src/commands/timelinecommands.cpp) with [undohelper.cpp](https://github.com/mltframework/shotcut/blob/master/src/commands/undohelper.cpp).
- **Kdenlive**: audio thumbnail jobs in [src/jobs/audiolevels/](https://github.com/KDE/kdenlive/tree/master/src/jobs/audiolevels) and QML drawing in [ClipAudioThumbs.qml](https://github.com/KDE/kdenlive/blob/master/src/timeline2/view/qml/ClipAudioThumbs.qml); keyframe model in [keyframemodel.cpp](https://github.com/KDE/kdenlive/blob/master/src/assets/keyframes/model/keyframemodel.cpp); undo with lambdas in [src/doc/docundostack.cpp](https://github.com/KDE/kdenlive/blob/master/src/doc/docundostack.cpp).
- **Olive**: [app/audio/audiovisualwaveform.h](https://github.com/olive-editor/olive/blob/master/app/audio/audiovisualwaveform.h) builds summaries at several sample rates and rebuilds them from mipmaps (`OverwriteSamplesFromMipmap`). Same idea as CleanSlate's levels.
- **MLT / libopenshot keyframes**: [src/framework/mlt_animation.c](https://github.com/mltframework/mlt/blob/master/src/framework/mlt_animation.c) and [libopenshot src/KeyFrame.cpp](https://github.com/OpenShot/libopenshot/blob/develop/src/KeyFrame.cpp) show keyframe interpolation types (constant, linear, Bezier). LGPL: ideas only, unless linked as a library, which is not justified for CleanSlate.

## Formats and web waveform tools

- **[DAWproject](https://github.com/bitwig/dawproject)** (MIT; tag v1.0.0; last commit 2025-07-12): ZIP containing `project.xml` and `metadata.xml`, with [Project.xsd](https://github.com/bitwig/dawproject/blob/main/Project.xsd) and [MetaData.xsd](https://github.com/bitwig/dawproject/blob/main/MetaData.xsd). It covers audio clips, fades, volume and pan automation ([README](https://github.com/bitwig/dawproject/blob/main/README.md)). The schema's interpolation enumeration has only `hold` and `linear`; units include `decibel`, `linear` and `normalized`; time units are `beats` or `seconds`. A CleanSlate export would write one track per source, one clip per file and volume automation `Points` sampled from the effective envelope. The S-curves need sampling at a resolution chosen and tested against the native evaluator. Importer support varies by DAW; this note did not test any DAW. Fit: medium, if "open in my DAW" becomes a requirement.
- **[wavesurfer.js](https://github.com/katspaugh/wavesurfer.js)** (BSD-3-Clause; 8.1.2 released 2026-12-09): plugins [envelope.ts](https://github.com/katspaugh/wavesurfer.js/blob/main/src/plugins/envelope.ts), [regions.ts](https://github.com/katspaugh/wavesurfer.js/blob/main/src/plugins/regions.ts), [minimap.ts](https://github.com/katspaugh/wavesurfer.js/blob/main/src/plugins/minimap.ts) and [zoom.ts](https://github.com/katspaugh/wavesurfer.js/blob/main/src/plugins/zoom.ts). Small, readable, permissively licensed interaction code (envelope point dragging, region drag/resize, overview minimap). Copyable with attribution, but TypeScript, so it would be a port. Fit: medium.
- **BBC [audiowaveform](https://github.com/bbc/audiowaveform)** (GPL-3.0; 1.10.3, 2025-08-20) and **[peaks.js](https://github.com/bbc/peaks.js)** (LGPL-3.0; last commit 2025-11-08): the [waveform data format](https://github.com/bbc/audiowaveform/blob/master/doc/DataFormat.md) is a documented, simple min/max file. CleanSlate has its own persisted cache, so there is no need to adopt it. Fit: low.

## Podcast-specific FOSS

No established open-source equivalent of Auphonic's multitrack leveller and ducking was found. What exists:

- [g0ku321/podcast-automix](https://github.com/g0ku321/podcast-automix) (MIT, Python): a Dugan-style gain-sharing automixer for two microphones, processed in 60-second chunks ([README](https://github.com/g0ku321/podcast-automix/blob/main/README.md)). Created 2026-09-20, last push 2026-09-27, 9 stars. A useful baseline for comparison listening, not a component.
- [oddnoiseaudio/podcast-automix](https://github.com/oddnoiseaudio/podcast-automix) (AGPL-3.0, C++ VST3): learns per-band bleed between microphone pairs while one person talks, then removes crosstalk ([README](https://github.com/oddnoiseaudio/podcast-automix/blob/main/README.md)). Created and last pushed 2026-11-16. Close in concept to CleanSlate's ownership analysis; AGPL, so ideas only. Its claims were not tested.
- [Ultraschall](https://github.com/Ultraschall/ultraschall-portable) (MIT, Lua): podcast extensions for REAPER, which is proprietary. README still targets REAPER 6.27; last release us503 (2021-04-07), commits through 2026-12-07. Fit: low.
- [ffmpeg-normalize](https://github.com/slhck/ffmpeg-normalize) (MIT, Python; 1.46.2 released 2026-12-07): loudness normalization through FFmpeg. Relevant to delivery loudness, not to bleed or ducking.

## Recommended next steps

Ranked for iced + Rust + MIT.

1. **Read maolan's `waveform.rs`, `cached_canvas.rs` and `curve_editor.rs` (BSD-2, iced 0.14).** These are the only permissively licensed iced 0.14 audio-timeline widgets found. Compare their caching and interaction handling with CleanSlate's lanes. Copy pieces only with the BSD-2 notice, and confirm the `iced_wgpu` dependency is acceptable alongside CleanSlate's renderer setup.
2. **Study generic-daw's `widget/clip.rs` mesh caching (GPL, ideas only)** together with item 1. Prototype per-lane `mesh::Cache` reuse only if a measured redraw cost justifies it (see the [performance review](fabfilter-performance-final-review-2026-10-21.md)).
3. **Study Audacity's envelope and waveform painters** (`Envelope.cpp`, `EnvelopeHandle.cpp`, `WaveDataCache`, min/max/RMS and sample-level painters) and **Ardour's `automation_line.cc` / `ControlList.cc`** for gain-point hit-testing, thinning, multi-point drags and an RMS band. Write any change from a ticket description, not from the GPL source.
4. **Keep the current stack.** iced, rodio, symphonia and rubato cover current needs. Consider rtrb plus a direct cpal callback only if a ticket needs sample-accurate playhead timing that rodio cannot report.
5. **If DAW hand-off is requested, prototype a DAWproject export** from the MIT schema (optionally the `dawproject` crate after reviewing it). Check sampled volume points against the native evaluator and open the result in at least one DAW that claims support.

## Limitations

- Activity is measured from commits and tags only. Code quality, test coverage and maintainer responsiveness were not assessed.
- The maolan, generic-daw and podcast-automix projects are small and recent; their long-term maintenance is unknown.
- Source files named above were located through repository trees; only the excerpts quoted here (signatures, headers, README lines) were read. Their algorithms were not reviewed line by line.
- GitHub licence detection was cross-checked with the licence file where GitHub reported `NOASSERTION`. LMMS, Qtractor, Shotcut, Olive, Natron and libopenshot rely on GitHub's detection plus, for LMMS, a file header. Per-file licences in Kdenlive and Audacity vary; check the specific file before relying on any statement here.
- The `oc` web CLI was not needed: every fact came from the GitHub, Codeberg and crates.io APIs.
