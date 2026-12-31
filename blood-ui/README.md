# Blood interface

The CleanSlate 2.0 interface, written in [Blood](https://blood-lang.org/) over the existing Rust engine.
It has four steps: Import, Clean up, Listen, Export. Projects save themselves, so there is no Save button.
It is a desktop app: design for a wide window (1440 x 860 at first), never for a phone.

A colour says **who**: every track has one (`track_color`) with a numbered badge, used for its waveform,
its examples and its name. Grey is nobody. The only other colours are blue (the next step), green (a
finished step), red (turned down) and yellow (the volume). An icon says **what**: a star was found by
the app, a person was marked by you, a warning triangle is not usable.

`zoom` sizes everything to the window (`fit` holds the rule): larger letters and more waveform on a large
monitor, smaller letters when the controls would not fit. Multiply every size you add by `z`; `words` and
`icon` do it themselves. Sizes in this page are at `z` = 1. Look at a change at 1280 x 680, 1920 x 1040 and
2560 x 1400.

`press` draws every button, 40 points high or 32 beside what it changes. Buttons of one group share a
width. A setting that is on or off is a `switch_row`.

`shortcuts` is the only list of keys: it binds them and fills the **Shortcuts** panel (F1). Add a key there.

The bars above a waveform are the examples the analysis learns from. A click on a bar opens
and plays it for correction, and **Check the examples** goes through all of them. Pale bars behind a
waveform are the recording, bright ones what is left. Heights use a square root, so quiet bleed stays
visible. A spot starts with the person of the track it was dragged on (`drag_spot`). The mouse works
through `pointer`: the wheel zooms, the middle button drags the sound sideways.

The play line has one behaviour and no modes: the page turns when it reaches the edge, and Play brings it
back into sight (`reveal`). Moving away while it plays is allowed. C puts it under the mouse, and holding C
makes it follow, through the key repeat of Windows. Shift+C centres it once.

The Sound panel holds the settings of the Iced inspector and the loudness match. `drawing` shows what
each setting does to the yellow volume line; the part it changes is yellow. Lines that are not straight
up or level are strokes on a canvas (`volume_line`): blocks would look like steps.

```text
blood-ui/main.blood          the screens: change this
blood-ui/main_tests.blood    tests of the screen rules (`blood test`)
blood-ui/engine.blood        what the screens can ask the engine
crates/engine-ffi/           the same functions as a C library
src/app/engine.rs            runs the app without its Iced window
```

| Command | Use |
| --- | --- |
| `blood-ui/dev.ps1 -Screen listen -Watch` | One screen with made-up data; every save rebuilds and reopens it |
| `blood-ui/dev.ps1 -Open` | The real app, nothing open |
| `blood-ui/dev.ps1 -Project <session.cleanslate>` | The real app with a project |
| add `-Engine` | After changing Rust code |
| `blood-ui/check.ps1` | The checks CI runs: engine, `blood check`, `blood test` |
| `scripts/package.ps1` | The Windows release package. It calls `blood-ui/build.ps1` for the window |

Needs Blood 0.0.25, LLVM and the Rust tools from [development](../docs/development.md).

## Not done yet

- Keys cannot be changed. The Iced window can do that in its Settings.
- No light theme, Save as, update check, multichannel export or choice of WAV format. The Iced window has them.
- Files cannot be dropped on the window: Blood has no file drop. The Import button opens the system picker.
- Checked on Windows only. Blood is pre-release and its Windows support is experimental.
- Screen readers are not checked.
