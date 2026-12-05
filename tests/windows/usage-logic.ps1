# Portable PowerShell coverage for Windows usage accounting.
# Run on macOS or Windows: pwsh -File tests/windows/usage-logic.ps1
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

function New-Workspace {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$Punch)
    $null = New-Item -ItemType Directory -Path (Join-Path $Path '.nightshift') -Force
    [IO.File]::WriteAllText((Join-Path $Path '.nightshift/punch-list.md'), $Punch,
        (New-Object Text.UTF8Encoding($false)))
    [IO.File]::WriteAllText((Join-Path $Path '.nightshift/.shift-armed'), '')
    return (Join-Path $Path '.nightshift')
}

$fixtures = Join-Path $repository 'tests/fixtures/usage'
$root = Join-Path ([IO.Path]::GetTempPath()) ("ns-usage-logic-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
try {
    $punchText = "# Punch list`n`n## Items`n`n- [x] **A1 - first.**`n- [x] **A2 - second.**`n- [ ] **A3 - open.**`n"

    # A reading is folded into a segment, and the total is what the segment holds.
    $w = Join-Path $root 'record'
    $ns = New-Workspace $w $punchText
    $transcript = Join-Path $w 't.jsonl'
    Copy-Item -LiteralPath (Join-Path $fixtures 'claude-multiline.jsonl') -Destination $transcript
    $reading = Read-NSUsageClaude $transcript 0 ''
    Expect-True (-not [string]::IsNullOrEmpty($reading)) 'the reader returns a reading'
    $f = $reading.Split("`t")
    Expect-True (Write-NSUsageRecord $ns 'claude' $f[2] 'transcript-incremental' $transcript $f[1] $f[0] $f[4]) `
        'a reading is recorded'
    Expect-True ((Get-NSUsageSegmentCount $ns) -eq 1) 'one transcript is one segment'
    Expect-True ((Get-NSUsageTotal $ns) -ceq $f[0]) 'the total is what the one segment holds'
    Expect-True ((Get-NSUsageCarry $ns $transcript) -ceq $f[4]) 'the last response identity is carried'
    Expect-True ((Get-NSUsageOffset $ns $transcript) -eq [long]$f[1]) 'the offset is where the read stopped'

    # A Cursor stop payload is one turn's own spend: a single reading counts in full, and each later
    # turn that reads lower adds its own spend instead of nothing.
    $w = Join-Path $root 'cursor-turns'
    $ns = New-Workspace $w $punchText
    $null = Write-NSUsageRecord $ns 'cursor' 'grok-4.7-high' 'stop-payload' 'cursor:c1' '0' 'input=13024728,cache_read=12736768,output=53439'
    Expect-True ((Get-NSUsageTotal $ns) -ceq 'input=13024728,cache_read=12736768,output=53439') "one Cursor reading counts in full ($(Get-NSUsageTotal $ns))"
    $null = Write-NSUsageRecord $ns 'cursor' '' 'stop-payload' 'cursor:c1' '0' 'input=10264429,cache_read=10046976,output=35621'
    $null = Write-NSUsageRecord $ns 'cursor' '' 'stop-payload' 'cursor:c1' '0' 'input=101606,cache_read=56064,output=1192'
    Expect-True ((Get-NSUsageTotal $ns) -ceq 'input=23390763,cache_read=22839808,output=90252') "each Cursor turn adds its own spend ($(Get-NSUsageTotal $ns))"

    # Each Cursor generation is its own turn, even when it reads higher than the last.
    Expect-True ((Read-NSUsageCursor '{"generation_id":"g2","input_tokens":5,"output_tokens":1}').Split("`t")[3] -ceq 'g2') 'the reader carries the generation'
    $w = Join-Path $root 'cursor-generations'
    $ns = New-Workspace $w $punchText
    foreach ($payload in @('{"conversation_id":"c1","generation_id":"g1","input_tokens":500,"output_tokens":10}',
            '{"conversation_id":"c1","generation_id":"g1","input_tokens":500,"output_tokens":10}',
            '{"conversation_id":"c1","generation_id":"g2","input_tokens":800,"output_tokens":20}')) {
        $null = Invoke-NSPulseUsage $ns 'cursor' 'c1' $payload
    }
    Expect-True ((Get-NSUsageTotal $ns) -ceq 'input=1300,output=30') "one generation read twice counts once, a higher one counts in full ($(Get-NSUsageTotal $ns))"

    # Items ticked inside one Cursor turn share the turn's reading, and say so.
    $w = Join-Path $root 'cursor-shared-turn'
    $ns = New-Workspace $w "# Punch list`n`n## Items`n`n- [ ] **P01 - first.**`n- [ ] **P02 - second.**`n- [ ] **P03 - third.**`n"
    $null = Invoke-NSPulseUsage $ns 'cursor' 'c1' '{"conversation_id":"c1","generation_id":"g1","input_tokens":500,"cache_read_tokens":100,"output_tokens":10}'
    $punch = Join-Path $ns 'punch-list.md'
    [IO.File]::WriteAllText($punch, "# Punch list`n`n## Items`n`n- [x] **P01 - first.**`n- [x] **P02 - second.**`n- [ ] **P03 - third.**`n")
    $null = Invoke-NSGateUsageSync $ns $w $punch 2
    $turn2 = '{"conversation_id":"c1","generation_id":"g2","input_tokens":800,"cache_read_tokens":4000,"output_tokens":20}'
    $null = Invoke-NSPulseUsage $ns 'cursor' 'c1' $turn2
    $r1 = [IO.File]::ReadAllText((Join-Path $ns 'receipts/P01.md'))
    $r2 = [IO.File]::ReadAllText((Join-Path $ns 'receipts/P02.md'))
    $sharedLine = "- input 800 $([char]0x00B7) cache read 4.0k $([char]0x00B7) output 20 across items P01, P02, not split by item."
    Expect-True $r1.Contains('| input | 500 + not attributable |') 'an item with its own reading shows the shared turn as not attributable beside it'
    Expect-True $r1.Contains($sharedLine) 'the first receipt lists the shared turn and its items'
    Expect-True $r2.Contains('**Tokens:** not attributable to this item') 'an item with no reading of its own is not attributable'
    Expect-True (-not $r2.Contains('| Tokens | Amount |')) 'an item with no figure draws no Tokens table'
    Expect-True $r2.Contains($sharedLine) 'the second receipt lists the same shared turn'
    Expect-True (-not $r2.Contains('| input | 0 |')) 'no item sharing the turn shows zero'
    $null = Invoke-NSPulseUsage $ns 'cursor' 'c1' $turn2
    $r2 = [IO.File]::ReadAllText((Join-Path $ns 'receipts/P02.md'))
    Expect-True (([regex]::Matches($r2, 'across items P01, P02')).Count -eq 1) 'a second reading of the same turn rewrites it'
    Expect-True ((Get-NSUsageTotal $ns) -ceq 'input=1300,cache_read=4100,output=30') "the turn counts once in the total ($(Get-NSUsageTotal $ns))"
    $index = [IO.File]::ReadAllText((Join-Path $ns 'receipts/README.md'))
    Expect-True $index.Contains("| **Totals** |  |  | **input 1.3k $([char]0x00B7) cache_write unavailable $([char]0x00B7) cache_read 4.1k $([char]0x00B7) output 30 $([char]0x00B7) reasoning unavailable** |") 'the index counts the shared turn once'

    # One Cursor turn across items 2 to 5 is one shared reading on each of their receipts, and the item
    # still being worked when it ended takes it when it ticks.
    $w = Join-Path $root 'cursor-span'
    $six = "# Punch list`n`n## Items`n`n" + ((1..6 | ForEach-Object { "- [ ] **P0$_ - item $_.**`n" }) -join '')
    $ns = New-Workspace $w $six
    $punch = Join-Path $ns 'punch-list.md'
    $tickTo = {
        param([int]$Count)
        $text = [IO.File]::ReadAllText($punch)
        for ($k = 1; $k -le $Count; $k++) { $text = $text.Replace("- [ ] **P0$k ", "- [x] **P0$k ") }
        [IO.File]::WriteAllText($punch, $text)
        $null = Invoke-NSGateUsageSync $ns $w $punch $Count
    }
    $null = Write-NSUsageMarkArm $ns
    Set-NSUsageActive $ns 'P01'
    & $tickTo 1
    $null = Invoke-NSPulseUsage $ns 'cursor' 'c1' '{"conversation_id":"c1","generation_id":"g1","input_tokens":1000,"output_tokens":5}'
    Set-NSUsageActive $ns 'P02'
    & $tickTo 4
    Set-NSUsageActive $ns 'P05'
    $null = Invoke-NSPulseUsage $ns 'cursor' 'c1' '{"conversation_id":"c1","generation_id":"g2","input_tokens":15900000,"cache_read_tokens":15000000,"output_tokens":60200}'
    & $tickTo 5
    $p1 = [IO.File]::ReadAllText((Join-Path $ns 'receipts/P01.md'))
    Expect-True ($p1.Contains('| input | 1.0k |') -and -not $p1.Contains('not attributable')) 'an item worked alone through a turn keeps that turn as its own'
    foreach ($k in 2..5) {
        $r = [IO.File]::ReadAllText((Join-Path $ns "receipts/P0$k.md"))
        Expect-True $r.Contains("- input 15.9M $([char]0x00B7) cache read 15.0M $([char]0x00B7) output 60.2k across items P02, P03, P04, P05, not split by item.") "item $k lists the shared turn"
        Expect-True $r.Contains('**Tokens:** not attributable to this item') "item $k has no figure of its own"
        Expect-True $r.Contains('<!-- tokens - - - - - -->') "item $k marks every dimension unmeasured"
    }
    $index = [IO.File]::ReadAllText((Join-Path $ns 'receipts/README.md'))
    Expect-True $index.Contains("| **Totals** |  |  | **input 15.9M $([char]0x00B7) cache_write unavailable $([char]0x00B7) cache_read 15.0M $([char]0x00B7) output 60.2k $([char]0x00B7) reasoning unavailable** |") 'the index counts the shared turn once, not once per item'

    # A Cursor turn that reports no usage leaves its item unavailable, never zero.
    $w = Join-Path $root 'cursor-none'
    $ns = New-Workspace $w "# Punch list`n`n## Items`n`n- [ ] **P01 - first.**`n- [ ] **P02 - second.**`n"
    $punch = Join-Path $ns 'punch-list.md'
    $null = Invoke-NSPulseUsage $ns 'cursor' 'c1' '{"conversation_id":"c1","generation_id":"g1","input_tokens":300,"output_tokens":3}'
    [IO.File]::WriteAllText($punch, "# Punch list`n`n## Items`n`n- [x] **P01 - first.**`n- [ ] **P02 - second.**`n")
    $null = Invoke-NSGateUsageSync $ns $w $punch 1
    Set-NSUsageActive $ns 'P02'
    $null = Invoke-NSPulseUsage $ns 'cursor' 'c1' '{"conversation_id":"c1","generation_id":"g2","status":"completed"}'
    [IO.File]::WriteAllText($punch, "# Punch list`n`n## Items`n`n- [x] **P01 - first.**`n- [x] **P02 - second.**`n")
    $null = Invoke-NSGateUsageSync $ns $w $punch 2
    $r = [IO.File]::ReadAllText((Join-Path $ns 'receipts/P02.md'))
    Expect-True ($r.Contains('**Tokens:** unavailable') -and -not $r.Contains('| Tokens | Amount |')) 'an item with no reading is unavailable'
    Expect-True $r.Contains('<!-- tokens - - - - - -->') 'the marker records no measurement, not zero'
    Expect-True (-not ($r -cmatch '\| (input|output) \| 0 \|')) 'no reading never reads zero'
    $index = [IO.File]::ReadAllText((Join-Path $ns 'receipts/README.md'))
    Expect-True $index.Contains('| P02 | ticked | main worker | **unavailable** |') 'the index row says unavailable'
    Expect-True $index.Contains("| P01 | ticked | main worker | **input 300 $([char]0x00B7) cache_write unavailable $([char]0x00B7) cache_read unavailable $([char]0x00B7) output 3 $([char]0x00B7) reasoning unavailable** |") 'an unreported dimension is unavailable in the index'

    # A Cursor turn that reports zero reads zero.
    $w = Join-Path $root 'cursor-zero'
    $ns = New-Workspace $w "# Punch list`n`n## Items`n`n- [ ] **P01 - first.**`n"
    $punch = Join-Path $ns 'punch-list.md'
    $null = Write-NSUsageMarkArm $ns
    Set-NSUsageActive $ns 'P01'
    $null = Invoke-NSPulseUsage $ns 'cursor' 'c1' '{"conversation_id":"c1","generation_id":"g1","input_tokens":0,"output_tokens":0}'
    [IO.File]::WriteAllText($punch, "# Punch list`n`n## Items`n`n- [x] **P01 - first.**`n")
    $null = Invoke-NSGateUsageSync $ns $w $punch 1
    $r = [IO.File]::ReadAllText((Join-Path $ns 'receipts/P01.md'))
    Expect-True ($r.Contains('| input | 0 |') -and $r.Contains('| output | 0 |')) 'a reading of zero is zero'
    Expect-True $r.Contains('<!-- tokens 0 - - 0 - -->') 'the marker keeps the measured zero'

    # A pulse that cannot take the site lock leaves the marks to the holder.
    $w = Join-Path $root 'marks-lock'
    $ns = New-Workspace $w "# Punch list`n`n## Items`n`n- [x] **P01 - first.**`n"
    $null = Write-NSUsageMarkArm $ns
    $holder = [powershell]::Create()
    $null = $holder.AddScript({
            param($Module, $Dir)
            Import-Module $Module -Force -DisableNameChecking
            $m = Enter-NSMutex $Dir '.lock.d'
            Start-Sleep -Seconds 4
            Exit-NSMutex $m
        }).AddArgument((Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1')).AddArgument($ns)
    $held = $holder.BeginInvoke()
    Start-Sleep -Seconds 1
    $null = Invoke-NSPulseMarks $ns $w
    $labels = @([IO.File]::ReadAllLines((Get-NSUsageMarksPath $ns)) | ForEach-Object { $_.Split("`t")[1] })
    Expect-True (($labels -join ' ') -ceq 'arm') "a pulse without the lock writes no mark ($($labels -join ' '))"
    $null = $holder.EndInvoke($held)
    $holder.Dispose()
    $null = Invoke-NSPulseMarks $ns $w
    $null = Invoke-NSPulseMarks $ns $w
    $labels = @([IO.File]::ReadAllLines((Get-NSUsageMarksPath $ns)) | ForEach-Object { $_.Split("`t")[1] })
    Expect-True (($labels -join ' ') -ceq 'arm P01') "the lock's next taker marks the item once ($($labels -join ' '))"

    # A mixed host list joins each host and model once.
    $w = Join-Path $root 'host-join'
    $ns = New-Workspace $w $punchText
    $null = Write-NSUsageRecord $ns 'claude' 'claude-opus-5-5' 'transcript-incremental' '/t/a' '10' 'input=10,output=5'
    $null = Write-NSUsageRecord $ns 'cursor' 'grok-4.7-medium' 'stop-payload' 'cursor:c1:g1' '0' 'input=4,output=1'
    $null = Write-NSUsageRecord $ns 'cursor' 'grok-4.7-xhigh-fast' 'stop-payload' 'cursor:c1:g2' '0' 'input=6,output=2'
    Expect-True ((Get-NSUsageHosts $ns) -ceq 'claude claude-opus-5-5; cursor grok-4.7-medium; cursor grok-4.7-xhigh-fast') "the host list joins cleanly ($(Get-NSUsageHosts $ns))"

    # A reading that names no model keeps the model the segment recorded, a counter that starts
    # again keeps its session's model, and a reading that names one sets it from then on.
    $w = Join-Path $root 'no-model'
    $ns = New-Workspace $w $punchText
    $segments = Get-NSUsageStatePath $ns
    $null = Write-NSUsageRecord $ns 'claude' 'claude-opus-5' 'transcript-incremental' '/t/a' '10' 'input=10,output=5'
    $null = Write-NSUsageRecord $ns 'claude' '' 'transcript-incremental' '/t/a' '20' 'input=3,output=1'
    Expect-True ((Get-NSUsageSegField $segments '/t/a' 3) -ceq 'claude-opus-5') 'a model-less reading keeps the recorded model'
    Expect-True ((Get-NSUsageHosts $ns) -ceq 'claude claude-opus-5') "the source line still names the model ($(Get-NSUsageHosts $ns))"
    Expect-True ((Get-NSUsageTotal $ns) -ceq 'input=13,output=6') 'a model-less reading still counts'
    $null = Write-NSUsageRecord $ns 'codex' 'gpt-x' 'rollout' '/r/a' '0' 'input=1000,output=50'
    $null = Write-NSUsageRecord $ns 'codex' '' 'rollout' '/r/a' '0' 'input=40,output=2'
    $split = @(Get-NSUsageSegmentLines $segments | Where-Object { $_.StartsWith('/r/a#') })
    Expect-True ($split.Count -eq 1 -and $split[0].Split("`t")[2] -ceq 'gpt-x') 'a restarted counter keeps its session model'
    $null = Write-NSUsageRecord $ns 'claude' 'claude-sonnet-5' 'transcript-incremental' '/t/a' '30' 'input=1,output=1'
    Expect-True ((Get-NSUsageSegField $segments '/t/a' 3) -ceq 'claude-sonnet-5') 'a reading that names a model sets it'

    # The arm mark stamps a baseline, so pre-shift content is never billed to item one.
    $w = Join-Path $root 'baseline'
    $ns = New-Workspace $w $punchText
    $pre = Join-Path $w 't.jsonl'
    Copy-Item -LiteralPath (Join-Path $fixtures 'claude-preshift.jsonl') -Destination $pre
    $size = Get-NSFileSize $pre
    Expect-True (Write-NSUsageMarkArm $ns @($pre)) 'the arm mark is written'
    Expect-True ((Get-NSUsageOffset $ns $pre) -eq $size) 'the baseline starts where the transcript already stood'
    Expect-True ((Get-NSUsageMarkCount $ns) -eq 1) 'arming leaves one mark'
    Expect-True (Write-NSUsageMarkArm $ns @($pre)) 'a second arm is a no-op'
    Expect-True ((Get-NSUsageMarkCount $ns) -eq 1) 'a second arm adds no mark'

    # Marks close items in order, and each item's report section carries its own two lines.
    $w = Join-Path $root 'sync'
    $ns = New-Workspace $w $punchText
    $punch = Join-Path $ns 'punch-list.md'
    $t = Join-Path $w 't.jsonl'
    Copy-Item -LiteralPath (Join-Path $fixtures 'claude-multiline.jsonl') -Destination $t
    $null = Write-NSUsageMarkArm $ns
    $r = (Read-NSUsageClaude $t 0 '').Split("`t")
    $null = Write-NSUsageRecord $ns 'claude' $r[2] 'transcript-incremental' $t $r[1] $r[0] $r[4]
    Expect-True (Invoke-NSGateUsageSync $ns $w $punch 2) 'the sync closes both ticked items'
    $marks = @([IO.File]::ReadAllLines((Get-NSUsageMarksPath $ns)))
    Expect-True ($marks.Count -eq 3) "arm plus one mark per ticked item (got $($marks.Count))"
    Expect-True ($marks[1].Split("`t")[1] -ceq 'A1') 'the first mark carries the first item label'
    Expect-True ($marks[2].Split("`t")[1] -ceq 'A2') 'the second mark carries the second item label'
    $a1 = [IO.File]::ReadAllText((Get-NSReceiptPath $w 'A1'))
    $a2 = [IO.File]::ReadAllText((Get-NSReceiptPath $w 'A2'))
    Expect-True ($a1.Contains('# A1')) 'the first item has a receipt'
    Expect-True ($a2.Contains('# A2')) 'the second item has a receipt'
    Expect-True ($a1.Contains('| Time |') -and $a2.Contains('| Time |')) 'each closed item gets one Time table'
    Expect-True (Invoke-NSGateUsageSync $ns $w $punch 2) 'a second sync is accepted'
    Expect-True (@([IO.File]::ReadAllLines((Get-NSUsageMarksPath $ns))).Count -eq 3) `
        'a second sync with nothing newly ticked writes no mark'

    # Marks name the item they charged, so a later item ticked first is charged to itself.
    $w = Join-Path $root 'out-of-order'
    $ns = New-Workspace $w "## Items`n- [ ] **A1 - first.**`n- [x] **A2 - second.**`n"
    $punch = Join-Path $ns 'punch-list.md'
    $t = Join-Path $w 't.jsonl'
    Copy-Item -LiteralPath (Join-Path $fixtures 'claude-multiline.jsonl') -Destination $t
    $null = Write-NSUsageMarkArm $ns
    $r = (Read-NSUsageClaude $t 0 '').Split("`t")
    $null = Write-NSUsageRecord $ns 'claude' $r[2] 'transcript-incremental' $t $r[1] $r[0] $r[4]
    Expect-True (Invoke-NSGateUsageSync $ns $w $punch 1) 'the sync closes the one ticked item'
    [IO.File]::WriteAllText($punch, "## Items`n- [x] **A1 - first.**`n- [x] **A2 - second.**`n",
        (New-Object Text.UTF8Encoding($false)))
    Expect-True (Invoke-NSGateUsageSync $ns $w $punch 2) 'the sync closes the item ticked second'
    $names = @([IO.File]::ReadAllLines((Get-NSUsageMarksPath $ns)) | ForEach-Object { $_.Split("`t")[1] })
    Expect-True (($names -join ' ') -ceq 'arm A2 A1') "each mark names the item ticked (got $($names -join ' '))"
    foreach ($id in @('A1', 'A2')) {
        $tables = @([IO.File]::ReadAllLines((Get-NSReceiptPath $w $id)) | Where-Object { $_.StartsWith('| Tokens |') })
        Expect-True ($tables.Count -eq 1) "$id is charged exactly once (got $($tables.Count))"
    }

    # A pause is listed beside the duration and subtracted from working time.
    $w = Join-Path $root 'paused'
    $ns = New-Workspace $w $punchText
    $t = Join-Path $w 't.jsonl'
    Copy-Item -LiteralPath (Join-Path $fixtures 'claude-multiline.jsonl') -Destination $t
    Expect-True (Write-NSUsagePause $ns 'the session ended and the shift was revived') 'a pause is recorded'
    # A gap is closed by the mark that follows it, so the shift has to have started before the pause
    # and the item to close after it. Both stamps are the runtime's own, backdated here.
    $now = Get-NSUnixTime
    $utf8 = New-Object Text.UTF8Encoding($false)
    [IO.File]::WriteAllText((Join-Path (Get-NSUsageDir $ns) 'pauses.tsv'),
        ([string]($now - 60) + "`tthe session ended and the shift was revived`n"), $utf8)
    [IO.File]::WriteAllText((Get-NSUsageMarksPath $ns), ([string]($now - 120) + "`tarm`t`n"), $utf8)
    $r = (Read-NSUsageClaude $t 0 '').Split("`t")
    $null = Write-NSUsageRecord $ns 'claude' $r[2] 'transcript-incremental' $t $r[1] $r[0] $r[4]
    $null = Invoke-NSGateUsageSync $ns $w (Join-Path $ns 'punch-list.md') 1
    $report = [IO.File]::ReadAllText((Get-NSReceiptPath $w 'A1'))
    Expect-True ($report.Contains('| working |')) 'working time is the wall clock minus the recorded gap'
    Expect-True ($report.Contains('| paused |')) 'the Time table lists the gap the runtime knows about'
    Expect-True ($report.Contains('| wall |')) 'wall time stays listed'
    Expect-True ($report.Contains('the session ended and the shift was revived')) 'the pause names its reason'

    # A finished shift's accounting is set aside, so the next shift starts clean.
    $w = Join-Path $root 'retire'
    $ns = New-Workspace $w $punchText
    $null = Write-NSUsageMarkArm $ns
    $moved = Move-NSUsageRetire $ns 'shift-1'
    Expect-True ($moved.EndsWith('usage-shift-1')) "the directory is retired under the shift id (got $moved)"
    Expect-True (-not (Test-Path -LiteralPath (Get-NSUsageDir $ns))) 'the live directory is gone'
    Expect-True ([string]::IsNullOrEmpty((Move-NSUsageRetire $ns 'shift-1'))) 'retiring nothing is a no-op'

    # The pulse takes the reading and closes the item in one step.
    $w = Join-Path $root 'pulse'
    $ns = New-Workspace $w $punchText
    [IO.File]::WriteAllText((Join-Path $ns '.shift-armed'), '')
    $t = Join-Path $w 't.jsonl'
    Copy-Item -LiteralPath (Join-Path $fixtures 'claude-preshift.jsonl') -Destination $t
    Expect-True (Invoke-NSPulseUsage $ns 'claude' 'sid-1' $t) 'the pulse takes a reading'
    Add-Content -LiteralPath $t -Value ([IO.File]::ReadAllText((Join-Path $fixtures 'claude-multiline.jsonl'))) -NoNewline
    $null = Invoke-NSPulseUsage $ns 'claude' 'sid-1' $t
    Expect-True (Invoke-NSPulseMarks $ns $w) 'the pulse closes the ticked items'
    Expect-True (@([IO.File]::ReadAllLines((Get-NSUsageMarksPath $ns))).Count -eq 3) `
        'the pulse leaves the arm mark and one per ticked item'
    Expect-True ((Get-NSUsageTotal $ns).Length -gt 0) 'the pulse recorded a total'

    # Cursor hands its figures over on the payload, with no transcript at all.
    $cursor = Read-NSUsageCursor '{"usage":{"input_tokens":10,"output_tokens":4,"cache_read_tokens":7},"model":"cursor-fast"}'
    Expect-True ($cursor.Split("`t")[0] -ceq 'input=10,cache_read=7,output=4') `
        "a Cursor payload reads in the order the report prints (got $($cursor.Split([char]9)[0]))"
    Expect-True ($null -eq (Read-NSUsageCursor '{"model":"cursor-fast"}')) `
        'a payload with no figures is no measurement, not zero'

    # Tokens, duration and the progress cadence each follow their own setting. The settings come
    # from the policy the shift was composed with, as they do at run time.
    function Set-ReceiptsPolicy {
        param([string]$Ns, [string]$Receipts)
        [IO.File]::WriteAllText((Join-Path $Ns 'shift-policy.json'),
            ('{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-09-02T00:00:00Z",' +
                '"source":"composition","verificationLevel":"none","toolingPolicy":"existing-tools","receipts":' +
                $Receipts + '}'), (New-Object Text.UTF8Encoding($false)))
    }
    function New-TickedUnder {
        param([string]$Name, [string]$Receipts)
        $site = Join-Path $root $Name
        $siteNs = New-Workspace $site "## Items`n- [x] **P01 - first.**`n- [ ] **P02 - open.**`n"
        Set-ReceiptsPolicy $siteNs $Receipts
        $null = Write-NSUsageRecord $siteNs 'claude' 'claude-opus-5' 'transcript-incremental' '/t/a' '10' 'input=4,output=2'
        $null = Invoke-NSGateUsageSync $siteNs $site (Join-Path $siteNs 'punch-list.md') 1
        return $site
    }
    $w = New-TickedUnder 'usage-off' '{"usage":"off"}'
    $rec = [IO.File]::ReadAllText((Join-Path $w '.nightshift/receipts/P01.md'))
    Expect-True ($rec.Contains("`n**Tokens:** off`n") -and -not $rec.Contains('| Tokens |')) 'usage off says the tokens are off'
    Expect-True ($rec.Contains('| Time |')) 'usage off still writes the Time table'
    $row = @([IO.File]::ReadAllLines((Join-Path $w '.nightshift/receipts/README.md')) | Where-Object { $_.StartsWith('| P01 | ticked |') })
    Expect-True ($row.Count -eq 1 -and $row[0].Contains('| **off** | **')) "the index reads the tokens as off (got $($row -join ' '))"

    $w = New-TickedUnder 'duration-off' '{"duration":"off"}'
    $rec = [IO.File]::ReadAllText((Join-Path $w '.nightshift/receipts/P01.md'))
    Expect-True ($rec.Contains('| input | 4 |')) 'duration off still writes the Tokens table'
    Expect-True ($rec.Contains("`n**Time:** off`n") -and -not $rec.Contains('| Time |')) 'duration off says the time is off'

    $w = New-TickedUnder 'both-off' '{"usage":"off","duration":"off"}'
    $recPath = Join-Path $w '.nightshift/receipts/P01.md'
    $rec = [IO.File]::ReadAllText($recPath)
    $kinds = @([IO.File]::ReadAllLines((Get-NSUsageMarksPath (Join-Path $w '.nightshift'))) | ForEach-Object {
            $f = $_.Split("`t") + @('', '', '', '')
            if ($f[3]) { $f[1] + ':' + $f[3] } else { $f[1] }
        })
    Expect-True (($kinds -join '|') -ceq 'arm|P01:tick') "both off still ticks (got $($kinds -join '|'))"
    Expect-True (-not $rec.Contains('| Tokens |') -and -not $rec.Contains('| Time |')) 'both off writes neither table'
    Expect-True ($rec.Contains('| off | off | off | ticked |')) 'the session reads off'
    Expect-True (@([IO.File]::ReadAllLines((Join-Path $w '.nightshift/receipts/README.md'))) -ccontains '| **Totals** |  |  | **off** | **off** |  |') `
        'the index totals read off'

    # The cadence.
    $w = Join-Path $root 'cadence'
    $ns = New-Workspace $w "## Items`n- [ ] **P01 - open.**`n"
    $marksFile = Get-NSUsageMarksPath $ns
    $null = New-Item -ItemType Directory -Path (Get-NSUsageDir $ns) -Force
    $now = Get-NSUnixTime
    $utf8 = New-Object Text.UTF8Encoding($false)
    Set-ReceiptsPolicy $ns '{"usage":"off","progressMode":"time","progressMinutes":20}'
    [IO.File]::WriteAllText($marksFile, "$($now - 60)`tarm`t`n", $utf8)
    Expect-True (-not (Test-NSUsageProgressDue $w 'P01')) 'usage off: time is not due before progressMinutes'
    [IO.File]::WriteAllText($marksFile, "$($now - 25 * 60)`tarm`t`n", $utf8)
    Expect-True (Test-NSUsageProgressDue $w 'P01') 'usage off: time still fires after progressMinutes'

    Set-ReceiptsPolicy $ns '{"usage":"off","progressMode":"tokens","progressTokens":1000,"progressMinutes":20}'
    [IO.File]::WriteAllText($marksFile, "$($now - 60)`tarm`t`n", $utf8)
    $null = Write-NSUsageRecord $ns 'claude' 'm' 'transcript-incremental' '/t/a' '1' 'input=5000,output=500'
    Expect-True (-not (Test-NSUsageProgressDue $w 'P01')) 'usage off: a reading past the threshold does not count'
    [IO.File]::WriteAllText($marksFile, "$($now - 25 * 60)`tarm`t`n", $utf8)
    Expect-True (Test-NSUsageProgressDue $w 'P01') 'usage off: tokens falls back to time'

    Set-ReceiptsPolicy $ns '{"progressMode":"tokens","progressTokens":1000,"progressMinutes":20}'
    [IO.File]::WriteAllText($marksFile, "$($now - 60)`tarm`tinput=0,output=0`n", $utf8)
    Expect-True (Test-NSUsageProgressDue $w 'P01') 'tokens fires on the counter'
    Set-ReceiptsPolicy $ns '{"progressMode":"completion-only"}'
    [IO.File]::WriteAllText($marksFile, "$($now - 90 * 60)`tarm`t`n", $utf8)
    Expect-True (-not (Test-NSUsageProgressDue $w 'P01')) 'completion-only never fires'

    # A pause stays open until the next pulse, and a stop-work order keeps it open.
    $w = Join-Path $root 'resume'
    $ns = New-Workspace $w "## Items`n- [ ] **P01 - item 1.**`n"
    $usage = Get-NSUsageDir $ns
    Expect-True (Write-NSUsagePause $ns 'owner stop-work') 'recording a pause leaves the marker'
    Expect-True (Test-Path -LiteralPath (Join-Path $usage 'pause-open') -PathType Leaf) 'pause-open exists'
    Expect-True (Invoke-NSPulseMarks $ns $w) 'the pulse runs'
    $resumeFile = Join-Path $usage 'resumes.tsv'
    $resumeLines = @([IO.File]::ReadAllLines($resumeFile) | Where-Object { -not [string]::IsNullOrEmpty($_) })
    Expect-True ($resumeLines.Count -eq 1) "resumes.tsv holds one line (got $($resumeLines.Count))"
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $usage 'pause-open'))) 'the first pulse removes pause-open'
    Expect-True (Invoke-NSPulseMarks $ns $w) 'the pulse runs again'
    $resumeLines = @([IO.File]::ReadAllLines($resumeFile) | Where-Object { -not [string]::IsNullOrEmpty($_) })
    Expect-True ($resumeLines.Count -eq 1) "a second pulse does not record another resume (got $($resumeLines.Count))"

    $w = Join-Path $root 'resume-stop'
    $ns = New-Workspace $w "## Items`n- [ ] **P01 - item 1.**`n"
    $usage = Get-NSUsageDir $ns
    [IO.File]::WriteAllText((Join-Path $ns 'STOP'), '', (New-Object Text.UTF8Encoding($false)))
    Expect-True (Write-NSUsagePause $ns 'owner stop-work') 'a pause is recorded while stopped'
    Expect-True (Invoke-NSPulseMarks $ns $w) 'the pulse runs under STOP'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $usage 'resumes.tsv'))) 'STOP writes no resume'
    Expect-True (Test-Path -LiteralPath (Join-Path $usage 'pause-open') -PathType Leaf) 'STOP leaves pause-open'
    Remove-Item -LiteralPath (Join-Path $ns 'STOP') -Force
    Expect-True (Invoke-NSPulseMarks $ns $w) 'the pulse runs after STOP is gone'
    $resumeLines = @([IO.File]::ReadAllLines((Join-Path $usage 'resumes.tsv')) | Where-Object { -not [string]::IsNullOrEmpty($_) })
    Expect-True ($resumeLines.Count -eq 1) "removing STOP lets the next pulse record one resume (got $($resumeLines.Count))"

    # The index timeline: one row per item, each session a piece in its model's colour, and the
    # time the items took against one after another. When more than one ran at once, the summary
    # names the most. With nothing overlapping the two times are equal and the most is left unsaid.
    $note = {
        param($label, $start, $end, $hostName, $inn, $out, $cw, $cr)
        [pscustomobject]@{
            Label = $label; Start = [long]$start; End = [long]$end; Work = [long]($end - $start)
            Role = 'owner'; Ended = 'ticked'; Host = $hostName
            In = [string]$inn; Out = [string]$out; Cw = [string]$cw; Cr = [string]$cr
        }
    }
    $sessions = @(
        (& $note '1. Add auth to the login page.' 1795880000 1795882100 'claude/claude-opus-5-5' 100 50 200 19100),
        (& $note '2. Add comments.' 1795882100 1795885100 'claude/claude-opus-5-5' 300 40 '' ''),
        (& $note '3. Add search.' 1795882100 1795884200 'codex/gpt-5.5' 400 30 '' ''))
    $timeline = Get-NSReceiptsTimeline $sessions '' '2026-11-29' 0
    Expect-True ($timeline.Summary -ccontains 'Took 1h 25m. One after another it would have taken 2h 0m. At most 2 at once.') "the time line: $($timeline.Summary -join ' | ')"
    Expect-True ($timeline.Svg.Contains('Opus 5.5') -and $timeline.Svg.Contains('1h 25m') -and $timeline.Svg.Contains('19.7k in') -and $timeline.Svg.Contains('90 out')) 'the legend names Opus and its totals'
    Expect-True ($timeline.Svg.Contains('gpt-5.5') -and $timeline.Svg.Contains('0h 35m')) 'the legend names gpt-5.5'
    $colourFile = Join-Path $repository 'plugins/nightshift/lib/model-colours.tsv'
    $opus = ''
    $gpt = ''
    foreach ($colourLine in [IO.File]::ReadAllLines($colourFile)) {
        $bits = $colourLine.Split("`t")
        if ($bits.Count -lt 2) { continue }
        if ($bits[0] -ceq 'opus') { $opus = $bits[1] }
        if ($bits[0] -ceq 'gpt') { $gpt = $bits[1] }
    }
    Expect-True ($opus.Length -gt 0 -and $timeline.Svg.Contains('fill="' + $opus + '"')) 'opus colour comes from the shared table'
    Expect-True ($gpt.Length -gt 0 -and $timeline.Svg.Contains('fill="' + $gpt + '"')) 'gpt colour comes from the shared table'
    Expect-True (-not (($timeline.Summary -join ' ') -like '*Side by side*') -and -not $timeline.Svg.Contains('Side by side')) 'no side-by-side list'
    $serial = Get-NSReceiptsTimeline @((& $note '1. Add auth to the login page.' 1795880000 1795882100 'claude/claude-opus-5-5' 100 50 200 19100)) '' '' 0
    Expect-True ($serial.Summary -ccontains 'Took 35m 0s. One after another it would have taken 35m 0s.') "one item took as long as one after another: $($serial.Summary -join ' | ')"
    Expect-True (-not (($serial.Summary -join ' ') -like '*Side by side*')) 'nothing side by side'
    $emptyTimeline = Get-NSReceiptsTimeline @()
    Expect-True ([string]::IsNullOrEmpty([string]$emptyTimeline.Svg) -and @($emptyTimeline.Summary).Count -eq 0) 'no sessions, no timeline'
    $seq = Get-NSReceiptsTimeline @(
        (& $note '1. One after another.' 1795880000 1795880600 'claude/claude-opus-5-5' 10 5 '' ''),
        (& $note '1. One after another.' 1795880900 1795881500 'codex/gpt-5.5' 10 5 '' '')) '' '' 0
    Expect-True ($seq.Svg.Contains('x="350.00" y="96.00" width="360.00" height="12.00"')) 'sequential pieces share a line and the first runs on'
    Expect-True ($seq.Svg.Contains('x="710.00" y="96.00"')) 'the next piece starts where the first one was extended'
    $stack = Get-NSReceiptsTimeline @(
        (& $note '2. At once.' 1795880000 1795882000 'claude/claude-opus-5-5' 10 5 '' ''),
        (& $note '2. At once.' 1795880500 1795882500 'codex/gpt-5.5' 10 5 '' '')) '' '' 0
    Expect-True ($stack.Svg.Contains('y="96.00"') -and $stack.Svg.Contains('y="108.00"')) 'work at the same time takes the next line'
    Expect-True ($stack.Svg.Contains('height="24.00" rx="1" fill="none"')) 'one border wraps both lines'
    Expect-True ((Format-NSModelName 'claude-opus-5-5') -ceq 'Opus 5.5' -and (Format-NSModelName 'gpt-5.5') -ceq 'gpt-5.5') 'model names read as a person reads them'

    # An item ticked while no hook ran is the later Codex reading minus the earlier one, and the
    # usage limit runs from the failed turn to the next turn. Hand reading: 10:15 is 2000/200,
    # 10:00 is 1000/100, so the window (10:05, 10:20] spends 1000 input and 100 output.
    $w = Join-Path $root 'rebuild'
    $ns = New-Workspace $w "# Punch list`n`n## Items`n`n- [x] **1. First item.**`n- [x] **2. Second item.**`n"
    $roll = Join-Path $w 'rollout.jsonl'
    $epochOf = {
        param($iso)
        [DateTimeOffset]::new([DateTime]::ParseExact($iso, 'yyyy-MM-ddTHH:mm:ss', [Globalization.CultureInfo]::InvariantCulture), [TimeSpan]::Zero).ToUnixTimeSeconds()
    }
    $countOf = {
        param($iso, $inn, $out)
        '{"timestamp":"' + $iso + '.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":' + $inn + ',"cached_input_tokens":0,"output_tokens":' + $out + ',"reasoning_output_tokens":0,"total_tokens":' + ($inn + $out) + '}}}}'
    }
    $lines = @(
        '{"timestamp":"2026-11-30T10:00:00.000Z","type":"turn_context","payload":{"model":"gpt-5.5"}}'
        (& $countOf '2026-11-30T10:00:00' 1000 100)
        '{"timestamp":"2026-11-30T10:12:00.000Z","type":"event_msg","payload":{"type":"task_complete","reason":"usage_limit_exceeded"}}'
        (& $countOf '2026-11-30T10:15:00' 2000 200)
        '{"timestamp":"2026-11-30T10:18:00.000Z","type":"event_msg","payload":{"type":"task_started"}}'
        '{"timestamp":"2026-11-30T10:20:00.000Z","type":"response_item","payload":{"type":"custom_tool_call","input":"-- [ ] **2. Second item.**\n+- [x] **2. Second item.**"}}'
        (& $countOf '2026-11-30T10:40:00' 5000 500)
    )
    [IO.File]::WriteAllLines($roll, $lines, (New-Object Text.UTF8Encoding($false)))
    $base = 'input=1000,cache_write=0,cache_read=0,output=100,reasoning=0'
    $null = Write-NSUsageMark $ns 'arm' 'tick' (& $epochOf '2026-11-30T09:59:00') '' ''
    # The arm row is not a tick of an item. Rewrite it as the shell writes an arm mark.
    $arm = (& $epochOf '2026-11-30T09:59:00').ToString() + "`tarm`t`tarm`t"
    [IO.File]::WriteAllText((Get-NSUsageMarksPath $ns), $arm + "`n", (New-Object Text.UTF8Encoding($false)))
    Expect-True (Write-NSUsageRecord $ns 'codex' 'gpt-5.5' 'rollout' $roll 0 $base) 'the stale hook reading is recorded'
    Expect-True (Write-NSUsageMark $ns '1. First item.' 'tick' (& $epochOf '2026-11-30T10:05:00') $base "codex/gpt-5.5:$base") 'item 1 keeps the hook mark'
    $spent = Get-NSUsageTranscriptSpent $roll 'rollout' (& $epochOf '2026-11-30T10:05:00') (& $epochOf '2026-11-30T10:20:00')
    Expect-True ($spent -ceq 'input=1000,cache_read=0,output=100,reasoning=0') "the window by hand is 1000 input and 100 output (got $spent)"
    Expect-True (Invoke-NSUsageRebuildUnhooked $ns $w) 'the rebuild reads the transcript'
    $last = @([IO.File]::ReadAllLines((Get-NSUsageMarksPath $ns)) | Where-Object { -not [string]::IsNullOrEmpty($_) })[-1]
    $want = (& $epochOf '2026-11-30T10:20:00').ToString() + "`t2. Second item.`tinput=2000,cache_write=0,cache_read=0,output=200,reasoning=0`ttick`tcodex/gpt-5.5:input=2000,cache_write=0,cache_read=0,output=200,reasoning=0"
    Expect-True ($last -ceq $want) "item 2 is the hand reading added to item 1 (got $last)"
    $pause = @([IO.File]::ReadAllLines((Join-Path (Get-NSUsageDir $ns) 'pauses.tsv')))[0]
    Expect-True ($pause -ceq ((& $epochOf '2026-11-30T10:12:00').ToString() + "`tusage limit")) "the pause starts at the failed turn (got $pause)"
    $resume = [IO.File]::ReadAllText((Join-Path (Get-NSUsageDir $ns) 'resumes.tsv')).Trim()
    Expect-True ($resume -ceq (& $epochOf '2026-11-30T10:18:00').ToString()) "work resumes at the next turn (got $resume)"

    # A Cursor worker's stream-json log records the model and the tokens, and a log with no
    # result keeps the model without inventing a zero. The exit text stays a sentence.
    $cw = Join-Path $root 'cursor-worker'
    $cns = New-Workspace $cw $punchText
    [IO.File]::WriteAllText((Join-Path $cns '.shift-worker'), "w1`n")
    $log = Join-Path $cw 'worker.log'
    $stream = @(
        '{"type":"system","subtype":"init","model":"composer-2","model_id":"composer-2"}'
        '{"type":"result","usage":{"inputTokens":120,"outputTokens":34,"cacheReadTokens":500,"cacheWriteTokens":80,"reasoningTokens":12}}'
    )
    [IO.File]::WriteAllLines($log, $stream, (New-Object Text.UTF8Encoding($false)))
    $null = Invoke-NSHostBehaviour 'cursor' 'Add-NSHostWorkerUsage' @($cns, $log)
    $seg = @(Get-NSUsageSegmentLines (Get-NSUsageStatePath $cns)) | Select-Object -Last 1
    Expect-True ($seg.StartsWith("cursor:w1`tcursor`tcomposer-2`tstop-payload`t")) "the worker segment names cursor and composer-2 (got $seg)"
    Expect-True ($seg.Contains("`tinput=120,cache_write=80,cache_read=500,output=34,reasoning=12`t")) "the worker segment keeps the exact tokens (got $seg)"
    $stopped = Join-Path $cw 'stopped.log'
    [IO.File]::WriteAllText($stopped, '{"type":"system","subtype":"init","model":"Grok 4.7 256K Extra High"}' + "`n")
    $sw = Join-Path $root 'cursor-stopped'
    $sns = New-Workspace $sw $punchText
    [IO.File]::WriteAllText((Join-Path $sns '.shift-worker'), "w1`n")
    $null = Invoke-NSHostBehaviour 'cursor' 'Add-NSHostWorkerUsage' @($sns, $stopped)
    $held = @(Get-NSUsageSegmentLines (Get-NSUsageStatePath $sns)) | Select-Object -Last 1
    Expect-True ($held -ceq "cursor:w1`tcursor`tGrok-4.7-256K-Extra-High`tstop-payload`t0`t`tunmeasured`t") "a stopped worker keeps the model and no tokens (got $held)"
    $trust = Join-Path $cw 'trust.log'
    [IO.File]::WriteAllText($trust, '{"type":"result","result":"Workspace Trust Required\nPass --trust if you trust this directory"}' + "`n")
    $plain = Join-Path $cw 'plain.log'
    [IO.File]::WriteAllText($plain, "Error: not logged in`n")
    Expect-True ((Get-NSWorkerCliText $trust) -ceq 'Workspace Trust Required Pass --trust if you trust this directory') 'a Trust refusal stays a sentence'
    Expect-True ((Get-NSWorkerCliText $plain) -ceq 'Error: not logged in') 'a plain error stays its own text'
    Expect-True ((Get-NSWorkerCliText $stopped) -ceq 'it printed nothing') 'an init event is not shown as JSON'
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "usage-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'usage-logic passed'
exit 0
