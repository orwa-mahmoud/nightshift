<#
.SYNOPSIS
  Which host CLIs are installed, and the models they offer.

.DESCRIPTION
  Mirrors runtime/hosts.sh.

    hosts.ps1 [<host>]

  One block per supported host, or only the named host's block. installed is yes or
  "not installed". signed-in is yes, no, or unknown where the CLI cannot say. A model
  line is an id the CLI lists; a CLI with no list, or an empty list, is one line:
  model default.
  The probes are a version, a sign-in status, and a model list. No prompt is passed.

  Exit: 0 printed - 1 usage
#>
param(
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest = @()
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)

if ($null -eq $Rest) { $Rest = @() }
if ($Rest.Count -eq 1 -and @(Get-NSHostNames) -ccontains $Rest[0]) {
    [Console]::Out.Write((Get-NSHostInventoryBlock $Rest[0]) + "`n")
    exit 0
}
if ($Rest.Count -gt 0) {
    [Console]::Error.WriteLine('hosts: unknown argument: ' + $Rest[0])
    exit 1
}

$text = Get-NSHostInventory
if (-not [string]::IsNullOrEmpty($text)) {
    [Console]::Out.Write($text + "`n")
}
exit 0
