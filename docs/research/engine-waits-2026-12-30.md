# Waiting for a mix in CleanSlate 2.0

Measured on 30 December 2026 with three mono microphones from one ten-minute recording at 48 kHz. This comparison covers the December engine changes within 2.0.

On a Windows 11 desktop with a Ryzen 9 3950X, the median wait for a first mix fell from 5.71 to 1.78 seconds. Reopening the project took 1.33 seconds, down from 4.69. Each correction took about 0.36 seconds, down from 0.96. The ranges for export, sound changes and level matching overlap, so there was no clear change for those waits.

The [test](../../src/app/engine/speed.rs) polls every 50 ms like the Blood window. Each run imports into a new temporary workspace, corrects the same example twice, adjusts the sound, switches level matching, exports and reopens the saved project. Time to first mix includes loading the tracks. Times exclude the file picker, drawing and sound hardware.

All runs matched the reference digests for examples, ownership, timing evidence, gain envelopes and levels at each checkpoint. Each exported WAV matched byte for byte. This covers one session. It cannot establish accuracy on other voices or listening quality.

## Measurements

Milliseconds, with one warm-up per build discarded. Five alternating pairs in run order. Other desktop activity varied, including a window build during one reference run. The resource guard serialized Rust builds and benchmark processes. The medians include the slower runs.

| Wait | Engine | Runs | Median | Range |
| --- | --- | --- | ---: | ---: |
| Load tracks | Before | 863.7, 1141.2, 865.4, 863.8, 863.1 | 863.8 | 863.1–1141.2 |
| Load tracks | After | 260.6, 312.6, 260.4, 260.2, 259.2 | 260.4 | 259.2–312.6 |
| Import to first mix | Before | 5447.6, 7692.0, 6808.8, 5705.5, 5650.4 | 5705.5 | 5447.6–7692.0 |
| Import to first mix | After | 2084.3, 1982.5, 1675.6, 1776.6, 1677.4 | 1776.6 | 1675.6–2084.3 |
| First correction | Before | 912.7, 967.1, 964.3, 964.5, 964.9 | 964.5 | 912.7–967.1 |
| First correction | After | 414.7, 362.4, 309.8, 412.4, 361.3 | 362.4 | 309.8–414.7 |
| Next correction | Before | 910.9, 963.2, 1014.1, 962.7, 964.3 | 963.2 | 910.9–1014.1 |
| Next correction | After | 410.4, 360.8, 358.9, 409.4, 358.4 | 360.8 | 358.4–410.4 |
| Reopen project | Before | 3982.8, 5849.3, 6001.6, 4694.1, 4590.9 | 4694.1 | 3982.8–6001.6 |
| Reopen project | After | 1426.4, 1322.5, 1329.1, 1376.4, 1276.9 | 1329.1 | 1276.9–1426.4 |
| Export | Before | 1264.0, 1871.1, 1571.0, 1418.4, 2175.1 | 1571.0 | 1264.0–2175.1 |
| Export | After | 1571.5, 1520.3, 1519.2, 1569.7, 1368.1 | 1520.3 | 1368.1–1571.5 |
| Sound change | Before | 52.2, 52.7, 52.9, 52.2, 52.7 | 52.7 | 52.2–52.9 |
| Sound change | After | 54.7, 53.3, 53.2, 52.3, 52.1 | 53.2 | 52.1–54.7 |
| Level matching | Before | 51.7, 52.5, 52.4, 53.1, 52.7 | 52.5 | 51.7–53.1 |
| Level matching | After | 53.8, 52.4, 52.8, 52.2, 52.1 | 52.4 | 52.1–53.8 |

## Reproducing the comparison

Use the same test file from `f5fd140d` in both trees. The reference is `b8f4621e` and the candidate includes changes through `f5fd140d`. The build guard recorded `ceb09adf` before queueing the candidate. Compilation started after the later commits and the binary includes the test added in `f5fd140d`. These measurements preceded the final interface and recovery fixes.

Follow the [benchmark protocol](../../VERIFICATION.md#benchmark-protocol). Build both library test executables with the same locked release profile and `profile.release.package.iced_core.debug-assertions=true`. Set `CLEANSLATE_SPEED_FILES` to semicolon-separated recording paths in the same order. Run each executable through the resource guard with `--ignored --exact app::engine::speed::time_every_wait --nocapture`. Compare the full `results` field on every run before interpreting the `ms` field.

| Test binary | SHA-256 |
| --- | --- |
| Before | `BD99A87EFB843D0AF0C702AA5B9C6B7D4EB01EEA4647D8F567FDCBEBCD9B97AD` |
| After | `4F7F8FC122E002CA1DE3DC5B3369DECD12223DE300DCE450C4A485B0D5FFA788` |
