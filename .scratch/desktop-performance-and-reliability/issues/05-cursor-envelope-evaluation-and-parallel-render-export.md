# 05: Cursor-based effective envelope evaluation and parallel per-track render & export

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Final native-rate rendering, WAV export delivery, and envelope queries evaluate the shared effective envelope sequentially over constant-gain and fade spans instead of running 128-bit divisions and triple binary searches on every sample, and render/export independent stems in parallel across CPU cores while preserving exact sample parity and safe bit-depth quantization.

**Blocked by:** 03: Single-pass hashing, deduplicated validation, and streaming decode/render I/O

**Status:** done

## Scope & Notes

- **Shared sequential/cursor effective-envelope evaluator (`effective_envelope.rs`, `timebase.rs`, `engine.rs`)**:
  - Add a stateful cursor/span evaluator on `EffectiveTrackEnvelope` (and `GainEnvelope`) that advances across `automatic.segments`, `protections`, and `manual` edits monotonically without per-sample binary searches.
  - On constant-gain spans (the majority of any podcast), apply gain via a tight auto-vectorizable slice multiply (`for s in chunk { *s *= gain; }`).
  - For exact-integer tick rates (e.g., 44.1 / 48 / 96 kHz where `TICKS_PER_SECOND % sample_rate == 0`), step time by addition instead of per-sample `u128` division, falling back to exact `SourceTimebase::time_at_frame` otherwise.
  - Remove the per-column `Vec<f32>` allocation in `EffectiveTrackEnvelope::bounds` by tracking `(min, max)` on the stack.
- **Parallel per-track render & export (`supervised_render.rs`, `engine.rs`, `export.rs`)**:
  - Parallelize independent per-track native WAV rendering and `SeparateMono` WAV delivery/TPDF dithering using bounded `std::thread::scope`, preserving deterministic track ordering, cancellation, and atomic output publication.
- **Edge-case safety**:
  - Guard `GainEnvelope::gain_at` and `EffectiveTrackEnvelope` against empty point/segment lists (returning unity `1.0` consistently with `gain_at_sequential`).
  - Validate `bits_per_sample` range (`1..=32`) in `wav_delivery::Quantizer` / `encode_delivery` to prevent shift-overflow panics.

## Acceptance criteria

- [x] New sequential/cursor envelope evaluator is sample-exact against `EffectiveTrackEnvelope::gain_at_time` across S-shaped fades, linear manual edits, protections, and mixed sample rates (including non-dividing rates), verified by property/exhaustive unit tests.
- [x] `render_source_encoded` uses the sequential/cursor evaluator and achieves measurable throughput improvement on multi-track renders (recorded in Comments).
- [x] Multi-track render and `SeparateMono` export run in parallel across tracks while preserving cancellation and bit-exact output parity.
- [x] `EffectiveTrackEnvelope::bounds` performs zero heap allocations per call.
- [x] Unit tests cover empty envelopes (0-sample inputs) and invalid `bits_per_sample` values without panicking.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

Done. `GainCursor` walks an envelope in order and applies constant spans without evaluating each sample. Tracks render and export in parallel. `bounds` does not allocate.

Tests compare the cursor with `gain_at_time` for every sample across fades, manual edits, protections and rates that do not divide evenly (7,919 and 44,099 Hz). Empty envelopes and invalid bit depths have tests.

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
