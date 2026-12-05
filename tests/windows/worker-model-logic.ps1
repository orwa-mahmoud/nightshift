# A worker launch carries the model and effort it was given, in each host's own spelling.
# Run on macOS or Windows: pwsh -File tests/windows/worker-model-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'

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

function Join-Flags {
    param($Choice)
    return ((@($Choice.Flags)) -join ' ')
}

$claude = Resolve-NSWorkerLaunchChoice 'claude' 'sonnet' 'high'
Expect-Equal '--model sonnet --effort high' (Join-Flags $claude) 'claude spells --model and --effort'
Expect-Equal 'sonnet' $claude.Model 'claude records the model'
Expect-Equal 'high' $claude.Effort 'claude records the effort'

$codex = Resolve-NSWorkerLaunchChoice 'codex' 'sonnet' 'high'
Expect-Equal '-m sonnet -c model_reasoning_effort=high' (Join-Flags $codex) 'codex spells -m and model_reasoning_effort'

$anti = Resolve-NSWorkerLaunchChoice 'antigravity' 'sonnet' 'high'
Expect-Equal '--model sonnet --effort high' (Join-Flags $anti) 'antigravity spells --model and --effort'

$joined = Resolve-NSWorkerLaunchChoice 'cursor' 'grok-4.7' 'xhigh'
Expect-Equal '--model grok-4.7-xhigh' (Join-Flags $joined) 'cursor joins a base name and an effort'
Expect-Equal 'grok-4.7-xhigh' $joined.Model 'the recorded cursor model is the joined id'
Expect-Equal 'xhigh' $joined.Effort 'the recorded cursor effort is the one asked'

$written = Resolve-NSWorkerLaunchChoice 'cursor' 'grok-4.7-xhigh' ''
Expect-Equal '--model grok-4.7-xhigh' (Join-Flags $written) 'a full cursor name is passed as written'
$same = Resolve-NSWorkerLaunchChoice 'cursor' 'grok-4.7-xhigh' 'xhigh'
Expect-Equal '--model grok-4.7-xhigh' (Join-Flags $same) 'the same effort is not a conflict'
Expect-Equal '' $same.Error 'the same effort leaves no error'

$clash = Resolve-NSWorkerLaunchChoice 'cursor' 'grok-4.7-xhigh' 'high'
Expect-Equal 'cursor model grok-4.7-xhigh already carries xhigh, and --effort is high' $clash.Error 'a different effort names both values'
$bracket = Resolve-NSWorkerLaunchChoice 'cursor' 'claude-opus-4-8[effort=high,fast=false]' 'xhigh'
Expect-True ($bracket.Error.Contains('already carries high') -and $bracket.Error.Contains('xhigh')) 'a bracket effort counts as carried'
$kept = Resolve-NSWorkerLaunchChoice 'cursor' 'claude-opus-4-8[effort=high,fast=false]' 'high'
Expect-Equal '' $kept.Error 'the same bracket effort is passed as written'
Expect-Equal '--model claude-opus-4-8[effort=high,fast=false]' (Join-Flags $kept) 'the bracket name is not rewritten'
$bare = Resolve-NSWorkerLaunchChoice 'cursor' '' 'high'
Expect-Equal 'cursor needs a model to carry --effort high' $bare.Error 'cursor effort without a model is refused'
$suffix = Resolve-NSWorkerLaunchChoice 'cursor' 'foo-xhigh-fast' 'xhigh'
Expect-True ($suffix.Error.Contains('xhigh-fast') -and $suffix.Error.Contains('--effort is xhigh')) 'the longest effort suffix wins'

$none = Resolve-NSWorkerLaunchChoice 'claude' '' ''
Expect-Equal '' (Join-Flags $none) 'no model and no effort adds no flag'
Expect-Equal '' $none.Model 'an empty choice records no model'
Expect-Equal '' $none.Effort 'an empty choice records no effort'

$passed = Resolve-NSWorkerLaunchChoice 'claude' 'sonnet' 'high' @('--model', 'other')
Expect-Equal '--effort high' (Join-Flags $passed) 'a passthrough --model wins'
Expect-True ((Join-Flags $passed) -notlike '*sonnet*') 'the common model is left off'
$noted = [pscustomobject]@{ Model = [string]$passed.Model; Effort = [string]$passed.Effort }
Set-NSWorkerPassthroughChoice $noted 'claude' @('--model', 'other')
Expect-Equal 'other' $noted.Model 'the passthrough model is what a revival would repeat'
$codexPassed = Resolve-NSWorkerLaunchChoice 'codex' 'sonnet' 'high' @('-m', 'other')
Expect-Equal '-c model_reasoning_effort=high' (Join-Flags $codexPassed) 'a passthrough -m wins'
$effortRead = Get-NSWorkerExtraValue 'effort' 'claude' @('--model', 'foo', '--effort', 'high')
Expect-Equal 'high' $effortRead 'an effort is not read from the model beside it'

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-worker-model-' + [guid]::NewGuid().ToString('N'))
$stubDir = Join-Path $root 'bin'
$log = Join-Path $root 'argv.txt'
$workspace = Join-Path $root 'project'
New-Item -ItemType Directory -Force -Path $stubDir, (Join-Path $workspace '.nightshift') | Out-Null
$savedPath = $env:PATH
$savedLog = $env:NS_ARGV_LOG
try {
    if ($env:OS -eq 'Windows_NT') {
        foreach ($name in @('claude', 'codex', 'agent')) {
            @"
@echo off
if /I "%~1"=="create-chat" (
  echo chat-77
  exit /b 0
)
echo %*>>"%NS_ARGV_LOG%"
"@ | Set-Content -LiteralPath (Join-Path $stubDir ($name + '.cmd')) -Encoding ascii
        }
    }
    else {
        foreach ($name in @('claude', 'codex', 'agent')) {
            $path = Join-Path $stubDir $name
            @'
#!/bin/sh
if [ "$1" = create-chat ]; then printf 'chat-77\n'; exit 0; fi
printf '%s\n' "$*" >>"$NS_ARGV_LOG"
'@ | Set-Content -LiteralPath $path -Encoding ascii
            & chmod +x $path
        }
    }
    $env:PATH = $stubDir + [IO.Path]::PathSeparator + $savedPath
    $env:NS_ARGV_LOG = $log

    function Invoke-Recorded {
        param([string]$HostName, [string]$Model, [string]$Effort)
        if (Test-Path -LiteralPath $log) { Remove-Item -LiteralPath $log -Force }
        $command = Invoke-NSHostBehaviour $HostName 'Get-NSHostWorkerCommand' @($workspace, 'host-default', $false, $Model, $Effort)
        if ($null -eq $command) { throw "$HostName returned no command" }
        if (-not [string]::IsNullOrEmpty([string]$command.Error)) { throw "$HostName error: $($command.Error)" }
        $argv = New-Object Collections.Generic.List[string]
        foreach ($part in @($command.Arguments)) { $argv.Add([string]$part) }
        $argv.Add('prompt')
        & $command.Name @($argv.ToArray())
        if (-not (Test-Path -LiteralPath $log)) { return '' }
        return ([IO.File]::ReadAllText($log)).TrimEnd()
    }

    $claudeLine = Invoke-Recorded 'claude' 'sonnet' 'high'
    Expect-True ($claudeLine -like 'claude --add-dir * --session-id * -p --model sonnet --effort high prompt') "claude's fake CLI recorded --model and --effort: $claudeLine"
    $plain = Invoke-Recorded 'claude' '' ''
    Expect-True ($plain -like 'claude --add-dir * --session-id * -p prompt' -and $plain -notlike '*--model*') "a flagless claude command stays today's: $plain"
    $codexLine = Invoke-Recorded 'codex' 'sonnet' 'high'
    Expect-True ($codexLine -like 'codex exec --add-dir * -m sonnet -c model_reasoning_effort=high prompt') "codex's fake CLI recorded -m and model_reasoning_effort: $codexLine"
    $cursorLine = Invoke-Recorded 'cursor' 'grok-4.7' 'xhigh'
    Expect-True ($cursorLine -like 'agent --resume=chat-77 -p --workspace * --output-format stream-json --model grok-4.7-xhigh prompt') "cursor's fake CLI recorded the joined id: $cursorLine"
    $cursorPlain = Invoke-Recorded 'cursor' '' ''
    Expect-True ($cursorPlain -like 'agent --resume=chat-77 -p --workspace * --output-format stream-json prompt' -and $cursorPlain -notlike '*--model*') "a flagless cursor command names no model: $cursorPlain"

    $planned = Invoke-NSHostBehaviour 'cursor' 'Get-NSHostWorkerCommand' @($workspace, 'host-default', $true, 'grok-4.7-xhigh', 'high')
    Expect-True ($planned.Error.Contains('grok-4.7-xhigh') -and $planned.Error.Contains('high')) 'a plan refuses the conflicting pair before a chat is minted'
    Expect-Equal 0 @($planned.Arguments).Count 'a refused plan mints no chat'
}
finally {
    $env:PATH = $savedPath
    if ($null -eq $savedLog) { Remove-Item Env:NS_ARGV_LOG -ErrorAction SilentlyContinue } else { $env:NS_ARGV_LOG = $savedLog }
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

$nsRoot = Join-Path ([IO.Path]::GetTempPath()) ('ns-worker-revive-' + [guid]::NewGuid().ToString('N'))
$ns = Join-Path $nsRoot '.nightshift'
try {
    New-Item -ItemType Directory -Force -Path $ns | Out-Null
    [IO.File]::WriteAllText((Join-Path $ns 'state-version'), "2`n")
    $resultPath = Get-NSLayoutPath $ns 'worker-result'
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $resultPath) | Out-Null
    [IO.File]::WriteAllText($resultPath, "host=claude`nmodel=sonnet`neffort=high`noutput=x`nstarted=now`n")
    $revive = New-Object Collections.Generic.List[string]
    foreach ($part in @('--resume', 'id', '-p', 'prompt')) { $revive.Add($part) }
    $null = Add-NSRevivalWorkerChoice $ns 'claude' 'claude' $revive
    Expect-Equal '--resume id -p --model sonnet --effort high prompt' ($revive -join ' ') 'a revival repeats the recorded model and effort'

    [IO.File]::WriteAllText($resultPath, "host=cursor`nmodel=grok-4.7-xhigh`neffort=xhigh`n")
    $already = New-Object Collections.Generic.List[string]
    foreach ($part in @('--resume=id', '-p', '--model', 'grok-4.7-xhigh', 'prompt')) { $already.Add($part) }
    $null = Add-NSRevivalWorkerChoice $ns 'cursor' 'agent' $already
    Expect-Equal 1 @($already | Where-Object { $_ -ceq '--model' }).Count 'a command that already names a model is not given a second one'

    [IO.File]::WriteAllText((Get-NSLayoutPath $ns 'cursor-launch'), "model=grok-4.7-xhigh`n")
    $known = New-Object Collections.Generic.List[string]
    foreach ($part in @('--resume=id', '-p', 'prompt')) { $known.Add($part) }
    $null = Add-NSRevivalWorkerChoice $ns 'cursor' 'agent' $known
    Expect-True (-not (($known -join ' ') -like '*--model*')) 'a cursor launch record that already decided the model is left as it is'

    $custom = New-Object Collections.Generic.List[string]
    $custom.Add('prompt')
    $null = Add-NSRevivalWorkerChoice $ns 'claude' 'my-agent' $custom
    Expect-Equal 'prompt' ($custom -join ' ') 'a custom command is left alone'
}
finally {
    Remove-Item -LiteralPath $nsRoot -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host ($failures.Count.ToString() + ' failed')
    exit 1
}
Write-Host 'ok'
exit 0
