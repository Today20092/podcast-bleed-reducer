# Website

The project website is an [Astro](https://docs.astro.build) site in `site/`, published at <https://today20092.github.io/podcast-bleed-reducer/> by the [Website workflow](../.github/workflows/pages.yml).

## How it updates

- **What's new** and **Download** are built from the GitHub Releases API when the site builds. Drafts are left out. Desktop `v` tags (the same pattern as `scripts/update-downloads.ps1`) and `smart-gate-v` tags are listed: desktop releases newest first, then Smart Gate releases newest first; other tags are not shown. Each platform under Download links to the newest stable desktop release that has its exact `CleanSlate-<version>-<platform>` package and the matching `.sha256` file.
- The workflow deploys on a push to `main` that changes `site/`, by hand (`gh workflow run pages.yml`), and after every run of [Update published download links](../.github/workflows/release-downloads.yml), which runs on each published, edited or deleted release. It does not listen to release events itself: those run the workflow file from the release's tag, which older tags lack, and the `github-pages` environment accepts only `main`. A pull request that changes `site/` runs the same tests and build without deploying.
- A release body's first plain paragraph becomes the summary; the rest appears under "Show all changes". Its leading `# Title` line is dropped, its headings move down two levels, and relative links resolve against `docs/` at the release's tag, where `docs/release-notes.md` lives. To change what the site says about a release, edit the release notes on GitHub; the edit triggers a rebuild.
- If the API request fails, the build fails and the live site keeps the last good deploy. If no stable desktop release is published (or none at all), the page shows an empty download state.

## Commands

Run these in `site/`. On this repository's exFAT drive, use npm: pnpm's symlinks fail there.

```sh
npm ci
npm test         # release parsing tests (node --test)
npm run check    # astro check
npm run build    # set GITHUB_TOKEN to avoid the anonymous API limit
npx astro preview --host
```

## Structure

A page lists sections; sections use layout parts and data. Follow this when you add or move a component.

| Folder | Holds |
| --- | --- |
| `src/pages/` | Routes only: `index.astro` loads releases and lists sections in order; `404.astro` |
| `src/layouts/` | `BaseLayout.astro`: `<html>`, head metadata, global CSS, header, footer |
| `src/components/layout/` | `Header`, `Footer`, `Logo`, `ThemeBoot` (the blocking theme script) |
| `src/components/sections/` | One page band each: `Hero`, `HowItWorks`, `Editor`, `Download`, `WhatsNew`, `Limits`, `Support` |
| `src/components/ui/` | `Icon.astro`: inline Lucide icons and platform marks (no icon package) |
| `src/data/site.ts` | Site name, URLs, navigation |
| `src/data/hero-clip.json` | Per-column levels and gain of the hero clip, made by `scripts/make-hero-clip.py` |
| `src/lib/` | Plain TypeScript: `releases.ts` (API, parsing, downloads), `demo-lanes.ts` (hero lanes from the real clip), tests |
| `src/styles/` | `tokens.css` (all colors), `global.css` (fonts, base, `.band`, `.button`) |
| `../docs/images/cleanslate-2-*.png`, `../docs/diagrams/workflow-dark.svg` | The README and website share two screenshots and the four workflow illustrations. Check the speaker panel crop and SVG view boxes when replacing them. |
| `public/` | Copied unchanged: favicon, `og.png`, `clip/` (hero audio) |
| `scripts/make-hero-clip.py` | Rebuilds the hero clip and its levels from a recording and its CleanSlate export |

Imports run downward only: pages → layouts and sections → layout parts, `data`, `lib`, `styles`. Nothing imports from `pages/`, and `lib`/`data` import no `.astro` files. Use the `@/` alias for `src/`. Extract a shared component on its third real use.

Deviation from the usual Astro standard: no ESLint or Knip yet. The site is one page; `astro check` and the tests run in CI.

## Hero clip

The hero plays 16 seconds (4:44–5:00) of the owner's 2026-12-07 three-microphone podcast recording, `261207-T001_0001.WAV`, and its CleanSlate export. Original is the three raw channels summed, Processed the three exported channels summed, Removed the difference. All three share one gain, so Removed plays at its real level. The owner supplied the recording for this use. The recording itself stays out of the repository; only the three 80 kbps AAC files in `public/clip/` are committed.

To replace it, run `scripts/make-hero-clip.py` (usage in its docstring) from `site/`, check the transcript of the new stretch for anything private, and update the hero's ruler if the length changes.

## Design system

[`site/DESIGN.md`](../site/DESIGN.md) records the visual system and its reasons. The rules that keep it themeable:

- **Colors live only in `src/styles/tokens.css`.** Components use the semantic names: `--background`, `--surface`, `--surface-raised`, `--rule`, `--foreground`, `--muted-foreground`, `--accent`, `--accent-foreground`, `--speech`, `--removed`, `--removed-wash`, `--focus-ring`, `--selection`, `--shadow`, `--logo-tile`, `--logo-mark`. The only other literals are the `theme-color` values in `ThemeBoot.astro`, which must match `--background`.
- `:root` holds the light values; `:root.dark` overrides them. `ThemeBoot.astro` runs before paint, applies the stored choice (Dark when nothing is stored; System and Light are explicit), and sets `color-scheme`, so there is no flash.
- Mint means kept speech and the primary action; rose means reduced or removed audio. Mono type is only for measurements, versions and file names.
- Every pair in the token file meets WCAG 2.2 AA in both themes (text 4.5:1, meaningful graphics 3:1). Check a new pair before using it.

## Accessibility

Target WCAG 2.2 AA. Checked on 2026-12-16: axe-core reported no violations at 320 px and 1440 px in both themes with every release expanded; keyboard order, visible focus and the mode switch (one tab stop, arrow keys) were checked by hand; the page has no horizontal scroll at 320 px. Recheck after changing a section.
