<#
tests/vectors/live-sums.ps1: the collector's walk of Windows' processes
(native/overlay/collect/src/sys/mem.rs, run as `chatq-overlay --sums`)
held against Get-ChatMemorySums' own, on this PC, now. No vector file can
hold a live process table, so this is run by hand:
    powershell -File tests/vectors/live-sums.ps1 -Exe <chatq-overlay.exe>
Only Get-ChatMemorySums is loaded from src/overlay-data.ps1, cut out by the
parser: the tool itself is not, so no data/ is read or written.

Passes when the (pid, name) pairs the two give overlap 98% or more - the
two walks are moments apart, so a process may start or end between them -
and each pid both hold has bytes within 5% or 50 MB of each other. The
processes Windows names itself (Idle, System, Secure System, Registry,
Memory Compression) are shown as each side names them.
vectors.ps1 leaves this file out of the generators it loads.
#>
param([Parameter(Mandatory)][string]$Exe)

$ErrorActionPreference = 'Stop'
$src = Join-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) 'src\overlay-data.ps1'
$ast = [System.Management.Automation.Language.Parser]::ParseFile($src, [ref]$null, [ref]$null)
$fn = $ast.Find({ param($a) $a -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $a.Name -eq 'Get-ChatMemorySums' }, $true)
if (-not $fn) { throw "no Get-ChatMemorySums in $src" }
. ([scriptblock]::Create($fn.Extent.Text))
$script:ChatqIsWindows = $true

function Get-LiveSumsRust {
    $si = New-Object System.Diagnostics.ProcessStartInfo
    $si.FileName = $Exe
    $si.Arguments = '--sums'
    $si.UseShellExecute = $false
    $si.CreateNoWindow = $true
    $si.RedirectStandardInput = $true
    $si.RedirectStandardOutput = $true
    $si.RedirectStandardError = $true
    $p = [System.Diagnostics.Process]::Start($si)
    try {
        $p.StandardInput.Close()
        $err = $p.StandardError.ReadToEndAsync()
        $text = $p.StandardOutput.ReadToEnd()
        $p.WaitForExit()
        if ($p.ExitCode -ne 0) { throw "--sums exited $($p.ExitCode): $($err.Result)" }
    }
    finally { $p.Dispose() }
    $by = @{}
    foreach ($line in ($text -split "`r?`n")) {
        if (-not $line) { continue }
        $o = $line | ConvertFrom-Json
        $by[[int]$o.pid] = @{ name = [string]$o.name; bytes = [double]$o.bytes }
    }
    return $by
}

function Get-LiveSumsPs {
    $by = @{}
    $sums = Get-ChatMemorySums
    foreach ($k in @($sums.Keys)) {
        foreach ($i in @($sums[$k].Procs.Keys)) { $by[[int]$i] = @{ name = [string]$k; bytes = [double]$sums[$k].Procs[$i] } }
    }
    return $by
}

$rust = Get-LiveSumsRust
$ps = Get-LiveSumsPs
# pid and name both: PowerShell keys a program by its first spelling
$pairs = @{}
foreach ($i in $rust.Keys) { $pairs["$i|$($rust[$i].name)"] = 1 }
foreach ($i in $ps.Keys) { $k = "$i|$($ps[$i].name)"; if ($pairs.ContainsKey($k)) { $pairs[$k] = 3 } else { $pairs[$k] = 2 } }
$both = @($pairs.Values | Where-Object { $_ -eq 3 }).Count
$overlap = if ($pairs.Count) { $both / $pairs.Count } else { 0 }
$onlyRust = @($pairs.Keys | Where-Object { $pairs[$_] -eq 1 } | Sort-Object)
$onlyPs = @($pairs.Keys | Where-Object { $pairs[$_] -eq 2 } | Sort-Object)

$far = @()
$common = @($rust.Keys | Where-Object { $ps.ContainsKey($_) })
foreach ($i in $common) {
    $a = $rust[$i].bytes; $b = $ps[$i].bytes
    $d = [Math]::Abs($a - $b)
    if ($d -gt [Math]::Max(0.05 * [Math]::Max($a, $b), 50MB)) { $far += "$i $($ps[$i].name): rust $a, ps $b" }
}

"  processes: rust $($rust.Count), PowerShell $($ps.Count); (pid, name) overlap $([Math]::Round(100 * $overlap, 2))% ($both of $($pairs.Count))"
if ($onlyRust.Count) { "  only rust: $($onlyRust -join ', ')" }
if ($onlyPs.Count) { "  only PowerShell: $($onlyPs -join ', ')" }
"  bytes: $($common.Count - $far.Count) of $($common.Count) pids within 5% or 50 MB"
foreach ($f in $far) { "    far: $f" }
foreach ($n in 'Idle', 'System', 'Secure System', 'Registry', 'Memory Compression') {
    $r = @($rust.Keys | Where-Object { $rust[$_].name -eq $n } | ForEach-Object { "pid $_ $($rust[$_].bytes)" })
    $p = @($ps.Keys | Where-Object { $ps[$_].name -eq $n } | ForEach-Object { "pid $_ $($ps[$_].bytes)" })
    "  $($n): rust [$($r -join '; ')], PowerShell [$($p -join '; ')]"
}
$ok = $overlap -ge 0.98 -and $far.Count -eq 0
"  $(if ($ok) { 'ok' } else { 'FAIL' })"
if (-not $ok) { exit 1 }
