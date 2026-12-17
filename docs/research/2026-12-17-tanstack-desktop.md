# TanStack and the CleanSlate desktop editor

17 December 2026 · [Ticket 135](../../.scratch/offline-supervised-editor/issues/135-design-b-workflows.md) · Documentation review, no runtime or build timings

**Keep Design B in Rust and Iced.** Import, progress, export and shortcut settings already share a window with the timeline. Changing the controls in place preserves the [accepted architecture](../adr/0006-offline-supervised-editable-envelopes.md) and lets agents test the same dispatch and worker lifecycle that owners use. No new dependency is warranted for these screens.

## What can run natively?

The [manifest](../../Cargo.toml) uses Iced 0.14 with canvas support. I found no official Rust or Iced adapter in the UI libraries reviewed. For example, [Table](https://tanstack.com/table/latest/docs/overview) describes a TypeScript core with JavaScript adapters. [Virtual](https://tanstack.com/virtual/latest/docs/introduction) computes visible items for JS/TS views. Headless means the caller supplies rendering. It does not make either core a Rust crate. Compiling a Rust view to WebAssembly would still require JavaScript bindings and a web host to use these packages.

Native code can use the same ideas. Derive the shortcut list from the [action registry](../agents/actions-and-shortcuts.md), filter it locally and draw only visible rows if profiling warrants it. Keep waveform peaks, viewport transforms and playback timing in the existing renderer and engine. A row virtualizer cannot choose audio detail per pixel or synchronize a playhead.

## Where the web libraries could help

| Candidate | Fit in a separate web view |
| --- | --- |
| [Hotkeys](https://tanstack.com/hotkeys/latest/docs/overview) | Scopes and chord recording could support a shortcut editor. Send action IDs to Rust for availability and execution. Test text input, modal priority, repeat suppression, reserved keys and conflicts before replacing any native handling. |
| Table and Virtual | Consider sorting and windowing for a large searchable command catalog. A short import list needs neither. Both leave markup, focus, styling and accessibility to the application. |
| [Form](https://tanstack.com/form/latest/docs/overview) and [Store](https://tanstack.com/store/latest/docs/overview) | Could hold draft export fields and transient display state. Rust must recheck sources and destinations when the job starts. |
| [Pacer](https://tanstack.com/pacer/latest/docs/overview) | Could coalesce progress redraws. Always deliver cancellation, errors and final outcomes immediately. |
| [Query](https://tanstack.com/query/latest/docs/framework/react/overview) and [DB](https://tanstack.com/db/latest/docs/overview) | Server-state caching and reactive collections have little payoff for one local session. Never let retries duplicate an export or optimistic state announce publication. |
| [Router](https://tanstack.com/router/latest/docs/framework/react/overview) and [Start](https://tanstack.com/start/latest/docs/framework/react/overview) | URL navigation and full-stack rendering offer little for one synchronized offline workspace with dialogs. |

## Agent iteration and a realistic experiment

For a visual exploration, a standalone React and TypeScript fixture with [Vite hot updates](https://vite.dev/guide/features.html) could let an agent change spacing, inspect the DOM and capture narrow and wide layouts without rebuilding Rust. Use synthetic states for invalid input, cancellation pending, export failure and verified success. [TanStack Intent](https://tanstack.com/intent/latest/docs/overview) can surface agent guidance packaged with installed npm dependencies. It does not shorten Rust compilation. Neither tool proves that the shipped window behaves correctly. Maintaining a second implementation costs time each time a state or shortcut changes.

For this ticket, use the [native development loop](../gui-development.md) and focused tests. If iteration speed becomes a blocker, time the same layout change and shortcut conflict fix in both environments. Record cold setup, median warm edit-to-visible time across five edits, and total time through passing native checks including any port back to Iced. Count focus or behavior mismatches. A faster CSS refresh alone cannot establish a shorter delivery cycle.

A production alternative would be a locally bundled [Tauri webview with a Rust host](https://v2.tauri.app/concept/architecture/). That would require a separate architecture decision. Start with one read-only progress view. Send job IDs and bounded snapshots over a [channel](https://v2.tauri.app/develop/calling-frontend/), discard stale updates, and keep raw audio out of the message stream. Before expanding, verify offline startup, keyboard and screen-reader behavior, memory, playback responsiveness under analysis, cancellation through worker exit and final file verification on each supported platform. A mixed Iced and webview window would also need explicit focus and shortcut ownership across both surfaces.

Sources checked on 17 December 2026 using Context7 for Virtual and Hotkeys and the linked first-party documentation. The proposed experiments remain unmeasured.
