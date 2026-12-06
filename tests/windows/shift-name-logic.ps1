# A shift's name read from its punch list's title. The PowerShell half of tests/shift-name.bats.
# Run on macOS or Windows: pwsh -File tests/windows/shift-name-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force
$utf8 = New-Object Text.UTF8Encoding($false)
$failures = New-Object 'System.Collections.Generic.List[string]'
$dir = Join-Path ([IO.Path]::GetTempPath()) ("ns-shift-name-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null

function Expect-Name {
    param([string]$Text, [string]$Expected, [string]$Message)
    $path = Join-Path $dir 'list.md'
    [IO.File]::WriteAllText($path, $Text, $utf8)
    $actual = Get-NSShiftName $path
    if ($actual -cne $Expected) {
        $failures.Add("$Message (got '$actual')")
        Write-Host "FAIL: $Message (got '$actual')"
    }
}

try {
    $dash = [string][char]0x2014
    Expect-Name "# Punch List $dash Archive follow-ups`n`n## Items`n" 'Archive follow-ups' 'the title on the first line names the shift'
    Expect-Name "> **Private.** Never commit this plan.`n> Keep it local.`n`n<!--`nkept for tools`n-->`n# Punch List - A local UI`n" 'A local UI' 'a note, a comment and blank lines before the title are passed over'
    Expect-Name "Some text first.`n# Punch List $dash Late title`n" '' 'a first line that is neither a note nor the title names nothing'
} finally {
    Remove-Item -Recurse -Force -LiteralPath $dir
}

if ($failures.Count -gt 0) { exit 1 }
Write-Host 'shift name logic: ok'
