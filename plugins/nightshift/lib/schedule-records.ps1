# schedule-records.ps1 - Markdown records for schedules and for each of their runs.
#
# Dot-sourced by schedule.ps1 once a record verb is on the command line. add, list, show,
# change, pause, resume and remove write and read those records. They start nothing and
# register nothing. A project schedule lives in the project's .nightshift/schedules/.
# A person-wide schedule lives in the per-user Nightshift folder, under schedules/.
# Each run is its own file under schedules/runs/<schedule-id>/.
# The lock is the same pid file the other runtime claims, so the two cannot corrupt one record.

Set-StrictMode -Version 2.0

function Stop-NSSchedule {
    param([Parameter(Mandatory = $true)][string]$Message)
    [Console]::Error.WriteLine("schedule: $Message")
    exit 1
}

function Test-NSSchedSeen {
    param([Parameter(Mandatory = $true)][string]$Key)
    return $script:NSSchedBound.ContainsKey($Key)
}

function Get-NSSchedArg {
    param([Parameter(Mandatory = $true)][string]$Key)
    if (-not $script:NSSchedArg.ContainsKey($Key) -or $null -eq $script:NSSchedArg[$Key]) { return '' }
    return [string]$script:NSSchedArg[$Key]
}

function Get-NSSchedTrim {
    param([AllowEmptyString()][string]$Text)
    if ($null -eq $Text) { return '' }
    return $Text.Trim()
}

function Split-NSSchedLines {
    param([AllowEmptyString()][string]$Text)
    $lines = New-Object System.Collections.Generic.List[string]
    if ([string]::IsNullOrEmpty($Text)) { return $lines }
    $norm = $Text.Replace("`r`n", "`n").Replace("`r", "`n")
    if ($norm.EndsWith("`n")) { $norm = $norm.Substring(0, $norm.Length - 1) }
    if ($norm.Length -eq 0) { return $lines }
    foreach ($line in $norm.Split([char]10)) { $lines.Add($line) }
    return $lines
}

function Test-NSSchedDate {
    param([AllowEmptyString()][string]$Text)
    if ($Text -notmatch '^([0-9]{4})-([0-9]{2})-([0-9]{2})$') { return $false }
    $year = [int]$Matches[1]
    $month = [int]$Matches[2]
    $day = [int]$Matches[3]
    if ($month -lt 1 -or $month -gt 12 -or $day -lt 1) { return $false }
    $dim = @(31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31)
    $max = $dim[$month - 1]
    $leap = ($year % 4 -eq 0) -and (($year % 100 -ne 0) -or ($year % 400 -eq 0))
    if ($month -eq 2 -and -not $leap) { $max = 28 }
    return ($day -le $max)
}

function Test-NSSchedTime {
    param([AllowEmptyString()][string]$Text)
    return $Text -match '^(0[0-9]|1[0-9]|2[0-3]):[0-5][0-9]$'
}

function Test-NSSchedUtc {
    param([AllowEmptyString()][string]$Text)
    if ($Text -notmatch '^([0-9]{4}-[0-9]{2}-[0-9]{2})T([0-9]{2}:[0-9]{2}:[0-9]{2})Z$') { return $false }
    $datePart = $Matches[1]
    $timePart = $Matches[2]
    if (-not (Test-NSSchedDate $datePart)) { return $false }
    return $timePart -match '^(0[0-9]|1[0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]$'
}

function Test-NSSchedId {
    param([AllowEmptyString()][string]$Text)
    return $Text -match '^[a-z][a-z0-9]{3}$'
}

function Get-NSSchedWhole {
    param([AllowEmptyString()][string]$Text, [long]$Min, [long]$Max)
    if ($Text -notmatch '^[0-9]+$' -or $Text.Length -gt 9) { return $null }
    $number = 0L
    if (-not [long]::TryParse($Text, [ref]$number)) { return $null }
    if ($number -lt $Min -or $number -gt $Max) { return $null }
    return [string]$number
}

function Test-NSSchedPlain {
    param([AllowEmptyString()][string]$Text, [int]$Max)
    if ([string]::IsNullOrEmpty($Text) -or $Text.Length -gt $Max) { return $false }
    foreach ($char in $Text.ToCharArray()) {
        if ([char]::IsControl($char)) { return $false }
    }
    return $true
}

function Test-NSSchedNoMarker {
    param([AllowEmptyString()][string]$Text)
    foreach ($line in (Split-NSSchedLines $Text)) {
        if ($line -ceq '## Prompt' -or $line -ceq '## Context') { return $false }
    }
    return $true
}

function Get-NSSchedWeekdays {
    param([AllowEmptyString()][string]$Text)
    $name = @{
        mon = 'mon'; monday = 'mon'
        tue = 'tue'; tues = 'tue'; tuesday = 'tue'
        wed = 'wed'; wednesday = 'wed'
        thu = 'thu'; thur = 'thu'; thurs = 'thu'; thursday = 'thu'
        fri = 'fri'; friday = 'fri'
        sat = 'sat'; saturday = 'sat'
        sun = 'sun'; sunday = 'sun'
    }
    $order = @('mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun')
    $have = @{}
    if ([string]::IsNullOrEmpty($Text)) { return $null }
    foreach ($part in $Text.Split(',')) {
        $token = $part.Trim().ToLowerInvariant()
        if (-not $name.ContainsKey($token)) { return $null }
        $have[$name[$token]] = $true
    }
    $picked = New-Object System.Collections.Generic.List[string]
    foreach ($day in $order) {
        if ($have.ContainsKey($day)) { $picked.Add($day) }
    }
    if ($picked.Count -eq 0) { return $null }
    return ($picked -join ',')
}

function Get-NSSchedProjects {
    param([AllowEmptyString()][string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return $null }
    $picked = New-Object System.Collections.Generic.List[string]
    foreach ($part in $Text.Split(',')) {
        $token = $part.Trim()
        if ([string]::IsNullOrEmpty($token) -or $token.Length -gt 512) { return $null }
        if ($token.Contains("`n") -or $token.Contains("`r")) { return $null }
        $picked.Add($token)
    }
    if ($picked.Count -eq 0) { return $null }
    return ($picked -join ',')
}

function Test-NSSchedZone {
    param([AllowEmptyString()][string]$Text)
    if ([string]::IsNullOrEmpty($Text) -or $Text.Length -gt 64) { return $false }
    return $Text -match '^[A-Za-z0-9_][A-Za-z0-9_+-]*(/[A-Za-z0-9_][A-Za-z0-9_+-]*)*$'
}

function Test-NSSchedSkill {
    param([AllowEmptyString()][string]$Text)
    return $Text -match '^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$'
}

function Get-NSSchedWhenText {
    param(
        [AllowEmptyString()][string]$Cadence,
        [AllowEmptyString()][string]$Every,
        [AllowEmptyString()][string]$Time,
        [AllowEmptyString()][string]$Weekdays,
        [AllowEmptyString()][string]$Monthday,
        [AllowEmptyString()][string]$Date
    )
    switch ($Cadence) {
        'minutes' { if ($Every -eq '1') { return 'every 1 minute' }; return "every $Every minutes" }
        'hours' { if ($Every -eq '1') { return 'every 1 hour' }; return "every $Every hours" }
        'daily' { return "daily at $Time" }
        'weekly' { return "weekly on $Weekdays at $Time" }
        'monthly' { return "monthly on $Monthday at $Time" }
        'once' {
            if (-not [string]::IsNullOrEmpty($Time)) { return "once on $Date at $Time" }
            return "once on $Date"
        }
        default { return $null }
    }
}

function Get-NSSchedUtcNow {
    return ([DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss', [Globalization.CultureInfo]::InvariantCulture) + 'Z')
}

function Initialize-NSSchedWorkspace {
    if ($script:NSSchedReady) { return }
    $requested = Get-NSSchedArg 'Project'
    $hostPath = $requested
    try {
        $hostPath = Resolve-NSCanonicalPath $requested
    }
    catch {
        Stop-NSSchedule "cannot cd to $requested"
    }
    $link = Join-Path $hostPath '.nightshift-link'
    if (Test-NSPathEntry $link) {
        try {
            $hostPath = Resolve-NSWorkspaceRoot $hostPath
        }
        catch {
            Stop-NSSchedule "invalid .nightshift-link at $hostPath - Nightshift will not guess a workspace"
        }
    }
    $script:NSSchedWs = $hostPath
    $script:NSSchedReady = $true
}

function Initialize-NSSchedProjectDir {
    if ($script:NSSchedProjectReady) { return }
    Initialize-NSSchedWorkspace
    $ns = Join-Path $script:NSSchedWs '.nightshift'
    if (-not (Test-Path -LiteralPath $ns -PathType Container)) {
        $script:NSSchedProjectDir = ''
        $script:NSSchedProjectReady = $true
        return
    }
    $kind = Get-NSStateKind $script:NSSchedWs
    if ($kind -eq 'malformed' -or $kind -eq 'future') {
        Stop-NSSchedule (Get-NSStateRefuseMessage $kind)
    }
    try {
        $script:NSSchedProjectDir = Get-NSLayoutPath $ns 'schedules'
    }
    catch {
        $script:NSSchedProjectDir = Join-Path $ns 'schedules'
    }
    $script:NSSchedProjectReady = $true
}

function Get-NSSchedPersonDir {
    return (Join-Path (Get-NSCatalogUserRoot) 'schedules')
}

function Set-NSSchedDir {
    param([Parameter(Mandatory = $true)][string]$Scope)
    switch ($Scope) {
        'project' {
            Initialize-NSSchedProjectDir
            if ([string]::IsNullOrEmpty($script:NSSchedProjectDir)) {
                Stop-NSSchedule "no .nightshift at $($script:NSSchedWs) - run Setup first (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)"
            }
            $script:NSSchedDir = $script:NSSchedProjectDir
        }
        'person' { $script:NSSchedDir = Get-NSSchedPersonDir }
        default { Stop-NSSchedule '--scope must be project or person' }
    }
}

function Exit-NSSchedLock {
    if ([string]::IsNullOrEmpty($script:NSSchedLockDir)) { return }
    Remove-Item -LiteralPath $script:NSSchedLockDir -Recurse -Force -ErrorAction SilentlyContinue
    $script:NSSchedLockDir = ''
}

function Test-NSSchedProcessAlive {
    param([AllowEmptyString()][string]$Holder)
    if ($Holder -notmatch '^[0-9]+$') { return $true }
    try {
        $null = [Diagnostics.Process]::GetProcessById([int]$Holder)
        return $true
    }
    catch {
        return $false
    }
}

function Enter-NSSchedLock {
    param([Parameter(Mandatory = $true)][string]$Dir)
    try {
        $null = [IO.Directory]::CreateDirectory($Dir)
    }
    catch {
        Stop-NSSchedule "cannot create $Dir"
    }
    if (Test-NSReparsePoint $Dir) {
        Stop-NSSchedule "schedules directory is a link: $Dir"
    }
    $lockDir = Join-Path $Dir '.lock.d'
    $pidPath = Join-Path $lockDir 'pid'
    for ($try = 1; $try -le 10; $try++) {
        $claimed = $false
        try {
            $null = [IO.Directory]::CreateDirectory($lockDir)
            $stream = New-Object IO.FileStream ($pidPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
            try {
                $bytes = [Text.Encoding]::ASCII.GetBytes("$PID")
                $stream.Write($bytes, 0, $bytes.Length)
            }
            finally {
                $stream.Dispose()
            }
            $claimed = $true
        }
        catch {
            $claimed = $false
        }
        if ($claimed) {
            $script:NSSchedLockDir = $lockDir
            return
        }
        $holder = ''
        if (Test-Path -LiteralPath $pidPath -PathType Leaf) {
            try { $holder = [IO.File]::ReadAllText($pidPath).Trim() } catch { $holder = '' }
        }
        if ($holder -match '^[0-9]+$' -and -not (Test-NSSchedProcessAlive $holder)) {
            Remove-Item -LiteralPath $lockDir -Recurse -Force -ErrorAction SilentlyContinue
            continue
        }
        Start-Sleep -Milliseconds 200
    }
    Stop-NSSchedule 'the schedule lock is busy'
}

function Get-NSSchedFileName {
    param([AllowEmptyString()][string]$Name, [Parameter(Mandatory = $true)][string]$Id)
    $slug = Get-NSReceiptSlug $Name
    if ([string]::IsNullOrEmpty($slug)) { return "schedule-$Id.md" }
    return "$slug-$Id.md"
}

function Find-NSSchedInDir {
    param([AllowEmptyString()][string]$Dir, [Parameter(Mandatory = $true)][string]$Id)
    if ([string]::IsNullOrEmpty($Dir)) { return '' }
    if (-not (Test-Path -LiteralPath $Dir -PathType Container) -or (Test-NSReparsePoint $Dir)) { return '' }
    $hits = New-Object System.Collections.Generic.List[string]
    foreach ($file in (Get-ChildItem -LiteralPath $Dir -Filter "*-$Id.md" -File -Force -ErrorAction SilentlyContinue)) {
        if (Test-NSReparsePoint $file.FullName) { continue }
        if ((Get-NSRecordHeaderField $file.FullName 'id') -ceq $Id) { $hits.Add($file.FullName) }
    }
    if ($hits.Count -eq 0) { return '' }
    return @($hits | Sort-Object)[0]
}

function Find-NSSchedSchedule {
    param([Parameter(Mandatory = $true)][string]$Id, [AllowEmptyString()][string]$Scope)
    $script:NSSchedHitScope = ''
    $script:NSSchedHitFile = ''
    $found = 0
    Initialize-NSSchedProjectDir
    if ([string]::IsNullOrEmpty($Scope) -or $Scope -eq 'project') {
        if (-not [string]::IsNullOrEmpty($script:NSSchedProjectDir)) {
            $projectFile = Find-NSSchedInDir $script:NSSchedProjectDir $Id
            if (-not [string]::IsNullOrEmpty($projectFile)) {
                $script:NSSchedHitScope = 'project'
                $script:NSSchedHitFile = $projectFile
                $found++
            }
        }
    }
    if ([string]::IsNullOrEmpty($Scope) -or $Scope -eq 'person') {
        $personFile = Find-NSSchedInDir (Get-NSSchedPersonDir) $Id
        if (-not [string]::IsNullOrEmpty($personFile)) {
            if ($found -eq 1) {
                Stop-NSSchedule "$Id is both a project schedule and a person schedule; pass --scope"
            }
            $script:NSSchedHitScope = 'person'
            $script:NSSchedHitFile = $personFile
            $found++
        }
    }
    return ($found -eq 1)
}

function Test-NSSchedRunTaken {
    param([Parameter(Mandatory = $true)][string]$Dir, [Parameter(Mandatory = $true)][string]$Id)
    $runs = Join-Path $Dir 'runs'
    if (-not (Test-Path -LiteralPath $runs -PathType Container) -or (Test-NSReparsePoint $runs)) { return $false }
    foreach ($child in (Get-ChildItem -LiteralPath $runs -Directory -Force -ErrorAction SilentlyContinue)) {
        if (Test-NSReparsePoint $child.FullName) { continue }
        $file = Join-Path $child.FullName "$Id.md"
        if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { continue }
        if ((Get-NSRecordHeaderField $file 'id') -ceq $Id) { return $true }
    }
    return $false
}

function New-NSSchedId {
    param([Parameter(Mandatory = $true)][string]$Dir, [Parameter(Mandatory = $true)][string]$Kind)
    $letters = 'abcdefghijklmnopqrstuvwxyz'
    $alphabet = 'abcdefghijklmnopqrstuvwxyz0123456789'
    for ($try = 0; $try -lt 64; $try++) {
        $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
        $bytes = New-Object byte[] 4
        try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }
        $id = $letters.Substring($bytes[0] % 26, 1) + $alphabet.Substring($bytes[1] % 36, 1) + $alphabet.Substring($bytes[2] % 36, 1) + $alphabet.Substring($bytes[3] % 36, 1)
        if (-not (Test-NSSchedId $id)) { return '' }
        if ($Kind -eq 'schedule') {
            if (-not [string]::IsNullOrEmpty((Find-NSSchedInDir $Dir $id))) { continue }
        }
        elseif (Test-NSSchedRunTaken $Dir $id) { continue }
        return $id
    }
    return ''
}

function Write-NSSchedFile {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text)
    if (Test-NSReparsePoint $Path) {
        Stop-NSSchedule "refusing to replace a link: $Path"
    }
    $parent = Split-Path -Parent $Path
    $tmp = Join-Path $parent ('.' + $PID + '.' + [guid]::NewGuid().ToString('N') + '.tmp')
    $utf8 = New-Object System.Text.UTF8Encoding $false
    try {
        [IO.File]::WriteAllText($tmp, $Text, $utf8)
        if ((Test-Path -LiteralPath $Path -PathType Leaf) -and -not (Test-NSReparsePoint $Path)) {
            [IO.File]::Delete($Path)
        }
        [IO.File]::Move($tmp, $Path)
    }
    catch {
        if (Test-Path -LiteralPath $tmp) {
            Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        }
        Stop-NSSchedule "cannot write $Path"
    }
}

function Read-NSSchedPrompt {
    param([Parameter(Mandatory = $true)][string]$Path)
    $script:NSR.Prompt = ''
    $script:NSR.Context = ''
    if ((Get-NSRecordHeaderField $Path 'kind') -cne 'prompt') { return }
    $phase = 'title'
    $prompt = New-Object System.Collections.Generic.List[string]
    $context = New-Object System.Collections.Generic.List[string]
    foreach ($line in (Split-NSSchedLines (Get-NSRecordHeaderBody $Path))) {
        if ($phase -eq 'title') { $phase = 'aftertitle'; continue }
        if ($phase -eq 'aftertitle' -and $line -eq '') { $phase = 'mark'; continue }
        if ($phase -eq 'aftertitle') { $phase = 'mark' }
        if ($phase -eq 'mark' -and $line -eq '## Prompt') { $phase = 'afterprompt'; continue }
        if ($phase -eq 'mark') { Stop-NSSchedule "schedule record has no prompt: $Path" }
        if ($phase -eq 'afterprompt' -and $line -eq '') { $phase = 'prompt'; continue }
        if ($phase -eq 'afterprompt') { $phase = 'prompt' }
        if ($phase -eq 'prompt' -and $line -eq '## Context') { $phase = 'aftercontext'; continue }
        if ($phase -eq 'prompt') { $prompt.Add($line); continue }
        if ($phase -eq 'aftercontext' -and $line -eq '') { $phase = 'context'; continue }
        if ($phase -eq 'aftercontext') { $phase = 'context' }
        if ($phase -eq 'context') { $context.Add($line); continue }
    }
    if ($phase -eq 'title' -or $phase -eq 'aftertitle' -or $phase -eq 'mark') {
        Stop-NSSchedule "schedule record has no prompt: $Path"
    }
    $script:NSR.Prompt = ($prompt -join "`n")
    $script:NSR.Context = ($context -join "`n")
}

function Initialize-NSSchedBlank {
    $script:NSR = @{
        Id = ''; Scope = 'project'; Name = ''; Status = 'active'; Cadence = ''; Every = ''
        Time = ''; Weekdays = ''; Monthday = ''; Date = ''; Zone = ''; Kind = ''; Skill = ''
        Plan = ''; Host = ''; Model = ''; Effort = ''; Overlap = 'skip'; Missed = 'run'
        Limit = ''; Until = ''; Projects = ''; Created = ''; Prompt = ''; Context = ''; File = ''
    }
}

function Read-NSSchedSchedule {
    param([Parameter(Mandatory = $true)][string]$Path)
    Initialize-NSSchedBlank
    $script:NSR.File = $Path
    $script:NSR.Id = Get-NSRecordHeaderField $Path 'id'
    $script:NSR.Scope = Get-NSRecordHeaderField $Path 'scope'
    $script:NSR.Name = Get-NSRecordHeaderField $Path 'name'
    $script:NSR.Status = Get-NSRecordHeaderField $Path 'status'
    if ([string]::IsNullOrEmpty($script:NSR.Status)) { $script:NSR.Status = 'active' }
    $script:NSR.Cadence = Get-NSRecordHeaderField $Path 'cadence'
    $script:NSR.Every = Get-NSRecordHeaderField $Path 'every'
    $script:NSR.Time = Get-NSRecordHeaderField $Path 'time'
    $script:NSR.Weekdays = Get-NSRecordHeaderField $Path 'weekdays'
    $script:NSR.Monthday = Get-NSRecordHeaderField $Path 'monthday'
    $script:NSR.Date = Get-NSRecordHeaderField $Path 'date'
    $script:NSR.Zone = Get-NSRecordHeaderField $Path 'timezone'
    $script:NSR.Kind = Get-NSRecordHeaderField $Path 'kind'
    $script:NSR.Skill = Get-NSRecordHeaderField $Path 'skill'
    $script:NSR.Plan = Get-NSRecordHeaderField $Path 'plan'
    $script:NSR.Host = Get-NSRecordHeaderField $Path 'host'
    $script:NSR.Model = Get-NSRecordHeaderField $Path 'model'
    $script:NSR.Effort = Get-NSRecordHeaderField $Path 'effort'
    $script:NSR.Overlap = Get-NSRecordHeaderField $Path 'overlap'
    if ([string]::IsNullOrEmpty($script:NSR.Overlap)) { $script:NSR.Overlap = 'skip' }
    $script:NSR.Missed = Get-NSRecordHeaderField $Path 'missed'
    if ([string]::IsNullOrEmpty($script:NSR.Missed)) { $script:NSR.Missed = 'run' }
    $script:NSR.Limit = Get-NSRecordHeaderField $Path 'limit'
    $script:NSR.Until = Get-NSRecordHeaderField $Path 'until'
    $script:NSR.Projects = Get-NSRecordHeaderField $Path 'projects'
    $script:NSR.Created = Get-NSRecordHeaderField $Path 'created'
    Read-NSSchedPrompt $Path
}

function Add-NSSchedLine {
    param($Builder, [string]$Key, [AllowEmptyString()][string]$Value)
    if ([string]::IsNullOrEmpty($Value)) { return }
    [void]$Builder.AppendLine("${Key}: $Value")
}

function Get-NSSchedScheduleText {
    $builder = New-Object System.Text.StringBuilder
    [void]$builder.AppendLine('---')
    [void]$builder.AppendLine("id: $($script:NSR.Id)")
    [void]$builder.AppendLine("scope: $($script:NSR.Scope)")
    [void]$builder.AppendLine("name: $($script:NSR.Name)")
    [void]$builder.AppendLine("status: $($script:NSR.Status)")
    [void]$builder.AppendLine("cadence: $($script:NSR.Cadence)")
    Add-NSSchedLine $builder 'every' $script:NSR.Every
    Add-NSSchedLine $builder 'time' $script:NSR.Time
    Add-NSSchedLine $builder 'weekdays' $script:NSR.Weekdays
    Add-NSSchedLine $builder 'monthday' $script:NSR.Monthday
    Add-NSSchedLine $builder 'date' $script:NSR.Date
    Add-NSSchedLine $builder 'timezone' $script:NSR.Zone
    [void]$builder.AppendLine("kind: $($script:NSR.Kind)")
    Add-NSSchedLine $builder 'skill' $script:NSR.Skill
    Add-NSSchedLine $builder 'plan' $script:NSR.Plan
    Add-NSSchedLine $builder 'host' $script:NSR.Host
    Add-NSSchedLine $builder 'model' $script:NSR.Model
    Add-NSSchedLine $builder 'effort' $script:NSR.Effort
    [void]$builder.AppendLine("overlap: $($script:NSR.Overlap)")
    [void]$builder.AppendLine("missed: $($script:NSR.Missed)")
    Add-NSSchedLine $builder 'limit' $script:NSR.Limit
    Add-NSSchedLine $builder 'until' $script:NSR.Until
    Add-NSSchedLine $builder 'projects' $script:NSR.Projects
    [void]$builder.AppendLine("created: $($script:NSR.Created)")
    [void]$builder.AppendLine('---')
    [void]$builder.AppendLine("# $($script:NSR.Name)")
    if ($script:NSR.Kind -eq 'prompt') {
        [void]$builder.Append("`n## Prompt`n`n$($script:NSR.Prompt)")
        if (-not [string]::IsNullOrEmpty($script:NSR.Context)) {
            [void]$builder.Append("`n## Context`n`n$($script:NSR.Context)")
        }
    }
    [void]$builder.Append("`n")
    return ($builder.ToString() -replace "`r`n", "`n" -replace "`r", "`n")
}

function Write-NSSchedField {
    param([string]$Key, [AllowEmptyString()][string]$Value)
    if ([string]::IsNullOrEmpty($Value)) { return }
    if ($Value.Contains("`n")) {
        [Console]::Out.WriteLine("${Key}:")
        [Console]::Out.WriteLine($Value)
    }
    else {
        [Console]::Out.WriteLine("${Key}: $Value")
    }
}

function Get-NSSchedRunLines {
    param([Parameter(Mandatory = $true)][string]$Dir, [Parameter(Mandatory = $true)][string]$Id)
    $runDir = Join-Path (Join-Path $Dir 'runs') $Id
    $rows = New-Object System.Collections.Generic.List[object]
    if (-not (Test-Path -LiteralPath $runDir -PathType Container) -or (Test-NSReparsePoint $runDir)) { return '' }
    foreach ($file in (Get-ChildItem -LiteralPath $runDir -Filter '*.md' -File -Force -ErrorAction SilentlyContinue)) {
        if (Test-NSReparsePoint $file.FullName) { continue }
        $runId = Get-NSRecordHeaderField $file.FullName 'id'
        if ([string]::IsNullOrEmpty($runId)) { continue }
        $rows.Add([pscustomobject]@{
                Id = $runId
                Started = Get-NSRecordHeaderField $file.FullName 'started'
                Outcome = Get-NSRecordHeaderField $file.FullName 'outcome'
                Ended = Get-NSRecordHeaderField $file.FullName 'ended'
            })
    }
    if ($rows.Count -eq 0) { return '' }
    $lines = New-Object System.Collections.Generic.List[string]
    foreach ($row in ($rows | Sort-Object Started, Id)) {
        $lines.Add("$($row.Id)`t$($row.Outcome)`t$($row.Started)`t$($row.Ended)")
    }
    return ($lines -join "`n")
}

function Write-NSSchedSchedule {
    param([Parameter(Mandatory = $true)][string]$Path)
    Read-NSSchedSchedule $Path
    $dir = Split-Path -Parent $Path
    $when = Get-NSSchedWhenText $script:NSR.Cadence $script:NSR.Every $script:NSR.Time $script:NSR.Weekdays $script:NSR.Monthday $script:NSR.Date
    if ([string]::IsNullOrEmpty($when)) { $when = [string]$script:NSR.Cadence }
    [Console]::Out.WriteLine("schedule $($script:NSR.Id)")
    [Console]::Out.WriteLine("file: $Path")
    [Console]::Out.WriteLine("scope: $($script:NSR.Scope)")
    [Console]::Out.WriteLine("name: $($script:NSR.Name)")
    [Console]::Out.WriteLine("status: $($script:NSR.Status)")
    [Console]::Out.WriteLine("cadence: $($script:NSR.Cadence)")
    Write-NSSchedField 'every' $script:NSR.Every
    Write-NSSchedField 'time' $script:NSR.Time
    Write-NSSchedField 'weekdays' $script:NSR.Weekdays
    Write-NSSchedField 'monthday' $script:NSR.Monthday
    Write-NSSchedField 'date' $script:NSR.Date
    Write-NSSchedField 'timezone' $script:NSR.Zone
    [Console]::Out.WriteLine("kind: $($script:NSR.Kind)")
    Write-NSSchedField 'skill' $script:NSR.Skill
    Write-NSSchedField 'plan' $script:NSR.Plan
    Write-NSSchedField 'host' $script:NSR.Host
    Write-NSSchedField 'model' $script:NSR.Model
    Write-NSSchedField 'effort' $script:NSR.Effort
    [Console]::Out.WriteLine("overlap: $($script:NSR.Overlap)")
    [Console]::Out.WriteLine("missed: $($script:NSR.Missed)")
    Write-NSSchedField 'limit' $script:NSR.Limit
    Write-NSSchedField 'until' $script:NSR.Until
    Write-NSSchedField 'projects' $script:NSR.Projects
    [Console]::Out.WriteLine("created: $($script:NSR.Created)")
    [Console]::Out.WriteLine("when: $when")
    Write-NSSchedField 'prompt' $script:NSR.Prompt
    Write-NSSchedField 'context' $script:NSR.Context
    $runs = Get-NSSchedRunLines $dir $script:NSR.Id
    if (-not [string]::IsNullOrEmpty($runs)) {
        [Console]::Out.WriteLine('runs:')
        [Console]::Out.WriteLine($runs)
    }
    else {
        [Console]::Out.WriteLine('runs: none')
    }
}

function Assert-NSSchedSchedule {
    if (-not (Test-NSSchedPlain $script:NSR.Name 200)) {
        Stop-NSSchedule '--name needs one line, at most 200 characters'
    }
    if ($script:NSR.Scope -notin @('project', 'person')) { Stop-NSSchedule '--scope must be project or person' }
    if ($script:NSR.Status -notin @('active', 'paused')) { Stop-NSSchedule 'status must be active or paused' }
    $extra = ''
    switch ($script:NSR.Cadence) {
        { $_ -in @('minutes', 'hours') } {
            if ([string]::IsNullOrEmpty($script:NSR.Every)) { Stop-NSSchedule "--cadence $($script:NSR.Cadence) needs --every" }
            $extra = "$($script:NSR.Time)$($script:NSR.Weekdays)$($script:NSR.Monthday)$($script:NSR.Date)"
            if (-not [string]::IsNullOrEmpty($extra)) { Stop-NSSchedule "--cadence $($script:NSR.Cadence) only takes --every" }
        }
        'daily' {
            if ([string]::IsNullOrEmpty($script:NSR.Time)) { Stop-NSSchedule '--cadence daily needs --time' }
            $extra = "$($script:NSR.Every)$($script:NSR.Weekdays)$($script:NSR.Monthday)$($script:NSR.Date)"
            if (-not [string]::IsNullOrEmpty($extra)) { Stop-NSSchedule '--cadence daily only takes --time' }
        }
        'weekly' {
            if ([string]::IsNullOrEmpty($script:NSR.Time) -or [string]::IsNullOrEmpty($script:NSR.Weekdays)) {
                Stop-NSSchedule '--cadence weekly needs --time and --weekdays'
            }
            $extra = "$($script:NSR.Every)$($script:NSR.Monthday)$($script:NSR.Date)"
            if (-not [string]::IsNullOrEmpty($extra)) { Stop-NSSchedule '--cadence weekly only takes --time and --weekdays' }
        }
        'monthly' {
            if ([string]::IsNullOrEmpty($script:NSR.Time) -or [string]::IsNullOrEmpty($script:NSR.Monthday)) {
                Stop-NSSchedule '--cadence monthly needs --time and --monthday'
            }
            $extra = "$($script:NSR.Every)$($script:NSR.Weekdays)$($script:NSR.Date)"
            if (-not [string]::IsNullOrEmpty($extra)) { Stop-NSSchedule '--cadence monthly only takes --time and --monthday' }
        }
        'once' {
            if ([string]::IsNullOrEmpty($script:NSR.Date)) { Stop-NSSchedule '--cadence once needs --date' }
            $extra = "$($script:NSR.Every)$($script:NSR.Weekdays)$($script:NSR.Monthday)"
            if (-not [string]::IsNullOrEmpty($extra)) { Stop-NSSchedule '--cadence once only takes --date and --time' }
        }
        default { Stop-NSSchedule '--cadence must be minutes, hours, daily, weekly, monthly or once' }
    }
    switch ($script:NSR.Kind) {
        'prompt' {
            if ([string]::IsNullOrEmpty($script:NSR.Prompt)) { Stop-NSSchedule 'a prompt schedule needs --prompt' }
            if (-not [string]::IsNullOrEmpty($script:NSR.Plan)) { Stop-NSSchedule 'pass --prompt or --plan, not both' }
            if (-not (Test-NSSchedNoMarker $script:NSR.Prompt)) { Stop-NSSchedule 'prompt cannot contain a record heading' }
            if (-not (Test-NSSchedNoMarker $script:NSR.Context)) { Stop-NSSchedule 'context cannot contain a record heading' }
        }
        'plan' {
            if ([string]::IsNullOrEmpty($script:NSR.Plan)) { Stop-NSSchedule 'a plan schedule needs --plan' }
            if (-not [string]::IsNullOrEmpty($script:NSR.Prompt)) { Stop-NSSchedule 'pass --prompt or --plan, not both' }
            if (-not [string]::IsNullOrEmpty($script:NSR.Skill)) { Stop-NSSchedule '--skill is only for a prompt' }
            if (-not [string]::IsNullOrEmpty($script:NSR.Context)) { Stop-NSSchedule '--context is only for a prompt' }
        }
        default { Stop-NSSchedule 'a schedule needs --prompt or --plan' }
    }
    if ($script:NSR.Overlap -notin @('skip', 'queue')) { Stop-NSSchedule '--overlap must be skip or queue' }
    if ($script:NSR.Missed -notin @('run', 'skip')) { Stop-NSSchedule '--missed must be run or skip' }
    if ($script:NSR.Scope -ne 'person' -and -not [string]::IsNullOrEmpty($script:NSR.Projects)) {
        Stop-NSSchedule '--projects is only for a person-wide schedule'
    }
    if (-not [string]::IsNullOrEmpty($script:NSR.Skill) -and -not (Test-NSSchedSkill $script:NSR.Skill)) {
        Stop-NSSchedule '--skill needs a skill name'
    }
    if (-not [string]::IsNullOrEmpty($script:NSR.Zone) -and -not (Test-NSSchedZone $script:NSR.Zone)) {
        Stop-NSSchedule '--timezone needs a name such as America/New_York'
    }
    if (-not [string]::IsNullOrEmpty($script:NSR.Until) -and -not (Test-NSSchedDate $script:NSR.Until)) {
        Stop-NSSchedule '--until needs a real YYYY-MM-DD'
    }
    if (-not [string]::IsNullOrEmpty($script:NSR.Time) -and -not (Test-NSSchedTime $script:NSR.Time)) {
        Stop-NSSchedule '--time needs a 24-hour HH:MM'
    }
    if (-not [string]::IsNullOrEmpty($script:NSR.Date) -and -not (Test-NSSchedDate $script:NSR.Date)) {
        Stop-NSSchedule '--date needs a real YYYY-MM-DD'
    }
}

function Clear-NSSchedUnseenWhen {
    param([Parameter(Mandatory = $true)][string[]]$Keys)
    foreach ($key in $Keys) {
        if (-not (Test-NSSchedSeen $key)) { $script:NSR[$key] = '' }
    }
}

function Set-NSSchedFromFlags {
    if ((Test-NSSchedSeen 'Prompt') -and (Test-NSSchedSeen 'Plan')) {
        Stop-NSSchedule 'pass --prompt or --plan, not both'
    }
    if (Test-NSSchedSeen 'Scope') { $script:NSR.Scope = Get-NSSchedTrim (Get-NSSchedArg 'Scope') }
    if (Test-NSSchedSeen 'Name') { $script:NSR.Name = Get-NSSchedTrim (Get-NSSchedArg 'Name') }
    if (Test-NSSchedSeen 'Cadence') {
        $script:NSR.Cadence = Get-NSSchedTrim (Get-NSSchedArg 'Cadence')
        switch ($script:NSR.Cadence) {
            { $_ -in @('minutes', 'hours') } { Clear-NSSchedUnseenWhen @('Every', 'Time', 'Weekdays', 'Monthday', 'Date') }
            'daily' { Clear-NSSchedUnseenWhen @('Every', 'Weekdays', 'Monthday', 'Date') }
            'weekly' { Clear-NSSchedUnseenWhen @('Every', 'Monthday', 'Date') }
            'monthly' { Clear-NSSchedUnseenWhen @('Every', 'Weekdays', 'Date') }
            'once' { Clear-NSSchedUnseenWhen @('Every', 'Weekdays', 'Monthday') }
        }
    }
    if (Test-NSSchedSeen 'Every') {
        $got = Get-NSSchedWhole (Get-NSSchedTrim (Get-NSSchedArg 'Every')) 1 1000000
        if ($null -eq $got) { Stop-NSSchedule '--every needs a whole number, at least 1' }
        $script:NSR.Every = $got
    }
    if (Test-NSSchedSeen 'Time') { $script:NSR.Time = Get-NSSchedTrim (Get-NSSchedArg 'Time') }
    if (Test-NSSchedSeen 'Weekdays') {
        $got = Get-NSSchedWeekdays (Get-NSSchedTrim (Get-NSSchedArg 'Weekdays'))
        if ($null -eq $got) { Stop-NSSchedule '--weekdays needs days such as mon,wed,fri' }
        $script:NSR.Weekdays = $got
    }
    if (Test-NSSchedSeen 'Monthday') {
        $got = Get-NSSchedWhole (Get-NSSchedTrim (Get-NSSchedArg 'Monthday')) 1 31
        if ($null -eq $got) { Stop-NSSchedule '--monthday needs a day from 1 to 31' }
        $script:NSR.Monthday = $got
    }
    if (Test-NSSchedSeen 'Date') { $script:NSR.Date = Get-NSSchedTrim (Get-NSSchedArg 'Date') }
    if (Test-NSSchedSeen 'Timezone') { $script:NSR.Zone = Get-NSSchedTrim (Get-NSSchedArg 'Timezone') }
    if (Test-NSSchedSeen 'Prompt') {
        $script:NSR.Kind = 'prompt'
        $script:NSR.Prompt = Get-NSSchedArg 'Prompt'
        $script:NSR.Plan = ''
    }
    if (Test-NSSchedSeen 'Plan') {
        $script:NSR.Kind = 'plan'
        $script:NSR.Plan = Get-NSSchedTrim (Get-NSSchedArg 'Plan')
        $script:NSR.Prompt = ''
        $script:NSR.Context = ''
        $script:NSR.Skill = ''
    }
    if (Test-NSSchedSeen 'Skill') { $script:NSR.Skill = Get-NSSchedTrim (Get-NSSchedArg 'Skill') }
    if (Test-NSSchedSeen 'Context') { $script:NSR.Context = Get-NSSchedArg 'Context' }
    $fieldPairs = @(
        , @('Host', 'HostName', '--host')
        , @('Model', 'Model', '--model')
        , @('Effort', 'Effort', '--effort')
    )
    foreach ($pair in $fieldPairs) {
        if (Test-NSSchedSeen $pair[1]) {
            $script:NSR[$pair[0]] = Get-NSSchedTrim (Get-NSSchedArg $pair[1])
            if (-not [string]::IsNullOrEmpty($script:NSR[$pair[0]]) -and -not (Test-NSSchedPlain $script:NSR[$pair[0]] 200)) {
                Stop-NSSchedule "$($pair[2]) needs one line, at most 200 characters"
            }
        }
    }
    if (Test-NSSchedSeen 'Overlap') { $script:NSR.Overlap = Get-NSSchedTrim (Get-NSSchedArg 'Overlap') }
    if (Test-NSSchedSeen 'Missed') { $script:NSR.Missed = Get-NSSchedTrim (Get-NSSchedArg 'Missed') }
    if (Test-NSSchedSeen 'Limit') {
        $script:NSR.Limit = Get-NSSchedTrim (Get-NSSchedArg 'Limit')
        if (-not [string]::IsNullOrEmpty($script:NSR.Limit)) {
            $got = Get-NSSchedWhole $script:NSR.Limit 1 1000000
            if ($null -eq $got) { Stop-NSSchedule '--limit needs a whole number of minutes, at least 1' }
            $script:NSR.Limit = $got
        }
    }
    if (Test-NSSchedSeen 'Until') {
        $script:NSR.Until = Get-NSSchedTrim (Get-NSSchedArg 'Until')
        if (-not [string]::IsNullOrEmpty($script:NSR.Until)) { $script:NSR.Status = 'paused' }
    }
    if (Test-NSSchedSeen 'Projects') {
        $script:NSR.Projects = Get-NSSchedTrim (Get-NSSchedArg 'Projects')
        if (-not [string]::IsNullOrEmpty($script:NSR.Projects)) {
            $got = Get-NSSchedProjects $script:NSR.Projects
            if ($null -eq $got) { Stop-NSSchedule '--projects needs a comma-separated list' }
            $script:NSR.Projects = $got
        }
    }
    if (-not [string]::IsNullOrEmpty($script:NSR.Plan) -and -not (Test-NSSchedPlain $script:NSR.Plan 200)) {
        Stop-NSSchedule '--plan needs one line, at most 200 characters'
    }
    if ($script:NSR.Prompt.Length -gt 16000 -or $script:NSR.Context.Length -gt 16000) {
        Stop-NSSchedule 'prompt and context stay within 16000 characters'
    }
}

function Save-NSSchedSchedule {
    param([Parameter(Mandatory = $true)][string]$Dir, [AllowEmptyString()][string]$Old)
    $script:NSSchedSaved = Join-Path $Dir (Get-NSSchedFileName $script:NSR.Name $script:NSR.Id)
    Write-NSSchedFile $script:NSSchedSaved (Get-NSSchedScheduleText)
    if (-not [string]::IsNullOrEmpty($Old) -and ($Old -cne $script:NSSchedSaved)) {
        Remove-Item -LiteralPath $Old -Force -ErrorAction SilentlyContinue
    }
}

function Resolve-NSSchedSchedule {
    param([Parameter(Mandatory = $true)][string]$Id, [AllowEmptyString()][string]$Scope)
    if (-not (Test-NSSchedId $Id)) { Stop-NSSchedule "no schedule $Id" }
    if (-not (Find-NSSchedSchedule $Id $Scope)) { Stop-NSSchedule "no schedule $Id" }
}

function Get-NSSchedAskedId {
    $positional = Get-NSSchedTrim (Get-NSSchedArg 'RecordId')
    if (-not [string]::IsNullOrEmpty($positional)) { return $positional }
    return (Get-NSSchedTrim (Get-NSSchedArg 'Id'))
}

function Get-NSSchedAskedScope {
    if (Test-NSSchedSeen 'Scope') { return (Get-NSSchedTrim (Get-NSSchedArg 'Scope')) }
    return ''
}

function Add-NSSchedSchedule {
    if (-not [string]::IsNullOrEmpty((Get-NSSchedTrim (Get-NSSchedArg 'RecordId')))) {
        Stop-NSSchedule 'add takes no positional id; pass --id'
    }
    if (Test-NSSchedSeen 'Run') { Stop-NSSchedule 'add of a schedule does not take --run' }
    Initialize-NSSchedBlank
    Set-NSSchedFromFlags
    if ([string]::IsNullOrEmpty($script:NSR.Cadence)) { Stop-NSSchedule 'add needs --cadence' }
    if ([string]::IsNullOrEmpty($script:NSR.Name)) { Stop-NSSchedule 'add needs --name' }
    Assert-NSSchedSchedule
    Set-NSSchedDir $script:NSR.Scope
    $dir = $script:NSSchedDir
    Enter-NSSchedLock $dir
    try {
        if (Test-NSSchedSeen 'Id') {
            $id = Get-NSSchedTrim (Get-NSSchedArg 'Id')
            if (-not (Test-NSSchedId $id)) { Stop-NSSchedule '--id must be a letter and three letters or digits' }
            if (-not [string]::IsNullOrEmpty((Find-NSSchedInDir $dir $id))) { Stop-NSSchedule "schedule $id already exists" }
        }
        else {
            $id = New-NSSchedId $dir 'schedule'
            if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'could not give the schedule an id' }
        }
        $script:NSR.Id = $id
        $script:NSR.Created = Get-NSLocalNow
        Save-NSSchedSchedule $dir ''
    }
    finally {
        Exit-NSSchedLock
    }
    [Console]::Out.WriteLine("added schedule $id")
    Write-NSSchedSchedule $script:NSSchedSaved
}

function Update-NSSchedSchedule {
    $id = Get-NSSchedAskedId
    if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'change needs an id' }
    $scope = Get-NSSchedAskedScope
    Resolve-NSSchedSchedule $id $scope
    $dir = Split-Path -Parent $script:NSSchedHitFile
    Enter-NSSchedLock $dir
    try {
        Resolve-NSSchedSchedule $id $script:NSSchedHitScope
        Read-NSSchedSchedule $script:NSSchedHitFile
        $oldScope = [string]$script:NSR.Scope
        $oldFile = [string]$script:NSSchedHitFile
        Set-NSSchedFromFlags
        if ($script:NSR.Scope -cne $oldScope) {
            Stop-NSSchedule "scope stays $oldScope; remove the schedule and add it again to move it"
        }
        Assert-NSSchedSchedule
        Save-NSSchedSchedule $dir $oldFile
    }
    finally {
        Exit-NSSchedLock
    }
    [Console]::Out.WriteLine("updated schedule $($script:NSR.Id)")
    Write-NSSchedSchedule $script:NSSchedSaved
}

function Suspend-NSSchedSchedule {
    $id = Get-NSSchedAskedId
    if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'pause needs an id' }
    $scope = Get-NSSchedAskedScope
    $until = ''
    if (Test-NSSchedSeen 'Until') {
        $until = Get-NSSchedTrim (Get-NSSchedArg 'Until')
        if (-not [string]::IsNullOrEmpty($until) -and -not (Test-NSSchedDate $until)) {
            Stop-NSSchedule '--until needs a real YYYY-MM-DD'
        }
    }
    Resolve-NSSchedSchedule $id $scope
    Enter-NSSchedLock (Split-Path -Parent $script:NSSchedHitFile)
    try {
        Resolve-NSSchedSchedule $id $script:NSSchedHitScope
        Read-NSSchedSchedule $script:NSSchedHitFile
        $script:NSR.Status = 'paused'
        if (Test-NSSchedSeen 'Until') { $script:NSR.Until = $until } else { $script:NSR.Until = '' }
        Assert-NSSchedSchedule
        Save-NSSchedSchedule (Split-Path -Parent $script:NSSchedHitFile) $script:NSSchedHitFile
    }
    finally {
        Exit-NSSchedLock
    }
    [Console]::Out.WriteLine("updated schedule $($script:NSR.Id)")
    Write-NSSchedSchedule $script:NSSchedSaved
}

function Resume-NSSchedSchedule {
    $id = Get-NSSchedAskedId
    if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'resume needs an id' }
    $scope = Get-NSSchedAskedScope
    Resolve-NSSchedSchedule $id $scope
    Enter-NSSchedLock (Split-Path -Parent $script:NSSchedHitFile)
    try {
        Resolve-NSSchedSchedule $id $script:NSSchedHitScope
        Read-NSSchedSchedule $script:NSSchedHitFile
        $script:NSR.Status = 'active'
        $script:NSR.Until = ''
        Assert-NSSchedSchedule
        Save-NSSchedSchedule (Split-Path -Parent $script:NSSchedHitFile) $script:NSSchedHitFile
    }
    finally {
        Exit-NSSchedLock
    }
    [Console]::Out.WriteLine("updated schedule $($script:NSR.Id)")
    Write-NSSchedSchedule $script:NSSchedSaved
}

function Remove-NSSchedSchedule {
    $id = Get-NSSchedAskedId
    if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'remove needs an id' }
    $scope = Get-NSSchedAskedScope
    Resolve-NSSchedSchedule $id $scope
    Enter-NSSchedLock (Split-Path -Parent $script:NSSchedHitFile)
    try {
        Resolve-NSSchedSchedule $id $script:NSSchedHitScope
        if (Test-NSReparsePoint $script:NSSchedHitFile) {
            Stop-NSSchedule "refusing to remove a link: $($script:NSSchedHitFile)"
        }
        $runs = Join-Path (Join-Path (Split-Path -Parent $script:NSSchedHitFile) 'runs') $id
        if (Test-NSReparsePoint $runs) { Stop-NSSchedule "runs for $id are a link; not removing" }
        if (Test-Path -LiteralPath $runs -PathType Container) {
            try { Remove-Item -LiteralPath $runs -Recurse -Force -ErrorAction Stop }
            catch { Stop-NSSchedule "cannot remove runs for $id" }
        }
        try { Remove-Item -LiteralPath $script:NSSchedHitFile -Force -ErrorAction Stop }
        catch { Stop-NSSchedule "cannot remove schedule $id" }
    }
    finally {
        Exit-NSSchedLock
    }
    [Console]::Out.WriteLine("removed schedule $id")
}

function Get-NSSchedListDir {
    param([Parameter(Mandatory = $true)][string]$Scope, [AllowEmptyString()][string]$Dir)
    if ([string]::IsNullOrEmpty($Dir)) { return '' }
    if (-not (Test-Path -LiteralPath $Dir -PathType Container) -or (Test-NSReparsePoint $Dir)) { return '' }
    $rows = New-Object System.Collections.Generic.List[object]
    foreach ($file in (Get-ChildItem -LiteralPath $Dir -Filter '*.md' -File -Force -ErrorAction SilentlyContinue)) {
        if (Test-NSReparsePoint $file.FullName) { continue }
        $id = Get-NSRecordHeaderField $file.FullName 'id'
        $cadence = Get-NSRecordHeaderField $file.FullName 'cadence'
        if ([string]::IsNullOrEmpty($id) -or [string]::IsNullOrEmpty($cadence)) { continue }
        $status = Get-NSRecordHeaderField $file.FullName 'status'
        if ([string]::IsNullOrEmpty($status)) { $status = 'active' }
        $when = Get-NSSchedWhenText $cadence (Get-NSRecordHeaderField $file.FullName 'every') (Get-NSRecordHeaderField $file.FullName 'time') (Get-NSRecordHeaderField $file.FullName 'weekdays') (Get-NSRecordHeaderField $file.FullName 'monthday') (Get-NSRecordHeaderField $file.FullName 'date')
        if ([string]::IsNullOrEmpty($when)) { $when = $cadence }
        $rows.Add([pscustomobject]@{
                Id = $id
                Scope = $Scope
                Name = Get-NSRecordHeaderField $file.FullName 'name'
                Status = $status
                When = $when
            })
    }
    if ($rows.Count -eq 0) { return '' }
    $lines = New-Object System.Collections.Generic.List[string]
    foreach ($row in ($rows | Sort-Object Id)) {
        $lines.Add("$($row.Scope)`t$($row.Id)`t$($row.Name)`t$($row.Status)`t$($row.When)")
    }
    return ($lines -join "`n")
}

function Show-NSSchedSchedule {
    $id = Get-NSSchedAskedId
    if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'show needs an id' }
    Resolve-NSSchedSchedule $id (Get-NSSchedAskedScope)
    Write-NSSchedSchedule $script:NSSchedHitFile
}

function Initialize-NSSchedRunBlank {
    $script:NSU = @{
        Id = ''; Schedule = ''; Started = ''; Ended = ''; Outcome = ''; Minutes = ''
        Tokens = ''; Session = ''; Shift = ''; Note = ''; File = ''
    }
}

function Read-NSSchedRun {
    param([Parameter(Mandatory = $true)][string]$Path)
    Initialize-NSSchedRunBlank
    $script:NSU.File = $Path
    $script:NSU.Id = Get-NSRecordHeaderField $Path 'id'
    $script:NSU.Schedule = Get-NSRecordHeaderField $Path 'schedule'
    $script:NSU.Started = Get-NSRecordHeaderField $Path 'started'
    $script:NSU.Ended = Get-NSRecordHeaderField $Path 'ended'
    $script:NSU.Outcome = Get-NSRecordHeaderField $Path 'outcome'
    $script:NSU.Minutes = Get-NSRecordHeaderField $Path 'minutes'
    $script:NSU.Tokens = Get-NSRecordHeaderField $Path 'tokens'
    $script:NSU.Session = Get-NSRecordHeaderField $Path 'session'
    $script:NSU.Shift = Get-NSRecordHeaderField $Path 'shift'
    $note = Get-NSRecordHeaderBody $Path
    if ($note.EndsWith("`n")) { $note = $note.Substring(0, $note.Length - 1) }
    $script:NSU.Note = $note
}

function Test-NSSchedOutcome {
    param([AllowEmptyString()][string]$Text)
    return $Text -in @('done', 'stopped', 'skipped', 'missed', 'failed')
}

function Assert-NSSchedRun {
    if (-not (Test-NSSchedId $script:NSU.Schedule)) { Stop-NSSchedule 'a run needs the schedule it belongs to' }
    if (-not (Test-NSSchedUtc $script:NSU.Started)) { Stop-NSSchedule '--started needs UTC, YYYY-MM-DDTHH:MM:SSZ' }
    if (-not [string]::IsNullOrEmpty($script:NSU.Ended) -and -not (Test-NSSchedUtc $script:NSU.Ended)) {
        Stop-NSSchedule '--ended needs UTC, YYYY-MM-DDTHH:MM:SSZ'
    }
    if (-not [string]::IsNullOrEmpty($script:NSU.Outcome) -and -not (Test-NSSchedOutcome $script:NSU.Outcome)) {
        Stop-NSSchedule '--outcome must be done, stopped, skipped, missed or failed'
    }
    if (-not [string]::IsNullOrEmpty($script:NSU.Session) -and -not (Test-NSSchedPlain $script:NSU.Session 500)) {
        Stop-NSSchedule '--session needs one line, at most 500 characters'
    }
    if (-not [string]::IsNullOrEmpty($script:NSU.Shift) -and -not (Test-NSSchedPlain $script:NSU.Shift 500)) {
        Stop-NSSchedule '--shift needs one line, at most 500 characters'
    }
    if ($script:NSU.Note.Length -gt 16000) { Stop-NSSchedule 'note stays within 16000 characters' }
    if ($script:NSU.Note.EndsWith("`n## Prompt") -or $script:NSU.Note.EndsWith("`n## Context")) {
        Stop-NSSchedule 'note cannot contain a record heading'
    }
}

function Get-NSSchedRunText {
    $builder = New-Object System.Text.StringBuilder
    [void]$builder.AppendLine('---')
    [void]$builder.AppendLine("id: $($script:NSU.Id)")
    [void]$builder.AppendLine("schedule: $($script:NSU.Schedule)")
    [void]$builder.AppendLine("started: $($script:NSU.Started)")
    Add-NSSchedLine $builder 'ended' $script:NSU.Ended
    Add-NSSchedLine $builder 'outcome' $script:NSU.Outcome
    Add-NSSchedLine $builder 'minutes' $script:NSU.Minutes
    Add-NSSchedLine $builder 'tokens' $script:NSU.Tokens
    Add-NSSchedLine $builder 'session' $script:NSU.Session
    Add-NSSchedLine $builder 'shift' $script:NSU.Shift
    [void]$builder.AppendLine('---')
    if (-not [string]::IsNullOrEmpty($script:NSU.Note)) {
        [void]$builder.AppendLine([string]$script:NSU.Note)
    }
    return ($builder.ToString() -replace "`r`n", "`n" -replace "`r", "`n")
}

function Write-NSSchedRun {
    param([Parameter(Mandatory = $true)][string]$Path)
    Read-NSSchedRun $Path
    [Console]::Out.WriteLine("run $($script:NSU.Id)")
    [Console]::Out.WriteLine("file: $Path")
    [Console]::Out.WriteLine("schedule: $($script:NSU.Schedule)")
    [Console]::Out.WriteLine("started: $($script:NSU.Started)")
    Write-NSSchedField 'ended' $script:NSU.Ended
    Write-NSSchedField 'outcome' $script:NSU.Outcome
    Write-NSSchedField 'minutes' $script:NSU.Minutes
    Write-NSSchedField 'tokens' $script:NSU.Tokens
    Write-NSSchedField 'session' $script:NSU.Session
    Write-NSSchedField 'shift' $script:NSU.Shift
    Write-NSSchedField 'note' $script:NSU.Note
}

function Set-NSSchedRunFromFlags {
    if (Test-NSSchedSeen 'Schedule') { $script:NSU.Schedule = Get-NSSchedTrim (Get-NSSchedArg 'Schedule') }
    if (Test-NSSchedSeen 'Started') { $script:NSU.Started = Get-NSSchedTrim (Get-NSSchedArg 'Started') }
    if (Test-NSSchedSeen 'Ended') { $script:NSU.Ended = Get-NSSchedTrim (Get-NSSchedArg 'Ended') }
    if (Test-NSSchedSeen 'Outcome') { $script:NSU.Outcome = Get-NSSchedTrim (Get-NSSchedArg 'Outcome') }
    if (Test-NSSchedSeen 'Minutes') {
        $raw = Get-NSSchedTrim (Get-NSSchedArg 'Minutes')
        if (-not [string]::IsNullOrEmpty($raw)) {
            $got = Get-NSSchedWhole $raw 0 10000000
            if ($null -eq $got) { Stop-NSSchedule '--minutes needs a whole number, zero or more' }
            $script:NSU.Minutes = $got
        }
        else { $script:NSU.Minutes = '' }
    }
    if (Test-NSSchedSeen 'Tokens') {
        $raw = Get-NSSchedTrim (Get-NSSchedArg 'Tokens')
        if (-not [string]::IsNullOrEmpty($raw)) {
            $got = Get-NSSchedWhole $raw 0 100000000
            if ($null -eq $got) { Stop-NSSchedule '--tokens needs a whole number, zero or more' }
            $script:NSU.Tokens = $got
        }
        else { $script:NSU.Tokens = '' }
    }
    if (Test-NSSchedSeen 'Session') { $script:NSU.Session = Get-NSSchedTrim (Get-NSSchedArg 'Session') }
    if (Test-NSSchedSeen 'Shift') { $script:NSU.Shift = Get-NSSchedTrim (Get-NSSchedArg 'Shift') }
    if (Test-NSSchedSeen 'Note') { $script:NSU.Note = Get-NSSchedArg 'Note' }
}

function Find-NSSchedRunsIn {
    param(
        [Parameter(Mandatory = $true)][string]$Scope,
        [Parameter(Mandatory = $true)][string]$Base,
        [Parameter(Mandatory = $true)][string]$Id,
        [AllowEmptyString()][string]$Of
    )
    $runs = Join-Path $Base 'runs'
    if (-not (Test-Path -LiteralPath $runs -PathType Container) -or (Test-NSReparsePoint $runs)) { return }
    foreach ($child in (Get-ChildItem -LiteralPath $runs -Directory -Force -ErrorAction SilentlyContinue)) {
        if (Test-NSReparsePoint $child.FullName) { continue }
        if (-not (Test-NSSchedId $child.Name)) { continue }
        if (-not [string]::IsNullOrEmpty($Of) -and $child.Name -cne $Of) { continue }
        $file = Join-Path $child.FullName "$Id.md"
        if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { continue }
        if ((Get-NSRecordHeaderField $file 'id') -cne $Id) { continue }
        if (-not [string]::IsNullOrEmpty($script:NSSchedHitFile)) {
            Stop-NSSchedule "run $Id matches more than one schedule; pass --schedule"
        }
        $script:NSSchedHitScope = $Scope
        $script:NSSchedHitDir = $Base
        $script:NSSchedHitFile = $file
    }
}

function Find-NSSchedRun {
    param([Parameter(Mandatory = $true)][string]$Id, [AllowEmptyString()][string]$Scope, [AllowEmptyString()][string]$Of)
    $script:NSSchedHitScope = ''
    $script:NSSchedHitDir = ''
    $script:NSSchedHitFile = ''
    if (-not (Test-NSSchedId $Id)) { return $false }
    Initialize-NSSchedProjectDir
    if (([string]::IsNullOrEmpty($Scope) -or $Scope -eq 'project') -and -not [string]::IsNullOrEmpty($script:NSSchedProjectDir)) {
        Find-NSSchedRunsIn 'project' $script:NSSchedProjectDir $Id $Of
    }
    if ([string]::IsNullOrEmpty($Scope) -or $Scope -eq 'person') {
        Find-NSSchedRunsIn 'person' (Get-NSSchedPersonDir) $Id $Of
    }
    return -not [string]::IsNullOrEmpty($script:NSSchedHitFile)
}

function Resolve-NSSchedRun {
    param([Parameter(Mandatory = $true)][string]$Id, [AllowEmptyString()][string]$Scope, [AllowEmptyString()][string]$Of)
    if (-not (Find-NSSchedRun $Id $Scope $Of)) { Stop-NSSchedule "no run $Id" }
}

function Save-NSSchedRun {
    param([Parameter(Mandatory = $true)][string]$Dir)
    $runDir = Join-Path (Join-Path $Dir 'runs') $script:NSU.Schedule
    try { $null = [IO.Directory]::CreateDirectory($runDir) }
    catch { Stop-NSSchedule "cannot create $runDir" }
    if ((Test-NSReparsePoint $runDir) -or (Test-NSReparsePoint (Join-Path $Dir 'runs'))) {
        Stop-NSSchedule 'runs directory is a link'
    }
    $script:NSSchedSaved = Join-Path $runDir "$($script:NSU.Id).md"
    Write-NSSchedFile $script:NSSchedSaved (Get-NSSchedRunText)
}

function Resolve-NSSchedParent {
    param([Parameter(Mandatory = $true)][string]$Of, [AllowEmptyString()][string]$Scope)
    if (-not (Test-NSSchedId $Of)) { Stop-NSSchedule "no schedule $Of" }
    Resolve-NSSchedSchedule $Of $Scope
}

function Add-NSSchedRun {
    $of = Get-NSSchedTrim (Get-NSSchedArg 'Schedule')
    if ([string]::IsNullOrEmpty($of)) { Stop-NSSchedule 'add of a run needs --schedule' }
    if (-not [string]::IsNullOrEmpty((Get-NSSchedTrim (Get-NSSchedArg 'RecordId')))) {
        Stop-NSSchedule 'add takes no positional id; pass --id'
    }
    $scope = Get-NSSchedAskedScope
    if ($scope -eq 'all') { Stop-NSSchedule '--scope must be project or person' }
    Resolve-NSSchedParent $of $scope
    Enter-NSSchedLock (Split-Path -Parent $script:NSSchedHitFile)
    try {
        Resolve-NSSchedParent $of $script:NSSchedHitScope
        $parentDir = Split-Path -Parent $script:NSSchedHitFile
        Initialize-NSSchedRunBlank
        $script:NSU.Schedule = $of
        $script:NSU.Started = Get-NSSchedUtcNow
        Set-NSSchedRunFromFlags
        $script:NSU.Schedule = $of
        if ([string]::IsNullOrEmpty($script:NSU.Started)) { $script:NSU.Started = Get-NSSchedUtcNow }
        Assert-NSSchedRun
        if (Test-NSSchedSeen 'Id') {
            $id = Get-NSSchedTrim (Get-NSSchedArg 'Id')
            if (-not (Test-NSSchedId $id)) { Stop-NSSchedule '--id must be a letter and three letters or digits' }
            if (Test-NSSchedRunTaken $parentDir $id) { Stop-NSSchedule "run $id already exists" }
        }
        else {
            $id = New-NSSchedId $parentDir 'run'
            if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'could not give the run an id' }
        }
        $script:NSU.Id = $id
        Save-NSSchedRun $parentDir
    }
    finally {
        Exit-NSSchedLock
    }
    [Console]::Out.WriteLine("added run $id")
    Write-NSSchedRun $script:NSSchedSaved
}

function Update-NSSchedRun {
    $id = Get-NSSchedAskedId
    if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'change needs an id' }
    $scope = Get-NSSchedAskedScope
    $of = ''
    if (Test-NSSchedSeen 'Schedule') { $of = Get-NSSchedTrim (Get-NSSchedArg 'Schedule') }
    Resolve-NSSchedRun $id $scope $of
    Enter-NSSchedLock $script:NSSchedHitDir
    try {
        Resolve-NSSchedRun $id $script:NSSchedHitScope $of
        Read-NSSchedRun $script:NSSchedHitFile
        $old = [string]$script:NSU.Schedule
        Set-NSSchedRunFromFlags
        if ($script:NSU.Schedule -cne $old) { Stop-NSSchedule "a run stays on schedule $old" }
        Assert-NSSchedRun
        Save-NSSchedRun $script:NSSchedHitDir
    }
    finally {
        Exit-NSSchedLock
    }
    [Console]::Out.WriteLine("updated run $($script:NSU.Id)")
    Write-NSSchedRun $script:NSSchedSaved
}

function Show-NSSchedRuns {
    param([AllowEmptyString()][string]$Scope)
    $of = Get-NSSchedTrim (Get-NSSchedArg 'Schedule')
    if ([string]::IsNullOrEmpty($of)) { Stop-NSSchedule 'list of runs needs --schedule' }
    if ($Scope -eq 'all' -or [string]::IsNullOrEmpty($Scope)) { $Scope = '' }
    elseif ($Scope -notin @('project', 'person')) { Stop-NSSchedule '--scope must be project, person or all' }
    Resolve-NSSchedParent $of $Scope
    $id = Get-NSRecordHeaderField $script:NSSchedHitFile 'id'
    $lines = Get-NSSchedRunLines (Split-Path -Parent $script:NSSchedHitFile) $id
    if (-not [string]::IsNullOrEmpty($lines)) { [Console]::Out.WriteLine($lines) }
    else { [Console]::Out.WriteLine('none') }
}

function Show-NSSchedRunRecord {
    $id = Get-NSSchedAskedId
    if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'show needs an id' }
    $of = ''
    if (Test-NSSchedSeen 'Schedule') { $of = Get-NSSchedTrim (Get-NSSchedArg 'Schedule') }
    Resolve-NSSchedRun $id (Get-NSSchedAskedScope) $of
    Write-NSSchedRun $script:NSSchedHitFile
}

function Remove-NSSchedRun {
    $id = Get-NSSchedAskedId
    if ([string]::IsNullOrEmpty($id)) { Stop-NSSchedule 'remove needs an id' }
    $of = ''
    if (Test-NSSchedSeen 'Schedule') { $of = Get-NSSchedTrim (Get-NSSchedArg 'Schedule') }
    $scope = Get-NSSchedAskedScope
    Resolve-NSSchedRun $id $scope $of
    Enter-NSSchedLock $script:NSSchedHitDir
    try {
        Resolve-NSSchedRun $id $script:NSSchedHitScope $of
        if (Test-NSReparsePoint $script:NSSchedHitFile) {
            Stop-NSSchedule "refusing to remove a link: $($script:NSSchedHitFile)"
        }
        try { Remove-Item -LiteralPath $script:NSSchedHitFile -Force -ErrorAction Stop }
        catch { Stop-NSSchedule "cannot remove run $id" }
    }
    finally {
        Exit-NSSchedLock
    }
    [Console]::Out.WriteLine("removed run $id")
}

function Show-NSSchedList {
    if (Test-NSSchedSeen 'Run') { Stop-NSSchedule 'list does not take --run; pass --schedule to list runs' }
    if (-not [string]::IsNullOrEmpty((Get-NSSchedTrim (Get-NSSchedArg 'RecordId')))) {
        Stop-NSSchedule 'list takes no positional id; pass --schedule to list runs'
    }
    $scope = 'all'
    if (Test-NSSchedSeen 'Scope') { $scope = Get-NSSchedTrim (Get-NSSchedArg 'Scope') }
    if (Test-NSSchedSeen 'Schedule') {
        Show-NSSchedRuns $scope
        return
    }
    if ($scope -notin @('all', 'project', 'person')) { Stop-NSSchedule '--scope must be project, person or all' }
    $lines = New-Object System.Collections.Generic.List[string]
    if ($scope -eq 'all' -or $scope -eq 'project') {
        Initialize-NSSchedProjectDir
        if (-not [string]::IsNullOrEmpty($script:NSSchedProjectDir)) {
            $part = Get-NSSchedListDir 'project' $script:NSSchedProjectDir
            if (-not [string]::IsNullOrEmpty($part)) { $lines.Add($part) }
        }
    }
    if ($scope -eq 'all' -or $scope -eq 'person') {
        $part = Get-NSSchedListDir 'person' (Get-NSSchedPersonDir)
        if (-not [string]::IsNullOrEmpty($part)) { $lines.Add($part) }
    }
    if ($lines.Count -gt 0) { [Console]::Out.WriteLine(($lines -join "`n")) }
    else { [Console]::Out.WriteLine('none') }
}

function Test-NSSchedRunFields {
    foreach ($key in @('Outcome', 'Started', 'Ended', 'Minutes', 'Tokens', 'Session', 'Shift', 'Note')) {
        if (Test-NSSchedSeen $key) { return $true }
    }
    return $false
}

function Invoke-NSScheduleRecords {
    param(
        [Parameter(Mandatory = $true)]$Bound,
        [Parameter(Mandatory = $true)]$Arg
    )
    $script:NSSchedBound = $Bound
    $script:NSSchedArg = $Arg
    $script:NSSchedReady = $false
    $script:NSSchedProjectReady = $false
    $script:NSSchedProjectDir = ''
    $script:NSSchedWs = ''
    $script:NSSchedDir = ''
    $script:NSSchedLockDir = ''
    $script:NSSchedSaved = ''
    $script:NSSchedHitScope = ''
    $script:NSSchedHitFile = ''
    $script:NSSchedHitDir = ''

    foreach ($flag in @(
            @{ Key = 'At'; Name = '--at' },
            @{ Key = 'Agent'; Name = '--agent' },
            @{ Key = 'List'; Name = '--list' },
            @{ Key = 'Remove'; Name = '--remove' },
            @{ Key = 'Preflight'; Name = '--preflight' },
            @{ Key = 'AsJson'; Name = '--asjson' }
        )) {
        if (Test-NSSchedSeen $flag.Key) {
            Stop-NSSchedule "a record command cannot be combined with $($flag.Name)"
        }
    }
    $rest = @()
    if ($Arg.ContainsKey('Rest') -and $null -ne $Arg.Rest) { $rest = @($Arg.Rest) }
    foreach ($extra in $rest) {
        if (-not [string]::IsNullOrEmpty([string]$extra)) { Stop-NSSchedule "unknown argument: $extra" }
    }
    if ((Test-NSSchedSeen 'Id') -and -not [string]::IsNullOrEmpty((Get-NSSchedArg 'RecordId')) -and ((Get-NSSchedArg 'RecordId') -cne (Get-NSSchedArg 'Id'))) {
        Stop-NSSchedule 'pass the id once'
    }

    switch (Get-NSSchedArg 'Command') {
        'add' {
            if ((Test-NSSchedSeen 'Schedule') -or (Test-NSSchedRunFields)) { Add-NSSchedRun }
            else { Add-NSSchedSchedule }
        }
        'list' { Show-NSSchedList }
        'show' {
            if (Test-NSSchedSeen 'Run') { Show-NSSchedRunRecord }
            else { Show-NSSchedSchedule }
        }
        'change' {
            if (Test-NSSchedSeen 'Run') { Update-NSSchedRun }
            else {
                if (Test-NSSchedRunFields) { Stop-NSSchedule 'pass --run to change a run record' }
                Update-NSSchedSchedule
            }
        }
        'pause' {
            if (Test-NSSchedSeen 'Run') { Stop-NSSchedule 'pause does not take --run' }
            Suspend-NSSchedSchedule
        }
        'resume' {
            if (Test-NSSchedSeen 'Run') { Stop-NSSchedule 'resume does not take --run' }
            Resume-NSSchedSchedule
        }
        'remove' {
            if (Test-NSSchedSeen 'Run') { Remove-NSSchedRun }
            else { Remove-NSSchedSchedule }
        }
        default { Stop-NSSchedule "unknown argument: $(Get-NSSchedArg 'Command')" }
    }
    exit 0
}
