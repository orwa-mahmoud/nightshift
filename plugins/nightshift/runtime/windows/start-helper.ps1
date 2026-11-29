<#
.SYNOPSIS
  Hand one item of a running shift to a helper worker. Mirrors runtime/start-helper.sh.

.DESCRIPTION
    start-helper.ps1 -Project DIR -Item ID -HostName claude|codex|cursor [-Run PARENT] [-Review]

  The run NIGHTSHIFT_RUN (or -Run) names is the parent: the shift whose coordinator hands the item
  out. The helper is a run of its own, runs/<parent>-helper-<id>/, whose record names its parent and
  its item. It keeps no copy of the parent's contract, deadline or policy, and its receipt, snags,
  parked decisions and shift-log lines go into the parent's records: those keys resolve in the
  parent's folder (state-layout.tsv marks them). Its own folder keeps its record and its worker's
  output log. It works in a worktree of its own, on a branch made
  from the commit the parent's worktree stands on now, and a hidden headless worker of the host works
  it.

  With -Review the run is the item's reviewer instead, runs/<parent>-review-<id>/, with role=review in
  its record: it reads the item, its diff, its receipt and its evidence in a worktree of its own,
  changes nothing, and appends what it finds to the parent's snag log.

  The record is written before the host starts, so a stop-work order written while the helper is
  being launched still finds it: Stop on the parent stops every helper its record names, and this
  launcher stops the helper itself when an order has appeared by the time the worker is running. A
  parent with a stop-work order starts no helper.

  Prints one verdict per line: `ok helper <name>`, then `ok`, `warn` or `refuse` lines, each refusal
  followed by its `repair`.
  Exit: 0 started - 1 refused - 2 usage
#>
param(
    [string]$Project = [Environment]::CurrentDirectory,
    [string]$Item = '',
    [string]$HostName = '',
    [string]$Run = '',
    [switch]$Review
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

# ---------------------------------------------------------------- the helper's run
$role = $(if ($Review) { 'review' } else { 'helper' })
$helper = "$parent-$role-$Item"
if (-not (Test-NSRunName $helper)) { Stop-Refused "helper $helper is not a run folder name" }
$dir = [IO.Path]::Combine($ns, 'runs', $helper)
$claimMutex = Enter-NSMutex $ns "start-helper:$helper"
if ($null -eq $claimMutex) {
    Stop-Refused "helper $helper could not claim its run folder" 'check its status and try again'
}
try {
    if (Test-Path -LiteralPath $dir) {
        Stop-Refused "helper $helper already exists" "check its status; to rerun a finished $role, resolve its branch and remove its worktree and run folder first"
    }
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
# Undo-NSHelperRun - take back the run folder, before the helper has done anything in it.
function Undo-NSHelperRun { Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue }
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
$worker = Get-NSBackgroundWorkerCommand -Workspace $workspace -HostName $HostName -Scope $scope -Prompt $prompt -DeferCursorChat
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
    $worker = Get-NSBackgroundWorkerCommand -Workspace $workspace -HostName $HostName -Scope $scope -Prompt $prompt
    if ($worker.Error.Length -gt 0) { Stop-Refused ('worker ' + $worker.Error) 'work the item in the shift itself' }
}
$armed = Get-NSLayoutPath $ns 'armed'
try { [IO.File]::WriteAllText($armed, '', (New-Object Text.UTF8Encoding($false))) }
catch { Stop-Refused "armed could not write $armed" 'check that .nightshift/ is writable, then run this again' }
$workerPid = Start-NSBackgroundWorker -NightshiftDir $ns -HostName $HostName -WorkTarget $workTarget -Workspace $workspace `
    -CommandName $worker.Name -CommandArguments $worker.Arguments -Session $worker.Session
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
# never worked the item: its run is closed and the coordinator hears its own last words. Mirrors
# start-helper.sh.
$settle = $(if ([string]$env:NIGHTSHIFT_WORKER_SETTLE_SECONDS -match '^[0-9]+$') { [int]$env:NIGHTSHIFT_WORKER_SETTLE_SECONDS } else { Get-NSWorkerSettleSeconds })
for ($waited = 0; $waited -lt $settle -and $null -ne (Get-Process -Id $workerPid -ErrorAction SilentlyContinue); $waited++) {
    Start-Sleep -Seconds 1
}
if ($null -eq (Get-Process -Id $workerPid -ErrorAction SilentlyContinue)) {
    Close-NSHelperRun $ns $helper
    $output = Get-NSLayoutPath $ns 'worker-output'
    $last = ''
    if (Test-Path -LiteralPath $output -PathType Leaf) {
        $last = ((@([IO.File]::ReadAllLines($output) | Where-Object { $_.Trim().Length -gt 0 }) | Select-Object -Last 4) -join ' ') -replace '\s+', ' '
    }
    if ($last.Length -eq 0) { $last = 'it printed nothing' }
    $env:NIGHTSHIFT_RUN = $parent
    try { Write-NSControlLog $ns "helper $helper exited at once: $last" } finally { $env:NIGHTSHIFT_RUN = $helper }
    Stop-Refused "worker the $HostName CLI exited at once: $last" ("work item $Item yourself, or settle what " + $worker.Name + " asks in $workTarget, remove the helper's run folder and worktree, and hand it out again")
}
$env:NIGHTSHIFT_RUN = $parent
try { Write-NSControlLog $ns "helper $helper started on item $Item (pid $workerPid, worktree $workTarget)" }
finally { $env:NIGHTSHIFT_RUN = $helper }
Write-Verdict 'ok' "worker started for $helper (pid $workerPid) in $workTarget"
exit 0
