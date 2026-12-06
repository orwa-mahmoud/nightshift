# workers.ps1 - who does the work, on a project and on one item. Mirrors workers.sh.
#   workers.ps1 -Project DIR
#   workers.ps1 -Project DIR -Role coordinator|helper|reviewer [-HostName H] [-Model N] [-Effort L]
#   workers.ps1 -Project DIR (-Plan NAME | -Run NAME) -Item ID
#       [-Worker SPEC] [-Review SPEC] [-Fallback SPEC]
# A spec is what follows the colon on the item line. Review may be none. A fallback
# spec joins entries with ';' or the word then. An empty spec removes the line.
# Exit: 0 done - 1 usage or the file could not be written - 2 refused

[CmdletBinding()]
param(
    [string]$Project = '',
    [string]$Role = '',
    [string]$HostName = '',
    [string]$Model = '',
    [string]$Effort = '',
    [string]$Plan = '',
    [string]$Run = '',
    [string]$Item = '',
    [string]$Worker = '',
    [string]$Review = '',
    [string]$Fallback = ''
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}
$script:WorkersUtf8 = New-Object Text.UTF8Encoding($false)

function Stop-Workers {
    param([int]$Code, [string]$Message, [string]$Fix = '')
    [Console]::Error.WriteLine('workers: ' + $Message)
    if ($Fix.Length -gt 0) { [Console]::Error.WriteLine('workers: ' + $Fix) }
    exit $Code
}

function Write-WorkersLine {
    param([string]$Text)
    [Console]::Out.WriteLine($Text)
}

$pluginRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).ProviderPath
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
[Console]::OutputEncoding = $script:WorkersUtf8

$script:Seat = @{ Kind = 'seat'; Host = ''; Model = ''; Effort = '' }

function Set-NSSeat {
    param([string]$Kind, [string]$HostValue, [string]$ModelValue, [string]$EffortValue)
    $script:Seat.Kind = $Kind
    $script:Seat.Host = $HostValue
    $script:Seat.Model = $ModelValue
    $script:Seat.Effort = $EffortValue
}

function Test-NSKnownHost {
    param([string]$Name)
    return (@(Get-NSHostNames) -ccontains $Name)
}

function Split-NSSpecWords {
    param([string]$Spec)
    return @($Spec.Split([char[]]@(32, 9), [StringSplitOptions]::RemoveEmptyEntries))
}

# Parse one spec into $script:Seat. False when it is not a host line or `none`.
function Test-NSSeatSpec {
    param([string]$Spec)
    $text = $Spec.Trim()
    Set-NSSeat 'seat' '' '' ''
    if ($text.Length -eq 0 -or $text.Contains("`n") -or $text.Contains("`r")) { return $false }
    if ($text -ceq 'none') {
        Set-NSSeat 'none' '' '' ''
        return $true
    }
    $words = @(Split-NSSpecWords $text)
    if ($words.Count -lt 1) { return $false }
    if (-not (Test-NSKnownHost $words[0])) { return $false }
    $model = ''
    $effort = ''
    $index = 1
    while ($index -lt $words.Count) {
        if ($words[$index] -ceq 'model') {
            if ($index + 1 -ge $words.Count) { return $false }
            if (-not (Test-NSWorkerNameOk $words[$index + 1])) { return $false }
            $model = $words[$index + 1]
            $index += 2
            continue
        }
        if ($words[$index] -ceq 'effort') {
            if ($index + 1 -ge $words.Count) { return $false }
            if (-not (Test-NSWorkerNameOk $words[$index + 1])) { return $false }
            $effort = $words[$index + 1]
            $index += 2
            continue
        }
        return $false
    }
    if ($effort.Length -gt 0 -and $model.Length -eq 0) { return $false }
    Set-NSSeat 'seat' $words[0] $model $effort
    return $true
}

function Get-NSSeatText {
    if ($script:Seat.Kind -ceq 'none') { return 'none' }
    $line = [string]$script:Seat.Host
    if ([string]$script:Seat.Model -ne '') { $line = $line + ' model ' + [string]$script:Seat.Model }
    if ([string]$script:Seat.Effort -ne '') { $line = $line + ' effort ' + [string]$script:Seat.Effort }
    return $line
}

function Get-NSCanonSeat {
    param([string]$Spec)
    if (-not (Test-NSSeatSpec $Spec)) { return $null }
    if ($script:Seat.Kind -ceq 'none') { return $null }
    return (Get-NSSeatText)
}

function Get-NSCanonReview {
    param([string]$Spec)
    if (-not (Test-NSSeatSpec $Spec)) { return $null }
    return (Get-NSSeatText)
}

function Get-NSCanonFallback {
    param([string]$Spec)
    $parts = @($Spec.Replace(' then ', ';').Split([char]';'))
    $canon = New-Object System.Collections.Generic.List[string]
    foreach ($part in $parts) {
        $piece = $part.Trim()
        if ($piece.Length -eq 0) { continue }
        $one = Get-NSCanonSeat $piece
        if ($null -eq $one) { return $null }
        $canon.Add($one)
    }
    if ($canon.Count -eq 0) { return $null }
    return ($canon -join '; ')
}

function Test-AnyShiftLive {
    param([string]$NightshiftDir)
    $saved = $env:NIGHTSHIFT_RUN
    Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue
    try { return [bool](Test-NSLayoutLive $NightshiftDir) }
    finally {
        if ([string]::IsNullOrEmpty($saved)) { Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue }
        else { $env:NIGHTSHIFT_RUN = $saved }
    }
}

function Get-NSRoleText {
    param($RoleMap, [string]$Key)
    if (-not ($RoleMap -is [Collections.IDictionary])) { return '' }
    if (-not $RoleMap.Contains($Key)) { return '' }
    $value = $RoleMap[$Key]
    if ($value -is [string]) { return $value }
    if ($null -eq $value) { return '' }
    return ''
}

function Set-NSRoleText {
    param($RoleMap, [string]$Key, [string]$Value)
    if ($RoleMap.Contains($Key)) { $RoleMap[$Key] = $Value }
    else { $RoleMap.Add($Key, $Value) }
}

function Read-WorkersText {
    param([string]$Path)
    return [IO.File]::ReadAllText($Path, $script:WorkersUtf8)
}

function Write-WorkersText {
    param([string]$Path, [string]$Text)
    $tmp = $Path + '.tmp.' + $PID
    try {
        [IO.File]::WriteAllText($tmp, $Text, $script:WorkersUtf8)
        if (Test-Path -LiteralPath $Path -PathType Leaf) {
            [IO.File]::Replace($tmp, $Path, [NullString]::Value)
        }
        else {
            [IO.File]::Move($tmp, $Path)
        }
        return $true
    }
    catch {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
        return $false
    }
}

function Get-ItemFile {
    param([string]$NightshiftDir)
    if ($Plan.Length -gt 0 -and $Run.Length -gt 0) { Stop-Workers 1 'pass --plan or --run, not both' }
    if ($Plan.Length -gt 0) {
        if (-not (Test-NSLayoutKey $NightshiftDir 'plans')) {
            Stop-Workers 2 'this workspace keeps plans in its drafting table; ns migrate-state moves it to the layout with plan files'
        }
        $key = Get-NSReceiptSlug $Plan
        if ([string]::IsNullOrEmpty($key)) { Stop-Workers 2 'that plan name has nothing to name a file by' }
        $dir = Get-NSLayoutPath $NightshiftDir 'plans'
        $path = Join-Path $dir ($key + '.md')
        if ((Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) {
            Stop-Workers 2 "no plan named $Plan"
        }
        return $path
    }
    if ($Run.Length -gt 0) {
        if (-not (Test-NSLayoutPerRun $NightshiftDir 'punch-list')) {
            Stop-Workers 2 '--run needs a workspace that keeps named runs'
        }
        if ([string]::IsNullOrEmpty((Get-NSLayoutRunDir $NightshiftDir $Run))) {
            Stop-Workers 2 "no run named $Run"
        }
        $env:NIGHTSHIFT_RUN = $Run
        $path = Get-NSLayoutPath $NightshiftDir 'punch-list'
        if ((Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) {
            Stop-Workers 2 "no punch list for $Run"
        }
        return $path
    }
    Stop-Workers 1 'pass --plan or --run with --item'
}

function Test-ItemBox {
    param([string]$Line)
    return $Line -cmatch '^- \[[ xX-]\]'
}

function Test-ItemHeading {
    param([string]$Line)
    return $Line.StartsWith('## ', [StringComparison]::Ordinal)
}

function Test-ItemBare {
    param([string]$Line)
    if ($Line.Length -eq 0) { return $false }
    return -not [char]::IsWhiteSpace($Line[0])
}

function Test-ItemCarries {
    param([string]$Line, [string]$Id)
    return $Line -cmatch ('<!--[ \t]*id:[ \t]*' + [regex]::Escape($Id) + '[ \t]*-->')
}

function Get-ItemRole {
    param([string]$Line)
    if ($Line -cmatch '^[ \t]*- Worker:') { return 'worker' }
    if ($Line -cmatch '^[ \t]*- Review:') { return 'review' }
    if ($Line -cmatch '^[ \t]*- Fallback:') { return 'fallback' }
    return ''
}

function Get-ItemRoleValue {
    param([string]$Line, [string]$Label)
    $mark = '- ' + $Label + ':'
    $at = $Line.IndexOf($mark, [StringComparison]::Ordinal)
    if ($at -lt 0) { return '' }
    return $Line.Substring($at + $mark.Length).Trim()
}

function Get-ItemLinesText {
    param([string]$Text, [string]$Id)
    $worker = ''
    $review = ''
    $fallback = ''
    $inItem = $false
    foreach ($raw in @($Text.Split([char]10))) {
        $line = $raw.TrimEnd([char]13)
        if (-not $inItem) {
            if ((Test-ItemBox $line) -and (Test-ItemCarries $line $Id)) { $inItem = $true }
            continue
        }
        if ((Test-ItemBox $line) -or (Test-ItemHeading $line) -or (Test-ItemBare $line)) { break }
        $role = Get-ItemRole $line
        if ($role -ceq 'worker') { $worker = Get-ItemRoleValue $line 'Worker' }
        elseif ($role -ceq 'review') { $review = Get-ItemRoleValue $line 'Review' }
        elseif ($role -ceq 'fallback') { $fallback = Get-ItemRoleValue $line 'Fallback' }
    }
    return @($worker, $review, $fallback)
}

function Write-ItemLines {
    param([string]$Path, [string]$Id)
    $lines = Get-ItemLinesText (Read-WorkersText $Path) $Id
    Write-WorkersLine ('worker ' + $lines[0])
    Write-WorkersLine ('review ' + $lines[1])
    Write-WorkersLine ('fallback ' + $lines[2])
}

# The file with the named lines changed. $null when the item is not there.
function Get-RewrittenItem {
    param(
        [string]$Text,
        [string]$Id,
        [bool]$DoWorker,
        [string]$WorkerLine,
        [bool]$DoReview,
        [string]$ReviewLine,
        [bool]$DoFallback,
        [string]$FallbackLine
    )
    $parts = @($Text.Split([char]10))
    $count = $parts.Length
    if ($Text.EndsWith("`n") -and $count -gt 0) { $count-- }
    # $Text is a [string] parameter; a same-spelled name would overwrite it.
    $rows = New-Object string[] $count
    for ($i = 0; $i -lt $count; $i++) { $rows[$i] = $parts[$i].TrimEnd([char]13) }
    $start = -1
    for ($i = 0; $i -lt $count; $i++) {
        if ((Test-ItemBox $rows[$i]) -and (Test-ItemCarries $rows[$i] $Id)) { $start = $i; break }
    }
    if ($start -lt 0) { return $null }
    $end = $count - 1
    for ($i = $start + 1; $i -lt $count; $i++) {
        if ((Test-ItemBox $rows[$i]) -or (Test-ItemHeading $rows[$i]) -or (Test-ItemBare $rows[$i])) { $end = $i - 1; break }
    }
    $hasW = $false; $hasR = $false; $hasF = $false
    for ($i = $start + 1; $i -le $end; $i++) {
        $role = Get-ItemRole $rows[$i]
        if ($role -ceq 'worker') { $hasW = $true }
        elseif ($role -ceq 'review') { $hasR = $true }
        elseif ($role -ceq 'fallback') { $hasF = $true }
    }
    $out = New-Object Text.StringBuilder
    for ($i = 0; $i -lt $count; $i++) {
        if ($i -eq $start) {
            [void]$out.Append($parts[$i].TrimEnd([char]13) + "`n")
            if ($DoWorker -and -not $hasW -and $WorkerLine.Length -gt 0) { [void]$out.Append($WorkerLine + "`n") }
            if ($DoReview -and -not $hasR -and $ReviewLine.Length -gt 0) { [void]$out.Append($ReviewLine + "`n") }
            if ($DoFallback -and -not $hasF -and $FallbackLine.Length -gt 0) { [void]$out.Append($FallbackLine + "`n") }
            continue
        }
        if ($i -gt $start -and $i -le $end) {
            $role = Get-ItemRole $rows[$i]
            if ($role -ceq 'worker' -and $DoWorker) {
                if ($WorkerLine.Length -gt 0) { [void]$out.Append($WorkerLine + "`n") }
                continue
            }
            if ($role -ceq 'review' -and $DoReview) {
                if ($ReviewLine.Length -gt 0) { [void]$out.Append($ReviewLine + "`n") }
                continue
            }
            if ($role -ceq 'fallback' -and $DoFallback) {
                if ($FallbackLine.Length -gt 0) { [void]$out.Append($FallbackLine + "`n") }
                continue
            }
        }
        [void]$out.Append($parts[$i].TrimEnd([char]13) + "`n")
    }
    return $out.ToString()
}

if ([string]::IsNullOrWhiteSpace($Project)) { Stop-Workers 1 '--project is required' }
try { $workspace = Resolve-NSWorkspaceRoot $Project }
catch { Stop-Workers 1 "no workspace at $Project" }
$ns = Join-Path $workspace '.nightshift'
if (-not (Test-Path -LiteralPath $ns -PathType Container) -or (Test-NSReparsePoint $ns)) {
    Stop-Workers 1 "no .nightshift/ at $workspace - run Setup first"
}

$hostSet = $PSBoundParameters.ContainsKey('HostName')
$modelSet = $PSBoundParameters.ContainsKey('Model')
$effortSet = $PSBoundParameters.ContainsKey('Effort')
$workerSet = $PSBoundParameters.ContainsKey('Worker')
$reviewSet = $PSBoundParameters.ContainsKey('Review')
$fallbackSet = $PSBoundParameters.ContainsKey('Fallback')
$rulesPath = Join-Path $ns 'rules.json'

if ($Role.Length -gt 0 -and $Item.Length -gt 0) { Stop-Workers 1 'pass a role or an item, not both' }
if ($Role.Length -gt 0 -and ($Plan.Length -gt 0 -or $Run.Length -gt 0 -or $workerSet -or $reviewSet -or $fallbackSet)) {
    Stop-Workers 1 'a role and an item take different flags'
}
if ($Item.Length -eq 0 -and ($Plan.Length -gt 0 -or $Run.Length -gt 0 -or $workerSet -or $reviewSet -or $fallbackSet)) {
    Stop-Workers 1 'pass --item with --plan or --run'
}

if ($Role.Length -gt 0) {
    if ($Role -cne 'coordinator' -and $Role -cne 'helper' -and $Role -cne 'reviewer') {
        Stop-Workers 1 '--role is coordinator, helper or reviewer'
    }
    if (-not $hostSet -and -not $modelSet -and -not $effortSet) { Stop-Workers 1 'name a host, model or effort' }
    if ((Test-NSReparsePoint $rulesPath) -or -not (Test-Path -LiteralPath $rulesPath -PathType Leaf)) {
        Stop-Workers 1 'no rules.json - run Setup first'
    }
    $mutex = Enter-NSMutex $ns '.lock.d'
    if ($null -eq $mutex) { Stop-Workers 1 'the lock is busy' 'wait, then run ns workers again' }
    try {
        if (Test-AnyShiftLive $ns) {
            Stop-Workers 2 'a shift is on; who does the work stays as it is until the shift stops' 'stop the shift with ns stop-shift, then set the default again'
        }
        $doc = ConvertFrom-NSJsonText (Read-WorkersText $rulesPath)
        if (-not ($doc -is [Collections.IDictionary])) { Stop-Workers 1 'could not read rules.json' }
        if (-not $doc.Contains('workers') -or -not ($doc['workers'] -is [Collections.IDictionary])) {
            $doc['workers'] = New-NSOrdinalMap
        }
        $workers = $doc['workers']
        if (-not $workers.Contains($Role) -or -not ($workers[$Role] -is [Collections.IDictionary])) {
            $fresh = New-NSOrdinalMap
            $fresh['effort'] = ''
            $fresh['fallback'] = @()
            $fresh['host'] = ''
            $fresh['model'] = ''
            $workers[$Role] = $fresh
        }
        $roleMap = $workers[$Role]
        if ($hostSet) {
            if ($HostName.Length -gt 0 -and -not (Test-NSKnownHost $HostName)) {
                Stop-Workers 2 "unknown host $HostName" 'use a host ns hosts lists'
            }
            Set-NSRoleText $roleMap 'host' $HostName
        }
        if ($modelSet) {
            if ($Model.Length -gt 0 -and -not (Test-NSWorkerNameOk $Model)) {
                Stop-Workers 2 "model $Model is not a name a host accepts"
            }
            Set-NSRoleText $roleMap 'model' $Model
        }
        if ($effortSet) {
            if ($Effort.Length -gt 0 -and -not (Test-NSWorkerNameOk $Effort)) {
                Stop-Workers 2 "effort $Effort is not a name a host accepts"
            }
            Set-NSRoleText $roleMap 'effort' $Effort
        }
        $modelNow = Get-NSRoleText $roleMap 'model'
        $effortNow = Get-NSRoleText $roleMap 'effort'
        if ($effortNow.Length -gt 0 -and $modelNow.Length -eq 0) {
            Stop-Workers 2 'an effort needs a model' 'set a model, or clear the effort'
        }
        $written = (ConvertTo-NSCanonicalJson $doc -Readable) + "`n"
        if (-not (Write-WorkersText $rulesPath $written)) { Stop-Workers 1 'could not write rules.json' }
        Write-WorkersLine ('ok role ' + $Role + ' host ' + (Get-NSRoleText $roleMap 'host') + ' model ' + $modelNow + ' effort ' + $effortNow)
    }
    finally { Exit-NSMutex $mutex }
    exit 0
}

if ($Item.Length -gt 0) {
    if ($Item -cnotmatch '^[a-z0-9]+$') { Stop-Workers 1 'the id is letters and digits' }
    $itemPath = Get-ItemFile $ns
    if (-not $workerSet -and -not $reviewSet -and -not $fallbackSet) {
        $found = $false
        foreach ($raw in @((Read-WorkersText $itemPath).Split([char]10))) {
            $line = $raw.TrimEnd([char]13)
            if ((Test-ItemBox $line) -and (Test-ItemCarries $line $Item)) { $found = $true; break }
        }
        if (-not $found) { Stop-Workers 2 "no item $Item" }
        Write-ItemLines $itemPath $Item
        exit 0
    }
    $workerLine = ''
    $reviewLine = ''
    $fallbackLine = ''
    if ($workerSet -and $Worker.Length -gt 0) {
        $canon = Get-NSCanonSeat $Worker
        if ($null -eq $canon) { Stop-Workers 2 'worker is a host, with an optional model and effort' 'for example: cursor model grok effort xhigh' }
        $workerLine = '  - Worker: ' + $canon
    }
    if ($reviewSet -and $Review.Length -gt 0) {
        $canon = Get-NSCanonReview $Review
        if ($null -eq $canon) { Stop-Workers 2 'review is none, or a host with an optional model and effort' }
        $reviewLine = '  - Review: ' + $canon
    }
    if ($fallbackSet -and $Fallback.Length -gt 0) {
        $canon = Get-NSCanonFallback $Fallback
        if ($null -eq $canon) { Stop-Workers 2 "fallback is one or more hosts, separated by ';'" 'for example: cursor model a; claude' }
        $fallbackLine = '  - Fallback: ' + $canon
    }
    $mutex = Enter-NSMutex $ns '.lock.d'
    if ($null -eq $mutex) { Stop-Workers 1 'the lock is busy' 'wait, then run ns workers again' }
    try {
        if ((Test-NSReparsePoint $itemPath) -or -not (Test-Path -LiteralPath $itemPath -PathType Leaf)) {
            Stop-Workers 2 "no item $Item"
        }
        $rewritten = Get-RewrittenItem (Read-WorkersText $itemPath) $Item $workerSet $workerLine $reviewSet $reviewLine $fallbackSet $fallbackLine
        if ($null -eq $rewritten) { Stop-Workers 2 "no item $Item" }
        if (-not (Write-WorkersText $itemPath $rewritten)) { Stop-Workers 1 'could not write the item' }
        Write-WorkersLine ('ok item ' + $Item)
        Write-ItemLines $itemPath $Item
    }
    finally { Exit-NSMutex $mutex }
    exit 0
}

if ((Test-NSReparsePoint $rulesPath) -or -not (Test-Path -LiteralPath $rulesPath -PathType Leaf)) {
    Stop-Workers 1 'no rules.json - run Setup first'
}
$doc = ConvertFrom-NSJsonText (Read-WorkersText $rulesPath)
foreach ($name in @('coordinator', 'helper', 'reviewer')) {
    $roleMap = $null
    if (($doc -is [Collections.IDictionary]) -and $doc.Contains('workers') -and ($doc['workers'] -is [Collections.IDictionary]) -and $doc['workers'].Contains($name)) {
        $roleMap = $doc['workers'][$name]
    }
    Write-WorkersLine ('role ' + $name + ' host ' + (Get-NSRoleText $roleMap 'host') + ' model ' + (Get-NSRoleText $roleMap 'model') + ' effort ' + (Get-NSRoleText $roleMap 'effort'))
}
exit 0
