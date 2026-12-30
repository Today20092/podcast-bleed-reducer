# Blood interface trial

A new CleanSlate interface in [Blood](https://blood-lang.org/) over the existing Rust engine.

```text
blood-ui/main.blood          the screen: change this
blood-ui/engine.blood        what the screen can ask the engine
crates/engine-ffi/           the same functions as a C library
src/app/engine.rs            runs the app without its window
```

`blood-ui/dev.ps1 -Project <session.cleanslate> -Watch` rebuilds and reopens the window on every save.
Add `-Engine` after changing Rust code.

Needs Blood 0.0.25, LLVM and the Rust tools from [development](../docs/development.md). Blood is
pre-release and its Windows support is experimental. This trial does not replace the released app,
cannot import or export yet, and is checked on Windows only.
