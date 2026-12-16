# 11: Updater staging performance, Windows path/handle safety, and atomic cleanup

**Parent:** [00: CleanSlate Desktop Performance, Reliability & Google Rust Guidelines Hardening](00-parent-desktop-performance-and-reliability.md)

**What to build:** In-place updates stage significantly faster by validating the installed tree once instead of four times, reliably match Windows parent process paths regardless of drive/folder casing, guarantee Win32 process handle cleanup on unwind, and never leak temp files or mask primary errors on failure.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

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

- [ ] Updater staging validates the live installation tree at most once per `stage()` + `prepare()` flow and hoists `ancestors(root)` out of the per-file loop.
- [ ] Unit/platform tests verify Windows path-casing normalization in parent identity matching and RAII handle drop safety.
- [ ] `write_json` removes its `.tmp` file on write/rename error, and `package_check` preserves the primary error even if temp-directory cleanup fails (covered by tests).
- [ ] `AtomicOutput::commit` does not lose destination state on failed rename, and Unix atomic saves sync the parent directory.
- [ ] `scripts/check.ps1 -Local` passes cleanly.

## Comments
