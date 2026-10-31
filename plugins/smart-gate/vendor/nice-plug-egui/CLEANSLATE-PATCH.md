# Honor the documented editor close callback

Base: crates.io nice-plug-egui 0.6.0, registry SHA256
`54dd608bf12c94c7bdab22cd41122cd0e910454a2e6e59bd6a46ca0fb000c90e`.
The registry package omits its workspace license file. LICENSE is retained from
https://codeberg.org/RustAudio/nice-plug/raw/commit/faa0cd61d249bf7c5103f3072be0c65cf72e9f4e/LICENSE
at the exact source VCS commit in .cargo_vcs_info.json.

The sole patch calls NiceEguiApp::editor_closed when the window-owned
UserAppWrapper is destroyed. Upstream documents the hook but never invokes it.
This retires the GUI context and closes host parameter gestures on actual window
close, rather than only in manually invoked unit fixtures. Native close/reopen
also verifies the opt-in observation flush through that hook.

Remove this override after adopting an upstream release with equivalent cleanup.
