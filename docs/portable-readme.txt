CleanSlate @VERSION@ - @PLATFORM@

Windows 11 x64: extract the entire ZIP to a writable folder and open CleanSlate.exe.
Keep its support DLLs beside the application.
macOS 13 or later on Apple Silicon: open the DMG and drag CleanSlate.app to Applications.
Windows and Linux need an x86-64-v3 processor (AVX2, about 2015 or newer).
Linux x64: allow the AppImage to run as a program in its file properties, then open
it. You can also use chmod +x CleanSlate-*.AppImage and run ./CleanSlate-*.AppImage.
The Linux build targets Ubuntu 24.04 or newer with glibc 2.39 or newer. It requires
a working desktop/audio system. If FUSE is unavailable, run the AppImage with
--appimage-extract-and-run.
No installation, Python, model download or internet connection is required for editing.
Acoustic analysis uses your reference labels and the embedded Silero VAD.

The 1.0 stable workflow supports aligned tracks, speaker examples, automatic gain,
project save/reopen and processed WAV export. Keep original recordings and project
backups. Windows builds are unsigned; macOS builds use ad-hoc signing and are not
notarized. Your operating system may show a security warning.
Formal independent quality comparisons and long-session qualification are not
established. Review each recording by listening before export.
Quiet unlabeled overlap can receive a low ownership estimate. Review and label
wanted speech/overlap or protect it before exporting.

Import aligned recordings, label room tone and each speaker's solo speech,
Analyze, review the gain envelopes, audition, then export to a new folder.
New project starts an empty session; save your current project first.

Use the Timeline waveform icons to show Original, Processed or Both independently
of the audio you audition. Catch up follows playback at the right edge and stays
enabled when you navigate; Shift+C toggles it. Lock follows continuously.
Menu > Settings lets you change appearance and customize keyboard shortcuts.
Meters starts without a binding; you can assign one in Settings. Some older
dialog/editing buttons are not individually remappable. The grouped menu has
aligned rows; Escape or an outside click closes it.
Hover over command buttons for their current bindings. Details beside Ready shows
analysis stage timings. The online usage guide explains editing and export:
https://github.com/Today20092/podcast-bleed-reducer/blob/main/docs/editor-workflow.md

Application source: https://github.com/Today20092/podcast-bleed-reducer
Updates: Menu > Check for updates contacts GitHub only when requested. Stable is
the default; Include prereleases applies to one check. App and updates remain free.
Download and verify stages the COMPLETE Windows ZIP and verifies signed metadata.
Restart and install is a separate choice. Finish/cancel edits and wait for workers;
Save/Discard/Cancel protects close. Only clean portable folders on local fixed NTFS
can install in place. Mixed/modified folders, development builds, removable/network
storage, macOS and Linux use manual download. Extract the matching complete new
package into a NEW folder; leave the old mixed folder and recordings intact.
Missing signatures require manual download. Existing public 1.0.0 needs one manual
replacement with the trusted bootstrap build.
Keep the displayed RECOVERY.txt/helper location before restarting. If interruption
leaves the usual app path absent, run that retained helper with --update-recover
and the displayed transaction directory. Do not delete pending recovery files.
Self-check/startup failure restores the old package; file locks retain actionable
recovery instructions. After success, Remove retained previous version explicitly
ends rollback and cleans verified package files. Failed diagnostics remain for
inspection. Projects, recordings, exports, preferences and caches are preserved.
Application license: LICENSE (MIT). Dependency notices: THIRD-PARTY-NOTICES.txt.
Model and runtime license texts are included in licenses/.
