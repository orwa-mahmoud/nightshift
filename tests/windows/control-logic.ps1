# Portable PowerShell probe for Stop/Reset/Purge control helpers.
# Run on macOS or Windows before pushing: pwsh -File tests/windows/control-logic.ps1
# It does not replace windows-native CI (ACLs, mutexes, dispatchers), and Windows CI
# also runs it via tests/windows/run.ps1.
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$plugin = Join-Path $repository 'plugins/nightshift'
Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking

$failures = New-Object 'System.Collections.Generic.List[string]'

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Set-ProcessArguments {
    # Windows PowerShell 5.1 runs on .NET Framework, whose ProcessStartInfo has
    # no ArgumentList. Quote into Arguments there, the way CommandLineToArgvW
    # reads it back.
    param(
        [Parameter(Mandatory = $true)]$StartInfo,
        [Parameter(Mandatory = $true)][string[]]$Arguments
    )
    if ($null -ne $StartInfo.PSObject.Properties['ArgumentList']) {
        foreach ($argument in $Arguments) { $null = $StartInfo.ArgumentList.Add($argument) }
        return
    }
    $quoted = New-Object Collections.Generic.List[string]
    foreach ($argument in $Arguments) {
        $escaped = $argument -replace '(\\*)"', '$1$1\"'
        $escaped = $escaped -replace '(\\+)$', '$1$1'
        $quoted.Add('"' + $escaped + '"')
    }
    $StartInfo.Arguments = ($quoted -join ' ')
}

$root = Join-Path ([IO.Path]::GetTempPath()) ("ns-control-logic-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
$ns = Join-Path $root '.nightshift'
$null = New-Item -ItemType Directory -Path $ns -Force
[IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'), "## Items`n- [ ] **1. first.**`n")
[IO.File]::WriteAllText((Join-Path $ns 'rules.json'), "{ }`n")
[IO.File]::WriteAllText((Join-Path $ns 'shift-policy.json'), "{ }`n")
[IO.File]::WriteAllText((Join-Path $ns 'shift-defaults.json'), "{ }`n")
[IO.File]::WriteAllText((Join-Path $ns 'parking-lot.md'), "parked`n")
$deadline = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 3600
[IO.File]::WriteAllText((Join-Path $ns 'deadline'), "$deadline`n")
$null = New-Item -ItemType File -Path (Join-Path $ns '.shift-armed') -Force
[IO.File]::WriteAllText((Join-Path $ns '.shift-lease'), "sid`nclaude`n1`n`n1`n`n")
[IO.File]::WriteAllText((Join-Path $ns '.shift-session'), "sid`ntranscript`n1`nstart`nclaude`n")

try {
    $lines = @(Stop-NSShift -Project $root)
    $joined = $lines -join "`n"
    Expect-True ($joined -match 'watchman absent') "stop names an absent watchman: $joined"
    Expect-True ($joined -match 'deadline preserved') "stop preserves deadline: $joined"
    Expect-True (Test-Path -LiteralPath (Join-Path $ns 'STOP') -PathType Leaf) 'STOP written'
    Expect-True (Test-Path -LiteralPath (Join-Path $ns '.shift-armed') -PathType Leaf) 'armed marker kept'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns '.shift-session'))) 'leftover session claim dropped'
    Expect-True (Test-NSHardhatActive $ns) 'hardhat stays after STOP'
    Expect-True (Test-Path -LiteralPath (Join-Path $ns '.shift-lease') -PathType Leaf) 'lease kept until ENDED'
    Expect-True (Test-Path -LiteralPath (Join-Path $ns 'deadline') -PathType Leaf) 'deadline file kept'
    Expect-True (Test-Path -LiteralPath (Join-Path $ns 'parking-lot.md') -PathType Leaf) 'parking lot kept'
    Expect-True (Test-Path -LiteralPath (Join-Path $ns 'shift-policy.json') -PathType Leaf) 'stop keeps the shift policy'
    $null = Stop-NSShift -Project $root
    Expect-True $true 'second stop is idempotent'
    Expect-True ([IO.File]::ReadAllText((Join-Path $ns 'shift-log.md')).Contains('stopped by owner')) 'a stop with no reason says stopped by owner'
    Remove-Item -LiteralPath (Join-Path $ns 'shift-log.md') -Force
    $null = Stop-NSShift -Project $root -Reason 'pausing for review'
    $reasonLog = [IO.File]::ReadAllText((Join-Path $ns 'shift-log.md'))
    Expect-True ($reasonLog.Contains('pausing for review')) "a stop records the reason it was given: $reasonLog"
    Expect-True (-not $reasonLog.Contains('stopped by owner')) "a given reason is the log line: $reasonLog"

    $refuse = Get-NSControlStartRefuseReason $ns
    Expect-True ([string]::IsNullOrEmpty($refuse)) "future paused deadline is resumable: $refuse"
    [IO.File]::WriteAllText((Join-Path $ns 'deadline'), "1`n")
    $refuse = Get-NSControlStartRefuseReason $ns
    Expect-True (-not [string]::IsNullOrEmpty($refuse)) 'expired paused deadline is refused'
    Expect-True ($refuse -match 'refusing to invent a time budget') "refuse names the budget: $refuse"

    $resetLines = @(Reset-NSShift -Project $root)
    $resetJoined = $resetLines -join "`n"
    Expect-True ($resetJoined -match 'deadline removed') "reset removes deadline: $resetJoined"
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'deadline'))) 'deadline gone'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'STOP'))) 'STOP gone'
    Expect-True (Test-Path -LiteralPath (Join-Path $ns 'punch-list.md') -PathType Leaf) 'punch list kept'
    Expect-True (Test-Path -LiteralPath $ns -PathType Container) '.nightshift kept'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'shift-policy.json'))) 'reset removes the shift policy'
    Expect-True (Test-Path -LiteralPath (Join-Path $ns 'shift-defaults.json') -PathType Leaf) 'reset keeps remembered defaults'
    Expect-True (Test-Path -LiteralPath (Join-Path $ns 'rules.json') -PathType Leaf) 'reset keeps rules.json'
    $null = Reset-NSShift -Project $root

    $pluginRoot = Resolve-NSCanonicalPath $plugin
    $helper = Join-Path $pluginRoot 'runtime/windows/stop-shift.ps1'
    $ok = Test-NSTrustedShiftControl -Command "$helper -Project $root" -PluginRoot $pluginRoot -Workspace $root
    Expect-True $ok 'exact stop helper is trusted'
    $bad = Test-NSTrustedShiftControl -Command "$helper -Project $root; Remove-Item x" -PluginRoot $pluginRoot -Workspace $root
    Expect-True (-not $bad) 'semicolon extra command is not trusted'
    $rel = Test-NSTrustedShiftControl -Command "$helper -Project ." -PluginRoot $pluginRoot -Workspace $root
    Expect-True (-not $rel) 'relative project is not trusted'
    $ordinary = Test-NSTrustedShiftControl -Command 'Get-Location' -PluginRoot $pluginRoot -Workspace $root
    Expect-True (-not $ordinary) 'a single-token ordinary command is not trusted'

    Expect-True (Test-NSBroadWorkspace '/') 'slash is broad'
    if (-not [string]::IsNullOrEmpty($env:HOME)) {
        try {
            $home = Resolve-NSCanonicalPath $env:HOME
            Expect-True (Test-NSBroadWorkspace $home) 'home is broad'
        }
        catch { $null = $_.Exception.Message }
    }

    # A fresh policy snapshot, written after Reset already cleared the first one, so Purge's own
    # removal is exercised rather than inherited from the Reset call above.
    [IO.File]::WriteAllText((Join-Path $ns 'shift-policy.json'), "{ }`n")
    $purgeHelper = Join-Path $plugin 'runtime/windows/purge-workspace.ps1'
    $ctx = Resolve-NSControlWorkspace $root
    $expectedConfirm = Join-Path $ctx.Workspace '.nightshift'
    $purgeOut = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N') + '.purge-out')
    try {
        $previousEap = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $purgeHelper -Project $root `
                > $purgeOut 2>&1
        }
        finally {
            $ErrorActionPreference = $previousEap
        }
        $purgeCode = $LASTEXITCODE
        $purgeText = if (Test-Path -LiteralPath $purgeOut) { [IO.File]::ReadAllText($purgeOut) } else { '' }
        Expect-True ($purgeCode -eq 1) "missing confirm-path exits 1: $purgeText"
        $purgeFlat = [regex]::Replace($purgeText, '\s+', ' ')
        Expect-True ($purgeFlat -like "*purge-workspace: refusing without --confirm-path $expectedConfirm*") `
            "missing confirm-path names the exact path: $purgeText"
        Expect-True (Test-Path -LiteralPath $ns -PathType Container) 'missing confirm-path removes nothing'
    }
    finally {
        Remove-Item -LiteralPath $purgeOut -Force -ErrorAction SilentlyContinue
    }
    $confirm = Join-Path $root '.nightshift'
    try { $confirm = Resolve-NSCanonicalPath $ns } catch { $null = $_.Exception.Message }
    $null = Remove-NSNightshiftWorkspace -Project $root -ConfirmPath $confirm
    Expect-True (-not (Test-Path -LiteralPath $ns)) 'purge removes .nightshift'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'shift-policy.json'))) 'purge removes the shift policy'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'shift-defaults.json'))) 'purge removes remembered defaults'
    Expect-True (Test-Path -LiteralPath $root -PathType Container) 'project root remains'
    $null = Remove-NSNightshiftWorkspace -Project $root -ConfirmPath $confirm

    $watchRoot = Join-Path ([IO.Path]::GetTempPath()) ("ns-watch-stop-" + [guid]::NewGuid().ToString('N'))
    $watchNs = Join-Path $watchRoot '.nightshift'
    $null = New-Item -ItemType Directory -Path $watchNs -Force
    $sample = Join-Path $watchNs 'sample-pid'
    [IO.File]::WriteAllLines($sample, @('42', 'script:/tmp/watchman.sh', 'version:0.30.2'))
    $threeRead = Read-NSWatchmanPidFile $sample
    Expect-True ($threeRead.Pid -ceq '42') 'three-line pid is the first line'
    Expect-True ([string]::IsNullOrEmpty($threeRead.Start)) 'a script: line is not a start time'
    Expect-True ($threeRead.Script -ceq '/tmp/watchman.sh') 'three-line script field'
    Expect-True ($threeRead.Version -ceq '0.30.2') 'three-line version field'
    [IO.File]::WriteAllLines($sample, @('7', 'start:THEN', 'script:/bin/watchman.ps1', 'version:9'))
    $namedRead = Read-NSWatchmanPidFile $sample
    Expect-True ($namedRead.Start -ceq 'THEN' -and $namedRead.Script -ceq '/bin/watchman.ps1') 'named start and script'
    [IO.File]::WriteAllLines($sample, @('9', 'OLD-START'))
    $oldRead = Read-NSWatchmanPidFile $sample
    Expect-True ($oldRead.Pid -ceq '9' -and $oldRead.Start -ceq 'OLD-START') 'two-line file keeps its start time'
    Expect-True (Test-NSWatchmanCommandForProject "bash /tmp/watchman.sh --project $watchRoot" $watchRoot) `
        'a watchman for this project matches'
    Expect-True (-not (Test-NSWatchmanCommandForProject "bash /tmp/watchman.sh --project ${watchRoot}-other" $watchRoot)) `
        'a longer project path does not match'
    Expect-True (-not (Test-NSWatchmanCommandForProject "bash /tmp/start-watchman.sh --project $watchRoot" $watchRoot)) `
        'the launcher is not a watchman script'

    $scriptPath = if ($env:OS -eq 'Windows_NT') { Join-Path $watchRoot 'watchman.ps1' } else { Join-Path $watchRoot 'watchman.sh' }
    if ($env:OS -eq 'Windows_NT') {
        [IO.File]::WriteAllText($scriptPath, "Start-Sleep -Seconds 300`n")
    }
    else {
        [IO.File]::WriteAllText($scriptPath, "#!/bin/sh`nwhile :; do :; done`n")
        & chmod +x $scriptPath
    }
    $canon = Resolve-NSCanonicalPath $watchRoot
    $pidFile = Get-NSLayoutPath $watchNs 'watchman'
    $hostExe = (Get-Process -Id $PID).Path
    $spawned = New-Object System.Collections.Generic.List[System.Diagnostics.Process]
    function Start-FixtureWatchman {
        param([switch]$WithProject)
        if ($env:OS -eq 'Windows_NT') {
            $spawnArgs = @('-NoProfile', '-NonInteractive', '-File', $scriptPath)
            if ($WithProject) { $spawnArgs += @('--project', $canon) }
            return Start-Process -FilePath $hostExe -ArgumentList $spawnArgs -PassThru
        }
        $spawnArgs = @($scriptPath)
        if ($WithProject) { $spawnArgs += @('--project', $canon) }
        return Start-Process -FilePath '/bin/bash' -ArgumentList $spawnArgs -PassThru
    }
    try {
        $three = Start-FixtureWatchman -WithProject
        $spawned.Add($three)
        [IO.File]::WriteAllText($pidFile, "$($three.Id)`nscript:$scriptPath`nversion:0.30.2`n")
        $threeStopped = Stop-NSWatchman $watchNs
        Expect-True ($threeStopped -ceq 'stopped') "three-line watchman stops: $threeStopped"
        $three.Refresh()
        Expect-True ($three.HasExited) 'three-line process is gone'
        Expect-True (-not (Test-Path -LiteralPath $pidFile)) 'three-line pid file is removed only after the stop'

        $plain = Start-Process -FilePath (Get-Process -Id $PID).Path `
            -ArgumentList @('-NoProfile', '-NonInteractive', '-Command', 'Start-Sleep -Seconds 300') -PassThru
        $spawned.Add($plain)
        $plainStart = Get-NSProcessStart $plain.Id
        Expect-True (-not [string]::IsNullOrEmpty($plainStart)) 'two-line start time was readable'
        [IO.File]::WriteAllText($pidFile, "$($plain.Id)`r`n$plainStart`r`n")
        $twoStopped = Stop-NSWatchman $watchNs
        Expect-True ($twoStopped -ceq 'stopped') "two-line watchman stops: $twoStopped"
        $plain.Refresh()
        Expect-True ($plain.HasExited) 'two-line process is gone'

        # Wait until no earlier fixture is listed, so the search below can only find this one.
        $listedUntil = [DateTime]::UtcNow.AddSeconds(15)
        while ((Find-NSWatchmanForProject $canon) -ne 0 -and [DateTime]::UtcNow -lt $listedUntil) {
            Start-Sleep -Milliseconds 200
        }
        Expect-True ((Find-NSWatchmanForProject $canon) -eq 0) 'no stopped fixture watchman is still listed'
        $unrecorded = Start-FixtureWatchman -WithProject
        $spawned.Add($unrecorded)
        $found = Find-NSWatchmanForProject $canon
        Expect-True ($found -eq $unrecorded.Id) "unrecorded watchman is found (got $found, want $($unrecorded.Id))"
        Stop-Process -Id $unrecorded.Id -Force -ErrorAction SilentlyContinue

        $resetProc = Start-FixtureWatchman
        $spawned.Add($resetProc)
        [IO.File]::WriteAllText((Join-Path $watchNs 'punch-list.md'), "## Items`n- [ ] **1. first.**`n")
        [IO.File]::WriteAllText($pidFile, "$($resetProc.Id)`nscript:$scriptPath`nversion:0.30.2`n")
        $resetLines = @(Reset-NSShift -Project $watchRoot)
        Expect-True (($resetLines -join "`n") -match 'watchman stopped') "reset stops the three-line watchman: $($resetLines -join ' | ')"
        $resetProc.Refresh()
        Expect-True ($resetProc.HasExited) 'reset killed the watchman'

        $purgeRoot = Join-Path ([IO.Path]::GetTempPath()) ("ns-watch-purge-" + [guid]::NewGuid().ToString('N'))
        $purgeNs = Join-Path $purgeRoot '.nightshift'
        $null = New-Item -ItemType Directory -Path $purgeNs -Force
        $purgeProc = Start-FixtureWatchman
        $spawned.Add($purgeProc)
        [IO.File]::WriteAllText((Join-Path $purgeNs 'punch-list.md'), "## Items`n- [ ] **1. first.**`n")
        [IO.File]::WriteAllText((Get-NSLayoutPath $purgeNs 'watchman'), "$($purgeProc.Id)`nscript:$scriptPath`nversion:0.30.2`n")
        $purgeConfirm = $purgeNs
        try { $purgeConfirm = Resolve-NSCanonicalPath $purgeNs } catch { $null = $_.Exception.Message }
        $purgeLines = @(Remove-NSNightshiftWorkspace -Project $purgeRoot -ConfirmPath $purgeConfirm)
        Expect-True (($purgeLines -join "`n") -match 'watchman stopped') "purge stops the three-line watchman: $($purgeLines -join ' | ')"
        $purgeProc.Refresh()
        Expect-True ($purgeProc.HasExited) 'purge killed the watchman'
        Expect-True (-not (Test-Path -LiteralPath $purgeNs)) 'purge removed .nightshift'
    }
    finally {
        foreach ($proc in $spawned) {
            try {
                $proc.Refresh()
                if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
            }
            catch { $null = $_.Exception.Message }
        }
        foreach ($dir in @($watchRoot, $(if (Test-Path Variable:purgeRoot) { $purgeRoot } else { '' }))) {
            if (-not [string]::IsNullOrEmpty($dir) -and (Test-Path -LiteralPath $dir)) {
                Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    }

    $threw = $false
    try {
        $null = Remove-NSNightshiftWorkspace -Project $root -ConfirmPath 'C:\not-this'
    }
    catch { $threw = $true }
    Expect-True $threw 'purge requires exact confirm-path'
}
finally {
    if (Test-Path -LiteralPath $root) {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# New-HelperRun <state-dir> <parent> <item> <pid> - a helper run of <parent> working <item>: its record,
# its armed marker, a lease naming <pid> as its worker, and a worktree record pointing at a folder
# holding the helper's uncommitted work.wip. Returns the helper's name.
function Invoke-StopHelper {
    param([string]$ProjectPath, [string]$RunName)
    $outFile = Join-Path ([IO.Path]::GetTempPath()) (([guid]::NewGuid().ToString('N')) + '.stop-out')
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $null
    try {
        & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File (Join-Path $plugin 'runtime/windows/stop-shift.ps1') -Project $ProjectPath -Run $RunName -Reason 'helper finished' > $outFile 2>&1
        $text = ''
        if (Test-Path -LiteralPath $outFile) { $text = [IO.File]::ReadAllText($outFile) }
        return [pscustomobject]@{ ExitCode = $LASTEXITCODE; Text = $text }
    }
    finally {
        $ErrorActionPreference = $previous
        if ([string]::IsNullOrEmpty($saved)) { Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue }
        else { $env:NIGHTSHIFT_RUN = $saved }
        Remove-Item -LiteralPath $outFile -Force -ErrorAction SilentlyContinue
    }
}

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

# With two runs, Stop acts on the run it is given and leaves the other armed and untouched; an unknown
# name, or no name, stops nothing and lists the runs.
$runsRoot = Join-Path ([IO.Path]::GetTempPath()) ('ns-control-runs-' + [guid]::NewGuid().ToString('N'))
$runsNs = Join-Path $runsRoot '.nightshift'
$savedRun = $env:NIGHTSHIFT_RUN
$env:NIGHTSHIFT_RUN = $null
try {
    $null = New-Item -ItemType Directory -Path $runsNs -Force
    [IO.File]::WriteAllText((Join-Path $runsNs 'state-version'), "3`n")
    foreach ($run in @('a', 'b')) {
        $null = New-Item -ItemType Directory -Path (Join-Path $runsNs "runs/$run/run") -Force
        [IO.File]::WriteAllText((Join-Path $runsNs "runs/$run/punch-list.md"), "## Items`n- [ ] **1. $run first.**`n")
        [IO.File]::WriteAllText((Join-Path $runsNs "runs/$run/run/.shift-armed"), '')
    }
    $bBefore = (Get-ChildItem -LiteralPath (Join-Path $runsNs 'runs/b') -Recurse -File | ForEach-Object { $_.FullName + ':' + $_.Length }) -join "`n"
    $refusal = ''
    try { $null = Stop-NSShift -Project $runsRoot } catch { $refusal = $_.Exception.Message }
    Expect-True ($refusal -match 'several runs and none named; name one with --run: a b') "no name stops nothing: $refusal"
    $refusal = ''
    try { $null = Stop-NSShift -Project $runsRoot -Run c } catch { $refusal = $_.Exception.Message }
    Expect-True ($refusal -match 'no run named c; runs: a b') "an unknown run is refused: $refusal"
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $runsNs 'runs/a/STOP'))) 'a refused stop writes no STOP'

    # Stopping the helper run itself ends a worker that does not exit, and the log keeps the reason.
    $stubborn = $null
    $bashCmd = Get-Command bash -ErrorAction SilentlyContinue
    if ($null -ne $bashCmd) {
        # Start-Process splits an argument on spaces, so bash -c would run only the first word
        # and exit. Set-ProcessArguments keeps the loop as one script on 5.1 and on 7.
        $start = New-Object System.Diagnostics.ProcessStartInfo
        $start.FileName = $bashCmd.Source
        $start.UseShellExecute = $false
        Set-ProcessArguments -StartInfo $start -Arguments @('-c', 'trap "" TERM INT HUP; while :; do :; done')
        $stubborn = [Diagnostics.Process]::Start($start)
    }
    else {
        $stubborn = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-Command', 'Start-Sleep 300') -PassThru
    }
    try {
        Start-Sleep -Milliseconds 200
        try { $stubborn.Refresh() } catch { $null = $_ }
        Expect-True (-not $stubborn.HasExited) 'the helper worker is running before the stop'
        $direct = New-HelperRun $runsNs 'a' 'zz99' ([string]$stubborn.Id)
        $stopScript = Join-Path $plugin 'runtime/windows/stop-shift.ps1'
        $stopOutFile = Join-Path ([IO.Path]::GetTempPath()) (([guid]::NewGuid().ToString('N')) + '.stop-out')
        $previousEap = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        $env:NIGHTSHIFT_RUN = $null
        $stopCode = 1
        $stopOut = ''
        try {
            & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $stopScript -Project $runsRoot -Run $direct -Reason 'helper finished' > $stopOutFile 2>&1
            $stopCode = $LASTEXITCODE
            if (Test-Path -LiteralPath $stopOutFile) { $stopOut = [IO.File]::ReadAllText($stopOutFile) }
        }
        finally {
            $ErrorActionPreference = $previousEap
            Remove-Item -LiteralPath $stopOutFile -Force -ErrorAction SilentlyContinue
        }
        Expect-True ($stopCode -eq 0) "stopping the helper run exits 0: $stopOut"
        try { $stubborn.Refresh() } catch { $null = $_ }
        $gone = $stubborn.HasExited
        if (-not $gone -and -not (Test-NSWindows)) {
            $stat = ((& /bin/ps -o stat= -p $stubborn.Id 2>$null) | Out-String).Trim()
            $gone = [string]::IsNullOrEmpty($stat) -or $stat.StartsWith('Z')
        }
        Expect-True $gone 'a helper that never exits is gone after the command'
        $parentLog = [IO.File]::ReadAllText((Join-Path $runsNs 'runs/a/run/shift-log.md'))
        Expect-True ($parentLog.Contains('helper finished')) "the shift log keeps the reason: $parentLog"
        Expect-True (-not $parentLog.Contains('stopped by owner')) "the given reason is the log line: $parentLog"
        Expect-True ([IO.File]::ReadAllText((Join-Path $runsRoot 'helper-worktree/work.wip')) -ceq "half done`n") "the helper's work stays on disk"
        Expect-True ((Test-Path -LiteralPath (Join-Path $runsNs "runs/$direct/run/.ended")) -and -not (Test-Path -LiteralPath (Join-Path $runsNs "runs/$direct/run/.shift-armed"))) 'the helper run is closed'
        Expect-True (Test-Path -LiteralPath (Join-Path $runsNs 'runs/a/run/.shift-armed')) 'stopping a helper leaves the shift armed'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $runsNs 'runs/a/STOP'))) 'stopping a helper writes no stop order on the shift'
        Expect-True (-not $stopOut.Contains('integer expression')) "the first stop does not fail the wait: $stopOut"
        $again = Invoke-StopHelper $runsRoot $direct
        Expect-True ($again.ExitCode -eq 0) "stopping a helper that is already stopped exits 0: $($again.Text)"
        Expect-True ($again.Text.Contains('already done')) "the second stop says the work was already done: $($again.Text)"
        Expect-True (-not $again.Text.Contains('integer expression')) "the second stop does not fail the wait: $($again.Text)"
    }
    finally {
        if ($null -ne $stubborn) {
            try {
                if (-not $stubborn.HasExited) { Stop-Process -Id $stubborn.Id -Force -ErrorAction SilentlyContinue }
            }
            catch { Stop-Process -Id $stubborn.Id -Force -ErrorAction SilentlyContinue }
        }
    }

    $absent = New-HelperRun $runsNs 'a' 'yy98' ''
    $firstGone = Invoke-StopHelper $runsRoot $absent
    Expect-True ($firstGone.ExitCode -eq 0 -and $firstGone.Text.Contains('already done')) "stopping a helper whose worker is already gone says so: $($firstGone.Text)"
    Expect-True (-not $firstGone.Text.Contains('integer expression')) "a gone worker is not an integer error: $($firstGone.Text)"
    $secondGone = Invoke-StopHelper $runsRoot $absent
    Expect-True ($secondGone.ExitCode -eq 0 -and $secondGone.Text.Contains('already done')) "stopping that helper again says so: $($secondGone.Text)"

    $env:NIGHTSHIFT_RUN = $null
    $stopped = (@(Stop-NSShift -Project $runsRoot -Run a)) -join "`n"
    Expect-True ($stopped -match '(?m)^run a$') "stop names its run: $stopped"
    Expect-True (Test-Path -LiteralPath (Join-Path $runsNs 'runs/a/STOP') -PathType Leaf) 'the named run is stopped'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $runsNs 'runs/b/STOP'))) 'the other run has no STOP'
    Expect-True (Test-Path -LiteralPath (Join-Path $runsNs 'runs/b/run/.shift-armed') -PathType Leaf) 'the other run stays armed'
    $bAfter = (Get-ChildItem -LiteralPath (Join-Path $runsNs 'runs/b') -Recurse -File | ForEach-Object { $_.FullName + ':' + $_.Length }) -join "`n"
    Expect-True ($bAfter -ceq $bBefore) "the other run's files are untouched"

    # Stop on a shift stops its helpers and keeps their work on disk; another run keeps its worker.
    Remove-Item -LiteralPath (Join-Path $runsNs 'runs/a/STOP') -Force
    $helperWorker = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-Command', 'Start-Sleep 300') -PassThru
    $otherWorker = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-Command', 'Start-Sleep 300') -PassThru
    try {
        $helper = New-HelperRun $runsNs 'a' 'ab12' ([string]$helperWorker.Id)
        [IO.File]::WriteAllText((Join-Path $runsNs 'runs/b/run/.shift-lease'), "`nclaude`n1`nnonce1`n$($otherWorker.Id)`n`n")
        $stopped = (@(Stop-NSShift -Project $runsRoot -Run a)) -join "`n"
        Expect-True ($stopped -cmatch "(?m)^helper $helper ab12 stopped\r?$") "stop names the helper it stopped: $stopped"
        Expect-True (Test-Path -LiteralPath (Join-Path $runsNs "runs/$helper/STOP") -PathType Leaf) 'the helper has its own stop-work order'
        Expect-True ((Test-Path -LiteralPath (Join-Path $runsNs "runs/$helper/run/.ended") -PathType Leaf) -and -not (Test-Path -LiteralPath (Join-Path $runsNs "runs/$helper/run/.shift-armed"))) 'the stopped helper run is closed'
        $helperWorker.WaitForExit(5000) | Out-Null
        Expect-True ($helperWorker.HasExited) "the helper's worker is gone"
        Expect-True ([IO.File]::ReadAllText((Join-Path $runsRoot 'helper-worktree/work.wip')) -ceq "half done`n") "the helper's uncommitted work stays on disk"
        Expect-True (-not $otherWorker.HasExited) "the other run's worker keeps working"
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $runsNs 'runs/b/STOP'))) 'the other run has no stop-work order'
        # Reset and Archive of the helper leave the parent's deadline and policy alone.
        [IO.File]::WriteAllText((Join-Path $runsNs 'runs/a/run/deadline'), "$deadline`n")
        [IO.File]::WriteAllText((Join-Path $runsNs 'runs/a/run/shift-policy.json'), "{ }`n")
        $env:NIGHTSHIFT_RUN = $helper
        try { $null = Reset-NSShift -Project $runsRoot } finally { $env:NIGHTSHIFT_RUN = $null }
        Expect-True ((Test-Path -LiteralPath (Join-Path $runsNs 'runs/a/run/deadline')) -and (Test-Path -LiteralPath (Join-Path $runsNs 'runs/a/run/shift-policy.json'))) "a helper's reset keeps its parent's deadline and policy"
        $archive = (& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File (Join-Path $plugin 'runtime/windows/archive-receipts.ps1') -Project $runsRoot -Run $helper 2>&1) -join "`n"
        Expect-True ($LASTEXITCODE -eq 0 -and $archive.Contains("nothing to file for ${helper}: it is a helper of a")) "a helper files nothing of its own: $archive"
        Expect-True ((Test-Path -LiteralPath (Join-Path $runsNs 'runs/a/run/deadline')) -and (Test-Path -LiteralPath (Join-Path $runsNs 'runs/a/run/shift-policy.json'))) "archiving a helper keeps its parent's deadline and policy"
    }
    finally {
        foreach ($worker in @($helperWorker, $otherWorker)) { if (-not $worker.HasExited) { Stop-Process -Id $worker.Id -Force -ErrorAction SilentlyContinue } }
    }
}
finally {
    $env:NIGHTSHIFT_RUN = $savedRun
    Remove-Item -LiteralPath $runsRoot -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host ("{0} control-logic failures" -f $failures.Count)
    exit 1
}
Write-Host 'control-logic ok'
exit 0
