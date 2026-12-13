#requires -Version 7.0
<#
.SYNOPSIS
Reports every worktree, and removes one finished worktree that no host manages.
.DESCRIPTION
cleanup is a dry run unless -Path names one worktree and -Apply is given. It never forces a
removal, never deletes a branch, and never removes a host-managed worktree.
.EXAMPLE
scripts/worktrees.ps1 status
scripts/worktrees.ps1 cleanup
scripts/worktrees.ps1 cleanup -Path H:/worktrees/finished -Apply
#>
param(
    [Parameter(Position = 0)][ValidateSet('status', 'cleanup')][string]$Action = 'status',
    [string]$Path,
    [switch]$Apply,
    [string]$RepositoryRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$Json
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot/coordination.ps1"
if ($Action -eq 'status' -and ($Path -or $Apply)) { throw '-Path and -Apply belong to cleanup.' }
if ($Apply -and -not $Path) { throw '-Apply needs -Path with one worktree.' }

$context = Get-CoordinationContext $RepositoryRoot

function Get-WorktreeReport {
    $mainRef = Get-MainRef $context.Root
    $mainline = [Collections.Generic.HashSet[string]]::new()
    if ($mainRef) { foreach ($commit in (Invoke-CoordinationGit $context.Root @('rev-list', '--first-parent', $mainRef)).Lines) { [void]$mainline.Add($commit) } }
    $reservations = @(if (Test-Path -LiteralPath $context.Store) { Get-ChildItem -LiteralPath $context.Store -Filter '*.json' | ForEach-Object { Read-Reservation $_.FullName } })
    foreach ($worktree in @(Get-GitWorktree $context.Root)) {
        # Every reason keeps the worktree. Anything that cannot be inspected is a reason too.
        $keep = [Collections.Generic.List[string]]::new()
        $normalized = $worktree.Path.Replace('\', '/')
        $hosted = $normalized -match '/\.(t3|claude|codex)/|/t3-[0-9a-f]{8}-[0-9a-f]+$'
        if ($worktree.Primary) { $keep.Add('primary checkout') }
        if (Test-SamePath $worktree.Path $context.Root) { $keep.Add('current worktree') }
        if ($hosted) { $keep.Add('host-managed; remove it from its host') }
        if ($worktree.Locked) { $keep.Add('locked') }
        foreach ($reservation in $reservations) { if (Test-SamePath $reservation.worktree $worktree.Path) { $keep.Add("reserved: $($reservation.ticket) by $($reservation.owner)") } }
        if (-not $worktree.Exists) { $keep.Add('missing directory') }
        else {
            try {
                $changes = (Invoke-CoordinationGit $worktree.Path @('status', '--porcelain', '--untracked-files=all', '--ignored')).Lines
                $ignored = @($changes | Where-Object { $_.StartsWith('!!') }).Count
                if ($changes.Count - $ignored) { $keep.Add("$($changes.Count - $ignored) uncommitted changes") }
                if ($ignored) { $keep.Add("$ignored ignored paths to review") }
                $gitDirectory = (Invoke-CoordinationGit $worktree.Path @('rev-parse', '--absolute-git-dir')).Lines[0]
                if (@('MERGE_HEAD', 'CHERRY_PICK_HEAD', 'REVERT_HEAD', 'BISECT_LOG', 'rebase-merge', 'rebase-apply') | Where-Object { Test-Path -LiteralPath (Join-Path $gitDirectory $_) }) { $keep.Add('Git operation in progress') }
                if (-not $mainRef) { $keep.Add('no main branch to compare with') }
                elseif (-not (Test-GitAncestor $context.Root $worktree.Head $mainRef)) {
                    $keep.Add("$((Invoke-CoordinationGit $context.Root @('rev-list', '--count', "$mainRef..$($worktree.Head)")).Lines[0]) unmerged commits")
                } elseif (-not $worktree.Branch) { $keep.Add('detached; may be a baseline') }
                # PRs land as merge commits, so a tip on main's own line has no finished work to show.
                elseif ($mainline.Contains($worktree.Head)) { $keep.Add('no merged work; may be newly started') }
            } catch { $keep.Add("inspection failed: $($_.Exception.Message)") }
        }
        [pscustomobject][ordered]@{ State = $(if ($keep.Count) { 'keep' } else { 'finished' }); Branch = $worktree.Branch; Path = $worktree.Path; Reasons = $keep.ToArray() }
    }
}

if ($Apply) {
    $mutex = $null; $coordinatorFree = $false
    $lock = Enter-ClaimLock $context.Store
    try {
        # The overnight coordinator holds this while its plan uses workspaces that hold no reservation.
        $mutex = [Threading.Mutex]::new($false, 'Global\CleanSlate.OvernightCoordinator.v1')
        try { $coordinatorFree = $mutex.WaitOne(0) } catch [Threading.AbandonedMutexException] { $coordinatorFree = $true }
        if (-not $coordinatorFree) { throw 'An overnight run is active; clean up after it ends.' }
        $target = @(Get-WorktreeReport | Where-Object { Test-SamePath $_.Path $Path })
        if ($target.Count -ne 1) { throw "Not a registered worktree: $Path" }
        if ($target[0].State -ne 'finished') { throw "Kept $($target[0].Path): $($target[0].Reasons -join '; ')" }
        [void](Invoke-CoordinationGit $context.Root @('worktree', 'remove', '--', $target[0].Path))
        $target[0].State = 'removed'
        $report = $target
    } finally {
        if ($coordinatorFree) { $mutex.ReleaseMutex() }
        if ($mutex) { $mutex.Dispose() }
        $lock.Dispose()
    }
} else {
    $report = @(Get-WorktreeReport | Where-Object { -not $Path -or (Test-SamePath $_.Path $Path) })
    if ($Path -and -not $report.Count) { throw "Not a registered worktree: $Path" }
}
if ($Json) { ConvertTo-Json -InputObject @($report) -Depth 4 } else { $report }
