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
    $names = @('rejected-because', 'accepted-tradeoff', 'answered', 'ignored', 'fixed')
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

# Find-NSDecisionFile <dir> <title> <open|any> - the file that title already has, or ''.
# open matches only a file whose status is still open.
function Find-NSDecisionFile {
    param([string]$Dir, [string]$Title, [string]$Skip)
    if ((Test-NSReparsePoint $Dir) -or -not (Test-Path -LiteralPath $Dir -PathType Container)) { return '' }
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ((Get-NSDecisionTitleOf $file.FullName) -cne $Title) { continue }
        if ($Skip -ceq 'open' -and (Get-NSRecordHeaderField $file.FullName 'status') -cne 'open') { continue }
        return $file.FullName
    }
    return ''
}

function Get-NSDecisionTaken {
    param([string]$Dir)
    $taken = New-Object Collections.Generic.List[string]
    if ((Test-NSReparsePoint $Dir) -or -not (Test-Path -LiteralPath $Dir -PathType Container)) { return ,$taken.ToArray() }
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $id = Get-NSRecordHeaderField $file.FullName 'id'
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

# Save-NSDecisionFile <ns> <bullet> <open|any> - write one decision file. The caller holds the lock.
# open skips a title that is already parked and open. any skips a title that already has a file. An
# open decision takes the answer the bullet carries.
function Save-NSDecisionFile {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Bullet,
        [Parameter(Mandatory = $true)][string]$Skip
    )
    if ([string]::IsNullOrEmpty($Bullet)) { return }
    $parts = Get-NSDecisionParts $Bullet
    if ([string]::IsNullOrEmpty($parts.Title)) { return }
    $status = [string]$parts.Status
    if (@('open', 'approved', 'rejected', 'ignored') -cnotcontains $status) { $status = 'open' }
    foreach ($piece in @([string]$parts.Title, [string]$parts.By, [string]$parts.Rest)) {
        if ($piece.IndexOf("`n") -ge 0 -or $piece.IndexOf("`r") -ge 0) {
            throw "a decision field is one line: $NightshiftDir"
        }
    }
    $dir = Get-NSLayoutPath $NightshiftDir 'parked'
    if (Test-NSReparsePoint $dir) { throw "the decisions folder is a link: $dir" }
    $known = Find-NSDecisionFile $dir $parts.Title $Skip
    if ($known.Length -gt 0) {
        if ($status -ceq 'open' -or (Get-NSRecordHeaderField $known 'status') -cne 'open') { return }
        if ($parts.Rest) { [IO.File]::AppendAllText($known, "`n" + $parts.Rest + "`n", $script:NSUtf8NoBom) }
        Set-NSRecordHeaderField $known 'by' ([string]$parts.By)
        Set-NSRecordHeaderField $known 'answered' (Get-NSLocalNow)
        Set-NSRecordHeaderField $known 'status' $status
        return
    }
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $dir -Force
    }
    if ((Test-NSReparsePoint $dir) -or -not (Test-Path -LiteralPath $dir -PathType Container)) {
        throw "the decisions folder is not a directory: $dir"
    }
    $run = Get-NSDecisionRunName $NightshiftDir
    $item = Get-NSDecisionItemId $NightshiftDir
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
    $text += Format-NSDecisionField 'id' $id
    $text += Format-NSDecisionField 'run' $run
    $text += Format-NSDecisionField 'item' $item
    $text += Format-NSDecisionField 'status' $status
    $text += Format-NSDecisionField 'by' $parts.By
    $text += Format-NSDecisionField 'created' $created
    $text += Format-NSDecisionField 'answered' ''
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
}

# Add-NSDecision <ns> <bullet> - write today's parking-lot bullet as its own file, under the lock,
# and rebuild the decisions pages. A decision whose title is already parked and open is not written
# again. Mirrors ns_decision_park.
function Add-NSDecision {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Bullet
    )
    if ([string]::IsNullOrEmpty($Bullet)) { throw "a decision needs its bullet: $NightshiftDir" }
    $mutex = Enter-NSMutex $NightshiftDir '.lock.d'
    if ($null -eq $mutex) { throw "the decision was not written: the nightshift lock is held" }
    try { Save-NSDecisionFile $NightshiftDir $Bullet 'open' }
    finally { Exit-NSMutex $mutex }
    try { Update-NSDecisionPages $NightshiftDir }
    catch { Write-Warning ('the decisions pages were not rebuilt: ' + $_.Exception.Message) }
}

# Read-NSDecisionLot <ns> <open|any> - write a file for every bullet below the parking lot's rule and
# return the other text there. The caller holds the lock. Mirrors _ns_decision_import.
function Read-NSDecisionLot {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Skip)
    $lot = Get-NSLayoutPath $NightshiftDir 'parking-lot'
    if ((Test-NSReparsePoint $lot) -or -not (Test-Path -LiteralPath $lot -PathType Leaf)) { return '' }
    foreach ($entry in (Get-NSDecisionLotEntries $lot)) {
        if (-not [string]::IsNullOrEmpty($entry)) { Save-NSDecisionFile $NightshiftDir $entry $Skip }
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
    return $left.ToString()
}

# Import-NSDecisions <ns> - write a file for every bullet below the parking lot's rule, answered
# ones included. A second import leaves the files as they are. The parking lot itself is not
# changed, so a paragraph on the page stays there. Mirrors ns_decision_import.
function Import-NSDecisions {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if (-not (Test-NSLayoutKey $NightshiftDir 'parked')) {
        throw "state layout $(Get-NSLayoutVersion $NightshiftDir) has no parked"
    }
    $lot = Get-NSLayoutPath $NightshiftDir 'parking-lot'
    if ((Test-NSReparsePoint $lot) -or -not (Test-Path -LiteralPath $lot -PathType Leaf)) { return }
    $mutex = Enter-NSMutex $NightshiftDir '.lock.d'
    if ($null -eq $mutex) { throw "the decisions were not imported: the nightshift lock is held" }
    try { $null = Read-NSDecisionLot $NightshiftDir 'any' }
    finally { Exit-NSMutex $mutex }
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

# Test-NSParkingEntriesCurrent <dir> <cache> - true when the bullet copy is a regular file newer
# than the decisions folder and newer than every decision file in it.
function Test-NSParkingEntriesCurrent {
    param([Parameter(Mandatory = $true)][string]$Dir, [Parameter(Mandatory = $true)][string]$Cache)
    if ((Test-NSReparsePoint $Cache) -or -not (Test-Path -LiteralPath $Cache -PathType Leaf)) { return $false }
    $cacheTime = [IO.File]::GetLastWriteTimeUtc($Cache)
    $dirItem = Get-Item -LiteralPath $Dir
    if ($cacheTime -le $dirItem.LastWriteTimeUtc) { return $false }
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ($cacheTime -le $file.LastWriteTimeUtc) { return $false }
    }
    return $true
}

function Write-NSParkingEntries {
    param([Parameter(Mandatory = $true)][string]$Dir, [Parameter(Mandatory = $true)][string]$Cache, [string]$Lot)
    $parent = Split-Path -Parent $Cache
    if (-not [string]::IsNullOrEmpty($parent) -and -not (Test-Path -LiteralPath $parent -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $parent -Force
    }
    $text = "# Decisions`n`n---`n`n"
    foreach ($path in @(Get-NSParkingEntryFiles $Dir)) {
        $block = Format-NSParkingBullet $path
        if ($block.Length -eq 0) { continue }
        $text += $block + "`n"
    }
    # A bullet on the parking lot that has no file yet is in the copy too.
    foreach ($entry in (Get-NSDecisionLotEntries $Lot)) { $text += $entry + "`n" }
    Write-NSEvidenceFileAtomic -Path $Cache -Text $text
}

# Get-NSParkingEntries <ns> - the path of the bullets the parking-lot readers use.
# Decision files are written out as those bullets, into run/.parking-entries, unless that copy
# is newer than the decisions folder and every decision file. With no decisions folder the path
# is the parking lot. This does not take the site lock: a reader may already hold it.
# Mirrors ns_parking_entries.
function Get-NSParkingEntries {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $lot = ''
    try { $lot = Get-NSLayoutPath $NightshiftDir 'parking-lot' } catch { return '' }
    if (-not (Test-NSLayoutKey $NightshiftDir 'parked')) { return $lot }
    $dir = ''
    try { $dir = Get-NSLayoutPath $NightshiftDir 'parked' } catch { return $lot }
    if ((Test-NSReparsePoint $dir) -or -not (Test-Path -LiteralPath $dir -PathType Container)) { return $lot }
    if (-not (Test-NSLayoutKey $NightshiftDir 'parking-entries')) { return $lot }
    $cache = ''
    try { $cache = Get-NSLayoutPath $NightshiftDir 'parking-entries' } catch { return $lot }
    if (Test-NSReparsePoint $cache) { return $lot }
    $newer = (Test-Path -LiteralPath $lot -PathType Leaf) -and (Test-Path -LiteralPath $cache -PathType Leaf) -and
        [IO.File]::GetLastWriteTimeUtc($lot) -gt [IO.File]::GetLastWriteTimeUtc($cache)
    if ($newer -or -not (Test-NSParkingEntriesCurrent $dir $cache)) {
        try { Write-NSParkingEntries $dir $cache $lot } catch {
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
