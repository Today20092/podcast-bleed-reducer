# 06: Lock-free real-time audition, incremental gain mixing, and persistent playback worker I/O

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Original / Processed / Removed live audition plays smoothly without audio glitches, startup bursts, seek stalls, or idle CPU wakeups: the audio callback thread never acquires locks or runs per-sample binary searches/128-bit divisions, the playback worker reuses open file handles and pooled block buffers with event-driven wakeup, and all audition control/BEXT/solo edge cases are panic-free.

**Blocked by:** 02: Persistent analysis reader, binary waveform cache, and per-user cache storage; 05: Cursor-based effective envelope evaluation and parallel per-track render & export

**Status:** done

## Scope & Notes

- **Lock-free audio callback (`audition.rs`)**:
  - Replace `RwLock<Settings>::try_write()` and `std::sync::mpsc::sync_channel` on the audio callback thread (`AuditionSource::next`) with atomic scalar controls (`mode`, `solo`, `monitor` bits, `seek`, `loop_start`), a lock-free snapshot swap for `Arc<[GainEnvelope]>` (e.g., triple-buffer or lock-free pointer swap with retirement to the worker), and a lock-free SPSC ring buffer (or equivalent zero-mutex queue) for `blocks` and `retired`.
  - Remove all 16 `.read().unwrap()` / `.write().unwrap()` calls on `Controls::settings`.
- **Stream-start race fix**:
  - Initialize `AuditionSource`'s `mode`, `solo`, and `monitor` from the initial controls snapshot in `prepare_stream` rather than hardcoding `Original` / `0` / `1.0`, eliminating the race that can play 256 samples of full-volume `Original` audio on start.
- **Fast block/cursor gain mixing**:
  - Skip envelope evaluation completely when `self.mode == AuditionMode::Original`.
  - Use the sequential/cursor envelope evaluator from ticket `05` (with incremental time stepping and/or pre-mixed control blocks) inside `AuditionSource` instead of constructing `SourceTimebase` and running per-sample `u128` division + 4× `partition_point` per track.
- **Persistent worker I/O, buffer pooling & event-driven wakeup**:
  - Keep one open file reader per stem in the playback worker (via ticket `02`'s persistent reader), seeking only on generation change, and recycle `PlaybackBlock` sample buffers returned through the retirement channel instead of allocating/dropping per 4096-frame block.
  - Replace the `1 ms` `thread::sleep` busy-poll loop (which stalls up to ~15.6 ms on Windows and wakes forever while idle) with a `Condvar` or `thread::park`/`unpark` signaled on state/seek/retirement changes.
  - Avoid blocking the UI thread in `PlaybackWorker::drop` when tearing down playback during slow disk I/O.
- **Play/Restart startup & reliability fixes (`audition.rs`, `split_take.rs`)**:
  - In `split_take::chain`, check whether the filename matches the split-take suffix pattern before opening and parsing WAV RIFF chunks, eliminating unnecessary disk opens during `SourceStamp::read`.
  - Guard `split_take` `bext` `time_reference` and `data_len` sums with `checked_add` so malformed/crafted WAV headers cannot overflow or panic.
  - Guard solo bitmask shifting (`1u64 << track`) against `track >= 64` overflow, and validate `monitor.is_finite() && (0.0..=1.0).contains(&monitor)` consistently in `LiveAudition`.

## Acceptance criteria

- [x] Regression test verifies starting audition in `Processed` or `Removed` mode with `solo != 0` and `monitor < 1.0` never emits `Original` / unity samples on the initial buffer even under concurrent UI polling.
- [x] `AuditionSource::next()` performs zero mutex/RwLock operations, zero heap allocations, skips envelope evaluation in `Original` mode, and uses cursor-based evaluation in `Processed`/`Removed` modes.
- [x] Playback worker reuses open file handles and recycles `PlaybackBlock` buffers across blocks; idle playback performs zero periodic wakeups.
- [x] Zero `RwLock` `.unwrap()` calls remain in `audition.rs`; unit tests verify `track >= 64` solo handling, non-finite/`>1.0` monitor rejection in `LiveAudition`, and malformed BEXT `time_reference` overflow safety in `split_take.rs`.
- [x] `split_take::chain` does not open non-split WAV files during stamp checks.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

Done. The device thread takes no lock and allocates nothing: settings are atomics, and blocks and envelopes pass through `crossbeam-queue` queues. Six blocks are recycled. Decoder files stay open. An idle worker sleeps until it is woken; before, it polled every millisecond.

- `playback_reclamation` counts 0 allocations, reallocations and frees on the device side during steady play, edits and seeks.
- The ignored tests `native_playback` and `native_restart` passed on a real output device. How it sounds was not judged by ear.
- `split_take` overflow and file-name checks are done and tested.

New dependency: `crossbeam-queue` 0.3.14, for a bounded queue that does not lock.

`scripts/check.ps1 -Local` and `scripts/gui-dev.ps1 -BuildOnly` passed on the merged branch.
