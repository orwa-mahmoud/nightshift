# ns remote-control on the Windows runtime: reads, and with -On sets, remoteControlAtStartup in the
# owner's Claude Code user settings, keeping every other byte.
# Run: pwsh -File tests/windows/remote-control-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$verb = Join-Path $repository 'plugins/nightshift/runtime/windows/remote-control.ps1'
$failures = New-Object 'System.Collections.Generic.List[string]'
$savedConfig = $env:CLAUDE_CONFIG_DIR
$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-rc-' + [guid]::NewGuid().ToString('N'))
$utf8 = New-Object Text.UTF8Encoding($false)

function Expect-Equal {
    param($Expected, $Actual, [string]$Message)
    if ([string]$Expected -cne [string]$Actual) {
        $failures.Add("$Message (expected '$Expected', got '$Actual')")
        Write-Host "FAIL: $Message"
    }
}

function Invoke-NSRemoteControl {
    param([switch]$On)
    $arguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $verb)
    if ($On) { $arguments += '-On' }
    $output = & (Get-Process -Id $PID).Path @arguments 2>&1
    return [pscustomobject]@{ Code = $LASTEXITCODE; Lines = @($output | ForEach-Object { [string]$_ }) }
}

try {
    $config = Join-Path $root 'config'
    [void](New-Item -ItemType Directory -Path $config -Force)
    $env:CLAUDE_CONFIG_DIR = $config
    $file = Join-Path $config 'settings.json'

    [IO.File]::WriteAllText($file, "{`"theme`": `"dark`"}`n", $utf8)
    $result = Invoke-NSRemoteControl
    Expect-Equal 0 $result.Code 'reading exits 0'
    Expect-Equal "ok remote-control off $file" $result.Lines[0] 'reading reports off'
    Expect-Equal "{`"theme`": `"dark`"}`n" ([IO.File]::ReadAllText($file)) 'reading changes nothing'

    [IO.File]::WriteAllText($file, "{`n  `"theme`": `"dark`"`n}`n", $utf8)
    $result = Invoke-NSRemoteControl -On
    Expect-Equal 0 $result.Code 'setting exits 0'
    Expect-Equal "{`n  `"remoteControlAtStartup`": true,`n  `"theme`": `"dark`"`n}`n" ([IO.File]::ReadAllText($file)) 'the key goes first and the rest stays'

    [IO.File]::WriteAllText($file, "{`"a`": 1, `"remoteControlAtStartup`" : false, `"b`": `"false`"}`n", $utf8)
    [void](Invoke-NSRemoteControl -On)
    Expect-Equal "{`"a`": 1, `"remoteControlAtStartup`" : true, `"b`": `"false`"}`n" ([IO.File]::ReadAllText($file)) 'a false flips in place'

    [IO.File]::WriteAllText($file, "{}`n", $utf8)
    [void](Invoke-NSRemoteControl -On)
    Expect-Equal "{`n  `"remoteControlAtStartup`": true`n}`n" ([IO.File]::ReadAllText($file)) 'an empty object is filled'

    Remove-Item -LiteralPath $file -Force
    [void](Invoke-NSRemoteControl -On)
    Expect-Equal "{`n  `"remoteControlAtStartup`": true`n}`n" ([IO.File]::ReadAllText($file)) 'a missing file is created'

    $result = Invoke-NSRemoteControl -On
    Expect-Equal "ok remote-control on $file" $result.Lines[0] 'an existing true is reported, not rewritten'

    [IO.File]::WriteAllBytes($file, [byte[]](@(0xEF, 0xBB, 0xBF) + $utf8.GetBytes("{`"x`": 1}`n")))
    [void](Invoke-NSRemoteControl -On)
    $bytes = [IO.File]::ReadAllBytes($file)
    Expect-Equal 'EF-BB-BF' ([BitConverter]::ToString($bytes, 0, 3)) 'a byte order mark is kept'

    foreach ($text in @("{`"a`":`n", "[1]`n", "{`"remoteControlAtStartup`": `"yes`"}`n")) {
        [IO.File]::WriteAllText($file, $text, $utf8)
        $result = Invoke-NSRemoteControl -On
        Expect-Equal 2 $result.Code "a file that cannot be used is refused: $text"
        Expect-Equal $text ([IO.File]::ReadAllText($file)) "a refused file is left as it was: $text"
        Expect-Equal $true ($result.Lines[1] -clike '*Enable Remote Control for all sessions*') "the refusal names the toggle: $text"
    }
}
finally {
    if ($null -eq $savedConfig) { Remove-Item Env:CLAUDE_CONFIG_DIR -ErrorAction SilentlyContinue }
    else { $env:CLAUDE_CONFIG_DIR = $savedConfig }
    if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue }
}

if ($failures.Count -gt 0) {
    Write-Host ($failures.Count.ToString() + ' failed')
    exit 1
}
Write-Host 'ok'
exit 0
