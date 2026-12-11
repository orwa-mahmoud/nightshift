# Read-NSUsageCodex <rollout> - the running total from the rollout's last token_count line. Codex
# counts cached input inside input and reasoning inside output; that arrangement is carried
# through rather than corrected, and the report states it.
function Read-NSUsageCodex {
    param([Parameter(Mandatory = $true)][string]$Path)
    if ((Test-NSReparsePoint $Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    $last = ''
    $lastModel = ''
    $model = ''
    # The token count line names no model; the model is the last one the rollout named before it.
    foreach ($line in [IO.File]::ReadLines($Path)) {
        $named = Get-NSUsageString $line 'model'
        if ($named.Length -gt 0) { $lastModel = $named }
        if ($line.IndexOf('"token_count"', [StringComparison]::Ordinal) -ge 0) { $last = $line; $model = $lastModel }
    }
    if ([string]::IsNullOrEmpty($last)) { return $null }
    $at = $last.IndexOf('"total_token_usage"', [StringComparison]::Ordinal)
    if ($at -lt 0) { return $null }
    $block = $last.Substring($at)
    $input = Get-NSUsageNumber $block 'input_tokens'
    $output = Get-NSUsageNumber $block 'output_tokens'
    if ($input -lt 0 -or $output -lt 0) { return $null }
    $fields = "input=$input"
    $cachew = Get-NSUsageNumber $block 'cache_write_input_tokens'
    if ($cachew -ge 0) { $fields += ",cache_write=$cachew" }
    $cacher = Get-NSUsageNumber $block 'cached_input_tokens'
    if ($cacher -ge 0) { $fields += ",cache_read=$cacher" }
    # Codex counts cached input inside input_tokens; every other host reports input without it.
    # Taking it out makes `input` fresh input on every host. Mirrors usage-codex.awk.
    if ($cacher -ge 0 -and $cacher -le $input) { $fields = $fields -replace '^input=[0-9]+', ('input=' + ($input - $cacher)) }
    $fields += ",output=$output"
    $reason = Get-NSUsageNumber $block 'reasoning_output_tokens'
    if ($reason -ge 0) { $fields += ",reasoning=$reason" }
    return ($fields + "`t0`t" + $model + "`t0")
}

# Get-NSUsageOverlap <host> - the one sentence saying what is already counted inside what, from the
# host's descriptor. Byte-identical to ns_usage_overlap.
function Get-NSUsageOverlap {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$HostName)
    $sentence = ''
    if ($HostName -cin (Get-NSHostNames)) { $sentence = [string](Get-NSHostDescriptor $script:NSPluginRoot $HostName)['USAGE_OVERLAP'] }
    if ($sentence.Length -gt 0) { return $sentence }
    return 'Overlap between the dimensions is unknown for this host.'
}

# Get-NSStatePath <state-dir> <relative> - a nested path under the Nightshift state area, or
# $null. The whole chain is checked, not just its last component: a reparse point anywhere along
# it is what an escape actually looks like, because `linked\history` reaches outside while
# `history` is an ordinary directory nobody would question. The twin of ns_state_path.
function Get-NSStatePath {
    param(
        [Parameter(Mandatory = $true)][string]$StateDir,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Relative
    )
    if ([string]::IsNullOrEmpty($Relative) -or $Relative -ceq '.') { return $null }
    if ($Relative -cmatch '^[~/\\]' -or $Relative -cmatch '^[A-Za-z]:') { return $null }
    $path = $StateDir
    $deepest = $StateDir
    foreach ($component in ($Relative -split '[\\/]')) {
        if ([string]::IsNullOrEmpty($component) -or $component.StartsWith('.', [StringComparison]::Ordinal)) {
            return $null
        }
        $path = Join-Path $path $component
        if (Test-NSReparsePoint $path) { return $null }
        if (Test-Path -LiteralPath $path) {
            if (-not (Test-Path -LiteralPath $path -PathType Container)) { return $null }
            $deepest = $path
        }
    }
    # Compare the real paths rather than trusting that the text of one is a prefix of the other.
    $canonicalState = ''
    $canonicalDeepest = ''
    try {
        # -Force, because .nightshift is a hidden directory and Get-Item skips those without it.
        $canonicalState = (Get-Item -LiteralPath $StateDir -Force -ErrorAction Stop).FullName
        $canonicalDeepest = (Get-Item -LiteralPath $deepest -Force -ErrorAction Stop).FullName
    }
    catch {
        return $null
    }
    $canonicalState = $canonicalState.TrimEnd([IO.Path]::DirectorySeparatorChar)
    $canonicalDeepest = $canonicalDeepest.TrimEnd([IO.Path]::DirectorySeparatorChar)
    if ($canonicalDeepest -cne $canonicalState -and
        -not $canonicalDeepest.StartsWith($canonicalState + [IO.Path]::DirectorySeparatorChar, [StringComparison]::Ordinal)) {
        return $null
    }
    return $path
}

# Get-NSArchiveRoot <workspace> - the directory dated archives live in, or $null when the owner's
# name would leave the state area. The name is theirs; where it may sit is not.
function Get-NSArchiveRoot {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $ns = Join-Path $Workspace '.nightshift'
    $name = [string](Get-NSPolicyGroupSetting $Workspace 'archive.root')['value']
    if ([string]::IsNullOrEmpty($name)) { $name = Get-NSLayoutRelativePath $ns 'archive' }
    # The live records are not an archive destination: filing into them would file a shift on top
    # of the shift that is still running.
    foreach ($key in @('receipts', 'inbox', 'staging', 'product', 'run')) {
        $live = Get-NSLayoutRelativePath $ns $key
        if ($live.Length -eq 0) { continue }
        if ($name -ceq $live -or $name -clike ($live + '/*') -or $name -clike ($live + '\*')) { return $null }
    }
    return (Get-NSStatePath $ns $name)
}

# Get-NSArchiveDir <workspace> <date> <shift-id> [<shift-name>] - the directory one shift is filed
# into.
#
# The shift layout gives each shift `shift-<id>/`. The date layout gives the first shift of a day
# `<date>/` and each later one `<date>-shift-2/`, `<date>-shift-3/` and so on, so two shifts never
# share a punch list, a log or a receipt name. The name layout uses the shift's name instead of the
# date, and date-name both, as in `2026-09-25-archive-follow-ups/`; a shift with no name falls back
# to the date. A second shift under the same name takes `-shift-2` the same way. A folder records the shift it belongs to in
# `.shift-id`, `unknown` for a shift that ended without an id, and a shift filed again that day
# comes back to its own folder. An empty folder without that record is claimed; one that already
# holds records without it belongs to nobody we can name and is never claimed. A candidate that is
# a reparse point or not a directory is returned as it is, for the caller to refuse.
function Get-NSArchiveDir {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Date,
        [AllowEmptyString()][string]$ShiftId = '',
        [AllowEmptyString()][string]$Name = ''
    )
    $root = Get-NSArchiveRoot $Workspace
    if ($null -eq $root) { return $null }
    $layout = [string](Get-NSPolicyGroupSetting $Workspace 'archive.layout')['value']
    # Filed shifts from teammates' clones meet in one Git history: on a site that shares its
    # summaries, each folder carries the start of its shift's id, or a fresh tag for a shift with none.
    $tag = ''
    if (Test-NSSiteShares $Workspace 'summaries') {
        if ([string]::IsNullOrEmpty($ShiftId) -or $ShiftId -ceq 'unknown') { $tag = New-NSShareTag }
        else { $tag = $ShiftId.Substring(0, [Math]::Min(6, $ShiftId.Length)) }
    }
    return (Get-NSNamedDir -Root $root -Layout $layout -Date $Date -ShiftId $ShiftId -Name $Name -Tag $tag)
}

# Test-NSSiteShares <workspace> <record> - true when Git shares that record of the site: the site keeps
# a .gitignore of its own, as a shared site does, sits inside a Git repository, and Git's rules let
# the record in. Those rules are the only record of what a team shares; the shipped
# .nightshift/.gitignore is their default. A site that keeps its own receipts repository shares
# nothing with the project's. Mirrors ns_site_shares.
function Test-NSSiteShares {
    param([Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Record)
    $ns = Join-Path $Workspace '.nightshift'
    if (-not (Test-Path -LiteralPath $ns -PathType Container) -or -not (Test-Path -LiteralPath (Join-Path $ns '.gitignore') -PathType Leaf) -or
        (Test-Path -LiteralPath (Join-Path $ns '.git'))) { return $false }
    if ((Invoke-NSGitCommand $ns @('rev-parse', '--is-inside-work-tree')).ExitCode -ne 0) { return $false }
    switch ($Record) {
        'plans' { $probe = (Get-NSLayoutRelativePathAt 3 'plans') + '/plan.md' }
        'decisions' { $probe = (Get-NSLayoutRelativePathAt 3 'decisions') + '/thread.md' }
        'rules' { $probe = Get-NSLayoutRelativePathAt 3 'rules' }
        'receipts' { $probe = ((Get-NSLayoutRelativePathAt 3 'receipts') -replace '\*', 'run') + '/receipt.md' }
        'summaries' {
            $archive = [string](Get-NSPolicyGroupSetting $Workspace 'archive.root')['value']
            if ([string]::IsNullOrEmpty($archive)) { $archive = Get-NSLayoutRelativePath $ns 'archive' }
            $probe = $archive + '/shift/punch-list.md'
        }
        default { return $false }
    }
    Push-Location -LiteralPath $ns
    try { $ignored = (Invoke-NSGitCommand $ns @('check-ignore', '-q', '--no-index', '--', $probe)).ExitCode -eq 0 }
    finally { Pop-Location }
    return (-not $ignored)
}

# New-NSShareTag - six random lowercase hex digits naming one run or filed shift on a shared site.
# Mirrors ns_share_tag.
function New-NSShareTag {
    return [guid]::NewGuid().ToString('N').Substring(0, 6)
}

# Test-NSRunIsLocal <nightshift-dir> <run> - true when the run was worked in this clone: its private
# run folder, which Git never carries, is present. Mirrors ns_run_is_local.
function Test-NSRunIsLocal {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Run)
    $rel = (Get-NSLayoutRelativePathAt 3 'shift-log') -replace '^runs/\*/', ''
    $folder = $rel.Substring(0, $rel.LastIndexOf('/'))
    $runRel = Get-NSLayoutRunDir $NightshiftDir $Run
    if ($runRel.Length -eq 0) { return $false }
    return (Test-Path -LiteralPath (Join-NSPath (Join-NSPath $NightshiftDir ($runRel.Replace('/', [IO.Path]::DirectorySeparatorChar))) ($folder.Replace('/', [IO.Path]::DirectorySeparatorChar))) -PathType Container)
}

# Get-NSRunsLayout <workspace> - how a run folder is named: runs.layout in the rules file, one of the
# archive.layout values, `name` when unset. Mirrors ns_runs_layout.
function Get-NSRunsLayout {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $value = ''
    $file = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'rules'
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        try {
            $data = Get-Content -Raw -LiteralPath $file | ConvertFrom-Json
            $block = $data.PSObject.Properties['runs']
            if ($null -ne $block -and $null -ne $block.Value) {
                $field = $block.Value.PSObject.Properties['layout']
                if ($null -ne $field) { $value = [string]$field.Value }
            }
        }
        catch {
            $value = ''
        }
    }
    if (@('date', 'shift', 'name', 'date-name') -ccontains $value) { return $value }
    return 'name'
}

# Get-NSRunDir <workspace> <date> <shift-id> [<name>] - the folder one run lives in under runs/,
# named and claimed exactly as an archive folder is, by runs.layout. Mirrors ns_run_dir.
function Get-NSRunDir {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Date,
        [AllowEmptyString()][string]$ShiftId = '',
        [AllowEmptyString()][string]$Name = ''
    )
    $root = Join-Path (Join-Path $Workspace '.nightshift') 'runs'
    if (Test-NSReparsePoint $root) { return $null }
    try { $null = New-Item -ItemType Directory -Path $root -Force -ErrorAction Stop }
    catch { return $null }
    if ([string]::IsNullOrEmpty($ShiftId)) { $ShiftId = 'unknown' }
    # Teammates' runs of the same plan meet in one Git history, so on a site that shares its receipts
    # each run's folder carries a tag of its own.
    $tag = $(if (Test-NSSiteShares $Workspace 'receipts') { New-NSShareTag } else { '' })
    $dir = Get-NSNamedDir -Root $root -Layout (Get-NSRunsLayout $Workspace) -Date $Date -ShiftId $ShiftId -Name $Name -Tag $tag
    if ($null -eq $dir) { return $null }
    # The shift layout names the folder without claiming it; a run needs it to exist.
    if (-not (Test-Path -LiteralPath $dir) -and -not (Test-NSReparsePoint $dir)) {
        try {
            $null = New-Item -ItemType Directory -Path $dir -Force -ErrorAction Stop
            [IO.File]::WriteAllText((Join-Path $dir '.shift-id'), $ShiftId + "`n", (New-Object Text.UTF8Encoding($false)))
        }
        catch {
            return $null
        }
    }
    return $dir
}

# Get-NSNamedBase <layout> <date> <shift-id> [<name>] - the first folder name a layout gives a
# shift, before any -shift-N a taken name adds: shift-<id>, the name's slug, <date>-<slug>, or the
# date for a shift with no name (and for the shift layout without an id). Mirrors ns_named_base.
function Get-NSNamedBase {
    param(
        [AllowEmptyString()][string]$Layout = '',
        [Parameter(Mandatory = $true)][string]$Date,
        [AllowEmptyString()][string]$ShiftId = '',
        [AllowEmptyString()][string]$Name = ''
    )
    if ([string]::IsNullOrEmpty($ShiftId)) { $ShiftId = 'unknown' }
    if ($Layout -ceq 'shift' -and $ShiftId -cne 'unknown') { return ('shift-' + $ShiftId) }
    $slug = ''
    if (-not [string]::IsNullOrEmpty($Name)) { $slug = Get-NSReceiptSlug $Name }
    if ($slug -cne '') {
        if ($Layout -ceq 'name') { return $slug }
        if ($Layout -ceq 'date-name') { return ($Date + '-' + $slug) }
    }
    return $Date
}

# Get-NSNamedDir <root> <layout> <date> <shift-id> [<name>] [<tag>] - the folder under <root> one
# shift gets, by layout (date, shift, name or date-name), claimed for that shift as described above.
# A tag ends the name, as in <slug>-<tag>, so folders claimed in different clones never meet. Mirrors
# ns_named_dir.
function Get-NSNamedDir {
    param(
        [Parameter(Mandatory = $true)][string]$Root,
        [AllowEmptyString()][string]$Layout = '',
        [Parameter(Mandatory = $true)][string]$Date,
        [AllowEmptyString()][string]$ShiftId = '',
        [AllowEmptyString()][string]$Name = '',
        [AllowEmptyString()][string]$Tag = ''
    )
    $root = $Root
    $layout = $Layout
    if ([string]::IsNullOrEmpty($ShiftId)) { $ShiftId = 'unknown' }
    if ($layout -ceq 'shift' -and $ShiftId -cne 'unknown') {
        return (Join-Path $root ('shift-' + $ShiftId))
    }
    $base = Join-Path $root (Get-NSNamedBase -Layout $layout -Date $Date -ShiftId $ShiftId -Name $Name)
    if ($Tag -cne '') { $base = $base + '-' + $Tag }
    $dir = $base
    $n = 1
    while ($true) {
        if ((Test-NSReparsePoint $dir) -or ((Test-Path -LiteralPath $dir) -and -not (Test-Path -LiteralPath $dir -PathType Container))) {
            return $dir
        }
        if (-not (Test-Path -LiteralPath $dir)) {
            try {
                $null = New-Item -ItemType Directory -Path $dir -Force -ErrorAction Stop
                [IO.File]::WriteAllText((Join-Path $dir '.shift-id'), $ShiftId + "`n", (New-Object Text.UTF8Encoding($false)))
            }
            catch {
                return $null
            }
            return $dir
        }
        $owner = ''
        $record = Join-Path $dir '.shift-id'
        if ((Test-Path -LiteralPath $record -PathType Leaf) -and -not (Test-NSReparsePoint $record)) {
            $lines = @([IO.File]::ReadAllLines($record))
            if ($lines.Count -gt 0) { $owner = $lines[0] }
        }
        elseif (-not (Test-Path -LiteralPath $record) -and
            @(Get-ChildItem -LiteralPath $dir -Force -ErrorAction SilentlyContinue).Count -eq 0) {
            try {
                [IO.File]::WriteAllText($record, $ShiftId + "`n", (New-Object Text.UTF8Encoding($false)))
            }
            catch {
                return $null
            }
            $owner = $ShiftId
        }
        if ($owner -ceq $ShiftId) { return $dir }
        $n++
        $dir = $base + '-shift-' + $n
    }
}

# Get-NSArchiveGroup <workspace> <date> <shift-id> - the folder one shift files into. Once clock-out
# has claimed it, the ending marker names it and every later filing of that shift returns there,
# whatever day it runs; before that, or when the named folder is gone or is another shift's, it is
# resolved from the date, the id and the shift's name. Mirrors ns_archive_group.
function Get-NSArchiveGroup {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Date,
        [AllowEmptyString()][string]$ShiftId = ''
    )
    if ([string]::IsNullOrEmpty($ShiftId)) { $ShiftId = 'unknown' }
    $claimed = Get-NSArchiveGroupIfClaimed $Workspace $ShiftId
    if ($claimed -cne '') { return $claimed }
    $name = ''
    if ((Get-NSEndedField $Workspace 'shiftId') -ceq $ShiftId) { $name = Get-NSEndedField $Workspace 'shiftName' }
    if ([string]::IsNullOrEmpty($name)) {
        $name = Get-NSShiftName (Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list')
    }
    return (Get-NSArchiveDir -Workspace $Workspace -Date $Date -ShiftId $ShiftId -Name $name)
}

# Get-NSArchiveGroupIfClaimed <workspace> <shift-id> - the folder the ending marker names for that
# shift, only when it exists and that shift still owns it. '' otherwise.
function Get-NSArchiveGroupIfClaimed {
    param([Parameter(Mandatory = $true)][string]$Workspace, [AllowEmptyString()][string]$ShiftId = '')
    if ((Get-NSEndedField $Workspace 'shiftId') -cne $ShiftId) { return '' }
    $folder = [string](Get-NSEndedField $Workspace 'archiveFolder')
    if ($folder -ceq '' -or $folder -cmatch '[\\/]' -or $folder.StartsWith('.', [StringComparison]::Ordinal)) { return '' }
    $root = Get-NSArchiveRoot $Workspace
    if ($null -eq $root) { return '' }
    $dir = Join-Path $root $folder
    if ((Get-NSArchiveFolderOwner $dir) -ceq $ShiftId) { return $dir }
    return ''
}

# Get-NSArchiveFolderOwner <dir> - the shift a folder records in its .shift-id, or '' for a folder
# that is a reparse point or records none.
function Get-NSArchiveFolderOwner {
    param([Parameter(Mandatory = $true)][string]$Directory)
    if (-not (Test-Path -LiteralPath $Directory -PathType Container) -or (Test-NSReparsePoint $Directory)) { return '' }
    $record = Join-Path $Directory '.shift-id'
    if (-not (Test-Path -LiteralPath $record -PathType Leaf) -or (Test-NSReparsePoint $record)) { return '' }
    $lines = @([IO.File]::ReadAllLines($record))
    if ($lines.Count -eq 0) { return '' }
    return [string]$lines[0]
}

# Get-NSArchiveFolderOf <workspace> <shift-id> - the archive folder a shift with that id claimed, or
# ''. A shift without an id owns no folder anyone can find by it. Mirrors ns_archive_folder_of.
function Get-NSArchiveFolderOf {
    param([Parameter(Mandatory = $true)][string]$Workspace, [AllowEmptyString()][string]$ShiftId = '')
    if ([string]::IsNullOrEmpty($ShiftId) -or $ShiftId -ceq 'unknown' -or $ShiftId -cmatch '[^A-Za-z0-9-]') { return '' }
    $root = Get-NSArchiveRoot $Workspace
    if ($null -eq $root -or -not (Test-Path -LiteralPath $root -PathType Container)) { return '' }
    $names = @(Get-ChildItem -LiteralPath $root -Directory -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.Name })
    foreach ($name in (Sort-NSOrdinal $names)) {
        $dir = Join-Path $root $name
        if ((Get-NSArchiveFolderOwner $dir) -ceq $ShiftId) { return $dir }
    }
    return ''
}

# Find-NSArchivedShiftPolicy <workspace> <shift-id> - the shift policy filed for that shift: in the
# folder the ending marker names, then in any folder the shift claimed, at the path the policy has
# live, then under the shift-policy-<id>.json name earlier versions filed it by, anywhere under the
# archive root. '' when none is filed. Mirrors ns_archived_policy.
function Find-NSArchivedShiftPolicy {
    param([Parameter(Mandatory = $true)][string]$Workspace, [AllowEmptyString()][string]$ShiftId = '')
    if ([string]::IsNullOrEmpty($ShiftId) -or $ShiftId -ceq 'unknown' -or $ShiftId -cnotmatch '^[0-9a-f-]+$') { return '' }
    $root = $null
    try { $root = Get-NSArchiveRoot $Workspace } catch { return '' }
    if ([string]::IsNullOrEmpty($root) -or -not (Test-NSMigrationDirectory $root)) { return '' }
    foreach ($folder in @((Get-NSArchiveGroupIfClaimed $Workspace $ShiftId), (Get-NSArchiveFolderOf $Workspace $ShiftId))) {
        if ([string]::IsNullOrEmpty($folder)) { continue }
        foreach ($rel in @('run/shift-policy.json', 'shift-policy.json', ('shift-policy-' + $ShiftId + '.json'))) {
            $candidate = Join-NSPath $folder ($rel.Replace('/', [IO.Path]::DirectorySeparatorChar))
            if (Test-NSMigrationFile $candidate) { return $candidate }
        }
    }
    $name = 'shift-policy-' + $ShiftId + '.json'
    $found = New-Object Collections.Generic.List[string]
    $pending = New-Object Collections.Generic.Queue[string]
    $pending.Enqueue($root)
    while ($pending.Count -gt 0) {
        $dir = $pending.Dequeue()
        foreach ($entry in (Get-NSMigrationChildren $dir)) {
            $path = Join-NSPath $dir $entry
            if (Test-NSMigrationDirectory $path) { $pending.Enqueue($path); continue }
            if ($entry -ceq $name -and (Test-NSMigrationFile $path)) { $found.Add($path) }
        }
    }
    if ($found.Count -eq 0) { return '' }
    return (Sort-NSOrdinal $found.ToArray())[0]
}

# Split-NSArchiveRecords <text> - the text as awk reads it: one record per line, a CR it carries
# kept, and a final line with no newline still a record.
function Split-NSArchiveRecords {
    param([AllowEmptyString()][string]$Text)
    if ($Text.Length -eq 0) { return , @() }
    $parts = $Text.Split([char]"`n")
    if ($Text.EndsWith("`n", [StringComparison]::Ordinal)) { $parts = $parts[0..($parts.Length - 2)] }
    return , $parts
}

# Get-NSArchiveRelocated <text> <filed> <group> <ns> - the text with its relative links repointed
# for where <filed> sits inside the archive folder <group>: a link to a record filed in <group>
# stays a sibling link, one to a record that stayed live climbs back to it. Mirrors
# ns_archive_relocate.
function Get-NSArchiveRelocated {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text,
        [Parameter(Mandatory = $true)][string]$Filed,
        [Parameter(Mandatory = $true)][string]$Group,
        [Parameter(Mandatory = $true)][string]$Ns
    )
    $seps = [char[]]@('/', '\')
    $groupPath = $Group.TrimEnd($seps)
    $nsPath = $Ns.TrimEnd($seps)
    if (-not ($Filed.StartsWith($groupPath + '/', [StringComparison]::Ordinal) -or
            $Filed.StartsWith($groupPath + '\', [StringComparison]::Ordinal))) {
        throw 'the filed path is outside its archive folder'
    }
    $rel = $Filed.Substring($groupPath.Length).TrimStart($seps).Replace('\', '/')
    $from = ''
    if ($rel.Contains('/')) { $from = $rel.Substring(0, $rel.LastIndexOf('/')) }
    $relative = ([IO.Path]::GetDirectoryName($Filed)).Substring($nsPath.Length).Trim($seps)
    $back = ''
    foreach ($component in ($relative -split '[\\/]')) {
        if (-not [string]::IsNullOrEmpty($component)) { $back = $back + '../' }
    }
    $archived = New-Object Collections.Generic.List[string]
    if (Test-Path -LiteralPath $groupPath -PathType Container) {
        $groupFull = (Get-Item -LiteralPath $groupPath -Force).FullName.TrimEnd($seps)
        foreach ($file in @(Get-ChildItem -LiteralPath $groupPath -File -Recurse -Force -ErrorAction SilentlyContinue)) {
            if ($file.Name.StartsWith('.', [StringComparison]::Ordinal)) { continue }
            if ($file.Name.EndsWith('.original.md', [StringComparison]::Ordinal)) { continue }
            $archived.Add($file.FullName.Substring($groupFull.Length).TrimStart($seps).Replace('\', '/'))
        }
    }
    return (Convert-NSReportLinks -Text $Text -Archived $archived.ToArray() -Back $back -Dir $from)
}

# Get-NSArchiveMissingBlocks <filed> <chunk> - each entry of <chunk> that <filed> does not already
# hold, as whole lines, each followed by a newline. An entry is a top-level `- ` line with the lines
# under it, its `Default:` and `Rollback:` lines included; trailing blank lines are not part of it.
# '' when every entry is already filed; given '', every entry. Mirrors _ns_archive_missing_blocks.
function Get-NSArchiveMissingBlocks {
    param([AllowEmptyString()][string]$Filed, [AllowEmptyString()][string]$Chunk)
    $have = New-Object Text.StringBuilder
    $null = $have.Append("`n")
    foreach ($line in (Split-NSArchiveRecords $Filed)) { $null = $have.Append($line.TrimEnd([char]"`r")).Append("`n") }
    $haveText = $have.ToString()
    $out = New-Object Text.StringBuilder
    $buf = ''
    $flush = {
        if ($buf -ne '') {
            $block = $buf.TrimEnd([char]"`n")
            if (-not $haveText.Contains("`n" + $block + "`n")) { $null = $out.Append($block).Append("`n") }
        }
    }
    foreach ($raw in (Split-NSArchiveRecords $Chunk)) {
        $line = $raw.TrimEnd([char]"`r")
        if ($buf -ne '' -and $line -cmatch '^ *(- )?(\*\*)?(Default|Rollback):') { $buf = $buf + $line + "`n"; continue }
        if ($line.StartsWith('- ', [StringComparison]::Ordinal)) { . $flush; $buf = $line + "`n"; continue }
        if ($buf -ne '') { $buf = $buf + $line + "`n" }
    }
    . $flush
    return $out.ToString()
}

# Get-NSArchivePunchItems <closed|ticked|open|rest|one|without> <text> [id] - the punch list read by
# item. `closed` is the list less its open items, `ticked` only the ticked items, each with the
# lines under it, and `open` the list less its ticked and stopped items. `rest` keeps the contract,
# the ticked items and the stopped items, and drops the open ones. `one` is the item whose id is
# given, with the lines under it, up to the next top-level box or heading. `without` is the list
# less that item. Mirrors _ns_archive_items.
function Get-NSArchivePunchItems {
    param(
        [Parameter(Mandatory = $true)][string]$Mode,
        [AllowEmptyString()][string]$Text,
        [AllowEmptyString()][string]$Id = ''
    )
    $head = ($Mode -ceq 'closed' -or $Mode -ceq 'open' -or $Mode -ceq 'rest' -or $Mode -ceq 'without')
    $out = New-Object Text.StringBuilder
    $items = $false; $done = $false; $take = $false; $blanks = ''; $got = $false
    foreach ($raw in (Split-NSArchiveRecords $Text)) {
        $line = $raw.TrimEnd([char]"`r")
        $record = $raw + "`n"
        if (-not $items) {
            if ($head) { $null = $out.Append($record) }
            if ($line -cmatch '^## Items\s*$') { $items = $true }
            continue
        }
        if ($done) { if ($head) { $null = $out.Append($record) }; continue }
        if ($line -cmatch '^## ') {
            if ($head) { $null = $out.Append($blanks).Append($record) }
            $blanks = ''; $done = $true; continue
        }
        if ($line -ceq '') { $blanks = $blanks + $record; continue }
        if ($line -cmatch '^- \[[ xX-]\]') {
            if ($Mode -ceq 'open') { $take = ($line -cmatch '^- \[ \]') }
            elseif ($Mode -ceq 'rest') { $take = ($line -cmatch '^- \[[xX]\]' -or $line -cmatch '^- \[-]') }
            elseif ($Mode -ceq 'one') {
                $take = (-not $got) -and ($Id.Length -gt 0) -and ($line -cmatch ('<!--[ \t]*id:[ \t]*' + [regex]::Escape($Id) + '[ \t]*-->'))
                if ($take) { $got = $true }
            }
            elseif ($Mode -ceq 'without') {
                $hit = ($Id.Length -gt 0) -and ($line -cmatch ('<!--[ \t]*id:[ \t]*' + [regex]::Escape($Id) + '[ \t]*-->'))
                $take = -not $hit
            }
            else { $take = ($line -cmatch '^- \[[xX]\]') }
            if ($take) { if ($head) { $null = $out.Append($blanks) }; $null = $out.Append($record) }
            $blanks = ''; continue
        }
        if ($line -cmatch '^\s') {
            if ($take) { $null = $out.Append($blanks).Append($record) }
            $blanks = ''; continue
        }
        $take = $false
        if ($head) { $null = $out.Append($blanks).Append($record) }
        $blanks = ''
    }
    if ($head) { $null = $out.Append($blanks) }
    return $out.ToString()
}

# Add-NSArchivePunchItems <filed> <items> - <filed> with <items> added at the end of its `## Items`
# section. Mirrors _ns_archive_insert_items.
function Add-NSArchivePunchItems {
    param([AllowEmptyString()][string]$Filed, [AllowEmptyString()][string]$Items)
    $out = New-Object Text.StringBuilder
    $inItems = $false; $added = $false; $blanks = ''
    foreach ($raw in (Split-NSArchiveRecords $Filed)) {
        $line = $raw.TrimEnd([char]"`r")
        $record = $raw + "`n"
        if (-not $inItems) {
            $null = $out.Append($record)
            if ($line -cmatch '^## Items\s*$') { $inItems = $true }
            continue
        }
        if ($added) { $null = $out.Append($record); continue }
        if ($line -cmatch '^## ') {
            $null = $out.Append($Items); $added = $true
            $null = $out.Append($blanks).Append($record); $blanks = ''; continue
        }
        if ($line -ceq '') { $blanks = $blanks + $record; continue }
        $null = $out.Append($blanks).Append($record); $blanks = ''
    }
    if (-not $added) { $null = $out.Append($Items) }
    $null = $out.Append($blanks)
    return $out.ToString()
}

# Get-NSArchiveContract <text> - the text down to and including its `## Items` heading.
function Get-NSArchiveContract {
    param([AllowEmptyString()][string]$Text)
    $lines = New-Object Collections.Generic.List[string]
    foreach ($raw in (Split-NSArchiveRecords $Text)) {
        $lines.Add($raw)
        if ($raw -cmatch '^## Items\s*\r?$') { break }
    }
    return (($lines.ToArray() -join "`n").TrimEnd([char]"`n"))
}

# Get-NSArchiveReviewHeading <text> - a review file's heading, down to its `---` rule, or down to its
# first entry when it has none, without the blank lines that follow it.
function Get-NSArchiveReviewHeading {
    param([AllowEmptyString()][string]$Text)
    $head = ''; $blanks = ''
    foreach ($raw in (Split-NSArchiveRecords $Text)) {
        $line = $raw.TrimEnd([char]"`r")
        if ($line -cmatch '^--- *$') { return ($head + $blanks + $raw + "`n") }
        if ($line.StartsWith('- ', [StringComparison]::Ordinal)) { break }
        if ($line -ceq '') { $blanks = $blanks + $raw + "`n"; continue }
        $head = $head + $blanks + $raw + "`n"; $blanks = ''
    }
    return $head
}

# Test-NSArchiveSame <source> <filed> [<group> <ns>] - true when the filed copy is this record: the
# same bytes, or, given its archive folder, the source with its links repointed for the archive.
function Test-NSArchiveSame {
    param(
        [Parameter(Mandatory = $true)][string]$Source, [Parameter(Mandatory = $true)][string]$Filed,
        [string]$Group = '', [string]$Ns = ''
    )
    if (-not (Test-Path -LiteralPath $Source -PathType Leaf) -or -not (Test-Path -LiteralPath $Filed -PathType Leaf)) { return $false }
    if (Test-NSSameFileBytes $Source $Filed) { return $true }
    if ([string]::IsNullOrEmpty($Group) -or [string]::IsNullOrEmpty($Ns)) { return $false }
    try {
        $view = Get-NSArchiveRelocated ([IO.File]::ReadAllText($Source)) $Filed $Group $Ns
    }
    catch { return $false }
    return ($view -ceq [IO.File]::ReadAllText($Filed))
}

# Test-NSSameFileBytes <a> <b> - true when both files hold exactly the same bytes.
function Test-NSSameFileBytes {
    param([Parameter(Mandatory = $true)][string]$A, [Parameter(Mandatory = $true)][string]$B)
    $left = [IO.File]::ReadAllBytes($A)
    $right = [IO.File]::ReadAllBytes($B)
    if ($left.Length -ne $right.Length) { return $false }
    for ($i = 0; $i -lt $left.Length; $i++) {
        if ($left[$i] -ne $right[$i]) { return $false }
    }
    return $true
}

# Save-NSArchivePunchList <workspace> <folder> <shift-id> <date> - file the ended shift's ticked
# items into its folder, at the path the list has live, then take them out of the live list. The
# filed list is the contract and the ticked items. Open items, and a stopped item, stay live with
# the contract, and only there. When nothing is open or stopped, the contract is filed with the
# items and the live list is removed. A later filing of the same shift adds the items ticked since.
# Returns Status 0 (Path '' when an open list has no ticked item), 2 when it could not write
# (Reason says why), or 3 when a list with a different contract is already filed there; the live
# list is then left as it is. Mirrors ns_archive_punch_list.
function Save-NSArchivePunchList {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Folder,
        [AllowEmptyString()][string]$ShiftId = '', [Parameter(Mandatory = $true)][string]$Date
    )
    $ns = Join-Path $Workspace '.nightshift'
    $live = Get-NSLayoutPath $ns 'punch-list'
    $none = [pscustomobject]@{ Status = 0; Path = ''; Reason = '' }
    if (-not (Test-Path -LiteralPath $live -PathType Leaf) -or (Test-NSReparsePoint $live)) { return $none }
    $counts = Get-NSBoxCounts $live
    if (-not $counts.Readable) { return [pscustomobject]@{ Status = 2; Path = ''; Reason = 'the punch list could not be read' } }
    $section = @(Get-NSPunchItemsSection $live)
    $ticked = @($section | Where-Object { $_ -cmatch '^- \[[xX]\]' }).Count
    # An open list with nothing ticked stays live, unfiled. A finished list still files its contract.
    if ($ticked -eq 0 -and ($counts.Open -gt 0 -or $counts.Stopped -gt 0)) { return $none }
    $dest = Join-NSPath $Folder ((Get-NSLayoutRelativePath $ns 'punch-list').Replace('/', [IO.Path]::DirectorySeparatorChar))
    if (-not (Test-NSArchiveDest $dest)) { return [pscustomobject]@{ Status = 2; Path = ''; Reason = 'a link or a directory is in the way' } }
    try {
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $dest) -Force -ErrorAction Stop
        $utf8 = New-Object Text.UTF8Encoding($false)
        $liveText = [IO.File]::ReadAllText($live)
        # The ticked items as they read from where they are filed: the check that they all landed.
        $chunk = Get-NSArchiveRelocated (Get-NSArchivePunchItems 'ticked' $liveText) $dest $Folder $ns
        $view = Get-NSArchiveRelocated (Get-NSArchivePunchItems 'closed' $liveText) $dest $Folder $ns
        if (Test-Path -LiteralPath $dest -PathType Leaf) {
            $filedText = [IO.File]::ReadAllText($dest)
            # Only this shift's list takes more items: the contract filed there must be the live one.
            if ((Get-NSArchiveContract $view) -cne (Get-NSArchiveContract $filedText)) {
                return [pscustomobject]@{ Status = 3; Path = ''; Reason = '' }
            }
            $missing = Get-NSArchiveMissingBlocks $filedText $chunk
            if ($missing -ne '') { [IO.File]::WriteAllText($dest, (Add-NSArchivePunchItems $filedText $missing), $utf8) }
        }
        else {
            [IO.File]::WriteAllText($dest, $view, $utf8)
        }
        # Nothing leaves the live list until every ticked item reads back from the filed one.
        if ((Get-NSArchiveMissingBlocks ([IO.File]::ReadAllText($dest)) $chunk) -ne '') {
            return [pscustomobject]@{ Status = 2; Path = ''; Reason = 'the filed list does not hold every ticked item' }
        }
        # Nothing open and nothing stopped: the contract was filed with the items and does not stay live.
        if ($counts.Open -eq 0 -and $counts.Stopped -eq 0) {
            Remove-Item -LiteralPath $live -Force
            return [pscustomobject]@{ Status = 0; Path = $dest; Reason = '' }
        }
        if ($ticked -gt 0) {
            $text = [IO.File]::ReadAllText($live)
            # Each line as awk reads it: its text, with a CR it carries, and always written back with LF.
            $lines = New-Object Collections.Generic.List[string]
            foreach ($piece in [regex]::Split($text, '(?<=\n)')) {
                if ($piece.Length -eq 0) { continue }
                $lines.Add($piece.TrimEnd([char]"`n"))
            }
            $rest = New-Object Text.StringBuilder
            $items = $false; $done = $false; $drop = $false
            $restBlanks = New-Object Text.StringBuilder
            foreach ($raw in $lines) {
                $line = $raw.TrimEnd([char]"`r")
                $out = $raw + "`n"
                if (-not $items) {
                    $null = $rest.Append($out)
                    if ($line -cmatch '^## Items[ \t]*$') { $items = $true }
                    continue
                }
                if ($done) { $null = $rest.Append($out); continue }
                if ($line -cmatch '^## ') {
                    $done = $true
                    $null = $rest.Append($restBlanks.ToString()).Append($out)
                    $null = $restBlanks.Clear()
                    continue
                }
                if ($line.Length -eq 0) { $null = $restBlanks.Append($out); continue }
                if ($line -cmatch '^- \[[xX]\]') {
                    $drop = $true
                    $null = $restBlanks.Clear()
                    continue
                }
                if ($line -cmatch '^[ \t]') {
                    if (-not $drop) { $null = $rest.Append($restBlanks.ToString()).Append($out) }
                    $null = $restBlanks.Clear()
                    continue
                }
                $drop = $false
                $null = $rest.Append($restBlanks.ToString()).Append($out)
                $null = $restBlanks.Clear()
            }
            if (-not $drop) { $null = $rest.Append($restBlanks.ToString()) }
            $tmpLive = $live + '.tmp.' + [guid]::NewGuid().ToString('N')
            [IO.File]::WriteAllText($tmpLive, $rest.ToString(), $utf8)
            Move-Item -LiteralPath $tmpLive -Destination $live -Force
        }
    }
    catch {
        return [pscustomobject]@{ Status = 2; Path = ''; Reason = $_.Exception.Message }
    }
    return [pscustomobject]@{ Status = 0; Path = $dest; Reason = '' }
}

# Save-NSArchiveJournal <workspace> <folder> - move the shift log into the folder at the path it has
# live and start the live one again under the same heading. A journal already filed there keeps
# every line and gains the ones written since, so a shift filed twice loses nothing. Returns the
# filed path, or '' when the log holds no line past its heading. Throws when it cannot write.
# Mirrors ns_archive_file_journal.
function Save-NSArchiveJournal {
    param([Parameter(Mandatory = $true)][string]$Workspace, [Parameter(Mandatory = $true)][string]$Folder)
    $ns = Join-Path $Workspace '.nightshift'
    $live = Get-NSLayoutPath $ns 'shift-log'
    if (-not (Test-Path -LiteralPath $live -PathType Leaf) -or (Test-NSReparsePoint $live)) { return '' }
    $lines = @([IO.File]::ReadAllLines($live))
    $head = '# Shift Log'
    if ($lines.Count -gt 0 -and $lines[0].TrimEnd([char]"`r").StartsWith('# ', [StringComparison]::Ordinal)) {
        $head = $lines[0].TrimEnd([char]"`r")
    }
    $body = New-Object Collections.Generic.List[string]
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($i -eq 0 -and $lines[0] -ceq $head) { continue }
        $body.Add($lines[$i])
    }
    if (@($body | Where-Object { $_ -cmatch '[^ \t]' }).Count -eq 0) { return '' }
    $dest = Join-NSPath $Folder ((Get-NSLayoutRelativePath $ns 'shift-log').Replace('/', [IO.Path]::DirectorySeparatorChar))
    if (-not (Test-NSArchiveDest $dest)) { throw "refuse to write through $dest" }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $dest) -Force -ErrorAction Stop
    $utf8 = New-Object Text.UTF8Encoding($false)
    if (Test-Path -LiteralPath $dest -PathType Leaf) {
        [IO.File]::AppendAllText($dest, (($body -join "`n") + "`n"), $utf8)
    }
    else {
        Copy-Item -LiteralPath $live -Destination $dest -Force -ErrorAction Stop
    }
    [IO.File]::WriteAllText($live, $head + "`n", $utf8)
    return $dest
}

# Test-NSArchiveDest <path> - true when one file may be written at that exact path. A directory
# containment check says nothing about the leaf: a reparse point left where a receipt is about to
# land would still carry its bytes somewhere else.
function Test-NSArchiveDest {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (Test-NSReparsePoint $Path) { return $false }
    if (-not (Test-Path -LiteralPath $Path)) { return $true }
    return (Test-Path -LiteralPath $Path -PathType Leaf)
}

# Test-NSArchiveAutomatic <workspace> - true when the owner asked for filing at clock-out.
# Filing is a copy; it never implies deleting anything.
function Test-NSArchiveAutomatic {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    return ([string](Get-NSPolicyGroupSetting $Workspace 'archive.automatic')['value'] -ceq 'True')
}

# The dispositions Archive files. An inbox entry that carries one after a middle-dot separator
# is closed; one without is open and waits for the owner. The morning receipt reads the
# same list, the parking-lot and snag-log templates name it, and lib/state.sh
# NS_REVIEW_DISPOSITIONS is the POSIX copy.
$script:NSReviewDispositions = 'fixed|ignored|answered|rejected-because|accepted-tradeoff'

# The words that close a plan-record entry. Mirrors NS_PLAN_RECORD_CLOSED in lib/plan-room.sh.
$script:NSPlanRecordClosed = 'captured|dropped'

function Test-NSReviewHandled {
    param([AllowEmptyString()][string]$Text, [string]$Dispositions = $script:NSReviewDispositions)
    if ([string]::IsNullOrEmpty($Text)) { return $false }
    # `*` files every entry. A finished run keeps nothing live.
    if ($Dispositions -ceq '*') { return -not [string]::IsNullOrWhiteSpace($Text) }
    # A line break and the indentation after it read as one space, so a disposition that starts the
    # next wrapped line still follows its separator.
    $joined = $Text -replace '[ \t]*\r?\n[ \t]*', ' '
    return [bool]($joined -imatch (' \u00B7 (' + $Dispositions + ')'))
}

# Get-NSInboxBlocks <lines> - a parking lot or snag log read entry by entry, the way
# lib/inbox-entries.awk reads it. An entry is a top-level `- ` bullet with its wrapped lines, its
# indented lines and any Default: or Rollback: line, blank lines between them included; an
# unindented line after a blank line ends it, and so does a heading, a `---` rule, a Filed:
# pointer or the (empty) placeholder. Any other text is a paragraph, which Archive never files.
# Each block is Kind entry, paragraph or line, the 1-based number of its first line, and its
# lines as written.
function Get-NSInboxBlocks {
    param([AllowEmptyCollection()][string[]]$Lines)
    $blocks = New-Object Collections.Generic.List[object]
    $entry = $null
    $paragraph = $null
    $blank = $false
    for ($i = 0; $i -lt $Lines.Length; $i++) {
        $line = $Lines[$i]
        $text = ($line -creplace '[\x00-\x1f\x7f]', ' ').TrimEnd(' ')
        if ($text.Length -eq 0) {
            $paragraph = $null
            if ($null -ne $entry) { $entry.Lines.Add($line); $blank = $true; continue }
        }
        elseif ($text -cmatch '^--- *$' -or $text -cmatch '^#' -or $text -cmatch '^(- )?Filed:' -or
            $text -cmatch '^\(empty') {
            $entry = $null
            $paragraph = $null
        }
        elseif ($null -ne $entry -and $text -cmatch '^ *(- )?(\*\*)?(Default|Rollback):') {
            $entry.Lines.Add($line)
            $blank = $false
            continue
        }
        elseif ($text.StartsWith('- ', [StringComparison]::Ordinal)) {
            $entry = [pscustomobject]@{ Kind = 'entry'; Line = $i + 1; Lines = (New-Object Collections.Generic.List[string]) }
            $entry.Lines.Add($line)
            $blocks.Add($entry)
            $paragraph = $null
            $blank = $false
            continue
        }
        elseif ($null -ne $entry -and (-not $blank -or $text.StartsWith(' ', [StringComparison]::Ordinal))) {
            $entry.Lines.Add($line)
            $blank = $false
            continue
        }
        else {
            $entry = $null
            $blank = $false
            if ($null -eq $paragraph) {
                $paragraph = [pscustomobject]@{ Kind = 'paragraph'; Line = $i + 1; Lines = (New-Object Collections.Generic.List[string]) }
                $blocks.Add($paragraph)
            }
            $paragraph.Lines.Add($line)
            continue
        }
        $single = [pscustomobject]@{ Kind = 'line'; Line = $i + 1; Lines = (New-Object Collections.Generic.List[string]) }
        $single.Lines.Add($line)
        $blocks.Add($single)
    }
    return , $blocks.ToArray()
}

# Get-NSInboxKeys <nightshift-dir> <parking-lot|snag-log> - the key of every entry below the first
# --- rule, or anywhere in a file that has none. The key is the entry's first line without the
# leading "- ", cut at the first middle-dot separator, with surrounding spaces trimmed.
function Get-NSInboxKeys {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Kind)
    $keys = New-Object Collections.Generic.List[string]
    if ($Kind -ceq 'parking-lot') { $path = Get-NSParkingEntries $NightshiftDir }
    else { $path = Get-NSLayoutPath $NightshiftDir $Kind }
    if ([string]::IsNullOrEmpty($path) -or (Test-NSReparsePoint $path) -or -not (Test-Path -LiteralPath $path -PathType Leaf)) { return , $keys.ToArray() }
    $lines = @([IO.File]::ReadAllLines($path, $script:NSUtf8NoBom))
    $rule = 0
    for ($i = 0; $i -lt $lines.Length; $i++) {
        if ((($lines[$i] -creplace '[\x00-\x1f\x7f]', ' ').TrimEnd(' ')) -cmatch '^--- *$') { $rule = $i + 1; break }
    }
    $dot = ' ' + [string][char]0x00B7 + ' '
    $seen = @{}
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($block.Kind -cne 'entry' -or ($rule -gt 0 -and $block.Line -le $rule)) { continue }
        $first = ($block.Lines[0] -creplace '[\x00-\x1f\x7f]', ' ').TrimEnd(' ')
        if ($first.StartsWith('- ', [StringComparison]::Ordinal)) { $first = $first.Substring(2) }
        $at = $first.IndexOf($dot, [StringComparison]::Ordinal)
        if ($at -ge 0) { $first = $first.Substring(0, $at) }
        $first = $first.Trim()
        if ($first.Length -eq 0 -or $seen.ContainsKey($first)) { continue }
        $seen[$first] = $true
        $keys.Add($first)
    }
    return , $keys.ToArray()
}

# Get-NSInboxStrays <path> - the first line of each paragraph below the first `---` rule of a
# parking lot or snag log, or anywhere in a file that has none: text that is not a `- ` bullet,
# which Archive never files. Each is Line and Text.
function Get-NSInboxStrays {
    param([Parameter(Mandatory = $true)][string]$Path)
    $strays = New-Object Collections.Generic.List[object]
    if ((Test-NSReparsePoint $Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { return , $strays.ToArray() }
    $lines = [IO.File]::ReadAllLines($Path, $script:NSUtf8NoBom)
    $rule = 0
    for ($i = 0; $i -lt $lines.Length; $i++) {
        if ((($lines[$i] -creplace '[\x00-\x1f\x7f]', ' ').TrimEnd(' ')) -cmatch '^--- *$') { $rule = $i + 1; break }
    }
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($block.Kind -cne 'paragraph' -or $block.Line -le $rule) { continue }
        $text = ($block.Lines[0] -creplace '[\x00-\x1f\x7f]', ' ').TrimEnd(' ')
        $strays.Add([pscustomobject]@{ Line = $block.Line; Text = $text })
    }
    return , $strays.ToArray()
}

# Get-NSArchiveReviewLabel <folder-name> <shift-id> <layout> - what a Filed pointer is labelled: the
# shift id in the shift layout, the folder's own name otherwise (`2026-09-09`, `2026-09-09-shift-2`,
# `2026-09-09-archive-follow-ups`), so two shifts on one day are told apart.
function Get-NSArchiveReviewLabel {
    param([string]$Date, [AllowEmptyString()][string]$ShiftId, [AllowEmptyString()][string]$Layout)
    if ($Layout -ceq 'shift' -and -not [string]::IsNullOrEmpty($ShiftId) -and $ShiftId -cne 'unknown') {
        return $ShiftId
    }
    return $Date
}

function Get-NSArchivePointerLine {
    param([Parameter(Mandatory = $true)][string]$Label, [Parameter(Mandatory = $true)][string]$RelPath)
    return ('Filed: [' + $Label + '](' + $RelPath + ')')
}

# Move-NSAnsweredDecisions <ns> <folder> - move every answered decision file into the shift's folder, at
# the path it has live. An open one stays. Mirrors _ns_archive_answered.
function Move-NSAnsweredDecisions {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Folder)
    if (-not (Test-NSLayoutKey $NightshiftDir 'parked')) { return }
    $dir = Get-NSLayoutPath $NightshiftDir 'parked'
    $to = Join-NSPath $Folder ((Get-NSLayoutRelativePath $NightshiftDir 'parked').Replace('/', [IO.Path]::DirectorySeparatorChar))
    foreach ($file in @(Get-ChildItem -LiteralPath $dir -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if (@('', 'open') -ccontains [string](Get-NSRecordHeaderField $file.FullName 'status')) { continue }
        $dest = Join-Path $to $file.Name
        if (-not (Test-NSArchiveDest $dest)) { throw 'refuse to write through a symlink archive path' }
        if (Test-Path -LiteralPath $dest) { continue }
        $null = New-Item -ItemType Directory -Path $to -Force
        Move-Item -LiteralPath $file.FullName -Destination $dest
    }
}

# Move-NSOpenDecisions <ns> - move each unanswered decision file, unchanged, into the project
# inbox. A file already there with the same bytes is dropped from the run; a different file is
# left in the run and named. Mirrors ns_carry_open_decisions.
function Move-NSOpenDecisions {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if (-not (Test-NSLayoutKey $NightshiftDir 'parked')) { return }
    if (-not (Test-NSLayoutKey $NightshiftDir 'project-decisions')) { return }
    $src = Get-NSLayoutPath $NightshiftDir 'parked'
    if ((Test-NSReparsePoint $src) -or -not (Test-Path -LiteralPath $src -PathType Container)) { return }
    $destDir = Get-NSLayoutPath $NightshiftDir 'project-decisions'
    if (Test-NSReparsePoint $destDir) { throw 'inbox/decisions is a symlink' }
    $made = $false
    foreach ($file in @(Get-ChildItem -LiteralPath $src -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if (Test-NSRecordNotice $file.FullName) { continue }
        $status = [string](Get-NSRecordHeaderField $file.FullName 'status')
        if (@('', 'open') -notcontains $status) { continue }
        $target = Join-Path $destDir $file.Name
        $rel = $file.FullName.Substring($NightshiftDir.TrimEnd('\', '/').Length + 1).Replace('\', '/')
        if (Test-Path -LiteralPath $target) {
            if (Test-NSReparsePoint $target) {
                [Console]::Error.WriteLine("archive-receipts: kept ${rel}: inbox/decisions/$($file.Name) is a symlink")
                continue
            }
            $same = $false
            if (Test-Path -LiteralPath $target -PathType Leaf) {
                $left = [IO.File]::ReadAllBytes($file.FullName)
                $right = [IO.File]::ReadAllBytes($target)
                if ($left.Length -eq $right.Length) {
                    $same = $true
                    for ($i = 0; $i -lt $left.Length; $i++) {
                        if ($left[$i] -ne $right[$i]) { $same = $false; break }
                    }
                }
            }
            if ($same) { Remove-Item -LiteralPath $file.FullName -Force }
            else { [Console]::Error.WriteLine("archive-receipts: kept ${rel}: inbox/decisions/$($file.Name) already holds a different file") }
            continue
        }
        if (-not $made) {
            $null = New-Item -ItemType Directory -Path $destDir -Force
            $made = $true
        }
        Move-Item -LiteralPath $file.FullName -Destination $target
    }
}

# Move-NSOpenSnagEntries <ns> - move each open snag entry onto the project snag log and take it
# out of the run's log. Handled entries stay. Mirrors ns_carry_open_snags.
function Move-NSOpenSnagEntries {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir)
    if (-not (Test-NSLayoutKey $NightshiftDir 'snag-log')) { return }
    if (-not (Test-NSLayoutKey $NightshiftDir 'project-snag-log')) { return }
    $live = Get-NSLayoutPath $NightshiftDir 'snag-log'
    if ((Test-NSReparsePoint $live) -or -not (Test-Path -LiteralPath $live -PathType Leaf)) { return }
    $dest = Get-NSLayoutPath $NightshiftDir 'project-snag-log'
    if (Test-NSReparsePoint $dest) { throw 'inbox/snag-log.md is a symlink' }
    $parent = Split-Path -Parent $dest
    if (-not [string]::IsNullOrEmpty($parent) -and (Test-NSReparsePoint $parent)) { throw 'inbox is a symlink' }
    $lines = @([IO.File]::ReadAllLines($live, $script:NSUtf8NoBom))
    $drop = @{}
    $openBlocks = New-Object Collections.Generic.List[object]
    # The comma return is one array. Wrapping it again makes foreach see that array as a single
    # value, so none of the entries are lifted.
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($null -eq $block -or $block.Kind -cne 'entry') { continue }
        $text = [string]::Join("`n", $block.Lines)
        if (Test-NSReviewHandled $text) { continue }
        $openBlocks.Add($block)
        for ($i = 0; $i -lt $block.Lines.Count; $i++) { $drop[($block.Line + $i)] = $true }
    }
    if ($openBlocks.Count -eq 0) { return }
    if (-not [string]::IsNullOrEmpty($parent) -and -not (Test-Path -LiteralPath $parent -PathType Container)) {
        $null = New-Item -ItemType Directory -Path $parent -Force
    }
    $have = New-Object 'Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    $existing = @()
    $destNew = -not (Test-Path -LiteralPath $dest -PathType Leaf)
    if (-not $destNew) {
        $existing = @([IO.File]::ReadAllLines($dest, $script:NSUtf8NoBom))
        foreach ($line in $existing) { [void]$have.Add([string]$line) }
    }
    $append = New-Object Collections.Generic.List[string]
    foreach ($block in $openBlocks) {
        $first = [string]$block.Lines[0]
        if ($have.Contains($first)) { continue }
        if ($append.Count -gt 0 -and $append[$append.Count - 1] -cne '') { $append.Add('') }
        foreach ($line in $block.Lines) { $append.Add([string]$line) }
        [void]$have.Add($first)
    }
    if ($destNew) {
        $written = New-Object Collections.Generic.List[string]
        foreach ($line in @('# Snag Log', '', '---', '')) { $written.Add($line) }
        foreach ($line in $append) { $written.Add($line) }
        [IO.File]::WriteAllLines($dest, $written.ToArray(), $script:NSUtf8NoBom)
    }
    elseif ($append.Count -gt 0) {
        $written = New-Object Collections.Generic.List[string]
        foreach ($line in $existing) { $written.Add([string]$line) }
        if ($written.Count -eq 0 -or $written[$written.Count - 1] -cne '') { $written.Add('') }
        foreach ($line in $append) { $written.Add($line) }
        [IO.File]::WriteAllLines($dest, $written.ToArray(), $script:NSUtf8NoBom)
    }
    $kept = New-Object Collections.Generic.List[string]
    for ($i = 0; $i -lt $lines.Length; $i++) {
        if ($drop.ContainsKey($i + 1)) { continue }
        $kept.Add([string]$lines[$i])
    }
    [IO.File]::WriteAllLines($live, $kept.ToArray(), $script:NSUtf8NoBom)
}

# Test-NSArchiveLiveStub <path> - true when nothing of the owner's is left in the page: no entry,
# and no paragraph below its rule (anywhere, when it has none). Headings, the template's text above
# the rule, --- lines, Filed: pointers and (empty) markers are not the owner's. Mirrors
# ns_archive_page_stub.
function Test-NSArchiveLiveStub {
    param([string]$Path)
    if ([string]::IsNullOrEmpty($Path) -or (Test-NSReparsePoint $Path) -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $false }
    $lines = [IO.File]::ReadAllLines($Path)
    $rule = 0
    for ($i = 0; $i -lt $lines.Length; $i++) {
        if ((($lines[$i] -creplace '[\x00-\x1f\x7f]', ' ').TrimEnd(' ')) -cmatch '^--- *$') { $rule = $i + 1; break }
    }
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($block.Kind -cne 'entry' -and $block.Kind -cne 'paragraph') { continue }
        if ($rule -gt 0 -and $block.Line -le $rule) { continue }
        return $false
    }
    return $true
}

# Save-NSArchiveReviewSource <workspace> <parking-lot|snag-log|plan-record> <folder> <label> [-AllEntries] -
# file the handled entries of the live review file into the shift's folder, at the path it has live,
# then take them out of the live file and leave one pointer to the filed copy, written relative to
# the live file. Entries still open stay live, and only there: they wait for the owner. -AllEntries
# files every entry and removes the live file; a finished run keeps neither an open snag nor an
# unanswered decision. A page with no entry left is removed only when it is a stub. A paragraph a
# person wrote stays. A file with no handled entry files nothing. A later filing of the same shift
# adds the entries handled since. Returns 0; throws when filing fails. Mirrors ns_archive_file_review_source.
function Save-NSArchiveReviewSource {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Key,
        [Parameter(Mandatory = $true)][string]$Folder,
        [Parameter(Mandatory = $true)][string]$Label,
        [switch]$AllEntries
    )
    $ns = Join-Path $Workspace '.nightshift'
    $live = Get-NSLayoutPath $ns $Key
    if ($Key -ceq 'parking-lot') { Move-NSAnsweredDecisions $ns $Folder }
    if (-not (Test-Path -LiteralPath $live -PathType Leaf) -or (Test-NSReparsePoint $live)) { return 0 }
    $lines = [IO.File]::ReadAllLines($live)
    if (@($lines | Where-Object { $_.StartsWith('- ', [StringComparison]::Ordinal) -and -not $_.StartsWith('- Filed:', [StringComparison]::Ordinal) }).Count -eq 0) {
        if ($AllEntries -and $Key -cne 'plan-record' -and (Test-NSArchiveLiveStub $live)) {
            Remove-Item -LiteralPath $live -Force
        }
        return 0
    }
    $dest = Join-NSPath $Folder ((Get-NSLayoutRelativePath $ns $Key).Replace('/', [IO.Path]::DirectorySeparatorChar))
    if (-not $dest.StartsWith($ns.TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)) {
        throw 'archive dest is outside .nightshift/'
    }
    if (-not (Test-NSArchiveDest $dest)) { throw 'refuse to write through a symlink archive path' }
    $dispositions = if ($Key -ceq 'plan-record') { $script:NSPlanRecordClosed } elseif ($AllEntries) { '*' } else { $script:NSReviewDispositions }
    $keep = New-Object Collections.Generic.List[string]
    $filed = New-Object Collections.Generic.List[string]
    foreach ($block in (Get-NSInboxBlocks $lines)) {
        if ($block.Kind -ceq 'entry' -and (Test-NSReviewHandled ($block.Lines -join "`n") $dispositions)) {
            $filed.AddRange($block.Lines)
        }
        else {
            $keep.AddRange($block.Lines)
        }
    }
    if ($filed.Count -eq 0) { return 0 }
    $utf8 = $script:NSUtf8NoBom
    if ($null -eq $utf8) { $utf8 = New-Object System.Text.UTF8Encoding $false }
    $filedText = ($filed.ToArray() -join "`n") + "`n"
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $dest) -Force
    # The handled entries as they read from where they are filed: the check that they all landed.
    $chunk = Get-NSArchiveRelocated $filedText $dest $Folder $ns
    if (Test-Path -LiteralPath $dest -PathType Leaf) {
        $destText = [IO.File]::ReadAllText($dest)
        $missing = Get-NSArchiveMissingBlocks $destText $chunk
        if ($missing -ne '') {
            if ($destText.Length -gt 0 -and -not $destText.EndsWith("`n", [StringComparison]::Ordinal)) { $destText = $destText + "`n" }
            [IO.File]::WriteAllText($dest, $destText + $missing, $utf8)
        }
    }
    else {
        # A first filing carries the file's heading, down to its `---` rule, above the entries.
        $first = (Get-NSArchiveReviewHeading ([IO.File]::ReadAllText($live))) + "`n" + (Get-NSArchiveMissingBlocks '' $filedText)
        [IO.File]::WriteAllText($dest, (Get-NSArchiveRelocated $first $dest $Folder $ns), $utf8)
    }
    # Nothing leaves the live file until every handled entry reads back from the filed one.
    if ((Get-NSArchiveMissingBlocks ([IO.File]::ReadAllText($dest)) $chunk) -ne '') {
        throw 'the filed copy does not hold every handled entry'
    }
    # A finished run files every entry and keeps no live copy, pointer included.
    if ($AllEntries -and $Key -cne 'plan-record') {
        Remove-Item -LiteralPath $live -Force
        return 0
    }
    # The pointer is written relative to the file that carries it.
    $rel = ConvertTo-NSRelativeLink (Split-Path -Parent $live) $dest
    $ptr = Get-NSArchivePointerLine $Label $rel
    if (-not ($keep -contains $ptr)) {
        if ($keep.Count -gt 0 -and -not [string]::IsNullOrWhiteSpace($keep[$keep.Count - 1])) {
            $keep.Add('')
        }
        $keep.Add($ptr)
    }
    [IO.File]::WriteAllLines($live, $keep.ToArray(), $utf8)
    return 0
}

function Add-NSArchiveBrokenPointers {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $ns = Join-Path $Workspace '.nightshift'
    $snag = Get-NSLayoutPath $ns 'snag-log'
    $utf8 = $script:NSUtf8NoBom
    if ($null -eq $utf8) { $utf8 = New-Object System.Text.UTF8Encoding $false }
    foreach ($key in @('snag-log', 'parking-lot', 'plan-record')) {
        $live = Get-NSLayoutPath $ns $key
        if (-not (Test-Path -LiteralPath $live -PathType Leaf) -or (Test-NSReparsePoint $live)) { continue }
        foreach ($line in [IO.File]::ReadAllLines($live)) {
            if ($line -cnotmatch '^Filed: \[[^]]+\]\(([^)]+)\)$') { continue }
            $rel = $Matches[1]
            # A pointer is read relative to the file that carries it and must stay inside .nightshift/.
            $target = ''
            if (-not [string]::IsNullOrEmpty($rel) -and -not $rel.StartsWith('/')) {
                $target = ConvertTo-NSNormalPath ((Split-Path -Parent $live) + '/' + $rel)
                if (-not $target.StartsWith((ConvertTo-NSNormalPath $ns) + '/', [StringComparison]::OrdinalIgnoreCase)) {
                    $target = ''
                }
            }
            if ([string]::IsNullOrEmpty($target)) {
                $ok = $false
            }
            else {
                $target = $target -replace '/', [IO.Path]::DirectorySeparatorChar
                $ok = (Test-Path -LiteralPath $target -PathType Leaf) -and -not (Test-NSReparsePoint $target)
            }
            if ($ok) { continue }
            $already = $false
            if (Test-Path -LiteralPath $snag -PathType Leaf) {
                $already = [IO.File]::ReadAllText($snag).Contains(
                    ('broken archive pointer ' + $script:NSDot + ' ') + $rel + ' ')
            }
            if ($already) { continue }
            if (-not (Test-Path -LiteralPath $snag -PathType Leaf)) {
                New-NSLayoutParent $ns 'snag-log'
                [IO.File]::WriteAllText($snag, "# Snag Log$([Environment]::NewLine)$([Environment]::NewLine)", $utf8)
            }
            [IO.File]::AppendAllText($snag, (('- broken archive pointer ' + $script:NSDot + ' ') + $rel + ' is not a readable file' + [Environment]::NewLine), $utf8)
        }
    }
}

# Save-NSArchiveReviewRecords <workspace> <folder> <label> - the review files and the plan record, then
# a check of every pointer they carry. Returns 3 when either kept its handled entries live, 0 otherwise.
function Save-NSArchiveReviewRecords {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Folder,
        [Parameter(Mandatory = $true)][string]$Label
    )
    $status = 0
    foreach ($key in @('snag-log', 'parking-lot', 'plan-record')) {
        if ((Save-NSArchiveReviewSource $Workspace $key $Folder $Label) -eq 3) { $status = 3 }
    }
    Add-NSArchiveBrokenPointers $Workspace
    return $status
}

# Convert-NSReportLinks <text> <archived> <back> [dir] - one archived record's own links, repointed
# for where it now sits. The twin of runtime/archive-links.awk, and it must answer identically: a
# record that travelled with it is still a sibling, one that stayed live is reached back through the
# archive. A scheme, a leading slash, a bare fragment and everything inside a fenced code block
# are left exactly as written. Dir is the record's own directory before the move, relative to the
# state directory, and every relative link resolves against it: a bare `name` or `./name` names a
# file that sat right beside the record, and a link that climbs with ../ climbed from there.
function Convert-NSReportLinks {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$Archived,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Back,
        [AllowEmptyString()][string]$Dir = ''
    )
    $moved = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::Ordinal)
    foreach ($entry in $Archived) {
        if (-not [string]::IsNullOrEmpty($entry)) { $null = $moved.Add($entry) }
    }
    $prefix = $Back
    if (-not [string]::IsNullOrEmpty($prefix) -and -not $prefix.EndsWith('/', [StringComparison]::Ordinal)) {
        $prefix = $prefix + '/'
    }
    $from = $Dir
    if (-not [string]::IsNullOrEmpty($from) -and $from.EndsWith('/', [StringComparison]::Ordinal)) {
        $from = $from.Substring(0, $from.Length - 1)
    }

    # Where a relative link points, as a path relative to the state directory. ../ that climbs out
    # of the state area is kept: back/ lands at the top of it before the climb starts.
    $resolve = {
        param([string]$path)
        $joined = if ([string]::IsNullOrEmpty($from)) { $path } else { $from + '/' + $path }
        $out = New-Object Collections.Generic.List[string]
        foreach ($segment in ($joined -split '/')) {
            if ($segment -ceq '' -or $segment -ceq '.') { continue }
            if ($segment -ceq '..' -and $out.Count -gt 0 -and $out[$out.Count - 1] -cne '..') {
                $out.RemoveAt($out.Count - 1)
                continue
            }
            $out.Add($segment)
        }
        return ($out -join '/')
    }

    $repoint = {
        param([string]$target)
        $hash = $target.IndexOf('#')
        $path = $target
        $fragment = ''
        if ($hash -ge 0) {
            $path = $target.Substring(0, $hash)
            $fragment = $target.Substring($hash)
        }
        if ([string]::IsNullOrEmpty($path)) { return $target }
        if ($path -cmatch '^[A-Za-z][A-Za-z0-9+.-]*:') { return $target }
        if ($path.StartsWith('/', [StringComparison]::Ordinal)) { return $target }
        if ($moved.Contains($path)) { return $target }
        $rel = & $resolve $path
        if ([string]::IsNullOrEmpty($rel)) { return $target }
        # The file it names travelled here too: still a sibling, still reached exactly as written.
        if ($moved.Contains($rel)) { return $target }
        return ($prefix + $rel + $fragment)
    }

    # No max-substrings argument: a negative one means "the last N", which would hand back the
    # whole document as a single line and let the scanner run straight through a fenced block.
    $lines = $Text -split "`n"
    $out = New-Object Collections.Generic.List[string]
    $fence = $false
    foreach ($line in $lines) {
        if ($line -cmatch '^[ \t]*(```|~~~)') {
            $fence = -not $fence
            $out.Add($line)
            continue
        }
        if ($fence) {
            $out.Add($line)
            continue
        }
        $definition = [Text.RegularExpressions.Regex]::Match($line, '^([ \t]*\[[^\]]*\]:[ \t]*)([^ \t]+)(.*)$')
        if ($definition.Success) {
            $out.Add($definition.Groups[1].Value + (& $repoint $definition.Groups[2].Value) + $definition.Groups[3].Value)
            continue
        }
        # Scanned character by character rather than substituted by pattern, so a code span or a
        # stray bracket cannot make it rewrite something that is not a link.
        $builder = New-Object Text.StringBuilder
        $i = 0
        while ($i -lt $line.Length) {
            $ch = $line[$i]
            if ($ch -ceq '`') {
                $tick = $i + 1
                while ($tick -lt $line.Length -and $line[$tick] -cne '`') { $tick++ }
                if ($tick -ge $line.Length) { $tick = $line.Length - 1 }
                $null = $builder.Append($line.Substring($i, $tick - $i + 1))
                $i = $tick + 1
                continue
            }
            if ($ch -ceq ']' -and ($i + 1) -lt $line.Length -and $line[$i + 1] -ceq '(') {
                $depth = 1
                $stop = $i + 2
                while ($stop -lt $line.Length -and $depth -gt 0) {
                    if ($line[$stop] -ceq '(') { $depth++ }
                    elseif ($line[$stop] -ceq ')') { $depth-- }
                    if ($depth -eq 0) { break }
                    $stop++
                }
                if ($depth -eq 0) {
                    $target = $line.Substring($i + 2, $stop - $i - 2)
                    $null = $builder.Append('](' + (& $repoint $target) + ')')
                    $i = $stop + 1
                    continue
                }
            }
            $null = $builder.Append($ch)
            $i++
        }
        $out.Add($builder.ToString())
    }
    return ($out -join "`n")
}

# Item identity. An item's number keeps its place in the list and its id keeps its identity: a
# trailing `<!-- id: k7q2 -->` on the item's own line, given the first time the shift policy is
# recorded. The owner may renumber, reorder or retitle items between shifts; the receipt and its
# history follow the id. Every reader of an item's label goes through Get-NSItemLabel, so the
# comment is never part of a label.
$script:NSItemIdPattern = '[ \t]*<!--[ \t]*id:[ \t]*([a-z0-9]+)[ \t]*-->[ \t]*$'

function Get-NSItemId {
    param([AllowEmptyString()][string]$Line)
    $match = [regex]::Match(($Line -creplace '\r$', ''), $script:NSItemIdPattern)
    if ($match.Success) { return $match.Groups[1].Value }
    return ''
}

function Get-NSItemLabel {
    param([AllowEmptyString()][string]$Line)
    $t = $Line -creplace '\r$', ''
    $t = $t -creplace $script:NSItemIdPattern, ''
    $t = $t -creplace '^- \[[ xX-]\][ \t]*\*\*', ''
    $t = $t -creplace '^- \[[ xX-]\][ \t]*', ''
    # A dash right after a bare number numbers the item, as in "1 - Fix it": a number alone is no
    # label, so only a later dash ends the title. A code such as P03 before a dash is the label.
    $lead = ''
    $dashes = [string][char]0x2014 + [char]0x2013
    if ($t -cmatch ('^[0-9]+[ \t]*[' + $dashes + '][ \t]*') -or $t -cmatch '^[0-9]+[ \t]+-[ \t]+') {
        $lead = $Matches[0]
        $t = $t.Substring($lead.Length)
    }
    $t = $t -creplace ('[ \t]+(' + [char]0x2014 + '|-[ \t]).*$'), ''
    $t = $t -creplace '\*\*.*$', ''
    return ($lead + $t).TrimEnd()
}

# Get-NSItemRows <punch-list> [open|ticked|stopped|all] - Label, Id, Open and State for each top-level
# item under `## Items` that has a label, list order. Id is '' for an item that has none. A ticked item
# is `[x]`; a stopped one, closed at its hard budget without being done, is `[-]`. Mirrors ns_item_rows.
function Get-NSItemRows {
    param(
        [Parameter(Mandatory = $true)][string]$PunchList,
        [ValidateSet('open', 'ticked', 'stopped', 'all')][string]$State = 'all'
    )
    $rows = New-Object Collections.Generic.List[object]
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf) -or (Test-NSReparsePoint $PunchList)) {
        return , $rows.ToArray()
    }
    foreach ($line in (Get-NSPunchItemsSection $PunchList)) {
        if ($line -cnotmatch '^- \[[ xX-]\]') { continue }
        $open = $line -cmatch '^- \[ \]'
        $rowState = $(if ($open) { 'open' } elseif ($line -cmatch '^- \[-\]') { 'stopped' } else { 'ticked' })
        if ($State -cne 'all' -and $State -cne $rowState) { continue }
        $label = Get-NSItemLabel $line
        if ([string]::IsNullOrEmpty($label)) { continue }
        $rows.Add([pscustomobject]@{ Label = $label; Id = (Get-NSItemId $line); Open = $open; State = $rowState })
    }
    return , $rows.ToArray()
}

# Get-NSItemTitleFor <punch-list> <id> - the whole title of the item carrying that id: its bold
# text, or the line after its checkbox, without the id comment. '' when no item carries it.
function Get-NSItemTitleFor {
    param([Parameter(Mandatory = $true)][string]$PunchList, [Parameter(Mandatory = $true)][string]$Id)
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf) -or (Test-NSReparsePoint $PunchList)) { return '' }
    foreach ($line in (Get-NSPunchItemsSection $PunchList)) {
        if ($line -cnotmatch '^- \[[ xX-]\]' -or (Get-NSItemId $line) -cne $Id) { continue }
        $t = $line -creplace '\r$', ''
        $t = $t -creplace $script:NSItemIdPattern, ''
        if ($t -cmatch '^- \[[ xX-]\][ \t]*\*\*') {
            $t = $t -creplace '^- \[[ xX-]\][ \t]*\*\*', ''
            $t = $t -creplace '\*\*.*$', ''
        }
        else {
            $t = $t -creplace '^- \[[ xX-]\][ \t]*', ''
        }
        return $t.TrimEnd()
    }
    return ''
}

# Get-NSItemIdFor <punch-list> <label> - the id of the first item with that label, or ''.
function Get-NSItemIdFor {
    param([Parameter(Mandatory = $true)][string]$PunchList, [AllowEmptyString()][string]$Label)
    foreach ($row in (Get-NSItemRows $PunchList)) {
        if ($row.Label -ceq $Label) { return $row.Id }
    }
    return ''
}

# Test-NSItemIdUsed <nightshift-dir> <id> [taken] - true when the id is in taken, is carried by an
# archived list or receipt, or already names a receipt file, so an id means one item for as long
# as the history is kept.
function Test-NSItemIdUsed {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [Parameter(Mandatory = $true)][string]$Id,
          [string[]]$Taken = @())
    if ($Taken -ccontains $Id) { return $true }
    foreach ($dir in @((Get-NSLayoutPath $NightshiftDir 'receipts'), (Get-NSLayoutPath $NightshiftDir 'archive'))) {
        if (-not (Test-Path -LiteralPath $dir -PathType Container)) { continue }
        foreach ($file in (Get-ChildItem -LiteralPath $dir -File -Recurse -Force -ErrorAction SilentlyContinue)) {
            if ($file.Name -ceq ($Id + '.md') -or
                $file.Name.EndsWith('-' + $Id + '.md', [StringComparison]::Ordinal) -or
                ($file.Name.StartsWith($Id + '-', [StringComparison]::Ordinal) -and
                    $file.Name.EndsWith('.md', [StringComparison]::Ordinal))) { return $true }
            if ([IO.File]::ReadAllText($file.FullName).Contains('id: ' + $Id + ' ')) { return $true }
        }
    }
    return $false
}

# New-NSItemId <nightshift-dir> [taken] - a fresh id: a letter, then three letters or digits, that
# Test-NSItemIdUsed does not know.
function New-NSItemId {
    param([Parameter(Mandatory = $true)][string]$NightshiftDir, [string[]]$Taken = @())
    $letters = 'abcdefghijklmnopqrstuvwxyz'
    $alphabet = $letters + '0123456789'
    $bytes = New-Object byte[] 4
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        for ($try = 0; $try -lt 64; $try++) {
            $rng.GetBytes($bytes)
            $id = [string]$letters[$bytes[0] % 26] + $alphabet[$bytes[1] % 36] + $alphabet[$bytes[2] % 36] + $alphabet[$bytes[3] % 36]
            if (-not (Test-NSItemIdUsed $NightshiftDir $id $Taken)) { return $id }
        }
    }
    finally {
        $rng.Dispose()
    }
    return ''
}

# Add-NSPunchItemIds <punch-list> <nightshift-dir> - give every item under `## Items` that has no
# id a new one, keeping each line's own ending. Items that carry one keep it, so running this again
# changes nothing. Returns $false when the list could not be rewritten.
function Add-NSPunchItemIds {
    param([Parameter(Mandatory = $true)][string]$PunchList, [Parameter(Mandatory = $true)][string]$NightshiftDir)
    if (-not (Test-Path -LiteralPath $PunchList -PathType Leaf) -or (Test-NSReparsePoint $PunchList)) { return $true }
    $text = [IO.File]::ReadAllText($PunchList)
    $pieces = [regex]::Split($text, '(?<=\n)')
    $taken = New-Object Collections.Generic.List[string]
    foreach ($row in (Get-NSItemRows $PunchList)) { if ($row.Id) { $taken.Add($row.Id) } }
    $out = New-Object Text.StringBuilder
    $on = $false
    $done = $false
    $changed = $false
    foreach ($piece in $pieces) {
        $ending = ''
        $line = $piece
        if ($line.EndsWith("`r`n", [StringComparison]::Ordinal)) { $ending = "`r`n"; $line = $line.Substring(0, $line.Length - 2) }
        elseif ($line.EndsWith("`n", [StringComparison]::Ordinal)) { $ending = "`n"; $line = $line.Substring(0, $line.Length - 1) }
        if (-not $on) {
            if ($line -cmatch '^##[ \t]*Items[ \t]*$') { $on = $true }
        }
        elseif (-not $done -and $line -cmatch '^## ') { $done = $true }
        elseif (-not $done -and $line -cmatch '^- \[[ xX-]\]' -and [string]::IsNullOrEmpty((Get-NSItemId $line))) {
            $id = New-NSItemId $NightshiftDir $taken.ToArray()
            if ([string]::IsNullOrEmpty($id)) { return $false }
            $taken.Add($id)
            $line = $line + ' <!-- id: ' + $id + ' -->'
            $changed = $true
        }
        $null = $out.Append($line).Append($ending)
    }
    if (-not $changed) { return $true }
    $tmp = $PunchList + '.ids.' + [guid]::NewGuid().ToString('N')
    try {
        [IO.File]::WriteAllText($tmp, $out.ToString(), (New-Object Text.UTF8Encoding($false)))
        Move-Item -LiteralPath $tmp -Destination $PunchList -Force
    }
    catch {
        Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        return $false
    }
    return $true
}

function Get-NSReceiptNn {
    param([AllowEmptyString()][string]$Label)
    if ($Label -cmatch '^([0-9]+)') { return $Matches[1] }
    if ($Label -cmatch '^([A-Za-z]+[0-9]+)') { return $Matches[1] }
    return ''
}

# Get-NSReceiptTitle <label> - the words after the written number, for the slug. The number may be
# followed by `.`, `)`, `:`, an em or en dash, or a hyphen with space around it.
function Get-NSReceiptTitle {
    param([AllowEmptyString()][string]$Label)
    $t = $Label
    if ($t -cmatch '^[0-9]+[.):]') {
        $t = $t -creplace '^[0-9]+[.):][ \t]*', ''
    }
    elseif ($t -cmatch ('^[0-9]+[ \t]*[' + [char]0x2014 + [char]0x2013 + ']')) {
        $t = $t -creplace ('^[0-9]+[ \t]*[' + [char]0x2014 + [char]0x2013 + '][ \t]*'), ''
    }
    else {
        $t = $t -creplace '^[0-9]+[ \t]+-[ \t]+', ''
    }
    $t = $t -creplace '^[A-Za-z]+[0-9]+[ \t]+', ''
    return $t
}

function Get-NSReceiptBasename {
    param([AllowEmptyString()][string]$Label)
    $Label = $Label -creplace '^- \[[xX -]\][ \t]*', ''
    $Label = $Label -creplace '^\*\*', ''
    $Label = $Label -creplace '\*\*$', ''
    $nn = Get-NSReceiptNn $Label
    $title = Get-NSReceiptTitle $Label
    if ([string]::IsNullOrEmpty($title)) { $title = $Label }
    if (-not [string]::IsNullOrEmpty($nn) -and $title -ceq $Label) { return $nn }
    $slug = Get-NSReceiptSlug $title
    if (-not [string]::IsNullOrEmpty($nn) -and -not [string]::IsNullOrEmpty($slug)) {
        return ($nn + '-' + $slug)
    }
    if (-not [string]::IsNullOrEmpty($slug)) { return $slug }
    return (Get-NSReceiptSlug $Label)
}

# Get-NSReceiptWant <workspace> <label> <id> - the name an item's receipt carries: its number, two
# digits at least, or its place in the list when the title has none; then its title; then its id.
# `03-fix-the-resolver-k7q2`. A label that is only a code, such as P03, takes the words of the
# item's whole title.
function Get-NSReceiptWant {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Label,
        [Parameter(Mandatory = $true)][string]$Id
    )
    $punch = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list'
    $nn = Get-NSReceiptNn $Label
    $title = Get-NSReceiptTitle $Label
    if (-not [string]::IsNullOrEmpty($nn) -and $title -ceq $Label) {
        $full = Get-NSItemTitleFor $punch $Id
        $title = Get-NSReceiptTitle $full
        if ($title -ceq $full) { $title = '' }
    }
    if ([string]::IsNullOrEmpty($nn)) {
        $position = 0
        foreach ($row in (Get-NSItemRows $punch)) {
            $position++
            if ($row.Label -ceq $Label) { $nn = [string]$position; break }
        }
    }
    if ($nn -cmatch '^[0-9]+$') { $nn = ([decimal]::Parse($nn, [Globalization.CultureInfo]::InvariantCulture)).ToString('00', [Globalization.CultureInfo]::InvariantCulture) }
    $parts = New-Object Collections.Generic.List[string]
    if (-not [string]::IsNullOrEmpty($nn)) { $parts.Add($nn) }
    $slug = Get-NSReceiptSlug $title
    if (-not [string]::IsNullOrEmpty($slug)) { $parts.Add($slug) }
    $parts.Add($Id)
    return ($parts -join '-')
}

# Find-NSReceiptName <names> <id> - of the receipt file names given, the one an id already names:
# `<NN>-<slug>-<id>.md`, or the `<id>.md` and `<id>-<slug>.md` names earlier versions gave it, in
# that order and ordinal within each. '' when there is none.
function Find-NSReceiptName {
    param([AllowEmptyCollection()][string[]]$Names = @(), [Parameter(Mandatory = $true)][string]$Id)
    $sorted = [string[]]@($Names)
    [Array]::Sort($sorted, [StringComparer]::Ordinal)
    foreach ($name in $sorted) {
        if ($name.EndsWith('-' + $Id + '.md', [StringComparison]::Ordinal)) { return $name }
    }
    if ($sorted -ccontains ($Id + '.md')) { return ($Id + '.md') }
    foreach ($name in $sorted) {
        if ($name.StartsWith($Id + '-', [StringComparison]::Ordinal) -and
            $name.EndsWith('.md', [StringComparison]::Ordinal)) { return $name }
    }
    return ''
}

# Get-NSReceiptFileNames <dir> - the regular .md files in a receipts folder, reparse points left out.
function Get-NSReceiptFileNames {
    param([Parameter(Mandatory = $true)][string]$Dir)
    if (-not (Test-Path -LiteralPath $Dir -PathType Container)) { return , [string[]]@() }
    return , [string[]]@(Get-ChildItem -LiteralPath $Dir -File -Force -ErrorAction SilentlyContinue |
        Where-Object {
            -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -and
            $_.Name.EndsWith('.md', [StringComparison]::Ordinal)
        } | ForEach-Object { $_.Name })
}

# Get-NSReceiptLegacyName <dir> <label> - a receipt named by label before items had ids:
# `NN-slug.md`, or the bare `NN.md` a dash-numbered title was once cut down to. '' when neither is
# there.
function Get-NSReceiptLegacyName {
    param([Parameter(Mandatory = $true)][string]$Dir, [AllowEmptyString()][string]$Label)
    foreach ($name in @(((Get-NSReceiptBasename $Label) + '.md'), ((Get-NSReceiptNn $Label) + '.md'))) {
        if ($name -ceq '.md') { continue }
        $path = Join-Path $Dir $name
        if ((Test-Path -LiteralPath $path -PathType Leaf) -and -not (Test-NSReparsePoint $path)) { return $name }
    }
    return ''
}

# Get-NSReceiptBase <workspace> <label> [id] - the item's receipt file stem under receipts/. An item
# with an id keeps the file that id already names, else an earlier shift's receipt found by its
# label, else a new `<NN>-<slug>-<id>`; an item without one is its label's `NN-slug`. With no -Id
# the id is looked up in the punch list by label. Reading a name never renames anything:
# Rename-NSReceipts moves a receipt to the name its item carries now.
function Get-NSReceiptBase {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Label,
        [AllowEmptyString()][string]$Id = ''
    )
    if (-not $PSBoundParameters.ContainsKey('Id')) {
        $Id = Get-NSItemIdFor (Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list') $Label
    }
    $legacy = Get-NSReceiptBasename $Label
    $dir = Get-NSReceiptsDir $Workspace
    if (Test-Path -LiteralPath $dir -PathType Container) {
        $named = ''
        if (-not [string]::IsNullOrEmpty($Id)) { $named = Find-NSReceiptName (Get-NSReceiptFileNames $dir) $Id }
        if (-not $named) { $named = Get-NSReceiptLegacyName $dir $Label }
        if ($named) { return $named.Substring(0, $named.Length - 3) }
    }
    if ([string]::IsNullOrEmpty($Id)) { return $legacy }
    return (Get-NSReceiptWant $Workspace $Label $Id)
}

# Rename-NSReceipts <workspace> - move each live receipt of an item with an id to the name the item
# carries now, so a reordered, renumbered or retitled item's receipt follows it and the folder reads
# in item order. A name another file already holds is never overwritten, a receipt keeps its
# modification time, and archived receipts keep the names they were filed under. Returns $false
# when a move failed.
function Rename-NSReceipts {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $punch = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list'
    $dir = Get-NSReceiptsDir $Workspace
    if (-not (Test-Path -LiteralPath $punch -PathType Leaf) -or -not (Test-Path -LiteralPath $dir -PathType Container) -or
        (Test-NSReparsePoint $dir)) { return $true }
    $ok = $true
    foreach ($row in (Get-NSItemRows $punch)) {
        if ([string]::IsNullOrEmpty($row.Id)) { continue }
        $name = Find-NSReceiptName (Get-NSReceiptFileNames $dir) $row.Id
        if (-not $name) { $name = Get-NSReceiptLegacyName $dir $row.Label }
        if (-not $name) { continue }
        $want = (Get-NSReceiptWant $Workspace $row.Label $row.Id) + '.md'
        if ($name -ceq $want) { continue }
        if (Test-Path -LiteralPath (Join-Path $dir $want)) { continue }
        # The evidence folder moves with its receipt, so a name its folder cannot take is not taken.
        if ((Test-Path -LiteralPath (Join-Path $dir $name.Substring(0, $name.Length - 3)) -PathType Container) -and
            (Test-Path -LiteralPath (Join-Path $dir $want.Substring(0, $want.Length - 3)))) { continue }
        try {
            $old = Join-Path $dir $name
            Sync-NSReceiptSessions $old
            $new = Join-Path $dir $want
            if (Test-Path -LiteralPath (Get-NSReceiptSessionFile $old) -PathType Leaf) { Set-NSReceiptSessions $new (Get-NSReceiptSessionData $old) }
            [IO.File]::Move($old, $new)
            Remove-NSReceiptSessions $old
            Move-NSReceiptEvidence $dir $name $want
            Update-NSReceiptLinks $dir $name $want
        }
        catch {
            Write-Warning ('receipts: ' + $name + ' could not take its item''s name ' + $want + ': ' + $_.Exception.Message)
            $ok = $false
        }
    }
    return $ok
}

# Update-NSReceiptLinks <receipts-dir> <old-name> <new-name> - a morning page links each receipt, and
# its evidence folder, by name, so after a rename the pages in the folder link the new names.
# Mirrors ns_receipts_relink.
function Update-NSReceiptLinks {
    param([Parameter(Mandatory = $true)][string]$Directory, [Parameter(Mandatory = $true)][string]$OldName,
          [Parameter(Mandatory = $true)][string]$NewName)
    $oldStem = $OldName -creplace '\.md$', ''
    $newStem = $NewName -creplace '\.md$', ''
    foreach ($page in @(Get-ChildItem -LiteralPath $Directory -Filter '*.md' -File -ErrorAction SilentlyContinue)) {
        if (Test-NSReparsePoint $page.FullName) { continue }
        $text = [IO.File]::ReadAllText($page.FullName)
        $relinked = $text
        if ($page.Name.StartsWith('morning-', [StringComparison]::Ordinal)) {
            $relinked = $relinked.Replace('(./' + $OldName + ')', '(./' + $NewName + ')')
        }
        $relinked = $relinked.Replace('(./' + $oldStem + '/', '(./' + $newStem + '/')
        if ($relinked -cne $text) {
            $stamp = [IO.File]::GetLastWriteTimeUtc($page.FullName)
            [IO.File]::WriteAllText($page.FullName, $relinked, (New-Object Text.UTF8Encoding($false)))
            [IO.File]::SetLastWriteTimeUtc($page.FullName, $stamp)
        }
    }
}

# Write-NSReceiptBlock <receipt> <name> <body> - a block the runtime generates in a receipt, between
# `<!-- nightshift:<name> -->` and its closing comment: replaced where it stands, or added at the end
# the first time. The receipt keeps its time. Mirrors ns_receipt_write_block.
function Write-NSReceiptBlock {
    param([Parameter(Mandatory = $true)][string]$Receipt, [Parameter(Mandatory = $true)][string]$Name,
          [Parameter(Mandatory = $true)][string]$Body)
    if (-not (Test-Path -LiteralPath $Receipt -PathType Leaf) -or (Test-NSReparsePoint $Receipt)) { return }
    $first = '<!-- nightshift:' + $Name + ' -->'
    $last = '<!-- /nightshift:' + $Name + ' -->'
    $block = $first + "`n" + $Body + $last + "`n"
    $stamp = [IO.File]::GetLastWriteTimeUtc($Receipt)
    $all = [IO.File]::ReadAllText($Receipt).Split("`n")
    $count = $all.Count
    if ($count -gt 0 -and $all[$count - 1].Length -eq 0) { $count-- }
    $present = $false
    for ($i = 0; $i -lt $count; $i++) { if ($all[$i].TrimEnd("`r") -ceq $first) { $present = $true; break } }
    $out = New-Object Text.StringBuilder
    $kept = New-Object Collections.Generic.List[string]
    $skip = $false
    $done = $false
    for ($i = 0; $i -lt $count; $i++) {
        $raw = $all[$i]
        $line = $raw.TrimEnd("`r")
        if ($line -ceq $first) {
            if (-not $done) { $null = $out.Append($block) }
            $done = $true; $skip = $true; continue
        }
        if ($skip -and $line -ceq $last) { $skip = $false; continue }
        if ($skip) { continue }
        if ($present) { $null = $out.Append($raw).Append("`n") } else { $kept.Add($raw) }
    }
    if (-not $present) {
        while ($kept.Count -gt 0 -and $kept[$kept.Count - 1] -cmatch '^[ \t\f\v\r]*$') { $kept.RemoveAt($kept.Count - 1) }
        foreach ($l in $kept) { $null = $out.Append($l).Append("`n") }
        if ($kept.Count -gt 0) { $null = $out.Append("`n") }
        $null = $out.Append($block)
    }
    [IO.File]::WriteAllText($Receipt, $out.ToString(), (New-Object Text.UTF8Encoding($false)))
    [IO.File]::SetLastWriteTimeUtc($Receipt, $stamp)
}

# Get-NSReceiptEvidenceDir <receipts-dir> <receipt-name> - an item's evidence folder: the folder named
# after its receipt, beside it, returned only when it is a real folder holding at least one file.
# Mirrors ns_receipt_evidence_dir.
function Get-NSReceiptEvidenceDir {
    param([Parameter(Mandatory = $true)][string]$Directory, [Parameter(Mandatory = $true)][string]$Name)
    $folder = Join-Path $Directory ($Name -creplace '\.md$', '')
    if (-not (Test-Path -LiteralPath $folder -PathType Container) -or (Test-NSReparsePoint $folder)) { return '' }
    $any = @(Get-ChildItem -LiteralPath $folder -File -Recurse -Force -ErrorAction SilentlyContinue |
        Where-Object { -not $_.Name.StartsWith('.') } | Select-Object -First 1)
    if ($any.Count -eq 0) { return '' }
    return $folder
}

# Move-NSReceiptEvidence <receipts-dir> <old-name> <new-name> - after a receipt is renamed, carry its
# evidence folder to the new name and repoint the receipt's links into it. The receipt keeps its
# modification time. Mirrors ns_receipt_evidence_move.
function Move-NSReceiptEvidence {
    param([Parameter(Mandatory = $true)][string]$Directory, [Parameter(Mandatory = $true)][string]$OldName,
          [Parameter(Mandatory = $true)][string]$NewName)
    $old = $OldName -creplace '\.md$', ''
    $new = $NewName -creplace '\.md$', ''
    $from = Join-Path $Directory $old
    if (-not (Test-Path -LiteralPath $from -PathType Container) -or (Test-NSReparsePoint $from)) { return }
    $to = Join-Path $Directory $new
    if (Test-Path -LiteralPath $to) { throw ('evidence folder ' + $new + ' is already there') }
    [IO.Directory]::Move($from, $to)
    $receipt = Join-Path $Directory ($new + '.md')
    if (-not (Test-Path -LiteralPath $receipt -PathType Leaf) -or (Test-NSReparsePoint $receipt)) { return }
    $text = [IO.File]::ReadAllText($receipt)
    $relinked = $text.Replace('](./' + $old + '/', '](./' + $new + '/').Replace('](' + $old + '/', '](' + $new + '/')
    if ($relinked -ceq $text) { return }
    $stamp = [IO.File]::GetLastWriteTimeUtc($receipt)
    [IO.File]::WriteAllText($receipt, $relinked, (New-Object Text.UTF8Encoding($false)))
    [IO.File]::SetLastWriteTimeUtc($receipt, $stamp)
}

# Get-NSReceiptCell <receipts-dir> <receipt-name> - an index row's Receipt cell: the receipt, and its
# evidence folder when it holds anything. Mirrors ns_receipt_cell.
function Get-NSReceiptCell {
    param([Parameter(Mandatory = $true)][string]$Directory, [Parameter(Mandatory = $true)][string]$Name)
    $cell = '[./{0}](./{0})' -f $Name
    if ((Get-NSReceiptEvidenceDir $Directory $Name).Length -gt 0) {
        $cell += (' ' + [string][char]0x00B7 + ' [evidence](./{0}/)' -f ($Name -creplace '\.md$', ''))
    }
    return $cell
}

function Get-NSReceiptPath {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$Label,
        [AllowEmptyString()][string]$Id = ''
    )
    if ($PSBoundParameters.ContainsKey('Id')) {
        return (Join-Path (Get-NSReceiptsDir $Workspace) ((Get-NSReceiptBase $Workspace $Label $Id) + '.md'))
    }
    return (Join-Path (Get-NSReceiptsDir $Workspace) ((Get-NSReceiptBase $Workspace $Label) + '.md'))
}

# Update-NSReceiptLabel <receipt> <label> - note in the receipt which label it belongs to, and
# record a renumber or retitle once the item's label has moved since. The heading follows when it
# was the old label, and one dated line under it names what the item was called before.
#
# The runtime's writes to a receipt keep its modification time: the time says when the model last
# wrote it, which is how the pulse tells which item is being worked.
function Update-NSReceiptLabel {
    param([Parameter(Mandatory = $true)][string]$Receipt, [Parameter(Mandatory = $true)][string]$Label)
    if (-not (Test-Path -LiteralPath $Receipt -PathType Leaf) -or (Test-NSReparsePoint $Receipt)) { return }
    $utf8 = New-Object Text.UTF8Encoding($false)
    $lines = @([IO.File]::ReadAllLines($Receipt))
    $was = ''
    foreach ($line in $lines) {
        if ($line -cmatch '^<!-- item: (.*) -->[ \t]*$') { $was = $Matches[1] }
    }
    if ($was -ceq $Label) { return }
    $stamp = [IO.File]::GetLastWriteTimeUtc($Receipt)
    if ([string]::IsNullOrEmpty($was)) {
        [IO.File]::AppendAllText($Receipt, "`n<!-- item: $Label -->`n", $utf8)
        [IO.File]::SetLastWriteTimeUtc($Receipt, $stamp)
        return
    }
    $out = New-Object Collections.Generic.List[string]
    $headed = $false
    foreach ($line in $lines) {
        if (-not $headed -and $line -cmatch '^# ') {
            $headed = $true
            $out.Add($(if ($line -ceq ('# ' + $was)) { '# ' + $Label } else { $line }))
            $out.Add('')
            $out.Add(('Renamed from {0} on {1}.' -f $was, (Get-Date -Format 'yyyy-MM-dd')))
            continue
        }
        if ($line -cmatch '^<!-- item: .* -->[ \t]*$') { $out.Add('<!-- item: ' + $Label + ' -->'); continue }
        $out.Add($line)
    }
    [IO.File]::WriteAllText($Receipt, (($out -join "`n") + "`n"), $utf8)
    [IO.File]::SetLastWriteTimeUtc($Receipt, $stamp)
}

# ConvertTo-NSReceiptEncoded / ConvertFrom-NSReceiptEncoded <text> - a value that rides in one
# session-data field: no spaces or tabs, reversible. Mirrors ns_receipt_encode / ns_receipt_decode.
function ConvertTo-NSReceiptEncoded {
    param([AllowEmptyString()][string]$Text)
    return $Text.Replace('%', '%25').Replace(' ', '%20').Replace("`t", '%09')
}
function ConvertFrom-NSReceiptEncoded {
    param([AllowEmptyString()][string]$Text)
    return $Text.Replace('%20', ' ').Replace('%09', "`t").Replace('%25', '%')
}

# Get-NSSessionExtra <session-line> <key> - one named field after the seven positional ones, or ''.
function Get-NSSessionExtra {
    param([AllowEmptyString()][string]$Line, [Parameter(Mandatory = $true)][string]$Key)
    $f = @($Line -split '\s+' | Where-Object { $_.Length -gt 0 })
    for ($i = 7; $i -lt $f.Count; $i++) {
        if ($f[$i].StartsWith($Key + '=', [StringComparison]::Ordinal)) { return $f[$i].Substring($Key.Length + 1) }
    }
    return ''
}

# Get-NSSessionHostWords <host/model+host/model> - each host and its model joined by the middle dot,
# the hosts joined by ` + `. Mirrors ns_session_host_words.
function Get-NSSessionHostWords {
    param([AllowEmptyString()][string]$Hosts)
    $words = New-Object Collections.Generic.List[string]
    foreach ($entry in $Hosts.Split('+')) {
        if ($entry.Length -eq 0) { continue }
        $i = $entry.IndexOf('/')
        $h = $(if ($i -ge 0) { $entry.Substring(0, $i) } else { $entry })
        $m = $(if ($i -ge 0) { $entry.Substring($i + 1) } else { '' })
        $words.Add($h + $(if ($m.Length -gt 0 -and $m -cne '-') { ' ' + $script:NSDot + ' ' + $m } else { '' }))
    }
    return ($words -join ' + ')
}

# Format-NSSessionRanPiece <entry> <effort> - one host/model and the effort the launch recorded.
# A missing model or effort reads unavailable. A model id is never parsed for an effort.
function Format-NSSessionRanPiece {
    param([AllowEmptyString()][string]$Entry, [AllowEmptyString()][string]$Effort)
    $i = $Entry.IndexOf('/')
    $h = $(if ($i -ge 0) { $Entry.Substring(0, $i) } else { $Entry })
    $m = $(if ($i -ge 0) { $Entry.Substring($i + 1) } else { '' })
    if ($m.Length -eq 0 -or $m -ceq '-') { $m = 'unavailable' }
    if ([string]::IsNullOrEmpty($Effort)) { $Effort = 'unavailable' }
    return ($h + ' ' + $script:NSDot + ' ' + $m + ' ' + $script:NSDot + ' ' + $Effort)
}

# Get-NSSessionRanWords <host/model+host/model> <effort> - host, model and effort for one session.
# Mirrors ns_session_ran_words.
function Get-NSSessionRanWords {
    param([AllowEmptyString()][string]$Hosts, [AllowEmptyString()][string]$Effort = '')
    $words = New-Object Collections.Generic.List[string]
    foreach ($entry in $Hosts.Split('+')) {
        if ($entry.Length -eq 0) { continue }
        $words.Add((Format-NSSessionRanPiece $entry $Effort))
    }
    return ($words -join ' + ')
}

# Join-NSSessionRanLines <host<TAB>effort lines> - the total cell. Mirrors state-session-ran-words.awk
# over several lines.
function Join-NSSessionRanLines {
    param([AllowEmptyCollection()][string[]]$Lines = @())
    $words = New-Object Collections.Generic.List[string]
    foreach ($line in $Lines) {
        if ([string]::IsNullOrEmpty($line)) { continue }
        $tab = $line.IndexOf("`t")
        if ($tab -ge 0) { $cell = Get-NSSessionRanWords $line.Substring(0, $tab) $line.Substring($tab + 1) }
        else { $cell = Get-NSSessionRanWords $line '' }
        if ($cell.Length -gt 0) { $words.Add($cell) }
    }
    return ($words -join ', ')
}

function Get-NSReceiptSessionFile {
    param([Parameter(Mandatory = $true)][string]$Receipt)
    $path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Receipt)
    $up = [IO.Path]::GetDirectoryName([IO.Path]::GetDirectoryName($path))
    if ([string]::IsNullOrEmpty($up)) { return '' }
    if ((Split-Path -Leaf $up) -ceq '.nightshift') {
        return (Join-Path (Get-NSLayoutPath $up 'item-sessions') ((Split-Path -Leaf $Receipt) + '.tsv'))
    }
    # A receipt in a run folder, .nightshift/runs/<run>/receipts/, keeps its ledger in that run.
    $run = Split-Path -Leaf $up
    $runs = [IO.Path]::GetDirectoryName($up)
    if ([string]::IsNullOrEmpty($runs) -or (Split-Path -Leaf $runs) -cne 'runs') { return '' }
    $ns = [IO.Path]::GetDirectoryName($runs)
    if ([string]::IsNullOrEmpty($ns) -or (Split-Path -Leaf $ns) -cne '.nightshift' -or -not (Test-NSRunName $run)) { return '' }
    $saved = $env:NIGHTSHIFT_RUN
    $env:NIGHTSHIFT_RUN = $run
    try { $dir = Get-NSLayoutPath $ns 'item-sessions' } finally { $env:NIGHTSHIFT_RUN = $saved }
    return (Join-Path $dir ((Split-Path -Leaf $Receipt) + '.tsv'))
}

# Get-NSReceiptSessionData <receipt> - ledger rows, or an older receipt's first runtime section.
function Get-NSReceiptSessionData {
    param([AllowEmptyString()][string]$Receipt)
    $data = New-Object Collections.Generic.List[string]
    if ([string]::IsNullOrEmpty($Receipt)) { return , $data.ToArray() }
    $file = Get-NSReceiptSessionFile $Receipt
    if ($file.Length -gt 0) {
        $dir = Split-Path -Parent $file
        if ((Test-NSReparsePoint $file) -or (Test-NSReparsePoint ($file + '.pending')) -or (Test-NSReparsePoint $dir) -or (Test-NSReparsePoint (Split-Path -Parent $dir))) { throw 'receipt session ledger is a link' }
        if (Test-Path -LiteralPath ($file + '.pending') -PathType Leaf) {
            $rows = [IO.File]::ReadAllLines($file + '.pending')
            if ($rows.Length -gt 1) { return , $rows[1..($rows.Length - 1)] }
            return , $data.ToArray()
        }
        if (Test-Path -LiteralPath $file -PathType Leaf) { return , [IO.File]::ReadAllLines($file) }
    }
    if (-not (Test-Path -LiteralPath $Receipt -PathType Leaf) -or (Test-NSReparsePoint $Receipt)) { return , $data.ToArray() }
    $on = $false; $usage = $false; $seen = $false
    foreach ($line in [IO.File]::ReadAllLines($Receipt)) {
        if ($line -ceq '<!-- usage -->') {
            if ($seen) { break }
            $usage = $true; $seen = $true; continue
        }
        if ($usage -and $line -ceq '<!-- /usage -->') { break }
        if ($usage -and $line -ceq '<!-- session-data') { $on = $true; continue }
        if ($on -and $line -ceq '-->') { break }
        if ($on -and $line.Trim().Length -gt 0) { $data.Add($line) }
    }
    return , $data.ToArray()
}

function Update-NSReceiptSessionIgnore {
    param([string]$Receipt)
    $path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Receipt)
    $ns = [IO.Path]::GetDirectoryName([IO.Path]::GetDirectoryName($path))
    if ([string]::IsNullOrEmpty($ns) -or (Split-Path -Leaf $ns) -cne '.nightshift') { return }
    if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'receipts-repo') -PathType Container) -or
        (Get-NSLayoutRelativePath $ns 'item-sessions') -cne '.item-sessions') { return }
    $ignore = Get-NSLayoutPath $ns 'gitignore'
    if (Test-NSReparsePoint $ignore) { throw 'receipts ignore file is a link' }
    if ((Test-Path -LiteralPath $ignore -PathType Leaf) -and [IO.File]::ReadAllText($ignore) -cmatch '(?m)^/?\.item-sessions/\r?$') { return }
    [IO.File]::AppendAllText($ignore, "`n.item-sessions/`n", $script:NSUtf8NoBom)
}

function Write-NSReceiptSessionState {
    param([string]$File, [string[]]$Rows)
    $dir = Split-Path -Parent $File
    if ((Test-NSReparsePoint $File) -or (Test-NSReparsePoint $dir) -or (Test-NSReparsePoint (Split-Path -Parent $dir))) { throw 'receipt session ledger is a link' }
    $null = New-Item -ItemType Directory -Path $dir -Force
    $tmp = Join-Path $dir ('.sessions.' + [guid]::NewGuid().ToString('N'))
    try {
        [IO.File]::WriteAllText($tmp, (($Rows -join "`n") + "`n"), (New-Object Text.UTF8Encoding($false)))
        Move-Item -LiteralPath $tmp -Destination $File -Force
    }
    finally { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
}

function Set-NSReceiptSessions {
    param([string]$Receipt, [string[]]$Rows)
    $file = Get-NSReceiptSessionFile $Receipt
    if ($file.Length -eq 0) { return }
    Update-NSReceiptSessionIgnore $Receipt
    Write-NSReceiptSessionState $file $Rows
}

function Sync-NSReceiptSessions {
    param([string]$Receipt)
    $file = Get-NSReceiptSessionFile $Receipt
    if ($file.Length -eq 0) { return }
    $pending = $file + '.pending'
    if (Test-NSReparsePoint $pending) { throw 'receipt redraw marker is a link' }
    if (-not (Test-Path -LiteralPath $pending -PathType Leaf)) { return }
    $label = [IO.File]::ReadAllLines($pending)[0]
    $rows = Get-NSReceiptSessionData $Receipt
    Set-NSReceiptSessions $Receipt $rows
    Update-NSReceiptSessionView $Receipt $label $rows
    Remove-Item -LiteralPath $pending -Force
}

function Remove-NSReceiptSessions {
    param([string]$Receipt)
    $file = Get-NSReceiptSessionFile $Receipt
    if ($file.Length -eq 0) { return }
    $dir = Split-Path -Parent $file
    if ((Test-NSReparsePoint $dir) -or (Test-NSReparsePoint (Split-Path -Parent $dir))) { throw 'receipt session ledger is a link' }
    Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
}

# Get-NSReceiptProgressNote <receipt> - the first line of the model's own text, cut to 160 characters.
function Get-NSReceiptProgressNote {
    param([AllowEmptyString()][string]$Receipt)
    foreach ($line in (Get-NSReceiptModelLines $Receipt)) {
        if ($line.StartsWith('#') -or $line.Trim().Length -eq 0) { continue }
        return $line.Substring(0, [math]::Min(160, $line.Length))
    }
    return ''
}

# ConvertFrom-NSIsoMinute <YYYY-MM-DDTHH:MMZ> - that UTC minute as epoch seconds, or ''.
function ConvertFrom-NSIsoMinute {
    param([AllowEmptyString()][string]$Text)
    if ($Text -cnotmatch '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}Z$') { return '' }
    $at = [DateTime]::ParseExact($Text, 'yyyy-MM-ddTHH:mmZ', [Globalization.CultureInfo]::InvariantCulture,
        [Globalization.DateTimeStyles]::AdjustToUniversal -bor [Globalization.DateTimeStyles]::AssumeUniversal)
    $utc = New-Object DateTime 1970, 1, 1, 0, 0, 0, ([DateTimeKind]::Utc)
    return [string][long]($at - $utc).TotalSeconds
}

# Get-NSReceiptLegacyBlocks <receipt> - the stacked usage blocks an older receipt carries, the ones
# that count, oldest first: a newer block whose span holds an older one already counts it, and a
# block with no span counts only when it is the newest. Each is a hashtable of the fields
# receipt-legacy.awk prints. Mirrors ns_receipt_legacy_blocks.
function Get-NSReceiptLegacyBlocks {
    param([AllowEmptyString()][string]$Receipt)
    $blocks = New-Object Collections.Generic.List[object]
    if ([string]::IsNullOrEmpty($Receipt) -or -not (Test-Path -LiteralPath $Receipt -PathType Leaf) -or
        (Test-NSReparsePoint $Receipt)) { return , @() }
    $inside = $false
    $cur = $null
    foreach ($raw in [IO.File]::ReadAllLines($Receipt)) {
        $line = $raw.TrimEnd("`r")
        if ($line.StartsWith('<!-- usage -->') -or $line.StartsWith('<!-- sessions -->')) { $inside = $true; continue }
        if ($line.StartsWith('<!-- /usage -->') -or $line.StartsWith('<!-- /sessions -->')) { $inside = $false; continue }
        if ($inside) { continue }
        if ($line -ceq '| Tokens | Amount |' -or $line -ceq '**Tokens:** off') {
            $cur = @{ From = ''; To = ''; Work = ''; Pause = ''; Tok = $(if ($line -ceq '**Tokens:** off') { 'off' } else { '' })
                TimeOff = $false; Host = '' }
            $blocks.Add($cur)
            continue
        }
        if ($null -eq $cur) { continue }
        if ($line -cmatch '^<!-- tokens ([0-9 ]+?) *-->$') { $cur.Tok = $Matches[1]; continue }
        if ($line -cmatch ('^(.*) ' + [regex]::Escape($script:NSDot) + ' [0-9]+ segments?\.')) { $cur.Host = $Matches[1]; continue }
        if ($line -ceq '**Time:** off') { $cur.TimeOff = $true; continue }
        if ($line -cmatch '^\| working \| *(.*?) *\|$') { $cur.Work = $Matches[1]; continue }
        if ($line -cmatch '^\| paused \| *([^|(]*?) *(\(.*)?\|$') { $cur.Pause = $Matches[1].Trim(); continue }
        if ($line -cmatch ('^\| span \| *(.*?) ' + [char]0x2192 + ' (.*?) *\|$')) { $cur.From = $Matches[1]; $cur.To = $Matches[2]; continue }
    }
    $counted = New-Object Collections.Generic.List[object]
    for ($i = $blocks.Count - 1; $i -ge 0; $i--) {
        $b = $blocks[$i]
        if ($b.Tok.Length -eq 0 -and -not $b.TimeOff -and $b.Work.Length -eq 0) { continue }
        $keep = $true
        if ($b.From.Length -eq 0) {
            $keep = ($i -eq 0)
        }
        else {
            for ($j = 0; $j -lt $i; $j++) {
                $n = $blocks[$j]
                if ($n.From.Length -gt 0 -and [string]::CompareOrdinal($n.From, $b.From) -le 0 -and
                    [string]::CompareOrdinal($n.To, $b.To) -ge 0) { $keep = $false; break }
            }
        }
        if ($keep) { $counted.Add($b) }
    }
    return , $counted.ToArray()
}

# Get-NSReceiptLegacySessions <receipt> - those blocks as session lines. Mirrors
# ns_receipt_legacy_sessions.
function Get-NSReceiptLegacySessions {
    param([AllowEmptyString()][string]$Receipt)
    $rows = New-Object Collections.Generic.List[string]
    foreach ($b in (Get-NSReceiptLegacyBlocks $Receipt)) {
        $start = ConvertFrom-NSIsoMinute $b.From
        $end = ConvertFrom-NSIsoMinute $b.To
        if ($b.TimeOff) { $work = 'off'; $paused = 'off' }
        else {
            $work = $(if ($b.Work.Length -gt 0) { [string](Get-NSUsageParseSeconds $b.Work) } else { '-' })
            $paused = [string](Get-NSUsageParseSeconds $b.Pause)
        }
        if ($b.Tok -ceq 'off') { $t = @('off', 'off', 'off', 'off', 'off') }
        elseif ($b.Tok.Length -eq 0) { $t = @('-', '-', '-', '-', '-') }
        else { $t = @($b.Tok.Trim() -split '\s+') }
        $extras = 'cw={0} cr={1} rea={2} paused={3}' -f $t[1], $t[2], $t[4], $paused
        if ($b.Host.Length -gt 0) { $extras += ' host=' + $b.Host.Replace('; ', '+').Replace(' ', '/') }
        $rows.Add(('- {0} {1} {2} {3} {4} ticked {5}' -f $(if ($start) { $start } else { '-' }),
                $(if ($end) { $end } else { '-' }), $work, $t[0], $t[3], $extras))
    }
    return , $rows.ToArray()
}

# Get-NSReceiptUsageSection <session-lines> - the receipt's runtime section, drawn from every session
# the item was worked in. Mirrors ns_receipt_usage_section line for line.
function Get-NSReceiptUsageSection {
    param([AllowEmptyCollection()][string[]]$Data = @())
    $dash = [string][char]0x2014
    $arrow = [string][char]0x2192
    $tot = @([long]0, [long]0, [long]0, [long]0, [long]0)
    $have = @($false, $false, $false, $false, $false)
    $off = @($false, $false, $false, $false, $false)
    $miss = @($false, $false, $false, $false, $false)
    $shared = @($false, $false, $false, $false, $false)
    $sharedKeys = New-Object Collections.Generic.List[string]
    $sharedTurns = New-Object Collections.Generic.List[object]
    $dims = @('input', 'output', 'cache_write', 'cache_read', 'reasoning')
    $twork = [long]0; $tpause = [long]0; $twall = [long]0
    $havework = $false; $offwork = $false; $havepause = $false; $offpause = $false
    $first = $null; $last = $null; $lastWhy = ''
    $hostsSeen = New-Object Collections.Generic.List[string]
    $rows = New-Object Collections.Generic.List[string]
    $rowsPlain = New-Object Collections.Generic.List[string]
    $handoffs = New-Object Collections.Generic.List[string]
    $prevHost = ''; $prevEnd = ''; $prevCommits = ''; $prevNote = ''
    $budget = ''
    $budgetEvents = New-Object Collections.Generic.List[string]
    $n = 0
    $scale = { param([long]$v) Get-NSUsageScale ([string]$v) }
    # A helper or reviewer run is named from its coordinator. A tick the coordinator recorded as
    # zero, once one of those runs worked the item, reported no figure.
    $hasOther = $false
    $ownerGuess = ''
    foreach ($line in $Data) {
        $runName = Get-NSSessionExtra $line 'run'
        if ($runName.Contains('-helper-')) {
            $hasOther = $true
            $ownerGuess = $runName.Substring(0, $runName.IndexOf('-helper-'))
        }
        elseif ($runName.Contains('-review-')) {
            $hasOther = $true
            $ownerGuess = $runName.Substring(0, $runName.IndexOf('-review-'))
        }
    }
    foreach ($line in $Data) {
        if ($line.Trim().Length -eq 0) { continue }
        $f = @($line -split '\s+' | Where-Object { $_.Length -gt 0 })
        if ($f.Count -lt 7) { continue }
        $n++
        $sid = $f[0]; $start = $f[1]; $end = $f[2]; $work = $f[3]; $ended = $f[6]
        $vals = @($f[4], $f[5], (Get-NSSessionExtra $line 'cw'), (Get-NSSessionExtra $line 'cr'), (Get-NSSessionExtra $line 'rea'))
        $runName = Get-NSSessionExtra $line 'run'
        # A coordinator session that only closed the item, and wrote nothing but zeros, has no
        # figures. Adding those zeros would make the item look measured.
        $blankZero = $hasOther -and $ended -ceq 'ticked' -and ($runName.Length -eq 0 -or $runName -ceq $ownerGuess)
        if ($blankZero) {
            foreach ($raw in $vals) {
                if ($raw -cmatch '^[0-9]+$' -and $raw -cne '0') { $blankZero = $false }
            }
        }
        if ($blankZero) {
            for ($zi = 0; $zi -lt 5; $zi++) { if ($vals[$zi] -ceq '0') { $vals[$zi] = '-' } }
        }
        $paused = Get-NSSessionExtra $line 'paused'
        $why = ConvertFrom-NSReceiptEncoded (Get-NSSessionExtra $line 'why')
        $hostKey = Get-NSSessionExtra $line 'host'
        $effort = Get-NSSessionExtra $line 'effort'
        $commits = Get-NSSessionExtra $line 'commits'
        $note = ConvertFrom-NSReceiptEncoded (Get-NSSessionExtra $line 'note')
        $limitText = Get-NSSessionExtra $line 'limit'
        if ($limitText.Length -gt 0) { $budget = ConvertFrom-NSReceiptEncoded $limitText }
        foreach ($lv in @('soft', 'hard')) {
            $atLimit = Get-NSSessionExtra $line $lv
            if ($atLimit.Length -eq 0) { continue }
            $whenLimit = Get-NSLocalTime $atLimit
            $budgetLine = '- ' + $lv + ' limit reached ' + $(if ($whenLimit) { $whenLimit } else { $dash })
            if ($lv -ceq 'hard' -and $ended -ceq 'stopped') { $budgetLine += '; closed as stopped' }
            $budgetEvents.Add($budgetLine)
        }
        $cells = ''
        $own = ''
        $sharedUnion = ''
        foreach ($t in (Get-NSSessionTurns $line)) {
            if ($t.Length -eq 0) { continue }
            $tp = $t.Split('/')
            if ($tp.Count -ge 3) {
                $tkey = $tp[0]; $tfields = $tp[1]; $titems = ($tp[2..($tp.Count - 1)] -join '/')
                $legacy = $false
            }
            else {
                # A session recorded before turns were attributed carries the turn's reading and the
                # items that shared it, and no identity: it is one shared turn of its own.
                $tkey = 'legacy:' + $t; $tfields = $t; $legacy = $true
                $with = ConvertFrom-NSReceiptEncoded (Get-NSSessionExtra $line 'with')
                $titems = (@($with -split '; ' | Where-Object { $_.Length -gt 0 } | ForEach-Object { ConvertTo-NSUsageTurnEncoded $_ }) -join ';')
            }
            if ($legacy -or $titems.Contains(';')) {
                $sharedUnion = Add-NSUsageFields $sharedUnion $tfields
                if (-not $sharedKeys.Contains($tkey)) {
                    $sharedKeys.Add($tkey)
                    $sharedTurns.Add(@($tkey, $tfields, $titems, $legacy))
                }
            }
            else { $own = Add-NSUsageFields $own $tfields }
        }
        for ($i = 0; $i -lt 5; $i++) {
            $v = $vals[$i]; $num = [long]0
            # A Cursor turn that covered only this item is its own reading. Mirrors ns_receipt_usage_section.
            $d = Get-NSUsageField $own $dims[$i]
            if ($v -cne 'off' -and $d.Length -gt 0) {
                if ($v -cmatch '^[0-9]+$') { $v = [string]([long]$v + [long]$d) } else { $v = $d }
            }
            # One that covered several is shared: this item's part of it has no figure.
            if ($v -cne 'off' -and (Get-NSUsageField $sharedUnion $dims[$i]).Length -gt 0) {
                $shared[$i] = $true
                if ($v -cmatch '^[0-9]+$' -and $v -cne '0') {
                    $num = [long]$v; $tot[$i] += $num; $have[$i] = $true
                    $cells += ' | ' + (& $scale $num) + ' + not attributable'
                }
                else { $cells += ' | not attributable' }
                continue
            }
            if ($v -ceq 'off') { $off[$i] = $true; $cells += ' | off' }
            elseif ($v.Length -eq 0) { $miss[$i] = $true; $cells += ' | ' + $dash }
            elseif ($v -cnotmatch '^[0-9]+$' -or -not [long]::TryParse($v, [ref]$num)) { $miss[$i] = $true; $cells += ' | unavailable' }
            else { $tot[$i] += $num; $have[$i] = $true; $cells += ' | ' + (& $scale $num) }
        }
        $w = [long]0
        if ($work -ceq 'off') { $offwork = $true; $wcell = 'off' }
        elseif ($work -cnotmatch '^[0-9]+$') { $wcell = 'unavailable' }
        else { $w = [long]$work; $twork += $w; $havework = $true; $wcell = Get-NSUsageDuration $work }
        if ($paused -ceq 'off') { $offpause = $true; $pcell = 'off' }
        elseif ($paused.Length -eq 0) { $pcell = $dash }
        elseif ($paused -cnotmatch '^[0-9]+$') { $pcell = 'unavailable' }
        elseif ($paused -ceq '0') { $havepause = $true; $pcell = $dash }
        else {
            $tpause += [long]$paused; $havepause = $true; $pcell = Get-NSUsageDuration $paused
            if ($why.Length -gt 0) { $lastWhy = $why }
        }
        if ($start -cmatch '^[0-9]+$') { if ($null -eq $first -or [long]$start -lt $first) { $first = [long]$start } }
        if ($end -cmatch '^[0-9]+$') {
            if ($null -eq $last -or [long]$end -gt $last) { $last = [long]$end }
            if ($start -cmatch '^[0-9]+$') { $twall += [long]$end - [long]$start }
        }
        if ($hostKey.Length -gt 0) {
            $seenKey = $hostKey + "`t" + $effort
            if (-not $hostsSeen.Contains($seenKey)) { $hostsSeen.Add($seenKey) }
        }
        $sidCell = $(if ($sid -ceq '-') { $dash } else { $sid.Substring(0, [math]::Min(8, $sid.Length)) })
        $from = Get-NSLocalTime $start; $to = Get-NSLocalTime $end
        $hostCellRow = $(if ($hostKey.Length -gt 0) { Get-NSSessionRanWords $hostKey $effort } else { $dash })
        $startCell = $(if ($from) { $from } else { $dash })
        $endCell = $(if ($to) { $to } else { $dash })
        $endedCell = $ended.Replace('-', ' ')
        # One row two ways: with the token cells, and without them for a receipt that holds no figure.
        $rowLead = ('| {0} | {1} | {2} | {3} | {4} | {5} | {6}' -f $n, $sidCell,
            $hostCellRow, $startCell, $endCell, $wcell, $pcell)
        $rowEnd = ' | ' + $endedCell + ' |'
        $rows.Add($rowLead + $cells + $rowEnd)
        $rowsPlain.Add($rowLead + $rowEnd)
        if ($prevHost.Length -gt 0 -and $hostKey.Length -gt 0 -and $prevHost -cne $hostKey) {
            $at = Get-NSLocalTime $prevEnd
            $h = ('- {0} {1} {2} {3} {4} {1} outgoing commits: {5}' -f $(if ($at) { $at } else { $dash }), $script:NSDot,
                (Get-NSSessionHostWords $prevHost), $arrow, (Get-NSSessionHostWords $hostKey),
                $(if ($prevCommits.Length -gt 0) { $prevCommits.Replace(',', ', ') } else { 'none' }))
            if ($prevNote.Length -gt 0) { $h += ' ' + $script:NSDot + ' last note: ' + $prevNote }
            $handoffs.Add($h)
        }
        if ($hostKey.Length -gt 0) { $prevHost = $hostKey }
        $prevEnd = $end; $prevCommits = $commits; $prevNote = $note
    }
    $total = {
        param([int]$i)
        if ($shared[$i]) {
            if (-not $have[$i] -or $tot[$i] -eq 0) { return 'not attributable' }
            $s = Get-NSUsageScale ([string]$tot[$i])
            if ($miss[$i]) { $s += ' (partial)' }
            return $s + ' + not attributable'
        }
        if ($have[$i]) {
            $s = Get-NSUsageScale ([string]$tot[$i])
            if ($miss[$i]) { return $s + ' (partial)' }
            return $s
        }
        if ($off[$i]) { return 'off' }
        return 'unavailable'
    }
    $out = New-Object Collections.Generic.List[string]
    $out.Add('<!-- usage -->')
    $noFigure = $false
    if (-not ($have -contains $true) -and $off[0]) {
        $out.Add('**Tokens:** off')
    }
    else {
        $noFigure = -not ($have -contains $true)
        if ($noFigure) {
            $anyShared = $false
            foreach ($flag in $shared) { if ($flag) { $anyShared = $true } }
            if ($anyShared) { $out.Add('**Tokens:** not attributable to this item') }
            else { $out.Add('**Tokens:** unavailable') }
        }
        else {
            $out.Add('| Tokens | Amount |')
            $out.Add('| --- | ---: |')
        }
        $comment = @()
        foreach ($d in @(@('input', 0), @('cache_write', 2), @('cache_read', 3), @('output', 1), @('reasoning', 4))) {
            if (-not $noFigure) {
                $out.Add(('| {0} | {1} |' -f (Get-NSUsageDimLabel $d[0]), (& $total $d[1])))
            }
            $comment += $(if ($have[$d[1]]) { [string]$tot[$d[1]] } else { '-' })
        }
        # The pair is host/model<TAB>effort. This sentence names the host and the model.
        $hostline = (@($hostsSeen | ForEach-Object {
                    $pair = $_
                    $tabAt = $pair.IndexOf("`t")
                    if ($tabAt -ge 0) { $pair = $pair.Substring(0, $tabAt) }
                    $i = $pair.IndexOf('/')
                    if ($i -lt 0) { $pair }
                    else {
                        $h = $pair.Substring(0, $i); $m = $pair.Substring($i + 1)
                        $(if ($m -ceq '-') { $h } else { $h + ' ' + $m })
                    }
                }) -join '; ')
        if ($hostline.Length -eq 0) { $hostline = 'unknown' }
        $word = $(if ($n -eq 1) { 'session' } else { 'sessions' })
        $out.Add('')
        $out.Add('<!-- tokens ' + ($comment -join ' ') + ' -->')
        foreach ($st in $sharedTurns) {
            # A legacy turn's reading is already inside another session's own figure.
            if ($st[3]) { continue }
            $sc = @(foreach ($dim in @('input', 'cache_write', 'cache_read', 'output', 'reasoning')) {
                    $sv = Get-NSUsageField $st[1] $dim; $(if ($sv.Length -gt 0) { $sv } else { '-' }) })
            $out.Add('<!-- shared ' + (ConvertTo-NSUsageTurnEncoded $st[0]) + ' ' + ($sc -join ' ') + ' -->')
        }
        $out.Add(('{0} {1} {2} {3}. {4}' -f $hostline, $script:NSDot, $n, $word, (Get-NSUsageOverlap $hostline.Split(' ')[0])))
    }
    $out.Add('')
    if (-not $havework -and $offwork) {
        $out.Add('**Time:** off')
    }
    else {
        $out.Add('| Time | |')
        $out.Add('| --- | --- |')
        $out.Add('| working | ' + (Get-NSUsageDuration ([string]$twork)) + ' |')
        if ($tpause -gt 0) {
            $out.Add('| paused | ' + (Get-NSUsageDuration ([string]$tpause)) + $(if ($lastWhy.Length -gt 0) { ' (' + $lastWhy + ')' } else { '' }) + ' |')
        }
        $out.Add('| wall | ' + (Get-NSUsageDuration ([string]$twall)) + ' |')
        if ($null -ne $first -and $null -ne $last) {
            $out.Add('| span | ' + (Get-NSLocalTime ([string]$first)) + ' ' + $arrow + ' ' + (Get-NSLocalTime ([string]$last)) + ' |')
        }
    }
    $word = $(if ($n -eq 1) { 'session' } else { 'sessions' })
    $out.Add('')
    $out.Add('**Sessions**')
    $out.Add('')
    $hostCell = Join-NSSessionRanLines $hostsSeen.ToArray()
    if ($hostCell.Length -eq 0) { $hostCell = $dash }
    $workTotal = $(if ($havework) { Get-NSUsageDuration ([string]$twork) } elseif ($offwork) { 'off' } else { 'unavailable' })
    $pauseTotal = $(if ($tpause -gt 0) { Get-NSUsageDuration ([string]$tpause) } elseif ($havepause) { $dash } elseif ($offpause) { 'off' } else { 'unavailable' })
    if ($noFigure) {
        $out.Add('| # | Shift | Host ' + $script:NSDot + ' model ' + $script:NSDot + ' effort | Start | End | Working | Paused | Ended |')
        $out.Add('| --- | --- | --- | --- | --- | --- | --- | --- |')
        foreach ($r in $rowsPlain) { $out.Add($r) }
    }
    else {
        $out.Add('| # | Shift | Host ' + $script:NSDot + ' model ' + $script:NSDot + ' effort | Start | End | Working | Paused | Input | Output | Cache write | Cache read | Reasoning | Ended |')
        $out.Add('| --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |')
        foreach ($r in $rows) { $out.Add($r) }
    }
    $totalRow = ('| **Total** | {0} {1} | {2} |  |  | **{3}** | **{4}**' -f $n, $word, $hostCell, $workTotal, $pauseTotal)
    if (-not $noFigure) {
        for ($i = 0; $i -lt 5; $i++) { $totalRow += ' | **' + (& $total $i) + '**' }
    }
    $out.Add($totalRow + ' |  |')
    if ($sharedTurns.Count -gt 0) {
        $out.Add('')
        $out.Add('**Shared turn**')
        $out.Add('')
        $out.Add('Cursor reports usage once per agent turn. A turn that covers several items is one reading: it is shown on each of their receipts, not split between them, and counted once in the receipts index.')
        $out.Add('')
        foreach ($st in $sharedTurns) {
            $words = Get-NSTurnItemsWords $st[2]
            if ($st[3]) {
                $out.Add('- ' + (Get-NSReceiptTurnWords $st[1]) + ' across this item' + $(if ($words.Length -gt 0) { ' and ' + $words } else { '' }) + ', not split by item.')
            }
            else { $out.Add('- ' + (Get-NSReceiptTurnWords $st[1]) + ' across items ' + $words + ', not split by item.') }
        }
    }
    if ($handoffs.Count -gt 0) {
        $out.Add('')
        $out.Add('**Handoffs**')
        $out.Add('')
        foreach ($h in $handoffs) { $out.Add($h) }
    }
    if ($budgetEvents.Count -gt 0) {
        $out.Add('')
        $out.Add('**Budget** `' + $budget + '`')
        $out.Add('')
        foreach ($e in $budgetEvents) { $out.Add($e) }
    }
    $out.Add('')
    $out.Add('<!-- session-data')
    foreach ($line in $Data) { if ($line.Trim().Length -gt 0) { $out.Add($line) } }
    $out.Add('-->')
    $out.Add('<!-- /usage -->')
    return , $out.ToArray()
}

# Test-NSReceiptRuntimeLine <line> - a line one of the stacked usage blocks of an older receipt wrote.
function Test-NSReceiptRuntimeLine {
    param([AllowEmptyString()][string]$Line)
    return ($Line.StartsWith('**Usage:**') -or $Line.StartsWith('**Duration:**') -or $Line -ceq '**Tokens:** off' -or
        $Line -ceq '**Time:** off' -or $Line -cmatch '^  (Source:|Cache reads|The input figure|Cached input|Overlap between)' -or
        $Line -cmatch '^\| (Tokens|Time) \|' -or $Line.StartsWith('| ---') -or
        $Line -cmatch '^\| (input|cache [a-z]+|output|reasoning|working|paused|wall|span) \|' -or
        $Line.StartsWith('<!-- tokens ') -or $Line -match (' ' + [regex]::Escape($script:NSDot) + ' [0-9]+ segments?\.'))
}

# Add-NSReceiptSession <receipt> <label> <shift-id> <start> <end> <working-sec> <input> <output>
# <ended> [extras] - add one session to the item's receipt and redraw its runtime section, under the
# heading, after the navigation line when the receipt has one, in place. An older receipt is folded
# in on its first redraw. Mirrors ns_receipt_add_session.
function Add-NSReceiptSession {
    param(
        [Parameter(Mandatory = $true)][string]$Receipt, [Parameter(Mandatory = $true)][string]$Label,
        [string]$Shift = '-', [string]$Start = '', [string]$End = '', [string]$Work = '0',
        [string]$In = '-', [string]$Out = '-', [string]$Ended = 'ticked', [string]$Extras = ''
    )
    if (Test-NSReparsePoint $Receipt) { return }
    $data = New-Object Collections.Generic.List[string]
    foreach ($prior in (Get-NSReceiptSessionData $Receipt)) { $data.Add($prior) }
    if ($data.Count -eq 0) { foreach ($prior in (Get-NSReceiptLegacySessions $Receipt)) { $data.Add($prior) } }
    $row = ('{0} {1} {2} {3} {4} {5} {6}' -f $Shift, $Start, $End, $Work, $In, $Out, $Ended)
    if ($Extras.Length -gt 0) { $row += ' ' + $Extras }
    # Which run worked the session: the shift's own, or a helper writing into its receipts.
    if (-not [string]::IsNullOrEmpty($env:NIGHTSHIFT_RUN) -and (Get-NSSessionExtra $row 'run').Length -eq 0) {
        $row += ' run=' + $env:NIGHTSHIFT_RUN
    }
    $key = Get-NSSessionExtra $row 'checkpoint'
    foreach ($prior in $data) {
        if ($prior -ceq $row -or ($key.Length -gt 0 -and (Get-NSSessionExtra $prior 'checkpoint') -ceq $key)) {
            Sync-NSReceiptSessions $Receipt
            return
        }
    }
    $data.Add($row)
    Update-NSReceiptSessionIgnore $Receipt
    $file = Get-NSReceiptSessionFile $Receipt
    if ($file.Length -gt 0) { Write-NSReceiptSessionState ($file + '.pending') (@($Label) + $data.ToArray()) }
    Set-NSReceiptSessions $Receipt $data.ToArray()
    Update-NSReceiptSessionView $Receipt $Label $data.ToArray()
    if ($file.Length -gt 0) { Remove-Item -LiteralPath ($file + '.pending') -Force }
}

# Set-NSReceiptTurns <receipt> <label> <checkpoint> <turns> - give the session that closed at
# <checkpoint> the Cursor turns that cover it. Setting them again replaces them, so a turn read twice
# is never counted twice. Mirrors ns_receipt_set_turns.
function Set-NSReceiptTurns {
    param(
        [Parameter(Mandatory = $true)][string]$Receipt, [Parameter(Mandatory = $true)][string]$Label,
        [Parameter(Mandatory = $true)][string]$Checkpoint, [AllowEmptyCollection()][string[]]$Turns = @(),
        [AllowEmptyString()][string]$Model = ''
    )
    if (-not (Test-Path -LiteralPath $Receipt -PathType Leaf) -or (Test-NSReparsePoint $Receipt)) { return }
    # Assign the returned array. @() does not unwrap it, so every session would arrive as one value.
    $data = Get-NSReceiptSessionData $Receipt
    if ($null -eq $data -or $data.Count -eq 0) { return }
    $changed = $false
    $new = New-Object Collections.Generic.List[string]
    foreach ($line in $data) {
        $f = @($line -split '\s+' | Where-Object { $_.Length -gt 0 })
        if (@($f | Select-Object -Skip 7) -cnotcontains ('checkpoint=' + $Checkpoint)) { $new.Add($line); continue }
        $row = @($f | Select-Object -First 7) + @($f | Select-Object -Skip 7 | Where-Object { $_ -cnotmatch '^(turn|with)=' })
        if ($Model -cmatch '^[A-Za-z0-9._:+-]+$') {
            $stamped = $false
            $fixed = New-Object Collections.Generic.List[string]
            foreach ($part in $row) {
                if ($part.StartsWith('host=', [StringComparison]::Ordinal)) {
                    $stamped = $true
                    $bits = $part.Substring(5).Split('+')
                    for ($i = 0; $i -lt $bits.Length; $i++) {
                        if (@('cursor', 'cursor/-', 'cursor/unknown', 'cursor/') -ccontains $bits[$i]) {
                            $bits[$i] = 'cursor/' + $Model
                        }
                    }
                    $fixed.Add('host=' + ($bits -join '+'))
                }
                else { $fixed.Add([string]$part) }
            }
            if (-not $stamped) { $fixed.Add('host=cursor/' + $Model) }
            $row = @($fixed)
        }
        foreach ($t in $Turns) { if ($t.Length -gt 0) { $row += 'turn=' + $t } }
        $joined = $row -join ' '
        if ($joined -cne $line) { $changed = $true }
        $new.Add($joined)
    }
    if (-not $changed) { return }
    Update-NSReceiptSessionIgnore $Receipt
    $file = Get-NSReceiptSessionFile $Receipt
    if ($file.Length -gt 0) { Write-NSReceiptSessionState ($file + '.pending') (@($Label) + $new.ToArray()) }
    Set-NSReceiptSessions $Receipt $new.ToArray()
    Update-NSReceiptSessionView $Receipt $Label $new.ToArray()
    if ($file.Length -gt 0) { Remove-Item -LiteralPath ($file + '.pending') -Force }
}

# Get-NSSessionTurns <session-line> - every Cursor turn the session carries. Mirrors ns_session_turns.
function Get-NSSessionTurns {
    param([AllowEmptyString()][string]$Line)
    $f = @($Line -split '\s+' | Where-Object { $_.Length -gt 0 })
    return , @($f | Select-Object -Skip 7 | Where-Object { $_.StartsWith('turn=', [StringComparison]::Ordinal) } |
            ForEach-Object { $_.Substring(5) })
}

# Get-NSTurnItemsWords <encoded-items> - a turn's items as a person reads them. Mirrors
# _ns_turn_items_words.
function Get-NSTurnItemsWords {
    param([AllowEmptyString()][string]$Items)
    return (@($Items.Split(';') | Where-Object { $_.Length -gt 0 } | ForEach-Object { ConvertFrom-NSUsageTurnEncoded $_ }) -join ', ')
}

# Get-NSReceiptTurnWords <fields> - a turn's reading as a person reads it. Mirrors ns_receipt_turn_words.
function Get-NSReceiptTurnWords {
    param([AllowEmptyString()][string]$Fields)
    $words = @()
    foreach ($d in @('input', 'cache_write', 'cache_read', 'output', 'reasoning')) {
        $v = Get-NSUsageField $Fields $d
        if ($v.Length -gt 0) { $words += (Get-NSUsageDimLabel $d) + ' ' + (Get-NSUsageScale $v) }
    }
    if ($words.Count -eq 0) { return 'unavailable' }
    return ($words -join (' ' + $script:NSDot + ' '))
}

function Update-NSReceiptSessionView {
    param([string]$Receipt, [string]$Label, [string[]]$Data)
    if (Test-NSReparsePoint $Receipt) { throw 'receipt is a link' }
    $utf8 = New-Object Text.UTF8Encoding($false)
    $dir = Split-Path -Parent $Receipt
    $null = New-Item -ItemType Directory -Path $dir -Force
    $fresh = -not (Test-Path -LiteralPath $Receipt -PathType Leaf)
    if ($fresh) { [IO.File]::WriteAllText($Receipt, "# $Label`n", $utf8) }
    $stamp = [IO.File]::GetLastWriteTimeUtc($Receipt)
    $block = Get-NSReceiptUsageSection $Data
    $result = New-Object Collections.Generic.List[string]
    $skip = $false; $headed = $false; $top = $false; $done = $false; $pend = 0; $nav = $false
    foreach ($raw in [IO.File]::ReadAllLines($Receipt)) {
        $line = $raw.TrimEnd("`r")
        if ($raw.StartsWith('<!-- usage -->') -or $raw.StartsWith('<!-- sessions -->')) { $skip = $true; continue }
        if ($skip -and ($raw.StartsWith('<!-- /usage -->') -or $raw.StartsWith('<!-- /sessions -->'))) { $skip = $false; continue }
        if ($skip) { continue }
        if ($nav -and $line -ceq '<!-- /nightshift:nav -->') {
            $result.Add($raw); $result.Add('')
            if (-not $done) { foreach ($b in $block) { $result.Add($b) }; $done = $true }
            $nav = $false
            continue
        }
        if ($nav) { $result.Add($raw); continue }
        if (-not $headed -and $line.StartsWith('# ')) {
            $headed = $true; $top = $true
            $result.Add($raw)
            continue
        }
        if ($top -and $line -ceq '<!-- nightshift:nav -->') {
            $result.Add(''); $result.Add($raw); $nav = $true
            continue
        }
        if ($top -and ($line.Trim().Length -eq 0 -or (Test-NSReceiptRuntimeLine $line))) { continue }
        if ($top -and $line -cmatch '^Renamed from .* on [0-9]{4}-[0-9]{2}-[0-9]{2}\.$') {
            if (-not $done) { $result.Add(''); foreach ($b in $block) { $result.Add($b) }; $done = $true }
            $result.Add(''); $result.Add($raw)
            continue
        }
        if ($top) {
            $top = $false
            if (-not $done) { $result.Add(''); foreach ($b in $block) { $result.Add($b) }; $done = $true }
            $pend = 1
        }
        if ($raw.Trim().Length -eq 0) { $pend++; continue }
        while ($pend -gt 0) { $result.Add(''); $pend-- }
        $result.Add($raw)
    }
    if (-not $done) {
        $result.Add('')
        foreach ($b in $block) { $result.Add($b) }
    }
    $tmp = Join-Path $dir ('.receipt.' + [guid]::NewGuid().ToString('N'))
    try {
        [IO.File]::WriteAllText($tmp, (($result -join "`n") + "`n"), $utf8)
        if (-not $fresh) { [IO.File]::SetLastWriteTimeUtc($tmp, $stamp) }
        Move-Item -LiteralPath $tmp -Destination $Receipt -Force
    }
    finally { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
}

# Date: on the punch list, else the policy's createdAt in the local time zone of the host that
# runs the shift, else the local day the shift armed, else today. Mirrors ns_receipts_shift_date.
function Get-NSReceiptsShiftDate {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $punch = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list'
    if ((Test-Path -LiteralPath $punch -PathType Leaf) -and -not (Test-NSReparsePoint $punch)) {
        foreach ($line in [IO.File]::ReadAllLines($punch)) {
            if ($line -cmatch '^Date:[ \t]*(.+)$') { return $Matches[1].Trim() }
        }
    }
    $policy = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'shift-policy'
    if ((Test-Path -LiteralPath $policy -PathType Leaf) -and -not (Test-NSReparsePoint $policy)) {
        $text = [IO.File]::ReadAllText($policy)
        $parsed = [DateTimeOffset]::MinValue
        if ($text -cmatch '"createdAt"\s*:\s*"([^"]+)"' -and
            [DateTimeOffset]::TryParse($Matches[1], [Globalization.CultureInfo]::InvariantCulture,
                [Globalization.DateTimeStyles]::AssumeUniversal, [ref]$parsed)) {
            return $parsed.ToLocalTime().ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
        }
    }
    # A filed policy leaves the moment the shift armed, the local day the policy would have named.
    $marks = Get-NSUsageMarksPath (Join-Path $Workspace '.nightshift')
    if (Test-Path -LiteralPath $marks -PathType Leaf) {
        foreach ($line in [IO.File]::ReadAllLines($marks)) {
            $f = $line.Split("`t")
            if ($f.Length -ge 2 -and $f[1] -ceq 'arm' -and $f[0] -match '^[0-9]+$') {
                return [DateTimeOffset]::FromUnixTimeSeconds([long]$f[0]).ToLocalTime().ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
            }
        }
    }
    return [DateTimeOffset]::UtcNow.ToLocalTime().ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
}

# Get-NSReceiptLegacyCells <counted-blocks> - Get-NSReceiptUsageCells for an older receipt's stacked
# blocks: the counted blocks summed, each measurement off only when every block says so. Mirrors
# _ns_receipt_legacy_cells.
function Get-NSReceiptLegacyCells {
    param([AllowEmptyCollection()][object[]]$Blocks = @())
    $dash = [string][char]0x2014
    $cells = @{
        In = [long]0; CacheWrite = [long]0; CacheRead = [long]0; Out = [long]0; Reasoning = [long]0
        Work = [long]0; Pause = [long]0; Sum = [long]0; Tokens = $dash; Time = $dash
        Measured = '00000'; Shared = @()
    }
    $tokens = 0; $tokoff = 0; $times = 0; $timeoff = 0
    foreach ($b in $Blocks) {
        if ($b.Tok -ceq 'off') { $tokoff++ }
        elseif ($b.Tok.Length -gt 0) {
            $t = @($b.Tok.Trim() -split '\s+')
            $cells['In'] += [long]$t[0]; $cells['CacheWrite'] += [long]$t[1]; $cells['CacheRead'] += [long]$t[2]
            $cells['Out'] += [long]$t[3]; $cells['Reasoning'] += [long]$t[4]
            $tokens++
        }
        if ($b.TimeOff) { $timeoff++ }
        elseif ($b.Work.Length -gt 0) {
            $cells['Work'] += Get-NSUsageParseSeconds $b.Work
            $cells['Pause'] += Get-NSUsageParseSeconds $b.Pause
            $times++
        }
    }
    $cells['Sum'] = $cells['In'] + $cells['Out']
    if ($tokens -gt 0) {
        $cells['Measured'] = '11111'
        $cells['Tokens'] = ($script:NSUsageTokensFormat -f
            (Get-NSUsageScale ([string]$cells['In'])), (Get-NSUsageScale ([string]$cells['CacheWrite'])),
            (Get-NSUsageScale ([string]$cells['CacheRead'])), (Get-NSUsageScale ([string]$cells['Out'])),
            (Get-NSUsageScale ([string]$cells['Reasoning'])))
    }
    elseif ($tokoff -gt 0) { $cells['Tokens'] = 'off' }
    if ($times -gt 0) { $cells['Time'] = Get-NSReceiptsTimeCell ([long]$cells['Work']) ([long]$cells['Pause']) }
    elseif ($timeoff -gt 0) { $cells['Time'] = 'off' }
    return $cells
}

# Get-NSReceiptExactTime <receipt> - working and paused seconds summed from the item's session
# records, the same figures the timeline's legend adds up; $null when no session carries a working
# figure. Mirrors _ns_receipt_exact_time.
function Get-NSReceiptExactTime {
    param([Parameter(Mandatory = $true)][string]$Receipt)
    $work = [long]0; $pause = [long]0; $seen = $false
    $records = Get-NSReceiptSessionData $Receipt
    foreach ($line in @($records)) {
        $fields = @(([string]$line).Trim() -split '\s+')
        if ($fields.Count -lt 4 -or $fields[3] -cnotmatch '^[0-9]+$') { continue }
        $work += [long]$fields[3]; $seen = $true
        foreach ($field in @($fields | Select-Object -Skip 4)) {
            if ($field -cmatch '^paused=([0-9]+)$') { $pause += [long]$Matches[1] }
        }
    }
    if (-not $seen) { return $null }
    return @{ Work = $work; Pause = $pause }
}

function Get-NSReceiptUsageCells {
    param([Parameter(Mandatory = $true)][string]$Path)
    $dash = [string][char]0x2014
    $cells = @{
        In = [long]0; CacheWrite = [long]0; CacheRead = [long]0; Out = [long]0; Reasoning = [long]0
        Work = [long]0; Pause = [long]0; Sum = [long]0; Tokens = $dash; Time = $dash
        Measured = '00000'; Shared = @()
    }
    $file = $Path
    if ((Test-Path -LiteralPath $file -PathType Leaf) -and -not (Test-NSReparsePoint $file)) {
        $probe = [IO.File]::ReadAllText($file)
        if ($probe -notmatch 'exact:' -and $probe -notmatch '<!-- tokens ') {
            $sidecar = Join-Path (Split-Path -Parent $file) ('x-' + (Split-Path -Leaf $file))
            if ((Test-Path -LiteralPath $sidecar -PathType Leaf) -and -not (Test-NSReparsePoint $sidecar)) {
                $file = $sidecar
            }
        }
    }
    if ((Test-Path -LiteralPath $file -PathType Leaf) -and -not (Test-NSReparsePoint $file)) {
        $text = [IO.File]::ReadAllText($file)
        # The runtime section already totals every session; an older receipt with several stacked
        # blocks is read block by block, summing the sessions and skipping what a newer block holds.
        if ($text -cmatch '(?ms)^<!-- usage -->\r?\n(.*?)^<!-- \/usage -->') {
            $text = $Matches[1]
        }
        else {
            $legacy = Get-NSReceiptLegacyBlocks $file
            if ($legacy.Count -gt 1) { return (Get-NSReceiptLegacyCells $legacy) }
        }
        $parsed = $false
        if ($text -cmatch '(?m)^<!--\s*tokens\s+(.+?)-->') {
            $parts = @($Matches[1].Trim() -split '\s+')
            if ($parts.Count -ge 5) {
                $cells['Shared'] = Get-NSReceiptSharedReadings $text
                $sharedFlags = @($false, $false, $false, $false, $false)
                foreach ($sr in $cells['Shared']) {
                    $sp = $sr.Split(' ')
                    for ($j = 0; $j -lt 5; $j++) { if ($sp[$j + 1] -cmatch '^[0-9]+$') { $sharedFlags[$j] = $true } }
                }
                $nums = @()
                $words = @()
                $measured = ''
                $names = @('input', 'cache_write', 'cache_read', 'output', 'reasoning')
                for ($j = 0; $j -lt 5; $j++) {
                    $p = $parts[$j]
                    $n = 0L
                    if ($p -cmatch '^[0-9]+$' -and [long]::TryParse($p, [ref]$n)) {
                        $measured += '1'
                        $word = Get-NSUsageScale ([string]$n)
                        if ($sharedFlags[$j]) { $word += ' + not attributable' }
                    }
                    else {
                        $n = 0; $measured += '0'
                        $word = $(if ($sharedFlags[$j]) { 'not attributable' } else { 'unavailable' })
                    }
                    $nums += $n
                    $words += ($names[$j] + ' ' + $word)
                }
                $cells['In'] = $nums[0]
                $cells['CacheWrite'] = $nums[1]
                $cells['CacheRead'] = $nums[2]
                $cells['Out'] = $nums[3]
                $cells['Reasoning'] = $nums[4]
                $cells['Sum'] = $nums[0] + $nums[3]
                $cells['Measured'] = $measured
                $cells['Tokens'] = $(if ($measured -ceq '00000' -and $sharedFlags -notcontains $true) { 'unavailable' }
                    else { $words -join (' ' + $script:NSDot + ' ') })
                $parsed = $true
            }
        }
        if (-not $parsed -and $text -cmatch 'exact:\s*([0-9]+)\s*/\s*([0-9]+)\s*/\s*([0-9]+)\s*/\s*([0-9]+)\s*/\s*([0-9]+)') {
            $cells['In'] = [long]$Matches[1]
            $cells['CacheWrite'] = [long]$Matches[2]
            $cells['CacheRead'] = [long]$Matches[3]
            $cells['Out'] = [long]$Matches[4]
            $cells['Reasoning'] = [long]$Matches[5]
            $cells['Sum'] = [long]$Matches[1] + [long]$Matches[4]
            $cells['Measured'] = '11111'
            $cells['Tokens'] = ($script:NSUsageTokensFormat -f
                (Get-NSUsageScale $Matches[1]), (Get-NSUsageScale $Matches[2]),
                (Get-NSUsageScale $Matches[3]), (Get-NSUsageScale $Matches[4]),
                (Get-NSUsageScale $Matches[5]))
        }
        if ($text -cmatch '(?m)^\|\s*working\s*\|\s*([^|]+)\|') {
            $cells['Work'] = Get-NSUsageParseSeconds $Matches[1].Trim()
            if ($text -cmatch '(?m)^\|\s*paused\s*\|\s*([^|(]+)') {
                $cells['Pause'] = Get-NSUsageParseSeconds $Matches[1].Trim()
            }
            $cells['Time'] = Get-NSReceiptsTimeCell ([long]$cells['Work']) ([long]$cells['Pause'])
        }
        elseif ($text -cmatch '(?m)^\*\*Duration:\*\*\s*(.+)$') {
            $raw = $Matches[1].Trim()
            $workText = $raw
            if ($raw -match '^(.*) working') { $workText = $Matches[1].Trim() }
            elseif ($raw -match '^(.*) \(') { $workText = $Matches[1].Trim() }
            $cells['Work'] = Get-NSUsageParseSeconds $workText
            if ($raw -match 'paused ([^,)]+)') {
                $cells['Pause'] = Get-NSUsageParseSeconds $Matches[1].Trim()
            }
            $cells['Time'] = Get-NSReceiptsTimeCell ([long]$cells['Work']) ([long]$cells['Pause'])
        }
        if ($text -cmatch '(?m)^\| (input|output) \| unavailable \|' -and $cells['Measured'] -ceq '11111') {
            $cells['Tokens'] = 'unavailable'
            $cells['Measured'] = '00000'
        }
        # The text rounds an hour or more to the minute; the totals add the exact seconds.
        if ($cells['Time'] -cne $dash) {
            $exactTime = Get-NSReceiptExactTime $Path
            if ($null -ne $exactTime) {
                $cells['Work'] = [long]$exactTime['Work']
                $cells['Pause'] = [long]$exactTime['Pause']
                $cells['Time'] = Get-NSReceiptsTimeCell ([long]$cells['Work']) ([long]$cells['Pause'])
            }
        }
        # A measurement the owner turned off says so, rather than reading as one nobody reported.
        if ($text -cmatch '(?m)^\*\*Tokens:\*\* off\r?$') { $cells['Tokens'] = 'off' }
        if ($text -cmatch '(?m)^\*\*Time:\*\* off\r?$') { $cells['Time'] = 'off' }
        if ($cells['Tokens'] -ceq 'off') { $cells['Measured'] = '00000' }
    }
    return $cells
}

# Get-NSReceiptSharedReadings <section-text> - the shared Cursor turns a runtime section lists, one
# `<identity> <input> <cache-write> <cache-read> <output> <reasoning>` line each. Mirrors
# ns_receipt_shared_readings.
function Get-NSReceiptSharedReadings {
    param([AllowEmptyString()][string]$Text)
    $out = New-Object Collections.Generic.List[string]
    foreach ($m in [regex]::Matches($Text, '(?m)^<!-- shared ([^ ]+)((?: [0-9-]+){5}) -->\r?$')) {
        $out.Add($m.Groups[1].Value + $m.Groups[2].Value)
    }
    return , $out.ToArray()
}

function Get-NSUsageParseSeconds {
    param([AllowEmptyString()][string]$Text)
    $h = 0; $m = 0; $s = 0
    if ($Text -cmatch '([0-9]+)h') { $h = [int]$Matches[1] }
    if ($Text -cmatch '([0-9]+)m') { $m = [int]$Matches[1] }
    if ($Text -cmatch '([0-9]+)s') { $s = [int]$Matches[1] }
    return [long]($h * 3600 + $m * 60 + $s)
}

# Get-NSReceiptsMorningNames <directory> - the shift summaries filed there, ordinal order.
function Get-NSReceiptsMorningNames {
    param([Parameter(Mandatory = $true)][string]$Directory)
    $names = New-Object Collections.Generic.List[string]
    if ((Test-NSReparsePoint $Directory) -or -not (Test-Path -LiteralPath $Directory -PathType Container)) {
        return , $names.ToArray()
    }
    foreach ($file in @(Get-ChildItem -LiteralPath $Directory -File -Force -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $name = $file.Name
        if (-not $name.StartsWith('morning-', [StringComparison]::Ordinal)) { continue }
        if (-not $name.EndsWith('.md', [StringComparison]::Ordinal)) { continue }
        if ($name.EndsWith('.original.md', [StringComparison]::Ordinal)) { continue }
        $names.Add($name)
    }
    $sorted = $names.ToArray()
    [Array]::Sort($sorted, [StringComparer]::Ordinal)
    return , $sorted
}

# Test-NSShiftMapPage <receipts-dir> - true when the folder holds the shift's file map.
function Test-NSShiftMapPage {
    param([Parameter(Mandatory = $true)][string]$Directory)
    $page = Join-Path $Directory 'shift-map.md'
    return ((Test-Path -LiteralPath $page -PathType Leaf) -and -not (Test-NSReparsePoint $page))
}

# Get-NSReceiptsOwnerRun <receipts-dir> - the run whose receipts a folder holds, live under
# runs/<run>/receipts or filed the same way; empty for a workspace that keeps one shift. Mirrors
# ns_receipts_owner_run.
function Get-NSReceiptsOwnerRun {
    param([Parameter(Mandatory = $true)][string]$Directory)
    $dir = $Directory.Replace('\', '/').TrimEnd('/')
    if ($dir -cmatch '/runs/([^/]+)/receipts$') { return $Matches[1] }
    return ''
}

# Format-NSModelName <model> - a Claude model id as a person reads it (claude-opus-5-5 is Opus 5.5);
# any other model as it is.
function Format-NSModelName {
    param([AllowEmptyString()][string]$Model)
    if (-not $Model.StartsWith('claude-', [StringComparison]::Ordinal)) { return $Model }
    $m = $Model.Substring(7) -creplace '-[0-9]{8}$', ''
    $p = @($m -split '-')
    $out = $p[0].Substring(0, 1).ToUpperInvariant() + $p[0].Substring(1)
    if ($p.Count -gt 1) { $out += ' ' + (($p | Select-Object -Skip 1) -join '.') }
    return $out
}

# Get-NSReceiptSpanFacts <receipt> <owner-run> - what an item's sessions say about when and by whom
# it was worked: Start and End (epoch seconds, 0 when none), Models and Workers. The model is the
# one that did the work. A coordinator session that only merged or ticked the item, when a helper
# or reviewer also worked it, adds no model. A helper or reviewer whose model was not recorded is
# named by its host. Mirrors ns_receipt_span_facts.
function Get-NSReceiptSpanFacts {
    param([Parameter(Mandatory = $true)][string]$Receipt, [AllowEmptyString()][string]$Owner = '')
    $facts = [pscustomobject]@{ Start = [long]0; End = [long]0; Models = ''; Workers = '' }
    $models = New-Object Collections.Generic.List[string]
    $workers = New-Object Collections.Generic.List[string]
    $sessions = New-Object Collections.Generic.List[object]
    $other = $false
    foreach ($row in (Get-NSReceiptSessionData $Receipt)) {
        $f = @($row -split '\s+' | Where-Object { $_.Length -gt 0 })
        if ($f.Count -lt 3) { continue }
        $start = [long]0; $end = [long]0
        if (-not [long]::TryParse($f[1], [ref]$start) -or -not [long]::TryParse($f[2], [ref]$end)) { continue }
        if ($facts.Start -eq 0 -or $start -lt $facts.Start) { $facts.Start = $start }
        if ($end -gt $facts.End) { $facts.End = $end }
        $run = Get-NSSessionExtra $row 'run'
        $ended = $(if ($f.Count -gt 6) { $f[6] } else { '' })
        if ($run.Length -gt 0 -and $run -cne $Owner) { $other = $true }
        $sessions.Add([pscustomobject]@{
            Run = $run; Ended = $ended; Host = (Get-NSSessionExtra $row 'host')
        })
    }
    foreach ($session in $sessions) {
        $book = $other -and $session.Ended -ceq 'ticked' -and ($session.Run.Length -eq 0 -or $session.Run -ceq $Owner)
        $helper = $session.Run.Length -gt 0 -and $session.Run -cne $Owner
        $parts = @($session.Host -split '\+' | Where-Object { $_.Length -gt 0 })
        if (-not $book) {
            foreach ($part in $parts) {
                $pair = @($part -split '/', 2)
                $hostBit = $(if ($pair.Count -gt 0) { $pair[0] } else { '' })
                $modelBit = $(if ($pair.Count -gt 1) { $pair[1] } else { '' })
                if (@('-', 'unknown') -ccontains $hostBit) { $hostBit = '' }
                if ($modelBit.Length -gt 0 -and @('-', 'unknown') -cnotcontains $modelBit) {
                    $name = Format-NSModelName $modelBit
                    if (-not $models.Contains($name)) { $models.Add($name) }
                }
                elseif ($helper -and $hostBit.Length -gt 0 -and -not $models.Contains($hostBit)) {
                    $models.Add($hostBit)
                }
            }
        }
        $hostName = ''
        if ($parts.Count -gt 0) { $hostName = @($parts[0] -split '/', 2)[0] }
        if (@('-', 'unknown') -ccontains $hostName) { $hostName = '' }
        $suffix = $(if ($hostName.Length -gt 0) { ' ' + [string][char]0x00B7 + ' ' + $hostName } else { '' })
        $worker = $(if ($session.Run.Length -eq 0 -or $session.Run -ceq $Owner) { 'main worker' }
            elseif ($session.Run -clike '*-review-*') { 'reviewer' + $suffix } else { 'helper' + $suffix })
        if (-not $workers.Contains($worker)) { $workers.Add($worker) }
    }
    $facts.Models = $models -join ' + '
    $facts.Workers = $workers -join ', '
    return $facts
}

# Format-NSIndexWorker <workers> <models> - the index Worker cell: who worked the item, and the
# model when one was recorded and is not already the host name in that cell. Mirrors _ns_index_workers.
function Format-NSIndexWorker {
    param([AllowEmptyString()][string]$Workers, [AllowEmptyString()][string]$Models)
    if ([string]::IsNullOrEmpty($Workers)) { return ([string][char]0x2014) }
    if (-not [string]::IsNullOrEmpty($Models) -and -not $Workers.Contains($Models)) {
        return ($Workers + ' ' + $script:NSDot + ' ' + $Models)
    }
    return $Workers
}

# Get-NSReceiptsRanLine <workspace> - every receipt session's host, model and effort, first seen,
# joined by ', '. Empty when no session names a host. Mirrors ns_receipts_ran_line.
function Get-NSReceiptsRanLine {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    $dir = ''
    try { $dir = Get-NSReceiptsDir $Workspace } catch { return '' }
    if ([string]::IsNullOrEmpty($dir) -or -not (Test-Path -LiteralPath $dir -PathType Container) -or (Test-NSReparsePoint $dir)) { return '' }
    $seen = New-Object 'System.Collections.Generic.List[string]'
    foreach ($file in @(Get-ChildItem -LiteralPath $dir -Filter '*.md' -File -Force -ErrorAction SilentlyContinue | Sort-Object Name)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $name = $file.Name
        if ($name -ceq 'README.md' -or $name -ceq 'shift-map.md' -or $name -ceq 'architecture.md' -or
            $name.StartsWith('morning-', [StringComparison]::Ordinal) -or
            $name.StartsWith('x-', [StringComparison]::Ordinal) -or
            $name.EndsWith('.original.md', [StringComparison]::Ordinal)) { continue }
        # An unreadable receipt is skipped, as the Bash reader ignores a file it cannot open.
        try { $rows = Get-NSReceiptSessionData $file.FullName } catch { continue }
        foreach ($row in $rows) {
            $hostKey = Get-NSSessionExtra $row 'host'
            if ([string]::IsNullOrEmpty($hostKey)) { continue }
            $piece = Get-NSSessionRanWords $hostKey (Get-NSSessionExtra $row 'effort')
            if ($piece.Length -gt 0 -and -not $seen.Contains($piece)) { $seen.Add($piece) }
        }
    }
    return ($seen -join ', ')
}

$script:NSModelColours = Join-Path $PSScriptRoot 'model-colours.tsv'
$script:NSModelColourKeys = $null

# Format-NSTimelinePx <hundredths> - a coordinate as digits and two decimals. Mirrors px() in
# state-receipts-timeline.awk.
function Format-NSTimelinePx {
    param([long]$Hundredths)
    if ($Hundredths -lt 0) { $Hundredths = [long]0 }
    $whole = [long][Math]::Truncate([decimal]$Hundredths / 100)
    $frac = [int]([decimal]$Hundredths % 100)
    return ('{0}.{1:d2}' -f $whole, $frac)
}

function ConvertTo-NSTimelineXml {
    param([AllowEmptyString()][string]$Text)
    if ($null -eq $Text) { $Text = '' }
    return $Text.Replace('&', '&amp;').Replace('<', '&lt;').Replace('>', '&gt;').Replace('"', '&quot;')
}

function Format-NSTimelineClock {
    param([long]$Epoch, [long]$Offset)
    $local = $Epoch + $Offset
    $sod = $local % 86400
    if ($sod -lt 0) { $sod += 86400 }
    $hh = [int][Math]::Floor($sod / 3600)
    $mm = [int][Math]::Floor(($sod % 3600) / 60)
    return ('{0:d2}:{1:d2}' -f $hh, $mm)
}

function Format-NSTimelineLegend {
    param([long]$Seconds)
    $h = [long][Math]::Floor($Seconds / 3600)
    $m = [int][Math]::Floor(($Seconds % 3600) / 60)
    return ('{0}h {1:d2}m' -f $h, $m)
}

function Get-NSTimelineStep {
    param([long]$Span)
    foreach ($step in @(60, 300, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200, 86400)) {
        if ($Span -le ([long]$step * 10)) { return [long]$step }
    }
    return [long]86400
}

function Get-NSTimeZoneOffset {
    param([long]$Epoch)
    $utc = [DateTimeOffset]::FromUnixTimeSeconds($Epoch).UtcDateTime
    return [int][TimeZoneInfo]::Local.GetUtcOffset($utc).TotalSeconds
}

function Get-NSTimelineModelName {
    param([AllowEmptyString()][string]$HostField, [bool]$Helper)
    if ($HostField.Length -eq 0) { return '' }
    $parts = @($HostField -split '\+' | Where-Object { $_.Length -gt 0 })
    if ($parts.Count -eq 0) { return '' }
    foreach ($part in $parts) {
        $hm = @($part -split '/', 2)
        $h = $(if ($hm.Count -gt 0) { [string]$hm[0] } else { '' })
        $m = $(if ($hm.Count -gt 1) { [string]$hm[1] } else { '' })
        if ($h -ceq '-' -or $h -ceq 'unknown') { $h = '' }
        if ($m.Length -gt 0 -and $m -cne '-' -and $m -cne 'unknown') { return (Format-NSModelName $m) }
    }
    $hm = @($parts[0] -split '/', 2)
    $h = $(if ($hm.Count -gt 0) { [string]$hm[0] } else { '' })
    if ($h -ceq '-' -or $h -ceq 'unknown' -or -not $Helper) { return '' }
    return $h
}

function Get-NSModelColour {
    param([AllowEmptyString()][string]$Name)
    if ($null -eq $script:NSModelColourKeys) {
        $script:NSModelColourKeys = New-Object Collections.Generic.List[string]
        $script:NSModelColourValues = New-Object Collections.Generic.List[string]
        $script:NSModelColourFallback = '#6B7280'
        if ((Test-Path -LiteralPath $script:NSModelColours -PathType Leaf) -and -not (Test-NSReparsePoint $script:NSModelColours)) {
            foreach ($line in [IO.File]::ReadAllLines($script:NSModelColours)) {
                if ($line.EndsWith("`r")) { $line = $line.Substring(0, $line.Length - 1) }
                if ($line.Length -eq 0 -or $line.StartsWith('#')) { continue }
                $bits = $line.Split("`t")
                if ($bits.Count -lt 2 -or $bits[0].Length -eq 0) { continue }
                if ($bits[0] -ceq 'default') { $script:NSModelColourFallback = $bits[1]; continue }
                $script:NSModelColourKeys.Add($bits[0].ToLowerInvariant())
                $script:NSModelColourValues.Add($bits[1])
            }
        }
    }
    $low = $Name.ToLowerInvariant()
    $best = [string]$script:NSModelColourFallback
    $bestl = 0
    for ($i = 0; $i -lt $script:NSModelColourKeys.Count; $i++) {
        $key = $script:NSModelColourKeys[$i]
        if ($low.IndexOf($key, [StringComparison]::Ordinal) -ge 0 -and $key.Length -gt $bestl) {
            $best = $script:NSModelColourValues[$i]
            $bestl = $key.Length
        }
    }
    return $best
}

function Add-NSTimelineTokens {
    param([AllowEmptyString()][string]$A, [AllowEmptyString()][string]$B, [AllowEmptyString()][string]$C)
    $sum = [long]0
    $script:NSTimelineTokenAny = $false
    foreach ($v in @($A, $B, $C)) {
        if ($v -cmatch '^[0-9]+$') { $sum += [long]$v; $script:NSTimelineTokenAny = $true }
    }
    return $sum
}

# Get-NSReceiptsTimeline <sessions> - the SVG of one row per item, each session a piece in its
# model's colour, and the summary of how long the items took. Svg is empty when nothing was drawn.
# Mirrors state-receipts-timeline.awk.
function Get-NSReceiptsTimeline {
    param(
        $Sessions,
        [AllowEmptyString()][string]$ShiftName = '',
        [AllowEmptyString()][string]$Date = '',
        [long]$TzOffset = 0
    )
    $empty = [pscustomobject]@{ Svg = ''; Summary = [string[]]@() }
    $dot = [string][char]0x00B7
    $en = [string][char]0x2013
    $gap = ' ' + $dot + ' '
    $raw = New-Object Collections.Generic.List[object]
    $hasOther = @{}
    foreach ($session in (Get-NSIndexItems $Sessions)) {
        if ($null -eq $session) { continue }
        $start = [long]0
        $end = [long]0
        if (-not [long]::TryParse([string]$session.Start, [ref]$start)) { continue }
        if (-not [long]::TryParse([string]$session.End, [ref]$end)) { continue }
        $work = [long]0
        [void][long]::TryParse([string]$session.Work, [ref]$work)
        $role = [string]$session.Role
        $label = [string]$session.Label
        if ($role -ceq 'other') { $hasOther[$label] = $true }
        $raw.Add([pscustomobject]@{
                Label = $label; Start = $start; End = $end; Work = $work; Role = $role
                Ended = [string]$session.Ended; Host = [string]$session.Host
                In = [string]$session.In; Cw = [string]$session.Cw; Cr = [string]$session.Cr; Out = [string]$session.Out
            })
    }
    if ($raw.Count -eq 0) { return $empty }
    $envLabel = New-Object Collections.Generic.List[string]
    $envS = New-Object Collections.Generic.List[long]
    $envE = New-Object Collections.Generic.List[long]
    $itemAt = New-Object Collections.Generic.List[object]
    $itemOrd = @{}
    $ss = New-Object Collections.Generic.List[long]
    $se = New-Object Collections.Generic.List[long]
    $sd = New-Object Collections.Generic.List[long]
    $sw = New-Object Collections.Generic.List[long]
    $sname = New-Object Collections.Generic.List[string]
    $sinOk = New-Object Collections.Generic.List[bool]
    $stin = New-Object Collections.Generic.List[long]
    $soutOk = New-Object Collections.Generic.List[bool]
    $stout = New-Object Collections.Generic.List[long]
    $draw = New-Object Collections.Generic.List[int]
    $mnames = New-Object Collections.Generic.List[string]
    $mwork = @{}
    $mtin = @{}
    $mtout = @{}
    $minOk = @{}
    $moutOk = @{}
    $seenModel = @{}
    $listedModel = @{}
    $allNames = New-Object Collections.Generic.List[string]
    foreach ($row in $raw) {
        if (-not $itemOrd.ContainsKey($row.Label)) {
            $itemOrd[$row.Label] = $envLabel.Count
            $envLabel.Add($row.Label)
            $envS.Add($row.Start)
            $envE.Add($row.End)
            $itemAt.Add((New-Object Collections.Generic.List[int]))
        }
        else {
            $ix = [int]$itemOrd[$row.Label]
            if ($row.Start -lt $envS[$ix]) { $envS.set_Item($ix, [long]$row.Start) }
            if ($row.End -gt $envE[$ix]) { $envE.set_Item($ix, [long]$row.End) }
        }
        # A coordinator's closing tick on an item a helper worked is not drawn. Every session counts
        # toward its model's legend total, and the legend lists a model that has a bar or a closing
        # tick that recorded tokens.
        $book = $hasOther.ContainsKey($row.Label) -and $row.Role -ceq 'owner' -and $row.Ended -ceq 'ticked'
        $name = Get-NSTimelineModelName $row.Host ($row.Role -ceq 'other')
        if ($name.Length -eq 0) { $name = 'unknown' }
        $tin = Add-NSTimelineTokens $row.In $row.Cw $row.Cr
        $tinOk = [bool]$script:NSTimelineTokenAny
        $outOk = $row.Out -cmatch '^[0-9]+$'
        $tout = $(if ($outOk) { [long]$row.Out } else { [long]0 })
        if (-not $book -or ($tin + $tout) -gt 0) { $listedModel[$name] = $true }
        if (-not $seenModel.ContainsKey($name)) {
            $seenModel[$name] = $true
            $allNames.Add($name)
            $mwork[$name] = [long]0
            $mtin[$name] = [long]0
            $mtout[$name] = [long]0
            $minOk[$name] = $false
            $moutOk[$name] = $false
        }
        $mwork[$name] = [long]$mwork[$name] + [long]$row.Work
        if ($tinOk) { $mtin[$name] = [long]$mtin[$name] + $tin; $minOk[$name] = $true }
        if ($outOk) { $mtout[$name] = [long]$mtout[$name] + $tout; $moutOk[$name] = $true }
        if ($book) { continue }
        $i = $ss.Count
        $ss.Add($row.Start)
        $se.Add($row.End)
        if ($row.End -le $row.Start) { $sd.Add($row.Start + 60) } else { $sd.Add($row.End) }
        $sw.Add($row.Work)
        $sname.Add($name)
        $sinOk.Add($tinOk)
        $stin.Add($tin)
        $soutOk.Add([bool]$outOk)
        $stout.Add($tout)
        $ix = [int]$itemOrd[$row.Label]
        $itemAt[$ix].Add($i)
        $draw.Add($i)
    }
    foreach ($name in $allNames) { if ($listedModel.ContainsKey($name)) { $mnames.Add($name) } }
    for ($i = 0; $i -lt $envE.Count; $i++) {
        if ($envE[$i] -le $envS[$i]) { $envE.set_Item($i, [long]($envS[$i] + 60)) }
    }
    $order = New-Object Collections.Generic.List[int]
    for ($i = 0; $i -lt $envLabel.Count; $i++) { $order.Add($i) }
    for ($i = 1; $i -lt $order.Count; $i++) {
        $v = $order[$i]
        $j = $i - 1
        while ($j -ge 0 -and $envS[$order[$j]] -gt $envS[$v]) {
            $order.set_Item($j + 1, $order[$j])
            $j--
        }
        $order.set_Item($j + 1, $v)
    }
    $total = [long]0
    foreach ($ix in $order) { $total += $envE[$ix] - $envS[$ix] }
    $cs = $envS[$order[0]]
    $ce = $envE[$order[0]]
    $took = [long]0
    for ($i = 1; $i -lt $order.Count; $i++) {
        $v = $order[$i]
        if ($envS[$v] -le $ce) { if ($envE[$v] -gt $ce) { $ce = $envE[$v] } }
        else { $took += $ce - $cs; $cs = $envS[$v]; $ce = $envE[$v] }
    }
    $took += $ce - $cs
    $peak = 1
    for ($i = 0; $i -lt $envLabel.Count; $i++) {
        $c = 0
        for ($j = 0; $j -lt $envLabel.Count; $j++) {
            if ($envS[$j] -le $envS[$i] -and $envE[$j] -gt $envS[$i]) { $c++ }
        }
        if ($c -gt $peak) { $peak = $c }
    }
    $tookLine = ('Took {0}. One after another it would have taken {1}.' -f (Get-NSUsageDuration ([string]$took)), (Get-NSUsageDuration ([string]$total)))
    if ($peak -gt 1) { $tookLine += (' At most {0} at once.' -f $peak) }
    $summary = @($tookLine, 'In includes cached context re-read on every turn.')
    if ($draw.Count -eq 0) { return [pscustomobject]@{ Svg = ''; Summary = [string[]]$summary } }
    $mord = New-Object Collections.Generic.List[int]
    for ($i = 0; $i -lt $mnames.Count; $i++) { $mord.Add($i) }
    for ($i = 1; $i -lt $mord.Count; $i++) {
        $v = $mord[$i]
        $j = $i - 1
        while ($j -ge 0 -and (Test-NSTimelineModelAfter $mnames $mtin $mord[$j] $v)) {
            $mord.set_Item($j + 1, $mord[$j])
            $j--
        }
        $mord.set_Item($j + 1, $v)
    }
    $tmin = $ss[$draw[0]]
    $tmax = $sd[$draw[0]]
    foreach ($i in $draw) {
        if ($ss[$i] -lt $tmin) { $tmin = $ss[$i] }
        if ($sd[$i] -gt $tmax) { $tmax = $sd[$i] }
    }
    $itemLanes = New-Object Collections.Generic.List[object]
    for ($ix = 0; $ix -lt $envLabel.Count; $ix++) {
        $sord = New-Object Collections.Generic.List[int]
        foreach ($idx in $itemAt[$ix]) { $sord.Add($idx) }
        for ($a = 1; $a -lt $sord.Count; $a++) {
            $v = $sord[$a]
            $b = $a - 1
            while ($b -ge 0 -and (Test-NSTimelineSessionAfter $ss $sd $sname $sord[$b] $v)) {
                $sord.set_Item($b + 1, $sord[$b])
                $b--
            }
            $sord.set_Item($b + 1, $v)
        }
        $lanes = New-Object Collections.Generic.List[object]
        foreach ($idx in $sord) {
            $placed = $false
            foreach ($lane in $lanes) {
                $last = $lane[$lane.Count - 1]
                if ($ss[$idx] -ge $sd[$last]) { $lane.Add($idx); $placed = $true; break }
            }
            if (-not $placed) {
                $lane = New-Object Collections.Generic.List[int]
                $lane.Add($idx)
                $lanes.Add($lane)
            }
        }
        foreach ($lane in $lanes) {
            for ($a = 0; $a -lt $lane.Count - 1; $a++) {
                $i = $lane[$a]
                $nxt = $lane[$a + 1]
                if ($sd[$i] -lt $ss[$nxt]) { $sd.set_Item($i, $ss[$nxt]) }
            }
        }
        $itemLanes.Add($lanes)
    }
    # The name column is as wide as the longest item name, at 7px a character, so no name is cut.
    # Characters are code points, as the awk renderer counts them.
    $labelW = [long]29800
    for ($ix = 0; $ix -lt $envLabel.Count; $ix++) {
        if ($itemLanes[$ix].Count -lt 1) { continue }
        $chars = [long]@(([string]$envLabel[$ix]).ToCharArray() | Where-Object { -not [char]::IsLowSurrogate($_) }).Count
        if ($chars * 700 -gt $labelW) { $labelW = $chars * 700 }
    }
    $labelRight = [long]2000 + $labelW
    $plotLeft = $labelRight + 3200
    $plotW = [long]60000
    $span = $tmax - $tmin
    if ($span -lt 1) { $span = [long]1 }
    $laneH = [long]1200
    $itemGap = [long]1200
    $legendW = [long]35000
    $legendY = [long]1400
    $legendH = [long](1600 + $mnames.Count * 2200)
    $legendBottom = $legendY + $legendH
    $firstBar = $legendBottom
    if ($firstBar -lt 9600) { $firstBar = [long]9600 }
    $y = $firstBar
    $itemY = New-Object Collections.Generic.List[long]
    foreach ($lanes in $itemLanes) {
        if ($lanes.Count -lt 1) { $itemY.Add([long]-1); continue }
        $itemY.Add($y)
        $y += [long]($lanes.Count * $laneH + $itemGap)
    }
    $gridTop = $firstBar - 800
    $gridBottom = $y
    $axisY = $gridBottom + 1800
    $svgH = $axisY + 3200
    $contentRight = $plotLeft + $plotW
    $svgW = $contentRight + 5200
    if ($svgW -lt 102000) { $svgW = [long]102000 }
    $legendX = $svgW - 2000 - $legendW
    if ($ShiftName.Length -gt 0 -and $Date.Length -gt 0) { $title = $ShiftName + $gap + $Date }
    elseif ($ShiftName.Length -gt 0) { $title = $ShiftName }
    else { $title = $Date }
    $lines = New-Object Collections.Generic.List[string]
    $lines.Add('<svg xmlns="http://www.w3.org/2000/svg" width="' + (Format-NSTimelinePx $svgW) + '" height="' + (Format-NSTimelinePx $svgH) + '" font-family="-apple-system,Segoe UI,Helvetica,Arial,sans-serif" font-size="12">')
    $lines.Add('<rect width="100%" height="100%" fill="#fff"/>')
    $lines.Add('<text x="20.00" y="30.00" font-size="16" font-weight="600">' + (ConvertTo-NSTimelineXml $title) + '</text>')
    $lines.Add('<text x="20.00" y="52.00" fill="#666">Work done one after another sits on one line; work done at the same time stacks.</text>')
    $step = Get-NSTimelineStep $span
    $localMin = $tmin + $TzOffset
    $localMax = $tmax + $TzOffset
    $first = [long]([Math]::Truncate(([decimal]$localMin + [decimal]$step - 1) / [decimal]$step) * [decimal]$step)
    $last = [long]([Math]::Truncate([decimal]$localMax / [decimal]$step) * [decimal]$step)
    for ($tick = $first; $tick -le $last; $tick += $step) {
        $epoch = $tick - $TzOffset
        if ($epoch -lt $tmin -or $epoch -gt $tmax) { continue }
        $gx = $plotLeft + [long][Math]::Floor([decimal]($epoch - $tmin) * $plotW / $span)
        $lines.Add('<line x1="' + (Format-NSTimelinePx $gx) + '" y1="' + (Format-NSTimelinePx $gridTop) + '" x2="' + (Format-NSTimelinePx $gx) + '" y2="' + (Format-NSTimelinePx $gridBottom) + '" stroke="#e5e5e5"/><text x="' + (Format-NSTimelinePx $gx) + '" y="' + (Format-NSTimelinePx $axisY) + '" text-anchor="middle" fill="#777">' + (Format-NSTimelineClock $epoch $TzOffset) + '</text>')
    }
    for ($ix = 0; $ix -lt $envLabel.Count; $ix++) {
        $lanes = $itemLanes[$ix]
        if ($lanes.Count -lt 1) { continue }
        $row = $itemY[$ix]
        $labelY = $row + [long]($lanes.Count * 600 + 400)
        $lines.Add('<text x="' + (Format-NSTimelinePx $labelRight) + '" y="' + (Format-NSTimelinePx $labelY) + '" text-anchor="end" fill="#222">' + (ConvertTo-NSTimelineXml $envLabel[$ix]) + '</text>')
        $minx = $null
        $maxx = $null
        for ($L = 0; $L -lt $lanes.Count; $L++) {
            foreach ($i in $lanes[$L]) {
                $x = $plotLeft + [long][Math]::Floor([decimal]($ss[$i] - $tmin) * $plotW / $span)
                $w = $plotLeft + [long][Math]::Floor([decimal]($sd[$i] - $tmin) * $plotW / $span) - $x
                if ($w -lt 0) { $w = [long]0 }
                $py = $row + [long]($L * $laneH)
                if ($null -eq $minx -or $x -lt $minx) { $minx = $x }
                if ($null -eq $maxx -or ($x + $w) -gt $maxx) { $maxx = $x + $w }
                $endClock = $se[$i]
                if ($endClock -le $ss[$i]) { $endClock = $ss[$i] }
                $tip = $envLabel[$ix] + $gap + $sname[$i] + $gap + (Format-NSTimelineClock $ss[$i] $TzOffset) + $en + (Format-NSTimelineClock $endClock $TzOffset)
                if ($sinOk[$i]) { $tip += $gap + (Get-NSUsageScale ([string]$stin[$i])) + ' in' }
                if ($soutOk[$i]) { $tip += $gap + (Get-NSUsageScale ([string]$stout[$i])) + ' out' }
                $lines.Add('<rect x="' + (Format-NSTimelinePx $x) + '" y="' + (Format-NSTimelinePx $py) + '" width="' + (Format-NSTimelinePx $w) + '" height="' + (Format-NSTimelinePx $laneH) + '" fill="' + (Get-NSModelColour $sname[$i]) + '"><title>' + (ConvertTo-NSTimelineXml $tip) + '</title></rect>')
            }
        }
        if ($null -eq $minx) { continue }
        $lines.Add('<rect x="' + (Format-NSTimelinePx $minx) + '" y="' + (Format-NSTimelinePx $row) + '" width="' + (Format-NSTimelinePx ($maxx - $minx)) + '" height="' + (Format-NSTimelinePx ([long]($lanes.Count * $laneH))) + '" rx="1" fill="none" stroke="#9ca3af" stroke-width="0.6"/>')
    }
    $lines.Add('<rect x="' + (Format-NSTimelinePx $legendX) + '" y="' + (Format-NSTimelinePx $legendY) + '" width="' + (Format-NSTimelinePx $legendW) + '" height="' + (Format-NSTimelinePx $legendH) + '" rx="6" fill="#fafafa" stroke="#ddd"/>')
    for ($i = 0; $i -lt $mord.Count; $i++) {
        $name = $mnames[$mord[$i]]
        $sy = $legendY + 1000 + [long]($i * 2200)
        $totals = Format-NSTimelineLegend ([long]$mwork[$name])
        if ($minOk[$name]) { $totals += $gap + (Get-NSUsageScale ([string]$mtin[$name])) + ' in' }
        if ($moutOk[$name]) { $totals += $gap + (Get-NSUsageScale ([string]$mtout[$name])) + ' out' }
        $lines.Add('<rect x="' + (Format-NSTimelinePx ($legendX + 1200)) + '" y="' + (Format-NSTimelinePx $sy) + '" width="12.00" height="12.00" rx="2" fill="' + (Get-NSModelColour $name) + '"/><text x="' + (Format-NSTimelinePx ($legendX + 3000)) + '" y="' + (Format-NSTimelinePx ($sy + 1000)) + '" font-weight="600">' + (ConvertTo-NSTimelineXml $name) + '</text><text x="' + (Format-NSTimelinePx ($legendX + $legendW - 1000)) + '" y="' + (Format-NSTimelinePx ($sy + 1000)) + '" text-anchor="end" fill="#444">' + (ConvertTo-NSTimelineXml $totals) + '</text>')
    }
    $lines.Add('</svg>')
    return [pscustomobject]@{ Svg = (($lines -join "`n") + "`n"); Summary = [string[]]$summary }
}

function Test-NSTimelineModelAfter {
    param($Names, $Tin, [int]$A, [int]$B)
    $na = [string]$Names[$A]
    $nb = [string]$Names[$B]
    if ([long]$Tin[$na] -ne [long]$Tin[$nb]) { return ([long]$Tin[$na] -lt [long]$Tin[$nb]) }
    return ([StringComparer]::Ordinal.Compare($na, $nb) -gt 0)
}

function Test-NSTimelineSessionAfter {
    param($Starts, $Ends, $Names, [int]$A, [int]$B)
    if ([long]$Starts[$A] -ne [long]$Starts[$B]) { return ([long]$Starts[$A] -gt [long]$Starts[$B]) }
    if ([long]$Ends[$A] -ne [long]$Ends[$B]) { return ([long]$Ends[$A] -gt [long]$Ends[$B]) }
    if ([StringComparer]::Ordinal.Compare([string]$Names[$A], [string]$Names[$B]) -ne 0) {
        return ([StringComparer]::Ordinal.Compare([string]$Names[$A], [string]$Names[$B]) -gt 0)
    }
    return ($A -gt $B)
}

# Add-NSIndexSessionNotes <notes> <label> <owner> <receipt> - one interval per session, for the
# coordination total. A run other than the owner is a helper or a reviewer. Mirrors
# _ns_index_note_sessions.
# Get-NSIndexFoldedFigure <current> <fields> <dimension> - a chart figure. off stays off. A blank
# or a dash takes the turn's reading; a number adds it. Mirrors _ns_index_fold_dim.
function Get-NSIndexFoldedFigure {
    param([AllowEmptyString()][string]$Current, [AllowEmptyString()][string]$Fields, [string]$Dimension)
    if ($Current -ceq 'off') { return $Current }
    $d = Get-NSUsageField $Fields $Dimension
    if ([string]::IsNullOrEmpty($d)) { return $Current }
    $n = [long]0
    if ([long]::TryParse($Current, [ref]$n)) { return [string]($n + [long]$d) }
    return $d
}

function Add-NSIndexSessionNotes {
    param(
        [Parameter(Mandatory = $true)]$Notes,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Label,
        [AllowEmptyString()][string]$Owner,
        [AllowEmptyString()][string]$Receipt
    )
    if ([string]::IsNullOrEmpty($Receipt)) { return }
    # The returned array is already one value. @() leaves it wrapped, and a session line is then
    # the whole array, which cannot be read as text.
    foreach ($line in (Get-NSReceiptSessionData $Receipt)) {
        if ($line -isnot [string] -or [string]::IsNullOrEmpty($line)) { continue }
        $f = @($line -split '\s+' | Where-Object { $_.Length -gt 0 })
        if ($f.Count -lt 4) { continue }
        $start = [long]0; $end = [long]0; $work = [long]0
        if (-not [long]::TryParse($f[1], [ref]$start) -or -not [long]::TryParse($f[2], [ref]$end)) { continue }
        if (-not [long]::TryParse($f[3], [ref]$work)) { $work = [long]0 }
        $run = Get-NSSessionExtra $line 'run'
        $role = $(if ($run.Length -eq 0 -or $run -ceq $Owner) { 'owner' } else { 'other' })
        $inn = $(if ($f.Count -gt 4) { $f[4] } else { '' })
        $outt = $(if ($f.Count -gt 5) { $f[5] } else { '' })
        $ended = $(if ($f.Count -gt 6) { $f[6] } else { '' })
        $cw = Get-NSSessionExtra $line 'cw'
        $cr = Get-NSSessionExtra $line 'cr'
        # Cursor keeps a turn's reading on the session. A turn that covered only this item
        # belongs on its bar; one that covered several does not.
        $own = ''
        foreach ($t in (Get-NSSessionTurns $line)) {
            if ($t -isnot [string] -or $t.Length -eq 0) { continue }
            $tp = $t.Split('/')
            if ($tp.Count -lt 3) { continue }
            $titems = ($tp[2..($tp.Count - 1)] -join '/')
            if ($titems.Contains(';')) { continue }
            $own = Add-NSUsageFields $own $tp[1]
        }
        if ($own.Length -gt 0) {
            $inn = Get-NSIndexFoldedFigure $inn $own 'input'
            $cw = Get-NSIndexFoldedFigure $cw $own 'cache_write'
            $cr = Get-NSIndexFoldedFigure $cr $own 'cache_read'
            $outt = Get-NSIndexFoldedFigure $outt $own 'output'
        }
        $Notes.Add([pscustomobject]@{
                Label = $Label; Start = $start; End = $end; Work = $work; Role = $role
                Ended = $ended; Host = (Get-NSSessionExtra $line 'host')
                In = $inn; Cw = $cw; Cr = $cr; Out = $outt
            })
    }
}

# Get-NSIndexItems <value> - the objects in <value>, as one array. List[object] cannot be wrapped
# in @(): that operator throws "Argument types do not match".
function Get-NSIndexItems {
    param($Value)
    $out = New-Object System.Collections.Generic.List[object]
    if ($null -eq $Value) { return , $out.ToArray() }
    if ($Value -is [string] -or -not ($Value -is [System.Collections.IEnumerable])) {
        $out.Add($Value)
        return , $out.ToArray()
    }
    foreach ($item in $Value) { $out.Add($item) }
    return , $out.ToArray()
}

# Get-NSIndexCoordinatedRows <metas> <sessions> - the table rows. Each meta is one item: Label,
# State, Worker, Usage, Work, Pause, Link, and Time (`off` when duration is off). Time the
# coordinator spent while a helper worked another item leaves this item and becomes one Coordination
# row under the items. The totals row stays the caller's raw sum, so it still equals the item rows
# plus Coordination. Mirrors ns_receipts_index_rows.
function Get-NSIndexCoordinatedRows {
    param($Metas, $Sessions)
    $dash = [string][char]0x2014
    $list = Get-NSIndexItems $Sessions
    $coord = New-Object 'System.Collections.Generic.Dictionary[string,long]' ([StringComparer]::Ordinal)
    for ($i = 0; $i -lt $list.Count; $i++) {
        $s = $list[$i]
        if ($null -eq $s -or [string]$s.Role -cne 'owner') { continue }
        if ([long]$s.Work -le 0 -or [long]$s.End -le [long]$s.Start) { continue }
        $as = New-Object 'System.Collections.Generic.List[long]'
        $ae = New-Object 'System.Collections.Generic.List[long]'
        for ($j = 0; $j -lt $list.Count; $j++) {
            $o = $list[$j]
            if ($null -eq $o -or [string]$o.Role -cne 'other' -or [string]$o.Label -ceq [string]$s.Label) { continue }
            $a = [long]$o.Start; $b = [long]$o.End
            if ($a -lt [long]$s.Start) { $a = [long]$s.Start }
            if ($b -gt [long]$s.End) { $b = [long]$s.End }
            if ($b -le $a) { continue }
            $as.Add($a); $ae.Add($b)
        }
        $m = $as.Count
        if ($m -eq 0) { continue }
        for ($t = 1; $t -lt $m; $t++) {
            $a = $as[$t]; $b = $ae[$t]; $k = $t - 1
            while ($k -ge 0 -and $as[$k] -gt $a) {
                $as[$k + 1] = $as[$k]; $ae[$k + 1] = $ae[$k]; $k--
            }
            $as[$k + 1] = $a; $ae[$k + 1] = $b
        }
        $cs = $as[0]; $ce = $ae[0]; $overlap = [long]0
        for ($t = 1; $t -lt $m; $t++) {
            if ($as[$t] -le $ce) { if ($ae[$t] -gt $ce) { $ce = $ae[$t] } }
            else { $overlap += $ce - $cs; $cs = $as[$t]; $ce = $ae[$t] }
        }
        $overlap += $ce - $cs
        if ($overlap -gt [long]$s.Work) { $overlap = [long]$s.Work }
        if ($overlap -le 0) { continue }
        $name = [string]$s.Label
        if ($coord.ContainsKey($name)) { $coord[$name] += $overlap } else { $coord[$name] = $overlap }
    }
    $rows = New-Object Collections.Generic.List[string]
    $applied = [long]0
    foreach ($meta in (Get-NSIndexItems $Metas)) {
        if ($null -eq $meta) { continue }
        $time = [string]$meta.Time
        if ($time -cne 'off') {
            $c = [long]0
            if ($coord.ContainsKey([string]$meta.Label)) { $c = $coord[[string]$meta.Label] }
            $work = [long]$meta.Work
            if ($c -gt $work) { $c = $work }
            $applied += $c
            $time = Get-NSReceiptsTimeCell ($work - $c) ([long]$meta.Pause)
        }
        $rows.Add(('| {0} | {1} | {2} | **{3}** | **{4}** | {5} |' -f
                $meta.Label, $meta.State, $meta.Worker, $meta.Usage, $time, $meta.Link))
    }
    if ($applied -gt 0) {
        $rows.Add(('| Coordination |  |  | **{0}** | **{1}** |  |' -f $dash, (Get-NSReceiptsTimeCell $applied 0)))
    }
    return , $rows.ToArray()
}

# The database diagram, drawn from the facts each item records in its receipt folder's database.md.
# Mirrors state-receipts-database-rows.awk, state-receipts-database.awk and ns_receipts_database_draw:
# the same rows, the same layout and the same SVG, byte for byte.
$script:NSDatabaseFacts = 'database.md'

# Get-NSDatabaseRows <facts file> <item> - the table rows as objects, one per output. Mirrors
# state-receipts-database-rows.awk.
function Get-NSDatabaseRows {
    param([Parameter(Mandatory = $true)][string]$Path, [AllowEmptyString()][string]$Item)
    $rows = New-Object Collections.Generic.List[object]
    foreach ($raw in [IO.File]::ReadAllLines($Path)) {
        $line = $raw.TrimEnd([char]13)
        if ($line -cnotmatch '^[ \t]*\|') { continue }
        $line = $line -creplace '^[ \t]*\|', ''
        $line = $line -creplace '\|[ \t]*$', ''
        $parts = $line.Split('|')
        $c = @()
        for ($i = 0; $i -lt 7; $i++) {
            $v = $(if ($i -lt $parts.Count) { $parts[$i].Trim([char[]]@(' ', [char]9)) } else { '' })
            $c += ($v -creplace "`t", ' ')
        }
        if ($c[0].ToLowerInvariant() -ceq 'database' -and $c[1].ToLowerInvariant() -ceq 'table') { continue }
        if ($c[0] -cmatch '^:?-+:?$') { continue }
        if ($c[1].Length -eq 0) { continue }
        $rows.Add([pscustomobject]@{ Item = $Item; Database = $c[0]; Table = $c[1]; Change = $c[2]; Column = $c[3]; Type = $c[4]; Detail = $c[5]; References = $c[6] })
    }
    return $rows.ToArray()
}

function Get-NSDatabaseEscaped {
    param([AllowEmptyString()][string]$Text)
    return $Text.Replace('&', '&amp;').Replace('<', '&lt;').Replace('>', '&gt;').Replace('"', '&quot;')
}

# Get-NSDatabaseChars <text> - how many code points it has, as the awk counts UTF-8 lead bytes.
function Get-NSDatabaseChars {
    param([AllowEmptyString()][string]$Text)
    $n = 0
    foreach ($ch in $Text.ToCharArray()) { if (-not [char]::IsLowSurrogate($ch)) { $n++ } }
    return $n
}

# Get-NSDatabaseCut <text> <n> - the text, or its first n-1 characters and an ellipsis when it is
# longer than n. Counts code points, as the awk counts UTF-8 lead bytes.
function Get-NSDatabaseCut {
    param([AllowEmptyString()][string]$Text, [int]$Max)
    $points = New-Object Collections.Generic.List[string]
    for ($i = 0; $i -lt $Text.Length; $i++) {
        if ([char]::IsHighSurrogate($Text[$i]) -and $i + 1 -lt $Text.Length) { $points.Add($Text.Substring($i, 2)); $i++ }
        else { $points.Add([string]$Text[$i]) }
    }
    if ($points.Count -le $Max) { return $Text }
    return ((@($points.GetRange(0, $Max - 1)) -join '') + [string][char]0x2026)
}

function Get-NSDatabaseWord {
    param([AllowEmptyString()][string]$Text)
    return ($Text.ToLowerInvariant() -creplace '^[ \t]+', '')
}

function Get-NSDatabaseNote {
    param($Model, [AllowEmptyString()][string]$Detail, [AllowEmptyString()][string]$Item)
    if (-not $Model.Net -or $Item.Length -eq 0) { return $Detail }
    if ($Detail.Length -eq 0) { return ('item ' + $Item) }
    return ($Detail + ' ' + [char]0x00B7 + ' item ' + $Item)
}

function Get-NSDatabaseTable {
    param($Model, [string]$Database, [string]$Name)
    if (-not $Model.Databases.Contains($Database)) { $Model.Databases[$Database] = New-Object Collections.Generic.List[object] }
    $key = $Database + [char]0 + $Name
    if (-not $Model.Tables.Contains($key)) {
        $table = [pscustomobject]@{ Key = $key; Database = $Database; Name = $Name; State = ''; Note = ''; Renamed = $null; Columns = (New-Object Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal)); Level = 0; X = 0; Y = -1 }
        $Model.Tables[$key] = $table
        $Model.Databases[$Database].Add($table)
    }
    return $Model.Tables[$key]
}

function Get-NSDatabaseColumn {
    param($Table, [string]$Name)
    if (-not $Table.Columns.Contains($Name)) {
        $Table.Columns[$Name] = [pscustomobject]@{ Name = $Name; State = ''; Type = ''; Detail = ''; References = ''; RowY = 0 }
    }
    return $Table.Columns[$Name]
}

function Add-NSDatabaseTableRow {
    param($Model, [string]$Database, [string]$Name, [AllowEmptyString()][string]$Change)
    $table = Get-NSDatabaseTable $Model $Database $Name
    $word = Get-NSDatabaseWord $Change
    if ($word.StartsWith('renamed from ', [StringComparison]::Ordinal)) {
        $old = $Change -creplace '^[ \t]*[Rr]enamed from[ \t]+', ''
        $was = Get-NSDatabaseTable $Model $Database $old
        if ($was.State -ceq 'new') { $was.State = 'gone' } else { $was.State = 'removed' }
        $table.State = 'new'; $table.Note = 'renamed from ' + $old; $table.Renamed = $was
        return
    }
    if ($word -ceq 'new') { $table.State = 'new'; return }
    if ($word -ceq 'removed') { if ($table.State -ceq 'new') { $table.State = 'gone' } else { $table.State = 'removed' }; return }
    if ($word -ceq 'changed') { if ($table.State -cne 'new') { $table.State = 'changed' }; return }
    if ($table.State -ceq '') { $table.State = 'context' }
}

function Add-NSDatabaseColumnRow {
    param($Model, $Row, [string]$Database)
    $table = Get-NSDatabaseTable $Model $Database $Row.Table
    $word = Get-NSDatabaseWord $Row.Change
    if ($table.State -ceq '' -or $table.State -ceq 'gone') { $table.State = $(if ($word -ceq '' -or $word -ceq 'kept') { 'context' } else { 'changed' }) }
    if ($table.State -ceq 'context' -and $word -cne '' -and $word -cne 'kept') { $table.State = 'changed' }
    if ($word.StartsWith('renamed from ', [StringComparison]::Ordinal)) {
        $old = $Row.Change -creplace '^[ \t]*[Rr]enamed from[ \t]+', ''
        $was = Get-NSDatabaseColumn $table $old
        if ($was.State -ceq 'added' -or $table.State -ceq 'new') { $was.State = 'gone' } else { $was.State = 'removed'; $was.Detail = Get-NSDatabaseNote $Model '' $Row.Item }
        $column = Get-NSDatabaseColumn $table $Row.Column
        $column.State = 'added'; $column.Type = $Row.Type; $column.Detail = Get-NSDatabaseNote $Model ('was ' + $old) $Row.Item
        if ($Row.References -cne '') { $column.References = $Row.References }
        return
    }
    $column = Get-NSDatabaseColumn $table $Row.Column
    if ($Row.Type -cne '') { $column.Type = $Row.Type }
    if ($Row.References -cne '') { $column.References = $Row.References }
    if ($word -ceq 'added') { $column.State = 'added'; $column.Detail = Get-NSDatabaseNote $Model $Row.Detail $Row.Item; return }
    if ($word -ceq 'removed') {
        if ($column.State -ceq 'added' -or $table.State -ceq 'new') { $column.State = 'gone' } else { $column.State = 'removed'; $column.Detail = Get-NSDatabaseNote $Model $Row.Detail $Row.Item }
        return
    }
    if ($word -ceq 'changed') {
        if ($column.State -cne 'added') { $column.State = 'changed' }
        $column.Detail = Get-NSDatabaseNote $Model $Row.Detail $Row.Item
        return
    }
    if ($column.State -ceq '') { $column.State = 'kept'; if ($Row.Detail -cne '') { $column.Detail = $Row.Detail } }
}

function Test-NSDatabaseShown {
    param($Table)
    return ($Table.State -cne '' -and $Table.State -cne 'gone')
}

function Get-NSDatabaseRowCount {
    param($Table)
    $n = 0
    foreach ($column in $Table.Columns.Values) { if ($column.State -cne 'gone') { $n++ } }
    if ($Table.State -ceq 'context') { $n++ }
    return $n
}

function Get-NSDatabaseStyle {
    param([string]$State)
    $dashed = ' stroke-dasharray="6 4"'
    if ($State -ceq 'new') { return @{ Border = '#1a7f37'; Fill = '#e6f4ea'; Dash = ''; Mark = [string][char]0xFF0B + ' ' } }
    if ($State -ceq 'removed') { return @{ Border = '#cf222e'; Fill = '#fde8e8'; Dash = $dashed; Mark = [string][char]0xFF0D + ' ' } }
    if ($State -ceq 'changed') { return @{ Border = '#9a6700'; Fill = '#fff8e1'; Dash = ''; Mark = [string][char]0xFF5E + ' ' } }
    return @{ Border = '#8c959f'; Fill = '#f6f8fa'; Dash = $dashed; Mark = '' }
}

function Add-NSDatabaseBox {
    param($Out, $Table, $Box)
    $style = Get-NSDatabaseStyle $Table.State
    $x = $Table.X; $y = $Table.Y
    $h = $Box.Head + $Box.Row * (Get-NSDatabaseRowCount $Table)
    $Out.Add(('<rect x="{0}" y="{1}" width="{2}" height="{3}" rx="8" fill="#ffffff"/>' -f $x, $y, $Box.Width, $h))
    $Out.Add(('<path d="M{0} {1} a8 8 0 0 1 8 -8 h{2} a8 8 0 0 1 8 8 v{3} h-{4} z" fill="{5}"/>' -f $x, ($y + 8), ($Box.Width - 16), ($Box.Head - 8), $Box.Width, $style.Fill))
    $Out.Add(('<rect x="{0}" y="{1}" width="{2}" height="{3}" rx="8" fill="none" stroke="{4}" stroke-width="1.5"{5}/>' -f $x, $y, $Box.Width, $h, $style.Border, $style.Dash))
    $Out.Add(('<line x1="{0}" y1="{1}" x2="{2}" y2="{1}" stroke="{3}"/>' -f $x, ($y + $Box.Head), ($x + $Box.Width), $style.Border))
    $strike = $(if ($Table.State -ceq 'removed') { ' text-decoration="line-through"' } else { '' })
    $title = $style.Mark + $Table.Name
    if ($Table.Note -cne '') { $title += '  ' + [char]0x00B7 + ' ' + $Table.Note }
    $Out.Add(('<text x="{0}" y="{1}" class="h"{2}>{3}</text>' -f ($x + 10), ($y + 20), $strike, (Get-NSDatabaseEscaped (Get-NSDatabaseCut $title 38))))
    $ry = $y + $Box.Head
    foreach ($column in $Table.Columns.Values) {
        if ($column.State -ceq 'gone') { continue }
        $column.RowY = $ry + $Box.Row / 2
        $bg = ''; $left = $column.Name; $right = $column.Type; $strike = ''
        if ($Table.State -ceq 'changed' -or $Table.State -ceq 'context') {
            if ($column.State -ceq 'added') {
                $bg = '#dafbe1'; $left = [string][char]0xFF0B + ' ' + $left
                if ($column.Detail -cne '') { $right = $column.Detail + $(if ($column.Type -cne '') { '  ' + $column.Type } else { '' }) }
            }
            elseif ($column.State -ceq 'removed') {
                $bg = '#ffebe9'; $left = [string][char]0xFF0D + ' ' + $left; $strike = ' text-decoration="line-through"'
                if ($column.Detail -cne '') { $right = $column.Detail }
            }
            elseif ($column.State -ceq 'changed') {
                $bg = '#fff8c5'; $left = [string][char]0xFF5E + ' ' + $left
                if ($column.Detail -cne '') { $right = $column.Detail }
            }
        }
        elseif ($Table.State -ceq 'removed') { $strike = ' text-decoration="line-through"' }
        if ($bg -cne '') { $Out.Add(('<rect x="{0}" y="{1}" width="{2}" height="{3}" fill="{4}"/>' -f ($x + 1), $ry, ($Box.Width - 2), $Box.Row, $bg)) }
        $left = Get-NSDatabaseCut $left 19
        $room = [int][Math]::Floor((($Box.Width - 32) * 10 - 72 * (Get-NSDatabaseChars $left)) / 66)
        $Out.Add(('<text x="{0}" y="{1}" class="c"{2}>{3}</text>' -f ($x + 10), ($ry + 15), $strike, (Get-NSDatabaseEscaped $left)))
        $Out.Add(('<text x="{0}" y="{1}" class="t" text-anchor="end"{2}>{3}</text>' -f ($x + $Box.Width - 10), ($ry + 15), $strike, (Get-NSDatabaseEscaped (Get-NSDatabaseCut $right $room))))
        $ry += $Box.Row
    }
    if ($Table.State -ceq 'context') { $Out.Add(('<text x="{0}" y="{1}" class="t">{2} unchanged columns</text>' -f ($x + 10), ($ry + 15), [char]0x2026)) }
}

# Get-NSDatabaseSvg <rows> [net] - the SVG for the rows, or '' when no table is left to draw.
# Mirrors state-receipts-database.awk.
function Get-NSDatabaseSvg {
    param([AllowEmptyCollection()][object[]]$Rows = @(), [switch]$Net)
    $box = @{ Width = 320; Head = 30; Row = 22; GapX = 400; GapY = 20; Edge = 20; DbHead = 28 }
    $model = [pscustomobject]@{
        Net = [bool]$Net
        Databases = (New-Object Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal))
        Tables = (New-Object Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal))
    }
    foreach ($row in $Rows) {
        if ($row.Table -ceq '') { continue }
        $database = $(if ($row.Database -ceq '') { 'database' } else { $row.Database })
        if ($row.Column -ceq '') { Add-NSDatabaseTableRow $model $database $row.Table $row.Change }
        else { Add-NSDatabaseColumnRow $model $row $database }
    }
    $any = $false
    foreach ($table in $model.Tables.Values) { if (Test-NSDatabaseShown $table) { $any = $true } }
    if (-not $any) { return '' }

    foreach ($database in $model.Databases.Keys) {
        $tables = $model.Databases[$database]
        for ($pass = 1; $pass -le $tables.Count; $pass++) {
            foreach ($table in $tables) {
                if (-not (Test-NSDatabaseShown $table)) { continue }
                foreach ($column in $table.Columns.Values) {
                    if ($column.State -ceq 'gone' -or $column.References -ceq '') { continue }
                    $target = $column.References -creplace '\..*$', ''
                    $key = $database + [char]0 + $target
                    if ($key -ceq $table.Key -or -not $model.Tables.Contains($key)) { continue }
                    $other = $model.Tables[$key]
                    if (-not (Test-NSDatabaseShown $other)) { continue }
                    if ($table.Level -lt $other.Level + 1 -and $other.Level + 1 -lt $tables.Count) { $table.Level = $other.Level + 1 }
                }
                $was = $table.Renamed
                if ($null -ne $was -and $was.State -cne 'gone' -and $table.Level -lt $was.Level + 1 -and $was.Level + 1 -lt $tables.Count) { $table.Level = $was.Level + 1 }
            }
        }
    }

    $top = $box.Edge
    $maxLevel = 0
    $heads = New-Object Collections.Generic.List[object]
    foreach ($database in $model.Databases.Keys) {
        $tables = @($model.Databases[$database] | Where-Object { Test-NSDatabaseShown $_ })
        if ($tables.Count -eq 0) { continue }
        if ($model.Databases.Count -gt 1) { $heads.Add(@($database, $top)); $top += $box.DbHead }
        $stack = @{}
        $bottom = $top
        foreach ($table in $tables) {
            $level = $table.Level
            if (-not $stack.ContainsKey($level)) { $stack[$level] = $top }
            if ($level -gt $maxLevel) { $maxLevel = $level }
            $table.X = $box.Edge + $level * $box.GapX
            $table.Y = $stack[$level]
            $stack[$level] += $box.Head + $box.Row * (Get-NSDatabaseRowCount $table) + $box.GapY
            if ($stack[$level] -gt $bottom) { $bottom = $stack[$level] }
        }
        $top = $bottom
    }
    $width = $box.Edge + $maxLevel * $box.GapX + $box.Width + $box.Edge
    $height = $top - $box.GapY + $box.Edge

    $out = New-Object Collections.Generic.List[string]
    $out.Add(('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {0} {1}" width="{0}" height="{1}" role="img" aria-label="Database changes">' -f $width, $height))
    $out.Add("<style>.h{font:600 13px system-ui,-apple-system,'Segoe UI',sans-serif;fill:#1f2328}.c{font:12px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#1f2328}.t{font:11px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#57606a}.d{font:600 13px system-ui,-apple-system,'Segoe UI',sans-serif;fill:#57606a}</style>")
    $out.Add(('<rect width="{0}" height="{1}" fill="#ffffff"/>' -f $width, $height))
    foreach ($head in $heads) { $out.Add(('<text x="{0}" y="{1}" class="d">{2}</text>' -f $box.Edge, ($head[1] + 18), (Get-NSDatabaseEscaped $head[0]))) }
    foreach ($database in $model.Databases.Keys) {
        foreach ($table in $model.Databases[$database]) { if (Test-NSDatabaseShown $table) { Add-NSDatabaseBox $out $table $box } }
    }

    foreach ($database in $model.Databases.Keys) {
        foreach ($table in $model.Databases[$database]) {
            if (-not (Test-NSDatabaseShown $table)) { continue }
            $was = $table.Renamed
            if ($null -ne $was -and (Test-NSDatabaseShown $was)) {
                $out.Add(('<path d="M{0} {1} C{2} {1} {3} {4} {5} {4}" fill="none" stroke="#9a6700" stroke-width="1.5" stroke-dasharray="4 3"/>' -f ($was.X + $box.Width), ($was.Y + 15), ($was.X + $box.Width + 12), ($table.X - 12), ($table.Y + 15), ($table.X - 4)))
                $out.Add(('<path d="M{0} {1} l-6 -4 v8 z" fill="#9a6700"/>' -f $table.X, ($table.Y + 15)))
            }
            foreach ($column in $table.Columns.Values) {
                if ($column.State -ceq 'gone' -or $column.References -ceq '') { continue }
                $target = $column.References -creplace '\..*$', ''
                $targetColumn = $(if ($column.References.Contains('.')) { $column.References -creplace '^[^.]*\.', '' } else { '' })
                $key = $database + [char]0 + $target
                if ($key -ceq $table.Key -or -not $model.Tables.Contains($key)) { continue }
                $other = $model.Tables[$key]
                if (-not (Test-NSDatabaseShown $other)) { continue }
                $sy = $other.Y + $box.Head / 2
                if ($targetColumn -cne '' -and $other.Columns.Contains($targetColumn) -and $other.Columns[$targetColumn].State -cne 'gone') { $sy = $other.Columns[$targetColumn].RowY }
                $ey = $column.RowY
                $sx = $other.X + $box.Width; $ex = $table.X
                if ($sx -gt $ex) { $sx = $other.X; $ex = $table.X + $box.Width }
                $colour = '#8c959f'; $dash = ''
                if ($column.State -ceq 'added' -or $table.State -ceq 'new') { $colour = '#1a7f37' }
                if ($column.State -ceq 'removed' -or $table.State -ceq 'removed' -or $other.State -ceq 'removed') { $colour = '#cf222e'; $dash = ' stroke-dasharray="6 4"' }
                $dir = $(if ($ex -ge $sx) { 1 } else { -1 })
                $bend = [int][Math]::Truncate(($ex - $sx) * $dir / 2)
                if ($bend -lt 30) { $bend = 30 }
                $out.Add(('<path d="M{0} {1} C{2} {1} {3} {4} {5} {4}" fill="none" stroke="{6}" stroke-width="1.5"{7}/>' -f $sx, $sy, ($sx + $dir * $bend), ($ex - $dir * $bend), $ey, $ex, $colour, $dash))
                $out.Add(('<line x1="{0}" y1="{1}" x2="{0}" y2="{2}" stroke="{3}" stroke-width="1.5"/>' -f ($sx + $dir * 6), ($sy - 6), ($sy + 6), $colour))
                $out.Add(('<path d="M{0} {1} L{2} {3} M{0} {1} L{2} {1} M{0} {1} L{2} {4}" fill="none" stroke="{5}" stroke-width="1.5"/>' -f ($ex - $dir * 10), $ey, $ex, ($ey - 6), ($ey + 6), $colour))
            }
        }
    }
    $out.Add('</svg>')
    return (($out -join "`n") + "`n")
}

# Write-NSDatabaseSvg <path> <svg> - writes the SVG through a file beside it, or removes the path
# when there is nothing to draw.
function Write-NSDatabaseSvg {
    param([Parameter(Mandatory = $true)][string]$Path, [AllowEmptyString()][string]$Svg)
    if ($Svg.Length -eq 0) { Remove-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue; return }
    $aside = $Path + '.' + [string]$PID
    try {
        [IO.File]::WriteAllText($aside, $Svg, (New-Object Text.UTF8Encoding($false)))
        Move-Item -LiteralPath $aside -Destination $Path -Force
    }
    finally { Remove-Item -LiteralPath $aside -Force -ErrorAction SilentlyContinue }
}

# Get-NSReceiptItemLabel <receipt> - the item number its title starts with, or its file path.
function Get-NSReceiptItemLabel {
    param([Parameter(Mandatory = $true)][string]$Path)
    $first = ''
    foreach ($line in [IO.File]::ReadLines($Path)) { $first = $line.TrimEnd([char]13); break }
    if ($first.StartsWith('# ', [StringComparison]::Ordinal)) { $first = $first.Substring(2) }
    if ($first -cmatch '^[0-9]+') { return $Matches[0] }
    return $Path
}

# Write-NSReceiptsDatabase <dir> <receipt paths> - draws each item's database.svg from the
# database.md in its receipt's folder, and the shift's receipts/database.svg from every item's
# file in list order. A shift with no database.md leaves the shift's diagram as it is. Mirrors
# ns_receipts_database_draw.
function Write-NSReceiptsDatabase {
    param([AllowEmptyString()][string]$Directory, [AllowEmptyCollection()][string[]]$ReceiptPaths = @())
    if ($Directory.Length -eq 0) { return }
    $all = New-Object Collections.Generic.List[object]
    $any = $false
    foreach ($path in $ReceiptPaths) {
        if ([string]::IsNullOrEmpty($path) -or -not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) { continue }
        $base = $path.Substring(0, $path.Length - 3)
        $facts = Join-Path $base $script:NSDatabaseFacts
        if (-not (Test-Path -LiteralPath $facts -PathType Leaf) -or (Test-NSReparsePoint $facts)) { continue }
        $any = $true
        $rows = @(Get-NSDatabaseRows $facts (Get-NSReceiptItemLabel $path))
        foreach ($row in $rows) { $all.Add($row) }
        Write-NSDatabaseSvg (Join-Path $base 'database.svg') (Get-NSDatabaseSvg $rows)
    }
    if ($any) { Write-NSDatabaseSvg (Join-Path $Directory 'database.svg') (Get-NSDatabaseSvg $all.ToArray() -Net) }
}

# Get-NSReceiptsDatabaseLines <dir> <receipt paths> - the index's Database changes section: the
# shift's diagram, receipts/database.svg, when one exists, and each receipt (list order) that has a
# Database changes section, marked when its database.md is missing. Nothing when neither exists.
# Mirrors ns_receipts_database_lines.
function Get-NSReceiptsDatabaseLines {
    param([AllowEmptyString()][string]$Directory, [AllowEmptyCollection()][string[]]$ReceiptPaths = @())
    $lines = New-Object Collections.Generic.List[string]
    if ($Directory.Length -eq 0) { return , $lines.ToArray() }
    Write-NSReceiptsDatabase $Directory $ReceiptPaths
    $svg = Join-Path $Directory 'database.svg'
    $drawn = (Test-Path -LiteralPath $svg -PathType Leaf) -and -not (Test-NSReparsePoint $svg)
    $listed = New-Object Collections.Generic.List[string]
    foreach ($path in $ReceiptPaths) {
        if ([string]::IsNullOrEmpty($path) -or -not (Test-Path -LiteralPath $path -PathType Leaf) -or (Test-NSReparsePoint $path)) { continue }
        $text = @([IO.File]::ReadAllLines($path) | ForEach-Object { $_.TrimEnd([char]13) })
        if (-not ($text -ccontains '## Database changes')) { continue }
        $title = $(if ($text.Count -gt 0) { [string]$text[0] } else { '' })
        if ($title.StartsWith('# ', [StringComparison]::Ordinal)) { $title = $title.Substring(2) }
        $mark = ''
        if (-not (Test-Path -LiteralPath (Join-Path $path.Substring(0, $path.Length - 3) $script:NSDatabaseFacts) -PathType Leaf)) {
            $mark = ' ' + [char]0x2014 + ' no `' + $script:NSDatabaseFacts + '`, so no diagram'
        }
        $listed.Add(('- [{0}](./{1}){2}' -f $title, [IO.Path]::GetFileName($path), $mark))
    }
    if (-not $drawn -and $listed.Count -eq 0) { return , $lines.ToArray() }
    $lines.Add('')
    $lines.Add('## Database changes')
    $lines.Add('')
    if ($drawn) {
        $lines.Add('![Database changes](./database.svg)')
        $lines.Add('')
    }
    foreach ($line in $listed) { $lines.Add($line) }
    return , $lines.ToArray()
}

function Get-NSReceiptsIndexPage {
    param(
        [Parameter(Mandatory = $true)][string]$Date,
        [AllowEmptyCollection()][string[]]$Rows = @(),
        [string]$UsageTotal = '',
        [string]$TimeTotal = '',
        [long]$TokenTotal = 0,
        [AllowEmptyCollection()][string[]]$Morning = @(),
        [switch]$ShiftMap,
        $Sessions = $null,
        [AllowEmptyString()][string]$Directory = '',
        [AllowEmptyString()][string]$ShiftName = '',
        [AllowEmptyCollection()][string[]]$ReceiptPaths = @()
    )
    $dash = [string][char]0x2014
    $tokCell = $(if (-not [string]::IsNullOrEmpty($UsageTotal)) { $UsageTotal }
        elseif ($TokenTotal -gt 0) { Get-NSUsageScale $TokenTotal } else { $dash })
    $timeCell = $(if (-not [string]::IsNullOrEmpty($TimeTotal)) { $TimeTotal } else { $dash })
    # LF on every platform, as the POSIX writer ends its lines.
    $lines = New-Object Collections.Generic.List[string]
    $lines.Add('# Receipts ' + $dash + ' ' + $Date)
    $lines.Add('')
    foreach ($name in $Morning) {
        $lines.Add(('Shift summary: [{0}](./{0})' -f $name))
        $lines.Add('')
    }
    if ($ShiftMap) {
        $lines.Add('Shift file map: [shift-map.md](./shift-map.md)')
        $lines.Add('')
    }
    # The image, then the table, then the summary. The chart file is written beside the index.
    # An empty drawing removes a chart left from an earlier index.
    $tz = [long]0
    $minStart = $null
    foreach ($session in (Get-NSIndexItems $Sessions)) {
        if ($null -eq $session) { continue }
        $start = [long]0
        if (-not [long]::TryParse([string]$session.Start, [ref]$start)) { continue }
        if ($null -eq $minStart -or $start -lt $minStart) { $minStart = $start }
    }
    if ($null -ne $minStart) { $tz = [long](Get-NSTimeZoneOffset $minStart) }
    $drawn = Get-NSReceiptsTimeline $Sessions $ShiftName $Date $tz
    $linked = $false
    if ($Directory.Length -gt 0) {
        $svgPath = Join-Path $Directory 'timeline.svg'
        if ([string]::IsNullOrEmpty([string]$drawn.Svg)) {
            Remove-Item -LiteralPath $svgPath -Force -ErrorAction SilentlyContinue
        }
        else {
            $aside = $svgPath + '.' + [string]$PID
            try {
                [IO.File]::WriteAllText($aside, [string]$drawn.Svg, (New-Object Text.UTF8Encoding($false)))
                Move-Item -LiteralPath $aside -Destination $svgPath -Force
                $linked = $true
            }
            finally { Remove-Item -LiteralPath $aside -Force -ErrorAction SilentlyContinue }
        }
    }
    if ($linked) {
        $lines.Add('![Timeline](./timeline.svg)')
        $lines.Add('')
    }
    $lines.Add('| Item | State | Worker | **Usage** | **Time** | Receipt |')
    $lines.Add('| --- | --- | --- | --- | --- | --- |')
    foreach ($row in $Rows) { $lines.Add($row) }
    $lines.Add(('| **Totals** |  |  | **{0}** | **{1}** |  |' -f $tokCell, $timeCell))
    $summaryLines = New-Object Collections.Generic.List[string]
    foreach ($line in @($drawn.Summary)) {
        if ($line -is [string] -and $line.Length -gt 0) { $summaryLines.Add($line) }
    }
    if ($summaryLines.Count -gt 0) {
        $lines.Add('')
        foreach ($line in $summaryLines) { $lines.Add($line) }
    }
    foreach ($line in (Get-NSReceiptsDatabaseLines $Directory $ReceiptPaths)) { $lines.Add($line) }
    return (($lines -join "`n") + "`n")
}

# The receipts of items nobody finished. A receipt travels into the archive when its item is
# ticked; one whose box is still open stays live, exactly as the box stays in the punch list, so
# the next shift extends the same file rather than a copy of it.
function Get-NSReceiptNamesByState {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [ValidateSet('open', 'ticked')][string]$State = 'open'
    )
    $names = New-Object Collections.Generic.List[string]
    $punch = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'punch-list'
    if ((Test-Path -LiteralPath $punch -PathType Leaf) -and -not (Test-NSReparsePoint $punch)) {
        foreach ($row in (Get-NSItemRows $punch $State)) {
            $names.Add((Get-NSReceiptBase $Workspace $row.Label $row.Id) + '.md')
        }
        # A stopped item is not done, so for its receipt it counts as open.
        if ($State -ceq 'open') {
            foreach ($row in (Get-NSItemRows $punch 'stopped')) {
                $names.Add((Get-NSReceiptBase $Workspace $row.Label $row.Id) + '.md')
            }
        }
    }
    return $names.ToArray()
}

function Get-NSOpenReceiptNames {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    return Get-NSReceiptNamesByState $Workspace 'open'
}

function Get-NSTickedReceiptNames {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    return Get-NSReceiptNamesByState $Workspace 'ticked'
}

# Get-NSReceiptNavLine <previous> <next> <morning> - the one navigation line: the index, the
# previous receipt, the next receipt, and the morning page. An empty neighbour is left out.
# Mirrors ns_receipt_nav_line.
function Get-NSReceiptNavLine {
    param(
        [AllowEmptyString()][string]$Previous = '',
        [AllowEmptyString()][string]$Next = '',
        [AllowEmptyString()][string]$Morning = ''
    )
    $sep = ' ' + $script:NSDot + ' '
    $left = [string][char]0x2190
    $right = [string][char]0x2192
    $parts = New-Object Collections.Generic.List[string]
    $parts.Add('[Index](./README.md)')
    if ($Previous.Length -gt 0) { $parts.Add('[' + $left + ' previous item](./' + $Previous + ')') }
    if ($Next.Length -gt 0) { $parts.Add('[next item ' + $right + '](./' + $Next + ')') }
    if ($Morning.Length -gt 0) { $parts.Add('[Morning page](./' + $Morning + ')') }
    return ($parts -join $sep)
}

# Get-NSReceiptNavText <text> <line> - the receipt with <line> under its heading, between the
# navigation markers. A receipt with no heading is returned unchanged. Mirrors state-receipt-nav.awk.
function Get-NSReceiptNavText {
    param([AllowEmptyString()][string]$Text, [AllowEmptyString()][string]$NavLine)
    $newline = "`n"
    if ($Text.Contains("`r`n")) { $newline = "`r`n" }
    $ends = $Text.EndsWith("`n")
    $rows = New-Object Collections.Generic.List[string]
    $reader = New-Object IO.StringReader($Text)
    while ($true) {
        $row = $reader.ReadLine()
        if ($null -eq $row) { break }
        $rows.Add($row)
    }
    $n = $rows.Count
    $h = -1
    for ($i = 0; $i -lt $n; $i++) {
        if ($rows[$i].StartsWith('# ')) { $h = $i; break }
    }
    if ($h -lt 0) { return $Text }
    $start = -1
    for ($i = $h + 1; $i -lt $n; $i++) {
        if ($rows[$i].Trim().Length -eq 0) { continue }
        if ($rows[$i] -ceq '<!-- nightshift:nav -->') { $start = $i }
        break
    }
    $end = -1
    if ($start -ge 0) {
        for ($i = $start + 1; $i -lt $n; $i++) {
            if ($rows[$i] -ceq '<!-- /nightshift:nav -->') { $end = $i; break }
        }
    }
    if ($start -ge 0 -and $end -eq ($start + 2) -and $rows[$start + 1] -ceq $NavLine) { return $Text }
    $rebuilt = New-Object Collections.Generic.List[string]
    if ($start -ge 0 -and $end -ge 0) {
        for ($i = 0; $i -le $start; $i++) { $rebuilt.Add($rows[$i]) }
        $rebuilt.Add($NavLine)
        for ($i = $end; $i -lt $n; $i++) { $rebuilt.Add($rows[$i]) }
    }
    else {
        for ($i = 0; $i -le $h; $i++) { $rebuilt.Add($rows[$i]) }
        $rebuilt.Add('')
        $rebuilt.Add('<!-- nightshift:nav -->')
        $rebuilt.Add($NavLine)
        $rebuilt.Add('<!-- /nightshift:nav -->')
        $rebuilt.Add('')
        $skipped = $false
        for ($i = $h + 1; $i -lt $n; $i++) {
            if ($rows[$i] -ceq '<!-- nightshift:nav -->') {
                $closeAt = -1
                for ($j = $i + 1; $j -lt $n; $j++) {
                    if ($rows[$j] -ceq '<!-- /nightshift:nav -->') { $closeAt = $j; break }
                }
                if ($closeAt -ge 0) { $i = $closeAt; continue }
            }
            if (-not $skipped -and $rows[$i].Trim().Length -eq 0) { $skipped = $true; continue }
            $skipped = $true
            $rebuilt.Add($rows[$i])
        }
    }
    $text = ($rebuilt -join $newline)
    if ($ends -and -not $text.EndsWith($newline)) { $text += $newline }
    return $text
}

# Set-NSReceiptNavLine <receipt> <line> - put <line> under the heading. The file is rewritten only
# when the text changed, and it keeps its modification time. Mirrors ns_receipt_set_nav.
function Set-NSReceiptNavLine {
    param([Parameter(Mandatory = $true)][string]$Path, [AllowEmptyString()][string]$NavLine)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf) -or (Test-NSReparsePoint $Path)) { return }
    $utf8 = New-Object Text.UTF8Encoding($false)
    $text = [IO.File]::ReadAllText($Path)
    $updated = Get-NSReceiptNavText $text $NavLine
    if ($updated -ceq $text) { return }
    $stamp = [IO.File]::GetLastWriteTimeUtc($Path)
    $dir = Split-Path -Parent $Path
    $tmp = Join-Path $dir ('.receipt-nav.' + [guid]::NewGuid().ToString('N'))
    try {
        [IO.File]::WriteAllText($tmp, $updated, $utf8)
        [IO.File]::SetLastWriteTimeUtc($tmp, $stamp)
        Move-Item -LiteralPath $tmp -Destination $Path -Force
        [IO.File]::SetLastWriteTimeUtc($Path, $stamp)
    }
    finally { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
}

# Set-NSReceiptNavigation <directory> <paths> - one navigation line under each receipt's heading.
# <paths> is the index order. A receipt that does not exist yet is left out of the chain, so a link
# names a file beside it. A missing end or morning page is left off the line. Mirrors
# ns_receipts_stamp_nav.
function Set-NSReceiptNavigation {
    param([Parameter(Mandatory = $true)][string]$Directory, [AllowEmptyCollection()][string[]]$Paths = @())
    $index = Join-Path $Directory 'README.md'
    if (-not (Test-Path -LiteralPath $index -PathType Leaf) -or (Test-NSReparsePoint $index)) { return }
    $morning = ''
    $names = (Get-NSReceiptsMorningNames $Directory)
    if ($names.Count -gt 0) { $morning = [string]$names[$names.Count - 1] }
    $have = New-Object Collections.Generic.List[string]
    foreach ($path in @($Paths)) {
        if ([string]::IsNullOrEmpty($path)) { continue }
        if ((Test-Path -LiteralPath $path -PathType Leaf) -and -not (Test-NSReparsePoint $path)) { $have.Add($path) }
    }
    for ($i = 0; $i -lt $have.Count; $i++) {
        $prev = ''
        $next = ''
        if ($i -gt 0) { $prev = [IO.Path]::GetFileName($have[$i - 1]) }
        if ($i -lt ($have.Count - 1)) { $next = [IO.Path]::GetFileName($have[$i + 1]) }
        Set-NSReceiptNavLine $have[$i] (Get-NSReceiptNavLine $prev $next $morning)
    }
}

# Write-NSArchiveReceiptsIndex <directory> <date> [-OpenNames] - the index of the item receipts
# filed in that directory, written only when at least one landed there. A receipt named in
# -OpenNames belongs to an item still open and is listed as open. Links stay siblings, because the
# receipts it lists are in that directory too. Each receipt then links to that index, the receipts
# beside it, and the morning page.
# Get-NSReceiptItemOrderKey <name> - the ordinal sort key that puts receipts in item order: numbered
# items by value (1, 2, 10), then letter-and-number ids by letters and value (A1, A2, A10, B1), then
# the rest by name. Keys are tab-separated, so tab ends a shorter field first.
function Get-NSReceiptItemOrderKey {
    param([Parameter(Mandatory = $true)][string]$Name)
    $class = 2
    $prefix = ''
    $number = ''
    if ($Name -cmatch '^([0-9]+)') {
        $class = 0
        $number = $Matches[1]
    }
    elseif ($Name -cmatch '^([A-Za-z]+)([0-9]+)') {
        $class = 1
        $prefix = $Matches[1].ToLowerInvariant()
        $number = $Matches[2]
    }
    $number = $number.TrimStart([char]'0')
    if ($class -lt 2 -and $number.Length -eq 0) { $number = '0' }
    return ("{0}`t{1}`t{2:D4}{3}`t{4}" -f $class, $prefix, $number.Length, $number, $Name)
}

function Write-NSArchiveReceiptsIndex {
    param(
        [Parameter(Mandatory = $true)][string]$Directory,
        [Parameter(Mandatory = $true)][string]$Date,
        [string[]]$OpenNames = @()
    )
    if (-not (Test-Path -LiteralPath $Directory -PathType Container)) { return }
    if (Test-NSReparsePoint $Directory) { return }
    $index = Join-Path $Directory 'README.md'
    if (Test-NSReparsePoint $index) { return }
    # Each receipt is listed under its heading, in the heading's item order, so a receipt named for
    # its item's id sorts by the number and title it shows.
    $names = New-Object Collections.Generic.List[string]
    $labels = New-Object Collections.Generic.List[string]
    foreach ($file in @(Get-ChildItem -LiteralPath $Directory -File -Force -ErrorAction SilentlyContinue)) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $name = $file.Name
        if (-not $name.EndsWith('.md', [StringComparison]::Ordinal)) { continue }
        if ($name -ceq 'README.md' -or
            $name.StartsWith('morning-', [StringComparison]::Ordinal) -or
            $name.StartsWith('x-', [StringComparison]::Ordinal) -or
            $name.EndsWith('.original.md', [StringComparison]::Ordinal) -or $name -ceq 'shift-map.md' -or $name -ceq 'architecture.md') { continue }
        $label = ''
        foreach ($line in [IO.File]::ReadAllLines($file.FullName)) {
            if ($line -cmatch '^# (.+)$') { $label = $Matches[1]; break }
        }
        if ([string]::IsNullOrEmpty($label)) { continue }
        $names.Add($name)
        $labels.Add($label)
    }
    $order = $names.ToArray()
    $headings = $labels.ToArray()
    if ($order.Length -gt 1) {
        $keys = [string[]]@(for ($i = 0; $i -lt $order.Length; $i++) {
                (Get-NSReceiptItemOrderKey $headings[$i]) + "`t" + $order[$i]
            })
        $index2 = [int[]](0..($order.Length - 1))
        [Array]::Sort($keys, $index2, [StringComparer]::Ordinal)
        $order = [string[]]@($index2 | ForEach-Object { $names[$_] })
        $headings = [string[]]@($index2 | ForEach-Object { $labels[$_] })
    }
    $metas = New-Object Collections.Generic.List[object]
    $sessions = New-Object Collections.Generic.List[object]
    $navPaths = New-Object Collections.Generic.List[string]
    $owner = Get-NSReceiptsOwnerRun $Directory
    $twork = [long]0; $tpause = [long]0
    $offUsage = $false; $offTime = $false
    $usageTotal = New-NSIndexUsageTotal
    for ($i = 0; $i -lt $order.Length; $i++) {
        $name = $order[$i]
        $label = $headings[$i]
        $path = Join-Path $Directory $name
        $navPaths.Add($path)
        $cells = Get-NSReceiptUsageCells $path
        Add-NSIndexUsage $usageTotal $cells
        $twork += [long]$cells['Work']; $tpause += [long]$cells['Pause']
        if ($cells['Tokens'] -ceq 'off') { $offUsage = $true }
        if ($cells['Time'] -ceq 'off') { $offTime = $true }
        $state = $(if ($OpenNames -ccontains $name) { 'open' } else { 'ticked' })
        $facts = Get-NSReceiptSpanFacts $path $owner
        $worker = Format-NSIndexWorker $facts.Workers $facts.Models
        Add-NSIndexSessionNotes $sessions $label $owner $path
        $metas.Add([pscustomobject]@{
                Label = $label; State = $state; Worker = $worker; Usage = [string]$cells['Tokens']
                Work = [long]$cells['Work']; Pause = [long]$cells['Pause']
                Link = (Get-NSReceiptCell $Directory $name); Time = [string]$cells['Time']
            })
    }
    if ($metas.Count -eq 0) {
        Remove-Item -LiteralPath (Join-Path $Directory 'timeline.svg') -Force -ErrorAction SilentlyContinue
        return
    }
    $utf8 = New-Object Text.UTF8Encoding($false)
    [IO.File]::WriteAllText($index,
        (Get-NSReceiptsIndexPage -Date $Date -Rows (Get-NSIndexCoordinatedRows $metas $sessions) `
            -UsageTotal (Get-NSIndexTotal (Get-NSIndexUsageTotalCell $usageTotal) $offUsage) `
            -TimeTotal (Get-NSIndexTotal (Get-NSReceiptsTimeTotalCell $twork $tpause) $offTime) `
            -Morning (Get-NSReceiptsMorningNames $Directory) -ShiftMap:(Test-NSShiftMapPage $Directory) `
            -Sessions $sessions -Directory $Directory -ShiftName '' -ReceiptPaths $navPaths.ToArray()), $utf8)
    if ((Test-Path -LiteralPath $index -PathType Leaf) -and -not (Test-NSReparsePoint $index)) {
        Set-NSReceiptNavigation $Directory $navPaths.ToArray()
    }
}

# ---------------------------------------------------------------- the team's branches
