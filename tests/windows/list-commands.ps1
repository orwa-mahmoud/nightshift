# Makes Windows PowerShell's list of every module's commands in this user's profile, which the core's
# tests read. It takes half a minute to make, and Windows PowerShell writes it some seconds after
# that: a process that ends before leaves none, and the next one makes it again.
$ErrorActionPreference = 'Stop'
$list = Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\PowerShell\ModuleAnalysisCache'
New-Item -ItemType Directory -Force (Split-Path $list) | Out-Null
$clock = [Diagnostics.Stopwatch]::StartNew()
Get-Command no-such-command -ErrorAction SilentlyContinue
while (-not [IO.File]::Exists($list)) {
    if ($clock.Elapsed.TotalSeconds -gt 180) { throw "Windows PowerShell wrote no $list" }
    [Threading.Thread]::Sleep(500)
}
"{0} bytes after {1:n0}s" -f ([IO.FileInfo]$list).Length, $clock.Elapsed.TotalSeconds
