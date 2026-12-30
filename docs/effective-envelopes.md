# Effective envelopes

The envelope recipe (`finite-smootherstep5-live-bounded-gap-source-time-halfopen-v6`) builds sparse automatic curves. It identifies the curve in cache keys and project sound identity, so renders made with an older recipe become stale and need a fresh render. `GainEnvelope` supplies the same time evaluator to waveform display, audition and native rendering. Native sample access, sequential access and interval bounds dispatch through this evaluator; no native-rate gain array is allocated.

Automatic opening and closing use positive, explicit durations and quintic S-shaped interpolation with exact endpoints and zero endpoint slope and curvature. Owned and uncertain regions, including overlap, stay at exactly unity. Their edges round outward on each native source grid. Transitions fit outside those regions. The opening fade ends `lead_ms` before speech ("Full volume before speech", 30 ms in new projects, 0 in projects and presets saved before the setting), and gain stays at unity from there. Requested durations are maxima; the closing fade, the opening fade and the lead shrink in proportion inside shorter absent gaps, meeting at the requested attenuation without shortening speech. The persisted minimum-gap control bridges only brief bounded automatic gaps and never explicit human absence. Fade settings are explicit evaluator inputs. The smoother curve reduces abrupt transition artifacts but cannot guarantee inaudibility or prevent the audible effect of removing background/bleed; listening approval remains required.

[![Three gain plots compare a long gap, a shorter gap with compressed fades, and the same short automatic gap kept at full volume by the minimum-gap control.](diagrams/fades-and-gaps.svg)](diagrams/fades-and-gaps.svg)

These illustrative settings use a 0.25 linear gain floor, about −12 dB, with requested closing/opening times of 512/256 ms. In the 1280 ms gap, both fades fit with a plateau between them. In the 384 ms gap, they shorten to 256/128 ms and meet at the floor. Setting **Ignore gaps shorter than** to 768 ms instead keeps that automatic gap at full volume. Explicit room-tone labels are not erased. These are teaching settings, not recommended defaults or evidence of listening quality.

[Text equivalent and example settings](diagrams/fades-and-gaps.html). The curves were sampled from the shared gain evaluator and checked at their endpoints and intermediate points.

Inside each automatic fade, normalized time is `u = (time - start) / (end - start)`. The shape is `s = 6u^5 - 15u^4 + 10u^3`, clamped to `[0, 1]` against floating-point roundoff. Gain is `from + (to - from) * s`; at or outside the endpoints the evaluator returns the exact endpoint gain. The same shape handles opening and closing. At the midpoint, gain is halfway between the two targets; at one quarter of the duration, it has moved about 10.35% of the gain difference.

Processed audio is `source sample * effective gain * level-matching gain`, evaluated at each sample's source-aware time. The last factor is one constant per track, and 1 when [track level matching](#track-level-matching) is off. Removed audio uses the complementary gain `1 - effective gain` at the recorded level; playback-only monitoring headroom does not enter exports. Effective gains are bounded from zero to unity, so only level matching can raise a track. Constant gain preserves the waveform's shape; time-varying gain can still produce audible modulation, especially with short fades or large reductions.

Dial changes rebuild the envelope without running inference, acoustic fitting, classifier training or temporal optimization. Interactive checks use loaded source stamps and binding identity; analysis and final delivery retain their strong fingerprint checks. A changed source cannot use an old automatic result. Explicit source review/rebinding and fresh analysis are required. Label changes can retain a visibly stale preview, represented by `analysis_current = false`.

The evaluator is connected to the current acoustic editor, native-rate rendering and current-result export through the completed integration work in tickets 12/13. Controlled tests establish numeric behavior. The owner accepted current sound and performance under ticket 14; the unperformed formal comparison and benchmarking were not claimed as passed. Future publication checks live in the [release checklist](branch-workflow.md#release-checklist). See the [editor workflow](editor-workflow.md) and [current temporal policy](temporal-ownership.md).

## Track level matching

Track level matching gives each track one constant gain, so everyone is about equally loud while they talk. It is not a compressor, limiter or leveler: nothing changes from phrase to phrase. The code is in `src/speech_level.rs`.

**What is measured.** The [ITU-R BS.1770-5](https://www.itu.int/rec/R-REC-BS.1770) integrated loudness of the original audio at its own sample rate, in 400 ms blocks every 100 ms, with the absolute gate at -70 LUFS and the relative gate at -10 LU. Only 100 ms steps that lie fully inside this track's owned time count, and they are joined first. Bleed, silence, uncertain spans and pauses that the gap dial keeps open are left out. Measuring the source instead of the cleaned track keeps fades and the attenuation dial out of the number. A track with fewer than 30 blocks left after gating (about three seconds) is reported as not measured and gets 0 dB.

**The target is -19 LUFS per mono track.** [Apple Podcasts](https://podcasters.apple.com/support/audio-requirements) asks for about -16 LKFS and a true peak of at most -1 dB. A mono track played on both stereo channels measures 3 dB more than the track alone, so -19 on the track gives -16 in the episode.

**Peaks.** No track may pass -1 dBTP after its envelope and gain. If one would, the common target goes down for every track until it does not, so all stay equal and nothing is limited. A raise stops at 24 dB, because more would mostly lift noise. A track that needs more ends below the others.

**Where it is computed.** Decoding a source for analysis also stores the energy and true peak of every 100 ms beside the 16 kHz copy, as `loudness.bin`. The shared envelope evaluation turns that into a gain from the current ownership and dials, so audition and export use the same number and it cannot go stale on its own. Copies made by an older build need one extra decode, in the background, the first time.

**Identity.** While the setting is on, the level recipe is part of the sound identity, so switching it makes earlier renders stale. While it is off, the identity is the same as before the feature existed.

**Library.** The [`ebur128`](https://crates.io/crates/ebur128) crate 0.1.11 (MIT) provides K-weighting for any sample rate and the oversampled true peak. It is a Rust port of libebur128 with one small new dependency. The gating over chosen spans is our own code, because the crate only gates a whole stream.

## Projects with manual gain edits

Gain editing (gain points, selected-range edits, and the Preserve and Attenuate protections) was removed on 2026-12-16. Releases up to 1.1.0 save those records in the project. A newer build opens such a project, says once that the edits no longer apply, and keeps gain automatic. Before it first saves over that file, it copies the untouched file beside it as `<name>.gain-edits-backup.cleanslate`. Open that copy with 1.1.0 to get the edits back.
