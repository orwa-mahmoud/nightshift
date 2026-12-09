param(
    [string]$Project = ''
)

# work-mode.ps1  -  the work mode Setup offers for a project folder. Mirrors work-mode.sh.
#   work-mode.ps1 -Project DIR
# Prints `repository` when DIR is a Git repository or holds one in an immediate non-hidden child,
# otherwise `artifact`. A disposable scratch path gets no mode. Writes nothing.
# Exit: 0 printed - 1 usage, or DIR cannot be read - 2 DIR is a disposable scratch path

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

if ([string]::IsNullOrWhiteSpace($Project)) {
    [Console]::Error.WriteLine('work-mode: -Project is required')
    exit 1
}

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

if (-not (Test-Path -LiteralPath $Project -PathType Container)) {
    [Console]::Error.WriteLine("work-mode: cannot read $Project")
    exit 1
}
if (Test-NSScratchPath (Resolve-NSCanonicalPath $Project)) {
    [Console]::Error.WriteLine("work-mode: $Project is a disposable scratch path - create nothing there")
    exit 2
}
Write-Output (Get-NSProposedWorkMode $Project)
exit 0
