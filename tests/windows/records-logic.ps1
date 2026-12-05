# Read and write one record header on both runtimes, keeping every other byte.
# Run on macOS or Windows: pwsh -File tests/windows/records-logic.ps1
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$repository = Resolve-Path (Join-Path $PSScriptRoot '../..')
$script:Lib = Join-Path $repository 'plugins/nightshift/lib/lib.sh'
Import-Module (Join-Path $repository 'plugins/nightshift/lib/Nightshift.psm1') -Force -DisableNameChecking
$failures = New-Object 'System.Collections.Generic.List[string]'
$utf8 = New-Object Text.UTF8Encoding($false)
$script:HaveBash = $null -ne (Get-Command bash -ErrorAction SilentlyContinue)
$root = Join-Path ([IO.Path]::GetTempPath()) ('ns-records-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force

$script:Prose = @(
    '# Keep the old export format?',
    '',
    'Two or three sentences of context.',
    '',
    'Default: kept it, because existing files still open.',
    'Rollback: revert the export commit.',
    'status: open'
)

function Expect-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        $failures.Add($Message)
        Write-Host "FAIL: $Message"
    }
}

function New-RecordText {
    param([string[]]$Lines, [string]$Ending, [bool]$FinalNewline)
    $text = [string]::Join($Ending, [string[]]$Lines)
    if ($FinalNewline) { $text = $text + $Ending }
    return $text
}

function New-SampleLines {
    param([string]$Note, [string]$Rollback)
    $lines = New-Object System.Collections.Generic.List[string]
    foreach ($line in @(
            '---',
            'kind: decision',
            'id: k7q2',
            'run: export-csv',
            'item: ab12',
            'status: open',
            'by:',
            'created: 2026-12-05 10:12 (UTC+04:00)',
            'answered:',
            ('note: ' + $Note)
        )) { [void]$lines.Add($line) }
    if (-not [string]::IsNullOrEmpty($Rollback)) { [void]$lines.Add('rollback: ' + $Rollback) }
    [void]$lines.Add('---')
    foreach ($line in $script:Prose) { [void]$lines.Add($line) }
    return ,$lines.ToArray()
}

function Write-Utf8 {
    param([string]$Path, [string]$Text)
    [IO.File]::WriteAllBytes($Path, $utf8.GetBytes($Text))
}

function Write-Sample {
    param([string]$Path, [string]$Ending, [bool]$FinalNewline, [string]$Note, [string]$Rollback)
    $lines = New-SampleLines $Note $Rollback
    Write-Utf8 $Path (New-RecordText -Lines $lines -Ending $Ending -FinalNewline $FinalNewline)
}

function Assert-SameFile {
    param([string]$Left, [string]$Right, [string]$Message)
    if (-not (Test-Path -LiteralPath $Left) -or -not (Test-Path -LiteralPath $Right)) {
        Expect-True $false "$Message (missing file)"
        return
    }
    $a = [IO.File]::ReadAllBytes($Left)
    $b = [IO.File]::ReadAllBytes($Right)
    $same = ($a.Length -eq $b.Length)
    $at = -1
    $limit = $a.Length
    if ($b.Length -lt $limit) { $limit = $b.Length }
    for ($i = 0; $i -lt $limit; $i++) {
        if ($a[$i] -ne $b[$i]) { $same = $false; $at = $i; break }
    }
    if ($same -and $a.Length -ne $b.Length) { $same = $false; $at = $limit }
    Expect-True $same "$Message at byte $at ($($a.Length) vs $($b.Length))"
}

$script:BashScript = Join-Path $root 'record-bash.sh'
$bashLines = @(
    '. "$NS_LIB"',
    'if [ "$NS_RECORD_OP" = get ]; then',
    '  ns_record_header_get "$NS_RECORD_FILE" "$NS_RECORD_KEY" >"$NS_RECORD_OUT"',
    'elif [ "$NS_RECORD_OP" = body ]; then',
    '  ns_record_header_body "$NS_RECORD_FILE" >"$NS_RECORD_OUT"',
    'else',
    '  ns_record_header_set "$NS_RECORD_FILE" "$NS_RECORD_KEY" "$NS_RECORD_VALUE"',
    'fi',
    ''
)
[IO.File]::WriteAllText($script:BashScript, ([string]::Join("`n", $bashLines)), $utf8)

function Invoke-RecordBash {
    param([string]$Op, [string]$File, [string]$Key, [string]$Value, [string]$OutFile)
    if (-not $script:HaveBash) { return $null }
    $env:NS_LIB = $script:Lib
    $env:NS_RECORD_OP = $Op
    $env:NS_RECORD_FILE = $File
    $env:NS_RECORD_KEY = $Key
    if ([string]::IsNullOrEmpty($Value)) {
        Remove-Item Env:\NS_RECORD_VALUE -ErrorAction SilentlyContinue
    }
    else {
        $env:NS_RECORD_VALUE = $Value
    }
    if ([string]::IsNullOrEmpty($OutFile)) {
        Remove-Item Env:\NS_RECORD_OUT -ErrorAction SilentlyContinue
    }
    else {
        $env:NS_RECORD_OUT = $OutFile
    }
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $null = & bash $script:BashScript
        return $LASTEXITCODE
    }
    finally {
        $ErrorActionPreference = $previous
    }
}

function Expect-Field {
    param([string]$File, [string]$Key, [string]$Want, [string]$Label)
    $got = Get-NSRecordHeaderField $File $Key
    Expect-True ($got -ceq $Want) "$Label (got '$got')"
    if (-not $script:HaveBash) { return }
    $out = Join-Path $root ('field-' + [guid]::NewGuid().ToString('N'))
    $code = Invoke-RecordBash -Op get -File $File -Key $Key -Value '' -OutFile $out
    Expect-True ($code -eq 0) "$Label bash status $code"
    $bashGot = ''
    if (Test-Path -LiteralPath $out) { $bashGot = $utf8.GetString([IO.File]::ReadAllBytes($out)) }
    Expect-True ($bashGot -ceq $Want) "$Label bash (got '$bashGot')"
}

try {
    $crlf = "`r`n"
    $lf = "`n"
    $sample = Join-Path $root 'decision.md'
    Write-Sample $sample $lf $true 'see: this' ''
    Expect-Field $sample 'note' 'see: this' 'a value keeps the colon and space inside it'
    Expect-Field $sample 'created' '2026-12-05 10:12 (UTC+04:00)' 'a time stays one value'
    Expect-Field $sample 'by' '' 'an empty field is empty'
    Expect-Field $sample 'answered' '' 'a second empty field is empty'
    Expect-Field $sample 'Default' '' 'a body line is not a field'
    Expect-Field $sample 'missing' '' 'a missing field is empty'
    Expect-Field (Join-Path $root 'missing.md') 'kind' '' 'a missing file has no field'

    $bodyWant = Join-Path $root 'body-want.md'
    $bodyGot = Join-Path $root 'body-got.md'
    Write-Utf8 $bodyWant (New-RecordText -Lines $script:Prose -Ending $lf -FinalNewline $true)
    Write-Utf8 $bodyGot (Get-NSRecordHeaderBody $sample)
    Assert-SameFile $bodyGot $bodyWant 'the body is the prose after the header'
    if ($script:HaveBash) {
        $bashBody = Join-Path $root 'body-bash.md'
        $code = Invoke-RecordBash -Op body -File $sample -Key '' -Value '' -OutFile $bashBody
        Expect-True ($code -eq 0) "body bash status $code"
        Assert-SameFile $bashBody $bodyWant 'bash body matches the prose'
    }

    $plain = Join-Path $root 'plain.md'
    $plainSaved = Join-Path $root 'plain-saved.md'
    Write-Utf8 $plain "# Title`n`nDefault: kept it.`n"
    [IO.File]::Copy($plain, $plainSaved, $true)
    Expect-Field $plain 'Default' '' 'a file with no header has no field'
    Expect-True ((Get-NSRecordHeaderBody $plain) -ceq '') 'a file with no header has no body'
    $refused = $false
    try { Set-NSRecordHeaderField $plain 'status' 'open' } catch { $refused = $true }
    Expect-True $refused 'a file with no header is refused'
    Assert-SameFile $plain $plainSaved 'a file with no header stays byte for byte'
    if ($script:HaveBash) {
        $bashPlain = Join-Path $root 'plain-bash.md'
        [IO.File]::Copy($plainSaved, $bashPlain, $true)
        $code = Invoke-RecordBash -Op set -File $bashPlain -Key 'status' -Value 'open' -OutFile ''
        Expect-True ($null -ne $code -and $code -ne 0) "bash refuses a file with no header (status $code)"
        Assert-SameFile $bashPlain $plainSaved 'bash leaves a file with no header byte for byte'
    }

    $unclosed = Join-Path $root 'unclosed.md'
    Write-Utf8 $unclosed "---`nkind: decision`nDefault: kept it.`n"
    Expect-Field $unclosed 'kind' '' 'an unclosed fence has no field'
    Expect-True ((Get-NSRecordHeaderBody $unclosed) -ceq '') 'an unclosed fence has no body'

    $leading = Join-Path $root 'leading.md'
    Write-Utf8 $leading "`n---`nkind: decision`n---`n"
    Expect-Field $leading 'kind' '' 'a fence after a blank line is not a header'

    $real = Join-Path $root 'real.md'
    $link = Join-Path $root 'link.md'
    $realSaved = Join-Path $root 'real-saved.md'
    Write-Utf8 $real "---`nstatus: open`n---`n"
    [IO.File]::Copy($real, $realSaved, $true)
    $null = New-Item -ItemType SymbolicLink -Path $link -Target $real
    $linkRefused = $false
    try { Set-NSRecordHeaderField $link 'status' 'approved' } catch { $linkRefused = $true }
    Expect-True $linkRefused 'a link is not written through'
    Assert-SameFile $real $realSaved 'a link leaves its target unchanged'
    Expect-True ((Get-NSRecordHeaderField $link 'status') -ceq '') 'a link is not read'

    foreach ($ending in @($lf, $crlf)) {
        $label = $(if ($ending -eq $crlf) { 'crlf' } else { 'lf' })
        $live = Join-Path $root ($label + '-live.md')
        $bashLive = Join-Path $root ($label + '-bash.md')
        $expect = Join-Path $root ($label + '-expect.md')
        Write-Sample $live $ending $true 'see: this' ''
        if ($script:HaveBash) { [IO.File]::Copy($live, $bashLive, $true) }
        Set-NSRecordHeaderField $live 'note' 'keep: the old export'
        Write-Sample $expect $ending $true 'keep: the old export' ''
        Assert-SameFile $live $expect "$label keeps every other byte"
        Expect-Field $live 'note' 'keep: the old export' "$label note"
        Expect-Field $live 'status' 'open' "$label status stays"
        if ($script:HaveBash) {
            $code = Invoke-RecordBash -Op set -File $bashLive -Key 'note' -Value 'keep: the old export' -OutFile ''
            Expect-True ($code -eq 0) "$label bash set status $code"
            Assert-SameFile $bashLive $expect "$label bash writes the same bytes"
        }
        Set-NSRecordHeaderField $live 'rollback' 'revert the export: commit'
        Write-Sample $expect $ending $true 'keep: the old export' 'revert the export: commit'
        Assert-SameFile $live $expect "$label adds a field before the closing fence"
        Expect-Field $live 'rollback' 'revert the export: commit' "$label rollback"
        if ($script:HaveBash) {
            $code = Invoke-RecordBash -Op set -File $bashLive -Key 'rollback' -Value 'revert the export: commit' -OutFile ''
            Expect-True ($code -eq 0) "$label bash add status $code"
            Assert-SameFile $bashLive $live "$label both runtimes add the same bytes"
        }
    }

    $short = Join-Path $root 'short.md'
    $shortExpect = Join-Path $root 'short-expect.md'
    $shortBody = Join-Path $root 'short-body.md'
    $shortWant = Join-Path $root 'short-want.md'
    Write-Utf8 $short "---`nnote: see: this`n---`nBody."
    Set-NSRecordHeaderField $short 'note' 'keep: it'
    Write-Utf8 $shortExpect "---`nnote: keep: it`n---`nBody."
    Assert-SameFile $short $shortExpect 'a file with no trailing newline keeps it'
    Write-Utf8 $shortBody (Get-NSRecordHeaderBody $short)
    Write-Utf8 $shortWant 'Body.'
    Assert-SameFile $shortBody $shortWant 'the body keeps the missing trailing newline'
    if ($script:HaveBash) {
        $shortBash = Join-Path $root 'short-bash.md'
        Write-Utf8 $shortBash "---`nnote: see: this`n---`nBody."
        $code = Invoke-RecordBash -Op set -File $shortBash -Key 'note' -Value 'keep: it' -OutFile ''
        Expect-True ($code -eq 0) "short bash status $code"
        Assert-SameFile $shortBash $shortExpect 'bash keeps a missing trailing newline'
    }

    $run = Join-Path $root 'run-record'
    Write-Utf8 $run "shift=abc`nbase=def`n"
    Expect-True ((Get-NSRecordField $run 'shift') -ceq 'abc') 'a run record still reads shift'
    Set-NSRecordField $run 'shift' 'continued'
    Expect-True ((Get-NSRecordField $run 'base') -ceq 'def') 'a run record keeps base'
    Expect-True ((Get-NSRecordField $run 'shift') -ceq 'continued') 'a run record still writes shift'
}
finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

if (-not $script:HaveBash) {
    Write-Host 'bash is absent; the PowerShell half still ran'
}
if ($failures.Count -gt 0) {
    Write-Host "records-logic failed ($($failures.Count)):"
    foreach ($failure in $failures) { Write-Host " - $failure" }
    exit 1
}
Write-Host 'records logic passed'
exit 0
