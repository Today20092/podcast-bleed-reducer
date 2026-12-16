# 01: Background pre-computation of fixed analysis audio, acoustic facts, and Silero VAD

**Parent:** [00: Guided Labeling & Progressive Background Analysis](00-parent-guided-background-analysis.md)

**What to build:** As soon as a session's tracks are imported and aligned (or a project with valid sources is opened), CleanSlate automatically prepares the label-independent fixed evidence — 16 kHz analysis copies, `JointFacts`, and `FixedVad` — on a cancellable background worker so the heavy upfront work finishes while the user listens and marks their first examples instead of blocking after they finish labeling.

**Blocked by:** None (can start immediately)

Status: done
Assignee: t3/e9f62d75

## UX & Behavioral Contract

- **Move work into the product**: `16 kHz analysis audio`, `JointFacts`, and `FixedVad` depend only on the source recordings, never on human reference labels. Starting them immediately after source acceptance/open hides cold analysis latency behind normal listening and labeling.
- **Non-blocking & calm**: Pre-computation never blocks waveform navigation, Original playback, or drawing reference labels. Show a quiet, informative stage indicator (e.g., `"Preparing audio for analysis…"` -> `"Detecting speech in background…"` -> ready/hidden) rather than an intrusive modal or error state.
- **Cancellation & superseding**: Changing sources, relinking, closing the project, or opening another project cancels the in-flight pre-computation cleanly without leaking workers or installing stale fixed evidence (guarded by source/generation identity).
- **Warm handoff**: When full analysis runs (manual or automatic in ticket `03`), `EditorAnalysisWorker` reuses the pre-computed `PreparedAnalysisAudio`, `FixedAcoustics`, and `FixedVad` directly without recomputing them.
- **Resource & close safety**: Pre-computation integrates with `worker_lifetime` and safe-close cancellation so closing the app cancels promptly.

## Acceptance criteria

- [x] Importing/opening valid aligned sources automatically triggers background preparation of 16 kHz analysis audio, `JointFacts`, and `FixedVad` without user action.
- [x] Subsequent `EditorAnalysisWorker` analysis on the same unchanged sources reuses the pre-computed fixed evidence (verified via `OwnershipCacheStats` / `AcousticCacheStats` showing zero redundant fixed preparations).
- [x] Source edits, relinks, project switches, and app close cancel in-flight pre-computation cleanly and never install stale evidence (covered by deterministic cancellation/generation tests).
- [x] Original audition and reference-label creation remain fully interactive while pre-computation runs.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

- 2026-12-16: t3/e9f62d75 took over the claim from t3/e2faaae7, whose session is no longer running (no active thread), on the owner's instruction that this ticket is top priority. Ported `884fbf2` from `feat/precompute-fixed-evidence` and that checkout's uncommitted `src/app.rs` edit onto current `main`; the old checkout and branch are unchanged.
- 2026-12-16 results: `scripts/check.ps1 -Local` passed on `9899358`. Trigger and reuse: `opened_sources_prepare_in_background_and_analyze_reuses_them` and `background_preparation_without_labels_warms_analyze_and_cancels_cleanly` (one VAD and one acoustic preparation across prepare and Analyze). Cancellation: `source_changes_and_close_cancel_preparation` and the cancelled run in the second test. Interactivity: preparation runs on the worker thread and does not make the session busy; no hands-on window check was made for this ticket. The ignored timing measurement `measure_analyze_wait_with_background_preparation` was not run.
