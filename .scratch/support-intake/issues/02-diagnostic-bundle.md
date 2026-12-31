# Diagnostic bundle zip with preview

Status: done
Assignee: t3/406caed8
Readiness: ready-for-agent
Type: feature
Blocked by: 01
Spec: [Support intake](../spec.md)

## Goal

Turn the local diagnostic record into one small zip the user can attach to a GitHub issue, after seeing exactly what it contains.

## Scope

- Bundle builder in the diagnostics module producing a zip (no audio, no screenshots, no project files, no raw paths) containing:
  - `manifest.json` or `manifest.txt`: app version/commit, OS/arch, installation type if known, bundle format version, timestamp (UTC), crash signature if a crash is included;
  - environment report reusing/extending the existing version info (version, platform, graphics backend/adapter, window scale, display refresh when available, unavailable fields marked unavailable);
  - `log.txt` (recent redacted log), `breadcrumbs.txt` (or json), `crash.txt` (latest crash, if any), `timings.txt` (recent analysis/export timings from breadcrumbs).
- Text preview of the bundle contents (same redacted text, not opaque binary) available to the UI and CLI.
- A CLI entry point on the engine binary to write a bundle to a chosen path and print the preview (e.g. `--diagnostic-bundle <path>`), so support is possible when the GUI will not start.
- Optionally include the latest crash record; never include more than the last one unless tiny and capped.
- Redaction tests must inspect the zip contents themselves (unzip in test) with the sensitive fixture from ticket 01; assert size caps and that manifest fields match what the issue template asks for.
- Document the bundle fields and how to make one without the app.

## Acceptance

- [x] Building a bundle from a fixture state creates a valid zip with manifest, environment, log, breadcrumbs and crash files, under the size cap.
- [x] Unzipped contents contain no private fixture paths, names or usernames.
- [x] Preview text matches bundle text and is readable before saving.
- [x] CLI writes the bundle and exits with clear success/failure codes; focused tests and `scripts/check.ps1 -Local -Fast` pass.

## Comments

- Implemented `src/support/bundle.rs` (re-exported from `rust_app::support`): `build_bundle`, `DiagnosticBundle` (`files`, `preview`, `zip_bytes`, `write_zip`), `BundleFile`, caps `BUNDLE_FORMAT_VERSION`, `BUNDLE_MAX_BYTES` (512 KiB), `BUNDLE_LOG_MAX_BYTES` (128 KiB). Zip uses the existing `zip` crate (Deflate entries). Entries: `manifest.json` (format version, UTC timestamp, app version/family, commit/tag, OS/arch, installation, crash included/signature, file list), `environment.txt` (moved `version_info`/`version_info_with_graphics` into `support` as the single owner and reused them from `src/app.rs`, plus installation), `log.txt` (tail of current and rotated redacted logs), `breadcrumbs.txt`, newest `crash.txt` only when a crash exists, and `timings.txt` (analysis/export breadcrumbs with durations). When the live breadcrumb ring is empty or only has the startup marker (CLI fallback after restart), the newest crash record's breadcrumb copy supplies breadcrumbs and timings.
- Added CLI `rust-app --diagnostic-bundle <path>` wired in `src/main.rs` before the updater CLI: writes the zip (never overwrites an existing file), prints the same preview to stdout, exits 0 on success, 2 on missing path, 1 on diagnostic/write failure. Installation detection reads `package-manifest.json` next to the executable: `release-package` for `portable-zip`, `built-from-source` for debug builds without a manifest, else `unknown`.
- Tests: `support::tests::diagnostic_bundle_zip_is_redacted_text_with_manifest_fields_and_preview` and `support::bundle::tests::{missing_crash_is_omitted_and_timings_say_none, bundle_caps_large_logs_and_breadcrumbs}` in `src/support/`, plus `tests/support_bundle.rs` (library bundle from disk state and CLI spawn with unzip inspection, preview match, fixture redaction, size cap, exit codes 0/1/2, no overwrite) using the ticket 01 sensitive fixture.
- Updated `docs/support-intake.md` with bundle entries, manifest fields, caps, breadcrumb fallback and CLI exit codes.
- Ran `pwsh -NoProfile -File scripts/check.ps1 -Local -Test bundle` -> 5 passed (3 lib unit tests, 2 integration tests in `tests/support_bundle.rs`).
- Ran `pwsh -NoProfile -File scripts/check.ps1 -Local -Fast` -> fmt check, clippy `--all-targets --all-features -D warnings`, and 351 lib tests passed, 13 ignored.
- Ran `$settings = & ./scripts/local-build-settings.ps1; & ./scripts/resource-guard.ps1 -FilePath cargo -ArgumentList (@('check','--lib','--no-default-features') + $settings.CargoArguments)` -> headless check passed.
- Not run: full `scripts/check.ps1 -Local` (all integration/script checks) and GUI hands-on (the Save bundle UI flow belongs to ticket 04).
