param(
    [string]$Project = '',
    [string]$Path = '',
    [string]$Mode = 'repository'
)

# work-target.ps1  -  records the folder a project's shifts work in, and its work mode. Mirrors
# work-target.sh.
#   work-target.ps1 -Project DIR -Path TARGET [-Mode repository|artifact]
# Writes TARGET's absolute canonical path to the project's work-target record and the mode
# (default repository) to its work-mode record, then prints `work-target <path> mode <mode>`. In
# repository mode TARGET is the top of the Git repository that holds it; in artifact mode it is
# TARGET itself, which must be a folder.
# Exit: 0 recorded - 1 usage, or TARGET is not a repository (or, in artifact mode, not a folder),
#       or the records could not be written - 2 TARGET is a disposable scratch path

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

if ([string]::IsNullOrWhiteSpace($Project)) {
    [Console]::Error.WriteLine('work-target: -Project is required')
    exit 1
}
if ([string]::IsNullOrWhiteSpace($Path)) {
    [Console]::Error.WriteLine('work-target: -Path is required')
    exit 1
}
if ($Mode -cne 'repository' -and $Mode -cne 'artifact') {
    [Console]::Error.WriteLine("work-target: -Mode is repository or artifact, not $Mode")
    exit 1
}

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

if ((Test-Path -LiteralPath $Path) -and (Test-NSScratchPath (Resolve-NSCanonicalPath $Path))) {
    [Console]::Error.WriteLine("work-target: $Path is a disposable scratch path - record a persistent folder")
    exit 2
}
try { Write-NSWorkTarget -Workspace $Project -Repository $Path -Mode $Mode }
catch {
    if ($_.Exception.Message -clike '*scratch*') {
        [Console]::Error.WriteLine("work-target: $Path is a disposable scratch path - record a persistent folder")
        exit 2
    }
    [Console]::Error.WriteLine("work-target: could not record $Path as a $Mode work target - $($_.Exception.Message)")
    exit 1
}

$record = Get-NSLayoutPath (Join-Path $Project '.nightshift') 'work-target'
$recorded = ([IO.File]::ReadAllText($record)).Trim()
Write-Output "work-target $recorded mode $Mode"
exit 0
