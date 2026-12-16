---
name: CleanSlate website
description: Offline microphone bleed reduction for multitrack podcasts.
colors:
  ink: "oklch(0.205 0.018 268)"
  ink-raised: "oklch(0.24 0.02 268)"
  ink-panel: "oklch(0.28 0.022 268)"
  ink-rule: "oklch(0.38 0.022 266)"
  ink-muted-text: "oklch(0.78 0.015 255)"
  ink-text: "oklch(0.95 0.008 250)"
  cool-paper: "oklch(0.985 0.004 240)"
  paper-raised: "oklch(0.955 0.008 240)"
  paper-panel: "oklch(0.925 0.011 240)"
  paper-rule: "oklch(0.8 0.013 250)"
  slate-text: "oklch(0.43 0.02 262)"
  speech-mint: "oklch(0.86 0.095 160)"
  speech-mint-deep: "oklch(0.47 0.1 162)"
  mint-shadow: "oklch(0.25 0.04 190)"
  removed-rose: "oklch(0.74 0.12 15)"
  removed-rose-deep: "oklch(0.53 0.16 18)"
typography:
  display:
    fontFamily: "Bricolage Grotesque Variable, sans-serif"
    fontSize: "clamp(2.6rem, 6vw, 5rem)"
    fontWeight: 750
    lineHeight: 0.98
    letterSpacing: "-0.035em"
  heading:
    fontFamily: "Bricolage Grotesque Variable, sans-serif"
    fontSize: "clamp(2rem, 4.2vw, 3.25rem)"
    fontWeight: 700
    lineHeight: 1.1
    letterSpacing: "-0.02em"
  body:
    fontFamily: "Atkinson Hyperlegible Next Variable, system-ui, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 400
    lineHeight: 1.6
  measure:
    fontFamily: "JetBrains Mono Variable, ui-monospace, monospace"
    fontSize: "0.75rem"
    fontWeight: 500
rounded:
  control: "6px"
  panel: "10px"
spacing:
  gutter: "clamp(1rem, 4vw, 2.5rem)"
  band: "clamp(4rem, 9vw, 7.5rem)"
components:
  button-primary:
    backgroundColor: "{colors.speech-mint}"
    textColor: "{colors.mint-shadow}"
    rounded: "{rounded.control}"
    padding: "0.6rem 1.15rem"
    height: "2.875rem"
  button-secondary:
    backgroundColor: "{colors.ink-raised}"
    textColor: "{colors.ink-text}"
    rounded: "{rounded.control}"
    padding: "0.6rem 1.15rem"
  mode-switch-selected:
    backgroundColor: "{colors.ink-text}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    height: "2.75rem"
---

# Design System: CleanSlate website

Values above are the dark theme with the light theme's paper and deep variants listed beside them. `site/src/styles/tokens.css` is the source of truth; components use only its semantic names (`--background`, `--surface`, `--foreground`, `--accent`, `--speech`, `--removed` and so on).

## Overview

A night studio console. The page is built like the editor's timeline: lanes, a timecode ruler, a transport bar, thin rules. The visitor sees the mechanism before reading about it. Dark is the default for every first visit (an editor working late at a screen); Light and System are explicit choices, and light is a complete theme, not an inversion.

## Colors

### Primary

Speech mint, from the app icon. It marks speech that stays and the one primary action per region. Deep mint replaces it on paper.

### Secondary

Removed rose, the app's own shading for reduced volume. It appears only where something is turned down or taken out: the gain curve, reduced ranges, removed audio. Never decoration.

### Neutral

Ink (dark) and cool paper (light), tinted toward blue-violet. Text is ink-text or slate; rules are low-contrast separators only.

### Named Rules

- **Two meanings, two colors.** Mint is kept, rose is removed. Do not use either for anything else.

## Typography

Bricolage Grotesque for display and headings, Atkinson Hyperlegible Next for reading, JetBrains Mono only for measurements: timecodes, dB, ms, file names, versions. All self-hosted through Fontsource.

### Hierarchy

Display (hero only) → section heading → item heading (1.25–1.75rem) → body 1.0625rem → caption 0.85–0.95rem muted.

## Layout

One centered column of 76rem with a fluid gutter. Sections are full-width bands divided by a 1px rule, with more space above each heading than below. From 64rem up, a section heading and its lede sit side by side, as in the hero. Lists of equal items (steps, downloads, releases) sit on a 2px foreground rule, not in cards.

## Elevation & Depth

Flat. Only the hero console and the editor screenshot carry the single soft shadow token; everything else is separated by rules.

## Shapes

6px controls, 10px panels, 4px tags. Pills are not used.

## Components

### Buttons

Primary: mint fill. Secondary: surface fill with a rule border that turns foreground on hover. Minimum height 2.875rem.

### Mode switch (signature)

Native radio inputs styled as a segmented row: Original, Processed, Removed. The selected option inverts to foreground on background. Changing it crossfades precomputed bars from a real 16-second recording (kept audio, the removed part, the gain curve) in 450ms ease-out; reduced motion makes it instant. A Play button beside it plays all three versions in sync and the switch only changes which one is heard, so the moment in the conversation stays put. Bleed in Original is drawn in a dimmer mint than kept speech.

### Release entry

Version (mono) and date on the left, title, summary and a disclosure with the full notes on the right. Every release is collapsed by default; the summary stays visible.

## Do's and Don'ts

### Do:

- Say it in a picture, an icon or a short line before a paragraph. One idea per line; details go behind a link or a disclosure.
- Use icons from `src/components/ui/Icon.astro` (Lucide, 1.75 stroke) in accent color; add new ones there.

- Show the product working (lanes, the real screenshot) instead of describing it.
- Label synthetic illustrations as synthetic, and real recordings as real.
- Keep limits visible: synced tracks, listen before export, unsigned builds.

### Don't:

- Don't add accuracy numbers, testimonials or user counts; none exist.
- Don't use mono for anything but measurements and code.
- Don't put feature lists in same-size icon cards.
