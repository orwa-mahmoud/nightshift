<#
.SYNOPSIS
  Install a release of the app's screens. It needs no core, no Node and no tar program.
.DESCRIPTION
  Same options and results as runtime/install-ui:
    & install-ui.ps1                        download the newest published screens
    & install-ui.ps1 --version <version>    download that release of the screens
    & install-ui.ps1 --named                download the release this plugin copy names
    & install-ui.ps1 --from <path>          install with no network, from the release's archive, a
                                            folder that holds archives, or a folder of built screens
    & install-ui.ps1 --list                 the installed screens, and the ones the core serves
    & install-ui.ps1 --pin <version>        serve that installed version until --unpin
    & install-ui.ps1 --unpin                serve the newest version that fits the core again
    & install-ui.ps1 --remove <version>     delete one installed version
  The screens are released on their own, each version built for one contract with the core.
  runtime/ui-release.tsv names where a release publishes its archive, where the list of releases
  is, and the release this plugin copy ships with, by version and SHA-256. The archive is checked
  against that SHA-256, or for any other release the one published beside it, before it is unpacked, refused
  when an entry leaves its folder or its manifest.json is missing, malformed or names another
  version, unpacked inside the store and only then renamed into place at
  %LOCALAPPDATA%\nightshift\ui\<version>. Every version stays in the store until --remove names it;
  the core serves the newest one built for its contract, or the pinned one.
  NIGHTSHIFT_UI_MIRROR replaces the release address, {version} included, and NIGHTSHIFT_UI_INDEX the
  address of the list of releases, for a mirror; a file:// address names a file.
  Exit: 0 done, or already so; 1 not done, with the reason and the repair on stderr; 2 a usage
  error.
#>
param(
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest = @()
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSCommandPath))
. (Join-Path $PSScriptRoot 'core-release.ps1')
$releaseFile = Join-Path (Join-Path $pluginRoot 'runtime') 'ui-release.tsv'
$ns = "& `"$(Join-Path $PSScriptRoot 'ns.ps1')`""
# The archive's one top-level folder, and the two files every set of screens holds.
$folder = 'nightshift-ui'
$page = 'index.html'
$manifest = 'manifest.json'
$versionPattern = '^[0-9]+(\.[0-9]+)*(-[0-9A-Za-z.-]+)?$'
$tarBlock = 512

function Stop-Usage {
    [Console]::Error.WriteLine('usage: install-ui.ps1 [--version <version> | --named] [--from <archive or folder>]')
    [Console]::Error.WriteLine('       install-ui.ps1 --list | --pin <version> | --unpin | --remove <version>')
    exit 2
}

# Fail <what happened> [<what to do>]
function Fail {
    param([string]$What, [string]$Repair = '')
    [Console]::Error.WriteLine("install-ui: $What")
    if ($Repair.Length -gt 0) { [Console]::Error.WriteLine("install-ui: $Repair") }
    exit 1
}

# That row's value in runtime/ui-release.tsv; $null when it has none.
function Get-UIRelease {
    param([string]$Kind)
    foreach ($line in Get-Content -LiteralPath $releaseFile) {
        if ($line.Length -eq 0 -or $line.StartsWith('#')) { continue }
        $fields = $line.TrimEnd("`r").Split("`t")
        if ($fields.Count -ge 2 -and $fields[0] -ceq $Kind -and $fields[1].Length -gt 0) { return $fields[1] }
    }
    return $null
}

# The newest of the release versions given, compared number by number; $null when there is none.
function Get-Newest {
    param([string[]]$Versions)
    $final = @($Versions | Where-Object { $_ -cmatch '^[0-9]+(\.[0-9]+)*$' })
    if ($final.Count -eq 0) { return $null }
    return @($final | Sort-Object -Property { (($_.Split('.') | ForEach-Object { ([decimal]$_).ToString('000000000000000000000') }) -join '.') })[-1]
}

# Download the address into the file; a file:// address names a file.
function Save-Address {
    param([string]$Address, [string]$File)
    if ($Address.StartsWith('file://')) {
        Copy-Item -LiteralPath ([System.Uri]$Address).LocalPath -Destination $File
    } else {
        Invoke-WebRequest -UseBasicParsing -Uri $Address -OutFile $File
    }
}

# The core this copy runs, when it has one already; nothing is installed to find out.
function Get-Core {
    $listed = Get-NSListedCore
    if ($null -ne $listed) { return $listed }
    $stored = Get-NSStoreCore
    if ($null -ne $stored -and (Test-Path -LiteralPath $stored -PathType Leaf)) { return $stored }
    return $null
}

# Print what the core says about the installed screens. $script:CoreReported says whether it did:
# not when no core is installed or it cannot say.
$script:CoreReported = $false
function Write-CoreReport {
    $core = Get-Core
    if ($null -eq $core) { return }
    $env:NIGHTSHIFT_PLUGIN_ROOT = $pluginRoot
    # Windows PowerShell turns a native program's error output into a terminating error under Stop.
    $ErrorActionPreference = 'Continue'
    & $core ui --list-screens
    $script:CoreReported = ($LASTEXITCODE -eq 0)
}

# A text field of a tar header: its bytes up to the first zero.
function Get-TarText {
    param([byte[]]$Header, [int]$Offset, [int]$Length)
    $end = [System.Array]::IndexOf($Header, [byte]0, $Offset, $Length)
    if ($end -lt 0) { $end = $Offset + $Length }
    return [System.Text.Encoding]::UTF8.GetString($Header, $Offset, $end - $Offset)
}

# Unpack a gzip-compressed tar archive into $Into. Every entry is a file or a folder inside
# $folder; an entry anywhere else, a link or a special file stops it with the reason.
function Expand-Screens {
    param([string]$Archive, [string]$Into)
    $bytes = New-Object System.IO.MemoryStream
    $file = [System.IO.File]::OpenRead($Archive)
    try {
        $gzip = New-Object System.IO.Compression.GZipStream($file, [System.IO.Compression.CompressionMode]::Decompress)
        try { $gzip.CopyTo($bytes) } finally { $gzip.Dispose() }
    } finally { $file.Dispose() }
    $data = $bytes.ToArray()
    $at = 0
    $longName = $null
    while ($at + $tarBlock -le $data.Length) {
        $header = New-Object byte[] $tarBlock
        [System.Array]::Copy($data, $at, $header, 0, $tarBlock)
        $at += $tarBlock
        # A block with no name ends the archive.
        if ($header[0] -eq 0) { break }
        $name = Get-TarText $header 0 100
        $prefix = Get-TarText $header 345 155
        if ((Get-TarText $header 257 5) -ceq 'ustar' -and $prefix.Length -gt 0) { $name = "$prefix/$name" }
        $sizeText = (Get-TarText $header 124 12).Trim()
        if ($sizeText -notmatch '^[0-7]*$') { throw "the entry $name states a size this installer does not read" }
        $size = 0
        if ($sizeText.Length -gt 0) { $size = [System.Convert]::ToInt64($sizeText, 8) }
        if ($at + $size -gt $data.Length) { throw "the entry $name is cut short" }
        $kind = [char]$header[156]
        $body = $at
        $at += [long]([System.Math]::Ceiling($size / $tarBlock)) * $tarBlock
        if ($kind -ceq 'g') { continue }
        if ($kind -ceq 'x' -or $kind -ceq 'L') {
            $text = [System.Text.Encoding]::UTF8.GetString($data, $body, $size)
            if ($kind -ceq 'L') {
                $longName = $text.TrimEnd([char]0)
            } else {
                # Each record of an extended header is "<length> <key>=<value>" and a line break.
                foreach ($record in $text.Split("`n")) {
                    if ($record -cmatch '^[0-9]+ path=(.*)$') { $longName = $Matches[1] }
                }
            }
            continue
        }
        if ($null -ne $longName) {
            $name = $longName
            $longName = $null
        }
        $isFolder = $kind -ceq '5'
        if (-not $isFolder -and $kind -cne '0' -and $kind -cne [char]0) {
            throw "the archive holds links or special files ($name), which no release of the screens does"
        }
        $parts = @($name.Split('/') | Where-Object { $_.Length -gt 0 })
        $inside = $parts.Count -gt 0 -and $parts[0] -ceq $folder -and -not $name.StartsWith('/')
        foreach ($part in $parts) {
            if ($part -ceq '..' -or $part -ceq '.' -or $part.IndexOfAny([char[]]':\') -ge 0) { $inside = $false }
        }
        if (-not $inside) { throw "the archive holds $name, outside its $folder/ folder" }
        $target = $Into
        foreach ($part in $parts) { $target = Join-Path $target $part }
        if ($isFolder) {
            New-Item -ItemType Directory -Force -Path $target | Out-Null
            continue
        }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $target) | Out-Null
        $out = [System.IO.File]::Create($target)
        try { $out.Write($data, $body, $size) } finally { $out.Dispose() }
    }
}

$mode = 'install'
$version = ''
$from = ''
$named = ''
for ($i = 0; $i -lt $Rest.Count; $i++) {
    $option = $Rest[$i]
    switch -CaseSensitive ($option) {
        { @('--version', '--from', '--pin', '--remove') -ccontains $_ } {
            if ($i + 1 -ge $Rest.Count -or $Rest[$i + 1].Length -eq 0) { Stop-Usage }
            $value = $Rest[$i + 1]
            $i++
            if ($option -ceq '--version') {
                if ($mode -cne 'install' -or $version.Length -gt 0 -or $named.Length -gt 0) { Stop-Usage }
                $version = $value
            } elseif ($option -ceq '--from') {
                if ($mode -cne 'install' -or $from.Length -gt 0 -or $named.Length -gt 0) { Stop-Usage }
                $from = $value
            } else {
                if ($mode -cne 'install' -or $version.Length -gt 0 -or $from.Length -gt 0 -or $named.Length -gt 0) { Stop-Usage }
                $mode = $option.Substring(2)
                $version = $value
            }
            break
        }
        '--named' {
            if ($mode -cne 'install' -or $version.Length -gt 0 -or $from.Length -gt 0 -or $named.Length -gt 0) { Stop-Usage }
            $named = $option
            break
        }
        { @('--list', '--unpin') -ccontains $_ } {
            if ($mode -cne 'install' -or $version.Length -gt 0 -or $from.Length -gt 0 -or $named.Length -gt 0) { Stop-Usage }
            $mode = $option.Substring(2)
            break
        }
        default { Stop-Usage }
    }
}
if ($version.Length -gt 0 -and $version -cnotmatch $versionPattern) {
    Fail "$version is not a version" 'name one as the release does, for example 1.4.0'
}

$store = Get-NSUIStore
if ($null -eq $store) { Fail 'no per-user folder is set (LOCALAPPDATA, XDG_DATA_HOME or HOME), so there is no store for the screens' }
$pinFile = Join-Path $store 'pinned'
$incoming = Join-Path $store '.incoming'
$pinned = ''
if (Test-Path -LiteralPath $pinFile -PathType Leaf) { $pinned = ([System.IO.File]::ReadAllText($pinFile)).Trim() }

# A folder of its own inside the store, for work that is renamed into place when done.
function New-Scratch {
    New-Item -ItemType Directory -Force -Path $incoming | Out-Null
    # What a killed install left behind is a day old before it is cleared.
    Get-ChildItem -LiteralPath $incoming -Force |
        Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-1) } |
        ForEach-Object { Remove-Item -LiteralPath $_.FullName -Recurse -Force }
    $scratch = Join-Path $incoming ('ui.' + [System.Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $scratch | Out-Null
    return $scratch
}

# The versions in the store, as folder names.
function Get-Stored {
    if (-not (Test-Path -LiteralPath $store -PathType Container)) { return @() }
    return @(Get-ChildItem -LiteralPath $store -Directory |
            Where-Object { $_.Name -cmatch $versionPattern -and (Test-Path -LiteralPath (Join-Path $_.FullName $page) -PathType Leaf) } |
            ForEach-Object { $_.Name })
}

# What the manifest of the screens at $Root names; $null when it is not JSON.
function Read-Manifest {
    param([string]$Root)
    try {
        return (Get-Content -LiteralPath (Join-Path $Root $manifest) -Raw | ConvertFrom-Json)
    } catch {
        return $null
    }
}

# A manifest's field as text; empty when it has none.
function Get-Field {
    param($Json, [string]$Name)
    if ($null -eq $Json -or $null -eq $Json.PSObject.Properties[$Name]) { return '' }
    return [string]$Json.PSObject.Properties[$Name].Value
}

if ($mode -ceq 'list') {
    Write-CoreReport
    if ($script:CoreReported) { exit 0 }
    $stored = @(Get-Stored)
    foreach ($name in $stored) {
        $mark = ''
        if ($name -ceq $pinned) { $mark = ', pinned' }
        $root = Join-Path $store $name
        Write-Output "$name`tthe per-user store$mark`tcontract $(Get-Field (Read-Manifest $root) 'contract')`t$root"
    }
    if ($stored.Count -eq 0) { Write-Output "No screens are installed in $store." }
    Write-Output "The core this copy runs is not installed, so which of these it serves is not known. Install it with: $ns install-core"
    exit 0
}
if ($mode -ceq 'pin') {
    if (-not (Test-Path -LiteralPath (Join-Path (Join-Path $store $version) $page) -PathType Leaf)) {
        Fail "screens $version are not installed in $store" "install them with: $ns install-ui --version $version"
    }
    $scratch = New-Scratch
    try {
        $next = Join-Path $scratch 'pinned'
        [System.IO.File]::WriteAllText($next, "$version`n")
        Move-Item -LiteralPath $next -Destination $pinFile -Force
    } catch {
        Fail "cannot write ${pinFile}: $($_.Exception.Message)"
    } finally {
        Remove-Item -LiteralPath $scratch -Recurse -Force
    }
    Write-Output "pinned screens $version; the app serves them from its next start until: $ns install-ui --unpin"
    exit 0
}
if ($mode -ceq 'unpin') {
    if (Test-Path -LiteralPath $pinFile) {
        Remove-Item -LiteralPath $pinFile -Force
        Write-Output "unpinned screens $pinned; the app serves the newest version that fits its core from its next start"
    } else {
        Write-Output 'no screens are pinned'
    }
    exit 0
}
if ($mode -ceq 'remove') {
    $installed = Join-Path $store $version
    if (-not (Test-Path -LiteralPath $installed -PathType Container)) {
        Fail "screens $version are not installed in $store" "see what is with: $ns install-ui --list"
    }
    if ($version -ceq $pinned) { Fail "screens $version are pinned, so they are kept" "unpin them first with: $ns install-ui --unpin" }
    $scratch = New-Scratch
    try {
        Move-Item -LiteralPath $installed -Destination (Join-Path $scratch 'removed')
    } catch {
        Remove-Item -LiteralPath $scratch -Recurse -Force
        Fail "cannot move $installed out of the store: $($_.Exception.Message)" 'close the app that serves these screens and try again'
    }
    Remove-Item -LiteralPath $scratch -Recurse -Force
    Write-Output "removed screens $version from $store"
    Write-Output 'An app that is running is not checked: one serving these screens shows missing pages until it is started again.'
    exit 0
}

if ($named.Length -gt 0) {
    $version = [string](Get-UIRelease 'version')
    $named = [string](Get-UIRelease 'sha256')
    if ($version.Length -eq 0 -or $named.Length -eq 0) {
        Fail 'this plugin copy names no screens' "install the newest published with: $ns install-ui"
    }
    if ($version -cnotmatch $versionPattern) { Fail "$releaseFile names $version, which is not a version" }
}
$archiveName = Get-UIRelease 'archive'
if ($null -eq $archiveName) { Fail "$releaseFile names no archive" }
if ($version.Length -gt 0 -and (Test-Path -LiteralPath (Join-Path (Join-Path $store $version) $page) -PathType Leaf)) {
    Write-Output "screens $version are installed at $(Join-Path $store $version)"
    exit 0
}

$scratch = New-Scratch
try {
    $archive = ''
    $expected = ''
    $check = $false
    $built = ''
    $failure = 'pass a release''s archive, the folder that holds it, or a folder of built screens'
    if ($from.Length -gt 0) {
        if ((Test-Path -LiteralPath $from -PathType Container) -and (Test-Path -LiteralPath (Join-Path $from $page) -PathType Leaf)) {
            $built = $from
        } elseif (Test-Path -LiteralPath $from -PathType Container) {
            if ($version.Length -eq 0) {
                $prefix = $archiveName.Substring(0, $archiveName.IndexOf('{version}'))
                $suffix = $archiveName.Substring($archiveName.IndexOf('{version}') + '{version}'.Length)
                $held = @(Get-ChildItem -LiteralPath $from -File |
                        Where-Object { $_.Name.StartsWith($prefix) -and $_.Name.EndsWith($suffix) -and $_.Name.Length -gt ($prefix.Length + $suffix.Length) } |
                        ForEach-Object { $_.Name.Substring($prefix.Length, $_.Name.Length - $prefix.Length - $suffix.Length) })
                $version = Get-Newest $held
                if ($null -eq $version) { Fail "$from holds no $page and no $($archiveName.Replace('{version}', '<version>'))" $failure }
            }
            $archive = Join-Path $from $archiveName.Replace('{version}', $version)
            if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) {
                Fail "no archive at $archive" "pass the archive of release $version, or the folder that holds it"
            }
        } elseif (Test-Path -LiteralPath $from -PathType Leaf) {
            $archive = $from
        } else {
            Fail "nothing at $from" $failure
        }
        if ($archive.Length -gt 0) {
            if (Test-Path -LiteralPath "$archive.sha256" -PathType Leaf) {
                $expected = [System.IO.File]::ReadAllText("$archive.sha256")
                $check = $true
            } else {
                [Console]::Error.WriteLine("install-ui: no $(Split-Path -Leaf $archive).sha256 is beside the archive, so its SHA-256 is not checked")
            }
        }
    } else {
        $base = $env:NIGHTSHIFT_UI_MIRROR
        if ([string]::IsNullOrEmpty($base)) { $base = Get-UIRelease 'source' }
        if ($null -eq $base) { Fail "$releaseFile names no source" }
        if ($version.Length -eq 0) {
            $index = $env:NIGHTSHIFT_UI_INDEX
            if ([string]::IsNullOrEmpty($index)) {
                if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_UI_MIRROR)) {
                    Fail 'NIGHTSHIFT_UI_MIRROR is set without NIGHTSHIFT_UI_INDEX, so the newest release is not known' `
                        'name the version with --version, or set NIGHTSHIFT_UI_INDEX to the mirror''s list of releases'
                }
                $index = Get-UIRelease 'index'
                if ($null -eq $index) { Fail "$releaseFile names no index" }
            }
            $tag = Get-UIRelease 'tag'
            if ($null -eq $tag) { Fail "$releaseFile names no tag" }
            $tag = [regex]::Escape($tag.Substring(0, $tag.IndexOf('{version}')))
            $indexFile = Join-Path $scratch 'index'
            try {
                Save-Address $index $indexFile
            } catch {
                Fail "could not read the list of releases at ${index}: $($_.Exception.Message)" 'check the network and try again, or name the version with --version'
            }
            $published = @()
            foreach ($piece in ([System.IO.File]::ReadAllText($indexFile)).Split([char[]]",`n")) {
                $piece = $piece.TrimEnd("`r")
                if ($piece -cmatch ('^[\s\[{]*"tag_name"\s*:\s*"' + $tag + '([^"]*)"') -or $piece -cmatch ('^\s*' + $tag + '([^\s"]*)\s*$')) {
                    $published += $Matches[1]
                }
            }
            $version = Get-Newest $published
            if ($null -eq $version) {
                Fail "the list of releases at $index names no release of the screens ($([regex]::Unescape($tag))<version>)" 'name the version with --version'
            }
            if (Test-Path -LiteralPath (Join-Path (Join-Path $store $version) $page) -PathType Leaf) {
                Write-Output "screens $version, the newest published, are installed at $(Join-Path $store $version)"
                exit 0
            }
        }
        $name = $archiveName.Replace('{version}', $version)
        $url = $base.Replace('{version}', $version) + '/' + $name
        $offline = "or download $url and $url.sha256 with a browser and run: $ns install-ui --from <the downloaded archive>"
        $archive = Join-Path $scratch $name
        $shaFile = Join-Path $scratch 'sha256'
        try {
            Save-Address $url $archive
        } catch {
            Fail "could not download ${url}: $($_.Exception.Message)" "check the network and the version and try again, $offline"
        }
        if ($named.Length -gt 0) {
            $expected = $named
        } else {
            try {
                Save-Address "$url.sha256" $shaFile
            } catch {
                Fail "could not download $url.sha256: $($_.Exception.Message)" "check the network and try again, $offline"
            }
            $expected = [System.IO.File]::ReadAllText($shaFile)
        }
        $check = $true
    }

    if ($archive.Length -gt 0) {
        $archiveLeaf = Split-Path -Leaf $archive
        if ($check) {
            $firstLine = @($expected.Split("`n"))[0].TrimEnd("`r")
            if ($firstLine -notmatch '^([0-9A-Fa-f]{64})(\s.*)?$') {
                Fail "the published SHA-256 of $archiveLeaf is not a SHA-256; nothing was installed" 'download the .sha256 file again'
            }
            $expected = $Matches[1].ToLowerInvariant()
            $actual = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash.ToLowerInvariant()
            if ($actual -ne $expected) {
                Fail "the screens' archive does not match its published SHA-256 (published $expected, got $actual); nothing was installed" `
                    'download it again; if it still differs, the file is not the one the release published'
            }
        }
        $unpacked = Join-Path $scratch 'unpacked'
        New-Item -ItemType Directory -Path $unpacked | Out-Null
        try {
            Expand-Screens $archive $unpacked
        } catch {
            Fail "$archiveLeaf cannot be installed: $($_.Exception.Message); nothing was installed" 'the file is not a release of the screens'
        }
        $incomingUi = Join-Path $unpacked $folder
    } else {
        $incomingUi = Join-Path $scratch $folder
        Copy-Item -LiteralPath $built -Destination $incomingUi -Recurse
        $links = @(Get-ChildItem -LiteralPath $incomingUi -Recurse -Force | Where-Object { $_.Attributes -band [System.IO.FileAttributes]::ReparsePoint })
        if ($links.Count -gt 0) { Fail 'the screens hold links or special files, which no release of them does; nothing was installed' }
    }

    $rebuild = 'build them with npm run build in app/, or download the release again'
    if (-not (Test-Path -LiteralPath (Join-Path $incomingUi $page) -PathType Leaf)) {
        Fail "the screens hold no $page; nothing was installed" 'the file is not a release of the screens'
    }
    if (-not (Test-Path -LiteralPath (Join-Path $incomingUi $manifest) -PathType Leaf)) {
        Fail "the screens hold no $manifest, so their version and contract are not known; nothing was installed" $rebuild
    }
    $json = Read-Manifest $incomingUi
    $said = Get-Field $json 'version'
    if ($said.Length -eq 0 -or (Get-Field $json 'contract').Length -eq 0 -or $said -cnotmatch $versionPattern) {
        Fail "the screens' $manifest names no version and contract a core can read; nothing was installed" $rebuild
    }
    if ($version.Length -gt 0 -and $said -cne $version) {
        Fail "the screens' $manifest names version $said, not $version; nothing was installed" "install them as what they are with: $ns install-ui --version $said"
    }
    $version = $said
    $target = Join-Path $store $version
    if (Test-Path -LiteralPath $target) {
        if (-not (Test-Path -LiteralPath (Join-Path $target $page) -PathType Leaf)) {
            Fail "$target exists and holds no screens" "remove it with: $ns install-ui --remove $version"
        }
        Write-Output "screens $version are installed at $target"
        exit 0
    }
    try {
        Move-Item -LiteralPath $incomingUi -Destination $target
    } catch {
        Fail "cannot move the verified screens to ${target}: $($_.Exception.Message)"
    }
    Write-Output "installed screens $version at $target"
    Write-CoreReport
    if (-not $script:CoreReported) {
        Write-Output "The core serves the newest installed screens built for its contract; once it is installed, see which with: $ns install-ui --list"
    }
    exit 0
} finally {
    if (Test-Path -LiteralPath $scratch) { Remove-Item -LiteralPath $scratch -Recurse -Force }
}
