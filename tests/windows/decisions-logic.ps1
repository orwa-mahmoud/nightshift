# Each parked decision is one file on both the copy from a parking lot and a bullet parked on its own.
# Run: pwsh -File tests/windows/decisions-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$module = Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1'
Import-Module $module -Force -DisableNameChecking
Remove-Item Env:\NIGHTSHIFT_RUN -ErrorAction SilentlyContinue

$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-decisions-' + [guid]::NewGuid().ToString('N'))
$script:Jobs = @()
$sep = ' ' + [string][char]0x00B7 + ' '

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function New-DecisionWorkspace {
    param([string]$Name)
    $project = Join-Path $root $Name
    $ns = Join-Path $project '.nightshift'
    $run = Join-Path (Join-Path $ns 'runs') 'export-csv'
    $inbox = Join-Path $run 'inbox'
    $runtime = Join-Path $run 'run'
    $null = New-Item -ItemType Directory -Path $inbox -Force
    $null = New-Item -ItemType Directory -Path $runtime -Force
    [IO.File]::WriteAllText((Join-Path $ns 'state-version'), "3`n", $utf8)
    return $ns
}

function Get-DecisionTitle {
    param([string]$Path)
    $body = [string](Get-NSRecordHeaderBody $Path)
    $nl = $body.IndexOf("`n")
    $line = $(if ($nl -lt 0) { $body } else { $body.Substring(0, $nl) })
    $line = $line.TrimEnd([char]13)
    if ($line.StartsWith('# ', [StringComparison]::Ordinal)) { return $line.Substring(2) }
    return ''
}

function Find-Titled {
    param([string]$Dir, [string]$Title)
    if (-not (Test-Path -LiteralPath $Dir -PathType Container)) { return '' }
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File)) {
        if ((Get-DecisionTitle $file.FullName) -ceq $Title) { return $file.FullName }
    }
    return ''
}

function Get-DecisionStamp {
    param([string]$Dir)
    $parts = New-Object Collections.Generic.List[string]
    foreach ($file in @(Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File | Sort-Object Name)) {
        $parts.Add($file.Name + '=' + (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash)
    }
    return ([string]::Join("`n", $parts.ToArray()))
}

try {
    $null = New-Item -ItemType Directory -Path $root -Force
    $ns = New-DecisionWorkspace 'import'
    $lot = Get-NSLayoutPath $ns 'parking-lot'
    $dir = Get-NSLayoutPath $ns 'parked'
    $openTitle = 'Keep the old export format'
    $wrappedTitle = 'Ship the parser behind a flag because the CLI cannot complete anywhere but a strict shell today'
    $rejectedTitle = 'Drop the legacy header'
    $ignoredTitle = 'Skip the rename'
    $fixedTitle = 'The retry loop'
    $tradeTitle = 'Take the slower path'
    $lines = @(
        ('- Leave this above the rule' + $sep + 'default skip it' + $sep + 'the early one stays put'),
        '',
        'A note above the rule stays on the page.',
        '',
        '---',
        '',
        ('- ' + $openTitle + $sep + 'default CSV' + $sep + 'existing files still open'),
        '  Default: CSV, because existing files still open',
        '  Rollback: revert the export commit',
        '- Ship the parser behind a flag because the CLI cannot',
        ('  complete anywhere but a strict shell today' + $sep + 'default flag off' + $sep + 'answered by ada: ship it dark'),
        '  Default: flag off until the other path lands',
        '  Rollback: delete the flag',
        ('- ' + $rejectedTitle + $sep + 'default keep' + $sep + 'rejected-because: callers still send it'),
        '  Default: keep the header',
        '  Rollback: remove the header in one commit',
        ('- ' + $ignoredTitle + $sep + 'default leave the name' + $sep + 'ignored the docs already moved'),
        ('- ' + $fixedTitle + $sep + 'default leave it' + $sep + 'fixed in ab12cd'),
        ('- ' + $tradeTitle + $sep + 'default the slow path' + $sep + 'accepted-tradeoff: the fast one drops rows'),
        '',
        'Needs a human for the brand colour, written as a paragraph.'
    )
    $lotText = ([string]::Join("`n", $lines)) + "`n"
    [IO.File]::WriteAllText($lot, $lotText, $utf8)

    Update-NSDecisionPage $ns
    $lotText = [IO.File]::ReadAllText($lot, $utf8)
    $dirSlash = $dir.Replace('\', '/')
    Expect-True ($dirSlash.EndsWith('/runs/export-csv/inbox/decisions')) "decisions folder $dirSlash"

    $files = @(Get-ChildItem -LiteralPath $dir -Filter '*.md' -File)
    Expect-True ($files.Count -eq 6) "one file each ($($files.Count))"
    $seen = @{}
    foreach ($file in $files) {
        $path = $file.FullName
        $text = [IO.File]::ReadAllText($path, $utf8)
        Expect-True ((Get-NSRecordHeaderField $path 'kind') -ceq 'decision') "kind $($file.Name)"
        Expect-True ((Get-NSRecordHeaderField $path 'run') -ceq 'export-csv') "run $($file.Name)"
        Expect-True ((Get-NSRecordHeaderField $path 'item') -ceq '') "item $($file.Name)"
        Expect-True ((Get-NSRecordHeaderField $path 'id') -ceq '') "header id $($file.Name)"
        Expect-True (-not (Select-String -LiteralPath $path -Pattern '^id:' -Quiet)) "no id row $($file.Name)"
        $fileStatus = Get-NSRecordHeaderField $path 'status'
        if ($fileStatus -ceq 'open') {
            Expect-True ((Get-NSRecordHeaderField $path 'answered') -ceq '') "open answered $($file.Name)"
            Expect-True (-not (Select-String -LiteralPath $path -Pattern '^answered:' -Quiet)) "no answered row $($file.Name)"
            Expect-True (-not (Select-String -LiteralPath $path -Pattern '^by:' -Quiet)) "no by row $($file.Name)"
        }
        else {
            Expect-True ((Get-NSRecordHeaderField $path 'answered').Length -gt 0) "answered $($file.Name)"
        }
        Expect-True ((Get-NSRecordHeaderField $path 'created').Length -gt 0) "created $($file.Name)"
        $id = Get-NSDecisionFileId $path
        Expect-True ($id -cmatch '^[a-z][a-z0-9]{3}$') "id $id"
        Expect-True (-not $seen.ContainsKey($id)) "id $id is repeated"
        $seen[$id] = $true
        Expect-True ($file.Name.EndsWith('-' + $id + '.md', [StringComparison]::Ordinal)) "name $($file.Name)"
        Expect-True (-not $text.Contains('brand colour')) 'a paragraph is not a decision'
        Expect-True (-not $text.Contains('stays on the page')) 'a note above the rule is not a decision'
        Expect-True (-not $text.Contains('the early one stays put')) 'a bullet above the rule is not a decision'
    }

    $open = Find-Titled $dir $openTitle
    Expect-True ($open.Length -gt 0) 'open title'
    if ($open.Length -gt 0) {
        $openText = [IO.File]::ReadAllText($open, $utf8)
        $openId = Get-NSDecisionFileId $open
        Expect-True (([IO.Path]::GetFileName($open)) -ceq ('keep-the-old-export-format-' + $openId + '.md')) 'open file name'
        Expect-True ((Get-NSRecordHeaderField $open 'status') -ceq 'open') 'open stays open'
        Expect-True ((Get-NSRecordHeaderField $open 'by') -ceq '') 'open has no name'
        Expect-True ($openText.Contains('default CSV')) 'open rest stays'
        Expect-True ($openText.Contains('existing files still open')) 'open prose stays'
        Expect-True ($openText.Contains("`n  Default: CSV, because existing files still open`n")) 'open default stays'
        Expect-True ($openText.Contains("`n  Rollback: revert the export commit`n")) 'open rollback stays'
    }

    $wrapped = Find-Titled $dir $wrappedTitle
    Expect-True ($wrapped.Length -gt 0) 'wrapped title'
    if ($wrapped.Length -gt 0) {
        $wrappedText = [IO.File]::ReadAllText($wrapped, $utf8)
        Expect-True ((Get-NSRecordHeaderField $wrapped 'status') -ceq 'approved') 'answered is approved'
        Expect-True ((Get-NSRecordHeaderField $wrapped 'by') -ceq 'ada') 'answered names ada'
        Expect-True ($wrappedText.Contains('ship it dark')) 'the answer stays'
        Expect-True ($wrappedText.Contains('default flag off')) 'the wrapped rest stays'
        Expect-True ($wrappedText.Contains("`n  Default: flag off until the other path lands`n")) 'wrapped default stays'
        Expect-True ($wrappedText.Contains("`n  Rollback: delete the flag`n")) 'wrapped rollback stays'
    }

    $rejected = Find-Titled $dir $rejectedTitle
    Expect-True ($rejected.Length -gt 0) 'rejected title'
    if ($rejected.Length -gt 0) {
        $rejectedText = [IO.File]::ReadAllText($rejected, $utf8)
        Expect-True ((Get-NSRecordHeaderField $rejected 'status') -ceq 'rejected') 'rejected-because is rejected'
        Expect-True ((Get-NSRecordHeaderField $rejected 'by') -ceq '') 'rejected has no name'
        Expect-True ($rejectedText.Contains('callers still send it')) 'the rejection stays'
        Expect-True ($rejectedText.Contains("`n  Default: keep the header`n")) 'rejected default stays'
        Expect-True ($rejectedText.Contains("`n  Rollback: remove the header in one commit`n")) 'rejected rollback stays'
    }

    $ignored = Find-Titled $dir $ignoredTitle
    Expect-True ($ignored.Length -gt 0) 'ignored title'
    if ($ignored.Length -gt 0) {
        Expect-True ((Get-NSRecordHeaderField $ignored 'status') -ceq 'ignored') 'ignored stays ignored'
        Expect-True (([IO.File]::ReadAllText($ignored, $utf8)).Contains('the docs already moved')) 'the ignored note stays'
    }

    $fixed = Find-Titled $dir $fixedTitle
    Expect-True ($fixed.Length -gt 0) 'fixed title'
    if ($fixed.Length -gt 0) {
        Expect-True ((Get-NSRecordHeaderField $fixed 'status') -ceq 'approved') 'fixed is approved'
        Expect-True (([IO.File]::ReadAllText($fixed, $utf8)).Contains('ab12cd')) 'the fix note stays'
    }

    $trade = Find-Titled $dir $tradeTitle
    Expect-True ($trade.Length -gt 0) 'tradeoff title'
    if ($trade.Length -gt 0) {
        Expect-True ((Get-NSRecordHeaderField $trade 'status') -ceq 'approved') 'an accepted tradeoff is approved'
        Expect-True (([IO.File]::ReadAllText($trade, $utf8)).Contains('drops rows')) 'the tradeoff stays'
    }

    $stamp = Get-DecisionStamp $dir
    Update-NSDecisionPage $ns
    Expect-True (([IO.File]::ReadAllText($lot, $utf8)) -ceq $lotText) 'a second import leaves the parking lot'
    Expect-True ((Get-DecisionStamp $dir) -ceq $stamp) 'a second import changes nothing'
    Expect-True ((@(Get-ChildItem -LiteralPath $dir -Filter '*.md' -File)).Count -eq 6) 'a second import adds no file'

    $parkNs = New-DecisionWorkspace 'park'
    $parkDir = Get-NSLayoutPath $parkNs 'parked'
    $keepBullet = '- Keep the flag name' + $sep + 'default keep it'
    $dropBullet = '- Drop the flag name' + $sep + 'default drop it'
    foreach ($bullet in @($keepBullet, $dropBullet)) {
        $script:Jobs += Start-Job -ScriptBlock {
            param($ModulePath, $NightshiftDir, $Bullet)
            $ErrorActionPreference = 'Stop'
            Remove-Item Env:\NIGHTSHIFT_RUN -ErrorAction SilentlyContinue
            Import-Module $ModulePath -Force -DisableNameChecking
            Add-NSDecision $NightshiftDir $Bullet
        } -ArgumentList $module, $parkNs, $bullet
    }
    $null = Wait-Job -Job $script:Jobs
    foreach ($job in @($script:Jobs)) {
        $jobErr = Receive-Job -Job $job -ErrorAction SilentlyContinue -ErrorVariable receiveErr
        Expect-True ($job.State -eq 'Completed') ("park job " + $job.State + ' ' + [string]$receiveErr)
    }

    $keep = Find-Titled $parkDir 'Keep the flag name'
    $drop = Find-Titled $parkDir 'Drop the flag name'
    Expect-True ($keep.Length -gt 0 -and $drop.Length -gt 0 -and $keep -cne $drop) 'two decisions parked at the same moment'
    if ($keep.Length -gt 0 -and $drop.Length -gt 0) {
        Expect-True ((Get-NSRecordHeaderField $keep 'status') -ceq 'open') 'kept flag stays open'
        Expect-True ((Get-NSRecordHeaderField $drop 'status') -ceq 'open') 'dropped flag stays open'
        Expect-True (([IO.File]::ReadAllText($keep, $utf8)).Contains('default keep it')) 'kept flag prose stays'
        Expect-True (([IO.File]::ReadAllText($drop, $utf8)).Contains('default drop it')) 'dropped flag prose stays'
        $keepId = Get-NSDecisionFileId $keep
        $dropId = Get-NSDecisionFileId $drop
        Expect-True ($keepId -cne $dropId) 'the two decisions have different ids'
        Expect-True (([IO.Path]::GetFileName($keep)) -ceq ('keep-the-flag-name-' + $keepId + '.md')) 'kept flag file name'
        Expect-True (([IO.Path]::GetFileName($drop)) -ceq ('drop-the-flag-name-' + $dropId + '.md')) 'dropped flag file name'
        $keepHash = (Get-FileHash -LiteralPath $keep -Algorithm SHA256).Hash
        Add-NSDecision $parkNs $keepBullet
        $parkFiles = @(Get-ChildItem -LiteralPath $parkDir -Filter '*.md' -File)
        Expect-True ($parkFiles.Count -eq 2) "an open decision is not written again ($($parkFiles.Count))"
        Expect-True ((Get-FileHash -LiteralPath $keep -Algorithm SHA256).Hash -ceq $keepHash) 'the open file is left as it is'
    }

    $plainNs = Join-Path (Join-Path $root 'plain') '.nightshift'
    $null = New-Item -ItemType Directory -Path $plainNs -Force
    $plainLot = Get-NSLayoutPath $plainNs 'parking-lot'
    Expect-True ((Get-NSParkingEntries $plainNs) -ceq $plainLot) 'a workspace with no decisions folder reads the parking lot'

    $readNs = New-DecisionWorkspace 'readers'
    $readProject = Split-Path -Parent $readNs
    $armed = Get-NSLayoutPath $readNs 'armed'
    $armedDir = Split-Path -Parent $armed
    if (-not (Test-Path -LiteralPath $armedDir -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $armedDir -Force
    }
    [IO.File]::WriteAllText($armed, '', $utf8)
    $openBullet = '- Keep the export' + $sep + 'default CSV' + $sep + 'waiting for owner'
    $answeredBullet = '- Drop the header' + $sep + 'waiting for owner' + $sep + 'answered by ada: no'
    Add-NSDecision $readNs $openBullet
    Add-NSDecision $readNs $answeredBullet
    $cache = Get-NSParkingEntries $readNs
    Expect-True ($cache.EndsWith([IO.Path]::DirectorySeparatorChar + '.parking-entries') -or $cache.EndsWith('/.parking-entries')) 'readers use the decision bullet file'
    $cacheText = [IO.File]::ReadAllText($cache, $utf8)
    Expect-True ($cacheText.Contains('Keep the export')) 'the bullet file lists the open decision'
    Expect-True ($cacheText.Contains('Drop the header')) 'the bullet file lists the answered decision'

    $oldOut = $null
    try {
        $writer = New-Object IO.StringWriter
        $oldOut = [Console]::Out
        [Console]::SetOut($writer)
        Write-NSStatusReport $readProject | Out-Null
        [Console]::SetOut($oldOut)
        $oldOut = $null
        $statusText = $writer.ToString()
        Expect-True ($statusText.Contains('Keep the export')) 'status lists the open decision'
        Expect-True ($statusText.Contains('parked 1')) 'status counts the open decision'
        Expect-True (-not $statusText.Contains('Drop the header')) 'status leaves out the answered decision'

        $morning = [string](Get-NSMorningReceipt -Workspace $readProject -View owner)
        Expect-True ($morning.Contains('Keep the export')) 'the morning page lists the open decision'
        Expect-True (-not $morning.Contains('Drop the header')) 'the morning page leaves out the answered decision'

        $review = [string]::Join("`n", (Get-NSPlanReview $readNs))
        Expect-True ($review.Contains('review parked')) 'the plan room names a parked decision'
        Expect-True ($review.Contains('Keep the export')) 'the plan room lists the open decision'
        Expect-True (-not $review.Contains('Drop the header')) 'the plan room leaves out the answered decision'

        $env:NIGHTSHIFT_ASK_OWNER = '1'
        $env:NIGHTSHIFT_ASK_OWNER_WAIT = '1'
        $null = Get-NSAskOwnerNotice $readNs $readProject
        $seen = Get-NSLayoutPath $readNs 'ask-owner-seen'
        Expect-True (Test-Path -LiteralPath $seen -PathType Leaf) 'the phone questions start a wait'
        if (Test-Path -LiteralPath $seen -PathType Leaf) {
            $aged = New-Object Collections.Generic.List[string]
            foreach ($line in @([IO.File]::ReadAllLines($seen))) {
                $tab = $line.IndexOf("`t")
                if ($tab -lt 1) { continue }
                $epoch = [int64]$line.Substring(0, $tab) - 120
                $aged.Add($epoch.ToString() + $line.Substring($tab))
            }
            [IO.File]::WriteAllLines($seen, $aged.ToArray(), $utf8)
        }
        $notice = [string](Get-NSAskOwnerNotice $readNs $readProject)
        Expect-True ($notice.Contains('Keep the export')) 'the phone questions list the open decision'
        Expect-True (-not $notice.Contains('Drop the header')) 'the phone questions leave out the answered decision'
    }
    finally {
        if ($null -ne $oldOut) { [Console]::SetOut($oldOut) }
        Remove-Item Env:\NIGHTSHIFT_ASK_OWNER -ErrorAction SilentlyContinue
        Remove-Item Env:\NIGHTSHIFT_ASK_OWNER_WAIT -ErrorAction SilentlyContinue
    }

    $named = New-DecisionWorkspace 'named'
    $namedRun = Split-Path -Parent (Split-Path -Parent (Get-NSLayoutPath $named 'parked'))
    $namedPunch = Join-Path $namedRun 'punch-list.md'
    $dash = ' ' + [string][char]0x2014 + ' '
    $item = 'Item 11' + $dash + 'Set default hosts, models and fallbacks'
    [IO.File]::WriteAllText($namedPunch, "# Punch list`n`n## Items`n`n- [ ] **11. Set default hosts, models and fallbacks** <!-- id: zfds -->`n", $utf8)
    $armed = Join-Path $namedRun 'run/.shift-armed'
    if (-not (Test-Path -LiteralPath (Split-Path -Parent $armed))) {
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $armed) -Force
    }
    [IO.File]::WriteAllText($armed, '', $utf8)
    Add-NSDecision $named '- Keep the flag name'
    $namedDir = Get-NSLayoutPath $named 'parked'
    $namedOpen = Find-Titled $namedDir 'Keep the flag name'
    Expect-True ($namedOpen.Length -gt 0) 'the named decision is written'
    if ($namedOpen.Length -gt 0) {
        $namedText = [IO.File]::ReadAllText($namedOpen, $utf8)
        Expect-True ((Get-NSRecordHeaderField $namedOpen 'item') -ceq $item) 'the item is its number and title'
        Expect-True ((Get-NSRecordHeaderField $namedOpen 'id') -ceq '') 'the id stays out of the header'
        Expect-True (-not $namedText.Contains("`nid:")) 'the header has no id row'
        Expect-True (-not $namedText.Contains("`nby:")) 'an open decision has no by row'
        Expect-True (-not $namedText.Contains("`nanswered:")) 'an open decision has no answered row'
        Expect-True (([IO.Path]::GetFileName($namedOpen)) -ceq ('keep-the-flag-name-' + (Get-NSDecisionFileId $namedOpen) + '.md')) 'the id stays in the file name'
    }
    Add-NSDecision $named ('- Rename the column' + $sep + 'answered by ada: yes')
    $namedYes = Find-Titled $namedDir 'Rename the column'
    Expect-True ($namedYes.Length -gt 0 -and (Get-NSRecordHeaderField $namedYes 'by') -ceq 'ada' -and (Get-NSRecordHeaderField $namedYes 'answered').Length -gt 0) 'an answer writes by and answered'
    Add-NSDecision $named ('- Drop the column' + $sep + 'rejected-because: callers still send it')
    $namedNo = Find-Titled $namedDir 'Drop the column'
    if ($namedNo.Length -gt 0) {
        Expect-True ((Get-NSRecordHeaderField $namedNo 'status') -ceq 'rejected') 'a rejection is rejected'
        Expect-True ((Get-NSRecordHeaderField $namedNo 'by') -ceq '') 'a rejection names nobody'
        Expect-True (-not ([IO.File]::ReadAllText($namedNo, $utf8)).Contains("`nby:")) 'a rejection has no by row'
        Expect-True ((Get-NSRecordHeaderField $namedNo 'answered').Length -gt 0) 'a rejection is dated'
    }
    Add-NSDecision $named '- [notice] 2026-12-06 04:00 - the shift session died and the watchman revived it.'
    Add-NSDecision $named '- [notice] 2026-12-06 05:00 - the shift stopped at a usage limit.'
    Add-NSDecision $named '- [notice] 2026-12-06 06:00 - the shift ran without Nightshift hooks.'
    $revived = Find-Titled $namedDir '[notice] 2026-12-06 04:00 - the shift session died and the watchman revived it.'
    $limited = Find-Titled $namedDir '[notice] 2026-12-06 05:00 - the shift stopped at a usage limit.'
    $hooks = Find-Titled $namedDir '[notice] 2026-12-06 06:00 - the shift ran without Nightshift hooks.'
    Expect-True ($revived.Length -gt 0 -and $limited.Length -gt 0 -and $hooks.Length -gt 0) 'the three notes are written'
    if ($revived.Length -gt 0) {
        $revivedText = [IO.File]::ReadAllText($revived, $utf8)
        Expect-True ((Get-NSRecordHeaderField $revived 'kind') -ceq 'notice') 'a revival is a notice'
        Expect-True ((Get-NSRecordHeaderField $revived 'during') -ceq $item) 'a notice names the item as during'
        Expect-True (-not $revivedText.Contains("`nstatus:") -and -not $revivedText.Contains("`nby:") -and -not $revivedText.Contains("`nanswered:") -and -not $revivedText.Contains("`nid:")) 'a notice has no decision rows'
    }
    if ($limited.Length -gt 0) {
        Expect-True ((Get-NSRecordHeaderField $limited 'kind') -ceq 'notice') 'a usage-limit stop is a notice'
    }
    if ($hooks.Length -gt 0) {
        Expect-True ((Get-NSRecordHeaderField $hooks 'kind') -ceq 'decision') 'a hooks note stays a decision'
        Expect-True ((Get-NSRecordHeaderField $hooks 'status') -ceq 'open') 'a hooks note stays open'
    }
    $namedLot = Get-NSLayoutPath $named 'parking-lot'
    $namedPage = [IO.File]::ReadAllText($namedLot, $utf8)
    Expect-True ($namedPage.Contains('## Information') -and $namedPage.Contains('| Notice | During | Date |') -and $namedPage.Contains('the watchman revived it.') -and $namedPage.Contains('usage limit.')) 'the parking lot lists notices apart from decisions'
    $namedProject = Split-Path -Parent $named
    $writer = New-Object IO.StringWriter
    $oldOut = [Console]::Out
    try {
        [Console]::SetOut($writer)
        Write-NSStatusReport $namedProject | Out-Null
    }
    finally { [Console]::SetOut($oldOut) }
    $namedStatus = $writer.ToString()
    $parkedLines = @($namedStatus -split "`n" | Where-Object { $_.StartsWith('parked entry ', [StringComparison]::Ordinal) })
    $parkedText = [string]::Join("`n", $parkedLines)
    Expect-True ($namedStatus.Contains('parked 2')) 'status counts the open decisions'
    Expect-True ($parkedText.Contains('Keep the flag name')) 'status lists the open decision'
    Expect-True (-not $parkedText.Contains('revived it') -and -not $parkedText.Contains('usage limit')) 'status does not wait on a notice'

    $shared = New-DecisionWorkspace 'shared-title'
    $sharedLot = Get-NSLayoutPath $shared 'parking-lot'
    $sharedDir = Get-NSLayoutPath $shared 'parked'
    $sharedLines = @(
        '---', '',
        ('- 2026-11-01' + $sep + 'item 5 (permissions)' + $sep + 'waiting for owner'),
        ('- 2026-11-01' + $sep + 'item 6 (API requests)' + $sep + 'waiting for owner'),
        ('- 2026-11-01' + $sep + 'item 5 (permissions)' + $sep + 'waiting for owner')
    )
    [IO.File]::WriteAllText($sharedLot, ([string]::Join("`n", $sharedLines) + "`n"), $utf8)
    Update-NSDecisionPages $shared
    $sharedFiles = @(Get-ChildItem -LiteralPath $sharedDir -Filter '*.md' -File)
    Expect-True ($sharedFiles.Count -eq 2) ('open bullets that share a title are each a decision, a repeat is not: ' + $sharedFiles.Count)
    $sharedText = [string]::Join("`n", @($sharedFiles | ForEach-Object { [IO.File]::ReadAllText($_.FullName, $utf8) }))
    Expect-True ($sharedText.Contains('item 6 (API requests)')) 'the second bullet with a shared title is kept as its own decision'
    [IO.File]::AppendAllText($sharedLot, ('- 2026-11-01' + $sep + 'answered by ada: ship it' + "`n"), $utf8)
    Update-NSDecisionPages $shared 3>$null
    $sharedPage = [IO.File]::ReadAllText($sharedLot, $utf8)
    Expect-True ($sharedPage.Contains('answered by ada: ship it')) 'an answer to a title two open decisions share stays in the parking lot'
    foreach ($file in @(Get-ChildItem -LiteralPath $sharedDir -Filter '*.md' -File)) {
        Expect-True ((Get-NSRecordHeaderField $file.FullName 'status') -ceq 'open') ('an unplaced answer settles no decision: ' + $file.Name)
    }
}
catch {
    $failures.Add([string]$_)
    Write-Host "FAIL: $_"
}
finally {
    foreach ($job in @($script:Jobs)) {
        if ($null -ne $job) { Remove-Job -Job $job -Force -ErrorAction SilentlyContinue }
    }
    if (Test-Path -LiteralPath $root) {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($failures.Count -gt 0) {
    Write-Host "decisions-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'decisions logic passed'
exit 0
