# Polish the website for phone and desktop

Status: done
Assignee: t3/site-polish
Readiness: ready-for-agent
Type: task
Blocked by: none

## Scope and acceptance

The owner asked for a cleaner, more polished site on phones and desktops. Refinement only: same look, copy and sections.

- Desktop: section heading and lede side by side, like the hero, and less empty space between sections.
- Phone: each workflow step has its own rule; the four facts form a 2×2 grid; the editor screenshot opens full size; file size and the SHA-256 link stay on one line.
- Hero lane labels sit on a solid chip instead of over the waveform.

Acceptance: `npm test`, `npm run check` and `npm run build` pass in `site/`; axe reports no violations at 320 px and 1440 px in both themes; no horizontal scroll at 320 px.

## Comments

- 2026-12-16: Done. Tests 3/3, astro check 0 errors, build pass, axe clean in all four runs, 320 px scrollWidth equals viewport.
