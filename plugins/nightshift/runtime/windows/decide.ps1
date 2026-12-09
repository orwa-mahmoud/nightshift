<#
.SYNOPSIS
  Answer one parked decision. Mirrors runtime/decide.sh.

.DESCRIPTION
  decide.ps1 -Project DIR <id> approve|reject|follow-up|ignore [-By NAME] [-Note TEXT] [-Plan PLAN]

  Sets that decision's status, by and answered, and appends the note under a new
  ## Answer. The name is -By, or the Git user name of the work target. An id that
  matches no decision is refused with the ids still open. Answering again appends
  another answer and leaves the earlier one in the file. follow-up adds one open
  item to the plan named with -Plan, creating that plan when it is missing; the
  item links to the decision and the answer links to the plan. The pages that list
  decisions are rebuilt after the file is written.

  Prints one verdict per line: ok, or refuse followed by its repair.
  Exit: 0 answered - 1 refused - 2 usage
#>
param(
    [Parameter(Position = 0)][string]$Id = '',
    [Parameter(Position = 1)][string]$Answer = '',
    [string]$Project = [Environment]::CurrentDirectory,
    [string]$By = '',
    [string]$Note = '',
    [string]$Plan = ''
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$pluginRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).ProviderPath
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)
$script:DecideUtf8 = New-Object Text.UTF8Encoding($false)
$script:DecideRepair = ''

function Write-Verdict { param([string]$Kind, [string]$Text) [Console]::Out.Write($Kind + ' ' + $Text + "`n") }
function Stop-Refused {
    param([string]$Text, [string]$Repair = '')
    Write-Verdict 'refuse' $Text
    if ($Repair.Length -gt 0) { Write-Verdict 'repair' $Repair }
    exit 1
}
function Stop-Usage {
    param([string]$Text)
    [Console]::Error.WriteLine('decide: ' + $Text)
    exit 2
}

# Every run's decision files, then the project inbox.
function Get-NSDecideFiles {
    foreach ($run in @(Get-ChildItem -LiteralPath (Join-Path $ns 'runs') -Directory -ErrorAction SilentlyContinue)) {
        $folder = Join-NSPath $run.FullName (Join-Path 'inbox' 'decisions')
        Get-ChildItem -LiteralPath $folder -Filter '*.md' -File -ErrorAction SilentlyContinue |
            Where-Object { -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) } | ForEach-Object { $_.FullName }
    }
    $project = Join-NSPath $ns (Join-Path 'inbox' 'decisions')
    Get-ChildItem -LiteralPath $project -Filter '*.md' -File -ErrorAction SilentlyContinue |
        Where-Object { -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) } | ForEach-Object { $_.FullName }
}

function Add-NSDecideAnswer {
    param([string]$Path, [string]$Status, [string]$Who, [string]$AnswerNote, [string]$Link)
    $text = "`n## Answer`n`n" + $Status + ' by ' + $Who + "`n"
    if ($AnswerNote.Length -gt 0) { $text += "`n" + $AnswerNote + "`n" }
    if ($Link.Length -gt 0) { $text += "`n" + $Link + "`n" }
    [IO.File]::AppendAllText($Path, $text, $script:DecideUtf8)
}

# One open item on the named plan. Returns the answer's link to the plan. The caller holds the lock.
function Add-NSDecideFollowUp {
    param([string]$NightshiftDir, [string]$Workspace, [string]$DecisionFile, [string]$Title, [string]$DecisionId, [string]$PlanName)
    $key = Get-NSReceiptSlug $PlanName
    if ($key.Length -eq 0) { throw "$PlanName has no letters or digits to name a file by" }
    if (-not (Test-NSLayoutKey $NightshiftDir 'plans')) { throw 'the workspace keeps no plans' }
    $dir = Get-NSLayoutPath $NightshiftDir 'plans'
    $planFile = Join-Path $dir ($key + '.md')
    $exe = (Get-Process -Id $PID).Path
    $planNew = Join-Path $PSScriptRoot 'plan-new.ps1'
    $saved = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $rc = 1
    try {
        $created = & $exe -NoProfile -NonInteractive -File $planNew -Project $Workspace -Name $PlanName 2>&1
        if ($null -ne $LASTEXITCODE) { $rc = $LASTEXITCODE }
    }
    finally { $ErrorActionPreference = $saved }
    if ($rc -ne 0) {
        foreach ($line in @($created)) {
            if ($null -ne $line -and ([string]$line).Length -gt 0) { [Console]::Error.WriteLine([string]$line) }
        }
        throw "plan $PlanName did not take the item"
    }
    if ((Test-NSReparsePoint $planFile) -or -not (Test-Path -LiteralPath $planFile -PathType Leaf)) {
        throw "plan $PlanName did not take the item"
    }
    $taken = New-Object Collections.Generic.List[string]
    foreach ($line in @(Get-NSPunchItemsSection $planFile)) {
        $one = Get-NSItemId $line
        if ($one.Length -gt 0) { $taken.Add($one) }
    }
    $itemId = New-NSItemId $NightshiftDir $taken.ToArray()
    if ([string]::IsNullOrEmpty($itemId)) { throw "plan $PlanName did not take the item" }
    $href = ConvertTo-NSRelativeLink (Split-Path -Parent $planFile) $DecisionFile
    $back = ConvertTo-NSRelativeLink (Split-Path -Parent $DecisionFile) $planFile
    if ([string]::IsNullOrEmpty($href) -or [string]::IsNullOrEmpty($back)) { throw "plan $PlanName did not take the item" }
    $block = "`n- [ ] **$Title** <!-- id: $itemId -->`n  - [$DecisionId]($href)`n"
    $updated = Add-NSArchivePunchItems ([IO.File]::ReadAllText($planFile, $script:DecideUtf8)) $block
    $tmp = $planFile + '.tmp.' + $PID
    try {
        [IO.File]::WriteAllText($tmp, $updated, $script:DecideUtf8)
        Move-Item -LiteralPath $tmp -Destination $planFile -Force
    }
    catch {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
        throw
    }
    return ('[' + $PlanName + '](' + $back + ')')
}

$Id = $Id.Replace("`r", '').Replace("`n", '')
$Answer = $Answer.Replace("`r", '').Replace("`n", '')
$Note = $Note.Replace("`r", '').Replace("`n", '')
$Plan = $Plan.Replace("`r", '').Replace("`n", '')
if ([string]::IsNullOrWhiteSpace($Id)) { Stop-Usage 'an id is required' }
switch ($Answer) {
    'approve' { $status = 'approved' }
    'reject' { $status = 'rejected' }
    'ignore' { $status = 'ignored' }
    'follow-up' { $status = 'follow-up' }
    default { Stop-Usage 'the answer is approve, reject, follow-up or ignore' }
}
if ($Answer -ceq 'follow-up' -and [string]::IsNullOrWhiteSpace($Plan)) { Stop-Usage 'follow-up needs --plan' }

try { $workspace = Resolve-NSWorkspaceRoot $Project }
catch { Stop-Refused "workspace no workspace at $Project" 'run Setup in the project first' }
$ns = Join-Path $workspace '.nightshift'
if ((Test-NSReparsePoint $ns) -or -not (Test-Path -LiteralPath $ns -PathType Container)) {
    Stop-Refused "workspace no .nightshift/ at $workspace" 'run Setup in the project first'
}
if (-not (Test-NSLayoutKey $ns 'decision-index')) {
    Stop-Refused 'layout the workspace keeps no decision files' 'preview the move to run folders with ns migrate-state, make it with -Apply'
}

if ($By.Length -eq 0) { $By = Get-NSGitUserName $workspace }
$By = $By.Replace("`r", '').Replace("`n", '')
if ([string]::IsNullOrWhiteSpace($By)) { Stop-Refused 'name no -By and no Git user name' 'pass -By with the name to put on the answer' }
$dot = ' ' + [char]0x00B7 + ' '
if ($By.Contains($dot)) { Stop-Refused "name $By holds the record's separator" "pass a name without ' $([char]0x00B7) '" }

$mutex = Enter-NSMutex $ns '.lock.d'
if ($null -eq $mutex) { Stop-Refused 'the lock is busy' 'wait, then run ns decide again' }
$failed = ''
try {
    $file = [string](@(Get-NSDecideFiles | Where-Object { (Get-NSDecisionRecordId $_) -ceq $Id }) + '')[0]
    if ($file.Length -eq 0) {
        $open = @(Get-NSDecideFiles | Where-Object { (Get-NSRecordHeaderField $_ 'status') -ceq 'open' } |
                ForEach-Object { Get-NSDecisionRecordId $_ } | Where-Object { -not [string]::IsNullOrEmpty($_) })
        $script:DecideRepair = ('open decisions: ' + ($open -join ' ')).TrimEnd()
        throw "no decision $Id"
    }
    $title = ''
    $body = Get-NSRecordHeaderBody $file
    if (-not [string]::IsNullOrEmpty($body)) {
        $title = ($body -split "`n", 2)[0].TrimEnd([char]13)
        if ($title.StartsWith('# ', [StringComparison]::Ordinal)) { $title = $title.Substring(2) }
    }
    if ([string]::IsNullOrEmpty($title)) { $title = $Id }
    $link = ''
    if ($Answer -ceq 'follow-up') {
        $link = Add-NSDecideFollowUp $ns $workspace $file $title $Id $Plan
    }
    $when = Get-NSLocalNow
    Set-NSRecordHeaderField $file 'status' $status
    Set-NSRecordHeaderField $file 'by' $By
    Set-NSRecordHeaderField $file 'answered' $when
    Add-NSDecideAnswer $file $status $By $Note $link
}
catch {
    $failed = $_.Exception.Message
    if ([string]::IsNullOrEmpty($failed)) { $failed = [string]$_ }
}
finally {
    Exit-NSMutex $mutex
}
if ($failed.Length -gt 0) {
    Stop-Refused $failed $script:DecideRepair
}
# A project-inbox file is not under a run. Deriving the run from it would name the wrong folder.
$runsRoot = Join-Path $ns 'runs'
if ($file.StartsWith($runsRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::Ordinal) -or
    $file.StartsWith($runsRoot + '/', [StringComparison]::Ordinal)) {
    $env:NIGHTSHIFT_RUN = Split-Path -Leaf (Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $file)))
}
try { Update-NSDecisionPages $ns }
catch { Stop-Refused ('the answer is saved, but the decision pages were not rewritten: ' + $_.Exception.Message) 'run ns pages' }
Write-Verdict 'ok' "answer $status $Id by $By"
exit 0
