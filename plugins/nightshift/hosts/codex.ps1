# hosts/codex.ps1 - Codex's own behaviours for the Windows runtime, beside its data in
# hosts/codex.sh. The same behaviours as the optional functions there; hosts/README.md lists them.

# The install Codex holds for Nightshift: the newest usable copy under each enabled marketplace.
function Find-NSHostInstall {
    param([Parameter(Mandatory = $true)][string]$HomeDir, [Parameter(Mandatory = $true)][string]$Runtime)
    $root = if (-not [string]::IsNullOrEmpty([string]$env:CODEX_HOME)) { [string]$env:CODEX_HOME } else { Join-Path $HomeDir '.codex' }
    $last = ''
    foreach ($market in @(Get-NSCodexEnabledMarkets (Join-Path $root 'config.toml'))) {
        $dir = Get-NSNewestUsableChild (Join-Path $root "plugins/cache/$market/nightshift") $Runtime
        if (-not [string]::IsNullOrEmpty($dir)) { $last = $dir }
    }
    return $last
}

# The pulse's usage reading, from the rollout the session record names.
function Read-NSHostUsage {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$SessionId, [string]$Source)
    $null = Write-NSUsageMarkArm $NightshiftDir
    $reading = Read-NSUsageCodex $Source
    if ([string]::IsNullOrEmpty($reading)) { return $false }
    $f = $reading.Split("`t")
    return (Write-NSUsageRecord $NightshiftDir 'codex' $f[2] 'rollout' $Source '0' $f[0])
}

# Start's permission note.
function Get-NSHostPermissionsVerdicts {
    param([string]$ReadsFrom, [string]$NightshiftDir, [string]$Workspace)
    return 'warn permissions approvals are per launch - an unattended shift is started codex -a never -s danger-full-access, and the workspace-write sandbox blocks git commit; a contract that only ticks needs only workspace-write'
}

# Start's identity check: only a resumable recorded thread may be resumed by the watchman.
function Get-NSHostIdentityVerdicts {
    param([AllowEmptyString()][string]$SessionId)
    $kind = Get-NSCodexIdentityKind $SessionId
    if ($kind -eq 'resumable') { return 'ok codex-identity resumable' }
    if ($kind -eq 'missing') {
        return 'warn codex-identity missing - same-thread recovery is unavailable until an identity is recorded, so revival falls back to a fresh session whose handover is the punch list'
    }
    return @("refuse codex-identity $kind - the watchman must not claim it resumed that thread",
        'repair remove the markers this start created (.shift-armed and its new .shift-session) and reset the lease in the same call, append one failed-preflight line to shift-log.md, and stop before the watchman or item work')
}

# Doctor's identity check, as fact, warn and act lines.
function Get-NSHostDoctorIdentity {
    param([AllowEmptyString()][string]$SessionId)
    $kind = Get-NSCodexIdentityKind $SessionId
    "fact Codex identity kind $kind"
    if ($kind -ne 'resumable') {
        "warn recorded Codex identity is $kind - watchman must not claim it resumed that thread"
        'act blocked capture a resumable Codex session id before relying on overnight revival'
    }
}

# The schedule preflight's check that a Codex -Agent carries a headless sandbox grant.
function Get-NSHostScheduleCheck {
    param([string]$Workspace, [string]$HostPath, [string]$Agent)
    'OK   recommended agent: ' + [string](Get-NSHostDescriptor $script:NSPluginRoot 'codex')['SCHEDULE_AGENT']
    if ($Agent -match '(?i)codex') {
        if ($Agent -match '(?i)danger-full-access|bypass') { 'OK   -Agent carries a headless sandbox grant' }
        else { 'WARN -Agent names Codex without a headless grant; the run may stall on the first tool' }
    }
}

# A helper or background worker's command line at <scope>, before the prompt. A recorded sandbox is
# passed as it was recorded. $null for a scope this host cannot launch at. Mirrors host_worker_command.
function Get-NSHostWorkerCommand {
    param(
        [string]$Workspace,
        [string]$Scope,
        [bool]$Plan,
        [AllowEmptyString()][string]$Model = '',
        [AllowEmptyString()][string]$Effort = ''
    )
    $base = $null
    if ($Scope -ceq 'host-default') { $base = @('exec', '--add-dir', $Workspace) }
    elseif ($Scope -clike 'recorded:*') { $base = @('exec', '-s', $Scope.Substring('recorded:'.Length), '--add-dir', $Workspace) }
    else { return $null }
    $choice = Resolve-NSWorkerLaunchChoice 'codex' $Model $Effort
    $arguments = New-Object Collections.Generic.List[string]
    foreach ($part in @($base)) { $arguments.Add([string]$part) }
    if ([string]::IsNullOrEmpty($choice.Error)) {
        foreach ($flag in @($choice.Flags)) { $arguments.Add([string]$flag) }
    }
    return [pscustomobject]@{
        Name = 'codex'; Session = ''; Error = [string]$choice.Error; Planned = $false
        Model = [string]$choice.Model; Effort = [string]$choice.Effort; Arguments = $arguments.ToArray()
    }
}

# ------------------------------------------------------------------------------ the watchman
# What the Windows watchman reads for Codex, over its defaults. Mirrors runtime/codex/watchman.sh.

# The arguments of a revival after the program name. Resume continues the recorded thread at its
# recorded sandbox; otherwise a fresh exec starts, with the workspace that holds the run folder added
# (`codex exec resume` has no option for it).
function Get-NSHostRevivalArguments {
    param([AllowEmptyString()][string]$SessionId, [bool]$Resume, [bool]$Fresh, [string]$LaunchScope,
          [string]$Workspace, [string]$Prompt)
    $arguments = New-Object Collections.Generic.List[string]
    $recorded = if ($LaunchScope -clike 'recorded:*') { $LaunchScope.Substring('recorded:'.Length) } else { '' }
    $arguments.Add('exec')
    if ($Resume) {
        $arguments.Add('resume')
        if ($recorded.Length -gt 0) {
            $arguments.Add('-c')
            $arguments.Add('sandbox_mode="' + $recorded + '"')
        }
        $arguments.Add($SessionId)
    }
    else {
        if ($recorded.Length -gt 0) {
            $arguments.Add('-s')
            $arguments.Add($recorded)
        }
        $arguments.Add('--add-dir')
        $arguments.Add($Workspace)
    }
    $arguments.Add($Prompt)
    return , $arguments.ToArray()
}

# A turn that ended on an API error is a wedge whatever the process evidence says, until the rollout
# moves again. The gap is recorded once, from the moment the turn failed; a usage limit takes
# precedence over a pulse left by the failed turn.
function Get-NSWatchVerdict {
    param([bool]$PulseFresh)
    $session = Read-NSSession $ns
    $rollout = Get-NSTranscript
    $turnError = Get-NSCodexTurnError $rollout
    if ($PulseFresh -and $turnError -cne 'usage_limit_exceeded') { return 'alive' }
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
        if ($processState -eq 'Alive') { return 'silent' }
    }
    if (-not (Test-NSPulseStale $ns $IntervalMinutes $script:WatchStart)) { return 'silent' }
    if ($processState -eq 'Unavailable') { return 'unavailable' }
    $hostProcesses = Get-NSHostProcessState
    if ($hostProcesses -eq 'Present') { return 'tabs' }
    if ($hostProcesses -eq 'Unavailable') { return 'unavailable' }
    return 'dead'
}

# The recorded thread is resumed on the first rung only when its identity is resumable. Every other
# rung, and a recorded identity that cannot be resumed, is a fresh exec from the fresh prompt.
function Get-NSWatchRevival {
    param([int]$Attempt, [AllowEmptyString()][string]$SessionId, [string]$LaunchScope, [bool]$Fresh,
          [string]$Prompt, [string]$FreshPrompt)
    $kind = Get-NSCodexIdentityKind $SessionId
    $resume = $Attempt -eq 1 -and $kind -eq 'resumable'
    if (-not $resume -and $kind -notin @('resumable', 'missing')) {
        Write-NSLogLine "watchman: recorded Codex identity is $kind - starting a fresh session; the punch list is the handover"
    }
    $codexPrompt = if ($resume) { $Prompt } else { $FreshPrompt }
    return [pscustomobject]@{
        Name = 'codex'
        Arguments = (Get-NSHostRevivalArguments -SessionId $SessionId -Resume $resume -Fresh (-not $resume) `
                -LaunchScope $LaunchScope -Workspace $workspace -Prompt $codexPrompt)
    }
}

# A recorded identity that cannot be resumed is not a stand-down. The fresh exec above runs.
function Test-NSWatchStandsDown {
    param([AllowEmptyString()][string]$SessionId)
    return $false
}

# The loop records revived whenever a session id is present. An id that was not resumed is a new session.
function Get-NSWatchRevivedNotice {
    param([string]$How, [string]$Stamp, [AllowEmptyString()][string]$SessionId)
    $kind = Get-NSCodexIdentityKind $SessionId
    if ($kind -in @('resumable', 'missing')) { return '' }
    Write-NSReason $ns 'fresh-fallback'
    return "- [notice] $Stamp - the shift session $How and the watchman started a fresh session; the punch list is the handover."
}
