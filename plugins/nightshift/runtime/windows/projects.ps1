<#
.SYNOPSIS
  The person's Nightshift projects, one absolute path per line.

.DESCRIPTION
  Mirrors runtime/projects.sh.

    projects.ps1 [-Project DIR] [list]
    projects.ps1 [-Project DIR] add [DIR]
    projects.ps1 [-Project DIR] remove DIR
    projects.ps1 found
    projects.ps1 import

  The list lives in %APPDATA%\nightshift\projects.md. Setup and a shift add their
  project once. A path that is no longer a folder is listed as missing and stays
  until it is removed. A folder under the system temporary directory is not added
  by setup or a shift; add records it.

  list prints one path per line, then a tab and the word missing when the folder
  is gone. add prints added or already, and the path. remove prints removed and
  the path. found prints the Nightshift projects Claude Code, Codex and Cursor
  have worked in that the list does not hold yet, read from those agents' own
  records; import adds them all.
  Exit: 0 done - 1 usage - 2 refused
#>
[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Project = '',
    [switch]$Help,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest = @()
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)

if ($Help) {
    [Console]::Out.WriteLine(@'
projects.ps1 [-Project DIR] [list]
projects.ps1 [-Project DIR] add [DIR]
projects.ps1 [-Project DIR] remove DIR
projects.ps1 found
projects.ps1 import

The list lives in %APPDATA%\nightshift\projects.md. Setup and a shift add their
project once. A path that is no longer a folder is listed as missing and stays
until it is removed.

Exit: 0 done - 1 usage - 2 refused
'@)
    exit 1
}

if ($null -eq $Rest) { $Rest = @() }

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

$command = 'list'
$folder = ''
if ($Rest.Count -ge 1) {
    switch ($Rest[0]) {
        { $_ -in @('list', 'add', 'remove', 'found', 'import') } { $command = $Rest[0] }
        default {
            [Console]::Error.WriteLine('projects: unknown argument: ' + $Rest[0])
            exit 1
        }
    }
}
if ($Rest.Count -ge 2) { $folder = $Rest[1] }
if ($Rest.Count -gt 2) {
    [Console]::Error.WriteLine('projects: unknown argument: ' + $Rest[2])
    exit 1
}

if ($command -in @('list', 'found', 'import') -and -not [string]::IsNullOrEmpty($folder)) {
    [Console]::Error.WriteLine('projects: ' + $command + ' takes no folder')
    exit 1
}
if ($command -eq 'add' -and [string]::IsNullOrEmpty($folder)) {
    if ([string]::IsNullOrEmpty($Project)) {
        try { $Project = (Get-Location).ProviderPath } catch { $Project = '' }
    }
    if ([string]::IsNullOrEmpty($Project)) {
        [Console]::Error.WriteLine('projects: add needs a folder')
        exit 1
    }
    $folder = $Project
}
if ($command -eq 'remove' -and [string]::IsNullOrEmpty($folder)) {
    [Console]::Error.WriteLine('projects: remove needs a folder')
    exit 1
}

if ($command -eq 'list') {
    $listing = Get-NSProjectsListing
    foreach ($line in $listing) {
        [Console]::Out.WriteLine([string]$line)
    }
    exit 0
}

if ($command -in @('found', 'import')) {
    try { $found = Get-NSProjectsFound }
    catch {
        [Console]::Error.WriteLine($_.Exception.Message)
        exit 2
    }
    $code = 0
    foreach ($path in $found) {
        if ($command -eq 'found') {
            [Console]::Out.WriteLine([string]$path)
            continue
        }
        $added = Update-NSProjects -Operation add -Path ([string]$path)
        if (-not $added.Ok) {
            [Console]::Error.WriteLine($added.Error)
            $code = 2
            continue
        }
        if (-not [string]::IsNullOrEmpty($added.Line)) { [Console]::Out.WriteLine($added.Line) }
    }
    exit $code
}

$result = Update-NSProjects -Operation $command -Path $folder
if (-not $result.Ok) {
    [Console]::Error.WriteLine($result.Error)
    exit $result.Code
}
if (-not [string]::IsNullOrEmpty($result.Line)) {
    [Console]::Out.WriteLine($result.Line)
}
exit 0
