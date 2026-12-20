# Makes Windows PowerShell's list of every module's commands at PSModuleAnalysisCachePath, which the
# core's tests read. The list takes half a minute to make, and Windows PowerShell writes it some
# seconds after that: a process that ends before leaves none, and the next one makes it again.
$ErrorActionPreference = 'Stop'
$list = $env:PSModuleAnalysisCachePath
if (-not $list) { throw 'PSModuleAnalysisCachePath names no file' }
# PowerShell 7 puts modules of its own there, and the core starts Windows PowerShell without it.
Remove-Item Env:PSModulePath -ErrorAction SilentlyContinue
$clock = [Diagnostics.Stopwatch]::StartNew()
foreach ($try in 1..3) {
    powershell.exe -NoProfile -NonInteractive -Command 'Get-Command no-such-command -ErrorAction SilentlyContinue; Start-Sleep 12'
    if ([IO.File]::Exists($list)) {
        '{0} bytes on try {1}, after {2:n0}s' -f ([IO.FileInfo]$list).Length, $try, $clock.Elapsed.TotalSeconds
        exit 0
    }
}
throw "Windows PowerShell wrote no $list"
