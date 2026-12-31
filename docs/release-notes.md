# CleanSlate 2.1.0

CleanSlate 2.1 makes it easy to tell us when something goes wrong. Report a problem from inside the app, look at everything before you share it, and get a reminder after a crash. Cleaning, projects and exports work as in 2.0.0.

## New

- **Report a problem.** Say what you did and what happened. The app opens a filled-in GitHub form, and you decide whether to post it. Without a browser, copy the report or save it as a file.
- **A diagnostic file you can read first.** It holds the app version, your kind of computer, recent steps and the last error. It never holds audio, and names of people, projects, recordings and folders are taken out before anything is written.
- **A reminder after a crash.** If CleanSlate closes unexpectedly, the next start offers to report it, once for each problem.
- **Automatic error reports, off unless you turn them on.** Choose **Ask me** to approve each report, or **Automatic** to send them at the next start. A report holds the kind of error, where in the app it happened, the app version and the kind of computer. You see the exact text on the same screen. Reports are deleted after 90 days.
- **If the window does not open**, `CleanSlate.exe --diagnostic-bundle report.zip` saves the same file.

[Support diagnostics](https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/support-intake.md) lists every field and where the files are.

## Before you update

- Unzip 2.1.0 into a new folder. Projects from 2.0.0 open as they are.
- Windows 11 only, on a processor with AVX2 (about 2015 or newer). Mac and Linux stay on [1.0.0](https://github.com/Today20092/podcast-bleed-reducer/releases/tag/v1.0.0).
- Coming from 1.0.0? Gain points and protected ranges are gone. Read the [2.0.0 notes](https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/release-notes-2.0.md) first.
- There is no update check, so look here for new versions.

## What was checked

Automated tests passed, and the packaged app checked itself: analysis, saving and opening a project, and export. It did the same in Windows Sandbox, a clean Windows without a network, where its window also opened. In the packaged window we opened the three new screens, filled in a report and turned on automatic reports. We then made the app fail for real. The next start offered to report it, and the automatic report arrived with the line of code that failed. The saved file held no names or folders.

Not done: a listening test (nothing about the sound changed since 2.0.0), a two-hour recording, and a test with a screen reader. If the graphics driver or Windows itself stops the app, the next start still offers a report, but it cannot say where the app failed.

The Windows package is not signed, so Windows may show a warning. Quiet speech under another voice can be taken for bleed: listen to **Removed** before you export.

Earlier versions: [2.0.0](https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/release-notes-2.0.md), [1.0.0 and the unpublished 1.1.0](https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/release-notes-1.md).
