# A Claude Code conversation left idle after a usage limit: the PowerShell half of the
# decision in ns_claude_idle_action. Run on macOS or Windows:
# pwsh -File tests/windows/idle-after-limit-logic.ps1
# Windows CI also runs it via tests/windows/run.ps1.
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$plugin = Join-Path $repository 'plugins/nightshift'
Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking
. (Join-Path $plugin 'hosts/claude.ps1')

$failures = New-Object 'System.Collections.Generic.List[string]'
function Expect-Equal {
    param($Expected, $Actual, [string]$Message)
    if ([string]$Expected -ne [string]$Actual) {
        $failures.Add("$Message (expected '$Expected', got '$Actual')")
        Write-Host "FAIL: $Message (expected '$Expected', got '$Actual')"
    }
}

$utf8 = New-Object Text.UTF8Encoding($false)
$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-idle-limit-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
$savedConfig = $env:CLAUDE_CONFIG_DIR
$env:CLAUDE_CONFIG_DIR = Join-Path $root 'claude-config'
$null = New-Item -ItemType Directory -Path $env:CLAUDE_CONFIG_DIR -Force
try {
    $project = Join-Path $root 'proj'
    $null = New-Item -ItemType Directory -Path $project -Force
    $t = Join-Path $root 'shift.jsonl'
    function Set-Transcript { param([string[]]$Lines) [IO.File]::WriteAllText($t, ($Lines -join "`n") + "`n", $utf8) }

    $note = '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Usage limit reached; a short grace allowance remains.]"}}'
    $future = '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Usage limit reached; a short grace allowance remains.]"},"resetsAt":2000000000}'
    $past = '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Usage limit reached; a short grace allowance remains.]"},"resetsAt":1600000000}'
    $override = '{"type":"system","content":"A hook blocked the turn from ending 9 consecutive times - overriding and ending turn."}'
    $carry = '{"type":"user","message":{"role":"user","content":"carry on"}}'
    $now = [long]1700000000
    $recent = '{"type":"user","isMeta":true,"message":{"role":"user","content":"[Usage limit reached; a short grace allowance remains.]"},"resetsAt":1699999900}'

    Set-Transcript @($note)
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'a limit note with no reset time is idle'
    Set-Transcript @($override)
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'a stop-hook override with nothing after it is idle'
    Set-Transcript @($future)
    Expect-Equal 'auto-continue' (Get-NSClaudeIdleAction $t $project $now) 'a reset still ahead stands by: automatic continue is on unless the settings turn it off'
    Set-Transcript @($recent)
    Expect-Equal 'auto-continue' (Get-NSClaudeIdleAction $t $project $now) 'five minutes after the reset Claude Code may still be continuing'
    Set-Transcript @($past)
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'a reset long past with the turn still ended is idle'
    Set-Transcript @($future)
    $null = New-Item -ItemType Directory -Path (Join-Path $project '.claude') -Force
    [IO.File]::WriteAllText((Join-Path $project '.claude/settings.local.json'), "{`"autoContinueAtUsageLimit`": false}`n", $utf8)
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'automatic continue turned off is idle at once'
    Set-Transcript @($future, $carry)
    Expect-Equal 'silent' (Get-NSClaudeIdleAction $t $project $now) 'a conversation somebody continued is not idle'
    Expect-Equal 'conversation idle after a usage limit' (Get-NSReasonLabel 'idle-after-limit') 'the reason label is stable'

    # The longest wait for a reset: 5 hours with no rule, the rule's hours when set, 0 waits for any.
    $savedWait = $env:NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS
    $env:NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS = ''
    try {
        $clock = [long]1700000000
        Expect-Equal 'True' (Test-NSLimitResetTooFar -Workspace $project -Reset ($clock + 6 * 3600) -Now $clock) 'a reset six hours ahead is past the default wait'
        Expect-Equal 'False' (Test-NSLimitResetTooFar -Workspace $project -Reset ($clock + 4 * 3600) -Now $clock) 'a reset four hours ahead is waited for'
        Expect-Equal 'False' (Test-NSLimitResetTooFar -Workspace $project -Reset 0 -Now $clock) 'an unknown reset is never too far'
        $null = New-Item -ItemType Directory -Path (Join-Path $project '.nightshift') -Force
        [IO.File]::WriteAllText((Join-Path $project '.nightshift/rules.json'), '{"watchLimitMaxWaitHours": 7}', $utf8)
        Expect-Equal 'False' (Test-NSLimitResetTooFar -Workspace $project -Reset ($clock + 6 * 3600) -Now $clock) 'the owner''s longer wait is honoured'
        $env:NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS = '0'
        Expect-Equal 'False' (Test-NSLimitResetTooFar -Workspace $project -Reset ($clock + 600 * 3600) -Now $clock) '0 waits for any reset'
    }
    finally {
        $env:NIGHTSHIFT_WATCH_LIMIT_MAX_WAIT_HOURS = $savedWait
    }
}
finally {
    $env:CLAUDE_CONFIG_DIR = $savedConfig
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "idle-after-limit-logic failed: $($failures.Count)"
    exit 1
}
Write-Host 'idle-after-limit-logic passed'
