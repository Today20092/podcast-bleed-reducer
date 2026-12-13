# 11: Updater staging performance, Windows path/handle safety, and atomic cleanup

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** In-place updates stage significantly faster by validating the installed tree once instead of four times, reliably match Windows parent process paths regardless of drive/folder casing, guarantee Win32 process handle cleanup on unwind, and never leak temp files or mask primary errors on failure.

**Blocked by:** None (can start immediately)

**Status:** done

## Scope & Notes

- **Updater staging performance (`updater/transaction.rs`, `updater/package.rs`)**:
  - Eliminate the 4× redundant full-tree `validate_tree()` SHA-256 passes during `stage()` / `prepare()` by validating the live install tree once under `staging_lock` and passing the validated `PackageManifest` forward.
  - Validate `ancestors(root)` once before iterating manifest entries rather than re-statting every ancestor up to filesystem root on every file.
  - Avoid redundant per-tiny-file `sync_all()` overhead where safe within staged extraction (preserving full verification and durability before swap).
- **Windows path identity & RAII `HANDLE` safety (`updater/transaction.rs`)**:
  - Normalize/canonicalize (or compare via case-insensitive normalized paths / file identity on Windows) in `wait_parent` so drive-letter or directory casing differences (`c:\` vs `C:\`, `\\?\` prefix) do not trigger false `"Update parent identity mismatch"` aborts.
  - Wrap the Win32 `HANDLE` from `OpenProcess` in an RAII `OwnedHandle` struct whose `Drop` calls `CloseHandle`, ensuring unwinds inside the `ready` closure never leak an OS handle.
  - Remove `last.unwrap()` in `rename()` retry loop by returning the final error directly.
- **Atomic write cleanup & error preservation (`updater/transaction.rs`, `package_check.rs`, `audio_io.rs`, `project.rs`)**:
  - Clean up `temporary` (`*.tmp`) on error paths in `updater::transaction::write_json`, and clean up transaction dirs on error in `--update-fixture` mode.
  - In `package_check.rs`, wrap the temporary check directory in an RAII cleanup guard and preserve the primary check `Err` if cleanup also fails.
  - In `audio_io::AtomicOutput::commit`, avoid permanently deleting a pre-existing destination before `fs::rename` succeeds (or restore/keep safe staging semantics on rename failure).
  - On `#[cfg(unix)]`, fsync the parent directory after `fs::rename` in `atomic_save` and `write_json` for crash durability.

## Acceptance criteria

- [x] Updater staging validates the live installation tree at most once per `stage()` + `prepare()` flow and hoists `ancestors(root)` out of the per-file loop.
- [x] Unit/platform tests verify Windows path-casing normalization in parent identity matching and RAII handle drop safety.
- [x] `write_json` removes its `.tmp` file on write/rename error, and `package_check` preserves the primary error even if temp-directory cleanup fails (covered by tests).
- [x] `AtomicOutput::commit` does not lose destination state on failed rename, and Unix atomic saves sync the parent directory.
- [x] `scripts/check.ps1 -Local` passes cleanly.

## Comments

### 2026-12-12: implemented

Done:

- `stage()` validates the live tree once, under `staging_lock`, and passes that manifest to `prepare()`. `prepare()` authenticates the copied helper against the live manifest, so an installation changed during the download is still refused. `apply()` still validates the live tree before the swap.
- `validate_tree` checks the root's ancestors once, then only the components below the root for each file.
- `wait_parent` compares canonical paths and fails closed when a path cannot be resolved. The handle is `std::os::windows::io::OwnedHandle`, which closes on drop.
- `rename()` returns the final attempt's error without `unwrap()`.
- `write_json` uses the shared `storage::atomic_save`, which removes its temporary file on failure. `--update-fixture` removes its transaction directory if staging fails. It keeps the directory once the index refers to it.
- `package_check` runs in a directory guard. A failed check outranks a failed cleanup.
- `AtomicOutput::commit` (now in `src/storage/atomic.rs`) recreates the empty destination folder it removed if the rename fails. A nonempty destination was already refused.
- `atomic_save` syncs the parent directory on Unix. This is best effort: the rename has already published the file, so an error there would wrongly report the old file as current.

Skipped:

- Per-file `sync_all()` in `package::extract` stays. The candidate must be durable before the swap, and validation reads can come from the page cache.

Tests added: `preparation_refuses_an_installation_changed_after_its_only_validation`, `failed_journal_write_leaves_no_temporary_file`, `parent_wait_ignores_path_casing_and_closes_its_handle_on_unwind` (fails when the handle is leaked deliberately), `temporary_dir_is_removed_and_cleanup_never_hides_a_failed_check`, `failed_publish_keeps_the_existing_destination`, `failed_save_removes_its_temporary_file`.

Checks on Windows: `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings` (also with `--all-features`) and `cargo test --locked` pass. `scripts/check.ps1 -Local` was not run, because this work used a private target directory. The Unix-only directory sync was not compiled here. `scripts/test-updater-package.ps1` was not run.

`scripts/test-updater-package.ps1` passed all nine cases on Windows with a throwaway signing key and test builds of this branch (1.1.0 to 1.1.1): success, self-check, gui-crash, gui-timeout, interrupted-swap, mixed, corrupt, locked and permissions.

`scripts/check.ps1 -Local` and `scripts/gui-dev.ps1 -BuildOnly` passed on the merged branch.
