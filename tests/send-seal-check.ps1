<#
Opens what chatq-send sealed with PowerShell's own openers:
each whole answer with
Unprotect-ChatqDownMessage and each permit card with
Unprotect-ChatqPermitCard, the plaintext compared with what Rust sealed. The
file is the Rust test seal_out's:

    cargo test --manifest-path native/crates/chatq-send/Cargo.toml --test send_seal_out
    powershell -NoProfile -ExecutionPolicy Bypass -File tests\send-seal-check.ps1 -In native\crates\chatq-send\target\tmp\send-seal-out.json
    pwsh       -NoProfile -File tests/send-seal-check.ps1 -In native/crates/chatq-send/target/tmp/send-seal-out.json

The exit code is the number of failures. Only the three source files that
hold the seal are loaded, and nothing is written. This file is ASCII, as
every .ps1 here is.
#>
param([Parameter(Mandatory)][string]$In)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path $here
$In = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($In)

# permit.ps1 and phone.ps1 make paths from the tool's data/ as they load
$script:ChatqData = Join-Path $root 'data'
foreach ($part in 'phone', 'phone-down', 'permit') { . (Join-Path (Join-Path $root 'src') "$part.ps1") }

function ConvertFrom-SealHex([string]$Hex) {
    $b = New-Object byte[] ($Hex.Length / 2)
    for ($i = 0; $i -lt $b.Length; $i++) { $b[$i] = [Convert]::ToByte($Hex.Substring($i * 2, 2), 16) }
    return , $b
}

$utf8 = New-Object System.Text.UTF8Encoding $false
# 5.1 hands a JSON list back as one value, a list in a list once collected;
# the foreach puts out its elements, as pwsh 7's cmdlet does by itself
$parsed = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($In, $utf8))
$entries = @(foreach ($x in $parsed) { $x })
$failed = 0
$n = 0
foreach ($e in $entries) {
    $n++
    $d = ConvertFrom-SealHex $e.d
    if ($e.kind -ceq 'down') {
        $r = Unprotect-ChatqDownMessage $e.message $d $e.id
        $ok = $r.Ok -and $r.Json -ceq $e.plaintext
        $why = if ($r.Ok) { 'the plaintext differs' } else { "$($r.Stage): $($r.Error)" }
    }
    else {
        $r = Unprotect-ChatqPermitCard $e.message $d
        $ok = $r.Ok -and $r.Json -ceq $e.plaintext
        $why = 'the card did not open, or its plaintext differs'
    }
    $what = "#$n $($e.kind) $($e.id) ($($e.message.Length) chars)"
    if ($ok) { "  ok    $what" } else { "  FAIL  $what - $why"; $failed++ }
}
if ($n -eq 0) { 'FAIL  nothing to check in the file'; $failed++ }
"$($n - $failed) of $n opened ($($PSVersionTable.PSEdition) $($PSVersionTable.PSVersion))"
exit $failed
