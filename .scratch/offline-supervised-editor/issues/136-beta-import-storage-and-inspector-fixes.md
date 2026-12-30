# Fix beta broken-link storage errors, batched import, and inspector feedback

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Readiness: ready-for-agent
Type: bug
Blocked by: none

## Scope

Three defects showed up when opening multi-track sessions on the `2.0.0-beta.1` Windows package:

1. **Broken storage junction/link errors:** When a local storage folder (`Work`, `analysis-audio-v1`, or `Projects`) lives behind a dangling junction or symlink whose target drive is disconnected, `fs::create_dir_all` fails with misleading Windows `ERROR_ALREADY_EXISTS` (`os error 183`) instead of naming the broken link and unavailable target.
2. **One-track-at-a-time import and collapsed pending waveforms:**
   - `ImportSession::poll_jobs` accepted each mono recording into `Project` as soon as it finished, turning a multi-track drop into a single-track project mid-import and repeatedly invalidating calibration.
   - During an initial import (`project.is_none()`), wrapping `timeline_content` in `scrollable(...)` collapsed `Length::FillPortion(1)` pending waveform lanes.
   - `refresh_readiness`, `poll_analysis`, export readiness, labeling, alignment, and Analyze only gated on whole-session `loading()`, not active queued imports (`is_busy()`).
3. **Top-right inspector glitches:**
   - `AnalysisSession::reset`, `sources_added`, and `mark_stale` left stale `error` (and `reset` / `sources_added` left stale `timings`) behind.
   - `next_action()` showed `"Run Analyze to apply your saved examples."` beneath non-example storage/analysis failures and did not report active imports.
   - Long unbroken paths in `inspector_header`, `inspector-feedback`, `export.error`, `source_controls`, `calibration_controls`, and `import_dialog` lacked `WordOrGlyph` wrapping and right scrollbar padding, causing right-edge clipping and scrollbar overlap; `preview_state` emitted an empty `Space` while analysis ran.

## Acceptance

- [x] `storage::create_storage_dir` detects dangling link/junction ancestors and returns `ErrorKind::NotFound` naming the link, plain target path (without `\\?\` drive prefix), and reconnect/fix guidance instead of `os error 183`. Used in `new_project_in`, `working_directory`, and `analysis_audio::prepare_fingerprinted_source_in`.
- [x] Unit test verifies a dangling link/junction reports the unavailable target path and not `already exists` / `183`.
- [x] `ImportSession` holds validated `Job::ready` recordings until no inspection, pending files, or queued/active jobs remain, then accepts them together in submission order. Cancelling remaining jobs accepts already-ready tracks immediately; failed jobs keep valid siblings acceptable once the batch settles; `job.waveforms` stays intact if `accept_recording` fails.
- [x] `AnalysisSession::reset`, `sources_added`, and `mark_stale` clear stale `error` (`reset` and `sources_added` clear `timings`); `rejected_examples` stays preserved across `mark_stale` until an analysis accepts them.
- [x] `refresh_readiness`, `poll_analysis`, `export_unblocked`, `export_ready`, labeling (`MarkExample`, `OpenReferenceMenu`, `OpenTimelineMenu`, `save_reference`), `SuppliedAlignment`, and `AnalyzeReferences` wait while `imports.is_busy()`. `sources_accepted` clears import-wait notices; `cancel_pending_imports` clears messages; `RemoveImport` immediately polls to accept ready jobs.
- [x] `workspace_status`, `next_action`, pending row badges, pending-import screen layout (no outer `scrollable` collapsing `FillPortion(1)` lanes), inspector `preview_state` (`Option`), `WordOrGlyph` wrapping and right scrollbar padding (`14.0`) across scrollable inspector/dialog texts, and `docs/gui-development.md` are updated.
- [x] Regression tests pass for broken-link diagnostics, batched import and cancel-to-accept, clearing stale analysis errors, busy-import gating, and storage-error `next_action` guidance.
- [x] Headless offscreen PNG renders of (a) long broken-link storage error in the workspace and (b) 3-track initial pending import are visually inspected with no clipping, scrollbar overlap, or collapsed waveform lanes.
- [x] Focused tests, `scripts/check.ps1 -Local`, and `scripts/gui-dev.ps1 -BuildOnly` pass and are recorded below with source commit and executable SHA-256.

## Comments

2026-12-29 — Verified on Windows (branch `fix/beta2-import-storage-inspector`, based on `origin/main` `c34e697`):

- **Error ordering polish:** Omitted the redundant full hashed path in `storage::create_storage_dir` when a dangling link/junction ancestor is found, and moved `(working folder '...')` after `{e}` in `analysis_session.rs` so the unavailable target drive and recovery instruction appear first in the inspector scroll view.
- **Focused checks (`scripts/check.ps1 -Local -Test <filter>`):** All 10 filters passed (including `storage::paths::tests`: 3 passed, `import_session::tests`: 6 passed / 1 ignored, `analysis_session::tests`: 11 passed, plus all 7 new regression tests confirmed by name). Re-ran `storage::paths::tests` (3 passed) and `beta_error_and_pending_import_screens_render_without_clipping` (1 passed) after error-ordering polish.
- **Visual PNG inspection (`iced_test::Simulator`, `1400×900`, `wgpu`):**
  - `beta-pending-import-wgpu.png`: all 3 pending tracks (`Ready`, `Preparing`, `Queued`) render at full equal height with zero collapse or clipping.
  - `beta-storage-error-wgpu.png`: broken link, disconnected target drive, and recovery instruction sit at the top with clean `WordOrGlyph` wrapping and right scrollbar gutter; `Calibration looks solid` is hidden, `Re-analyze` is highlighted, and `Export WAV files` is disabled. Note: the `(working folder '...')` suffix pushes `"Fix the issue above, then run Analyze to retry."` below the bounded 150px scroll fold, verified separately by `storage_analysis_error_guides_user_to_fix_before_retrying`.
- **Full local suite (`scripts/check.ps1 -Local`):** Passed — all 9 script/action-contract checks, `cargo fmt --all -- --check`, `clippy --all-targets --all-features -- -D warnings`, `check --lib --no-default-features`, `rust-app --all-targets` (469 passed, 0 failed, 21 ignored; receipt `20261229-222745-293b1c22e92043b69d0a2ee02d49711c.log`), and `cleanslate-ownership-model` (1 passed).
- **Desktop build (`scripts/gui-dev.ps1 -BuildOnly`):** Passed in 211.60 s on the working tree above `c34e697`.
  - Executable: `%LOCALAPPDATA%\CleanSlate\BuildCache\debug\rust-app.exe` (68,468,736 bytes)
  - SHA-256: `71BDC3466C7A97C95BA0C5562E537B14E4359127760D145EB735B0AC50E226B2`
  - Shared `BuildCache` retained (39.94 GB).
- **Skipped / not run:** Live audio playback/listening check and physical unplugging of an external SSD; dangling-link handling was tested with a real NTFS junction pointing at a removed directory, and UI layout was verified via headless `wgpu` renders.
