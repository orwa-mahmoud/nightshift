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

if (Test-NSHookIdle $hostData) { exit 0 }

# The notice can carry any text (an item title, the owner's message), so it goes out as UTF-8.
[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)

# A detached pulse was handed its payload in a file, because its stdin is already closed.
$raw = ''
if ($env:NS_PULSE_DETACHED -eq '1' -and -not [string]::IsNullOrEmpty($env:NS_PULSE_PAYLOAD)) {
    $heldPayload = $env:NS_PULSE_PAYLOAD
    if (Test-Path -LiteralPath $heldPayload -PathType Leaf) {
        try { $raw = [IO.File]::ReadAllText($heldPayload) } catch { $raw = '' }
        Remove-Item -LiteralPath $heldPayload -Force -ErrorAction SilentlyContinue
    }
    Remove-Item Env:NS_PULSE_PAYLOAD -ErrorAction SilentlyContinue
}
if ([string]::IsNullOrWhiteSpace($raw)) {
    $raw = Get-NSStdinText -Piped (($input | ForEach-Object { $_ }) -join "`n")
    if ([string]::IsNullOrWhiteSpace($raw) -and -not [string]::IsNullOrWhiteSpace($HookJson)) {
        $raw = $HookJson
    }
}
try {
    $payload = $raw | ConvertFrom-Json -ErrorAction Stop
}
catch {
    exit 0
}

function Get-PropertyValue {
    param(
        [AllowNull()][object]$Object,
        [Parameter(Mandatory = $true)][string]$Name,
        [AllowEmptyString()][string]$Default = ''
    )
    if ($null -eq $Object) { return $Default }
    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property -or $null -eq $property.Value) { return $Default }
    return [string]$property.Value
}

# A host that ignores this event's output cannot wait for the pulse. The rest runs with its
# streams closed, and this process returns.
if ($env:NS_PULSE_DETACHED -ne '1' -and -not [string]::IsNullOrEmpty($PSCommandPath)) {
    $silentEvent = Get-PropertyValue $payload 'hook_event_name'
    $silentEvents = @(Get-NSHostList $hostData 'SILENT_EVENTS')
    if ($silentEvent.Length -gt 0 -and ($silentEvents -ccontains $silentEvent)) {
        $held = ''
        try {
            $held = [IO.Path]::GetTempFileName()
            [IO.File]::WriteAllText($held, $raw, (New-Object Text.UTF8Encoding($false)))
            $command = '& ' + (Quote-NSPowerShellLiteral $PSCommandPath) + ' -HostName ' + (Quote-NSPowerShellLiteral $HostName) + ' *> $null'
            $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($command))
            $env:NS_PULSE_DETACHED = '1'
            $env:NS_PULSE_PAYLOAD = $held
            # The child holds none of the host's pipes, so they close when this process exits.
            $start = New-Object Diagnostics.ProcessStartInfo
            $start.FileName = (Get-Process -Id $PID).Path
            $start.Arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand ' + $encoded
            if (Test-NSWindows) {
                # A shell launch inherits no handle on Windows.
                $start.UseShellExecute = $true
                $start.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
                $null = [Diagnostics.Process]::Start($start)
            }
            else {
                $start.UseShellExecute = $false
                $start.CreateNoWindow = $true
                $start.RedirectStandardInput = $true
                $start.RedirectStandardOutput = $true
                $start.RedirectStandardError = $true
                $child = [Diagnostics.Process]::Start($start)
                $child.StandardInput.Close()
            }
            exit 0
        }
        catch {
            if ($held.Length -gt 0) { Remove-Item -LiteralPath $held -Force -ErrorAction SilentlyContinue }
            Remove-Item Env:NS_PULSE_DETACHED -ErrorAction SilentlyContinue
            Remove-Item Env:NS_PULSE_PAYLOAD -ErrorAction SilentlyContinue
        }
    }
}

$sessionId = Get-NSPayloadPath $payload $hostData['IN_SESSION']
$hostRoot = Get-NSHostProjectDir $hostData $payload

try {
    $workspace = Resolve-NSWorkspaceRoot $hostRoot
}
catch {
    exit 0
}
if ((Get-NSStateKind $workspace) -in @('malformed', 'future')) {
    exit 0
}

$ns = Join-Path $workspace '.nightshift'
# The run this session works on, before any file of one run is resolved.
Select-NSSessionRun $ns ([string]$sessionId)
$punch = Get-NSLayoutPath $ns 'punch-list'
$counts = Get-NSBoxCounts $punch
if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'armed') -PathType Leaf) `
    -or -not (Test-Path -LiteralPath $punch -PathType Leaf) `
    -or ((Test-Path -LiteralPath (Get-NSLayoutPath $ns 'ended') -PathType Leaf) `
        -and -not (Test-NSReparsePoint (Get-NSLayoutPath $ns 'ended')))) {
    exit 0
}

if ([string]::IsNullOrEmpty($sessionId)) {
    exit 0
}

$session = Read-NSSession $ns
# A stop-work order reaches a worker holding the shift's lease even after the stop dropped the
# session record, since a headless worker meets no stop attempt until its list is done.
$stopNotice = Get-NSPulseStopNotice $ns
$leaseHolder = Test-NSLeaseNonce $ns $HostName ([string]$env:NIGHTSHIFT_LEASE_NONCE) ([string]$env:NIGHTSHIFT_LEASE_GENERATION)
$workerPath = Get-NSLayoutPath $ns 'worker'
$worker = ''
if ((Test-Path -LiteralPath $workerPath -PathType Leaf) -and -not (Test-NSReparsePoint $workerPath)) {
    try {
        $worker = (([IO.File]::ReadAllLines($workerPath) | Select-Object -First 1) + '').Trim()
    }
    catch {
        $worker = ''
    }
}
if (-not [string]::IsNullOrEmpty($worker) -and $sessionId -ne $worker -and (Test-NSCursorWorkerRan $ns)) {
    if ($leaseHolder) { Write-NSHostContext $hostData 'PostToolUse' $stopNotice }
    exit 0
}
if (([string]::IsNullOrEmpty($worker) -or $sessionId -ne $worker) `
    -and ($null -eq $session -or [string]::IsNullOrEmpty($session.SessionId) -or $session.SessionId -ne $sessionId)) {
    if ($leaseHolder) { Write-NSHostContext $hostData 'PostToolUse' $stopNotice }
    exit 0
}

# A host plugin loaded inside another host's conversation would only stamp a stale reading onto
# records the other host's own copy keeps. Mirrors hooks/pulse.sh.
if ((Get-Command Test-NSHostStandsDown -ErrorAction SilentlyContinue) -and
    (Test-NSHostStandsDown -NightshiftDir $ns -Transcript ([string](Get-NSPayloadPath $payload $hostData['IN_TRANSCRIPT'])))) {
    exit 0
}

if ($counts.Open -gt 0) {
    $pulse = Get-NSLayoutPath $ns 'pulse'
    if (Test-NSReparsePoint $pulse) {
        Remove-Item -LiteralPath $pulse -Force -ErrorAction SilentlyContinue
    }
    $line = '{0} {1}{2}' -f (Get-NSUnixTime), $sessionId, [Environment]::NewLine
    [IO.File]::WriteAllText($pulse, $line, (New-Object Text.UTF8Encoding($false)))
}

# The reading rides on the pulse: no daemon, no timer, no second session. It comes from wherever the
# host keeps the figures: the transcript the payload names, or the payload itself. Never fatal - a
# host that reports nothing leaves no snapshot, and the report says `unavailable` rather than zero.
$source = $(if ($hostData['USAGE_SOURCE'] -eq 'payload') { $raw } else { Get-NSPayloadPath $payload $hostData['IN_TRANSCRIPT'] })
try {
    $null = Invoke-NSPulseUsage $ns $HostName $sessionId $source
    $null = Invoke-NSPulseMarks $ns $workspace $source
}
catch {
    [Console]::Error.WriteLine('nightshift: usage accounting skipped - ' + $_.Exception.Message)
}
if (Get-Command Invoke-NSHostAfterPulse -ErrorAction SilentlyContinue) {
    Invoke-NSHostAfterPulse -NightshiftDir $ns -PayloadJson $raw
}
try {
    Write-NSHostContext $hostData 'PostToolUse' ((@($stopNotice, (Get-NSPulseNotices $ns $workspace)) | Where-Object { $_.Length -gt 0 }) -join "`n")
}
catch {
    [Console]::Error.WriteLine('nightshift: receipts notice skipped - ' + $_.Exception.Message)
}
exit 0
