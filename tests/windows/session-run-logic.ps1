# A conversation stays on the run its session record names only while that run is armed and has
# not ended. Once the run has ended, selection falls through to the one armed run no session has
# bound yet, and the finished run's record is left as it is.
# Run: pwsh -File tests/windows/session-run-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$record = "this-session`n/tmp/t.jsonl`n`nstart`nclaude`n"

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function New-Site {
    param([Parameter(Mandatory = $true)][string]$Name)
    $ns = [IO.Path]::Combine($root, $Name, '.nightshift')
    [void][IO.Directory]::CreateDirectory($ns)
    [IO.File]::WriteAllText([IO.Path]::Combine($ns, 'state-version'), "3`n", $utf8)
    return $ns
}

function New-RunDir {
    param([Parameter(Mandatory = $true)][string]$Ns, [Parameter(Mandatory = $true)][string]$Name)
    $dir = [IO.Path]::Combine($Ns, 'runs', $Name, 'run')
    [void][IO.Directory]::CreateDirectory($dir)
    return $dir
}

function Add-Armed {
    param([Parameter(Mandatory = $true)][string]$Ns, [Parameter(Mandatory = $true)][string]$Name)
    $dir = New-RunDir $Ns $Name
    [IO.File]::WriteAllText([IO.Path]::Combine($dir, '.shift-armed'), '', $utf8)
}

function Add-Session {
    param([Parameter(Mandatory = $true)][string]$Ns, [Parameter(Mandatory = $true)][string]$Name)
    $dir = New-RunDir $Ns $Name
    [IO.File]::WriteAllText([IO.Path]::Combine($dir, '.shift-session'), $record, $utf8)
    return [IO.Path]::Combine($dir, '.shift-session')
}

function Select-Run {
    param([Parameter(Mandatory = $true)][string]$Ns)
    Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue
    Select-NSSessionRun $Ns 'this-session'
    return [string]$env:NIGHTSHIFT_RUN
}

$savedRun = $env:NIGHTSHIFT_RUN
$root = [IO.Path]::Combine([IO.Path]::GetTempPath(), ('ns-session-run-' + [guid]::NewGuid().ToString('N')))
try {
    $finished = New-Site 'finished-next'
    $oldSession = Add-Session $finished 'old'
    [IO.File]::WriteAllText([IO.Path]::Combine($finished, 'runs', 'old', 'run', '.ended'), "shiftId=done`n", $utf8)
    Add-Armed $finished 'new'
    $before = [IO.File]::ReadAllText($oldSession)
    Expect-True ((Select-Run $finished) -ceq 'new') 'a finished run gives the conversation to the newly armed run'
    Expect-True ([IO.File]::ReadAllText($oldSession) -ceq $before) 'the finished run keeps its session record'
    Expect-True (-not [IO.File]::Exists([IO.Path]::Combine($finished, 'runs', 'new', 'run', '.shift-session'))) `
        'the newly armed run is selected, not bound, by selection alone'

    $endedArmed = New-Site 'ended-still-armed'
    Add-Session $endedArmed 'old'
    [IO.File]::WriteAllText([IO.Path]::Combine($endedArmed, 'runs', 'old', 'run', '.shift-armed'), '', $utf8)
    [IO.File]::WriteAllText([IO.Path]::Combine($endedArmed, 'runs', 'old', 'run', '.ended'), "shiftId=done`n", $utf8)
    Add-Armed $endedArmed 'new'
    Expect-True ((Select-Run $endedArmed) -ceq 'new') 'an ended run that is still armed is not the conversation''s run'

    $live = New-Site 'still-armed'
    Add-Session $live 'old'
    [IO.File]::WriteAllText([IO.Path]::Combine($live, 'runs', 'old', 'run', '.shift-armed'), '', $utf8)
    Add-Armed $live 'new'
    Expect-True ((Select-Run $live) -ceq 'old') 'a run that is still armed keeps the conversation'
}
finally {
    if ($null -eq $savedRun) { Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue }
    else { $env:NIGHTSHIFT_RUN = $savedRun }
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "session-run-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'session-run-logic passed'
exit 0
