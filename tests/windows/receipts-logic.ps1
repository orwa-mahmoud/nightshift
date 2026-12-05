# Portable PowerShell coverage for receipt slugs, tick files, and the report-to-receipts migration.
# Run on macOS or Windows: pwsh -File tests/windows/receipts-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

$slugs = Join-Path $repository 'tests/fixtures/receipts/slugs.tsv'
foreach ($row in [IO.File]::ReadAllLines($slugs)) {
    if ([string]::IsNullOrWhiteSpace($row)) { continue }
    $parts = $row.Split("`t")
    $title = $parts[0]
    $want = $(if ($parts.Length -gt 1) { $parts[1] } else { '' })
    $got = Get-NSReceiptSlug $title
    Expect-True ($got -ceq $want) "slug '$title' -> '$got' want '$want'"
}

$root = Join-Path ([IO.Path]::GetTempPath()) ("ns-receipts-logic-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
try {
    $w = Join-Path $root 'tick'
    $ns = Join-Path $w '.nightshift'
    $null = New-Item -ItemType Directory -Path $ns -Force
    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'),
        "## Items`n- [x] **2. Make the packed Node-only build reproducible.**`n")
    [IO.File]::WriteAllText((Join-Path $ns '.shift-armed'), '')
    $label = '2. Make the packed Node-only build reproducible.'
    Expect-True ((Get-NSReceiptBasename $label) -ceq '2-make-the-packed-node-only-build-reproducible') `
        'basename is NN-slug'
    Expect-True ((Get-NSUsageScale 122) -ceq '122') 'below 1000 stays an integer'
    Expect-True ((Get-NSUsageScale 55458) -ceq '55.5k') 'thousands take one decimal k'
    Expect-True ((Get-NSUsageScale 47457543) -ceq '47.5M') 'millions take one decimal M'
    Expect-True ((Get-NSUsageScale 2049584461) -ceq '2.0B') 'billions take one decimal B'
    Expect-True ((Get-NSReceiptBasename '- [x] 1. Title without bold.') -ceq '1-title-without-bold') `
        'a leftover checkbox does not become an x- sidecar name'

    $file = Get-NSReceiptPath $w $label
    Add-NSReceiptSession $file $label '-' '1790000000' '1790002663' '2663' '122' '42091' 'ticked' `
        'cw=55458 cr=47457543 rea=7332 paused=0 host=claude/claude-opus-5'
    $text = [IO.File]::ReadAllText($file)
    Expect-True ($text.Contains('| input | 122 |')) 'the Tokens table scales input'
    Expect-True ($text.Contains('| cache write | 55.5k |')) 'thousands take one decimal k'
    Expect-True ($text.Contains('| cache read | 47.5M |')) 'millions take one decimal M'
    Expect-True ($text.Contains('| output | 42.1k |')) 'output is scaled'
    Expect-True ($text.Contains('| reasoning | 7.3k |')) 'reasoning is scaled'
    Expect-True ($text.Contains('<!-- tokens 122 55458 47457543 42091 7332 -->')) `
        'raw counts stay in the hidden comment'
    Expect-True ($text.StartsWith('# 2. Make the packed Node-only build reproducible.')) `
        'a missing file is created with the item heading'
    Expect-True ($text.Contains('| working | 44m 23s |')) 'working time is on the Time table'
    $usageAt = $text.IndexOf('| Tokens |')
    $durAt = $text.IndexOf('| Time |')
    $bodyAt = $text.IndexOf('## ')
    Expect-True ($usageAt -gt 0 -and $durAt -gt $usageAt) 'usage sits under the heading'
    Expect-True ($bodyAt -lt 0 -or $usageAt -lt $bodyAt) 'usage comes before later narrative'
    $missing = @(Get-NSReceiptsMissingNns $w)
    Expect-True ($missing.Count -eq 1) 'a usage-only receipt still needs model text'

    # The live index links each shift summary above the item table, never as an item row.
    $receipts = Join-Path $ns 'receipts'
    [IO.File]::WriteAllText((Join-Path $receipts 'morning-2026-09-09-bbb.md'), "# Morning receipt`n")
    [IO.File]::WriteAllText((Join-Path $receipts 'morning-2026-09-09-aaa.md'), "# Morning receipt`n")
    [IO.File]::WriteAllText((Join-Path $receipts 'morning-2026-09-09-aaa.original.md'), "kept`n")
    Write-NSReceiptsIndex $w
    $index = [IO.File]::ReadAllText((Join-Path $receipts 'README.md'))
    $first = $index.IndexOf('Shift summary: [morning-2026-09-09-aaa.md](./morning-2026-09-09-aaa.md)')
    $second = $index.IndexOf('Shift summary: [morning-2026-09-09-bbb.md](./morning-2026-09-09-bbb.md)')
    $table = $index.IndexOf('| Item | State |')
    Expect-True ($first -gt 0 -and $second -gt $first -and $table -gt $second) `
        'the index links each shift summary, in name order, above the item table'
    Expect-True (-not $index.Contains('original')) 'the preserved original is not linked'
    Expect-True (-not $index.Contains('| morning-')) 'a shift summary is never an item row'
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

function Get-ReceiptNavLine {
    param([Parameter(Mandatory = $true)][string]$Path)
    $on = $false
    $held = ''
    foreach ($raw in [IO.File]::ReadAllLines($Path)) {
        $line = $raw.TrimEnd("`r")
        if ($line -ceq '<!-- nightshift:nav -->') { $on = $true; continue }
        if ($line -ceq '<!-- /nightshift:nav -->') { return $(if ($on) { $held } else { '' }) }
        if ($on) { $held = $line }
    }
    return ''
}

function Get-ReceiptWithoutNav {
    param([Parameter(Mandatory = $true)][string]$Path)
    $on = $false
    $kept = New-Object Collections.Generic.List[string]
    foreach ($raw in [IO.File]::ReadAllLines($Path)) {
        $line = $raw.TrimEnd("`r")
        if ($line -ceq '<!-- nightshift:nav -->') { $on = $true; continue }
        if ($line -ceq '<!-- /nightshift:nav -->') { $on = $false; continue }
        if ($on) { continue }
        $kept.Add($line)
    }
    return ($kept -join "`n")
}

function Join-ReceiptNav {
    param([Parameter(Mandatory = $true)][string[]]$Parts)
    $sep = ' ' + [string][char]0x00B7 + ' '
    return ($Parts -join $sep)
}

function Test-ReceiptTime {
    param([Parameter(Mandatory = $true)][string]$Path)
    $limit = [datetime]::Parse('2026-09-24T01:02:00Z', [Globalization.CultureInfo]::InvariantCulture,
        [Globalization.DateTimeStyles]::AdjustToUniversal)
    return ([IO.File]::GetLastWriteTimeUtc($Path) -lt $limit)
}

$navRoot = Join-Path ([IO.Path]::GetTempPath()) ("ns-receipt-nav-" + [guid]::NewGuid().ToString('N'))
try {
    $left = [string][char]0x2190
    $right = [string][char]0x2192
    $indexLink = '[Index](./README.md)'
    $morning = 'morning-2026-09-09-aaa.md'
    $old = [datetime]::Parse('2026-09-24T01:01:00Z', [Globalization.CultureInfo]::InvariantCulture,
        [Globalization.DateTimeStyles]::AdjustToUniversal)
    $w = Join-Path $navRoot 'chain'
    $ns = Join-Path $w '.nightshift'
    $receipts = Join-Path $ns 'receipts'
    $null = New-Item -ItemType Directory -Path $receipts -Force
    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'),
        "Date: 2026-09-09`n`n## Items`n- [ ] **1. First.**`n- [ ] **2. Second.**`n- [ ] **3. Third.**`n")
    $first = Join-Path $receipts '1-first.md'
    $second = Join-Path $receipts '2-second.md'
    $third = Join-Path $receipts '3-third.md'
    [IO.File]::WriteAllText($first, "# 1. First.`n`nFirst stays.`n")
    [IO.File]::WriteAllText($second, "# 2. Second.`n`nSecond stays.`n")
    [IO.File]::WriteAllText($third, "# 3. Third.`n`nThird stays.`n")
    [IO.File]::WriteAllText((Join-Path $receipts $morning), "# Morning`n")
    foreach ($path in @($first, $second, $third)) { [IO.File]::SetLastWriteTimeUtc($path, $old) }
    $armed = Get-NSLayoutPath $ns 'armed'
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $armed) -Force
    [IO.File]::WriteAllText($armed, '')
    Write-NSReceiptsIndex $w

    $firstLine = Join-ReceiptNav @($indexLink, ('[next item ' + $right + '](./2-second.md)'),
        ('[Morning page](./' + $morning + ')'))
    $secondLine = Join-ReceiptNav @($indexLink, ('[' + $left + ' previous item](./1-first.md)'),
        ('[next item ' + $right + '](./3-third.md)'), ('[Morning page](./' + $morning + ')'))
    $thirdLine = Join-ReceiptNav @($indexLink, ('[' + $left + ' previous item](./2-second.md)'),
        ('[Morning page](./' + $morning + ')'))
    $firstRows = [IO.File]::ReadAllLines($first)
    Expect-True ((Get-ReceiptNavLine $first) -ceq $firstLine) 'the first receipt links the next item and the morning page'
    Expect-True (-not (Get-ReceiptNavLine $first).Contains($left)) 'the first receipt has no previous item'
    Expect-True ($firstRows[0] -ceq '# 1. First.' -and $firstRows[1] -ceq '' -and
        $firstRows[2] -ceq '<!-- nightshift:nav -->' -and $firstRows[4] -ceq '<!-- /nightshift:nav -->') `
        'the line sits directly under the heading'
    Expect-True ((Get-ReceiptNavLine $second) -ceq $secondLine) 'the middle receipt links both neighbours'
    Expect-True ((Get-ReceiptNavLine $third) -ceq $thirdLine) 'the last receipt links the previous item and the morning page'
    Expect-True (-not (Get-ReceiptNavLine $third).Contains($right)) 'the last receipt has no next item'
    Expect-True ((Get-ReceiptWithoutNav $first).Contains('First stays.')) 'the first receipt keeps its narrative'
    Expect-True ((Test-ReceiptTime $first) -and (Test-ReceiptTime $second) -and (Test-ReceiptTime $third)) `
        'writing the links keeps each receipt''s time'

    $firstBytes = [IO.File]::ReadAllBytes($first)
    $secondBytes = [IO.File]::ReadAllBytes($second)
    $thirdBytes = [IO.File]::ReadAllBytes($third)
    Write-NSReceiptsIndex $w
    Expect-True (([Convert]::ToBase64String($firstBytes)) -ceq ([Convert]::ToBase64String([IO.File]::ReadAllBytes($first)))) `
        'a second index write leaves the first receipt unchanged'
    Expect-True (([Convert]::ToBase64String($secondBytes)) -ceq ([Convert]::ToBase64String([IO.File]::ReadAllBytes($second)))) `
        'a second index write leaves the middle receipt unchanged'
    Expect-True (([Convert]::ToBase64String($thirdBytes)) -ceq ([Convert]::ToBase64String([IO.File]::ReadAllBytes($third)))) `
        'a second index write leaves the last receipt unchanged'
    Expect-True ((Test-ReceiptTime $first) -and (Test-ReceiptTime $second) -and (Test-ReceiptTime $third)) `
        'an unchanged line does not move the receipt''s time'

    Add-NSReceiptSession $second '2. Second.' '-' '100' '200' '100' '1' '2' 'ticked' 'cw=0 cr=0 rea=0 paused=0'
    $redrawn = [IO.File]::ReadAllText($second)
    $closeAt = $redrawn.IndexOf('<!-- /nightshift:nav -->')
    $usageAt = $redrawn.IndexOf('<!-- usage -->')
    Expect-True ((Get-ReceiptNavLine $second) -ceq $secondLine) 'redrawing usage keeps the navigation line'
    Expect-True ($closeAt -ge 0 -and $usageAt -gt $closeAt) 'the usage section follows the navigation line'
    Expect-True ($redrawn.Contains('Second stays.')) 'redrawing usage keeps the narrative'
    $model = @(Get-NSReceiptModelLines $second) -join "`n"
    Expect-True ($model.Contains('Second stays.')) 'the narrative is still the model''s text'
    Expect-True (-not $model.Contains('README.md')) 'the navigation line is not the model''s text'
    Expect-True (Test-ReceiptTime $second) 'redrawing usage keeps the receipt''s time'
    $secondBytes = [IO.File]::ReadAllBytes($second)
    $thirdBody = Get-ReceiptWithoutNav $third

    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'),
        "Date: 2026-09-09`n`n## Items`n- [ ] **1. First.**`n- [ ] **2. Second.**`n- [ ] **3. Third.**`n- [ ] **4. Fourth.**`n")
    $fourth = Join-Path $receipts '4-fourth.md'
    [IO.File]::WriteAllText($fourth, "# 4. Fourth.`n`nFourth stays.`n")
    Write-NSReceiptsIndex $w
    $thirdJoined = Join-ReceiptNav @($indexLink, ('[' + $left + ' previous item](./2-second.md)'),
        ('[next item ' + $right + '](./4-fourth.md)'), ('[Morning page](./' + $morning + ')'))
    $fourthLine = Join-ReceiptNav @($indexLink, ('[' + $left + ' previous item](./3-third.md)'),
        ('[Morning page](./' + $morning + ')'))
    Expect-True (([Convert]::ToBase64String($firstBytes)) -ceq ([Convert]::ToBase64String([IO.File]::ReadAllBytes($first)))) `
        'a new later receipt leaves the first receipt unchanged'
    Expect-True (([Convert]::ToBase64String($secondBytes)) -ceq ([Convert]::ToBase64String([IO.File]::ReadAllBytes($second)))) `
        'a new later receipt leaves the middle receipt unchanged'
    Expect-True ((Get-ReceiptWithoutNav $third) -ceq $thirdBody) 'only the changed navigation line is rewritten'
    Expect-True ((Get-ReceiptNavLine $third) -ceq $thirdJoined) 'the former last receipt links the new one'
    Expect-True ((Get-ReceiptNavLine $fourth) -ceq $fourthLine) 'the new receipt links the one before it'
    Expect-True (-not (Get-ReceiptNavLine $fourth).Contains($right)) 'the new last receipt has no next item'
    Expect-True ((Test-ReceiptTime $first) -and (Test-ReceiptTime $second) -and (Test-ReceiptTime $third)) `
        'updating a neighbour keeps the receipt''s time'
    Expect-True ((Test-Path -LiteralPath (Join-Path $receipts 'README.md') -PathType Leaf) -and
        (Test-Path -LiteralPath $second -PathType Leaf) -and (Test-Path -LiteralPath $fourth -PathType Leaf) -and
        (Test-Path -LiteralPath (Join-Path $receipts $morning) -PathType Leaf)) `
        'each link names a file beside the receipt'

    # A receipt that appears later joins the chain, and a missing morning page is left off the line.
    $tick = Join-Path $navRoot 'tick'
    $tickNs = Join-Path $tick '.nightshift'
    $tickReceipts = Join-Path $tickNs 'receipts'
    $null = New-Item -ItemType Directory -Path $tickReceipts -Force
    [IO.File]::WriteAllText((Join-Path $tickNs 'punch-list.md'),
        "## Items`n- [ ] **1. First.**`n- [x] **2. Second.**`n")
    $kept = Join-Path $tickReceipts '1-first.md'
    [IO.File]::WriteAllText($kept, "# 1. First.`n`nKept.`n")
    [IO.File]::SetLastWriteTimeUtc($kept, $old)
    $tickArmed = Get-NSLayoutPath $tickNs 'armed'
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $tickArmed) -Force
    [IO.File]::WriteAllText($tickArmed, '')
    Write-NSReceiptsIndex $tick
    Expect-True ((Get-ReceiptNavLine $kept) -ceq $indexLink) 'with no neighbour file the line names only the index'
    Expect-True (-not (Get-ReceiptNavLine $kept).Contains('Morning page')) 'a missing morning page is left off the line'
    $keptBody = Get-ReceiptWithoutNav $kept
    $arrived = Join-Path $tickReceipts '2-second.md'
    [IO.File]::WriteAllText($arrived, "# 2. Second.`n`nArrived.`n")
    Write-NSReceiptsIndex $tick
    $keptNext = Join-ReceiptNav @($indexLink, ('[next item ' + $right + '](./2-second.md)'))
    $arrivedLine = Join-ReceiptNav @($indexLink, ('[' + $left + ' previous item](./1-first.md)'))
    Expect-True ((Get-ReceiptNavLine $kept) -ceq $keptNext) 'a new receipt updates the link before it'
    Expect-True ((Get-ReceiptWithoutNav $kept) -ceq $keptBody) 'adding that link leaves the rest of the receipt'
    Expect-True (Test-ReceiptTime $kept) 'adding that link keeps the receipt''s time'
    Expect-True ((Get-ReceiptNavLine $arrived) -ceq $arrivedLine) 'the new receipt links the one before it'
    Expect-True (-not (Get-ReceiptNavLine $arrived).Contains($right)) 'the new receipt has no next item'
    Expect-True ((Test-Path -LiteralPath (Join-Path $tickReceipts 'README.md') -PathType Leaf) -and
        (Test-Path -LiteralPath $kept -PathType Leaf) -and (Test-Path -LiteralPath $arrived -PathType Leaf)) `
        'the updated links name files beside the receipt'
}
finally {
    Remove-Item -LiteralPath $navRoot -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "receipts-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'receipts-logic passed'
exit 0
