# projects.ps1 — the person's Nightshift projects, one absolute path per line.
# Mirrors lib/projects.sh. The file is %APPDATA%\nightshift\projects.md. On macOS and Linux an
# existing folder is stored as `cd -P && pwd` prints it, so both runtimes record that folder once.

function Format-NSProjectsPath {
    param([AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path) -or $Path -eq '/' -or $Path -match '^[A-Za-z]:\\$') {
        return $Path
    }
    return $Path.TrimEnd([char[]]@('\', '/'))
}

function Get-NSProjectsFile {
    $base = $env:APPDATA
    if ([string]::IsNullOrEmpty($base)) {
        $base = [Environment]::GetFolderPath('ApplicationData')
    }
    if ([string]::IsNullOrEmpty($base)) { return '' }
    $base = Format-NSProjectsPath $base
    return (Join-Path (Join-Path $base 'nightshift') 'projects.md')
}

function Test-NSProjectsAbsolute {
    param([AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path)) { return $false }
    if ($Path.StartsWith('/')) { return $true }
    return $Path -match '^[A-Za-z]:[/\\]'
}

function Test-NSProjectsCaseFold {
    if (Test-NSWindows) { return $true }
    $uname = ''
    try { $uname = [string](& uname -s 2>$null) } catch { $uname = '' }
    return ($uname.Trim() -eq 'Darwin')
}

function Test-NSProjectsHasPrefix {
    param([AllowEmptyString()][string]$Path, [AllowEmptyString()][string]$Root)
    if ([string]::IsNullOrEmpty($Path) -or [string]::IsNullOrEmpty($Root)) { return $false }
    $root = Format-NSProjectsPath ($Root.Replace('\', '/'))
    $path = $Path.Replace('\', '/')
    if ($path.Equals($root, [StringComparison]::OrdinalIgnoreCase)) { return $true }
    return $path.StartsWith($root + '/', [StringComparison]::OrdinalIgnoreCase)
}

function Test-NSProjectsUnderTemp {
    param([AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path)) { return $false }
    $canon = $Path
    if (Test-Path -LiteralPath $Path -PathType Container) {
        try { $canon = (Resolve-Path -LiteralPath $Path).ProviderPath } catch { $canon = $Path }
    }
    $canon = Format-NSProjectsPath $canon
    $plain = Format-NSProjectsPath $Path
    $roots = New-Object Collections.Generic.List[string]
    if (-not [string]::IsNullOrEmpty($env:TMPDIR)) { $roots.Add($env:TMPDIR) }
    try { $roots.Add([IO.Path]::GetTempPath()) } catch { }
    foreach ($root in @('/tmp', '/private/tmp', '/var/folders', '/private/var/folders')) {
        $roots.Add($root)
    }
    foreach ($root in $roots) {
        if (Test-NSProjectsHasPrefix $canon $root) { return $true }
        if (Test-NSProjectsHasPrefix $plain $root) { return $true }
    }
    return $false
}

function Test-NSProjectsAuto {
    param(
        [Parameter(Mandatory = $true)][string]$Workspace,
        [Parameter(Mandatory = $true)][string]$File
    )
    if (Test-NSProjectsUnderTemp $Workspace) {
        $parent = Split-Path -Parent $File
        if (-not (Test-NSProjectsUnderTemp $parent)) { return $false }
    }
    return $true
}

function Resolve-NSProjectsPath {
    param([Parameter(Mandatory = $true)][AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path) -or $Path.IndexOfAny([char[]]@("`n", "`r", "`t")) -ge 0) {
        return ''
    }
    $full = $Path
    if (-not [IO.Path]::IsPathRooted($full)) {
        $full = Join-Path (Get-Location).ProviderPath $full
    }
    $exists = $false
    try { $exists = Test-Path -LiteralPath $full -PathType Container } catch { $exists = $false }
    if ($exists -and -not (Test-NSWindows)) {
        $bash = Get-Command bash -CommandType Application -ErrorAction SilentlyContinue
        if ($null -ne $bash) {
            $out = & $bash.Source -c 'cd -P -- "$1" && pwd' bash $full 2>$null
            if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace([string]$out)) {
                return (Format-NSProjectsPath ([string]$out).Trim())
            }
        }
    }
    if ($exists) {
        return (Format-NSProjectsPath ((Resolve-Path -LiteralPath $full).ProviderPath))
    }
    try { return (Format-NSProjectsPath ([IO.Path]::GetFullPath($full))) } catch { return '' }
}

function Get-NSProjectsKey {
    param([AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path)) { return '' }
    $p = Format-NSProjectsPath ($Path.Replace('\', '/'))
    if (Test-NSProjectsCaseFold) { return $p.ToLowerInvariant() }
    return $p
}

function Get-NSProjectsMatch {
    param([AllowEmptyString()][string]$Path)
    if ([string]::IsNullOrEmpty($Path)) { return '' }
    $p = $Path
    $exists = $false
    try { $exists = Test-Path -LiteralPath $Path -PathType Container } catch { $exists = $false }
    if ($exists) {
        $resolved = Resolve-NSProjectsPath $Path
        if (-not [string]::IsNullOrEmpty($resolved)) { $p = $resolved }
    }
    return (Get-NSProjectsKey $p)
}

function ConvertFrom-NSProjectsLine {
    param([AllowEmptyString()][string]$Line)
    if ($null -eq $Line) { return '' }
    $text = $Line.Trim().TrimEnd("`r")
    if ($text.Length -eq 0 -or $text.StartsWith('#')) { return '' }
    if ($text.IndexOfAny([char[]]@("`n", "`r", "`t")) -ge 0) { return '' }
    if (-not (Test-NSProjectsAbsolute $text)) { return '' }
    return (Format-NSProjectsPath $text)
}

function Lock-NSProjects {
    param([Parameter(Mandatory = $true)][string]$LockDir)
    $parent = Split-Path -Parent $LockDir
    if (-not [string]::IsNullOrEmpty($parent) -and -not (Test-Path -LiteralPath $parent)) {
        [void](New-Item -ItemType Directory -Path $parent -Force)
    }
    $n = 0
    while ($n -lt 10) {
        $n++
        try {
            [void](New-Item -ItemType Directory -Path $LockDir -Force)
            $pidPath = Join-Path $LockDir 'pid'
            $stream = [IO.File]::Open($pidPath, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
            try {
                $bytes = [Text.Encoding]::ASCII.GetBytes([string]$PID)
                $stream.Write($bytes, 0, $bytes.Length)
            }
            finally { $stream.Dispose() }
            return $true
        }
        catch {
            $holder = ''
            try { $holder = ([IO.File]::ReadAllText((Join-Path $LockDir 'pid'))).Trim() } catch { $holder = '' }
            $dead = $true
            if ($holder -match '^\d+$') {
                try {
                    $null = Get-Process -Id ([int]$holder) -ErrorAction Stop
                    $dead = $false
                }
                catch { $dead = $true }
            }
            if ($dead) {
                Remove-Item -LiteralPath $LockDir -Recurse -Force -ErrorAction SilentlyContinue
                continue
            }
            Start-Sleep -Milliseconds 200
        }
    }
    return $false
}

function Unlock-NSProjects {
    param([Parameter(Mandatory = $true)][string]$LockDir)
    Remove-Item -LiteralPath $LockDir -Recurse -Force -ErrorAction SilentlyContinue
}

function Write-NSProjectsLines {
    param(
        [Parameter(Mandatory = $true)][string]$File,
        [Parameter(Mandatory = $true)][AllowEmptyCollection()][string[]]$Lines
    )
    if (Test-NSReparsePoint $File) { throw "projects: $File is a symlink" }
    if ($Lines.Count -eq 0) {
        if (Test-Path -LiteralPath $File) { Remove-Item -LiteralPath $File -Force }
        return
    }
    $text = ($Lines -join "`n") + "`n"
    $tmp = $File + '.' + $PID
    [IO.File]::WriteAllText($tmp, $text, (New-Object Text.UTF8Encoding($false)))
    Move-Item -LiteralPath $tmp -Destination $File -Force
}

function Read-NSProjectsRaw {
    param([Parameter(Mandatory = $true)][string]$File)
    $lines = New-Object Collections.Generic.List[string]
    if (-not (Test-Path -LiteralPath $File -PathType Leaf)) { return $lines }
    foreach ($line in [IO.File]::ReadAllLines($File)) {
        $lines.Add(([string]$line).TrimEnd("`r"))
    }
    return ,$lines
}

# Update-NSProjects add|remove <path> — rewrite the list. Line is `added|already|removed` and the path.
function Update-NSProjects {
    param(
        [Parameter(Mandatory = $true)][ValidateSet('add', 'remove')][string]$Operation,
        [Parameter(Mandatory = $true)][string]$Path
    )
    $canon = Resolve-NSProjectsPath $Path
    $isDir = $false
    if (-not [string]::IsNullOrEmpty($canon)) {
        try { $isDir = Test-Path -LiteralPath $canon -PathType Container } catch { $isDir = $false }
    }
    if ($Operation -eq 'add' -and -not $isDir) {
        return [pscustomobject]@{ Ok = $false; Code = 2; Line = ''; Error = "projects: not a folder: $Path" }
    }
    if ([string]::IsNullOrEmpty($canon)) {
        return [pscustomobject]@{ Ok = $false; Code = 2; Line = ''; Error = "projects: not a folder: $Path" }
    }
    $file = Get-NSProjectsFile
    if ([string]::IsNullOrEmpty($file)) {
        return [pscustomobject]@{ Ok = $false; Code = 2; Line = ''; Error = 'projects: no per-user folder for the project list' }
    }
    if (Test-NSReparsePoint $file) {
        return [pscustomobject]@{ Ok = $false; Code = 2; Line = ''; Error = "projects: $file is a symlink" }
    }
    if ((Test-Path -LiteralPath $file) -and -not (Test-Path -LiteralPath $file -PathType Leaf)) {
        return [pscustomobject]@{ Ok = $false; Code = 2; Line = ''; Error = "projects: $file is not a file" }
    }
    $dir = Split-Path -Parent $file
    try { [void](New-Item -ItemType Directory -Path $dir -Force) }
    catch {
        return [pscustomobject]@{ Ok = $false; Code = 2; Line = ''; Error = "projects: cannot create $dir" }
    }
    $lock = Join-Path $dir '.projects.md.lock.d'
    $held = Lock-NSProjects $lock
    try {
        $keep = New-Object Collections.Generic.List[string]
        $seen = New-Object 'System.Collections.Generic.HashSet[string]'
        $found = $false
        $resultPath = $canon
        $targetKey = Get-NSProjectsMatch $canon
        if (Test-Path -LiteralPath $file -PathType Leaf) {
            foreach ($line in (Read-NSProjectsRaw $file)) {
                $entry = ConvertFrom-NSProjectsLine $line
                if (-not [string]::IsNullOrEmpty($entry)) {
                    $key = Get-NSProjectsMatch $entry
                    $isTarget = ($key -eq $targetKey)
                    if ($isTarget) { $found = $true }
                    if ($isTarget -and $Operation -eq 'remove') { continue }
                    if (-not $seen.Add($key)) { continue }
                    if ($isTarget) { $resultPath = $entry }
                }
                $keep.Add($line)
            }
        }
        if ($Operation -eq 'add' -and -not $found) {
            $keep.Add($canon)
            $resultPath = $canon
        }
        if ($Operation -eq 'remove' -and -not $found) {
            return [pscustomobject]@{ Ok = $false; Code = 2; Line = ''; Error = "projects: not listed: $Path" }
        }
        try { Write-NSProjectsLines -File $file -Lines $keep.ToArray() }
        catch {
            return [pscustomobject]@{ Ok = $false; Code = 2; Line = ''; Error = "projects: cannot write $file" }
        }
        $word = 'removed'
        if ($Operation -eq 'add') { $word = $(if ($found) { 'already' } else { 'added' }) }
        return [pscustomobject]@{ Ok = $true; Code = 0; Line = ($word + "`t" + $resultPath); Error = '' }
    }
    finally {
        if ($held) { Unlock-NSProjects $lock }
    }
}

function Add-NSProjectsRemembered {
    param([Parameter(Mandatory = $true)][string]$Workspace)
    if (-not (Test-Path -LiteralPath $Workspace -PathType Container)) { return }
    $file = Get-NSProjectsFile
    if ([string]::IsNullOrEmpty($file)) { return }
    if (-not (Test-NSProjectsAuto -Workspace $Workspace -File $file)) { return }
    $result = Update-NSProjects -Operation add -Path $Workspace
    if (-not $result.Ok) {
        [Console]::Error.WriteLine('projects: could not record ' + $Workspace)
    }
}

function Get-NSProjectsListing {
    $out = New-Object Collections.Generic.List[string]
    $file = Get-NSProjectsFile
    if ([string]::IsNullOrEmpty($file)) { return ,$out }
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Test-NSReparsePoint $file)) { return ,$out }
    $seen = New-Object 'System.Collections.Generic.HashSet[string]'
    foreach ($line in (Read-NSProjectsRaw $file)) {
        $entry = ConvertFrom-NSProjectsLine $line
        if ([string]::IsNullOrEmpty($entry)) { continue }
        $key = Get-NSProjectsMatch $entry
        if (-not $seen.Add($key)) { continue }
        $present = $false
        try { $present = Test-Path -LiteralPath $entry -PathType Container } catch { $present = $false }
        if ($present) { $out.Add($entry) } else { $out.Add($entry + "`t" + 'missing') }
    }
    return ,$out
}

# Projects the person already works in. Mirrors ns_projects_found: the folders Claude Code, Codex
# and Cursor recorded are read, never the disk, and a folder that is, or sits below, a Nightshift
# workspace short of the home folder names that workspace. A folder inside .nightshift/ is
# Nightshift's own worker, never where the person works, so it names no project.

function ConvertFrom-NSProjectsJsonString {
    param([AllowEmptyString()][string]$Text)
    return $Text.Replace('\/', '/').Replace('\"', '"').Replace('\\', '\')
}

function Get-NSProjectsHome {
    $homePath = [string]$HOME
    if ([string]::IsNullOrEmpty($homePath)) { $homePath = [Environment]::GetFolderPath('UserProfile') }
    return (Format-NSProjectsPath $homePath)
}

function Get-NSProjectsClaudeFolders {
    $out = New-Object Collections.Generic.List[string]
    $base = $env:CLAUDE_CONFIG_DIR
    if ([string]::IsNullOrEmpty($base)) { $base = Join-Path (Get-NSProjectsHome) '.claude' }
    $root = Join-Path $base 'projects'
    if (-not (Test-Path -LiteralPath $root -PathType Container)) { return ,$out }
    foreach ($dir in @(Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue)) {
        $files = @(Get-ChildItem -LiteralPath $dir.FullName -Filter '*.jsonl' -File -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 3)
        foreach ($file in $files) {
            $hit = Select-String -LiteralPath $file.FullName -Pattern '"cwd":"([^"]*)"' -List -ErrorAction SilentlyContinue
            if ($null -eq $hit) { continue }
            $out.Add((ConvertFrom-NSProjectsJsonString $hit.Matches[0].Groups[1].Value))
            break
        }
    }
    return ,$out
}

function Get-NSProjectsCodexFolders {
    $out = New-Object Collections.Generic.List[string]
    $root = $env:CODEX_HOME
    if ([string]::IsNullOrEmpty($root)) { $root = Join-Path (Get-NSProjectsHome) '.codex' }
    foreach ($name in @('sessions', 'archived_sessions')) {
        $dir = Join-Path $root $name
        if (-not (Test-Path -LiteralPath $dir -PathType Container)) { continue }
        foreach ($file in @(Get-ChildItem -LiteralPath $dir -Recurse -File -Filter 'rollout-*.jsonl' -ErrorAction SilentlyContinue)) {
            $first = ''
            $reader = $null
            try {
                $reader = New-Object IO.StreamReader($file.FullName)
                $first = [string]$reader.ReadLine()
            }
            catch { continue }
            finally { if ($null -ne $reader) { $reader.Dispose() } }
            foreach ($m in [regex]::Matches($first, '"cwd":"([^"]*)"')) {
                $out.Add((ConvertFrom-NSProjectsJsonString $m.Groups[1].Value))
            }
        }
    }
    return ,$out
}

function Get-NSProjectsCursorStorage {
    if (Test-NSWindows) {
        if ([string]::IsNullOrEmpty($env:APPDATA)) { return '' }
        return (Join-Path (Format-NSProjectsPath $env:APPDATA) 'Cursor/User/workspaceStorage')
    }
    $uname = ''
    try { $uname = [string](& uname -s 2>$null) } catch { $uname = '' }
    if ($uname.Trim() -eq 'Darwin') {
        return (Join-Path (Get-NSProjectsHome) 'Library/Application Support/Cursor/User/workspaceStorage')
    }
    $config = $env:XDG_CONFIG_HOME
    if ([string]::IsNullOrEmpty($config)) { $config = Join-Path (Get-NSProjectsHome) '.config' }
    return (Join-Path $config 'Cursor/User/workspaceStorage')
}

function Get-NSProjectsCursorFolders {
    $out = New-Object Collections.Generic.List[string]
    $root = Get-NSProjectsCursorStorage
    if ([string]::IsNullOrEmpty($root) -or -not (Test-Path -LiteralPath $root -PathType Container)) { return ,$out }
    foreach ($dir in @(Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue)) {
        $file = Join-Path $dir.FullName 'workspace.json'
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { continue }
        $hit = Select-String -LiteralPath $file -Pattern '"folder"\s*:\s*"file://([^"]*)"' -List -ErrorAction SilentlyContinue
        if ($null -eq $hit) { continue }
        $path = [Uri]::UnescapeDataString($hit.Matches[0].Groups[1].Value)
        if ($path -match '^/[A-Za-z]:/') { $path = $path.Substring(1) }
        $out.Add($path)
    }
    return ,$out
}

function Get-NSProjectsWorkspaceOf {
    param([AllowEmptyString()][string]$Folder)
    if ([string]::IsNullOrEmpty($Folder)) { return '' }
    $d = $Folder.Replace('\', '/')
    if ($d.IndexOf('/.nightshift/', [StringComparison]::Ordinal) -ge 0 -or $d.EndsWith('/.nightshift', [StringComparison]::Ordinal)) { return '' }
    $d = Format-NSProjectsPath $d
    $homePath = (Get-NSProjectsHome).Replace('\', '/')
    while (-not [string]::IsNullOrEmpty($d) -and $d -cne $homePath) {
        $link = $d + '/.nightshift-link'
        if ((Test-Path -LiteralPath $link -PathType Leaf) -and -not (Test-NSReparsePoint $link)) {
            try { return (Resolve-NSWorkspaceRoot $d) } catch { return '' }
        }
        $folder = $d + '/.nightshift'
        if ((Test-Path -LiteralPath $folder -PathType Container) -and -not (Test-NSReparsePoint $folder)) { return $d }
        $cut = $d.LastIndexOf('/')
        if ($cut -le 0) { return '' }
        $parent = $d.Substring(0, $cut)
        if ($parent -match '^[A-Za-z]:$') { return '' }
        $d = $parent
    }
    return ''
}

# Get-NSProjectsFound - the Nightshift projects the agents worked in that the list does not hold yet.
function Get-NSProjectsFound {
    $out = New-Object Collections.Generic.List[string]
    $file = Get-NSProjectsFile
    if ([string]::IsNullOrEmpty($file)) { throw 'projects: no per-user folder for the project list' }
    $seen = New-Object 'System.Collections.Generic.HashSet[string]'
    foreach ($entry in (Get-NSProjectsListing)) {
        $null = $seen.Add((Get-NSProjectsMatch (([string]$entry) -replace "`tmissing$", '')))
    }
    $folders = New-Object 'System.Collections.Generic.SortedSet[string]' ([StringComparer]::Ordinal)
    foreach ($source in @((Get-NSProjectsClaudeFolders), (Get-NSProjectsCodexFolders), (Get-NSProjectsCursorFolders))) {
        foreach ($folder in $source) { if (-not [string]::IsNullOrEmpty($folder)) { $null = $folders.Add($folder) } }
    }
    foreach ($folder in $folders) {
        $workspace = Get-NSProjectsWorkspaceOf $folder
        if ([string]::IsNullOrEmpty($workspace)) { continue }
        $canon = Resolve-NSProjectsPath $workspace
        if ([string]::IsNullOrEmpty($canon) -or -not (Test-Path -LiteralPath $canon -PathType Container)) { continue }
        if (-not (Test-NSProjectsAuto -Workspace $canon -File $file)) { continue }
        if (-not $seen.Add((Get-NSProjectsMatch $canon))) { continue }
        $out.Add($canon)
    }
    return ,$out
}
