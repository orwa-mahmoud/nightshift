# Move or copy one item between plans. The PowerShell half of tests/plan-item.bats.
# Run on macOS or Windows: pwsh -File tests/windows/plan-item-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$planItem = Join-Path $repository 'plugins/nightshift/runtime/windows/plan-item.ps1'
$hostExe = (Get-Process -Id $PID).Path
$utf8 = New-Object Text.UTF8Encoding($false)
$failures = New-Object 'System.Collections.Generic.List[string]'
Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Join-Lines {
    param([string[]]$Lines)
    return (($Lines -join "`n") + "`n")
}

function Read-Text {
    param([string]$Path)
    return [IO.File]::ReadAllText($Path, $utf8)
}

function Get-Plans {
    param([string]$Project)
    return (Join-Path (Join-Path (Join-Path $Project '.nightshift') 'staging') 'plans')
}

# The checkbox line that carries the id, and the lines under it, up to the next top-level box or
# heading. The blank line before the next one is not part of the block.
function Get-ItemBlock {
    param([AllowEmptyString()][string]$Text, [string]$Id)
    $on = $false
    $hold = ''
    $sb = New-Object Text.StringBuilder
    $pattern = '<!--[ \t]*id:[ \t]*' + [regex]::Escape($Id) + '[ \t]*-->'
    foreach ($raw in @($Text.Split([char]"`n"))) {
        $line = $raw.TrimEnd([char]"`r")
        if (-not $on) {
            if (($line -cmatch '^- \[[ xX-]\]') -and ($line -cmatch $pattern)) {
                $on = $true
                [void]$sb.Append($line + "`n")
            }
            continue
        }
        $unindented = ($line -cnotmatch '^\s') -and ($line -cne '')
        if (($line -cmatch '^- \[[ xX-]\]') -or ($line -cmatch '^## ') -or $unindented) { break }
        if ($line -ceq '') { $hold = $hold + "`n"; continue }
        [void]$sb.Append($hold)
        $hold = ''
        [void]$sb.Append($line + "`n")
    }
    return $sb.ToString()
}

function New-Site {
    param([string]$Name, [string]$Version)
    $path = Join-Path $root $Name
    $ns = Join-Path $path '.nightshift'
    $plans = Get-Plans $path
    $null = New-Item -ItemType Directory -Path $plans, (Join-Path $ns 'run') -Force
    [IO.File]::WriteAllText((Join-Path $ns 'state-version'), ($Version + "`n"), $utf8)
    return $path
}

function New-LiveSite {
    param([string]$Name)
    $path = New-Site $Name '3'
    $run = Join-Path (Join-Path (Join-Path (Join-Path $path '.nightshift') 'runs') 'live') 'run'
    $null = New-Item -ItemType Directory -Path $run -Force
    return $path
}

function Write-Plans {
    param([string]$Plans)
    [IO.File]::WriteAllText((Join-Path $Plans 'alpha.md'), $script:Alpha, $utf8)
    [IO.File]::WriteAllText((Join-Path $Plans 'beta.md'), $script:Beta, $utf8)
}

function Invoke-PlanItem {
    param(
        [string]$Project,
        [string]$ItemId,
        [string]$FromName,
        [string]$ToName,
        [switch]$Copy
    )
    $argv = @('-NoProfile', '-NonInteractive', '-File', $planItem, '-Project', $Project, '-Id', $ItemId, '-From', $FromName, '-To', $ToName)
    if ($Copy) { $argv += '-Copy' }
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $null = & $hostExe @argv 2>&1
        $code = $LASTEXITCODE
    }
    finally { $ErrorActionPreference = $previous }
    if ($null -eq $code) { $code = 1 }
    return $code
}

function Set-PlansWritable {
    param([string]$Plans, [bool]$Writable)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        if ($env:OS -eq 'Windows_NT') {
            if ($Writable) { $null = & icacls.exe $Plans /remove:d $env:USERNAME }
            else { $null = & icacls.exe $Plans /deny "${env:USERNAME}:(OI)(CI)W" }
        }
        elseif ($Writable) { $null = & chmod 755 $Plans }
        else { $null = & chmod 555 $Plans }
    }
    finally { $ErrorActionPreference = $previous }
}

$script:Alpha = Join-Lines @(
    '# Punch List - Alpha'
    ''
    '## Contract'
    ''
    'Keep the contract.'
    ''
    '## Gates'
    ''
    '- `make test`'
    ''
    '## Items'
    ''
    '- [ ] **1. Keep this.** <!-- id: aa11 -->'
    '  - Verify: stays in alpha'
    ''
    '- [ ] **2. Move this.** <!-- id: bb22 -->'
    '  - Verify: the flag writes the plan'
    '  - Commit: `feat: move`'
    ''
    '- [x] **3. Done already.** <!-- id: cc33 -->'
    ''
    '## Notes'
    ''
    'Leave this note.'
)
$script:AlphaAfter = Join-Lines @(
    '# Punch List - Alpha'
    ''
    '## Contract'
    ''
    'Keep the contract.'
    ''
    '## Gates'
    ''
    '- `make test`'
    ''
    '## Items'
    ''
    '- [ ] **1. Keep this.** <!-- id: aa11 -->'
    '  - Verify: stays in alpha'
    ''
    '- [x] **3. Done already.** <!-- id: cc33 -->'
    ''
    '## Notes'
    ''
    'Leave this note.'
)
$script:Beta = Join-Lines @(
    '# Punch List - Beta'
    ''
    '## Contract'
    ''
    'Other contract.'
    ''
    '## Gates'
    ''
    '- `make lint`'
    ''
    '## Items'
    ''
    '- [ ] **1. Already waiting.** <!-- id: dd44 -->'
    '  - Verify: stays in beta'
    ''
    '## Notes'
    ''
    'Beta note.'
)
$script:BetaAfter = Join-Lines @(
    '# Punch List - Beta'
    ''
    '## Contract'
    ''
    'Other contract.'
    ''
    '## Gates'
    ''
    '- `make lint`'
    ''
    '## Items'
    ''
    '- [ ] **1. Already waiting.** <!-- id: dd44 -->'
    '  - Verify: stays in beta'
    ''
    '- [ ] **2. Move this.** <!-- id: bb22 -->'
    '  - Verify: the flag writes the plan'
    '  - Commit: `feat: move`'
    ''
    '## Notes'
    ''
    'Beta note.'
)

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-plan-item-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
try {
    $move = New-Site 'move' '2'
    $movePlans = Get-Plans $move
    Write-Plans $movePlans
    $moveBefore = Read-Text (Join-Path $movePlans 'alpha.md')
    $moveCode = Invoke-PlanItem $move 'bb22' 'Alpha' 'Beta'
    $moveAlpha = Read-Text (Join-Path $movePlans 'alpha.md')
    $moveBeta = Read-Text (Join-Path $movePlans 'beta.md')
    Expect-True ($moveCode -eq 0) 'a move finishes'
    Expect-True ($moveAlpha -ceq $script:AlphaAfter) 'a move leaves the item out of the source plan'
    Expect-True ($moveBeta -ceq $script:BetaAfter) 'a move writes the item into the target plan'
    $wantBlock = Get-ItemBlock $moveBefore 'bb22'
    $gotBlock = Get-ItemBlock $moveBeta 'bb22'
    Expect-True (($wantBlock.Length -gt 0) -and ($gotBlock -ceq $wantBlock)) 'the moved block matches the block from the source'
    Expect-True (-not $moveAlpha.Contains('id: bb22')) 'the source plan no longer carries the moved id'
    Expect-True ($moveBeta.Contains('id: bb22')) 'the target plan carries the moved id'

    $copy = New-Site 'copy' '2'
    $copyPlans = Get-Plans $copy
    Write-Plans $copyPlans
    $copyCode = Invoke-PlanItem $copy 'bb22' 'Alpha' 'Beta' -Copy
    $copyAlpha = Read-Text (Join-Path $copyPlans 'alpha.md')
    $copyBeta = Read-Text (Join-Path $copyPlans 'beta.md')
    $copyId = ''
    $copyMatch = [regex]::Match($copyBeta, 'Move this[^\r\n]*id: ([a-z][a-z0-9]{3})')
    if ($copyMatch.Success) { $copyId = $copyMatch.Groups[1].Value }
    $copyWant = $script:BetaAfter.Replace('id: bb22', ('id: ' + $copyId))
    Expect-True ($copyCode -eq 0) 'a copy finishes'
    Expect-True ($copyAlpha -ceq $script:Alpha) 'a copy leaves the source plan untouched'
    Expect-True (($copyId -cmatch '^[a-z][a-z0-9]{3}$') -and ($copyId -cne 'bb22') -and ($copyId -cne 'aa11') -and ($copyId -cne 'cc33') -and ($copyId -cne 'dd44')) 'a copy gives the new item its own id'
    Expect-True ($copyBeta -ceq $copyWant) 'a copy writes the same block with the new id'
    Expect-True ($copyAlpha.Contains('id: bb22')) 'the source plan keeps the original id'
    Expect-True (-not $copyBeta.Contains('id: bb22')) 'the target plan does not keep the original id'
    Expect-True (-not $copyAlpha.Contains('id: ' + $copyId)) 'the new id stays out of the source plan'

    $fail = New-Site 'fail' '2'
    $failPlans = Get-Plans $fail
    Write-Plans $failPlans
    $failAlpha = Read-Text (Join-Path $failPlans 'alpha.md')
    $failBeta = Read-Text (Join-Path $failPlans 'beta.md')
    Set-PlansWritable $failPlans $false
    try { $failCode = Invoke-PlanItem $fail 'bb22' 'Alpha' 'Beta' }
    finally { Set-PlansWritable $failPlans $true }
    Expect-True ($failCode -eq 1) 'a failed write stops'
    Expect-True ((Read-Text (Join-Path $failPlans 'alpha.md')) -ceq $failAlpha) 'a failed write leaves the item in the source plan'
    Expect-True ((Read-Text (Join-Path $failPlans 'beta.md')) -ceq $failBeta) 'a failed write leaves the target plan untouched'

    $retry = New-Site 'retry' '2'
    $retryPlans = Get-Plans $retry
    [IO.File]::WriteAllText((Join-Path $retryPlans 'alpha.md'), $script:Alpha, $utf8)
    [IO.File]::WriteAllText((Join-Path $retryPlans 'beta.md'), $script:BetaAfter, $utf8)
    $retryCode = Invoke-PlanItem $retry 'bb22' 'Alpha' 'Beta'
    Expect-True ($retryCode -eq 0) 'a second move finishes'
    Expect-True ((Read-Text (Join-Path $retryPlans 'alpha.md')) -ceq $script:AlphaAfter) 'a second move takes the item out of the source'
    Expect-True ((Read-Text (Join-Path $retryPlans 'beta.md')) -ceq $script:BetaAfter) 'a second move does not write the item into the target again'

    $ticked = New-Site 'ticked' '2'
    $tickedPlans = Get-Plans $ticked
    Write-Plans $tickedPlans
    $tickedCode = Invoke-PlanItem $ticked 'cc33' 'Alpha' 'Beta'
    Expect-True ($tickedCode -eq 2) 'a ticked item is refused'
    Expect-True ((Read-Text (Join-Path $tickedPlans 'alpha.md')) -ceq $script:Alpha) 'a ticked item stays in the source plan'
    Expect-True ((Read-Text (Join-Path $tickedPlans 'beta.md')) -ceq $script:Beta) 'a ticked item is not written into the target'

    $clash = New-Site 'clash' '2'
    $clashPlans = Get-Plans $clash
    $clashBeta = Join-Lines @(
        '# Punch List - Beta'
        ''
        '## Items'
        ''
        '- [ ] **9. Other words.** <!-- id: bb22 -->'
        ''
        '## Notes'
    )
    [IO.File]::WriteAllText((Join-Path $clashPlans 'alpha.md'), $script:Alpha, $utf8)
    [IO.File]::WriteAllText((Join-Path $clashPlans 'beta.md'), $clashBeta, $utf8)
    $clashCode = Invoke-PlanItem $clash 'bb22' 'Alpha' 'Beta'
    Expect-True ($clashCode -eq 2) 'a different block with the same id is refused'
    Expect-True ((Read-Text (Join-Path $clashPlans 'alpha.md')) -ceq $script:Alpha) 'a refused clash leaves the source plan'
    Expect-True ((Read-Text (Join-Path $clashPlans 'beta.md')) -ceq $clashBeta) 'a refused clash leaves the target plan'

    $live = New-LiveSite 'live'
    $liveList = Join-Path (Join-Path (Join-Path (Join-Path $live '.nightshift') 'runs') 'live') 'punch-list.md'
    $liveBody = Join-Lines @(
        '# Punch List - Live one'
        ''
        '## Items'
        ''
        '- [ ] **2. Move this.** <!-- id: bb22 -->'
        '  - Verify: stays on the run'
        ''
        'LIVE BODY'
    )
    [IO.File]::WriteAllText($liveList, $liveBody, $utf8)
    $liveRun = Join-Path (Split-Path -Parent $liveList) 'run'
    [IO.File]::WriteAllText((Join-Path $liveRun '.shift-armed'), '', $utf8)
    $liveCode = Invoke-PlanItem $live 'bb22' 'Live one' 'Beta'
    $livePlans = Get-Plans $live
    Expect-True ($liveCode -eq 2) 'a live punch list with no waiting plan is refused'
    Expect-True ((Read-Text $liveList) -ceq $liveBody) 'a refusal leaves the live punch list unchanged'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $livePlans 'live-one.md'))) 'a refusal creates no plan for the live name'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $livePlans 'beta.md'))) 'a refusal creates no target plan'

    $along = New-LiveSite 'along'
    $alongPlans = Get-Plans $along
    Write-Plans $alongPlans
    $alongList = Join-Path (Join-Path (Join-Path (Join-Path $along '.nightshift') 'runs') 'live') 'punch-list.md'
    $alongBody = Join-Lines @('# Punch List - Alpha', '', 'LIVE BODY')
    [IO.File]::WriteAllText($alongList, $alongBody, $utf8)
    $alongRun = Join-Path (Split-Path -Parent $alongList) 'run'
    [IO.File]::WriteAllText((Join-Path $alongRun '.shift-armed'), '', $utf8)
    $alongCode = Invoke-PlanItem $along 'bb22' 'Alpha' 'Beta'
    Expect-True ($alongCode -eq 0) 'a waiting plan is moved while a live run keeps the same name'
    Expect-True ((Read-Text $alongList) -ceq $alongBody) 'the live punch list is not the file that changes'
    Expect-True ((Read-Text (Join-Path $alongPlans 'alpha.md')) -ceq $script:AlphaAfter) 'the waiting source plan loses the item'
    Expect-True ((Read-Text (Join-Path $alongPlans 'beta.md')) -ceq $script:BetaAfter) 'the waiting target plan gains the item'

    $create = New-Site 'create' '2'
    $createPlans = Get-Plans $create
    Write-Plans $createPlans
    $createBefore = Read-Text (Join-Path $createPlans 'alpha.md')
    $createCode = Invoke-PlanItem $create 'bb22' 'Alpha' 'Gamma work'
    $createAlpha = Read-Text (Join-Path $createPlans 'alpha.md')
    $createGamma = ''
    $gammaPath = Join-Path $createPlans 'gamma-work.md'
    if (Test-Path -LiteralPath $gammaPath) { $createGamma = Read-Text $gammaPath }
    Expect-True ($createCode -eq 0) 'a missing target plan is created'
    Expect-True ($createAlpha -ceq $script:AlphaAfter) 'creating the target still takes the item from the source'
    $createWant = Get-ItemBlock $createBefore 'bb22'
    $createGot = Get-ItemBlock $createGamma 'bb22'
    Expect-True (($createWant.Length -gt 0) -and ($createGot -ceq $createWant)) 'the created plan holds the same item block'

    $same = New-Site 'same' '2'
    $samePlans = Get-Plans $same
    Write-Plans $samePlans
    $sameCode = Invoke-PlanItem $same 'bb22' 'Alpha' 'alpha'
    Expect-True ($sameCode -eq 2) 'the same plan is refused'
    Expect-True ((Read-Text (Join-Path $samePlans 'alpha.md')) -ceq $script:Alpha) 'refusing the same plan leaves the source'
    Expect-True ((Read-Text (Join-Path $samePlans 'beta.md')) -ceq $script:Beta) 'refusing the same plan leaves the other plan'
    $missingCode = Invoke-PlanItem $same 'bb22' 'Nowhere' 'Beta'
    Expect-True ($missingCode -eq 2) 'a missing plan is refused'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $samePlans 'nowhere.md'))) 'a missing plan creates no file'
    Expect-True ((Read-Text (Join-Path $samePlans 'alpha.md')) -ceq $script:Alpha) 'a missing plan leaves the other source'
    Expect-True ((Read-Text (Join-Path $samePlans 'beta.md')) -ceq $script:Beta) 'a missing plan leaves the target'
}
finally {
    Set-PlansWritable (Get-Plans (Join-Path $root 'fail')) $true
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "plan-item-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'plan-item-logic passed'
exit 0
