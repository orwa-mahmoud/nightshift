# Portable PowerShell coverage for Windows Doctor leftover-contract and staged-work counts.
# Run on macOS or Windows: pwsh -File tests/windows/doctor-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$helper = Join-Path $repository 'plugins/nightshift/runtime/windows/doctor.ps1'
$rulesTemplate = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$draftTemplate = Join-Path $repository 'plugins/nightshift/skills/nightshift/references/templates/drafting-table.md'
$hostExecutable = (Get-Process -Id $PID).Path
$failures = New-Object 'System.Collections.Generic.List[string]'
$onWin32 = [Environment]::OSVersion.Platform -eq 'Win32NT'

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Get-TreeStamp {
    param([Parameter(Mandatory = $true)][string]$Path)
    $lines = New-Object 'System.Collections.Generic.List[string]'
    Get-ChildItem -LiteralPath $Path -Recurse -File -Force | Sort-Object FullName | ForEach-Object {
        $rel = $_.FullName.Substring($Path.Length).TrimStart('\', '/')
        $hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
        $null = $lines.Add("$hash $rel")
    }
    return ($lines -join "`n")
}

function Invoke-Doctor {
    param([Parameter(Mandatory = $true)][string]$Project)
    $argList = @(
        '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
        '-File', $helper, '-Project', $Project
    )
    $stdout = [Collections.Generic.List[string]]::new()
    $stderr = [Collections.Generic.List[string]]::new()
    $previousEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        foreach ($item in @(& $hostExecutable @argList 2>&1)) {
            if ($item -is [Management.Automation.ErrorRecord]) {
                $stderr.Add([string]$item)
            }
            else {
                $stdout.Add([string]$item)
            }
        }
    }
    finally {
        $ErrorActionPreference = $previousEap
    }
    return [pscustomobject]@{
        ExitCode = [int]$LASTEXITCODE
        Stdout = ($stdout -join "`n")
        Stderr = ($stderr -join "`n")
    }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ("ns-doctor-logic-" + [guid]::NewGuid().ToString('N'))
$notes = $null
$clockout = $null
$receiptsSite = $null
$inboxSite = $null
$linkNotes = $null
$targetLink = $null
$otherTarget = $null
$null = New-Item -ItemType Directory -Path (Join-Path $root '.nightshift') -Force
try {
    $ns = Join-Path $root '.nightshift'
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $ns 'rules.json')
    & git -C $root init --quiet
    if ($LASTEXITCODE -ne 0) { throw "git init failed in $root" }
    & git -C $root -c user.name=t -c user.email=t@example.com commit --allow-empty -q -m init
    if ($LASTEXITCODE -ne 0) { throw "git commit failed in $root" }

    $punch = Join-Path $ns 'punch-list.md'
    [IO.File]::WriteAllText($punch,
        "## Shift contract`n- leftover campaign`n`n## Gates`n- none`n`n## Items`n`n")
    $before = Get-TreeStamp $root
    $leftover = Invoke-Doctor $root
    Expect-True ($leftover.ExitCode -eq 0) "leftover contract exits 0 (got $($leftover.ExitCode) $($leftover.Stderr))"
    Expect-True ($leftover.Stdout -match 'leftover Shift contract and Gates') `
        'empty punch list names leftover contract'
    Expect-True ($leftover.Stdout -notmatch 'work mode is unset; Setup would propose artifact') `
        'a git workspace does not warn that Setup would propose artifact'
    Expect-True ($leftover.Stdout -notmatch 'persist the proposed artifact mode with Setup; Doctor does not write work-mode') `
        'a git workspace does not offer to persist artifact mode'
    Expect-True ($leftover.Stdout -match 'empty punch list will inherit the current contract') `
        'unarmed empty list warns that the contract is inherited'
    Expect-True ($leftover.Stdout -match '\[confirm\].*review punch-list.md contract') `
        'leftover contract is a confirm action'
    Expect-True ((Get-TreeStamp $root) -eq $before) 'Doctor leaves leftover-contract state untouched'
    Expect-True ([IO.File]::ReadAllText($punch) -match 'leftover campaign') `
        'leftover campaign text stays in the punch list'

    # Each snag entry with no disposition is named by line.
    $snagRoot = Join-Path $root 'snags'
    $snagNs = Join-Path $snagRoot '.nightshift'
    $null = New-Item -ItemType Directory -Path $snagNs -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $snagNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $snagNs 'punch-list.md'), "## Items`n- [ ] **1. first.**`n")
    [IO.File]::WriteAllText((Join-Path $snagNs 'snag-log.md'),
        "# Snag Log`n`n---`n`n- Parser drops a comma $([char]0x00B7) tests/parse.bats $([char]0x00B7) fixed in abc123`n- Help text is stale $([char]0x00B7) docs/cli.md $([char]0x00B7) corrected in def456`n")
    $snags = Invoke-Doctor $snagRoot
    Expect-True ($snags.Stdout.Contains("line 6 has no disposition, so Archive keeps it live: - Help text is stale $([char]0x00B7) docs/cli.md $([char]0x00B7) corrected in def456")) `
        "Doctor names the open snag entry by line: $($snags.Stdout)"
    Expect-True (([regex]::Matches($snags.Stdout, 'has no disposition')).Count -eq 1) 'a dispositioned entry is not named'

    Copy-Item -LiteralPath $draftTemplate -Destination (Join-Path $ns 'drafting-table.md')
    $example = Invoke-Doctor $root
    Expect-True ($example.ExitCode -eq 0) "drafting example exits 0 (got $($example.ExitCode) $($example.Stderr))"
    Expect-True ($example.Stdout -notmatch 'staged drafting-table items=') `
        'fenced item-shape example is not a staged draft'

    $draft = Join-Path $ns 'drafting-table.md'
    [IO.File]::WriteAllText($draft, @'
# Drafting Table

```text
- [ ] **1. example only.**
```

---

- [ ] **Real draft.**
  - Verify: true
  - Commit: `fix: x`
'@)
    $counted = Invoke-Doctor $root
    Expect-True ($counted.ExitCode -eq 0) "real draft exits 0 (got $($counted.ExitCode) $($counted.Stderr))"
    Expect-True ($counted.Stdout -match 'staged drafting-table items=1') `
        'drafts after the rule are counted'
    Expect-True ($counted.Stdout -match '\[confirm\].*drafting-table items') `
        'staged drafts are a confirm action'

    [IO.File]::WriteAllText((Join-Path $ns 'work-orders.md'),
        "# Work Orders`n`n## Work order  -  test`nHours: 2`n`n- [ ] **Coverage hunt.**`n")
    $orders = Invoke-Doctor $root
    Expect-True ($orders.ExitCode -eq 0) "work orders exit 0 (got $($orders.ExitCode) $($orders.Stderr))"
    Expect-True ($orders.Stdout -match 'pending Hunt work orders=1') `
        'open work-order boxes are counted'
    Expect-True ($orders.Stdout -match '\[confirm\].*promote a parked Hunt order') `
        'parked Hunt orders are a confirm action'

    $null = New-Item -ItemType File -Force (Join-Path $ns 'STOP')
    $stop = Invoke-Doctor $root
    Expect-True ($stop.ExitCode -eq 0) "unarmed STOP exits 0 (got $($stop.ExitCode) $($stop.Stderr))"
    Expect-True ($stop.Stdout -match 'STOP leftover') 'unarmed STOP is reported as leftover'
    Expect-True ($stop.Stdout -match '\[confirm\].*stale STOP') 'unarmed STOP is a confirm action'

    # Doctor names each inbox paragraph Archive can never file, by file and line.
    $inboxSite = $root + '-inbox'
    $inboxNs = Join-Path $inboxSite '.nightshift'
    $null = New-Item -ItemType Directory -Path (Join-Path $inboxNs 'inbox') -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $inboxNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $inboxNs 'state-version'), "2`n")
    [IO.File]::WriteAllText((Join-Path $inboxNs 'punch-list.md'), "## Items`n`n")
    $templates = Join-Path $repository 'plugins/nightshift/skills/nightshift/references/templates'
    foreach ($name in @('parking-lot.md', 'snag-log.md')) {
        Copy-Item -LiteralPath (Join-Path $templates $name) -Destination (Join-Path (Join-Path $inboxNs 'inbox') $name)
    }
    $shipped = Invoke-Doctor $inboxSite
    Expect-True ($shipped.ExitCode -eq 0) "inbox templates doctor exits 0 (got $($shipped.ExitCode) $($shipped.Stderr))"
    Expect-True ($shipped.Stdout -notmatch 'Archive never files it') 'the shipped inbox templates hold no entry Archive cannot file'
    $inboxDot = [string][char]0x00B7
    [IO.File]::WriteAllText((Join-Path (Join-Path $inboxNs 'inbox') 'parking-lot.md'), ((@(
        '# Parking Lot', '', 'A header paragraph above the rule is not an entry.', '', '---', '',
        "- Keep the flag off? $inboxDot answered: ship it", '',
        'Needs allowance for sudo, written as a paragraph.', '',
        '- still open', '  wrapped under its bullet') -join "`n") + "`n"))
    [IO.File]::WriteAllText((Join-Path (Join-Path $inboxNs 'inbox') 'snag-log.md'), ((@(
        '# Snag Log', '', '---', '', "- leak $inboxDot tests/x.bats $inboxDot fixed in abc1234 $inboxDot 2026-09-24", '',
        'A finding written as a paragraph, open', 'and its wrapped line') -join "`n") + "`n"))
    $inboxBefore = Get-TreeStamp $inboxSite
    $strays = Invoke-Doctor $inboxSite
    Expect-True ($strays.ExitCode -eq 0) "inbox strays doctor exits 0 (got $($strays.ExitCode) $($strays.Stderr))"
    Expect-True ($strays.Stdout.Contains('.nightshift/inbox/parking-lot.md line 9 is not a `- ` bullet, so Archive never files it: Needs allowance for sudo, written as a paragraph.')) `
        'Doctor names a parking-lot paragraph by file and line'
    Expect-True ($strays.Stdout.Contains('.nightshift/inbox/snag-log.md line 7 is not a `- ` bullet, so Archive never files it: A finding written as a paragraph, open')) `
        'Doctor names a snag-log paragraph by file and line'
    Expect-True (([regex]::Matches($strays.Stdout, 'Archive never files it')).Count -eq 2) `
        'a header paragraph, a wrapped line and a bullet are never named'
    Expect-True ($strays.Stdout.Contains('[confirm] rewrite each inbox entry Doctor names as one `- ` bullet, keeping its text; Doctor does not edit the inbox')) `
        'unfileable inbox entries are a confirm action'
    Expect-True ((Get-TreeStamp $inboxSite) -eq $inboxBefore) 'Doctor leaves the inbox untouched'

    $rulesPath = Join-Path $ns 'rules.json'
    $rules = Get-Content -LiteralPath $rulesPath -Raw | ConvertFrom-Json
    $rules.revivalPrompt = ''
    $rules | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $rulesPath -Encoding utf8
    $emptyPrompt = Invoke-Doctor $root
    Expect-True ($emptyPrompt.ExitCode -eq 0) "empty revivalPrompt exits 0 (got $($emptyPrompt.ExitCode) $($emptyPrompt.Stderr))"
    Expect-True ($emptyPrompt.Stdout -match 'revivalPrompt is empty') `
        'empty revivalPrompt is a warning'
    Expect-True ($emptyPrompt.Stdout -match 'watchman will refuse to arm') `
        'empty revivalPrompt names the watchman refuse'

    $receiptsSite = $root + '-receipts'
    $receiptsNs = Join-Path $receiptsSite '.nightshift'
    $null = New-Item -ItemType Directory -Path $receiptsNs -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $receiptsNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $receiptsNs 'punch-list.md'),
        "## Items`n- [x] **2. done.**`n")
    $missingReceipt = Invoke-Doctor $receiptsSite
    Expect-True ($missingReceipt.ExitCode -eq 0) `
        "missing receipt doctor exits 0 (got $($missingReceipt.ExitCode) $($missingReceipt.Stderr))"
    Expect-True ($missingReceipt.Stdout -match 'completion record per-item receipt') `
        'Doctor names the per-item completion record'
    Expect-True ($missingReceipt.Stdout -match 'ticked items have no receipt text') `
        'Doctor warns when ticked items have no receipt text'
    Expect-True ($missingReceipt.Stdout -match 'write the missing receipts under .nightshift/receipts/') `
        'Doctor offers to write missing receipts'
    $null = New-Item -ItemType Directory -Path (Join-Path $receiptsNs 'receipts') -Force
    [IO.File]::WriteAllText((Join-Path (Join-Path $receiptsNs 'receipts') '2-done.md'),
        "# 2. done.`n`nThe work is done.`n")
    $haveReceipt = Invoke-Doctor $receiptsSite
    Expect-True ($haveReceipt.Stdout -notmatch 'ticked items have no receipt text') `
        'Doctor stops warning after the item receipt has model text'
    $offRules = Get-Content -LiteralPath (Join-Path $receiptsNs 'rules.json') -Raw | ConvertFrom-Json
    $offRules.receipts.enabled = $false
    $offRules | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath (Join-Path $receiptsNs 'rules.json') -Encoding utf8
    $offReceipts = Invoke-Doctor $receiptsSite
    Expect-True ($offReceipts.Stdout -match 'completion record none; the owner disabled receipts') `
        'disabled receipts stay a fact'
    Expect-True ($offReceipts.Stdout -notmatch 'ticked items have no receipt text') `
        'disabled receipts never warn about missing text'

    $clockout = $root + '-clockout'
    $clockNs = Join-Path $clockout '.nightshift'
    $null = New-Item -ItemType Directory -Path $clockNs -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $clockNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $clockNs 'punch-list.md'),
        "## Items`n- [ ] **1.**`n")
    [IO.File]::WriteAllText((Join-Path $clockNs '.shift-armed'), '')
    [IO.File]::WriteAllText((Join-Path $clockNs '.watch-reason'), "clock-out-failed`n`n")
    [IO.File]::WriteAllText((Join-Path $clockNs '.shift-lease'), "shift-session`ncodex`n2`n`n`n`n")
    $clockDoctor = Invoke-Doctor $clockout
    Expect-True ($clockDoctor.ExitCode -eq 0) `
        "clock-out-failed doctor exits 0 (got $($clockDoctor.ExitCode) $($clockDoctor.Stderr))"
    Expect-True ($clockDoctor.Stdout -match 'terminal clock-out failed without releasing the shift') `
        'Doctor names a failed terminal clock-out'
    Expect-True ($clockDoctor.Stdout -match 'process lease restored to the interactive shift; the recorded conversation can operate') `
        'Doctor says the recorded conversation can operate after restore'

    $deadHolder = $root + '-dead-holder'
    $deadHolderNs = Join-Path $deadHolder '.nightshift'
    $null = New-Item -ItemType Directory -Path $deadHolderNs -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $deadHolderNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $deadHolderNs 'punch-list.md'),
        "## Items`n- [ ] **1.**`n")
    [IO.File]::WriteAllText((Join-Path $deadHolderNs '.shift-armed'), '')
    # A real, live pid ($PID, this test process) whose birthday can never match the bogus
    # one on the lease - the same fixture technique run.ps1 uses to prove death.
    [IO.File]::WriteAllText((Join-Path $deadHolderNs '.shift-session'), "dead-recorded`n`n$PID`n`ncodex`n")
    [IO.File]::WriteAllText((Join-Path $deadHolderNs '.shift-lease'), "dead-recorded`ncodex`n2`nnonce1`n$PID`n2000-01-01`n")
    $deadHolderDoctor = Invoke-Doctor $deadHolder
    Expect-True ($deadHolderDoctor.ExitCode -eq 0) `
        "dead-holder doctor exits 0 (got $($deadHolderDoctor.ExitCode) $($deadHolderDoctor.Stderr))"
    Expect-True ($deadHolderDoctor.Stdout -match [regex]::Escape("lease held by a dead recovery attempt (generation 2, pid $PID); the recorded conversation reclaims it on its next tool call")) `
        "Doctor names a dead recovery attempt as reclaimable ($($deadHolderDoctor.Stdout))"
    Expect-True ($deadHolderDoctor.Stdout -notmatch 'recovery worker is alive') `
        'Doctor does not claim a dead recovery worker is alive'

    $notes = $root + '-notes'
    $null = New-Item -ItemType Directory -Path (Join-Path $notes '.nightshift') -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $notes '.nightshift/rules.json')
    $null = New-Item -ItemType Directory -Path (Join-Path $notes 'research') -Force
    [IO.File]::WriteAllText((Join-Path $notes 'research/topic.md'), "notes`n")
    $unset = Invoke-Doctor $notes
    Expect-True ($unset.ExitCode -eq 0) "unset notes doctor exits 0 (got $($unset.ExitCode) $($unset.Stderr))"
    Expect-True ($unset.Stdout -match 'work mode is unset; Setup would propose artifact') `
        'an unset notes folder warns that Setup would propose artifact'
    Expect-True ($unset.Stdout -match 'persist the proposed artifact mode with Setup; Doctor does not write work-mode') `
        'an unset notes folder offers Setup as a confirm action'

    $linkNotes = $root + '-mode-link'
    $linkNs = Join-Path $linkNotes '.nightshift'
    $null = New-Item -ItemType Directory -Path $linkNs, (Join-Path $linkNotes 'research') -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $linkNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $linkNotes 'research/topic.md'), "notes`n")
    $plant = Join-Path $linkNs 'mode-plant'
    [IO.File]::WriteAllText($plant, "artifact`n")
    $modeLink = Join-Path $linkNs 'work-mode'
    try {
        $null = New-Item -ItemType SymbolicLink -Path $modeLink -Target $plant -ErrorAction Stop
    }
    catch {
        if ($onWin32) {
            Write-Host 'skip symlink work-mode (cannot create)'
        }
        else {
            throw
        }
    }
    if (Test-Path -LiteralPath $modeLink) {
        $malformed = Invoke-Doctor $linkNotes
        Expect-True ($malformed.ExitCode -eq 0) `
            "symlink work-mode doctor exits 0 (got $($malformed.ExitCode) $($malformed.Stderr))"
        Expect-True ($malformed.Stdout -match 'work mode is malformed; treating the site as unusable until Setup rewrites it') `
            'a symlink work-mode is reported as malformed'
        Expect-True ($malformed.Stdout -notmatch 'work mode is unset; Setup would propose artifact') `
            'a symlink work-mode is not reported as unset'
        Expect-True ($malformed.Stdout -notmatch 'work mode artifact') `
            'a symlink work-mode does not report artifact'
    }

    $targetLink = $root + '-target-link'
    $otherTarget = $root + '-other-target'
    $null = New-Item -ItemType Directory -Path $targetLink, $otherTarget -Force
    foreach ($repo in @($targetLink, $otherTarget)) {
        & git -C $repo init --quiet
        if ($LASTEXITCODE -ne 0) { throw "git init failed in $repo" }
        & git -C $repo -c user.name=t -c user.email=t@example.com commit --allow-empty -q -m init
        if ($LASTEXITCODE -ne 0) { throw "git commit failed in $repo" }
    }
    $targetNs = Join-Path $targetLink '.nightshift'
    $null = New-Item -ItemType Directory -Path $targetNs -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $targetNs 'rules.json')
    $otherTop = (& git -C $otherTarget rev-parse --show-toplevel).Trim()
    $targetPlant = Join-Path $targetNs 'target-plant'
    [IO.File]::WriteAllText($targetPlant, "$otherTop`n")
    $workTargetLink = Join-Path $targetNs 'work-target'
    try {
        $null = New-Item -ItemType SymbolicLink -Path $workTargetLink -Target $targetPlant -ErrorAction Stop
    }
    catch {
        if ($onWin32) {
            Write-Host 'skip symlink work-target (cannot create)'
        }
        else {
            throw
        }
    }
    if (Test-Path -LiteralPath $workTargetLink) {
        $unreadable = Invoke-Doctor $targetLink
        Expect-True ($unreadable.ExitCode -eq 0) `
            "symlink work-target doctor exits 0 (got $($unreadable.ExitCode) $($unreadable.Stderr))"
        Expect-True ($unreadable.Stdout -match 'work target could not be resolved; treating workspace as the code root') `
            'a symlink work-target is reported as unresolved'
        Expect-True ($unreadable.Stdout -notmatch [regex]::Escape("work target $otherTop")) `
            'a symlink work-target does not report the planted path'
    }
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    if ($null -ne $notes) {
        Remove-Item -LiteralPath $notes -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($null -ne $clockout) {
        Remove-Item -LiteralPath $clockout -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($null -ne $receiptsSite) {
        Remove-Item -LiteralPath $receiptsSite -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($null -ne $inboxSite) {
        Remove-Item -LiteralPath $inboxSite -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($null -ne $linkNotes) {
        Remove-Item -LiteralPath $linkNotes -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($null -ne $targetLink) {
        Remove-Item -LiteralPath $targetLink -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($null -ne $otherTarget) {
        Remove-Item -LiteralPath $otherTarget -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# An armed shift with open work whose watchman is gone or stale is a warning, unless the owner
# switched the watchman off with watchMinutes 0.
$unwatched = Join-Path ([IO.Path]::GetTempPath()) ("ns-doctor-unwatched-" + [guid]::NewGuid().ToString('N'))
try {
    $unwatchedNs = Join-Path $unwatched '.nightshift'
    $null = New-Item -ItemType Directory -Path $unwatchedNs -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $unwatchedNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $unwatchedNs 'punch-list.md'), "## Items`n- [ ] **1. first.**`n")
    [IO.File]::WriteAllText((Join-Path $unwatchedNs '.shift-armed'), '')
    $none = Invoke-Doctor $unwatched
    Expect-True ($none.Stdout.Contains('shift is armed with open boxes and no watchman') -and $none.Stdout.Contains('watchman.log')) `
        "an armed shift with no watchman is flagged, pointing at the watchman output: $($none.Stdout)"
    # Doctor reports the askOwner setting as one fact, with its wait when on.
    Expect-True ($none.Stdout.Contains('askOwner off')) "askOwner is reported off by default: $($none.Stdout)"
    try {
        # The Claude Code phone settings are read from an empty config folder, never the real one.
        $phoneConfig = Join-Path $unwatched 'claude-config'
        $null = New-Item -ItemType Directory -Path $phoneConfig, (Join-Path $unwatched '.claude') -Force
        $env:CLAUDE_CONFIG_DIR = $phoneConfig
        $phoneOff = Invoke-Doctor $unwatched
        Expect-True (-not $phoneOff.Stdout.Contains('askOwner phone')) "askOwner off says nothing about the phone setup: $($phoneOff.Stdout)"
        $env:NIGHTSHIFT_ASK_OWNER = '1'
        $askOn = Invoke-Doctor $unwatched
        Expect-True ($askOn.Stdout.Contains('askOwner on (wait 10 min)')) "askOwner on reports its wait: $($askOn.Stdout)"
        Expect-True ($askOn.Stdout.Contains('askOwner phone (Claude Code): Remote Control is not set to connect at startup in ')) `
            "askOwner on names the missing Remote Control setting as a fact: $($askOn.Stdout)"
        [IO.File]::WriteAllText((Join-Path $phoneConfig 'settings.json'), "{`"remoteControlAtStartup`": true}`n")
        [IO.File]::WriteAllText((Join-Path $unwatched '.claude/settings.local.json'), "{`"agentPushNotifEnabled`": true}`n")
        $phoneSet = Invoke-Doctor $unwatched
        Expect-True ($phoneSet.Stdout.Contains('askOwner phone (Claude Code): Remote Control at startup and push notifications are set')) `
            "with both settings in place the fact says so: $($phoneSet.Stdout)"
        # A shift that recorded another host gets no Claude Code phone facts; a recorded Claude Code
        # shift still does.
        $phoneSession = Join-Path $unwatchedNs '.shift-session'
        foreach ($otherHost in @('codex', 'cursor')) {
            [IO.File]::WriteAllText($phoneSession, "sid`n`n`n`n$otherHost`n")
            $phoneOther = Invoke-Doctor $unwatched
            Expect-True ($phoneOther.Stdout.Contains('askOwner on (wait 10 min)') -and -not $phoneOther.Stdout.Contains('askOwner phone')) `
                "a shift recorded on $otherHost says nothing about the Claude Code phone setup: $($phoneOther.Stdout)"
        }
        [IO.File]::WriteAllText($phoneSession, "sid`n`n`n`nclaude`n")
        $phoneClaude = Invoke-Doctor $unwatched
        Expect-True ($phoneClaude.Stdout.Contains('askOwner phone (Claude Code): Remote Control at startup and push notifications are set')) `
            "a shift recorded on Claude Code still gets the phone fact: $($phoneClaude.Stdout)"
        Remove-Item -LiteralPath $phoneSession -Force
    }
    finally {
        Remove-Item Env:NIGHTSHIFT_ASK_OWNER, Env:CLAUDE_CONFIG_DIR -ErrorAction SilentlyContinue
    }
    [IO.File]::WriteAllText((Join-Path $unwatchedNs '.watchman'), "99999`n")
    $stale = Invoke-Doctor $unwatched
    Expect-True ($stale.Stdout.Contains('watchman pid 99999 is stale') -and $stale.Stdout.Contains('shift is armed with open boxes and no watchman')) `
        "a stale watchman pid is the same gap: $($stale.Stdout)"
    $rules = Get-Content -LiteralPath (Join-Path $unwatchedNs 'rules.json') -Raw | ConvertFrom-Json
    $rules.watchMinutes = 0
    [IO.File]::WriteAllText((Join-Path $unwatchedNs 'rules.json'), ($rules | ConvertTo-Json -Depth 20))
    $off = Invoke-Doctor $unwatched
    Expect-True (-not $off.Stdout.Contains('no watchman')) "watchMinutes 0 flags nothing: $($off.Stdout)"
}
finally {
    Remove-Item -LiteralPath $unwatched -Recurse -Force -ErrorAction SilentlyContinue
}

# A project hooks file that repeats the installed plugin is named, and only then.
$hooksCase = Join-Path ([IO.Path]::GetTempPath()) ("ns-doctor-cursor-hooks-" + [guid]::NewGuid().ToString('N'))
$savedProfile = [string]$env:USERPROFILE
$savedHomeEnv = [string]$env:HOME
try {
    $fakeHome = Join-Path $hooksCase 'home'
    $plugin = Join-Path $fakeHome '.cursor/plugins/cache/acme/nightshift/deadbeef'
    $null = New-Item -ItemType Directory -Path (Join-Path $plugin '.cursor-plugin') -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $plugin 'runtime/cursor') -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $plugin 'lib') -Force
    [IO.File]::WriteAllText((Join-Path $plugin '.cursor-plugin/plugin.json'), "{`n  `"name`": `"nightshift`",`n  `"version`": `"0.0.0`"`n}`n")
    foreach ($rel in @('runtime/cursor/watchman.sh', 'lib/lib.sh', 'lib/policy-emit.jq', 'lib/rules-read.awk')) {
        [IO.File]::WriteAllText((Join-Path $plugin $rel), '')
    }
    $site = Join-Path $hooksCase 'site'
    $siteNs = Join-Path $site '.nightshift'
    $null = New-Item -ItemType Directory -Path $siteNs -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $site '.cursor') -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $siteNs 'rules.json')
    $hooksFile = Join-Path $site '.cursor/hooks.json'
    [IO.File]::WriteAllText($hooksFile, '{"version":1,"hooks":{"preToolUse":[{"command":"${CURSOR_PLUGIN_ROOT}/hooks/cursor/hardhat.sh"}]}}')
    $env:USERPROFILE = $fakeHome
    $env:HOME = $fakeHome
    $dup = Invoke-Doctor $site
    Expect-True ($dup.ExitCode -eq 0 -and $dup.Stdout.Contains("points at Nightshift's hook scripts while the Cursor plugin is installed") -and $dup.Stdout.Contains($hooksFile) -and $dup.Stdout.Contains('Doctor does not delete the file')) `
        "a project hooks file that repeats the installed plugin is named: $($dup.Stdout)"
    [IO.File]::WriteAllText($hooksFile, '{"version":1,"hooks":{"afterFileEdit":[{"command":".cursor/hooks/format.sh"}]}}')
    $other = Invoke-Doctor $site
    Expect-True ($other.ExitCode -eq 0 -and -not $other.Stdout.Contains("points at Nightshift's hook scripts")) `
        "an unrelated project hooks file stays quiet: $($other.Stdout)"
    $env:USERPROFILE = Join-Path $hooksCase 'empty-home'
    $env:HOME = $env:USERPROFILE
    [IO.File]::WriteAllText($hooksFile, '{"version":1,"hooks":{"preToolUse":[{"command":"${CURSOR_PLUGIN_ROOT}/hooks/cursor/pulse.sh"}]}}')
    $absent = Invoke-Doctor $site
    Expect-True ($absent.ExitCode -eq 0 -and -not $absent.Stdout.Contains("points at Nightshift's hook scripts")) `
        "no warning when the Cursor plugin is not installed: $($absent.Stdout)"
}
finally {
    if ([string]::IsNullOrEmpty($savedProfile)) { Remove-Item Env:USERPROFILE -ErrorAction SilentlyContinue } else { $env:USERPROFILE = $savedProfile }
    if ([string]::IsNullOrEmpty($savedHomeEnv)) { Remove-Item Env:HOME -ErrorAction SilentlyContinue } else { $env:HOME = $savedHomeEnv }
    Remove-Item -LiteralPath $hooksCase -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "doctor-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'doctor-logic passed'
exit 0
