# Design B workflows and UI framework research

Status: done
Assignee: t3/2e82a31c-762a-400e-be06-b4b9b56984fe
Implementation readiness: ready-for-agent
Type: feature
Blocked by: none

Apply the approved prototype to import, progress, export, shortcuts and
remaining workspace surfaces. Preserve source checks, cancellation, keyboard
dispatch and export safety. Evaluate TanStack against the existing desktop.
Check the native build, focused tests and local suite.

## Verification

2026-12-17 — scripts/check.ps1 -Local passed on fa80d40 with 447 all-target
tests plus one ownership test and 21 ignored. This includes shortcut search,
loaded transport layout, multichannel picking, cancellation and export settings.
git diff --check passed. scripts/gui-dev.ps1 -BuildOnly took 234 s.

Verified the welcome window, keyboard button, grouped shortcut reference
and synthetic two-track export settings on Windows at 1280 × 940. Saved
%LOCALAPPDATA%/CleanSlate/VerifiedBuilds/ticket-135-fa80d40/rust-app.exe
(SHA-256 4E5F7016A2462FFA231C247EE140A6FC07D208AB0F64A2969CCD40F19D651469).
The custom system picker blocked visual automation of the multichannel
dialog. No listening check, live file publication or exhaustive dialog review.
Export retains separate folder selection and confirmation. See
[TanStack assessment](../../../docs/research/2026-12-17-tanstack-desktop.md).
