# Nightshift.10.ps1 - pages built from the records, for people to read. Mirrors record-pages.sh.

# Write-NSPage <path> <text> - put the text into the file, written aside and moved into place. A file
# whose text is the same is left alone.
function Write-NSPage {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Text)
    if ((Test-Path -LiteralPath $Path -PathType Leaf) -and [IO.File]::ReadAllText($Path) -ceq $Text) { return }
    $temporary = $Path + '.' + $PID
    [IO.File]::WriteAllText($temporary, $Text, (New-Object Text.UTF8Encoding($false)))
    Move-Item -LiteralPath $temporary -Destination $Path -Force
}

# Get-NSHeadingAnchor <heading> - GitHub's link to a heading: lower case, punctuation dropped, each
# space a hyphen.
function Get-NSHeadingAnchor {
    param([AllowEmptyString()][string]$Heading)
    $out = New-Object Text.StringBuilder
    $dropped = '!"#$%&''()*+,./:;<=>?@[\]^`{|}~' + [char]0x2014 + [char]0x2013 + [char]0xB7 + [char]0x2192 + [char]0x2026
    foreach ($c in $Heading.ToCharArray()) {
        if ($dropped.IndexOf($c) -ge 0) { continue }
        if ($c -ceq ' ') { $c = '-' }
        elseif ($c -cge 'A' -and $c -cle 'Z') { $c = [char]([int]$c + 32) }
        $null = $out.Append($c)
    }
    return $out.ToString()
}

# Get-NSHistoryPage <text> - the history index with its table of shifts. Mirrors history-table.awk.
function Get-NSHistoryPage {
    param([AllowEmptyString()][string]$Text)
    $dash = ' ' + [char]0x2014 + ' '
    $cell = { param($Value) if ([string]::IsNullOrEmpty($Value)) { 'unavailable' } else { $Value.Replace('|', '\|') } }
    $page = New-Object Collections.Generic.List[string]
    $entries = New-Object Collections.Generic.List[object]
    $used = New-Object 'Collections.Generic.Dictionary[string,int]' ([StringComparer]::Ordinal)
    $old = 0; $first = -1; $entry = $null
    $lines = $Text -split "`n"
    $count = $lines.Count
    if ($count -gt 0 -and $lines[$count - 1].Length -eq 0) { $count-- }
    for ($i = 0; $i -lt $count; $i++) {
        $line = $lines[$i].TrimEnd("`r")
        if ($line -ceq '<!-- nightshift:history -->') { $old = 1; continue }
        if ($old -eq 1) { if ($line -ceq '<!-- /nightshift:history -->') { $old = 2 }; continue }
        if ($old -eq 2) { $old = 0; if ($line.Length -eq 0) { continue } }
        if ($line.StartsWith('## ', [StringComparison]::Ordinal)) {
            if ($first -lt 0) { $first = $page.Count }
            $entry = $null
            if ($line -cnotmatch '^## Condensed history *$') {
                $entry = @{ Head = $line.Substring(3); duration = ''; usage = ''; outcome = ''; ending = '' }
                $entries.Add($entry)
            }
        }
        elseif ($null -ne $entry -and $line -cmatch '^(duration|usage|outcome|ending): *(.*)$') {
            if ($entry[$Matches[1]].Length -eq 0) { $entry[$Matches[1]] = $Matches[2] }
        }
        $page.Add($lines[$i])
    }
    $rows = New-Object Collections.Generic.List[object]
    foreach ($item in $entries) {
        $day = ''
        if ($item.duration -cmatch '[0-9]{4}-[0-9]{2}-[0-9]{2}' -or $item.Head -cmatch '[0-9]{4}-[0-9]{2}-[0-9]{2}') { $day = $Matches[0] }
        $title = $item.Head
        $at = $title.IndexOf($dash, [StringComparison]::Ordinal)
        if ($at -ge 0) { $title = $title.Substring($at + $dash.Length) }
        $anchor = Get-NSHeadingAnchor $item.Head
        if ($used.ContainsKey($anchor)) { $n = $used[$anchor]; $used[$anchor] = $n + 1; $anchor = $anchor + '-' + $n } else { $used[$anchor] = 1 }
        $row = '| {0} | [{1}](#{2}) | {3} | {4} | {5} |' -f (& $cell $day), (& $cell $title), $anchor,
            (& $cell $item.usage), (& $cell $item.outcome), (& $cell $item.ending)
        # A later entry of the same day comes first.
        $place = 0
        while ($place -lt $rows.Count -and [string]::CompareOrdinal($rows[$place].Day, $day) -gt 0) { $place++ }
        $rows.Insert($place, [pscustomobject]@{ Day = $day; Row = $row })
    }
    $out = New-Object Text.StringBuilder
    for ($i = 0; $i -lt $page.Count; $i++) {
        if ($i -eq $first -and $rows.Count -gt 0) {
            $null = $out.Append("<!-- nightshift:history -->`n| Date | Shift | Time and tokens | Outcome | Ending |`n| --- | --- | --- | --- | --- |`n")
            foreach ($r in $rows) { $null = $out.Append($r.Row + "`n") }
            $null = $out.Append("<!-- /nightshift:history -->`n`n")
        }
        $null = $out.Append($page[$i] + "`n")
    }
    return $out.ToString()
}

# Update-NSHistoryTable <archive-root> - the table of shifts at the top of history-index.md, and a link
# to it from the receipts index of each filed shift.
function Update-NSHistoryTable {
    param([Parameter(Mandatory = $true)][string]$Root)
    $file = Join-Path $Root 'history-index.md'
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return }
    Write-NSPage $file (Get-NSHistoryPage ([IO.File]::ReadAllText($file)))
    foreach ($index in @(Get-ChildItem -LiteralPath $Root -Recurse -File -Filter 'README.md' -ErrorAction SilentlyContinue)) {
        if ((Split-Path -Leaf $index.DirectoryName) -cne 'receipts') { continue }
        $text = [IO.File]::ReadAllText($index.FullName)
        $end = $text.IndexOf("`n")
        if ($text.Contains('history-index.md') -or $end -lt 0) { continue }
        $link = '[All shifts](' + (ConvertTo-NSRelativeLink $index.DirectoryName $file) + ')'
        Write-NSPage $index.FullName ($text.Substring(0, $end + 1) + "`n" + $link + "`n" + $text.Substring($end + 1))
    }
}
