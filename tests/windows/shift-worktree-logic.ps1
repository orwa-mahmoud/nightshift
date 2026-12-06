# Shift worktrees on native Windows: the PowerShell half of tests/shift-worktree.bats.
# Run on macOS or Windows: pwsh -File tests/windows/shift-worktree-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$plugin = Join-Path $repository 'plugins/nightshift'
Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking
$rulesTemplate = Join-Path $plugin 'config/nightshift-rules-template.json'
$preflight = Join-Path $plugin 'runtime/windows/start-preflight.ps1'
$hostExe = (Get-Process -Id $PID).Path
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

# PowerShell drops a bare -- on a call, and a -File call cannot carry one: either way the CLI gets its
# options, and a -- that does arrive is not one of them.
$probe = Join-Path ([IO.Path]::GetTempPath()) ('ns-cli-args-' + [Guid]::NewGuid().ToString('N') + '.ps1')
[IO.File]::WriteAllText($probe, 'param([string]$Item, [Parameter(ValueFromRemainingArguments = $true)][string[]]$CliRest = @())' + "`n" + '(Get-NSCliArguments $CliRest) -join "|"' + "`n", $utf8)
try {
    Expect-True ((& $probe -Item a -- --trust --model x) -ceq '--trust|--model|x') 'options after -- reach the CLI'
    Expect-True ((& $probe -Item a '--' --trust) -ceq '--trust') 'a -- that arrives is the separator'
    Expect-True ([string]::IsNullOrEmpty([string](& $probe -Item a))) 'nothing is added when nothing is given'
}
finally { Remove-Item -LiteralPath $probe -Force }

function Invoke-Git { param([string]$Directory, [string[]]$Arguments) $null = Invoke-NSGitCommand $Directory $Arguments }

# Invoke-Archive <script> <site> - Archive's output, stdout and stderr together. Windows PowerShell
# turns a native command's stderr into an error record, which 'Stop' would make terminating.
function Invoke-Archive {
    param([string]$Script, [string]$Site)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { return ((& $hostExe -NoProfile -NonInteractive -File $Script -Project $Site 2>&1 | ForEach-Object { [string]$_ }) -join "`n") }
    finally { $ErrorActionPreference = $previous }
}

# New-Site <path> <shift-block> - a version-2 workspace beside its code repo, no shift armed, one open
# item, the owner's shift block merged from the hashtable. The repo ignores .env files and the owner
# has uncommitted work in it. The snapshot is recorded.
function New-Site {
    param([Parameter(Mandatory = $true)][string]$Path, [hashtable]$Shift = @{})
    $ns = Join-Path $Path '.nightshift'
    $repo = Join-Path $Path 'repo'
    $null = New-Item -ItemType Directory -Path (Join-Path $ns 'run'), $repo -Force
    $rules = [IO.File]::ReadAllText($rulesTemplate) | ConvertFrom-Json
    foreach ($key in $Shift.Keys) { $rules.shift | Add-Member -NotePropertyName $key -NotePropertyValue $Shift[$key] -Force }
    [IO.File]::WriteAllText((Join-Path $ns 'rules.json'), ($rules | ConvertTo-Json -Depth 8), $utf8)
    [IO.File]::WriteAllText((Join-Path $ns 'state-version'), "2`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'), ("# Punch List " + [char]0x2014 + " Worktree trial`n`n## Items`n`n- [ ] **1. Change the app.**`n  - Verify: x`n  - Commit: ``feat: x```n"), $utf8)
    Invoke-Git $repo @('init', '-q')
    Invoke-Git $repo @('config', 'user.email', 'dev@example.com')
    Invoke-Git $repo @('config', 'user.name', 'tester')
    [IO.File]::WriteAllText((Join-Path $repo 'app.txt'), "app`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $repo '.gitignore'), ".env*`n", $utf8)
    Invoke-Git $repo @('add', 'app.txt', '.gitignore')
    Invoke-Git $repo @('commit', '-q', '-m', 'app')
    [IO.File]::WriteAllText((Join-Path $repo '.env'), "SECRET=real`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $repo '.env.test'), "SECRET=test`n", $utf8)
    [IO.File]::AppendAllText((Join-Path $repo 'app.txt'), "owner work in progress`n", $utf8)
    $null = & $hostExe -NoProfile -NonInteractive -File $preflight -Project $Path -Phase snapshot
    return (Resolve-NSCanonicalPath $Path)
}

function Invoke-Worktree {
    param([string]$Path)
    $out = @(& $hostExe -NoProfile -NonInteractive -File $preflight -Project $Path -Phase worktree)
    return [pscustomobject]@{ ExitCode = $LASTEXITCODE; Lines = $out; Text = ($out -join "`n") }
}

function Invoke-HelperPhase {
    param([string]$Path)
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = 'export-csv-helper-ab12'
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $out = @(& $hostExe -NoProfile -NonInteractive -File $preflight -Project $Path -Phase worktree 2>&1 | ForEach-Object { [string]$_ })
        return [pscustomobject]@{ ExitCode = $LASTEXITCODE; Text = ($out -join "`n") }
    }
    finally {
        $ErrorActionPreference = $previous
        if ([string]::IsNullOrEmpty($saved)) { Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue }
        else { $env:NIGHTSHIFT_RUN = $saved }
    }
}

function New-HelperRecord {
    param([string]$Site)
    $recordDir = Join-Path $Site '.nightshift/runs/export-csv/helpers/helper-ab12/run'
    $null = New-Item -ItemType Directory -Path $recordDir -Force
    [IO.File]::WriteAllText((Join-Path $recordDir 'helper'), "parent=export-csv`nitem=ab12`n", $utf8)
    return $recordDir
}

# New-RunsSite <path> - a version-3 workspace with no run yet, its code repo beside it holding a commit
# and the owner's uncommitted work, and two plans waiting in staging: "Export CSV" and "Dark mode".
function New-RunsSite {
    param([Parameter(Mandatory = $true)][string]$Path)
    $ns = Join-Path $Path '.nightshift'
    $repo = Join-Path $Path 'repo'
    $null = New-Item -ItemType Directory -Path (Join-Path $ns 'run'), (Join-Path $ns 'runs'), (Join-Path $ns 'staging/plans'), $repo -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $ns 'rules.json')
    [IO.File]::WriteAllText((Join-Path $ns 'state-version'), "3`n", $utf8)
    Invoke-Git $repo @('init', '-q')
    Invoke-Git $repo @('config', 'user.email', 'dev@example.com')
    Invoke-Git $repo @('config', 'user.name', 'tester')
    [IO.File]::WriteAllText((Join-Path $repo 'app.txt'), "app`n", $utf8)
    Invoke-Git $repo @('add', 'app.txt')
    Invoke-Git $repo @('commit', '-q', '-m', 'app')
    [IO.File]::AppendAllText((Join-Path $repo 'app.txt'), "owner work in progress`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $repo 'notes.txt'), "notes`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $ns 'run/work-target'), (Resolve-NSCanonicalPath $repo) + "`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $ns 'run/work-mode'), "repository`n", $utf8)
    foreach ($name in @('Export CSV', 'Dark mode')) {
        $file = Join-Path $ns ('staging/plans/' + $name.ToLowerInvariant().Replace(' ', '-') + '.md')
        [IO.File]::WriteAllText($file, ("# Punch List " + [char]0x2014 + " $name`n`n## Contract`n`n- Work in the run.`n`n## Gates`n`n## Items`n`n- [ ] **1. Do $name.**`n  - Verify: true`n  - Commit: ``feat: x```n"), $utf8)
    }
    return (Resolve-NSCanonicalPath $Path)
}

# Get-OwnerState <repo> - HEAD, index, edits and files of the owner's checkout, as one string.
function Get-OwnerState {
    param([string]$Repo)
    return ((@(& git -C $Repo rev-parse HEAD) + @(& git -C $Repo status --porcelain) + @(& git -C $Repo diff) +
            @(& git -C $Repo diff --cached) + [IO.File]::ReadAllText((Join-Path $Repo 'app.txt')) +
            [IO.File]::ReadAllText((Join-Path $Repo 'notes.txt'))) -join "`n")
}

# Invoke-StartRun <workspace> <plan> [-Background] - start-run.ps1's verdicts and exit code.
function Invoke-StartRun {
    param([string]$Path, [string]$Plan, [switch]$Background, [string[]]$CliArgs)
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $null
    try {
        $arguments = @('-NoProfile', '-NonInteractive', '-File', (Join-Path $plugin 'runtime/windows/start-run.ps1'), '-Project', $Path, '-Plan', $Plan, '-HostName', 'claude')
        if ($Background) { $arguments += '-Background' }
        if ($null -ne $CliArgs -and $CliArgs.Count -gt 0) { $arguments += $CliArgs }
        $out = @(& $hostExe @arguments 2>&1 | ForEach-Object { [string]$_ })
        return [pscustomobject]@{ ExitCode = $LASTEXITCODE; Text = ($out -join "`n") }
    }
    finally { $env:NIGHTSHIFT_RUN = $saved }
}

# Invoke-StartHelper <workspace> <item> - start-helper.ps1's verdicts and exit code, from the run
# export-csv.
function Invoke-StartHelper {
    param([string]$Path, [string]$Item, [string]$HostName = 'claude', [switch]$Review, [string[]]$CliArgs)
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = 'export-csv'
    try {
        $extra = @()
        if ($Review) { $extra += '-Review' }
        if ($null -ne $CliArgs -and $CliArgs.Count -gt 0) { $extra += $CliArgs }
        $out = @(& $hostExe -NoProfile -NonInteractive -File (Join-Path $plugin 'runtime/windows/start-helper.ps1') -Project $Path -Item $Item -HostName $HostName @extra 2>&1 | ForEach-Object { [string]$_ })
        return [pscustomobject]@{ ExitCode = $LASTEXITCODE; Text = ($out -join "`n") }
    }
    finally { $env:NIGHTSHIFT_RUN = $saved }
}

# New-HelperParent <path> - a runs site whose "Export CSV" run is on shift in its own worktree, with
# one commit of its own and its item's id set to ab12. Returns the workspace.
function New-HelperParent {
    param([string]$Path)
    $site = New-RunsSite $Path
    $null = Invoke-StartRun $site 'Export CSV'
    $runDir = Join-Path $site '.nightshift/runs/export-csv'
    $list = Join-Path $runDir 'punch-list.md'
    [IO.File]::WriteAllText($list, ([IO.File]::ReadAllText($list) -creplace '<!-- id: [a-z0-9]+ -->', '<!-- id: ab12 -->'), $utf8)
    [IO.File]::WriteAllText((Join-Path $runDir 'run/.shift-armed'), '', $utf8)
    $env:NIGHTSHIFT_RUN = 'export-csv'
    try { $tree = Resolve-NSWorkTarget $site } finally { $env:NIGHTSHIFT_RUN = $null }
    [IO.File]::WriteAllText((Join-Path $tree 'parent.txt'), "parent change`n", $utf8)
    Invoke-Git $tree @('add', 'parent.txt')
    Invoke-Git $tree @('-c', 'user.name=t', '-c', 'user.email=t@example.com', 'commit', '-q', '-m', 'feat: parent')
    return $site
}

# Get-RunValue <run> <scriptblock> - the block's value with NIGHTSHIFT_RUN set to <run>.
function Get-RunValue {
    param([string]$Run, [scriptblock]$Block)
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Run
    try { return (& $Block) } finally { $env:NIGHTSHIFT_RUN = $saved }
}

function New-TestWorker {
    param([string]$Directory, [string]$Name, [switch]$RecordExit)
    $path = Join-Path $Directory $Name
    if (Test-NSWindows) {
        $script = if ($RecordExit) { "@echo worked a bit`r`n@exit /b 3`r`n" }
        else { "@powershell.exe -NoProfile -NonInteractive -Command Start-Sleep -Seconds 30`r`n" }
        [IO.File]::WriteAllText("$path.cmd", $script, $utf8)
    }
    else {
        $script = if ($RecordExit) { "#!/bin/sh`necho worked a bit`nexit 3`n" }
        else { "#!/bin/sh`nexec sleep 30`n" }
        [IO.File]::WriteAllText($path, $script, $utf8)
        & chmod +x $path
    }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-shift-worktree-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
$stubDir = Join-Path $root 'stub-bin'
$null = New-Item -ItemType Directory -Path $stubDir
$blockingWorker = 'nightshift-test-worker'
$exitingWorker = 'nightshift-test-exit'
$savedPath = $env:PATH
$env:PATH = $stubDir + [IO.Path]::PathSeparator + $savedPath
try {
    New-TestWorker $stubDir $blockingWorker
    New-TestWorker $stubDir $exitingWorker -RecordExit
    # isolation none leaves the shift in the work target.
    $plain = New-Site (Join-Path $root 'plain')
    $run = Invoke-Worktree $plain
    Expect-True ($run.ExitCode -eq 0 -and $run.Text.Contains('ok worktree none - the shift works in the work target itself')) "none: $($run.Text)"
    Expect-True ((Resolve-NSWorkTarget $plain) -eq (Resolve-NSCanonicalPath (& git -C (Join-Path $plain 'repo') rev-parse --show-toplevel))) 'none keeps the checkout as the work target'

    # isolation worktree: its own prepared worktree and branch; the checkout stays as it was.
    $site = New-Site (Join-Path $root 'isolated') @{ isolation = 'worktree'; copyIn = @('.env.test'); prepare = "Set-Content -Path .env.prepared -Value yes" }
    $repo = Join-Path $site 'repo'
    $headBefore = (& git -C $repo rev-parse HEAD)
    $statusBefore = (& git -C $repo status --porcelain) -join "`n"
    $run = Invoke-Worktree $site
    $branch = 'shift/' + (Get-Date -Format 'yyyy-MM-dd') + '-worktree-trial'
    Expect-True ($run.ExitCode -eq 0 -and $run.Text.Contains("branch $branch from " + $headBefore.Substring(0, 7) + ' - work there')) "worktree: $($run.Text)"
    $worktree = Get-NSShiftWorktreeField $site 'path'
    Expect-True ((& git -C $worktree rev-parse --abbrev-ref HEAD) -ceq $branch) 'the worktree is on the shift branch'
    Expect-True (Test-Path -LiteralPath (Join-Path $worktree '.env.prepared')) 'prepare ran in the worktree'
    Expect-True (Test-Path -LiteralPath (Join-Path $worktree '.env.test')) 'copyIn copied the listed file'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $worktree '.env'))) 'an unlisted ignored file stays out'
    Expect-True ((Resolve-NSWorkTarget $site) -eq (Resolve-NSCanonicalPath $worktree)) 'the worktree is the work target'
    Expect-True ((Resolve-NSOwnerWorkTarget $site) -eq (Resolve-NSCanonicalPath (& git -C $repo rev-parse --show-toplevel))) 'the owner work target is still the checkout'
    [IO.File]::WriteAllText((Join-Path $worktree 'feature.txt'), "feature`n", $utf8)
    Invoke-Git $worktree @('add', 'feature.txt')
    Invoke-Git $worktree @('-c', 'user.name=t', '-c', 'user.email=t@example.com', 'commit', '-q', '-m', 'feat: feature')
    Expect-True ((& git -C $repo rev-parse HEAD) -ceq $headBefore) 'the checkout keeps its HEAD'
    Expect-True (((& git -C $repo status --porcelain) -join "`n") -ceq $statusBefore) 'the checkout keeps its index and edits'
    $run = Invoke-Worktree $site
    Expect-True ($run.Text.Contains("this shift's worktree, kept")) "a second run keeps the worktree: $($run.Text)"

    # Status and the morning page follow the worktree.
    $status = (& $hostExe -NoProfile -NonInteractive -File (Join-Path $plugin 'runtime/windows/status.ps1') -Project $site) -join "`n"
    Expect-True ($status.Contains("isolation worktree, branch $branch")) "status: $status"
    $morning = (& $hostExe -NoProfile -NonInteractive -File (Join-Path $plugin 'runtime/windows/morning-receipt.ps1') -Project $site) -join "`n"
    Expect-True ($morning.Contains("- Isolation: worktree, branch $branch from " + $headBefore.Substring(0, 7))) "morning isolation: $morning"
    Expect-True ($morning.Contains('- Branch: 1 file changed, 1 insertion(+)')) "morning branch: $morning"
    Expect-True ($morning.Contains("merge --ff-only $branch")) "morning merge: $morning"

    # Archive: unmerged keeps the worktree; merged removes it and keeps the branch.
    $id = Get-NSShiftWorktreeField $site 'shift'
    [IO.File]::WriteAllText((Get-NSLayoutPath (Join-Path $site '.nightshift') 'ended'), "shiftId=$id`narchiveRoot=archive`narchiveLayout=date`n", $utf8)
    $archive = Join-Path $plugin 'runtime/windows/archive-receipts.ps1'
    $out = Invoke-Archive $archive $site
    Expect-True ($out.Contains("kept the shift worktree ${worktree}: branch $branch is not merged") -and (Test-Path -LiteralPath $worktree)) "unmerged archive: $out"
    Invoke-Git $repo @('stash', '-q')
    Invoke-Git $repo @('merge', '-q', '--ff-only', $branch)
    Invoke-Git $repo @('stash', 'pop', '-q')
    $out = Invoke-Archive $archive $site
    Expect-True ($out.Contains("removed the shift worktree $worktree; branch $branch is merged and kept")) "merged archive: $out"
    Expect-True (-not (Test-Path -LiteralPath $worktree)) 'the merged worktree folder is gone'
    Expect-True (@(& git -C $repo branch --list $branch).Count -eq 1) 'the branch is never deleted'

    # A prepare that fails leaves the worktree. The same phase finishes it once the failure is fixed.
    $failing = New-Site (Join-Path $root 'failing') @{ isolation = 'worktree'; prepare = 'if (-not (Test-Path -LiteralPath repaired)) { exit 1 }' }
    $run = Invoke-Worktree $failing
    Expect-True ($run.ExitCode -eq 1 -and $run.Text.Contains('refuse worktree prepare exited 1 in ')) "failing prepare: $($run.Text)"
    Expect-True ($run.Text.Contains('fix the failure in ') -and $run.Text.Contains('then run the worktree phase again; nothing was armed')) `
        "the repair keeps the worktree: $($run.Text)"
    Expect-True ((Get-NSShiftWorktreeField $failing 'path').Length -eq 0) 'no record is written until prepare succeeds'
    $failingRepo = Join-Path $failing 'repo'
    $failingId = ([IO.File]::ReadAllText((Get-NSLayoutPath (Join-Path $failing '.nightshift') 'shift-policy')) | ConvertFrom-Json).shiftId
    $failingTree = Join-Path $failing ".nightshift/worktrees/$failingId"
    $failingBranch = 'shift/' + (Get-Date -Format 'yyyy-MM-dd') + '-worktree-trial'
    Expect-True ((Test-Path -LiteralPath $failingTree -PathType Container) -and (@(& git -C $failingRepo branch --list $failingBranch).Count -eq 1)) `
        'the worktree and its branch stay'
    [IO.File]::WriteAllText((Join-Path $failingTree 'repaired'), "ok`n")
    $run = Invoke-Worktree $failing
    Expect-True ($run.ExitCode -eq 0 -and $run.Text.Contains("ok worktree $failingTree branch $failingBranch from ")) `
        "the same worktree is prepared again: $($run.Text)"
    Expect-True (@(& git -C $failingRepo worktree list).Count -eq 2) 'the retry does not add a second worktree'

    # A session already in a linked worktree gets no second one.
    $hosted = New-Site (Join-Path $root 'hosted') @{ isolation = 'worktree' }
    $hostWorktree = Join-Path $hosted 'host-wt'
    Invoke-Git (Join-Path $hosted 'repo') @('worktree', 'add', '-q', '-b', 'host-made', $hostWorktree)
    [IO.File]::WriteAllText((Get-NSLayoutPath (Join-Path $hosted '.nightshift') 'work-target'), ((Resolve-NSCanonicalPath $hostWorktree) + "`n"), $utf8)
    $run = Invoke-Worktree $hosted
    Expect-True ($run.Text.Contains('ok worktree host ') -and $run.Text.Contains('already works in its own worktree')) "host worktree: $($run.Text)"

    # Artifact mode ignores the setting, and Status says so.
    $artifact = New-Site (Join-Path $root 'artifact') @{ isolation = 'worktree' }
    [IO.File]::WriteAllText((Get-NSLayoutPath (Join-Path $artifact '.nightshift') 'work-mode'), "artifact`n", $utf8)
    $run = Invoke-Worktree $artifact
    Expect-True ($run.Text.Contains('ok worktree not-applicable - artifact mode works in its folder')) "artifact: $($run.Text)"
    $status = (& $hostExe -NoProfile -NonInteractive -File (Join-Path $plugin 'runtime/windows/status.ps1') -Project $artifact) -join "`n"
    Expect-True ($status.Contains('isolation not-applicable (artifact mode)')) "artifact status: $status"

    # Two named plans from a dirty owner checkout: two run folders, two worktrees, the owner's files
    # exactly as they were. The path holds a space.
    $runs = New-RunsSite (Join-Path $root 'named runs')
    $runsRepo = Join-Path $runs 'repo'
    $before = Get-OwnerState $runsRepo
    $first = Invoke-StartRun $runs 'Export CSV'
    Expect-True ($first.ExitCode -eq 0 -and $first.Text.Contains('ok run export-csv')) "first run: $($first.Text)"
    $second = Invoke-StartRun $runs 'Dark mode'
    Expect-True ($second.ExitCode -eq 0 -and $second.Text.Contains('ok run dark-mode')) "second run: $($second.Text)"
    Expect-True (Test-Path -LiteralPath (Join-Path $runs '.nightshift/runs/export-csv/punch-list.md')) 'the first run holds its punch list'
    Expect-True (Test-Path -LiteralPath (Join-Path $runs '.nightshift/runs/dark-mode/punch-list.md')) 'the second run holds its punch list'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $runs '.nightshift/staging/plans/export-csv.md'))) 'the first plan left staging'
    Expect-True (@(& git -C $runsRepo worktree list).Count -eq 3) 'each run has its own worktree'
    Expect-True ((Get-OwnerState $runsRepo) -ceq $before) "the owner's checkout is unchanged"
    $runRules = [IO.File]::ReadAllText((Join-Path $runs '.nightshift/runs/export-csv/rules.json')) | ConvertFrom-Json
    Expect-True ($runRules.shift.isolation -ceq 'worktree') 'the run rules give the run its worktree'

    # A taken branch name gets the next free suffix. The old branch stays, and the plan leaves staging.
    $taken = New-RunsSite (Join-Path $root 'taken branch')
    $takenRepo = Join-Path $taken 'repo'
    $takenBranch = 'shift/' + (Get-Date -Format 'yyyy-MM-dd') + '-export-csv'
    Invoke-Git $takenRepo @('branch', $takenBranch)
    $before = Get-OwnerState $takenRepo
    $takenRun = Invoke-StartRun $taken 'Export CSV'
    Expect-True ($takenRun.ExitCode -eq 0 -and $takenRun.Text.Contains('leaving the old work in place')) "taken branch: $($takenRun.Text)"
    Expect-True (@(& git -C $takenRepo branch --list $takenBranch).Count -eq 1) 'the old branch stays'
    Expect-True (@(& git -C $takenRepo branch --list ($takenBranch + '-2')).Count -eq 1) 'the shift takes the next free suffix'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $taken '.nightshift/staging/plans/export-csv.md'))) 'the plan leaves staging'
    Expect-True ((Get-OwnerState $takenRepo) -ceq $before) "the owner's checkout is unchanged"
    Expect-True ([IO.File]::ReadAllText((Join-Path $taken '.nightshift/runs/export-csv/run/shift-log.md')).Contains('leaving the old work in place')) `
        'the shift log records the suffix'

    # A worktree root that is a file leaves the plan staged. Clearing it finishes the same run.
    $blocked = New-RunsSite (Join-Path $root 'blocked run')
    $blockedRepo = Join-Path $blocked 'repo'
    $before = Get-OwnerState $blockedRepo
    [IO.File]::WriteAllText((Join-Path $blocked '.nightshift/worktrees'), '')
    $refused = Invoke-StartRun $blocked 'Export CSV'
    Expect-True ($refused.ExitCode -eq 1 -and $refused.Text -cmatch '(?m)^refuse worktree ') "blocked worktree folder: $($refused.Text)"
    Expect-True (Test-Path -LiteralPath (Join-Path $blocked '.nightshift/staging/plans/export-csv.md')) 'the plan stays staged'
    Expect-True (@(& git -C $blockedRepo worktree list).Count -eq 1) 'no worktree is left'
    Expect-True ((Get-OwnerState $blockedRepo) -ceq $before) "the owner's checkout is unchanged after the refusal"
    Remove-Item -LiteralPath (Join-Path $blocked '.nightshift/worktrees') -Force
    $cleared = Invoke-StartRun $blocked 'Export CSV'
    Expect-True ($cleared.ExitCode -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $blocked '.nightshift/staging/plans/export-csv.md'))) `
        "clearing the block finishes the same run: $($cleared.Text)"
    Expect-True (((@(Get-ChildItem -LiteralPath (Join-Path $blocked '.nightshift/runs') -Directory).Name) -join ',') -ceq 'export-csv') `
        'the retry does not open a second run'

    # A worktree run's permissions verdict names the settings its worker reads: the checkout's committed
    # settings before the worktree exists, the worktree's own once it does, never the workspace's.
    $permsSite = New-RunsSite (Join-Path $root 'permissions')
    $oldConfigDir = $env:CLAUDE_CONFIG_DIR
    $env:CLAUDE_CONFIG_DIR = Join-Path $root 'claude-config'
    $null = New-Item -ItemType Directory -Force -Path $env:CLAUDE_CONFIG_DIR
    try {
        $firstStart = Invoke-StartRun $permsSite 'Export CSV'
        Expect-True ($firstStart.Text -cmatch "(?m)^warn permissions no frictionless grant in the new worktree's \.claude \(committed in \S*[\\/]permissions[\\/]repo\)") "a new worktree run names the committed settings: $($firstStart.Text)"
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $permsSite '.claude')
        [IO.File]::WriteAllText((Join-Path $permsSite '.claude/settings.local.json'), '{"permissions":{"defaultMode":"bypassPermissions"}}')
        $againStart = Invoke-StartRun $permsSite 'Export CSV'
        $env:NIGHTSHIFT_RUN = 'export-csv'
        try { $permsTree = Resolve-NSWorkTarget $permsSite } finally { $env:NIGHTSHIFT_RUN = $null }
        Expect-True ($againStart.Text.Contains("warn permissions no frictionless grant in $permsTree/.claude or")) "a started worktree run names the worktree's settings: $($againStart.Text)"
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $permsTree '.claude')
        [IO.File]::WriteAllText((Join-Path $permsTree '.claude/settings.local.json'), '{"permissions":{"allow":["Edit"]}}')
        $grantedStart = Invoke-StartRun $permsSite 'Export CSV'
        Expect-True (-not ($grantedStart.Text -cmatch '(?m)^warn permissions')) "a grant in the worktree clears the warning: $($grantedStart.Text)"
    }
    finally { $env:CLAUDE_CONFIG_DIR = $oldConfigDir }

    # A background start whose worker cannot start arms nothing and leaves the plan staged.
    $background = New-RunsSite (Join-Path $root 'background run')
    $env:NIGHTSHIFT_WATCH_AGENT = Join-Path $root 'missing-agent'
    try { $noWorker = Invoke-StartRun $background 'Dark mode' -Background } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
    Expect-True ($noWorker.ExitCode -eq 1 -and $noWorker.Text.Contains('missing-agent is not installed')) "missing worker: $($noWorker.Text)"
    Expect-True (Test-Path -LiteralPath (Join-Path $background '.nightshift/staging/plans/dark-mode.md')) 'the background plan stays staged'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $background '.nightshift/runs/dark-mode/run/.shift-armed'))) 'nothing is armed'

    # A background worker starts in its run's worktree, which the host names as its project: the
    # worktree gets the link that leads its hooks back to the workspace before anything launches.
    # Where powershell.exe does not exist the launch itself fails, after the link is written.
    if ($null -eq (Get-Command powershell.exe -ErrorAction SilentlyContinue)) {
        $linked = New-RunsSite (Join-Path $root 'linked run')
        $env:NIGHTSHIFT_WATCH_AGENT = 'pwsh -NoProfile -Command exit'
        try { $launch = Invoke-StartRun $linked 'Dark mode' -Background } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
        $env:NIGHTSHIFT_RUN = 'dark-mode'
        try { $linkedTree = Resolve-NSWorkTarget $linked } finally { $env:NIGHTSHIFT_RUN = $null }
        Expect-True ($launch.Text.Contains('could not be started headless')) "launch without powershell.exe: $($launch.Text)"
        Expect-True ((Resolve-NSWorkspaceRoot $linkedTree) -eq (Resolve-NSCanonicalPath $linked)) "the worktree leads back to the workspace: $linkedTree"
        Expect-True ([string]::IsNullOrEmpty((@(& git -C $linkedTree status --porcelain) -join ''))) 'git does not see the link as a change'
    }

    # A worker that exits at once never worked the run: it is reported, and nothing stays armed.
    # The launch needs powershell.exe, so this runs on Windows.
    if ($null -ne (Get-Command powershell.exe -ErrorAction SilentlyContinue)) {
        $quick = New-RunsSite (Join-Path $root 'quick exit')
        $env:NIGHTSHIFT_WATCH_AGENT = 'cmd /c exit 1'
        $env:NIGHTSHIFT_WORKER_SETTLE_SECONDS = '3'
        try { $exited = Invoke-StartRun $quick 'Dark mode' -Background }
        finally { $env:NIGHTSHIFT_WATCH_AGENT = $null; $env:NIGHTSHIFT_WORKER_SETTLE_SECONDS = $null }
        Expect-True ($exited.ExitCode -eq 1 -and $exited.Text.Contains('refuse worker the claude CLI exited at once') -and -not $exited.Text.Contains('ok worker started')) "quick exit: $($exited.Text)"
        Expect-True ($exited.Text.Contains('retry: ns start-run') -and $exited.Text.Contains('--background --')) "quick exit names the retry: $($exited.Text)"
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $quick '.nightshift/runs/dark-mode/run/.shift-armed'))) 'quick exit: nothing is armed'
    }

    # Each host's headless launch, at the watchman's launch scope. The workspace that holds the run
    # folder is a working folder of the session, so a worker started in a worktree can open it.
    $claude = Get-NSBackgroundWorkerCommand -Workspace $runs -HostName claude -Scope 'host-default' -Prompt 'go'
    Expect-True ($claude.Name -ceq 'claude' -and ($claude.Arguments -join '|') -ceq "--add-dir|$runs|--session-id|$($claude.Session)|-p|go") "claude launch: $($claude.Arguments -join ' ')"
    $codex = Get-NSBackgroundWorkerCommand -Workspace $runs -HostName codex -Scope 'recorded:workspace-write' -Prompt 'go'
    Expect-True ($codex.Name -ceq 'codex' -and ($codex.Arguments -join '|') -ceq "exec|-s|workspace-write|--add-dir|$runs|go") "codex launch: $($codex.Arguments -join ' ')"
    $codexDefault = Get-NSBackgroundWorkerCommand -Workspace $runs -HostName codex -Scope 'host-default' -Prompt 'go'
    Expect-True (($codexDefault.Arguments -join '|') -ceq "exec|--add-dir|$runs|go") "codex default launch: $($codexDefault.Arguments -join ' ')"

    # Each default revival rung adds the workspace too, except codex exec resume, which has no option.
    $spaced = Join-Path $root 'work space'
    $rung = { param($h, $sid, $resume, $fresh, $scope) (Get-NSDefaultRevivalArguments -HostName $h -SessionId $sid -Resume $resume -Fresh $fresh -LaunchScope $scope -Workspace $spaced -Prompt 'go') -join '|' }
    Expect-True ((& $rung claude 'sid-1' $true $false 'host-default') -ceq "--resume|sid-1|--add-dir|$spaced|-p|go") 'claude resumes the recorded conversation with the workspace added'
    Expect-True ((& $rung claude '' $false $false 'host-default') -ceq "--continue|--add-dir|$spaced|-p|go") 'claude continues with the workspace added'
    Expect-True ((& $rung claude 'sid-1' $false $true 'host-default') -ceq "--add-dir|$spaced|-p|go") 'claude starts fresh with the workspace added'
    Expect-True ((& $rung codex 'sid-1' $true $false 'recorded:workspace-write') -ceq 'exec|resume|-c|sandbox_mode="workspace-write"|sid-1|go') 'codex resume is unchanged'
    Expect-True ((& $rung codex '' $false $true 'recorded:workspace-write') -ceq "exec|-s|workspace-write|--add-dir|$spaced|go") 'codex fresh exec adds the workspace'
    $refusedScope = Get-NSBackgroundWorkerCommand -Workspace $runs -HostName claude -Scope 'unavailable:host-grant' -Prompt 'go'
    Expect-True ($refusedScope.Error.Length -gt 0 -and $refusedScope.Name -ceq '') 'an unavailable scope starts nothing'
    $env:NIGHTSHIFT_WATCH_AGENT = 'my-agent --flag'
    try { $owned = Get-NSBackgroundWorkerCommand -Workspace $runs -HostName claude -Scope 'host-default' -Prompt 'go' }
    finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
    Expect-True ($owned.Name -ceq 'my-agent' -and ($owned.Arguments -join ' ') -ceq '--flag go') "owner agent: $($owned.Arguments -join ' ')"

    # Each run's watchman is told apart by its run.
    Expect-True (Test-NSWatchmanCommandForProject "bash /tmp/watchman.sh --project $runs --run a" $runs 'a') 'a run matches its own watchman'
    Expect-True (-not (Test-NSWatchmanCommandForProject "bash /tmp/watchman.sh --project $runs --run a" $runs 'b')) "another run's watchman does not match"

    # A stopped shift started again keeps its worktree, branch, commits and file map.
    $resumed = New-Site (Join-Path $root 'resumed') @{ isolation = 'worktree' }
    $resumedNs = Join-Path $resumed '.nightshift'
    $resumedRules = [IO.File]::ReadAllText((Join-Path $resumedNs 'rules.json')) | ConvertFrom-Json
    $resumedRules.receipts.evidence.fileMap = 'on'
    [IO.File]::WriteAllText((Join-Path $resumedNs 'rules.json'), ($resumedRules | ConvertTo-Json -Depth 8), $utf8)
    # The snapshot freezes the receipts settings, so it is taken again with the file map on.
    Remove-Item -LiteralPath (Get-NSLayoutPath $resumedNs 'shift-policy') -Force
    $null = & $hostExe -NoProfile -NonInteractive -File $preflight -Project $resumed -Phase snapshot
    $null = Invoke-Worktree $resumed
    $resumedTree = Get-NSShiftWorktreeField $resumed 'path'
    $resumedBranch = Get-NSShiftWorktreeField $resumed 'branch'
    $resumedBase = Get-NSFileMapField $resumed 'base'
    Expect-True ($resumedBase.Length -gt 0) 'the file map records where the shift started'
    [IO.File]::WriteAllText((Join-Path $resumedTree 'resumed.txt'), "resumed`n", $utf8)
    Invoke-Git $resumedTree @('add', 'resumed.txt')
    Invoke-Git $resumedTree @('-c', 'user.name=t', '-c', 'user.email=t@example.com', 'commit', '-q', '-m', 'feat: resumed')
    $resumedWork = (& git -C $resumedTree rev-parse HEAD)
    # Clock-out after a stop-work order: the ending names the shift, the policy is archived, STOP stays.
    $stoppedId = Get-NSShiftWorktreeField $resumed 'shift'
    [IO.File]::WriteAllText((Get-NSLayoutPath $resumedNs 'ended'), "shiftId=$stoppedId`narchiveRoot=archive`narchiveLayout=date`n", $utf8)
    $null = & $hostExe -NoProfile -NonInteractive -File (Join-Path $plugin 'runtime/windows/shift-policy.ps1') -Project $resumed -Command archive
    [IO.File]::WriteAllText((Get-NSLayoutPath $resumedNs 'stop'), '', $utf8)
    $start = @(& $hostExe -NoProfile -NonInteractive -File $preflight -Project $resumed -HostName claude)
    Expect-True ($LASTEXITCODE -eq 0) "the preflight of the stopped shift passes: $($start -join ' | ')"
    $null = & $hostExe -NoProfile -NonInteractive -File $preflight -Project $resumed -Phase snapshot
    $run = Invoke-Worktree $resumed
    Expect-True ($run.ExitCode -eq 0 -and $run.Text.Contains("ok worktree $resumedTree branch $resumedBranch - this shift's worktree, kept")) "the stopped shift keeps its worktree: $($run.Text)"
    $resumedId = [string](Get-NSShiftPolicyState $resumed)['policy']['shiftId']
    Expect-True ($resumedId -ceq $stoppedId) 'the started shift resumes with the policy, and the id, it ran with'
    Expect-True ((Get-NSShiftWorktreeField $resumed 'shift') -ceq $resumedId) 'the worktree record names the new shift'
    Expect-True ((Get-NSFileMapField $resumed 'shift') -ceq $resumedId) 'the file map names the new shift'
    Expect-True ((Get-NSFileMapField $resumed 'base') -ceq $resumedBase) 'the file map still starts where the shift did'
    Expect-True ((& git -C $resumedTree rev-parse HEAD) -ceq $resumedWork) 'the commits made before the stop are still there'

    # A helper starts at the parent's current commit and reads the parent's contract, deadline and
    # policy, keeping no copy of them. The launch needs powershell.exe; the run and its worktree are
    # made before it either way.
    $hp = New-HelperParent (Join-Path $root 'helper start')
    $hns = Join-Path $hp '.nightshift'
    [IO.File]::WriteAllText((Join-Path $hns 'runs/export-csv/run/deadline'), ([string]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 3600)) + "`n", $utf8)
    $parentPolicy = [IO.File]::ReadAllText((Join-Path $hns 'runs/export-csv/run/shift-policy.json'))
    $env:NIGHTSHIFT_WATCH_AGENT = $blockingWorker
    try { $started = Invoke-StartHelper $hp 'ab12' } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
    $h = 'export-csv-helper-ab12'
    Expect-True ($started.Text.Contains("ok helper $h")) "helper start: $($started.Text)"
    if ($null -eq (Get-Command powershell.exe -ErrorAction SilentlyContinue)) {
        Expect-True ($started.ExitCode -eq 1 -and $started.Text.Contains('could not be started headless')) "helper launch without powershell.exe: $($started.Text)"
    }
    else {
        Expect-True ($started.ExitCode -eq 0) "helper launch: $($started.Text)"
    }
    $helperHome = Join-Path $hns 'runs/export-csv/helpers/helper-ab12'
    Expect-True ((Test-Path -LiteralPath $helperHome -PathType Container) -and -not (Test-Path -LiteralPath (Join-Path $hns "runs/$h"))) 'the helper lives inside its shift and nowhere else'
    Expect-True ((Get-NSLayoutHelperField $hns $h 'parent') -ceq 'export-csv' -and (Get-NSLayoutHelperField $hns $h 'item') -ceq 'ab12') 'the helper record names its parent and item'
    # Its run is billed to its own item from the launch, since no hook of the headless worker marks it.
    $helperLabel = [string](@(Get-NSItemRows (Join-Path $hns 'runs/export-csv/punch-list.md') 'open' | Where-Object { $_.Id -ceq 'ab12' })[0].Label)
    Expect-True ((Get-RunValue $h { Get-NSUsageActive $hns }) -ceq $helperLabel) "the helper's usage is charged to its item: $helperLabel"
    Expect-True ([IO.File]::ReadAllText((Join-Path $helperHome 'run/usage/marks.tsv')).Contains("`tarm`t")) "the helper's usage is armed at launch"
    $parentTree = Get-RunValue 'export-csv' { Resolve-NSWorkTarget $hp }
    $helperTree = Get-RunValue $h { Resolve-NSWorkTarget $hp }
    Expect-True ($helperTree -cne $parentTree) 'the helper has a worktree of its own'
    Expect-True ((& git -C $helperTree rev-parse HEAD) -ceq (& git -C $parentTree rev-parse HEAD)) "the helper starts at the parent's commit"
    Expect-True ((& git -C $helperTree symbolic-ref --short HEAD) -ceq ((& git -C $parentTree symbolic-ref --short HEAD) + '-helper-ab12')) 'the helper branch is named for its parent and item'
    foreach ($key in @('punch-list', 'deadline', 'shift-policy')) {
        Expect-True ((Get-RunValue $h { Get-NSLayoutPath $hns $key }) -ceq (Get-RunValue 'export-csv' { Get-NSLayoutPath $hns $key })) "the helper reads the parent's $key"
    }
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $helperHome 'punch-list.md')) -and -not (Test-Path -LiteralPath (Join-Path $helperHome 'run/shift-policy.json'))) 'nothing of the parent is copied into the helper'
    # Its receipt, evidence, snags, parked decisions and shift-log lines are the parent's files; its
    # worker's output stays in its own folder.
    foreach ($key in @('receipts', 'receipts-index', 'evidence', 'snag-log', 'parking-lot', 'shift-log')) {
        Expect-True ((Get-RunValue $h { Get-NSLayoutPath $hns $key }) -ceq (Get-RunValue 'export-csv' { Get-NSLayoutPath $hns $key })) "the helper writes the parent's $key"
    }
    Expect-True ((Get-RunValue $h { Get-NSLayoutPath $hns 'worker-output' }) -ceq (Get-RunValue $h { Join-Path (Split-Path -Parent (Get-NSLayoutPath $hns 'helper')) 'worker-output.log' })) "the helper's worker output stays in its own folder"
    # The helper works only its own item, and while its worker runs the coordinator never takes it,
    # though both write receipts in the same folder.
    $hlist = Join-Path $hns 'runs/export-csv/punch-list.md'
    [IO.File]::AppendAllText($hlist, "- [ ] **2. Import CSV.** <!-- id: cd34 -->`n  - Do Import CSV.`n", $utf8)
    $hrows = Get-NSItemRows $hlist 'open'
    $one = @($hrows | Where-Object { $_.Id -ceq 'ab12' })[0].Label
    $two = @($hrows | Where-Object { $_.Id -ceq 'cd34' })[0].Label
    $hreceipts = Get-RunValue 'export-csv' { Get-NSReceiptsDir $hp }
    $null = New-Item -ItemType Directory -Path $hreceipts -Force
    $twoReceipt = Join-Path $hreceipts ((Get-RunValue 'export-csv' { Get-NSReceiptBase $hp $two 'cd34' }) + '.md')
    $oneReceipt = Join-Path $hreceipts ((Get-RunValue $h { Get-NSReceiptBase $hp $one 'ab12' }) + '.md')
    [IO.File]::WriteAllText($twoReceipt, "# two`n", $utf8)
    [IO.File]::SetLastWriteTimeUtc($twoReceipt, [DateTime]::UtcNow.AddHours(-1))
    [IO.File]::WriteAllText($oneReceipt, "# one`n", $utf8)
    Expect-True ((Get-RunValue $h { Get-NSActiveItem $hp }) -ceq $one) 'the helper works the item its record names'
    $helperLease = Join-Path $helperHome 'run/.shift-lease'
    $savedLease = $(if (Test-Path -LiteralPath $helperLease) { [IO.File]::ReadAllText($helperLease) } else { $null })
    [IO.File]::WriteAllText($helperLease, "`nclaude`n1`nnonce1`n$PID`n`n", $utf8)
    Expect-True ((Get-RunValue 'export-csv' { Get-NSActiveItem $hp }) -ceq $two) "the coordinator keeps its own item while the helper's worker runs"
    if ($null -eq $savedLease) { Remove-Item -LiteralPath $helperLease -Force } else { [IO.File]::WriteAllText($helperLease, $savedLease, $utf8) }
    if ($null -ne (Get-Command powershell.exe -ErrorAction SilentlyContinue)) {
        $null = Stop-NSHelper $hns $h 'test over'
    }
    Expect-True ((Get-RunValue 'export-csv' { Get-NSActiveItem $hp }) -ceq $one) "once the helper's worker is gone, the item is the coordinator's"
    # A background worker's command appends its output to the run's log and its exit code and end
    # time to the run's worker-result record. Use the launcher argument line with the test shell.
    $wOut = Join-Path $root 'worker-output.log'
    $wResult = Join-Path $root 'worker-result'
    [IO.File]::WriteAllText($wResult, "host=claude`n", $utf8)
    $workerLine = Get-NSAgentArgumentLine $exitingWorker (New-Object Collections.Generic.List[string]) -OutputPath $wOut -ResultPath $wResult
    $exited = Start-Process -FilePath $hostExe -ArgumentList $workerLine -NoNewWindow -Wait -PassThru
    Expect-True ($exited.ExitCode -eq 3) "the worker's exit code passes through: $($exited.ExitCode)"
    Expect-True ([IO.File]::ReadAllText($wOut).Contains('worked a bit')) "the worker's output is in its log"
    $wLines = [IO.File]::ReadAllLines($wResult)
    Expect-True ($wLines -ccontains 'host=claude' -and $wLines -ccontains 'exit=3' -and @($wLines | Where-Object { $_.StartsWith('ended=') }).Count -eq 1) "the worker's exit is recorded: $($wLines -join ' | ')"
    $launchedAt = [array]::FindIndex($wLines, [Predicate[string]] { param($l) $l.StartsWith('launched=') })
    Expect-True ($launchedAt -ge 0 -and $launchedAt -lt [array]::IndexOf($wLines, 'exit=3')) "the worker's launch is recorded before its exit: $($wLines -join ' | ')"
    # A start check counts its window from the recorded launch, however long the wrapper took to get there.
    $slowExit = Join-Path $root 'slow-exit-result'
    $slowLong = Join-Path $root 'slow-long-result'
    [IO.File]::WriteAllText($slowExit, "host=claude`n", $utf8)
    [IO.File]::WriteAllText($slowLong, "host=claude`n", $utf8)
    $late = { param($result, $after) "Start-Sleep -Seconds 4; Add-Content -LiteralPath '$result' -Value 'launched=now'; $after" }
    $quitter = Start-Process -FilePath $hostExe -ArgumentList @('-NoProfile', '-Command', (& $late $slowExit "Add-Content -LiteralPath '$slowExit' -Value 'exit=1'; exit 1")) -PassThru
    Expect-True (-not (Test-NSWorkerSettled $slowExit $quitter.Id 3)) 'a worker that exits at once after a slow launch is caught'
    $stayer = Start-Process -FilePath $hostExe -ArgumentList @('-NoProfile', '-Command', (& $late $slowLong 'Start-Sleep -Seconds 30')) -PassThru
    try { Expect-True (Test-NSWorkerSettled $slowLong $stayer.Id 2) 'a worker still running after a slow launch is settled' }
    finally { if (-not $stayer.HasExited) { Stop-Process -Id $stayer.Id -Force } }
    $claudeWorker = Get-NSBackgroundWorkerCommand -Workspace $hp -HostName claude -Scope 'host-default' -Prompt 'p'
    Expect-True ($claudeWorker.Session -match '^[0-9a-f-]{36}$' -and ($claudeWorker.Arguments -join ' ').Contains("--session-id $($claudeWorker.Session)")) 'a Claude worker gets a session named in advance'
    # The helper's first stop closes only its own run.
    [IO.File]::WriteAllText((Join-Path $helperHome 'run/.shift-armed'), '', $utf8)
    $closed = Get-RunValue $h { Invoke-NSShiftEnd -Workspace $hp -Summary 'helper stopped' }
    Expect-True ($closed) 'the helper clocks out'
    Expect-True ((Test-Path -LiteralPath (Join-Path $helperHome 'run/.ended')) -and -not (Test-Path -LiteralPath (Join-Path $helperHome 'run/.shift-armed'))) 'the helper run is ended'
    $helperRows = @(Get-ChildItem -LiteralPath (Join-Path $hns 'runs/export-csv/run/item-sessions') -Filter '*.tsv' -ErrorAction SilentlyContinue |
        ForEach-Object { [IO.File]::ReadAllLines($_.FullName) } | Where-Object { $_.Contains(' switched-away ') -and $_.EndsWith(" run=$h") })
    Expect-True ($helperRows.Count -eq 1) "the helper's clock-out books its session on its item: $($helperRows -join ' | ')"
    Expect-True ((Test-Path -LiteralPath (Join-Path $hns 'runs/export-csv/run/.shift-armed')) -and -not (Test-Path -LiteralPath (Join-Path $hns 'runs/export-csv/run/.ended'))) "the parent's shift goes on"
    Expect-True ([IO.File]::ReadAllText((Join-Path $hns 'runs/export-csv/run/shift-policy.json')) -ceq $parentPolicy) "the parent's policy is untouched"

    # A helper can run on another host: its record names that host before the worker starts, and
    # the launch (powershell.exe, on Windows) runs that host's CLI.
    $hh = New-HelperParent (Join-Path $root 'helper host')
    $hhns = Join-Path $hh '.nightshift'
    New-TestWorker $stubDir 'codex'
    $hostStarted = Invoke-StartHelper $hh 'ab12' 'codex'
    $hhelper = 'export-csv-helper-ab12'
    Expect-True ((Get-NSWorkerResultField $hhns $hhelper 'host') -ceq 'codex') "a codex helper's record names codex: $($hostStarted.Text)"
    if ($null -ne (Get-Command powershell.exe -ErrorAction SilentlyContinue)) {
        Expect-True ($hostStarted.ExitCode -eq 0) "codex helper launch: $($hostStarted.Text)"
        $null = Stop-NSHelper $hhns $hhelper 'test over'

        $quickHelper = New-HelperParent (Join-Path $root 'quick helper exit')
        $env:NIGHTSHIFT_WATCH_AGENT = 'cmd /c exit 1'
        try { $refusedHelper = Invoke-StartHelper $quickHelper 'ab12' }
        finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
        $quickRuns = Join-Path $quickHelper '.nightshift/runs'
        Expect-True ($refusedHelper.ExitCode -eq 1 -and $refusedHelper.Text.Contains('refuse worker')) "a worker that cannot start is refused: $($refusedHelper.Text)"
        Expect-True ($refusedHelper.Text.Contains('retry: ns start-helper --item ab12 --host claude --')) "the refusal says how to retry: $($refusedHelper.Text)"
        Expect-True ((-not (Test-Path -LiteralPath (Join-Path $quickRuns 'export-csv-helper-ab12'))) -and (-not (Test-Path -LiteralPath (Join-Path $quickRuns 'export-csv/helpers/helper-ab12')))) 'a worker that exits at once is cleared'
        $quickRepo = Join-Path $quickHelper 'repo'
        $quickParent = Get-RunValue 'export-csv' { Resolve-NSWorkTarget $quickHelper }
        $quickBranch = (& git -C $quickParent symbolic-ref --short HEAD) + '-helper-ab12'
        & git -C $quickRepo show-ref --verify --quiet "refs/heads/$quickBranch" | Out-Null
        Expect-True ($LASTEXITCODE -ne 0) "the empty helper branch is removed: $quickBranch"
        $quickTrees = @(& git -C $quickRepo worktree list --porcelain | Where-Object { $_ -like 'worktree *' })
        Expect-True ($quickTrees.Count -eq 2) "the helper worktree is removed: $($quickTrees -join ' | ')"
        Expect-True (Test-Path -LiteralPath (Join-Path $quickRuns 'export-csv/run/.shift-armed')) 'the parent stays armed'

        # A CLI that exits without an option is passed that option on the retry, and a launch with
        # none does not add it. A commit made before the exit keeps the branch.
        $trustLog = Join-Path $root 'trust-calls.txt'
        $trustCmd = Join-Path $stubDir 'trust-agent.cmd'
        [IO.File]::WriteAllText($trustCmd, "@echo off`r`n>>`"$trustLog`" echo ---`r`n>>`"$trustLog`" echo %*`r`necho %* | findstr /C:`"--trust`" >nul`r`nif errorlevel 1 exit /b 1`r`npowershell.exe -NoProfile -NonInteractive -Command `"Start-Sleep -Seconds 30`"`r`n", $utf8)
        $optionHelper = New-HelperParent (Join-Path $root 'helper option')
        $env:NIGHTSHIFT_WATCH_AGENT = 'trust-agent.cmd'
        $env:NIGHTSHIFT_WORKER_SETTLE_SECONDS = '2'
        try { $optionRefused = Invoke-StartHelper $optionHelper 'ab12' }
        finally { $env:NIGHTSHIFT_WATCH_AGENT = $null; $env:NIGHTSHIFT_WORKER_SETTLE_SECONDS = $null }
        Expect-True ($optionRefused.ExitCode -eq 1) "option refused: $($optionRefused.Text)"
        Expect-True ((-not (Test-Path -LiteralPath (Join-Path $optionHelper '.nightshift/runs/export-csv-helper-ab12'))) -and (-not (Test-Path -LiteralPath (Join-Path $optionHelper '.nightshift/runs/export-csv/helpers/helper-ab12')))) 'the refused option launch is cleared'
        Expect-True ((Test-Path -LiteralPath $trustLog) -and -not ([IO.File]::ReadAllText($trustLog).Contains('--trust'))) "nothing is added when nothing is given: $([IO.File]::ReadAllText($trustLog))"
        $env:NIGHTSHIFT_WATCH_AGENT = 'trust-agent.cmd'
        $env:NIGHTSHIFT_WORKER_SETTLE_SECONDS = '2'
        try { $optionStarted = Invoke-StartHelper $optionHelper 'ab12' -CliArgs @('--trust') }
        finally { $env:NIGHTSHIFT_WATCH_AGENT = $null; $env:NIGHTSHIFT_WORKER_SETTLE_SECONDS = $null }
        Expect-True ($optionStarted.ExitCode -eq 0 -and [IO.File]::ReadAllText($trustLog).Contains('--trust')) "the option is passed and the retry starts: $($optionStarted.Text)"
        $null = Stop-NSHelper (Join-Path $optionHelper '.nightshift') 'export-csv-helper-ab12' 'test over'

        $commitCmd = Join-Path $stubDir 'commit-exit.cmd'
        [IO.File]::WriteAllText($commitCmd, "@echo off`r`necho own> own.txt`r`ngit add own.txt`r`ngit -c user.name=t -c user.email=t@example.com commit -q -m `"feat: own`"`r`nexit /b 1`r`n", $utf8)
        $committed = New-HelperParent (Join-Path $root 'helper committed')
        $env:NIGHTSHIFT_WATCH_AGENT = 'commit-exit.cmd'
        try { $committedRefused = Invoke-StartHelper $committed 'ab12' }
        finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
        $committedParent = Get-RunValue 'export-csv' { Resolve-NSWorkTarget $committed }
        $committedBranch = (& git -C $committedParent symbolic-ref --short HEAD) + '-helper-ab12'
        & git -C (Join-Path $committed 'repo') show-ref --verify --quiet "refs/heads/$committedBranch" | Out-Null
        Expect-True ($LASTEXITCODE -eq 0 -and $committedRefused.Text.Contains('has a commit of its own and was kept')) "a commit keeps the branch: $($committedRefused.Text)"
        Expect-True ((-not (Test-Path -LiteralPath (Join-Path $committed '.nightshift/runs/export-csv-helper-ab12'))) -and (-not (Test-Path -LiteralPath (Join-Path $committed '.nightshift/runs/export-csv/helpers/helper-ab12')))) 'the committed helper run is still cleared'
    }

    $retry = New-HelperParent (Join-Path $root 'helper missing executable')
    $retryNs = Join-Path $retry '.nightshift'
    $retryRun = Join-Path $retryNs 'runs/export-csv-helper-ab12'
    $retryRepo = Join-Path $retry 'repo'
    $before = @(& git -C $retryRepo worktree list --porcelain | Where-Object { $_ -like 'worktree *' }).Count
    $claim = Get-RunValue 'export-csv' { Enter-NSMutex $retryNs 'start-helper:export-csv-helper-ab12' }
    Expect-True ($null -ne $claim) 'the test holds the helper claim mutex'
    try { $busy = Invoke-StartHelper $retry 'ab12' } finally { Exit-NSMutex $claim }
    Expect-True ($busy.ExitCode -eq 1 -and $busy.Text.Contains('could not claim its run folder')) "competing claim: $($busy.Text)"
    Expect-True ((-not (Test-Path -LiteralPath $retryRun)) -and (-not (Test-Path -LiteralPath (Join-Path $retryNs 'runs/export-csv/helpers/helper-ab12')))) 'a competing claim leaves the run untouched'
    $env:NIGHTSHIFT_WATCH_AGENT = 'nightshift-test-missing-executable'
    try { $missing = Invoke-StartHelper $retry 'ab12' } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
    Expect-True ($missing.ExitCode -eq 1 -and $missing.Text.Contains('is not installed or not on PATH')) "missing executable: $($missing.Text)"
    Expect-True ((-not (Test-Path -LiteralPath $retryRun)) -and (-not (Test-Path -LiteralPath (Join-Path $retryNs 'runs/export-csv/helpers/helper-ab12')))) 'a missing executable leaves no helper record'
    Expect-True (@(& git -C $retryRepo worktree list --porcelain | Where-Object { $_ -like 'worktree *' }).Count -eq $before) 'a missing executable leaves no worktree'
    $env:NIGHTSHIFT_WATCH_AGENT = $blockingWorker
    try { $retryResult = Invoke-StartHelper $retry 'ab12' } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
    Expect-True ($retryResult.Text.Contains('ok worktree') -and -not $retryResult.Text.Contains('already exists')) "retry prepares a worktree: $($retryResult.Text)"
    if ($null -ne (Get-Command powershell.exe -ErrorAction SilentlyContinue)) { $null = Stop-NSHelper $retryNs 'export-csv-helper-ab12' 'test over' }

    # A reviewer starts on the parent's commit in a worktree of its own, with role=review in its record.
    $rv = New-HelperParent (Join-Path $root 'helper review')
    $rvns = Join-Path $rv '.nightshift'
    $env:NIGHTSHIFT_WATCH_AGENT = $blockingWorker
    try { $reviewStarted = Invoke-StartHelper $rv 'ab12' -Review } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
    $reviewer = 'export-csv-review-ab12'
    Expect-True ($reviewStarted.Text.Contains("ok helper $reviewer")) "reviewer start: $($reviewStarted.Text)"
    $reviewHome = Join-Path $rvns 'runs/export-csv/helpers/review-ab12'
    Expect-True ((Test-Path -LiteralPath $reviewHome -PathType Container) -and -not (Test-Path -LiteralPath (Join-Path $rvns "runs/$reviewer"))) 'the reviewer lives inside its shift and nowhere else'
    Expect-True ((Get-NSLayoutHelperField $rvns $reviewer 'role') -ceq 'review' -and (Get-NSLayoutHelperField $rvns $reviewer 'item') -ceq 'ab12') 'the reviewer record names its role and item'
    $rvParent = Get-RunValue 'export-csv' { Resolve-NSWorkTarget $rv }
    $rvTree = Get-RunValue $reviewer { Resolve-NSWorkTarget $rv }
    Expect-True ($rvTree -cne $rvParent -and (& git -C $rvTree rev-parse HEAD) -ceq (& git -C $rvParent rev-parse HEAD)) "the reviewer reads the parent's commit in its own worktree"
    Expect-True ((& git -C $rvTree symbolic-ref --short HEAD) -ceq ((& git -C $rvParent symbolic-ref --short HEAD) + '-review-ab12')) 'the reviewer branch is named for its role and item'
    if ($null -ne (Get-Command powershell.exe -ErrorAction SilentlyContinue)) { $null = Stop-NSHelper $rvns $reviewer 'test over' }

    # A parent with a stop-work order starts no helper.
    $hs = New-HelperParent (Join-Path $root 'helper refused')
    [IO.File]::WriteAllText((Join-Path $hs '.nightshift/runs/export-csv/STOP'), "stopped by owner`n", $utf8)
    $refused = Invoke-StartHelper $hs 'ab12'
    Expect-True ($refused.ExitCode -eq 1 -and $refused.Text.Contains('refuse stop ')) "stopped parent: $($refused.Text)"
    Expect-True ((-not (Test-Path -LiteralPath (Join-Path $hs '.nightshift/runs/export-csv-helper-ab12'))) -and (-not (Test-Path -LiteralPath (Join-Path $hs '.nightshift/runs/export-csv/helpers/helper-ab12')))) 'a stopped parent leaves no helper run'

    # A stop-work order written while a helper launches leaves no helper running: the helper's
    # worktree preparation writes it. The launch needs powershell.exe, so this runs on Windows.
    if ($null -ne (Get-Command powershell.exe -ErrorAction SilentlyContinue)) {
        $hr = New-HelperParent (Join-Path $root 'helper raced')
        $hrNs = Join-Path $hr '.nightshift'
        $parentStop = Join-Path $hrNs 'runs/export-csv/STOP'
        $policyFile = Join-Path $hrNs 'runs/export-csv/run/shift-policy.json'
        $policy = [IO.File]::ReadAllText($policyFile) | ConvertFrom-Json
        $policy.shift.prepare = "Set-Content -LiteralPath '$parentStop' -Value 'stopped by owner'"
        [IO.File]::WriteAllText($policyFile, ($policy | ConvertTo-Json -Depth 10), $utf8)
        $env:NIGHTSHIFT_WATCH_AGENT = $blockingWorker
        try { $raced = Invoke-StartHelper $hr 'ab12' } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
        Expect-True ($raced.ExitCode -eq 1 -and $raced.Text.Contains('was starting, so it was stopped')) "raced helper: $($raced.Text)"
        Expect-True (Test-Path -LiteralPath (Join-Path $hrNs 'runs/export-csv/helpers/helper-ab12/STOP')) 'the raced helper has its own stop-work order'
        $lease = Get-RunValue 'export-csv-helper-ab12' { Read-NSLease $hrNs }
        Start-Sleep -Seconds 1
        Expect-True ($null -ne $lease -and $null -eq (Get-Process -Id ([int]$lease.ProcessId) -ErrorAction SilentlyContinue)) 'the raced helper worker is gone'
    }

    # A helper whose stand-in CLI exits 0, with no stop event, is ended. One that exits 1 is not.
    function Invoke-HelperClose {
        param([string]$Name, [int]$Code)
        $site = Join-Path $root $Name
        $hns = Join-Path $site '.nightshift'
        $run = Join-Path $hns 'runs/a/helpers/helper-ab12/run'
        $null = New-Item -ItemType Directory -Path $run -Force
        $null = New-Item -ItemType Directory -Path (Join-Path $hns 'runs/a/run') -Force
        [IO.File]::WriteAllText((Join-Path $hns 'state-version'), "3`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $run 'helper'), "parent=a`nitem=ab12`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $run '.shift-armed'), '', $utf8)
        [IO.File]::WriteAllText((Join-Path $hns 'runs/a/run/.shift-armed'), '', $utf8)
        $result = Join-Path $run 'worker-result'
        [IO.File]::WriteAllText($result, "host=claude`n", $utf8)
        $cliArgs = New-Object Collections.Generic.List[string]
        [void]$cliArgs.Add('-NoProfile')
        [void]$cliArgs.Add('-NonInteractive')
        [void]$cliArgs.Add('-Command')
        [void]$cliArgs.Add("exit $Code")
        $line = Get-NSAgentArgumentLine $hostExe $cliArgs -ResultPath $result -NightshiftDir $hns
        $savedHelperRun = $env:NIGHTSHIFT_RUN
        $env:NIGHTSHIFT_RUN = 'a-helper-ab12'
        try {
            $proc = Start-Process -FilePath $hostExe -ArgumentList $line -Wait -PassThru -NoNewWindow
        }
        finally {
            if ($null -eq $savedHelperRun) { Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue }
            else { $env:NIGHTSHIFT_RUN = $savedHelperRun }
        }
        return [pscustomobject]@{ Run = $run; Result = $result; ExitCode = $proc.ExitCode; ParentArmed = (Join-Path $hns 'runs/a/run/.shift-armed') }
    }
    $closed = Invoke-HelperClose 'helper exit 0' 0
    Expect-True ($closed.ExitCode -eq 0) "the stand-in that exits 0 passes that code through: $($closed.ExitCode)"
    Expect-True ((Test-Path -LiteralPath (Join-Path $closed.Run '.ended') -PathType Leaf) -and -not (Test-NSReparsePoint (Join-Path $closed.Run '.ended'))) 'a helper whose stand-in exits 0 is ended'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $closed.Run '.shift-armed'))) 'a helper whose stand-in exits 0 drops its armed marker'
    Expect-True (Test-Path -LiteralPath $closed.ParentArmed) 'the parent shift stays armed'
    $left = Invoke-HelperClose 'helper exit 1' 1
    Expect-True ($left.ExitCode -eq 1) "the stand-in that exits 1 passes that code through: $($left.ExitCode)"
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $left.Run '.ended'))) 'a helper whose stand-in exits 1 is not ended'
    Expect-True (Test-Path -LiteralPath (Join-Path $left.Run '.shift-armed')) 'a helper whose stand-in exits 1 stays armed'
    Expect-True ([IO.File]::ReadAllText($left.Result).Contains('exit=1')) 'the failed stand-in exit is recorded'

    # A helper worktree already on its branch is reused, and the second run says so. A path that
    # is not that branch is still refused. A branch with no worktree is kept and checked out.
    $again = New-HelperParent (Join-Path $root 'helper worktree again')
    $null = New-HelperRecord $again
    $againParent = Get-RunValue 'export-csv' { Get-NSShiftWorktreeField $again 'path' }
    $againBranch = (& git -C $againParent symbolic-ref --short HEAD) + '-helper-ab12'
    $againTree = $againParent + '-ab12'
    & git -C $againParent worktree add -q -b $againBranch $againTree HEAD
    $againFirst = Invoke-HelperPhase $again
    Expect-True ($againFirst.ExitCode -eq 0 -and $againFirst.Text.Contains('already done') -and $againFirst.Text.Contains($againTree)) "a helper worktree already on its branch is kept: $($againFirst.Text)"
    $againCount = @(& git -C (Join-Path $again 'repo') worktree list).Count
    $againSecond = Invoke-HelperPhase $again
    Expect-True ($againSecond.ExitCode -eq 0 -and $againSecond.Text.Contains('already done')) "the second worktree phase says it was already done: $($againSecond.Text)"
    Expect-True (@(& git -C (Join-Path $again 'repo') worktree list).Count -eq $againCount) 'the second phase adds no worktree'
    Expect-True ((& git -C $againTree symbolic-ref --short HEAD) -ceq $againBranch) 'the helper checkout stays on its branch'

    $branchOnly = New-HelperParent (Join-Path $root 'helper branch again')
    $null = New-HelperRecord $branchOnly
    $branchParent = Get-RunValue 'export-csv' { Get-NSShiftWorktreeField $branchOnly 'path' }
    $branchName = (& git -C $branchParent symbolic-ref --short HEAD) + '-helper-ab12'
    & git -C $branchParent branch $branchName HEAD
    $branchFirst = Invoke-HelperPhase $branchOnly
    Expect-True ($branchFirst.ExitCode -eq 0 -and $branchFirst.Text.Contains('already done')) "an existing helper branch is kept: $($branchFirst.Text)"
    & git -C (Join-Path $branchOnly 'repo') show-ref --verify --quiet "refs/heads/$branchName"
    Expect-True ($LASTEXITCODE -eq 0) "the helper branch is still there: $branchName"
    $branchSecond = Invoke-HelperPhase $branchOnly
    Expect-True ($branchSecond.ExitCode -eq 0 -and $branchSecond.Text.Contains('already done')) "the second phase on that branch says it was already done: $($branchSecond.Text)"

    $wrong = New-HelperParent (Join-Path $root 'helper wrong path')
    $null = New-HelperRecord $wrong
    $wrongParent = Get-RunValue 'export-csv' { Get-NSShiftWorktreeField $wrong 'path' }
    $null = New-Item -ItemType Directory -Path ($wrongParent + '-ab12') -Force
    $wrongPhase = Invoke-HelperPhase $wrong
    Expect-True ($wrongPhase.ExitCode -eq 1 -and $wrongPhase.Text.Contains('refuse worktree')) "a path that is not the helper branch is refused: $($wrongPhase.Text)"

    # An ended helper that left no work is cleared and the start says so. One that is still
    # running is refused. One that left uncommitted files, and one that left a commit, each
    # resumes in the same worktree and keeps them. The launch needs powershell.exe.
    $spent = New-HelperParent (Join-Path $root 'helper spent')
    $spentRun = Join-Path $spent '.nightshift/runs/export-csv/helpers/helper-ab12/run'
    $null = New-Item -ItemType Directory -Path $spentRun -Force
    [IO.File]::WriteAllText((Join-Path $spentRun 'helper'), "parent=export-csv`nitem=ab12`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $spentRun '.ended'), '', $utf8)
    $env:NIGHTSHIFT_WATCH_AGENT = $blockingWorker
    try { $spentStart = Invoke-StartHelper $spent 'ab12' } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
    Expect-True ($spentStart.Text.Contains('already done')) "an ended helper with no work is cleared: $($spentStart.Text)"
    if ($spentStart.ExitCode -eq 0) {
        $env:NIGHTSHIFT_WATCH_AGENT = $blockingWorker
        try { $spentLive = Invoke-StartHelper $spent 'ab12' } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
        Expect-True ($spentLive.ExitCode -eq 1 -and $spentLive.Text.Contains('already exists') -and $spentLive.Text -notmatch 'remov') "a helper that is still running is refused: $($spentLive.Text)"
        $null = Stop-NSHelper (Join-Path $spent '.nightshift') 'export-csv-helper-ab12' 'test over'
        [IO.File]::WriteAllText((Join-Path $spentRun '.ended'), '', $utf8)
        if (Test-Path -LiteralPath (Join-Path $spentRun '.shift-armed')) { Remove-Item -LiteralPath (Join-Path $spentRun '.shift-armed') -Force }
        $env:NIGHTSHIFT_WATCH_AGENT = $blockingWorker
        try { $spentAgain = Invoke-StartHelper $spent 'ab12' } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
        Expect-True ($spentAgain.ExitCode -eq 0 -and $spentAgain.Text.Contains('already done')) "starting that helper again says it was already done: $($spentAgain.Text)"
        $spentTree = Get-RunValue 'export-csv-helper-ab12' { Resolve-NSWorkTarget $spent }
        $spentBranch = (& git -C $spentTree symbolic-ref --short HEAD).Trim()
        [IO.File]::WriteAllText((Join-Path $spentTree 'dirty.txt'), "dirty`n", $utf8)
        $null = Stop-NSHelper (Join-Path $spent '.nightshift') 'export-csv-helper-ab12' 'test over'
        [IO.File]::WriteAllText((Join-Path $spentRun '.ended'), '', $utf8)
        if (Test-Path -LiteralPath (Join-Path $spentRun '.shift-armed')) { Remove-Item -LiteralPath (Join-Path $spentRun '.shift-armed') -Force }
        $promptLog = Join-Path $root 'resume-prompt.txt'
        if (Test-NSWindows) {
            [IO.File]::WriteAllText((Join-Path $stubDir 'resume-agent.cmd'), "@echo off`r`n>>`"$promptLog`" echo %*`r`npowershell.exe -NoProfile -NonInteractive -Command `"Start-Sleep -Seconds 30`"`r`n", $utf8)
            $resumeWorker = 'resume-agent.cmd'
        }
        else {
            $resumeBody = "#!/bin/sh`nprintf '%s\n' `"`$*`" >> '$promptLog'`nsleep 30`n"
            [IO.File]::WriteAllText((Join-Path $stubDir 'resume-agent'), $resumeBody, $utf8)
            & chmod +x (Join-Path $stubDir 'resume-agent')
            $resumeWorker = 'resume-agent'
        }
        $env:NIGHTSHIFT_WATCH_AGENT = $resumeWorker
        try { $spentDirty = Invoke-StartHelper $spent 'ab12' } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
        $dirtyStatus = Invoke-NSGitCommand $spentTree @('status', '--porcelain')
        Expect-True ($spentDirty.ExitCode -eq 0 -and $spentDirty.Text.Contains('resumed export-csv-helper-ab12 in its worktree') -and $spentDirty.Text -notmatch 'remov') "an ended helper with uncommitted files resumes: $($spentDirty.Text)"
        Expect-True ((Get-RunValue 'export-csv-helper-ab12' { Resolve-NSWorkTarget $spent }) -ceq $spentTree) 'the resumed helper keeps its worktree'
        Expect-True ((& git -C $spentTree symbolic-ref --short HEAD).Trim() -ceq $spentBranch) 'the resumed helper keeps its branch'
        Expect-True (([IO.File]::ReadAllText((Join-Path $spentTree 'dirty.txt'))).Trim() -ceq 'dirty') 'the uncommitted file is kept'
        Expect-True ($dirtyStatus.Text.Contains('dirty.txt')) "the uncommitted file is still uncommitted: $($dirtyStatus.Text)"
        Expect-True ((Test-Path -LiteralPath $promptLog) -and ([IO.File]::ReadAllText($promptLog).Contains('Continue from the work already in this worktree'))) "the resumed worker is told to continue: $(if (Test-Path -LiteralPath $promptLog) { [IO.File]::ReadAllText($promptLog) })"
        $null = Stop-NSHelper (Join-Path $spent '.nightshift') 'export-csv-helper-ab12' 'test over'
        $null = Invoke-NSGitCommand $spentTree @('add', 'dirty.txt')
        $committed = Invoke-NSGitCommand $spentTree @('-c', 'user.name=t', '-c', 'user.email=t@example.com', 'commit', '-q', '-m', 'feat: left')
        Expect-True ($committed.ExitCode -eq 0) "the helper's own commit is written: $($committed.Text)"
        $leftHead = (& git -C $spentTree rev-parse HEAD).Trim()
        [IO.File]::WriteAllText((Join-Path $spentRun '.ended'), '', $utf8)
        if (Test-Path -LiteralPath (Join-Path $spentRun '.shift-armed')) { Remove-Item -LiteralPath (Join-Path $spentRun '.shift-armed') -Force }
        [IO.File]::WriteAllText($promptLog, '', $utf8)
        $env:NIGHTSHIFT_WATCH_AGENT = $resumeWorker
        try { $spentLeft = Invoke-StartHelper $spent 'ab12' } finally { $env:NIGHTSHIFT_WATCH_AGENT = $null }
        Expect-True ($spentLeft.ExitCode -eq 0 -and $spentLeft.Text.Contains('resumed export-csv-helper-ab12 in its worktree') -and $spentLeft.Text -notmatch 'remov') "an ended helper with a commit resumes: $($spentLeft.Text)"
        Expect-True ((& git -C $spentTree rev-parse HEAD).Trim() -ceq $leftHead) 'the resumed helper keeps its commit'
        Expect-True ((Get-RunValue 'export-csv-helper-ab12' { Resolve-NSWorkTarget $spent }) -ceq $spentTree) 'the committed helper keeps its worktree'
        Expect-True ((Test-Path -LiteralPath $promptLog) -and ([IO.File]::ReadAllText($promptLog).Contains('Continue from the work already in this worktree'))) 'the committed resume tells the worker to continue'
        $null = Stop-NSHelper (Join-Path $spent '.nightshift') 'export-csv-helper-ab12' 'test over'
    }
}
finally {
    $env:PATH = $savedPath
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "shift-worktree-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'shift-worktree-logic passed'
exit 0
