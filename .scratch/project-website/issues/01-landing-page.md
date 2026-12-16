# Project website on GitHub Pages

Status: done
Assignee: t3/landing-page-4256efac
Readiness: ready-for-agent
Type: task
Blocked by: none

## Scope and acceptance

The owner asked for a CleanSlate landing page published on GitHub Pages, with a What's new section that lists the new features and fixes in each release.

- An Astro site in `site/`, built and deployed by a GitHub Actions workflow to `https://today20092.github.io/podcast-bleed-reducer/`.
- What's new reads the published GitHub releases at build time, newest first, so each release appears without a site edit. The workflow rebuilds after each published, edited or deleted release.
- Downloads come from the latest stable release's assets, with their SHA-256 files.
- Light and dark themes from semantic tokens; WCAG 2.2 AA target; works at 320 px.
- The README links the website.

Acceptance: `npm run check` and `npm run build` pass in `site/`; the deployed URL serves the new build; axe reports no violations in either theme; keyboard pass done.

## Comments

2026-12-16, t3/landing-page-4256efac: built and reviewed in PR #60.

- `npm test` (3 tests), `npm run check` (0 errors), `npm run build`: pass locally and in the Website workflow.
- axe-core WCAG 2.2 AA + best practice: no violations at 320 px and 1440 px, light and dark, every release expanded.
- Token contrast script: all text pairs at least 4.5:1, graphic pairs at least 3:1, both themes. Keyboard pass and 320 px overflow check done by hand.
- Council review, GPT 6.3 Astra, round 1: 7/10. Fixed: release events now dispatch a build of `main` (the Pages environment only accepts `main`); theme toggle state uses an inverted fill; dark default; overlap copy no longer promises every voice; desktop/Smart Gate tag rules and exact package plus checksum required; API pagination; summary taken from the first Markdown paragraph token; the hero demo follows its gain curve.
- Round 2 (cut short when the worktree was removed) found that release events run the workflow file from the release's tag, so tags made before this change (such as the `v1.1.0` draft) would never rebuild the site. Fixed: the site rebuilds via `workflow_run` after `release-downloads.yml`, which every tag contains.
- Council round 2, GPT 6.3 Astra: 8.5/10; round-1 findings fixed (release rebuild partly: the old `v0.1.0-alpha.1` draft's tag lacks the upstream workflow; dispatch the website workflow by hand if it is ever published). Fixed its new findings: download rows stack below 64rem and keep a 14rem instruction column, so WCAG 1.4.12 text spacing no longer overlaps; hidden timecodes use `display: none`; the low-contrast custom scrollbar color is removed; with no stable desktop release the page shows an empty download state instead of failing the build. Rechecked: no overlap at 833 and 1100 px with text-spacing overrides, axe clean in both themes.
- Council round 3, GPT 6.3 Astra: 8.8/10; text spacing and scrollbar fixed. Then fixed its remaining findings: an empty release list renders the empty state instead of failing; relative links in release notes resolve against `blob/<tag>/docs/` (the notes come from docs/release-notes.md); the hero only links Linux directly for x86-64 browsers.
- Council round 4, GPT 6.3 Astra: 9.1/10. Fixed its remaining items: malformed release-note links no longer fail the build; relative images use `?raw=1`; bare `#fragment` links go to docs/release-notes.md; the hero links only Windows directly (Chromium's reduced user agent cannot tell ARM Linux from x86-64).
- Not checked: screen readers; Safari and Firefox rendering.
- Merged in PR #60 as 5d0b077. The Website workflow's push run deployed it; https://today20092.github.io/podcast-bleed-reducer/ returns 200 with the five published releases under What's new and all four 1.0.0 packages under Download.
