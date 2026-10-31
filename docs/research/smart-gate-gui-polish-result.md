# Smart Gate GUI117 result

Product base `a6ca1f6`; baseline checkout `53153d9d20bdd119ad26bbbc72d1f98ba861288f`
(ticket claim only). UI implementation commit
`08530970b9693c7b0a3b77d6649af79585cf2ed6`. Editor file SHA256
`10a92a0c5f8e374f8d2465c6db81d99af3f7ff5aa6bad6958caacc53e12fc5ba`.

The existing nice-plug/egui editor retains its original charcoal/mint/violet
identity and minimal chrome. Range now has a reserved in-graph rail; signal,
reduction, legend and scales have separate space. IN/OUT bars align with waveform
dBFS bounds, GR fills downward on its independent scale, and selected controls
separate processing from display. Retained history says Last when stopped and
Held when frozen. Numeric values/GR remain immediate; level bars have immediate
attack and 180 ms visual decay, snapping clear after callback expiry. Hover and
selection use 120 ms toolkit feedback. History reads skip unchanged snapshots;
inactive polling is 250 ms versus the baseline's 100 ms.

Range exact entry is deferred until Enter/blur; Escape cancels. One pointer drag
is one host begin/set/end gesture, including close/focus-loss cleanup. Bypass
and temporary consent remain independent. No DSP, worker, gain, history/audio
behavior, model, public parameter, identity, packaging source or installed link
changed. The existing VST3 example adds an explicit compact preview option only.

## Captures

All paths below are under `C:/Users/User/AppData/Local/CleanSlate/Gui117/`.
These CPU images rasterize actual egui widget meshes and use real callback-derived
signal fixtures; they are not native-window or sound-quality evidence.

- Before: `before/gate-{unprepared,bypassed,armed,current,faulted}-{640x440,1000x620}.ppm`.
  Inspected current PNG derivatives have SHA256
  `969d1c99a8279e52f577c73f0e985e1da45ede4d1ea891226e7746d19afde3a5` (compact)
  and `2ab68710db46e43b8a3347827a915534376eea79c06343dcfe02adeca422bdbd` (full).
- After: `after/gate-{unprepared,bypassed,armed,current,stopped,frozen,faulted}-{640x440,1000x620}-{100,150}.{ppm,png}`.
  100/150 means physical pixels per logical point; the 150% CPU fixture uses a
  DPI-specific font atlas and scaled actual geometry. It does not qualify native
  Windows/host scaling. Stopped retains history with cleared meters; frozen
  receives another actual callback while its history stays held.
- `after-first/` retains the intermediate review images; use `after/` for final
  comparison. Final derivatives are converted after rendering completes.

## Checks and evidence boundary

Impeccable context ran once in this product checkout, targeting editor.rs;
polish, animate, Operate and craft-floor guidance applied. The independent
baseline/after reports are reviewer-owned under `docs/reviews/`. The initial
after review's crowded scale boundary and low-contrast selected Original label
were fixed without adding chrome or unsupported controls.

The graph was indexed for this checkout; symbol search/snippet succeeded but
Panel method/caller coverage was insufficient, so exact named-source reads filled
the gap. Context7 was attempted and quota-blocked. Exact pinned egui 0.37.0 and
nice-plug 0.4.2/nice-plug-egui 0.6.0 source controlled API behavior; no dependency
upgrade occurred. Google Rust guidance was applied to internal UI code.

Initial compilation exposed the pinned Context API's `style_mut_of` name and the
numeric field's separate unit galley; both were corrected. Initial 150% capture
setup incorrectly used a pending zoom override before a viewport existed;
native_pixels_per_point in RawInput fixes the fixture. No layout assertion was
removed. Early PNG conversions raced ongoing PPM regeneration; final conversion
is sequenced after the successful test run.

## Final checks and preserved preview

Pinned/shared target and existing `build-smart-gate.ps1` workflow ran formatting,
all-target tests (34 pass, one opt-in CPU check ignored), strict all-target Clippy
and the library/examples build. Final capture matrix passes all 28 combinations.
The package step succeeded; the final coexistence runner initially stopped on an
absent cached Probe DLL. Rerunning the existing `test-smart-gate-hosts.ps1` with
the coordinator's preserved `dist/fl-probe/CleanSlate FL Probe.clap` completed
both CLAP/VST3 identity, state, bypass, rate/layout and editor-contract checks.
Probe SHA256 remains `94cf0dc682447677e1d942397dfc8aea929c9fe697a5a0035127968dace54aaa`.

Receipts in `C:/Users/User/AppData/Local/CleanSlate/BuildReceipts/`:

- Formatting: `20261031-141215-b281c1e739ba447e8b0931ac39cadf13.json`.
- Tests: `20261031-141216-fd876f569fb04cd485b4f4d60cc35722.json`.
- Strict Clippy: `20261031-141342-7e63703a378743cfa3860b4543b789dd.json`.
- Build: `20261031-141347-f119979950b14c41a84a56ccd1fc1fd0.json`.
- Both actual-format host checks: `20261031-141510-33ca79e80370499bb56250c243097fbc.json`.
- CPU observation: `20261031-141429-88c7e0eae48741d4a695312653fe39f6.json`.

MSVC's VCTIP helper outlived compiler roots. Early attempts were cancelled after
test completion; their receipts are not claimed as clean successes. Final runs
identified the exact retained job PIDs and verified VCTIP executable path after
root exit, then stopped only those owned helpers, allowing the guard to finalize
normally. Single-compiler serialization, timeouts and incremental caches remain.

Candidate: workspace `dist/smart-gate-candidates/2f636125e1cb4431b9e0775dd95c5705/`.
The complete candidate plus exact matching CLAP/VST3 hosts and test executable
are also preserved outside the cache at
`C:/Users/User/AppData/Local/CleanSlate/Gui117/preview-0853097/`.
No installed junction/shortcut was repointed. Hashes:

| Artifact | SHA256 |
|---|---|
| Gate CLAP and VST3 binary | `fe330aa81ecc21a936be9b4bcebd5138525944ff2cfb127ec56df8d855d7c6df` |
| VST3 host | `1b8f4a57abc438d3e5ce9e0897483dbefb36649a8ac3e4959cb674bb4ee0190f` |
| CLAP host | `8490c22dd11f5181fc1be0952003999dffdb009c278ffe37242c4fe3cebaad06` |
| Final compact/current PNG | `fbcdbfdbb41c018ebec21335b51206e8817f81e0171a8797e79f8b5aec07fadb` |
| Final full/current PNG | `a9dec5a430840e4f89408939e1f5ac60afddfbd25c0dc20c302b55489c79d280` |
| Final compact/stopped PNG | `01926e7eb60a0bd030bf39c2cb0481ee2246e0055bc1d7dc150678848f478682` |
| Final compact/frozen-live PNG | `ddbd2c134d207e76b50f8330dd4f8cbc951cf5d22a3103280e422e08a4671c3a` |
| Final compact/current 150% PNG | `b79be1c12ed536c1af692ca0f8e5e323cd4aa13848f8919239c6c294d7d84cab` |

Full retained inventory: `C:/Users/User/AppData/Local/CleanSlate/Gui117/evidence-manifest.json`.
Open `preview-0853097/Open Smart Gate Preview.cmd`, or run:

```powershell
& 'C:/Users/User/AppData/Local/CleanSlate/Gui117/preview-0853097/smart_gate_vst3_check.exe' --gui-preview 'C:/Users/User/AppData/Local/CleanSlate/Gui117/preview-0853097/candidate/CleanSlate Smart Gate.vst3/Contents/x86_64-win/CleanSlate Smart Gate.vst3'
```

The runnable preview uses default Bypass and unarmed consent, opens no device,
does not process demonstration audio, and closes normally with its own window.

## Measured and unmeasured performance

The opt-in existing UI test fixture ran once from the preserved test executable,
240 measured frames after 20 warmups per state, 640×440/1×. Nonempty modes use
synthetic bounded geometry, explicitly separate from the real-audio capture
fixtures. Time includes `run_ui` and CPU tessellation, excluding raster/GPU,
window composition, detector work and presentation.

| Geometry workload | Median ms | P95 ms | Maximum ms |
|---|---:|---:|---:|
| Empty idle | 0.135 | 0.194 | 0.470 |
| Retained/stopped | 0.953 | 1.396 | 2.538 |
| Frozen/live | 0.951 | 1.303 | 1.628 |
| Live | 0.796 | 1.255 | 2.352 |

All produced three batched GPU primitives after tessellation. These are small
local CPU observations, not a controlled before/after speed comparison or FPS.
The structural idle change is 10→4 requested polls/second and no 512-bin reread
when the history sequence is unchanged; actual adapter wake/render cost was not
isolated. No matched baseline native CPU measurement was available.

The occluded full native preview, with no audio processing, consumed 3,281.25 ms
process CPU over 5,032.802 ms wall time (about 0.65 of one CPU core). This includes
the complete host, adapter/driver and prepared plugin; it is **not evidence of
low native idle cost** or attribution to UI logic. Idle/hidden scheduling and
native rendering performance remain qualification work. No presentation FPS,
input latency, GPU timing, hidden-window CPU or listening result is claimed.

## Native lifecycle and remaining qualification

The preserved full host reached `GUI_PREVIEW_READY` at its actual 1000×620 editor
size and verified candidate-local DirectML loading. Normal programmatic close,
fresh reopen and second close each produced the expected ready/closed logs.
Logs remain under the preserved preview.
Orca's Windows provider returned screenshots of an occluding workspace even after
restore; CUA fallback reported unavailable native pipe (Windows error 2). Those
unrelated pixels are not product evidence. No native clicks, keyboard entry,
focus traversal, gesture forwarding, meter motion or DPI scaling is claimed.

The new explicit engineering `--gui-preview-compact` sizing attempt was rejected
by the real editor's `checkSizeConstraint`; current native negotiation stays at
the incumbent fixed size. The mode fails explicitly rather than resizing a host
around an unchanged editor and calling that compact acceptance. Compact 640×440
and 150% are therefore CPU-layout evidence only; native compact/DPI acceptance
remains open. No runtime editor configuration or audio behavior was changed to
force a capture.

The independent visual review closed its two concrete pixel findings after the
matching final renders. This is a reviewable first editor iteration, not DSP93,
DSP115, native performance qualification or public-release approval.
