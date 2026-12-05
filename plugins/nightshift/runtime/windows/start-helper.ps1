<#
.SYNOPSIS
  Hand one item of a running shift to a helper worker. Mirrors runtime/start-helper.sh.

.DESCRIPTION
    start-helper.ps1 -Project DIR -Item ID -HostName claude|codex|cursor [-Run PARENT] [-Review]
                     [-Model NAME] [-Effort LEVEL] [-- CLI-arg...]

  The run NIGHTSHIFT_RUN (or -Run) names is the parent: the shift whose coordinator hands the item
  out. The helper is a run of its own, named <parent>-helper-<id>, living in
  runs/<parent>/helpers/helper-<id>/. Its record names its parent and its item. It keeps no copy of
  the parent's contract, deadline or policy, and its receipt, snags, parked decisions and shift-log
  lines go into the parent's records: those keys resolve in the parent's folder (state-layout.tsv
  marks them). Its own folder keeps its record and its worker's output log. It works in a worktree
  of its own, on a branch made from the commit the parent's worktree stands on now, and a hidden
  headless worker of the host works it. A helper folder already at runs/<parent>-helper-<id>/ is
  left there and still found.

  With -Review the run is the item's reviewer instead, runs/<parent>/helpers/review-<id>/, named
  <parent>-review-<id>, with role=review in its record: it reads the item, its diff, its receipt
  and its evidence in a worktree of its own, changes nothing, and appends what it finds to the
  parent's snag log.

  The record is written before the host starts, so a stop-work order written while the helper is
  being launched still finds it: Stop on the parent stops every helper its record names, and this
  launcher stops the helper itself when an order has appeared by the time the worker is running. A
  parent with a stop-work order starts no helper.

  -Model and -Effort are the common spelling. Each host puts them on its own command line.
  Anything after -- is passed to the host CLI as written, just before its prompt, and wins over
  that spelling. A flag the command omits comes from workers.helper, or from workers.reviewer
  when -Review is set. An empty value there leaves that flag off. An explicit flag wins over
  the role, and anything after -- wins over both.
  A helper that exits at once on a usage limit is started again on the next Fallback entry:
  the item's line, then the contract's, then workers.helper.fallback. The receipt names both.
  A branch that already has a commit is kept, and that launch is not replaced.
  A worker that exits at once is cleared: its worktree goes,
  and its branch too when that branch has no commit of its own, and the refusal prints the CLI's
  own message and the command to retry with.

  Prints one verdict per line: `ok helper <name>`, then `ok`, `warn` or `refuse` lines, each refusal
  followed by its `repair`.
  Exit: 0 started - 1 refused - 2 usage
#>
param(
    [string]$Project = [Environment]::CurrentDirectory,
    [string]$Item = '',
    [string]$HostName = '',
    [string]$Run = '',
    [switch]$Review,
    [AllowEmptyString()][string]$Model = '',
    [AllowEmptyString()][string]$Effort = '',
    [Parameter(ValueFromRemainingArguments = $true)]
    [AllowEmptyCollection()]
    [string[]]$CliRest = @()
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$pluginRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).ProviderPath
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

function Write-Verdict { param([string]$Kind, [string]$Text) [Console]::Out.Write($Kind + ' ' + $Text + "`n") }
function Stop-Refused {
    param([string]$Text, [string]$Repair = '')
    Write-Verdict 'refuse' $Text
    if ($Repair.Length -gt 0) { Write-Verdict 'repair' $Repair }
    exit 1
}

if ($Item -cnotmatch '^[a-z0-9]+$') {
    [Console]::Error.WriteLine('start-helper: -Item needs the item id, the letters and digits of its <!-- id: --> comment'); exit 2
}
if (@('claude', 'codex', 'cursor') -notcontains $HostName) {
    [Console]::Error.WriteLine('start-helper: -HostName must be claude, codex or cursor'); exit 2
}
$cliArgs = Get-NSCliArguments $CliRest

try { $workspace = Resolve-NSWorkspaceRoot $Project }
catch { Stop-Refused "workspace no workspace at $Project" 'run Setup in the project first' }
$ns = Join-Path $workspace '.nightshift'
if (-not (Test-Path -LiteralPath $ns -PathType Container) -or (Test-NSReparsePoint $ns)) {
    Stop-Refused "workspace no .nightshift/ at $workspace" 'run Setup in the project first'
}
if (-not (Test-NSLayoutPerRun $ns 'punch-list')) {
    Stop-Refused 'layout this workspace keeps one shift at a time' 'preview the move to run folders with ns migrate-state, make it with -Apply, then run this again'
}
$choice = Select-NSRunChoice $ns $Run
if ($choice.Code -ne 0) { Stop-Refused ('run ' + $choice.Error) 'name the shift that hands the item out with -Run or NIGHTSHIFT_RUN' }
$parent = [string]$env:NIGHTSHIFT_RUN
if ((Get-NSLayoutHelperField $ns $parent 'parent').Length -gt 0) {
    Stop-Refused "run $parent is itself a helper" 'hand items out from the shift that started it'
}
if (-not (Test-NSLayoutLive $ns)) { Stop-Refused "run $parent is not on shift" 'start the shift first; a helper works an item of a running shift' }
if (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'stop')) {
    Stop-Refused "stop a stop-work order is in place for $parent, so no helper starts" 'start the shift again first'
}
$openIds = @(Get-NSItemRows (Get-NSLayoutPath $ns 'punch-list') 'open' | ForEach-Object { $_.Id })
if ($openIds -cnotcontains $Item) {
    Stop-Refused ("item no open item with id $Item in " + (Get-NSLayoutName $ns 'punch-list')) 'pass the id of an open item, from its <!-- id: --> comment'
}
# A model or effort the command did not name comes from this role. Resolved while the parent run
# is still current, so a member file selected for that shift still applies. -HostName stays required.
# A relaunch from a fallback entry already carries that entry's model and effort.
$roleKey = 'helper'
if ($Review) { $roleKey = 'reviewer' }
if ([string]::IsNullOrEmpty($env:NIGHTSHIFT_FALLBACK_TRIED)) {
    if ($Model.Length -eq 0) {
        $picked = (Get-NSPolicyGroupSetting $workspace "workers.$roleKey.model")['value']
        if ($null -ne $picked -and "$picked".Length -gt 0 -and "$picked" -cne 'null') { $Model = "$picked" }
    }
    if ($Effort.Length -eq 0) {
        $picked = (Get-NSPolicyGroupSetting $workspace "workers.$roleKey.effort")['value']
        if ($null -ne $picked -and "$picked".Length -gt 0 -and "$picked" -cne 'null') { $Effort = "$picked" }
    }
}
if ($Model.Length -gt 0 -or $Effort.Length -gt 0) {
    $launchChoice = Resolve-NSWorkerLaunchChoice $HostName $Model $Effort @($cliArgs)
    if ($launchChoice.Error.Length -gt 0) {
        Stop-Refused ('worker ' + $launchChoice.Error) 'change the model or the effort, then run this again'
    }
}

# ---------------------------------------------------------------- the helper's run
$role = $(if ($Review) { 'review' } else { 'helper' })
$helper = "$parent-$role-$Item"
if (-not (Test-NSRunName $helper)) { Stop-Refused "helper $helper is not a run folder name" }
$parentRel = Get-NSLayoutRunDir $ns $parent
if ($parentRel.Length -eq 0) { Stop-Refused "run $parent has no folder" 'start the shift first; a helper works an item of a running shift' }
$dirRel = $parentRel + '/helpers/' + $role + '-' + $Item
$dir = Join-NSPath $ns ($dirRel.Replace('/', [IO.Path]::DirectorySeparatorChar))
$legacy = [IO.Path]::Combine($ns, 'runs', $helper)
$claimMutex = Enter-NSMutex $ns "start-helper:$helper"
if ($null -eq $claimMutex) {
    Stop-Refused "helper $helper could not claim its run folder" 'check its status and try again'
}
try {
    if ((Test-Path -LiteralPath $dir) -or (Test-Path -LiteralPath $legacy)) {
        Stop-Refused "helper $helper already exists" "check its status; to rerun a finished $role, resolve its branch and remove its worktree and run folder first"
    }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $dir) -Force -ErrorAction Stop
    $null = New-Item -ItemType Directory -Path $dir -ErrorAction Stop
}
catch {
    Stop-Refused ("helper could not make ${dir}: " + $_.Exception.Message) 'check that .nightshift/ is writable, then run this again'
}
finally {
    Exit-NSMutex $claimMutex
}
$env:NIGHTSHIFT_RUN = $helper
$record = Get-NSLayoutPath $ns 'helper'
# Undo-NSHelperRun - take back the run folder. Once the helper has a worktree, take that back too,
# and its branch when that branch has no commit of its own. KeptHelperBranch names a branch that was
# left because it has a commit, or because it is the checkout's current branch.
$script:KeptHelperBranch = ''
function Undo-NSHelperRun {
    $script:KeptHelperBranch = ''
    $recordPath = ''
    try { $recordPath = Get-NSLayoutPath $ns 'shift-worktree' } catch { $recordPath = '' }
    $wt = ''
    $branch = ''
    $base = ''
    $checkout = ''
    if ($recordPath.Length -gt 0 -and (Test-Path -LiteralPath $recordPath -PathType Leaf) -and -not (Test-NSReparsePoint $recordPath)) {
        $wt = Get-NSShiftWorktreeField $workspace 'path'
        $branch = Get-NSShiftWorktreeField $workspace 'branch'
        $base = Get-NSShiftWorktreeField $workspace 'base'
        $checkout = Get-NSShiftWorktreeField $workspace 'checkout'
    }
    if ($wt.Length -gt 0 -and $wt -cne $workspace -and $wt -cne $checkout -and (Test-Path -LiteralPath $wt)) {
        if ($checkout.Length -gt 0 -and (Test-Path -LiteralPath $checkout -PathType Container)) {
            $null = Invoke-NSGitCommand $checkout @('worktree', 'remove', '--force', $wt)
            if (Test-Path -LiteralPath $wt) { Remove-Item -LiteralPath $wt -Recurse -Force -ErrorAction SilentlyContinue }
            $null = Invoke-NSGitCommand $checkout @('worktree', 'prune')
        }
        else { Remove-Item -LiteralPath $wt -Recurse -Force -ErrorAction SilentlyContinue }
    }
    if ($checkout.Length -gt 0 -and (Test-Path -LiteralPath $checkout -PathType Container) -and $branch.Length -gt 0 -and $base.Length -gt 0) {
        $tip = Invoke-NSGitCommand $checkout @('rev-parse', '--verify', '--quiet', "refs/heads/$branch")
        $tipText = ([string]$tip.Text).Trim()
        $current = Invoke-NSGitCommand $checkout @('symbolic-ref', '--quiet', '--short', 'HEAD')
        $currentText = ([string]$current.Text).Trim()
        if ($tip.ExitCode -eq 0 -and $tipText.Length -gt 0 -and $tipText -ceq $base -and $branch -cne $currentText) {
            $null = Invoke-NSGitCommand $checkout @('branch', '-D', $branch)
        }
        elseif ($tip.ExitCode -eq 0 -and $tipText.Length -gt 0) { $script:KeptHelperBranch = $branch }
    }
    Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
    $helpersDir = Split-Path -Parent $dir
    if ((Test-Path -LiteralPath $helpersDir -PathType Container) -and -not (Get-ChildItem -LiteralPath $helpersDir -Force -ErrorAction SilentlyContinue)) {
        Remove-Item -LiteralPath $helpersDir -Force -ErrorAction SilentlyContinue
    }
}
function Get-HelperRetryCommand {
    $parts = New-Object Collections.Generic.List[string]
    $parts.Add('ns'); $parts.Add('start-helper'); $parts.Add('--item'); $parts.Add((Format-NSRetryArgument $Item))
    $parts.Add('--host'); $parts.Add((Format-NSRetryArgument $HostName))
    if ($Review) { $parts.Add('--review') }
    if ($Model.Length -gt 0) { $parts.Add('--model'); $parts.Add((Format-NSRetryArgument $Model)) }
    if ($Effort.Length -gt 0) { $parts.Add('--effort'); $parts.Add((Format-NSRetryArgument $Effort)) }
    $parts.Add('--')
    foreach ($extra in $cliArgs) { $parts.Add((Format-NSRetryArgument $extra)) }
    return ($parts -join ' ')
}
try {
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $record) -Force
    $lines = @("parent=$parent", "item=$Item")
    if ($Review) { $lines += 'role=review' }
    $null = Write-NSAtomicLines -Path $record -Lines $lines
}
catch {
    Undo-NSHelperRun
    Stop-Refused ('helper could not write its record ' + (Get-NSLayoutName $ns 'helper')) 'check that .nightshift/ is writable, then run this again'
}

# Resolve the host with the helper's inherited policy before preparing a worktree.
$prompt = "Nightshift helper: you are run $helper, a helper of the shift $parent. Work only item $Item of its punch list, in this worktree, as the Helpers section of the nightshift skill says: read it with ns punch-list item $Item, commit on this branch, write the item's receipt, never tick it, then stop."
if ($Review) {
    $prompt = "Nightshift reviewer: you are run $helper, the reviewer of item $Item of the shift $parent, as the Helpers section of the nightshift skill says. Read the item with ns punch-list item $Item, the changes that made it in this worktree, its receipt and any evidence. Change no file and make no commit. Append each finding, or that you found none, to the shift's snag log, then stop."
}
$scope = Get-NSRecoveryEffectiveScope $workspace $HostName
$worker = Get-NSBackgroundWorkerCommand -Workspace $workspace -HostName $HostName -Scope $scope -Prompt $prompt -DeferCursorChat -Model $Model -Effort $Effort -ExtraArguments @($cliArgs)
if ($worker.Error.Length -gt 0) {
    Undo-NSHelperRun
    Stop-Refused ('worker ' + $worker.Error) 'work the item in the shift itself'
}
if ($null -eq (Get-Command $worker.Name -ErrorAction SilentlyContinue)) {
    Undo-NSHelperRun
    Stop-Refused ('worker ' + $worker.Name + ' is not installed or not on PATH') "install and sign in to the $HostName CLI, or work the item in the shift itself"
}
Write-Verdict 'ok' "helper $helper"

# The helper's worktree, made the way the Start worktree phase makes a run's, from the parent's
# current commit.
$shell = (Get-Process -Id $PID).Path
$out = @(& $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'start-preflight.ps1') -Project $workspace -Phase worktree 2>&1)
$code = $LASTEXITCODE
foreach ($line in $out) {
    $text = [string]$line
    if ($text -cmatch '^(warn|refuse|explain|repair|ok worktree) ') { [Console]::Out.Write($text + "`n") }
}
if ($code -ne 0) {
    Undo-NSHelperRun
    Stop-Refused 'worktree the helper has no worktree' 'fix what the worktree step named, then run this again'
}
$workTarget = Resolve-NSWorkTarget $workspace
$env:NIGHTSHIFT_RUN = $parent
try { $parentTarget = Resolve-NSWorkTarget $workspace } catch { $parentTarget = '' }
finally { $env:NIGHTSHIFT_RUN = $helper }
if ($workTarget -ceq $parentTarget) {
    Undo-NSHelperRun
    Stop-Refused "worktree $parent works without a worktree of its own, so a helper would write the same files" "set shift.isolation to worktree in the run's rules file and start the shift again, or work the item in the shift itself"
}

# ---------------------------------------------------------------- the helper's worker
# The native Cursor command has no arguments until the launcher creates its CLI chat.
if ($worker.Arguments.Count -eq 0) {
    $worker = Get-NSBackgroundWorkerCommand -Workspace $workspace -HostName $HostName -Scope $scope -Prompt $prompt -Model $Model -Effort $Effort -ExtraArguments @($cliArgs)
    if ($worker.Error.Length -gt 0) { Stop-Refused ('worker ' + $worker.Error) 'work the item in the shift itself' }
}
$armed = Get-NSLayoutPath $ns 'armed'
try { [IO.File]::WriteAllText($armed, '', (New-Object Text.UTF8Encoding($false))) }
catch { Stop-Refused "armed could not write $armed" 'check that .nightshift/ is writable, then run this again' }
$workerPid = Start-NSBackgroundWorker -NightshiftDir $ns -HostName $HostName -WorkTarget $workTarget -Workspace $workspace `
    -CommandName $worker.Name -CommandArguments $worker.Arguments -Session $worker.Session -Model $worker.Model -Effort $worker.Effort -ExtraArguments $cliArgs.ToArray()
if ($workerPid -le 0) {
    Remove-Item -LiteralPath $armed -Force -ErrorAction SilentlyContinue
    Stop-Refused "worker the $HostName CLI could not be started headless" ('check that ' + $worker.Name + " is installed and signed in; the helper's worktree $workTarget is left as it is")
}
# A stop-work order that arrived while the worker was being started reaches it now.
$env:NIGHTSHIFT_RUN = $parent
try { $parentStop = Get-NSLayoutPath $ns 'stop' } finally { $env:NIGHTSHIFT_RUN = $helper }
if ((Test-Path -LiteralPath $parentStop) -or (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'stop'))) {
    $null = Stop-NSHelper $ns $helper 'stopped with its shift'
    Stop-Refused "stop a stop-work order arrived while $helper was starting, so it was stopped" 'start the shift again before handing items out'
}
# A worker that exits at once (a CLI stopped by a prompt it cannot answer headless, a missing sign-in)
# never worked the item. Clear it so a retry starts at once, and show the CLI's whole message.
# Mirrors start-helper.sh.
$settle = $(if ([string]$env:NIGHTSHIFT_WORKER_SETTLE_SECONDS -match '^[0-9]+$') { [int]$env:NIGHTSHIFT_WORKER_SETTLE_SECONDS } else { Get-NSWorkerSettleSeconds })
if (-not (Test-NSWorkerSettled (Get-NSLayoutPath $ns 'worker-result') $workerPid $settle)) {
    $last = Get-NSWorkerCliText (Get-NSLayoutPath $ns 'worker-output')
    $env:NIGHTSHIFT_RUN = $parent
    try { Write-NSControlLog $ns "helper $helper exited at once: $last" } finally { $env:NIGHTSHIFT_RUN = $helper }
    $nextHost = ''
    $nextModel = ''
    $nextEffort = ''
    $tried = [string]$env:NIGHTSHIFT_FALLBACK_TRIED
    if (-not $Review -and (Test-NSWorkerUsageLimit $last)) {
        $piece = $HostName + "`t" + $Model + "`t" + $Effort
        if ($tried.Length -eq 0) { $tried = $piece } else { $tried = $tried + ';' + $piece }
        $env:NIGHTSHIFT_RUN = $parent
        try { $next = [string](Get-NSItemFallbackNext $workspace $Item $tried) }
        finally { $env:NIGHTSHIFT_RUN = $helper }
        if ($next.Length -gt 0) {
            $bits = $next.Split([char]9)
            $nextHost = $bits[0]
            if ($bits.Length -gt 1) { $nextModel = $bits[1] }
            if ($bits.Length -gt 2) { $nextEffort = $bits[2] }
        }
    }
    Undo-NSHelperRun
    if ((@('claude', 'codex', 'cursor') -contains $nextHost) -and $script:KeptHelperBranch.Length -eq 0) {
        $env:NIGHTSHIFT_RUN = $parent
        try {
            Write-NSItemFallbackNote $workspace $Item $HostName $Model $Effort $nextHost $nextModel $nextEffort
            Write-NSControlLog $ns "helper $helper left $HostName on a usage limit; $nextHost took over"
        }
        finally { $env:NIGHTSHIFT_RUN = $helper }
        $env:NIGHTSHIFT_RUN = $parent
        $env:NIGHTSHIFT_FALLBACK_TRIED = $tried
        $relaunch = @('-NoProfile', '-NonInteractive', '-File', $PSCommandPath, '-Project', $workspace, '-Item', $Item, '-HostName', $nextHost)
        if ($nextModel.Length -gt 0) { $relaunch += @('-Model', $nextModel) }
        if ($nextEffort.Length -gt 0) { $relaunch += @('-Effort', $nextEffort) }
        & (Get-Process -Id $PID).Path @relaunch
        exit $LASTEXITCODE
    }
    if ($script:KeptHelperBranch.Length -gt 0) {
        Stop-Refused "worker the $HostName CLI exited at once: $last" "its branch $($script:KeptHelperBranch) has a commit of its own and was kept; the worktree was removed"
    }
    Stop-Refused "worker the $HostName CLI exited at once: $last" "read the message and the CLI's --help, add the option after --, and retry: $(Get-HelperRetryCommand)"
}
$env:NIGHTSHIFT_RUN = $parent
try { Write-NSControlLog $ns "helper $helper started on item $Item (pid $workerPid, worktree $workTarget)" }
finally { $env:NIGHTSHIFT_RUN = $helper }
Write-Verdict 'ok' "worker started for $helper (pid $workerPid) in $workTarget"
exit 0
