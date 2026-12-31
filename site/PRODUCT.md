# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Delegated: Astro, static output, deployed to GitHub Pages by GitHub Actions. Chosen because the site is one static page whose release list must rebuild from the GitHub Releases API.

## Users

Podcasters and editors who record several people on separate microphones and hear each voice leak into the other microphones (bleed). They have synchronized multitrack recordings and want a local tool, not a subscription automixer.

## Product

CleanSlate Desktop is a free, open-source (MIT) offline editor. Version 2.0 for Windows finds speaker examples on import and turns down each microphone when its speaker is silent. Editors can listen to the first mix, confirm or correct examples, check what was removed and export one WAV per person. Source recordings are never modified.

Mac and Linux downloads and the current video walkthrough still use 1.0. The [2.0 walkthrough](../ROADMAP.md#usage-video) is planned.

## Mechanism

Supervised ownership: it asks "is this microphone's own person speaking?", not "is there speech?", so it can keep overlap and still remove another person's voice leaking into a microphone.

## Constraints and evidence

- Tracks must already be synchronized; CleanSlate does not align them.
- Results are model estimates; the owner must listen before export. No independent quality benchmarks exist; never claim accuracy figures.
- Windows builds are unsigned; Mac builds are ad-hoc signed and not notarized.
- Smart Gate and Podcast plugins are paused.
- Payment is optional (Ko-fi, GitHub Sponsors); the full app stays free.

## Voice

Plain, factual, first-person from the maker where personal. No hype words, no invented testimonials, users or numbers.

Inferred from the repository README and releases on 2026-12-16; the owner asked for no further questions.
