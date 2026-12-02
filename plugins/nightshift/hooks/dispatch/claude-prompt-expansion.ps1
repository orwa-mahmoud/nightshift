#!/bin/sh
echo --% >/dev/null;: ' | Out-Null
<#'
case "${OS:-}:$(uname -s 2>/dev/null)" in
  Windows_NT:* | *:MINGW* | *:MSYS* | *:CYGWIN*)
    script="$CLAUDE_PLUGIN_ROOT/hooks/windows/prompt-submit.ps1"
    command -v cygpath >/dev/null 2>&1 && script="$(cygpath -w "$script")"
    exec powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$script" -HostName claude -Event expansion
    ;;
esac
exec "$CLAUDE_PLUGIN_ROOT/hooks/run.sh" claude prompt-expansion
exit #>
$nsRoot = $env:CLAUDE_PLUGIN_ROOT
if ([string]::IsNullOrEmpty($nsRoot)) { $nsRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).ProviderPath }
Import-Module (Join-Path $nsRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
if (-not (Test-NSCopyServesHost $nsRoot 'claude')) { exit 0 }
powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$env:CLAUDE_PLUGIN_ROOT\hooks\windows\prompt-submit.ps1" -HostName claude -Event expansion
exit $LASTEXITCODE
