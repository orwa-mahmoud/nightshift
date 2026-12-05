# Nightshift.09.ps1 - the header of a record file, and the prose after it.
# Mirrors lib/records.sh. A header is a first line ---, then key: value lines, then a line ---.
# The value is everything after the first colon and space. A line key: has an empty value.
# A file that does not open and close that way has no header. The first field of a key is the
# one that is read and written. Other lines stay byte for byte, including a Windows line ending.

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
