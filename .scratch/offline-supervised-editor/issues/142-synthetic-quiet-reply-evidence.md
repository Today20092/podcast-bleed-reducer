# Synthetic evidence for protecting quiet replies

Status: done
Assignee: t3/3d239cf3-e4a73df67a0bdf38
Implementation readiness: ready-for-agent
Type: test
Blocked by: none

Owner priority, 2026-12-30: short, quiet replies and interruptions must stay wanted
speech when a louder neighbour bleeds into their microphone. This ticket adds
deterministic synthetic evidence only. It does not change shipping DSP and does not
claim the human evaluation recordings in automatic-ownership ticket 01.

## Scope

- Extend `tests/common/supervised_fixture.rs` with a deterministic two-track session
  that has a loud speaker, a quieter speaker, and short quiet replies under louder
  bleed. The same reply also appears where the loud speaker is silent, so its copy
  on the other microphone is leak-only.
- Check the fixture signal itself: bleed is louder than the local reply, the reply
  still adds meaningful energy over bleed, and the leak is present on the other
  track. Distinguish wanted speech from leaked copies in truth annotations.
- Protect explicit human labels on the short reply and leak intervals through the
  public ownership/temporal path without touching DSP.
- Record the unlabelled baseline as concrete numbers. If the current build cuts a
  wanted short reply or owns a leak-only copy, pin the expected behavior with an
  `#[ignore]` test naming ticket 09 instead of blessing the failure.

## Acceptance

- [x] Synthetic fixture self-check proves the bleed and short-reply signal geometry.
- [x] Explicit human labels preserve the quiet reply and keep its leak-only copy absent.
- [x] Unlabelled baseline is reproducible and any known failure is an ignored test
      naming automatic-ownership ticket 09, never a passing assertion of the failure.
- [x] Focused checks pass through `scripts/check.ps1 -Local -Test`.
- [x] No shipping DSP, private recording, or human ticket 01 acceptance is claimed.

## Comments

2026-12-31, branch `feat/quiet-reply-protection-tests` from `933a1cd8740975c0fdabc7d58dc4d6eeb490ee5b`:

- Added `short_reply_session()` to `tests/common/supervised_fixture.rs`: deterministic 8 s,
  16 kHz two-track synthetic session. Speaker 0 is loud (peak 0.30); speaker 1 is quiet
  (peak 0.16 x 0.55 gain). Track 1 receives speaker 0 bleed at 0.40 gain, louder than
  speaker 1's local voice. Truth labels the 280 ms quiet reply during louder bleed at
  3.80-4.08 s (`active=[0,1]`) and the same 280 ms reply while speaker 0 is silent at
  4.80-5.08 s (`active=[1]`, leak-only copy on track 0). Evaluation intervals stay out of
  training references.
- `short_reply_fixture_distinguishes_wanted_speech_from_leaked_copy` checks the signal:
  bleed RMS on track 1 exceeds local reply RMS by >1.2x, the reply mix adds >1.1x energy
  over bleed, wanted reply and leaked copy are each >20x over room floor, and truth marks
  wanted speech vs leak-only copy.
- `explicit_short_reply_labels_preserve_wanted_speech_and_reject_leak_only_copy` passes:
  human labels on both intervals give states `[Owned, Owned]` for the reply under bleed
  and `[Absent, Owned]` for the leak-only copy, with finite estimates.
- `unlabelled_leaked_short_reply_copy_stays_absent` passes: leak-only copy on track 0
  stays `Absent` while track 1 is `Owned`.
- Known gap recorded, not blessed: `unlabelled_short_reply_under_louder_bleed_stays_owned`
  is `#[ignore]` naming automatic-ownership ticket 09. Observed on this build:
  states=`[Owned, Absent]`, probabilities `track0=0.41030785`, `track1=0.18067245`; the
  quiet wanted reply is cut (`Absent`). Reproduce with
  `cargo test ... --test session_ownership -- unlabelled_short_reply_under_louder_bleed_stays_owned --ignored --nocapture`
  through `scripts/resource-guard.ps1`.
- Focused check: `scripts/check.ps1 -Local -Test short_reply` passed (`3 passed, 1 ignored`,
  receipt `20261231-000932-be60aa1fb18045ea9b790c37a91dfde4.json`). `cargo fmt --all -- --check`
  and `git diff --check` passed.
- Limitation: explicit reference labels rejected a 220 ms reply with "References require at
  least 0.25 seconds.", so the fixture uses 280 ms for the human-label path. Replies shorter
  than 250 ms cannot be protected by an explicit reference label today. Synthetic audio
  proves geometry and regression only; it says nothing about real recordings and does not
  complete human ticket 01. No shipping DSP changed.
