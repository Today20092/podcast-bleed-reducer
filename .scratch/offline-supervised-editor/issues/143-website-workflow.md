# Show the 2.0 workflow and speaker check on the website

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Implementation readiness: ready-for-agent
Type: documentation
Blocked by: none

## Scope

Show the four steps and the real speaker check alongside the listening view.
Keep the instructions and screenshots usable on phones. Keep the release build independent.

## Acceptance

- [x] Use both screenshots and a visual workflow. Explain that reviewing examples is optional.
- [x] Check desktop and phone layouts, links, keyboard navigation and image descriptions.
- [x] Run the website tests, Astro checks and build.

## Comments

2026-12-31: The site now uses the README illustrations and both screenshots directly.
All four website tests passed. Astro checked 21 files without diagnostics and built both
pages. The production preview had no horizontal overflow at 320, 360, 640, 768, 1024,
1152 or 1440 px. Checked the light and dark views, corrected two cropped edges,
followed keyboard focus through the image links and guide, and verified both original
images returned HTTP 200. No screen reader or physical phone test.
