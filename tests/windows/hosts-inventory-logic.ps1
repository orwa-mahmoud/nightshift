# ns hosts on the Windows runtime: fake CLIs produce the same table.
# Run: pwsh -File tests/windows/hosts-inventory-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'
$savedPath = $env:PATH

function Expect-Equal {
    param($Expected, $Actual, [string]$Message)
    if ([string]$Expected -cne [string]$Actual) {
        $failures.Add("$Message (expected '$Expected', got '$Actual')")
        Write-Host "FAIL: $Message"
        Write-Host "EXPECTED:"
        Write-Host $Expected
        Write-Host "ACTUAL:"
        Write-Host $Actual
    }
}

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

$expected = @'
host antigravity
cli agy
installed yes
version 1.5.20
signed-in unknown
model gemini-4-hydrogen-high

host claude
cli claude
installed yes
version 2.1.0
signed-in yes
model default

host codex
cli codex
installed yes
version 0.172.0
signed-in yes
model default

host cursor
cli agent
installed yes
version 2026.12.04-3564be9
signed-in yes
model auto default
model gpt-5.3-codex
'@
# A Windows checkout ends this file's lines with CRLF; the table is built with LF.
$expected = $expected -replace "`r`n", "`n"

function Set-FakePath {
    param([string]$Directory)
    if ($env:OS -eq 'Windows_NT') {
        $env:PATH = $Directory + ';' + (Join-Path $env:SystemRoot 'System32')
    }
    else {
        $env:PATH = $Directory + ':/usr/bin:/bin'
    }
}

function Install-Fakes {
    param([string]$Directory, [bool]$IncludeAgent = $true)
    New-Item -ItemType Directory -Force -Path $Directory | Out-Null
    if ($env:OS -eq 'Windows_NT') {
        $cmd = @'
@echo off
setlocal
set "NAME=%~n0"
set "A1=%~1"
set "A2=%~2"
if /I "%A1%"=="--version" goto ver
if /I "%A1%"=="auth" goto auth
if /I "%A1%"=="login" goto login
if /I "%A1%"=="status" goto status
if /I "%A1%"=="--list-models" goto models
if /I "%A1%"=="models" goto agy
exit /b 0
:ver
if /I "%NAME%"=="claude" echo 2.1.0 ^(Claude Code^)
if /I "%NAME%"=="codex" echo codex-cli 0.172.0
if /I "%NAME%"=="agent" echo 2026.12.04-3564be9
if /I "%NAME%"=="agy" echo 1.5.20
exit /b 0
:auth
if /I not "%A2%"=="status" exit /b 0
if "%NS_FAKE_AUTH%"=="no" (
  echo {"loggedIn": false}
) else (
  echo {"loggedIn": true}
)
exit /b 0
:login
if /I not "%A2%"=="status" exit /b 0
if "%NS_FAKE_AUTH%"=="no" (
  echo Not logged in
) else (
  echo Logged in using ChatGPT
)
exit /b 0
:status
if "%NS_FAKE_AUTH%"=="no" (
  echo Not logged in
) else (
  echo Logged in as someone
)
exit /b 0
:models
if "%NS_FAKE_MODELS%"=="empty" exit /b 0
echo Available models
echo.
echo auto - Auto ^(default^)
echo gpt-5.3-codex - Codex 5.3
exit /b 0
:agy
echo Fetching available models...
echo gemini-4-hydrogen-high	Gemini 4 Hydrogen ^(High^)
exit /b 0
'@
        foreach ($name in @('claude', 'codex', 'agent', 'agy')) {
            if (-not $IncludeAgent -and $name -ceq 'agent') { continue }
            Set-Content -LiteralPath (Join-Path $Directory ($name + '.cmd')) -Value $cmd -Encoding ascii
        }
    }
    else {
        $sh = @'
#!/bin/sh
name=$(basename "$0")
case "$name" in
  claude)
    case "${1:-}" in
      --version) printf '%s\n' '2.1.0 (Claude Code)'; exit 0 ;;
      auth)
        [ "${2:-}" = status ] || exit 0
        if [ "${NS_FAKE_AUTH:-}" = no ]; then printf '%s\n' '{"loggedIn": false}'; else printf '%s\n' '{"loggedIn": true}'; fi
        exit 0 ;;
    esac
    ;;
  codex)
    case "${1:-}" in
      --version) printf '%s\n' 'codex-cli 0.172.0'; exit 0 ;;
      login)
        [ "${2:-}" = status ] || exit 0
        if [ "${NS_FAKE_AUTH:-}" = no ]; then printf '%s\n' 'Not logged in'; else printf '%s\n' 'Logged in using ChatGPT'; fi
        exit 0 ;;
    esac
    ;;
  agent)
    case "${1:-}" in
      --version) printf '%s\n' '2026.12.04-3564be9'; exit 0 ;;
      status)
        if [ "${NS_FAKE_AUTH:-}" = no ]; then printf '%s\n' 'Not logged in'; else printf '%s\n' 'Logged in as someone'; fi
        exit 0 ;;
      --list-models)
        if [ "${NS_FAKE_MODELS:-}" = empty ]; then exit 0; fi
        printf '%s\n' 'Available models' '' 'auto - Auto (default)' 'gpt-5.3-codex - Codex 5.3'
        exit 0 ;;
    esac
    ;;
  agy)
    case "${1:-}" in
      --version) printf '%s\n' '1.5.20'; exit 0 ;;
      models)
        printf '%s\n' 'Fetching available models...'
        printf 'gemini-4-hydrogen-high\tGemini 4 Hydrogen (High)\n'
        exit 0 ;;
    esac
    ;;
esac
exit 0
'@
        $script = Join-Path $Directory 'cli'
        Set-Content -LiteralPath $script -Value $sh -Encoding ascii
        & chmod +x $script
        foreach ($name in @('claude', 'codex', 'agent', 'agy')) {
            if (-not $IncludeAgent -and $name -ceq 'agent') { continue }
            $dest = Join-Path $Directory $name
            Copy-Item -LiteralPath $script -Destination $dest
            & chmod +x $dest
        }
    }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-hosts-' + [guid]::NewGuid().ToString('n'))
try {
    $bin = Join-Path $root 'bin'
    Install-Fakes $bin $true
    Set-FakePath $bin
    $env:NS_FAKE_AUTH = ''
    $env:NS_FAKE_MODELS = ''
    $actual = [string](Get-NSHostInventory)
    Expect-Equal $expected.TrimEnd() $actual.TrimEnd() 'fake CLIs produce the host table'

    $hostExe = (Get-Process -Id $PID).Path
    $scriptOut = & $hostExe -NoProfile -NonInteractive -File (Join-Path $repository 'plugins/nightshift/runtime/windows/hosts.ps1')
    Expect-Equal $expected.TrimEnd() ((@($scriptOut) -join "`n").TrimEnd()) 'hosts.ps1 prints the same table'
    $oneOut = & $hostExe -NoProfile -NonInteractive -File (Join-Path $repository 'plugins/nightshift/runtime/windows/hosts.ps1') cursor
    $cursorBlock = $expected.Substring($expected.IndexOf('host cursor')).TrimEnd()
    Expect-Equal $cursorBlock ((@($oneOut) -join "`n").TrimEnd()) 'a named host prints only its own block'

    $missing = Join-Path $root 'missing'
    Install-Fakes $missing $false
    Set-FakePath $missing
    $gone = [string](Get-NSHostInventory)
    Expect-True ($gone.Contains('installed not installed')) 'a missing CLI reads not installed'
    Expect-True ($gone.Contains('version 2.1.0')) 'a present CLI still reports its version'
    Expect-True (-not $gone.Contains('2026.12.04-3564be9')) 'the missing CLI contributes no version'

    $env:NS_FAKE_AUTH = 'no'
    $env:NS_FAKE_MODELS = 'empty'
    Set-FakePath $bin
    $plain = [string](Get-NSHostInventory)
    $defaults = @($plain -split '\n' | Where-Object { $_ -ceq 'model default' })
    Expect-Equal 3 $defaults.Count 'a CLI without a model list reads its default only'
    Expect-True (-not $plain.Contains('model auto')) 'an empty model list is not a catalog'
    Expect-True ($plain.Contains('signed-in no')) 'a CLI that says it is signed out reads no'
    Expect-True ($plain.Contains('signed-in unknown')) 'a CLI that cannot say reads unknown'
    Expect-True ($plain.Contains('model gemini-4-hydrogen-high')) 'a listed model is still listed'
}
finally {
    $env:PATH = $savedPath
    Remove-Item Env:NS_FAKE_AUTH -ErrorAction SilentlyContinue
    Remove-Item Env:NS_FAKE_MODELS -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $root) {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($failures.Count -gt 0) {
    Write-Host ($failures.Count.ToString() + ' failed')
    exit 1
}
Write-Host 'ok'
exit 0
