param(
    [Parameter(Mandatory = $true)]
    [string]$HostName,
    [Parameter(ValueFromPipeline = $true)]
    [AllowEmptyString()]
    [string]$HookJson = ''
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
$hostData = Get-NSHostDescriptor $pluginRoot $HostName
$hostScript = Join-Path $pluginRoot "hosts/$HostName.ps1"
if (Test-Path -LiteralPath $hostScript -PathType Leaf) { . $hostScript }
if (-not (Test-NSCopyServesHost $pluginRoot $HostName)) { exit 0 }
$script:cwd = ''
$script:ns = ''

function Write-Deny {
    param([Parameter(Mandatory = $true)][string]$Reason)
    if ((Test-Path Variable:workspace) -and -not [string]::IsNullOrEmpty($workspace)) {
        $Reason = Expand-NSInjectedPaths $workspace $Reason
    }
    [Console]::Out.WriteLine((Format-NSHostReply ([string]$hostData['DENY']) $Reason))
    exit 0
}

function Get-PropertyValue {
    param(
        [AllowNull()][object]$Object,
        [Parameter(Mandatory = $true)][string]$Name,
        [AllowNull()][object]$Default = ''
    )
    if ($null -eq $Object) {
        return $Default
    }
    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property -or $null -eq $property.Value) {
        return $Default
    }
    return $property.Value
}

function Remove-NSCommitMessage {
    param([AllowEmptyString()][string]$Command)
    if ($Command.IndexOf('-m') -lt 0) { return $Command }

    $quotedPattern = @'
(?is)(?<!\S)(?<option>-m|--message)(?<separator>=|\s*)(?<value>'[^']*'|"(?:\\.|[^"])*")
'@
    $quoted = [Text.RegularExpressions.Regex]::new($quotedPattern)
    $Command = $quoted.Replace($Command, [Text.RegularExpressions.MatchEvaluator]{
        param($match)
        $value = $match.Groups['value'].Value
        $separator = $match.Groups['separator'].Value
        if ([string]::IsNullOrEmpty($separator) -and $value[0] -notin @("'", '"')) {
            return $match.Value
        }
        if ($value[0] -eq '"' -and ($value.Contains('$(') -or $value.Contains('`'))) {
            return $match.Value
        }
        return $match.Groups['option'].Value + $separator + 'MSG'
    })
    return $Command
}

function Get-NSNestedStrings {
    param([AllowNull()][object]$Value)
    if ($null -eq $Value) {
        return
    }
    if ($Value -is [string]) {
        $Value
        return
    }
    if ($Value -is [Collections.IEnumerable] -and $Value -isnot [Management.Automation.PSCustomObject]) {
        foreach ($entry in $Value) {
            Get-NSNestedStrings $entry
        }
        return
    }
    foreach ($property in $Value.PSObject.Properties) {
        Get-NSNestedStrings $property.Value
    }
}

function Get-NSPayloadTargets {
    param(
        [AllowNull()][object]$ToolInput,
        [AllowEmptyString()][string]$ToolName,
        [AllowEmptyString()][string]$Command
    )
    if ($ToolName -in @('Bash', 'PowerShell')) {
        Remove-NSCommitMessage $Command
        return
    }
    if ($ToolName -eq 'apply_patch') {
        foreach ($line in ($Command -split "`r?`n")) {
            if ($line -match '^\*\*\* (?:Add|Update|Delete) File:\s*(.+)$' -or $line -match '^\*\*\* Move to:\s*(.+)$') {
                $Matches[1]
            }
        }
        return
    }
    if ($null -eq $ToolInput) {
        return
    }

    $pathKey = '(?i)((^|_)(path|filepath|file|filename|directory|dir|uri|name)$|^(target|destination|dest|source|src)$)'
    $commandKey = '(?i)(^|_)(command|cmd|script)$'
    function Walk-Input {
        param([AllowNull()][object]$Value)
        if ($null -eq $Value -or $Value -is [string] -or $Value -is [ValueType]) {
            return
        }
        if ($Value -is [Collections.IEnumerable] -and $Value -isnot [Management.Automation.PSCustomObject]) {
            foreach ($entry in $Value) {
                Walk-Input $entry
            }
            return
        }
        $directories = @()
        $names = @()
        foreach ($property in $Value.PSObject.Properties) {
            $strings = @(Get-NSNestedStrings $property.Value)
            if ($property.Name -match $commandKey) {
                foreach ($string in $strings) {
                    Remove-NSCommitMessage $string
                }
            }
            elseif ($property.Name -match $pathKey) {
                $strings
            }
            if ($property.Name -match '^(?i:directory|dir)$') {
                $directories += $strings
            }
            if ($property.Name -match '^(?i:name|filename|file)$') {
                $names += $strings
            }
            Walk-Input $property.Value
        }
        foreach ($directory in $directories) {
            foreach ($name in $names) {
                Join-Path $directory $name
            }
        }
    }
    Walk-Input $ToolInput
}

function Test-NSSedProgram {
    param([AllowEmptyString()][string]$Word)
    return $Word -match '^(s.|y.|[0-9]|/|\{|\}|d|p|q|n|a.|c.)'
}

function Get-NSNamedPaths {
    param([AllowEmptyString()][string]$Text)
    $clean = $Text
    foreach ($mark in @("'", '"', '(', ')', '[', ']', '{', '}', ',', ';')) {
        $clean = $clean.Replace($mark, ' ')
    }
    foreach ($tok in ($clean -split '\s+')) {
        if ($tok -match '[/\\]') { $tok }
    }
}

function Commit-NSWriteWord {
    param($State)
    $text = $State.Tok.ToString()
    if ($text.Length -eq 0) { return }
    if ($State.Redir -eq 1) { [void]$State.Parts.Add($text) }
    elseif ($State.Redir -ne 2) { [void]$State.Words.Add($text) }
    $State.Tok.Length = 0
    $State.Redir = 0
}

function Test-NSFdWord {
    param([AllowEmptyString()][string]$Word)
    return $Word -match '^[0-9]+$'
}

# Paths one simple command writes. A shell -c script is itself a command. Any other
# interpreter contributes a path only where the script text names one.
function Add-NSCommandTargets {
    param($State, [int]$Depth)
    $words = @($State.Words)
    $State.Words = New-Object Collections.Generic.List[string]
    $n = $words.Count
    if ($n -eq 0) { return }
    $i = 0
    while ($i -lt $n -and $words[$i] -match '^[A-Za-z_][A-Za-z0-9_]*=') { $i++ }
    if ($i -ge $n) { return }
    $base = $words[$i]
    if ($base.Contains('/') -or $base.Contains('\')) { $base = Split-Path -Leaf $base }
    $i++
    $verbs = @(
        'rm', 'rmdir', 'unlink', 'mv', 'cp', 'tee', 'touch', 'truncate', 'ln', 'sed',
        'Remove-Item', 'Move-Item', 'Rename-Item', 'Copy-Item', 'Set-Content', 'Add-Content',
        'Out-File', 'New-Item', 'Clear-Content', 'del', 'erase', 'bash', 'sh', 'dash', 'zsh',
        'ksh', 'ash', 'eval', 'python', 'python3', 'node', 'ruby', 'perl', 'php', 'pwsh', 'powershell'
    )
    if ($i -eq $n) {
        if ($verbs -notcontains $base) { [void]$State.Parts.Add($words[$i - 1]) }
        return
    }
    $mode = ''
    switch ($base) {
        { $_ -in @('rm', 'rmdir', 'unlink', 'mv', 'cp', 'tee', 'touch', 'truncate', 'ln', 'Remove-Item', 'Move-Item', 'Rename-Item', 'Copy-Item', 'New-Item', 'Clear-Content', 'del', 'erase') } { $mode = 'paths' }
        { $_ -in @('Set-Content', 'Add-Content', 'Out-File') } { $mode = 'content' }
        'sed' { $mode = 'sed' }
        { $_ -in @('bash', 'sh', 'dash', 'zsh', 'ksh', 'ash', 'eval', 'pwsh', 'powershell') } { $mode = 'shell' }
        { $_ -in @('python', 'python3', 'node', 'ruby', 'perl', 'php') } { $mode = 'other' }
    }
    if ($mode -eq '') { return }
    $skip = $false
    $take = ''
    $inplace = $false
    $seen = $false
    while ($i -lt $n) {
        $w = [string]$words[$i]
        $i++
        if ($skip) { $skip = $false; continue }
        if ($take -ne '') {
            $kind = $take
            $take = ''
            if ($kind -eq 'shell') {
                foreach ($inner in @(Get-NSWriteTargets $w ($Depth + 1))) {
                    if (-not [string]::IsNullOrWhiteSpace($inner)) { [void]$State.Parts.Add($inner) }
                }
            }
            elseif ($kind -eq 'other') {
                foreach ($inner in @(Get-NSNamedPaths $w)) {
                    if (-not [string]::IsNullOrWhiteSpace($inner)) { [void]$State.Parts.Add($inner) }
                }
            }
            else { [void]$State.Parts.Add($w) }
            continue
        }
        switch ($mode) {
            'paths' {
                if ($w -eq '--') { continue }
                if ($w.StartsWith('--target-directory=')) { [void]$State.Parts.Add($w.Substring(20)); continue }
                if ($w -in @('--target-directory', '-t')) {
                    if ($base -in @('cp', 'mv', 'ln')) { $take = 'path' }
                    elseif ($base -eq 'touch') { $skip = $true }
                    continue
                }
                if ($w -in @('-d', '--date', '-r', '--reference', '--time', '-s', '--size', '-S', '--suffix')) {
                    if ($base -in @('cp', 'mv', 'ln')) {
                        if ($w -in @('-S', '--suffix')) { $skip = $true }
                    }
                    else { $skip = $true }
                    continue
                }
                if ($w.StartsWith('-')) { continue }
                [void]$State.Parts.Add($w)
            }
            'content' {
                if ($w -in @('-Value', '--Value', '-InputObject', '--InputObject')) { $skip = $true; continue }
                if ($w -in @('-Path', '--Path', '-LiteralPath', '--LiteralPath', '-FilePath', '--FilePath')) { $take = 'path'; continue }
                if ($w.StartsWith('-')) { continue }
                if (-not $seen) { [void]$State.Parts.Add($w); $seen = $true }
            }
            'sed' {
                if ($w -in @('-e', '-f', '--expression', '--file')) { $skip = $true; continue }
                if ($w -eq '-i' -or $w -eq '--in-place' -or $w.StartsWith('-i.') -or $w.StartsWith('--in-place=')) { $inplace = $true; continue }
                if ($w.StartsWith('-')) { continue }
                if ($inplace -and -not (Test-NSSedProgram $w)) { [void]$State.Parts.Add($w) }
            }
            'shell' {
                if ($w -in @('-c', '-e', '--command', '-Command', '--eval') -or ($w -match '^-[a-zA-Z]*c')) { $take = 'shell'; continue }
                if ($w.StartsWith('-')) { continue }
                if ($base -eq 'eval') {
                    foreach ($inner in @(Get-NSWriteTargets $w ($Depth + 1))) {
                        if (-not [string]::IsNullOrWhiteSpace($inner)) { [void]$State.Parts.Add($inner) }
                    }
                }
                else { [void]$State.Parts.Add($w) }
            }
            'other' {
                if ($w -in @('-c', '-e', '--command', '-Command', '--eval')) { $take = 'other'; continue }
                if ($w.StartsWith('-')) { continue }
                [void]$State.Parts.Add($w)
            }
        }
    }
}

# One path per line this command writes, deletes, moves or replaces. Quoted text is one
# word. Heredoc bodies are dropped the way Remove-NSDataHeredocs already drops them.
# A bare path from a file tool is itself the target.
# True when the command can name a write target, so the scanner has to walk it.
function Test-NSCommandNeedsWriteScan {
    param([AllowEmptyString()][string]$Command)
    if ($Command.StartsWith('*** Add File: ') -or $Command.StartsWith('*** Update File: ') -or $Command.StartsWith('*** Delete File: ') -or $Command.StartsWith('*** Move to: ')) { return $true }
    foreach ($mark in @('>', '<', '$(', '`', "'", '"', '|', ';', '&', '(', ')', '{', '}')) {
        if ($Command.Contains($mark)) { return $true }
    }
    return [regex]::IsMatch($Command, '(^|[^A-Za-z0-9_])(rmdir|unlink|truncate|Remove-Item|Move-Item|Rename-Item|Copy-Item|Set-Content|Add-Content|Out-File|New-Item|Clear-Content|python3|powershell|touch|erase|bash|dash|eval|node|ruby|perl|php|pwsh|tee|sed|ash|zsh|ksh|del|rm|mv|cp|ln|sh)(\s|$)')
}

function Get-NSWriteTargets {
    param([AllowEmptyString()][string]$Command, [int]$Depth = 0)
    if ([string]::IsNullOrEmpty($Command)) { return }
    $state = @{
        Tok = (New-Object Text.StringBuilder)
        Quote = ''
        Redir = 0
        Words = (New-Object Collections.Generic.List[string])
        Parts = (New-Object Collections.Generic.List[string])
    }
    if ($Depth -ge 4) {
        foreach ($path in @(Get-NSNamedPaths $Command)) {
            if (-not [string]::IsNullOrWhiteSpace($path)) { [void]$state.Parts.Add($path) }
        }
        foreach ($part in $state.Parts) { $part }
        return
    }
    if ($Command.StartsWith('*** Add File: ') -or $Command.StartsWith('*** Update File: ') -or $Command.StartsWith('*** Delete File: ') -or $Command.StartsWith('*** Move to: ')) {
        $cut = $Command.IndexOf(': ')
        if ($cut -ge 0) { [void]$state.Parts.Add($Command.Substring($cut + 2)) }
        foreach ($part in $state.Parts) { $part }
        return
    }
    if (-not (Test-NSCommandNeedsWriteScan $Command)) {
        if ($Command -match '\s') { return }
        $Command
        return
    }
    $reduced = [string](Remove-NSDataHeredocs $Command)
    $n = $reduced.Length
    $i = 0
    while ($i -lt $n) {
        $c = [string]$reduced[$i]
        if (-not [string]::IsNullOrEmpty($state.Quote)) {
            if ($c -eq $state.Quote) {
                $state.Quote = ''
                $i++
                continue
            }
            if ($state.Quote -eq '"' -and $c -eq '\') {
                $i++
                if ($i -ge $n) { break }
                [void]$state.Tok.Append([string]$reduced[$i])
                $i++
                continue
            }
            if ($state.Quote -eq '"' -and $c -eq '$' -and ($i + 1) -lt $n -and $reduced[$i + 1] -eq '(') {
                $i += 2
                $end = Get-NSBalancedEnd $reduced $i
                $inner = $reduced.Substring($i, $end - $i)
                foreach ($path in @(Get-NSWriteTargets $inner ($Depth + 1))) {
                    if (-not [string]::IsNullOrWhiteSpace($path)) { [void]$state.Parts.Add($path) }
                }
                $i = $end + 1
                continue
            }
            if ($state.Quote -eq '"' -and $c -eq [string][char]96) {
                $i++
                $close = $reduced.IndexOf([char]96, $i)
                if ($close -lt 0) { $close = $n }
                $inner = $reduced.Substring($i, $close - $i)
                foreach ($path in @(Get-NSWriteTargets $inner ($Depth + 1))) {
                    if (-not [string]::IsNullOrWhiteSpace($path)) { [void]$state.Parts.Add($path) }
                }
                $i = [Math]::Min($close + 1, $n)
                continue
            }
            [void]$state.Tok.Append($c)
            $i++
            continue
        }
        if ($c -eq "'" -or $c -eq '"') { $state.Quote = $c; $i++; continue }
        if ($c -eq '\' -and ($i + 1) -lt $n -and $reduced[$i + 1] -eq "`n") { $i += 2; continue }
        if ($c -eq "`n" -or $c -eq "`r") {
            Commit-NSWriteWord $state
            Add-NSCommandTargets $state $Depth
            $i++
            if ($c -eq "`r" -and $i -lt $n -and $reduced[$i] -eq "`n") { $i++ }
            continue
        }
        if ($c -eq ' ' -or $c -eq "`t") { Commit-NSWriteWord $state; $i++; continue }
        if ($c -eq '#' -and $state.Tok.Length -eq 0) {
            while ($i -lt $n -and $reduced[$i] -ne "`n") { $i++ }
            continue
        }
        if ($c -eq '$' -and ($i + 1) -lt $n -and $reduced[$i + 1] -eq '(') {
            Commit-NSWriteWord $state
            $i += 2
            $end = Get-NSBalancedEnd $reduced $i
            $inner = $reduced.Substring($i, $end - $i)
            foreach ($path in @(Get-NSWriteTargets $inner ($Depth + 1))) {
                if (-not [string]::IsNullOrWhiteSpace($path)) { [void]$state.Parts.Add($path) }
            }
            $i = $end + 1
            continue
        }
        if ($c -eq [string][char]96) {
            Commit-NSWriteWord $state
            $i++
            $close = $reduced.IndexOf([char]96, $i)
            if ($close -lt 0) { $close = $n }
            $inner = $reduced.Substring($i, $close - $i)
            foreach ($path in @(Get-NSWriteTargets $inner ($Depth + 1))) {
                if (-not [string]::IsNullOrWhiteSpace($path)) { [void]$state.Parts.Add($path) }
            }
            $i = [Math]::Min($close + 1, $n)
            continue
        }
        if ($c -eq '>') {
            if (Test-NSFdWord $state.Tok.ToString()) { $state.Tok.Length = 0 } else { Commit-NSWriteWord $state }
            $i++
            if ($i -lt $n -and $reduced[$i] -eq '>') { $i++ }
            if ($i -lt $n -and $reduced[$i] -eq '|') { $i++ }
            $state.Redir = 1
            continue
        }
        if ($c -eq '<') {
            if (Test-NSFdWord $state.Tok.ToString()) { $state.Tok.Length = 0 } else { Commit-NSWriteWord $state }
            $i++
            if ($i -lt $n -and $reduced[$i] -eq '<') {
                $i++
                if ($i -lt $n -and $reduced[$i] -eq '-') { $i++ }
            }
            $state.Redir = 2
            continue
        }
        if ($c -eq '&') {
            $next = if (($i + 1) -lt $n) { [string]$reduced[$i + 1] } else { '' }
            if ($next -eq '>') {
                Commit-NSWriteWord $state
                $i += 2
                if ($i -lt $n -and $reduced[$i] -eq '>') { $i++ }
                $state.Redir = 1
                continue
            }
            Commit-NSWriteWord $state
            Add-NSCommandTargets $state $Depth
            if ($next -eq '&') { $i += 2 } else { $i++ }
            continue
        }
        if ($c -eq '|' -or $c -eq ';' -or $c -eq '(' -or $c -eq ')') {
            Commit-NSWriteWord $state
            Add-NSCommandTargets $state $Depth
            if ($c -eq '|' -and ($i + 1) -lt $n -and ($reduced[$i + 1] -eq '|' -or $reduced[$i + 1] -eq '&')) { $i += 2 }
            else { $i++ }
            continue
        }
        if ($c -eq '{' -or $c -eq '}') { Commit-NSWriteWord $state; $i++; continue }
        [void]$state.Tok.Append($c)
        $i++
    }
    Commit-NSWriteWord $state
    Add-NSCommandTargets $state $Depth
    foreach ($part in $state.Parts) { $part }
}

function Get-NSCommandWriteTargets {
    param([AllowEmptyString()][string]$Command)
    Get-NSWriteTargets $Command 0
}

# Index of the closing paren of a $(...) whose opening was already consumed. <At> is the first body character.
function Get-NSBalancedEnd {
    param([string]$Text, [int]$At)
    $nest = 1
    $q = ''
    $i = $At
    while ($i -lt $Text.Length -and $nest -gt 0) {
        $c = [string]$Text[$i]
        if ($q -ne '') {
            if ($c -eq '\' -and $q -eq '"') { $i += 2; continue }
            if ($c -eq $q) { $q = '' }
            $i++
            continue
        }
        if ($c -eq "'" -or $c -eq '"') { $q = $c; $i++; continue }
        if ($c -eq '(') { $nest++; $i++; continue }
        if ($c -eq ')') {
            $nest--
            if ($nest -eq 0) { return $i }
            $i++
            continue
        }
        $i++
    }
    return $i
}

function Test-NSRulesWriteHit {
    param([AllowEmptyString()][string]$Target, [AllowEmptyString()][string]$Full)
    $normalized = $Target.Replace('\', '/').Replace('"', '').Replace("'", '')
    if ([string]::IsNullOrWhiteSpace($normalized)) { return $false }
    if ($normalized.Contains('$') -or $normalized.Contains([char]96)) {
        $leaf = $normalized
        $slash = $normalized.LastIndexOf('/')
        if ($slash -ge 0) { $leaf = $normalized.Substring($slash + 1) }
        if ($leaf.StartsWith('./')) { $leaf = $leaf.Substring(2) }
        return $leaf -match '^(?i)rules\.json$|^(?i)nightshift-rules\.json$'
    }
    if ($normalized -match '(?i)\.nightshift/rules\.json|nightshift-rules\.json') { return $true }
    $leaf = $normalized
    $slash = $normalized.LastIndexOf('/')
    if ($slash -ge 0) { $leaf = $normalized.Substring($slash + 1) }
    if (((Test-NSNightshiftDirContext $Full) -or (Test-NSNightshiftDirContext $normalized)) -and $leaf -match '^(?i)rules\.json$|^(?i)nightshift-rules\.json$') {
        return $true
    }
    return (Test-NSWriteTargetReachesRules $normalized)
}

function Test-NSRulesTarget {
    param([AllowEmptyString()][string]$Target)
    foreach ($write in @(Get-NSCommandWriteTargets $Target)) {
        if ([string]::IsNullOrWhiteSpace($write)) { continue }
        if (Test-NSRulesWriteHit $write $Target) { return $true }
    }
    return $false
}

function Resolve-NSFollowSymlink {
    param([AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path) -or -not (Test-Path -LiteralPath $Path)) {
        return $null
    }
    $item = Get-Item -LiteralPath $Path -Force
    $raw = $null
    if ($item.PSObject.Properties['LinkType'] -and $item.LinkType) {
        $raw = $item.Target
    }
    elseif ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        $raw = $item.Target
    }
    if ($null -eq $raw) {
        return $null
    }
    $dest = if ($raw -is [System.Array]) { [string]$raw[0] } else { [string]$raw }
    if ([string]::IsNullOrEmpty($dest)) {
        return $null
    }
    if (-not [IO.Path]::IsPathRooted($dest)) {
        $parent = Split-Path -Parent $Path
        if ([string]::IsNullOrEmpty($parent)) {
            return Resolve-NSWriteTarget $dest
        }
        $dest = Join-Path $parent $dest
    }
    return Resolve-NSWriteTarget $dest
}

function Test-NSWriteTargetReachesRules {
    param([AllowEmptyString()][string]$Target)
    if ([string]::IsNullOrWhiteSpace($Target) -or [string]::IsNullOrEmpty($script:ns)) {
        return $false
    }
    $rules = Resolve-NSWriteTarget (Get-NSLayoutPath $script:ns 'rules')
    if ($null -eq $rules) {
        return $false
    }
    $canon = Resolve-NSWriteTarget $Target
    if ($null -eq $canon) {
        return $false
    }
    if ($canon -ceq $rules) {
        return $true
    }
    $hop = Resolve-NSFollowSymlink $canon
    if ($null -ne $hop -and $hop -ceq $rules) {
        return $true
    }
    $lex = $Target.Replace('"', '').Replace("'", '').Replace('\', '/')
    if (-not [IO.Path]::IsPathRooted($lex)) {
        $base = if (-not [string]::IsNullOrEmpty($script:cwd)) { $script:cwd } else { Split-Path -Parent $script:ns }
        if ([string]::IsNullOrEmpty($base)) {
            return $false
        }
        $lex = (Join-Path $base $lex).Replace('\', '/')
    }
    $acc = ''
    foreach ($part in ($lex.TrimStart('/') -split '/')) {
        if ([string]::IsNullOrEmpty($part) -or $part -eq '.') {
            continue
        }
        if ($part -eq '..') {
            $acc = if ([string]::IsNullOrEmpty($acc) -or $acc -eq '/') { '/' } else { $acc.Substring(0, $acc.LastIndexOf('/')) }
            continue
        }
        $acc = if ([string]::IsNullOrEmpty($acc) -or $acc -eq '/') { "/$part" } else { "$acc/$part" }
        $hop = Resolve-NSFollowSymlink ($acc.Replace('/', [IO.Path]::DirectorySeparatorChar))
        if ($null -ne $hop -and $hop -ceq $rules) {
            return $true
        }
    }
    return $false
}

# True when the target is the live parking lot, or a file under its decisions folder, and no
# intermediate reaches the rules file.
function Test-NSRealParkingLot {
    param([AllowEmptyString()][string]$Target)
    if ([string]::IsNullOrWhiteSpace($Target)) {
        return $false
    }
    if (Test-NSWriteTargetReachesRules $Target) {
        return $false
    }
    $canon = Resolve-NSWriteTarget $Target
    if ($null -eq $canon) { return $false }
    $parking = $null
    try { $parking = Resolve-NSWriteTarget (Get-NSLayoutPath $script:ns 'parking-lot') } catch { $parking = $null }
    if ($null -ne $parking -and $canon -ceq $parking) { return $true }
    if (-not (Test-NSLayoutKey $script:ns 'parked')) { return $false }
    $parked = $null
    try { $parked = Resolve-NSWriteTarget (Get-NSLayoutPath $script:ns 'parked') } catch { return $false }
    if ($null -eq $parked) { return $false }
    $sep = [IO.Path]::DirectorySeparatorChar
    return ($canon -ceq $parked -or $canon.StartsWith($parked + $sep))
}

function Get-NSLiteralAppendTarget {
    param([AllowEmptyString()][string]$Command)
    if ([string]::IsNullOrEmpty($Command) -or $Command.IndexOf('>>') -lt 0) {
        return $null
    }
    $s = $Command
    $n = $s.Length
    $i = 0
    $q = $null
    $appends = 0
    $extraRedir = 0
    $extras = 0
    $target = ''
    $collecting = $false
    $word = ''
    while ($i -lt $n) {
        $c = $s[$i]
        $next = if ($i + 1 -lt $n) { $s[$i + 1] } else { [char]0 }
        if ($null -ne $q) {
            if ($c -eq '\' -and $q -eq '"') {
                $i += 2
                continue
            }
            if ($c -eq $q) {
                $q = $null
                $i += 1
                continue
            }
            if ($q -eq '"' -and ($c -eq '$' -or $c -eq '`')) {
                return $null
            }
            $i += 1
            continue
        }
        if ($c -eq "'" -or $c -eq '"') {
            if ($collecting) {
                $q = $c
                $i += 1
                while ($i -lt $n -and $s[$i] -ne $q) {
                    if ($q -eq '"' -and ($s[$i] -eq '$' -or $s[$i] -eq '`')) {
                        return $null
                    }
                    $word += $s[$i]
                    $i += 1
                }
                if ($i -ge $n) {
                    return $null
                }
                $target = $word
                $collecting = $false
                $word = ''
                $q = $null
                $i += 1
                continue
            }
            $q = $c
            $i += 1
            continue
        }
        if ($c -eq '$' -or $c -eq '`' -or $c -eq '(') {
            return $null
        }
        if ($c -eq '>' -and $next -eq '>') {
            $appends += 1
            $collecting = $true
            $word = ''
            $i += 2
            while ($i -lt $n -and ($s[$i] -eq ' ' -or $s[$i] -eq "`t")) {
                $i += 1
            }
            continue
        }
        if ($c -eq '>') {
            $extraRedir += 1
            $i += 1
            continue
        }
        if ($c -eq '<' -and $next -eq '<') {
            $collecting = $false
            $i += 2
            continue
        }
        if ($c -eq '<') {
            $extraRedir += 1
            $i += 1
            continue
        }
        if ($c -eq '|' -or $c -eq ';') {
            $extras += 1
            $collecting = $false
            $i += 1
            continue
        }
        if ($c -eq '&') {
            $extras += 1
            $collecting = $false
            $i += $(if ($next -eq '&') { 2 } else { 1 })
            continue
        }
        if ($collecting) {
            if ($c -eq ' ' -or $c -eq "`t" -or $c -eq "`n") {
                if (-not [string]::IsNullOrEmpty($word)) {
                    $target = $word
                    $collecting = $false
                    $word = ''
                }
                $i += 1
                continue
            }
            $word += $c
            $i += 1
            continue
        }
        $i += 1
    }
    if ($null -ne $q) {
        return $null
    }
    if ($appends -ne 1 -or $extraRedir -ne 0 -or $extras -ne 0) {
        return $null
    }
    if ([string]::IsNullOrEmpty($target)) {
        $target = $word
    }
    if ([string]::IsNullOrEmpty($target) -or $target -match '[*?[]') {
        return $null
    }
    $trimmed = $s.TrimStart()
    $first = ($trimmed -split '\s+', 2)[0]
    if ([string]::IsNullOrEmpty($first)) {
        return $null
    }
    if ($first -notin @('echo', 'printf', 'cat') -and $first[0] -notin @([char]"'", [char]'"')) {
        return $null
    }
    return $target
}

function Test-NSInertParkingLotWrite {
    param(
        [AllowEmptyString()][string]$ToolName,
        [AllowNull()][object]$ToolInput,
        [AllowEmptyString()][string]$Command
    )
    if ($ToolName -in @('Bash', 'PowerShell', 'Shell')) {
        $appendTarget = Get-NSLiteralAppendTarget $Command
        return (Test-NSRealParkingLot $appendTarget)
    }
    $paths = @(Get-NSPayloadTargets $ToolInput $ToolName $Command)
    if ($paths.Count -ne 1) {
        return $false
    }
    return Test-NSRealParkingLot ([string]$paths[0])
}

function Test-NSLeaseMentioned {
    param([AllowEmptyString()][string]$Target)
    $normalized = $Target.Replace('\', '/').Replace('"', '').Replace("'", '')
    if ($normalized -match '(?i)(^|/)(\.shift-lease|\.mutex-scope)($|[^A-Za-z0-9_-])|(^|/)\.lease-lock\.d($|/)') {
        return $true
    }
    $nightshiftContext = Test-NSNightshiftDirContext $normalized
    if ($nightshiftContext -and
        $normalized -match '(?i)\.nightshift/(?:\.\*|\*|\?|\[|\{|\$|`)') {
        return $true
    }
    if ($nightshiftContext -and $normalized -match '(?i)\.(shift|lease|mutex)-(?:\*|\?|\[|\{|\$|`)') {
        return $true
    }
    # A glob across the runtime directory reaches the lease as surely as one across the root.
    $runRel = Get-NSControlDirRelative
    if ($nightshiftContext -and $runRel.Length -gt 0 -and
        $normalized -match ('(?i)' + [regex]::Escape($runRel) + '/(?:\.\*|\*|\.\?)')) {
        return $true
    }
    if ($normalized -match '(?i)(^|[;&|()\s])(rm|rmdir|unlink|mv|Remove-Item|Move-Item|Rename-Item)\s+([^;&|\r\n]*\s+)?(\./)?\.nightshift/?([;&|()\s]|$)') {
        return $true
    }
    if ($normalized -match '(?i)(^|[;&|\s])find(\s|$)' -and $normalized -match '(?i)\.nightshift' `
        -and $normalized -match '(?i)(-delete|-exec)') {
        return $true
    }
    return $false
}

# True when every segment that names the lease only lists or tests it. A pipe, a substitution,
# or an input redirection can carry the contents out, so those stay refused.
function Test-NSLeaseMetadataOnly {
    param([AllowEmptyString()][string]$Command)
    $bare = $Command.Replace('||', '')
    if ($bare -match '[|`]|\$\(|<') { return $false }
    # A cd into the state directory applies to the next segment. Split on && loses it, and a
    # glob there (.shift-*) would otherwise look like a name that mentions nothing.
    $inNs = $false
    foreach ($seg in ($Command -split '&&|;|\|\|')) {
        $trim = $seg.Trim()
        if ([string]::IsNullOrEmpty($trim)) { continue }
        $probe = $trim
        if ($inNs) { $probe = '.nightshift/' + $trim }
        if (Test-NSLeaseMentioned $probe) {
            $program = ($trim -split '\s+', 2)[0]
            if ($program.Contains('/') -or $program.Contains('\')) { $program = Split-Path -Leaf $program }
            if ($program -notin @('ls', 'stat', 'test', '[', 'Get-ChildItem', 'Get-Item', 'Test-Path')) {
                return $false
            }
        }
        if ($trim -match '^(cd|pushd|Set-Location)(\s|$)' -and (Test-NSNightshiftDirContext $trim)) {
            $inNs = $true
        }
    }
    return $true
}

# The lease contents stay refused. ls, stat and test on the file do not read them.
function Test-NSLeaseTarget {
    param([AllowEmptyString()][string]$Target)
    if (-not (Test-NSLeaseMentioned $Target)) { return $false }
    if (Test-NSLeaseMetadataOnly $Target) { return $false }
    return $true
}

function Test-NSNightshiftDirContext {
    param([AllowEmptyString()][string]$Normalized)
    # `cd .nightshift && unlink .shift-armed` has no slash after the directory name.
    if ($Normalized -match '(?i)\.nightshift([/\s;&]|$)') {
        return $true
    }
    if ($Normalized -match '(?i)(^|[;&|()\s])(cd|pushd|Set-Location)(?:\s+-LiteralPath)?\s+[''"]?\.nightshift\b') {
        return $true
    }
    $cwdValue = [string]$script:cwd
    $nsValue = [string]$script:ns
    if (-not [string]::IsNullOrEmpty($cwdValue) -and -not [string]::IsNullOrEmpty($nsValue)) {
        $cwdNorm = $cwdValue.Replace('\', '/').TrimEnd('/')
        $nsNorm = $nsValue.Replace('\', '/').TrimEnd('/')
        if ($cwdNorm -eq $nsNorm -or $cwdNorm.StartsWith("$nsNorm/")) {
            return $true
        }
    }
    return $false
}

# The shift policy, the remembered defaults and the derived deadline are control files too:
# tonight's authority is written before arming, so an armed agent that could rewrite it could
# widen its own permissions. A delete or move of the directory the layout keeps the runtime's
# control files in takes them all, so it is refused the same way. Regex is a pre-filter; a write
# is a hit only when the target's canonical absolute path is the control file's path in this layout.
function Test-NSControlPrefilter {
    param([AllowEmptyString()][string]$Target)
    if ($Target -match '(?i)(STOP|\.shift-armed|\.ended|\.shift-session|\.shift-worker|work-target|work-mode|shift-policy\.json|shift-defaults\.json|deadline|punch-list\.md|\.?budget\.tsv|\.?item-sessions)') {
        return $true
    }
    $runRel = Get-NSControlDirRelative
    if ($runRel.Length -gt 0 -and (Test-NSControlDeleteVerb $Target) -and
        $Target -match ('(?i)(^|[/\s;&|()])' + [regex]::Escape($runRel) + '/?([\s;&|()]|$)')) { return $true }
    return ((Test-NSLayoutPerRun $script:ns 'punch-list') -and (Test-NSControlDeleteVerb $Target) -and
        $Target -match '(^|[/\s;&|()])runs(/|[\s;&|()]|$)')
}

# Every run whose control files are guarded: each run folder of a workspace that keeps runs, and the
# run this session works on. One empty name in an earlier layout. Mirrors ns_hardhat_control_runs.
function Get-NSControlRuns {
    if ([string]::IsNullOrEmpty($script:ns) -or -not (Test-NSLayoutPerRun $script:ns 'punch-list')) { return , @('') }
    $runs = New-Object Collections.Generic.List[string]
    foreach ($run in (Get-NSLayoutRuns $script:ns)) { $runs.Add($run) }
    if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN) -and -not $runs.Contains($env:NIGHTSHIFT_RUN)) { $runs.Add($env:NIGHTSHIFT_RUN) }
    return , $runs.ToArray()
}

# The control file <key> of one guarded run, as a write target; $null when it cannot be resolved.
function Resolve-NSControlPath {
    param([AllowEmptyString()][string]$Run, [Parameter(Mandatory = $true)][string]$Key)
    if ($Run.Length -eq 0) { return (Resolve-NSWriteTarget (Get-NSLayoutPath $script:ns $Key)) }
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $Run
    try { return (Resolve-NSWriteTarget (Get-NSLayoutPath $script:ns $Key)) }
    finally { $env:NIGHTSHIFT_RUN = $saved }
}

# The layout key of a control file, from its name.
function Get-NSControlKey {
    param([AllowEmptyString()][string]$Name)
    switch -CaseSensitive ($Name) {
        'STOP' { return 'stop' }
        '.shift-armed' { return 'armed' }
        '.ended' { return 'ended' }
        '.shift-session' { return 'session' }
        '.shift-worker' { return 'worker' }
        'budget.tsv' { return 'budget' }
        '.budget.tsv' { return 'budget' }
        'item-sessions' { return 'item-sessions' }
        '.item-sessions' { return 'item-sessions' }
        'work-target' { return 'work-target' }
        'work-mode' { return 'work-mode' }
        'shift-policy.json' { return 'shift-policy' }
        'shift-defaults.json' { return 'shift-defaults' }
        'deadline' { return 'deadline' }
        'punch-list.md' { return 'punch-list' }
    }
    return ''
}

# The runtime directory of this layout (run in layout 2), relative to the state directory; empty in
# a layout that keeps its control files at the top.
function Get-NSControlDirRelative {
    if ([string]::IsNullOrEmpty($script:ns)) { return '' }
    return (Get-NSLayoutRelativePath $script:ns 'run')
}

function Test-NSControlDeleteVerb {
    param([AllowEmptyString()][string]$Target)
    return $Target -match '(?i)(^|[;&|()\s])(rm|rmdir|unlink|mv|Remove-Item|Move-Item|Rename-Item)([\s]|$)'
}

function Test-NSControlBareName {
    param([AllowEmptyString()][string]$Token)
    return $Token -match '(?i)^(\./)?(STOP|\.shift-armed|\.ended|\.shift-session|\.shift-worker|work-target|work-mode|shift-policy\.json|shift-defaults\.json|deadline|punch-list\.md|\.?budget\.tsv|\.?item-sessions)$'
}

# Physical directory path, including symlink and junction ancestors. Matches POSIX cd -P.
function Resolve-NSPhysicalDirectory {
    param([Parameter(Mandatory = $true)][string]$Path)
    $full = [IO.Path]::GetFullPath($Path)
    if (-not (Test-Path -LiteralPath $full -PathType Container)) {
        throw 'not a directory'
    }
    if (Test-Path -LiteralPath '/bin/pwd' -PathType Leaf) {
        $here = Get-Location
        try {
            Set-Location -LiteralPath $full
            $physical = & /bin/pwd -P
            if (-not [string]::IsNullOrWhiteSpace($physical)) {
                return [string]$physical
            }
        }
        finally {
            Set-Location $here
        }
    }
    $root = [IO.Path]::GetPathRoot($full)
    $relative = $full.Substring($root.Length).Trim([char]'\', [char]'/')
    if ($root -eq '/' -or $root -eq '\') {
        $acc = '/'
    }
    else {
        $acc = $root
    }
    if (-not [string]::IsNullOrEmpty($relative)) {
        foreach ($part in ($relative -split '[\\/]+')) {
            if ([string]::IsNullOrEmpty($part) -or $part -eq '.') {
                continue
            }
            $next = if ($acc -eq '/') { "/$part" } else { Join-Path $acc $part }
            $item = Get-Item -LiteralPath $next -Force
            $target = $null
            if ($item.PSObject.Properties['LinkType'] -and $item.LinkType) {
                $raw = $item.Target
                $target = if ($raw -is [System.Array]) { [string]$raw[0] } else { [string]$raw }
            }
            elseif ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
                $raw = $item.Target
                $target = if ($raw -is [System.Array]) { [string]$raw[0] } else { [string]$raw }
            }
            if (-not [string]::IsNullOrEmpty($target)) {
                if (-not [IO.Path]::IsPathRooted($target)) {
                    $target = Join-Path (Split-Path -Parent $next) $target
                }
                $acc = [IO.Path]::GetFullPath($target)
            }
            else {
                $acc = $item.FullName
            }
        }
    }
    return [IO.Path]::GetFullPath($acc)
}

function Resolve-NSWriteTarget {
    param([AllowEmptyString()][string]$Target)
    $normalized = $Target.Replace('"', '').Replace("'", '')
    if ([string]::IsNullOrWhiteSpace($normalized)) {
        return $null
    }
    if (-not [IO.Path]::IsPathRooted($normalized)) {
        $base = $null
        if (-not [string]::IsNullOrEmpty($script:cwd)) {
            $base = $script:cwd
        }
        elseif (-not [string]::IsNullOrEmpty($script:ns)) {
            $base = Split-Path -Parent $script:ns
        }
        if ([string]::IsNullOrEmpty($base)) {
            return $null
        }
        $normalized = Join-Path $base $normalized
    }
    try {
        $full = [IO.Path]::GetFullPath($normalized)
    }
    catch [ArgumentException], [NotSupportedException], [IO.PathTooLongException] {
        # A shell command can also be presented as a target. Its extracted paths are scanned separately.
        return $null
    }
    $parent = Split-Path -Parent $full
    $leaf = Split-Path -Leaf $full
    if ([string]::IsNullOrEmpty($parent) -or -not (Test-Path -LiteralPath $parent -PathType Container)) {
        return $null
    }
    try {
        $parentCanon = Resolve-NSPhysicalDirectory $parent
    }
    catch {
        try {
            $parentCanon = Resolve-NSCanonicalPath $parent
        }
        catch {
            return $null
        }
    }
    return (Join-Path $parentCanon $leaf)
}

function Test-NSControlRewriteHit {
    param([AllowEmptyString()][string]$Canon)
    if ([string]::IsNullOrEmpty($Canon) -or [string]::IsNullOrEmpty($script:ns)) {
        return $false
    }
    foreach ($run in (Get-NSControlRuns)) {
        $ledger = Resolve-NSControlPath $run 'item-sessions'
        if ($null -ne $ledger -and ($Canon -ceq $ledger -or $Canon.StartsWith($ledger + [IO.Path]::DirectorySeparatorChar))) { return $true }
        foreach ($key in @(
                'stop', 'armed', 'ended', 'session', 'worker',
                'work-target', 'work-mode', 'shift-policy', 'shift-defaults', 'deadline', 'budget'
            )) {
            $expected = Resolve-NSControlPath $run $key
            if ($null -ne $expected -and $Canon -ceq $expected) {
                return $true
            }
        }
    }
    return $false
}

function Test-NSControlListHit {
    param([AllowEmptyString()][string]$Canon)
    if ([string]::IsNullOrEmpty($Canon) -or [string]::IsNullOrEmpty($script:ns)) {
        return $false
    }
    foreach ($run in (Get-NSControlRuns)) {
        $expected = Resolve-NSControlPath $run 'punch-list'
        if ($null -ne $expected -and $Canon -ceq $expected) { return $true }
    }
    return $false
}

function Test-NSControlDirHit {
    param([AllowEmptyString()][string]$Canon)
    if ([string]::IsNullOrEmpty($Canon) -or [string]::IsNullOrEmpty($script:ns)) { return $false }
    $runRel = Get-NSControlDirRelative
    if ($runRel.Length -gt 0) {
        $expected = Resolve-NSWriteTarget (Get-NSLayoutPath $script:ns 'run')
        if ($null -ne $expected -and $Canon -ceq $expected) { return $true }
    }
    # In a workspace that keeps runs, the runs folder, a run's folder and a run's own runtime
    # directory each hold control files. Mirrors ns_hardhat_control_dir_hit.
    if (-not (Test-NSLayoutPerRun $script:ns 'punch-list')) { return $false }
    $places = New-Object Collections.Generic.List[string]
    $places.Add((Join-Path $script:ns 'runs'))
    foreach ($run in (Get-NSControlRuns)) {
        if ($run.Length -eq 0) { continue }
        $runRel = Get-NSLayoutRunDir $script:ns $run
        if ($runRel.Length -eq 0) { $runRel = 'runs/' + $run }
        $runDir = Join-NSPath $script:ns ($runRel.Replace('/', [IO.Path]::DirectorySeparatorChar))
        $places.Add($runDir)
        $places.Add((Join-Path $runDir 'run'))
    }
    foreach ($place in $places) {
        $expected = Resolve-NSWriteTarget $place
        if ($null -ne $expected -and $Canon -ceq $expected) { return $true }
    }
    return $false
}

function Test-NSControlCandidateHits {
    param(
        [AllowEmptyString()][string]$Candidate,
        [AllowEmptyString()][string]$Full
    )
    $leaf = Split-Path -Leaf ($Candidate.Replace('/', [IO.Path]::DirectorySeparatorChar))
    $runRel = Get-NSControlDirRelative
    $bare = $Candidate
    if ($bare.StartsWith('./')) { $bare = $bare.Substring(2) }
    $bare = $bare.TrimEnd('/')
    $canon = $null
    if ((Test-NSControlBareName $Candidate) -and (Test-NSNightshiftDirContext $Full)) {
        $canon = Resolve-NSWriteTarget (Get-NSLayoutPath $script:ns (Get-NSControlKey $leaf))
    }
    elseif ($runRel.Length -gt 0 -and $bare -ceq $runRel -and (Test-NSNightshiftDirContext $Full)) {
        $canon = Resolve-NSWriteTarget (Get-NSLayoutPath $script:ns 'run')
    }
    else {
        $canon = Resolve-NSWriteTarget $Candidate
    }
    if (Test-NSControlRewriteHit $canon) {
        return $true
    }
    return ((Test-NSControlListHit $canon) -or (Test-NSControlDirHit $canon)) -and (Test-NSControlDeleteVerb $Full)
}

# A write target that still holds a variable counts by its file name.
function Test-NSControlWriteHit {
    param([AllowEmptyString()][string]$Target, [AllowEmptyString()][string]$Full)
    if ($Target.Contains('$') -or $Target.Contains([char]96)) {
        $leaf = $Target
        $slash = $Target.LastIndexOf('/')
        if ($slash -ge 0) { $leaf = $Target.Substring($slash + 1) }
        if ($leaf.StartsWith('./')) { $leaf = $leaf.Substring(2) }
        $leaf = $leaf.TrimEnd('/')
        if ($leaf -eq 'punch-list.md') { return (Test-NSControlDeleteVerb $Full) }
        return -not [string]::IsNullOrEmpty((Get-NSControlKey $leaf))
    }
    return (Test-NSControlCandidateHits $Target $Full)
}

# Words in a note are not writes. Only a redirection target, or a path given to a writing
# command, is judged, and a bare path from a file tool is already that target.
function Test-NSControlTarget {
    param([AllowEmptyString()][string]$Target)
    $normalized = $Target.Replace('\', '/')
    $stripped = $normalized.Replace('"', '').Replace("'", '')
    if (-not (Test-NSControlPrefilter $stripped)) {
        return $false
    }
    if ([string]::IsNullOrEmpty($script:ns)) {
        return $false
    }
    foreach ($write in @(Get-NSCommandWriteTargets $Target)) {
        if ([string]::IsNullOrWhiteSpace($write)) { continue }
        $write = $write.Replace('\', '/').Replace('"', '').Replace("'", '')
        if ([string]::IsNullOrWhiteSpace($write)) { continue }
        if (Test-NSControlWriteHit $write $stripped) { return $true }
    }
    return $false
}

function Convert-NSErePattern {
    param([Parameter(Mandatory = $true)][string]$Pattern)
    $result = $Pattern.Replace('[[:space:]]', '\s')
    $result = $result.Replace('[[:blank:]]', '[ \t]')
    $result = $result.Replace('[[:digit:]]', '\d')
    $result = $result.Replace('[[:alnum:]]', '[A-Za-z0-9]')
    $result = $result.Replace('[[:alpha:]]', '[A-Za-z]')
    $result = $result.Replace('[[:lower:]]', '[a-z]')
    $result = $result.Replace('[[:upper:]]', '[A-Z]')
    $result = $result.Replace('[[:xdigit:]]', '[A-Fa-f0-9]')
    if ($result -match '\[:[a-z]+:\]') {
        throw 'unmapped POSIX character class'
    }
    return $result
}

function New-NSRegex {
    param(
        [Parameter(Mandatory = $true)][string]$Pattern,
        [switch]$IgnoreCase
    )
    $options = [Text.RegularExpressions.RegexOptions]::Multiline
    if ($IgnoreCase) {
        $options = $options -bor [Text.RegularExpressions.RegexOptions]::IgnoreCase
    }
    return [Text.RegularExpressions.Regex]::new((Convert-NSErePattern $Pattern), $options)
}

function Test-NSGitVerb {
    param(
        [AllowEmptyString()][string]$Command,
        [Parameter(Mandatory = $true)][string]$Verb
    )
    return $Command -match '(?i)(^|[^A-Za-z0-9_-])git(?:\.exe)?([^A-Za-z0-9]|$)' `
        -and $Command -match ('(?i)(^|[^A-Za-z0-9_-]){0}([^A-Za-z0-9]|$)' -f [regex]::Escape($Verb))
}

function Resolve-NSCommandRepository {
    param(
        [Parameter(Mandatory = $true)][string]$Command,
        [Parameter(Mandatory = $true)][string]$BaseDirectory,
        [Parameter(Mandatory = $true)][string]$Workspace
    )
    $directory = $null
    if ($Command -match '(?i)\bgit(?:\.exe)?\s+-C\s+["'']?([^"''\s;&|]+)') {
        $directory = $Matches[1]
    }
    elseif ($Command -match '(?i)^\s*(?:cd|Set-Location)(?:\s+-LiteralPath)?\s+["'']?([^"''\s;&|]+)["'']?\s*(?:&&|;)') {
        $directory = $Matches[1]
    }
    if ($null -ne $directory) {
        if (-not [IO.Path]::IsPathRooted($directory)) {
            $directory = Join-Path $BaseDirectory $directory
        }
        $top = Invoke-NSGit $directory @('rev-parse', '--show-toplevel')
        if ([string]::IsNullOrWhiteSpace($top)) {
            return $null
        }
        return (Resolve-NSCanonicalPath $top)
    }

    $top = Invoke-NSGit $BaseDirectory @('rev-parse', '--show-toplevel')
    if (-not [string]::IsNullOrWhiteSpace($top)) {
        return (Resolve-NSCanonicalPath $top)
    }
    try {
        return Resolve-NSWorkTarget $Workspace
    }
    catch {
        return $null
    }
}

function Get-NSProspectiveGitPaths {
    param(
        [Parameter(Mandatory = $true)][string]$Repository,
        [Parameter(Mandatory = $true)][string]$Command,
        [Parameter(Mandatory = $true)][string]$Verb,
        [switch]$AsDiff
    )
    $gitDir = Invoke-NSGit $Repository @('rev-parse', '--absolute-git-dir')
    if ([string]::IsNullOrWhiteSpace($gitDir)) {
        return $null
    }
    $temp = Join-Path ([IO.Path]::GetTempPath()) ("ns-git-" + [guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path $temp -Force
    $index = Join-Path $gitDir 'index'
    $copy = Join-Path $temp 'index'
    if (Test-Path -LiteralPath $index -PathType Leaf) {
        Copy-Item -LiteralPath $index -Destination $copy -Force
    }
    $env:GIT_INDEX_FILE = $copy
    try {
        $before = Invoke-NSGitCommand $Repository @('ls-files', '--stage')
        $beforePaths = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
        foreach ($line in $before.Lines) {
            $tab = $line.IndexOf("`t")
            if ($tab -ge 0) {
                [void]$beforePaths.Add($line.Substring($tab + 1).Replace('\', '/'))
            }
        }
        $words = @($Command -split '\s+' | Where-Object { $_ -ne '' })
        $start = [array]::IndexOf($words, $Verb)
        if ($start -lt 0) { return $null }
        $form = 'index'
        $paths = New-Object System.Collections.Generic.List[string]
        $rest = $false
        $skip = $false
        foreach ($word in $words[($start + 1)..($words.Length - 1)]) {
            if ($skip) { $skip = $false; continue }
            if ($rest) {
                if ($word -ne 'MSG') { $paths.Add($word) }
                continue
            }
            switch -Regex ($word) {
                '^--$' { $rest = $true; break }
                '^(--all|-A)$' { $form = $(if ($Verb -eq 'add') { 'all' } else { 'tracked' }); break }
                '^(--update|-u)$' { $form = 'tracked'; break }
                '^(--include|-i)$' { if ($Verb -eq 'commit') { $form = 'include' }; break }
                '^(--only|-o)$' { if ($Verb -eq 'commit') { $form = 'only' }; break }
                '^(-m|--message|--file|--author|--date|--cleanup)$' { $skip = $true; break }
                '^(--message=|--file=|--author=|--date=|MSG)' { break }
                '^(--allow-empty|--allow-empty-message|--no-verify|--no-edit|--quiet|--signoff|-q|-s|-n|--no-gpg-sign|--verbose|-v|--force|-f|--ignore-missing|--refresh|--porcelain)$' { break }
                # .NET has no POSIX [[:alpha:]]; clustered shorts like -am must use [A-Za-z].
                '^-[A-Za-z]*a[A-Za-z]*$' { if ($Verb -eq 'commit') { $form = 'tracked' }; break }
                '^-[A-Za-z]*i[A-Za-z]*$' { if ($Verb -eq 'commit') { $form = 'include' }; break }
                '^-[A-Za-z]*o[A-Za-z]*$' { if ($Verb -eq 'commit') { $form = 'only' }; break }
                '^-[A-Za-z]*A[A-Za-z]*$' { if ($Verb -eq 'add') { $form = 'all' }; break }
                '^-[A-Za-z]*u[A-Za-z]*$' { if ($Verb -eq 'add') { $form = 'tracked' }; break }
                '^-' { return $null }
                default { if ($word -ne 'MSG') { $paths.Add($word) }; break }
            }
        }
        if ($Verb -eq 'commit' -and $paths.Count -gt 0 -and $form -eq 'index') { $form = 'only' }
        $replay = $null
        switch ("$Verb-$form") {
            'add-all' { $replay = Invoke-NSGitCommand $Repository @('add', '-A') }
            'add-tracked' { $replay = Invoke-NSGitCommand $Repository @('add', '-u') }
            'add-index' {
                if ($paths.Count -gt 0) { $replay = Invoke-NSGitCommand $Repository (@('add', '--') + @($paths)) }
                else { $replay = [pscustomobject]@{ ExitCode = 0 } }
            }
            'commit-index' { $replay = [pscustomobject]@{ ExitCode = 0 } }
            'commit-tracked' { $replay = Invoke-NSGitCommand $Repository @('add', '-u') }
            'commit-include' {
                if ($paths.Count -gt 0) { $replay = Invoke-NSGitCommand $Repository (@('add', '--') + @($paths)) }
                else { $replay = [pscustomobject]@{ ExitCode = 0 } }
            }
            'commit-only' {
                $replay = Invoke-NSGitCommand $Repository @('read-tree', 'HEAD')
                if ($null -eq $replay -or $replay.ExitCode -ne 0) {
                    $replay = Invoke-NSGitCommand $Repository @('read-tree', '--empty')
                }
                if ($null -ne $replay -and $replay.ExitCode -eq 0 -and $paths.Count -gt 0) {
                    $replay = Invoke-NSGitCommand $Repository (@('add', '--') + @($paths))
                }
            }
            default { return $null }
        }
        if ($null -eq $replay -or $replay.ExitCode -ne 0) {
            return $null
        }
        if ($AsDiff) {
            $diff = Get-NSGitDiffText $Repository @('diff', '--cached', '--no-ext-diff', 'HEAD')
            if ($null -eq $diff) {
                $diff = Get-NSGitDiffText $Repository @('diff', '--cached', '--no-ext-diff')
            }
            return $diff
        }
        $changed = New-Object System.Collections.Generic.List[string]
        if ($Verb -eq 'add') {
            $after = Invoke-NSGitCommand $Repository @('ls-files', '--stage')
            $afterPaths = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
            $beforeLines = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
            foreach ($line in $before.Lines) {
                [void]$beforeLines.Add($line)
            }
            foreach ($line in $after.Lines) {
                $tab = $line.IndexOf("`t")
                if ($tab -ge 0) {
                    $path = $line.Substring($tab + 1).Replace('\', '/')
                    [void]$afterPaths.Add($path)
                    if (-not $beforeLines.Contains($line)) {
                        $changed.Add($path)
                    }
                }
            }
            foreach ($path in $beforePaths) {
                if (-not $afterPaths.Contains($path)) {
                    $changed.Add($path)
                }
            }
            return @($changed | Select-Object -Unique)
        }
        $listed = Get-NSGitDiffText $Repository @('diff', '--cached', '--name-only', '--no-ext-diff', 'HEAD')
        if ($null -eq $listed) {
            $listed = Get-NSGitDiffText $Repository @('diff', '--cached', '--name-only', '--no-ext-diff')
        }
        if ([string]::IsNullOrEmpty($listed)) { return @() }
        return @($listed -split "(`r`n|`n|`0)" | Where-Object { -not [string]::IsNullOrEmpty($_) })
    }
    finally {
        Remove-Item -LiteralPath $env:GIT_INDEX_FILE -ErrorAction SilentlyContinue
        Remove-Item Env:GIT_INDEX_FILE -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Get-NSSubstitutions {
    param([AllowEmptyString()][string]$Line)
    $found = New-Object Collections.Generic.List[string]
    $rest = $Line
    while ($rest.Length -gt 0) {
        $dollar = $rest.IndexOf('$(')
        $tick = $rest.IndexOf([char]96)
        if ($dollar -lt 0 -and $tick -lt 0) { break }
        if ($dollar -ge 0 -and ($tick -lt 0 -or $dollar -lt $tick)) {
            $close = $rest.IndexOf(')', $dollar + 2)
            if ($close -lt 0) { break }
            $found.Add($rest.Substring($dollar, $close - $dollar + 1))
            $rest = $rest.Substring($close + 1)
            continue
        }
        $close = $rest.IndexOf([char]96, $tick + 1)
        if ($close -lt 0) { break }
        $found.Add($rest.Substring($tick, $close - $tick + 1))
        $rest = $rest.Substring($close + 1)
    }
    return ($found -join ' ')
}

function Test-NSHeredocDataWrite {
    param([AllowEmptyString()][string]$Line)
    if ([regex]::Matches($Line, '<<').Count -ne 1) { return $false }
    # The body goes to the command the heredoc is on: after &&, || or ;, that is the last one in
    # the list. Earlier commands are inspected as the opening line, which is always kept.
    $Line = ([regex]::Split($Line, '&&|\|\||;'))[-1]
    if ($Line.IndexOf('<<') -lt 0) { return $false }
    if ($Line -match '[|;$()]') { return $false }
    if ($Line.IndexOf([char]96) -ge 0) { return $false }
    if ($Line.Contains('&')) { return $false }
    $trim = $Line.TrimStart()
    if ($trim.Length -eq 0) { return $false }
    $word = ($trim -split '[ \t]', 2)[0]
    return ($word -ceq 'cat' -or $word -ceq 'tee')
}

function Remove-NSDataHeredocs {
    param([AllowEmptyString()][string]$Command)
    if ($Command.IndexOf('<<') -lt 0) { return $Command }
    $newline = "`n"
    if ($Command.Contains("`r`n")) { $newline = "`r`n" }
    $lines = [regex]::Split($Command, "`r?`n")
    $out = New-Object Collections.Generic.List[string]
    $open = $false
    $delim = ''
    $strip = $false
    $keep = $false
    foreach ($line in $lines) {
        if ($open) {
            $stripped = $line.TrimStart()
            if ($stripped -ceq $delim -or $line -ceq $delim) {
                $open = $false
                $out.Add($line)
                continue
            }
            if ($keep) {
                $kept = Get-NSSubstitutions $line
                if (-not [string]::IsNullOrEmpty($kept)) { $out.Add($kept) }
            }
            elseif (-not $strip) { $out.Add($line) }
            continue
        }
        $out.Add($line)
        $strip = $false
        $keep = $false
        $quoted = [regex]::Match($line, "<<-?[ \t]*'([^']*)'")
        if (-not $quoted.Success) { $quoted = [regex]::Match($line, '<<-?[ \t]*"([^"]*)"') }
        if ($quoted.Success) {
            $delim = $quoted.Groups[1].Value
            $open = $true
            if (Test-NSHeredocDataWrite $line) {
                $strip = $true
                $out.Add('NIGHTSHIFT_HEREDOC_BODY')
            }
            continue
        }
        $bare = [regex]::Match($line, '<<-?[ \t]*([A-Za-z_][A-Za-z0-9_]*)')
        if ($bare.Success -and (Test-NSHeredocDataWrite $line)) {
            $delim = $bare.Groups[1].Value
            $open = $true
            $keep = $true
        }
    }
    if ($open) { return $Command }
    $text = $out -join $newline
    if ($Command.EndsWith($newline) -and -not $text.EndsWith($newline)) { $text += $newline }
    if (-not $Command.EndsWith($newline) -and $text.EndsWith($newline)) {
        $text = $text.Substring(0, $text.Length - $newline.Length)
    }
    return $text
}

function Get-NSMaskDataLine {
    param([AllowEmptyString()][string]$Line)
    $tokens = New-Object Collections.Generic.List[string]
    $tok = New-Object Text.StringBuilder
    $quote = ''
    foreach ($c in $Line.ToCharArray()) {
        if (-not [string]::IsNullOrEmpty($quote)) {
            if ($c -ceq $quote) { $quote = '' } else { [void]$tok.Append($c) }
            continue
        }
        if ($c -ceq "'" -or $c -ceq '"') { $quote = [string]$c; continue }
        if ($c -ceq ' ' -or $c -ceq "`t") {
            if ($tok.Length -gt 0) { $tokens.Add($tok.ToString()); $tok.Length = 0 }
            continue
        }
        [void]$tok.Append($c)
    }
    if (-not [string]::IsNullOrEmpty($quote)) { return $Line }
    if ($tok.Length -gt 0) { $tokens.Add($tok.ToString()) }
    $out = New-Object Collections.Generic.List[string]
    $data = $false
    $redir = $false
    foreach ($token in $tokens) {
        if ($token -ceq '|' -or $token -ceq '||' -or $token -ceq ';' -or $token -ceq '&&' -or $token -ceq '&') {
            $data = $false
            $redir = $false
            $out.Add($token)
            continue
        }
        if ($redir) { $out.Add($token); $redir = $false; continue }
        if ($token -ceq '>' -or $token -ceq '>>' -or $token -ceq '<' -or $token -ceq '<<' -or $token -ceq '<<-') {
            $out.Add($token)
            $redir = $true
            continue
        }
        if ($data) {
            if ($token.Contains('$(') -or $token.IndexOf([char]96) -ge 0) { $out.Add($token) }
            continue
        }
        if ($token.Contains('=')) { $out.Add($token); continue }
        $out.Add($token)
        $base = $token
        $slash = $token.LastIndexOf('/')
        if ($slash -ge 0) { $base = $token.Substring($slash + 1) }
        if ($base -ceq 'echo' -or $base -ceq 'printf' -or $base -ceq 'grep' -or $base -ceq 'rg' -or $base -ceq 'egrep' -or $base -ceq 'fgrep') {
            $data = $true
        }
    }
    return ($out -join ' ')
}

function Remove-NSDataCommandArguments {
    param([AllowEmptyString()][string]$Command)
    $newline = "`n"
    if ($Command.Contains("`r`n")) { $newline = "`r`n" }
    $lines = [regex]::Split($Command, "`r?`n")
    $masked = New-Object Collections.Generic.List[string]
    foreach ($line in $lines) { $masked.Add((Get-NSMaskDataLine $line)) }
    $text = $masked -join $newline
    if ($Command.EndsWith($newline) -and -not $text.EndsWith($newline)) { $text += $newline }
    if (-not $Command.EndsWith($newline) -and $text.EndsWith($newline)) {
        $text = $text.Substring(0, $text.Length - $newline.Length)
    }
    return $text
}

function Remove-NSProjectPip {
    param([AllowEmptyString()][string]$Command)
    $boundary = '(^|[;&|(`\s''"`])'
    $text = [regex]::Replace($Command, ($boundary + '(\./)?(\.venv|venv)/bin/python[0-9.]*\s+-m\s+pip3?'), '${1}nsvenv')
    $text = [regex]::Replace($text, ($boundary + '(\./)?(\.venv|venv)/bin/pip3?'), '${1}nsvenv')
    return [regex]::Replace($text, ($boundary + 'uv\s+pip3?'), '${1}uv-tool')
}

function Convert-NSElevationText {
    param([AllowEmptyString()][string]$Command)
    return (Remove-NSProjectPip (Remove-NSDataCommandArguments (Remove-NSDataHeredocs $Command)))
}

function Remove-NSContainerPayload {
    param([AllowEmptyString()][string]$Command)
    $text = [regex]::Replace($Command, '(docker|podman|nerdctl)\s+(run|exec)\s+[^;&|]*', '$1 $2')
    $text = [regex]::Replace($text, 'docker\s+compose\s+(run|exec)\s+[^;&|]*', 'docker compose $1')
    return [regex]::Replace($text, 'docker-compose\s+(run|exec)\s+[^;&|]*', 'docker-compose $1')
}

# A simple quoted payload after eval or a shell -c. Hardening only: one pair of
# quotes, no nested parser, not a sandbox.
function Get-NSElevationInner {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Command)
    if ($Command -notmatch '(^|[;&|()\s])(eval|[A-Za-z0-9./_-]*sh\s+-[a-zA-Z]*c)\s') {
        return ''
    }
    if ($Command -match "eval\s+'([^']*)'") { return $Matches[1] }
    if ($Command -match 'eval\s+"([^"]*)"') { return $Matches[1] }
    if ($Command -match "[A-Za-z0-9./_-]*sh\s+-[a-zA-Z]*c\s+'([^']*)'") { return $Matches[1] }
    if ($Command -match '[A-Za-z0-9./_-]*sh\s+-[a-zA-Z]*c\s+"([^"]*)"') { return $Matches[1] }
    return ''
}

# Elevation gates creating system state, never using what already runs. The category patterns come
# from rules.elevation (or the shipped defaults) through Get-NSElevationPattern, which the
# permission preflight reads too, so the guard and the preflight cannot disagree about what a
# command needs. Whether tonight lifts a deny is Test-NSPolicyAllowed's answer alone - it carries
# the whole precedence table, including the exact-plan binding. A pattern the owner broke denies.
# A simple eval / sh -c quoted payload is matched as well as the outer text; that is hardening,
# not isolation.
function Get-NSElevationDenyReason {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Scrubbed,
        [Parameter(Mandatory = $true)][string]$Workspace
    )
    $full = Convert-NSElevationText $Scrubbed
    $free = Remove-NSContainerPayload $full
    $inner = Get-NSElevationInner $free
    if (-not [string]::IsNullOrEmpty($inner)) { $free = "$free $inner" }
    $inner = Get-NSElevationInner $full
    if (-not [string]::IsNullOrEmpty($inner)) { $full = "$full $inner" }
    foreach ($category in @('sudo', 'containers', 'global-packages', 'daemons', 'external-services')) {
        $pattern = [string](Get-NSElevationPattern -Workspace $Workspace -Category $category)
        if ([string]::IsNullOrEmpty($pattern)) { continue }
        try {
            $regex = New-NSRegex $pattern
        }
        catch {
            return "BLOCKED: elevation.$category.pattern is not a valid extended regular expression, so the guard it configures cannot run. Fix the pattern in $(Get-NSLayoutName $script:ns 'rules')."
        }
        $subject = $free
        if ($category -ceq 'containers') { $subject = $full }
        if (-not $regex.IsMatch($subject)) { continue }
        $status = Test-NSPolicyAllowed -Workspace $Workspace -Category $category -Command $Scrubbed
        if ($status -eq 0) { continue }
        $reason = "BLOCKED: this command needs the '$category' elevation category, which is denied for this shift."
        if ($status -eq 2) {
            return "$reason An exact-plan allowance exists but this command is not one of its approved commands."
        }
        return "$reason The owner allows it in $(Get-NSLayoutName $script:ns 'rules') (elevation.$category.policy) or for one shift in shift-policy.json before arming. Park the item in $(Get-NSLayoutName $script:ns 'parking-lot') as `"needs allowance: $category`" and keep working."
    }
    return ''
}

function Get-NSCommandDenyReason {
    param(
        [Parameter(Mandatory = $true)][string]$Command,
        [Parameter(Mandatory = $true)][string]$Scrubbed,
        [Parameter(Mandatory = $true)][string]$CurrentDirectory,
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowEmptyString()][string]$ProtectedDirectories,
        [AllowEmptyString()][string]$ExpectedEmail,
        [AllowEmptyString()][string]$NeverCommitPatterns,
        [AllowEmptyString()][string]$ForbiddenCommands
    )
    $forbiddenRegex = $null
    $neverRegex = $null
    if (-not [string]::IsNullOrEmpty($ForbiddenCommands)) {
        try {
            $forbiddenRegex = New-NSRegex $ForbiddenCommands
        }
        catch {
            return 'BLOCKED: NIGHTSHIFT_FORBIDDEN_COMMANDS is not a valid extended regular expression, so the guard it configures cannot run. Fix the pattern in your session settings.'
        }
    }
    if (-not [string]::IsNullOrEmpty($NeverCommitPatterns)) {
        try {
            $neverRegex = New-NSRegex $NeverCommitPatterns -IgnoreCase
        }
        catch {
            return 'BLOCKED: NIGHTSHIFT_NEVER_COMMIT_PATTERNS is not a valid extended regular expression, so the guard it configures cannot run. Fix the pattern in your session settings.'
        }
    }

    $isGitWrite = (Test-NSGitVerb $Scrubbed 'add') -or (Test-NSGitVerb $Scrubbed 'commit') `
        -or (Test-NSGitVerb $Scrubbed 'tag') -or (Test-NSGitVerb $Scrubbed 'remote')
    $pointsElsewhere = [regex]::IsMatch($Scrubbed, '--git-dir|--work-tree',
        [Text.RegularExpressions.RegexOptions]::IgnoreCase)
    if ($pointsElsewhere -and [regex]::IsMatch($Scrubbed, '(?i)(^|[^A-Za-z0-9_-])git(?:\.exe)?([^A-Za-z0-9]|$)')) {
        if ([regex]::IsMatch($Scrubbed, '(?i)(^|[^A-Za-z0-9_-])add([^A-Za-z0-9]|$)') `
            -and -not [string]::IsNullOrEmpty($ProtectedDirectories)) {
            return 'BLOCKED: --git-dir/--work-tree point this add somewhere the protected-directory guard cannot verify. Run it from inside the repository instead.'
        }
        if ([regex]::IsMatch($Scrubbed, '(?i)(^|[^A-Za-z0-9_-])commit([^A-Za-z0-9]|$)') `
            -and (-not [string]::IsNullOrEmpty($ExpectedEmail) -or $null -ne $neverRegex)) {
            return 'BLOCKED: --git-dir/--work-tree point this commit somewhere the configured commit guards cannot verify. Run the commit from inside the repository instead.'
        }
    }
    if ($isGitWrite -and -not [string]::IsNullOrEmpty($ProtectedDirectories)) {
        $verb = $null
        if (Test-NSGitVerb $Scrubbed 'add') { $verb = 'add' }
        if (Test-NSGitVerb $Scrubbed 'commit') { $verb = 'commit' }
        if ($null -ne $verb) {
            if ($pointsElsewhere) {
                return "BLOCKED: --git-dir/--work-tree point this $verb somewhere the protected-directory guard cannot verify. Run it from inside the repository instead."
            }
            $repository = Resolve-NSCommandRepository $Command $CurrentDirectory $Workspace
            if ([string]::IsNullOrEmpty($repository)) {
                return "BLOCKED: cannot tell which Git repository this $verb targets, so the protected-directory guard cannot run. Run it from inside the repository."
            }
            $paths = Get-NSProspectiveGitPaths $repository $Scrubbed $verb
            if ($null -eq $paths) {
                return "BLOCKED: this $verb uses a form the protected-directory guard cannot verify. Do not retry a rephrased form."
            }
            foreach ($path in $paths) {
                foreach ($directory in ($ProtectedDirectories -split '[\s|]+')) {
                    if ([string]::IsNullOrEmpty($directory)) { continue }
                    $normalized = $path.Replace('\', '/').TrimStart('./')
                    if ($normalized -eq $directory -or $normalized.StartsWith("$directory/") `
                        -or $normalized.EndsWith("/$directory") -or $normalized -match "/$([regex]::Escape($directory))/") {
                        return "BLOCKED: never git add/commit/tag/remote inside '$directory' (a protected directory). Do not retry a rephrased form."
                    }
                }
            }
        }
        else {
            $tokens = $Scrubbed -split '\s+'
            foreach ($directory in ($ProtectedDirectories -split '[\s|]+')) {
                if ([string]::IsNullOrEmpty($directory)) { continue }
                foreach ($token in $tokens) {
                    $clean = $token.Trim("'`"")
                    $parts = $clean.Replace('\', '/').Split('/')
                    if ($parts -contains $directory -or $clean -like "*=$directory" -or $clean -like "*=$directory/*") {
                        return "BLOCKED: never git add/commit/tag/remote inside '$directory' (a protected directory). Do not retry a rephrased form."
                    }
                }
            }
        }
    }

    $isCommit = Test-NSGitVerb $Scrubbed 'commit'
    if ($isCommit -and (-not [string]::IsNullOrEmpty($ExpectedEmail) -or $null -ne $neverRegex)) {
        if ($pointsElsewhere) {
            return 'BLOCKED: --git-dir/--work-tree point this commit somewhere the configured commit guards cannot verify. Run the commit from inside the repository instead.'
        }
        if (-not [string]::IsNullOrEmpty($ExpectedEmail) `
            -and $Scrubbed -match '(?i)-c\s*user\.email=|--author|GIT_(AUTHOR|COMMITTER)_EMAIL=|\$env:GIT_(AUTHOR|COMMITTER)_EMAIL') {
            return "BLOCKED: this commit overrides the author identity on the command line, which the expected-identity guard cannot verify. Commit with the repository's configured identity."
        }
        $repository = Resolve-NSCommandRepository $Command $CurrentDirectory $Workspace
        if ([string]::IsNullOrEmpty($repository)) {
            return 'BLOCKED: cannot tell which Git repository this commit targets, so the configured commit guards cannot run. Run the commit from inside the repository.'
        }
        if (-not [string]::IsNullOrEmpty($ExpectedEmail)) {
            $email = Invoke-NSGit $repository @('config', 'user.email')
            if ($email -ne $ExpectedEmail) {
                return "BLOCKED: committer identity ('$email') is not the expected '$ExpectedEmail'. Fix git config user.email, then retry."
            }
        }
        if ($null -ne $neverRegex) {
            $diff = Get-NSProspectiveGitPaths $repository $Scrubbed 'commit' -AsDiff
            if ($null -eq $diff) {
                return 'BLOCKED: this commit uses a form the never-commit guard cannot verify. Do not retry a rephrased form.'
            }
            if ($neverRegex.IsMatch([string]$diff)) {
                return 'BLOCKED: the diff this commit would write matches a never-commit pattern. Remove it, restage, retry. Do not weaken the pattern list.'
            }
        }
    }

    if ($null -ne $forbiddenRegex -and $forbiddenRegex.IsMatch($Scrubbed)) {
        return "BLOCKED: the command matches the owner's forbidden list for this shift. Find another way, or park the task with a note in $(Get-NSLayoutName $script:ns 'parking-lot') and keep working. Do not retry a rephrased form."
    }

    # forbiddenCommands is the owner's own list and stays independent of the categories: a command
    # can clear it and still need an allowance the shift does not hold.
    return (Get-NSElevationDenyReason -Scrubbed $Scrubbed -Workspace $Workspace)
}

# Test-NSPlanRoomDirectoryTarget <target> - deleting the state or runtime folder removes the marker.
function Test-NSPlanRoomDirectoryTarget {
    param([AllowEmptyString()][string]$Target)
    $t = $Target.Replace('\', '/').Replace('"', '').Replace("'", '')
    if (Test-NSControlDeleteVerb $t) {
        $root = Resolve-NSWriteTarget $script:ns
        foreach ($candidate in ($t -split '[\s;&|<>()]+')) {
            $canon = Resolve-NSWriteTarget $candidate
            if ($null -ne $canon -and ($canon -ceq $root -or (Test-NSControlDirHit $canon))) { return $true }
        }
    }
    return $false
}

# Test-NSRestrictedAllows <tool> <targets> <command> <mode> - whether a restricted mode lets this call
# through: a reading tool, an allowed command, or a file tool writing only where the mode may write.
# A tool this guard cannot classify is denied. Mirrors ns_hardhat_restricted_allows.
function Test-NSRestrictedAllows {
    param([AllowEmptyString()][string]$Tool, [AllowEmptyCollection()][object[]]$Targets = @(),
          [AllowEmptyString()][string]$Command, [Parameter(Mandatory = $true)][string]$Mode)
    if ($Tool -in @('Read', 'Grep', 'Glob', 'LS', 'NotebookRead', 'TodoWrite', 'WebFetch', 'WebSearch', 'ToolSearch', 'Skill')) { return $true }
    if ($Tool -in @('Bash', 'PowerShell', 'Shell')) { return (Test-NSRestrictedCommand (Remove-NSCommitMessage $Command) $Mode) }
    if ($Tool -notin @('Edit', 'Write', 'MultiEdit', 'NotebookEdit', 'apply_patch')) { return $false }
    $keys = $(switch ($Mode) { 'wrapup' { @('receipts', 'punch-list', 'parking-lot', 'parked', 'snag-log') } default { @() } })
    $paths = @(foreach ($key in $keys) {
            if (-not (Test-NSLayoutKey $script:ns $key)) { continue }
            Get-NSLayoutPath $script:ns $key
        })
    if ($Mode -ceq 'plan') {
        $paths = @((Get-NSPlanRoomPlace $script:ns)) + @(foreach ($key in @('plan-record', 'parking-lot', 'parked', 'snag-log')) {
                if (-not (Test-NSLayoutKey $script:ns $key)) { continue }
                Get-NSLayoutPath $script:ns $key
            })
    }
    $places = @(foreach ($path in $paths) {
            $canon = Resolve-NSWriteTarget $path
            if ($null -ne $canon) { $canon } else { $path }
        })
    foreach ($target in $Targets) {
        $canon = Resolve-NSWriteTarget ([string]$target)
        if ($null -eq $canon -or (Test-NSReparsePoint $canon)) { return $false }
        $inside = $false
        foreach ($place in $places) {
            if ($canon -eq $place -or $canon.StartsWith($place + [IO.Path]::DirectorySeparatorChar)) { $inside = $true; break }
        }
        if (-not $inside) { return $false }
    }
    return $true
}

if ($env:NIGHTSHIFT_HARDHAT_LIB -eq '1') {
    return
}

if (Test-NSHookIdle $hostData) { exit 0 }

$raw = Get-NSStdinText -Piped $HookJson
if ([string]::IsNullOrWhiteSpace($raw)) {
    $raw = Get-NSStdinText -Piped (($input | ForEach-Object { $_ }) -join "`n")
}
$payload = $null
if (-not [string]::IsNullOrWhiteSpace($raw)) {
    try {
        $payload = $raw | ConvertFrom-Json -ErrorAction Stop
    }
    catch {
        $payload = $null
    }
}

$tool = [string](Get-NSPayloadPath $payload $hostData['IN_TOOL'])
$toolInput = Get-PropertyValue $payload 'tool_input' $null
$command = [string](Get-PropertyValue $toolInput 'command')
if ([string]::IsNullOrEmpty($command)) {
    $command = [string](Get-PropertyValue $toolInput 'script')
}
$cwd = [string](Get-PropertyValue $payload 'cwd' ([Environment]::CurrentDirectory))
$sessionId = Get-NSPayloadPath $payload $hostData['IN_SESSION']
$transcript = [string](Get-NSPayloadPath $payload $hostData['IN_TRANSCRIPT'])

$hostRoot = Get-NSHostProjectDir $hostData $payload

try {
    $workspace = Resolve-NSWorkspaceRoot $hostRoot
}
catch {
    Write-Deny 'BLOCKED: .nightshift-link is invalid. Open the correct project task or repair the explicit link to an absolute workspace containing .nightshift/.'
}

$stateKind = Get-NSStateKind $workspace
if ($stateKind -in @('malformed', 'future')) {
    Write-Deny ('BLOCKED: ' + (Get-NSStateRefuseMessage $stateKind))
}

$ns = Join-Path $workspace '.nightshift'
$script:cwd = $cwd
try {
    $script:ns = Resolve-NSPhysicalDirectory $ns
}
catch {
    try {
        $script:ns = Resolve-NSCanonicalPath $ns
    }
    catch {
        $script:ns = $ns
    }
}
# The run this session works on, before any file of one run is resolved.
Select-NSSessionRun $ns $sessionId
$punch = Get-NSLayoutPath $ns 'punch-list'
$armed = Get-NSLayoutPath $ns 'armed'
$ended = Get-NSLayoutPath $ns 'ended'
$endedReal = (Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended)
$active = Test-NSHardhatActive $ns

$nonce = [string]$env:NIGHTSHIFT_LEASE_NONCE
$generation = [string]$env:NIGHTSHIFT_LEASE_GENERATION
$revival = $env:NIGHTSHIFT_REVIVAL -eq '1'

# A host plugin loaded inside another host's conversation stands down; that host's own copy owns
# the surface.
$standsDown = [bool](Get-Command Test-NSHostStandsDown -ErrorAction SilentlyContinue) -and
    (Test-NSHostStandsDown -NightshiftDir $script:ns -Transcript $transcript)

# Which copy of the plugin answered this session. A second copy running the same hooks is what Start
# refuses and Doctor names; a copy that stands down is not one.
if (-not $standsDown) {
    try { Add-NSHookCopyNote $script:ns $HostName $sessionId (Join-Path $PSScriptRoot '../..') }
    catch { [Console]::Error.WriteLine('nightshift: plugin copy not recorded - ' + $_.Exception.Message) }
}

# The plan room holds whether or not a shift is armed: planning comes before the shift.
# Mirrors ns_hardhat_plan_room_reason.
if (Test-NSPlanRoomOpen $script:ns) {
    $planProbe = (($tool -in @('Bash', 'Shell')) -and $command -ceq ': nightshift-plan-probe') -or
        ($tool -eq 'PowerShell' -and $command -ceq "`$null = 'nightshift-plan-probe'")
    if ($planProbe) {
        if ($active -and -not [string]::IsNullOrEmpty($sessionId) -and (Get-NSPlanRoomLine $script:ns 1).Length -eq 0) {
            $shiftSession = Read-NSSession $script:ns
            if ($null -ne $shiftSession -and $shiftSession.SessionId -ceq $sessionId) {
                $null = Undo-NSPlanRoomEntry $script:ns $sessionId
                Write-Deny (Get-NSPlanRoomOnShiftMessage)
            }
        }
        if (Set-NSPlanRoomBinding $script:ns $sessionId $HostName) { exit 0 }
        Write-Deny 'BLOCKED: the plan room is bound to another conversation. Open that conversation to plan, or the owner leaves the plan room with /nightshift:plan-exit.'
    }
    $planTargets = @(Get-NSPayloadTargets $toolInput $tool $command)
    if ($tool -in @('Bash', 'PowerShell', 'Shell')) { $planTargets += $command }
    foreach ($target in $planTargets) {
        if ((Test-NSPlanRoomTarget ([string]$target)) -or (Test-NSPlanRoomDirectoryTarget ([string]$target))) { Write-Deny (Get-NSPlanRoomMarkerMessage) }
    }
    # The bound room refuses only an edit tool writing outside the plan's places, a command writing
    # the rules file, and a call on the owner's planRoom lists. Mirrors ns_hardhat_plan_room_denial.
    if (Test-NSPlanRoomBinds $script:ns $sessionId) {
        if ($tool -in @('Edit', 'Write', 'MultiEdit', 'NotebookEdit', 'apply_patch')) {
            if (-not (Test-NSRestrictedAllows $tool $planTargets $command 'plan')) { Write-Deny (Get-NSPlanRoomMessage $script:ns) }
        }
        elseif ($tool -in @('Bash', 'PowerShell', 'Shell')) {
            $planCommand = Remove-NSCommitMessage $command
            if (Test-NSRulesTarget $planCommand) { Write-Deny (Get-NSPlanRoomRulesMessage $script:ns) }
            $planBlock = Get-NSPlanRoomBlockedCommand $script:ns $planCommand
            if ($planBlock.ContainsKey('Error')) { Write-Deny ('BLOCKED: the plan room cannot read its command list: ' + $planBlock.Error + '. Fix ' + (Get-NSLayoutName $script:ns 'rules') + ' or run Setup again.') }
            if ($planBlock.Matched) { Write-Deny (Get-NSPlanRoomBlockMessage $script:ns 'blockedCommands' $planBlock.Entry) }
        }
        else {
            $planBlock = Get-NSPlanRoomBlockedTool $script:ns $tool
            if ($planBlock.ContainsKey('Error')) { Write-Deny ('BLOCKED: the plan room cannot read its tool list: ' + $planBlock.Error + '. Fix ' + (Get-NSLayoutName $script:ns 'rules') + ' or run Setup again.') }
            if ($planBlock.Matched) { Write-Deny (Get-NSPlanRoomBlockMessage $script:ns 'blockedTools' $planBlock.Entry) }
        }
    }
}

if (-not $active) {
    if ($revival -and (-not (Test-NSLeaseNonce $ns $HostName $nonce $generation) `
        -or -not (Test-Path -LiteralPath $armed -PathType Leaf) `
        -or -not (Test-Path -LiteralPath $punch -PathType Leaf) `
        -or $endedReal)) {
        Write-Deny 'BLOCKED: this recovered worker no longer owns an active shift. Do not continue after clock-out.'
    }
    exit 0
}

# A payload that is not a JSON object hides what the call would do from every guard below. The
# refusal is recorded once in this shift's log, so the owner sees it in the morning. Mirrors
# ns_hardhat_refuse_unreadable.
if ($null -eq $payload -or $payload -isnot [Management.Automation.PSCustomObject]) {
    $unreadableLog = 'hardhat: the host sent a hook payload that is not a JSON object, and the call was refused'
    try {
        $shiftLog = Get-NSLayoutPath $script:ns 'shift-log'
        $logged = (Test-Path -LiteralPath $shiftLog -PathType Leaf) -and ([IO.File]::ReadAllText($shiftLog)).Contains($unreadableLog)
        if (-not $logged) { Write-NSControlLog $script:ns $unreadableLog }
    }
    catch { [Console]::Error.WriteLine('nightshift: shift log not written - ' + $_.Exception.Message) }
    Write-Deny 'BLOCKED: the hook payload is unreadable while a shift is active. Retry after the host can provide valid hook JSON.'
}

$targets = @(Get-NSPayloadTargets $toolInput $tool $command)
foreach ($target in $targets) {
    if (Test-NSLeaseTarget ([string]$target)) {
        Write-Deny 'BLOCKED: the process lease is runtime-owned, as is its mutex identity. Do not read, delete, or rewrite either file; issue STOP from another session if ownership must be reset.'
    }
}

if ($tool -in @('Bash', 'PowerShell')) {
    if (Test-NSTrustedShiftControl -Command $command -PluginRoot "$pluginRoot" -Workspace $workspace) {
        exit 0
    }
}

if ($standsDown) {
    exit 0
}

$bindingProbe = ($tool -in @('Bash', 'PowerShell')) -and (
    $command.Trim() -in @(': nightshift-binding-probe', "`$null = 'nightshift-binding-probe'")
)

$unbound = Resolve-NSShiftUnbound -NightshiftDir $ns -HostName $HostName `
    -Nonce $nonce -Generation $generation -Revival $revival -Mode hardhat `
    -SessionId $sessionId -BindingProbe $bindingProbe
if ($unbound.Status -eq 'Pass') { exit 0 }
if ($unbound.Status -eq 'Fail') { Write-Deny $unbound.Message }

# A host whose interactive process ancestry this hook can vouch for records that process; elsewhere
# those lines stay empty.
$processId = ''
$processStart = ''
if ($hostData['VOUCHES_ANCESTRY'] -eq '1') {
    $hostProcess = Get-NSHostProcess $HostName
    $processId = if ($null -eq $hostProcess) { '' } else { [string]$hostProcess.Id }
    $processStart = if ($null -eq $hostProcess) { '' } else { [string]$hostProcess.Start }
}

# On Windows PowerShell is a shell tool on every host.
$bindingTools = @(Get-NSHostList $hostData 'BINDING_TOOLS') + @('PowerShell')

$session = Read-NSSession $ns
if ($null -eq $session -and -not [string]::IsNullOrEmpty($sessionId) -and $tool -in $bindingTools) {
    $sessionHost = if (Get-Command Get-NSHostSessionHost -ErrorAction SilentlyContinue) { Get-NSHostSessionHost $transcript } else { $HostName }
    $null = Claim-NSSession $ns $sessionId $transcript $processId $processStart $sessionHost
}

$rebind = Resolve-NSShiftRebind -NightshiftDir $ns -HostName $HostName `
    -SessionId $sessionId -Transcript $transcript -ProcessId $processId `
    -ProcessStart $processStart -Nonce $nonce -Generation $generation `
    -Revival $revival -Mode hardhat
if ($rebind.Status -eq 'Pass') { exit 0 }
if ($rebind.Status -eq 'Fail') { Write-Deny $rebind.Message }
$session = $rebind.Session

if ($bindingProbe) {
    if ([string]::IsNullOrEmpty($sessionId) -or $null -eq $session) {
        Write-Deny 'BLOCKED: Start could not bind this session atomically. Issue STOP, inspect with Doctor, and retry Start.'
    }
    if ($session.SessionId -ne $sessionId) {
        Write-Deny 'BLOCKED: another session already owns this shift. Reopen that conversation or issue STOP before running Start again.'
    }
}

$owned = Resolve-NSShiftAuthorize -NightshiftDir $ns -HostName $HostName `
    -SessionId $sessionId -ProcessId $processId -ProcessStart $processStart `
    -Nonce $nonce -Generation $generation -Revival $revival -Mode hardhat `
    -Session $session
if ($owned.Status -eq 'Pass') { exit 0 }
if ($owned.Status -eq 'Fail') { Write-Deny $owned.Message }
$session = $owned.Session

try {
    $toolRules = Get-NSToolRules $workspace ([string]$env:NIGHTSHIFT_TOOL_RULES)
}
catch {
    Write-Deny "BLOCKED: toolDeny is not a JSON object of string values, so the tool rules cannot run. Fix $(Get-NSLayoutName $script:ns 'rules') or run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)."
}

$readingRules = $tool -in @(
    'Read', 'Grep', 'Glob', 'LS', 'NotebookRead', 'WebFetch', 'WebSearch', 'ToolSearch'
) -or $tool -match '(?i)read'
if (-not $readingRules -and -not (Test-NSInertParkingLotWrite $tool $toolInput $command)) {
    $rulesHit = $false
    if ($tool -in @('Bash', 'PowerShell', 'Shell')) {
        if (Test-NSRulesTarget $command) { $rulesHit = $true }
        $appendTarget = Get-NSLiteralAppendTarget $command
        if (-not [string]::IsNullOrEmpty($appendTarget) -and (Test-NSWriteTargetReachesRules $appendTarget)) {
            $rulesHit = $true
        }
    }
    foreach ($target in $targets) {
        if ((Test-NSRulesTarget ([string]$target)) -or (Test-NSWriteTargetReachesRules ([string]$target))) {
            $rulesHit = $true
        }
    }
    if ($rulesHit) {
        Write-Deny "BLOCKED: the rules file is the owner's - the night does not rewrite its own rules. Park the need in $(Get-NSLayoutName $script:ns 'parking-lot') and keep working."
    }
}

$controlPassive = $tool -in @(
    'Read', 'Grep', 'Glob', 'LS', 'WebFetch', 'WebSearch', 'Task', 'TodoWrite',
    'AskQuestion', 'AskUserQuestion', 'request_user_input', 'NotebookRead'
) -or $tool -match '(?i)read'
if (-not $controlPassive) {
    foreach ($target in $targets) {
        if (Test-NSControlTarget ([string]$target)) {
            Write-Deny "BLOCKED: shift control files are owner-owned while the night is armed. Do not delete or forge .shift-armed, .ended, STOP, .shift-session, work-target, work-mode, shift-policy.json, shift-defaults.json, or deadline, and do not delete the punch list. Park the need in $(Get-NSLayoutName $script:ns 'parking-lot') and keep working."
        }
    }
}

# A spent hard budget leaves only wrap-up until its item is closed.
$budgetLabel = Get-NSBudgetHardOpen $script:ns
if ($budgetLabel.Length -gt 0 -and -not (Test-NSRestrictedAllows $tool @($targets) $command 'wrapup')) {
    Write-Deny ("BLOCKED: $budgetLabel reached its hard budget. " + (Get-NSBudgetWrapup $budgetLabel))
}

if ($tool -in @('AskQuestion', 'AskUserQuestion', 'request_user_input')) {
    $property = if ($null -eq $toolRules) { $null } else { $toolRules.PSObject.Properties[$tool] }
    if ($null -eq $property) {
        Write-Deny "BLOCKED: toolDeny is missing the required '$tool' entry. Add that exact host tool name to $(Get-NSLayoutName $script:ns 'rules') with a denial message, or use an empty string to allow it; run Setup again (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex) to review the current template."
    }
    if (-not [string]::IsNullOrEmpty([string]$property.Value)) {
        Write-Deny ([string]$property.Value)
    }
    exit 0
}

if ($null -ne $toolRules -and -not [string]::IsNullOrEmpty($tool)) {
    $property = $toolRules.PSObject.Properties[$tool]
    if ($null -ne $property -and -not [string]::IsNullOrEmpty([string]$property.Value)) {
        Write-Deny ([string]$property.Value)
    }
}

if ($tool -in @('Bash', 'PowerShell')) {
    $scrubbed = Remove-NSCommitMessage $command
    $reason = Get-NSCommandDenyReason -Command $command -Scrubbed $scrubbed `
        -CurrentDirectory $cwd -Workspace $workspace `
        -ProtectedDirectories (Get-NSRule $workspace 'protectedDirs' ([string]$env:NIGHTSHIFT_PROTECTED_DIRS)) `
        -ExpectedEmail (Get-NSRule $workspace 'expectedEmail' ([string]$env:NIGHTSHIFT_EXPECTED_EMAIL)) `
        -NeverCommitPatterns (Get-NSRule $workspace 'neverCommitPatterns' ([string]$env:NIGHTSHIFT_NEVER_COMMIT_PATTERNS)) `
        -ForbiddenCommands (Get-NSRule $workspace 'forbiddenCommands' ([string]$env:NIGHTSHIFT_FORBIDDEN_COMMANDS))
    if (-not [string]::IsNullOrEmpty($reason)) {
        Write-Deny $reason
    }
}

exit 0
