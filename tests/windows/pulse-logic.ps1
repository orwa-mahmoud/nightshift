# Portable PowerShell coverage for receipt-duty injection.
# Run: pwsh -File tests/windows/pulse-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$dash = [string][char]0x2014

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ("ns-pulse-logic-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
try {
    $w = Join-Path $root 'start'
    $ns = Join-Path $w '.nightshift'
    $null = New-Item -ItemType Directory -Path $ns -Force
    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'), "## Items`n- [ ] **36. First of the replay.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $ns '.shift-armed'), '', $utf8)
    $first = Get-NSPulseReceiptsNotice $ns $w
    Expect-True ($first.Contains("receipts: item 36. First of the replay. started $dash open .nightshift/receipts/36-first-of-the-replay.md")) `
        'item-start injection fires once'
    $again = Get-NSPulseReceiptsNotice $ns $w
    Expect-True (-not $again.Contains('started ')) 'a second pulse on the same item does not restart it'
    Expect-True (-not $first.Contains('contract allows helpers')) 'a contract without a helper line is not told about helpers'

    # A contract that allows helpers says so at every item start.
    $hw = Join-Path $root 'helpers'
    $hns = Join-Path $hw '.nightshift'
    $null = New-Item -ItemType Directory -Path $hns -Force
    [IO.File]::WriteAllText((Join-Path $hns 'punch-list.md'), "# Punch List`n`n## Contract`n`n- Use at most one helper.`n`n## Items`n- [ ] **1. First.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $hns '.shift-armed'), '', $utf8)
    $helperNotice = Get-NSPulseReceiptsNotice $hns $hw
    Expect-True ($helperNotice.Contains('the contract allows helpers: before you start it, hand any open item that touches other files and needs nothing from this one to a helper with `ns start-helper --item <id> --host <host>`')) "the helper line reaches the item start: $helperNotice"

    # An item that says it comes after others is reminded at its start of what is still open, and
    # still starts; an item with no order line gets no reminder.
    $ow = Join-Path $root 'order'
    $ons = Join-Path $ow '.nightshift'
    $null = New-Item -ItemType Directory -Path $ons -Force
    [IO.File]::WriteAllText((Join-Path $ons 'punch-list.md'), "# Punch List`n`n## Items`n- [ ] **5. Build on it.**`n  - Work this item after item 3, once its schema lands.`n- [ ] **3. Base.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $ons '.shift-armed'), '', $utf8)
    $orderNotice = Get-NSPulseReceiptsNotice $ons $ow
    Expect-True ($orderNotice.Contains("receipts: item 5. Build on it. started $dash")) "the item still starts: $orderNotice"
    Expect-True ($orderNotice.Contains("order: this item says `"Work this item after item 3, once its schema lands.`" $dash item 3 is still open.")) "the order reminder: $orderNotice"
    [IO.File]::WriteAllText((Join-Path $ons 'punch-list.md'), "# Punch List`n`n## Items`n- [ ] **5. Build on it.**`n  - Work this item after item 3, once its schema lands.`n- [x] **3. Base.**`n", $utf8)
    Expect-True ((Get-NSItemOrderNotice (Join-Path $ons 'punch-list.md') '5. Build on it.').EndsWith("$dash it is ticked.")) 'once item 3 is ticked the reminder says so'
    Expect-True ((Get-NSItemOrderNotice (Join-Path $ons 'punch-list.md') '3. Base.') -ceq '') 'an item with no order line gets no reminder'

    # In a Cursor session the Claude copy's pulse records nothing, and the Cursor copy's records the turn.
    $pulseScript = Join-Path $repository 'plugins/nightshift/hooks/windows/pulse.ps1'
    $hostExecutable = (Get-Process -Id $PID).Path
    $oneCopy = Join-Path $root 'one-copy'
    $oneNs = Join-Path $oneCopy '.nightshift'
    $null = New-Item -ItemType Directory -Path $oneNs -Force
    [IO.File]::WriteAllText((Join-Path $oneNs 'punch-list.md'), "## Items`n- [ ] **1. first.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $oneNs '.shift-armed'), '', $utf8)
    [IO.File]::WriteAllText((Join-Path $oneNs '.shift-session'), "conv-1`n`n`n`ncursor`n", $utf8)
    $cursorTranscript = Join-Path $root 'home/.cursor/projects/w/agent-transcripts/conv-1.jsonl'
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $cursorTranscript) -Force
    Copy-Item -LiteralPath (Join-Path $repository 'tests/fixtures/usage/claude-multiline.jsonl') -Destination $cursorTranscript
    $claudePayload = (@{ session_id = 'conv-1'; transcript_path = $cursorTranscript; cwd = $oneCopy; tool_name = 'Bash' } | ConvertTo-Json -Compress)
    $env:CLAUDE_PROJECT_DIR = $oneCopy
    $null = $claudePayload | & $hostExecutable -NoProfile -NonInteractive -File $pulseScript -HostName claude
    Remove-Item Env:CLAUDE_PROJECT_DIR
    $oneUsage = Get-NSUsageDir $oneNs
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $oneUsage 'marks.tsv'))) 'the Claude copy writes no mark in a Cursor session'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $oneUsage 'segments.tsv'))) 'the Claude copy writes no reading in a Cursor session'
    $cursorPayload = (@{ conversation_id = 'conv-1'; generation_id = 'g1'; cwd = $oneCopy; input_tokens = 700; output_tokens = 30 } | ConvertTo-Json -Compress)
    $env:CURSOR_PROJECT_DIR = $oneCopy
    $null = $cursorPayload | & $hostExecutable -NoProfile -NonInteractive -File $pulseScript -HostName cursor
    Remove-Item Env:CURSOR_PROJECT_DIR
    Expect-True ((Get-NSUsageTotal $oneNs) -ceq 'input=700,output=30') "the Cursor copy records its turn ($(Get-NSUsageTotal $oneNs))"

    # A recorded worker that no revival ran leaves the origin tab the shift's pulse; one that ran takes it.
    $workerWs = Join-Path $root 'worker'
    $workerNs = Join-Path $workerWs '.nightshift'
    $null = New-Item -ItemType Directory -Path $workerNs -Force
    [IO.File]::WriteAllText((Join-Path $workerNs 'punch-list.md'), "## Items`n- [ ] **1. first.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $workerNs '.shift-armed'), '', $utf8)
    [IO.File]::WriteAllText((Join-Path $workerNs '.shift-session'), "origin-ide`n`n`n`ncursor`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $workerNs '.shift-worker'), "never-ran-worker`n", $utf8)
    $workerPulse = Get-NSLayoutPath $workerNs 'pulse'
    $originPayload = (@{ conversation_id = 'origin-ide'; cwd = $workerWs; tool_name = 'Read' } | ConvertTo-Json -Compress)
    $env:CURSOR_PROJECT_DIR = $workerWs
    $null = $originPayload | & $hostExecutable -NoProfile -NonInteractive -File $pulseScript -HostName cursor
    Expect-True ((Test-Path -LiteralPath $workerPulse) -and ([IO.File]::ReadAllText($workerPulse) -match ' origin-ide')) `
        'the origin tab keeps the pulse while the recorded worker never ran'
    Remove-Item -LiteralPath $workerPulse -Force
    [IO.File]::WriteAllText((Join-Path $workerNs '.shift-lease'), "origin-ide`ncursor`n2`ncursor.2.1.1.1`n$PID`n`n", $utf8)
    $null = $originPayload | & $hostExecutable -NoProfile -NonInteractive -File $pulseScript -HostName cursor
    Expect-True (-not (Test-Path -LiteralPath $workerPulse)) 'the origin tab stops pulsing once a live revival holds the worker'
    $dead = Start-Process -FilePath $hostExecutable -ArgumentList '-NoProfile','-NonInteractive','-Command','exit 0' -PassThru -Wait
    [IO.File]::WriteAllText((Join-Path $workerNs '.shift-lease'), "origin-ide`ncursor`n3`ncursor.3.1.1.1`n$($dead.Id)`n`n", $utf8)
    $null = $originPayload | & $hostExecutable -NoProfile -NonInteractive -File $pulseScript -HostName cursor
    Expect-True ((Test-Path -LiteralPath $workerPulse) -and ([IO.File]::ReadAllText($workerPulse) -match ' origin-ide')) `
        'the origin tab keeps the pulse when the revival exited without moving the shift'
    Remove-Item -LiteralPath $workerPulse -Force
    [IO.File]::WriteAllText((Join-Path $workerNs 'punch-list.md'), "## Items`n- [x] **1. first.**`n- [ ] **2. second.**`n", $utf8)
    $null = $originPayload | & $hostExecutable -NoProfile -NonInteractive -File $pulseScript -HostName cursor
    Remove-Item Env:CURSOR_PROJECT_DIR
    Expect-True (-not (Test-Path -LiteralPath $workerPulse)) 'the origin tab stops pulsing once a revival ticked an item and exited'

    $tickWs = Join-Path $root 'tick'
    $tickNs = Join-Path $tickWs '.nightshift'
    $null = New-Item -ItemType Directory -Path $tickNs -Force
    [IO.File]::WriteAllText((Join-Path $tickNs 'punch-list.md'), "## Items`n- [ ] **36. First of the replay.**`n- [ ] **37. Second of the replay.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $tickNs '.shift-armed'), '', $utf8)
    $null = Get-NSPulseReceiptsNotice $tickNs $tickWs
    [IO.File]::WriteAllText((Join-Path $tickNs 'punch-list.md'), "## Items`n- [x] **36. First of the replay.**`n- [ ] **37. Second of the replay.**`n", $utf8)
    $ticked = Get-NSPulseReceiptsNotice $tickNs $tickWs
    Expect-True ($ticked.Contains("receipts: item 36. First of the replay. is ticked $dash write its closing paragraph in .nightshift/receipts/36-first-of-the-replay.md now, before starting the next item.")) `
        'tick injection names the newly ticked item and file'

    $off = Join-Path $root 'off'
    $offNs = Join-Path $off '.nightshift'
    $null = New-Item -ItemType Directory -Path $offNs -Force
    [IO.File]::WriteAllText((Join-Path $offNs 'punch-list.md'), "## Items`n- [ ] **36. First of the replay.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $offNs '.shift-armed'), '', $utf8)
    [IO.File]::WriteAllText((Join-Path $offNs 'rules.json'), '{"receipts":{"enabled":false}}', $utf8)
    Expect-True ([string]::IsNullOrEmpty((Get-NSPulseReceiptsNotice $offNs $off))) `
        'no injection when receipts.enabled is false'

    $miss = Join-Path $root 'missing'
    $missNs = Join-Path $miss '.nightshift'
    $null = New-Item -ItemType Directory -Path (Join-Path $missNs 'receipts') -Force
    Copy-Item -LiteralPath (Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json') `
        -Destination (Join-Path $missNs 'rules.json')
    [IO.File]::WriteAllText((Join-Path $missNs 'punch-list.md'), "## Items`n- [x] **36. First of the replay.**`n- [x] **37. Second of the replay.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $missNs 'receipts/36-first-of-the-replay.md'), "# 36.`n`n**Usage:** input 1`n**Duration:** 1m`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $missNs 'receipts/37-second-of-the-replay.md'), "# 37.`n`nWrote the closing paragraph.`n", $utf8)
    Expect-True ((Get-NSGateReceiptsMissingNote $miss) -ceq 'Receipts missing model text: 36') `
        'clock-out lists receipts missing model text'

    $stale = Join-Path $root 'stale'
    $staleNs = Join-Path $stale '.nightshift'
    $null = New-Item -ItemType Directory -Path (Join-Path $staleNs 'usage') -Force
    [IO.File]::WriteAllText((Join-Path $staleNs 'punch-list.md'), "## Items`n- [x] **37. Second of the replay.**`n- [ ] **38. Third of the replay.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $staleNs '.shift-armed'), '', $utf8)
    $old = (Get-NSUnixTime) - (25 * 60)
    [IO.File]::WriteAllText((Join-Path $staleNs 'usage/marks.tsv'), "$old`tarm`t`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $staleNs '.receipt-due'),
        "receipts: progress update due for 37. Second of the replay. $dash refresh the progress paragraph in .nightshift/receipts/37-second-of-the-replay.md: where it stands, what is left.",
        $utf8)
    $cadence = Get-NSPulseReportDue $staleNs $stale
    Expect-True ($cadence.Contains('progress update due for 38. Third of the replay.')) `
        'a stale marker naming 37 with 38 active produces a message naming 38'

    $quiet = Join-Path $root 'stale-quiet'
    $quietNs = Join-Path $quiet '.nightshift'
    $null = New-Item -ItemType Directory -Path (Join-Path $quietNs 'usage') -Force
    [IO.File]::WriteAllText((Join-Path $quietNs 'punch-list.md'), "## Items`n- [x] **37. Second of the replay.**`n- [ ] **38. Third of the replay.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $quietNs '.shift-armed'), '', $utf8)
    [IO.File]::WriteAllText((Join-Path $quietNs 'usage/marks.tsv'), "$((Get-NSUnixTime) - 60)`ttick`t`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $quietNs '.receipt-due'),
        "receipts: progress update due for 37. Second of the replay. $dash refresh the progress paragraph in .nightshift/receipts/37-second-of-the-replay.md: where it stands, what is left.",
        $utf8)
    Expect-True ([string]::IsNullOrEmpty((Get-NSPulseReportDue $quietNs $quiet))) `
        'a stale marker for another item is not rewritten when nothing is due'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $quietNs '.receipt-due'))) `
        'a stale marker for another item is dropped'

    $answer = Join-Path $root 'answered'
    $answerNs = Join-Path $answer '.nightshift'
    $null = New-Item -ItemType Directory -Path (Join-Path $answerNs 'usage') -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $answerNs 'receipts') -Force
    [IO.File]::WriteAllText((Join-Path $answerNs 'punch-list.md'), "## Items`n- [ ] **P01 - open.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $answerNs '.shift-armed'), '', $utf8)
    $receipt = Join-Path $answerNs 'receipts/P01.md'
    [IO.File]::WriteAllText($receipt, "# P01`n`nWhere it has got to.`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $answerNs 'usage/marks.tsv'), "$((Get-NSUnixTime) - (25 * 60))`tarm`t`n", $utf8)
    $standing = Get-NSPulseReportDue $answerNs $answer
    Expect-True ($standing.Contains('progress update due for P01')) 'an overdue item gets the progress notice'
    Expect-True ((Get-NSPulseReportDue $answerNs $answer) -ceq $standing) 'the notice stands until the receipt changes'
    [IO.File]::WriteAllText($receipt, "# P01`n`nWhere it has got to, updated.`n", $utf8)
    Expect-True ([string]::IsNullOrEmpty((Get-NSPulseReportDue $answerNs $answer))) `
        'refreshing the receipt answers the standing notice'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $answerNs '.receipt-due'))) `
        'the answered notice leaves no marker'
    Expect-True (-not (Test-NSUsageProgressDue $answer 'P01')) 'the refresh restarts the cadence window'
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

# A message to one run reaches that run's worker at its next tool call, whole, and only once.
$messages = Join-Path ([IO.Path]::GetTempPath()) ("ns-pulse-messages-" + [guid]::NewGuid().ToString('N'))
$savedRun = $env:NIGHTSHIFT_RUN
$env:NIGHTSHIFT_RUN = $null
try {
    $mns = Join-Path $messages '.nightshift'
    $null = New-Item -ItemType Directory -Path $mns -Force
    [IO.File]::WriteAllText((Join-Path $mns 'state-version'), "3`n", $utf8)
    foreach ($run in @('a', 'b')) {
        $null = New-Item -ItemType Directory -Path (Join-Path $mns "runs/$run/run") -Force
        [IO.File]::WriteAllText((Join-Path $mns "runs/$run/punch-list.md"), "## Items`n- [ ] **1. $run first.**`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $mns "runs/$run/run/.shift-armed"), '', $utf8)
        [IO.File]::WriteAllText((Join-Path $mns "runs/$run/run/.shift-session"), "sid-$run`n`n`n`nclaude`n", $utf8)
    }
    $hostExe = (Get-Process -Id $PID).Path
    $pulseHook = Join-Path $repository 'plugins/nightshift/hooks/windows/pulse.ps1'
    $send = Join-Path $repository 'plugins/nightshift/runtime/windows/send-message.ps1'
    # Multiline Arabic text with quotes, a backtick and a dollar sign, decoded from UTF-8 so the script
    # itself stays ASCII for Windows PowerShell 5.1.
    $text = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('2LPYpNin2YQ6INmH2YQgItin2YTZhdmE2YEiINis2KfZh9iy2J8K2LPYt9ixINir2KfZhtmNINmF2LkgJ9in2YLYqtio2KfYsycg2YggYGNvZGVgICRIT01FCgogIGluZGVudGVkIGxpbmU='))
    # On stdin, as UTF-8: Windows PowerShell 5.1 does not escape quotes inside a native argument.
    $previousPipeEncoding = $OutputEncoding
    $OutputEncoding = New-Object Text.UTF8Encoding($false)
    try { $sent = $text | & $hostExe -NoProfile -NonInteractive -File $send -Project $messages -Run b }
    finally { $OutputEncoding = $previousPipeEncoding }
    Expect-True ($LASTEXITCODE -eq 0) "send-message: $sent"
    function Get-PulseContext {
        param([string]$SessionId)
        $env:CLAUDE_PROJECT_DIR = $messages
        # The hook writes UTF-8, as the host reads it; this process decodes the same way.
        $previousEncoding = [Console]::OutputEncoding
        [Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)
        try {
            $payload = (@{ session_id = $SessionId; transcript_path = ''; cwd = $messages; tool_name = 'Bash' } | ConvertTo-Json -Compress)
            $out = ($payload | & $hostExe -NoProfile -NonInteractive -File $pulseHook -HostName claude) -join "`n"
            if ([string]::IsNullOrWhiteSpace($out)) { return '' }
            return [string](($out | ConvertFrom-Json).hookSpecificOutput.additionalContext)
        }
        finally {
            [Console]::OutputEncoding = $previousEncoding
            Remove-Item Env:CLAUDE_PROJECT_DIR -ErrorAction SilentlyContinue
        }
    }
    Expect-True (-not (Get-PulseContext 'sid-a').Contains($text)) "the other run's worker never sees it"
    $context = Get-PulseContext 'sid-b'
    Expect-True ($context.Contains($text)) "the named run's worker sees the message whole: $context"
    Expect-True (-not (Get-PulseContext 'sid-b').Contains($text)) 'the message is not shown again'
    Add-NSMessage -NightshiftDir $mns -Author Worker -Text 'the answer'
    Expect-True (-not (Get-PulseContext 'sid-b').Contains('the answer')) "the worker's reply is not shown back"
    $file = [IO.File]::ReadAllText((Join-Path $mns 'runs/b/inbox/messages.md'), $utf8)
    Expect-True ($file.Contains($text)) 'the file keeps the message exactly'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $mns 'runs/a/inbox/messages.md'))) 'the other run has no messages'
}
finally {
    $env:NIGHTSHIFT_RUN = $savedRun
    Remove-Item -LiteralPath $messages -Recurse -Force -ErrorAction SilentlyContinue
}

# The askOwner setting: off and 10 minutes by default, the file turns it on, the session overrides win.
$ask = Join-Path ([IO.Path]::GetTempPath()) ("ns-pulse-ask-" + [guid]::NewGuid().ToString('N'))
$askNs = Join-Path $ask '.nightshift'
$askRules = Join-Path $askNs 'rules.json'
$askTemplate = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$env:NIGHTSHIFT_ASK_OWNER = $null
$env:NIGHTSHIFT_ASK_OWNER_WAIT = $null
try {
    $null = New-Item -ItemType Directory -Path $askNs -Force
    [IO.File]::WriteAllText((Join-Path $askNs '.shift-armed'), '', $utf8)
    Copy-Item -LiteralPath $askTemplate -Destination $askRules
    Expect-True (-not (Test-NSAskOwnerEnabled -Workspace $ask)) 'askOwner is off in the shipped template'
    Expect-True ((Get-NSAskOwnerWaitMinutes -Workspace $ask) -eq 10) 'askOwner waits 10 minutes in the shipped template'

    $rules = Get-Content -LiteralPath $askRules -Raw | ConvertFrom-Json
    $rules.askOwner.enabled = $true
    [IO.File]::WriteAllText($askRules, ($rules | ConvertTo-Json -Depth 20), $utf8)
    Expect-True (Test-NSAskOwnerEnabled -Workspace $ask) 'the file turns askOwner on'
    $env:NIGHTSHIFT_ASK_OWNER = '0'
    Expect-True (-not (Test-NSAskOwnerEnabled -Workspace $ask)) 'NIGHTSHIFT_ASK_OWNER=0 beats a file that turns it on'

    Copy-Item -LiteralPath $askTemplate -Destination $askRules -Force
    $env:NIGHTSHIFT_ASK_OWNER = '1'
    Expect-True (Test-NSAskOwnerEnabled -Workspace $ask) 'NIGHTSHIFT_ASK_OWNER=1 beats a file that says false'
    $env:NIGHTSHIFT_ASK_OWNER = $null

    $env:NIGHTSHIFT_ASK_OWNER_WAIT = '3'
    Expect-True ((Get-NSAskOwnerWaitMinutes -Workspace $ask) -eq 3) 'NIGHTSHIFT_ASK_OWNER_WAIT=3 gives 3 minutes'
    $env:NIGHTSHIFT_ASK_OWNER_WAIT = 'soon'
    Expect-True ((Get-NSAskOwnerWaitMinutes -Workspace $ask) -eq 10) 'NIGHTSHIFT_ASK_OWNER_WAIT=soon falls back to 10'
    $env:NIGHTSHIFT_ASK_OWNER_WAIT = $null

    $rules = Get-Content -LiteralPath $askTemplate -Raw | ConvertFrom-Json
    $rules.PSObject.Properties.Remove('askOwner')
    [IO.File]::WriteAllText($askRules, ($rules | ConvertTo-Json -Depth 20), $utf8)
    Expect-True (-not (Test-NSAskOwnerEnabled -Workspace $ask)) 'a rules file without askOwner is off'
    Expect-True ((Get-NSAskOwnerWaitMinutes -Workspace $ask) -eq 10) 'a rules file without askOwner waits 10 minutes'
}
finally {
    $env:NIGHTSHIFT_ASK_OWNER = $null
    $env:NIGHTSHIFT_ASK_OWNER_WAIT = $null
    Remove-Item -LiteralPath $ask -Recurse -Force -ErrorAction SilentlyContinue
}

# The deadline, in the pulse: a parking-lot entry waiting for the owner is timed from the pulse that
# first sees it, and once the wait is over the pulse says so, once.
$deadline = Join-Path ([IO.Path]::GetTempPath()) ("ns-pulse-deadline-" + [guid]::NewGuid().ToString('N'))
$askQ = 'Use soft-delete for accounts?'
$askDue = "No reply from the owner on '$askQ' after 10 minutes. Apply your default and close the entry with the no-reply note."
$askNote = 'Sent you a notification in the app and waited 10 minutes; no reply, so I went with the default.'
$savedRun = $env:NIGHTSHIFT_RUN
$env:NIGHTSHIFT_RUN = $null
$env:NIGHTSHIFT_ASK_OWNER = $null
$env:NIGHTSHIFT_ASK_OWNER_WAIT = $null

# New-AskSite <name> <on> - an armed site with the shipped rules, askOwner turned on or left off.
function New-AskSite {
    param([string]$Name, [bool]$On)
    $site = Join-Path $deadline $Name
    $siteNs = Join-Path $site '.nightshift'
    $null = New-Item -ItemType Directory -Path $siteNs -Force
    [IO.File]::WriteAllText((Join-Path $siteNs '.shift-armed'), '', $utf8)
    $siteRules = Get-Content -LiteralPath $askTemplate -Raw | ConvertFrom-Json
    $siteRules.askOwner.enabled = $On
    [IO.File]::WriteAllText((Join-Path $siteNs 'rules.json'), ($siteRules | ConvertTo-Json -Depth 20), $utf8)
    return $site
}
# Add-AskEntry <site> <question> - one waiting entry below the rule.
function Add-AskEntry {
    param([string]$Site, [string]$Question)
    $lot = Get-NSLayoutPath (Join-Path $Site '.nightshift') 'parking-lot'
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $lot) -Force
    if (-not (Test-Path -LiteralPath $lot -PathType Leaf)) { [IO.File]::WriteAllText($lot, "# Parking Lot`n`n---`n`n", $utf8) }
    $line = '- ' + $Question + ' ' + [char]0x00B7 + ' default: soft-delete with 30-day purge ' + [char]0x00B7 + ' waiting for owner ' + [char]0x00B7 + " 2026-12-04`n"
    [IO.File]::AppendAllText($lot, $line, $utf8)
}
# Get-AskNotice <site> - the pulse's ask-owner notice for the site.
function Get-AskNotice {
    param([string]$Site)
    return [string](Get-NSAskOwnerNotice -NightshiftDir (Join-Path $Site '.nightshift') -Workspace $Site)
}
# Get-AskSeen <site> - the ask-owner-seen state path.
function Get-AskSeen {
    param([string]$Site)
    return (Get-NSLayoutPath (Join-Path $Site '.nightshift') 'ask-owner-seen')
}
# Step-AskAge <site> <seconds> - move every first-seen time back, by rewriting the first field.
function Step-AskAge {
    param([string]$Site, [long]$Seconds)
    $seen = Get-AskSeen $Site
    $aged = foreach ($row in [IO.File]::ReadAllLines($seen, $utf8)) {
        $tab = $row.IndexOf([char]9)
        ([string]([long]$row.Substring(0, $tab) - $Seconds)) + $row.Substring($tab)
    }
    [IO.File]::WriteAllLines($seen, [string[]]@($aged), $utf8)
}

try {
    $null = New-Item -ItemType Directory -Path $deadline -Force

    # Off: a waiting entry is not timed and no state file is written.
    $s = New-AskSite 'off' $false
    Add-AskEntry $s $askQ
    Expect-True ((Get-AskNotice $s) -ceq '') 'askOwner off: no notice'
    Expect-True (-not (Test-Path -LiteralPath (Get-AskSeen $s))) 'askOwner off: no state file'

    # On: the first pulse records the entry and says nothing.
    $s = New-AskSite 'first' $true
    Add-AskEntry $s $askQ
    Expect-True ((Get-AskNotice $s) -ceq '') 'the first pulse says nothing'
    $seenRows = @([IO.File]::ReadAllLines((Get-AskSeen $s), $utf8))
    Expect-True ($seenRows.Length -eq 1 -and $seenRows[0] -cmatch ('^[0-9]+\twaiting\t' + [regex]::Escape($askQ) + '$')) `
        "the first pulse records one waiting row: $($seenRows -join '|')"

    # Aged past the wait: the notice names the question, once.
    $s = New-AskSite 'due' $true
    Add-AskEntry $s $askQ
    $null = Get-AskNotice $s
    Step-AskAge $s 600
    $got = Get-AskNotice $s
    Expect-True ($got -ceq $askDue) "after the wait the notice names the question: $got"
    Expect-True ((Get-AskNotice $s) -ceq '') 'the notice is given once'

    # The marker replaced by the no-reply note: the row goes, and the entry is still open.
    $s = New-AskSite 'gone' $true
    Add-AskEntry $s $askQ
    $null = Get-AskNotice $s
    $lot = Get-NSLayoutPath (Join-Path $s '.nightshift') 'parking-lot'
    [IO.File]::WriteAllText($lot, ([IO.File]::ReadAllText($lot, $utf8).Replace('waiting for owner', $askNote)), $utf8)
    Expect-True ((Get-AskNotice $s) -ceq '') 'a question without its marker gives no notice'
    $seen = Get-AskSeen $s
    Expect-True (-not (Test-Path -LiteralPath $seen) -or -not ([IO.File]::ReadAllText($seen, $utf8).Contains($askQ))) `
        'a question without its marker is forgotten'
    $entryText = (@([IO.File]::ReadAllLines($lot, $utf8)) | Where-Object { $_.StartsWith('- ') }) -join "`n"
    Expect-True (-not (Test-NSReviewHandled $entryText)) 'the no-reply note leaves the entry open'

    # An answered entry is forgotten even with the marker still on it.
    $s = New-AskSite 'answered' $true
    Add-AskEntry $s $askQ
    $null = Get-AskNotice $s
    $lot = Get-NSLayoutPath (Join-Path $s '.nightshift') 'parking-lot'
    $answered = foreach ($row in [IO.File]::ReadAllLines($lot, $utf8)) {
        if ($row.StartsWith('- ')) { $row + ' ' + [char]0x00B7 + ' answered by owner: hard-delete' } else { $row }
    }
    [IO.File]::WriteAllLines($lot, [string[]]@($answered), $utf8)
    Step-AskAge $s 600
    Expect-True ((Get-AskNotice $s) -ceq '') 'an answered entry gives no notice'
    $seen = Get-AskSeen $s
    Expect-True (-not (Test-Path -LiteralPath $seen) -or -not ([IO.File]::ReadAllText($seen, $utf8).Contains($askQ))) `
        'an answered entry is forgotten'

    # The marker on a wrapped line is timed.
    $s = New-AskSite 'wrapped' $true
    $lot = Get-NSLayoutPath (Join-Path $s '.nightshift') 'parking-lot'
    [IO.File]::WriteAllText($lot, ("# Parking Lot`n`n---`n`n- Keep the owner's legacy ids?`n  " + [char]0x00B7 + ' waiting for owner ' + [char]0x00B7 + " 2026-12-04`n"), $utf8)
    $null = Get-AskNotice $s
    Step-AskAge $s 600
    $got = Get-AskNotice $s
    Expect-True ($got -ceq "No reply from the owner on 'Keep the owner's legacy ids?' after 10 minutes. Apply your default and close the entry with the no-reply note.") `
        "the marker on a wrapped line is timed: $got"

    # A CRLF parking lot is timed, and no carriage return reaches the notice.
    $s = New-AskSite 'crlf' $true
    $lot = Get-NSLayoutPath (Join-Path $s '.nightshift') 'parking-lot'
    [IO.File]::WriteAllText($lot, ("# Parking Lot`r`n`r`n---`r`n`r`n- $askQ " + [char]0x00B7 + ' default: soft-delete ' + [char]0x00B7 + ' waiting for owner ' + [char]0x00B7 + " 2026-12-04`r`n"), $utf8)
    $null = Get-AskNotice $s
    Step-AskAge $s 600
    $got = Get-AskNotice $s
    Expect-True ($got -ceq $askDue) "a CRLF parking lot is timed: $got"
    Expect-True (-not $got.Contains("`r")) 'no carriage return in the notice'

    # A row with a non-numeric time: no notice, no throw, and a fresh waiting row.
    $s = New-AskSite 'damaged' $true
    Add-AskEntry $s $askQ
    $seen = Get-AskSeen $s
    [IO.File]::WriteAllText($seen, "soon`twaiting`t$askQ`nno tabs at all`n", $utf8)
    $got = 'threw'
    try { $got = Get-AskNotice $s } catch { $got = 'threw' }
    Expect-True ($got -ceq '') "a damaged row gives no notice and does not throw: $got"
    Expect-True ([IO.File]::ReadAllText($seen, $utf8) -cmatch ('^[0-9]+\twaiting\t' + [regex]::Escape($askQ) + '\n$')) `
        'a damaged row is replaced by a fresh waiting row'

    # A state path that is a reparse point: no notice, no throw, and it is never written through.
    $s = New-AskSite 'linked' $true
    Add-AskEntry $s $askQ
    $seen = Get-AskSeen $s
    $elsewhere = Join-Path $deadline 'elsewhere'
    $linkMade = $true
    try {
        if ($env:OS -eq 'Windows_NT') {
            $null = New-Item -ItemType Directory -Path $elsewhere -Force
            $null = New-Item -ItemType Junction -Path $seen -Target $elsewhere -ErrorAction Stop
        }
        else {
            [IO.File]::WriteAllText($elsewhere, "1`twaiting`t$askQ`n", $utf8)
            $null = New-Item -ItemType SymbolicLink -Path $seen -Target $elsewhere -ErrorAction Stop
        }
    }
    catch {
        $linkMade = $false
        Write-Host 'skip reparse-point ask-owner-seen (cannot create)'
    }
    if ($linkMade) {
        $got = 'threw'
        try { $got = Get-AskNotice $s } catch { $got = 'threw' }
        Expect-True ($got -ceq '') "a linked state file gives no notice and does not throw: $got"
        Expect-True (Test-NSReparsePoint $seen) 'a linked state file is left in place'
        if (Test-Path -LiteralPath $elsewhere -PathType Leaf) {
            Expect-True ([IO.File]::ReadAllText($elsewhere, $utf8) -ceq "1`twaiting`t$askQ`n") 'a linked state file is never written through'
        }
    }

    # A stop-work order: no notice, and the state file is left alone.
    $s = New-AskSite 'stop' $true
    Add-AskEntry $s $askQ
    $null = Get-AskNotice $s
    Step-AskAge $s 600
    $seen = Get-AskSeen $s
    $before = [IO.File]::ReadAllText($seen, $utf8)
    [IO.File]::WriteAllText((Get-NSLayoutPath (Join-Path $s '.nightshift') 'stop'), '', $utf8)
    Expect-True ((Get-AskNotice $s) -ceq '') 'a stop-work order gives no notice'
    Expect-True ([IO.File]::ReadAllText($seen, $utf8) -ceq $before) 'a stop-work order leaves the state file alone'

    # The pulse carries the notice after the owner's messages and before the receipt lines.
    $s = New-AskSite 'order' $true
    $sNs = Join-Path $s '.nightshift'
    [IO.File]::WriteAllText((Join-Path $sNs 'state-version'), "3`n", $utf8)
    Remove-Item -LiteralPath (Join-Path $sNs '.shift-armed') -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $sNs 'runs/a/run') -Force
    [IO.File]::WriteAllText((Join-Path $sNs 'runs/a/punch-list.md'), "## Items`n- [ ] **1. a first.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $sNs 'runs/a/run/.shift-armed'), '', $utf8)
    $env:NIGHTSHIFT_RUN = 'a'
    Add-AskEntry $s $askQ
    $null = Get-AskNotice $s
    Step-AskAge $s 600
    Add-NSMessage -NightshiftDir $sNs -Author Owner -Text 'hello'
    $all = @((Get-NSPulseNotices $sNs $s) -split "`n")
    $m = -1; $a = -1; $r = -1
    for ($i = 0; $i -lt $all.Length; $i++) {
        if ($m -lt 0 -and $all[$i].Contains('The owner sent this shift a message')) { $m = $i }
        if ($a -lt 0 -and $all[$i].Contains('No reply from the owner on')) { $a = $i }
        if ($r -lt 0 -and $all[$i].Contains('receipts: item')) { $r = $i }
    }
    Expect-True ($m -ge 0 -and $a -gt $m -and $r -gt $a) "the pulse orders messages, the ask-owner notice, then receipts: $($all -join '|')"
}
finally {
    $env:NIGHTSHIFT_RUN = $savedRun
    $env:NIGHTSHIFT_ASK_OWNER = $null
    $env:NIGHTSHIFT_ASK_OWNER_WAIT = $null
    Remove-Item -LiteralPath $deadline -Recurse -Force -ErrorAction SilentlyContinue
}

# A pulse for an event the host ignores returns at once, and the pulse file still updates.
$silentRoot = Join-Path ([IO.Path]::GetTempPath()) ('ns-pulse-silent-' + [guid]::NewGuid().ToString('N'))
try {
    $site = Join-Path $silentRoot 'armed'
    $ns = Join-Path $site '.nightshift'
    $null = New-Item -ItemType Directory -Path $ns -Force
    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'), "## Items`n- [ ] **1. first.**`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $ns '.shift-armed'), '', $utf8)
    [IO.File]::WriteAllText((Join-Path $ns '.shift-session'), "bound-id`n`n`n`ncursor`n", $utf8)
    $pulseScript = Join-Path $repository 'plugins/nightshift/hooks/windows/pulse.ps1'
    $hostExecutable = (Get-Process -Id $PID).Path
    $payload = (@{ hook_event_name = 'afterAgentThought'; conversation_id = 'bound-id'; cwd = $site } | ConvertTo-Json -Compress)
    $env:CURSOR_PROJECT_DIR = $site
    $module = Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1'
    $baseline = [Diagnostics.Stopwatch]::StartNew()
    $null = & $hostExecutable -NoProfile -NonInteractive -Command "Import-Module '$module' -DisableNameChecking; exit 0"
    $baseline.Stop()
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $null = $payload | & $hostExecutable -NoProfile -NonInteractive -File $pulseScript -HostName cursor
    $watch.Stop()
    Remove-Item Env:CURSOR_PROJECT_DIR -ErrorAction SilentlyContinue
    # The pulse returns within half a second of loading the runtime. A pulse that waits for its work
    # takes seconds.
    $limit = $baseline.Elapsed.TotalSeconds + 0.5
    Expect-True ($watch.Elapsed.TotalSeconds -lt $limit) ("a pulse the host ignores returns at once ({0:N3}s, limit {1:N3}s)" -f $watch.Elapsed.TotalSeconds, $limit)
    $pulse = Get-NSLayoutPath $ns 'pulse'
    $until = [DateTime]::UtcNow.AddSeconds(8)
    while (-not (Test-Path -LiteralPath $pulse -PathType Leaf) -and [DateTime]::UtcNow -lt $until) {
        Start-Sleep -Milliseconds 50
    }
    $pulseText = ''
    if (Test-Path -LiteralPath $pulse -PathType Leaf) { $pulseText = [IO.File]::ReadAllText($pulse).Trim() }
    Expect-True ($pulseText -match '^[0-9]+ bound-id$') 'the ignored pulse still updates the pulse file'
}
finally {
    Remove-Item Env:CURSOR_PROJECT_DIR -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $silentRoot) { Remove-Item -LiteralPath $silentRoot -Recurse -Force -ErrorAction SilentlyContinue }
}

if ($failures.Count -gt 0) {
    Write-Host "pulse-logic failed ($($failures.Count)):"
    foreach ($f in $failures) { Write-Host "  $f" }
    exit 1
}
Write-Host 'pulse-logic passed'
exit 0
