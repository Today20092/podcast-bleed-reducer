# Usage guide

This guide is for CleanSlate 2.0 on Windows. For 1.0.0 on Mac or Linux, use the [guide for the earlier window](editor-workflow-1.0.md).

[Import](#1-import) · [Clean up](#2-clean-up) · [Listen](#3-listen) · [Export](#4-export) · [Sound settings](#sound-settings) · [Mouse and keyboard](#mouse-and-keyboard) · [Files](#where-your-files-are)

## 1. Import

Press **Choose tracks** and pick all the files of one recording together, one for each person. They must already be in sync. A recorder's WAV with several channels works too: each channel becomes a track.

**Continue last recording** opens your last work. **Open a project** opens a `.cleanslate` file, also one from 1.0.0.

## 2. Clean up

This runs by itself. The app reads the tracks, finds short moments where one person talks alone and one where nobody talks, and learns the voices from them.

If it cannot find a clean moment for somebody, it asks you. Drag over a few seconds where only that person talks, then press **Save**.

## 3. Listen

![The Listen screen with three tracks and the Sound panel.](images/cleanslate-2-listen.png)

- Every person has a colour. Bright bars are what you will hear, pale bars are the original.
- The yellow line is the volume. Red means the track is turned down.
- A star marks a moment the app used to learn a voice. A person marks one that you added.
- **Original**, **Cleaned** and **Removed** choose what plays. Removed plays only what was taken out: if you hear words there that you want, fix that spot.
- **Solo** plays one track.

### Check the examples

![One moment is open and the app asks who is talking.](images/cleanslate-2-check.png)

**Check the examples** plays the moments one after the other. Press **That is right**, or choose everyone you hear and press **Save**. **Do not use** removes a moment. This step is optional.

### Fix a mistake

Drag over the wrong part, choose who is talking, and press **Save**. The app learns again from your answer, so other places can improve too. Undo it with **Undo mark**.

## Sound settings

| Setting | What it does |
| --- | --- |
| Attenuation | How far a track goes down while its person is quiet |
| Mute turned-down parts | Silence in place of a lower volume |
| Full volume before speech | The track is fully open this long before the person talks |
| Fade to full volume | The time to go up |
| Fade to reduced volume | The time to go down |
| Ignore gaps shorter than | Keeps the track open in a pause shorter than this |
| Same loudness for everyone | One steady change for each track, measured only while its person talks. No compressor, no limiter ([details](effective-envelopes.md#track-level-matching)) |

The small picture beside a setting shows what it moves. **Undo** takes back the last change and **Reset** brings back the first values.

## 4. Export

Press **Sounds good**, then **Choose a folder**. The app makes a new folder in it with one WAV for each person. Each WAV has the sample rate and length of its original, so they line up in your editor. Existing files are never replaced.

**Cancel export** asks the app to stop. Wait for the result before closing the window. If saving fails, the app shows the reason and you can choose another folder. After a successful export, **Back to listening** lets you check the same recording and export again without reopening it.

If CleanSlate cannot save your latest edits, it keeps the recording open. Resolve the save error and try again before switching recordings.

If the matched loudness would go past the limit of the file, the app lowers all tracks together.

## Mouse and keyboard

**Shortcuts** or `F1` shows this list in the app. The keys cannot be changed yet.

| Do this | Result |
| --- | --- |
| Click a track | Move the play line there |
| Hold `C` over the tracks | The play line follows the mouse |
| `Space` | Play or stop |
| `1` `2` `3` | Original, Cleaned, Removed |
| `←` `→` `Home` | Back or forward 5 seconds, go to the start |
| Wheel, or `+` `-` | Zoom |
| Middle button and drag, or `Shift` and wheel | Move sideways |
| `F` | Show all |
| `Shift` + `C` | Centre the play line |
| `M` | Mark a spot |
| `E` | Check the examples |
| `1` to `9`, `0` in a spot | Choose a person, nobody |
| `S`, `Esc` in a spot | Save, close |
| `Ctrl` + `Z`, `Ctrl` + `Y` | Undo or redo a mark |

On a small window with many tracks, the wheel scrolls the tracks. Hold `Ctrl` to zoom.

## Where your files are

Your recordings stay where they are and are only read, so a write-protected SD card is fine. Keep it connected until the export is done.

The app saves your work by itself in `%LOCALAPPDATA%\CleanSlate\Projects`. It holds your answers and settings, not the audio, so keep the recordings.

A 1.0.0 project with gain points opens, and the points no longer apply. The app keeps an untouched copy of that file. See [projects with manual gain edits](effective-envelopes.md#projects-with-manual-gain-edits).
