<#
.SYNOPSIS
  The Start skill's one preflight on native Windows.

.DESCRIPTION
  Mirrors runtime/start-preflight.sh. Prints one verdict per line:

    ok <topic> <detail>      a resolved fact the skill may report
    warn <topic> <detail>    arm anyway, but say this to the owner
    refuse <topic> <detail>  do not arm
    repair <text>            the exact repair for the refusal above it

  The verdict sentence is byte-identical to the POSIX helper; only interpolated
  paths and a parser's own diagnostic tail differ. Phase preflight covers
  everything before .shift-armed; phase snapshot records the plain Start's shift
  policy right before arming; phase worktree gives a shift.isolation worktree
  shift its own worktree and branch, after the snapshot and before arming; phase
  bind checks that one plugin copy answers the session and classifies the Codex
  identity, after the binding probe and before the watchman.

  Exit: 0 may arm - 1 refused - 2 usage
#>
param(
    [string]$Project = [Environment]::CurrentDirectory,
    [string]$HostName = '',
    [ValidateSet('preflight', 'snapshot', 'worktree', 'bind')]
    [string]$Phase = 'preflight',
    [switch]$DryRun
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

$script:Refused = $false
function Write-Verdict {
    param([string]$Text)
    [Console]::Out.Write($Text + "`n")
}
function Write-Ok { param([string]$Text) Write-Verdict "ok $Text" }
function Write-Repair { param([string]$Text) Write-Verdict "repair $Text" }

$script:ExplainFile = Join-Path $pluginRoot 'lib/preflight-explain.txt'

# A warn or a refuse carries its own explanation, so no verdict site has to remember to print one.
# `ok` lines get none: a resolved fact explains itself.
function Write-Explain {
    param([string]$Text)
    $topic = Get-NSExplainTopic $Text
    foreach ($line in (Get-NSExplainLines $script:ExplainFile 'explain' $topic)) {
        Write-Verdict "explain $topic $line"
    }
    foreach ($line in (Get-NSExplainLines $script:ExplainFile 'repair' $topic)) {
        Write-Verdict "repair $line"
    }
}
function Write-Warn {
    param([string]$Text)
    Write-Verdict "warn $Text"
    Write-Explain $Text
}
function Invoke-NSPreflightUsageHandover {
    param([Parameter(Mandatory = $true)][string]$Kind, [AllowEmptyString()][string]$ShiftId)
    $global:NSUsageHandoverError = ''
    $dest = $(if ($Kind -ceq 'keep') { Copy-NSUsageSnapshot $ns $ShiftId } else { Move-NSUsageRetire $ns $ShiftId })
    if (-not [string]::IsNullOrEmpty([string]$global:NSUsageHandoverError)) {
        $first = ([string]$global:NSUsageHandoverError).Split([char]10)[0].TrimEnd("`r")
        $verb = $(if ($Kind -ceq 'keep') { 'kept' } else { 'set aside' })
        Write-Warn "usage readings of shift $ShiftId could not be $verb - $first"
    }
    return $dest
}
function Write-Refuse {
    param([string]$Text)
    $script:Refused = $true
    Write-Verdict "refuse $Text"
    Write-Explain $Text
}

# A verdict line a host's own check returned, through the writer its first word names.
function Write-NSVerdictLine {
    param([AllowEmptyString()][string]$Line)
    $kind, $text = $Line -split ' ', 2
    switch -CaseSensitive ($kind) {
        'ok' { Write-Ok $text }
        'warn' { Write-Warn $text }
        'refuse' { Write-Refuse $text }
        'repair' { Write-Repair $text }
        default { throw "nightshift: a host check returned an unknown verdict: $Line" }
    }
}

if ([string]::IsNullOrEmpty($HostName)) { $HostName = Get-NSEnvHost "$pluginRoot" }
if ($HostName -cne 'unknown' -and $HostName -cnotin (Get-NSHostNames)) {
    [Console]::Error.WriteLine("start-preflight: no host named '$HostName' (expected one of: $((Get-NSHostNames) -join ', '), or unknown)")
    exit 2
}

try {
    $hostRoot = Resolve-NSCanonicalPath $Project
}
catch {
    Write-Refuse "workspace cannot resolve the project path $Project"
    Write-Repair 'invoke Start from the host-opened project folder'
    exit 1
}

$workspace = $hostRoot
$linkPath = Join-Path $hostRoot '.nightshift-link'
if (Test-NSPathEntry $linkPath) {
    try {
        $workspace = Resolve-NSWorkspaceRoot $hostRoot
        Write-Ok "link $hostRoot -> $workspace"
    }
    catch {
        Write-Refuse 'link .nightshift-link does not name one existing Nightshift workspace'
        Write-Repair 'rewrite .nightshift-link with one absolute path to a directory that already holds .nightshift/, or run link-workspace with an owner-provided path'
        exit 1
    }
}

$ns = Join-Path $workspace '.nightshift'
Write-Ok "host $HostName"
Write-Ok "workspace $workspace"

if (-not (Test-Path -LiteralPath $ns -PathType Container) -or (Test-NSReparsePoint $ns)) {
    Write-Refuse "workspace no usable .nightshift/ at $workspace"
    Write-Repair 'run Nightshift setup in this project before starting a shift'
    exit 1
}

# Hooks keep their bookkeeping in whatever folder the host opened, so a .nightshift/ alone is not
# a site. Setup leaves at least one of these behind; with none of them there is no shift here.
$siteKeys = @('punch-list', 'rules', 'work-orders', 'drafting-table', 'work-mode', 'work-target')
if (-not ($siteKeys | Where-Object { Test-NSPathEntry (Get-NSLayoutPath $ns $_) })) {
    Write-Refuse "workspace $workspace has no Nightshift site - .nightshift/ holds no punch list, rules, staged work or work target"
    Write-Repair "if the shift lives in another folder, link it from here with ns link-workspace --host-root `"$hostRoot`" --workspace <that folder>, then run Start again"
    Write-Repair 'otherwise run Nightshift setup in this project before starting a shift'
    exit 1
}

# ------------------------------------------------------------- phase bind
# Codex exposes task identity through hook payloads, so the recorded id can only
# be classified after the binding probe has written .shift-session.
if ($Phase -eq 'bind') {
    # A refused bind takes back what this start armed: its marker, the session the probe claimed and
    # the lease, in this one process, so no hook call in between can claim the lease again.
    function Undo-NSStart {
        param([Parameter(Mandatory = $true)][string]$Topic)
        if ($DryRun) { return }
        Remove-NSFile (Get-NSLayoutPath $ns 'armed')
        Remove-NSFile (Get-NSLayoutPath $ns 'session')
        if (Reset-NSStaleLease $ns) {
            Write-NSControlLog -NightshiftDir $ns -Line "start: refused at bind ($Topic) - removed .shift-armed and .shift-session and reset the lease; nothing was armed"
            Write-Ok 'disarmed removed .shift-armed and .shift-session and reset the lease'
        }
        else {
            Write-NSControlLog -NightshiftDir $ns -Line "start: refused at bind ($Topic) - removed .shift-armed and .shift-session; the lease could not be reset"
            Write-Refuse ("lease could not be reset after the refused start at {0}" -f (Get-NSLayoutPath $ns 'lease'))
            Write-Repair 'run Nightshift reset to clear the lease, then run Start again'
        }
    }
    $session = Read-NSSession $ns
    $recordedHost = if ($null -eq $session) { 'claude' } else { [string]$session.HostName }
    Write-Ok "session-host $recordedHost"
    # The binding probe ran every copy's guard once, so a second copy of the plugin has recorded itself
    # by now. Two copies write every usage mark and receipt twice, in two versions' formats.
    $copies = @(Get-NSHookCopies $ns $recordedHost 600)
    if ($copies.Count -gt 1) {
        $named = ($copies | ForEach-Object { $f = $_.Split("`t"); $f[0] + ' (' + $f[1] + ')' }) -join ' and '
        Write-Refuse ("copies {0} Nightshift copies answer this {1} session: {2} - each writes every usage mark and receipt again" -f $copies.Count, $recordedHost, $named)
        Write-Repair "disable the extra copy in this host's plugin settings and leave copies installed by another host enabled, start a new conversation, and run Start again"
        Undo-NSStart 'copies'
        exit 1
    }
    $sid = if ($null -eq $session) { '' } else { [string]$session.SessionId }
    $verdicts = Invoke-NSHostBehaviour $recordedHost 'Get-NSHostIdentityVerdicts' @($sid)
    if ($null -eq $verdicts) { Write-Ok 'session-identity not-applicable' }
    else { foreach ($line in @($verdicts)) { Write-NSVerdictLine $line } }
    if ($script:Refused) {
        Undo-NSStart 'session-identity'
        exit 1
    }
    exit 0
}

# --------------------------------------------------------- phase snapshot
# Start runs this right before it arms, after any draft or order was cut into the list, so the gate
# holds the shift to the contract and items it actually starts with. A composed shift already has
# its snapshot and keeps it.
if ($Phase -eq 'snapshot') {
    # With file maps on, the commit the shift starts on is recorded here too.
    if (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'shift-policy')) {
        Write-Ok 'snapshot composed - this shift keeps the policy it was composed with'
        if (-not $DryRun) {
            Start-NSFileMap $workspace
            $null = Invoke-NSPunchListNote $ns (Get-NSLayoutPath $ns 'punch-list')
        }
        exit 0
    }
    if ((Get-NSBoxCounts (Get-NSLayoutPath $ns 'punch-list')).Open -eq 0) {
        Write-Warn 'snapshot none recorded - the punch list has no open item to hold a shift to'
        exit 0
    }
    if ($DryRun) {
        Write-Ok 'snapshot dry-run - nothing recorded'
        exit 0
    }
    $snapshotId = New-NSStartSnapshot $workspace
    if (-not [string]::IsNullOrEmpty($snapshotId)) {
        Write-Ok "snapshot start-defaults recorded for shift $snapshotId"
        Start-NSFileMap $workspace
        $null = Invoke-NSPunchListNote $ns (Get-NSLayoutPath $ns 'punch-list')
    }
    else {
        Write-Warn 'snapshot none recorded - the gate cannot hold this shift to the list it armed with; Start again, or compose it through Hunt'
    }
    exit 0
}

# --------------------------------------------------------- phase worktree
# After the snapshot and before arming: a shift with shift.isolation worktree gets its own worktree
# and branch, prepared and recorded as its work target. A failure here arms nothing.
if ($Phase -eq 'worktree') {
    $workMode = 'repository'
    try { $workMode = Get-NSWorkMode $workspace } catch { $workMode = 'repository' }
    if ($workMode -eq 'artifact') {
        Write-Ok 'worktree not-applicable - artifact mode works in its folder'
        exit 0
    }
    $isolation = [string](Get-NSPolicyGroupSetting $workspace 'shift.isolation')['value']
    if ($isolation.Length -eq 0 -or $isolation -ceq 'none') {
        Write-Ok 'worktree none - the shift works in the work target itself'
        exit 0
    }
    if ($isolation -cne 'worktree') {
        Write-Refuse "worktree shift.isolation is '$isolation', not none or worktree"
        Write-Repair ('set shift.isolation in ' + (Get-NSLayoutName $ns 'rules') + ' to none or worktree, then run Start again')
        exit 1
    }
    try { $checkout = Resolve-NSOwnerWorkTarget $workspace }
    catch {
        Write-Refuse 'worktree the work target cannot be resolved'
        Write-Repair 'run Doctor, repair the work target, then run Start again'
        exit 1
    }
    # A linked worktree's own git dir differs from the repository's common one.
    $gitDir = Invoke-NSGit $checkout @('rev-parse', '--absolute-git-dir')
    $commonDir = Invoke-NSGit $checkout @('rev-parse', '--git-common-dir')
    if (-not [string]::IsNullOrEmpty($commonDir) -and -not [IO.Path]::IsPathRooted($commonDir)) { $commonDir = Join-Path $checkout $commonDir }
    if (-not [string]::IsNullOrEmpty($gitDir) -and -not [string]::IsNullOrEmpty($commonDir) -and
        (Resolve-NSCanonicalPath $gitDir) -ne (Resolve-NSCanonicalPath $commonDir)) {
        Write-Ok "worktree host $checkout - this session already works in its own worktree"
        exit 0
    }
    $policyState = Get-NSShiftPolicyState $workspace
    $shiftId = if ([string]$policyState['state'] -ceq 'valid') { [string](Get-NSRecordText $policyState['policy'] 'shiftId') } else { '' }
    if ($shiftId.Length -eq 0) {
        Write-Refuse 'worktree no shift policy to name the worktree after'
        Write-Repair 'run the snapshot phase first, then the worktree phase'
        exit 1
    }
    $kept = Get-NSShiftWorktreeCurrent $workspace
    if ($kept.Length -gt 0) {
        if (-not $DryRun -and (Test-NSShiftWorktreeContinued $workspace)) {
            try { Set-NSShiftWorktreeField $workspace 'shift' $shiftId }
            catch {
                Write-Refuse "worktree the continued shift's worktree record could not take shift $shiftId"
                Write-Repair 'check that the shift worktree record is writable, then run Start again'
                exit 1
            }
        }
        if (-not [string]::IsNullOrEmpty([string]$env:NIGHTSHIFT_RUN) -and (Get-NSLayoutHelperField $ns $env:NIGHTSHIFT_RUN 'item').Length -gt 0) {
            Write-Ok "worktree already done - $kept was already this helper's worktree"
        }
        Write-Ok ("worktree $kept branch " + (Get-NSShiftWorktreeField $workspace 'branch') + " - this shift's worktree, kept")
        exit 0
    }
    $record = Get-NSLayoutPath $ns 'shift-worktree'
    # Save-Worktree <path> <branch> <base> - the run's work target from now on.
    function Save-Worktree {
        param([string]$Path, [string]$Branch, [string]$Base)
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $record) -Force
        $null = Write-NSAtomicLines -Path $record -Lines @("path=$Path", "branch=$Branch", "base=$Base", "checkout=$checkout", "shift=$shiftId")
    }
    $root = [string](Get-NSPolicyGroupSetting $workspace 'shift.worktreeRoot')['value']
    if ($root.Length -eq 0) { $root = '.nightshift/worktrees' }
    if (-not [IO.Path]::IsPathRooted($root)) { $root = Join-Path $workspace $root }
    $worktree = Join-Path $root $shiftId
    # A run that names its branch works on it: in the checkout itself when the checkout is on it,
    # otherwise in a new worktree of it, made from the remote's default branch (or HEAD) when the
    # branch does not exist yet. Git refuses a branch another worktree holds, and its message is the
    # refusal. Mirrors start-preflight.sh.
    $chosen = ''
    if (Test-NSLayoutKey $ns 'run-branch') {
        $branchRecord = Get-NSLayoutPath $ns 'run-branch'
        if ([IO.File]::Exists($branchRecord)) {
            $lines = @([IO.File]::ReadAllLines($branchRecord))
            if ($lines.Count -gt 0) { $chosen = $lines[0].TrimEnd("`r") }
        }
    }
    $newBranch = $true
    $script:ReuseWorktree = $false
    # Get-NextFreePath <base> - that path, or the first base-N nothing already occupies.
    function Get-NextFreePath {
        param([string]$Base)
        $candidate = $Base
        for ($n = 2; $n -le 1000; $n++) {
            if (-not (Test-Path -LiteralPath $candidate) -and -not (Test-NSReparsePoint $candidate)) { return $candidate }
            $candidate = "$Base-$n"
        }
        if (-not (Test-Path -LiteralPath $candidate) -and -not (Test-NSReparsePoint $candidate)) { return $candidate }
        return ''
    }
    # Get-NextFreeBranch <base> - that branch, or the first base-N the checkout does not have.
    function Get-NextFreeBranch {
        param([string]$Base)
        $candidate = $Base
        for ($n = 2; $n -le 1000; $n++) {
            $exists = (Invoke-NSGitCommand $checkout @('show-ref', '--verify', '--quiet', "refs/heads/$candidate")).ExitCode -eq 0
            if (-not $exists) { return $candidate }
            $candidate = "$Base-$n"
        }
        $exists = (Invoke-NSGitCommand $checkout @('show-ref', '--verify', '--quiet', "refs/heads/$candidate")).ExitCode -eq 0
        if (-not $exists) { return $candidate }
        return ''
    }
    # Test-WorktreeOnBranch <path> <branch> - a real directory whose checkout is that branch.
    # A prepare that failed leaves one; the next run of this phase prepares it again.
    function Test-WorktreeOnBranch {
        param([string]$Path, [string]$BranchName)
        if ((Test-NSReparsePoint $Path) -or -not (Test-Path -LiteralPath $Path -PathType Container)) { return $false }
        $head = Invoke-NSGit $Path @('symbolic-ref', '--quiet', '--short', 'HEAD')
        return ($head -ceq $BranchName)
    }
    # Write-WorktreeTaken <detail> - the name was taken. Say so, and record it except on a dry run.
    function Write-WorktreeTaken {
        param([string]$Detail)
        Write-Warn "worktree $Detail"
        if (-not $DryRun) { Write-NSControlLog -NightshiftDir $ns -Line "worktree: $Detail" }
    }
    # A helper run works one item of its parent on a branch of its own, made from the commit the
    # parent's worktree stands on now. Mirrors start-preflight.sh.
    $helperItem = ''
    if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN)) { $helperItem = Get-NSLayoutHelperField $ns $env:NIGHTSHIFT_RUN 'item' }
    if ($helperItem.Length -gt 0) {
        $helperParent = Get-NSLayoutHelperField $ns $env:NIGHTSHIFT_RUN 'parent'
        $savedRun = $env:NIGHTSHIFT_RUN
        $env:NIGHTSHIFT_RUN = $helperParent
        try { $parentWorktree = [string](Resolve-NSWorkTarget $workspace) } catch { $parentWorktree = '' }
        finally { $env:NIGHTSHIFT_RUN = $savedRun }
        $parentBranch = ''
        $base = ''
        if ($parentWorktree.Length -gt 0) {
            $found = Invoke-NSGitCommand $parentWorktree @('symbolic-ref', '--quiet', '--short', 'HEAD')
            if ($found.ExitCode -eq 0) { $parentBranch = ([string]$found.Text).Trim() }
            $found = Invoke-NSGitCommand $parentWorktree @('rev-parse', 'HEAD')
            if ($found.ExitCode -eq 0) { $base = ([string]$found.Text).Trim() }
        }
        if ($parentBranch.Length -eq 0 -or $base.Length -eq 0) {
            Write-Refuse "worktree the parent run $helperParent has no worktree on a branch to start a helper from"
            Write-Repair 'start the helper from a run that works in its own worktree'
            exit 1
        }
        # A reviewer of the item reads a snapshot of its own, beside any helper that worked it.
        if ((Get-NSLayoutHelperField $ns $env:NIGHTSHIFT_RUN 'role') -ceq 'review') {
            $branch = "$parentBranch-review-$helperItem"
            $worktree = "$worktree-review-$helperItem"
        }
        else {
            $branch = "$parentBranch-helper-$helperItem"
            $worktree = "$worktree-$helperItem"
        }
        # The branch or the checkout is already the one this step would make. A path that
        # exists and is not that branch is a different checkout, so it still fails.
        $branchExists = (Invoke-NSGitCommand $checkout @('show-ref', '--verify', '--quiet', "refs/heads/$branch")).ExitCode -eq 0
        if (Test-WorktreeOnBranch $worktree $branch) {
            $script:ReuseWorktree = $true
            $newBranch = $false
            Write-Ok "worktree already done - $worktree is already on $branch"
        }
        elseif ($branchExists) {
            if (Test-Path -LiteralPath $worktree) {
                Write-Refuse "worktree $branch or $worktree already exists"
                Write-Repair "a helper on item $helperItem already has a checkout at that path that is not its branch; leave that checkout as it is"
                exit 1
            }
            $newBranch = $false
            Write-Ok "worktree already done - branch $branch already exists"
        }
        elseif (Test-Path -LiteralPath $worktree) {
            Write-Refuse "worktree $branch or $worktree already exists"
            Write-Repair "a helper on item $helperItem already has a checkout at that path that is not its branch; leave that checkout as it is"
            exit 1
        }
    }
    elseif ($chosen.Length -gt 0) {
        $branch = $chosen
        if ((Invoke-NSGit $checkout @('symbolic-ref', '--quiet', '--short', 'HEAD')) -ceq $branch) {
            Write-Ok "worktree none - the run works on $branch in the checkout itself"
            exit 0
        }
        if ((Invoke-NSGitCommand $checkout @('show-ref', '--verify', '--quiet', "refs/heads/$branch")).ExitCode -eq 0) {
            $newBranch = $false
            $base = Invoke-NSGit $checkout @('rev-parse', "refs/heads/$branch")
        }
        else {
            $found = Invoke-NSGitCommand $checkout @('rev-parse', '--verify', '--quiet', 'refs/remotes/origin/HEAD^{commit}')
            if ($found.ExitCode -eq 0) { $base = ([string]$found.Text).Trim() }
            else { $base = Invoke-NSGit $checkout @('rev-parse', 'HEAD') }
        }
        if ((Test-Path -LiteralPath $worktree) -or (Test-NSReparsePoint $worktree)) {
            if (Test-WorktreeOnBranch $worktree $branch) {
                # This phase already made it. Prepare it again; do not take another name.
                $script:ReuseWorktree = $true
                $newBranch = $false
            }
            else {
                $oldWorktree = $worktree
                $worktree = Get-NextFreePath $worktree
                if ([string]::IsNullOrEmpty($worktree)) {
                    Write-Refuse "worktree $oldWorktree already exists"
                    Write-Repair 'free a name beside that folder without removing it, then run Start again'
                    exit 1
                }
                Write-WorktreeTaken "$oldWorktree already exists - using $worktree on $branch and leaving the old work in place"
            }
        }
    }
    else {
        $name = (Get-NSShiftName (Get-NSLayoutPath $ns 'punch-list')).ToLowerInvariant() -creplace '[^a-z0-9]+', '-'
        $name = $name.Trim('-')
        if ($name.Length -gt 40) { $name = $name.Substring(0, 40) }
        if ($name.Length -eq 0) { $name = $shiftId.Substring(0, [Math]::Min(8, $shiftId.Length)) }
        $branch = 'shift/' + (Get-Date -Format 'yyyy-MM-dd') + '-' + $name
        $base = Invoke-NSGit $checkout @('rev-parse', 'HEAD')
        # A name another shift already uses stays. The next free suffix is this shift's.
        # A worktree this phase already made, on the branch it would use, is prepared again.
        if (Test-WorktreeOnBranch $worktree $branch) {
            $script:ReuseWorktree = $true
            $newBranch = $false
            $merged = Invoke-NSGit $checkout @('merge-base', 'HEAD', $branch)
            if (-not [string]::IsNullOrEmpty($merged)) { $base = $merged }
        }
        else {
            $branchExists = (Invoke-NSGitCommand $checkout @('show-ref', '--verify', '--quiet', "refs/heads/$branch")).ExitCode -eq 0
            $pathExists = (Test-Path -LiteralPath $worktree) -or (Test-NSReparsePoint $worktree)
            if ($branchExists -or $pathExists) {
                $oldBranch = $branch
                $oldWorktree = $worktree
                if ($branchExists) {
                    $branch = Get-NextFreeBranch $oldBranch
                    if ([string]::IsNullOrEmpty($branch)) {
                        Write-Refuse "worktree $oldBranch or $oldWorktree already exists"
                        Write-Repair "that branch may hold another shift's work: name this shift differently on the punch list's title line, then run Start again"
                        exit 1
                    }
                }
                if ($pathExists) {
                    $worktree = Get-NextFreePath $oldWorktree
                    if ([string]::IsNullOrEmpty($worktree)) {
                        Write-Refuse "worktree $oldBranch or $oldWorktree already exists"
                        Write-Repair "that branch may hold another shift's work: name this shift differently on the punch list's title line, then run Start again"
                        exit 1
                    }
                }
                if ($branchExists -and $pathExists) {
                    Write-WorktreeTaken "$oldBranch or $oldWorktree already exists - using $worktree on $branch and leaving the old work in place"
                }
                elseif ($branchExists) {
                    Write-WorktreeTaken "$oldBranch already exists - using $worktree on $branch and leaving the old work in place"
                }
                else {
                    Write-WorktreeTaken "$oldWorktree already exists - using $worktree on $branch and leaving the old work in place"
                }
            }
        }
    }
    if ($DryRun) {
        if ($script:ReuseWorktree) { Write-Ok "worktree dry-run - would reuse $worktree on $branch" }
        else { Write-Ok "worktree dry-run - would add $worktree on $branch" }
        exit 0
    }
    if (-not $script:ReuseWorktree) {
        $null = New-Item -ItemType Directory -Path $root -Force
        $addArgs = $(if ($newBranch) { @('worktree', 'add', '-q', '-b', $branch, $worktree, [string]$base) } else { @('worktree', 'add', '-q', $worktree, $branch) })
        $added = Invoke-NSGitCommand $checkout $addArgs
        if ($added.ExitCode -ne 0) {
            $tail = @(([string]$added.Text) -split "`n" | Where-Object { $_.Trim().Length -gt 0 }) | Select-Object -Last 1
            Write-Refuse "worktree git could not add $worktree on $branch from ${checkout}: $tail"
            Write-Repair "check that $checkout has a commit and that git worktree add works there, then run Start again"
            exit 1
        }
    }
    # Undo-Worktree - take back a worktree this phase just made, and the branch when it made that
    # too. A reused worktree already holds whatever the last prepare wrote, so it stays.
    function Undo-Worktree {
        if ($script:ReuseWorktree) { return }
        $null = Invoke-NSGitCommand $checkout @('worktree', 'remove', '--force', $worktree)
        if ($newBranch) { $null = Invoke-NSGitCommand $checkout @('branch', '-D', $branch) }
    }
    foreach ($entry in @((Get-NSPolicyGroupSetting $workspace 'shift.copyIn')['value'])) {
        $entry = [string]$entry
        if ($entry.Length -eq 0) { continue }
        if (('/' + $entry.Replace('\', '/') + '/').Contains('/../') -or [IO.Path]::IsPathRooted($entry)) {
            Write-Warn "worktree copyIn entry $entry leaves the work target - not copied"
            continue
        }
        $source = Join-Path $checkout $entry
        if (-not (Test-Path -LiteralPath $source -PathType Leaf) -or (Test-NSReparsePoint $source)) {
            Write-Warn "worktree copyIn entry $entry is not a regular file in $checkout - not copied"
            continue
        }
        try {
            $target = Join-Path $worktree $entry
            $null = New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force
            Copy-Item -LiteralPath $source -Destination $target -Force -ErrorAction Stop
        }
        catch {
            Undo-Worktree
            Write-Refuse "worktree could not copy $entry into $worktree"
            Write-Repair "check the copyIn entry and the folder's permissions, then run Start again"
            exit 1
        }
    }
    $prepare = [string](Get-NSPolicyGroupSetting $workspace 'shift.prepare')['value']
    if ($prepare.Length -gt 0) {
        $shellExe = (Get-Process -Id $PID).Path
        Push-Location -LiteralPath $worktree
        try {
            $previous = $ErrorActionPreference
            $ErrorActionPreference = 'Continue'
            $prepareOut = @(& $shellExe -NoProfile -NonInteractive -Command $prepare 2>&1 | ForEach-Object { [string]$_ })
            $prepareCode = $LASTEXITCODE
            $ErrorActionPreference = $previous
        }
        finally { Pop-Location }
        if ($prepareCode -ne 0) {
            # The worktree and its branch stay. The next run of this phase prepares them again.
            $tail = ($prepareOut | Select-Object -Last 3) -join ' '
            Write-Refuse "worktree prepare exited $prepareCode in ${worktree}: $tail"
            Write-Repair "read the output above, fix the failure in $worktree, then run the worktree phase again; nothing was armed"
            exit 1
        }
    }
    try { Save-Worktree $worktree $branch ([string]$base) }
    catch {
        Undo-Worktree
        Write-Refuse "worktree could not record $worktree"
        Write-Repair 'check that .nightshift/ is writable, then run Start again'
        exit 1
    }
    $short = if ([string]::IsNullOrEmpty($base)) { '' } else { ([string]$base).Substring(0, [Math]::Min(7, ([string]$base).Length)) }
    Write-Ok "worktree $worktree branch $branch from $short - work there; the owner's checkout stays untouched"
    exit 0
}

# --------------------------------------------------------- state version
$stateKind = Get-NSStateKind $workspace
if ($stateKind -eq 'current') {
    Write-Ok ('state-version ' + (Get-NSStateVersion $workspace) + " ($stateKind)")
}
elseif ($stateKind -eq 'legacy') {
    $stateVersion = Get-NSStateVersion $workspace
    Write-Ok ('state-version ' + $stateVersion + " ($stateKind)")
    Write-Warn ('state-version ' + $stateVersion + ' ' + (Get-NSStateLayoutNote $stateVersion) + ' - Doctor offers the move to version ' + (Get-NSCurrentStateVersion) + ', previewed by ns migrate-state and made only with --apply')
}
else {
    Write-Refuse ('state-version ' + (Get-NSStateRefuseMessage $stateKind))
    Write-Repair 'Setup or Doctor repairs the marker with migrate-state; Start never writes it'
}

# --------------------------------------------------------- plan room
# Planning ends only by the owner's hand. The owner's /nightshift:start clears the room before this
# runs, so a room still open here means Start was not typed by the owner. Mirrors start-preflight.sh.
if (Test-NSPlanRoomOpen $ns) {
    $planBound = Get-NSPlanRoomLine $ns 1
    $planDetail = if ($planBound.Length -gt 0) { ", bound to conversation $planBound" } else { '' }
    Write-Refuse ('plan-room the plan room is open' + $planDetail + ', and a shift never arms over it')
}

# Finished runs and helper runs are not a choice. One run with open work is that run: name it and
# continue, so the checks below read it. Several are listed and refused before anything is touched.
# A run the caller already named skips this block. Mirrors start-preflight.sh.
if (-not $script:Refused -and [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN) -and (Test-NSLayoutPerRun $ns 'punch-list')) {
    $runFacts = New-Object 'System.Collections.Generic.List[string]'
    $openRuns = New-Object 'System.Collections.Generic.List[string]'
    $savedRun = $env:NIGHTSHIFT_RUN
    try {
        foreach ($run in (Get-NSLayoutRuns $ns)) {
            if (Get-NSLayoutHelperField $ns $run 'parent') { continue }
            $env:NIGHTSHIFT_RUN = $run
            $runPunch = Get-NSLayoutPath $ns 'punch-list'
            $runOpen = if (Test-NSPathEntry $runPunch) { (Get-NSBoxCounts $runPunch).Open } else { 0 }
            if ($runOpen -le 0) { continue }
            $runState = Get-NSStatusRunState $ns
            $runFacts.Add("run ${run}: $runState, $runOpen open")
            $openRuns.Add($run)
        }
    }
    finally { $env:NIGHTSHIFT_RUN = $savedRun }
    if ($openRuns.Count -gt 1) {
        foreach ($runFact in $runFacts) { Write-Ok $runFact }
        Write-Refuse 'run-selection named runs have open work; choose a run before arming'
        exit 1
    }
    if ($openRuns.Count -eq 1) {
        $env:NIGHTSHIFT_RUN = $openRuns[0]
        Write-Ok $runFacts[0]
    }
}

# ------------------------------------------------------ work mode/target
$workMode = ''
try {
    $workMode = Get-NSWorkMode $workspace
    Write-Ok "work-mode $workMode"
    $modeRecord = Get-NSLayoutPath $ns 'work-mode'
    $modeRecorded = (Test-Path -LiteralPath $modeRecord -PathType Leaf) -and ((Get-Item -LiteralPath $modeRecord).Length -gt 0)
    if (-not $modeRecorded) {
        $proposed = ''
        try { $proposed = Get-NSProposedWorkMode $workspace } catch { $proposed = '' }
        if ($proposed -eq 'artifact') {
            Write-Refuse 'work-mode unset and Setup would propose artifact'
            Write-Repair 'run Setup to record artifact mode; never git init a notes folder to make it a repository'
        }
    }
    if ($workMode -eq 'artifact') {
        $receipts = Get-NSReceiptsDir $workspace
        if ((Test-NSPathEntry $receipts) -and -not (Test-NSUsableReceiptsDir $workspace)) {
            Write-Refuse 'receipts artifact receipts path exists but is not a usable directory'
            Write-Repair "replace $receipts with a real directory so receipts can land"
        }
    }
}
catch {
    $workMode = ''
    Write-Refuse 'work-mode malformed - the site is unusable until Setup rewrites it'
    Write-Repair 'run Setup to record repository or artifact as one word'
}

$workTargetOk = $false
try {
    $workTarget = Resolve-NSWorkTarget $workspace
    $workTargetOk = $true
    Write-Ok "work-target $workTarget"
    if (-not $DryRun) {
        $null = Confirm-NSWorkTargetLink $workspace
    }
}
catch {
    if ([string]$_.Exception.Message -match 'scratch') {
        Write-Refuse 'work-target resolves to a disposable scratch path'
        Write-Repair 'open the project from a persistent folder or Git repository, then run Setup there'
    }
    elseif ([string]$_.Exception.Message -match 'several') {
        Write-Refuse "work-target cannot be resolved from $workspace - several child repositories hold one"
        Write-Repair 'run Setup to record one work target; several child repositories make the choice ambiguous and Nightshift never guesses'
    }
    elseif (-not (Test-NSPathEntry (Get-NSLayoutPath $ns 'work-target'))) {
        Write-Refuse "work-target no Git repository at $workspace or in one immediate child folder, and none is recorded"
        Write-Repair 'open the project from its Git checkout, or link the workspace where the shift lives with ns link-workspace; run Setup here only to start a new site'
    }
    else {
        Write-Refuse "work-target cannot be resolved from $workspace - the recorded target is not a usable folder"
        Write-Repair 'run Setup to record the work target again'
    }
}

# A shift with no worktree of its own works beside whatever the owner left uncommitted. Read-only:
# the count is reported, the tree is never touched, and the shift still arms. Mirrors start-preflight.sh.
if ($workTargetOk -and $workMode -ceq 'repository') {
    $isolationNow = [string](Get-NSPolicyGroupSetting $workspace 'shift.isolation')['value']
    if ($isolationNow.Length -eq 0 -or $isolationNow -ceq 'none') {
        $treeStatus = Invoke-NSGitCommand $workTarget @('status', '--porcelain', '--', '.', ':(exclude).nightshift', ':(exclude).nightshift-link')
        if ($treeStatus.ExitCode -eq 0) {
            $treeUntracked = @($treeStatus.Lines | Where-Object { $_.StartsWith('??') }).Count
            $treeModified = @($treeStatus.Lines | Where-Object { -not $_.StartsWith('??') }).Count
            if ($treeModified -eq 0 -and $treeUntracked -eq 0) {
                Write-Ok "tree clean - no uncommitted changes in $workTarget"
            }
            else {
                Write-Warn "tree $treeModified modified and $treeUntracked untracked path(s) in $workTarget while shift.isolation is none - the shift works beside them"
            }
        }
    }
}

# ------------------------------------------------- one shift, one agent
$lease = Read-NSLease $ns
$leaseState = 'absent'
if (Test-NSPathEntry (Get-NSLayoutPath $ns 'lease')) {
    if ($null -ne $lease) {
        $leaseState = 'valid'
    }
    else {
        $leaseState = 'malformed'
        Write-Refuse 'lease malformed - ownership cannot be proven, so this is unowned state'
        Write-Repair "issue STOP, then run ns stop-shift in a terminal and start again; never edit or delete .shift-lease by hand"
        # The owner runs this themselves, in a terminal, after STOP. Never from the blocked session.
        Write-Repair "if the lease is still unowned after that, reset it yourself with: Reset-NSStaleLease `"`$NS`" from the imported module - a false result is a refusal, not permission to delete the lease directly"
    }
}

$sitePaused = Test-NSSitePaused $ns
$session = Read-NSSession $ns
if ($null -ne $session) {
    $sessionState = Test-NSRecordedProcess ([string]$session.ProcessId) ([string]$session.Start)
    if (-not $sitePaused -and $sessionState -eq 'Alive') {
        Write-Refuse ('session an agent is already working this punch list on ' + [string]$session.HostName)
        Write-Repair "ask Nightshift for status, or pause it with ns stop-shift before starting a second shift"
        Write-Repair 'if that shift is already stopped, clear the leftover session with ns reset-shift'
    }
    elseif (-not $sitePaused -and $sessionState -eq 'Unavailable') {
        Write-Refuse 'session process-evidence-unavailable - a pid this host cannot classify is not a dead session'
        Write-Repair "run Start from a shell that can see the recorded process, or pause the shift with ns stop-shift"
        Write-Repair 'if that shift is already stopped, clear the leftover session with ns reset-shift'
    }
}

if (-not $sitePaused -and $leaseState -eq 'valid' -and (Test-NSLeasePidLive $ns)) {
    Write-Refuse ('lease a live process holds generation ' + [string]$lease.Generation + ' of this shift')
    Write-Repair "wait for that worker to exit, or pause the shift with ns stop-shift"
    Write-Repair 'if that shift is already stopped, clear the leftover session with ns reset-shift'
}

if ((Get-NSReasonCode $ns) -eq 'clock-out-failed' -and $leaseState -eq 'valid' -and
    [string]::IsNullOrEmpty([string]$lease.Nonce)) {
    Write-Warn 'lease terminal clock-out failed without releasing the shift - reopen the recorded conversation rather than resetting the lease'
}

$punch = Get-NSLayoutPath $ns 'punch-list'
$counts = Get-NSBoxCounts $punch
$open = [int]$counts.Open
$ticked = [int]$counts.Ticked
$stoppedItems = [int]$counts.Stopped

$watchmanLive = $false
$watchmanPath = Get-NSLayoutPath $ns 'watchman'
if ((Test-Path -LiteralPath $watchmanPath -PathType Leaf) -and -not (Test-NSReparsePoint $watchmanPath)) {
    $watchOwner = Read-NSWatchmanPidFile $watchmanPath
    $watchPid = $watchOwner.Pid
    $watchStart = $watchOwner.Start
    if ((Test-NSRecordedProcess $watchPid $watchStart) -eq 'Alive') { $watchmanLive = $true }
}
if ($watchmanLive -and (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'armed') -PathType Leaf) -and $open -gt 0) {
    Write-Refuse 'watchman a live watchman is recovering this shift, including between recovery attempts'
    Write-Repair "ask Nightshift for status, or pause it with ns stop-shift; never kill that watchman as stale"
    # The panic form when the helper cannot be run: it only writes the marker, so the watchman
    # stands down at its next Stop event rather than immediately.
    Write-Repair ("if you cannot run that, write the marker yourself with: New-Item -ItemType File -Force `"" + (Get-NSLayoutPath $ns 'stop') + "`" - the watchman then stands down at its next Stop event")
}

if ($script:Refused) { exit 1 }

# ---------------------------------------- cross-host handoff, then reset
if ($leaseState -eq 'valid') {
    $fence = Test-NSHandoffFence -NightshiftDir $ns
    if ([int]$fence.ExitCode -eq 0) {
        Write-Ok 'fence takeover allowed - the prior worker is fenced and no duplicate is live'
    }
    elseif ([int]$fence.ExitCode -eq 1) {
        Write-Refuse 'fence the on-disk fence does not permit takeover'
        Write-Repair "pause the shift with ns stop-shift, then start again"
    }
    else {
        Write-Refuse 'fence the on-disk fence is missing or unreadable'
        Write-Repair "pause the shift with ns stop-shift, then start again"
    }
}
else {
    Write-Ok 'fence no prior worker to fence'
}

if ($script:Refused) { exit 1 }

# A paused shift with a spent deadline never gets a silent new budget.
if (-not [string]::IsNullOrEmpty((Get-NSControlStartRefuseReason $ns))) {
    Write-Refuse 'control a paused shift with an expired deadline does not get a silent new budget'
    Write-Repair 'run Reset then Start, or write the new UNIX epoch yourself; never clear STOP and never invent a time budget'
    exit 1
}

# A finished run has ended, and its list has no open item and no stopped item. An absent list
# has neither. The run's ending marker is what Archive files from, so the marker clean-up and
# the usage hand-over leave its files as they are. A workspace that keeps a single shift is
# unchanged by this check. Mirrors start-preflight.sh.
function Test-NSPreflightFinishedRun {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [switch]$Dry
    )
    if ($Dry) { return $false }
    if (-not (Test-NSLayoutPerRun $NightshiftDir 'punch-list')) { return $false }
    if ([string]::IsNullOrEmpty((Get-NSLayoutRun $NightshiftDir))) { return $false }
    $endedPath = Get-NSLayoutPath $NightshiftDir 'ended'
    if ((Test-NSReparsePoint $endedPath) -or -not (Test-Path -LiteralPath $endedPath -PathType Leaf)) { return $false }
    $punchPath = Get-NSLayoutPath $NightshiftDir 'punch-list'
    if (Test-NSReparsePoint $punchPath) { return $false }
    if (-not (Test-NSPathEntry $punchPath)) { return $true }
    if (-not (Test-Path -LiteralPath $punchPath -PathType Leaf)) { return $false }
    $boxes = Get-NSBoxCounts $punchPath
    if (-not $boxes.Readable) { return $false }
    return (($boxes.Open -eq 0) -and ($boxes.Stopped -eq 0))
}
$keepFinished = Test-NSPreflightFinishedRun -NightshiftDir $ns -Dry:$DryRun
$endedGroup = ''
if (-not $DryRun -and -not $keepFinished) {
    if ((Stop-NSWatchman $ns) -eq 'unverified') {
        Write-Refuse 'watchman a recorded watchman pid could not be verified, so it was left running'
        Write-Repair "pause the shift with ns stop-shift, then start again"
        exit 1
    }
    # The folder the last shift filed into, read before its ending marker is cleared: an oversized
    # journal joins it below.
    $endedGroup = Get-NSArchiveGroupIfClaimed $workspace (Get-NSEndedField $workspace 'shiftId')
    # The last sign of work, read before its marker is cleared: where an interrupted shift's gap began.
    $lastActivity = Get-NSPulseEpoch $ns
    $wasArmed = Test-Path -LiteralPath (Get-NSLayoutPath $ns 'armed') -PathType Leaf
    $cleared = New-Object 'System.Collections.Generic.List[string]'
    foreach ($key in @('stop', 'stall', 'notified', 'ended', 'session-end', 'pulse',
            'mint-failed', 'session', 'armed', 'watchman-tick', 'lock', 'idle-watch')) {
        $marker = Get-NSLayoutPath $ns $key
        if (Test-NSPathEntry $marker) { $null = $cleared.Add((Split-Path -Leaf $marker)) }
    }
    $endedPath = Get-NSLayoutPath $ns 'ended'
    $stopPath = Get-NSLayoutPath $ns 'stop'
    $ended = ((Test-Path -LiteralPath $endedPath -PathType Leaf) -and -not (Test-NSReparsePoint $endedPath))
    $stopped = ((Test-Path -LiteralPath $stopPath -PathType Leaf) -and -not (Test-NSReparsePoint $stopPath))
    # Accounting follows the work. A shift that finished its list has its readings set aside, so the
    # next list starts clean. One that stopped, reached quitting time, died or was reset with items
    # still open is continued, and an open item keeps the time and tokens already spent on it: the
    # readings stay live, and an ended shift gets its own copy for its archive. The gap since its last
    # work is recorded as a pause unless one already covers it. Mirrors start-preflight.sh.
    $openNow = Get-NSOpenBoxesInFile (Get-NSLayoutPath $ns 'punch-list')
    $continued = $false
    if ($ended) {
        if ($openNow -gt 0) {
            $continued = $true
            $keptUsage = Invoke-NSPreflightUsageHandover 'keep' (Get-NSEndedField $workspace 'shiftId')
            if (-not [string]::IsNullOrEmpty($keptUsage)) { $null = $cleared.Add('usage=>' + (Split-Path -Leaf $keptUsage)) }
        }
        else {
            $retiredUsage = Invoke-NSPreflightUsageHandover 'aside' (Get-NSEndedField $workspace 'shiftId')
            if (-not [string]::IsNullOrEmpty($retiredUsage)) { $null = $cleared.Add('usage->' + (Split-Path -Leaf $retiredUsage)) }
        }
    }
    elseif ($stopped -or $wasArmed) {
        $continued = $true
    }
    elseif ($openNow -gt 0 -and (Test-NSUsageCarriesOpen $ns (Get-NSLayoutPath $ns 'punch-list'))) {
        # A Reset leaves no marker behind, but an open item the readings already charged is the same
        # work going on.
        $continued = $true
    }
    else {
        $retiredUsage = Invoke-NSPreflightUsageHandover 'aside' (Get-NSEndedField $workspace 'shiftId')
        if (-not [string]::IsNullOrEmpty($retiredUsage)) { $null = $cleared.Add('usage->' + (Split-Path -Leaf $retiredUsage)) }
    }
    $lastPause = Get-NSUsageLastPause $ns
    if ($continued -and $null -ne $lastActivity -and (Test-Path -LiteralPath (Get-NSUsageDir $ns) -PathType Container) -and
        [long]$lastActivity -gt $lastPause) {
        if (Write-NSUsagePause $ns 'the shift broke off here and Start resumed it' ([long]$lastActivity)) {
            $lastPause = [long]$lastActivity
        }
    }
    if ($continued -and $openNow -gt 0) {
        try { Invoke-NSGateUsageStart $ns $workspace (Get-NSLayoutPath $ns 'punch-list') $lastPause }
        catch { Write-Warn "usage the accounting baseline for this Start could not be recorded - $_" }
    }
    # A continued shift resumes with the policy it ran with: clock-out filed it with the ending
    # marker's shift, and it comes back as the live one before that marker is cleared.
    if ($continued -and $ended) {
        $restored = 'failed'
        $restoreError = ''
        try { $restored = Restore-NSContinuedShiftPolicy $workspace (Get-NSEndedField $workspace 'shiftId') }
        catch { $restoreError = " - $_" }
        if ($restored.StartsWith('restored:')) {
            $from = $restored.Substring(9)
            $prefix = $workspace.TrimEnd('/', '\') + [IO.Path]::DirectorySeparatorChar
            if ($from.StartsWith($prefix, [StringComparison]::Ordinal)) { $from = $from.Substring($prefix.Length).Replace('\', '/') }
            Write-Ok "policy the continued shift resumes with the policy it ran with, from $from"
        }
        elseif ($restored -ceq 'failed') {
            Write-Warn "policy the continued shift's filed policy could not be brought back; this Start records start-defaults$restoreError"
        }
    }
    # A continued shift keeps the worktree, branch and file map it started; its ending marker, which
    # named them, is cleared below. Mirrors start-preflight.sh.
    if ($continued) {
        try { Invoke-NSShiftCarry $workspace }
        catch { Write-Warn "worktree the continued shift could not keep its worktree record; the worktree step names what to do - $_" }
    }
    Remove-NSPath (Get-NSLayoutPath $ns 'stop')
    $deadlinePath = Get-NSLayoutPath $ns 'deadline'
    $deadlineSpent = $false
    if ((Test-Path -LiteralPath $deadlinePath -PathType Leaf) -and -not (Test-NSReparsePoint $deadlinePath)) {
        $rawDeadline = ([IO.File]::ReadAllText($deadlinePath)).Trim()
        if ($rawDeadline -match '^[0-9]+$' -and (Get-NSUnixTime) -ge [long]$rawDeadline) { $deadlineSpent = $true }
    }
    Clear-NSRuntimeMarkers $ns
    if ($deadlineSpent) {
        Remove-NSPath $deadlinePath
        $null = $cleared.Add('deadline')
    }
    # The markers Start writes next land where the layout keeps them.
    New-NSLayoutParent $ns 'armed'
    if ($cleared.Count -eq 0) { Write-Ok 'markers none' } else { Write-Ok ('markers ' + ($cleared -join ' ')) }
    Write-Ok 'lease reset'
}
elseif ($keepFinished) {
    Write-Ok 'markers kept'
}
else {
    Write-Ok 'markers dry-run'
    Write-Ok 'lease dry-run'
}

# ---------------------------------------------------------------- rules
$rulesPath = Get-NSLayoutPath $ns 'rules'
$rules = $null
$rulesAbsent = -not (Test-Path -LiteralPath $rulesPath) -and -not (Test-NSReparsePoint $rulesPath)
if ($rulesAbsent) {
    # A missing file is the shipped template. A broken file is still a refusal: nothing is
    # half-applied over bytes that did not read.
    $rulesTemplate = Join-Path $pluginRoot 'config/nightshift-rules-template.json'
    if ($DryRun) {
        Write-Warn 'rules rules.json is missing - would write it from the shipped template'
    }
    else {
        $wrote = $false
        try {
            if ((Test-NSReparsePoint $rulesTemplate) -or -not (Test-Path -LiteralPath $rulesTemplate -PathType Leaf)) {
                throw 'the shipped rules template is not a file'
            }
            $rulesParent = Split-Path -Parent $rulesPath
            if (-not (Test-Path -LiteralPath $rulesParent -PathType Container)) {
                $null = New-Item -ItemType Directory -Path $rulesParent -Force
            }
            Copy-Item -LiteralPath $rulesTemplate -Destination $rulesPath
            $loaded = Get-NSRulesObject $workspace
            if ($null -eq $loaded) { throw 'the shipped rules template did not read' }
            $defaultBudget = ''
            $shiftProperty = $loaded.PSObject.Properties['shift']
            if ($null -ne $shiftProperty -and $null -ne $shiftProperty.Value) {
                $budgetProperty = $shiftProperty.Value.PSObject.Properties['itemBudget']
                if ($null -ne $budgetProperty) { $defaultBudget = [string]$budgetProperty.Value }
            }
            if ($defaultBudget.Length -gt 0 -and [string]::IsNullOrEmpty((ConvertFrom-NSBudget $defaultBudget))) {
                throw 'the shipped rules template has no usable shift.itemBudget'
            }
            $rules = $loaded
            $wrote = $true
        }
        catch {
            if ((Test-Path -LiteralPath $rulesPath -PathType Leaf) -and -not (Test-NSReparsePoint $rulesPath)) {
                Remove-Item -LiteralPath $rulesPath -Force -ErrorAction SilentlyContinue
            }
            $rules = $null
        }
        if ($wrote) {
            Write-Warn 'rules rules.json is missing - wrote it from the shipped template'
            Write-NSControlLog -NightshiftDir $ns -Line 'rules: rules.json was missing - wrote it from the shipped template'
            Write-Ok 'rules readable'
        }
        else {
            Write-Refuse 'rules rules.json is missing'
            Write-Repair 'run Setup and accept the shipped rules template'
        }
    }
}
elseif (-not (Test-Path -LiteralPath $rulesPath -PathType Leaf)) {
    Write-Refuse 'rules rules.json is missing'
    Write-Repair 'run Setup and accept the shipped rules template'
}
else {
    $rules = Get-NSRulesObject $workspace
    $liveProblem = Get-NSRulesLiveProblem
    if ($null -eq $rules -or $liveProblem.Length -gt 0) {
        if ($liveProblem.Length -eq 0) { $liveProblem = 'unreadable or not a JSON object' }
        Write-Refuse ('rules rules.json is not the accepted shape: ' + $liveProblem)
        Write-Repair ('fix that named reason in ' + (Get-NSLayoutPath $ns 'rules') + ' or re-run Setup; never half-apply a broken file')
        $rules = $null
    }
    else {
        $defaultBudget = ''
        $shiftProperty = $rules.PSObject.Properties['shift']
        if ($null -ne $shiftProperty -and $null -ne $shiftProperty.Value) {
            $budgetProperty = $shiftProperty.Value.PSObject.Properties['itemBudget']
            if ($null -ne $budgetProperty) { $defaultBudget = [string]$budgetProperty.Value }
        }
        if ($defaultBudget.Length -gt 0 -and [string]::IsNullOrEmpty((ConvertFrom-NSBudget $defaultBudget))) {
            Write-Refuse 'rules shift.itemBudget is not a valid budget'
            Write-Repair 'fix shift.itemBudget or leave it empty for no default limit'
        }
        else { Write-Ok 'rules readable' }
    }
}

# The member settings the run selected are checked again at every Start: the file may have changed
# in Git since the run took it.
if ($null -ne $rules -and (Test-NSLayoutKey $ns 'member-settings')) {
    $memberRecord = Get-NSLayoutPath $ns 'member-settings'
    if ([IO.File]::Exists($memberRecord)) {
        $memberLines = @([IO.File]::ReadAllLines($memberRecord))
        $memberName = $(if ($memberLines.Count -gt 0) { $memberLines[0].TrimEnd("`r") } else { '' })
        $memberProblems = Get-NSMemberSettingsProblems $workspace $memberName
        if ($memberProblems.Count -gt 0) {
            Write-Refuse "settings $memberName cannot be used for this run"
            foreach ($problem in $memberProblems) { Write-Verdict "explain $problem" }
            Write-Repair "fix settings/$memberName.json"
        }
        else { Write-Ok "settings settings/$memberName.json over the team's rules.json" }
    }
}

if ($null -ne $rules) {
    $watchMinutes = Get-NSRule $workspace 'watchMinutes' ([string]$env:NIGHTSHIFT_WATCH)
    if ($watchMinutes -notmatch '^[0-9]+$') { $watchMinutes = '0' }
    if ([int]$watchMinutes -gt 0) {
        Write-Ok "watch-minutes $watchMinutes"
        $retry = Get-NSRule $workspace 'watchRetrySeconds' ([string]$env:NIGHTSHIFT_WATCH_RETRY)
        $resume = Expand-NSInjectedPaths $workspace (Get-NSRule $workspace 'revivalPrompt' ([string]$env:NIGHTSHIFT_REVIVAL_PROMPT))
        $fresh = Expand-NSInjectedPaths $workspace (Get-NSRule $workspace 'freshRevivalPrompt' ([string]$env:NIGHTSHIFT_FRESH_PROMPT))
        foreach ($pair in @(@('watchRetrySeconds', $retry), @('revivalPrompt', $resume), @('freshRevivalPrompt', $fresh))) {
            if ([string]::IsNullOrEmpty([string]$pair[1])) {
                Write-Refuse ('rules ' + $pair[0] + ' is empty, so the watchman would refuse to arm')
                Write-Repair ('restore ' + $pair[0] + ' from the shipped rules template with Setup')
            }
        }
    }
    else {
        Write-Ok 'watch-minutes 0 (watchman disarmed)'
    }

    # New knobs: the shipped template's top-level keys and its three native
    # question-tool entries. A key the template has and the file lacks means a
    # plugin update brought a knob nobody has reviewed. Start names it once and
    # never adds it.
    $newKeys = New-Object 'System.Collections.Generic.List[string]'
    $templatePath = Join-Path $pluginRoot 'config/nightshift-rules-template.json'
    if (Test-Path -LiteralPath $templatePath -PathType Leaf) {
        try {
            $template = Get-Content -Raw -LiteralPath $templatePath | ConvertFrom-Json
            $present = @($rules.PSObject.Properties.Name)
            foreach ($name in @($template.PSObject.Properties.Name)) {
                if ($present -notcontains $name) { $null = $newKeys.Add($name) }
            }
        }
        catch {
        }
    }
    $denyMap = $null
    $denyProperty = $rules.PSObject.Properties['toolDeny']
    if ($null -ne $denyProperty) { $denyMap = $denyProperty.Value }
    foreach ($tool in @('AskUserQuestion', 'request_user_input', 'AskQuestion')) {
        $known = $false
        if ($null -ne $denyMap -and $null -ne $denyMap.PSObject.Properties[$tool]) {
            $value = $denyMap.PSObject.Properties[$tool].Value
            if ($value -is [string]) { $known = $true }
        }
        if (-not $known) {
            Write-Warn "rules toolDeny.$tool has no explicit policy and must be repaired with Setup before that ask tool can run; a non-empty value denies, an empty value allows"
        }
    }
    if ($newKeys.Count -gt 0) {
        Write-Warn ('rules a plugin update brought knobs this file lacks: ' + ($newKeys -join ' ') +
            ' - review them with Setup; Start never adds them')
    }
}

# --------------------------------------------------------- provisioning
if (Test-NSPathEntry (Get-NSLayoutPath $ns 'provision-transaction')) {
    $provable = $false
    try {
        $report = Get-NSProvisionDiagnosis $workspace
        $provable = [bool]$report['provable']
    }
    catch {
        $provable = $false
    }
    if ($provable) {
        Write-Ok 'provision an interrupted install is proven recovered'
    }
    else {
        Write-Refuse 'provision an interrupted install cannot be proven recovered'
        Write-Repair "$(Get-NSLayoutName $ns 'provision-transaction') and provision-baseline/, restore by hand or run ns provision rollback after fixing the target, then Start again"
    }
}
else {
    Write-Ok 'provision none pending'
}

# ----------------------------------------------------- tonight's policy
# Move-NSPreflightPolicyAside <path> - move the live snapshot beside itself under a dated name.
# A reparse point stays where it is. Empty when nothing moved.
function Move-NSPreflightPolicyAside {
    param([string]$PolicyPath)
    if ((Test-NSReparsePoint $PolicyPath) -or -not (Test-Path -LiteralPath $PolicyPath -PathType Leaf)) { return '' }
    $stamp = Get-Date -Format 'yyyy-MM-ddTHHmmss'
    $dir = Split-Path -Parent $PolicyPath
    $baseName = Join-Path $dir "shift-policy.$stamp"
    $dest = "$baseName.json"
    for ($n = 2; $n -le 1000; $n++) {
        if (-not (Test-Path -LiteralPath $dest) -and -not (Test-NSReparsePoint $dest)) { break }
        $dest = "$baseName-$n.json"
    }
    if ((Test-Path -LiteralPath $dest) -or (Test-NSReparsePoint $dest)) { return '' }
    try { Move-Item -LiteralPath $PolicyPath -Destination $dest -ErrorAction Stop }
    catch { return '' }
    if ((Test-Path -LiteralPath $dest -PathType Leaf) -and -not (Test-Path -LiteralPath $PolicyPath)) { return $dest }
    return ''
}
# A malformed snapshot, and one whose shift the archive has already filed, are set aside. The
# bytes stay under a dated name. The shift arms from rules.json, and the next snapshot draws
# a fresh id. A reparse point is not moved.
$policyPath = Get-NSLayoutPath $ns 'shift-policy'
$policyState = Get-NSShiftPolicyState $workspace
$policyShelved = $false
if ([string]$policyState['state'] -eq 'malformed') {
    $reason = [string]$policyState['error']
    if ($DryRun) {
        Write-Warn "policy shift-policy.json is malformed: $reason - would set aside and arm from rules.json"
        $policyShelved = $true
        Write-Ok 'policy none - arming from rules.json'
    }
    else {
        $aside = Move-NSPreflightPolicyAside $policyPath
        if (-not [string]::IsNullOrEmpty($aside)) {
            Write-Warn "policy shift-policy.json is malformed: $reason - set aside as $aside; arming from rules.json"
            Write-NSControlLog -NightshiftDir $ns -Line "policy: shift-policy.json is malformed ($reason) - set aside as $aside; arming from rules.json"
            $policyState['state'] = 'absent'
            $policyState['policy'] = $null
            $policyShelved = $true
            Write-Ok 'policy none - arming from rules.json'
        }
        else {
            Write-Refuse ('policy shift-policy.json is malformed: ' + $reason)
            Write-Repair ('repair the named field in ' + $policyPath + ', or delete the file so the next Start writes safe defaults')
        }
    }
}
elseif ([string]$policyState['state'] -eq 'absent') {
    Write-Ok 'policy none - arming from rules.json'
}
else {
    # A snapshot is one night's approval. One the archive has already filed would run that
    # approval again, one-shift allowances included; Start's own snapshot draws a fresh id.
    $replayed = Find-NSReplayedShiftPolicy $workspace
    if (-not [string]::IsNullOrEmpty($replayed)) {
        $replayId = [string](Get-NSRecordText $policyState['policy'] 'shiftId')
        if ($DryRun) {
            Write-Warn "replay shift-policy.json is shift $replayId, which has already run and is filed as $replayed - would set aside and arm from rules.json"
            $policyShelved = $true
            Write-Ok 'policy none - arming from rules.json'
        }
        else {
            $aside = Move-NSPreflightPolicyAside $policyPath
            if (-not [string]::IsNullOrEmpty($aside)) {
                Write-Warn "replay shift-policy.json is shift $replayId, which has already run and is filed as $replayed - set aside as $aside; the next snapshot draws a fresh id"
                Write-NSControlLog -NightshiftDir $ns -Line "replay: shift-policy.json is shift $replayId, which has already run and is filed as $replayed - set aside as $aside; the next snapshot draws a fresh id"
                $policyState['state'] = 'absent'
                $policyState['policy'] = $null
                $policyShelved = $true
                Write-Ok 'policy none - arming from rules.json'
            }
            else {
                Write-Refuse ('replay shift-policy.json is shift ' + $replayId + ', which has already run and is filed as ' + $replayed)
                Write-Repair ('remove ' + $policyPath + ' so the next Start writes a fresh snapshot, or compose the shift again with Hunt or Quality')
            }
        }
    }
    else {
        Write-Ok 'policy resolved'
    }
}

# --------------------------------------------------- work and deadline
Write-Ok $(if ($stoppedItems -gt 0) { "punch-list open=$open ticked=$ticked stopped=$stoppedItems" } else { "punch-list open=$open ticked=$ticked" })
$orders = Get-NSOpenBoxesInFile (Get-NSLayoutPath $ns 'work-orders')
$drafts = Get-NSOpenDrafts (Get-NSLayoutPath $ns 'drafting-table')
$plans = (Get-NSPlanList $ns).Count
Write-Ok "staged orders=$orders drafts=$drafts plans=$plans"
if ($open -eq 0) {
    if ($orders -gt 0 -or $drafts -gt 0 -or $plans -gt 0) {
        Write-Warn 'punch-list empty - offer the staged orders, drafts and plans, and cut the owner''s choice'
    }
    else {
        Write-Warn 'punch-list empty and nothing is staged - Setup, Hunt, or a hand-written item is the next step'
    }
}

# Whether an unattended revival could happen at all, said before the night rather than discovered
# after it. A host that records no launch scope leaves inheriting nothing to restore.
$recoveryScope = ''
try { $recoveryScope = [string](Get-NSRecoveryEffectiveScope $workspace $HostName) } catch { $recoveryScope = '' }
$unrecordedNote = if ($HostName -cin (Get-NSHostNames)) { [string](Get-NSHostDescriptor $pluginRoot $HostName)['UNRECORDED_SCOPE'] } else { '' }
if ($recoveryScope -ceq 'unavailable:unrecorded' -and $unrecordedNote.Length -gt 0) {
    Write-Warn ("recovery $unrecordedNote Set recovery.launchScope to host-default in $(Get-NSLayoutName $ns 'rules') to allow them.")
}
elseif ($recoveryScope -clike 'unavailable:*') {
    Write-Warn ("recovery $(Get-NSRecoveryRefusal $recoveryScope) - an unattended revival will refuse rather than launch at permissions it cannot show are no broader. Configure permissions directly in the host and set recovery.launchScope to host-default in $(Get-NSLayoutName $ns 'rules') to authorize one.")
}
elseif (-not [string]::IsNullOrEmpty($recoveryScope)) {
    Write-Ok "recovery revival scope $recoveryScope"
}

# A shift that asked for filing at clock-out and ended before it could. The next explicit Archive
# is where it gets picked up; Start neither files nor clears it.
$pendingFiling = Get-NSLayoutPath $ns 'pending-filing'
if ((Test-Path -LiteralPath $pendingFiling -PathType Leaf) -and -not (Test-NSReparsePoint $pendingFiling)) {
    Write-Warn "pending-filing the last shift asked for filing at clock-out and ended before it could - the next explicit Archive picks it up from $(Get-NSLayoutName $ns 'pending-filing')"
}

$openEnded = $false
if ((Test-Path -LiteralPath $punch -PathType Leaf) -and -not (Test-NSReparsePoint $punch)) {
    $inItems = $false
    foreach ($line in [IO.File]::ReadLines($punch)) {
        if (-not $inItems) {
            if ($line -match '^## Items\s*$') { $inItems = $true }
            continue
        }
        if ($line.Contains('Ending: open-ended')) { $openEnded = $true; break }
    }
}

$deadlineFile = ''
$deadlinePath = Get-NSLayoutPath $ns 'deadline'
if ((Test-Path -LiteralPath $deadlinePath -PathType Leaf) -and -not (Test-NSReparsePoint $deadlinePath)) {
    $raw = ([IO.File]::ReadAllText($deadlinePath)).Trim()
    if ($raw -match '^[0-9]+$') { $deadlineFile = $raw }
}
$policyDeadline = ''
if (-not $policyShelved -and [string]$policyState['state'] -eq 'valid' -and $null -ne $policyState['policy']) {
    $candidate = Get-NSMapValue $policyState['policy'] 'deadlineEpoch'
    if (Test-NSJsonInteger $candidate) { $policyDeadline = [string][long]$candidate }
}

if (-not [string]::IsNullOrEmpty($policyDeadline)) {
    Write-Ok ("deadline $policyDeadline (policy - write it to " + (Get-NSLayoutPath $ns 'deadline') + ')')
}
elseif (-not [string]::IsNullOrEmpty($deadlineFile)) {
    Write-Ok "deadline $deadlineFile (file - keep it and adopt it as the policy deadlineEpoch)"
}
elseif ($openEnded) {
    Write-Refuse 'deadline an open-ended item has no clock, and a walkthrough with no clock never ends'
    Write-Repair 'compose the shift through Hunt, which asks for hours; never invent a number'
}
else {
    Write-Ok 'deadline none (finite list - the last tick is the natural end)'
}

# -------------------------------------------------------------- journal
$logPath = Get-NSLayoutPath $ns 'shift-log'
if (-not $DryRun -and -not $keepFinished -and (Test-Path -LiteralPath $logPath -PathType Leaf) -and -not (Test-NSReparsePoint $logPath)) {
    if ((Get-Item -LiteralPath $logPath).Length -gt 512000) {
        # The journal joins the folder of the shift that ended last, beside anything Archive filed
        # there already, or a folder claimed for today when no shift is on record.
        try {
            $rotateGroup = $endedGroup
            if ([string]::IsNullOrEmpty($rotateGroup)) {
                $rotateGroup = Get-NSArchiveDir -Workspace $workspace -Date (Get-Date -Format 'yyyy-MM-dd') -ShiftId 'unknown'
            }
            $rotated = ''
            if (-not [string]::IsNullOrEmpty($rotateGroup)) { $rotated = Save-NSArchiveJournal $workspace $rotateGroup }
            if (-not [string]::IsNullOrEmpty($rotated)) {
                Write-Ok ('journal rotated to ' + $rotated.Substring($ns.Length).TrimStart([char]'/', [char]'\').Replace('\', '/'))
            }
        }
        catch {
            Write-Warn ('journal could not be rotated: ' + $_.Exception.Message)
        }
    }
}

# ------------------------------------------------ host permission mode
# What a headless worker or revival of this host will be allowed to do, in the host's own terms.
$readsFrom = if ($workTargetOk) { $workTarget } else { $workspace }
$verdicts = Invoke-NSHostBehaviour $HostName 'Get-NSHostPermissionsVerdicts' @($readsFrom, $ns, $workspace)
if ($null -eq $verdicts) { Write-Ok 'permissions host unknown - no permission-mode note' }
else { foreach ($line in @($verdicts)) { Write-NSVerdictLine $line } }
# A host whose question tool reaches no hook: the deny is the owner's answer though nothing enforces it.
$unfencedQuestions = if ($HostName -cin (Get-NSHostNames)) { [string](Get-NSHostDescriptor "$pluginRoot" $HostName)['UNFENCED_QUESTIONS'] } else { '' }
if ($unfencedQuestions.Length -gt 0) { Write-Warn "questions $unfencedQuestions" }
# Asking the owner by phone needs a host tool whose reply comes back to the session.
if ($null -ne $rules -and (Test-NSAskOwnerEnabled -Workspace $workspace)) {
    $ownerPing = if ($HostName -cin (Get-NSHostNames)) { [string](Get-NSHostDescriptor "$pluginRoot" $HostName)['OWNER_PING'] } else { '' }
    if ($ownerPing.Length -gt 0) {
        Write-Ok ("ask-owner on: wait $(Get-NSAskOwnerWaitMinutes -Workspace $workspace) minutes for a reply; ping with $ownerPing")
        # The host's phone settings, read where the host opened (its project settings), not the work target.
        $phoneGaps = @(Invoke-NSHostBehaviour $HostName 'Get-NSHostOwnerPingGaps' @($hostRoot) | Where-Object { -not [string]::IsNullOrEmpty($_) })
        if ($phoneGaps.Count -gt 0) { Write-Warn ("ask-owner-phone $($phoneGaps -join '; ') - Customize offers the fix") }
    }
    else {
        Write-Warn 'ask-owner on, but this host has no phone channel that carries a reply back; owner decisions are parked as usual'
    }
}

# --------------------------------------------------------- gate baseline
# Opt-in through baselineGates. Each `## Gates` command runs once in the work target before arming,
# so a gate that is already red is on record as the baseline and is not read as tonight's failure.
# Only on a real run that refused nothing; a red gate warns, and the shift still arms.
# Mirrors start-preflight.sh.
if (-not $script:Refused -and -not $DryRun -and $workTargetOk -and
    ([string](Get-NSRule $workspace 'baselineGates' '')) -match '^(?i:true)$') {
    $gateCommands = @(Get-NSPunchGateCommands (Get-NSLayoutPath $ns 'punch-list'))
    foreach ($gateCommand in $gateCommands) {
        $gateCode = 0
        Push-Location -LiteralPath $workTarget
        try {
            $null = & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -Command $gateCommand 2>$null
            $gateCode = $LASTEXITCODE
        }
        catch { $gateCode = 1 }
        finally { Pop-Location }
        if ($gateCode -eq 0) {
            Write-Ok "gate-baseline green before the shift: $gateCommand"
        }
        else {
            Write-Warn "gate-baseline red before the shift (exit $gateCode): $gateCommand"
            Write-NSShiftEndLog $ns "gate-baseline: red before the shift (exit $gateCode): $gateCommand"
        }
    }
    if ($gateCommands.Count -eq 0) { Write-Ok 'gate-baseline no gate commands in the punch list' }
}

if ($script:Refused) { exit 1 }
if (-not $DryRun -and -not $keepFinished) {
    try { Update-NSDecisionPages $ns }
    catch { Write-Warn ('decisions the decisions pages were not rebuilt: ' + $_.Exception.Message) }
}
exit 0
