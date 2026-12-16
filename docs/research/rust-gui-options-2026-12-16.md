# Rust GUI options for the desktop app

Researched 2026-12-16. Sources: official repositories, release pages, published crates and crates.io metadata. Nothing was built, run or added as a dependency. No framework's performance, hot reload or accessibility was tested here; those statements are what the projects document.

## Recommendation

**Keep Iced 0.14.0. Do not migrate now.** Try one small hot-reload experiment first, because a route now exists that the [2026 hot reload assessment](../gui-development.md#hot-reload-assessment) did not cover.

1. **Spike `dx` hot-patching on the current app.** In a debug-only feature, call `dioxus_devtools::connect_subsecond()`, wrap the root `view` in `subsecond::call`, and run `dx serve --hot-patch`. The function is [documented for non-Dioxus projects](https://docs.rs/dioxus-devtools/0.7.10/dioxus_devtools/fn.connect_subsecond.html), and Dioxus gained [workspace hot-patching](https://github.com/DioxusLabs/dioxus/pull/5291) in [0.7.4](https://github.com/DioxusLabs/dioxus/releases/tag/v0.7.4), so a library crate is no longer automatically out of reach. This is an inference from the docs, not a tried setup.
2. **If the spike works**, you get the main thing you wanted without a rewrite. Expect restarts when a state struct's layout changes ([Subsecond limits](https://docs.rs/subsecond/0.7.10/subsecond/)).
3. **If it fails and live preview is essential**, prototype one screen (timeline plus inspector) in **GPUI with gpui-component**. It has a built-in [`hot-reload` feature](https://github.com/zed-industries/zed/pull/65738), AccessKit support and Apache-2.0 licensing. Compare before deciding.
4. **Independent of the framework:** a better-looking UI is design work on layout, spacing and colour. No source shows that switching toolkits does it for you.

The other reason to move would be a screen reader requirement. Released Iced has [no accessibility support](https://github.com/iced-rs/iced/issues/552). A search of the accepted specification found keyboard requirements, not screen reader ones. If screen reader support becomes a requirement, revisit this.

## Is Iced up to date?

Yes: [0.14.0](https://github.com/iced-rs/iced/releases/tag/0.14.0) (2025-12-07, MIT) is the latest release, and CleanSlate uses it. It is a year old, but development is active.

- Master is `0.15.0-dev`, [796 commits ahead](https://github.com/iced-rs/iced/compare/0.14.0...master), with no release date. Its [manifest](https://github.com/iced-rs/iced/blob/master/Cargo.toml) uses wgpu 30, a forked winit and git versions of text crates, and needs Rust 1.93 (the repo pins 1.99.0).
- Master replaces the tiny-skia software renderer with [`vello_cpu`](https://github.com/iced-rs/iced/pull/3306). CleanSlate pins `iced_tiny_skia = "=0.14.1"` and its drawing tests in `src/app.rs` use that crate's internals, so those tests would need rewriting on upgrade.
- The [roadmap](https://github.com/iced-rs/iced/blob/master/ROADMAP.md) is an external Whimsical board. Its contents were not read.
- Accessibility: the maintainer [said they will do it themselves](https://github.com/iced-rs/iced/pull/3281) (2026-03-14); a [draft AccessKit PR](https://github.com/iced-rs/iced/pull/3111) is still open, as is [keyboard focus for most widgets](https://github.com/iced-rs/iced/issues/489).

Do not track master for the product. Upgrade when 0.15 is released.

## What the app needs

Counted in this checkout, splitting out inline `#[cfg(test)] mod` blocks:

| UI code | Lines outside tests | Test lines |
| --- | ---: | ---: |
| `src/app.rs` | 6,824 | 5,257 |
| Other UI files (`gui_*`, `timeline_canvas`, `gain_editor`, `parameter_dial`, `appearance`, `shortcuts`, `performance`, `app/*`) | 4,612 | 1,997 |
| **Total** | **11,436** | **7,254** |

Twelve source files mention `iced`. `app.rs` has a 125-variant `Message` enum and a roughly 1,500-line `apply` function that returns Iced `Task`s. There are three canvas programs (timeline, gain, dial) and custom widgets for buttons, shortcut hints, focus scoping and disclosure. Keyboard navigation, shortcuts and focus are app code. File and message dialogs use `rfd`, which does not depend on Iced.

A migration means rewriting the views, widgets, canvases, event handling and most UI tests. Engine, project and audio code would carry over. Some of the 11,436 lines (shortcut tables, measurement, state transitions) could be adapted rather than rewritten; that split was not measured. A second UI in another framework also has to re-earn the accepted keyboard, focus and dialog behaviour.

## Hot reload in Iced today

- Iced 0.14 has an [experimental `hot` feature](https://github.com/iced-rs/iced/pull/3000) wired to [`cargo-hot`](https://github.com/hecrj/cargo-hot) ("Very broken!" says its README; latest release [0.1.1](https://crates.io/crates/cargo-hot/0.1.1), 2025-12-05; Windows fixes since then are unreleased).
- `cargo-hot` watches only the binary's source folder ([open issue](https://github.com/hecrj/cargo-hot/issues/6)). CleanSlate's GUI is in the library, so the earlier assessment still holds for this tool.
- `dx` is a different tool with a different protocol, so Iced's `hot` feature will not talk to it. The spike above bypasses that feature and hooks Subsecond from app code.

Unknown until tried: whether `dx` builds this package's lib-plus-binary layout, how Iced is told to redraw after a patch, Windows behaviour, and whether `update` can be patched as well as `view`.

Cheaper fallbacks, if the spike fails:

- A debug-only theme file (colours, spacing, radii) reloaded while running. No new dependency; changes values only, not layout code.
- Headless screenshots of single screens with [`iced_test`](https://crates.io/crates/iced_test/0.14.0). Faster than clicking to a state, but it still compiles.

## Frameworks compared

Versions are the newest stable on crates.io unless noted.

| Option | Latest, date | License | Maturity | Hot reload | Accessibility | Custom drawing for waveforms |
| --- | --- | --- | --- | --- | --- | --- |
| Iced (current) | [0.14.0](https://crates.io/crates/iced), 2025-12-07 | [MIT](https://github.com/iced-rs/iced/blob/master/LICENSE) | Pre-1.0, breaking releases | Experimental, poor fit today | None released | Canvas with caches, already working |
| GPUI | [0.3.0](https://crates.io/crates/gpui), 2026-12-09 | Apache-2.0 | [Pre-1.0](https://github.com/zed-industries/gpui#pre-10-status), used by Zed | [`hot-reload` via `dx`](https://github.com/zed-industries/zed/pull/65738), view code, keeps state | AccessKit, [gaps still tracked](https://github.com/zed-industries/gpui/issues/679) | GPU framework with custom elements and paths |
| gpui-component / gpui-kit | [1.0.0](https://github.com/longbridge/gpui-kit/releases/tag/v1.0.0), 2026-12-14 | Apache-2.0 | 1.0 two days old; depends on pre-1.0 GPUI | Through GPUI | [AccessKit across components](https://github.com/longbridge/gpui-kit#features) | 75+ components; no waveform editor |
| egui / eframe | [0.38.1](https://github.com/emilk/egui/releases/tag/0.38.1), 2026-12-15 | MIT or Apache-2.0 | [Breaking changes expected](https://github.com/emilk/egui#state), very widely used | No official support found | [AccessKit, on by default in eframe](https://github.com/emilk/egui/blob/main/docs/accessibility.md) | Simple painter API; immediate mode, so cache carefully |
| Slint | [1.19.1](https://github.com/slint-ui/slint/releases/tag/v1.19.1), 2026-11-24 | [GPLv3, royalty-free or commercial](https://github.com/slint-ui/slint/blob/master/LICENSE.md) | 1.x, the most stable API here | [Live preview of `.slint` files](https://github.com/slint-ui/slint/blob/master/internal/live-preview/README.md), no rebuild | [Built in](https://docs.slint.dev/latest/docs/slint/reference/common/) | Weakest fit: paths, images or unstable wgpu interop |
| Dioxus | [0.7.10](https://crates.io/crates/dioxus) on crates.io (2026-07-30); [0.7.12](https://github.com/DioxusLabs/dioxus/releases/tag/v0.7.12) tagged 2026-12-10; 0.8 alpha | MIT or Apache-2.0 | Desktop uses a webview; native renderer [experimental](https://github.com/DioxusLabs/dioxus#experimental-native-renderer), [Blitz is beta](https://github.com/DioxusLabs/blitz#status) | Best documented for markup and styles; Rust patching experimental | Web platform in webview mode | Web canvas in webview mode |
| Tauri + web UI | [2.13.1](https://github.com/tauri-apps/tauri/releases/tag/tauri-v2.13.1), 2026-12-12; 3.0 alpha | MIT or Apache-2.0 | Stable 2.x | [Web HMR](https://v2.tauri.app/develop/) for the front end | Web platform | Web canvas/WebGL; audio data crosses the Rust/JS boundary |
| Xilem / Masonry | [0.5.0](https://github.com/linebender/xilem/releases/tag/v0.5.0), 2026-12-03 | Apache-2.0 | [Self-described experimental](https://github.com/linebender/xilem#xilem); needs Rust 1.100 | None found | AccessKit | Vello |
| Vello (renderer only) | [0.12.1](https://crates.io/crates/vello), 2026-12-07 | Apache-2.0 or MIT | Not a UI toolkit | Not applicable | Not applicable | 2D renderer |
| Freya | [0.5.4](https://crates.io/crates/freya), 2026-11-22; [0.6 alpha](https://github.com/freya-rs/freya/releases) | MIT | Small project, pre-1.0 | [Experimental, via `dx`](https://github.com/freya-rs/freya/blob/main/website/src/content/blog/0.4.md) | AccessKit | Skia canvas |
| Vizia | [0.5.0](https://github.com/vizia/vizia/releases/tag/0.5.0), 2026-12-12 | MIT | Small project, pre-1.0 | [Stylesheets only](https://github.com/vizia/vizia#features) | [AccessKit](https://github.com/vizia/vizia#features) | Skia |

Notable but not evaluated further: [Floem](https://github.com/lapce/floem) (last release 0.2.0, 2024-11), [Makepad](https://github.com/makepad/makepad) (live-editable DSL, `makepad-widgets` 1.0.0 from 2025-05, MIT or Apache-2.0), and [libcosmic](https://github.com/pop-os/libcosmic) (MPL-2.0 Iced fork with an `a11y` feature, aimed at the COSMIC desktop; not on crates.io).

### Platforms and packaging

GPUI, egui, Slint, Xilem, Vizia and Iced document Windows, macOS and Linux. None was checked for CleanSlate's arm64 macOS, AppImage or portable ZIP outputs.

- **GPUI:** Metal on macOS, [DirectX 11 on Windows, wgpu elsewhere](https://github.com/zed-industries/gpui#design-goals), with Linux system dependencies and some optional dependency patches. A new packaging and hardware check is needed.
- **Tauri:** depends on the [system webview](https://github.com/tauri-apps/tauri#introduction). An offline Windows install may need WebView2 embedded, which [adds about 127 to 180 MB](https://v2.tauri.app/distribute/windows-installer/). Linux needs WebKitGTK 4.1. This works against a small offline portable package.
- **Slint:** the app is MIT. The royalty-free licence needs an attribution widget or badge; the GPL route makes the distributed program GPL-governed.

### Short verdicts

- **GPUI:** the strongest alternative today. It improved a lot recently (standalone crates, hot reload, accessibility). The APIs and gpui-kit 1.0 are very new.
- **egui:** easy and well tested, with good testing tools, but it has no built-in hot reload, so it does not solve your main complaint.
- **Slint:** best live preview for layout, awkward for a custom waveform editor, and adds a licence decision.
- **Tauri / Dioxus webview:** the fastest visual iteration and richest styling, but it replaces the whole UI in another technology or renderer and adds a webview dependency.
- **Xilem, Freya, Vizia:** too early or too small to justify a rewrite.

## Projects that could help the current app

| Project | Latest | License | Use | Advice |
| --- | --- | --- | --- | --- |
| [dioxus-devtools](https://crates.io/crates/dioxus-devtools) + Subsecond | 0.7.10, 2026-07-30 | MIT or Apache-2.0 | Hot-patch spike | Try, debug builds only |
| [iced_test](https://crates.io/crates/iced_test) | 0.14.0, 2025-12-07 | MIT | Headless UI tests and snapshots | Worth a trial for UI regression checks |
| [iced_aw](https://github.com/iced-rs/iced_aw) | 0.14.1, 2026-04-27 | MIT | Menus, cards, tabs and more | Only for a specific missing widget |
| [sweeten](https://github.com/airstrike/sweeten) | 0.14.0, 2026-03-02 | MIT | Extended stock widgets, such as button focus events | Only for a specific need; little used |
| [iced_audio](https://github.com/iced-rs/iced_audio) | 0.17.1, 2026-09-24 | MIT | Knobs and sliders | Skip: the existing dial already has typed entry, reset and fine adjustment |
| [iced_anim](https://github.com/Brady-Simon/iced_anim) | 0.3.1, 2026-01-01 | MIT | Animations | Skip: the app's transitions work |
| [iced_plot](https://github.com/donkeyteethUX/iced_plot) | 0.6.0, 2026-12-06 | MIT | GPU plotting | Only if canvas drawing becomes a measured bottleneck |
| [AccessKit](https://github.com/AccessKit/accesskit) | 0.25.2, 2026-10-25 | MIT or Apache-2.0 | Accessibility layer | Do not wire into Iced yourself; wait for upstream |

Compatibility of these crates with the exact CleanSlate lockfile was not checked.

## Not verified

- Any compile, run, frame-time, memory or screen reader result.
- That the `dx` spike works with Iced.
- The contents of Iced's graphical roadmap.
- Performance of any framework on long multitrack waveforms.
- Packaging size and behaviour on the three target platforms.
- Hot reload in egui and Xilem beyond a repository search.
