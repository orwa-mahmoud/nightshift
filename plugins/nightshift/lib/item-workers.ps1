# Worker, Review and Fallback lines on one item. Mirrors lib/item-workers.sh.
# A line names a host and, when the owner wrote them, model <name> and effort <level>.
# Review: none means no reviewer. Fallback entries are separated by ';' or the word then.
# The fallback order is the item's Fallback line, then the same line in the contract, then
# workers.helper.fallback.

function Get-NSChoiceField {
    param($Entry, [string]$Name)
    if ($null -eq $Entry -or $Entry -is [string]) { return '' }
    if ($Entry -is [Collections.IDictionary]) {
        if (-not $Entry.Contains($Name) -or $null -eq $Entry[$Name]) { return '' }
        return [string]$Entry[$Name]
    }
    $prop = $Entry.PSObject.Properties[$Name]
    if ($null -eq $prop -or $null -eq $prop.Value) { return '' }
    return [string]$prop.Value
}

function Format-NSWorkerPhrase {
    param([string]$HostName, [AllowEmptyString()][string]$Model, [AllowEmptyString()][string]$Effort)
    $text = $HostName
    if ($Model.Length -gt 0) { $text += ", model $Model" }
    if ($Effort.Length -gt 0) { $text += ", effort $Effort" }
    return $text
}

# Get-NSWorkerChoiceLines <text> - one role, host, model, effort record per entry.
# The first Worker and the first Review win; every Fallback entry is kept, in order.
function Get-NSWorkerChoiceLines {
    param([AllowEmptyString()][string]$Text)
    $out = New-Object Collections.Generic.List[string]
    $haveWorker = $false
    $haveReview = $false
    foreach ($raw in ($Text -split "`n")) {
        $line = $raw.TrimEnd("`r")
        if ($line -notmatch '^[ \t]*-[ \t]+(Worker|Review|Fallback):[ \t]*(.*)$') { continue }
        $role = $Matches[1].ToLowerInvariant()
        if ($role -ceq 'worker' -and $haveWorker) { continue }
        if ($role -ceq 'review' -and $haveReview) { continue }
        if ($role -ceq 'worker') { $haveWorker = $true }
        if ($role -ceq 'review') { $haveReview = $true }
        $value = $Matches[2] -replace '(?i)[ \t]+then[ \t]+', ';'
        foreach ($part in ($value -split ';')) {
            $words = @($part.Trim() -split '[ \t]+' | Where-Object { -not [string]::IsNullOrEmpty($_) })
            if ($words.Count -eq 0) { continue }
            $first = $words[0].TrimEnd(',')
            if ($words.Count -eq 1 -and $first.ToLowerInvariant() -ceq 'none') {
                if ($role -ceq 'review') { $out.Add("review`tnone`t`t") }
                continue
            }
            $hostName = $first.ToLowerInvariant()
            if ($hostName -cnotmatch '^[a-z][a-z0-9-]*$') { continue }
            $model = ''
            $effort = ''
            for ($i = 1; $i -lt $words.Count; $i++) {
                $word = $words[$i].TrimEnd(',')
                if ($word -ceq 'model' -and ($i + 1) -lt $words.Count) {
                    $i++
                    $model = $words[$i].TrimEnd(',')
                }
                elseif ($word -ceq 'effort' -and ($i + 1) -lt $words.Count) {
                    $i++
                    $effort = $words[$i].TrimEnd(',')
                }
            }
            $out.Add("$role`t$hostName`t$model`t$effort")
        }
    }
    return , $out.ToArray()
}

function Test-NSWorkerUsageLimit {
    param([AllowEmptyString()][string]$Text)
    return ($Text.ToLowerInvariant() -match 'usage limit|rate limit')
}

function Test-NSFallbackTried {
    param([AllowEmptyString()][string]$Tried, [string]$HostName, [AllowEmptyString()][string]$Model, [AllowEmptyString()][string]$Effort)
    $key = $HostName.ToLowerInvariant() + "`t" + $Model + "`t" + $Effort
    foreach ($piece in ($Tried -split ';')) {
        if ([string]::IsNullOrEmpty($piece)) { continue }
        $bits = $piece.Split([char]9)
        $hostPart = $bits[0].ToLowerInvariant()
        $modelPart = $(if ($bits.Length -gt 1) { $bits[1] } else { '' })
        $effortPart = $(if ($bits.Length -gt 2) { $bits[2] } else { '' })
        if (($hostPart + "`t" + $modelPart + "`t" + $effortPart) -ceq $key) { return $true }
    }
    return $false
}

function Get-NSFallbackFromLines {
    param([string[]]$Lines)
    $list = New-Object Collections.Generic.List[object]
    foreach ($line in @($Lines)) {
        if ([string]::IsNullOrEmpty($line)) { continue }
        $bits = $line.Split([char]9)
        if ($bits[0] -cne 'fallback') { continue }
        $list.Add([pscustomobject]@{
                Host   = $bits[1]
                Model  = $(if ($bits.Length -gt 2) { $bits[2] } else { '' })
                Effort = $(if ($bits.Length -gt 3) { $bits[3] } else { '' })
            })
    }
    return , $list.ToArray()
}

# Get-NSItemFallbackNext <workspace> <id> <tried> - host, model and effort of the next
# fallback entry, tab-separated, or '' when the order is exhausted.
function Get-NSItemFallbackNext {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Id,
        [AllowEmptyString()][string]$Tried = ''
    )
    $punch = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list'
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf) -or (Test-NSReparsePoint $punch)) { return '' }
    $itemText = (@(Get-NSPunchItem -PunchList $punch -Id $Id)) -join "`n"
    $contractText = (@(Get-NSPunchContract $punch)) -join "`n"
    $fromItem = @(Get-NSFallbackFromLines @(Get-NSWorkerChoiceLines $itemText))
    $fromContract = @(Get-NSFallbackFromLines @(Get-NSWorkerChoiceLines $contractText))
    $chosen = @()
    if ($fromItem.Count -gt 0) { $chosen = $fromItem }
    elseif ($fromContract.Count -gt 0) { $chosen = $fromContract }
    else {
        $raw = (Get-NSPolicyGroupSetting $Workspace 'workers.helper.fallback')['value']
        $ruleEntries = @()
        if ($null -ne $raw -and "$raw" -cne 'null') {
            # A single object is itself enumerable, so the comma keeps it one entry.
            if ($raw -is [System.Array]) { $ruleEntries = $raw }
            else { $ruleEntries = , $raw }
        }
        $built = New-Object Collections.Generic.List[object]
        foreach ($entry in $ruleEntries) {
            $hostName = (Get-NSChoiceField $entry 'host').ToLowerInvariant()
            if ($hostName -cnotmatch '^[a-z][a-z0-9-]*$') { continue }
            $built.Add([pscustomobject]@{
                    Host   = $hostName
                    Model  = Get-NSChoiceField $entry 'model'
                    Effort = Get-NSChoiceField $entry 'effort'
                })
        }
        $chosen = $built.ToArray()
    }
    foreach ($entry in @($chosen)) {
        if ($null -eq $entry) { continue }
        if (Test-NSFallbackTried $Tried $entry.Host $entry.Model $entry.Effort) { continue }
        return ($entry.Host + "`t" + $entry.Model + "`t" + $entry.Effort)
    }
    return ''
}

# Write-NSItemFallbackNote - one receipt sentence naming both launches. A receipt that
# already exists keeps its modification time.
function Write-NSItemFallbackNote {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Id,
        [Parameter(Mandatory = $true)][string]$FromHost,
        [AllowEmptyString()][string]$FromModel,
        [AllowEmptyString()][string]$FromEffort,
        [Parameter(Mandatory = $true)][string]$ToHost,
        [AllowEmptyString()][string]$ToModel,
        [AllowEmptyString()][string]$ToEffort
    )
    $enabled = (Get-NSPolicyGroupSetting $Workspace 'receipts.enabled')['value']
    if ("$enabled" -ceq 'false') { return }
    $punch = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list'
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf) -or (Test-NSReparsePoint $punch)) { return }
    $label = ''
    foreach ($row in @(Get-NSItemRows $punch 'all')) {
        if ($row.Id -ceq $Id) { $label = [string]$row.Label; break }
    }
    if ($label.Length -eq 0) { return }
    $note = (Format-NSWorkerPhrase $FromHost $FromModel $FromEffort) + ' exited on a usage limit; ' + (Format-NSWorkerPhrase $ToHost $ToModel $ToEffort) + ' took over.'
    $path = Get-NSReceiptPath $Workspace $label $Id
    if ((Test-Path -LiteralPath $path) -and (Test-NSReparsePoint $path)) { return }
    $utf8 = New-Object Text.UTF8Encoding($false)
    $dir = Split-Path -Parent $path
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $dir -Force
    }
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        $stamp = [IO.File]::GetLastWriteTimeUtc($path)
        [IO.File]::AppendAllText($path, "`n$note`n", $utf8)
        [IO.File]::SetLastWriteTimeUtc($path, $stamp)
        return
    }
    [IO.File]::WriteAllText($path, "$note`n", $utf8)
}
