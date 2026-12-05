<#
.SYNOPSIS
  Read, or turn on, Remote Control for every Claude Code session. Mirrors
  runtime/remote-control.sh.

.DESCRIPTION
    remote-control.ps1 [-On]

  The setting is remoteControlAtStartup in the owner's Claude Code user settings. With no switch it
  prints `ok remote-control on <file>` or `ok remote-control off <file>`. With -On it sets the key
  to true and keeps every other byte of the file: the value is flipped in place when the key is
  there, and added as the object's first member when it is not. A missing file is created. The
  result must read back as a JSON object with the key true, or the file is put back as it was.

  Exit: 0 on or set - 1 usage - 2 refused, with a repair line
#>
param([switch]$On)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$pluginRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)

$key = 'remoteControlAtStartup'
$toggle = 'The /config toggle "Enable Remote Control for all sessions"'
$utf8 = New-Object Text.UTF8Encoding($false)

function Stop-NSRemoteControl {
    param([string]$Detail)
    [Console]::Out.WriteLine("refuse remote-control $Detail")
    [Console]::Out.WriteLine("repair $toggle does the same.")
    exit 2
}

# The key's value as JSON reads it: true, false, absent, not-object or other. Throws when the text
# does not parse.
function Get-NSRemoteControlValue {
    param([string]$Text)
    $parsed = $Text | ConvertFrom-Json
    if ($parsed -isnot [Management.Automation.PSCustomObject]) { return 'not-object' }
    $property = $parsed.PSObject.Properties[$key]
    if ($null -eq $property) { return 'absent' }
    if ($property.Value -is [bool]) { return $(if ($property.Value) { 'true' } else { 'false' }) }
    return 'other'
}

# The file as bytes, split into an optional UTF-8 byte order mark and its text.
function Read-NSSettingsText {
    param([string]$Path)
    $bytes = [IO.File]::ReadAllBytes($Path)
    $bom = ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF)
    $start = $(if ($bom) { 3 } else { 0 })
    return [pscustomobject]@{ Bom = $bom; Text = $utf8.GetString($bytes, $start, $bytes.Length - $start) }
}

# Writes through the path, so a linked settings file stays linked.
function Write-NSSettingsText {
    param([string]$Path, [bool]$Bom, [string]$Text)
    $body = $utf8.GetBytes($Text)
    if ($Bom) { $body = [byte[]](@(0xEF, 0xBB, 0xBF) + $body) }
    [IO.File]::WriteAllBytes($Path, $body)
}

$file = Get-NSClaudeUserSettings
$state = 'absent'
$original = $null
if (Test-Path -LiteralPath $file) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { Stop-NSRemoteControl "$file is not a readable file; left as it was" }
    try { $original = Read-NSSettingsText $file }
    catch { Stop-NSRemoteControl "$file is not a readable file; left as it was" }
    try { $state = Get-NSRemoteControlValue $original.Text }
    catch { Stop-NSRemoteControl "$file is not valid JSON; left as it was" }
}
if ($state -ceq 'not-object') { Stop-NSRemoteControl "$file is not a JSON object; left as it was" }
if ($state -ceq 'other') { Stop-NSRemoteControl "$key in $file is not true or false; left as it was" }

if ($state -ceq 'true') { [Console]::Out.WriteLine("ok remote-control on $file"); exit 0 }
if (-not $On) { [Console]::Out.WriteLine("ok remote-control off $file"); exit 0 }

$member = "`"$key`": true"
if ($null -eq $original) {
    try {
        $folder = Split-Path -Parent $file
        if (-not (Test-Path -LiteralPath $folder)) { [void](New-Item -ItemType Directory -Path $folder -Force) }
        Write-NSSettingsText $file $false "{`n  $member`n}`n"
    }
    catch { Stop-NSRemoteControl "cannot write $file" }
    [Console]::Out.WriteLine("ok remote-control set in $file; it takes effect in the next session you start")
    exit 0
}

$text = $original.Text
$updated = ''
if ($state -ceq 'false') {
    # Flip the key's own false where it stands; the read-back below confirms it was the key's value.
    $match = [regex]::Match($text, "`"$key`"\s*:\s*false")
    if ($match.Success) {
        $with = $match.Value.Substring(0, $match.Value.Length - 'false'.Length) + 'true'
        $updated = $text.Substring(0, $match.Index) + $with + $text.Substring($match.Index + $match.Length)
    }
}
else {
    $empty = [regex]::Match($text, '^\s*\{\s*\}')
    if ($empty.Success) {
        $braces = [regex]::Match($text, '\{\s*\}')
        $updated = $text.Substring(0, $braces.Index) + "{`n  $member`n}" + $text.Substring($braces.Index + $braces.Length)
    }
    else {
        # The first member, so no comma has to follow one already there. The text parsed as an
        # object, so its first brace opens it.
        $at = $text.IndexOf('{')
        if ($at -ge 0) { $updated = $text.Substring(0, $at + 1) + "`n  $member," + $text.Substring($at + 1) }
    }
}
if ([string]::IsNullOrEmpty($updated) -or $updated -ceq $text) {
    Stop-NSRemoteControl "could not place $key in $file; left as it was"
}

try { Write-NSSettingsText $file $original.Bom $updated }
catch { Stop-NSRemoteControl "cannot write $file" }
$readBack = 'unreadable'
try { $readBack = Get-NSRemoteControlValue (Read-NSSettingsText $file).Text } catch { $readBack = 'unreadable' }
if ($readBack -cne 'true') {
    Write-NSSettingsText $file $original.Bom $text
    Stop-NSRemoteControl "$file did not read back with $key true; put back as it was"
}
[Console]::Out.WriteLine("ok remote-control set in $file; it takes effect in the next session you start")
exit 0
