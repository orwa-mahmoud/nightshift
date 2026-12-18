<#
.SYNOPSIS
  The app's screens released on their own, through the PowerShell launcher and installer, under the
  PowerShell that runs this script: CI runs it on native Windows under Windows PowerShell and pwsh.
.DESCRIPTION
  A copy of the plugin outside the checkout, holding the core the checkout built, installs releases
  of the screens from a local mirror through ns.ps1, which has the core download them: by version,
  the newest published for the core's contract, and from an archive with no network; the plugin's
  installer alone downloads nothing. A tampered archive, a manifest naming another version, an entry outside
  the archive's folder and a link are each refused with the store left as it was. The core serves
  the newest version built for its contract, the pinned one, and the one before a removed one.
  Run from the repository root after: cargo build --release --locked --manifest-path core/Cargo.toml
  Exit: 0 when every check holds; otherwise the first failed check is thrown.
#>
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$work = Join-Path ([System.IO.Path]::GetTempPath()) ('ns-install-ui-' + [System.Guid]::NewGuid().ToString('N'))
$pluginRoot = Join-Path $work 'nightshift'
New-Item -ItemType Directory -Force -Path $work | Out-Null
Copy-Item -Recurse -LiteralPath (Join-Path (Join-Path $repo 'plugins') 'nightshift') -Destination $pluginRoot
# A copy that names no screens; the check that wants named screens adds its own.
$named = Join-Path (Join-Path $pluginRoot 'runtime') 'ui-release.tsv'
[System.IO.File]::WriteAllText($named, ((@(Get-Content -LiteralPath $named | Where-Object { $_ -notmatch '^(version|contract|sha256)\t' })) -join "`n") + "`n")
$windowsRuntime = Join-Path (Join-Path $pluginRoot 'runtime') 'windows'
. (Join-Path $windowsRuntime 'core-release.ps1')
$target = Join-Path (Join-Path $repo 'core') 'target'
$core = @('release', 'debug') | ForEach-Object { Join-Path (Join-Path $target $_) ('ns' + $script:NSExeSuffix) } |
    Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
if ($null -eq $core) { throw "no built core under $target" }

function Assert-That {
    param([bool]$Holds, [string]$What)
    if (-not $Holds) { throw "not ok: $What" }
    Write-Output "ok $What"
}

# One 512-byte tar header.
function New-TarHeader {
    param([string]$Name, [long]$Size, [char]$Kind, [string]$Link = '')
    $header = New-Object byte[] 512
    $put = { param([string]$Text, [int]$At) $b = [System.Text.Encoding]::ASCII.GetBytes($Text); [System.Array]::Copy($b, 0, $header, $At, $b.Length) }
    & $put $Name 0
    & $put $(if ($Kind -eq '5') { '0000755' } else { '0000644' }) 100
    & $put '0000000' 108
    & $put '0000000' 116
    & $put ([System.Convert]::ToString($Size, 8).PadLeft(11, '0')) 124
    & $put '00000000000' 136
    & $put '        ' 148
    $header[156] = [byte]$Kind
    & $put $Link 157
    & $put 'ustar' 257
    & $put '00' 263
    $sum = 0
    foreach ($b in $header) { $sum += $b }
    & $put ([System.Convert]::ToString($sum, 8).PadLeft(6, '0')) 148
    $header[154] = 0
    $header[155] = 32
    return , $header
}

# Write-Archive <file> <entries>: a gzip-compressed tar archive of the entries, each a name, a kind
# ('0' file, '5' folder, '2' link) and a text, with its SHA-256 published beside it.
function Write-Archive {
    param([string]$File, [object[]]$Entries)
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $File) | Out-Null
    $out = [System.IO.File]::Create($File)
    $gzip = New-Object System.IO.Compression.GZipStream($out, [System.IO.Compression.CompressionMode]::Compress)
    try {
        foreach ($entry in $Entries) {
            $body = [System.Text.Encoding]::UTF8.GetBytes([string]$entry[2])
            $link = ''
            if ($entry[1] -eq '2') { $link = [string]$entry[2]; $body = New-Object byte[] 0 }
            $header = New-TarHeader $entry[0] $body.Length ([char]$entry[1]) $link
            $gzip.Write($header, 0, 512)
            $gzip.Write($body, 0, $body.Length)
            $pad = (512 - ($body.Length % 512)) % 512
            $gzip.Write((New-Object byte[] $pad), 0, $pad)
        }
        $gzip.Write((New-Object byte[] 1024), 0, 1024)
    } finally {
        $gzip.Dispose()
        $out.Dispose()
    }
    $sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $File).Hash.ToLowerInvariant()
    [System.IO.File]::WriteAllText("$File.sha256", "$sha  $(Split-Path -Leaf $File)`n")
}

# The entries of a release of the screens.
function Get-Screens {
    param([string]$Version, [string]$Contract, [string]$Named = $Version)
    return @(
        , @('nightshift-ui/', '5', ''),
        @('nightshift-ui/index.html', '0', "<title>screens $Version</title>"),
        @('nightshift-ui/assets/', '5', ''),
        @('nightshift-ui/assets/app.js', '0', "console.log('$Version');"),
        @('nightshift-ui/manifest.json', '0', "{`"version`": `"$Named`", `"contract`": `"$Contract`"}")
    )
}

$mirror = Join-Path $work 'mirror'
# Publish <version> <entries>: that release in the mirror, and the registry's tag for this core's
# contract naming it.
function Publish {
    param([string]$Version, [object[]]$Entries)
    Write-Archive (Join-Path (Join-Path $mirror "app-v$Version") "nightshift-ui-$Version.tar.gz") $Entries
    $tags = Join-Path $mirror 'tags'
    New-Item -ItemType Directory -Force -Path $tags | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $tags 'nightshift-ui'), "{`"latest`":`"$Version`",`"contract-$($ours.Substring(0, 16))`":`"$Version`"}")
}

# Everything in the store, to compare before and after a refused install.
function Get-StoreListing {
    $store = Get-NSUIStore
    if (-not (Test-Path -LiteralPath $store)) { return '' }
    return (@(Get-ChildItem -LiteralPath $store -Recurse -Force | ForEach-Object { $_.FullName } | Sort-Object) -join "`n")
}

try {
    $env:LOCALAPPDATA = Join-Path $work 'local'
    $env:XDG_DATA_HOME = Join-Path $work 'local'
    $env:APPDATA = Join-Path $work 'config'
    $env:XDG_CONFIG_HOME = Join-Path $work 'config'
    $env:NIGHTSHIFT_APP_UI_ROOT = ''
    $env:NIGHTSHIFT_PLUGIN_ROOT = $pluginRoot
    New-Item -ItemType Directory -Force -Path $mirror | Out-Null
    $env:NIGHTSHIFT_UI_MIRROR = [System.Uri]::new($mirror).AbsoluteUri + '/app-v{version}'
    $env:NIGHTSHIFT_UPDATES_INDEX = [System.Uri]::new($mirror).AbsoluteUri + '/tags/{package}'
    $ns = Join-Path $windowsRuntime 'ns.ps1'
    $store = Get-NSUIStore
    $ours = (@(& $core ui --list-screens)[0] -replace '^Core .*, contract ', '')
    Assert-That ($ours -match '^[0-9a-f]{64}$') 'the core states its contract'
    $bin = Join-Path $pluginRoot 'bin'
    New-Item -ItemType Directory -Force -Path $bin | Out-Null
    Copy-Item -LiteralPath $core -Destination (Join-Path $bin ('ns' + $script:NSExeSuffix))

    Publish '0.9.0' (Get-Screens '0.9.0' $ours)
    & (Join-Path $windowsRuntime 'install-ui.ps1') --version 0.9.0 2>$null
    Assert-That ($LASTEXITCODE -eq 1) 'the plugin''s installer downloads nothing'
    $said = @(& $ns install-ui --version 0.9.0)
    Assert-That ($LASTEXITCODE -eq 0 -and $said[0] -eq "installed screens 0.9.0 at $(Join-Path $store '0.9.0')") 'install-ui --version installs that release'
    $installed = Join-Path (Join-Path (Join-Path $store '0.9.0') 'assets') 'app.js'
    Assert-That ((Get-Content -LiteralPath $installed -Raw) -eq "console.log('0.9.0');") 'the store holds the release''s files'
    Assert-That (@(Get-ChildItem -LiteralPath (Join-Path $store '.incoming') -Force).Count -eq 0) 'nothing is left behind'

    Publish '0.10.0' (Get-Screens '0.10.0' $ours)
    $said = @(& $ns install-ui)
    Assert-That ($LASTEXITCODE -eq 0 -and $said[0] -eq "installed screens 0.10.0 at $(Join-Path $store '0.10.0')") 'with no version the newest release for the core''s contract is installed'
    Assert-That (Test-Path -LiteralPath (Join-Path (Join-Path $store '0.9.0') 'index.html')) 'the earlier version stays beside it'

    $before = Get-StoreListing
    Publish '0.12.0' (Get-Screens '0.12.0' $ours)
    Add-Content -LiteralPath (Join-Path (Join-Path $mirror 'app-v0.12.0') 'nightshift-ui-0.12.0.tar.gz') -Value 'tampered'
    & $ns install-ui --version 0.12.0
    Assert-That ($LASTEXITCODE -eq 1) 'an archive that misses its published digest is refused'
    Publish '0.13.0' (Get-Screens '0.13.0' $ours '0.1.0')
    & $ns install-ui --version 0.13.0
    Assert-That ($LASTEXITCODE -eq 1) 'a manifest that names another version is refused'
    Publish '0.14.0' ((Get-Screens '0.14.0' $ours) + , @('nightshift-ui/../../../escaped', '0', 'out'))
    & $ns install-ui --version 0.14.0
    Assert-That ($LASTEXITCODE -eq 1) 'an entry outside the archive''s folder is refused'
    Assert-That (@(Get-ChildItem -LiteralPath $work -Recurse -Force -Filter 'escaped').Count -eq 0) 'nothing is written outside the store'
    Publish '0.15.0' ((Get-Screens '0.15.0' $ours) + , @('nightshift-ui/assets/link', '2', '/etc'))
    & $ns install-ui --version 0.15.0
    Assert-That ($LASTEXITCODE -eq 1) 'an archive that holds a link is refused'
    Assert-That ((Get-StoreListing) -eq $before) 'every refusal leaves the store as it was'

    & $ns install-ui --named
    Assert-That ($LASTEXITCODE -eq 1) '--named says so when the plugin names no screens'
    Publish '0.8.5' (Get-Screens '0.8.5' $ours)
    $named = Join-Path (Join-Path $mirror 'app-v0.8.5') 'nightshift-ui-0.8.5.tar.gz'
    $sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $named).Hash.ToLowerInvariant()
    Remove-Item -LiteralPath "$named.sha256"
    Add-Content -LiteralPath (Join-Path (Join-Path $pluginRoot 'runtime') 'ui-release.tsv') -Value "version`t0.8.5`ncontract`t$ours`nsha256`t$sha"
    & $ns install-ui --named | Out-Null
    Assert-That ($LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath (Join-Path (Join-Path $store '0.8.5') 'index.html'))) '--named installs the screens the plugin names, checked against its own digest'

    $bundle = Join-Path $work 'bundle'
    Write-Archive (Join-Path $bundle 'nightshift-ui-0.11.0.tar.gz') (Get-Screens '0.11.0' 'another-contract')
    $env:NIGHTSHIFT_UI_MIRROR = [System.Uri]::new((Join-Path $work 'nowhere')).AbsoluteUri
    & $ns install-ui --from $bundle | Out-Null
    Assert-That ($LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath (Join-Path (Join-Path $store '0.11.0') 'manifest.json'))) '--from installs from a folder of archives with no network'

    $listed = (@(& $ns install-ui --list) -join "`n")
    Assert-That ($listed.Contains("Serving the app's screens 0.10.0 from")) 'the core serves the newest version built for its contract'
    Assert-That ($listed -match 'Screens 0\.11\.0 at .* are skipped') 'and names the newer one built for another'

    & $ns install-ui --pin 0.9.0 | Out-Null
    Assert-That ($LASTEXITCODE -eq 0 -and (@(& $ns install-ui --list) -join "`n").Contains("Serving the app's screens 0.9.0 from")) 'a pinned version is served'
    & $ns install-ui --remove 0.9.0
    Assert-That ($LASTEXITCODE -eq 1 -and (Test-Path -LiteralPath (Join-Path $store '0.9.0'))) 'a pinned version is not removed'
    & $ns install-ui --unpin | Out-Null
    & $ns install-ui --remove 0.10.0 | Out-Null
    Assert-That ($LASTEXITCODE -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $store '0.10.0'))) '--remove deletes one version'
    Assert-That ((@(& $ns install-ui --list) -join "`n").Contains("Serving the app's screens 0.9.0 from")) 'and the core falls back to the one before'
} finally {
    Remove-Item -Recurse -Force -LiteralPath $work
}
