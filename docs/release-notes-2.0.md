# CleanSlate 2.0.0

CleanSlate 2.0 for Windows finds the voices as soon as you import your tracks. Listen to the first mix, confirm or correct a few moments, then export a clean WAV for each person.

![The new CleanSlate window.](https://raw.githubusercontent.com/Today20092/podcast-bleed-reducer/main/docs/images/cleanslate-2-listen.png)

## New

- **Four steps.** Import, Clean up, Listen, Export. The [usage guide](https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/editor-workflow.md) shows each one.
- **No examples needed to start.** The app finds moments of each person by itself. Check them one by one, or skip that.
- **Same loudness for everyone.** One steady change for each track, measured only while its person talks. No compressor and no limiter.
- **Full volume before speech.** The microphone can open a set time before somebody talks, so the first word is not cut.
- **You see the cleaning.** Each person has a colour, and the bars shrink where a track is turned down.
- **Quick mouse work.** Hold `C` and the play line follows the mouse. Drag with the middle button to move, and use the wheel to zoom.
- **It fits your screen**, from a small laptop window to a wide monitor.
- **Faster first mix.** In a [test with three 10-minute tracks](https://github.com/Today20092/podcast-bleed-reducer/blob/v2.0.0/docs/research/engine-waits-2026-12-30.md), the December engine changes cut the median wait from 5.71 to 1.78 seconds. The exported WAVs matched byte for byte.
- **Safer saves.** CleanSlate keeps your recording open if it cannot save your edits. You can cancel an export, see why a save failed and return to listening after a successful export.
- A recorder's recording that is split over several files imports as one.

## Before you update

- **Gain points and protected ranges are gone.** The volume is automatic, shaped by your examples and the sound settings. A 1.0.0 project still opens, and the app keeps an untouched copy before it saves over it. See [projects with manual gain edits](https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/effective-envelopes.md#projects-with-manual-gain-edits).
- **2.0.0 is for Windows 11 only**, on a processor with AVX2 (about 2015 or newer). Mac and Linux stay on [1.0.0](https://github.com/Today20092/podcast-bleed-reducer/releases/tag/v1.0.0), the last release for Intel Macs and Ubuntu 22.04.
- Unzip 2.0.0 into a new folder. It can stay beside 1.0.0.

## Not in the new window

These were in the 1.0.0 window: your own shortcuts, a light theme, Save as, one WAV with all tracks, and a choice of WAV format. Work is saved by itself, and export writes one WAV for each person. There is no update check.

## What was checked

Automated tests passed on Windows, and the packaged app checked itself: analysis, saving and opening a project, and export. It did the same in Windows Sandbox, a clean Windows without a network, where its window also opened. The window was tested with real mouse and keyboard messages. Not done: a listening test by several people, a two-hour recording in the new window, choosing files through the real Windows file window with this exact package, and a test with a screen reader.

The Windows package is not signed, so Windows may show a warning. Quiet speech under another voice can be taken for bleed: listen to **Removed** before you export.

Earlier versions: [1.0.0 and the unpublished 1.1.0](https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/release-notes-1.md).
