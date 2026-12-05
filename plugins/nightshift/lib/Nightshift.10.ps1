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

function Get-NSRunPageEpoch {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $marks = Get-NSUsageMarksPath $NightshiftDir
    if ([IO.File]::Exists($marks)) {
        foreach ($raw in @([IO.File]::ReadAllLines($marks))) {
            $epoch = ([string]$raw).Split("`t")[0].TrimEnd([char]13)
            if ($epoch -cmatch '^[0-9]+$') { return $epoch }
        }
    }
    $policy = Get-NSLayoutPath $NightshiftDir 'shift-policy'
    if (-not [IO.File]::Exists($policy)) { return '' }
    if (([IO.File]::ReadAllText($policy)) -notmatch '"createdAt"\s*:\s*"([^"]*)"') { return '' }
    $parsed = [DateTimeOffset]::MinValue
    $styles = [Globalization.DateTimeStyles]::AssumeUniversal -bor [Globalization.DateTimeStyles]::AdjustToUniversal
    if (-not [DateTimeOffset]::TryParse($Matches[1], [Globalization.CultureInfo]::InvariantCulture, $styles, [ref]$parsed)) { return '' }
    return [string]$parsed.ToUnixTimeSeconds()
}

function Write-NSRunPage {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $ns = $NightshiftDir.TrimEnd('\', '/')
    if ([IO.Path]::GetFileName($ns) -cne '.nightshift') { return }
    $run = Get-NSLayoutRun $ns
    if ([string]::IsNullOrEmpty($run) -or (Get-NSLayoutHelperField $ns $run 'parent').Length -gt 0) { return }
    $runRel = Get-NSLayoutRunDir $ns $run
    $pageRel = Get-NSLayoutRelativePath $ns 'run-page'
    if ([string]::IsNullOrEmpty($runRel) -or $pageRel.Length -eq 0 -or -not $pageRel.StartsWith($runRel + '/', [StringComparison]::Ordinal)) { return }
    $page = Join-NSPath $ns ($pageRel.Replace('/', [IO.Path]::DirectorySeparatorChar))
    $from = [IO.Path]::GetDirectoryName($page)
    if ([string]::IsNullOrEmpty($from) -or (Test-NSReparsePoint $from) -or -not [IO.Directory]::Exists($from)) { return }
    if ((Test-NSReparsePoint $page) -or ((Test-Path -LiteralPath $page) -and -not (Test-Path -LiteralPath $page -PathType Leaf))) { return }
    $workspace = [IO.Path]::GetDirectoryName($ns)
    $state = Get-NSStatusRunState $ns
    $started = Get-NSLocalTime (Get-NSRunPageEpoch $ns)
    $ended = ([string](Get-NSEndedField $workspace 'endedAt')).TrimEnd([char]13)
    if ($ended -cmatch '^[0-9]+$') { $ended = Get-NSLocalTime $ended } else { $ended = '' }
    $branch = ''
    $bf = Get-NSLayoutPath $ns 'run-branch'
    if ([IO.File]::Exists($bf)) {
        $got = @([IO.File]::ReadAllLines($bf))
        if ($got.Count -gt 0) { $branch = ([string]$got[0]).TrimEnd([char]13) }
    }
    if ($branch.Length -eq 0) { $branch = [string](Get-NSShiftWorktreeField $workspace 'branch') }
    $punch = Get-NSLayoutPath $ns 'punch-list'
    $shift = ''
    if ([IO.File]::Exists($punch)) { $shift = [string](Get-NSShiftName $punch) }
    $name = $(if ($shift.Length -gt 0) { $shift } else { $run })
    $receipts = [string](Get-NSReceiptsDir $workspace)
    $rel = ''
    $morning = ''
    if ($receipts.Length -gt 0 -and (Test-Path -LiteralPath $receipts -PathType Container)) {
        $sample = ConvertTo-NSRelativeLink $from (Join-Path $receipts 'x')
        $cut = $sample.LastIndexOf('/')
        if ($cut -ge 0) { $rel = $sample.Substring(0, $cut + 1) }
        $morningNames = @(Get-NSReceiptsMorningNames $receipts)
        if ($morningNames.Count -gt 0) { $morning = [string]$morningNames[$morningNames.Count - 1] }
    }
    $pipe = [string]('\' + '|')
    $rows = ''
    $done = 0
    $total = 0
    if ([IO.File]::Exists($punch)) {
        foreach ($row in @(Get-NSItemRows $punch)) {
            $label = [string]$row.Label
            if ($label.Length -eq 0) { continue }
            $total++
            $rowState = [string]$row.State
            if ($rowState -ceq 'ticked') { $done++ }
            $cell = ''
            $base = [string](Get-NSReceiptBase $workspace $label ([string]$row.Id))
            if ($rel.Length -gt 0 -and $base.Length -gt 0 -and [IO.File]::Exists((Join-Path $receipts ($base + '.md')))) {
                $cell = (Get-NSReceiptCell $receipts ($base + '.md')).Replace('./', $rel)
            }
            $line = '| ' + $label.Replace('|', $pipe) + ' | ' + $rowState.Replace('|', $pipe) + ' | ' + $cell.Replace('|', $pipe) + ' |'
            $rows = $(if ($rows.Length -eq 0) { $line } else { $rows + "`n" + $line })
        }
    }
    $decisions = ''
    $park = Get-NSLayoutPath $ns 'parking-lot'
    $entries = Get-NSParkingEntries $ns
    if (-not [string]::IsNullOrEmpty($entries)) {
        foreach ($raw in (Get-NSOpenEntries $entries $script:NSReviewDispositions)) {
            $line = ([string]$raw).Replace("`r", '')
            $decisions = $(if ($decisions.Length -eq 0) { $line } else { $decisions + "`n" + $line })
        }
    }
    $snag = Get-NSLayoutPath $ns 'snag-log'
    $plan = ''
    if ($shift.Length -gt 0) {
        $key = Get-NSReceiptSlug $shift
        if ($key.Length -gt 0) { $plan = [string](Get-NSPlanRecordFile $ns $key) }
    }
    $paths = @('', '', '', '', '')
    if ($receipts.Length -gt 0) { $paths[0] = Join-Path $receipts 'README.md' }
    $paths[1] = [string]$park
    $paths[2] = [string]$snag
    if ($morning.Length -gt 0) { $paths[3] = Join-Path $receipts $morning }
    $paths[4] = [string]$plan
    $labels = @('Receipts', 'Parking lot', 'Snag log', 'Morning page', 'Plan record')
    $records = ''
    for ($i = 0; $i -lt 5; $i++) {
        if ($paths[$i].Length -eq 0 -or -not [IO.File]::Exists($paths[$i])) { continue }
        $line = '- [' + $labels[$i] + '](' + (ConvertTo-NSRelativeLink $from $paths[$i]) + ')'
        $records = $(if ($records.Length -eq 0) { $line } else { $records + "`n" + $line })
    }
    $text = '# ' + $name + "`n`n- State: " + $state + "`n"
    if ($started.Length -gt 0) { $text += '- Started: ' + $started + "`n" }
    if ($ended.Length -gt 0) { $text += '- Ended: ' + $ended + "`n" }
    if ($branch.Length -gt 0) { $text += '- Branch: ' + $branch + "`n" }
    if ([IO.File]::Exists($punch)) { $text += '- Items: ' + $done + ' done, ' + $total + ' total' + "`n" }
    if ($rows.Length -gt 0) { $text += "`n## Items`n`n| Item | State | Receipt |`n| --- | --- | --- |`n" + $rows + "`n" }
    if ($decisions.Length -gt 0) { $text += "`n## Open decisions`n`n" + $decisions + "`n" }
    if ($records.Length -gt 0) { $text += "`n## Records`n`n" + $records + "`n" }
    $aside = $page + '.' + $PID
    try {
        [IO.File]::WriteAllText($aside, $text, $script:NSUtf8NoBom)
        Move-Item -LiteralPath $aside -Destination $page -Force
    }
    catch {
        if (Test-Path -LiteralPath $aside) { Remove-Item -LiteralPath $aside -Force -ErrorAction SilentlyContinue }
    }
}
