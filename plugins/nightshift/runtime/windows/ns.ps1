<#
.SYNOPSIS
  The plugin's launcher for the native core on Windows.
.DESCRIPTION
  Same verbs and arguments as runtime/ns:
    & ns.ps1 <verb> [args...]
    & ns.ps1 bind        the six resolved facts
    & ns.ps1 help        the verbs
  It finds the core where runtime/core-locations says, with the .exe suffix, and hands it the
  arguments, streams and exit status untouched. Hook, watchman and worker verbs run as given;
  every other verb goes through the core's dispatcher.
  Exit: the verb's own status. 1 when the core is not installed.
#>
param(
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest = @()
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSCommandPath))
$core = $null
foreach ($line in Get-Content -LiteralPath (Join-Path $pluginRoot 'runtime/core-locations')) {
    $rel = $line.Trim()
    if ($rel.Length -eq 0 -or $rel.StartsWith('#')) { continue }
    $candidate = Join-Path $pluginRoot ($rel + '.exe')
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        $core = $candidate
        break
    }
}
if ($null -eq $core) {
    [Console]::Error.WriteLine('ns: the Nightshift core is not installed at ' + (Join-Path $pluginRoot 'bin\ns.exe'))
    [Console]::Error.WriteLine('ns: run Setup to install it, or build it in a checkout with: cargo build --release --manifest-path core/Cargo.toml')
    exit 1
}

$env:NIGHTSHIFT_PLUGIN_ROOT = $pluginRoot
$first = ''
if ($Rest.Count -gt 0) { $first = $Rest[0] }
if (@('hook', 'watchman', 'worker-done', 'custom-done', 'ui') -ccontains $first) {
    & $core @Rest
} else {
    & $core dispatch @Rest
}
exit $LASTEXITCODE
