<#
Headless stand-ins for TESTING.md's by-hand soaks and long waits on the native
overlay: what it costs over time, and what the host does on its own clock.
A real chatq-overlay.exe on a sandbox data folder, cloaked (CHATQ_CLOAK, no
tray, never in front), through tests/live/overlay-kit.ps1; the host scenarios
run the real `chatq-overlay --host <data>` (SPEC 3.10) on a sandbox tool
folder whose loader is a stub, so a restart starts nothing but the sandbox's.

Run:   powershell -NoProfile -ExecutionPolicy Bypass -File tests/live/overlay-soak.ps1 [-Only <id>[,<id>]] [-List] [-Exe <chatq-overlay.exe>]
                [-Minutes 2] [-NoCargo]
       pwsh -File tests/live/overlay-soak.ps1
-Minutes is the soak's length (default 2): overlay-cost-soak.1 and .2, and
overlay-perf.1 run that long and assert the trend over it; the hour, the day
and the 12 minutes of a real leak are this switch given longer
(overlay-leak-detector.1 runs a real host and a real growing process from
-Minutes 13 on). -NoCargo leaves out the cargo runs (the fake-clock decisions).
Exit code = the number of FAIL lines. The exe is the live target dir's
(native/overlay/target/live, built first when older than the sources).

Stands in for these TESTING.md steps (by the id of each scenario):
  overlay-cost-soak.1   S23 item 14: after an hour memory near where it settled, CPU by
                        cycles near the panel's 5.6% budget with the 120 ms pointer check
                        running, no 429 - samples private bytes, handles, GDI/USER objects
                        and process cycles (QueryProcessCycleTime, over a spin's cycles per
                        second) of a driven panel over -Minutes.
  overlay-cost-soak.2   S56 step 2: the overlay's processor time over 10 minutes with the
                        leak look on and with leakGB 0 - a real host, the setting changed
                        with `reload`, the two halves of -Minutes compared by cycles.
  overlay-cost-soak.3   0.11.41 motion (docs/testing-by-hand.md "Character view with
                        animations off"): Animation effects off, no boot-in (the brightness
                        of a HUD shown again against rest, and
                        with them on it boots in from dark), idle CPU after 10 s as the
                        loops' gate, the menu's Cut-off toggle (what Auto is now) leaving
                        the stage window and rows as they were. Frames over time and the
                        glitch are by eye (HAND).
  overlay-self-restart.1  S23 item 19: new code restarts the host: held while the panel has a
                        popup open, then "restarting on it", the exe's own launcher starting
                        a copy staged under bin, a new host, the panel back in the same
                        place.
  overlay-self-restart.2  the restart alone, nothing held: the staged exe is the new host,
                        and no PowerShell runs.
  overlay-leak-detector.1  S56 step 1: Windows' real process listing sees a real process grow
                        and names its pid; the panel's LEAK marker, its card and the
                        balloon, and the marker gone; from -Minutes 13 the real host finds a
                        real grower after about 12 minutes.
  overlay-memory-restart.1  S56 step 3: the memory restart's decision and its deferral on the
                        fake clock (cargo), the restart the host takes (shared with
                        overlay-self-restart.1).
  overlay-perf.1        Smoother animations (1.1.8): Character view with quests and the say
                        box for -Minutes, views switched both ways, animations on and off:
                        no `ui slow:` lines at rest, the minute's busy share low.
  crash-memory.1        S51: the panel's side of a VS Code window out of memory (the ask's
                        head, the tray's VS Code restarts -> Continue, the memory
                        balloon) and the decision's cargo checks.

Stays by hand: a real hour, a real day, a real 429, a real VS Code out of
memory, how smooth the fade looks, the console held open. Only processes this
script starts are stopped (a host's panel and a restarted host are found by
the sandbox's data path on their command line).
#>
param([string[]]$Only, [switch]$List, [string]$Exe, [double]$Minutes = 2, [switch]$NoCargo)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')
$script:Exe = $Exe
$script:RepoRoot = Get-LiveRoot
$script:SoakHosts = New-Object System.Collections.ArrayList
$script:CargoRun = @{}

if (-not ('SoakCpu' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;

public static class SoakCpu {
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr h, out ulong c);
    [DllImport("kernel32.dll")] static extern bool QueryThreadCycleTime(IntPtr h, out ulong c);
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentThread();
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetGuiResources(IntPtr h, uint flags);

    // the process's cycles, 0 when it cannot be opened (PROCESS_QUERY_LIMITED_INFORMATION)
    public static ulong Cycles(int pid) {
        IntPtr h = OpenProcess(0x1000, false, pid);
        if (h == IntPtr.Zero) return 0;
        try { ulong c; return QueryProcessCycleTime(h, out c) ? c : 0; } finally { CloseHandle(h); }
    }

    // GDI (0) or USER (1) objects of the process
    public static uint Gui(int pid, uint flag) {
        IntPtr h = OpenProcess(0x0400, false, pid);
        if (h == IntPtr.Zero) return 0;
        try { return GetGuiResources(h, flag); } finally { CloseHandle(h); }
    }

    [DllImport("kernel32.dll")] static extern bool GetSystemTimes(out long idle, out long kernel, out long user);

    // the whole machine's idle and total time so far (100 ns units; kernel includes idle)
    public static void Machine(out long idle, out long total) {
        long k, u;
        GetSystemTimes(out idle, out k, out u);
        total = k + u;
    }

    // the cycles a busy second takes: a spin on this thread timed in its own cycles
    public static double CyclesPerSecond(int ms) {
        ulong a, b;
        QueryThreadCycleTime(GetCurrentThread(), out a);
        var sw = Stopwatch.StartNew();
        double x = 0;
        while (sw.ElapsedMilliseconds < ms) { x += Math.Sqrt(x + 1.0); }
        QueryThreadCycleTime(GetCurrentThread(), out b);
        return (double)(b - a) * 1000.0 / ms;
    }
}
'@
}

# ---- samples ----------------------------------------------------------------

# the highest of a few spins: contention only lowers a spin's cycles
function Get-SoakCps {
    $best = 0.0
    for ($i = 0; $i -lt 3; $i++) { $v = [SoakCpu]::CyclesPerSecond(300); if ($v -gt $best) { $best = $v } }
    $best
}

# private bytes, handles, threads, GDI and USER objects and cycles of a process, now
function Get-SoakSample {
    param([int]$ProcId)
    $p = Get-Process -Id $ProcId -ErrorAction SilentlyContinue
    if (-not $p) { return $null }
    [pscustomobject]@{ Ticks = [Diagnostics.Stopwatch]::GetTimestamp(); Private = [int64]$p.PrivateMemorySize64; Handles = [int]$p.HandleCount
        Threads = [int]$p.Threads.Count; Gdi = [int][SoakCpu]::Gui($ProcId, 0); User = [int][SoakCpu]::Gui($ProcId, 1); Cycles = [uint64][SoakCpu]::Cycles($ProcId) }
}

# the share of one core the cycles between two samples are, by the spin's cycles per second
function Get-SoakShare {
    param($A, $B, [double]$Cps)
    $secs = ($B.Ticks - $A.Ticks) / [double][Diagnostics.Stopwatch]::Frequency
    if ($secs -le 0 -or $Cps -le 0) { return 0.0 }
    [Math]::Round(([double]($B.Cycles - $A.Cycles)) / ($secs * $Cps) * 100, 3)
}

# the whole machine's busy share between two readings of [SoakCpu]::Machine, in per cent
function Get-SoakMachine { $i = [long]0; $t = [long]0; [SoakCpu]::Machine([ref]$i, [ref]$t); @{ Idle = $i; Total = $t } }
function Get-SoakMachineBusy { param($A, $B) $dt = $B.Total - $A.Total; if ($dt -le 0) { return 0.0 }; [Math]::Round(100.0 * (1.0 - ([double]($B.Idle - $A.Idle) / $dt)), 1) }

function Get-SoakMb { param([double]$Bytes) [Math]::Round($Bytes / 1MB, 2) }

# the mean of the Private of these samples
function Get-SoakMean { param($Samples, [string]$Prop = 'Private') ($Samples | ForEach-Object { [double]$_.$Prop } | Measure-Object -Average).Average }

function Get-SoakExeVersion {
    param([string]$ExePath)
    $psi = [Diagnostics.ProcessStartInfo]::new($ExePath, '--version')
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $p = [Diagnostics.Process]::Start($psi)
    $o = $p.StandardOutput.ReadToEnd()
    $null = $p.WaitForExit(15000)
    if ($o -match 'chatq-overlay\s+(\d+\.\d+\.\d+)') { $Matches[1] } else { '' }
}

# the exe's own walk of Windows' processes (--sums): pid, name, private bytes
function Get-SoakSums {
    param([string]$ExePath)
    $psi = [Diagnostics.ProcessStartInfo]::new($ExePath, '--sums')
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $p = [Diagnostics.Process]::Start($psi)
    $o = $p.StandardOutput.ReadToEnd()
    $null = $p.WaitForExit(30000)
    $out = @{}
    foreach ($l in ($o -split "`n")) {
        if (-not $l.Trim()) { continue }
        $j = $l | ConvertFrom-Json
        $out[[int]$j.pid] = $j
    }
    $out
}

# ---- a host on a sandbox tool folder --------------------------------------------

function ConvertTo-SoakQuoted { param([string]$S) $S.Replace("'", "''") }

# A sandbox tool folder: <root>\Chat-Session-Agent-Mk5.ps1 the loader stub (its
# version line, and Start-ChatOverlayProcess, which a restart's launcher runs:
# it notes itself in relaunched.txt and, with -Restart, makes the loader say the
# exe's version again and starts the exe as a host), <root>\data\config.json,
# a home folder of its own. Never the real tool folder, home or Claude's.
function New-SoakTool {
    param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$ExePath, [hashtable]$Overlay = @{}, [string]$LoaderVersion, [switch]$Restart)
    $sb = New-LiveSandbox $Name
    $root = $sb.Root
    $exeVer = Get-SoakExeVersion $ExePath
    if (-not $LoaderVersion) { $LoaderVersion = $exeVer }
    $stub = @'
$script:ChatVersion = '@@VER@@'
function Start-ChatOverlayProcess {
    param([string]$Open = '')
    Add-Content -LiteralPath '@@ROOT@@\relaunched.txt' -Value ('relaunched ' + [DateTime]::UtcNow.ToString('o') + ' open=' + $Open)
    if ('@@RESTART@@' -eq '1') {
        $ls = [IO.File]::ReadAllLines('@@LOADER@@')
        $ls[0] = '$script:ChatVersion = ''@@EXEVER@@'''
        [IO.File]::WriteAllLines('@@LOADER@@', $ls)
        Start-Process -FilePath '@@EXE@@' -ArgumentList '--host', '"@@DATA@@"' -WindowStyle Hidden
    }
}
'@
    $loader = Join-Path $root 'Chat-Session-Agent-Mk5.ps1'
    $q = { param($s) ConvertTo-SoakQuoted $s }
    $text = $stub.Replace('@@VER@@', $LoaderVersion).Replace('@@ROOT@@', (& $q $root)).Replace('@@LOADER@@', (& $q $loader)).Replace('@@EXEVER@@', $exeVer).Replace('@@EXE@@', (& $q $ExePath)).Replace('@@DATA@@', (& $q $sb.Data)).Replace('@@RESTART@@', $(if ($Restart) { '1' } else { '0' }))
    [IO.File]::WriteAllText($loader, $text)
    $home1 = Join-Path $root 'home'
    New-Item -ItemType Directory -Force $home1 | Out-Null
    $ov = [ordered]@{ liveUsage = $false; codexUsage = $false; antigravityUsage = $false; copilotUsage = $false }
    foreach ($k in $Overlay.Keys) { $ov[$k] = $Overlay[$k] }
    [IO.File]::WriteAllText((Join-Path $sb.Data 'config.json'), (ConvertTo-Json @{ overlay = $ov } -Compress))
    [pscustomobject]@{ Sandbox = $sb; Root = $root; Data = $sb.Data; Loader = $loader; Home = $home1; ExeVersion = $exeVer; Exe = $ExePath }
}

function Set-SoakLoaderVersion {
    param($Tool, [string]$Version)
    # the version is the loader's first line
    $ls = [IO.File]::ReadAllLines($Tool.Loader)
    $ls[0] = '$script:ChatVersion = ''' + $Version + ''''
    [IO.File]::WriteAllLines($Tool.Loader, $ls)
}

function Set-SoakOverlayConfig {
    param($Tool, [hashtable]$Overlay)
    $path = Join-Path $Tool.Data 'config.json'
    $cfg = [IO.File]::ReadAllText($path) | ConvertFrom-Json
    $ov = [ordered]@{}
    foreach ($p in $cfg.overlay.PSObject.Properties) { $ov[$p.Name] = $p.Value }
    foreach ($k in $Overlay.Keys) { $ov[$k] = $Overlay[$k] }
    [IO.File]::WriteAllText($path, (ConvertTo-Json @{ overlay = $ov } -Compress))
}

# The real host on the tool: CHATQ_CLOAK, no tray, never in front, the panel's drive
# on <data>\drive, Claude's, Codex's and the home folder the sandbox's, the usage
# tools and the VS Code logs pointed away. -State is overlay-state.json first.
function Start-SoakHost {
    param([Parameter(Mandatory)]$Tool, [hashtable]$State, [hashtable]$Env)
    $data = $Tool.Data
    foreach ($n in 'drive', 'drive.tmp', 'overlay-ui.json', 'overlay-cmd') {
        $p = Join-Path $data $n
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
    }
    if ($State) { [IO.File]::WriteAllText((Join-Path $data 'overlay-state.json'), (ConvertTo-Json $State -Compress)) }
    $psi = [Diagnostics.ProcessStartInfo]::new($Tool.Exe, ('--host "' + $data + '"'))
    $psi.UseShellExecute = $false
    $psi.WorkingDirectory = $data
    foreach ($k in 'CHATQ_CLOAK', 'CHATQ_NOTRAY', 'CHATQ_NOFRONT') { $psi.Environment[$k] = '1' }
    foreach ($k in 'CHATQ_PANEL_SCENE', 'CHATQ_CONSOLE_DRIVE') { if ($psi.Environment.ContainsKey($k)) { $null = $psi.Environment.Remove($k) } }
    $psi.Environment['CHATQ_PANEL_DRIVE'] = (Join-Path $data 'drive')
    $psi.Environment['CLAUDE_CONFIG_DIR'] = $Tool.Sandbox.Claude
    $psi.Environment['CODEX_HOME'] = (Join-Path $data 'codex')
    $psi.Environment['GEMINI_CLI_HOME'] = (Join-Path $data 'gemini-cli')
    $psi.Environment['USERPROFILE'] = $Tool.Home
    $psi.Environment['HOME'] = $Tool.Home
    $psi.Environment['APPDATA'] = (Join-Path $Tool.Root 'appdata')
    foreach ($k in 'CHATQ_CLAUDE', 'CHATQ_CODEX', 'CHATQ_ANTIGRAVITY', 'CHATQ_GH') { $psi.Environment[$k] = (Join-Path $Tool.Root 'none.exe') }
    if ($Env) { foreach ($k in $Env.Keys) { $psi.Environment[$k] = [string]$Env[$k] } }
    $p = [Diagnostics.Process]::Start($psi)
    $h = [pscustomobject]@{ Process = $p; Pid = $p.Id; Tool = $Tool; Sandbox = $Tool.Sandbox; Data = $data; Drive = (Join-Path $data 'drive'); UiFile = (Join-Path $data 'overlay-ui.json')
        HostLog = (Join-Path $data 'logs\overlay.log'); LogFile = (Join-Path $data 'logs\overlay-panel.log'); Exe = $Tool.Exe }
    $null = $script:SoakHosts.Add($h)
    $h
}

# the sandbox's own chatq-overlay processes (a host, its panel, a restarted host): those with the data path on their command line
function Get-SoakProcs {
    param($H)
    $mine = @()
    foreach ($w in @(Get-CimInstance Win32_Process -Filter "Name = 'chatq-overlay.exe'" -ErrorAction SilentlyContinue)) {
        if ($w.CommandLine -and $w.CommandLine.IndexOf($H.Data, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $mine += [int]$w.ProcessId }
    }
    $mine
}

function Add-SoakVerb {
    param($H, [string]$Verb)
    [IO.File]::AppendAllText((Join-Path $H.Data 'overlay-cmd'), ([DateTime]::UtcNow.ToString('o') + ' ' + $Verb + "`n"))
}

# stop: the host's own verb, then whatever of the sandbox's is left is ended
function Stop-SoakHost {
    param($H)
    if (-not $H) { return }
    try {
        if (@(Get-SoakProcs $H).Count) { Add-SoakVerb $H 'stop' }
        $t = [Diagnostics.Stopwatch]::StartNew()
        while ($t.ElapsedMilliseconds -lt 15000 -and @(Get-SoakProcs $H).Count) { Start-Sleep -Milliseconds 300 }
        foreach ($id in @(Get-SoakProcs $H)) { try { Stop-Process -Id $id -Force -ErrorAction Stop } catch { } }
    } catch { }
    $script:SoakHosts.Remove($H)
}

function Stop-SoakAll { foreach ($h in @($script:SoakHosts)) { Stop-SoakHost $h } }

# a drive line to the host's panel, taken (the file gone) then -SettleMs
function Send-SoakDrive {
    param([Parameter(Mandatory)]$H, [Parameter(Mandatory)]$Line, [int]$SettleMs = 500, [int]$TakenMs = 8000)
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ((Test-Path -LiteralPath $H.Drive) -and $t.ElapsedMilliseconds -lt $TakenMs) { Start-Sleep -Milliseconds 50 }
    $tmp = "$($H.Drive).tmp"
    [IO.File]::WriteAllText($tmp, ((@($Line) -join "`n") + "`n"))
    Move-Item -LiteralPath $tmp -Destination $H.Drive -Force
    $t.Restart()
    while ((Test-Path -LiteralPath $H.Drive) -and $t.ElapsedMilliseconds -lt $TakenMs) { Start-Sleep -Milliseconds 50 }
    $taken = -not (Test-Path -LiteralPath $H.Drive)
    Start-Sleep -Milliseconds $SettleMs
    $taken
}

# overlay-ui.json until the predicate holds (the host writes the snapshot itself)
function Wait-SoakUi {
    param($H, [scriptblock]$Predicate, [int]$Timeout = 20000)
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $u = Get-LiveUi $H
        if ($u) {
            $ok = $false
            try { $ok = [bool]($u | ForEach-Object { & $Predicate $_ } | Select-Object -Last 1) } catch { $ok = $false }
            if ($ok) { return $u }
        }
        if ($t.ElapsedMilliseconds -ge $Timeout) { return $null }
        Start-Sleep -Milliseconds 200
    }
}

# the host's process and its panel's: the host by the pid file, the panel from the panel log's start line
function Get-SoakPanelPid {
    param($H)
    $m = [regex]::Matches((Read-LiveFile $H.LogFile), 'start pid=(\d+)')
    if ($m.Count) { [int]$m[$m.Count - 1].Groups[1].Value } else { 0 }
}

function Get-SoakHostPid {
    param($H)
    $f = Join-Path $H.Data 'overlay.pid'
    if (Test-Path -LiteralPath $f) { try { [int]([IO.File]::ReadAllText($f).Trim()) } catch { 0 } } else { 0 }
}

# ---- cargo, for the decisions a fake clock makes ---------------------------------

# cargo test of the collector crate in a target dir of its own (never the launcher's or the
# live exe's); the result kept for the run. Returns @{ Code; Out; Ran }.
function Invoke-SoakCargo {
    param([string]$Key, [string[]]$CargoArgs, [string[]]$Filters = @())
    if ($script:CargoRun.ContainsKey($Key)) { return $script:CargoRun[$Key] }
    $root = $script:RepoRoot
    $target = Join-Path $root 'native\overlay\target\soak-test'
    $log = Join-Path $root "data\live\overlay-soak\cargo-$Key.log"
    New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null
    $all = @('test', '-p', 'chatq-overlay-collect', '--manifest-path', (Join-Path $root 'native\overlay\Cargo.toml'), '--config', (Join-Path $root 'native\.cargo\config.toml'), '--target-dir', $target, '-j', '4') + $CargoArgs
    if ($Filters.Count) { $all += @('--') + $Filters }
    $was = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $out = & cargo @all 2>&1 | ForEach-Object { "$_" }
        $code = $LASTEXITCODE
    } finally { $ErrorActionPreference = $was }
    [IO.File]::WriteAllText($log, (($out -join "`n") + "`n"))
    $r = @{ Code = $code; Out = ($out -join "`n"); Log = $log }
    $script:CargoRun[$Key] = $r
    $r
}

# the `test result: ok. N passed` lines of a cargo run, summed
function Get-SoakPassed {
    param([string]$Out)
    $n = 0; $bad = 0
    foreach ($m in [regex]::Matches($Out, 'test result: (\w+)\. (\d+) passed; (\d+) failed')) { $n += [int]$m.Groups[2].Value; $bad += [int]$m.Groups[3].Value }
    @{ Passed = $n; Failed = $bad }
}

# ---- scenarios ------------------------------------------------------------------

$sc = [ordered]@{}

# S23 item 14, on a driven panel: the trend of memory, handles, cycles over -Minutes.
$sc['overlay-cost-soak.1'] = @{ What = 'a driven panel over -Minutes (the trend of a short run, not the hour): private bytes, handles, GDI/USER objects and cycles stay flat; the 120 ms pointer check ran'; Run = {
        $id = 'overlay-cost-soak.1'
        $sb = New-LiveSandbox 'cost'
        $rows = @(1..12 | ForEach-Object { New-LiveRow -Title "soak $_" -Status idle -Project 'soak' })
        Write-LiveSnap $sb -Rows $rows -Config @{ characterSize = 100 }
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ disguise = $true }
        $cps0 = Get-SoakCps
        $hover = 'hover ' + $rows[2].key
        $null = Send-LiveDrive $ov $hover -SettleMs 300
        $samples = New-Object System.Collections.ArrayList
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $n = 0
        $first = Get-SoakSample $ov.Pid
        $null = $samples.Add([pscustomobject]@{ T = 0.0; S = $first })
        while ($clock.Elapsed.TotalMinutes -lt $Minutes -and -not $ov.Process.HasExited) {
            $n++
            # the stream as the host writes it: a said every 10 s, as panel-loopback's soak
            $ev = @()
            if ($n % 10 -eq 1) {
                $ev = @([ordered]@{ id = "S-$n"; at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); kind = 'said'; said = 'done'; text = "soak $n"; tone = 'dim'; ms = 4000; about = $rows[0].key })
            }
            Write-LiveSnap $sb -Events $ev
            if ($n % 5 -eq 0) {
                $s = Get-SoakSample $ov.Pid
                if ($s) { $null = $samples.Add([pscustomobject]@{ T = [Math]::Round($clock.Elapsed.TotalSeconds, 1); S = $s }) }
            }
            Start-Sleep -Milliseconds 1000
        }
        $cps1 = Get-SoakCps
        $up = -not $ov.Process.HasExited
        Check $id $up "the panel stayed up for $([Math]::Round($clock.Elapsed.TotalMinutes, 1)) min, $($samples.Count) samples"
        if ($samples.Count -lt 6) { Check $id $false "only $($samples.Count) samples"; return }
        $dur = $samples[$samples.Count - 1].T
        $baseT = [Math]::Min(30.0, $dur * 0.25)
        $base = $samples | Where-Object { $_.T -ge $baseT } | Select-Object -First 1
        $tail = @($samples | Select-Object -Last 3)
        $privBase = Get-SoakMean @($base.S)
        $privEnd = Get-SoakMean ($tail | ForEach-Object { $_.S })
        $grew = Get-SoakMb ($privEnd - $privBase)
        $max = Get-SoakMb (($samples | ForEach-Object { $_.S.Private } | Measure-Object -Maximum).Maximum)
        # the spike's gate (TESTING.md, "Overlay panel"): 6.8 MB
        Check $id ($grew -le 6.8) "private bytes: $(Get-SoakMb $privBase) MB at $($base.T) s, $(Get-SoakMb $privEnd) MB at the end (+$grew MB, gate 6.8), max $max MB"
        $hd = ($tail | ForEach-Object { $_.S.Handles } | Measure-Object -Average).Average - $base.S.Handles
        $gd = ($tail | ForEach-Object { $_.S.Gdi } | Measure-Object -Average).Average - $base.S.Gdi
        $us = ($tail | ForEach-Object { $_.S.User } | Measure-Object -Average).Average - $base.S.User
        Check $id ($hd -le 20 -and $gd -le 10 -and $us -le 10) "handles $($base.S.Handles) -> $($tail[-1].S.Handles) (+$([Math]::Round($hd, 1))), GDI $($base.S.Gdi) -> $($tail[-1].S.Gdi), USER $($base.S.User) -> $($tail[-1].S.User), threads $($base.S.Threads) -> $($tail[-1].S.Threads)"
        $cps = [Math]::Max($cps0, $cps1)
        $share = Get-SoakShare $base.S $samples[$samples.Count - 1].S $cps
        # TESTING.md "Overlay panel": the figure of 5.6% of a core, by cycles (a busy second's from the spin)
        Check $id ($share -le 5.6) "cycles: $share % of a core over $([Math]::Round($dur - $base.T, 0)) s (gate 5.6), a busy second $([Math]::Round($cps / 1e9, 2)) G cycles"
        # the pointer check: the minute's `ui 60s` line names the callers; the 120 ms timer's n is near 500 a minute
        $log = Read-LiveFile $ov.LogFile
        $lines = @([regex]::Matches($log, '(?m)^.*ui \d+s: busy.*$') | ForEach-Object { $_.Value })
        if ($dur -lt 70) {
            Hand $id 'the 120 ms pointer check''s per-minute figures are in the panel log''s ui 60s line: a -Minutes of 2 or more reads it'
        } else {
            $hit = $null
            foreach ($l in $lines) {
                foreach ($m in [regex]::Matches($l, '(\S+) n(\d+) sum (\d+) max ([\d.]+) gap (\d+)')) {
                    $cnt = [int]$m.Groups[2].Value; $gap = [int]$m.Groups[5].Value
                    if ($cnt -ge 350 -and $cnt -le 700 -and $gap -le 400) { $hit = "$($m.Groups[1].Value) n$cnt gap $gap sum $($m.Groups[3].Value) ms" }
                }
            }
            Check $id ([bool]$hit) "the 120 ms pointer check ran: $hit ($($lines.Count) minute lines; $($lines[0] -replace '\s+', ' '))"
        }
        $r = Stop-LiveOverlay $ov
        Check $id ($r.Exited -and -not $r.Killed) "stdin closed: the panel quit (exit $($r.ExitCode))"
        Hand $id 'no 429: it comes only from the live usage endpoint at the five-minute pace, which this sandbox (liveUsage off) never asks, so a grep of its logs would prove nothing - read overlay.log on a live panel. The hour is a -Minutes 60 run: the PASS lines above are the trend over -Minutes only'
    } }

# S56 step 2: the leak look's cost, on a real host, the setting changed with `reload`.
$sc['overlay-cost-soak.2'] = @{ What = 'a real host: cycles over -Minutes with leakGB 0, then the leak look on - no per-minute step'; Run = {
        $id = 'overlay-cost-soak.2'
        $exe = Get-LiveOverlayExe -Exe $script:Exe
        $tool = New-SoakTool 'leakcost' $exe @{ leakGB = 0 }
        $h = $null
        try {
            $h = Start-SoakHost $tool -State @{ disguise = $true }
            $u = Wait-SoakUi $h { param($u) $u.drawn } 30000
            Check $id ([bool]$u) 'the host is up and its panel drew'
            if (-not $u) { return }
            $panelPid = Get-SoakPanelPid $h
            Start-Sleep -Seconds 20
            $cps0 = Get-SoakCps
            $half = [Math]::Max(0.5, $Minutes / 2) * 60
            $runPhase = {
                param([double]$Secs)
                $ss = New-Object System.Collections.ArrayList
                $t = [Diagnostics.Stopwatch]::StartNew()
                $null = $ss.Add([pscustomobject]@{ H = (Get-SoakSample $h.Pid); P = (Get-SoakSample $panelPid) })
                while ($t.Elapsed.TotalSeconds -lt $Secs) {
                    Start-Sleep -Seconds 5
                    $null = $ss.Add([pscustomobject]@{ H = (Get-SoakSample $h.Pid); P = (Get-SoakSample $panelPid) })
                }
                , $ss
            }
            $a = & $runPhase $half
            Set-SoakOverlayConfig $tool @{ leakGB = 0.5 }
            Add-SoakVerb $h 'reload'
            Start-Sleep -Seconds 3
            $b = & $runPhase $half
            $cps1 = Get-SoakCps
            $cps = [Math]::Max($cps0, $cps1)
            $pairs = {
                param($ss)
                $first = $ss[0]; $last = $ss[$ss.Count - 1]
                @{ Host = (Get-SoakShare $first.H $last.H $cps); Panel = (Get-SoakShare $first.P $last.P $cps) }
            }
            $sa = & $pairs $a
            $sb2 = & $pairs $b
            $totA = $sa.Host + $sa.Panel
            $totB = $sb2.Host + $sb2.Panel
            # the worst 5 s window of each half, host and panel together
            $worst = {
                param($ss)
                $w = 0.0
                for ($i = 1; $i -lt $ss.Count; $i++) {
                    $x = (Get-SoakShare $ss[$i - 1].H $ss[$i].H $cps) + (Get-SoakShare $ss[$i - 1].P $ss[$i].P $cps)
                    if ($x -gt $w) { $w = $x }
                }
                [Math]::Round($w, 2)
            }
            $wa = & $worst $a
            $wb = & $worst $b
            # leakGB 0.5 on: one more walk of the process list a minute. No step a minute that shows: the mean within a
            # half percent of a core of leakGB 0's, and no 5 s window much worse than the worst of the half without it
            Check $id (($totB - $totA) -le 0.5) "cycles, host+panel: leakGB 0 $totA % of a core (host $($sa.Host), panel $($sa.Panel)), leakGB 0.5 $totB % (host $($sb2.Host), panel $($sb2.Panel)) over $([Math]::Round($half, 0)) s each"
            Check $id ($wb -le ($wa + 3.0)) "the worst 5 s window: $wa % without the look, $wb % with it (a walk a minute adds nothing a person would see)"
            $log = Read-LiveFile $h.HostLog
            Check $id ($log -notmatch 'leak.*(failed|cannot)') 'overlay.log has no leak-look failure'
            Hand $id 'the full length is a -Minutes 10 run (5 minutes each way); the panel showing no step is read in Task Manager'
        } finally { Stop-SoakHost $h }
    } }

# 0.11.41 motion on Character view: Animation effects off, idle CPU, the toggle.
$sc['overlay-cost-soak.3'] = @{ What = 'Character view with Animations off: no boot-in, idle CPU low after 10 s (no endless loop), a menu toggle leaves the stage window and rows; on, it boots in from dark'; Run = {
        $id = 'overlay-cost-soak.3'
        $stageOf = {
            param($ov)
            $u = Get-LiveUi $ov
            $at = @($u.drawn.pos[0])
            @(Get-LiveWindows $ov -Visible | Where-Object { $_.X -eq $at[0] -and $_.Y -eq $at[1] } | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1)
        }
        $run = {
            param([string]$Name, [string]$Anim)
            $sb = New-LiveSandbox $Name
            $rows = @((New-LiveRow -Title 'motion busy' -Status busy -Project 'alpha' -Prompt 'building'), (New-LiveRow -Title 'motion idle' -Status idle -Project 'beta'), (New-LiveRow -Title 'motion waiting' -Status waiting -Project 'gamma'))
            Write-LiveSnap $sb -Rows $rows -Config @{ characterSize = 100; animations = $Anim }
            # Character view from the first frame, so the boot-in is the first thing it does
            $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ disguise = $false } -SettleMs 50
            $ov
        }
        # how bright the stage window is: the boot-in fades the character in from black, so a frame
        # caught in it is darker than the same stage at rest (PrintWindow's transparent areas are black)
        $bright = {
            param($bm)
            $st = Get-LivePixelStats $bm
            [Math]::Round(($st.MeanR + $st.MeanG + $st.MeanB) / 3, 2)
        }
        # the boot-in on demand: hide the HUD and show it again (App::sync_shown's boot_start, "the HUD flickers in"),
        # the first frame taken as soon as it is shown. Returns the rest brightness and the first frames' after it.
        $bootIn = {
            param($ov, [string]$Tag, [switch]$Expect)
            # past the startup loading screen (at least 2.4 s with Animations on) and the first boot-in
            Wait-LiveMs $ov 4000
            $rest = @()
            for ($i = 0; $i -lt 4; $i++) {
                $w = & $stageOf $ov
                $bm = Save-LiveCapture $w[0].Hwnd (Join-Path $ov.Sandbox.Shots "$Tag-rest$i.png")
                $rest += (& $bright $bm); $bm.Dispose()
                Wait-LiveMs $ov 700
            }
            # the host's hide and show commands (the snapshot's commands[]), each taken once by id. The boot-in is a
            # transient and a loaded PC can land the first capture after it: where the caller expects a dark frame
            # ($Expect), the hide and show go again (up to 4 tries) until one is caught; with none expected, one try
            $away = $false
            $first = @()
            $cmdId = 9100
            for ($try = 0; $try -lt $(if ($Expect) { 4 } else { 1 }); $try++) {
                $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
                Write-LiveSnap $ov.Sandbox -Commands @(@{ id = (++$cmdId); at = $now; verb = 'hide' })
                $null = Wait-LiveUi $ov { param($u) $u.drawn.hidden } -Timeout 5000
                Wait-LiveMs $ov 1500
                $away = (Get-LiveUi $ov).drawn.hidden
                $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
                Write-LiveSnap $ov.Sandbox -Commands @(@{ id = (++$cmdId); at = $now; verb = 'show' })
                $t0 = [Diagnostics.Stopwatch]::StartNew()
                while ((Get-LiveUi $ov).drawn.hidden -and $t0.ElapsedMilliseconds -lt 3000) { Start-Sleep -Milliseconds 10 }
                $first = @()
                for ($i = 0; $i -lt 3; $i++) {
                    $w = & $stageOf $ov
                    if ($w) {
                        $bm = Save-LiveCapture $w[0].Hwnd (Join-Path $ov.Sandbox.Shots "$Tag-shown$try-$i.png")
                        $first += (& $bright $bm); $bm.Dispose()
                    }
                }
                Wait-LiveMs $ov 1500
                if ($Expect -and $first.Count -ge 2 -and (($first | Measure-Object -Minimum).Minimum -lt 0.9 * (($rest | Measure-Object -Average).Average))) { break }
            }
            @{ Rest = $rest; Away = $away; First = $first; Tries = $try + 1 }
        }
        # off
        $ov = & $run 'motion-off' 'off'
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.hud -and -not $u.drawn.collapsed) 'Character view, the HUD shown, Animations off'
        $r = & $bootIn $ov 'off'
        $restMean = ($r.Rest | Measure-Object -Average).Average
        $low = ($r.First | Measure-Object -Minimum).Minimum
        Check $id ($r.Away -eq $true -and $r.First.Count -ge 2 -and $low -ge 0.85 * $restMean) "Animations off: the HUD hidden, then shown - no boot-in: the first frames' brightness $($r.First -join ', ') against its rest $([Math]::Round($restMean, 2)) (a boot-in starts from black)"
        # idle CPU after 10 s: the least of three 5 s windows (a burst of another job in one window does not fail it;
        # a loop that never stops, the regression, shows in all three)
        Wait-LiveMs $ov 6000
        $cps0 = Get-SoakCps
        $wins = @()
        for ($w = 0; $w -lt 3; $w++) {
            $s0 = Get-SoakSample $ov.Pid
            Wait-LiveMs $ov 5000
            $s1 = Get-SoakSample $ov.Pid
            $wins += (Get-SoakShare $s0 $s1 ([Math]::Max($cps0, (Get-SoakCps))))
        }
        $cps = [Math]::Max($cps0, (Get-SoakCps))
        $idle = ($wins | Measure-Object -Minimum).Minimum
        # Task Manager's 0 is a rounding: by cycles the floor is the 1 s snapshot pass the kit refreshes (about 3 % measured)
        Check $id ($idle -le 4.5) "idle CPU with Animations off, 10+ s after it settled: least of three 5 s windows $idle % of a core by cycles ($($wins -join ', '); gate 4.5, the 1 Hz snapshot pass is its floor)"
        # a toggle: the menu's Cut-off chats (Auto), twice; the stage as it was: the same window at the same place and size, the same rows
        $rowsBefore = (Get-LiveUi $ov).drawn.rows
        $stageBefore = @(& $stageOf $ov)
        $null = Send-LiveDrive $ov 'menu cut:leave' -SettleMs 600
        $null = Send-LiveDrive $ov 'menu cut:continue' -SettleMs 1200
        $logt = Read-LiveFile $ov.LogFile
        $took = ([regex]::Matches($logt, 'ui: menu cut-pick')).Count
        $ua = Get-LiveUi $ov
        $stageAfter = @(& $stageOf $ov)
        $sameStage = $stageBefore.Count -eq 1 -and $stageAfter.Count -eq 1 -and $stageBefore[0].X -eq $stageAfter[0].X -and $stageBefore[0].Y -eq $stageAfter[0].Y -and $stageBefore[0].W -eq $stageAfter[0].W -and $stageBefore[0].H -eq $stageAfter[0].H
        # a toggle that restarted the boot-in would darken the stage: wait until a frame is as bright as the rest again
        $afterB = @()
        $tb = [Diagnostics.Stopwatch]::StartNew()
        do {
            $wb = & $stageOf $ov
            if ($wb) { $bm = Save-LiveCapture $wb[0].Hwnd (Join-Path $ov.Sandbox.Shots 'off-after-toggle.png'); $afterB += (& $bright $bm); $bm.Dispose() }
            if (-not ($afterB.Count -and $afterB[-1] -ge 0.85 * $restMean)) { Wait-LiveMs $ov 500 }
        } while (-not ($afterB.Count -and $afterB[-1] -ge 0.85 * $restMean) -and $tb.ElapsedMilliseconds -lt 8000)
        $brightAfter = if ($afterB.Count) { $afterB[-1] } else { 0 }
        Check $id ($took -ge 2 -and $sameStage -and $brightAfter -ge 0.85 * $restMean -and (ConvertTo-Json $rowsBefore -Compress) -eq (ConvertTo-Json $ua.drawn.rows -Compress) -and $ua.drawn.hud) "the menu's Cut-off toggle taken twice ($took picks): the stage window kept its place and size ($(if ($stageAfter.Count) { "$($stageAfter[0].X),$($stageAfter[0].Y) $($stageAfter[0].W)x$($stageAfter[0].H)" })), as bright as at rest ($brightAfter against $([Math]::Round($restMean, 2))), the rows and the HUD as they were (a glitch's jitter is not read: HAND)"
        $null = Stop-LiveOverlay $ov
        # on: the control - the same hide and show boots in; idle, with its loops
        $ov = & $run 'motion-on' 'on'
        $r = & $bootIn $ov 'on' -Expect
        $restMean = ($r.Rest | Measure-Object -Average).Average
        $low = ($r.First | Measure-Object -Minimum).Minimum
        Check $id ($r.Away -eq $true -and $r.First.Count -ge 2 -and $low -lt 0.9 * $restMean) "the control, Animations on: the same show boots in from dark: the first frames' brightness $($r.First -join ', ') against its rest $([Math]::Round($restMean, 2)) (caught on try $($r.Tries) of 4)"
        Wait-LiveMs $ov 4000
        $s0 = Get-SoakSample $ov.Pid
        Wait-LiveMs $ov 10000
        $s1 = Get-SoakSample $ov.Pid
        $on = Get-SoakShare $s0 $s1 $cps
        Check $id ($on -le 5.6) "idle CPU with Animations on: $on % of a core (gate the cost section's 5.6); off was $idle %"
        $null = Stop-LiveOverlay $ov
        Hand $id 'frames equal over time with Animations off, and unequal with them on, is not asserted: the character''s own blink and breathing keep going with Animations off, so only the boot-in brightness and the idle CPU gate (a loop that never stops) are read; the native panel has no menu Mute toggle (the chatter is the Lines setting, a scene/config switch): the Cut-off (Auto) toggle is driven in its place and shown to move no stage window and change no row; that no glitch plays after it is not read from a frame; the decode and the glitch (a row finishing: the character splits and jitters) and the character''s own blink and breathing, which Animations off leaves going, are judged by eye; Windows'' own Animation effects switch (Animations = windows) is a person''s'
    } }

# S23 item 19, on a real host: the loader's version changes (a git pull), the host waits while the panel has a popup open, then restarts.
$sc['overlay-self-restart.1'] = @{ What = 'a real host: the loader on disk names a new version - held while the panel has a menu open, then restarted on it, the panel back in the same place'; Run = {
        $id = 'overlay-self-restart.1'
        $exe = Get-LiveOverlayExe -Exe $script:Exe
        $tool = New-SoakTool 'restart' $exe @{} -Restart
        $h = $null
        try {
            $h = Start-SoakHost $tool -State @{ disguise = $true }
            $u = Wait-SoakUi $h { param($u) $u.drawn -and $u.drawn.shown } 30000
            Check $id ([bool]$u) "the host (pid $($h.Pid)) and its panel are up, version $($tool.ExeVersion)"
            if (-not $u) { return }
            $pos0 = @($u.drawn.pos[0])
            $hostPid0 = Get-SoakHostPid $h
            $panelPid0 = Get-SoakPanelPid $h
            # a menu open: a popup, which the panel counts as under way
            $null = Send-SoakDrive $h 'menu-open' -SettleMs 600
            $uw = Wait-SoakUi $h { param($u) $u.underWay -and $u.drawn.menu.open } 10000
            Check $id ([bool]$uw) 'a menu open: overlay-ui.json says underWay'
            # the restart is the exe's own launcher starting bin\<the loader's version>: a copy staged there
            $new = Join-Path $tool.Root 'bin\9.9.9\x86_64-pc-windows-msvc\chatq-overlay.exe'
            New-Item -ItemType Directory -Force (Split-Path $new) | Out-Null
            Copy-Item -LiteralPath $exe -Destination $new
            $t0 = [Diagnostics.Stopwatch]::StartNew()
            # the code changes on disk: a git pull moves the loader's version line, the one thing the host reads
            # (VersionLook in host/life.rs: it looks at the loader's $script:ChatVersion once a minute), so the stub
            # loader's version line is the file the step's "change a file under src" changes
            Set-SoakLoaderVersion $tool '9.9.9'
            $hold = Wait-LiveLog $h.HostLog 'the code on disk is 9\.9\.9 - waiting: the panel under way' -Timeout 100000
            $holdSecs = [Math]::Round($t0.Elapsed.TotalSeconds, 0)
            # "within about a minute": its look is every 60 s, so the line is due within 60 s plus the look's own slack
            Check $id ([bool]$hold -and $holdSecs -le 90) "held while it is under way: '$($hold.Value)' after $holdSecs s (the host looks every 60 s; gate 90)"
            Start-Sleep -Seconds 8
            $log = Read-LiveFile $h.HostLog
            $stillUp = (-not $h.Process.HasExited) -and ($log -notmatch 'restarting on it')
            Check $id $stillUp 'while the menu stays open: the host is still the same one and has not restarted'
            # menu shut: nothing under way, the restart comes
            $menuLive = Wait-SoakUi $h { param($u) $u.drawn.menu.open } 3000
            if (-not $menuLive) { Add-SoakVerb $h 'noop' }
            $null = Send-SoakDrive $h 'menu-close' -SettleMs 200
            $go = Wait-LiveLog $h.HostLog 'the code on disk is 9\.9\.9 - restarting on it' -Timeout 60000
            Check $id ([bool]$go) "the menu shut, the host says '$($go.Value)'"
            $stopped = Wait-LiveLog $h.HostLog "overlay $hostPid0 stopped \(restart\)" -Timeout 30000
            Check $id ([bool]$stopped) "the old host ended in order: overlay $hostPid0 stopped (restart)"
            # the new host: another pid, the panel drawn again, where it was
            $t = [Diagnostics.Stopwatch]::StartNew()
            $newPid = 0
            while ($t.ElapsedMilliseconds -lt 40000) {
                $newPid = Get-SoakHostPid $h
                if ($newPid -and $newPid -ne $hostPid0) { break }
                Start-Sleep -Milliseconds 300
            }
            # the copy says the old version: put the loader back before it looks, or it restarts again
            Set-SoakLoaderVersion $tool $tool.ExeVersion
            $path = if ($newPid) { (Get-Process -Id $newPid -ErrorAction SilentlyContinue).Path } else { '' }
            Check $id ($path -eq $new) "the exe's own launcher started the exe of the loader's version: $path"
            Check $id ($newPid -and $newPid -ne $hostPid0) "a new host is running: pid $newPid (was $hostPid0)"
            $u2 = Wait-SoakUi $h { param($u) $u.drawn -and $u.drawn.shown -and $u.at -gt 0 -and (Get-SoakPanelPid $h) -ne 0 -and (Get-SoakPanelPid $h) -ne $panelPid0 } 40000
            $pos1 = if ($u2) { @($u2.drawn.pos[0]) } else { @() }
            Check $id ($u2 -and $pos1[0] -eq $pos0[0] -and $pos1[1] -eq $pos0[1]) "the panel is back (pid $(Get-SoakPanelPid $h), was $panelPid0) at $($pos1 -join ',') - it was at $($pos0 -join ',')"
            Check $id (-not (Test-Path -LiteralPath (Join-Path $tool.Root 'relaunched.txt'))) 'no PowerShell launcher ran'
            Hand $id 'a real git pull or a changed file under the tool folder''s src (only the loader''s version line is read, which this stub changes); a slider or an edge held, or the console open, are the same wait (one list of what is under way, covered by the life.rs and host/mod.rs tests, memory-restart.1 runs them); the 10 minute bound (restarting anyway) is the same tests'' fake clock - only a real 10 minutes shows it live'
        } finally { Stop-SoakHost $h }
    } }

# A restart onto a staged version: the old host's own launcher starts that exe.
$sc['overlay-self-restart.2'] = @{ What = 'a real host: the new version''s exe staged under bin - restarted on it by the exe''s own launcher, no PowerShell'; Run = {
        $id = 'overlay-self-restart.2'
        $exe = Get-LiveOverlayExe -Exe $script:Exe
        $tool = New-SoakTool 'restart-staged' $exe @{} -Restart
        $new = Join-Path $tool.Root 'bin\9.9.9\x86_64-pc-windows-msvc\chatq-overlay.exe'
        New-Item -ItemType Directory -Force (Split-Path $new) | Out-Null
        Copy-Item -LiteralPath $exe -Destination $new
        $h = $null
        try {
            $h = Start-SoakHost $tool -State @{ disguise = $true }
            $u = Wait-SoakUi $h { param($u) $u.drawn -and $u.drawn.shown } 30000
            Check $id ([bool]$u) "the host (pid $($h.Pid)) and its panel are up"
            if (-not $u) { return }
            $hostPid0 = Get-SoakHostPid $h
            Set-SoakLoaderVersion $tool '9.9.9'
            $go = Wait-LiveLog $h.HostLog 'the code on disk is 9\.9\.9 - restarting on it' -Timeout 120000
            Check $id ([bool]$go) 'the host restarts on the new version'
            $t = [Diagnostics.Stopwatch]::StartNew()
            $newPid = 0
            while ($t.ElapsedMilliseconds -lt 40000) {
                $newPid = Get-SoakHostPid $h
                if ($newPid -and $newPid -ne $hostPid0) { break }
                Start-Sleep -Milliseconds 300
            }
            # the copy says the old version: put the loader back before it looks, or it restarts again
            Set-SoakLoaderVersion $tool $tool.ExeVersion
            $path = if ($newPid) { (Get-Process -Id $newPid -ErrorAction SilentlyContinue).Path } else { '' }
            Check $id ($newPid -and $newPid -ne $hostPid0 -and $path -eq $new) "the new host (pid $newPid) is the staged exe: $path"
            Check $id (-not (Test-Path -LiteralPath (Join-Path $tool.Root 'relaunched.txt'))) 'no PowerShell launcher ran'
        } finally { Stop-SoakHost $h }
    } }

# S56 step 1: the real listing, the panel's marker, the balloon; long: the real host and a real grower.
$sc['overlay-leak-detector.1'] = @{ What = 'a real process grows and the real listing says so by its own pid; the panel shows the LEAK marker, its card, the balloon, then the marker gone; -Minutes 13: the real host finds it'; Run = {
        $id = 'overlay-leak-detector.1'
        $exe = Get-LiveOverlayExe -Exe $script:Exe
        # (a) Windows' real process listing, as the collector walks it (--sums), over a real process taking 100 MB
        $flag = Join-Path $script:RepoRoot 'data\live\overlay-soak\grow.flag'
        New-Item -ItemType Directory -Force (Split-Path $flag) | Out-Null
        if (Test-Path -LiteralPath $flag) { Remove-Item -LiteralPath $flag -Force }
        $cmd = '$f = ''' + (ConvertTo-SoakQuoted $flag) + '''; while (-not (Test-Path -LiteralPath $f)) { Start-Sleep -Milliseconds 200 }; $b = New-Object byte[] (100MB); for ($i = 0; $i -lt $b.Length; $i += 4096) { $b[$i] = 1 }; Start-Sleep -Seconds 40'
        $psi = [Diagnostics.ProcessStartInfo]::new('powershell.exe', '-NoProfile -NonInteractive -Command "' + $cmd.Replace('"', '\"') + '"')
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $grower = [Diagnostics.Process]::Start($psi)
        try {
            Start-Sleep -Seconds 3
            $w0 = (Get-SoakSums $exe)[$grower.Id]
            Set-Content -LiteralPath $flag -Value 'go'
            Start-Sleep -Seconds 5
            $sums1 = Get-SoakSums $exe
            $w1 = $sums1[$grower.Id]
            $grew = if ($w0 -and $w1) { Get-SoakMb ([double]$w1.bytes - [double]$w0.bytes) } else { 0 }
            Check $id ($w0 -and $w1 -and $grew -ge 80 -and $w1.name -ieq 'powershell') "the collector's own walk (chatq-overlay --sums) names the grower: pid $($grower.Id) '$($w1.name)' $(Get-SoakMb $w0.bytes) MB -> $(Get-SoakMb $w1.bytes) MB (+$grew)"
        } finally {
            try { if (-not $grower.HasExited) { $grower.Kill() } } catch { }
            if (Test-Path -LiteralPath $flag) { Remove-Item -LiteralPath $flag -Force }
        }
        # (b) the panel: the snapshot the host writes once a program leaks, then not
        $sb = New-LiveSandbox 'leak'
        $rows = @((New-LiveRow -Title 'leak busy' -Status busy), (New-LiveRow -Title 'leak idle'))
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ disguise = $false }
        $u = Get-LiveUi $ov
        Check $id ((@($u.drawn.gauges) -notcontains 'notice:leak:0')) 'Character view, nothing growing: no LEAK marker'
        $leak = @{ name = 'powershell'; grewGB = 0.6; nowGB = 0.7; pid = 4242; minutes = 10 }
        $note = @{ kind = 'leak'; tone = 'warn'; text = 'powershell grew 0.6 GB in 10 min, now 0.7 GB (pid 4242) - it may be leaking' }
        Write-LiveSnap $sb -Header @{ memoryPct = 60; leaks = @($leak); notes = @($note) }
        $u = Wait-LiveUi $ov { param($u) @($u.drawn.gauges) -contains 'notice:leak:0' } -Timeout 6000
        Check $id ([bool]$u) 'a header the script wrote (leaks[]) is drawn: the memory box (the marker) is up, key notice:leak:0 (the panel''s draw; the host producing it is the -Minutes 13 part)'
        $null = Send-LiveDrive $ov 'hover notice:leak:0' -SettleMs 600
        $u = Wait-LiveUi $ov { param($u) $u.drawn.card -eq 'notice:leak:0' } -Timeout 8000
        if (-not $u) { $u = Get-LiveUi $ov }
        Check $id ($u.drawn.card -eq 'notice:leak:0') "hovering it asks for its card: drawn.card $($u.drawn.card)"
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 400
        # the balloon is shown in Panel view only; the host sends one event for the leak
        $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
        $ev = [ordered]@{ id = 'leak-1'; at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); kind = 'balloon'; title = 'Mk.5 - a program keeps growing'; text = $note.text; icon = 'Warning'; ms = 10000; click = 'leak' }
        Write-LiveSnap $sb -Events @($ev)
        $m = Wait-LiveLog $ov.LogFile 'ui: balloon leak' -Timeout 6000 -Overlay $ov
        Check $id ([bool]$m) 'the panel takes the balloon event the script wrote: the panel log has ui: balloon leak'
        Wait-LiveMs $ov 4000
        $n = ([regex]::Matches((Read-LiveFile $ov.LogFile), 'ui: balloon leak')).Count
        Check $id ($n -eq 1) "one balloon, the event seen once ($n)"
        # stopped: the host's next look has no leak, and the marker goes
        Write-LiveSnap $sb -Header @{ leaks = @(); notes = @() } -Events @()
        $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
        $u = Wait-LiveUi $ov { param($u) $u.drawn.hud -and @($u.drawn.gauges) -notcontains 'notice:leak:0' } -Timeout 6000
        Check $id ([bool]$u) 'the program stopped: the marker is gone'
        $null = Stop-LiveOverlay $ov
        # (c) the real host and a real grower, 12 minutes: -Minutes 13 or more
        if ($Minutes -lt 13) {
            Hand $id 'run with -Minutes 13: a real host (leakGB 0.5) and a real PowerShell taking 100 MB a minute, the leak found after about 12 minutes - overlay.log line, the marker, one balloon, the marker gone after it stops (the 30 minutes without a repeat is the vectors'' fake clock: native/vectors/overlay-memory.json)'
            return
        }
        $tool = New-SoakTool 'leakreal' $exe @{ leakGB = 0.5 }
        $h = $null
        $g2 = $null
        try {
            $grow = '$all = @(); while ($true) { $b = New-Object byte[] (100MB); for ($i = 0; $i -lt $b.Length; $i += 4096) { $b[$i] = 1 }; $all += , $b; Start-Sleep -Seconds 60 }'
            $psi2 = [Diagnostics.ProcessStartInfo]::new('powershell.exe', '-NoProfile -NonInteractive -Command "' + $grow.Replace('"', '\"') + '"')
            $psi2.UseShellExecute = $false
            $psi2.CreateNoWindow = $true
            $g2 = [Diagnostics.Process]::Start($psi2)
            $h = Start-SoakHost $tool -State @{ disguise = $true }
            $u = Wait-SoakUi $h { param($u) $u.drawn } 30000
            Check $id ([bool]$u) "the real host is up; the grower is pid $($g2.Id)"
            $t = [Diagnostics.Stopwatch]::StartNew()
            $m = Wait-LiveLog $h.HostLog "powershell grew [\d.]+ GB in \d+ min, now [\d.]+ GB \(pid (\d+)\) - it may be leaking" -Timeout (([int]$Minutes + 2) * 60000)
            Check $id ([bool]$m) "overlay.log names the leak after $([Math]::Round($t.Elapsed.TotalMinutes, 1)) min: $($m.Value)"
            if ($m) {
                $lpid = [int]$m.Groups[1].Value
                Check $id ($lpid -eq $g2.Id -and $lpid -ne $h.Pid -and $lpid -ne (Get-SoakPanelPid $h)) "the pid is the grower's own ($lpid), not the host's ($($h.Pid)) or the panel's"
                $null = Send-SoakDrive $h 'menu character-view' -SettleMs 2500
                $u = Wait-SoakUi $h { param($u) @($u.drawn.gauges) -contains 'notice:leak:0' } 10000
                Check $id ([bool]$u) 'the memory box is up on the panel'
                $balloons = ([regex]::Matches((Read-LiveFile $h.LogFile), 'ui: balloon leak')).Count
                Check $id ($balloons -le 1) "at most one balloon (Character view drops it, Panel view shows it): $balloons"
                Start-Sleep -Seconds 120
                $again = ([regex]::Matches((Read-LiveFile $h.HostLog), 'it may be leaking')).Count
                Check $id ($again -eq 1) "not said again in the two minutes after ($again lines)"
                try { $g2.Kill() } catch { }
                $gone = Wait-SoakUi $h { param($u) @($u.drawn.gauges) -notcontains 'notice:leak:0' } 150000
                Check $id ([bool]$gone) 'the grower stopped: the marker is gone within 2.5 minutes (the step allows 10)'
            }
        } finally {
            try { if ($g2 -and -not $g2.HasExited) { $g2.Kill() } } catch { }
            Stop-SoakHost $h
        }
    } }

# S56 step 3: the memory restart decision and its deferral - the fake clock's tests, run.
$sc['overlay-memory-restart.1'] = @{ What = 'the memory restart: the decision and the wait while something is under way (cargo, the fake clock); the restart itself is overlay-self-restart.1'; Run = {
        $id = 'overlay-memory-restart.1'
        if ($NoCargo) { Hand $id 'cargo skipped (-NoCargo)'; return }
        $r = Invoke-SoakCargo 'memory' @('--lib', '--test', 'memory') @('host::due', 'host::life', 'restart::', 'leaks::', 'a_memory_restart', 'restart_mb', 'a_new_version', 'overlay_memory_vectors')
        $p = Get-SoakPassed $r.Out
        Check $id ($r.Code -eq 0 -and $p.Passed -ge 10 -and $p.Failed -eq 0) "cargo test (memory, restart, version, leaks): $($p.Passed) passed, $($p.Failed) failed, exit $($r.Code) - log $($r.Log)"
        foreach ($name in 'a_memory_restart_is_said_ends_clean_and_starts_the_next_through_the_launcher', 'a_memory_restart_waits_while_the_panel_says_something_is_under_way', 'a_memory_restart_held_past_its_bound_is_taken_anyway', 'restart_mb_in_config_json_holds_the_rust_host_to_it', 'it_looks_3_minutes_in_then_every_5_and_is_due_at_the_first_look_past_the_hour') {
            Check $id ($r.Out -match [regex]::Escape($name) + ' \.\.\. ok') $name
        }
        Hand $id 'a real hour of heap behaviour: the decision needs a run over 60 minutes and 50 MB over where it settled at 30 minutes; the host looks 3 minutes in and every 5 after, and has no clock seam, so only a real hour (the host left up, restartMB at or under the log''s figure) shows it live. The restart it ends in is overlay-self-restart.1'
    } }

# Smoother animations (1.1.8): Character view with quests and the say box, views switched.
$sc['overlay-perf.1'] = @{ What = 'Character view with quests and the say box over -Minutes, Panel/Character switched, animations on then off: no ui slow lines at rest, the busy share low'; Run = {
        $id = 'overlay-perf.1'
        $sb = New-LiveSandbox 'perf'
        $rows = @((New-LiveRow -Title 'perf busy one' -Status busy -Project 'alpha' -Prompt 'building the thing'), (New-LiveRow -Title 'perf busy two' -Status busy -Project 'beta' -Prompt 'testing'),
            (New-LiveRow -Title 'perf waiting' -Status waiting -Project 'gamma'), (New-LiveRow -Title 'perf idle' -Status idle -Project 'delta'), (New-LiveRow -Title 'perf cut off' -Status cutoff -Project 'eps'))
        Write-LiveSnap $sb -Rows $rows -Config @{ characterSize = 100; animations = 'on' }
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ disguise = $false } -SceneSeam
        $null = Send-LiveScene $ov ('say ' + (ConvertTo-Json @{ name = 'Perf'; text = 'a long enough line of speech to keep the box up while the quests loop'; replies = @(@{ id = 'a'; label = 'Go on'; primary = $true }, @{ id = 'b'; label = 'Later' }) } -Compress -Depth 5))
        Wait-LiveMs $ov 1500
        $u = Wait-LiveUi $ov { param($u) $u.drawn.say -and $u.drawn.say.key } -Timeout 10000
        if (-not $u) { $u = Get-LiveUi $ov }
        $startWall = Get-Date
        $moves = New-Object System.Collections.ArrayList
        Check $id ([bool]($u.drawn.hud -and @($u.drawn.quests).Count -ge 3)) "Character view with $(@($u.drawn.quests).Count) quests on show"
        Check $id ([bool]($u.drawn.say -and $u.drawn.say.key -and "$($u.drawn.say.key)" -ne '')) "the say box is up: $($u.drawn.say.key)"
        $secs = [Math]::Max(60.0, $Minutes * 60)
        $half = $secs / 2
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $animOff = $false
        $switches = 0
        $nextSwitch = 25
        $flip = 0
        $swFrames = @()
        $cps = Get-SoakCps
        $m0 = Get-SoakMachine
        $s0 = Get-SoakSample $ov.Pid
        # the machine's busy share per stretch of the run (wall start, wall end, %), so a slow line is judged only where the machine was quiet
        $stretches = New-Object System.Collections.ArrayList
        $mPrev = $m0
        $mPrevAt = Get-Date
        while ($clock.Elapsed.TotalSeconds -lt $secs -and -not $ov.Process.HasExited) {
            $mNow = Get-SoakMachine
            $nowAt = Get-Date
            if (($nowAt - $mPrevAt).TotalSeconds -ge 0.5) {
                $null = $stretches.Add([pscustomobject]@{ From = $mPrevAt; To = $nowAt; Busy = (Get-SoakMachineBusy $mPrev $mNow) })
                $mPrev = $mNow; $mPrevAt = $nowAt
            }
            if (-not $animOff -and $clock.Elapsed.TotalSeconds -ge $half) {
                $null = $moves.Add((Get-Date))
                $null = Send-LiveDrive $ov 'menu anim:off' -SettleMs 800
                $animOff = $true
            }
            if ($clock.Elapsed.TotalSeconds -ge $nextSwitch) {
                $nextSwitch += 25
                $verb = if ($switches % 2 -eq 0) { 'menu panel-view' } else { 'menu character-view' }
                $null = $moves.Add((Get-Date))
                $null = Send-LiveDrive $ov $verb -SettleMs 2500
                $switches++
                $u = Get-LiveUi $ov
                $swFrames += "$verb->hud=$($u.drawn.hud)"
                $nextSwitch = [Math]::Max($nextSwitch, $clock.Elapsed.TotalSeconds + 20)
                continue
            }
            # a row's turn ends now and then: the event glitch and the quest's change
            if ([int]$clock.Elapsed.TotalSeconds % 20 -eq 10 -and $flip -ne [int]$clock.Elapsed.TotalSeconds) {
                $flip = [int]$clock.Elapsed.TotalSeconds
                $rows[0].status = if ($rows[0].status -eq 'busy') { 'idle' } else { 'busy' }
                Write-LiveSnap $sb -Rows $rows
            }
            Wait-LiveMs $ov 1000 -ErrorAction SilentlyContinue
        }
        $s1 = Get-SoakSample $ov.Pid
        $machine = Get-SoakMachineBusy $m0 (Get-SoakMachine)
        Check $id (-not $ov.Process.HasExited) "the panel stayed up through $([Math]::Round($clock.Elapsed.TotalSeconds, 0)) s and $switches view switches ($($swFrames -join '; '))"
        $share = Get-SoakShare $s0 $s1 ([Math]::Max($cps, (Get-SoakCps)))
        $log = Read-LiveFile $ov.LogFile
        # the log: every line, by the second it came at since the panel started
        # a line is `<secs>s <HH:mm:ss> ui slow: <where> <ms> ms (cpu <ms>)`: the wall clock tells where it fell, the cpu whether
        # the thread ran the whole while (the panel's own work, however a busy PC stretched it) or waited (the PC's, or a file write)
        $slow = @([regex]::Matches($log, '(?m)^\s*([\d.]+)s (\d\d:\d\d:\d\d) ui slow: (\S+) (\d+) ms(?: \(cpu (\d+)\))?') | ForEach-Object {
                $wall = [DateTime]::ParseExact($_.Groups[2].Value, 'HH:mm:ss', [Globalization.CultureInfo]::InvariantCulture)
                $wall = $startWall.Date.Add($wall.TimeOfDay)
                if ($wall -lt $startWall.AddHours(-12)) { $wall = $wall.AddDays(1) }
                [pscustomobject]@{ At = [double]$_.Groups[1].Value; Wall = $wall; Where = $_.Groups[3].Value; Ms = [int]$_.Groups[4].Value; Cpu = if ($_.Groups[5].Success) { [int]$_.Groups[5].Value } else { -1 } }
            })
        # the startup (a window's first draw, the loading screen's end) and 4 s after a view switch or the Animations toggle
        # (a scene built, the cross-fade) are not at rest; everything else is, the row's finish (the glitch) and the say box included
        $rest = @($slow | Where-Object {
                $w = $_.Wall
                $_.At -gt 12 -and -not @($moves | Where-Object { $w -ge $_ -and $w -le $_.AddSeconds(4) }).Count
            })
        # of those, the ones that fell where the machine was busy (a stretch over 25 % or its neighbours) say nothing of the panel
        $quietOf = {
            param($wall)
            $i = 0
            foreach ($s in $stretches) { if ($wall -ge $s.From -and $wall -le $s.To.AddSeconds(0.5)) { break }; $i++ }
            if ($i -ge $stretches.Count) { return $false }
            $near = @($stretches[[Math]::Max(0, $i - 1)..[Math]::Min($stretches.Count - 1, $i + 1)])
            -not @($near | Where-Object { $_.Busy -gt 25 }).Count
        }
        $quietSecs = (@($stretches | Where-Object { $_.Busy -le 25 } | ForEach-Object { ($_.To - $_.From).TotalSeconds }) | Measure-Object -Sum).Sum
        $totalSecs = (@($stretches | ForEach-Object { ($_.To - $_.From).TotalSeconds }) | Measure-Object -Sum).Sum
        $restAll = $rest.Count
        $rest = @($rest | Where-Object { & $quietOf $_.Wall })
        $worst = if ($rest.Count) { ($rest | Measure-Object -Property Ms -Maximum).Maximum } else { 0 }
        $others = @(Get-Process -Name chatq-overlay -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $ov.Pid }).Count
        $builds = @(Get-Process -Name rustc, cargo, link -ErrorAction SilentlyContinue).Count
        $said = "ui slow lines at rest and on a quiet machine (not in the first 12 s, not within 4 s of a switch, not where the machine was over 25 % busy): $($rest.Count) of $($slow.Count) ($restAll at rest, $(@($slow | Where-Object { $_.Cpu -ge $_.Ms / 2 }).Count) of them ran the whole while: the panel's own work), quiet $([Math]::Round($quietSecs, 0)) of $([Math]::Round($totalSecs, 0)) s, the worst $worst ms [$(($rest | ForEach-Object { "$($_.Where)=$($_.Ms)/cpu $($_.Cpu)" }) -join ' ')] - the machine $machine % busy over the run, other overlay processes $others, builds running $builds"
        # a call is slow at 50 ms of wall time: on a machine another job keeps busy that says nothing of the panel, so it is
        # not judged there (HAND, the lines kept); on a quiet one every line is a fail
        # judged on the quiet stretches whenever at least a third of the run had any and no other overlay or build ran beside it; otherwise HAND (a quiet-PC run enforces it)
        if ($totalSecs -le 0 -or ($quietSecs / $totalSecs) -lt 0.34) { Hand $id "not judged, the machine was busy for most of the run: $said" }
        elseif ($others -gt 0 -or $builds -gt 0) { Hand $id "not judged, another overlay or a build was running beside it (wall-time lines count their scheduling): $said" }
        else { Check $id ($rest.Count -eq 0) $said }
        $mins = @([regex]::Matches($log, '(?m)^.*ui (\d+)s: busy (\d+) ms \(([\d.]+)%\)') | ForEach-Object { [pscustomobject]@{ Secs = [int]$_.Groups[1].Value; Ms = [int]$_.Groups[2].Value; Pct = [double]$_.Groups[3].Value } })
        if ($mins.Count -eq 0) { Check $id $false 'no ui 60s line in the panel log over the run' }
        else {
            $maxPct = ($mins | Measure-Object -Property Pct -Maximum).Maximum
            $busySaid = "the UI thread's busy share per minute: $(($mins | ForEach-Object { "$($_.Pct)% of $($_.Secs) s" }) -join ', ') (gate 10%), the machine $machine % busy"
            # the share is wall time in the UI thread's calls: a busy machine stretches it, so it is read only on a quiet one
            # a busy machine only stretches the share upward, so a figure within the gate is a pass on any machine;
            # one over it is a fail on a quiet machine and not judged (HAND) on a busy one
            if ($maxPct -le 10.0) { Check $id $true $busySaid }
            elseif ($machine -gt 40) { Hand $id "not judged, over the gate on a busy machine: $busySaid" }
            else { Check $id $false $busySaid }
        }
        # the switches' scene builds and the glitches are in it: the run's own gate is twice the cost section's idle figure
        $cycSaid = "cycles over the run: $share % of a core with a say box, loops, glitches and $switches switches (gate 11.2, twice the cost section's 5.6 for what it does), the machine $machine % busy"
        # a busy machine (cache and clock contention) inflates cycles a little: over the gate there it is not judged
        if ($share -le 11.2) { Check $id $true $cycSaid }
        elseif ($machine -gt 40) { Hand $id "not judged, over the gate on a busy machine: $cycSaid" }
        else { Check $id $false $cycSaid }
        # the fade: a switch ends on one stable picture, not the same as the other view
        $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
        $u = Get-LiveUi $ov
        $at = @($u.drawn.pos[0])
        $pw = @(Get-LiveWindows $ov -Visible | Where-Object { $_.X -eq $at[0] -and $_.Y -eq $at[1] } | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1)
        $pa = Save-LiveCapture $pw[0].Hwnd (Join-Path $sb.Shots 'panel-a.png')
        Wait-LiveMs $ov 700
        $pb = Save-LiveCapture $pw[0].Hwnd (Join-Path $sb.Shots 'panel-b.png')
        $stable = (Get-LiveDiff $pa $pb).Count
        $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
        $u = Get-LiveUi $ov
        $at = @($u.drawn.pos[0])
        $cw = @(Get-LiveWindows $ov -Visible | Where-Object { $_.X -eq $at[0] -and $_.Y -eq $at[1] } | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1)
        $ca = Save-LiveCapture $cw[0].Hwnd (Join-Path $sb.Shots 'character-a.png')
        $dv = (Get-LiveDiff $pa $ca).Count
        Check $id ($stable -eq 0 -and $dv -gt 0) "a switch ends on a settled picture (Panel view twice: $stable differing pixels) and the two views differ ($dv)"
        foreach ($b in $pa, $pb, $ca) { if ($b) { $b.Dispose() } }
        $null = Stop-LiveOverlay $ov
        Hand $id 'how smooth the fade looks both ways, with Windows'' own Animation effects on and off, is judged by eye; the full length is a -Minutes run'
    } }

# S51: the panel's side, and the decision's cargo checks.
$sc['crash-memory.1'] = @{ What = 'a VS Code window out of memory: the ask''s words and the crash choice on the panel, the memory balloon; the decision by cargo'; Run = {
        $id = 'crash-memory.1'
        $sb = New-LiveSandbox 'crash'
        $key = New-LiveRow -Title 'cut off by a crash' -Status cutoff -Project 'oomproj' -Extra @{ stop = 'restart'; cause = 'oom'; stateText = 'cut off - VS Code ran out of memory' }
        $other = New-LiveRow -Title 'quiet chat' -Status idle -Project 'other'
        $ask = [ordered]@{ count = 1; restart = 1; keys = @($key.key); titles = @('cut off by a crash'); cause = 'oom'; resetsAt = 0; at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }
        Write-LiveSnap $sb -Rows @($key, $other) -Header @{ ask = $ask }
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ disguise = $true }
        $u = Wait-LiveUi $ov { param($u) $u.drawn -and $u.drawn.items.Count -ge 1 } -Timeout 6000
        Check $id ([bool]$u) "the cut-off chat is on the panel: items $(@($u.drawn.items) -join ',')"
        Check $id (@($u.drawn.items) -contains 'ask' -and $u.drawn.auto -eq 'ask') "the ask is drawn in the notes strip for the cut-off chat from a snapshot the script wrote (the panel's draw of a given ask; not the host producing it)"
        Write-Host "TIER0 $id : the ask's words 'VS Code ran out of memory' for cause oom are the model's text, not drawn or read here (the PASS lines above are the panel's draw of snapshots the script wrote): model::restart_cause and model::ask_head, native/vectors/overlay-panel.json; the same words in words.rs and jobrow.rs (overlay-jobrow.json, overlay-restartrows.json)"
        # the panel's side of the tray's choice: the drive verb reaches overlay-cmd (the tray's own menu is not headless)
        $cmdFile = Join-Path $sb.Data 'overlay-cmd'
        if (Test-Path -LiteralPath $cmdFile) { Remove-Item -LiteralPath $cmdFile -Force }
        $null = Send-LiveDrive $ov 'menu crash-on' -SettleMs 800
        $cmd = Read-LiveFile $cmdFile
        Check $id ($cmd -match '\bcrash-on\b') "the panel's menu crash-on verb writes crash-on for the host (the tray's own VS Code restarts -> Continue item is by hand) ($(($cmd -split "`n" | Where-Object { $_ } | Select-Object -Last 1)))"
        # the ask's answer: the chip's leave, the host's `ask-leave`
        $null = Send-LiveDrive $ov 'hover ask' -SettleMs 600
        $u = Wait-LiveUi $ov { param($u) $u.drawn.chip -eq 'ask' } -Timeout 8000
        if (-not $u) { $u = Get-LiveUi $ov }
        Check $id ($u.drawn.chip -eq 'ask' -and @($u.drawn.acts) -contains 'ask-go' -and @($u.drawn.acts) -contains 'ask-leave') "hovering the ask brings its chip with Continue and Leave: chip '$($u.drawn.chip)', acts $(@($u.drawn.acts) -join ',')"
        $null = Send-LiveDrive $ov 'click ask-leave' -SettleMs 800
        $cmd = Read-LiveFile $cmdFile
        Check $id ($cmd -match '\bask-leave\b') "the ask answered with leave: ask-leave in overlay-cmd"
        # the memory warning's balloon, as the host's pass says it
        $ev = [ordered]@{ id = 'mem-1'; at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); kind = 'balloon'; title = 'Mk.5 - memory low'; text = 'Windows memory 96% used. A VS Code window that runs out of memory takes its chats down with it - close what you can spare.'; icon = 'Warning'; ms = 10000; click = 'memory' }
        Write-LiveSnap $sb -Events @($ev)
        $m = Wait-LiveLog $ov.LogFile 'ui: balloon memory' -Timeout 6000 -Overlay $ov
        Check $id ([bool]$m) 'the panel takes the memory-warning balloon event the script wrote: ui: balloon memory in the panel log (the panel''s side only)'
        $null = Stop-LiveOverlay $ov
        if ($NoCargo) { Hand $id 'the decision (crash detected from the window log and the host''s note, the cause oom, the ask''s words, the new chat''s note) is cargo: skipped (-NoCargo)' }
        else {
            $r = Invoke-SoakCargo 'crash' @('--lib', '--test', 'memory', '--test', 'hostevents') @('restarts::', 'words::', 'jobrow::', 'memory', 'hostevents', 'overlay_hostevents_vectors', 'overlay_memory_vectors')
            $p = Get-SoakPassed $r.Out
            Check $id ($r.Code -eq 0 -and $p.Passed -ge 10 -and $p.Failed -eq 0) "cargo test (the restart rows' cause and note in restarts::, the host's events, the memory vectors, words.rs and jobrow.rs): $($p.Passed) passed, $($p.Failed) failed, exit $($r.Code) - log $($r.Log)"
            foreach ($name in 'a_cause_found_in_the_log_is_kept_after_the_log_is_gone', 'a_note_waits_for_the_log_and_gives_no_cause_after_two_minutes', 'a_utf16_log_is_read_by_its_mark', 'a_mark_is_cleared_when_the_process_is_gone_and_a_held_at_in_the_note_wins', 'overlay_hostevents_vectors', 'overlay_memory_vectors') {
                Check $id ($r.Out -match [regex]::Escape($name) + ' \.\.\. ok') "cargo: $name"
            }
        }
        Write-Host "TIER0 $id : crash detected from a window's log and the host's note, the cause oom, and the new chat's note: cargo test -p chatq-overlay-collect (restarts.rs, jobrow.rs, words.rs; host-work.ps1 via tests/check.ps1)"
        Hand $id 'the tray''s VS Code restarts -> Continue menu item (tray, not headless); a real VS Code running out of memory (crash from a real crash, the ask 15 s after, a new chat''s note) is S51''s own recipe in docs/testing-by-hand.md: a VS Code of its own and a renderer ended with 0xE0000008; the host-work section of tests/check.ps1 (host-work.ps1) holds the log and note parsing'
    } }

$rc = 0
try {
    $rc = Invoke-LiveScenarios -Script 'overlay-soak' -Scenarios $sc -Only $Only -List:$List
} finally { Stop-SoakAll }
exit $rc
