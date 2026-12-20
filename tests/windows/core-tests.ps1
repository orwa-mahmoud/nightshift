# The core's tests on native Windows, in parts that run on machines of their own:
#   core-tests.ps1 units       every test but the contract's
#   core-tests.ps1 2/4         the second of four equal parts of the contract's
param([Parameter(Mandatory)][string]$Part)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '../../core')

if ($Part -eq 'units') {
    cargo test --workspace --locked --no-fail-fast --lib --bins
    $units = $LASTEXITCODE
    cargo test --locked --no-fail-fast -p nightshift-application --tests
    exit [Math]::Max($units, $LASTEXITCODE)
}

$at, $of = $Part.Split('/') | ForEach-Object { [int]$_ }
$said = cargo test --locked -p ns --test contract -- --list --format terse
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$all = @($said | Where-Object { $_ -match ': test$' } | ForEach-Object { $_ -replace ': test$', '' })
$mine = @(for ($i = $at - 1; $i -lt $all.Count; $i += $of) { $all[$i] })
if ($mine.Count -eq 0) { throw "part $Part of $($all.Count) tests holds none" }
"$($mine.Count) of $($all.Count) contract tests"
cargo test --locked -p ns --test contract -- --exact @mine
exit $LASTEXITCODE
