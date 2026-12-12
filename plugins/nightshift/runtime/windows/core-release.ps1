# Dot-sourced by ns.ps1 and install-core.ps1 with $pluginRoot set to the plugin folder: what
# runtime/core-release.tsv says, the platform the release publishes cores under, and where the
# per-user store keeps a core. runtime/core-release.sh and the core compute the same.

if ([string]::IsNullOrEmpty($pluginRoot)) { throw 'core-release.ps1 needs $pluginRoot set to the plugin folder' }

$script:NSOnWindows = [System.Environment]::OSVersion.Platform -eq [System.PlatformID]::Win32NT
$script:NSExeSuffix = ''
if ($script:NSOnWindows) { $script:NSExeSuffix = '.exe' }

# Get-NSRelease version|source: that row's value. Get-NSRelease asset <platform>: the asset's file
# name and SHA-256. $null when the manifest has no such row.
function Get-NSRelease {
    param([string]$Kind, [string]$Platform = '')
    foreach ($line in Get-Content -LiteralPath (Join-Path $pluginRoot 'runtime/core-release.tsv')) {
        if ($line.Length -eq 0 -or $line.StartsWith('#')) { continue }
        $fields = $line.TrimEnd("`r").Split("`t")
        if ($fields[0] -ne $Kind) { continue }
        if ($Kind -ne 'asset') { return $fields[1] }
        if ($fields.Count -ge 4 -and $fields[1] -eq $Platform) {
            return , @($fields[2], $fields[3].ToLowerInvariant())
        }
    }
    return $null
}

# The platform cores are published for, as windows-x64; $null for one none is published for.
function Get-NSPlatform {
    if ($script:NSOnWindows) {
        $os = 'windows'
        # A 32-bit PowerShell on 64-bit Windows sees x86 here and the real one in the W6432 name.
        $arch = $env:PROCESSOR_ARCHITEW6432
        if ([string]::IsNullOrEmpty($arch)) { $arch = $env:PROCESSOR_ARCHITECTURE }
    } else {
        $os = switch (& uname -s) { 'Darwin' { 'darwin' } 'Linux' { 'linux' } default { $null } }
        $arch = & uname -m
    }
    $cpu = switch ($arch) {
        { @('AMD64', 'x86_64', 'amd64') -ccontains $_ } { 'x64'; break }
        { @('ARM64', 'arm64', 'aarch64') -ccontains $_ } { 'arm64'; break }
        default { $null }
    }
    if ($null -eq $os -or $null -eq $cpu) { return $null }
    return "$os-$cpu"
}

# The per-user store: %LOCALAPPDATA%\nightshift\core on Windows, otherwise
# $XDG_DATA_HOME/nightshift/core, else ~/.local/share/nightshift/core. $null when none is set.
function Get-NSStore {
    if ($script:NSOnWindows) {
        if ([string]::IsNullOrEmpty($env:LOCALAPPDATA)) { return $null }
        return Join-Path (Join-Path $env:LOCALAPPDATA 'nightshift') 'core'
    }
    if (-not [string]::IsNullOrEmpty($env:XDG_DATA_HOME)) { return Join-Path (Join-Path $env:XDG_DATA_HOME 'nightshift') 'core' }
    if (-not [string]::IsNullOrEmpty($env:HOME)) { return Join-Path (Join-Path (Join-Path $env:HOME '.local') 'share') (Join-Path 'nightshift' 'core') }
    return $null
}

# Where the store keeps the core this copy runs; $null when the version, platform or store is unknown.
function Get-NSStoreCore {
    $version = Get-NSRelease 'version'
    $platform = Get-NSPlatform
    $store = Get-NSStore
    if ($null -eq $version -or $null -eq $platform -or $null -eq $store) { return $null }
    return Join-Path (Join-Path (Join-Path $store $version) $platform) ('ns' + $script:NSExeSuffix)
}
