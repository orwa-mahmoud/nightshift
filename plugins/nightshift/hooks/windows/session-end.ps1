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

if ($env:NIGHTSHIFT_REVIVAL -eq '1') {
    exit 0
}

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
$hostData = Get-NSHostDescriptor $pluginRoot $HostName
$hostScript = Join-Path $pluginRoot "hosts/$HostName.ps1"
if (Test-Path -LiteralPath $hostScript -PathType Leaf) { . $hostScript }
if (-not (Test-NSCopyServesHost $pluginRoot $HostName)) { exit 0 }

if (Test-NSHookIdle $hostData) { exit 0 }

# Same stdin shape as hardhat/pulse: piped JSON binds to -HookJson under the Windows
# test host; nested -File launches still read Console stdin when HookJson is empty.
$raw = Get-NSStdinText -Piped $HookJson
if ([string]::IsNullOrWhiteSpace($raw)) {
    $raw = Get-NSStdinText -Piped (($input | ForEach-Object { $_ }) -join "`n")
}
try {
    $payload = $raw | ConvertFrom-Json -ErrorAction Stop
}
catch {
    exit 0
}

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
Select-NSSessionRun $ns (Get-NSPayloadSessionId $payload)
$punch = Get-NSLayoutPath $ns 'punch-list'
$counts = Get-NSBoxCounts $punch
if (-not (Test-Path -LiteralPath (Get-NSLayoutPath $ns 'armed') -PathType Leaf) `
    -or -not (Test-Path -LiteralPath $punch -PathType Leaf) `
    -or ((Test-Path -LiteralPath (Get-NSLayoutPath $ns 'ended') -PathType Leaf) `
        -and -not (Test-NSReparsePoint (Get-NSLayoutPath $ns 'ended'))) `
    -or $counts.Open -eq 0) {
    exit 0
}

$sessionId = Get-NSPayloadPath $payload $hostData['IN_SESSION']

# Only the shift's own session ending is the owner's hand on the door. A host with its own handover
# decides whose session that is; otherwise it is the recorded conversation's, and only while its
# process holds the lease. Mirrors hooks/session-end.sh.
if (Get-Command Test-NSHostSessionEndOwner -ErrorAction SilentlyContinue) {
    if (-not (Test-NSHostSessionEndOwner -NightshiftDir $ns -SessionId $sessionId)) { exit 0 }
}
else {
    $session = Read-NSSession $ns
    if ($null -ne $session -and -not [string]::IsNullOrEmpty($session.SessionId) -and $session.SessionId -ne $sessionId) {
        exit 0
    }
    $leasePath = Get-NSLayoutPath $ns 'lease'
    if (Test-NSPathEntry $leasePath) {
        $hostProcess = Get-NSHostProcess $HostName
        $processId = if ($null -eq $hostProcess) { '' } else { [string]$hostProcess.Id }
        $processStart = if ($null -eq $hostProcess) { '' } else { [string]$hostProcess.Start }
        $allow = Test-NSLeaseAllows $ns $sessionId $HostName $processId $processStart `
            ([string]$env:NIGHTSHIFT_LEASE_NONCE) ([string]$env:NIGHTSHIFT_LEASE_GENERATION)
        if ($allow -ne 'Allow') {
            exit 0
        }
    }
}

$reason = if ($null -eq $payload.PSObject.Properties['reason']) {
    [string]$hostData['END_REASON_DEFAULT']
} else {
    [string]$payload.reason
}
$reason = ($reason -replace '[\x00-\x1f]', '').Trim()
$ownerReasons = [string]$hostData['OWNER_END_REASONS']
if ($ownerReasons -ne '*' -and $reason -notin (Get-NSHostList $hostData 'OWNER_END_REASONS')) {
    exit 0
}

$line = '{0} {3} clean session end ({1}){2}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $reason, [Environment]::NewLine, [char]0x00B7
$sessionEnd = Get-NSLayoutPath $ns 'session-end'
if (Test-NSReparsePoint $sessionEnd) {
    Remove-Item -LiteralPath $sessionEnd -Force -ErrorAction SilentlyContinue
}
[IO.File]::WriteAllText($sessionEnd, $line, (New-Object Text.UTF8Encoding($false)))
# The session is over while the shift is not: whatever passes until something works again is a gap
# nobody spent. Recorded so the duration line can list it, never subtracted silently.
$null = Write-NSUsagePause $ns 'the session ended and the shift was revived'
exit 0
