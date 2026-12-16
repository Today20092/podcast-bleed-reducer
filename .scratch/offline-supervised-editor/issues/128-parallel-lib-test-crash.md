# Find the parallel lib-test crash (0xc0000409)

Status: done
Assignee: t3/31d27c67
Readiness: ready-for-agent
Type: bug
Blocked by: none
Related: 120

## Scope

On 2026-12-16, during the rubato 5.1 port (PR #75), one local parallel run of `cargo test --lib` on Windows crashed with `0xc0000409` (STATUS_STACK_BUFFER_OVERRUN, also raised by fail-fast aborts) after 257 of 292 tests. A single-threaded rerun and CI on every platform passed. The crashing test was not identified.

## Acceptance

- [x] Reproduce with repeated parallel runs, and capture the active test names (for example `--test-threads` bisection or `RUST_TEST_THREADS` with `--nocapture`).
- [x] Fix the cause, or record the evidence if it cannot be reproduced after a set number of runs.

## Results (2026-12-16)

Machine: the owner's Windows 11 PC (32 logical cores), shared Cargo cache, every run through `scripts/resource-guard.ps1`, default test threads (32).

**Reproduction.** 3 of 10 parallel `cargo test --lib` runs on `ea02c36` crashed with `0xc0000409`, and 5 of 8 with `--nocapture`. No panic or abort message was printed, and Windows logged no fault event or dump. The crash came within the first second of the test run.

**Bisection** (positional filters and `--skip`, 5 to 8 runs per set):

| Tests run | Crashed |
| --- | --- |
| All except `app::` | 8 of 8 |
| `app::` only | 0 of 8 |
| All except `app::` and `updater::tests::cancellation_interrupts_a_stalled_connection` | 0 of 8 |
| That TLS test with only `import::` or only `audio_io::` | 0 of 6 each |
| That TLS-path code alone, with 31 threads spawning and exiting threads | 0 of 4 |

The crash needed the updater's TLS cancellation test running under the full parallel load.

**Cause.** A temporary test-only initializer installed a CRT `SIGABRT` handler that printed a backtrace. It caught the abort on the `cleanslate-download` thread: rustls → `aws_lc_rs::rand::fill` → `RAND_bytes` → `get_entropy_source` → `CRYPTO_once(tree_jitter_initialize)` → `abort()`. aws-lc-sys 0.48 seeds its generator from CPU-jitter entropy with FIPS health tests forced on (`JENT_FORCE_FIPS`). `tree_drbg_jitter_entropy.c` aborts when the collector cannot start or three reads fail their health tests, which heavy parallel CPU load makes possible. The MSVC `abort()` ends in a fail-fast, hence `0xc0000409` and no Rust message. The same abort could reach users: the updater's first TLS handshake could end the app while analysis or export keeps the CPU busy. Upstream reports the same failure mode: [aws-lc#3604](https://github.com/aws/aws-lc/issues/3604), [aws-lc#3865](https://github.com/aws/aws-lc/issues/3865) and [aws-lc-rs#1072](https://github.com/aws/aws-lc-rs/issues/1072).

**Fix.** `.cargo/config.toml` sets `AWS_LC_SYS_NO_JITTER_ENTROPY=1` for every build, the aws-lc-sys build option documented in the aws-lc-rs book (checked through Context7). aws-lc then seeds from the operating system's generator, with RDRAND as extra input. No test was serialized, skipped or weakened. `updater::tests::tls_randomness_is_built_without_cpu_jitter_seeding` fails if a build loses the setting. [Branch and build workflow](../../../docs/branch-workflow.md) records why it must stay.

**After the fix** (aws-lc-sys rebuilt): 10 of 10 full parallel `cargo test --lib` runs passed (283 passed, 11 ignored), and 8 of 8 runs of the formerly 8-of-8 crashing set (`--skip app::`) passed.

**Checks.** `scripts/check.ps1 -Local` passed on this branch: formatting, strict Clippy, the no-default-features check, and `cargo test --all-targets` (449 passed, 0 failed, the lib target included).
