# The person's project list on the Windows runtime.
# Run on macOS or Windows: pwsh -File tests/windows/projects-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$plugin = Join-Path $repository 'plugins/nightshift'
$helper = Join-Path $plugin 'runtime/windows/projects.ps1'
$scaffold = Join-Path $plugin 'runtime/windows/scaffold.ps1'
$failures = New-Object 'System.Collections.Generic.List[string]'

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Invoke-Projects {
    param([Parameter(Mandatory = $true)][string[]]$Arguments)
    $out = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N') + '.projects-out')
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $helper @Arguments > $out 2>&1
        $code = $LASTEXITCODE
        $text = ''
        if (Test-Path -LiteralPath $out) { $text = ([IO.File]::ReadAllText($out)).TrimEnd("`r", "`n") }
        return [pscustomobject]@{ ExitCode = $code; Text = $text }
    }
    finally {
        $ErrorActionPreference = $previous
        Remove-Item -LiteralPath $out -Force -ErrorAction SilentlyContinue
    }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-projects-logic-' + [guid]::NewGuid().ToString('N'))
$appdata = Join-Path $root 'appdata'
$ws = Join-Path $root 'workspace'
$other = Join-Path $root 'other'
[void](New-Item -ItemType Directory -Path $appdata -Force)
[void](New-Item -ItemType Directory -Path $ws -Force)
[void](New-Item -ItemType Directory -Path $other -Force)
$env:APPDATA = $appdata
$env:XDG_CONFIG_HOME = Join-Path $root 'not-used'

try {
    Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking
    $listed = Get-NSProjectsFile
    $expect = Join-Path (Join-Path $appdata 'nightshift') 'projects.md'
    Expect-True ($listed -eq $expect) "list file is Application Data: $listed"

    $outside = '/Users/ada/.config/nightshift/projects.md'
    if (Test-NSWindows) { $outside = 'C:\Users\ada\.config\nightshift\projects.md' }
    Expect-True (-not (Test-NSProjectsAuto -Workspace $root -File $outside)) `
        'a temporary workspace is not recorded into a config folder outside temp'
    Expect-True (Test-NSProjectsAuto -Workspace $ws -File $expect) `
        'a temporary workspace is recorded when the list file is in temp'

    $added = Invoke-Projects @('add', $ws)
    Expect-True ($added.ExitCode -eq 0) "add exits 0: $($added.Text)"
    Expect-True ($added.Text.StartsWith('added' + "`t")) "add says added: $($added.Text)"
    $again = Invoke-Projects @('-Project', $ws, 'add')
    Expect-True ($again.ExitCode -eq 0) "second add exits 0: $($again.Text)"
    Expect-True ($again.Text.StartsWith('already' + "`t")) "second add says already: $($again.Text)"
    $body = [IO.File]::ReadAllText($expect).TrimEnd("`r", "`n")
    Expect-True (($body -split "`n").Count -eq 1) "one path after two adds: $body"

    $scaffoldOut = Join-Path $root 'scaffold.txt'
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -File $scaffold -Project $ws > $scaffoldOut 2>&1
        $scaffoldCode = $LASTEXITCODE
    }
    finally { $ErrorActionPreference = $previous }
    Expect-True ($scaffoldCode -eq 0) "scaffold exits 0: $(& { if (Test-Path $scaffoldOut) { Get-Content -Raw $scaffoldOut } })"
    $after = [IO.File]::ReadAllText($expect).TrimEnd("`r", "`n")
    Expect-True ($after -eq $body) "scaffold does not add the project a second time: $after"

    $otherAdd = Invoke-Projects @('add', $other)
    Expect-True ($otherAdd.ExitCode -eq 0) "second folder exits 0: $($otherAdd.Text)"
    Remove-Item -LiteralPath $other -Recurse -Force
    $list = Invoke-Projects @('list')
    Expect-True ($list.ExitCode -eq 0) "list exits 0: $($list.Text)"
    Expect-True ($list.Text.EndsWith("`t" + 'missing')) "a deleted folder is listed as missing: $($list.Text)"
    $stored = ($list.Text -split "`n")[-1].Split("`t")[0]
    $removed = Invoke-Projects @('remove', $stored)
    Expect-True ($removed.ExitCode -eq 0) "remove exits 0: $($removed.Text)"
    Expect-True ($removed.Text.StartsWith('removed' + "`t")) "remove says removed: $($removed.Text)"
    $left = Invoke-Projects @('list')
    Expect-True ($left.Text -eq $body) "the remaining project stays: $($left.Text)"

    $missing = Invoke-Projects @('add', (Join-Path $root 'no-such'))
    Expect-True ($missing.ExitCode -eq 2) "a missing folder is refused: $($missing.Text)"
    Expect-True ($missing.Text.Contains('not a folder')) "the refusal names the folder: $($missing.Text)"
    $unknown = Invoke-Projects @('--bogus')
    Expect-True ($unknown.ExitCode -eq 1) "an unknown argument exits 1: $($unknown.Text)"
    Expect-True ($unknown.Text.Contains('unknown argument')) "an unknown argument is a usage error: $($unknown.Text)"
}
finally {
    Remove-Item Env:APPDATA -ErrorAction SilentlyContinue
    Remove-Item Env:XDG_CONFIG_HOME -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $root) {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($failures.Count -gt 0) {
    Write-Host ("{0} projects-logic failures" -f $failures.Count)
    exit 1
}
Write-Host 'projects-logic ok'
exit 0
