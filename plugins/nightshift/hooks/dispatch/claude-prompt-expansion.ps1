#!/bin/sh
echo --% >/dev/null;: ' | Out-Null
<#'
case "${OS:-}:$(uname -s 2>/dev/null)" in
  Windows_NT:* | *:MINGW* | *:MSYS* | *:CYGWIN*)
    script="$CLAUDE_PLUGIN_ROOT/runtime/windows/ns.ps1"
    command -v cygpath >/dev/null 2>&1 && script="$(cygpath -w "$script")"
    exec powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$script" hook claude prompt-expansion
    ;;
esac
exec "$CLAUDE_PLUGIN_ROOT/hooks/run.sh" claude prompt-expansion
exit #>
$nsRoot = $env:CLAUDE_PLUGIN_ROOT
if ([string]::IsNullOrEmpty($nsRoot)) { $nsRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot) }
& (Join-Path $nsRoot 'runtime/windows/ns.ps1') hook claude prompt-expansion
exit $LASTEXITCODE
