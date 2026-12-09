# Portable PowerShell coverage for the native Start preflight verdicts.
# Run on macOS or Windows: pwsh -File tests/windows/start-preflight-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'fixture-mode.ps1')
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$helper = Join-Path $repository 'plugins/nightshift/runtime/windows/start-preflight.ps1'
$posix = Join-Path $repository 'plugins/nightshift/runtime/start-preflight.sh'
$rulesTemplate = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$hostExecutable = (Get-Process -Id $PID).Path
$failures = New-Object 'System.Collections.Generic.List[string]'

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Invoke-Preflight {
    param(
        [Parameter(Mandatory = $true)][string]$Project,
        [string[]]$Extra = @()
    )
    $argList = @(
        '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
        '-File', $helper, '-Project', $Project
    ) + $Extra
    $outFile = [IO.Path]::GetTempFileName()
    $errFile = [IO.Path]::GetTempFileName()
    try {
        $process = Start-Process -FilePath $hostExecutable -ArgumentList $argList -NoNewWindow -Wait -PassThru `
            -RedirectStandardOutput $outFile -RedirectStandardError $errFile
        return [pscustomobject]@{
            ExitCode = $process.ExitCode
            Stdout = [IO.File]::ReadAllText($outFile)
            Stderr = [IO.File]::ReadAllText($errFile)
        }
    }
    finally {
        Remove-Item -LiteralPath $outFile, $errFile -Force -ErrorAction SilentlyContinue
    }
}

function Get-SiteSnapshot {
    param([Parameter(Mandatory = $true)][string]$Path)
    $lines = New-Object 'System.Collections.Generic.List[string]'
    $root = (Resolve-Path -LiteralPath $Path).Path
    # The rules copy each rules read refreshes is not part of the site.
    foreach ($item in @(Get-ChildItem -LiteralPath $root -Recurse -Force | Where-Object { -not $_.Name.StartsWith('last-rules') } |
            Sort-Object -Property FullName)) {
        $rel = $item.FullName.Substring($root.Length).TrimStart('\', '/')
        if ($item.PSIsContainer) {
            $lines.Add("dir $rel")
        }
        else {
            $lines.Add(('file {0} {1}' -f $rel, [BitConverter]::ToString([IO.File]::ReadAllBytes($item.FullName))))
        }
    }
    return ($lines -join "`n")
}

function New-Site {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [string]$Punch = "## Items`n- [ ] **1. work.**`n"
    )
    $ns = Join-Path $Path '.nightshift'
    $null = New-Item -ItemType Directory -Force -Path $ns
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $ns 'rules.json') -Force
    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'), $Punch)
    & git -C $Path init --quiet
    return $Path
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-start-preflight-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root
try {
    # A clean site arms, and nothing it prints is anything but a verdict.
    $clean = New-Site (Join-Path $root 'clean')
    $cleanRun = Invoke-Preflight $clean @('-HostName', 'claude')
    Expect-True ($cleanRun.ExitCode -eq 0) "clean site arms: $($cleanRun.Stdout) $($cleanRun.Stderr)"
    $cleanLines = @($cleanRun.Stdout -split "`n" | Where-Object { $_ -ne '' })
    Expect-True ($cleanLines.Count -gt 0) 'clean site prints verdicts'
    foreach ($line in $cleanLines) {
        Expect-True ($line -match '^(ok|warn|explain|repair|refuse) ') "every line is a verdict: $line"
    }
    Expect-True ($cleanRun.Stdout.Contains('ok host claude')) 'clean site names the host'
    Expect-True ($cleanRun.Stdout.Contains('ok work-mode repository')) 'clean site resolves repository mode'
    Expect-True ($cleanRun.Stdout.Contains('ok rules readable')) 'clean site reads the rules file'
    Expect-True ($cleanRun.Stdout.Contains('ok punch-list open=1 ticked=0')) 'clean site counts the punch list'
    Expect-True ($cleanRun.Stdout.Contains('ok deadline none (finite list')) 'a finite list needs no clock'
    Expect-True ($cleanRun.Stdout.Contains('ok tree clean - no uncommitted changes in')) "a clean work target reports a clean tree: $($cleanRun.Stdout)"
    Expect-True (-not $cleanRun.Stdout.Contains('gate-baseline')) 'baselineGates is off by default'

    $named = New-Site (Join-Path $root 'named')
    $namedState = Join-Path $named '.nightshift'
    [IO.File]::WriteAllText((Join-Path $namedState 'state-version'), "3`n")
    foreach ($path in @('runs/a/run', 'runs/b/run', 'runs/h/run', 'staging')) {
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $namedState $path)
    }
    $firstPunch = Join-Path $namedState 'runs/a/punch-list.md'
    $stop = Join-Path $namedState 'runs/a/STOP'
    $ended = Join-Path $namedState 'runs/a/run/.ended'
    [IO.File]::WriteAllText($firstPunch, "## Items`n- [ ] First`n- [ ] Second`n")
    [IO.File]::WriteAllText((Join-Path $namedState 'runs/b/punch-list.md'), "## Items`n- [x] Finished`n")
    [IO.File]::WriteAllText((Join-Path $namedState 'runs/h/run/helper'), "parent=a`nitem=zz`n")
    [IO.File]::WriteAllText((Join-Path $namedState 'runs/b/run/.ended'), '')
    [IO.File]::WriteAllText((Join-Path $namedState 'staging/drafting-table.md'), "# Drafting Table`n`n---`n`n- [ ] Staged draft`n")

    $savedRun = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $null
    try {
        $solo = Invoke-Preflight $named @('-HostName', 'codex', '-DryRun')
        Expect-True ($solo.ExitCode -eq 0) "the only open run starts: $($solo.Stdout) $($solo.Stderr)"
        Expect-True ($solo.Stdout.Contains('ok run a: not armed, 2 open')) "the open run is named: $($solo.Stdout)"
        Expect-True ($solo.Stdout.Contains('ok punch-list open=2 ticked=0')) "preflight continues for that run: $($solo.Stdout)"
        Expect-True (-not $solo.Stdout.Contains('ok run b:')) "a finished run is not listed: $($solo.Stdout)"
        Expect-True (-not $solo.Stdout.Contains('ok run h:')) "a helper run is not listed: $($solo.Stdout)"
        Expect-True (-not $solo.Stdout.Contains('refuse run-selection')) "one open run is not a choice: $($solo.Stdout)"

        $null = New-Item -ItemType Directory -Force -Path (Join-Path $namedState 'runs/c/run')
        [IO.File]::WriteAllText((Join-Path $namedState 'runs/c/punch-list.md'), "## Items`n- [ ] Third`n")
        [IO.File]::WriteAllText($stop, "stopped by owner`n")
        [IO.File]::WriteAllText($ended, '')
        $choice = Invoke-Preflight $named @('-HostName', 'codex')
        Expect-True ($choice.ExitCode -eq 1 -and $choice.Stdout.Contains('refuse run-selection')) "run choice is needed: $($choice.Stdout) $($choice.Stderr)"
        Expect-True ($choice.Stdout.Contains('ok run a: stopped, 2 open')) "stopped run count: $($choice.Stdout)"
        Expect-True ($choice.Stdout.Contains('ok run c: not armed, 1 open')) "the second open run is listed: $($choice.Stdout)"
        Expect-True (-not $choice.Stdout.Contains('ok run b:')) "a finished run is not listed: $($choice.Stdout)"
        Expect-True (-not $choice.Stdout.Contains('ok run h:')) "a helper run is not listed: $($choice.Stdout)"
        Expect-True (-not $choice.Stdout.Contains('ok staged')) "staged drafts stay staged: $($choice.Stdout)"
        Expect-True ((Test-Path -LiteralPath $stop) -and (Test-Path -LiteralPath $ended)) 'preflight leaves the stopped run alone until selected'

        $env:NIGHTSHIFT_RUN = 'c'
        $namedOpen = Invoke-Preflight $named @('-HostName', 'codex', '-DryRun')
        Expect-True ($namedOpen.ExitCode -eq 0 -and $namedOpen.Stdout.Contains('ok punch-list open=1 ticked=0')) "a named open run is preflighted: $($namedOpen.Stdout) $($namedOpen.Stderr)"
        Expect-True (-not $namedOpen.Stdout.Contains('refuse run-selection')) "a named run is not a choice: $($namedOpen.Stdout)"
        Expect-True (-not $namedOpen.Stdout.Contains('ok run a:')) "a named run is not listed beside others: $($namedOpen.Stdout)"

        $env:NIGHTSHIFT_RUN = 'b'
        $namedFinished = Invoke-Preflight $named @('-HostName', 'codex', '-DryRun')
        Expect-True ($namedFinished.ExitCode -eq 0 -and $namedFinished.Stdout.Contains('ok punch-list open=0 ticked=1')) "a named finished run stays selected: $($namedFinished.Stdout) $($namedFinished.Stderr)"
        Expect-True (-not $namedFinished.Stdout.Contains('ok run a:')) "naming a finished run does not switch to an open one: $($namedFinished.Stdout)"

        $env:NIGHTSHIFT_RUN = 'a'
        $selected = Invoke-Preflight $named @('-HostName', 'codex', '-DryRun')
        Expect-True ($selected.ExitCode -eq 0 -and $selected.Stdout.Contains('ok punch-list open=2 ticked=0')) "explicit selection is preflighted: $($selected.Stdout) $($selected.Stderr)"

        $env:NIGHTSHIFT_RUN = $null
        [IO.File]::WriteAllText($firstPunch, "## Items`n- [x] Finished`n")
        [IO.File]::WriteAllText((Join-Path $namedState 'runs/c/punch-list.md'), "## Items`n- [x] Finished`n")
        $staged = Invoke-Preflight $named @('-HostName', 'codex')
        Expect-True ($staged.ExitCode -eq 0 -and $staged.Stdout.Contains('ok staged orders=0 drafts=1 plans=0')) "finished runs allow staged work: $($staged.Stdout) $($staged.Stderr)"
    }
    finally { $env:NIGHTSHIFT_RUN = $savedRun }

    # Uncommitted changes with isolation none warn with their counts; the shift still arms.
    $dirty = New-Site (Join-Path $root 'dirty-tree')
    [IO.File]::WriteAllText((Join-Path $dirty 'untracked.txt'), "new`n")
    $dirtyRun = Invoke-Preflight $dirty @('-HostName', 'claude')
    Expect-True ($dirtyRun.ExitCode -eq 0) "a dirty tree still arms: $($dirtyRun.Stdout)"
    Expect-True ($dirtyRun.Stdout.Contains('warn tree 0 modified and 1 untracked path(s) in')) "the dirty tree is counted: $($dirtyRun.Stdout)"

    # baselineGates on: each gate runs once in the work target, and a red one is recorded, not refused.
    $baselinePunch = [string]::Join("`n", @(
            '## Gates', '',
            '- `if (-not (Test-Path .nightshift)) { exit 1 }`',
            '- `exit 3`', '',
            '## Items', '- [ ] **1. work.**', ''))
    $baseline = New-Site (Join-Path $root 'baseline-on') $baselinePunch
    $baselineRules = Join-Path $baseline '.nightshift/rules.json'
    $baselineDoc = Get-Content -Raw -LiteralPath $baselineRules | ConvertFrom-Json
    $baselineDoc | Add-Member -NotePropertyName baselineGates -NotePropertyValue $true -Force
    [IO.File]::WriteAllText($baselineRules, ($baselineDoc | ConvertTo-Json -Depth 20))
    $baselineRun = Invoke-Preflight $baseline @('-HostName', 'claude')
    Expect-True ($baselineRun.ExitCode -eq 0) "a red baseline gate still arms: $($baselineRun.Stdout)"
    Expect-True ($baselineRun.Stdout.Contains('ok gate-baseline green before the shift: if (-not (Test-Path .nightshift)) { exit 1 }')) "a green gate is reported: $($baselineRun.Stdout)"
    Expect-True ($baselineRun.Stdout.Contains('warn gate-baseline red before the shift (exit 3): exit 3')) 'a red gate warns'
    Expect-True ([IO.File]::ReadAllText((Join-Path $baseline '.nightshift/shift-log.md')).Contains('gate-baseline: red before the shift (exit 3): exit 3')) 'the red gate is in the shift log'

    $budgetSite = New-Site (Join-Path $root 'default-budget')
    foreach ($value in @('hard eventually', '', 'soft 30m / 1M tokens, hard 45m / 2M tokens')) {
        $document = Get-Content -Raw -LiteralPath $rulesTemplate | ConvertFrom-Json
        $document.shift | Add-Member -NotePropertyName itemBudget -NotePropertyValue $value -Force
        [IO.File]::WriteAllText((Join-Path $budgetSite '.nightshift/rules.json'), ($document | ConvertTo-Json -Depth 20))
        $budgetRun = Invoke-Preflight $budgetSite
        if ($value -ceq 'hard eventually') {
            Expect-True ($budgetRun.ExitCode -eq 1 -and $budgetRun.Stdout.Contains('refuse rules shift.itemBudget is not a valid budget')) 'a malformed default budget refuses arming'
        }
        else { Expect-True ($budgetRun.ExitCode -eq 0) "a valid or empty default budget arms: $value -> $($budgetRun.Stdout)" }
    }

    # An oversized journal joins the last ended shift's folder, after the log Archive filed there.
    $rotate = New-Site (Join-Path $root 'rotate')
    $filedDir = Join-Path $rotate '.nightshift/archive/2026-09-20'
    $null = New-Item -ItemType Directory -Force -Path $filedDir
    [IO.File]::WriteAllText((Join-Path $filedDir '.shift-id'), "1111222233334444`n")
    [IO.File]::WriteAllText((Join-Path $filedDir 'shift-log.md'), "# Shift Log`na filed line`n")
    [IO.File]::WriteAllText((Join-Path $rotate '.nightshift/.ended'),
        "shiftId=1111222233334444`narchiveRoot=archive`narchiveLayout=date`nshiftName=`narchiveFolder=2026-09-20`n")
    [IO.File]::WriteAllText((Join-Path $rotate '.nightshift/shift-log.md'), "# Shift Log`n" + ('x' * 600000) + "`n")
    $rotateRun = Invoke-Preflight $rotate @('-HostName', 'claude')
    Expect-True ($rotateRun.Stdout.Contains('ok journal rotated to archive/2026-09-20/shift-log.md')) "the journal joins the ended shift's folder: $($rotateRun.Stdout)"
    $filedLines = @([IO.File]::ReadAllLines((Join-Path $filedDir 'shift-log.md')))
    Expect-True ($filedLines.Count -eq 3 -and $filedLines[1] -ceq 'a filed line' -and $filedLines[2].Length -eq 600000) 'the filed log keeps its lines and gains the journal'
    Expect-True ([IO.File]::ReadAllText((Join-Path $rotate '.nightshift/shift-log.md')) -ceq "# Shift Log`n") 'the live journal starts again under its heading'

    # Nothing scaffolded: refuse and name Setup.
    $bare = Join-Path $root 'bare'
    $null = New-Item -ItemType Directory -Path $bare
    $bareRun = Invoke-Preflight $bare
    Expect-True ($bareRun.ExitCode -eq 1) 'a missing site refuses'
    Expect-True ($bareRun.Stdout.Contains('refuse workspace no usable .nightshift/')) 'the missing site is named'
    Expect-True ($bareRun.Stdout.Contains('repair run Nightshift setup in this project')) 'the repair is Setup'

    # Hook bookkeeping alone is not a site; the repair names link-workspace.
    $bookkeeping = Join-Path $root 'bookkeeping-only'
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $bookkeeping '.nightshift/run')
    [IO.File]::WriteAllText((Join-Path $bookkeeping '.nightshift/run/pulse'), '')
    $bookkeepingRun = Invoke-Preflight $bookkeeping
    Expect-True ($bookkeepingRun.ExitCode -eq 1) 'a bookkeeping-only folder refuses'
    Expect-True ($bookkeepingRun.Stdout.Contains('has no Nightshift site')) "the empty site is named: $($bookkeepingRun.Stdout)"
    Expect-True ($bookkeepingRun.Stdout.Contains('repair if the shift lives in another folder, link it from here with ns link-workspace')) 'the repair names link-workspace'

    # No repository anywhere is not blamed on several child repositories.
    $noRepo = Join-Path $root 'no-repo-site'
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $noRepo '.nightshift'), (Join-Path $noRepo 'notes')
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $noRepo '.nightshift/rules.json') -Force
    $noRepoRun = Invoke-Preflight $noRepo
    Expect-True ($noRepoRun.ExitCode -eq 1) 'a site with no repository refuses'
    Expect-True ($noRepoRun.Stdout.Contains('refuse work-target no Git repository at')) "the missing repository is named: $($noRepoRun.Stdout)"
    Expect-True (-not $noRepoRun.Stdout.Contains('several child repositories')) 'no ambiguity is claimed'

    # A paused shift with a spent deadline never gets a silent new budget, and STOP survives.
    $spent = New-Site (Join-Path $root 'spent')
    [IO.File]::WriteAllText((Join-Path $spent '.nightshift/STOP'), "stopped by owner`n")
    [IO.File]::WriteAllText((Join-Path $spent '.nightshift/deadline'), "100`n")
    $spentRun = Invoke-Preflight $spent
    Expect-True ($spentRun.ExitCode -eq 1) 'a spent paused deadline refuses'
    Expect-True ($spentRun.Stdout.Contains('refuse control a paused shift with an expired deadline does not get a silent new budget')) `
        'the expired-budget refusal is verbatim'
    Expect-True ($spentRun.Stdout.Contains('never clear STOP and never invent a time budget')) 'the repair keeps STOP'
    Expect-True (Test-Path -LiteralPath (Join-Path $spent '.nightshift/STOP') -PathType Leaf) 'STOP survives the refusal'

    # Stop-work keeps the live usage folder; a finished shift retires it.
    $keepUsage = New-Site (Join-Path $root 'keep-usage')
    [IO.File]::WriteAllText((Join-Path $keepUsage '.nightshift/STOP'), '')
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $keepUsage '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $keepUsage '.nightshift/usage/marks.tsv'), "arm`n")
    $keepRun = Invoke-Preflight $keepUsage
    Expect-True ($keepRun.ExitCode -eq 0) "stop-work resume keeps going: $($keepRun.Stdout)"
    Expect-True (Test-Path -LiteralPath (Join-Path $keepUsage '.nightshift/usage/marks.tsv') -PathType Leaf) `
        'stop-work resume keeps the live usage folder'
    $retireUsage = New-Site (Join-Path $root 'retire-usage') "## Items`n- [x] **1. work.**`n"
    [IO.File]::WriteAllText((Join-Path $retireUsage '.nightshift/.ended'), '')
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $retireUsage '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $retireUsage '.nightshift/usage/marks.tsv'), "arm`n")
    $retireRun = Invoke-Preflight $retireUsage
    Expect-True ($retireRun.ExitCode -eq 0) "a finished shift still starts: $($retireRun.Stdout)"
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $retireUsage '.nightshift/usage'))) `
        'a finished shift retires usage'

    # A preflight bound to a finished run leaves that run's files byte for byte the same.
    # One bound to an ended run that still has an open item clears that run's markers.
    $savedBound = $env:NIGHTSHIFT_RUN
    try {
        $keepFinished = New-Site (Join-Path $root 'keep-finished') "## Items`n- [x] **1. work.**`n"
        $keepNs = Join-Path $keepFinished '.nightshift'
        [IO.File]::WriteAllText((Join-Path $keepNs 'state-version'), "3`n")
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $keepNs 'runs/done/run/usage'), (Join-Path $keepNs 'runs/other')
        [IO.File]::WriteAllText((Join-Path $keepNs 'runs/done/punch-list.md'), "## Items`n- [x] **1. work.**`n")
        [IO.File]::WriteAllText((Join-Path $keepNs 'runs/other/punch-list.md'), "## Items`n- [ ] **1. other.**`n")
        [IO.File]::WriteAllText((Join-Path $keepNs 'runs/done/run/.ended'), "shiftId=1111222233334444`n")
        [IO.File]::WriteAllText((Join-Path $keepNs 'runs/done/run/.shift-session'), "sid-done`n/tmp/t.jsonl`n`nstart`nclaude`n")
        [IO.File]::WriteAllText((Join-Path $keepNs 'runs/done/run/.shift-armed'), "armed`n")
        [IO.File]::WriteAllText((Join-Path $keepNs 'runs/done/STOP'), "hold`n")
        [IO.File]::WriteAllText((Join-Path $keepNs 'runs/done/run/usage/marks.tsv'), "arm`n")
        [IO.File]::WriteAllText((Join-Path $keepNs 'runs/done/run/.shift-pulse'), "1790380000 sid`n")
        $beforeKeep = Get-SiteSnapshot $keepNs
        $env:NIGHTSHIFT_RUN = 'done'
        $keepFinishedRun = Invoke-Preflight $keepFinished @('-HostName', 'claude')
        Expect-True ($keepFinishedRun.ExitCode -eq 0) "a finished run still passes preflight: $($keepFinishedRun.Stdout) $($keepFinishedRun.Stderr)"
        Expect-True ($keepFinishedRun.Stdout.Contains('ok markers kept')) "a finished run keeps its markers: $($keepFinishedRun.Stdout)"
        Expect-True ((Get-SiteSnapshot $keepNs) -ceq $beforeKeep) 'a finished run is left byte for byte the same'

        $clearOpen = New-Site (Join-Path $root 'clear-ended-open')
        $clearNs = Join-Path $clearOpen '.nightshift'
        [IO.File]::WriteAllText((Join-Path $clearNs 'state-version'), "3`n")
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $clearNs 'runs/open/run')
        [IO.File]::WriteAllText((Join-Path $clearNs 'runs/open/punch-list.md'), "## Items`n- [ ] **1. work.**`n")
        [IO.File]::WriteAllText((Join-Path $clearNs 'runs/open/run/.ended'), "shiftId=1111222233334444`n")
        [IO.File]::WriteAllText((Join-Path $clearNs 'runs/open/run/.shift-armed'), "armed`n")
        [IO.File]::WriteAllText((Join-Path $clearNs 'runs/open/STOP'), "hold`n")
        [IO.File]::WriteAllText((Join-Path $clearNs 'runs/open/run/.shift-session'), "sid-open`n/tmp/t.jsonl`n`nstart`nclaude`n")
        $env:NIGHTSHIFT_RUN = 'open'
        $clearOpenRun = Invoke-Preflight $clearOpen @('-HostName', 'claude')
        Expect-True ($clearOpenRun.ExitCode -eq 0) "an ended run with open items still passes preflight: $($clearOpenRun.Stdout) $($clearOpenRun.Stderr)"
        Expect-True (-not $clearOpenRun.Stdout.Contains('ok markers kept')) "an ended run with open items is not kept: $($clearOpenRun.Stdout)"
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $clearNs 'runs/open/run/.ended'))) 'the ending marker is cleared'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $clearNs 'runs/open/run/.shift-armed'))) 'the armed marker is cleared'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $clearNs 'runs/open/run/.shift-session'))) 'the session marker is cleared'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $clearNs 'runs/open/STOP'))) 'the stop marker is cleared'
    }
    finally { $env:NIGHTSHIFT_RUN = $savedBound }

    # A shift that ended with items open is continued: its readings stay live and the ended shift
    # gets its own copy. A shift that died armed keeps them too, and the gap from its last work is
    # recorded once.
    $continueEnded = New-Site (Join-Path $root 'continue-ended')
    [IO.File]::WriteAllText((Join-Path $continueEnded '.nightshift/.ended'), "shiftId=1111222233334444`n")
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $continueEnded '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $continueEnded '.nightshift/usage/marks.tsv'), "arm`n")
    $null = Invoke-Preflight $continueEnded
    Expect-True ((Test-Path -LiteralPath (Join-Path $continueEnded '.nightshift/usage/marks.tsv') -PathType Leaf) -and
        (Test-Path -LiteralPath (Join-Path $continueEnded '.nightshift/usage-1111222233334444/marks.tsv') -PathType Leaf)) `
        'a shift that ended with items open keeps its readings and copies them for its archive'
    $keepFail = New-Site (Join-Path $root 'usage-keep-fail')
    [IO.File]::WriteAllText((Join-Path $keepFail '.nightshift/.ended'), "shiftId=1111222233334444`n")
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $keepFail '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $keepFail '.nightshift/usage/marks.tsv'), "arm`n")
    Invoke-NSFixtureMode (Join-Path $keepFail '.nightshift') '555'
    try {
        $keepFailRun = Invoke-Preflight $keepFail
    }
    finally { Invoke-NSFixtureMode (Join-Path $keepFail '.nightshift') '755' }
    Expect-True ($keepFailRun.Stdout.Contains('warn usage readings of shift 1111222233334444 could not be kept - ')) `
        "a copy that cannot be written warns ($($keepFailRun.Stdout))"
    $asideFail = New-Site (Join-Path $root 'usage-aside-fail') "## Items`n- [x] **1. work.**`n"
    [IO.File]::WriteAllText((Join-Path $asideFail '.nightshift/.ended'), "shiftId=1111222233334444`n")
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $asideFail '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $asideFail '.nightshift/usage/marks.tsv'), "arm`n")
    Invoke-NSFixtureMode (Join-Path $asideFail '.nightshift') '555'
    try {
        $asideFailRun = Invoke-Preflight $asideFail
    }
    finally { Invoke-NSFixtureMode (Join-Path $asideFail '.nightshift') '755' }
    Expect-True ($asideFailRun.Stdout.Contains('warn usage readings of shift 1111222233334444 could not be set aside - ')) `
        "a move that cannot be written warns ($($asideFailRun.Stdout))"
    $interrupted = New-Site (Join-Path $root 'interrupted')
    [IO.File]::WriteAllText((Join-Path $interrupted '.nightshift/.shift-armed'), '')
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $interrupted '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $interrupted '.nightshift/usage/marks.tsv'), "arm`n")
    [IO.File]::WriteAllText((Join-Path $interrupted '.nightshift/.shift-pulse'), "1790380000 sid`n")
    $null = Invoke-Preflight $interrupted
    $pauses = Join-Path $interrupted '.nightshift/usage/pauses.tsv'
    Expect-True ((Test-Path -LiteralPath $pauses -PathType Leaf) -and
        ([IO.File]::ReadAllText($pauses) -ceq "1790380000`tthe shift broke off here and Start resumed it`n")) `
        'an interrupted shift keeps its readings and records the gap from its last work once'

    # Reset leaves no marker behind. An open item the readings already charge is the same work going
    # on and keeps its readings; readings that charge no open item, or a finished list, retire.
    $resetActive = New-Site (Join-Path $root 'reset-active')
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $resetActive '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $resetActive '.nightshift/usage/marks.tsv'), "1790380000`tarm`t`n")
    [IO.File]::WriteAllText((Join-Path $resetActive '.nightshift/usage/active'), "1. work.`n")
    $resetActiveRun = Invoke-Preflight $resetActive
    Expect-True ($resetActiveRun.ExitCode -eq 0) "a reset shift with an open item starts: $($resetActiveRun.Stdout)"
    Expect-True ((Test-Path -LiteralPath (Join-Path $resetActive '.nightshift/usage/marks.tsv') -PathType Leaf) -and
        @(Get-ChildItem -LiteralPath (Join-Path $resetActive '.nightshift') -Filter 'usage-*').Count -eq 0) `
        'after a Reset an open item being worked keeps its readings'
    $resetMarked = New-Site (Join-Path $root 'reset-marked')
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $resetMarked '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $resetMarked '.nightshift/usage/marks.tsv'),
        "1790380000`tarm`t`n1790380600`t1. work.`tinput=40`tswitch`n")
    $null = Invoke-Preflight $resetMarked
    Expect-True (Test-Path -LiteralPath (Join-Path $resetMarked '.nightshift/usage/marks.tsv') -PathType Leaf) `
        'after a Reset a closed span naming an open item keeps the readings'
    $resetNewList = New-Site (Join-Path $root 'reset-new-list')
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $resetNewList '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $resetNewList '.nightshift/usage/marks.tsv'),
        "1790380000`tarm`t`n1790380600`t9. an item from an earlier list.`tinput=40`ttick`n")
    $null = Invoke-Preflight $resetNewList
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $resetNewList '.nightshift/usage'))) `
        'after a Reset readings that charge no open item retire'
    $resetFinished = New-Site (Join-Path $root 'reset-finished') "## Items`n- [x] **1. work.**`n"
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $resetFinished '.nightshift/usage')
    [IO.File]::WriteAllText((Join-Path $resetFinished '.nightshift/usage/marks.tsv'), "1790380000`tarm`t`n")
    [IO.File]::WriteAllText((Join-Path $resetFinished '.nightshift/usage/active'), "1. work.`n")
    $null = Invoke-Preflight $resetFinished
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $resetFinished '.nightshift/usage'))) `
        'after a Reset a finished list still retires its readings'

    # An open-ended item with no clock refuses instead of inventing hours.
    $walk = New-Site (Join-Path $root 'walkthrough') "## Items`n- [ ] **1. walkthrough.** Ending: open-ended`n"
    $walkRun = Invoke-Preflight $walk
    Expect-True ($walkRun.ExitCode -eq 1) 'an unclocked walkthrough refuses'
    Expect-True ($walkRun.Stdout.Contains('refuse deadline an open-ended item has no clock')) 'the clockless refusal is verbatim'
    Expect-True ($walkRun.Stdout.Contains('never invent a number')) 'the repair sends the owner to Hunt'

    # Stale markers go, and a spent deadline goes with them; a future one stays.
    $stale = New-Site (Join-Path $root 'stale')
    $staleNs = Join-Path $stale '.nightshift'
    foreach ($marker in @('STOP', '.stall', '.notified', '.ended', '.session-end', '.shift-pulse',
            '.mint-failed', '.shift-session', '.shift-armed', '.watchman-tick', '.worker-blocked')) {
        [IO.File]::WriteAllText((Join-Path $staleNs $marker), '')
    }
    [IO.File]::WriteAllText((Join-Path $staleNs 'deadline'), "100`n")
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $staleNs '.lock.d')
    $staleRun = Invoke-Preflight $stale
    Expect-True ($staleRun.ExitCode -eq 0) "stale leftovers do not refuse: $($staleRun.Stdout)"
    foreach ($marker in @('STOP', '.stall', '.notified', '.ended', '.session-end', '.shift-pulse',
            '.mint-failed', '.shift-session', '.shift-armed', '.watchman-tick', '.worker-blocked', '.lock.d', 'deadline')) {
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $staleNs $marker))) "stale $marker is cleared"
    }

    $future = New-Site (Join-Path $root 'future')
    $futureEpoch = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 7200
    [IO.File]::WriteAllText((Join-Path $future '.nightshift/deadline'), "$futureEpoch`n")
    $futureRun = Invoke-Preflight $future
    Expect-True ($futureRun.ExitCode -eq 0) 'a future deadline arms'
    Expect-True ($futureRun.Stdout.Contains("ok deadline $futureEpoch (file")) 'a future deadline is tonight''s plan'
    Expect-True (Test-Path -LiteralPath (Join-Path $future '.nightshift/deadline') -PathType Leaf) 'a future deadline survives'

    # A malformed lease is unowned state: refuse, and never delete it here.
    $lease = New-Site (Join-Path $root 'lease')
    [IO.File]::WriteAllText((Join-Path $lease '.nightshift/.shift-lease'), "sid`nclaude`n1`n")
    $leaseRun = Invoke-Preflight $lease
    Expect-True ($leaseRun.ExitCode -eq 1) 'a malformed lease refuses'
    Expect-True ($leaseRun.Stdout.Contains('refuse lease malformed')) 'the malformed lease is named'
    Expect-True (Test-Path -LiteralPath (Join-Path $lease '.nightshift/.shift-lease') -PathType Leaf) `
        'the refusal leaves the lease on disk'

    # A missing rules file is the shipped template. A broken file still refuses.
    $noRules = New-Site (Join-Path $root 'no-rules')
    $noRulesFile = Join-Path $noRules '.nightshift/rules.json'
    Remove-Item -LiteralPath $noRulesFile -Force
    $noRulesDry = Invoke-Preflight $noRules @('-DryRun')
    Expect-True ($noRulesDry.ExitCode -eq 0) "a dry run with no rules file still arms: $($noRulesDry.Stdout)"
    Expect-True ($noRulesDry.Stdout.Contains('warn rules rules.json is missing - would write it from the shipped template')) `
        'a dry run says it would write the template'
    Expect-True (-not (Test-Path -LiteralPath $noRulesFile)) 'a dry run writes no rules file'
    $noRulesRun = Invoke-Preflight $noRules
    Expect-True ($noRulesRun.ExitCode -eq 0) "missing rules are written and the shift arms: $($noRulesRun.Stdout) $($noRulesRun.Stderr)"
    Expect-True ($noRulesRun.Stdout.Contains('warn rules rules.json is missing - wrote it from the shipped template')) `
        'the repair names the template'
    Expect-True ($noRulesRun.Stdout.Contains('ok rules readable')) 'the written file reads'
    Expect-True ([IO.File]::ReadAllText($noRulesFile) -ceq [IO.File]::ReadAllText($rulesTemplate)) 'the written file is the shipped template'
    Expect-True ([IO.File]::ReadAllText((Join-Path $noRules '.nightshift/shift-log.md')).Contains('rules: rules.json was missing - wrote it from the shipped template')) `
        'the shift log records the repair'

    $rulesDir = New-Site (Join-Path $root 'rules-dir')
    $rulesDirPath = Join-Path $rulesDir '.nightshift/rules.json'
    Remove-Item -LiteralPath $rulesDirPath -Force
    $null = New-Item -ItemType Directory -Path $rulesDirPath
    $rulesDirRun = Invoke-Preflight $rulesDir
    Expect-True ($rulesDirRun.ExitCode -eq 1 -and $rulesDirRun.Stdout.Contains('refuse rules rules.json is missing')) `
        "a rules directory still refuses: $($rulesDirRun.Stdout)"
    Expect-True (Test-Path -LiteralPath $rulesDirPath -PathType Container) 'the directory is left in place'

    $badRules = New-Site (Join-Path $root 'bad-rules')
    [IO.File]::WriteAllText((Join-Path $badRules '.nightshift/rules.json'), "{`n")
    $badRulesRun = Invoke-Preflight $badRules
    Expect-True ($badRulesRun.ExitCode -eq 1) 'broken rules refuse'
    Expect-True ($badRulesRun.Stdout.Contains('refuse rules rules.json is not the accepted shape:')) 'broken rules are named'

    $badPattern = New-Site (Join-Path $root 'bad-pattern')
    $patternRules = Get-Content -Raw -LiteralPath (Join-Path $badPattern '.nightshift/rules.json') | ConvertFrom-Json
    $patternRules.elevation.daemons.pattern = '(unclosed'
    [IO.File]::WriteAllText((Join-Path $badPattern '.nightshift/rules.json'), ($patternRules | ConvertTo-Json -Depth 12))
    $badPatternRun = Invoke-Preflight $badPattern
    Expect-True ($badPatternRun.ExitCode -eq 1) 'an invalid elevation pattern refuses at Start'
    Expect-True ($badPatternRun.Stdout.Contains('elevation.daemons.pattern is not a valid extended regular expression')) `
        "Start names the pattern: $($badPatternRun.Stdout)"

    $emptyPrompt = New-Site (Join-Path $root 'empty-prompt')
    $emptyRules = Get-Content -Raw -LiteralPath (Join-Path $emptyPrompt '.nightshift/rules.json') | ConvertFrom-Json
    $emptyRules.revivalPrompt = ''
    [IO.File]::WriteAllText((Join-Path $emptyPrompt '.nightshift/rules.json'), ($emptyRules | ConvertTo-Json -Depth 12))
    $emptyPromptRun = Invoke-Preflight $emptyPrompt
    Expect-True ($emptyPromptRun.ExitCode -eq 1) 'an empty revivalPrompt refuses'
    Expect-True ($emptyPromptRun.Stdout.Contains('refuse rules revivalPrompt is empty, so the watchman would refuse to arm')) `
        'the empty recovery key is named'

    $noWatch = New-Site (Join-Path $root 'no-watch')
    $noWatchRules = Get-Content -Raw -LiteralPath (Join-Path $noWatch '.nightshift/rules.json') | ConvertFrom-Json
    $noWatchRules.watchMinutes = 0
    $noWatchRules.revivalPrompt = ''
    [IO.File]::WriteAllText((Join-Path $noWatch '.nightshift/rules.json'), ($noWatchRules | ConvertTo-Json -Depth 12))
    $noWatchRun = Invoke-Preflight $noWatch
    Expect-True ($noWatchRun.ExitCode -eq 0) 'watchMinutes 0 needs no recovery keys'
    Expect-True ($noWatchRun.Stdout.Contains('ok watch-minutes 0 (watchman disarmed)')) 'a disarmed watchman is reported'

    # An interrupted install refuses until it is proven recovered.
    $provision = New-Site (Join-Path $root 'provision')
    [IO.File]::WriteAllText((Join-Path $provision '.nightshift/provision-transaction.json'), "{`n")
    $provisionRun = Invoke-Preflight $provision
    Expect-True ($provisionRun.ExitCode -eq 1) 'an unproven install refuses'
    Expect-True ($provisionRun.Stdout.Contains('refuse provision an interrupted install cannot be proven recovered')) `
        'the unproven install is named'
    Expect-True ($provisionRun.Stdout.Contains('ns provision rollback after fixing the target, then Start again')) `
        'the restore instruction survives'

    # A future state-version fails closed and the marker is never rewritten.
    $futureState = New-Site (Join-Path $root 'future-state')
    [IO.File]::WriteAllText((Join-Path $futureState '.nightshift/state-version'), "99`n")
    $futureStateRun = Invoke-Preflight $futureState
    Expect-True ($futureStateRun.ExitCode -eq 1) 'a future state-version refuses'
    Expect-True ($futureStateRun.Stdout.Contains('refuse state-version Nightshift state-version is newer than this plugin supports')) `
        'the newer marker is named'
    Expect-True (([IO.File]::ReadAllText((Join-Path $futureState '.nightshift/state-version'))).Trim() -eq '99') `
        'the newer marker is left alone'

    # Each host gets its own permission-mode note.
    $perms = New-Site (Join-Path $root 'perms')
    $oldConfigDir = $env:CLAUDE_CONFIG_DIR
    $env:CLAUDE_CONFIG_DIR = Join-Path $root 'claude-config'
    $null = New-Item -ItemType Directory -Force -Path $env:CLAUDE_CONFIG_DIR
    $userSettings = Join-Path $env:CLAUDE_CONFIG_DIR 'settings.json'
    try {
        # A run without a worktree: the worker reads the work target's settings and the user settings.
        $permsClaude = Invoke-Preflight $perms @('-HostName', 'claude')
        $permsTarget = ([regex]::Match($permsClaude.Stdout, '(?m)^ok work-target (.+)$')).Groups[1].Value.TrimEnd()
        Expect-True ($permsTarget.Length -gt 0 -and $permsClaude.Stdout.Contains("warn permissions no frictionless grant in $permsTarget/.claude or $userSettings, the settings a headless worker or revival reads")) `
            "Claude with no grant is warned with the settings the worker reads: $($permsClaude.Stdout)"
        [IO.File]::WriteAllText($userSettings, '{"permissions":{"allow":["Bash"]}}')
        $permsUser = Invoke-Preflight $perms @('-HostName', 'claude')
        Expect-True ($permsUser.Stdout.Contains("ok permissions frictionless permissions are granted in $userSettings")) 'a user grant is reported'
        [IO.File]::WriteAllText($userSettings, '{}')
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $perms '.claude')
        [IO.File]::WriteAllText((Join-Path $perms '.claude/settings.local.json'),
            '{"permissions":{"defaultMode":"bypassPermissions"}}')
        $permsGranted = Invoke-Preflight $perms @('-HostName', 'claude')
        Expect-True ($permsGranted.Stdout.Contains('ok permissions frictionless permissions are granted in ')) "a grant is reported: $($permsGranted.Stdout)"
        # Claude Code ignores a project grant in a repository it has not trusted.
        $trustFile = Join-Path $env:CLAUDE_CONFIG_DIR '.claude.json'
        [IO.File]::WriteAllText($trustFile, '{"projects":{"/elsewhere":{"hasTrustDialogAccepted":true}}}')
        $permsUntrusted = Invoke-Preflight $perms @('-HostName', 'claude')
        Expect-True ($permsUntrusted.Stdout -cmatch 'warn permissions the grant in .+settings\.local\.json is ignored: Claude Code has not trusted ') "an untrusted repository's grant is reported ignored: $($permsUntrusted.Stdout)"
        $repoRoot = ([string](& git -C $permsTarget rev-parse --path-format=absolute --git-common-dir)).Trim() -replace '/\.git$', ''
        [IO.File]::WriteAllText($trustFile, (@{ projects = @{ $repoRoot = @{ hasTrustDialogAccepted = $true } } } | ConvertTo-Json -Depth 4))
        $permsTrusted = Invoke-Preflight $perms @('-HostName', 'claude')
        Expect-True ($permsTrusted.Stdout.Contains('ok permissions frictionless permissions are granted in ')) "a trusted repository's grant is reported: $($permsTrusted.Stdout)"
    }
    finally { $env:CLAUDE_CONFIG_DIR = $oldConfigDir }
    $permsCodex = Invoke-Preflight $perms @('-HostName', 'codex')
    Expect-True ($permsCodex.Stdout.Contains('codex -a never -s danger-full-access')) 'Codex gets the unattended spelling'
    $permsCursor = Invoke-Preflight $perms @('-HostName', 'cursor')
    Expect-True ($permsCursor.Stdout.Contains('never passes the IDE conversation id to agent --resume')) `
        'Cursor keeps the IDE id off agent --resume'

    # The bind phase classifies the recorded Codex identity, after the probe and before the watchman.
    $bind = New-Site (Join-Path $root 'bind')
    [IO.File]::WriteAllText((Join-Path $bind '.nightshift/.shift-session'),
        "019624f3-6a41-7a6f-9f1e-3a8f0b2c4d5e`n/tmp/r.jsonl`n`n`ncodex`n")
    $bindOk = Invoke-Preflight $bind @('-Phase', 'bind')
    Expect-True ($bindOk.ExitCode -eq 0) "a resumable Codex id continues: $($bindOk.Stdout)"
    Expect-True ($bindOk.Stdout.Contains('ok codex-identity resumable')) 'a resumable Codex id is named'
    [IO.File]::WriteAllText((Join-Path $bind '.nightshift/.shift-session'),
        "thread_abc123`n/tmp/r.jsonl`n`n`ncodex`n")
    [IO.File]::WriteAllText((Join-Path $bind '.nightshift/.shift-armed'), '')
    [IO.File]::WriteAllText((Join-Path $bind '.nightshift/.shift-lease'), "lease`n")
    $bindRefuse = Invoke-Preflight $bind @('-Phase', 'bind')
    Expect-True ($bindRefuse.ExitCode -eq 1) 'a ChatGPT thread handle refuses the unattended start'
    Expect-True ($bindRefuse.Stdout.Contains('refuse codex-identity unsupported')) 'the unsupported identity is named'
    Expect-True ($bindRefuse.Stdout.Contains('before the watchman or item work')) 'the stop point is named'
    # The refused start is taken back in the same process: no marker, no session claim, no lease.
    Expect-True ($bindRefuse.Stdout.Contains('ok disarmed')) "the refused start is taken back: $($bindRefuse.Stdout)"
    foreach ($marker in @('.shift-armed', '.shift-session', '.shift-lease')) {
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $bind ".nightshift/$marker"))) "the refused start leaves no $marker"
    }
    Expect-True ((Get-Content -Raw -LiteralPath (Join-Path $bind '.nightshift/shift-log.md')).Contains('start: refused at bind (session-identity)')) 'the refusal is logged'

    # Two Nightshift copies answering one session are refused at bind and named by Doctor.
    $module = Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1'
    $copySid = '019624f3-6a41-7a6f-9f1e-3a8f0b2c4d5e'
    $copyRoots = @()
    foreach ($pair in @(@('directory-copy', '0.25.3'), @('marketplace-copy', '0.28.0'))) {
        $copyRoot = Join-Path $root $pair[0]
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $copyRoot '.codex-plugin')
        [IO.File]::WriteAllText((Join-Path $copyRoot '.codex-plugin/plugin.json'), "{`n  `"name`": `"nightshift`",`n  `"version`": `"$($pair[1])`"`n}`n")
        $copyRoots += (Resolve-Path -LiteralPath $copyRoot).Path
    }
    $copies = New-Site (Join-Path $root 'copies')
    $copiesNs = Join-Path $copies '.nightshift'
    [IO.File]::WriteAllText((Join-Path $copiesNs '.shift-session'), "$copySid`n/tmp/r.jsonl`n`n`ncodex`n")
    foreach ($copyRoot in $copyRoots) {
        & $hostExecutable -NoProfile -NonInteractive -Command "Import-Module '$module' -Force -DisableNameChecking; Add-NSHookCopyNote '$copiesNs' codex '$copySid' '$copyRoot'"
    }
    $copiesRun = Invoke-Preflight $copies @('-Phase', 'bind')
    Expect-True ($copiesRun.ExitCode -eq 1) "two copies refuse the start: $($copiesRun.Stdout)"
    Expect-True ($copiesRun.Stdout.Contains('ok disarmed')) "the start two copies refused is taken back: $($copiesRun.Stdout)"
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $copiesNs '.shift-session'))) 'the refused start leaves no session claim'
    Expect-True ($copiesRun.Stdout.Contains("refuse copies 2 Nightshift copies answer this codex session: $($copyRoots[0]) (0.25.3) and $($copyRoots[1]) (0.28.0)")) "both copies are named: $($copiesRun.Stdout)"
    $doctorScript = Join-Path $repository 'plugins/nightshift/runtime/windows/doctor.ps1'
    $doctorOut = & $hostExecutable -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $doctorScript -Project $copies 2>&1 | Out-String
    Expect-True ($doctorOut.Contains("2 Nightshift copies answered one codex session: $($copyRoots[0]) (0.25.3) and $($copyRoots[1]) (0.28.0) - disable the extra copy in this host's plugin settings")) "Doctor names both copies: $doctorOut"

    # The dry run reports and touches nothing.
    $dry = New-Site (Join-Path $root 'dry')
    [IO.File]::WriteAllText((Join-Path $dry '.nightshift/STOP'), '')
    $beforeDry = @(Get-ChildItem -LiteralPath (Join-Path $dry '.nightshift') -Recurse -Force |
            ForEach-Object { $_.FullName } | Sort-Object)
    $dryRun = Invoke-Preflight $dry @('-DryRun')
    Expect-True ($dryRun.Stdout.Contains('ok markers dry-run')) 'the dry run says so'
    $afterDry = @(Get-ChildItem -LiteralPath (Join-Path $dry '.nightshift') -Recurse -Force |
            ForEach-Object { $_.FullName } | Sort-Object)
    Expect-True (($beforeDry -join '|') -eq ($afterDry -join '|')) 'the dry run leaves the site byte-identical'

    # The two helpers ship together and print the same ASCII sentences.
    Expect-True (Test-Path -LiteralPath $posix -PathType Leaf) 'the POSIX helper ships beside the Windows twin'
    $helperBytes = [IO.File]::ReadAllBytes($helper)
    Expect-True (-not ($helperBytes | Where-Object { $_ -gt 127 })) 'the Windows twin is ASCII only'
    # The POSIX helper's verdicts, with the host checks it runs from hosts/<host>.sh.
    $hostChecks = Get-ChildItem -LiteralPath (Join-Path (Split-Path -Parent (Split-Path -Parent $posix)) 'hosts') -Filter '*.sh'
    $posixText = (@($posix) + @($hostChecks.FullName) | ForEach-Object { [IO.File]::ReadAllText($_) }) -join "`n"
    # The Windows helper's verdicts, with the host checks it runs from hosts/<host>.ps1.
    $hostBehaviours = Get-ChildItem -LiteralPath (Join-Path (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $helper))) 'hosts') -Filter '*.ps1'
    $helperText = (@($helper) + @($hostBehaviours.FullName) | ForEach-Object { [IO.File]::ReadAllText($_) }) -join "`n"
    foreach ($phrase in @(
            'workspace no usable .nightshift/ at',
            'control a paused shift with an expired deadline does not get a silent new budget',
            'deadline an open-ended item has no clock',
            'provision an interrupted install cannot be proven recovered',
            'watch-minutes 0 (watchman disarmed)',
            'codex-identity resumable',
            'snapshot start-defaults recorded for shift',
            'snapshot none recorded - the gate cannot hold this shift to the list it armed with',
            'snapshot composed - this shift keeps the policy it was composed with',
            'snapshot none recorded - the punch list has no open item to hold a shift to',
            'snapshot dry-run - nothing recorded')) {
        Expect-True ($posixText.Contains($phrase)) "the POSIX helper keeps: $phrase"
        Expect-True ($helperText.Contains($phrase)) "the Windows twin keeps: $phrase"
    }

    # A plain Start records tonight's snapshot itself, in its own phase right before arming, with the
    # digests of the list it arms with. The preflight phase records none.
    Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
    $snap = New-Site (Join-Path $root 'snapshot')
    $preRun = Invoke-Preflight $snap @('-HostName', 'claude')
    Expect-True ($preRun.ExitCode -eq 0 -and -not $preRun.Stdout.Contains('ok snapshot')) 'the preflight itself records no snapshot'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path (Join-Path $snap '.nightshift') 'shift-policy.json'))) `
        'the preflight leaves no policy behind'
    $snapRun = Invoke-Preflight $snap @('-Phase', 'snapshot')
    Expect-True ($snapRun.ExitCode -eq 0) "snapshot site arms: $($snapRun.Stdout) $($snapRun.Stderr)"
    Expect-True ($snapRun.Stdout -match 'ok snapshot start-defaults recorded for shift [0-9a-f]{16}') `
        "a plain Start records a snapshot: $($snapRun.Stdout)"
    $snapNs = Join-Path $snap '.nightshift'
    $snapPolicy = Join-Path $snapNs 'shift-policy.json'
    Expect-True (Test-Path -LiteralPath $snapPolicy -PathType Leaf) 'the snapshot file exists'
    if (Test-Path -LiteralPath $snapPolicy -PathType Leaf) {
        $doc = [IO.File]::ReadAllText($snapPolicy) | ConvertFrom-Json
        Expect-True ($doc.source -ceq 'start-defaults') 'the snapshot says who wrote it'
        Expect-True ($doc.verificationLevel -ceq 'none' -and $doc.toolingPolicy -ceq 'auto-add') `
            'the snapshot keeps the values the resolved view showed'
        Expect-True ($null -eq $doc.deadlineEpoch) 'a finite list records no deadline'
        $snapPunch = Join-Path $snapNs 'punch-list.md'
        Expect-True ($doc.contractDigest -ceq (Get-NSPunchContractDigest $snapPunch)) 'the contract digest is the list armed with'
        Expect-True ($doc.itemsDigest -ceq (Get-NSPunchItemsDigest $snapPunch)) 'the items digest is the list armed with'
    }

    # A plain Start records the verification level and tooling policy the owner saved. Mirrors the
    # Bash case in tests/start-preflight.bats.
    foreach ($row in @(@('fast', 'none'), @('balanced', 'final'), @('strict', 'per-item'), @('custom', 'custom'))) {
        $savedSite = New-Site (Join-Path $root ('snapshot-saved-' + $row[0]))
        $savedRules = Join-Path (Join-Path $savedSite '.nightshift') 'rules.json'
        $rulesDoc = [IO.File]::ReadAllText($savedRules) | ConvertFrom-Json
        $rulesDoc.shift.verificationProfile = $row[0]
        $rulesDoc.shift.toolingPolicy = 'review-missing'
        [IO.File]::WriteAllText($savedRules, ($rulesDoc | ConvertTo-Json -Depth 20))
        $savedRun = Invoke-Preflight $savedSite @('-Phase', 'snapshot')
        Expect-True ($savedRun.ExitCode -eq 0) "saved-profile site arms: $($savedRun.Stdout) $($savedRun.Stderr)"
        $savedDoc = [IO.File]::ReadAllText((Join-Path (Join-Path $savedSite '.nightshift') 'shift-policy.json')) | ConvertFrom-Json
        Expect-True ($savedDoc.verificationLevel -ceq $row[1] -and $savedDoc.toolingPolicy -ceq 'review-missing') `
            "a plain Start records the saved $($row[0]) profile: $($savedDoc.verificationLevel) $($savedDoc.toolingPolicy)"
    }

    # A notes folder has no repository toolchain to add, so its snapshot keeps existing tools.
    $artifactSnap = New-Site (Join-Path $root 'snapshot-artifact')
    Write-NSWorkMode -Workspace $artifactSnap -Mode artifact
    $null = New-NSStartSnapshot $artifactSnap
    $artifactDoc = [IO.File]::ReadAllText((Join-Path (Join-Path $artifactSnap '.nightshift') 'shift-policy.json')) | ConvertFrom-Json
    Expect-True ($artifactDoc.toolingPolicy -ceq 'existing-tools') "an artifact snapshot keeps existing tools: $($artifactDoc.toolingPolicy)"

    # A policy is one night's approval: once a night has run under it and been filed, arming it
    # again would replay that approval. Start's own snapshot draws an id the archive has never seen.
    $replay = New-Site (Join-Path $root 'replay')
    $replayNs = Join-Path $replay '.nightshift'
    $replayPolicy = Join-Path $replayNs 'shift-policy.json'
    $replayText = '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-09-02T00:00:00Z","source":"composition","deadlineEpoch":null,"verificationLevel":"final","toolingPolicy":"existing-tools"}' + "`n"
    [IO.File]::WriteAllText($replayPolicy, $replayText)
    $freshRun = Invoke-Preflight $replay @('-HostName', 'claude')
    Expect-True ($freshRun.ExitCode -eq 0 -and $freshRun.Stdout.Contains('ok policy resolved')) `
        "a policy that has not run arms: $($freshRun.Stdout) $($freshRun.Stderr)"
    Expect-True (-not $freshRun.Stdout.Contains('refuse replay')) 'a policy that has not run is no replay'
    $filed = Join-Path $replayNs 'archive/2026-09-02/older'
    $null = New-Item -ItemType Directory -Force -Path $filed
    Copy-Item -LiteralPath $replayPolicy -Destination (Join-Path $filed 'shift-policy-9f2c40ab77e51d63.json')
    $replayDry = Invoke-Preflight $replay @('-HostName', 'claude', '-DryRun')
    Expect-True ($replayDry.ExitCode -eq 0 -and $replayDry.Stdout.Contains('would set aside and arm from rules.json')) `
        "a dry run would set a replayed policy aside: $($replayDry.Stdout)"
    Expect-True ([IO.File]::ReadAllText($replayPolicy) -ceq $replayText) 'a dry run leaves the live file'
    $replayRun = Invoke-Preflight $replay @('-HostName', 'claude')
    Expect-True ($replayRun.ExitCode -eq 0) "a policy that has already run is set aside: $($replayRun.Stdout)"
    Expect-True ($replayRun.Stdout -match '(?m)^warn replay shift-policy\.json is shift 9f2c40ab77e51d63, which has already run and is filed as .*[\\/]archive[\\/]2026-09-02[\\/]older[\\/]shift-policy-9f2c40ab77e51d63\.json - set aside as ') `
        "the warning names the filed copy: $($replayRun.Stdout)"
    Expect-True ($replayRun.Stdout.Contains("explain replay A shift policy is one night's approval, and the verdict names the copy the archive filed")) `
        'the warning explains itself from the shared table'
    Expect-True (-not $replayRun.Stdout.Contains('refuse replay')) 'a replayed policy is not a refusal'
    Expect-True (-not (Test-Path -LiteralPath $replayPolicy)) 'the live file is set aside'
    $aside = @(Get-ChildItem -LiteralPath $replayNs -Filter 'shift-policy.*.json' -File)
    Expect-True ($aside.Count -eq 1 -and [IO.File]::ReadAllText($aside[0].FullName) -ceq $replayText) 'the set-aside file keeps every byte'
    Expect-True ([IO.File]::ReadAllText((Join-Path $filed 'shift-policy-9f2c40ab77e51d63.json')) -ceq $replayText) 'the archived copy stays'
    Expect-True ([IO.File]::ReadAllText((Join-Path $replayNs 'shift-log.md')).Contains('set aside as')) 'the shift log records the repair'
    $null = Invoke-Preflight $replay @('-Phase', 'snapshot')
    $freshDoc = [IO.File]::ReadAllText($replayPolicy) | ConvertFrom-Json
    Expect-True ($freshDoc.shiftId -cne '9f2c40ab77e51d63') "Start's own snapshot draws a fresh id"
    $afterRun = Invoke-Preflight $replay @('-HostName', 'claude')
    Expect-True ($afterRun.ExitCode -eq 0 -and -not $afterRun.Stdout.Contains('refuse replay')) `
        "a fresh snapshot arms: $($afterRun.Stdout)"

    $snapDeadline = New-Site (Join-Path $root 'snapshot-deadline')
    $epoch = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 7200
    [IO.File]::WriteAllText((Join-Path (Join-Path $snapDeadline '.nightshift') 'deadline'), "$epoch`n")
    $null = Invoke-Preflight $snapDeadline @('-Phase', 'snapshot')
    $deadlineDoc = [IO.File]::ReadAllText((Join-Path (Join-Path $snapDeadline '.nightshift') 'shift-policy.json')) | ConvertFrom-Json
    Expect-True ([long]$deadlineDoc.deadlineEpoch -eq $epoch) 'the snapshot adopts a deadline the owner already wrote'

    $snapDry = New-Site (Join-Path $root 'snapshot-dry')
    $dryRunSnap = Invoke-Preflight $snapDry @('-Phase', 'snapshot', '-DryRun')
    Expect-True ($dryRunSnap.Stdout.Contains('ok snapshot dry-run - nothing recorded')) 'a dry run says it recorded nothing'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path (Join-Path $snapDry '.nightshift') 'shift-policy.json'))) `
        'a dry run records no snapshot'

    # An empty list gets no snapshot; an item cut into it after the preflight is what the snapshot holds.
    $snapCut = New-Site (Join-Path $root 'snapshot-cut') "## Items`n"
    $emptyRun = Invoke-Preflight $snapCut @('-Phase', 'snapshot')
    Expect-True ($emptyRun.Stdout.Contains('warn snapshot none recorded - the punch list has no open item to hold a shift to')) `
        "an empty list gets no snapshot: $($emptyRun.Stdout)"
    $cutPunch = Join-Path (Join-Path $snapCut '.nightshift') 'punch-list.md'
    [IO.File]::WriteAllText($cutPunch, "## Items`n- [ ] **1. cut from the drafts.**`n")
    $null = Invoke-Preflight $snapCut @('-Phase', 'snapshot')
    $cutDoc = [IO.File]::ReadAllText((Join-Path (Join-Path $snapCut '.nightshift') 'shift-policy.json')) | ConvertFrom-Json
    Expect-True ($cutDoc.itemsDigest -ceq (Get-NSPunchItemsDigest $cutPunch)) 'the snapshot holds the item cut after the preflight'

    $composedRun = Invoke-Preflight $snapCut @('-Phase', 'snapshot')
    Expect-True ($composedRun.Stdout.Contains('ok snapshot composed - this shift keeps the policy it was composed with')) `
        'a recorded policy is kept'

    # A shift that ended with items open resumes with the policy clock-out filed for it; a passed
    # deadline comes back as null; a shift that finished its list leaves its policy filed.
    function New-EndedComposedSite {
        param([string]$Name, [string]$Id, [string]$Deadline, [string]$Punch = "## Items`n- [ ] **1. work.**`n")
        $site = New-Site (Join-Path $root $Name) $Punch
        $folder = Join-Path $site '.nightshift/archive/2026-09-02'
        $null = New-Item -ItemType Directory -Force -Path $folder
        [IO.File]::WriteAllText((Join-Path $folder '.shift-id'), "$Id`n")
        $doc = '{"schemaVersion":1,"shiftId":"' + $Id + '","createdAt":"2026-09-02T00:00:00Z","source":"composition","deadlineEpoch":' + $Deadline +
            ',"verificationLevel":"final","toolingPolicy":"existing-tools","allowances":[{"category":"containers","scope":"category","provenance":"one-shift"}]}' + "`n"
        [IO.File]::WriteAllText((Join-Path $folder 'shift-policy.json'), $doc)
        [IO.File]::WriteAllText((Join-Path $site '.nightshift/.ended'), "shiftId=$Id`narchiveFolder=2026-09-02`n")
        return $site
    }
    $future = [string]((Get-NSUnixTime) + 7200)
    $resumed = New-EndedComposedSite 'continued-policy' '7a1c40ab77e51d63' $future
    $filedText = [IO.File]::ReadAllText((Join-Path $resumed '.nightshift/archive/2026-09-02/shift-policy.json'))
    $resumedRun = Invoke-Preflight $resumed @('-HostName', 'claude')
    Expect-True ($resumedRun.ExitCode -eq 0) "a continued composed shift starts: $($resumedRun.Stdout)"
    Expect-True ($resumedRun.Stdout.Contains('ok policy the continued shift resumes with the policy it ran with, from .nightshift/archive/2026-09-02/shift-policy.json')) `
        "the continued shift's policy comes back: $($resumedRun.Stdout)"
    Expect-True (-not $resumedRun.Stdout.Contains('refuse replay')) "a resumed policy is not a replay: $($resumedRun.Stdout)"
    Expect-True ($resumedRun.Stdout.Contains("ok deadline $future (policy")) "the resumed deadline is the policy's: $($resumedRun.Stdout)"
    $livePolicy = Join-Path $resumed '.nightshift/shift-policy.json'
    Expect-True ((Test-Path -LiteralPath $livePolicy) -and [IO.File]::ReadAllText($livePolicy) -ceq $filedText) 'the very file the shift ran with is live again'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $resumed '.nightshift/archive/2026-09-02/shift-policy.json'))) 'the resumed policy is not left filed twice'

    $spentSite = New-EndedComposedSite 'continued-spent' '7a1c40ab77e51d64' '1000'
    $spentRun = Invoke-Preflight $spentSite @('-HostName', 'claude')
    Expect-True ($spentRun.Stdout.Contains('ok policy the continued shift resumes with the policy it ran with')) "a spent policy still comes back: $($spentRun.Stdout)"
    Expect-True ($spentRun.Stdout.Contains('ok deadline none (finite list')) "a passed deadline is not renewed: $($spentRun.Stdout)"
    $spentText = [IO.File]::ReadAllText((Join-Path $spentSite '.nightshift/shift-policy.json'))
    Expect-True ($spentText.Contains('"deadlineEpoch":null,"verificationLevel":"final"') -and $spentText.Contains('"provenance":"one-shift"')) `
        "only the passed deadline changes: $spentText"

    $finished = New-EndedComposedSite 'finished-policy' '7a1c40ab77e51d65' 'null' "## Items`n- [x] **1. work.**`n"
    $finishedRun = Invoke-Preflight $finished @('-HostName', 'claude')
    Expect-True (-not $finishedRun.Stdout.Contains('ok policy the continued shift')) "a finished shift's policy stays filed: $($finishedRun.Stdout)"
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $finished '.nightshift/shift-policy.json'))) 'a finished shift gets no live policy back'

    # Asking the owner by phone: silent when off, names the ping tool on Claude Code, and warns
    # where no reply can come back.
    $askSite = New-Site (Join-Path $root 'phone')
    $pingLine = 'ok ask-owner on: wait 10 minutes for a reply; ping with PushNotification'
    $pingLineFive = 'ok ask-owner on: wait 5 minutes for a reply; ping with PushNotification'
    $noReplyLine = 'warn ask-owner on, but this host has no phone channel that carries a reply back; owner decisions are parked as usual'
    $askOff = Invoke-Preflight $askSite @('-HostName', 'claude')
    Expect-True (-not $askOff.Stdout.Contains('ask-owner')) "askOwner off prints nothing: $($askOff.Stdout)"
    try {
        # The Claude Code phone settings are read from an empty config folder, never the real one.
        $phoneConfig = Join-Path $root 'phone-config'
        $null = New-Item -ItemType Directory -Path $phoneConfig, (Join-Path $askSite '.claude') -Force
        $env:CLAUDE_CONFIG_DIR = $phoneConfig
        $env:NIGHTSHIFT_ASK_OWNER = '1'
        $askOn = Invoke-Preflight $askSite @('-HostName', 'claude')
        Expect-True (@($askOn.Stdout -split "`r?`n") -ccontains $pingLine) "askOwner on names the ping tool: $($askOn.Stdout)"
        $env:NIGHTSHIFT_ASK_OWNER_WAIT = '5'
        $askCursor = Invoke-Preflight $askSite @('-HostName', 'cursor')
        Expect-True (@($askCursor.Stdout -split "`r?`n") -ccontains $noReplyLine) "a host with no reply channel warns: $($askCursor.Stdout)"
        $askFive = Invoke-Preflight $askSite @('-HostName', 'claude')
        Expect-True (@($askFive.Stdout -split "`r?`n") -ccontains $pingLineFive) "the wait override is reported: $($askFive.Stdout)"
        Remove-Item Env:NIGHTSHIFT_ASK_OWNER_WAIT -ErrorAction SilentlyContinue
        # The phone setup: one warn line naming what the Claude Code settings lack, and nothing once
        # both are set or on another host.
        $phoneGaps = Invoke-Preflight $askSite @('-HostName', 'claude')
        $phoneLines = @(@($phoneGaps.Stdout -split "`r?`n") | Where-Object { $_.Contains('ask-owner-phone') })
        Expect-True ($phoneLines.Count -eq 1 -and
            $phoneLines[0].StartsWith('warn ask-owner-phone Remote Control is not set to connect at startup in ') -and
            $phoneLines[0].EndsWith(' - Customize offers the fix')) "one warn line names the missing phone settings: $($phoneGaps.Stdout)"
        $phoneCursor = Invoke-Preflight $askSite @('-HostName', 'cursor')
        Expect-True (-not $phoneCursor.Stdout.Contains('ask-owner-phone')) "another host says nothing about the phone setup: $($phoneCursor.Stdout)"
        [IO.File]::WriteAllText((Join-Path $phoneConfig 'settings.json'), "{`"remoteControlAtStartup`": true}`n")
        [IO.File]::WriteAllText((Join-Path $askSite '.claude/settings.local.json'), "{`"agentPushNotifEnabled`": true}`n")
        $phoneSet = Invoke-Preflight $askSite @('-HostName', 'claude')
        Expect-True (-not $phoneSet.Stdout.Contains('ask-owner-phone')) "nothing is said once both settings are in place: $($phoneSet.Stdout)"
    }
    finally {
        Remove-Item Env:NIGHTSHIFT_ASK_OWNER, Env:NIGHTSHIFT_ASK_OWNER_WAIT, Env:CLAUDE_CONFIG_DIR -ErrorAction SilentlyContinue
    }

    if ($failures.Count -gt 0) {
        Write-Host "start-preflight logic failed ($($failures.Count)):"
        foreach ($failure in $failures) {
            Write-Host " - $failure"
        }
        exit 1
    }
    Write-Host 'start-preflight logic passed.'
    exit 0
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}
