# The table of shifts at the top of the history index. tests/history-table.bats compares it with Bash.
# Run on macOS or Windows: pwsh -File tests/windows/history-table-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-history-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
try {
    $file = Join-Path $root 'history-index.md'
    $dash = [string][char]0x2014
    $text = "# Archived shifts`n`n## a1 $dash One (0.1.0)`n`nending: done`nduration: 2026-01-02`n"
    [IO.File]::WriteAllText($file, $text, (New-Object Text.UTF8Encoding($false)))
    Update-NSHistoryTable $root
    $first = [IO.File]::ReadAllText($file)
    $row = '| 2026-01-02 | [One (0.1.0)](#a1--one-010) | unavailable | unavailable | done |'
    if (-not $first.Contains($row)) { throw "the entry has its row: $first" }
    if (-not $first.EndsWith("ending: done`nduration: 2026-01-02`n", [StringComparison]::Ordinal)) { throw "the entry is unchanged: $first" }
    Update-NSHistoryTable $root
    if ([IO.File]::ReadAllText($file) -cne $first) { throw 'a second run changes nothing' }
}
finally { Remove-Item -LiteralPath $root -Recurse -Force }
Write-Host 'history-table logic passed'
