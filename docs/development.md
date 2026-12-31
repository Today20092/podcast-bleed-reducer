# Build and develop CleanSlate

This guide covers source builds and development checks. For the editor workflow, see [the usage guide](editor-workflow.md). For detection, see [ownership and bleed](ownership-explained.md).

New contributors should start with [contributing](../CONTRIBUTING.md) for proposing work, claiming tickets and opening a pull request. The [public roadmap](../ROADMAP.md) explains current priorities and future possibilities.

## Build from source

Start work on a scoped branch from current `main`, the only long-lived desktop branch. Read [repository instructions](../AGENTS.md), the [branch and build workflow](branch-workflow.md), and the [active implementation tracker](../.scratch/offline-supervised-migration/implementation.md) before choosing work. `main` can be ahead of the published packages; release tags identify those.

The Rust package uses edition 2024 and pins Rust 1.101.0 in `rust-toolchain.toml`. Install the Windows MSVC build prerequisites. For ordinary local iteration, use `pwsh -NoProfile -File scripts/gui-dev.ps1 -BuildOnly` and `pwsh -NoProfile -File scripts/check.ps1 -Local`; these share one application-data build cache and profile across worktrees. For an intentional release-profile source build, run:

```powershell
cargo build --release --locked
./target/release/rust-app.exe
```

Analysis is acoustic-only; Nemotron and its native runtime have been removed. For repeated GUI changes, use the dedicated [GUI development guide](gui-development.md) and its build-and-launch script. That workflow preserves the saved source project by opening a separate development copy. Its default test recording is local development material and is not supplied by these instructions.

## Checks

Pull requests run the same checks as release tags on Windows x64, Linux x64 and
macOS Apple Silicon. Run `./scripts/check.ps1` with PowerShell 7
for hosted checks, or `./scripts/check.ps1 -Local` for local iteration with the shared cache/profile. It also checks packaging scripts and
workflow invariants. PR jobs have read-only permissions and do not build release
packages or save caches. `ci-ok` is the one required check.

For compact release-run diagnostics and artifact readiness, see
[Release status](release-status.md).

### Local check modes

On Windows, use the smallest mode that answers your question:

| Command | Runs |
| --- | --- |
| `./scripts/check.ps1 -Local -Fast` | Formatting, strict Clippy on all targets, and the unit tests of the app and ownership model |
| `./scripts/check.ps1 -Local -Test <filter>` | Unit, integration and ownership-model tests whose name contains the filter |
| `./scripts/check.ps1 -Local` | Everything that hosted checks run |

All three use the guarded shared cache and the pinned toolchain. `-Fast` skips the
integration tests, the headless build and the script checks. Run `-Local` before
you hand off a change. `-Test` fails if no test runs, so a misspelled filter or one
that matches only ignored tests is not a pass. The filter is one test name or
module path, for example `import_session::tests`; it does not match file names. To avoid linking
every test binary, `-Test` builds an integration test file only if its source contains
the last part of the filter.

Single runs on a Ryzen 9 3950X with a warm cache, each after a one-line change to a
library file unless noted (2026-12-13, other builds sometimes active):

| Mode | Time |
| --- | --- |
| `-Fast` | 82 s (24 s with no change) |
| `-Test`, unit test | 23 s |
| `-Test`, integration test | 88 s |
| `-Local` | 354 s (after building the library once more) |

Treat these as a rough guide, not a limit. Linking takes most of the time, not running
tests. That is why `-Test` limits the targets it builds, and why a different test runner
such as `cargo-nextest` would not help much here. The resource guard also waits for every
process that Cargo started. A leftover linker helper has added about 15 minutes to some
runs; the receipt's `.diagnostics.log` names its process ID.

### Headless boundaries

Import, analysis, audition and export sessions, and the core modules, must work
without the desktop interface. Two checks protect this:

- `cargo check --lib --no-default-features` removes the app and GUI modules, so
  headless code that names them does not compile.
- `tests/headless_boundaries.rs` rejects `iced` and `rfd` in any source file that
  is not listed there as a presentation file. New files are headless by default.

Between them, the unit tests in the `src/*_session.rs` files cover cancellation,
replaced work and stale results without a window.

### Benchmarks

For real recordings, see [measuring import, corrections, export and reopen](research/engine-waits-2026-12-30.md#reproducing-the-comparison). The test also compares the audio results.

Benchmarks are not part of any check mode. Timings on a shared machine vary too
much for a pass or fail limit. To compare a change to envelope editing, run the
opt-in synthetic benchmark on the base commit and on your commit:

```powershell
$settings = & ./scripts/local-build-settings.ps1
$env:CLEANSLATE_WARM_EDIT_REPORT = 'C:/new-report.json' # must not exist yet
$arguments = @('test', '--test', 'warm_edit_measurements') + $settings.CargoArguments + @('--', '--ignored', '--nocapture')
& ./scripts/resource-guard.ps1 -FilePath cargo -ArgumentList $arguments
```

Use the same machine, profile and power mode, with no other build running. Run each
commit at least three times, alternate the commits, and compare medians with the
spread between runs. Record the commit, because the report says `unrecorded` unless
`CLEANSLATE_BUILD_COMMIT` was set at compile time. The report states its own limits:
it does not measure inference, audio devices, GUI input, import or export. For those,
see [GUI profiling](gui-development.md) and [release evaluation](release-evaluation.md).

### Hosted check commands

```powershell
cargo test --all-targets --locked
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo check --lib --no-default-features --locked
cargo test -p cleanslate-ownership-model --locked
```

Automated checks do not establish independent recording quality or owner listening approval. See [release evaluation](release-evaluation.md) and the tracker for outstanding qualification. Generated builds and local recording material should remain outside published artifacts.

## Packaging

Future version tags build a Windows 11 x64 portable ZIP, a macOS Apple Silicon DMG, and a Linux x64 AppImage. Each package includes the application, required runtime files, MIT application license, dependency notices, quick-start instructions and build checksums. Packages exclude local recordings, projects, caches and research assets.

See [the release guide](releasing.md) for native package commands, platform checks and version tags that prepare GitHub draft prereleases for manual publication. Package checks do not establish fresh physical listening or long-session qualification. Current sound/performance is owner-accepted; unperformed measurements remain unclaimed, and release checks follow the [per-release checklist](branch-workflow.md#release-checklist).

The removed Nemotron implementation remains a [research idea](research/nemotron.md) and is recoverable through Git history.

## Architecture references

- [Ownership explanation](ownership-explained.md)
- [Acoustic evidence](acoustic-evidence.md)
- [Supervised ownership model recipe](supervised-ownership-models.md)
- [Effective envelopes](effective-envelopes.md)
- [Accepted architecture](../.scratch/offline-supervised-migration/spec.md)
- [Domain glossary](../CONTEXT.md)
