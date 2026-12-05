# hosts/cursor.ps1 - Cursor's own behaviours for the Windows hooks, beside its data in
# hosts/cursor.sh. The same behaviours as the optional functions there; hosts/README.md lists them.

# Whose session end is the owner's hand on the door: the CLI worker's once one has run, otherwise
# the recorded conversation's, and only for a session the record names as Cursor's.
function Test-NSHostSessionEndOwner {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$SessionId = '')
    $worker = Get-NSCursorWorkerId $NightshiftDir
    $session = Read-NSSession $NightshiftDir
    if ($worker.Length -gt 0 -and (Test-NSCursorWorkerRan $NightshiftDir)) {
        if ($SessionId.Length -eq 0 -or $SessionId -ne $worker) { return $false }
    }
    elseif ($null -ne $session -and $session.SessionId.Length -gt 0 -and $SessionId.Length -gt 0 -and $session.SessionId -ne $SessionId) {
        return $false
    }
    return ($null -eq $session -or [string]::IsNullOrEmpty($session.HostName) -or $session.HostName -eq 'cursor')
}

# The launch the owner's tab made, recorded so the watchman can name it in the morning.
function Invoke-NSHostAfterPulse {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$PayloadJson = '')
    Add-NSCursorLaunchNote -NightshiftDir $NightshiftDir -PayloadJson $PayloadJson
}

# The install Cursor holds for Nightshift: its plugin cache first, then a local install.
function Find-NSHostInstall {
    param([Parameter(Mandatory = $true)][string]$HomeDir, [Parameter(Mandatory = $true)][string]$Runtime)
    $found = Get-NSCursorScanInstalls (Join-Path $HomeDir '.cursor/plugins/cache') $Runtime
    if (-not [string]::IsNullOrEmpty($found)) { return $found }
    return (Get-NSCursorScanInstalls (Join-Path $HomeDir '.cursor/plugins/local') $Runtime)
}

# The pulse's usage reading, from the payload. Each Cursor generation is one turn with its own counter.
function Read-NSHostUsage {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$SessionId, [string]$Source)
    $null = Write-NSUsageMarkArm $NightshiftDir
    $reading = Read-NSUsageCursor $Source
    if ([string]::IsNullOrEmpty($reading)) { return $false }
    $f = $reading.Split("`t")
    $identity = 'cursor:' + $SessionId
    if ($f.Length -ge 4 -and $f[3] -cne '0' -and $f[3].Length -gt 0) { $identity += ':' + $f[3] }
    if (-not (Write-NSUsageRecord $NightshiftDir 'cursor' $f[2] 'stop-payload' $identity '0' $f[0])) { return $false }
    Invoke-NSPulseTurn $NightshiftDir $identity $f[0]
    return $true
}

# Start's permission note.
function Get-NSHostPermissionsVerdicts {
    param([string]$ReadsFrom, [string]$NightshiftDir, [string]$Workspace)
    return 'warn permissions arm the Cursor watchman only; revival mints or resumes a CLI worker in .shift-worker and never passes the IDE conversation id to agent --resume'
}

# A helper or background worker's command line at <scope>, before the prompt. The worker runs in a CLI
# chat minted for it and recorded where the watchman resumes it; a plan mints nothing. $null for a
# scope this host cannot launch at. Mirrors host_worker_command.
function Get-NSHostWorkerCommand {
    param(
        [string]$Workspace,
        [string]$Scope,
        [bool]$Plan,
        [AllowEmptyString()][string]$Model = '',
        [AllowEmptyString()][string]$Effort = ''
    )
    if ($Scope -cne 'host-default') { return $null }
    $choice = Resolve-NSWorkerLaunchChoice 'cursor' $Model $Effort
    $command = [pscustomobject]@{
        Name = 'agent'; Session = ''; Error = [string]$choice.Error; Planned = $Plan
        Model = [string]$choice.Model; Effort = [string]$choice.Effort; Arguments = @()
    }
    if (-not [string]::IsNullOrEmpty($choice.Error) -or $Plan) { return $command }
    $minted = ''
    try { $minted = ([string](& agent create-chat 2>$null)).Trim() } catch { $minted = '' }
    $record = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'worker'
    if ($minted.Length -eq 0 -or $minted -match '[\s/\\]' -or -not (Write-NSAtomicLines -Path $record -Lines @($minted) -Private)) {
        $command.Error = 'agent create-chat did not give a CLI chat to start the worker in'
        return $command
    }
    $command.Session = $minted
    $arguments = New-Object Collections.Generic.List[string]
    foreach ($part in @("--resume=$minted", '-p', '--workspace', $Workspace, '--output-format', 'stream-json')) {
        $arguments.Add([string]$part)
    }
    foreach ($flag in @($choice.Flags)) { $arguments.Add([string]$flag) }
    $command.Arguments = $arguments.ToArray()
    return $command
}

# One string field of a stream-json event, or empty when the value is not a string.
function Get-NSCursorEventText {
    param($Event, [string]$Name)
    if ($null -eq $Event -or $null -eq $Event.PSObject.Properties[$Name]) { return '' }
    $value = $Event.$Name
    if ($value -isnot [string]) { return '' }
    return $value
}

# Get-NSCursorStreamReading <log> - the model from the first init event and the token fields from
# the last result that carries usage. $null when the log names neither.
function Get-NSCursorStreamReading {
    param([Parameter(Mandatory = $true)][string]$Path)
    $model = ''
    $usage = $null
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        $trim = $line.Trim()
        if (-not $trim.StartsWith('{')) { continue }
        try { $event = $trim | ConvertFrom-Json } catch { continue }
        if ($null -eq $event) { continue }
        $type = ''
        $subtype = ''
        if ($null -ne $event.PSObject.Properties['type']) { $type = [string]$event.type }
        if ($null -ne $event.PSObject.Properties['subtype']) { $subtype = [string]$event.subtype }
        if ($model.Length -eq 0 -and ($type -ceq 'init' -or $subtype -ceq 'init')) {
            # Cursor names a model the way its picker does. A recorded name is one word.
            $candidate = ([string](Get-NSCursorEventText $event 'model')).Replace(' ', '-')
            if ($candidate -cmatch '^[A-Za-z0-9._:+-]+$') { $model = $candidate }
        }
        if ($type -ceq 'result' -and $null -ne $event.PSObject.Properties['usage'] -and $null -ne $event.usage) {
            $usage = $event.usage
        }
    }
    if ($model.Length -eq 0 -and $null -eq $usage) { return $null }
    $fields = New-Object Collections.Generic.List[string]
    if ($null -ne $usage) {
        $dims = [ordered]@{
            input       = 'inputTokens'
            cache_write = 'cacheWriteTokens'
            cache_read  = 'cacheReadTokens'
            output      = 'outputTokens'
            reasoning   = 'reasoningTokens'
        }
        foreach ($name in @($dims.Keys)) {
            $key = [string]$dims[$name]
            if ($null -eq $usage.PSObject.Properties[$key]) { continue }
            $raw = [string]$usage.PSObject.Properties[$key].Value
            if ($raw -cmatch '^\d+$') { $fields.Add($name + '=' + $raw) }
        }
    }
    return [pscustomobject]@{ Model = $model; Fields = ($fields -join ',') }
}

# Add-NSHostWorkerUsage <ns> <log> - record a finished CLI worker. With no result the model is kept
# and the tokens stay unavailable. Mirrors host_worker_usage.
function Add-NSHostWorkerUsage {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$Log)
    if ([string]::IsNullOrEmpty($Log) -or -not (Test-Path -LiteralPath $Log -PathType Leaf) -or (Test-NSReparsePoint $Log)) { return }
    $reading = Get-NSCursorStreamReading $Log
    if ($null -eq $reading) { return }
    $id = Get-NSCursorWorkerId $NightshiftDir
    if ([string]::IsNullOrEmpty($id)) { $id = 'worker' }
    $identity = 'cursor:' + $id
    if ([string]::IsNullOrEmpty($reading.Fields)) {
        if ([string]::IsNullOrEmpty($reading.Model)) { return }
        $null = Write-NSUsageRecord $NightshiftDir 'cursor' $reading.Model 'stop-payload' $identity '0' 'unmeasured'
        return
    }
    if (-not (Write-NSUsageRecord $NightshiftDir 'cursor' $reading.Model 'stop-payload' $identity '0' $reading.Fields)) { return }
    Invoke-NSPulseTurn $NightshiftDir $identity $reading.Fields $reading.Model
}

# Get-NSCursorWorkerText <log> - the human text of a stream-json log, never the JSON itself.
function Get-NSCursorWorkerText {
    param([AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf) -or (Test-NSReparsePoint $Path)) { return '' }
    $pieces = New-Object Collections.Generic.List[string]
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        $trim = $line.Trim()
        if ($trim.Length -eq 0) { continue }
        if (-not $trim.StartsWith('{')) { $pieces.Add($trim); continue }
        try { $event = $trim | ConvertFrom-Json } catch { continue }
        $text = ''
        foreach ($key in @('result', 'error', 'message', 'text')) {
            $text = Get-NSCursorEventText $event $key
            if ($text.Length -gt 0) { break }
        }
        if ($text.Length -gt 0) { $pieces.Add($text) }
    }
    return ($pieces -join ' ')
}

# ------------------------------------------------------------------------------ the watchman
# What the Windows watchman reads for Cursor, over its defaults. Mirrors runtime/cursor/watchman.sh.
# A dead IDE session is handed to a CLI worker with a chat of its own, recorded in .shift-worker; the
# watchman clocks a finished shift out directly, since a headless worker runs no stop hook.
$script:NSWatchStopClocksOut = $true
$script:NSCursorModelSaid = $false
$script:NSCursorModelGone = $false
$script:NSCursorLaunchSaid = $false

function Test-NSMintFailed {
    $path = Get-NSLayoutPath $ns 'mint-failed'
    return ((Test-Path -LiteralPath $path -PathType Leaf) -and -not (Test-NSReparsePoint $path))
}

function Write-NSMintFailed {
    $path = Get-NSLayoutPath $ns 'mint-failed'
    if (Test-NSReparsePoint $path) { Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue }
    [IO.File]::WriteAllText($path, ('{0}{1}' -f (Get-NSUnixTime), [Environment]::NewLine), $utf8)
}

# The CLI worker id a revival resumes, without recording it: .shift-worker is written only when a
# revival launches under the id.
function Resolve-NSCursorWorkerId {
    $existing = Get-NSCursorWorkerId $ns
    if (-not [string]::IsNullOrEmpty($existing)) { return $existing }
    if (Test-NSMintFailed) { return '' }
    $transcript = Get-NSSessionValue 'Transcript'
    $origin = Get-NSSessionValue 'SessionId'
    if ($transcript -match '[/\\]\.cursor[/\\]chats([/\\]|$)' -and -not [string]::IsNullOrEmpty($origin)) { return $origin }
    if (-not [string]::IsNullOrEmpty($Agent)) {
        if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_CURSOR_TEST_WORKER)) { return $env:NIGHTSHIFT_CURSOR_TEST_WORKER }
        return 'minted-cli-worker'
    }
    try {
        $minted = (& agent create-chat 2>$null | Out-String).Trim()
    }
    catch {
        Write-NSMintFailed
        return ''
    }
    if ([string]::IsNullOrEmpty($minted) -or $minted -match '[\r\n/\\]') {
        Write-NSMintFailed
        return ''
    }
    return $minted
}

# A Cursor worker that exited after ticking a box is relaunched, unless the shift ended, stopped,
# passed its deadline, was closed by the owner, or was taken back by another session.
function Test-NSCursorRelaunchDue {
    param([Parameter(Mandatory = $true)][int]$OpenBefore)
    if (-not (Test-Path -LiteralPath $armedMarker -PathType Leaf) `
        -or (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'stop') -PathType Leaf) `
        -or -not (Test-Path -LiteralPath $punch -PathType Leaf) `
        -or (Test-NSRealEnded) -or (Test-NSRealSessionEnd) -or (Test-NSDeadlinePassed)) {
        return $false
    }
    $open = [int](Get-NSBoxCounts $punch).Open
    if ($open -le 0 -or $open -ge $OpenBefore) { return $false }
    # The worker's own lease, or the one it handed back when it exited: either way no live process
    # took the site back.
    $lease = Read-NSLease $ns
    if ($null -eq $lease -or ([string]::IsNullOrEmpty($lease.Nonce) -and -not [string]::IsNullOrEmpty($lease.ProcessId))) {
        return $false
    }
    return -not (Test-NSLeasePidLive $ns)
}

# The IDE runs no process the watchman can name.
function Get-NSHostProcessState { return 'Absent' }

function Get-NSWatchVerdict {
    param([bool]$PulseFresh)
    if ($PulseFresh) { return 'alive' }
    $session = Read-NSSession $ns
    $processState = 'Absent'
    if ($null -ne $session -and -not [string]::IsNullOrEmpty($session.ProcessId)) {
        $processState = Test-NSRecordedProcess $session.ProcessId $session.Start
        if ($processState -eq 'Alive') { return 'silent' }
    }
    if (Test-NSLeasePidLive $ns) { return 'silent' }
    if (-not (Test-NSPulseStale $ns $IntervalMinutes $script:WatchStart)) { return 'silent' }
    if ($processState -eq 'Unavailable') { return 'unavailable' }
    return 'dead'
}

# The revival runs under the CLI worker, minted when there is none yet; a worker minted this wake is
# recorded before it launches and starts from the fresh prompt.
$script:NSCursorFreshWorker = $false
function Initialize-NSWatchRevival {
    param([AllowEmptyString()][string]$SessionId)
    $had = -not [string]::IsNullOrEmpty((Get-NSCursorWorkerId $ns))
    $workerId = Resolve-NSCursorWorkerId
    if ([string]::IsNullOrEmpty($workerId)) {
        Write-NSLogLine 'watchman: could not mint a CLI worker - not passing the IDE conversation to agent --resume'
        return $null
    }
    $script:NSCursorFreshWorker = -not $had
    # Minting has no deadline of its own, and the tab it replaces can come back meanwhile.
    if ($script:NSCursorFreshWorker -and (Get-NSSiteVerdict) -ne 'dead') {
        Write-NSLogLine 'watchman: session activity while the CLI worker was minted - not reviving'
        $script:MintHeld = $true
        return $null
    }
    if ($script:NSCursorFreshWorker -and -not (Write-NSCursorWorkerId $ns $workerId)) { return $null }
    return [pscustomobject]@{ SessionId = $workerId; FreshPrompt = -not $had }
}

# An id this wake recorded for a revival that never launched goes again, so the origin tab is not
# pointed at an empty chat. An id an earlier revival ran under stays.
function Undo-NSWatchRevival {
    param([AllowEmptyString()][string]$SessionId)
    if (-not $script:NSCursorFreshWorker -or (Get-NSCursorWorkerId $ns) -ne $SessionId) { return }
    Remove-Item -LiteralPath (Get-NSLayoutPath $ns 'worker') -Force -ErrorAction SilentlyContinue
}

# A revival that returned without moving the shift does not own the chat. Forget a worker minted
# for this attempt, as a failed lease transfer does, and give the lease back to the recorded chat.
function Clear-NSCursorUnprovedRevival {
    param([AllowEmptyString()][string]$SessionId)
    Write-NSLogLine ('watchman: revival child returned without moving the shift ' + [char]0x2014 + ' not counting it as a resume')
    Undo-NSWatchRevival $SessionId
    $null = Restore-NSLeaseInteractive $ns
}

function Get-NSWatchRevival {
    param([int]$Attempt, [AllowEmptyString()][string]$SessionId, [string]$LaunchScope, [bool]$Fresh,
          [string]$Prompt, [string]$FreshPrompt)
    $arguments = New-Object Collections.Generic.List[string]
    foreach ($argument in @("--resume=$SessionId", '-p', '--workspace', $workspace, '--output-format', 'stream-json')) { $arguments.Add($argument) }
    $launch = Get-NSCursorLaunch $ns
    if (-not $script:NSCursorLaunchSaid) {
        $launchNote = Get-NSCursorLaunchDefaultNote $ns
        if (-not [string]::IsNullOrEmpty($launchNote)) {
            $script:NSCursorLaunchSaid = $true
            Write-NSLogLine $launchNote
        }
    }
    $omitModel = [bool]$script:NSCursorModelGone
    if (-not $omitModel -and $launch.ModelKnown -and -not [string]::IsNullOrEmpty($launch.Model) -and (Test-NSCursorModelMissing $launch.Model)) {
        $omitModel = $true
        $script:NSCursorModelGone = $true
        if (-not $script:NSCursorModelSaid) {
            $script:NSCursorModelSaid = $true
            Write-NSLogLine ('watchman: recorded model ' + $launch.Model + ' is not in the Cursor model list - using the CLI default')
            Add-NSWatchmanNotice $ns ('the Cursor model ' + $launch.Model + ' is not available; the revival uses the host default and does not name another model')
        }
    }
    $skipModelValue = $false
    foreach ($extra in (Get-NSCursorLaunchArguments $ns)) {
        if ($omitModel -and $extra -ceq '--model') {
            $skipModelValue = $true
            continue
        }
        if ($skipModelValue) {
            $skipModelValue = $false
            continue
        }
        $arguments.Add([string]$extra)
    }
    $arguments.Add($Prompt)
    return [pscustomobject]@{ Name = 'agent'; Arguments = $arguments.ToArray() }
}

# A headless `agent -p` worker runs no stop hook, so the clock-out gate cannot hold it: it exits when
# its turn ends, open boxes or not. A run that ticked a box earns the next one.
function Invoke-NSWatchAfterRevival {
    param([string]$CommandName, $Arguments, [string]$FileName, [string]$SessionId, [int]$OpenBefore)
    $Arguments[$Arguments.Count - 1] = $revivalPrompt
    $workerLog = Get-NSLayoutPath $ns 'worker-output'
    $argumentLine = Get-NSAgentArgumentLine $CommandName $Arguments -OutputPath $workerLog
    while (Test-NSCursorRelaunchDue $OpenBefore) {
        $OpenBefore = [int](Get-NSBoxCounts $punch).Open
        if ([string]::IsNullOrEmpty($Agent)) {
            $relaunchScope = Get-NSRecoveryEffectiveScope $workspace $HostName
            if ($relaunchScope -clike 'unavailable:*') {
                Write-NSLogLine ('watchman: ' + (Get-NSRecoveryRefusal $relaunchScope) + '. Recovery cannot restore this configured scope.')
                Write-NSLogLine ('watchman: the work is untouched. ' + (Get-NSRecoveryRepair $workspace $relaunchScope))
                Write-NSReason -NightshiftDir $ns -Code 'recovery-scope-unavailable'
                break
            }
        }
        Write-NSLogLine "watchman: CLI worker $SessionId exited with $OpenBefore open $([char]0x2014) relaunching it"
        $lease = Takeover-NSLease $ns $SessionId $HostName
        if ($null -eq $lease) {
            Write-NSLogLine 'watchman: process lease transfer failed - not spawning beside an unfenced session'
            break
        }
        $env:NIGHTSHIFT_LEASE_GENERATION = [string]$lease.Generation
        $env:NIGHTSHIFT_LEASE_NONCE = $lease.Nonce
        try {
            $process = Start-Process -FilePath $FileName -ArgumentList $argumentLine `
                -WorkingDirectory $workTarget -WindowStyle Hidden -PassThru -ErrorAction Stop
        }
        catch {
            Write-NSLogLine ('watchman: spawn failed: ' + $_.Exception.Message)
            break
        }
        $start = Get-NSProcessStart $process.Id
        $null = Attach-NSLeaseProcess $ns $HostName $lease.Nonce ([string]$lease.Generation) ([string]$process.Id) $start
        $process.WaitForExit()
        Add-NSHostWorkerUsage $ns $workerLog
        # The recovery lease stays. Handing it back would make a worker that ticked a box look
        # as if it had never run, and the origin tab would keep a shift that had already moved.
    }
}

# The shared ending, under the site lock, with no agent.
function Invoke-NSWatchClockOut {
    param([Parameter(Mandatory = $true)][string]$Why)
    $clock = Invoke-NSWatchmanDirectClockOut -Workspace $workspace -HostName cursor -IntervalMinutes $IntervalMinutes
    if ($clock.Released) { return 'released' }
    if ($clock.Waiting) {
        Write-NSLogLine $clock.Reason
        return 'wait'
    }
    if ($clock.Reason -eq 'not due') { return 'notdue' }
    return 'failed'
}

# A mint that failed stays failed until Start: a revival would only try the IDE id it must not use.
function Test-NSWatchHold {
    if (-not [string]::IsNullOrEmpty((Get-NSCursorWorkerId $ns)) -or -not (Test-NSMintFailed)) { return $false }
    Write-NSReason $ns 'silent-standby' 'mint-failed'
    return $true
}

function Get-NSWatchRevivedNotice {
    param([string]$How, [string]$Stamp, [AllowEmptyString()][string]$SessionId)
    $worker = Get-NSCursorWorkerId $ns
    if ([string]::IsNullOrEmpty($worker)) { return '' }
    return "- [notice] $Stamp - the shift session died and the watchman revived it in a CLI worker. To see it, run this in a terminal: agent --resume=`"$worker`" --workspace `"$workspace`". To stop it, ask Nightshift to stop."
}
