
# The state-version this plugin writes, which names the layout its files sit in. Version 1 and
# legacy workspaces stay operable in the paths they have; only migrate-state moves them.
$script:NSStateVersion = 3
$script:NSUtf8NoBom = New-Object System.Text.UTF8Encoding($false)
# The separator the records and receipts share with the POSIX runtime, spelled by its code so this
# file stays ASCII: Windows PowerShell 5.1 reads a script saved without a BOM as ANSI.
$script:NSDot = [string][char]0x00B7
$script:NSUsageTokensFormat = "input {0} $script:NSDot cache_write {1} $script:NSDot cache_read {2} $script:NSDot output {3} $script:NSDot reasoning {4}"
$script:NSRulesCacheStamp = ''
$script:NSRulesCache = $null
$script:NSRulesCacheProblem = ''
$script:NSRulesLiveProblem = ''
$script:NSRulesNoCopy = $false

# Get-NSLocalTime <epoch> [-Seconds] - the moment as the person at this machine reads it: local
# date and time with the machine's own UTC offset, `2026-10-08 07:12 (UTC+04:00)`; with -Seconds, to
# the second. '' for an unreadable epoch. Mirrors ns_local_time.
function Get-NSLocalTime {
    param([AllowEmptyString()][string]$Epoch, [switch]$Seconds)
    $e = 0L
    if ([string]::IsNullOrEmpty($Epoch) -or $Epoch -cnotmatch '^[0-9]+$' -or -not [long]::TryParse($Epoch, [ref]$e)) { return '' }
    $at = [DateTimeOffset]::FromUnixTimeSeconds($e).ToLocalTime()
    $fmt = $(if ($Seconds) { 'yyyy-MM-dd HH:mm:ss' } else { 'yyyy-MM-dd HH:mm' })
    $offset = $at.Offset
    $sign = $(if ($offset -lt [TimeSpan]::Zero) { '-' } else { '+' })
    $offset = $offset.Duration()
    return ('{0} (UTC{1}{2:00}:{3:00})' -f $at.ToString($fmt, [Globalization.CultureInfo]::InvariantCulture),
        $sign, $offset.Hours, $offset.Minutes)
}

# Get-NSLocalIso <epoch> - the moment as local date and time in the form a Mermaid chart reads,
# `2026-10-08T07:12:05`. Mirrors ns_local_iso.
function Get-NSLocalIso {
    param([Parameter(Mandatory = $true)][long]$Epoch)
    return [DateTimeOffset]::FromUnixTimeSeconds($Epoch).ToLocalTime().ToString('yyyy-MM-ddTHH:mm:ss', [Globalization.CultureInfo]::InvariantCulture)
}

# Get-NSLocalNow [-Seconds] - now, as Get-NSLocalTime writes it.
function Get-NSLocalNow {
    param([switch]$Seconds)
    return (Get-NSLocalTime ([string][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Seconds:$Seconds)
}

function Test-NSWindows {
    return [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
}

# State layout. Every path under .nightshift/ comes from state-layout.tsv beside this module, read
# once at import: a key resolves to the path its workspace's layout gives it. Layout 3 is the one
# this plugin writes; a workspace on an earlier layout keeps the paths it has, so an upgraded plugin
# goes on guarding it, a shift armed before the upgrade included. Layout 3 keeps each shift in its
# own folder, runs/<run>/: a per-run key resolves inside the run NIGHTSHIFT_RUN names, else inside
# the only run, and inside runs/.unnamed/ (a folder no run is ever given) when there are several and
# none is named, so a caller there stands off every shift. Mirrors lib/layout.sh.
$script:NSLayoutVersion = $script:NSStateVersion
$script:NSLayoutRows = New-Object 'System.Collections.Generic.List[object]'
$script:NSLayoutPaths = @{}
$script:NSLayoutParentKeys = @{}

# Get-NSCurrentStateVersion - the state-version this plugin writes.
function Get-NSCurrentStateVersion {
    return $script:NSStateVersion
}

function Import-NSLayoutTable {
    param([Parameter(Mandatory = $true)][string]$Path)
    for ($v = 0; $v -le $script:NSLayoutVersion; $v++) {
        $script:NSLayoutPaths[$v] = @{}
    }
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line.Length -eq 0 -or $line.StartsWith('#')) { continue }
        $fields = $line.Split("`t")
        if ($fields.Count -ne 4 -and $fields.Count -ne 5) { throw "state-layout.tsv: malformed row: $line" }
        $row = [pscustomobject]@{
            Key = $fields[0]
            Since = [int]$fields[1]
            Path = $fields[2]
            Kind = $fields[3]
        }
        $script:NSLayoutRows.Add($row)
        if ($row.Kind -ceq 'field' -or $row.Kind -ceq 'retired' -or $row.Kind -ceq 'stray') { continue }
        if ($fields.Count -eq 5 -and $fields[4] -ceq 'parent') { $script:NSLayoutParentKeys[$row.Key] = $true }
        for ($v = $row.Since; $v -le $script:NSLayoutVersion; $v++) {
            $script:NSLayoutPaths[$v][$row.Key] = $row.Path
        }
    }
}

# Get-NSLayoutRelativePathAt <version> <key> - the path <key> had in layout <version>, for code
# that must still find a file an older layout left behind. Empty when that layout had no such key.
function Get-NSLayoutRelativePathAt {
    param(
        [Parameter(Mandatory = $true)][int]$Version,
        [Parameter(Mandatory = $true)][string]$Key
    )
    if (-not $script:NSLayoutPaths.ContainsKey($Version)) { return '' }
    $paths = $script:NSLayoutPaths[$Version]
    if (-not $paths.ContainsKey($Key)) { return '' }
    return [string]$paths[$Key]
}

# Get-NSLayoutVersion <state-dir> - the layout this state directory uses: its state-version when
# that is a layout this plugin knows, 1 for version 1, legacy and a marker that cannot be read. A
# newer marker reads as the newest layout; the state-version check refuses it.
function Get-NSLayoutVersion {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    # The marker every layout keeps at the top: read directly, since it decides the layout.
    $marker = [IO.Path]::Combine($NightshiftDir, 'state-version')
    $raw = ''
    try {
        if ([IO.File]::Exists($marker) -and
            -not (([IO.File]::GetAttributes($marker) -band [IO.FileAttributes]::ReparsePoint))) {
            $lines = [IO.File]::ReadAllLines($marker)
            if ($lines.Count -gt 0) { $raw = [string]$lines[0] }
        }
    }
    catch {
        $raw = ''
    }
    $raw = $raw.TrimEnd("`r")
    if ($raw -cnotmatch '^(0|[1-9][0-9]{0,7})$') { return 1 }
    $version = [int]$raw
    if ($version -lt 1) { return 1 }
    if ($version -gt $script:NSLayoutVersion) { return $script:NSLayoutVersion }
    return $version
}

# Test-NSRunName <name> - whether a run folder may have this name: one path segment, not hidden.
# Mirrors ns_run_name_ok.
function Test-NSRunName {
    param([AllowEmptyString()][string]$Name)
    if ([string]::IsNullOrEmpty($Name) -or $Name.StartsWith('.')) { return $false }
    return ($Name.IndexOfAny([char[]]@('/', '\', "`n")) -lt 0)
}

# Get-NSLayoutRuns <state-dir> - every run name, ordinal order: each folder under runs/, and each
# helper kept inside a shift at runs/<run>/helpers/<role>-<item>/, named <run>-<role>-<item>. A
# name that is both places is listed once. Mirrors ns_layout_runs.
function Get-NSLayoutRuns {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $out = New-Object Collections.Generic.List[string]
    $seen = @{}
    $root = [IO.Path]::Combine($NightshiftDir, 'runs')
    if (-not [IO.Directory]::Exists($root)) { return , $out.ToArray() }
    foreach ($dir in [IO.Directory]::GetDirectories($root)) {
        if (([IO.File]::GetAttributes($dir) -band [IO.FileAttributes]::ReparsePoint)) { continue }
        $name = [IO.Path]::GetFileName($dir)
        if (-not (Test-NSRunName $name)) { continue }
        if (-not $seen.ContainsKey($name)) { $seen[$name] = $true; $out.Add($name) }
        $helpers = [IO.Path]::Combine($dir, 'helpers')
        if (-not [IO.Directory]::Exists($helpers)) { continue }
        foreach ($helperDir in [IO.Directory]::GetDirectories($helpers)) {
            if (([IO.File]::GetAttributes($helperDir) -band [IO.FileAttributes]::ReparsePoint)) { continue }
            $roleItem = [IO.Path]::GetFileName($helperDir)
            if ($roleItem -cnotmatch '^(helper|review)-([a-z0-9]+)$') { continue }
            $composed = $name + '-' + $roleItem
            if (-not (Test-NSRunName $composed) -or $seen.ContainsKey($composed)) { continue }
            $seen[$composed] = $true
            $out.Add($composed)
        }
    }
    $sorted = $out.ToArray()
    [Array]::Sort($sorted, [StringComparer]::Ordinal)
    return , $sorted
}

# Get-NSLayoutRunDir <state-dir> <name> - the folder of the run <name>, relative to the state
# directory, with / separators. A shift is runs/<name>. A helper is
# runs/<parent>/helpers/<role>-<item> when that folder exists; a helper folder already at
# runs/<name> still resolves there. Empty when <name> is not a run folder name or no such folder
# exists. Mirrors ns_layout_run_dir.
function Get-NSLayoutRunDir {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Name
    )
    if (-not (Test-NSRunName $Name)) { return '' }
    $top = [IO.Path]::Combine($NightshiftDir, 'runs', $Name)
    if ([IO.Directory]::Exists($top) -and -not (Test-NSReparsePoint $top)) { return ('runs/' + $Name) }
    if ($Name -cnotmatch '^(.*)-(helper|review)-([a-z0-9]+)$') { return '' }
    $parent = $Matches[1]
    if (-not (Test-NSRunName $parent)) { return '' }
    $nestedRel = 'runs/' + $parent + '/helpers/' + $Matches[2] + '-' + $Matches[3]
    $nested = Join-NSPath $NightshiftDir ($nestedRel.Replace('/', [IO.Path]::DirectorySeparatorChar))
    if ([IO.Directory]::Exists($nested) -and -not (Test-NSReparsePoint $nested)) { return $nestedRel }
    return ''
}

# Move-NSLayoutHelperFolders <state-dir> <parent> - move each helper of <parent> that still sits in
# runs/ into runs/<parent>/helpers/<role>-<item>, so filing the shift files that folder with it. A
# helper already inside the shift is left where it is. Mirrors ns_layout_adopt_helpers.
function Move-NSLayoutHelperFolders {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Parent
    )
    if ($Parent.Length -eq 0) { return }
    foreach ($run in (Get-NSLayoutRuns $NightshiftDir)) {
        if ((Get-NSLayoutHelperField $NightshiftDir $run 'parent') -cne $Parent) { continue }
        $rel = Get-NSLayoutRunDir $NightshiftDir $run
        if ($rel -cne ('runs/' + $run)) { continue }
        $role = Get-NSLayoutHelperField $NightshiftDir $run 'role'
        if ($role -cne 'review') { $role = 'helper' }
        $item = Get-NSLayoutHelperField $NightshiftDir $run 'item'
        if ($item -cnotmatch '^[a-z0-9]+$') { continue }
        if ($run -cne ($Parent + '-' + $role + '-' + $item)) { continue }
        $destRel = 'runs/' + $Parent + '/helpers/' + $role + '-' + $item
        $dest = Join-NSPath $NightshiftDir ($destRel.Replace('/', [IO.Path]::DirectorySeparatorChar))
        if (Test-Path -LiteralPath $dest) { continue }
        $source = Join-NSPath $NightshiftDir ($rel.Replace('/', [IO.Path]::DirectorySeparatorChar))
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $dest) -Force -ErrorAction Stop
        Move-Item -LiteralPath $source -Destination $dest -ErrorAction Stop
    }
}

# Get-NSLayoutRun <state-dir> - the run a per-run key resolves in: NIGHTSHIFT_RUN when it names one,
# else the only run folder. Empty when the name is not a run folder name, when there is no run, and
# when there are several and none is named. Mirrors ns_layout_run_set.
function Get-NSLayoutRun {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $named = [string]$env:NIGHTSHIFT_RUN
    if ($named.Length -gt 0) {
        if (Test-NSRunName $named) { return $named }
        return ''
    }
    $runs = Get-NSLayoutRuns $NightshiftDir
    if ($runs.Count -eq 1) { return $runs[0] }
    return ''
}

# Select-NSRunChoice <state-dir> [name] - the run a command acts on, set as NIGHTSHIFT_RUN: <name> when
# given, else the run NIGHTSHIFT_RUN already names, else the only run. Code 1 when the name is not a
# run of this workspace, 2 when there are several runs, or none, and no name; Error then says which
# and lists the runs. In a workspace that keeps one shift there is nothing to choose: code 0.
# Mirrors ns_run_choose.
function Select-NSRunChoice {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Name = ''
    )
    $result = [pscustomobject]@{ Code = 0; Error = '' }
    if (-not (Test-NSLayoutPerRun $NightshiftDir 'punch-list')) { return $result }
    if ($Name.Length -eq 0) { $Name = [string]$env:NIGHTSHIFT_RUN }
    $runs = Get-NSLayoutRuns $NightshiftDir
    $listed = if ($runs.Count -gt 0) { $runs -join ' ' } else { 'none' }
    if ($Name.Length -gt 0) {
        if ((Test-NSRunName $Name) -and (Get-NSLayoutRunDir $NightshiftDir $Name).Length -gt 0) {
            $env:NIGHTSHIFT_RUN = $Name
            return $result
        }
        $result.Code = 1
        $result.Error = "no run named $Name; runs: $listed"
        return $result
    }
    if ($runs.Count -eq 1) {
        $env:NIGHTSHIFT_RUN = $runs[0]
        return $result
    }
    $result.Code = 2
    $result.Error = if ($runs.Count -eq 0) { 'no runs yet; start a plan with ns start-run' } else { "several runs and none named; name one with --run: $listed" }
    return $result
}

# Test-NSLayoutLive <state-dir> - a shift is armed and has not ended: in the run the caller names or
# the only run, or, in a workspace of several runs with none named, in any of them. Mirrors
# ns_layout_live.
function Test-NSLayoutLive {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if ((Test-NSLayoutPerRun $NightshiftDir 'punch-list') -and (Get-NSLayoutRun $NightshiftDir).Length -eq 0) {
        foreach ($run in (Get-NSLayoutRuns $NightshiftDir)) {
            $saved = $env:NIGHTSHIFT_RUN
            $env:NIGHTSHIFT_RUN = $run
            try { if (Test-NSLayoutLive $NightshiftDir) { return $true } }
            finally { $env:NIGHTSHIFT_RUN = $saved }
        }
        return $false
    }
    $armed = Get-NSLayoutPath $NightshiftDir 'armed'
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    if (-not [IO.File]::Exists($armed)) { return $false }
    if ([IO.File]::Exists($ended) -and -not ([IO.File]::GetAttributes($ended) -band [IO.FileAttributes]::ReparsePoint)) { return $false }
    return $true
}

# Select-NSSessionRun <state-dir> <session-id> - which run a hook works on, set as NIGHTSHIFT_RUN
# when it can be told: a run already named stays named; otherwise the run whose session record names
# this session, and only while that run is armed and has not ended, else the one armed run no
# session has bound yet (the binding probe right after Start). A finished run's record is left as
# it is. With none of those, the resolver's own rule stands. Mirrors ns_select_session_run.
function Select-NSSessionRun {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$SessionId = ''
    )
    if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN)) { return }
    if (-not (Test-NSLayoutPerRun $NightshiftDir 'punch-list')) { return }
    $found = ''
    $unbound = New-Object Collections.Generic.List[string]
    foreach ($run in (Get-NSLayoutRuns $NightshiftDir)) {
        $runRel = Get-NSLayoutRunDir $NightshiftDir $run
        if ($runRel.Length -eq 0) { continue }
        $runDir = Join-NSPath $NightshiftDir ($runRel.Replace('/', [IO.Path]::DirectorySeparatorChar))
        $session = [IO.Path]::Combine($runDir, ((Get-NSLayoutRelativePathAt $script:NSLayoutVersion 'session').Substring(7)))
        $armed = [IO.Path]::Combine($runDir, ((Get-NSLayoutRelativePathAt $script:NSLayoutVersion 'armed').Substring(7)))
        if ($SessionId.Length -gt 0 -and [IO.File]::Exists($session) -and
            -not ([IO.File]::GetAttributes($session) -band [IO.FileAttributes]::ReparsePoint)) {
            $lines = [IO.File]::ReadAllLines($session)
            # A finished run keeps its session record. It counts only while it is still the live run.
            if ($lines.Count -gt 0 -and $lines[0].TrimEnd("`r") -ceq $SessionId) {
                $savedRun = $env:NIGHTSHIFT_RUN
                $env:NIGHTSHIFT_RUN = $run
                try { $live = Test-NSLayoutLive $NightshiftDir }
                finally {
                    if ([string]::IsNullOrEmpty($savedRun)) { Remove-Item Env:NIGHTSHIFT_RUN -ErrorAction SilentlyContinue }
                    else { $env:NIGHTSHIFT_RUN = $savedRun }
                }
                if ($live) { $found = $run; break }
            }
        }
        if ([IO.File]::Exists($armed) -and -not [IO.File]::Exists($session)) { $unbound.Add($run) }
    }
    if ($found.Length -eq 0 -and $unbound.Count -eq 1) { $found = $unbound[0] }
    if ($found.Length -gt 0) { $env:NIGHTSHIFT_RUN = $found }
}

# Get-NSConversationSessionId - the id of the conversation a command runs in, from the host's own
# environment: Claude Code gives its shell tool CLAUDE_CODE_SESSION_ID, the same id its hooks receive
# as session_id. Empty on a host that gives a command no such id. Mirrors ns_conversation_session_id.
function Get-NSConversationSessionId {
    return [string]$env:CLAUDE_CODE_SESSION_ID
}

# Get-NSPayloadSessionId <payload> - the hook payload's session_id, else its conversation_id (Cursor).
function Get-NSPayloadSessionId {
    param($Payload)
    if ($null -eq $Payload) { return '' }
    foreach ($name in @('session_id', 'conversation_id')) {
        $property = $Payload.PSObject.Properties[$name]
        if ($null -ne $property -and $null -ne $property.Value -and ([string]$property.Value).Length -gt 0) { return [string]$property.Value }
    }
    return ''
}

# Get-NSLayoutHelperField <state-dir> <run> <field> - one field=value line of <run>'s helper record:
# parent, the run that started it, and item, the punch-list item it works. Empty when the run is no
# helper or the record has no such line. Mirrors ns_layout_helper_field.
function Get-NSLayoutHelperField {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Run,
        [Parameter(Mandatory = $true)][string]$Field
    )
    $runRel = Get-NSLayoutRunDir $NightshiftDir $Run
    if ($runRel.Length -eq 0) { return '' }
    $rel = (Get-NSLayoutRelativePathAt $script:NSLayoutVersion 'helper').Substring(7)
    $file = Join-NSPath (Join-NSPath $NightshiftDir ($runRel.Replace('/', [IO.Path]::DirectorySeparatorChar))) ($rel.Replace('/', [IO.Path]::DirectorySeparatorChar))
    if (-not [IO.File]::Exists($file) -or ([IO.File]::GetAttributes($file) -band [IO.FileAttributes]::ReparsePoint)) { return '' }
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        $line = $line.TrimEnd("`r")
        if ($line.StartsWith("$Field=") -and $line.Length -gt $Field.Length + 1) { return $line.Substring($Field.Length + 1) }
    }
    return ''
}

# Get-NSLayoutRelativePath <state-dir> <key> [instance] - the path of <key> relative to the state
# directory, with / separators, in that directory's layout. A per-run key (runs/*/...) takes its run
# from Get-NSLayoutRun, or .unnamed when no single run is named, and a key the table marks parent
# resolves in a helper run's parent; <instance> fills the remaining * of a family such as usage-*.
# Empty for a key this layout does not have.
function Get-NSLayoutRelativePath {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Key,
        [AllowEmptyString()][string]$Instance = ''
    )
    $paths = $script:NSLayoutPaths[(Get-NSLayoutVersion $NightshiftDir)]
    if (-not $paths.ContainsKey($Key)) { return '' }
    $rel = [string]$paths[$Key]
    if ($rel.StartsWith('runs/*/')) {
        $run = Get-NSLayoutRun $NightshiftDir
        if ($run.Length -eq 0) { $run = '.unnamed' }
        if ($script:NSLayoutParentKeys.ContainsKey($Key)) {
            $parent = Get-NSLayoutHelperField $NightshiftDir $run 'parent'
            if (Test-NSRunName $parent) { $run = $parent }
        }
        $runRel = ''
        if ($run -cne '.unnamed') { $runRel = Get-NSLayoutRunDir $NightshiftDir $run }
        if ($runRel.Length -eq 0) { $runRel = 'runs/' + $run }
        $rel = $runRel + '/' + $rel.Substring(7)
    }
    $star = $rel.IndexOf('*')
    if ($star -ge 0) { $rel = $rel.Substring(0, $star) + $Instance + $rel.Substring($star + 1) }
    return $rel
}

# Get-NSLayoutPath <state-dir> <key> [instance] - the absolute path of <key>, with native
# separators. Throws for a key this layout does not have.
function Get-NSLayoutPath {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Key,
        [AllowEmptyString()][string]$Instance = ''
    )
    $rel = Get-NSLayoutRelativePath $NightshiftDir $Key $Instance
    if ($rel.Length -eq 0) { throw "state layout $(Get-NSLayoutVersion $NightshiftDir) has no $Key" }
    return (Join-NSPath $NightshiftDir ($rel.Replace('/', [IO.Path]::DirectorySeparatorChar)))
}

# Test-NSLayoutPerRun <state-dir> <key> - whether <key> belongs to one run in that directory's
# layout (its path starts runs/*/). Mirrors ns_layout_per_run.
function Test-NSLayoutPerRun {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Key
    )
    $paths = $script:NSLayoutPaths[(Get-NSLayoutVersion $NightshiftDir)]
    if (-not $paths.ContainsKey($Key)) { return $false }
    return ([string]$paths[$Key]).StartsWith('runs/*/')
}

# Test-NSLayoutKey <state-dir> <key> - whether this directory's layout has <key>.
function Test-NSLayoutKey {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Key
    )
    return $script:NSLayoutPaths[(Get-NSLayoutVersion $NightshiftDir)].ContainsKey($Key)
}

# Get-NSLayoutName <state-dir> <key> - a state file as a message names it, `.nightshift/<path>` in
# that directory's layout.
function Get-NSLayoutName {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Key
    )
    $rel = ''
    if (-not [string]::IsNullOrEmpty($NightshiftDir)) { $rel = Get-NSLayoutRelativePath $NightshiftDir $Key }
    if ($rel.Length -eq 0) { $rel = $Key }
    return ('.nightshift/' + $rel)
}

# ConvertTo-NSNormalPath <path> - the path with its `.` and `..` segments resolved as text, with /
# separators, the way a relative link is read. A `..` above the start is kept.
function ConvertTo-NSNormalPath {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Path)
    $lead = ''
    if ($Path.StartsWith('/')) { $lead = '/' }
    $out = New-Object Collections.Generic.List[string]
    foreach ($segment in $Path.Split([char[]]@('/', '\'))) {
        if ($segment.Length -eq 0 -or $segment -ceq '.') { continue }
        if ($segment -ceq '..' -and $out.Count -gt 0 -and $out[$out.Count - 1] -cne '..') {
            $out.RemoveAt($out.Count - 1)
            continue
        }
        $out.Add($segment)
    }
    return ($lead + ($out -join '/'))
}

# ConvertTo-NSRelativeLink <from-dir> <to-path> - <to-path> relative to <from-dir>, with /
# separators. Both are absolute and spelled alike up to where they part, as two paths built from one
# state directory are.
function ConvertTo-NSRelativeLink {
    param(
        [Parameter(Mandatory = $true)][string]$From,
        [Parameter(Mandatory = $true)][string]$To
    )
    $fromParts = @((ConvertTo-NSNormalPath $From).Split('/') | Where-Object { $_.Length -gt 0 })
    $toParts = @((ConvertTo-NSNormalPath $To).Split('/') | Where-Object { $_.Length -gt 0 })
    $common = 0
    while ($common -lt $fromParts.Count -and $common -lt $toParts.Count -and $fromParts[$common] -ceq $toParts[$common]) { $common++ }
    $parts = New-Object Collections.Generic.List[string]
    for ($j = $common; $j -lt $fromParts.Count; $j++) { $parts.Add('..') }
    for ($j = $common; $j -lt $toParts.Count; $j++) { $parts.Add($toParts[$j]) }
    return ($parts -join '/')
}

# New-NSLayoutParent <state-dir> <key> - create the directory <key> lives in, for a writer that may
# be the first to use it.
function New-NSLayoutParent {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Key
    )
    $parent = Split-Path -Parent (Get-NSLayoutPath $NightshiftDir $Key)
    if (-not (Test-Path -LiteralPath $parent -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $parent -Force
    }
}

# Initialize-NSStateDir <workspace> - create <workspace>/.nightshift/ when it does not exist yet. A
# state directory is born in the current layout, so a new one gets its state-version before any
# file lands in it; an existing one is left exactly as it is.
function Initialize-NSStateDir {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $ns = Join-Path $Workspace '.nightshift'
    if (Test-Path -LiteralPath $ns -PathType Container) { return }
    $null = New-Item -ItemType Directory -Path $ns -Force
    $null = Write-NSAtomicLines -Path ([IO.Path]::Combine($ns, 'state-version')) -Lines @([string]$script:NSLayoutVersion)
}

Import-NSLayoutTable (Join-Path $PSScriptRoot 'state-layout.tsv')

# Hosts fire every registered hook on every event. An install with no armed
# shift must not read stdin. Revival workers stay in so they can refuse to
# continue after clock-out. A .nightshift-link is resolved after this returns.
function Test-NSHookIdle {
    param([Parameter(Mandatory = $true)][hashtable]$Descriptor)
    if ($env:NIGHTSHIFT_REVIVAL -eq '1') {
        return $false
    }
    $hostDir = ''
    foreach ($name in (Get-NSHostList $Descriptor 'PROJECT_ENV')) {
        $hostDir = [string][Environment]::GetEnvironmentVariable($name)
        if ($hostDir.Length -gt 0) { break }
    }
    if ([string]::IsNullOrEmpty($hostDir)) {
        return $false
    }
    $link = Join-Path $hostDir '.nightshift-link'
    if (Test-Path -LiteralPath $link) {
        return $false
    }
    $ns = Join-Path $hostDir '.nightshift'
    # An open plan room holds whether or not a shift is armed, so it keeps the hooks in.
    if (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'plan-room') -PathType Leaf) {
        return $false
    }
    if (Test-NSLayoutPerRun $ns 'punch-list') { return (-not (Test-NSLayoutLive $ns)) }
    $armed = Get-NSLayoutPath $ns 'armed'
    $ended = Get-NSLayoutPath $ns 'ended'
    if (-not (Test-Path -LiteralPath $armed -PathType Leaf)) {
        return $true
    }
    if (-not (Test-Path -LiteralPath $ended -PathType Leaf)) {
        return $false
    }
    try {
        $item = Get-Item -LiteralPath $ended -Force
        if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
            return $false
        }
    }
    catch {
        return $true
    }
    return $true
}

# Test-NSJsonDocumentComplete <text> - true when <text> is one JSON object or array
# and nothing follows it. A host that writes the payload and leaves stdin open is done.
function Test-NSJsonDocumentComplete {
    param([AllowEmptyString()][string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return $false }
    $i = 0
    $n = $Text.Length
    while ($i -lt $n -and [char]::IsWhiteSpace($Text[$i])) { $i++ }
    if ($i -ge $n) { return $false }
    $start = $Text[$i]
    if ($start -ne '{' -and $start -ne '[') { return $false }
    $depth = 0
    $inString = $false
    $escaped = $false
    for (; $i -lt $n; $i++) {
        $c = $Text[$i]
        if ($inString) {
            if ($escaped) { $escaped = $false; continue }
            if ($c -eq '\') { $escaped = $true; continue }
            if ($c -eq '"') { $inString = $false }
            continue
        }
        if ($c -eq '"') { $inString = $true; continue }
        if ($c -eq '{' -or $c -eq '[') { $depth++; continue }
        if ($c -eq '}' -or $c -eq ']') {
            $depth--
            if ($depth -lt 0) { return $false }
            if ($depth -eq 0) {
                $i++
                while ($i -lt $n -and [char]::IsWhiteSpace($Text[$i])) { $i++ }
                return ($i -ge $n)
            }
        }
    }
    return $false
}

# Windows PowerShell 5.1's [Console]::In is the console host, not redirected
# stdin. With -File the host often parks the pipe on $input instead. Read both.
function Get-NSStdinText {
    param(
        [AllowEmptyString()][string]$Piped = '',
        [int]$TimeoutSeconds = 2
    )
    $text = $Piped
    if ([string]::IsNullOrWhiteSpace($text)) {
        $utf8 = New-Object Text.UTF8Encoding $false
        try {
            [Console]::InputEncoding = $utf8
        }
        catch {
        }
        try {
            $stream = [Console]::OpenStandardInput()
            if ($null -ne $stream) {
                # ReadToEnd waits for EOF. A host that keeps the pipe open and trickles
                # bytes never reaches it, so the wait is a wall-clock deadline instead.
                if ($TimeoutSeconds -lt 0) { $TimeoutSeconds = 0 }
                $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
                $chunks = New-Object Text.StringBuilder
                $buf = New-Object byte[] 8192
                while ([DateTime]::UtcNow -lt $deadline) {
                    $left = [int][Math]::Ceiling(($deadline - [DateTime]::UtcNow).TotalMilliseconds)
                    if ($left -le 0) { break }
                    $ar = $stream.BeginRead($buf, 0, $buf.Length, $null, $null)
                    if (-not $ar.AsyncWaitHandle.WaitOne($left)) { break }
                    $n = $stream.EndRead($ar)
                    if ($n -le 0) { break }
                    [void]$chunks.Append($utf8.GetString($buf, 0, $n))
                    if (Test-NSJsonDocumentComplete $chunks.ToString()) { break }
                }
                $text = $chunks.ToString()
            }
        }
        catch {
            $text = ''
        }
    }
    if (-not [string]::IsNullOrEmpty($text) -and [int][char]$text[0] -eq 0xFEFF) {
        $text = $text.Substring(1)
    }
    return $text
}

function Test-NSPathEntry {
    param([Parameter(Mandatory = $true)][string]$Path)
    try {
        $null = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
        return $true
    }
    catch {
        return $false
    }
}

# rm -f: delete a file, succeed if it is already gone, never prompt. Remove-Item
# on a non-empty directory asks for confirmation; a headless host then throws
# NullReferenceException from ShouldContinue.
function Remove-NSFile {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        return
    }
    try {
        [IO.File]::Delete($Path)
    }
    catch {
    }
}

function Test-NSReparsePoint {
    param([Parameter(Mandatory = $true)][string]$Path)
    try {
        $item = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
        return [bool]($item.Attributes -band [IO.FileAttributes]::ReparsePoint)
    }
    catch {
        return $false
    }
}

function Resolve-NSCanonicalPath {
    param([Parameter(Mandatory = $true)][string]$Path)
    $resolved = Resolve-Path -LiteralPath $Path -ErrorAction Stop
    return [IO.Path]::GetFullPath($resolved.ProviderPath)
}

function Test-NSScratchPath {
    param([Parameter(Mandatory = $true)][string]$Path)
    $normalized = $Path.TrimEnd('\', '/').Replace('\', '/')
    return [bool]($normalized -match '^/workspace/scratch(?:/|$)')
}

function Get-NSWorkMode {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $record = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'work-mode'
    if (Test-NSReparsePoint $record) {
        throw 'work mode is malformed'
    }
    if (-not (Test-Path -LiteralPath $record -PathType Leaf)) {
        return 'repository'
    }
    $lines = [IO.File]::ReadAllLines($record)
    if ($lines.Count -lt 1) {
        throw 'work mode is unreadable'
    }
    $mode = $lines[0].Trim()
    if ($mode -notin @('repository', 'artifact')) {
        throw 'work mode is malformed'
    }
    return $mode
}

function Write-NSWorkMode {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][ValidateSet('repository', 'artifact')][string]$Mode
    )
    $ns = Join-Path $Workspace '.nightshift'
    Initialize-NSStateDir $Workspace
    New-NSLayoutParent $ns 'work-mode'
    $null = Write-NSAtomicLines -Path (Get-NSLayoutPath $ns 'work-mode') -Lines @($Mode)
}

function Get-NSProposedWorkMode {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $project = Resolve-NSCanonicalPath $Workspace
    if (Test-NSScratchPath $project) {
        throw 'disposable scratch workspaces are refused'
    }
    $top = Invoke-NSGit $project @('rev-parse', '--show-toplevel')
    if (-not [string]::IsNullOrWhiteSpace($top)) {
        return 'repository'
    }
    foreach ($child in Get-ChildItem -LiteralPath $project -Directory -Force -ErrorAction SilentlyContinue) {
        if ($child.Name.StartsWith('.')) {
            continue
        }
        if ($child.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            continue
        }
        $candidate = Invoke-NSGit $child.FullName @('rev-parse', '--show-toplevel')
        if (-not [string]::IsNullOrWhiteSpace($candidate)) {
            return 'repository'
        }
    }
    return 'artifact'
}

# Get-NSStateDirOwner <dir> - the folder a working directory stands for. A directory inside a
# `.nightshift/` state folder is that folder's owner, the directory above it: a shell left in
# `.nightshift/` or `.nightshift/run/` still means the workspace, never a nested
# `.nightshift/.nightshift`. A `.nightshift` folder that holds its own `.nightshift/` is a
# workspace in its own right and is kept. Anything else, and a path that does not resolve, is
# returned as given. Mirrors ns_state_dir_owner.
function Get-NSStateDirOwner {
    param([Parameter(Mandatory = $true)][string]$Directory)
    try { $dir = (Resolve-Path -LiteralPath $Directory -ErrorAction Stop).ProviderPath }
    catch { return $Directory }
    $probe = $dir.TrimEnd([char]'/', [char]'\')
    while (-not [string]::IsNullOrEmpty($probe)) {
        $parent = [IO.Path]::GetDirectoryName($probe)
        if ([IO.Path]::GetFileName($probe) -ceq '.nightshift' -and
            -not (Test-Path -LiteralPath (Join-Path $probe '.nightshift') -PathType Container)) {
            if ([string]::IsNullOrEmpty($parent)) { return $probe }
            return $parent
        }
        if ([string]::IsNullOrEmpty($parent) -or $parent -ceq $probe) { break }
        $probe = $parent
    }
    return $dir
}

function Resolve-NSWorkspaceRoot {
    param([Parameter(Mandatory = $true)][string]$HostRoot)

    $hostPath = Resolve-NSCanonicalPath $HostRoot
    $link = Join-Path $hostPath '.nightshift-link'
    if (-not (Test-NSPathEntry $link)) {
        return $hostPath
    }
    if ((Test-NSReparsePoint $link) -or -not (Test-Path -LiteralPath $link -PathType Leaf)) {
        throw 'invalid .nightshift-link'
    }

    $lines = [IO.File]::ReadAllLines($link)
    if ($lines.Count -ne 1 -or [string]::IsNullOrWhiteSpace($lines[0])) {
        throw 'invalid .nightshift-link'
    }
    $target = $lines[0]
    if (-not [IO.Path]::IsPathRooted($target)) {
        throw 'invalid .nightshift-link'
    }

    $workspace = Resolve-NSCanonicalPath $target
    if (-not (Test-Path -LiteralPath (Join-Path $workspace '.nightshift') -PathType Container)) {
        throw 'invalid .nightshift-link'
    }
    return $workspace
}

function Confirm-NSWorkTargetLink {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    try {
        $ws = Resolve-NSCanonicalPath $Workspace
        $target = Resolve-NSWorkTarget $ws
        if ([string]::IsNullOrEmpty($target) -or $target -eq $ws) { return $true }
        if (-not (Test-Path -LiteralPath $target -PathType Container)) { return $false }
        try {
            if ((Resolve-NSWorkspaceRoot $target) -eq $ws) { return $true }
        }
        catch {
        }
        $link = Join-Path $target '.nightshift-link'
        if (Test-NSReparsePoint $link) { return $false }
        $null = Write-NSAtomicLines -Path $link -Lines @($ws)
        # Git reads info/exclude from the common directory, which a linked worktree shares.
        $gitDirectory = Invoke-NSGit $target @('rev-parse', '--git-common-dir')
        if (-not [string]::IsNullOrWhiteSpace($gitDirectory)) {
            if (-not [IO.Path]::IsPathRooted($gitDirectory)) {
                $gitDirectory = Join-Path $target $gitDirectory
            }
            $info = Join-Path $gitDirectory 'info'
            $null = New-Item -ItemType Directory -Path $info -Force
            $exclude = Join-Path $info 'exclude'
            $lines = if (Test-Path -LiteralPath $exclude -PathType Leaf) {
                @([IO.File]::ReadAllLines($exclude))
            }
            else {
                @()
            }
            if ($lines -notcontains '.nightshift-link') {
                $null = Write-NSAtomicLines -Path $exclude -Lines @($lines + '.nightshift-link')
            }
        }
        return $true
    }
    catch {
        return $false
    }
}

# Windows PowerShell 5.1 turns redirected native stderr into ErrorRecords. With
# $ErrorActionPreference=Stop, `git ... 2>$null` then aborts - including CRLF
# warnings and "unknown revision 'HEAD'" on an unborn branch.
function Invoke-NSGitCommand {
    param(
        [Parameter(Mandatory = $true)][string]$Directory,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$Arguments
    )
    $previous = $ErrorActionPreference
    $hadNative = Test-Path Variable:PSNativeCommandUseErrorActionPreference
    $previousNative = $false
    if ($hadNative) {
        $previousNative = $PSNativeCommandUseErrorActionPreference
        $PSNativeCommandUseErrorActionPreference = $false
    }
    $ErrorActionPreference = 'Continue'
    try {
        $output = & git -C $Directory @Arguments 2>&1
        $code = $LASTEXITCODE
        if ($null -eq $code) {
            $code = 1
        }
        $lines = [Collections.Generic.List[string]]::new()
        foreach ($item in @($output)) {
            if ($null -eq $item) {
                continue
            }
            $text = [string]$item
            if (-not [string]::IsNullOrEmpty($text)) {
                $lines.Add($text)
            }
        }
        return [pscustomobject]@{
            ExitCode = [int]$code
            Text     = ($lines -join "`n")
            Lines    = $lines.ToArray()
        }
    }
    catch {
        return [pscustomobject]@{
            ExitCode = 127
            Text     = [string]$_.Exception.Message
            Lines    = @()
        }
    }
    finally {
        $ErrorActionPreference = $previous
        if ($hadNative) {
            $PSNativeCommandUseErrorActionPreference = $previousNative
        }
    }
}

function Invoke-NSGit {
    param(
        [Parameter(Mandatory = $true)][string]$Directory,
        [Parameter(Mandatory = $true)][string[]]$Arguments
    )
    $result = Invoke-NSGitCommand $Directory $Arguments
    if ($result.ExitCode -ne 0) {
        return $null
    }
    return (($result.Lines | Select-Object -First 1) -as [string]).Trim()
}

function Get-NSGitDiffText {
    param(
        [Parameter(Mandatory = $true)][string]$Repository,
        [Parameter(Mandatory = $true)][string[]]$Arguments
    )
    $result = Invoke-NSGitCommand $Repository $Arguments
    if ($result.ExitCode -eq 0) {
        return [string]$result.Text
    }
    return $null
}

# Get-NSShiftWorktreeField <workspace> <key> - one key=value line of the shift worktree record (path,
# branch, base, checkout, shift), or ''. Mirrors ns_shift_worktree_field.
# Test-NSClaudeTrustsRepo <dir> - 'Trusted' when Claude Code has trusted the repository <dir> belongs
# to, 'Untrusted' when it has not, 'Unknown' when that cannot be read. Claude Code keys trust by the
# repository's main checkout and ignores the permission grants in the project settings of a
# repository it has not trusted. Mirrors ns_claude_trusts_repo.
function Test-NSClaudeTrustsRepo {
    param([Parameter(Mandatory = $true)][string]$Directory)
    $base = if ([string]::IsNullOrEmpty($env:CLAUDE_CONFIG_DIR)) { $HOME } else { $env:CLAUDE_CONFIG_DIR }
    $config = Join-Path $base '.claude.json'
    if (-not (Test-Path -LiteralPath $config -PathType Leaf)) { return 'Unknown' }
    $repo = Get-NSClaudeRepoRoot $Directory
    if ($repo.Length -eq 0) { return 'Unknown' }
    try { $projects = ([IO.File]::ReadAllText($config) | ConvertFrom-Json).projects } catch { return 'Unknown' }
    if ($null -eq $projects) { return 'Untrusted' }
    $entry = $projects.PSObject.Properties[$repo]
    if ($null -ne $entry -and $null -ne $entry.Value.PSObject.Properties['hasTrustDialogAccepted'] -and $entry.Value.hasTrustDialogAccepted -eq $true) { return 'Trusted' }
    return 'Untrusted'
}

# Get-NSClaudeRepoRoot <dir> - the main checkout of the repository <dir> belongs to, '' outside one.
function Get-NSClaudeRepoRoot {
    param([Parameter(Mandatory = $true)][string]$Directory)
    $found = Invoke-NSGitCommand $Directory @('rev-parse', '--path-format=absolute', '--git-common-dir')
    if ($found.ExitCode -ne 0) { return '' }
    $common = ([string]$found.Text).Trim()
    if ($common.EndsWith('/.git')) { return $common.Substring(0, $common.Length - 5) }
    return $common
}

function Get-NSShiftWorktreeField {
    param([Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Key)
    $path = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'shift-worktree'
    if ((Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) { return '' }
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        if ($line.StartsWith($Key + '=', [StringComparison]::Ordinal)) { return $line.Substring($Key.Length + 1).TrimEnd([char]"`r") }
    }
    return ''
}

# The shift id a continued shift's records carry from Start's preflight, which decides that the
# shift goes on, to the snapshot and worktree phases, which give it its new id. Mirrors
# NS_SHIFT_CONTINUED.
$script:NSShiftContinued = 'continued'

# Set-NSShiftWorktreeField <workspace> <key> <value> - write one value into the shift worktree
# record, keeping the others. Mirrors ns_record_set on that record.
function Set-NSShiftWorktreeField {
    param([Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Key,
          [AllowEmptyString()][string]$Value)
    $path = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'shift-worktree'
    if (Test-NSReparsePoint $path) { throw "the shift worktree record is a link: $path" }
    $lines = New-Object Collections.Generic.List[string]
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        foreach ($line in [IO.File]::ReadAllLines($path)) {
            if (-not $line.StartsWith($Key + '=', [StringComparison]::Ordinal)) { $lines.Add($line.TrimEnd("`r")) }
        }
    }
    $lines.Add($Key + '=' + $Value)
    [IO.File]::WriteAllText($path, (($lines -join "`n") + "`n"), (New-Object Text.UTF8Encoding($false)))
}

# Test-NSShiftWorktreeContinued <workspace> - whether the shift worktree record is one Start's
# preflight carried for a continued shift and no phase has adopted yet.
function Test-NSShiftWorktreeContinued {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    return ((Get-NSShiftWorktreeField $Workspace 'shift') -ceq $script:NSShiftContinued)
}

# Invoke-NSShiftCarry <workspace> - a shift that goes on keeps the worktree and the file map it
# started: both records are marked continued, and the phase that knows the new shift id adopts them.
# Mirrors ns_shift_carry.
function Invoke-NSShiftCarry {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    if ((Get-NSShiftWorktreeField $Workspace 'path').Length -gt 0) {
        Set-NSShiftWorktreeField $Workspace 'shift' $script:NSShiftContinued
    }
    if ((Get-NSFileMapField $Workspace 'base').Length -gt 0) {
        Set-NSFileMapField $Workspace 'shift' $script:NSShiftContinued
    }
}

# Get-NSShiftWorktreeCurrent <workspace> - the worktree path when the record belongs to the shift on
# record now (its policy, its ending once clocked out, or a shift Start is continuing) and the folder
# is still a checkout; '' otherwise. A record left by an earlier shift is never followed. Mirrors
# ns_shift_worktree_current.
function Get-NSShiftWorktreeCurrent {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $path = Get-NSShiftWorktreeField $Workspace 'path'
    $shift = Get-NSShiftWorktreeField $Workspace 'shift'
    if ($path.Length -eq 0 -or $shift.Length -eq 0) { return '' }
    $current = ''
    $state = Get-NSShiftPolicyState $Workspace
    if ([string]$state['state'] -ceq 'valid') { $current = [string](Get-NSRecordText $state['policy'] 'shiftId') }
    $ended = Get-NSEndedField $Workspace 'shiftId'
    if ($shift -cne $current -and $shift -cne $ended -and $shift -cne $script:NSShiftContinued) { return '' }
    if (-not (Test-Path -LiteralPath $path -PathType Container) -or (Test-NSReparsePoint $path)) { return '' }
    if ($null -eq (Invoke-NSGit $path @('rev-parse', '--show-toplevel'))) { return '' }
    return $path
}

# Resolve-NSWorkTarget <workspace> - where the shift works: the worktree record of the shift on record
# when it runs in its own worktree, otherwise the owner's checkout. Mirrors ns_work_target.
function Resolve-NSWorkTarget {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    if ((Get-NSWorkMode (Resolve-NSCanonicalPath $Workspace)) -ne 'artifact') {
        $worktree = Get-NSShiftWorktreeCurrent $Workspace
        if ($worktree.Length -gt 0) { return (Resolve-NSCanonicalPath $worktree) }
    }
    return (Resolve-NSOwnerWorkTarget $Workspace)
}

# Get-NSGitUserName <workspace> - the Git user name of the work target.
# The work target is where the shift commits. When that target cannot be resolved, the name is
# read from the workspace. Empty when Git has no user name. Mirrors ns_git_user_name.
function Get-NSGitUserName {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $target = $Workspace
    try {
        $resolved = Resolve-NSWorkTarget $Workspace
        if (-not [string]::IsNullOrEmpty($resolved)) { $target = $resolved }
    }
    catch { $target = $Workspace }
    $name = ''
    $saved = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { $name = @(& git -C $target config user.name 2>$null) -join '' }
    catch { $name = '' }
    finally { $ErrorActionPreference = $saved }
    if ($null -eq $name) { $name = '' }
    return ([string]$name).Replace("`r", '').Replace("`n", '')
}

# Resolve-NSOwnerWorkTarget <workspace> - the owner's own work target, never a shift worktree.
# Mirrors ns_owner_work_target.
function Resolve-NSOwnerWorkTarget {
    param([Parameter(Mandatory = $true)][string]$Workspace)

    $project = Resolve-NSCanonicalPath $Workspace
    $mode = Get-NSWorkMode $project
    $record = Get-NSLayoutPath (Join-Path $project '.nightshift') 'work-target'
    if (Test-NSReparsePoint $record) {
        throw 'work target is unreadable'
    }
    if (Test-Path -LiteralPath $record -PathType Leaf) {
        $lines = [IO.File]::ReadAllLines($record)
        if ($lines.Count -lt 1 -or [string]::IsNullOrWhiteSpace($lines[0])) {
            throw 'work target is unreadable'
        }
        $target = $lines[0]
        if (-not [IO.Path]::IsPathRooted($target)) {
            $target = Join-Path $project $target
        }
        $folder = Resolve-NSCanonicalPath $target
        if (Test-NSScratchPath $folder) {
            throw 'work target is a disposable scratch workspace'
        }
        if ($mode -eq 'artifact') {
            if (-not (Test-Path -LiteralPath $folder -PathType Container)) {
                throw 'work target is not a directory'
            }
            return $folder
        }
        $top = Invoke-NSGit $target @('rev-parse', '--show-toplevel')
        if ([string]::IsNullOrWhiteSpace($top)) {
            throw 'work target is not a Git repository'
        }
        return (Resolve-NSCanonicalPath $top)
    }

    if ($mode -eq 'artifact') {
        if (Test-NSScratchPath $project) {
            throw 'work target is a disposable scratch workspace'
        }
        return $project
    }

    $top = Invoke-NSGit $project @('rev-parse', '--show-toplevel')
    if (-not [string]::IsNullOrWhiteSpace($top)) {
        return (Resolve-NSCanonicalPath $top)
    }

    $found = $null
    foreach ($child in Get-ChildItem -LiteralPath $project -Directory -Force -ErrorAction SilentlyContinue) {
        if ($child.Name.StartsWith('.')) {
            continue
        }
        if ($child.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            continue
        }
        $candidate = Invoke-NSGit $child.FullName @('rev-parse', '--show-toplevel')
        if ([string]::IsNullOrWhiteSpace($candidate)) {
            continue
        }
        $candidate = Resolve-NSCanonicalPath $candidate
        if ($null -ne $found -and $found -ne $candidate) {
            throw 'several child repositories require an explicit work target'
        }
        $found = $candidate
    }
    if ($null -eq $found) {
        throw 'no Git work target found'
    }
    return $found
}

function Write-NSWorkTarget {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Repository,
        [ValidateSet('repository', 'artifact')][string]$Mode = 'repository'
    )
    $top = $null
    if ($Mode -eq 'artifact') {
        $top = Resolve-NSCanonicalPath $Repository
        if (-not (Test-Path -LiteralPath $top -PathType Container)) {
            throw 'work target is not a directory'
        }
        if (Test-NSScratchPath $top) {
            throw 'work target is a disposable scratch workspace'
        }
    }
    else {
        $gitTop = Invoke-NSGit $Repository @('rev-parse', '--show-toplevel')
        if ([string]::IsNullOrWhiteSpace($gitTop)) {
            throw 'work target is not a Git repository'
        }
        $top = Resolve-NSCanonicalPath $gitTop
        if (Test-NSScratchPath $top) {
            throw 'work target is a disposable scratch workspace'
        }
    }
    $ns = Join-Path $Workspace '.nightshift'
    Write-NSWorkMode $Workspace $Mode
    New-NSLayoutParent $ns 'work-target'
    $null = Write-NSAtomicLines -Path (Get-NSLayoutPath $ns 'work-target') -Lines @($top)
    if (-not (Confirm-NSWorkTargetLink $Workspace)) {
        throw 'could not record the work-target link'
    }
}

function Get-NSReceiptsDir {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    return (Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'receipts')
}

function Test-NSUsableReceiptsDir {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $dir = Get-NSReceiptsDir $Workspace
    return ((Test-Path -LiteralPath $dir -PathType Container) -and -not (Test-NSReparsePoint $dir))
}

function Get-NSFileSha256 {
    param([Parameter(Mandatory = $true)][string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-NSReceiptSlug {
    param([AllowEmptyString()][string]$Text)
    $s = ([string]$Text).ToLowerInvariant() -replace '[^a-z0-9]+', '-'
    $s = $s.Trim('-')
    if ($s.Length -gt 60) {
        $s = $s.Substring(0, 60).TrimEnd('-')
    }
    return $s
}

function Get-NSReceiptsCount {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $dir = Get-NSReceiptsDir $Workspace
    if (-not (Test-NSUsableReceiptsDir $Workspace)) {
        return 0
    }
    return @(Get-ChildItem -LiteralPath $dir -File -Force -ErrorAction SilentlyContinue |
        Where-Object {
            -not $_.Name.StartsWith('.') -and
            -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint)
        }).Count
}

function Get-NSLatestReceipt {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $dir = Get-NSReceiptsDir $Workspace
    if (-not (Test-NSUsableReceiptsDir $Workspace)) {
        return $null
    }
    $files = @(Get-ChildItem -LiteralPath $dir -File -Force -ErrorAction SilentlyContinue |
        Where-Object {
            -not $_.Name.StartsWith('.') -and
            -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint)
        })
    if ($files.Count -eq 0) {
        return $null
    }
    # LastWriteTime first. Same-second uniqueness suffixes (`stamp-slug-n.md`)
    # sort before `stamp-slug.md` by name (`-` < `.`); map `.md` -> `-0.md` so
    # the unsuffixed sibling sorts first and `-n` wins the tie.
    $latest = @($files | Sort-Object @{
            Expression = { $_.LastWriteTimeUtc.Ticks }
        }, @{
            Expression = {
                if ($_.Name -like '*.md') {
                    $_.Name.Substring(0, $_.Name.Length - 3) + '-0.md'
                }
                else {
                    $_.Name
                }
            }
        })[-1]
    return $latest.FullName
}

function Get-NSReceiptsFingerprint {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $dir = Get-NSReceiptsDir $Workspace
    if (-not (Test-NSUsableReceiptsDir $Workspace)) {
        return 'none'
    }
    $files = @(Get-ChildItem -LiteralPath $dir -File -Force -ErrorAction SilentlyContinue |
        Where-Object {
            -not $_.Name.StartsWith('.') -and
            -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint)
        } |
        Sort-Object { $_.FullName })
    if ($files.Count -eq 0) {
        return 'none'
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $utf8 = New-Object Text.UTF8Encoding $false
        foreach ($file in $files) {
            $line = '{0} {1}{2}' -f (Get-NSFileSha256 $file.FullName), $file.Name, "`n"
            $bytes = $utf8.GetBytes($line)
            [void]$sha.TransformBlock($bytes, 0, $bytes.Length, $null, 0)
        }
        [void]$sha.TransformFinalBlock([byte[]]@(), 0, 0)
        return (([BitConverter]::ToString($sha.Hash)) -replace '-', '').ToLowerInvariant()
    }
    finally {
        $sha.Dispose()
    }
}

function Get-NSWorkTargetHead {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    try {
        $target = Resolve-NSWorkTarget $Workspace
        $head = Invoke-NSGit $target @('rev-parse', 'HEAD')
        if (-not [string]::IsNullOrWhiteSpace($head)) {
            return $head
        }
    }
    catch {
    }
    return 'nohead'
}

function Get-NSProgressToken {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $mode = 'repository'
    try {
        $mode = Get-NSWorkMode $Workspace
    }
    catch {
        $mode = 'repository'
    }
    $token = if ($mode -eq 'artifact') {
        Get-NSReceiptsFingerprint $Workspace
    }
    else {
        Get-NSWorkTargetHead $Workspace
    }
    $checkpoint = Get-NSGateCheckpointToken $Workspace
    return ($token + ':' + $checkpoint)
}

function Get-NSGateCheckpointToken {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $last = ''
    foreach ($record in (Get-NSEvidenceLedgerRecords $Workspace)) {
        if ((Get-NSRecordText $record 'domain') -ceq 'checkpoint') {
            $id = Get-NSRecordText $record 'id'
            if ($id.Length -gt 0) { $last = $id }
        }
    }
    if ($last.Length -eq 0) { return 'none' }
    return $last
}

function Get-NSEvidenceCountSummary {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $findings = 0; $open = 0; $baseline = 0; $checkpoint = 0
    foreach ($record in (Get-NSEvidenceLedgerRecords $Workspace)) {
        $findings++
        switch (Get-NSRecordText $record 'domain') {
            'baseline' { $baseline++ }
            'checkpoint' { $checkpoint++ }
        }
        if ((Get-NSRecordText $record 'status') -ceq 'open') { $open++ }
    }
    return ('findings={0} open={1} baseline={2} checkpoint={3}' -f $findings, $open, $baseline, $checkpoint)
}

function Get-NSStatusLiveness {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [int]$WatchMinutes = 0
    )
    $ns = Join-Path $Workspace '.nightshift'
    $pulse = Get-NSLayoutPath $ns 'pulse'
    if (-not (Test-NSPathEntry $pulse)) { return 'absent' }
    if (Test-NSReparsePoint $pulse) { return 'absent' }
    try {
        $line = ([IO.File]::ReadAllText($pulse, $script:NSUtf8NoBom)).Trim()
        $epochText = ($line -split '\s+', 2)[0]
        if ($epochText -cnotmatch '^[0-9]+$') { return 'absent' }
        $epoch = [long]$epochText
        $window = $WatchMinutes * 120
        if ($window -le 0) { $window = 1200 }
        if ((Get-NSUnixTime) - $epoch -lt $window) { return 'fresh' }
        return 'stale'
    }
    catch {
        return 'absent'
    }
}

function Get-NSStatusLastActivity {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $ns = Join-Path $Workspace '.nightshift'
    $pulse = Get-NSLayoutPath $ns 'pulse'
    if (-not (Test-NSPathEntry $pulse) -or (Test-NSReparsePoint $pulse)) { return '' }
    try {
        $line = ([IO.File]::ReadAllText($pulse, $script:NSUtf8NoBom)).Trim()
        return ($line -split '\s+', 2)[0]
    }
    catch {
        return ''
    }
}

function Get-NSStatusStallAttempts {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $stall = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'stall'
    if (-not (Test-NSPathEntry $stall) -or (Test-NSReparsePoint $stall)) { return 0 }
    try {
        $lines = [IO.File]::ReadAllLines($stall, $script:NSUtf8NoBom)
        if ($lines.Length -lt 2) { return 0 }
        $n = $lines[1].Trim()
        if ($n -cmatch '^[0-9]+$') { return [int]$n }
    }
    catch {
    }
    return 0
}

function Invoke-NSEvidenceArchive {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowEmptyString()][string]$ShiftId = ''
    )
    $paths = Get-NSEvidencePaths $Workspace
    $jsonl = $paths['jsonl']
    # The records move through findings.jsonl.archiving beside the ledger, so an archive interrupted at
    # any point and run again files every record exactly once.
    $stage = $jsonl + '.archiving'
    $isPlain = { param($Path) (Test-Path -LiteralPath $Path -PathType Leaf) -and -not (Test-NSReparsePoint $Path) }
    $liveHas = (& $isPlain $jsonl) -and (Get-Item -LiteralPath $jsonl).Length -gt 0
    if (-not $liveHas -and -not (& $isPlain $stage)) { return 0 }
    if ([string]::IsNullOrEmpty($ShiftId)) {
        $state = Get-NSShiftPolicyState $Workspace
        if ($state['state'] -ceq 'valid') { $ShiftId = [string]$state['policy']['shiftId'] }
    }
    if ([string]::IsNullOrEmpty($ShiftId)) { $ShiftId = 'unknown' }
    # The shift's own folder, at the path the ledger has live. A ledger already filed for the shift
    # keeps every record and gains the new ones.
    $directory = Get-NSArchiveGroup -Workspace $Workspace -Date (Get-Date -Format 'yyyy-MM-dd') -ShiftId $ShiftId
    if ($null -eq $directory -or (Test-NSReparsePoint $directory)) { return 2 }
    $ns = Join-Path $Workspace '.nightshift'
    $destination = Join-NSPath $directory (((Get-NSLayoutRelativePath $ns 'evidence') + '/findings.jsonl').Replace('/', [IO.Path]::DirectorySeparatorChar))
    if (-not (Test-NSArchiveDest $destination)) { return 2 }
    $null = [IO.Directory]::CreateDirectory((Split-Path -Parent $destination))
    $mutex = Enter-NSMutex -NightshiftDir $ns -Name ('evidence|' + $paths['rel']) -TimeoutMilliseconds 10000
    if ($null -eq $mutex) {
        [Console]::Error.WriteLine('evidence-archive: the ledger ' + $jsonl + ' stayed locked by another writer for ten seconds')
        return 2
    }
    try {
        # The staged records join the filed ledger once: a filed ledger that already ends with them is
        # the mark of an archive interrupted after it wrote them.
        $fileStage = {
            if (-not (& $isPlain $stage)) { return }
            $staged = [IO.File]::ReadAllBytes($stage)
            $filed = [byte[]]@()
            if (& $isPlain $destination) { $filed = [IO.File]::ReadAllBytes($destination) }
            $already = $filed.Length -ge $staged.Length
            for ($i = 0; $already -and $i -lt $staged.Length; $i++) {
                if ($filed[$filed.Length - $staged.Length + $i] -ne $staged[$i]) { $already = $false }
            }
            if (-not $already) {
                $tmp = $destination + '.tmp.' + $PID
                [IO.File]::WriteAllBytes($tmp, [byte[]]($filed + $staged))
                if (Test-Path -LiteralPath $destination -PathType Leaf) { [IO.File]::Replace($tmp, $destination, [NullString]::Value) }
                else { [IO.File]::Move($tmp, $destination) }
            }
            [IO.File]::Delete($stage)
        }
        & $fileStage
        if ((& $isPlain $jsonl) -and (Get-Item -LiteralPath $jsonl).Length -gt 0) {
            [IO.File]::Move($jsonl, $stage)
            [IO.File]::WriteAllText($jsonl, '', $script:NSUtf8NoBom)
            & $fileStage
        }
    }
    finally {
        Exit-NSMutex $mutex
    }
    # The console, not the pipeline: the caller writes `exit (Invoke-NSEvidenceArchive ...)`, which
    # would consume this path as part of the expression's value and print nothing, and the archived
    # copy is the one thing the owner needs to be told about.
    [Console]::Out.Write($destination + "`n")
    return 0
}



# Get-NSStateLayoutNote <version> - how a workspace on an earlier layout keeps its files, for the
# messages that offer the move. Mirrors ns_state_layout_note.
function Get-NSStateLayoutNote {
    param([AllowEmptyString()][string]$Version)
    if ($Version -ceq '0' -or $Version -ceq '1') { return 'keeps every state file at the top of .nightshift/' }
    return "keeps the shift's own files beside the shared ones, not in a run folder"
}

function Get-NSStateKind {
    param([Parameter(Mandatory = $true)][string]$Workspace)

    $ns = Join-Path $Workspace '.nightshift'
    if (-not (Test-Path -LiteralPath $ns -PathType Container)) {
        return 'absent'
    }
    $marker = Get-NSLayoutPath $ns 'state-version'
    if (-not (Test-NSPathEntry $marker)) {
        return 'legacy'
    }
    if ((Test-NSReparsePoint $marker) -or -not (Test-Path -LiteralPath $marker -PathType Leaf)) {
        return 'malformed'
    }
    try {
        $lines = [IO.File]::ReadAllLines($marker)
    }
    catch {
        return 'malformed'
    }
    if ($lines.Count -ne 1 -or $lines[0] -notmatch '^(0|[1-9][0-9]{0,7})$') {
        return 'malformed'
    }
    $version = [int]$lines[0]
    if ($version -gt $script:NSStateVersion) {
        return 'future'
    }
    if ($version -eq $script:NSStateVersion) {
        return 'current'
    }
    return 'legacy'
}

function Get-NSStateRefuseMessage {
    param([Parameter(Mandatory = $true)][string]$Kind)
    if ($Kind -eq 'future') {
        return "Nightshift state-version is newer than this plugin supports (supported: $script:NSStateVersion). Upgrade Nightshift; never rewrite or downgrade the marker."
    }
    if ($Kind -eq 'malformed') {
        return 'Nightshift state-version is malformed. Inspect it only while unarmed; never guess a version.'
    }
    return 'Nightshift state-version is unsupported.'
}

# Merge-NSRulesObject <shared> <run> - the shared settings with the run's laid over them key by key:
# a block merges, any other value (an array included) replaces. Mirrors _ns_rules_overlay.
function Merge-NSRulesObject {
    param($Shared, $Run)
    foreach ($property in $Run.PSObject.Properties) {
        $existing = $Shared.PSObject.Properties[$property.Name]
        if ($null -ne $existing -and $existing.Value -is [pscustomobject] -and $property.Value -is [pscustomobject]) {
            $null = Merge-NSRulesObject $existing.Value $property.Value
        }
        elseif ($null -ne $existing) { $existing.Value = $property.Value }
        else { $Shared | Add-Member -NotePropertyName $property.Name -NotePropertyValue $property.Value }
    }
    return $Shared
}

# Get-NSMemberSettingsPath <nightshift-dir> - the member settings file the run this caller works on
# selected, '' when it selected none. Throws when the selection names a file that is not there.
# Mirrors _ns_rules_member_file.
function Get-NSMemberSettingsPath {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if (-not (Test-NSLayoutPerRun $NightshiftDir 'punch-list')) { return '' }
    $run = Get-NSLayoutRun $NightshiftDir
    if ($run.Length -eq 0) { return '' }
    $runRel = Get-NSLayoutRunDir $NightshiftDir $run
    if ($runRel.Length -eq 0) { $runRel = 'runs/' + $run }
    $record = Join-NSPath (Join-NSPath $NightshiftDir ($runRel.Replace('/', [IO.Path]::DirectorySeparatorChar))) (((Get-NSLayoutRelativePathAt 3 'member-settings') -replace '^runs/\*/', '').Replace('/', [IO.Path]::DirectorySeparatorChar))
    if (-not [IO.File]::Exists($record) -or (Test-NSReparsePoint $record)) { return '' }
    $lines = @([IO.File]::ReadAllLines($record))
    $name = $(if ($lines.Count -gt 0) { $lines[0].TrimEnd("`r") } else { '' })
    if ($name.Length -eq 0) { return '' }
    $file = Join-Path (Join-Path $NightshiftDir (Get-NSLayoutRelativePathAt 3 'settings')) ($name + '.json')
    if (-not [IO.File]::Exists($file) -or (Test-NSReparsePoint $file)) {
        throw "settings/$name.json is selected for run $run but is not there"
    }
    return $file
}

# Get-NSMemberSettingsProblems <workspace> <name> - why settings/<name>.json cannot be selected for a
# run, one line each: a name that is not one, a missing or malformed file, or a team block, which only
# the team's rules.json sets. Empty when it can be. Mirrors ns_member_settings_problems.
function Get-NSMemberSettingsProblems {
    param([Parameter(Mandatory = $true)][string]$Workspace, [AllowEmptyString()][string]$Name)
    $out = New-Object Collections.Generic.List[string]
    if ($Name -cnotmatch '^[a-z0-9][a-z0-9-]*$') {
        $out.Add("the name $Name is not a settings name: lowercase letters, digits and hyphens")
        return , $out.ToArray()
    }
    $ns = Join-Path $Workspace '.nightshift'
    $file = Join-Path (Join-Path $ns (Get-NSLayoutRelativePathAt 3 'settings')) ($Name + '.json')
    if (-not [IO.File]::Exists($file) -or (Test-NSReparsePoint $file)) {
        $out.Add("settings/$Name.json is not there")
        return , $out.ToArray()
    }
    try { $memberProblem = Get-NSRulesTextProblem $file }
    catch { $out.Add("settings/$Name.json: " + $_.Exception.Message); return , $out.ToArray() }
    if ($memberProblem.Length -gt 0) { $out.Add("settings/$Name.json: $memberProblem") }
    return , $out.ToArray()
}

# Get-NSRulesLiveProblem - the live file's fault from the last Get-NSRulesObject in this process,
# or '' when that read was the file as it is. A shift that is using its last good copy still
# reports the live fault here; Start refuses on it.
function Get-NSRulesLiveProblem {
    return [string]$script:NSRulesLiveProblem
}

# Get-NSRulesCopyDir <nightshift-dir> - the run directory that holds the last rules that read,
# when the layout keeps a run/ folder for one resolved run. '' when it does not.
function Get-NSRulesCopyDir {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if ((Test-NSLayoutPerRun $NightshiftDir 'punch-list') -and (Get-NSLayoutRun $NightshiftDir).Length -eq 0) {
        return ''
    }
    $armed = Get-NSLayoutPath $NightshiftDir 'armed'
    $dir = Split-Path -Parent $armed
    if ((Split-Path -Leaf $dir) -cne 'run') { return '' }
    if (-not [IO.Directory]::Exists($dir) -or (Test-NSReparsePoint $dir)) { return '' }
    return $dir
}

function Get-NSNightshiftRelative {
    param([string]$NightshiftDir, [string]$Path)
    $root = $NightshiftDir.TrimEnd('\', '/')
    if ($Path.StartsWith($root + '\') -or $Path.StartsWith($root + '/')) {
        return ($Path.Substring($root.Length).TrimStart('\', '/') -replace '\\', '/')
    }
    return [IO.Path]::GetFileName($Path)
}

# Get-NSRulesPatternProblem <rules> [prefix] - the first elevation pattern New-NSPolicyRegex
# refuses, as `elevation.<category>.pattern is not a valid extended regular expression`,
# prefixed with the layer's path when one is given. '' when every pattern is accepted.
function Get-NSRulesPatternProblem {
    param($Rules, [AllowEmptyString()][string]$Prefix = '')
    if ($null -eq $Rules) { return '' }
    $elevation = $Rules.PSObject.Properties['elevation']
    if ($null -eq $elevation -or $null -eq $elevation.Value) { return '' }
    if ($elevation.Value -is [string] -or $elevation.Value -is [ValueType] -or $elevation.Value -is [Array]) { return '' }
    foreach ($category in $elevation.Value.PSObject.Properties) {
        if ($null -eq $category.Value -or $category.Value -is [string] -or $category.Value -is [ValueType]) { continue }
        $patternProperty = $category.Value.PSObject.Properties['pattern']
        if ($null -eq $patternProperty -or $patternProperty.Value -isnot [string]) { continue }
        $pattern = [string]$patternProperty.Value
        if ($pattern.Length -eq 0) { continue }
        try { $null = New-NSPolicyRegex $pattern }
        catch {
            $reason = "elevation.$($category.Name).pattern is not a valid extended regular expression"
            if ($Prefix.Length -gt 0) { return "${Prefix}: $reason" }
            return $reason
        }
    }
    return ''
}

function Copy-NSRulesFileIfChanged {
    param([string]$Source, [string]$Destination)
    if (-not [IO.File]::Exists($Source) -or (Test-NSReparsePoint $Source)) { return }
    if ([IO.File]::Exists($Destination) -and -not (Test-NSReparsePoint $Destination)) {
        $sourceHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $Source).Hash
        $destHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $Destination).Hash
        if ($sourceHash -eq $destHash) { return }
    }
    elseif (Test-NSReparsePoint $Destination) { Remove-Item -LiteralPath $Destination -Force }
    $temporary = $Destination + '.tmp'
    [IO.File]::Copy($Source, $temporary, $true)
    if ([IO.File]::Exists($Destination)) { [IO.File]::Delete($Destination) }
    [IO.File]::Move($temporary, $Destination)
}

# Save-NSRulesLastGood - copy the files that just read into the run directory. A layer that is
# no longer part of the read is dropped. A repaired file clears the note.
function Save-NSRulesLastGood {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$SharedPath,
        [AllowEmptyString()][string]$MemberPath,
        [AllowEmptyString()][string]$RunPath
    )
    # A caller that is only consulting a setting, such as a migration plan, sets this so the
    # consultation does not itself write a file.
    if ($script:NSRulesNoCopy) { return }
    $dir = Get-NSRulesCopyDir $NightshiftDir
    if ($dir.Length -eq 0) { return }
    Copy-NSRulesFileIfChanged $SharedPath (Join-Path $dir 'last-rules.json')
    $memberCopy = Join-Path $dir 'last-rules-member.json'
    if ($MemberPath.Length -gt 0) { Copy-NSRulesFileIfChanged $MemberPath $memberCopy }
    elseif ([IO.File]::Exists($memberCopy)) { [IO.File]::Delete($memberCopy) }
    $runCopy = Join-Path $dir 'last-rules-run.json'
    if ($RunPath.Length -gt 0) { Copy-NSRulesFileIfChanged $RunPath $runCopy }
    elseif ([IO.File]::Exists($runCopy)) { [IO.File]::Delete($runCopy) }
    $noted = Join-Path $dir 'last-rules-noted'
    if ([IO.File]::Exists($noted)) { [IO.File]::Delete($noted) }
}

# Add-NSRulesBreakNote - the first failure of a broken stretch writes one shift-log line and one
# parked note. The marker is what makes the next read quiet.
function Add-NSRulesBreakNote {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$RunDir,
        [AllowEmptyString()][string]$Reason
    )
    $noted = Join-Path $RunDir 'last-rules-noted'
    if ([IO.File]::Exists($noted)) { return }
    $stream = $null
    try {
        $stream = New-Object IO.FileStream($noted, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    }
    catch { return }
    finally { if ($null -ne $stream) { $stream.Dispose() } }
    $flat = ([string]$Reason -replace '[\x00-\x1F]', ' ').Trim()
    if ($flat.Length -eq 0) { $flat = 'unreadable' }
    try {
        Write-NSControlLog $NightshiftDir "rules.json could not be read ($flat); the shift keeps the last rules that read correctly"
        Add-NSWatchmanNotice $NightshiftDir "rules.json broke ($flat). The shift keeps enforcing the last rules that read correctly until the file is fixed."
    }
    catch { Remove-Item -LiteralPath $noted -Force -ErrorAction SilentlyContinue }
}

# Read-NSRulesLastGood <nightshift-dir> <reason> - the last rules that read, while a shift is
# armed and a copy is in the run directory. $null otherwise. The first use of a broken stretch
# writes the note.
function Read-NSRulesLastGood {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$Reason
    )
    if (-not (Test-NSLayoutLive $NightshiftDir)) { return $null }
    $dir = Get-NSRulesCopyDir $NightshiftDir
    if ($dir.Length -eq 0) { return $null }
    $shared = Join-Path $dir 'last-rules.json'
    if (-not [IO.File]::Exists($shared) -or (Test-NSReparsePoint $shared)) { return $null }
    try {
        $parsed = Get-Content -LiteralPath $shared -Raw -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
        $member = Join-Path $dir 'last-rules-member.json'
        if ([IO.File]::Exists($member) -and -not (Test-NSReparsePoint $member)) {
            $memberParsed = Get-Content -LiteralPath $member -Raw -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
            $parsed = Merge-NSRulesObject $parsed $memberParsed
        }
        $runCopy = Join-Path $dir 'last-rules-run.json'
        if ([IO.File]::Exists($runCopy) -and -not (Test-NSReparsePoint $runCopy)) {
            $runParsed = Get-Content -LiteralPath $runCopy -Raw -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
            $parsed = Merge-NSRulesObject $parsed $runParsed
        }
    }
    catch { return $null }
    Add-NSRulesBreakNote $NightshiftDir $dir $Reason
    return $parsed
}

function Clear-NSRulesCache {
    $script:NSRulesCacheStamp = ''
    $script:NSRulesCache = $null
    $script:NSRulesCacheProblem = ''
}

# Get-NSRulesTextProblem <path> - the first reason lib/rules-read.awk gives for this file, or ''
# when the text is the accepted shape. Windows PowerShell 5.1 has no awk, so the same checks run
# here: a comment, a trailing comma, an invalid string, a list that is not strings, or nesting the
# schema does not describe. The helpers stay inside this function; the module exports one reader.
function Get-NSRulesTextProblem {
    param([Parameter(Mandatory = $true)][string]$Path)
    $text = [IO.File]::ReadAllText($Path)
    if ($null -eq $text) { $text = '' }
    $state = @{
        Src = $text
        N = $text.Length
        I = 0
        Reason = ''
        Decoded = ''
    }

    function Fail {
        param([string]$Reason)
        $state.Reason = $Reason
        throw (New-Object InvalidOperationException $Reason)
    }
    function Peek {
        if ($state.I -ge $state.N) { return '' }
        return $state.Src.Substring($state.I, 1)
    }
    function Test-Digit {
        param([string]$C)
        if ($C.Length -ne 1) { return $false }
        $n = [int][char]$C
        return ($n -ge 48 -and $n -le 57)
    }
    function Slice {
        param([int]$Count)
        if ($Count -lt 1 -or ($state.I + $Count) -gt $state.N) { return '' }
        return $state.Src.Substring($state.I, $Count)
    }
    function Skip-Ws {
        while ($state.I -lt $state.N) {
            $c = $state.Src.Substring($state.I, 1)
            if ($c -ceq ' ' -or $c -ceq "`t" -or $c -ceq "`n" -or $c -ceq "`r") {
                $state.I += 1
                continue
            }
            break
        }
        if ($state.I -ge $state.N) { return }
        $c = $state.Src.Substring($state.I, 1)
        if ($c -ceq '#') { Fail 'comment' }
        if ($c -ceq '/') {
            $n2 = ''
            if (($state.I + 1) -lt $state.N) { $n2 = $state.Src.Substring($state.I + 1, 1) }
            if ($n2 -ceq '/' -or $n2 -ceq '*') { Fail 'comment' }
        }
    }
    function Parse-String {
        if ((Peek) -cne '"') { Fail 'invalid string' }
        $state.I += 1
        $out = New-Object Text.StringBuilder
        while ($state.I -lt $state.N) {
            $c = $state.Src.Substring($state.I, 1)
            if ($c -ceq '"') {
                $state.I += 1
                $state.Decoded = $out.ToString()
                return
            }
            if (([int][char]$c) -lt 32) { Fail 'invalid string' }
            if ($c -ceq '\') {
                $state.I += 1
                if ($state.I -ge $state.N) { Fail 'invalid string' }
                $e = $state.Src.Substring($state.I, 1)
                if ($e -ceq 'u') {
                    # i sits on u; the four hex digits follow, then the scan moves past them.
                    $hexAt = $state.I + 1
                    if (($hexAt + 4) -gt $state.N) { Fail 'invalid string' }
                    $hex = $state.Src.Substring($hexAt, 4)
                    $code = 0
                    foreach ($h in $hex.ToCharArray()) {
                        $d = [int]$h
                        if ($d -ge 48 -and $d -le 57) { $d = $d - 48 }
                        elseif ($d -ge 97 -and $d -le 102) { $d = $d - 87 }
                        elseif ($d -ge 65 -and $d -le 70) { $d = $d - 55 }
                        else { Fail 'invalid string' }
                        $code = ($code * 16) + $d
                    }
                    $null = $out.Append([char]$code)
                    $state.I += 5
                    continue
                }
                if ($e -ceq '"' -or $e -ceq '\' -or $e -ceq '/') { $null = $out.Append($e) }
                elseif ($e -ceq 'b') { $null = $out.Append([char]8) }
                elseif ($e -ceq 'f') { $null = $out.Append([char]12) }
                elseif ($e -ceq 'n') { $null = $out.Append([char]10) }
                elseif ($e -ceq 'r') { $null = $out.Append([char]13) }
                elseif ($e -ceq 't') { $null = $out.Append([char]9) }
                else { Fail 'invalid string' }
                $state.I += 1
                continue
            }
            $null = $out.Append($c)
            $state.I += 1
        }
        Fail 'invalid string'
    }
    function Test-FlatKey {
        param([string]$Key)
        if ($Key.IndexOf([char]9) -ge 0 -or $Key.IndexOf([char]10) -ge 0) { Fail 'unexpected nesting' }
    }
    function Parse-Number {
        $c = Peek
        if (-not (Test-Digit $c)) { Fail 'unknown type' }
        if ($c -ceq '0') {
            $state.I += 1
            if (Test-Digit (Peek)) { Fail 'unknown type' }
        }
        else {
            while (Test-Digit (Peek)) { $state.I += 1 }
        }
        $c = Peek
        if ($c -ceq '.' -or $c -ceq 'e' -or $c -ceq 'E') { Fail 'unknown type' }
    }
    function Parse-Bool {
        $c = Peek
        if ($c -ceq 't') {
            if ((Slice 4) -cne 'true') { Fail 'unknown type' }
            $state.I += 4
            return
        }
        if ($c -ceq 'f') {
            if ((Slice 5) -cne 'false') { Fail 'unknown type' }
            $state.I += 5
            return
        }
        Fail 'unknown type'
    }
    function Parse-Null {
        if ((Slice 4) -cne 'null') { Fail 'unknown type' }
        $state.I += 4
    }
    # After a value: a comma continues, the closer ends the collection, anything else is truncated.
    function Step-Separator {
        param([string]$Closer)
        $c = Peek
        if ($c -ceq ',') {
            $state.I += 1
            Skip-Ws
            if ((Peek) -ceq $Closer) { Fail 'trailing comma' }
            return 'more'
        }
        if ($c -ceq $Closer) {
            $state.I += 1
            return 'done'
        }
        Fail 'truncated JSON'
    }
    function Parse-StringArray {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq ']') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq ']') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'unknown type' }
            Parse-String
            $first = $false
            Skip-Ws
            if ((Step-Separator ']') -ceq 'done') { return }
        }
    }
    function Parse-StringMap {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            Test-FlatKey $state.Decoded
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            if ((Peek) -cne '"') { Fail 'unexpected nesting' }
            Parse-String
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }
    function Parse-Elevation {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            Test-FlatKey $state.Decoded
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            if ((Peek) -cne '{') { Fail 'unexpected nesting' }
            Parse-StringMap
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }
    function Parse-Retention {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            Test-FlatKey $state.Decoded
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            if (-not (Test-Digit (Peek))) { Fail 'unexpected nesting' }
            Parse-Number
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }
    function Parse-Settings {
        param([string]$Block, [string]$Prefix)
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            $key = $state.Decoded
            Test-FlatKey $key
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            $c = Peek
            if ($c -ceq '"') { Parse-String }
            elseif ($c -ceq 't' -or $c -ceq 'f') { Parse-Bool }
            elseif (Test-Digit $c) { Parse-Number }
            elseif ($c -ceq 'n') { Parse-Null }
            elseif ($c -ceq '[') { Parse-StringArray }
            elseif ($c -ceq '{' -and $Prefix.Length -eq 0 -and (($Block -ceq 'receipts' -and $key -ceq 'evidence') -or ($Block -ceq 'catalogs'))) {
                Parse-Settings $Block ($key + '.')
            }
            else { Fail 'unexpected nesting' }
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }
    function Parse-WorkerChoice {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            Test-FlatKey $state.Decoded
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            if ((Peek) -cne '"') { Fail 'unexpected nesting' }
            Parse-String
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }
    function Parse-WorkerFallback {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq ']') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq ']') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '{') { Fail 'unknown type' }
            Parse-WorkerChoice
            $first = $false
            Skip-Ws
            if ((Step-Separator ']') -ceq 'done') { return }
        }
    }
    function Parse-WorkerRole {
        param([string]$RoleName = '')
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            $key = $state.Decoded
            Test-FlatKey $key
            if ($key.IndexOf('.') -ge 0) { Fail 'unexpected nesting' }
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            $c = Peek
            if ($key -ceq 'fallback') {
                if ($c -cne '[') { Fail 'unknown type' }
                Parse-WorkerFallback
            }
            elseif ($key -ceq 'waitMinutes' -and $RoleName -ceq 'coordinator') {
                if (-not (Test-Digit $c)) { Fail 'unknown type' }
                Parse-Number
            }
            elseif ($c -ceq '"') { Parse-String }
            elseif ($c -ceq 'n') { Parse-Null }
            else { Fail 'unexpected nesting' }
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }
    function Parse-CustomUsage {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            $key = $state.Decoded
            if ($key -cne 'format' -and $key -cne 'inputTokens' -and $key -cne 'outputTokens') { Fail 'unexpected nesting' }
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            if ((Peek) -cne '"') { Fail 'unexpected nesting' }
            Parse-String
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }
    function Parse-CustomOne {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { Fail 'unknown type' }
        $got = $false
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                if (-not $got) { Fail 'unknown type' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            $key = $state.Decoded
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            if ($key -ceq 'command') {
                if ((Peek) -cne '"') { Fail 'unexpected nesting' }
                Parse-String
                if ($state.Decoded.Length -eq 0) { Fail 'unknown type' }
                $got = $true
            }
            elseif ($key -ceq 'usage') {
                if ((Peek) -cne '{') { Fail 'unexpected nesting' }
                Parse-CustomUsage
            }
            else { Fail 'unexpected nesting' }
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') {
                if (-not $got) { Fail 'unknown type' }
                return
            }
        }
    }
    function Parse-CustomMap {
        $state.I += 1
        Skip-Ws
        $state.CustomSeen = @{}
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            $key = $state.Decoded
            Test-FlatKey $key
            if ($key -cnotmatch '^[a-z0-9][a-z0-9-]*$') { Fail 'unexpected nesting' }
            if ($state.CustomSeen.ContainsKey($key)) { Fail 'unexpected nesting' }
            $state.CustomSeen[$key] = $true
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            if ((Peek) -cne '{') { Fail 'unexpected nesting' }
            Parse-CustomOne
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }
    function Parse-Workers {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            $role = $state.Decoded
            Test-FlatKey $role
            if ($role.IndexOf('.') -ge 0) { Fail 'unexpected nesting' }
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            if ((Peek) -cne '{') { Fail 'unexpected nesting' }
            if ($role -ceq 'custom') { Parse-CustomMap }
            else { Parse-WorkerRole $state.Decoded }
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }
    function Parse-Top {
        param([string]$Key)
        $c = Peek
        if ($c -ceq '"') { Parse-String; return }
        if ($c -ceq 't' -or $c -ceq 'f') { Parse-Bool; return }
        if (Test-Digit $c) { Parse-Number; return }
        if ($c -ceq '[') { Parse-StringArray; return }
        if ($c -ceq '{') {
            if ($Key -ceq 'toolDeny') { Parse-StringMap; return }
            if ($Key -ceq 'elevation') { Parse-Elevation; return }
            if ($Key -ceq 'retention') { Parse-Retention; return }
            if ($Key -ceq 'shift' -or $Key -ceq 'handoff' -or $Key -ceq 'archive' -or $Key -ceq 'recovery' -or $Key -ceq 'receipts' -or $Key -ceq 'planRoom' -or $Key -ceq 'catalogs' -or $Key -ceq 'gates' -or $Key -ceq 'edgeCases' -or $Key -ceq 'runs' -or $Key -ceq 'askOwner') {
                Parse-Settings $Key ''
                return
            }
            if ($Key -ceq 'workers') { Parse-Workers; return }
            Fail 'unexpected nesting'
        }
        Fail 'unknown type'
    }
    function Parse-RulesObject {
        $state.I += 1
        Skip-Ws
        if ((Peek) -ceq '}') { $state.I += 1; return }
        $first = $true
        while ($true) {
            Skip-Ws
            $c = Peek
            if ($c -ceq '}') {
                if (-not $first) { Fail 'trailing comma' }
                $state.I += 1
                return
            }
            if ($c -cne '"') { Fail 'not a JSON object' }
            Parse-String
            $key = $state.Decoded
            Test-FlatKey $key
            Skip-Ws
            if ((Peek) -cne ':') { Fail 'truncated JSON' }
            $state.I += 1
            Skip-Ws
            Parse-Top $key
            $first = $false
            Skip-Ws
            if ((Step-Separator '}') -ceq 'done') { return }
        }
    }

    try {
        Skip-Ws
        if ($state.I -ge $state.N) { Fail 'empty document' }
        if ((Peek) -cne '{') { Fail 'not a JSON object' }
        Parse-RulesObject
        Skip-Ws
        if ($state.I -lt $state.N) { Fail 'unexpected nesting' }
        return ''
    }
    catch {
        if ($state.Reason.Length -gt 0) { return $state.Reason }
        throw
    }
}

function Get-NSRulesObject {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $script:NSRulesLiveProblem = ''
    $nsDir = Join-Path $Workspace '.nightshift'
    $path = Get-NSLayoutPath $nsDir 'rules'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        $restored = Read-NSRulesLastGood $nsDir 'missing'
        if ($null -ne $restored) {
            $script:NSRulesLiveProblem = 'missing'
            return $restored
        }
        $script:NSRulesLiveProblem = 'missing'
        Clear-NSRulesCache
        return $null
    }
    # In a workspace that keeps runs, the run this caller works on may change some settings in its
    # own rules file; it is laid over the shared one.
    $runPath = ''
    if (Test-NSLayoutPerRun $nsDir 'punch-list') {
        $run = Get-NSLayoutRun $nsDir
        if ($run.Length -gt 0) {
            $runRel = Get-NSLayoutRunDir $nsDir $run
            if ($runRel.Length -eq 0) { $runRel = 'runs/' + $run }
            $candidate = Join-NSPath (Join-NSPath $nsDir ($runRel.Replace('/', [IO.Path]::DirectorySeparatorChar))) (Get-NSLayoutRelativePathAt $script:NSLayoutVersion 'rules')
            if ([IO.File]::Exists($candidate) -and -not ([IO.File]::GetAttributes($candidate) -band [IO.FileAttributes]::ReparsePoint)) { $runPath = $candidate }
        }
    }
    $stamp = ''
    try {
        $memberPath = Get-NSMemberSettingsPath $nsDir
        $item = Get-Item -LiteralPath $path -ErrorAction Stop
        $stamp = '{0}:{1}:{2}' -f $item.FullName, $item.Length, $item.LastWriteTimeUtc.Ticks
        if ($memberPath.Length -gt 0) {
            $memberItem = Get-Item -LiteralPath $memberPath -ErrorAction Stop
            $stamp += '|{0}:{1}:{2}' -f $memberItem.FullName, $memberItem.Length, $memberItem.LastWriteTimeUtc.Ticks
        }
        if ($runPath.Length -gt 0) {
            $runItem = Get-Item -LiteralPath $runPath -ErrorAction Stop
            $stamp += '|{0}:{1}:{2}' -f $runItem.FullName, $runItem.Length, $runItem.LastWriteTimeUtc.Ticks
        }
        if ($script:NSRulesCacheStamp -eq $stamp) {
            $script:NSRulesLiveProblem = [string]$script:NSRulesCacheProblem
            return $script:NSRulesCache
        }
        # ConvertFrom-Json accepts any object. The text check is the one lib/rules-read.awk makes,
        # so a comment, a trailing comma, a bad string, a list that is not strings, or a value
        # nested where the schema does not allow one is refused here for the same reason.
        $sharedProblem = Get-NSRulesTextProblem $path
        if ($sharedProblem.Length -gt 0) { throw $sharedProblem }
        $sharedParsed = Get-Content -LiteralPath $path -Raw -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
        $memberParsed = $null
        $memberPrefix = ''
        if ($memberPath.Length -gt 0) {
            $memberProblem = Get-NSRulesTextProblem $memberPath
            if ($memberProblem.Length -gt 0) { throw ((Get-NSNightshiftRelative $nsDir $memberPath) + ': ' + $memberProblem) }
            $memberParsed = Get-Content -LiteralPath $memberPath -Raw -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
            $memberPrefix = Get-NSNightshiftRelative $nsDir $memberPath
        }
        $runParsed = $null
        $runPrefix = ''
        if ($runPath.Length -gt 0) {
            $runProblem = Get-NSRulesTextProblem $runPath
            if ($runProblem.Length -gt 0) { throw ((Get-NSNightshiftRelative $nsDir $runPath) + ': ' + $runProblem) }
            $runParsed = Get-Content -LiteralPath $runPath -Raw -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
            $runPrefix = Get-NSNightshiftRelative $nsDir $runPath
        }
        $problem = Get-NSRulesPatternProblem $sharedParsed ''
        if ($problem.Length -eq 0 -and $null -ne $memberParsed) {
            $problem = Get-NSRulesPatternProblem $memberParsed $memberPrefix
        }
        if ($problem.Length -eq 0 -and $null -ne $runParsed) {
            $problem = Get-NSRulesPatternProblem $runParsed $runPrefix
        }
        # Narrowest first: the run's own file, then the member settings the run selected, then the
        # team's.
        $parsed = $sharedParsed
        if ($null -ne $memberParsed) { $parsed = Merge-NSRulesObject $parsed $memberParsed }
        if ($null -ne $runParsed) { $parsed = Merge-NSRulesObject $parsed $runParsed }
        if ($problem.Length -eq 0) {
            Save-NSRulesLastGood $nsDir $path $memberPath $runPath
            $script:NSRulesCacheStamp = $stamp
            $script:NSRulesCache = $parsed
            $script:NSRulesCacheProblem = ''
            return $parsed
        }
        $restored = Read-NSRulesLastGood $nsDir $problem
        $script:NSRulesLiveProblem = $problem
        $script:NSRulesCacheProblem = $problem
        $script:NSRulesCacheStamp = $stamp
        if ($null -ne $restored) {
            $script:NSRulesCache = $restored
            return $restored
        }
        # No copy yet: hand back the live object so a broken pattern still denies, rather than
        # the guards falling through to the shipped patterns.
        $script:NSRulesCache = $parsed
        return $parsed
    }
    catch {
        $problem = ''
        if ($null -ne $_.Exception -and -not [string]::IsNullOrEmpty($_.Exception.Message)) {
            $problem = ($_.Exception.Message -split '\r?\n')[0].Trim()
        }
        if ($problem.Length -eq 0) { $problem = 'unreadable or not a JSON object' }
        $restored = Read-NSRulesLastGood $nsDir $problem
        $script:NSRulesLiveProblem = $problem
        if ($null -ne $restored) {
            if ($stamp.Length -gt 0) {
                $script:NSRulesCacheStamp = $stamp
                $script:NSRulesCache = $restored
                $script:NSRulesCacheProblem = $problem
            }
            return $restored
        }
        Clear-NSRulesCache
        return $null
    }
}

function Get-NSRule {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Key,
        [AllowEmptyString()][string]$Override = ''
    )
    if (-not [string]::IsNullOrEmpty($Override)) {
        return $Override
    }
    $rules = Get-NSRulesObject $Workspace
    if ($null -eq $rules) {
        return ''
    }
    $property = $rules.PSObject.Properties[$Key]
    if ($null -eq $property -or $null -eq $property.Value) {
        return ''
    }
    if ($property.Value -is [string] -or $property.Value -is [ValueType]) {
        return [string]$property.Value
    }
    return ($property.Value | ConvertTo-Json -Compress -Depth 20)
}

function Get-NSToolRules {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowEmptyString()][string]$Override = ''
    )
    try {
        if (-not [string]::IsNullOrEmpty($Override)) {
            $map = $Override | ConvertFrom-Json -ErrorAction Stop
        }
        else {
            $rules = Get-NSRulesObject $Workspace
            if ($null -eq $rules) {
                return $null
            }
            $property = $rules.PSObject.Properties['toolDeny']
            if ($null -eq $property) {
                return [pscustomobject]@{}
            }
            $map = $property.Value
        }
        if ($null -eq $map -or $map -is [Array] -or $map -is [string] -or $map -is [ValueType]) {
            throw 'invalid toolDeny'
        }
        foreach ($property in $map.PSObject.Properties) {
            if ($property.Value -isnot [string]) {
                throw 'invalid toolDeny'
            }
        }
        return $map
    }
    catch {
        throw 'toolDeny is not a JSON object of string values'
    }
}

function Get-NSBoxCounts {
    param([Parameter(Mandatory = $true)][string]$PunchList)
    $open = 0
    $ticked = 0
    $stopped = 0
    $inItems = $false
    $readable = $true
    if (Test-Path -LiteralPath $PunchList -PathType Leaf) {
        try {
            foreach ($line in [IO.File]::ReadLines($PunchList)) {
                if (-not $inItems) {
                    if ($line -match '^## Items\s*$') {
                        $inItems = $true
                    }
                    continue
                }
                if ($line -match '^\s*-\s*\[\s\]') {
                    $open++
                }
                elseif ($line -match '^\s*-\s*\[[xX]\]') {
                    $ticked++
                }
                elseif ($line -match '^\s*-\s*\[-\]') {
                    $stopped++
                }
            }
        }
        catch {
            $readable = $false
            $open = 0
            $ticked = 0
            $stopped = 0
        }
    }
    return [pscustomobject]@{ Open = $open; Ticked = $ticked; Stopped = $stopped; Total = ($open + $ticked); Readable = $readable }
}

function Get-NSOpenBoxesInFile {
    param([Parameter(Mandatory = $true)][string]$Path)
    $open = 0
    if (Test-Path -LiteralPath $Path -PathType Leaf) {
        foreach ($line in [IO.File]::ReadLines($Path)) {
            if ($line -match '^\s*-\s*\[\s\]') {
                $open++
            }
        }
    }
    return $open
}

function Get-NSOpenDrafts {
    param([Parameter(Mandatory = $true)][string]$Path)
    $open = 0
    $seenRule = $false
    if (Test-Path -LiteralPath $Path -PathType Leaf) {
        foreach ($line in [IO.File]::ReadLines($Path)) {
            if (-not $seenRule) {
                if ($line -match '^---\s*$') {
                    $seenRule = $true
                }
                continue
            }
            if ($line -match '^\s*-\s*\[\s\]') {
                $open++
            }
        }
    }
    return $open
}

# Get-NSCodexTail <rollout> - the last megabyte of a rollout as text; one event can be large, and a
# rollout can run to hundreds of megabytes. Empty when the file cannot be read.
function Get-NSCodexTail {
    param([AllowEmptyString()][string]$Rollout)
    if ([string]::IsNullOrEmpty($Rollout) -or -not (Test-Path -LiteralPath $Rollout -PathType Leaf) -or (Test-NSReparsePoint $Rollout)) { return '' }
    try {
        $stream = [IO.File]::Open($Rollout, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
        try {
            $take = [long][Math]::Min($stream.Length, 1048576)
            $null = $stream.Seek(-$take, [IO.SeekOrigin]::End)
            $buffer = New-Object byte[] $take
            $read = $stream.Read($buffer, 0, [int]$take)
            $text = (New-Object Text.UTF8Encoding($false)).GetString($buffer, 0, $read)
        }
        finally { $stream.Dispose() }
    }
    catch { return '' }
    return $text
}

# Get-NSCodexTurnLine <rollout> - the rollout's last turn boundary (task_started or task_complete).
function Get-NSCodexTurnLine {
    param([AllowEmptyString()][string]$Rollout)
    $last = ''
    foreach ($line in ((Get-NSCodexTail $Rollout) -split "`n")) {
        if ($line -cmatch '"payload":\{"type":"task_(started|complete)"') { $last = $line }
    }
    return $last
}

# Get-NSCodexTurnError <rollout> - how the thread's last turn ended, when it ended on an error.
# Codex records a failed model request on the turn's closing event: task_complete carries an error
# object with a codex_error_info kind (usage_limit_exceeded, other, ...) and the session stays open
# and quiet. Returns that kind, 'error' when the object names none, and '' otherwise.
# Mirrors ns_codex_turn_error.
function Get-NSCodexTurnError {
    param([AllowEmptyString()][string]$Rollout)
    $last = Get-NSCodexTurnLine $Rollout
    if (-not $last.Contains('"payload":{"type":"task_complete"')) { return '' }
    if ($last -notmatch '[^\\]"error":\{') { return '' }
    $kind = [regex]::Matches($last, '"codex_error_info":"([a-z_]+)"')
    if ($kind.Count -gt 0) { return $kind[$kind.Count - 1].Groups[1].Value }
    return 'error'
}

# Get-NSCodexTurnErrorAt <rollout> - the epoch that errored turn completed, or 0.
function Get-NSCodexTurnErrorAt {
    param([AllowEmptyString()][string]$Rollout)
    if ([string]::IsNullOrEmpty((Get-NSCodexTurnError $Rollout))) { return [long]0 }
    $at = [regex]::Match((Get-NSCodexTurnLine $Rollout), '"completed_at":([0-9]+)')
    if ($at.Success) { return [long]$at.Groups[1].Value }
    return [long]0
}

function Get-NSCodexMonthNumber {
    param([string]$Name)
    switch ($Name.ToLowerInvariant()) {
        'jan' { return 1 }
        'january' { return 1 }
        'feb' { return 2 }
        'february' { return 2 }
        'mar' { return 3 }
        'march' { return 3 }
        'apr' { return 4 }
        'april' { return 4 }
        'may' { return 5 }
        'jun' { return 6 }
        'june' { return 6 }
        'jul' { return 7 }
        'july' { return 7 }
        'aug' { return 8 }
        'august' { return 8 }
        'sep' { return 9 }
        'september' { return 9 }
        'oct' { return 10 }
        'october' { return 10 }
        'nov' { return 11 }
        'november' { return 11 }
        'dec' { return 12 }
        'december' { return 12 }
        default { return 0 }
    }
}

# 1-12 with am/pm, as 0-23. -1 when it is not a clock hour.
function ConvertTo-NSCodexHour24 {
    param($HourText, [string]$AmPm)
    $hour = 0
    if (-not [int]::TryParse([string]$HourText, [ref]$hour) -or $hour -lt 1 -or $hour -gt 12) { return -1 }
    switch ($AmPm.ToLowerInvariant()) {
        'am' { if ($hour -eq 12) { return 0 }; return $hour }
        'pm' { if ($hour -eq 12) { return 12 }; return ($hour + 12) }
        default { return -1 }
    }
}

# That local minute as a unix epoch, or 0 when it is not a real minute. A date the
# clock would roll over, and a gap where local time skips, are 0.
function ConvertTo-NSCodexLocalEpoch {
    param([int]$Year, [int]$Month, [int]$Day, [int]$Hour, [int]$Minute)
    if ($Year -lt 1970 -or $Month -lt 1 -or $Month -gt 12 -or $Day -lt 1 -or $Day -gt 31 -or $Hour -lt 0 -or $Hour -gt 23 -or $Minute -lt 0 -or $Minute -gt 59) {
        return [long]0
    }
    try {
        $local = New-Object DateTime $Year, $Month, $Day, $Hour, $Minute, 0, ([DateTimeKind]::Unspecified)
        $epoch = ([DateTimeOffset]::new($local)).ToUnixTimeSeconds()
        if ($epoch -le 0) { return [long]0 }
        $back = [DateTimeOffset]::FromUnixTimeSeconds($epoch).ToLocalTime()
        if ($back.Year -ne $Year -or $back.Month -ne $Month -or $back.Day -ne $Day -or $back.Hour -ne $Hour -or $back.Minute -ne $Minute -or $back.Second -ne 0) {
            return [long]0
        }
        return [long]$epoch
    }
    catch { return [long]0 }
}

# The next calendar day at that clock, strictly after the failure. 0 when the failure
# has no epoch or the minute does not exist.
function Get-NSCodexNextClockEpoch {
    param($HourText, $MinuteText, [string]$AmPm, [long]$FailedAt)
    if ($FailedAt -le 0) { return [long]0 }
    $hour = ConvertTo-NSCodexHour24 $HourText $AmPm
    $minute = 0
    if ($hour -lt 0 -or -not [int]::TryParse([string]$MinuteText, [ref]$minute)) { return [long]0 }
    $failedLocal = [DateTimeOffset]::FromUnixTimeSeconds($FailedAt).ToLocalTime()
    $epoch = ConvertTo-NSCodexLocalEpoch $failedLocal.Year $failedLocal.Month $failedLocal.Day $hour $minute
    if ($epoch -le $FailedAt) {
        $next = $failedLocal.Date.AddDays(1)
        $epoch = ConvertTo-NSCodexLocalEpoch $next.Year $next.Month $next.Day $hour $minute
    }
    if ($epoch -le $FailedAt) { return [long]0 }
    return [long]$epoch
}

# Get-NSCodexLimitMessageReset <message> <failed-epoch> - the reset Codex names only in the
# error text. "try again at 3:43 PM" is the next such local minute after the failure.
# "try again at Dec 4th, 2026 3:43 PM" is that moment. 0 when the text names neither.
# Mirrors ns_codex_limit_message_reset.
function Get-NSCodexLimitMessageReset {
    param([AllowEmptyString()][string]$Message, [long]$FailedAt)
    if ([string]::IsNullOrEmpty($Message)) { return [long]0 }
    $dated = [regex]::Match($Message, '(?i)try again at ([A-Za-z]+) ([0-9][0-9]?)(?:st|nd|rd|th), ([0-9][0-9][0-9][0-9]) ([0-9][0-9]?):([0-9][0-9]) ([AP]M)')
    if ($dated.Success) {
        $month = Get-NSCodexMonthNumber $dated.Groups[1].Value
        $hour = ConvertTo-NSCodexHour24 $dated.Groups[4].Value $dated.Groups[6].Value
        if ($month -eq 0 -or $hour -lt 0) { return [long]0 }
        return (ConvertTo-NSCodexLocalEpoch ([int]$dated.Groups[3].Value) $month ([int]$dated.Groups[2].Value) $hour ([int]$dated.Groups[5].Value))
    }
    $clock = [regex]::Match($Message, '(?i)try again at ([0-9][0-9]?):([0-9][0-9]) ([AP]M)')
    if (-not $clock.Success) { return [long]0 }
    return (Get-NSCodexNextClockEpoch $clock.Groups[1].Value $clock.Groups[2].Value $clock.Groups[3].Value $FailedAt)
}

# Get-NSCodexLimitReset <rollout> - when the last failed turn's usage limit clears, or 0
# when its reset is unknown. A resets_at on the error or an exhausted window wins; otherwise
# a "try again at ..." in the error message is read. Mirrors ns_codex_limit_reset.
function Get-NSCodexLimitReset {
    param([AllowEmptyString()][string]$Rollout)
    $lines = (Get-NSCodexTail $Rollout) -split "`n"
    $resets = New-NSOrdinalMap
    $started = $false
    $turn = ''
    $result = [long]0
    foreach ($line in $lines) {
        if ($line -cnotmatch '^\s*\{.*"type"\s*:\s*"(task_started|task_complete|token_count)".*\}\s*$') { continue }
        try { $event = $line | ConvertFrom-Json -ErrorAction Stop }
        catch { return [long]0 }
        if ((Get-NSJsonProperty $event 'type') -cne 'event_msg') { continue }
        $payload = Get-NSJsonProperty $event 'payload'
        $turnId = Get-NSJsonProperty $payload 'turn_id'
        if ($turnId -isnot [string]) { $turnId = '' }
        $sameTurn = $started -and ($turn -ceq '' -or $turnId -ceq '' -or $turnId -ceq $turn)
        switch -CaseSensitive (Get-NSJsonProperty $payload 'type') {
            'task_started' {
                $resets.Clear()
                $turn = $turnId
                $started = $true
                $result = [long]0
            }
            'token_count' {
                if (-not $sameTurn) { continue }
                $limits = Get-NSJsonProperty $payload 'rate_limits'
                $limitId = Get-NSJsonProperty $limits 'limit_id'
                if ($limitId -isnot [string] -or $limitId -ceq '') { $limitId = 'codex' }
                foreach ($slot in @('primary', 'secondary')) {
                    $window = Get-NSJsonProperty $limits $slot
                    $used = Get-NSJsonProperty $window 'used_percent'
                    if (((Test-NSJsonInteger $used) -or (Test-NSJsonFloat $used)) -and $used -ge 100) {
                        $resets[($slot + ':' + $limitId)] = Get-NSJsonProperty $window 'resets_at'
                    }
                }
            }
            'task_complete' {
                $result = [long]0
                $started = $false
                $errorInfo = Get-NSJsonProperty $payload 'error'
                if ((Get-NSJsonProperty $errorInfo 'codex_error_info') -cne 'usage_limit_exceeded') { continue }
                $explicit = Get-NSJsonProperty $errorInfo 'resets_at'
                if (Test-NSCodexResetEpoch $explicit) {
                    $result = [long]$explicit
                    continue
                }
                $failedAt = Get-NSJsonProperty $payload 'completed_at'
                if ($sameTurn -and (Test-NSCodexResetEpoch $failedAt)) {
                    foreach ($reset in $resets.Values) {
                        if (-not (Test-NSCodexResetEpoch $reset)) {
                            $result = [long]0
                            break
                        }
                        if ($reset -ge $failedAt) { $result = [Math]::Max($result, [long]$reset) }
                    }
                }
                if ($result -eq 0) {
                    $message = Get-NSJsonProperty $errorInfo 'message'
                    $failedEpoch = if (Test-NSCodexResetEpoch $failedAt) { [long]$failedAt } else { [long]0 }
                    if ($message -is [string] -and -not [string]::IsNullOrEmpty($message)) {
                        $fromMessage = Get-NSCodexLimitMessageReset $message $failedEpoch
                        if ($fromMessage -gt 0) { $result = $fromMessage }
                    }
                }
            }
        }
    }
    return $result
}

function Test-NSCodexResetEpoch {
    param($Value)
    return (Test-NSJsonInteger $Value) -and $Value -gt 0 -and $Value -le [DateTimeOffset]::MaxValue.ToUnixTimeSeconds()
}

function Get-NSCodexIdentityKind {
    param([AllowEmptyString()][string]$SessionId)
    if ([string]::IsNullOrEmpty($SessionId)) {
        return 'missing'
    }
    if ($SessionId -match '[\s/\\$`;|&<>*]') {
        return 'malformed'
    }
    if ($SessionId -match '^(thread_|conv_|chatgpt-|rollout-|task_|scratch_)' `
        -or $SessionId -in @('local', 'unknown')) {
        return 'unsupported'
    }
    if ($SessionId -match '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$' `
        -or $SessionId -match '^[0-9a-fA-F]{32,}$') {
        return 'resumable'
    }
    return 'unsupported'
}

function New-NSPrivateFileSecurity {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $system = [Security.Principal.SecurityIdentifier]::new(
        [Security.Principal.WellKnownSidType]::LocalSystemSid,
        $null
    )
    $acl = New-Object Security.AccessControl.FileSecurity
    $acl.SetOwner($identity)
    $acl.SetAccessRuleProtection($true, $false)
    $allow = [Security.AccessControl.AccessControlType]::Allow
    $rights = [Security.AccessControl.FileSystemRights]::FullControl
    $null = $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($identity, $rights, $allow))
    $null = $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($system, $rights, $allow))
    return $acl
}

function Protect-NSPrivateFile {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not (Test-NSWindows)) {
        return
    }
    $acl = New-NSPrivateFileSecurity
    Set-Acl -LiteralPath $Path -AclObject $acl -ErrorAction Stop
}

function Write-NSAtomicLines {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Lines,
        [switch]$Private,
        [switch]$CreateOnly
    )
    $directory = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $directory -PathType Container)) {
        throw 'destination directory does not exist'
    }
    $leaf = Split-Path -Leaf $Path
    $tempLeaf = if ($leaf.StartsWith('.')) {
        '{0}.tmp.{1}.{2}' -f $leaf, $PID, [guid]::NewGuid().ToString('N')
    }
    else {
        '.{0}.tmp.{1}.{2}' -f $leaf, $PID, [guid]::NewGuid().ToString('N')
    }
    $temp = $null
    if (-not $CreateOnly) {
        $temp = Join-Path $directory $tempLeaf
    }
    $writePath = if ($CreateOnly) { $Path } else { $temp }
    if ($CreateOnly -and (Test-NSPathEntry $Path)) {
        return $false
    }
    $encoding = New-Object System.Text.UTF8Encoding $false
    $createdHere = $false
    try {
        $stream = $null
        $writer = $null
        try {
            $stream = [IO.FileStream]::new(
                $writePath,
                [IO.FileMode]::CreateNew,
                [IO.FileAccess]::Write,
                [IO.FileShare]::None
            )
            $createdHere = $true
            $writer = [IO.StreamWriter]::new($stream, $encoding)
            $writer.NewLine = "`n"
            foreach ($line in $Lines) {
                $writer.WriteLine($line)
            }
            $writer.Flush()
        }
        catch [IO.IOException] {
            if ($CreateOnly -and -not $createdHere -and (Test-NSPathEntry $Path)) {
                return $false
            }
            throw
        }
        finally {
            if ($null -ne $writer) {
                $writer.Dispose()
            }
            elseif ($null -ne $stream) {
                $stream.Dispose()
            }
        }
        if ($Private) {
            try {
                Protect-NSPrivateFile $writePath
            }
            catch {
            }
        }
        if ($CreateOnly) {
            return $true
        }
        if (Test-NSPathEntry $Path) {
            if (Test-NSReparsePoint $Path) {
                throw 'refusing to replace a reparse point'
            }
            # .NET Core File.Replace rejects a null backup path; delete the spare after the swap.
            $backup = Join-Path $directory ('{0}.bak.{1}' -f $tempLeaf, [guid]::NewGuid().ToString('N'))
            [IO.File]::Replace($temp, $Path, $backup)
            Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue
        }
        else {
            [IO.File]::Move($temp, $Path)
        }
        $temp = $null
        return $true
    }
    catch {
        if ($CreateOnly -and $createdHere -and (Test-NSPathEntry $Path)) {
            Remove-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue
        }
        throw
    }
    finally {
        if ($null -ne $temp -and (Test-Path -LiteralPath $temp -PathType Leaf)) {
            Remove-Item -LiteralPath $temp -Force -ErrorAction SilentlyContinue
        }
    }
}

function Get-NSProcessStart {
    param([Parameter(Mandatory = $true)][int]$ProcessId)
    try {
        $process = Get-Process -Id $ProcessId -ErrorAction Stop
        return $process.StartTime.ToUniversalTime().ToString('o')
    }
    catch {
        return ''
    }
}

function Test-NSRecordedProcess {
    param(
        [AllowEmptyString()][string]$ProcessId,
        [AllowEmptyString()][string]$Start = ''
    )
    if ($ProcessId -notmatch '^[1-9][0-9]*$') {
        return 'Malformed'
    }
    try {
        $process = Get-Process -Id ([int]$ProcessId) -ErrorAction Stop
    }
    catch [Microsoft.PowerShell.Commands.ProcessCommandException] {
        return 'Dead'
    }
    catch {
        return 'Unavailable'
    }
    if (-not [string]::IsNullOrEmpty($Start)) {
        try {
            $current = $process.StartTime.ToUniversalTime().ToString('o')
        }
        catch {
            return 'Unavailable'
        }
        if ($current -ne $Start) {
            return 'Dead'
        }
    }
    return 'Alive'
}

function Get-NSHostProcess {
    param(
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [int]$StartingProcessId = $PID
    )
    try {
        $records = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name -ErrorAction Stop)
    }
    catch {
        return $null
    }
    $byId = @{}
    foreach ($record in $records) {
        $byId[[int]$record.ProcessId] = $record
    }
    $current = $StartingProcessId
    for ($i = 0; $i -lt 8; $i++) {
        if ($current -le 1) {
            break
        }
        $record = $byId[$current]
        if ($null -eq $record) {
            return $null
        }
        $name = [IO.Path]::GetFileNameWithoutExtension([string]$record.Name)
        if ($name -ieq $HostName) {
            return [pscustomobject]@{
                Id = [string]$record.ProcessId
                Start = Get-NSProcessStart ([int]$record.ProcessId)
            }
        }
        $current = [int]$record.ParentProcessId
    }
    return $null
}

function Protect-NSMutexScopeReceipt {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)

    $receiptGit = Get-NSLayoutPath $NightshiftDir 'receipts-repo'
    if (-not (Test-Path -LiteralPath $receiptGit -PathType Container)) {
        return $true
    }
    $exclude = Join-Path $receiptGit 'info/exclude'
    if ((Test-NSPathEntry $exclude) -and
        ((Test-NSReparsePoint $exclude) -or -not (Test-Path -LiteralPath $exclude -PathType Leaf))) {
        return $false
    }
    try {
        $lines = [Collections.Generic.List[string]]::new()
        if (Test-Path -LiteralPath $exclude -PathType Leaf) {
            $lines.AddRange([string[]][IO.File]::ReadAllLines($exclude))
        }
        $changed = $false
        $scope = Get-NSLayoutRelativePath $NightshiftDir 'mutex-scope'
        foreach ($entry in @($scope, ($scope + '.tmp.*'))) {
            if (-not $lines.Contains($entry)) {
                $lines.Add($entry)
                $changed = $true
            }
        }
        if ($changed) {
            $null = Write-NSAtomicLines -Path $exclude -Lines $lines.ToArray()
        }
        $removed = Invoke-NSGitCommand $NightshiftDir @(
            'rm', '-r', '--cached', '--quiet', '--force', '--ignore-unmatch', '--',
            $scope, ($scope + '.tmp.*')
        )
        return $removed.ExitCode -eq 0
    }
    catch {
        return $false
    }
}

function Get-NSMutexScope {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)

    if (-not (Protect-NSMutexScopeReceipt $NightshiftDir)) {
        return ''
    }
    $path = Get-NSLayoutPath $NightshiftDir 'mutex-scope'
    if (-not (Test-NSPathEntry $path)) {
        # A run folder that has no runtime folder yet gets one here, as the POSIX lock does.
        $parent = Split-Path -Parent $path
        if (-not (Test-NSPathEntry $parent)) {
            try { $null = New-Item -ItemType Directory -Path $parent -Force } catch { return '' }
        }
        $bytes = New-Object byte[] 16
        $rng = New-Object Security.Cryptography.RNGCryptoServiceProvider
        try {
            $rng.GetBytes($bytes)
        }
        finally {
            $rng.Dispose()
        }
        $candidate = ([BitConverter]::ToString($bytes)).Replace('-', '').ToLowerInvariant()
        try {
            $null = Write-NSAtomicLines -Path $path -Lines @($candidate) -Private -CreateOnly
        }
        catch {
            return ''
        }
    }
    if ((Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) {
        return ''
    }
    try {
        try {
            Protect-NSPrivateFile $path
        }
        catch {
        }
        $lines = [IO.File]::ReadAllLines($path)
    }
    catch {
        return ''
    }
    if ($lines.Count -ne 1 -or $lines[0] -cnotmatch '^[a-f0-9]{32}$') {
        return ''
    }
    return $lines[0]
}

function New-NSMutexSecurity {
    $acl = New-Object Security.AccessControl.MutexSecurity
    $acl.SetAccessRuleProtection($true, $false)
    $allow = [Security.AccessControl.AccessControlType]::Allow
    $rights = [Security.AccessControl.MutexRights]::FullControl
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $system = [Security.Principal.SecurityIdentifier]::new(
        [Security.Principal.WellKnownSidType]::LocalSystemSid,
        $null
    )
    $null = $acl.AddAccessRule([Security.AccessControl.MutexAccessRule]::new($identity, $rights, $allow))
    $null = $acl.AddAccessRule([Security.AccessControl.MutexAccessRule]::new($system, $rights, $allow))
    return $acl
}

function Enter-NSMutex {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Name,
        [ValidateRange(0, 30000)][int]$TimeoutMilliseconds = 2000
    )
    $workspaceScope = Get-NSMutexScope $NightshiftDir
    if ([string]::IsNullOrEmpty($workspaceScope)) {
        return $null
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $scope = $workspaceScope + '|' + $Name
        $digest = $sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($scope))
        $suffix = ([BitConverter]::ToString($digest, 0, 16)).Replace('-', '')
    }
    finally {
        $sha.Dispose()
    }
    $mutexName = if (Test-NSWindows) { "Global\Nightshift-$suffix" } else { "Nightshift-$suffix" }
    $mutex = $null
    try {
        $created = $false
        if (Test-NSWindows) {
            $mutexSecurity = New-NSMutexSecurity
            if ($PSVersionTable.PSVersion.Major -lt 6) {
                $mutex = [Threading.Mutex]::new(
                    $false,
                    $mutexName,
                    [ref]$created,
                    $mutexSecurity
                )
            }
            else {
                $mutex = [Threading.MutexAcl]::Create(
                    $false,
                    $mutexName,
                    [ref]$created,
                    $mutexSecurity
                )
            }
        }
        else {
            $mutex = New-Object Threading.Mutex($false, $mutexName, [ref]$created)
        }
        try {
            $acquired = $mutex.WaitOne($TimeoutMilliseconds)
        }
        catch [Threading.AbandonedMutexException] {
            $acquired = $true
        }
        if (-not $acquired) {
            $mutex.Dispose()
            return $null
        }
        return $mutex
    }
    catch {
        if ($null -ne $mutex) {
            $mutex.Dispose()
        }
        return $null
    }
}

function Exit-NSMutex {
    param([AllowNull()][Threading.Mutex]$Mutex)
    if ($null -eq $Mutex) {
        return
    }
    try {
        $Mutex.ReleaseMutex()
    }
    finally {
        $Mutex.Dispose()
    }
}

function Test-NSSafeLine {
    param([AllowEmptyString()][string]$Value)
    return $Value.IndexOfAny([char[]]"`r`n") -lt 0
}

function Claim-NSSession {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$SessionId,
        [AllowEmptyString()][string]$Transcript = '',
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$Start = '',
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName
    )
    if ([string]::IsNullOrEmpty($SessionId)) {
        return $false
    }
    foreach ($value in @($SessionId, $Transcript, $ProcessId, $Start)) {
        if (-not (Test-NSSafeLine $value)) {
            return $false
        }
    }
    if ($ProcessId -notmatch '^[0-9]*$') {
        return $false
    }
    try {
        $path = Get-NSLayoutPath $NightshiftDir 'session'
        if (Test-NSReparsePoint $path) {
            Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        }
        return Write-NSAtomicLines -Path $path `
            -Lines @($SessionId, $Transcript, $ProcessId, $Start, $HostName) -Private -CreateOnly
    }
    catch {
        return $false
    }
}

function Read-NSSession {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'session'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) {
        return $null
    }
    try {
        $lines = [IO.File]::ReadAllLines($path)
    }
    catch {
        return $null
    }
    if ($lines.Count -lt 1 -or $lines.Count -gt 5 -or [string]::IsNullOrEmpty($lines[0])) {
        return $null
    }
    $values = @('', '', '', '', 'claude')
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $values[$i] = $lines[$i]
    }
    if ($values[2] -notmatch '^[0-9]*$' -or $values[4] -notin @('claude', 'codex', 'cursor')) {
        return $null
    }
    return [pscustomobject]@{
        SessionId = $values[0]
        Transcript = $values[1]
        ProcessId = $values[2]
        Start = $values[3]
        HostName = $values[4]
    }
}

# The host that owns the shift: the one its session record names, or, before any conversation has
# recorded itself (a background worker that has not reached its first tool call), the lease's host.
# Mirrors ns_session_host.
function Get-NSShiftHost {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $session = Read-NSSession $NightshiftDir
    if ($null -ne $session) { return [string]$session.HostName }
    $lease = Read-NSLease $NightshiftDir
    if ($null -ne $lease) { return [string]$lease.HostName }
    return 'claude'
}

# Test-NSClaudeLimitTurn <transcript> <note|ended> - true when the transcript's turn ended at a usage
# limit and nothing has continued it since. Claude Code marks the limit with its own meta note
# ("Usage limit reached; ..."), and overrides a Stop hook that kept blocking with a system line ("A
# hook blocked the turn from ending ..."). The model's replies and the Stop hook's feedback after the
# note do not count; a real prompt, or any other meta prompt (Claude Code continuing after the
# reset), clears it. 'note' reads the limit note alone; 'ended' also takes the override. Mirrors
# ns_claude_limit_turn and claude-usage-limit-turn.awk.
function Test-NSClaudeLimitTurn {
    param([AllowEmptyString()][string]$Transcript = '', [Parameter(Mandatory = $true)][ValidateSet('note', 'ended')][string]$Mode)
    if ([string]::IsNullOrEmpty($Transcript) -or -not (Test-Path -LiteralPath $Transcript -PathType Leaf) -or (Test-NSReparsePoint $Transcript)) { return $false }
    $mark = 0
    foreach ($line in @(Get-Content -LiteralPath $Transcript -Tail 400)) {
        if ($line -match '[^\\]"type"\s*:\s*"user"') {
            if ($line -match '[^\\]"isMeta"\s*:\s*true') {
                if ($line.Contains('Usage limit reached')) { $mark = 2 }
                elseif (-not $line.Contains('Stop hook feedback')) { $mark = 0 }
                continue
            }
            if ($line -match '[^\\]"tool_use_id"') { continue }
            $mark = 0
            continue
        }
        if ($line -match '[^\\]"type"\s*:\s*"system"' -and $line.Contains('A hook blocked the turn from ending') -and $mark -eq 0) { $mark = 1 }
    }
    return ($mark -eq 2 -or ($Mode -ceq 'ended' -and $mark -eq 1))
}

# Test-NSLimitTurnEnded <host> <record> - true when that host's limit reader says the turn ended
# at a usage limit and nothing has continued it. Claude reads Test-NSClaudeLimitTurn note and, when
# the note is absent, the usage-limited API-error tail. Codex reads Get-NSCodexTurnError. Any other
# host, Cursor included until its limit is seen in a record, is not a limit. Mirrors ns_limit_turn_ended.
function Test-NSLimitTurnEnded {
    param([AllowEmptyString()][string]$HostName, [AllowEmptyString()][string]$Record)
    if ([string]::IsNullOrEmpty($Record) -or -not (Test-Path -LiteralPath $Record -PathType Leaf) -or (Test-NSReparsePoint $Record)) { return $false }
    if ($HostName -ceq 'codex') { return (Get-NSCodexTurnError $Record) -ceq 'usage_limit_exceeded' }
    if ($HostName -cne 'claude') { return $false }
    if (Test-NSClaudeLimitTurn -Transcript $Record -Mode note) { return $true }
    $last = ''
    foreach ($line in @(Get-Content -LiteralPath $Record -Tail 400 -ErrorAction SilentlyContinue)) {
        if ($line -match '[^\\]"isApiErrorMessage"\s*:\s*true') { $last = $line.ToLowerInvariant() }
    }
    return $last -match 'usage[ _-]?limit'
}

# Get-NSClaudeLimitReset <transcript> - when the usage limit resets, as epoch seconds from the last
# resetsAt in the transcript's tail, or 0 when none is recorded. Mirrors ns_claude_limit_reset.
function Get-NSClaudeLimitReset {
    param([AllowEmptyString()][string]$Transcript = '')
    if ([string]::IsNullOrEmpty($Transcript) -or -not (Test-Path -LiteralPath $Transcript -PathType Leaf) -or (Test-NSReparsePoint $Transcript)) {
        return [long]0
    }
    $reset = [long]0
    foreach ($line in @(Get-Content -LiteralPath $Transcript -Tail 400 -ErrorAction SilentlyContinue)) {
        foreach ($m in [regex]::Matches([string]$line, '"resetsAt"\s*:\s*([0-9]+)')) { $reset = [long]$m.Groups[1].Value }
    }
    if ($reset -gt 99999999999) { $reset = [long][Math]::Floor($reset / 1000) }
    return $reset
}

# Get-NSHostDescriptor <plugin-root> <host> - the host's data from hosts/<host>.sh, the one file
# that writes it and the one Bash sources. Keys drop the NS_HOST_ prefix (NS_HOST itself is Name).
# The behaviours only that host has are in hosts/<host>.ps1, which the caller dot-sources into its
# own scope. Throws when the host has no descriptor, so an unknown host never runs as some other one.
# Each file is read once: the module's own descriptors at import, so a watchman whose install was
# removed under it still knows its hosts. Mirrors hosts.sh.
$script:NSHostDescriptors = @{}
function Get-NSHostDescriptor {
    param(
        [Parameter(Mandatory = $true)][string]$PluginRoot,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$HostName
    )
    $dir = Join-Path $PluginRoot 'hosts'
    $path = Join-Path $dir "$HostName.sh"
    if ($HostName -cmatch '^[a-z0-9-]+$' -and $script:NSHostDescriptors.ContainsKey($path)) {
        return $script:NSHostDescriptors[$path].Clone()
    }
    if ($HostName -notmatch '^[a-z0-9-]+$' -or -not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "nightshift: no host named '$HostName' (expected a descriptor at $path)"
    }
    $descriptor = @{}
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        $match = [regex]::Match($line, "^NS_HOST(?:_([A-Z_]+))?=(?:'([^']*)'|(\S*))\s*$")
        if (-not $match.Success) { continue }
        $key = if ($match.Groups[1].Success) { $match.Groups[1].Value } else { 'Name' }
        if ($descriptor.ContainsKey($key)) { continue }
        $descriptor[$key] = if ($match.Groups[2].Success) { $match.Groups[2].Value } else { $match.Groups[3].Value }
    }
    $script:NSHostDescriptors[$path] = $descriptor
    return $descriptor.Clone()
}

# Get-NSHostNames - every host this module ships a descriptor for, in name order.
$script:NSPluginRoot = Split-Path -Parent $PSScriptRoot
$script:NSHostNames = @(Get-ChildItem -LiteralPath (Join-Path $script:NSPluginRoot 'hosts') -Filter '*.sh' -ErrorAction SilentlyContinue |
        Sort-Object Name | ForEach-Object { $_.BaseName } | Where-Object { $_ -cmatch '^[a-z0-9-]+$' })
foreach ($name in $script:NSHostNames) { $null = Get-NSHostDescriptor $script:NSPluginRoot $name }
function Get-NSHostNames { return @($script:NSHostNames) }

# Test-NSEnvNamesHost <host> - true when a variable the host's descriptor lists in DETECT_ENV is set,
# and no host its DETECT_MASKED_BY names is set too. Mirrors ns_env_names_host.
function Test-NSEnvNamesHost {
    param([Parameter(Mandatory = $true)][string]$HostName)
    if ($HostName -cnotin $script:NSHostNames) { return $false }
    $descriptor = Get-NSHostDescriptor $script:NSPluginRoot $HostName
    foreach ($masked in (Get-NSHostList $descriptor 'DETECT_MASKED_BY')) {
        if (Test-NSEnvListsSet $masked) { return $false }
    }
    return (Test-NSEnvListsSet $HostName)
}

function Test-NSEnvListsSet {
    param([Parameter(Mandatory = $true)][string]$HostName)
    if ($HostName -cnotin $script:NSHostNames) { return $false }
    foreach ($name in (Get-NSHostList (Get-NSHostDescriptor $script:NSPluginRoot $HostName) 'DETECT_ENV')) {
        if (-not [string]::IsNullOrEmpty([Environment]::GetEnvironmentVariable($name))) { return $true }
    }
    return $false
}

# Get-NSEnvHost <plugin-root> - the host this process runs under, from the environment the hooks
# already read: NIGHTSHIFT_HOST when set, else the one host the environment names. When it names
# more than one, the copy's installing host wins, then a host whose descriptor sets DETECT_WINS.
# Never from searching. Mirrors ns_env_host.
function Get-NSEnvHost {
    param([AllowEmptyString()][string]$PluginRoot = '')
    if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_HOST)) { return $env:NIGHTSHIFT_HOST }
    $named = @($script:NSHostNames | Where-Object { Test-NSEnvNamesHost $_ })
    if ($named.Count -eq 0) { return 'unknown' }
    if ($named.Count -eq 1) { return $named[0] }
    $owner = Get-NSInstallingHost $PluginRoot
    if ($named -ccontains $owner) { return $owner }
    foreach ($name in $named) {
        if ([string](Get-NSHostDescriptor $script:NSPluginRoot $name)['DETECT_WINS'] -ceq '1') { return $name }
    }
    return $named[0]
}

# Invoke-NSHostBehaviour <host> <behaviour> [arguments] - that host's behaviour from hosts/<host>.ps1,
# run in a scope of its own so one host's functions never answer for another. $null when the host
# has no such behaviour or no host file. Mirrors ns_host_call.
function Invoke-NSHostBehaviour {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$HostName,
        [Parameter(Mandatory = $true)][string]$Behaviour,
        [object[]]$ArgumentList = @()
    )
    if ($HostName -cnotin $script:NSHostNames) { return $null }
    $path = Join-Path $script:NSPluginRoot "hosts/$HostName.ps1"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return $null }
    return (& {
            param([string]$HostFile, [string]$Name, [object[]]$Arguments)
            . $HostFile
            if (-not (Test-Path -LiteralPath "function:$Name")) { return $null }
            & $Name @Arguments
        } $path $Behaviour $ArgumentList)
}

# Get-NSHostList <descriptor> <field> - a space-separated descriptor field as an array.
function Get-NSHostList {
    param([Parameter(Mandatory = $true)][hashtable]$Descriptor, [Parameter(Mandatory = $true)][string]$Field)
    return @(([string]$Descriptor[$Field]) -split '\s+' | Where-Object { $_.Length -gt 0 })
}

# Get-NSPayloadPath <payload> <expression> - the first non-empty value among `.a.b // .c[0]`.
# The same expressions Bash hands jq.
function Get-NSPayloadPath {
    param($Payload, [AllowEmptyString()][string]$Expression)
    if ($null -eq $Payload) { return '' }
    foreach ($alternative in ($Expression -split '//')) {
        $value = $Payload
        foreach ($step in (($alternative.Trim()) -split '\.' | Where-Object { $_.Length -gt 0 })) {
            if ($null -eq $value) { break }
            $index = $null
            if ($step -match '^([^\[]+)\[(\d+)\]$') { $step = $Matches[1]; $index = [int]$Matches[2] }
            $property = if ($value -is [psobject]) { $value.PSObject.Properties[$step] } else { $null }
            $value = if ($null -eq $property) { $null } else { $property.Value }
            if ($null -ne $index) { $value = if ($value -is [array] -and $value.Count -gt $index) { $value[$index] } else { $null } }
        }
        if ($null -ne $value -and ([string]$value).Length -gt 0) { return [string]$value }
    }
    return ''
}

# Get-NSHostProjectDir <descriptor> <payload> - where the shift lives: the host's own project
# variable, then the payload cwd, then the working directory. Mirrors ns_hook_project_dir.
function Get-NSHostProjectDir {
    param([Parameter(Mandatory = $true)][hashtable]$Descriptor, $Payload)
    foreach ($name in (Get-NSHostList $Descriptor 'PROJECT_ENV')) {
        $value = [Environment]::GetEnvironmentVariable($name)
        if (-not [string]::IsNullOrEmpty($value)) { return $value }
    }
    $cwd = Get-NSPayloadPath $Payload $Descriptor['IN_CWD']
    if ($cwd.Length -gt 0) { return $cwd }
    return [Environment]::CurrentDirectory
}

# Format-NSHostReply <template> <text> [event] - the template with @R@ as the text in a JSON string
# and @EVENT@ as the event name. Mirrors _ns_hook_fill.
function Format-NSHostReply {
    param([AllowEmptyString()][string]$Template, [AllowEmptyString()][string]$Text, [string]$EventName = '')
    $literal = ConvertTo-Json -Compress $Text
    return $Template.Replace('@EVENT@', $EventName).Replace('@R@', $literal)
}

# Write-NSHostReply <descriptor> <Deny|Block|PromptBlock> <text> - a refused tool, a held stop, or a
# prompt turned back, in the host's own shape. Nothing where the host has no such reply.
function Write-NSHostReply {
    param(
        [Parameter(Mandatory = $true)][hashtable]$Descriptor,
        [Parameter(Mandatory = $true)][ValidateSet('Deny', 'Block', 'PromptBlock')][string]$Kind,
        [AllowEmptyString()][string]$Text
    )
    $field = @{ Deny = 'DENY'; Block = 'BLOCK'; PromptBlock = 'PROMPT_BLOCK' }[$Kind]
    $template = [string]$Descriptor[$field]
    if ($template.Length -eq 0) { return }
    Write-Output (Format-NSHostReply $template $Text)
}

# Write-NSHostRelease <descriptor> - a permitted stop, in the host's own words.
function Write-NSHostRelease {
    param([Parameter(Mandatory = $true)][hashtable]$Descriptor)
    $release = [string]$Descriptor['RELEASE']
    if ($release.Length -gt 0) { Write-Output $release }
}

# Write-NSHostContext <descriptor> <event> <text> - context for the model on the events where this
# host carries it. Mirrors ns_hook_emit_context.
function Write-NSHostContext {
    param([Parameter(Mandatory = $true)][hashtable]$Descriptor, [string]$EventName, [AllowEmptyString()][string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return }
    if ($EventName -notin (Get-NSHostList $Descriptor 'CONTEXT_EVENTS')) { return }
    Write-Output (Format-NSHostReply ([string]$Descriptor['CONTEXT']) $Text $EventName)
}

# Get-NSInstallingHost <plugin-root> - the host that installed this copy, or any. A copy whose
# resolved root sits under a host's plugin directory in the user profile (its descriptor's
# NS_HOST_PLUGIN_DIR) was installed by that host. Mirrors ns_installing_host.
function Get-NSInstallingHost {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$PluginRoot)
    if ([string]::IsNullOrWhiteSpace($PluginRoot)) { return 'any' }
    $root = $PluginRoot
    if (Test-Path -LiteralPath $PluginRoot) {
        # Resolve-Path fails for a path that still names the root; keep the path as given.
        try { $root = (Resolve-Path -LiteralPath $PluginRoot -ErrorAction Stop).ProviderPath } catch { $root = $PluginRoot }
    }
    $root = $root.TrimEnd('\', '/')
    $home = $env:USERPROFILE
    if ([string]::IsNullOrEmpty($home)) { $home = $env:HOME }
    if ([string]::IsNullOrEmpty($home)) { return 'any' }
    if (Test-Path -LiteralPath $home) {
        # Resolve-Path fails for a home path that still names the directory; keep it as given.
        try { $home = (Resolve-Path -LiteralPath $home -ErrorAction Stop).ProviderPath } catch { $home = $home }
    }
    $home = $home.TrimEnd('\', '/')
    foreach ($name in (Get-NSHostNames)) {
        $directory = [string](Get-NSHostDescriptor $script:NSPluginRoot $name)['PLUGIN_DIR']
        if ($directory.Length -eq 0) { continue }
        $base = (Join-Path $home $directory).TrimEnd('\', '/')
        if ($root.Equals($base, [StringComparison]::OrdinalIgnoreCase)) { return $name }
        if ($root.StartsWith($base + '\', [StringComparison]::OrdinalIgnoreCase)) { return $name }
        if ($root.StartsWith($base + '/', [StringComparison]::OrdinalIgnoreCase)) { return $name }
    }
    return 'any'
}

# Test-NSCopyServesHost <plugin-root> <host> - true when this copy may answer <host>.
# Mirrors ns_copy_serves_host.
function Test-NSCopyServesHost {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$PluginRoot,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$HostName
    )
    $owner = Get-NSInstallingHost $PluginRoot
    return ($owner -ceq 'any' -or $owner -ceq $HostName)
}

# Write-NSOwnershipRefusal <plugin-root> <host> - the refusal a state-changing verb prints.
# Mirrors ns_ownership_refuse. The caller exits.
function Write-NSOwnershipRefusal {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$PluginRoot,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$SessionHost
    )
    $owner = Get-NSInstallingHost $PluginRoot
    $root = $PluginRoot
    if (Test-Path -LiteralPath $PluginRoot) {
        # Resolve-Path fails for a path that still names the root; keep the path as given.
        try { $root = (Resolve-Path -LiteralPath $PluginRoot -ErrorAction Stop).ProviderPath } catch { $root = $PluginRoot }
    }
    [Console]::Out.WriteLine("refuse ownership this copy was installed for $owner ($root); this session is $SessionHost")
    if ($SessionHost -ceq 'unknown') {
        [Console]::Out.WriteLine('repair Run this from a checkout, or from the copy installed for the host this session is. Set NIGHTSHIFT_HOST to match the installed copy if the host is not detected.')
    }
    else {
        $directory = ''
        try { $directory = [string](Get-NSHostDescriptor (Split-Path -Parent $PSScriptRoot) $SessionHost)['PLUGIN_DIR'] } catch { $directory = '' }
        [Console]::Out.WriteLine("repair Use the copy installed for $SessionHost, under the user profile's $directory directory.")
    }
}

# Get-NSPluginVersion <plugin-root> [host] - the version a plugin copy's own manifest declares, or
# 'unknown'. The named host's manifest is read first, then every other host's, in name order.
# Mirrors ns_plugin_version.
function Get-NSPluginVersion {
    param([Parameter(Mandatory = $true)][string]$PluginRoot, [AllowEmptyString()][string]$HostName = '')
    $hosts = Get-NSHostNames
    if ($HostName.Length -gt 0) { $hosts = @($HostName) + @($hosts | Where-Object { $_ -cne $HostName }) }
    foreach ($name in $hosts) {
        $manifest = [string](Get-NSHostDescriptor $script:NSPluginRoot $name)['MANIFEST_DIR']
        if ($manifest.Length -eq 0) { continue }
        $path = Join-Path (Join-Path $PluginRoot $manifest) 'plugin.json'
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { continue }
        foreach ($line in [IO.File]::ReadAllLines($path)) {
            if ($line -cmatch '^\s*"version"\s*:\s*"([^"]*)"') { return $Matches[1] }
        }
    }
    return 'unknown'
}

# Add-NSHookCopyNote <ns-dir> <host> <session> <plugin-root> - record that this copy of the plugin
# answered a hook in this session, at most once a minute per copy. Mirrors ns_hook_copy_note.
function Add-NSHookCopyNote {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$HostName,
          [AllowEmptyString()][string]$SessionId, [Parameter(Mandatory = $true)][string]$PluginRoot)
    if ([string]::IsNullOrEmpty($SessionId)) { return }
    $path = Get-NSLayoutPath $NightshiftDir 'hook-copies'
    if (Test-NSReparsePoint $path) { return }
    try { $root = Resolve-NSCanonicalPath $PluginRoot } catch { return }
    $now = Get-NSUnixTime
    $lines = @()
    if (Test-Path -LiteralPath $path -PathType Leaf) { $lines = @([IO.File]::ReadAllLines($path)) }
    $last = 0
    foreach ($line in $lines) {
        $f = $line.Split("`t")
        if ($f.Count -ge 4 -and $f[1] -ceq $HostName -and $f[2] -ceq $SessionId -and $f[3] -ceq $root) { $last = [long]$f[0] }
    }
    if ($now - $last -lt 60) { return }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $path) -Force
    $record = @([string]$now, $HostName, $SessionId, $root, (Get-NSPluginVersion $root $HostName)) -join "`t"
    [IO.File]::AppendAllText($path, $record + "`n", (New-Object Text.UTF8Encoding($false)))
    if ($lines.Count -gt 500) {
        $kept = @([IO.File]::ReadAllLines($path) | Where-Object { $_.Split("`t")[0] -as [long] -ge ($now - 86400) })
        $null = Write-NSAtomicLines -Path $path -Lines $kept
    }
}

# Get-NSHookCopies <ns-dir> <host> <window-seconds> - the plugin copies that answered this host's
# hooks in its most recent session within the window, as 'root<TAB>version'. Mirrors ns_hook_copies.
function Get-NSHookCopies {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$HostName,
          [Parameter(Mandatory = $true)][long]$WindowSeconds)
    $path = Get-NSLayoutPath $NightshiftDir 'hook-copies'
    if ((Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) { return @() }
    $cut = (Get-NSUnixTime) - $WindowSeconds
    $rows = @(foreach ($line in [IO.File]::ReadAllLines($path)) {
            $f = $line.Split("`t")
            if ($f.Count -ge 5 -and $f[1] -ceq $HostName -and ($f[0] -as [long]) -ge $cut) { , $f }
        })
    if ($rows.Count -eq 0) { return @() }
    $latest = $rows | Sort-Object { [long]$_[0] } | Select-Object -Last 1
    $session = $latest[2]
    $seen = @{}
    $copies = foreach ($f in $rows) {
        if ($f[2] -ceq $session -and -not $seen.ContainsKey($f[3])) { $seen[$f[3]] = $true; $f[3] + "`t" + $f[4] }
    }
    $sorted = Sort-NSOrdinal @($copies)
    return $sorted
}

function Write-NSSession {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$SessionId,
        [AllowEmptyString()][string]$Transcript = '',
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$Start = '',
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName
    )
    foreach ($value in @($SessionId, $Transcript, $ProcessId, $Start)) {
        if (-not (Test-NSSafeLine $value)) {
            return $false
        }
    }
    if ([string]::IsNullOrEmpty($SessionId) -or $ProcessId -notmatch '^[0-9]*$') {
        return $false
    }
    try {
        $path = Get-NSLayoutPath $NightshiftDir 'session'
        if (Test-NSReparsePoint $path) {
            Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        }
        return Write-NSAtomicLines -Path $path `
            -Lines @($SessionId, $Transcript, $ProcessId, $Start, $HostName) -Private
    }
    catch {
        return $false
    }
}

function Read-NSLease {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $path = Get-NSLayoutPath $NightshiftDir 'lease'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) {
        return $null
    }
    try {
        $lines = [IO.File]::ReadAllLines($path)
    }
    catch {
        return $null
    }
    if ($lines.Count -ne 6) {
        return $null
    }
    foreach ($line in $lines) {
        if (-not (Test-NSSafeLine $line)) {
            return $null
        }
    }
    if ($lines[1] -notin @('claude', 'codex', 'cursor') -or $lines[2] -cnotmatch '^[1-9][0-9]*$' `
        -or $lines[3] -cnotmatch '^[A-Za-z0-9._-]*$' -or $lines[4] -cnotmatch '^[0-9]*$') {
        return $null
    }
    if ([string]::IsNullOrEmpty($lines[4]) -and -not [string]::IsNullOrEmpty($lines[5])) {
        return $null
    }
    if ([string]::IsNullOrEmpty($lines[0]) -and [string]::IsNullOrEmpty($lines[3])) {
        return $null
    }
    return [pscustomobject]@{
        SessionId = $lines[0]
        HostName = $lines[1]
        Generation = [int]$lines[2]
        Nonce = $lines[3]
        ProcessId = $lines[4]
        Start = $lines[5]
    }
}

function Write-NSLease {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$SessionId,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [Parameter(Mandatory = $true)][int]$Generation,
        [AllowEmptyString()][string]$Nonce,
        [AllowEmptyString()][string]$ProcessId,
        [AllowEmptyString()][string]$Start
    )
    if ($Generation -lt 1 -or $Nonce -cnotmatch '^[A-Za-z0-9._-]*$' -or $ProcessId -cnotmatch '^[0-9]*$') {
        return $false
    }
    foreach ($value in @($SessionId, $Start)) {
        if (-not (Test-NSSafeLine $value)) {
            return $false
        }
    }
    if ([string]::IsNullOrEmpty($SessionId) -and [string]::IsNullOrEmpty($Nonce)) {
        return $false
    }
    if ([string]::IsNullOrEmpty($ProcessId) -and -not [string]::IsNullOrEmpty($Start)) {
        return $false
    }
    try {
        return Write-NSAtomicLines -Path (Get-NSLayoutPath $NightshiftDir 'lease') `
            -Lines @($SessionId, $HostName, [string]$Generation, $Nonce, $ProcessId, $Start) -Private
    }
    catch {
        return $false
    }
}

function Claim-NSInitialLease {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$SessionId,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$Start = ''
    )
    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return $false
    }
    try {
        $path = Get-NSLayoutPath $NightshiftDir 'lease'
        if (Test-NSPathEntry $path) {
            return $null -ne (Read-NSLease $NightshiftDir)
        }
        return Write-NSLease $NightshiftDir $SessionId $HostName 1 '' $ProcessId $Start
    }
    finally {
        Exit-NSMutex $mutex
    }
}

function New-NSLeaseNonce {
    param(
        [Parameter(Mandatory = $true)][string]$HostName,
        [Parameter(Mandatory = $true)][int]$Generation
    )
    $bytes = New-Object byte[] 18
    $rng = New-Object Security.Cryptography.RNGCryptoServiceProvider
    try {
        $rng.GetBytes($bytes)
    }
    finally {
        $rng.Dispose()
    }
    $random = [Convert]::ToBase64String($bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
    return "$HostName.$Generation.$PID.$random"
}

function Takeover-NSLease {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$SessionId = '',
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName
    )
    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return $null
    }
    try {
        $generation = 0
        $path = Get-NSLayoutPath $NightshiftDir 'lease'
        if (Test-NSPathEntry $path) {
            $lease = Read-NSLease $NightshiftDir
            if ($null -eq $lease) {
                return $null
            }
            if (-not [string]::IsNullOrEmpty($lease.SessionId)) {
                $SessionId = $lease.SessionId
            }
            $generation = $lease.Generation
        }
        $generation++
        $nonce = New-NSLeaseNonce $HostName $generation
        if (-not (Write-NSLease $NightshiftDir $SessionId $HostName $generation $nonce '' '')) {
            return $null
        }
        return [pscustomobject]@{ Generation = $generation; Nonce = $nonce }
    }
    finally {
        Exit-NSMutex $mutex
    }
}

function Test-NSLeaseNonce {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$Nonce,
        [AllowEmptyString()][string]$Generation
    )
    if ([string]::IsNullOrEmpty($Nonce) -or $Generation -notmatch '^[1-9][0-9]*$') {
        return $false
    }
    $lease = Read-NSLease $NightshiftDir
    return $null -ne $lease -and $lease.HostName -eq $HostName `
        -and $lease.Generation -eq [int]$Generation -and $lease.Nonce -eq $Nonce
}

function Bind-NSLeaseSession {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$SessionId,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [Parameter(Mandatory = $true)][string]$Nonce,
        [Parameter(Mandatory = $true)][string]$Generation
    )
    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return $false
    }
    try {
        if (-not (Test-NSLeaseNonce $NightshiftDir $HostName $Nonce $Generation)) {
            return $false
        }
        $lease = Read-NSLease $NightshiftDir
        $scope = $lease.SessionId
        if ([string]::IsNullOrEmpty($scope)) {
            $scope = $SessionId
        }
        return Write-NSLease $NightshiftDir $scope $HostName $lease.Generation $lease.Nonce $lease.ProcessId $lease.Start
    }
    finally {
        Exit-NSMutex $mutex
    }
}

function Attach-NSLeaseProcess {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [Parameter(Mandatory = $true)][string]$Nonce,
        [Parameter(Mandatory = $true)][string]$Generation,
        [Parameter(Mandatory = $true)][string]$ProcessId,
        [AllowEmptyString()][string]$Start = ''
    )
    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return $false
    }
    try {
        if (-not (Test-NSLeaseNonce $NightshiftDir $HostName $Nonce $Generation)) {
            return $false
        }
        $lease = Read-NSLease $NightshiftDir
        return Write-NSLease $NightshiftDir $lease.SessionId $HostName $lease.Generation $lease.Nonce $ProcessId $Start
    }
    finally {
        Exit-NSMutex $mutex
    }
}

# Invoke-NSLeaseHandBack <ns> <host> <nonce> <generation> - return a finished revival's lease to the
# recorded conversation: the next generation, no nonce and no pid, so that conversation's next
# process claims it. Only while the lease still carries that revival's nonce and generation.
# Mirrors ns_lease_hand_back.
function Invoke-NSLeaseHandBack {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [Parameter(Mandatory = $true)][string]$Nonce,
        [Parameter(Mandatory = $true)][string]$Generation
    )
    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return $false
    }
    try {
        if (-not (Test-NSLeaseNonce $NightshiftDir $HostName $Nonce $Generation)) {
            return $false
        }
        $lease = Read-NSLease $NightshiftDir
        $session = Read-NSSession $NightshiftDir
        $sessionId = if ($null -ne $session) { $session.SessionId } else { $lease.SessionId }
        return Write-NSLease $NightshiftDir $sessionId $HostName ($lease.Generation + 1) '' '' ''
    }
    finally {
        Exit-NSMutex $mutex
    }
}

function Restore-NSLeaseInteractive {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return $false
    }
    try {
        $lease = Read-NSLease $NightshiftDir
        if ($null -eq $lease) {
            return $false
        }
        if ([string]::IsNullOrEmpty($lease.Nonce)) {
            return $true
        }
        if (-not [string]::IsNullOrEmpty($lease.ProcessId)) {
            if ((Test-NSRecordedProcess $lease.ProcessId $lease.Start) -ne 'Dead') {
                return $false
            }
        }
        if ([string]::IsNullOrEmpty($lease.SessionId)) {
            $path = Get-NSLayoutPath $NightshiftDir 'lease'
            Remove-NSFile $path
            return -not (Test-NSPathEntry $path)
        }
        # Empty pid: the recorded session id may reclaim. Copying a still-live
        # recorded pid would fence that conversation's next tool process.
        return Write-NSLease $NightshiftDir $lease.SessionId $lease.HostName ($lease.Generation + 1) '' '' ''
    }
    finally {
        Exit-NSMutex $mutex
    }
}

function Test-NSLeaseAllows {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$SessionId,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$Start = '',
        [AllowEmptyString()][string]$Nonce = '',
        [AllowEmptyString()][string]$Generation = ''
    )
    $lease = Read-NSLease $NightshiftDir
    if ($null -eq $lease) {
        return 'Invalid'
    }
    if ($lease.HostName -ne $HostName) {
        return 'Deny'
    }
    if (-not [string]::IsNullOrEmpty($lease.Nonce)) {
        if ($lease.Nonce -eq $Nonce -and [string]$lease.Generation -eq $Generation) {
            return 'Allow'
        }
        return 'Deny'
    }
    if ($lease.SessionId -ne $SessionId -or -not [string]::IsNullOrEmpty($Nonce) `
        -or -not [string]::IsNullOrEmpty($Generation)) {
        return 'Deny'
    }
    if ([string]::IsNullOrEmpty($lease.ProcessId)) {
        return 'Allow'
    }
    if ($lease.ProcessId -eq $ProcessId -and (Test-NSRecordedProcess $lease.ProcessId $lease.Start) -eq 'Alive') {
        return 'Allow'
    }
    if ([string]::IsNullOrEmpty($ProcessId) -or (Test-NSRecordedProcess $lease.ProcessId $lease.Start) -ne 'Dead') {
        return 'Deny'
    }

    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return 'Deny'
    }
    try {
        $current = Read-NSLease $NightshiftDir
        if ($null -eq $current -or $current.SessionId -ne $SessionId -or $current.HostName -ne $HostName `
            -or $current.Generation -ne $lease.Generation -or -not [string]::IsNullOrEmpty($current.Nonce) `
            -or (Test-NSRecordedProcess $current.ProcessId $current.Start) -ne 'Dead') {
            return 'Deny'
        }
        if (Write-NSLease $NightshiftDir $SessionId $HostName ($current.Generation + 1) '' $ProcessId $Start) {
            return 'Allow'
        }
        return 'Deny'
    }
    finally {
        Exit-NSMutex $mutex
    }
}

# The recorded conversation reclaims a lease a dead revival attempt left behind. The
# generation and nonce it presented must still be the ones on disk and the recorded pid
# must still read dead, re-checked under the lock, or a second caller could steal a lease
# that changed underneath it. A lease that names the caller's own process is reclaimed too:
# that process is the recorded conversation itself. Returns the new generation, or $null
# when the reclaim lost a race.
function Reclaim-NSLeaseRecorded {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [Parameter(Mandatory = $true)][string]$SessionId,
        [Parameter(Mandatory = $true)][int]$OldGeneration,
        [Parameter(Mandatory = $true)][string]$OldNonce,
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$Start = ''
    )
    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return $null
    }
    try {
        $lease = Read-NSLease $NightshiftDir
        if ($null -eq $lease -or $lease.HostName -ne $HostName -or $lease.Generation -ne $OldGeneration `
            -or $lease.Nonce -ne $OldNonce -or [string]::IsNullOrEmpty($lease.Nonce) `
            -or [string]::IsNullOrEmpty($lease.ProcessId)) {
            return $null
        }
        $ownProcess = -not [string]::IsNullOrEmpty($ProcessId) -and $lease.ProcessId -eq $ProcessId -and $lease.Start -eq $Start
        if (-not $ownProcess -and (Test-NSRecordedProcess $lease.ProcessId $lease.Start) -ne 'Dead') {
            return $null
        }
        $newGeneration = $lease.Generation + 1
        if (-not (Write-NSLease $NightshiftDir $SessionId $HostName $newGeneration '' $ProcessId $Start)) {
            return $null
        }
        return $newGeneration
    }
    finally {
        Exit-NSMutex $mutex
    }
}

function Release-NSLease {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return $false
    }
    try {
        $path = Get-NSLayoutPath $NightshiftDir 'lease'
        Remove-NSFile $path
        return -not (Test-NSPathEntry $path)
    }
    catch {
        return $false
    }
    finally {
        Exit-NSMutex $mutex
    }
}

function Reset-NSStaleLease {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $mutex = Enter-NSMutex $NightshiftDir '.lease-lock.d'
    if ($null -eq $mutex) {
        return $false
    }
    try {
        Remove-NSFile (Get-NSLayoutPath $NightshiftDir 'lease')
        Get-ChildItem -LiteralPath $NightshiftDir -Filter '.shift-lease.tmp.*' -Force -ErrorAction SilentlyContinue |
            Remove-Item -Force -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath (Get-NSLayoutPath $NightshiftDir 'lease-lock') -Recurse -Force -ErrorAction SilentlyContinue
        return $true
    }
    finally {
        Exit-NSMutex $mutex
    }
}

# $true when this recorded pid is not another live worker: nobody was recorded, it is the caller,
# or the process is provably dead. A live other pid, or one the host cannot classify, is $false.
function Test-NSLeasePidClear {
    param(
        [AllowEmptyString()][string]$RecordedPid,
        [AllowEmptyString()][string]$RecordedStart,
        [AllowEmptyString()][string]$CallerPid
    )
    $RecordedPid = $RecordedPid.Trim()
    if ([string]::IsNullOrEmpty($RecordedPid)) { return $true }
    if (-not [string]::IsNullOrEmpty($CallerPid) -and $RecordedPid -eq $CallerPid.Trim()) { return $true }
    return ((Test-NSRecordedProcess $RecordedPid $RecordedStart) -eq 'Dead')
}

# Rebuild a lease the shift can no longer use. Proves, from the pids recorded in the lease,
# the session and the watchman, that no other worker is alive. A live pid that is not this
# caller, a pid the host cannot classify, or a record that cannot be read leaves the lease
# untouched. Otherwise the existing stale reset and the initial claim write a new lease, and
# one shift-log line records it. Mirrors ns_lease_recover.
function Recover-NSLease {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$SessionId,
        [Parameter(Mandatory = $true)][ValidateScript({ $_ -cin (Get-NSHostNames) })][string]$HostName,
        [AllowEmptyString()][string]$ProcessId = '',
        [AllowEmptyString()][string]$Start = ''
    )
    if ([string]::IsNullOrEmpty($SessionId)) { return $false }

    $leasePath = Get-NSLayoutPath $NightshiftDir 'lease'
    if (Test-NSPathEntry $leasePath) {
        if (-not (Test-NSReparsePoint $leasePath)) {
            try { $null = [IO.File]::ReadAllBytes($leasePath) }
            catch { return $false }
            $lease = Read-NSLease $NightshiftDir
            if ($null -ne $lease -and -not (Test-NSLeasePidClear $lease.ProcessId $lease.Start $ProcessId)) {
                return $false
            }
        }
    }

    $sessionPath = Get-NSLayoutPath $NightshiftDir 'session'
    if (Test-NSPathEntry $sessionPath) {
        if (Test-NSReparsePoint $sessionPath) { return $false }
        $sessionLines = @()
        try { $sessionLines = @([IO.File]::ReadAllLines($sessionPath)) }
        catch { return $false }
        $sessionPid = if ($sessionLines.Count -ge 3) { [string]$sessionLines[2] } else { '' }
        $sessionStart = if ($sessionLines.Count -ge 4) { [string]$sessionLines[3] } else { '' }
        if (-not (Test-NSLeasePidClear $sessionPid $sessionStart $ProcessId)) { return $false }
    }

    $watchmanPath = Get-NSLayoutPath $NightshiftDir 'watchman'
    if (Test-NSPathEntry $watchmanPath) {
        if (Test-NSReparsePoint $watchmanPath) { return $false }
        $watch = $null
        try { $watch = Read-NSWatchmanPidFile $watchmanPath }
        catch { return $false }
        if (-not (Test-NSLeasePidClear $watch.Pid $watch.Start $ProcessId)) { return $false }
    }

    # A readable lease can still be marked read-only. Clearing that mark is what lets the stale
    # reset unlink it on Windows; an unreadable file never reaches here.
    if ((Test-NSPathEntry $leasePath) -and -not (Test-NSReparsePoint $leasePath)) {
        try {
            $item = Get-Item -LiteralPath $leasePath -Force -ErrorAction Stop
            if ($item.IsReadOnly) { $item.IsReadOnly = $false }
        }
        catch { }
    }
    if (-not (Reset-NSStaleLease $NightshiftDir)) { return $false }
    if (-not (Claim-NSInitialLease $NightshiftDir $SessionId $HostName $ProcessId $Start)) { return $false }
    Write-NSControlLog -NightshiftDir $NightshiftDir -Line 'lease rebuilt; no other worker was alive'
    return $true
}

function Remove-NSPath {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (Test-NSReparsePoint $Path) {
        Remove-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue
        return
    }
    if (Test-Path -LiteralPath $Path -PathType Container) {
        Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction SilentlyContinue
        return
    }
    Remove-NSFile $Path
}

function Resolve-NSControlWorkspace {
    param([Parameter(Mandatory = $true)][string]$Project)
    $hostPath = Resolve-NSCanonicalPath $Project
    $workspace = Resolve-NSWorkspaceRoot $hostPath
    $ns = Join-Path $workspace '.nightshift'
    return [pscustomobject]@{
        HostRoot = $hostPath
        Workspace = $workspace
        NightshiftDir = $ns
    }
}

function Test-NSBroadWorkspace {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $ws = $Workspace.TrimEnd('\', '/')
    if ([string]::IsNullOrEmpty($ws)) { return $true }
    if ($ws -in @('/', '\', 'C:', 'C:\')) { return $true }
    $root = ''
    try { $root = [IO.Path]::GetPathRoot($ws).TrimEnd('\', '/') } catch { $root = '' }
    if (-not [string]::IsNullOrEmpty($root) -and $ws.Equals($root, [StringComparison]::OrdinalIgnoreCase)) {
        return $true
    }
    $home = ''
    if (-not [string]::IsNullOrEmpty($env:USERPROFILE)) {
        try { $home = Resolve-NSCanonicalPath $env:USERPROFILE } catch { $home = '' }
    }
    if ([string]::IsNullOrEmpty($home) -and -not [string]::IsNullOrEmpty($env:HOME)) {
        try { $home = Resolve-NSCanonicalPath $env:HOME } catch { $home = '' }
    }
    if (-not [string]::IsNullOrEmpty($home) -and $ws.Equals($home.TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)) {
        return $true
    }
    $forbidden = @()
    if (-not [string]::IsNullOrEmpty($root)) {
        $forbidden += (Join-Path $root 'Users')
        $forbidden += (Join-Path $root 'Windows')
        $forbidden += (Join-Path $root 'Program Files')
        $forbidden += (Join-Path $root 'Program Files (x86)')
    }
    foreach ($item in $forbidden) {
        $candidate = $item.TrimEnd('\', '/')
        if ($ws.Equals($candidate, [StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    return $false
}

function Read-NSControlLink {
    param([Parameter(Mandatory = $true)][string]$HostRoot)
    $link = Join-Path $HostRoot '.nightshift-link'
    if (-not (Test-NSPathEntry $link)) { return $null }
    if ((Test-NSReparsePoint $link) -or -not (Test-Path -LiteralPath $link -PathType Leaf)) {
        throw 'invalid .nightshift-link'
    }
    $lines = [IO.File]::ReadAllLines($link)
    if ($lines.Count -ne 1 -or [string]::IsNullOrWhiteSpace($lines[0])) {
        throw 'invalid .nightshift-link'
    }
    $target = $lines[0]
    if (-not [IO.Path]::IsPathRooted($target)) {
        throw 'invalid .nightshift-link'
    }
    try {
        return Resolve-NSCanonicalPath $target
    }
    catch {
        $parent = Split-Path -Parent $target
        return (Join-Path (Resolve-NSCanonicalPath $parent) (Split-Path -Leaf $target))
    }
}

function Get-NSControlStartRefuseReason {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $stop = Get-NSLayoutPath $NightshiftDir 'stop'
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    if (-not (Test-Path -LiteralPath $stop -PathType Leaf)) { return '' }
    if ((Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended)) { return '' }
    $deadline = Get-NSLayoutPath $NightshiftDir 'deadline'
    if (-not (Test-Path -LiteralPath $deadline -PathType Leaf) -or (Test-NSReparsePoint $deadline)) {
        return ''
    }
    $raw = ([IO.File]::ReadAllText($deadline)).Trim()
    if ($raw -notmatch '^[0-9]+$') { return '' }
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    if ($now -lt [long]$raw) { return '' }
    return "paused shift deadline has expired - write a new UNIX epoch to $NightshiftDir/deadline, or run Reset then Start; refusing to invent a time budget"
}

function Test-NSSitePaused {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $stop = Get-NSLayoutPath $NightshiftDir 'stop'
    $ended = Get-NSLayoutPath $NightshiftDir 'ended'
    if ((Test-Path -LiteralPath $stop -PathType Leaf) -and -not (Test-NSReparsePoint $stop)) { return $true }
    if ((Test-Path -LiteralPath $ended -PathType Leaf) -and -not (Test-NSReparsePoint $ended)) { return $true }
    return $false
}

function Read-NSWatchmanPidFile {
    param([AllowEmptyString()][string]$Path)
    $record = [pscustomobject]@{ Pid = ''; Start = ''; Script = ''; Version = '' }
    if ([string]::IsNullOrEmpty($Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf) -or (Test-NSReparsePoint $Path)) {
        return $record
    }
    $n = 0
    foreach ($line in @([IO.File]::ReadAllLines($Path))) {
        $n++
        $text = [string]$line
        if ($text.StartsWith('start:', [StringComparison]::Ordinal)) {
            $record.Start = $text.Substring('start:'.Length)
        }
        elseif ($text.StartsWith('script:', [StringComparison]::Ordinal)) {
            $record.Script = $text.Substring('script:'.Length)
        }
        elseif ($text.StartsWith('version:', [StringComparison]::Ordinal)) {
            $record.Version = $text.Substring('version:'.Length)
        }
        elseif ($n -eq 1) {
            $record.Pid = $text.Trim()
        }
        elseif ([string]::IsNullOrEmpty($record.Start) -and [string]::IsNullOrEmpty($record.Script)) {
            $record.Start = $text
        }
    }
    return $record
}

function Write-NSWatchmanPidFile {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$ProcessId,
        [AllowEmptyString()][string]$Start = '',
        [AllowEmptyString()][string]$Script = '',
        [AllowEmptyString()][string]$Version = ''
    )
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add($ProcessId)
    if (-not [string]::IsNullOrEmpty($Start)) { $lines.Add('start:' + $Start) }
    if (-not [string]::IsNullOrEmpty($Script)) { $lines.Add('script:' + $Script) }
    if (-not [string]::IsNullOrEmpty($Version)) { $lines.Add('version:' + $Version) }
    $null = Write-NSAtomicLines -Path $Path -Lines @($lines)
}

function Test-NSWatchmanScriptCommand {
    param([AllowEmptyString()][string]$CommandLine)
    if ([string]::IsNullOrEmpty($CommandLine)) { return $false }
    foreach ($tok in ($CommandLine -split '\s+')) {
        if ([string]::IsNullOrEmpty($tok)) { continue }
        $bare = $tok.Trim([char[]]@([char]34, [char]39))
        $leaf = $bare
        $slash = [Math]::Max($bare.LastIndexOf('/'), $bare.LastIndexOf('\'))
        if ($slash -ge 0) { $leaf = $bare.Substring($slash + 1) }
        if ($leaf -ceq 'watchman.sh' -or $leaf -ceq 'watchman.ps1') { return $true }
    }
    return $false
}

function Test-NSWatchmanCommandForProject {
    param(
        [AllowEmptyString()][string]$CommandLine,
        [AllowEmptyString()][string]$Workspace,
        [AllowEmptyString()][string]$Run = ''
    )
    if ([string]::IsNullOrEmpty($CommandLine) -or [string]::IsNullOrEmpty($Workspace)) { return $false }
    if (-not (Test-NSWatchmanScriptCommand $CommandLine)) { return $false }
    if (-not (Test-NSCommandHasArgument $CommandLine 'project' 'Project' $Workspace)) { return $false }
    # Each run of a workspace has a watchman of its own, named on its command line.
    return ($Run.Length -eq 0 -or (Test-NSCommandHasArgument $CommandLine 'run' 'Run' $Run))
}

# Test-NSCommandHasArgument <command> <flag> <PowerShell flag> <value> - the command line passes
# <value> to --<flag> or -<PowerShell flag>, as one whole argument. Mirrors
# ns_watchman_command_has_arg.
function Test-NSCommandHasArgument {
    param(
        [AllowEmptyString()][string]$CommandLine,
        [Parameter(Mandatory = $true)][string]$Flag,
        [Parameter(Mandatory = $true)][string]$PowerShellFlag,
        [AllowEmptyString()][string]$Value
    )
    if ([string]::IsNullOrEmpty($Value)) { return $false }
    foreach ($form in @(
            "--$Flag ", "--$Flag=", "-$PowerShellFlag ", "-$PowerShellFlag=",
            "--$Flag `"", "-$PowerShellFlag '", "--$Flag '", "-$PowerShellFlag `""
        )) {
        $needle = $form + $Value
        $from = 0
        while ($from -lt $CommandLine.Length) {
            $at = $CommandLine.IndexOf($needle, $from, [StringComparison]::Ordinal)
            if ($at -lt 0) { break }
            $after = $at + $needle.Length
            if ($after -ge $CommandLine.Length) { return $true }
            $c = $CommandLine[$after]
            if ($c -eq ' ' -or $c -eq "'" -or $c -eq '"' -or $c -eq "`t") { return $true }
            $from = $at + 1
        }
    }
    return $false
}

function Find-NSWatchmanForProject {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowEmptyString()][string]$Run = ''
    )
    $ws = $Workspace
    # Resolve-NSCanonicalPath fails for a workspace that still names itself; keep the path as given.
    try { $ws = Resolve-NSCanonicalPath $Workspace } catch { $ws = $Workspace }
    if ($env:OS -eq 'Windows_NT') {
        try {
            $rows = @(Get-CimInstance Win32_Process -ErrorAction Stop)
        }
        catch { return 0 }
        foreach ($row in $rows) {
            $id = [int]$row.ProcessId
            if ($id -le 1 -or $id -eq $PID) { continue }
            if (Test-NSWatchmanCommandForProject ([string]$row.CommandLine) $ws $Run) { return $id }
        }
        return 0
    }
    $raw = @(& ps -axww -o pid= -o command= 2>$null)
    foreach ($line in $raw) {
        $text = ([string]$line).Trim()
        if ($text -notmatch '^([0-9]+)\s+(.*)$') { continue }
        $id = [int]$Matches[1]
        if ($id -le 1 -or $id -eq $PID) { continue }
        if (Test-NSWatchmanCommandForProject $Matches[2] $ws $Run) { return $id }
    }
    return 0
}

# Test-NSWatchmanProcess <pid> [script] - whether a live process is a Nightshift watchman by its
# name, path or command line: how a pid file that records no start time is checked.
function Test-NSWatchmanProcess {
    param([Parameter(Mandatory = $true)][int]$ProcessId, [AllowEmptyString()][string]$ScriptPath = '')
    $proc = Get-Process -Id $ProcessId -ErrorAction SilentlyContinue
    if ($null -eq $proc) { return $false }
    $blob = [string]$proc.ProcessName + ' ' + [string]$proc.Path + ' ' + (Get-NSProcessCommandLine $ProcessId)
    $named = -not [string]::IsNullOrEmpty($ScriptPath) -and $blob.Contains($ScriptPath)
    return ($blob -match 'watchman\.ps1|watchman\.sh|start-watchman') -or $named
}

# Test-NSWatchmanHolder <pid-file record> - whether the pid file names a live watchman: the process
# alive now is the one recorded (same start time) or, with no start recorded, it runs a watchman.
function Test-NSWatchmanHolder {
    param($Record)
    if ($null -eq $Record -or (Test-NSRecordedProcess $Record.Pid $Record.Start) -ne 'Alive') { return $false }
    if (-not [string]::IsNullOrEmpty($Record.Start)) { return $true }
    return (Test-NSWatchmanProcess ([int]$Record.Pid) $Record.Script)
}

function Stop-NSWatchman {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    $pidFile = Get-NSLayoutPath $NightshiftDir 'watchman'
    $tick = Get-NSLayoutPath $NightshiftDir 'watchman-tick'
    if (Test-NSReparsePoint $pidFile) {
        Remove-NSPath $pidFile
        Remove-NSPath $tick
        return 'stopped'
    }
    if (-not (Test-Path -LiteralPath $pidFile -PathType Leaf)) {
        Remove-NSPath $tick
        return 'absent'
    }
    $record = Read-NSWatchmanPidFile $pidFile
    $procId = $record.Pid
    $start = $record.Start
    $scriptPath = $record.Script
    $state = Test-NSRecordedProcess $procId $start
    if ($state -in @('Dead', 'Malformed')) {
        Remove-NSPath $pidFile
        Remove-NSPath $tick
        return 'absent'
    }
    if ($state -ne 'Alive') {
        return 'unverified'
    }
    if ([string]::IsNullOrEmpty($start) -and -not (Test-NSWatchmanProcess ([int]$procId) $scriptPath)) {
        return 'unverified'
    }
    try {
        Stop-Process -Id ([int]$procId) -Force -ErrorAction Stop
    }
    catch {
        $still = Get-Process -Id ([int]$procId) -ErrorAction SilentlyContinue
        if ($null -ne $still -and -not $still.HasExited) {
            return 'unverified'
        }
    }
    $gone = $false
    for ($i = 0; $i -lt 40; $i++) {
        $still = Get-Process -Id ([int]$procId) -ErrorAction SilentlyContinue
        if ($null -eq $still -or $still.HasExited) { $gone = $true; break }
        Start-Sleep -Milliseconds 50
    }
    if (-not $gone) { return 'unverified' }
    Remove-NSPath $pidFile
    Remove-NSPath $tick
    return 'stopped'
}

function Clear-NSRuntimeMarkers {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    foreach ($key in @('armed', 'ended', 'session-end', 'pulse', 'mint-failed', 'session', 'stall', 'notified', 'watchman-tick', 'mutex-scope', 'idle-watch', 'list-seen', 'worker-blocked')) {
        Remove-NSPath (Get-NSLayoutPath $NightshiftDir $key)
    }
    foreach ($key in @('session', 'mutex-scope')) {
        $record = Get-NSLayoutPath $NightshiftDir $key
        $pattern = (Split-Path -Leaf $record) + '.tmp.*'
        Get-ChildItem -LiteralPath (Split-Path -Parent $record) -Force -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -like $pattern } |
            ForEach-Object { Remove-NSPath $_.FullName }
    }
    Remove-NSPath (Get-NSLayoutPath $NightshiftDir 'lock')
    $null = Reset-NSStaleLease $NightshiftDir
}

function Write-NSControlLog {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Line
    )
    if (-not (Test-Path -LiteralPath $NightshiftDir -PathType Container)) { return }
    $log = Get-NSLayoutPath $NightshiftDir 'shift-log'
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $log) -Force
    $stamp = Get-NSLocalNow -Seconds
    Add-Content -LiteralPath $log -Value "$stamp $script:NSDot $Line" -Encoding utf8
}

function Stop-NSShift {
    param(
        [Parameter(Mandatory = $true)][string]$Project,
        [string]$Reason = 'stopped by owner',
        [AllowEmptyString()][string]$Run = ''
    )
    $ctx = Resolve-NSControlWorkspace $Project
    $ns = $ctx.NightshiftDir
    if (Test-NSReparsePoint $ns) { throw 'stop-shift: .nightshift path is not a usable directory' }
    if (-not (Test-Path -LiteralPath $ns -PathType Container)) {
        throw "stop-shift: no .nightshift/ at $($ctx.Workspace)"
    }
    # One run is stopped: never a guess between several.
    $choice = Select-NSRunChoice $ns $Run
    if ($choice.Code -ne 0) { throw ('stop-shift: ' + $choice.Error) }
    if ([string]::IsNullOrEmpty($Reason)) { $Reason = 'stopped by owner' }
    $at = Get-NSUnixTime
    $ts = Get-NSLocalNow -Seconds
    Remove-NSPath (Get-NSLayoutPath $ns 'stop')
    [IO.File]::WriteAllText((Get-NSLayoutPath $ns 'stop'), "$Reason $script:NSDot $ts`n")
    $null = Write-NSUsagePause $ns 'owner stop-work' $at
    $punch = Get-NSLayoutPath $ns 'punch-list'
    if (Test-Path -LiteralPath (Get-NSUsageMarksPath $ns) -PathType Leaf) {
        $mutex = Enter-NSMutex $ns '.lock.d'
        if ($null -ne $mutex) {
            try {
                if (-not (Invoke-NSUsageRebuildUnhooked $ns $ctx.Workspace)) {
                    Write-NSControlLog $ns 'usage: items worked without hooks could not be read back from the session transcript'
                }
                $counts = Get-NSBoxCounts $punch
                if ((Get-NSUsageActive $ns) -and $counts.Readable -and
                    (Invoke-NSGateUsageSync $ns $ctx.Workspace $punch $counts.Ticked)) {
                    Invoke-NSGateUsageFlush $ns $ctx.Workspace $at
                }
            }
            catch { Write-NSControlLog $ns "stopped by owner with item accounting still pending: $($_.Exception.ToString())" }
            finally { Exit-NSMutex $mutex }
        }
        else { Write-NSControlLog $ns 'stopped by owner with the item accounting lock busy' }
    }
    Remove-NSPath (Get-NSLayoutPath $ns 'session')
    $watch = Stop-NSWatchman $ns
    $null = Write-NSReason $ns 'owner-stop'
    # The reason given to this stop. "stopped by owner" only when none was given.
    Write-NSControlLog $ns $Reason
    $helpers = @(Stop-NSRunHelpers $ns ([string]$env:NIGHTSHIFT_RUN) 'stopped with its shift')
    $open = 0
    if (Test-Path -LiteralPath $punch -PathType Leaf) {
        $open = (Get-NSBoxCounts $punch).Open
    }
    Write-Output "stopped $ns"
    if (Test-NSLayoutPerRun $ns 'punch-list') { Write-Output "run $env:NIGHTSHIFT_RUN" }
    Write-Output "workspace $($ctx.Workspace)"
    if ($ctx.HostRoot -ne $ctx.Workspace) { Write-Output "host $($ctx.HostRoot)" }
    Write-Output "watchman $watch"
    Write-Output "open-items $open"
    foreach ($line in $helpers) { Write-Output $line }
    Write-Output 'deadline preserved'
}

function Reset-NSShift {
    param([Parameter(Mandatory = $true)][string]$Project)
    $ctx = Resolve-NSControlWorkspace $Project
    $tx = Get-NSLayoutPath $ctx.NightshiftDir 'provision-transaction'
    if (Test-NSPathEntry $tx) {
        Write-Error 'reset-shift: refuse while provision-transaction.json is open; run provision recover or rollback first'
        return 1
    }
    Stop-NSShift -Project $Project -Reason 'reset by owner'
    $ctx = Resolve-NSControlWorkspace $Project
    Clear-NSRuntimeMarkers $ctx.NightshiftDir
    # A helper's deadline and policy are its parent's, and stay with the parent.
    $helperRun = (Get-NSHelperParent $ctx.NightshiftDir).Length -gt 0
    Remove-NSPath (Get-NSLayoutPath $ctx.NightshiftDir 'stop')
    if (-not $helperRun) { Remove-NSPath (Get-NSLayoutPath $ctx.NightshiftDir 'deadline') }
    Remove-NSPath (Get-NSLayoutPath $ctx.NightshiftDir 'watch-reason')
    # shift-defaults.json (remembered convenience) and rules.json (permanent boundaries) survive
    # a reset exactly like the punch list and parking lot do; only tonight's snapshot goes.
    if (-not $helperRun) { Remove-NSPath (Get-NSLayoutPath $ctx.NightshiftDir 'shift-policy') }
    Write-NSControlLog $ctx.NightshiftDir 'reset by owner - runtime markers, deadline, and shift policy cleared'
    Write-Output "reset $($ctx.NightshiftDir)"
    Write-Output 'deadline removed'
}

function Remove-NSNightshiftWorkspace {
    param(
        [Parameter(Mandatory = $true)][string]$Project,
        [Parameter(Mandatory = $true)][string]$ConfirmPath
    )
    $hostPath = Resolve-NSCanonicalPath $Project
    $workspace = $hostPath
    $link = Join-Path $hostPath '.nightshift-link'
    if (Test-NSPathEntry $link) {
        $workspace = Read-NSControlLink $hostPath
    }
    $nsCanon = Join-Path $workspace '.nightshift'
    if ((Test-Path -LiteralPath $nsCanon -PathType Container) -and -not (Test-NSReparsePoint $nsCanon)) {
        $nsCanon = Resolve-NSCanonicalPath $nsCanon
    }
    else {
        try { $nsCanon = Resolve-NSCanonicalPath $nsCanon } catch {
            $parent = Split-Path -Parent $nsCanon
            $nsCanon = Join-Path (Resolve-NSCanonicalPath $parent) (Split-Path -Leaf $nsCanon)
        }
    }
    $confirm = $ConfirmPath.TrimEnd('\', '/')
    try { $confirm = Resolve-NSCanonicalPath $ConfirmPath } catch {
        $parent = Split-Path -Parent $ConfirmPath
        $confirm = Join-Path (Resolve-NSCanonicalPath $parent) (Split-Path -Leaf $ConfirmPath)
    }
    $confirm = $confirm.TrimEnd('\', '/')
    $nsCanon = $nsCanon.TrimEnd('\', '/')
    if ($confirm -ne $nsCanon) {
        throw "purge-workspace: --confirm-path must be exactly $nsCanon"
    }
    if ((Test-NSBroadWorkspace $workspace) -or (Test-NSReparsePoint $nsCanon)) {
        throw "purge-workspace: refusing to delete $nsCanon"
    }
    if ((Test-Path -LiteralPath $nsCanon -PathType Container) -and -not (Test-NSReparsePoint $nsCanon)) {
        Reset-NSShift -Project $Project
    }
    if (Test-NSReparsePoint $nsCanon) {
        throw 'purge-workspace: .nightshift path is a symlink'
    }
    if (Test-Path -LiteralPath $nsCanon) {
        Remove-Item -LiteralPath $nsCanon -Recurse -Force
    }
    if (Test-NSPathEntry $link) {
        Remove-NSPath $link
    }
    Write-Output "purged $nsCanon"
    Write-Output 'plugin install was not touched'
}

function Test-NSTrustedShiftControl {
    param(
        [AllowEmptyString()][string]$Command,
        [Parameter(Mandatory = $true)][string]$PluginRoot,
        [Parameter(Mandatory = $true)][string]$Workspace
    )
    if ([string]::IsNullOrWhiteSpace($Command)) { return $false }
    if ($Command.Contains('$')) { return $false }
    if ($Command -match "[\r\n;|&``<>]") { return $false }
    $pluginRoot = Resolve-NSCanonicalPath $PluginRoot
    $workspace = Resolve-NSCanonicalPath $Workspace
    $normalized = $Command.Trim()
    foreach ($prefix in @('powershell.exe ', 'pwsh ', 'pwsh.exe ', '& ')) {
        if ($normalized.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
            $normalized = $normalized.Substring($prefix.Length).Trim()
        }
    }
    $normalized = $normalized -replace "^'", '' -replace "'$", '' -replace '^"', '' -replace '"$', ''
    # @() keeps a single regex hit as a one-element array; StrictMode rejects .Count on a bare string.
    $tokens = @([regex]::Matches($normalized, '(?:[^\s"]+|"[^"]*"|''[^'']*'')') | ForEach-Object { $_.Value.Trim("'`"") })
    if ($tokens.Count -lt 3) { return $false }
    $idx = 0
    if ($tokens[0] -in @('powershell', 'powershell.exe', 'pwsh', 'pwsh.exe', 'bash') -and $tokens.Count -ge 4) {
        if ($tokens[1] -in @('-File', '-Command', '--')) { $idx = 2 } else { $idx = 1 }
    }
    $script = $tokens[$idx]
    try { $script = Resolve-NSCanonicalPath $script } catch { return $false }
    $helpers = @(
        (Join-Path $pluginRoot 'runtime/windows/stop-shift.ps1'),
        (Join-Path $pluginRoot 'runtime/windows/reset-shift.ps1'),
        (Join-Path $pluginRoot 'runtime/windows/purge-workspace.ps1'),
        (Join-Path $pluginRoot 'runtime/stop-shift.sh'),
        (Join-Path $pluginRoot 'runtime/reset-shift.sh'),
        (Join-Path $pluginRoot 'runtime/purge-workspace.sh')
    )
    $ok = $false
    foreach ($h in $helpers) {
        try {
            if ((Resolve-NSCanonicalPath $h) -eq $script) { $ok = $true; break }
        }
        # A helper path that cannot be resolved is not a match; try the next helper.
        catch { continue }
    }
    if (-not $ok) { return $false }
    $project = ''
    $confirm = ''
    for ($i = $idx + 1; $i -lt $tokens.Count; $i++) {
        if ($tokens[$i] -in @('--project', '-Project') -and ($i + 1) -lt $tokens.Count) {
            $project = $tokens[$i + 1]
            $i++
            continue
        }
        if ($tokens[$i] -in @('--confirm-path', '-ConfirmPath') -and ($i + 1) -lt $tokens.Count) {
            $confirm = $tokens[$i + 1]
            $i++
            continue
        }
        if ($tokens[$i] -in @('--reason', '-Reason') -and ($i + 1) -lt $tokens.Count) {
            $i++
            continue
        }
        return $false
    }
    if ([string]::IsNullOrEmpty($project)) { return $false }
    if (-not [IO.Path]::IsPathRooted($project)) { return $false }
    try {
        $resolved = (Resolve-NSControlWorkspace $project).Workspace
    }
    catch { return $false }
    if ($resolved -ne $workspace) { return $false }
    $leaf = Split-Path -Leaf $script
    if ($leaf -like 'purge-workspace.*' -and [string]::IsNullOrEmpty($confirm)) { return $false }
    return $true
}

# A long-lived watchman loads its libraries once. When the host replaces that install, later
# reads of those paths fail. Each wake re-runs from the copy the hooks are on, or from the
# install the host itself records. The Windows script is runtime/windows/watchman.ps1.

function Get-NSProfileHome {
    if (-not [string]::IsNullOrEmpty([string]$env:USERPROFILE)) { return [string]$env:USERPROFILE }
    if (-not [string]::IsNullOrEmpty([string]$env:HOME)) { return [string]$env:HOME }
    return ''
}

function Get-NSWatchmanCanonDir {
    param([AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path)) { return '' }
    if (Test-Path -LiteralPath $Path -PathType Container) {
        try { return (Resolve-Path -LiteralPath $Path).ProviderPath } catch { return $Path }
    }
    return $Path
}

function Get-NSPluginRootFromScript {
    param([Parameter(Mandatory = $true)][string]$ScriptPath)
    $dir = Split-Path -Parent $ScriptPath
    $dir = Split-Path -Parent $dir
    $dir = Split-Path -Parent $dir
    return (Get-NSWatchmanCanonDir $dir)
}

# Test-NSPluginInstallUsable <root> <runtime> - the directory can still run that runtime.
# runtime is claude, codex, cursor, or windows.
function Test-NSPluginInstallUsable {
    param(
        [AllowEmptyString()][string]$Root,
        [Parameter(Mandatory = $true)][string]$Runtime
    )
    if ([string]::IsNullOrEmpty($Root) -or -not (Test-Path -LiteralPath $Root -PathType Container)) { return $false }
    $script = if ($Runtime -ceq 'windows') {
        Join-Path $Root 'runtime/windows/watchman.ps1'
    }
    else {
        Join-Path $Root ("runtime/$Runtime/watchman.sh")
    }
    foreach ($rel in @($script, (Join-Path $Root 'lib/lib.sh'), (Join-Path $Root 'lib/policy-emit.jq'), (Join-Path $Root 'lib/rules-read.awk'))) {
        if (-not (Test-Path -LiteralPath $rel -PathType Leaf)) { return $false }
    }
    if ($Runtime -ceq 'windows' -and -not (Test-Path -LiteralPath (Join-Path $Root 'lib/Nightshift.psm1') -PathType Leaf)) {
        return $false
    }
    return $true
}

function Get-NSHookCopyNewest {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$HostName
    )
    $path = Get-NSLayoutPath $NightshiftDir 'hook-copies'
    if ((Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) { return $null }
    $best = [long]-1
    $root = ''
    $version = ''
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        $fields = $line.Split("`t")
        if ($fields.Count -lt 5 -or $fields[1] -cne $HostName) { continue }
        $epoch = 0L
        [void][long]::TryParse($fields[0], [ref]$epoch)
        if ($epoch -ge $best) {
            $best = $epoch
            $root = $fields[3]
            $version = $fields[4]
        }
    }
    if ([string]::IsNullOrEmpty($root)) { return $null }
    return [pscustomobject]@{ Root = $root; Version = $version }
}

function Get-NSClaudePluginInstalls {
    param([Parameter(Mandatory = $true)][string]$Path)
    $found = New-Object Collections.Generic.List[string]
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $found }
    $document = $null
    try {
        $document = ConvertFrom-NSJsonText ([IO.File]::ReadAllText($Path, (New-Object Text.UTF8Encoding($false))))
    }
    catch {
        return $found
    }
    if (-not ($document -is [Collections.IDictionary]) -or -not $document.Contains('plugins')) { return $found }
    $plugins = $document['plugins']
    if (-not ($plugins -is [Collections.IDictionary])) { return $found }
    foreach ($key in @($plugins.Keys)) {
        if ([string]$key -notlike 'nightshift@*') { continue }
        $rows = @($plugins[$key])
        foreach ($row in $rows) {
            if ($row -is [Collections.IDictionary] -and -not [string]::IsNullOrEmpty([string]$row['installPath'])) {
                $found.Add([string]$row['installPath'])
            }
        }
    }
    return $found
}

function Get-NSCodexEnabledMarkets {
    param([Parameter(Mandatory = $true)][string]$Path)
    $markets = New-Object Collections.Generic.List[string]
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $markets }
    $market = ''
    $enabled = $true
    foreach ($line in [IO.File]::ReadAllLines($Path)) {
        if ($line -match '^\[plugins\."nightshift@') {
            if (-not [string]::IsNullOrEmpty($market) -and $enabled) { $markets.Add($market) }
            $market = $line -replace '^\[plugins\."nightshift@', '' -replace '".*$', ''
            $enabled = $true
            continue
        }
        if ($line -match '^\[') {
            if (-not [string]::IsNullOrEmpty($market) -and $enabled) { $markets.Add($market) }
            $market = ''
            continue
        }
        if (-not [string]::IsNullOrEmpty($market) -and $line -match '^\s*enabled\s*=\s*false\s*$') {
            $enabled = $false
        }
    }
    if (-not [string]::IsNullOrEmpty($market) -and $enabled) { $markets.Add($market) }
    return $markets
}

function Get-NSNewestUsableChild {
    param(
        [Parameter(Mandatory = $true)][string]$Parent,
        [Parameter(Mandatory = $true)][string]$Runtime
    )
    if (-not (Test-Path -LiteralPath $Parent -PathType Container)) { return '' }
    $best = ''
    $bestM = [datetime]::MinValue
    foreach ($child in @(Get-ChildItem -LiteralPath $Parent -Directory -ErrorAction SilentlyContinue)) {
        if (-not (Test-NSPluginInstallUsable $child.FullName $Runtime)) { continue }
        if ($child.LastWriteTimeUtc -ge $bestM) {
            $bestM = $child.LastWriteTimeUtc
            $best = $child.FullName
        }
    }
    if ([string]::IsNullOrEmpty($best)) { return '' }
    return (Get-NSWatchmanCanonDir $best)
}

function Get-NSCursorScanInstalls {
    param(
        [Parameter(Mandatory = $true)][string]$Base,
        [Parameter(Mandatory = $true)][string]$Runtime
    )
    if (-not (Test-Path -LiteralPath $Base -PathType Container)) { return '' }
    $best = ''
    $bestM = [datetime]::MinValue
    # -Force: the cache is under a dot directory, which Get-ChildItem otherwise skips.
    $manifests = @(Get-ChildItem -LiteralPath $Base -Recurse -Force -Filter plugin.json -File -ErrorAction SilentlyContinue)
    foreach ($manifest in $manifests) {
        $parentName = Split-Path -Leaf (Split-Path -Parent $manifest.FullName)
        if ($parentName -cne '.claude-plugin' -and $parentName -cne '.cursor-plugin' -and $parentName -cne '.codex-plugin') { continue }
        $root = Split-Path -Parent (Split-Path -Parent $manifest.FullName)
        $name = ''
        foreach ($line in [IO.File]::ReadAllLines($manifest.FullName)) {
            if ($line -cmatch '^\s*"name"\s*:\s*"([^"]*)"') { $name = $Matches[1]; break }
        }
        if ($name -cne 'nightshift') { continue }
        if (-not (Test-NSPluginInstallUsable $root $Runtime)) { continue }
        if ($manifest.LastWriteTimeUtc -ge $bestM) {
            $bestM = $manifest.LastWriteTimeUtc
            $best = $root
        }
    }
    if ([string]::IsNullOrEmpty($best)) { return '' }
    return (Get-NSWatchmanCanonDir $best)
}

# Get-NSHostCurrentInstall <host> <runtime> - the install this host records, or empty.
# runtime selects which watchman script has to be present (windows on the native runtime).
function Get-NSHostCurrentInstall {
    param(
        [Parameter(Mandatory = $true)][string]$HostName,
        [Parameter(Mandatory = $true)][string]$Runtime
    )
    $home = Get-NSProfileHome
    if ([string]::IsNullOrEmpty($home)) { return '' }
    $found = Invoke-NSHostBehaviour $HostName 'Find-NSHostInstall' @($home, $Runtime)
    if ($null -eq $found) { return '' }
    return [string]$found
}

function Get-NSWatchmanStartCommand {
    param(
        [Parameter(Mandatory = $true)][string]$HostName,
        [Parameter(Mandatory = $true)][string]$Workspace,
        [AllowEmptyString()][string]$PluginRoot = ''
    )
    $bin = 'ns'
    if (-not [string]::IsNullOrEmpty($PluginRoot)) {
        $windows = Join-Path $PluginRoot 'runtime/windows/ns.ps1'
        $posix = Join-Path $PluginRoot 'runtime/ns'
        if (Test-Path -LiteralPath $windows -PathType Leaf) { $bin = $windows }
        elseif (Test-Path -LiteralPath $posix -PathType Leaf) { $bin = $posix }
    }
    return ($bin + ' start-watchman --host ' + $HostName + ' --project ' + $Workspace)
}

function Add-NSWatchmanNotice {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$Message
    )
    $line = '- [notice] ' + (Get-NSLocalNow -Seconds) + ' - ' + $Message
    try { Add-NSParkingBullet $NightshiftDir $line } catch { }
}

# Get-NSWatchmanInstallPlan - stay, reexec, pending, or stand-down.
# A copy is its directory. The hooks' row wins when that directory differs and can still run.
function Get-NSWatchmanInstallPlan {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [Parameter(Mandatory = $true)][string]$HostName,
        [Parameter(Mandatory = $true)][string]$ScriptPath,
        [AllowEmptyString()][string]$SelfVersion = '',
        [ValidateSet('posix', 'windows')][string]$RuntimeKind = 'posix'
    )
    $runtime = if ($RuntimeKind -ceq 'windows') { 'windows' } else { $HostName }
    $scriptName = if ($RuntimeKind -ceq 'windows') { 'runtime/windows/watchman.ps1' } else { "runtime/$HostName/watchman.sh" }
    $plan = [pscustomobject]@{
        Action = 'stay'
        Target = ''
        Message = ''
        Reason = ''
    }
    $self = Get-NSPluginRootFromScript $ScriptPath
    $selfVer = Get-NSPluginVersion $self
    if ($selfVer -ceq 'unknown' -and -not [string]::IsNullOrEmpty($SelfVersion)) { $selfVer = $SelfVersion }
    $selfUsable = Test-NSPluginInstallUsable $self $runtime
    $hooks = Get-NSHookCopyNewest $NightshiftDir $HostName
    $hooksRoot = ''
    $hooksVer = ''
    $hooksUsable = $false
    if ($null -ne $hooks) {
        $hooksRoot = [string]$hooks.Root
        $hooksVer = [string]$hooks.Version
        if (Test-NSPluginInstallUsable $hooksRoot $runtime) {
            $hooksUsable = $true
            $hooksRoot = Get-NSWatchmanCanonDir $hooksRoot
        }
    }
    if ($hooksUsable -and $hooksRoot -cne $self) {
        $plan.Action = 'reexec'
        $plan.Target = Join-Path $hooksRoot $scriptName
        $plan.Message = "watchman: install $selfVer at $self is not the hooks' copy $hooksVer at ${hooksRoot}; re-running from the hooks' copy"
        return $plan
    }
    if ($selfUsable) { return $plan }
    $reg = Get-NSHostCurrentInstall $HostName $runtime
    if (-not [string]::IsNullOrEmpty($reg) -and $reg -cne $self -and (Test-NSPluginInstallUsable $reg $runtime)) {
        $plan.Action = 'reexec'
        $plan.Target = Join-Path $reg $scriptName
        $plan.Message = "watchman: install $selfVer at $self is gone; re-running $(Get-NSPluginVersion $reg) at $reg"
        return $plan
    }
    if (-not [string]::IsNullOrEmpty($hooksRoot) -and -not $hooksUsable) {
        $plan.Reason = 'hooks-unusable'
        $plan.Message = "watchman: the hooks' copy of the plugin at $hooksRoot cannot be used"
    }
    else {
        $plan.Reason = 'no-install'
        $plan.Message = 'watchman: no current install of the plugin'
    }
    $prev = ''
    try { $prev = [string](Get-NSReasonCode $NightshiftDir) } catch { $prev = '' }
    $detail = ''
    $reasonFile = Get-NSLayoutPath $NightshiftDir 'watch-reason'
    if (Test-Path -LiteralPath $reasonFile -PathType Leaf) {
        try {
            $reasonLines = @([IO.File]::ReadAllLines($reasonFile))
            if ($reasonLines.Count -ge 2) { $detail = [string]$reasonLines[1] }
        }
        catch { $detail = '' }
    }
    if ($prev -ceq 'install-pending' -and $detail -ceq $plan.Reason) { $plan.Action = 'stand-down' }
    else { $plan.Action = 'pending' }
    return $plan
}

function Get-NSWatchmanPidLines {
    param([AllowEmptyString()][string]$PidFile, [string]$Prefix)
    if ([string]::IsNullOrEmpty($PidFile) -or -not (Test-Path -LiteralPath $PidFile -PathType Leaf) -or (Test-NSReparsePoint $PidFile)) {
        return ''
    }
    foreach ($line in [IO.File]::ReadAllLines($PidFile)) {
        if ($line.StartsWith($Prefix, [StringComparison]::Ordinal)) { return $line.Substring($Prefix.Length) }
    }
    return ''
}

# Get-NSWatchmanRemovedSentence <ns> <pidfile> <pid> <runtime> - the warning when a live
# watchman's script is gone. Empty when the script is still there.
function Get-NSWatchmanRemovedSentence {
    param(
        [Parameter(Mandatory = $true)][string]$NightshiftDir,
        [AllowEmptyString()][string]$PidFile,
        [AllowEmptyString()][string]$ProcessId,
        [ValidateSet('posix', 'windows')][string]$RuntimeKind = 'posix'
    )
    $script = Get-NSWatchmanPidLines $PidFile 'script:'
    if ([string]::IsNullOrEmpty($script)) { return '' }
    if (Test-Path -LiteralPath $script) { return '' }
    $version = Get-NSWatchmanPidLines $PidFile 'version:'
    if ([string]::IsNullOrEmpty($version)) { $version = 'unknown' }
    $hostName = 'claude'
    $session = Read-NSSession $NightshiftDir
    if ($null -ne $session -and $session.HostName -in @('claude', 'codex', 'cursor')) { $hostName = $session.HostName }
    $runtime = if ($RuntimeKind -ceq 'windows') { 'windows' } else { $hostName }
    $current = Get-NSHostCurrentInstall $hostName $runtime
    $workspace = Split-Path -Parent $NightshiftDir
    if (-not [string]::IsNullOrEmpty($current)) {
        $cmd = Get-NSWatchmanStartCommand $hostName $workspace $current
        return ("watchman running from a removed install (version $version); current install is $(Get-NSPluginVersion $current) ($current). Replace it: kill $ProcessId; $cmd")
    }
    $cmd = Get-NSWatchmanStartCommand $hostName $workspace ''
    return ("watchman running from a removed install (version $version); current install is none. Replace it: kill $ProcessId; $cmd")
}


# Get-NSClaudeConfigDir - the folder Claude Code keeps its user files in: CLAUDE_CONFIG_DIR when
# set, else ~/.claude. Mirrors ns_claude_config_dir.
function Get-NSClaudeConfigDir {
    if ([string]::IsNullOrEmpty($env:CLAUDE_CONFIG_DIR)) { return (Join-Path $HOME '.claude') }
    return $env:CLAUDE_CONFIG_DIR
}

# Get-NSClaudeUserSettings - the owner's Claude Code user settings file. Mirrors
# ns_claude_user_settings.
function Get-NSClaudeUserSettings {
    return (Join-Path (Get-NSClaudeConfigDir) 'settings.json')
}

# Get-NSClaudeProjectDir - the folder Claude Code keeps the project's transcripts in. Mirrors
# ns_claude_project_dir: the path with each UTF-16 unit outside A-Z, a-z and 0-9 turned into "-",
# under $env:CLAUDE_CONFIG_DIR or ~/.claude. A name over 200 characters is cut to 200 and given a
# hash suffix, so the one folder carrying that prefix is the answer. Empty when none qualifies.
$script:NSClaudeProjectNameMax = 200
function Get-NSClaudeProjectDir {
    param([Parameter(Mandatory = $true)][string]$Project)
    $root = Join-Path (Get-NSClaudeConfigDir) 'projects'
    $slug = $Project -creplace '[^A-Za-z0-9]', '-'
    if ($slug.Length -le $script:NSClaudeProjectNameMax) { return (Join-Path $root $slug) }
    if (-not (Test-Path -LiteralPath $root -PathType Container)) { return '' }
    $prefix = $slug.Substring(0, $script:NSClaudeProjectNameMax) + '-'
    $found = @(Get-ChildItem -LiteralPath $root -Directory -Force |
            Where-Object { $_.Name.StartsWith($prefix, [StringComparison]::Ordinal) })
    if ($found.Count -ne 1) { return '' }
    return $found[0].FullName
}
