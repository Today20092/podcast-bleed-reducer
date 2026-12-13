#requires -Version 7.0
# Every case uses a disposable repository; no real ticket, reservation or worktree is touched.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$ticketScript = Join-Path $PSScriptRoot 'ticket.ps1'
$worktreeScript = Join-Path $PSScriptRoot 'worktrees.ps1'
$shell = (Get-Process -Id $PID).Path
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('cleanslate-coordination-' + [Guid]::NewGuid().ToString('N'))
$owned = $temporary # The only directory this run may delete; never reassigned from Git output.
$main = Join-Path $temporary 'main'
$tracker = '.scratch/offline-supervised-editor/issues'
$claims = Join-Path $main '.git/cleanslate-claims'

function Assert($Condition, [string]$Message) { if (-not $Condition) { throw $Message } }
function Assert-Throws([scriptblock]$Script, [string]$Pattern) {
    try { & $Script | Out-Null } catch { Assert ($_.Exception.Message -match $Pattern) "Expected '$Pattern', got: $($_.Exception.Message)"; return }
    throw "Expected a failure matching '$Pattern'"
}
function Invoke-Git([string]$Path, [Parameter(ValueFromRemainingArguments)][string[]]$Arguments) {
    $output = & git -C $Path @Arguments 2>&1
    if ($LASTEXITCODE) { throw "git $($Arguments -join ' '): $output" }
    $output
}
function Save-Commit([string]$Path, [string]$Message) { Invoke-Git $Path add . | Out-Null; Invoke-Git $Path commit -q -m $Message | Out-Null }
function Set-Ticket([string]$Path, [int]$Number, [string]$Status, [string]$BlockedBy = 'none', [string]$Newline = "`n") {
    $lines = @("# Fixture $Number", "Status: $Status", 'Readiness: ready-for-agent', "Blocked by: $BlockedBy", '', 'Status: body text stays', '')
    [IO.File]::WriteAllText((Join-Path $Path "$tracker/$('{0:d2}' -f $Number)-fixture.md"), ($lines -join $Newline))
}
function Get-TicketText([string]$Path, [int]$Number) { [IO.File]::ReadAllText((Join-Path $Path "$tracker/$('{0:d2}' -f $Number)-fixture.md")) }
function Invoke-Ticket([string]$Path, [string]$Action, [int]$Number, [hashtable]$Options = @{}) { & $ticketScript $Action $Number -RepositoryRoot $Path @Options }
function New-Worktree([string]$Name, [string]$Base = 'main') {
    $path = Join-Path $temporary $Name
    Invoke-Git $main worktree add -q -b "work/$Name" $path $Base | Out-Null
    $path
}

try {
    New-Item -ItemType Directory -Path (Join-Path $main $tracker) -Force | Out-Null
    Invoke-Git $main init -q -b main | Out-Null
    # Match Git's spelling where the temporary directory is a symlink (macOS) or a short name.
    $main = [IO.Path]::GetFullPath((Invoke-Git $main rev-parse --show-toplevel)); $temporary = Split-Path -Parent $main
    $claims = Join-Path $main '.git/cleanslate-claims'
    foreach ($setting in @('user.name=Fixture', 'user.email=fixture@example.invalid', 'core.autocrlf=false', 'commit.gpgsign=false', 'core.hooksPath=none')) { $key, $value = $setting -split '=', 2; Invoke-Git $main config $key $value | Out-Null }
    Set-Ticket $main 1 'open'
    Set-Ticket $main 2 'open' '1'
    Set-Ticket $main 3 'open' '4 — Named dependency'
    Set-Ticket $main 4 'done'
    Set-Ticket $main 5 'open' 'after the review'
    Set-Ticket $main 6 'claimed'
    foreach ($number in 7..15) { Set-Ticket $main $number 'open' }
    Set-Ticket $main 8 'open' 'none' "`r`n"
    '*.ignored' | Set-Content -LiteralPath (Join-Path $main '.gitignore')
    Save-Commit $main 'Fixture'
    $a = New-Worktree 'a'
    $b = New-Worktree 'b'

    # Dependencies and fail-closed states.
    $states = @{}; foreach ($row in (& $ticketScript status -RepositoryRoot $a)) { $states[$row.Id] = $row.State }
    Assert ($states[1] -eq 'available' -and $states[2] -eq 'blocked' -and $states[3] -eq 'available' -and $states[5] -eq 'invalid' -and $states[6] -eq 'claimed' -and -not $states.ContainsKey(4)) 'Status misread dependencies'
    Assert-Throws { Invoke-Ticket $a claim 2 @{ Owner = 'agent-a' } } 'blocked.*Waiting for 1'
    Assert-Throws { Invoke-Ticket $a claim 5 @{ Owner = 'agent-a' } } "Unclear 'Blocked by'"
    Assert-Throws { Invoke-Ticket $a claim 6 @{ Owner = 'agent-a' } } 'without a reservation'
    Assert-Throws { Invoke-Ticket $a claim 1 @{ Owner = "bad`nname" } } 'unique owner'
    Assert (-not @(Get-ChildItem $claims -Filter '*.json' -ErrorAction SilentlyContinue)) 'A refused claim left a reservation'

    # Race: separate processes in separate worktrees start together; exactly one wins.
    $racers = @(foreach ($number in 1..6) { New-Worktree "race$number" })
    $gate = Join-Path $temporary 'go'
    $racer = Join-Path $temporary 'racer.ps1'
    'param($Ready, $Gate, $Script, $Root, $Owner) New-Item $Ready | Out-Null; while (-not (Test-Path $Gate)) { Start-Sleep -Milliseconds 5 }; & $Script claim 1 -Owner $Owner -RepositoryRoot $Root' | Set-Content -LiteralPath $racer
    $processes = @(foreach ($path in $racers) {
            $name = Split-Path -Leaf $path
            Start-Process $shell -ArgumentList @('-NoProfile', '-File', "`"$racer`"", "`"$temporary/$name.ready`"", "`"$gate`"", "`"$ticketScript`"", "`"$path`"", $name) -PassThru -RedirectStandardOutput "$temporary/$name.out" -RedirectStandardError "$temporary/$name.err"
        })
    foreach ($process in $processes) { [void]$process.Handle }
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    while (@(Get-ChildItem $temporary -Filter '*.ready').Count -lt $racers.Count) { Assert ([DateTime]::UtcNow -lt $deadline) 'Racers did not start'; Start-Sleep -Milliseconds 20 }
    New-Item $gate | Out-Null
    $processes | Wait-Process -Timeout 120
    Assert (@($processes | Where-Object ExitCode -EQ 0).Count -eq 1) "Race winners: $(($processes.ExitCode) -join ',')"
    Assert (@($racers | Where-Object { (Get-TicketText $_ 1) -match '(?m)^Status: claimed' }).Count -eq 1) 'Only the winner may edit Markdown'
    $holder = (Invoke-Ticket $a status 1).Owner
    Assert ($holder -match '^race\d$' -and (Get-TicketText (Join-Path $temporary $holder) 1) -match "(?m)^Assignee: $holder`$") 'Reservation and Markdown disagree about the winner'

    # A process killed while holding the lock does not block later claims.
    $holderScript = Join-Path $temporary 'holder.ps1'
    'param($Library, $Store, $Ready) . $Library; $lock = Enter-ClaimLock $Store; New-Item $Ready | Out-Null; Start-Sleep 300' | Set-Content -LiteralPath $holderScript
    $process = Start-Process $shell -ArgumentList @('-NoProfile', '-File', "`"$holderScript`"", "`"$PSScriptRoot/coordination.ps1`"", "`"$claims`"", "`"$temporary/holder.ready`"") -PassThru
    while (-not (Test-Path "$temporary/holder.ready")) { Assert (-not $process.HasExited) 'Lock holder failed'; Start-Sleep -Milliseconds 20 }
    . "$PSScriptRoot/coordination.ps1"
    Assert-Throws { Enter-ClaimLock $claims 0 } 'still holds the claim lock'
    $process.Kill(); $process.WaitForExit()
    Invoke-Ticket $a claim 7 @{ Owner = 'agent-a' } | Out-Null

    # Interrupted after the reservation but before Markdown: held for others, completed by its owner.
    Set-Ticket $a 7 'open'
    Assert ((Invoke-Ticket $a status 7).Detail -match 'interrupted claim') 'Interrupted claim is not visible'
    $reservationPath = Join-Path $claims 'offline-supervised-editor--0007.json'
    $old = Get-Content $reservationPath -Raw | ConvertFrom-Json -AsHashtable
    $old.updated_utc = '2020-01-01T00:00:00Z'
    $old | ConvertTo-Json | Set-Content $reservationPath
    Assert-Throws { Invoke-Ticket $b claim 7 @{ Owner = 'agent-b' } } 'age never frees'
    Assert-Throws { Invoke-Ticket $b claim 7 @{ Owner = 'agent-a' } } 'from the reserved worktree'
    Invoke-Ticket $a claim 7 @{ Owner = 'agent-a' } | Out-Null
    Assert ((Get-TicketText $a 7) -match '(?m)^Status: claimed\nAssignee: agent-a\n') 'Owner could not finish an interrupted claim'

    # Markdown edits keep CRLF and touch only the header.
    $before = Get-TicketText $a 8
    Invoke-Ticket $a claim 8 @{ Owner = 'agent-a' } | Out-Null
    Assert ((Get-TicketText $a 8) -ceq $before.Replace("Status: open`r`n", "Status: claimed`r`nAssignee: agent-a`r`n")) 'Claim changed unrelated text'
    Invoke-Ticket $a release 8 @{ Owner = 'agent-a' } | Out-Null
    Assert ((Get-TicketText $a 8) -ceq $before -and (Invoke-Ticket $b status 8).State -eq 'available') 'Release did not reopen the ticket'

    # Damaged reservations stay held.
    Invoke-Ticket $a claim 9 @{ Owner = 'agent-a' } | Out-Null
    '{' | Set-Content (Join-Path $claims 'offline-supervised-editor--0009.json')
    Assert-Throws { Invoke-Ticket $b claim 9 @{ Owner = 'agent-b' } } 'Unreadable reservation'
    Remove-Item (Join-Path $claims 'offline-supervised-editor--0009.json')
    Set-Ticket $a 9 'open'

    # Handoff: clean source only, held until the named receiver has the commits.
    Assert-Throws { Invoke-Ticket $a handoff 7 @{ Owner = 'agent-a'; To = 'agent-b' } } 'Commit all work'
    Save-Commit $a 'Claim 7'
    Assert-Throws { Invoke-Ticket $a handoff 7 @{ Owner = 'agent-b'; To = 'agent-c' } } 'reserved by agent-a'
    Assert ((Invoke-Ticket $a handoff 7 @{ Owner = 'agent-a'; To = 'agent-b' }).State -eq 'handoff') 'Handoff was not recorded'
    Assert-Throws { Invoke-Ticket $b claim 7 @{ Owner = 'agent-c' } } 'reserved by agent-a'
    Assert-Throws { Invoke-Ticket $b claim 7 @{ Owner = 'agent-b' } } 'lacks the reserved work'
    Invoke-Git $b merge -q work/a | Out-Null
    Assert ((Invoke-Ticket $b claim 7 @{ Owner = 'agent-b' }).Owner -eq 'agent-b' -and (Get-TicketText $b 7) -match '(?m)^Assignee: agent-b$') 'Receiver did not take ownership'
    Assert-Throws { Invoke-Ticket $a claim 7 @{ Owner = 'agent-a' } } 'reserved by agent-b'
    Save-Commit $b 'Accept 7'

    # Done work stays reserved until main has it; dependants wait for the local Markdown.
    Set-Ticket $b 7 'done'; Save-Commit $b 'Finish 7'
    Assert-Throws { Invoke-Ticket $b release 7 @{ Owner = 'agent-b' } } 'not on main'
    Invoke-Git $main merge -q --no-ff work/b -m 'Merge b' | Out-Null
    Invoke-Ticket $b release 7 @{ Owner = 'agent-b' } | Out-Null
    Assert-Throws { Invoke-Ticket (Join-Path $temporary 'race1') claim 7 @{ Owner = 'late' } } 'elsewhere.*done in refs/heads/main'

    # The owner recovers after its worktree disappears, only with its commits.
    $lost = New-Worktree 'lost'
    Invoke-Ticket $lost claim 10 @{ Owner = 'agent-l' } | Out-Null
    Save-Commit $lost 'Claim 10'
    Invoke-Git $main worktree remove $lost | Out-Null
    $c = New-Worktree 'c'
    Assert-Throws { Invoke-Ticket $c claim 10 @{ Owner = 'agent-c' } } 'reserved by agent-l'
    Assert-Throws { Invoke-Ticket $c claim 10 @{ Owner = 'agent-l' } } 'lacks the reserved work'
    Invoke-Git $c merge -q work/lost | Out-Null
    Assert ((Invoke-Ticket $c claim 10 @{ Owner = 'agent-l' }).Detail.Contains($c)) 'Owner could not recover into a new worktree'

    # Overnight: its unreserved Markdown claim blocks agents, and a reservation blocks its queue.
    Set-Ticket $main 11 'claimed'
    Assert-Throws { Invoke-Ticket $c claim 11 @{ Owner = 'agent-c' } } 'elsewhere'
    Set-Ticket $main 11 'open'
    Invoke-Ticket $c claim 12 @{ Owner = 'agent-c' } | Out-Null
    Set-Ticket $main 99 'done'
    $queuePath = Join-Path $temporary 'queue.json'; $planPath = Join-Path $temporary 'plan.json'
    @{ schema_version = 1; canonical_tracker = $tracker; max_active_tickets = 1; max_heavy_process_trees = 1; requires_before_unattended_execution = @(99); non_executable_umbrellas = @(); tasks = @(foreach ($number in 11, 12) { @{ id = $number; ticket = "$number-fixture.md"; lane = 'desktop'; blocked_by = @() } }) } | ConvertTo-Json -Depth 6 | Set-Content $queuePath
    @{ schema_version = 1; run_id = 'fixture'; workspaces = @{ desktop = @{ path = $main; branch = 'main'; commit = [string](Invoke-Git $main rev-parse HEAD) } }; steps = @(foreach ($number in 11, 12) { @{ ticket_id = $number; commands = @(@{ kind = 'fixture'; operation = 'pass'; evidence_directory = $temporary }) } }) } | ConvertTo-Json -Depth 6 | Set-Content $planPath
    $run = & "$PSScriptRoot/overnight-runner.ps1" -RepositoryRoot $main -QueuePath $queuePath -PlanPath $planPath -StateRoot (Join-Path $temporary 'runs')
    Assert ($run.tasks[0].status -eq 'ready' -and $run.tasks[1].reason -eq 'claimed-other') "Overnight ignored a reservation: $($run.tasks | ConvertTo-Json -Compress)"
    Invoke-Git $main checkout -q -- . | Out-Null

    # Worktrees: each safeguard keeps its worktree; only merged, clean, unowned work can go.
    $finished = New-Worktree 'finished'
    'x' | Set-Content (Join-Path $finished 'finished.txt'); Save-Commit $finished 'Finished work'
    $dirty = New-Worktree 'dirty' 'work/finished'; 'x' | Set-Content (Join-Path $dirty 'untracked.txt')
    $ignored = New-Worktree 'ignored' 'work/finished'; 'x' | Set-Content (Join-Path $ignored 'model.ignored')
    $locked = New-Worktree 'locked' 'work/finished'; Invoke-Git $main worktree lock $locked | Out-Null
    $reserved = New-Worktree 'reserved' 'work/finished'
    $hosted = New-Worktree 't3-0123abcd-0123456789abcdef' 'work/finished'
    $detached = Join-Path $temporary 'detached'; Invoke-Git $main worktree add -q --detach $detached work/finished | Out-Null
    $missing = New-Worktree 'missing' 'work/finished'; Remove-Item -LiteralPath $missing -Recurse -Force
    Assert-Throws { & $worktreeScript cleanup -Path $finished -Apply -RepositoryRoot $main } 'unmerged commits'
    Invoke-Git $main merge -q --no-ff work/finished -m 'Merge finished' | Out-Null
    $fresh = New-Worktree 'fresh'
    Invoke-Ticket $reserved claim 13 @{ Owner = 'agent-r' } | Out-Null; Invoke-Git $reserved checkout -q -- . | Out-Null
    $expected = [ordered]@{ $main = 'primary checkout'; $dirty = '1 uncommitted'; $ignored = 'ignored paths'; $locked = 'locked'; $reserved = 'reserved:.*13 by agent-r'; $hosted = 'host-managed'; $detached = 'detached'; $missing = 'missing directory'; $fresh = 'newly started'; $c = 'unmerged commits' }
    foreach ($path in $expected.Keys) { Assert-Throws { & $worktreeScript cleanup -Path $path -Apply -RepositoryRoot $a } $expected[$path] }
    Assert-Throws { & $worktreeScript cleanup -Path $finished -Apply -RepositoryRoot $finished } 'current worktree'
    Assert-Throws { & $worktreeScript cleanup -Apply -RepositoryRoot $main } 'needs -Path'
    Assert-Throws { & $worktreeScript cleanup -Path $temporary -Apply -RepositoryRoot $main } 'Not a registered worktree'

    # A merge or bisect can leave a clean, merged worktree, so its marker must be the only reason to keep it.
    $merging = New-Worktree 'merging' 'work/finished'; Invoke-Git $merging merge -q --no-ff --no-commit -s ours work/lost | Out-Null
    $bisecting = New-Worktree 'bisecting' 'work/finished'; Invoke-Git $bisecting bisect start | Out-Null
    foreach ($path in $merging, $bisecting) {
        Assert-Throws { & $worktreeScript cleanup -Path $path -Apply -RepositoryRoot $main } ': Git operation in progress$'
        Assert (Test-Path -LiteralPath $path) 'Cleanup removed a worktree with an unfinished Git operation'
    }

    # A separate process holds the real coordinator lock, as an overnight run does.
    $evidence = Join-Path $owned 'coordinator'
    $process = Start-Process $shell -ArgumentList @('-NoProfile', '-File', "`"$PSScriptRoot/fixtures/overnight-command.ps1`"", '-Operation', 'hold-coordinator', '-EvidenceDirectory', "`"$evidence`"") -PassThru
    try {
        while (-not (Test-Path "$evidence/ready.txt")) { Assert (-not $process.HasExited) 'Coordinator fixture failed; is an overnight run active?'; Start-Sleep -Milliseconds 20 }
        Assert-Throws { & $worktreeScript cleanup -Path $finished -Apply -RepositoryRoot $main } 'overnight run is active'
        Assert (Test-Path -LiteralPath $finished) 'Cleanup removed a worktree during an overnight run'
    } finally { if (-not $process.HasExited) { $process.Kill(); $process.WaitForExit() } }

    $count = @(& $worktreeScript status -RepositoryRoot $main).Count
    Assert ((& $worktreeScript cleanup -Path $finished -RepositoryRoot $main).State -eq 'finished' -and (Test-Path $finished)) 'Dry run removed or kept the wrong worktree'
    Assert ((& $worktreeScript cleanup -Path $finished -Apply -RepositoryRoot $main).State -eq 'removed' -and -not (Test-Path $finished)) 'Finished worktree was not removed'
    Invoke-Git $main rev-parse --verify refs/heads/work/finished | Out-Null
    Assert (@(& $worktreeScript status -RepositoryRoot $main).Count -eq $count - 1) 'Cleanup changed another worktree'
    'Ticket and worktree coordination checks passed.'
} finally {
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Recurse -Force }
}
