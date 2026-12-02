param(
    [Parameter(Mandatory = $true)][string]$Project,
    [Parameter(Mandatory = $true)][string]$HostName
)

# start-watchman.ps1 - launch this host's watchman hidden and confirm it armed. The native twin of
# runtime/start-watchman.sh: the watchman's own output is appended to run/watchman.log, and success
# means its ownership marker names the launched process and the shift log gained its `armed` line.
# Anything short of that is reported with the watchman's own words, and a launched process that
# did not arm is stopped.

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$watchman = Join-Path $PSScriptRoot 'watchman.ps1'
$pluginRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).ProviderPath
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
if ($HostName -cnotin (Get-NSHostNames)) { throw "start-watchman: no host named '$HostName' (expected one of: $((Get-NSHostNames) -join ', '))" }
if (-not (Test-NSCopyServesHost $pluginRoot $HostName)) {
    Write-NSOwnershipRefusal $pluginRoot $HostName
    exit 2
}
$projectPath = Get-NSStateDirOwner (Resolve-Path -LiteralPath $Project -ErrorAction Stop).ProviderPath
$workspace = Resolve-NSWorkspaceRoot $projectPath
$ns = Join-Path $workspace '.nightshift'
# In a workspace that keeps runs, the watchman watches one run, named on its command line.
$run = ''
if (Test-NSLayoutPerRun $ns 'punch-list') {
    $run = Get-NSLayoutRun $ns
    if ($run.Length -eq 0) {
        [Console]::Error.WriteLine('start-watchman: several runs and none named - set NIGHTSHIFT_RUN to one of: ' + ((Get-NSLayoutRuns $ns) -join ' '))
        exit 1
    }
}
$marker = Get-NSLayoutPath $ns 'watchman'
$log = Get-NSLayoutPath $ns 'shift-log'
$output = Get-NSLayoutPath $ns 'watchman-log'
$utf8 = New-Object Text.UTF8Encoding($false)

# One watchman per site. A live one is already doing this job, and a second would refuse anyway.
# A pid file counts only when it names the watchman itself: a pid the system gave to another
# program since is not recovery in progress.
$held = Read-NSWatchmanPidFile $marker
if (Test-NSWatchmanHolder $held) {
    "watchman already watching (pid $($held.Pid))"
    exit 0
}
$live = Find-NSWatchmanForProject $workspace $run
if ($live -gt 1) {
    "watchman already watching (pid $live)"
    exit 0
}

foreach ($dir in @((Split-Path -Parent $output), (Split-Path -Parent $log))) {
    $null = New-Item -ItemType Directory -Path $dir -Force
}
$logFrom = [long]0
if (Test-Path -LiteralPath $log -PathType Leaf) { $logFrom = (Get-Item -LiteralPath $log).Length }
[IO.File]::AppendAllText($output, ('{0} - start-watchman: launching the {1} watchman for {2}' -f
        (Get-NSLocalNow -Seconds), $HostName, $workspace) + [Environment]::NewLine, $utf8)
$outputFrom = @([IO.File]::ReadAllLines($output)).Count

# Every record the watchman writes, and the message of the error that ends it, is appended to the
# output file as UTF-8 text.
$quotedScript = $watchman.Replace("'", "''")
$quotedProject = $projectPath.Replace("'", "''")
$quotedOutput = $output.Replace("'", "''")
$quotedRun = $run.Replace("'", "''")
$command = "`$utf8 = New-Object Text.UTF8Encoding(`$false); " +
"try { & '$quotedScript' -Project '$quotedProject' -HostName '$HostName' -Run '$quotedRun' *>&1 | " +
"ForEach-Object { [IO.File]::AppendAllText('$quotedOutput', [string]`$_ + [Environment]::NewLine, `$utf8) } } " +
"catch { [IO.File]::AppendAllText('$quotedOutput', `$_.Exception.Message + [Environment]::NewLine, `$utf8); exit 1 }; " +
"exit `$LASTEXITCODE"
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($command))
$arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand $encoded"
$process = Start-Process -FilePath 'powershell.exe' -ArgumentList $arguments `
    -WindowStyle Hidden -PassThru -ErrorAction Stop

function Stop-NSUnarmedWatchman {
    param([Parameter(Mandatory = $true)][string]$Reason)
    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
    $said = @([IO.File]::ReadAllLines($output) | Select-Object -Skip $outputFrom)
    throw (@("start-watchman: $Reason") + $said + @("start-watchman: the full output is in $output")) -join [Environment]::NewLine
}

function Test-NSArmedLine {
    if (-not (Test-Path -LiteralPath $log -PathType Leaf)) { return $false }
    $bytes = [IO.File]::ReadAllBytes($log)
    if ($bytes.Length -le $logFrom) { return $false }
    $text = $utf8.GetString($bytes, [int]$logFrom, $bytes.Length - [int]$logFrom)
    return ($text -cmatch 'watchman \([^)]*\) armed')
}

$processStart = Get-NSProcessStart $process.Id
if ([string]::IsNullOrEmpty($processStart)) {
    Stop-NSUnarmedWatchman 'watchman process identity was unavailable during startup'
}

$ready = $false
for ($attempt = 0; $attempt -lt 300; $attempt++) {
    $process.Refresh()
    if ($process.HasExited) {
        Stop-NSUnarmedWatchman "the watchman exited before it armed (code $($process.ExitCode))"
    }
    $owner = Read-NSWatchmanPidFile $marker
    if ($owner.Pid -eq [string]$process.Id -and $owner.Start -eq $processStart -and (Test-NSArmedLine)) {
        $ready = $true
        break
    }
    Start-Sleep -Milliseconds 50
}
if (-not $ready) {
    Stop-NSUnarmedWatchman 'the watchman did not arm within 15 seconds and was stopped'
}

"watchman started (pid $($process.Id))"
