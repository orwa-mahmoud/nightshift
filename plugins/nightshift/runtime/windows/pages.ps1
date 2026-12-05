<#
.SYNOPSIS
  Write the history index table and link filed receipts indexes back to it.

.DESCRIPTION
  Twin of runtime/pages.sh.

    pages.ps1 [-Project DIR]

  One row per filed shift, newest first, between the history markers under the first
  paragraph. A missing field reads unavailable. A missing index is left alone. A second
  run writes the same bytes. The entries stay as written.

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

try { Update-NSHistoryTable $root }
catch {
    [Console]::Error.WriteLine('pages: the history index was not written')
    exit 1
}
exit 0
