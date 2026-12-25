# Dot-sourced by ns.ps1, install-core.ps1 and install-ui.ps1 with $pluginRoot set to the plugin
# folder: what runtime/core-release.tsv says, the platform the release publishes cores under, where
# a copy keeps its core, and where the per-user stores are. runtime/core-release.sh and the core
# compute the same.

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
        # An Intel program that Apple silicon translates is told x86_64; the agents run natively.
        if ($os -eq 'darwin' -and $arch -ceq 'x86_64' -and (& sysctl -n sysctl.proc_translated 2>$null) -eq '1') {
            $arch = 'arm64'
        }
    }
    $cpu = switch ($arch) {
        { @('AMD64', 'x86_64', 'amd64') -ccontains $_ } { 'x64'; break }
        { @('ARM64', 'arm64', 'aarch64') -ccontains $_ } { 'arm64'; break }
        default { $null }
    }
    if ($null -eq $os -or $null -eq $cpu) { return $null }
    return "$os-$cpu"
}

# The npm package that brings the core this copy runs. It carries the plugin's own version, so a copy
# that is not the newest names the release it came with; `latest` when no manifest states a version.
function Get-NSCorePackage {
    foreach ($folder in Get-ChildItem -LiteralPath $pluginRoot -Directory -Force -Filter '.*-plugin') {
        $manifest = Join-Path $folder.FullName 'plugin.json'
        if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) { continue }
        foreach ($line in Get-Content -LiteralPath $manifest) {
            if ($line -cmatch '"version"\s*:\s*"([^"]+)"') { return "nightshift-agents@$($Matches[1])" }
        }
    }
    return 'nightshift-agents@latest'
}

# What a person does about a core that is not installed.
function Get-NSCoreRepair {
    return "install it in a terminal with npx $(Get-NSCorePackage), or as the Install section of $(Join-Path $pluginRoot 'README.md') says"
}

# The per-user folder Nightshift keeps what it installs in: %LOCALAPPDATA%\nightshift on Windows,
# otherwise $XDG_DATA_HOME/nightshift, else ~/.local/share/nightshift. $null when none is set.
function Get-NSData {
    if ($script:NSOnWindows) {
        if ([string]::IsNullOrEmpty($env:LOCALAPPDATA)) { return $null }
        return Join-Path $env:LOCALAPPDATA 'nightshift'
    }
    if (-not [string]::IsNullOrEmpty($env:XDG_DATA_HOME)) { return Join-Path $env:XDG_DATA_HOME 'nightshift' }
    if (-not [string]::IsNullOrEmpty($env:HOME)) { return Join-Path (Join-Path (Join-Path $env:HOME '.local') 'share') 'nightshift' }
    return $null
}

# The per-user store of cores; $null when no per-user folder is set.
function Get-NSStore {
    $data = Get-NSData
    if ($null -eq $data) { return $null }
    return Join-Path $data 'core'
}

# The per-user store of the app's screens, one folder per version; $null when no per-user folder
# is set.
function Get-NSUIStore {
    $data = Get-NSData
    if ($null -eq $data) { return $null }
    return Join-Path $data 'ui'
}

# The core this copy keeps where runtime/core-locations says, with the platform's suffix, first
# match wins; the core reads the same list. $null when the copy holds none.
function Get-NSListedCore {
    foreach ($line in Get-Content -LiteralPath (Join-Path $pluginRoot 'runtime/core-locations')) {
        $rel = $line.Trim()
        if ($rel.Length -eq 0 -or $rel.StartsWith('#')) { continue }
        $candidate = Join-Path $pluginRoot ($rel + $script:NSExeSuffix)
        if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
    }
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
