# Who does the work, on a project and on one item. The PowerShell half of tests/workers.bats.
# Run on macOS or Windows: pwsh -File tests/windows/workers-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$workers = Join-Path $repository 'plugins/nightshift/runtime/windows/workers.ps1'
$template = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$hostExe = (Get-Process -Id $PID).Path
$utf8 = New-Object Text.UTF8Encoding($false)
$failures = New-Object 'System.Collections.Generic.List[string]'
Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue
Remove-Item Env:NIGHTSHIFT_WORKSPACE -ErrorAction SilentlyContinue

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Read-Text {
    param([string]$Path)
    return [IO.File]::ReadAllText($Path, $utf8)
}

function Invoke-Workers {
    param([string[]]$Arguments)
    $argv = @('-NoProfile', '-NonInteractive', '-File', $workers) + $Arguments
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $text = & $hostExe @argv 2>&1 | Out-String
        $code = $LASTEXITCODE
    }
    finally { $ErrorActionPreference = $previous }
    if ($null -eq $code) { $code = 1 }
    return @($code, ($text -replace "`r", ''))
}

function New-Site {
    param([string]$Name)
    $path = Join-Path $root $Name
    $ns = Join-Path $path '.nightshift'
    $plans = Join-Path (Join-Path $ns 'staging') 'plans'
    $live = Join-Path (Join-Path $ns 'runs') 'live'
    $null = New-Item -ItemType Directory -Path $plans, (Join-Path $ns 'run'), (Join-Path $live 'run') -Force
    [IO.File]::WriteAllText((Join-Path $ns 'state-version'), "3`n", $utf8)
    [IO.File]::Copy($template, (Join-Path $ns 'rules.json'))
    return $path
}

$plan = @(
    '# Punch List - Alpha'
    ''
    '## Items'
    ''
    '- [ ] **1. First.** <!-- id: aa11 -->'
    '  - Verify: the lines'
    ''
    '- [ ] **2. Second.** <!-- id: bb22 -->'
    '  - Worker: claude'
    ''
    '## Notes'
    ''
    'Leave this note.'
) -join "`n"
$plan = $plan + "`n"

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-workers-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
try {
    $keep = New-Site 'keep'
    $rules = Join-Path (Join-Path $keep '.nightshift') 'rules.json'
    $raw = Read-Text $rules
    $helperFallback = '"helper": {' + "`n" + '      "host": "",' + "`n" + '      "model": "",' + "`n" + '      "effort": "",' + "`n" + '      "fallback": []'
    $withFallback = $helperFallback.Replace('"fallback": []', '"fallback": [{"effort": "high", "host": "claude", "model": "opus"}]')
    Expect-True ($raw.Contains($helperFallback)) 'the template still has an empty helper fallback'
    [IO.File]::WriteAllText($rules, $raw.Replace($helperFallback, $withFallback), $utf8)

    $set = Invoke-Workers @('-Project', $keep, '-Role', 'helper', '-HostName', 'cursor', '-Model', 'grok-4.7', '-Effort', 'xhigh')
    $doc = (Read-Text $rules) | ConvertFrom-Json
    $fallback = @($doc.workers.helper.fallback)
    Expect-True ($set[0] -eq 0) 'setting a helper default finishes'
    Expect-True ($doc.workers.helper.host -ceq 'cursor') 'the helper host is cursor'
    Expect-True ($doc.workers.helper.model -ceq 'grok-4.7') 'the helper model is kept'
    Expect-True ($doc.workers.helper.effort -ceq 'xhigh') 'the helper effort is kept'
    Expect-True ($fallback[0].host -ceq 'claude') 'the helper fallback stays'
    Expect-True ($doc.workers.coordinator.waitMinutes -eq 20) 'the coordinator wait stays'
    Expect-True ((Read-Text $rules).Contains('docker\\.sock')) 'a pattern with backslashes stays'

    $later = Invoke-Workers @('-Project', $keep, '-Role', 'helper', '-HostName', 'codex')
    $laterDoc = (Read-Text $rules) | ConvertFrom-Json
    Expect-True ($later[0] -eq 0) 'a later host change finishes'
    Expect-True ($laterDoc.workers.helper.host -ceq 'codex') 'the later host replaces the first'
    Expect-True ($laterDoc.workers.helper.model -ceq 'grok-4.7') 'a host change keeps the model'
    Expect-True ($laterDoc.workers.helper.effort -ceq 'xhigh') 'a host change keeps the effort'

    $bare = Invoke-Workers @('-Project', $keep, '-Role', 'helper')
    Expect-True ($bare[0] -eq 1) 'a role with no field is usage'

    $effort = New-Site 'effort'
    $effortRules = Join-Path (Join-Path $effort '.nightshift') 'rules.json'
    $seed = Invoke-Workers @('-Project', $effort, '-Role', 'helper', '-HostName', 'cursor', '-Model', 'opus', '-Effort', 'high')
    $beforeClear = Read-Text $effortRules
    $cleared = Invoke-Workers @('-Project', $effort, '-Role', 'helper', '-Model', '')
    Expect-True ($seed[0] -eq 0) 'the effort seed finishes'
    Expect-True ($cleared[0] -eq 2) 'clearing the model while an effort remains is refused'
    Expect-True ((Read-Text $effortRules) -ceq $beforeClear) 'the refusal leaves rules.json'

    $armed = New-Site 'armed'
    $armedRules = Join-Path (Join-Path $armed '.nightshift') 'rules.json'
    $beforeArm = Read-Text $armedRules
    $marker = Join-Path (Join-Path (Join-Path (Join-Path $armed '.nightshift') 'runs') 'live') 'run'
    [IO.File]::WriteAllText((Join-Path $marker '.shift-armed'), '', $utf8)
    $refused = Invoke-Workers @('-Project', $armed, '-Role', 'helper', '-HostName', 'cursor')
    Expect-True ($refused[0] -eq 2) 'a live shift refuses a default'
    Expect-True ((Read-Text $armedRules) -ceq $beforeArm) 'a live shift leaves the defaults'

    $item = New-Site 'item'
    $alpha = Join-Path (Join-Path (Join-Path (Join-Path $item '.nightshift') 'staging') 'plans') 'alpha.md'
    [IO.File]::WriteAllText($alpha, $plan, $utf8)
    $written = Invoke-Workers @(
        '-Project', $item, '-Plan', 'Alpha', '-Item', 'aa11',
        '-Worker', 'cursor model grok-4.7 effort xhigh',
        '-Review', 'none',
        '-Fallback', 'cursor model gpt-5.6-sol-xhigh; claude'
    )
    $alphaText = Read-Text $alpha
    Expect-True ($written[0] -eq 0) 'an item assignment finishes'
    Expect-True ($alphaText.Contains('  - Worker: cursor model grok-4.7 effort xhigh')) 'the worker line is written'
    Expect-True ($alphaText.Contains('  - Review: none')) 'the review line is none'
    Expect-True ($alphaText.Contains('  - Fallback: cursor model gpt-5.6-sol-xhigh; claude')) 'the fallback line is written'
    Expect-True ($alphaText.Contains('  - Worker: claude')) 'the other item keeps its worker'
    Expect-True ($alphaText.Contains('## Notes')) 'the notes stay'

    $missing = Invoke-Workers @('-Project', $item, '-Plan', 'Alpha', '-Item', 'zzzz', '-Worker', 'cursor')
    Expect-True ($missing[0] -eq 2) 'a missing item is refused'

    $list = Join-Path (Join-Path (Join-Path (Join-Path $item '.nightshift') 'runs') 'live') 'punch-list.md'
    [IO.File]::WriteAllText($list, $plan.Replace('aa11', 'cc33'), $utf8)
    $runItem = Invoke-Workers @('-Project', $item, '-Run', 'live', '-Item', 'cc33', '-Worker', 'cursor', '-Review', 'none')
    $listText = Read-Text $list
    Expect-True ($runItem[0] -eq 0) 'a run item assignment finishes'
    Expect-True ($listText.Contains('  - Worker: cursor')) 'the run item has its worker'
    Expect-True ($listText.Contains('  - Review: none')) 'the run item has its review'
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "workers-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'workers-logic passed'
exit 0
