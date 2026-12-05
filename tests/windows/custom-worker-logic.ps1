# Custom workers on the Windows runtime: the PowerShell half of tests/custom-worker.bats.
# Run on macOS or Windows: pwsh -File tests/windows/custom-worker-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$plugin = Join-Path $repository 'plugins/nightshift'
Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking
$rulesTemplate = Join-Path $plugin 'config/nightshift-rules-template.json'
$hostExe = (Get-Process -Id $PID).Path
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$savedPath = $env:PATH
$savedProject = $env:CLAUDE_PROJECT_DIR
$savedRun = $env:NIGHTSHIFT_RUN
$savedWatch = $env:NIGHTSHIFT_WATCH_AGENT

function Expect-Equal {
    param($Expected, $Actual, [string]$Message)
    if ([string]$Expected -cne [string]$Actual) {
        $failures.Add("$Message (expected '$Expected', got '$Actual')")
        Write-Host "FAIL: $Message"
        Write-Host "EXPECTED: $Expected"
        Write-Host "ACTUAL: $Actual"
    }
}

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

# Runs a runtime script in a child PowerShell. A refusal on stderr is output to check, not an
# error: Windows PowerShell raises native stderr as a terminating error under Stop.
function Invoke-NSHostScript {
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { & $hostExe -NoProfile -NonInteractive -File @args 2>&1 }
    finally { $ErrorActionPreference = $previous }
}

function Invoke-Git { param([string]$Directory, [string[]]$Arguments) $null = Invoke-NSGitCommand $Directory $Arguments }

function Stop-RecordedPid {
    param([string]$ResultPath)
    if (-not (Test-Path -LiteralPath $ResultPath -PathType Leaf)) { return }
    $pidText = ''
    foreach ($line in [IO.File]::ReadAllLines($ResultPath)) {
        if ($line.StartsWith('pid=')) { $pidText = $line.Substring(4).Trim() }
    }
    if ($pidText -match '^[0-9]+$') {
        $alive = Get-Process -Id ([int]$pidText) -ErrorAction SilentlyContinue
        if ($null -ne $alive) { Stop-Process -Id ([int]$pidText) -Force -ErrorAction SilentlyContinue }
    }
}

function New-RunsSite {
    param([string]$Path)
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
    [IO.File]::WriteAllText((Join-Path $ns 'run/work-target'), (Resolve-NSCanonicalPath $repo) + "`n", $utf8)
    [IO.File]::WriteAllText((Join-Path $ns 'run/work-mode'), "repository`n", $utf8)
    $plan = Join-Path $ns 'staging/plans/export-csv.md'
    $title = '# Punch List ' + [char]0x2014 + ' Export CSV'
    [IO.File]::WriteAllText($plan, ($title + "`n`n## Contract`n`n- Work in the run.`n`n## Gates`n`n## Items`n`n- [ ] **1. Do Export CSV.**`n  - Verify: true`n  - Commit: ``feat: x```n"), $utf8)
    return (Resolve-NSCanonicalPath $Path)
}

function Set-CustomWorkers {
    param([string]$RulesPath, [string]$CustomJson)
    $text = [IO.File]::ReadAllText($RulesPath)
    $needle = '"custom": {}'
    if (-not $text.Contains($needle)) { throw 'template has no empty custom object' }
    [IO.File]::WriteAllText($RulesPath, $text.Replace($needle, '"custom": ' + $CustomJson), $utf8)
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-custom-logic-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
$bin = Join-Path $root 'bin'
$null = New-Item -ItemType Directory -Path $bin -Force
$fakeLog = Join-Path $root 'fake.log'
$marker = Join-Path $root 'marker'
$env:FAKE_CUSTOM_LOG = $fakeLog

try {
    $valid = Join-Path $root 'valid.json'
    [IO.File]::WriteAllText($valid, '{"workers":{"custom":{"edit":{"command":"edit {prompt} {workdir}","usage":{"format":"json-line","inputTokens":"usage.inputTokens","outputTokens":"usage.outputTokens"}}}}}', $utf8)
    Expect-Equal '' (Get-NSRulesTextProblem $valid) 'a custom worker with a usage reader is accepted'
    $nested = Join-Path $root 'nested.json'
    [IO.File]::WriteAllText($nested, '{"workers":{"custom":{"edit":{"command":{"run":"evil"}}}}}', $utf8)
    Expect-Equal 'unexpected nesting' (Get-NSRulesTextProblem $nested) 'a command object is refused'
    $bad = Join-Path $root 'bad.json'
    [IO.File]::WriteAllText($bad, '{"workers":{"custom":{"Bad":{"command":"x {prompt} {workdir}"}}}}', $utf8)
    Expect-Equal 'unexpected nesting' (Get-NSRulesTextProblem $bad) 'a worker name with a capital is refused'

    Expect-Equal '' (Get-NSCustomNameFromLine "Worker: touch $marker") 'a Worker line with a command is not a name'
    Expect-True (-not (Test-Path -LiteralPath $marker)) 'reading a Worker line does not run it'
    Expect-Equal 'edit' (Get-NSCustomNameFromLine 'Worker: edit') 'a Worker line that is only a name is that name'

    $argv = Get-NSCustomArgv 'tool {prompt} {workdir}' 'say $HOME' '/work'
    Expect-Equal 'tool' $argv[0] 'the program is the first word'
    Expect-Equal 'say $HOME' $argv[1] 'the prompt is replaced as text'
    Expect-Equal '/work' $argv[2] 'the workdir is replaced as text'

    $log = Join-Path $root 'usage.log'
    [IO.File]::WriteAllText($log, "noise`n{`"usage`":{`"inputTokens`":11,`"outputTokens`":7}}`n", $utf8)
    Expect-Equal 'input=11,output=7' (Get-NSCustomUsageText $log 'json-line' 'usage.inputTokens' 'usage.outputTokens') 'tokens come from the last JSON line'
    [IO.File]::WriteAllText($log, "{`"usage`":{`"inputTokens`":0,`"outputTokens`":0}}`n", $utf8)
    Expect-Equal 'input=0,output=0' (Get-NSCustomUsageText $log 'json-line' 'usage.inputTokens' 'usage.outputTokens') 'a real zero is kept'
    [IO.File]::WriteAllText($log, "{`"usage`":{`"inputTokens`":11}}`n", $utf8)
    $missing = Get-NSCustomUsageText $log 'json-line' 'usage.inputTokens' 'usage.outputTokens'
    Expect-Equal 'unavailable' $missing 'a missing field is unavailable'
    Expect-True ($missing -cnotmatch '=0') 'a missing field is not recorded as zero'
    [IO.File]::WriteAllText($log, "{`"usage`":{`"inputTokens`":`"11`",`"outputTokens`":7}}`n", $utf8)
    Expect-Equal 'unavailable' (Get-NSCustomUsageText $log 'json-line' 'usage.inputTokens' 'usage.outputTokens') 'a string token is unavailable'
    Expect-Equal 'unavailable' (Get-NSCustomUsageText $log '' 'usage.inputTokens' 'usage.outputTokens') 'no usage format means unavailable'

    if ($env:OS -eq 'Windows_NT') {
        [IO.File]::WriteAllText((Join-Path $bin 'ns-custom-fake.cmd'), "@echo off`r`necho %*>>`"%FAKE_CUSTOM_LOG%`"`r`nset `"LAST=`"`r`nfor %%A in (%*) do set `"LAST=%%~A`"`r`necho custom edit>>`"%LAST%\app.txt`"`r`necho {`"usage`":{`"inputTokens`":11,`"outputTokens`":7}}`r`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $bin 'ns-custom-quiet.cmd'), "@echo off`r`necho {`"usage`":{`"inputTokens`":4,`"outputTokens`":1}}`r`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $bin 'watch-agent.cmd'), "@echo off`r`npowershell.exe -NoProfile -NonInteractive -Command Start-Sleep -Seconds 30`r`n", $utf8)
        # The fakes, Git for the test repositories, and Windows PowerShell for the watch agent.
        $gitDir = Split-Path -Parent (Get-Command git -CommandType Application | Select-Object -First 1).Source
        $env:PATH = $bin + ';' + $gitDir + ';' + $env:SystemRoot + '\System32;' + $env:SystemRoot + '\System32\WindowsPowerShell\v1.0'
    }
    else {
        [IO.File]::WriteAllText((Join-Path $bin 'ns-custom-fake'), "#!/bin/sh`nprintf '%s\n' `"`$1`" >>`"`$FAKE_CUSTOM_LOG`"`nprintf '%s\n' `"`$2`" >>`"`$FAKE_CUSTOM_LOG`"`nprintf 'custom edit\n' >>`"`$2/app.txt`"`nprintf '%s\n' '{`"usage`":{`"inputTokens`":11,`"outputTokens`":7}}'`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $bin 'ns-custom-quiet'), "#!/bin/sh`nprintf '%s\n' '{`"usage`":{`"inputTokens`":4,`"outputTokens`":1}}'`n", $utf8)
        [IO.File]::WriteAllText((Join-Path $bin 'watch-agent'), "#!/bin/sh`nsleep 30`n", $utf8)
        foreach ($name in @('ns-custom-fake', 'ns-custom-quiet', 'watch-agent')) { & chmod +x (Join-Path $bin $name) }
        $env:PATH = $bin + ':/usr/bin:/bin'
    }

    $hostsSite = Join-Path $root 'hosts'
    $null = New-RunsSite $hostsSite
    Set-CustomWorkers (Join-Path $hostsSite '.nightshift/rules.json') '{"edit":{"command":"ns-custom-fake {prompt} {workdir}"},"missing":{"command":"ns-custom-missing {prompt} {workdir}"}}'
    $env:CLAUDE_PROJECT_DIR = $hostsSite
    $table = Get-NSHostInventory
    Expect-True ($table -match '(?m)^custom edit$') 'ns hosts names the custom worker'
    Expect-True ($table -match '(?m)^command ns-custom-fake$') 'ns hosts shows the program'
    Expect-True ($table -match '(?m)^installed yes$') 'a program on PATH is installed'
    Expect-True ($table -match '(?m)^custom missing$') 'a missing worker is listed'
    Expect-True ($table -match '(?m)^installed not installed$') 'a missing program is not installed'
    $emptySite = Join-Path $root 'hosts-empty'
    $null = New-RunsSite $emptySite
    $env:CLAUDE_PROJECT_DIR = $emptySite
    $emptyTable = Get-NSHostInventory
    Expect-True ($emptyTable -notmatch '(?m)^custom ') 'no custom worker adds no custom block'

    $refused = Join-Path $root 'refuse'
    $null = New-Item -ItemType Directory -Path $refused -Force
    $refuseOut = @(Invoke-NSHostScript (Join-Path $plugin 'runtime/windows/start-helper.ps1') -Project $refused -Item ab12 -WorkerName 'touch x' 2>&1 | ForEach-Object { [string]$_ })
    Expect-True ($LASTEXITCODE -eq 2) "a worker name with a space is refused: $($refuseOut -join ' | ')"
    Expect-True (-not (Test-Path -LiteralPath $marker)) 'a refused worker name is not executed'
    $hostOut = @(Invoke-NSHostScript (Join-Path $plugin 'runtime/windows/start-run.ps1') -Project $refused -Plan 'Export CSV' -HostName 'ns-custom-fake' 2>&1 | ForEach-Object { [string]$_ })
    Expect-True ($LASTEXITCODE -eq 2) "start-run refuses a custom worker as coordinator: $($hostOut -join ' | ')"
    Expect-True (-not (Test-Path -LiteralPath $fakeLog) -or ([IO.File]::ReadAllText($fakeLog)).Length -eq 0) 'the refused host did not run the program'

    $site = New-RunsSite (Join-Path $root 'launch')
    $env:NIGHTSHIFT_WATCH_AGENT = $(if ($env:OS -eq 'Windows_NT') { Join-Path $bin 'watch-agent.cmd' } else { Join-Path $bin 'watch-agent' })
    $env:NIGHTSHIFT_RUN = $null
    $started = @(Invoke-NSHostScript (Join-Path $plugin 'runtime/windows/start-run.ps1') -Project $site -Plan 'Export CSV' -HostName claude 2>&1 | ForEach-Object { [string]$_ })
    Expect-True ($LASTEXITCODE -eq 0) "the parent shift starts: $($started -join ' | ')"
    $punch = Join-Path $site '.nightshift/runs/export-csv/punch-list.md'
    $punchText = [IO.File]::ReadAllText($punch)
    $punchText = [regex]::Replace($punchText, '<!-- id: [a-z0-9]+ -->', '<!-- id: ab12 -->')
    $gateLine = "- ``grep -q 'custom edit' app.txt``"
    if ($punchText.Contains("## Gates`r`n")) {
        $punchText = $punchText.Replace("## Gates`r`n", "## Gates`r`n`r`n$gateLine`r`n")
    }
    else {
        $punchText = $punchText.Replace("## Gates`n", "## Gates`n`n$gateLine`n")
    }
    $punchText += "- [ ] **2. Leave the tree alone.** <!-- id: cd34 -->`n  - Verify: true`n"
    [IO.File]::WriteAllText($punch, $punchText, $utf8)
    [IO.File]::WriteAllText((Join-Path $site '.nightshift/runs/export-csv/run/.shift-armed'), '', $utf8)
    Set-CustomWorkers (Join-Path $site '.nightshift/rules.json') '{"edit":{"command":"ns-custom-fake {prompt} {workdir}","usage":{"format":"json-line","inputTokens":"usage.inputTokens","outputTokens":"usage.outputTokens"}},"quiet":{"command":"ns-custom-quiet {prompt} {workdir}"}}'
    [IO.File]::WriteAllText($fakeLog, '', $utf8)
    $env:NIGHTSHIFT_RUN = 'export-csv'
    $edit = @(Invoke-NSHostScript (Join-Path $plugin 'runtime/windows/start-helper.ps1') -Project $site -Item ab12 -WorkerName edit 2>&1 | ForEach-Object { [string]$_ })
    Expect-True ($LASTEXITCODE -eq 0) "custom helper starts: $($edit -join ' | ')"
    $editResult = Join-Path $site '.nightshift/runs/export-csv/helpers/helper-ab12/run/worker-result'
    $sawEnd = $false
    for ($i = 0; $i -lt 50; $i++) {
        if ((Test-Path -LiteralPath $editResult) -and ([IO.File]::ReadAllText($editResult) -match '(?m)^ended=')) { $sawEnd = $true; break }
        Start-Sleep -Milliseconds 200
    }
    Expect-True $sawEnd 'the custom worker records an end'
    $logged = ''
    if (Test-Path -LiteralPath $fakeLog) { $logged = [IO.File]::ReadAllText($fakeLog) }
    Expect-True ($logged.Contains('ab12')) 'the fake CLI receives the prompt'
    $env:NIGHTSHIFT_RUN = 'export-csv-helper-ab12'
    $tree = [string](Get-NSShiftWorktreeField $site 'path')
    Expect-True ((Test-Path -LiteralPath (Join-Path $tree 'app.txt')) -and ([IO.File]::ReadAllText((Join-Path $tree 'app.txt')).Contains('custom edit'))) 'the edit lands in the helper worktree'
    $resultText = [IO.File]::ReadAllText($editResult)
    Expect-True ($resultText -match '(?m)^started=') 'start time is recorded'
    Expect-True ($resultText -match '(?m)^exit=0$') 'exit status is recorded'
    Expect-True ($resultText -match '(?m)^ended=') 'end time is recorded'
    $segments = Join-Path $site '.nightshift/runs/export-csv/helpers/helper-ab12/run/usage/segments.tsv'
    Expect-True ((Test-Path -LiteralPath $segments) -and ([IO.File]::ReadAllText($segments).Contains('input=11'))) 'tokens are read when the definition names them'
    Expect-Equal 'edits' (Get-NSCustomWorkerVerdict $site) 'a worker that edits is edits'
    Invoke-Git $tree @('add', 'app.txt')
    Invoke-Git $tree @('-c', 'user.name=t', '-c', 'user.email=t@example.com', 'commit', '-q', '-m', 'feat: custom edit')
    $env:NIGHTSHIFT_RUN = 'export-csv'
    $parentTree = [string](Get-NSShiftWorktreeField $site 'path')
    $env:NIGHTSHIFT_RUN = 'export-csv-helper-ab12'
    $branch = [string](Get-NSShiftWorktreeField $site 'branch')
    Invoke-Git $parentTree @('merge', '--no-edit', $branch)
    $gate = ''
    $inGates = $false
    foreach ($line in [IO.File]::ReadAllLines($punch)) {
        if ($line.StartsWith('## Gates')) { $inGates = $true; continue }
        if ($inGates -and $line.StartsWith('## ')) { break }
        if ($inGates -and $line.Contains('`')) {
            $start = $line.IndexOf('`')
            $end = $line.LastIndexOf('`')
            if ($end -gt $start) { $gate = $line.Substring($start + 1, $end - $start - 1) }
        }
    }
    Expect-Equal "grep -q 'custom edit' app.txt" $gate 'the punch list gate is the backtick command'
    $grep = & git -C $parentTree grep -q -e 'custom edit' -- app.txt
    Expect-True ($LASTEXITCODE -eq 0) 'the gate matches the merged tree'
    $env:NIGHTSHIFT_RUN = 'export-csv'
    $quiet = @(Invoke-NSHostScript (Join-Path $plugin 'runtime/windows/start-helper.ps1') -Project $site -Item cd34 -WorkerName quiet 2>&1 | ForEach-Object { [string]$_ })
    Expect-True ($LASTEXITCODE -eq 0) "a worker that edits nothing still starts: $($quiet -join ' | ')"
    $quietResult = Join-Path $site '.nightshift/runs/export-csv/helpers/helper-cd34/run/worker-result'
    $quietEnd = $false
    for ($i = 0; $i -lt 50; $i++) {
        if ((Test-Path -LiteralPath $quietResult) -and ([IO.File]::ReadAllText($quietResult) -match '(?m)^ended=')) { $quietEnd = $true; break }
        Start-Sleep -Milliseconds 200
    }
    Expect-True $quietEnd 'the quiet worker records an end'
    $quietUsage = Join-Path $site '.nightshift/runs/export-csv/helpers/helper-cd34/run/usage/segments.tsv'
    Expect-True (-not (Test-Path -LiteralPath $quietUsage)) 'tokens are not invented when the definition names none'
    $env:NIGHTSHIFT_RUN = 'export-csv-helper-cd34'
    Expect-Equal 'unusable' (Get-NSCustomWorkerVerdict $site) 'a worker that changes nothing is unusable'
}
finally {
    $env:PATH = $savedPath
    $env:CLAUDE_PROJECT_DIR = $savedProject
    $env:NIGHTSHIFT_RUN = $savedRun
    $env:NIGHTSHIFT_WATCH_AGENT = $savedWatch
    Get-ChildItem -LiteralPath $root -Recurse -Filter worker-result -ErrorAction SilentlyContinue | ForEach-Object { Stop-RecordedPid $_.FullName }
    Get-ChildItem -LiteralPath $root -Recurse -Filter .watchman -Force -ErrorAction SilentlyContinue | ForEach-Object {
        $pidText = ''
        $lines = @([IO.File]::ReadAllLines($_.FullName))
        if ($lines.Count -gt 0) { $pidText = $lines[0].Trim() }
        if ($pidText -match '^[0-9]+$') { Stop-Process -Id ([int]$pidText) -Force -ErrorAction SilentlyContinue }
    }
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "custom-worker-logic failed ($($failures.Count)):"
    $failures | ForEach-Object { Write-Host $_ }
    exit 1
}
Write-Host 'custom-worker-logic passed'
