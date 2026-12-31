# CleanSlate

CleanSlate is a local, non-destructive microphone bleed-reduction tool for synchronized podcast tracks.

These terms describe the current acoustic editor unless marked historical. See [How it works](docs/ownership-explained.md) for the operation order and [ADR-0006](docs/adr/0006-offline-supervised-editable-envelopes.md) for the current architecture and superseded decisions.

## Language

**Session**:
One to eight synchronized mono speaker tracks imported for a single automix, with one dedicated track per speaker. Tracks may have different native rates and supported formats; synchronization is a shared physical timeline rather than equal sample counts.
_Avoid_: Multitrack file, two-track minimum

Tracks may also reference individually selected channels of one multichannel WAV/BWF. A file path plus its zero-based interleave channel identifies that audio source; recorder channel names are editable labels, not speaker identities. Those channels already share timing. Mixing them with independent mono files retains the session synchronization checks. Import never writes split source WAVs.

**Project**:
The durable record of a session's source identities, speaker assignments, reference labels, review states and current or stale results. Moved or changed sources must be relinked and revalidated before bound decisions apply.
_Avoid_: Render report, audio source

**Release acceptance gate**:
The combined independent automated and listening evidence required for stable release qualification: wanted speech and overlap remain at unity, bleed improves measurably, outputs preserve integrity, transitions pass listening review and full-session operation completes safely. Experimental alpha publication does not establish this qualification.
_Avoid_: Python parity, detector benchmark

**Ownership decision**:
A timeline conclusion identifying the locally speaking track set, no speech or uncertainty. It is distinct from the underlying probability estimates and can retain multiple simultaneous owners.
_Avoid_: Single winner, VAD probability

**Speaker activity**:
Evidence about which person is speaking at a time, regardless of which microphones hear their voice.
_Avoid_: Microphone ownership, gain target

**Speech detection**:
An estimate that a microphone contains speech, including speech from another person arriving as bleed. It does not establish local ownership.
_Avoid_: Speaker identity, ownership decision

**Microphone bleed**:
Another person's voice entering a microphone whose assigned person is not the source of that voice. Several tracks can contain the same speech without all owning it.
_Avoid_: Local ownership, isolated voice

**Local ownership**:
The presence of a track's assigned person speaking directly into that track's microphone. That person's voice on another track as bleed does not make the other track an owner.
_Avoid_: Speech presence, loudest microphone

**Ownership estimate**:
A probability estimate that a track's assigned person is speaking locally. Estimates are independent across tracks, so overlap is allowed; an estimate is not a guarantee of calibrated confidence.
_Avoid_: VAD score, speaker winner

**Reference label**:
A trusted, source-bound time interval identifying an active speaker set or room tone. Solo and overlap references describe known dialogue; room tone describes background without speakers.
_Avoid_: Predicted label

**Session calibration**:
Knowledge of the current recording's noise and microphone relationships learned from trusted references. Multiple references can describe small changes during one recording.
_Avoid_: Global model training, neural fine-tuning

**Attenuation region**:
A contiguous span sharing one applied attenuation decision, presented as the primary unit of inspection with its timing, affected track, attenuation, ownership decision, evidence reasons, and warning.
_Avoid_: Frame, envelope segment

**Preserved region**:
A timeline span kept at unity in automatic gain because the track owns speech.
_Avoid_: Active microphone, microphone on

**Attenuated region**:
A timeline span where the effective envelope is below unity. The constant level-matching gain does not count. It can result from automatic absence decisions. The current editor shades applied reduction red, including fades; this is not proof that nobody is speaking.
_Avoid_: Inactive microphone, microphone off

**Uncertain region**:
A timeline span kept at unity in automatic gain because evidence is missing, invalid or explicitly requests preservation. Intermediate acoustic ownership estimates alone keep the previous decision. The current editor has no separate uncertainty overlay or review queue.
_Avoid_: Low-confidence region

**Review warning**:
A suspicious but safe result that renders conservatively and is promoted for inspection.
_Avoid_: Error

**Review list**:
Historical interface: the region-grouped collection of review warnings with seek navigation. The current GUI uses direct waveform inspection and audition instead; internal warnings and preservation remain.
_Avoid_: Error list

**Render blocker**:
An unsafe input or output condition that prevents rendering, such as misalignment, unsupported media, invalid samples, or failed output validation.
_Avoid_: Warning

**Original/processed comparison**:
A playback toggle that preserves the playhead and selected range while switching between source audio and the current gain envelopes applied live. It does not require rendered files.
_Avoid_: Render comparison, exported-file comparison

**Removed signal**:
What the effective envelope takes away, at the recorded level: Original minus Processed when no level-matching gain applies. It is auditioned to reveal what CleanSlate removes. Level matching is left out, because turning a track up or down removes nothing. “Difference” may appear only as supporting technical language.
_Avoid_: Difference mode, delta signal

**Monitoring gain**:
An identical, monitor-only headroom adjustment applied across Original, Processed, and Removed audition modes to prevent multitrack playback clipping. It never changes rendered or exported files.
_Avoid_: Normalization, render gain

**Stale render**:
A previously created deliverable that no longer reflects the project's current parameters. It never prevents live Processed or Removed audition, but it cannot be treated as the current export.
_Avoid_: Invalid source, stale preview

**Editor workspace**:
The single persistent, synchronized multitrack workspace for importing, analyzing, adjusting, auditioning, rendering, and exporting a session. Each stem has a conventional amplitude waveform on one shared timeline.
_Avoid_: Review workspace, workflow rail, staged wizard, restoration suite

**Analysis preview**:
The completed ownership overlays and effective gain curves shown without rendering audio. Label/source changes leave it visibly stale until analysis (automatic or requested) completes, while sound dial changes update it immediately.
_Avoid_: Export render

**Draft example**:
An automatic example the app chose itself. It trains a draft and has no authority: it does not decide its own range and is not saved until the owner confirms it as an example.
_Avoid_: Reference label, suggestion the owner accepted

**Draft**:
An analysis preview that learned from at least one draft example. It can be heard and adjusted, never exported.
_Avoid_: Result, final analysis

**Final render**:
The deliberate creation and validation of deliverable processed WAV files after the editor looks and sounds acceptable. It is not part of ordinary analysis or audition.
_Avoid_: Preview render, playback cache

**Gain-envelope preview**:
The displayed effective gain curve over a track waveform, read-only. Sound dials change it without changing source audio.
_Avoid_: Rendered audio, source waveform edit

**Automatic envelope**:
The attenuation curve generated from ownership decisions and gain settings.
_Avoid_: Manual automation

**Effective envelope**:
The final gain curve, built from the automatic envelope. It is the common decision used for preview, audition and rendering, and it never exceeds unity.
_Avoid_: Detector probability, alternate preview curve

**Speech loudness**:
The gated integrated loudness (ITU-R BS.1770, in LUFS) of a track's source, measured only while its own speaker is judged to be talking. Bleed, silence and fades do not count. A track with less than about three seconds of such speech has none.
_Avoid_: Track loudness, peak level, RMS

**Track level matching**:
One constant gain per track, for the whole recording, that brings every track to a common speech loudness. The project turns it on or off. It is not a compressor, limiter or per-phrase leveler.
_Avoid_: Normalization, automatic gain control, leveling

**Level-matching gain**:
The constant gain that track level matching gives one track, applied after the effective envelope in Processed audition and in export. It can exceed unity.
_Avoid_: Effective gain, monitoring gain, clip gain

**Processed waveform**:
The source waveform reshaped by the current live gain envelope. It appears brightly over a faint Original waveform so parameter effects are visible without losing the source reference.
_Avoid_: Rendered waveform, replacement source

**Waveform cache**:
A persisted summary used to draw a source stem quickly without changing or replacing its audio. An incomplete cache is shown as loading, never as silence.
_Avoid_: Rendered audio, proxy audio

**Speech sensitivity**:
Historical detector control for how readily model evidence counts as speech. It is not a current acoustic ownership training control.
_Avoid_: Speech-probability threshold

**Bleed discrimination**:
Historical detector control for how strongly a track must rise above its own noise floor. Current ownership uses learned acoustic inputs instead.
_Avoid_: Energy margin, gate threshold

**Speech padding**:
Historical detector setting for preserved time before and after detected speech. Current automatic fades fit outside preserved regions, and the live gap control handles brief bounded automatic pauses.
_Avoid_: Preservation frames, preroll

**Fade-in duration**:
The maximum duration of the S-shaped recovery toward preserved gain, ending at full volume before preserved speech. It shortens to fit the available non-speaking gap.
_Avoid_: Asymptotic Open time, speech onset detector

**Fade-out duration**:
The maximum duration of the S-shaped reduction toward attenuated gain outside preserved speech. It shortens to fit the available non-speaking gap.
_Avoid_: Asymptotic Close time, silence classifier

**Lead**:
How long before preserved speech the opening fade has already reached unity. The interface calls it "Full volume before speech". It shortens with the fades to fit the available non-speaking gap.
_Avoid_: Look-ahead, pre-roll, speech padding

**S-shaped fade**:
An automatic gain transition with an explicit start, end and exact target. Gain changes gently at both ends and fastest in the middle.
_Avoid_: Exponential-shaped fade, one-pole time constant

**Review state**:
Historical review-interface metadata recording reviewed or unreviewed warnings. Retained project metadata does not imply a current GUI review queue.
_Avoid_: Dismissed warning

**Speech probability**:
The Silero score for one microphone: how speech-like the current frame is. It is not local ownership and it is not the gate's gain.
_Avoid_: Confidence, ownership estimate

**Smoothed level**:
A causal level of one microphone, compared with its recent noise floor. Clip gain must not retune it.
_Avoid_: Peak meter, dBFS threshold

**Level Bias**:
How far the single-microphone gate lets smoothed level pull activity away from the speech probability. Low stays speech-first. High behaves more like a level gate.
_Avoid_: Threshold, tolerance, sensitivity

**Activity**:
The single number the Smart Gate threshold watches, blended from speech probability and smoothed level by Level Bias.
_Avoid_: Gain, speech probability, ownership estimate
