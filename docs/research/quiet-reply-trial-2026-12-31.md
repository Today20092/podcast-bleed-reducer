# Quiet replies on three microphones

**2026-12-31 · Paused. Keep the CleanSlate 2.0 detector.** Both trial settings
kept more speech frames. After the normal fades, the wanted voice gained less
than 0.01 dB in the marked solos. The other microphones gained 9.78 to 16.35 dB.
The owner paused detector work. Neither setting shipped.

## Why the synthetic result looked promising

In ten synthetic sessions, the sensitive setting recovered 164 of the 186
wanted frames that 2.0 marked absent. That was an 88% reduction in missed
decisions. Neither setting added an opening on the 314 inactive frames.
Neither removed the 12 echo frames already kept. The softest overlap and
a moved mic still caused misses.

The [test code](../../tests/common/reply_guard.rs) estimates how much sound
leaks from all other mics, carries recent peaks forward and checks for delayed
copies. It can only keep more audio. It cannot turn down existing bleed.
[Ticket 145](../../.scratch/offline-supervised-editor/issues/145-combined-quiet-reply-trial.md)
records the thresholds, cases and command for repeating the synthetic test.

## What changed on a real episode

One 83-minute recording had three synchronized mono tracks at 48 kHz.
We ran the detector across the episode. The scores below cover **17.3 seconds**
of separate examples from two other saves of the same recording. These were
six solo passages and two stretches of room tone. They contain no verified
quiet interruptions. The trial cannot establish how many words it saved.

| Measure | 2.0 | Conservative | Sensitive |
| --- | ---: | ---: | ---: |
| Wanted frames marked absent, out of 498 | 40 | 25 | 12 |
| Inactive frames kept, out of 1,125 | 3 | 42 | 262 |
| Wanted frames down at least 6 dB after fades | 6 | 0 | 0 |
| Inactive frames down less than 6 dB after fades | 22 | 187 | 500 |
| Change in wanted mic energy during solos | baseline | <0.01 dB | <0.01 dB |
| Change in other mics’ energy during solos | baseline | +9.78 dB | +16.35 dB |
| Change in mic energy during room tone | baseline | +10.62 dB | +10.67 dB |

Each decision covers one full 32 ms frame on one mic. Gap handling and fades
already kept much of the wanted speech. They also extended the effect of
unnecessary openings. In one solo, the sensitive trial kept 74 of 88 frames
on a second mic. That mic went from 18 dB down to full gain for the passage.

## How to interpret or repeat the comparison

- Use the trial at commit `f1a219b4`. Check every source fingerprint and
  every example's track bindings. One example covered only two mics.
  We excluded it from a temporary copy and kept the originals unchanged.
- The baseline used five valid examples. The extra check used the first
  solo for each mic and one room example. The eight scored passages were
  outside those examples. They were saved before the trial. They were not
  an independent, blinded listening study.
- Use the editor's 16 kHz analysis audio and set `preserved_gap_frames` to
  zero. For each policy, change only unlabelled `Absent` frames that pass
  the check to `UncertainUnity`. Keep all confirmed examples intact.
- Build the [automatic envelopes](../../src/effective_envelope.rs) with
  18 dB attenuation, a 768 ms minimum gap, 50 ms opening and 500 ms closing.
  Sample gain at each frame midpoint for the 6 dB counts. For energy,
  interpolate 1 ms gain samples onto the original 48 kHz audio. Sum squared
  samples separately for wanted mics, other mics and room tone. Compare each
  sum to 2.0 using `10 log10(trial / baseline)`. Other mics include room
  noise. These figures do not measure the loudness of the whole mix.
- An independent FFT calculation matched all 467,088 mic decisions outside
  calibration per setting. The direct search checked 513 delays per eligible
  pair. The local test took 715 seconds with prepared audio. A single test
  build cannot predict release speed.
- The real recording harness was temporary. The repository keeps the
  synthetic tests and aggregate results. Private audio, labels and listening
  clips stay local. No listener confirmed the clips.

## If the owner reopens this work

Start with the [independent evaluation set](../../.scratch/automatic-ownership/issues/01-evaluation-recordings.md).
Collect labelled interruptions and overlaps in different rooms before changing
the thresholds. Check what reaches the mix after fades. A possible follow-up
is to examine only brief, disputed replies. Both thresholds changed together
in this trial, so it cannot tell us which change caused the extra openings.
Follow the [adoption rules](../../.scratch/automatic-ownership/spec.md#rules-for-every-ticket)
before changing the app.
