# Alive-but-idle. The same rule as lib/idle.sh: a live worker is stopped and revived
# only after idleWindowMinutes of a stale pulse, an unchanged transcript, under a
# second of CPU across its process tree, and no build, test, or browser child.
# Two failed recoveries write one notice and stop retrying.

$script:NSIdleWork = '^(make|gmake|ninja|cmake|xcodebuild|gradle|mvn|mvnw|tsc|webpack|esbuild|rollup|vite|cargo|go|docker|podman|npm|pnpm|yarn|bun|bats|pytest|py\.test|jest|vitest|mocha|phpunit|rspec|ctest|playwright|chrome|chromium|firefox|safari|msedge|google-chrome|chromium-browser)$'
$script:NSIdleCpuMin = 100

function Get-NSIdleWindowMinutes {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $raw = ''
    if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_IDLE_WINDOW)) {
        $raw = [string]$env:NIGHTSHIFT_IDLE_WINDOW
    }
    else {
        try { $raw = [string](Get-NSRule $Workspace 'idleWindowMinutes' '') } catch { $raw = '' }
    }
    if ($raw -notmatch '^[1-9][0-9]*$') { return 30 }
    return [int]$raw
}

function Format-NSIdleCpu {
    param([long]$Centi)
    $sign = '+'
    if ($Centi -lt 0) {
        $sign = '-'
        $Centi = -$Centi
    }
    $whole = [long][Math]::Floor($Centi / 100)
    $frac = [long]($Centi % 100)
    return ('{0}{1}.{2}s' -f $sign, $whole, $frac.ToString('00'))
}

function Test-NSIdleDescendant {
    param(
        [Parameter(Mandatory = $true)][hashtable]$Parent,
        [int]$Root,
        [int]$Candidate
    )
    $current = $Candidate
    for ($hop = 0; $hop -lt 64; $hop++) {
        if ($current -eq $Root) { return $true }
        if (-not $Parent.ContainsKey($current)) { return $false }
        $next = [int]$Parent[$current]
        if ($next -eq $current -or $next -le 0) { return $false }
        $current = $next
    }
    return $false
}

function Get-NSIdleVerdict {
    param(
        [Parameter(Mandatory = $true)][ValidateSet('stale', 'fresh')][string]$Pulse,
        [int]$Changed = 0,
        [int]$Known = 0,
        [long]$Delta = 0,
        [int]$Busy = 0,
        [AllowEmptyString()][string]$Since = '',
        [long]$Now = 0,
        [int]$Window = 30,
        [int]$Stuck = 0
    )
    if ($Stuck -eq 1) { return 'stuck' }
    if ($Pulse -eq 'fresh') { return 'busy' }
    if ($Changed -eq 1) { return 'busy' }
    if ($Known -ne 1) { return 'unavailable' }
    if ($Busy -eq 1) { return 'busy' }
    if ($Since -notmatch '^[0-9]+$') { return 'pending' }
    if ($Delta -lt 0 -or $Delta -ge $script:NSIdleCpuMin) { return 'busy' }
    if ($Window -le 0) { $Window = 30 }
    if (($Now - [long]$Since) -ge ([long]$Window * 60)) { return 'due' }
    return 'pending'
}

function Test-NSIdleWorkName {
    param([AllowEmptyString()][string]$Name)
    if ([string]::IsNullOrEmpty($Name)) { return $false }
    $base = $Name
    if ($base.Contains('\') -or $base.Contains('/')) { $base = Split-Path -Leaf $base }
    if ($base.EndsWith('.exe', [StringComparison]::OrdinalIgnoreCase)) {
        $base = $base.Substring(0, $base.Length - 4)
    }
    return $base -match $script:NSIdleWork
}

function Get-NSIdlePath {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return (Get-NSLayoutPath $NightshiftDir 'idle-watch')
}

function Read-NSIdleState {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $state = [ordered]@{
        Since = ''; Cpu = ''; Bytes = ''; Pids = ''; Fails = 0; Episode = 0
        Stuck = 0; Noticed = 0; Evidence = ''
    }
    $path = Get-NSIdlePath $NightshiftDir
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) {
        return [pscustomobject]$state
    }
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        $cut = $line.IndexOf('=')
        if ($cut -lt 1) { continue }
        $key = $line.Substring(0, $cut)
        $val = $line.Substring($cut + 1)
        switch ($key) {
            'since' { $state.Since = $val }
            'cpu' { $state.Cpu = $val }
            'bytes' { $state.Bytes = $val }
            'pids' { $state.Pids = $val }
            'fails' { if ($val -match '^[0-9]+$') { $state.Fails = [int]$val } }
            'episode' { if ($val -eq '1') { $state.Episode = 1 } }
            'stuck' { if ($val -eq '1') { $state.Stuck = 1 } }
            'noticed' { if ($val -eq '1') { $state.Noticed = 1 } }
            'evidence' { $state.Evidence = $val }
        }
    }
    return [pscustomobject]$state
}

function Write-NSIdleState {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)]$State
    )
    $path = Get-NSIdlePath $NightshiftDir
    $dir = Split-Path -Parent $path
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) {
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
    }
    $lines = @(
        ('since=' + $State.Since),
        ('cpu=' + $State.Cpu),
        ('bytes=' + $State.Bytes),
        ('pids=' + $State.Pids),
        ('fails=' + $State.Fails),
        ('episode=' + $State.Episode),
        ('stuck=' + $State.Stuck),
        ('noticed=' + $State.Noticed),
        ('evidence=' + $State.Evidence)
    )
    [IO.File]::WriteAllLines($path, $lines, $script:NSUtf8NoBom)
}

function Clear-NSIdleWatch {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSIdlePath $NightshiftDir
    if ((Test-Path -LiteralPath $path) -and -not (Test-NSReparsePoint $path)) {
        Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    }
}

function Test-NSIdleRevivalBlocked {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return ((Read-NSIdleState $NightshiftDir).Stuck -eq 1)
}

function Update-NSIdleAfterRevival {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateSet('revived', 'failed')][string]$Result
    )
    $state = Read-NSIdleState $NightshiftDir
    if ($Result -eq 'revived') {
        Clear-NSIdleWatch $NightshiftDir
        return 'clear'
    }
    if ($state.Episode -ne 1) { return 'ignore' }
    if ($state.Stuck -eq 1) { return 'stuck' }
    $state.Fails = [int]$state.Fails + 1
    if ($state.Fails -ge 2) {
        $state.Stuck = 1
        $state.Noticed = 1
        Write-NSIdleState $NightshiftDir $state
        Write-NSReason -NightshiftDir $NightshiftDir -Code 'idle-stuck' -Detail 'two recoveries failed'
        Write-NSControlLog $NightshiftDir ('watchman: idle recovery failed twice ' + [char]0x2014 + ' one notice, no further retries')
        Add-NSWatchmanNotice $NightshiftDir 'an idle worker was stopped and revival failed twice. The watchman will not try again until that worker is busy again or the shift is started again.'
        return 'stuck'
    }
    Write-NSIdleState $NightshiftDir $state
    return 'counted'
}

function Get-NSIdleStatusSentence {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $state = Read-NSIdleState $NightshiftDir
    if ($state.Stuck -eq 1 -or $state.Since -notmatch '^[0-9]+$' -or [string]::IsNullOrEmpty($state.Evidence)) {
        return ''
    }
    $alive = $false
    foreach ($pidText in ($state.Pids -split '\s+')) {
        if ($pidText -match '^[1-9][0-9]*$') {
            try {
                $null = Get-Process -Id ([int]$pidText) -ErrorAction Stop
                $alive = $true
            }
            # The process id is not running; it is not alive.
            catch { $alive = $false }
        }
    }
    if (-not $alive) { return '' }
    $mins = [int](([Math]::Floor(((Get-NSUnixTime) - [long]$state.Since) / 60)))
    if ($mins -lt 0) { return '' }
    return ('worker alive but idle for {0} min {1} {2}' -f $mins, [char]0x2014, $state.Evidence)
}

function Get-NSIdleProtected {
    param([int]$ProcessId)
    if ($ProcessId -le 4) { return $true }
    if ($ProcessId -eq $PID) { return $true }
    $current = $PID
    for ($i = 0; $i -lt 16; $i++) {
        if ($current -eq $ProcessId) { return $true }
        if ($current -le 4) { return $false }
        try {
            $parent = (Get-CimInstance Win32_Process -Filter "ProcessId=$current" -ErrorAction Stop).ParentProcessId
        }
        catch { return $false }
        if ($null -eq $parent) { return $false }
        $current = [int]$parent
    }
    return $false
}

function Get-NSIdleTreeSample {
    param([Parameter(Mandatory = $true)][int[]]$ProcessIds)
    $known = 1
    $busy = 0
    $cpu = [long]0
    try {
        $rows = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name -ErrorAction Stop)
    }
    catch {
        return [pscustomobject]@{ Cpu = 0; Known = 0; Busy = 0 }
    }
    $parent = @{}
    $name = @{}
    foreach ($row in $rows) {
        $parent[[int]$row.ProcessId] = [int]$row.ParentProcessId
        $name[[int]$row.ProcessId] = [string]$row.Name
    }
    $walk = @{}
    $queue = New-Object System.Collections.Generic.Queue[int]
    foreach ($root in $ProcessIds) {
        if (-not $parent.ContainsKey($root)) { $known = 0; continue }
        if ($walk.ContainsKey($root)) { continue }
        $walk[$root] = $true
        $queue.Enqueue($root)
    }
    if ($queue.Count -eq 0) {
        return [pscustomobject]@{ Cpu = 0; Known = 0; Busy = 0 }
    }
    while ($queue.Count -gt 0) {
        $id = $queue.Dequeue()
        try {
            $proc = Get-Process -Id $id -ErrorAction Stop
            $cpu += [long][Math]::Round($proc.TotalProcessorTime.TotalSeconds * 100)
        }
        catch { $known = 0 }
        if ((Test-NSIdleWorkName $name[$id])) { $busy = 1 }
        foreach ($child in @($parent.Keys)) {
            if ($parent[$child] -eq $id -and -not $walk.ContainsKey($child)) {
                $walk[$child] = $true
                $queue.Enqueue([int]$child)
            }
        }
    }
    return [pscustomobject]@{ Cpu = $cpu; Known = $known; Busy = $busy }
}

function Stop-NSIdleTree {
    param([Parameter(Mandatory = $true)][int[]]$ProcessIds)
    $grace = 5
    if ($env:NIGHTSHIFT_IDLE_GRACE -match '^[0-9]+$') { $grace = [int]$env:NIGHTSHIFT_IDLE_GRACE }
    $targets = New-Object System.Collections.Generic.List[int]
    foreach ($root in $ProcessIds) {
        if (Get-NSIdleProtected $root) { return $false }
        try {
            $rows = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId -ErrorAction Stop)
        }
        catch { return $false }
        $parent = @{}
        foreach ($row in $rows) { $parent[[int]$row.ProcessId] = [int]$row.ParentProcessId }
        $queue = New-Object System.Collections.Generic.Queue[int]
        $seen = @{}
        if (-not $parent.ContainsKey($root)) { return $false }
        $queue.Enqueue($root)
        $seen[$root] = $true
        while ($queue.Count -gt 0) {
            $id = $queue.Dequeue()
            if (Get-NSIdleProtected $id) { return $false }
            if (-not $targets.Contains($id)) { $targets.Add($id) }
            foreach ($child in @($parent.Keys)) {
                if ($parent[$child] -eq $id -and -not $seen.ContainsKey($child)) {
                    $seen[$child] = $true
                    $queue.Enqueue([int]$child)
                }
            }
        }
    }
    if ($targets.Count -eq 0) { return $false }
    for ($i = $targets.Count - 1; $i -ge 0; $i--) {
        Stop-Process -Id $targets[$i] -ErrorAction SilentlyContinue
    }
    if ($grace -gt 0) { Start-Sleep -Seconds $grace }
    $alive = @()
    foreach ($id in $targets) {
        if (Get-Process -Id $id -ErrorAction SilentlyContinue) { $alive += $id }
    }
    foreach ($id in $alive) {
        Stop-Process -Id $id -Force -ErrorAction SilentlyContinue
    }
    for ($n = 0; $n -lt 10; $n++) {
        $left = $false
        foreach ($id in $targets) {
            if (Get-Process -Id $id -ErrorAction SilentlyContinue) { $left = $true }
        }
        if (-not $left) { return $true }
        Start-Sleep -Milliseconds 100
    }
    return $false
}

# standby, revive, hold, unavailable, stuck
function Invoke-NSIdleTake {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowEmptyString()][string]$TranscriptPath = '',
        [bool]$PulseStale = $false,
        [Parameter(Mandatory = $true)][ValidateSet('claude', 'codex', 'cursor')][string]$HostName
    )
    $state = Read-NSIdleState $NightshiftDir
    if ($state.Stuck -eq 1) { return 'stuck' }
    $pulse = 'fresh'
    if ($PulseStale) { $pulse = 'stale' }
    $bytes = 0
    if (-not [string]::IsNullOrEmpty($TranscriptPath) -and (Test-Path -LiteralPath $TranscriptPath -PathType Leaf)) {
        try { $bytes = ([IO.File]::ReadAllBytes($TranscriptPath)).Length } catch { $bytes = 0 }
    }
    $changed = 0
    if ($state.Since -match '^[0-9]+$' -and ([string]$state.Bytes) -ne ([string]$bytes)) { $changed = 1 }
    $ids = New-Object System.Collections.Generic.List[int]
    $session = Read-NSSession $NightshiftDir
    if ($null -ne $session -and $session.ProcessId -match '^[1-9][0-9]*$' -and (Test-NSRecordedProcess $session.ProcessId $session.Start) -eq 'Alive') {
        $ids.Add([int]$session.ProcessId)
    }
    $lease = Read-NSLease $NightshiftDir
    if ($null -ne $lease -and $lease.ProcessId -match '^[1-9][0-9]*$' -and (Test-NSRecordedProcess $lease.ProcessId $lease.Start) -eq 'Alive') {
        if (-not $ids.Contains([int]$lease.ProcessId)) { $ids.Add([int]$lease.ProcessId) }
    }
    $now = Get-NSUnixTime
    $window = Get-NSIdleWindowMinutes $Workspace
    if ($ids.Count -eq 0) {
        $verdict = Get-NSIdleVerdict -Pulse $pulse -Changed $changed -Known 1 -Delta 0 -Busy 0 -Since $state.Since -Now $now -Window $window -Stuck 0
    }
    else {
        # A host process outside the worker tree means stand by. Windows has no
        # portable cwd, so any other process of that name counts; POSIX also
        # requires the working directory to be this project.
        if ($HostName -in @('claude', 'codex')) {
            $outside = $false
            try {
                $hostRows = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId -ErrorAction Stop)
            }
            catch { $hostRows = @() }
            if ($hostRows.Count -gt 0) {
                $hostParent = @{}
                foreach ($row in $hostRows) { $hostParent[[int]$row.ProcessId] = [int]$row.ParentProcessId }
                foreach ($proc in @(Get-Process -Name $HostName -ErrorAction SilentlyContinue)) {
                    $inTree = $false
                    foreach ($id in $ids) {
                        if (Test-NSIdleDescendant -Parent $hostParent -Root $id -Candidate $proc.Id) {
                            $inTree = $true
                        }
                    }
                    if (-not $inTree) { $outside = $true }
                }
            }
            if ($outside) { return 'standby' }
        }
        $sample = Get-NSIdleTreeSample -ProcessIds @($ids.ToArray())
        $delta = [long]0
        if ($state.Cpu -match '^-?[0-9]+$' -and $sample.Known -eq 1) {
            $delta = [long]$sample.Cpu - [long]$state.Cpu
        }
        $verdict = Get-NSIdleVerdict -Pulse $pulse -Changed $changed -Known $sample.Known -Delta $delta -Busy $sample.Busy -Since $state.Since -Now $now -Window $window -Stuck 0
        if ($verdict -in @('pending', 'due') -and [string]::IsNullOrEmpty($state.Cpu)) { $state.Cpu = [string]$sample.Cpu }
        $state.Pids = ($ids -join ' ')
    }
    switch ($verdict) {
        'busy' { Clear-NSIdleWatch $NightshiftDir; return 'standby' }
        'unavailable' { return 'unavailable' }
        'stuck' { return 'stuck' }
        'pending' {
            if ($state.Since -notmatch '^[0-9]+$') { $state.Since = [string]$now }
            if ([string]::IsNullOrEmpty([string]$state.Bytes)) { $state.Bytes = [string]$bytes }
            if ($ids.Count -eq 0) {
                $state.Evidence = 'pulse stale, transcript unchanged, no recorded process'
            }
            else {
                $state.Evidence = "pulse stale, transcript unchanged, cpu $(Format-NSIdleCpu $delta), no busy child"
            }
            Write-NSIdleState $NightshiftDir $state
            return 'standby'
        }
        'due' {
            if ($state.Since -notmatch '^[0-9]+$') { $state.Since = [string]$now }
            $mins = [int]([Math]::Floor(($now - [long]$state.Since) / 60))
            if ($mins -lt 1) { $mins = 1 }
            if ($ids.Count -eq 0) {
                $state.Evidence = 'pulse stale, transcript unchanged, no recorded process'
                $state.Episode = 1
                Write-NSIdleState $NightshiftDir $state
                Write-NSControlLog $NightshiftDir ("watchman: worker quiet for $mins min $([char]0x2014) $($state.Evidence) $([char]0x2014) reviving")
                return 'revive'
            }
            $state.Evidence = "pulse stale, transcript unchanged, cpu $(Format-NSIdleCpu $delta), no busy child"
            Write-NSControlLog $NightshiftDir ("watchman: worker alive but idle for $mins min $([char]0x2014) $($state.Evidence) $([char]0x2014) stopping it and reviving")
            if (Stop-NSIdleTree -ProcessIds @($ids.ToArray())) {
                $state.Episode = 1
                Write-NSIdleState $NightshiftDir $state
                return 'revive'
            }
            Write-NSControlLog $NightshiftDir ('watchman: idle worker could not be stopped ' + [char]0x2014 + ' not reviving beside it')
            return 'hold'
        }
    }
    return 'standby'
}

# Quote-NSWindowsArgument, Quote-NSPowerShellLiteral and Get-NSAgentArgumentLine build the hidden
# powershell.exe command line that starts a headless agent, for the watchman and for a run started in
# the background alike.
function Quote-NSWindowsArgument {
    param([AllowEmptyString()][string]$Value)
    if ($Value -notmatch '[\s"]' -and -not [string]::IsNullOrEmpty($Value)) {
        return $Value
    }
    $builder = New-Object Text.StringBuilder
    $null = $builder.Append('"')
    $slashes = 0
    foreach ($character in $Value.ToCharArray()) {
        if ($character -eq '\') {
            $slashes++
            continue
        }
        if ($character -eq '"') {
            $null = $builder.Append(('\' * (($slashes * 2) + 1)))
            $null = $builder.Append('"')
            $slashes = 0
            continue
        }
        if ($slashes -gt 0) {
            $null = $builder.Append(('\' * $slashes))
            $slashes = 0
        }
        $null = $builder.Append($character)
    }
    if ($slashes -gt 0) {
        $null = $builder.Append(('\' * ($slashes * 2)))
    }
    $null = $builder.Append('"')
    return $builder.ToString()
}

function Quote-NSPowerShellLiteral {
    param([AllowEmptyString()][string]$Value)
    return "'" + $Value.Replace("'", "''") + "'"
}

# Get-NSAgentInvocation <command> <arguments> [-OutputPath] [-ResultPath] [-NightshiftDir] - the
# PowerShell script that runs one agent command and passes its exit code back. With an output path
# the command's output is appended there; with a result path its exit code and the time it ended
# are appended there as `exit=` and `ended=` lines, as ns_start_background_worker records them.
# With a nightshift dir, a helper whose command exits 0, and whose run has not ended, is closed.
# A command that exits with an error leaves the run open, so its status names that exit.
function Get-NSAgentInvocation {
    param(
        [Parameter(Mandatory = $true)][string]$CommandName,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][Collections.Generic.List[string]]$CommandArguments,
        [AllowEmptyString()][string]$OutputPath = '',
        [AllowEmptyString()][string]$ResultPath = '',
        [AllowEmptyString()][string]$NightshiftDir = ''
    )
    $invocation = '& { '
    if ($ResultPath.Length -gt 0) {
        # The launch is recorded before the CLI starts, so a start check counts from the CLI's start
        # rather than from powershell.exe's.
        $invocation += 'Add-Content -LiteralPath ' + (Quote-NSPowerShellLiteral $ResultPath) +
            ' -Value ("launched=" + (Get-Date -Format ''yyyy-MM-dd HH:mm:ss zzz'')) -ErrorAction SilentlyContinue; '
    }
    $invocation += '& ' + (Quote-NSPowerShellLiteral $CommandName)
    foreach ($argument in $CommandArguments) {
        $invocation += ' ' + (Quote-NSPowerShellLiteral $argument)
    }
    if ($OutputPath.Length -gt 0) { $invocation += ' *>> ' + (Quote-NSPowerShellLiteral $OutputPath) }
    $invocation += '; $nsOk = $?; $nsExit = $LASTEXITCODE; ' +
        '$nsCode = $(if ($null -ne $nsExit) { $nsExit } elseif ($nsOk) { 0 } else { 1 }); '
    if ($ResultPath.Length -gt 0) {
        $invocation += 'Add-Content -LiteralPath ' + (Quote-NSPowerShellLiteral $ResultPath) +
            ' -Value @("exit=$nsCode", ("ended=" + (Get-Date -Format ''yyyy-MM-dd HH:mm:ss zzz''))) -ErrorAction SilentlyContinue; '
    }
    if ($NightshiftDir.Length -gt 0) {
        $module = Join-Path $script:NSPluginRoot 'lib/Nightshift.psm1'
        $invocation += 'try { if ($nsCode -eq 0 -and -not [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN)) { ' +
            'Import-Module ' + (Quote-NSPowerShellLiteral $module) + ' -DisableNameChecking; ' +
            '$nsParent = Get-NSHelperParent ' + (Quote-NSPowerShellLiteral $NightshiftDir) + '; ' +
            'if ($nsParent.Length -gt 0) { ' +
            '$nsEnded = Get-NSLayoutPath ' + (Quote-NSPowerShellLiteral $NightshiftDir) + ' ''ended''; ' +
            'if (-not (Test-Path -LiteralPath $nsEnded -PathType Leaf) -or (Test-NSReparsePoint $nsEnded)) { ' +
            '[void](Invoke-NSHelperEnd ' + (Quote-NSPowerShellLiteral $NightshiftDir) + ' $nsParent ''the worker finished'') ' +
            '} } } } catch { }; '
    }
    $invocation += 'exit $nsCode }'
    return $invocation
}

# The powershell.exe argument line that runs one agent command and passes its exit code back.
function Get-NSAgentArgumentLine {
    param(
        [Parameter(Mandatory = $true)][string]$CommandName,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][Collections.Generic.List[string]]$CommandArguments,
        [AllowEmptyString()][string]$OutputPath = '',
        [AllowEmptyString()][string]$ResultPath = '',
        [AllowEmptyString()][string]$NightshiftDir = ''
    )
    $invocation = Get-NSAgentInvocation $CommandName $CommandArguments -OutputPath $OutputPath -ResultPath $ResultPath -NightshiftDir $NightshiftDir
    $arguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', $invocation)
    return (($arguments | ForEach-Object { Quote-NSWindowsArgument $_ }) -join ' ')
}

# Test-NSWorkerNameOk <value> - a model or effort that can be one argument. Mirrors ns_worker_name_ok.
function Test-NSWorkerNameOk {
    param([AllowEmptyString()][string]$Value)
    if ([string]::IsNullOrEmpty($Value) -or $Value.Length -gt 120 -or $Value.StartsWith('-')) { return $false }
    $stripped = $Value.Replace('[', '').Replace(']', '').Replace('=', '').Replace(',', '')
    return $stripped -cmatch '^[A-Za-z0-9._:+-]+$'
}

# Get-NSWorkerCarriedEffort <model> - the effort a Cursor model id already names, or empty.
function Get-NSWorkerCarriedEffort {
    param([AllowEmptyString()][string]$Model)
    $mark = '[effort='
    $at = $Model.IndexOf($mark)
    if ($at -ge 0) {
        $rest = $Model.Substring($at + $mark.Length)
        $end = $rest.IndexOf(']')
        if ($end -ge 0) { $rest = $rest.Substring(0, $end) }
        $comma = $rest.IndexOf(',')
        if ($comma -ge 0) { $rest = $rest.Substring(0, $comma) }
        return $rest
    }
    foreach ($suffix in @('xhigh-fast', 'high-fast', 'medium-fast', 'low-fast', 'max-fast', 'xhigh', 'high', 'medium', 'low', 'max')) {
        if ($Model.EndsWith('-' + $suffix, [StringComparison]::Ordinal)) { return $suffix }
    }
    return ''
}

# Get-NSWorkerExtraValue <model|effort> <host> <args> - the passthrough value, or $null when unset.
# Mirrors ns_worker_extra_value.
function Get-NSWorkerExtraValue {
    param(
        [Parameter(Mandatory = $true)][string]$Kind,
        [Parameter(Mandatory = $true)][string]$HostName,
        [AllowEmptyCollection()][string[]]$Extra = @()
    )
    $want = ''
    foreach ($tok in @($Extra)) {
        if ($want -ceq 'model' -or $want -ceq 'effort') {
            if ($want -ceq $Kind) { return $tok }
            $want = ''
            continue
        }
        if ($want -ceq 'config') {
            $want = ''
            if ($tok.StartsWith('model_reasoning_effort=', [StringComparison]::Ordinal) -and $Kind -ceq 'effort') {
                return $tok.Substring('model_reasoning_effort='.Length)
            }
            continue
        }
        if ($tok -ceq '--') { return $null }
        if ($tok.StartsWith('--model=', [StringComparison]::Ordinal)) {
            if ($Kind -ceq 'model') { return $tok.Substring('--model='.Length) }
            continue
        }
        if ($tok -ceq '--model') { $want = 'model'; continue }
        if ($tok.StartsWith('--effort=', [StringComparison]::Ordinal)) {
            if ($Kind -ceq 'effort') { return $tok.Substring('--effort='.Length) }
            continue
        }
        if ($tok -ceq '--effort') { $want = 'effort'; continue }
        if ($HostName -ceq 'codex' -and $tok -ceq '-m' -and $Kind -ceq 'model') { $want = 'model'; continue }
        if ($HostName -ceq 'codex' -and $tok -ceq '-c' -and $Kind -ceq 'effort') { $want = 'config'; continue }
    }
    return $null
}

# Resolve-NSWorkerLaunchChoice <host> <model> <effort> [extra] - the host's flags for --model and
# --effort, and the values to record. A passthrough option wins. Cursor joins a base name and an
# effort; a name that already carries a different effort sets Error and names both. Mirrors
# ns_worker_launch_choice.
function Resolve-NSWorkerLaunchChoice {
    param(
        [Parameter(Mandatory = $true)][string]$HostName,
        [AllowEmptyString()][string]$Model = '',
        [AllowEmptyString()][string]$Effort = '',
        [AllowEmptyCollection()][string[]]$Extra = @()
    )
    $flags = New-Object Collections.Generic.List[string]
    $result = [pscustomobject]@{ Flags = @(); Model = ''; Effort = ''; Error = '' }
    if (@($Extra).Count -gt 0) {
        if ($null -ne (Get-NSWorkerExtraValue 'model' $HostName $Extra)) { $Model = '' }
        if ($null -ne (Get-NSWorkerExtraValue 'effort' $HostName $Extra)) { $Effort = '' }
        if ($HostName -ceq 'cursor' -and $null -ne (Get-NSWorkerExtraValue 'model' 'cursor' $Extra)) { $Effort = '' }
    }
    if ([string]::IsNullOrEmpty($Model) -and [string]::IsNullOrEmpty($Effort)) { return $result }
    if (-not [string]::IsNullOrEmpty($Model) -and -not (Test-NSWorkerNameOk $Model)) {
        $result.Error = "$HostName model $Model is not a model name"
        return $result
    }
    if (-not [string]::IsNullOrEmpty($Effort) -and -not (Test-NSWorkerNameOk $Effort)) {
        $result.Error = "$HostName effort $Effort is not an effort name"
        return $result
    }
    if ($HostName -ceq 'cursor') {
        if ([string]::IsNullOrEmpty($Model)) {
            $result.Error = "cursor needs a model to carry --effort $Effort"
            return $result
        }
        if (-not [string]::IsNullOrEmpty($Effort)) {
            $carried = Get-NSWorkerCarriedEffort $Model
            if (-not [string]::IsNullOrEmpty($carried) -and $carried -cne $Effort) {
                $result.Error = "cursor model $Model already carries $carried, and --effort is $Effort"
                return $result
            }
            if ([string]::IsNullOrEmpty($carried)) {
                $joined = "$Model-$Effort"
                if (-not (Test-NSWorkerNameOk $joined)) {
                    $result.Error = "cursor model $joined is not a model name"
                    return $result
                }
                $Model = $joined
            }
        }
        $flags.Add('--model')
        $flags.Add($Model)
    }
    elseif ($HostName -ceq 'codex') {
        if (-not [string]::IsNullOrEmpty($Model)) { $flags.Add('-m'); $flags.Add($Model) }
        if (-not [string]::IsNullOrEmpty($Effort)) { $flags.Add('-c'); $flags.Add("model_reasoning_effort=$Effort") }
    }
    else {
        if (-not [string]::IsNullOrEmpty($Model)) { $flags.Add('--model'); $flags.Add($Model) }
        if (-not [string]::IsNullOrEmpty($Effort)) { $flags.Add('--effort'); $flags.Add($Effort) }
    }
    $result.Flags = $flags.ToArray()
    $result.Model = $Model
    $result.Effort = $Effort
    return $result
}

# Add-NSWorkerChoiceBeforePrompt <arguments> <flags> - insert flag words before the last argument.
function Add-NSWorkerChoiceBeforePrompt {
    param(
        [Parameter(Mandatory = $true)][Collections.Generic.List[string]]$Arguments,
        [AllowEmptyCollection()][string[]]$Flags = @()
    )
    if (@($Flags).Count -eq 0 -or $Arguments.Count -eq 0) { return }
    $held = $Arguments[$Arguments.Count - 1]
    $Arguments.RemoveAt($Arguments.Count - 1)
    foreach ($flag in $Flags) { $Arguments.Add([string]$flag) }
    $Arguments.Add($held)
}

# Add-NSRevivalWorkerChoice <ns> <host> <command> <arguments> - repeat the recorded model and effort
# on a host CLI revival. Returns the recorded model and effort. Mirrors ns_worker_revival_flags.
function Add-NSRevivalWorkerChoice {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$HostName,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$CommandName,
        [Parameter(Mandatory = $true)][Collections.Generic.List[string]]$Arguments
    )
    $recorded = [pscustomobject]@{ Model = ''; Effort = '' }
    $base = [IO.Path]::GetFileName($CommandName)
    if (@('claude', 'codex', 'agent', 'cursor-agent', 'agy', 'antigravity') -notcontains $base) { return $recorded }
    if (-not (Test-NSLayoutKey $NightshiftDir 'worker-result')) { return $recorded }
    $path = Get-NSLayoutPath $NightshiftDir 'worker-result'
    if ((Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) { return $recorded }
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        if ($line.StartsWith('model=', [StringComparison]::Ordinal)) { $recorded.Model = $line.Substring(6) }
        elseif ($line.StartsWith('effort=', [StringComparison]::Ordinal)) { $recorded.Effort = $line.Substring(7) }
    }
    if ([string]::IsNullOrEmpty($recorded.Model) -and [string]::IsNullOrEmpty($recorded.Effort)) { return $recorded }
    if ($null -ne (Get-NSWorkerExtraValue 'model' $HostName $Arguments.ToArray())) { return $recorded }
    if ($HostName -ceq 'cursor' -and (Get-NSCursorLaunch $NightshiftDir).ModelKnown) { return $recorded }
    $choice = Resolve-NSWorkerLaunchChoice $HostName $recorded.Model $recorded.Effort
    if ([string]::IsNullOrEmpty($choice.Error)) { Add-NSWorkerChoiceBeforePrompt $Arguments $choice.Flags }
    return $recorded
}

# Set-NSWorkerPassthroughChoice <result> <host> <extra> - record a model or effort the passthrough
# set. A Cursor --model is the whole choice, so an effort beside it is not recorded.
function Set-NSWorkerPassthroughChoice {
    param(
        [Parameter(Mandatory = $true)]$Result,
        [Parameter(Mandatory = $true)][string]$HostName,
        [AllowEmptyCollection()][string[]]$Extra = @()
    )
    if (@($Extra).Count -eq 0) { return }
    $passModel = Get-NSWorkerExtraValue 'model' $HostName $Extra
    if ($null -ne $passModel) { $Result.Model = [string]$passModel }
    if ($HostName -ceq 'cursor' -and $null -ne $passModel) {
        $Result.Effort = ''
        return
    }
    $passEffort = Get-NSWorkerExtraValue 'effort' $HostName $Extra
    if ($null -ne $passEffort) { $Result.Effort = [string]$passEffort }
}

# Get-NSBackgroundWorkerCommand <workspace> <host> <scope> <prompt> - the headless command that starts
# a fresh worker on <host> with <prompt>: the command each host's watchman uses for a fresh revival,
# at the same launch scope. An owner's watchAgent replaces it, as it does for the watchman. Cursor
# gets a CLI chat minted first, recorded where its watchman resumes it. The workspace that holds the
# run folder is added as a working folder of the session on each host whose CLI has the option
# (Cursor's --workspace already is the workspace). Returns Name and Arguments,
# or Error naming why there is none. Mirrors ns_background_worker_program and ns_start_background_worker.
function Get-NSBackgroundWorkerCommand {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][ValidateSet('claude', 'codex', 'cursor')][string]$HostName,
        [Parameter(Mandatory = $true)][string]$Scope,
        [Parameter(Mandatory = $true)][string]$Prompt,
        # Plan the command without starting anything: no chat is minted for a host that needs one.
        [switch]$DeferCursorChat,
        [AllowEmptyString()][string]$Model = '',
        [AllowEmptyString()][string]$Effort = '',
        [AllowEmptyCollection()][string[]]$ExtraArguments = @()
    )
    $arguments = New-Object Collections.Generic.List[string]
    $result = [pscustomobject]@{ Name = ''; Arguments = $arguments; Error = ''; Session = ''; Model = ''; Effort = '' }
    if ($Scope -clike 'unavailable:*') {
        $result.Error = Get-NSRecoveryRefusal $Scope
        return $result
    }
    $agent = Get-NSRule $Workspace 'watchAgent' ([string]$env:NIGHTSHIFT_WATCH_AGENT)
    if (-not [string]::IsNullOrWhiteSpace($agent)) {
        # The owner's command line is split on whitespace, exactly as the watchman splits it.
        $tokens = @($agent.Trim() -split '\s+' | Where-Object { -not [string]::IsNullOrEmpty($_) })
        $result.Name = $tokens[0].Trim("'`"")
        foreach ($token in @($tokens | Select-Object -Skip 1)) { $arguments.Add($token.Trim("'`"")) }
        $arguments.Add($Prompt)
        $choice = Resolve-NSWorkerLaunchChoice $HostName $Model $Effort $ExtraArguments
        if (-not [string]::IsNullOrEmpty($choice.Error)) { $result.Error = $choice.Error; return $result }
        Add-NSWorkerChoiceBeforePrompt $arguments $choice.Flags
        $result.Model = [string]$choice.Model
        $result.Effort = [string]$choice.Effort
        Set-NSWorkerPassthroughChoice $result $HostName $ExtraArguments
        return $result
    }
    # The host's own command line. A model and effort the passthrough already sets are left off
    # here; the caller's arguments carry them. A disagreement is refused before Cursor mints a chat.
    $choice = Resolve-NSWorkerLaunchChoice $HostName $Model $Effort $ExtraArguments
    if (-not [string]::IsNullOrEmpty($choice.Error)) { $result.Error = $choice.Error; return $result }
    $command = Invoke-NSHostBehaviour $HostName 'Get-NSHostWorkerCommand' @($Workspace, $Scope, [bool]$DeferCursorChat, [string]$choice.Model, [string]$choice.Effort)
    if ($null -eq $command) {
        $result.Error = "$HostName has no headless launch at launch scope $Scope"
        return $result
    }
    $result.Name = [string]$command.Name
    $result.Session = [string]$command.Session
    if ([string]$command.Error -ne '') {
        $result.Error = [string]$command.Error
        return $result
    }
    $result.Model = [string]$command.Model
    $result.Effort = [string]$command.Effort
    Set-NSWorkerPassthroughChoice $result $HostName $ExtraArguments
    if ($DeferCursorChat -and $command.Planned) { return $result }
    foreach ($argument in @($command.Arguments)) { $arguments.Add([string]$argument) }
    $arguments.Add($Prompt)
    return $result
}

# Get-NSDefaultRevivalArguments - the arguments of a host's default revival, after the program name,
# from the host's own Get-NSHostRevivalArguments. Mirrors the watchmen's rungs.
function Get-NSDefaultRevivalArguments {
    param(
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$SessionId,
        [bool]$Resume,
        [bool]$Fresh,
        [Parameter(Mandatory = $true)][string]$LaunchScope,
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Prompt
    )
    $arguments = Invoke-NSHostBehaviour $HostName 'Get-NSHostRevivalArguments' @($SessionId, $Resume, $Fresh, $LaunchScope, $Workspace, $Prompt)
    if ($null -eq $arguments) { throw "nightshift: $HostName has no default revival" }
    return , @($arguments)
}

# Get-NSWorkerProgressMark <nightshift-dir> <workspace> - the clock-out gate's stall fingerprint as it
# stands at a headless worker's launch. The launcher hands it to the worker as NIGHTSHIFT_WORKER_MARK,
# so the gate can tell a worker that moved nothing from one that worked and then stalled.
# Mirrors ns_worker_progress_mark.
function Get-NSWorkerProgressMark {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Workspace
    )
    $ticked = 0
    try { $ticked = [int](Get-NSBoxCounts (Get-NSLayoutPath $NightshiftDir 'punch-list')).Ticked } catch { $ticked = 0 }
    return ([string]$ticked + ':' + (Get-NSProgressToken $Workspace))
}

# Test-NSWorkerBlocked <fingerprint> - true for a headless worker that has moved nothing since its
# launch: its stall fingerprint still equals the mark its launcher recorded. Mirrors ns_gate_worker_blocked.
function Test-NSWorkerBlocked {
    param([Parameter(Mandatory = $true)][string]$Fingerprint)
    return (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_WORKER_MARK) -and
        -not [string]::IsNullOrEmpty($env:NIGHTSHIFT_LEASE_NONCE) -and $Fingerprint -ceq $env:NIGHTSHIFT_WORKER_MARK)
}

# Set-NSWorkerRevivalHold <nightshift-dir> - record that this worker is told to park what blocks it
# and end. The watchman revives nobody while the record stands; Start clears it.
# Mirrors ns_gate_hold_worker_revival.
function Set-NSWorkerRevivalHold {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'worker-blocked'
    if (Test-NSReparsePoint $path) { Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue }
    $null = Write-NSAtomicLines -Path $path -Lines @([string]$env:NIGHTSHIFT_LEASE_NONCE)
}

# Clear-NSWorkerRevivalHold <nightshift-dir> - drop the hold that stops revival. A turn that ended
# at a usage limit is not a worker stuck on the owner. Mirrors ns_clear_worker_block.
function Clear-NSWorkerRevivalHold {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'worker-blocked'
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    }
}

# Test-NSWorkerReleaseDue <nightshift-dir> - true at the next stop of the worker the hold names.
# Mirrors ns_gate_worker_release_due.
function Test-NSWorkerReleaseDue {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if ([string]::IsNullOrEmpty($env:NIGHTSHIFT_LEASE_NONCE)) { return $false }
    $path = Get-NSLayoutPath $NightshiftDir 'worker-blocked'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) { return $false }
    $lines = @([IO.File]::ReadAllLines($path))
    return ($lines.Count -gt 0 -and $lines[0].TrimEnd("`r") -ceq $env:NIGHTSHIFT_LEASE_NONCE)
}

# Test-NSWorkerRevivalHeld <nightshift-dir> - true while a released blocked worker's hold stands.
function Test-NSWorkerRevivalHeld {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'worker-blocked'
    return ((Test-Path -LiteralPath $path -PathType Leaf) -and -not (Test-NSReparsePoint $path))
}

# Get-NSBlockedWorkerMessage <nightshift-dir> - the instruction a worker gets when nothing it could do
# moved the shift since its launch. Mirrors ns_gate_blocked_worker_message.
function Get-NSBlockedWorkerMessage {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return ('Nothing has moved this shift since this headless session started: no tick, no commit, no checkpoint. Something blocks you that only the owner can clear (a refused folder, a permission prompt nobody can answer, a missing tool). Write it as one entry in ' +
        (Get-NSLayoutName $NightshiftDir 'parking-lot') +
        ': what you tried, what was refused, and what would unblock it. Then end your turn: this session will be let go, and the watchman will not start another worker on this run until Start is run again.')
}

# Get-NSRunHelpers <state-dir> <parent> - every helper run whose record names <parent>, ordinal
# order. Mirrors ns_run_helpers.
function Get-NSRunHelpers {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Parent
    )
    $out = New-Object Collections.Generic.List[string]
    foreach ($run in (Get-NSLayoutRuns $NightshiftDir)) {
        if ((Get-NSLayoutHelperField $NightshiftDir $run 'parent') -ceq $Parent) { $out.Add($run) }
    }
    return , $out.ToArray()
}

# Get-NSSessionLaunchEffort <state-dir> - the effort on this run's launch record, or empty.
# The host transcript does not carry effort, so a session copies this instead of guessing one
# from the model id. Mirrors ns_session_launch_effort.
function Get-NSSessionLaunchEffort {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $run = [string]$env:NIGHTSHIFT_RUN
    if ($run.Length -gt 0) { return (Get-NSWorkerResultField $NightshiftDir $run 'effort') }
    if (-not (Test-NSLayoutKey $NightshiftDir 'worker-result')) { return '' }
    $file = Get-NSLayoutPath $NightshiftDir 'worker-result'
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return '' }
    $value = ''
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        $line = $line.TrimEnd("`r")
        if ($line.StartsWith('effort=', [StringComparison]::Ordinal)) { $value = $line.Substring(7) }
    }
    return $value
}

# Get-NSWorkerResultField <state-dir> <run> <field> - one field=value line of <run>'s worker-result
# record, the last when there are several; empty when there is none. Mirrors ns_worker_result_field.
function Get-NSWorkerResultField {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Run,
        [Parameter(Mandatory = $true)][string]$Field
    )
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Run
    try { $file = Get-NSLayoutPath $NightshiftDir 'worker-result' } finally { $env:NIGHTSHIFT_RUN = $saved }
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return '' }
    $value = ''
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        $line = $line.TrimEnd("`r")
        if ($line.StartsWith("$Field=", [StringComparison]::Ordinal)) { $value = $line.Substring($Field.Length + 1) }
    }
    return $value
}

# Get-NSHelperWorkerPid <state-dir> <helper> - the pid of the helper's worker while its run has not
# ended and the process its lease names is alive; empty otherwise. A custom worker has no lease;
# its worker-result pid counts while that process is alive and the host is not one this plugin
# ships. Mirrors ns_helper_running.
function Get-NSHelperWorkerPid {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Helper
    )
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Helper
    try {
        if (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'ended') -PathType Leaf) { return '' }
        $lease = Read-NSLease $NightshiftDir
        if ($null -ne $lease -and -not [string]::IsNullOrEmpty($lease.ProcessId) -and
            (Test-NSRecordedProcess $lease.ProcessId $lease.Start) -ceq 'Alive') { return [string]$lease.ProcessId }
        $pidText = Get-NSWorkerResultField $NightshiftDir $Helper 'pid'
        $hostName = Get-NSWorkerResultField $NightshiftDir $Helper 'host'
        if ($pidText -match '^[0-9]+$' -and ($hostName -cnotin (Get-NSHostNames))) {
            $alive = Get-Process -Id ([int]$pidText) -ErrorAction SilentlyContinue
            if ($null -ne $alive -and -not $alive.HasExited) { return $pidText }
        }
        return ''
    }
    finally { $env:NIGHTSHIFT_RUN = $saved }
}

# Get-NSRunHeldItems <state-dir> <run> - the ids of the items helpers of <run> are working now.
# Mirrors ns_run_held_items.
function Get-NSRunHeldItems {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Run
    )
    $out = New-Object Collections.Generic.List[string]
    if ([string]::IsNullOrEmpty($Run)) { return , $out.ToArray() }
    foreach ($helper in (Get-NSRunHelpers $NightshiftDir $Run)) {
        if ((Get-NSHelperWorkerPid $NightshiftDir $helper).Length -eq 0) { continue }
        $item = Get-NSLayoutHelperField $NightshiftDir $helper 'item'
        if ($item.Length -gt 0) { $out.Add($item) }
    }
    return , $out.ToArray()
}

# Stop-NSHelper <state-dir> <helper> <reason> - stop one helper run: a stop-work order in its own
# folder, then its worker, when its lease names one that is still the recorded process, is ended
# with every process it started. Work the helper left in its worktree stays on disk. Returns
# 'stopped', 'absent' (no live worker) or 'unverified' (a pid that cannot be shown to be the worker
# is left running). Mirrors ns_helper_stop.
function Stop-NSHelper {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Helper,
        [Parameter(Mandatory = $true)][string]$Reason
    )
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Helper
    try {
        $stop = Get-NSLayoutPath $NightshiftDir 'stop'
        if ((Test-NSReparsePoint $stop) -or -not (Test-Path -LiteralPath $stop)) {
            Remove-Item -LiteralPath $stop -Force -ErrorAction SilentlyContinue
            try { [IO.File]::WriteAllText($stop, ('{0} {1} {2}' -f $Reason, $script:NSDot, (Get-NSLocalNow -Seconds)) + "`n", (New-Object Text.UTF8Encoding($false))) }
            catch { $null = $_ }
        }
        $lease = Read-NSLease $NightshiftDir
    }
    finally { $env:NIGHTSHIFT_RUN = $saved }
    if ($null -eq $lease -or [string]::IsNullOrEmpty($lease.ProcessId)) {
        $customPid = Get-NSWorkerResultField $NightshiftDir $Helper 'pid'
        $customHost = Get-NSWorkerResultField $NightshiftDir $Helper 'host'
        if ($customPid -match '^[0-9]+$' -and ($customHost -cnotin (Get-NSHostNames))) {
            $alive = Get-Process -Id ([int]$customPid) -ErrorAction SilentlyContinue
            if ($null -ne $alive -and -not $alive.HasExited) {
                $workerId = [int]$customPid
                if (Test-NSWindows) {
                    $null = & taskkill.exe /T /F /PID $workerId 2>&1
                }
                else {
                    $null = & /bin/kill -TERM -- "-$workerId" 2>&1
                    if ($LASTEXITCODE -ne 0) { Stop-Process -Id $workerId -ErrorAction SilentlyContinue }
                }
                return 'stopped'
            }
        }
        return 'absent'
    }
    switch (Test-NSRecordedProcess $lease.ProcessId $lease.Start) {
        'Dead' { return 'absent' }
        'Alive' { }
        default { return 'unverified' }
    }
    $workerId = [int]$lease.ProcessId
    if (Test-NSWindows) {
        $null = & taskkill.exe /T /F /PID $workerId 2>&1
    }
    else {
        $null = & /bin/kill -TERM -- "-$workerId" 2>&1
        if ($LASTEXITCODE -ne 0) { Stop-Process -Id $workerId -ErrorAction SilentlyContinue }
    }
    return 'stopped'
}

# Get-NSHelperProgress <state-dir> <helper> - what a running helper has to show. Reads the run named in
# NIGHTSHIFT_RUN. Mirrors ns_helper_progress.
function Get-NSHelperProgress {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $text = ''
    $workspace = Split-Path -Parent $NightshiftDir
    $tree = [string](Get-NSShiftWorktreeField $workspace 'path')
    $base = [string](Get-NSShiftWorktreeField $workspace 'base')
    if ($base.Length -gt 0 -and $tree.Length -gt 0 -and (Test-Path -LiteralPath $tree -PathType Container)) {
        $count = Invoke-NSGitCommand $tree @('rev-list', '--count', "$base..HEAD")
        if ($count.ExitCode -eq 0) {
            $text += ', ' + ([string]$count.Text).Trim() + ' commit(s)'
            $changed = Invoke-NSGitCommand $tree @('status', '--porcelain')
            if (([string]$changed.Text).Trim().Length -gt 0) { $text += ', uncommitted changes' }
            else { $text += ', clean worktree' }
        }
    }
    $pulse = Get-NSLayoutPath $NightshiftDir 'pulse'
    if ((Test-Path -LiteralPath $pulse -PathType Leaf) -and -not (Test-NSReparsePoint $pulse)) {
        $age = [DateTime]::UtcNow - [IO.File]::GetLastWriteTimeUtc($pulse)
        $text += ', last tool call ' + [string][int][Math]::Floor($age.TotalMinutes) + 'm ago'
    }
    return $text
}

# Get-NSHelperStatus <state-dir> <helper> - one line for Status: the helper, its item, its branch,
# and `running (pid N)` with its progress while the worker its lease names is alive, `ended` once its run has clocked
# out, or `not running`. Mirrors ns_helper_status.
function Get-NSHelperStatus {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Helper
    )
    $item = Get-NSLayoutHelperField $NightshiftDir $Helper 'item'
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Helper
    try {
        $ended = Get-NSLayoutPath $NightshiftDir 'ended'
        $state = 'not running'
        if ((Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended)) { $state = 'ended' }
        else {
            $workerPid = Get-NSHelperWorkerPid $NightshiftDir $Helper
            if ($workerPid.Length -gt 0) { $state = "running (pid $workerPid)" + (Get-NSHelperProgress $NightshiftDir) }
        }
        if (-not $state.StartsWith('running', [StringComparison]::Ordinal)) {
            $code = Get-NSWorkerResultField $NightshiftDir $Helper 'exit'
            if ($code.Length -gt 0) {
                $state += ", worker exit $code"
                $signal = Get-NSWorkerResultField $NightshiftDir $Helper 'signal'
                if ($signal.Length -gt 0) { $state += " (signal $signal)" }
            }
            $output = Get-NSLayoutPath $NightshiftDir 'worker-output'
            if ((Test-Path -LiteralPath $output -PathType Leaf) -and (Get-Item -LiteralPath $output).Length -gt 0) {
                $state += ', log ' + (Get-NSLayoutName $NightshiftDir 'worker-output')
            }
            # Piping the row list throws under strict mode when no item is open.
            $stillOpen = $false
            foreach ($row in (Get-NSItemRows (Get-NSLayoutPath $NightshiftDir 'punch-list') 'open')) {
                if ($row.Id -ceq $item) { $stillOpen = $true }
            }
            if ($item.Length -gt 0 -and $stillOpen) { $state += ', item still open' }
        }
        $branch = Get-NSShiftWorktreeField (Split-Path -Parent $NightshiftDir) 'branch'
    }
    finally { $env:NIGHTSHIFT_RUN = $saved }
    $line = "$Helper, item $item, $state"
    if ($branch.Length -gt 0) { $line += ", branch $branch" }
    return $line
}

# Stop-NSRunHelpers <state-dir> <run> <reason> - stop every helper run of <run> that has not ended,
# with a line in <run>'s shift log for each. Returns `helper <name> <item> <state>` per helper.
# Mirrors ns_stop_run_helpers.
# Close-NSHelperRun <state-dir> <helper> - close a helper run whose worker is gone: its ended marker
# written, its armed marker removed. Mirrors ns_helper_close.
function Close-NSHelperRun {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Helper)
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Helper
    try {
        $ended = Get-NSLayoutPath $NightshiftDir 'ended'
        $armed = Get-NSLayoutPath $NightshiftDir 'armed'
        if (Test-NSReparsePoint $ended) { Remove-Item -LiteralPath $ended -Force }
        if (-not (Test-Path -LiteralPath $ended -PathType Leaf)) { [IO.File]::WriteAllText($ended, '', (New-Object Text.UTF8Encoding($false))) }
        Remove-Item -LiteralPath $armed -Force -ErrorAction SilentlyContinue
    }
    finally { $env:NIGHTSHIFT_RUN = $saved }
}

function Stop-NSRunHelpers {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Run,
        [Parameter(Mandatory = $true)][string]$Reason
    )
    $lines = New-Object Collections.Generic.List[string]
    if ($Run.Length -eq 0) { return , $lines.ToArray() }
    $saved = $env:NIGHTSHIFT_RUN
    try {
        foreach ($helper in (Get-NSRunHelpers $NightshiftDir $Run)) {
            $env:NIGHTSHIFT_RUN = $helper
            $ended = Get-NSLayoutPath $NightshiftDir 'ended'
            $env:NIGHTSHIFT_RUN = $saved
            if (Test-Path -LiteralPath $ended -PathType Leaf) { continue }
            $state = Stop-NSHelper $NightshiftDir $helper $Reason
            # A helper whose worker is gone will never clock out: its run is closed here, so nothing
            # of it stays armed once its shift has ended.
            if (@('stopped', 'absent') -ccontains $state) { Close-NSHelperRun $NightshiftDir $helper }
            $env:NIGHTSHIFT_RUN = $Run
            Write-NSControlLog $NightshiftDir "helper $helper ${state}: $Reason"
            $env:NIGHTSHIFT_RUN = $saved
            $lines.Add("helper $helper $(Get-NSLayoutHelperField $NightshiftDir $helper 'item') $state")
        }
    }
    finally { $env:NIGHTSHIFT_RUN = $saved }
    return , $lines.ToArray()
}

# Get-NSWorkerCliText <log> - the CLI's own output, every non-empty line on one line, or
# "it printed nothing" when the log is missing or empty. Mirrors ns_worker_cli_text.
function Get-NSWorkerCliText {
    param([AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf) -or (Test-NSReparsePoint $Path)) {
        return 'it printed nothing'
    }
    $lines = @([IO.File]::ReadAllLines($Path) | Where-Object { $_.Trim().Length -gt 0 })
    if ($lines.Count -eq 0) { return 'it printed nothing' }
    foreach ($line in $lines) {
        if ($line.TrimStart().StartsWith('{')) {
            $text = [string](Invoke-NSHostBehaviour 'cursor' 'Get-NSCursorWorkerText' @($Path))
            if ([string]::IsNullOrWhiteSpace($text)) { return 'it printed nothing' }
            return (($text -replace '\s+', ' ').Trim())
        }
    }
    return (($lines -join ' ') -replace '\s+', ' ').Trim()
}

# Get-NSWatchmanChildLastLine <ns> - the last non-empty line of the revival child's output, cut to
# 200 characters. Empty when this layout keeps no child output, or the child printed nothing.
# Mirrors ns_watchman_child_last_line.
function Get-NSWatchmanChildLastLine {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = ''
    try { $path = Get-NSLayoutPath $NightshiftDir 'worker-output' }
    catch { return '' }
    if ([string]::IsNullOrEmpty($path) -or (Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) {
        return ''
    }
    $last = ''
    try { $lines = @([IO.File]::ReadAllLines($path)) }
    catch { return '' }
    foreach ($line in $lines) {
        if ($line.EndsWith("`r")) { $line = $line.TrimEnd("`r") }
        if ($line.Trim().Length -gt 0) { $last = $line }
    }
    if ($last.Length -gt 200) { return $last.Substring(0, 200) }
    return $last
}

# Get-NSCliArguments <rest> - the host CLI's own arguments: everything the script's parameters did not
# take. PowerShell drops a bare -- before a script sees it, so a -- that does arrive is only the
# separator. An option Nightshift does not have reaches the CLI, which names it in its own words.
function Get-NSCliArguments {
    param([AllowNull()][AllowEmptyCollection()][string[]]$Rest)
    $out = New-Object Collections.Generic.List[string]
    $start = 0
    $all = @($Rest)
    if ($all.Count -gt 0 -and $all[0] -ceq '--') { $start = 1 }
    for ($i = $start; $i -lt $all.Count; $i++) {
        if ($null -ne $all[$i]) { $out.Add([string]$all[$i]) }
    }
    return , $out
}

# Add-NSWorkerUsageRecord <ns> [host] [log] - when the host knows how, record a finished CLI
# worker's model and tokens from its log. Silent when the host has no such reading.
# Mirrors ns_worker_usage_record.
function Add-NSWorkerUsageRecord {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$HostName = '',
        [AllowEmptyString()][string]$Log = ''
    )
    # A layout that predates the worker record has nothing to read. Asking for the path
    # throws, and a clock-out on that layout would die before the shift could end.
    $result = ''
    if (Test-NSLayoutKey $NightshiftDir 'worker-result') {
        $result = Get-NSLayoutPath $NightshiftDir 'worker-result'
    }
    if (([string]::IsNullOrEmpty($HostName) -or [string]::IsNullOrEmpty($Log)) -and
        -not [string]::IsNullOrEmpty($result) -and
        (Test-Path -LiteralPath $result -PathType Leaf) -and -not (Test-NSReparsePoint $result)) {
        $fileHost = ''
        $fileLog = ''
        foreach ($line in [IO.File]::ReadAllLines($result)) {
            if ($line.StartsWith('host=', [StringComparison]::Ordinal)) { $fileHost = $line.Substring(5) }
            elseif ($line.StartsWith('output=', [StringComparison]::Ordinal)) { $fileLog = $line.Substring(7) }
        }
        if ([string]::IsNullOrEmpty($HostName)) { $HostName = $fileHost }
        if ([string]::IsNullOrEmpty($Log)) { $Log = $fileLog }
    }
    if ([string]::IsNullOrEmpty($HostName)) {
        $session = Read-NSSession $NightshiftDir
        if ($null -ne $session) { $HostName = [string]$session.HostName }
    }
    if ([string]::IsNullOrEmpty($Log) -and (Test-NSLayoutKey $NightshiftDir 'worker-output')) {
        $Log = Get-NSLayoutPath $NightshiftDir 'worker-output'
    }
    if ([string]::IsNullOrEmpty($HostName) -or [string]::IsNullOrEmpty($Log)) { return }
    if (-not (Test-Path -LiteralPath $Log -PathType Leaf) -or (Test-NSReparsePoint $Log)) { return }
    $null = Invoke-NSHostBehaviour $HostName 'Add-NSHostWorkerUsage' @($NightshiftDir, $Log)
}

# Format-NSRetryArgument - one word of the command a refusal tells the coordinator to run again.
function Format-NSRetryArgument {
    param([AllowEmptyString()][string]$Value)
    if ($Value -cmatch '^[A-Za-z0-9_./:=+@,-]+$') { return $Value }
    return "'" + $Value.Replace("'", "'\''") + "'"
}

# Start-NSBackgroundWorker - start a headless worker on a run nobody works yet, the way a revival
# starts one: the lease is taken for it first and its process attached, so the worker's hooks bind it
# to the run and anything that asks finds it alive. Hidden and not waited on, so it outlives the
# conversation that started it. ExtraArguments are the caller's own, placed just before the prompt,
# so no host file changes; with none, the command is the one the host wrote. Its output goes to the
# run's worker-output log, and the run's
# worker-result record says which host worked it and its session when there is one, and gets its
# exit code and when it ended. Returns the pid, or 0 when the lease cannot be taken or the process
# does not start. Mirrors ns_start_background_worker.
function Start-NSBackgroundWorker {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateSet('claude', 'codex', 'cursor')][string]$HostName,
        [Parameter(Mandatory = $true)][string]$WorkTarget,
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$CommandName,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][Collections.Generic.List[string]]$CommandArguments,
        [AllowEmptyString()][string]$Session = '',
        [AllowEmptyString()][string]$Model = '',
        [AllowEmptyString()][string]$Effort = '',
        [AllowEmptyCollection()][string[]]$ExtraArguments = @()
    )
    # Just before the prompt. Nothing here when the caller passed nothing, so the command is unchanged.
    if ($ExtraArguments.Count -gt 0 -and $CommandArguments.Count -gt 0) {
        $heldPrompt = $CommandArguments[$CommandArguments.Count - 1]
        $CommandArguments.RemoveAt($CommandArguments.Count - 1)
        foreach ($extraArgument in $ExtraArguments) { $CommandArguments.Add([string]$extraArgument) }
        $CommandArguments.Add($heldPrompt)
    }
    # The host names the worker's working folder as its project, so a run working in its own
    # worktree needs the link there that leads its hooks back to the workspace, as a revival has.
    if (-not (Confirm-NSWorkTargetLink $Workspace)) { return 0 }
    $lease = Takeover-NSLease $NightshiftDir '' $HostName
    if ($null -eq $lease) { return 0 }
    $projectVariable = @{ claude = 'CLAUDE_PROJECT_DIR'; codex = 'CODEX_PROJECT_DIR'; cursor = 'CURSOR_PROJECT_DIR' }[$HostName]
    $saved = @{}
    foreach ($name in @($projectVariable, 'NIGHTSHIFT_REVIVAL', 'NIGHTSHIFT_LEASE_GENERATION', 'NIGHTSHIFT_LEASE_NONCE', 'NIGHTSHIFT_WORKER_MARK', 'NIGHTSHIFT_WORKER_MODEL', 'NIGHTSHIFT_WORKER_EFFORT')) {
        $saved[$name] = [Environment]::GetEnvironmentVariable($name)
    }
    try {
        [Environment]::SetEnvironmentVariable($projectVariable, $Workspace)
        $env:NIGHTSHIFT_REVIVAL = '1'
        $env:NIGHTSHIFT_LEASE_GENERATION = [string]$lease.Generation
        $env:NIGHTSHIFT_LEASE_NONCE = $lease.Nonce
        $env:NIGHTSHIFT_WORKER_MARK = Get-NSWorkerProgressMark $NightshiftDir $Workspace
        $env:NIGHTSHIFT_WORKER_MODEL = $Model
        $env:NIGHTSHIFT_WORKER_EFFORT = $Effort
        $output = Get-NSLayoutPath $NightshiftDir 'worker-output'
        $resultPath = Get-NSLayoutPath $NightshiftDir 'worker-result'
        $record = New-Object Collections.Generic.List[string]
        $record.Add("host=$HostName")
        if ($Session.Length -gt 0) { $record.Add("session=$Session") }
        if ($Model.Length -gt 0) { $record.Add("model=$Model") }
        if ($Effort.Length -gt 0) { $record.Add("effort=$Effort") }
        $record.Add("output=$output")
        $record.Add('started=' + (Get-NSLocalNow -Seconds))
        try {
            $null = New-Item -ItemType Directory -Path (Split-Path -Parent $resultPath) -Force -ErrorAction Stop
            [IO.File]::WriteAllLines($resultPath, $record.ToArray(), (New-Object Text.UTF8Encoding($false)))
            if (($Model.Length -gt 0 -or $Effort.Length -gt 0) -and (Test-NSLayoutKey $NightshiftDir 'helper')) {
                $helperPath = Get-NSLayoutPath $NightshiftDir 'helper'
                if ((Test-Path -LiteralPath $helperPath -PathType Leaf) -and -not (Test-NSReparsePoint $helperPath)) {
                    $choiceLines = New-Object Collections.Generic.List[string]
                    if ($Model.Length -gt 0) { $choiceLines.Add("model=$Model") }
                    if ($Effort.Length -gt 0) { $choiceLines.Add("effort=$Effort") }
                    [IO.File]::AppendAllText($helperPath, (($choiceLines -join "`n") + "`n"), (New-Object Text.UTF8Encoding($false)))
                }
            }
        }
        catch {
            [Console]::Error.WriteLine("worker record ${resultPath} could not be written: $($_.Exception.Message)")
            return 0
        }
        $argumentLine = Get-NSAgentArgumentLine $CommandName $CommandArguments -OutputPath $output -ResultPath $resultPath -NightshiftDir $NightshiftDir
        try {
            # WindowStyle is a Windows console flag. The logic tests run this same
            # launcher on Unix, where the parameter is refused.
            $start = @{
                FilePath         = 'powershell.exe'
                ArgumentList     = $argumentLine
                WorkingDirectory = $WorkTarget
                PassThru         = $true
                ErrorAction      = 'Stop'
            }
            if (Test-NSWindows) { $start.WindowStyle = 'Hidden' }
            $process = Start-Process @start
        }
        catch {
            return 0
        }
        $start = Get-NSProcessStart $process.Id
        if (-not (Attach-NSLeaseProcess $NightshiftDir $HostName $lease.Nonce ([string]$lease.Generation) ([string]$process.Id) $start)) {
            return 0
        }
        return [int]$process.Id
    }
    finally {
        foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
    }
}

# A coordinator that cannot continue walks workers.coordinator.fallback forward, never back.
# The wait is read live, so a run's own rules file beats the shared one. An empty fallback, or
# no entry after the host that owns the shift, leaves today's revival untouched.

function Get-NSCoordinatorField {
    param($Object, [Parameter(Mandatory = $true)][string]$Name)
    if ($null -eq $Object) { return '' }
    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property -or $null -eq $property.Value) { return '' }
    return [string]$property.Value
}

# How many hours ahead a usage-limit reset may be for the watchman to wait for it. Mirrors
# NS_LIMIT_MAX_WAIT_HOURS_DEFAULT.
$script:NSLimitMaxWaitHoursDefault = 5

# Get-NSLimitMaxWaitHours <workspace> - watchLimitMaxWaitHours, which
# NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS overrides. Missing or not whole hours is the default.
# Mirrors ns_limit_max_wait_hours.
function Get-NSLimitMaxWaitHours {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $text = [string](Get-NSRule $Workspace 'watchLimitMaxWaitHours' ([string]$env:NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS))
    if ($text -notmatch '^[0-9]+$') { return [long]$script:NSLimitMaxWaitHoursDefault }
    return [long]$text
}

# Test-NSLimitResetTooFar <workspace> <reset> [now] - true when the reset is further ahead than
# Get-NSLimitMaxWaitHours. An unknown reset (0) is never too far. Mirrors ns_limit_reset_too_far.
function Test-NSLimitResetTooFar {
    param([Parameter(Mandatory = $true)][string]$Workspace, [long]$Reset, [long]$Now = 0)
    if ($Reset -le 0) { return $false }
    if ($Now -le 0) { $Now = [long](Get-NSUnixTime) }
    $hours = Get-NSLimitMaxWaitHours $Workspace
    if ($hours -le 0) { return $false }
    return (($Reset - $Now) -gt ($hours * 3600))
}

function Get-NSCoordinatorWaitMinutes {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $rules = Get-NSRulesObject $Workspace
    $text = Get-NSCoordinatorField (Get-NSCoordinatorFieldObject $rules) 'waitMinutes'
    if ($text -notmatch '^[0-9]+$') { return [long]20 }
    return [long]$text
}

function Get-NSCoordinatorFieldObject {
    param($Rules)
    if ($null -eq $Rules) { return $null }
    $workers = $Rules.PSObject.Properties['workers']
    if ($null -eq $workers -or $workers.Value -isnot [pscustomobject]) { return $null }
    $coordinator = $workers.Value.PSObject.Properties['coordinator']
    if ($null -eq $coordinator -or $coordinator.Value -isnot [pscustomobject]) { return $null }
    return $coordinator.Value
}

function Get-NSCoordinatorNext {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Workspace
    )
    $coordinator = Get-NSCoordinatorFieldObject (Get-NSRulesObject $Workspace)
    if ($null -eq $coordinator) { return $null }
    $fallbackProperty = $coordinator.PSObject.Properties['fallback']
    if ($null -eq $fallbackProperty -or $null -eq $fallbackProperty.Value) { return $null }
    $current = Get-NSShiftHost $NightshiftDir
    $known = @(Get-NSHostNames)
    $entries = New-Object Collections.Generic.List[object]
    foreach ($entry in @($fallbackProperty.Value)) {
        if ($null -eq $entry) { continue }
        $hostName = Get-NSCoordinatorField $entry 'host'
        if ([string]::IsNullOrEmpty($hostName) -or ($hostName -cnotin $known)) { continue }
        $entries.Add([pscustomobject]@{
                HostName = $hostName
                Model    = (Get-NSCoordinatorField $entry 'model')
                Effort   = (Get-NSCoordinatorField $entry 'effort')
            })
    }
    if ($entries.Count -eq 0) { return $null }
    $pos = -1
    for ($i = 0; $i -lt $entries.Count; $i++) {
        if ($entries[$i].HostName -ceq $current) { $pos = $i; break }
    }
    if ($pos -lt 0) { return $entries[0] }
    if (($pos + 1) -ge $entries.Count) { return $null }
    return $entries[$pos + 1]
}

function Read-NSCoordinatorStall {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $result = [pscustomobject]@{ Unreported = [long]0; Refused = 0 }
    $path = Get-NSLayoutPath $NightshiftDir 'coordinator-stall'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) { return $result }
    foreach ($line in @([IO.File]::ReadAllLines($path))) {
        if ($line -match '^unreported=([0-9]+)$') { $result.Unreported = [long]$Matches[1] }
        elseif ($line -match '^refused=([0-9]+)$') { $result.Refused = [int]$Matches[1] }
    }
    return $result
}

function Write-NSCoordinatorStall {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][long]$Unreported,
        [Parameter(Mandatory = $true)][int]$Refused
    )
    $path = Get-NSLayoutPath $NightshiftDir 'coordinator-stall'
    $parent = Split-Path -Parent $path
    if (-not [string]::IsNullOrEmpty($parent) -and -not (Test-Path -LiteralPath $parent -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $parent -Force
    }
    [IO.File]::WriteAllText($path, "unreported=$Unreported`nrefused=$Refused`n", (New-Object Text.UTF8Encoding $false))
}

function Clear-NSCoordinatorStall {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'coordinator-stall'
    if (Test-Path -LiteralPath $path) {
        Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    }
}

function Get-NSCoordinatorReportedReset {
    param([AllowEmptyString()][string]$Record)
    if ([string]::IsNullOrEmpty($Record) -or -not (Test-Path -LiteralPath $Record -PathType Leaf) -or (Test-NSReparsePoint $Record)) {
        return [long]0
    }
    $best = [long]0
    $kept = ''
    foreach ($line in @(Get-Content -LiteralPath $Record -Tail 400 -ErrorAction SilentlyContinue)) {
        foreach ($m in [regex]::Matches([string]$line, '"resetsAt"\s*:\s*([0-9]+)')) {
            $n = [long]$m.Groups[1].Value
            if ($n -gt 99999999999) { $n = [long][Math]::Floor($n / 1000) }
            if ($n -gt $best) { $best = $n }
        }
        foreach ($m in [regex]::Matches([string]$line, '"resets_at"\s*:\s*([0-9]+)')) {
            $n = [long]$m.Groups[1].Value
            if ($n -gt 99999999999) { $n = [long][Math]::Floor($n / 1000) }
            if ($n -gt $best) { $best = $n }
        }
        if ([string]$line -match '(?i)try again at') { $kept = [string]$line }
    }
    if ($best -gt 0) { return $best }
    if ([string]::IsNullOrEmpty($kept)) { return [long]0 }
    $failed = [DateTimeOffset]::new((Get-Item -LiteralPath $Record).LastWriteTimeUtc).ToUnixTimeSeconds()
    return [long](Get-NSCodexLimitMessageReset $kept $failed)
}

function Get-NSCoordinatorLimitReset {
    param([AllowEmptyString()][string]$HostName, [AllowEmptyString()][string]$Record)
    if ($HostName -ceq 'codex') { return [long](Get-NSCodexLimitReset $Record) }
    if ($HostName -ceq 'claude') { return [long](Get-NSClaudeLimitReset $Record) }
    if ($HostName -ceq 'cursor' -or $HostName -ceq 'antigravity') { return (Get-NSCoordinatorReportedReset $Record) }
    return [long]0
}

function New-NSCoordinatorChoice {
    param(
        [Parameter(Mandatory = $true)][string]$Action,
        [AllowEmptyString()][string]$HostName = '',
        [AllowEmptyString()][string]$Model = '',
        [AllowEmptyString()][string]$Effort = '',
        [AllowEmptyString()][string]$Why = '',
        [AllowEmptyString()][string]$Reset = '',
        [AllowEmptyString()][string]$Notice = ''
    )
    [pscustomobject]@{
        Action   = $Action
        HostName = $HostName
        Model    = $Model
        Effort   = $Effort
        Why      = $Why
        Reset    = $Reset
        Notice   = $Notice
    }
}

function Invoke-NSCoordinatorDecide {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Verdict,
        [AllowEmptyString()][string]$Record = ''
    )
    $stay = New-NSCoordinatorChoice 'stay'
    if ([string]::IsNullOrEmpty($Record)) {
        $session = Read-NSSession $NightshiftDir
        if ($null -ne $session) { $Record = [string]$session.Transcript }
    }
    $hostNow = Get-NSShiftHost $NightshiftDir
    $onLimit = $Verdict -in @('auto-continue', 'usage-limit', 'limited', 'idle')
    if (-not $onLimit -and $Verdict -in @('wait', 'wedge')) {
        if ((Test-NSLimitTurnEnded $hostNow $Record) -or ((Get-NSCoordinatorLimitReset $hostNow $Record) -gt 0)) {
            $onLimit = $true
        }
    }
    if (-not $onLimit) { return $stay }
    $next = Get-NSCoordinatorNext $NightshiftDir $Workspace
    if ($null -eq $next) { return $stay }
    $reset = Get-NSCoordinatorLimitReset $hostNow $Record
    $now = Get-NSUnixTime
    $wait = Get-NSCoordinatorWaitMinutes $Workspace
    $stall = Read-NSCoordinatorStall $NightshiftDir
    if ($reset -gt $now) {
        Write-NSCoordinatorStall $NightshiftDir 0 $stall.Refused
        if (($reset - $now) -le ($wait * 60)) {
            if ($Verdict -in @('wait', 'auto-continue', 'usage-limit')) { return $stay }
            return (New-NSCoordinatorChoice 'hold' -Notice ("a usage limit on $hostNow resets inside the $wait minute wait " + [char]0x2014 + " standing by"))
        }
        return (New-NSCoordinatorChoice 'switch' $next.HostName $next.Model $next.Effort 'later' ([string]$reset))
    }
    if ($reset -gt 0) {
        Write-NSCoordinatorStall $NightshiftDir 0 $stall.Refused
        return $stay
    }
    $since = $stall.Unreported
    if ($since -eq 0) {
        $since = $now
        Write-NSCoordinatorStall $NightshiftDir $since $stall.Refused
    }
    if ($now -ge ($since + ($wait * 60))) {
        return (New-NSCoordinatorChoice 'switch' $next.HostName $next.Model $next.Effort 'unreported' 'none')
    }
    return (New-NSCoordinatorChoice 'hold' -Notice ("no reset reported for $hostNow " + [char]0x2014 + " waiting $wait minutes before moving the coordinator"))
}

function Register-NSCoordinatorRefusal {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Workspace
    )
    $next = Get-NSCoordinatorNext $NightshiftDir $Workspace
    if ($null -eq $next) { return (New-NSCoordinatorChoice 'stay') }
    $stall = Read-NSCoordinatorStall $NightshiftDir
    $count = $stall.Refused + 1
    Write-NSCoordinatorStall $NightshiftDir $stall.Unreported $count
    if ($count -lt 2) { return (New-NSCoordinatorChoice 'stay') }
    $session = Read-NSSession $NightshiftDir
    $record = ''
    if ($null -ne $session) { $record = [string]$session.Transcript }
    $reset = [string](Get-NSCoordinatorLimitReset (Get-NSShiftHost $NightshiftDir) $record)
    if ($reset -eq '0' -or [string]::IsNullOrEmpty($reset)) { $reset = 'none' }
    return (New-NSCoordinatorChoice 'switch' $next.HostName $next.Model $next.Effort 'refused' $reset)
}

function Start-NSCoordinatorHost {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$HostName,
        [AllowEmptyString()][string]$Model = '',
        [AllowEmptyString()][string]$Effort = '',
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Why,
        [AllowEmptyString()][string]$Reset = ''
    )
    $left = Get-NSShiftHost $NightshiftDir
    $fail = [pscustomobject]@{ Ok = $false; Message = "could not start the coordinator on $HostName"; HostName = $HostName }
    if ($HostName -cnotin @('claude', 'codex', 'cursor')) { return $fail }
    $scope = Get-NSRecoveryEffectiveScope $Workspace $HostName
    $prompt = Expand-NSInjectedPaths $Workspace (Get-NSRule $Workspace 'freshRevivalPrompt' ([string]$env:NIGHTSHIFT_FRESH_PROMPT))
    try { $work = Resolve-NSWorkTarget $Workspace } catch { $work = $Workspace }
    $command = Get-NSBackgroundWorkerCommand -Workspace $Workspace -HostName $HostName -Scope $scope -Prompt $prompt -Model $Model -Effort $Effort
    if (-not [string]::IsNullOrEmpty([string]$command.Error) -or [string]::IsNullOrEmpty([string]$command.Name)) { return $fail }
    $workerPid = Start-NSBackgroundWorker -NightshiftDir $NightshiftDir -HostName $HostName -WorkTarget $work -Workspace $Workspace `
        -CommandName $command.Name -CommandArguments $command.Arguments -Session ([string]$command.Session) -Model $Model -Effort $Effort
    if ($workerPid -le 0) {
        $null = Restore-NSLeaseInteractive $NightshiftDir
        return $fail
    }
    $sid = [string]$command.Session
    if ([string]::IsNullOrEmpty($sid)) { $sid = 'switched' }
    $lease = Read-NSLease $NightshiftDir
    $start = ''
    if ($null -ne $lease -and -not [string]::IsNullOrEmpty([string]$lease.Start)) { $start = [string]$lease.Start }
    if (-not (Write-NSSession -NightshiftDir $NightshiftDir -SessionId $sid -Transcript '' -ProcessId ([string]$workerPid) -Start $start -HostName $HostName)) {
        try { Stop-Process -Id $workerPid -Force -ErrorAction SilentlyContinue } catch { }
        $null = Restore-NSLeaseInteractive $NightshiftDir
        return $fail
    }
    $wait = Get-NSCoordinatorWaitMinutes $Workspace
    $dest = $HostName
    if (-not [string]::IsNullOrEmpty($Model) -and -not [string]::IsNullOrEmpty($Effort)) { $dest = "$HostName ($Model, $Effort)" }
    elseif (-not [string]::IsNullOrEmpty($Model)) { $dest = "$HostName ($Model)" }
    elseif (-not [string]::IsNullOrEmpty($Effort)) { $dest = "$HostName ($Effort)" }
    $because = switch ($Why) {
        'later' { "the reset is later than the $wait minute wait" }
        'unreported' { "no reset in the record and the limit had not cleared after $wait minutes" }
        'refused' { 'the host refused the revival twice' }
        default { $Why }
    }
    $resetText = $Reset
    if ([string]::IsNullOrEmpty($resetText) -or $resetText -eq '0') { $resetText = 'none' }
    $message = "moved the coordinator from $left to $dest " + [char]0x2014 + " $because " + [char]0x2014 + " reset $resetText"
    try { Add-NSParkingBullet $NightshiftDir ("- [notice] " + (Get-NSLocalNow) + " " + [char]0x2014 + " " + $message) } catch { }
    Clear-NSCoordinatorStall $NightshiftDir
    [pscustomobject]@{ Ok = $true; Message = $message; HostName = $HostName }
}

# Messages between the owner and a running shift: one file per run, inbox/messages.md, that both sides
# append to and nobody rewrites. The owner writes under an `## Owner` heading with the time, the worker replies under
# a `## Worker` heading with the time, and the text between headings is kept exactly as written. Mirrors
# lib/messages.sh.
$script:NSMessageOwner = '## Owner ' + [char]0x00B7 + ' '
$script:NSMessageWorker = '## Worker ' + [char]0x00B7 + ' '

# Add-NSMessage <state-dir> <Owner|Worker> <text> - one message, appended with the local time.
function Add-NSMessage {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateSet('Owner', 'Worker')][string]$Author,
        [Parameter(Mandatory = $true)][string]$Text
    )
    $file = Get-NSLayoutPath $NightshiftDir 'messages'
    if (Test-NSReparsePoint $file) { throw "messages: $file is a link; not writing through it" }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $file) -Force
    $utf8 = New-Object Text.UTF8Encoding($false)
    $header = if ($Author -ceq 'Owner') { $script:NSMessageOwner } else { $script:NSMessageWorker }
    $body = ''
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Get-Item -LiteralPath $file).Length -eq 0) { $body = "# Messages`n" }
    # One write, so a pulse reading at the same moment sees the whole message or none of it.
    $body += "`n" + $header + (Get-NSLocalNow -Seconds) + "`n`n" + $Text.Replace("`r`n", "`n") + "`n"
    [IO.File]::AppendAllText($file, $body, $utf8)
}

# Get-NSUnseenMessages <state-dir> - the owner's messages added since the last call, each with its
# heading, and marks them seen. The worker's own replies are never shown back to it. A file that got
# shorter shows nothing until it grows again.
function Get-NSUnseenMessages {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    # A layout older than messages has none to show.
    if ((Get-NSLayoutRelativePathAt (Get-NSLayoutVersion $NightshiftDir) 'messages').Length -eq 0) { return '' }
    $file = Get-NSLayoutPath $NightshiftDir 'messages'
    $seen = Get-NSLayoutPath $NightshiftDir 'messages-seen'
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return '' }
    $bytes = [IO.File]::ReadAllBytes($file)
    $offset = [long]0
    if ((Test-Path -LiteralPath $seen -PathType Leaf) -and -not (Test-NSReparsePoint $seen)) {
        $raw = ([string](Get-Content -LiteralPath $seen -TotalCount 1)).Trim()
        if ($raw -match '^[0-9]+$') { $offset = [long]$raw }
    }
    if ($bytes.Length -le $offset) {
        if ($bytes.Length -lt $offset) { Set-NSMessagesSeen $seen $bytes.Length }
        return ''
    }
    $text = (New-Object Text.UTF8Encoding($false)).GetString($bytes, [int]$offset, $bytes.Length - [int]$offset)
    $out = New-Object Collections.Generic.List[string]
    $who = ''
    foreach ($line in ($text -split "`n")) {
        if ($line.StartsWith($script:NSMessageOwner, [StringComparison]::Ordinal)) {
            if ($out.Count -gt 0) { $out.Add('') }
            $who = 'owner'
            $out.Add($line)
            continue
        }
        if ($line.StartsWith($script:NSMessageWorker, [StringComparison]::Ordinal)) { $who = 'worker'; continue }
        if ($who -ceq 'owner') { $out.Add($line) }
    }
    Set-NSMessagesSeen $seen $bytes.Length
    return (($out -join "`n").TrimEnd("`n"))
}

# Set-NSMessagesSeen <seen-file> <bytes> - how far into the messages file the worker has been shown.
function Set-NSMessagesSeen {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][long]$Bytes)
    $null = Write-NSAtomicLines -Path $Path -Lines @([string]$Bytes)
}

# Get-NSMessageNotice <state-dir> - the pulse's notice for the owner's new messages, empty when none.
function Get-NSMessageNotice {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $text = Get-NSUnseenMessages $NightshiftDir
    if ($text.Length -eq 0) { return '' }
    $file = Get-NSLayoutPath $NightshiftDir 'messages'
    return ("The owner sent this shift a message in ${file}:`n`n$text`n`nAnswer each one once, by appending a `"" +
        $script:NSMessageWorker + "<time>`" block with your answer to that file (skip a message you already answered there), then carry on with the item.")
}

# Get-NSAskOwnerSetting <workspace> <field> - one value of the askOwner block, $null when absent.
function Get-NSAskOwnerSetting {
    param([Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Field)
    $rules = Get-NSRulesObject $Workspace
    if ($null -eq $rules) { return $null }
    $block = $rules.PSObject.Properties['askOwner']
    if ($null -eq $block -or $null -eq $block.Value) { return $null }
    $property = $block.Value.PSObject.Properties[$Field]
    if ($null -eq $property) { return $null }
    return $property.Value
}

# Test-NSAskOwnerEnabled <workspace> - whether the shift asks the owner by phone. Mirrors
# ns_ask_owner_enabled: NIGHTSHIFT_ASK_OWNER of exactly 1 or 0 wins; in the file only a JSON true.
function Test-NSAskOwnerEnabled {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $override = [Environment]::GetEnvironmentVariable('NIGHTSHIFT_ASK_OWNER')
    if ($override -ceq '1') { return $true }
    if ($override -ceq '0') { return $false }
    $value = Get-NSAskOwnerSetting $Workspace 'enabled'
    return ($value -is [bool] -and $value)
}

# Get-NSAskOwnerWaitMinutes <workspace> - whole minutes to wait for a reply, always 1 or more.
# Mirrors ns_ask_owner_wait: the env override, else the file's whole number above 0, else 10.
function Get-NSAskOwnerWaitMinutes {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $minutes = 0
    $override = [Environment]::GetEnvironmentVariable('NIGHTSHIFT_ASK_OWNER_WAIT')
    if ($override -match '^[0-9]+$' -and [int]::TryParse($override, [ref]$minutes) -and $minutes -gt 0) {
        return $minutes
    }
    $value = Get-NSAskOwnerSetting $Workspace 'waitMinutes'
    if (($value -is [int] -or $value -is [long]) -and $value -gt 0 -and $value -le [int]::MaxValue) {
        return [int]$value
    }
    return 10
}

# The marker a parking-lot entry carries while the shift waits for the owner's reply, after a middle-dot
# separator. The one PowerShell copy; NS_ASK_OWNER_WAITING in lib/messages.sh is the Bash copy.
$script:NSAskOwnerWaiting = 'waiting for owner'

# Get-NSAskOwnerQuestions <parking-lot> - the key of each entry still waiting for the owner, below the
# first --- rule, or anywhere in a file that has none: an entry with no disposition whose text, its
# wrapped lines joined, holds a middle-dot separator followed by the marker. Mirrors op=waiting in
# lib/inbox-entries.awk, which keeps a tab in the key, so both runtimes share one state file.
function Get-NSAskOwnerQuestions {
    param([Parameter(Mandatory = $true)][string]$Path)
    $questions = New-Object Collections.Generic.List[string]
    if ((Test-NSReparsePoint $Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { return , $questions.ToArray() }
    $lines = @([IO.File]::ReadAllLines($Path, $script:NSUtf8NoBom))
    $rule = 0
    for ($i = 0; $i -lt $lines.Length; $i++) {
        if ((($lines[$i] -creplace '[\x00-\x1f\x7f]', ' ').TrimEnd(' ')) -cmatch '^--- *$') { $rule = $i + 1; break }
    }
    $dot = ' ' + [string][char]0x00B7 + ' '
    $marked = $dot + $script:NSAskOwnerWaiting.ToLowerInvariant()
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($block.Kind -cne 'entry' -or ($rule -gt 0 -and $block.Line -le $rule)) { continue }
        $text = $block.Lines -join "`n"
        if (Test-NSReviewHandled $text $script:NSReviewDispositions) { continue }
        $joined = ($text -replace '[ \t]*\r?\n[ \t]*', ' ').ToLowerInvariant()
        if ($joined.IndexOf($marked, [StringComparison]::Ordinal) -lt 0) { continue }
        $first = $block.Lines[0]
        if ($first.StartsWith('- ', [StringComparison]::Ordinal)) { $first = $first.Substring(2) }
        $at = $first.IndexOf($dot, [StringComparison]::Ordinal)
        if ($at -ge 0) { $first = $first.Substring(0, $at) }
        $first = $first.TrimEnd("`r").Trim(' ')
        if ($first.Length -gt 0) { $questions.Add($first) }
    }
    return , $questions.ToArray()
}

# Get-NSAskOwnerNotice <state-dir> <workspace> - the pulse's notice for each parking-lot entry that has
# waited for the owner's reply for the whole wait, one line each, once per entry; empty when there is
# nothing to say. Nothing on a site that is not armed, under a stop-work order, with askOwner off, or in
# a helper run, which shares its parent's parking lot. Never throws: the pulse never fails a tool call.
# Mirrors ns_ask_owner_notice.
#
# The ask-owner-seen file holds one line per waiting entry, `<first-seen epoch> TAB <waiting|told> TAB
# <question>`, the question being the entry's key and last so a tab in it survives. The clock starts at
# the pulse that first sees the marker; a line goes once the marker does, so a reworded question starts
# a fresh wait.
function Get-NSAskOwnerNotice {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Workspace)
    try {
        if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'armed') -PathType Leaf)) { return '' }
        $stop = Get-NSLayoutPath $NightshiftDir 'stop'
        if ((Test-Path -LiteralPath $stop) -or (Test-NSReparsePoint $stop)) { return '' }
        $run = [string]$env:NIGHTSHIFT_RUN
        if ($run.Length -gt 0 -and (Get-NSLayoutHelperField $NightshiftDir $run 'parent').Length -gt 0) { return '' }
        if (-not (Test-NSAskOwnerEnabled -Workspace $Workspace)) { return '' }
        $f = Get-NSLayoutPath $NightshiftDir 'ask-owner-seen'
        $lot = Get-NSParkingEntries $NightshiftDir
        $wait = Get-NSAskOwnerWaitMinutes -Workspace $Workspace
        $mutex = Enter-NSMutex $NightshiftDir '.lock.d'
        if ($null -eq $mutex) { return '' }
        $notice = ''
        # The notice is computed first and returned after the lock is let go, so a failed release
        # cannot lose a notice the state file already records as told.
        try { $notice = [string](Get-NSAskOwnerTick $f $lot $wait) }
        finally {
            try { Exit-NSMutex $mutex } catch { }
        }
        return $notice
    }
    catch {
        return ''
    }
}

# Get-NSAskOwnerTick <seen-file> <parking-lot> <wait-minutes> - the work of Get-NSAskOwnerNotice, under
# the site lock. Mirrors _ns_ask_owner_tick.
function Get-NSAskOwnerTick {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Lot,
          [Parameter(Mandatory = $true)][int]$Wait)
    if (Test-NSReparsePoint $Path) { return '' }
    # Cast, not @(): the function returns its array as one pipeline object, which @() would nest.
    $questions = [string[]](Get-NSAskOwnerQuestions $Lot)
    if ($null -eq $questions) { $questions = [string[]]@() }
    if ($questions.Length -eq 0) {
        if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath $Path -Force }
        return ''
    }
    $directory = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $directory -PathType Container)) { $null = New-Item -ItemType Directory -Path $directory -Force }
    $now = [long](Get-NSUnixTime)
    $unit = if ($Wait -eq 1) { 'minute' } else { 'minutes' }
    $old = @()
    if (Test-Path -LiteralPath $Path -PathType Leaf) { $old = @([IO.File]::ReadAllLines($Path, $script:NSUtf8NoBom)) }
    $kept = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    $rows = New-Object Collections.Generic.List[string]
    $out = New-Object Collections.Generic.List[string]
    foreach ($q in $questions) {
        if ([string]::IsNullOrEmpty($q)) { continue }
        # De-duplicated: the same question twice is one timer.
        if (-not $kept.Add($q)) { continue }
        $t = ''
        $s = 'waiting'
        foreach ($line in $old) {
            $tab = $line.IndexOf([char]9)
            if ($tab -lt 0) { continue }
            $rest = $line.Substring($tab + 1)
            $tab2 = $rest.IndexOf([char]9)
            if ($tab2 -lt 0) { continue }
            if ($rest.Substring($tab2 + 1) -cne $q) { continue }
            $t = $line.Substring(0, $tab)
            $s = $rest.Substring(0, $tab2)
            break
        }
        $first = [long]0
        if ($t -cnotmatch '^[0-9]+$' -or -not [long]::TryParse($t, [ref]$first)) { $t = [string]$now; $first = $now; $s = 'waiting' }
        if ($s -cne 'told') { $s = 'waiting' }
        if ($s -ceq 'waiting' -and ($now - $first) -ge ([long]$Wait * 60)) {
            $out.Add("No reply from the owner on '$q' after $Wait $unit. Apply your default and close the entry with the no-reply note.")
            $s = 'told'
        }
        $rows.Add($t + "`t" + $s + "`t" + $q)
    }
    # Written beside the file and moved into place, so a crash leaves the old file or the new one; the
    # notice is given only once the new file is in place.
    $null = Write-NSAtomicLines -Path $Path -Lines $rows.ToArray()
    return ($out -join "`n")
}

# Get-NSWorkerSettleSeconds - how long start-run watches a new background worker before calling it
# started. Mirrors ns_worker_settle_seconds.
function Get-NSWorkerSettleSeconds { return 5 }

# How long a start check waits for the worker's wrapper to record its launch.
function Get-NSWorkerLaunchSeconds { return 60 }

# Test-NSWorkerResultLine <result-path> <field> - whether the worker-result record has a <field>= line.
function Test-NSWorkerResultLine {
    param([Parameter(Mandatory = $true)][string]$ResultPath, [Parameter(Mandatory = $true)][string]$Field)
    if (-not (Test-Path -LiteralPath $ResultPath -PathType Leaf)) { return $false }
    try { $lines = [IO.File]::ReadAllLines($ResultPath) }
    catch [IO.IOException] {
        # The wrapper is appending to it; the next second's read sees the line.
        return $false
    }
    foreach ($line in $lines) {
        if ($line.StartsWith("$Field=", [StringComparison]::Ordinal)) { return $true }
    }
    return $false
}

# Test-NSWorkerSettled <result-path> <pid> <seconds> - $true when the worker is still running <seconds>
# after its CLI started, $false when it exited first. The window starts at the launch its wrapper
# records, so a slow powershell.exe start never uses it up.
function Test-NSWorkerSettled {
    param(
        [Parameter(Mandatory = $true)][string]$ResultPath,
        [Parameter(Mandatory = $true)][int]$ProcessId,
        [Parameter(Mandatory = $true)][int]$Seconds
    )
    $alive = { $null -ne (Get-Process -Id $ProcessId -ErrorAction SilentlyContinue) }
    for ($waited = 0; $waited -lt (Get-NSWorkerLaunchSeconds); $waited++) {
        if (Test-NSWorkerResultLine $ResultPath 'launched') { break }
        if (-not (& $alive)) { return $false }
        Start-Sleep -Seconds 1
    }
    for ($waited = 0; $waited -lt $Seconds; $waited++) {
        if (-not (& $alive) -or (Test-NSWorkerResultLine $ResultPath 'exit')) { return $false }
        Start-Sleep -Seconds 1
    }
    return ((& $alive) -and -not (Test-NSWorkerResultLine $ResultPath 'exit'))
}

# The CLI path for a host's BIN, or empty when it is not on PATH. Application only, so a function
# of the same name is not the CLI.
function Resolve-NSHostCommand {
    param([AllowEmptyString()][string]$Name)
    if ([string]::IsNullOrWhiteSpace($Name)) { return '' }
    $found = @(Get-Command -Name $Name -CommandType Application -ErrorAction SilentlyContinue)
    if ($found.Count -eq 0) { return '' }
    return [string]$found[0].Source
}

# Run a host probe. MergeError keeps stderr, which is where some CLIs print --version. A probe
# never receives a prompt. What it prints is the return value; a failure is still text.
function Invoke-NSHostProbe {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [AllowEmptyCollection()][string[]]$Arguments = @(),
        [bool]$MergeError = $false
    )
    if ($null -eq $Arguments) { $Arguments = @() }
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $native = $null
    if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
        $native = $PSNativeCommandUseErrorActionPreference
        $PSNativeCommandUseErrorActionPreference = $false
    }
    # A probe that has not finished after ten seconds is ended, so a CLI waiting on the network cannot
    # hold the list. Mirrors ns_hosts_capture.
    $job = $null
    try {
        $job = Start-Job -ScriptBlock {
            param($P, $A, $M)
            if ($M) { & $P @A 2>&1 | ForEach-Object { "$_" } } else { & $P @A 2>$null | ForEach-Object { "$_" } }
        } -ArgumentList $Path, $Arguments, $MergeError
        if (Wait-Job -Job $job -Timeout 10) { $lines = @(Receive-Job -Job $job -ErrorAction SilentlyContinue | ForEach-Object { "$_" }) }
        else { $lines = @() }
    }
    catch {
        $lines = @()
    }
    finally {
        if ($null -ne $job) { Remove-Job -Job $job -Force -ErrorAction SilentlyContinue }
        $ErrorActionPreference = $previous
        if ($null -ne $native) { $PSNativeCommandUseErrorActionPreference = $native }
    }
    if ($null -eq $lines -or $lines.Count -eq 0) { return '' }
    return ($lines -join "`n")
}

function Get-NSHostVersionToken {
    param([AllowEmptyString()][string]$Text)
    $line = ''
    foreach ($raw in ($Text -split '\n')) {
        $candidate = $raw.Trim().Trim("`r")
        if ($candidate.Length -gt 0) { $line = $candidate; break }
    }
    foreach ($tok in ($line -split '\s+')) {
        if ($tok -cmatch '^[0-9]') { return $tok }
    }
    return $line
}

# yes, no, or unknown. Unknown when the CLI was not asked, or its answer was neither.
function Get-NSHostSignedIn {
    param([AllowEmptyString()][string]$Text, [bool]$Probed)
    if (-not $Probed) { return 'unknown' }
    $flat = $Text.Replace("`r", '')
    if ($flat -match 'not logged in|not signed in') { return 'no' }
    if ($flat -match '"loggedIn"\s*:\s*false') { return 'no' }
    if ($flat -match 'logged in') { return 'yes' }
    if ($flat -match '"loggedIn"\s*:\s*true') { return 'yes' }
    return 'unknown'
}

# Model lines from a list command. No arguments means the CLI has no list: model default.
# An empty list is the same. A label containing (default) marks that id.
function Get-NSHostModelLines {
    param([string]$Path, [AllowEmptyCollection()][string[]]$Arguments)
    if ($null -eq $Arguments -or $Arguments.Count -eq 0) { return 'model default' }
    $text = Invoke-NSHostProbe $Path $Arguments $false
    $rows = New-Object Collections.Generic.List[string]
    $seen = @{}
    foreach ($raw in ($text -split '\n')) {
        $line = $raw.Trim().Trim("`r")
        if ($line.Length -eq 0) { continue }
        $id = ''
        $label = ''
        $tab = $line.IndexOf("`t")
        $dash = $line.IndexOf(' - ')
        if ($tab -ge 0) {
            $id = $line.Substring(0, $tab).Trim()
            $label = $line.Substring($tab + 1)
        }
        elseif ($dash -ge 0) {
            $id = $line.Substring(0, $dash).Trim()
            $label = $line.Substring($dash + 3)
        }
        else { continue }
        if (-not (Test-NSWorkerNameOk $id)) { continue }
        if ($seen.ContainsKey($id)) { continue }
        $seen[$id] = $true
        if ($label.Contains('(default)')) { $rows.Add("model $id default") }
        else { $rows.Add("model $id") }
    }
    if ($rows.Count -eq 0) { return 'model default' }
    return @($rows.ToArray())
}

function Get-NSHostInventoryBlock {
    param([Parameter(Mandatory = $true)][string]$HostName)
    $descriptor = Get-NSHostDescriptor $script:NSPluginRoot $HostName
    $bin = [string]$descriptor['BIN']
    $versionArgs = @(Get-NSHostList $descriptor 'VERSION_ARGS')
    $authArgs = @(Get-NSHostList $descriptor 'AUTH_ARGS')
    $modelArgs = @(Get-NSHostList $descriptor 'MODELS_ARGS')
    $lines = New-Object Collections.Generic.List[string]
    $lines.Add("host $HostName")
    $lines.Add("cli $bin")
    $path = Resolve-NSHostCommand $bin
    if ([string]::IsNullOrEmpty($path)) {
        $lines.Add('installed not installed')
        $lines.Add('version')
        $lines.Add('signed-in')
        $lines.Add('model')
        return ($lines -join "`n")
    }
    $lines.Add('installed yes')
    $version = Get-NSHostVersionToken (Invoke-NSHostProbe $path $versionArgs $true)
    if ([string]::IsNullOrEmpty($version)) { $lines.Add('version') }
    else { $lines.Add("version $version") }
    $authText = ''
    if ($authArgs.Count -gt 0) { $authText = Invoke-NSHostProbe $path $authArgs $true }
    $lines.Add('signed-in ' + (Get-NSHostSignedIn $authText ($authArgs.Count -gt 0)))
    foreach ($modelLine in @(Get-NSHostModelLines $path $modelArgs)) {
        $lines.Add([string]$modelLine)
    }
    return ($lines -join "`n")
}

# Resolve-NSCustomWorker <workspace> <name> - the template in workers.custom, or an Error.
# The program is the template's first word, looked up on PATH. Mirrors ns_custom_worker_load.
function Resolve-NSCustomWorker {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Name
    )
    $empty = [pscustomobject]@{ Error = ''; Command = ''; Bin = ''; Format = ''; InputField = ''; OutputField = '' }
    if ($Name -cnotmatch '^[a-z0-9][a-z0-9-]*$') {
        $empty.Error = "custom worker $Name is not a worker name"
        return $empty
    }
    $rules = Get-NSRulesObject $Workspace
    $entry = $null
    if ($null -ne $rules) {
        $workersProp = $rules.PSObject.Properties['workers']
        if ($null -ne $workersProp -and $null -ne $workersProp.Value -and $workersProp.Value -is [pscustomobject]) {
            $customProp = $workersProp.Value.PSObject.Properties['custom']
            if ($null -ne $customProp -and $null -ne $customProp.Value -and $customProp.Value -is [pscustomobject]) {
                $one = $customProp.Value.PSObject.Properties[$Name]
                if ($null -ne $one) { $entry = $one.Value }
            }
        }
    }
    $command = ''
    $format = ''
    $inputField = ''
    $outputField = ''
    if ($null -ne $entry -and $entry -is [pscustomobject]) {
        $cmdProp = $entry.PSObject.Properties['command']
        if ($null -ne $cmdProp -and $cmdProp.Value -is [string]) { $command = [string]$cmdProp.Value }
        $usageProp = $entry.PSObject.Properties['usage']
        if ($null -ne $usageProp -and $null -ne $usageProp.Value -and $usageProp.Value -is [pscustomobject]) {
            $formatProp = $usageProp.Value.PSObject.Properties['format']
            $inputProp = $usageProp.Value.PSObject.Properties['inputTokens']
            $outputProp = $usageProp.Value.PSObject.Properties['outputTokens']
            if ($null -ne $formatProp -and $formatProp.Value -is [string]) { $format = [string]$formatProp.Value }
            if ($null -ne $inputProp -and $inputProp.Value -is [string]) { $inputField = [string]$inputProp.Value }
            if ($null -ne $outputProp -and $outputProp.Value -is [string]) { $outputField = [string]$outputProp.Value }
        }
    }
    if ([string]::IsNullOrEmpty($command)) {
        $empty.Error = "custom worker $Name is not defined in rules.json"
        return $empty
    }
    if ($command.IndexOf('{prompt}') -lt 0) {
        $empty.Error = "custom worker $Name command has no {prompt} placeholder"
        return $empty
    }
    if ($command.IndexOf('{workdir}') -lt 0) {
        $empty.Error = "custom worker $Name command has no {workdir} placeholder"
        return $empty
    }
    $bin = ($command -split '\s+', 2)[0]
    if ($bin.IndexOf('{') -ge 0) {
        $empty.Error = "custom worker $Name command does not start with a program"
        return $empty
    }
    if ([string]::IsNullOrEmpty((Resolve-NSHostCommand $bin))) {
        $empty.Error = "custom worker $bin is not installed or not on PATH"
        return $empty
    }
    $empty.Command = $command
    $empty.Bin = $bin
    $empty.Format = $format
    $empty.InputField = $inputField
    $empty.OutputField = $outputField
    return $empty
}

# Get-NSCustomArgv <template> <prompt> <workdir> - one word per placeholder replacement.
# Placeholders are replaced as text, never as a pattern. Mirrors ns_custom_worker_argv.
function Get-NSCustomArgv {
    param(
        [Parameter(Mandatory = $true)][string]$Template,
        [AllowEmptyString()][string]$Prompt,
        [AllowEmptyString()][string]$Workdir
    )
    $out = New-Object Collections.Generic.List[string]
    foreach ($word in ($Template -split '\s+')) {
        if ($word.Length -eq 0) { continue }
        $out.Add($word.Replace('{prompt}', $Prompt).Replace('{workdir}', $Workdir))
    }
    return , $out.ToArray()
}

# Add-NSCustomJsonIntegers <text> <values> - integer fields of one JSON line, keyed by dotted path.
# A float, a string or a negative number is not stored. Mirrors the usage walker in custom-worker.awk.
function Add-NSCustomJsonIntegers {
    param(
        [Parameter(Mandatory = $true)][string]$Text,
        [Parameter(Mandatory = $true)][hashtable]$Values
    )
    $state = @{ Src = $Text; I = 0; N = $Text.Length }
    function Peek-NSCustom {
        if ($state.I -ge $state.N) { return '' }
        return $state.Src.Substring($state.I, 1)
    }
    function Skip-NSCustom {
        while ($state.I -lt $state.N) {
            $c = $state.Src.Substring($state.I, 1)
            if ($c -ceq ' ' -or $c -ceq "`t" -or $c -ceq "`n" -or $c -ceq "`r") { $state.I += 1; continue }
            break
        }
    }
    function Read-NSCustomNum {
        $start = $state.I
        while ((Peek-NSCustom) -cmatch '^[0-9]$') { $state.I += 1 }
        $c = Peek-NSCustom
        if ($c -ceq '.' -or $c -ceq 'e' -or $c -ceq 'E') {
            if ($c -ceq '.') { $state.I += 1 }
            while ((Peek-NSCustom) -cmatch '^[0-9]$') { $state.I += 1 }
            if ((Peek-NSCustom) -ceq 'e' -or (Peek-NSCustom) -ceq 'E') {
                $state.I += 1
                if ((Peek-NSCustom) -ceq '+' -or (Peek-NSCustom) -ceq '-') { $state.I += 1 }
                while ((Peek-NSCustom) -cmatch '^[0-9]$') { $state.I += 1 }
            }
            return ''
        }
        if ($state.I -le $start) { return '' }
        $raw = $state.Src.Substring($start, $state.I - $start).TrimStart('0')
        if ($raw.Length -eq 0) { return '0' }
        return $raw
    }
    function Skip-NSCustomString {
        $state.I += 1
        while ($state.I -lt $state.N) {
            $c = Peek-NSCustom
            if ($c -ceq '"') { $state.I += 1; return }
            if ($c -ceq '\') { $state.I += 2; continue }
            $state.I += 1
        }
    }
    function Read-NSCustomAny {
        param([string]$At)
        Skip-NSCustom
        $c = Peek-NSCustom
        if ($c -ceq '{') { Read-NSCustomObject $At; return }
        if ($c -ceq '[') { Read-NSCustomArray; return }
        if ($c -ceq '"') { Skip-NSCustomString; return }
        if ($c -ceq '-') { $state.I += 1; $null = Read-NSCustomNum; return }
        if ($c -cmatch '^[0-9]$') {
            $num = Read-NSCustomNum
            if ($num.Length -gt 0 -and $At.Length -gt 0) { $Values[$At] = $num }
            return
        }
        while ((Peek-NSCustom) -cmatch '^[a-z]$') { $state.I += 1 }
    }
    function Read-NSCustomObject {
        param([string]$At)
        $state.I += 1
        while ($true) {
            Skip-NSCustom
            $c = Peek-NSCustom
            if ($c -ceq '}') { $state.I += 1; return }
            if ($c -cne '"') { return }
            $state.I += 1
            $key = ''
            while ($state.I -lt $state.N) {
                $c = Peek-NSCustom
                if ($c -ceq '"') { $state.I += 1; break }
                if ($c -ceq '\') { $state.I += 2; continue }
                $key += $c
                $state.I += 1
            }
            Skip-NSCustom
            if ((Peek-NSCustom) -cne ':') { return }
            $state.I += 1
            $child = $(if ($At.Length -eq 0) { $key } else { $At + '.' + $key })
            Read-NSCustomAny $child
            Skip-NSCustom
            $c = Peek-NSCustom
            if ($c -ceq ',') { $state.I += 1; continue }
            if ($c -ceq '}') { $state.I += 1; return }
            return
        }
    }
    function Read-NSCustomArray {
        $state.I += 1
        while ($true) {
            Skip-NSCustom
            $c = Peek-NSCustom
            if ($c -ceq ']') { $state.I += 1; return }
            Read-NSCustomAny ''
            Skip-NSCustom
            $c = Peek-NSCustom
            if ($c -ceq ',') { $state.I += 1; continue }
            if ($c -ceq ']') { $state.I += 1; return }
            return
        }
    }
    Read-NSCustomAny ''
}

# Get-NSCustomUsageText <log> <format> <input-path> <output-path> - input=N,output=N, or unavailable.
# A missing field is never zero. Mirrors ns_custom_usage_text.
function Get-NSCustomUsageText {
    param(
        [AllowEmptyString()][string]$Log,
        [AllowEmptyString()][string]$Format,
        [AllowEmptyString()][string]$InputField,
        [AllowEmptyString()][string]$OutputField
    )
    if ($Format -cne 'json-line' -or [string]::IsNullOrEmpty($InputField) -or [string]::IsNullOrEmpty($OutputField)) {
        return 'unavailable'
    }
    if ([string]::IsNullOrEmpty($Log) -or -not (Test-Path -LiteralPath $Log -PathType Leaf) -or (Test-NSReparsePoint $Log)) {
        return 'unavailable'
    }
    $line = ''
    foreach ($raw in [IO.File]::ReadAllLines($Log)) {
        $trimmed = $raw.Trim().Trim("`r")
        if ($trimmed.StartsWith('{') -and $trimmed.EndsWith('}')) { $line = $trimmed }
    }
    if ($line.Length -eq 0) { return 'unavailable' }
    $values = New-Object 'System.Collections.Hashtable' ([StringComparer]::Ordinal)
    Add-NSCustomJsonIntegers $line $values
    $inputTokens = [string]$values[$InputField]
    $outputTokens = [string]$values[$OutputField]
    if ([string]::IsNullOrEmpty($inputTokens) -or [string]::IsNullOrEmpty($outputTokens)) { return 'unavailable' }
    if ($inputTokens -notmatch '^[0-9]+$' -or $outputTokens -notmatch '^[0-9]+$') { return 'unavailable' }
    return "input=$inputTokens,output=$outputTokens"
}

# Get-NSCustomNameFromLine <text> - the worker name on a Worker: line, when that line is only a
# name. A second word returns nothing and is never run. Mirrors ns_custom_name_from_line.
function Get-NSCustomNameFromLine {
    param([AllowEmptyString()][string]$Text)
    $at = $Text.IndexOf('Worker:')
    if ($at -lt 0) { return '' }
    $name = $Text.Substring($at + 7).Trim()
    if ($name.Length -eq 0 -or $name -match '\s') { return '' }
    if ($name -cnotmatch '^[a-z0-9][a-z0-9-]*$') { return '' }
    return $name
}

# Get-NSCustomWorkerVerdict <workspace> - edits when the helper worktree differs from the commit
# it started at, unusable when the worker changed nothing. Reads the run in NIGHTSHIFT_RUN.
# Mirrors ns_custom_worker_verdict.
function Get-NSCustomWorkerVerdict {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $wt = [string](Get-NSShiftWorktreeField $Workspace 'path')
    $base = [string](Get-NSShiftWorktreeField $Workspace 'base')
    if ([string]::IsNullOrEmpty($wt) -or -not (Test-Path -LiteralPath $wt -PathType Container)) { return 'unusable' }
    $status = Invoke-NSGitCommand $wt @('status', '--porcelain')
    if (([string]$status.Text).Trim().Length -gt 0) { return 'edits' }
    $head = Invoke-NSGitCommand $wt @('rev-parse', 'HEAD')
    $headText = ([string]$head.Text).Trim()
    if ($base.Length -gt 0 -and $headText.Length -gt 0 -and $headText -cne $base) { return 'edits' }
    return 'unusable'
}

# Get-NSCustomHostBlocks - one ns hosts block per custom worker in the current workspace.
# Empty when there are none, so the table grows no blank line. Mirrors ns_custom_hosts_report.
function Get-NSCustomHostBlocks {
    $root = [string]$env:CLAUDE_PROJECT_DIR
    if ([string]::IsNullOrEmpty($root)) { $root = [string]$env:CODEX_PROJECT_DIR }
    if ([string]::IsNullOrEmpty($root)) { $root = [string]$env:CURSOR_PROJECT_DIR }
    if ([string]::IsNullOrEmpty($root)) { $root = (Get-Location).ProviderPath }
    $workspace = ''
    try { $workspace = Resolve-NSWorkspaceRoot $root } catch { return @() }
    $rules = Get-NSRulesObject $workspace
    if ($null -eq $rules) { return @() }
    $workersProp = $rules.PSObject.Properties['workers']
    if ($null -eq $workersProp -or $null -eq $workersProp.Value -or $workersProp.Value -isnot [pscustomobject]) { return @() }
    $customProp = $workersProp.Value.PSObject.Properties['custom']
    if ($null -eq $customProp -or $null -eq $customProp.Value -or $customProp.Value -isnot [pscustomobject]) { return @() }
    $blocks = New-Object Collections.Generic.List[string]
    # An empty custom object has no properties. Reading .Name on that collection throws.
    $names = New-Object Collections.Generic.List[string]
    foreach ($property in @($customProp.Value.PSObject.Properties)) {
        if ($null -eq $property -or [string]::IsNullOrEmpty([string]$property.Name)) { continue }
        $names.Add([string]$property.Name)
    }
    foreach ($name in @($names | Sort-Object)) {
        if ($name -cnotmatch '^[a-z0-9][a-z0-9-]*$') { continue }
        $entry = $customProp.Value.PSObject.Properties[$name].Value
        $command = ''
        if ($null -ne $entry -and $entry -is [pscustomobject]) {
            $cmdProp = $entry.PSObject.Properties['command']
            if ($null -ne $cmdProp) { $command = [string]$cmdProp.Value }
        }
        $bin = ''
        if ($command.Length -gt 0) { $bin = ($command -split '\s+', 2)[0] }
        $installed = 'installed not installed'
        if (-not [string]::IsNullOrEmpty($bin) -and -not [string]::IsNullOrEmpty((Resolve-NSHostCommand $bin))) {
            $installed = 'installed yes'
        }
        $blocks.Add("custom $name`ncommand $bin`n$installed")
    }
    return , $blocks.ToArray()
}

# Start-NSCustomWorker - the template, in the worktree, with no lease, no revival and no gate.
# Prints nothing. Returns the pid, or 0 when the process does not start. The child records exit
# and ended, reads tokens when the definition says how, and on a zero exit closes the helper run.
# Mirrors ns_custom_worker_launch.
function Start-NSCustomWorker {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Name,
        [Parameter(Mandatory = $true)][string]$Work,
        [Parameter(Mandatory = $true)][string]$Prompt,
        [Parameter(Mandatory = $true)][string]$Parent,
        [Parameter(Mandatory = $true)][string]$Helper,
        [Parameter(Mandatory = $true)][string]$Command,
        [AllowEmptyString()][string]$Format = '',
        [AllowEmptyString()][string]$InputField = '',
        [AllowEmptyString()][string]$OutputField = ''
    )
    # Get-NSCustomArgv returns one array. @() wraps that array instead of listing its words.
    $argv = Get-NSCustomArgv $Command $Prompt $Work
    if ($argv.Count -eq 0) { return 0 }
    $output = Get-NSLayoutPath $NightshiftDir 'worker-output'
    $resultPath = Get-NSLayoutPath $NightshiftDir 'worker-result'
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    $armed = Get-NSLayoutPath $NightshiftDir 'armed'
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $resultPath) -Force -ErrorAction Stop
    $record = @(
        "host=$Name",
        "worker=$Name",
        "output=$output",
        ('started=' + (Get-NSLocalNow -Seconds))
    )
    [IO.File]::WriteAllLines($resultPath, $record, (New-Object Text.UTF8Encoding($false)))
    $scratch = Join-Path ([IO.Path]::GetTempPath()) ('ns-custom-' + [Guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path $scratch -Force -ErrorAction Stop
    $payloadPath = Join-Path $scratch 'payload.json'
    $scriptPath = Join-Path $scratch 'custom-worker.ps1'
    $payload = [ordered]@{
        Argv = @($argv)
        Log = $output
        Result = $resultPath
        Ended = $ended
        Armed = $armed
        NightshiftDir = $NightshiftDir
        Parent = $Parent
        Helper = $Helper
        Worker = $Name
        Format = $Format
        InputField = $InputField
        OutputField = $OutputField
        Work = $Work
    }
    [IO.File]::WriteAllText($payloadPath, ($payload | ConvertTo-Json -Depth 6 -Compress), (New-Object Text.UTF8Encoding($false)))
    $module = (Join-Path $PSScriptRoot 'Nightshift.psm1').Replace("'", "''")
    $child = @"
param([Parameter(Mandatory = `$true)][string]`$Payload)
Set-StrictMode -Version 2.0
`$ErrorActionPreference = 'Continue'
`$spec = Get-Content -LiteralPath `$Payload -Raw | ConvertFrom-Json
`$argv = @(`$spec.Argv)
Set-Location -LiteralPath `$spec.Work
foreach (`$name in @('NIGHTSHIFT_REVIVAL', 'NIGHTSHIFT_LEASE_GENERATION', 'NIGHTSHIFT_LEASE_NONCE', 'NIGHTSHIFT_WORKER_MARK')) {
    Remove-Item -Path ('Env:' + `$name) -ErrorAction SilentlyContinue
}
`$rc = 127
if (`$argv.Count -gt 0) {
    `$exe = [string]`$argv[0]
    `$rest = @()
    if (`$argv.Count -gt 1) { `$rest = @(`$argv[1..(`$argv.Count - 1)]) }
    try {
        & `$exe @rest > `$spec.Log 2>&1
        if (`$null -ne `$LASTEXITCODE) { `$rc = [int]`$LASTEXITCODE }
    }
    catch { `$rc = 127 }
}
`$endedAt = [DateTimeOffset]::Now.ToString('yyyy-MM-dd HH:mm:ss zzz')
try {
    Import-Module '$module' -Force -DisableNameChecking
    `$env:NIGHTSHIFT_RUN = [string]`$spec.Helper
    `$text = Get-NSCustomUsageText ([string]`$spec.Log) ([string]`$spec.Format) ([string]`$spec.InputField) ([string]`$spec.OutputField)
    if (`$text -like 'input=*') {
        `$null = Write-NSUsageRecord ([string]`$spec.NightshiftDir) ([string]`$spec.Worker) '' 'stop-payload' ('custom:' + [string]`$spec.Worker + ':' + [string]`$spec.Helper) '0' `$text
    }
    if (`$rc -eq 0) {
        try { Invoke-NSGateUsageHandback ([string]`$spec.NightshiftDir) (Split-Path -Parent ([string]`$spec.NightshiftDir)) }
        catch {
            `$env:NIGHTSHIFT_RUN = [string]`$spec.Parent
            Write-NSControlLog ([string]`$spec.NightshiftDir) ('helper ' + [string]`$spec.Helper + " could not close its item's session: " + `$_.Exception.Message)
            `$env:NIGHTSHIFT_RUN = [string]`$spec.Helper
        }
        [IO.File]::WriteAllText([string]`$spec.Ended, '', (New-Object Text.UTF8Encoding(`$false)))
        Remove-Item -LiteralPath ([string]`$spec.Armed) -Force -ErrorAction SilentlyContinue
        `$env:NIGHTSHIFT_RUN = [string]`$spec.Parent
        Write-NSControlLog ([string]`$spec.NightshiftDir) ('helper ' + [string]`$spec.Helper + ' clocked out: the worker finished')
    }
    `$endedAt = Get-NSLocalNow -Seconds
}
catch { `$null = `$_ }
`$lines = New-Object Collections.Generic.List[string]
`$lines.Add('exit=' + `$rc)
if (`$rc -gt 128) {
    `$signal = ''
    if (`$env:OS -ne 'Windows_NT') {
        `$named = & /bin/kill -l (`$rc - 128) 2>`$null
        if (`$LASTEXITCODE -eq 0) { `$signal = ([string]`$named).Trim() }
    }
    `$lines.Add('signal=' + `$signal)
}
`$lines.Add('ended=' + `$endedAt)
[IO.File]::AppendAllText([string]`$spec.Result, ((`$lines -join "``n") + "``n"), (New-Object Text.UTF8Encoding(`$false)))
exit `$rc
"@
    [IO.File]::WriteAllText($scriptPath, $child, (New-Object Text.UTF8Encoding($false)))
    $shell = (Get-Process -Id $PID).Path
    $launchArgv = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $scriptPath, '-Payload', $payloadPath)
    if (-not (Test-NSWindows)) {
        $perl = Get-Command perl -ErrorAction SilentlyContinue
        if ($null -ne $perl) {
            $launchArgv = @('-MPOSIX', '-e', 'POSIX::setsid(); exec @ARGV or die "exec: $!"', $shell) + $launchArgv
            $shell = [string]$perl.Source
        }
    }
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        if (-not (Test-NSWindows)) {
            # Start-Process joins the words and runs them through a shell. The setsid one-liner
            # has a semicolon, so the shell stops before exec and the worker never starts.
            $info = New-Object System.Diagnostics.ProcessStartInfo
            $info.FileName = $shell
            $info.WorkingDirectory = $Work
            $info.UseShellExecute = $false
            foreach ($part in $launchArgv) { [void]$info.ArgumentList.Add([string]$part) }
            $process = [System.Diagnostics.Process]::Start($info)
        }
        else {
            $start = @{ FilePath = $shell; WorkingDirectory = $Work; PassThru = $true }
            if ($PSVersionTable.PSEdition -eq 'Core') { $start.ArgumentList = $launchArgv }
            else {
                $quoted = New-Object Collections.Generic.List[string]
                foreach ($part in $launchArgv) {
                    if ($part -notmatch '[\s"]') { $quoted.Add($part) }
                    else { $quoted.Add('"' + $part.Replace('"', '\"') + '"') }
                }
                $start.ArgumentList = ($quoted -join ' ')
            }
            $start.WindowStyle = 'Hidden'
            $process = Start-Process @start
        }
    }
    catch { return 0 }
    finally { $ErrorActionPreference = $previous }
    if ($null -eq $process -or $process.Id -le 0) { return 0 }
    [IO.File]::AppendAllText($resultPath, ("pid=$($process.Id)`n"), (New-Object Text.UTF8Encoding($false)))
    return [int]$process.Id
}

# Get-NSHostInventory - the `ns hosts` table. One block per supported host, name order, blocks
# separated by a blank line, then one block per custom worker. Mirrors ns_hosts_report.
function Get-NSHostInventory {
    $blocks = New-Object Collections.Generic.List[string]
    foreach ($name in @(Get-NSHostNames)) {
        $blocks.Add((Get-NSHostInventoryBlock $name))
    }
    # The function returns one array. foreach on the call would join the blocks with a space.
    foreach ($block in $(Get-NSCustomHostBlocks)) {
        if (-not [string]::IsNullOrEmpty([string]$block)) { $blocks.Add([string]$block) }
    }
    if ($blocks.Count -eq 0) { return '' }
    return ($blocks -join "`n`n")
}
