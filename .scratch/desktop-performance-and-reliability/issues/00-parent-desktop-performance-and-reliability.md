# 00: Parent — CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening

**Type:** parent
**Status:** done
**Scope:** CleanSlate Desktop (`rust-app` + `crates/ownership-model`) — audio I/O, analysis/DSP, real-time audition, editing/GUI rendering, project persistence, updater, and runtime reliability.
**Out of scope:** Separate plugin workspaces (`codex/plugin-smart-gate`, `codex/plugin-podcast`), algorithm/quality model redesign, release tagging/signing/publication, and unrelated stylistic migrations outside the concrete defects below.

## Objective

Improve end-to-end performance and eliminate verified reliability and Google Rust Guidelines defects across CleanSlate Desktop while preserving ADR-0006 invariants:

- Native-rate source preservation and source identity validation
- Cancellable background operations with clean failure recovery
- Safe atomic output publication and project compatibility
- Shared effective-envelope parity across preview, audition, and final render
- Zero silent lock-poison recovery on state-mutating publish boundaries

## Architecture & Guidelines Contract

Implementing agents must:

1. Read `AGENTS.md`, `CONTEXT.md`, and `docs/adr/0006-offline-supervised-editable-envelopes.md` before changing domain behavior.
2. Apply the Google Rust Guidelines (`google-rust-guidelines` skill) within CleanSlate's accepted scope:
   - Prefer pattern matching over check-then-`unwrap()` and avoid `unwrap()`/`expect()` on recoverable I/O, CLI, or user/file-driven inputs.
   - Never use `PoisonError::into_inner()` to continue past poisoned multi-field or publish-boundary locks.
   - Wrap OS handles and temp artifacts in RAII guards so panics/unwinds cannot leak resources.
   - Prefer borrowing and `Arc` sharing over cloning recording-length vectors or unbounded histories.
3. Follow TDD for behavioral and reliability fixes: write a failing regression test first where practical, then implement the smallest coherent root-cause fix.
4. Verify each child ticket with focused tests/benchmarks plus `scripts/check.ps1 -Local` (and `scripts/gui-dev.ps1` for GUI tickets) before marking it `Status: done`.
5. Record test results, benchmark deltas, and any remaining limitations under `## Comments` in the child ticket.

## Child Ticket Graph

| # | Ticket | Area | Blocked by | Status |
| --- | --- | --- | --- | --- |
| 01 | [Release LTO/codegen tuning and dev-profile DSP optimization](01-build-profile-and-dev-dsp-optimization.md) | Build & Profile | None | `done` |
| 02 | [Persistent analysis reader, binary waveform cache, and per-user cache storage](02-streaming-analysis-reader-and-binary-waveform-cache.md) | Audio Cache & Waveforms | None | `done` |
| 03 | [Single-pass hashing, deduplicated validation, and streaming decode/render I/O](03-single-pass-hashing-and-streaming-decode-pipeline.md) | Pipeline I/O & Export | 02 | `done` |
| 04 | [Zero-allocation parallel Silero VAD, compiled ownership prediction, and compact temporal optimization](04-fast-parallel-vad-and-ownership-analysis.md) | Analysis & DSP | 02 | `done` |
| 05 | [Cursor-based effective envelope evaluation and parallel per-track render & export](05-cursor-envelope-evaluation-and-parallel-render-export.md) | Envelopes & Render | 03 | `done` |
| 06 | [Lock-free real-time audition, incremental gain mixing, and persistent playback worker I/O](06-lock-free-realtime-audition-and-worker-io.md) | Real-Time Audition | 02, 05 | `done` |
| 07 | [Responsive project transactions, coalesced drags, and bounded undo history](07-responsive-project-transactions-and-bounded-undo.md) | Editing & Persistence | None | `done` |
| 08 | [Zero-I/O UI view(), targeted canvas caching, and idle-aware subscriptions](08-zero-io-ui-view-and-targeted-canvas-caching.md) | GUI & Canvas Rendering | 07 | `done` |
| 09 | [Async native dialogs, non-blocking startup health check, and named workers](09-async-dialogs-and-non-blocking-ui-lifecycle.md) | UI Responsiveness & Workers | None | `done` |
| 10 | [Production panic hardening, NaN guards, and domain edge-case reliability](10-panic-hardening-and-edge-case-reliability.md) | Reliability & Safety | None | `done` |
| 11 | [Updater staging performance, Windows path/handle safety, and atomic cleanup](11-updater-and-storage-atomicity-hardening.md) | Updater & Storage Safety | None | `done` |

## Execution Frontier

- **Wave 1 (unblocked immediately):** `01`, `02`, `07`, `09`, `10`, `11`
- **Wave 2:** `03` (after `02`), `04` (after `02`), `08` (after `07`)
- **Wave 3:** `05` (after `03`)
- **Wave 4:** `06` (after `02`, `05`)

## Parent Acceptance Criteria

- [x] All child tickets `01`–`11` are `Status: done` with recorded verification evidence.
- [x] `scripts/check.ps1 -Local` passes cleanly on the integrated `development` checkout.
- [x] GUI build (`scripts/gui-dev.ps1`) and executable self-check pass cleanly.
- [x] Measurable before/after improvements are recorded for: multi-track analysis wall time, native render/export throughput, waveform cache size/open time, audition underrun/idle behavior, and UI frame responsiveness during dial/gain drags and playback.
- [x] No regressions in ADR-0006 guarantees (source validation, cancellation, safe publication, effective-envelope parity, or project compatibility).

## Comments

- 2026-12-11: Created from full four-domain performance, reliability, and Google Rust Guidelines audit of CleanSlate Desktop.

All eleven child tickets are done; each lists its tests and any difference from its text.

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

- Waveform cache: about 0.90 MB per 10-minute track, was 6.1 MB.
- Audition: no allocation on the device side, and no wakeups while idle.
- Drawing after an unrelated message: 0.07 ms, was about 31 ms. Panning did not get faster, and locked follow was 3 to 4% slower in an unoptimized build.

`scripts/check.ps1 -Local` and `scripts/gui-dev.ps1 -BuildOnly` passed on the merged branch. `--package-self-check` and all nine packaged-updater cases passed.
