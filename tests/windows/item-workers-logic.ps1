# Worker, Review and Fallback lines on Windows: the item, then the contract, then
# workers.helper.fallback. A usage-limit exit is started again on the next host
# when powershell.exe can launch the worker.
# Run on macOS or Windows: pwsh -File tests/windows/item-workers-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$plugin = Join-Path $repository 'plugins/nightshift'
Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking
$rulesTemplate = Join-Path $plugin 'config/nightshift-rules-template.json'
$hostExe = (Get-Process -Id $PID).Path
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)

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

function Invoke-Git { param([string]$Directory, [string[]]$Arguments) $null = Invoke-NSGitCommand $Directory $Arguments }

$sample = @"
Worker: ignored without a bullet
- Worker: Cursor, model grok-4.7, effort xhigh
- Review: none
- Fallback: codex model gpt-5 effort medium; then claude
- Worker: antigravity model sonnet
- Fallback: cursor model claude-opus-4-8[effort=high,fast=false]
"@
$parsed = @(Get-NSWorkerChoiceLines $sample)
Expect-Equal 5 $parsed.Count 'five entries: one worker, one review, three fallbacks'
Expect-Equal "worker`tcursor`tgrok-4.7`txhigh" $parsed[0] 'the host is lowercased and a trailing comma is not part of it'
Expect-Equal "review`tnone`t`t" $parsed[1] 'Review none means no reviewer'
Expect-Equal "fallback`tcodex`tgpt-5`tmedium" $parsed[2] 'the first fallback entry'
Expect-Equal "fallback`tclaude`t`t" $parsed[3] 'then starts the next entry'
Expect-Equal "fallback`tcursor`tclaude-opus-4-8[effort=high,fast=false]`t`t" $parsed[4] 'a comma inside a model id stays'

Expect-True (Test-NSWorkerUsageLimit 'You have hit your usage limit') 'a usage limit is recognised'
Expect-True (Test-NSWorkerUsageLimit 'Rate limit reached') 'a rate limit is recognised'
Expect-True (-not (Test-NSWorkerUsageLimit 'Workspace Trust Required')) 'a trust prompt is not a usage limit'

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-item-workers-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
$savedPath = $env:PATH
$savedRun = $env:NIGHTSHIFT_RUN
try {
    $ws = Join-Path $root 'prec'
    $ns = Join-Path $ws '.nightshift'
    $null = New-Item -ItemType Directory -Path (Join-Path $ns 'runs/prec') -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $ns 'rules.json')
    [IO.File]::WriteAllText((Join-Path $ns 'state-version'), "3`n", $utf8)
    $rulesPath = Join-Path $ns 'rules.json'
    $rules = [IO.File]::ReadAllText($rulesPath) | ConvertFrom-Json
    $rules.workers.helper.fallback = @(
        [pscustomobject]@{ host = 'cursor'; model = 'grok-4.7'; effort = 'low' }
    )
    [IO.File]::WriteAllText($rulesPath, ($rules | ConvertTo-Json -Depth 8), $utf8)

    function Set-PrecList {
        param([string]$Text)
        [IO.File]::WriteAllText((Join-Path $ns 'runs/prec/punch-list.md'), $Text, $utf8)
    }

    Set-PrecList @"
# Punch List - Prec

## Contract

- Worker: antigravity model sonnet effort low
- Fallback: codex model gpt-5 effort medium; cursor model grok-4.7 effort xhigh

## Gates

- Fallback: claude model should-not-count effort high

## Items

- [ ] **1. One.** <!-- id: ab12 -->
  - Verify: true
  - Worker: claude model sonnet effort high
  - Fallback: claude model sonnet effort high; antigravity model sonnet effort low
"@
    $env:NIGHTSHIFT_RUN = 'prec'
    Expect-Equal "claude`tsonnet`thigh" (Get-NSItemFallbackNext $ws 'ab12' '') 'the item beats the contract'
    Expect-Equal "antigravity`tsonnet`tlow" (Get-NSItemFallbackNext $ws 'ab12' "claude`tsonnet`thigh") 'the next item entry'
    Expect-Equal '' (Get-NSItemFallbackNext $ws 'ab12' "claude`tsonnet`thigh;antigravity`tsonnet`tlow") 'an exhausted item list does not fall through'

    Set-PrecList @"
# Punch List - Prec

## Contract

- Fallback: codex model gpt-5 effort medium

## Gates

- Fallback: claude model should-not-count effort high

## Items

- [ ] **1. One.** <!-- id: ab12 -->
  - Verify: true
"@
    Expect-Equal "codex`tgpt-5`tmedium" (Get-NSItemFallbackNext $ws 'ab12' '') 'the contract beats the rules file'

    Set-PrecList @"
# Punch List - Prec

## Contract

- Work in the run.

## Items

- [ ] **1. One.** <!-- id: ab12 -->
  - Verify: true
"@
    Expect-Equal "cursor`tgrok-4.7`tlow" (Get-NSItemFallbackNext $ws 'ab12' '') 'one rules entry is a fallback'
    $rules.workers.helper.fallback = @(
        [pscustomobject]@{ host = 'codex'; model = 'gpt-5'; effort = 'medium' },
        [pscustomobject]@{ host = 'claude'; model = 'sonnet'; effort = 'high' }
    )
    [IO.File]::WriteAllText($rulesPath, ($rules | ConvertTo-Json -Depth 8), $utf8)
    Expect-Equal "claude`tsonnet`thigh" (Get-NSItemFallbackNext $ws 'ab12' "codex`tgpt-5`tmedium") 'the second rules entry'

    $env:NIGHTSHIFT_RUN = 'prec'
    Write-NSItemFallbackNote $ws 'ab12' 'claude' 'sonnet' 'high' 'codex' 'gpt-5' 'medium'
    $receipt = @(Get-ChildItem -LiteralPath (Join-Path $ns 'runs/prec/receipts') -Filter '*.md')[0].FullName
    Expect-True ($receipt.Length -gt 0) 'the note created a receipt'
    [IO.File]::SetLastWriteTimeUtc($receipt, [DateTime]::SpecifyKind([DateTime]'2020-01-01', 'Utc'))
    $before = [IO.File]::GetLastWriteTimeUtc($receipt)
    Write-NSItemFallbackNote $ws 'ab12' 'claude' 'sonnet' 'high' 'codex' 'gpt-5' 'medium'
    $after = [IO.File]::GetLastWriteTimeUtc($receipt)
    Expect-True ($before -eq $after) 'a second note keeps the receipt time'
    $body = [IO.File]::ReadAllText($receipt)
    Expect-True ($body.Contains('claude, model sonnet, effort high exited on a usage limit; codex, model gpt-5, effort medium took over.')) 'the note names both launches'

    if ($null -eq (Get-Command powershell.exe -ErrorAction SilentlyContinue)) {
        Write-Host 'skip launch: powershell.exe is not installed'
    }
    else {
        $stub = Join-Path $root 'stub-bin'
        $null = New-Item -ItemType Directory -Path $stub -Force
        $calls = Join-Path $root 'calls.txt'
        if (Test-NSWindows) {
            $cmd = @"
@echo off
if /I "%~n0"=="agent" if /I "%~1"=="create-chat" (
  echo chat-77
  exit /b 0
)
echo %~n0>>"%FAKE_AGENT_CALLS%"
if /I "%~n0"=="%NS_FAIL_BIN%" (
  echo %NS_FAIL_TEXT% 1>&2
  exit /b 1
)
powershell.exe -NoProfile -NonInteractive -Command "Start-Sleep -Seconds 30"
"@
            foreach ($name in @('claude', 'codex', 'agent')) {
                [IO.File]::WriteAllText((Join-Path $stub "$name.cmd"), $cmd, $utf8)
            }
        }
        else {
            $sh = @'
#!/bin/sh
name=$(basename "$0")
if [ "$name" = agent ] && [ "$1" = create-chat ]; then
  echo chat-77
  exit 0
fi
echo "$name" >>"$FAKE_AGENT_CALLS"
if [ "$name" = "$NS_FAIL_BIN" ]; then
  printf '%s\n' "$NS_FAIL_TEXT" >&2
  exit 1
fi
exec sleep 30
'@
            foreach ($name in @('claude', 'codex', 'agent')) {
                $path = Join-Path $stub $name
                [IO.File]::WriteAllText($path, $sh, $utf8)
                & chmod +x $path
            }
        }
        $env:PATH = $stub + [IO.Path]::PathSeparator + $savedPath
        $env:FAKE_AGENT_CALLS = $calls
        $env:NIGHTSHIFT_WORKER_SETTLE_SECONDS = '1'
        if (Test-Path Env:NIGHTSHIFT_WATCH_AGENT) { Remove-Item Env:NIGHTSHIFT_WATCH_AGENT }
        if (Test-Path Env:NIGHTSHIFT_FALLBACK_TRIED) { Remove-Item Env:NIGHTSHIFT_FALLBACK_TRIED }

        function New-HelperParent {
            param([string]$Path)
            $siteNs = Join-Path $Path '.nightshift'
            $repo = Join-Path $Path 'repo'
            $null = New-Item -ItemType Directory -Path (Join-Path $siteNs 'run'), (Join-Path $siteNs 'runs'), (Join-Path $siteNs 'staging/plans'), $repo -Force
            Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $siteNs 'rules.json')
            [IO.File]::WriteAllText((Join-Path $siteNs 'state-version'), "3`n", $utf8)
            Invoke-Git $repo @('init', '-q')
            Invoke-Git $repo @('config', 'user.email', 'dev@example.com')
            Invoke-Git $repo @('config', 'user.name', 'tester')
            [IO.File]::WriteAllText((Join-Path $repo 'app.txt'), "app`n", $utf8)
            Invoke-Git $repo @('add', 'app.txt')
            Invoke-Git $repo @('commit', '-q', '-m', 'app')
            [IO.File]::AppendAllText((Join-Path $repo 'app.txt'), "owner work in progress`n", $utf8)
            [IO.File]::WriteAllText((Join-Path $repo 'notes.txt'), "notes`n", $utf8)
            [IO.File]::WriteAllText((Join-Path $siteNs 'run/work-target'), (Resolve-NSCanonicalPath $repo) + "`n", $utf8)
            [IO.File]::WriteAllText((Join-Path $siteNs 'run/work-mode'), "repository`n", $utf8)
            $plan = Join-Path $siteNs 'staging/plans/export-csv.md'
            [IO.File]::WriteAllText($plan, "# Punch List - Export CSV`n`n## Contract`n`n- Work in the run.`n`n## Gates`n`n## Items`n`n- [ ] **1. Do Export CSV.**`n  - Verify: true`n  - Commit: ``feat: x```n", $utf8)
            $previous = $ErrorActionPreference
            $ErrorActionPreference = 'Continue'
            $env:NIGHTSHIFT_RUN = $null
            try {
                $startedRun = @(& $hostExe -NoProfile -NonInteractive -File (Join-Path $plugin 'runtime/windows/start-run.ps1') -Project $Path -Plan 'Export CSV' -HostName claude 2>&1 | ForEach-Object { [string]$_ })
            }
            finally { $ErrorActionPreference = $previous }
            Expect-True ($LASTEXITCODE -eq 0) "start-run: $($startedRun -join ' | ')"
            $list = Join-Path $siteNs 'runs/export-csv/punch-list.md'
            [IO.File]::WriteAllText($list, ([IO.File]::ReadAllText($list) -creplace '<!-- id: [a-z0-9]+ -->', '<!-- id: ab12 -->'), $utf8)
            [IO.File]::WriteAllText((Join-Path $siteNs 'runs/export-csv/run/.shift-armed'), '', $utf8)
            $env:NIGHTSHIFT_RUN = 'export-csv'
            try { $tree = Resolve-NSWorkTarget $Path } finally { $env:NIGHTSHIFT_RUN = $null }
            [IO.File]::WriteAllText((Join-Path $tree 'parent.txt'), "parent change`n", $utf8)
            Invoke-Git $tree @('add', 'parent.txt')
            Invoke-Git $tree @('-c', 'user.name=t', '-c', 'user.email=t@example.com', 'commit', '-q', '-m', 'feat: parent')
            return (Resolve-NSCanonicalPath $Path)
        }

        function Invoke-Pair {
            param([string]$Path, [string]$HostName, [string[]]$CliArgs)
            $previous = $ErrorActionPreference
            $ErrorActionPreference = 'Continue'
            $env:NIGHTSHIFT_RUN = 'export-csv'
            if (Test-Path Env:NIGHTSHIFT_FALLBACK_TRIED) { Remove-Item Env:NIGHTSHIFT_FALLBACK_TRIED }
            try {
                $out = @(& $hostExe -NoProfile -NonInteractive -File (Join-Path $plugin 'runtime/windows/start-helper.ps1') -Project $Path -Item 'ab12' -HostName $HostName @CliArgs 2>&1 | ForEach-Object { [string]$_ })
                return [pscustomobject]@{ ExitCode = $LASTEXITCODE; Text = ($out -join "`n") }
            }
            finally {
                $ErrorActionPreference = $previous
                $env:NIGHTSHIFT_RUN = $null
            }
        }

        $pairs = @(
            @{ From = 'claude'; FromBin = 'claude'; Model = 'sonnet'; Effort = 'high'; To = 'codex'; ToBin = 'codex'; ToModel = 'gpt-5'; ToEffort = 'medium'; Recorded = 'gpt-5' },
            @{ From = 'codex'; FromBin = 'codex'; Model = 'gpt-5'; Effort = 'medium'; To = 'cursor'; ToBin = 'agent'; ToModel = 'grok-4.7'; ToEffort = 'xhigh'; Recorded = 'grok-4.7-xhigh' },
            @{ From = 'cursor'; FromBin = 'agent'; Model = 'grok-4.7'; Effort = 'xhigh'; To = 'claude'; ToBin = 'claude'; ToModel = 'sonnet'; ToEffort = 'high'; Recorded = 'sonnet' }
        )
        foreach ($pair in $pairs) {
            [IO.File]::WriteAllText($calls, '', $utf8)
            $site = New-HelperParent (Join-Path $root ("pair-" + $pair.From))
            $list = Join-Path $site '.nightshift/runs/export-csv/punch-list.md'
            [IO.File]::AppendAllText($list, ("  - Worker: {0} model {1} effort {2}`n  - Fallback: {3} model {4} effort {5}`n" -f $pair.From, $pair.Model, $pair.Effort, $pair.To, $pair.ToModel, $pair.ToEffort), $utf8)
            $env:NS_FAIL_BIN = $pair.FromBin
            $env:NS_FAIL_TEXT = 'usage limit reached'
            $run = Invoke-Pair $site $pair.From @('-Model', $pair.Model, '-Effort', $pair.Effort)
            Expect-True ($run.ExitCode -eq 0) ("{0} to {1}: {2}" -f $pair.From, $pair.To, $run.Text)
            $logged = @([IO.File]::ReadAllLines($calls) | ForEach-Object { $_.Trim() } | Where-Object { $_.Length -gt 0 })
            Expect-Equal $pair.FromBin $logged[0] ("{0} was tried first" -f $pair.From)
            Expect-Equal $pair.ToBin $logged[1] ("{0} took over" -f $pair.To)
            $result = Join-Path $site '.nightshift/runs/export-csv/helpers/helper-ab12/run/worker-result'
            $resultText = [IO.File]::ReadAllText($result)
            Expect-True ($resultText.Contains("host=$($pair.To)")) ("worker-result names {0}" -f $pair.To)
            Expect-True ($resultText.Contains("model=$($pair.Recorded)")) ("worker-result records {0}" -f $pair.Recorded)
            $note = ("{0}, model {1}, effort {2} exited on a usage limit; {3}, model {4}, effort {5} took over." -f $pair.From, $pair.Model, $pair.Effort, $pair.To, $pair.ToModel, $pair.ToEffort)
            $receipts = Join-Path $site '.nightshift/runs/export-csv/receipts'
            $found = $false
            foreach ($file in @(Get-ChildItem -LiteralPath $receipts -Filter '*.md' -ErrorAction SilentlyContinue)) {
                if ([IO.File]::ReadAllText($file.FullName).Contains($note)) { $found = $true }
            }
            Expect-True $found "the receipt names $($pair.From) and $($pair.To)"
            $env:NIGHTSHIFT_RUN = 'export-csv-helper-ab12'
            try { $null = Stop-NSHelper (Join-Path $site '.nightshift') 'export-csv-helper-ab12' 'test over' }
            catch { }
            finally { $env:NIGHTSHIFT_RUN = $null }
        }

        [IO.File]::WriteAllText($calls, '', $utf8)
        $trust = New-HelperParent (Join-Path $root 'pair-trust')
        [IO.File]::AppendAllText((Join-Path $trust '.nightshift/runs/export-csv/punch-list.md'), "  - Fallback: codex model gpt-5 effort medium`n", $utf8)
        $env:NS_FAIL_BIN = 'claude'
        $env:NS_FAIL_TEXT = 'Workspace Trust Required'
        $run = Invoke-Pair $trust 'claude' @('-Model', 'sonnet', '-Effort', 'high')
        Expect-True ($run.ExitCode -eq 1 -and $run.Text.Contains('Workspace Trust Required')) "trust stays a retry: $($run.Text)"
        Expect-True (-not $run.Text.Contains('took over')) 'a trust prompt does not take the next host'
        $logged = @([IO.File]::ReadAllLines($calls) | ForEach-Object { $_.Trim() } | Where-Object { $_.Length -gt 0 })
        Expect-Equal 1 $logged.Count 'only the first host was started'
    }
}
finally {
    $env:PATH = $savedPath
    $env:NIGHTSHIFT_RUN = $savedRun
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host ($failures.Count.ToString() + ' failed')
    exit 1
}
Write-Host 'ok'
exit 0
