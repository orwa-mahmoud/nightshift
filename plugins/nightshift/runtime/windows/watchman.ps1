param(
    [string]$Project = [Environment]::CurrentDirectory,
    [Parameter(Mandatory = $true)]
    [ValidateSet('claude', 'codex', 'cursor')]
    [string]$HostName,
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
if (-not (Test-NSCopyServesHost $pluginRoot $HostName)) { exit 0 }
$script:NSWatchmanHandoff = $false
$script:NSCursorModelSaid = $false
$script:NSCursorLaunchSaid = $false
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
    elseif ($HostName -eq 'claude') {
        $directory = Get-NSClaudeProjectDir -Project $workspace
    }
    else {
        return ''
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

function Get-NSLastConversationLine {
    $transcript = Get-NSTranscript
    if ([string]::IsNullOrEmpty($transcript)) {
        return ''
    }
    try {
        $lines = @(Get-Content -LiteralPath $transcript -Tail 25 -ErrorAction Stop)
    }
    catch {
        return ''
    }
    $last = ''
    foreach ($line in $lines) {
        if ($line -match '[^\\]"type"\s*:\s*"(user|assistant)"') {
            $last = $line
        }
    }
    return $last
}

function Test-NSOwnerPaused {
    if ($HostName -ne 'claude') {
        return $false
    }
    return (Get-NSLastConversationLine) -match 'Request interrupted by user'
}

function Test-NSErroredTail {
    if ($HostName -ne 'claude') {
        return $false
    }
    $transcript = Get-NSTranscript
    if ([string]::IsNullOrEmpty($transcript)) {
        return $false
    }
    try {
        $lines = @(Get-Content -LiteralPath $transcript -Tail 400 -ErrorAction Stop)
    }
    catch {
        return $false
    }
    $last = ''
    foreach ($line in $lines) {
        if ($line -match '[^\\]"type"\s*:\s*"(user|assistant)"') {
            $last = $line
        }
    }
    return $last -match '[^\\]"isApiErrorMessage"\s*:\s*true'
}

# Test-NSLimitEndedTail - the Claude conversation's turn ended at a usage limit (Claude Code's limit
# note, or its override of a Stop hook) and nothing has continued it. Mirrors limit_ended_tail.
function Test-NSLimitEndedTail {
    if ($HostName -ne 'claude') { return $false }
    return (Test-NSClaudeLimitTurn (Get-NSTranscript) 'ended')
}

# Test-NSUsageLimitRevivalOff - true when the owner set watchAfterUsageLimit to false.
function Test-NSUsageLimitRevivalOff {
    return ([string](Get-NSRule $workspace 'watchAfterUsageLimit' ([string]$env:NIGHTSHIFT_WATCH_AFTER_USAGE_LIMIT))) -eq 'false'
}

# Test-NSUsageLimitedTail - the errored Claude tail names a usage limit, not a transient failure.
function Test-NSUsageLimitedTail {
    $transcript = Get-NSTranscript
    if ([string]::IsNullOrEmpty($transcript)) { return $false }
    try { $lines = @(Get-Content -LiteralPath $transcript -Tail 400 -ErrorAction Stop) } catch { return $false }
    $last = ''
    foreach ($line in $lines) {
        if ($line -match '[^\\]"isApiErrorMessage"\s*:\s*true') { $last = $line }
    }
    return $last -match '(?i)usage[ _-]?limit'
}

# Host-general evidence for the watchman's own backoff, distinct from Test-NSErroredTail
# (which only reads Claude's structured transcript field). Looks for the same signal words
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

function Get-NSRegistryState {
    if ($HostName -ne 'claude') {
        return 'Unavailable'
    }
    $sessionId = Get-NSSessionValue 'SessionId'
    if ([string]::IsNullOrEmpty($sessionId)) {
        return 'Unavailable'
    }
    try {
        $output = & claude agents --json 2>$null | Out-String
        if ($LASTEXITCODE -ne 0 -or $output.TrimStart()[0] -ne '[') {
            return 'Unavailable'
        }
        if ($output.Contains('"' + $sessionId + '"')) {
            return 'Present'
        }
        return 'Absent'
    }
    catch {
        return 'Unavailable'
    }
}

function Get-NSCursorWorkerId {
    $path = Get-NSLayoutPath $ns 'worker'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) {
        return ''
    }
    try {
        $id = ([IO.File]::ReadAllLines($path) | Select-Object -First 1)
        if ([string]::IsNullOrWhiteSpace($id)) { return '' }
        return $id.Trim()
    }
    catch {
        return ''
    }
}

function Write-NSCursorWorkerId {
    param([Parameter(Mandatory = $true)][string]$WorkerId)
    if ($WorkerId -match '[\r\n/\\]') {
        return $false
    }
    $path = Get-NSLayoutPath $ns 'worker'
    try {
        return Write-NSAtomicLines -Path $path -Lines @($WorkerId) -Private
    }
    catch {
        return $false
    }
}

# The CLI worker id a revival resumes, without recording it: .shift-worker is written only when a
# revival launches under the id.
function Resolve-NSCursorWorkerId {
    $existing = Get-NSCursorWorkerId
    if (-not [string]::IsNullOrEmpty($existing)) {
        return $existing
    }
    if (Test-NSMintFailed) {
        return ''
    }
    $transcript = Get-NSSessionValue 'Transcript'
    $origin = Get-NSSessionValue 'SessionId'
    if ($transcript -match '[/\\]\.cursor[/\\]chats([/\\]|$)' -and -not [string]::IsNullOrEmpty($origin)) {
        return $origin
    }
    if (-not [string]::IsNullOrEmpty($Agent)) {
        if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_CURSOR_TEST_WORKER)) {
            return $env:NIGHTSHIFT_CURSOR_TEST_WORKER
        }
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

# An id this wake recorded for a revival that never launched goes again, so the origin tab is not
# pointed at an empty chat. An id an earlier revival ran under stays.
function Remove-NSFreshCursorWorker {
    param([Parameter(Mandatory = $true)][string]$WorkerId)
    if ((Get-NSCursorWorkerId) -ne $WorkerId) {
        return
    }
    Remove-Item -LiteralPath (Get-NSLayoutPath $ns 'worker') -Force -ErrorAction SilentlyContinue
}

function Get-NSHostProcessState {
    if ($HostName -eq 'cursor') {
        return 'Absent'
    }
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

function Test-NSMintFailed {
    $path = Get-NSLayoutPath $ns 'mint-failed'
    return ((Test-Path -LiteralPath $path -PathType Leaf) -and -not (Test-NSReparsePoint $path))
}

function Write-NSMintFailed {
    $path = Get-NSLayoutPath $ns 'mint-failed'
    if (Test-NSReparsePoint $path) {
        Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
    }
    $line = '{0}{1}' -f (Get-NSUnixTime), [Environment]::NewLine
    [IO.File]::WriteAllText($path, $line, $utf8)
}

function Get-NSSiteVerdict {
    if (Test-NSOwnerPaused) {
        return 'esc'
    }
    if (Test-NSTranscriptPulse) {
        return 'alive'
    }
    $pulseFresh = Test-NSPulseFresh $ns $IntervalMinutes
    if ($pulseFresh -and $HostName -ne 'codex') {
        return 'alive'
    }

    if ($HostName -eq 'cursor') {
        $session = Read-NSSession $ns
        $processState = 'Absent'
        if ($null -ne $session -and -not [string]::IsNullOrEmpty($session.ProcessId)) {
            $processState = Test-NSRecordedProcess $session.ProcessId $session.Start
            if ($processState -eq 'Alive') {
                return 'silent'
            }
        }
        if (Test-NSLeasePidLive $ns) {
            return 'silent'
        }
        if (-not (Test-NSPulseStale $ns $IntervalMinutes $script:WatchStart)) {
            return 'silent'
        }
        if ($processState -eq 'Unavailable') {
            return 'unavailable'
        }
        return 'dead'
    }

    if ($HostName -eq 'codex') {
        $session = Read-NSSession $ns
        # A turn that ended on an API error is a wedge whatever the process evidence says, until the
        # rollout moves again. The gap is recorded once, from the moment the turn failed; a usage
        # limit takes precedence over a pulse left by the failed turn.
        $rollout = Get-NSTranscript
        $turnError = Get-NSCodexTurnError $rollout
        if ($pulseFresh -and $turnError -cne 'usage_limit_exceeded') { return 'alive' }
        if (-not [string]::IsNullOrEmpty($turnError) -and -not (Test-NSTranscriptPulse)) {
            $failedAt = Get-NSCodexTurnErrorAt $rollout
            $resetAt = if ($turnError -ceq 'usage_limit_exceeded') { Get-NSCodexLimitReset $rollout } else { 0 }
            if ($failedAt -ne $script:WedgeSeen) {
                $script:WedgeSeen = $failedAt
                $null = Write-NSUsagePause $ns "the session stopped on an API error ($turnError)" $failedAt
                Write-NSLogLine "watchman: the last turn ended on an API error ($turnError) - the session is wedged, not working"
                if ($turnError -ceq 'usage_limit_exceeded' -and $resetAt -eq 0) {
                    Write-NSLogLine 'watchman: Codex usage limit reset time is unknown'
                }
            }
            if ($turnError -ceq 'usage_limit_exceeded' -and ((Test-NSUsageLimitRevivalOff) -or $resetAt -gt (Get-NSUnixTime))) {
                $detail = if ($resetAt -gt 0) { [string]$resetAt } else { 'reset time unknown' }
                Write-NSReason $ns 'usage-limit' $detail
                return 'usage-limit'
            }
            Write-NSReason $ns 'api-error' $turnError
            return 'wedge'
        }
        $processState = 'Absent'
        if ($null -ne $session -and -not [string]::IsNullOrEmpty($session.ProcessId)) {
            $processState = Test-NSRecordedProcess $session.ProcessId $session.Start
            if ($processState -eq 'Alive') {
                return 'silent'
            }
        }
        if (-not (Test-NSPulseStale $ns $IntervalMinutes $script:WatchStart)) {
            return 'silent'
        }
        if ($processState -eq 'Unavailable') {
            return 'unavailable'
        }
        $hostProcesses = Get-NSHostProcessState
        if ($hostProcesses -eq 'Present') {
            return 'tabs'
        }
        if ($hostProcesses -eq 'Unavailable') {
            return 'unavailable'
        }
        return 'dead'
    }

    $session = Read-NSSession $ns
    if ($null -ne $session -and -not [string]::IsNullOrEmpty($session.ProcessId)) {
        $processState = Test-NSRecordedProcess $session.ProcessId $session.Start
        if ($processState -eq 'Alive') {
            if (Test-NSErroredTail) {
                return 'wedge'
            }
            if (Test-NSLimitEndedTail) {
                return 'limited'
            }
            return 'silent'
        }
        $registry = Get-NSRegistryState
        if ($registry -eq 'Present') {
            if (Test-NSErroredTail) {
                return 'wedge'
            }
            if (Test-NSLimitEndedTail) {
                return 'limited'
            }
            return 'silent'
        }
        if ($processState -eq 'Dead' -or $registry -eq 'Absent') {
            return 'dead'
        }
        return 'unavailable'
    }

    if ($null -ne $session -and $HostName -eq 'claude') {
        $registry = Get-NSRegistryState
        if ($registry -eq 'Present') {
            if (Test-NSErroredTail) {
                return 'wedge'
            }
            if (Test-NSLimitEndedTail) {
                return 'limited'
            }
            return 'silent'
        }
        if ($registry -eq 'Absent') {
            return 'dead'
        }
    }

    if (Test-NSErroredTail) {
        return 'wedge'
    }
    $hostProcesses = Get-NSHostProcessState
    if ($hostProcesses -eq 'Present') {
        return 'tabs'
    }
    if ($hostProcesses -eq 'Unavailable') {
        return 'unavailable'
    }
    return 'dead'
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
    if ($open -le 0 -or $open -ge $OpenBefore) {
        return $false
    }
    # The worker's own lease, or the one it handed back when it exited: either way no live process
    # took the site back.
    $lease = Read-NSLease $ns
    if ($null -eq $lease -or ([string]::IsNullOrEmpty($lease.Nonce) -and -not [string]::IsNullOrEmpty($lease.ProcessId))) {
        return $false
    }
    return -not (Test-NSLeasePidLive $ns)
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
    $sessionId = Get-NSSessionValue 'SessionId'
    $hadCursorWorker = $false
    $freshCursorWorker = $false
    if ($HostName -eq 'cursor') {
        $hadCursorWorker = -not [string]::IsNullOrEmpty((Get-NSCursorWorkerId))
        $workerId = Resolve-NSCursorWorkerId
        if ([string]::IsNullOrEmpty($workerId)) {
            Write-NSLogLine 'watchman: could not mint a CLI worker - not passing the IDE conversation to agent --resume'
            return $false
        }
        $sessionId = $workerId
        $freshCursorWorker = -not $hadCursorWorker
        # Minting has no deadline of its own, and the tab it replaces can come back meanwhile.
        if ($freshCursorWorker -and (Get-NSSiteVerdict) -ne 'dead') {
            Write-NSLogLine 'watchman: session activity while the CLI worker was minted - not reviving'
            $script:MintHeld = $true
            return $false
        }
    }
    $null = Confirm-NSWorkTargetLink $workspace
    $openBefore = [int](Get-NSBoxCounts $punch).Open
    $fresh = $Attempt -ge $TotalAttempts -and $TotalAttempts -gt 1
    Write-NSLogLine ('watchman: reviving under launch scope ' + $launchScope)
    $prompt = if ($fresh) { $freshPrompt } else { $revivalPrompt }
    if ($HostName -eq 'cursor' -and -not $hadCursorWorker) {
        $prompt = $freshPrompt
    }
    if ($freshCursorWorker -and -not (Write-NSCursorWorkerId $sessionId)) {
        return $false
    }
    $lease = Takeover-NSLease $ns $sessionId $HostName
    if ($null -eq $lease) {
        Write-NSLogLine 'watchman: process lease transfer failed - not spawning beside an unfenced session'
        if ($freshCursorWorker) { Remove-NSFreshCursorWorker $sessionId }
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
    elseif ($HostName -eq 'cursor') {
        $commandName = 'agent'
        $commandArguments.Add("--resume=$sessionId")
        $commandArguments.Add('-p')
        $commandArguments.Add('--workspace')
        $commandArguments.Add($workspace)
        $cursorLaunch = Get-NSCursorLaunch $ns
        if (-not $script:NSCursorLaunchSaid) {
            $launchNote = Get-NSCursorLaunchDefaultNote $ns
            if (-not [string]::IsNullOrEmpty($launchNote)) {
                $script:NSCursorLaunchSaid = $true
                Write-NSLogLine $launchNote
            }
        }
        if ($cursorLaunch.ModelKnown -and -not [string]::IsNullOrEmpty($cursorLaunch.Model) -and -not $script:NSCursorModelSaid -and (Test-NSCursorModelMissing $cursorLaunch.Model)) {
            $script:NSCursorModelSaid = $true
            Write-NSLogLine ('watchman: recorded model ' + $cursorLaunch.Model + ' is not in the Cursor model list - not substituting another')
            Add-NSWatchmanNotice $ns ('the Cursor model ' + $cursorLaunch.Model + ' is not available; the revival still asks for it and does not switch models')
        }
        foreach ($extra in (Get-NSCursorLaunchArguments $ns)) { $commandArguments.Add([string]$extra) }
        $commandArguments.Add($prompt)
    }
    elseif ($HostName -eq 'claude') {
        $commandName = 'claude'
        $resume = $Attempt -eq 1 -and -not [string]::IsNullOrEmpty($sessionId)
        foreach ($argument in (Get-NSDefaultRevivalArguments -HostName claude -SessionId $sessionId -Resume $resume `
                    -Fresh $fresh -LaunchScope $launchScope -Workspace $workspace -Prompt $prompt)) {
            $commandArguments.Add($argument)
        }
    }
    else {
        $commandName = 'codex'
        $resume = $Attempt -eq 1 -and (Get-NSCodexIdentityKind $sessionId) -eq 'resumable'
        $codexPrompt = if ($resume) { $prompt } else { $freshPrompt }
        foreach ($argument in (Get-NSDefaultRevivalArguments -HostName codex -SessionId $sessionId -Resume $resume `
                    -Fresh (-not $resume) -LaunchScope $launchScope -Workspace $workspace -Prompt $codexPrompt)) {
            $commandArguments.Add($argument)
        }
    }
    $fileName = 'powershell.exe'

    $oldProject = if ($HostName -eq 'claude') { $env:CLAUDE_PROJECT_DIR } elseif ($HostName -eq 'cursor') { $env:CURSOR_PROJECT_DIR } else { $env:CODEX_PROJECT_DIR }
    $oldRevival = $env:NIGHTSHIFT_REVIVAL
    $oldGeneration = $env:NIGHTSHIFT_LEASE_GENERATION
    $oldNonce = $env:NIGHTSHIFT_LEASE_NONCE
    $oldMark = $env:NIGHTSHIFT_WORKER_MARK
    try {
        if ($HostName -eq 'claude') {
            $env:CLAUDE_PROJECT_DIR = $workspace
        }
        elseif ($HostName -eq 'cursor') {
            $env:CURSOR_PROJECT_DIR = $workspace
        }
        else {
            $env:CODEX_PROJECT_DIR = $workspace
        }
        $env:NIGHTSHIFT_REVIVAL = '1'
        $env:NIGHTSHIFT_LEASE_GENERATION = [string]$lease.Generation
        $env:NIGHTSHIFT_LEASE_NONCE = $lease.Nonce
        $env:NIGHTSHIFT_WORKER_MARK = Get-NSWorkerProgressMark $ns $workspace
        $argumentLine = Get-NSAgentArgumentLine $commandName $commandArguments
        try {
            $process = Start-Process -FilePath $fileName -ArgumentList $argumentLine `
                -WorkingDirectory $workTarget -WindowStyle Hidden -PassThru -ErrorAction Stop
        }
        catch {
            Write-NSLogLine ('watchman: spawn failed: ' + $_.Exception.Message)
            if ($freshCursorWorker) { Remove-NSFreshCursorWorker $sessionId }
            return $false
        }
        $start = Get-NSProcessStart $process.Id
        $null = Attach-NSLeaseProcess $ns $HostName $lease.Nonce ([string]$lease.Generation) ([string]$process.Id) $start
        $process.WaitForExit()
        # A revival that finished cleanly leaves a lease that fences nobody: it goes back to the
        # recorded conversation. A failed attempt leaves it to the restore and the dead-holder reclaim.
        if ($process.ExitCode -eq 0) { $null = Invoke-NSLeaseHandBack $ns $HostName $lease.Nonce ([string]$lease.Generation) }
        if (-not (Test-NSWatchmanRevivalProved -NightshiftDir $ns -Sentinel '' -IntervalMinutes $IntervalMinutes -OpenBefore $openBefore)) {
            return $false
        }
        # A headless `agent -p` worker runs no stop hook, so the clock-out gate cannot hold it: it
        # exits when its turn ends, open boxes or not. A run that ticked a box earns the next one.
        if ($HostName -eq 'cursor') {
            $commandArguments[$commandArguments.Count - 1] = $revivalPrompt
            $argumentLine = Get-NSAgentArgumentLine $commandName $commandArguments
            while (Test-NSCursorRelaunchDue $openBefore) {
                $openBefore = [int](Get-NSBoxCounts $punch).Open
                if ([string]::IsNullOrEmpty($Agent)) {
                    $relaunchScope = Get-NSRecoveryEffectiveScope $workspace $HostName
                    if ($relaunchScope -clike 'unavailable:*') {
                        Write-NSLogLine ('watchman: ' + (Get-NSRecoveryRefusal $relaunchScope) + '. Recovery cannot restore this configured scope.')
                        Write-NSLogLine ('watchman: the work is untouched. ' + (Get-NSRecoveryRepair $workspace $relaunchScope))
                        Write-NSReason -NightshiftDir $ns -Code 'recovery-scope-unavailable'
                        break
                    }
                }
                Write-NSLogLine "watchman: CLI worker $sessionId exited with $openBefore open $([char]0x2014) relaunching it"
                $lease = Takeover-NSLease $ns $sessionId $HostName
                if ($null -eq $lease) {
                    Write-NSLogLine 'watchman: process lease transfer failed - not spawning beside an unfenced session'
                    break
                }
                $env:NIGHTSHIFT_LEASE_GENERATION = [string]$lease.Generation
                $env:NIGHTSHIFT_LEASE_NONCE = $lease.Nonce
                try {
                    $process = Start-Process -FilePath $fileName -ArgumentList $argumentLine `
                        -WorkingDirectory $workTarget -WindowStyle Hidden -PassThru -ErrorAction Stop
                }
                catch {
                    Write-NSLogLine ('watchman: spawn failed: ' + $_.Exception.Message)
                    break
                }
                $start = Get-NSProcessStart $process.Id
                $null = Attach-NSLeaseProcess $ns $HostName $lease.Nonce ([string]$lease.Generation) ([string]$process.Id) $start
                $process.WaitForExit()
                if ($process.ExitCode -eq 0) { $null = Invoke-NSLeaseHandBack $ns $HostName $lease.Nonce ([string]$lease.Generation) }
            }
        }
        return $true
    }
    finally {
        if ($HostName -eq 'claude') {
            $env:CLAUDE_PROJECT_DIR = $oldProject
        }
        elseif ($HostName -eq 'cursor') {
            $env:CURSOR_PROJECT_DIR = $oldProject
        }
        else {
            $env:CODEX_PROJECT_DIR = $oldProject
        }
        $env:NIGHTSHIFT_REVIVAL = $oldRevival
        $env:NIGHTSHIFT_LEASE_GENERATION = $oldGeneration
        $env:NIGHTSHIFT_LEASE_NONCE = $oldNonce
        $env:NIGHTSHIFT_WORKER_MARK = $oldMark
    }
}

function Get-NSHoldReason {
    if (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'stop') -PathType Leaf) {
        return 'stop-work order'
    }
    if (Test-NSWorkerRevivalHeld $ns) {
        return 'blocked worker'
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
    if ($verdict -eq 'silent' -or $verdict -eq 'limited') { return '' }
    if ($verdict -eq 'tabs') { return "a live $HostName process" }
    if ($verdict -eq 'unavailable') { return 'process evidence unavailable' }
    return ''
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
            if ($oldPid -ne [string]$PID -and -not $handoff -and (Test-NSRecordedProcess $oldPid $oldStart) -eq 'Alive') {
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
        # meet the same refusal again; Start clears the record. Mirrors stand_down_blocked_worker.
        if (Test-NSWorkerRevivalHeld $ns) {
            $null = Write-NSReason $ns 'stand-down' 'the last worker ended blocked'
            Write-NSLogLine "watchman: the last worker ended blocked and parked why $([char]0x2014) not reviving until Start is run again"
            exit 0
        }
        if ($HostName -ne 'cursor' -and (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'stop') -PathType Leaf)) {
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
        if ($HostName -eq 'cursor' -and ($stopPresent -or $boxesDone -or (Test-NSDeadlinePassed))) {
            $clock = Invoke-NSWatchmanDirectClockOut -Workspace $workspace -HostName cursor -IntervalMinutes $IntervalMinutes
            if ($clock.Released) {
                if ($stopPresent) { $code = 'owner-stop' }
                elseif ($boxesDone) { $code = 'completed' }
                else { $code = 'deadline' }
                Write-NSReason $ns $code
                exit 0
            }
            if ($clock.Waiting) {
                Write-NSLogLine $clock.Reason
                if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) { exit 0 }
                continue
            }
            if ($clock.Reason -ne 'not due') {
                Write-NSReason $ns 'clock-out-failed'
                exit 0
            }
        }
        if ($HostName -ne 'cursor' -and ($boxesDone -or (Test-NSDeadlinePassed))) {
            $label = if ($boxesDone) { 'every box is ticked' } else { 'quitting time passed' }
            Write-NSLogLine "watchman: $label but the shift never clocked out - spawning the clock-out (attempt 1/1)"
            $null = Start-NSAgent 1 2
            if (Test-NSRealEnded) {
                $null = Release-NSLease $ns
                Write-NSReason $ns $(if ($boxesDone) { 'completed' } else { 'deadline' })
                exit 0
            }
            $null = Restore-NSLeaseInteractive $ns
            Write-NSReason $ns 'clock-out-failed'
            Write-NSLogLine 'watchman: clock-out attempt 1/1 returned without releasing the shift - standing down'
            exit 0
        }

        if (Test-NSRealSessionEnd) {
            Write-NSReason $ns 'clean-session-end'
            Write-NSLogLine 'watchman: clean session end - the owner closed it; standing down'
            exit 0
        }

        $verdict = Get-NSSiteVerdict
        $limitStop = ($verdict -eq 'wedge' -and $HostName -eq 'claude' -and (Test-NSUsageLimitedTail)) -or
            ($verdict -eq 'limited' -and (Test-NSClaudeLimitTurn (Get-NSTranscript) 'note'))
        if ($limitStop -and (Test-NSUsageLimitRevivalOff)) {
            Write-NSReason $ns 'usage-limit' 'revival after a usage limit is off'
            if ($previousStandby -ne 'usage-limit') {
                $null = Write-NSUsagePause $ns 'usage limit'
                Write-NSLogLine 'watchman: the session stopped on a usage limit and revival after a usage limit is off (watchAfterUsageLimit) - standing by for the owner'
            }
            $verdict = 'usage-limit'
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
            if ($HostName -eq 'cursor' -and [string]::IsNullOrEmpty((Get-NSCursorWorkerId)) -and (Test-NSMintFailed)) {
                Write-NSReason $ns 'silent-standby' 'mint-failed'
                Set-NSTranscriptBaseline
                [IO.File]::WriteAllText($tick, '', $utf8)
                if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) {
                    exit 7
                }
                continue
            }
            $sessionId = Get-NSSessionValue 'SessionId'
            if ($HostName -eq 'codex' -and [string]::IsNullOrEmpty($Agent)) {
                $kind = Get-NSCodexIdentityKind $sessionId
                if ($kind -notin @('resumable', 'missing')) {
                    Write-NSReason $ns 'non-resumable-session' $kind
                    Write-NSLogLine "watchman: recorded Codex identity is $kind - standing down"
                    exit 0
                }
            }
            if ($verdict -eq 'wedge') {
                Write-NSLogLine 'watchman: probable API wedge - reviving the recorded conversation'
            }
            if ($verdict -eq 'limited') {
                Write-NSLogLine "watchman: the session's turn ended at a usage limit and nothing continued it - reviving its conversation"
            }

            if (Test-NSIdleRevivalBlocked $ns) {
                Write-NSReason $ns 'idle-stuck' 'two recoveries failed'
                if ($MaxWakes -gt 0 -and $wake -ge $MaxWakes) { exit 0 }
                continue
            }

            $totalAttempts = $retryValues.Count + 1
            $revived = $false
            $aborted = ''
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
                Write-NSLogLine "watchman: site dead quiet with open boxes - resume attempt $attempt"
                if (Start-NSAgent $attempt $totalAttempts) {
                    $revived = $true
                    break
                }
                if ($script:MintHeld) {
                    $aborted = 'session activity'
                    break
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
                else {
                    Write-NSReason $ns 'revived'
                }
                $downNotified = $false
                $stamp = Get-NSLocalNow -Seconds
                $cursorWorker = Get-NSCursorWorkerId
                # A wedge is a live session stopped at an errored prompt, not a dead one.
                $how = if ($verdict -eq 'wedge') { 'stopped at an errored prompt' } elseif ($verdict -eq 'limited') { 'stopped at a usage limit' } else { 'died' }
                $notice = if (-not [string]::IsNullOrEmpty($sessionId) -and $HostName -eq 'claude') {
                    "- [notice] $stamp - the shift session $how and the watchman revived it. One thread: claude --resume $sessionId $([char]0x00B7) cursor://anthropic.claude-code/open?session=$sessionId $([char]0x00B7) vscode://anthropic.claude-code/open?session=$sessionId"
                }
                elseif ($HostName -eq 'cursor' -and -not [string]::IsNullOrEmpty($cursorWorker)) {
                    "- [notice] $stamp - the shift session died and the watchman revived it in a CLI worker. To see it, run this in a terminal: agent --resume=`"$cursorWorker`" --workspace `"$workspace`". To stop it, ask Nightshift to stop."
                }
                else {
                    "- [notice] $stamp - the shift session $how and the watchman revived it (details in shift-log.md)."
                }
                [IO.File]::AppendAllText((Get-NSLayoutPath $ns 'parking-lot'), $notice + [Environment]::NewLine, $utf8)
                if (-not [string]::IsNullOrEmpty($sessionId) -and $HostName -eq 'claude') {
                    Write-NSLogLine "watchman: revival returned - the night is one thread: claude --resume $sessionId"
                }
                else {
                    Write-NSLogLine 'watchman: revival returned - the night continues'
                }
            }
            elseif ([string]::IsNullOrEmpty($aborted)) {
                $idleAfter = Update-NSIdleAfterRevival -NightshiftDir $ns -Result 'failed'
                if ($idleAfter -ne 'stuck') {
                    Write-NSReason $ns 'exhausted-retry'
                }
                if (Test-NSApiFailureEvidence) {
                    $currentIntervalMinutes = [Math]::Min($currentIntervalMinutes * 2, 60)
                    $null = Write-NSUsagePause $ns 'usage limit'
                    Write-NSLogLine "watchman: all $totalAttempts attempts failed (api down?) $([char]0x2014) backing off, knocking again in ${currentIntervalMinutes}m"
                }
                else {
                    Write-NSLogLine "watchman: all $totalAttempts attempts failed - retrying next wake"
                }
                # A failed ladder must not leave the origin fenced: hand the lease back so the
                # next hook call in the recorded conversation is allowed without waiting on the
                # hardhat backstop.
                $null = Restore-NSLeaseInteractive $ns
                if (-not [string]::IsNullOrEmpty($notify) -and -not $downNotified) {
                    $downNotified = $true
                    $summary = 'nightshift: the shift session is down and revival failed - it needs you'
                    if (-not [string]::IsNullOrEmpty($sessionId) -and $HostName -eq 'claude') {
                        $summary = "$summary : claude --resume $sessionId"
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
