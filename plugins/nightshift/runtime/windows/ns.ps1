<#
.SYNOPSIS
  The plugin's launcher for the native core on Windows.
.DESCRIPTION
  Same verbs and arguments as runtime/ns:
    & ns.ps1 <verb> [args...]
    & ns.ps1 bind        the six resolved facts
    & ns.ps1 help        the verbs
    & ns.ps1 install-core   install the core this copy runs from a file, or check it (install-core.ps1)
    & ns.ps1 install-ui     install, pin or remove a release of the app's screens (install-ui.ps1)
  It finds the core where runtime/core-locations says, with the .exe suffix, else in the per-user
  store install-core.ps1 fills, and hands it the arguments, streams and exit status untouched.
  Hook, watchman and worker verbs run as given; every other verb goes through the core's
  dispatcher. Nothing here downloads: with no core installed, a verb says what is missing and where
  the README says to install it, and a hook or the watchman ends quietly.
  Exit: the verb's own status. 1 when a verb finds no core; 0 for a hook that finds none.
#>
param(
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest = @()
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSCommandPath))
if ($Rest.Count -gt 0 -and $Rest[0] -ceq 'install-core') {
    $installArgs = @()
    if ($Rest.Count -gt 1) { $installArgs = $Rest[1..($Rest.Count - 1)] }
    & (Join-Path $PSScriptRoot 'install-core.ps1') @installArgs
    exit $LASTEXITCODE
}
# The installer works on files and the store; downloading a release is the core's.
$storeOptions = @('--from', '--list', '--pin', '--unpin', '--remove')
if ($Rest.Count -gt 0 -and $Rest[0] -ceq 'install-ui' -and @($Rest | Where-Object { $storeOptions -ccontains $_ }).Count -gt 0) {
    $installArgs = @()
    if ($Rest.Count -gt 1) { $installArgs = $Rest[1..($Rest.Count - 1)] }
    & (Join-Path $PSScriptRoot 'install-ui.ps1') @installArgs
    exit $LASTEXITCODE
}
. (Join-Path $PSScriptRoot 'core-release.ps1')
$core = Get-NSListedCore
$first = ''
if ($Rest.Count -gt 0) { $first = $Rest[0] }
if ($null -eq $core) {
    $stored = Get-NSStoreCore
    if ($null -eq $stored -or -not (Test-Path -LiteralPath $stored -PathType Leaf)) {
        if (@('hook', 'watchman', 'worker-done', 'custom-done') -ccontains $first) { exit 0 }
        $at = ''
        if ($null -ne $stored) { $at = " at $stored" }
        [Console]::Error.WriteLine("ns: the Nightshift core this plugin runs is not installed$at")
        [Console]::Error.WriteLine("ns: install it as the Install section of $(Join-Path $pluginRoot 'README.md') says, then run this again")
        exit 1
    }
    $core = $stored
}

# Windows PowerShell hands a program its arguments as one line and drops the quotes inside them, and an
# empty one altogether; later versions do so when asked to behave like it.
$legacy = $true
if (Test-Path -LiteralPath 'variable:PSNativeCommandArgumentPassing') { $legacy = "$PSNativeCommandArgumentPassing" -eq 'Legacy' }
if ($legacy) {
    $Rest = @($Rest | ForEach-Object {
        if ($_ -eq '' -or $_.Contains('"') -or $_ -match '\s.*\\$') {
            '"' + (($_ -replace '(\\*)"', '$1$1""') -replace '(\\+)$', '$1$1') + '"'
        } else { $_ }
    })
}

$env:NIGHTSHIFT_PLUGIN_ROOT = $pluginRoot
# The core writes UTF-8, and PowerShell reads a program's words in the encoding the console has.
$had = [Console]::OutputEncoding
try {
    [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
} catch [System.IO.IOException] {
    $had = $null # A process started with no console has no encoding to set, or to give back.
}
try {
    if (@('hook', 'watchman', 'worker-done', 'custom-done', 'ui', 'install-ui', 'version') -ccontains $first) {
        & $core @Rest
    } else {
        & $core dispatch @Rest
    }
} finally {
    if ($null -ne $had) { [Console]::OutputEncoding = $had }
}
exit $LASTEXITCODE
