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
    $wait = '{"type":"system","content":"Usage limit reached - set to continue automatically at 3:43 PM"}'
    $esc = '{"type":"system","content":"Continuing automatically at 3:43 PM - Esc to cancel"}'
    $cancel = '{"type":"system","content":"Automatic continue cancelled - /rate-limit-options to wait again"}'
    $fire = '{"type":"system","content":"Usage limit reset - Continuing automatically"}'
    $carry = '{"type":"user","message":{"role":"user","content":"carry on"}}'
    $now = [long]1700000000

    Set-Transcript @($note)
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'a limit note with nothing after it is idle'
    Set-Transcript @($override)
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'a stop-hook override with nothing after it is idle'
    Set-Transcript @($future, $wait)
    Expect-Equal 'auto-continue' (Get-NSClaudeIdleAction $t $project $now) 'a wait whose reset is ahead stands by'
    $metaWait = '{"type":"user","isMeta":true,"message":{"role":"user","content":"Continuing automatically at 3:43 PM - Esc to cancel"},"resetsAt":2000000000}'
    Set-Transcript @($future, $metaWait)
    Expect-Equal 'auto-continue' (Get-NSClaudeIdleAction $t $project $now) 'a meta wait line stands by after it clears the limit mark'
    Set-Transcript @($past, $esc)
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'a wait whose reset has passed is idle'
    Set-Transcript @($future, $cancel)
    $null = New-Item -ItemType Directory -Path (Join-Path $project '.claude') -Force
    [IO.File]::WriteAllText((Join-Path $project '.claude/settings.local.json'), "{`"autoContinueAtUsageLimit`": true}`n", $utf8)
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'a cancelled continue is idle even when the setting is on'
    Set-Transcript @($note, $fire, $fire, $fire)
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'three continuations and no wait left is idle'
    Set-Transcript @($future)
    Expect-Equal 'auto-continue' (Get-NSClaudeIdleAction $t $project $now) 'the setting on and a future reset, with no continue line, stands by'
    Remove-Item -LiteralPath (Join-Path $project '.claude/settings.local.json')
    Expect-Equal 'idle' (Get-NSClaudeIdleAction $t $project $now) 'a continue that never started is idle even when the reset is ahead'
    Set-Transcript @($future, $carry)
    [IO.File]::WriteAllText((Join-Path $project '.claude/settings.local.json'), "{`"autoContinueAtUsageLimit`": true}`n", $utf8)
    Expect-Equal 'silent' (Get-NSClaudeIdleAction $t $project $now) 'a conversation somebody continued is not idle'
    Expect-Equal 'conversation idle after a usage limit' (Get-NSReasonLabel 'idle-after-limit') 'the reason label is stable'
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
