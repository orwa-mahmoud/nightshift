<#
.SYNOPSIS
  The installed-plugin path through the PowerShell launcher, under the PowerShell that runs this
  script: CI runs it on native Windows under Windows PowerShell and pwsh.
.DESCRIPTION
  A copy of the plugin outside the checkout installs the core the checkout built, from a local
  release folder, through ns.ps1: a hook with no core ends quietly and a verb stops, neither
  downloading anything; install-core --from installs the core and the next verb runs it; and a
  tampered asset is refused with the working core kept.
  It installs the core the checkout built, the release build when there is one and the dev build
  otherwise. Build one first: cargo build --locked --manifest-path core/Cargo.toml
  Exit: 0 when every check holds; otherwise the first failed check is thrown.
#>
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$work = Join-Path ([System.IO.Path]::GetTempPath()) ('ns-install-' + [System.Guid]::NewGuid().ToString('N'))
$pluginRoot = Join-Path $work 'nightshift'
New-Item -ItemType Directory -Force -Path $work | Out-Null
Copy-Item -Recurse -LiteralPath (Join-Path (Join-Path $repo 'plugins') 'nightshift') -Destination $pluginRoot
$windowsRuntime = Join-Path (Join-Path $pluginRoot 'runtime') 'windows'
. (Join-Path $windowsRuntime 'core-release.ps1')
$target = Join-Path (Join-Path $repo 'core') 'target'
$core = $null
foreach ($build in @('release', 'debug')) {
    $built = Join-Path (Join-Path $target $build) ('ns' + $script:NSExeSuffix)
    if (Test-Path -LiteralPath $built -PathType Leaf) { $core = $built; break }
}
if (-not $core) { throw "no built core under $target; run cargo build --locked --manifest-path core/Cargo.toml" }

function Assert-That {
    param([bool]$Holds, [string]$What)
    if (-not $Holds) { throw "not ok: $What" }
    Write-Output "ok $What"
}

# Publish <version> <file> <sha256>: the asset in its release folder and its row in the copy's manifest.
function Publish {
    param([string]$Version, [string]$File, [string]$Sha)
    $platform = Get-NSPlatform
    $folder = Join-Path (Join-Path $work 'mirror') "v$Version"
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    $asset = "ns-$platform" + $script:NSExeSuffix
    Copy-Item -LiteralPath $File -Destination (Join-Path $folder $asset) -Force
    $rows = @("version`t$Version", "source`thttps://example.invalid/v{version}", "asset`t$platform`t$asset`t$Sha")
    [System.IO.File]::WriteAllText((Join-Path (Join-Path $pluginRoot 'runtime') 'core-release.tsv'), ($rows -join "`n") + "`n")
}

try {
    $version = (& $core version | Out-String).Trim()
    $sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $core).Hash.ToLowerInvariant()
    $env:LOCALAPPDATA = Join-Path $work 'local'
    $env:XDG_DATA_HOME = Join-Path $work 'local'
    $ns = Join-Path $windowsRuntime 'ns.ps1'
    Publish $version $core $sha
    $stored = Get-NSStoreCore

    & $ns hook claude hardhat
    Assert-That ($LASTEXITCODE -eq 0) 'a hook with no core ends quietly'
    Assert-That (-not (Test-Path -LiteralPath (Get-NSStore))) 'a hook downloads nothing'

    # The launcher writes the line to its process's own output, so another process has to run it.
    $shell = (Get-Process -Id $PID).Path
    $notice = & $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $ns hook claude core-check | Out-String
    $pluginVersion = (Get-Content -Raw -LiteralPath (Join-Path (Join-Path $pluginRoot '.claude-plugin') 'plugin.json') | ConvertFrom-Json).version
    Assert-That (($notice | ConvertFrom-Json).systemMessage -like "*npx nightshift-agents@$pluginVersion*") 'a session that starts with no core says what to install'

    & $ns version 2>$null
    Assert-That ($LASTEXITCODE -eq 1) 'a verb with no core stops'
    Assert-That (-not (Test-Path -LiteralPath (Get-NSStore))) 'a verb downloads nothing'

    $release = Join-Path (Join-Path $work 'mirror') "v$version"
    & $ns install-core --from $release
    $said = @(& $ns version)
    Assert-That ($LASTEXITCODE -eq 0 -and $said[-1] -eq $version) 'install-core --from installs the core and the next verb runs it'
    $notice = & $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $ns hook claude core-check | Out-String
    Assert-That ([string]::IsNullOrWhiteSpace($notice)) 'a session that starts with its core installed is told nothing'
    Assert-That ((Get-FileHash -Algorithm SHA256 -LiteralPath $stored).Hash.ToLowerInvariant() -eq $sha) 'the store holds the pinned core'

    # A shift named in Arabic, spelled by code point: Windows PowerShell reads this file as ANSI.
    $shift = -join (0x0635, 0x0641, 0x062D, 0x0629 | ForEach-Object { [char]$_ })
    $state = Join-Path (Join-Path $work 'project') '.nightshift'
    New-Item -ItemType Directory -Force -Path (Join-Path (Join-Path $state 'shifts') $shift) | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $state 'state-version'), "4`n")
    $latin = [System.Text.Encoding]::GetEncoding(28591)
    $had = [Console]::OutputEncoding
    [Console]::OutputEncoding = $latin
    $env:NIGHTSHIFT_SHIFT = $shift
    $path = & $ns path --project (Join-Path $work 'project') armed
    $after = [Console]::OutputEncoding.CodePage
    [Console]::OutputEncoding = $had
    Remove-Item Env:NIGHTSHIFT_SHIFT
    Assert-That ("$path".Contains($shift)) 'a path in any script comes back as it is written'
    Assert-That ($after -eq $latin.CodePage) 'the console keeps the encoding it had'

    Publish '9.9.9' $core ('0' * 64)
    & $ns install-core --from (Join-Path (Join-Path $work 'mirror') 'v9.9.9')
    Assert-That ($LASTEXITCODE -eq 1) 'an asset that misses its pinned digest is refused'
    Assert-That (-not (Test-Path -LiteralPath (Join-Path (Get-NSStore) '9.9.9'))) 'nothing of the refused version is installed'
    Assert-That (((& $stored version | Out-String).Trim()) -eq $version) 'the working core still runs'
} finally {
    Remove-Item -Recurse -Force -LiteralPath $work
}
