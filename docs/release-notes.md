# CleanSlate 2.0.0

A new, simpler window for Windows: import your tracks, and the app finds the voices by itself. You listen, say yes or fix a spot, and export.

![The new CleanSlate window.](https://raw.githubusercontent.com/Today20092/podcast-bleed-reducer/main/docs/images/cleanslate-2-listen.png)

## New

- **Four steps.** Import, Clean up, Listen, Export. The [usage guide](https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/editor-workflow.md) shows each one.
- **No examples needed to start.** The app finds moments of each person by itself. Check them one by one, or skip that.
- **Same loudness for everyone.** One steady change for each track, measured only while its person talks. No compressor and no limiter.
- **Full volume before speech.** The microphone can open a set time before somebody talks, so the first word is not cut.
- **You see the cleaning.** Each person has a colour, and the bars shrink where a track is turned down.
- **Quick mouse work.** Hold `C` and the play line follows the mouse. Drag with the middle button to move, and use the wheel to zoom.
- **It fits your screen**, from a small laptop window to a wide monitor.
- **Faster.** Analysis is about 2.7 times faster than 1.0.0, rendering 5 times and export 3.7 times, on the project's synthetic benchmark session.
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
