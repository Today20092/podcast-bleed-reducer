# Try Tear: random action sequences on the 2.0 engine

Status: done
Assignee: t3/2c4b2849-d06a-4ee3-84f6-ac7b929bbcdf
Implementation readiness: ready-for-agent
Type: test
Blocked by: none

Owner request, 2026-12-30: try [Tear](https://github.com/anomalyco/tear) on CleanSlate 2.0, on the
version with the Blood interface.

## Scope

Test-only. Drive `src/app/engine.rs`, the functions the Blood screens call, with random sequences of
owner actions. Use `tear-pbt` as a development dependency. The owner then asked for
the bug it found to be fixed here (2026-12-30).

## Acceptance criteria

- [x] One property covers examples, sound settings, undo, redo, close and reopen.
- [x] One property compares the analysis on screen with a fresh reopen of the same project.
- [x] Each property is seen to fail on a planted bug.
- [x] The time added to the test suite is recorded, with a keep or drop recommendation.

## Comments

2026-12-30 results, `tear-pbt` v0.4.0 (`5826b5cf`), Windows:

- **Found and fixed:** Reset saved each sound setting as its own undo step, so one Undo brought back only
  the last. Shortest sequence: turn two settings, Reset, Undo. It is pinned in the test.
- After the fix, 6000 random sequences of the first property (seeds 1 to 3) and 400 of the final second
  property (seeds 21 to 24) found nothing else.
- **Planted bugs:** closing without saving a held dial, and an undo that does not refresh the gains, were
  found by random search. An undo of an example that does not start a new analysis was missed in 400
  random sequences, so that sequence is pinned. Random search does not cover everything.
- The first version of the second property missed the gains bug. It now waits and turns sound more often.
- **Cost:** about 2 s and 15 to 25 s in the library tests. Development dependency only; `syn` moved from
  3.0.3 to 3.0.9 in the lockfile because `tear-pbt-macros` needs it.
- **Recommendation:** keep. Tear is three weeks old and comes from a Git tag, not crates.io. If it becomes a
  burden, the pinned sequences can become ordinary tests.

Not covered: the Blood window itself, playback, export and listening.
