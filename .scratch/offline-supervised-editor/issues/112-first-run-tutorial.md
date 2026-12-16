# First-run tutorial and purchase presentation

Status: claimed
Assignee: Codex
Implementation readiness: ready-for-agent
Type: feature
Blocked by: none
Related: 72

## Scope

Provide a skippable, replayable first-run tutorial covering import, speaker examples, analysis, audition, editing and export. Use concise visual callouts over the interface and examples where real audio or controls are unavailable. Include navigation, progress and reduced-motion support. Closing counts as dismissal. Preserve existing purchase-message preferences; on first use show the tutorial before the optional purchase invitation.

Refresh the purchase presentation with concise, visual copy, a suggested flexible $20 one-time contribution, existing Ko-fi and GitHub Sponsors links, and a clear free continuation. Keep the entire application free. Remotion may be used for explanatory animations where helpful.

## Acceptance

- [ ] First launch, dismissal, replay, navigation, persistence and preference failures are verified.
- [ ] Tutorial explains the real workflow without requiring a project, and works with keyboard, compact layouts and supported themes.
- [ ] Purchase ordering, existing dismissal preferences, links and optional payment are verified.
- [ ] GUI development build and visual review completed; document checks and limitations.

## Results

2026-11-04: Codex resumed the owner's spotlight correction. Ticket remains claimed and unblocked. Replace screenshot-derived positions with actual widget layout bounds, then verify the running development UI. The separate built-in sample recording and remaining first-run acceptance are still open; the existing tour currently uses the open project.

2026-10-31: Owner approved the scope and requested less text and more visual communication. The existing development build launched using the separate GUI development project. Implementation has not started.

2026-10-31: Tutorial pages now draw a static control sketch for each step (workflow, import, speaker example, analysis, audition, gain, export) instead of one shared waveform icon. The tour does not animate. `tutorial_navigation_dismissal_and_replay_preserve_purchase_preference` passed, including a view of every page in dark and light. A fresh GUI window review of those sketches is still open. Do not mark this ticket done until that visual check is recorded.
