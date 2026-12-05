<#
.SYNOPSIS
  Rebuild the pages built from the records.

.DESCRIPTION
  Twin of runtime/pages.sh.

    pages.ps1 [-Project DIR]

  A second run writes the same bytes.

  Exit: 0 written or nothing to write, 1 usage, 2 refused
#>
param(
    [string]$Project = [Environment]::CurrentDirectory
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)

try {
    $hostPath = Resolve-NSCanonicalPath $Project
}
catch {
    [Console]::Error.WriteLine("pages: cannot cd to $Project")
    exit 1
}

$workspace = ''
try { $workspace = Resolve-NSWorkspaceRoot $hostPath }
catch { $workspace = '' }
if ([string]::IsNullOrEmpty($workspace)) {
    [Console]::Error.WriteLine('pages: invalid .nightshift-link - Nightshift will not guess a workspace')
    exit 1
}

$root = Get-NSArchiveRoot $workspace
if ([string]::IsNullOrEmpty($root)) {
    [Console]::Error.WriteLine('pages: archive.root must name a directory inside .nightshift/')
    exit 2
}

$ns = Join-Path $workspace '.nightshift'
$selected = $env:NIGHTSHIFT_RUN
try {
    Update-NSHistoryTable $root
    foreach ($run in @(Get-ChildItem -LiteralPath (Join-Path $ns 'runs') -Directory -ErrorAction SilentlyContinue)) {
        $env:NIGHTSHIFT_RUN = $run.Name
        Write-NSReceiptsIndex $workspace
        Update-NSDecisionPage $ns
    }
    $env:NIGHTSHIFT_RUN = $selected
    Update-NSDecisionPages $ns
}
catch {
    [Console]::Error.WriteLine('pages: the pages were not written: ' + $_.Exception.Message)
    exit 1
}
finally { $env:NIGHTSHIFT_RUN = $selected }
exit 0
