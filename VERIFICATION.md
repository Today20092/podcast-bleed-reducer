# Verification

Pick checks by what the change can break. Run every row that matches, plus the ticket's own acceptance checks. This page owns that choice, the synthetic session, the listening check and the benchmark protocol. [GUI development](docs/gui-development.md) owns the GUI commands and [Releases](docs/releasing.md) owns the package checks.

## Which checks to run

| Change | While working | Before the PR |
| --- | --- | --- |
| Docs | Check every changed link and anchor. Check changed commands as described in [Commands in docs](#commands-in-docs). | `git diff --check`. CI skips the platform matrix when nothing else changed. |
| Desktop Rust | Focused tests below | `pwsh -NoProfile -File scripts/check.ps1 -Local` |
| Desktop GUI | Focused tests and the affected [hands-on](#hands-on-checks) rows | The same, plus what you saw in the window. CI uploads [screenshots](docs/gui-development.md#screenshots-from-ci) of the main screens. |
| Detector, gain, playback or export | Focused tests | The same, plus a [listening check](#listening-check) |
| `scripts/` or workflows | The matching `scripts/test-*.ps1` | `scripts/check.ps1 -Local` |

`check.ps1 -Local` runs the script fixtures, formatting, strict Clippy and all tests that are not ignored. GitHub runs the same checks without `-Local` on Windows x64, Linux x64 and macOS Apple Silicon.

### Commands in docs

Documenting a command does not authorize running it. Run a changed command only when it is read-only, or when it writes only to disposable files you created for the check.

Never run a command as a docs check if it deletes or overwrites other work, changes Git history or remote branches, merges, tags, pushes, dispatches a workflow, or creates or publishes a release. Compare its names, options and paths with the script, workflow or official reference, and report it as not run. Placeholders such as `VERSION` do not make it safe to try.

### Focused tests

For one test or module, use `scripts/check.ps1 -Local -Test <name>`, which fails when nothing matches. To run whole test files, run this from the repository root in PowerShell 7:

```powershell
$settings = & ./scripts/local-build-settings.ps1
& ./scripts/resource-guard.ps1 -FilePath cargo -ArgumentList (
    @('test') + $settings.CargoArguments + @('--test', 'export', '--test', 'project'))
```

The wrapper refuses to start while another compiler or another worktree's check runs on this computer. Wait for it to finish, then run the command again. It prints only the last 60 lines; the `.log` file beside the receipt path it prints has the rest. When you filter by test name, read the count: Cargo reports success when a filter matches nothing.

## Desktop verification map

The tests build their own audio in the temporary folder. They need no private recording.

| Behavior | Automated evidence | Expected result |
| --- | --- | --- |
| Import and source identity | `--test import_audio`, with [import fixtures](tests/fixtures/import/README.md) | Supported formats keep their native rate and length. Unsupported files are refused with a reason. |
| Source relinking | `--test project` (`reordering_and_identical_relink_…`, `changed_audio_keeps_decisions_dormant_…`), `--test prepared_analysis` (`ordered_relinked_and_modified_…`) | Identical audio keeps its labels. Changed audio needs an explicit rebind and a new analysis. |
| Save and reopen | `--test project` (`saved_project_retains_…`, `named_save_is_independent_…`, `failed_atomic_replace_…`, `manual_gain_edits_from_older_releases_…`) | Labels and settings return. A failed save leaves the old file intact. Old manual gain records are backed up before an overwrite. |
| Cancellation | `--test editor_workflow` (`timed_public_job_cancellation_…`), `--test prepared_analysis` (`cancellation_preserves_…`), `--test export` (`blocks_stale_render_and_cancellation_…`) | The previous completed analysis stays. No partial output appears. |
| Gain envelopes | `--test effective_envelopes` | Speech stays at unity, bounds are exact, cancelled and changed-source jobs install nothing. |
| Export | `--test export`, `--test export_settings`, `--test native_delivery`, `--test multichannel_delivery` | Originals keep their hashes, existing files are never replaced, and changed sources block publication. |
| Audition matches export | `--test supervised_delivery`, `--test native_playback` | Both use the same envelope. Removed equals Original minus Processed, apart from the level-matching gain. |
| Track level matching | `--test speech_level`, `scripts/check.ps1 -Local -Test speech_level` | A 997 Hz full-scale tone reads -3.01 LUFS. Exported speech is within 0.5 LU across tracks, bleed does not count, and no peak passes -1 dBTP. |
| Any order of edits in the Blood interface | `scripts/check.ps1 -Local -Test sequences` ([source](src/app/engine/tests/sequences.rs)) | Undo, redo and reopening show exactly the examples and sound settings the owner had. The result on screen is the one a fresh start gives. A failure prints the shortest sequence and a replay command. |
| Whole offline path | `--test package` | The built executable analyzes, saves, reopens, renders and cancels on generated audio. |

## Synthetic session

Use this when a check needs a window or speakers. It makes two aligned 60-second microphones with bleed, from pink noise. FFmpeg is needed only to generate them.

```powershell
$out = Join-Path $env:TEMP 'cleanslate-synthetic'
New-Item -ItemType Directory -Force $out | Out-Null
$graph = "[0]volume='lt(mod(t,10),4)':eval=frame,asplit[a][a2];" +
    "[1]volume='between(mod(t,10),5,9)':eval=frame,asplit[b][b2];" +
    "[a][b2]amix=inputs=2:weights='1 0.15':normalize=0[x];" +
    "[b][a2]amix=inputs=2:weights='1 0.15':normalize=0[y]"
ffmpeg -v error -y -f lavfi -i 'anoisesrc=c=pink:r=48000:d=60:seed=1:a=0.3' `
    -f lavfi -i 'anoisesrc=c=pink:r=48000:d=60:seed=2:a=0.3' -filter_complex $graph `
    -map '[x]' -c:a pcm_s24le "$out/speaker-1.wav" -map '[y]' -c:a pcm_s24le "$out/speaker-2.wav"
Get-FileHash "$out/*.wav" | Format-List Hash, Path
```

In every 10 seconds, speaker 1 is active from 0 to 4, speaker 2 from 5 to 9, and the rest is quiet. Label 0.25–3.75 as speaker 1, 5.25–8.75 as speaker 2, and 4.25–4.75 as room tone with nobody selected.

Build, then launch with separate application data so your own projects, settings and caches stay out of the test:

```powershell
pwsh -NoProfile -File scripts/gui-dev.ps1 -BuildOnly
$exe = Join-Path (& ./scripts/local-build-settings.ps1).TargetDir 'debug/rust-app.exe'
$appData = $env:LOCALAPPDATA
try {
    $env:LOCALAPPDATA = Join-Path $out 'appdata'
    New-Item -ItemType Directory -Force $env:LOCALAPPDATA | Out-Null
    Start-Process $exe
} finally { $env:LOCALAPPDATA = $appData }
```

## Hands-on checks

Run the rows your change affects. Record what you saw, the source commit and the executable hash in the ticket or PR.

| Check | Do this | Expect |
| --- | --- | --- |
| Analyze | Import both files, turn on **Tracks are synchronized**, add the three labels, Analyze | Each track drops while the other speaker is active |
| Save and reopen | Change Attenuation, mute a track, Save project to `$out`, close, reopen | Labels, the dial and the mute return |
| Relink | Close the app, move `speaker-1.wav` to another folder, reopen the project, relink it | Labels stay. Export is blocked until the source is found. |
| Changed source | As above, but relink to a same-length file made with another `seed` | Old decisions stay out of use until you choose **Accept source changes** |
| Cancel | Start Analyze, then cancel. Start an export, then cancel. | Controls return, the last completed result stays, no partial export folder remains |
| Export | Export to a new folder, then compare source hashes with the first run | New WAV files open in another player. Source hashes are unchanged. |
| Window | Narrow and wide sizes, light and dark, keyboard only | No clipped control. Focus is visible. |

## Listening check

Synthetic noise proves timing and file safety. It cannot show whether speech sounds right.

1. Use a recording you may use. Keep it, its name and its path out of commits, PRs and public issues.
2. At the same position, compare Original, Processed and Removed. Cover quiet wanted speech, short interjections, overlap, fades and room tone.
3. In Removed, listen for wanted words. In Processed, listen for remaining bleed and audible gain steps.
4. Record the output device and rate, the listening mode, time ranges, settings and who listened.

An agent that cannot hear reports listening as not done and leaves it to the owner. Waveforms and test results do not replace it.

## Benchmark protocol

Use this before claiming a speed, memory or quality change.

1. Write the question, the workload and the pass condition before measuring.
2. Choose the narrowest tool: an ignored benchmark for a component (`rg '#\[ignore' src tests`), or [profile-gui.ps1](docs/gui-development.md#opt-in-editor-performance-observations) for the editor window.
3. Build baseline and candidate with the same toolchain, profile, flags and input. Keep both executables and their hashes. The shared cache holds only the latest build.
4. Close other builds and heavy work. Keep the power mode, window size, zoom and audio device the same.
5. Separate cold runs, which prepare caches, from warm runs. Discard one warm-up, then take at least five runs of each build, alternating them.
6. Report every run with the median and the spread, the commits, hardware, input length, rate and track count. If the ranges overlap, report no measurable change.

For detector quality, use the [evaluation tools](docs/release-evaluation.md). Commit `6a60cc2` is the frozen detector baseline when a ticket asks for that comparison. Never modify its checkout. Choose the labels you score before you see results, and keep them separate from the labels used for training or tuning.

## What these checks cannot show

- Ignored tests did not run. They need a private recording, an audio device, a frozen baseline, or they record a known quiet-overlap gap. Report them as skipped.
- Passing tests do not establish sound quality, accuracy on unseen recordings, or latency on real hardware.
- Development builds are not release packages, and their timings do not describe a release.
- CI runs on Mac and Linux without a desktop or speakers. It does not qualify those platforms for hands-on use.
- Two hours or eight tracks need a capacity run. A 60-second session says nothing about them.
