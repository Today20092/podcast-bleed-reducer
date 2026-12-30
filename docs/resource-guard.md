# Local Windows execution wrapper

## Memory limits removed — 2026-10-30

The owner upgraded to 40 GB RAM and explicitly requested removal of all memory
guards. [Ticket 111](../.scratch/offline-supervised-editor/issues/111-remove-memory-limits.md)
supersedes every older RAM/commit profile, including the historical 14/8/6,
10/5/4 and 8/3/2.5 GiB instructions. A build that runs alone has no free-memory
launch threshold, running reserve or process/job memory cap. Do not add an
equivalent preflight outside the wrapper.

## Building beside other projects — 2026-12-30

The owner approved one memory rule, for overlap only. While another project's
compiler or analyzer runs, a guarded command starts only with at least 8 GB of
free memory (`-OverlapFreeBytes`, the smaller of free physical and commit memory).
Before this, any other compiler on the PC refused the build.

`check.ps1 -Local` and `gui-dev.ps1` wait up to 30 minutes for a slot
(`-WaitSeconds 1800`) instead of failing. A direct call does not wait unless asked.
The receipt records `waited_seconds`, and the timeout starts with the command.

`scripts/gui-dev.ps1` and `scripts/check.ps1 -Local` still use
`scripts/resource-guard.ps1` for execution coordination. Hosted checks keep their
existing behavior. The pinned toolchain, locked/offline dependencies, shared
Cargo target and incremental compilation are unchanged.

The number of Cargo jobs belongs to the PC, not to this repository: set
`build.jobs` in `~/.cargo/config.toml`, so all projects share the processor.
The scripts pass no `-j`, except `-j 4` where `check.ps1 -Local` links many test
programs: each link takes over 1 GB, and 16 at once used 21 GB on 2026-12-30 and
left the PC 6 MB of free memory. The former `-j1` also held the compiler's code
generation to one core.

## Execution behavior

The wrapper acquires `Global\CleanSlate.HeavyTask.v1`, applies the overlap rule
above, and uses a 30-minute default timeout. It never terminates an
unrelated process or automatically retries a failed command.

The root process is created suspended, assigned to a Windows Job Object and
resumed. Its job has kill-on-close enabled, with no memory-limit flags. Failure to
assign the root fails before execution. A timeout or cancellation stops the
recorded owned job; normal completion waits for its recorded processes to exit.
The one exception is MSVC's telemetry helper `VCTIP.EXE`, which `link.exe` and
`cl.exe` start and which can stay alive for many minutes after a build. Once the
root has exited and only `VCTIP.EXE` job members remain, with any console host
(`conhost.exe`) serving them, the run finishes with the
root's exit code. Cleanup stops those members with the job, and the receipt lists
them in `stopped_helper_process_ids`.
The sequential plugin-host runner retains its 90-second outer timeout and each
host's own 30-second deadline and isolated child cache.

[Ticket 109](../.scratch/offline-supervised-editor/issues/109-resource-guard-completion.md)
found the cause of descendants outside the named job on this machine. The root was
the Microsoft Store (MSIX-packaged) `pwsh.exe`. Windows starts the
non-packaged children of that root, such as rustup, Cargo and rustc, outside the
root's job. A non-packaged parent that launches packaged `pwsh.exe` also gets a
child outside the job. rustup and Cargo do not break containment: with a
non-packaged root, as `scripts/check.ps1` and `scripts/gui-dev.ps1` use
(`cargo`), their descendants stay in the job.

On each one-second sample, the wrapper follows parent links from every recorded
process. It holds a handle to each one, so Windows cannot give that PID to another
project's process and the wrapper cannot mistake it for a descendant. If it finds a descendant
outside the job, it fails with reason `containment-escape`, lists the PIDs in
`escaped_process_ids` and stops them by their held handles. The one exception is
the system console host (`%SystemRoot%/System32/conhost.exe`). Windows starts it
outside the job for each console client, and it exits with that client.
`cleanup_verified` covers job members and these escaped descendants. Detection is
sampled, so it can miss a descendant that starts and exits between two samples.
It also cannot see launches that do not keep the parent link, such as
WMI-brokered processes. Job statistics count job members only. Do not claim a
memory guarantee.

For a PowerShell root, use a non-packaged shell, for example Windows PowerShell
or an MSI/zip install of PowerShell 7:

```powershell
& ./scripts/resource-guard.ps1 -FilePath "$env:SystemRoot/System32/WindowsPowerShell/v1.0/powershell.exe" `
    -ArgumentList @('-NoProfile', '-File', 'C:/path/to/check.ps1') `
    -WorkingDirectory 'C:/path/to/workspace' `
    -ReceiptPath 'C:/logs/check-001.json' -TimeoutSeconds 1800
```

Arguments are passed directly with Windows quoting. Choose a new receipt path;
existing evidence is never overwritten. Defaults are under
`%LOCALAPPDATA%/CleanSlate/BuildReceipts`. Receipts retain source/executable
identity, exit/status, timeout policy, native job flags, observed memory/time,
process accounting and cleanup results. Built artifacts need their own hashes.

A nested call verifies actual membership in the inherited named job before
reusing the outer lock/receipt. It must omit `ReceiptPath`, honors its working
directory and propagates failure. An environment string alone cannot bypass
the lock.

When the root exits before other recorded job members, an adjacent
`.diagnostics.log` records its exit, active count and actual job PIDs. The final
receipt includes `root_exit_code` and `remaining_process_ids`.

`resource-guard.cs` declares its types in a versioned namespace
(`CleanSlate.Build.V3`). A PowerShell process keeps the first copy it loads, so
rename the namespace when a public member changes. Other worktrees can then run
the old and new wrappers in the same process.

## Verification

Run `scripts/test-resource-guard.ps1` and
`scripts/test-resource-guard-completion.ps1`. They verify native job flags have
no memory limits, output/exit propagation, timeout, nested execution, lock
exclusion, controller-death cleanup, delayed-child completion, escaped
descendants and a lingering `VCTIP.EXE` helper. No allocation
stress or low-memory refusal fixture remains. Evidence is retained in fresh
temporary directories.

Earlier measurements remain in historical tickets/research; they are not active
execution requirements. Native listening, publication and private signing retain
their separate acceptance boundaries.
