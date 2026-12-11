function Invoke-NSMorningReceiptCommand {
    param(
        [AllowEmptyString()][string]$Project = '',
        [AllowEmptyString()][string]$View = '',
        [AllowEmptyString()][string]$Out = ''
    )
    if ([string]::IsNullOrEmpty($Project)) { return (Write-NSMorningReceiptUsage) }
    $view = $View
    if ([string]::IsNullOrEmpty($view)) { $view = 'owner' }
    if (-not ($script:NSReceiptViewNames -ccontains $view)) { return (Write-NSMorningReceiptUsage) }
    try {
        $text = Get-NSMorningReceipt -Workspace $Project -View $view -Out $Out
        if ([string]::IsNullOrEmpty($Out)) {
            [Console]::Out.Write($text)
            return 0
        }
        Write-NSEvidenceOut (Get-NSAbsolutePath $Out)
        return 0
    }
    catch [ApplicationException] {
        Write-NSEvidenceError $_.Exception.Message
        return 2
    }
}



# ---------------------------------------------------------------- the punch list, one item at a
# time
#
# Twin of lib/state.sh's ns_punch_* readers and runtime/punch-list.sh. Same bounded rule for what
# an item is, same two digests, same bytes out.

# Get-NSPunchLines <punch-list> - the file as lines, with line endings already flattened. Both
# digests are a property of what the list says, never of how the filesystem it sits on ends a line.
function Get-NSPunchLines {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf)) { return @() }
    $text = ''
    try { $text = [IO.File]::ReadAllText($PunchList, $script:NSUtf8NoBom) }
    catch { return @() }
    if ([string]::IsNullOrEmpty($text)) { return @() }
    # A file ending in a newline splits to a trailing empty element; awk never prints that line.
    $text = $text -creplace '(\r\n|\n|\r)\z', ''
    return @($text -split "`r`n|`n|`r")
}

# Get-NSPunchGates <punch-list> - the gates block verbatim, heading included. Never digested and
# always reprinted: the owner may change it mid-shift by design.
function Get-NSPunchGates {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $out = New-Object Collections.Generic.List[string]
    $on = $false
    foreach ($line in (Get-NSPunchLines $PunchList)) {
        if ($line -cmatch '^## Gates[ \t]*$') { $on = $true; $out.Add($line); continue }
        if (-not $on) { continue }
        if ($line -cmatch '^## ') { break }
        $out.Add($line)
    }
    return $out.ToArray()
}

# Get-NSPunchGateCommands <punch-list> - the gates block's commands from its ``- `command` ``
# bullets, in the order written. Twin of ns_punch_gate_commands.
function Get-NSPunchGateCommands {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $out = New-Object Collections.Generic.List[string]
    foreach ($line in (Get-NSPunchGates $PunchList)) {
        if ($line -cmatch '^[ \t]*- `(.*)`[ \t]*$') { $out.Add($Matches[1]) }
    }
    return $out.ToArray()
}

# Get-NSPunchItemsSection <punch-list> - the lines under `## Items`, up to the next top-level
# heading.
function Get-NSPunchItemsSection {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $out = New-Object Collections.Generic.List[string]
    $on = $false
    foreach ($line in (Get-NSPunchLines $PunchList)) {
        if (-not $on) {
            if ($line -cmatch '^##[ \t]*Items[ \t]*$') { $on = $true }
            continue
        }
        if ($line -cmatch '^## ') { break }
        $out.Add($line)
    }
    return $out.ToArray()
}

# Get-NSPunchItem <punch-list> <item> - one item with its sub-bullets, exactly as written. The item
# is named by its whole label, its number (`5`, `P03`), or its id; empty means the first still-open
# one, and the first item that matches wins. An item runs from its checkbox line to the next
# unindented line, so fenced code and nested lists inside it come through whole.
function Get-NSPunchItem {
    param(
        [Parameter(Mandatory = $true)][string]$PunchList,
        [AllowEmptyString()][string]$Id = ''
    )
    $out = New-Object Collections.Generic.List[string]
    $on = $false
    foreach ($line in (Get-NSPunchItemsSection $PunchList)) {
        if (-not $on) {
            if ($line -cnotmatch '^- \[[ xX-]\]') { continue }
            if ([string]::IsNullOrEmpty($Id)) {
                if ($line -cnotmatch '^- \[ \]') { continue }
            }
            else {
                $label = Get-NSItemLabel $line
                if ($label -cne $Id -and (Get-NSItemId $line) -cne $Id -and (Get-NSReceiptNn $label) -cne $Id) { continue }
            }
            $on = $true
            $out.Add($line)
            continue
        }
        # Anything unindented and non-empty is the next item, a heading, or a note: this one ended.
        if (($line -cnotmatch '^[ \t]') -and ($line -cne '')) { break }
        $out.Add($line)
    }
    # The blank lines between this item and the next belong to neither.
    while (($out.Count -gt 0) -and ($out[$out.Count - 1].Trim() -ceq '')) {
        $out.RemoveAt($out.Count - 1)
    }
    return $out.ToArray()
}

# Get-NSPunchContract <punch-list> - everything above `## Items` except the gates block: the shift
# contract the owner wrote and nobody may edit while a shift is armed.
function Get-NSPunchContract {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $out = New-Object Collections.Generic.List[string]
    $skip = $false
    foreach ($line in (Get-NSPunchLines $PunchList)) {
        if ($line -cmatch '^## Items[ \t]*$') { break }
        if ($line -cmatch '^## Gates[ \t]*$') { $skip = $true; continue }
        if ($skip -and ($line -cmatch '^## ')) { $skip = $false }
        if ($skip) { continue }
        $out.Add($line)
    }
    return $out.ToArray()
}

# Get-NSPunchItemsNormalised <punch-list> - every item line and sub-bullet with the checkbox state
# flattened, so ticking a box changes nothing and rewording, deleting or inserting an item changes
# everything. Closing an item as stopped is the other permitted move: its `[-]` is
# flattened like a tick, and the `Stopped:` sub-bullet it adds is left out. Mirrors ns_punch_items_normalised.
function Get-NSPunchItemsNormalised {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $out = New-Object Collections.Generic.List[string]
    foreach ($line in (Get-NSPunchItemsSection $PunchList)) {
        if ($line -cmatch '^[ \t]+-[ \t]+Stopped:') { continue }
        $out.Add(($line -creplace '^- \[[xX-]\]', '- [ ]'))
    }
    return $out.ToArray()
}

# Get-NSPunchDigest <lines> - the same 64 lowercase hex characters the POSIX side produces: each
# line terminated with a single newline, UTF-8, no byte-order mark.
function Get-NSPunchDigest {
    param([AllowNull()][AllowEmptyCollection()][string[]]$Lines)
    $text = ''
    if (($null -ne $Lines) -and ($Lines.Count -gt 0)) {
        $text = [string]::Join("`n", $Lines) + "`n"
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $bytes = $sha.ComputeHash((New-Object Text.UTF8Encoding($false)).GetBytes($text))
    }
    finally {
        $sha.Dispose()
    }
    return ([BitConverter]::ToString($bytes)).Replace('-', '').ToLowerInvariant()
}

# Test-NSContractAllowsHelpers <punch-list> - whether the contract, outside HTML comments, names
# helpers. Mirrors ns_contract_allows_helpers.
function Test-NSContractAllowsHelpers {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $inComment = $false
    foreach ($line in (Get-NSPunchContract $PunchList)) {
        if ($line.Contains('<!--')) { $inComment = $true }
        if (-not $inComment -and $line -match 'helper') { return $true }
        if ($line.Contains('-->')) { $inComment = $false }
    }
    return $false
}

function Get-NSPunchContractDigest {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    return (Get-NSPunchDigest (Get-NSPunchContract $PunchList))
}

function Get-NSPunchItemsDigest {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    return (Get-NSPunchDigest (Get-NSPunchItemsNormalised $PunchList))
}

# Get-NSPunchListView <punch-list> - the list as the clock-out gate records it, so a later reading
# can name what moved: `contract<TAB><digest>`, then one line per item,
# `item<TAB><key><TAB><label><TAB><text>`. The key is the item's id, or its label when it has none;
# the text is the item and its sub-bullets as Get-NSPunchItemsNormalised has them, lines joined by
# a unit separator and without the blank lines that trail it, so a tick, or the item after it going
# away, changes nothing. Mirrors ns_punch_list_view, byte for byte.
function Get-NSPunchListView {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $out = New-Object Collections.Generic.List[string]
    $out.Add("contract`t" + (Get-NSPunchContractDigest $PunchList))
    $key = ''
    $label = ''
    $text = ''
    $unit = [string][char]0x1F
    $trailing = '(\x1F[ \t\r\n\f\v]*)+$'
    foreach ($line in (Get-NSPunchItemsNormalised $PunchList)) {
        if ($line -cmatch '^- \[[ xX-]\]') {
            if ($key.Length -gt 0) { $out.Add("item`t$key`t$label`t" + ($text -creplace $trailing, '')) }
            $label = (Get-NSItemLabel $line).Replace("`t", ' ')
            $key = Get-NSItemId $line
            if ($key.Length -eq 0) { $key = $label }
            $text = ($line -creplace $script:NSItemIdPattern, '').Replace("`t", ' ')
            continue
        }
        if ($key.Length -gt 0) { $text = $text + $unit + $line.Replace("`t", ' ') }
    }
    if ($key.Length -gt 0) { $out.Add("item`t$key`t$label`t" + ($text -creplace $trailing, '')) }
    return $out.ToArray()
}

# Get-NSPunchListChanges <earlier-view> <later-view> - what moved between two views, one change per
# line: `contract`, `added<TAB><label>`, `removed<TAB><label>` or `reworded<TAB><label>`, items in
# the later list's order, then the removed ones. An item is the same item by its key, or by its
# label when its id was added or dropped. Mirrors ns_punch_list_changes.
function Get-NSPunchListChanges {
    param([AllowEmptyCollection()][string[]]$Before, [AllowEmptyCollection()][string[]]$After)
    $beforeContract = ''
    $beforeText = @{}
    $beforeLabel = @{}
    $byLabel = @{}
    $order = New-Object Collections.Generic.List[string]
    foreach ($row in @($Before)) {
        $f = $row.Split("`t")
        if ($f[0] -ceq 'contract') { $beforeContract = $f[1] }
        elseif ($f[0] -ceq 'item' -and $f.Count -ge 4) {
            $beforeText[$f[1]] = $f[3]
            $beforeLabel[$f[1]] = $f[2]
            $order.Add($f[1])
            if (-not $byLabel.ContainsKey($f[2])) { $byLabel[$f[2]] = $f[1] }
        }
    }
    $out = New-Object Collections.Generic.List[string]
    $seen = @{}
    foreach ($row in @($After)) {
        $f = $row.Split("`t")
        if ($f[0] -ceq 'contract') {
            if ($beforeContract.Length -gt 0 -and $f[1] -cne $beforeContract) { $out.Add('contract') }
        }
        elseif ($f[0] -ceq 'item' -and $f.Count -ge 4) {
            $key = $f[1]
            if (-not $beforeText.ContainsKey($key) -and $byLabel.ContainsKey($f[2]) -and -not $seen.ContainsKey($byLabel[$f[2]])) {
                $key = $byLabel[$f[2]]
            }
            if (-not $beforeText.ContainsKey($key)) { $out.Add("added`t" + $f[2]); continue }
            $seen[$key] = $true
            if ($beforeText[$key] -cne $f[3]) { $out.Add("reworded`t" + $f[2]) }
        }
    }
    foreach ($key in $order) {
        if (-not $seen.ContainsKey($key)) { $out.Add("removed`t" + $beforeLabel[$key]) }
    }
    return $out.ToArray()
}

# Invoke-NSPunchListNote <nightshift-dir> <punch-list> - the history of the list during a shift. The
# list is compared with the view last recorded in `list-seen`; every change is named in one
# shift-log line, and the list as it is now becomes the recorded view. Nothing is refused: the owner
# reads how the list moved and judges it. With no view recorded yet the list is recorded and nothing
# is logged. Returns $true when something moved. Mirrors ns_punch_list_note.
function Invoke-NSPunchListNote {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$PunchList
    )
    $seen = Get-NSLayoutPath $NightshiftDir 'list-seen'
    if (Test-NSReparsePoint $seen) { return $false }
    $hadSeen = Test-Path -LiteralPath $seen -PathType Leaf
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf) -or (Test-NSReparsePoint $PunchList)) {
        if (-not $hadSeen) { return $false }
        Remove-Item -LiteralPath $seen -Force
        Write-NSShiftEndLog $NightshiftDir 'punch list changed: the punch list is gone'
        return $true
    }
    $now = Get-NSPunchListView $PunchList
    $changes = @()
    if ($hadSeen) {
        $before = [IO.File]::ReadAllLines($seen, $script:NSUtf8NoBom)
        $changes = @(Get-NSPunchListChanges $before $now)
    }
    $dir = Split-Path -Parent $seen
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { $null = New-Item -ItemType Directory -Force -Path $dir }
    [IO.File]::WriteAllText($seen, (($now -join "`n") + "`n"), $script:NSUtf8NoBom)
    if ($changes.Count -eq 0) { return $false }
    $parts = New-Object Collections.Generic.List[string]
    foreach ($change in $changes) {
        $f = $change.Split("`t")
        if ($f[0] -ceq 'contract') { $parts.Add('the contract above ## Items changed') }
        else { $parts.Add($f[0] + ' "' + $f[1] + '"') }
    }
    Write-NSShiftEndLog $NightshiftDir ('punch list changed: ' + ($parts -join '; '))
    return $true
}

# Get-NSGateListFingerprint <punch-list> - one digest of the contract and every item, ticks aside.
# Mirrors ns_gate_list_fingerprint.
function Get-NSGateListFingerprint {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf)) { return '' }
    return (Get-NSPunchDigest (Get-NSPunchListView $PunchList))
}

# Invoke-NSPunchListCommand - runtime/windows/punch-list.ps1's whole body.
function Invoke-NSPunchListCommand {
    param(
        [Parameter(Mandatory = $true)][string]$Project,
        [Parameter(Mandatory = $true)][ValidateSet('next', 'item')][string]$Verb,
        [AllowEmptyString()][string]$Id = ''
    )
    $workspace = Resolve-NSWorkspaceRoot $Project
    if ([string]::IsNullOrEmpty($workspace)) {
        [Console]::Error.WriteLine('punch-list: invalid .nightshift-link - Nightshift will not guess a workspace')
        return 2
    }
    $punch = Get-NSLayoutPath (Join-Path $workspace '.nightshift') 'punch-list'
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf)) {
        [Console]::Error.WriteLine('punch-list: no punch list at ' + $punch)
        return 2
    }

    foreach ($line in @(Get-NSPunchGates $punch)) { [Console]::Out.WriteLine($line) }

    $body = @(Get-NSPunchItem -PunchList $punch -Id $(if ($Verb -ceq 'next') { '' } else { $Id }))
    if ($body.Count -eq 0) {
        if ($Verb -ceq 'item') {
            [Console]::Error.WriteLine('punch-list: no item ' + $Id + ' in ' + $punch)
            return 2
        }
        [Console]::Out.WriteLine('none')
        return 0
    }
    foreach ($line in $body) { [Console]::Out.WriteLine($line) }
    return 0
}


# ---------------------------------------------------------------- preflight explanations
#
# Twin of ns_explain_* in lib/state.sh, reading the same lib/preflight-explain.txt. One copy of the
# text, so the two hosts cannot word the same verdict differently.

# Get-NSExplainLines <file> <kind> <topic> - the records of that kind for that topic, in file
# order. A topic with no record returns nothing, which is not an error.
function Get-NSExplainLines {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Kind,
        [Parameter(Mandatory = $true)][string]$Topic
    )
    $out = New-Object 'System.Collections.Generic.List[string]'
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $out.ToArray() }
    $text = ''
    try { $text = [IO.File]::ReadAllText($Path, $script:NSUtf8NoBom) }
    catch { return $out.ToArray() }
    foreach ($line in ($text -split "`r`n|`n|`r")) {
        if ($line.StartsWith('#')) { continue }
        $fields = $line -split "`t"
        if ($fields.Count -lt 3) { continue }
        if (($fields[0] -ceq $Kind) -and ($fields[1] -ceq $Topic)) { $out.Add($fields[2]) }
    }
    return $out.ToArray()
}

# Get-NSExplainTopic <verdict text> - the first word, which every verdict leads with.
function Get-NSExplainTopic {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text)
    $space = $Text.IndexOf(' ')
    if ($space -lt 0) { return $Text }
    return $Text.Substring(0, $space)
}

# ---------------------------------------------------------------- the facts Status renders
#
# Twins of the ns_status_* readers in lib/state.sh. Bounded readers, never Markdown parsers: each
# takes the first line of an entry under the shape the file already has, so a file the owner has
# written prose into still yields facts rather than a guess.

function Get-NSStatusFileLines {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return @() }
    if (Test-NSReparsePoint $Path) { return @() }
    try { return @([IO.File]::ReadAllText($Path, $script:NSUtf8NoBom) -split "`r`n|`n|`r") }
    catch { return @() }
}

# Get-NSStatusOpenTitle <punch-list> - the title of the first still-open item, without its checkbox
# or bold markers.
function Get-NSStatusOpenTitle {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $item = @(Get-NSPunchItem -PunchList $PunchList -Id '')
    if ($item.Count -eq 0) { return '' }
    $title = $item[0] -creplace $script:NSItemIdPattern, ''
    $title = $title -creplace '^- \[[ xX-]\][ \t]*', ''
    $title = $title -creplace '\*\*', ''
    return $title.TrimEnd()
}

# Get-NSStatusEntryTitles <file> <max> - the first line of each top-level `- ` entry. Used for the
# parking lot and the snag log, which share that shape.
function Get-NSStatusEntryTitles {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [int]$Max = 0
    )
    $out = New-Object 'System.Collections.Generic.List[string]'
    foreach ($line in (Get-NSStatusFileLines $Path)) {
        if ($line.StartsWith('Filed:') -or $line.StartsWith('- Filed:')) { continue }
        if (-not $line.StartsWith('- ')) { continue }
        $entry = ($line.Substring(2) -creplace '\*\*', '').TrimEnd()
        if ($entry.Length -gt 100) { $entry = $entry.Substring(0, 97) + '...' }
        $out.Add($entry)
    }
    if (($Max -gt 0) -and ($out.Count -gt $Max)) {
        return @($out.GetRange($out.Count - $Max, $Max).ToArray())
    }
    return $out.ToArray()
}

function Get-NSStatusEntryCount {
    param([Parameter(Mandatory = $true)][string]$Path)
    $n = 0
    foreach ($line in (Get-NSStatusFileLines $Path)) {
        if ($line.StartsWith('Filed:') -or $line.StartsWith('- Filed:')) { continue }
        if ($line.StartsWith('- ')) { $n++ }
    }
    return $n
}

# The map ships as a commented-out template. A template heading is not an opportunity.
function Get-NSStatusOpportunityCounts {
    param([Parameter(Mandatory = $true)][string]$Path)
    $counts = @{ candidate = 0; building = 0; shipped = 0; rejected = 0; parked = 0 }
    $comment = $false
    foreach ($line in (Get-NSStatusFileLines $Path)) {
        if ($line -clike '*<!--*') { $comment = $true }
        if ($line -clike '*-->*') { $comment = $false; continue }
        if ($comment) { continue }
        if ($line -cmatch '^[ \t]*Status:[ \t]*([A-Za-z]+)') {
            $state = $Matches[1].ToLowerInvariant()
            if ($counts.ContainsKey($state)) { $counts[$state]++ }
        }
    }
    return ('candidate=' + $counts.candidate + ' building=' + $counts.building +
        ' shipped=' + $counts.shipped + ' rejected=' + $counts.rejected +
        ' parked=' + $counts.parked)
}

# Get-NSStatusBuilding <map> - `<key>`tab`<value>` for the building entry's title, phase, next
# action and remaining verification. Nothing when none is building.
function Get-NSStatusBuilding {
    param([Parameter(Mandatory = $true)][string]$Path)
    $out = New-Object 'System.Collections.Generic.List[string]'
    $comment = $false
    $title = ''
    $building = $false
    $found = $false
    foreach ($line in (Get-NSStatusFileLines $Path)) {
        if ($line -clike '*<!--*') { $comment = $true }
        if ($line -clike '*-->*') { $comment = $false; continue }
        if ($comment) { continue }
        if ($line -cmatch '^#{2,}[ \t]') {
            if ($found) { break }
            $title = ($line -creplace '^#+[ \t]*', '') -creplace '\*\*', ''
            $building = $false
            continue
        }
        if ($line -cmatch '^[ \t]*Status:[ \t]*building') {
            $building = $true
            $found = $true
            $out.Add("title`t" + $title)
            continue
        }
        if ($building -and ($line -cmatch '^[ \t]*(Phase|Next|Verify remaining):[ \t]*(.*)$')) {
            $out.Add($Matches[1].ToLowerInvariant() + "`t" + $Matches[2])
        }
    }
    return $out.ToArray()
}

function Get-NSStatusStopReason {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $lines = @(Get-NSStatusFileLines (Get-NSLayoutPath $NightshiftDir 'stop'))
    if ($lines.Count -eq 0) { return '' }
    return $lines[0]
}

# A transition is a line whose SUBJECT is the shift changing hands. Matching the words anywhere
# would catch an item summary that merely mentions one.
function Get-NSStatusTransitions {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [int]$Max = 3
    )
    $out = New-Object 'System.Collections.Generic.List[string]'
    foreach ($raw in (Get-NSStatusFileLines $Path)) {
        $line = $raw -creplace '^-[ \t]*', ''
        $line = $line -creplace '^[0-9][0-9:TZ .+-]*', ''
        # A local stamp carries its UTC offset in words; it is part of the preamble too.
        $line = $line -creplace '^\(UTC[+-][0-9]{2}:[0-9]{2}\)[ \t.-]*', ''
        $line = $line -creplace "^$([char]0x00B7)[ \t]*", ''
        if ($line -inotmatch '^(watchman|the watchman|shift started|shift ended|the session ended|revived|host change)') { continue }
        if ($line.Length -gt 120) { $line = $line.Substring(0, 117) + '...' }
        $out.Add($line)
    }
    if (($Max -gt 0) -and ($out.Count -gt $Max)) {
        return @($out.GetRange($out.Count - $Max, $Max).ToArray())
    }
    return $out.ToArray()
}

# The clock is read once, here, rather than in the skill.
function Get-NSStatusDeadlineRemaining {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $lines = @(Get-NSStatusFileLines (Get-NSLayoutPath $NightshiftDir 'deadline'))
    if ($lines.Count -eq 0) { return '' }
    $epoch = 0
    if (-not [long]::TryParse($lines[0].Trim(), [ref]$epoch)) { return '' }
    $now = Get-NSUnixTime
    if ($epoch -le $now) { return 'passed' }
    $left = $epoch - $now
    return ('{0}h{1:00}m remaining' -f [int][math]::Floor($left / 3600), [int][math]::Floor(($left % 3600) / 60))
}
# Write-NSStatusReport <workspace> - the same facts the POSIX helper prints, in the same order.
#
# It writes to the console rather than the pipeline. A function that both prints and returns cannot
# be called as an expression: `exit (Write-NSStatusReport ...)` captured every line as the value of
# that expression and the owner saw an empty response with exit 0.
# Get-NSStatusRunState <state-dir> - state of the selected run.
function Get-NSStatusRunState {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if (Test-NSPathEntry (Get-NSLayoutPath $NightshiftDir 'stop')) { return 'stopped' }
    if (Test-NSPathEntry (Get-NSLayoutPath $NightshiftDir 'ended')) { return 'ended' }
    if (Test-NSPathEntry (Get-NSLayoutPath $NightshiftDir 'armed')) { return 'armed' }
    return 'not armed'
}

# Get-NSStatusRunSummary <state-dir> <run> - the run's state, open item and deadline.
function Get-NSStatusRunSummary {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Run)
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Run
    try {
        $state = Get-NSStatusRunState $NightshiftDir
        $title = Get-NSStatusOpenTitle (Get-NSLayoutPath $NightshiftDir 'punch-list')
        if ([string]::IsNullOrEmpty($title)) { $title = 'none' }
        $deadline = Get-NSStatusDeadlineRemaining $NightshiftDir
        if ([string]::IsNullOrEmpty($deadline)) { $deadline = 'none (finite list)' }
        return ($state + ', open item ' + $title + ', deadline ' + $deadline)
    }
    finally { $env:NIGHTSHIFT_RUN = $saved }
}

function Write-NSStatusReport {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowEmptyString()][string]$Run = ''
    )

    function Say { param([AllowEmptyString()][string]$Text) [Console]::Out.Write($Text + "`n") }
    # A fact whose value is empty is still a fact: `none` is an answer, a blank line is not.
    function Fact {
        param([string]$Label, [AllowEmptyString()][AllowNull()][string]$Value)
        if ([string]::IsNullOrEmpty($Value)) { $Value = 'none' }
        Say ($Label + ' ' + $Value)
    }

    $ns = Join-Path $Workspace '.nightshift'
    if (-not (Test-Path -LiteralPath $ns -PathType Container)) {
        Say 'Nightshift Status'
        Say ('Nightshift: missing at ' + $Workspace)
        return 0
    }
    # The run this report is about, before any file of one run is resolved; one line per run when
    # the workspace has more than one, and the runs are the report when none is named.
    $runs = @()
    $runChosen = $true
    if (Test-NSLayoutPerRun $ns 'punch-list') {
        $runs = Get-NSLayoutRuns $ns
        $choice = Select-NSRunChoice $ns $Run
        if ($choice.Code -eq 1) { [Console]::Error.WriteLine('status: ' + $choice.Error); return 1 }
        if ($choice.Code -eq 2) { $runChosen = $false }
    }
    function Write-NSRunLines {
        if ($runs.Count -le 1) { return }
        foreach ($name in $runs) { Fact ('run ' + $name) (Get-NSStatusRunSummary $ns $name) }
    }
    if (-not $runChosen) {
        Say 'Nightshift Status'
        Say ('Workspace:   ' + $Workspace)
        Say ('Runs:        ' + $runs.Count)
        Say ''
        Say 'facts'
        $schema = ''
        try { $schema = [string](Get-NSStateVersion $Workspace) } catch { $schema = '' }
        Fact 'schema' $schema
        Write-NSRunLines
        Fact 'run' 'none named (name one with --run for its facts)'
        return 0
    }
    $punch = Get-NSLayoutPath $ns 'punch-list'
    $open = 0; $ticked = 0; $stopped = 0
    if (Test-NSPathEntry $punch) {
        $counts = Get-NSBoxCounts $punch
        $open = [int]$counts.Open
        $ticked = [int]$counts.Ticked
        $stopped = [int]$counts.Stopped
    }
    $armed = Test-NSPathEntry (Get-NSLayoutPath $ns 'armed')
    $watch = 0
    try { $watch = [int](Get-NSRule $Workspace 'watchMinutes' '') } catch { $watch = 0 }

    Say 'Nightshift Status'
    Say ('Workspace:   ' + $Workspace)
    Say ('Shift:       ' + ($(if ($armed) { 'armed' } else { 'not armed' })))
    Say ('Items:       open=' + $open + ' ticked=' + $ticked + $(if ($stopped -gt 0) { ' stopped=' + $stopped } else { '' }))
    Say ('evidence:    ' + (Get-NSEvidenceCountSummary $Workspace))
    if (Test-NSPlanRoomOpen $ns) {
        $planBound = Get-NSPlanRoomLine $ns 1
        Say ('Plan room:   open, ' + $(if ($planBound.Length -gt 0) { 'bound to conversation ' + $planBound } else { 'waiting for its conversation' }))
    }
    Say ('liveness:    ' + (Get-NSStatusLiveness $Workspace $watch))
    $idleLine = Get-NSIdleStatusSentence (Join-Path $Workspace '.nightshift')
    if (-not [string]::IsNullOrEmpty($idleLine)) { Say $idleLine }
    $activity = Get-NSStatusLastActivity $Workspace
    Say ('last activity: ' + ($(if ($activity.Length -gt 0) { $activity } else { 'none' })))
    Say ('last checkpoint: ' + (Get-NSGateCheckpointToken $Workspace))
    Say ('stall attempts: ' + (Get-NSStatusStallAttempts $Workspace))

    # The facts, derived here rather than by hand in the skill. One per line, stable label first,
    # so the model renders them rather than recomputing them.
    Say ''
    Say 'facts'
    $schema = ''
    try { $schema = [string](Get-NSStateVersion $Workspace) } catch { $schema = '' }
    Fact 'schema' $schema
    Write-NSRunLines
    if ($runs.Count -gt 1) { Fact 'run' ([string]$env:NIGHTSHIFT_RUN) }

    # Unarmed with work still open is the one state that reads wrong at a glance: a punch list
    # nobody is holding is a to-do file, and only Start makes it a shift.
    if ((-not $armed) -and ($open -gt 0)) {
        Fact 'armed' 'no (the punch list is a to-do file, not a shift; Start begins one)'
    }
    else {
        Fact 'armed' $(if ($armed) { 'yes' } else { 'no' })
    }

    Fact 'open item' (Get-NSStatusOpenTitle $punch)
    $parking = Get-NSParkingEntries $ns
    if ([string]::IsNullOrEmpty($parking)) {
        try { $parking = Get-NSLayoutPath $ns 'parking-lot' } catch { $parking = '' }
    }
    $openParked = New-Object 'System.Collections.Generic.List[string]'
    if (-not [string]::IsNullOrEmpty($parking)) {
        foreach ($line in (Get-NSOpenEntries $parking $script:NSReviewDispositions)) {
            if ($line.StartsWith('- ')) { $line = $line.Substring(2) }
            $line = ($line -creplace '\*\*', '').TrimEnd()
            if ([string]::IsNullOrEmpty($line)) { continue }
            if ($line.Length -gt 100) { $line = $line.Substring(0, 97) + '...' }
            $openParked.Add($line)
        }
    }
    Fact 'parked' ([string]$openParked.Count)
    foreach ($entry in $openParked) { Fact 'parked entry' $entry }

    $drafts = 0
    try { $drafts = [int](Get-NSOpenDrafts (Get-NSLayoutPath $ns 'drafting-table')) } catch { $drafts = 0 }
    $orders = 0
    try { $orders = [int](Get-NSOpenBoxesInFile (Get-NSLayoutPath $ns 'work-orders')) } catch { $orders = 0 }
    # With approved work open, staged work is informational and nothing else: Start works the punch
    # list exactly as the owner left it.
    $plans = 0
    try { $plans = (Get-NSPlanList $ns).Count } catch { $plans = 0 }
    $staged = 'drafts=' + $drafts + ' orders=' + $orders + ' plans=' + $plans
    if ($open -gt 0) { $staged += ' (informational while items are open)' }
    Fact 'staged' $staged

    foreach ($entry in (Get-NSStatusEntryTitles (Get-NSLayoutPath $ns 'snag-log') 3)) {
        if (-not [string]::IsNullOrEmpty($entry)) { Fact 'snag' $entry }
    }

    Fact 'opportunities' (Get-NSStatusOpportunityCounts (Get-NSLayoutPath $ns 'opportunity-map'))
    foreach ($row in (Get-NSStatusBuilding (Get-NSLayoutPath $ns 'opportunity-map'))) {
        $fields = $row -split "`t", 2
        if ($fields.Count -eq 2) { Fact ('building ' + $fields[0]) $fields[1] }
    }

    $deadline = Get-NSStatusDeadlineRemaining $ns
    if ([string]::IsNullOrEmpty($deadline)) { $deadline = 'none (finite list)' }
    Fact 'deadline' $deadline

    if (Test-NSPathEntry (Get-NSLayoutPath $ns 'stop')) {
        $reason = Get-NSStatusStopReason $ns
        Fact 'stop' ('present' + $(if ([string]::IsNullOrEmpty($reason)) { '' } else { ' (' + $reason + ')' }))
    }
    else {
        Fact 'stop' 'absent'
    }
    Fact 'session' $(if (Test-NSPathEntry (Get-NSLayoutPath $ns 'session')) { 'bound' } else { 'none' })
    $lease = 'absent or unowned'
    try { if ($null -ne (Read-NSLease $ns)) { $lease = 'held' } } catch { $lease = 'absent or unowned' }
    Fact 'lease' $lease

    # Whether anything is watching the shift. An armed shift with work left and no live watchman
    # is not revived after a crash or a usage limit; only watchMinutes 0 means that on purpose.
    $watchmanPath = Get-NSLayoutPath $ns 'watchman'
    $watchmanState = 'none'
    if (Test-NSReparsePoint $watchmanPath) {
        $watchmanState = 'not a usable file'
    }
    elseif (Test-Path -LiteralPath $watchmanPath -PathType Leaf) {
        $watchmanOwner = Read-NSWatchmanPidFile $watchmanPath
        $watchmanPid = $watchmanOwner.Pid
        $watchmanStart = $watchmanOwner.Start
        if ($watchmanPid -match '^[0-9]+$') {
            if ((Test-NSRecordedProcess $watchmanPid $watchmanStart) -eq 'Alive') {
                $removed = Get-NSWatchmanRemovedSentence $ns $watchmanPath $watchmanPid 'windows'
                if (-not [string]::IsNullOrEmpty($removed)) { $watchmanState = "running from a removed install (pid $watchmanPid)" }
                else { $watchmanState = "alive (pid $watchmanPid)" }
            }
            else { $watchmanState = "stale (pid $watchmanPid)" }
        }
    }
    # A reason is the last thing a watchman recorded; once that watchman is gone it describes the past.
    $reasonNote = $(if ($watchmanState.StartsWith('alive', [StringComparison]::Ordinal)) { '' } else { '; the watchman that recorded it is not running' })
    if (Test-NSPathEntry (Get-NSLayoutPath $ns 'watch-reason')) {
        $code = ''
        try { $code = [string](Get-NSReasonCode $ns) } catch { $code = '' }
        if ([string]::IsNullOrEmpty($code)) { Fact 'watch reason' 'none' }
        else { Fact 'watch reason' ($code + ' (' + (Get-NSReasonLabel $code) + $reasonNote + ')') }
    }
    else {
        Fact 'watch reason' 'none'
    }

    Fact 'watchman' $watchmanState
    if ($watchmanState.StartsWith('running from a removed install', [StringComparison]::Ordinal)) {
        Fact 'watchman warning' (Get-NSWatchmanRemovedSentence $ns $watchmanPath $watchmanPid 'windows')
    }
    $stuck = ''
    try { $stuck = [string](Get-NSRecoveryStuckSentence $ns) } catch { $stuck = '' }
    if (-not [string]::IsNullOrEmpty($stuck)) {
        Fact 'watchman warning' $stuck
    }
    $watchMinutesRaw = ''
    try { $watchMinutesRaw = [string](Get-NSRule $Workspace 'watchMinutes' ([string]$env:NIGHTSHIFT_WATCH)) } catch { $watchMinutesRaw = '' }
    if ($armed -and $open -gt 0 -and $watchMinutesRaw -cne '0' -and
        -not ($watchmanState.StartsWith('alive', [StringComparison]::Ordinal) -or $watchmanState.StartsWith('running', [StringComparison]::Ordinal) -or $watchmanState -ceq 'not a usable file')) {
        Fact 'watchman warning' 'the shift is armed with open items and nothing is watching it; a crash or usage limit will not be revived until ns start-watchman arms one again'
    }

    $mode = ''
    try { $mode = [string](Get-NSWorkMode $Workspace) } catch { $mode = '' }
    Fact 'work mode' $mode
    $target = ''
    try { $target = [string](Resolve-NSWorkTarget $Workspace) } catch { $target = '' }
    Fact 'work target' $target
    if ($mode -ceq 'artifact') { Fact 'isolation' 'not-applicable (artifact mode)' }
    elseif ((Get-NSShiftWorktreeCurrent $Workspace).Length -gt 0) { Fact 'isolation' ('worktree, branch ' + (Get-NSShiftWorktreeField $Workspace 'branch')) }
    else {
        $isolation = [string](Get-NSPolicyGroupSetting $Workspace 'shift.isolation')['value']
        Fact 'isolation' $(if ($isolation.Length -gt 0) { $isolation } else { 'none' })
    }
    $statusNs = Join-Path $Workspace '.nightshift'
    if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN)) {
        foreach ($helper in (Get-NSRunHelpers $statusNs $env:NIGHTSHIFT_RUN)) { Fact 'helper' (Get-NSHelperStatus $statusNs $helper) }
    }
    $receipts = 0
    try { $receipts = [int](Get-NSReceiptsCount $Workspace) } catch { $receipts = 0 }
    Fact 'artifact receipts' ([string]$receipts)
    $latest = ''
    try { $latest = [string](Get-NSLatestReceipt $Workspace) } catch { $latest = '' }
    Fact 'latest artifact receipt' $latest
    $unusableRecv = $false
    if ($mode -ceq 'artifact') {
        $recvPath = Get-NSReceiptsDir $Workspace
        $present = Test-Path -LiteralPath $recvPath
        $usable = $false
        try { $usable = [bool](Test-NSUsableReceiptsDir $Workspace) } catch { $usable = $false }
        if ($present -and (-not $usable)) {
            $unusableRecv = $true
            Fact 'receipts warning' 'the artifact receipts path is not a usable directory'
        }
    }
    if (Test-NSReceiptsEnabled $Workspace) {
        Fact 'completion record' 'per-item receipt'
        if (-not $unusableRecv) {
            $missing = Get-NSReceiptsMissingNns $Workspace
            if ($null -ne $missing -and $missing.Count -gt 0) { Fact 'receipts missing model text' ([string]$missing.Count) }
        }
    }
    else {
        Fact 'completion record' 'none; the owner disabled receipts'
    }

    foreach ($entry in (Get-NSStatusTransitions (Get-NSLayoutPath $ns 'shift-log') 3)) {
        if (-not [string]::IsNullOrEmpty($entry)) { Fact 'transition' $entry }
    }

    Say ''
    Say 'resolved policy'
    $table = Resolve-NSPolicy -Workspace $Workspace -Table
    if ([string]::IsNullOrEmpty($table)) { Say 'none' } else { Say $table }
    Say ''
    Say 'preflight gaps'
    $preflight = Get-NSPreflightNeeds $Workspace
    if ([string]::IsNullOrEmpty($preflight)) { Say 'none' } else { Say $preflight }
    return 0
}


# ---------------------------------------------------------------------------------------------
# Usage accounting, the native Windows half.
#
# The module carried the three readers and nothing that used them: no record, no marks, no total,
# no report line. A shift on native Windows measured its transcripts and then threw the numbers
# away. These are the POSIX functions in `lib/usage.sh` and `hooks/shared/gate-core.sh`, ported to
# the same file formats - `segments.tsv` and `marks.tsv`, tab separated, the same columns in the
# same order, including the eighth that carries the last response identity across a read.
#
# The formats are the contract between the two halves, not an implementation detail: a shift that
# starts on one host and is revived on the other reads what the first one wrote.

$script:NSUsageDimensions = @('input', 'cache_write', 'cache_read', 'output', 'reasoning')

function Get-NSUsageDir { param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return (Get-NSLayoutPath $NightshiftDir 'usage') }
function Get-NSUsageStatePath { param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return (Join-Path (Get-NSUsageDir $NightshiftDir) 'segments.tsv') }
function Get-NSUsageMarksPath { param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return (Join-Path (Get-NSUsageDir $NightshiftDir) 'marks.tsv') }

# Get-NSFileSize <path> - bytes, or -1 when the file cannot be measured.
function Get-NSFileSize {
    param([Parameter(Mandatory = $true)][string]$Path)
    try { return (Get-Item -LiteralPath $Path -Force).Length } catch { return -1 }
}

# Get-NSUsageField <fields> <dimension> - one dimension out of a snapshot, or ''.
function Get-NSUsageField {
    param([AllowEmptyString()][string]$Fields, [Parameter(Mandatory = $true)][string]$Key)
    if ([string]::IsNullOrEmpty($Fields)) { return '' }
    foreach ($pair in $Fields.Split(',')) {
        $i = $pair.IndexOf('=')
        if ($i -lt 1) { continue }
        if ($pair.Substring(0, $i) -ceq $Key) { return $pair.Substring($i + 1) }
    }
    return ''
}

# A dimension the host did not report is absent, never zero: zero is a measurement.
function Add-NSUsageFields {
    param([AllowEmptyString()][string]$A, [AllowEmptyString()][string]$B)
    $out = @()
    foreach ($dim in $script:NSUsageDimensions) {
        $x = Get-NSUsageField $A $dim
        $y = Get-NSUsageField $B $dim
        if ([string]::IsNullOrEmpty($x) -and [string]::IsNullOrEmpty($y)) { continue }
        if ([string]::IsNullOrEmpty($x)) { $x = '0' }
        if ([string]::IsNullOrEmpty($y)) { $y = '0' }
        $out += ($dim + '=' + ([long]$x + [long]$y))
    }
    return ($out -join ',')
}

function Get-NSUsageSubtract {
    param([AllowEmptyString()][string]$A, [AllowEmptyString()][string]$B)
    $out = @()
    foreach ($dim in $script:NSUsageDimensions) {
        $x = Get-NSUsageField $A $dim
        if ([string]::IsNullOrEmpty($x)) { continue }
        $y = Get-NSUsageField $B $dim
        if ([string]::IsNullOrEmpty($y)) { $y = '0' }
        $one = [long]$x - [long]$y
        if ($one -lt 0) { $one = 0 }
        $out += ($dim + '=' + $one)
    }
    return ($out -join ',')
}

# One segment line, seven fields plus the carried identity. Written whole so a partial line can
# never be read back as a complete one.
function Write-NSUsageSegments {
    # `[string[]]` refuses an empty array under a Mandatory binding, and an empty segment file is an
    # ordinary state - a workspace that has armed and read nothing yet.
    param([Parameter(Mandatory = $true)][string]$Path,
          [AllowEmptyCollection()][string[]]$Lines = @())
    $text = ''
    foreach ($l in $Lines) { if (-not [string]::IsNullOrEmpty($l)) { $text += $l + "`n" } }
    [IO.File]::WriteAllText($Path, $text, (New-Object Text.UTF8Encoding($false)))
}

function Get-NSUsageSegmentLines {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return @() }
    return @([IO.File]::ReadAllLines($Path) | Where-Object { -not [string]::IsNullOrEmpty($_) })
}

function Get-NSUsageSegField {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Id,
          [Parameter(Mandatory = $true)][int]$Column)
    foreach ($line in (Get-NSUsageSegmentLines $Path)) {
        $parts = $line.Split("`t")
        if ($parts.Length -ge 1 -and $parts[0] -ceq $Id) {
            if ($parts.Length -ge $Column) { return $parts[$Column - 1] }
            return ''
        }
    }
    return ''
}

# Get-NSUsageOffset / Get-NSUsageCarry - where reading got to, and the response it stopped inside.
function Get-NSUsageOffset {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Id)
    $v = Get-NSUsageSegField (Get-NSUsageStatePath $NightshiftDir) $Id 5
    if ([string]::IsNullOrEmpty($v)) { return 0 }
    $n = 0
    if ([long]::TryParse($v, [ref]$n)) { return $n }
    return 0
}

function Get-NSUsageCarry {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Id)
    return (Get-NSUsageSegField (Get-NSUsageStatePath $NightshiftDir) $Id 8)
}

# Write-NSUsageRecord - one reading folded into the segment for that transcript.
#
# Claude's reader hands back only what was appended since the last offset, so its segment total
# accumulates; the other hosts hand back a counter already cumulative for the session. A stored
# current that is higher than the new reading means a different counter, and the segment is split
# rather than pretending one ran backwards.
function Write-NSUsageRecord {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir,
          [Parameter(Mandatory = $true)][string]$HostName,
          [AllowEmptyString()][string]$Model,
          [Parameter(Mandatory = $true)][string]$Source,
          [Parameter(Mandatory = $true)][string]$Id,
          [AllowEmptyString()][string]$Offset,
          [AllowEmptyString()][string]$Fields,
          [AllowEmptyString()][string]$Carry = '')
    if ([string]::IsNullOrEmpty($Id) -or [string]::IsNullOrEmpty($Fields)) { return $false }
    $dir = Get-NSUsageDir $NightshiftDir
    $null = New-Item -ItemType Directory -Path $dir -Force
    $file = Get-NSUsageStatePath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { Write-NSUsageSegments $file @() }
    # A counter that started again reads into the segment it last opened, never back into the first.
    $live = $Id
    foreach ($line in (Get-NSUsageSegmentLines $file)) {
        $name = $line.Split("`t")[0]
        if ($name -ceq $Id -or $name.StartsWith($Id + '#', [StringComparison]::Ordinal)) { $live = $name }
    }
    # A reading can carry usage and no model: the model already recorded for the segment stands, and
    # a segment split off below keeps the model of the session it continues.
    if ([string]::IsNullOrEmpty($Model)) { $Model = Get-NSUsageSegField $file $live 3 }
    $newId = $live
    if ($Source -ceq 'transcript-incremental') {
        $seg = Get-NSUsageSegField $file $live 7
        $Fields = Add-NSUsageFields $seg $Fields
    }
    $start = Get-NSUsageSegField $file $live 6
    $cur = Get-NSUsageSegField $file $live 7
    if ((-not [string]::IsNullOrEmpty($cur)) -and
        ((Get-NSUsageSubtract $cur $Fields) -cne (Get-NSUsageSubtract $cur $cur))) {
        $newId = $Id + '#' + (Get-NSUnixTime)
        $taken = @(Get-NSUsageSegmentLines $file | ForEach-Object { $_.Split("`t")[0] })
        while ($taken -ccontains $newId) { $newId += '+' }
        $start = ''
        $cur = ''
    }
    if ([string]::IsNullOrEmpty($start)) {
        # A Cursor stop payload is one agent turn's own spend, so like Claude's appended bytes it
        # counts from zero; mirrors ns_usage_record.
        if ($Source -ceq 'transcript-incremental' -or $Source -ceq 'stop-payload') { $start = Get-NSUsageSubtract $Fields $Fields }
        else { $start = $Fields }
    }
    $row = @($newId, $HostName, $Model, $Source, $Offset, $start, $Fields, $Carry) -join "`t"
    $out = @()
    $found = $false
    foreach ($line in (Get-NSUsageSegmentLines $file)) {
        if ($line.Split("`t")[0] -ceq $newId) { $out += $row; $found = $true }
        else { $out += $line }
    }
    if (-not $found) { $out += $row }
    Write-NSUsageSegments $file $out
    return $true
}

# Get-NSUsageTotal - what the shift has spent: each segment's advance past where it was first seen.
function Get-NSUsageTotal {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $file = Get-NSUsageStatePath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return '' }
    $total = ''
    foreach ($line in (Get-NSUsageSegmentLines $file)) {
        $p = $line.Split("`t")
        if ($p.Length -lt 7) { continue }
        if ([string]::IsNullOrEmpty($p[6])) { continue }
        $total = Add-NSUsageFields $total (Get-NSUsageSubtract $p[6] $p[5])
    }
    return $total
}

# The baseline segment: this transcript starts here, with nothing charged for what came before.
function Write-NSUsageSegBaseline {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir,
          [Parameter(Mandatory = $true)][string]$Id, [Parameter(Mandatory = $true)][long]$Offset)
    $dir = Get-NSUsageDir $NightshiftDir
    $null = New-Item -ItemType Directory -Path $dir -Force
    $file = Get-NSUsageStatePath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { Write-NSUsageSegments $file @() }
    foreach ($line in (Get-NSUsageSegmentLines $file)) {
        if ($line.Split("`t")[0] -ceq $Id) { return $false }
    }
    $row = @($Id, 'claude', '', 'transcript-incremental', $Offset, '', '', '') -join "`t"
    $lines = @(Get-NSUsageSegmentLines $file) + $row
    Write-NSUsageSegments $file $lines
    return $true
}

function Get-NSUsageMarkCount {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $file = Get-NSUsageMarksPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return 0 }
    return @([IO.File]::ReadAllLines($file) | Where-Object { -not [string]::IsNullOrEmpty($_) }).Count
}

# Write-NSUsageMark <nightshift-dir> <label> [kind] [epoch] - the running total and the clock at
# one moment, closing the span since the mark before it and charging it to <label>. Only a tick mark
# says the item is done; a mark written before kinds existed is a tick. The fifth column is the running total per host and
# model (Get-NSUsageHostTotals), so the span a mark closes can name who spent it.
function Write-NSUsageMark {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Label,
          [ValidateSet('tick', 'switch', 'pause', 'resume')][string]$Kind = 'tick', [long]$At = (Get-NSUnixTime),
          [AllowEmptyString()][string]$Total = '', [AllowEmptyString()][string]$HostTotals = '')
    $dir = Get-NSUsageDir $NightshiftDir
    $null = New-Item -ItemType Directory -Path $dir -Force
    $file = Get-NSUsageMarksPath $NightshiftDir
    # A given total and host totals stand for that moment instead of the running ones.
    if ($Total.Length -eq 0) { $Total = Get-NSUsageTotal $NightshiftDir }
    if ($HostTotals.Length -eq 0) { $HostTotals = Get-NSUsageHostTotals $NightshiftDir }
    $line = @($At, $Label, $Total, $Kind, $HostTotals) -join "`t"
    [IO.File]::AppendAllText($file, $line + "`n", (New-Object Text.UTF8Encoding($false)))
    return $true
}

# Get-NSUsageLateTick <nightshift-dir> <item-label> <since-epoch> - when a session transcript shows
# the item's box ticked well before now (its hooks did not run then, so nothing recorded the tick),
# the moment and running totals for it: the time of the earliest line after <since> that edits the
# box from open to ticked, in any session transcript, and the totals with everything that session
# spent after that line taken back out. $null when no transcript shows the edit or the tick is
# recent. Mirrors ns_usage_late_tick.
function Get-NSUsageLateTick {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Label, [long]$Since = 0)
    $state = Get-NSUsageStatePath $NightshiftDir
    if (-not (Test-Path -LiteralPath $state -PathType Leaf)) { return $null }
    $title = $Label
    $cut = $title.IndexOfAny([char[]]'"\')
    if ($cut -ge 0) { $title = $title.Substring(0, $cut) }
    if ($title.Length -gt 40) { $title = $title.Substring(0, 40) }
    $ticked = '[x] **' + $title
    $open = '[ ] **' + $title
    $best = $null
    foreach ($segment in (Get-NSUsageSegmentLines $state)) {
        $p = $segment.Split("`t")
        if ($p.Length -lt 7 -or $p[3] -notin @('rollout', 'transcript', 'transcript-incremental') -or [string]::IsNullOrEmpty($p[6])) { continue }
        if (-not (Test-Path -LiteralPath $p[0] -PathType Leaf) -or (Test-NSReparsePoint $p[0])) { continue }
        $n = 0
        # A reader closed in finally: leaving the loop early must not keep the transcript open.
        $reader = New-Object IO.StreamReader($p[0])
        try {
            while ($null -ne ($line = $reader.ReadLine())) {
                $n++
                if (-not ($line.Contains($ticked) -and $line.Contains($open))) { continue }
                $m = [regex]::Match($line, '"timestamp":"([0-9-]+T[0-9:]+)(\.[0-9]+)?Z"')
                if (-not $m.Success) { continue }
                $at = [DateTimeOffset]::new([DateTime]::ParseExact($m.Groups[1].Value, 'yyyy-MM-ddTHH:mm:ss', [Globalization.CultureInfo]::InvariantCulture), [TimeSpan]::Zero).ToUnixTimeSeconds()
                if ($at -lt $Since) { continue }
                if ($null -eq $best -or $at -lt $best.At) {
                    $best = [pscustomobject]@{ At = $at; Line = $n; Path = $p[0]; Kind = $p[3]; Key = $p[1] + '/' + $(if ([string]::IsNullOrEmpty($p[2])) { '-' } else { $p[2] }); Cur = $p[6] }
                }
                break
            }
        }
        finally {
            $reader.Dispose()
        }
    }
    if ($null -eq $best) { return $null }
    # A tick recorded within two minutes of it happening needs no correction.
    if ((Get-NSUnixTime) - $best.At -le 120) { return $null }
    # The reading at the tick is what the transcript had spent up through that moment.
    $reading = Get-NSUsageTranscriptSpent $best.Path $best.Kind 0 $best.At
    if ([string]::IsNullOrEmpty($reading)) { return $null }
    $spent = Get-NSUsageSubtract $best.Cur $reading
    $hosts = @()
    foreach ($part in ((Get-NSUsageHostTotals $NightshiftDir) -split ';')) {
        if ($part.Length -eq 0) { continue }
        $key = $part.Substring(0, $part.IndexOf(':'))
        if ($key -ceq $best.Key) { $part = $key + ':' + (Get-NSUsageSubtract $part.Substring($part.IndexOf(':') + 1) $spent) }
        $hosts += $part
    }
    return [pscustomobject]@{ At = $best.At; Total = (Get-NSUsageSubtract (Get-NSUsageTotal $NightshiftDir) $spent); HostTotals = ($hosts -join ';') }
}

# Compiled once. The POSIX reader walks the file in one awk pass; this keeps the same stamp
# pattern from being parsed again on every line.
$script:NSUsageLineEpochRegex = [regex]::new('"timestamp":"([0-9-]+T[0-9:]+)(\.[0-9]+)?Z"')
$script:NSUsageCompletedAtRegex = [regex]::new('"completed_at":([0-9]+)')

# Get-NSUsageLineEpoch <line> - the epoch of the line's own timestamp, or $null. The clock numbers
# are UTC, the way the POSIX reader treats them.
function Get-NSUsageLineEpoch {
    param([AllowEmptyString()][string]$Line)
    if ([string]::IsNullOrEmpty($Line)) { return $null }
    $m = $script:NSUsageLineEpochRegex.Match($Line)
    if (-not $m.Success) { return $null }
    return [DateTimeOffset]::new([DateTime]::ParseExact($m.Groups[1].Value, 'yyyy-MM-ddTHH:mm:ss', [Globalization.CultureInfo]::InvariantCulture), [TimeSpan]::Zero).ToUnixTimeSeconds()
}

# Get-NSUsageCutLine <path> <epoch> - the 1-based index of the last line that is not past <epoch>.
# A line with no timestamp stays with the lines before it, until a later line is past the bound.
# 0 when every timestamped line is past <epoch>. Mirrors _ns_usage_cut_line.
function Get-NSUsageCutLine {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][long]$Bound)
    $n = 0
    $last = 0
    $past = $false
    foreach ($line in [IO.File]::ReadLines($Path)) {
        $n++
        $at = Get-NSUsageLineEpoch $line
        if ($null -eq $at) {
            if (-not $past) { $last = $n }
            continue
        }
        if ([long]$at -le $Bound) { $last = $n } else { $past = $true }
    }
    return $last
}

# Get-NSUsagePrefixReading <path> <kind> <line> - the counter on the first <line> lines, or $null.
function Get-NSUsagePrefixReading {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Kind, [Parameter(Mandatory = $true)][int]$LineCount)
    if ($LineCount -le 0) { return $null }
    $readerKind = switch ($Kind) {
        'rollout' { 'rollout' }
        'transcript' { 'transcript' }
        'transcript-incremental' { 'transcript' }
        default { $null }
    }
    if ($null -eq $readerKind) { return $null }
    $copy = [IO.Path]::GetTempFileName()
    try {
        $kept = New-Object 'System.Collections.Generic.List[string]'
        $reader = New-Object IO.StreamReader($Path)
        try {
            while ($kept.Count -lt $LineCount -and $null -ne ($row = $reader.ReadLine())) { $kept.Add($row) }
        }
        finally { $reader.Dispose() }
        [IO.File]::WriteAllLines($copy, $kept.ToArray(), (New-Object Text.UTF8Encoding($false)))
        $read = $(if ($readerKind -ceq 'rollout') { Read-NSUsageCodex $copy } else { Read-NSUsageClaude $copy 0 })
    }
    finally {
        Remove-Item -LiteralPath $copy -Force -ErrorAction SilentlyContinue
    }
    if ([string]::IsNullOrEmpty($read)) { return $null }
    return $read.Split("`t")[0]
}

# Get-NSUsageTranscriptSpent <path> <kind> <start> <end> - what the transcript records as spent
# after <start> and up through <end>. Nothing is filled in. A start of 0 is the beginning of the
# file. $null when the file cannot be read or the later moment has no counter. Mirrors
# ns_usage_transcript_spent.
function Get-NSUsageTranscriptSpent {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Kind, [long]$Start = 0, [long]$End = 0)
    if ((Test-NSReparsePoint $Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    if ($Kind -notin @('rollout', 'transcript', 'transcript-incremental')) { return $null }
    $endLine = Get-NSUsageCutLine $Path $End
    if ($endLine -le 0) { return $null }
    $later = Get-NSUsagePrefixReading $Path $Kind $endLine
    if ([string]::IsNullOrEmpty($later)) { return $null }
    $earlier = ''
    $startLine = Get-NSUsageCutLine $Path $Start
    if ($startLine -gt 0) {
        $got = Get-NSUsagePrefixReading $Path $Kind $startLine
        if (-not [string]::IsNullOrEmpty($got)) { $earlier = $got }
    }
    return (Get-NSUsageSubtract $later $earlier)
}

# Get-NSUsageLastEpoch <path> - the latest timestamp the file carries, or $null.
function Get-NSUsageLastEpoch {
    param([Parameter(Mandatory = $true)][string]$Path)
    $last = $null
    foreach ($line in [IO.File]::ReadLines($Path)) {
        $at = Get-NSUsageLineEpoch $line
        if ($null -ne $at -and ($null -eq $last -or [long]$at -gt [long]$last)) { $last = [long]$at }
    }
    return $last
}

# Get-NSUsageEarliestTick <path> <label> <since> - the epoch of the earliest line after <since>
# that edits this item's box from open to ticked, or $null. A line that only quotes the ticked
# box is not the edit.
function Get-NSUsageEarliestTick {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Label, [long]$Since = 0)
    $title = $Label
    $cut = $title.IndexOfAny([char[]]'"\')
    if ($cut -ge 0) { $title = $title.Substring(0, $cut) }
    if ($title.Length -gt 40) { $title = $title.Substring(0, 40) }
    $ticked = '[x] **' + $title
    $open = '[ ] **' + $title
    foreach ($line in [IO.File]::ReadLines($Path)) {
        if (-not ($line.Contains($ticked) -and $line.Contains($open))) { continue }
        $at = Get-NSUsageLineEpoch $line
        if ($null -eq $at -or [long]$at -le $Since) { continue }
        return [long]$at
    }
    return $null
}

# Add-NSUsageHostTotal <hosts> <key> <fields> - <fields> added to the one host and model.
function Add-NSUsageHostTotal {
    param([AllowEmptyString()][string]$Hosts = '', [AllowEmptyString()][string]$Key = '', [AllowEmptyString()][string]$Add = '')
    if ([string]::IsNullOrEmpty($Key) -or [string]::IsNullOrEmpty($Add)) { return $Hosts }
    $rows = New-Object 'System.Collections.Generic.List[string]'
    $found = $false
    foreach ($part in ($Hosts -split ';')) {
        if ($part.Length -eq 0) { continue }
        $i = $part.IndexOf(':')
        if ($i -lt 0) { continue }
        $k = $part.Substring(0, $i)
        $rest = $part.Substring($i + 1)
        if ($k -ceq $Key) {
            $rest = Add-NSUsageFields $rest $Add
            $found = $true
        }
        $rows.Add($k + ':' + $rest)
    }
    if (-not $found) { $rows.Add($Key + ':' + $Add) }
    $sorted = $rows.ToArray()
    [Array]::Sort($sorted, [StringComparer]::Ordinal)
    return ($sorted -join ';')
}

# Merge-NSUsageHostTotals <base> <added> - <added> is itself `host/model:fields` joined by `;`.
function Merge-NSUsageHostTotals {
    param([AllowEmptyString()][string]$Base = '', [AllowEmptyString()][string]$Extra = '')
    if ([string]::IsNullOrEmpty($Extra)) { return $Base }
    foreach ($part in ($Extra -split ';')) {
        if ($part.Length -eq 0) { continue }
        $i = $part.IndexOf(':')
        if ($i -lt 0) { continue }
        $Base = Add-NSUsageHostTotal $Base $part.Substring(0, $i) $part.Substring($i + 1)
    }
    return $Base
}

# Get-NSUsageLimitIntervals <path> <kind> - one failed/next pair per usage-limit pause. Next is 0
# when the file never shows the following turn. Codex fails on task_complete; Claude Code fails
# on its own limit note. The model's reply after the note is not a new turn.
function Get-NSUsageLimitIntervals {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Kind)
    $out = New-Object 'System.Collections.Generic.List[object]'
    $readerKind = switch ($Kind) {
        'rollout' { 'rollout' }
        'transcript' { 'transcript' }
        'transcript-incremental' { 'transcript' }
        default { $null }
    }
    if ($null -eq $readerKind) { return , $out.ToArray() }
    $failed = $null
    foreach ($line in [IO.File]::ReadLines($Path)) {
        $at = Get-NSUsageLineEpoch $line
        if ($readerKind -ceq 'rollout') {
            if ($null -ne $failed -and $line.Contains('"type":"task_started"')) {
                if ($null -ne $at) { $out.Add([pscustomobject]@{ Failed = [long]$failed; Next = [long]$at }) }
                $failed = $null
                continue
            }
            if ($line.Contains('usage_limit_exceeded')) {
                if ($null -eq $at) {
                    $cm = $script:NSUsageCompletedAtRegex.Match($line)
                    if ($cm.Success) { $at = [long]$cm.Groups[1].Value }
                }
                if ($null -eq $at) { continue }
                if ($null -ne $failed) { $out.Add([pscustomobject]@{ Failed = [long]$failed; Next = [long]0 }) }
                $failed = [long]$at
            }
        }
        else {
            if ($null -ne $failed -and $line.Contains('"type":"user"') -and
                -not $line.Contains('"isMeta":true') -and
                -not $line.Contains('"tool_use_id"') -and
                -not $line.Contains('Usage limit reached')) {
                if ($null -ne $at) { $out.Add([pscustomobject]@{ Failed = [long]$failed; Next = [long]$at }) }
                $failed = $null
            }
            if ($line.Contains('Usage limit reached') -and $line.Contains('"isMeta":true') -and $null -ne $at) {
                if ($null -ne $failed) { $out.Add([pscustomobject]@{ Failed = [long]$failed; Next = [long]0 }) }
                $failed = [long]$at
            }
        }
    }
    if ($null -ne $failed) { $out.Add([pscustomobject]@{ Failed = [long]$failed; Next = [long]0 }) }
    return , $out.ToArray()
}

# Write-NSUsageLimitPause <ns> <failed> <next> - the pause the transcript shows, from the failed
# turn to the next turn that starts. Next 0 leaves the pause open. An estimated usage-limit pause
# already written inside that gap is the same pause and is replaced.
function Write-NSUsageLimitPause {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][long]$Failed, [long]$Next = 0)
    if ($Next -gt 0 -and $Next -le $Failed) { return $true }
    $dir = Get-NSUsageDir $NightshiftDir
    if (Test-NSReparsePoint $dir) { return $false }
    try { $null = New-Item -ItemType Directory -Path $dir -Force -ErrorAction Stop } catch { return $false }
    $file = Join-Path $dir 'pauses.tsv'
    if (Test-NSReparsePoint $file) { return $false }
    $utf8 = New-Object Text.UTF8Encoding($false)
    $kept = New-Object 'System.Collections.Generic.List[string]'
    $already = $false
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        foreach ($line in [IO.File]::ReadAllLines($file)) {
            if ([string]::IsNullOrEmpty($line)) { continue }
            $p = $line.Split("`t")
            $at = [long]0
            $reason = $(if ($p.Length -ge 2) { $p[1] } else { '' })
            $parsed = [long]::TryParse($p[0], [ref]$at)
            if ($reason -ceq 'usage limit' -and $parsed -and $at -ne $Failed -and $Next -gt 0 -and $at -ge $Failed -and $at -lt $Next) { continue }
            $kept.Add($line)
            if ($parsed -and $at -eq $Failed -and $reason -ceq 'usage limit') { $already = $true }
        }
    }
    if (-not $already) { $kept.Add($Failed.ToString() + "`tusage limit") }
    try { [IO.File]::WriteAllLines($file, $kept.ToArray(), $utf8) } catch { return $false }
    if ($Next -gt 0) { return (Write-NSUsageResume $NightshiftDir $Next) }
    $marker = Join-Path $dir 'pause-open'
    if (Test-NSReparsePoint $marker) { return $false }
    try { [IO.File]::WriteAllText($marker, '', $utf8) } catch { return $false }
    return $true
}

# Add-NSUsageLimitPauses <ns> <start> <end> - record every usage-limit pause the transcripts show
# inside the span.
function Add-NSUsageLimitPauses {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][long]$Start, [Parameter(Mandatory = $true)][long]$End)
    $state = Get-NSUsageStatePath $NightshiftDir
    if (-not (Test-Path -LiteralPath $state -PathType Leaf)) { return $true }
    $seen = @{}
    foreach ($segment in (Get-NSUsageSegmentLines $state)) {
        $p = $segment.Split("`t")
        if ($p.Length -lt 4 -or $p[3] -notin @('rollout', 'transcript', 'transcript-incremental')) { continue }
        if (-not (Test-Path -LiteralPath $p[0] -PathType Leaf) -or (Test-NSReparsePoint $p[0])) { continue }
        if ($seen.ContainsKey($p[0])) { continue }
        $seen[$p[0]] = $true
        foreach ($gap in (Get-NSUsageLimitIntervals $p[0] $p[3])) {
            if ($gap.Failed -le $Start -or $gap.Failed -gt $End) { continue }
            if (-not (Write-NSUsageLimitPause $NightshiftDir $gap.Failed $gap.Next)) { return $false }
        }
    }
    return $true
}

# Get-NSUsageSpanSpend <ns> <start> <end> - tokens spent in the span, and the host totals for that
# spend alone. $null when no transcript has a counter at the end of the span.
function Get-NSUsageSpanSpend {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][long]$Start, [Parameter(Mandatory = $true)][long]$End)
    $state = Get-NSUsageStatePath $NightshiftDir
    if (-not (Test-Path -LiteralPath $state -PathType Leaf)) { return $null }
    $spent = ''
    $hosts = ''
    $any = $false
    $seen = @{}
    foreach ($segment in (Get-NSUsageSegmentLines $state)) {
        $p = $segment.Split("`t")
        if ($p.Length -lt 4 -or $p[3] -notin @('rollout', 'transcript', 'transcript-incremental')) { continue }
        if (-not (Test-Path -LiteralPath $p[0] -PathType Leaf) -or (Test-NSReparsePoint $p[0])) { continue }
        if ($seen.ContainsKey($p[0])) { continue }
        $seen[$p[0]] = $true
        $part = Get-NSUsageTranscriptSpent $p[0] $p[3] $Start $End
        if ([string]::IsNullOrEmpty($part)) { continue }
        $any = $true
        $spent = Add-NSUsageFields $spent $part
        $model = $(if ($p.Length -ge 3 -and -not [string]::IsNullOrEmpty($p[2])) { $p[2] } else { '-' })
        $hosts = Add-NSUsageHostTotal $hosts ($p[1] + '/' + $model) $part
    }
    if (-not $any) { return $null }
    return [pscustomobject]@{ Spent = $spent; Hosts = $hosts }
}

# Test-NSUsageSpanMarked <ns> <start> <end> - true when a hook wrote a mark inside the span. The
# arm mark is the shift's start, not a mark on an item.
function Test-NSUsageSpanMarked {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][long]$Start, [Parameter(Mandatory = $true)][long]$End)
    $file = Get-NSUsageMarksPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return $false }
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        if ([string]::IsNullOrEmpty($line)) { continue }
        $p = $line.Split("`t")
        $at = [long]0
        if (-not [long]::TryParse($p[0], [ref]$at)) { continue }
        $label = $(if ($p.Length -ge 2) { $p[1] } else { '' })
        if ($label -cne 'arm' -and $at -gt $Start -and $at -le $End) { return $true }
    }
    return $false
}

# Get-NSUsageTotalsAt <ns> <end> - the total and host totals on the latest mark at or before <end>.
function Get-NSUsageTotalsAt {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][long]$End)
    $total = ''
    $hosts = ''
    $file = Get-NSUsageMarksPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return [pscustomobject]@{ Total = $total; Hosts = $hosts } }
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        if ([string]::IsNullOrEmpty($line)) { continue }
        $p = $line.Split("`t")
        $at = [long]0
        if (-not [long]::TryParse($p[0], [ref]$at)) { continue }
        if ($at -le $End) {
            $total = $(if ($p.Length -ge 3) { $p[2] } else { '' })
            $hosts = $(if ($p.Length -ge 5) { $p[4] } else { '' })
        }
    }
    return [pscustomobject]@{ Total = $total; Hosts = $hosts }
}

# Update-NSUsageMorning <ns> <project> - an existing morning page is rendered again. A shift that
# has no page yet is left for clock-out to write. A render that fails is logged and left.
function Update-NSUsageMorning {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project)
    $dir = ''
    try { $dir = Get-NSReceiptsDir $Project } catch { return }
    if ([string]::IsNullOrEmpty($dir) -or -not (Test-Path -LiteralPath $dir -PathType Container) -or (Test-NSReparsePoint $dir)) { return }
    $view = 'owner'
    try { $view = [string](Get-NSHandoffView $Project) } catch { $view = 'owner' }
    foreach ($page in @(Get-ChildItem -LiteralPath $dir -Filter 'morning-*.md' -Force -ErrorAction SilentlyContinue | Where-Object { -not $_.PSIsContainer })) {
        if (Test-NSReparsePoint $page.FullName) { continue }
        try {
            $null = Get-NSMorningReceipt -Workspace $Project -View $view -Out $page.FullName
        }
        catch {
            $msg = $_.Exception.Message
            if ([string]::IsNullOrEmpty($msg)) { $msg = 'morning receipt failed' }
            Write-NSControlLog $NightshiftDir ("usage: morning page not redrawn (" + (($msg -split "`r?`n")[0]) + ")")
        }
    }
}

# Invoke-NSUsageRebuildUnhooked <ns> <project> - read time and tokens from the host transcript for
# every item worked after the last hook mark. A tick the transcript shows closes that item; an
# item still open runs to the last line the transcript has. A usage-limit pause in the span runs
# from the failed turn to the next turn that starts. The receipt, the index and an existing
# morning page are redrawn the way a late tick redraws them. An item whose span already holds a
# hook mark is left as it was recorded. Nothing is estimated. Mirrors ns_usage_rebuild_unhooked.
function Invoke-NSUsageRebuildUnhooked {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project)
    if (-not (Test-Path -LiteralPath $NightshiftDir -PathType Container)) { return $true }
    if (-not (Test-Path -LiteralPath $Project -PathType Container)) { return $true }
    if (-not (Test-NSReceiptsEnabled $Project)) { return $true }
    $marks = Get-NSUsageMarksPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $marks -PathType Leaf) -or (Test-NSReparsePoint $marks)) { return $true }
    $markLines = @([IO.File]::ReadAllLines($marks) | Where-Object { -not [string]::IsNullOrEmpty($_) })
    if ($markLines.Count -eq 0) { return $true }
    $state = Get-NSUsageStatePath $NightshiftDir
    if (-not (Test-Path -LiteralPath $state -PathType Leaf)) { return $true }
    $punch = Get-NSLayoutPath $NightshiftDir 'punch-list'
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf) -or (Test-NSReparsePoint $punch)) { return $true }
    $last = $markLines[$markLines.Count - 1].Split("`t")
    $start = [long]0
    if (-not [long]::TryParse($last[0], [ref]$start)) { return $true }
    $lastTotal = $(if ($last.Length -ge 3) { $last[2] } else { '' })
    $lastHosts = $(if ($last.Length -ge 5) { $last[4] } else { '' })
    $events = New-Object 'System.Collections.Generic.List[object]'
    foreach ($item in (Get-NSItemRows $punch 'all')) {
        $epoch = $null
        foreach ($segment in (Get-NSUsageSegmentLines $state)) {
            $p = $segment.Split("`t")
            if ($p.Length -lt 4 -or $p[3] -notin @('rollout', 'transcript', 'transcript-incremental')) { continue }
            if (-not (Test-Path -LiteralPath $p[0] -PathType Leaf) -or (Test-NSReparsePoint $p[0])) { continue }
            $at = Get-NSUsageEarliestTick $p[0] $item.Label $start
            if ($null -ne $at -and ($null -eq $epoch -or [long]$at -lt [long]$epoch)) { $epoch = [long]$at }
        }
        if ($null -ne $epoch) { $events.Add([pscustomobject]@{ At = [long]$epoch; Label = $item.Label }) }
    }
    $wrote = $false
    foreach ($event in @($events | Sort-Object At)) {
        if ($event.At -le $start) { continue }
        if (Test-NSUsageSpanMarked $NightshiftDir $start $event.At) {
            $prior = Get-NSUsageTotalsAt $NightshiftDir $event.At
            $lastTotal = $prior.Total
            $lastHosts = $prior.Hosts
            $start = [long]$event.At
            continue
        }
        $null = Add-NSUsageLimitPauses $NightshiftDir $start $event.At
        $window = Get-NSUsageSpanSpend $NightshiftDir $start $event.At
        if ($null -eq $window -or [string]::IsNullOrEmpty($window.Spent)) { $start = [long]$event.At; continue }
        $totalAt = Add-NSUsageFields $lastTotal $window.Spent
        $hostsAt = Merge-NSUsageHostTotals $lastHosts $window.Hosts
        if (-not (Write-NSUsageMark $NightshiftDir $event.Label 'tick' $event.At $totalAt $hostsAt)) { return $false }
        $wrote = $true
        Write-NSControlLog $NightshiftDir ("usage: `"" + $event.Label + "`" had no hook mark in its span; its time and tokens come from the session transcript")
        Invoke-NSGateSessionRow $NightshiftDir $Project $event.Label 'ticked'
        if ((Get-NSUsageActive $NightshiftDir) -ceq $event.Label) { Set-NSUsageActive $NightshiftDir }
        $lastTotal = $totalAt
        $lastHosts = $hostsAt
        $start = [long]$event.At
    }
    $active = Get-NSUsageActive $NightshiftDir
    if (-not [string]::IsNullOrEmpty($active)) {
        $open = $false
        foreach ($item in (Get-NSItemRows $punch 'open')) {
            if ($item.Label -ceq $active) { $open = $true; break }
        }
        if ($open) {
            $end = $null
            foreach ($segment in (Get-NSUsageSegmentLines $state)) {
                $p = $segment.Split("`t")
                if ($p.Length -lt 4 -or $p[3] -notin @('rollout', 'transcript', 'transcript-incremental')) { continue }
                if (-not (Test-Path -LiteralPath $p[0] -PathType Leaf) -or (Test-NSReparsePoint $p[0])) { continue }
                $at = Get-NSUsageLastEpoch $p[0]
                if ($null -ne $at -and ($null -eq $end -or [long]$at -gt [long]$end)) { $end = [long]$at }
            }
            if ($null -ne $end -and [long]$end -gt $start -and -not (Test-NSUsageSpanMarked $NightshiftDir $start $end)) {
                $null = Add-NSUsageLimitPauses $NightshiftDir $start $end
                $window = Get-NSUsageSpanSpend $NightshiftDir $start $end
                if ($null -ne $window -and -not [string]::IsNullOrEmpty($window.Spent)) {
                    $totalAt = Add-NSUsageFields $lastTotal $window.Spent
                    $hostsAt = Merge-NSUsageHostTotals $lastHosts $window.Hosts
                    if (Write-NSUsageMark $NightshiftDir $active 'pause' $end $totalAt $hostsAt) {
                        $wrote = $true
                        Write-NSControlLog $NightshiftDir ("usage: `"" + $active + "`" had no hook mark in its span; its time and tokens come from the session transcript")
                        Invoke-NSGateSessionRow $NightshiftDir $Project $active 'paused'
                        Set-NSUsageActive $NightshiftDir
                    }
                }
            }
        }
    }
    if (-not $wrote) { return $true }
    try { Write-NSReceiptsIndex $Project } catch { }
    Update-NSUsageMorning $NightshiftDir $Project
    return $true
}

# Get-NSUsageHostTotals <nightshift-dir> - the running total of each host and model, kept apart:
# `host/model:fields` joined by `;`, ordinal order. A segment that never named its model is
# `host/-`. Mirrors ns_usage_host_totals.
function Get-NSUsageHostTotals {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $file = Get-NSUsageStatePath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return '' }
    $sums = @{}
    foreach ($line in (Get-NSUsageSegmentLines $file)) {
        $p = $line.Split("`t")
        if ($p.Length -lt 7 -or [string]::IsNullOrEmpty($p[6]) -or [string]::IsNullOrEmpty($p[1])) { continue }
        $key = $p[1] + '/' + $(if ([string]::IsNullOrEmpty($p[2])) { '-' } else { $p[2] })
        $was = $(if ($sums.ContainsKey($key)) { $sums[$key] } else { '' })
        $sums[$key] = Add-NSUsageFields $was (Get-NSUsageSubtract $p[6] $p[5])
    }
    $keys = @($sums.Keys)
    if ($keys.Count -eq 0) { return '' }
    [Array]::Sort($keys, [StringComparer]::Ordinal)
    return (@($keys | ForEach-Object { $_ + ':' + $sums[$_] }) -join ';')
}

# Get-NSUsageSpanHosts <earlier-host-totals> <later-host-totals> - the hosts and models whose total
# moved between two marks, `host/model` joined by `+`. Mirrors ns_usage_span_hosts.
function Get-NSUsageSpanHosts {
    param([AllowEmptyString()][string]$Earlier, [AllowEmptyString()][string]$Later)
    if ([string]::IsNullOrEmpty($Later)) { return '' }
    $moved = New-Object Collections.Generic.List[string]
    foreach ($entry in $Later.Split(';')) {
        if ($entry.Length -eq 0) { continue }
        $i = $entry.IndexOf(':')
        $key = $entry.Substring(0, $i)
        $now = $entry.Substring($i + 1)
        $was = ''
        foreach ($e in $Earlier.Split(';')) {
            if ($e.StartsWith($key + ':', [StringComparison]::Ordinal)) { $was = $e.Substring($key.Length + 1); break }
        }
        if ((Get-NSUsageSubtract $now $was) -cne (Get-NSUsageSubtract $now $now)) { $moved.Add($key) }
    }
    return ($moved -join '+')
}

# Get-NSUsageActive <nightshift-dir> - the item the running span is being charged to, or ''.
function Get-NSUsageActive {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $file = Join-Path (Get-NSUsageDir $NightshiftDir) 'active'
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return '' }
    $lines = @([IO.File]::ReadAllLines($file))
    if ($lines.Count -eq 0) { return '' }
    return $lines[0]
}

function Get-NSUsageStartRef {
    param([string]$NightshiftDir)
    return (Join-Path (Get-NSUsageDir $NightshiftDir) 'item-start')
}

# Set-NSUsageActive <nightshift-dir> [label] - charge the running span to <label> from here on; no
# label clears it.
function Set-NSUsageActive {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$Label = '')
    $dir = Get-NSUsageDir $NightshiftDir
    $file = Join-Path $dir 'active'
    if (Test-NSReparsePoint $file) { Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue }
    if ([string]::IsNullOrEmpty($Label)) {
        Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
        return
    }
    $null = New-Item -ItemType Directory -Path $dir -Force
    [IO.File]::WriteAllText($file, $Label + "`n", (New-Object Text.UTF8Encoding($false)))
}

# Test-NSUsageCarriesOpen <nightshift-dir> <punch-list> - the live readings already hold spend for an
# item that is still open: the running span is charged to one, or a closed span names one. Reset
# drops every marker that says a shift was interrupted; the readings still show the work goes on.
# Mirrors ns_usage_carries_open.
function Test-NSUsageCarriesOpen {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$PunchList)
    $open = @((Get-NSItemRows $PunchList 'open') | ForEach-Object { $_.Label })
    if ($open.Count -eq 0) { return $false }
    $active = Get-NSUsageActive $NightshiftDir
    if (-not [string]::IsNullOrEmpty($active) -and $open -ccontains $active) { return $true }
    $file = Get-NSUsageMarksPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return $false }
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        $fields = $line -split "`t"
        if ($fields.Count -ge 2 -and $open -ccontains $fields[1]) { return $true }
    }
    return $false
}

# The shift's own start, written before the first reading so it stands at zero, and the transcripts
# stamped where they already stood so what preceded the shift is not billed to its first item.
function Write-NSUsageMarkArm {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [string[]]$Transcripts = @())
    $dir = Get-NSUsageDir $NightshiftDir
    $null = New-Item -ItemType Directory -Path $dir -Force
    $file = Get-NSUsageMarksPath $NightshiftDir
    if ((Test-Path -LiteralPath $file -PathType Leaf) -and (Get-NSFileSize $file) -gt 0) { return $true }
    foreach ($t in $Transcripts) {
        if ([string]::IsNullOrEmpty($t)) { continue }
        if (-not (Test-Path -LiteralPath $t -PathType Leaf)) { continue }
        $size = Get-NSFileSize $t
        if ($size -lt 0) { continue }
        $null = Write-NSUsageSegBaseline $NightshiftDir $t $size
    }
    $generation = [guid]::NewGuid().ToString('N')
    [IO.File]::AppendAllText($file, ((Get-NSUnixTime).ToString() + "`tarm`t`t`t`t$generation`n"),
        (New-Object Text.UTF8Encoding($false)))
    $seen = Join-Path $dir 'inbox-seen'
    if (-not (Test-NSReparsePoint $seen)) {
        $body = New-Object System.Text.StringBuilder
        foreach ($kind in @('parking-lot', 'snag-log')) {
            foreach ($key in [string[]](Get-NSInboxKeys $NightshiftDir $kind)) {
                if ([string]::IsNullOrEmpty($key)) { continue }
                [void]$body.Append($kind + "`t" + $key + "`n")
            }
        }
        [IO.File]::WriteAllText($seen, $body.ToString(), (New-Object Text.UTF8Encoding($false)))
    }
    return $true
}

function Get-NSUsageSinceLastMark {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $file = Get-NSUsageMarksPath $NightshiftDir
    $now = Get-NSUnixTime
    if ((-not (Test-Path -LiteralPath $file -PathType Leaf)) -or (Get-NSFileSize $file) -le 0) {
        return ("`t0")
    }
    $lines = @([IO.File]::ReadAllLines($file) | Where-Object { -not [string]::IsNullOrEmpty($_) })
    $last = $lines[$lines.Length - 1].Split("`t")
    $epoch = $now
    $n = 0
    if ($last.Length -ge 1 -and [long]::TryParse($last[0], [ref]$n)) { $epoch = $n }
    $prevTotal = $(if ($last.Length -ge 3) { $last[2] } else { '' })
    return ((Get-NSUsageSubtract (Get-NSUsageTotal $NightshiftDir) $prevTotal) + "`t" + ($now - $epoch))
}

# Get-NSUsageCursorTurn <nightshift-dir> <turn-identity> - the items ticked inside the Cursor turn this
# reading belongs to, one "label<TAB>mark-number" per line. The turn began where the previous turn's
# reading was taken; cursor-turn remembers that point. Mirrors ns_usage_cursor_turn.
function Get-NSUsageCursorTurn {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Identity)
    $marks = Get-NSUsageMarksPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $marks -PathType Leaf)) { return @() }
    $file = Join-Path (Get-NSUsageDir $NightshiftDir) 'cursor-turn'
    if (Test-NSReparsePoint $file) { Remove-Item -LiteralPath $file -Force }
    $last = ''; $was = ''; $at = ''
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        $first = @([IO.File]::ReadAllLines($file))
        if ($first.Count -gt 0) {
            $p = $first[0].Split("`t")
            $last = $p[0]
            if ($p.Length -ge 2) { $was = $p[1] }
            if ($p.Length -ge 3) { $at = $p[2] }
        }
    }
    $from = $(if ($last -ceq $Identity) { $was } else { $at })
    if ($from -cnotmatch '^[0-9]+$') { $from = '0' }
    $lines = @([IO.File]::ReadAllLines($marks))
    $now = $lines.Count
    if ([long]$from -gt $now) { $from = '0' }
    try { [IO.File]::WriteAllText($file, ("{0}`t{1}`t{2}`n" -f $Identity, $from, $now)) } catch { return @() }
    $out = New-Object Collections.Generic.List[string]
    for ($n = [int]$from; $n -lt $now; $n++) {
        $f = $lines[$n].Split("`t")
        if ($f.Length -ge 4 -and $f[3] -ceq 'tick') { $out.Add($f[1] + "`t" + ($n + 1)) }
    }
    return $out.ToArray()
}

# Cursor turns. Cursor reports usage once per agent turn, at the turn's end, and a turn routinely
# spans several items, so its readings are attributed by turn: turns.tsv records each turn's reading
# and the items it covered. Mirrors the Cursor turns section of usage.sh.
function Get-NSUsageTurnsPath { param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return (Join-Path (Get-NSUsageDir $NightshiftDir) 'turns.tsv') }

# ConvertTo-NSUsageTurnEncoded / ConvertFrom-NSUsageTurnEncoded - a label or identity that rides
# inside a covered list or a session-data field. Mirrors ns_usage_turn_enc and ns_usage_turn_dec.
function ConvertTo-NSUsageTurnEncoded {
    param([AllowEmptyString()][string]$Text)
    return $Text.Replace('%', '%25').Replace(' ', '%20').Replace("`t", '%09').Replace('/', '%2F').Replace(';', '%3B').Replace('@', '%40')
}
function ConvertFrom-NSUsageTurnEncoded {
    param([AllowEmptyString()][string]$Text)
    return $Text.Replace('%40', '@').Replace('%3B', ';').Replace('%2F', '/').Replace('%09', "`t").Replace('%20', ' ').Replace('%25', '%')
}

function Get-NSUsageTurnLines {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $file = Get-NSUsageTurnsPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return @() }
    return @([IO.File]::ReadAllLines($file) | Where-Object { -not [string]::IsNullOrEmpty($_) })
}

# Write-NSUsageTurnNote <nightshift-dir> <identity> <fields> <covered> - record one turn's reading. A
# turn read again keeps the items it was first found to cover and takes the newer reading. Mirrors
# ns_usage_turn_note.
function Write-NSUsageTurnNote {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$Identity,
          [AllowEmptyString()][string]$Fields, [AllowEmptyString()][string]$Covered)
    if ([string]::IsNullOrEmpty($Identity) -or [string]::IsNullOrEmpty($Fields)) { return $false }
    $null = New-Item -ItemType Directory -Path (Get-NSUsageDir $NightshiftDir) -Force
    $file = Get-NSUsageTurnsPath $NightshiftDir
    if (Test-NSReparsePoint $file) { return $false }
    $lines = @(Get-NSUsageTurnLines $NightshiftDir)
    $found = $false
    $new = New-Object Collections.Generic.List[string]
    foreach ($line in $lines) {
        $f = $line.Split("`t")
        if ($f[0] -ceq $Identity -and $f.Length -ge 4) { $found = $true; $f[2] = $Fields; $new.Add($f -join "`t") }
        else { $new.Add($line) }
    }
    if (-not $found) {
        $marks = Get-NSUsageMarksPath $NightshiftDir
        $at = $(if (Test-Path -LiteralPath $marks -PathType Leaf) { @([IO.File]::ReadAllLines($marks)).Count } else { 0 })
        $new.Add(("{0}`t{1}`t{2}`t{3}" -f $Identity, $at, $Fields, $Covered))
    }
    Write-NSUsageSegments $file $new.ToArray()
    return $true
}

# Get-NSUsageTurnCovered <nightshift-dir> <identity> - the covered list recorded for one turn.
function Get-NSUsageTurnCovered {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$Identity)
    foreach ($line in (Get-NSUsageTurnLines $NightshiftDir)) {
        $f = $line.Split("`t")
        if ($f[0] -ceq $Identity) { return $(if ($f.Length -ge 4) { $f[3] } else { '' }) }
    }
    return ''
}

# Resolve-NSUsageTurns <nightshift-dir> <label> <mark-number> - the session of <label> that closed at
# <mark-number> takes the turns that ended while it was being worked, and the turns that arrived
# inside its span covering nothing known. Mirrors ns_usage_turn_resolve.
function Resolve-NSUsageTurns {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Label,
          [Parameter(Mandatory = $true)][long]$Mark)
    $lines = @(Get-NSUsageTurnLines $NightshiftDir)
    if ($lines.Count -eq 0) { return }
    $enc = ConvertTo-NSUsageTurnEncoded $Label
    $entry = $enc + '@' + $Mark
    $new = New-Object Collections.Generic.List[string]
    foreach ($line in $lines) {
        $f = $line.Split("`t")
        if ($f.Length -lt 4) { $new.Add($line); continue }
        $at = [long]0
        if ($f[3].Length -eq 0) {
            if ([long]::TryParse($f[1], [ref]$at) -and $at -lt $Mark) { $f[3] = $entry }
        }
        else {
            $f[3] = (@($f[3].Split(';') | ForEach-Object { if ($_ -ceq ($enc + '@open')) { $entry } else { $_ } }) -join ';')
        }
        $new.Add($f -join "`t")
    }
    Write-NSUsageSegments (Get-NSUsageTurnsPath $NightshiftDir) $new.ToArray()
}

# Get-NSUsageTurnsFor <nightshift-dir> <label> <mark-number> - the turns covering the session of
# <label> that closed at <mark-number>, one session-data value each: `<identity>/<fields>/<items>`.
# Mirrors ns_usage_turns_for.
function Get-NSUsageTurnsFor {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Label,
          [Parameter(Mandatory = $true)][long]$Mark)
    $entry = (ConvertTo-NSUsageTurnEncoded $Label) + '@' + $Mark
    $out = New-Object Collections.Generic.List[string]
    foreach ($line in (Get-NSUsageTurnLines $NightshiftDir)) {
        $f = $line.Split("`t")
        if ($f.Length -lt 4) { continue }
        $covered = @($f[3].Split(';') | Where-Object { $_.Length -gt 0 })
        if ($covered -cnotcontains $entry) { continue }
        $items = New-Object Collections.Generic.List[string]
        foreach ($c in $covered) {
            $l = $c.Substring(0, $c.LastIndexOf('@'))
            if (-not $items.Contains($l)) { $items.Add($l) }
        }
        $out.Add((ConvertTo-NSUsageTurnEncoded $f[0]) + '/' + $f[2] + '/' + ($items -join ';'))
    }
    return , $out.ToArray()
}

# What moved between two marks across the selected sources. Mirrors ns_usage_span_fields.
function Get-NSUsageSpanFields {
    param([AllowEmptyString()][string]$Earlier, [AllowEmptyString()][string]$Later,
          [AllowEmptyString()][string]$Skip = '', [AllowEmptyString()][string]$Sources = '')
    $out = ''
    $selected = $Sources.Split('+')
    foreach ($entry in $Later.Split(';')) {
        if ($entry.Length -eq 0) { continue }
        $i = $entry.IndexOf(':')
        $key = $entry.Substring(0, $i)
        if ($Skip.Length -gt 0 -and $key.Split('/')[0] -ceq $Skip) { continue }
        if ($Sources.Length -gt 0 -and $selected -cnotcontains $key) { continue }
        $now = $entry.Substring($i + 1)
        $was = ''
        foreach ($e in $Earlier.Split(';')) {
            if ($e.StartsWith($key + ':', [StringComparison]::Ordinal)) { $was = $e.Substring($key.Length + 1); break }
        }
        $out = Add-NSUsageFields $out (Get-NSUsageSubtract $now $was)
    }
    return $out
}

# Get-NSUsageGeneration <nightshift-dir> [shift-id] - the accounting start a checkpoint is keyed to.
# Mirrors ns_usage_generation.
function Get-NSUsageGeneration {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$ShiftId = '')
    $marks = Get-NSUsageMarksPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $marks -PathType Leaf)) { return $ShiftId }
    $lines = @([IO.File]::ReadAllLines($marks))
    if ($lines.Count -eq 0) { return $ShiftId }
    $arm = $lines[0].Split("`t")
    if ($arm.Length -ge 6 -and $arm[5]) { return $arm[5] }
    if ($ShiftId) { return $ShiftId }
    return $arm[0]
}

function Get-NSUsageLastItem {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $file = Get-NSUsageMarksPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return '' }
    $lines = @([IO.File]::ReadAllLines($file) | Where-Object { -not [string]::IsNullOrEmpty($_) })
    if ($lines.Length -lt 2) { return '' }
    $prev = $lines[$lines.Length - 2].Split("`t")
    $last = $lines[$lines.Length - 1].Split("`t")
    $pt = $(if ($prev.Length -ge 3) { $prev[2] } else { '' })
    $lt = $(if ($last.Length -ge 3) { $last[2] } else { '' })
    $seconds = [long]$last[0] - [long]$prev[0]
    $label = $(if ($last.Length -ge 2) { $last[1] } else { '' })
    return ((Get-NSUsageSubtract $lt $pt) + "`t" + $seconds + "`t" + $label)
}

function Get-NSUsageDuration {
    param([AllowEmptyString()][string]$Seconds)
    $s = 0
    if ([string]::IsNullOrEmpty($Seconds) -or -not [long]::TryParse($Seconds, [ref]$s)) {
        return 'unavailable'
    }
    if ($s -lt 60) { return ("{0}s" -f $s) }
    if ($s -lt 3600) { return ("{0}m {1}s" -f [math]::Floor($s / 60), ($s % 60)) }
    return ("{0}h {1}m" -f [math]::Floor($s / 3600), [math]::Floor(($s % 3600) / 60))
}

function Get-NSUsageSegmentCount {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return @(Get-NSUsageSegmentLines (Get-NSUsageStatePath $NightshiftDir)).Count
}

function Get-NSUsageHosts {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $lines = @(Get-NSUsageSegmentLines (Get-NSUsageStatePath $NightshiftDir))
    if ($lines.Count -eq 0) { return '' }
    $seen = New-Object 'System.Collections.Generic.List[string]'
    foreach ($line in $lines) {
        $p = $line.Split("`t")
        $pair = (($(if ($p.Length -ge 2) { $p[1] } else { '' })) + ' ' +
                 ($(if ($p.Length -ge 3) { $p[2] } else { '' })))
        if (-not $seen.Contains($pair)) { $null = $seen.Add($pair) }
    }
    $sorted = @($seen | Sort-Object -CaseSensitive)
    return ($sorted -join '; ')
}

function Get-NSUsageBoundSource {
    param([string]$NightshiftDir, $Session)
    $file = Get-NSUsageStatePath $NightshiftDir
    if (Test-NSReparsePoint $file) { return '' }
    $hostName = $Session.HostName
    if ($hostName -cnotin (Get-NSHostNames)) { return '' }
    $descriptor = Get-NSHostDescriptor $script:NSPluginRoot $hostName
    # A host that carries its figures on the payload keys them by conversation; the others by the
    # transcript the record names. Mirrors ns_usage_bound_source.
    $byPayload = [string]$descriptor['USAGE_SOURCE'] -ceq 'payload'
    $id = $Session.Transcript
    if ($byPayload) {
        $id = $Session.SessionId
        if ([string]$descriptor['CLI_WORKER'] -ceq '1' -and (Test-NSCursorWorkerRan $NightshiftDir)) { $id = Get-NSCursorWorkerId $NightshiftDir }
        if ($id) { $id = $hostName + ':' + $id }
    }
    if (-not $id) { return '' }
    $source = ''
    foreach ($line in (Get-NSUsageSegmentLines $file)) {
        $fields = $line.Split("`t")
        if ($fields.Length -lt 7 -or $fields[1] -cne $hostName -or -not $fields[6]) { continue }
        $segment = $fields[0]
        if ($segment -ceq $id -or $segment.StartsWith($id + '#', [StringComparison]::Ordinal) -or
            ($byPayload -and $segment.StartsWith($id + ':', [StringComparison]::Ordinal))) {
            $source = $hostName + '/' + $(if ($fields[2]) { $fields[2] } else { '-' })
        }
    }
    # A CLI worker's reading is keyed by the chat it ran, which is not always the session id.
    if (-not $source -and [string]$descriptor['CLI_WORKER'] -ceq '1') {
        $workerId = Get-NSCursorWorkerId $NightshiftDir
        if ($workerId) {
            $workerKey = $hostName + ':' + $workerId
            foreach ($line in (Get-NSUsageSegmentLines $file)) {
                $fields = $line.Split("`t")
                if ($fields.Length -lt 7 -or $fields[1] -cne $hostName -or -not $fields[6]) { continue }
                $segment = $fields[0]
                if ($segment -ceq $workerKey -or $segment.StartsWith($workerKey + '#', [StringComparison]::Ordinal) -or
                    ($byPayload -and $segment.StartsWith($workerKey + ':', [StringComparison]::Ordinal))) {
                    $source = $hostName + '/' + $(if ($fields[2]) { $fields[2] } else { '-' })
                }
            }
        }
    }
    return $source
}

function Get-NSUsageDimLabel {
    param([AllowEmptyString()][string]$Dimension)
    switch ($Dimension) {
        'cache_write' { return 'cache write' }
        'cache_read' { return 'cache read' }
        default { return $Dimension }
    }
}

# Get-NSGateTickedLabels <punch-list> - every ticked item's id, list order, as the report heads its
# section. A capital [X] is a tick here as it is in the counts. An item whose id cannot be read is
# 'item <n>', n its place among the ticked.
function Get-NSGateTickedLabels {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $labels = New-Object 'System.Collections.Generic.List[string]'
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf)) { return , $labels.ToArray() }
    foreach ($line in (Get-NSPunchItemsSection $PunchList)) {
        if ($line -cmatch '^- \[[xX-]\]') {
            $t = Get-NSItemLabel $line
            if ([string]::IsNullOrEmpty($t)) { $t = 'item ' + ($labels.Count + 1) }
            $labels.Add($t)
        }
    }
    return , $labels.ToArray()
}

# Closed items that still need a mark. Observing an open box records how many of its marks
# belong to earlier completions. Mirrors ns_gate_uncharged_labels.
function Get-NSGateUnchargedLabels {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$PunchList,
          [switch]$Observe)
    $charged = New-Object 'System.Collections.Generic.Dictionary[string,int]' ([StringComparer]::Ordinal)
    $ignored = New-Object 'System.Collections.Generic.Dictionary[string,int]' ([StringComparer]::Ordinal)
    $marks = Get-NSUsageMarksPath $NightshiftDir
    $reopened = Join-Path (Get-NSUsageDir $NightshiftDir) 'reopened.tsv'
    $reopenedLink = Test-NSReparsePoint $reopened
    if ($Observe -and $reopenedLink) { throw 'usage reopened-item ledger is a link' }
    if (-not $reopenedLink -and (Test-Path -LiteralPath $reopened -PathType Leaf)) {
        foreach ($row in [IO.File]::ReadLines($reopened)) {
            $fields = $row.Split("`t")
            $count = 0
            if ($fields.Length -eq 2 -and [int]::TryParse($fields[0], [ref]$count) -and $count -ge 0) {
                $ignored[$fields[1]] = $count
            }
        }
    }
    if ((Test-Path -LiteralPath $marks -PathType Leaf) -and -not (Test-NSReparsePoint $marks)) {
        $rows = 0
        foreach ($row in [IO.File]::ReadAllLines($marks)) {
            if ([string]::IsNullOrEmpty($row)) { continue }
            $rows++
            $fields = $row.Split("`t") + @('', '', '', '')
            $name = $fields[1]
            # The first mark is the shift arming, not an item, and only a tick closes an item: a
            # switch or a pause charges a span to an item that is still open.
            if ($rows -eq 1 -and $name -ceq 'arm') { continue }
            if ($fields[3] -cne '' -and $fields[3] -cne 'tick') { continue }
            if ($charged.ContainsKey($name)) { $charged[$name]++ } else { $charged[$name] = 1 }
        }
    }
    $labels = Get-NSGateTickedLabels $PunchList
    if ($Observe) {
        $closed = New-Object 'System.Collections.Generic.Dictionary[string,int]' ([StringComparer]::Ordinal)
        foreach ($label in $labels) { $closed[$label] = 1 + [int]$closed[$label] }
        $updates = New-Object Text.StringBuilder
        foreach ($item in (Get-NSItemRows $PunchList 'open')) {
            $label = $item.Label
            $count = [int]$charged[$label] - [int]$closed[$label]
            if ($count -le [int]$ignored[$label]) { continue }
            $ignored[$label] = $count
            [void]$updates.Append("$count`t$label`n")
        }
        if ($updates.Length -gt 0) { [IO.File]::AppendAllText($reopened, $updates.ToString(), $script:NSUtf8NoBom) }
    }
    $pending = New-Object 'System.Collections.Generic.List[string]'
    foreach ($label in $labels) {
        if ([int]$charged[$label] -gt [int]$ignored[$label]) { $charged[$label]--; continue }
        $pending.Add($label)
    }
    return , $pending.ToArray()
}

# Write-NSUsagePause <nightshift-dir> <reason> - a gap the runtime knows was not work.
#
# A session that ended and was revived, Esc, a usage-limit wait, or a shift held at STOP is
# wall-clock time nobody spent. The duration line lists it and subtracts it from working time.
function Write-NSUsagePause {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$Reason = '',
        [long]$At = 0)
    $dir = Get-NSUsageDir $NightshiftDir
    if (Test-NSReparsePoint $dir) { return $false }
    try { $null = New-Item -ItemType Directory -Path $dir -Force -ErrorAction Stop } catch { return $false }
    $why = $Reason
    if ([string]::IsNullOrEmpty($why)) { $why = 'paused' }
    $file = Join-Path $dir 'pauses.tsv'
    if (Test-NSReparsePoint $file) { return $false }
    $utf8 = New-Object Text.UTF8Encoding($false)
    $when = $(if ($At -gt 0) { $At } else { Get-NSUnixTime })
    try { [IO.File]::AppendAllText($file, ($when.ToString() + "`t" + $why + "`n"), $utf8) }
    catch { return $false }
    $marker = Join-Path $dir 'pause-open'
    if (Test-NSReparsePoint $marker) { return $false }
    try { [IO.File]::WriteAllText($marker, '', $utf8) }
    catch { return $false }
    return $true
}

# Write-NSUsageResume <nightshift-dir> [epoch] - work is under way again. Append the epoch to
# resumes.tsv and remove the open-pause marker. Zero means now. The same epoch a second time is
# the resume already recorded. A missing marker is a resume that was already closed. A symlink is
# not written through.
function Write-NSUsageResume {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [long]$At = 0)
    $dir = Get-NSUsageDir $NightshiftDir
    if ((Test-NSReparsePoint $dir) -or -not (Test-Path -LiteralPath $dir -PathType Container)) { return $false }
    $file = Join-Path $dir 'resumes.tsv'
    $marker = Join-Path $dir 'pause-open'
    if ((Test-NSReparsePoint $file) -or (Test-NSReparsePoint $marker)) { return $false }
    $when = $(if ($At -gt 0) { $At } else { Get-NSUnixTime })
    $utf8 = New-Object Text.UTF8Encoding($false)
    $seen = $false
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        foreach ($line in [IO.File]::ReadAllLines($file)) {
            if ($line -ceq $when.ToString()) { $seen = $true; break }
        }
    }
    if (-not $seen) {
        try { [IO.File]::AppendAllText($file, ($when.ToString() + "`n"), $utf8) }
        catch { return $false }
    }
    if (Test-Path -LiteralPath $marker) {
        try { Remove-Item -LiteralPath $marker -Force -ErrorAction Stop }
        catch { return $false }
    }
    return $true
}

# Get-NSUsageLastPause <nightshift-dir> - the epoch of the most recent recorded pause, or 0.
# Mirrors ns_usage_last_pause.
function Get-NSUsageLastPause {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $file = Join-Path (Get-NSUsageDir $NightshiftDir) 'pauses.tsv'
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return [long]0 }
    $last = [long]0
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        $field = ($line -split "`t")[0]
        if ($field -match '^[0-9]+$' -and [long]$field -gt $last) { $last = [long]$field }
    }
    return $last
}

# Get-NSUsageResumedAt <nightshift-dir> <epoch> - when work was next seen after a pause: the earlier
# of the first mark after it and the first resume at or after it. Empty when there is neither.
function Get-NSUsageResumedAt {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][long]$After)
    $mark = ''
    $file = Get-NSUsageMarksPath $NightshiftDir
    if ((Test-Path -LiteralPath $file -PathType Leaf) -and -not (Test-NSReparsePoint $file)) {
        foreach ($line in @([IO.File]::ReadAllLines($file))) {
            if ([string]::IsNullOrEmpty($line)) { continue }
            $at = $line.Split("`t")[0]
            if ($at -notmatch '^[0-9]+$') { continue }
            if ([long]$at -gt $After) { $mark = $at; break }
        }
    }
    $resume = ''
    $resumeFile = Join-Path (Get-NSUsageDir $NightshiftDir) 'resumes.tsv'
    if ((Test-Path -LiteralPath $resumeFile -PathType Leaf) -and -not (Test-NSReparsePoint $resumeFile)) {
        $best = -1L
        foreach ($line in @([IO.File]::ReadAllLines($resumeFile))) {
            if ([string]::IsNullOrEmpty($line)) { continue }
            $atText = ($line -split "`t")[0]
            if ($atText -notmatch '^[0-9]+$') { continue }
            $at = [long]$atText
            if ($at -ge $After -and ($best -lt 0 -or $at -lt $best)) { $best = $at }
        }
        if ($best -ge 0) { $resume = [string]$best }
    }
    if ($mark.Length -eq 0 -and $resume.Length -eq 0) { return '' }
    if ($mark.Length -eq 0) { return $resume }
    if ($resume.Length -eq 0) { return $mark }
    if ([long]$resume -lt [long]$mark) { return $resume }
    return $mark
}

# Get-NSUsagePausedBetween <nightshift-dir> <from> <to> - how long was recorded as not-work inside one
# span, and why: `<seconds>`t<reason>`, empty when the runtime knows of no gap.
#
# Only a pause at or after <from> and before <to> counts. Lines that share one epoch are one pause,
# and the first line gives the reason. A counted pause ends at the earliest of the first mark after
# it, the first resume at or after it, the next later pause epoch anywhere in pauses.tsv, and <to>.
# A pause neither a mark nor a resume followed is still open and is left out rather than guessed at.
function Get-NSUsagePausedBetween {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][long]$From,
          [Parameter(Mandatory = $true)][long]$To)
    $file = Join-Path (Get-NSUsageDir $NightshiftDir) 'pauses.tsv'
    if (Test-NSReparsePoint $file) { return '' }
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return '' }
    $epochs = New-Object Collections.Generic.List[long]
    $reasons = New-Object Collections.Generic.List[string]
    $seen = New-Object 'System.Collections.Generic.HashSet[long]'
    foreach ($line in @([IO.File]::ReadAllLines($file))) {
        $parts = $line.Split("`t")
        $atText = $parts[0]
        if ($atText -notmatch '^[0-9]+$') { continue }
        $at = [long]$atText
        if (-not $seen.Add($at)) { continue }
        $epochs.Add($at)
        $reasons.Add($(if ($parts.Length -ge 2) { $parts[1] } else { '' }))
    }
    $total = [long]0
    $lastReason = ''
    for ($i = 0; $i -lt $epochs.Count; $i++) {
        $at = $epochs[$i]
        if ($at -lt $From -or $at -ge $To) { continue }
        $next = Get-NSUsageResumedAt $NightshiftDir $at
        if ([string]::IsNullOrEmpty($next)) { continue }
        $end = [long]$next
        $nextPause = -1L
        foreach ($other in $epochs) {
            if ($other -gt $at -and ($nextPause -lt 0 -or $other -lt $nextPause)) { $nextPause = $other }
        }
        if ($nextPause -ge 0 -and $nextPause -lt $end) { $end = $nextPause }
        if ($To -lt $end) { $end = $To }
        $total += ($end - $at)
        $lastReason = $reasons[$i]
    }
    if ($total -le 0) { return '' }
    return ([string]$total + "`t" + $lastReason)
}

# Get-NSUsagePausesByReason <nightshift-dir> <from> <to> - the not-work inside one span, one entry
# per reason in the order each was first recorded. Each gap is measured exactly as
# Get-NSUsagePausedBetween measures it, so the entries sum to its total. A reason whose total is 0
# is left out.
function Get-NSUsagePausesByReason {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][long]$From,
          [Parameter(Mandatory = $true)][long]$To)
    $result = New-Object Collections.Generic.List[object]
    $file = Join-Path (Get-NSUsageDir $NightshiftDir) 'pauses.tsv'
    $marksFile = Get-NSUsageMarksPath $NightshiftDir
    if ((Test-NSReparsePoint $file) -or -not (Test-Path -LiteralPath $file -PathType Leaf) -or
        -not (Test-Path -LiteralPath $marksFile -PathType Leaf)) { return , $result.ToArray() }
    $epochs = New-Object Collections.Generic.List[long]
    $whys = New-Object Collections.Generic.List[string]
    $seen = New-Object 'System.Collections.Generic.HashSet[long]'
    foreach ($line in @([IO.File]::ReadAllLines($file))) {
        $parts = $line.Split("`t")
        if ($parts[0] -cnotmatch '^[0-9]+$') { continue }
        $at = [long]$parts[0]
        if (-not $seen.Add($at)) { continue }
        $epochs.Add($at)
        $whys.Add($(if ($parts.Length -ge 2 -and $parts[1].Length -gt 0) { $parts[1] } else { 'paused' }))
    }
    $order = New-Object Collections.Generic.List[string]
    $totals = New-Object 'Collections.Generic.Dictionary[string,long]' ([StringComparer]::Ordinal)
    for ($i = 0; $i -lt $epochs.Count; $i++) {
        $at = $epochs[$i]
        if ($at -lt $From -or $at -ge $To) { continue }
        $next = Get-NSUsageResumedAt $NightshiftDir $at
        if ([string]::IsNullOrEmpty($next)) { continue }
        $resumed = [long]$next
        $nextPause = -1L
        foreach ($other in $epochs) {
            if ($other -gt $at -and ($nextPause -lt 0 -or $other -lt $nextPause)) { $nextPause = $other }
        }
        $end = $resumed
        if ($nextPause -ge 0 -and $nextPause -lt $end) { $end = $nextPause }
        if ($end -gt $To) { $end = $To }
        $why = $whys[$i]
        if (-not $totals.ContainsKey($why)) {
            $order.Add($why)
            $totals[$why] = 0
        }
        $totals[$why] += ($end - $at)
    }
    foreach ($why in $order) {
        if ($totals[$why] -gt 0) { $result.Add([pscustomobject]@{ Reason = $why; Seconds = $totals[$why] }) }
    }
    return , $result.ToArray()
}

# What the shift cost, written where the item's section is, at the moment the item is ticked. Marks
# are the boundaries: a tick, a change of the item being worked, a shift ending with an item open.
# Everything spent between two marks belongs to the item the second one names.
function Invoke-NSGateUsageTick {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir,
          [Parameter(Mandatory = $true)][string]$Project, [Parameter(Mandatory = $true)][string]$Label)
    if (-not (Test-Path -LiteralPath $NightshiftDir -PathType Container)) { return $false }
    if (-not (Test-NSReceiptsEnabled $Project)) { return $false }
    # A tick noticed late, because no hook ran when the box was ticked, takes its moment and running
    # totals from the session transcript, so the item is charged for its own span.
    $since = [long]0
    $marks = Get-NSUsageMarksPath $NightshiftDir
    if (Test-Path -LiteralPath $marks -PathType Leaf) {
        foreach ($markLine in [IO.File]::ReadAllLines($marks)) {
            $first = $markLine.Split("`t")[0]
            if ($first -match '^[0-9]+$') { $since = [long]$first }
        }
    }
    $late = Get-NSUsageLateTick $NightshiftDir $Label $since
    if ($null -ne $late) {
        Write-NSControlLog $NightshiftDir ('gate: "' + $Label + '" was ticked at ' + (Get-NSLocalTime ([string]$late.At) -Seconds) + ' and recorded late; its time and tokens come from the session transcript')
        if (-not (Write-NSUsageMark $NightshiftDir $Label 'tick' $late.At $late.Total $late.HostTotals)) { return $false }
    }
    elseif (-not (Write-NSUsageMark $NightshiftDir $Label 'tick')) { return $false }
    $receipt = Get-NSReceiptPath $Project $Label
    # The tick closes the item's last session; the receipt's runtime section, Tokens and Time totals
    # included, is redrawn from every session it holds (Add-NSReceiptSession).
    # A stopped item, closed at its hard budget, ends its span as stopped: never as ticked.
    $stopped = @((Get-NSItemRows (Get-NSLayoutPath $NightshiftDir 'punch-list') 'stopped') | ForEach-Object { $_.Label }) -ccontains $Label
    Invoke-NSGateSessionRow $NightshiftDir $Project $Label $(if ($stopped) { 'stopped' } else { 'ticked' })
    Remove-NSBudgetRecord $NightshiftDir $Label
    Update-NSReceiptLabel $receipt $Label
    Invoke-NSFileMapTick $NightshiftDir $Project $Label
    Invoke-NSArchitectureTick $NightshiftDir $Project $Label
    Write-NSEvidenceRecord $NightshiftDir $Project $Label
    $due = Get-NSLayoutPath $NightshiftDir 'receipt-due'
    if (Test-Path -LiteralPath $due -PathType Leaf) { Remove-Item -LiteralPath $due -Force -ErrorAction SilentlyContinue }
    Write-NSReceiptsIndex $Project
    return $true
}

# Invoke-NSGateSessionRow <nightshift-dir> <project> <label> <ended> - the span the last mark just
# closed, recorded as one session in the item's receipt, with every token dimension, the recorded
# pause, the hosts and models whose readings moved, the work target's commits inside the span and
# the receipt's progress note. A row on another host than the one before it is a handoff. Mirrors
# ns_gate_session_row.
function Invoke-NSGateSessionRow {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project,
          [Parameter(Mandatory = $true)][string]$Label, [Parameter(Mandatory = $true)][string]$Ended)
    $span = Get-NSUsageLastItem $NightshiftDir
    if ([string]::IsNullOrEmpty($span)) { return }
    $parts = $span.Split("`t")
    $lines = @([IO.File]::ReadAllLines((Get-NSUsageMarksPath $NightshiftDir)) | Where-Object { -not [string]::IsNullOrEmpty($_) })
    $prevMark = $(if ($lines.Length -ge 2) { $lines[$lines.Length - 2].Split("`t") } else { @() })
    $lastMark = $lines[$lines.Length - 1].Split("`t")
    $earlier = $(if ($prevMark.Length -ge 5) { $prevMark[4] } else { '' })
    $later = $(if ($lastMark.Length -ge 5) { $lastMark[4] } else { '' })
    $fields = $parts[0]
    $hosts = Get-NSUsageSpanHosts $earlier $later
    $source = $hosts
    if (-not $hosts) {
        $session = Read-NSSession $NightshiftDir
        if ($null -ne $session) {
            $source = Get-NSUsageBoundSource $NightshiftDir $session
            $hosts = if ($source) { $source } else { $session.HostName + '/-' }
            if (-not $source) { $fields = '' }
        }
    }
    # Cursor's readings are attributed by turn. The other hosts contribute only their own figures.
    if (($earlier + $later).Length -gt 0 -and ($source -or -not $hosts)) {
        $fields = Get-NSUsageSpanFields $earlier $later 'cursor' $source
    }
    $end = [long]0
    if (-not [long]::TryParse($lines[$lines.Length - 1].Split("`t")[0], [ref]$end)) { return }
    $start = $end - [long]$parts[1]
    $paused = [long]0
    $why = ''
    $gap = Get-NSUsagePausedBetween $NightshiftDir $start $end
    if (-not [string]::IsNullOrEmpty($gap)) {
        $gp = $gap.Split("`t")
        $paused = [long]$gp[0]
        if ($gp.Length -ge 2) { $why = $gp[1] }
    }
    $work = [string]([math]::Max([long]0, $end - $start - $paused))
    $pausedText = [string]$paused
    if ((Get-NSReceiptsField $Project 'duration') -ceq 'off') { $work = 'off'; $pausedText = 'off' }
    $extras = @()
    if ((Get-NSReceiptsField $Project 'usage') -ceq 'off') {
        $in = 'off'
        $out = 'off'
        $extras += @('cw=off', 'cr=off', 'rea=off')
    }
    else {
        $in = Get-NSUsageField $fields 'input'
        $out = Get-NSUsageField $fields 'output'
        foreach ($d in @(@('cache_write', 'cw'), @('cache_read', 'cr'), @('reasoning', 'rea'))) {
            $v = Get-NSUsageField $fields $d[0]
            $extras += ($d[1] + '=' + $(if ($v) { $v } else { '-' }))
        }
    }
    $extras += ('paused=' + $pausedText)
    if ($why.Length -gt 0) { $extras += ('why=' + (ConvertTo-NSReceiptEncoded $why)) }
    if ($hosts.Length -eq 0) { $hosts = (Get-NSUsageHosts $NightshiftDir).Replace('; ', '+').Replace(' ', '/') }
    if ($hosts.Length -gt 0) { $extras += ('host=' + $hosts) }
    # The transcript names the model and not the effort. The launch record does.
    $launchEffort = Get-NSSessionLaunchEffort $NightshiftDir
    if ($launchEffort.Length -gt 0) { $extras += ('effort=' + $launchEffort) }
    $commits = ''
    try {
        if ((Get-NSWorkMode $Project) -ceq 'repository') {
            $target = Resolve-NSWorkTarget $Project
            if (-not [string]::IsNullOrEmpty($target)) {
                $log = @(& git -C $target log ('--since=@' + $start) ('--until=@' + $end) '--format=%h' 2>$null)
                if ($LASTEXITCODE -eq 0) { $commits = (@($log | Where-Object { $_.Length -gt 0 }) -join ',') }
            }
        }
    }
    catch { $commits = '' }
    if ($commits.Length -gt 0) { $extras += ('commits=' + $commits) }
    $receipt = Get-NSReceiptPath $Project $Label
    $note = Get-NSReceiptProgressNote $receipt
    if ($note.Length -gt 0) { $extras += ('note=' + (ConvertTo-NSReceiptEncoded $note)) }
    $hasLimit = $false
    foreach ($v in @('soft', 'hard')) {
        $at = Get-NSBudgetReached $NightshiftDir $Label $v
        if ($at.Length -eq 0) { continue }
        $extras += ($v + '=' + $at)
        if (-not $hasLimit) { $extras += ('limit=' + (ConvertTo-NSReceiptEncoded (Get-NSBudgetText $Project $Label))); $hasLimit = $true }
    }
    $prev = Get-NSReceiptSessionData $receipt
    $prevLine = $(if ($prev.Count -gt 0) { $prev[$prev.Count - 1] } else { '' })
    $sid = ''
    $state = Get-NSShiftPolicyState $Project
    if ($state['state'] -ceq 'valid') { $sid = [string]$state['policy']['shiftId'] }
    $generation = Get-NSUsageGeneration $NightshiftDir $sid
    $extras += ('checkpoint=' + $generation + ':' + $lines.Length)
    if ((Get-NSReceiptsField $Project 'usage') -cne 'off') {
        Resolve-NSUsageTurns $NightshiftDir $Label $lines.Length
        foreach ($t in (Get-NSUsageTurnsFor $NightshiftDir $Label $lines.Length)) { $extras += ('turn=' + $t) }
    }
    $seenFile = Join-Path (Get-NSUsageDir $NightshiftDir) 'inbox-seen'
    $newPark = New-Object Collections.Generic.List[string]
    $newSnag = New-Object Collections.Generic.List[string]
    if ((Test-Path -LiteralPath $seenFile -PathType Leaf) -and -not (Test-NSReparsePoint $seenFile)) {
        $known = @{}
        foreach ($seenLine in @([IO.File]::ReadAllLines($seenFile))) {
            if ([string]::IsNullOrEmpty($seenLine)) { continue }
            $tab = $seenLine.IndexOf("`t")
            if ($tab -lt 1) { continue }
            $known[$seenLine.Substring(0, $tab) + "`t" + $seenLine.Substring($tab + 1)] = $true
        }
        foreach ($kind in @('parking-lot', 'snag-log')) {
            if ($kind -ceq 'parking-lot') { $dest = $newPark } else { $dest = $newSnag }
            $once = @{}
            foreach ($key in [string[]](Get-NSInboxKeys $NightshiftDir $kind)) {
                if ([string]::IsNullOrEmpty($key) -or $once.ContainsKey($key)) { continue }
                $once[$key] = $true
                if (-not $known.ContainsKey($kind + "`t" + $key)) { [void]$dest.Add($key) }
            }
        }
    }
    if ($newPark.Count -gt 0) { $extras += ('parked=' + $newPark.Count) }
    if ($newSnag.Count -gt 0) { $extras += ('snags=' + $newSnag.Count) }
    $wrote = $true
    try {
        Add-NSReceiptSession $receipt $Label $(if ($sid) { $sid } else { '-' }) `
            $start $end $work $(if ($in) { $in } else { '-' }) $(if ($out) { $out } else { '-' }) $Ended ($extras -join ' ')
    }
    catch { $wrote = $false }
    if ($wrote -and (Test-Path -LiteralPath $seenFile -PathType Leaf) -and -not (Test-NSReparsePoint $seenFile)) {
        $remember = New-Object System.Text.StringBuilder
        foreach ($key in $newPark) { [void]$remember.Append('parking-lot' + "`t" + $key + "`n") }
        foreach ($key in $newSnag) { [void]$remember.Append('snag-log' + "`t" + $key + "`n") }
        if ($remember.Length -gt 0) {
            [IO.File]::AppendAllText($seenFile, $remember.ToString(), (New-Object Text.UTF8Encoding($false)))
        }
    }
    Write-NSGateHandoffLog $NightshiftDir $Label $prevLine $hosts
}

# Write-NSGateHandoffLog <nightshift-dir> <label> <previous-session-line> <hosts> - when the session
# that just closed ran on another host or model than the one before it, record the handoff and what
# the outgoing session left. Mirrors ns_gate_handoff_log.
function Write-NSGateHandoffLog {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Label,
          [AllowEmptyString()][string]$Previous, [AllowEmptyString()][string]$Hosts)
    if ([string]::IsNullOrEmpty($Previous) -or [string]::IsNullOrEmpty($Hosts)) { return }
    $was = Get-NSSessionExtra $Previous 'host'
    if ($was.Length -eq 0 -or $was -ceq $Hosts) { return }
    $commits = Get-NSSessionExtra $Previous 'commits'
    $note = ConvertFrom-NSReceiptEncoded (Get-NSSessionExtra $Previous 'note')
    $line = ('handoff {0} {1} {0} {2} {3} {4} {0} outgoing commits: {5}' -f $script:NSDot, $Label,
        (Get-NSSessionHostWords $was), [char]0x2192, (Get-NSSessionHostWords $Hosts),
        $(if ($commits.Length -gt 0) { $commits.Replace(',', ', ') } else { 'none' }))
    if ($note.Length -gt 0) { $line += ' ' + $script:NSDot + ' last note: ' + $note }
    Write-NSControlLog $NightshiftDir $line
}

# Test-NSGateItemOpen <punch-list> <label> - true when that item is still an open box.
function Test-NSGateItemOpen {
    param([Parameter(Mandatory = $true)][string]$PunchList, [Parameter(Mandatory = $true)][string]$Label)
    foreach ($row in (Get-NSItemRows $PunchList 'open')) {
        if ($row.Label -ceq $Label) { return $true }
    }
    return $false
}

# Get-NSGateSessionEnd <nightshift-dir> <label> - how a session that is not a tick ended: blocked when
# a parked decision records the item as stalled, switched away otherwise.
function Get-NSGateSessionEnd {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Label)
    $lot = Get-NSParkingEntries $NightshiftDir
    if ((-not [string]::IsNullOrEmpty($lot)) -and (Test-Path -LiteralPath $lot -PathType Leaf) -and -not (Test-NSReparsePoint $lot)) {
        foreach ($line in [IO.File]::ReadAllLines($lot)) {
            if ($line.Contains($Label) -and $line -match 'stalled') { return 'blocked' }
        }
    }
    return 'switched-away'
}

# Test-NSGateUsageAccounting <nightshift-dir> <project> - true when an armed shift with the receipts
# and usage on is keeping marks, which is when the item being worked is followed.
function Test-NSGateUsageAccounting {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project)
    if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'armed') -PathType Leaf)) { return $false }
    if (-not (Test-NSReceiptsEnabled $Project)) { return $false }
    return ((Get-NSUsageMarkCount $NightshiftDir) -gt 0)
}

# Invoke-NSGateUsageSwitch <nightshift-dir> <project> <active> - follow the item being worked. When it
# changes, the span so far closes on the item that was being worked, which gets a session, and the
# running span is charged to the new one from here.
function Invoke-NSGateUsageSwitch {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project,
          [AllowEmptyString()][string]$Active)
    if ([string]::IsNullOrEmpty($Active)) { return }
    # The pulse runs this on every tool call, so the common case, the same item still being worked,
    # is decided before anything reads the rules.
    $owner = Get-NSUsageActive $NightshiftDir
    if ($owner -ceq $Active) { return }
    if (-not (Test-NSGateUsageAccounting $NightshiftDir $Project)) { return }
    if (-not [string]::IsNullOrEmpty($owner) -and (Test-NSGateItemOpen (Get-NSLayoutPath $NightshiftDir 'punch-list') $owner)) {
        $null = Write-NSUsageMark $NightshiftDir $owner 'switch'
        Invoke-NSGateSessionRow $NightshiftDir $Project $owner (Get-NSGateSessionEnd $NightshiftDir $owner)
    }
    Set-NSUsageActive $NightshiftDir $Active
}

# Invoke-NSGateUsageHandback <nightshift-dir> <project> - a helper clocking out closes the session of the
# item it worked, which its coordinator merges and ticks. Mirrors ns_gate_usage_handback.
function Invoke-NSGateUsageHandback {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project)
    if (-not (Test-NSGateUsageAccounting $NightshiftDir $Project)) { return }
    $owner = Get-NSUsageActive $NightshiftDir
    if ([string]::IsNullOrEmpty($owner)) { return }
    $null = Write-NSUsageMark $NightshiftDir $owner 'switch'
    Invoke-NSGateSessionRow $NightshiftDir $Project $owner 'switched-away'
    Set-NSUsageActive $NightshiftDir
    Write-NSReceiptsIndex $Project
}

# Invoke-NSGateUsageFlush <nightshift-dir> <project> [epoch] - a shift ending with an item open closes that
# item's session as paused. The next shift continues the same receipt.
function Invoke-NSGateUsageFlush {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project,
          [long]$At = (Get-NSUnixTime))
    if (-not (Test-NSGateUsageAccounting $NightshiftDir $Project)) { return }
    $owner = Get-NSUsageActive $NightshiftDir
    if ([string]::IsNullOrEmpty($owner)) { return }
    if (Test-NSGateItemOpen (Get-NSLayoutPath $NightshiftDir 'punch-list') $owner) {
        $null = Write-NSUsageMark $NightshiftDir $owner 'pause' $At
        Invoke-NSGateSessionRow $NightshiftDir $Project $owner 'paused'
    }
    Set-NSUsageActive $NightshiftDir
}

# Each Start sets a new accounting boundary in the same ledger and selects the first open box.
function Invoke-NSGateUsageStart {
    param([string]$NightshiftDir, [string]$Project, [string]$PunchList, [long]$PriorEnd = 0)
    if (-not (Test-NSReceiptsEnabled $Project)) { return }
    $open = Get-NSItemRows $PunchList 'open'
    if ($open.Count -eq 0) { return }
    $ref = Get-NSUsageStartRef $NightshiftDir
    $marks = Get-NSUsageMarksPath $NightshiftDir
    if ((Test-NSReparsePoint $ref) -or (Test-NSReparsePoint $marks)) { throw 'usage baseline path is a link' }
    $null = New-Item -ItemType Directory -Path (Get-NSUsageDir $NightshiftDir) -Force
    if ((Test-Path -LiteralPath $marks -PathType Leaf) -and (Get-Item -LiteralPath $marks).Length -gt 0) {
        $last = [IO.File]::ReadLines($marks) | Select-Object -Last 1
        $epoch = 0L
        # A Stop from an older runtime can leave the previous span open.
        if ([long]::TryParse($last.Split("`t")[0], [ref]$epoch) -and $epoch -lt $PriorEnd) {
            Invoke-NSGateUsageFlush $NightshiftDir $Project $PriorEnd
        }
        $null = Get-NSGateUnchargedLabels $NightshiftDir $PunchList -Observe
        $null = Write-NSUsageMark $NightshiftDir '' 'resume'
    }
    [IO.File]::WriteAllText($ref, '', $script:NSUtf8NoBom)
    Set-NSUsageActive $NightshiftDir $open[0].Label
}

# Each completion gets one mark. An observed open box supersedes its earlier completion.
function Invoke-NSGateUsageSync {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project,
          [Parameter(Mandatory = $true)][string]$PunchList, [Parameter(Mandatory = $true)][int]$Ticked,
          [string[]]$Transcripts = @())
    if (-not (Test-Path -LiteralPath $NightshiftDir -PathType Container)) { return $false }
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf)) { return $false }
    # Accounting belongs to an armed shift with the report on. Before Start there is no shift to
    # bill, and an arm mark written then would stand in the way of the baseline arming records.
    if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'armed') -PathType Leaf)) { return $false }
    if (-not (Test-NSReceiptsEnabled $Project)) { return $false }
    if ($Ticked -lt 0) { return $false }
    if ((Get-NSUsageMarkCount $NightshiftDir) -le 0) { $null = Write-NSUsageMarkArm $NightshiftDir $Transcripts }
    # A helper never ticks: the boxes it sees ticked are its coordinator's, and are billed there. Its
    # own item's session closes when the helper clocks out.
    if ((Get-NSHelperParent $NightshiftDir).Length -gt 0) { return $true }
    [string[]]$labels = Get-NSGateUnchargedLabels $NightshiftDir $PunchList -Observe
    if ($null -eq $labels -or $labels.Count -eq 0) { return $true }
    # The span running now belongs to the item being worked. When that item is among the newly
    # ticked it closes first; when it is still open it closes as a switch, so a box ticked for work
    # done earlier is not charged for the work in hand.
    $owner = Get-NSUsageActive $NightshiftDir
    if (-not [string]::IsNullOrEmpty($owner)) {
        $at = [Array]::IndexOf([string[]]$labels, $owner)
        if ($at -ge 0) {
            $rest = New-Object Collections.Generic.List[string]
            for ($i = 0; $i -lt $labels.Count; $i++) { if ($i -ne $at) { $rest.Add($labels[$i]) } }
            $labels = @($owner) + $rest.ToArray()
        }
        elseif (Test-NSGateItemOpen $PunchList $owner) {
            $null = Write-NSUsageMark $NightshiftDir $owner 'switch'
            Invoke-NSGateSessionRow $NightshiftDir $Project $owner (Get-NSGateSessionEnd $NightshiftDir $owner)
        }
    }
    foreach ($label in $labels) {
        if (-not (Invoke-NSGateUsageTick $NightshiftDir $Project $label)) { return $false }
    }
    Set-NSUsageActive $NightshiftDir
    return $true
}

# Read-NSUsageCursor <payload> - the counter from a Cursor stop payload.
#
# Cursor delivers the figures on the hook payload itself; there is no transcript to read. The fields
# are optional and undocumented, so each is read defensively: a payload without them is not zero
# usage, it is no measurement, and the caller says `unavailable`.
function Read-NSUsageCursor {
    param([AllowEmptyString()][string]$Payload)
    if ([string]::IsNullOrEmpty($Payload)) { return $null }
    $input = Get-NSUsageNumber $Payload 'input_tokens'
    $output = Get-NSUsageNumber $Payload 'output_tokens'
    if ($input -lt 0 -and $output -lt 0) { return $null }
    $cacher = Get-NSUsageNumber $Payload 'cache_read_tokens'
    $cachew = Get-NSUsageNumber $Payload 'cache_write_tokens'
    $model = Get-NSUsageString $Payload 'model'
    $generation = Get-NSUsageString $Payload 'generation_id'
    if ([string]::IsNullOrEmpty($generation)) { $generation = '0' }
    $parts = New-Object 'System.Collections.Generic.List[string]'
    if ($input -ge 0) { $null = $parts.Add('input=' + $input) }
    if ($cachew -ge 0) { $null = $parts.Add('cache_write=' + $cachew) }
    if ($cacher -ge 0) { $null = $parts.Add('cache_read=' + $cacher) }
    if ($output -ge 0) { $null = $parts.Add('output=' + $output) }
    return (($parts -join ',') + "`t0`t" + $model + "`t" + $generation)
}

# Get-NSUsageSubagents <transcript> - the subagent transcripts belonging to one session, if any.
#
# A Task-spawned agent writes its own file beside the session's, and its usage is there rather than
# in the parent. Only this session's own directory is looked at.
function Get-NSUsageSubagents {
    param([Parameter(Mandatory = $true)][string]$Path)
    $dir = [IO.Path]::GetDirectoryName($Path)
    if ([string]::IsNullOrEmpty($dir)) { return @() }
    $base = [IO.Path]::GetFileName($Path)
    if ($base.EndsWith('.jsonl', [StringComparison]::Ordinal)) {
        $base = $base.Substring(0, $base.Length - 6)
    }
    $sub = Join-Path (Join-Path $dir $base) 'subagents'
    if (Test-NSReparsePoint $sub) { return @() }
    if (-not (Test-Path -LiteralPath $sub -PathType Container)) { return @() }
    return @(Get-ChildItem -LiteralPath $sub -File -Filter 'agent-*.jsonl' -ErrorAction SilentlyContinue |
        Sort-Object -Property FullName |
        ForEach-Object { $_.FullName })
}

# Invoke-NSPulseUsage <ns> <host> <session-id> <source> - take one reading, if the owner wants usage
# measured.
#
# The pulse fires on every tool call, so the reading rides on something that was going to happen
# anyway. The arm mark is stood up first, with the transcripts beside it: whatever the setting-up
# conversation already wrote is where reading begins, not byte zero.
function Invoke-NSPulseUsage {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir,
          [Parameter(Mandatory = $true)][string]$HostName,
          [AllowEmptyString()][string]$SessionId,
          [AllowEmptyString()][string]$Source)
    if ([string]::IsNullOrEmpty($Source)) { return $false }
    if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'armed') -PathType Leaf)) { return $false }
    if (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'stop')) { return $false }
    $project = [IO.Path]::GetDirectoryName($NightshiftDir)
    if (-not (Test-NSReceiptsEnabled $project)) { return $false }
    if ((Get-NSReceiptsField $project 'usage') -ceq 'off') { return $false }
    # How the reading is taken, and where the shift's own start is stood up, is the host's.
    return [bool](Invoke-NSHostBehaviour $HostName 'Read-NSHostUsage' @($NightshiftDir, $SessionId, $Source))
}

# Invoke-NSPulseTurn <ns> <turn-identity> <turn-fields> - record which items this Cursor turn
# covered: the items ticked inside it, whose sessions closed before its reading arrived, and the item
# still being worked. The closed sessions take the reading now; the open one takes it when it closes.
# Mirrors ns_pulse_turn.
function Invoke-NSPulseTurn {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [string]$Identity, [string]$Fields,
          [AllowEmptyString()][string]$Model = '')
    if ($Model -notmatch '^[A-Za-z0-9._:+-]*$') { $Model = '' }
    $ticks = @(Get-NSUsageCursorTurn $NightshiftDir $Identity)
    $project = [IO.Path]::GetDirectoryName($NightshiftDir)
    $covered = New-Object Collections.Generic.List[string]
    $labels = New-Object Collections.Generic.List[string]
    foreach ($t in $ticks) {
        $p = $t.Split("`t")
        if ($p[0].Length -eq 0) { continue }
        $covered.Add((ConvertTo-NSUsageTurnEncoded $p[0]) + '@' + $p[1])
        $labels.Add($p[0])
    }
    $active = Get-NSUsageActive $NightshiftDir
    if ($active.Length -gt 0 -and -not $labels.Contains($active)) { $covered.Add((ConvertTo-NSUsageTurnEncoded $active) + '@open') }
    if (-not (Write-NSUsageTurnNote $NightshiftDir $Identity $Fields ($covered -join ';'))) { return }
    $sid = ''
    $state = Get-NSShiftPolicyState $project
    if ($state['state'] -ceq 'valid') { $sid = [string]$state['policy']['shiftId'] }
    $generation = Get-NSUsageGeneration $NightshiftDir $sid
    $wrote = $false
    foreach ($entry in (Get-NSUsageTurnCovered $NightshiftDir $Identity).Split(';')) {
        $at = $entry.LastIndexOf('@')
        if ($at -lt 1) { continue }
        $nr = $entry.Substring($at + 1)
        if ($nr -cnotmatch '^[0-9]+$') { continue }
        $label = ConvertFrom-NSUsageTurnEncoded $entry.Substring(0, $at)
        Set-NSReceiptTurns (Get-NSReceiptPath $project $label) $label ($generation + ':' + $nr) `
            (Get-NSUsageTurnsFor $NightshiftDir $label ([long]$nr)) $Model
        $wrote = $true
    }
    if ($wrote) { Write-NSReceiptsIndex $project }
}

# Invoke-NSPulseMarks <ns> <project> - mark every item ticked since the last mark, at this moment.
#
# The gate marks on a stop attempt, so two items ticked between stops both get the reading taken at
# the stop. The pulse fires on the tool call that ticked the box, so a mark taken here carries the
# reading at the moment the work finished. It calls the gate's own sync: one code path writes the
# marks and the report lines, whichever side gets there first.
function Invoke-NSPulseMarks {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project,
          [AllowEmptyString()][string]$Source = '')
    if (-not (Test-Path -LiteralPath $NightshiftDir -PathType Container)) { return $false }
    if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'armed') -PathType Leaf)) { return $false }
    $punch = Get-NSLayoutPath $NightshiftDir 'punch-list'
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf)) { return $false }
    $counts = Get-NSBoxCounts $punch
    if (-not $counts.Readable) { return $false }
    $transcripts = @()
    if (-not [string]::IsNullOrEmpty($Source) -and (Test-Path -LiteralPath $Source -PathType Leaf)) { $transcripts = @($Source) }
    # Marks are written under the site lock: two pulses deciding at once that the same box is unmarked
    # would both mark it. A pulse that cannot take the lock leaves the marks to the holder.
    $mutex = Enter-NSMutex $NightshiftDir '.lock.d'
    if ($null -eq $mutex) { return $false }
    try {
        $stop = Get-NSLayoutPath $NightshiftDir 'stop'
        if (Test-Path -LiteralPath $stop) { return $true }
        $marker = Join-Path (Get-NSUsageDir $NightshiftDir) 'pause-open'
        if (Test-Path -LiteralPath $marker -PathType Leaf) {
            $null = Write-NSUsageResume $NightshiftDir
        }
        $synced = Invoke-NSGateUsageSync $NightshiftDir $Project $punch $counts.Ticked $transcripts
        # Then follow the item being worked, so a stretch spent on one item is not charged to another.
        Invoke-NSGateUsageSwitch $NightshiftDir $Project (Get-NSActiveItem $Project)
    }
    finally { Exit-NSMutex $mutex }
    return $synced
}

# Get-NSActiveItem <workspace> - the item being worked: the open item whose receipt the model wrote
# last since Start, or the active span or first open item when none was written. Runtime refreshes
# preserve a receipt's time. Ties go to the earlier item.
function Get-NSActiveItem {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $ns = Join-Path $Workspace '.nightshift'
    $punch = Get-NSLayoutPath $ns 'punch-list'
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf)) { return '' }
    # A helper works the one item its record names, and its coordinator never takes for its own an
    # item a running helper holds, though both write receipts in the same folder.
    $run = [string]$env:NIGHTSHIFT_RUN
    if ($run.Length -gt 0) {
        $mine = Get-NSLayoutHelperField $ns $run 'item'
        if ($mine.Length -gt 0) {
            foreach ($row in (Get-NSItemRows $punch 'open')) { if ($row.Id -ceq $mine) { return $row.Label } }
            return ''
        }
    }
    $held = Get-NSRunHeldItems $ns $run
    $ref = Get-NSUsageStartRef $ns
    $active = ''
    $start = [DateTime]::MinValue
    if ((Test-Path -LiteralPath $ref -PathType Leaf) -and -not (Test-NSReparsePoint $ref)) {
        $active = Get-NSUsageActive $ns
        $start = [IO.File]::GetLastWriteTimeUtc($ref)
    }
    # The receipts folder is listed once: the pulse runs this on every tool call.
    $files = New-Object 'System.Collections.Generic.Dictionary[string,datetime]' ([StringComparer]::Ordinal)
    $dir = Get-NSReceiptsDir $Workspace
    if (Test-Path -LiteralPath $dir -PathType Container) {
        foreach ($file in @(Get-ChildItem -LiteralPath $dir -File -Force -ErrorAction SilentlyContinue)) {
            if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
            if ($file.Name.EndsWith('.md', [StringComparison]::Ordinal)) { $files[$file.Name] = $file.LastWriteTimeUtc }
        }
    }
    $names = [string[]]@($files.Keys)
    [Array]::Sort($names, [StringComparer]::Ordinal)
    $first = ''
    $current = ''
    $best = ''
    $bestTime = [DateTime]::MinValue
    foreach ($row in (Get-NSItemRows $punch 'open')) {
        if ($row.Id -and $held -ccontains $row.Id) { continue }
        if ([string]::IsNullOrEmpty($first)) { $first = $row.Label }
        if ($row.Label -ceq $active) { $current = $active }
        $name = ''
        if ($row.Id) { $name = Find-NSReceiptName $names $row.Id }
        # A receipt named by label starts with the item's number; only when one might exist is the
        # exact name worked out.
        if (-not $name) {
            $nn = Get-NSReceiptNn $row.Label
            $maybe = [string]::IsNullOrEmpty($nn)
            foreach ($candidate in $names) {
                if ($candidate -ceq ($nn + '.md') -or $candidate.StartsWith($nn + '-', [StringComparison]::Ordinal)) { $maybe = $true; break }
            }
            if ($maybe) {
                $legacy = (Get-NSReceiptBasename $row.Label) + '.md'
                if ($files.ContainsKey($legacy)) { $name = $legacy }
                elseif ($nn -and $files.ContainsKey($nn + '.md')) { $name = $nn + '.md' }
            }
        }
        if (-not $name) { continue }
        $time = $files[$name]
        if ($time -le $start) { continue }
        if ([string]::IsNullOrEmpty($best) -or $time -gt $bestTime) {
            $best = $row.Label
            $bestTime = $time
        }
    }
    if (-not [string]::IsNullOrEmpty($best)) { return $best }
    if (-not [string]::IsNullOrEmpty($current)) { return $current }
    return $first
}

function Get-NSPulseActiveItem {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    return (Get-NSActiveItem $Workspace)
}

function Get-NSPulseTickedLabels {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $out = New-Object Collections.Generic.List[string]
    $punch = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list'
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf)) { return [string[]]@() }
    foreach ($line in (Get-NSPunchItemsSection $punch)) {
        if ($line -cnotmatch '^- \[[xX]\]') { continue }
        $label = Get-NSItemLabel $line
        if (-not [string]::IsNullOrEmpty($label)) { $out.Add($label) }
    }
    $arr = $out.ToArray()
    if ($arr.Length -eq 0) { return [string[]]@() }
    return , $arr
}

# Get-NSReceiptsField <workspace> <name> - one receipts setting as this shift uses it, as a string:
# the value the shift policy froze, else the owner's rules file, else the shipped default. The same
# order the POSIX ns_receipts reads in.
function Get-NSReceiptsField {
    param([Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Name)
    if (-not $script:NSPolicyGroupDefaults.Contains('receipts.' + $Name)) { return '' }
    $value = (Get-NSPolicyGroupSetting $Workspace ('receipts.' + $Name))['value']
    if ($null -eq $value) { return '' }
    if ($value -is [bool]) { return $(if ($value) { 'true' } else { 'false' }) }
    return [string]$value
}

function Test-NSReceiptsEnabled {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    return ((Get-NSReceiptsField $Workspace 'enabled') -cne 'false')
}

# Test-NSItemEvidenceAsked <punch-list> <label> - true when that item carries an `Evidence:` line.
# Mirrors ns_item_evidence_asked.
function Test-NSItemEvidenceAsked {
    param([Parameter(Mandatory = $true)][string]$PunchList, [Parameter(Mandatory = $true)][string]$Label)
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf) -or (Test-NSReparsePoint $PunchList)) { return $false }
    $inside = $false
    foreach ($line in (Get-NSPunchItemsSection $PunchList)) {
        $l = $line.TrimEnd("`r")
        if ($l -cmatch '^- \[[ xX-]\]') { $inside = ((Get-NSItemLabel $l) -ceq $Label); continue }
        if ($l -cmatch '^[^ \t]') { $inside = $false }
        if ($inside -and $l -cmatch '^[ \t]+-[ \t]+Evidence:') { return $true }
    }
    return $false
}

# Get-NSPulseReceiptsSections <workspace> <label> - the approach clause on an item-start notice. An
# item that asks for evidence gets an Evidence section and the folder its large files go in.
function Get-NSPulseReceiptsSections {
    param([Parameter(Mandatory = $true)][string]$Workspace, [string]$Label = '')
    $ns = Join-Path $Workspace '.nightshift'
    $folder = ''
    $shiftDefault = ''
    if ($Label.Length -gt 0) {
        if (Test-NSItemEvidenceAsked (Get-NSLayoutPath $ns 'punch-list') $Label) {
            $folder = (Get-NSLayoutName $ns 'receipts') + '/' + (Get-NSReceiptBase $Workspace $Label) + '/'
        }
        else {
            $shiftDefault = Get-NSReceiptsField $Workspace 'evidence.default'
            if ($shiftDefault.Length -gt 0) {
                $folder = (Get-NSLayoutName $ns 'receipts') + '/' + (Get-NSReceiptBase $Workspace $Label) + '/'
            }
        }
    }
    $path = Get-NSReceiptsField $Workspace 'templatePath'
    if (-not [string]::IsNullOrEmpty($path)) {
        $clause = 'follow the owner''s template at ' + $path
        if ($folder.Length -eq 0) { return $clause }
        $clause += ', linking the evidence wherever that template puts it'
    }
    elseif ($folder.Length -gt 0) {
        $clause = "sections: What was delivered $script:NSDot Why $script:NSDot Tried and rejected $script:NSDot Verification $script:NSDot Not verified $script:NSDot Evidence $script:NSDot Check it yourself $script:NSDot Outputs $script:NSDot Parked decisions and snags"
    }
    else {
        return "sections: What was delivered $script:NSDot Why $script:NSDot Tried and rejected $script:NSDot Verification $script:NSDot Not verified $script:NSDot Check it yourself $script:NSDot Outputs $script:NSDot Parked decisions and snags."
    }
    $dash = [string][char]0x2014
    if ($shiftDefault.Length -gt 0) { $clause += '; the shift asks every item for this evidence: ' + $shiftDefault }
    return ($clause + '; short evidence inline, large files in ' + $folder + ' linked relatively, and evidence that could not be produced written as `unavailable ' + $dash + ' <reason>`.')
}

# Get-NSItemOrderNotice <punch-list> <label> - the reminder an item gets at its start when its text
# says it comes after other items: that line, quoted, and which of those items are still open. A
# reminder only; nothing is held. Empty for an item with no such line. Mirrors ns_item_order_notice.
function Get-NSItemOrderNotice {
    param([Parameter(Mandatory = $true)][string]$PunchList, [AllowEmptyString()][string]$Label)
    $quote = ''
    $phrase = ''
    foreach ($line in (Get-NSPunchItem $PunchList $Label)) {
        $m = [regex]::Match($line.ToLowerInvariant(), 'after items? [0-9]+(( to | and |, )[0-9]+)*')
        if ($m.Success) {
            $phrase = $m.Value
            $quote = ($line -creplace '^[ \t]*(- )?', '').TrimEnd()
            break
        }
    }
    if ($phrase.Length -eq 0) { return '' }
    $nums = New-Object Collections.Generic.List[int]
    $range = $false
    $prev = -1
    foreach ($word in @($phrase -split '[ ,]+' | Where-Object { $_.Length -gt 0 })) {
        if ($word -cmatch '^[0-9]+$') {
            $n = [int]$word
            if ($range -and $prev -ge 0) { for ($x = $prev + 1; $x -le $n; $x++) { $nums.Add($x) }; $range = $false }
            else { $nums.Add($n) }
            $prev = $n
        }
        elseif ($word -ceq 'to') { $range = $true }
    }
    $open = @(foreach ($row in (Get-NSItemRows $PunchList 'open')) {
            if ($row.Label -cmatch '^([0-9]+)\.') { [int]$Matches[1] }
        })
    $still = @($nums | Where-Object { $open -contains $_ })
    if ($quote.Length -gt 200) { $quote = $quote.Substring(0, 197) + '...' }
    $state = ''
    if ($still.Count -eq 0) { $state = $(if ($nums.Count -eq 1) { 'it is ticked' } else { 'all of them are ticked' }) }
    elseif ($still.Count -eq 1) { $state = "item $($still[0]) is still open" }
    else { $state = 'items ' + (($still | Select-Object -First ($still.Count - 1)) -join ', ') + ' and ' + $still[-1] + ' are still open' }
    return ('order: this item says "' + $quote + '" ' + [string][char]0x2014 + ' ' + $state + '.')
}

# Get-NSPulseDatabaseNotice <workspace> - the item-start notice's database step, while the receipts
# follow the shipped template; an owner's template decides its own sections. Mirrors
# ns_pulse_database_notice.
function Get-NSPulseDatabaseNotice {
    param([string]$Workspace)
    if (([string](Get-NSReceiptsField $Workspace 'templatePath')).Length -gt 0) { return '' }
    return ('if this item changes a database, write database.md in its receipt folder under ' +
        (Get-NSLayoutName (Join-Path $Workspace '.nightshift') 'receipts') +
        ' and add a Database changes section after Verification, as the database-changes guide of the nightshift skill says; Nightshift draws the diagrams from that file')
}

# Get-NSPulseReceiptsStartLine <workspace> <label> - with the architecture diagram on, the notice also
# carries the step the item owes it, and with the shipped template the database step.
function Get-NSPulseReceiptsStartLine {
    param([string]$Workspace, [string]$Label)
    $dash = [string][char]0x2014
    $sections = Get-NSPulseReceiptsSections $Workspace $Label
    $diagram = Get-NSArchitectureNotice $Workspace
    if ($diagram.Length -gt 0) { $sections = $sections.TrimEnd('.') + '; ' + $diagram + '.' }
    $database = Get-NSPulseDatabaseNotice $Workspace
    if ($database.Length -gt 0) { $sections = $sections.TrimEnd('.') + '; ' + $database + '.' }
    # A coordinator whose contract allows helpers hears it at every item; a helper never hands out.
    $pulseNs = Join-Path $Workspace '.nightshift'
    if ((Test-NSContractAllowsHelpers (Get-NSLayoutPath $pulseNs 'punch-list')) -and (Get-NSHelperParent $pulseNs).Length -eq 0) {
        $sections = $sections.TrimEnd('.') + '; the contract allows helpers: before you start it, hand any open item that touches other files and needs nothing from this one to a helper with `ns start-helper --item <id> --host <host>`, then merge, gate and tick it as the Helpers section of the nightshift skill says.'
    }
    $order = Get-NSItemOrderNotice (Get-NSLayoutPath $pulseNs 'punch-list') $Label
    if ($order.Length -gt 0) { $sections = $sections.TrimEnd('.') + '; ' + $order }
    return ('receipts: item ' + $Label + ' started ' + $dash + ' open ' + (Get-NSLayoutName (Join-Path $Workspace '.nightshift') 'receipts') + '/' +
        (Get-NSReceiptBase $Workspace $Label) + '.md with one paragraph on the approach; ' + $sections)
}

function Get-NSPulseReceiptsTickLine {
    param([string]$Workspace, [string]$Label)
    $dash = [string][char]0x2014
    return ('receipts: item ' + $Label + ' is ticked ' + $dash +
        ' write its closing paragraph in ' + (Get-NSLayoutName (Join-Path $Workspace '.nightshift') 'receipts') + '/' +
        (Get-NSReceiptBase $Workspace $Label) + '.md now, before starting the next item.')
}

function Get-NSPulseReceiptsCadenceLine {
    param([string]$Workspace, [string]$Label)
    $dash = [string][char]0x2014
    return ('receipts: progress update due for ' + $Label + ' ' + $dash +
        ' refresh the progress paragraph in ' + (Get-NSLayoutName (Join-Path $Workspace '.nightshift') 'receipts') + '/' +
        (Get-NSReceiptBase $Workspace $Label) + '.md: where it stands, what is left.')
}

# Get-NSReceiptModelLines <path> - the lines the model wrote: everything outside the runtime section,
# the stacked usage blocks of older receipts, and the gate-written heading. Mirrors
# ns_receipt_model_lines.
function Get-NSReceiptModelLines {
    param([AllowEmptyString()][string]$Path)
    $lines = New-Object Collections.Generic.List[string]
    if ([string]::IsNullOrEmpty($Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { return , $lines.ToArray() }
    if (Test-NSReparsePoint $Path) { return , $lines.ToArray() }
    $sessions = $false
    $usage = $false
    $generated = $false
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line.StartsWith('<!-- usage -->')) { $usage = $true; continue }
        if ($line.StartsWith('<!-- /usage -->')) { $usage = $false; continue }
        if ($usage) { continue }
        if ($line -cmatch '^<!-- nightshift:[a-z-]+ -->') { $generated = $true; continue }
        if ($line -cmatch '^<!-- /nightshift:[a-z-]+ -->') { $generated = $false; continue }
        if ($generated) { continue }
        if ($line.StartsWith('<!-- sessions -->')) { $sessions = $true; continue }
        if ($line.StartsWith('<!-- /sessions -->')) { $sessions = $false; continue }
        if ($sessions) { continue }
        if ([string]::IsNullOrWhiteSpace($line)) { continue }
        if ($line.StartsWith('# ')) { continue }
        if ($line.StartsWith('**Usage:**')) { continue }
        if ($line.StartsWith('**Duration:**')) { continue }
        if ($line -ceq '**Tokens:** off' -or $line -ceq '**Time:** off') { continue }
        if ($line.StartsWith('  Source:')) { continue }
        if ($line.StartsWith('  Cache reads')) { continue }
        if ($line.StartsWith('  The input figure')) { continue }
        if ($line.StartsWith('  Cached input')) { continue }
        if ($line.StartsWith('  Overlap between')) { continue }
        if ($line.StartsWith('| Tokens |')) { continue }
        if ($line.StartsWith('| Time |')) { continue }
        if ($line.StartsWith('| ---')) { continue }
        if ($line.StartsWith('| input |')) { continue }
        if ($line.StartsWith('| cache ')) { continue }
        if ($line.StartsWith('| output |')) { continue }
        if ($line.StartsWith('| reasoning |')) { continue }
        if ($line.StartsWith('| working |')) { continue }
        if ($line.StartsWith('| paused |')) { continue }
        if ($line.StartsWith('| wall |')) { continue }
        if ($line.StartsWith('| span |')) { continue }
        if ($line.StartsWith('<!-- tokens ')) { continue }
        if ($line.StartsWith('<!-- item: ')) { continue }
        if ($line -cmatch '^Renamed from .* on [0-9]{4}-[0-9]{2}-[0-9]{2}\.$') { continue }
        if ($line -match ' \u00B7 [0-9]+ segments?\.') { continue }
        $lines.Add($line)
    }
    return , $lines.ToArray()
}

function Test-NSReceiptHasModelText {
    param([AllowEmptyString()][string]$Path)
    $model = Get-NSReceiptModelLines $Path
    return ($model.Count -gt 0)
}

function Get-NSReceiptsMissingNns {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    if (-not (Test-NSReceiptsEnabled $Workspace)) { return [string[]]@() }
    $ns = Join-Path $Workspace '.nightshift'
    $parts = New-Object Collections.Generic.List[string]
    foreach ($row in (Get-NSItemRows (Get-NSLayoutPath $ns 'punch-list') 'ticked')) {
        $path = Join-Path (Get-NSLayoutPath $ns 'receipts') ((Get-NSReceiptBase $Workspace $row.Label $row.Id) + '.md')
        if (Test-NSReceiptHasModelText $path) { continue }
        $nn = Get-NSReceiptNn $row.Label
        if ([string]::IsNullOrEmpty($nn)) { $nn = $row.Label }
        $parts.Add($nn)
    }
    $arr = $parts.ToArray()
    if ($arr.Length -eq 0) { return [string[]]@() }
    return , $arr
}

function Get-NSGateReceiptsMissingNote {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $parts = Get-NSReceiptsMissingNns $Workspace
    if ($null -eq $parts -or $parts.Count -eq 0) { return '' }
    return ('Receipts missing model text: ' + ($parts -join ', '))
}

function Add-NSGateReceiptsMissingNote {
    param([string]$Workspace, [AllowEmptyString()][string]$Text)
    $note = Get-NSGateReceiptsMissingNote $Workspace
    if ([string]::IsNullOrEmpty($note)) { return $Text }
    if ([string]::IsNullOrEmpty($Text)) { return $note }
    return ($Text + ' ' + $note)
}

# Get-NSUsageReceiptHash <file> - the receipt's short digest (the first 16 hex characters of its
# SHA-256, as the POSIX runtime writes it), or '' when there is no plain file.
function Get-NSUsageReceiptHash {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf) -or
        (Test-NSReparsePoint $Path)) { return '' }
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $digest = $sha.ComputeHash([IO.File]::ReadAllBytes($Path))
    }
    finally {
        $sha.Dispose()
    }
    return (-join ($digest | ForEach-Object { $_.ToString('x2') })).Substring(0, 16)
}

# Get-NSUsageWindow <nightshift-dir> <receipt-file> - where the current cadence window started, as
# an object with Epoch and Total (the usage reading at that point), or $null before the first mark.
# The later of the item's own start mark and the last time its receipt changed, so a progress
# update restarts the window and nothing else does. The stamp is the usage/window file the POSIX
# runtime keeps, in the same format.
function Get-NSUsageWindow {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Receipt = ''
    )
    $marks = Get-NSUsageMarksPath $NightshiftDir
    if (-not (Test-Path -LiteralPath $marks -PathType Leaf)) { return $null }
    $last = @([IO.File]::ReadAllLines($marks)) | Select-Object -Last 1
    if ([string]::IsNullOrEmpty($last)) { return $null }
    $fields = $last.Split("`t")
    $epoch = [long]0
    [void][long]::TryParse($fields[0], [ref]$epoch)
    $total = if ($fields.Count -gt 2) { $fields[2] } else { '' }
    $stamp = Join-Path (Get-NSUsageDir $NightshiftDir) 'window'
    $hash = Get-NSUsageReceiptHash $Receipt
    $utf8 = New-Object Text.UTF8Encoding($false)
    if (-not [string]::IsNullOrEmpty($hash) -and -not (Test-NSReparsePoint $stamp)) {
        if (-not (Test-Path -LiteralPath $stamp -PathType Leaf)) {
            # First sight of this file. Recording what it looks like is not the same as the model
            # having just refreshed it, so the window stays where the item started.
            $null = New-Item -ItemType Directory -Force -Path (Get-NSUsageDir $NightshiftDir)
            [IO.File]::WriteAllText($stamp, "$epoch`t$hash`t$total`n", $utf8)
        }
        elseif (([IO.File]::ReadAllText($stamp).TrimEnd("`r", "`n").Split("`t"))[1] -cne $hash) {
            # It changed, so the model refreshed it: the window starts again from here.
            [IO.File]::WriteAllText($stamp, "$(Get-NSUnixTime)`t$hash`t$(Get-NSUsageTotal $NightshiftDir)`n", $utf8)
            foreach ($key in @('receipt-due', 'report-due')) {
                Remove-Item -LiteralPath (Get-NSLayoutPath $NightshiftDir $key) -Force -ErrorAction SilentlyContinue
            }
        }
    }
    if ((Test-Path -LiteralPath $stamp -PathType Leaf) -and -not (Test-NSReparsePoint $stamp)) {
        $row = [IO.File]::ReadAllText($stamp).TrimEnd("`r", "`n").Split("`t")
        $stamped = [long]0
        if ([long]::TryParse($row[0], [ref]$stamped) -and $stamped -gt $epoch) {
            $epoch = $stamped
            $total = if ($row.Count -gt 2) { $row[2] } else { '' }
        }
    }
    return [pscustomobject]@{ Epoch = $epoch; Total = $total }
}

# Test-NSUsageProgressDue <workspace> <label> - true when the owner's cadence says an update is now
# due. completion-only never is; time and tokens measure against the window; either is whichever
# comes first. The cadence is its own setting: a mode that needs a counter the owner turned off, or
# one no host reported, falls back to the time cadence rather than quietly never firing.
function Test-NSUsageProgressDue {
    param([Parameter(Mandatory = $true)][string]$Workspace, [AllowEmptyString()][string]$Label)
    $mode = Get-NSReceiptsField $Workspace 'progressMode'
    if ([string]::IsNullOrEmpty($mode)) { $mode = 'time' }
    if ($mode -ceq 'completion-only') { return $false }
    $ns = Join-Path $Workspace '.nightshift'
    $receipt = if ([string]::IsNullOrEmpty($Label)) { '' } else { Get-NSReceiptPath $Workspace $Label }
    $window = Get-NSUsageWindow $ns $receipt
    if ($null -eq $window) { return $false }
    $minutes = Get-NSReceiptsField $Workspace 'progressMinutes'
    if ($minutes -cnotmatch '^[0-9]+$') { $minutes = '20' }
    $tokens = Get-NSReceiptsField $Workspace 'progressTokens'
    if ($tokens -cnotmatch '^[0-9]+$') { $tokens = '100000' }
    $timeDue = ((Get-NSUnixTime) - $window.Epoch) -ge ([long]$minutes * 60)
    if ($mode -ceq 'time') { return $timeDue }
    if ($mode -cne 'tokens' -and $mode -cne 'either') { return $false }
    $spent = ''
    if ((Get-NSReceiptsField $Workspace 'usage') -cne 'off') { $spent = Get-NSUsageTotal $ns }
    if (-not [string]::IsNullOrEmpty($spent)) {
        if ((Get-NSUsageCountable (Get-NSUsageSubtract $spent $window.Total)) -ge [long]$tokens) { return $true }
        return ($mode -ceq 'either' -and $timeDue)
    }
    # A token cadence with no counter to read is a time cadence, not a silence.
    return $timeDue
}

# Get-NSUsageCountable <fields> - input plus output, counted once, as the POSIX ns_usage_countable
# counts it: the cache and reasoning figures either sit inside those two already or are separate
# readings of the same work.
function Get-NSUsageCountable {
    param([AllowEmptyString()][string]$Fields)
    $total = [long]0
    foreach ($dim in @('input', 'output')) {
        $v = [long]0
        if ([long]::TryParse((Get-NSUsageField $Fields $dim), [ref]$v)) { $total += $v }
    }
    return $total
}

function Get-NSPulseReportDue {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Workspace)
    if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'armed') -PathType Leaf)) { return '' }
    if (-not (Test-NSReceiptsEnabled $Workspace)) { return '' }
    $label = Get-NSPulseActiveItem $Workspace
    if ([string]::IsNullOrEmpty($label)) { return '' }
    # With helpers on the open items, the one left over is not started until its receipt is.
    if (-not (Test-Path -LiteralPath (Get-NSReceiptPath $Workspace $label) -PathType Leaf)) {
        $held = Get-NSRunHeldItems $NightshiftDir ([string]$env:NIGHTSHIFT_RUN)
        if ($held.Count -gt 0) { return '' }
    }
    $want = Get-NSPulseReceiptsCadenceLine $Workspace $label
    $duePath = Get-NSLayoutPath $NightshiftDir 'receipt-due'
    if ((Test-Path -LiteralPath $duePath -PathType Leaf) -and -not (Test-NSReparsePoint $duePath)) {
        $due = [IO.File]::ReadAllText($duePath).TrimEnd("`r", "`n")
        if ($due.Contains('for ' + $label + ' ') -or $due.EndsWith('for ' + $label)) {
            # Refreshing the receipt is what answers the notice. The window notices the change and
            # drops the marker, so a refreshed receipt is not reminded again on the next call.
            $null = Get-NSUsageWindow $NightshiftDir (Get-NSReceiptPath $Workspace $label)
            if (Test-Path -LiteralPath $duePath -PathType Leaf) { return $due }
        }
        else {
            # The marker names an item that is no longer the open one; it answers nothing now.
            Remove-Item -LiteralPath $duePath -Force -ErrorAction SilentlyContinue
        }
    }
    if (-not (Test-NSUsageProgressDue $Workspace $label)) { return '' }
    [IO.File]::WriteAllText($duePath, $want, (New-Object Text.UTF8Encoding($false)))
    return $want
}

function Get-NSPulseReceiptsNotice {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Workspace)
    if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'armed') -PathType Leaf)) { return '' }
    if (-not (Test-NSReceiptsEnabled $Workspace)) { return '' }
    $usage = Get-NSLayoutPath $NightshiftDir 'usage'
    $prevFile = Join-Path $usage 'previous-pulse'
    $labelsFile = Join-Path $usage 'previous-ticked'
    $prevActive = ''
    $prevTicked = 0
    if ((Test-Path -LiteralPath $prevFile -PathType Leaf) -and -not (Test-NSReparsePoint $prevFile)) {
        foreach ($row in [IO.File]::ReadAllLines($prevFile)) {
            if ($row.StartsWith('active' + "`t")) { $prevActive = $row.Substring(7) }
            elseif ($row.StartsWith('ticked' + "`t")) {
                $n = 0
                if ([int]::TryParse($row.Substring(7), [ref]$n)) { $prevTicked = $n }
            }
        }
    }
    $prevLabels = @()
    if ((Test-Path -LiteralPath $labelsFile -PathType Leaf) -and -not (Test-NSReparsePoint $labelsFile)) {
        $prevLabels = @([IO.File]::ReadAllLines($labelsFile))
    }
    $active = Get-NSPulseActiveItem $Workspace
    $labels = Get-NSPulseTickedLabels $Workspace
    if ($null -eq $labels) { $labels = [string[]]@() }
    $ticked = $labels.Count
    $lines = New-Object Collections.Generic.List[string]
    if ($ticked -gt $prevTicked) {
        foreach ($label in $labels) {
            if ($prevLabels -ccontains $label) { continue }
            $lines.Add((Get-NSPulseReceiptsTickLine $Workspace $label))
        }
    }
    if (-not [string]::IsNullOrEmpty($active) -and $active -cne $prevActive) {
        # An item carried from an earlier shift may have been renumbered or retitled since; its
        # receipt says so before the model opens it.
        Update-NSReceiptLabel (Get-NSReceiptPath $Workspace $active) $active
        $lines.Add((Get-NSPulseReceiptsStartLine $Workspace $active))
    }
    $cadence = Get-NSPulseReportDue $NightshiftDir $Workspace
    if (-not [string]::IsNullOrEmpty($cadence)) { $lines.Add($cadence) }
    if (-not (Test-Path -LiteralPath $usage -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $usage -Force -ErrorAction SilentlyContinue
    }
    if ((Test-Path -LiteralPath $usage -PathType Container) -and -not (Test-NSReparsePoint $usage)) {
        [IO.File]::WriteAllText($prevFile, ("active`t$active`nticked`t$ticked`n"),
            (New-Object Text.UTF8Encoding($false)))
        [IO.File]::WriteAllText($labelsFile, (($labels -join "`n") + $(if ($labels.Count -gt 0) { "`n" } else { '' })),
            (New-Object Text.UTF8Encoding($false)))
    }
    if ($lines.Count -eq 0) { return '' }
    return ($lines -join "`n")
}

# Copy-NSUsageSnapshot - copy the live readings to the ended shift's own folder, the one
# Move-NSUsageRetire would have moved them to, and leave the live readings in place for the shift
# that continues the same items. Returns the copy's path. Mirrors ns_usage_snapshot.
function Copy-NSUsageSnapshot {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$ShiftId)
    $dir = Get-NSUsageDir $NightshiftDir
    if (Test-NSReparsePoint $dir) { return '' }
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { return '' }
    $id = $ShiftId
    if ([string]::IsNullOrEmpty($id) -or $id -match '[\\/]' -or $id.StartsWith('.')) {
        $id = (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssZ')
    }
    $global:NSUsageHandoverError = ''
    $dest = Get-NSLayoutPath $NightshiftDir 'usage-shift' $id
    if (Test-Path -LiteralPath $dest) { $dest = Get-NSLayoutPath $NightshiftDir 'usage-shift' ($id + '-' + (Get-NSUnixTime)) }
    try { Copy-Item -LiteralPath $dir -Destination $dest -Recurse -Force -ErrorAction Stop }
    catch {
        $global:NSUsageHandoverError = "usage readings: copy $dir -> $dest failed: $([string]$_.Exception.Message)"
        [Console]::Error.WriteLine($global:NSUsageHandoverError)
        return ''
    }
    return $dest
}

# Move-NSUsageRetire - a finished shift's accounting, set aside so the next shift starts clean.
function Move-NSUsageRetire {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$ShiftId)
    $dir = Get-NSUsageDir $NightshiftDir
    if (Test-NSReparsePoint $dir) { return '' }
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { return '' }
    $id = $ShiftId
    if ([string]::IsNullOrEmpty($id) -or $id -match '[\\/]' -or $id.StartsWith('.')) {
        $id = (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssZ')
    }
    $global:NSUsageHandoverError = ''
    $dest = Get-NSLayoutPath $NightshiftDir 'usage-shift' $id
    if (Test-Path -LiteralPath $dest) { $dest = Get-NSLayoutPath $NightshiftDir 'usage-shift' ($id + '-' + (Get-NSUnixTime)) }
    try { Move-Item -LiteralPath $dir -Destination $dest -Force -ErrorAction Stop }
    catch {
        $global:NSUsageHandoverError = "usage readings: move $dir -> $dest failed: $([string]$_.Exception.Message)"
        [Console]::Error.WriteLine($global:NSUsageHandoverError)
        return ''
    }
    return $dest
}


# Item budgets. An item may name a soft and a hard limit in time, tokens or both; the shift block's
# itemBudget is the budget of every item that names none. A soft limit tells the agent once to start
# finishing; a hard limit allows only wrap-up until the item is closed as stopped (`- [-]`), and a
# stopped item is never ticked. Time is working time across every session; tokens are input plus
# output. Mirrors lib/budget.sh.

# ConvertFrom-NSBudget <text> - `<soft-seconds> <soft-tokens> <hard-seconds> <hard-tokens>`, `-` for a
# limit the text does not set; '' for empty text; $null for text that is not a budget.
function ConvertFrom-NSBudget {
    param([AllowEmptyString()][string]$Text)
    $t = $Text.Trim()
    if ($t.Length -eq 0) { return '' }
    $lim = @{ 'soft.t' = '-'; 'soft.k' = '-'; 'hard.t' = '-'; 'hard.k' = '-' }
    $seen = @{}
    foreach ($clause in $t.Split(',')) {
        $c = $clause.Trim()
        if ($c -cnotmatch '^(soft|hard)[ \t]+(.*)$') { return $null }
        $level = $Matches[1]
        $rest = $Matches[2].Trim()
        if ($seen.ContainsKey($level)) { return $null }
        $seen[$level] = $true
        foreach ($part in $rest.Split('/')) {
            $one = $part.Trim()
            if ($one -cmatch 'tokens?$') {
                if ($one -cnotmatch '^([0-9]+(\.[0-9]+)?)([kKmMbB]?)[ \t]+tokens?$') { return $null }
                $m = 1
                switch -CaseSensitive ($Matches[3]) { 'k' { $m = 1000 } 'K' { $m = 1000 } 'm' { $m = 1000000 } 'M' { $m = 1000000 } 'b' { $m = 1000000000 } 'B' { $m = 1000000000 } }
                $v = [long][math]::Floor([double]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture) * $m)
                $kind = 'k'
            }
            else {
                $v = [long]0
                foreach ($piece in ($one -split '[ \t]+')) {
                    if ($piece -cnotmatch '^([0-9]+)([hms])$') { return $null }
                    $n = [long]$Matches[1]
                    $v += $(switch ($Matches[2]) { 'h' { $n * 3600 } 'm' { $n * 60 } default { $n } })
                }
                $kind = 't'
            }
            if ($v -le 0 -or $lim[$level + '.' + $kind] -cne '-') { return $null }
            $lim[$level + '.' + $kind] = [string]$v
        }
    }
    return ('{0} {1} {2} {3}' -f $lim['soft.t'], $lim['soft.k'], $lim['hard.t'], $lim['hard.k'])
}

# Get-NSBudgetWords <seconds> <tokens> - `45m 0s / 2.0M tokens`; a `-` half is left out.
function Get-NSBudgetWords {
    param([string]$Seconds, [string]$Tokens)
    $out = ''
    if ($Seconds -cne '-') { $out = Get-NSUsageDuration $Seconds }
    if ($Tokens -cne '-') {
        if ($out.Length -gt 0) { $out += ' / ' }
        $out += (Get-NSUsageScale $Tokens) + ' tokens'
    }
    return $out
}

# Get-NSBudgetItemText <punch-list> <label> - the text of that item's own `Budget:` line, or ''.
function Get-NSBudgetItemText {
    param([Parameter(Mandatory = $true)][string]$PunchList, [Parameter(Mandatory = $true)][string]$Label)
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf) -or (Test-NSReparsePoint $PunchList)) { return '' }
    $inside = $false
    foreach ($line in (Get-NSPunchItemsSection $PunchList)) {
        $l = $line.TrimEnd("`r")
        if ($l -cmatch '^- \[[ xX-]\]') { $inside = ((Get-NSItemLabel $l) -ceq $Label); continue }
        if ($l -cmatch '^[^ \t]') { $inside = $false }
        if ($inside -and $l -cmatch '^[ \t]+-[ \t]+Budget:[ \t]*(.*)$') { return $Matches[1] }
    }
    return ''
}

# Get-NSBudgetText <workspace> <label> - the item's own budget, else the shift block's itemBudget.
function Get-NSBudgetText {
    param([Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Label)
    $own = Get-NSBudgetItemText (Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list') $Label
    if ($own.Length -gt 0) { return $own }
    $value = (Get-NSPolicyGroupSetting $Workspace 'shift.itemBudget')['value']
    if ($null -eq $value) { return '' }
    return [string]$value
}

# Get-NSBudgetSpent <nightshift-dir> <workspace> <label> - `<working-seconds> <tokens>` spent so far:
# every recorded session plus the span running now when it is the item being worked.
function Get-NSBudgetSpent {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Workspace,
          [Parameter(Mandatory = $true)][string]$Label)
    $secs = [long]0; $toks = [long]0
    foreach ($line in (Get-NSReceiptSessionData (Get-NSReceiptPath $Workspace $Label))) {
        $f = @($line -split '\s+' | Where-Object { $_.Length -gt 0 })
        if ($f.Count -lt 7) { continue }
        if ($f[3] -cmatch '^[0-9]+$') { $secs += [long]$f[3] }
        if ($f[4] -cmatch '^[0-9]+$') { $toks += [long]$f[4] }
        if ($f[5] -cmatch '^[0-9]+$') { $toks += [long]$f[5] }
    }
    if ((Get-NSUsageActive $NightshiftDir) -ceq $Label) {
        $since = (Get-NSUsageSinceLastMark $NightshiftDir).Split("`t")
        $span = [long]0
        if ($since.Length -ge 2) { $null = [long]::TryParse($since[1], [ref]$span) }
        $marks = @([IO.File]::ReadAllLines((Get-NSUsageMarksPath $NightshiftDir)) | Where-Object { $_.Length -gt 0 })
        $last = [long]0
        if ($marks.Count -gt 0 -and [long]::TryParse($marks[$marks.Count - 1].Split("`t")[0], [ref]$last)) {
            $gap = Get-NSUsagePausedBetween $NightshiftDir $last ($last + $span)
            if (-not [string]::IsNullOrEmpty($gap)) { $span = [math]::Max([long]0, $span - [long]$gap.Split("`t")[0]) }
        }
        $secs += $span
        foreach ($d in @('input', 'output')) {
            $v = Get-NSUsageField $since[0] $d
            if ($v -cmatch '^[0-9]+$') { $toks += [long]$v }
        }
    }
    $s = $(if ((Get-NSReceiptsField $Workspace 'duration') -ceq 'off') { '-' } else { [string]$secs })
    $k = $(if ((Get-NSReceiptsField $Workspace 'usage') -ceq 'off') { '-' } else { [string]$toks })
    return ($s + ' ' + $k)
}

function Get-NSBudgetStateFile { param([Parameter(Mandatory = $true)][string]$NightshiftDir) return (Get-NSLayoutPath $NightshiftDir 'budget') }

# Get-NSBudgetReached <nightshift-dir> <label> <soft|hard> - the epoch that limit was recorded at, or ''.
function Get-NSBudgetReached {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Label,
          [Parameter(Mandatory = $true)][string]$Level)
    $file = Get-NSBudgetStateFile $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return '' }
    $id = Get-NSItemIdFor (Get-NSLayoutPath $NightshiftDir 'punch-list') $Label
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        $f = $line.Split("`t")
        $match = $(if ($f.Length -ge 4 -and $f[3].Length -gt 0) { $f[3] -ceq $id } else { $f[0] -ceq $Label })
        if ($f.Length -ge 3 -and $match -and $f[1] -ceq $Level) { return $f[2] }
    }
    return ''
}

# Get-NSBudgetHardOpen <nightshift-dir> - the open item whose hard budget is spent, or ''.
function Get-NSBudgetHardOpen {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $file = Get-NSBudgetStateFile $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return '' }
    $rows = Get-NSItemRows (Get-NSLayoutPath $NightshiftDir 'punch-list') 'all'
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        $f = $line.Split("`t")
        if ($f.Length -lt 3 -or $f[1] -cne 'hard') { continue }
        $id = $(if ($f.Length -ge 4) { $f[3] } else { '' })
        $found = $false
        foreach ($row in $rows) {
            $match = $(if ($id.Length -gt 0) { $row.Id -ceq $id } else { $row.Label -ceq $f[0] })
            if (-not $match) { continue }
            $found = $true
            if ($row.Open) { return $row.Label }
            break
        }
        if (-not $found) { return $f[0] }
    }
    return ''
}

# Remove-NSBudgetRecord <nightshift-dir> <label> - forget a closed item's budget record.
function Remove-NSBudgetRecord {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Label)
    $file = Get-NSBudgetStateFile $NightshiftDir
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return }
    $id = Get-NSItemIdFor (Get-NSLayoutPath $NightshiftDir 'punch-list') $Label
    $keep = @([IO.File]::ReadAllLines($file) | Where-Object {
        $f = $_.Split("`t")
        $legacy = $f.Length -lt 4 -or $f[3].Length -eq 0
        -not (($legacy -and $f[0] -ceq $Label) -or (-not $legacy -and $id.Length -gt 0 -and $f[3] -ceq $id))
    })
    [IO.File]::WriteAllText($file, $(if ($keep.Count -gt 0) { ($keep -join "`n") + "`n" } else { '' }), $script:NSUtf8NoBom)
}

# Get-NSBudgetWrapup <label> - the wrap-up a spent hard budget allows, in the agent's words.
function Get-NSBudgetWrapup {
    param([Parameter(Mandatory = $true)][string]$Label)
    return ('From the next tool call only wrap-up is allowed: commit the work in progress (git add, then git commit -m "wip: ..."), ' +
        "write the item's receipt, then close $Label as stopped: change its box to ``- [-]`` and add a ``Stopped:`` sub-bullet " +
        'naming the limit, what was spent and the commit. Never tick it. Then move to the next item.')
}

# Get-NSBudgetNotice <soft|hard> <label> <limit-words> <spent-words> - what the agent is told.
function Get-NSBudgetNotice {
    param([string]$Level, [string]$Label, [string]$Limit, [string]$Spent)
    if ($Level -ceq 'soft') {
        return ('budget: {0} has reached its soft budget ({1}; spent {2}). Start finishing it now: complete the change in hand, run its Verify, write the receipt and tick it.' -f $Label, $Limit, $Spent)
    }
    return ('budget: {0} has reached its hard budget ({1}; spent {2}). {3}' -f $Label, $Limit, $Spent, (Get-NSBudgetWrapup $Label))
}

# Invoke-NSBudgetCheck <nightshift-dir> <workspace> - on each pulse: when the item being worked has just
# spent a limit, record it once, journal it, and return the notice. '' otherwise.
function Invoke-NSBudgetCheck {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Workspace)
    if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'armed') -PathType Leaf)) { return '' }
    $label = Get-NSActiveItem $Workspace
    if ([string]::IsNullOrEmpty($label)) { return '' }
    $parsed = ConvertFrom-NSBudget (Get-NSBudgetText $Workspace $label)
    if ([string]::IsNullOrEmpty($parsed)) { return '' }
    $p = $parsed.Split(' ')
    if ((Get-NSBudgetReached $NightshiftDir $label 'hard').Length -gt 0) { return '' }
    $spent = (Get-NSBudgetSpent $NightshiftDir $Workspace $label).Split(' ')
    $over = { param([string]$S, [string]$L) return ($S -cne '-' -and $L -cne '-' -and [long]$S -ge [long]$L) }
    $level = ''
    if ((& $over $spent[0] $p[2]) -or (& $over $spent[1] $p[3])) { $level = 'hard'; $limit = Get-NSBudgetWords $p[2] $p[3] }
    elseif ((Get-NSBudgetReached $NightshiftDir $label 'soft').Length -eq 0 -and
        ((& $over $spent[0] $p[0]) -or (& $over $spent[1] $p[1]))) { $level = 'soft'; $limit = Get-NSBudgetWords $p[0] $p[1] }
    if ($level.Length -eq 0) { return '' }
    $file = Get-NSBudgetStateFile $NightshiftDir
    if (Test-NSReparsePoint $file) { return '' }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $file) -Force
    $id = Get-NSItemIdFor (Get-NSLayoutPath $NightshiftDir 'punch-list') $label
    [IO.File]::AppendAllText($file, ($label + "`t" + $level + "`t" + (Get-NSUnixTime) + "`t" + $id + "`n"), $script:NSUtf8NoBom)
    $words = Get-NSBudgetWords $spent[0] $spent[1]
    Write-NSControlLog $NightshiftDir ('budget {0} {1} {0} {2} limit reached ({3}; spent {4})' -f $script:NSDot, $label, $level, $limit, $words)
    return (Get-NSBudgetNotice $level $label $limit $words)
}

# Get-NSPulseStopNotice <nightshift-dir> - the notice for a stop-work order standing on a shift that
# has not ended: start nothing new and clock out in order. The caller shows it to the session that owns
# the shift and to a worker holding its lease. Mirrors ns_pulse_stop_notice.
function Get-NSPulseStopNotice {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $stop = Get-NSLayoutPath $NightshiftDir 'stop'
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    if (-not (Test-Path -LiteralPath $stop -PathType Leaf) -or (Test-NSReparsePoint $stop)) { return '' }
    if ((Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended)) { return '' }
    return ("A stop-work order is in place for this shift. Start nothing new: commit the work in hand as a wip: commit " +
        "(in artifact mode, mark the item's receipt in progress), add one handover line to the shift log, and end your turn.")
}

# Get-NSPulseNotices <nightshift-dir> <workspace> - every notice this pulse has for the agent: the
# owner's new messages (Get-NSMessageNotice), each question the owner left unanswered for the whole
# wait (Get-NSAskOwnerNotice), the receipt lines, then a budget the item being worked has just spent.
# Mirrors ns_pulse_notices.
function Get-NSPulseNotices {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Workspace)
    $parts = @(
        [string](Get-NSMessageNotice $NightshiftDir),
        [string](Get-NSAskOwnerNotice $NightshiftDir $Workspace),
        [string](Get-NSPulseReceiptsNotice $NightshiftDir $Workspace),
        [string](Invoke-NSBudgetCheck $NightshiftDir $Workspace)
    )
    return ((@($parts | Where-Object { $_.Length -gt 0 })) -join "`n")
}

# Test-NSRestrictedCommand <scrubbed-command> <mode> - true for a command that only reads, or, in
# wrapup, that also stages and commits. A redirection that writes, a subexpression, a background job
# or an unlisted program denies the whole command. PowerShell's reading cmdlets count alongside the
# POSIX tools. Mirrors ns_hardhat_command_allowed: hardening, not a sandbox.
function Test-NSRestrictedCommand {
    param([AllowEmptyString()][string]$Command, [Parameter(Mandatory = $true)][string]$Mode)
    if ($Command.Contains('$(') -or $Command.Contains('`') -or $Command.Contains('<(') -or $Command.Contains('>(') -or $Command.Contains('{') -or $Command.Contains('}')) { return $false }
    $c = [regex]::Replace($Command, '[0-9]*>&[0-9]+', '')
    $c = [regex]::Replace($c, '&?[0-9]*>{1,2}[ \t]*(/dev/null|\$null|NUL)', '')
    if ($c.Contains('>')) { return $false }
    $read = @('cat', 'head', 'tail', 'wc', 'grep', 'egrep', 'fgrep', 'rg', 'ag', 'ls', 'tree', 'file',
        'stat', 'du', 'df', 'pwd', 'cd', 'echo', 'printf', 'true', 'false', 'test', '[', 'which', 'type', 'date',
        'basename', 'dirname', 'realpath', 'readlink', 'sort', 'cut', 'tr', 'nl', 'column', 'diff', 'cmp', 'comm',
        'jq', 'get-content', 'gc', 'get-childitem', 'gci', 'dir', 'select-string', 'sls', 'get-item', 'gi',
        'test-path', 'resolve-path', 'get-location', 'gl', 'write-output', 'write-host', 'measure-object', 'measure',
        'sort-object', 'select-object', 'select', 'where-object', 'where', 'format-table', 'ft', 'format-list', 'fl',
        'out-string', 'convertfrom-json', 'convertto-json', 'get-date', 'set-location', 'sl', 'compare-object')
    foreach ($segment in [regex]::Split($c, '\|\||&&|[;|&\r\n]')) {
        $seg = $segment.Trim()
        if ($seg.Length -eq 0) { continue }
        while ($seg -cmatch '^[A-Za-z_][A-Za-z0-9_]*=[^ \t]*[ \t]+') { $seg = $seg.Substring($Matches[0].Length) }
        # PowerShell's call operator runs the program that follows it.
        if ($seg -cmatch '^&[ \t]+') { $seg = $seg.Substring($Matches[0].Length) }
        # The program, honouring quotes: every skill writes the dispatcher as "<plugin-root>\runtime\windows\ns.ps1".
        if ($seg.StartsWith('"') -or $seg.StartsWith("'")) {
            $close = $seg.IndexOf($seg[0], 1)
            if ($close -lt 0) { $close = $seg.Length }
            $word = $seg.Substring(1, $close - 1)
            $rest = $(if ($close + 1 -lt $seg.Length) { $seg.Substring($close + 1).Trim() } else { '' })
        }
        else {
            $word = ($seg -split '[ \t]+', 2)[0]
            $rest = $(if ($seg.Length -gt $word.Length) { $seg.Substring($word.Length).Trim() } else { '' })
        }
        $name = ($word -split '[/\\]')[-1].ToLowerInvariant() -creplace '\.exe$', ''
        if ($name -ceq 'sort' -and (' ' + $rest + ' ') -cmatch ' (-o|--output)') { return $false }
        if ($name -ceq 'rg' -and $rest -cmatch '--(pre|hostname-bin)') { return $false }
        if ($name -ceq 'date' -and (' ' + $rest + ' ') -cmatch ' (-s|--set)') { return $false }
        if ($read -ccontains $name) { continue }
        if ($name -ceq 'find') {
            if ((' ' + $rest + ' ') -cmatch ' -(delete|exec|execdir|ok|okdir|fprint|fls)( |$)') { return $false }
            continue
        }
        if ($name -ceq 'git') {
            $verb = ''
            $skip = $false
            foreach ($arg in ($rest -split '[ \t]+')) {
                if ($skip) { $skip = $false; continue }
                if ($arg -cin @('-C', '-c', '--git-dir', '--work-tree', '--namespace')) { $skip = $true; continue }
                if ($arg.StartsWith('-') -or $arg.Length -eq 0) { continue }
                $verb = $arg
                break
            }
            if ($verb -cin @('status', 'diff', 'log', 'show', 'rev-parse', 'ls-files', 'grep', 'blame', 'describe')) {
                if ((' ' + $rest + ' ') -cmatch '--(output|ext-diff|textconv|no-index|exec-path|config-env)| -c ') { return $false }
                continue
            }
            if ($verb -cin @('add', 'commit') -and $Mode -ceq 'wrapup') { continue }
            return $false
        }
        if ($name -cin @('ns', 'ns.ps1')) {
            if ($word -cnotmatch '(^|[/\\])runtime[/\\](windows[/\\])?ns(\.ps1)?$' -and $word -cnotin @('ns', 'ns.ps1')) { return $false }
            $nsVerb = ($rest -split '[ \t]+', 2)[0]
            if ($nsVerb -cin @('bind', 'path', 'punch-list', 'status', 'doctor', 'help')) { continue }
            return $false
        }
        return $false
    }
    return $true
}

# The plan room: a planning conversation that implements nothing until the owner leaves it. The
# marker is three lines - the bound conversation (empty until the probe), its host, and when the room
# was entered. Mirrors lib/plan-room.sh.
function Get-NSPlanRoomFile { param([Parameter(Mandatory = $true)][string]$NightshiftDir) return (Get-NSLayoutPath $NightshiftDir 'plan-room') }

function Test-NSPlanRoomOpen {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $f = Get-NSPlanRoomFile $NightshiftDir
    return ((Test-Path -LiteralPath $f -PathType Leaf) -and -not (Test-NSReparsePoint $f))
}

# Get-NSPlanRoomLine <nightshift-dir> <n> - one line of the marker, or ''.
function Get-NSPlanRoomLine {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][int]$Number)
    if (-not (Test-NSPlanRoomOpen $NightshiftDir)) { return '' }
    $lines = @([IO.File]::ReadAllLines((Get-NSPlanRoomFile $NightshiftDir)))
    if ($lines.Count -lt $Number) { return '' }
    return $lines[$Number - 1].TrimEnd("`r")
}

# Enter-NSPlanRoom <nightshift-dir> <host> - open the room, unbound. An open room is left as it is.
function Enter-NSPlanRoom {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$HostName)
    if (Test-NSPlanRoomOpen $NightshiftDir) { return $true }
    $f = Get-NSPlanRoomFile $NightshiftDir
    if (Test-NSReparsePoint $f) { return $false }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $f) -Force
    [IO.File]::WriteAllText($f, ("`n" + $HostName + "`n" + (Get-NSUnixTime) + "`n"), $script:NSUtf8NoBom)
    return $true
}

# Set-NSPlanRoomBinding <nightshift-dir> <session> <host> - bind an unbound room to this conversation.
# False when it is bound to another one or there is no session to bind.
function Set-NSPlanRoomBinding {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$SessionId, [string]$HostName)
    if ([string]::IsNullOrEmpty($SessionId) -or -not (Test-NSPlanRoomOpen $NightshiftDir)) { return $false }
    $mutex = Enter-NSMutex $NightshiftDir '.lock.d'
    if ($null -eq $mutex) { return $false }
    try {
        if (-not (Test-NSPlanRoomOpen $NightshiftDir)) { return $false }
        $bound = Get-NSPlanRoomLine $NightshiftDir 1
        if ($bound.Length -gt 0) { return ($bound -ceq $SessionId) }
        $f = Get-NSPlanRoomFile $NightshiftDir
        $tmp = $f + '.' + [guid]::NewGuid().ToString('N')
        [IO.File]::WriteAllText($tmp, ($SessionId + "`n" + $HostName + "`n" + (Get-NSPlanRoomLine $NightshiftDir 3) + "`n"), $script:NSUtf8NoBom)
        Move-Item -LiteralPath $tmp -Destination $f -Force
        return $true
    }
    finally { Exit-NSMutex $mutex }
}

function Test-NSPlanRoomBinds {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$SessionId)
    if ([string]::IsNullOrEmpty($SessionId)) { return $false }
    $bound = Get-NSPlanRoomLine $NightshiftDir 1
    return ($bound.Length -gt 0 -and $bound -ceq $SessionId)
}

# Get-NSPlanRoomPlace <nightshift-dir> - where the plan is written: the staging folder, or in a workspace
# laid out before it existed, the drafting table.
function Get-NSPlanRoomPlace {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if (Test-NSLayoutKey $NightshiftDir 'staging') { return (Get-NSLayoutPath $NightshiftDir 'staging') }
    return (Get-NSLayoutPath $NightshiftDir 'drafting-table')
}

function Get-NSPlanRoomPlaceName {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if (Test-NSLayoutKey $NightshiftDir 'staging') { return ('.nightshift/' + (Get-NSLayoutRelativePath $NightshiftDir 'staging') + '/') }
    return (Get-NSLayoutName $NightshiftDir 'drafting-table')
}

function Get-NSPlanRoomMessage {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return ('BLOCKED: the plan room is open, so nothing is implemented in this conversation. Tell the owner they are in the plan room and that this change was not made. Here you read, explore and write the plan into ' +
        (Get-NSPlanRoomPlaceName $NightshiftDir) + '. To build, the owner leaves the plan room: they type /nightshift:plan-exit, or approve the plan and type /nightshift:start.')
}

function Get-NSPlanRoomMarkerMessage {
    return "BLOCKED: the plan room marker is the owner's. Only the owner leaves the plan room, with /nightshift:plan-exit or by typing /nightshift:start."
}

# Get-NSPlanRoomReminder <nightshift-dir> - the line each owner message carries while the room binds
# the conversation. Mirrors ns_plan_room_reminder.
function Get-NSPlanRoomReminder {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return ('nightshift: the plan room is open in this conversation. Explore, research and plan freely; write only the plan, into ' +
        (Get-NSPlanRoomPlaceName $NightshiftDir) + '. Build nothing: no edits to the project and no commits. The owner leaves with /nightshift:plan-exit, or approves the plan and types /nightshift:start.')
}

$script:NSPlanRoomBlockedCommandsDefault = 'git (commit|push|tag)'

# Get-NSPlanRoomSetting <nightshift-dir> <key> - the planRoom field: State absent, value or error.
function Get-NSPlanRoomSetting {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Key)
    $path = Get-NSLayoutPath $NightshiftDir 'rules'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return @{ State = 'absent' } }
    try { $rules = [IO.File]::ReadAllText($path) | ConvertFrom-Json -ErrorAction Stop }
    catch { return @{ State = 'error'; Error = 'rules.json cannot be read' } }
    if ($null -eq $rules -or $null -eq $rules.PSObject.Properties['planRoom']) { return @{ State = 'absent' } }
    $block = $rules.planRoom
    if ($null -eq $block -or $null -eq $block.PSObject.Properties[$Key]) { return @{ State = 'absent' } }
    return @{ State = 'value'; Value = $block.$Key }
}

# Get-NSPlanRoomBlockedTool <nightshift-dir> <tool> - the planRoom.blockedTools entry matching the tool
# name, `*` matching any run of characters: Matched, the Entry, or the Error that stops the list.
# Mirrors ns_plan_room_blocked_tool.
function Get-NSPlanRoomBlockedTool {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$Tool)
    $setting = Get-NSPlanRoomSetting $NightshiftDir 'blockedTools'
    if ($setting.State -eq 'absent') { return @{ Matched = $false } }
    if ($setting.State -eq 'error') { return @{ Matched = $false; Error = $setting.Error } }
    $value = $setting.Value
    if ($null -eq $value) { return @{ Matched = $false } }
    if ($value -isnot [array]) { return @{ Matched = $false; Error = 'planRoom.blockedTools is not a list of tool names' } }
    foreach ($entry in $value) {
        if ($entry -isnot [string]) { return @{ Matched = $false; Error = 'planRoom.blockedTools is not a list of tool names' } }
        if ($entry.Length -eq 0) { continue }
        $pattern = '^' + ([regex]::Escape($entry) -replace '\\\*', '.*') + '$'
        if ($Tool -cmatch $pattern) { return @{ Matched = $true; Entry = $entry } }
    }
    return @{ Matched = $false }
}

# Get-NSPlanRoomBlockedCommand <nightshift-dir> <command> - whether planRoom.blockedCommands matches the
# command: Matched, the Entry, or the Error that stops it. An absent field means the room's default.
# Mirrors ns_plan_room_blocked_command.
function Get-NSPlanRoomBlockedCommand {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [AllowEmptyString()][string]$Command)
    $setting = Get-NSPlanRoomSetting $NightshiftDir 'blockedCommands'
    if ($setting.State -eq 'error') { return @{ Matched = $false; Error = $setting.Error } }
    $pattern = $script:NSPlanRoomBlockedCommandsDefault
    if ($setting.State -eq 'value') {
        if ($setting.Value -isnot [string]) { return @{ Matched = $false; Error = 'planRoom.blockedCommands is not a pattern' } }
        $pattern = [string]$setting.Value
    }
    if ($pattern.Length -eq 0) { return @{ Matched = $false } }
    try { $hit = $Command -cmatch $pattern }
    catch { return @{ Matched = $false; Error = 'planRoom.blockedCommands is not a valid pattern' } }
    if ($hit) { return @{ Matched = $true; Entry = $pattern } }
    return @{ Matched = $false }
}

# Get-NSPlanRoomBlockMessage <nightshift-dir> <list> <entry> - what the planning conversation is told
# when the owner's list blocks a call. Mirrors ns_plan_room_block_message.
function Get-NSPlanRoomBlockMessage {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$List, [Parameter(Mandatory = $true)][string]$Entry)
    return ('BLOCKED: the plan room blocks this: it matches `' + $Entry + '` in planRoom.' + $List +
        ", the owner's list in " + (Get-NSLayoutName $NightshiftDir 'rules') + '. The change was not made. Keep planning; the owner edits that list to allow it.')
}

function Get-NSPlanRoomRulesMessage {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$NightshiftDir)
    return ('BLOCKED: the plan room keeps ' + (Get-NSLayoutName $NightshiftDir 'rules') +
        " to the owner: it holds the room's block lists. Read it with the file-reading tool if the plan needs it; changing it is the owner's.")
}

# Undo-NSPlanRoomEntry <nightshift-dir> <session> - take back a room that was never bound, because the
# conversation that asked for it is working the shift. Mirrors ns_plan_room_withdraw.
function Undo-NSPlanRoomEntry {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$SessionId)
    if ((Get-NSPlanRoomLine $NightshiftDir 1).Length -gt 0) { return $false }
    try { Remove-Item -LiteralPath (Get-NSPlanRoomFile $NightshiftDir) -Force -ErrorAction Stop }
    catch { return $false }
    Write-NSControlLog $NightshiftDir "plan room not opened: conversation $SessionId is working the shift"
    return $true
}

function Get-NSPlanRoomOnShiftMessage {
    return 'BLOCKED: this conversation is working the shift, so it cannot enter the plan room, and the plan room was not opened. Plan in another conversation, or stop the shift first.'
}

# Get-NSOpenEntries <file> <dispositions> - the first line of each `- ` entry that carries none of the
# dispositions: below the file's rule, or anywhere in a file that has none. Mirrors ns_open_entries.
function Get-NSOpenEntries {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Dispositions)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf) -or (Test-NSReparsePoint $Path)) { return , @() }
    $lines = [IO.File]::ReadAllLines($Path)
    $rule = 0
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i].TrimEnd() -cmatch '^--- *$') { $rule = $i + 1; break }
    }
    $open = New-Object Collections.Generic.List[string]
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($block.Kind -cne 'entry' -or $block.Line -le $rule) { continue }
        if (Test-NSReviewHandled ($block.Lines -join "`n") $Dispositions) { continue }
        $open.Add([string]$block.Lines[0])
    }
    return , $open.ToArray()
}

# Get-NSSnagOpenLines <snag-log> - each entry that carries none of the five dispositions Archive files,
# as Line and Text: the entries that stay live and wait for the owner. Mirrors ns_snag_open_lines.
function Get-NSSnagOpenLines {
    param([Parameter(Mandatory = $true)][string]$Path)
    $open = New-Object Collections.Generic.List[object]
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf) -or (Test-NSReparsePoint $Path)) { return , $open.ToArray() }
    $lines = [IO.File]::ReadAllLines($Path)
    $rule = 0
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i].TrimEnd() -cmatch '^--- *$') { $rule = $i + 1; break }
    }
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($block.Kind -cne 'entry' -or $block.Line -le $rule) { continue }
        if (Test-NSReviewHandled ($block.Lines -join "`n") $script:NSReviewDispositions) { continue }
        $open.Add([pscustomobject]@{ Line = $block.Line; Text = ([string]$block.Lines[0]).TrimEnd([char]"`r") })
    }
    return , $open.ToArray()
}

# Get-NSGateSnagsMessage <open-entries> - what the model is told when an ended shift leaves entries
# with no disposition: each by line, the first five of them. Mirrors ns_gate_snags_message.
function Get-NSGateSnagsMessage {
    param([AllowEmptyCollection()][object[]]$Open)
    $named = @($Open | Select-Object -First 5 | ForEach-Object {
            $t = [string]$_.Text
            if ($t.Length -gt 80) { $t = $t.Substring(0, 77) + '...' }
            'line ' + $_.Line + ': ' + $t
        }) -join '; '
    $count = $(if ($Open.Count -eq 1) { '1 snag-log entry carries no disposition, so Archive keeps it' }
        else { [string]$Open.Count + ' snag-log entries carry no disposition, so Archive keeps them' })
    return ('BEFORE YOU STOP - ' + $count + ' live for the owner (' + $named +
        '). Give each one that is settled its disposition after a " ' + [char]0x00B7 + ' " separator - fixed in <commit>, ignored, answered, rejected-because <why> or accepted-tradeoff <why> - and leave open only what the owner must decide. Stopping again releases the session either way.')
}

# Get-NSPlanRecordOpen <nightshift-dir> - the first line of each open plan in the plan record.
# Mirrors ns_plan_record_open.
function Get-NSPlanRecordOpen {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    return , (Get-NSOpenEntries (Get-NSLayoutPath $NightshiftDir 'plan-record') $script:NSPlanRecordClosed)
}

# Get-NSDecisionThreadsOpen <nightshift-dir> - "<file> . <first line>" for each open entry of the
# decision threads, each thread a file of its own in the plan record's shape; empty on a site that
# keeps none. Teammates add threads side by side, so this list is read off the files, never kept.
# Mirrors ns_decision_threads_open.
function Get-NSDecisionThreadsOpen {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $out = New-Object Collections.Generic.List[string]
    if (-not (Test-NSLayoutKey $NightshiftDir 'decisions')) { return , $out.ToArray() }
    $dir = Get-NSLayoutPath $NightshiftDir 'decisions'
    if (-not (Test-Path -LiteralPath $dir -PathType Container) -or (Test-NSReparsePoint $dir)) { return , $out.ToArray() }
    [string[]]$names = @(Get-ChildItem -LiteralPath $dir -Filter '*.md' -File | ForEach-Object { $_.Name })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    foreach ($name in $names) {
        $path = Join-Path $dir $name
        if (Test-NSReparsePoint $path) { continue }
        foreach ($line in (Get-NSOpenEntries $path $script:NSPlanRecordClosed)) {
            $out.Add($name + ' ' + [char]0x00B7 + ' ' + $line)
        }
    }
    return , $out.ToArray()
}

# Get-NSPlanReview <nightshift-dir> - what the plan room walks the owner through, one
# `review <kind> <text>` line each: the latest morning page and the receipts index, every parked
# decision and snag still open, and every item still open or stopped while no shift is running.
# `review none` when there is nothing. Mirrors ns_plan_review.
function Get-NSPlanReview {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $out = New-Object Collections.Generic.List[string]
    $morning = Get-NSReceiptsMorningNames (Get-NSLayoutPath $NightshiftDir 'receipts')
    if ($morning.Count -gt 0) { $out.Add('review morning ' + (Get-NSLayoutName $NightshiftDir 'receipts') + '/' + $morning[-1]) }
    $index = Get-NSLayoutPath $NightshiftDir 'receipts-index'
    if ((Test-Path -LiteralPath $index -PathType Leaf) -and -not (Test-NSReparsePoint $index)) {
        $out.Add('review receipts ' + (Get-NSLayoutName $NightshiftDir 'receipts-index'))
    }
    foreach ($pair in @(@('parking-lot', 'parked'), @('snag-log', 'snag'))) {
        $reviewPath = Get-NSLayoutPath $NightshiftDir $pair[0]
        if ($pair[0] -ceq 'parking-lot') { $reviewPath = Get-NSParkingEntries $NightshiftDir }
        if ([string]::IsNullOrEmpty($reviewPath)) { continue }
        foreach ($line in (Get-NSOpenEntries $reviewPath $script:NSReviewDispositions)) {
            $out.Add('review ' + $pair[1] + ' ' + ($line -creplace '^- ', ''))
        }
    }
    # A running shift's items are that shift's to work, not the owner's to decide.
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    $running = (Test-Path -LiteralPath (Get-NSLayoutPath $NightshiftDir 'armed') -PathType Leaf) -and
        -not ((Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended))
    $punch = Get-NSLayoutPath $NightshiftDir 'punch-list'
    if (-not $running -and (Test-Path -LiteralPath $punch -PathType Leaf)) {
        foreach ($line in @(Get-NSPunchItemsSection $punch)) {
            if ($line -cnotmatch '^- \[( |-)\]') { continue }
            $kind = if ($Matches[1] -ceq '-') { 'stopped' } else { 'open' }
            $text = $line -creplace '^- \[.\][ \t]*', ''
            $text = $text -creplace '[ \t]*<!--.*-->[ \t]*$', ''
            $out.Add("review $kind $text")
        }
    }
    if ($out.Count -eq 0) { $out.Add('review none') }
    return , $out.ToArray()
}

# Get-NSPlanRoomExitWord <prompt> - 'plan-exit' or 'start' when the owner's prompt is an exit command:
# its first word is /nightshift:plan-exit or /nightshift:start, or the same name after '$'. Anything
# else, the same words mid-sentence included, is ''. Mirrors ns_plan_room_exit_word.
function Get-NSPlanRoomExitWord {
    param([AllowEmptyString()][string]$Prompt)
    foreach ($line in ($Prompt -split "`n")) {
        $words = @($line.Trim() -split '\s+' | Where-Object { $_.Length -gt 0 })
        if ($words.Count -eq 0) { continue }
        switch -CaseSensitive ($words[0]) {
            '/nightshift:plan-exit' { return 'plan-exit' }
            '$nightshift:plan-exit' { return 'plan-exit' }
            '/nightshift:start' { return 'start' }
            '$nightshift:start' { return 'start' }
        }
        return ''
    }
    return ''
}

# Exit-NSPlanRoom <nightshift-dir> <how> - the owner leaves: the marker goes and the shift log says
# how. False when no room was open or the marker could not be removed. Mirrors ns_plan_room_leave.
function Exit-NSPlanRoom {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$How)
    if (-not (Test-NSPlanRoomOpen $NightshiftDir)) { return $false }
    $bound = Get-NSPlanRoomLine $NightshiftDir 1
    $f = Get-NSPlanRoomFile $NightshiftDir
    try { Remove-Item -LiteralPath $f -Force -ErrorAction Stop }
    catch { return $false }
    if (Test-Path -LiteralPath $f) { return $false }
    $line = "plan room closed by the owner: $How"
    if ($bound.Length -gt 0) { $line += " (conversation $bound)" }
    Write-NSControlLog $NightshiftDir $line
    return $true
}

# Get-NSPlanRoomLeftContext <word> - what the conversation is told after the owner's command closed
# the room. Mirrors ns_plan_room_left_context.
function Get-NSPlanRoomLeftContext {
    param([Parameter(Mandatory = $true)][string]$Word)
    if ($Word -ceq 'start') { return 'nightshift: the owner left the plan room by starting the shift. Nothing is fenced any more.' }
    return 'nightshift: the owner left the plan room. Nothing is fenced any more; to build the plan, promote it into the punch list and Start.'
}

# Test-NSPlanRoomTarget <target> - a path or command that reaches the plan room marker. Mirrors
# ns_hardhat_plan_room_targeted.
function Test-NSPlanRoomTarget {
    param([AllowEmptyString()][string]$Target)
    $t = $Target.Replace('\', '/').Replace('"', '').Replace("'", '')
    if ($t -cmatch '(^|[/\s])\.?plan-room($|[^A-Za-z0-9_.-])') { return $true }
    if ($t -cmatch '(^|[^A-Za-z0-9_-])plan-exit(\.sh|\.ps1)?($|[^A-Za-z0-9_./-])') { return $true }
    if ($t -cnotmatch '\.nightshift') { return $false }
    if ($t -cmatch 'plan-[*?\[{]' -or $t.Contains('.nightshift/*') -or $t.Contains('.nightshift/.*') -or $t -cmatch 'run/[*?]') { return $true }
    return $false
}

# File maps: the files an item and a shift changed, drawn by the runtime at each tick. With
# receipts.evidence.fileMap on, the tick writes the item's map, from the commits made since the
# previous tick, as a generated block at the end of its receipt, and the shift's, from the commit
# the shift started on to HEAD, as receipts/shift-map.md. In artifact mode the item map lists the
# paths the receipt declares under any heading that name a file in the work target, and the shift
# map is their union. Mirrors lib/file-map.sh byte for byte.
$script:NSFileMapCollapse = 40

function Test-NSFileMapEnabled {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    return ((Get-NSReceiptsField $Workspace 'evidence.fileMap') -ceq 'on')
}

# Get-NSFileMapField <workspace> <key> - one value from run/file-map, or ''.
function Get-NSFileMapField {
    param([Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Key)
    $path = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'file-map'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) { return '' }
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        if ($line.StartsWith($Key + '=', [StringComparison]::Ordinal)) { return $line.Substring($Key.Length + 1).TrimEnd("`r") }
    }
    return ''
}

# Set-NSFileMapField <workspace> <key> <value> - write one value into run/file-map, keeping the others.
function Set-NSFileMapField {
    param([Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Key,
          [AllowEmptyString()][string]$Value)
    $path = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'file-map'
    if (Test-NSReparsePoint $path) { return }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $path) -Force
    $lines = New-Object Collections.Generic.List[string]
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        foreach ($line in [IO.File]::ReadAllLines($path)) {
            if (-not $line.StartsWith($Key + '=', [StringComparison]::Ordinal)) { $lines.Add($line.TrimEnd("`r")) }
        }
    }
    $lines.Add($Key + '=' + $Value)
    [IO.File]::WriteAllText($path, (($lines -join "`n") + "`n"), (New-Object Text.UTF8Encoding($false)))
}

# Get-NSFileMapShiftId <workspace> - tonight's shift id, or ''.
function Get-NSFileMapShiftId {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $state = Get-NSShiftPolicyState $Workspace
    if ($state['state'] -ceq 'valid') { return [string]$state['policy']['shiftId'] }
    return ''
}

# Get-NSFileMapHead <workspace> - HEAD of the work target, or ''.
function Get-NSFileMapHead {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    try { $target = Resolve-NSWorkTarget $Workspace } catch { return '' }
    $result = Invoke-NSGitCommand $target @('rev-parse', '--verify', '--quiet', 'HEAD')
    if ($result.ExitCode -ne 0 -or $result.Lines.Count -eq 0) { return '' }
    return ([string]$result.Lines[0]).Trim()
}

# Start-NSFileMap <workspace> - record the commit tonight's shift starts on, once per shift.
function Start-NSFileMap {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    if (-not (Test-NSFileMapEnabled $Workspace)) { return }
    $mode = 'repository'
    try { $mode = Get-NSWorkMode $Workspace } catch { return }
    if ($mode -cne 'repository') { return }
    $sid = Get-NSFileMapShiftId $Workspace
    if ((Get-NSFileMapField $Workspace 'base').Length -gt 0) {
        $recorded = Get-NSFileMapField $Workspace 'shift'
        if ($recorded -ceq $sid) { return }
        # A continued shift keeps the commit it started on under its new id.
        if ($recorded -ceq $script:NSShiftContinued) {
            Set-NSFileMapField $Workspace 'shift' $sid
            return
        }
    }
    $head = Get-NSFileMapHead $Workspace
    if ($head.Length -eq 0) { return }
    Set-NSFileMapField $Workspace 'shift' $sid
    Set-NSFileMapField $Workspace 'base' $head
    Set-NSFileMapField $Workspace 'last' $head
}

# Get-NSGitZeroFields <dir> <args> - git's NUL-separated output as fields, or $null when git fails.
function Get-NSGitZeroFields {
    param([Parameter(Mandatory = $true)][string]$Directory, [Parameter(Mandatory = $true)][string[]]$Arguments)
    $previousEncoding = [Console]::OutputEncoding
    $previousEap = $ErrorActionPreference
    $hadNative = Test-Path Variable:PSNativeCommandUseErrorActionPreference
    $previousNative = $false
    if ($hadNative) { $previousNative = $PSNativeCommandUseErrorActionPreference; $PSNativeCommandUseErrorActionPreference = $false }
    try {
        [Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)
        $ErrorActionPreference = 'Continue'
        $output = & git -C $Directory @Arguments 2>$null
        if ($LASTEXITCODE -ne 0) { return $null }
        $text = (@($output) | ForEach-Object { [string]$_ }) -join "`n"
        $fields = New-Object Collections.Generic.List[string]
        foreach ($field in $text.Split([char]0)) { $fields.Add($field) }
        if ($fields.Count -gt 0 -and $fields[$fields.Count - 1].Length -eq 0) { $fields.RemoveAt($fields.Count - 1) }
        return , $fields.ToArray()
    }
    catch {
        return $null
    }
    finally {
        [Console]::OutputEncoding = $previousEncoding
        $ErrorActionPreference = $previousEap
        if ($hadNative) { $PSNativeCommandUseErrorActionPreference = $previousNative }
    }
}

# Get-NSFileMapGitRows <dir> <from> <to> - one row per changed path, renames and copies under their
# new path, or $null when git cannot read the range. Mirrors ns_filemap_git_rows.
function Get-NSFileMapGitRows {
    param([Parameter(Mandatory = $true)][string]$Directory, [Parameter(Mandatory = $true)][string]$From,
          [Parameter(Mandatory = $true)][string]$To)
    $names = Get-NSGitZeroFields $Directory @('diff', '-M', '--name-status', '-z', $From, $To)
    if ($null -eq $names) { return $null }
    $counts = Get-NSGitZeroFields $Directory @('diff', '-M', '--numstat', '-z', $From, $To)
    if ($null -eq $counts) { return $null }
    $add = New-Object 'Collections.Generic.Dictionary[string,string]' ([StringComparer]::Ordinal)
    $del = New-Object 'Collections.Generic.Dictionary[string,string]' ([StringComparer]::Ordinal)
    $i = 0
    while ($i -lt $counts.Count) {
        $rec = $counts[$i]; $i++
        $parts = $rec.Split([char]"`t", 3)
        if ($parts.Count -lt 3) { continue }
        $path = $parts[2]
        if ($path.Length -eq 0) { $i++; $path = $(if ($i -lt $counts.Count) { $counts[$i] } else { '' }); $i++ }
        $add[$path] = $parts[0]
        $del[$path] = $parts[1]
    }
    $rows = New-Object Collections.Generic.List[object]
    $i = 0
    while ($i -lt $names.Count) {
        $st = $names[$i]; $i++
        if ($st.Length -eq 0) { continue }
        $old = ''
        if ($st[0] -ceq 'R' -or $st[0] -ceq 'C') { $old = $names[$i]; $i++ }
        $path = $(if ($i -lt $names.Count) { $names[$i] } else { '' }); $i++
        $a = '0'; $d = '0'
        if ($add.ContainsKey($path)) { $a = $add[$path]; $d = $del[$path] }
        $rows.Add([pscustomobject]@{ Path = $path; Status = [string]$st[0]; Old = $old; Add = $a; Del = $d })
    }
    return , $rows.ToArray()
}

# Get-NSFileMapOutputs <receipt> [<work-target>] [-Missing] - the paths a receipt declares, under
# any heading: relative link targets and backticked paths, without a leading ./, sorted and unique.
# Generated blocks and HTML comments are skipped. With a work target, only paths that name a file in
# it are kept; with -Missing, only the declared paths that name nothing, neither in the work target
# nor beside the receipt where its evidence lives. Mirrors ns_filemap_outputs.
function Get-NSFileMapOutputs {
    param([Parameter(Mandatory = $true)][string]$Receipt, [AllowEmptyString()][string]$Target = '', [switch]$Missing)
    $found = New-Object 'Collections.Generic.SortedSet[string]' ([StringComparer]::Ordinal)
    if (-not (Test-Path -LiteralPath $Receipt -PathType Leaf) -or (Test-NSReparsePoint $Receipt)) { return , @() }
    $skip = $false
    $comment = $false
    foreach ($raw in [IO.File]::ReadAllLines($Receipt)) {
        $line = $raw.TrimEnd("`r")
        if ($skip) { if ($line -cmatch '^<!-- /(nightshift:[a-z-]+|usage) -->$') { $skip = $false }; continue }
        if ($line -cmatch '^<!-- (nightshift:[a-z-]+|usage) -->$') { $skip = $true; continue }
        if ($comment) { if ($line.Contains('-->')) { $comment = $false }; continue }
        if ($line.StartsWith('<!--', [StringComparison]::Ordinal)) { if (-not $line.Contains('-->')) { $comment = $true }; continue }
        $candidates = New-Object Collections.Generic.List[string]
        foreach ($m in [regex]::Matches($line, '\]\(([^)]+)\)')) {
            $t = ($m.Groups[1].Value -split '[ \t]', 2)[0]
            if ($t -cmatch '^[a-z][a-z0-9+.-]*:' -or $t.StartsWith('#') -or $t.StartsWith('/')) { continue }
            $candidates.Add($t)
        }
        foreach ($m in [regex]::Matches($line, '`([^`]+)`')) {
            $t = $m.Groups[1].Value
            if ($t -cmatch '[ \t]' -or $t -cmatch '^[a-z][a-z0-9+.-]*:' -or $t.StartsWith('/')) { continue }
            if (-not $t.Contains('/') -and $t -cnotmatch '\.[A-Za-z0-9]+$') { continue }
            $candidates.Add($t)
        }
        foreach ($t in $candidates) {
            $p = $t
            if ($p.StartsWith('./', [StringComparison]::Ordinal)) { $p = $p.Substring(2) }
            if ($p.Trim().Length -eq 0) { continue }
            if ($p -ceq '..' -or $p.StartsWith('../', [StringComparison]::Ordinal) -or $p.EndsWith('/..', [StringComparison]::Ordinal) -or $p.Contains('/../')) { continue }
            if ($Target.Length -gt 0) {
                $full = Join-Path $Target $p
                $present = (Test-Path -LiteralPath $full -PathType Leaf) -and -not (Test-NSReparsePoint $full)
                if ($Missing) {
                    if ($present -or (Test-Path -LiteralPath (Join-Path (Split-Path -Parent $Receipt) $p))) { continue }
                }
                elseif (-not $present) { continue }
            }
            elseif ($Missing) { continue }
            $null = $found.Add($p)
        }
    }
    return , @($found)
}

# Format-NSFileMap <rows> <git|artifact> - the map's summary line and tree. Mirrors ns_filemap_render.
function Format-NSFileMap {
    param([AllowEmptyCollection()][object[]]$Rows = @(), [Parameter(Mandatory = $true)][string]$Kind)
    $n = $Rows.Count
    if ($n -eq 0) {
        if ($Kind -ceq 'git') { return "No files changed.`n" }
        return "No outputs declared.`n"
    }
    $countsOf = { param($r) if ($r.Add -ceq '-') { 'binary' } else { '+' + $r.Add + ' -' + $r.Del } }
    $lines = New-Object Collections.Generic.List[string]
    if ($n -le $script:NSFileMapCollapse) {
        $entries = foreach ($r in $Rows) {
            $slash = $r.Path.LastIndexOf('/')
            $dir = $(if ($slash -ge 0) { $r.Path.Substring(0, $slash) } else { '' })
            $name = $(if ($slash -ge 0) { $r.Path.Substring($slash + 1) } else { $r.Path })
            [pscustomobject]@{ Dir = $dir; Name = $name; Row = $r }
        }
        $sorted = [Collections.Generic.List[object]]::new()
        foreach ($e in $entries) { $sorted.Add($e) }
        $sorted.Sort([Comparison[object]] {
                param($x, $y)
                $c = [string]::CompareOrdinal($x.Dir, $y.Dir)
                if ($c -ne 0) { return $c }
                return [string]::CompareOrdinal($x.Name, $y.Name)
            })
        $dir = $null
        foreach ($e in $sorted) {
            if ($null -eq $dir -or $e.Dir -cne $dir) {
                $dir = $e.Dir
                $lines.Add($(if ($dir.Length -eq 0) { './' } else { $dir + '/' }))
            }
            if ($Kind -ceq 'git') {
                $line = '  ' + $e.Row.Status + ' ' + $e.Name + '  ' + (& $countsOf $e.Row)
                if ($e.Row.Old.Length -gt 0) { $line += '  (from ' + $e.Row.Old + ')' }
                $lines.Add($line)
            }
            else {
                $lines.Add('  ' + $e.Name)
            }
        }
    }
    else {
        $keyOf = {
            param([string]$p, [int]$depth)
            $parts = $p.Split('/')
            if ($parts.Count - 1 -lt $depth) { return $p }
            return (($parts[0..($depth - 1)]) -join '/') + '/'
        }
        $depth = 3
        for (; $depth -ge 1; $depth--) {
            $seen = New-Object 'Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
            foreach ($r in $Rows) { $null = $seen.Add((& $keyOf $r.Path $depth)) }
            if ($seen.Count -le $script:NSFileMapCollapse -or $depth -eq 1) { break }
        }
        $files = New-Object 'Collections.Generic.Dictionary[string,long]' ([StringComparer]::Ordinal)
        $plus = New-Object 'Collections.Generic.Dictionary[string,long]' ([StringComparer]::Ordinal)
        $minus = New-Object 'Collections.Generic.Dictionary[string,long]' ([StringComparer]::Ordinal)
        $keyed = New-Object Collections.Generic.List[object]
        foreach ($r in $Rows) {
            $k = & $keyOf $r.Path $depth
            if ($k.EndsWith('/')) {
                if (-not $files.ContainsKey($k)) { $files[$k] = 0; $plus[$k] = 0; $minus[$k] = 0 }
                $files[$k]++
                if ($r.Add -cne '-') { $plus[$k] += [long]$r.Add; $minus[$k] += [long]$r.Del }
                continue
            }
            if ($Kind -ceq 'git') {
                $line = $r.Status + ' ' + $r.Path + '  ' + (& $countsOf $r)
                if ($r.Old.Length -gt 0) { $line += '  (from ' + $r.Old + ')' }
            }
            else { $line = $r.Path }
            $keyed.Add([pscustomobject]@{ Key = $k; Line = $line })
        }
        foreach ($k in $files.Keys) {
            $count = $files[$k]
            if ($Kind -ceq 'git') {
                $line = $k + '  ' + $count + $(if ($count -eq 1) { ' file' } else { ' files' }) + '  +' + $plus[$k] + ' -' + $minus[$k]
            }
            else {
                $line = $k + '  ' + $count + $(if ($count -eq 1) { ' output' } else { ' outputs' })
            }
            $keyed.Add([pscustomobject]@{ Key = $k; Line = $line })
        }
        $keyed.Sort([Comparison[object]] {
                param($x, $y)
                $c = [string]::CompareOrdinal($x.Key, $y.Key)
                if ($c -ne 0) { return $c }
                return [string]::CompareOrdinal($x.Line, $y.Line)
            })
        foreach ($e in $keyed) { $lines.Add($e.Line) }
    }
    $collapsed = $n -gt $script:NSFileMapCollapse
    if ($Kind -ceq 'git') {
        $a = [long]0; $d = [long]0
        foreach ($r in $Rows) { if ($r.Add -cne '-') { $a += [long]$r.Add; $d += [long]$r.Del } }
        $summary = '{0} {1} changed, +{2} -{3}' -f $n, $(if ($n -eq 1) { 'file' } else { 'files' }), $a, $d
    }
    else {
        $summary = '{0} {1} declared' -f $n, $(if ($n -eq 1) { 'output' } else { 'outputs' })
    }
    if ($collapsed) { $summary += ', folders collapsed' }
    $fence = '```'
    return ($summary + "`n`n" + $fence + "text`n" + ($lines -join "`n") + "`n" + $fence + "`n")
}

# Get-NSFileMapSummary <page> - the summary line of a drawn map, or ''. Mirrors ns_filemap_summary.
function Get-NSFileMapSummary {
    param([Parameter(Mandatory = $true)][string]$Page)
    if (-not (Test-Path -LiteralPath $Page -PathType Leaf) -or (Test-NSReparsePoint $Page)) { return '' }
    $dash = [string][char]0x2014
    foreach ($raw in [IO.File]::ReadAllLines($Page)) {
        $line = $raw.TrimEnd("`r")
        if ($line -cmatch '^[0-9]+ (file|files|output|outputs) ' -or $line -cmatch '^No (files changed|outputs declared)\.$' -or
            $line.StartsWith('unavailable ' + $dash + ' ', [StringComparison]::Ordinal)) { return $line }
    }
    return ''
}

# Invoke-NSFileMapTick <nightshift-dir> <workspace> <label> - draw the item's map into its receipt and
# the shift's into receipts/shift-map.md. Mirrors ns_filemap_tick.
function Invoke-NSFileMapTick {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project,
          [Parameter(Mandatory = $true)][string]$Label)
    if (-not (Test-NSFileMapEnabled $Project)) { return }
    $receipt = Get-NSReceiptPath $Project $Label
    if (-not (Test-Path -LiteralPath $receipt -PathType Leaf) -or (Test-NSReparsePoint $receipt)) { return }
    $dir = Get-NSReceiptsDir $Project
    $page = Get-NSLayoutPath $NightshiftDir 'shift-map'
    $utf8 = New-Object Text.UTF8Encoding($false)
    $dash = [string][char]0x2014
    $mode = 'repository'
    try { $mode = Get-NSWorkMode $Project } catch { $mode = 'repository' }
    if ($mode -ceq 'artifact') {
        # Without a resolvable work target the map lists every declared path, as on POSIX.
        $target = ''
        try { $target = Resolve-NSWorkTarget $Project } catch { $target = '' }
        $rows = @(Get-NSFileMapOutputs $receipt $target | ForEach-Object { [pscustomobject]@{ Path = $_; Status = ''; Old = ''; Add = ''; Del = '' } })
        $mapText = "## File map`n`n" + (Format-NSFileMap -Rows $rows -Kind 'artifact')
        # A declared output that names nothing is shown, so a mistyped path is seen at review.
        if ($target.Length -gt 0) {
            $missingPaths = @(Get-NSFileMapOutputs $receipt $target -Missing)
            if ($missingPaths.Count -gt 0) {
                if (-not $mapText.EndsWith("`n")) { $mapText += "`n" }
                $mapText += "`nDeclared but not found in the work target: " + (($missingPaths | ForEach-Object { '`' + $_ + '`' }) -join ', ') + "`n"
            }
        }
        Write-NSReceiptBlock $receipt 'file-map' $mapText
        $union = New-Object 'Collections.Generic.SortedSet[string]' ([StringComparer]::Ordinal)
        foreach ($name in (Get-NSTickedReceiptNames $Project)) {
            foreach ($p in (Get-NSFileMapOutputs (Join-Path $dir $name) $target)) { $null = $union.Add($p) }
        }
        $all = @($union | ForEach-Object { [pscustomobject]@{ Path = $_; Status = ''; Old = ''; Add = ''; Del = '' } })
        [IO.File]::WriteAllText($page, ("# Shift file map`n`nThe outputs the ticked items declare.`n`n" + (Format-NSFileMap -Rows $all -Kind 'artifact')), $utf8)
        return
    }
    $base = Get-NSFileMapField $Project 'base'
    $last = Get-NSFileMapField $Project 'last'
    if ($last.Length -eq 0) { $last = $base }
    $head = Get-NSFileMapHead $Project
    $target = ''
    try { $target = Resolve-NSWorkTarget $Project } catch { $target = '' }
    $short = { param([string]$s) if ($s.Length -gt 12) { $s.Substring(0, 12) } else { $s } }
    if ($base.Length -eq 0) {
        $body = "## File map`n`nunavailable $dash no starting commit was recorded when the shift started`n"
    }
    elseif ($head.Length -eq 0) {
        $body = "## File map`n`nunavailable $dash the work target has no readable HEAD`n"
    }
    else {
        $rows = Get-NSFileMapGitRows $target $last $head
        if ($null -eq $rows) { $body = "## File map`n`nunavailable $dash git could not read $(& $short $last)..$(& $short $head)`n" }
        else { $body = "## File map`n`n" + (Format-NSFileMap -Rows $rows -Kind 'git') }
    }
    Write-NSReceiptBlock $receipt 'file-map' $body
    $shiftRows = $null
    if ($base.Length -gt 0 -and $head.Length -gt 0) { $shiftRows = Get-NSFileMapGitRows $target $base $head }
    if ($null -ne $shiftRows) {
        $text = "# Shift file map`n`nFrom $(& $short $base), where the shift started, to $(& $short $head).`n`n" + (Format-NSFileMap -Rows $shiftRows -Kind 'git')
    }
    elseif ($base.Length -gt 0 -and $head.Length -gt 0) {
        $text = "# Shift file map`n`nunavailable $dash git could not read $(& $short $base)..$(& $short $head)`n"
    }
    else {
        $text = "# Shift file map`n`nunavailable $dash no starting commit was recorded when the shift started`n"
    }
    [IO.File]::WriteAllText($page, $text, $utf8)
    if ($head.Length -gt 0) { Set-NSFileMapField $Project 'last' $head }
}

# Get-NSRecordField <file> <key> - one value from a key=value run record, or ''. Mirrors
# ns_record_get.
function Get-NSRecordField {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Key)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf) -or (Test-NSReparsePoint $Path)) { return '' }
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line.StartsWith($Key + '=', [StringComparison]::Ordinal)) { return $line.Substring($Key.Length + 1).TrimEnd("`r") }
    }
    return ''
}

# Set-NSRecordField <file> <key> <value> - write one value into a key=value run record, keeping the
# others. Mirrors ns_record_set.
function Set-NSRecordField {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Key,
          [AllowEmptyString()][string]$Value)
    if (Test-NSReparsePoint $Path) { return }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force
    $lines = New-Object Collections.Generic.List[string]
    if (Test-Path -LiteralPath $Path -PathType Leaf) {
        foreach ($line in [IO.File]::ReadAllLines($Path)) {
            if (-not $line.StartsWith($Key + '=', [StringComparison]::Ordinal)) { $lines.Add($line.TrimEnd("`r")) }
        }
    }
    $lines.Add($Key + '=' + $Value)
    [IO.File]::WriteAllText($Path, (($lines -join "`n") + "`n"), (New-Object Text.UTF8Encoding($false)))
}

# The architecture diagram: with receipts.evidence.architecture on, the model keeps
# receipts/architecture.md and each receipt says whether its item changed it; at the tick the
# runtime copies the diagram into the item's evidence folder when it differs from the last copy and
# links the receipt to the diagram as it stood after that item. Mirrors lib/architecture.sh.
function Test-NSArchitectureEnabled {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    return ((Get-NSReceiptsField $Workspace 'evidence.architecture') -ceq 'on')
}

function Invoke-NSArchitectureTick {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Project,
          [Parameter(Mandatory = $true)][string]$Label)
    if (-not (Test-NSArchitectureEnabled $Project)) { return }
    $receipt = Get-NSReceiptPath $Project $Label
    if (-not (Test-Path -LiteralPath $receipt -PathType Leaf) -or (Test-NSReparsePoint $receipt)) { return }
    $dir = Get-NSReceiptsDir $Project
    $page = Get-NSLayoutPath $NightshiftDir 'architecture'
    $state = Get-NSLayoutPath $NightshiftDir 'architecture-state'
    $sid = Get-NSFileMapShiftId $Project
    $last = ''
    if ((Get-NSRecordField $state 'shift') -ceq $sid) { $last = Get-NSRecordField $state 'last' }
    $dash = [string][char]0x2014
    if ((Test-Path -LiteralPath $page -PathType Leaf) -and -not (Test-NSReparsePoint $page)) {
        $base = [IO.Path]::GetFileNameWithoutExtension($receipt)
        $previous = $(if ($last.Length -gt 0) { Join-Path (Join-Path $dir $last) 'architecture.md' } else { '' })
        if ($last.Length -eq 0 -or -not (Test-Path -LiteralPath $previous -PathType Leaf) -or -not (Test-NSSameFileBytes $page $previous)) {
            $folder = Join-Path $dir $base
            try {
                $null = New-Item -ItemType Directory -Path $folder -Force
                if (-not (Test-NSReparsePoint $folder)) {
                    Copy-Item -LiteralPath $page -Destination (Join-Path $folder 'architecture.md') -Force
                    $last = $base
                    Set-NSRecordField $state 'shift' $sid
                    Set-NSRecordField $state 'last' $last
                }
            }
            catch {
                Write-Warning ('architecture: the diagram could not be copied for ' + $Label + ': ' + $_.Exception.Message)
            }
        }
        if ($last.Length -gt 0) { $body = "**Architecture after this item:** [architecture.md](./$last/architecture.md)`n" }
        else { $body = "**Architecture after this item:** unavailable $dash the diagram could not be copied`n" }
    }
    else {
        # No item has drawn the diagram yet, so the receipt has nothing to link.
        return
    }
    Write-NSReceiptBlock $receipt 'architecture' $body
}

# Get-NSArchitectureReceiptLines <workspace> - each ticked item with its receipt's path, list order.
function Get-NSArchitectureReceipts {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $out = New-Object Collections.Generic.List[object]
    $punch = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list'
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf)) { return , $out.ToArray() }
    $dir = Get-NSReceiptsDir $Workspace
    foreach ($row in (Get-NSItemRows $punch 'ticked')) {
        $out.Add([pscustomobject]@{ Label = $row.Label; Path = (Join-Path $dir ((Get-NSReceiptBase $Workspace $row.Label $row.Id) + '.md')) })
    }
    return , $out.ToArray()
}

# Get-NSArchitectureChanges <workspace> - each ticked item whose receipt says `Diagram: updated - ...`,
# with what changed, list order. Mirrors ns_architecture_changes.
function Get-NSArchitectureChanges {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $out = New-Object Collections.Generic.List[object]
    $prefix = '^[-*\s]*Diagram: updated ' + [char]0x2014 + ' (.*)$'
    foreach ($item in (Get-NSArchitectureReceipts $Workspace)) {
        if (-not (Test-Path -LiteralPath $item.Path -PathType Leaf) -or (Test-NSReparsePoint $item.Path)) { continue }
        foreach ($raw in [IO.File]::ReadAllLines($item.Path)) {
            $line = $raw.TrimEnd("`r")
            if ($line -cmatch $prefix -and $Matches[1].Length -gt 0) {
                $out.Add([pscustomobject]@{ Label = $item.Label; What = $Matches[1] })
                break
            }
        }
    }
    return , $out.ToArray()
}

# Get-NSArchitectureNotice <workspace> - the item-start notice's instruction while the diagram is on.
function Get-NSArchitectureNotice {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    if (-not (Test-NSArchitectureEnabled $Workspace)) { return '' }
    $dash = [string][char]0x2014
    return ('after the commit and before the tick, update ' + (Get-NSLayoutName (Join-Path $Workspace '.nightshift') 'receipts') +
        '/architecture.md only if this item changed the structure, then write `Diagram: updated ' + $dash + ' <what changed>` or `Diagram: unchanged ' + $dash + ' <why>` in the receipt')
}

function Write-NSShiftEndLog {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Message
    )
    if (-not (Test-Path -LiteralPath $NightshiftDir -PathType Container)) { return }
    $log = Get-NSLayoutPath $NightshiftDir 'shift-log'
    $dir = Split-Path -Parent $log
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
    $line = '{0} - {1}{2}' -f (Get-NSLocalNow -Seconds), $Message, [Environment]::NewLine
    [IO.File]::AppendAllText($log, $line, $script:NSUtf8NoBom)
}

function Invoke-NSShiftEndQuiet {
    param([Parameter(Mandatory = $true)][scriptblock]$Body)
    $originalOut = [Console]::Out
    $originalErr = [Console]::Error
    $swallow = New-Object IO.StringWriter
    try {
        [Console]::SetOut($swallow)
        [Console]::SetError($swallow)
        & $Body
    }
    finally {
        [Console]::SetOut($originalOut)
        [Console]::SetError($originalErr)
    }
}

# Invoke-NSHelperEnd <ns> <parent> <summary> - clock out a helper run. Its contract, deadline and
# policy belong to the parent, which ends them; the helper only closes its own run: the ended marker,
# the armed marker and its lease, with a line in the shift log, which is its parent's. Mirrors
# ns_helper_end.
function Invoke-NSHelperEnd {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Parent,
        [Parameter(Mandatory = $true)][string]$Summary
    )
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    $armed = Get-NSLayoutPath $NightshiftDir 'armed'
    if (Test-NSReparsePoint $ended) { Remove-Item -LiteralPath $ended -Force -ErrorAction SilentlyContinue }
    try { [IO.File]::WriteAllText($ended, '', $script:NSUtf8NoBom) }
    catch {
        Write-NSShiftEndLog $NightshiftDir ('clock-out refused: cannot write ' + (Get-NSLayoutName $NightshiftDir 'ended'))
        return $false
    }
    Add-NSWorkerUsageRecord $NightshiftDir
    Invoke-NSGateUsageHandback $NightshiftDir (Split-Path -Parent $NightshiftDir)
    Remove-Item -LiteralPath $armed -Force -ErrorAction SilentlyContinue
    if (-not (Release-NSLease $NightshiftDir)) {
        Start-Sleep -Milliseconds 200
        if (-not (Release-NSLease $NightshiftDir)) {
            Write-NSShiftEndLog $NightshiftDir 'process lease release deferred: lease mutex remained busy'
        }
    }
    $helper = [string]$env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Parent
    try { Write-NSShiftEndLog $NightshiftDir "helper $helper clocked out: $Summary" }
    finally { $env:NIGHTSHIFT_RUN = $helper }
    return ((Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended) -and -not (Test-Path -LiteralPath $armed))
}

# Get-NSHelperParent <ns> - the parent run of the run NIGHTSHIFT_RUN names, empty for a run that is
# no helper.
function Get-NSHelperParent {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if ([string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN)) { return '' }
    return (Get-NSLayoutHelperField $NightshiftDir $env:NIGHTSHIFT_RUN 'parent')
}

# The one terminal sequence. Every Windows gate and the Cursor watchman end a shift here.
# Returns true once .ended is a real file and the armed marker is gone.
function Invoke-NSShiftEnd {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Summary
    )
    $ns = Join-Path $Workspace '.nightshift'
    if (-not (Test-Path -LiteralPath $ns -PathType Container)) { return $false }
    $helperParent = Get-NSHelperParent $ns
    if ($helperParent.Length -gt 0) { return (Invoke-NSHelperEnd $ns $helperParent $Summary) }
    # Whatever ends the shift - its stop-work order, quitting time, the last tick - ends its helpers.
    $null = Stop-NSRunHelpers $ns ([string]$env:NIGHTSHIFT_RUN) 'stopped with its shift'
    $ended = Get-NSLayoutPath $ns 'ended'
    $armed = Get-NSLayoutPath $ns 'armed'
    if (Test-NSReparsePoint $ended) {
        Remove-Item -LiteralPath $ended -Force -ErrorAction SilentlyContinue
    }
    try {
        [IO.File]::WriteAllText($ended, '', $script:NSUtf8NoBom)
    }
    catch {
        Write-NSShiftEndLog $ns ('clock-out refused: cannot write ' + (Get-NSLayoutName $ns 'ended'))
        return $false
    }
    Add-NSWorkerUsageRecord $ns
    if (-not (Invoke-NSUsageRebuildUnhooked $ns $Workspace)) {
        Write-NSShiftEndLog $ns 'usage: items worked without hooks could not be read back from the session transcript'
    }
    Invoke-NSGateUsageFlush $ns $Workspace
    Remove-Item -LiteralPath $armed -Force -ErrorAction SilentlyContinue
    if (-not (Release-NSLease $ns)) {
        Start-Sleep -Milliseconds 200
        if (-not (Release-NSLease $ns)) {
            Write-NSShiftEndLog $ns 'process lease release deferred: lease mutex remained busy'
        }
    }
    $endedId = 'unknown'
    try {
        $endedState = Get-NSShiftPolicyState $Workspace
        if ($endedState['state'] -ceq 'valid') { $endedId = [string]$endedState['policy']['shiftId'] }
    }
    catch {
        $endedId = 'unknown'
    }
    # The morning page reads endedAt from this record, so the record is written before the page.
    $endedName = Get-NSShiftName (Get-NSLayoutPath $ns 'punch-list')
    $endedFolder = ''
    try {
        $claimed = Get-NSArchiveDir -Workspace $Workspace -Date (Get-Date -Format 'yyyy-MM-dd') -ShiftId $endedId -Name $endedName
        if (-not [string]::IsNullOrEmpty($claimed)) { $endedFolder = Split-Path -Leaf $claimed }
    }
    catch {
        Write-NSShiftEndLog $ns ('archive folder not claimed: ' + $_.Exception.Message)
    }
    $hostName = ''
    $recorded = Read-NSSession $ns
    if ($null -ne $recorded) { $hostName = [string]$recorded.HostName }
    Write-NSEndedRecord -StateDir $ns -ShiftId $endedId `
        -ArchiveRoot ([string](Get-NSPolicyGroupSetting $Workspace 'archive.root')['value']) `
        -ArchiveLayout ([string](Get-NSPolicyGroupSetting $Workspace 'archive.layout')['value']) `
        -ShiftName $endedName -ArchiveFolder $endedFolder -HostName $hostName
    if (Test-NSArchiveAutomatic $Workspace) {
        $pending = Get-NSLayoutPath $ns 'pending-filing'
        if (Test-NSReparsePoint $pending) { Remove-Item -LiteralPath $pending -Force -ErrorAction SilentlyContinue }
        [IO.File]::WriteAllText($pending, ('date=' + (Get-Date -Format 'yyyy-MM-dd') + "`nshiftId=$endedId`n"), $script:NSUtf8NoBom)
        Write-NSShiftEndLog $ns 'archive.automatic is on - filing is due for this shift'
    }
    # Best effort, never blocks the release. A render failure is logged and the clock-out continues.
    try { Update-NSDecisionPages $ns }
    catch { Write-NSShiftEndLog $ns ('the decisions pages were not rebuilt: ' + $_.Exception.Message) }
    if (Test-NSHandoffEnabled $Workspace) {
        try {
            $kept = Get-NSMorningReceiptPath $Workspace
            if (Test-Path -LiteralPath $kept) {
                Write-NSShiftEndLog $ns "morning receipt kept: $kept already exists for this shift"
            }
            else {
                Invoke-NSShiftEndQuiet { $null = Write-NSMorningReceiptFile $Workspace }
            }
        }
        catch {
            $failed = $_.Exception.Message
            if ([string]::IsNullOrEmpty($failed)) { $failed = 'morning receipt failed' }
            Write-NSShiftEndLog $ns ("morning receipt render failed: " + (($failed -split "`r?`n")[0]))
        }
    }
    else {
        Write-NSShiftEndLog $ns 'morning receipt disabled by the owner (handoff.enabled) - every record stands'
    }
    $policyPath = Get-NSLayoutPath $ns 'shift-policy'
    if ((Test-Path -LiteralPath $policyPath -PathType Leaf) -and -not (Test-NSReparsePoint $policyPath)) {
        try {
            Invoke-NSShiftEndQuiet { $null = Invoke-NSShiftPolicyArchive -Workspace $Workspace -Date (Get-Date -Format 'yyyy-MM-dd') }
        }
        catch {
            Write-NSShiftEndLog $ns ('shift policy archive failed: ' + $_.Exception.Message)
        }
    }
    try {
        Invoke-NSShiftEndQuiet { $null = Invoke-NSEvidenceArchive -Workspace $Workspace -ShiftId $endedId }
    }
    catch {
        Write-NSShiftEndLog $ns ('findings archive failed: ' + $_.Exception.Message)
    }
    $repo = Get-NSLayoutPath $ns 'receipts-repo'
    if (Test-Path -LiteralPath $repo -PathType Container) {
        $auto = Get-NSRule $Workspace 'receiptsAutoCommit' ([string]$env:NIGHTSHIFT_RECEIPTS_AUTO_COMMIT)
        if ($auto -match '^(?i:true|1|yes)$') {
            try {
                $null = Invoke-NSGitCommand $ns @('add', '-A')
                $committed = Invoke-NSGitCommand $ns @(
                    '-c', 'user.name=nightshift',
                    '-c', 'user.email=nightshift@localhost',
                    '-c', 'commit.gpgsign=false',
                    'commit', '-q', '-m', $Summary
                )
                if ($committed.ExitCode -ne 0 -and $committed.Text -notmatch 'nothing to commit|nothing added') {
                    Write-NSShiftEndLog $ns ('receipts commit failed: ' + (($committed.Text -split "`r?`n")[0]))
                }
            }
            catch {
                Write-NSShiftEndLog $ns ('receipts commit failed: ' + $_.Exception.Message)
            }
        }
    }
    # An ended shift has nothing left to watch, so its watchman stops now, the way Stop stops it,
    # rather than at its next wake. A watchman that is itself ending the shift is left to its own
    # stand-down.
    $watchmanRecord = Read-NSWatchmanPidFile (Get-NSLayoutPath $ns 'watchman')
    if (-not [string]::IsNullOrEmpty([string]$watchmanRecord.Pid) -and [string]$watchmanRecord.Pid -ne [string]$PID) {
        if ((Stop-NSWatchman -NightshiftDir $ns) -eq 'unverified') {
            Write-NSShiftEndLog $ns 'clock-out left the watchman to its next wake: its process could not be verified'
        }
    }
    $notify = Get-NSRule $Workspace 'notifyCommand' ([string]$env:NIGHTSHIFT_NOTIFY_CMD)
    if (-not [string]::IsNullOrEmpty([string]$notify)) {
        $notified = Get-NSLayoutPath $ns 'notified'
        if (Test-NSReparsePoint $notified) {
            Remove-Item -LiteralPath $notified -Force -ErrorAction SilentlyContinue
        }
        $stream = $null
        $owned = $false
        try {
            $stream = [IO.File]::Open($notified, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
            $stream.Dispose()
            $stream = $null
            $owned = $true
        }
        catch {
            if ($null -ne $stream) { $stream.Dispose() }
        }
        if ($owned) {
            $oldSummary = $env:NIGHTSHIFT_SUMMARY
            try {
                $env:NIGHTSHIFT_SUMMARY = $Summary
                $null = & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -Command $notify 2>$null
                if ($LASTEXITCODE -ne 0) { Write-NSShiftEndLog $ns "whistle: notifyCommand exited $LASTEXITCODE" }
            }
            # A desktop notification is best effort; the shift carries on without it, and the log says why.
            catch { Write-NSShiftEndLog $ns ('whistle: notifyCommand failed: ' + $_.Exception.Message) }
            finally { $env:NIGHTSHIFT_SUMMARY = $oldSummary }
        }
    }
    $endedReal = (Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended)
    $armedGone = -not (Test-Path -LiteralPath $armed)
    return ($endedReal -and $armedGone)
}

# Cursor clock-out from the watchman. Does not spawn an agent. Released is true when the
# shift ended. Waiting is true when the session is still working. A refusal is already logged.
function Invoke-NSWatchmanDirectClockOut {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [ValidateSet('claude', 'codex', 'cursor')][string]$HostName = 'cursor',
        [int]$IntervalMinutes = 20
    )
    $result = [pscustomobject]@{ Released = $false; Waiting = $false; Reason = '' }
    $ns = Join-Path $Workspace '.nightshift'
    if ($HostName -ne 'cursor') {
        $result.Reason = 'clock-out refused: ownership ' + [char]0x2014 + ' this watchman is not the Cursor one'
        return $result
    }
    if (-not (Test-Path -LiteralPath $ns -PathType Container)) {
        $result.Reason = 'clock-out refused: missing .nightshift'
        return $result
    }
    $punch = Get-NSLayoutPath $ns 'punch-list'
    $stop = Get-NSLayoutPath $ns 'stop'
    $counts = Get-NSBoxCounts $punch
    $stopPresent = (Test-Path -LiteralPath $stop -PathType Leaf) -and -not (Test-NSReparsePoint $stop)
    $deadline = $false
    $deadlinePath = Get-NSLayoutPath $ns 'deadline'
    if ((Test-Path -LiteralPath $deadlinePath -PathType Leaf) -and -not (Test-NSReparsePoint $deadlinePath)) {
        try {
            $raw = ([IO.File]::ReadAllText($deadlinePath)).Trim()
            if ($raw -match '^[0-9]+$' -and (Get-NSUnixTime) -ge [long]$raw) { $deadline = $true }
        }
        # The deadline file cannot be read. The policy epoch is the fallback, as the gate uses it.
        catch {
            $deadline = $false
            try {
                $resolution = Get-NSPolicyResolution $Workspace
                $policyTarget = $resolution['deadlinePolicy']
                if ($null -ne $policyTarget -and (Get-NSUnixTime) -ge [long]$policyTarget) { $deadline = $true }
            }
            catch { $deadline = $false }
        }
    }
    $why = ''
    if ($stopPresent) { $why = 'stop' }
    elseif ($counts.Readable -and (Test-Path -LiteralPath $punch -PathType Leaf) -and $counts.Open -eq 0) { $why = 'ticked' }
    elseif ($deadline) { $why = 'deadline' }
    if ([string]::IsNullOrEmpty($why)) {
        $result.Reason = 'not due'
        return $result
    }
    $session = Read-NSSession $ns
    if ($null -ne $session -and -not [string]::IsNullOrEmpty([string]$session.HostName) -and $session.HostName -ne 'cursor') {
        $result.Reason = 'clock-out refused: ownership ' + [char]0x2014 + ' shift is owned by ' + $session.HostName
        Write-NSShiftEndLog $ns ('watchman: ' + $result.Reason)
        return $result
    }
    $live = $false
    if ($null -ne $session -and $session.ProcessId -match '^[1-9][0-9]*$' -and (Test-NSRecordedProcess $session.ProcessId $session.Start) -eq 'Alive') {
        $live = $true
    }
    if (Test-NSLeasePidLive $ns) { $live = $true }
    if (-not (Test-NSPulseStale $ns $IntervalMinutes) -or $live) {
        $result.Waiting = $true
        $result.Reason = 'watchman: clock-out waits ' + [char]0x2014 + ' session still working'
        return $result
    }
    if ($why -eq 'ticked') {
        $null = Invoke-NSPunchListNote $ns $punch
        foreach ($note in @(Invoke-NSEvidenceParkUnreadable $ns $Workspace $punch)) { Write-NSShiftEndLog $ns ('watchman: ' + $note) }
        $evidenceHold = ''
        try { $evidenceHold = [string](Get-NSEvidenceHold $Workspace $punch) } catch { $evidenceHold = '' }
        if (-not [string]::IsNullOrEmpty($evidenceHold)) {
            $result.Reason = 'clock-out refused: ' + $evidenceHold
            Write-NSShiftEndLog $ns ('watchman: ' + $result.Reason)
            return $result
        }
    }
    $mutex = Enter-NSMutex $ns '.lock.d'
    if ($null -eq $mutex) {
        $result.Reason = 'clock-out refused: site lock stayed busy'
        Write-NSShiftEndLog $ns ('watchman: ' + $result.Reason)
        return $result
    }
    try {
        $ticked = [int]$counts.Ticked
        $total = [int]$counts.Open + $ticked
        $summary = "shift done: $ticked/$total"
        $detail = 'every box ticked, session gone'
        if ($why -eq 'stop') {
            $reasonText = ''
            try { $reasonText = ([string](@([IO.File]::ReadAllLines($stop))[0])).Trim() } catch { $reasonText = '' }
            $suffix = ''
            if (-not [string]::IsNullOrEmpty($reasonText)) { $suffix = " ($reasonText)" }
            $summary = "shift ended${suffix}: $ticked/$total done"
            $detail = 'stop-work order, session gone'
        }
        elseif ($why -eq 'deadline') {
            [IO.File]::WriteAllText($stop, "deadline`n", $script:NSUtf8NoBom)
            Write-NSShiftEndLog $ns "quitting time - shift ended, $ticked/$total done, items left open"
            $summary = "quitting time: $ticked/$total done, items left open"
            $detail = 'deadline passed, session gone'
        }
        Write-NSShiftEndLog $ns "watchman: clocking out - $detail"
        $result.Released = [bool](Invoke-NSShiftEnd -Workspace $Workspace -Summary $summary)
        if (-not $result.Released) {
            $result.Reason = 'clock-out refused: the ended marker was not written'
            Write-NSShiftEndLog $ns ('watchman: ' + $result.Reason)
        }
    }
    finally {
        Exit-NSMutex $mutex
    }
    return $result
}

# Plans. A plan is a punch list waiting its turn: one file per plan under the layout's `plans`
# folder, named for the plan, with its own contract, gates and items. Start cuts one into the punch
# list. A layout without the folder has no plans; the drafting table holds them there.

# Get-NSPlanOpenCount <plan-file> - the open `- [ ]` boxes under its `## Items` heading.
# Mirrors ns_plan_open_count.
function Get-NSPlanOpenCount {
    param([Parameter(Mandatory = $true)][string]$Path)
    $n = 0
    $items = $false
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line -cmatch '^## Items[ \t]*$') { $items = $true; continue }
        if ($line.StartsWith('## ')) { $items = $false }
        if ($items -and $line.StartsWith('- [ ]')) { $n++ }
    }
    return $n
}

# Get-NSPlanList <nightshift-dir> - one `<key>`t<name>`t<open items>` line per plan, in key order.
# The name is the one on the plan's title line, or its key when the title carries none.
# Mirrors ns_plan_list.
function Get-NSPlanList {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $out = New-Object Collections.Generic.List[string]
    if (-not (Test-NSLayoutKey $NightshiftDir 'plans')) { return , $out.ToArray() }
    $dir = Get-NSLayoutPath $NightshiftDir 'plans'
    if (-not (Test-Path -LiteralPath $dir -PathType Container) -or (Test-NSReparsePoint $dir)) { return , $out.ToArray() }
    $files = @(Get-ChildItem -LiteralPath $dir -File -Filter '*.md' -Force -ErrorAction SilentlyContinue |
        Where-Object { -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -and -not $_.Name.StartsWith('.') } |
        Sort-Object -Property Name -CaseSensitive)
    foreach ($f in $files) {
        $key = $f.Name.Substring(0, $f.Name.Length - 3)
        $name = Get-NSShiftName $f.FullName
        if ($name.Length -eq 0) { $name = $key }
        $out.Add($key + "`t" + $name + "`t" + (Get-NSPlanOpenCount $f.FullName))
    }
    return , $out.ToArray()
}

# ---------------------------------------------------------------- who did what to a plan
#
# Each plan keeps a record beside it, staging/records/<key>.md: one line per action, appended and
# never rewritten. A plan that leaves staging when a run starts takes its record with it into the
# run, as runs/<run>/plan-record.md. Mirrors the plan record functions in lib/plan-room.sh.

$script:NSPlanActions = @('proposed', 'approved', 'started', 'reviewed')

# Get-NSPlanRevision <plan-file> - <contract>.<gates>.<items>, the first twelve hex digits of each
# part's digest. Mirrors ns_plan_revision.
function Get-NSPlanRevision {
    param([Parameter(Mandatory = $true)][string]$PlanFile)
    $c = Get-NSPunchContractDigest $PlanFile
    $g = Get-NSPunchDigest (Get-NSPunchGates $PlanFile)
    $i = Get-NSPunchItemsDigest $PlanFile
    return ($c.Substring(0, 12) + '.' + $g.Substring(0, 12) + '.' + $i.Substring(0, 12))
}

# Get-NSPlanRecordFile <nightshift-dir> <key> - where a plan's record lives, '' in a layout that
# keeps none. Mirrors ns_plan_record_file.
function Get-NSPlanRecordFile {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Key)
    if (-not (Test-NSLayoutKey $NightshiftDir 'plan-records')) { return '' }
    return (Join-Path (Get-NSLayoutPath $NightshiftDir 'plan-records') ($Key + '.md'))
}

# Get-NSPlanRecordLines <record-file> - each action line as an object: Action, Name, Revision, Line.
# A line written without a name reads as unknown. Mirrors ns_plan_record_lines.
function Get-NSPlanRecordLines {
    param([AllowEmptyString()][string]$RecordFile)
    $out = New-Object Collections.Generic.List[object]
    if ($RecordFile.Length -eq 0 -or -not [IO.File]::Exists($RecordFile) -or (Test-NSReparsePoint $RecordFile)) { return , $out.ToArray() }
    $separator = ' ' + [char]0x00B7 + ' '
    foreach ($raw in [IO.File]::ReadAllLines($RecordFile)) {
        $line = $raw.TrimEnd("`r")
        if (-not $line.StartsWith('- ', [StringComparison]::Ordinal)) { continue }
        $fields = $line.Substring(2).Split(@($separator), [StringSplitOptions]::None)
        if ($script:NSPlanActions -cnotcontains $fields[0]) { continue }
        $name = 'unknown'; $revision = ''
        if ($fields.Count -ge 4 -and -not $fields[1].StartsWith('revision ', [StringComparison]::Ordinal) -and
            -not $fields[2].StartsWith('revision ', [StringComparison]::Ordinal)) { $name = $fields[1] }
        for ($i = 1; $i -lt $fields.Count; $i++) {
            if ($fields[$i].StartsWith('revision ', [StringComparison]::Ordinal)) { $revision = $fields[$i].Substring(9) }
        }
        $out.Add([pscustomobject]@{ Action = $fields[0]; Name = $name; Revision = $revision; Line = $line })
    }
    return , $out.ToArray()
}

# Add-NSPlanRecord <workspace> <key> <action> <name> [extras] - append one attributed line to the
# plan's record, creating it under its heading. Mirrors ns_plan_record_add.
function Add-NSPlanRecord {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Key,
        [Parameter(Mandatory = $true)][string]$Action,
        [Parameter(Mandatory = $true)][string]$Name,
        [string[]]$Extra = @()
    )
    $ns = Join-Path $Workspace '.nightshift'
    $plan = Join-Path (Get-NSLayoutPath $ns 'plans') ($Key + '.md')
    Add-NSPlanRecordLine -Record (Get-NSPlanRecordFile $ns $Key) -PlanFile $plan -Action $Action -Name $Name -Extra $Extra
}

# Add-NSPlanRecordLine <record> <plan-file> <action> <name> [extras] - append one attributed line to
# <record>, at <plan-file>'s revision, creating the record under the plan's heading. Mirrors
# ns_plan_record_append.
function Add-NSPlanRecordLine {
    param(
        [Parameter(Mandatory = $true)][string]$Record,
        [Parameter(Mandatory = $true)][string]$PlanFile,
        [Parameter(Mandatory = $true)][string]$Action,
        [Parameter(Mandatory = $true)][string]$Name,
        [string[]]$Extra = @()
    )
    $dot = ' ' + [char]0x00B7 + ' '
    $line = '- ' + $Action + $dot + $Name + $dot + (Get-NSLocalNow) + $dot + 'revision ' + (Get-NSPlanRevision $PlanFile)
    foreach ($field in $Extra) { $line += $dot + $field }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Record) -Force
    $utf8 = New-Object Text.UTF8Encoding($false)
    if (-not [IO.File]::Exists($Record)) {
        [IO.File]::WriteAllText($Record, ('# Record ' + [char]0x2014 + ' ' + (Get-NSShiftName $PlanFile) + "`n`n"), $utf8)
    }
    [IO.File]::AppendAllText($Record, $line + "`n", $utf8)
}

# Move-NSPlanRecordToRun <nightshift-dir> <key> - move the plan's record out of staging into the run
# NIGHTSHIFT_RUN names, as that run's plan record, and return where it now lives. A run that already
# holds a record keeps it and gains the staged record's action lines. With no staged record the run's
# path is returned and nothing moves. Throws when the layout keeps no run record or the move failed;
# the staged record is then left where it was. Mirrors ns_plan_record_take.
function Move-NSPlanRecordToRun {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Key)
    if (-not (Test-NSLayoutKey $NightshiftDir 'run-plan-record')) { throw 'this layout keeps no run plan record' }
    $run = Get-NSLayoutPath $NightshiftDir 'run-plan-record'
    $staged = Get-NSPlanRecordFile $NightshiftDir $Key
    if ($staged.Length -eq 0) { throw 'this layout keeps no plan records' }
    if ([IO.File]::Exists($staged) -and -not (Test-NSReparsePoint $staged)) {
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $run) -Force
        if (Test-Path -LiteralPath $run) {
            if (-not [IO.File]::Exists($run) -or (Test-NSReparsePoint $run)) { throw "$run is not a plan record" }
            $lines = @([IO.File]::ReadAllLines($staged) | Where-Object { $_.StartsWith('- ', [StringComparison]::Ordinal) })
            $text = [IO.File]::ReadAllText($run)
            if ($lines.Count -gt 0) { $text += (($lines | ForEach-Object { $_.TrimEnd("`r") }) -join "`n") + "`n" }
            [IO.File]::WriteAllText($run + '.tmp', $text, (New-Object Text.UTF8Encoding($false)))
            Move-Item -LiteralPath ($run + '.tmp') -Destination $run -Force
            Remove-Item -LiteralPath $staged -Force
        }
        else {
            [IO.File]::Move($staged, $run)
        }
    }
    return $run
}

# Get-NSPlanRecordRun <record-file> - the run named on the record's last `started` line; '' when no
# run was started from it. Mirrors ns_plan_record_run.
function Get-NSPlanRecordRun {
    param([AllowEmptyString()][string]$RecordFile)
    $run = ''
    foreach ($entry in (Get-NSPlanRecordLines $RecordFile)) {
        if ($entry.Action -cne 'started') { continue }
        foreach ($field in $entry.Line.Substring(2).Split(@(' ' + [char]0x00B7 + ' '), [StringSplitOptions]::None)) {
            if ($field.StartsWith('run ', [StringComparison]::Ordinal)) { $run = $field.Substring(4) }
        }
    }
    return $run
}
