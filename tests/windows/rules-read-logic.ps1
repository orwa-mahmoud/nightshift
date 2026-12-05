# Native Windows refuses a settings file for the same reason the POSIX reader does.
# Run on macOS or Windows: pwsh -File tests/windows/rules-read-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$plugin = Join-Path $repository 'plugins/nightshift'
$lib = Join-Path $plugin 'lib/lib.sh'
$template = Join-Path $plugin 'config/nightshift-rules-template.json'
Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$haveBash = $null -ne (Get-Command bash -ErrorAction SilentlyContinue)

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Write-Text {
    param([string]$Path, [string]$Text)
    $parent = Split-Path -Parent $Path
    if (-not [IO.Directory]::Exists($parent)) { $null = New-Item -ItemType Directory -Path $parent -Force }
    [IO.File]::WriteAllText($Path, $Text, $utf8)
}

# Get-PosixReason <file> - the reason ns_rules_load prints, '' when the file is accepted, $null
# when bash is not on this machine.
function Get-PosixReason {
    param([string]$File)
    if (-not $haveBash) { return $null }
    $env:NS_LIB = $lib
    $env:NS_FILE = $File
    # A file, not bash -c. Windows PowerShell 5.1 strips quotes inside a native
    # argument, so printf would run unquoted and the reason would lose its spaces.
    $script = Join-Path ([IO.Path]::GetTempPath()) ('ns-rules-posix-' + [guid]::NewGuid().ToString('N') + '.sh')
    $text = '. "$NS_LIB"; ns_rules_load "$NS_FILE" && exit 0; printf "%s" "$NS_RULES_ERR"; exit 1' + "`n"
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        [IO.File]::WriteAllText($script, $text, $utf8)
        $out = & bash $script
        $code = $LASTEXITCODE
    }
    finally {
        $ErrorActionPreference = $previous
        Remove-Item -LiteralPath $script -Force -ErrorAction SilentlyContinue
    }
    if ($code -eq 0) { return '' }
    if ($null -eq $out) { return '' }
    return ((@($out) | ForEach-Object { [string]$_ }) -join "`n").TrimEnd()
}

function Expect-Reason {
    param([string]$Path, [string]$Reason, [string]$Label)
    $got = Get-NSRulesTextProblem $Path
    Expect-True ($got -ceq $Reason) "$Label text (expected '$Reason', got '$got')"
    $posix = Get-PosixReason $Path
    if ($null -ne $posix) {
        Expect-True ($posix -ceq $Reason) "$Label posix (expected '$Reason', got '$posix')"
        Expect-True ($got -ceq $posix) "$Label readers disagree (windows '$got', posix '$posix')"
    }
}

$dir = Join-Path ([IO.Path]::GetTempPath()) ('ns-rules-read-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $dir -Force
try {
    $cases = @(
        @{ Name = 'empty'; Text = ''; Reason = 'empty document' },
        @{ Name = 'blank'; Text = "   `n"; Reason = 'empty document' },
        @{ Name = 'array'; Text = "[1]`n"; Reason = 'not a JSON object' },
        @{ Name = 'broken'; Text = "{not json`n"; Reason = 'not a JSON object' },
        @{ Name = 'comma-eof'; Text = "{ `"a`": 1,`n"; Reason = 'not a JSON object' },
        @{ Name = 'truncated'; Text = "{ `"a`": 1`n"; Reason = 'truncated JSON' },
        @{ Name = 'missing-value'; Text = "{ `"a`":`n"; Reason = 'unknown type' },
        @{ Name = 'trailing'; Text = "{ `"watchMinutes`": 10, }`n"; Reason = 'trailing comma' },
        @{ Name = 'trailing-array'; Text = "{ `"a`": [`"x`",] }`n"; Reason = 'trailing comma' },
        @{ Name = 'comment-slash'; Text = "{ `"watchMinutes`": 10 }`n// comment`n"; Reason = 'comment' },
        @{ Name = 'comment-hash'; Text = "{ `"watchMinutes`": 10 }`n# note`n"; Reason = 'comment' },
        @{ Name = 'comment-block'; Text = "{ `"watchMinutes`": 10 /* c */ }`n"; Reason = 'comment' },
        @{ Name = 'null-top'; Text = "{ `"watchMinutes`": null }`n"; Reason = 'unknown type' },
        @{ Name = 'float'; Text = "{ `"watchMinutes`": 1.5 }`n"; Reason = 'unknown type' },
        @{ Name = 'exponent'; Text = "{ `"watchMinutes`": 1e2 }`n"; Reason = 'unknown type' },
        @{ Name = 'leading-zero'; Text = "{ `"watchMinutes`": 01 }`n"; Reason = 'unknown type' },
        @{ Name = 'negative-top'; Text = "{ `"watchMinutes`": -1 }`n"; Reason = 'unknown type' },
        @{ Name = 'bad-escape'; Text = '{ "a": "\q" }' + "`n"; Reason = 'invalid string' },
        @{ Name = 'short-unicode'; Text = '{ "a": "\u12" }' + "`n"; Reason = 'invalid string' },
        @{ Name = 'bad-unicode'; Text = '{ "a": "\u12GG" }' + "`n"; Reason = 'invalid string' },
        @{ Name = 'unterminated'; Text = '{ "a": "oops }' + "`n"; Reason = 'invalid string' },
        @{ Name = 'raw-newline'; Text = '{ "a": "' + "`n" + '" }' + "`n"; Reason = 'invalid string' },
        @{ Name = 'list-number'; Text = '{ "a": [1] }' + "`n"; Reason = 'unknown type' },
        @{ Name = 'list-nested'; Text = '{ "handoff": { "sections": [["nested"]] } }' + "`n"; Reason = 'unknown type' },
        @{ Name = 'nul'; Text = '{ "shift": { "hours": nul } }' + "`n"; Reason = 'unknown type' },
        @{ Name = 'elevation-string'; Text = '{ "elevation": { "sudo": "deny" } }' + "`n"; Reason = 'unexpected nesting' },
        @{ Name = 'deep-view'; Text = '{ "handoff": { "view": { "nested": "deeper" } } }' + "`n"; Reason = 'unexpected nesting' },
        @{ Name = 'negative-hours'; Text = '{ "shift": { "hours": -1 } }' + "`n"; Reason = 'unexpected nesting' },
        @{ Name = 'unknown-object'; Text = '{ "foo": { "a": 1 } }' + "`n"; Reason = 'unexpected nesting' },
        @{ Name = 'tool-number'; Text = '{ "toolDeny": { "Ask": 1 } }' + "`n"; Reason = 'unexpected nesting' },
        @{ Name = 'retention-string'; Text = '{ "retention": { "runtimeLogDays": "1" } }' + "`n"; Reason = 'unexpected nesting' },
        @{ Name = 'evidence-deep'; Text = '{ "receipts": { "evidence": { "fileMap": { "x": "y" } } } }' + "`n"; Reason = 'unexpected nesting' },
        @{ Name = 'tab-key'; Text = '{ "a\tb": 1 }' + "`n"; Reason = 'unexpected nesting' },
        @{ Name = 'two-documents'; Text = '{}{}' + "`n"; Reason = 'unexpected nesting' },
        @{ Name = 'empty-object'; Text = '{ }' + "`n"; Reason = '' },
        @{ Name = 'null-hours'; Text = '{ "shift": { "hours": null } }' + "`n"; Reason = '' },
        @{ Name = 'bools'; Text = '{ "watchAfterUsageLimit": true, "baselineGates": false }' + "`n"; Reason = '' },
        @{ Name = 'string-list'; Text = '{ "shift": { "copyIn": ["a", "b"] } }' + "`n"; Reason = '' },
        @{ Name = 'escaped-slash'; Text = '{ "a": "\/" }' + "`n"; Reason = '' },
        @{ Name = 'comment-in-string'; Text = '{ "a": "not // a comment" }' + "`n"; Reason = '' },
        @{ Name = 'unicode-letter'; Text = '{ "a": "\u0041" }' + "`n"; Reason = '' },
        @{ Name = 'crlf'; Text = "{ `"a`": 1 }`r`n"; Reason = '' },
        @{ Name = 'evidence'; Text = '{ "receipts": { "enabled": true, "evidence": { "fileMap": "off" } } }' + "`n"; Reason = '' },
        @{ Name = 'catalogs'; Text = '{ "catalogs": { "shifts": { "paths": ["a"], "template": "" } } }' + "`n"; Reason = '' },
        @{ Name = 'workers'; Text = '{ "workers": { "helper": { "model": "sonnet", "effort": "high", "fallback": [{ "host": "codex", "model": "gpt" }] } } }' + "`n"; Reason = '' },
        @{ Name = 'workers-string'; Text = '{ "workers": { "helper": { "fallback": ["codex"] } } }' + "`n"; Reason = 'unknown type' },
        @{ Name = 'workers-nested'; Text = '{ "workers": { "helper": { "fallback": [{ "host": { "name": "codex" } }] } } }' + "`n"; Reason = 'unexpected nesting' }
    )
    foreach ($case in $cases) {
        $path = Join-Path $dir ($case.Name + '.json')
        Write-Text $path $case.Text
        Expect-Reason $path $case.Reason $case.Name
    }

    $shipped = Join-Path $dir 'template.json'
    [IO.File]::Copy($template, $shipped, $true)
    Expect-Reason $shipped '' 'template'

    $round = Join-Path $dir 'roundtrip.json'
    $document = Get-Content -Raw -LiteralPath $template | ConvertFrom-Json
    Write-Text $round ($document | ConvertTo-Json -Depth 20)
    Expect-Reason $round '' 'roundtrip'

    # A pattern the guard cannot compile is still the accepted shape. The pattern check names it.
    $patternFile = Join-Path $dir 'pattern.json'
    Write-Text $patternFile ('{ "elevation": { "sudo": { "policy": "deny", "pattern": "(unclosed" } } }' + "`n")
    Expect-Reason $patternFile '' 'bad-pattern-shape'

    $nestWs = Join-Path $dir 'nest-ws'
    Write-Text (Join-Path $nestWs '.nightshift/rules.json') ('{ "elevation": { "sudo": "deny" } }' + "`n")
    $nestLoaded = Get-NSRulesObject $nestWs
    Expect-True ($null -eq $nestLoaded) "a nested value is not loaded as rules ($nestLoaded)"
    Expect-True ((Get-NSRulesLiveProblem) -ceq 'unexpected nesting') "nesting live problem: $(Get-NSRulesLiveProblem)"

    $commentWs = Join-Path $dir 'comment-ws'
    Write-Text (Join-Path $commentWs '.nightshift/rules.json') ("{ `"watchMinutes`": 10 }`n// comment`n")
    $commentLoaded = Get-NSRulesObject $commentWs
    Expect-True ($null -eq $commentLoaded) 'a comment is not loaded as rules'
    Expect-True ((Get-NSRulesLiveProblem) -ceq 'comment') "comment live problem: $(Get-NSRulesLiveProblem)"

    $validWs = Join-Path $dir 'valid-ws'
    $null = New-Item -ItemType Directory -Path (Join-Path $validWs '.nightshift') -Force
    [IO.File]::Copy($template, (Join-Path $validWs '.nightshift/rules.json'), $true)
    $validLoaded = Get-NSRulesObject $validWs
    Expect-True ($null -ne $validLoaded -and [int]$validLoaded.watchMinutes -eq 10) 'the shipped template loads'
    Expect-True ((Get-NSRulesLiveProblem) -ceq '') "a valid file has no live problem: $(Get-NSRulesLiveProblem)"

    $roundWs = Join-Path $dir 'round-ws'
    $null = New-Item -ItemType Directory -Path (Join-Path $roundWs '.nightshift') -Force
    [IO.File]::Copy($round, (Join-Path $roundWs '.nightshift/rules.json'), $true)
    $roundLoaded = Get-NSRulesObject $roundWs
    Expect-True ($null -ne $roundLoaded -and [int]$roundLoaded.watchMinutes -eq 10) 'a PowerShell rewrite of the template loads'
    Expect-True ((Get-NSRulesLiveProblem) -ceq '') "a rewritten file has no live problem: $(Get-NSRulesLiveProblem)"

    $settingsWs = Join-Path $dir 'settings-ws'
    $null = New-Item -ItemType Directory -Path (Join-Path $settingsWs '.nightshift/settings') -Force
    Write-Text (Join-Path $settingsWs '.nightshift/settings/eve.json') ("{ `"watchMinutes`": 10 }`n// comment`n")
    Write-Text (Join-Path $settingsWs '.nightshift/settings/alice.json') ('{ "shift": { "hours": 3 } }' + "`n")
    $eve = Get-NSMemberSettingsProblems $settingsWs 'eve'
    $alice = Get-NSMemberSettingsProblems $settingsWs 'alice'
    $missing = Get-NSMemberSettingsProblems $settingsWs 'missing'
    $badName = Get-NSMemberSettingsProblems $settingsWs '../alice'
    Expect-True ($eve.Count -eq 1 -and $eve[0] -ceq 'settings/eve.json: comment') "member comment: $($eve -join ' | ')"
    Expect-True ($alice.Count -eq 0) 'a valid member file can be selected'
    Expect-True ($missing.Count -eq 1 -and $missing[0] -ceq 'settings/missing.json is not there') "missing member: $($missing -join ' | ')"
    Expect-True ($badName.Count -eq 1 -and $badName[0] -ceq 'the name ../alice is not a settings name: lowercase letters, digits and hyphens') "bad member name: $($badName -join ' | ')"

    # An armed shift keeps the last file that read, and the live fault is the reader's reason.
    $kept = Join-Path $dir 'kept'
    $keptNs = Join-Path $kept '.nightshift'
    $keptRun = Join-Path $keptNs 'runs/alpha/run'
    $null = New-Item -ItemType Directory -Force -Path $keptRun, (Join-Path $keptNs 'runs/alpha/inbox'), (Join-Path $keptNs 'settings')
    Write-Text (Join-Path $keptNs 'state-version') "3`n"
    Write-Text (Join-Path $keptNs 'runs/alpha/punch-list.md') "## Items`n- [ ] **1. first.**`n"
    Write-Text (Join-Path $keptRun '.shift-armed') ''
    [IO.File]::Copy($template, (Join-Path $keptNs 'rules.json'), $true)
    $savedRun = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = 'alpha'
    try {
        $first = Get-NSRulesObject $kept
        Expect-True ($null -ne $first -and [int]$first.watchMinutes -eq 10) 'the first read records the template'
        Expect-True ([IO.File]::Exists((Join-Path $keptRun 'last-rules.json'))) 'the run folder keeps the rules that read'
        Write-Text (Join-Path $keptNs 'rules.json') ("{ `"watchMinutes`": 10, }`n")
        $during = Get-NSRulesObject $kept
        Expect-True ($null -ne $during -and [int]$during.watchMinutes -eq 10) 'a trailing comma keeps the last rules'
        Expect-True ((Get-NSRulesLiveProblem) -ceq 'trailing comma') "armed trailing comma: $(Get-NSRulesLiveProblem)"
        $repaired = [IO.File]::ReadAllText($template).Replace('"watchMinutes": 10', '"watchMinutes": 4')
        Write-Text (Join-Path $keptNs 'rules.json') $repaired
        $again = Get-NSRulesObject $kept
        Expect-True ($null -ne $again -and [int]$again.watchMinutes -eq 4) "a repaired file is what the next read returns: $([string]$again.watchMinutes)"
        Expect-True ((Get-NSRulesLiveProblem) -ceq '') 'a repaired file clears the live problem'

        Write-Text (Join-Path $keptNs 'settings/alice.json') ('{ "shift": { "hours": 3 } }' + "`n")
        Write-Text (Join-Path $keptRun 'member-settings') "alice`n"
        $memberOk = Get-NSRulesObject $kept
        Expect-True ($null -ne $memberOk -and [int]$memberOk.shift.hours -eq 3) 'a member file lays over the team rules'
        Write-Text (Join-Path $keptNs 'settings/alice.json') ('{ "shift": { "hours": 3, } }' + "`n")
        $memberBad = Get-NSRulesObject $kept
        Expect-True ($null -ne $memberBad -and [int]$memberBad.watchMinutes -eq 4) 'a broken member file keeps the last rules'
        Expect-True ((Get-NSRulesLiveProblem) -ceq 'settings/alice.json: trailing comma') "member live problem: $(Get-NSRulesLiveProblem)"
        Write-Text (Join-Path $keptNs 'settings/alice.json') ('{ "shift": { "hours": 3 } }' + "`n")
        Write-Text (Join-Path $keptNs 'runs/alpha/rules.json') ("{ `"watchMinutes`": 0 }`n// no`n")
        $runBad = Get-NSRulesObject $kept
        Expect-True ($null -ne $runBad) 'a broken run file keeps the last rules'
        Expect-True ((Get-NSRulesLiveProblem) -ceq 'runs/alpha/rules.json: comment') "run live problem: $(Get-NSRulesLiveProblem)"
    }
    finally { $env:NIGHTSHIFT_RUN = $savedRun }
}
finally {
    Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
}

if ($failures.Count -gt 0) {
    Write-Host "rules-read-logic failed ($($failures.Count))"
    exit 1
}
Write-Host 'rules-read logic passed'
