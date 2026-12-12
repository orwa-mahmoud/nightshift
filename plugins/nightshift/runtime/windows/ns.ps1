<#
.SYNOPSIS
  The plugin's launcher for the native core on Windows.
.DESCRIPTION
  Same verbs and arguments as runtime/ns:
    & ns.ps1 <verb> [args...]
    & ns.ps1 bind        the six resolved facts
    & ns.ps1 help        the verbs
    & ns.ps1 install-core   install the core this copy runs (install-core.ps1), with no core
  It finds the core where runtime/core-locations says, with the .exe suffix, else in the per-user
  store install-core.ps1 fills, and hands it the arguments, streams and exit status untouched.
  Hook, watchman and worker verbs run as given; every other verb goes through the core's
  dispatcher. A verb finding no core installs it first; a hook never downloads, it names what is
  missing.
  Exit: the verb's own status. 1 when the core is not installed.
#>
param(
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest = @()
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSCommandPath))
$installer = Join-Path $PSScriptRoot 'install-core.ps1'
if ($Rest.Count -gt 0 -and $Rest[0] -ceq 'install-core') {
    $installArgs = @()
    if ($Rest.Count -gt 1) { $installArgs = $Rest[1..($Rest.Count - 1)] }
    & $installer @installArgs
    exit $LASTEXITCODE
}
. (Join-Path $PSScriptRoot 'core-release.ps1')
$core = $null
foreach ($line in Get-Content -LiteralPath (Join-Path $pluginRoot 'runtime/core-locations')) {
    $rel = $line.Trim()
    if ($rel.Length -eq 0 -or $rel.StartsWith('#')) { continue }
    $candidate = Join-Path $pluginRoot ($rel + $script:NSExeSuffix)
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        $core = $candidate
        break
    }
}
$first = ''
if ($Rest.Count -gt 0) { $first = $Rest[0] }
if ($null -eq $core) {
    $stored = Get-NSStoreCore
    if ($null -eq $stored -or -not (Test-Path -LiteralPath $stored -PathType Leaf)) {
        if (@('hook', 'watchman', 'worker-done', 'custom-done') -ccontains $first) {
            $at = ''
            if ($null -ne $stored) { $at = " at $stored" }
            [Console]::Error.WriteLine("ns: the Nightshift core this plugin runs is not installed$at")
            [Console]::Error.WriteLine("ns: install it with: & `"$PSCommandPath`" install-core")
            exit 1
        }
        & $installer | ForEach-Object { [Console]::Error.WriteLine($_) }
        if ($LASTEXITCODE -ne 0) { exit 1 }
        $stored = Get-NSStoreCore
    }
    $core = $stored
}

$env:NIGHTSHIFT_PLUGIN_ROOT = $pluginRoot
if (@('hook', 'watchman', 'worker-done', 'custom-done', 'ui', 'version') -ccontains $first) {
    & $core @Rest
} else {
    & $core dispatch @Rest
}
exit $LASTEXITCODE
