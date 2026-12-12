# Portable PowerShell coverage for the layered shift policy on native Windows.
# Run on macOS or Windows: pwsh -File tests/windows/shift-policy-logic.ps1
#
# Covers the frozen 02A interface: the three files, the one resolver and every
# precedence row, exact-plan binding, the armed refusal, the archive, the legacy
# the state-version migration, and the Doctor and support-bundle views.
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$plugin = Join-Path $repository 'plugins/nightshift'
$helper = Join-Path $plugin 'runtime/windows/shift-policy.ps1'
$doctor = Join-Path $plugin 'runtime/windows/doctor.ps1'
$exportSupport = Join-Path $plugin 'runtime/windows/export-support.ps1'
$migrateState = Join-Path $plugin 'runtime/windows/migrate-state.ps1'
$rulesTemplate = Join-Path $plugin 'config/nightshift-rules-template.json'
$hostExecutable = (Get-Process -Id $PID).Path
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)

Import-Module (Join-Path $plugin 'lib/Nightshift.psm1') -Force -DisableNameChecking

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function Expect-Equal {
    param($Expected, $Actual, [string]$Message)
    Expect-True (([string]$Expected) -ceq ([string]$Actual)) "$Message (expected '$Expected', got '$Actual')"
}

function Set-ProcessArguments {
    # Windows PowerShell 5.1 runs on .NET Framework, whose ProcessStartInfo has
    # no ArgumentList. Quote into Arguments there, the way CommandLineToArgvW
    # reads it back.
    param(
        [Parameter(Mandatory = $true)]$StartInfo,
        [Parameter(Mandatory = $true)][string[]]$Arguments
    )
    if ($null -ne $StartInfo.PSObject.Properties['ArgumentList']) {
        foreach ($argument in $Arguments) { $null = $StartInfo.ArgumentList.Add($argument) }
        return
    }
    $quoted = New-Object Collections.Generic.List[string]
    foreach ($argument in $Arguments) {
        $escaped = $argument -replace '(\\*)"', '$1$1\"'
        $escaped = $escaped -replace '(\\+)$', '$1$1'
        $quoted.Add('"' + $escaped + '"')
    }
    $StartInfo.Arguments = ($quoted -join ' ')
}

function Invoke-ProcessBytes {
    # Raw bytes, never PowerShell's native-command pipeline: the LF-only,
    # BOM-free, ASCII-only guarantees are byte claims and must be read as bytes.
    param(
        [Parameter(Mandatory = $true)][string]$FileName,
        [Parameter(Mandatory = $true)][string[]]$Arguments
    )
    $psi = [Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $FileName
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    Set-ProcessArguments -StartInfo $psi -Arguments $Arguments
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $psi
    $null = $process.Start()
    $outStream = New-Object IO.MemoryStream
    $errStream = New-Object IO.MemoryStream
    $outTask = $process.StandardOutput.BaseStream.CopyToAsync($outStream)
    $errTask = $process.StandardError.BaseStream.CopyToAsync($errStream)
    $process.WaitForExit()
    $null = $outTask.GetAwaiter().GetResult()
    $null = $errTask.GetAwaiter().GetResult()
    $outBytes = $outStream.ToArray()
    return [pscustomobject]@{
        ExitCode    = $process.ExitCode
        StdoutBytes = $outBytes
        StdoutText  = [Text.Encoding]::UTF8.GetString($outBytes)
        StderrText  = [Text.Encoding]::UTF8.GetString($errStream.ToArray())
    }
}

function Invoke-Helper {
    param([Parameter(Mandatory = $true)][string[]]$Arguments)
    $psArgs = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $helper) + $Arguments
    return Invoke-ProcessBytes -FileName $hostExecutable -Arguments $psArgs
}

function Invoke-Script {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string[]]$Arguments)
    $psArgs = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $Path) + $Arguments
    return Invoke-ProcessBytes -FileName $hostExecutable -Arguments $psArgs
}

function Test-NSNoCarriageReturn {
    param([byte[]]$Bytes)
    foreach ($byte in $Bytes) { if ($byte -eq 13) { return $false } }
    return $true
}

function Test-NSSingleTrailingNewline {
    param([byte[]]$Bytes)
    if ($Bytes.Length -lt 2) { return $false }
    return ($Bytes[$Bytes.Length - 1] -eq 10 -and $Bytes[$Bytes.Length - 2] -ne 10)
}

function Test-NSAsciiOnly {
    param([byte[]]$Bytes)
    foreach ($byte in $Bytes) { if ($byte -gt 127) { return $false } }
    return $true
}

function Test-NSHasBom {
    param([byte[]]$Bytes)
    if ($Bytes.Length -lt 3) { return $false }
    return ($Bytes[0] -eq 0xEF -and $Bytes[1] -eq 0xBB -and $Bytes[2] -eq 0xBF)
}

function Test-NSKeysSorted {
    param([string]$Json)
    $names = [regex]::Matches($Json, '"([^"]+)":') | ForEach-Object { $_.Groups[1].Value }
    $settingsAt = $Json.IndexOf('"settings":{', [StringComparison]::Ordinal)
    if ($settingsAt -lt 0) { return $false }
    $sorted = $true
    $previous = ''
    foreach ($name in $names) {
        if ($name -ceq 'schemaVersion' -or $name -ceq 'settings') { continue }
        if ($name -ceq 'value' -or $name -ceq 'source' -or $name -ceq 'expiry') { continue }
        if ($previous.Length -gt 0 -and [string]::CompareOrdinal($previous, $name) -ge 0) { $sorted = $false }
        $previous = $name
    }
    return $sorted
}

function New-PolicyProject {
    # -Guarded sets every elevation category to deny, the owner who guards them, so the allowance
    # rows have a deny to lift.
    param([Parameter(Mandatory = $true)][string]$Path, [switch]$Guarded)
    $ns = Join-Path $Path '.nightshift'
    $null = New-Item -ItemType Directory -Path $ns -Force
    Copy-Item -LiteralPath $rulesTemplate -Destination (Join-Path $ns 'rules.json')
    if ($Guarded) {
        $guardedRules = ConvertFrom-NSJsonText ([IO.File]::ReadAllText((Join-Path $ns 'rules.json'), $utf8))
        foreach ($category in @($guardedRules['elevation'].Keys)) {
            $guardedRules['elevation'][$category]['policy'] = 'deny'
        }
        Write-JsonFile (Join-Path $ns 'rules.json') $guardedRules
    }
    return $ns
}

function Write-JsonFile {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)]$Document)
    [IO.File]::WriteAllText($Path, (ConvertTo-NSCanonicalJson $Document), $utf8)
}

function New-Policy {
    param(
        [string]$ShiftId = '0123456789abcdef',
        [string]$VerificationLevel = 'final',
        [string]$ToolingPolicy = 'existing-tools',
        $DeadlineEpoch = $null,
        $Allowances = @()
    )
    $policy = New-NSOrdinalMap
    $policy['schemaVersion'] = 1
    $policy['shiftId'] = $ShiftId
    $policy['createdAt'] = '2026-09-02T00:00:00Z'
    $policy['source'] = 'composition'
    $policy['deadlineEpoch'] = $DeadlineEpoch
    $policy['verificationLevel'] = $VerificationLevel
    $policy['toolingPolicy'] = $ToolingPolicy
    $policy['allowances'] = $Allowances
    return $policy
}

function New-Allowance {
    param(
        [Parameter(Mandatory = $true)][string]$Category,
        [Parameter(Mandatory = $true)][string]$Scope,
        [Parameter(Mandatory = $true)][string]$Provenance,
        $Plan = $null
    )
    $allowance = New-NSOrdinalMap
    $allowance['category'] = $Category
    $allowance['scope'] = $Scope
    $allowance['provenance'] = $Provenance
    if ($null -ne $Plan) { $allowance['plan'] = $Plan }
    return $allowance
}

function New-Plan {
    param(
        [Parameter(Mandatory = $true)][string[]]$Commands,
        [Parameter(Mandatory = $true)][string]$WorkTarget,
        [Parameter(Mandatory = $true)][string]$ShiftId,
        [AllowEmptyString()][string]$Digest = '',
        [AllowEmptyString()][string]$Expiry = ''
    )
    $plan = New-NSOrdinalMap
    $plan['commands'] = $Commands
    $plan['workTarget'] = $WorkTarget
    if ($Expiry -ceq 'none') {
        $plan['expiry'] = $null
    }
    elseif (-not [string]::IsNullOrEmpty($Expiry)) {
        $plan['expiry'] = [long]$Expiry
    }
    if ([string]::IsNullOrEmpty($Digest)) {
        $plan['digest'] = Get-NSPolicyPlanDigest -Commands $Commands -WorkTarget $WorkTarget -ShiftId $ShiftId
    }
    else {
        $plan['digest'] = $Digest
    }
    return $plan
}

function Get-SettingLine {
    param([Parameter(Mandatory = $true)][string]$Table, [Parameter(Mandatory = $true)][string]$Name)
    foreach ($line in ($Table -split "`n")) {
        if ($line.StartsWith($Name + '=', [StringComparison]::Ordinal)) { return $line }
    }
    return ''
}

$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-shift-policy-logic-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force
try {
    # === 1. the resolved view on a scaffolded project ===
    $base = Join-Path $root 'base'
    $baseNs = New-PolicyProject $base
    $resolveRun = Invoke-Helper @('-Project', $base, '-Command', 'resolve')
    Expect-Equal 0 $resolveRun.ExitCode "resolve exits 0 ($($resolveRun.StderrText))"
    Expect-True (Test-NSNoCarriageReturn $resolveRun.StdoutBytes) 'the resolved JSON is LF-only'
    Expect-True (Test-NSSingleTrailingNewline $resolveRun.StdoutBytes) 'the resolved JSON ends with one newline'
    Expect-True (-not (Test-NSHasBom $resolveRun.StdoutBytes)) 'the resolved JSON has no BOM'
    Expect-True (Test-NSAsciiOnly $resolveRun.StdoutBytes) 'the resolved JSON is ASCII only'
    $resolveJson = $resolveRun.StdoutText.TrimEnd("`n")
    Expect-True (Test-NSKeysSorted $resolveJson) 'the resolved JSON sorts its keys ordinally'
    Expect-True $resolveJson.StartsWith('{"schemaVersion":1,"settings":{', [StringComparison]::Ordinal) `
        "the resolved JSON is the frozen shape (got $resolveJson)"
    foreach ($name in @('deadlineEpoch', 'elevation.containers', 'elevation.daemons',
            'elevation.external-services', 'elevation.global-packages', 'elevation.sudo',
            'expectedEmail', 'forbiddenCommands', 'neverCommitPatterns', 'protectedDirs',
            'stallMax', 'toolingPolicy', 'verificationLevel', 'watchMinutes')) {
        Expect-True $resolveJson.Contains('"' + $name + '":{') "the resolved view reports $name"
    }

    $tableRun = Invoke-Helper @('-Project', $base, '-Command', 'resolve', '-Table')
    Expect-Equal 0 $tableRun.ExitCode 'resolve -Table exits 0'
    $table = $tableRun.StdoutText.TrimEnd("`n")
    # The two renderings are one view: a setting in the JSON is a line in the table and the
    # reverse, so neither can grow a row the other does not have.
    $tableNames = @($table -split "`n" | ForEach-Object { ($_ -split '=', 2)[0] })
    $jsonNames = @([Text.RegularExpressions.Regex]::Matches($resolveJson, '"([^"]+)":\{') |
            ForEach-Object { $_.Groups[1].Value } | Where-Object { $_ -cne 'settings' })
    Expect-Equal ($jsonNames -join ',') ($tableNames -join ',') 'the table prints one line per setting'
    Expect-Equal 'deadlineEpoch=null (built-in, -)' (Get-SettingLine $table 'deadlineEpoch') `
        'an absent deadline reports null, the way the POSIX table does'
    Expect-Equal 'verificationLevel=none (built-in, -)' (Get-SettingLine $table 'verificationLevel') `
        'without a policy the verification level is the built-in default'
    Expect-Equal 'toolingPolicy=auto-add (built-in, -)' (Get-SettingLine $table 'toolingPolicy') `
        'without a policy the tooling policy is the built-in auto-add'

    # Row: a key the owner wrote is sourced to rules even when its value is empty.
    Expect-Equal 'expectedEmail= (rules, permanent)' (Get-SettingLine $table 'expectedEmail') `
        'a present rules key is sourced to rules'
    Expect-Equal 'watchMinutes=10 (rules, permanent)' (Get-SettingLine $table 'watchMinutes') `
        'watchMinutes comes from rules.json'

    # === 2. precedence row 2: built-in allow, rules allow, rules deny, one-shift allow ===
    foreach ($category in @('sudo', 'containers', 'global-packages', 'daemons', 'external-services')) {
        Expect-Equal "elevation.$category=allow (rules, permanent)" (Get-SettingLine $table "elevation.$category") `
            "the shipped template allows $category and says so as an owner decision"
        Expect-True ((Get-NSElevationPattern $base $category).Length -gt 0) `
            "the shipped template carries a $category pattern"
    }

    # A workspace whose rules.json names no elevation at all falls to the built-in.
    $noElevation = Join-Path $root 'no-elevation'
    $noElevationNs = New-PolicyProject $noElevation
    $strippedRules = ConvertFrom-NSJsonText ([IO.File]::ReadAllText((Join-Path $noElevationNs 'rules.json'), $utf8))
    $strippedRules.Remove('elevation')
    Write-JsonFile (Join-Path $noElevationNs 'rules.json') $strippedRules
    $noElevationTable = (Invoke-Helper @('-Project', $noElevation, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    foreach ($category in @('sudo', 'containers', 'global-packages', 'daemons', 'external-services')) {
        Expect-Equal "elevation.$category=allow (built-in, -)" (Get-SettingLine $noElevationTable "elevation.$category") `
            "$category is allowed by default when rules.json names no elevation"
    }
    Expect-True ((Get-NSElevationPattern $noElevation 'sudo').Contains('sudo|d[o]as')) `
        'a workspace with no elevation object still gets the shipped patterns'
    $templateElevation = (ConvertFrom-NSJsonText ([IO.File]::ReadAllText($rulesTemplate, $utf8)))['elevation']
    foreach ($category in @('sudo', 'containers', 'global-packages', 'daemons', 'external-services')) {
        Expect-Equal $templateElevation[$category]['pattern'] (Get-NSElevationPattern $noElevation $category) `
            "the built-in $category pattern is the template's, character for character"
    }

    $rulesAllow = Join-Path $root 'rules-deny'
    $rulesAllowNs = New-PolicyProject $rulesAllow
    $rules = ConvertFrom-NSJsonText ([IO.File]::ReadAllText((Join-Path $rulesAllowNs 'rules.json'), $utf8))
    $elevation = New-NSOrdinalMap
    $containers = New-NSOrdinalMap
    $containers['policy'] = 'deny'
    $containers['pattern'] = '(^|[;&|(]|[[:space:]])(docker|podman)([[:space:]]|$)'
    $elevation['containers'] = $containers
    $rules['elevation'] = $elevation
    Write-JsonFile (Join-Path $rulesAllowNs 'rules.json') $rules
    $rulesTable = (Invoke-Helper @('-Project', $rulesAllow, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'elevation.containers=deny (rules, permanent)' (Get-SettingLine $rulesTable 'elevation.containers') `
        'a rules.elevation deny guards the category permanently'
    Expect-Equal 'elevation.sudo=allow (built-in, -)' (Get-SettingLine $rulesTable 'elevation.sudo') `
        'a category dropped from rules.elevation falls back to the built-in allow'
    Expect-Equal '(^|[;&|(]|[[:space:]])(docker|podman)([[:space:]]|$)' (Get-NSElevationPattern $rulesAllow 'containers') `
        'the owner pattern replaces the shipped one'
    Expect-True ((Get-NSElevationPattern $rulesAllow 'sudo').Contains('sudo|d[o]as')) `
        'a missing category falls back to the shipped pattern'

    $oneShift = Join-Path $root 'one-shift'
    $oneShiftNs = New-PolicyProject $oneShift -Guarded
    Write-JsonFile (Join-Path $oneShiftNs 'shift-policy.json') `
    (New-Policy -VerificationLevel 'per-item' -ToolingPolicy 'auto-add' -DeadlineEpoch 1788000000 `
            -Allowances @((New-Allowance -Category 'containers' -Scope 'category' -Provenance 'one-shift')))
    $oneShiftTable = (Invoke-Helper @('-Project', $oneShift, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'elevation.containers=allow (one-shift, shift)' (Get-SettingLine $oneShiftTable 'elevation.containers') `
        'a one-shift allowance alone lifts the deny for tonight'
    Expect-Equal 'verificationLevel=per-item (one-shift, shift)' (Get-SettingLine $oneShiftTable 'verificationLevel') `
        'the policy owns the verification level'
    Expect-Equal 'toolingPolicy=auto-add (one-shift, shift)' (Get-SettingLine $oneShiftTable 'toolingPolicy') `
        'the policy owns the tooling policy'
    Expect-Equal 'deadlineEpoch=1788000000 (one-shift, shift)' (Get-SettingLine $oneShiftTable 'deadlineEpoch') `
        'the policy owns the deadline'

    $rulesProvenance = Join-Path $root 'rules-provenance'
    $rulesProvenanceNs = New-PolicyProject $rulesProvenance
    Write-JsonFile (Join-Path $rulesProvenanceNs 'shift-policy.json') `
    (New-Policy -Allowances @((New-Allowance -Category 'daemons' -Scope 'category' -Provenance 'rules')))
    $provenanceTable = (Invoke-Helper @('-Project', $rulesProvenance, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'elevation.daemons=allow (rules, permanent)' (Get-SettingLine $provenanceTable 'elevation.daemons') `
        'an allowance carrying rules provenance reports rules and permanent'

    # === 3. precedence row 1: no allowance lifts a protected boundary ===
    $protectedProject = Join-Path $root 'protected'
    $protectedNs = New-PolicyProject $protectedProject -Guarded
    $protectedRules = ConvertFrom-NSJsonText ([IO.File]::ReadAllText((Join-Path $protectedNs 'rules.json'), $utf8))
    $protectedRules['protectedDirs'] = '.github infra'
    $protectedRules['neverCommitPatterns'] = 'BEGIN OPENSSH PRIVATE KEY'
    $protectedRules['expectedEmail'] = 'owner@example.invalid'
    Write-JsonFile (Join-Path $protectedNs 'rules.json') $protectedRules
    Write-JsonFile (Join-Path $protectedNs 'shift-policy.json') `
    (New-Policy -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'category' -Provenance 'one-shift'),
            (New-Allowance -Category 'containers' -Scope 'category' -Provenance 'one-shift')))
    $protectedTable = (Invoke-Helper @('-Project', $protectedProject, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'protectedDirs=.github infra (rules, permanent)' (Get-SettingLine $protectedTable 'protectedDirs') `
        'protected paths stay rules-only under a category allowance'
    Expect-Equal 'neverCommitPatterns=BEGIN OPENSSH PRIVATE KEY (rules, permanent)' (Get-SettingLine $protectedTable 'neverCommitPatterns') `
        'never-commit patterns stay rules-only under a category allowance'
    Expect-Equal 'expectedEmail=owner@example.invalid (rules, permanent)' (Get-SettingLine $protectedTable 'expectedEmail') `
        'the expected email stays rules-only under a category allowance'

    # === 4. precedence row 3: exact plan, and category wins when both are present ===
    $planProject = Join-Path $root 'exact-plan'
    $planNs = New-PolicyProject $planProject -Guarded
    $planTarget = Get-NSAbsolutePath $planProject
    $planCommand = 'sudo apt-get install -y ripgrep'
    Write-JsonFile (Join-Path $planNs 'shift-policy.json') `
    (New-Policy -DeadlineEpoch ((Get-NSUnixTime) + 3600) -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                    -Plan (New-Plan -Commands @($planCommand) -WorkTarget $planTarget -ShiftId '0123456789abcdef'))))
    $planTable = (Invoke-Helper @('-Project', $planProject, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'elevation.sudo=exact-plan (exact-plan, shift)' (Get-SettingLine $planTable 'elevation.sudo') `
        'an exact plan reports itself as the source'
    Expect-Equal 0 (Test-NSPolicyAllowed -Workspace $planProject -Category 'sudo' -Command $planCommand) `
        'the approved command is allowed'
    Expect-Equal 0 (Test-NSPolicyAllowed -Workspace $planProject -Category 'sudo' -Command "sudo   apt-get install -y   ripgrep") `
        'whitespace collapses before the exact match'
    Expect-Equal 2 (Test-NSPolicyAllowed -Workspace $planProject -Category 'sudo' -Command 'sudo apt-get install -y curl') `
        'a neighbouring command is an exact-plan mismatch, not a deny'
    Expect-Equal 1 (Test-NSPolicyAllowed -Workspace $planProject -Category 'daemons' -Command 'systemctl start postgresql') `
        'an untouched category is still denied'

    $bothProject = Join-Path $root 'plan-and-category'
    $bothNs = New-PolicyProject $bothProject
    Write-JsonFile (Join-Path $bothNs 'shift-policy.json') `
    (New-Policy -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                    -Plan (New-Plan -Commands @($planCommand) -WorkTarget (Get-NSAbsolutePath $bothProject) -ShiftId '0123456789abcdef')),
            (New-Allowance -Category 'sudo' -Scope 'category' -Provenance 'one-shift')))
    $bothTable = (Invoke-Helper @('-Project', $bothProject, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'elevation.sudo=allow (one-shift, shift)' (Get-SettingLine $bothTable 'elevation.sudo') `
        'a category allowance beside an exact plan wins'
    Expect-Equal 0 (Test-NSPolicyAllowed -Workspace $bothProject -Category 'sudo' -Command 'sudo anything else') `
        'the category allowance covers commands the plan never listed'

    # === 5. exact-plan binding: target, digest and expiry each deny on drift ===
    $driftTarget = Join-Path $root 'drift-target'
    $driftTargetNs = New-PolicyProject $driftTarget
    Write-JsonFile (Join-Path $driftTargetNs 'shift-policy.json') `
    (New-Policy -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                    -Plan (New-Plan -Commands @($planCommand) -WorkTarget (Join-Path $root 'somewhere-else') -ShiftId '0123456789abcdef'))))
    Expect-Equal 2 (Test-NSPolicyAllowed -Workspace $driftTarget -Category 'sudo' -Command $planCommand) `
        'a plan approved for another work target is a mismatch'

    $driftDigest = Join-Path $root 'drift-digest'
    $driftDigestNs = New-PolicyProject $driftDigest
    Write-JsonFile (Join-Path $driftDigestNs 'shift-policy.json') `
    (New-Policy -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                    -Plan (New-Plan -Commands @($planCommand) -WorkTarget (Get-NSAbsolutePath $driftDigest) -ShiftId '0123456789abcdef' `
                        -Digest ('0' * 64)))))
    Expect-Equal 2 (Test-NSPolicyAllowed -Workspace $driftDigest -Category 'sudo' -Command $planCommand) `
        'a plan whose digest does not recompute is a mismatch'

    $driftShift = Join-Path $root 'drift-shift'
    $driftShiftNs = New-PolicyProject $driftShift
    Write-JsonFile (Join-Path $driftShiftNs 'shift-policy.json') `
    (New-Policy -ShiftId 'fedcba9876543210' -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                    -Plan (New-Plan -Commands @($planCommand) -WorkTarget (Get-NSAbsolutePath $driftShift) -ShiftId '0123456789abcdef'))))
    Expect-Equal 2 (Test-NSPolicyAllowed -Workspace $driftShift -Category 'sudo' -Command $planCommand) `
        'a plan digested under another shift identity is a replay and denies'

    $expired = Join-Path $root 'expired'
    $expiredNs = New-PolicyProject $expired
    Write-JsonFile (Join-Path $expiredNs 'shift-policy.json') `
    (New-Policy -DeadlineEpoch 1000000000 -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                    -Plan (New-Plan -Commands @($planCommand) -WorkTarget (Get-NSAbsolutePath $expired) -ShiftId '0123456789abcdef'))))
    Expect-Equal 2 (Test-NSPolicyAllowed -Workspace $expired -Category 'sudo' -Command $planCommand) `
        'an expired plan is a mismatch'

    # === 5b. plan.expiry binds on its own, outside the digest ===
    $now = Get-NSUnixTime
    $planAhead = Join-Path $root 'expiry-ahead'
    $planAheadNs = New-PolicyProject $planAhead
    Write-JsonFile (Join-Path $planAheadNs 'shift-policy.json') `
    (New-Policy -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                    -Plan (New-Plan -Commands @($planCommand) -WorkTarget (Get-NSAbsolutePath $planAhead) `
                        -ShiftId '0123456789abcdef' -Expiry ([string]($now + 3600))))))
    Expect-Equal 0 (Test-NSPolicyAllowed -Workspace $planAhead -Category 'sudo' -Command $planCommand) `
        'a plan whose expiry is still ahead binds'

    $planPassed = Join-Path $root 'expiry-passed'
    $planPassedNs = New-PolicyProject $planPassed
    Write-JsonFile (Join-Path $planPassedNs 'shift-policy.json') `
    (New-Policy -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                    -Plan (New-Plan -Commands @($planCommand) -WorkTarget (Get-NSAbsolutePath $planPassed) `
                        -ShiftId '0123456789abcdef' -Expiry ([string]($now - 60))))))
    Expect-Equal 2 (Test-NSPolicyAllowed -Workspace $planPassed -Category 'sudo' -Command $planCommand) `
        'a plan whose expiry has passed does not bind, even with no shift deadline'

    $planNullExpiry = Join-Path $root 'expiry-null'
    $planNullExpiryNs = New-PolicyProject $planNullExpiry
    Write-JsonFile (Join-Path $planNullExpiryNs 'shift-policy.json') `
    (New-Policy -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                    -Plan (New-Plan -Commands @($planCommand) -WorkTarget (Get-NSAbsolutePath $planNullExpiry) `
                        -ShiftId '0123456789abcdef' -Expiry 'none'))))
    Expect-Equal 0 (Test-NSPolicyAllowed -Workspace $planNullExpiry -Category 'sudo' -Command $planCommand) `
        'a null expiry defers to the shift deadline and binds'
    $nullExpiryPolicy = Get-NSShiftPolicy $planNullExpiry
    Expect-True $nullExpiryPolicy['allowances'][0]['plan'].Contains('expiry') `
        'a null expiry survives the schema as a present field'

    # The digest covers commands, shiftId and workTarget - never the expiry, so a
    # plan that only sets one still recomputes.
    $withExpiry = New-Plan -Commands @($planCommand) -WorkTarget '/tmp/target' -ShiftId '0123456789abcdef' -Expiry '1788000000'
    $withoutExpiry = New-Plan -Commands @($planCommand) -WorkTarget '/tmp/target' -ShiftId '0123456789abcdef'
    Expect-Equal $withoutExpiry['digest'] $withExpiry['digest'] 'plan.expiry is outside the digest preimage'
    Expect-Equal 0 (Set-NSShiftPolicy -Workspace $planAhead -Json (ConvertTo-NSCanonicalJson (New-Policy -Allowances @(
                    (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift' `
                            -Plan (New-Plan -Commands @($planCommand) -WorkTarget (Get-NSAbsolutePath $planAhead) `
                                -ShiftId '0123456789abcdef' -Expiry '1788000000')))))) `
        'the schema accepts a plan expiry'

    # === 6. precedence row 4: shift-defaults never decides ===
    $defaultsProject = Join-Path $root 'defaults'
    $null = New-PolicyProject $defaultsProject
    $defaultsSet = Invoke-Helper @('-Project', $defaultsProject, '-Command', 'defaults-set',
        '-VerificationProfile', 'strict', '-Hours', '10', '-ToolingPolicy', 'review-missing', '-Execution', 'run-direct')
    Expect-Equal 0 $defaultsSet.ExitCode "defaults-set exits 0 ($($defaultsSet.StderrText))"
    $defaultsGet = Invoke-Helper @('-Project', $defaultsProject, '-Command', 'defaults-get')
    Expect-True $defaultsGet.StdoutText.Contains('"verificationProfile": "strict"') 'defaults-get reports the remembered profile'
    Expect-True $defaultsGet.StdoutText.Contains('"hours": 10') 'defaults-get reports the remembered hours'
    $defaultsTable = (Invoke-Helper @('-Project', $defaultsProject, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'verificationLevel=none (built-in, -)' (Get-SettingLine $defaultsTable 'verificationLevel') `
        'a remembered strict profile never becomes an effective verification level'
    Expect-Equal 'toolingPolicy=auto-add (built-in, -)' (Get-SettingLine $defaultsTable 'toolingPolicy') `
        'a remembered tooling policy never becomes an effective value'
    $defaultsBad = Invoke-Helper @('-Project', $defaultsProject, '-Command', 'defaults-set', '-Hours', 'ten')
    Expect-Equal 2 $defaultsBad.ExitCode 'defaults-set rejects a non-numeric hours'
    Expect-True $defaultsBad.StderrText.Contains('hours:') 'the defaults-set refusal names the field'

    # === 7. set: schema validation, armed refusal, get and archive ===
    $setProject = Join-Path $root 'set'
    $setNs = New-PolicyProject $setProject
    $absentGet = Invoke-Helper @('-Project', $setProject, '-Command', 'get')
    Expect-Equal 3 $absentGet.ExitCode 'get on an absent policy exits 3'
    Expect-Equal '{}' $absentGet.StdoutText.TrimEnd("`n") 'get on an absent policy prints {}'

    $good = Join-Path $root 'good-policy.json'
    Write-JsonFile $good (New-Policy -VerificationLevel 'final')
    $setRun = Invoke-Helper @('-Project', $setProject, '-Command', 'set', '-FromJson', $good)
    Expect-Equal 0 $setRun.ExitCode "set writes a valid policy ($($setRun.StderrText))"
    $afterGet = Invoke-Helper @('-Project', $setProject, '-Command', 'get')
    Expect-Equal 0 $afterGet.ExitCode 'get on a written policy exits 0'
    Expect-True $afterGet.StdoutText.Contains('"shiftId": "0123456789abcdef"') 'get prints the written policy'

    $unknownField = Join-Path $root 'unknown-field.json'
    $unknown = New-Policy
    $unknown['bonusAuthority'] = 'yes'
    Write-JsonFile $unknownField $unknown
    $unknownRun = Invoke-Helper @('-Project', $setProject, '-Command', 'set', '-FromJson', $unknownField)
    Expect-Equal 2 $unknownRun.ExitCode 'set refuses an unknown field'
    Expect-True $unknownRun.StderrText.Contains('bonusAuthority: unknown field') 'the refusal names the exact field'

    $badLevel = Join-Path $root 'bad-level.json'
    Write-JsonFile $badLevel (New-Policy -VerificationLevel 'thorough')
    $badLevelRun = Invoke-Helper @('-Project', $setProject, '-Command', 'set', '-FromJson', $badLevel)
    Expect-Equal 2 $badLevelRun.ExitCode 'set refuses an unknown verification level'
    Expect-True $badLevelRun.StderrText.Contains('verificationLevel: must be one of') 'the refusal names verificationLevel'

    $badPlan = Join-Path $root 'bad-plan.json'
    Write-JsonFile $badPlan (New-Policy -Allowances @(
            (New-Allowance -Category 'sudo' -Scope 'exact-plan' -Provenance 'one-shift')))
    $badPlanRun = Invoke-Helper @('-Project', $setProject, '-Command', 'set', '-FromJson', $badPlan)
    Expect-Equal 2 $badPlanRun.ExitCode 'set refuses an exact-plan allowance with no plan'
    Expect-True $badPlanRun.StderrText.Contains('allowances[0].plan:') 'the refusal names the allowance and the plan'

    # Every refusal the allowance and plan checks make, one malformed field at a time.
    $allowanceProject = Join-Path $root 'allowance-checks'
    $allowanceNs = New-PolicyProject $allowanceProject
    $policyHead = '{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"x","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","allowances":['
    $planDigest = '3b1c9a5e77d0426f8a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f6071'
    $exactPlan = '"category":"sudo","scope":"exact-plan","provenance":"one-shift"'
    $goodPlan = '"commands":["sudo id"],"workTarget":"/w","digest":"' + $planDigest + '"'
    $malformedAllowances = @(
        @('allowances[0]: not a JSON object', '"sudo"'),
        @('allowances[0].reason: unknown field', '{"category":"sudo","scope":"category","provenance":"one-shift","reason":"x"}'),
        @('allowances[0].plan.extra: unknown field', ('{' + $exactPlan + ',"plan":{' + $goodPlan + ',"extra":1}}')),
        @('allowances[0].plan.workTarget:', ('{' + $exactPlan + ',"plan":{"commands":["sudo id"],"workTarget":7,"digest":"' + $planDigest + '"}}')),
        @('allowances[0].plan.workTarget:', ('{' + $exactPlan + ',"plan":{"commands":["sudo id"],"workTarget":"","digest":"' + $planDigest + '"}}')),
        @('allowances[0].plan.expiry:', ('{' + $exactPlan + ',"plan":{' + $goodPlan + ',"expiry":"tomorrow"}}')),
        @('allowances[0].plan.writeSurface: must be an array of paths', ('{' + $exactPlan + ',"plan":{' + $goodPlan + ',"writeSurface":{"a":1}}}')),
        @('allowances[0].plan.writeSurface: must be an array of paths', ('{' + $exactPlan + ',"plan":{' + $goodPlan + ',"writeSurface":[1]}}')),
        @('allowances[0].plan.commands:', ('{' + $exactPlan + ',"plan":{"commands":[""],"workTarget":"/w","digest":"' + $planDigest + '"}}')),
        @('allowances[0].plan.commands:', ('{' + $exactPlan + ',"plan":{"commands":"sudo id","workTarget":"/w","digest":"' + $planDigest + '"}}'))
    )
    $caseNumber = 0
    foreach ($case in $malformedAllowances) {
        $caseNumber++
        $casePath = Join-Path $root ('malformed-allowance-' + $caseNumber + '.json')
        [IO.File]::WriteAllText($casePath, $policyHead + $case[1] + ']}', $utf8)
        $caseRun = Invoke-Helper @('-Project', $allowanceProject, '-Command', 'set', '-FromJson', $casePath)
        Expect-Equal 2 $caseRun.ExitCode "set refuses malformed allowance $caseNumber"
        Expect-True $caseRun.StderrText.Contains($case[0]) "refusal $caseNumber names $($case[0]) (got $($caseRun.StderrText))"
    }

    # A plan's write surface and a timestamp with an offset are valid, as the schema has them.
    $surfacePath = Join-Path $root 'write-surface.json'
    [IO.File]::WriteAllText($surfacePath, ('{"schemaVersion":1,"shiftId":"9f2c40ab77e51d63","createdAt":"2026-11-27T22:08:00+04:00","source":"composition","verificationLevel":"final","toolingPolicy":"auto-add","allowances":[{' +
            $exactPlan + ',"plan":{' + $goodPlan + ',"writeSurface":["/etc/hosts"]}}]}'), $utf8)
    $surfaceRun = Invoke-Helper @('-Project', $allowanceProject, '-Command', 'set', '-FromJson', $surfacePath)
    Expect-Equal 0 $surfaceRun.ExitCode "set accepts a write surface and an offset timestamp ($($surfaceRun.StderrText))"
    Expect-True (Test-Path -LiteralPath (Join-Path $allowanceNs 'shift-policy.json') -PathType Leaf) 'the accepted policy is written'

    # A new shift id is drawn however many files the archive already holds.
    $idNs = Join-Path $root 'id-archive/.nightshift'
    $null = New-Item -ItemType Directory -Path (Join-Path $idNs 'archive/2026-09-01') -Force
    foreach ($n in 1..3) { [IO.File]::WriteAllText((Join-Path $idNs "archive/2026-09-01/f$n.txt"), "file $n`n", $utf8) }
    Expect-True ((New-NSShiftId $idNs) -cmatch '^[0-9a-f]{16}$') 'a shift id is drawn beside an archive of several files'

    $notJson = Join-Path $root 'not-json.json'
    [IO.File]::WriteAllText($notJson, '{ "schemaVersion": 1,', $utf8)
    $notJsonRun = Invoke-Helper @('-Project', $setProject, '-Command', 'set', '-FromJson', $notJson)
    Expect-Equal 2 $notJsonRun.ExitCode 'set refuses text that is not JSON'
    Expect-True $notJsonRun.StderrText.Contains('document: not valid JSON') 'the refusal names the document'

    [IO.File]::WriteAllText((Join-Path $setNs '.shift-armed'), '', $utf8)
    $armedRun = Invoke-Helper @('-Project', $setProject, '-Command', 'set', '-FromJson', $good)
    Expect-Equal 4 $armedRun.ExitCode 'set is refused while the shift is armed'
    Expect-True $armedRun.StderrText.Contains('while the shift is armed') 'the armed refusal says so'
    $armedDefaults = Invoke-Helper @('-Project', $setProject, '-Command', 'defaults-set', '-ToolingPolicy', 'auto-add')
    Expect-Equal 4 $armedDefaults.ExitCode 'defaults-set is refused while the shift is armed'
    Remove-Item -LiteralPath (Join-Path $setNs '.shift-armed') -Force

    $archiveRun = Invoke-Helper @('-Project', $setProject, '-Command', 'archive', '-Date', '2026-09-02')
    Expect-Equal 0 $archiveRun.ExitCode "archive exits 0 ($($archiveRun.StderrText))"
    $archived = Join-Path $setNs 'archive/2026-09-02/shift-policy.json'
    Expect-True (Test-Path -LiteralPath $archived -PathType Leaf) 'archive files the policy at its live path in the shift folder'
    Expect-Equal '0123456789abcdef' ([IO.File]::ReadAllText((Join-Path $setNs 'archive/2026-09-02/.shift-id')).Trim()) `
        'the shift folder is claimed by the policy identity'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $setNs 'shift-policy.json') -PathType Leaf)) `
        'archive removes the live policy'
    Expect-Equal 3 (Invoke-Helper @('-Project', $setProject, '-Command', 'archive', '-Date', '2026-09-02')).ExitCode `
        'archiving nothing exits 3'

    # === 8. precedence row 6: a malformed policy grants no authority ===
    $malformed = Join-Path $root 'malformed'
    $malformedNs = New-PolicyProject $malformed -Guarded
    $malformedDocument = New-Policy -VerificationLevel 'per-item' -Allowances @(
        (New-Allowance -Category 'sudo' -Scope 'category' -Provenance 'one-shift'))
    $malformedDocument['toolingPolicy'] = 'install-whatever'
    Write-JsonFile (Join-Path $malformedNs 'shift-policy.json') $malformedDocument
    $malformedTable = (Invoke-Helper @('-Project', $malformed, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'elevation.sudo=deny (rules, permanent)' (Get-SettingLine $malformedTable 'elevation.sudo') `
        'a malformed policy grants no allowance'
    Expect-Equal 'verificationLevel=none (built-in, -)' (Get-SettingLine $malformedTable 'verificationLevel') `
        'a malformed policy decides no verification level'
    Expect-Equal 1 (Test-NSPolicyAllowed -Workspace $malformed -Category 'sudo' -Command 'sudo rm -rf /') `
        'a malformed policy allows nothing'
    $malformedResolution = Get-NSPolicyResolution $malformed
    Expect-Equal 'malformed' $malformedResolution['policyState'] 'the resolver reports the malformed state'
    Expect-True ([string]$malformedResolution['policyError']).StartsWith('toolingPolicy:', [StringComparison]::Ordinal) `
        "the resolver names the exact field (got $($malformedResolution['policyError']))"

    # === 9. a deadline file that disagrees with the policy ===
    $deadlineProject = Join-Path $root 'deadline'
    $deadlineNs = New-PolicyProject $deadlineProject
    Write-JsonFile (Join-Path $deadlineNs 'shift-policy.json') (New-Policy -DeadlineEpoch 1788000000)
    [IO.File]::WriteAllText((Join-Path $deadlineNs 'deadline'), "1789000000`n", $utf8)

    # === 10. Doctor renders the one view and names every defect ===
    $doctorRun = Invoke-Script -Path $doctor -Arguments @('-Project', $deadlineProject)
    Expect-Equal 0 $doctorRun.ExitCode "Doctor exits 0 ($($doctorRun.StderrText))"
    Expect-True $doctorRun.StdoutText.Contains('resolved policy') 'Doctor prints one resolved policy block'
    $doctorTable = (Invoke-Helper @('-Project', $deadlineProject, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    foreach ($doctorLine in ($doctorTable -split "`n")) {
        Expect-True $doctorRun.StdoutText.Contains($doctorLine) "Doctor prints the resolver's line $doctorLine"
    }
    Expect-True $doctorRun.StdoutText.Contains('deadline file 1789000000 does not match shift-policy deadlineEpoch 1788000000') `
        'Doctor names both deadline values on a mismatch'
    $doctorMalformed = Invoke-Script -Path $doctor -Arguments @('-Project', $malformed)
    Expect-True $doctorMalformed.StdoutText.Contains('shift-policy.json is malformed (toolingPolicy:') `
        'Doctor names the malformed field'

    # === 11. the support bundle ships the view, never the files ===
    $supportProject = Join-Path $root 'support'
    $supportNs = New-PolicyProject $supportProject
    $longPattern = 'secret-' + ('x' * 120)
    $supportRules = ConvertFrom-NSJsonText ([IO.File]::ReadAllText((Join-Path $supportNs 'rules.json'), $utf8))
    $supportRules['forbiddenCommands'] = $longPattern
    $supportRules['expectedEmail'] = 'owner@example.invalid'
    Write-JsonFile (Join-Path $supportNs 'rules.json') $supportRules
    Write-JsonFile (Join-Path $supportNs 'shift-policy.json') (New-Policy -VerificationLevel 'final')
    $supportRun = Invoke-Script -Path $exportSupport -Arguments @('-Project', $supportProject)
    Expect-Equal 0 $supportRun.ExitCode "export-support exits 0 ($($supportRun.StderrText))"
    $bundlePath = ($supportRun.StdoutText -split "`n" | Where-Object { $_.StartsWith('Support bundle: ', [StringComparison]::Ordinal) })
    $bundle = ([string]$bundlePath).Substring('Support bundle: '.Length).Trim()
    $bundleText = [IO.File]::ReadAllText($bundle, $utf8)
    Expect-True $bundleText.Contains('== resolved policy ==') 'the bundle carries the resolved policy section'
    Expect-True $bundleText.Contains('shift_policy: valid') 'the bundle reports the policy state'
    Expect-True $bundleText.Contains('verificationLevel=final (one-shift, shift)') 'the bundle carries the effective values'
    Expect-True (-not $bundleText.Contains($longPattern)) 'the bundle never carries a long owner pattern'
    Expect-True $bundleText.Contains('forbiddenCommands=<redacted 127 chars> (rules, permanent)') `
        'a value over 80 characters ships as its length'
    Expect-True (-not $bundleText.Contains('owner@example.invalid')) 'the bundle never carries a rule value'
    Expect-True $bundleText.Contains('expectedEmail=<redacted 21 chars> (rules, permanent)') `
        'owner free-form text ships as its length however short it is'
    Expect-True $bundleText.Contains('protectedDirs= (rules, permanent)') `
        'an empty owner value has nothing to redact'

    # === 12. migrate-state writes the state marker only ===
    $legacyProject = Join-Path $root 'legacy'
    $legacyNs = New-PolicyProject $legacyProject
    [IO.File]::WriteAllText((Join-Path $legacyNs 'state-version'), "1`n", $utf8)
    $migrateRun = Invoke-Script -Path $migrateState -Arguments @('-Project', $legacyProject)
    Expect-Equal 0 $migrateRun.ExitCode "migrate-state exits 0 ($($migrateRun.StderrText))"
    Expect-True (-not $migrateRun.StdoutText.Contains('is retired')) `
        'migrate-state retires nothing but the state marker'

    # === 13. The migration onto the one-file shape, against the frozen cases ===
    # The same fixtures the POSIX suite runs, so both hosts are held to one contract.
    $fixtures = Join-Path $PSScriptRoot '../fixtures/policy-contract'
    $ownerName = 'rules' + '.json'
    $legacyName = 'shift-defaults' + '.json'
    foreach ($case in @('fresh', 'legacy', 'conflict', 'identical', 'repeat', 'malformed', 'armed',
                        'new-settings-absent')) {
        $caseDir = Join-Path $fixtures $case
        $casePath = Join-Path $root ('migrate-' + $case)
        $caseNs = Join-Path $casePath '.nightshift'
        $null = New-Item -ItemType Directory -Force -Path $caseNs
        Copy-Item (Join-Path $caseDir $ownerName) (Join-Path $caseNs $ownerName)
        $legacySource = Join-Path $caseDir $legacyName
        if (Test-Path -LiteralPath $legacySource) {
            Copy-Item $legacySource (Join-Path $caseNs $legacyName)
        }
        $expected = Get-Content (Join-Path $caseDir 'expected.json') -Raw | ConvertFrom-Json
        if ($expected.PSObject.Properties['armed'] -and $expected.armed) {
            [IO.File]::WriteAllText((Join-Path $caseNs '.shift-armed'), '', $utf8)
        }
        $migrateRun = Invoke-Script -Path $helper -Arguments @('-Project', $casePath, '-Command', 'migrate')
        Expect-Equal ([int]$expected.exit) $migrateRun.ExitCode `
            "migrate $case exits the way the contract says ($($migrateRun.StderrText))"
    }

    # The value lands, the owner's own keys survive, and the legacy file is retired behind a backup.
    $movedPath = Join-Path $root 'migrate-legacy'
    $movedNs = Join-Path $movedPath '.nightshift'
    $moved = Get-Content (Join-Path $movedNs $ownerName) -Raw | ConvertFrom-Json
    Expect-Equal 'review-missing' ([string]$moved.shift.toolingPolicy) 'the explicit legacy value survives the move'
    Expect-Equal 10 ([int]$moved.watchMinutes) 'an owner value the migration never touched is unchanged'
    Expect-True (Test-Path -LiteralPath (Join-Path $movedNs ($legacyName + '.bak'))) 'a lossless backup is kept'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $movedNs $legacyName))) 'the legacy file is retired'

    # A version-2 workspace keeps the backup where its layout keeps the runtime's files.
    $groupedPath = Join-Path $root 'migrate-grouped'
    $groupedNs = Join-Path $groupedPath '.nightshift'
    $null = New-Item -ItemType Directory -Path $groupedNs -Force
    Copy-Item -LiteralPath (Join-Path $fixtures 'legacy/rules.json') -Destination (Join-Path $groupedNs $ownerName)
    Copy-Item -LiteralPath (Join-Path $fixtures ('legacy/' + $legacyName)) -Destination (Join-Path $groupedNs $legacyName)
    [IO.File]::WriteAllText((Join-Path $groupedNs 'state-version'), "2`n", $utf8)
    $groupedRun = Invoke-Script -Path $helper -Arguments @('-Project', $groupedPath, '-Command', 'migrate')
    Expect-Equal 0 $groupedRun.ExitCode "a version-2 workspace migrates ($($groupedRun.StderrText))"
    Expect-True (Test-Path -LiteralPath (Join-Path $groupedNs ('run/' + $legacyName + '.bak'))) 'a version-2 backup lands in run/'
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $groupedNs ($legacyName + '.bak')))) 'nothing lands at the top of a version-2 workspace'

    # A second run changes nothing, and a dry run writes nothing.
    $againRun = Invoke-Script -Path $helper -Arguments @('-Project', $movedPath, '-Command', 'migrate')
    Expect-Equal 0 $againRun.ExitCode 'a migration that already ran is a no-op'
    Expect-True $againRun.StdoutText.Contains('no-op') 'the second run says it did nothing'

    $patternProject = Join-Path $root 'elev-pattern'
    $patternNs = Join-Path $patternProject '.nightshift'
    $null = New-Item -ItemType Directory -Force -Path $patternNs
    $patternTemplate = Join-Path $repository 'plugins/nightshift/config/nightshift-rules-template.json'
    $patternText = [IO.File]::ReadAllText($patternTemplate, $utf8)
    $patternDoc = ConvertFrom-NSJsonText $patternText
    $currentPattern = [string]$patternDoc['elevation']['global-packages']['pattern']
    $encodedPattern = $currentPattern.Replace('\', '\\').Replace('"', '\"')
    $previousTable = Join-Path $repository 'plugins/nightshift/lib/shipped-elevation-previous.tsv'
    $oldPattern = ''
    foreach ($line in [IO.File]::ReadAllLines($previousTable)) {
        $prefix = "global-packages`t"
        if ($line.StartsWith($prefix)) { $oldPattern = $line.Substring($prefix.Length) }
    }
    Expect-True ($patternText.Contains($encodedPattern)) 'the template carries the current pattern encoding'
    Expect-True (-not [string]::IsNullOrEmpty($oldPattern)) 'a previous global-packages pattern is on record'
    $patternText = $patternText.Replace($encodedPattern, $oldPattern)
    $daemonPattern = [string]$patternDoc['elevation']['daemons']['pattern']
    $encodedDaemon = $daemonPattern.Replace('\', '\\').Replace('"', '\"')
    $patternText = $patternText.Replace($encodedDaemon, 'kept-by-owner')
    [IO.File]::WriteAllText((Join-Path $patternNs 'rules.json'), $patternText, $utf8)
    $patternRun = Invoke-Script -Path $helper -Arguments @('-Project', $patternProject, '-Command', 'migrate')
    Expect-Equal 0 $patternRun.ExitCode "a shipped elevation pattern migrates ($($patternRun.StderrText))"
    Expect-True $patternRun.StdoutText.Contains('migrating shipped elevation patterns') `
        'the migration names the elevation update'
    $patternAfter = ConvertFrom-NSJsonText ([IO.File]::ReadAllText((Join-Path $patternNs 'rules.json'), $utf8))
    Expect-Equal $currentPattern ([string]$patternAfter['elevation']['global-packages']['pattern']) `
        'a verbatim shipped pattern becomes the current one'
    Expect-Equal 'kept-by-owner' ([string]$patternAfter['elevation']['daemons']['pattern']) `
        'a pattern the owner edited is left untouched'
    $patternAgain = Invoke-Script -Path $helper -Arguments @('-Project', $patternProject, '-Command', 'migrate')
    Expect-True $patternAgain.StdoutText.Contains('no-op') 'the elevation migration does not run twice'

    # What defaults-set writes is what defaults-get reads, because there is one place for it.
    $setRun = Invoke-Script -Path $helper -Arguments @('-Project', $movedPath, '-Command', 'defaults-set',
        '-ToolingPolicy', 'auto-add')
    Expect-Equal 0 $setRun.ExitCode 'defaults-set writes the shift block'
    $getRun = Invoke-Script -Path $helper -Arguments @('-Project', $movedPath, '-Command', 'defaults-get')
    Expect-True $getRun.StdoutText.Contains('"toolingPolicy": "auto-add"') `
        'defaults-get reads the block defaults-set wrote'

    # Writing the four remembered choices fills those keys in. It does not replace the block,
    # so a worktree choice, a budget, and a key this version does not know all survive.
    $keepProject = Join-Path $root 'keep-shift'
    $keepNs = New-PolicyProject $keepProject
    $keepPath = Join-Path $keepNs 'rules.json'
    $keepDoc = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($keepPath, $utf8))
    $keepDoc['shift']['isolation'] = 'worktree'
    $keepDoc['shift']['prepare'] = 'printf ready'
    $keepDoc['shift']['copyIn'] = @('.env.test')
    $keepDoc['shift']['itemBudget'] = 'soft 30m / 1M tokens, hard 45m / 2M tokens'
    $keepDoc['shift']['worktreeRoot'] = '.nightshift/custom-trees'
    $keepDoc['shift']['futureKnob'] = 'kept'
    Write-JsonFile $keepPath $keepDoc
    $keptNames = @('isolation', 'prepare', 'copyIn', 'itemBudget', 'worktreeRoot', 'futureKnob')
    $keptBefore = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($keepPath, $utf8))
    $keepSet = Invoke-Helper @('-Project', $keepProject, '-Command', 'defaults-set',
        '-VerificationProfile', 'strict', '-Hours', '8', '-Execution', 'run-direct', '-ToolingPolicy', 'auto-add')
    Expect-Equal 0 $keepSet.ExitCode "defaults-set keeps the rest of the shift block ($($keepSet.StderrText))"
    $keptAfter = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($keepPath, $utf8))
    foreach ($name in $keptNames) {
        Expect-Equal (ConvertTo-NSCanonicalJson @{ v = $keptBefore['shift'][$name] }) `
            (ConvertTo-NSCanonicalJson @{ v = $keptAfter['shift'][$name] }) `
            "defaults-set leaves shift.$name byte for byte"
    }
    Expect-Equal 'strict' ([string]$keptAfter['shift']['verificationProfile']) 'defaults-set writes the profile'
    Expect-Equal '8' ([string]$keptAfter['shift']['hours']) 'defaults-set writes the hours'
    Expect-Equal 'run-direct' ([string]$keptAfter['shift']['execution']) 'defaults-set writes execution'
    Expect-Equal 'auto-add' ([string]$keptAfter['shift']['toolingPolicy']) 'defaults-set writes the tooling policy'

    $migProject = Join-Path $root 'keep-migrate'
    $migNs = New-PolicyProject $migProject
    $migPath = Join-Path $migNs 'rules.json'
    $migDoc = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($migPath, $utf8))
    foreach ($name in @('verificationProfile', 'hours', 'execution', 'toolingPolicy')) {
        [void]$migDoc['shift'].Remove($name)
    }
    $migDoc['shift']['isolation'] = 'worktree'
    $migDoc['shift']['prepare'] = 'printf ready'
    $migDoc['shift']['copyIn'] = @('.env.test')
    $migDoc['shift']['itemBudget'] = 'soft 30m / 1M tokens, hard 45m / 2M tokens'
    $migDoc['shift']['worktreeRoot'] = '.nightshift/custom-trees'
    $migDoc['shift']['futureKnob'] = 'kept'
    Write-JsonFile $migPath $migDoc
    $migBefore = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($migPath, $utf8))
    [IO.File]::WriteAllText((Join-Path $migNs 'shift-defaults.json'),
        '{"schemaVersion":1,"verificationProfile":"strict","hours":6,"toolingPolicy":"review-missing","execution":"review-first","updatedAt":"2026-09-05T10:42:17Z"}' + "`n",
        $utf8)
    $migRun = Invoke-Helper @('-Project', $migProject, '-Command', 'migrate')
    Expect-Equal 0 $migRun.ExitCode "migrate keeps the rest of the shift block ($($migRun.StderrText))"
    $migAfter = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($migPath, $utf8))
    foreach ($name in $keptNames) {
        Expect-Equal (ConvertTo-NSCanonicalJson @{ v = $migBefore['shift'][$name] }) `
            (ConvertTo-NSCanonicalJson @{ v = $migAfter['shift'][$name] }) `
            "migrate leaves shift.$name byte for byte"
    }
    Expect-Equal 'strict' ([string]$migAfter['shift']['verificationProfile']) 'migrate writes the legacy profile'
    Expect-Equal '6' ([string]$migAfter['shift']['hours']) 'migrate writes the legacy hours'
    Expect-Equal 'review-first' ([string]$migAfter['shift']['execution']) 'migrate writes the legacy execution'
    Expect-Equal 'review-missing' ([string]$migAfter['shift']['toolingPolicy']) 'migrate writes the legacy tooling policy'

    $noneProject = Join-Path $root 'no-shift'
    $noneNs = New-PolicyProject $noneProject
    $nonePath = Join-Path $noneNs 'rules.json'
    $noneDoc = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($nonePath, $utf8))
    [void]$noneDoc.Remove('shift')
    Write-JsonFile $nonePath $noneDoc
    $noneSet = Invoke-Helper @('-Project', $noneProject, '-Command', 'defaults-set', '-Hours', '4')
    Expect-Equal 0 $noneSet.ExitCode "defaults-set creates a shift block when the file has none ($($noneSet.StderrText))"
    $noneAfter = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($nonePath, $utf8))
    Expect-Equal '4' ([string]$noneAfter['shift']['hours']) 'a missing shift block still receives the hours'
    Expect-Equal 'fast' ([string]$noneAfter['shift']['verificationProfile']) 'a missing shift block still receives the profile'

    # === the evidence settings: their defaults, fixed per shift, and a bad value named ===
    $evidence = Join-Path $root 'evidence'
    $evidenceNs = New-PolicyProject $evidence
    $evidenceTable = (Invoke-Helper @('-Project', $evidence, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'receipts.evidence.architecture=on (rules, permanent)' (Get-SettingLine $evidenceTable 'receipts.evidence.architecture') `
        'the diagram is on by default'
    Expect-Equal 'receipts.evidence.default= (rules, permanent)' (Get-SettingLine $evidenceTable 'receipts.evidence.default') `
        'no shift-wide evidence by default'
    Expect-Equal 'receipts.evidence.fileMap=off (rules, permanent)' (Get-SettingLine $evidenceTable 'receipts.evidence.fileMap') `
        'the file map is off by default'
    $evidencePolicy = New-Policy
    $evidenceBlock = New-NSOrdinalMap
    $evidenceBlock['evidence'] = New-NSOrdinalMap
    $evidenceBlock['evidence']['fileMap'] = 'on'
    $evidencePolicy['receipts'] = $evidenceBlock
    $evidenceJson = Join-Path $root 'evidence-policy.json'
    Write-JsonFile $evidenceJson $evidencePolicy
    $evidenceSet = Invoke-Helper @('-Project', $evidence, '-Command', 'set', '-FromJson', $evidenceJson)
    Expect-Equal 0 $evidenceSet.ExitCode "a policy may turn the file map on for one shift ($($evidenceSet.StderrText))"
    $evidenceShift = (Invoke-Helper @('-Project', $evidence, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'receipts.evidence.fileMap=on (one-shift, shift)' (Get-SettingLine $evidenceShift 'receipts.evidence.fileMap') `
        'the shift policy owns the file map for tonight'
    Remove-Item -LiteralPath (Join-Path $evidenceNs 'shift-policy.json') -Force
    $evidenceNext = (Invoke-Helper @('-Project', $evidence, '-Command', 'resolve', '-Table')).StdoutText.TrimEnd("`n")
    Expect-Equal 'receipts.evidence.fileMap=off (rules, permanent)' (Get-SettingLine $evidenceNext 'receipts.evidence.fileMap') `
        'the next shift reads the rules default again'
    $evidenceBlock['evidence']['fileMap'] = 'maybe'
    Write-JsonFile $evidenceJson $evidencePolicy
    $evidenceBad = Invoke-Helper @('-Project', $evidence, '-Command', 'set', '-FromJson', $evidenceJson)
    Expect-Equal 2 $evidenceBad.ExitCode 'a file map value outside off and on is refused'
    Expect-True (($evidenceBad.StdoutText + $evidenceBad.StderrText).Contains('receipts.evidence.fileMap')) `
        "the refusal names the key: $($evidenceBad.StdoutText) $($evidenceBad.StderrText)"
    Expect-True (-not (Test-Path -LiteralPath (Join-Path $evidenceNs 'shift-policy.json'))) 'a refused policy is not written'
    # Start freezes the block as the owner's file holds it, one level down.
    $null = New-NSStartSnapshot $evidence
    $frozen = [IO.File]::ReadAllText((Join-Path $evidenceNs 'shift-policy.json'))
    $frozenEvidence = (ConvertFrom-Json $frozen).receipts.evidence
    Expect-True ($null -ne $frozenEvidence -and $frozenEvidence.fileMap -ceq 'off' -and $frozenEvidence.architecture -ceq 'on' -and
        $frozenEvidence.default -ceq '' -and $null -eq (ConvertFrom-Json $frozen).receipts.PSObject.Properties['evidence.fileMap']) `
        "the snapshot nests the evidence block: $frozen"
    Remove-Item -LiteralPath (Join-Path $evidenceNs 'shift-policy.json') -Force
    $rulesFile = Join-Path $evidenceNs 'rules.json'
    $rulesText = [IO.File]::ReadAllText($rulesFile).Replace('"architecture": "on"', '"architecture": "sometimes"')
    [IO.File]::WriteAllText($rulesFile, $rulesText, $utf8)
    $evidenceDoctor = Invoke-Script -Path $doctor -Arguments @('-Project', $evidence)
    Expect-True $evidenceDoctor.StdoutText.Contains('rules.json receipts.evidence.architecture is "sometimes"; it must be off or on') `
        "Doctor names a bad evidence value: $($evidenceDoctor.StdoutText)"
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

# === every built-in default equals the shipped template, key by key ===
$module = Get-Module Nightshift
$groupDefaults = & $module { $script:NSPolicyGroupDefaults }
$builtins = & $module { $script:NSPolicyBuiltins }
$shippedRules = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($rulesTemplate, $utf8))
foreach ($key in @($groupDefaults.Keys)) {
    $node = $shippedRules
    foreach ($part in $key.Split('.')) {
        Expect-True (($node -is [Collections.IDictionary]) -and $node.Contains($part)) "the template carries $key"
        if (-not (($node -is [Collections.IDictionary]) -and $node.Contains($part))) { $node = $null; break }
        $node = $node[$part]
    }
    $builtin = $groupDefaults[$key]
    $left = ConvertTo-Json -Compress -InputObject @($builtin)
    $right = ConvertTo-Json -Compress -InputObject @($node)
    Expect-Equal $right $left "the built-in $key equals the template"
}
foreach ($category in @($shippedRules['elevation'].Keys)) {
    Expect-Equal ([string]$shippedRules['elevation'][$category]['policy']) ([string]$builtins['elevation']) `
        "the built-in elevation policy equals the template for $category"
}
Expect-Equal ([string]$shippedRules['shift']['toolingPolicy']) ([string]$builtins['toolingPolicy']) `
    'the built-in tooling policy equals the template'

# A run's policy is written before the run has a run folder: composition comes before the cut.
$runRoot = Join-Path ([IO.Path]::GetTempPath()) ('ns-policy-run-' + [guid]::NewGuid().ToString('N'))
$runNs = Join-Path $runRoot '.nightshift'
$null = New-Item -ItemType Directory -Path (Join-Path $runNs 'runs/night') -Force
[IO.File]::WriteAllText((Join-Path $runNs 'state-version'), "3`n", $utf8)
[IO.File]::WriteAllText((Join-Path $runNs 'runs/night/punch-list.md'), "# Punch List`n`n## Items`n`n- [ ] **1. One.** <!-- id: aa11 -->`n", $utf8)
$previousRun = $env:NIGHTSHIFT_RUN
$env:NIGHTSHIFT_RUN = 'night'
try {
    Expect-Equal 0 (Set-NSShiftPolicy -Workspace $runRoot -Json (ConvertTo-NSCanonicalJson (New-Policy))) `
        'set writes a run policy before the run has a run folder'
    Expect-True (Test-Path -LiteralPath (Join-Path $runNs 'runs/night/run/shift-policy.json') -PathType Leaf) `
        'the run policy lands in the run folder it creates'
} finally {
    $env:NIGHTSHIFT_RUN = $previousRun
    Remove-Item -LiteralPath $runRoot -Recurse -Force
}

if ($failures.Count -gt 0) {
    Write-Host "shift-policy-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'shift-policy-logic passed'
exit 0
