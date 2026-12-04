# A Codex identity that cannot be resumed starts a fresh session, and a Cursor model the CLI
# no longer lists is left off the revival. Run on macOS or Windows:
# pwsh -File tests/windows/watchman-fresh-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$template = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$failures = New-Object 'System.Collections.Generic.List[string]'
$script:Logs = New-Object 'System.Collections.Generic.List[string]'

function Write-NSLogLine {
    param([AllowEmptyString()][string]$Message)
    $script:Logs.Add($Message)
}

function Expect-Equal {
    param($Expected, $Actual, [string]$Message)
    if ([string]$Expected -cne [string]$Actual) {
        $failures.Add("$Message (expected '$Expected', got '$Actual')")
        Write-Host "FAIL: $Message (expected '$Expected', got '$Actual')"
    }
}

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Join-Revival {
    param($Revival)
    return (@($Revival.Arguments) -join ' ')
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-watch-fresh-' + [guid]::NewGuid().ToString('N'))
$workspace = $root
$ns = Join-Path $workspace '.nightshift'
$savedPath = $env:PATH
try {
    New-Item -ItemType Directory -Force -Path $ns | Out-Null
    Copy-Item $template (Join-Path $ns 'rules.json')
    $reason = Get-NSLayoutPath $ns 'watch-reason'
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $reason) | Out-Null

    . (Join-Path $repository 'plugins/nightshift/hosts/codex.ps1')

    Expect-True (-not (Test-NSWatchStandsDown 'thread_abc')) 'an unsupported Codex id does not stand the watchman down'
    Expect-True (-not (Test-NSWatchStandsDown '')) 'a missing Codex id does not stand the watchman down'
    Expect-True (-not (Test-NSWatchStandsDown 'aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee')) 'a resumable Codex id does not stand the watchman down'
    Expect-Equal 0 $script:Logs.Count 'standing down no longer logs by itself'

    $script:Logs.Clear()
    $resumable = Get-NSWatchRevival -Attempt 1 -SessionId 'aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee' `
        -LaunchScope 'host-default' -Fresh $false -Prompt 'resume-prompt' -FreshPrompt 'fresh-prompt'
    $resumableLine = Join-Revival $resumable
    Expect-True ($resumableLine.Contains('resume')) 'a resumable id is passed to exec resume'
    Expect-True ($resumableLine.Contains('aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee')) 'the resumable id is the resume argument'
    Expect-True ($resumableLine.Contains('resume-prompt')) 'the first rung uses the resume prompt'
    Expect-True (-not $resumableLine.Contains('fresh-prompt')) 'a resumable id does not get the fresh prompt'
    Expect-Equal 0 $script:Logs.Count 'a resumable id does not announce a fresh session'

    $script:Logs.Clear()
    $fresh = Get-NSWatchRevival -Attempt 1 -SessionId 'thread_abc' -LaunchScope 'host-default' `
        -Fresh $false -Prompt 'resume-prompt' -FreshPrompt 'fresh-prompt'
    $freshLine = Join-Revival $fresh
    Expect-True ($freshLine.Contains('--add-dir')) 'an unsupported id starts a fresh exec'
    Expect-True ($freshLine.Contains($workspace)) 'the fresh exec is given the workspace'
    Expect-True ($freshLine.Contains('fresh-prompt')) 'an unsupported id uses the fresh prompt'
    Expect-True (-not $freshLine.Contains('resume')) 'an unsupported id is not passed to exec resume'
    Expect-True (-not $freshLine.Contains('thread_abc')) 'the unusable id is not placed on the command'
    Expect-Equal 1 $script:Logs.Count 'the fresh start is logged once for that attempt'
    Expect-True ($script:Logs[0].Contains('starting a fresh session')) 'the log says the session is new'
    Expect-True ($script:Logs[0].Contains('unsupported')) 'the log names the identity kind'

    $malformed = Get-NSWatchRevival -Attempt 1 -SessionId '/tmp/rollout.jsonl' -LaunchScope 'host-default' `
        -Fresh $false -Prompt 'resume-prompt' -FreshPrompt 'fresh-prompt'
    $malformedLine = Join-Revival $malformed
    Expect-True (-not $malformedLine.Contains('resume')) 'a rollout path is not resumed'
    Expect-True (-not $malformedLine.Contains('/tmp/rollout.jsonl')) 'a rollout path is not an argument'
    Expect-True ($malformedLine.Contains('fresh-prompt')) 'a rollout path starts from the fresh prompt'

    Write-NSReason $ns 'revived'
    $kept = Get-NSWatchRevivedNotice -How 'died' -Stamp '2026-12-04' -SessionId 'aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee'
    Expect-Equal '' $kept 'a resumed thread keeps the loop notice'
    Expect-Equal 'revived' ([IO.File]::ReadAllLines($reason)[0]) 'a resumed thread is still recorded as revived'

    $notice = Get-NSWatchRevivedNotice -How 'died' -Stamp '2026-12-04' -SessionId 'thread_abc'
    Expect-True ($notice.Contains('started a fresh session')) 'the owner is told the session is new'
    Expect-True (-not $notice.Contains('thread_abc')) 'the notice does not name the unusable id'
    Expect-Equal 'fresh-fallback' ([IO.File]::ReadAllLines($reason)[0]) 'a fresh start is recorded as new'

    . (Join-Path $repository 'plugins/nightshift/hosts/cursor.ps1')
    $stubDir = Join-Path $root 'bin'
    New-Item -ItemType Directory -Force -Path $stubDir | Out-Null
    if ($env:OS -eq 'Windows_NT') {
        @'
@echo off
if /I "%~1"=="--list-models" (
  if defined AGENT_MODELS echo %AGENT_MODELS%
  exit /b 0
)
exit /b 0
'@ | Set-Content -LiteralPath (Join-Path $stubDir 'agent.cmd') -Encoding ascii
    }
    else {
        $agent = Join-Path $stubDir 'agent'
        @'
#!/bin/bash
if [ "$1" = "--list-models" ]; then
  printf '%s\n' "$AGENT_MODELS"
  exit 0
fi
exit 0
'@ | Set-Content -LiteralPath $agent -Encoding ascii
        & chmod +x $agent
    }
    $env:PATH = $stubDir + [IO.Path]::PathSeparator + $env:PATH

    function Set-Launch {
        param([string]$Model, [string]$Force, [string]$Trust)
        $launchPath = Get-NSLayoutPath $ns 'cursor-launch'
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $launchPath) | Out-Null
        [IO.File]::WriteAllText($launchPath, "model=$Model`nforce=$Force`ntrust=$Trust`n")
        $script:NSCursorModelSaid = $false
        $script:NSCursorModelGone = $false
        $script:NSCursorLaunchSaid = $false
    }

    $env:AGENT_MODELS = 'other-model'
    Set-Launch 'missing-model' '1' '1'
    $script:Logs.Clear()
    $dropped = Get-NSWatchRevival -Attempt 1 -SessionId 'worker-1' -LaunchScope 'host-default' `
        -Fresh $false -Prompt 'do the work' -FreshPrompt 'do the work'
    $droppedLine = Join-Revival $dropped
    Expect-True ($droppedLine.Contains('--force')) 'force stays when the model is left off'
    Expect-True ($droppedLine.Contains('--trust')) 'trust stays when the model is left off'
    Expect-True (-not $droppedLine.Contains('--model')) 'a missing model is not passed'
    Expect-True (-not $droppedLine.Contains('missing-model')) 'the missing model name is not passed'
    Expect-True (-not $droppedLine.Contains('other-model')) 'another catalog model is not substituted'
    Expect-True ($script:Logs[0].Contains('using the CLI default')) 'the log says the CLI default is used'
    $lot = Get-NSLayoutPath $ns 'parking-lot'
    $notes = @(Select-String -LiteralPath $lot -Pattern 'host default' -SimpleMatch)
    Expect-Equal 1 $notes.Count 'one note says the host default is used'

    $script:Logs.Clear()
    $again = Get-NSWatchRevival -Attempt 2 -SessionId 'worker-1' -LaunchScope 'host-default' `
        -Fresh $true -Prompt 'do the work' -FreshPrompt 'do the work'
    $againLine = Join-Revival $again
    Expect-True (-not $againLine.Contains('--model')) 'a later attempt still leaves the missing model off'
    Expect-Equal 0 $script:Logs.Count 'the model note is not repeated'
    $notes = @(Select-String -LiteralPath $lot -Pattern 'host default' -SimpleMatch)
    Expect-Equal 1 $notes.Count 'the parked note stays one'

    $env:AGENT_MODELS = 'composer-2'
    Set-Launch 'composer-2' '0' '0'
    $script:Logs.Clear()
    $keptModel = Get-NSWatchRevival -Attempt 1 -SessionId 'worker-1' -LaunchScope 'host-default' `
        -Fresh $false -Prompt 'do the work' -FreshPrompt 'do the work'
    $keptLine = Join-Revival $keptModel
    Expect-True ($keptLine.Contains('--model')) 'a listed model is still passed'
    Expect-True ($keptLine.Contains('composer-2')) 'the recorded model is the one passed'
    Expect-Equal 0 $script:Logs.Count 'a listed model does not announce a default'

    $env:AGENT_MODELS = ''
    Set-Launch 'missing-model' '0' '0'
    $unread = Get-NSWatchRevival -Attempt 1 -SessionId 'worker-1' -LaunchScope 'host-default' `
        -Fresh $false -Prompt 'do the work' -FreshPrompt 'do the work'
    $unreadLine = Join-Revival $unread
    Expect-True ($unreadLine.Contains('--model')) 'an empty catalog does not drop the recorded model'
    Expect-True ($unreadLine.Contains('missing-model')) 'the recorded model is kept when the catalog cannot be read'
}
finally {
    $env:PATH = $savedPath
    Remove-Item Env:AGENT_MODELS -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $root) {
        Remove-Item -LiteralPath $root -Recurse -Force
    }
}

if ($failures.Count -gt 0) {
    Write-Host "watchman-fresh-logic failed ($($failures.Count))"
    exit 1
}
Write-Host 'watchman-fresh-logic passed'
exit 0
