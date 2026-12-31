# Distinguish digits in a storage path from Windows error 183

Status: done
Assignee: t3/619d4274-cabf-4730-ae6c-1b7c31436708
Implementation readiness: ready-for-agent
Type: test
Blocked by: none

## Scope

The Windows check on PR #119 found `183` inside the temporary folder name.
Keep the [broken-link diagnostic](136-beta-import-storage-and-inspector-fixes.md) and test it with those digits in a valid path.

## Acceptance

- [x] Reproduce the false failure with a fixed path containing `183`.
- [x] Check the error wording and keep the link, target and error kind checks.
- [x] Run the focused test and the local checks.

## Comments

### 2026-12-31

The old assertion failed on `linked-work-183` with a correct diagnostic.
The same junction passed after the assertion checked `os error 183`.
The full local check passed with 513 tests passed and 29 ignored.
The storage implementation did not change.
