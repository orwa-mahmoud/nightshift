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
    param([string]$Workspace, [string]$Scope, [bool]$Plan)
    $arguments = if ($Scope -ceq 'host-default') { @('exec', '--add-dir', $Workspace) }
        elseif ($Scope -clike 'recorded:*') { @('exec', '-s', $Scope.Substring('recorded:'.Length), '--add-dir', $Workspace) }
        else { return $null }
    return [pscustomobject]@{ Name = 'codex'; Session = ''; Error = ''; Planned = $false; Arguments = $arguments }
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

# The recorded thread is resumed on the first rung only when its identity is resumable; every other
# rung is a fresh exec from the fresh prompt.
# When the last revival started, for the check that its hooks ran (Invoke-NSWatchAfterRevival).
$script:NSCodexRevivalSince = [long]0

function Get-NSWatchRevival {
    param([int]$Attempt, [AllowEmptyString()][string]$SessionId, [string]$LaunchScope, [bool]$Fresh,
          [string]$Prompt, [string]$FreshPrompt)
    $resume = $Attempt -eq 1 -and (Get-NSCodexIdentityKind $SessionId) -eq 'resumable'
    $codexPrompt = if ($resume) { $Prompt } else { $FreshPrompt }
    $script:NSCodexRevivalSince = Get-NSUnixTime
    return [pscustomobject]@{
        Name = 'codex'
        Arguments = (Get-NSHostRevivalArguments -SessionId $SessionId -Resume $resume -Fresh (-not $resume) `
                -LaunchScope $LaunchScope -Workspace $workspace -Prompt $codexPrompt)
    }
}

# Codex runs a plugin's hooks only once the owner has trusted them in /hooks, and a headless revival
# cannot ask: a revival that ticked boxes while no Nightshift hook ran is said once in the log and
# once in the parking lot. The ticks it made are recorded at their transcript time when the hooks
# next run.
function Invoke-NSWatchAfterRevival {
    param([string]$CommandName, $Arguments, [string]$FileName, [string]$SessionId, [int]$OpenBefore)
    if (-not (Test-NSWatchmanHooksSilent -NightshiftDir $ns -HostName 'codex' -Since $script:NSCodexRevivalSince -OpenBefore $OpenBefore)) { return }
    Write-NSLogLine "watchman: the revived worker ticked boxes while no Nightshift hook ran - Codex skips plugin hooks it has not trusted"
    $lot = Get-NSLayoutPath $ns 'parking-lot'
    if ((Test-Path -LiteralPath $lot -PathType Leaf) -and ([IO.File]::ReadAllText($lot)).Contains("ran without Nightshift's hooks")) { return }
    Add-NSWatchmanNotice -NightshiftDir $ns -Message "The revived Codex worker ran without Nightshift's hooks, so the gate, the guards and live receipts were off for that stretch. Open Codex, run /hooks and trust Nightshift's hooks; Codex asks again after every Nightshift update."
}

# A recorded identity that is neither resumable nor missing can never be revived as that thread.
function Test-NSWatchStandsDown {
    param([AllowEmptyString()][string]$SessionId)
    $kind = Get-NSCodexIdentityKind $SessionId
    if ($kind -in @('resumable', 'missing')) { return $false }
    Write-NSReason $ns 'non-resumable-session' $kind
    Write-NSLogLine "watchman: recorded Codex identity is $kind - standing down"
    return $true
}
