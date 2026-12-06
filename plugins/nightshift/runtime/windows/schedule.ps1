[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Project = [Environment]::CurrentDirectory,
    [string]$At = '',
    [string]$Agent = '',
    [string]$Prompt = '/nightshift:start',
    [switch]$List,
    [switch]$Remove,
    [switch]$Preflight,
    [switch]$AsJson,
    [Parameter(Position = 0)][string]$Command = '',
    [Parameter(Position = 1)][string]$RecordId = '',
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest = @(),
    [string]$Scope = '',
    [string]$Name = '',
    [string]$Cadence = '',
    [string]$Every = '',
    [string]$Time = '',
    [string]$Weekdays = '',
    [string]$Monthday = '',
    [string]$Date = '',
    [string]$Timezone = '',
    [string]$Skill = '',
    [string]$Plan = '',
    [string]$Context = '',
    # --host. $Host is the automatic variable, so the dispatcher matches this by prefix.
    [string]$HostName = '',
    [string]$Model = '',
    [string]$Effort = '',
    [string]$Overlap = '',
    [string]$Missed = '',
    [string]$Limit = '',
    [string]$Until = '',
    [string]$Projects = '',
    [string]$Schedule = '',
    [string]$Id = '',
    [string]$Outcome = '',
    [string]$Started = '',
    [string]$Ended = '',
    [string]$Minutes = '',
    [string]$Tokens = '',
    [string]$Session = '',
    [string]$Shift = '',
    [string]$Note = '',
    [switch]$Run
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

$nsScheduleVerbs = @('add', 'list', 'show', 'change', 'pause', 'resume', 'remove')
if ($nsScheduleVerbs -contains $Command) {
    . (Join-Path $pluginRoot 'lib/schedule-records.ps1')
    Invoke-NSScheduleRecords -Bound $PSBoundParameters -Arg @{
        Project = $Project
        Command = $Command
        RecordId = $RecordId
        Rest = @($Rest)
        Scope = $Scope
        Name = $Name
        Cadence = $Cadence
        Every = $Every
        Time = $Time
        Weekdays = $Weekdays
        Monthday = $Monthday
        Date = $Date
        Timezone = $Timezone
        Prompt = $Prompt
        Skill = $Skill
        Plan = $Plan
        Context = $Context
        HostName = $HostName
        Model = $Model
        Effort = $Effort
        Overlap = $Overlap
        Missed = $Missed
        Limit = $Limit
        Until = $Until
        Projects = $Projects
        Schedule = $Schedule
        Id = $Id
        Outcome = $Outcome
        Started = $Started
        Ended = $Ended
        Minutes = $Minutes
        Tokens = $Tokens
        Session = $Session
        Shift = $Shift
        Note = $Note
        Run = [bool]$Run
    }
}
if (-not [string]::IsNullOrEmpty($Command)) {
    [Console]::Error.WriteLine("schedule: unknown argument: $Command")
    exit 1
}
foreach ($nsScheduleKey in @(
        'Scope', 'Name', 'Cadence', 'Every', 'Time', 'Weekdays', 'Monthday', 'Date', 'Timezone',
        'Skill', 'Plan', 'Context', 'HostName', 'Model', 'Effort', 'Overlap', 'Missed', 'Limit',
        'Until', 'Projects', 'Schedule', 'Id', 'Outcome', 'Started', 'Ended', 'Minutes', 'Tokens',
        'Session', 'Shift', 'Note', 'Run', 'RecordId'
    )) {
    if ($PSBoundParameters.ContainsKey($nsScheduleKey)) {
        [Console]::Error.WriteLine('schedule: missing a record command')
        exit 1
    }
}
if (@($Rest).Count -gt 0) {
    [Console]::Error.WriteLine("schedule: unknown argument: $($Rest[0])")
    exit 1
}

# The default entry runs the default host's headless command, from its descriptor.
if ([string]::IsNullOrEmpty($Agent)) { $Agent = [string](Get-NSHostDescriptor "$pluginRoot" 'claude')['SCHEDULE_AGENT'] }

# 0 ok  -  1 unusable receipts path  -  2 malformed work-mode  -  3 unset artifact proposal
function Test-NSScheduleArtifactReceipts {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    try {
        $mode = Get-NSWorkMode $Workspace
    }
    catch {
        return 2
    }
    $modeRecord = Get-NSLayoutPath (Join-Path $Workspace '.nightshift') 'work-mode'
    if (-not (Test-Path -LiteralPath $modeRecord -PathType Leaf)) {
        try {
            if ((Get-NSProposedWorkMode $Workspace) -eq 'artifact') {
                return 3
            }
        }
        catch {
        }
    }
    if ($mode -eq 'artifact') {
        $recv = Get-NSReceiptsDir $Workspace
        if ((Test-NSPathEntry $recv) -and -not (Test-NSUsableReceiptsDir $Workspace)) {
            return 1
        }
    }
    return 0
}

function Escape-NSSingleQuoted {
    param([Parameter(Mandatory = $true)][string]$Value)
    return $Value.Replace("'", "''")
}

function Escape-NSXml {
    param([AllowEmptyString()][string]$Value)
    return [Security.SecurityElement]::Escape($Value)
}

function Get-NSProjectHash {
    param([Parameter(Mandatory = $true)][string]$Value)
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes($Value.ToUpperInvariant())
        $hash = $sha.ComputeHash($bytes)
    }
    finally {
        $sha.Dispose()
    }
    return (($hash[0..5] | ForEach-Object { $_.ToString('x2') }) -join '')
}

function Get-NSTask {
    param([Parameter(Mandatory = $true)][string]$Name)
    try {
        return Get-ScheduledTask -TaskName $Name -ErrorAction Stop
    }
    catch {
        return $null
    }
}

$hostPath = Resolve-NSCanonicalPath $Project
$workspace = Resolve-NSWorkspaceRoot $hostPath
$ns = Join-Path $workspace '.nightshift'
if (-not (Test-Path -LiteralPath $ns -PathType Container)) {
    throw "schedule: no .nightshift at $workspace - run Setup first (/nightshift:setup on Claude Code; ask Nightshift to set up on Codex)"
}
$stateKind = Get-NSStateKind $workspace
if ($stateKind -in @('malformed', 'future')) {
    throw ('schedule: ' + (Get-NSStateRefuseMessage $stateKind))
}

$baseName = (Split-Path -Leaf $workspace) -replace '[^A-Za-z0-9]+', '-'
$baseName = $baseName.Trim('-')
if ([string]::IsNullOrEmpty($baseName)) {
    $baseName = 'project'
}
$id = "$baseName-$(Get-NSProjectHash $workspace)"
$taskName = "Nightshift-$id"
$taskPath = '\'
$log = Get-NSLayoutPath $ns 'scheduled-log'

if ($List) {
    $task = Get-NSTask $taskName
    if ($null -eq $task) {
        "Nothing registered for $workspace"
    }
    else {
        "Registered for ${workspace}:"
        "  task: $taskPath$taskName"
        "  state: $($task.State)"
    }
    exit 0
}

if ($Remove) {
    if ($null -eq (Get-NSTask $taskName)) {
        "Nothing registered for $workspace"
        exit 0
    }
    "To unregister:"
    ''
    "  Unregister-ScheduledTask -TaskPath '$taskPath' -TaskName '$taskName' -Confirm:`$false"
    exit 0
}

$timeText = if ($Preflight -and [string]::IsNullOrEmpty($At)) { '04:05' } else { $At }
if ($timeText -notmatch '^(?<hour>[01][0-9]|2[0-3]):(?<minute>[0-5][0-9])$') {
    throw "schedule: -At needs a 24-hour HH:mm value, got '$timeText'"
}
$hour = [int]$Matches.hour
$minute = [int]$Matches.minute
$start = (Get-Date).Date.AddHours($hour).AddMinutes($minute)
if ($start -le (Get-Date)) {
    $start = $start.AddDays(1)
}

# In a workspace that keeps runs, the task starts the run selected now, named in its own command,
# so a run added later does not change which one it starts.
$runSelection = ''
if (Test-NSLayoutPerRun $ns 'punch-list') {
    $scheduledRun = Get-NSLayoutRun $ns
    if ($scheduledRun.Length -gt 0) {
        $runSelection = "`$env:NIGHTSHIFT_RUN = '" + (Escape-NSSingleQuoted $scheduledRun) + "'; "
    }
    elseif (-not $Preflight -and (Get-NSLayoutRuns $ns).Count -gt 0) {
        throw ('schedule: several runs and none named - set NIGHTSHIFT_RUN to one of: ' + ((Get-NSLayoutRuns $ns) -join ' '))
    }
}
$quotedWorkspace = Escape-NSSingleQuoted $workspace
$quotedPrompt = Escape-NSSingleQuoted $Prompt
$quotedLog = Escape-NSSingleQuoted $log
$runScript = "& { Set-Location -LiteralPath '$quotedWorkspace'; $runSelection$Agent '$quotedPrompt' *>> '$quotedLog' }"
$encodedCommand = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($runScript))
# The task runs as the account that registers it. Off Windows the identity API does not exist, and
# the environment's domain and user name stand in so the preflight and the printed task still render.
if (Test-NSWindows) {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent().Name
}
else {
    $identity = [Environment]::UserDomainName + '\' + [Environment]::UserName
}

$xml = @"
<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.4" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Start the Nightshift punch list for $(Escape-NSXml $workspace)</Description>
    <URI>$(Escape-NSXml "$taskPath$taskName")</URI>
  </RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>$($start.ToString('yyyy-MM-ddTHH:mm:ss'))</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>$(Escape-NSXml $identity)</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>powershell.exe</Command>
      <Arguments>-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand $encodedCommand</Arguments>
      <WorkingDirectory>$(Escape-NSXml $workspace)</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"@

try {
    $null = [xml]$xml
}
catch {
    throw 'schedule: generated Task Scheduler XML is invalid'
}

$xmlBase64 = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($xml))
$registerCommand = "`$xml = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('$xmlBase64')); Register-ScheduledTask -TaskPath '$taskPath' -TaskName '$taskName' -Xml `$xml"

if ($Preflight) {
    $failures = New-Object Collections.Generic.List[string]
    "Nightshift schedule preflight"
    "Host:      $hostPath"
    "Workspace: $workspace"
    try {
        $target = Resolve-NSWorkTarget $workspace
        "Work:      $target"
    }
    catch {
        'Work:      unresolved (workspace itself will be the working directory)'
        $failures.Add('work target could not be resolved')
        'FAIL work target could not be resolved - a scheduled start will refuse to arm'
    }
    $recvRc = Test-NSScheduleArtifactReceipts $workspace
    if ($recvRc -eq 1) {
        $failures.Add('artifact receipts path is not a usable directory')
        'FAIL artifact receipts path is not a usable directory - a scheduled start will refuse to arm'
    }
    elseif ($recvRc -eq 2) {
        $failures.Add('work-mode is malformed')
        'FAIL work-mode is malformed'
    }
    elseif ($recvRc -eq 3) {
        $failures.Add('work mode is unset; Setup would propose artifact')
        'FAIL work mode is unset; Setup would propose artifact - a scheduled start will refuse to arm'
    }
    $rules = Get-NSRulesObject $workspace
    if ($null -eq $rules) {
        $failures.Add('rules.json is unreadable or is not a JSON object')
        'FAIL rules.json is unreadable or is not a JSON object'
    }
    else {
        $watch = Get-NSRule $workspace 'watchMinutes'
        if ($watch -notmatch '^[0-9]+$') {
            $failures.Add('watchMinutes is missing or invalid')
            'FAIL watchMinutes is missing or invalid'
        }
        else {
            "OK   rules.json (watchMinutes $watch)"
            if ([int]$watch -gt 0) {
                $retrySpacing = Get-NSRule $workspace 'watchRetrySeconds' ([string]$env:NIGHTSHIFT_WATCH_RETRY)
                $revivalPrompt = Expand-NSInjectedPaths $workspace (Get-NSRule $workspace 'revivalPrompt' ([string]$env:NIGHTSHIFT_REVIVAL_PROMPT))
                $freshPrompt = Expand-NSInjectedPaths $workspace (Get-NSRule $workspace 'freshRevivalPrompt' ([string]$env:NIGHTSHIFT_FRESH_PROMPT))
                if ([string]::IsNullOrEmpty($retrySpacing)) {
                    $failures.Add('watchRetrySeconds is empty')
                    'FAIL watchRetrySeconds is empty - watchman will refuse to arm'
                }
                if ([string]::IsNullOrEmpty($revivalPrompt)) {
                    $failures.Add('revivalPrompt is empty')
                    'FAIL revivalPrompt is empty - watchman will refuse to arm'
                }
                if ([string]::IsNullOrEmpty($freshPrompt)) {
                    $failures.Add('freshRevivalPrompt is empty')
                    'FAIL freshRevivalPrompt is empty - watchman will refuse to arm'
                }
            }
        }
    }
    $counts = Get-NSBoxCounts (Get-NSLayoutPath $ns 'punch-list')
    if ($counts.Open -eq 0) {
        $failures.Add('punch list has no open items')
        'FAIL punch list has no open items - a scheduled start promotes nothing'
        $orders = Get-NSOpenBoxesInFile (Get-NSLayoutPath $ns 'work-orders')
        if ($orders -gt 0) {
            "NOTE $orders parked Hunt work order(s) - start will not promote them"
        }
        $drafts = Get-NSOpenDrafts (Get-NSLayoutPath $ns 'drafting-table')
        if ($drafts -gt 0) {
            "NOTE $drafts drafting-table item(s) - start will not promote them"
        }
    }
    else {
        "OK   punch list has $($counts.Open) open item(s)"
    }
    'OK   Task Scheduler XML parses'
    "OK   task path $taskPath$taskName"
    "OK   run log $log"
    $agentExecutable = ($Agent.Trim() -split '\s+')[0].Trim("'`"")
    if ($null -eq (Get-Command $agentExecutable -ErrorAction SilentlyContinue)) {
        "WARN selected agent $agentExecutable is not on PATH - the scheduled run cannot start on this machine"
    }
    else {
        "OK   selected agent executable $agentExecutable"
    }
    # Every host with a headless scheduled entry, in name order, with its own check.
    foreach ($scheduled in (Get-NSHostNames)) {
        $descriptor = Get-NSHostDescriptor "$pluginRoot" $scheduled
        $entry = [string]$descriptor['SCHEDULE_AGENT']
        if ($entry.Length -eq 0) { continue }
        $title = [string]$descriptor['TITLE']
        $binary = ($entry -split '\s+')[0]
        ''
        $title
        $command = Get-Command $binary -ErrorAction SilentlyContinue
        if ($null -eq $command) {
            "WARN $binary is not on PATH - a $(($title -split ' ')[0]) scheduled run cannot start"
        }
        else {
            "OK   binary $($command.Source)"
        }
        Invoke-NSHostBehaviour $scheduled 'Get-NSHostScheduleCheck' @($workspace, $hostPath, $Agent)
    }
    if ($null -ne (Get-NSTask $taskName)) {
        'WARN an entry is already registered for this project - generation will refuse a second one'
    }
    ''
    'Task uses the current interactive user token, starts a missed run when that user is next logged in, and never wakes a sleeping or powered-off machine.'
    'Preflight writes and registers nothing.'
    if ($failures.Count -gt 0) {
        exit 1
    }
    exit 0
}

if ($null -ne (Get-NSTask $taskName)) {
    'Already registered for this project - nothing to install.'
    ''
    "  task: $taskPath$taskName"
    ''
    'Two entries would put two agents on one punch list. Remove the existing task first to replace it.'
    exit 3
}

$recvRc = Test-NSScheduleArtifactReceipts $workspace
if ($recvRc -eq 1) {
    throw 'schedule: artifact receipts path is not a usable directory - a scheduled start will refuse to arm'
}
if ($recvRc -eq 2) {
    throw 'schedule: work-mode is malformed'
}
if ($recvRc -eq 3) {
    throw 'schedule: work mode is unset; Setup would propose artifact - a scheduled start will refuse to arm'
}
try {
    $null = Resolve-NSWorkTarget $workspace
}
catch {
    throw 'schedule: work target could not be resolved - a scheduled start will refuse to arm'
}

if ($AsJson) {
    [pscustomobject]@{
        project = $workspace
        taskPath = $taskPath
        taskName = $taskName
        start = $start.ToString('o')
        runScript = $runScript
        xml = $xml
        registerCommand = $registerCommand
        log = $log
    } | ConvertTo-Json -Depth 5
    exit 0
}

$counts = Get-NSBoxCounts (Get-NSLayoutPath $ns 'punch-list')
if ($counts.Open -eq 0) {
    'Note: the punch list has no open items. A scheduled start works the list it finds and'
    "promotes nothing, so queue the work before $timeText or the run will find nothing to do."
    $orders = Get-NSOpenBoxesInFile (Get-NSLayoutPath $ns 'work-orders')
    if ($orders -gt 0) {
        "Parked Hunt work orders: $orders (start will not promote them)."
    }
    $drafts = Get-NSOpenDrafts (Get-NSLayoutPath $ns 'drafting-table')
    if ($drafts -gt 0) {
        "Drafting-table items: $drafts (start will not promote them)."
    }
    ''
}

"Scheduled start for $workspace at $timeText"
''
"Task: $taskPath$taskName"
''
'Run this PowerShell command to register it:'
''
"  $registerCommand"
''
'Generated Task Scheduler XML:'
''
$xml
''
'The task runs only in the current user session. StartWhenAvailable catches a missed time after login, but Nightshift does not wake or power on the machine.'
"Check it: & '$PSCommandPath' -Project '$quotedWorkspace' -List"
"Output of each run lands in $log"
