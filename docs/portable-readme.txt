CleanSlate @VERSION@ - @PLATFORM@

START
Windows 11: extract the whole ZIP into a new folder and open CleanSlate.exe.
Keep all files together. Windows may show a warning because the app is not
signed: choose "More info", then "Run anyway".
macOS 13 or later on Apple silicon: open the DMG and drag CleanSlate.app to
Applications.
Linux x64 (glibc 2.39 or newer): allow the AppImage to run as a program in its file
properties, then open it. Without FUSE, run it with --appimage-extract-and-run.
Windows and Linux need an x86-64-v3 processor (AVX2, about 2015 or newer).
Nothing else to install. It works without an internet connection.

USE
1. Import: pick one audio file for each person. The files must already be in sync.
2. Clean up: the app finds moments of each person and learns the voices.
3. Listen: compare the original with the cleaned sound, and fix a spot if needed.
4. Export: you get one WAV for each person.
Press F1 for the shortcuts. Usage guide:
https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/editor-workflow.md

GOOD TO KNOW
Your recordings are only read, never changed. Keep them: a project holds your
answers and settings, not the audio. Projects are saved by themselves.
Results are estimates. Quiet speech under another voice can be taken for bleed, so
listen to "Removed" before you export.

UPDATE
Download the new version from the page below into a NEW folder. Your recordings and
projects are not in this folder.
https://github.com/Today20092/podcast-bleed-reducer/releases

Application license: LICENSE (MIT). Dependency notices: THIRD-PARTY-NOTICES.txt.
Model and runtime license texts are in licenses/.
