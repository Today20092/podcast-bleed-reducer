# Fix the native restart envelope reclamation timeout

Status: done
Assignee: t3/a75dd5a9
Readiness: ready-for-agent
Type: bug
Blocked by: none
Related: fabfilter-performance/03

## Scope

The real-device probe `audition::tests::native_restart_reclaims_envelopes_outside_sample_production` (ignored by default; needs a default audio output) fails on `main`. It last passed on 2026-10-21 (ticket `fabfilter-performance/03`).

## Evidence

2026-12-16, Windows, default output, run through `scripts/resource-guard.ps1`:

- `main` at `1bffc8f` (rodio 0.21): the stream opens and delivers its first buffer before and after `restart`. The test then panics with `envelope reclamation timeout` (src/audition.rs:1401). `live.replace_envelopes` after a restart never frees the previous envelope within 5 seconds.
- rodio 0.23 (PR #65 before merge): the same failure, at the same step.

Without reclamation, every restart or gain edit during playback may keep an old envelope alive until playback stops.

## Acceptance

- [x] Find when reclamation stopped (bisect between 2026-10-21 and `1bffc8f` with the probe).
- [x] Fix the cause without weakening the probe.
- [x] The probe passes on a real output device. Record the device and commit here.

## Results

2026-12-16. Found by reading, without a bisect. Reclamation itself works; the probe watched the wrong allocation.

- **Cause.** Commit `637a99a` (perf(audition): lock-free device thread) changed the stored snapshot from `Arc<Vec<GainEnvelope>>` to `Arc<[GainEnvelope]>`. Before it, the probe read the live snapshot's `Vec` buffer, which is freed when the snapshot drops. After it, the probe took `first.as_ptr()` from the caller's `Vec<GainEnvelope>`. Converting that `Vec` into `Arc<[GainEnvelope]>` copies the elements into a new allocation and frees the `Vec` buffer at once, before the probe starts watching. The watched address could never be freed again, so the probe always timed out.
- **Fix.** The probe now watches `first[0].points`. The conversion moves each envelope without moving its points buffer, and that buffer is freed only when the snapshot is. The 5-second limit and the in-sample assertion are unchanged. No production code changed.
- **Before** (`c1ca82b`, same as `main` `ea02c36` plus the claim), Windows, default output, `scripts/resource-guard.ps1`:

  ```
  thread 'audition::tests::native_restart_reclaims_envelopes_outside_sample_production' (27644) panicked at src\audition.rs:1403:13:
  envelope reclamation timeout
  test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 292 filtered out; finished in 5.10s
  ```

  No `NATIVE_RESTART` line: the test prints it only after reclamation.
- **After** (`f252f4d`), same machine and device:

  ```
  NATIVE_RESTART device=Ok(DeviceId(Wasapi, "{0.0.0.00000000}.{f3bdce3f-f1d2-4e2a-b755-260b6b280bc8}")) rate=48000 freed=true freed_in_sample=false
  test audition::tests::native_restart_reclaims_envelopes_outside_sample_production ... ok
  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 292 filtered out; finished in 0.09s
  ```
