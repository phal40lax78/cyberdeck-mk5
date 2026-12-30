<#
Stands in for the by-hand panel steps of TESTING.md S23 items 2, 3, 5 and 16
(the bar, the drag, collapse, rested-on buttons), S58.3 and S58.4 (the five
windows in lockstep; a click on the body taken by the panel), S30 item 11 (the
open chip on a chat a terminal claude holds) and S33 items 7, 8, 18, 22, 35
and 39 (edge resize, the Rows step, the chip delay, maxRows against Recent,
the delete chip, the open-tabs rows). No eyes, mouse or keyboard: the panel
(chatq-overlay.exe) runs cloaked on a sandbox and is driven by its own
CHATQ_PANEL_DRIVE seam; what it did is read back from overlay-ui.json (drawn),
overlay-cmd (what the panel sends the host), overlay-state.json, its windows'
rects and styles (EnumWindows, WindowFromPoint, WM_NCHITTEST) and PrintWindow.

Run:   pwsh -File tests/live/overlay-panel-a.ps1 [-Only panel-drag] [-List] [-Exe <chatq-overlay.exe>]
       powershell -File tests/live/overlay-panel-a.ps1
The exe is the live target dir's (built first when older than the sources);
-Exe names another. -Only takes an id or a group (panel-bar-settings).

Two rigs. Panel only (the kit's): the panel on a synthetic overlay.json, with
no host behind it, so config lines stay in overlay-cmd. Host rig (PaRig, in
this file): the real `chatq-overlay.exe --host` on a copy of the tool
(script + src in <sandbox>\tool, data in tool\data), CLAUDE_CONFIG_DIR a
sandbox, claude/codex/gh/code stubs; it writes config.json, runs the delete,
the open's PowerShell child and the tabs rows. Nothing outside data/live/
overlay-panel-a/ is written; only processes this script starts are stopped
(the host, its panel, a ping.exe copy named claude.exe for the terminal).

panel-bar-settings  S23.2, S23.16   the bar's buttons, the settings menu, 30% opacity
panel-drag          S23.3           bar/tile drag, the place kept over a restart
panel-collapse      S23.5           fold, expand, collapsed kept over a restart
panel-drag-lockstep S58.3           every window of the overlay moves together
panel-click-through S58.4           the body takes clicks (styles, hit test)
open-chip           S30.11          the chip on a terminal-held chat opens nothing
panel-edge-resize   S33.7/8/22      edges, Rows, maxRows against Recent
chip-delay          S33.18          the chip's rest and cyberdeck -ChipDelay
delete-chip         S33.35          swipe, bin, IN USE refusal, the file gone
open-tabs-rows      S33.39          open-tabs/<pid>.json fixtures to rows

Stays by hand: how it all looks (cursor glyphs, tooltips, colours), a real
pointer's jitter, a real click reaching the window beneath, a real click
on a gear menu list, 150% on a real monitor, a real window reload and tab titles. Those
print as HAND. Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

if (-not ('PaWin' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PaWin {
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, ref RECT r, uint c);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    // WindowFromPoint and the work area take real pixels (the overlay's own) only on a per-monitor DPI aware thread
    static IntPtr Aware() { try { return SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) { return IntPtr.Zero; } }
    static void Restore(IntPtr old) { if (old != IntPtr.Zero) SetThreadDpiAwarenessContext(old); }
    public static long At(int x, int y) { IntPtr old = Aware(); POINT p = new POINT(); p.X = x; p.Y = y; long h = WindowFromPoint(p).ToInt64(); Restore(old); return h; }
    public static long Root(long h) { return GetAncestor((IntPtr)h, 2).ToInt64(); }
    // WM_NCHITTEST (0x84) sent to the window: HTTRANSPARENT is -1, HTCLIENT 1
    public static long HitTest(long h, int x, int y) {
        uint u = (((uint)(y & 0xFFFF)) << 16) | ((uint)(x & 0xFFFF));
        long l = (long)u;
        return SendMessageW((IntPtr)h, 0x84, IntPtr.Zero, (IntPtr)l).ToInt32();
    }
    public static int[] Work() { IntPtr old = Aware(); RECT r = new RECT(); SystemParametersInfoW(0x30, 0, ref r, 0); Restore(old); return new int[] { r.L, r.T, r.R, r.B }; }
}
'@
}

$script:Exe = $Exe
$script:PaRoot = Get-LiveRoot
$script:PaRigs = [System.Collections.ArrayList]::new()

# ---- small helpers ----------------------------------------------------------

function Get-PaCmd([object]$Ov) { Read-LiveFile (Join-Path $Ov.Data 'overlay-cmd') }
function Test-PaCmd([object]$Ov, [string]$Regex) { [regex]::IsMatch((Get-PaCmd $Ov), $Regex) }

# polls { } until true (the snapshot kept fresh for a panel-only overlay); $true or $false
function Wait-PaFor {
    param($Ov, [scriptblock]$Cond, [int]$Timeout = 8000, [switch]$NoSnap)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $next = 0
    while ($true) {
        $ok = $false
        try { $ok = [bool](& $Cond) } catch { $ok = $false }
        if ($ok) { return $true }
        if ($t.ElapsedMilliseconds -ge $Timeout) { return $false }
        if (-not $NoSnap -and $t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $Ov.Sandbox; $next += 1000 }
        Start-Sleep -Milliseconds 100
    }
}

# the panel's windows, shown: stage = the one at drawn.pos[0]; a table of Hwnd X Y W H
function Get-PaStage {
    param($Ov, $Wv)
    $u = Get-LiveUi $Ov
    if (-not $u -or -not $u.drawn) { return $null }
    $at = @($u.drawn.pos[0])
    @(Get-LiveWindows $Wv -Visible | Where-Object { $_.X -eq $at[0] -and $_.Y -eq $at[1] } | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1)[0]
}

function Get-PaState([object]$Ov) {
    $f = Join-Path $Ov.Data 'overlay-state.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

function Get-PaBright($Bm) { $s = Get-LivePixelStats $Bm; [double]($s.MeanR + $s.MeanG + $s.MeanB) }

# a panel-only overlay on a fresh sandbox, Panel view (disguise) unless told else
function Start-PaPanel {
    param([string]$Name, $Rows, $Recent, [hashtable]$Config, [hashtable]$State, [hashtable]$Env)
    $sb = New-LiveSandbox $Name
    if (-not $Rows) { $Rows = @((New-LiveRow -Title 'alpha idle' -Status idle -Project 'alpha'), (New-LiveRow -Title 'beta busy' -Status busy -Project 'beta'), (New-LiveRow -Title 'gamma idle' -Status idle -Project 'gamma')) }
    $w = @{ Rows = $Rows }
    if ($Recent) { $w.Recent = $Recent }
    if ($Config) { $w.Config = $Config }
    Write-LiveSnap $sb @w
    if (-not $State) { $State = @{ disguise = $true } }
    $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State $State -Env $Env
    $ov
}

# ---- the host rig -----------------------------------------------------------

# A real host (chatq-overlay.exe --host <data>) on a copy of the tool, cloaked,
# on a sandbox Claude home, every outside program a stub. The handle it gives
# back is the kit's (Process = the host, UiFile, Drive ...), its Sandbox a junk
# one the kit's Write-LiveSnap writes to (the host writes the real overlay.json).
function New-PaRig {
    param([string]$Name, [hashtable]$Overlay)
    $sb = New-LiveSandbox $Name
    $root = $sb.Root
    $tool = Join-Path $root 'tool'
    $data = Join-Path $tool 'data'
    $bin = Join-Path $root 'bin'
    $work = Join-Path $root 'work'
    $home1 = Join-Path $root 'home'
    foreach ($d in $tool, $data, $bin, $work, $home1, (Join-Path $root 'codex'), (Join-Path $root 'code-user'), (Join-Path $sb.Claude 'projects'), (Join-Path $sb.Claude 'sessions')) {
        New-Item -ItemType Directory -Force $d | Out-Null
    }
    Copy-Item -LiteralPath (Join-Path $script:PaRoot 'Chat-Session-Agent-Mk5.ps1') -Destination $tool
    Copy-Item -Recurse -LiteralPath (Join-Path $script:PaRoot 'src') -Destination $tool
    . (Join-Path $PSScriptRoot 'rig-exe.ps1')
    Copy-RigExe -Repo $script:PaRoot -Tool $tool
    $ov = [ordered]@{ liveUsage = $false; copilotUsage = $false; codexUsage = $false; antigravityUsage = $false; autoStart = $false }
    if ($Overlay) { foreach ($k in $Overlay.Keys) { $ov[$k] = $Overlay[$k] } }
    [IO.File]::WriteAllText((Join-Path $data 'config.json'), (ConvertTo-Json ([ordered]@{ overlay = $ov }) -Depth 5))
    $calls = Join-Path $bin 'code-calls.txt'
    $code = Join-Path $bin 'code.cmd'
    [IO.File]::WriteAllText($code, "@echo off`r`necho %* >> `"$calls`"`r`nexit /b 0`r`n", [Text.Encoding]::ASCII)
    $env1 = [ordered]@{
        CHATQ_CLOAK = '1'; CHATQ_NOTRAY = '1'; CHATQ_NOFRONT = '1'; CHATQ_WATCHER = '1'; CHATQ_ALLPARTS = '1'
        CLAUDE_CONFIG_DIR = $sb.Claude; CODEX_HOME = (Join-Path $root 'codex'); GEMINI_CLI_HOME = (Join-Path $root 'gemini-cli'); CHAT_CODE_USER = (Join-Path $root 'code-user')
        USERPROFILE = $home1; HOME = $home1
        CHATQ_GH = (Join-Path $bin 'no-such-gh.exe'); CHATQ_CODE = $code
        CHATQ_CLAUDE = (Join-Path $script:PaRoot 'tests\fake-claude.cmd'); CHATQ_CODEX = (Join-Path $script:PaRoot 'tests\fake-claude.cmd')
        CHATQ_PANEL_DRIVE = (Join-Path $data 'drive')
    }
    $rig = [pscustomobject]@{ Name = $Name; Sb = $sb; Root = $root; Tool = $tool; Data = $data; Bin = $bin; Work = $work; Claude = $sb.Claude
        Env = $env1; CodeCalls = $calls; Host = $null; Ov = $null; Procs = [System.Collections.ArrayList]::new() }
    $null = $script:PaRigs.Add($rig)
    $rig
}

function Get-PaKids([int]$ParentId) {
    @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$ParentId" -ErrorAction SilentlyContinue)
}

# the host started, the panel it spawned drawn; $ov is the kit's handle for the host
function Start-PaHost {
    param($Rig, [hashtable]$State)
    $exe = Get-LiveOverlayExe -Exe $script:Exe
    $data = $Rig.Data
    foreach ($n in 'drive', 'drive.tmp', 'overlay-ui.json', 'overlay-cmd') {
        $p = Join-Path $data $n
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
    }
    if ($State) { [IO.File]::WriteAllText((Join-Path $data 'overlay-state.json'), (ConvertTo-Json $State -Compress)) }
    $psi = [Diagnostics.ProcessStartInfo]::new($exe, ('--host "' + $data + '"'))
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.WorkingDirectory = $data
    foreach ($k in @($psi.Environment.Keys)) {
        if ($k -like 'FAKE_*' -or $k -in 'CHATQ_ENGINE', 'CHATQ_CHATQD', 'CHATQ_RUST_HOST', 'CHATQ_OVERLAY', 'CHATQ_ROLE', 'CHATQ_EDITOR', 'CHATQ_PANEL_SCENE') { $null = $psi.Environment.Remove($k) }
    }
    foreach ($k in $Rig.Env.Keys) { $psi.Environment[$k] = [string]$Rig.Env[$k] }
    $p = [Diagnostics.Process]::Start($psi)
    $ov = [pscustomobject]@{ Process = $p; Pid = $p.Id; Data = $data; Drive = (Join-Path $data 'drive'); Scene = $null; UiFile = (Join-Path $data 'overlay-ui.json')
        LogFile = (Join-Path $data 'logs\overlay-panel.log'); Sandbox = $Rig.Sb; Exe = $exe; Env = $null; PanelPid = 0 }
    $Rig.Host = $p
    $Rig.Ov = $ov
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.ElapsedMilliseconds -lt 45000) {
        if ($p.HasExited) { throw "the host exited ($($p.ExitCode)) before the panel drew; $data\logs" }
        $kid = @(Get-PaKids $p.Id | Where-Object { $_.Name -like 'chatq-overlay*' }) | Select-Object -First 1
        if ($kid) { $ov.PanelPid = [int]$kid.ProcessId }
        $u = Get-LiveUi $ov
        if ($u -and $u.drawn -and $ov.PanelPid) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $ov.PanelPid) { throw "no panel child of the host in 45 s; $data\logs" }
    Start-Sleep -Milliseconds 1500
    $ov
}

# the windows handle: the panel child's pid, for Get-LiveWindows
function Get-PaWv($Ov) { [pscustomobject]@{ Pid = $Ov.PanelPid } }

function Add-PaHostCmd($Rig, [string]$Verb) {
    $stamp = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffffZ')
    [IO.File]::AppendAllText((Join-Path $Rig.Data 'overlay-cmd'), "$stamp $Verb`n")
}

function Stop-PaHost {
    param($Rig)
    $p = $Rig.Host
    if ($p -and -not $p.HasExited) {
        Add-PaHostCmd $Rig 'stop'
        if (-not $p.WaitForExit(10000)) { try { $p.Kill() } catch {} }
    }
    if ($p) { foreach ($k in @(Get-PaKids $p.Id)) { try { Stop-Process -Id $k.ProcessId -Force -ErrorAction Stop } catch {} } }
    if ($Rig.Ov -and $Rig.Ov.PanelPid) { try { Stop-Process -Id $Rig.Ov.PanelPid -Force -ErrorAction Stop } catch {} }
    $Rig.Host = $null
}

function Remove-PaRig {
    param($Rig)
    Stop-PaHost $Rig
    foreach ($q in @($Rig.Procs)) { try { if (-not $q.HasExited) { $q.Kill() } } catch {} }
    $Rig.Procs.Clear()
}

function Stop-PaAll { foreach ($r in @($script:PaRigs)) { try { Remove-PaRig $r } catch {} }; $script:PaRigs.Clear() }

function Get-PaSnap($Rig) {
    $f = Join-Path $Rig.Data 'overlay.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

function Get-PaConfig($Rig) {
    $f = Join-Path $Rig.Data 'config.json'
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

# one Claude transcript in the rig's home, as Claude Code writes it
function New-PaChat {
    param($Rig, [string]$Title, [string]$Folder, [double]$MinutesAgo = 30)
    $cwd = Join-Path $Rig.Work $Folder
    New-Item -ItemType Directory -Force $cwd | Out-Null
    $slug = $cwd.TrimEnd('\') -replace '[^A-Za-z0-9]', '-'
    $pd = Join-Path (Join-Path $Rig.Claude 'projects') $slug
    New-Item -ItemType Directory -Force $pd | Out-Null
    $id = [guid]::NewGuid().ToString()
    $t = (Get-Date).ToUniversalTime().AddMinutes(-$MinutesAgo)
    $u = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = "hello $Title" }; uuid = [guid]::NewGuid().ToString(); timestamp = $t.ToString('o'); cwd = $cwd; sessionId = $id }
    $a = [ordered]@{ type = 'assistant'; message = [ordered]@{ model = 'claude-opus-5'; id = 'm1'; type = 'message'; role = 'assistant'; content = @(@{ type = 'text'; text = 'hi' }); stop_reason = 'end_turn' }; uuid = [guid]::NewGuid().ToString(); timestamp = $t.AddSeconds(5).ToString('o'); cwd = $cwd; sessionId = $id }
    $ti = [ordered]@{ type = 'ai-title'; aiTitle = $Title; sessionId = $id }
    $path = Join-Path $pd "$id.jsonl"
    [IO.File]::WriteAllText($path, ((@($u, $a, $ti) | ForEach-Object { $_ | ConvertTo-Json -Compress -Depth 6 }) -join "`n") + "`n")
    $when = (Get-Date).AddMinutes(-$MinutesAgo)
    (Get-Item -LiteralPath $path).LastWriteTime = $when
    [pscustomobject]@{ Id = $id; Key = "s:$id"; Path = $path; Cwd = $cwd; Title = $Title }
}

# a claude.exe (a ping.exe copy, so the name matches the registry's claude check)
# kept alive, and its registry file as a terminal's claude writes it
function Start-PaTerminalClaude {
    param($Rig, $Chat, [string]$Status = 'idle')
    $exe = Join-Path $Rig.Bin 'claude.exe'
    if (-not (Test-Path -LiteralPath $exe)) { Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $exe }
    $p = Start-Process -FilePath $exe -ArgumentList @('-n', '900', '127.0.0.1') -WindowStyle Hidden -PassThru
    $null = $Rig.Procs.Add($p)
    Start-Sleep -Milliseconds 400
    $p.Refresh()
    Set-PaTerminalStatus $Rig $Chat $p $Status
    $p
}

function Set-PaTerminalStatus {
    param($Rig, $Chat, $Proc, [string]$Status)
    $began = [DateTimeOffset]::new($Proc.StartTime).ToUnixTimeMilliseconds()
    $o = [ordered]@{ pid = $Proc.Id; sessionId = $Chat.Id; cwd = $Chat.Cwd; status = $Status; kind = 'interactive'; entrypoint = 'cli'
        startedAt = $began; procStart = [string]$Proc.StartTime.ToFileTimeUtc(); updatedAt = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); statusUpdatedAt = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); version = '2.1.0' }
    [IO.File]::WriteAllText((Join-Path (Join-Path $Rig.Claude 'sessions') "$($Proc.Id).json"), (ConvertTo-Json $o -Compress))
}

# the tool's PowerShell run on the rig (a child of this script, the rig's env), output returned
function Invoke-PaPs {
    param($Rig, [string]$Name, [string]$Command, [switch]$Pwsh, [int]$TimeoutSec = 90)
    $exe = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    if ($Pwsh) { $c = Get-Command pwsh -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1; if (-not $c) { throw 'pwsh not found' }; $exe = $c.Source }
    $tool = (Join-Path $Rig.Tool 'Chat-Session-Agent-Mk5.ps1').Replace("'", "''")
    $f = Join-Path $Rig.Root "$Name.ps1"
    [IO.File]::WriteAllText($f, "`$ErrorActionPreference = 'Stop'`r`n. '$tool'`r`n$Command`r`n", (New-Object Text.UTF8Encoding $true))
    $psi = [Diagnostics.ProcessStartInfo]::new($exe, ('-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + $f + '"'))
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.CreateNoWindow = $true
    $psi.WorkingDirectory = $Rig.Tool
    foreach ($k in @($psi.Environment.Keys)) { if ($k -like 'FAKE_*' -or $k -in 'CHATQ_ENGINE', 'CHATQ_CHATQD', 'CHATQ_RUST_HOST', 'CHATQ_OVERLAY', 'CHATQ_ROLE', 'CHATQ_EDITOR', 'CHATQ_PANEL_SCENE') { $null = $psi.Environment.Remove($k) } }
    foreach ($k in $Rig.Env.Keys) { $psi.Environment[$k] = [string]$Rig.Env[$k] }
    $p = [Diagnostics.Process]::Start($psi)
    $so = $p.StandardOutput.ReadToEndAsync(); $se = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($TimeoutSec * 1000)) { try { $p.Kill() } catch {}; return [pscustomobject]@{ Exit = -1; Out = 'timed out'; Err = '' } }
    $p.WaitForExit()
    [pscustomobject]@{ Exit = $p.ExitCode; Out = $so.Result; Err = $se.Result }
}

# ---- scenarios --------------------------------------------------------------

$sc = [ordered]@{}

# S23.2 and S23.16: the bar's buttons, the settings menu, 30% opacity
$sc['panel-bar-settings.1'] = @{ What = 'S23.2/16: the gear opens the settings menu in the work area; 30% opacity dims the panel yet takes clicks'; Run = {
        $id = 'panel-bar-settings.1'
        $ov = Start-PaPanel 'bar'
        $wv = $ov
        $work = [PaWin]::Work()
        $before = @(Get-LiveWindows $ov -Visible).Count
        $null = Send-LiveDrive $ov 'click gear'
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.menu.open) "click gear: the settings menu opens ($(ConvertTo-Json $u.drawn.menu -Compress))"
        $wins = @(Get-LiveWindows $ov -Visible)
        $new = @($wins | Where-Object { $_.W -gt 0 -and $_.H -gt 0 } | Sort-Object { $_.W * $_.H } | Select-Object -First 1)
        $inside = $true
        foreach ($w in $wins) { if ($w.X -lt $work[0] - 2 -or $w.Y -lt $work[1] - 2 -or ($w.X + $w.W) -gt $work[2] + 2 -or ($w.Y + $w.H) -gt $work[3] + 2) { $inside = $false } }
        Check $id ($wins.Count -ge $before -and $inside) "the menu level is a window of the panel, every window inside the work area $($work -join ',') ($($wins.Count) windows, was $before)"
        $null = Send-LiveDrive $ov 'menu-close'
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.menu.open) 'menu-close: the menu shut'
        # 100 %, its brightness; then 30 %
        Write-LiveSnap $ov.Sandbox -Config @{ opacity = 1.0 }
        $null = Wait-LiveMs $ov 1200
        $st = Get-PaStage $ov $ov
        $bm1 = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'opacity-100.png')
        $b1 = Get-PaBright $bm1
        # the menu's list stops at 50%: a step goes to the host as config opacity
        $null = Send-LiveDrive $ov 'menu opacity:50' -SettleMs 700
        $ok = Wait-PaFor $ov { Test-PaCmd $ov '(?m) config opacity 0\.50$' }
        $u = Get-LiveUi $ov
        Check $id ($ok -and $u.drawn.opacity -eq 0.5) "menu opacity:50: drawn.opacity $($u.drawn.opacity) at once, 'config opacity 0.50' sent to the host"
        # the host's answer (config.json into the snapshot), then 30%: a config value the list has no step for
        Write-LiveSnap $ov.Sandbox -Config @{ opacity = 0.5 }
        $null = Wait-LiveMs $ov 1500
        Write-LiveSnap $ov.Sandbox -Config @{ opacity = 0.3 }
        $ok = Wait-PaFor $ov { (Get-LiveUi $ov).drawn.opacity -eq 0.3 }
        Check $id $ok "the config at 0.3: drawn.opacity $((Get-LiveUi $ov).drawn.opacity)"
        $null = Wait-LiveMs $ov 1200
        $st = Get-PaStage $ov $ov
        $bm3 = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'opacity-30.png')
        $b3 = Get-PaBright $bm3
        Check $id ($b3 -lt $b1 * 0.8) ("30% is dimmer than 100%: mean brightness {0:N1} against {1:N1}" -f $b3, $b1)
        $bm1.Dispose(); $bm3.Dispose()
        # and the buttons still take clicks at 30 %
        $null = Send-LiveDrive $ov 'click gear'
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.menu.open) 'at 30% the gear still takes a click: the menu opens'
        $null = Send-LiveDrive $ov 'menu-close'
        Hand $id 'S23.2 by hand: the pointer is a four-way arrow on the bar and a plain arrow on a button, a tooltip comes after a rest on a button (drawn.tip is only set by a real pointer), and how the 30% bar looks'
        Hand $id 'S23.2 resting brings the edges up and sweeping across does not: covered by the Tier 0 vectors overlay-panel.json kinds controlsShown and controlsPlacement (model::controls_shown); the real pointer rest is by hand'
        $null = Stop-LiveOverlay $ov } }

$sc['panel-bar-settings.2'] = @{ What = 'S23.16: a pointer resting on a row keeps one chip in one place; each bar button takes a click and sends its verb'; Run = {
        $id = 'panel-bar-settings.2'
        $rows = @((New-LiveRow -Title 'alpha idle' -Status idle -Project 'alpha'), (New-LiveRow -Title 'beta idle' -Status idle -Project 'beta'))
        $ov = Start-PaPanel 'rest' -Rows $rows
        $key = $rows[0].key
        $null = Send-LiveDrive $ov "hover $key" -SettleMs 100
        $up = Wait-PaFor $ov { (Get-LiveUi $ov).drawn.chip -eq $key } 6000
        Check $id $up "hover a row: the chip comes up on it ($key)"
        # rest on it and look 20 times over 3 s: one chip, one place, no flicker
        $seen = [System.Collections.Generic.List[string]]::new()
        $places = [System.Collections.Generic.HashSet[string]]::new()
        for ($i = 0; $i -lt 20; $i++) {
            $u = Get-LiveUi $ov
            if ($u) { $seen.Add([string]$u.drawn.chip); $null = $places.Add(($u.drawn.pos | ForEach-Object { @($_) -join ',' }) -join ';') }
            Wait-LiveMs $ov 150
        }
        $flick = @($seen | Where-Object { $_ -ne $key }).Count
        Check $id ($flick -eq 0 -and $places.Count -eq 1) "rested on: the chip was $key in all $($seen.Count) looks ($flick differed), the windows in $($places.Count) place(s)"
        $null = Send-LiveDrive $ov 'hover -'
        $null = Send-LiveDrive $ov 'click gear'
        Check $id ([bool](Get-LiveUi $ov).drawn.menu.open) 'click gear: the menu opens'
        $null = Send-LiveDrive $ov 'menu-close'
        foreach ($b in @(@('max', 'queue-show'), @('close', 'close'))) {
            $null = Send-LiveDrive $ov "click $($b[0])" -SettleMs 600
            Check $id (Test-PaCmd $ov "(?m) $($b[1])$") "click $($b[0]): '$($b[1])' sent to the host"
        }
        # hiding is the panel's own (the host is told only through overlay-state.json). The X hides it only with a
        # tray icon, which this run has none of (so 'click close' above sent close); the hotkey is the same hide
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 700
        $u = Get-LiveUi $ov
        $s = Get-PaState $ov
        Check $id ([bool]$u.drawn.hidden -and $s.hidden -eq $true) "hotkey: drawn.hidden $($u.drawn.hidden), overlay-state.json hidden $($s.hidden)"
        Hand $id 'S23.16 the again and min buttons are gone from the Slint bar (BUTTONS is fold, gear, queue, close; controls.rs asserts no again hit), so there is nothing to click for them; fold has its own scenario (panel-collapse.1). The X minimizing to a real tray icon, with its balloon once, is by hand (no tray in this run)'
        Hand $id 'S23.16 by hand: no flicker under a real pointer''s jitter and its 120 ms poll (the drive holds a fake pointer still), and the settings box covering the panel only where the screen top leaves no room (the menu is a popup at the pointer now; its place in the work area is checked in panel-bar-settings.1)'
        $null = Stop-LiveOverlay $ov } }

# S23.3: the drag, the place kept
$sc['panel-drag.1'] = @{ What = 'S23.3: a bar drag moves the panel, overlay-state.json keeps the place over a restart; a press on a button never drags'; Run = {
        $id = 'panel-drag.1'
        $ov = Start-PaPanel 'drag'
        $from = @((Get-LiveUi $ov).drawn.pos[0])
        $null = Send-LiveDrive $ov 'click gear'
        $null = Send-LiveDrive $ov 'menu-close'
        $u = Get-LiveUi $ov
        Check $id (@($u.drawn.pos[0])[0] -eq $from[0] -and @($u.drawn.pos[0])[1] -eq $from[1]) "a press on a button (the gear) never drags: still at $($from -join ',')"
        $null = Send-LiveDrive $ov 'move -60 40' -SettleMs 800
        $u = Get-LiveUi $ov
        $to = @($u.drawn.pos[0])
        $st = Get-PaStage $ov $ov
        Check $id ($to[0] -eq $from[0] - 60 -and $to[1] -eq $from[1] + 40) "move -60 40: drawn.pos $($from -join ',') -> $($to -join ',')"
        Check $id ($st -and $st.X -eq $to[0] -and $st.Y -eq $to[1]) "the window is there: $(if ($st) { Format-LiveWindow $st })"
        $s = Get-PaState $ov
        Check $id ($s -and $s.x -eq $to[0] -and $s.y -eq $to[1]) "overlay-state.json keeps it: x $($s.x) y $($s.y)"
        $r = Stop-LiveOverlay $ov
        $ov2 = Start-LiveOverlay -Sandbox $ov.Sandbox -Exe $script:Exe
        $u = Get-LiveUi $ov2
        $back = @($u.drawn.pos[0])
        Check $id ($back[0] -eq $to[0] -and $back[1] -eq $to[1]) "stopped and started again: the panel comes back at $($back -join ',') (was $($to -join ','))"
        $null = Stop-LiveOverlay $ov2 } }

# S23.5: collapse
$sc['panel-collapse.1'] = @{ What = 'S23.5: collapse folds the panel to one line, expand brings the rows back, collapsed is kept over a restart'; Run = {
        $id = 'panel-collapse.1'
        $ov = Start-PaPanel 'collapse'
        $u = Get-LiveUi $ov
        $st = Get-PaStage $ov $ov
        $h0 = $st.H
        $rows0 = $u.drawn.rows
        Check $id ($rows0 -ge 2 -and -not $u.drawn.collapsed) "open: $rows0 rows drawn, the stage $($st.W)x$h0"
        $bm0 = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'open.png')
        $null = Send-LiveDrive $ov 'click fold' -SettleMs 900
        $ok = Wait-PaFor $ov { (Get-LiveUi $ov).drawn.collapsed } 5000
        $u = Get-LiveUi $ov
        $st = Get-PaStage $ov $ov
        Check $id $ok "click fold: drawn.collapsed $($u.drawn.collapsed) (the panel folds itself; no verb goes to the host)"
        Check $id ($st -and $st.H -lt $h0 -and $st.H * 100 -le $h0 * 40) "folded to one line: the stage is $($st.H) px high, at most 40% of the open $h0"
        $bm1 = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'collapsed.png')
        Check $id (Test-LiveDiffers $bm0 $bm1) 'the capture of the folded panel differs from the open one'
        $s = Get-PaState $ov
        Check $id ($s -and $s.collapsed -eq $true) "overlay-state.json: collapsed $($s.collapsed)"
        $bm0.Dispose(); $bm1.Dispose()
        $r = Stop-LiveOverlay $ov
        $ov2 = Start-LiveOverlay -Sandbox $ov.Sandbox -Exe $script:Exe
        $u = Get-LiveUi $ov2
        Check $id ([bool]$u.drawn.collapsed) 'restarted: it comes back collapsed'
        $null = Send-LiveDrive $ov2 'click fold' -SettleMs 900
        $ok = Wait-PaFor $ov2 { -not (Get-LiveUi $ov2).drawn.collapsed } 5000
        $u = Get-LiveUi $ov2
        $st = Get-PaStage $ov2 $ov2
        Check $id ($ok -and $u.drawn.rows -eq $rows0 -and $st.H -eq $h0) "click fold again: expanded, $($u.drawn.rows) rows back, the stage $($st.H) px (was $h0)"
        Hand $id 'S23.5 by hand: the chevron turns (art only, covered by the goldens menu-* and the capture difference above)'
        $null = Stop-LiveOverlay $ov2 } }

# S58.3: lockstep
$sc['panel-drag-lockstep.1'] = @{ What = 'S58.3: a drag of the panel moves every window of the overlay together; a tile press moved under the slop drags nothing'; Run = {
        $id = 'panel-drag-lockstep.1'
        $rows = @((New-LiveRow -Title 'one idle' -Status idle -Project 'one'), (New-LiveRow -Title 'two busy' -Status busy -Project 'two' -Prompt 'working'), (New-LiveRow -Title 'three waiting' -Status waiting -Project 'three'))
        $ov = Start-PaPanel 'lockstep' -Rows $rows -State @{ disguise = $false }
        $null = Send-LiveDrive $ov 'hover hud' -SettleMs 1200
        $u = Get-LiveUi $ov
        $isHud = [bool]$u.drawn.hud
        $null = Send-LiveDrive $ov 'hover -'
        if ($isHud) { $null = Send-LiveDrive $ov 'hover hud' -SettleMs 900 }
        $w0 = @(Get-LiveWindows $ov -Visible)
        Check $id ($w0.Count -ge 2) "$($w0.Count) windows shown: $(($w0 | ForEach-Object { '{0}x{1}@{2},{3}' -f $_.W, $_.H, $_.X, $_.Y }) -join ' | ')"
        $dx = 37; $dy = 23
        $pos0 = @((Get-LiveUi $ov).drawn.pos | ForEach-Object { , @($_) })
        $null = Send-LiveDrive $ov "move $dx $dy" -SettleMs 900
        $null = Send-LiveDrive $ov 'hover hud' -SettleMs 700
        $w1 = @(Get-LiveWindows $ov -Visible)
        # the stage and the bar (drawn.pos[0] and [2]) go together; the quest / say window
        # keeps its own place by design (the quests make way for the stage where it is let go)
        $bad = @(); $told = @()
        foreach ($a in $w0) {
            $b = @($w1 | Where-Object { $_.Hwnd -eq $a.Hwnd })[0]
            if (-not $b) { continue }
            $mx = $b.X - $a.X; $my = $b.Y - $a.Y
            $told += ('{0}x{1} by {2},{3}' -f $a.W, $a.H, $mx, $my)
            $mine = ($a.X -eq $pos0[0][0] -and $a.Y -eq $pos0[0][1]) -or ($a.X -eq $pos0[2][0] -and $a.Y -eq $pos0[2][1])
            if ($mine -and ([Math]::Abs($mx - $dx) -gt 1 -or [Math]::Abs($my - $dy) -gt 1)) { $bad += ('{0}x{1}: moved {2},{3}' -f $a.W, $a.H, $mx, $my) }
        }
        $found = @($w0 | Where-Object { ($_.X -eq $pos0[0][0] -and $_.Y -eq $pos0[0][1]) -or ($_.X -eq $pos0[2][0] -and $_.Y -eq $pos0[2][1]) }).Count
        if ($found -lt 2) { $bad += "only $found of the stage and bar windows found at drawn.pos" }
        Check $id ($bad.Count -eq 0) "move $dx $($dy): the stage and bar went with it within 1 px ($($told -join '; '))$(if ($bad) { ' - off: ' + ($bad -join '; ') })"
        $null = Send-LiveDrive $ov 'hover -'
        # a tile pressed and moved under the slop drags nothing; far, mostly vertical, drags the panel
        $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
        $key = $rows[0].key
        $p0 = @((Get-LiveUi $ov).drawn.pos[0])
        $null = Send-LiveDrive $ov "row-press $key" -SettleMs 100
        $null = Send-LiveDrive $ov "row-move $key 0 3" -SettleMs 200
        $p1 = @((Get-LiveUi $ov).drawn.pos[0])
        Check $id ($p1[0] -eq $p0[0] -and $p1[1] -eq $p0[1]) "a tile press moved 3 px: the panel stays at $($p0 -join ',')"
        $w2 = @(Get-LiveWindows $ov -Visible)
        $null = Send-LiveDrive $ov "row-move $key 0 60" -SettleMs 300
        $p2 = @((Get-LiveUi $ov).drawn.pos[0])
        $w3 = @(Get-LiveWindows $ov -Visible)
        $null = Send-LiveDrive $ov 'row-release' -SettleMs 600
        $mv = $p2[1] - $p0[1]
        $bad = @()
        foreach ($a in $w2) { $b = @($w3 | Where-Object { $_.Hwnd -eq $a.Hwnd })[0]; if ($b -and ([Math]::Abs(($b.Y - $a.Y) - $mv) -gt 1 -or [Math]::Abs($b.X - $a.X) -gt 1)) { $bad += ('{0}x{1}' -f $a.W, $a.H) } }
        Check $id ($mv -ge 50 -and $bad.Count -eq 0) "the same press moved 60 px down drags the panel by $mv px, all $($w2.Count) windows with it$(if ($bad) { ' - off: ' + ($bad -join '; ') })"
        $null = Stop-LiveOverlay $ov } }

# S58.4: the body takes clicks
$sc['panel-click-through.1'] = @{ What = 'S58.4: the panel body is not click-through: window styles, WindowFromPoint and WM_NCHITTEST all land on the panel'; Run = {
        $id = 'panel-click-through.1'
        $ov = Start-PaPanel 'through' -State @{ disguise = $true }
        $st = Get-PaStage $ov $ov
        $ex = [int64]$st.ExStyle
        Check $id (($ex -band 0x8) -and ($ex -band 0x08000000) -and ($ex -band 0x80) -and -not ($ex -band 0x20)) ("styles: topmost, no-activate, tool window, WS_EX_TRANSPARENT clear (0x{0:x})" -f $ex)
        $cx = $st.X + [int]($st.W / 2); $cy = $st.Y + [int]($st.H / 2)
        $hit = [PaWin]::HitTest($st.Hwnd, $cx, $cy)
        Check $id ($hit -ne -1) "WM_NCHITTEST at the body's middle ($cx,$cy) answers $hit, not HTTRANSPARENT (-1)"
        $at = [PaWin]::At($cx, $cy)
        $root = if ($at) { [PaWin]::Root($at) } else { 0 }
        $pid1 = if ($at) { Get-LiveWindowPid $at } else { 0 }
        # a cloaked window may be left out of the hit test: then the answer is what lies beneath, never ours - say which
        if ($pid1 -eq $ov.Pid) { Check $id ($root -eq $st.Hwnd -or $at -eq $st.Hwnd) "WindowFromPoint($cx,$cy) is the panel's own window (0x$('{0:x}' -f $at))" }
        else { Hand $id "WindowFromPoint($cx,$cy) skips the cloaked panel (0x$('{0:x}' -f $at), pid $pid1), so it cannot tell here; the in-process WM_NCHITTEST above and the clear WS_EX_TRANSPARENT are the stand-in" }
        Hand $id 'S58.4 by hand: a real click on the body reaches nothing beneath it (a real click to the window beneath cannot be sent headless; the styles and the hit test above are what it rests on, and the app''s own gate probe checks WindowFromPoint on a shown panel)'
        $null = Stop-LiveOverlay $ov } }

# ---- host rig helpers and scenarios ------------------------------------------

# a ping.exe copy under a name, kept alive: the stand-in for a VS Code window's host
# (open-tabs/<pid>.json names it) or a terminal's claude
function Start-PaFakeProc {
    param($Rig, [string]$Name)
    $exe = Join-Path $Rig.Bin "$Name.exe"
    if (-not (Test-Path -LiteralPath $exe)) { Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $exe }
    $p = Start-Process -FilePath $exe -ArgumentList @('-n', '900', '127.0.0.1') -WindowStyle Hidden -PassThru
    $null = $Rig.Procs.Add($p)
    Start-Sleep -Milliseconds 300
    $p.Refresh()
    $p
}

# data/open-tabs/<pid>.json as the extension writes it: { v, pid, started, window, folders, tabs }
function Write-PaTabs {
    param($Rig, $Proc, $Chats)
    $dir = Join-Path $Rig.Data 'open-tabs'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $tabs = @($Chats | ForEach-Object { [ordered]@{ sessionId = $_.Id; cwd = $_.Cwd; label = $_.Title } })
    $o = [ordered]@{ v = 1; pid = $Proc.Id; started = [DateTimeOffset]::new($Proc.StartTime).ToUnixTimeMilliseconds(); window = 'fake window'
        folders = @($Chats | ForEach-Object { $_.Cwd } | Select-Object -Unique); tabs = $tabs }
    $f = Join-Path $dir "$($Proc.Id).json"
    [IO.File]::WriteAllText("$f.tmp", (ConvertTo-Json $o -Depth 6))
    Move-Item -LiteralPath "$f.tmp" -Destination $f -Force
    $f
}

# a chat's row in the host's snapshot: @{ List; Row }, or $null
function Get-PaRow {
    param($Rig, [string]$SessionId)
    $s = Get-PaSnap $Rig
    if (-not $s) { return $null }
    foreach ($l in 'rows', 'recent', 'recentMore') {
        foreach ($r in @($s.$l)) { if ($r -and [string]$r.sessionId -eq $SessionId) { return [pscustomobject]@{ List = $l; Row = $r } } }
    }
    $null
}

# the row swiped open and its red block clicked (the delete)
function Send-PaDelete {
    param($Ov, [string]$Key)
    $null = Send-LiveDrive $Ov "row-press $Key" -SettleMs 150
    $null = Send-LiveDrive $Ov "row-move $Key 120 0" -SettleMs 300
    $null = Send-LiveDrive $Ov 'row-release' -SettleMs 600
    $null = Send-LiveDrive $Ov 'bin-click' -SettleMs 300
}

# S30.11: the open chip on a chat a terminal claude holds
$sc['open-chip.1'] = @{ What = 'S30.11: the open chip on a chat a terminal claude holds says so, opens nothing, idle and mid-turn'; Run = {
        $id = 'open-chip.1'
        $rig = New-PaRig 'terminal'
        $chat = New-PaChat $rig 'held by terminal' 'projT' 40
        $term = Start-PaTerminalClaude $rig $chat 'idle'
        $ov = Start-PaHost $rig @{ disguise = $true }
        $got = Wait-PaFor $ov { $r = Get-PaRow $rig $chat.Id; $r } 25000 -NoSnap
        $r = Get-PaRow $rig $chat.Id
        Check $id $got "the host lists the chat the terminal holds: list $($r.List), status $($r.Row.status), where $($r.Row.where)"
        $key = [string]$r.Row.key
        foreach ($mode in 'idle', 'busy') {
            if ($mode -eq 'busy') {
                Set-PaTerminalStatus $rig $chat $term 'busy'
                (Get-Item -LiteralPath $chat.Path).LastWriteTime = Get-Date
                $null = Wait-PaFor $ov { [string](Get-PaRow $rig $chat.Id).Row.status -eq 'busy' } 15000 -NoSnap
            }
            $before = @(Get-PaSnap $rig).events.Count
            $null = Send-LiveDrive $ov "hover $key" -SettleMs 100
            $up = Wait-PaFor $ov { (Get-LiveUi $ov).drawn.chip -eq $key } 8000 -NoSnap
            Check $id $up "$($mode): hover the row: the chip comes up ($(@((Get-LiveUi $ov).drawn.acts) -join ','))"
            $null = Send-LiveDrive $ov 'click open' -SettleMs 200
            $said = Wait-PaFor $ov { (Get-PaSnap $rig).events | Where-Object { [string]$_.text -match 'open in a terminal' } } 60000 -NoSnap
            $ev = @((Get-PaSnap $rig).events | Where-Object { [string]$_.text -match 'open in a terminal' } | Select-Object -Last 1)[0]
            Check $id ([bool]$said) "$($mode): the host says '$($ev.text)' ($($ev.kind))"
            $null = Wait-LiveMs $ov 1500
            $calls = if (Test-Path -LiteralPath $rig.CodeCalls) { Read-LiveFile $rig.CodeCalls } else { '' }
            $req = Test-Path -LiteralPath (Join-Path $rig.Data 'open-request')
            Check $id ($calls -eq '' -and -not $req) "$($mode): nothing opened - no code call ($($calls.Trim())), no open-request file ($req)"
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 1200
        }
        Hand $id 'S30.11 by hand: with a real VS Code window the tray balloon is seen and no tab opens; the extension side is covered by extension-check.js (in a terminal cases)'
        Remove-PaRig $rig } }

# S33.7, S33.22: the edges, Recent and maxRows
$sc['panel-edge-resize.1'] = @{ What = 'S33.7/22: with no chat open the south edge drags only Recent, saved to config.json; up takes lines back'; Run = {
        $id = 'panel-edge-resize.1'
        $rig = New-PaRig 'edge-recent' @{ recent = 2; maxRows = 8 }
        foreach ($i in 1..8) { $null = New-PaChat $rig "recent chat $i" "proj$i" (20 + $i) }
        $ov = Start-PaHost $rig @{ disguise = $true }
        $null = Wait-PaFor $ov { @((Get-PaSnap $rig).recent).Count -ge 2 -and (Get-LiveUi $ov).drawn.recent -ge 2 } 25000 -NoSnap
        $u = Get-LiveUi $ov
        $r0 = [int]$u.drawn.recent
        Check $id ($r0 -eq 2 -and [int]$u.drawn.rows -eq 0) "start: $($u.drawn.rows) open rows, $r0 Recent lines (config recent 2), maxRows $($u.drawn.maxRows)"
        $null = Send-LiveDrive $ov 'edge s 130' -SettleMs 300
        $ok = Wait-PaFor $ov { [int](Get-PaConfig $rig).overlay.recent -gt 2 } 8000 -NoSnap
        $c = (Get-PaConfig $rig).overlay
        Check $id $ok "edge s 130: config.json recent $($c.recent) (was 2)"
        Check $id ($null -eq $c.maxRows -or [int]$c.maxRows -eq 8) "no chat open: maxRows untouched ($($c.maxRows))"
        $more = $null
        $ok = Wait-PaFor $ov { $x = Get-LiveUi $ov; [int]$x.drawn.recent -gt 2 } 8000 -NoSnap
        $u = Get-LiveUi $ov
        Check $id $ok "the panel shows $($u.drawn.recent) Recent lines now"
        $was = [int]$c.recent
        $null = Send-LiveDrive $ov 'edge s -500' -SettleMs 300
        $ok = Wait-PaFor $ov { [int](Get-PaConfig $rig).overlay.recent -lt $was } 8000 -NoSnap
        $c = (Get-PaConfig $rig).overlay
        Check $id $ok "edge s -500: config.json recent $($c.recent) (was $was), maxRows $($c.maxRows)"
        Hand $id 'S33.7 by hand: the arrow cursor and the blue line on a rested-on top or bottom edge (cursor glyphs are not drivable; the blue line is the goldens edges-hint-n.png and edges-hint-s-light.png of native/overlay scene tests), sides and corners doing nothing, and 150% on a real monitor'
        Remove-PaRig $rig } }

$sc['panel-edge-resize.2'] = @{ What = 'S33.22: with chats open the south edge down never lowers maxRows; the Recent count takes the new lines'; Run = {
        $id = 'panel-edge-resize.2'
        $rig = New-PaRig 'edge-rows' @{ recent = 1; maxRows = 8 }
        $chats = @(foreach ($i in 1..3) { New-PaChat $rig "open chat $i" "open$i" (5 + $i) })
        foreach ($i in 1..6) { $null = New-PaChat $rig "recent chat $i" "rproj$i" (60 + $i) }
        $fake = Start-PaFakeProc $rig 'nodehost'
        $null = Write-PaTabs $rig $fake $chats
        $ov = Start-PaHost $rig @{ disguise = $true }
        $null = Wait-PaFor $ov { [int](Get-LiveUi $ov).drawn.rows -ge 3 } 30000 -NoSnap
        $u = Get-LiveUi $ov
        Check $id ([int]$u.drawn.rows -eq 3) "start: $($u.drawn.rows) open rows from the tabs file, $($u.drawn.recent) Recent, maxRows $($u.drawn.maxRows)"
        $null = Send-LiveDrive $ov 'edge s 160' -SettleMs 300
        $ok = Wait-PaFor $ov { [int](Get-PaConfig $rig).overlay.recent -gt 1 -or [int](Get-PaConfig $rig).overlay.maxRows -ne 8 } 8000 -NoSnap
        $c = (Get-PaConfig $rig).overlay
        Check $id ($ok -and ($null -eq $c.maxRows -or [int]$c.maxRows -ge 8)) "edge s 160: config.json recent $($c.recent), maxRows $($c.maxRows) - never lowered below 8"
        $mr = if ($null -ne $c.maxRows) { [int]$c.maxRows } else { 8 }
        Hand $id 'S33.22 by hand: the Settings window showing the kept Rows afterwards (drawn.maxRows is read below)'
        $u = Get-LiveUi $ov
        Check $id ([int]$u.drawn.maxRows -eq $mr) "drawn.maxRows $($u.drawn.maxRows) is the kept $mr"
        Remove-PaRig $rig } }

# S33.8: the Rows step and the screen clamp
$sc['panel-edge-resize.3'] = @{ What = 'S33.8: the menu Rows step resizes the panel live and config.json follows; 30 rows on a short screen stop at the bottom'; Run = {
        $id = 'panel-edge-resize.3'
        $rig = New-PaRig 'rows' @{ recent = 0; maxRows = 3 }
        $chats = @(foreach ($i in 1..28) { New-PaChat $rig "tab chat $i" "tab$i" (5 + $i) })
        $fake = Start-PaFakeProc $rig 'nodehost'
        $null = Write-PaTabs $rig $fake $chats
        $ov = Start-PaHost $rig @{ disguise = $true }
        $null = Wait-PaFor $ov { [int](Get-LiveUi $ov).drawn.rows -ge 3 -and @((Get-PaSnap $rig).rows).Count -ge 20 } 40000 -NoSnap
        $wv = Get-PaWv $ov
        $u = Get-LiveUi $ov
        $st = Get-PaStage $ov $wv
        $h3 = $st.H
        Check $id ([int]$u.drawn.rows -eq 3) "start at 3 rows: $($u.drawn.rows) drawn, the stage $($st.H) px high ($(@((Get-PaSnap $rig).rows).Count) chats in the snapshot)"
        $null = Send-LiveDrive $ov 'menu rows:12' -SettleMs 300
        $ok = Wait-PaFor $ov { [int](Get-PaConfig $rig).overlay.maxRows -eq 12 } 8000 -NoSnap
        $null = Wait-LiveMs $ov 1500
        $u = Get-LiveUi $ov
        $st = Get-PaStage $ov $wv
        Check $id ($ok -and [int]$u.drawn.maxRows -eq 12 -and $u.drawn.rows -eq 12 -and $st.H -gt $h3) "menu rows:12: config.json maxRows 12, $($u.drawn.rows) rows drawn, the stage $h3 -> $($st.H) px"
        $r = Invoke-PaPs $rig 'rows30' 'cyberdeck -Rows 30'
        $ok = Wait-PaFor $ov { [int](Get-PaConfig $rig).overlay.maxRows -eq 30 } 8000 -NoSnap
        Check $id ($ok) "cyberdeck -Rows 30: config.json maxRows $((Get-PaConfig $rig).overlay.maxRows) ($($r.Out.Trim() -replace '\s+', ' '))"
        $null = Wait-PaFor $ov { [int](Get-LiveUi $ov).drawn.maxRows -eq 30 } 15000 -NoSnap
        $null = Wait-LiveMs $ov 2500
        $u = Get-LiveUi $ov
        $st = Get-PaStage $ov $wv
        $work = [PaWin]::Work()
        Check $id ([int]$u.drawn.maxRows -eq 30 -and $u.drawn.rows -lt 30 -and $u.drawn.rows -ge 12 -and ($st.Y + $st.H) -le $work[3]) "at 30 rows on a $($work[3]) px screen: $($u.drawn.rows) rows fit, the stage ends at $($st.Y + $st.H) (work bottom $($work[3]))"
        $bm = Save-LiveCapture $st.Hwnd (Join-Path $rig.Sb.Shots 'rows30.png'); $bm.Dispose()
        $rb = Invoke-PaPs $rig 'rows99' 'cyberdeck -Rows 99'
        Check $id ($rb.Out -match 'takes 1 to 30' -and [int](Get-PaConfig $rig).overlay.maxRows -eq 30) "cyberdeck -Rows 99 says '$($rb.Out.Trim())' and keeps 30"
        $null = Send-LiveDrive $ov 'move 0 500' -SettleMs 1500
        $u = Get-LiveUi $ov
        $st = Get-PaStage $ov $wv
        Check $id (($st.Y + $st.H) -le $work[3]) "dragged 500 px down by the bar: the stage still ends inside the work area ($($st.Y + $st.H), $($u.drawn.rows) rows)"
        Hand $id 'S33.8 by hand: a real click on the Rows list in the gear menu (the 3, 5, 8, 12 and 20 steps; the old slider and its 30 are gone)'
        Remove-PaRig $rig } }

# S33.18: the chip delay
$sc['chip-delay.1'] = @{ What = 'S33.18: the open chip comes after the configured rest on a row (400 ms, then 1500 ms)'; Run = {
        $id = 'chip-delay.1'
        $rows = @((New-LiveRow -Title 'delay a' -Status idle -Project 'a'), (New-LiveRow -Title 'delay b' -Status idle -Project 'b'))
        $ov = Start-PaPanel 'delay' -Rows $rows -Config @{ chipDelayMs = 400 }
        $key = $rows[0].key
        $measure = {
            param([int]$Limit)
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 1500
            $u = Get-LiveUi $ov
            if ($u.drawn.chip) { return -1 }
            $null = Send-LiveDrive $ov "hover $key" -SettleMs 0
            $t = [Diagnostics.Stopwatch]::StartNew()
            $ms = -2
            $next = 0
            while ($t.ElapsedMilliseconds -lt $Limit) {
                $u = Get-LiveUi $ov
                if ($u -and $u.drawn.chip -eq $key) { $ms = [int]$t.ElapsedMilliseconds; break }
                if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $ov.Sandbox; $next += 1000 }
                Start-Sleep -Milliseconds 20
            }
            $ms
        }
        # the default (no chipDelayMs set) is 400 ms in config.rs; the chip comes up through the panel hold, so the
        # absolute time cannot prove 0.4 s: it is printed as HAND, only "the chip does come up" can fail
        $ovMain = $ov
        $ov = Start-PaPanel 'delay-def' -Rows $rows
        try {
            $sd = @(1..3 | ForEach-Object { & $measure 10000 })
            $d = @($sd | Sort-Object)[0]
            Check $id ($d -ge 0) "default delay (no setting): the chip came up in $($sd -join ', ') ms"
            Hand $id "S33.18 default delay: the chip came up in $($sd -join ', ') ms through the panel hold, which this cannot separate from the 0.4 s default (config.rs chip_delay_ms; the by-hand feel decides)"
        } finally { $null = Stop-LiveOverlay $ov; $ov = $ovMain }
        $sa = @(1..3 | ForEach-Object { & $measure 10000 })
        $a = @($sa | Sort-Object)[0]
        Check $id ($a -ge 300) "400 ms: the chip came up in $($sa -join ', ') ms after the hover (fastest ${a} ms, never before the delay; the later ones carry the panel hold)"
        Write-LiveSnap $ov.Sandbox -Config @{ chipDelayMs = 1500 }
        $null = Wait-LiveMs $ov 1500
        $sb2 = @(1..3 | ForEach-Object { & $measure 12000 })
        $b = @($sb2 | Sort-Object)[0]
        Check $id ($b -ge 1300) "1500 ms (the config as the host reloads it, no restart): the chip came up in $($sb2 -join ', ') ms (fastest $b, never before the delay)"
        Hand $id 'S33.18 by hand: the feel of ~0.5 s under a real pointer'
        $null = Stop-LiveOverlay $ov } }

$sc['chip-delay.2'] = @{ What = 'S33.18: cyberdeck -ChipDelay 1500 reaches config.json and the running host with no restart; 50 says the range'; Run = {
        $id = 'chip-delay.2'
        $rig = New-PaRig 'delay-ps'
        $null = New-PaChat $rig 'delay chat' 'delayp' 30
        $ov = Start-PaHost $rig @{ disguise = $true }
        $null = Wait-PaFor $ov { (Get-PaSnap $rig) } 20000 -NoSnap
        $hostPid = $ov.Pid
        $r = Invoke-PaPs $rig 'delay1500' 'cyberdeck -ChipDelay 1500'
        $ok = Wait-PaFor $ov { [int](Get-PaConfig $rig).overlay.chipDelayMs -eq 1500 } 8000 -NoSnap
        Check $id $ok "cyberdeck -ChipDelay 1500: config.json chipDelayMs $((Get-PaConfig $rig).overlay.chipDelayMs); it said '$($r.Out.Trim() -replace '\s+', ' ')'"
        $ok = Wait-PaFor $ov { [int](Get-PaSnap $rig).config.chipDelayMs -eq 1500 } 15000 -NoSnap
        Check $id ($ok -and -not $ov.Process.HasExited -and $ov.Process.Id -eq $hostPid) "the running host (pid $hostPid) put chipDelayMs $((Get-PaSnap $rig).config.chipDelayMs) in its snapshot without a restart"
        $rb = Invoke-PaPs $rig 'delay50' 'cyberdeck -ChipDelay 50'
        Check $id ($rb.Out -match 'takes 100 to 3000' -and [int](Get-PaConfig $rig).overlay.chipDelayMs -eq 1500) "cyberdeck -ChipDelay 50 says '$($rb.Out.Trim() -replace '\s+', ' ')' and keeps 1500"
        Remove-PaRig $rig } }

# S33.35: a chat deleted from the panel
$sc['delete-chip.1'] = @{ What = 'S33.35: swiping a Recent row and its red block deletes the chat (file, tray words, log); a chat in use is refused with IN USE'; Run = {
        $id = 'delete-chip.1'
        $rig = New-PaRig 'delete' @{ recent = 5 }
        $gone = New-PaChat $rig 'delete me' 'delme' 45
        $busy = New-PaChat $rig 'working one' 'worker' 25
        $term = Start-PaTerminalClaude $rig $busy 'busy'
        (Get-Item -LiteralPath $busy.Path).LastWriteTime = Get-Date
        $ov = Start-PaHost $rig @{ disguise = $true }
        $ok = Wait-PaFor $ov { (Get-PaRow $rig $gone.Id) -and (Get-PaRow $rig $busy.Id) } 30000 -NoSnap
        $rg = Get-PaRow $rig $gone.Id; $rb = Get-PaRow $rig $busy.Id
        Check $id $ok "the host lists both: 'delete me' in $($rg.List), 'working one' in $($rb.List) as $($rb.Row.status) / $($rb.Row.where)"
        # a chat that works is refused: IN USE, nothing sent, the file stays
        $bkey = [string]$rb.Row.key
        Send-PaDelete $ov $bkey
        $ok = Wait-PaFor $ov { [string](Get-LiveUi $ov).drawn.said -match 'in use' } 6000 -NoSnap
        $u = Get-LiveUi $ov
        Check $id ($ok -and (Test-Path -LiteralPath $busy.Path)) "a working chat: the panel says '$($u.drawn.said)' and the transcript stays"
        $null = Send-LiveDrive $ov 'key key:esc' -SettleMs 100
        # the idle one goes
        $gkey = [string]$rg.Row.key
        Send-PaDelete $ov $gkey
        $ok = Wait-PaFor $ov { -not (Test-Path -LiteralPath $gone.Path) } 20000 -NoSnap
        Check $id $ok "swipe and the red block: the transcript is gone ($($gone.Path | Split-Path -Leaf))"
        $ok = Wait-PaFor $ov { @((Get-PaSnap $rig).events | Where-Object { [string]$_.text -match 'Deleted' }).Count -gt 0 } 15000 -NoSnap
        $ev = @((Get-PaSnap $rig).events | Where-Object { [string]$_.text -match 'Deleted' } | Select-Object -Last 1)[0]
        Check $id $ok "the tray says '$($ev.text)'"
        # gone and STAYING gone: 5 reads in a row (about 1 s apart) all miss it; the verdict is that wait's own result.
        # A delete drops the row from the next snapshot (it re-lists the transcripts; that listing used to be kept 60 s),
        # so 45 s is a margin for a loaded PC, not the 60 s a stale listing would take
        $tg = [Diagnostics.Stopwatch]::StartNew(); $script:paMiss = 0
        $ok = Wait-PaFor $ov { if (Get-PaRow $rig $gone.Id) { $script:paMiss = 0 } else { $script:paMiss++; Start-Sleep -Milliseconds 900 }; $script:paMiss -ge 5 } 45000 -NoSnap
        Check $id $ok "the row is gone from the host snapshot and stays gone ($($script:paMiss) reads) after $([int]$tg.Elapsed.TotalSeconds) s more (the panel itself drops it at once: drawn.items has it $(@((Get-LiveUi $ov).drawn.items) -contains $gone.Key))"
        $log = Join-Path $rig.Data 'logs'
        $hit = @(Get-ChildItem -LiteralPath $log -Recurse -File -ErrorAction SilentlyContinue | Where-Object { (Read-LiveFile $_.FullName) -match [regex]::Escape($gone.Id.Substring(0, 8)) } | ForEach-Object { $_.Name })
        Check $id ($hit.Count -gt 0) "a log under data\logs names the chat ($($hit -join ', '))"
        Hand $id 'S33.35 by hand: a held DELETE key under the card (800 ms hold)'
        Remove-PaRig $rig } }

# S33.39: open-tabs files and rows
$sc['open-tabs-rows.1'] = @{ What = 'S33.39: open-tabs/<pid>.json fixtures become idle rows, the chip opens each, a closed tab goes in 2 s, a quit host takes its rows'; Run = {
        $id = 'open-tabs-rows.1'
        $rig = New-PaRig 'tabs' @{ recent = 0 }
        $a = New-PaChat $rig 'tab alpha' 'tabA' 10
        $b = New-PaChat $rig 'tab beta' 'tabB' 12
        $fake = Start-PaFakeProc $rig 'nodehost'
        $f = Write-PaTabs $rig $fake @($a, $b)
        $ov = Start-PaHost $rig @{ disguise = $true }
        $ok = Wait-PaFor $ov { (Get-PaRow $rig $a.Id).List -eq 'rows' -and (Get-PaRow $rig $b.Id).List -eq 'rows' } 30000 -NoSnap
        $ra = Get-PaRow $rig $a.Id; $rb = Get-PaRow $rig $b.Id
        Check $id $ok "two titled tabs: two rows - '$($ra.Row.title)' $($ra.Row.status), '$($rb.Row.title)' $($rb.Row.status)"
        Check $id (@((Get-PaSnap $rig).ui.tabs).Count -eq 2) "the snapshot's ui.tabs lists $(@((Get-PaSnap $rig).ui.tabs).Count)"
        # the chip opens each: the code stub is asked for each tab's folder
        foreach ($c in $a, $b) {
            $null = Send-LiveDrive $ov "hover $($c.Key)" -SettleMs 100
            $up = Wait-PaFor $ov { (Get-LiveUi $ov).drawn.chip -eq $c.Key } 8000 -NoSnap
            $null = Send-LiveDrive $ov 'click open' -SettleMs 200
            $leaf = Split-Path $c.Cwd -Leaf
            $ok = Wait-PaFor $ov { (Test-Path -LiteralPath $rig.CodeCalls) -and (Read-LiveFile $rig.CodeCalls) -match [regex]::Escape($leaf) } 60000 -NoSnap
            Check $id ($up -and $ok) "the chip on '$($c.Title)': chip up $up, code asked to open the folder $leaf"
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 1500
        }
        # a tab closed: its row goes within ~2 s (a pass)
        $null = Write-PaTabs $rig $fake @($b)
        $t = [Diagnostics.Stopwatch]::StartNew()
        $ok = Wait-PaFor $ov { (Get-PaRow $rig $a.Id).List -ne 'rows' } 15000 -NoSnap
        Check $id ($ok -and $t.ElapsedMilliseconds -le 6000) "a tab closed: its row left the open rows in $($t.ElapsedMilliseconds) ms (it is a Recent line now: $((Get-PaRow $rig $a.Id).List))"
        # the window quits: its file is skipped, the other row goes
        try { $fake.Kill() } catch {}
        $ok = Wait-PaFor $ov { (Get-PaRow $rig $b.Id).List -ne 'rows' } 25000 -NoSnap
        Check $id $ok "the window's host gone: the file is skipped, the row of '$($b.Title)' leaves the open rows"
        Hand $id 'S33.39 by hand: a real window reload and the tab titles the extension reads; the untitled tab and two tabs sharing a label are left out by claudeTabLabel in extension.js (extension-check.js covers it); the file removed on quit is removeTabs in the extension; the phone board listing the rows is tests/sections/phone-board.ps1'
        Remove-PaRig $rig } }

# the exe found or built once, before any scenario: a build inside one
# outlasts its ping copy standing in for claude (900 s), and the host then
# finds no live chat. Pinned, nothing rebuilds mid-run either.
if (-not $List) { $script:Exe = Get-LiveOverlayExe -Exe $script:Exe }
try { $code = Invoke-LiveScenarios -Script 'overlay-panel-a' -Scenarios $sc -Only $Only -List:$List }
finally { Stop-PaAll }
exit $code
