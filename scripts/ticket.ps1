#requires -Version 7.0
<#
.SYNOPSIS
Shows local Markdown tickets and coordinates one owner per ticket across worktrees.
.EXAMPLE
scripts/ticket.ps1 status
scripts/ticket.ps1 claim 94 -Owner t3/6aba04c1
scripts/ticket.ps1 handoff 94 -Owner t3/6aba04c1 -To t3/91c2d0aa
scripts/ticket.ps1 release 94 -Owner t3/91c2d0aa
#>
param(
    [Parameter(Position = 0)][ValidateSet('status', 'claim', 'handoff', 'release')][string]$Action = 'status',
    [Parameter(Position = 1)][ValidateRange(0, 99999)][int]$Id,
    [string]$Owner,
    [string]$To,
    [string]$Tracker = '.scratch/offline-supervised-editor/issues',
    [string]$RepositoryRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$All,
    [switch]$Json
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. "$PSScriptRoot/coordination.ps1"

$context = Get-CoordinationContext $RepositoryRoot
$root = $context.Root
$Tracker = $Tracker.Replace('\', '/').Trim('/')
if ($Tracker -notmatch '^\.scratch/[A-Za-z0-9_-]+/issues$') { throw 'Tracker must be a .scratch/<feature>/issues directory.' }
$trackerPath = Join-Path $root $Tracker
$mainRef = Get-MainRef $root

function Get-Field([string]$Text, [string]$Name) {
    return [regex]::Match($Text, "(?m)^(?:$Name):[ \t]*([^\r\n]*)").Groups[1].Value.Trim()
}
function Get-TicketFile([int]$Number) {
    $files = @(Get-ChildItem -LiteralPath $trackerPath -Filter '*.md' | Where-Object Name -Match "^0*$Number-")
    if ($files.Count -ne 1) { throw "Ticket $Number must resolve to exactly one file in $Tracker; found $($files.Count)." }
    return $files[0].FullName
}
function Get-TicketText([int]$Number) { return [IO.File]::ReadAllText((Get-TicketFile $Number)) }
function Get-ReservationPath([int]$Number) {
    return Join-Path $context.Store ('{0}--{1:d4}.json' -f ($Tracker -split '/')[1], $Number)
}
function Get-UnmetDependency([string]$Text) {
    $value = (Get-Field $Text 'Blocked by') -replace '\s*\([^()]*\)$', '' -replace '^(\d+)\s+—\s.*$', '$1'
    if ($value -eq 'none') { return }
    if ($value -notmatch '^\d+(\s*,\s*\d+)*$') { throw "Unclear 'Blocked by' line; use 'none' or ticket numbers." }
    foreach ($number in $value -split '\s*,\s*') {
        if ((Get-Field (Get-TicketText $number) 'Status') -notin @('done', 'resolved')) { [int]$number }
    }
}

# Ticket versions this worktree has not merged: edits and commits elsewhere since the common history.
function Get-OtherCopy {
    $sources = @($context.Worktrees | Where-Object { $_.Exists -and -not (Test-SamePath $_.Path $root) } | ForEach-Object { @{ Name = $_.Path; Path = $_.Path; Ref = $null; Commit = $_.Head } })
    if ($mainRef) { $sources += @{ Name = $mainRef; Path = $root; Ref = $mainRef; Commit = $mainRef } }
    $head = (Invoke-CoordinationGit $root @('rev-parse', 'HEAD')).Lines[0]
    foreach ($source in $sources) {
        $mergeBase = Invoke-CoordinationGit $root @('merge-base', $head, $source.Commit) @(0, 1)
        # Unrelated history shares nothing, so compare with Git's empty tree.
        $base = if ($mergeBase.Code -eq 0) { $mergeBase.Lines[0] } else { '4b825dc642cb6eb9a060e54bf8d69288fbee4904' }
        $range = @($base) + @($source.Ref | Where-Object { $_ })
        foreach ($file in (Invoke-CoordinationGit $source.Path (@('diff', '--no-ext-diff', '--no-renames', '--diff-filter=d', '--name-only') + $range + @('--', ":(top)$Tracker"))).Lines) {
            if ($file -notmatch '/0*(\d+)-[^/]*\.md$') { continue }
            $number = [int]$Matches[1]
            $text = if ($source.Ref) { (Invoke-CoordinationGit $root @('show', "$($source.Ref):$file")).Lines -join "`n" } else { [IO.File]::ReadAllText((Join-Path $source.Path $file)) }
            [pscustomobject]@{ Id = $number; Source = $source.Name; Status = (Get-Field $text 'Status'); Assignee = (Get-Field $text 'Assignee') }
        }
    }
}

function Get-TicketState([int]$Number, $Copies) {
    $result = [ordered]@{ Id = $Number; State = 'invalid'; Owner = ''; Detail = ''; Title = '' }
    try {
        $text = Get-TicketText $Number
        $result.Title = [regex]::Match($text, '(?m)^# ([^\r\n]*)').Groups[1].Value
        $status = Get-Field $text 'Status'
        $result.Owner = Get-Field $text 'Assignee'
        $reservation = Read-Reservation (Get-ReservationPath $Number)
        $elsewhere = @($Copies | Where-Object { $_.Id -eq $Number -and $_.Status -ne 'open' })
        if ($reservation) {
            $result.State = if ($reservation.handoff_to) { 'handoff' } else { 'claimed' }
            $result.Owner = $reservation.owner
            $result.Detail = "Reserved in $($reservation.worktree) on '$($reservation.branch)'"
            if ($reservation.handoff_to) { $result.Detail += "; offered to $($reservation.handoff_to)" }
            if (-not (Test-Path -LiteralPath $reservation.worktree)) { $result.Detail += '; worktree is missing, the owner can claim again to recover' }
            elseif (Test-SamePath $reservation.worktree $root) {
                if ($status -eq 'open') { $result.Detail += '; interrupted claim, the owner must run claim again' }
                elseif ($status -ne 'claimed') { $result.Detail += "; Markdown says $status, release after it reaches main" }
            }
        } elseif ($status -in @('done', 'resolved', 'superseded', 'deferred')) { $result.State = $status }
        elseif ($status -eq 'claimed') {
            $result.State = 'claimed'
            $result.Detail = 'Markdown claim without a reservation; its owner must reconcile it'
        } elseif ($elsewhere) {
            $result.State = 'elsewhere'
            $result.Owner = $elsewhere[0].Assignee
            $result.Detail = ($elsewhere | ForEach-Object { "$($_.Status) in $($_.Source)" }) -join '; '
        } elseif ($status -ne 'open' -or (Get-Field $text 'Implementation readiness|Readiness') -ne 'ready-for-agent') {
            $result.State = 'not-ready'
            $result.Detail = "Status: $status; Readiness: $(Get-Field $text 'Implementation readiness|Readiness')"
        } else {
            $unmet = @(Get-UnmetDependency $text)
            $result.State = if ($unmet.Count) { 'blocked' } else { 'available' }
            if ($unmet.Count) { $result.Detail = 'Waiting for ' + ($unmet -join ', ') }
        }
    } catch { $result.State = 'invalid'; $result.Detail = $_.Exception.Message }
    return [pscustomobject]$result
}

# Only the first matching header line changes; line endings and the rest of the ticket stay as they are.
function Set-TicketClaim([int]$Number, [string]$Status, [string]$Assignee) {
    $path = Get-TicketFile $Number
    $text = [IO.File]::ReadAllText($path)
    $newline = if ($text.Contains("`r`n")) { "`r`n" } else { "`n" }
    $assigneeLine = [regex]'(?m)^Assignee:[^\r\n]*(\r?\n)?'
    $statusLine = [regex]'(?m)^Status:[^\r\n]*'
    if ($Assignee -and $assigneeLine.IsMatch($text)) { $text = $assigneeLine.Replace($text, "Assignee: $Assignee`$1", 1); $Assignee = '' }
    elseif (-not $Assignee) { $text = $assigneeLine.Replace($text, '', 1) }
    $replacement = "Status: $Status" + $(if ($Assignee) { "${newline}Assignee: $Assignee" })
    Write-CoordinationFile $path $statusLine.Replace($text, $replacement, 1)
}

# A reservation moves to this worktree only when the recorded one is gone and its commits are here.
function Assert-Continuation($Reservation, [switch]$Handoff) {
    if (Test-SamePath $Reservation.worktree $root) { return }
    if (-not $Handoff -and (Test-Path -LiteralPath $Reservation.worktree)) { throw "Run this from the reserved worktree: $($Reservation.worktree)" }
    $tip = $Reservation.commit
    if (-not $Handoff -and $Reservation.branch) {
        $branch = Invoke-CoordinationGit $root @('rev-parse', '--verify', '--quiet', "refs/heads/$($Reservation.branch)") @(0, 1)
        if ($branch.Code -eq 0) { $tip = $branch.Lines[0] }
    }
    if (-not (Test-GitAncestor $root $tip 'HEAD')) { throw "This branch lacks the reserved work at $tip (branch '$($Reservation.branch)'). Merge it first." }
}
function Save-Reservation([string]$ReservedOwner, [string]$HandoffTo) {
    Write-CoordinationFile (Get-ReservationPath $Id) ([ordered]@{
            schema_version = 1; ticket = "$Tracker/$Id"; owner = $ReservedOwner; worktree = $root
            branch = [string]((Invoke-CoordinationGit $root @('branch', '--show-current')).Lines | Select-Object -First 1)
            commit = (Invoke-CoordinationGit $root @('rev-parse', 'HEAD')).Lines[0]
            handoff_to = $HandoffTo; updated_utc = [DateTime]::UtcNow.ToString('o')
        } | ConvertTo-Json)
}

if ($Action -eq 'status') {
    $copies = @(Get-OtherCopy)
    $numbers = if ($Id) { @($Id) } else {
        @(Get-ChildItem -LiteralPath $trackerPath -Filter '*.md' | ForEach-Object { if ($_.Name -match '^0*(\d+)-') { [int]$Matches[1] } } | Sort-Object -Unique)
    }
    $report = @($numbers | ForEach-Object { Get-TicketState $_ $copies } | Where-Object { $All -or $Id -or $_.State -notin @('done', 'resolved', 'superseded', 'deferred') })
    if ($Json) { ConvertTo-Json -InputObject $report -Depth 4 } else { $report }
    return
}

if (-not $Id) { throw "$Action needs a ticket number." }
foreach ($name in @($Owner) + $(if ($Action -eq 'handoff') { @($To) } else { @() })) {
    if ($name -notmatch '\A[A-Za-z0-9][A-Za-z0-9 ._:/@()+-]{0,99}\z') { throw 'Give a unique owner name, such as t3/<thread id> (letters, digits, spaces and ._:/@()+- only).' }
}

$lock = Enter-ClaimLock $context.Store
try {
    $reservation = Read-Reservation (Get-ReservationPath $Id)
    $status = Get-Field (Get-TicketText $Id) 'Status'
    if ($Action -eq 'claim') {
        if ($reservation) {
            $accepting = $reservation.handoff_to -ceq $Owner
            if (-not $accepting -and $reservation.owner -cne $Owner) { throw "Ticket $Id is reserved by $($reservation.owner) in $($reservation.worktree). Ask for a handoff; age never frees a claim." }
            Assert-Continuation $reservation -Handoff:$accepting
            if ($status -notin @('open', 'claimed')) { throw "Ticket $Id says $status in this worktree; nothing to resume." }
        } else {
            $state = Get-TicketState $Id @(Get-OtherCopy)
            if ($state.State -ne 'available') { throw "Ticket $Id is $($state.State) $($state.Owner): $($state.Detail)" }
        }
        # Reservation first: an interruption here leaves the ticket held, and the same claim completes it.
        Save-Reservation $Owner ''
        Set-TicketClaim $Id 'claimed' $Owner
    } else {
        if (-not $reservation) { throw "Ticket $Id has no reservation." }
        if ($reservation.owner -cne $Owner) { throw "Ticket $Id is reserved by $($reservation.owner), not $Owner." }
        Assert-Continuation $reservation
        if ($Action -eq 'handoff') {
            if ($To -ceq $Owner) { throw 'Hand off to a different owner.' }
            if ($status -ne 'claimed') { throw "Ticket $Id says $status; only claimed work can be handed off." }
            if ((Invoke-CoordinationGit $root @('status', '--porcelain', '--untracked-files=all')).Lines.Count) { throw 'Commit all work, including the ticket, before a handoff.' }
            Save-Reservation $Owner $To
        } else {
            if ($status -eq 'claimed') { Set-TicketClaim $Id 'open' '' }
            elseif ($status -ne 'open') {
                $file = [IO.Path]::GetFileName((Get-TicketFile $Id))
                $landed = if ($mainRef) { Invoke-CoordinationGit $root @('show', "${mainRef}:$Tracker/$file") @(0, 128) }
                if (-not $landed -or $landed.Code -ne 0 -or (Get-Field ($landed.Lines -join "`n") 'Status') -ne $status) { throw "Ticket $Id is $status here but not on main. Keep the reservation until the PR merges and main is fetched." }
            }
            [IO.File]::Delete((Get-ReservationPath $Id))
        }
    }
} finally { $lock.Dispose() }
$report = Get-TicketState $Id @(Get-OtherCopy)
if ($Json) { ConvertTo-Json -InputObject $report -Depth 4 } else { $report }
