#requires -Version 7.0
# Shared by ticket.ps1 and worktrees.ps1. Reservations live in the common Git directory,
# the one place every worktree of this clone already shares.

function Invoke-CoordinationGit([string]$Path, [string[]]$Arguments, [int[]]$AllowedExitCodes = @(0)) {
    $output = & git -C $Path -c core.quotepath=false @Arguments 2>&1
    $code = $LASTEXITCODE
    if ($code -notin $AllowedExitCodes) { throw "Git inspection failed in ${Path}: git $($Arguments -join ' '): $output" }
    return [pscustomobject]@{ Code = $code; Lines = @($output | Where-Object { $_ -is [string] }) }
}

function Get-CoordinationContext([string]$Path) {
    $common = (Invoke-CoordinationGit $Path @('rev-parse', '--path-format=absolute', '--git-common-dir')).Lines[0]
    $gitDirectory = (Invoke-CoordinationGit $Path @('rev-parse', '--absolute-git-dir')).Lines[0]
    $worktrees = @(Get-GitWorktree $Path)
    # Git's own record gives one spelling even when the checkout is reached through a junction.
    $pointer = Join-Path $gitDirectory 'gitdir'
    $root = if (Test-Path -LiteralPath $pointer) {
        [IO.Path]::GetFullPath((Split-Path -Parent ([IO.File]::ReadAllText($pointer).Trim())), $gitDirectory)
    } else { $worktrees[0].Path }
    return [pscustomobject]@{ Root = $root; Store = (Join-Path $common 'cleanslate-claims'); Worktrees = $worktrees }
}

function Get-GitWorktree([string]$Path) {
    $entry = $null
    $primary = $true
    foreach ($line in (Invoke-CoordinationGit $Path @('worktree', 'list', '--porcelain')).Lines) {
        $name, $value = $line -split ' ', 2
        if ($name -eq 'worktree') {
            if ($entry) { $entry }
            $entry = [pscustomobject]@{ Path = [IO.Path]::GetFullPath($value); Head = ''; Branch = ''; Locked = $false; Primary = $primary; Exists = (Test-Path -LiteralPath (Join-Path $value '.git')) }
            $primary = $false
        } elseif ($name -eq 'HEAD') { $entry.Head = $value }
        elseif ($name -eq 'branch') { $entry.Branch = $value -replace '^refs/heads/', '' }
        elseif ($name -eq 'locked') { $entry.Locked = $true }
    }
    if ($entry) { $entry }
}

function Test-SamePath([string]$Left, [string]$Right) {
    $comparison = if ($IsWindows) { [StringComparison]::OrdinalIgnoreCase } else { [StringComparison]::Ordinal }
    return [string]::Equals([IO.Path]::GetFullPath($Left).TrimEnd('\', '/'), [IO.Path]::GetFullPath($Right).TrimEnd('\', '/'), $comparison)
}

function Test-GitAncestor([string]$Path, [string]$Ancestor, [string]$Descendant) {
    return (Invoke-CoordinationGit $Path @('merge-base', '--is-ancestor', $Ancestor, $Descendant) @(0, 1)).Code -eq 0
}

function Get-MainRef([string]$Path) {
    foreach ($ref in @('refs/remotes/origin/main', 'refs/heads/main')) {
        if ((Invoke-CoordinationGit $Path @('show-ref', '--verify', '--quiet', $ref) @(0, 1)).Code -eq 0) { return $ref }
    }
}

# The operating system drops this handle when its process dies, so a crash cannot leave the lock held.
function Enter-ClaimLock([string]$Store, [int]$TimeoutSeconds = 30) {
    New-Item -ItemType Directory -Path $Store -Force | Out-Null
    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    while ($true) {
        try { return [IO.File]::Open((Join-Path $Store '.lock'), 'OpenOrCreate', 'ReadWrite', 'None') }
        catch [IO.IOException] {
            if ([DateTime]::UtcNow -ge $deadline) { throw "Another coordination command still holds the claim lock: $($_.Exception.Message)" }
            Start-Sleep -Milliseconds 50
        }
    }
}

function Write-CoordinationFile([string]$Path, [string]$Text) {
    $temporary = $Path + '.' + [Guid]::NewGuid().ToString('N') + '.tmp'
    try {
        [IO.File]::WriteAllText($temporary, $Text, [Text.UTF8Encoding]::new($false))
        [IO.File]::Move($temporary, $Path, $true)
    } finally { [IO.File]::Delete($temporary) }
}

function Read-Reservation([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    try {
        $value = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json -AsHashtable
        foreach ($key in @('ticket', 'owner', 'worktree', 'branch', 'commit', 'handoff_to')) { if (-not $value.ContainsKey($key)) { throw "missing $key" } }
        if (-not $value.owner -or -not $value.worktree -or $value.commit -notmatch '^[0-9a-f]{40,64}$') { throw 'invalid owner, worktree or commit' }
        return $value
    } catch { throw "Unreadable reservation ${Path}; repair it by hand, it still counts as held: $($_.Exception.Message)" }
}
