# Portable PowerShell coverage for schedule records. Run with: pwsh -File tests/windows/schedule-records-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$helper = Join-Path $repository 'plugins/nightshift/runtime/windows/schedule.ps1'
$hostExecutable = (Get-Process -Id $PID).Path
$failures = New-Object System.Collections.Generic.List[string]

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Invoke-Schedule {
    param(
        [Parameter(Mandatory = $true)][string[]]$Arguments,
        [Parameter(Mandatory = $true)][string]$AppData
    )
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $hostExecutable
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($token in @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $helper)) {
        $start.ArgumentList.Add($token)
    }
    foreach ($token in $Arguments) { $start.ArgumentList.Add($token) }
    $start.Environment['APPDATA'] = $AppData
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $start
    $null = $process.Start()
    $stdout = $process.StandardOutput.ReadToEnd()
    $stderr = $process.StandardError.ReadToEnd()
    $process.WaitForExit()
    return [pscustomobject]@{
        ExitCode = $process.ExitCode
        Stdout = $stdout
        Stderr = $stderr
        Text = ($stdout + "`n" + $stderr)
    }
}

function New-Project {
    param([Parameter(Mandatory = $true)][string]$Root)
    $project = Join-Path $Root 'proj'
    $ns = Join-Path $project '.nightshift'
    $null = New-Item -ItemType Directory -Path $ns -Force
    [IO.File]::WriteAllText((Join-Path $ns 'punch-list.md'), "## Items`n- [ ] **1. real work.**`n")
    [IO.File]::WriteAllText((Join-Path $ns 'work-mode'), "artifact`n")
    return $project
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-schedule-records-' + [guid]::NewGuid().ToString('N'))
$appdata = Join-Path $root 'appdata'
$null = New-Item -ItemType Directory -Path $appdata -Force
$project = New-Project $root

try {
    $added = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Id', 'abcd', '-Name', 'Morning quality', '-Cadence', 'daily',
        '-Time', '04:05', '-Prompt', 'Review open pull requests', '-Skill', 'review',
        '-HostName', 'cursor', '-Model', 'grok', '-Effort', 'high'
    )
    Expect-True ($added.ExitCode -eq 0) "add project exits 0 ($($added.ExitCode) $($added.Text))"
    Expect-True ($added.Stdout -match '(?m)^added schedule abcd$') 'add names the schedule'
    Expect-True ($added.Stdout -match '(?m)^when: daily at 04:05$') 'add prints the daily when'
    Expect-True ($added.Stdout -match '(?m)^prompt: Review open pull requests$') 'add prints the prompt'
    Expect-True ($added.Stdout -match '(?m)^overlap: skip$') 'overlap defaults to skip'
    Expect-True ($added.Stdout -match '(?m)^missed: run$') 'missed defaults to run'
    Expect-True ($added.Stdout -match '(?m)^runs: none$') 'a new schedule has no runs'
    $projectFile = Join-Path (Join-Path (Join-Path $project '.nightshift') 'schedules') 'morning-quality-abcd.md'
    Expect-True (Test-Path -LiteralPath $projectFile -PathType Leaf) 'project schedule file is written'
    $projectText = if (Test-Path -LiteralPath $projectFile) { [IO.File]::ReadAllText($projectFile) } else { '' }
    Expect-True ($projectText -match '(?m)^cadence: daily$') 'file stores cadence'
    Expect-True ($projectText -match '(?m)^time: 04:05$') 'file stores time'
    Expect-True ($projectText -notmatch "`r") 'project record uses LF only'
    $shown = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'show', 'abcd')
    Expect-True ($shown.ExitCode -eq 0 -and $shown.Stdout -match '(?m)^schedule abcd$') 'show reads the project schedule'

    $person = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Scope', 'person', '-Id', 'k2ab', '-Name', 'Standup',
        '-Cadence', 'weekly', '-Weekdays', 'fri,mon', '-Time', '09:00', '-Plan', 'Quality week',
        '-Projects', "$project,/other", '-Missed', 'skip'
    )
    Expect-True ($person.ExitCode -eq 0) "add person exits 0 ($($person.Text))"
    Expect-True ($person.Stdout -match '(?m)^scope: person$') 'person scope is stored'
    Expect-True ($person.Stdout -match '(?m)^weekdays: mon,fri$') 'weekdays are normalized'
    Expect-True ($person.Stdout -match '(?m)^when: weekly on mon,fri at 09:00$') 'weekly when text'
    Expect-True ($person.Stdout -match '(?m)^plan: Quality week$') 'plan is stored'
    $personFile = Join-Path (Join-Path (Join-Path $appdata 'nightshift') 'schedules') 'standup-k2ab.md'
    Expect-True (Test-Path -LiteralPath $personFile -PathType Leaf) 'person schedule is in the per-user folder'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path (Join-Path (Join-Path $project '.nightshift') 'schedules') 'standup-k2ab.md'))) 'person schedule is not in the project'

    $listed = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'list')
    Expect-True ($listed.ExitCode -eq 0) 'list exits 0'
    Expect-True ($listed.Stdout -match '(?m)^project\tabcd\tMorning quality\tactive\tdaily at 04:05$') 'list shows the project row'
    Expect-True ($listed.Stdout -match '(?m)^person\tk2ab\tStandup\tactive\tweekly on mon,fri at 09:00$') 'list shows the person row'
    $projectOnly = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'list', '-Scope', 'project')
    Expect-True ($projectOnly.Stdout -match '(?m)^project\tabcd\t') 'scoped list keeps the project'
    Expect-True ($projectOnly.Stdout -notmatch '(?m)^person\t') 'scoped list omits the person'

    $changed = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'change', 'abcd', '-Time', '05:15', '-Name', 'Morning review', '-Overlap', 'queue'
    )
    Expect-True ($changed.ExitCode -eq 0 -and $changed.Stdout -match '(?m)^updated schedule abcd$') 'change updates the schedule'
    Expect-True ($changed.Stdout -match '(?m)^when: daily at 05:15$') 'change prints the new time'
    Expect-True (Test-Path -LiteralPath (Join-Path (Join-Path (Join-Path $project '.nightshift') 'schedules') 'morning-review-abcd.md')) 'rename follows the name'
    $paused = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'pause', 'abcd', '-Until', '2026-12-31')
    Expect-True ($paused.ExitCode -eq 0 -and $paused.Stdout -match '(?m)^status: paused$' -and $paused.Stdout -match '(?m)^until: 2026-12-31$') 'pause stores until'
    $resumed = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'resume', 'abcd')
    Expect-True ($resumed.ExitCode -eq 0 -and $resumed.Stdout -match '(?m)^status: active$' -and $resumed.Stdout -notmatch '(?m)^until:') 'resume clears until'

    $run = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Schedule', 'abcd', '-Id', 'mnop', '-Outcome', 'missed',
        '-Started', '2026-12-06T00:00:00Z', '-Minutes', '0', '-Tokens', '12', '-Session', 'sess-1', '-Shift', 'run-9'
    )
    Expect-True ($run.ExitCode -eq 0 -and $run.Stdout -match '(?m)^added run mnop$' -and $run.Stdout -match '(?m)^outcome: missed$') 'a missed run is recorded'
    $runFile = Join-Path (Join-Path (Join-Path (Join-Path (Join-Path $project '.nightshift') 'schedules') 'runs') 'abcd') 'mnop.md'
    Expect-True (Test-Path -LiteralPath $runFile -PathType Leaf) 'run file lives under schedules/runs'
    $withRun = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'show', 'abcd')
    Expect-True ($withRun.Stdout -match '(?m)^mnop\tmissed\t2026-12-06T00:00:00Z\t$') 'show lists the run'
    $runList = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'list', '-Schedule', 'abcd')
    Expect-True ($runList.Stdout -match '(?m)^mnop\tmissed\t2026-12-06T00:00:00Z\t$') 'list --schedule lists runs'
    $runShow = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'show', '-Run', 'mnop')
    Expect-True ($runShow.ExitCode -eq 0 -and $runShow.Stdout -match '(?m)^run mnop$' -and $runShow.Stdout -match '(?m)^tokens: 12$') 'show --run reads the run'
    $runChange = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'change', '-Run', 'mnop', '-Ended', '2026-12-06T00:10:00Z', '-Outcome', 'done', '-Minutes', '9'
    )
    Expect-True ($runChange.ExitCode -eq 0 -and $runChange.Stdout -match '(?m)^outcome: done$' -and $runChange.Stdout -match '(?m)^minutes: 9$') 'change --run updates the run'
    $runRemove = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'remove', '-Run', 'mnop')
    Expect-True ($runRemove.ExitCode -eq 0 -and $runRemove.Stdout -match '(?m)^removed run mnop$') 'remove --run deletes the run'
    $afterRun = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'show', 'abcd')
    Expect-True ($afterRun.Stdout -match '(?m)^runs: none$') 'the schedule shows no runs after removal'

    $removed = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'remove', 'abcd')
    Expect-True ($removed.ExitCode -eq 0 -and $removed.Stdout -match '(?m)^removed schedule abcd$') 'remove deletes the schedule'
    $missing = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, 'show', 'abcd')
    Expect-True ($missing.ExitCode -eq 1 -and $missing.Text -match 'no schedule abcd') 'a removed schedule is gone'

    $once = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Scope', 'person', '-Id', 'k2ab', '-Name', 'Standup',
        '-Cadence', 'once', '-Date', '2026-12-25', '-Time', '08:00', '-Prompt', 'once'
    )
    Expect-True ($once.ExitCode -eq 1) 'the existing person id is not replaced by once'
    $fresh = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Scope', 'person', '-Id', 'q3cd', '-Name', 'Once',
        '-Cadence', 'once', '-Date', '2026-12-25', '-Time', '08:00', '-Prompt', 'once'
    )
    Expect-True ($fresh.ExitCode -eq 0 -and $fresh.Stdout -match '(?m)^when: once on 2026-12-25 at 08:00$') 'once prints its date'
    $personRun = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Schedule', 'q3cd', '-Outcome', 'stopped',
        '-Started', '2026-12-25T04:00:00Z', '-Note', 'closed'
    )
    Expect-True ($personRun.ExitCode -eq 0 -and $personRun.Stdout -match '(?m)^outcome: stopped$' -and $personRun.Stdout -match '(?m)^note: closed$') 'a person run stores its note'
    Expect-True ($personRun.Stdout -match '(?m)^added run ([a-z][a-z0-9]{3})$') 'a person run gets an id'
    $personRunId = [regex]::Match($personRun.Stdout, '(?m)^added run ([a-z][a-z0-9]{3})$').Groups[1].Value
    $personRunFile = Join-Path (Join-Path (Join-Path (Join-Path (Join-Path $appdata 'nightshift') 'schedules') 'runs') 'q3cd') "$personRunId.md"
    Expect-True (Test-Path -LiteralPath $personRunFile -PathType Leaf) 'person run is beside that schedule'

    $interval = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Id', 'm4de', '-Name', 'Tick', '-Cadence', 'minutes', '-Every', '1',
        '-Prompt', "line one`nline two", '-Context', 'the repo', '-Limit', '30', '-Timezone', 'America/New_York'
    )
    Expect-True ($interval.ExitCode -eq 0) "interval add exits 0 ($($interval.Text))"
    Expect-True ($interval.Stdout -match '(?m)^when: every 1 minute$') 'one minute is singular'
    Expect-True ($interval.Stdout -match '(?m)^timezone: America/New_York$') 'timezone is stored'
    Expect-True ($interval.Stdout -match '(?m)^context: the repo$') 'context is stored'
    Expect-True ($interval.Stdout -match '(?m)^line two$') 'a multiline prompt round-trips'
    $monthly = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Scope', 'person', '-Id', 'p5ef', '-Name', 'Bills',
        '-Cadence', 'monthly', '-Monthday', '31', '-Time', '18:00', '-Plan', 'Close', '-Overlap', 'queue'
    )
    Expect-True ($monthly.ExitCode -eq 0 -and $monthly.Stdout -match '(?m)^when: monthly on 31 at 18:00$' -and $monthly.Stdout -match '(?m)^overlap: queue$') 'monthly queue schedule'

    $badEvery = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', (Join-Path $root 'empty-every'), 'add', '-Name', 'Tick', '-Cadence', 'minutes', '-Every', '0', '-Prompt', 'hello'
    )
    Expect-True ($badEvery.ExitCode -eq 1 -and $badEvery.Text -match '--every needs a whole number') 'every 0 is refused'
    $badProjects = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Name', 'Tick', '-Cadence', 'daily', '-Time', '04:05', '-Prompt', 'hello', '-Projects', $project
    )
    Expect-True ($badProjects.ExitCode -eq 1 -and $badProjects.Text -match 'only for a person-wide schedule') 'projects on a project schedule is refused'
    $badDate = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Name', 'Tick', '-Cadence', 'once', '-Date', '2026-02-31', '-Prompt', 'hello'
    )
    Expect-True ($badDate.ExitCode -eq 1 -and $badDate.Text -match '--date needs a real') 'an impossible date is refused'
    $badWeek = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $project, 'add', '-Name', 'Tick', '-Cadence', 'weekly', '-Time', '04:05', '-Prompt', 'hello'
    )
    Expect-True ($badWeek.ExitCode -eq 1 -and $badWeek.Text -match 'needs --time and --weekdays') 'weekly without weekdays is refused'
    $noSiteDir = Join-Path $root 'nosite'
    $null = New-Item -ItemType Directory -Path $noSiteDir -Force
    $noSite = Invoke-Schedule -AppData $appdata -Arguments @(
        '-Project', $noSiteDir, 'add', '-Name', 'Tick', '-Cadence', 'daily', '-Time', '04:05', '-Prompt', 'hello'
    )
    Expect-True ($noSite.ExitCode -eq 1 -and $noSite.Text -match '/nightshift:setup') 'a project schedule needs a site'

    $generated = Invoke-Schedule -AppData $appdata -Arguments @('-Project', $project, '-At', '04:05')
    Expect-True ($generated.ExitCode -eq 0) "existing -At exits 0 ($($generated.ExitCode) $($generated.Text))"
    Expect-True ($generated.Text -match 'Register-ScheduledTask') '-At still prints the register command'
    Expect-True ($generated.Text -match 'Scheduled start for ') '-At still prints the start summary'
    Expect-True ($generated.Text -notmatch 'added schedule') '-At does not write a schedule record'
    $encoded = [regex]::Match($generated.Text, '-EncodedCommand ([A-Za-z0-9+/=]+)').Groups[1].Value
    $decoded = ''
    if (-not [string]::IsNullOrEmpty($encoded)) {
        $decoded = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($encoded))
    }
    Expect-True ($decoded -match '/nightshift:start') '-At still names the start prompt'
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "$($failures.Count) failure(s)"
    exit 1
}
Write-Host 'schedule records logic passed'
exit 0
