# 02: Persistent analysis reader, binary waveform cache, and per-user cache storage

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Opening, importing, and analyzing multi-hour podcast sessions no longer pays hundreds of thousands of per-block `File::open` syscalls, no longer writes/parses multi-hundred-megabyte JSON waveform caches or retains duplicate waveform copies in memory, accurately preserves `>0 dBFS` float peaks across mipmap levels, and stores waveform and analysis caches in CleanSlate's per-user local storage directory rather than shared `/tmp` on macOS/Linux.

**Blocked by:** None (can start immediately)

**Status:** done

## Scope & Notes

- **Persistent analysis audio reader**: Add a sequential/windowed reader cursor (holding an open `File` / `BufReader<File>` and reusable scratch buffers) on prepared analysis audio (`PreparedAnalysisAudio`) and adopt it in `joint_detector`, `acoustic_transfer`, and `references` (`reference_rms`) so reading 256 ms blocks across a 2-hour 4-track session takes 4 opens instead of ~225,000. Preserve existing range/size bounds and finiteness validation.
- **Compact binary waveform cache**: Replace JSON serialization of `WaveformCache` mipmap peaks with a versioned, checksummed compact binary format (header + raw little-endian `f32` peak pairs), serialize from a borrow (`&WaveformCache`) instead of cloning the whole mipmap, and gracefully rebuild if an older JSON or corrupt cache file is encountered.
- **Waveform memory & streaming fixes**:
  - Stop retaining a duplicate `WaveformCache` copy inside accepted `import_jobs` entries once moved into active session `waveforms`.
  - Track a `refined_up_to` cursor in `WaveformCache::refine_prefix` so streaming import only refines newly completed buckets instead of rescanning `0..complete` every 500 ms.
  - Fix `WaveformCache::from_peaks` fold initializer from `(1.0_f32, -1.0_f32)` to `(f32::INFINITY, f32::NEG_INFINITY)` so `>0 dBFS` floating-point peaks or DC offsets are not clamped in coarse mipmap levels.
- **Per-user cache storage**: Route default waveform cache and analysis audio cache directories through `crate::storage::root()` instead of falling back to `std::env::temp_dir()` (`/tmp` on macOS/Linux), keeping isolated temp dirs for tests.

## Acceptance criteria

- [x] Sequential analysis readers reuse a single open handle and scratch buffer per track across `joint_detector`, `acoustic_transfer`, and `reference_rms`, preserving identical sample values and finiteness error handling.
- [x] Waveform caches persist in a compact versioned binary format without cloning `WaveformCache` on save; corrupt/legacy cache entries safely trigger regeneration.
- [x] Accepted import jobs release their waveform copy so resident waveform memory is not doubled.
- [x] `WaveformCache::refine_prefix` processes only newly completed buckets incrementally.
- [x] Regression test verifies `WaveformCache::from_peaks` preserves peaks exceeding `[-1.0, 1.0]` across all mipmap levels.
- [x] Default waveform and analysis cache paths resolve under `storage::root()` on all platforms (not shared `/tmp`).
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

Done. Analysis reads go through one open reader and one buffer per track. Waveforms are stored as versioned binary `.peaks` files: about 0.90 MB per 10-minute track instead of 6.1 MB of JSON. A damaged or older file is rebuilt. An accepted import job drops its waveform copy.

Old JSON waveform files stay on disk, unused; nothing deletes them.

Tests: `every_level_preserves_peaks_outside_full_scale`, `persisted_cache_reloads_and_invalidates_with_its_source`, `streaming_waveform_preserves_chunk_boundaries_and_only_refines_complete_buckets`.

Synthetic session: 4 tracks, 600 s, 48 kHz PCM24, release builds, old and new run in turn three times on a machine about half busy. Median seconds:

| Step | Before (`5a74e78`) | After |
| --- | --- | --- |
| Analyze, empty cache | 24.16 | 8.91 |
| Analyze, decoded audio cached | 16.26 | 5.04 |
| Final render | 8.00 | 1.44 |
| PCM24 export | 8.11 | 2.20 |
| Waveforms, cached | 0.354 | 0.079 |
| Waveforms, first load | 1.50 | 1.59 (unchanged within noise) |
| Create project | 0.268 | 0.083 |

The four rendered files, the effective envelope key and the temporal evidence key are identical in all runs. Peak working set over the whole session: 154 MB before, 158 MB after.

`scripts/check.ps1 -Local` and `scripts/gui-dev.ps1 -BuildOnly` passed on the merged branch.
