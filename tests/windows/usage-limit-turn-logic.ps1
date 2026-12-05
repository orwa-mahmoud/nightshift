# A Claude Code turn that ended at a usage limit: how the transcript is read, and the clock-out gate
# releasing the stop with the shift still armed. The PowerShell half of the usage-limit cases in
# tests/clock-out-gate.bats and tests/watchman.bats.
# Run on macOS or Windows: pwsh -File tests/windows/usage-limit-turn-logic.ps1
# Windows CI also runs it via tests/windows/run.ps1.
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$plugin = Join-Path $repository 'plugins/nightshift'
Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking
$template = Join-Path $plugin 'config/nightshift-rules-template.json'
$gate = Join-Path $plugin 'hooks/windows/clock-out-gate.ps1'
$utf8 = New-Object Text.UTF8Encoding($false)
$failures = New-Object 'System.Collections.Generic.List[string]'

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

$prompt = '{"type":"user","message":{"role":"user","content":"keep going"}}'
$note = '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Usage limit reached; a short grace allowance remains, then this turn is cut off without warning.]"}}'
$reply = '{"type":"assistant","message":{"content":[{"type":"text","text":"Stopped at the limit; the wip is committed."}]}}'
$feedback = '{"type":"user","isMeta":true,"message":{"role":"user","content":"Stop hook feedback: Continue the active punch list."}}'
$override = '{"type":"system","subtype":"informational","level":"warning","content":"A hook blocked the turn from ending 9 consecutive times - overriding and ending turn."}'
$continued = '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Earlier usage-limit notes no longer apply. Continue working normally.]"}}'
$tool = '{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}'

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-limit-turn-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
try {
    $t = Join-Path $root 'shift.jsonl'
    function Set-Transcript { param([string[]]$Lines) [IO.File]::WriteAllText($t, ($Lines -join "`n") + "`n", $utf8) }

    Set-Transcript @($prompt, $note, $reply, $feedback, $reply)
    Expect-True (Test-NSClaudeLimitTurn $t 'note') 'the limit note after the last prompt is read, past replies and hook feedback'
    Expect-True (Test-NSClaudeLimitTurn $t 'ended') 'the watchman reads the same note'
    Set-Transcript @($prompt, $note, $tool, $reply)
    Expect-True (Test-NSClaudeLimitTurn $t 'note') 'a tool result after the note is not a prompt'
    Set-Transcript @($prompt, $reply, $override)
    Expect-True (-not (Test-NSClaudeLimitTurn $t 'note')) 'the gate does not read the override as the limit'
    Expect-True (Test-NSClaudeLimitTurn $t 'ended') 'the watchman reads the override as a turn nobody continues'
    Set-Transcript @($note, $reply, $continued, $reply)
    Expect-True (-not (Test-NSClaudeLimitTurn $t 'ended')) 'a continuation after the reset clears the note'
    Set-Transcript @($note, $reply, $prompt, $reply)
    Expect-True (-not (Test-NSClaudeLimitTurn $t 'ended')) 'the owner typing after the note clears it'
    Expect-True (-not (Test-NSClaudeLimitTurn (Join-Path $root 'missing.jsonl') 'ended')) 'a missing transcript is no limit'
    Expect-True (-not (Test-NSClaudeLimitTurn '' 'note')) 'no transcript path is no limit'

    # The gate releases a stop at the limit and leaves the shift armed with its box open.
    $ws = Join-Path $root 'ws'
    $ns = Join-Path $ws '.nightshift'
    $null = New-Item -ItemType Directory -Path $ns -Force
    Copy-Item -LiteralPath $template -Destination (Join-Path $ns 'rules.json')
    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'), "## Items`n- [ ] **1. first.**`n- [x] **2. done.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $ns '.shift-armed'), '', $utf8)
    $null = Write-NSSession $ns 'limit-shift' $t '' '' claude
    Set-Transcript @($prompt, $note, $reply)
    $payload = '{"hook_event_name":"Stop","session_id":"limit-shift","transcript_path":' + (ConvertTo-Json $t) + '}'
    $saved = $env:CLAUDE_PROJECT_DIR
    $env:CLAUDE_PROJECT_DIR = $ws
    try { $released = ($payload | & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $gate -HostName claude 2>&1) -join "`n" }
    finally { $env:CLAUDE_PROJECT_DIR = $saved }
    Expect-True (-not $released.Contains('"decision":"block"')) "the stop at the limit is released: $released"
    Expect-True (Test-Path -LiteralPath (Join-Path $ns '.shift-armed') -PathType Leaf) 'the shift stays armed'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns '.ended'))) 'the shift has not clocked out'
    $log = [IO.File]::ReadAllText((Join-Path $ns 'shift-log.md'))
    Expect-True ($log.Contains('usage limit - stop released with 1 open; the shift stays armed')) "the release is logged: $log"
    Set-Transcript @($prompt, $reply)
    $env:CLAUDE_PROJECT_DIR = $ws
    try { $held = ($payload | & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $gate -HostName claude 2>&1) -join "`n" }
    finally { $env:CLAUDE_PROJECT_DIR = $saved }
    Expect-True ($held.Contains('"decision":"block"')) "without the note the stop is held: $held"

    $api = '{"type":"assistant","message":{"model":"<synthetic>","content":[{"type":"text","text":"Claude usage limit reached"}]},"error":"usage_limit","isApiErrorMessage":true}'
    $plain = '{"type":"user","message":{"role":"user","content":"keep going"}}'
    $codexLine = '{"type":"event_msg","payload":{"type":"task_complete","turn_id":"synthetic","completed_at":2000000000,"error":{"message":"Try again at 3:43 PM.","codex_error_info":"usage_limit_exceeded"}}}'
    $cursorLine = '{"type":"result","is_error":true,"result":"You have hit your usage limit"}'
    $cursorUser = '{"type":"user","message":{"role":"user","content":"continue"}}'
    Set-Transcript @($note)
    Expect-True (Test-NSLimitTurnEnded 'claude' $t) 'the limit note is a limit turn'
    Set-Transcript @($api)
    Expect-True (Test-NSLimitTurnEnded 'claude' $t) 'a usage-limited API error is a limit turn'
    Set-Transcript @($plain)
    Expect-True (-not (Test-NSLimitTurnEnded 'claude' $t)) 'a plain prompt is not a limit turn'
    $roll = Join-Path $root 'rollout.jsonl'
    [IO.File]::WriteAllText($roll, $codexLine + "`n", $utf8)
    Expect-True (Test-NSLimitTurnEnded 'codex' $roll) 'a codex usage_limit_exceeded turn is a limit turn'
    $cursor = Join-Path $root 'cursor.jsonl'
    [IO.File]::WriteAllText($cursor, $cursorLine + "`n", $utf8)
    Expect-True (Test-NSLimitTurnEnded 'cursor' $cursor) 'a cursor usage-limit result is a limit turn'
    [IO.File]::WriteAllText($cursor, ($cursorLine + "`n" + $cursorUser + "`n"), $utf8)
    Expect-True (-not (Test-NSLimitTurnEnded 'cursor' $cursor)) 'a user turn after a cursor limit clears it'

    # A hold that names this worker, and a transcript that ends at the limit: release for a later
    # retry, and drop the hold. The blocked-worker release is not this stop.
    $heldWs = Join-Path $root 'held-limit'
    $heldNs = Join-Path $heldWs '.nightshift'
    $null = New-Item -ItemType Directory -Path $heldNs -Force
    Copy-Item -LiteralPath $template -Destination (Join-Path $heldNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $heldNs 'punch-list.md'), "## Items`n- [ ] **1. first.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $heldNs '.shift-armed'), '', $utf8)
    Set-Transcript @($note)
    $null = Write-NSSession $heldNs 'limit-shift' $t '' '' claude
    $lease = Takeover-NSLease $heldNs '' 'claude'
    [IO.File]::WriteAllText((Get-NSLayoutPath $heldNs 'worker-blocked'), ([string]$lease.Nonce + "`n"), $utf8)
    $heldPayload = '{"hook_event_name":"Stop","session_id":"limit-shift","transcript_path":' + (ConvertTo-Json $t) + '}'
    $savedNonce = $env:NIGHTSHIFT_LEASE_NONCE
    $savedGeneration = $env:NIGHTSHIFT_LEASE_GENERATION
    $savedRevival = $env:NIGHTSHIFT_REVIVAL
    $env:NIGHTSHIFT_LEASE_NONCE = [string]$lease.Nonce
    $env:NIGHTSHIFT_LEASE_GENERATION = [string]$lease.Generation
    $env:NIGHTSHIFT_REVIVAL = '1'
    $env:CLAUDE_PROJECT_DIR = $heldWs
    try { $heldRelease = ($heldPayload | & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $gate -HostName claude 2>&1) -join "`n" }
    finally {
        $env:CLAUDE_PROJECT_DIR = $saved
        $env:NIGHTSHIFT_LEASE_NONCE = $savedNonce
        $env:NIGHTSHIFT_LEASE_GENERATION = $savedGeneration
        $env:NIGHTSHIFT_REVIVAL = $savedRevival
    }
    Expect-True (-not $heldRelease.Contains('"decision":"block"')) "a limit turn with a revival hold is released: $heldRelease"
    Expect-True (-not (Test-Path -LiteralPath (Get-NSLayoutPath $heldNs 'worker-blocked'))) 'the revival hold is cleared'
    $heldLog = [IO.File]::ReadAllText((Join-Path $heldNs 'shift-log.md'))
    Expect-True ($heldLog.Contains('usage limit - stop released')) "the usage-limit release is logged: $heldLog"
    Expect-True (-not $heldLog.Contains('blocked worker released')) "the stop is not the blocked-worker release: $heldLog"
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "usage-limit-turn-logic failed: $($failures.Count)"
    exit 1
}
Write-Host 'usage-limit-turn-logic passed'
