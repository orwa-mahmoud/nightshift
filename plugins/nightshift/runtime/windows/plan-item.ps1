param(
    [Parameter(Position = 0)][string]$Id = '',
    [string]$Project = '',
    [string]$From = '',
    [string]$To = '',
    [switch]$Copy
)

# plan-item.ps1 - move or copy one item from one plan into another. Mirrors plan-item.sh.
#   plan-item.ps1 -Project DIR <id> -From PLAN -To PLAN [-Copy]
# The id is the <!-- id: ... --> comment on the item's line. The block is that line and the
# lines under it, up to the next top-level box or heading. It is inserted at the end of the
# target plan's ## Items section. A target plan that does not exist is created the same way
# plan-new starts a plan. A copy leaves the source plan untouched and gives the new block a
# fresh id. A move writes the target plan first and the source plan second, both while the
# site lock is held, so a failure leaves the item in the source plan.
# A ticked item stays in its plan: untick it, then move it. A name that has no waiting plan
# file, and is a live run's punch list, is left alone: stop that run, then move the item.
# Prints `moved <id> <path>` or `copied <id> <new-id> <path>`.
# Exit: 0 done - 1 usage/resolve/write - 2 refused

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}
$script:PlanUtf8 = New-Object Text.UTF8Encoding($false)

function Stop-PlanItem {
    param([int]$Code, [string]$Message, [string]$Fix = '')
    [Console]::Error.WriteLine('plan-item: ' + $Message)
    if ($Fix.Length -gt 0) { [Console]::Error.WriteLine('plan-item: ' + $Fix) }
    exit $Code
}

# The run whose live punch list carries this plan name, or 'workspace' when the one punch
# list does. '' when the name is not a live punch list.
function Get-PlanLiveRun {
    param([string]$NightshiftDir, [string]$Key)
    $saved = $env:NIGHTSHIFT_RUN
    $found = ''
    try {
        if (Test-NSLayoutPerRun $NightshiftDir 'punch-list') {
            foreach ($run in @(Get-NSLayoutRuns $NightshiftDir)) {
                $env:NIGHTSHIFT_RUN = $run
                if (-not (Test-NSLayoutLive $NightshiftDir)) { continue }
                $punch = Get-NSLayoutPath $NightshiftDir 'punch-list'
                if ((Test-NSReparsePoint $punch) -or -not (Test-Path -LiteralPath $punch -PathType Leaf)) { continue }
                if ((Get-NSReceiptSlug (Get-NSShiftName $punch)) -ceq $Key) { $found = $run; break }
            }
        }
        elseif (Test-NSLayoutLive $NightshiftDir) {
            $punch = Get-NSLayoutPath $NightshiftDir 'punch-list'
            if (-not (Test-NSReparsePoint $punch) -and (Test-Path -LiteralPath $punch -PathType Leaf)) {
                if ((Get-NSReceiptSlug (Get-NSShiftName $punch)) -ceq $Key) { $found = 'workspace' }
            }
        }
    }
    finally {
        if ([string]::IsNullOrEmpty($saved)) { Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue }
        else { $env:NIGHTSHIFT_RUN = $saved }
    }
    return $found
}

function Stop-LivePlan {
    param([string]$Name, [string]$Live)
    if ($Live -ceq 'workspace') {
        Stop-PlanItem 2 "$Name is the live punch list" 'stop the shift with ns stop-shift, then move the item'
    }
    Stop-PlanItem 2 "$Name is the punch list of live run $Live" "stop that run with ns stop-shift --run $Live, then move the item"
}

# Replace the plan with the text, via a temporary file beside it. False when the write fails.
function Write-PlanText {
    param([string]$Path, [AllowEmptyString()][string]$Text)
    $tmp = $Path + '.tmp.' + $PID
    try {
        [IO.File]::WriteAllText($tmp, $Text, $script:PlanUtf8)
        $null = Move-Item -LiteralPath $tmp -Destination $Path -Force
        return $true
    }
    catch {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
        return $false
    }
}

$Id = $Id.Replace("`r", '').Replace("`n", '')
$From = $From.Replace("`r", '').Replace("`n", '')
$To = $To.Replace("`r", '').Replace("`n", '')
if ([string]::IsNullOrWhiteSpace($Project)) { Stop-PlanItem 1 '--project is required' }
if ([string]::IsNullOrWhiteSpace($Id)) { Stop-PlanItem 1 'an item id is required' }
if ([string]::IsNullOrWhiteSpace($From)) { Stop-PlanItem 1 '--from is required' }
if ([string]::IsNullOrWhiteSpace($To)) { Stop-PlanItem 1 '--to is required' }
if ($Id -cnotmatch '^[a-z0-9]+$') { Stop-PlanItem 1 'the id is letters and digits' }

$pluginRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).ProviderPath
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)

try { $workspace = Resolve-NSWorkspaceRoot $Project }
catch { Stop-PlanItem 1 "no workspace at $Project" }
$ns = Join-Path $workspace '.nightshift'
if (-not (Test-Path -LiteralPath $ns -PathType Container) -or (Test-NSReparsePoint $ns)) {
    Stop-PlanItem 1 "no .nightshift/ at $workspace - run Setup first"
}
if (-not (Test-NSLayoutKey $ns 'plans')) {
    Stop-PlanItem 2 'this workspace keeps plans in its drafting table; ns migrate-state moves it to the layout with plan files'
}
$dir = Get-NSLayoutPath $ns 'plans'
if ((Test-Path -LiteralPath $dir) -and ((Test-NSReparsePoint $dir) -or -not (Test-Path -LiteralPath $dir -PathType Container))) {
    Stop-PlanItem 2 ((Get-NSLayoutName $ns 'plans') + ' is not a folder')
}
$fromKey = Get-NSReceiptSlug $From
$toKey = Get-NSReceiptSlug $To
if ($fromKey.Length -eq 0) { Stop-PlanItem 1 "$From has no letters or digits to name a file by" }
if ($toKey.Length -eq 0) { Stop-PlanItem 1 "$To has no letters or digits to name a file by" }
if ($fromKey -ceq $toKey) { Stop-PlanItem 2 "the item is already in $From" 'pass a different plan' }

$srcRel = (Get-NSLayoutName $ns 'plans') + '/' + $fromKey + '.md'
$dstRel = (Get-NSLayoutName $ns 'plans') + '/' + $toKey + '.md'
$src = Join-Path $dir ($fromKey + '.md')
$dst = Join-Path $dir ($toKey + '.md')

$mutex = Enter-NSMutex $ns '.lock.d'
if ($null -eq $mutex) { Stop-PlanItem 1 'the lock is busy' }
try {
    if ((Test-NSReparsePoint $src) -or ((Test-Path -LiteralPath $src) -and -not (Test-Path -LiteralPath $src -PathType Leaf))) {
        Stop-PlanItem 2 "$srcRel is not a plain file"
    }
    if (-not (Test-Path -LiteralPath $src -PathType Leaf)) {
        $live = Get-PlanLiveRun $ns $fromKey
        if (-not [string]::IsNullOrEmpty($live)) { Stop-LivePlan $From $live }
        Stop-PlanItem 2 "no plan named $From in $(Get-NSLayoutName $ns 'plans')" 'list the waiting plans with ns plan-enter'
    }

    $sourceText = [IO.File]::ReadAllText($src, $script:PlanUtf8)
    $block = Get-NSArchivePunchItems 'one' $sourceText $Id
    if ([string]::IsNullOrEmpty($block)) { Stop-PlanItem 2 "no item $Id in $srcRel" }
    $first = $block.Split([char]"`n")[0].TrimEnd([char]"`r")
    if ($first -cmatch '^- \[[xX]\]') {
        Stop-PlanItem 2 "$Id is ticked in $From" 'untick it, then move it, or leave it in the plan'
    }

    if ((Test-NSReparsePoint $dst) -or ((Test-Path -LiteralPath $dst) -and -not (Test-Path -LiteralPath $dst -PathType Leaf))) {
        Stop-PlanItem 2 "$dstRel is not a plain file"
    }
    if (-not (Test-Path -LiteralPath $dst -PathType Leaf)) {
        $live = Get-PlanLiveRun $ns $toKey
        if (-not [string]::IsNullOrEmpty($live)) { Stop-LivePlan $To $live }
        $exe = (Get-Process -Id $PID).Path
        $planNew = Join-Path $PSScriptRoot 'plan-new.ps1'
        $prev = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            $created = & $exe -NoProfile -NonInteractive -File $planNew -Project $workspace -Name $To 2>&1
            $rc = $LASTEXITCODE
        }
        finally { $ErrorActionPreference = $prev }
        if ($rc -ne 0) {
            if ($null -ne $created) {
                foreach ($line in @($created)) {
                    if ($null -ne $line -and ([string]$line).Length -gt 0) { [Console]::Error.WriteLine([string]$line) }
                }
            }
            exit $rc
        }
        if ((Test-NSReparsePoint $dst) -or -not (Test-Path -LiteralPath $dst -PathType Leaf)) {
            Stop-PlanItem 1 "could not write $dstRel"
        }
    }

    $targetText = [IO.File]::ReadAllText($dst, $script:PlanUtf8)
    $skip = $false
    if (-not $Copy) {
        $existing = Get-NSArchivePunchItems 'one' $targetText $Id
        if (-not [string]::IsNullOrEmpty($existing)) {
            if ($existing -cne $block) {
                Stop-PlanItem 2 "$dstRel already has item $Id" 'copy it with --copy so the new item gets its own id'
            }
            $skip = $true
        }
    }

    $newId = ''
    if ($Copy) {
        $taken = New-Object System.Collections.Generic.List[string]
        foreach ($planPath in @($src, $dst)) {
            foreach ($line in @(Get-NSPunchItemsSection $planPath)) {
                if ($line -cnotmatch '^- \[[ xX-]\]') { continue }
                $oneId = Get-NSItemId $line
                if ($oneId.Length -gt 0 -and -not $taken.Contains($oneId)) { [void]$taken.Add($oneId) }
            }
        }
        $newId = New-NSItemId $ns $taken.ToArray()
        if ([string]::IsNullOrEmpty($newId)) { Stop-PlanItem 1 'could not give the copy an id' }
        $block = [regex]::Replace($block, ('id:[ \t]*' + [regex]::Escape($Id)), ('id: ' + $newId), 1)
        if (-not $block.Contains('id: ' + $newId)) { Stop-PlanItem 1 'could not give the copy an id' }
    }

    # The target plan is written first. The source plan loses the item only after that write is
    # in place, so a failure leaves the item in the source plan. A blank line ahead of the block
    # keeps it apart from the item above it; the item lines are the ones read from the source.
    if (-not $skip) {
        $updated = Add-NSArchivePunchItems $targetText ("`n" + $block)
        if ([string]::IsNullOrEmpty($updated) -or -not (Write-PlanText $dst $updated)) {
            Stop-PlanItem 1 "could not write $dstRel"
        }
    }
    if (-not $Copy) {
        $rest = Get-NSArchivePunchItems 'without' $sourceText $Id
        if ([string]::IsNullOrEmpty($rest) -or -not (Write-PlanText $src $rest)) {
            Stop-PlanItem 1 "could not update $srcRel; $Id is in both plans" 'run the move again'
        }
    }
}
finally {
    Exit-NSMutex $mutex
}

if ($Copy) { Write-Output "copied $Id $newId $dstRel" }
else { Write-Output "moved $Id $dstRel" }
exit 0
