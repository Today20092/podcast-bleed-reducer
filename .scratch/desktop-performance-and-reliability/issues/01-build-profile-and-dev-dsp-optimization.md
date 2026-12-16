# 01: Release LTO/codegen tuning and dev-profile DSP optimization

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Packaged release builds optimize across crate boundaries (thin LTO, reduced codegen units, stripped symbols) so DSP, codec, math, and ownership-model hot paths inline and vectorize properly, and local GUI development builds optimize the remaining audio/ML dependencies (`symphonia`, `rubato`, `nalgebra`, `ndarray`, `linfa`, `cleanslate-ownership-model`) so local profiling and interactive testing reflect realistic performance.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

## Scope & Notes

- Add explicit `[profile.release]` tuning in `Cargo.toml` / `scripts/release.toml` (`lto = "thin"`, `codegen-units = 1` or `4` if CI build-time/RAM budgets require, `strip = "symbols"`, preserving `debug = false`).
- Extend `scripts/gui-dev.toml` dependency `opt-level = 2` overrides to cover `symphonia` (and its format/codec crates), `rubato`, `nalgebra`, `ndarray`, `linfa`, `linfa-logistic`, and `cleanslate-ownership-model`.
- Verify that Windows packaging (`scripts/package.ps1`), macOS/Linux release configs, and `scripts/check.ps1 -Local` continue to build cleanly without exceeding CI resource limits.

## Acceptance criteria

- [ ] Release profile enables thin LTO, tuned `codegen-units`, and symbol stripping without breaking panic/diagnostic contracts or packaging scripts.
- [ ] Dev GUI profile optimizes `symphonia`, `rubato`, `nalgebra`, `ndarray`, `linfa*`, and `cleanslate-ownership-model` at `opt-level = 2`.
- [ ] Before/after release binary size and representative benchmark timing (decode/resample/analysis/render) are recorded in Comments.
- [ ] `scripts/check.ps1 -Local` passes cleanly.

## Comments
