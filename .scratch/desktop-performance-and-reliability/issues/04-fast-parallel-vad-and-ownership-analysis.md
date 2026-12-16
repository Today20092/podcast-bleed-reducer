# 04: Zero-allocation parallel Silero VAD, compiled ownership prediction, and compact temporal optimization

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Running Analyze on multi-track sessions scales across CPU cores instead of running single-threaded, eliminates millions of hot-loop heap allocations during Silero speech detection and logistic ownership inference, and slashes memory spikes during temporal ownership optimization without changing ownership decisions or numerical outputs.

**Blocked by:** 02: Persistent analysis reader, binary waveform cache, and per-user cache storage

**Status:** ready-for-agent

## Scope & Notes

- **Parallel & low-allocation Silero speech detection (`vad.rs`)**:
  - Parallelize per-track Silero inference using bounded `std::thread::scope` (capped to `available_parallelism()`), creating one ONNX `Session` per worker thread rather than per track sequentially.
  - Reuse `audio` (`[1, 576]`), `state` (`[2, 1, 128]`), and constant `sr` (`16_000_i64`) buffers/tensors across frames instead of allocating 6+ heap buffers per 32 ms frame.
  - Replace the O(N × padding) inner scan in `preserve_nearby` with an O(N) forward/backward distance pass.
  - Check `probability.is_finite()` and guard against empty output tensors.
- **Zero-allocation ownership inference & pair qualification (`session_ownership.rs`, `acoustics.rs`, `acoustic_transfer.rs`)**:
  - Compile each track's `OwnershipModel` once via the existing `OwnershipModel::predictor()` instead of calling `model.estimate(&x)` per frame (which allocates a `Vec<usize>` inside `validate()` on every frame).
  - Evaluate per-frame acoustic features via direct indexed lookup into a stack buffer (avoiding `features_at` per-frame `Vec` allocations and O(T²) linear `.find()` scans).
  - Load training slices once per directed pair in `acoustic_transfer::qualify` instead of reading them 4× from disk.
- **Parallel track prep & pair cross-correlation (`prepared_analysis.rs`, `joint_detector.rs`)**:
  - Parallelize independent per-track decode/resample in `prepared_analysis` and per-track filtering + per-pair cross-correlation in `joint_detector` using bounded `std::thread::scope`, preserving deterministic result ordering and cancellation propagation.
- **Compact temporal optimization (`temporal_ownership.rs`)**:
  - Hash `TemporalEvidenceGrid` directly into `Sha256` using little-endian binary bytes instead of allocating a 100–400 MB `serde_json::to_vec` buffer.
  - Merge identical adjacent `TemporalRegion`s during construction, avoid cloning the entire `TemporalEvidenceGrid`, and replace the 225k-entry `BTreeSet<u64>` + binary-search/clone loop in `optimize_project_evidence` with a linear pass.

## Acceptance criteria

- [ ] Silero speech detection runs in parallel across tracks with reused per-frame buffers and produces identical probabilities/noise floors (within floating-point determinism) and honors cancellation.
- [ ] Ownership inference uses `OwnershipModel::predictor()` and indexed feature evaluation with zero per-frame `Vec` allocations, producing identical probabilities and regions on existing fixtures.
- [ ] `TemporalEvidenceGrid` identity hashing uses streaming binary bytes (no JSON serialization buffer), and `optimize_evidence` / `optimize_project_evidence` avoid full-grid clones and dense `BTreeSet` construction.
- [ ] `prepared_analysis` and `joint_detector` parallelize independent track/pair work deterministically with cancellation support.
- [ ] Before/after multi-track Analyze wall-clock time and peak memory are recorded in Comments.
- [ ] `scripts/check.ps1 -Local` passes cleanly.

## Comments
