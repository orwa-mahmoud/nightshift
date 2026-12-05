# A coordinator that cannot continue moves to the next fallback host.
# Run on macOS or Windows: pwsh -File tests/windows/coordinator-fallback-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$template = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Expect-Equal {
    param($Expected, $Actual, [string]$Message)
    if ([string]$Expected -cne [string]$Actual) {
        $failures.Add("$Message (expected '$Expected', got '$Actual')")
        Write-Host "FAIL: $Message (expected '$Expected', got '$Actual')"
    }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-coord-fallback-' + [guid]::NewGuid().ToString('N'))
$workspace = Join-Path $root 'proj'
$ns = Join-Path $workspace '.nightshift'
$bin = Join-Path $root 'bin'
$null = New-Item -ItemType Directory -Path $ns, $bin -Force
$savedPath = $env:PATH
$env:PATH = $bin + [IO.Path]::PathSeparator + $savedPath

function Write-Rules {
    param([string]$Path, [string]$FallbackHost, [long]$Wait)
    # Built in PowerShell: Windows PowerShell strips the quotes from JSON passed to a native program.
    $rules = [IO.File]::ReadAllText($template) | ConvertFrom-Json
    $fallback = @()
    if (-not [string]::IsNullOrEmpty($FallbackHost)) {
        $fallback = @([pscustomobject]@{ host = $FallbackHost; model = 'gpt-test'; effort = 'low' })
    }
    $rules.workers.coordinator.waitMinutes = $Wait
    $rules.workers.coordinator.fallback = $fallback
    [IO.File]::WriteAllText($Path, (($rules | ConvertTo-Json -Depth 20) + "`n"), $utf8)
}

function Write-Session {
    param([string]$Dir, [string]$HostName, [string]$Transcript)
    $session = Join-Path $Dir '.shift-session'
    [IO.File]::WriteAllText($session, "sid-shift`n$Transcript`n`n`n$HostName`n", $utf8)
}

try {
    Write-Rules (Join-Path $ns 'rules.json') 'codex' 20
    $record = Join-Path $root 'limit.jsonl'
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    [IO.File]::WriteAllText($record, '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Usage limit reached; a short grace allowance remains.]"},"resetsAt":' + ($now + 60) + '}' + "`n", $utf8)
    Write-Session $ns 'claude' $record
    $near = Invoke-NSCoordinatorDecide -NightshiftDir $ns -Workspace $workspace -Verdict 'auto-continue' -Record $record
    Expect-Equal 'stay' $near.Action 'a reset inside the wait stays'

    [IO.File]::WriteAllText($record, '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Usage limit reached; a short grace allowance remains.]"},"resetsAt":2000000000}' + "`n", $utf8)
    $far = Invoke-NSCoordinatorDecide -NightshiftDir $ns -Workspace $workspace -Verdict 'auto-continue' -Record $record
    Expect-Equal 'switch' $far.Action 'a reset later than the wait switches'
    Expect-Equal 'codex' $far.HostName 'the next host is the first fallback entry'
    Expect-Equal 'later' $far.Why 'the switch names a late reset'
    Expect-Equal '2000000000' $far.Reset 'the Claude reset is the resetsAt in the record'

    $codexRecord = Join-Path $root 'codex.jsonl'
    [IO.File]::WriteAllText($codexRecord, '{"type":"event_msg","payload":{"type":"task_complete","turn_id":"synthetic","completed_at":1,"error":{"message":"usage limit","codex_error_info":"usage_limit_exceeded","resets_at":2000000600}}}' + "`n", $utf8)
    Expect-Equal '2000000600' (Get-NSCoordinatorLimitReset 'codex' $codexRecord) 'the Codex reset is the resets_at in the record'

    $cursorRecord = Join-Path $root 'cursor.jsonl'
    [IO.File]::WriteAllText($cursorRecord, '{"resetsAt":2000000000000}' + "`n", $utf8)
    Expect-Equal '2000000000' (Get-NSCoordinatorLimitReset 'cursor' $cursorRecord) 'a Cursor resetsAt is read from the record'
    $agyRecord = Join-Path $root 'agy.txt'
    [IO.File]::WriteAllText($agyRecord, "Try again at Dec 4th, 2033 3:43 PM`n", $utf8)
    Expect-True ((Get-NSCoordinatorLimitReset 'antigravity' $agyRecord) -gt 0) 'an Antigravity reset named in the record is read'

    [IO.File]::WriteAllText($record, '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Usage limit reached; a short grace allowance remains.]"}}' + "`n", $utf8)
    Clear-NSCoordinatorStall $ns
    $waiting = Invoke-NSCoordinatorDecide -NightshiftDir $ns -Workspace $workspace -Verdict 'idle' -Record $record
    Expect-Equal 'hold' $waiting.Action 'an unreported limit waits'
    $stall = Read-NSCoordinatorStall $ns
    Write-NSCoordinatorStall $ns 1 $stall.Refused
    $elapsed = Invoke-NSCoordinatorDecide -NightshiftDir $ns -Workspace $workspace -Verdict 'idle' -Record $record
    Expect-Equal 'switch' $elapsed.Action 'an unreported limit switches once the wait has passed'
    Expect-Equal 'unreported' $elapsed.Why 'the switch names the missing reset'
    Expect-Equal 'none' $elapsed.Reset 'an unreported reset is none'

    Clear-NSCoordinatorStall $ns
    $once = Register-NSCoordinatorRefusal $ns $workspace
    Expect-Equal 'stay' $once.Action 'the first refused revival stays'
    $twice = Register-NSCoordinatorRefusal $ns $workspace
    Expect-Equal 'switch' $twice.Action 'the second refused revival switches'
    Expect-Equal 'refused' $twice.Why 'the switch names the two refusals'

    Write-Rules (Join-Path $ns 'rules.json') '' 20
    Clear-NSCoordinatorStall $ns
    $none = Invoke-NSCoordinatorDecide -NightshiftDir $ns -Workspace $workspace -Verdict 'auto-continue' -Record $record
    Expect-Equal 'stay' $none.Action 'with no fallback a limit never switches'
    $refusedNone = Register-NSCoordinatorRefusal $ns $workspace
    Expect-Equal 'stay' $refusedNone.Action 'with no fallback a refusal never switches'

    $runNs = Join-Path $root 'run-proj/.nightshift'
    $null = New-Item -ItemType Directory -Path (Join-Path $runNs 'runs/plan-a/run') -Force
    [IO.File]::WriteAllText((Join-Path $runNs 'state-version'), "3`n", $utf8)
    Write-Rules (Join-Path $runNs 'rules.json') 'codex' 5
    [IO.File]::WriteAllText((Join-Path $runNs 'runs/plan-a/rules.json'), "{ `"workers`": { `"coordinator`": { `"waitMinutes`": 120 } } }`n", $utf8)
    $runWorkspace = Split-Path -Parent $runNs
    $env:NIGHTSHIFT_RUN = 'plan-a'
    # Ten minutes ahead: the shared 5 minute wait would switch, the run's 120 minute wait stays.
    $betweenRecord = Join-Path $root 'between.jsonl'
    $soon = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 600
    [IO.File]::WriteAllText($betweenRecord, '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Usage limit reached; a short grace allowance remains.]"},"resetsAt":' + $soon + '}' + "`n", $utf8)
    Write-Session $runNs 'claude' $betweenRecord
    $between = Invoke-NSCoordinatorDecide -NightshiftDir $runNs -Workspace $runWorkspace -Verdict 'auto-continue' -Record $betweenRecord
    Expect-Equal 'stay' $between.Action 'a run rules file wait beats the shared wait'
    $env:NIGHTSHIFT_RUN = $null

    $pattern = & (Get-Module Nightshift) { $script:NSReceiptInterruptionPattern }
    $movedLine = 'watchman: moved the coordinator from claude to codex ' + [char]0x2014 + ' the host refused the revival twice ' + [char]0x2014 + ' reset none'
    Expect-True ($movedLine -match $pattern) 'the morning page lists a coordinator move'

    # A checkout, so the launcher can resolve the work target the way a shift does.
    & git -C $workspace init -q
    if (-not (Test-NSWindows)) {
        $shell = (Get-Process -Id $PID).Path
        $shim = @'
#!/bin/sh
exec SHELL "$@"
'@
        $shim = $shim.Replace('SHELL', $shell)
        [IO.File]::WriteAllText((Join-Path $bin 'powershell.exe'), ($shim + "`n"), $utf8)
        & chmod +x (Join-Path $bin 'powershell.exe')
        $stub = @'
#!/bin/sh
echo $$ > 'PIDFILE'
exec sleep 60
'@
        $stub = $stub.Replace('PIDFILE', (Join-Path $ns 'codex.pid'))
        [IO.File]::WriteAllText((Join-Path $bin 'codex'), ($stub + "`n"), $utf8)
        & chmod +x (Join-Path $bin 'codex')
    }
    else {
        [IO.File]::WriteAllText((Join-Path $bin 'codex.cmd'), "@echo worked`r`n@exit /b 0`r`n", $utf8)
    }
    Write-Rules (Join-Path $ns 'rules.json') 'codex' 20
    Write-Session $ns 'claude' $record
    [IO.File]::WriteAllText((Join-Path $ns '.shift-lease'), "old-sid`nclaude`n4`noldnonce`n`n`n", $utf8)
    $moved = Start-NSCoordinatorHost -NightshiftDir $ns -Workspace $workspace -HostName 'codex' -Model 'gpt-test' -Effort 'low' -Why 'later' -Reset '2000000000'
    Expect-True $moved.Ok "the switch starts the next host: $($moved.Message)"
    if ($moved.Ok) {
        $lease = Read-NSLease $ns
        Expect-Equal 'codex' $lease.HostName 'the switch takes the lease for the new host'
        Expect-True ($lease.Generation -gt 4) "the lease generation moved past the old host: $($lease.Generation)"
        Expect-True ($lease.Nonce -cne 'oldnonce') 'the old host nonce no longer matches'
        Expect-True ($moved.Message.Contains('moved the coordinator from claude to codex (gpt-test, low)')) "the notice names both hosts: $($moved.Message)"
        $lot = Get-NSLayoutPath $ns 'parking-lot'
        Expect-True ((Test-Path -LiteralPath $lot) -and ([IO.File]::ReadAllText($lot).Contains('moved the coordinator'))) 'the parking lot records the switch'
    }
    if (Test-Path -LiteralPath (Join-Path $ns 'codex.pid')) {
        $worker = [int](Get-Content -LiteralPath (Join-Path $ns 'codex.pid') -Raw).Trim()
        Stop-Process -Id $worker -Force -ErrorAction SilentlyContinue
    }
    $session = Read-NSSession $ns
    if ($null -ne $session -and $session.ProcessId -match '^[0-9]+$' -and [int]$session.ProcessId -ne $PID) {
        Stop-Process -Id ([int]$session.ProcessId) -Force -ErrorAction SilentlyContinue
    }
}
finally {
    $env:PATH = $savedPath
    $env:NIGHTSHIFT_RUN = $null
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host ($failures.Count.ToString() + ' failure(s)')
    exit 1
}
Write-Host 'coordinator fallback logic ok'
exit 0
