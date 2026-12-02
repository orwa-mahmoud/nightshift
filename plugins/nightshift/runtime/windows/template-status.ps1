<#
.SYNOPSIS
  Whether the owner's own templates still match the plugin files they began as.

.DESCRIPTION
  Mirrors runtime/template-status.sh. `stamp <plugin-file>` prints the marker line a copy of that
  plugin file opens with; `check` (the default) prints one line per owner template a setting names:
  current, behind, gone, unmarked or missing. Nothing is ever rewritten.
  Exit: 0 reported (any state) - 1 usage or an unresolvable workspace
#>
param(
    [Parameter(Position = 0)][ValidateSet('check', 'stamp')][string]$Command = 'check',
    [Parameter(Position = 1)][string]$Path = '',
    [string]$Project = [Environment]::CurrentDirectory
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
$markerPrefix = '<!-- nightshift-template: '

# Get-TemplateDigest <file> - sha256 of the file with CR stripped, as the POSIX helper computes it.
function Get-TemplateDigest {
    param([Parameter(Mandatory = $true)][string]$File)
    $bytes = [IO.File]::ReadAllBytes($File)
    $kept = New-Object Collections.Generic.List[byte]
    foreach ($b in $bytes) { if ($b -ne 13) { $kept.Add($b) } }
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $hash = $sha.ComputeHash($kept.ToArray()) } finally { $sha.Dispose() }
    return (([BitConverter]::ToString($hash)).Replace('-', '').ToLowerInvariant())
}

function Get-PluginFile {
    param([Parameter(Mandatory = $true)][string]$Rel)
    return [IO.Path]::Combine($pluginRoot, $Rel.Replace('/', [IO.Path]::DirectorySeparatorChar))
}

if ($Command -ceq 'stamp') {
    if ($Path.Length -eq 0 -or $Path.StartsWith('/') -or $Path.Contains('..')) {
        [Console]::Error.WriteLine("template-status: $Path is not a path under the plugin root")
        exit 1
    }
    $file = Get-PluginFile $Path
    if (-not [IO.File]::Exists($file)) {
        [Console]::Error.WriteLine("template-status: the plugin has no $Path")
        exit 1
    }
    [Console]::Out.Write($markerPrefix + $Path + ' ' + (Get-NSPluginVersion $pluginRoot) + ' ' + (Get-TemplateDigest $file) + " -->`n")
    exit 0
}

try { $workspace = Resolve-NSWorkspaceRoot (Resolve-NSCanonicalPath $Project) }
catch {
    [Console]::Error.WriteLine("template-status: no Nightshift workspace at $Project")
    exit 1
}

function Write-TemplateLine {
    param([Parameter(Mandatory = $true)][string]$File, [Parameter(Mandatory = $true)][string]$Setting)
    $shown = $File
    $prefix = $workspace.TrimEnd('/', '\') + [IO.Path]::DirectorySeparatorChar
    if ($shown.StartsWith($prefix, [StringComparison]::Ordinal)) { $shown = $shown.Substring($prefix.Length) }
    $shown = $shown.Replace('\', '/')
    if (-not [IO.File]::Exists($File)) {
        [Console]::Out.Write("missing   $shown (named by $Setting but not there)`n")
        return
    }
    $first = ''
    $reader = New-Object IO.StreamReader($File)
    try { $line = $reader.ReadLine(); if ($null -ne $line) { $first = $line.TrimEnd("`r") } } finally { $reader.Dispose() }
    if (-not ($first.StartsWith($markerPrefix, [StringComparison]::Ordinal) -and $first.EndsWith(' -->', [StringComparison]::Ordinal))) {
        [Console]::Out.Write("unmarked  $shown (no marker: not copied from a plugin file, or copied before markers)`n")
        return
    }
    $fields = $first.Substring($markerPrefix.Length, $first.Length - $markerPrefix.Length - 4).Split(' ')
    if ($fields.Count -lt 3) {
        [Console]::Out.Write("unmarked  $shown (no marker: not copied from a plugin file, or copied before markers)`n")
        return
    }
    $rel = $fields[0]; $ver = $fields[1]; $sum = $fields[2]
    $shipped = Get-PluginFile $rel
    if (-not [IO.File]::Exists($shipped)) {
        [Console]::Out.Write("gone      $shown (from $rel $ver; the plugin no longer ships it)`n")
    }
    elseif ((Get-TemplateDigest $shipped) -ceq $sum) {
        [Console]::Out.Write("current   $shown (from $rel $ver)`n")
    }
    else {
        [Console]::Out.Write("behind    $shown (from $rel $ver; the plugin's file has changed since; plugin $(Get-NSPluginVersion $pluginRoot))`n")
    }
}

$table = (Resolve-NSPolicy -Workspace $workspace -Table) -split "`n"
foreach ($row in $table) {
    $text = [string]$row
    $at = $text.IndexOf('=')
    if ($at -lt 0) { continue }
    $key = $text.Substring(0, $at)
    $value = $text.Substring($at + 1)
    $paren = $value.LastIndexOf(' (')
    if ($paren -ge 0) { $value = $value.Substring(0, $paren) }
    if ($key -cmatch '(templatePath|TemplatePath)$' -or $key -cmatch '^catalogs\.[a-z-]+\.template$') {
        if ($value.Length -gt 0) { Write-TemplateLine ([IO.Path]::Combine($workspace, $value)) $key }
    }
}
exit 0
