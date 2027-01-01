<h1 align="center">
  <a href="https://today20092.github.io/podcast-bleed-reducer/">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="assets/cleanslate-logo-dark.svg">
      <img src="assets/cleanslate-logo-light.svg" alt="CleanSlate" width="420">
    </picture>
  </a>
</h1>

<p align="center">Turn down microphone bleed in multitrack podcasts. Free, offline and open source.</p>

<p align="center">
  <a href="https://github.com/Today20092/podcast-bleed-reducer/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/Today20092/podcast-bleed-reducer?style=for-the-badge&amp;label=Release&amp;color=C4A7E7&amp;labelColor=493267"></a>
  <a href="docs/ownership-explained.md"><img alt="Runs offline" src="https://img.shields.io/badge/Runs-Offline-A2FFB0?style=for-the-badge&amp;labelColor=246732"></a>
  <a href="LICENSE"><img alt="Licence: MIT" src="https://img.shields.io/badge/Licence-MIT-B5DFE8?style=for-the-badge&amp;labelColor=29626B"></a>
</p>

<p align="center"><b><a href="#download">Download</a></b> · <a href="https://today20092.github.io/podcast-bleed-reducer/">Website</a> · <a href="docs/editor-workflow.md">Usage guide</a> · <a href="docs/release-notes.md">What's new</a> · <a href="ROADMAP.md">Roadmap</a> · <a href="https://github.com/Today20092/podcast-bleed-reducer/issues/new/choose">Report a problem</a></p>

![The CleanSlate window with three tracks, one colour for each person. A yellow line shows the volume, and red marks where a track is turned down. The Sound panel is on the right.](docs/images/cleanslate-2-listen.png)

When several people record in one room, every microphone also picks up everyone else. That is bleed, and it makes a podcast sound hollow. CleanSlate learns each person's voice and turns their microphone down while they are quiet.

## Four steps

<p align="center">
  <a href="docs/diagrams/workflow.html">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/diagrams/workflow-dark.svg">
      <img src="docs/diagrams/workflow.svg" alt="1. You import your tracks. 2. The app finds the voices. 3. You say yes, or fix it. 4. You export clean tracks." width="760">
    </picture>
  </a>
</p>

1. **Import.** Pick one audio file for each person. The files must already be in sync.
2. **Clean up.** The app finds short moments where one person talks, and learns the voices from them.
3. **Listen.** Compare the original with the cleaned sound. If you like, go through the moments and press **That is right**, or choose who is talking.
4. **Export.** You get one WAV for each person, the same length as the original. You can cancel while saving or go back to listening after export.

![One moment is open. The app asks who is talking, with Host chosen, and a blue button says That is right.](docs/images/cleanslate-2-check.png)

The [usage guide](docs/editor-workflow.md) explains every setting and shortcut. The pictures show a made-up podcast with computer voices.

**Faster first mix in 2.0.** On a Windows PC with three 10-minute tracks, the [December engine changes](docs/research/engine-waits-2026-12-30.md) cut the median wait from 5.71 to 1.78 seconds. The exported WAVs matched byte for byte.

## Download

<!-- downloads:start -->
| Platform | Download | How to run |
| --- | --- | --- |
| Windows 11, 64-bit | [Download v2.1.0](https://github.com/Today20092/podcast-bleed-reducer/releases/download/v2.1.0/CleanSlate-2.1.0-windows-x64.zip) · [SHA-256](https://github.com/Today20092/podcast-bleed-reducer/releases/download/v2.1.0/CleanSlate-2.1.0-windows-x64.zip.sha256) | Extract the entire ZIP, then open `CleanSlate.exe`. Keep the support files together. |
| Mac, Apple Silicon, macOS 13+ | [Download v1.0.0](https://github.com/Today20092/podcast-bleed-reducer/releases/download/v1.0.0/CleanSlate-1.0.0-macos-arm64.dmg) · [SHA-256](https://github.com/Today20092/podcast-bleed-reducer/releases/download/v1.0.0/CleanSlate-1.0.0-macos-arm64.dmg.sha256) | Open the DMG and drag `CleanSlate.app` to Applications. |
| Linux, 64-bit x86, glibc 2.39+ | [Download v1.0.0](https://github.com/Today20092/podcast-bleed-reducer/releases/download/v1.0.0/CleanSlate-1.0.0-linux-x64.AppImage) · [SHA-256](https://github.com/Today20092/podcast-bleed-reducer/releases/download/v1.0.0/CleanSlate-1.0.0-linux-x64.AppImage.sha256) | Allow the AppImage to run as a program in its file properties, then open it. |
<!-- downloads:end -->

- **2.0 and its new window are for Windows.** Mac and Linux stay on 1.0.0 for now, with the [earlier window](docs/editor-workflow-1.0.md).
- Windows needs a processor with AVX2 (about 2015 or newer). It may show a blue warning, because the app is not signed: choose **More info**, then **Run anyway**.
- Mac needs Apple silicon. [Report a Mac issue](https://github.com/Today20092/podcast-bleed-reducer/issues/new?template=bug-report.yml) with your macOS version and what happened.
- If a Linux system cannot open the AppImage, run it with `--appimage-extract-and-run`.
- 2.0 has no update check yet. To update, download the new ZIP into a new folder. Your recordings and projects are not in that folder.

## What you can change

| Setting | What it does |
| --- | --- |
| Attenuation | How far a quiet microphone goes down, or mute it |
| Full volume before speech | Opens the microphone a moment before the person talks |
| Fades | How fast the volume goes up and down |
| Ignore short gaps | Keeps the microphone open in a short pause |
| Same loudness for everyone | One steady change for each track, so everyone is equally loud. No compressor and no limiter |

## Good to know

- Your original files are never changed. Nothing leaves your computer unless you choose to share a report or opt in to automatic error reports with a configured receiver (off by default; see [support diagnostics](docs/support-intake.md)).
- CleanSlate does not put tracks in sync, and it does not mix. Use your usual editor for that.
- It can make mistakes, above all when somebody talks quietly under another person. Listen to **Removed** before you export: it plays only what was taken out.
- It has not been compared with other tools in a formal test.

## Video

[![Watch the CleanSlate walkthrough on YouTube](https://img.youtube.com/vi/Tumeje13o5g/hqdefault.jpg)](https://youtu.be/Tumeje13o5g)

[Why Your Podcast Audio Sounds Bad (And How to Fix It)](https://youtu.be/Tumeje13o5g) shows version 1.0 in 7½ minutes. A video of the 2.0 steps is [planned](ROADMAP.md#usage-video).

## How it works

Two questions decide the volume. Is somebody talking into this microphone? And is it the person this microphone belongs to? CleanSlate measures the sound of all tracks together, trains a small model for this one recording from the example moments, and draws a volume line for each track. What you hear in the app is what you export.

Read [how CleanSlate reduces bleed](docs/ownership-explained.md) and [how the volume line is made](docs/effective-envelopes.md).

## Why I made it

I make many podcasts and wanted a local tool without a monthly fee. I used a gate, but on my recordings a voice and its bleed were often too close in level to set one threshold. I needed something that knows who is talking. CleanSlate does that first pass, and you check it by listening.

## Build and contribute

The window is written in [Blood](https://blood-lang.org/) and the engine in Rust. Start with the [developer guide](docs/development.md), the [window's guide](blood-ui/README.md) and [contributing](CONTRIBUTING.md). You do not need to write code to help: [tell us](https://github.com/Today20092/podcast-bleed-reducer/issues/new/choose) about a confusing button or a recording that came out wrong. Share recordings only with permission from everyone in them.

AI agents wrote the code, from written specifications and with my listening and review. They were GPT Astra, GPT 6.1 Sol and, for 2.0, Claude Opus 5.6.

The live plug-ins, Smart Gate and Podcast, are [paused](docs/product-workspaces.md). The [Smart Gate 0.1.0 preview](docs/smart-gate.md) is still available.

## Support

CleanSlate is free, with every feature. If it helps your podcast, you can [pay what you want on Ko-fi](https://ko-fi.com/ayoubab1) or [sponsor it on GitHub](https://github.com/sponsors/Today20092). A star also helps other podcasters find it.

[MIT licence](LICENSE)
