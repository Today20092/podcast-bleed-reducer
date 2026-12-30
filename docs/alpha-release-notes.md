# CleanSlate v2.0.0-beta.2

This beta brings a rebuilt interface, guided analysis and much faster processing. It is ready for wider testing, and it is not a stable release: the new guidance has passed automated tests on Windows, Mac and Linux, and has not yet been checked by hand or by ear on real recordings.

Changes below are relative to [v1.0.0](https://github.com/Today20092/podcast-bleed-reducer/releases/tag/v1.0.0). See the [usage guide](editor-workflow.md) for the complete workflow.

## New since beta 1

- CleanSlate makes a first draft without any marked example. Listen, then confirm its examples in one step. A draft cannot be exported until you confirm it. How good drafts sound has been tuned on one real recording only.
- Suggested examples are picked more carefully, and up to four are offered for each speaker.
- Fixes for importing tracks, storage and the inspector.

## Breaking changes

- **Manual gain editing is removed.** Gain points, selected-range edits and the Preserve and Attenuate protections are gone. Gain is automatic, shaped by your speaker examples and the sound dials. A project saved by 1.0.0 still opens. CleanSlate says once that the edits no longer apply, and before it first saves over the file it keeps an untouched copy beside it as `<name>.gain-edits-backup.cleanslate`. See [projects with manual gain edits](effective-envelopes.md#projects-with-manual-gain-edits).
- **Intel Macs are no longer supported.** The Mac package is for Apple Silicon on macOS 13 or newer. v1.0.0 is the last release for Intel Macs.
- **Linux needs glibc 2.39 or newer** (Ubuntu 24.04 or newer). v1.0.0 is the last release for Ubuntu 22.04.
- **Windows and Linux need an x86-64-v3 CPU** (AVX2: Intel Haswell, AMD Zen or newer).

## Guided analysis

- CleanSlate prepares the analysis in the background as soon as tracks are imported.
- Each track shows which examples are still needed: one clear solo example per speaker and one quiet room-tone moment. Each example is checked the moment you draw it.
- Analysis starts by itself once the minimum examples exist, and runs again when you add, change or remove one. A progress line names what it still waits for.
- After analysis, CleanSlate says whether calibration looks solid, or which spots are uncertain. **Next uncertain spot** moves the timeline there.
- CleanSlate suggests a starting room-tone moment and a solo moment for each speaker. Play it, then Accept or Dismiss. Nothing is saved until you accept.

## Interface

- A rebuilt editor, import window and export dialog, with a searchable keyboard-shortcut list.
- The export result stays beside the export controls.

## Projects, presets and import

- Save and Save As to a named project file, alongside local recovery.
- Reusable sound presets, with keyboard selection.
- A recorder's split take imports as one recording.

## Performance and reliability

- Analysis is about 2.7 times faster, rendering 5 times and export 3.7 times, and none of them block the window. These figures come from the project's synthetic benchmark session.
- A background or playback worker that fails to start shows a recoverable error.

## Updates and support

- The Windows portable build can check for a newer release and install it. Beta versions are offered only when you choose to receive prereleases.
- An optional message links to ways to support the project.

## Verification and limits

Automated checks passed on Windows x64, Mac Apple Silicon and Linux x64. No hands-on window check, real-device playback check or listening check was run for this beta. The thresholds behind the example suggestions and the uncertain-spot guidance are first values and have not been tuned on real recordings.

Windows is unsigned and Mac is ad-hoc signed, not notarized, so your operating system may show a security warning. Keep your original recordings and project backups. Quiet overlap without a representative example can receive a low ownership estimate: listen to Processed and Removed before exporting.

See the included README, MIT license and third-party notices. Verify your download against the matching SHA-256 file. For Linux without FUSE, use `--appimage-extract-and-run`. Report problems through the repository's issue tracker.
