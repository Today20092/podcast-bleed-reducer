# 05: Cursor-based effective envelope evaluation and parallel per-track render & export

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Final native-rate rendering, WAV export delivery, and envelope queries evaluate the shared effective envelope sequentially over constant-gain and fade spans instead of running 128-bit divisions and triple binary searches on every sample, and render/export independent stems in parallel across CPU cores while preserving exact sample parity and safe bit-depth quantization.

**Blocked by:** 03: Single-pass hashing, deduplicated validation, and streaming decode/render I/O

**Status:** ready-for-agent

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

- [ ] New sequential/cursor envelope evaluator is sample-exact against `EffectiveTrackEnvelope::gain_at_time` across S-shaped fades, linear manual edits, protections, and mixed sample rates (including non-dividing rates), verified by property/exhaustive unit tests.
- [ ] `render_source_encoded` uses the sequential/cursor evaluator and achieves measurable throughput improvement on multi-track renders (recorded in Comments).
- [ ] Multi-track render and `SeparateMono` export run in parallel across tracks while preserving cancellation and bit-exact output parity.
- [ ] `EffectiveTrackEnvelope::bounds` performs zero heap allocations per call.
- [ ] Unit tests cover empty envelopes (0-sample inputs) and invalid `bits_per_sample` values without panicking.
- [ ] `scripts/check.ps1 -Local` passes cleanly.

## Comments
