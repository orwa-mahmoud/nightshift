param(
    [string]$Project = '',
    [string]$Reason = 'stopped by owner',
    [string]$Run = ''
)

# stop-shift.ps1  -  issue a stop-work order. Hardhat stays until clock-out writes ENDED.
#   stop-shift.ps1 -Project DIR [-Reason TEXT] [-Run NAME]
# -Project is required. Does not use the current working directory.
# The shift log line is that reason, or "stopped by owner" when none was given. When the named
# run is a helper, its recorded worker is ended the way a shift ends its helpers, and this command
# waits until that process is gone. A shift's own worker is left to see the stop-work order.

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

if ([string]::IsNullOrWhiteSpace($Project)) {
    [Console]::Error.WriteLine('stop-shift: -Project is required')
    exit 1
}

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

# True once the process has exited, including a zombie this process has not reaped yet.
function Test-NSWorkerExited {
    param([Parameter(Mandatory = $true)][int]$ProcessId)
    if ($ProcessId -le 1) { return $true }
    if (Test-NSWindows) {
        $proc = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
        return ($null -eq $proc -or $proc.HasExited)
    }
    $stat = ((& /bin/ps -o stat= -p $ProcessId 2>$null) | Out-String).Trim()
    return ([string]::IsNullOrEmpty($stat) -or $stat.StartsWith('Z'))
}

# Wait until the recorded worker has exited. A worker that ignores the stop signal is killed
# after a short grace, so the command does not return while that process is still running.
function Wait-NSRecordedWorker {
    param([Parameter(Mandatory = $true)][int]$ProcessId)
    if ($ProcessId -le 1) { return $true }
    if (Test-NSWorkerExited $ProcessId) {
        [Console]::Out.WriteLine("already done: worker $ProcessId was already gone")
        return $true
    }
    $i = 0
    while ($i -lt 20) {
        if (Test-NSWorkerExited $ProcessId) { return $true }
        Start-Sleep -Milliseconds 100
        $i++
    }
    if (Test-NSWindows) {
        $null = & taskkill.exe /T /F /PID $ProcessId 2>&1
    }
    else {
        $pgid = ((& /bin/ps -o pgid= -p $ProcessId 2>$null) | Out-String).Trim()
        if ($pgid -eq "$ProcessId") {
            $null = & /bin/kill -KILL -- "-$ProcessId" 2>&1
        }
        else {
            $null = & /bin/kill -KILL "$ProcessId" 2>&1
        }
    }
    $i = 0
    while ($i -lt 20) {
        if (Test-NSWorkerExited $ProcessId) { return $true }
        Start-Sleep -Milliseconds 100
        $i++
    }
    return $false
}

# When the run is a helper, end its recorded worker the way a shift ends its helpers, and wait
# until that process is gone. A helper whose worker is gone will not clock out, so the run is
# closed. Returns stopped, absent, or unverified.
function Stop-NamedHelperWorker {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Run,
        [Parameter(Mandatory = $true)][string]$ReasonText
    )
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Run
    try { $lease = Read-NSLease $NightshiftDir }
    finally { $env:NIGHTSHIFT_RUN = $saved }
    $workerId = 0
    if ($null -ne $lease -and $lease.ProcessId -match '^[1-9][0-9]*$' -and
        (Test-NSRecordedProcess $lease.ProcessId $lease.Start) -ceq 'Alive') {
        $workerId = [int]$lease.ProcessId
    }
    $state = Stop-NSHelper $NightshiftDir $Run $ReasonText
    if ($state -ceq 'unverified') { return 'unverified' }
    if (@('stopped', 'absent') -ccontains $state) {
        try { Close-NSHelperRun $NightshiftDir $Run }
        catch { return 'unverified' }
    }
    if ($state -cne 'stopped' -or $workerId -le 1) { return $state }
    if (-not (Wait-NSRecordedWorker $workerId)) { return 'unverified' }
    return 'stopped'
}

try {
    $lines = @(Stop-NSShift -Project $Project -Reason $Reason -Run $Run)
}
catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
}
$workerState = ''
$helperRun = ''
try {
    # A workspace that keeps one shift has no helper run to end. A name in the environment is not one.
    if (-not [string]::IsNullOrEmpty([string]$env:NIGHTSHIFT_RUN)) {
        $ctx = Resolve-NSControlWorkspace $Project
        if ((Test-NSLayoutPerRun $ctx.NightshiftDir 'punch-list') -and
            (Get-NSLayoutHelperField $ctx.NightshiftDir ([string]$env:NIGHTSHIFT_RUN) 'parent').Length -gt 0) {
            $helperRun = [string]$env:NIGHTSHIFT_RUN
            $workerState = Stop-NamedHelperWorker $ctx.NightshiftDir $helperRun $Reason
        }
    }
}
catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
}
$lines | ForEach-Object { Write-Output $_ }
if ($workerState -ceq 'absent' -and $helperRun.Length -gt 0) {
    [Console]::Out.WriteLine("already done: helper $helperRun was already stopped")
}
if ($lines -contains 'watchman unverified' -or $workerState -ceq 'unverified') { exit 2 }
exit 0
