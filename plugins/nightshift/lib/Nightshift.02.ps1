function New-NSShiftDecision {
    param(
        [Parameter(Mandatory = $true)][ValidateSet('Continue', 'Pass', 'Fail')][string]$Status,
        [AllowEmptyString()][string]$Message = '',
        $Session = $null
    )
    return [pscustomobject]@{
        Status  = $Status
        Message = $Message
        Session = $Session
    }
}

function Resolve-NSShiftUnbound {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$Nonce = '',
        [AllowEmptyString()][string]$Generation = '',
        [bool]$Revival = $false,
        [Parameter(Mandatory = $true)][ValidateSet('hardhat', 'gate')][string]$Mode,
        [AllowEmptyString()][string]$SessionId = '',
        [bool]$BindingProbe = $false
    )
    $session = Read-NSSession $NightshiftDir
    if ($null -ne $session) {
        return New-NSShiftDecision -Status Continue -Session $session
    }
    $lease = Read-NSLease $NightshiftDir
    if ($null -ne $lease -and -not [string]::IsNullOrEmpty($lease.Nonce)) {
        $recovering = 'BLOCKED: this shift is being recovered before its new conversation is bound. Reopen the recorded conversation and retry after recovery.'
        # A recovery worker is on its way and has not bound yet. Only what could be that worker is
        # held: the conversation the lease resumes, an older revival child, and a payload that names
        # no conversation. Every other conversation in the project is not the shift's and works.
        if (-not $Revival) {
            if ($Mode -eq 'hardhat' -and ([string]::IsNullOrEmpty($SessionId) -or $SessionId -ceq [string]$lease.SessionId)) {
                return New-NSShiftDecision -Status Fail -Message $recovering
            }
            return New-NSShiftDecision -Status Pass
        }
        if (-not (Test-NSLeaseNonce $NightshiftDir $HostName $Nonce $Generation)) {
            if ($Mode -eq 'hardhat') {
                return New-NSShiftDecision -Status Fail -Message $recovering
            }
            return New-NSShiftDecision -Status Pass
        }
        return New-NSShiftDecision -Status Continue -Session $session
    }
    # No conversation is recorded. Start's binding probe writes that record right after arming, so a
    # Stop or a tool call from any other conversation is not the shift's: a Start interrupted before
    # its probe, or a stop-work order that dropped the record, leaves the site to no one. The
    # conversation the lease still names may record itself again, and rebind judges a revival child.
    # A payload that names no conversation cannot be told apart, so rebind and authorize judge it.
    if ([string]::IsNullOrEmpty($SessionId) -or $BindingProbe -or $Revival) {
        return New-NSShiftDecision -Status Continue -Session $session
    }
    if ($null -ne $lease -and -not [string]::IsNullOrEmpty($lease.SessionId) -and $lease.SessionId -eq $SessionId) {
        return New-NSShiftDecision -Status Continue -Session $session
    }
    return New-NSShiftDecision -Status Pass
}

# $null when the lease was rebuilt and the caller should continue. Otherwise the refusal stands:
# hardhat fails closed, and the clock-out gate lets the turn end. Mirrors ns_shift_recover_or_refuse.
function Resolve-NSLeaseRecovery {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$SessionId,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$ProcessStart = '',
        [Parameter(Mandatory = $true)][ValidateSet('hardhat', 'gate')][string]$Mode,
        [Parameter(Mandatory = $true)][string]$HardhatMessage,
        $Session = $null
    )
    if (Recover-NSLease -NightshiftDir $NightshiftDir -SessionId $SessionId -HostName $HostName -ProcessId $ProcessId -Start $ProcessStart) {
        return $null
    }
    if ($Mode -eq 'hardhat') {
        return (New-NSShiftDecision -Status Fail -Message $HardhatMessage -Session $Session)
    }
    return (New-NSShiftDecision -Status Pass -Session $Session)
}

function Resolve-NSShiftRebind {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$SessionId = '',
        [AllowEmptyString()][string]$Transcript = '',
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$ProcessStart = '',
        [AllowEmptyString()][string]$Nonce = '',
        [AllowEmptyString()][string]$Generation = '',
        [bool]$Revival = $false,
        [Parameter(Mandatory = $true)][ValidateSet('hardhat', 'gate')][string]$Mode
    )
    $session = Read-NSSession $NightshiftDir
    if (-not $Revival) {
        return New-NSShiftDecision -Status Continue -Session $session
    }
    if (-not (Test-NSLeaseNonce $NightshiftDir $HostName $Nonce $Generation)) {
        if ($Mode -eq 'hardhat') {
            return New-NSShiftDecision -Status Fail -Message 'BLOCKED: this recovered worker no longer owns the shift. Reopen the recorded conversation instead of continuing an older process.'
        }
        return New-NSShiftDecision -Status Pass
    }
    if ([string]::IsNullOrEmpty($SessionId)) {
        return New-NSShiftDecision -Status Continue -Session $session
    }
    $lease = Read-NSLease $NightshiftDir
    if ($null -ne $lease -and [string]::IsNullOrEmpty($lease.SessionId) `
        -and -not (Bind-NSLeaseSession $NightshiftDir $SessionId $HostName $Nonce $Generation)) {
        $rebuilt = Resolve-NSLeaseRecovery -NightshiftDir $NightshiftDir -SessionId $SessionId -HostName $HostName `
            -ProcessId $ProcessId -ProcessStart $ProcessStart -Mode $Mode `
            -HardhatMessage 'BLOCKED: the shift process lease could not bind the recovered conversation. Issue STOP from another session, then run Start again.'
        if ($null -ne $rebuilt) { return $rebuilt }
    }
    if ($null -eq $session -or $session.SessionId -ne $SessionId -or $session.ProcessId -ne $ProcessId) {
        $oldTranscript = if ([string]::IsNullOrEmpty($Transcript) -and $null -ne $session) { $session.Transcript } else { $Transcript }
        if (-not (Write-NSSession $NightshiftDir $SessionId $oldTranscript $ProcessId $ProcessStart $HostName)) {
            $rebuilt = Resolve-NSLeaseRecovery -NightshiftDir $NightshiftDir -SessionId $SessionId -HostName $HostName `
                -ProcessId $ProcessId -ProcessStart $ProcessStart -Mode $Mode `
                -HardhatMessage 'BLOCKED: the recovered conversation could not update .shift-session. Issue STOP from another session, then run Start again.'
            if ($null -ne $rebuilt) { return $rebuilt }
        }
    }
    $lease = Read-NSLease $NightshiftDir
    if ($null -eq $lease -and -not [string]::IsNullOrEmpty($ProcessId)) {
        $rebuilt = Resolve-NSLeaseRecovery -NightshiftDir $NightshiftDir -SessionId $SessionId -HostName $HostName `
            -ProcessId $ProcessId -ProcessStart $ProcessStart -Mode $Mode `
            -HardhatMessage 'BLOCKED: the recovered process lease became unreadable. Issue STOP from another session, then run Start again.'
        if ($null -ne $rebuilt) { return $rebuilt }
        $lease = Read-NSLease $NightshiftDir
        if ($null -eq $lease) {
            if ($Mode -eq 'hardhat') {
                return New-NSShiftDecision -Status Fail -Message 'BLOCKED: the recovered process lease became unreadable. Issue STOP from another session, then run Start again.'
            }
            return New-NSShiftDecision -Status Pass
        }
    }
    if ($null -ne $lease -and -not [string]::IsNullOrEmpty($ProcessId) -and $lease.ProcessId -ne $ProcessId `
        -and -not (Attach-NSLeaseProcess $NightshiftDir $HostName $Nonce $Generation $ProcessId $ProcessStart)) {
        if ($Mode -eq 'hardhat') {
            return New-NSShiftDecision -Status Fail -Message 'BLOCKED: the recovered process could not refresh its shift lease. Reopen the recorded conversation.'
        }
        return New-NSShiftDecision -Status Pass
    }
    return New-NSShiftDecision -Status Continue -Session (Read-NSSession $NightshiftDir)
}

function Resolve-NSShiftAuthorize {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$SessionId = '',
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$ProcessStart = '',
        [AllowEmptyString()][string]$Nonce = '',
        [AllowEmptyString()][string]$Generation = '',
        [bool]$Revival = $false,
        [Parameter(Mandatory = $true)][ValidateSet('hardhat', 'gate')][string]$Mode,
        $Session = $null
    )
    if ($null -eq $Session) {
        $Session = Read-NSSession $NightshiftDir
    }
    $lease = Read-NSLease $NightshiftDir
    $leaseScope = if ($null -eq $lease) { '' } else { $lease.SessionId }
    if ($null -ne $Session -and -not [string]::IsNullOrEmpty($SessionId) `
        -and $SessionId -ne $Session.SessionId -and $SessionId -ne $leaseScope -and -not $Revival) {
        return New-NSShiftDecision -Status Pass -Session $Session
    }
    if ($null -eq $Session) {
        return New-NSShiftDecision -Status Continue
    }
    $leasePath = Get-NSLayoutPath $NightshiftDir 'lease'
    if (-not (Test-NSPathEntry $leasePath) `
        -and -not (Claim-NSInitialLease $NightshiftDir $Session.SessionId $HostName $ProcessId $ProcessStart)) {
        $rebuilt = Resolve-NSLeaseRecovery -NightshiftDir $NightshiftDir -SessionId $Session.SessionId -HostName $HostName `
            -ProcessId $ProcessId -ProcessStart $ProcessStart -Mode $Mode -Session $Session `
            -HardhatMessage 'BLOCKED: the shift process lease could not be created. Issue STOP from another session, then run Start again.'
        if ($null -ne $rebuilt) { return $rebuilt }
    }
    elseif ($HostName -cin (Get-NSHostNames) -and
        ($adopt = [string](Get-NSHostDescriptor $script:NSPluginRoot $HostName)['ADOPTS_LEASE_FROM']).Length -gt 0) {
        # Another host's hooks also ran in this conversation and leased under that host's name while
        # the session record already names this one. Mirrors ns_shift_authorize.
        $contaminated = Read-NSLease $NightshiftDir
        if ($null -ne $contaminated `
            -and $contaminated.HostName -eq $adopt `
            -and $contaminated.SessionId -eq $Session.SessionId `
            -and [string]::IsNullOrEmpty($contaminated.Nonce) `
            -and [string]::IsNullOrEmpty($Nonce)) {
            if (-not (Write-NSLease $NightshiftDir $Session.SessionId $HostName 1 '' $ProcessId $ProcessStart)) {
                $title = [string](Get-NSHostDescriptor $script:NSPluginRoot $HostName)['TITLE']
                $rebuilt = Resolve-NSLeaseRecovery -NightshiftDir $NightshiftDir -SessionId $Session.SessionId -HostName $HostName `
                    -ProcessId $ProcessId -ProcessStart $ProcessStart -Mode $Mode -Session $Session `
                    -HardhatMessage "BLOCKED: the shift process lease could not be reclaimed for $title. Issue STOP from another session, then run Start again."
                if ($null -ne $rebuilt) { return $rebuilt }
            }
        }
    }
    $checkSession = if ([string]::IsNullOrEmpty($SessionId)) { $Session.SessionId } else { $SessionId }
    $allow = Test-NSLeaseAllows $NightshiftDir $checkSession $HostName $ProcessId $ProcessStart $Nonce $Generation
    if ($allow -eq 'Deny') {
        if ($Mode -eq 'hardhat') {
            $held = Read-NSLease $NightshiftDir
            if ($null -ne $held -and -not [string]::IsNullOrEmpty($held.Nonce) `
                -and -not [string]::IsNullOrEmpty($held.ProcessId)) {
                $liveness = Test-NSRecordedProcess $held.ProcessId $held.Start
                # A recovery lease naming this very process is not another process's hold.
                $ownProcess = -not [string]::IsNullOrEmpty($ProcessId) -and $held.ProcessId -eq $ProcessId
                if ($liveness -eq 'Alive' -and -not $ownProcess) {
                    return New-NSShiftDecision -Status Fail -Session $Session -Message 'BLOCKED: this shift is being recovered in another process. Wait or issue STOP from a separate session; reopening the recorded conversation stays blocked while that worker holds the lease.'
                }
                if (($liveness -eq 'Dead' -or $ownProcess) -and [string]::IsNullOrEmpty($Nonce) `
                    -and -not [string]::IsNullOrEmpty($checkSession) -and $checkSession -eq $Session.SessionId) {
                    $reclaimed = Reclaim-NSLeaseRecorded -NightshiftDir $NightshiftDir -HostName $HostName `
                        -SessionId $Session.SessionId -OldGeneration $held.Generation -OldNonce $held.Nonce `
                        -ProcessId $ProcessId -Start $ProcessStart
                    if ($null -ne $reclaimed) {
                        $reclaimLine = if ($ownProcess) {
                            "lease reclaimed by the recorded conversation from a recovery lease that named its own process (generation $($held.Generation) $([char]0x2192) $reclaimed)"
                        }
                        else {
                            "lease reclaimed by the recorded conversation after a dead recovery attempt (generation $($held.Generation) $([char]0x2192) $reclaimed)"
                        }
                        Write-NSControlLog -NightshiftDir $NightshiftDir -Line $reclaimLine
                        $allow = 'Allow'
                    }
                }
            }
            if ($allow -ne 'Allow') {
                return New-NSShiftDecision -Status Fail -Session $Session -Message 'BLOCKED: this shift continued in a recovered process. Reopen the recorded conversation before using tools here.'
            }
        }
        else {
            return New-NSShiftDecision -Status Pass -Session $Session
        }
    }
    if ($allow -ne 'Allow') {
        $rebuilt = Resolve-NSLeaseRecovery -NightshiftDir $NightshiftDir -SessionId $Session.SessionId -HostName $HostName `
            -ProcessId $ProcessId -ProcessStart $ProcessStart -Mode $Mode -Session $Session `
            -HardhatMessage 'BLOCKED: this shift continued in a recovered process. Reopen the recorded conversation before using tools here.'
        if ($null -ne $rebuilt) { return $rebuilt }
    }
    if (-not $Revival -and -not [string]::IsNullOrEmpty($ProcessId)) {
        $lease = Read-NSLease $NightshiftDir
        if ($null -eq $lease) {
            $rebuilt = Resolve-NSLeaseRecovery -NightshiftDir $NightshiftDir -SessionId $Session.SessionId -HostName $HostName `
                -ProcessId $ProcessId -ProcessStart $ProcessStart -Mode $Mode -Session $Session `
                -HardhatMessage 'BLOCKED: the shift process lease became unreadable. Issue STOP from another session, then run Start again.'
            if ($null -ne $rebuilt) { return $rebuilt }
            $lease = Read-NSLease $NightshiftDir
            if ($null -eq $lease) {
                if ($Mode -eq 'hardhat') {
                    return New-NSShiftDecision -Status Fail -Session $Session -Message 'BLOCKED: the shift process lease became unreadable. Issue STOP from another session, then run Start again.'
                }
                return New-NSShiftDecision -Status Pass -Session $Session
            }
        }
        if ($null -ne $lease -and $lease.ProcessId -eq $ProcessId -and $Session.ProcessId -ne $ProcessId) {
            if (-not (Write-NSSession $NightshiftDir $Session.SessionId $Session.Transcript $ProcessId $ProcessStart $HostName)) {
                $rebuilt = Resolve-NSLeaseRecovery -NightshiftDir $NightshiftDir -SessionId $Session.SessionId -HostName $HostName `
                    -ProcessId $ProcessId -ProcessStart $ProcessStart -Mode $Mode -Session $Session `
                    -HardhatMessage 'BLOCKED: the reclaimed interactive process could not refresh .shift-session. Issue STOP from another session, then run Start again.'
                if ($null -ne $rebuilt) { return $rebuilt }
            }
            $Session = Read-NSSession $NightshiftDir
        }
    }
    return New-NSShiftDecision -Status Continue -Session $Session
}

function Resolve-NSShiftOwnership {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$SessionId = '',
        [AllowEmptyString()][string]$Transcript = '',
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$ProcessStart = '',
        [AllowEmptyString()][string]$Nonce = '',
        [AllowEmptyString()][string]$Generation = '',
        [bool]$Revival = $false,
        [Parameter(Mandatory = $true)][ValidateSet('hardhat', 'gate')][string]$Mode
    )
    $rebind = Resolve-NSShiftRebind -NightshiftDir $NightshiftDir -HostName $HostName `
        -SessionId $SessionId -Transcript $Transcript -ProcessId $ProcessId `
        -ProcessStart $ProcessStart -Nonce $Nonce -Generation $Generation `
        -Revival $Revival -Mode $Mode
    if ($rebind.Status -ne 'Continue') {
        return $rebind
    }
    return Resolve-NSShiftAuthorize -NightshiftDir $NightshiftDir -HostName $HostName `
        -SessionId $SessionId -ProcessId $ProcessId -ProcessStart $ProcessStart `
        -Nonce $Nonce -Generation $Generation -Revival $Revival -Mode $Mode `
        -Session $rebind.Session
}

function Write-NSReason {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Code,
        [AllowEmptyString()][string]$Detail = ''
    )
    $allowed = @(
        'completed', 'owner-stop', 'owner-disarm', 'stale-pid', 'invalid-session', 'exhausted-retry',
        'unknown-wedge', 'revived', 'stand-down', 'wrong-host', 'deadline',
        'clean-session-end', 'esc-standby', 'silent-standby', 'non-resumable-session',
        'unreadable-rules', 'fresh-fallback', 'unsupported-state', 'process-evidence-unavailable',
        'clock-out-failed', 'recovery-scope-unavailable', 'api-error', 'usage-limit', 'idle-after-limit',
        'install-pending', 'install-removed', 'install-mismatch', 'recovery-stuck', 'idle-stuck'
    )
    if ($Code -notin $allowed) {
        $Code = 'stand-down'
    }
    $Detail = ($Detail -replace '[\x00-\x1f]', '').TrimEnd()
    $null = Write-NSAtomicLines -Path (Get-NSLayoutPath $NightshiftDir 'watch-reason') -Lines @($Code, $Detail)
}

function Get-NSUnixTime {
    return [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
}

function Get-NSPulseEpoch {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'pulse'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) {
        return $null
    }
    try {
        $line = ([IO.File]::ReadAllLines($path) | Select-Object -First 1)
    }
    catch {
        return $null
    }
    if ([string]::IsNullOrWhiteSpace($line)) {
        return $null
    }
    $epoch = ($line -split ' ', 2)[0]
    if ($epoch -notmatch '^[0-9]+$') {
        return $null
    }
    return [long]$epoch
}

function Test-NSPulseFresh {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][int]$IntervalMinutes
    )
    $epoch = Get-NSPulseEpoch $NightshiftDir
    if ($null -eq $epoch) {
        return $false
    }
    $window = [long]$IntervalMinutes * 120
    return ((Get-NSUnixTime) - $epoch) -lt $window
}

function Test-NSPulseStale {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][int]$IntervalMinutes,
        [long]$Clock = 0
    )
    $window = [long]$IntervalMinutes * 120
    $now = Get-NSUnixTime
    $epoch = Get-NSPulseEpoch $NightshiftDir
    if ($null -ne $epoch) {
        return ($now - $epoch) -ge $window
    }
    $armed = Get-NSLayoutPath $NightshiftDir 'armed'
    if ((Test-Path -LiteralPath $armed -PathType Leaf) -and -not (Test-NSReparsePoint $armed)) {
        try {
            $Clock = [DateTimeOffset]::new((Get-Item -LiteralPath $armed).LastWriteTimeUtc).ToUnixTimeSeconds()
        }
        catch {
        }
    }
    if ($Clock -le 0) {
        $Clock = $now
    }
    return ($now - $Clock) -ge $window
}

# Get-NSCursorWorkerId <nightshift-dir> - the CLI chat id a Cursor revival runs under, or ''.
# Mirrors ns_cursor_worker_id.
function Get-NSCursorWorkerId {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'worker'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) { return '' }
    try { $id = [string]([IO.File]::ReadAllLines($path) | Select-Object -First 1) } catch { return '' }
    return $id.Trim()
}

# Write-NSCursorWorkerId <nightshift-dir> <id> - record the CLI chat id a Cursor revival runs under.
# Mirrors ns_cursor_worker_write.
function Write-NSCursorWorkerId {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$WorkerId)
    if ($WorkerId -match '[\r\n/\\]') { return $false }
    try { return (Write-NSAtomicLines -Path (Get-NSLayoutPath $NightshiftDir 'worker') -Lines @($WorkerId) -Private) }
    catch { return $false }
}

# The punch list moved under a Cursor worker: the shift ended, or a box is ticked.
# Mirrors ns_cursor_shift_moved.
function Test-NSCursorShiftMoved {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    if ((Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended)) {
        return $true
    }
    $punch = Get-NSLayoutPath $NightshiftDir 'punch-list'
    try {
        return ([int](Get-NSBoxCounts $punch).Ticked -gt 0)
    }
    catch {
        return $false
    }
}

# A recorded Cursor worker holds the shift only once a revival ran it: the lease carries a recovery
# nonce and the process that revival fenced the site for, and that process is still alive or the
# shift moved while the worker held it. Mirrors ns_cursor_worker_ran.
function Test-NSCursorWorkerRan {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if ([string]::IsNullOrEmpty((Get-NSCursorWorkerId $NightshiftDir))) { return $false }
    $lease = Read-NSLease $NightshiftDir
    if ($null -eq $lease -or $lease.HostName -ne 'cursor' `
        -or [string]::IsNullOrEmpty($lease.Nonce) -or [string]::IsNullOrEmpty([string]$lease.ProcessId)) {
        return $false
    }
    if (Test-NSLeasePidLive $NightshiftDir) { return $true }
    return (Test-NSCursorShiftMoved $NightshiftDir)
}

function Test-NSLeasePidLive {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $lease = Read-NSLease $NightshiftDir
    if ($null -eq $lease -or [string]::IsNullOrEmpty([string]$lease.ProcessId)) {
        return $false
    }
    return (Test-NSRecordedProcess $lease.ProcessId $lease.Start) -eq 'Alive'
}

# Get-NSWatchmanHookLast <ns> <host> - epoch of the newest hook-copies row for <host>, or 0.
# Mirrors ns_watchman_hook_last.
function Get-NSWatchmanHookLast {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$HostName)
    $copies = Get-NSLayoutPath $NightshiftDir 'hook-copies'
    $last = [long]0
    if ((Test-Path -LiteralPath $copies -PathType Leaf) -and -not (Test-NSReparsePoint $copies)) {
        foreach ($line in [IO.File]::ReadAllLines($copies)) {
            $f = $line.Split("`t")
            if ($f.Length -ge 2 -and $f[1] -ceq $HostName -and $f[0] -match '^[0-9]+$') { $last = [long]$f[0] }
        }
    }
    return $last
}

# Test-NSWatchmanHooksSilent <ns> <host> <since-epoch> <growth-seconds> - the transcript has been
# growing for at least 10 minutes and no hook of <host> has run for that stretch. <since> is the
# start of that growth. A run in the minute before <since> still counts as the worker's own. A hook
# that then goes quiet for 10 minutes counts as silent too. This never says the worker should stop.
# Mirrors ns_watchman_hooks_silent.
function Test-NSWatchmanHooksSilent {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$HostName,
          [long]$Since, [long]$GrowthSeconds)
    if ($Since -lt 0 -or $GrowthSeconds -lt 600) { return $false }
    $last = Get-NSWatchmanHookLast $NightshiftDir $HostName
    $now = Get-NSUnixTime
    if ($last -lt ($Since - 60)) { return $true }
    return ($last -lt ($now - 600))
}

# Get-NSWatchmanGrowthSpan - growth counts only while every sample is larger than the one before it.
# The first sample that grew opens the window at Now with span 0; each later sample that grew again
# keeps it. A sample that did not grow closes the window (Since 0). LastBytes below 0 means no sample.
function Get-NSWatchmanGrowthSpan {
    param([long]$LastBytes, [long]$Since, [long]$Bytes, [long]$Now)
    if ($LastBytes -lt 0 -or $Bytes -le $LastBytes) {
        return [pscustomobject]@{ Span = [long]0; Bytes = $Bytes; Since = [long]0 }
    }
    if ($Since -gt 0 -and $Now -ge $Since) {
        return [pscustomobject]@{ Span = [long]($Now - $Since); Bytes = $Bytes; Since = $Since }
    }
    return [pscustomobject]@{ Span = [long]0; Bytes = $Bytes; Since = $Now }
}

# The parking-lot phrase for a worker whose hooks are not running.
$script:NSHooksSilentMark = 'ran without Nightshift hooks'

function Get-NSHostHooksTrust {
    param([Parameter(Mandatory = $true)][string]$HostName)
    $fallback = 'Trust Nightshift hooks on this host and start the conversation again.'
    try {
        $trust = [string](Get-NSHostDescriptor $script:NSPluginRoot $HostName)['HOOKS_TRUST']
    }
    catch {
        return $fallback
    }
    if ([string]::IsNullOrEmpty($trust)) { return $fallback }
    return $trust
}

function Remove-NSWatchmanHooksNotice {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if (Test-NSLayoutKey $NightshiftDir 'parked') {
        $dir = ''
        try { $dir = Get-NSLayoutPath $NightshiftDir 'parked' } catch { $dir = '' }
        if ((-not [string]::IsNullOrEmpty($dir)) -and (Test-Path -LiteralPath $dir -PathType Container) -and -not (Test-NSReparsePoint $dir)) {
            Set-NSOpenDecisionsIgnored $NightshiftDir $script:NSHooksSilentMark
            return
        }
    }
    $lot = Get-NSLayoutPath $NightshiftDir 'parking-lot'
    if (-not (Test-Path -LiteralPath $lot -PathType Leaf) -or (Test-NSReparsePoint $lot)) { return }
    $mark = $script:NSHooksSilentMark
    $lines = @([IO.File]::ReadAllLines($lot))
    $hit = $false
    foreach ($line in $lines) {
        if ($line.Contains($mark)) { $hit = $true; break }
    }
    if (-not $hit) { return }
    $kept = New-Object System.Collections.Generic.List[string]
    foreach ($line in $lines) {
        if (-not $line.Contains($mark)) { $kept.Add($line) }
    }
    $utf8 = New-Object Text.UTF8Encoding($false)
    [IO.File]::WriteAllLines($lot, $kept.ToArray(), $utf8)
}

# Invoke-NSWatchmanHooksNotice <ns> <host> <since> <growth-seconds> - one shift-log line and one
# parking-lot note when the worker has been growing its transcript for 10 minutes with no hook.
# A hook in the last 10 minutes removes the note. It never stops the worker.
# Mirrors ns_watchman_hooks_notice.
function Invoke-NSWatchmanHooksNotice {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$HostName,
          [long]$Since, [long]$GrowthSeconds)
    $last = Get-NSWatchmanHookLast $NightshiftDir $HostName
    $now = Get-NSUnixTime
    if ($last -ge ($now - 600)) {
        Remove-NSWatchmanHooksNotice $NightshiftDir
        return
    }
    if (-not (Test-NSWatchmanHooksSilent -NightshiftDir $NightshiftDir -HostName $HostName -Since $Since -GrowthSeconds $GrowthSeconds)) {
        return
    }
    $lot = Get-NSParkingEntries $NightshiftDir
    if (-not [string]::IsNullOrEmpty($lot)) {
        # A notice that was cleared stays on record and does not count.
        foreach ($line in (Get-NSOpenEntries $lot $script:NSReviewDispositions)) {
            if ($line.Contains($script:NSHooksSilentMark)) { return }
        }
    }
    $trust = Get-NSHostHooksTrust $HostName
    Write-NSControlLog $NightshiftDir ('watchman: the worker has been active for 10 minutes and no Nightshift hook ran ' + [char]0x2014 + ' ' + $trust)
    Add-NSWatchmanNotice -NightshiftDir $NightshiftDir -Message ('The worker ' + $script:NSHooksSilentMark + ', so the gate, the guards and live receipts were off for that stretch. ' + $trust)
}

function Test-NSWatchmanRevivalProved {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [string]$Sentinel = '',
        [int]$IntervalMinutes = 0,
        [AllowEmptyString()]$OpenBefore = ''
    )
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    if ((Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended)) {
        return $true
    }
    $punch = Get-NSLayoutPath $NightshiftDir 'punch-list'
    $nowOpen = $null
    try { $nowOpen = [int](Get-NSBoxCounts $punch).Open } catch { $nowOpen = $null }
    if ($OpenBefore -match '^[0-9]+$' -and $null -ne $nowOpen -and $nowOpen -lt [int]$OpenBefore) {
        return $true
    }
    # A turn that ended at a usage limit, with nothing moved, is not proof: that revival failed.
    $session = Read-NSSession $NightshiftDir
    if ($null -ne $session -and (Test-NSLimitTurnEnded $session.HostName $session.Transcript)) {
        return $false
    }
    if (Test-NSPulseFresh $NightshiftDir $IntervalMinutes) { return $true }
    return (Test-NSLeasePidLive $NightshiftDir)
}

function Test-NSHardhatActive {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    # A conversation that belongs to none of several runs is still on a site where shifts run: it
    # stays under the shared rules and the control-file guard while any run is active.
    if ((Test-NSLayoutPerRun $NightshiftDir 'punch-list') -and (Get-NSLayoutRun $NightshiftDir).Length -eq 0) {
        foreach ($run in (Get-NSLayoutRuns $NightshiftDir)) {
            $saved = $env:NIGHTSHIFT_RUN
            $env:NIGHTSHIFT_RUN = $run
            try { if (Test-NSHardhatActive $NightshiftDir) { return $true } }
            finally { $env:NIGHTSHIFT_RUN = $saved }
        }
        return $false
    }
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    if ((Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended)) {
        return $false
    }
    $armed = Get-NSLayoutPath $NightshiftDir 'armed'
    if (-not (Test-Path -LiteralPath $armed -PathType Leaf)) {
        return $false
    }
    $punch = Get-NSLayoutPath $NightshiftDir 'punch-list'
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf)) {
        return $false
    }
    $stop = Get-NSLayoutPath $NightshiftDir 'stop'
    if ((Test-Path -LiteralPath $stop -PathType Leaf) -and -not (Test-NSReparsePoint $stop)) {
        return $true
    }
    # A punch list that exists but will not count keeps the site armed: only a readable
    # list with every box ticked takes the hardhat off.
    $counts = Get-NSBoxCounts $punch
    if (-not $counts.Readable) {
        return $true
    }
    return [int]$counts.Open -gt 0
}

function New-NSHandoffFenceResult {
    param(
        [string]$Action = 'refuse',
        [bool]$Duplicate = $false,
        [bool]$Fenced = $false,
        [bool]$Active = $false,
        [bool]$Takeover = $false,
        [int]$ExitCode = 2
    )
    return [pscustomobject]@{
        schemaVersion = 1
        kind = 'handoff-fence'
        priorOwnerFenced = $Fenced
        priorWorkerActive = $Active
        duplicateWorkerRejected = $Duplicate
        takeoverAllowed = $Takeover
        action = $Action
        twoActiveWorkersAllowed = $false
        ExitCode = $ExitCode
    }
}

function Test-NSHandoffFence {
    param(
        [string]$Project = '',
        [string]$NightshiftDir = ''
    )
    $ns = $NightshiftDir
    if ([string]::IsNullOrWhiteSpace($ns) -and -not [string]::IsNullOrWhiteSpace($Project)) {
        try {
            $ctx = Resolve-NSControlWorkspace $Project
            $ns = $ctx.NightshiftDir
        }
        catch {
            return (New-NSHandoffFenceResult -ExitCode 2)
        }
    }
    if ([string]::IsNullOrWhiteSpace($ns) -or -not (Test-Path -LiteralPath $ns -PathType Container) `
        -or (Test-NSReparsePoint $ns)) {
        return (New-NSHandoffFenceResult -ExitCode 2)
    }

    $lease = Read-NSLease $ns
    if ($null -eq $lease) {
        return (New-NSHandoffFenceResult -ExitCode 2)
    }

    $priorFenced = $false
    $priorActive = $false
    $duplicate = $false
    $sessionPath = Get-NSLayoutPath $ns 'session'
    $session = $null
    if ((Test-NSPathEntry $sessionPath)) {
        if (Test-NSReparsePoint $sessionPath) {
            return (New-NSHandoffFenceResult -ExitCode 2)
        }
        $session = Read-NSSession $ns
        if ($null -eq $session) {
            return (New-NSHandoffFenceResult -ExitCode 2)
        }
    }

    if ([string]::IsNullOrEmpty([string]$lease.ProcessId)) {
        $priorFenced = $true
    }
    else {
        $leaseState = Test-NSRecordedProcess $lease.ProcessId $lease.Start
        switch ($leaseState) {
            'Alive' { $priorActive = $true }
            'Dead' { $priorFenced = $true }
            default { return (New-NSHandoffFenceResult -ExitCode 2) }
        }
    }

    if ($null -ne $session -and -not [string]::IsNullOrEmpty([string]$session.ProcessId)) {
        $sessionState = Test-NSRecordedProcess $session.ProcessId $session.Start
        switch ($sessionState) {
            'Alive' {
                if (-not [string]::IsNullOrEmpty([string]$lease.ProcessId) `
                    -and [string]$session.ProcessId -ne [string]$lease.ProcessId) {
                    $duplicate = $true
                }
                $priorActive = $true
                $priorFenced = $false
            }
            'Dead' { }
            default { return (New-NSHandoffFenceResult -ExitCode 2) }
        }
    }

    if ((-not $priorActive) -and (-not $duplicate) -and $priorFenced) {
        return (New-NSHandoffFenceResult -Action proceed -Duplicate $duplicate -Fenced $priorFenced `
            -Active $priorActive -Takeover $true -ExitCode 0)
    }
    return (New-NSHandoffFenceResult -Action refuse -Duplicate $duplicate -Fenced $priorFenced `
        -Active $priorActive -Takeover $false -ExitCode 1)
}


function Get-NSStateVersion {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $kind = Get-NSStateKind $Workspace
    switch ($kind) {
        'absent' { return '' }
        'legacy' {
            $marker = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'state-version'
            if (-not (Test-Path -LiteralPath $marker -PathType Leaf)) { return '0' }
            return ([string]([IO.File]::ReadAllLines($marker) | Select-Object -First 1)).Trim()
        }
        'current' { return [string]$script:NSStateVersion }
        'future' {
            try {
                $raw = ([IO.File]::ReadAllLines((Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'state-version')) | Select-Object -First 1)
                return ([string]$raw).Trim()
            }
            catch {
                return ''
            }
        }
        default { return '' }
    }
}

# ---------------------------------------------------------------------------
# Moving a workspace's state into the current layout. Mirrors lib/migrate.sh, record for record.
#
# The layout table is the whole plan. Every file found at an earlier path of a key moves to that
# key's current path, whichever layout the workspace started in, so one routine serves a legacy
# workspace, a version-1 one, a move that was cut short and a folder somebody tidied by hand; a
# second run finds nothing to do. A later layout change adds rows to the table, never a step here.
#
# Get-NSMigrationPlan computes the plan and changes nothing; Invoke-NSMigrationApply performs it.
# Nothing is deleted or overwritten: a file moves only onto a path that is empty, a copy already
# there with the same bytes is left where it is, and a destination that holds anything else
# refuses the whole run by name. The state-version marker is written last, so a run that stops part
# way is finished by running it again. Links are written again, and so are old paths written as
# plain text in the punch list, the parking lot and the snag log.
#
# Callers: migrate-state, and Doctor and Setup to describe the move. Never a hook, Start, Status,
# Archive or recovery.
# ---------------------------------------------------------------------------

# Get-NSMigrationKeys - every key that names a file or directory, table order.
function Get-NSMigrationKeys {
    $keys = New-Object Collections.Generic.List[string]
    $seen = New-Object 'Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    foreach ($row in $script:NSLayoutRows) {
        if ($row.Kind -ceq 'field' -or $row.Kind -ceq 'retired' -or $row.Kind -ceq 'stray') { continue }
        if ($seen.Add($row.Key)) { $keys.Add($row.Key) }
    }
    return , $keys.ToArray()
}

# Get-NSMigrationConcrete <state-dir> <path> - a table path as this migration sees it: a file of one
# run names the run the move goes into, or, in a workspace of several runs, each run in turn. Empty
# when there is no run, so a check skips the row. Mirrors _ns_migrate_concrete.
function Get-NSMigrationConcrete {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$Path = '')
    if (-not $Path.StartsWith('runs/*/')) { return , @($Path) }
    if (-not [string]::IsNullOrEmpty($script:NSMigrateRun)) { return , @('runs/' + $script:NSMigrateRun + '/' + $Path.Substring(7)) }
    $out = New-Object Collections.Generic.List[string]
    if ($script:NSMigrateSeveral) {
        foreach ($r in (Get-NSLayoutRuns $NightshiftDir)) {
            $d = Get-NSLayoutRunDir $NightshiftDir $r
            if ($d.Length -gt 0) { $out.Add($d + '/' + $Path.Substring(7)) }
        }
    }
    return , $out.ToArray()
}

# Get-NSMigrationConcreteRows <state-dir> <key> - every path <key> has had, as this migration sees
# each one (see Get-NSMigrationConcrete), leaving out the rows of a run there is not.
function Get-NSMigrationConcreteRows {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Key)
    $out = New-Object Collections.Generic.List[string]
    foreach ($row in (Get-NSMigrationRows $Key)) {
        foreach ($p in (Get-NSMigrationConcrete $NightshiftDir $row)) {
            if ($p.Length -gt 0) { $out.Add($p) }
        }
    }
    return , $out.ToArray()
}

# Get-NSMigrationRows <key> - every path <key> has had, oldest first.
function Get-NSMigrationRows {
    param([Parameter(Mandatory = $true)][string]$Key)
    $paths = New-Object Collections.Generic.List[string]
    foreach ($row in $script:NSLayoutRows) {
        if ($row.Key -ceq $Key) { $paths.Add($row.Path) }
    }
    return , $paths.ToArray()
}

# Get-NSMigrationFieldKeys <kind> - the field or retired keys, table order.
function Get-NSMigrationFieldKeys {
    param([Parameter(Mandatory = $true)][string]$Kind)
    $keys = New-Object Collections.Generic.List[string]
    $seen = New-Object 'Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    foreach ($row in $script:NSLayoutRows) {
        if ($row.Kind -cne $Kind) { continue }
        if ($seen.Add($row.Key)) { $keys.Add($row.Key) }
    }
    return , $keys.ToArray()
}

# Get-NSMigrationNative <state-dir> <rel> - the absolute path of a /-separated relative path.
function Get-NSMigrationNative {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Relative
    )
    if ($Relative.Length -eq 0) { return $NightshiftDir }
    return (Join-NSPath $NightshiftDir ($Relative.Replace('/', [IO.Path]::DirectorySeparatorChar)))
}

# Test-NSMigrationFile <path> - a regular file, not a link.
function Test-NSMigrationFile {
    param([Parameter(Mandatory = $true)][string]$Path)
    return ((Test-Path -LiteralPath $Path -PathType Leaf) -and -not (Test-NSReparsePoint $Path))
}

# Get-NSMigrationParent <rel> - the directory part of a relative path, empty at the top.
function Get-NSMigrationParent {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Relative)
    $cut = $Relative.LastIndexOf('/')
    if ($cut -lt 0) { return '' }
    return $Relative.Substring(0, $cut)
}

# Get-NSMigrationChildren <path> - the names in a directory, ordinal order; none when unreadable.
function Get-NSMigrationChildren {
    param([Parameter(Mandatory = $true)][string]$Path)
    $names = New-Object Collections.Generic.List[string]
    try {
        foreach ($entry in [IO.Directory]::GetFileSystemEntries($Path)) {
            $names.Add([IO.Path]::GetFileName($entry))
        }
    }
    catch {
        return , @()
    }
    return , (Sort-NSOrdinal $names.ToArray())
}

# Test-NSMigrationDirectory <path> - a directory that is not a link, the kind a walk descends into.
function Test-NSMigrationDirectory {
    param([Parameter(Mandatory = $true)][string]$Path)
    return ((Test-Path -LiteralPath $Path -PathType Container) -and -not (Test-NSReparsePoint $Path))
}

# The run folder a move into a per-run layout fills in, set by Get-NSMigrationPlan; empty until then,
# and empty in a workspace whose runs/ already holds several runs, where NSMigrateSeveral is true.
$script:NSMigrateRun = ''
$script:NSMigrateSeveral = $false

# Get-NSMigrationCurrent <key> - <key>'s path in the current layout, relative, with the run folder
# this migration moves into written where the layout has runs/*/. Empty for a key the current layout
# does not have. Mirrors _ns_migrate_cur.
function Get-NSMigrationCurrent {
    param([Parameter(Mandatory = $true)][string]$Key)
    $rel = Get-NSLayoutRelativePathAt $script:NSLayoutVersion $Key
    if ($rel.StartsWith('runs/*/')) {
        $run = if ($script:NSMigrateRun.Length -gt 0) { $script:NSMigrateRun } else { '*' }
        $rel = 'runs/' + $run + '/' + $rel.Substring(7)
    }
    return $rel
}

# Get-NSMigrationRunName <workspace> - the run folder a workspace's live shift moves into: the only
# run folder when there is one, so a move cut short is finished in the same place; otherwise the name
# runs.layout gives the shift, from its punch-list title, its id and today's date. $null when runs/
# already holds several runs. Mirrors _ns_migrate_run_name.
function Get-NSMigrationRunName {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $ns = Join-Path $Workspace '.nightshift'
    $runs = Get-NSLayoutRuns $ns
    if ($runs.Count -gt 1) { return $null }
    if ($runs.Count -eq 1) { return $runs[0] }
    $title = ''
    foreach ($p in (Get-NSMigrationRows 'punch-list')) {
        if ($p.Length -eq 0 -or $p.Contains('*')) { continue }
        $native = Get-NSMigrationNative $ns $p
        if (Test-NSMigrationFile $native) {
            $title = Get-NSShiftName $native
            break
        }
    }
    $id = Get-NSEndedField $Workspace 'shiftId'
    return (Get-NSNamedBase -Layout (Get-NSRunsLayout $Workspace) -Date (Get-Date -Format 'yyyy-MM-dd') -ShiftId $id -Name $title)
}

# Test-NSMigrationClaimed <path> <key> <version> - true when <path> is the current path of a
# different key that this workspace's version already uses. A file there belongs to that key.
# A workspace still on an older layout has not grown the key, so the same path is still an
# earlier file of <key> and still moves. Mirrors _ns_migrate_claimed.
function Test-NSMigrationClaimed {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Relative,
        [Parameter(Mandatory = $true)][string]$Key,
        [Parameter(Mandatory = $true)][int]$Version
    )
    foreach ($other in (Get-NSMigrationKeys)) {
        if ($other -ceq $Key) { continue }
        $cur = Get-NSMigrationCurrent $other
        if ($cur -cne $Relative) { continue }
        $since = -1
        foreach ($row in $script:NSLayoutRows) {
            if ($row.Key -ceq $other -and $row.Since -le $script:NSLayoutVersion -and $row.Since -gt $since) {
                $since = $row.Since
            }
        }
        if ($since -ge 0 -and $Version -ge $since) { return $true }
    }
    return $false
}

# Test-NSMigrationCarried <moves> <from> <to> - whether a folder move already planned takes <from> to
# <to>: a file inside a folder that moves whole goes with it and needs no move of its own. Mirrors
# _ns_migrate_carried.
function Test-NSMigrationCarried {
    param($Moves, [Parameter(Mandatory = $true)][string]$From, [Parameter(Mandatory = $true)][string]$To)
    foreach ($line in $Moves) {
        $pair = ([string]$line).Split("`t")
        if ($pair.Count -ne 2) { continue }
        if ($From.StartsWith($pair[0] + '/', [StringComparison]::Ordinal) -and
            $To -ceq ($pair[1] + $From.Substring($pair[0].Length))) { return $true }
    }
    return $false
}

# Get-NSMigrationLanding <moves> <to> - the path whose planned move puts something at <to>: the
# source of a move to <to> itself, or the file a planned folder move carries there. Empty when no
# planned move reaches <to>. Mirrors _ns_migrate_landing.
function Get-NSMigrationLanding {
    param($Moves, [Parameter(Mandatory = $true)][string]$To)
    foreach ($line in $Moves) {
        $pair = ([string]$line).Split("`t")
        if ($pair.Count -ne 2) { continue }
        if ($To -ceq $pair[1]) { return $pair[0] }
        if ($To.StartsWith($pair[1] + '/', [StringComparison]::Ordinal)) { return ($pair[0] + $To.Substring($pair[1].Length)) }
    }
    return ''
}

# Get-NSMigrationCarryMap - every earlier path of every key, mapped to its current one: where a
# link written against any layout lands once each file is in its current place.
function Get-NSMigrationCarryMap {
    $carry = New-NSMigrationMap
    foreach ($key in (Get-NSMigrationKeys)) {
        $cur = Get-NSMigrationCurrent $key
        if ($cur.Length -eq 0 -or $cur.Contains('*')) { continue }
        foreach ($p in (Get-NSMigrationRows $key)) {
            if ($p.Length -gt 0 -and $p -cne $cur) { $carry[$p] = $cur }
        }
    }
    return , $carry
}

# Get-NSMigrationCanonical <state-dir> <rel> <carry> - a Markdown file with every relative link
# written as the state path it names, so a copy written from another directory reads the same.
function Get-NSMigrationCanonical {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Relative,
        [Parameter(Mandatory = $true)]$Carry
    )
    $context = [pscustomobject]@{
        Mode = 'canon'
        Dir = Get-NSMigrationParent $Relative
        OldDirs = @()
        Present = New-Object 'Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
        Carry = $Carry
        Root = $NightshiftDir
        TextPaths = $false
        Changes = New-Object Collections.Generic.List[string]
        PlainChanges = New-Object Collections.Generic.List[string]
    }
    return ((Convert-NSMigrationLinks $context (Read-NSMigrationLines (Get-NSMigrationNative $NightshiftDir $Relative))) -join "`n")
}

# Get-NSMigrationVerdict <state-dir> <from> <to> <carry> - how one earlier path meets its current
# path: move, same (its content is already there, a Markdown file's links read from where each copy
# sits), empty (an empty directory is left behind), or conflict.
function Get-NSMigrationVerdict {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$From,
        [Parameter(Mandatory = $true)][string]$To,
        [Parameter(Mandatory = $true)]$Carry
    )
    $parent = Get-NSMigrationParent $To
    while ($parent.Length -gt 0) {
        $native = Get-NSMigrationNative $NightshiftDir $parent
        if ((Test-NSPathEntry $native) -and -not (Test-NSMigrationDirectory $native)) { return 'conflict' }
        $parent = Get-NSMigrationParent $parent
    }
    $src = Get-NSMigrationNative $NightshiftDir $From
    $dst = Get-NSMigrationNative $NightshiftDir $To
    if (-not (Test-NSPathEntry $dst)) { return 'move' }
    if ((Test-NSMigrationFile $src) -and (Test-NSMigrationFile $dst)) {
        $a = [IO.File]::ReadAllBytes($src)
        $b = [IO.File]::ReadAllBytes($dst)
        if ($a.Length -eq $b.Length) {
            $same = $true
            for ($j = 0; $j -lt $a.Length; $j++) {
                if ($a[$j] -ne $b[$j]) { $same = $false; break }
            }
            if ($same) { return 'same' }
        }
        if ($From.EndsWith('.md', [StringComparison]::Ordinal) -and $To.EndsWith('.md', [StringComparison]::Ordinal) -and
            (Get-NSMigrationCanonical $NightshiftDir $From $Carry) -ceq (Get-NSMigrationCanonical $NightshiftDir $To $Carry)) {
            return 'same'
        }
        return 'conflict'
    }
    if ((Test-NSMigrationDirectory $src) -and (Test-Path -LiteralPath $dst -PathType Container)) {
        try {
            if (@([IO.Directory]::GetFileSystemEntries($src)).Count -eq 0) { return 'empty' }
        }
        catch {
            return 'conflict'
        }
    }
    return 'conflict'
}

# Get-NSMigrationLiveFile <state-dir> <key> - where a file key sits right now, relative: its current
# path when that exists, else the first earlier one that does. Empty when neither does.
function Get-NSMigrationLiveFile {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Key
    )
    $cur = Get-NSMigrationCurrent $Key
    if ($cur.Length -gt 0 -and (Test-NSPathEntry (Get-NSMigrationNative $NightshiftDir $cur))) { return $cur }
    foreach ($p in (Get-NSMigrationRows $Key)) {
        if ($p.Length -eq 0 -or $p -ceq $cur) { continue }
        if (Test-NSPathEntry (Get-NSMigrationNative $NightshiftDir $p)) { return $p }
    }
    return ''
}

# Read-NSMigrationJson <path> - the document as ordered maps; Readable is false when it is not JSON.
function Read-NSMigrationJson {
    param([Parameter(Mandatory = $true)][string]$Path)
    try {
        $text = $script:NSUtf8NoBom.GetString([IO.File]::ReadAllBytes($Path))
        if ($text.Trim().Length -eq 0) { return [pscustomobject]@{ Readable = $false; Doc = $null } }
        $doc = ConvertFrom-NSJsonText $text
    }
    catch {
        return [pscustomobject]@{ Readable = $false; Doc = $null }
    }
    return [pscustomobject]@{ Readable = $true; Doc = $doc }
}

$script:NSMigrationSchemaPrevious = Join-Path $PSScriptRoot 'rules-schema-previous.txt'
$script:NSMigrationRulesTemplate = Join-Path (Split-Path -Parent $PSScriptRoot) 'config/nightshift-rules-template.json'

# Get-NSMigrationSchemaRecord <ns> - a `schema` record when the rules file's $schema is a URL an
# earlier plugin wrote, before the schema moved; empty otherwise. The current URL is the template's.
function Get-NSMigrationSchemaRecord {
    param([Parameter(Mandatory = $true)][string]$Ns)
    $rel = Get-NSMigrationCurrent 'rules'
    if ($rel.Length -eq 0) { return '' }
    $path = Get-NSMigrationNative $Ns $rel
    if (-not (Test-NSMigrationFile $path)) { return '' }
    $state = Read-NSMigrationJson $path
    if (-not $state.Readable) { return '' }
    $cur = Get-NSMigrationJsonAt $state.Doc '$schema'
    if ($cur.Length -eq 0) { return '' }
    $template = Read-NSMigrationJson $script:NSMigrationRulesTemplate
    if (-not $template.Readable) { return '' }
    $want = (Get-NSMigrationJsonAt $template.Doc '$schema').Trim('"')
    if ($want.Length -eq 0) { return '' }
    foreach ($old in [IO.File]::ReadAllLines($script:NSMigrationSchemaPrevious)) {
        if ($old.Length -eq 0) { continue }
        if ($cur -ceq ('"' + $old + '"')) { return "schema`t$rel`t$old`t$want" }
    }
    return ''
}

# Get-NSMigrationJsonAt <doc> <dotted-path> - the compact canonical JSON of the value there, or empty
# when nothing is there.
function Get-NSMigrationJsonAt {
    param($Doc, [Parameter(Mandatory = $true)][string]$Path)
    $node = $Doc
    foreach ($part in $Path.Split('.')) {
        if (-not ($node -is [Collections.IDictionary]) -or -not $node.Contains($part)) { return '' }
        $node = $node[$part]
    }
    return (ConvertTo-NSCanonicalJson $node -Compact)
}

# Rename-NSMigrationJsonKey <doc> <from> <to> - a top-level key under a new name, with everything it
# held. An absent key changes nothing.
function Rename-NSMigrationJsonKey {
    param($Doc, [Parameter(Mandatory = $true)][string]$From, [Parameter(Mandatory = $true)][string]$To)
    if (-not ($Doc -is [Collections.IDictionary]) -or -not $Doc.Contains($From)) { return }
    $value = $Doc[$From]
    $Doc.Remove($From)
    $Doc[$To] = $value
}

# Remove-NSMigrationJsonKey <doc> <dotted-path> - the value there, and its name, are gone. An absent
# path changes nothing.
function Remove-NSMigrationJsonKey {
    param($Doc, [Parameter(Mandatory = $true)][string]$Path)
    $parts = $Path.Split('.')
    $node = $Doc
    for ($j = 0; $j -lt $parts.Count - 1; $j++) {
        if (-not ($node -is [Collections.IDictionary]) -or -not $node.Contains($parts[$j])) { return }
        $node = $node[$parts[$j]]
    }
    $leaf = $parts[$parts.Count - 1]
    if (($node -is [Collections.IDictionary]) -and $node.Contains($leaf)) { $node.Remove($leaf) }
}

# Write-NSMigrationJson <path> <doc> - the document sorted and indented, the way the owner reads it.
function Write-NSMigrationJson {
    param([Parameter(Mandatory = $true)][string]$Path, $Doc)
    $text = ConvertTo-NSCanonicalJson $Doc -Readable
    $null = Write-NSAtomicLines -Path $Path -Lines ($text.Split("`n"))
}

# Get-NSMigrationCarried <path> <moves> - where a path is once the moves are made: itself, or the new
# home of it or of the nearest directory above it.
function Get-NSMigrationCarried {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Path, [Parameter(Mandatory = $true)]$Moves)
    if ($Moves.ContainsKey($Path)) { return $Moves[$Path] }
    $q = $Path
    while (($cut = $q.LastIndexOf('/')) -ge 0) {
        $q = $q.Substring(0, $cut)
        if ($Moves.ContainsKey($q)) { return ($Moves[$q] + $Path.Substring($q.Length)) }
    }
    return $Path
}

function New-NSMigrationMap {
    return (New-Object 'Collections.Generic.Dictionary[string,string]' ([StringComparer]::Ordinal))
}

# Resolve-NSMigrationLink <base> <path> - a path relative to the state directory, from a link written
# against <base>. A `..` above the top is kept.
function Resolve-NSMigrationLink {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Base, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Path)
    $joined = if ($Base.Length -eq 0) { $Path } else { $Base + '/' + $Path }
    $out = New-Object Collections.Generic.List[string]
    foreach ($segment in $joined.Split('/')) {
        if ($segment.Length -eq 0 -or $segment -ceq '.') { continue }
        if ($segment -ceq '..' -and $out.Count -gt 0 -and $out[$out.Count - 1] -cne '..') {
            $out.RemoveAt($out.Count - 1)
            continue
        }
        $out.Add($segment)
    }
    return ($out -join '/')
}

# Get-NSMigrationRelative <from> <to> - <to> relative to the directory <from>, both relative to the
# state directory; <to> may climb out of it.
function Get-NSMigrationRelative {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$From, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$To)
    $fp = @()
    if ($From.Length -gt 0) { $fp = $From.Split('/') }
    $tp = @()
    if ($To.Length -gt 0) { $tp = $To.Split('/') }
    $common = 0
    while ($common -lt $fp.Count -and $common -lt $tp.Count -and $fp[$common] -ceq $tp[$common] -and $tp[$common] -cne '..') {
        $common++
    }
    $out = New-Object Text.StringBuilder
    for ($j = $common; $j -lt $fp.Count; $j++) { $null = $out.Append('../') }
    for ($j = $common; $j -lt $tp.Count; $j++) {
        $null = $out.Append($tp[$j])
        if ($j -lt $tp.Count - 1) { $null = $out.Append('/') }
    }
    return $out.ToString()
}

function Test-NSMigrationPresent {
    param([Parameter(Mandatory = $true)]$Context, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Path)
    if ($Path.Length -eq 0) { return $true }
    # Nothing outside the state directory moves, so a link that climbs out of it is checked on disk.
    if ($Path -ceq '..' -or $Path.StartsWith('../', [StringComparison]::Ordinal)) {
        return (Test-Path -LiteralPath (Get-NSMigrationNative $Context.Root $Path))
    }
    return $Context.Present.Contains($Path)
}

# Get-NSMigrationRepoint <context> <target> - a link target as it must read once the moves are made.
# One that still resolves is left exactly as written; one that does not is read against each
# directory the file may have been written in, carried through the moves, and written again
# relative to where the file sits now.
function Get-NSMigrationRepoint {
    param([Parameter(Mandatory = $true)]$Context, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Target)
    $hash = $Target.IndexOf('#')
    $path = $Target
    $frag = ''
    if ($hash -ge 0) {
        $path = $Target.Substring(0, $hash)
        $frag = $Target.Substring($hash)
    }
    if ($path.Length -eq 0) { return $Target }
    if ($path -cmatch '^[A-Za-z][A-Za-z0-9+.-]*:') { return $Target }
    if ($path.StartsWith('/', [StringComparison]::Ordinal)) { return $Target }
    $slash = ''
    if ($path.EndsWith('/', [StringComparison]::Ordinal)) {
        $slash = '/'
        $path = $path.Substring(0, $path.Length - 1)
    }
    if ($Context.Mode -ceq 'canon') { return ((Get-NSMigrationCarried (Resolve-NSMigrationLink $Context.Dir $path) $Context.Carry) + $slash + $frag) }
    if (Test-NSMigrationPresent $Context (Resolve-NSMigrationLink $Context.Dir $path)) { return $Target }
    foreach ($old in $Context.OldDirs) {
        $now = Get-NSMigrationCarried (Resolve-NSMigrationLink $old $path) $Context.Carry
        if (Test-NSMigrationPresent $Context $now) {
            $new = (Get-NSMigrationRelative $Context.Dir $now) + $slash + $frag
            $Context.Changes.Add($Target + "`t" + $new)
            return $new
        }
    }
    return $Target
}

# Test-NSMigrationPathChar <char> - a character that can sit inside a path token.
function Test-NSMigrationPathChar {
    param([Parameter(Mandatory = $true)][char]$Char)
    return ('ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_./#-' + '').IndexOf([string]$Char) -ge 0
}

# Test-NSMigrationPlainPath <context> <token> - whether a token names a file: an earlier layout path,
# a slash, or a suffix the layout uses. A heading mark alone does not.
function Test-NSMigrationPlainPath {
    param([Parameter(Mandatory = $true)]$Context, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Token)
    $path = $Token
    $hash = $Token.IndexOf('#')
    if ($hash -ge 0) { $path = $Token.Substring(0, $hash) }
    if ($path.Length -eq 0 -or $path -ceq '.' -or $path -ceq '..') { return $false }
    if ($Context.Carry.ContainsKey($path)) { return $true }
    if ($path.Contains('/')) { return $true }
    return ($path -cmatch '\.(md|jsonl|json|log|tsv|txt|yml|yaml)$')
}

# Get-NSMigrationTrimmedPath <token> - the token without a sentence's trailing period. `..` keeps its dots.
function Get-NSMigrationTrimmedPath {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Token)
    $n = $Token.Length
    while ($n -gt 0 -and $Token[$n - 1] -eq '.') {
        if ($n -ge 2 -and $Token[$n - 2] -eq '.') { break }
        $n--
    }
    return $Token.Substring(0, $n)
}

# Get-NSMigrationPlainRepoint <context> <token> - an old path written as plain text, read the way a
# link is. One that still resolves is left as written. One that moved is carried from a directory
# the file may have been written in. A change is recorded on the context. Mirrors plain_repoint.
function Get-NSMigrationPlainRepoint {
    param([Parameter(Mandatory = $true)]$Context, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Token)
    $hash = $Token.IndexOf('#')
    $path = $Token
    $frag = ''
    if ($hash -ge 0) {
        $path = $Token.Substring(0, $hash)
        $frag = $Token.Substring($hash)
    }
    if ($path.Length -eq 0 -or $path -ceq '.' -or $path -ceq '..') { return $Token }
    if ($path -cmatch '^[A-Za-z][A-Za-z0-9+.-]*:') { return $Token }
    if ($path.StartsWith('/', [StringComparison]::Ordinal)) { return $Token }
    if (Test-NSMigrationPresent $Context (Resolve-NSMigrationLink $Context.Dir $path)) { return $Token }
    foreach ($old in $Context.OldDirs) {
        $then = Resolve-NSMigrationLink $old $path
        $nowPath = Get-NSMigrationCarried $then $Context.Carry
        if ($nowPath -cne $then -and (Test-NSMigrationPresent $Context $nowPath)) {
            $rel = (Get-NSMigrationRelative $Context.Dir $nowPath) + $frag
            if ($rel.Length -eq 0 -or $rel -ceq $Token) { return $Token }
            $Context.PlainChanges.Add($Token + "`t" + $rel)
            return $rel
        }
    }
    return $Token
}

# Convert-NSMigrationPlainLine <context> <line> - the line with old layout paths written as plain
# text carried to where the file sits now. Link targets are left to the link pass. Runs only when
# the context names the punch list, the parking lot or the snag log. Mirrors plain_line.
function Convert-NSMigrationPlainLine {
    param([Parameter(Mandatory = $true)]$Context, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Line)
    if ($Context.Mode -ceq 'canon' -or -not $Context.TextPaths) { return $Line }
    $out = New-Object Text.StringBuilder
    $len = $Line.Length
    $i = 0
    while ($i -lt $len) {
        $ch = $Line[$i]
        if ($ch -ceq ']' -and $i + 1 -lt $len -and $Line[$i + 1] -ceq '(') {
            $depth = 1
            $stop = $i + 2
            while ($stop -lt $len -and $depth -gt 0) {
                if ($Line[$stop] -ceq '(') { $depth++ }
                elseif ($Line[$stop] -ceq ')') { $depth-- }
                if ($depth -eq 0) { break }
                $stop++
            }
            if ($depth -eq 0) {
                $null = $out.Append($Line.Substring($i, $stop - $i + 1))
                $i = $stop + 1
                continue
            }
        }
        $atBoundary = ($i -eq 0) -or -not (Test-NSMigrationPathChar $Line[$i - 1])
        if ($atBoundary -and (Test-NSMigrationPathChar $ch)) {
            $stop = $i
            while ($stop -lt $len -and (Test-NSMigrationPathChar $Line[$stop])) { $stop++ }
            $raw = $Line.Substring($i, $stop - $i)
            $trimmed = Get-NSMigrationTrimmedPath $raw
            if (Test-NSMigrationPlainPath $Context $trimmed) {
                $repl = Get-NSMigrationPlainRepoint $Context $trimmed
                $null = $out.Append($repl).Append($raw.Substring($trimmed.Length))
                $i = $stop
                continue
            }
        }
        $null = $out.Append($ch)
        $i++
    }
    return $out.ToString()
}

# Convert-NSMigrationLinkLine <context> <line> - one line with every eligible inline link repointed.
# Scanned character by character, so a code span or a stray bracket cannot make it rewrite something
# that is not a link.
function Convert-NSMigrationLinkLine {
    param([Parameter(Mandatory = $true)]$Context, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Line)
    $out = New-Object Text.StringBuilder
    $len = $Line.Length
    $i = 0
    while ($i -lt $len) {
        $ch = $Line[$i]
        if ($ch -ceq '`') {
            $tick = $i + 1
            while ($tick -lt $len -and $Line[$tick] -cne '`') { $tick++ }
            $end = [Math]::Min($tick, $len - 1)
            $null = $out.Append($Line.Substring($i, $end - $i + 1))
            $i = $tick + 1
            continue
        }
        if ($ch -ceq ']' -and $i + 1 -lt $len -and $Line[$i + 1] -ceq '(') {
            $depth = 1
            $stop = $i + 2
            while ($stop -lt $len -and $depth -gt 0) {
                if ($Line[$stop] -ceq '(') { $depth++ }
                elseif ($Line[$stop] -ceq ')') { $depth-- }
                if ($depth -eq 0) { break }
                $stop++
            }
            if ($depth -eq 0) {
                $target = $Line.Substring($i + 2, $stop - $i - 2)
                $null = $out.Append('](').Append((Get-NSMigrationRepoint $Context $target)).Append(')')
                $i = $stop + 1
                continue
            }
        }
        $null = $out.Append($ch)
        $i++
    }
    return $out.ToString()
}

# Convert-NSMigrationLinks <context> <lines> - the lines of one Markdown file with its relative links
# repointed; the changes land in the context. Only inline links and reference definitions with a
# relative target are read. A scheme, a leading slash and a bare fragment are left as written, as is
# everything inside a fenced code block. Mirrors lib/migrate-links.awk.
function Convert-NSMigrationLinks {
    param([Parameter(Mandatory = $true)]$Context, [Parameter(Mandatory = $true)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Lines)
    $result = New-Object Collections.Generic.List[string]
    $fence = $false
    foreach ($line in $Lines) {
        if ($line -cmatch '^[ \t\n\r\f\v]*(```|~~~)') {
            $fence = -not $fence
            $result.Add($line)
            continue
        }
        if ($fence) {
            $result.Add($line)
            continue
        }
        # A reference definition: [label]: target "optional title"
        $definition = [regex]::Match($line, '^[ \t]*\[[^\]]*\]:[ \t]*')
        if ($definition.Success -and $definition.Length -lt $line.Length) {
            $head = $line.Substring(0, $definition.Length)
            $rest = $line.Substring($definition.Length)
            $tail = ''
            $space = [regex]::Match($rest, '[ \t\n\r\f\v]')
            if ($space.Success) {
                $tail = $rest.Substring($space.Index)
                $rest = $rest.Substring(0, $space.Index)
            }
            $result.Add((Convert-NSMigrationPlainLine $Context $head) + (Get-NSMigrationRepoint $Context $rest) + (Convert-NSMigrationPlainLine $Context $tail))
            continue
        }
        $result.Add((Convert-NSMigrationPlainLine $Context (Convert-NSMigrationLinkLine $Context $line)))
    }
    return , $result.ToArray()
}

# Get-NSMigrationTree <state-dir> - every path under the state directory, relative, leaving out the
# receipts repository and never descending into a link.
function Get-NSMigrationTree {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $out = New-Object Collections.Generic.List[string]
    $pending = New-Object Collections.Generic.Queue[string]
    $pending.Enqueue('')
    while ($pending.Count -gt 0) {
        $rel = $pending.Dequeue()
        foreach ($name in (Get-NSMigrationChildren (Get-NSMigrationNative $NightshiftDir $rel))) {
            if ($name -ceq '.git') { continue }
            $child = if ($rel.Length -eq 0) { $name } else { $rel + '/' + $name }
            $out.Add($child)
            if (Test-NSMigrationDirectory (Get-NSMigrationNative $NightshiftDir $child)) { $pending.Enqueue($child) }
        }
    }
    return , $out.ToArray()
}

# Read-NSMigrationLines <path> - a file's lines as awk reads them: split at each newline, a last line
# without one still a line, every other byte kept.
function Read-NSMigrationLines {
    param([Parameter(Mandatory = $true)][string]$Path)
    $text = $script:NSUtf8NoBom.GetString([IO.File]::ReadAllBytes($Path))
    if ($text.Length -eq 0) { return , @() }
    $lines = $text.Split("`n")
    if ($text.EndsWith("`n", [StringComparison]::Ordinal)) { $lines = $lines[0..($lines.Count - 2)] }
    return , [string[]]$lines
}

# Get-NSMigrationLeftover <state-dir> <key> <cur> <version> - the first file found at an earlier path
# of a per-run key, outside runs/. In a workspace of several runs it has no single run to move into.
# Mirrors _ns_migrate_leftover.
function Get-NSMigrationLeftover {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Key,
        [Parameter(Mandatory = $true)][string]$Current,
        [Parameter(Mandatory = $true)][int]$Version
    )
    foreach ($p in (Get-NSMigrationRows $Key)) {
        if ($p.Length -eq 0 -or $p -ceq $Current -or $p.StartsWith('runs/')) { continue }
        $star = $p.IndexOf('*')
        $found = New-Object Collections.Generic.List[string]
        if ($star -ge 0) {
            $prefix = $p.Substring(0, $star)
            $suffix = $p.Substring($star + 1)
            $parent = Get-NSMigrationParent $prefix
            $lead = $prefix.Substring($prefix.LastIndexOf('/') + 1)
            foreach ($name in (Get-NSMigrationChildren (Get-NSMigrationNative $NightshiftDir $parent))) {
                if ($name.Length -le $lead.Length + $suffix.Length) { continue }
                if (-not $name.StartsWith($lead, [StringComparison]::Ordinal) -or -not $name.EndsWith($suffix, [StringComparison]::Ordinal)) { continue }
                if ($lead.Length -eq 0 -and $name.StartsWith('.', [StringComparison]::Ordinal)) { continue }
                $found.Add($(if ($parent.Length -eq 0) { $name } else { $parent + '/' + $name }))
            }
        }
        elseif (Test-NSPathEntry (Get-NSMigrationNative $NightshiftDir $p)) { $found.Add($p) }
        foreach ($rel in $found) {
            if (-not (Test-NSMigrationClaimed $rel $Key $Version)) { return $rel }
        }
    }
    return ''
}

# Get-NSMigrationPlanRecords <workspace> - a move record for each plan record still in staging whose
# plan has left it: into the live run its last `started` line names, or into the one archive folder
# that holds that run's filed page, plus a relink record for the run page that links to it. A record
# whose run has no single such folder stays, and is named. Mirrors _ns_migrate_plan_records.
function Get-NSMigrationPlanRecords {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $records = New-Object Collections.Generic.List[string]
    $ns = Join-Path $Workspace '.nightshift'
    $dir = Get-NSLayoutRelativePathAt $script:NSLayoutVersion 'plan-records'
    $to = Get-NSLayoutRelativePathAt $script:NSLayoutVersion 'run-plan-record'
    $plans = Get-NSLayoutRelativePathAt $script:NSLayoutVersion 'plans'
    $pageRel = Get-NSLayoutRelativePathAt $script:NSLayoutVersion 'run-page'
    if ($dir.Length -eq 0 -or $to.Length -eq 0 -or $plans.Length -eq 0 -or $pageRel.Length -eq 0) { return , $records.ToArray() }
    $native = Get-NSMigrationNative $ns $dir
    if (-not (Test-NSMigrationDirectory $native)) { return , $records.ToArray() }
    $root = Get-NSMigrationArchiveName $Workspace
    $rootInside = -not ($root.StartsWith('/') -or $root -ceq '..' -or $root.StartsWith('../') -or $root.Contains('/../') -or [IO.Path]::IsPathRooted($root))
    foreach ($name in (Get-NSMigrationChildren $native)) {
        if (-not $name.EndsWith('.md', [StringComparison]::Ordinal)) { continue }
        $file = Join-Path $native $name
        if (-not (Test-NSMigrationFile $file)) { continue }
        $key = $name.Substring(0, $name.Length - 3)
        # A plan still staged keeps its record beside it.
        if (Test-NSPathEntry (Get-NSMigrationNative $ns "$plans/$key.md")) { continue }
        $run = Get-NSPlanRecordRun $file
        if (-not (Test-NSRunName $run)) { continue }
        $rdir = Get-NSLayoutRunDir $ns $run
        if ($rdir.Length -gt 0 -and (Test-NSMigrationDirectory (Get-NSMigrationNative $ns $rdir))) {
            $dest = $rdir + '/' + $to.Substring(7)
            $page = $rdir + '/' + $pageRel.Substring(7)
        }
        else {
            $found = New-Object Collections.Generic.List[string]
            if ($rootInside) {
                foreach ($folder in (Get-NSMigrationChildren (Get-NSMigrationNative $ns $root))) {
                    $cand = "$root/$folder/runs/$run/" + $pageRel.Substring(7)
                    if (Test-NSMigrationFile (Get-NSMigrationNative $ns $cand)) { $found.Add($cand) }
                }
            }
            if ($found.Count -ne 1) {
                $records.Add("note`t$dir/$key.md stays: run $run has no single live or filed folder to take it")
                continue
            }
            $page = $found[0]
            $dest = (Get-NSMigrationParent $page) + '/' + $to.Substring(7)
        }
        $verdict = Get-NSMigrationVerdict $ns "$dir/$key.md" $dest (New-NSMigrationMap)
        if ($verdict -ceq 'same') { $records.Add("leave`t$dir/$key.md`t$dest`tsame"); continue }
        if ($verdict -cne 'move') { $records.Add("conflict`t$dir/$key.md`t$dest"); continue }
        $records.Add("move`t$dir/$key.md`t$dest")
        $pageNative = Get-NSMigrationNative $ns $page
        if (-not (Test-NSMigrationFile $pageNative)) { continue }
        $pageDir = Get-NSMigrationNative $ns (Get-NSMigrationParent $page)
        $old = ConvertTo-NSRelativeLink $pageDir $file
        if (([IO.File]::ReadAllText($pageNative)).Contains('](' + $old + ')')) {
            $records.Add("relink`t$page`t$old`t" + (ConvertTo-NSRelativeLink $pageDir (Get-NSMigrationNative $ns $dest)))
        }
    }
    return , $records.ToArray()
}

# Get-NSMigrationArchiveName <workspace> - the archive root, relative to the state directory.
function Get-NSMigrationArchiveName {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $name = ''
    # The policy read copies rules into the run directory. That copy is not part of the plan, so a
    # second migrate would change the tree. The value is the same either way.
    $script:NSRulesNoCopy = $true
    try {
        $name = [string](Get-NSPolicyGroupSetting $Workspace 'archive.root')['value']
    }
    catch {
        $name = ''
    }
    finally {
        $script:NSRulesNoCopy = $false
    }
    if ([string]::IsNullOrEmpty($name)) { $name = Get-NSMigrationCurrent 'archive' }
    return $name
}

# Invoke-NSMigrationLinks <workspace> <moves> <plan|apply> - the Markdown files under the state
# directory with a link that would not resolve once the moves are made. `plan` returns link
# records; `apply` rewrites each file in place, and throws when a write fails.
function Invoke-NSMigrationLinks {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$Moves,
        [Parameter(Mandatory = $true)][ValidateSet('plan', 'apply')][string]$Mode
    )
    $ns = Join-Path $Workspace '.nightshift'
    $records = New-Object Collections.Generic.List[string]
    $keys = Get-NSMigrationKeys
    # A link is carried by the table, not by this run's moves: every earlier path of a key reaches
    # its current one, so a run that finishes an interrupted one repoints what the first one moved.
    $carry = Get-NSMigrationCarryMap
    $moved = New-NSMigrationMap
    foreach ($pair in $Moves) {
        $fields = $pair.Split("`t")
        $moved[$fields[0]] = $fields[1]
    }
    # What exists once the moves are made: every path now, carried through the moves.
    $present = New-Object 'Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    $tree = Get-NSMigrationTree $ns
    foreach ($rel in $tree) {
        $now = Get-NSMigrationCarried $rel $moved
        $null = $present.Add($now)
        while ($now.Contains('/')) {
            $now = Get-NSMigrationParent $now
            $null = $present.Add($now)
        }
    }
    # A current layout keeps the short names its templates were written with. Plain text is rewritten
    # while the marker is still behind (including a run that already moved the file and stopped before
    # the marker), and when this run is moving the file.
    $behind = (Get-NSStateKind $Workspace) -cne 'current'
    $files = New-Object Collections.Generic.List[string]
    foreach ($rel in $tree) {
        if (-not $rel.EndsWith('.md', [StringComparison]::Ordinal)) { continue }
        if ($rel.EndsWith('.original.md', [StringComparison]::Ordinal)) { continue }
        if (-not (Test-NSMigrationFile (Get-NSMigrationNative $ns $rel))) { continue }
        $files.Add($rel)
    }
    foreach ($rel in (Sort-NSOrdinal $files.ToArray())) {
        $native = Get-NSMigrationNative $ns $rel
        $now = $rel
        if ($Mode -ceq 'plan') { $now = Get-NSMigrationCarried $rel $moved }
        $dir = Get-NSMigrationParent $now
        $olddirs = New-Object Collections.Generic.List[string]
        $olddirs.Add($dir)
        $was = Get-NSMigrationParent $rel
        if ($was -cne $dir) { $olddirs.Add($was) }
        # A file with a key may have been written in any directory an earlier layout gave it, and so
        # may a file inside a keyed folder (a receipt in receipts/): that folder's earlier paths hold it.
        foreach ($key in $keys) {
            $cur = Get-NSMigrationCurrent $key
            if ($cur.Length -eq 0) { continue }
            if ($now -ceq $cur) { $inside = '' }
            elseif ($now.StartsWith($cur + '/', [StringComparison]::Ordinal)) { $inside = $now.Substring($cur.Length) }
            else { continue }
            foreach ($p in (Get-NSMigrationRows $key)) {
                if ($p.Length -eq 0 -or $p.Contains('*')) { continue }
                $pdir = Get-NSMigrationParent ($p + $inside)
                if (-not $olddirs.Contains($pdir)) { $olddirs.Add($pdir) }
            }
        }
        # Only the three records the model reads as the shift's own notes: a path written in any
        # other file is prose the model brings up to date, not a rewrite this can make blindly.
        $textPaths = $false
        if ($behind -or ($rel -cne $now)) {
            foreach ($textKey in @('punch-list', 'parking-lot', 'snag-log')) {
                $textCur = Get-NSMigrationCurrent $textKey
                if ($textCur.Length -gt 0 -and $now -ceq $textCur) { $textPaths = $true }
            }
        }
        $context = [pscustomobject]@{
            Mode = 'rewrite'
            Dir = $dir
            OldDirs = $olddirs.ToArray()
            Present = $present
            Carry = $carry
            Root = $ns
            TextPaths = $textPaths
            Changes = New-Object Collections.Generic.List[string]
            PlainChanges = New-Object Collections.Generic.List[string]
        }
        $rewritten = Convert-NSMigrationLinks $context (Read-NSMigrationLines $native)
        if ($context.Changes.Count -eq 0 -and $context.PlainChanges.Count -eq 0) { continue }
        if ($Mode -ceq 'plan') {
            foreach ($change in $context.Changes) { $records.Add("link`t$now`t$change") }
            foreach ($change in $context.PlainChanges) { $records.Add("path`t$now`t$change") }
            continue
        }
        $null = Write-NSAtomicLines -Path $native -Lines $rewritten
    }
    return , $records.ToArray()
}

# Test-NSMigrationKnown <rel> <known-paths> - whether <rel> is a path some layout gives a key, or an
# instance of a family such as usage-*.
function Test-NSMigrationKnown {
    param([Parameter(Mandatory = $true)][string]$Relative, [Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$Known)
    foreach ($p in $Known) {
        if ($p.Contains('*')) {
            $star = $p.IndexOf('*')
            $prefix = $p.Substring(0, $star)
            $suffix = $p.Substring($star + 1)
            if ($Relative.Length -ge $prefix.Length + $suffix.Length -and
                $Relative.StartsWith($prefix, [StringComparison]::Ordinal) -and
                $Relative.EndsWith($suffix, [StringComparison]::Ordinal)) { return $true }
            continue
        }
        if ($Relative -ceq $p) { return $true }
    }
    return $false
}

# Get-NSMigrationPlan <workspace> - the plan as the records ns_migrate_plan prints, one string each,
# tab separated:
#   state <version>                  where the workspace starts
#   refuse <reason>                  the run cannot apply until this is resolved
#   move <from> <to>                 a rename onto an empty path
#   leave <from> <to> same|empty     already done: the same content, or an empty directory, stay put
#   conflict <from> <to> [why]       a destination that holds something else
#   rename <file> <from> <to>        a settings block that moves to its current name
#   drop <file> <from> <to>          an earlier block whose value is already under its current name
#   retire <file> <path>             a setting no version reads any more
#   link <file> <old> <new>          a relative link written again so it resolves
#   relink <file> <old> <new>        a link to a file this plan moves, written to its new place
#   path <file> <old> <new>          a plain-text path in the punch list, parking lot or snag log
#   ignore <file> <line>             a line the receipts repository needs to leave run/ out
#   unknown <path>                   something that is not a Nightshift file, left in place
#   stray <path>                     a file an earlier plugin wrote by mistake, left in place
#   note <text>                      what the owner should know about a move
#   marker <from> <to>               the state-version written last
# Code 0 planned - 2 no usable state directory.
function Get-NSMigrationPlan {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $records = New-Object Collections.Generic.List[string]
    $ns = Join-Path $Workspace '.nightshift'
    $kind = Get-NSStateKind $Workspace
    if ($kind -ceq 'absent') {
        $records.Add("refuse`tno .nightshift/ at $Workspace - run Setup first")
        return [pscustomobject]@{ Code = 2; Records = $records.ToArray() }
    }
    if ($kind -ceq 'future' -or $kind -ceq 'malformed') {
        $records.Add("refuse`t" + (Get-NSStateRefuseMessage $kind))
        return [pscustomobject]@{ Code = 2; Records = $records.ToArray() }
    }
    $records.Add("state`t" + (Get-NSStateVersion $Workspace))
    $script:NSMigrateRun = ''
    $script:NSMigrateSeveral = $false
    if ((Get-NSLayoutRelativePathAt $script:NSLayoutVersion 'punch-list').StartsWith('runs/*/')) {
        $runName = Get-NSMigrationRunName $Workspace
        if ($null -eq $runName) { $script:NSMigrateSeveral = $true }
        else { $script:NSMigrateRun = $runName }
    }

    # Nothing moves under a running shift, a live watchman or a held lock: each of them may be
    # writing to a path this is about to take away.
    foreach ($p in (Get-NSMigrationConcreteRows $ns 'armed')) {
        if (Test-Path -LiteralPath (Get-NSMigrationNative $ns $p) -PathType Leaf) {
            $records.Add("refuse`tthe shift is armed ($p) - clock out, or run Reset, first")
            break
        }
    }
    foreach ($p in (Get-NSMigrationConcreteRows $ns 'watchman')) {
        $native = Get-NSMigrationNative $ns $p
        if (-not (Test-NSMigrationFile $native)) { continue }
        $recordedOwner = Read-NSWatchmanPidFile $native
        $recorded = $recordedOwner.Pid
        $start = $recordedOwner.Start
        if ($recorded -cnotmatch '^[0-9]+$') { continue }
        # A process that cannot be looked at is treated as the watchman it may be.
        if ((Test-NSRecordedProcess $recorded $start) -in @('Alive', 'Unavailable')) {
            $records.Add("refuse`ta watchman is running (pid $recorded, $p) - stop it with Stop or Reset first")
        }
    }
    foreach ($key in @('lock', 'lease-lock')) {
        foreach ($p in (Get-NSMigrationConcreteRows $ns $key)) {
            if (Test-NSPathEntry (Get-NSMigrationNative $ns $p)) {
                $records.Add("refuse`ta lock is held ($p) - let the operation finish, or run Reset if nothing is running")
            }
        }
    }

    # Every file found at an earlier path of its key, bound for its current one.
    $carry = Get-NSMigrationCarryMap
    $moves = New-Object Collections.Generic.List[string]
    $stateVer = 0
    $stateText = [string](Get-NSStateVersion $Workspace)
    if ($stateText -cmatch '^[0-9]+$') { $stateVer = [int]$stateText }
    foreach ($key in (Get-NSMigrationKeys)) {
        $cur = Get-NSMigrationCurrent $key
        if ($cur.Length -eq 0) { continue }
        # Several runs leave no single run for a per-run file still at an earlier path: it stays, named.
        if ($script:NSMigrateSeveral -and $cur.StartsWith('runs/*/')) {
            $left = Get-NSMigrationLeftover $ns $key $cur $stateVer
            if ($left.Length -gt 0) { $records.Add("note`t$left stays: runs/ holds several runs, so it has no single run to move into") }
            continue
        }
        foreach ($p in (Get-NSMigrationRows $key)) {
            if ($p.Length -eq 0 -or $p -ceq $cur) { continue }
            $pairs = New-Object Collections.Generic.List[object]
            $star = $p.IndexOf('*')
            if ($star -ge 0) {
                $prefix = $p.Substring(0, $star)
                $suffix = $p.Substring($star + 1)
                $parent = Get-NSMigrationParent $prefix
                $lead = $prefix.Substring($prefix.LastIndexOf('/') + 1)
                $curStar = $cur.IndexOf('*')
                foreach ($name in (Get-NSMigrationChildren (Get-NSMigrationNative $ns $parent))) {
                    if ($name.Length -le $lead.Length + $suffix.Length) { continue }
                    if (-not $name.StartsWith($lead, [StringComparison]::Ordinal)) { continue }
                    if (-not $name.EndsWith($suffix, [StringComparison]::Ordinal)) { continue }
                    # A family's * never matches a leading dot, as a shell pattern would not.
                    if ($lead.Length -eq 0 -and $name.StartsWith('.', [StringComparison]::Ordinal)) { continue }
                    $inst = $name.Substring($lead.Length, $name.Length - $lead.Length - $suffix.Length)
                    $rel = if ($parent.Length -eq 0) { $name } else { $parent + '/' + $name }
                    $pairs.Add(@($rel, ($cur.Substring(0, $curStar) + $inst + $cur.Substring($curStar + 1))))
                }
            }
            elseif (Test-NSPathEntry (Get-NSMigrationNative $ns $p)) {
                $pairs.Add(@($p, $cur))
            }
            foreach ($pair in $pairs) {
                $from = $pair[0]
                $to = $pair[1]
                if (Test-NSMigrationClaimed $from $key $stateVer) { continue }
                if (Test-NSMigrationCarried $moves $from $to) { continue }
                # A destination an earlier planned move fills is judged against what will land there.
                $land = Get-NSMigrationLanding $moves $to
                if ($land.Length -eq 0) { $land = $to }
                $verdict = Get-NSMigrationVerdict $ns $from $land $carry
                switch -CaseSensitive ($verdict) {
                    'move' {
                        $records.Add("move`t$from`t$to")
                        $moves.Add("$from`t$to")
                    }
                    { $_ -ceq 'same' -or $_ -ceq 'empty' } { $records.Add("leave`t$from`t$to`t$verdict") }
                    default { $records.Add("conflict`t$from`t$to") }
                }
            }
        }
    }

    # Settings blocks under their current names, then settings no version reads. The document is
    # read wherever it sits now and judged as it will be once the renames are made.
    $docs = @{}
    foreach ($fkey in (Get-NSMigrationFieldKeys 'field')) {
        $rows = Get-NSMigrationRows $fkey
        $fcur = $rows[$rows.Count - 1]
        $file = $fcur.Substring(0, $fcur.IndexOf('#'))
        $newv = $fcur.Substring($fcur.IndexOf('#') + 1)
        $rel = Get-NSMigrationLiveFile $ns $file
        if ($rel.Length -eq 0 -or -not (Test-NSMigrationFile (Get-NSMigrationNative $ns $rel))) { continue }
        $to = Get-NSMigrationCurrent $file
        if (-not $docs.ContainsKey($file)) { $docs[$file] = Read-NSMigrationJson (Get-NSMigrationNative $ns $rel) }
        $state = $docs[$file]
        if (-not $state.Readable) {
            $records.Add("conflict`t$rel`t$to`tis not readable JSON, so its settings cannot be checked")
            continue
        }
        for ($j = 0; $j -lt $rows.Count - 1; $j++) {
            $oldv = $rows[$j].Substring($rows[$j].IndexOf('#') + 1)
            $oldValue = Get-NSMigrationJsonAt $state.Doc $oldv
            if ($oldValue.Length -eq 0) { continue }
            $newValue = Get-NSMigrationJsonAt $state.Doc $newv
            if ($newValue.Length -eq 0) {
                $records.Add("rename`t$to`t$oldv`t$newv")
                Rename-NSMigrationJsonKey $state.Doc $oldv $newv
            }
            elseif ($oldValue -ceq $newValue) {
                $records.Add("drop`t$to`t$oldv`t$newv")
                Remove-NSMigrationJsonKey $state.Doc $oldv
            }
            else {
                $records.Add("conflict`t$rel`t$to`tholds both $oldv and $newv with different values")
            }
        }
    }
    foreach ($rkey in (Get-NSMigrationFieldKeys 'retired')) {
        foreach ($line in (Get-NSMigrationRows $rkey)) {
            $file = $line.Substring(0, $line.IndexOf('#'))
            $path = $line.Substring($line.IndexOf('#') + 1)
            if (-not $docs.ContainsKey($file)) {
                $rel = Get-NSMigrationLiveFile $ns $file
                if ($rel.Length -eq 0 -or -not (Test-NSMigrationFile (Get-NSMigrationNative $ns $rel))) { continue }
                $docs[$file] = Read-NSMigrationJson (Get-NSMigrationNative $ns $rel)
            }
            $state = $docs[$file]
            if (-not $state.Readable) { continue }
            if ((Get-NSMigrationJsonAt $state.Doc $path).Length -eq 0) { continue }
            $records.Add("retire`t" + (Get-NSMigrationCurrent $file) + "`t$path")
        }
    }

    # Links that would stop resolving once the moves are made, written again so they do, and old
    # paths written as plain text in the punch list, the parking lot and the snag log.
    foreach ($record in (Invoke-NSMigrationLinks $Workspace $moves.ToArray() 'plan')) { $records.Add($record) }

    # A plan record left in staging by a run that took its plan with it joins that run.
    foreach ($record in (Get-NSMigrationPlanRecords $Workspace)) { $records.Add($record) }

    # The receipts repository leaves the runtime's directory out, as Setup writes it: anchored, so
    # the run records filed under each archive folder stay in.
    $run = Get-NSMigrationCurrent 'run'
    $ignoreRel = Get-NSMigrationCurrent 'gitignore'
    $ignore = Get-NSMigrationNative $ns $ignoreRel
    if ($run.Length -gt 0 -and (Test-NSMigrationFile $ignore) -and
        -not ((Read-NSMigrationLines $ignore) -ccontains ('/' + $run + '/'))) {
        $records.Add("ignore`t$ignoreRel`t/$run/")
    }

    # A rules file written before the schema moved points its $schema at the old URL; it is written
    # again so an editor keeps validating the file.
    $schemaRecord = Get-NSMigrationSchemaRecord $ns
    if ($schemaRecord.Length -gt 0) { $records.Add($schemaRecord) }

    # Anything this layout has no name for stays where it is, and is named so nothing is a surprise.
    $archiveRoot = Get-NSMigrationArchiveName $Workspace
    $known = New-Object Collections.Generic.List[string]
    $groups = New-Object Collections.Generic.List[string]
    $strays = New-Object Collections.Generic.List[string]
    foreach ($row in $script:NSLayoutRows) {
        if ($row.Kind -ceq 'field' -or $row.Kind -ceq 'retired') { continue }
        if ($row.Kind -ceq 'stray') { $strays.Add($row.Path); continue }
        $known.Add($row.Path)
        if ($row.Kind -ceq 'group') { $groups.Add($row.Path) }
    }
    foreach ($name in (Get-NSMigrationChildren $ns)) {
        if ($name -ceq $archiveRoot) { continue }
        if (Test-NSMigrationKnown $name $strays.ToArray()) {
            $records.Add("stray`t$name")
            continue
        }
        if (-not (Test-NSMigrationKnown $name $known.ToArray())) {
            $records.Add("unknown`t$name")
            continue
        }
        # A folder that holds only other keys: anything else inside it is named too.
        if ((Test-NSMigrationDirectory (Get-NSMigrationNative $ns $name)) -and $groups.Contains($name)) {
            foreach ($child in (Get-NSMigrationChildren (Get-NSMigrationNative $ns $name))) {
                if (-not (Test-NSMigrationKnown "$name/$child" $known.ToArray())) { $records.Add("unknown`t$name/$child") }
            }
        }
    }

    $scheduled = Get-NSMigrationCurrent 'scheduled-log'
    foreach ($pair in $moves) {
        if ($pair.Split("`t")[1] -ceq $scheduled) {
            $records.Add("note`ta schedule registered before this move still appends to scheduled.log; print it again with Schedule")
            break
        }
    }
    $repo = Get-NSMigrationNative $ns (Get-NSMigrationCurrent 'receipts-repo')
    if ((Test-Path -LiteralPath $repo -PathType Container) -and $moves.Count -gt 0) {
        $records.Add("note`tthe receipts repository shows each move once you commit; run/ is left out of it from now on")
    }
    if ($kind -ceq 'legacy') {
        $records.Add("marker`t" + (Get-NSStateVersion $Workspace) + "`t$script:NSStateVersion")
    }
    return [pscustomobject]@{ Code = 0; Records = $records.ToArray() }
}

# Get-NSMigrationField <fields> <index> - one field of a record, empty past its end.
function Get-NSMigrationField {
    param([Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$Fields, [Parameter(Mandatory = $true)][int]$Index)
    if ($Index -lt $Fields.Count) { return $Fields[$Index] }
    return ''
}

# Format-NSMigrationPlan <preview|apply> <records> - the plan as lines an owner reads, the same
# lines ns_migrate_render prints.
function Format-NSMigrationPlan {
    param(
        [Parameter(Mandatory = $true)][ValidateSet('preview', 'apply')][string]$Mode,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$Records
    )
    $lines = New-Object Collections.Generic.List[string]
    $refused = $false
    $conflict = $false
    $n = 0
    foreach ($record in $Records) {
        $f = $record.Split("`t")
        $a = Get-NSMigrationField $f 1
        $b = Get-NSMigrationField $f 2
        $c = Get-NSMigrationField $f 3
        switch -CaseSensitive ($f[0]) {
            'refuse' { $lines.Add("  refuse    $a"); $refused = $true }
            'move' { $lines.Add("  move      $a -> $b"); $n++ }
            'leave' {
                if ($c -ceq 'same') { $lines.Add("  leave     $a (the same content is already at $b)") }
                else { $lines.Add("  leave     $a/ (empty; $b/ is already there)") }
            }
            'conflict' {
                if ($c.Length -gt 0) { $lines.Add("  conflict  $a $c") }
                else { $lines.Add("  conflict  $a and $b are both there and differ - keep one by hand") }
                $conflict = $true
            }
            'rename' { $lines.Add("  rename    ${a}: $b -> $c"); $n++ }
            'drop' { $lines.Add("  drop      ${a}: $b (the same value is already under $c)"); $n++ }
            'retire' { $lines.Add("  retire    ${a}: $b (no version reads it)"); $n++ }
            { $_ -ceq 'link' -or $_ -ceq 'relink' } { $lines.Add("  link      ${a}: $b -> $c"); $n++ }
            'path' { $lines.Add("  path      ${a}: $b -> $c"); $n++ }
            'ignore' { $lines.Add("  ignore    ${a}: add $b"); $n++ }
            'schema' { $lines.Add("  schema    ${a}: `$schema -> $c"); $n++ }
            'unknown' { $lines.Add("  unknown   $a (no Nightshift file has this name; left in place)") }
            'stray' { $lines.Add("  stray     $a (an earlier Setup copied a template here and nothing reads it; left in place, safe to delete)") }
            'note' { $lines.Add("  note      $a") }
            'marker' { $lines.Add("  marker    state-version $a -> $b"); $n++ }
        }
    }
    if ($refused -or $conflict) {
        $lines.Add('Refused - nothing was changed.')
    }
    elseif ($Mode -ceq 'apply') {
        $lines.Add('Applied. Nothing was deleted or overwritten.')
    }
    elseif ($n -eq 0) {
        $lines.Add('Every file is where the current layout keeps it; nothing to do.')
    }
    else {
        $lines.Add('Preview only - nothing was changed. Run it again with -Apply to make these changes; nothing is deleted or overwritten.')
    }
    return , $lines.ToArray()
}

# Get-NSMigrationOffer <records> <preview-command> - the move a plan makes, in one line for Doctor
# and Setup: each file with its old and new path, what else it changes, and the command that
# previews it. Empty when the plan changes nothing.
function Get-NSMigrationOffer {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$Records,
        [Parameter(Mandatory = $true)][string]$Command
    )
    $moves = New-Object Collections.Generic.List[string]
    $other = ''
    $settings = 0
    $links = 0
    $paths = 0
    $marker = ''
    $n = 0
    foreach ($record in $Records) {
        $f = $record.Split("`t")
        $a = Get-NSMigrationField $f 1
        $b = Get-NSMigrationField $f 2
        $c = Get-NSMigrationField $f 3
        switch -CaseSensitive ($f[0]) {
            'move' { $moves.Add("$a -> $b"); $n++ }
            'rename' { $other += "; $a $b -> $c"; $n++ }
            'drop' { $settings++; $n++ }
            'retire' { $settings++; $n++ }
            { $_ -ceq 'link' -or $_ -ceq 'relink' } { $links++; $n++ }
            'path' { $paths++; $n++ }
            'ignore' { $other += "; $a leaves $b out"; $n++ }
            'schema' { $other += "; $a `$schema -> $c"; $n++ }
            'marker' { $marker = "; state-version $a -> $b"; $n++ }
        }
    }
    if ($n -eq 0) { return '' }
    $out = "move the state files into layout $script:NSStateVersion"
    if ($moves.Count -gt 0) { $out += ': ' + ($moves -join ', ') }
    $out += $other
    if ($settings -gt 0) { $out += "; $settings retired setting" + $(if ($settings -eq 1) { '' } else { 's' }) + ' removed' }
    if ($links -gt 0) { $out += "; $links link" + $(if ($links -eq 1) { '' } else { 's' }) + ' written again so they still resolve' }
    if ($paths -gt 0) { $out += "; $paths plain-text path" + $(if ($paths -eq 1) { '' } else { 's' }) + ' written again' }
    $out += $marker + "; nothing is deleted or overwritten. Preview it with $Command, then run it again with -Apply"
    return $out
}

# Invoke-NSMigrationApply <workspace> <records> - perform a plan Get-NSMigrationPlan returned. The
# caller has checked it holds no refuse or conflict record.
# Return: 0 done - 3 a move or write failed (whatever finished stands; running it again completes it)
function Invoke-NSMigrationApply {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$Records
    )
    $ns = Join-Path $Workspace '.nightshift'
    try {
        foreach ($record in $Records) {
            $f = $record.Split("`t")
            if ($f[0] -cne 'move') { continue }
            $src = Get-NSMigrationNative $ns $f[1]
            $dst = Get-NSMigrationNative $ns $f[2]
            if (Test-NSPathEntry $dst) { return 3 }
            $parent = Get-NSMigrationParent $f[2]
            if ($parent.Length -gt 0) { $null = [IO.Directory]::CreateDirectory((Get-NSMigrationNative $ns $parent)) }
            # A rename, file or directory alike, so nothing is ever half copied.
            if (([IO.File]::GetAttributes($src) -band [IO.FileAttributes]::Directory) -ne 0) {
                [IO.Directory]::Move($src, $dst)
            }
            else {
                [IO.File]::Move($src, $dst)
            }
        }
        foreach ($record in $Records) {
            $f = $record.Split("`t")
            if ($f[0] -cne 'relink') { continue }
            $path = Get-NSMigrationNative $ns $f[1]
            $text = $script:NSUtf8NoBom.GetString([IO.File]::ReadAllBytes($path))
            $text = $text.Replace('](' + $f[2] + ')', '](' + $f[3] + ')')
            [IO.File]::WriteAllBytes($path, $script:NSUtf8NoBom.GetBytes($text))
        }
        foreach ($record in $Records) {
            $f = $record.Split("`t")
            if ($f[0] -cne 'rename' -and $f[0] -cne 'drop' -and $f[0] -cne 'retire') { continue }
            $path = Get-NSMigrationNative $ns $f[1]
            $state = Read-NSMigrationJson $path
            if (-not $state.Readable) { return 3 }
            if ($f[0] -ceq 'rename') { Rename-NSMigrationJsonKey $state.Doc $f[2] $f[3] }
            else { Remove-NSMigrationJsonKey $state.Doc $f[2] }
            Write-NSMigrationJson $path $state.Doc
        }
        if (@($Records | Where-Object {
                $_.StartsWith("link`t", [StringComparison]::Ordinal) -or $_.StartsWith("path`t", [StringComparison]::Ordinal)
            }).Count -gt 0) {
            $null = Invoke-NSMigrationLinks $Workspace @() 'apply'
        }
        foreach ($record in $Records) {
            $f = $record.Split("`t")
            if ($f[0] -cne 'ignore') { continue }
            $path = Get-NSMigrationNative $ns $f[1]
            $bytes = [IO.File]::ReadAllBytes($path)
            $text = $f[2] + "`n"
            # A last line without its newline would otherwise run into the one added.
            if ($bytes.Length -gt 0 -and $bytes[$bytes.Length - 1] -ne 10) { $text = "`n" + $text }
            [IO.File]::AppendAllText($path, $text, $script:NSUtf8NoBom)
        }
        foreach ($record in $Records) {
            $f = $record.Split("`t")
            if ($f[0] -cne 'schema') { continue }
            # Only the URL changes, in place, so the owner's layout of the file stands.
            $path = Get-NSMigrationNative $ns $f[1]
            $text = $script:NSUtf8NoBom.GetString([IO.File]::ReadAllBytes($path))
            $old = '"' + $f[2] + '"'
            $at = $text.IndexOf($old, [StringComparison]::Ordinal)
            if ($at -lt 0) { return 3 }
            $text = $text.Substring(0, $at) + '"' + $f[3] + '"' + $text.Substring($at + $old.Length)
            [IO.File]::WriteAllBytes($path, $script:NSUtf8NoBom.GetBytes($text))
        }
        foreach ($record in $Records) {
            $f = $record.Split("`t")
            if ($f[0] -cne 'marker') { continue }
            $null = Write-NSAtomicLines -Path (Get-NSMigrationNative $ns (Get-NSMigrationCurrent 'state-version')) -Lines @($f[2])
        }
    }
    catch {
        return 3
    }
    return 0
}

function Get-NSReasonCode {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'watch-reason'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        return ''
    }
    try {
        $line = ([IO.File]::ReadAllLines($path) | Select-Object -First 1)
        return (([string]$line) -replace '\s', '')
    }
    catch {
        return ''
    }
}

function Get-NSReasonDetail {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'watch-reason'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        return ''
    }
    try {
        $lines = @([IO.File]::ReadAllLines($path))
        if ($lines.Count -lt 2) { return '' }
        return ([string]$lines[1]).Trim()
    }
    catch {
        return ''
    }
}

function Get-NSReasonLabel {
    param([AllowEmptyString()][string]$Code)
    switch ($Code) {
        'completed' { return 'shift completed' }
        'owner-stop' { return 'owner stop-work order' }
        'owner-disarm' { return 'shift disarmed - the armed marker is gone' }
        'stale-pid' { return 'recorded process is stale' }
        'invalid-session' { return 'session identity is missing or unreadable' }
        'exhausted-retry' { return 'revival retries exhausted this wake' }
        'unknown-wedge' { return 'session looks wedged without a verified error signature' }
        'revived' { return 'session revived into its own conversation' }
        'stand-down' { return 'watchman stood down' }
        'wrong-host' { return 'watchman stood down - shift belongs to another host' }
        'deadline' { return 'quitting time passed' }
        'clean-session-end' { return 'owner closed the session' }
        'esc-standby' { return 'standing by - owner interrupt in the transcript' }
        'silent-standby' { return 'standing by - session alive and quiet' }
        'api-error' { return 'session stopped on an API error - reviving' }
        'usage-limit' { return 'waiting for the usage limit to reset' }
        'idle-after-limit' { return 'conversation idle after a usage limit' }
        'non-resumable-session' { return 'recorded Codex identity cannot be resumed' }
        'unreadable-rules' { return 'rules file missing or incomplete' }
        'fresh-fallback' { return 'fresh session - punch list is the handover' }
        'unsupported-state' { return 'workspace state-version is unsupported' }
        'recovery-scope-unavailable' { return 'recorded launch scope cannot be requested on this host' }
        'process-evidence-unavailable' { return 'process evidence is unavailable' }
        'clock-out-failed' { return 'terminal clock-out failed without releasing the shift' }
        'install-pending' { return ('plugin install missing ' + [char]0x2014 + ' confirming on the next wake') }
        'install-removed' { return ('watchman stood down ' + [char]0x2014 + ' no current plugin install') }
        'install-mismatch' { return ('watchman stood down ' + [char]0x2014 + ' the hooks copy of the plugin cannot be used') }
        'recovery-stuck' { return ('unattended revival is stuck ' + [char]0x2014 + ' recorded scope cannot be restored') }
        'idle-stuck' { return ('idle worker revival is stuck ' + [char]0x2014 + ' two recoveries failed') }
        default { return 'unknown watchman outcome' }
    }
}

function Get-NSRetentionDays {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][ValidateSet('runtimeLogDays', 'archiveDays')][string]$Key
    )
    $envName = if ($Key -eq 'runtimeLogDays') {
        'NIGHTSHIFT_RETENTION_RUNTIME_LOG_DAYS'
    }
    else {
        'NIGHTSHIFT_RETENTION_ARCHIVE_DAYS'
    }
    $override = [Environment]::GetEnvironmentVariable($envName)
    if ($override -match '^[0-9]+$') {
        return [int]$override
    }
    $rules = Get-NSRulesObject $Workspace
    if ($null -eq $rules) {
        return 0
    }
    $retention = $rules.PSObject.Properties['retention']
    if ($null -eq $retention -or $null -eq $retention.Value) {
        return 0
    }
    $property = $retention.Value.PSObject.Properties[$Key]
    if ($null -eq $property -or $null -eq $property.Value) {
        return 0
    }
    $raw = [string]$property.Value
    if ($raw -notmatch '^[0-9]+$') {
        return 0
    }
    return [int]$raw
}

function Resolve-NSUnderNightshift {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Relative
    )
    if ([string]::IsNullOrEmpty($Relative) -or $Relative.Contains('..') `
        -or [IO.Path]::IsPathRooted($Relative)) {
        return $null
    }
    $ns = Join-Path $Workspace '.nightshift'
    try {
        $root = Resolve-NSCanonicalPath $ns
    }
    catch {
        return $null
    }
    $candidate = Join-Path $ns ($Relative -replace '/', [string][IO.Path]::DirectorySeparatorChar)
    if (-not (Test-NSPathEntry $candidate) -or (Test-NSReparsePoint $candidate)) {
        return $null
    }
    try {
        $canon = Resolve-NSCanonicalPath $candidate
    }
    catch {
        return $null
    }
    $prefix = $root.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
    if ($canon.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
        return $canon
    }
    return $null
}

function Test-NSArchiveHasOpenWork {
    param([Parameter(Mandatory = $true)][string]$Directory)
    if (-not (Test-Path -LiteralPath $Directory -PathType Container)) {
        return $false
    }
    $armed = Join-Path $Directory '.shift-armed'
    if ((Test-NSPathEntry $armed)) {
        return $true
    }
    # A folder a shift claimed holds a copy of its list as it ended, whose open items stayed live;
    # only a page filed by an older version, without that claim, can hold work nothing else has.
    if ((Get-NSArchiveFolderOwner $Directory) -cne '') { return $false }
    foreach ($file in @(Get-ChildItem -LiteralPath $Directory -File -Force -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            continue
        }
        if ($file.Name -in @('punch-list.md', 'shipped.md')) {
            $counts = Get-NSBoxCounts $file.FullName
            if ($counts.Open -gt 0) {
                return $true
            }
        }
    }
    return $false
}

function Get-NSRetentionEligible {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $ns = Join-Path $Workspace '.nightshift'
    $rows = [Collections.Generic.List[psobject]]::new()
    if (-not (Test-Path -LiteralPath $ns -PathType Container)) {
        return @($rows)
    }
    $now = [DateTime]::UtcNow
    $logDays = Get-NSRetentionDays $Workspace 'runtimeLogDays'
    $archDays = Get-NSRetentionDays $Workspace 'archiveDays'

    if ($logDays -gt 0) {
        $logRel = Get-NSLayoutRelativePath $ns 'scheduled-log'
        $logPath = Resolve-NSUnderNightshift $Workspace $logRel
        if (-not [string]::IsNullOrEmpty($logPath) -and (Test-Path -LiteralPath $logPath -PathType Leaf)) {
            $age = [int](($now - (Get-Item -LiteralPath $logPath).LastWriteTimeUtc).TotalDays)
            if ($age -ge $logDays) {
                $null = $rows.Add([pscustomobject]@{ Kind = 'runtime-log'; Rel = $logRel; Age = $age; Days = $logDays })
            }
        }
    }

    if ($archDays -le 0) {
        return @($rows)
    }
    $archiveRoot = Get-NSArchiveRoot $Workspace
    if ([string]::IsNullOrEmpty($archiveRoot) -or -not (Test-Path -LiteralPath $archiveRoot -PathType Container) -or (Test-NSReparsePoint $archiveRoot)) {
        return @($rows)
    }
    $archiveRel = $archiveRoot.Substring($ns.Length + 1).Replace([IO.Path]::DirectorySeparatorChar, '/')
    foreach ($dir in @(Get-ChildItem -LiteralPath $archiveRoot -Directory -ErrorAction SilentlyContinue)) {
        if ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            continue
        }
        # A dated folder, the same with a shift number or a name after the date, or any folder a
        # shift claimed, as the name layout files one.
        if ($dir.Name -cnotmatch '^[0-9]{4}-[0-9]{2}-[0-9]{2}(-shift-[1-9][0-9]*)?$' -and
            (Get-NSArchiveFolderOwner $dir.FullName) -ceq '') {
            continue
        }
        $rel = $archiveRel + '/' + $dir.Name
        $path = Resolve-NSUnderNightshift $Workspace $rel
        if ([string]::IsNullOrEmpty($path)) {
            continue
        }
        if (Test-NSArchiveHasOpenWork $path) {
            continue
        }
        $age = [int](($now - (Get-Item -LiteralPath $path).LastWriteTimeUtc).TotalDays)
        if ($age -ge $archDays) {
            $null = $rows.Add([pscustomobject]@{ Kind = 'archive'; Rel = $rel; Age = $age; Days = $archDays })
        }
    }
    return @($rows)
}

# Get-NSArmedRun <state-dir> - the first run whose armed marker is present ('workspace' in a layout
# without runs), empty when nothing is armed. Retention reads every run, not only the selected one:
# the archive and the runtime log are shared by all of them. Mirrors ns_armed_run.
function Get-NSArmedRun {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $rel = Get-NSLayoutRelativePathAt (Get-NSLayoutVersion $NightshiftDir) 'armed'
    if ($rel.Length -eq 0) { return '' }
    if ($rel.StartsWith('runs/*/', [StringComparison]::Ordinal)) {
        foreach ($run in (Get-NSLayoutRuns $NightshiftDir)) {
            $runRel = Get-NSLayoutRunDir $NightshiftDir $run
            if ($runRel.Length -eq 0) { $runRel = 'runs/' + $run }
            $marker = Join-NSPath $NightshiftDir (($runRel + '/' + $rel.Substring(7)).Replace('/', [IO.Path]::DirectorySeparatorChar))
            if (Test-Path -LiteralPath $marker -PathType Leaf) { return $run }
        }
        return ''
    }
    if (Test-Path -LiteralPath (Join-NSPath $NightshiftDir ($rel.Replace('/', [IO.Path]::DirectorySeparatorChar))) -PathType Leaf) { return 'workspace' }
    return ''
}

function Invoke-NSRetentionApply {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $ns = Join-Path $Workspace '.nightshift'
    if (-not (Test-Path -LiteralPath $ns -PathType Container)) {
        return 2
    }
    if ((Get-NSArmedRun $ns).Length -gt 0) {
        return 1
    }
    foreach ($row in @(Get-NSRetentionEligible $Workspace)) {
        $path = Resolve-NSUnderNightshift $Workspace $row.Rel
        if ([string]::IsNullOrEmpty($path)) {
            return 2
        }
        if ($row.Kind -eq 'runtime-log') {
            if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) {
                return 2
            }
            Remove-NSFile $path
        }
        elseif ($row.Kind -eq 'archive') {
            if (-not (Test-Path -LiteralPath $path -PathType Container) -or (Test-NSReparsePoint $path)) {
                return 2
            }
            if (Test-NSArchiveHasOpenWork $path) {
                return 2
            }
            try {
                Remove-Item -LiteralPath $path -Recurse -Force -ErrorAction Stop
            }
            catch {
                return 2
            }
        }
        else {
            return 2
        }
    }
    return 0
}

function Test-NSSecretLine {
    param([AllowEmptyString()][string]$Text)
    if ($Text -match '(?i)(password|passwd|secret|token|api[_-]?key|authorization|bearer|credential)\s*[=:]') {
        return $true
    }
    if ($Text -match '://[^/@\s]+:[^/@\s]+@') {
        return $true
    }
    if ($Text -match '(?i)[?&](token|key|secret|password|auth|access_token)=') {
        return $true
    }
    return $false
}

function Convert-NSTokenizedText {
    param(
        [AllowEmptyString()][string]$Text,
        [AllowEmptyString()][string]$HomeRoot = '',
        [AllowEmptyString()][string]$Workspace = '',
        [AllowEmptyString()][string]$Target = ''
    )
    $out = $Text
    foreach ($pair in @(
            @{ From = $Target; To = '$WORK_TARGET' },
            @{ From = $Workspace; To = '$WORKSPACE' },
            @{ From = $HomeRoot; To = '$HOME' }
        )) {
        if ([string]::IsNullOrEmpty($pair.From)) {
            continue
        }
        $out = $out.Replace($pair.From, $pair.To)
        $slash = $pair.From.Replace('\', '/')
        if ($slash -ne $pair.From) {
            $out = $out.Replace($slash, $pair.To)
        }
    }
    if ($out -match '(^|[\s=])(/|file://|[A-Za-z]:[\\/])') {
        return $null
    }
    return $out
}

function Expand-NSInjectedPaths {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowEmptyString()][string]$Text
    )
    if ([string]::IsNullOrEmpty($Text)) {
        return $Text
    }
    $text = $Text.Replace('$NIGHTSHIFT_WORKSPACE', $Workspace)
    $nsRoot = $Workspace.TrimEnd('\', '/') + '/.nightshift'
    $text = $text.Replace('$NS', $nsRoot)
    $root = $Workspace.TrimEnd('\', '/')
    # Each state file is named where this workspace's layout keeps it: text written for one layout
    # still sends the agent to the right file in another. The longest name goes first, so a file is
    # never read as the folder it sits in.
    $version = Get-NSLayoutVersion (Join-Path $Workspace '.nightshift')
    $current = $script:NSLayoutPaths[$version]
    # A file of one run is named inside the run the caller works on; with no run to name, those
    # names are left as written.
    $run = ''
    if (Test-NSLayoutPerRun (Join-Path $Workspace '.nightshift') 'punch-list') { $run = Get-NSLayoutRun (Join-Path $Workspace '.nightshift') }
    $map = New-Object 'System.Collections.Generic.List[object]'
    foreach ($row in $script:NSLayoutRows) {
        if ($row.Kind -ceq 'field' -or $row.Kind -ceq 'retired' -or $row.Kind -ceq 'stray' -or $row.Path.Contains('*')) { continue }
        if (-not $current.ContainsKey($row.Key)) { continue }
        $to = [string]$current[$row.Key]
        if ($to.StartsWith('runs/*/')) {
            if ($run.Length -eq 0) { continue }
            $savedRun = [string]$env:NIGHTSHIFT_RUN
            $env:NIGHTSHIFT_RUN = $run
            try { $to = Get-NSLayoutRelativePath (Join-Path $Workspace '.nightshift') $row.Key }
            finally { $env:NIGHTSHIFT_RUN = $savedRun }
            if ([string]::IsNullOrEmpty($to)) { continue }
        }
        if ($to.Contains('*') -or $row.Path -ceq $to) { continue }
        $map.Add([pscustomobject]@{ From = $row.Path; To = $to })
    }
    $map = @($map | Sort-Object -Property @{ Expression = { $_.From.Length }; Descending = $true })
    $builder = New-Object Text.StringBuilder
    $i = 0
    while ($i -lt $text.Length) {
        $idx = $text.IndexOf('.nightshift', $i, [StringComparison]::Ordinal)
        if ($idx -lt 0) {
            $null = $builder.Append($text.Substring($i))
            break
        }
        $after = if (($idx + 11) -lt $text.Length) { $text[$idx + 11] } else { [char]0 }
        $sepOk = ($after -eq [char]'/' -or $after -eq [char]'\')
        $prev = if ($idx -gt 0) { $text[$idx - 1] } else { [char]0 }
        $already = ($prev -eq [char]'/' -or $prev -eq [char]'\')
        $null = $builder.Append($text.Substring($i, $idx - $i))
        if ($sepOk -and -not $already) {
            $null = $builder.Append($root)
            $null = $builder.Append('/')
            $null = $builder.Append('.nightshift')
            $null = $builder.Append($after)
            $i = $idx + 12
        }
        elseif ($sepOk) {
            $null = $builder.Append('.nightshift')
            $null = $builder.Append($after)
            $i = $idx + 12
        }
        else {
            $null = $builder.Append('.nightshift')
            $i = $idx + 11
            continue
        }
        foreach ($pair in $map) {
            $end = $i + $pair.From.Length
            if ($end -gt $text.Length -or -not $text.Substring($i).StartsWith($pair.From, [StringComparison]::Ordinal)) { continue }
            if ($end -lt $text.Length -and $text[$end] -cmatch '[A-Za-z0-9._-]') { continue }
            $null = $builder.Append($pair.To)
            $i = $end
            break
        }
    }
    return $builder.ToString()
}

# Get-NSTemplatesDir - the folder of shipped state templates (punch-list.md, parking-lot.md, ...).
# Mirrors ns_templates_dir.
function Get-NSTemplatesDir {
    return (Join-Path (Split-Path -Parent $PSScriptRoot) 'skills/nightshift/references/templates')
}

# Get-NSOwnerTemplateText <source> <workspace> [<run-dir>] - the template's text with
# `$NIGHTSHIFT_WORKSPACE`, `$NS` and, when <run-dir> is given, `$RUN` (the folder of the run the file
# belongs to) replaced by those paths, character for character. Without <run-dir>, `$RUN` is left
# for whoever places the file in a run. Mirrors ns_owner_template.
function Get-NSOwnerTemplateText {
    param(
        [Parameter(Mandatory = $true)][string]$Source,
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowNull()][string]$RunDir = $null,
        [switch]$Relative
    )
    $text = [IO.File]::ReadAllText($Source)
    if ($PSBoundParameters.ContainsKey('RunDir') -and $null -ne $RunDir) { $text = $text.Replace('$RUN', $RunDir) }
    $text = $text.Replace('$NIGHTSHIFT_WORKSPACE', $Workspace)
    # -Relative joins with a forward slash, as the POSIX runtime does, so a shared file reads the same
    # on every runner.
    $ns = $(if ($Relative) { $Workspace.TrimEnd('\', '/') + '/.nightshift' } else { Join-Path $Workspace.TrimEnd('\', '/') '.nightshift' })
    return $text.Replace('$NS', $ns)
}

function Copy-NSOwnerTemplate {
    param(
        [Parameter(Mandatory = $true)][string]$Source,
        [Parameter(Mandatory = $true)][string]$Destination,
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowNull()][string]$RunDir = $null
    )
    if ($null -eq $RunDir -or $RunDir.Length -eq 0) { $RunDir = Join-Path $Workspace.TrimEnd('\', '/') '.nightshift' }
    $text = Get-NSOwnerTemplateText -Source $Source -Workspace $Workspace -RunDir $RunDir
    [IO.File]::WriteAllText($Destination, $text, $script:NSUtf8NoBom)
}

# What Setup scaffolds, and what waits until something needs it: the order Hunt stages, or the
# product-evolution notebook a product item is cut into. Mirrors runtime/scaffold.sh.
$script:NSScaffoldDefault = @('punch-list', 'parking-lot', 'snag-log', 'drafting-table')
$script:NSScaffoldOnRequest = @('work-orders', 'opportunity-map', 'product-research', 'plan-record')

# Get-NSScaffoldKeys <names> - the state keys a scaffold call names: every default file for none,
# `product` for both product files. Throws for a name scaffold does not write on request.
function Get-NSScaffoldKeys {
    param([AllowEmptyCollection()][string[]]$Names = @())
    if ($null -eq $Names -or $Names.Count -eq 0) { return , $script:NSScaffoldDefault }
    $keys = New-Object Collections.Generic.List[string]
    foreach ($name in $Names) {
        if ($name -ceq 'product') {
            $keys.Add('opportunity-map')
            $keys.Add('product-research')
        }
        elseif ($name -ceq 'shared') {
            $keys.Add('gitignore')
            $keys.Add('gitattributes')
        }
        elseif ($script:NSScaffoldOnRequest -ccontains $name) {
            $keys.Add($name)
        }
        else {
            throw "$name is not a file scaffold writes on request (work-orders, product, plan-record, shared)"
        }
    }
    return , $keys.ToArray()
}

# Write-NSScaffoldFile <workspace> <key> - one state file, copied from its template or holding one
# line, unless the name is taken. Returns `wrote <path>` or `kept <path>`, relative to .nightshift/.
function Write-NSScaffoldFile {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Key,
        [string]$Template = '',
        [string]$Line = ''
    )
    $ns = Join-Path $Workspace '.nightshift'
    $runDir = $ns
    if (Test-NSLayoutPerRun $ns $Key) {
        # A per-run file needs a run to live in. A workspace with none gets its first run here,
        # named the way every run is named (a shift with no name yet is named by date); one with
        # several and none named refuses rather than guess.
        $run = Get-NSLayoutRun $ns
        if ($run.Length -eq 0) {
            if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN)) { throw ('NIGHTSHIFT_RUN is not a run folder name: ' + $env:NIGHTSHIFT_RUN) }
            $runs = Get-NSLayoutRuns $ns
            if ($runs.Count -gt 0) { throw ('several runs and none named - set NIGHTSHIFT_RUN to one of: ' + ($runs -join ' ') + ' ') }
            $made = Get-NSRunDir -Workspace $Workspace -Date (Get-Date -Format 'yyyy-MM-dd') -ShiftId 'unknown' -Name ''
            if ($null -eq $made) { throw ('cannot create a run folder under ' + (Join-Path $ns 'runs')) }
            $run = Get-NSLayoutRun $ns
        }
        $runRel = Get-NSLayoutRunDir $ns $run
        if ($runRel.Length -eq 0) { $runRel = 'runs/' + $run }
        $runDir = Join-NSPath $ns ($runRel.Replace('/', [IO.Path]::DirectorySeparatorChar))
    }
    $rel = Get-NSLayoutRelativePath $ns $Key
    if ($rel.Length -eq 0) { return '' }
    $dest = Get-NSLayoutPath $ns $Key
    # A name that is already taken is the owner's, whatever it holds and whatever kind of file it is.
    if (Test-NSPathEntry $dest) { return "kept $rel" }
    New-NSLayoutParent $ns $Key
    try {
        # The owner's copy carries resolved paths: a person pasting a command out of their own
        # punch list has no `$NS`. The shipped template is never changed.
        if ($Template.Length -gt 0) { Copy-NSOwnerTemplate -Source $Template -Destination $dest -Workspace $Workspace -RunDir $runDir }
        else { [IO.File]::WriteAllText($dest, $Line + "`n", $script:NSUtf8NoBom) }
    }
    catch {
        Remove-NSFile $dest
        throw "cannot write $dest"
    }
    return "wrote $rel"
}

function Test-NSCursorModelSafe {
    param([AllowEmptyString()][string]$Model)
    if ([string]::IsNullOrEmpty($Model) -or $Model.StartsWith('-') -or $Model.Length -gt 80) { return $false }
    return $Model -cmatch '^[A-Za-z0-9._:-]+$'
}

function Get-NSJsonFieldText {
    param($Object, [Parameter(Mandatory = $true)][string]$Name)
    if ($null -eq $Object) { return '' }
    if ($Object -is [Collections.IDictionary]) {
        if (-not $Object.Contains($Name) -or $null -eq $Object[$Name]) { return '' }
        return [string]$Object[$Name]
    }
    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property -or $null -eq $property.Value) { return '' }
    return [string]$property.Value
}

function Get-NSCursorLaunch {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $launch = [pscustomobject]@{
        Model = ''; Force = $false; Trust = $false; Effort = ''
        ModelKnown = $false; ForceKnown = $false; TrustKnown = $false
    }
    $path = Get-NSLayoutPath $NightshiftDir 'cursor-launch'
    if ((Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) { return $launch }
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        $eq = $line.IndexOf('=')
        if ($eq -lt 1) { continue }
        $key = $line.Substring(0, $eq)
        $val = $line.Substring($eq + 1)
        if ($key -ceq 'model') {
            $launch.ModelKnown = $true
            if (Test-NSCursorModelSafe $val) { $launch.Model = $val }
        }
        elseif ($key -ceq 'force') {
            $launch.ForceKnown = $true
            $launch.Force = $val -ceq '1'
        }
        elseif ($key -ceq 'trust') {
            $launch.TrustKnown = $true
            $launch.Trust = $val -ceq '1'
        }
        elseif ($key -ceq 'effort') { $launch.Effort = $val }
    }
    return $launch
}

function Get-NSCursorLaunchArguments {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $launch = Get-NSCursorLaunch $NightshiftDir
    $extra = New-Object Collections.Generic.List[string]
    if ($launch.ModelKnown -and -not [string]::IsNullOrEmpty($launch.Model)) {
        $extra.Add('--model')
        $extra.Add($launch.Model)
    }
    if ($launch.ForceKnown -and $launch.Force) { $extra.Add('--force') }
    # A headless revival cannot answer the trust prompt, so an unrecorded trust flag is --trust.
    if (-not $launch.TrustKnown -or $launch.Trust) { $extra.Add('--trust') }
    return $extra
}

function Get-NSCursorLaunchDefaultNote {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $launch = Get-NSCursorLaunch $NightshiftDir
    # Trust is not a CLI default: an unrecorded trust flag is --trust. Model and force still are.
    if ($launch.ModelKnown -and $launch.ForceKnown) { return '' }
    return 'watchman: launch options that could not be read use the CLI default'
}

function Get-NSCursorRulesFlags {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $flags = [pscustomobject]@{ Force = $false; Trust = $false; Set = $false }
    $path = Get-NSLayoutPath $NightshiftDir 'rules'
    if ((Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) { return $flags }
    $document = $null
    try { $document = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($path, $script:NSUtf8NoBom)) }
    catch { return $flags }
    $block = $null
    if ($document -is [Collections.IDictionary]) {
        if ($document.Contains('recovery')) { $block = $document['recovery'] }
    }
    elseif ($null -ne $document) {
        $property = $document.PSObject.Properties['recovery']
        if ($null -ne $property) { $block = $property.Value }
    }
    if ($null -eq $block) { return $flags }
    $listed = $null
    if ($block -is [Collections.IDictionary]) {
        if ($block.Contains('cursorFlags')) { $listed = $block['cursorFlags'] }
    }
    else {
        $property = $block.PSObject.Properties['cursorFlags']
        if ($null -ne $property) { $listed = $property.Value }
    }
    if ($listed -is [string]) { return $flags }
    foreach ($flag in @($listed)) {
        if ($flag -ceq '--force' -or $flag -ceq '--yolo') { $flags.Force = $true; $flags.Set = $true }
        elseif ($flag -ceq '--trust') { $flags.Trust = $true; $flags.Set = $true }
    }
    return $flags
}

function Write-NSCursorLaunchFile {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Model,
        [bool]$Force,
        [bool]$Trust,
        [bool]$ModelKnown = $false,
        [bool]$ForceKnown = $false,
        [bool]$TrustKnown = $false,
        [AllowEmptyString()][string]$Effort = ''
    )
    $lines = New-Object Collections.Generic.List[string]
    if ($ModelKnown) { $lines.Add('model=' + $Model) }
    if ($ForceKnown) { $lines.Add('force=' + $(if ($Force) { '1' } else { '0' })) }
    if ($TrustKnown) { $lines.Add('trust=' + $(if ($Trust) { '1' } else { '0' })) }
    if (-not [string]::IsNullOrEmpty($Effort)) { $lines.Add('effort=' + $Effort) }
    New-NSLayoutParent $NightshiftDir 'cursor-launch'
    $null = Write-NSAtomicLines -Path (Get-NSLayoutPath $NightshiftDir 'cursor-launch') -Lines @($lines)
}

function Get-NSProcessCommandLine {
    param([Parameter(Mandatory = $true)][int]$ProcessId)
    if ($env:OS -eq 'Windows_NT') {
        try {
            $row = Get-CimInstance Win32_Process -Filter "ProcessId=$ProcessId" -ErrorAction Stop
            return [string]$row.CommandLine
        }
        catch { return '' }
    }
    $raw = & ps -ww -o args= -p $ProcessId 2>$null
    return ([string]$raw).Trim()
}

function Get-NSParentPid {
    param([Parameter(Mandatory = $true)][int]$ProcessId)
    try {
        $proc = Get-Process -Id $ProcessId -ErrorAction Stop
        if ($null -ne $proc.Parent -and $proc.Parent.Id -gt 1) { return [int]$proc.Parent.Id }
    }
    # The process is already gone; the next lookup below is the fallback.
    catch { $proc = $null }
    if ($env:OS -eq 'Windows_NT') {
        try {
            $row = Get-CimInstance Win32_Process -Filter "ProcessId=$ProcessId" -ErrorAction Stop
            $parent = [int]$row.ParentProcessId
            if ($parent -gt 1) { return $parent }
        }
        # The CIM row is gone; there is no parent to report.
        catch { return 0 }
        return 0
    }
    $raw = & ps -o ppid= -p $ProcessId 2>$null
    $text = ([string]$raw).Trim()
    if ($text -match '^[1-9][0-9]*$') { return [int]$text }
    return 0
}

function Convert-NSCursorLaunchArgv {
    param([AllowEmptyString()][string]$CommandLine)
    $parsed = [pscustomobject]@{
        Found = $false; Model = ''; ModelKnown = $false; Force = $false; Trust = $false
    }
    if ([string]::IsNullOrWhiteSpace($CommandLine)) { return $parsed }
    $tokens = @($CommandLine -split '\s+' | Where-Object { -not [string]::IsNullOrEmpty($_) })
    $found = $false
    $wantModel = $false
    $modelSeen = $false
    foreach ($tok in $tokens) {
        if (-not $found) {
            $base = $tok
            $slash = [Math]::Max($tok.LastIndexOf('/'), $tok.LastIndexOf('\'))
            if ($slash -ge 0) { $base = $tok.Substring($slash + 1) }
            if ($base -ceq 'agent' -or $base -ceq 'cursor-agent') { $found = $true }
            continue
        }
        if ($wantModel) {
            $wantModel = $false
            if (-not $tok.StartsWith('-') -and (Test-NSCursorModelSafe $tok)) {
                $parsed.Model = $tok
                $parsed.ModelKnown = $true
            }
            continue
        }
        if ($tok -ceq '--') { break }
        if ($tok.StartsWith('--model=')) {
            $modelSeen = $true
            $val = $tok.Substring('--model='.Length)
            if (Test-NSCursorModelSafe $val) { $parsed.Model = $val; $parsed.ModelKnown = $true }
            continue
        }
        if ($tok -ceq '--model') { $wantModel = $true; $modelSeen = $true; continue }
        if ($tok -ceq '--force' -or $tok -ceq '--yolo') { $parsed.Force = $true; continue }
        if ($tok -ceq '--trust') { $parsed.Trust = $true; continue }
    }
    if (-not $found) { return $parsed }
    $parsed.Found = $true
    if (-not $modelSeen) { $parsed.ModelKnown = $true }
    return $parsed
}

function Find-NSCursorCliLaunch {
    param([int]$StartPid = $PID)
    $current = $StartPid
    for ($hop = 0; $hop -lt 16 -and $current -gt 1; $hop++) {
        $parsed = Convert-NSCursorLaunchArgv (Get-NSProcessCommandLine $current)
        if ($parsed.Found) { return $parsed }
        $current = Get-NSParentPid $current
    }
    return (Convert-NSCursorLaunchArgv '')
}

function Add-NSCursorLaunchNote {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$PayloadJson
    )
    $path = Get-NSLayoutPath $NightshiftDir 'cursor-launch'
    if (Test-NSReparsePoint $path) { return }
    if (Test-Path -LiteralPath $path -PathType Leaf) { return }
    $null = $PayloadJson
    $observed = Find-NSCursorCliLaunch
    $model = ''
    $modelKnown = $false
    $force = $false
    $trust = $false
    $forceKnown = $false
    $trustKnown = $false
    if ($observed.Found) {
        $model = $observed.Model
        $modelKnown = $observed.ModelKnown
        $force = $observed.Force
        $trust = $observed.Trust
        $forceKnown = $true
        $trustKnown = $true
    }
    $flags = Get-NSCursorRulesFlags $NightshiftDir
    if ($flags.Set) {
        $force = $flags.Force
        $trust = $flags.Trust
        $forceKnown = $true
        $trustKnown = $true
    }
    Write-NSCursorLaunchFile $NightshiftDir $model $force $trust $modelKnown $forceKnown $trustKnown ([string]$env:NIGHTSHIFT_WORKER_EFFORT)
}

function Test-NSCursorModelMissing {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Model)
    if ([string]::IsNullOrEmpty($Model)) { return $false }
    $list = ''
    try { $list = (& agent --list-models 2>$null | Out-String) } catch { return $false }
    if ([string]::IsNullOrWhiteSpace($list)) { return $false }
    foreach ($line in ($list -split '\r?\n')) {
        if ($line -ceq $Model -or $line.StartsWith($Model + ' ', [StringComparison]::Ordinal) -or $line.StartsWith($Model + "`t", [StringComparison]::Ordinal)) {
            return $false
        }
    }
    return $true
}

