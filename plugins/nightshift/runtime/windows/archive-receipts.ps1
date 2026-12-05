param(
    [string]$Project = [Environment]::CurrentDirectory,
    [string]$Date = '',
    [string[]]$Retire = @(),
    [string]$Run = '',
    [switch]$CarryForward
)

# archive-receipts.ps1 - file a shift into its archive folder, laid out the way it was live. The
# native twin of runtime/archive-receipts.sh, with the same records, the same paths and the same
# rules: only what is closed is filed, once. While an item is open the live side keeps it. When the
# shift has ended and nothing is open or stopped, the contract is filed with the items and what is
# left in runs/<run>/ moves into the archive; lease and lock files are dropped. -CarryForward, or a
# .pending-filing marker, first sends open items to a plan and moves unanswered decisions and open
# snags to the project inbox. Neither is asked here: the owner was asked already.

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

function Write-NSArchiveReceiptsError {
    param([string]$Message)
    [Console]::Error.WriteLine($Message)
}

try {
    $hostPath = Resolve-NSCanonicalPath $Project
}
catch {
    Write-NSArchiveReceiptsError "archive-receipts: cannot cd to $Project"
    exit 1
}

try {
    $workspace = Resolve-NSWorkspaceRoot $hostPath
}
catch {
    Write-NSArchiveReceiptsError 'archive-receipts: invalid .nightshift-link - Nightshift will not guess a workspace'
    exit 2
}

$kind = Get-NSStateKind $workspace
if ($kind -in @('malformed', 'future')) {
    Write-NSArchiveReceiptsError ("archive-receipts: {0}" -f (Get-NSStateRefuseMessage $kind))
    exit 2
}
if ($kind -eq 'absent') {
    Write-NSArchiveReceiptsError "archive-receipts: no .nightshift/ at $workspace"
    exit 2
}

$ns = Join-Path $workspace '.nightshift'
# In a workspace that keeps runs, Archive files one run: the one named, or the only one.
$choice = Select-NSRunChoice $ns $Run
if ($choice.Code -ne 0) {
    Write-NSArchiveReceiptsError ('archive-receipts: ' + $choice.Error)
    exit 2
}
# A helper keeps no records of its own: its item's receipt, snags and log lines are its parent's,
# and are filed with the parent.
$helperParent = Get-NSHelperParent $ns
if ($helperParent.Length -gt 0) {
    Write-Output "archive-receipts: nothing to file for ${env:NIGHTSHIFT_RUN}: it is a helper of $helperParent, whose records hold its work and are filed with that shift"
    exit 0
}
# Items worked while no hook ran are read back from the host transcript before anything is filed,
# so the filed receipt, index and morning page carry those figures.
$usageMutex = Enter-NSMutex $ns '.lock.d'
if ($null -ne $usageMutex) {
    try {
        if (-not (Invoke-NSUsageRebuildUnhooked $ns $workspace)) {
            Write-NSArchiveReceiptsError 'archive-receipts: usage not rebuilt from the session transcript'
        }
    }
    finally { Exit-NSMutex $usageMutex }
}
else {
    Write-NSArchiveReceiptsError 'archive-receipts: usage not rebuilt: the accounting lock is busy'
}
if ([string]::IsNullOrWhiteSpace($Date)) {
    $Date = Get-Date -Format 'yyyy-MM-dd'
}
if ($Date -cnotmatch '^[0-9]{4}-[0-9]{2}-[0-9]{2}$') {
    Write-NSArchiveReceiptsError 'archive-receipts: -Date must be YYYY-MM-DD'
    exit 1
}

# Invoked with -File, PowerShell hands an array parameter through as one string, so the list is
# split here and both invocation styles name the same records.
$Retire = @($Retire | ForEach-Object { $_ -split ',' } | Where-Object { $_ -cne '' })
foreach ($name in $Retire) {
    if ([string]::IsNullOrEmpty($name) -or $name -cmatch '[\\/]' -or $name.StartsWith('.', [StringComparison]::Ordinal)) {
        Write-NSArchiveReceiptsError "archive-receipts: -Retire takes a record name, not a path: $name"
        exit 1
    }
}

# A closed record leaves live storage only when a shift has actually ended and the archived copy
# has been read back and matches. While a shift is armed nothing is removed at all.
$armed = Test-Path -LiteralPath (Get-NSLayoutPath $ns 'armed')
$endedMarker = Get-NSLayoutPath $ns 'ended'
$ended = (Test-Path -LiteralPath $endedMarker -PathType Leaf) -and
    -not ((Get-Item -LiteralPath $endedMarker -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)
$rotate = (-not $armed) -and $ended
if (-not $rotate -and $Retire.Count -gt 0) {
    if ($armed) {
        Write-NSArchiveReceiptsError 'archive-receipts: refuse to retire anything while the shift is armed'
    }
    else {
        Write-NSArchiveReceiptsError 'archive-receipts: refuse to retire anything before the shift has ended'
    }
    exit 2
}

function Get-NSArchiveRel {
    param([string]$Key, [string]$Instance = '')
    return (Get-NSLayoutRelativePath $ns $Key $Instance)
}

function Join-NSArchiveRel {
    param([string]$Base, [string]$Rel)
    return (Join-NSPath $Base ($Rel.Replace('/', [IO.Path]::DirectorySeparatorChar)))
}

$src = Get-NSReceiptsDir $workspace
# Whose records these are. Once the shift has ended, the ending marker says which shift that was,
# even when a policy for the next one is already live; before then the live policy answers.
$policyId = ''
$policyState = Get-NSShiftPolicyState $workspace
if ($policyState['state'] -ceq 'valid') { $policyId = [string]$policyState['policy']['shiftId'] }
$endedId = [string](Get-NSEndedField $workspace 'shiftId')
$shiftId = $policyId
if ($rotate -and -not [string]::IsNullOrEmpty($endedId)) {
    $shiftId = $endedId
}
elseif ([string]::IsNullOrEmpty($shiftId) -or $shiftId -ceq 'unknown') {
    if (-not [string]::IsNullOrEmpty($endedId)) { $shiftId = $endedId }
}
$group = $null
try { $group = Get-NSArchiveGroup -Workspace $workspace -Date $Date -ShiftId $shiftId } catch { $group = $null }
if ([string]::IsNullOrEmpty($group)) {
    Write-NSArchiveReceiptsError 'archive-receipts: archive.root must name a directory inside .nightshift/ - an absolute path, a path with .., or a symlink is not supported'
    exit 2
}
$receiptsRel = Get-NSArchiveRel 'receipts'
$dest = Join-NSArchiveRel $group $receiptsRel
if ((Test-Path -LiteralPath $src) -and (Test-NSReparsePoint $src)) {
    Write-NSArchiveReceiptsError 'archive-receipts: refuse to write through a symlink receipts path'
    exit 2
}
if ((Test-Path -LiteralPath $src) -and -not (Test-Path -LiteralPath $src -PathType Container)) {
    Write-NSArchiveReceiptsError 'archive-receipts: receipts path is not a directory'
    exit 2
}
foreach ($p in @((Get-NSArchiveRoot $workspace), $group, $dest)) {
    if (Test-Path -LiteralPath $p) {
        $item = Get-Item -LiteralPath $p -Force
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            Write-NSArchiveReceiptsError 'archive-receipts: refuse to write through a symlink archive path'
            exit 2
        }
        if (-not (Test-Path -LiteralPath $p -PathType Container)) {
            Write-NSArchiveReceiptsError 'archive-receipts: refuse to write through a non-directory archive path'
            exit 2
        }
    }
}

try { Update-NSReceiptRunIgnore $ns }
catch {
    Write-NSArchiveReceiptsError ('archive-receipts: could not anchor run/ in {0}: {1}; filed run records stay out of the receipts repository' -f (Get-NSLayoutName $ns 'gitignore'), $_.Exception.Message)
}

$utf8 = New-Object Text.UTF8Encoding($false)
$script:copied = 0
$script:removed = 0
$kept = New-Object Collections.Generic.List[string]
$filed = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
$filedLines = New-Object Collections.Generic.List[string]
$script:tickedNames = @(Get-NSTickedReceiptNames $workspace)
# The pages this folder already held before this run. They were repointed when they were filed.
$preFiled = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
if (Test-Path -LiteralPath $group -PathType Container) {
    $groupStart = (Get-Item -LiteralPath $group -Force).FullName.TrimEnd([char]'/', [char]'\')
    foreach ($file in @(Get-ChildItem -LiteralPath $group -File -Recurse -Force -Filter '*.md' -ErrorAction SilentlyContinue)) {
        if ($file.Name.StartsWith('.', [StringComparison]::Ordinal)) { continue }
        $null = $preFiled.Add($file.FullName.Substring($groupStart.Length).TrimStart([char]'/', [char]'\').Replace('\', '/'))
    }
}

# New-NSArchiveFolder <dir> - create a folder inside the shift's folder, refusing one reached
# through a reparse point.
function New-NSArchiveFolder {
    param([string]$Directory)
    $null = New-Item -ItemType Directory -Path $Directory -Force
    if ((Get-Item -LiteralPath $Directory -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        Write-NSArchiveReceiptsError 'archive-receipts: refuse to write through a symlink archive path'
        exit 2
    }
}

# Copy-NSArchiveRecord <source> <directory> <keep|closed|own> - file one record, verify it, and
# retire the source when the shift has ended: closed when it was named or its item is ticked, own
# always, keep never. True when the record now has a verified archived copy.
function Copy-NSArchiveRecord {
    param([string]$Source, [string]$Directory, [string]$Rule)
    if ((Split-Path -Parent $Source) -ceq $src) { Sync-NSReceiptSessions $Source }
    $base = [IO.Path]::GetFileName($Source)
    if ($base.StartsWith('.', [StringComparison]::Ordinal) -or $base -ceq '') { return $false }
    New-NSArchiveFolder $Directory
    $target = Join-Path $Directory $base
    # The leaf is checked too. A reparse point left where this record is about to land would carry
    # its bytes somewhere else and then read back as a faithful copy, so the source stays put.
    if (-not (Test-NSArchiveDest $target)) {
        $kept.Add($base + ' (a link or a directory is in the way of its archived copy)')
        return $false
    }
    if (Test-Path -LiteralPath $target) {
        if (-not (Test-NSArchiveSame $Source $target $group $ns)) {
            # Two different records under one name. Neither is worth losing, so the one already
            # filed stands and the live one stays where it is.
            $kept.Add($base + ' (a different record is already filed under that name)')
            return $false
        }
    }
    else {
        Copy-Item -LiteralPath $Source -Destination $target -Force
        $script:copied++
        if (-not (Test-NSSameFileBytes $Source $target)) {
            $kept.Add($base + ' (the archived copy does not match the source)')
            return $false
        }
    }
    $null = $filed.Add($base)
    if (-not $rotate) { return $true }
    if ($Rule -ceq 'keep') { return $true }
    if ($Rule -ceq 'closed' -and -not (($Retire -ccontains $base) -or ($script:tickedNames -ccontains $base))) { return $true }
    Remove-Item -LiteralPath $Source -Force -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $Source) {
        $kept.Add($base + ' (could not be removed from live storage)')
        return $true
    }
    if ((Split-Path -Parent $Source) -ceq $src) { Remove-NSReceiptSessions $Source }
    $script:removed++
    return $true
}

# Copy-NSArchiveFolder <live-dir> <archived-dir> <name> - one folder of readings, filed as one
# record: under its own name, only when every record in it was, and removed from live storage only
# then.
function Copy-NSArchiveFolder {
    param([string]$Live, [string]$To, [string]$Name)
    $whole = $true
    foreach ($entry in @(Get-ChildItem -LiteralPath $Live -Force -ErrorAction SilentlyContinue |
            Where-Object { -not $_.Name.StartsWith('.') })) {
        if ($entry.PSIsContainer -or ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            $whole = $false
            continue
        }
        if (-not (Copy-NSArchiveRecord $entry.FullName $To 'keep')) { $whole = $false }
    }
    if (-not $whole) {
        $kept.Add($Name + ' (not every record in it could be filed)')
        return
    }
    $null = $filed.Add($Name)
    if (-not $rotate) { return }
    Remove-Item -LiteralPath $Live -Recurse -Force -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $Live) { $kept.Add($Name + ' (could not be removed from live storage)') }
    else { $script:removed++ }
}

# Copy-NSArchiveEvidence <live-dir> <archived-dir> <receipt> - an item's evidence folder, filed
# beside its receipt file by file, and removed from live storage only once the receipt itself was
# and every file in it was filed. Mirrors file_evidence.
function Copy-NSArchiveEvidence {
    param([string]$Live, [string]$To, [string]$Receipt)
    $name = [IO.Path]::GetFileName($Live) + '/'
    if (Test-NSReparsePoint $Live) {
        $kept.Add($name + ' (a link, not a folder of evidence)')
        return
    }
    $whole = $true
    $root = (Get-Item -LiteralPath $Live -Force).FullName.TrimEnd([IO.Path]::DirectorySeparatorChar, [IO.Path]::AltDirectorySeparatorChar)
    $entries = @(Get-ChildItem -LiteralPath $Live -Recurse -Force -ErrorAction SilentlyContinue | Where-Object { -not $_.PSIsContainer })
    $rels = Sort-NSOrdinal @($entries | ForEach-Object { $_.FullName.Substring($root.Length + 1).Replace('\', '/') } |
        Where-Object { -not ('/' + $_).Contains('/.') })
    foreach ($rel in $rels) {
        $file = Join-Path $Live $rel
        $sub = $To
        $slash = $rel.LastIndexOf('/')
        if ($slash -gt 0) { $sub = Join-Path $To $rel.Substring(0, $slash) }
        if (Test-NSReparsePoint $file) { $whole = $false; continue }
        if (-not (Copy-NSArchiveRecord $file $sub 'keep')) { $whole = $false }
    }
    if (-not $whole) {
        $kept.Add($name + ' (not every file in it could be filed)')
        return
    }
    if (-not $rotate) { return }
    # A receipt that stayed live keeps its evidence beside it.
    if (Test-Path -LiteralPath $Receipt) { return }
    Remove-Item -LiteralPath $Live -Recurse -Force -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $Live) { $kept.Add($name + ' (could not be removed from live storage)') }
    else { $script:removed++ }
}

# Get-NSReceiptEvidenceFolders <text> - the folder beside a receipt that each relative link points
# into, once each. A scheme, a leading slash, a climb with ../, a fenced block and a code span are
# not links. A fragment and a title are not part of the path. Mirrors archive-evidence-folders.awk.
function Get-NSReceiptEvidenceFolders {
    param([AllowEmptyString()][string]$Text)
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    $found = New-Object Collections.Generic.List[string]
    $consider = {
        param([string]$Target)
        $hash = $Target.IndexOf('#')
        $path = if ($hash -ge 0) { $Target.Substring(0, $hash) } else { $Target }
        $path = $path.Trim()
        if ($path.StartsWith('<', [StringComparison]::Ordinal)) {
            $end = $path.IndexOf('>')
            if ($end -gt 1) { $path = $path.Substring(1, $end - 1) }
        }
        elseif ($path.IndexOf(' ') -ge 0 -or $path.IndexOf("`t") -ge 0) {
            $cut = $path.IndexOfAny(@([char]' ', [char]"`t"))
            if ($cut -gt 0) { $path = $path.Substring(0, $cut) }
        }
        if ([string]::IsNullOrEmpty($path)) { return }
        if ($path -cmatch '^[A-Za-z][A-Za-z0-9+.-]*:') { return }
        if ($path.StartsWith('/', [StringComparison]::Ordinal)) { return }
        while ($path.StartsWith('./', [StringComparison]::Ordinal)) { $path = $path.Substring(2) }
        if ([string]::IsNullOrEmpty($path) -or $path -cmatch '(^|/)\.\.(/|$)') { return }
        $slash = $path.IndexOf('/')
        if ($slash -eq 0) { return }
        $folder = if ($slash -gt 0) { $path.Substring(0, $slash) } else { $path }
        if ([string]::IsNullOrEmpty($folder) -or $folder.StartsWith('.', [StringComparison]::Ordinal)) { return }
        if ($seen.Contains($folder)) { return }
        $null = $seen.Add($folder)
        $found.Add($folder)
    }
    $lines = $Text -split "`n"
    $fence = $false
    foreach ($raw in $lines) {
        $line = $raw.TrimEnd([char]"`r")
        if ($line -cmatch '^[ \t]*(```|~~~)') {
            $fence = -not $fence
            continue
        }
        if ($fence) { continue }
        $definition = [Text.RegularExpressions.Regex]::Match($line, '^([ \t]*\[[^\]]*\]:[ \t]*)([^ \t]+)(.*)$')
        if ($definition.Success) {
            & $consider $definition.Groups[2].Value
            continue
        }
        $i = 0
        while ($i -lt $line.Length) {
            $ch = $line[$i]
            if ($ch -ceq '`') {
                $tick = $i + 1
                while ($tick -lt $line.Length -and $line[$tick] -cne '`') { $tick++ }
                $i = $tick + 1
                continue
            }
            if ($ch -ceq ']' -and ($i + 1) -lt $line.Length -and $line[$i + 1] -ceq '(') {
                $depth = 1
                $stop = $i + 2
                while ($stop -lt $line.Length -and $depth -gt 0) {
                    if ($line[$stop] -ceq '(') { $depth++ }
                    elseif ($line[$stop] -ceq ')') { $depth-- }
                    if ($depth -eq 0) { break }
                    $stop++
                }
                if ($depth -eq 0) {
                    & $consider $line.Substring($i + 2, $stop - $i - 2)
                    $i = $stop + 1
                    continue
                }
            }
            $i++
        }
    }
    foreach ($name in $found) { Write-Output $name }
}

# Copy-NSLinkedEvidence <folder> <receipt> <seen> - file one folder beside the receipt. The folder
# named after that receipt always qualifies. A link qualifies when it points into another folder
# beside the receipt. A folder named after a different receipt that is still live belongs to that
# receipt: it is filed when that receipt is, and it stays while the item is open. Each name once.
function Copy-NSLinkedEvidence {
    param(
        [string]$Folder,
        [string]$ReceiptPath,
        [System.Collections.Generic.HashSet[string]]$Seen
    )
    if ([string]::IsNullOrEmpty($Folder)) { return }
    if ($Folder.StartsWith('.', [StringComparison]::Ordinal)) { return }
    if ($Folder.Contains('/') -or $Folder.Contains('\')) { return }
    if ($Seen.Contains($Folder)) { return }
    $live = Join-Path $src $Folder
    if (-not (Test-Path -LiteralPath $live -PathType Container)) { return }
    $owner = Join-Path $src ($Folder + '.md')
    if (($owner -cne $ReceiptPath) -and (Test-Path -LiteralPath $owner)) { return }
    $null = $Seen.Add($Folder)
    Copy-NSArchiveEvidence $live (Join-Path $dest $Folder) $ReceiptPath
}

# Get-NSOrdinaryRunFiles <run-dir> - the run's ordinary files. Hidden files, lock directories and
# *.tmp.* staging are not records; the clear step drops them.
function Get-NSOrdinaryRunFiles {
    param([string]$RunDir)
    $root = (Get-Item -LiteralPath $RunDir -Force).FullName.TrimEnd([char]'\', [char]'/')
    $found = New-Object Collections.Generic.List[string]
    foreach ($file in @(Get-ChildItem -LiteralPath $RunDir -Recurse -Force -File -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $rel = $file.FullName.Substring($root.Length).TrimStart([char]'\', [char]'/').Replace('\', '/')
        if ($rel -match '(^|/)\.' -or $rel -like '*.tmp.*') { continue }
        $found.Add($file.FullName)
    }
    if ($found.Count -eq 0) { return }
    # One path per pipeline object. A returned array binds as one string and the sweep then
    # looks for a file whose name is every path joined.
    foreach ($path in (Sort-NSOrdinal $found.ToArray())) {
        Write-Output $path
    }
}

# Copy-NSFinishedRunFiles <run-dir> - copy what is left in a finished run into the archive, through
# Copy-NSArchiveRecord, at the path it has live. The snag log and the parking lot stay for the pass
# that files every remaining entry. A receipts index is a view: the live one is removed and the
# archive writes its own. A stub whose archived copy is already there is removed.
function Copy-NSFinishedRunFiles {
    param([string]$RunDir)
    $nsFull = (Get-Item -LiteralPath $ns -Force).FullName.TrimEnd([char]'\', [char]'/')
    $snagLive = ''
    $parkLive = ''
    foreach ($pair in @(@('snag-log', 'snag'), @('parking-lot', 'park'))) {
        $path = Get-NSLayoutPath $ns $pair[0]
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            if ($pair[0] -ceq 'snag-log') { $snagLive = (Get-Item -LiteralPath $path -Force).FullName }
            else { $parkLive = (Get-Item -LiteralPath $path -Force).FullName }
        }
    }
    foreach ($full in @(Get-NSOrdinaryRunFiles $RunDir)) {
        # A parking lot with no bullet is the page of its decisions, and is filed with them.
        if ($full -ceq $snagLive -or ($full -ceq $parkLive -and [IO.File]::ReadAllText($full) -cmatch '(?m)^- ')) { continue }
        $rel = $full.Substring($nsFull.Length).TrimStart([char]'\', [char]'/').Replace('\', '/')
        if ($rel.EndsWith('/receipts/README.md', [StringComparison]::Ordinal)) {
            Remove-Item -LiteralPath $full -Force -ErrorAction SilentlyContinue
            continue
        }
        $archived = Join-NSArchiveRel $group $rel
        if ((Test-Path -LiteralPath $archived) -and (Test-NSArchiveLiveStub $full)) {
            Remove-Item -LiteralPath $full -Force -ErrorAction SilentlyContinue
            continue
        }
        $destDir = $group
        $slash = $rel.LastIndexOf('/')
        if ($slash -gt 0) { $destDir = Join-NSArchiveRel $group $rel.Substring(0, $slash) }
        $null = Copy-NSArchiveRecord $full $destDir 'own'
        if (Test-Path -LiteralPath $full) { $script:runFolderBlocked = $true }
    }
}

# Remove-NSFinishedRun <run-dir> - drop a stub, then lease, lock and every other
# hidden file, and remove the empty folder. A real file that could not be filed keeps the folder.
function Remove-NSFinishedRun {
    param([string]$RunDir)
    if ($script:runFolderBlocked) { return }
    $nsFull = (Get-Item -LiteralPath $ns -Force).FullName.TrimEnd([char]'\', [char]'/')
    foreach ($full in @(Get-NSOrdinaryRunFiles $RunDir)) {
        if (Test-NSArchiveLiveStub $full) {
            Remove-Item -LiteralPath $full -Force -ErrorAction SilentlyContinue
            continue
        }
        $kept.Add($full.Substring($nsFull.Length).TrimStart([char]'\', [char]'/').Replace('\', '/') + ' (left in the run folder)')
        return
    }
    $hidden = @(Get-ChildItem -LiteralPath $RunDir -Recurse -Force -ErrorAction SilentlyContinue |
        Where-Object {
            $_.Name.StartsWith('.', [StringComparison]::Ordinal) -or $_.Name -like '*.tmp.*' -or
            ($_.Attributes -band [IO.FileAttributes]::ReparsePoint)
        } |
        Sort-Object { $_.FullName.Length } -Descending)
    foreach ($entry in $hidden) {
        if (Test-Path -LiteralPath $entry.FullName) {
            Remove-Item -LiteralPath $entry.FullName -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
    $dirs = @(Get-ChildItem -LiteralPath $RunDir -Recurse -Force -Directory -ErrorAction SilentlyContinue |
        Sort-Object { $_.FullName.Length } -Descending)
    foreach ($dir in $dirs) {
        if ((Test-Path -LiteralPath $dir.FullName) -and -not (Get-ChildItem -LiteralPath $dir.FullName -Force -ErrorAction SilentlyContinue | Select-Object -First 1)) {
            Remove-Item -LiteralPath $dir.FullName -Force -ErrorAction SilentlyContinue
        }
    }
    $relRun = $RunDir.Substring($nsFull.Length).TrimStart([char]'\', [char]'/').Replace('\', '/')
    if ((Test-Path -LiteralPath $RunDir) -and -not (Get-ChildItem -LiteralPath $RunDir -Force -ErrorAction SilentlyContinue | Select-Object -First 1)) {
        Remove-Item -LiteralPath $RunDir -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $RunDir) {
        $kept.Add($relRun + ' (could not be removed from live storage)')
    }
    else {
        Write-Output ("archive-receipts: filed the run folder " + $relRun)
    }
}

# The run's overview is written before anything moves, so a copy filed with a finished run still
# names its items, their receipts and its start.
if ($rotate) {
    try { Write-NSRunPage $ns } catch { }
}

# The receipts of items nobody finished. They stay live and are not filed, exactly as the box stays
# in the punch list, so the next shift extends the same file; they are filed once their item is
# ticked.
$openNames = @(Get-NSOpenReceiptNames $workspace)
if (Test-Path -LiteralPath $src -PathType Container) {
    # The index is a view of a set of receipts, so each side of the move gets its own, written
    # below from what is actually there. The live one is never filed as a record of its own.
    $files = @(Get-ChildItem -LiteralPath $src -File -Force -ErrorAction SilentlyContinue |
        Where-Object {
            -not $_.Name.StartsWith('.') -and
            -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -and
            $_.Name -cne 'README.md'
        })
    foreach ($file in (Sort-NSOrdinal @($files | ForEach-Object { $_.Name }))) {
        # An open item's receipt stays live only, until its item is ticked.
        if ($openNames -ccontains $file) { continue }
        $receiptPath = Join-Path $src $file
        if (-not (Copy-NSArchiveRecord $receiptPath $dest 'closed')) { continue }
        $stem = $file -creplace '\.md$', ''
        # The folder named after the receipt, then every other folder beside it that a relative
        # link points into. Read the filed copy: the live receipt may already have been retired.
        $seenFolders = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
        Copy-NSLinkedEvidence $stem $receiptPath $seenFolders
        $archivedReceipt = Join-Path $dest $file
        $receiptText = ''
        if (Test-Path -LiteralPath $archivedReceipt -PathType Leaf) {
            $receiptText = [IO.File]::ReadAllText($archivedReceipt)
        }
        foreach ($linked in @(Get-NSReceiptEvidenceFolders $receiptText)) {
            Copy-NSLinkedEvidence $linked $receiptPath $seenFolders
        }
    }
}

# Once the shift has ended, its own records follow it: the usage readings, the policy when no
# clock-out filed it, and the shift log.
if ($rotate) {
    $usageDir = Get-NSLayoutPath $ns 'usage'
    if ((Test-Path -LiteralPath $usageDir -PathType Container) -and -not (Test-NSReparsePoint $usageDir)) {
        Copy-NSArchiveFolder $usageDir (Join-NSArchiveRel $group (Get-NSArchiveRel 'usage')) (Split-Path -Leaf $usageDir)
    }
    $policyFile = Get-NSLayoutPath $ns 'shift-policy'
    if ((Test-Path -LiteralPath $policyFile -PathType Leaf) -and -not (Test-NSReparsePoint $policyFile) -and
        -not [string]::IsNullOrEmpty($policyId) -and $policyId -ceq $shiftId) {
        $policyRel = Get-NSArchiveRel 'shift-policy'
        $policyDir = $group
        if ($policyRel.Contains('/')) { $policyDir = Join-NSArchiveRel $group $policyRel.Substring(0, $policyRel.LastIndexOf('/')) }
        if (Copy-NSArchiveRecord $policyFile $policyDir 'own') {
            $filedLines.Add('archive-receipts: filed the shift policy as ' + (Join-NSArchiveRel $group $policyRel))
        }
    }
    try {
        $journal = Save-NSArchiveJournal $workspace $group
        if (-not [string]::IsNullOrEmpty($journal)) { $filedLines.Add('archive-receipts: filed the shift log as ' + $journal) }
    }
    catch {
        $kept.Add((Split-Path -Leaf (Get-NSLayoutPath $ns 'shift-log')) + ' (the shift log could not be filed)')
    }
}

# A usage-<id>/ folder is a closed shift's readings, set aside by the Start preflight. It goes to the
# folder that shift claimed, at the path the readings have live, or into this shift's folder under
# its own name when no folder is that shift's or its readings are already there.
$usagePrefix = Get-NSLayoutPath $ns 'usage-shift' ''
$usageParent = Split-Path -Parent $usagePrefix
$usageLead = Split-Path -Leaf $usagePrefix
if ((Test-Path -LiteralPath $usageParent -PathType Container) -and -not (Test-NSReparsePoint $usageParent)) {
    $usageFolders = @(Get-ChildItem -LiteralPath $usageParent -Directory -Force -ErrorAction SilentlyContinue |
        Where-Object {
            $_.Name.StartsWith($usageLead, [StringComparison]::Ordinal) -and $_.Name.Length -gt $usageLead.Length -and
            -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint)
        })
    foreach ($name in (Sort-NSOrdinal @($usageFolders | ForEach-Object { $_.Name }))) {
        $instance = $name.Substring($usageLead.Length)
        $ownerDir = Get-NSArchiveFolderOf $workspace $instance
        $usageRel = Get-NSArchiveRel 'usage'
        if (-not [string]::IsNullOrEmpty($ownerDir) -and -not (Test-Path -LiteralPath (Join-NSArchiveRel $ownerDir $usageRel))) {
            $to = Join-NSArchiveRel $ownerDir $usageRel
        }
        else {
            $to = Join-NSArchiveRel $group (Get-NSArchiveRel 'usage-shift' $instance)
        }
        Copy-NSArchiveFolder (Join-Path $usageParent $name) $to $name
    }
}

# A leftover shift-report.md (not yet migrated into receipts/) still travels.
$report = Join-NSPath $ns (Get-NSLayoutRelativePathAt 0 'previous-report')
if ((Test-Path -LiteralPath $report -PathType Leaf) -and -not (Test-NSReparsePoint $report)) {
    $null = Copy-NSArchiveRecord $report $group 'closed'
}

# The parking lot, the snag log and the plan record: their handled entries are filed, their open
# entries stay live.
# They are written with their links already repointed, so the link pass below leaves them alone.
$label = Get-NSArchiveReviewLabel (Split-Path -Leaf $group) $shiftId ([string](Get-NSPolicyGroupSetting $workspace 'archive.layout')['value'])
$repointed = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
$null = $repointed.Add((Get-NSArchiveRel 'punch-list'))
foreach ($key in @('snag-log', 'parking-lot', 'plan-record')) {
    $null = $repointed.Add((Get-NSArchiveRel $key))
    try {
        $null = Save-NSArchiveReviewSource $workspace $key $group $label
    }
    catch {
        Write-NSArchiveReceiptsError 'archive-receipts: could not file snag, parking or plan records'
        exit 2
    }
}
try {
    Add-NSArchiveBrokenPointers $workspace
}
catch {
    Write-NSArchiveReceiptsError 'archive-receipts: could not check the filed pointers'
    exit 2
}

# Carry runs after the handled entries are filed and before a finished run is decided, so the
# open records leave the run and the list no longer counts the items that went to a plan.
# A no (no flag, and no clock-out marker) files them as it always has.
$pendingOn = $false
try {
    $pendingPath = Get-NSLayoutPath $ns 'pending-filing'
    if ((Test-Path -LiteralPath $pendingPath -PathType Leaf) -and -not (Test-NSReparsePoint $pendingPath)) {
        $pendingOn = $true
    }
}
catch { $pendingOn = $false }
if ($rotate -and ($CarryForward -or $pendingOn) -and (Test-NSLayoutPerRun $ns 'punch-list') -and
    -not [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN)) {
    $punchForCarry = ''
    try { $punchForCarry = Get-NSLayoutPath $ns 'punch-list' } catch { $punchForCarry = '' }
    $openCount = 0
    if (-not [string]::IsNullOrEmpty($punchForCarry) -and (Test-Path -LiteralPath $punchForCarry -PathType Leaf) -and
        -not (Test-NSReparsePoint $punchForCarry)) {
        $carryBox = Get-NSBoxCounts $punchForCarry
        if (-not $carryBox.Readable) {
            Write-NSArchiveReceiptsError 'archive-receipts: could not read the punch list'
            exit 2
        }
        $openCount = $carryBox.Open
    }
    if ($openCount -gt 0) {
        $planExe = (Get-Process -Id $PID).Path
        $planNew = Join-Path $PSScriptRoot 'plan-new.ps1'
        $savedPlan = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        $planLines = @()
        $planRc = 1
        try {
            $planLines = @(& $planExe -NoProfile -NonInteractive -File $planNew -Project $workspace -FromRun $env:NIGHTSHIFT_RUN 2>&1)
            if ($null -ne $LASTEXITCODE) { $planRc = $LASTEXITCODE }
        }
        finally { $ErrorActionPreference = $savedPlan }
        if ($planRc -ne 0) {
            Write-NSArchiveReceiptsError 'archive-receipts: open items were not carried'
            foreach ($planLine in $planLines) {
                if ($null -ne $planLine -and ([string]$planLine).Length -gt 0) {
                    Write-NSArchiveReceiptsError ([string]$planLine)
                }
            }
            exit 2
        }
        $carried = ''
        foreach ($planLine in $planLines) {
            if ($null -ne $planLine -and ([string]$planLine).Length -gt 0) { $carried = [string]$planLine }
        }
        $filedLines.Add('archive-receipts: carried open items: ' + $carried)
    }
    try {
        Move-NSOpenDecisions $ns
        Move-NSOpenSnagEntries $ns
    }
    catch {
        Write-NSArchiveReceiptsError ('archive-receipts: open records were not carried: ' + $_.Exception.Message)
        exit 2
    }
}

# A finished run has ended, and its list has no open item and no stopped item. An absent list has
# no open work. The decision is taken before the punch list is filed, because a finished list is removed.
$finishRun = $false
$runDir = ''
$punchLive = ''
$script:runFolderBlocked = $false
if ($rotate -and (Test-NSLayoutPerRun $ns 'punch-list') -and -not [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN)) {
    $runRel = Get-NSLayoutRunDir $ns $env:NIGHTSHIFT_RUN
    if ($runRel.Length -eq 0) { $runRel = 'runs/' + $env:NIGHTSHIFT_RUN }
    $runDir = Join-NSPath $ns ($runRel.Replace('/', [IO.Path]::DirectorySeparatorChar))
    if ((Test-Path -LiteralPath $runDir -PathType Container) -and -not (Test-NSReparsePoint $runDir)) {
        $punchLive = Get-NSLayoutPath $ns 'punch-list'
        if (-not (Test-Path -LiteralPath $punchLive -PathType Leaf)) {
            $finishRun = $true
        }
        else {
            $box = Get-NSBoxCounts $punchLive
            if ($box.Readable -and $box.Open -eq 0 -and $box.Stopped -eq 0) { $finishRun = $true }
        }
    }
}

# The punch list, once the shift has ended: its contract and ticked items are filed. Open items
# keep the contract live. A finished list is filed whole and removed. While it is armed the list
# is its contract and nothing here touches it.
if ($rotate) {
    $punch = Save-NSArchivePunchList -Workspace $workspace -Folder $group -ShiftId $shiftId -Date $Date
    if ($punch.Status -eq 0) {
        if ($punch.Path -cne '') { $filedLines.Add('archive-receipts: filed the punch list as ' + $punch.Path) }
    }
    elseif ($punch.Status -eq 3) {
        Write-NSArchiveReceiptsError ('archive-receipts: a different punch list is already filed at ' + (Join-NSArchiveRel $group (Get-NSArchiveRel 'punch-list')) + '; the live list is unchanged')
    }
    else {
        Write-NSArchiveReceiptsError ('archive-receipts: could not file the punch list into ' + $group + ': ' + $punch.Reason)
    }
}
if ($finishRun -and $punchLive -ne '' -and (Test-Path -LiteralPath $punchLive -PathType Leaf)) {
    $finishRun = $false
}

# Get-NSArchiveWorktreeField <record> <key> - one key=value line of a shift-worktree record, or ''.
# A link is not read.
function Get-NSArchiveWorktreeField {
    param([string]$Record, [string]$Key)
    if ((Test-NSReparsePoint $Record) -or -not (Test-Path -LiteralPath $Record -PathType Leaf)) { return '' }
    foreach ($line in [IO.File]::ReadAllLines($Record)) {
        if ($line.StartsWith($Key + '=', [StringComparison]::Ordinal)) {
            return $line.Substring($Key.Length + 1).TrimEnd([char]"`r")
        }
    }
    return ''
}

# Remove-NSArchiveRecordedWorktree <record> <kind> - remove one recorded worktree once its branch
# is in the owner's checkout, and keep the branch. Kind is shift, helper or reviewer, and is only
# how the line names it. An unmerged branch, or a worktree with changes that are not committed,
# stays and is named. A folder or branch that is already gone is not an error: the record is
# cleared and the line says it was already removed. A link is never followed. A folder that is not
# a checkout, whose branch is still there, is left alone. Mirrors release_recorded_worktree.
function Remove-NSArchiveRecordedWorktree {
    param([string]$Record, [string]$Kind)
    if ((Test-NSReparsePoint $Record) -or -not (Test-Path -LiteralPath $Record -PathType Leaf)) { return }
    $path = Get-NSArchiveWorktreeField $Record 'path'
    if ($path.Length -eq 0 -or (Test-NSReparsePoint $path)) { return }
    if (-not (Test-Path -LiteralPath $path -PathType Container)) {
        Remove-Item -LiteralPath $Record -Force -ErrorAction SilentlyContinue
        Write-Output "archive-receipts: the $Kind worktree $path was already removed"
        return
    }
    $branch = Get-NSArchiveWorktreeField $Record 'branch'
    $checkout = Get-NSArchiveWorktreeField $Record 'checkout'
    $checkoutOk = ($checkout.Length -gt 0) -and (Test-Path -LiteralPath $checkout -PathType Container)
    if ($branch.Length -gt 0 -and $checkoutOk) {
        $inside = Invoke-NSGitCommand $checkout @('rev-parse', '--is-inside-work-tree')
        $ref = Invoke-NSGitCommand $checkout @('show-ref', '--verify', '--quiet', "refs/heads/$branch")
        if ($inside.ExitCode -eq 0 -and $ref.ExitCode -ne 0) {
            Remove-Item -LiteralPath $Record -Force -ErrorAction SilentlyContinue
            Write-Output "archive-receipts: the $Kind worktree $path was already removed"
            return
        }
    }
    if ((Invoke-NSGitCommand $path @('rev-parse', '--show-toplevel')).ExitCode -ne 0) { return }
    if ($checkoutOk -and (Invoke-NSGitCommand $checkout @('merge-base', '--is-ancestor', $branch, 'HEAD')).ExitCode -eq 0) {
        if ((Invoke-NSGitCommand $checkout @('worktree', 'remove', $path)).ExitCode -eq 0) {
            Remove-Item -LiteralPath $Record -Force -ErrorAction SilentlyContinue
            Write-Output "archive-receipts: removed the $Kind worktree $path; branch $branch is merged and kept"
        }
        else {
            Write-NSArchiveReceiptsError "archive-receipts: kept the $Kind worktree ${path}: it holds changes or files that are not committed"
        }
    }
    else {
        Write-NSArchiveReceiptsError "archive-receipts: kept the $Kind worktree ${path}: branch $branch is not merged into $checkout"
    }
}

# Remove-NSArchiveHelperWorktrees <run-dir> - each helper folder of a finished run, after it has
# been brought into the run. A reviewer is named as one. A folder with no worktree record is
# skipped. Mirrors release_helper_worktrees.
function Remove-NSArchiveHelperWorktrees {
    param([string]$RunDirectory)
    $helpers = Join-Path $RunDirectory 'helpers'
    if ((Test-NSReparsePoint $helpers) -or -not (Test-Path -LiteralPath $helpers -PathType Container)) { return }
    $names = @(Get-ChildItem -LiteralPath $helpers -Force -ErrorAction SilentlyContinue |
            Where-Object { $_.PSIsContainer -and -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) } |
            ForEach-Object { $_.Name })
    foreach ($name in (Sort-NSOrdinal $names)) {
        $kind = if ($name.StartsWith('review-', [StringComparison]::Ordinal)) { 'reviewer' } else { 'helper' }
        $record = Join-Path (Join-Path (Join-Path $helpers $name) 'run') 'shift-worktree'
        Remove-NSArchiveRecordedWorktree $record $kind
    }
}

# A shift that ran in its own worktree leaves the folder once its branch is in the owner's checkout.
# The branch itself is never deleted, and a worktree whose branch is not merged stays and is named.
# A folder or branch already gone is not an error. This runs before a finished run's folder is
# removed, so the record is still there to read. A record left by an earlier shift is never followed.
if ($rotate) {
    $wtShift = Get-NSShiftWorktreeField $workspace 'shift'
    if ($wtShift.Length -gt 0) {
        $wtCurrent = ''
        $wtState = Get-NSShiftPolicyState $workspace
        if ([string]$wtState['state'] -ceq 'valid') {
            $wtCurrent = [string](Get-NSRecordText $wtState['policy'] 'shiftId')
        }
        $wtEnded = Get-NSEndedField $workspace 'shiftId'
        if ($wtShift -ceq $wtCurrent -or $wtShift -ceq $wtEnded -or (Test-NSShiftWorktreeContinued $workspace)) {
            Remove-NSArchiveRecordedWorktree (Get-NSLayoutPath $ns 'shift-worktree') 'shift'
        }
    }
}

# What is left in a finished run moves to the same place under the archive folder. Lease and lock
# files are dropped. The snag log and the parking lot then give up every remaining entry, and the
# empty folder is removed. Nothing here runs for a run that still has an open item.
if ($finishRun) {
    # A helper started before its folder moved inside the shift still sits beside it. Bring it in
    # first, so the copy below files the shift and its helpers as one folder.
    try { Move-NSLayoutHelperFolders $ns $env:NIGHTSHIFT_RUN }
    catch {
        Write-NSArchiveReceiptsError ('archive-receipts: could not move helpers into ' + $env:NIGHTSHIFT_RUN)
        exit 2
    }
    # Helpers sit inside the run now, including one that was still beside it. Each worktree is
    # removed the same way the shift's was, and the record is still here to read.
    Remove-NSArchiveHelperWorktrees $runDir
    Copy-NSFinishedRunFiles $runDir
    foreach ($key in @('snag-log', 'parking-lot')) {
        try {
            $null = Save-NSArchiveReviewSource $workspace $key $group $label -AllEntries
        }
        catch {
            Write-NSArchiveReceiptsError 'archive-receipts: could not file snag, parking or plan records'
            exit 2
        }
    }
    Remove-NSFinishedRun $runDir
}

# The archive gets the index of what landed in it, written before the link pass so a receipt that
# links to its index has one to link to.
if (Test-Path -LiteralPath $dest -PathType Container) {
    Write-NSArchiveReceiptsIndex -Directory $dest -Date (Get-NSReceiptsShiftDate $workspace) -OpenNames $openNames
}

# Every page filed by this run keeps working from where it now sits. A record filed beside it is
# reached exactly as written; one that stayed live is further away and its link says so. A page
# filed on an earlier run was repointed then and is left alone. The shift log is raw evidence and
# stays as written.
$archivedPaths = New-Object Collections.Generic.List[string]
$groupFull = (Get-Item -LiteralPath $group -Force).FullName.TrimEnd([char]'/', [char]'\')
foreach ($file in @(Get-ChildItem -LiteralPath $group -File -Recurse -Force -ErrorAction SilentlyContinue)) {
    if ($file.Name.StartsWith('.', [StringComparison]::Ordinal)) { continue }
    if ($file.Name.EndsWith('.original.md', [StringComparison]::Ordinal)) { continue }
    $archivedPaths.Add($file.FullName.Substring($groupFull.Length).TrimStart([char]'/', [char]'\').Replace('\', '/'))
}
$journalRel = Get-NSArchiveRel 'shift-log'
foreach ($rel in (Sort-NSOrdinal $archivedPaths.ToArray())) {
    if (-not $rel.EndsWith('.md', [StringComparison]::Ordinal)) { continue }
    if ($rel -ceq $journalRel) { continue }
    # The index is written into the folder it describes: its links are already siblings there.
    if ($rel -ceq ($receiptsRel + '/README.md')) { continue }
    if ($preFiled.Contains($rel) -or $repointed.Contains($rel)) { continue }
    $page = Join-NSArchiveRel $group $rel
    if (Test-NSReparsePoint $page) { continue }
    $source = [IO.File]::ReadAllText($page, $utf8)
    $relocated = Get-NSArchiveRelocated $source $page $group $ns
    if ($relocated -ceq $source) { continue }
    [IO.File]::WriteAllText($page, $relocated, $utf8)
}

# The live folder lists the work still in hand - losing its index when there is nothing left
# to list.
Write-NSReceiptsIndex -Workspace $workspace -Remaining
try { Update-NSDecisionPages $ns }
catch { Write-NSArchiveReceiptsError ('archive-receipts: the decisions pages were not rebuilt: ' + $_.Exception.Message) }

$unmatched = @($Retire | Where-Object { -not $filed.Contains($_) })
if ($unmatched.Count -gt 0) {
    Write-NSArchiveReceiptsError 'archive-receipts: refused to retire - this run filed no such record:'
    foreach ($name in $unmatched) { Write-NSArchiveReceiptsError ('  ' + $name) }
}

if ($kept.Count -gt 0) {
    Write-NSArchiveReceiptsError 'archive-receipts: kept in live storage:'
    foreach ($line in $kept) { Write-NSArchiveReceiptsError $line }
}

if ($script:copied -ne 0 -or $script:removed -ne 0 -or $filedLines.Count -gt 0) {
    Write-Output $group
    if ($script:removed -gt 0) {
        Write-NSArchiveReceiptsError ("archive-receipts: retired {0} closed record(s) from live storage" -f $script:removed)
    }
}
foreach ($line in $filedLines) { Write-Output $line }
exit 0
