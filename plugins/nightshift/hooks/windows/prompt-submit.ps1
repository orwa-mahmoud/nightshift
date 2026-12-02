param(
    [Parameter(Mandatory = $true)]
    [string]$HostName,
    [ValidateSet('expansion', 'submit')]
    [string]$Event = 'submit',
    [Parameter(ValueFromPipeline = $true)]
    [AllowEmptyString()]
    [string]$HookJson = ''
)

# prompt-submit.ps1 - the owner's own command closes the plan room, and every other owner message in
# the conversation the room binds carries the planning reminder. Mirrors hooks/prompt-submit.sh
# (-Event submit: the typed text in prompt) and hooks/prompt-expansion.sh (-Event expansion, a typed
# command's name in command_name, where the host fires that event). A command or skill the model
# invokes never reaches either event. The prompt always goes through: this hook never blocks one.

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking
$hostData = Get-NSHostDescriptor $pluginRoot $HostName
if (-not (Test-NSCopyServesHost $pluginRoot $HostName)) { exit 0 }

if (Test-NSHookIdle $hostData) { exit 0 }

# Same stdin shape as the other hooks: piped JSON binds to -HookJson under the Windows test host;
# nested -File launches still read Console stdin when HookJson is empty.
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

# A host that fires the expansion event closes the room there, from the command it ran; on any other
# host every call is the submitted prompt.
$firesExpansion = 'UserPromptExpansion' -in (Get-NSHostList $hostData 'CONTEXT_EVENTS')
$expansion = $firesExpansion -and $Event -eq 'expansion'
$typed = if ($expansion) { '/' + (Get-NSPayloadPath $payload '.command_name') } else { Get-NSPayloadPath $payload '.prompt' }
$word = Get-NSPlanRoomExitWord $typed
if ($expansion -and $word.Length -eq 0) { exit 0 }
if ($firesExpansion -and -not $expansion -and $word.Length -gt 0) { exit 0 }

try {
    $workspace = Resolve-NSWorkspaceRoot (Get-NSHostProjectDir $hostData $payload)
}
catch {
    exit 0
}
$ns = Join-Path $workspace '.nightshift'
if ($word.Length -gt 0) {
    if (-not (Exit-NSPlanRoom $ns "typed the $word command")) { exit 0 }
    $context = Get-NSPlanRoomLeftContext $word
}
else {
    if (-not (Test-NSPlanRoomBinds $ns (Get-NSPayloadPath $payload $hostData['IN_SESSION']))) { exit 0 }
    $context = Get-NSPlanRoomReminder $ns
}

$eventName = if ($expansion) { 'UserPromptExpansion' } else { 'UserPromptSubmit' }
$reply = Write-NSHostContext $hostData $eventName $context
if ($null -ne $reply) { [Console]::Out.WriteLine($reply) }
exit 0
