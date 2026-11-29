# Portable PowerShell coverage for the Status fact readers.
# Run on macOS or Windows: pwsh -File tests/windows/status-facts-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ("ns-status-facts-" + [guid]::NewGuid().ToString('N'))
$ns = Join-Path $root '.nightshift'
$null = New-Item -ItemType Directory -Path $ns -Force
try {
    $punch = Join-Path $ns 'punch-list.md'
    [IO.File]::WriteAllText($punch, "## Items`n`n- [x] **P01 - done.**`n`n- [ ] **P02 - the live one.**`n`n  Detail.`n")
    Expect-True ((Get-NSStatusOpenTitle $punch) -ceq 'P02 - the live one.') `
        "the current open item is named (got '$(Get-NSStatusOpenTitle $punch)')"

    [IO.File]::WriteAllText($punch, "## Items`n`n- [x] **P01 - done.**`n")
    Expect-True ([string]::IsNullOrEmpty((Get-NSStatusOpenTitle $punch))) 'a ticked list has no open item'

    $parking = Join-Path $ns 'parking-lot.md'
    [IO.File]::WriteAllText($parking, "# Parking lot`n`n- **First decision.** Body.`n`n- **Second one.**`n")
    Expect-True ((Get-NSStatusEntryCount $parking) -eq 2) 'parked entries are counted'
    $titles = @(Get-NSStatusEntryTitles $parking 0)
    Expect-True ($titles -ccontains 'First decision. Body.') 'the first parked title is taken'
    Expect-True ($titles -ccontains 'Second one.') 'the second parked title is taken'

    $snags = Join-Path $ns 'snag-log.md'
    $body = "# Snag log`n`n"
    foreach ($n in 1..5) { $body += "- **Snag $n.** Detail.`n`n" }
    [IO.File]::WriteAllText($snags, $body)
    $last = @(Get-NSStatusEntryTitles $snags 3)
    Expect-True ($last.Count -eq 3) "only the last three dispositions (got $($last.Count))"
    Expect-True ($last -ccontains 'Snag 5. Detail.') 'the most recent disposition is kept'
    Expect-True (-not ($last -ccontains 'Snag 1. Detail.')) 'the oldest is dropped'

    # The map ships commented out; a template heading is not an opportunity.
    $map = Join-Path $ns 'opportunity-map.md'
    [IO.File]::WriteAllText($map, "# Opportunity map`n`n<!--`n### <title>`nStatus: building`n-->`n")
    Expect-True ((Get-NSStatusOpportunityCounts $map) -ceq 'candidate=0 building=0 shipped=0 rejected=0 parked=0') `
        'the shipped template counts as nothing'
    Expect-True ((@(Get-NSStatusBuilding $map)).Count -eq 0) 'the template has no building entry'

    [IO.File]::WriteAllText($map, @'
<!--
### <title>
Status: building
-->

### Faster cold start
Status: candidate

### Receipts index
Status: building
Phase: build
Next: write the index renderer
Verify remaining: the two fixtures and one native run

### Old idea
Status: rejected
'@)
    Expect-True ((Get-NSStatusOpportunityCounts $map) -ceq 'candidate=1 building=1 shipped=0 rejected=1 parked=0') `
        "real entries are counted (got '$(Get-NSStatusOpportunityCounts $map)')"
    $building = @(Get-NSStatusBuilding $map)
    Expect-True ($building -ccontains ("title`tReceipts index")) 'the building title is reported'
    Expect-True ($building -ccontains ("phase`tbuild")) 'the building phase is reported'
    Expect-True ($building -ccontains ("next`twrite the index renderer")) 'the next action is reported'
    Expect-True ($building -ccontains ("verify remaining`tthe two fixtures and one native run")) `
        'the remaining verification is reported'

    $stop = Join-Path $ns 'STOP'
    Expect-True ([string]::IsNullOrEmpty((Get-NSStatusStopReason $ns))) 'no marker means no reason'
    [IO.File]::WriteAllText($stop, "owner asked for the night to end`n")
    Expect-True ((Get-NSStatusStopReason $ns) -ceq 'owner asked for the night to end') 'the reason is the first line'
    Remove-Item -LiteralPath $stop -Force

    $log = Join-Path $ns 'shift-log.md'
    [IO.File]::WriteAllText($log, @'
- 2026-09-06T10:00:00Z P14 done. Seven commits. The shift ended cleanly after the handoff notes.
2026-09-06 11:00:00 - watchman armed - every 10m
2026-09-06 12:00:00 - watchman: the armed marker is gone - standing down
'@)
    $transitions = @(Get-NSStatusTransitions $log 3)
    Expect-True ((@($transitions | Where-Object { $_ -clike 'watchman armed*' })).Count -eq 1) `
        'an arming is a transition'
    Expect-True ((@($transitions | Where-Object { $_ -clike 'watchman: the armed marker*' })).Count -eq 1) `
        'a stand-down is a transition'
    Expect-True ((@($transitions | Where-Object { $_ -clike '*P14 done*' })).Count -eq 0) `
        'an item summary that merely mentions a handoff is not a transition'

    $deadline = Join-Path $ns 'deadline'
    Expect-True ([string]::IsNullOrEmpty((Get-NSStatusDeadlineRemaining $ns))) 'no deadline reads as nothing'
    [IO.File]::WriteAllText($deadline, [string]((Get-NSUnixTime) + 7500) + "`n")
    Expect-True ((Get-NSStatusDeadlineRemaining $ns) -cmatch '^2h0[0-9]m remaining$') `
        "time remaining is formatted (got '$(Get-NSStatusDeadlineRemaining $ns)')"
    [IO.File]::WriteAllText($deadline, [string]((Get-NSUnixTime) - 60) + "`n")
    Expect-True ((Get-NSStatusDeadlineRemaining $ns) -ceq 'passed') 'a spent deadline reads as passed'
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

# The report says whether a watchman is alive, and warns when an armed shift with open work has
# none, unless the owner switched it off with watchMinutes 0.
$statusHelper = Join-Path $repository 'plugins/nightshift/runtime/windows/status.ps1'
$rulesTemplate = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$watched = Join-Path ([IO.Path]::GetTempPath()) ("ns-status-watchman-" + [guid]::NewGuid().ToString('N'))
function Get-NSStatusReport {
    (& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $statusHelper -Project $watched 2>&1) -join "`n"
}
function Get-NSStatusField {
    param([string]$Text, [string]$Label)
    $match = [regex]::Match($Text, '(?m)^' + [regex]::Escape($Label) + ' (.*?)\r?$')
    if ($match.Success) { return $match.Groups[1].Value }
    return ''
}
try {
    $watchedNs = Join-Path $watched '.nightshift'
    $null = New-Item -ItemType Directory -Path $watchedNs -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $watchedNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $watchedNs 'punch-list.md'), "## Items`n- [ ] **1. open.**`n")
    [IO.File]::WriteAllText((Get-NSLayoutPath $watchedNs 'armed'), '')
    $report = Get-NSStatusReport
    $line = Get-NSStatusField $report 'watchman'
    Expect-True ($line -ceq 'none') "no pid file reads as none (got '$line')"
    Expect-True ((Get-NSStatusField $report 'watchman warning') -match 'nothing is watching it') 'an unwatched armed shift is warned about'
    [IO.File]::WriteAllText((Get-NSLayoutPath $watchedNs 'watchman'), "99999`n")
    $report = Get-NSStatusReport
    $line = Get-NSStatusField $report 'watchman'
    Expect-True ($line -ceq 'stale (pid 99999)') "a dead pid reads as stale (got '$line')"
    Expect-True ((Get-NSStatusField $report 'watchman warning') -match 'nothing is watching it') 'a stale watchman is the same gap'
    [IO.File]::WriteAllText((Get-NSLayoutPath $watchedNs 'watchman'), "$PID`n$(Get-NSProcessStart $PID)`n")
    $report = Get-NSStatusReport
    $line = Get-NSStatusField $report 'watchman'
    Expect-True ($line -ceq "alive (pid $PID)") "a live pid reads as alive (got '$line')"
    Expect-True ([string]::IsNullOrEmpty((Get-NSStatusField $report 'watchman warning'))) 'a live watchman is not warned about'
    Remove-Item -LiteralPath (Get-NSLayoutPath $watchedNs 'watchman') -Force
    $rules = Get-Content -LiteralPath (Join-Path $watchedNs 'rules.json') -Raw | ConvertFrom-Json
    $rules.watchMinutes = 0
    [IO.File]::WriteAllText((Join-Path $watchedNs 'rules.json'), ($rules | ConvertTo-Json -Depth 20))
    $report = Get-NSStatusReport
    Expect-True ([string]::IsNullOrEmpty((Get-NSStatusField $report 'watchman warning'))) 'watchMinutes 0 is not warned about'
}
finally {
    Remove-Item -LiteralPath $watched -Recurse -Force -ErrorAction SilentlyContinue
}

# With two runs, the report lists every run with its state, open item and deadline; named, the run's
# own facts follow.
# New-HelperRun <state-dir> <parent> <item> <pid> - a helper run of <parent> working <item>: its record,
# its armed marker, a lease naming <pid> as its worker, and a worktree record pointing at a folder
# holding the helper's uncommitted work.wip. Returns the helper's name.
function New-HelperRun {
    param([string]$NightshiftDir, [string]$Parent, [string]$Item, [string]$WorkerId)
    $helper = "$Parent-helper-$Item"
    $dir = Join-Path $NightshiftDir "runs/$helper/run"
    $tree = Join-Path (Split-Path -Parent $NightshiftDir) 'helper-worktree'
    $null = New-Item -ItemType Directory -Path $dir, $tree -Force
    [IO.File]::WriteAllText((Join-Path $dir 'helper'), "parent=$Parent`nitem=$Item`n")
    [IO.File]::WriteAllText((Join-Path $dir '.shift-armed'), '')
    [IO.File]::WriteAllText((Join-Path $dir '.shift-lease'), "`nclaude`n1`nnonce1`n$WorkerId`n`n")
    [IO.File]::WriteAllText((Join-Path $tree 'work.wip'), "half done`n")
    [IO.File]::WriteAllText((Join-Path $dir 'shift-worktree'), "path=$tree`nbranch=shift/x-helper-$Item`n")
    return $helper
}

$twoRuns = Join-Path ([IO.Path]::GetTempPath()) ("ns-status-runs-" + [guid]::NewGuid().ToString('N'))
$savedRun = $env:NIGHTSHIFT_RUN
$env:NIGHTSHIFT_RUN = $null
try {
    $runsNs = Join-Path $twoRuns '.nightshift'
    $null = New-Item -ItemType Directory -Path $runsNs -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $runsNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $runsNs 'state-version'), "3`n")
    foreach ($run in @('a', 'b')) {
        $null = New-Item -ItemType Directory -Path (Join-Path $runsNs "runs/$run/run") -Force
        [IO.File]::WriteAllText((Join-Path $runsNs "runs/$run/punch-list.md"), "## Items`n- [ ] **1. $run first.**`n")
        [IO.File]::WriteAllText((Join-Path $runsNs "runs/$run/run/.shift-armed"), '')
    }
    [IO.File]::WriteAllText((Join-Path $runsNs 'runs/a/STOP'), "stopped by owner`n")
    $report = (& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $statusHelper -Project $twoRuns 2>&1) -join "`n"
    Expect-True ((Get-NSStatusField $report 'run a') -ceq 'stopped, open item 1. a first., deadline none (finite list)') "run a line: $report"
    Expect-True ((Get-NSStatusField $report 'run b') -ceq 'armed, open item 1. b first., deadline none (finite list)') "run b line: $report"
    Expect-True ($report -cmatch '(?m)^run none named \(name one with --run for its facts\)\r?$') "no run named: $report"
    $report = (& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $statusHelper -Project $twoRuns -Run b 2>&1) -join "`n"
    Expect-True ($report -cmatch '(?m)^run b\r?$') "the named run: $report"
    Expect-True ((Get-NSStatusField $report 'open item') -ceq '1. b first.') "the named run's open item: $report"

    # Status lists each helper of the run, its item and whether it is running.
    $worker = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-Command', 'Start-Sleep 300') -PassThru
    try {
        $helper = New-HelperRun $runsNs 'a' 'ab12' ([string]$worker.Id)
        $report = (& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $statusHelper -Project $twoRuns -Run a 2>&1) -join "`n"
        Expect-True ((Get-NSStatusField $report 'helper') -ceq "$helper, item ab12, running (pid $($worker.Id)), branch shift/x-helper-ab12") "a running helper: $report"
        $report = (& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $statusHelper -Project $twoRuns -Run b 2>&1) -join "`n"
        Expect-True ([string]::IsNullOrEmpty((Get-NSStatusField $report 'helper'))) "another run lists no helper of a: $report"
    }
    finally { Stop-Process -Id $worker.Id -Force -ErrorAction SilentlyContinue }
    $worker.WaitForExit(5000) | Out-Null
    $report = (& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $statusHelper -Project $twoRuns -Run a 2>&1) -join "`n"
    Expect-True ((Get-NSStatusField $report 'helper') -ceq "$helper, item ab12, not running, branch shift/x-helper-ab12") "a helper whose worker is gone: $report"
    [IO.File]::WriteAllText((Join-Path $runsNs "runs/$helper/run/.ended"), '')
    $report = (& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $statusHelper -Project $twoRuns -Run a 2>&1) -join "`n"
    Expect-True ((Get-NSStatusField $report 'helper') -ceq "$helper, item ab12, ended, branch shift/x-helper-ab12") "an ended helper: $report"
}
finally {
    $env:NIGHTSHIFT_RUN = $savedRun
    Remove-Item -LiteralPath $twoRuns -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "status-facts-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'status-facts-logic passed'
exit 0
