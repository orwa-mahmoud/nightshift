# Nightshift.09.ps1 - the header of a record file, and the prose after it.
# Mirrors lib/records.sh. A header is a first line ---, then key: value lines, then a line ---.
# The value is everything after the first colon and space. A line key: has an empty value.
# A file that does not open and close that way has no header. The first field of a key is the
# one that is read and written. Other lines stay byte for byte, including a Windows line ending.
# A parked decision is one file under the run's inbox/decisions folder. Its name is the title's
# slug and a new id. The text before the first middle dot is the title; the rest is the body,
# including any Default or Rollback line. A title that is already parked and still open is left
# as it is.

# One character per file byte, so a line can be put back without changing its bytes.
$script:NSRecordLatin1 = [Text.Encoding]::GetEncoding(28591)

function New-NSRecordHeaderSlice {
    param([byte[]]$Bytes, [int]$Start, [int]$Length)
    $text = ''
    if ($Length -gt 0) { $text = $script:NSRecordLatin1.GetString($Bytes, $Start, $Length) }
    return [pscustomobject]@{ Text = $text }
}

# Split on line feeds. A carriage return stays on its line. Ended is true when the last byte is
# a line feed, so joining the lines puts that byte back.
function Split-NSRecordHeaderBytes {
    param([byte[]]$Bytes)
    if ($null -eq $Bytes) { $Bytes = New-Object byte[] 0 }
    $lines = New-Object System.Collections.Generic.List[object]
    $start = 0
    for ($i = 0; $i -lt $Bytes.Length; $i++) {
        if ($Bytes[$i] -eq 10) {
            [void]$lines.Add((New-NSRecordHeaderSlice $Bytes $start ($i - $start)))
            $start = $i + 1
        }
    }
    $ended = $false
    if ($Bytes.Length -gt 0 -and $Bytes[$Bytes.Length - 1] -eq 10) {
        $ended = $true
    }
    elseif ($Bytes.Length -gt 0) {
        [void]$lines.Add((New-NSRecordHeaderSlice $Bytes $start ($Bytes.Length - $start)))
    }
    return [pscustomobject]@{ Lines = $lines; Ended = $ended }
}

function Join-NSRecordHeaderLines {
    param($Lines, [bool]$Ended)
    $stream = New-Object System.IO.MemoryStream
    $out = $null
    try {
        for ($i = 0; $i -lt $Lines.Count; $i++) {
            if ($i -gt 0) { [void]$stream.WriteByte(10) }
            $text = [string]$Lines[$i].Text
            if ($text.Length -gt 0) {
                $chunk = $script:NSRecordLatin1.GetBytes($text)
                [void]$stream.Write($chunk, 0, $chunk.Length)
            }
        }
        if ($Ended) { [void]$stream.WriteByte(10) }
        $out = $stream.ToArray()
    }
    finally {
        $stream.Dispose()
    }
    return ,$out
}

function Get-NSRecordHeaderBare {
    param($Line)
    $text = ''
    if ($null -ne $Line -and $null -ne $Line.Text) { $text = [string]$Line.Text }
    if ($text.Length -gt 0 -and $text[$text.Length - 1] -eq [char]13) {
        return $text.Substring(0, $text.Length - 1)
    }
    return $text
}

function Test-NSRecordHeaderFence {
    param($Line)
    return ((Get-NSRecordHeaderBare $Line) -ceq '---')
}

function Test-NSRecordHeaderCarriage {
    param($Line)
    if ($null -eq $Line -or $null -eq $Line.Text) { return $false }
    $text = [string]$Line.Text
    return ($text.Length -gt 0 -and $text[$text.Length - 1] -eq [char]13)
}

# A field line is key: or key: value. The value is everything after the colon and the space.
function Get-NSRecordHeaderLineField {
    param($Line)
    $text = Get-NSRecordHeaderBare $Line
    $colon = $text.IndexOf([char]58)
    if ($colon -lt 1) { return $null }
    $rest = $text.Substring($colon + 1)
    if ($rest.Length -gt 0 -and $rest[0] -ne [char]32) { return $null }
    $key = $script:NSUtf8NoBom.GetString($script:NSRecordLatin1.GetBytes($text.Substring(0, $colon)))
    $value = ''
    if ($rest.Length -gt 1) {
        $value = $script:NSUtf8NoBom.GetString($script:NSRecordLatin1.GetBytes($rest.Substring(1)))
    }
    return [pscustomobject]@{ Key = $key; Value = $value }
}

function New-NSRecordHeaderFieldLine {
    param([string]$Key, [AllowEmptyString()][string]$Value, [bool]$Cr)
    if ([string]::IsNullOrEmpty($Value)) { $built = $Key + ':' }
    else { $built = $Key + ': ' + $Value }
    $text = $script:NSRecordLatin1.GetString($script:NSUtf8NoBom.GetBytes($built))
    if ($Cr) { $text = $text + [char]13 }
    return [pscustomobject]@{ Text = $text }
}

function Read-NSRecordHeaderMap {
    param([string]$Path)
    $raw = [IO.File]::ReadAllBytes($Path)
    $split = Split-NSRecordHeaderBytes $raw
    $close = -1
    if ($split.Lines.Count -gt 0 -and (Test-NSRecordHeaderFence $split.Lines[0])) {
        for ($i = 1; $i -lt $split.Lines.Count; $i++) {
            if (Test-NSRecordHeaderFence $split.Lines[$i]) { $close = $i; break }
        }
    }
    return [pscustomobject]@{ Lines = $split.Lines; Ended = [bool]$split.Ended; Close = $close }
}

function Find-NSRecordHeaderField {
    param($Map, [string]$Key)
    if ($Map.Close -lt 1) { return -1 }
    for ($i = 1; $i -lt $Map.Close; $i++) {
        $field = Get-NSRecordHeaderLineField $Map.Lines[$i]
        if ($null -ne $field -and $field.Key -ceq $Key) { return $i }
    }
    return -1
}

function Test-NSRecordPlainFile {
    param([string]$Path)
    if (Test-NSReparsePoint $Path) { return $false }
    return [bool](Test-Path -LiteralPath $Path -PathType Leaf)
}

function Write-NSRecordHeaderBytes {
    param([string]$Path, [byte[]]$Bytes)
    $tmp = $Path + '.tmp.' + $PID
    try {
        [IO.File]::WriteAllBytes($tmp, $Bytes)
        [IO.File]::Replace($tmp, $Path, [NullString]::Value)
    }
    catch {
        if (Test-Path -LiteralPath $tmp) {
            Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        }
        throw
    }
}

# Get-NSRecordHeaderField <file> <key> - one header value, or ''. Mirrors ns_record_header_get.
function Get-NSRecordHeaderField {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Key)
    if (-not (Test-NSRecordPlainFile $Path)) { return '' }
    $map = Read-NSRecordHeaderMap $Path
    if ($map.Close -lt 1) { return '' }
    $found = Find-NSRecordHeaderField $map $Key
    if ($found -lt 0) { return '' }
    $field = Get-NSRecordHeaderLineField $map.Lines[$found]
    if ($null -eq $field) { return '' }
    return [string]$field.Value
}

# Get-NSRecordHeaderBody <file> - the text after the header, or '' when the file has none.
# Mirrors ns_record_header_body.
function Get-NSRecordHeaderBody {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not (Test-NSRecordPlainFile $Path)) { return '' }
    $map = Read-NSRecordHeaderMap $Path
    if ($map.Close -lt 1) { return '' }
    $body = New-Object System.Collections.Generic.List[object]
    for ($i = $map.Close + 1; $i -lt $map.Lines.Count; $i++) {
        [void]$body.Add($map.Lines[$i])
    }
    if ($body.Count -eq 0) { return '' }
    $bytes = Join-NSRecordHeaderLines $body ([bool]$map.Ended)
    return $script:NSUtf8NoBom.GetString($bytes)
}

# Set-NSRecordHeaderField <file> <key> <value> - replace one header field, or add it before the
# closing fence. The new bytes are written beside the file and then moved into place.
# Mirrors ns_record_header_set.
function Set-NSRecordHeaderField {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Key,
        [AllowEmptyString()][string]$Value = ''
    )
    if ($null -eq $Value) { $Value = '' }
    if (Test-NSReparsePoint $Path) { throw "the record is a link: $Path" }
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "the record is not a file: $Path" }
    if ([string]::IsNullOrEmpty($Key) -or $Key.IndexOf(':') -ge 0 -or $Key.IndexOf("`n") -ge 0 -or $Key.IndexOf("`r") -ge 0) {
        throw "a record key is one line and contains no colon: $Path"
    }
    if ($Value.IndexOf("`n") -ge 0 -or $Value.IndexOf("`r") -ge 0) {
        throw "a record value is one line: $Path"
    }
    $map = Read-NSRecordHeaderMap $Path
    if ($map.Close -lt 1) { throw "the record has no header: $Path" }
    $found = Find-NSRecordHeaderField $map $Key
    if ($found -ge 0) {
        $cr = Test-NSRecordHeaderCarriage $map.Lines[$found]
        $map.Lines[$found] = New-NSRecordHeaderFieldLine $Key $Value $cr
    }
    else {
        $cr = Test-NSRecordHeaderCarriage $map.Lines[$map.Close]
        if (-not $cr) { $cr = Test-NSRecordHeaderCarriage $map.Lines[0] }
        $map.Lines.Insert($map.Close, (New-NSRecordHeaderFieldLine $Key $Value $cr))
    }
    $next = Join-NSRecordHeaderLines $map.Lines ([bool]$map.Ended)
    if ($null -eq $next -or $next.Length -eq 0) { throw "the record was not written: $Path" }
    Write-NSRecordHeaderBytes $Path $next
}

# Space, U+00B7, space: the separator between the parts of a parking-lot bullet.
$script:NSDecisionSep = ' ' + $script:NSDot + ' '

function Format-NSDecisionField {
    param([string]$Key, [AllowEmptyString()][string]$Value)
    if ([string]::IsNullOrEmpty($Value)) { return ($Key + ":`n") }
    return ($Key + ': ' + $Value + "`n")
}

function Test-NSDecisionMarkerLine {
    param([AllowEmptyString()][string]$Line)
    return [bool]($Line -cmatch '^ *(- )?(\*\*)?(Default|Rollback):')
}

# Get-NSDecisionRunName <ns> - the run folder the decision file is written in.
function Get-NSDecisionRunName {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $run = Get-NSLayoutRun $NightshiftDir
    if ([string]::IsNullOrEmpty($run)) { return '' }
    $parent = Get-NSLayoutHelperField $NightshiftDir $run 'parent'
    if (Test-NSRunName $parent) { return $parent }
    return $run
}

# Get-NSDecisionItemId <ns> - the item the decision belongs to: a helper's item, or the id of the
# item being worked. '' when the shift has no item to name.
function Get-NSDecisionItemId {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if ((Split-Path -Leaf $NightshiftDir) -cne '.nightshift') { return '' }
    $project = Split-Path -Parent $NightshiftDir
    $run = [string]$env:NIGHTSHIFT_RUN
    if ($run.Length -gt 0) {
        $mine = Get-NSLayoutHelperField $NightshiftDir $run 'item'
        if ($mine.Length -gt 0) { return $mine }
    }
    $label = Get-NSActiveItem $project
    if ([string]::IsNullOrEmpty($label)) { return '' }
    $punch = Get-NSLayoutPath $NightshiftDir 'punch-list'
    if ((Test-NSReparsePoint $punch) -or -not (Test-Path -LiteralPath $punch -PathType Leaf)) { return '' }
    return [string](Get-NSItemIdFor $punch $label)
}

# Get-NSDecisionParts <bullet> - the title, status, name, remaining prose and Default or Rollback
# lines. A line break and the indentation after it read as one space. status is open when the
# bullet carries no disposition. The last disposition is the one that counts.
function Get-NSDecisionParts {
    param([AllowEmptyString()][string]$Bullet)
    $prose = New-Object Collections.Generic.List[string]
    $markers = New-Object Collections.Generic.List[string]
    foreach ($raw in @([regex]::Split([string]$Bullet, '\n'))) {
        $line = $raw.TrimEnd([char]13)
        if (Test-NSDecisionMarkerLine $line) { $markers.Add($line) }
        else { $prose.Add($line) }
    }
    $joined = ''
    if ($prose.Count -gt 0) {
        $joined = [regex]::Replace(([string]::Join("`n", $prose.ToArray())), '[ \t]*\r?\n[ \t]*', ' ')
    }
    if ($joined.StartsWith('- ', [StringComparison]::Ordinal)) { $joined = $joined.Substring(2) }
    $joined = $joined.Trim()
    $cut = $joined.IndexOf($script:NSDecisionSep, [StringComparison]::Ordinal)
    $title = $joined
    $rest = ''
    if ($cut -ge 0) {
        $title = $joined.Substring(0, $cut).Trim()
        $rest = $joined.Substring($cut + $script:NSDecisionSep.Length).Trim()
    }
    $names = $script:NSReviewDispositions -split '\|'
    $map = @{
        'rejected-because' = 'rejected'
        'accepted-tradeoff' = 'approved'
        'answered' = 'approved'
        'ignored' = 'ignored'
        'fixed' = 'approved'
    }
    $best = -1
    $which = ''
    foreach ($name in $names) {
        $needle = $script:NSDecisionSep + $name
        $from = 0
        while ($from -lt $joined.Length) {
            $found = $joined.IndexOf($needle, $from, [StringComparison]::OrdinalIgnoreCase)
            if ($found -lt 0) { break }
            if ($found -gt $best) { $best = $found; $which = $name }
            $from = $found + 1
        }
    }
    $status = 'open'
    $by = ''
    if ($which.Length -gt 0) { $status = [string]$map[$which] }
    if ($which -ceq 'answered' -and $best -ge 0) {
        $after = $joined.Substring($best + $script:NSDecisionSep.Length + $which.Length)
        if ($after.StartsWith(' by ', [StringComparison]::OrdinalIgnoreCase)) {
            $name = $after.Substring(4)
            $colon = $name.IndexOf(':')
            if ($colon -gt 0) { $name = $name.Substring(0, $colon) }
            $by = $name.Trim()
        }
    }
    return [pscustomobject]@{
        Title = $title
        Status = $status
        By = $by
        Rest = $rest
        Markers = $markers.ToArray()
    }
}

function Get-NSDecisionTitleOf {
    param([string]$Path)
    $body = Get-NSRecordHeaderBody $Path
    if ([string]::IsNullOrEmpty($body)) { return '' }
    $line = ($body -split "`n", 2)[0].TrimEnd([char]13)
    if ($line.StartsWith('# ', [StringComparison]::Ordinal)) { return $line.Substring(2) }
    return ''
}

# Test-NSWatchNoticeTitle <title> - true when the title is a watchman revival or a stop at a usage
# limit. Those notes are information. A different note stays a decision.
function Test-NSWatchNoticeTitle {
    param([AllowEmptyString()][string]$Title)
    if ([string]::IsNullOrEmpty($Title) -or -not $Title.StartsWith('[notice]', [StringComparison]::Ordinal)) {
        return $false
    }
    return ($Title.Contains('revived') -or $Title.Contains('usage limit'))
}

# Test-NSRecordNotice <file> - true for a notice, including one an older shift wrote as an open decision.
function Test-NSRecordNotice {
    param([Parameter(Mandatory = $true)][string]$Path)
    if ((Get-NSRecordHeaderField $Path 'kind') -ceq 'notice') { return $true }
    return (Test-NSWatchNoticeTitle (Get-NSDecisionTitleOf $Path))
}

# Get-NSDecisionFileId <file> - the id at the end of the file name, when it is one. The header's id,
# on a file that still has one, is preferred by the caller.
function Get-NSDecisionFileId {
    param([Parameter(Mandatory = $true)][string]$Path)
    $base = [IO.Path]::GetFileNameWithoutExtension($Path)
    $cut = $base.LastIndexOf('-')
    if ($cut -ge 0) { $base = $base.Substring($cut + 1) }
    if ($base -cmatch '^[a-z][a-z0-9]{3}$') { return $base }
    return ''
}

# Get-NSDecisionRecordId <file> - the id ns decide matches. The header, when an older file still
# carries one, else the id at the end of the file name. '' for a notice.
function Get-NSDecisionRecordId {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (Test-NSRecordNotice $Path) { return '' }
    $header = [string](Get-NSRecordHeaderField $Path 'id')
    if ($header.Length -gt 0) { return $header }
    return (Get-NSDecisionFileId $Path)
}

# Get-NSDecisionItemLabel <ns> - the item as a person reads it: "Item 11", an em dash, then the title. The title's own
# words when it has no number to split off. '' when the shift has no item to name.
function Get-NSDecisionItemLabel {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $id = [string](Get-NSDecisionItemId $NightshiftDir)
    if ($id.Length -eq 0) { return '' }
    $punch = ''
    try { $punch = Get-NSLayoutPath $NightshiftDir 'punch-list' } catch { return '' }
    if ([string]::IsNullOrEmpty($punch) -or (Test-NSReparsePoint $punch) -or -not (Test-Path -LiteralPath $punch -PathType Leaf)) {
        return ''
    }
    $label = ''
    foreach ($row in @(Get-NSItemRows $punch)) {
        if ([string]$row.Id -ceq $id) { $label = [string]$row.Label; break }
    }
    if ($label.Length -eq 0) { return '' }
    $nn = [string](Get-NSReceiptNn $label)
    $title = [string](Get-NSReceiptTitle $label)
    if ($title.Length -eq 0) { $title = $label }
    if ($nn.Length -gt 0 -and $title -cne $label) {
        return ('Item ' + $nn + ' ' + [char]0x2014 + ' ' + $title)
    }
    return $label
}

# Find-NSDecisionFiles <dir> <title> - every open decision file with that title. Mirrors _ns_decision_titled.
function Find-NSDecisionFiles {
    param([string]$Dir, [string]$Title)
    $found = New-Object Collections.Generic.List[string]
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File -ErrorAction SilentlyContinue | Sort-Object Name)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ((Get-NSRecordHeaderField $file.FullName 'status') -cne 'open') { continue }
        if ((Get-NSDecisionTitleOf $file.FullName) -ceq $Title) { $found.Add($file.FullName) }
    }
    return ,$found.ToArray()
}

# Get-NSDecisionProse <file> - a decision file's text below its title, markers left out, as one
# line. Mirrors _ns_decision_prose.
function Get-NSDecisionProse {
    param([string]$Path)
    $body = [string](Get-NSRecordHeaderBody $Path)
    $lines = New-Object Collections.Generic.List[string]
    $first = $true
    foreach ($raw in @($body -split "`n")) {
        if ($first) { $first = $false; continue }
        if (Test-NSDecisionMarkerLine $raw) { continue }
        $line = $raw.TrimEnd([char]13).Trim()
        if ($line.Length -gt 0) { $lines.Add($line) }
    }
    return [string]::Join(' ', $lines.ToArray())
}

function Get-NSDecisionTaken {
    param([string]$Dir)
    $taken = New-Object Collections.Generic.List[string]
    if ((Test-NSReparsePoint $Dir) -or -not (Test-Path -LiteralPath $Dir -PathType Container)) { return ,$taken.ToArray() }
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $id = [string](Get-NSRecordHeaderField $file.FullName 'id')
        if ($id.Length -eq 0) { $id = Get-NSDecisionFileId $file.FullName }
        if ($id.Length -gt 0) { $taken.Add($id) }
    }
    return ,$taken.ToArray()
}

function Get-NSDecisionRuleLine {
    param([AllowEmptyCollection()][string[]]$Lines)
    for ($i = 0; $i -lt $Lines.Length; $i++) {
        $text = [regex]::Replace([string]$Lines[$i], '[\x00-\x1f\x7f]', ' ').TrimEnd(' ')
        if ($text -cmatch '^--- *$') { return ($i + 1) }
    }
    return 0
}

# Get-NSDecisionLotEntries <parking-lot> - each bullet below the rule. A paragraph is not one.
# Mirrors the inbox reader.
function Get-NSDecisionLotEntries {
    param([string]$Path)
    $list = New-Object Collections.Generic.List[string]
    if ((Test-NSReparsePoint $Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { return ,$list.ToArray() }
    $lines = @([IO.File]::ReadAllLines($Path, $script:NSUtf8NoBom))
    $rule = Get-NSDecisionRuleLine $lines
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($null -eq $block -or [string]$block.Kind -cne 'entry') { continue }
        if ($rule -gt 0 -and [int]$block.Line -le $rule) { continue }
        $list.Add([string]($block.Lines -join "`n"))
    }
    return ,$list.ToArray()
}

# Save-NSNoticeFile <ns> <dir> <title> <rest> <markers> - one notice file. The caller holds the lock
# and has already checked the directory. No status, by or answered: a notice asks nothing.
function Save-NSNoticeFile {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Dir,
        [Parameter(Mandatory = $true)][string]$Title,
        [AllowEmptyString()][string]$Rest,
        [AllowEmptyCollection()][string[]]$Markers
    )
    if (-not (Test-Path -LiteralPath $Dir -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $Dir -Force
    }
    if ((Test-NSReparsePoint $Dir) -or -not (Test-Path -LiteralPath $Dir -PathType Container)) {
        throw "the decisions folder is not a directory: $Dir"
    }
    $run = Get-NSDecisionRunName $NightshiftDir
    $during = Get-NSDecisionItemLabel $NightshiftDir
    $created = Get-NSLocalNow
    foreach ($piece in @($run, $during, $created)) {
        if ($piece.IndexOf("`n") -ge 0 -or $piece.IndexOf("`r") -ge 0) {
            throw "a decision field is one line: $NightshiftDir"
        }
    }
    $taken = New-Object Collections.Generic.List[string]
    foreach ($known in (Get-NSDecisionTaken $Dir)) { if ($known) { $taken.Add([string]$known) } }
    $dest = ''
    $base = ''
    for ($try = 0; $try -lt 8 -and $dest.Length -eq 0; $try++) {
        $id = New-NSItemId $NightshiftDir $taken.ToArray()
        if ([string]::IsNullOrEmpty($id)) { throw "no fresh id for a decision: $NightshiftDir" }
        $taken.Add($id)
        $slug = Get-NSReceiptSlug $Title
        if ($slug.Length -gt 0) { $base = $slug + '-' + $id + '.md' } else { $base = $id + '.md' }
        if ($base.IndexOf('/') -ge 0 -or $base.IndexOf('\') -ge 0) { throw "a decision name is one path segment: $base" }
        $candidate = Join-Path $Dir $base
        if (-not (Test-Path -LiteralPath $candidate)) { $dest = $candidate }
    }
    if ($dest.Length -eq 0) { throw "a decision file could not be named: $Dir" }
    $text = '---' + "`n" + 'kind: notice' + "`n"
    $text += Format-NSDecisionField 'run' $run
    if ($during.Length -gt 0) { $text += Format-NSDecisionField 'during' $during }
    $text += Format-NSDecisionField 'created' $created
    $text += "---`n# " + $Title + "`n"
    $markerLines = New-Object Collections.Generic.List[string]
    if ($null -ne $Markers) {
        foreach ($marker in @($Markers)) {
            if (-not [string]::IsNullOrEmpty([string]$marker)) { $markerLines.Add([string]$marker) }
        }
    }
    if ($Rest.Length -gt 0 -or $markerLines.Count -gt 0) { $text += "`n" }
    if ($Rest.Length -gt 0) { $text += $Rest + "`n" }
    if ($Rest.Length -gt 0 -and $markerLines.Count -gt 0) { $text += "`n" }
    foreach ($marker in $markerLines) { $text += $marker + "`n" }
    $tmp = Join-Path $Dir ('.' + $base + '.tmp.' + $PID)
    $utf8 = New-Object Text.UTF8Encoding $false
    try {
        [IO.File]::WriteAllText($tmp, $text, $utf8)
        Move-Item -LiteralPath $tmp -Destination $dest
    }
    catch {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
        throw
    }
}

# Save-NSDecisionFile <ns> <bullet> - write one decision file. The caller holds the lock.
# An open bullet with the same title and text as an open decision is that decision, already
# parked; with other text it is a decision of its own and gets its own file. A bullet that carries
# an answer settles the open decision with its title. A watchman revival, or a stop at a usage
# limit, is a notice instead.
# Returns $false when the bullet was not stored and belongs back in the parking lot: it has no title,
# or it answers a title two open decisions share, so which one it settles is not known.
# Mirrors _ns_decision_store.
function Save-NSDecisionFile {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Bullet
    )
    if ([string]::IsNullOrEmpty($Bullet)) { return $true }
    $parts = Get-NSDecisionParts $Bullet
    if ([string]::IsNullOrEmpty($parts.Title)) { return $false }
    $status = [string]$parts.Status
    if (@('open', 'approved', 'rejected', 'ignored') -cnotcontains $status) { $status = 'open' }
    foreach ($piece in @([string]$parts.Title, [string]$parts.By, [string]$parts.Rest)) {
        if ($piece.IndexOf("`n") -ge 0 -or $piece.IndexOf("`r") -ge 0) {
            throw "a decision field is one line: $NightshiftDir"
        }
    }
    $dir = Get-NSLayoutPath $NightshiftDir 'parked'
    if (Test-NSReparsePoint $dir) { throw "the decisions folder is a link: $dir" }
    if (Test-NSWatchNoticeTitle $parts.Title) {
        $noticeMarkers = @()
        if ($null -ne $parts.Markers) { $noticeMarkers = @($parts.Markers) }
        Save-NSNoticeFile $NightshiftDir $dir $parts.Title ([string]$parts.Rest) $noticeMarkers
        return $true
    }
    $titled = Find-NSDecisionFiles $dir $parts.Title
    if ($titled.Count -gt 0 -and $status -ceq 'open') {
        foreach ($one in $titled) {
            if ((Get-NSDecisionProse $one) -ceq [string]$parts.Rest) { return $true }
        }
    }
    elseif ($titled.Count -gt 1) {
        return $false
    }
    elseif ($titled.Count -eq 1) {
        $known = $titled[0]
        if ($parts.Rest) { [IO.File]::AppendAllText($known, "`n" + $parts.Rest + "`n", $script:NSUtf8NoBom) }
        if (-not [string]::IsNullOrEmpty([string]$parts.By)) {
            Set-NSRecordHeaderField $known 'by' ([string]$parts.By)
        }
        Set-NSRecordHeaderField $known 'answered' (Get-NSLocalNow)
        Set-NSRecordHeaderField $known 'status' $status
        return $true
    }
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $dir -Force
    }
    if ((Test-NSReparsePoint $dir) -or -not (Test-Path -LiteralPath $dir -PathType Container)) {
        throw "the decisions folder is not a directory: $dir"
    }
    $run = Get-NSDecisionRunName $NightshiftDir
    $item = Get-NSDecisionItemLabel $NightshiftDir
    $created = Get-NSLocalNow
    $taken = New-Object Collections.Generic.List[string]
    foreach ($known in (Get-NSDecisionTaken $dir)) { if ($known) { $taken.Add([string]$known) } }
    $dest = ''
    $id = ''
    $base = ''
    for ($try = 0; $try -lt 8 -and $dest.Length -eq 0; $try++) {
        $id = New-NSItemId $NightshiftDir $taken.ToArray()
        if ([string]::IsNullOrEmpty($id)) { throw "no fresh id for a decision: $NightshiftDir" }
        $taken.Add($id)
        $slug = Get-NSReceiptSlug $parts.Title
        if ($slug.Length -gt 0) { $base = $slug + '-' + $id + '.md' } else { $base = $id + '.md' }
        if ($base.IndexOf('/') -ge 0 -or $base.IndexOf('\') -ge 0) { throw "a decision name is one path segment: $base" }
        $candidate = Join-Path $dir $base
        if (-not (Test-Path -LiteralPath $candidate)) { $dest = $candidate }
    }
    if ($dest.Length -eq 0) { throw "a decision file could not be named: $dir" }
    $text = '---' + "`n" + 'kind: decision' + "`n"
    $text += Format-NSDecisionField 'run' $run
    if ($item.Length -gt 0) { $text += Format-NSDecisionField 'item' $item }
    $text += Format-NSDecisionField 'status' $status
    if ($status -cne 'open' -and -not [string]::IsNullOrEmpty([string]$parts.By)) {
        $text += Format-NSDecisionField 'by' ([string]$parts.By)
    }
    $text += Format-NSDecisionField 'created' $created
    if ($status -cne 'open') { $text += Format-NSDecisionField 'answered' $created }
    $text += "---`n"
    $markerLines = New-Object Collections.Generic.List[string]
    if ($null -ne $parts.Markers) {
        foreach ($marker in @($parts.Markers)) {
            if (-not [string]::IsNullOrEmpty([string]$marker)) { $markerLines.Add([string]$marker) }
        }
    }
    $text += '# ' + $parts.Title + "`n"
    if ($parts.Rest.Length -gt 0 -or $markerLines.Count -gt 0) { $text += "`n" }
    if ($parts.Rest.Length -gt 0) { $text += $parts.Rest + "`n" }
    if ($parts.Rest.Length -gt 0 -and $markerLines.Count -gt 0) { $text += "`n" }
    foreach ($marker in $markerLines) { $text += $marker + "`n" }
    $tmp = Join-Path $dir ('.' + $base + '.tmp.' + $PID)
    $utf8 = New-Object Text.UTF8Encoding $false
    try {
        [IO.File]::WriteAllText($tmp, $text, $utf8)
        Move-Item -LiteralPath $tmp -Destination $dest
    }
    catch {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
        throw
    }
    return $true
}

# Add-NSDecision <ns> <bullet> - write today's parking-lot bullet as its own file, under the lock,
# and rebuild the decisions pages. A decision already parked open with the same title and text is not
# written again. A bullet that cannot be stored is refused with the reason. Mirrors ns_decision_park.
function Add-NSDecision {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Bullet
    )
    if ([string]::IsNullOrEmpty($Bullet)) { throw "a decision needs its bullet: $NightshiftDir" }
    $mutex = Enter-NSMutex $NightshiftDir '.lock.d'
    if ($null -eq $mutex) { throw "the decision was not written: the nightshift lock is held" }
    $stored = $true
    try { $stored = [bool](Save-NSDecisionFile $NightshiftDir $Bullet) }
    finally { Exit-NSMutex $mutex }
    if (-not $stored) {
        throw 'the decision was not parked: it has no title, or two open decisions share its title; answer it in its file or with ns decide <id>'
    }
    try { Update-NSDecisionPages $NightshiftDir }
    catch { Write-Warning ('the decisions pages were not rebuilt: ' + $_.Exception.Message) }
}

# Read-NSDecisionLot <ns> - write a file for every bullet below the parking lot's rule and
# return what stays below it: the other text there, then every bullet that was not stored, so the
# parking lot never loses one. The caller holds the lock. Mirrors _ns_decision_import.
function Read-NSDecisionLot {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $lot = Get-NSLayoutPath $NightshiftDir 'parking-lot'
    if ((Test-NSReparsePoint $lot) -or -not (Test-Path -LiteralPath $lot -PathType Leaf)) { return '' }
    $kept = New-Object Collections.Generic.List[string]
    foreach ($entry in (Get-NSDecisionLotEntries $lot)) {
        if ([string]::IsNullOrEmpty($entry)) { continue }
        if (-not [bool](Save-NSDecisionFile $NightshiftDir $entry)) { $kept.Add($entry) }
    }
    $lines = @([IO.File]::ReadAllLines($lot, $script:NSUtf8NoBom))
    $rule = Get-NSDecisionRuleLine $lines
    $left = New-Object Text.StringBuilder
    $gap = $false
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($block.Kind -ceq 'entry' -or ($rule -gt 0 -and $block.Line -le $rule)) { continue }
        foreach ($line in $block.Lines) {
            if ($line -cmatch '^\(empty') { continue }
            if ($line.Trim().Length -eq 0) { $gap = $true; continue }
            if ($left.Length -gt 0) { $null = $left.Append($(if ($gap) { "`n`n" } else { "`n" })) }
            $null = $left.Append($line)
            $gap = $false
        }
    }
    if ($kept.Count -gt 0) {
        if ($left.Length -gt 0) { $null = $left.Append("`n`n") }
        $null = $left.Append([string]::Join("`n", $kept.ToArray()))
        Write-Warning ('ns: ' + $kept.Count + ' parking-lot bullet(s) stay in the parking lot: no title, or an answer to a title two open decisions share; answer them in their files or with ns decide <id>')
    }
    return $left.ToString()
}

# Test-NSParkingDisposed <text> - true when the prose already carries a review disposition
# after the decision separator.
function Test-NSParkingDisposed {
    param([AllowEmptyString()][string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return $false }
    $low = $Text.ToLowerInvariant()
    foreach ($name in ($script:NSReviewDispositions -split '\|')) {
        if ([string]::IsNullOrEmpty($name)) { continue }
        $needle = ($script:NSDecisionSep + $name).ToLowerInvariant()
        if ($low.IndexOf($needle, [StringComparison]::Ordinal) -ge 0) { return $true }
    }
    return $false
}

# Format-NSParkingBullet <file> - one decision file as the bullet a parking-lot reader expects.
# An open decision has no disposition. An approved or follow-up one ends
# "answered by <by>:", a rejected one "rejected-because", an ignored one "ignored",
# each after the decision separator. A disposition already in the prose is left as it is.
function Format-NSParkingBullet {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (Test-NSRecordNotice $Path) { return '' }
    $body = [string](Get-NSRecordHeaderBody $Path)
    if ($body.Length -eq 0) { return '' }
    $title = ''
    $prose = New-Object Collections.Generic.List[string]
    $markers = New-Object Collections.Generic.List[string]
    $first = $true
    foreach ($raw in @($body -split "`n")) {
        $line = $raw.TrimEnd([char]13)
        if ($first) {
            $first = $false
            if ($line.StartsWith('# ', [StringComparison]::Ordinal)) { $title = $line.Substring(2).Trim() }
            else { $title = $line.Trim() }
            continue
        }
        if (Test-NSDecisionMarkerLine $line) { $markers.Add($line); continue }
        if ($line.Length -eq 0) { continue }
        $prose.Add($line)
    }
    if ($title.Length -eq 0) { return '' }
    $rest = [string]::Join(' ', $prose.ToArray())
    $status = [string](Get-NSRecordHeaderField $Path 'status')
    $by = [string](Get-NSRecordHeaderField $Path 'by')
    $answered = [string](Get-NSRecordHeaderField $Path 'answered')
    if (@('approved', 'follow-up', 'rejected', 'ignored') -cnotcontains $status) { $status = 'open' }
    $suffix = ''
    if ($status -cne 'open' -and -not (Test-NSParkingDisposed $rest)) {
        if ($status -ceq 'approved' -or $status -ceq 'follow-up') {
            $suffix = $script:NSDecisionSep + 'answered by'
            if ($by.Length -gt 0) { $suffix += ' ' + $by }
            $suffix += ':'
            if ($answered.Length -gt 0) { $suffix += ' ' + $answered }
        }
        elseif ($status -ceq 'rejected') {
            $suffix = $script:NSDecisionSep + 'rejected-because'
            if ($answered.Length -gt 0) { $suffix += ' ' + $answered }
        }
        else { $suffix = $script:NSDecisionSep + 'ignored' }
    }
    $text = '- ' + $title
    if ($rest.Length -gt 0) { $text += $script:NSDecisionSep + $rest }
    if ($suffix.Length -gt 0) { $text += $suffix }
    $text += "`n"
    foreach ($marker in $markers) { $text += $marker + "`n" }
    return $text
}

function Get-NSParkingEntryFiles {
    param([Parameter(Mandatory = $true)][string]$Dir)
    $rows = New-Object 'System.Collections.Generic.List[object]'
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $created = [string](Get-NSRecordHeaderField $file.FullName 'created')
        $rows.Add([pscustomobject]@{ Created = $created; Path = $file.FullName })
    }
    if ($rows.Count -eq 0) { return @() }
    $rows.Sort([Comparison[object]] {
            param($left, $right)
            $cmp = [string]::CompareOrdinal([string]$left.Created, [string]$right.Created)
            if ($cmp -ne 0) { return $cmp }
            return [string]::CompareOrdinal([string]$left.Path, [string]$right.Path)
        })
    $paths = New-Object Collections.Generic.List[string]
    foreach ($row in $rows) { $paths.Add([string]$row.Path) }
    return $paths.ToArray()
}

# Test-NSParkingDirCurrent <dir> <cache> - true when <dir> is absent or the cache is newer than
# the folder and every decision file in it.
function Test-NSParkingDirCurrent {
    param([AllowEmptyString()][string]$Dir, [Parameter(Mandatory = $true)][string]$Cache)
    if ([string]::IsNullOrEmpty($Dir)) { return $true }
    if ((Test-NSReparsePoint $Dir) -or -not (Test-Path -LiteralPath $Dir -PathType Container)) { return $true }
    $cacheTime = [IO.File]::GetLastWriteTimeUtc($Cache)
    $dirItem = Get-Item -LiteralPath $Dir
    if ($cacheTime -le $dirItem.LastWriteTimeUtc) { return $false }
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ($cacheTime -le $file.LastWriteTimeUtc) { return $false }
    }
    return $true
}

# Test-NSParkingEntriesCurrent <dir> <project-dir> <cache> - true when the bullet copy is a regular
# file newer than both decision folders and every decision file in them.
function Test-NSParkingEntriesCurrent {
    param(
        [AllowEmptyString()][string]$Dir,
        [AllowEmptyString()][string]$ProjectDir,
        [Parameter(Mandatory = $true)][string]$Cache
    )
    if ((Test-NSReparsePoint $Cache) -or -not (Test-Path -LiteralPath $Cache -PathType Leaf)) { return $false }
    if (-not (Test-NSParkingDirCurrent $Dir $Cache)) { return $false }
    if (-not (Test-NSParkingDirCurrent $ProjectDir $Cache)) { return $false }
    return $true
}

function Write-NSParkingEntries {
    param(
        [AllowEmptyString()][string]$Dir,
        [AllowEmptyString()][string]$ProjectDir,
        [Parameter(Mandatory = $true)][string]$Cache,
        [string]$Lot
    )
    $parent = Split-Path -Parent $Cache
    if (-not [string]::IsNullOrEmpty($parent) -and -not (Test-Path -LiteralPath $parent -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $parent -Force
    }
    $text = "# Decisions`n`n---`n`n"
    foreach ($folder in @($Dir, $ProjectDir)) {
        if ([string]::IsNullOrEmpty($folder)) { continue }
        foreach ($path in @(Get-NSParkingEntryFiles $folder)) {
            $block = Format-NSParkingBullet $path
            if ($block.Length -eq 0) { continue }
            $text += $block + "`n"
        }
    }
    # A bullet on the parking lot that has no file yet is in the copy too.
    foreach ($entry in (Get-NSDecisionLotEntries $Lot)) { $text += $entry + "`n" }
    Write-NSEvidenceFileAtomic -Path $Cache -Text $text
}

# Get-NSParkingEntries <ns> - the path of the bullets the parking-lot readers use.
# Decision files, the run's and the project inbox's, are written out as those bullets, into
# run/.parking-entries, unless that copy is newer than both folders and every decision file.
# With neither folder the path is the parking lot. This does not take the site lock: a reader
# may already hold it. Mirrors ns_parking_entries.
function Get-NSParkingEntries {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $lot = ''
    try { $lot = Get-NSLayoutPath $NightshiftDir 'parking-lot' } catch { return '' }
    $dir = ''
    if (Test-NSLayoutKey $NightshiftDir 'parked') {
        try { $dir = Get-NSLayoutPath $NightshiftDir 'parked' } catch { $dir = '' }
        if ([string]::IsNullOrEmpty($dir) -or (Test-NSReparsePoint $dir) -or -not (Test-Path -LiteralPath $dir -PathType Container)) { $dir = '' }
    }
    $proj = ''
    if (Test-NSLayoutKey $NightshiftDir 'project-decisions') {
        try { $proj = Get-NSLayoutPath $NightshiftDir 'project-decisions' } catch { $proj = '' }
        if ([string]::IsNullOrEmpty($proj) -or (Test-NSReparsePoint $proj) -or -not (Test-Path -LiteralPath $proj -PathType Container)) { $proj = '' }
    }
    if ([string]::IsNullOrEmpty($dir) -and [string]::IsNullOrEmpty($proj)) { return $lot }
    if (-not (Test-NSLayoutKey $NightshiftDir 'parking-entries')) { return $lot }
    $cache = ''
    try { $cache = Get-NSLayoutPath $NightshiftDir 'parking-entries' } catch { return $lot }
    if ([string]::IsNullOrEmpty($cache) -or (Test-NSReparsePoint $cache)) { return $lot }
    $newer = (Test-Path -LiteralPath $lot -PathType Leaf) -and (Test-Path -LiteralPath $cache -PathType Leaf) -and
        [IO.File]::GetLastWriteTimeUtc($lot) -gt [IO.File]::GetLastWriteTimeUtc($cache)
    if ($newer -or -not (Test-NSParkingEntriesCurrent $dir $proj $cache)) {
        try { Write-NSParkingEntries $dir $proj $cache $lot } catch {
            if ((Test-NSReparsePoint $cache) -or -not (Test-Path -LiteralPath $cache -PathType Leaf)) { return $lot }
        }
    }
    return $cache
}

# Add-NSParkingBullet <ns> <bullet> - park one bullet. A layout with no parked path appends it
# to the parking lot. Otherwise it is a decision file.
# Mirrors ns_parking_add.
function Add-NSParkingBullet {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Bullet
    )
    if (-not (Test-NSLayoutKey $NightshiftDir 'parked')) {
        $lot = Get-NSLayoutPath $NightshiftDir 'parking-lot'
        if (Test-NSReparsePoint $lot) { throw 'parking-lot.md is not a usable file' }
        $parent = Split-Path -Parent $lot
        if (-not [string]::IsNullOrEmpty($parent) -and -not (Test-Path -LiteralPath $parent -PathType Container)) {
            $null = New-Item -ItemType Directory -Path $parent -Force
        }
        $text = $Bullet
        if (-not $text.EndsWith("`n")) { $text += "`n" }
        [IO.File]::AppendAllText($lot, $text, (New-Object Text.UTF8Encoding $false))
        return
    }
    Add-NSDecision $NightshiftDir $Bullet
}

# Set-NSOpenDecisionsIgnored <ns> <text> - set status to ignored on every open decision whose
# body contains the text. A missing decisions folder is nothing to do. A lock that is already
# held leaves the files as they are. Mirrors ns_decision_ignore_open.
function Set-NSOpenDecisionsIgnored {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return }
    if (-not (Test-NSLayoutKey $NightshiftDir 'parked')) { return }
    $dir = ''
    try { $dir = Get-NSLayoutPath $NightshiftDir 'parked' } catch { return }
    if ((Test-NSReparsePoint $dir) -or -not (Test-Path -LiteralPath $dir -PathType Container)) { return }
    $mutex = Enter-NSMutex $NightshiftDir '.lock.d'
    if ($null -eq $mutex) { return }
    try {
        foreach ($file in @(Get-ChildItem -LiteralPath $dir -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
            if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
            if ((Get-NSRecordHeaderField $file.FullName 'status') -cne 'open') { continue }
            $body = [string](Get-NSRecordHeaderBody $file.FullName)
            if ($body.IndexOf($Text, [StringComparison]::Ordinal) -lt 0) { continue }
            try { Set-NSRecordHeaderField $file.FullName 'status' 'ignored' } catch { }
        }
    }
    finally { Exit-NSMutex $mutex }
}
