# 09: Async native dialogs, non-blocking startup health check, and named workers

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Opening file/folder/confirmation dialogs, saving appearance/shortcut/preset preferences, and running the post-update startup health check never freeze the Iced UI thread; background workers carry descriptive OS thread names for diagnostics, and safe-close cannot be permanently wedged by a stalled external opener or network read.

**Blocked by:** None (can start immediately)

**Status:** done

## Scope & Notes

- **Async native dialogs & off-thread preference saves (`app.rs`, `app/project_files.rs`, `app/presets.rs`)**:
  - Replace synchronous `rfd::FileDialog` / `rfd::MessageDialog` calls inside `CleanSlateApp::update()` (`import_stems`, `open_project`, `NewProject`, `Relink`, `ExportDestination`, `save_project`, preset confirmation) with `rfd::AsyncFileDialog` / `rfd::AsyncMessageDialog` via `Task::perform`, preventing re-entrant duplicate dialogs while one is open.
  - Offload synchronous `appearance::save*`, `persist_shortcuts`, and preset file saves (`atomic_save` + `sync_all`) from the UI thread while surfacing any I/O errors through the existing UI error banners.
- **Non-blocking updater startup health check (`app.rs`, `updater/transaction.rs`)**:
  - Run `updater::health_acknowledge()` (which performs full-tree SHA-256 validation and a up-to-5 s TCP connect) via `Task::perform` on a background thread instead of synchronously in `Message::UpdateHealth`, exiting cleanly on `Err` as before.
- **Worker naming & safe-close resilience (`worker_lifetime.rs`, `app.rs`, `updater.rs`)**:
  - Add thread naming support to `worker_lifetime::spawn` / `spawn_untracked` (e.g., `"cleanslate-analysis"`, `"cleanslate-export"`, `"cleanslate-import"`, `"cleanslate-audition"`, `"cleanslate-updater"`).
  - Ensure `open_app_link` (spawning OS URL/file openers) does not hold the `ACTIVE` safe-close gate indefinitely if the OS helper process lingers, and bound/interrupt network download reads on cancellation so safe-close drains promptly.

## Acceptance criteria

- [x] No synchronous `rfd::FileDialog` or `rfd::MessageDialog` calls remain inside `CleanSlateApp::update()` (with guard state preventing duplicate concurrent dialogs).
- [x] `Message::UpdateHealth` runs `health_acknowledge()` asynchronously off the UI thread and preserves exit-on-failure behavior.
- [x] All background worker threads spawned via `worker_lifetime` have descriptive names.
- [x] Safe-close is not blocked indefinitely by external link openers or cancelled updater downloads (covered by deterministic tests).
- [x] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` build pass cleanly.

## Comments

Done on `perf/desktop-performance-reliability-1`, except the updater download cancellation, which belongs to the `src/updater*` work. The safe-close box stays open until that lands.

- Every `rfd` call in the app is now async. `CleanSlateApp::open_dialog` starts the dialog on the main thread with the window as its parent, and the answer comes back as `Message::DialogClosed(Option<DialogAnswer>)`. `dialog_open` allows one native dialog at a time, and safe close refuses while one is open.
- Closing checks again for running work after the Save/Discard/Cancel answer, because the app keeps running while the question is shown. "Save" on a project without a file asks for one and then closes.
- Preference changes are written by `PreferenceSaves`: one worker at a time, in order, because every change rewrites the same file. Preset files are saved on a worker too, and the preset dialog's actions are disabled until it finishes. Errors appear in the same places as before. Safe close waits for pending saves.
- The startup health check runs on a worker. A failed check, or a check that could not run, still exits.
- `worker_lifetime::spawn` and `spawn_untracked` take a thread name. Link openers use `spawn_untracked`, so a lingering browser helper does not block close.

Behaviour change: cancelling the export folder dialog keeps the folder chosen before. It used to clear it.

Still on the window thread: saving the project file itself (Save, Save As) and loading `sound-presets.json` when the preset dialog opens. The ticket does not list them.

Tests: `one_native_dialog_opens_at_a_time_and_cancel_changes_nothing`, `a_failed_startup_health_check_still_exits`, the link-opener and thread-name checks in `worker_lifetime`, and the existing preference, preset and support-intro tests, adapted to wait for the background save. The native dialogs themselves have no automated test. Checked by hand on Windows with temporary app data: the import dialog disables the window behind it, that window keeps responding, cancel enables it again, and the app closes with exit code 0. The other dialogs, macOS and Linux were not tried.

Found while closing the real app: the plain Windows dialog shows and returns Yes and No, not the custom labels, so the app ignored every answer and the window could not be closed with a project open. This was already so on `main`. `save_before_close` now accepts both forms. Cancel, No and Yes were each checked in the real app.

Cancelling an updater download is done and tested with the updater work.

`scripts/check.ps1 -Local` and `scripts/gui-dev.ps1 -BuildOnly` passed on the merged branch.
