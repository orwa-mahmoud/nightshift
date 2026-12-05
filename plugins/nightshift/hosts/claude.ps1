# hosts/claude.ps1 - Claude Code's own behaviours for the Windows hooks, beside its data in
# hosts/claude.sh. The same behaviours as the optional functions there; hosts/README.md lists them.

# Cursor IDE runs this Claude plugin's hooks in its own Agent tab. Inside a Cursor conversation (a
# transcript under .cursor, or a session recorded as Cursor's) the Cursor copy owns the shift.
function Test-NSHostStandsDown {
    param([string]$NightshiftDir, [AllowEmptyString()][string]$Transcript = '')
    if ($Transcript -match '[/\\]\.cursor([/\\]|$)') { return $true }
    $session = Read-NSSession $NightshiftDir
    return ($null -ne $session -and $session.HostName -eq 'cursor')
}

# The host a claimed conversation belongs to, read from where its transcript lives.
function Get-NSHostSessionHost {
    param([AllowEmptyString()][string]$Transcript = '')
    if ($Transcript -match '[\\/]\.cursor[\\/]') { return 'cursor' }
    return 'claude'
}

# Claude Code ends the turn at a usage limit whatever the gate answers.
function Test-NSHostStopAtLimit {
    param([AllowEmptyString()][string]$Transcript = '')
    return (Test-NSClaudeLimitTurn -Transcript $Transcript -Mode note)
}

# The install Claude Code records for Nightshift, from installed_plugins.json: the last usable one.
function Find-NSHostInstall {
    param([Parameter(Mandatory = $true)][string]$HomeDir, [Parameter(Mandatory = $true)][string]$Runtime)
    $root = if (-not [string]::IsNullOrEmpty([string]$env:CLAUDE_CODE_PLUGIN_CACHE_DIR)) {
        [string]$env:CLAUDE_CODE_PLUGIN_CACHE_DIR
    }
    else {
        Join-Path $HomeDir '.claude/plugins'
    }
    $last = ''
    foreach ($install in @(Get-NSClaudePluginInstalls (Join-Path $root 'installed_plugins.json'))) {
        if (Test-NSPluginInstallUsable $install $Runtime) { $last = $install }
    }
    if ([string]::IsNullOrEmpty($last)) { return '' }
    return (Get-NSWatchmanCanonDir $last)
}

# The pulse's usage reading: the transcript and every Task-spawned agent's transcript beside it, each
# its own segment, so a child that replays history it did not spend cannot inflate the shift.
function Read-NSHostUsage {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$SessionId, [string]$Source)
    $transcripts = @($Source) + @(Get-NSUsageSubagents $Source)
    $null = Write-NSUsageMarkArm $NightshiftDir $transcripts
    foreach ($t in $transcripts) {
        $reading = Read-NSUsageClaude $t (Get-NSUsageOffset $NightshiftDir $t) (Get-NSUsageCarry $NightshiftDir $t)
        if ([string]::IsNullOrEmpty($reading)) { continue }
        $f = $reading.Split("`t")
        $null = Write-NSUsageRecord $NightshiftDir 'claude' $f[2] 'transcript-incremental' $t $f[1] $f[0] $f[4]
    }
    return $true
}

# Start's permission note: a headless worker or revival starts in the work target and reads that
# folder's project settings and the owner's user settings. A worktree Start has yet to make holds
# the checkout's committed files only, so its project settings are the committed settings.json.
function Get-NSHostPermissionsVerdicts {
    param([Parameter(Mandatory = $true)][string]$ReadsFrom, [Parameter(Mandatory = $true)][string]$NightshiftDir,
          [Parameter(Mandatory = $true)][string]$Workspace)
    # A headless worker or revival starts in the work target and reads that folder's project settings
    # and the owner's user settings. A worktree Start has yet to make holds the checkout's committed
    # files only, so its project settings are the committed settings.json. Mirrors start-preflight.sh.
    $configDir = if ([string]::IsNullOrEmpty($env:CLAUDE_CONFIG_DIR)) { Join-Path $HOME '.claude' } else { $env:CLAUDE_CONFIG_DIR }
    $userSettings = Join-Path $configDir 'settings.json'
    $reads = "$ReadsFrom/.claude"
    $grantAt = ''
    $chosenBranch = ''
    if (Test-NSLayoutKey $NightshiftDir 'run-branch') {
        $chosenRecord = Get-NSLayoutPath $NightshiftDir 'run-branch'
        if ([IO.File]::Exists($chosenRecord)) {
            $chosenLines = @([IO.File]::ReadAllLines($chosenRecord))
            if ($chosenLines.Count -gt 0) { $chosenBranch = $chosenLines[0].TrimEnd("`r") }
        }
    }
    $isolationNow = [string](Get-NSPolicyGroupSetting $Workspace 'shift.isolation')['value']
    if ($isolationNow -ceq 'worktree' -and (Get-NSShiftWorktreeCurrent $Workspace).Length -eq 0 -and
        ($chosenBranch.Length -eq 0 -or (Invoke-NSGit $ReadsFrom @('symbolic-ref', '--quiet', '--short', 'HEAD')) -cne $chosenBranch)) {
        $reads = "the new worktree's .claude (committed in $ReadsFrom)"
        $committed = Invoke-NSGitCommand $ReadsFrom @('show', 'HEAD:.claude/settings.json')
        if ($committed.ExitCode -eq 0 -and $committed.Text -match 'bypassPermissions|"allow"') {
            $grantAt = "$ReadsFrom/.claude/settings.json as committed"
        }
    }
    else {
        foreach ($settingsFile in @((Join-Path $ReadsFrom '.claude/settings.local.json'), (Join-Path $ReadsFrom '.claude/settings.json'))) {
            if ((Test-Path -LiteralPath $settingsFile -PathType Leaf) -and [IO.File]::ReadAllText($settingsFile) -match 'bypassPermissions|"allow"') {
                $grantAt = $settingsFile
                break
            }
        }
    }
    # A project grant counts only in a repository Claude Code has trusted; elsewhere it is ignored.
    $ignoredAt = ''
    if ($grantAt.Length -gt 0 -and (Test-NSClaudeTrustsRepo $ReadsFrom) -ceq 'Untrusted') {
        $ignoredAt = $grantAt
        $grantAt = ''
    }
    if ($grantAt.Length -eq 0 -and (Test-Path -LiteralPath $userSettings -PathType Leaf) -and
        [IO.File]::ReadAllText($userSettings) -match 'bypassPermissions|"allow"') {
        $grantAt = $userSettings
    }
    if ($grantAt.Length -gt 0) {
        "ok permissions frictionless permissions are granted in $grantAt, which a headless worker reads"
    }
    elseif ($ignoredAt.Length -gt 0) {
        "warn permissions the grant in $ignoredAt is ignored: Claude Code has not trusted $(Get-NSClaudeRepoRoot $ReadsFrom), and nothing in $userSettings grants permissions - open Claude Code there once and accept its trust dialog; a permission prompt mid-shift freezes the night and a headless revival is denied outright"
    }
    else {
        "warn permissions no frictionless grant in $reads or $userSettings, the settings a headless worker or revival reads - a permission prompt mid-shift freezes the night and a headless revival is denied outright; Setup offers the fix"
    }
}

# 'true' or 'false' when the settings file sets the key to that word; '' when it is missing,
# unreadable, broken or silent on the key. A text match, not ConvertFrom-Json, so a broken file
# reads as it does in claude.sh.
function Get-NSHostClaudeSetting {
    param([string]$File, [string]$Key)
    try {
        if (-not (Test-Path -LiteralPath $File -PathType Leaf)) { return '' }
        $text = [IO.File]::ReadAllText($File)
        if ($text -cmatch ('"' + [regex]::Escape($Key) + '"[^\S\n]*:[^\S\n]*(true|false)')) { return $Matches[1] }
    }
    catch { }
    return ''
}

# What the owner's Claude Code settings files do not show for askOwner, one sentence per line.
# Managed settings, the account's saved value and a session connected by hand are out of sight, so
# each sentence says what a file says. Reads only. Mirrors host_owner_ping_gaps.
function Get-NSHostOwnerPingGaps {
    param([string]$Project)
    try {
        $configDir = if ([string]::IsNullOrEmpty($env:CLAUDE_CONFIG_DIR)) { Join-Path $HOME '.claude' } else { $env:CLAUDE_CONFIG_DIR }
        $userSettings = "$configDir/settings.json"
        $projectFiles = @("$Project/.claude/settings.local.json", "$Project/.claude/settings.json")
        $gaps = @()
        if ((Get-NSHostClaudeSetting $userSettings 'remoteControlAtStartup') -cne 'true') {
            $gaps += "Remote Control is not set to connect at startup in $userSettings, so a ping reaches your phone only when this session was connected with /remote-control or started with claude --rc"
        }
        else {
            foreach ($file in $projectFiles) {
                if ((Get-NSHostClaudeSetting $file 'remoteControlAtStartup') -ceq 'false') {
                    $gaps += "remoteControlAtStartup is false in $file, which keeps this project's sessions off Remote Control at startup"
                    break
                }
            }
        }
        $push = ''
        foreach ($file in ($projectFiles + @($userSettings))) {
            $push = Get-NSHostClaudeSetting $file 'agentPushNotifEnabled'
            if ($push.Length -gt 0) {
                if ($push -ceq 'false') { $gaps += "agentPushNotifEnabled is false in $file, so pushes are off" }
                break
            }
        }
        if ($push.Length -eq 0) {
            $gaps += "agentPushNotifEnabled is not set in $Project/.claude or $userSettings, so pushes may be off"
        }
        return [string[]]$gaps
    }
    catch { return [string[]]@() }
}

# The schedule preflight's check of the grant a headless scheduled run reads.
function Get-NSHostScheduleCheck {
    param([string]$Workspace, [string]$HostPath, [string]$Agent)
    $files = @(
        (Join-Path $Workspace '.claude/settings.local.json'),
        (Join-Path $Workspace '.claude/settings.json'),
        (Join-Path $HostPath '.claude/settings.local.json'),
        (Join-Path $HostPath '.claude/settings.json')
    ) | Select-Object -Unique
    foreach ($file in $files) {
        if ((Test-Path -LiteralPath $file -PathType Leaf) -and [IO.File]::ReadAllText($file) -match 'bypassPermissions|allow') {
            return 'OK   headless permissions look granted'
        }
    }
    return 'WARN no bypassPermissions/allow in .claude\settings*.json - a headless Claude run may stall'
}

# A helper or background worker's command line at <scope>, before the prompt, under a session id of
# its own. $null for a scope this host cannot launch at. Mirrors host_worker_command.
function Get-NSHostWorkerCommand {
    param(
        [string]$Workspace,
        [string]$Scope,
        [bool]$Plan,
        [AllowEmptyString()][string]$Model = '',
        [AllowEmptyString()][string]$Effort = ''
    )
    if ($Scope -cne 'host-default') { return $null }
    $choice = Resolve-NSWorkerLaunchChoice 'claude' $Model $Effort
    $command = [pscustomobject]@{
        Name = 'claude'; Session = ''; Error = [string]$choice.Error; Planned = $false
        Model = [string]$choice.Model; Effort = [string]$choice.Effort; Arguments = @()
    }
    if (-not [string]::IsNullOrEmpty($choice.Error)) { return $command }
    $session = [guid]::NewGuid().ToString()
    $command.Session = $session
    $arguments = New-Object Collections.Generic.List[string]
    foreach ($part in @('--add-dir', $Workspace, '--session-id', $session, '-p')) { $arguments.Add([string]$part) }
    foreach ($flag in @($choice.Flags)) { $arguments.Add([string]$flag) }
    $command.Arguments = $arguments.ToArray()
    return $command
}

# ------------------------------------------------------------------------------ the watchman
# What the Windows watchman reads for Claude Code, over its defaults. Mirrors runtime/claude/watchman.sh.

# The arguments of a revival after the program name. Resume continues the recorded conversation;
# otherwise the latest one is continued, or a fresh one started when Fresh is set. The workspace that
# holds the run folder is added as a working folder, so a worker in a worktree can open its run folder.
function Get-NSHostRevivalArguments {
    param([AllowEmptyString()][string]$SessionId, [bool]$Resume, [bool]$Fresh, [string]$LaunchScope,
          [string]$Workspace, [string]$Prompt)
    $arguments = New-Object Collections.Generic.List[string]
    if ($Resume) {
        $arguments.Add('--resume')
        $arguments.Add($SessionId)
    }
    elseif (-not $Fresh) {
        $arguments.Add('--continue')
    }
    $arguments.Add('--add-dir')
    $arguments.Add($Workspace)
    $arguments.Add('-p')
    $arguments.Add($Prompt)
    return , $arguments.ToArray()
}

function Get-NSWatchTranscriptDir { return (Get-NSClaudeProjectDir -Project $workspace) }

function Get-NSLastConversationLine {
    $transcript = Get-NSTranscript
    if ([string]::IsNullOrEmpty($transcript)) { return '' }
    try { $lines = @(Get-Content -LiteralPath $transcript -Tail 25 -ErrorAction Stop) } catch { return '' }
    $last = ''
    foreach ($line in $lines) {
        if ($line -match '[^\\]"type"\s*:\s*"(user|assistant)"') { $last = $line }
    }
    return $last
}

function Test-NSOwnerPaused { return (Get-NSLastConversationLine) -match 'Request interrupted by user' }

# The last turn is Claude Code's own API error message.
function Test-NSErroredTail {
    $transcript = Get-NSTranscript
    if ([string]::IsNullOrEmpty($transcript)) { return $false }
    try { $lines = @(Get-Content -LiteralPath $transcript -Tail 400 -ErrorAction Stop) } catch { return $false }
    $last = ''
    foreach ($line in $lines) {
        if ($line -match '[^\\]"type"\s*:\s*"(user|assistant)"') { $last = $line }
    }
    return $last -match '[^\\]"isApiErrorMessage"\s*:\s*true'
}

# The turn ended at a usage limit (Claude Code's limit note, or its override of a Stop hook) and nothing
# has continued it. Mirrors limit_ended_tail.
function Test-NSLimitEndedTail { return (Test-NSClaudeLimitTurn (Get-NSTranscript) 'ended') }

# The errored tail names a usage limit, not a transient failure.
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

function Test-NSWatchLimitStop {
    param([string]$Verdict)
    return ($Verdict -eq 'wedge' -and (Test-NSUsageLimitedTail)) -or
        ($Verdict -eq 'limited' -and (Test-NSClaudeLimitTurn (Get-NSTranscript) 'note')) -or
        ($Verdict -eq 'idle' -and (Test-NSClaudeLimitTurn (Get-NSTranscript) 'ended'))
}

# Get-NSDeadOrLimitVerdict - dead, or the usage-limit wait when that is why the process is gone.
# A recorded reset still ahead stands by; otherwise the conversation is resumed. Mirrors
# dead_limit_verdict.
function Get-NSDeadOrLimitVerdict {
    $transcript = Get-NSTranscript
    if (-not (Test-NSLimitTurnEnded 'claude' $transcript)) { return 'dead' }
    switch (Get-NSClaudeIdleAction $transcript $workspace) {
        'auto-continue' { return 'auto-continue' }
        'idle' { return 'idle' }
    }
    $reset = [long](Get-NSClaudeLimitReset $transcript)
    if ($reset -gt 0 -and $reset -gt (Get-NSUnixTime)) { return 'auto-continue' }
    return 'limited'
}

# What the session's Claude Code settings say for autoContinueAtUsageLimit: true, false, or ''.
# Project local, then project, then the user file. The first file that names the key wins.
function Get-NSClaudeAutoContinueSetting {
    param([AllowEmptyString()][string]$Project)
    $configDir = if ([string]::IsNullOrEmpty($env:CLAUDE_CONFIG_DIR)) { Join-Path $HOME '.claude' } else { $env:CLAUDE_CONFIG_DIR }
    $files = @(
        "$Project/.claude/settings.local.json",
        "$Project/.claude/settings.json",
        "$configDir/settings.json"
    )
    foreach ($file in $files) {
        $value = Get-NSHostClaudeSetting $file 'autoContinueAtUsageLimit'
        if ($value.Length -gt 0) { return $value }
    }
    return ''
}

# Get-NSClaudeIdleAction <transcript> <project> [now] - idle, auto-continue, or silent. silent: the last
# turn did not end at a usage limit or a Stop-hook override. auto-continue: Claude Code continues on
# its own once the limit resets (autoContinueAtUsageLimit is not off), and the reset, plus five
# minutes for that continue to start, is still ahead. idle: otherwise. Mirrors ns_claude_idle_action.
function Get-NSClaudeIdleAction {
    param(
        [AllowEmptyString()][string]$Transcript,
        [AllowEmptyString()][string]$Project,
        [long]$Now = 0
    )
    if ($Now -le 0) { $Now = [long](Get-NSUnixTime) }
    if (-not (Test-NSClaudeLimitTurn -Transcript $Transcript -Mode ended)) { return 'silent' }
    $reset = [long](Get-NSClaudeLimitReset $Transcript)
    if ((Get-NSClaudeAutoContinueSetting $Project) -cne 'false' -and $reset -gt 0 -and $Now -lt ($reset + 300)) { return 'auto-continue' }
    return 'idle'
}

# Whether Claude Code's agent registry lists the recorded conversation.
function Get-NSRegistryState {
    $sessionId = Get-NSSessionValue 'SessionId'
    if ([string]::IsNullOrEmpty($sessionId)) { return 'Unavailable' }
    try {
        $output = & claude agents --json 2>$null | Out-String
        if ($LASTEXITCODE -ne 0 -or $output.TrimStart()[0] -ne '[') { return 'Unavailable' }
        if ($output.Contains('"' + $sessionId + '"')) { return 'Present' }
        return 'Absent'
    }
    catch {
        return 'Unavailable'
    }
}

# A live conversation is quiet work unless its last turn errored, or it is idle after a usage
# limit. auto-continue means Claude Code is still waiting out the reset.
function Get-NSLiveVerdict {
    if (Test-NSErroredTail) { return 'wedge' }
    return (Get-NSClaudeIdleAction (Get-NSTranscript) $workspace)
}

function Get-NSWatchVerdict {
    param([bool]$PulseFresh)
    if ($PulseFresh) { return 'alive' }
    $session = Read-NSSession $ns
    if ($null -ne $session -and -not [string]::IsNullOrEmpty($session.ProcessId)) {
        $processState = Test-NSRecordedProcess $session.ProcessId $session.Start
        if ($processState -eq 'Alive') { return (Get-NSLiveVerdict) }
        $registry = Get-NSRegistryState
        if ($registry -eq 'Present') { return (Get-NSLiveVerdict) }
        if ($processState -eq 'Dead' -or $registry -eq 'Absent') { return (Get-NSDeadOrLimitVerdict) }
        return 'unavailable'
    }
    if ($null -ne $session) {
        $registry = Get-NSRegistryState
        if ($registry -eq 'Present') { return (Get-NSLiveVerdict) }
        if ($registry -eq 'Absent') { return (Get-NSDeadOrLimitVerdict) }
    }
    if (Test-NSErroredTail) { return 'wedge' }
    $hostProcesses = Get-NSHostProcessState
    if ($hostProcesses -eq 'Present') { return 'tabs' }
    if ($hostProcesses -eq 'Unavailable') { return 'unavailable' }
    return 'dead'
}

# The recorded conversation first, `--continue` next, and a fresh session on the last rung.
function Get-NSWatchRevival {
    param([int]$Attempt, [AllowEmptyString()][string]$SessionId, [string]$LaunchScope, [bool]$Fresh,
          [string]$Prompt, [string]$FreshPrompt)
    $resume = $Attempt -eq 1 -and -not [string]::IsNullOrEmpty($SessionId)
    return [pscustomobject]@{
        Name = 'claude'
        Arguments = (Get-NSHostRevivalArguments -SessionId $SessionId -Resume $resume -Fresh $Fresh `
                -LaunchScope $LaunchScope -Workspace $workspace -Prompt $Prompt)
    }
}

function Get-NSWatchResumeCommand {
    param([AllowEmptyString()][string]$SessionId)
    if ([string]::IsNullOrEmpty($SessionId)) { return '' }
    return "claude --resume $SessionId"
}

function Get-NSWatchRevivedNotice {
    param([string]$How, [string]$Stamp, [AllowEmptyString()][string]$SessionId)
    if ([string]::IsNullOrEmpty($SessionId)) { return '' }
    return "- [notice] $Stamp - the shift session $How and the watchman revived it. One thread: claude --resume $SessionId $([char]0x00B7) cursor://anthropic.claude-code/open?session=$SessionId $([char]0x00B7) vscode://anthropic.claude-code/open?session=$SessionId"
}
