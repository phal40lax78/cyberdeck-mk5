<#
The desk device contract vectors, native/vectors/device-*.json, made by
the generators in tests/vectors (native/SPEC.md 6.1). The Rust runners in
native/crates/chatq-core/tests/ check chatq-core against the same files.

    powershell -NoProfile -ExecutionPolicy Bypass -File tests\vectors.ps1 [-Write] [-Only a,b]
    pwsh       -NoProfile -File tests/vectors.ps1 [-Write] [-Only a,b]

Without -Write it makes every vector and compares it with its file; the exit
code is the number of files that differ. tests/sections/native.ps1 runs it so
under each PowerShell. -Write writes the files instead, keeping the other
PowerShell's answers wherever an input is unchanged: after changing a generator, run it under Windows PowerShell 5.1 and under
pwsh 7, then cargo test. -Report <file> writes the result as JSON. -Keep
leaves the sandbox behind, tests/.sandbox/vectors-<edition>-<pid> (the
next run removes it). -Shard i/n
makes every n-th vector from the i-th (0-based), in a sandbox of its own,
so n processes can share the work: tests/sections/native.ps1 runs four.

    pwsh -NoProfile -File tests/vectors.ps1 -Live <chatqd.exe>

-Live <exe> makes no vectors: it runs tests/vectors/live.ps1's checks, the
ones no file can hold, against that chatqd, and the exit code is the number
that fail. The native-windows CI leg runs it under two zones, which the suite
cannot set; tests/sections/native.ps1 runs the same checks in this PC's.

Each vector has a generator, tests/vectors/<name>.ps1; tests/vectors/common.ps1
is the engine, and says what a generator keeps to. Each makes its cases from
docs/desk-device-spec.md, so no script of the tool is loaded and nothing real is
reached.

A file whose header says frozen has no generator: the functions it was
made from are gone. cargo replays it, and nothing writes it again.

This file is ASCII, and so is every generator: other text is written as
\uXXXX and decoded by U, for the reason tests/run-tests.ps1 gives.
#>
param([switch]$Write, [string[]]$Only, [string]$Report, [switch]$Keep, [string]$Live, [string]$Shard)

$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $here
# -File passes "-Only a,b" as one string
$Only = @($Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
if ($Report) { $Report = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Report) }
if ($Live) { $Live = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Live) }
# a sandbox of this run's own, as the suite's run-<pid>: two runs at once
# in one tree wiped each other's. A run that was killed, or kept with -Keep,
# leaves its folder; the next run sweeps any whose process is gone.
$sbRoot = Join-Path $here '.sandbox'
$sb = Join-Path $sbRoot "vectors-$(if ($Live) { 'live-' })$($PSVersionTable.PSEdition)$(if ($Shard) { '-' + ($Shard -replace '/', 'of') })-$PID"
foreach ($old in @(Get-ChildItem -LiteralPath $sbRoot -Directory -Filter 'vectors-*' -EA SilentlyContinue)) {
    if ($old.Name -notmatch '^vectors-(live-)?(Desktop|Core)(-\d+of\d+)?-(\d+)$') { continue }
    $id = [int]$Matches[4]
    if ($id -eq $PID -or -not (Get-Process -Id $id -EA SilentlyContinue)) { Remove-Item -LiteralPath $old.FullName -Recurse -Force -EA SilentlyContinue }
}
$utf8 = New-Object System.Text.UTF8Encoding $false

function U([string]$s) { [regex]::Unescape($s) }

# The tool's Get-Date and Get-Culture, as the vectors pin them. Tool code
# calls Get-Date bare: under Use-NvClock it answers that time, under
# Use-NvTimeZone now in that zone - [DateTime]::Now itself asks Windows,
# whatever TimeZoneInfo.Local says - and otherwise the cmdlet. Get-Culture
# answers the thread's culture, which Use-NvCulture sets: 5.1's cmdlet
# answers the culture the host started in.
function Get-Date {
    if ($args.Count -eq 0) {
        if ($null -ne $script:NvClock) { return $script:NvClock }
        if ($script:NvZone) { return [datetime]::UtcNow.ToLocalTime() }
    }
    Microsoft.PowerShell.Utility\Get-Date @args
}
function Get-Culture { [System.Threading.Thread]::CurrentThread.CurrentCulture }

$nvFailed = 0
try {
    # a scratch folder of its own: what the engine writes, and the compile
    # of its JSON writer, whose TEMP would else be this user's
    $null = New-Item -ItemType Directory -Path $sb -Force
    $env:TMP = $sb
    $env:TEMP = $sb
    Set-Location -LiteralPath $sb
    if ($Live) {
        . (Join-Path $here 'vectors\live.ps1')
        foreach ($c in @(Invoke-NvLiveChecks $Live)) {
            "  $(if ($c.ok) { 'ok  ' } else { 'FAIL' })  $($c.name): $($c.detail)"
            if (-not $c.ok) { $nvFailed++ }
        }
    }
    else {
        . (Join-Path $here 'vectors\common.ps1')
        # live.ps1 asks a real chatqd, under -Live and tests/sections/native.ps1
        foreach ($nvGen in @(Get-ChildItem -LiteralPath (Join-Path $here 'vectors') -Filter '*.ps1' | Where-Object { 'common.ps1', 'live.ps1' -notcontains $_.Name } | Sort-Object Name)) { . $nvGen.FullName }
        $nvFailed = Invoke-NvVectors -Write:$Write -Only $Only -Report $Report -Shard $Shard
    }
}
finally {
    Set-Location -LiteralPath $here
    if (-not $Keep) { Remove-Item -LiteralPath $sb -Recurse -Force -EA SilentlyContinue }
}
exit $nvFailed
