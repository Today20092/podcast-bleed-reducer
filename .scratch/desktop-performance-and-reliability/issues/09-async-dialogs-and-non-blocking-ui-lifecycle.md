# 09: Async native dialogs, non-blocking startup health check, and named workers

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** Opening file/folder/confirmation dialogs, saving appearance/shortcut/preset preferences, and running the post-update startup health check never freeze the Iced UI thread; background workers carry descriptive OS thread names for diagnostics, and safe-close cannot be permanently wedged by a stalled external opener or network read.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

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

- [ ] No synchronous `rfd::FileDialog` or `rfd::MessageDialog` calls remain inside `CleanSlateApp::update()` (with guard state preventing duplicate concurrent dialogs).
- [ ] `Message::UpdateHealth` runs `health_acknowledge()` asynchronously off the UI thread and preserves exit-on-failure behavior.
- [ ] All background worker threads spawned via `worker_lifetime` have descriptive names.
- [ ] Safe-close is not blocked indefinitely by external link openers or cancelled updater downloads (covered by deterministic tests).
- [ ] `scripts/check.ps1 -Local` and `scripts/gui-dev.ps1` build pass cleanly.

## Comments
