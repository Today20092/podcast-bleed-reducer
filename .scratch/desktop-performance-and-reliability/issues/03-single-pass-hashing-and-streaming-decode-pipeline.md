# 03: Single-pass hashing, deduplicated validation, and streaming decode/render I/O

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Importing, analyzing, rendering, and exporting multi-hour sessions reads and hashes each audio file only as often as strictly required for source-identity and output-integrity guarantees, eliminates redundant full-file decodes (especially on compressed formats like FLAC/MP3/AAC and multichannel polyphonic WAVs), uses buffered WAV output, and respects cancellation during export validation.

**Blocked by:** 02: Persistent analysis reader, binary waveform cache, and per-user cache storage

**Status:** ready-for-agent

## Scope & Notes

- **Container fingerprint deduplication**: Deduplicate full-file SHA-256 hashing by container path across multichannel/polyphonic WAV sources in `Project::open`, `create_sources`, `add_audio_sources`, `load_source_waveforms_in`, and analysis audio preparation (avoiding 8× reads of a 4 GB poly WAV).
- **Eliminate redundant post-write re-hashing & duplicate validation passes**:
  - In `analysis_audio`, return the already-hashed, `sync_all()`'d `PreparedAnalysisAudio` from staging publication without immediately re-reading and re-hashing the entire `audio.f32` from disk; avoid hashing the source twice in one uninterrupted decode pass where source identity/stamp validation suffices.
  - In `acoustics` / `session_ownership`, avoid re-hashing every `audio.f32` a second and third time when checking cache validity inside a single `analyze_acoustic_with_feedback` call.
  - In `temporal_ownership`, eliminate the 3× redundant `validate_sources_cancellable` calls within a single `optimize` invocation (which also trigger 3× full Symphonia decodes for non-WAV files).
  - In `export` and `supervised_render`, hash rendered/exported bytes inline during write/copy via a streaming `HashingWriter` / `TeeWriter`, and eliminate duplicate `validate_sources_cancellable` and `delivery_plan` passes between `prepare_*` and `publish`.
- **Single-pass decoding, buffered WAV writing & streaming waveform helper**:
  - Remove the discarded-samples first decode pass in `render_source_encoded`; validate finiteness/sample count inline during the single render pass (staging atomically so invalid sources never publish).
  - Wrap `WaveWriter` file handles in `BufWriter` in `audio_io` and `wav_delivery`.
  - Hoist Symphonia decode buffers outside the per-packet loop in `media.rs` (fixing `try_reserve_exact(frames * channels)` for multichannel float64) and avoid per-packet `to_vec()` clones in `audio_io.rs`.
  - Convert `audio_io::waveform` (used by `review.rs`) from full-file `Stem::read` (multi-GB RAM) to streaming `decode_chunks`.
- **Cancellation & structured report serialization**:
  - Switch `export::delivery_plan` from `engine::validate` to `engine::validate_cancellable`, and add cancellation checks in `aiff_frame_count`, `vad` energy loop, and `validate_audio_sources`.
  - Replace fragile string-replacement JSON patching in `engine::run_with_ownership` with structured `serde_json` serialization so unusual stem filenames cannot corrupt `report.json`.

## Acceptance criteria

- [ ] Polyphonic multichannel WAVs are hashed once per unique container path across open, import, waveform load, and analysis prep.
- [ ] Native render decodes each source track once (no discarded pre-pass) and writes through buffered I/O while preserving identical finiteness checks and atomic failure rollback.
- [ ] Export preparation + publication computes output hashes inline, avoids duplicate `delivery_plan` / `validate_sources_cancellable` passes, and honors cancellation during rendered WAV validation (verified by a cancellation test).
- [ ] `audio_io::waveform` streams chunks in O(bins) memory instead of loading the entire stem into RAM.
- [ ] `report.json` generation uses structured serialization; regression test confirms a stem filename containing `"output": {` produces valid JSON.
- [ ] Rendered WAV outputs are bit-identical to the prior implementation on existing test fixtures.
- [ ] `scripts/check.ps1 -Local` passes cleanly.

## Comments
