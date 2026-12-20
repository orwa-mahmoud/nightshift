# Makes Windows PowerShell's list of every module's commands at PSModuleAnalysisCachePath, which the
# core's tests read. The list takes half a minute to make, and Windows PowerShell writes it some
# seconds after that: a process that ends before leaves none, and the next one makes it again.
$ErrorActionPreference = 'Stop'
$list = $env:PSModuleAnalysisCachePath
if (-not $list) { throw 'PSModuleAnalysisCachePath names no file' }
# PowerShell 7 puts modules of its own there, and the core starts Windows PowerShell without it.
Remove-Item Env:PSModulePath -ErrorAction SilentlyContinue
$clock = [Diagnostics.Stopwatch]::StartNew()
# A list from an earlier build serves while the machine's modules are the ones it names: a command
# that is in none of them is then looked up at once, the second time if not the first, when the
# disk has yet to read the modules' folders.
if ([IO.File]::Exists($list)) {
    foreach ($look in 1..2) {
        $took = (Measure-Command {
                powershell.exe -NoProfile -NonInteractive -Command 'Get-Command no-such-command -ErrorAction SilentlyContinue'
            }).TotalSeconds
        'look {0} at the list of an earlier build took {1:n1}s' -f $look, $took
        if ($took -lt 5) { exit 0 }
    }
    Remove-Item $list
}
foreach ($try in 1..3) {
    powershell.exe -NoProfile -NonInteractive -Command 'Get-Command no-such-command -ErrorAction SilentlyContinue; Start-Sleep 12'
    if ([IO.File]::Exists($list)) {
        '{0} bytes on try {1}, after {2:n0}s' -f ([IO.FileInfo]$list).Length, $try, $clock.Elapsed.TotalSeconds
        foreach ($zone in 'Arabian Standard Time', 'UTC', 'Arabian Standard Time') {
            tzutil /s $zone
            $took = (Measure-Command { powershell.exe -NoProfile -NonInteractive -Command 'Get-Command no-such-command -ErrorAction SilentlyContinue' }).TotalSeconds
            'in {0}: {1:n1}s' -f $zone, $took
        }
        exit 0
    }
}
throw "Windows PowerShell wrote no $list"
