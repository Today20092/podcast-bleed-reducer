param(
    [Parameter(Mandatory)][string]$FilePath,
    [string[]]$ArgumentList = @(),
    [string]$WorkingDirectory = (Get-Location).Path,
    [string]$ReceiptPath,
    [ValidateRange(1, 86400)][int]$TimeoutSeconds = 1800,
    # Free memory needed to start beside another project's compiler. A build that runs alone has no memory rule.
    [long]$OverlapFreeBytes = 8GB,
    # How long to wait for a free slot before refusing. The timeout above starts with the command.
    [ValidateRange(0, 86400)][int]$WaitSeconds = 0
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ([Environment]::OSVersion.Platform -ne 'Win32NT') { throw 'The local resource guard requires Windows Job Object containment.' }
if (-not ('CleanSlate.Build.V3.OwnedTask' -as [type])) { Add-Type -Path (Join-Path $PSScriptRoot 'resource-guard.cs') }
$executable = (Get-Command $FilePath -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$WorkingDirectory = (Resolve-Path -LiteralPath $WorkingDirectory).Path
# An inherited string alone never bypasses the lock: verify membership in that live job.
if ([CleanSlate.Build.V3.OwnedTask]::IsContained($env:CLEANSLATE_RESOURCE_JOB)) {
    if ($ReceiptPath) { throw 'Nested guarded work uses the outer task receipt; omit ReceiptPath.' }
    Push-Location -LiteralPath $WorkingDirectory
    try {
        & $executable @ArgumentList
        if ($LASTEXITCODE -ne 0) { throw "Nested guarded command failed ($LASTEXITCODE)." }
    } finally { Pop-Location }
    return
}
if (-not $ReceiptPath) {
    $directory = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'CleanSlate/BuildReceipts'
    $ReceiptPath = Join-Path $directory ((Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [Guid]::NewGuid().ToString('N') + '.json')
}
$ReceiptPath = [IO.Path]::GetFullPath($ReceiptPath)
New-Item -ItemType Directory -Path (Split-Path -Parent $ReceiptPath) -Force | Out-Null
$logPath = [IO.Path]::ChangeExtension($ReceiptPath, '.log')
$diagnosticPath = [IO.Path]::ChangeExtension($ReceiptPath, '.diagnostics.log')
if ((Test-Path -LiteralPath $ReceiptPath) -or (Test-Path -LiteralPath $logPath) -or (Test-Path -LiteralPath $diagnosticPath)) { throw 'Choose a new receipt path; existing evidence is never overwritten.' }
$timer = [Diagnostics.Stopwatch]::StartNew()
$receipt = [ordered]@{
    schema_version=1
    source_commit=(& git -C $WorkingDirectory rev-parse HEAD 2>$null)
    executable=$executable
    executable_sha256=(Get-FileHash -LiteralPath $executable -Algorithm SHA256).Hash.ToLowerInvariant()
    arguments=$ArgumentList
    working_directory=$WorkingDirectory
    log_path=$logPath
    diagnostic_path=$diagnosticPath
    reason='guard-error'
    status='failed'
    exit_code=$null
    process_id=$null
    root_exit_code=$null
    remaining_process_ids=@()
    escaped_process_ids=@()
    stopped_helper_process_ids=@()
    job_limit_flags=$null
    cleanup_verified=$true
    elapsed_seconds=0
    peak_private_bytes=0L
    peak_working_set_bytes=0L
    peak_job_commit_bytes=0L
    minimum_available_physical_bytes=$null
    minimum_available_commit_bytes=$null
    max_active_processes=0
    waited_seconds=0
    policy=@{ timeout_seconds=$TimeoutSeconds }
    competing_processes=@()
    error=$null
}
$mutex = $null; $locked = $false; $task = $null
try {
    $mutex = [Threading.Mutex]::new($false, 'Global\CleanSlate.HeavyTask.v1')
    try { $locked = $mutex.WaitOne([TimeSpan]::FromSeconds($WaitSeconds)) } catch [Threading.AbandonedMutexException] { $locked = $true }
    if (-not $locked) { $receipt.reason='heavy-task-busy'; throw 'Another workspace owns the global heavy-task lock.' }
    while ($true) {
        $memory = [CleanSlate.Build.V3.OwnedTask]::Memory()
        $free = [Math]::Min([long]$memory.AvailablePhysical, [long]$memory.AvailableCommit)
        $receipt.competing_processes=@(Get-Process -Name cargo,rustc,rust-analyzer,link,lld-link,ida,ida64,ghidra -ErrorAction SilentlyContinue | Select-Object Id,ProcessName)
        if (-not $receipt.competing_processes.Count -or $free -ge $OverlapFreeBytes -or $timer.Elapsed.TotalSeconds -ge $WaitSeconds) { break }
        Start-Sleep -Milliseconds 500
    }
    $receipt.minimum_available_physical_bytes=$memory.AvailablePhysical
    $receipt.minimum_available_commit_bytes=$memory.AvailableCommit
    if ($receipt.competing_processes.Count -and $free -lt $OverlapFreeBytes) {
        $receipt.reason='unowned-heavy-process'
        throw ('An existing compiler/analyzer must finish before starting this task: {0:N1} GB is free and overlapping needs {1:N1} GB.' -f ($free / 1GB), ($OverlapFreeBytes / 1GB))
    }
    if ([IO.Path]::GetFileNameWithoutExtension($executable) -ieq 'cargo') {
        & (Join-Path $PSScriptRoot 'shared-cache-worktree.ps1') -CargoExecutable $executable -ArgumentList $ArgumentList -WorkingDirectory $WorkingDirectory
    }
    $task = [CleanSlate.Build.V3.OwnedTask]::new($executable, $ArgumentList, $WorkingDirectory, $logPath)
    $receipt.process_id=$task.ProcessId
    $receipt.waited_seconds=$timer.Elapsed.TotalSeconds
    $timer.Restart()
    while ($true) {
        $sample=$task.Sample(); $memory=[CleanSlate.Build.V3.OwnedTask]::Memory()
        $receipt.remaining_process_ids=@($sample.ProcessIds)
        $receipt.job_limit_flags=$sample.JobLimitFlags
        $remaining = @()
        if ($null -ne $sample.RootExitCode) { $remaining = @($sample.ProcessIds | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue | ForEach-Object ProcessName }) }
        if ($null -ne $sample.RootExitCode -and $null -eq $receipt.root_exit_code) {
            $receipt.root_exit_code=$sample.RootExitCode
            # Persist once before waiting for real descendants, so a stalled run retains evidence.
            Add-Content -LiteralPath $diagnosticPath -Value "Owned root exited: $($sample.RootExitCode); active job processes: $($sample.ActiveProcesses); job PIDs: $($sample.ProcessIds -join ','); names: $($remaining -join ',')"
        }
        # The MSVC linker leaves its telemetry (vctip) running; waiting for it held the lock until timeout. Stop() ends it below.
        # A console host in the job only serves a live console client, here vctip, and exits with it.
        $onlyTelemetry = ($remaining -contains 'vctip') -and -not @($remaining | Where-Object { $_ -notin 'vctip','conhost' }).Count
        $receipt.peak_private_bytes=[Math]::Max($receipt.peak_private_bytes,[long]$sample.PrivateBytes)
        $receipt.peak_working_set_bytes=[Math]::Max($receipt.peak_working_set_bytes,[long]$sample.WorkingSetBytes)
        $receipt.peak_job_commit_bytes=[Math]::Max($receipt.peak_job_commit_bytes,[long]$sample.PeakCommitBytes)
        $receipt.max_active_processes=[Math]::Max($receipt.max_active_processes,[int]$sample.ActiveProcesses)
        $receipt.minimum_available_physical_bytes=[Math]::Min([long]$receipt.minimum_available_physical_bytes,[long]$memory.AvailablePhysical)
        $receipt.minimum_available_commit_bytes=[Math]::Min([long]$receipt.minimum_available_commit_bytes,[long]$memory.AvailableCommit)
        # A descendant outside the job is neither measured nor covered by job cleanup: fail closed and stop it.
        if ($sample.EscapedProcessIds.Count) { $receipt.escaped_process_ids=@($sample.EscapedProcessIds); $receipt.reason='containment-escape'; break }
        if ($timer.Elapsed.TotalSeconds -ge $TimeoutSeconds) { $receipt.reason='timeout'; break }
        if ($onlyTelemetry) { $receipt.stopped_helper_process_ids=@($sample.ProcessIds) }
        if ($sample.ActiveProcesses -eq 0 -or $onlyTelemetry) {
            $receipt.exit_code=$task.ExitCode
            if ($receipt.exit_code -eq 0) { $receipt.reason='completed'; $receipt.status='done' } else { $receipt.reason='command-failed' }
            break
        }
        Start-Sleep -Seconds 1
    }
    if ($receipt.status -ne 'done') { throw "Guarded task stopped: $($receipt.reason)." }
} catch {
    $receipt.error=$_.Exception.Message
    if ($receipt.reason -in @('heavy-task-busy','unowned-heavy-process','timeout')) { $receipt.status='resource-blocked' }
} finally {
    try {
        if ($task) {
            try { $receipt.cleanup_verified=$task.Stop() }
            catch { $receipt.cleanup_verified=$false; $receipt.error=$_.Exception.Message }
            finally { $task.Dispose() }
        }
    } finally {
        if ($locked) { $mutex.ReleaseMutex() }
        if ($mutex) { $mutex.Dispose() }
        $receipt.elapsed_seconds=$timer.Elapsed.TotalSeconds
        $receipt | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $ReceiptPath -Encoding utf8
        Write-Host "Resource receipt: $ReceiptPath"
        if (Test-Path -LiteralPath $logPath) { Get-Content -LiteralPath $logPath -Tail 60 | Write-Host }
    }
}
if (-not $receipt.cleanup_verified) { throw "Owned process cleanup could not be verified. Receipt: $ReceiptPath" }
if ($receipt.status -ne 'done') { throw "$($receipt.error) Receipt: $ReceiptPath" }
