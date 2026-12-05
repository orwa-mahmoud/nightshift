# Answering a parked decision writes that file and the pages that list it.
# A follow-up adds one open item on the named plan, linked both ways.
# Two answers written at the same moment both stay in the file.
# Run: pwsh -File tests/windows/decide-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$plugin = Join-Path $repository 'plugins/nightshift'
Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking
Remove-Item Env:\NIGHTSHIFT_RUN -ErrorAction SilentlyContinue

$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-decide-' + [guid]::NewGuid().ToString('N'))
$script:Jobs = @()
$script:Decide = Join-Path $plugin 'runtime/windows/decide.ps1'
$hostExe = (Get-Process -Id $PID).Path
$sep = ' ' + [string][char]0x00B7 + ' '

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function New-Site {
    param([string]$Name)
    $project = Join-Path $root $Name
    $ns = Join-Path $project '.nightshift'
    $run = Join-Path $ns 'runs/export-csv'
    $null = New-Item -ItemType Directory -Path (Join-Path $run 'inbox') -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $run 'run') -Force
    [IO.File]::WriteAllText((Join-Path $ns 'state-version'), "3`n", $utf8)
    $null = & git -C $project init -q
    $null = & git -C $project config user.email dev@example.com
    $null = & git -C $project config user.name tester
    return $project
}

function Add-Open {
    param([string]$NightshiftDir, [string]$Title, [string]$Rest)
    Add-NSDecision $NightshiftDir ('- ' + $Title + $sep + $Rest)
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

function Get-Hash {
    param([string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

function Get-AnswerCount {
    param([string]$Path)
    $n = 0
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line.TrimEnd([char]13) -ceq '## Answer') { $n++ }
    }
    return $n
}

function Test-Listed {
    param([string]$Page, [string]$Name, [string]$Status)
    if (-not (Test-Path -LiteralPath $Page -PathType Leaf)) { return $false }
    foreach ($line in [IO.File]::ReadAllLines($Page)) {
        if ($line.Contains($Name) -and $line.Contains($Status)) { return $true }
    }
    return $false
}

function Read-Page {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return '' }
    return [IO.File]::ReadAllText($Path, $utf8)
}

function Invoke-Decide {
    param([string]$Project, [string[]]$Arguments)
    $argv = @('-NoProfile', '-NonInteractive', '-File', $script:Decide, '-Project', $Project) + $Arguments
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $out = @(& $hostExe @argv 2>&1 | ForEach-Object { [string]$_ })
        $code = $LASTEXITCODE
    }
    finally { $ErrorActionPreference = $previous }
    if ($null -eq $code) { $code = 1 }
    return [pscustomobject]@{ ExitCode = $code; Text = ($out -join "`n") }
}

try {
    $null = New-Item -ItemType Directory -Path $root -Force

    $project = New-Site 'each'
    $ns = Join-Path $project '.nightshift'
    Add-Open $ns 'Keep the flag name' 'default keep it'
    Add-Open $ns 'Drop the flag name' 'default drop it'
    Add-Open $ns 'Skip the rename' 'default leave the name'
    $dir = Get-NSLayoutPath $ns 'parked'
    $lot = Get-NSLayoutPath $ns 'parking-lot'
    $keep = Find-Titled $dir 'Keep the flag name'
    $drop = Find-Titled $dir 'Drop the flag name'
    $skip = Find-Titled $dir 'Skip the rename'
    Expect-True ($keep.Length -gt 0 -and $drop.Length -gt 0 -and $skip.Length -gt 0) 'three decisions are parked'
    if ($keep.Length -gt 0 -and $drop.Length -gt 0 -and $skip.Length -gt 0) {
        $keepId = Get-NSRecordHeaderField $keep 'id'
        $dropId = Get-NSRecordHeaderField $drop 'id'
        $skipId = Get-NSRecordHeaderField $skip 'id'
        $dropHash = Get-Hash $drop
        $skipHash = Get-Hash $skip
        $lotBefore = Read-Page $lot
        $approved = Invoke-Decide $project @('-Id', $keepId, '-Answer', 'approve', '-By', 'Ada', '-Note', 'approve-note')
        $keepText = [IO.File]::ReadAllText($keep, $utf8)
        Expect-True ($approved.ExitCode -eq 0) 'approve finishes'
        Expect-True ((Get-NSRecordHeaderField $keep 'status') -ceq 'approved') 'approve sets status'
        Expect-True ((Get-NSRecordHeaderField $keep 'by') -ceq 'Ada') 'approve sets the name'
        Expect-True ((Get-NSRecordHeaderField $keep 'answered').Length -gt 0) 'approve sets answered'
        Expect-True ((Get-NSRecordHeaderField $keep 'id') -ceq $keepId) 'approve keeps the id'
        Expect-True ((Get-AnswerCount $keep) -eq 1) 'approve adds one answer'
        Expect-True ($keepText.Contains('default keep it')) 'approve keeps the prose'
        Expect-True ($keepText.Contains('approve-note')) 'approve keeps the note'
        Expect-True ((Get-Hash $drop) -ceq $dropHash) 'approve leaves the other decision'
        Expect-True ((Get-Hash $skip) -ceq $skipHash) 'approve leaves the third decision'
        $lotAfter = Read-Page $lot
        Expect-True ($lotBefore -cne $lotAfter) 'approve changes the listing'
        Expect-True (Test-Listed $lot ([IO.Path]::GetFileName($keep)) 'approved') 'the listing shows approved'
        Expect-True (Test-Listed $lot ([IO.Path]::GetFileName($drop)) 'open') 'the listing still shows the open decision'
        if (Test-NSLayoutKey $ns 'decision-index') {
            $index = Get-NSLayoutPath $ns 'decision-index'
            Expect-True (Test-Listed $index ([IO.Path]::GetFileName($keep)) 'approved') 'the project page shows approved'
        }

        $keepHash = Get-Hash $keep
        $lotBefore = $lotAfter
        $rejected = Invoke-Decide $project @('-Id', $dropId, '-Answer', 'reject', '-By', 'Bea', '-Note', 'reject-note')
        $dropText = [IO.File]::ReadAllText($drop, $utf8)
        Expect-True ($rejected.ExitCode -eq 0) 'reject finishes'
        Expect-True ((Get-NSRecordHeaderField $drop 'status') -ceq 'rejected') 'reject sets status'
        Expect-True ((Get-NSRecordHeaderField $drop 'by') -ceq 'Bea') 'reject sets the name'
        Expect-True ((Get-NSRecordHeaderField $drop 'id') -ceq $dropId) 'reject keeps the id'
        Expect-True ($dropText.Contains('default drop it')) 'reject keeps the prose'
        Expect-True ($dropText.Contains('reject-note')) 'reject keeps the note'
        Expect-True ((Get-Hash $keep) -ceq $keepHash) 'reject leaves the approved decision'
        Expect-True ((Get-Hash $skip) -ceq $skipHash) 'reject leaves the third decision'
        $lotAfter = Read-Page $lot
        Expect-True ($lotBefore -cne $lotAfter) 'reject changes the listing'
        Expect-True (Test-Listed $lot ([IO.Path]::GetFileName($drop)) 'rejected') 'the listing shows rejected'
        Expect-True (Test-Listed $lot ([IO.Path]::GetFileName($keep)) 'approved') 'the listing still shows approved'

        $dropHash = Get-Hash $drop
        $lotBefore = $lotAfter
        $ignored = Invoke-Decide $project @('-Id', $skipId, '-Answer', 'ignore', '-By', 'Cy', '-Note', 'ignore-note')
        $skipText = [IO.File]::ReadAllText($skip, $utf8)
        Expect-True ($ignored.ExitCode -eq 0) 'ignore finishes'
        Expect-True ((Get-NSRecordHeaderField $skip 'status') -ceq 'ignored') 'ignore sets status'
        Expect-True ((Get-NSRecordHeaderField $skip 'by') -ceq 'Cy') 'ignore sets the name'
        Expect-True ((Get-NSRecordHeaderField $skip 'id') -ceq $skipId) 'ignore keeps the id'
        Expect-True ($skipText.Contains('default leave the name')) 'ignore keeps the prose'
        Expect-True ($skipText.Contains('ignore-note')) 'ignore keeps the note'
        Expect-True ((Get-Hash $keep) -ceq $keepHash) 'ignore leaves the approved decision'
        Expect-True ((Get-Hash $drop) -ceq $dropHash) 'ignore leaves the rejected decision'
        Expect-True ((Read-Page $lot) -cne $lotBefore) 'ignore changes the listing'
        Expect-True (Test-Listed $lot ([IO.Path]::GetFileName($skip)) 'ignored') 'the listing shows ignored'
    }

    $project = New-Site 'follow'
    $ns = Join-Path $project '.nightshift'
    Add-Open $ns 'Keep the flag name' 'default keep it'
    Add-Open $ns 'Drop the flag name' 'default drop it'
    $dir = Get-NSLayoutPath $ns 'parked'
    $lot = Get-NSLayoutPath $ns 'parking-lot'
    $keep = Find-Titled $dir 'Keep the flag name'
    $drop = Find-Titled $dir 'Drop the flag name'
    Expect-True ($keep.Length -gt 0 -and $drop.Length -gt 0) 'follow-up decisions are parked'
    if ($keep.Length -gt 0 -and $drop.Length -gt 0) {
        $keepId = Get-NSRecordHeaderField $keep 'id'
        $plan = Join-Path (Get-NSLayoutPath $ns 'plans') ((Get-NSReceiptSlug 'Flag work') + '.md')
        $dropHash = Get-Hash $drop
        $lotBefore = Read-Page $lot
        Expect-True (-not (Test-Path -LiteralPath $plan)) 'the plan is missing before the follow-up'
        $followed = Invoke-Decide $project @('-Id', $keepId, '-Answer', 'follow-up', '-By', 'Ada', '-Note', 'do it next', '-Plan', 'Flag work')
        Expect-True ($followed.ExitCode -eq 0) 'follow-up finishes'
        Expect-True ((Test-Path -LiteralPath $plan -PathType Leaf) -and -not (Test-NSReparsePoint $plan)) 'follow-up writes the plan'
        Expect-True ((Get-NSPlanOpenCount $plan) -eq 1) 'follow-up adds one open item'
        Expect-True ((Get-NSRecordHeaderField $keep 'status') -ceq 'follow-up') 'follow-up sets status'
        $keepText = [IO.File]::ReadAllText($keep, $utf8)
        $planText = [IO.File]::ReadAllText($plan, $utf8)
        Expect-True ($keepText.Contains('do it next')) 'follow-up keeps the note'
        $toPlan = ConvertTo-NSRelativeLink (Split-Path -Parent $keep) $plan
        $toKeep = ConvertTo-NSRelativeLink (Split-Path -Parent $plan) $keep
        Expect-True ($toPlan.Length -gt 0 -and $keepText.Contains($toPlan)) 'the answer links to the plan'
        Expect-True ($toKeep.Length -gt 0 -and $planText.Contains($toKeep)) 'the item links to the decision'
        Expect-True ((Get-Hash $drop) -ceq $dropHash) 'follow-up leaves the other decision'
        Expect-True ((Read-Page $lot) -cne $lotBefore) 'follow-up changes the listing'
        Expect-True (Test-Listed $lot ([IO.Path]::GetFileName($keep)) 'follow-up') 'the listing shows follow-up'
    }

    $project = New-Site 'missing'
    $ns = Join-Path $project '.nightshift'
    Add-Open $ns 'Keep the flag name' 'default keep it'
    Add-Open $ns 'Drop the flag name' 'default drop it'
    $dir = Get-NSLayoutPath $ns 'parked'
    $keep = Find-Titled $dir 'Keep the flag name'
    $drop = Find-Titled $dir 'Drop the flag name'
    if ($keep.Length -gt 0 -and $drop.Length -gt 0) {
        $keepId = Get-NSRecordHeaderField $keep 'id'
        $dropId = Get-NSRecordHeaderField $drop 'id'
        $keepHash = Get-Hash $keep
        $dropHash = Get-Hash $drop
        $missing = Invoke-Decide $project @('-Id', 'zzzz', '-Answer', 'approve', '-By', 'Ada')
        Expect-True ($missing.ExitCode -ne 0) 'an unknown id is refused'
        Expect-True ((Get-Hash $keep) -ceq $keepHash) 'an unknown id leaves the first file'
        Expect-True ((Get-Hash $drop) -ceq $dropHash) 'an unknown id leaves the second file'
        $flat = ' ' + (($missing.Text -split '\s+') -join ' ') + ' '
        Expect-True ($flat.Contains(' ' + $keepId + ' ')) 'the refusal names the first open id'
        Expect-True ($flat.Contains(' ' + $dropId + ' ')) 'the refusal names the second open id'
    }

    $project = New-Site 'usage'
    $ns = Join-Path $project '.nightshift'
    Add-Open $ns 'Keep the flag name' 'default keep it'
    $dir = Get-NSLayoutPath $ns 'parked'
    $keep = Find-Titled $dir 'Keep the flag name'
    if ($keep.Length -gt 0) {
        $keepId = Get-NSRecordHeaderField $keep 'id'
        $keepHash = Get-Hash $keep
        $plan = Join-Path (Get-NSLayoutPath $ns 'plans') ((Get-NSReceiptSlug 'Flag work') + '.md')
        $bad = Invoke-Decide $project @('-Id', $keepId, '-Answer', 'later', '-By', 'Ada')
        Expect-True ($bad.ExitCode -ne 0) 'an unknown answer is refused'
        Expect-True ((Get-Hash $keep) -ceq $keepHash) 'an unknown answer leaves the file'
        Expect-True ((Get-AnswerCount $keep) -eq 0) 'an unknown answer writes no answer'
        $bare = Invoke-Decide $project @('-Id', $keepId, '-Answer', 'follow-up', '-By', 'Ada')
        Expect-True ($bare.ExitCode -ne 0) 'follow-up without a plan is refused'
        Expect-True ((Get-Hash $keep) -ceq $keepHash) 'follow-up without a plan leaves the file'
        Expect-True (-not (Test-Path -LiteralPath $plan)) 'follow-up without a plan writes no plan'
    }

    $project = New-Site 'again'
    $ns = Join-Path $project '.nightshift'
    Add-Open $ns 'Keep the flag name' 'default keep it'
    $dir = Get-NSLayoutPath $ns 'parked'
    $lot = Get-NSLayoutPath $ns 'parking-lot'
    $keep = Find-Titled $dir 'Keep the flag name'
    if ($keep.Length -gt 0) {
        $keepId = Get-NSRecordHeaderField $keep 'id'
        $first = Invoke-Decide $project @('-Id', $keepId, '-Answer', 'approve', '-By', 'Ada', '-Note', 'first-note')
        Expect-True ($first.ExitCode -eq 0) 'the first answer finishes'
        $lotBefore = Read-Page $lot
        $second = Invoke-Decide $project @('-Id', $keepId, '-Answer', 'reject', '-By', 'Bea', '-Note', 'second-note')
        $keepText = [IO.File]::ReadAllText($keep, $utf8)
        Expect-True ($second.ExitCode -eq 0) 'the second answer finishes'
        Expect-True ((Get-NSRecordHeaderField $keep 'status') -ceq 'rejected') 'the later answer sets status'
        Expect-True ((Get-NSRecordHeaderField $keep 'by') -ceq 'Bea') 'the later answer sets the name'
        Expect-True ((Get-NSRecordHeaderField $keep 'id') -ceq $keepId) 'answering again keeps the id'
        Expect-True ((Get-AnswerCount $keep) -eq 2) 'both answers stay'
        Expect-True ($keepText.Contains('default keep it')) 'the prose stays'
        Expect-True ($keepText.Contains('first-note') -and $keepText.Contains('second-note')) 'both notes stay'
        Expect-True ((Read-Page $lot) -cne $lotBefore) 'the later answer changes the listing'
        Expect-True (Test-Listed $lot ([IO.Path]::GetFileName($keep)) 'rejected') 'the listing shows the later answer'
    }

    $project = New-Site 'race'
    $ns = Join-Path $project '.nightshift'
    Add-Open $ns 'Keep the flag name' 'default keep it'
    $dir = Get-NSLayoutPath $ns 'parked'
    $lot = Get-NSLayoutPath $ns 'parking-lot'
    $keep = Find-Titled $dir 'Keep the flag name'
    if ($keep.Length -gt 0) {
        $keepId = Get-NSRecordHeaderField $keep 'id'
        $script:Jobs = @(
            (Start-Job -ScriptBlock {
                param($Exe, $File, $ProjectPath, $DecisionId, $Answer, $By, $Note)
                $ErrorActionPreference = 'Continue'
                if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
                    $PSNativeCommandUseErrorActionPreference = $false
                }
                & $Exe -NoProfile -NonInteractive -File $File -Project $ProjectPath -Id $DecisionId -Answer $Answer -By $By -Note $Note
                if ($LASTEXITCODE -ne 0) { throw "exit $LASTEXITCODE" }
            } -ArgumentList $hostExe, $script:Decide, $project, $keepId, 'approve', 'Ada', 'alpha-note'),
            (Start-Job -ScriptBlock {
                param($Exe, $File, $ProjectPath, $DecisionId, $Answer, $By, $Note)
                $ErrorActionPreference = 'Continue'
                if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
                    $PSNativeCommandUseErrorActionPreference = $false
                }
                & $Exe -NoProfile -NonInteractive -File $File -Project $ProjectPath -Id $DecisionId -Answer $Answer -By $By -Note $Note
                if ($LASTEXITCODE -ne 0) { throw "exit $LASTEXITCODE" }
            } -ArgumentList $hostExe, $script:Decide, $project, $keepId, 'reject', 'Bea', 'beta-note')
        )
        $null = Wait-Job -Job $script:Jobs
        foreach ($job in @($script:Jobs)) {
            $received = Receive-Job -Job $job -ErrorAction SilentlyContinue -ErrorVariable receiveErr
            Expect-True ($job.State -eq 'Completed') ("answer job " + $job.State + ' ' + [string]$receiveErr + ' ' + [string]$received)
        }
        $keepText = [IO.File]::ReadAllText($keep, $utf8)
        $status = Get-NSRecordHeaderField $keep 'status'
        Expect-True ((Get-AnswerCount $keep) -eq 2) 'two answers at once both stay'
        Expect-True ($keepText.Contains('alpha-note') -and $keepText.Contains('beta-note')) 'both notes from the same moment stay'
        Expect-True ($keepText.Contains('default keep it')) 'the prose stays when two answers land together'
        Expect-True ($status -ceq 'approved' -or $status -ceq 'rejected') 'the header keeps one of the two answers'
        Expect-True (Test-Listed $lot ([IO.Path]::GetFileName($keep)) $status) 'the listing shows the answer that landed last'
    }

    $project = New-Site 'name'
    $ns = Join-Path $project '.nightshift'
    Add-Open $ns 'Keep the flag name' 'default keep it'
    $dir = Get-NSLayoutPath $ns 'parked'
    $lot = Get-NSLayoutPath $ns 'parking-lot'
    $keep = Find-Titled $dir 'Keep the flag name'
    if ($keep.Length -gt 0) {
        $keepId = Get-NSRecordHeaderField $keep 'id'
        $lotBefore = Read-Page $lot
        $named = Invoke-Decide $project @('-Id', $keepId, '-Answer', 'approve', '-Note', 'approve-note')
        Expect-True ($named.ExitCode -eq 0) 'an answer with no name finishes'
        Expect-True ((Get-NSRecordHeaderField $keep 'by') -ceq 'tester') 'the Git user name is recorded'
        Expect-True ((Get-NSRecordHeaderField $keep 'status') -ceq 'approved') 'the answer is recorded'
        Expect-True (([IO.File]::ReadAllText($keep, $utf8)).Contains('approve-note')) 'the note is recorded'
        Expect-True ((Read-Page $lot) -cne $lotBefore) 'the listing changes'
        Expect-True (Test-Listed $lot ([IO.Path]::GetFileName($keep)) 'approved') 'the listing shows the answer'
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
    Write-Host "decide-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'decide logic passed'
exit 0
