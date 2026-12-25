<#
.SYNOPSIS
  Install the Nightshift core this plugin copy runs, from a file. It needs no core to run, and it
  downloads nothing: the README's install step brings the core.
.DESCRIPTION
  Same options and results as runtime/install-core:
    & install-core.ps1 --from <path>    install from the asset file, or a folder holding it
    & install-core.ps1 --check          say whether the core is installed; install nothing
    & install-core.ps1 --platform       print the platform whose core this computer needs
  runtime/core-release.tsv names the version and each platform's asset with its SHA-256. The asset
  is checked against that digest before it ever runs, started once to confirm it reports the
  version, and only then moved into the per-user store at
  %LOCALAPPDATA%\nightshift\core\<version>\<platform>\ns.exe. Every version stays in the store, so a
  run still using an earlier one keeps working.
  Exit: 0 installed or already installed; 1 not installed, with the reason and the repair on
  stderr; 2 a usage error.
#>
param(
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest = @()
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSCommandPath))
. (Join-Path $PSScriptRoot 'core-release.ps1')

function Stop-Usage {
    [Console]::Error.WriteLine('usage: install-core.ps1 --from <asset file or folder> | --check | --platform')
    exit 2
}

# Fail <what happened> [<what to do>]
function Fail {
    param([string]$What, [string]$Repair = '')
    [Console]::Error.WriteLine("install-core: $What")
    if ($Repair.Length -gt 0) { [Console]::Error.WriteLine("install-core: $Repair") }
    exit 1
}

$from = ''
$check = $false
$named = $false
for ($i = 0; $i -lt $Rest.Count; $i++) {
    switch -CaseSensitive ($Rest[$i]) {
        '--from' {
            if ($i + 1 -ge $Rest.Count -or $Rest[$i + 1].Length -eq 0) { Stop-Usage }
            $from = $Rest[$i + 1]
            $i++
        }
        '--check' { $check = $true }
        '--platform' { $named = $true }
        default { Stop-Usage }
    }
}

$buildHint = 'build it in a checkout of the repository with: cargo build --release --manifest-path core/Cargo.toml'
$version = Get-NSRelease 'version'
if ($null -eq $version) { Fail "$pluginRoot/runtime/core-release.tsv names no version" }
$platform = Get-NSPlatform
if ($null -eq $platform) { Fail 'no Nightshift core is published for this operating system and processor' $buildHint }
if ($named) {
    Write-Output $platform
    exit 0
}
$store = Get-NSStore
if ($null -eq $store) { Fail 'no per-user folder is set (LOCALAPPDATA, XDG_DATA_HOME or HOME), so there is no store for the core' }
$target = Get-NSStoreCore

$row = Get-NSRelease 'asset' $platform
if ($null -eq $row) { Fail "release $version publishes no core for $platform" $buildHint }
$asset = $row[0]
$pinned = $row[1]

function Get-Sha256 {
    param([string]$Path)
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

# What the core at $Path prints for `version`, and its exit status; a core the system will not
# start gives the reason and status 126.
function Invoke-NSVersion {
    param([string]$Path)
    # Windows PowerShell turns a native program's error output into a terminating error under Stop.
    $ErrorActionPreference = 'Continue'
    try {
        $said = (& $Path version 2>&1 | Out-String).Trim()
        return @($said, $LASTEXITCODE)
    } catch {
        return @($_.Exception.Message, 126)
    }
}

function Test-Verified {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    if ((Get-Sha256 $Path) -ne $pinned) { return $false }
    $result = Invoke-NSVersion $Path
    return ($result[1] -eq 0 -and $result[0] -eq $version)
}

if (Test-Verified $target) {
    Write-Output "core $version for $platform is installed at $target"
    exit 0
}
$missing = "core $version for $platform is not installed at $target"
$repair = Get-NSCoreRepair
if ($check -or $from.Length -eq 0) { Fail $missing $repair }

$incoming = Join-Path $store '.incoming'
New-Item -ItemType Directory -Force -Path $incoming | Out-Null
# A copy that a killed install left behind is a day old before it is cleared.
Get-ChildItem -LiteralPath $incoming -File -Filter 'ns.*' |
    Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-1) } |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force }
$tmp = Join-Path $incoming ('ns.' + [System.Guid]::NewGuid().ToString('N') + $script:NSExeSuffix)

try {
    $sourceFile = $from
    if (Test-Path -LiteralPath $from -PathType Container) { $sourceFile = Join-Path $from $asset }
    if (-not (Test-Path -LiteralPath $sourceFile -PathType Leaf)) {
        Fail "no core asset at $sourceFile" "pass the file $asset, or the folder that holds it"
    }
    Copy-Item -LiteralPath $sourceFile -Destination $tmp

    $actual = Get-Sha256 $tmp
    if ($actual -ne $pinned) {
        Fail "the core does not match the SHA-256 pinned for $platform (pinned $pinned, got $actual); nothing was installed" `
            "use the file release $version published for $platform"
    }
    if ($script:NSOnWindows) {
        # The digest proves the file is the release's, so a download mark it carries is lifted.
        Unblock-File -LiteralPath $tmp
    } else {
        & chmod 755 $tmp
    }
    $result = Invoke-NSVersion $tmp
    if ($result[1] -eq 126 -or $result[1] -eq 127) {
        Fail "the system refused to run the core from $incoming ($($result[0])); nothing was installed" `
            'a policy or the folder may block programs there; set LOCALAPPDATA (XDG_DATA_HOME outside Windows) to a folder that allows them and install again'
    }
    if ($result[1] -ne 0 -or $result[0] -ne $version) {
        Fail "the core for $platform did not report version $version (exit $($result[1]): $($result[0])); nothing was installed"
    }

    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $target) | Out-Null
    try {
        Move-Item -LiteralPath $tmp -Destination $target -Force
    } catch {
        Fail "cannot move the verified core to ${target}: $($_.Exception.Message)" 'close the sessions that run it and try again'
    }
    Write-Output "installed core $version for $platform at $target"
    exit 0
} finally {
    if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force }
}
