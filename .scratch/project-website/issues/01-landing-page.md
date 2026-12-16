# Project website on GitHub Pages

Status: claimed
Assignee: t3/landing-page-4256efac
Readiness: ready-for-agent
Type: task
Blocked by: none

## Scope and acceptance

The owner asked for a CleanSlate landing page published on GitHub Pages, with a What's new section that lists the new features and fixes in each release.

- An Astro site in `site/`, built and deployed by a GitHub Actions workflow to `https://today20092.github.io/podcast-bleed-reducer/`.
- What's new reads the published GitHub releases at build time, newest first, so each release appears without a site edit. The workflow rebuilds when a release is published, edited or deleted.
- Downloads come from the latest stable release's assets, with their SHA-256 files.
- Light and dark themes from semantic tokens; WCAG 2.2 AA target; works at 320 px.
- The README links the website.

Acceptance: `npm run check` and `npm run build` pass in `site/`; the deployed URL serves the new build; axe reports no violations in either theme; keyboard pass done.
