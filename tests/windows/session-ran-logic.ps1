# A receipt session names the host, the model and the effort it ran with. The PowerShell half of
# tests/session-ran.bats. Run on macOS or Windows: pwsh -File tests/windows/session-ran-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$rulesTemplate = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$dot = [string][char]0x00B7

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Cell {
    param([string]$HostName, [string]$Model, [string]$Effort)
    return ($HostName + ' ' + $dot + ' ' + $Model + ' ' + $dot + ' ' + $Effort)
}

$ledger = @(
    '- 1000 1600 600 1 1 ticked host=claude/sonnet effort=high'
    '- 1600 2200 600 1 1 ticked host=codex/gpt-5.5 effort=medium'
    '- 2200 2800 600 1 1 ticked host=cursor/grok-4.7-xhigh effort=xhigh'
    '- 2800 3400 600 1 1 ticked host=antigravity/agy-1 effort=max'
    '- 3400 4000 600 1 1 ticked host=cursor/grok-4.7-xhigh'
)
$section = (Get-NSReceiptUsageSection $ledger) -join "`n"
Expect-True ($section.Contains('| # | Shift | Host ' + $dot + ' model ' + $dot + ' effort |')) 'the sessions header names the effort'
Expect-True ($section.Contains((Cell 'claude' 'sonnet' 'high'))) 'claude names its recorded effort'
Expect-True ($section.Contains((Cell 'codex' 'gpt-5.5' 'medium'))) 'codex names its recorded effort'
Expect-True ($section.Contains((Cell 'cursor' 'grok-4.7-xhigh' 'xhigh'))) 'a recorded xhigh stays xhigh'
Expect-True ($section.Contains((Cell 'antigravity' 'agy-1' 'max'))) 'antigravity names its recorded effort'
Expect-True ($section.Contains((Cell 'cursor' 'grok-4.7-xhigh' 'unavailable'))) 'a model id is not read as an effort'
$joined = (Get-NSReceiptUsageSection @('- 1000 1600 600 1 1 ticked host=claude/sonnet+codex/gpt-5.5 effort=low')) -join "`n"
Expect-True ($joined.Contains((Cell 'claude' 'sonnet' 'low') + ' + ' + (Cell 'codex' 'gpt-5.5' 'low'))) 'one effort covers every host in the session'

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-session-ran-' + [guid]::NewGuid().ToString('N'))
try {
    $page = Join-Path $root 'page'
    $ns = Join-Path $page '.nightshift'
    $null = New-Item -ItemType Directory -Path (Join-Path $ns 'receipts') -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $ns 'rules.json') -Force
    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'), "## Items`n- [x] **1. Show it.** <!-- id: aa11 -->`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $ns '.shift-armed'), '', $utf8)
    $receipt = Get-NSReceiptPath $page '1. Show it.'
    $body = @(
        '<!-- usage -->'
        '<!-- session-data'
        '- 1000 1600 600 1 1 ticked host=claude/claude-opus-5-5 effort=high'
        '- 1600 2200 600 1 1 ticked host=codex/gpt-5.5 effort=medium'
        '- 2200 2800 600 1 1 ticked host=cursor/grok-4.7-xhigh effort=xhigh'
        '- 2800 3400 600 1 1 ticked host=antigravity/agy-1 effort=max'
        '- 3400 4000 600 1 1 ticked host=cursor/grok-4.7-xhigh'
        '-->'
        '<!-- /usage -->'
        ''
    ) -join "`n"
    [IO.File]::WriteAllText($receipt, $body, $utf8)
    $ran = (Cell 'claude' 'claude-opus-5-5' 'high') + ', ' + (Cell 'codex' 'gpt-5.5' 'medium') + ', ' +
        (Cell 'cursor' 'grok-4.7-xhigh' 'xhigh') + ', ' + (Cell 'antigravity' 'agy-1' 'max') + ', ' +
        (Cell 'cursor' 'grok-4.7-xhigh' 'unavailable')
    Expect-True ((Get-NSReceiptsRanLine $page) -ceq $ran) "the morning line lists each session ($ran)"
    $morning = Get-NSMorningReceipt -Workspace $page -View 'owner'
    Expect-True ($morning.Contains('- Host: ' + $ran)) 'the morning page uses that line'
    $savedTz = $env:TZ
    $env:TZ = 'UTC'
    try { Write-NSReceiptsIndex $page } finally { $env:TZ = $savedTz }
    $index = [IO.File]::ReadAllText((Join-Path $ns 'receipts/README.md'))
    Expect-True ($index.Contains('| 1. Show it. | ticked | main worker ' + $dot + ' Opus 5.5 + gpt-5.5 + grok-4.7-xhigh + agy-1 |')) `
        'the index names the models beside the worker'

    $helper = Join-Path $root 'helper.md'
    [IO.File]::WriteAllText($helper, ("<!-- usage -->`n<!-- session-data`n- 1000 1600 600 1 1 ticked host=codex/gpt-5.5 run=shift-helper-aa11`n-->`n<!-- /usage -->`n"), $utf8)
    $facts = Get-NSReceiptSpanFacts $helper 'shift'
    Expect-True ((Format-NSIndexWorker $facts.Workers $facts.Models) -ceq ('helper ' + $dot + ' codex ' + $dot + ' gpt-5.5')) `
        'a helper row keeps its model beside the host'
    [IO.File]::WriteAllText($helper, ("<!-- usage -->`n<!-- session-data`n- 1000 1600 600 1 1 ticked host=cursor/- run=shift-helper-aa11`n-->`n<!-- /usage -->`n"), $utf8)
    $facts = Get-NSReceiptSpanFacts $helper 'shift'
    Expect-True ((Format-NSIndexWorker $facts.Workers $facts.Models) -ceq ('helper ' + $dot + ' cursor')) `
        'a host already named in the worker cell is not repeated'

    $close = Join-Path $root 'close'
    $cns = Join-Path $close '.nightshift'
    $null = New-Item -ItemType Directory -Path $cns -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $cns 'rules.json') -Force
    [IO.File]::WriteAllText((Join-Path $cns 'state-version'), "2`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $cns 'punch-list.md'), "## Items`n- [ ] **1. Show it.**`n", $utf8)
    $result = Get-NSLayoutPath $cns 'worker-result'
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $result) -Force
    [IO.File]::WriteAllText($result, "host=cursor`nmodel=grok-4.7-xhigh`neffort=high`n", $utf8)
    Expect-True ((Get-NSSessionLaunchEffort $cns) -ceq 'high') 'the launch record is where the effort is read'
    $null = Write-NSUsageMark $cns 'open' 'tick' 1000 'input=0,output=0' 'cursor/grok-4.7-xhigh:input=0,output=0'
    $null = Write-NSUsageMark $cns '1. Show it.' 'tick' 1600 'input=10,output=1' 'cursor/grok-4.7-xhigh:input=10,output=1'
    Invoke-NSGateSessionRow $cns $close '1. Show it.' 'ticked'
    $closed = [IO.File]::ReadAllText((Get-NSReceiptPath $close '1. Show it.'))
    Expect-True ($closed.Contains('host=cursor/grok-4.7-xhigh')) 'the closed session keeps the transcript model'
    Expect-True ($closed.Contains('effort=high')) 'the closed session stores the launch effort'
    Expect-True ($closed.Contains((Cell 'cursor' 'grok-4.7-xhigh' 'high'))) 'the row shows that effort, not the model id'
    [IO.File]::WriteAllText($result, "host=cursor`nmodel=grok-4.7-xhigh`n", $utf8)
    Expect-True ((Get-NSSessionLaunchEffort $cns).Length -eq 0) 'no effort line is empty, not a guess from the model id'
}
finally {
    if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue }
}

if ($failures.Count -gt 0) {
    Write-Host "session-ran-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'session-ran-logic passed'
exit 0
