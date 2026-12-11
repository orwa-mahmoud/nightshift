param(
    [string]$Project = [Environment]::CurrentDirectory,
    [Parameter(Mandatory = $true)][string]$HostName,
    [int]$IntervalMinutes = -1,
    [string]$Agent = '',
    [int]$MaxWakes = 0,
    [string]$Run = ''
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$utf8 = New-Object Text.UTF8Encoding($false)

# In a workspace that keeps runs, this watchman watches the run its command line names.
if ($Run.Length -gt 0) { $env:NIGHTSHIFT_RUN = $Run }
$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
if ($HostName -cnotin (Get-NSHostNames)) { throw "watchman: no host named '$HostName' (expected one of: $((Get-NSHostNames) -join ', '))" }
if (-not (Test-NSCopyServesHost $pluginRoot $HostName)) { exit 0 }
$script:NSWatchmanHandoff = $false
try { $script:NSWatchmanScript = (Resolve-Path -LiteralPath $PSCommandPath).ProviderPath } catch { $script:NSWatchmanScript = $PSCommandPath }
$script:NSWatchmanSelfVersion = Get-NSPluginVersion $pluginRoot.ProviderPath

# Write-NSLogLine - one shift-log line. A workspace folder removed before or during the write ends
# the shift, so the line is dropped; any other failure to write is reported.
function Write-NSLogLine {
    param([Parameter(Mandatory = $true)][string]$Message)
    if (-not (Test-Path -LiteralPath $ns -PathType Container)) { return }
    $line = '{0} - {1}{2}' -f (Get-NSLocalNow -Seconds), $Message, [Environment]::NewLine
    try {
        [IO.File]::AppendAllText($log, $line, $utf8)
    }
    catch [IO.DirectoryNotFoundException] {
        if (Test-Path -LiteralPath $ns -PathType Container) { throw }
    }
}

function Complete-NSCoordinatorMove {
    param($Choice)
    $moved = Start-NSCoordinatorHost -NightshiftDir $ns -Workspace $workspace -HostName $Choice.HostName -Model $Choice.Model -Effort $Choice.Effort -Why $Choice.Why -Reset $Choice.Reset
    if (-not $moved.Ok) {
        Write-NSLogLine ('watchman: ' + $moved.Message)
        return $false
    }
    Write-NSLogLine ('watchman: ' + $moved.Message)
    $script:NSWatchmanHandoff = $true
    $env:NIGHTSHIFT_WATCH_HANDOFF = '1'
    $env:NIGHTSHIFT_WATCH_HANDOFF_PID = [string]$PID
    $env:NIGHTSHIFT_WATCH_IMMEDIATE = '1'
    $arguments = New-Object Collections.Generic.List[string]
    foreach ($argument in @(
            '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $script:NSWatchmanScript,
            '-Project', $workspace, '-HostName', $Choice.HostName,
            '-IntervalMinutes', [string]$IntervalMinutes, '-MaxWakes', [string]$MaxWakes
        )) { $arguments.Add([string]$argument) }
    if (-not [string]::IsNullOrEmpty($Run)) {
        $arguments.Add('-Run')
        $arguments.Add($Run)
    }
    $argumentLine = (($arguments | ForEach-Object { Quote-NSWindowsArgument $_ }) -join ' ')
    try {
        $child = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList $argumentLine -WorkingDirectory $workspace -WindowStyle Hidden -PassThru
        $deadline = [DateTime]::UtcNow.AddSeconds(8)
        do {
            Start-Sleep -Milliseconds 100
            try {
                $owner = @([IO.File]::ReadAllLines($pidFile))
                if ($owner.Count -gt 0 -and [string]$owner[0] -eq [string]$child.Id) { break }
            }
            catch { continue }
        } while ([DateTime]::UtcNow -lt $deadline)
    }
    catch { }
    return $true
}

function Get-NSSessionValue {
    param([Parameter(Mandatory = $true)][string]$Name)
    $session = Read-NSSession $ns
    if ($null -eq $session) {
        return ''
    }
    return [string]$session.$Name
}

function Test-NSDeadlinePassed {
    $path = Get-NSLayoutPath $ns 'deadline'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        return $false
    }
    if (Test-NSReparsePoint $path) {
        return $false
    }
    try {
        $value = ([IO.File]::ReadAllText($path)).Trim()
        return $value -match '^[0-9]+$' -and (Get-NSUnixTime) -ge [long]$value
    }
    catch {
        return $false
    }
}

function Test-NSRealEnded {
    $path = Get-NSLayoutPath $ns 'ended'
    return ((Test-Path -LiteralPath $path -PathType Leaf) -and -not (Test-NSReparsePoint $path))
}

function Test-NSRealSessionEnd {
    $path = Get-NSLayoutPath $ns 'session-end'
    return ((Test-Path -LiteralPath $path -PathType Leaf) -and -not (Test-NSReparsePoint $path))
}

function Get-NSTranscript {
    $recorded = Get-NSSessionValue 'Transcript'
    if (-not [string]::IsNullOrEmpty($recorded) -and (Test-Path -LiteralPath $recorded -PathType Leaf)) {
        return $recorded
    }
    $override = [string]$env:NIGHTSHIFT_WATCH_TRANSCRIPTS
    if (-not [string]::IsNullOrEmpty($override) -and (Test-Path -LiteralPath $override -PathType Leaf)) {
        return $override
    }
    $directory = ''
    if (-not [string]::IsNullOrEmpty($override) -and (Test-Path -LiteralPath $override -PathType Container)) {
        $directory = $override
    }
    else {
        $directory = Get-NSWatchTranscriptDir
    }
    if ([string]::IsNullOrEmpty($directory) -or -not (Test-Path -LiteralPath $directory -PathType Container)) {
        return ''
    }
    $latest = Get-ChildItem -LiteralPath $directory -Filter '*.jsonl' -File -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTimeUtc -Descending |
        Select-Object -First 1
    if ($null -eq $latest) {
        return ''
    }
    return $latest.FullName
}

# What a host's own hosts/<host>.ps1 changes about the watchman. Each default below is the answer for a
# host that does not say otherwise; the host file, loaded after them, overrides only what differs. A
# host's file must define Get-NSWatchVerdict and Get-NSWatchRevival.

# Get-NSWatchTranscriptDir - where the host keeps the session transcripts, when the record names none.
function Get-NSWatchTranscriptDir { return '' }

# Test-NSOwnerPaused - the owner interrupted the session (Esc), so it is stood by, never resumed.
function Test-NSOwnerPaused { return $false }

# Test-NSWatchLimitStop <verdict> - the verdict is a session stopped at a usage limit.
function Test-NSWatchLimitStop { param([string]$Verdict) return $false }

# Initialize-NSWatchRevival <session-id> - the session a revival runs under, and whether it starts from
# the fresh prompt; $null when there is none to run, logged.
function Initialize-NSWatchRevival {
    param([AllowEmptyString()][string]$SessionId)
    return [pscustomobject]@{ SessionId = $SessionId; FreshPrompt = $false }
}

# Undo-NSWatchRevival <session-id> - forget what Initialize-NSWatchRevival recorded for a revival that
# never ran.
function Undo-NSWatchRevival { param([AllowEmptyString()][string]$SessionId) }

# Invoke-NSWatchAfterRevival - anything the host does once a revival proved itself.
function Invoke-NSWatchAfterRevival {
    param([string]$CommandName, $Arguments, [string]$FileName, [string]$SessionId, [int]$OpenBefore)
}

# Invoke-NSWatchClockOut <ticked|deadline|stop> - one clock-out for a shift that is over: released,
# failed, wait (the session is still working) or notdue. The default spawns the clock-out turn.
$script:NSWatchStopClocksOut = $false
# Said once: the clock-out waits while the session is still working.
$script:NSClockWaitSaid = $false
function Invoke-NSWatchClockOut {
    param([Parameter(Mandatory = $true)][string]$Why)
    $label = if ($Why -eq 'ticked') { 'every box is ticked' } else { 'quitting time passed' }
    Write-NSLogLine "watchman: $label but the shift never clocked out - spawning the clock-out (attempt 1/1)"
    $null = Start-NSAgent 1 2
    if (Test-NSRealEnded) {
        $null = Release-NSLease $ns
        return 'released'
    }
    $null = Restore-NSLeaseInteractive $ns
    Write-NSLogLine 'watchman: clock-out attempt 1/1 returned without releasing the shift - standing down'
    return 'failed'
}

# Test-NSWatchHold - hold this wake without revival or clock-out, the reason already written.
function Test-NSWatchHold { return $false }

# Test-NSWatchStandsDown <session-id> - the recorded session can never be revived, logged.
function Test-NSWatchStandsDown { param([AllowEmptyString()][string]$SessionId) return $false }

# Get-NSWatchResumeCommand <session-id> - how the owner opens the shift's conversation, or ''.
function Get-NSWatchResumeCommand { param([AllowEmptyString()][string]$SessionId) return '' }

# Get-NSWatchRevivedNotice <how> <stamp> <session-id> - the parking-lot line after a revival, or ''.
function Get-NSWatchRevivedNotice { param([string]$How, [string]$Stamp, [AllowEmptyString()][string]$SessionId) return '' }

# Test-NSUsageLimitRevivalOff - true when the owner set watchAfterUsageLimit to false.
function Test-NSUsageLimitRevivalOff {
    return ([string](Get-NSRule $workspace 'watchAfterUsageLimit' ([string]$env:NIGHTSHIFT_WATCH_AFTER_USAGE_LIMIT))) -eq 'false'
}

# Host-general evidence for the watchman's own backoff, distinct from a host's structured error
# field. Looks for the same signal words
# the POSIX watchman keys its backoff on: a rate limit, a usage limit, HTTP 429/529, or a
# bare mention of "api" in the transcript tail.
function Test-NSApiFailureEvidence {
    $transcript = Get-NSTranscript
    if ([string]::IsNullOrEmpty($transcript)) {
        return $false
    }
    try {
        $tail = @(Get-Content -LiteralPath $transcript -Tail 25 -ErrorAction Stop)
    }
    catch {
        return $false
    }
    $text = $tail -join [Environment]::NewLine
    return $text -match '(?i)rate limit|usage limit|\b429\b|\b529\b|\bapi\b'
}

$script:TranscriptStamp = ''
$script:WedgeSeen = [long]-1
$script:MintHeld = $false
# The transcript sample for the hooks-silent note. Bytes below 0 means no sample yet.
$script:HooksGrowthPath = ''
$script:HooksGrowthBytes = [long]-1
$script:HooksGrowthSince = [long]0
# The reset of a usage limit too far ahead to wait for; 0 when none is held.
$script:LimitFarReset = [long]0

# One sample of the session transcript, then the shared notice. A missing file is not growth.
function Update-NSWatchHooksGrowth {
    $path = [string](Get-NSTranscript)
    $bytes = [long]-1
    if (-not [string]::IsNullOrEmpty($path) -and (Test-Path -LiteralPath $path -PathType Leaf) -and -not (Test-NSReparsePoint $path)) {
        try { $bytes = [long](Get-Item -LiteralPath $path -ErrorAction Stop).Length } catch { $bytes = [long]-1 }
    }
    $now = Get-NSUnixTime
    if ($bytes -lt 0) {
        $script:HooksGrowthPath = ''
        $script:HooksGrowthBytes = [long]-1
        $script:HooksGrowthSince = [long]0
        Invoke-NSWatchmanHooksNotice -NightshiftDir $ns -HostName $HostName -Since 0 -GrowthSeconds 0
        return
    }
    if ($path -ne $script:HooksGrowthPath) {
        $script:HooksGrowthPath = $path
        $script:HooksGrowthBytes = [long]-1
        $script:HooksGrowthSince = [long]0
    }
    $span = Get-NSWatchmanGrowthSpan -LastBytes $script:HooksGrowthBytes -Since $script:HooksGrowthSince -Bytes $bytes -Now $now
    $script:HooksGrowthBytes = [long]$span.Bytes
    $script:HooksGrowthSince = [long]$span.Since
    $since = [long]$span.Since
    if ($since -lt 0) { $since = [long]0 }
    Invoke-NSWatchmanHooksNotice -NightshiftDir $ns -HostName $HostName -Since $since -GrowthSeconds ([long]$span.Span)
}
function Set-NSTranscriptBaseline {
    $transcript = Get-NSTranscript
    if ([string]::IsNullOrEmpty($transcript)) {
        $script:TranscriptStamp = ''
        return
    }
    try {
        $item = Get-Item -LiteralPath $transcript -ErrorAction Stop
        $script:TranscriptStamp = "$($item.Length):$($item.LastWriteTimeUtc.Ticks)"
    }
    catch {
        $script:TranscriptStamp = ''
    }
}

function Test-NSTranscriptPulse {
    $transcript = Get-NSTranscript
    if ([string]::IsNullOrEmpty($transcript)) {
        return $false
    }
    try {
        $item = Get-Item -LiteralPath $transcript -ErrorAction Stop
        $current = "$($item.Length):$($item.LastWriteTimeUtc.Ticks)"
        return [string]::IsNullOrEmpty($script:TranscriptStamp) -or $current -ne $script:TranscriptStamp
    }
    catch {
        return $false
    }
}

# Get-NSHostProcessState - whether any process of this host runs on the machine.
function Get-NSHostProcessState {
    try {
        $processes = @(Get-Process -Name $HostName -ErrorAction SilentlyContinue)
        if ($processes.Count -gt 0) {
            return 'Present'
        }
        return 'Absent'
    }
    catch {
        return 'Unavailable'
    }
}

function Get-NSSiteVerdict {
    if (Test-NSOwnerPaused) {
        return 'esc'
    }
    if (Test-NSTranscriptPulse) {
        return 'alive'
    }
    return (Get-NSWatchVerdict -PulseFresh ([bool](Test-NSPulseFresh $ns $IntervalMinutes)))
}

function Start-NSAgent {
    param(
        [Parameter(Mandatory = $true)][int]$Attempt,
        [Parameter(Mandatory = $true)][int]$TotalAttempts
    )
    $script:MintHeld = $false
    # The permission scope a revived session starts under is the owner's, and it never widens
    # between rungs: a failed revival is retried at the same scope, never a broader one. A scope
    # that cannot be restored refuses before a Cursor worker is minted.
    $launchScope = Get-NSRecoveryEffectiveScope $workspace $HostName
    if ($launchScope -clike 'unavailable:*') {
        Write-NSLogLine ('watchman: ' + (Get-NSRecoveryRefusal $launchScope) + '. Recovery cannot restore this configured scope.')
        Write-NSLogLine ('watchman: the work is untouched. ' + (Get-NSRecoveryRepair $workspace $launchScope))
        Write-NSReason -NightshiftDir $ns -Code 'recovery-scope-unavailable'
        return $false
    }
    # The session the revival runs under is the host's to prepare.
    $prepared = Initialize-NSWatchRevival (Get-NSSessionValue 'SessionId')
    if ($null -eq $prepared) {
        return $false
    }
    $sessionId = [string]$prepared.SessionId
    $null = Confirm-NSWorkTargetLink $workspace
    $openBefore = [int](Get-NSBoxCounts $punch).Open
    $fresh = $Attempt -ge $TotalAttempts -and $TotalAttempts -gt 1
    Write-NSLogLine ('watchman: reviving under launch scope ' + $launchScope)
    $prompt = if ($fresh -or $prepared.FreshPrompt) { $freshPrompt } else { $revivalPrompt }
    $lease = Takeover-NSLease $ns $sessionId $HostName
    if ($null -eq $lease) {
        Write-NSLogLine 'watchman: process lease transfer failed - not spawning beside an unfenced session'
        Undo-NSWatchRevival $sessionId
        return $false
    }

    $commandName = ''
    $commandArguments = New-Object Collections.Generic.List[string]
    if (-not [string]::IsNullOrEmpty($Agent)) {
        if (Test-Path -LiteralPath $Agent.Trim("'`"") -PathType Leaf) {
            $commandName = $Agent.Trim("'`"")
        }
        else {
            $tokens = @($Agent.Trim() -split '\s+' | Where-Object { -not [string]::IsNullOrEmpty($_) })
            $commandName = $tokens[0].Trim("'`"")
            if ($tokens.Count -gt 1) {
                foreach ($token in $tokens[1..($tokens.Count - 1)]) {
                    $commandArguments.Add($token.Trim("'`""))
                }
            }
        }
        $commandArguments.Add($prompt)
    }
    else {
        $revival = Get-NSWatchRevival -Attempt $Attempt -SessionId $sessionId -LaunchScope $launchScope `
            -Fresh $fresh -Prompt $prompt -FreshPrompt $freshPrompt
        $commandName = [string]$revival.Name
        foreach ($argument in @($revival.Arguments)) { $commandArguments.Add([string]$argument) }
    }
    $revivalChoice = Add-NSRevivalWorkerChoice $ns $HostName $commandName $commandArguments
    $fileName = 'powershell.exe'

    # The revival names the workspace in the variable the host's processes read it from.
    $projectVariable = @(Get-NSHostList (Get-NSHostDescriptor "$pluginRoot" $HostName) 'PROJECT_ENV')[0]
    $oldProject = [Environment]::GetEnvironmentVariable($projectVariable)
    $oldRevival = $env:NIGHTSHIFT_REVIVAL
    $oldGeneration = $env:NIGHTSHIFT_LEASE_GENERATION
    $oldNonce = $env:NIGHTSHIFT_LEASE_NONCE
    $oldMark = $env:NIGHTSHIFT_WORKER_MARK
    $oldModel = $env:NIGHTSHIFT_WORKER_MODEL
    $oldEffort = $env:NIGHTSHIFT_WORKER_EFFORT
    try {
        [Environment]::SetEnvironmentVariable($projectVariable, $workspace)
        $env:NIGHTSHIFT_REVIVAL = '1'
        $env:NIGHTSHIFT_LEASE_GENERATION = [string]$lease.Generation
        $env:NIGHTSHIFT_LEASE_NONCE = $lease.Nonce
        $env:NIGHTSHIFT_WORKER_MARK = Get-NSWorkerProgressMark $ns $workspace
        $env:NIGHTSHIFT_WORKER_MODEL = [string]$revivalChoice.Model
        $env:NIGHTSHIFT_WORKER_EFFORT = [string]$revivalChoice.Effort
        $workerLog = ''
        $descriptor = Get-NSHostDescriptor "$pluginRoot" $HostName
        if ([string]$descriptor['CLI_WORKER'] -eq '1') { $workerLog = Get-NSLayoutPath $ns 'worker-output' }
        $argumentLine = Get-NSAgentArgumentLine $commandName $commandArguments -OutputPath $workerLog
        try {
            $process = Start-Process -FilePath $fileName -ArgumentList $argumentLine `
                -WorkingDirectory $workTarget -WindowStyle Hidden -PassThru -ErrorAction Stop
        }
        catch {
            Write-NSLogLine ('watchman: spawn failed: ' + $_.Exception.Message)
            Undo-NSWatchRevival $sessionId
            return $false
        }
        $start = Get-NSProcessStart $process.Id
        $null = Attach-NSLeaseProcess $ns $HostName $lease.Nonce ([string]$lease.Generation) ([string]$process.Id) $start
        $process.WaitForExit()
        if ($workerLog.Length -gt 0) { $null = Invoke-NSHostBehaviour $HostName 'Add-NSHostWorkerUsage' @($ns, $workerLog) }
        # A revival that finished cleanly leaves a lease that fences nobody: it goes back to the
        # recorded conversation. A Cursor CLI worker keeps that recovery lease until the host
        # sees whether the shift moved. A failed attempt on any other host leaves the lease to
        # the restore and the dead-holder reclaim.
        $keepsRecoveryLease = $false
        try {
            $keepsRecoveryLease = [string](Get-NSHostDescriptor "$pluginRoot" $HostName)['CLI_WORKER'] -ceq '1'
        }
        catch {
            $keepsRecoveryLease = $false
        }
        if ($process.ExitCode -eq 0 -and -not $keepsRecoveryLease) {
            $null = Invoke-NSLeaseHandBack $ns $HostName $lease.Nonce ([string]$lease.Generation)
        }
        if (-not (Test-NSWatchmanRevivalProved -NightshiftDir $ns -Sentinel '' -IntervalMinutes $IntervalMinutes -OpenBefore $openBefore)) {
            if ($keepsRecoveryLease -and (Get-Command Clear-NSCursorUnprovedRevival -ErrorAction SilentlyContinue)) {
                Clear-NSCursorUnprovedRevival $sessionId
            }
            return $false
        }
        Invoke-NSWatchAfterRevival -CommandName $commandName -Arguments $commandArguments -FileName $fileName `
            -SessionId $sessionId -OpenBefore $openBefore
        return $true
    }
    finally {
        [Environment]::SetEnvironmentVariable($projectVariable, $oldProject)
        $env:NIGHTSHIFT_REVIVAL = $oldRevival
        $env:NIGHTSHIFT_LEASE_GENERATION = $oldGeneration
        $env:NIGHTSHIFT_LEASE_NONCE = $oldNonce
        $env:NIGHTSHIFT_WORKER_MARK = $oldMark
        $env:NIGHTSHIFT_WORKER_MODEL = $oldModel
        $env:NIGHTSHIFT_WORKER_EFFORT = $oldEffort
    }
}

# Test-NSWatchLimitTurn - true when the session's own host says this turn ended at a usage limit.
function Test-NSWatchLimitTurn {
    $session = Read-NSSession $ns
    $limitHost = $HostName
    if ($null -ne $session -and -not [string]::IsNullOrEmpty([string]$session.HostName)) {
        $limitHost = [string]$session.HostName
    }
    return (Test-NSLimitTurnEnded $limitHost (Get-NSTranscript))
}

function Get-NSHoldReason {
    if (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'stop') -PathType Leaf) {
        return 'stop-work order'
    }
    if (Test-NSWorkerRevivalHeld $ns) {
        # A usage-limit turn is not a worker stuck on the owner. Drop the hold and keep going.
        if (Test-NSWatchLimitTurn) {
            Clear-NSWorkerRevivalHold $ns
        }
        else {
            return 'blocked worker'
        }
    }
    if ((Test-NSRealEnded) `
        -or -not (Test-Path -LiteralPath $punch -PathType Leaf)) {
        return 'shift ended'
    }
    if ((Get-NSBoxCounts $punch).Open -eq 0) {
        $evidenceHold = ''
        try { $evidenceHold = [string](Get-NSEvidenceHold $workspace $punch) } catch { $evidenceHold = '' }
        if ([string]::IsNullOrEmpty($evidenceHold)) { return 'all boxes ticked' }
    }
    if (Test-NSDeadlinePassed) {
        return 'deadline passed'
    }
    if (Test-NSRealSessionEnd) {
        return 'clean session end'
    }
    $verdict = Get-NSSiteVerdict
    if ($verdict -eq 'alive') { return 'session activity' }
    if ($verdict -eq 'esc') { return 'owner Esc' }
    if ($verdict -eq 'silent' -or $verdict -eq 'limited' -or $verdict -eq 'idle') { return '' }
    if ($verdict -eq 'auto-continue') { return 'Claude Code waiting for the usage limit to reset' }
    if ($verdict -eq 'tabs') { return "a live $HostName process" }
    if ($verdict -eq 'unavailable') { return 'process evidence unavailable' }
    return ''
}

# The host's own answers, over the defaults above.
$hostBehaviours = Join-Path $pluginRoot "hosts/$HostName.ps1"
if (Test-Path -LiteralPath $hostBehaviours -PathType Leaf) { . $hostBehaviours }
if (-not (Test-Path -LiteralPath 'function:Get-NSWatchVerdict') -or -not (Test-Path -LiteralPath 'function:Get-NSWatchRevival')) {
    throw "watchman: $HostName has no Windows watchman (hosts/$HostName.ps1 defines no Get-NSWatchVerdict and Get-NSWatchRevival)"
}

$workspace = Resolve-NSWorkspaceRoot (Resolve-NSCanonicalPath $Project)
$ns = Join-Path $workspace '.nightshift'
if (-not (Test-Path -LiteralPath $ns -PathType Container)) {
    throw "watchman: no .nightshift at $workspace"
}
$stateKind = Get-NSStateKind $workspace
if ($stateKind -in @('malformed', 'future')) {
    Write-NSReason $ns 'unsupported-state' $stateKind
    throw ('watchman: ' + (Get-NSStateRefuseMessage $stateKind))
}
try {
    $workTarget = Resolve-NSWorkTarget $workspace
}
catch {
    $workTarget = $workspace
}

if ($IntervalMinutes -lt 0) {
    $override = [string]$env:NIGHTSHIFT_WATCH
    $rawInterval = Get-NSRule $workspace 'watchMinutes' $override
    if ($rawInterval -notmatch '^[0-9]+$') {
        Write-NSReason $ns 'unreadable-rules' 'watchMinutes'
        throw "watchman: watchMinutes missing or not whole minutes - $(Get-NSLayoutName $ns 'rules') absent or incomplete; run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)"
    }
    $IntervalMinutes = [int]$rawInterval
}
if ($IntervalMinutes -eq 0) {
    exit 0
}

$retrySpacing = Get-NSRule $workspace 'watchRetrySeconds' ([string]$env:NIGHTSHIFT_WATCH_RETRY)
$revivalPrompt = Expand-NSInjectedPaths $workspace (Get-NSRule $workspace 'revivalPrompt' ([string]$env:NIGHTSHIFT_REVIVAL_PROMPT))
$freshPrompt = Expand-NSInjectedPaths $workspace (Get-NSRule $workspace 'freshRevivalPrompt' ([string]$env:NIGHTSHIFT_FRESH_PROMPT))
$notify = Get-NSRule $workspace 'notifyCommand' ([string]$env:NIGHTSHIFT_NOTIFY_CMD)
# Empty watchAgent keeps the host default resume ladder; non-empty is used verbatim.
# --Agent / env wins when already set by the caller.
if ([string]::IsNullOrEmpty($Agent)) {
    $Agent = Get-NSRule $workspace 'watchAgent' ([string]$env:NIGHTSHIFT_WATCH_AGENT)
}
$downNotified = $false
if ([string]::IsNullOrEmpty($retrySpacing) -or [string]::IsNullOrEmpty($revivalPrompt) `
    -or [string]::IsNullOrEmpty($freshPrompt)) {
    $missing = if ([string]::IsNullOrEmpty($retrySpacing)) { 'watchRetrySeconds' }
        elseif ([string]::IsNullOrEmpty($revivalPrompt)) { 'revivalPrompt' }
        else { 'freshRevivalPrompt' }
    Write-NSReason $ns 'unreadable-rules' $missing
    throw "watchman: $missing missing - $(Get-NSLayoutName $ns 'rules') absent or incomplete; run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)"
}
$retryValues = New-Object Collections.Generic.List[int]
foreach ($value in ($retrySpacing -split '\s+')) {
    if ([string]::IsNullOrEmpty($value)) {
        continue
    }
    if ($value -notmatch '^[0-9]+$') {
        throw 'watchman: watchRetrySeconds must contain whole seconds'
    }
    $retryValues.Add([int]$value)
}

$punch = Get-NSLayoutPath $ns 'punch-list'
$log = Get-NSLayoutPath $ns 'shift-log'
$pidFile = Get-NSLayoutPath $ns 'watchman'
$tick = Get-NSLayoutPath $ns 'watchman-tick'

$watchmanMutex = Enter-NSMutex $ns '.watchman'
if ($null -eq $watchmanMutex) {
    throw 'watchman: another watchman owns this workspace'
}

try {
    if (Test-NSReparsePoint $pidFile) {
        Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue
    }
    elseif (Test-Path -LiteralPath $pidFile -PathType Leaf) {
        try {
            $oldOwner = Read-NSWatchmanPidFile $pidFile
            $oldPid = $oldOwner.Pid
            $oldStart = $oldOwner.Start
            $handoffPid = [string]$env:NIGHTSHIFT_WATCH_HANDOFF_PID
            $handoff = [string]$env:NIGHTSHIFT_WATCH_HANDOFF -eq '1' -and $oldPid -eq $handoffPid
            if ($oldPid -ne [string]$PID -and -not $handoff -and (Test-NSWatchmanHolder $oldOwner)) {
                throw "watchman: already watching (pid $oldPid)"
            }
        }
        catch {
            if ($_.Exception.Message -match 'already watching') {
                throw
            }
        }
    }
    $null = Write-NSWatchmanPidFile -Path $pidFile -ProcessId ([string]$PID) `
        -Start (Get-NSProcessStart $PID) -Script $script:NSWatchmanScript -Version $script:NSWatchmanSelfVersion

    Write-NSLogLine "watchman ($HostName, Windows) armed - every ${IntervalMinutes}m"
    $script:WatchStart = Get-NSUnixTime
    [IO.File]::WriteAllText($tick, '', $utf8)
    Set-NSTranscriptBaseline

    $sleepOverrideSeconds = $null
    if (-not [string]::IsNullOrEmpty([string]$env:NIGHTSHIFT_WATCH_SLEEP)) {
        if ([string]$env:NIGHTSHIFT_WATCH_SLEEP -notmatch '^[0-9]+$') {
            throw 'watchman: NIGHTSHIFT_WATCH_SLEEP must be whole seconds'
        }
        $sleepOverrideSeconds = [int]$env:NIGHTSHIFT_WATCH_SLEEP
    }

    $wake = 0
    $previousStandby = ''
    $armedMarker = Get-NSLayoutPath $ns 'armed'
    $immediateWake = [string]$env:NIGHTSHIFT_WATCH_IMMEDIATE -eq '1'
    if ($immediateWake) { Remove-Item Env:NIGHTSHIFT_WATCH_IMMEDIATE -ErrorAction SilentlyContinue }
    # Doubles on an exhausted ladder with API evidence, capped at 60m; resets to
    # IntervalMinutes on any live pulse or successful revival.
    $currentIntervalMinutes = $IntervalMinutes
    while ($true) {
        if ($immediateWake) {
            $immediateWake = $false
        }
        else {
            $sleepSeconds = if ($null -ne $sleepOverrideSeconds) { $sleepOverrideSeconds } else { $currentIntervalMinutes * 60 }
            Start-Sleep -Seconds $sleepSeconds
        }
        $wake++

        # Before anything else: a disarmed site or a replaced watchman stands down without
        # touching any other state.
        if (-not (Test-Path -LiteralPath $armedMarker -PathType Leaf)) {
            Write-NSReason $ns 'owner-disarm'
            Write-NSLogLine "watchman: the armed marker is gone $([char]0x2014) standing down"
            exit 0
        }
        $claim = Read-NSWatchmanPidFile $pidFile
        if ($claim.Pid -ne [string]$PID) {
            if ([string]::IsNullOrEmpty($claim.Pid)) {
                Write-NSLogLine "watchman: the watchman pidfile is gone $([char]0x2014) standing down"
            }
            else {
                Write-NSLogLine "watchman: another watchman owns this site $([char]0x2014) standing down"
            }
            exit 0
        }

        # A worker the clock-out gate let go because nothing it could do moved the shift would only
        # meet the same refusal again; Start clears the record. A turn that ended at a usage limit
        # is not that worker: the hold is dropped and this wake goes on. Mirrors stand_down_blocked_worker.
        if (Test-NSWorkerRevivalHeld $ns) {
            if (Test-NSWatchLimitTurn) {
                Clear-NSWorkerRevivalHold $ns
            }
            else {
                $null = Write-NSReason $ns 'stand-down' 'the last worker ended blocked'
                Write-NSLogLine "watchman: the last worker ended blocked and parked why $([char]0x2014) not reviving until Start is run again"
                exit 0
            }
        }
        if (-not $script:NSWatchStopClocksOut -and (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'stop') -PathType Leaf)) {
            Write-NSReason $ns 'owner-stop'
            Write-NSLogLine 'watchman: stop-work order - standing down'
            exit 0
        }
        if (Test-NSRealEnded) {
            Write-NSReason $ns 'completed'
            exit 0
        }
        if (-not (Test-Path -LiteralPath $punch -PathType Leaf)) {
            Write-NSReason $ns 'stand-down' 'punch list missing'
            exit 0
        }

        $sessionHost = Get-NSShiftHost $ns
        if ($sessionHost -ne $HostName) {
            Write-NSReason $ns 'wrong-host' $sessionHost
            Write-NSLogLine "watchman: shift belongs to $sessionHost - standing down"
            exit 0
        }

        $install = Get-NSWatchmanInstallPlan -NightshiftDir $ns -HostName $HostName -ScriptPath $script:NSWatchmanScript -SelfVersion $script:NSWatchmanSelfVersion -RuntimeKind windows
        if ($install.Action -eq 'reexec') {
            Write-NSLogLine $install.Message
            $script:NSWatchmanHandoff = $true
            $env:NIGHTSHIFT_WATCH_HANDOFF = '1'
            $env:NIGHTSHIFT_WATCH_HANDOFF_PID = [string]$PID
            $env:NIGHTSHIFT_WATCH_IMMEDIATE = '1'
            $arguments = New-Object Collections.Generic.List[string]
            foreach ($argument in @(
                    '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $install.Target,
                    '-Project', $workspace, '-HostName', $HostName,
                    '-IntervalMinutes', [string]$IntervalMinutes, '-MaxWakes', [string]$MaxWakes
                )) { $arguments.Add([string]$argument) }
            if (-not [string]::IsNullOrEmpty($Agent)) {
                $arguments.Add('-Agent')
                $arguments.Add($Agent)
            }
            $argumentLine = (($arguments | ForEach-Object { Quote-NSWindowsArgument $_ }) -join ' ')
            $child = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList $argumentLine -WorkingDirectory $workspace -WindowStyle Hidden -PassThru
            $deadline = [DateTime]::UtcNow.AddSeconds(8)
            do {
                Start-Sleep -Milliseconds 100
                try {
                    $owner = @([IO.File]::ReadAllLines($pidFile))
                    if ($owner.Count -gt 0 -and [string]$owner[0] -eq [string]$child.Id) { break }
                }
                # The pid file is being rewritten; keep waiting, as this loop already does.
                catch { continue }
            } while ([DateTime]::UtcNow -lt $deadline)
            exit 0
        }
        if ($install.Action -eq 'pending') {
            Write-NSReason $ns 'install-pending' $install.Reason
            Write-NSLogLine ($install.Message + ' - checking once more on the next wake')
            Update-NSWatchHooksGrowth
            if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) { exit 0 }
            continue
        }
        if ($install.Action -eq 'stand-down') {
            $code = if ($install.Reason -eq 'hooks-unusable') { 'install-mismatch' } else { 'install-removed' }
            Write-NSReason $ns $code $install.Reason
            $cmd = Get-NSWatchmanStartCommand $HostName $workspace ''
            Write-NSLogLine ($install.Message + ' - standing down. Run ' + $cmd)
            Add-NSWatchmanNotice $ns ($install.Message + '. Run ' + $cmd)
            exit 0
        }

        # An unrecorded or unsupported scope cannot change until the owner edits recovery.launchScope.
        # Say so once, then wake without spawning a revival or a clock-out.
        if ([string]::IsNullOrEmpty($Agent)) {
            $hold = Invoke-NSWatchmanRecoveryHold -Workspace $workspace -NightshiftDir $ns -HostName $HostName
            if ($hold -clike 'unavailable:*') {
                Write-NSLogLine ('watchman: ' + (Get-NSRecoveryRefusal $hold) + '. Recovery cannot restore this configured scope.')
                Write-NSLogLine ('watchman: the work is untouched. ' + (Get-NSRecoveryRepair $workspace $hold))
                Write-NSLogLine 'watchman: unattended revival and clock-out stay refused until recovery.launchScope changes'
            }
            if ($hold -cne 'clear') {
                Update-NSWatchHooksGrowth
                if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) { exit 0 }
                continue
            }
        }

        $counts = Get-NSBoxCounts $punch
        $stopPresent = (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'stop') -PathType Leaf)
        $evidenceBlocks = $false
        if ($counts.Open -eq 0) {
            try { $evidenceBlocks = -not [string]::IsNullOrEmpty([string](Get-NSEvidenceHold $workspace $punch)) } catch { $evidenceBlocks = $false }
        }
        $boxesDone = ($counts.Open -eq 0) -and (-not $evidenceBlocks)
        $clockWhy = if ($stopPresent -and $script:NSWatchStopClocksOut) { 'stop' }
            elseif ($boxesDone) { 'ticked' }
            elseif (Test-NSDeadlinePassed) { 'deadline' }
            else { '' }
        # A clock-out the host's agent runs would spend its one attempt on a usage limit that has not
        # reset: it waits for the reset, then clocks out. A session still working after its last tick
        # is left to finish: a second agent beside it would work the same files.
        $clockVerdict = $(if ($clockWhy.Length -gt 0 -and -not $script:NSWatchStopClocksOut) { Get-NSSiteVerdict } else { '' })
        if ($clockVerdict -eq 'alive') {
            if (-not $script:NSClockWaitSaid) { Write-NSLogLine 'watchman: clock-out waits - session still working' }
            $script:NSClockWaitSaid = $true
            Update-NSWatchHooksGrowth
            [IO.File]::WriteAllText($tick, '', $utf8)
            if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) { exit 7 }
            continue
        }
        if ($clockVerdict -eq 'usage-limit') {
            if ($previousStandby -ne 'usage-limit') {
                Write-NSLogLine 'watchman: the session stopped on a usage limit that has not reset - the clock-out waits for the reset'
            }
            $previousStandby = 'usage-limit'
            Update-NSWatchHooksGrowth
            [IO.File]::WriteAllText($tick, '', $utf8)
            if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) { exit 7 }
            continue
        }
        if ($clockWhy.Length -gt 0) {
            $clock = Invoke-NSWatchClockOut $clockWhy
            if ($clock -eq 'released') {
                Write-NSReason $ns $(if ($clockWhy -eq 'stop') { 'owner-stop' } elseif ($clockWhy -eq 'ticked') { 'completed' } else { 'deadline' })
                exit 0
            }
            if ($clock -eq 'wait') {
                Update-NSWatchHooksGrowth
                if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) { exit 0 }
                continue
            }
            if ($clock -ne 'notdue') {
                Write-NSReason $ns 'clock-out-failed'
                exit 0
            }
        }

        if (Test-NSRealSessionEnd) {
            Write-NSReason $ns 'clean-session-end'
            Write-NSLogLine 'watchman: clean session end - the owner closed it; standing down'
            exit 0
        }

        $verdict = Get-NSSiteVerdict
        if ((Test-NSWatchLimitStop $verdict) -and (Test-NSUsageLimitRevivalOff)) {
            Write-NSReason $ns 'usage-limit' 'revival after a usage limit is off'
            if ($previousStandby -ne 'usage-limit') {
                $null = Write-NSUsagePause $ns 'usage limit'
                Write-NSLogLine 'watchman: the session stopped on a usage limit and revival after a usage limit is off (watchAfterUsageLimit) - standing by for the owner'
            }
            $verdict = 'usage-limit'
        }
        if ($verdict -eq 'alive') { Clear-NSCoordinatorStall $ns }
        $coord = Invoke-NSCoordinatorDecide -NightshiftDir $ns -Workspace $workspace -Verdict $verdict -Record (Get-NSTranscript)
        if ($coord.Action -eq 'switch') {
            if (Complete-NSCoordinatorMove $coord) { exit 0 }
        }
        elseif ($coord.Action -eq 'hold') {
            if (-not [string]::IsNullOrEmpty($coord.Notice) -and $previousStandby -ne 'coordinator-hold') {
                Write-NSLogLine ('watchman: ' + $coord.Notice)
            }
            $previousStandby = 'coordinator-hold'
            Update-NSWatchHooksGrowth
            Set-NSTranscriptBaseline
            [IO.File]::WriteAllText($tick, '', $utf8)
            if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) { exit 7 }
            continue
        }
        # A usage limit that resets further ahead than watchLimitMaxWaitHours is not waited out: the
        # watchman stands by for the owner and does not revive this limit, even once its reset comes
        # closer. Activity in the session ends that hold.
        if ($verdict -eq 'alive') {
            $script:LimitFarReset = [long]0
        }
        elseif ($verdict -in @('wait', 'auto-continue', 'idle', 'limited')) {
            if ($script:LimitFarReset -le 0) {
                $farReset = [long](Get-NSCoordinatorLimitReset $HostName (Get-NSTranscript))
                if (Test-NSLimitResetTooFar -Workspace $workspace -Reset $farReset) { $script:LimitFarReset = $farReset }
            }
            if ($script:LimitFarReset -gt 0) { $verdict = 'limit-far' }
        }
        if ($verdict -in @('alive', 'esc', 'tabs')) {
            Clear-NSIdleWatch $ns
        }
        if ($verdict -eq 'silent') {
            $pulseStale = Test-NSPulseStale $ns $IntervalMinutes $script:WatchStart
            $take = Invoke-NSIdleTake -NightshiftDir $ns -Workspace $workspace -TranscriptPath (Get-NSTranscript) -PulseStale ([bool]$pulseStale) -HostName $HostName
            switch ($take) {
                'revive' { $verdict = 'dead' }
                'unavailable' { $verdict = 'unavailable' }
                'stuck' { $verdict = 'stuck' }
                'hold' { $verdict = 'silent' }
            }
        }
        if ($verdict -eq 'alive') {
            $previousStandby = ''
            $currentIntervalMinutes = $IntervalMinutes
        }
        elseif ($verdict -eq 'esc') {
            Write-NSReason $ns 'esc-standby'
            if ($previousStandby -ne 'esc') {
                $null = Write-NSUsagePause $ns 'owner pressed Esc'
                Write-NSLogLine 'watchman: owner pressed Esc - standing by, not resuming'
            }
            $previousStandby = 'esc'
        }
        elseif ($verdict -eq 'usage-limit') {
            $previousStandby = 'usage-limit'
        }
        elseif ($verdict -eq 'limit-far') {
            Write-NSReason $ns 'usage-limit' ([string]$script:LimitFarReset)
            if ($previousStandby -ne 'limit-far') {
                $null = Write-NSUsagePause $ns 'usage limit'
                Write-NSLogLine ('watchman: the usage limit resets {0}, more than {1}h away (watchLimitMaxWaitHours) - not reviving; standing by for the owner' -f (Get-NSLocalTime ([string]$script:LimitFarReset)), (Get-NSLimitMaxWaitHours $workspace))
            }
            $previousStandby = 'limit-far'
        }
        elseif ($verdict -eq 'auto-continue') {
            Write-NSReason $ns 'idle-after-limit' 'Claude Code is waiting for the usage limit to reset'
            if ($previousStandby -ne 'auto-continue') {
                Write-NSLogLine 'watchman: idle-after-limit - Claude Code is waiting for the usage limit to reset; standing by'
            }
            $previousStandby = 'auto-continue'
        }
        elseif ($verdict -eq 'silent' -or $verdict -eq 'tabs') {
            Write-NSReason $ns 'silent-standby' $verdict
            if ($previousStandby -ne $verdict) {
                Write-NSLogLine "watchman: live $HostName process evidence - standing by"
            }
            $previousStandby = $verdict
        }
        elseif ($verdict -eq 'stuck') {
            Write-NSReason $ns 'idle-stuck' 'two recoveries failed'
            if ($previousStandby -ne 'stuck') {
                Write-NSLogLine 'watchman: idle recovery failed twice - not reviving again'
            }
            $previousStandby = 'stuck'
        }
        elseif ($verdict -eq 'unavailable') {
            Write-NSReason $ns 'process-evidence-unavailable'
            if ($previousStandby -ne 'unavailable') {
                Write-NSLogLine 'watchman: process evidence unavailable - standing down, not reviving'
            }
            $previousStandby = 'unavailable'
        }
        else {
            $previousStandby = ''
            if (Test-NSWatchHold) {
                Update-NSWatchHooksGrowth
                Set-NSTranscriptBaseline
                [IO.File]::WriteAllText($tick, '', $utf8)
                if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) {
                    exit 7
                }
                continue
            }
            $sessionId = Get-NSSessionValue 'SessionId'
            if ([string]::IsNullOrEmpty($Agent) -and (Test-NSWatchStandsDown $sessionId)) {
                exit 0
            }
            if ($verdict -eq 'wedge') {
                Write-NSLogLine 'watchman: probable API wedge - reviving the recorded conversation'
            }
            if ($verdict -eq 'limited') {
                Write-NSLogLine "watchman: the session's turn ended at a usage limit and nothing continued it - reviving its conversation"
            }
            if ($verdict -eq 'idle') {
                Write-NSLogLine 'watchman: idle-after-limit - the conversation''s turn ended at a usage limit and nothing continued it - reviving'
            }

            if (Test-NSIdleRevivalBlocked $ns) {
                Write-NSReason $ns 'idle-stuck' 'two recoveries failed'
                Update-NSWatchHooksGrowth
                if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) { exit 0 }
                continue
            }

            $totalAttempts = $retryValues.Count + 1
            $revived = $false
            $aborted = ''
            $limitHeld = $false
            for ($attempt = 1; $attempt -le $totalAttempts; $attempt++) {
                if ($attempt -gt 1) {
                    $gap = $retryValues[$attempt - 2]
                    if ($gap -gt 0) {
                        Start-Sleep -Seconds $gap
                    }
                }
                # The marker is the shift: gone mid-ladder means nothing is left to revive.
                if (-not (Test-Path -LiteralPath $armedMarker -PathType Leaf)) {
                    Write-NSReason $ns 'owner-disarm'
                    Write-NSLogLine "watchman: the armed marker is gone $([char]0x2014) standing down"
                    exit 0
                }
                if ($attempt -gt 1) {
                    $aborted = Get-NSHoldReason
                    if (-not [string]::IsNullOrEmpty($aborted)) {
                        Write-NSLogLine "watchman: $aborted during retries - holding the remaining attempts"
                        break
                    }
                }
                if ($verdict -eq 'idle') {
                    Write-NSLogLine "watchman: idle-after-limit - resume attempt $attempt"
                }
                else {
                    Write-NSLogLine "watchman: site dead quiet with open boxes - resume attempt $attempt"
                }
                if (Start-NSAgent $attempt $totalAttempts) {
                    $revived = $true
                    Clear-NSCoordinatorStall $ns
                    break
                }
                if ($script:MintHeld) {
                    $aborted = 'session activity'
                    break
                }
                # A usage-limit verdict that is still at the limit has not moved, so the rest of this
                # wake's ladder would meet it again. A wedge keeps climbing: an unknown Codex reset
                # is a wedge, and that ladder is its retry.
                if (($verdict -eq 'idle' -or $verdict -eq 'limited') -and (Test-NSWatchLimitTurn)) {
                    $limitHeld = $true
                    break
                }
                $refused = Register-NSCoordinatorRefusal $ns $workspace
                if ($refused.Action -eq 'switch') {
                    if (Complete-NSCoordinatorMove $refused) { exit 0 }
                }
                Set-NSTranscriptBaseline
            }
            if ($revived) {
                $null = Update-NSIdleAfterRevival -NightshiftDir $ns -Result 'revived'
                $currentIntervalMinutes = $IntervalMinutes
                if ($totalAttempts -gt 1 -and $attempt -ge $totalAttempts) {
                    Write-NSReason $ns 'fresh-fallback'
                }
                elseif ([string]::IsNullOrEmpty($sessionId)) {
                    Write-NSReason $ns 'fresh-fallback'
                }
                elseif ($verdict -eq 'idle') {
                    Write-NSReason $ns 'idle-after-limit'
                }
                else {
                    Write-NSReason $ns 'revived'
                }
                $downNotified = $false
                $stamp = Get-NSLocalNow -Seconds
                # A wedge is a live session stopped at an errored prompt, not a dead one.
                $how = if ($verdict -eq 'wedge') { 'stopped at an errored prompt' } elseif ($verdict -eq 'limited' -or $verdict -eq 'idle') { 'stopped at a usage limit' } else { 'died' }
                $notice = [string](Get-NSWatchRevivedNotice -How $how -Stamp $stamp -SessionId $sessionId)
                if ($notice.Length -eq 0) {
                    $notice = "- [notice] $stamp - the shift session $how and the watchman revived it (details in shift-log.md)."
                }
                try { Add-NSParkingBullet $ns $notice } catch { }
                $resumeCommand = [string](Get-NSWatchResumeCommand $sessionId)
                if ($resumeCommand.Length -gt 0) {
                    Write-NSLogLine "watchman: revival returned - the night is one thread: $resumeCommand"
                }
                else {
                    Write-NSLogLine 'watchman: revival returned - the night continues'
                }
            }
            elseif ([string]::IsNullOrEmpty($aborted)) {
                $idleAfter = Update-NSIdleAfterRevival -NightshiftDir $ns -Result 'failed'
                if ($idleAfter -ne 'stuck') {
                    if ($limitHeld -or $verdict -eq 'idle') {
                        Write-NSReason $ns 'idle-after-limit' 'revival failed; knocking again'
                    }
                    else {
                        Write-NSReason $ns 'exhausted-retry'
                    }
                }
                # The child's own last line, when this host kept its output. No guess that the API is down.
                $childLine = [string](Get-NSWatchmanChildLastLine $ns)
                $childNote = ''
                if ($childLine.Length -gt 0) { $childNote = ' (' + $childLine + ')' }
                $statePrefix = $(if ($verdict -eq 'idle') { 'idle-after-limit - ' } else { '' })
                if ($limitHeld) {
                    Write-NSLogLine 'watchman: the revival met the usage limit again - waiting for the reset, then trying again'
                }
                elseif (Test-NSApiFailureEvidence) {
                    $currentIntervalMinutes = [Math]::Min($currentIntervalMinutes * 2, 60)
                    $null = Write-NSUsagePause $ns 'usage limit'
                    Write-NSLogLine "watchman: ${statePrefix}all $totalAttempts attempts failed$childNote $([char]0x2014) backing off, knocking again in ${currentIntervalMinutes}m"
                }
                else {
                    Write-NSLogLine "watchman: ${statePrefix}all $totalAttempts attempts failed$childNote - retrying next wake"
                }
                # A failed ladder must not leave the origin fenced: hand the lease back so the
                # next hook call in the recorded conversation is allowed without waiting on the
                # hardhat backstop.
                $null = Restore-NSLeaseInteractive $ns
                if (-not $limitHeld -and -not [string]::IsNullOrEmpty($notify) -and -not $downNotified) {
                    $downNotified = $true
                    $summary = 'nightshift: the shift session is down and revival failed - it needs you'
                    $resumeCommand = [string](Get-NSWatchResumeCommand $sessionId)
                    if ($resumeCommand.Length -gt 0) {
                        $summary = "$summary : $resumeCommand"
                    }
                    $oldSummary = $env:NIGHTSHIFT_SUMMARY
                    try {
                        $env:NIGHTSHIFT_SUMMARY = $summary
                        $null = & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -Command $notify 2>$null
                        if ($LASTEXITCODE -ne 0) { Write-NSLogLine "watchman: notifyCommand exited $LASTEXITCODE" }
                    }
                    catch {
                        Write-NSLogLine ('watchman: notifyCommand failed: ' + $_.Exception.Message)
                    }
                    finally {
                        $env:NIGHTSHIFT_SUMMARY = $oldSummary
                    }
                }
            }
        }

        Update-NSWatchHooksGrowth
        Set-NSTranscriptBaseline
        [IO.File]::WriteAllText($tick, '', $utf8)
        if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) {
            exit 7
        }
    }
}
finally {
    try {
        if (-not $script:NSWatchmanHandoff -and (Test-Path -LiteralPath $pidFile -PathType Leaf)) {
            $ownerPid = ([IO.File]::ReadAllLines($pidFile) | Select-Object -First 1)
            if ($ownerPid -eq [string]$PID) {
                Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue
            }
        }
    }
    finally {
        Exit-NSMutex $watchmanMutex
    }
}
