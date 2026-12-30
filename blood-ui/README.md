# Blood interface

The CleanSlate 2.0 interface, written in [Blood](https://blood-lang.org/) over the existing Rust engine.
It has four steps: Import, Clean up, Listen, Export. Projects save themselves, so there is no Save button.
It is a desktop app: design for a wide window (1440 x 860 at first), never for a phone.

On Listen, red is turned down, the yellow line is the volume, and the bars above a waveform are the
examples the analysis learns from (pale: found by the app; orange: not usable). A click on a bar opens
and plays it for correction, and **Check the examples** goes through all of them. Pale bars behind a
waveform are the recording, bright ones what is left. Heights use a square root, so quiet bleed stays
visible. The Sound panel holds the settings of the Iced inspector and the loudness match.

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

Needs Blood 0.0.25, LLVM and the Rust tools from [development](../docs/development.md).

## Not done yet

- The release package still contains the Iced app. `scripts/package.ps1` does not build this one.
- Files cannot be dropped on the window: Blood has no file drop. The Import button opens the system picker.
- Checked on Windows only. Blood is pre-release and its Windows support is experimental.
- Screen readers are not checked.
