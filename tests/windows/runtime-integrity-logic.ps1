# Native PowerShell coverage for the runtime integrity fixes: concurrent evidence appends, retention
# beside an armed sibling run, a reused watchman pid, and a Start retry against a live worker. CI runs
# it under Windows PowerShell 5.1 and PowerShell 7.
# Run on macOS or Windows: pwsh -File tests/windows/runtime-integrity-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$runtime = Join-Path $repository 'plugins/nightshift/runtime/windows'
$template = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$hostExecutable = (Get-Process -Id $PID).Path
$failures = New-Object 'System.Collections.Generic.List[string]'
$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-integrity-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root
$sleepers = New-Object 'System.Collections.Generic.List[object]'

Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

# Invoke-Helper <script> <arguments> - one runtime helper in a child of this PowerShell, its exit code
# and every line it wrote. The child inherits this process's environment.
function Invoke-Helper {
    param([Parameter(Mandatory = $true)][string]$Script, [string[]]$Arguments = @())
    $argList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $runtime $Script)) + $Arguments
    $lines = New-Object 'System.Collections.Generic.List[string]'
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        foreach ($item in @(& $hostExecutable @argList 2>&1)) { $lines.Add([string]$item) }
    }
    finally {
        $ErrorActionPreference = $previous
    }
    $code = $LASTEXITCODE
    if ($null -eq $code) { $code = 1 }
    return [pscustomobject]@{ ExitCode = [int]$code; Output = ($lines -join "`n") }
}

# Start-Sleeper [script] - a live process to stand for another program, or for a watchman when a
# script file named watchman.ps1 is given.
function Start-Sleeper {
    param([string]$ScriptFile = '')
    $arguments = @('-NoProfile', '-NonInteractive', '-Command', 'Start-Sleep -Seconds 120')
    if ($ScriptFile.Length -gt 0) { $arguments = @('-NoProfile', '-NonInteractive', '-File', $ScriptFile) }
    $process = Start-Process -FilePath $hostExecutable -ArgumentList $arguments -PassThru
    $sleepers.Add($process)
    Start-Sleep -Milliseconds 500
    return $process
}

function New-Site {
    param([Parameter(Mandatory = $true)][string]$Name, [switch]$Runs)
    $site = Join-Path $root $Name
    $null = New-Item -ItemType Directory -Path (Join-Path $site '.nightshift') -Force
    Copy-Item -LiteralPath $template -Destination (Join-Path $site '.nightshift/rules.json')
    if ($Runs) { [IO.File]::WriteAllText((Join-Path $site '.nightshift/state-version'), "3`n") }
    return $site
}

function Get-Record {
    param([Parameter(Mandatory = $true)][string]$Id)
    return ('{"schemaVersion":1,"id":"' + $Id + '","domain":"lint","sourceClass":"eslint","source":"eslint",' +
        '"scope":"src/","severity":"medium","confidence":"high","impact":"developer","status":"open",' +
        '"ladder":"observed","locator":"src/app.js:3","digest":"abc","firstSeen":"2026-09-01T00:00:00Z",' +
        '"lastChecked":"2026-09-01T00:00:00Z","action":"fix","host":"claude","workTarget":"/repo"}')
}

try {
    # Concurrent evidence appends keep every record they acknowledge.
    $site = New-Site 'concurrent'
    $null = Invoke-Helper 'evidence.ps1' @('-Project', $site, 'init')
    $writers = @()
    foreach ($n in 1..6) {
        $command = "& '" + (Join-Path $runtime 'evidence.ps1') + "' -Project '" + $site + "' append -Record '" + (Get-Record "c$n") + "'; exit `$LASTEXITCODE"
        $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($command))
        $writer = Start-Process -FilePath $hostExecutable -PassThru `
            -ArgumentList @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-EncodedCommand', $encoded) `
            -RedirectStandardOutput (Join-Path $root "append-$n.out") -RedirectStandardError (Join-Path $root "append-$n.err")
        $null = $writer.Handle
        $writers += $writer
    }
    $acknowledged = 0
    foreach ($writer in $writers) {
        $writer.WaitForExit()
        if ($writer.ExitCode -eq 0) { $acknowledged++ }
    }
    $ledger = Join-Path $site '.nightshift/evidence/findings.jsonl'
    $ids = @([IO.File]::ReadAllLines($ledger) | Where-Object { $_.Trim().Length -gt 0 } | ForEach-Object { (ConvertFrom-Json $_).id } | Sort-Object -Unique)
    Expect-True ($acknowledged -eq 6) "six concurrent appends were acknowledged (got $acknowledged)"
    Expect-True ($ids.Count -eq 6) "every acknowledged append is in the ledger (got $($ids.Count): $($ids -join ','))"

    # Retention refuses to delete while any run is armed, the selected one or not.
    $site = New-Site 'retention' -Runs
    foreach ($run in @('a', 'b')) { $null = New-Item -ItemType Directory -Path (Join-Path $site ".nightshift/runs/$run/run") -Force }
    [IO.File]::WriteAllText((Join-Path $site '.nightshift/runs/a/run/.shift-armed'), '')
    $rules = Get-Content -Raw -LiteralPath (Join-Path $site '.nightshift/rules.json') | ConvertFrom-Json
    $rules.retention.archiveDays = 1
    [IO.File]::WriteAllText((Join-Path $site '.nightshift/rules.json'), ($rules | ConvertTo-Json -Depth 20))
    $old = Join-Path $site '.nightshift/archive/2026-01-01'
    $null = New-Item -ItemType Directory -Path $old -Force
    [IO.File]::WriteAllText((Join-Path $old 'receipt.md'), "x`n")
    $then = [DateTime]::new(2026, 1, 1)
    [IO.File]::SetLastWriteTime((Join-Path $old 'receipt.md'), $then)
    [IO.Directory]::SetLastWriteTime($old, $then)
    $env:NIGHTSHIFT_RUN = 'b'
    try { $applied = Invoke-Helper 'retain-history.ps1' @('-Project', $site, '-Apply') }
    finally { Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue }
    Expect-True ($applied.ExitCode -eq 2) "retention apply beside an armed sibling exits 2 (got $($applied.ExitCode): $($applied.Output))"
    Expect-True ($applied.Output.Contains('refuse to delete while the shift is armed (run a)')) "the refusal names the armed run: $($applied.Output)"
    Expect-True (Test-Path -LiteralPath $old) 'the archive survives a refused apply'

    # A watchman pid file counts only when it names a watchman.
    $pidFile = Join-Path $root 'watchman.pid'
    $stranger = Start-Sleeper
    [IO.File]::WriteAllText($pidFile, "$($stranger.Id)`n")
    Expect-True (-not (Test-NSWatchmanHolder (Read-NSWatchmanPidFile $pidFile))) 'a pid file naming another live program is not a watchman'
    $start = $stranger.StartTime.ToUniversalTime().AddSeconds(-30).ToString('o')
    [IO.File]::WriteAllText($pidFile, "$($stranger.Id)`nstart:$start`n")
    Expect-True (-not (Test-NSWatchmanHolder (Read-NSWatchmanPidFile $pidFile))) 'a pid reused since its start time was recorded is not a watchman'
    $fake = Join-Path $root 'fake'
    $null = New-Item -ItemType Directory -Path $fake
    [IO.File]::WriteAllText((Join-Path $fake 'watchman.ps1'), "Start-Sleep -Seconds 120`n")
    $watchman = Start-Sleeper (Join-Path $fake 'watchman.ps1')
    [IO.File]::WriteAllText($pidFile, "$($watchman.Id)`n")
    Expect-True (Test-NSWatchmanHolder (Read-NSWatchmanPidFile $pidFile)) 'a live watchman with no start time recorded still holds its pid file'

    # A Start retry with another branch, while the run's worker is live, is refused and leaves the
    # worker's branch as it was.
    $site = New-Site 'retry' -Runs
    $ns = Join-Path $site '.nightshift'
    $plan = "# Punch List - Dark mode`n`n## Items`n`n- [ ] **1. Do dark mode.**`n"
    $null = New-Item -ItemType Directory -Path (Join-Path $ns 'staging/plans') -Force
    [IO.File]::WriteAllText((Join-Path $ns 'staging/plans/dark-mode.md'), $plan)
    $null = New-Item -ItemType Directory -Path (Join-Path $ns 'runs/dark-mode/run') -Force
    [IO.File]::WriteAllText((Join-Path $ns 'runs/dark-mode/punch-list.md'), $plan)
    [IO.File]::WriteAllText((Join-Path $ns 'runs/dark-mode/run/branch'), "first-branch`n")
    $worker = Start-Sleeper
    $workerStart = $worker.StartTime.ToUniversalTime().ToString('o')
    [IO.File]::WriteAllText((Join-Path $ns 'runs/dark-mode/run/.shift-lease'),
        "test-session`nclaude`n1`n`n$($worker.Id)`n$workerStart`n")
    $retried = Invoke-Helper 'start-run.ps1' @('-Project', $site, '-Plan', 'Dark mode', '-HostName', 'claude', '-Branch', 'other-branch')
    Expect-True ($retried.ExitCode -eq 1) "a retry with another branch is refused (got $($retried.ExitCode): $($retried.Output))"
    Expect-True ($retried.Output.Contains("already works on first-branch (worker pid $($worker.Id))")) "the refusal names the worker's branch and pid: $($retried.Output)"
    Expect-True ((Get-Content -Raw -LiteralPath (Join-Path $ns 'runs/dark-mode/run/branch')).Trim() -ceq 'first-branch') "the worker's branch record is unchanged"
}
finally {
    foreach ($sleeper in $sleepers) { Stop-Process -Id $sleeper.Id -Force -ErrorAction SilentlyContinue }
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "runtime-integrity-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'runtime-integrity-logic passed'
exit 0
