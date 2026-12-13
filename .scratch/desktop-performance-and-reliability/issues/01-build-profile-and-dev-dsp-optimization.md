# 01: Release LTO/codegen tuning and dev-profile DSP optimization

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Packaged release builds optimize across crate boundaries (thin LTO, reduced codegen units, stripped symbols) so DSP, codec, math, and ownership-model hot paths inline and vectorize properly, and local GUI development builds optimize the remaining audio/ML dependencies (`symphonia`, `rubato`, `nalgebra`, `ndarray`, `linfa`, `cleanslate-ownership-model`) so local profiling and interactive testing reflect realistic performance.

**Blocked by:** None (can start immediately)

**Status:** done

## Scope & Notes

- Add explicit `[profile.release]` tuning in `Cargo.toml` / `scripts/release.toml` (`lto = "thin"`, `codegen-units = 1` or `4` if CI build-time/RAM budgets require, `strip = "symbols"`, preserving `debug = false`).
- Extend `scripts/gui-dev.toml` dependency `opt-level = 2` overrides to cover `symphonia` (and its format/codec crates), `rubato`, `nalgebra`, `ndarray`, `linfa`, `linfa-logistic`, and `cleanslate-ownership-model`.
- Verify that Windows packaging (`scripts/package.ps1`), macOS/Linux release configs, and `scripts/check.ps1 -Local` continue to build cleanly without exceeding CI resource limits.

## Acceptance criteria

- [x] Release profile enables thin LTO, tuned `codegen-units`, and symbol stripping without breaking panic/diagnostic contracts or packaging scripts.
- [x] Dev GUI profile optimizes `symphonia`, `rubato`, `nalgebra`, `ndarray`, `linfa*`, and `cleanslate-ownership-model` at `opt-level = 2`.
- [x] Before/after release binary size and representative benchmark timing (decode/resample/analysis/render) are recorded in Comments.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

Done. The profile is in `Cargo.toml`, so every release build uses it, not only packaging: thin LTO, one codegen unit, stripped symbols, no debug info. `scripts/gui-dev.toml` optimizes the decoder, resampler and matrix crates and the ownership model.

- `rust-app.exe` went from 44,535,296 to 43,740,160 bytes.
- Panic messages keep their file and line. Function names in a Linux or macOS backtrace are gone, which is what stripping means.
- The native packages were not built here; the packaging workflow is a separate, owner-started step.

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
