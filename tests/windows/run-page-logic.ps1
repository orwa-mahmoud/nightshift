# A run's overview page on both runtimes: a running, a stopped and a filed run, with the same bytes and links that resolve.
# Run on macOS or Windows: pwsh -File tests/windows/run-page-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$script:Lib = Join-Path $repository 'plugins/nightshift/lib/lib.sh'
$script:ArchiveSh = Join-Path $repository 'plugins/nightshift/runtime/archive-receipts.sh'
$script:ArchivePs = Join-Path $repository 'plugins/nightshift/runtime/windows/archive-receipts.ps1'
$script:Rules = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$script:HaveBash = $null -ne (Get-Command bash -ErrorAction SilentlyContinue)
$script:HostExe = (Get-Process -Id $PID).Path
$script:Run = 'export-csv-3f9a'
$script:Outside = 'ns-run-page-outside'
$script:Dot = ' ' + [string][char]0x00B7 + ' '
$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-run-page-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Write-Utf8 {
    param([string]$Path, [string]$Text)
    $parent = Split-Path -Parent $Path
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        $null = New-Item -ItemType Directory -Path $parent -Force
    }
    [IO.File]::WriteAllText($Path, $Text, $utf8)
}

function Initialize-Repo {
    param([string]$Path)
    $null = & git -C $Path init -q 2>&1
    $null = & git -C $Path config user.email dev@example.com 2>&1
    $null = & git -C $Path config user.name tester 2>&1
    $null = & git -C $Path commit -q --allow-empty -m init 2>&1
}

# New-Overview <name> <mode> - one project. The mode is running, stopped, filed, created, outside,
# index or remaining. Returns the project path.
function New-Overview {
    param([string]$Name, [string]$Mode)
    $project = Join-Path $root $Name
    $ns = Join-Path $project '.nightshift'
    $runDir = Join-Path $ns ('runs/' + $script:Run)
    $null = New-Item -ItemType Directory -Path $ns -Force
    [IO.File]::Copy($script:Rules, (Join-Path $ns 'rules.json'))
    Write-Utf8 (Join-Path $ns 'state-version') "3`n"
    Initialize-Repo $project
    $receipts = Join-Path $runDir 'receipts'
    $inbox = Join-Path $runDir 'inbox'
    $usage = Join-Path $runDir 'run/usage'
    $records = Join-Path $ns 'staging/records'
    foreach ($dir in @($receipts, $inbox, $usage, $records)) {
        $null = New-Item -ItemType Directory -Path $dir -Force
    }
    $first = ' '
    $second = 'x'
    $third = '-'
    if ($Mode -ceq 'filed') { $first = 'x'; $second = 'x'; $third = 'x' }
    if ($Mode -ceq 'created') {
        $punch = @(
            '# Punch List - Export CSV',
            '',
            '## Items',
            '',
            '- [ ] **1. Write the exporter.** <!-- id: ab12 -->'
        )
    }
    elseif ($Mode -ceq 'remaining') {
        $punch = @('# Punch List - Export CSV', '', '## Items')
    }
    elseif ($Mode -ceq 'index') {
        # Every listed item has its receipt, so the index can be written.
        $punch = @(
            '# Punch List - Export CSV',
            '',
            '## Items',
            '',
            '- [x] **2. Keep the drop.** <!-- id: cd34 -->'
        )
    }
    else {
        $punch = @(
            '# Punch List - Export CSV',
            '',
            '## Items',
            '',
            "- [$first] **1. Write the exporter.** <!-- id: ab12 -->",
            "- [$second] **2. Keep | drop.** <!-- id: cd34 -->",
            "- [$third] **3. Stopped one.** <!-- id: ef56 -->"
        )
    }
    Write-Utf8 (Join-Path $runDir 'punch-list.md') (($punch -join "`n") + "`n")
    if ($Mode -ceq 'index') {
        Write-Utf8 (Join-Path $receipts '01-keep-drop-cd34.md') "# 2. Keep the drop.`n`ndone.`n"
    }
    else {
        Write-Utf8 (Join-Path $receipts '01-keep-drop-cd34.md') "# 2. Keep | drop.`n`ndone.`n"
    }
    Write-Utf8 (Join-Path $receipts '03-stopped-one-ef56.md') "# 3. Stopped one.`n`ndone.`n"
    Write-Utf8 (Join-Path $receipts 'README.md') "# Receipts`n"
    Write-Utf8 (Join-Path $receipts 'morning-2026-12-05-abc.md') "# Morning`n"
    Write-Utf8 (Join-Path $inbox 'snag-log.md') "- a finding`n"
    Write-Utf8 (Join-Path $runDir 'run/branch') "feature/export`n"
    $park = @('- keep the old format', ('- drop the column' + $script:Dot + 'answered: no'))
    Write-Utf8 (Join-Path $inbox 'parking-lot.md') (($park -join "`n") + "`n")
    if ($Mode -ceq 'outside') {
        Write-Utf8 (Join-Path $runDir 'run/branch') "/tmp/$script:Outside`n"
    }
    $plan = '- started' + $script:Dot + 'owner' + $script:Dot + 'then' + $script:Dot + 'run ' + $script:Run
    Write-Utf8 (Join-Path $records 'export-csv.md') ($plan + "`n")
    switch ($Mode) {
        'created' {
            Write-Utf8 (Join-Path $runDir 'run/shift-policy.json') "{`"createdAt`":`"2026-09-02T00:00:00Z`"}`n"
            Write-Utf8 (Join-Path $runDir 'run/.shift-armed') ''
        }
        'running' {
            Write-Utf8 (Join-Path $usage 'marks.tsv') "1700000000`tarm`n"
            Write-Utf8 (Join-Path $runDir 'run/.shift-armed') ''
        }
        'outside' {
            Write-Utf8 (Join-Path $usage 'marks.tsv') "1700000000`tarm`n"
            Write-Utf8 (Join-Path $runDir 'run/.shift-armed') ''
        }
        'index' {
            Write-Utf8 (Join-Path $usage 'marks.tsv') "1700000000`tarm`n"
            Write-Utf8 (Join-Path $runDir 'run/.shift-armed') ''
        }
        'stopped' {
            Write-Utf8 (Join-Path $usage 'marks.tsv') "1700000000`tarm`n"
            Write-Utf8 (Join-Path $runDir 'run/.ended') "endedAt=1700003600`n"
            Write-Utf8 (Join-Path $runDir 'STOP') ''
        }
        'filed' {
            Write-Utf8 (Join-Path $usage 'marks.tsv') "1700000000`tarm`n"
            Write-Utf8 (Join-Path $runDir 'run/.ended') "endedAt=1700003600`n"
        }
    }
    return $project
}

function Set-RunName {
    param([AllowEmptyString()][string]$Name)
    if ([string]::IsNullOrEmpty($Name)) {
        Remove-Item Env:\NIGHTSHIFT_RUN -ErrorAction SilentlyContinue
    }
    else {
        $env:NIGHTSHIFT_RUN = $Name
    }
}

# Invoke-BashLib <call> <args...> - one lib.sh function in Bash. The call is written to a file, because
# Windows PowerShell 5.1 strips the quotes inside a native argument, and paths go with forward slashes.
function Invoke-BashLib {
    param([string]$Call, [string[]]$Arguments)
    $file = Join-Path ([IO.Path]::GetTempPath()) ('ns-run-page-' + [guid]::NewGuid().ToString('N') + '.sh')
    [IO.File]::WriteAllText($file, ('set -u; . "$1"; shift; ' + $Call + "`n"), $utf8)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $text = @(& bash $file.Replace('\', '/') $script:Lib.Replace('\', '/') @($Arguments | ForEach-Object { $_.Replace('\', '/') }) 2>&1 |
                ForEach-Object { [string]$_ })
        return [pscustomobject]@{ Code = $LASTEXITCODE; Text = ($text -join "`n") }
    }
    finally {
        $ErrorActionPreference = $previous
        Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
    }
}

function Invoke-BashPage {
    param([string]$Ns)
    return (Invoke-BashLib 'ns_run_page_write "$1"' @($Ns))
}

function Assert-SameBytes {
    param([string]$Left, [string]$Right, [string]$Label)
    if (-not (Test-Path -LiteralPath $Left -PathType Leaf) -or -not (Test-Path -LiteralPath $Right -PathType Leaf)) {
        Expect-True $false "$Label is missing ($Left) ($Right)"
        return
    }
    $a = [IO.File]::ReadAllBytes($Left)
    $b = [IO.File]::ReadAllBytes($Right)
    if ($a.Length -eq $b.Length) {
        $same = $true
        for ($i = 0; $i -lt $a.Length; $i++) {
            if ($a[$i] -ne $b[$i]) { $same = $false; break }
        }
        if ($same) { return }
    }
    $leftText = $utf8.GetString($a)
    $rightText = $utf8.GetString($b)
    Expect-True $false "$Label differs`n--- powershell ---`n$leftText`n--- bash ---`n$rightText"
}

function Assert-PageLinks {
    param([string]$Page, [string]$Ns)
    if (-not (Test-Path -LiteralPath $Page -PathType Leaf)) {
        Expect-True $false "no page at $Page"
        return
    }
    $text = [IO.File]::ReadAllText($Page)
    Expect-True (-not $text.Contains("`r")) "the page uses a line feed: $Page"
    $dir = [IO.Path]::GetDirectoryName($Page)
    $nsFull = (Resolve-Path -LiteralPath $Ns).ProviderPath
    $prefix = $nsFull.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
    $links = [regex]::Matches($text, '\]\(([^)]+)\)')
    Expect-True ($links.Count -gt 0) "the page has no link: $Page"
    foreach ($match in $links) {
        $target = $match.Groups[1].Value
        $bad = $target.IndexOf(' ') -ge 0 -or $target.IndexOf('\') -ge 0 -or $target.IndexOf(':') -ge 0 -or $target.StartsWith('/')
        Expect-True (-not $bad) "link cannot be followed: $target"
        if ($bad) { continue }
        $full = [IO.Path]::GetFullPath((Join-Path $dir ($target.Replace('/', [IO.Path]::DirectorySeparatorChar))))
        Expect-True ([IO.File]::Exists($full)) "link is not a file: $target"
        if (-not [IO.File]::Exists($full)) { continue }
        $real = (Resolve-Path -LiteralPath $full).ProviderPath
        Expect-True ($real.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) "link leaves .nightshift/: $target -> $real"
    }
}

function Assert-BothPages {
    param([string]$Mode)
    $psProject = New-Overview ("ps-" + $Mode) $Mode
    $psNs = Join-Path $psProject '.nightshift'
    Set-RunName $script:Run
    Write-NSRunPage $psNs
    $psPage = Join-Path $psNs ('runs/' + $script:Run + '/README.md')
    Assert-PageLinks $psPage $psNs
    if (-not $script:HaveBash) { return }
    $bashProject = New-Overview ("bash-" + $Mode) $Mode
    $bashNs = Join-Path $bashProject '.nightshift'
    Set-RunName $script:Run
    $wrote = Invoke-BashPage $bashNs
    Expect-True ($wrote.Code -eq 0) "bash page status $($wrote.Code): $($wrote.Text)"
    $bashPage = Join-Path $bashNs ('runs/' + $script:Run + '/README.md')
    Assert-SameBytes $psPage $bashPage "$Mode page"
    Assert-PageLinks $bashPage $bashNs
}

function Find-FiledPage {
    param([string]$Ns)
    $archive = Join-Path $Ns 'archive'
    if (-not (Test-Path -LiteralPath $archive -PathType Container)) { return '' }
    $tail = '/runs/' + $script:Run + '/README.md'
    $hits = @(Get-ChildItem -LiteralPath $archive -Recurse -Force -File -Filter 'README.md' | Where-Object {
            $_.FullName.Replace('\', '/').EndsWith($tail, [StringComparison]::Ordinal)
        })
    if ($hits.Count -ne 1) { return '' }
    return $hits[0].FullName
}

function Invoke-PsArchive {
    param([string]$Project)
    $argList = @(
        '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
        '-File', $script:ArchivePs, '-Project', $Project, '-Date', '2026-12-05', '-Run', $script:Run
    )
    $saved = $env:NIGHTSHIFT_RUN
    Remove-Item Env:\NIGHTSHIFT_RUN -ErrorAction SilentlyContinue
    # Its progress lines go to stderr, which Windows PowerShell 5.1 would raise as errors.
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $lines = @(& $script:HostExe @argList 2>&1 | ForEach-Object { [string]$_ })
        $code = $LASTEXITCODE
    }
    finally { $ErrorActionPreference = $previous }
    if ($null -ne $saved) { $env:NIGHTSHIFT_RUN = $saved }
    return [pscustomobject]@{ Code = $code; Text = (@($lines) -join "`n") }
}

function Invoke-BashArchive {
    param([string]$Project)
    $saved = $env:NIGHTSHIFT_RUN
    Remove-Item Env:\NIGHTSHIFT_RUN -ErrorAction SilentlyContinue
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $lines = @(& bash $script:ArchiveSh.Replace('\', '/') --project $Project.Replace('\', '/') --date 2026-12-05 --run $script:Run 2>&1 |
                ForEach-Object { [string]$_ })
        $code = $LASTEXITCODE
    }
    finally { $ErrorActionPreference = $previous }
    if ($null -ne $saved) { $env:NIGHTSHIFT_RUN = $saved }
    return [pscustomobject]@{ Code = $code; Text = (@($lines) -join "`n") }
}

try {
    foreach ($mode in @('running', 'stopped', 'created', 'outside')) {
        Assert-BothPages $mode
    }
    $runningPage = Join-Path $root ('ps-running/.nightshift/runs/' + $script:Run + '/README.md')
    if (Test-Path -LiteralPath $runningPage) {
        $runningText = [IO.File]::ReadAllText($runningPage)
        Expect-True ($runningText.Contains('feature/export')) 'a running page names the branch'
        Expect-True ($runningText.Contains('receipts/01-keep-drop-cd34.md')) 'a running page links the ticked receipt'
        Expect-True ($runningText.Contains('../../staging/records/export-csv.md')) 'a running page links the plan record'
        Expect-True (-not $runningText.Contains('drop the column')) 'a running page leaves out an answered decision'
        Expect-True ($runningText.Contains((Get-NSLocalTime '1700000000'))) 'a running page names the start'
        Expect-True (-not $runningText.Contains((Get-NSLocalTime '1700003600'))) 'a running page has no end'
    }
    $outsidePage = Join-Path $root ('ps-outside/.nightshift/runs/' + $script:Run + '/README.md')
    if (Test-Path -LiteralPath $outsidePage) {
        Expect-True ([IO.File]::ReadAllText($outsidePage).Contains('/tmp/' + $script:Outside)) 'a page shows the branch the run recorded'
    }

    $psFiled = New-Overview 'ps-filed' 'filed'
    $psFiledNs = Join-Path $psFiled '.nightshift'
    $psArchive = Invoke-PsArchive $psFiled
    $psFiledPage = Find-FiledPage $psFiledNs
    if ([string]::IsNullOrEmpty($psFiledPage)) {
        $listing = ''
        $archiveDir = Join-Path $psFiledNs 'archive'
        if (Test-Path -LiteralPath $archiveDir) {
            $listing = @(Get-ChildItem -LiteralPath $archiveDir -Recurse -Force -File | ForEach-Object { $_.FullName }) -join "`n"
        }
        Expect-True $false "powershell filed no page (status $($psArchive.Code)): $($psArchive.Text)`n$listing"
    }
    else {
        Assert-PageLinks $psFiledPage $psFiledNs
        $filedText = [IO.File]::ReadAllText($psFiledPage)
        Expect-True ($filedText.Contains('ended')) 'a filed page names the ended run'
        Expect-True ($filedText.Contains('receipts/01-keep-drop-cd34.md')) 'a filed page still names its items'
        Expect-True ($filedText.Contains('../../../../staging/records/export-csv.md')) 'a filed plan link climbs out of the archive'
        Expect-True ($filedText.Contains((Get-NSLocalTime '1700003600'))) 'a filed page names the end'
    }
    if ($script:HaveBash) {
        $bashFiled = New-Overview 'bash-filed' 'filed'
        $bashFiledNs = Join-Path $bashFiled '.nightshift'
        $bashArchive = Invoke-BashArchive $bashFiled
        $bashFiledPage = Find-FiledPage $bashFiledNs
        if ([string]::IsNullOrEmpty($bashFiledPage)) {
            Expect-True $false "bash filed no page (status $($bashArchive.Code)): $($bashArchive.Text)"
        }
        elseif (-not [string]::IsNullOrEmpty($psFiledPage)) {
            Assert-SameBytes $psFiledPage $bashFiledPage 'filed page'
            Assert-PageLinks $bashFiledPage $bashFiledNs
        }
    }

    $helper = Join-Path $root 'helper'
    $helperNs = Join-Path $helper '.nightshift'
    $helperName = $script:Run + '-helper-ab12'
    $null = New-Item -ItemType Directory -Path (Join-Path $helperNs ('runs/' + $script:Run + '/run')) -Force
    $null = New-Item -ItemType Directory -Path (Join-Path $helperNs ('runs/' + $helperName + '/run')) -Force
    Write-Utf8 (Join-Path $helperNs 'state-version') "3`n"
    Write-Utf8 (Join-Path $helperNs ('runs/' + $helperName + '/run/helper')) ("parent=" + $script:Run + "`nitem=ab12`n")
    Write-Utf8 (Join-Path $helperNs ('runs/' + $script:Run + '/punch-list.md')) "# Punch List - Export CSV`n`n## Items`n`n- [ ] **1. Write the exporter.** <!-- id: ab12 -->`n"
    Set-RunName $helperName
    Write-NSRunPage $helperNs
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $helperNs ('runs/' + $helperName + '/README.md')))) 'a helper run has no page'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $helperNs ('runs/' + $script:Run + '/README.md')))) 'a helper write leaves the parent page'
    if ($script:HaveBash) {
        $bashHelper = Invoke-BashPage $helperNs
        Expect-True ($bashHelper.Code -eq 0) "bash helper status $($bashHelper.Code)"
        Expect-True (-not (Test-Path -LiteralPath (Join-Path $helperNs ('runs/' + $helperName + '/README.md')))) 'bash gives a helper no page'
    }

    $psIndex = New-Overview 'ps-index' 'index'
    Set-RunName $script:Run
    Write-NSReceiptsIndex $psIndex
    $psIndexPage = Join-Path $psIndex ('.nightshift/runs/' + $script:Run + '/README.md')
    Assert-PageLinks $psIndexPage (Join-Path $psIndex '.nightshift')
    Expect-True ([IO.File]::ReadAllText($psIndexPage).Contains('receipts/README.md')) 'the index rewrite links the receipts index'
    if ($script:HaveBash) {
        $bashIndex = New-Overview 'bash-index' 'index'
        Set-RunName $script:Run
        $indexOut = Invoke-BashLib 'ns_receipts_write_index "$1"' @($bashIndex)
        Expect-True ($indexOut.Code -eq 0) ("bash index status " + $indexOut.Code + ": " + $indexOut.Text)
        $bashIndexPage = Join-Path $bashIndex ('.nightshift/runs/' + $script:Run + '/README.md')
        Assert-SameBytes $psIndexPage $bashIndexPage 'index page'
    }

    $psLeft = New-Overview 'ps-remaining' 'remaining'
    Set-RunName $script:Run
    Write-NSReceiptsIndex $psLeft -Remaining
    $psLeftPage = Join-Path $psLeft ('.nightshift/runs/' + $script:Run + '/README.md')
    $psLeftNs = Join-Path $psLeft '.nightshift'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $psLeftNs ('runs/' + $script:Run + '/receipts/README.md')))) 'an empty index is removed'
    Assert-PageLinks $psLeftPage $psLeftNs
    Expect-True (-not ([IO.File]::ReadAllText($psLeftPage).Contains('receipts/README.md'))) 'an empty index is left off the page'
    if ($script:HaveBash) {
        $bashLeft = New-Overview 'bash-remaining' 'remaining'
        Set-RunName $script:Run
        $leftOut = Invoke-BashLib 'ns_receipts_write_index "$1" remaining' @($bashLeft)
        Expect-True ($leftOut.Code -eq 0) ("bash remaining status " + $leftOut.Code + ": " + $leftOut.Text)
        Assert-SameBytes $psLeftPage (Join-Path $bashLeft ('.nightshift/runs/' + $script:Run + '/README.md')) 'remaining page'
    }
}
finally {
    Remove-Item Env:\NIGHTSHIFT_RUN -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if (-not $script:HaveBash) {
    Write-Host 'bash is absent; the PowerShell half still ran'
}
if ($failures.Count -gt 0) {
    Write-Host "run-page logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'run-page logic passed'
exit 0
