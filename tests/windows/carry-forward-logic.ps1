# A finished run carries open decisions and snags forward, on the native runtime.
# Run on macOS or Windows: pwsh -File tests/windows/carry-forward-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$archive = Join-Path $repository 'plugins/nightshift/runtime/windows/archive-receipts.ps1'
$decide = Join-Path $repository 'plugins/nightshift/runtime/windows/decide.ps1'
$rules = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
$hostExecutable = (Get-Process -Id $PID).Path
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'
$dot = ' ' + [string][char]0x00B7 + ' '
$dash = ' ' + [string][char]0x2014 + ' '

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Invoke-Native {
    param([Parameter(Mandatory = $true)][string]$File, [string[]]$Arguments)
    $argList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $File) + $Arguments
    $stdout = [Collections.Generic.List[string]]::new()
    $stderr = [Collections.Generic.List[string]]::new()
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        foreach ($item in @(& $hostExecutable @argList 2>&1)) {
            if ($item -is [Management.Automation.ErrorRecord]) { $stderr.Add([string]$item) }
            else { $stdout.Add([string]$item) }
        }
    }
    finally { $ErrorActionPreference = $previous }
    $code = $LASTEXITCODE
    if ($null -eq $code) { $code = 1 }
    return [pscustomobject]@{
        ExitCode = [int]$code
        Stdout   = ($stdout -join "`n")
        Stderr   = ($stderr -join "`n")
    }
}

# Fixtures are UTF-8: Windows PowerShell's Set-Content writes the ANSI code page.
$utf8 = New-Object Text.UTF8Encoding($false)

function New-CarrySite {
    param([Parameter(Mandatory = $true)][string]$Project, [Parameter(Mandatory = $true)][bool]$OpenItem)
    if (Test-Path -LiteralPath $Project) { Remove-Item -LiteralPath $Project -Recurse -Force }
    $ns = Join-Path $Project '.nightshift'
    $alpha = Join-Path $ns 'runs/alpha'
    New-Item -ItemType Directory -Path (Join-Path $alpha 'inbox/decisions') -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $alpha 'run') -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $ns 'runs/beta/run') -Force | Out-Null
    Copy-Item -LiteralPath $rules -Destination (Join-Path $ns 'rules.json')
    [IO.File]::WriteAllText((Join-Path $ns 'state-version'), "3`n", $utf8)
    $items = "- [x] **1. alpha first.** <!-- id: a001 -->`n"
    if ($OpenItem) { $items += "- [ ] **2. alpha second.** <!-- id: a002 -->`n" }
    $list = "# Punch List${dash}alpha`n`n## Contract`n`nKeep the seam.`n`n## Gates`n`n- bats`n`n## Items`n$items"
    [IO.File]::WriteAllText((Join-Path $alpha 'punch-list.md'), $list, $utf8)
    [IO.File]::WriteAllText((Join-Path $ns 'runs/beta/punch-list.md'), "# Punch List${dash}beta`n`n## Items`n- [ ] **1. beta stays.** <!-- id: b001 -->`n", $utf8)
    $open = "---`nkind: decision`nid: kf01`nrun: alpha`nitem: a002`nstatus: open`nby:`ncreated: 2026-12-01 09:00`nanswered:`n---`n# Keep the flag`n"
    $flag = Join-Path $alpha 'inbox/decisions/keep-the-flag-kf01.md'
    [IO.File]::WriteAllText($flag, $open, $utf8)
    Copy-Item -LiteralPath $flag -Destination (Join-Path $project 'flag-before.md')
    $done = "---`nkind: decision`nid: dn01`nrun: alpha`nitem:`nstatus: approved`nby: ada`ncreated: 2026-12-01 08:00`nanswered: 2026-12-01 08:30`n---`n# Done already`n"
    [IO.File]::WriteAllText((Join-Path $alpha 'inbox/decisions/done-already-dn01.md'), $done, $utf8)
    $snag = "# Snag Log`n`n---`n`n- the open seam is still loose`n- a seam${dot}records${dot}fixed${dot}2026-12-05`n"
    [IO.File]::WriteAllText((Join-Path $alpha 'inbox/snag-log.md'), $snag, $utf8)
    New-Item -ItemType File -Path (Join-Path $alpha 'run/.ended') -Force | Out-Null
    return $Project
}

function Assert-Carried {
    param([Parameter(Mandatory = $true)][string]$Project, [string]$Label)
    $ns = Join-Path $Project '.nightshift'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'runs/alpha'))) "$Label removes the finished run"
    $flag = Join-Path $ns 'inbox/decisions/keep-the-flag-kf01.md'
    Expect-True (Test-Path -LiteralPath $flag -PathType Leaf) "$Label moves the open decision"
    if ((Test-Path -LiteralPath $flag) -and (Test-Path -LiteralPath (Join-Path $Project 'flag-before.md'))) {
        $same = ([IO.File]::ReadAllBytes($flag).Length -eq [IO.File]::ReadAllBytes((Join-Path $Project 'flag-before.md')).Length)
        Expect-True $same "$Label keeps the decision bytes"
    }
    $arc = @(Get-ChildItem -LiteralPath (Join-Path $ns 'archive') -Directory -ErrorAction SilentlyContinue)
    Expect-True ($arc.Count -ge 1) "$Label files an archive folder"
    if ($arc.Count -ge 1) {
        $filedOpen = Join-Path $arc[0].FullName 'runs/alpha/inbox/decisions/keep-the-flag-kf01.md'
        $filedDone = Join-Path $arc[0].FullName 'runs/alpha/inbox/decisions/done-already-dn01.md'
        $filedSnag = Join-Path $arc[0].FullName 'runs/alpha/inbox/snag-log.md'
        Expect-True (-not (Test-Path -LiteralPath $filedOpen)) "$Label does not archive the open decision"
        Expect-True ((Test-Path -LiteralPath $filedDone) -and (Select-String -LiteralPath $filedDone -Pattern 'Done already' -Quiet)) "$Label archives the answered decision"
        $snagText = if (Test-Path -LiteralPath $filedSnag) { [IO.File]::ReadAllText($filedSnag) } else { '' }
        Expect-True ($snagText -notmatch 'the open seam is still loose') "$Label does not archive the open snag"
        Expect-True ($snagText -match 'fixed') "$Label archives the fixed snag"
    }
    $log = Join-Path $ns 'inbox/snag-log.md'
    Expect-True ((Test-Path -LiteralPath $log) -and (Select-String -LiteralPath $log -Pattern 'the open seam is still loose' -Quiet)) "$Label carries the open snag"
    $plans = @(Get-ChildItem -LiteralPath (Join-Path $ns 'staging/plans') -Filter '*.md' -File -ErrorAction SilentlyContinue)
    Expect-True ($plans.Count -ge 1) "$Label writes a plan"
    if ($plans.Count -ge 1) {
        $planText = [IO.File]::ReadAllText($plans[0].FullName)
        Expect-True ($planText.Contains('a002')) "$Label plans the open item"
        Expect-True (-not $planText.Contains('a001')) "$Label leaves the ticked item out of the plan"
    }
    $index = Join-Path $ns 'decisions.md'
    Expect-True ((Test-Path -LiteralPath $index) -and (Select-String -LiteralPath $index -Pattern 'Keep the flag' -Quiet) -and (Select-String -LiteralPath $index -Pattern '\| live \| open \|' -Quiet)) "$Label lists the decision as open and live"
    $env:NIGHTSHIFT_RUN = 'beta'
    $cache = Get-NSParkingEntries $ns
    Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue
    Expect-True ((-not [string]::IsNullOrEmpty($cache)) -and (Test-Path -LiteralPath $cache) -and (Select-String -LiteralPath $cache -Pattern 'Keep the flag' -Quiet)) "$Label shows the carried decision to parking-lot readers"
}

$root = Join-Path ([IO.Path]::GetTempPath()) ("ns-carry-forward-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root -Force | Out-Null
try {
    $yes = New-CarrySite -Project (Join-Path $root 'yes') -OpenItem $true
    $filed = Invoke-Native $archive @('-Project', $yes, '-Date', '2026-12-05', '-Run', 'alpha', '-CarryForward')
    Expect-True ($filed.ExitCode -eq 0) ("yes archives: " + $filed.Stderr + $filed.Stdout)
    if ($filed.ExitCode -eq 0) {
        Assert-Carried $yes 'yes'
        $answered = Invoke-Native $decide @('-Project', $yes, '-By', 'Ada', 'kf01', 'approve')
        Expect-True ($answered.ExitCode -eq 0 -and $answered.Stdout.Contains('ok answer approved kf01 by Ada')) ("yes decide: " + $answered.Stderr + $answered.Stdout)
        $flag = Join-Path $yes '.nightshift/inbox/decisions/keep-the-flag-kf01.md'
        Expect-True ((Test-Path -LiteralPath $flag) -and (Select-String -LiteralPath $flag -Pattern 'status: approved' -Quiet)) 'yes writes the answer'
        Expect-True (Select-String -LiteralPath (Join-Path $yes '.nightshift/decisions.md') -Pattern '\| live \| approved \|' -Quiet) 'yes lists the answer as live'
    }

    $no = New-CarrySite -Project (Join-Path $root 'no') -OpenItem $true
    $left = Invoke-Native $archive @('-Project', $no, '-Date', '2026-12-05', '-Run', 'alpha')
    Expect-True ($left.ExitCode -eq 0) ("no archives: " + $left.Stderr + $left.Stdout)
    if ($left.ExitCode -eq 0) {
        $ns = Join-Path $no '.nightshift'
        Expect-True (Select-String -LiteralPath (Join-Path $ns 'runs/alpha/punch-list.md') -Pattern 'a002' -Quiet) 'no keeps the open item'
        Expect-True (Test-Path -LiteralPath (Join-Path $ns 'runs/alpha/inbox/decisions/keep-the-flag-kf01.md')) 'no keeps the open decision on the run'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'inbox/decisions/keep-the-flag-kf01.md'))) 'no does not create the project decision'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'inbox/snag-log.md'))) 'no does not create the project snag log'
    }

    $done = New-CarrySite -Project (Join-Path $root 'finished') -OpenItem $false
    $closed = Invoke-Native $archive @('-Project', $done, '-Date', '2026-12-05', '-Run', 'alpha')
    Expect-True ($closed.ExitCode -eq 0) ("finished archives: " + $closed.Stderr + $closed.Stdout)
    if ($closed.ExitCode -eq 0) {
        $ns = Join-Path $done '.nightshift'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'runs/alpha'))) 'a finished no removes the run'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'inbox/snag-log.md'))) 'a finished no does not carry the snag'
        $arc = @(Get-ChildItem -LiteralPath (Join-Path $ns 'archive') -Directory)
        $snag = Join-Path $arc[0].FullName 'runs/alpha/inbox/snag-log.md'
        $flag = Join-Path $arc[0].FullName 'runs/alpha/inbox/decisions/keep-the-flag-kf01.md'
        Expect-True ((Test-Path -LiteralPath $snag) -and (Select-String -LiteralPath $snag -Pattern 'the open seam is still loose' -Quiet)) 'a finished no files the open snag'
        Expect-True (Test-Path -LiteralPath $flag) 'a finished no files the open decision'
    }

    $pending = New-CarrySite -Project (Join-Path $root 'pending') -OpenItem $true
    [IO.File]::WriteAllText((Join-Path $pending '.nightshift/runs/alpha/run/.pending-filing'), "date=2026-12-05`n", $utf8)
    $auto = Invoke-Native $archive @('-Project', $pending, '-Date', '2026-12-05', '-Run', 'alpha')
    Expect-True ($auto.ExitCode -eq 0) ("unattended archives: " + $auto.Stderr + $auto.Stdout)
    if ($auto.ExitCode -eq 0) { Assert-Carried $pending 'unattended' }

    $noted = New-CarrySite -Project (Join-Path $root 'notice') -OpenItem $true
    $noteDir = Join-Path $noted '.nightshift/runs/alpha/inbox/decisions'
    $noticeName = 'the-shift-session-died-nt01.md'
    $legacyName = 'revived-again-nt02.md'
    [IO.File]::WriteAllText((Join-Path $noteDir $noticeName), "---`nkind: notice`nrun: alpha`nduring: Item 2${dash}alpha second.`ncreated: 2026-12-01 10:00`n---`n# [notice] 2026-12-01 10:00${dash}the shift session died and the watchman revived it.`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $noteDir $legacyName), "---`nkind: decision`nid: nt02`nrun: alpha`nitem: a002`nstatus: open`nby:`ncreated: 2026-12-01 10:05`nanswered:`n---`n# [notice] 2026-12-01 10:05${dash}the shift session died and the watchman revived it again.`n", $utf8)
    $notedRun = Invoke-Native $archive @('-Project', $noted, '-Date', '2026-12-05', '-Run', 'alpha', '-CarryForward')
    Expect-True ($notedRun.ExitCode -eq 0) ("notice archives: " + $notedRun.Stderr + $notedRun.Stdout)
    if ($notedRun.ExitCode -eq 0) {
        $ns = Join-Path $noted '.nightshift'
        Expect-True (Test-Path -LiteralPath (Join-Path $ns 'inbox/decisions/keep-the-flag-kf01.md')) 'a notice carry still moves the open decision'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns "inbox/decisions/$noticeName"))) 'a notice is not carried to the project inbox'
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns "inbox/decisions/$legacyName"))) 'a revival written as an open decision is not carried'
        $arc = @(Get-ChildItem -LiteralPath (Join-Path $ns 'archive') -Directory)
        Expect-True ($arc.Count -ge 1) 'a notice carry files an archive folder'
        if ($arc.Count -ge 1) {
            $filedNotice = Join-Path $arc[0].FullName "runs/alpha/inbox/decisions/$noticeName"
            $filedLegacy = Join-Path $arc[0].FullName "runs/alpha/inbox/decisions/$legacyName"
            Expect-True ((Test-Path -LiteralPath $filedNotice) -and (Select-String -LiteralPath $filedNotice -Pattern 'kind: notice' -Quiet)) 'a notice is filed with the run'
            Expect-True ((Test-Path -LiteralPath $filedLegacy) -and (Select-String -LiteralPath $filedLegacy -Pattern 'revived it again' -Quiet)) 'a revival written as an open decision is filed with the run'
        }
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $ns 'runs/alpha'))) 'a notice carry removes the finished run'
    }

    $v3 = Join-Path $root 'v3'
    $v3ns = Join-Path $v3 '.nightshift'
    New-Item -ItemType Directory -Path (Join-Path $v3ns 'inbox') -Force | Out-Null
    Copy-Item -LiteralPath $rules -Destination (Join-Path $v3ns 'rules.json')
    [IO.File]::WriteAllText((Join-Path $v3ns 'state-version'), "3`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $v3ns 'inbox/snag-log.md'), "# Snag Log`n`n- carried already`n", $utf8)
    $v3plan = Get-NSMigrationPlan $v3
    $v3text = $v3plan.Records -join "`n"
    Expect-True ($v3text -notmatch '(?m)^move\tinbox/snag-log\.md\t') 'layout 3 does not move the project snag log'
    Expect-True ($v3text -notmatch '(?m)^move\tinbox\t') 'layout 3 does not move the project inbox'

    $v2 = Join-Path $root 'v2'
    $v2ns = Join-Path $v2 '.nightshift'
    New-Item -ItemType Directory -Path (Join-Path $v2ns 'inbox') -Force | Out-Null
    Copy-Item -LiteralPath $rules -Destination (Join-Path $v2ns 'rules.json')
    [IO.File]::WriteAllText((Join-Path $v2ns 'state-version'), "2`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $v2ns 'inbox/snag-log.md'), "# Snag Log`n`n- still the old inbox`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $v2ns 'punch-list.md'), "# Punch List${dash}alpha`n`n## Items`n- [x] **1. done.**`n", $utf8)
    $v2plan = Get-NSMigrationPlan $v2
    $v2text = $v2plan.Records -join "`n"
    Expect-True ($v2text -match '(?m)^move\tinbox\t') 'layout 2 still moves the old inbox'
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host ($failures.Count.ToString() + ' failure(s)')
    exit 1
}
Write-Host 'carry-forward-logic: ok'
exit 0
