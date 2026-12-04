param(
    [string]$Project = '',
    [string]$Name = '',
    [string]$FromRun = ''
)

# plan-new.ps1  -  start a named plan: a punch list that waits its turn. Mirrors plan-new.sh.
#   plan-new.ps1 -Project DIR -Name NAME
#   plan-new.ps1 -Project DIR -FromRun RUN
# Writes <plans>\<key>.md, where <key> is the name lowercased with every other character a hyphen.
# With -Name, the file holds the shipped punch-list contract and its empty gates block, with the
# workspace's paths written in as Setup writes them, under the title `# Punch List - NAME` and an
# empty `## Items` section. The live punch list is not read. With -FromRun, the file holds that
# run's contract, gates and open items, named from the punch list's title (or the run's name when
# the title has none). Ticked and stopped items are left out of the plan. Once the plan file is
# written, those open items come out of the run's list, so the run files whole; ticked and stopped
# items stay. An armed run is refused, and nothing is written. Pass one of -Name or -FromRun. A
# plan that already has the key is kept exactly as it is, and the run's list is left as it is.
# Prints `wrote <path>` or `kept <path>`, relative to the workspace.
# Exit: 0 done - 1 usage/resolve - 2 refused

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

if ([string]::IsNullOrWhiteSpace($Project)) {
    [Console]::Error.WriteLine('plan-new: --project is required')
    exit 1
}
$Name = $Name.Replace("`r", '').Replace("`n", '')
$FromRun = $FromRun.Replace("`r", '').Replace("`n", '')
$fromRunSet = -not [string]::IsNullOrWhiteSpace($FromRun)
$nameSet = -not [string]::IsNullOrWhiteSpace($Name)
if ($fromRunSet -and $nameSet) {
    [Console]::Error.WriteLine('plan-new: pass --name or --from-run, not both')
    exit 1
}
if (-not $fromRunSet -and -not $nameSet) {
    [Console]::Error.WriteLine('plan-new: --name is required')
    exit 1
}

$pluginRoot = Resolve-Path (Join-Path $PSScriptRoot '../..')
Import-Module (Join-Path $pluginRoot 'lib/Nightshift.psm1') -Force -DisableNameChecking

try { $workspace = Resolve-NSWorkspaceRoot $Project }
catch {
    [Console]::Error.WriteLine("plan-new: no workspace at $Project")
    exit 1
}
$ns = Join-Path $workspace '.nightshift'
if (-not (Test-Path -LiteralPath $ns -PathType Container) -or (Test-NSReparsePoint $ns)) {
    [Console]::Error.WriteLine("plan-new: no .nightshift/ at $workspace " + [char]0x2014 + ' run Setup first')
    exit 1
}
if (-not (Test-NSLayoutKey $ns 'plans')) {
    [Console]::Error.WriteLine('plan-new: this workspace keeps plans in its drafting table; ns migrate-state moves it to the layout with plan files')
    exit 2
}
$dir = Get-NSLayoutPath $ns 'plans'

$bodyText = ''
$list = ''
$text = ''
if ($fromRunSet) {
    if (-not (Test-NSLayoutPerRun $ns 'punch-list')) {
        [Console]::Error.WriteLine('plan-new: --from-run needs a workspace that keeps named runs')
        exit 2
    }
    $choice = Select-NSRunChoice $ns $FromRun
    if ($choice.Code -ne 0) {
        [Console]::Error.WriteLine('plan-new: ' + $choice.Error)
        exit 2
    }
    if (Test-NSLayoutLive $ns) {
        [Console]::Error.WriteLine('plan-new: ' + $env:NIGHTSHIFT_RUN + ' is armed')
        exit 2
    }
    # The named run's own list, not a helper's parent. Once the plan file is written, its open
    # items come out of this list. A plan that is kept leaves the list as it is.
    $pattern = Get-NSLayoutRelativePathAt (Get-NSLayoutVersion $ns) 'punch-list'
    if ([string]::IsNullOrEmpty($pattern) -or -not $pattern.StartsWith('runs/*/')) {
        [Console]::Error.WriteLine('plan-new: ' + $env:NIGHTSHIFT_RUN + ' has no punch list')
        exit 2
    }
    $runRel = Get-NSLayoutRunDir $ns $env:NIGHTSHIFT_RUN
    if ($runRel.Length -eq 0) { $runRel = 'runs/' + $env:NIGHTSHIFT_RUN }
    $listRel = $runRel + '/' + $pattern.Substring(7)
    $list = Join-NSPath $ns ($listRel.Replace('/', [IO.Path]::DirectorySeparatorChar))
    $text = ''
    if (-not (Test-NSReparsePoint $list) -and (Test-Path -LiteralPath $list -PathType Leaf)) {
        $text = [IO.File]::ReadAllText($list)
    }
    if ([string]::IsNullOrEmpty($text)) {
        [Console]::Error.WriteLine('plan-new: ' + $env:NIGHTSHIFT_RUN + ' has no punch list')
        exit 2
    }
    $bodyText = Get-NSArchivePunchItems 'open' $text
    $Name = Get-NSShiftName $list
    if ([string]::IsNullOrWhiteSpace($Name)) { $Name = $env:NIGHTSHIFT_RUN }
    $Name = $Name.Replace("`r", '').Replace("`n", '')
}
else {
    $template = Join-Path (Get-NSTemplatesDir) 'punch-list.md'
    if (-not (Test-Path -LiteralPath $template -PathType Leaf)) {
        [Console]::Error.WriteLine('plan-new: no shipped punch-list template at ' + $template)
        exit 1
    }
    # The shipped contract and gates: everything after the template's title line and before
    # `## Items`.
    $body = New-Object Text.StringBuilder
    $null = $body.Append('# Punch List ' + [char]0x2014 + ' ' + $Name + "`n")
    # On a layout with run folders the plan's run does not exist yet: `$RUN` stays for Start to fill
    # when it places the plan in its run. Earlier layouts keep the shift at the top of the site.
    if (Test-NSLayoutPerRun $ns 'punch-list') { $rendered = Get-NSOwnerTemplateText -Source $template -Workspace $workspace }
    else { $rendered = Get-NSOwnerTemplateText -Source $template -Workspace $workspace -RunDir $ns }
    $lines = $rendered -split "`n"
    for ($i = 1; $i -lt $lines.Count; $i++) {
        $line = $lines[$i].TrimEnd([char]"`r")
        if ($line -cmatch '^## Items[ \t]*$') { break }
        $null = $body.Append($line + "`n")
    }
    $null = $body.Append("## Items`n`n")
    $bodyText = $body.ToString()
}

$key = Get-NSReceiptSlug $Name
if ($key.Length -eq 0) {
    [Console]::Error.WriteLine("plan-new: $Name has no letters or digits to name a file by")
    exit 1
}
$rel = (Get-NSLayoutName $ns 'plans') + '/' + $key + '.md'
$file = Join-Path $dir ($key + '.md')

if ((Test-Path -LiteralPath $dir) -and ((Test-NSReparsePoint $dir) -or -not (Test-Path -LiteralPath $dir -PathType Container))) {
    [Console]::Error.WriteLine('plan-new: ' + (Get-NSLayoutName $ns 'plans') + ' is not a folder')
    exit 2
}
if (Test-Path -LiteralPath $file) {
    if ((Test-NSReparsePoint $file) -or -not (Test-Path -LiteralPath $file -PathType Leaf)) {
        [Console]::Error.WriteLine("plan-new: $rel is not a plain file")
        exit 2
    }
    Write-Output "kept $rel"
    exit 0
}

$tmp = ''
try {
    $null = New-Item -ItemType Directory -Force -Path $dir
    $tmp = Join-Path $dir ('.' + $key + '.md.tmp.' + $PID)
    [IO.File]::WriteAllText($tmp, $bodyText, (New-Object Text.UTF8Encoding($false)))
    Move-Item -LiteralPath $tmp -Destination $file -Force
}
catch {
    if ($tmp -and (Test-Path -LiteralPath $tmp)) { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
    [Console]::Error.WriteLine("plan-new: could not write $rel")
    exit 1
}
# The plan exists. Take its open items out of the run's list. If that fails, remove the plan
# just written so a retry is not a kept plan that leaves the items in both places.
if ($list -ne '') {
    $restTmp = $list + '.tmp.' + $PID
    try {
        $restText = Get-NSArchivePunchItems 'rest' $text
        [IO.File]::WriteAllText($restTmp, $restText, (New-Object Text.UTF8Encoding($false)))
        Move-Item -LiteralPath $restTmp -Destination $list -Force
    }
    catch {
        if (Test-Path -LiteralPath $restTmp) { Remove-Item -LiteralPath $restTmp -Force -ErrorAction SilentlyContinue }
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue }
        [Console]::Error.WriteLine('plan-new: could not update ' + (Get-NSLayoutName $ns 'punch-list'))
        exit 1
    }
}
Write-Output "wrote $rel"
exit 0
