<#
Stands in for by-hand Tier 1 passes, with checks that need no eyes and no
real pointer. In docs/testing-by-hand.md: "The HUD bar over the character",
"Panel view and Character view" and "Character view from a panel at the
screen's corner" ("Overlay panel"); "A pack across the two views", "Gauges and
the quest list on real screens", "The visor", "The loading screen" and "The
flatline screen" ("Character view and skins"). There too: "The two views on a
real desktop", "The tray menu and a drag from the character", "Click-through
beside the character", "No glitch, no stray caption", "No lock", "The badge's
level-up" and "The host's day, and its start and give-up".

Run:   pwsh -File tests/live/overlay-character.ps1 [-Only hud-bar.1] [-List] [-Exe <chatq-overlay.exe>]
       powershell -File tests/live/overlay-character.ps1
The exe is the live target dir's (built first when older than the sources,
native/overlay/target/live); -Exe names another. Every scenario starts its
own cloaked overlay on its own sandbox under data/live/overlay-character/
(wiped at its start); nothing else on the machine is read or written, and
only the overlays this script starts are stopped. The panel is driven by its
own seams only: CHATQ_PANEL_DRIVE lines, the scene seam, the snapshot and
overlay-state.json files, windows read with GetWindowRect, EnumWindows (the
z-order), GetWindowRgn and PrintWindow.

hud-bar.1     the bar in Character view: up on the hover, inside the
              stage, at its top, its right end at the art's; Panel view's
              bar over its panel; the bar down off the hover
hud-bar.2     Panel view: the bar above the panel on the hover and
              after the click, the click lands (overlay-cmd `queue-show`)
hud-bar.3     a face change (a 2-face pack, the scene seam's `mood`)
              leaves the bar up under the pointer, and the click lands
hud-demo.1    the scene seam's `patch` brings a 5 h reset in 6 s: the
              gauge window's frames change, the badge's level-up plays
              and settles
panel-character-view.1 the chord and the tray's items, state file keys
              (disguise, disguiseAt, skin), a pack picked, restarts, and the
              0.11.11 `unmask` state migrated
panel-character-view.2 the tray's two items and the chord, on the
              built-in skin and on a pack: never greyed, each toggles
panel-character-view.3 the tray menu opens and shuts in Character view
              (a menu window drawn), the switch with animations on and off
character-stage-clamp.1 a panel in the bottom-left corner, Character
              view at 100, 200 and 50 percent: the stage on the screen with its log
              line; a mid-screen switch moves nothing and logs no such line
character-view-live.1 fold, hide and the view switch keep the one
              top-right corner, on a pack and on the built-in skin
character-view-live.2 the tray menu on a right click, a drag, and the
              place kept across a restart
character-view-live.3 the chord mid-drag: the drag ends at its spot,
              the place kept is that spot, the bar not up over the fade
character-view-live.4 no caption painted in the stage's top rows across
              repeated view switches, and no stray window left up
character-click-through.1 the window regions pass what is not drawn,
              a chip on a rest, one answer per ask from the box
character-lock-removed.1 old `locked`/`stageLocked` keys dropped, no
              lock item in the tray, the character drags at once
hud-quests-gauges.1 gauge cards, quest list, swipe delete, IN USE,
              visibility in Panel view and hidden, the list folded
visor-bend.1  windows at the screen's left, centre and right: the bent
              windows drawn and hit where they are shown
loading-screen.1 the BREACHING screen at start: placement, sequence
              and the animations-off start
hud-flatline.1 a 5 h window run out: the full screen, its menu, a pick
              and the 60 s close; the gauges after a usage ask
host-supervisor.1 the real host in a throwaway root: killed three times
              in 10 min it is not started again; the checker's give-up; no orphan
host-supervisor.2 a failing look, a failing step: cargo Tier 0
              (host::lookscan, host::act); a broken overlay-step.ps1
              end to end stays by hand

Stays by hand: how any of it looks (art, colours, curve, fade tear), the real
tooltip (it needs a real pointer's enter), the real chord through
RegisterHotKey, the real tray, the unmask line (silent under the drive), a
second monitor, 150% DPI, a real click through to the desktop, Record mode.
Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')
$script:Exe = $Exe
$script:Repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

# what the kit's LiveWin does not read: the z-order of a process's windows, the
# work area, a window's region and its style and owner
if (-not ('CharWin' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class CharWin {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint a, uint b, out RECT r, uint c);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern uint GetDpiForSystem();
    [DllImport("user32.dll")] static extern int GetWindowRgn(IntPtr h, IntPtr rgn);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
    [DllImport("gdi32.dll")] static extern IntPtr CreateRectRgn(int a, int b, int c, int d);
    [DllImport("gdi32.dll")] static extern bool PtInRegion(IntPtr rgn, int x, int y);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    // a process's top-level windows, the top of the z-order first
    public static long[] ZOrder(int pid) {
        var all = new List<long>();
        EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) all.Add(h.ToInt64()); return true; }, IntPtr.Zero);
        return all.ToArray();
    }
    // x, y, w, h of the primary work area, in physical pixels
    public static int[] WorkArea() {
        var was = SetThreadDpiAwarenessContext(new IntPtr(-4));
        try { RECT r; SystemParametersInfo(0x30, 0, out r, 0); return new[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top }; }
        finally { SetThreadDpiAwarenessContext(was); }
    }
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    // a sampler thread: every 3 ms for `ms`, how many of the process's visible windows are bar-sized
    // (60 to 200 wide, 34 or less high); the stopwatch timestamp and the count of each
    static List<long[]> _log;
    static System.Threading.Thread _th;
    public static void BarWatch(int pid, int ms) {
        _log = new List<long[]>();
        _th = new System.Threading.Thread(() => {
            SetThreadDpiAwarenessContext(new IntPtr(-4));
            long end = System.Diagnostics.Stopwatch.GetTimestamp() + ms * System.Diagnostics.Stopwatch.Frequency / 1000;
            while (System.Diagnostics.Stopwatch.GetTimestamp() < end) {
                int n = 0, bw = 0, bh = 0, wide = 0;
                long at = System.Diagnostics.Stopwatch.GetTimestamp();
                EnumWindows((h, l) => {
                    uint p; GetWindowThreadProcessId(h, out p);
                    if (p == pid && IsWindowVisible(h)) {
                        RECT r; GetWindowRect(h, out r);
                        int w = r.Right - r.Left, hh = r.Bottom - r.Top;
                        if (w >= 60 && w <= 200 && hh > 0 && hh <= 34) { n++; bw = w; bh = hh; }
                        else if (w >= 300 && hh >= 250) wide++;
                    }
                    return true;
                }, IntPtr.Zero);
                _log.Add(new long[] { at, n, bw, bh, wide });
                System.Threading.Thread.Sleep(3);
            }
        });
        _th.IsBackground = true;
        _th.Start();
    }
    public static long[][] BarWatchEnd() { _th.Join(); return _log.ToArray(); }
    // pixels a unit on the primary display: 1.25 at 125 percent
    public static double Scale() {
        var was = SetThreadDpiAwarenessContext(new IntPtr(-4));
        try { return GetDpiForSystem() / 96.0; }
        finally { SetThreadDpiAwarenessContext(was); }
    }
    // the window's region: -1 none, else 1 when (x, y), window-relative, is in it, 0 when not
    public static int InRegion(long hwnd, int x, int y) {
        var rgn = CreateRectRgn(0, 0, 0, 0);
        try {
            int k = GetWindowRgn(new IntPtr(hwnd), rgn);
            if (k == 0) return -1;
            return PtInRegion(rgn, x, y) ? 1 : 0;
        } finally { DeleteObject(rgn); }
    }
    public static int Style(long hwnd) { return GetWindowLong(new IntPtr(hwnd), -16); }
    public static long Owner(long hwnd) { return GetWindow(new IntPtr(hwnd), 4).ToInt64(); }
}
'@
}

# ---- helpers ---------------------------------------------------------------

# the kit's drive and ui readers, with a retry: the panel holds its files open for a moment as it takes or
# writes them (Test-Path on the drive file once threw 'Access is denied', the ui file reads null mid-write)
$script:KitSendDrive = ${function:Send-LiveDrive}
$script:KitGetUi = ${function:Get-LiveUi}
function Send-LiveDrive {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)]$Line, [int]$SettleMs = 400, [int]$TakenMs = 5000)
    foreach ($try in 1..4) {
        try { return (& $script:KitSendDrive -Overlay $Overlay -Line $Line -SettleMs $SettleMs -TakenMs $TakenMs) }
        catch {
            if ($try -eq 4 -or "$_" -notmatch 'denied|being used|in use') { throw }
            Start-Sleep -Milliseconds 300
        }
    }
}
function Get-LiveUi {
    param([Parameter(Mandatory)]$Overlay)
    foreach ($try in 1..5) {
        $u = & $script:KitGetUi $Overlay
        if ($u -or -not (Test-Path -LiteralPath $Overlay.UiFile)) { return $u }
        Start-Sleep -Milliseconds 150
    }
    $null
}

function New-CharRows {
    @((New-LiveRow -Title 'char idle' -Status 'idle' -Project 'alpha'),
        (New-LiveRow -Title 'char busy' -Status 'busy' -Project 'beta' -Prompt 'building the thing'),
        (New-LiveRow -Title 'char waiting' -Status 'waiting' -Project 'gamma'))
}

# a usage header: Claude's 5 h and week windows at the given percents
function New-CharUsage {
    param([int]$Five = 40, [int]$Week = 20, [int64]$FiveResets = 0)
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    if ($FiveResets -le 0) { $FiveResets = $now + 5 * 3600000 }
    @(@{ provider = 'claude'; status = 'ok'; stale = $false; windows = @(
                @{ label = '5h'; percent = $Five; limited = ($Five -ge 100); severity = 'ok'; resetsAt = $FiveResets },
                @{ label = 'week'; percent = $Week; limited = $false; severity = 'ok'; resetsAt = ($now + 3 * 86400000) }) })
}

# a pack made from the default one, under the id given (skin.json's id and name changed)
function New-CharPack {
    param($Sb, [string]$Id)
    Copy-LiveSkin $Sb (Join-Path $script:Repo 'skins\default')
    $dst = Join-Path $Sb.Data "skins\$Id"
    if (Test-Path -LiteralPath $dst) { Remove-Item -LiteralPath $dst -Recurse -Force }
    Rename-Item -LiteralPath (Join-Path $Sb.Data 'skins\default') -NewName $Id
    $f = Join-Path $dst 'skin.json'
    $j = [IO.File]::ReadAllText($f) | ConvertFrom-Json
    $j.id = $Id
    $j.name = $Id
    [IO.File]::WriteAllText($f, ($j | ConvertTo-Json -Depth 8))
    $dst
}

# a two-face pack (idle and pleased, one frame each) whose art stands in two places,
# the second higher and to the right of the first (overlapping it), so a face change
# moves the art's top and the pointer resting on the first art is still on the character
function New-CharFacePack {
    param($Sb, [string]$Id)
    $dst = New-CharPack $Sb $Id
    $moods = Join-Path $dst 'moods'
    Get-ChildItem -LiteralPath $moods | Where-Object { $_.BaseName -notin 'idle', 'pleased' } | Remove-Item -Force
    $f = Join-Path $dst 'skin.json'
    $j = [IO.File]::ReadAllText($f) | ConvertFrom-Json
    $j.moods = @('idle', 'pleased')
    $j.fallback = [pscustomobject]@{ ready = 'idle'; sad = 'idle'; angry = 'idle'; scared = 'idle'; smug = 'pleased' }
    $j.tray = [pscustomobject]@{ mood = 'idle'; frame = 0; crop = @(60, 60, 160, 160) }
    [IO.File]::WriteAllText($f, ($j | ConvertTo-Json -Depth 8))
    $meta = '{"frames":1,"fps":1,"w":320,"h":256,"cols":1,"play":"loop"}'
    foreach ($m in @(@('idle', 90, 100, 120, 150), @('pleased', 114, 70, 120, 150))) {
        [IO.File]::WriteAllText((Join-Path $moods "$($m[0]).json"), $meta)
        $bm = New-Object System.Drawing.Bitmap 320, 256
        $g = [System.Drawing.Graphics]::FromImage($bm)
        $g.Clear([System.Drawing.Color]::Transparent)
        $g.FillRectangle([System.Drawing.Brushes]::OrangeRed, $m[1], $m[2], $m[3], $m[4])
        $g.Dispose()
        $bm.Save((Join-Path $moods "$($m[0]).png"), [System.Drawing.Imaging.ImageFormat]::Png)
        $bm.Dispose()
    }
    $dst
}

# the overlay's own state file, parsed ($null when absent)
function Get-CharState {
    param($Ov)
    $f = Join-Path $Ov.Data 'overlay-state.json'
    try { [IO.File]::ReadAllText($f) | ConvertFrom-Json } catch { $null }
}

function Write-CharState {
    param($Sb, [hashtable]$State)
    [IO.File]::WriteAllText((Join-Path $Sb.Data 'overlay-state.json'), (ConvertTo-Json $State -Compress))
}

# the visible window at drawn.pos[i] (the largest when several stand there), $null when none
function Get-CharWin {
    param($Ov, $U, [int]$Index)
    $p = @($U.drawn.pos[$Index])
    @(Get-LiveWindows $Ov -Visible | Where-Object { $_.X -eq $p[0] -and $_.Y -eq $p[1] } | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1)[0]
}

function Format-CharRect { param($W) if ($W) { "$($W.X),$($W.Y) $($W.W)x$($W.H)" } else { 'none' } }

# the window is wholly inside the rectangle (x, y, w, h)
function Test-CharInside {
    param($W, [int[]]$R, [int]$Slack = 0)
    $W.X -ge ($R[0] - $Slack) -and $W.Y -ge ($R[1] - $Slack) -and ($W.X + $W.W) -le ($R[0] + $R[2] + $Slack) -and ($W.Y + $W.H) -le ($R[1] + $R[3] + $Slack)
}

# the overlay's own log has a line matching
function Test-CharLog {
    param($Ov, [string]$Pattern)
    $t = Read-LiveFile $Ov.LogFile
    [bool]($t -and ($t -match $Pattern))
}

function Get-CharLogCount {
    param($Ov, [string]$Pattern)
    $t = Read-LiveFile $Ov.LogFile
    if (-not $t) { return 0 }
    @([regex]::Matches($t, $Pattern)).Count
}

# the overlay-cmd lines with the verb
function Get-CharCmdCount {
    param($Ov, [string]$Verb)
    $t = Read-LiveFile (Join-Path $Ov.Data 'overlay-cmd')
    if (-not $t) { return 0 }
    @([regex]::Matches($t, "(?m)\s$([regex]::Escape($Verb))\b")).Count
}

# polls the overlay's state file until the predicate holds (a scriptblock of the parsed file), $null on a timeout
function Wait-CharState {
    param($Ov, [scriptblock]$Pred, [int]$Timeout = 4000)
    $t = [Diagnostics.Stopwatch]::StartNew()
    do {
        $s = Get-CharState $Ov
        if ($s -and (& $Pred $s)) { return $s }
        Wait-LiveMs $Ov 200
    } while ($t.ElapsedMilliseconds -lt $Timeout)
    $null
}

function Test-CharKey { param($Obj, [string]$Name) [bool]($Obj -and ($Obj.PSObject.Properties.Name -contains $Name)) }

# the same sandbox started again on the state file it left (no -State), the panel settled
function Restart-CharOverlay {
    param($Ov, [switch]$SceneSeam, [scriptblock]$Between)
    $null = Stop-LiveOverlay $Ov
    if ($Between) { & $Between }
    $a = @{ Sandbox = $Ov.Sandbox; Exe = $script:Exe }
    if ($Ov.Env) { $a.Env = $Ov.Env }
    if ($SceneSeam) { $a.SceneSeam = $true }
    Start-LiveOverlay @a
}

# the window captured once it has drawn (the loading screen runs first, about 3 s after a start or a
# switch into Character view): polled up to -Timeout ms, the last frame returned when it never does
function Get-CharShot {
    param($Ov, $Win, [string]$Png, [int]$Timeout = 8000)
    $t = [Diagnostics.Stopwatch]::StartNew()
    do {
        $bm = Save-LiveCapture $Win.Hwnd
        if (-not (Test-LiveBlank $bm)) { break }
        if ($t.ElapsedMilliseconds -ge $Timeout) { break }
        $bm.Dispose()
        Wait-LiveMs $Ov 300
    } while ($true)
    if ($Png) { $bm.Save($Png, [System.Drawing.Imaging.ImageFormat]::Png) }
    $bm
}

# a rest on a row (the fake pointer) until its chip is up: tried up to three times, the chip's key returned
function Get-CharChip {
    param($Ov, [string]$Key)
    foreach ($try in 1..4) {
        $null = Send-LiveDrive $Ov 'hover -' -SettleMs 700
        $null = Send-LiveDrive $Ov "hover $Key" -SettleMs (1300 + 400 * $try)
        $x = Get-LiveUi $Ov
        if ($x.drawn.chip -eq $Key) { break }
    }
    "$($x.drawn.chip)"
}

# watches the 280x80 loading window for -ForMs after a start: when it is first and last seen, its rect,
# and up to six non-blank frames captured about 500 ms apart (a blank capture is retried, counted in Blank; the caller disposes the frames)
function Watch-CharLoading {
    param($Ov, [int]$ForMs = 9000)
    $r = [ordered]@{ First = -1; Last = -1; Rect = $null; Blank = 0; Frames = New-Object System.Collections.ArrayList }
    $t = [Diagnostics.Stopwatch]::StartNew()
    $nextShot = 0
    $nextSnap = 0
    while ($t.ElapsedMilliseconds -lt $ForMs) {
        if ($t.ElapsedMilliseconds -ge $nextSnap) { Write-LiveSnap $Ov.Sandbox; $nextSnap += 1000 }
        # LOAD_W x LOAD_H units (hud.rs), 280x80 at one pixel a unit: found by its 3.5 to 1 shape at the display's scale
        $w = @(Get-LiveWindows $Ov -Visible | Where-Object { $_.W -ge 280 -and $_.H -ge 80 -and [Math]::Abs($_.W / $_.H - 3.5) -lt 0.06 } | Select-Object -First 1)[0]
        if ($w) {
            if ($r.First -lt 0) { $r.First = [int]$t.ElapsedMilliseconds }
            $r.Last = [int]$t.ElapsedMilliseconds
            $r.Rect = $w
            if ($t.ElapsedMilliseconds -ge $nextShot -and $r.Frames.Count -lt 6) {
                $bm = Save-LiveCapture $w.Hwnd
                if (Test-LiveBlank $bm) { $bm.Dispose(); $r.Blank++; $nextShot = $t.ElapsedMilliseconds + 150 }
                else { $null = $r.Frames.Add($bm); $nextShot = $t.ElapsedMilliseconds + 500 }
            }
        } elseif ($r.First -ge 0) { break }
        Start-Sleep -Milliseconds 40
    }
    [pscustomobject]$r
}

# a normal start: the rows, a state (Panel view unless -Character), the character view settled
function Start-CharOverlay {
    param($Sb, [switch]$Character, [hashtable]$State = @{}, [hashtable]$Env, [switch]$SceneSeam, [int]$SettleMs = 1500)
    $st = @{ disguise = (-not $Character); x = 800; y = 100 }
    foreach ($k in $State.Keys) { $st[$k] = $State[$k] }
    $a = @{ Sandbox = $Sb; Exe = $script:Exe; State = $st; SettleMs = $SettleMs }
    if ($Env) { $a.Env = $Env }
    if ($SceneSeam) { $a.SceneSeam = $true }
    Start-LiveOverlay @a
}

# Panel view <-> Character view by the tray's items
function Switch-CharView {
    param($Ov, [bool]$Character)
    $name = if ($Character) { 'character-view' } else { 'panel-view' }
    $null = Send-LiveDrive $Ov "menu $name" -SettleMs 2500
    Wait-LiveUi $Ov ([scriptblock]::Create("param(`$u) `$u.drawn -and ([bool]`$u.drawn.hud) -eq `$$Character")) -Timeout 5000
}

# ---- the host's helpers (host-supervisor.1) --------------------------------

# polls the scriptblock until it answers true; false on a timeout
function Wait-CharUntil {
    param([scriptblock]$Pred, [int]$Timeout = 10000)
    $t = [Diagnostics.Stopwatch]::StartNew()
    do {
        if (& $Pred) { return $true }
        Start-Sleep -Milliseconds 150
    } while ($t.ElapsedMilliseconds -lt $Timeout)
    $false
}

# the child processes of a pid, each as @{ Id; Name }
function Get-CharKids {
    param([int]$ParentId)
    @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$ParentId" -ErrorAction SilentlyContinue | ForEach-Object { [pscustomobject]@{ Id = [int]$_.ProcessId; Name = "$($_.Name)" } })
}

function Test-CharAlive { param([int]$ProcId) [bool](Get-Process -Id $ProcId -ErrorAction SilentlyContinue) }

# `chatq-overlay.exe --host <data>` on the sandbox, cloaked, no tray, nothing in front, the home the
# sandbox's own and the claude, codex and gh paths at nothing: no login, no network, no real chat read
function Start-CharHost {
    param($Sb, [string]$ExePath)
    $psi = [Diagnostics.ProcessStartInfo]::new($ExePath, ('--host "' + $Sb.Data + '"'))
    $psi.UseShellExecute = $false
    $psi.WorkingDirectory = $Sb.Data
    foreach ($k in 'CHATQ_CLOAK', 'CHATQ_NOTRAY', 'CHATQ_NOFRONT') { $psi.Environment[$k] = '1' }
    foreach ($k in 'CHATQ_PANEL_DRIVE', 'CHATQ_PANEL_SCENE', 'CHATQ_RUST_HOST', 'CHATQ_ALLPARTS') { if ($psi.Environment.ContainsKey($k)) { $null = $psi.Environment.Remove($k) } }
    $home2 = Join-Path $Sb.Root 'home'
    New-Item -ItemType Directory -Force $home2 | Out-Null
    $psi.Environment['USERPROFILE'] = $home2
    $psi.Environment['HOME'] = $home2
    $psi.Environment['CLAUDE_CONFIG_DIR'] = $Sb.Claude
    $psi.Environment['CODEX_HOME'] = (Join-Path $home2 '.codex')
    $psi.Environment['GEMINI_CLI_HOME'] = (Join-Path $home2 'gemini-cli')
    foreach ($k in 'CHATQ_CLAUDE', 'CHATQ_CODEX', 'CHATQ_ANTIGRAVITY', 'CHATQ_GH') { $psi.Environment[$k] = (Join-Path $Sb.Root 'none.exe') }
    [Diagnostics.Process]::Start($psi)
}

# ---- the scenarios ---------------------------------------------------------

$sc = [ordered]@{}

$sc['hud-bar.1'] = @{ What = 'the bar in Character view up on the hover, inside the stage, its right end at the art; Panel view bar over its panel'; Run = {
        $sb = New-LiveSandbox 'bar1'
        Write-LiveSnap $sb -Rows (New-CharRows)
        $ov = Start-CharOverlay $sb -Character
        $u = Get-LiveUi $ov
        Check 'hud-bar.1' ([bool]$u.drawn.hud) 'Character view up'
        Check 'hud-bar.1' (-not [bool]$u.drawn.visible[2]) 'Character view at rest: the bar is not up'
        # the bar can wait out the loading screen: the rest is tried again until the bar's window stands
        foreach ($try in 1..4) {
            $null = Send-LiveDrive $ov 'hover hud' -SettleMs 1200
            $u = Get-LiveUi $ov
            $stage = Get-CharWin $ov $u 0
            $bar = Get-CharWin $ov $u 2
            if ($u.drawn.visible[2] -and $bar) { break }
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 800
        }
        Check 'hud-bar.1' ([bool]$u.drawn.visible[2] -and [bool]$bar) "on the character the bar is up: bar $(Format-CharRect $bar), stage $(Format-CharRect $stage)"
        if ($bar -and $stage) {
            Check 'hud-bar.1' (Test-CharInside $bar @($stage.X, $stage.Y, $stage.W, $stage.H)) 'the bar lies inside the stage window'
            Check 'hud-bar.1' ($bar.W -gt (2 * $bar.H)) "the bar is a strip: $($bar.W)x$($bar.H)"
            Check 'hud-bar.1' (($bar.X + $bar.W) -le ($stage.X + $stage.W)) "its right end ($($bar.X + $bar.W)) is no further right than the stage's ($($stage.X + $stage.W))"
            $shot = Save-LiveCapture $bar.Hwnd (Join-Path $sb.Shots 'bar-character.png')
            Check 'hud-bar.1' (-not (Test-LiveBlank $shot)) 'the bar draws (its capture is not blank)'
            $shot.Dispose()
        }
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 1200
        $u = Get-LiveUi $ov
        Check 'hud-bar.1' (-not [bool]$u.drawn.visible[2]) 'the pointer off the character: the bar is down again'
        # Panel view: the bar stays up over its panel
        $u = Switch-CharView $ov $false
        Check 'hud-bar.1' ([bool]$u) 'back in Panel view'
        $u = Get-LiveUi $ov
        $panel = Get-CharWin $ov $u 0
        $bar = Get-CharWin $ov $u 2
        Check 'hud-bar.1' ([bool]$u.drawn.visible[2] -and [bool]$bar -and [bool]$panel) "Panel view: the bar is up at rest: bar $(Format-CharRect $bar), panel $(Format-CharRect $panel)"
        if ($bar -and $panel) {
            Check 'hud-bar.1' (Test-CharInside $bar @($panel.X, $panel.Y, $panel.W, $panel.H)) 'Panel view: the bar lies on its panel'
        }
        Hand 'hud-bar.1' 'Record mode (it stops the live overlay): by hand'
        $null = Stop-LiveOverlay $ov } }

$sc['hud-bar.2'] = @{ What = 'Panel view, the pointer on a bar button: the bar above the panel, the click lands'; Run = {
        $sb = New-LiveSandbox 'bar2'
        Write-LiveSnap $sb -Rows (New-CharRows)
        $ov = Start-CharOverlay $sb
        $u = Get-LiveUi $ov
        $barW = Get-CharWin $ov $u 2
        $panelW = Get-CharWin $ov $u 0
        Check 'hud-bar.2' ([bool]$barW -and [bool]$panelW) "Panel view: bar $(Format-CharRect $barW) over panel $(Format-CharRect $panelW)"
        $null = Send-LiveDrive $ov 'hover bar' -SettleMs 1500
        $z = [CharWin]::ZOrder($ov.Pid)
        $iBar = [array]::IndexOf($z, [int64]$barW.Hwnd)
        $iPanel = [array]::IndexOf($z, [int64]$panelW.Hwnd)
        Check 'hud-bar.2' ($iBar -ge 0 -and $iPanel -ge 0 -and $iBar -lt $iPanel) "z-order: the bar (#$iBar) above the panel (#$iPanel) with the pointer on it"
        $wins = @(Get-LiveWindows $ov -All)
        $above = @()
        for ($i = 0; $i -lt $iBar; $i++) { $h = $z[$i]; $above += @($wins | Where-Object { [int64]$_.Hwnd -eq $h -and $_.Visible }) }
        Check 'hud-bar.2' ($above.Count -eq 0) "no visible window of the overlay is above the bar ($($above.Count))"
        $before = Get-CharCmdCount $ov 'queue-show'
        $null = Send-LiveDrive $ov 'click max' -SettleMs 700
        Check 'hud-bar.2' ((Get-CharCmdCount $ov 'queue-show') -eq ($before + 1)) 'the click lands: the queue button sent `queue-show` to the host'
        $z = [CharWin]::ZOrder($ov.Pid)
        $iBar = [array]::IndexOf($z, [int64]$barW.Hwnd)
        $iPanel = [array]::IndexOf($z, [int64]$panelW.Hwnd)
        Check 'hud-bar.2' ($iBar -ge 0 -and $iBar -lt $iPanel) 'after the click the bar is still above the panel'
        $u = Get-LiveUi $ov
        Check 'hud-bar.2' ([bool]$u.drawn.visible[2]) 'the bar is still up'
        Hand 'hud-bar.2' 'a real pointer resting on the real bar until the real tooltip shows (the drive has no pointer enter, so no tip)'
        $null = Stop-LiveOverlay $ov } }

$sc['hud-bar.3'] = @{ What = 'a face change leaves the bar up where the pointer is; the click lands'; Run = {
        $sb = New-LiveSandbox 'bar3'
        $null = New-CharFacePack $sb 'faces'
        Write-LiveSnap $sb -Rows (New-CharRows)
        $ov = Start-CharOverlay $sb -Character -SceneSeam -State @{ skin = 'faces' }
        $u = Get-LiveUi $ov
        Check 'hud-bar.3' ($u.drawn.skin -eq 'faces' -and [bool]$u.drawn.hud) "the 2-face pack worn in Character view: skin=$($u.drawn.skin)"
        $barAt = {
            param($mood)
            $null = Send-LiveScene $ov $(if ($mood) { "mood $mood" } else { 'mood -' }) -SettleMs 1200
            $null = Send-LiveDrive $ov 'hover hud' -SettleMs 1200
            $x = Get-LiveUi $ov
            $b = Get-CharWin $ov $x 2
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 900
            $b
        }
        $idleBar = & $barAt 'idle'
        $pleasedBar = & $barAt 'pleased'
        Check 'hud-bar.3' ([bool]$idleBar -and [bool]$pleasedBar -and ($idleBar.X -ne $pleasedBar.X -or $idleBar.Y -ne $pleasedBar.Y)) "premise: the two faces put the bar in two places: idle $(Format-CharRect $idleBar), pleased $(Format-CharRect $pleasedBar)"
        # idle face, pointer on the character, the bar up; then the face changes under it
        $null = Send-LiveScene $ov 'mood idle' -SettleMs 1200
        $null = Send-LiveDrive $ov 'hover hud' -SettleMs 1200
        $up = Get-CharWin $ov (Get-LiveUi $ov) 2
        $null = Send-LiveScene $ov 'mood pleased' -SettleMs 1500
        # overlay-ui.json is written after a drive file, not a scene one: read the windows themselves
        $now = @(Get-LiveWindows $ov -Visible | Where-Object { $_.W -eq $up.W -and $_.H -lt 40 } | Select-Object -First 1)[0]
        if (-not $now) { $now = @(Get-LiveWindows $ov -Visible | Where-Object { $_.H -lt 40 -and $_.W -gt 60 } | Select-Object -First 1)[0] }
        Check 'hud-bar.3' ([bool]$up -and [bool]$now -and $up.X -eq $now.X -and $up.Y -eq $now.Y) "the face changed under the pointer: the bar stays at $(Format-CharRect $up) (now $(Format-CharRect $now))"
        $before = Get-CharCmdCount $ov 'queue-show'
        $null = Send-LiveDrive $ov 'click max' -SettleMs 700
        Check 'hud-bar.3' ((Get-CharCmdCount $ov 'queue-show') -eq ($before + 1)) 'the click on the bar lands after the face change'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 900
        $null = Send-LiveDrive $ov 'hover hud' -SettleMs 1200
        $new = Get-CharWin $ov (Get-LiveUi $ov) 2
        Check 'hud-bar.3' ([bool]$new -and ($new.X -ne $up.X -or $new.Y -ne $up.Y)) "off the character and on again the bar takes the new face's art: $(Format-CharRect $new)"
        $null = Stop-LiveOverlay $ov } }

$sc['hud-demo.1'] = @{ What = 'the demo patch brings the 5 h reset in 6 s and the badge plays its level-up on the gauge window'; Run = {
        $sb = New-LiveSandbox 'demo1'
        Write-LiveSnap $sb -Rows (New-CharRows) -Header @{ usage = (New-CharUsage -Five 40 -Week 20) }
        $ov = Start-CharOverlay $sb -Character -SceneSeam
        $u = Get-LiveUi $ov
        $g = Get-CharWin $ov $u 6
        Check 'hud-demo.1' ([bool]$g -and ($u.drawn.gauges -contains 'usage:claude')) "the Claude gauge window is up: $(Format-CharRect $g)"
        $frame = {
            $bm = Save-LiveCapture $g.Hwnd
            $bm
        }
        $base = & $frame
        $stable = & $frame
        Check 'hud-demo.1' (-not (Test-LiveDiffers $base $stable)) 'at rest the gauge window is steady (two frames alike)'
        $null = Send-LiveScene $ov 'patch {"usage":[{"provider":"Claude","window":"5h","resetsIn":0.1}]}' -SettleMs 200
        # the reset comes in 6 s; the badge punches and flips about it, floods 2.4 s after
        # it (bars::level_at) and has ended 7.6 s after; frames at those marks
        $t0 = [Diagnostics.Stopwatch]::StartNew()
        $marks = [ordered]@{ pre = 3.5; punch = 7.0; flood = 10.0; done = 20.0; done2 = 21.0 }
        $f = @{}
        foreach ($k in $marks.Keys) {
            while ($t0.ElapsedMilliseconds -lt ($marks[$k] * 1000)) { Wait-LiveMs $ov 200 }
            $f[$k] = & $frame
            $f[$k].Save((Join-Path $sb.Shots "gauge-$k.png"), [System.Drawing.Imaging.ImageFormat]::Png)
        }
        $d = { param($a, $b) (Get-LiveDiff $f[$a] $f[$b]).Count }
        Check 'hud-demo.1' ((& $d 'pre' 'punch') -gt 200) "the reset's punch and flip change the badge: $(& $d 'pre' 'punch') pixels"
        Check 'hud-demo.1' ((& $d 'punch' 'flood') -gt 200) "the flood draws over it: $(& $d 'punch' 'flood') pixels"
        Check 'hud-demo.1' ((& $d 'flood' 'done') -gt 200) "the flood is gone by the end: $(& $d 'flood' 'done') pixels"
        Check 'hud-demo.1' ((& $d 'done' 'done2') -eq 0) 'the gauge window settles, a second later it is the same'
        Check 'hud-demo.1' ((& $d 'pre' 'done') -gt 0) "the badge ends on the next level: $(& $d 'pre' 'done') pixels from before"
        Check 'hud-demo.1' (Test-CharLog $ov 'ui scene: patch|ui: scene') 'the patch was taken (the seam logged it)'
        foreach ($k in @($f.Keys)) { $f[$k].Dispose() }
        $base.Dispose(); $stable.Dispose()
        Hand 'hud-demo.1' 'the look of the flood and the punch (frames kept in shots\gauge-*.png)'
        $null = Stop-LiveOverlay $ov } }

$sc['panel-character-view.1'] = @{ What = 'the chord, the tray items, the state keys, a pack picked, restarts and the 0.11.11 state migrated'; Run = {
        $id = 'panel-character-view.1'
        $sb = New-LiveSandbox 'view1'
        $null = New-CharPack $sb 'mini'
        Write-LiveSnap $sb -Rows (New-CharRows)
        $t0 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $ov = Start-CharOverlay $sb
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.hud) 'a state with disguise true starts in Panel view (no HUD)'
        # the chord out of Panel view
        $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 1000
        $null = Wait-CharUntil -Timeout 10000 -Pred { [bool](Get-LiveUi $ov).drawn.hud }
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.hud) 'the chord: out of Panel view, the HUD is up'
        $st = Wait-CharState $ov { param($s) $s.disguise -eq $false }
        Check $id ([bool]$st -and -not (Test-CharKey $st 'disguiseAt')) "state: disguise false and no disguiseAt ($(if ($st) { ConvertTo-Json $st -Compress }))"
        # and back in
        $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.hud) 'the chord again: back in Panel view, no HUD'
        $st = Wait-CharState $ov { param($s) $s.disguise -eq $true }
        $t1 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        Check $id ([bool]$st -and (Test-CharKey $st 'disguiseAt') -and [int64]$st.disguiseAt -ge $t0 -and [int64]$st.disguiseAt -le $t1) "state: disguise true, disguiseAt $($st.disguiseAt) within the run"
        # a pack picked from Skin lets the disguise go and is worn
        $null = Send-LiveDrive $ov 'menu skin mini' -SettleMs 2500
        $u = Get-LiveUi $ov
        $st = Wait-CharState $ov { param($s) $s.skin -eq 'mini' -and $s.disguise -eq $false }
        Check $id ([bool]$st -and [bool]$u.drawn.hud -and $u.drawn.skin -eq 'mini') "a pack picked from Skin: worn in Character view (skin=$($u.drawn.skin), state $(if ($st) { ConvertTo-Json $st -Compress }))"
        # the tray's Panel view item: the pick stays in the state
        $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
        $u = Get-LiveUi $ov
        $st = Wait-CharState $ov { param($s) $s.disguise -eq $true }
        Check $id ([bool]$st -and $st.skin -eq 'mini' -and -not [bool]$u.drawn.hud) 'the tray Panel view item: disguise true and the pick (mini) kept in the state'
        # restart in Panel view
        $ov = Restart-CharOverlay $ov
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.hud) 'restarted: still in Panel view'
        $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.hud -and $u.drawn.skin -eq 'mini') "the tray Character view item: the HUD wears the pick (skin=$($u.drawn.skin))"
        $ov = Restart-CharOverlay $ov
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.hud -and $u.drawn.skin -eq 'mini') 'restarted in Character view: it comes up there, the pick worn'
        # the earlier 0.11.11 state: skin default, the pack in unmask, since unmaskAt
        $ov = Restart-CharOverlay $ov -Between { Write-CharState $sb @{ skin = 'default'; unmask = 'mini'; unmaskAt = $t0; x = 800; y = 100; locked = $true; stageLocked = $false; hidden = $false; collapsed = $false } }
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.hud) 'the 0.11.11 state (unmask) starts in Panel view'
        $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.hud -and $u.drawn.skin -eq 'mini') "the chord out of it wears the migrated pack (skin=$($u.drawn.skin))"
        $st = Wait-CharState $ov { param($s) $s.skin -eq 'mini' -and $s.disguise -eq $false }
        Check $id ([bool]$st -and -not (Test-CharKey $st 'unmask') -and -not (Test-CharKey $st 'unmaskAt') -and -not (Test-CharKey $st 'locked') -and -not (Test-CharKey $st 'stageLocked')) "saved again: unmask, unmaskAt, locked and stageLocked gone ($(if ($st) { ConvertTo-Json $st -Compress }))"
        Hand $id 'the real Ctrl+Alt+Shift+D through RegisterHotKey, the real tray menu, and the line "Out of Panel view after 1 min." (the drive says no lines)'
        $null = Stop-LiveOverlay $ov } }

$sc['panel-character-view.2'] = @{ What = 'the tray items and the chord toggle the view on the built-in skin and on a pack, never greyed'; Run = {
        $id = 'panel-character-view.2'
        foreach ($skin in 'default', 'faces') {
            $sb = New-LiveSandbox "view2-$skin"
            if ($skin -ne 'default') { $null = New-CharFacePack $sb $skin }
            Write-LiveSnap $sb -Rows (New-CharRows)
            $ov = Start-CharOverlay $sb -State @{ skin = $skin }
            $u = Get-LiveUi $ov
            Check $id (-not [bool]$u.drawn.hud) "[$skin] starts in Panel view"
            $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
            $u = Get-LiveUi $ov
            Check $id ([bool]$u.drawn.hud) "[$skin] the tray's Character view item was taken (a greyed item is skipped by the drive): HUD up"
            $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
            $u = Get-LiveUi $ov
            Check $id (-not [bool]$u.drawn.hud) "[$skin] the tray's Panel view item was taken: HUD gone"
            $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 2500
            $u = Get-LiveUi $ov
            Check $id ([bool]$u.drawn.hud) "[$skin] the chord toggles in: HUD up"
            $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 2500
            $u = Get-LiveUi $ov
            Check $id (-not [bool]$u.drawn.hud) "[$skin] the chord toggles back: HUD gone"
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'the real tray and the real chord (RegisterHotKey), and the unmask line the skin says on the switch'
    } }

$sc['panel-character-view.3'] = @{ What = 'the tray menu opens in Character view and shuts; the switch with animations on and off'; Run = {
        $id = 'panel-character-view.3'
        $sb = New-LiveSandbox 'view3'
        Write-LiveSnap $sb -Rows (New-CharRows)
        $ov = Start-CharOverlay $sb -Character
        $before = @(Get-LiveWindows $ov -Visible)
        $null = Send-LiveDrive $ov 'right' -SettleMs 800
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.menu.open) 'the tray menu opens in Character view'
        $mw = @(Get-LiveWindows $ov -Visible)
        $menu = @($mw | Where-Object { $h = $_.Hwnd; -not @($before | Where-Object { $_.Hwnd -eq $h }) } | Select-Object -First 1)[0]
        Check $id ([bool]$menu) "a menu window is up ($($before.Count) -> $($mw.Count) visible windows): $(Format-CharRect $menu)"
        if ($menu) {
            $bm = Save-LiveCapture $menu.Hwnd (Join-Path $sb.Shots 'tray-menu.png')
            Check $id (-not (Test-LiveBlank $bm)) "the menu draws: $(Format-CharRect $menu), $((Get-LivePixelStats $bm).Distinct) colours"
            $bm.Dispose()
        } else { Check $id $false 'no menu window found at drawn.pos[13..]' }
        $null = Send-LiveDrive $ov 'menu-close' -SettleMs 500
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.menu.open) 'the menu shuts'
        # the switch with animations on
        $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 0
        Wait-LiveMs $ov 2500
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.hud) 'animations on: the chord switched to Panel view'
        # and with Settings' Animations off
        Write-LiveSnap $sb -Config @{ animations = 'off' }
        Wait-LiveMs $ov 1500
        $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.hud) 'animations off: the chord still switches (to Character view), the fade the same'
        $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.hud) 'animations off: the tray item switches back'
        Hand $id 'tear on the real compositor during the 150 ms fade, the radio dots and the right-aligned chord by eye, and Windows'' own Show animations setting'
        $null = Stop-LiveOverlay $ov } }

$sc['character-stage-clamp.1'] = @{ What = 'a panel in the bottom-left corner, Character view at 100/200/50 percent: the stage on the screen, logged; mid-screen moves nothing'; Run = {
        $id = 'character-stage-clamp.1'
        $wa = [CharWin]::WorkArea()
        Write-Host "  work area $($wa -join ',')"
        foreach ($size in 100, 200, 50) {
            $sb = New-LiveSandbox "clamp$size"
            Write-LiveSnap $sb -Rows (New-CharRows) -Config @{ characterSize = $size }
            # the panel's own corner: left edge, bottom on the work area's bottom; 170 is its height
            # at 100 percent, so at the display's scale it is 170 x scale, or it would start below the screen
            $panelH = [int][math]::Ceiling(170 * [CharWin]::Scale())
            $ov = Start-CharOverlay $sb -State @{ x = $wa[0]; y = ($wa[1] + $wa[3] - $panelH) }
            $u = Get-LiveUi $ov
            $panel = Get-CharWin $ov $u 0
            Check $id ([bool]$panel -and (Test-CharInside $panel $wa)) "[$size%] the panel stands in the bottom-left corner, inside the screen: $(Format-CharRect $panel)"
            $lines0 = Get-CharLogCount $ov 'ui: the stage moved onto the screen'
            $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
            $u = Get-LiveUi $ov
            $stage = Get-CharWin $ov $u 0
            Check $id ([bool]$u.drawn.hud -and [bool]$stage) "[$size%] Character view: stage $(Format-CharRect $stage)"
            Check $id ([bool]$stage -and (Test-CharInside $stage $wa)) "[$size%] the stage lies wholly on the work area $($wa -join ',')"
            Check $id ([bool]$stage -and ($stage.Y + $stage.H) -ge ($wa[1] + $wa[3] - 40) -and $stage.X -le ($wa[0] + 40)) "[$size%] its bottom is at the work area's bottom and its left at the screen's edge"
            Check $id ((Get-CharLogCount $ov 'ui: the stage moved onto the screen from \-?\d+,\-?\d+') -gt $lines0) "[$size%] the log says: ui: the stage moved onto the screen from x,y"
            $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
            $u = Get-LiveUi $ov
            $panel = Get-CharWin $ov $u 0
            Check $id ([bool]$panel -and -not [bool]$u.drawn.hud -and (Test-CharInside $panel $wa)) "[$size%] back in Panel view, inside the screen: $(Format-CharRect $panel)"
            $null = Stop-LiveOverlay $ov
        }
        # mid-screen: nothing moves, no such line
        $sb = New-LiveSandbox 'clamp-mid'
        Write-LiveSnap $sb -Rows (New-CharRows)
        $ov = Start-CharOverlay $sb -State @{ x = 800; y = 300 }
        $u = Get-LiveUi $ov
        $panel = Get-CharWin $ov $u 0
        $lines0 = Get-CharLogCount $ov 'ui: the stage moved onto the screen'
        $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
        $u = Get-LiveUi $ov
        $stage = Get-CharWin $ov $u 0
        Check $id ([bool]$stage -and [bool]$panel -and ($stage.X + $stage.W) -eq ($panel.X + $panel.W) -and $stage.Y -eq $panel.Y) "mid-screen: the stage keeps the panel's top-right corner ($(Format-CharRect $panel) -> $(Format-CharRect $stage))"
        Check $id ((Get-CharLogCount $ov 'ui: the stage moved onto the screen') -eq $lines0) 'mid-screen: no "stage moved onto the screen" line'
        $null = Stop-LiveOverlay $ov } }

$sc['character-view-live.1'] = @{ What = 'fold, hide and the view switch keep one top-right corner, on a pack and on the built-in skin'; Run = {
        $id = 'character-view-live.1'
        foreach ($skin in 'faces', 'default') {
            $sb = New-LiveSandbox "live1-$skin"
            if ($skin -ne 'default') { $null = New-CharFacePack $sb $skin }
            Write-LiveSnap $sb -Rows (New-CharRows)
            $ov = Start-CharOverlay $sb -SceneSeam -State @{ skin = $skin }
            $u = Get-LiveUi $ov
            $p0 = Get-CharWin $ov $u 0
            $right = $p0.X + $p0.W
            $top = $p0.Y
            $same = { param($w, $what) Check $id ([bool]$w -and ($w.X + $w.W) -eq $right -and $w.Y -eq $top) "[$skin] $what keeps the top-right corner $right,$top ($(Format-CharRect $w))" }
            $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
            $u = Get-LiveUi $ov
            $stage = Get-CharWin $ov $u 0
            & $same $stage 'Character view'
            # the list is waited for, not read after a fixed 2.5 s: in a batch it was once not up that soon
            $w = Wait-LiveUi $ov { param($u) $u.drawn -and [bool]$u.drawn.visible[7] -and @($u.drawn.quests).Count -eq 3 } -Timeout 8000
            if ($w) { $u = $w }
            Check $id ([bool]$u.drawn.visible[7] -and @($u.drawn.quests).Count -eq 3) "[$skin] the quest list is up with its 3 rows"
            # the speech box beside the character
            $null = Send-LiveScene $ov 'say {"name":"live1","text":"A line for the box.","replies":[{"id":"a","label":"Fine","primary":true}]}' -SettleMs 1500
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 600
            $u = Get-LiveUi $ov
            $say = if ($u.drawn.visible[5]) { Get-CharWin $ov $u 5 } else { $null }
            Check $id ([bool]$say -and $u.drawn.say.text -match 'A line') "[$skin] the speech box is up: $(Format-CharRect $say)"
            if ($say -and $stage) { Check $id (Test-CharInside $say @(0, 0, 1920, 1080)) "[$skin] the box is on the screen" }
            $null = Send-LiveScene $ov 'clear' -SettleMs 800
            # fold and open
            $null = Send-LiveDrive $ov 'click fold' -SettleMs 900
            $u = Get-LiveUi $ov
            Check $id ([bool]$u.drawn.collapsed) "[$skin] folded"
            & $same (Get-CharWin $ov $u 0) 'the fold'
            $null = Send-LiveDrive $ov 'click fold' -SettleMs 900
            $u = Get-LiveUi $ov
            Check $id (-not [bool]$u.drawn.collapsed) "[$skin] opened again"
            & $same (Get-CharWin $ov $u 0) 'the open'
            # hide and show
            $null = Send-LiveDrive $ov 'hotkey' -SettleMs 1200
            $u = Get-LiveUi $ov
            Check $id ([bool]$u.drawn.hidden) "[$skin] the chord hides the HUD"
            $null = Send-LiveDrive $ov 'hotkey' -SettleMs 1200
            $u = Get-LiveUi $ov
            Check $id (-not [bool]$u.drawn.hidden) "[$skin] and shows it again"
            & $same (Get-CharWin $ov $u 0) 'hide and show'
            # back to Panel view, and folded across the switch
            $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
            $u = Get-LiveUi $ov
            & $same (Get-CharWin $ov $u 0) 'Panel view'
            $null = Send-LiveDrive $ov 'click fold' -SettleMs 900
            $u = Get-LiveUi $ov
            Check $id ([bool]$u.drawn.collapsed) "[$skin] Panel view folded"
            & $same (Get-CharWin $ov $u 0) 'the folded strip'
            $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
            $u = Get-LiveUi $ov
            & $same (Get-CharWin $ov $u 0) 'the switch from the folded strip'
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'how it looks on a real desktop (the character, the box beside it, the rows)'
    } }

$sc['character-view-live.2'] = @{ What = 'the tray menu on a right click in Character view, a drag, and the place kept across a restart'; Run = {
        $id = 'character-view-live.2'
        $sb = New-LiveSandbox 'live2'
        Write-LiveSnap $sb -Rows (New-CharRows)
        $ov = Start-CharOverlay $sb -Character
        $u = Get-LiveUi $ov
        $before = @(Get-LiveWindows $ov -Visible)
        $null = Send-LiveDrive $ov 'right' -SettleMs 800
        $u = Get-LiveUi $ov
        $menu = @(Get-LiveWindows $ov -Visible | Where-Object { $h = $_.Hwnd; -not @($before | Where-Object { $_.Hwnd -eq $h }) } | Select-Object -First 1)[0]
        Check $id ([bool]$u.drawn.menu.open -and [bool]$menu) "a right click opens the tray menu: $(Format-CharRect $menu)"
        $null = Send-LiveDrive $ov 'menu-close' -SettleMs 500
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.menu.open) 'the menu shuts'
        # the drag: the stage follows, the place is saved
        $s0 = Get-CharWin $ov $u 0
        $null = Send-LiveDrive $ov 'move 60 40' -SettleMs 1200
        $u = Get-LiveUi $ov
        $s1 = Get-CharWin $ov $u 0
        Check $id ([bool]$s0 -and [bool]$s1 -and ($s1.X - $s0.X) -eq 60 -and ($s1.Y - $s0.Y) -eq 40) "the drag moved the HUD by 60,40: $(Format-CharRect $s0) -> $(Format-CharRect $s1)"
        $st = Wait-CharState $ov { param($s) $s.x -eq 860 -and $s.y -eq 140 }
        Check $id ([bool]$st) "the place is saved: $(ConvertTo-Json (Get-CharState $ov) -Compress)"
        Check $id ([bool]$u.drawn.hud) 'a drag leaves it in Character view (no dialog, no switch)'
        # restart: the place is kept
        $ov = Restart-CharOverlay $ov
        $null = Wait-CharUntil -Timeout 10000 -Pred { $x = Get-LiveUi $ov; [bool]$x.drawn.hud -and [bool](Get-CharWin $ov $x 0) }
        $u = Get-LiveUi $ov
        $s2 = Get-CharWin $ov $u 0
        Check $id ([bool]$s2 -and $s2.X -eq $s1.X -and $s2.Y -eq $s1.Y -and [bool]$u.drawn.hud) "restarted: the HUD stands where it was left: $(Format-CharRect $s2)"
        Hand $id 'the menu opening at the real pointer (the drive has none: its window stands at 0,0) and a real drag by the character'
        $null = Stop-LiveOverlay $ov } }

$sc['character-view-live.3'] = @{ What = 'the chord pressed mid-drag: the drag ends in place, the place kept is that spot, the bar not up over the fade'; Run = {
        $id = 'character-view-live.3'
        $sb = New-LiveSandbox 'live3'
        $rows = New-CharRows
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-CharOverlay $sb
        $u = Get-LiveUi $ov
        $p0 = Get-CharWin $ov $u 0
        Check $id ([bool]$u.drawn.visible[2]) 'Panel view: the bar is up'
        $key = $rows[0].key
        # a press on a row and a pull straight down: the panel's own move, the button still down
        $null = Send-LiveDrive $ov @("row-press $key", "row-move $key 0 40") -SettleMs 400
        $u = Get-LiveUi $ov
        $p1 = Get-CharWin $ov $u 0
        Check $id ([bool]$p1 -and $p1.X -eq $p0.X -and $p1.Y -gt $p0.Y) "mid-drag: the panel followed the pull ($(Format-CharRect $p0) -> $(Format-CharRect $p1))"
        $spot = $p1
        # the chord with the button down
        $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 0
        Wait-LiveMs $ov 2000
        $null = Send-LiveDrive $ov 'row-release' -SettleMs 600
        $u = Get-LiveUi $ov
        $stage = Get-CharWin $ov $u 0
        Check $id ([bool]$u.drawn.hud -and [bool]$stage) "the fade ran to Character view: stage $(Format-CharRect $stage)"
        Check $id ([bool]$stage -and ($stage.X + $stage.W) -eq ($spot.X + $spot.W) -and $stage.Y -eq $spot.Y) "the drag ended at its spot: the stage's top-right is the panel's ($($spot.X + $spot.W),$($spot.Y))"
        $st = Wait-CharState $ov { param($s) $s.y -eq $spot.Y }
        Check $id ([bool]$st -and $st.x -eq $spot.X -and $st.disguise -eq $false) "the kept place is that spot: $(ConvertTo-Json (Get-CharState $ov) -Compress)"
        # no drag left over: the next pull is a fresh one and nothing moves without it
        Wait-LiveMs $ov 800
        $u = Get-LiveUi $ov
        $again = Get-CharWin $ov $u 0
        Check $id ($again.X -eq $stage.X -and $again.Y -eq $stage.Y) 'nothing moved after the release (the drag is over)'
        $null = Send-LiveDrive $ov 'move 10 0' -SettleMs 800
        $u = Get-LiveUi $ov
        $moved = Get-CharWin $ov $u 0
        Check $id ($moved.X -eq ($stage.X + 10) -and $moved.Y -eq $stage.Y) "a new drag moves it by its own offset: $(Format-CharRect $moved)"
        # the fade to the tile panel (the step's direction): the windows themselves, sampled by a thread every few
        # ms from before the chord. The bar (a strip, 150x25 at 125 percent) is down in Character view at rest and
        # must not be on screen over the 150 ms fade (App.layout hides it under an effect)
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.hud -and -not [bool]$u.drawn.visible[2]) 'Character view at rest: the bar is down'
        [CharWin]::BarWatch($ov.Pid, 1400)
        Start-Sleep -Milliseconds 100
        $sent = [Diagnostics.Stopwatch]::GetTimestamp()
        $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 0
        Wait-LiveMs $ov 1500
        $log = [CharWin]::BarWatchEnd()
        $ms = 1000.0 / [Diagnostics.Stopwatch]::Frequency
        # from the chord's writing to the first sample with no big window (300x250 or more: the stage, then the
        # two looks' union; the tile panel that follows is smaller) is the stage and the fade: no bar in it
        $taken = $sent
        $post = @($log | Where-Object { $_[0] -ge $sent })
        # the stage must be seen before the chord took hold (else the window is not a fade at all)
        $pre = @($log | Where-Object { $_[0] -lt $sent -and $_[4] -gt 0 })
        Check $id ($pre.Count -ge 2) "the sampler saw the stage (a 300x250 window) before the chord: $($pre.Count) samples"
        $firstWide = @($post | Where-Object { $_[4] -gt 0 } | Select-Object -First 1)
        $endAt = if ($firstWide) { @($post | Where-Object { $_[0] -gt $firstWide[0][0] -and $_[4] -eq 0 } | Select-Object -First 1) } else { @() }
        $fade = if ($endAt) { @($post | Where-Object { $_[0] -lt $endAt[0][0] }) } else { @() }
        Write-Host "  fade window: log=$($log.Count) post=$($post.Count) wide-after-chord=$(@($post | Where-Object { $_[4] -gt 0 }).Count) end-found=$([bool]$endAt)"
        $seen = @($fade | Where-Object { $_[1] -gt 0 })
        $one = @($log | Where-Object { ($_[0] - $sent) * $ms -gt 600 -and $_[1] -gt 0 })
        Check $id ($fade.Count -ge 2 -and $seen.Count -eq 0) "the bar is not up over the fade to the tile panel: $($fade.Count) samples from the chord to the stage's end, $($seen.Count) with a bar-sized window"
        Check $id ($one.Count -gt 0) "and it is up again once the fade is over, in Panel view ($($one.Count) samples)"
        Hand $id 'the real button held through the real chord (a real drag outlives the drive), and the fade out of Character view with the character itself dragged (the drive has no character press that stays down)'
        $null = Stop-LiveOverlay $ov } }

$sc['character-view-live.4'] = @{ What = 'no caption painted on the stage, no stray window across repeated view switches, lines and rests'; Run = {
        $id = 'character-view-live.4'
        $sb = New-LiveSandbox 'live4'
        $rows = New-CharRows
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-CharOverlay $sb -SceneSeam
        # winit keeps WS_CAPTION on these windows by design (win32.rs, the WM_SETTEXT / WM_NCACTIVATE
        # guard), so the style bits prove nothing: a stray caption is paint. The stage's top 24 rows hold
        # no art, so a capture of them is one colour unless a caption or a strip was drawn there.
        $paint = New-Object System.Collections.ArrayList
        $done = New-Object System.Collections.ArrayList
        $look = {
            param($what)
            $x = Get-LiveUi $ov
            if (-not $x.drawn.hud) { return }
            $w = Get-CharWin $ov $x 0
            if (-not $w) { $null = $paint.Add("$what no stage"); return }
            $bm = Get-CharShot $ov $w
            if (Test-LiveBlank $bm) { $null = $paint.Add("$what the stage never drew") }
            $top = Get-LivePixelStats $bm -Rect @(0, 0, $w.W, 24)
            if ($top.Distinct -gt 1) { $null = $paint.Add("$what $($top.Distinct) colours in the top rows") }
            $null = $done.Add($what)
            $bm.Dispose()
        }
        $rounds = 0
        foreach ($i in 1..3) {
            $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2200
            & $look "tray-in-$i"
            $null = Send-LiveScene $ov "say {`"name`":`"l4`",`"text`":`"line $i`",`"replies`":[{`"id`":`"a`",`"label`":`"Fine`",`"primary`":true}]}" -SettleMs 1200
            $null = Send-LiveDrive $ov @("hover $($rows[1].key)", 'say-pick 0') -SettleMs 800
            & $look "box-$i"
            $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 2200
            $null = Send-LiveDrive $ov 'hotkey disguise' -SettleMs 2200
            & $look "chord-$i"
            $null = Send-LiveDrive $ov @('hover -', 'menu panel-view') -SettleMs 2200
            $rounds++
        }
        Check $id ($done.Count -ge 6 -and $paint.Count -eq 0) "the stage's top rows stay blank in $($done.Count) looks over $rounds rounds of switches, lines, a pick and a rest ($($paint -join '; '))"
        $u = Get-LiveUi $ov
        $stage = Get-CharWin $ov $u 0
        Check $id ([bool]$stage -and -not [bool]$u.drawn.hud) 'after the rounds the panel is where it was, in Panel view'
        $shown = @(Get-LiveWindows $ov -Visible)
        Check $id ($shown.Count -le 3) "no stray windows left up: $($shown.Count) visible ($(($shown | ForEach-Object { Format-CharRect $_ }) -join ' | '))"
        Hand $id 'a copy of the real screen over minutes for flicker, a red line or a grey-blue strip, and the chatq-overlay caption'
        $null = Stop-LiveOverlay $ov } }

$sc['character-click-through.1'] = @{ What = 'the windows pass what is not drawn; a rest on a quest row brings its chip; the box answers once'; Run = {
        $id = 'character-click-through.1'
        $sb = New-LiveSandbox 'thru1'
        $rows = New-CharRows
        Write-LiveSnap $sb -Rows $rows -Header @{ usage = (New-CharUsage) }
        $ov = Start-CharOverlay $sb -Character -SceneSeam
        $u = Get-LiveUi $ov
        $stage = Get-CharWin $ov $u 0
        $quests = Get-CharWin $ov $u 7
        $gauge = Get-CharWin $ov $u 6
        # the stage window's region: the character in it, the rest of the 398x313 rectangle out of it
        # the region is set once the stage has drawn its art: sample again until a pass has no unreadable point
        for ($try = 0; $try -lt 8; $try++) {
            $hit = 0; $miss = 0; $none = 0
            $u = Get-LiveUi $ov
            $stage = Get-CharWin $ov $u 0
            for ($y = 4; $y -lt $stage.H; $y += 12) {
                for ($x = 4; $x -lt $stage.W; $x += 12) {
                    switch ([CharWin]::InRegion([int64]$stage.Hwnd, $x, $y)) { 1 { $hit++ } 0 { $miss++ } default { $none++ } }
                }
            }
            if ($none -eq 0 -and $hit -gt 0 -and $miss -gt $hit) { break }
            Start-Sleep -Milliseconds 700
        }
        Write-Host "  stage region samples: in=$hit out=$miss none=$none"
        Check $id ($none -eq 0 -and $hit -gt 0 -and $miss -gt $hit) "the stage window has a region that holds the character only: $hit of $($hit + $miss) sampled points inside"
        Check $id ([CharWin]::InRegion([int64]$stage.Hwnd, 2, 2) -eq 0 -and [CharWin]::InRegion([int64]$stage.Hwnd, 2, $stage.H - 3) -eq 0) 'the stage rectangle''s corners are outside its region (a click there reaches the desktop)'
        # the quest list and the gauges never take a click: WS_EX_TRANSPARENT and no activation
        $transparent = 0x20
        $noactivate = 0x08000000
        Check $id ([bool]$quests -and ($quests.ExStyle -band $transparent) -ne 0 -and ($quests.ExStyle -band $noactivate) -ne 0) "the quest window is click-through and never activated (ex 0x$('{0:x}' -f $quests.ExStyle))"
        Check $id ([bool]$gauge -and ($gauge.ExStyle -band $transparent) -ne 0) "the gauge window is click-through (ex 0x$('{0:x}' -f $gauge.ExStyle))"
        # a rest on a quest row: its chip and card
        $null = Send-LiveDrive $ov "hover $($rows[1].key)" -SettleMs 600
        $rk = $rows[1].key
        $null = Wait-CharUntil -Timeout 8000 -Pred { $x = Get-LiveUi $ov; ($x.drawn.chip -eq $rk) -or ($x.drawn.card -eq $rk) -or [bool]$x.drawn.visible[3] -or [bool]$x.drawn.visible[4] }
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.chip -eq $rows[1].key -or $u.drawn.card -eq $rows[1].key -or [bool]$u.drawn.visible[3] -or [bool]$u.drawn.visible[4]) "a rest on a quest row brings its chip or card: chip='$($u.drawn.chip)' card='$($u.drawn.card)'"
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 800
        # the box: one answer per ask, and the ask does not come back
        $null = Send-LiveScene $ov 'say {"name":"thru","text":"Ask me once.","replies":[{"id":"cont","label":"Continue","primary":true},{"id":"no","label":"No"}]}' -SettleMs 1200
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 400
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.say.text -eq 'Ask me once.' -and @($u.drawn.say.replies).Count -eq 2) "the box is up with its two replies: '$($u.drawn.say.text)'"
        $out = Join-Path $ov.Data 'scene-out'
        $null = Send-LiveDrive $ov 'say-pick 0' -SettleMs 800
        $null = Send-LiveDrive $ov 'say-pick 0' -SettleMs 800
        Wait-LiveMs $ov 2500
        $u = Get-LiveUi $ov
        $sent = Read-LiveFile $out
        $answers = @(@("$sent" -split "`n") | Where-Object { $_.Trim() })
        Check $id ($answers.Count -eq 1 -and $answers[0] -match 'cont') "one answer went out, once ($($answers -join ' | '))"
        Check $id ([string]::IsNullOrEmpty($u.drawn.say.key) -and [string]::IsNullOrEmpty($u.drawn.say.text)) 'the box is gone and the ask did not come back'
        Hand $id 'a real click on the desktop between the quest list and the character reaching the window under it (WindowFromPoint on a real, uncloaked window)'
        $null = Stop-LiveOverlay $ov } }

$sc['character-lock-removed.1'] = @{ What = 'old locked/stageLocked keys ignored and dropped, no lock item, the character and the frame drag at once, a tile press opens, the fold strip drags'; Run = {
        $id = 'character-lock-removed.1'
        $sb = New-LiveSandbox 'lock1'
        $rows = New-CharRows
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-CharOverlay $sb -Character -State @{ locked = $true; stageLocked = $true; hidden = $false; collapsed = $false }
        $u = Get-LiveUi $ov
        $s0 = Get-CharWin $ov $u 0
        Check $id ([bool]$u.drawn.hud -and [bool]$s0 -and -not [bool]$u.drawn.edges) 'a state with locked and stageLocked starts in Character view with no red edge'
        # the character drags at once
        $null = Send-LiveDrive $ov 'move 30 20' -SettleMs 1200
        $u = Get-LiveUi $ov
        $s1 = Get-CharWin $ov $u 0
        Check $id ([bool]$s1 -and ($s1.X - $s0.X) -eq 30 -and ($s1.Y - $s0.Y) -eq 20) "the character drags at once: $(Format-CharRect $s0) -> $(Format-CharRect $s1)"
        $st = Wait-CharState $ov { param($s) $s.x -eq 830 -and $s.y -eq 120 }
        Check $id ([bool]$st -and -not (Test-CharKey $st 'locked') -and -not (Test-CharKey $st 'stageLocked')) "saved again, the lock keys are gone: $(ConvertTo-Json (Get-CharState $ov) -Compress)"
        # no Lock / Hide / Collapse item in the tray: the drive finds none by those names
        $cmd0 = Read-LiveFile (Join-Path $ov.Data 'overlay-cmd')
        foreach ($w in 'lock', 'unlock', 'Lock', 'Hide', 'hide', 'Collapse', 'fold') { $null = Send-LiveDrive $ov "menu $w" -SettleMs 150 }
        $u = Get-LiveUi $ov
        $st = Get-CharState $ov
        Check $id ((Read-LiveFile (Join-Path $ov.Data 'overlay-cmd')) -eq $cmd0 -and -not [bool]$u.drawn.hidden -and -not [bool]$u.drawn.collapsed -and $st.hidden -eq $false -and $st.collapsed -eq $false) 'the tray has no Lock, Hide or Collapse item: picking those names did nothing'
        # the overlay chord hides and shows
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 1200
        $u = Get-LiveUi $ov
        $hid = [bool]$u.drawn.hidden
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 1200
        $u = Get-LiveUi $ov
        Check $id ($hid -and -not [bool]$u.drawn.hidden) 'the overlay chord hides and shows'
        # Panel view: no red edge or padlock, the frame drags, a tile press opens, the fold strip drags
        $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
        $u = Get-LiveUi $ov
        $p0 = Get-CharWin $ov $u 0
        Check $id (-not [bool]$u.drawn.hud -and -not [bool]$u.drawn.edges) 'Panel view: no HUD, no red edge'
        $n0 = Get-CharLogCount $ov 'ui: under way: tile'
        $null = Send-LiveDrive $ov "row-press $($rows[0].key)" -SettleMs 300
        $null = Send-LiveDrive $ov 'row-release' -SettleMs 800
        Check $id ((Get-CharLogCount $ov 'ui: under way: tile') -gt $n0) 'a tile press is taken as a press on the tile (under way: tile, not a locked panel)'
        $u = Get-LiveUi $ov
        $p2 = Get-CharWin $ov $u 0
        Check $id ($p2.X -eq $p0.X -and $p2.Y -eq $p0.Y) 'and the panel did not move'
        $null = Send-LiveDrive $ov 'move 25 15' -SettleMs 1000
        $u = Get-LiveUi $ov
        $p1 = Get-CharWin $ov $u 0
        Check $id ([bool]$p1 -and ($p1.X - $p0.X) -eq 25 -and ($p1.Y - $p0.Y) -eq 15) "the frame drags: $(Format-CharRect $p0) -> $(Format-CharRect $p1)"
        $null = Send-LiveDrive $ov 'click fold' -SettleMs 600
        $null = Wait-CharUntil -Timeout 8000 -Pred { [bool](Get-LiveUi $ov).drawn.collapsed }
        $u = Get-LiveUi $ov
        $f0 = Get-CharWin $ov $u 0
        $null = Send-LiveDrive $ov 'move 12 8' -SettleMs 600
        $null = Wait-CharUntil -Timeout 8000 -Pred { $w = Get-CharWin $ov (Get-LiveUi $ov) 0; $w -and $w.X -ne $f0.X }
        $u = Get-LiveUi $ov
        $f1 = Get-CharWin $ov $u 0
        Check $id ([bool]$u.drawn.collapsed -and ($f1.X - $f0.X) -eq 12 -and ($f1.Y - $f0.Y) -eq 8) "the fold strip drags: $(Format-CharRect $f0) -> $(Format-CharRect $f1)"
        Hand $id 'the move cursor over the character and the no-padlock look; cyberdeck -Unlock / -Lock change nothing (tests\sections\overlay.ps1 "not running: -Unlock and -Lock", Tier 0) - the real command is not run here, it would touch the real data'
        $null = Stop-LiveOverlay $ov } }

$sc['hud-quests-gauges.1'] = @{ What = 'gauge cards and quest list in Character view, ASK, swipe delete and IN USE, the list folded to titles, gone in Panel view / hidden'; Run = {
        $id = 'hud-quests-gauges.1'
        $sb = New-LiveSandbox 'quests1'
        $idle = New-LiveRow -Title 'throwaway idle' -Status 'idle' -Project 'alpha'
        $busy = New-LiveRow -Title 'working busy' -Status 'busy' -Project 'beta' -Prompt 'building the thing'
        $wait = New-LiveRow -Title 'waiting on you' -Status 'waiting' -Project 'beta'
        $idle2 = New-LiveRow -Title 'second throwaway' -Status 'idle' -Project 'alpha'
        $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $usage = @(
            @{ provider = 'claude'; status = 'ok'; stale = $false; windows = @(@{ label = '5h'; percent = 40; limited = $false; severity = 'ok'; resetsAt = ($now + 5 * 3600000) }, @{ label = 'week'; percent = 20; limited = $false; severity = 'ok'; resetsAt = ($now + 3 * 86400000) }) },
            @{ provider = 'codex'; status = 'ok'; stale = $false; windows = @(@{ label = '5h'; percent = 10; limited = $false; severity = 'ok'; resetsAt = ($now + 4 * 3600000) }) })
        Write-LiveSnap $sb -Rows @($idle, $idle2, $busy, $wait) -Header @{ usage = $usage }
        $ov = Start-CharOverlay $sb -Character
        $u = Get-LiveUi $ov
        $wa = [CharWin]::WorkArea()
        $gauge = Get-CharWin $ov $u 6
        $quests = Get-CharWin $ov $u 7
        Check $id (@($u.drawn.gauges) -contains 'usage:claude' -and [bool]$gauge) "the gauge cards stand in one window at the top left: $(Format-CharRect $gauge), gauges $(@($u.drawn.gauges) -join ',')"
        Check $id ([bool]$gauge -and $gauge.X -lt 200 -and $gauge.Y -lt 200 -and (Test-CharInside $gauge $wa)) 'the gauge window stands at the screen''s top left, on the work area'
        Check $id ([bool]$quests -and (Test-CharInside $quests $wa) -and ($quests.X + $quests.W) -gt ($wa[0] + $wa[2] - 80)) "the quest list stands at the screen's right: $(Format-CharRect $quests)"
        Check $id (@($u.drawn.quests).Count -eq 4) "the quest list holds the 4 chats: $(@($u.drawn.quests).Count)"
        foreach ($pair in @(@('gauges', $gauge), @('quests', $quests))) {
            $bm = Save-LiveCapture $pair[1].Hwnd (Join-Path $sb.Shots "$($pair[0]).png")
            $st = Get-LivePixelStats $bm
            Check $id (-not (Test-LiveBlank $bm)) "the $($pair[0]) window draws its text and bars: $($st.Distinct) colours (shots\$($pair[0]).png)"
            $bm.Dispose()
        }
        Check $id (($gauge.ExStyle -band 0x20) -ne 0 -and ($quests.ExStyle -band 0x20) -ne 0) 'neither window blocks a click outside what it draws (both WS_EX_TRANSPARENT)'
        # ASK on a gauge card
        $before = Read-LiveFile (Join-Path $ov.Data 'overlay-cmd')
        $null = Send-LiveDrive $ov 'gauge-click claude' -SettleMs 1000
        $after = Read-LiveFile (Join-Path $ov.Data 'overlay-cmd')
        Check $id ($after -ne $before -and "$after" -match 'refresh') "the ASK key asks: the host is sent `"$((("$after").Trim() -split "`n")[-1])`""
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 1500
        # after moving the HUD the gauges stand where they were, the quests too
        $g0 = $gauge
        $null = Send-LiveDrive $ov 'move 120 60' -SettleMs 1200
        $u = Get-LiveUi $ov
        $g1 = Get-CharWin $ov $u 6
        $q1 = Get-CharWin $ov $u 7
        Check $id ([bool]$g1 -and $g1.X -eq $g0.X -and $g1.Y -eq $g0.Y -and [bool]$q1 -and $q1.X -eq $quests.X) 'after moving the HUD the cards and the list stay at their corners'
        $null = Send-LiveDrive $ov 'move -120 -60' -SettleMs 800
        # the quest row's card: DELETE under it removes the idle chat, never the working one
        $null = Send-LiveDrive $ov "hover $($idle.key)" -SettleMs 1200
        $n0 = Get-CharCmdCount $ov 'delete'
        $null = Send-LiveDrive $ov 'key key:delete' -SettleMs 1000
        Check $id ((Get-CharCmdCount $ov 'delete') -eq ($n0 + 1) -and ("" + (Read-LiveFile (Join-Path $ov.Data 'overlay-cmd'))) -match "delete $([regex]::Escape($idle.key))") 'DELETE under the idle quest''s card deletes that chat (the quest window itself takes no swipe)'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 500
        $null = Send-LiveDrive $ov "hover $($busy.key)" -SettleMs 1200
        $null = Send-LiveDrive $ov 'key key:delete' -SettleMs 1000
        Check $id (-not (("" + (Read-LiveFile (Join-Path $ov.Data 'overlay-cmd'))) -match "delete $([regex]::Escape($busy.key))")) 'DELETE under the working quest deletes nothing'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 500
        # visibility: folded, hidden, Panel view
        $null = Send-LiveDrive $ov 'click fold' -SettleMs 1000
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.collapsed -and [bool]$u.drawn.visible[6] -and [bool]$u.drawn.visible[7] -and @($u.drawn.quests).Count -eq 0) 'folded: the gauges stay, the quest list is its titles alone'
        $null = Send-LiveDrive $ov 'click fold' -SettleMs 1000
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.visible[6] -and [bool]$u.drawn.visible[7] -and @($u.drawn.quests).Count -gt 0) 'opened again: the rows back'
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 1200
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.hidden -and -not [bool]$u.drawn.visible[6] -and -not [bool]$u.drawn.visible[7]) 'hidden: both windows gone'
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 1200
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.visible[6] -and [bool]$u.drawn.visible[7]) 'shown again: both back'
        $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.hud -and -not [bool]$u.drawn.visible[6] -and -not [bool]$u.drawn.visible[7]) 'Panel view: both windows gone'
        # the swipe in the tile panel: a throwaway idle chat past the kill is deleted, a working one says IN USE
        $cmd0 = Get-CharCmdCount $ov 'delete'
        $null = Send-LiveDrive $ov "row-press $($idle2.key)" -SettleMs 300
        $null = Send-LiveDrive $ov "row-move $($idle2.key) 140 0" -SettleMs 500
        $null = Send-LiveDrive $ov 'row-release' -SettleMs 800
        $null = Send-LiveDrive $ov 'bin-click' -SettleMs 1000
        $deleted = Get-CharCmdCount $ov 'delete'
        Check $id ($deleted -eq ($cmd0 + 1)) "swiped right past the kill and the bin clicked: the idle chat is deleted (delete lines $cmd0 -> $deleted)"
        $null = Send-LiveDrive $ov "row-press $($busy.key)" -SettleMs 300
        $null = Send-LiveDrive $ov "row-move $($busy.key) 140 0" -SettleMs 500
        $null = Send-LiveDrive $ov 'row-release' -SettleMs 800
        $null = Send-LiveDrive $ov 'bin-click' -SettleMs 1000
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.said -match 'in use' -and (Get-CharCmdCount $ov 'delete') -eq $deleted) "the working chat's bin says IN USE and sends nothing: '$($u.drawn.said)'"
        Hand $id 'a second monitor and 150% scaling (cards at each monitor''s top left, after a scaling change), a real click passing through to the desktop'
        $null = Stop-LiveOverlay $ov } }

$sc['visor-bend.1'] = @{ What = 'the HUD at the screen''s left, centre and right: windows on the screen, the bent quest rows, gauge card and box answered where they are drawn'; Run = {
        $id = 'visor-bend.1'
        $wa = [CharWin]::WorkArea()
        # the panel's corner x: the stage (398 units wide) ends on it plus the panel's 136, at the display's scale
        $ps = [CharWin]::Scale()
        $places = [ordered]@{ left = ($wa[0] + [int][Math]::Ceiling(262 * $ps) + 2); centre = [int]($wa[0] + $wa[2] / 2); right = ($wa[0] + $wa[2] - [int][Math]::Ceiling(136 * $ps) - 2) }
        foreach ($name in $places.Keys) {
            $sb = New-LiveSandbox "visor-$name"
            $rows = New-CharRows
            Write-LiveSnap $sb -Rows $rows -Header @{ usage = (New-CharUsage) }
            $ov = Start-CharOverlay $sb -Character -SceneSeam -State @{ x = $places[$name]; y = 200 }
            # the three windows come up with the loading screen's end: tried for a few seconds
            $tw = [Diagnostics.Stopwatch]::StartNew()
            do {
                $u = Get-LiveUi $ov
                $stage = Get-CharWin $ov $u 0
                $quests = Get-CharWin $ov $u 7
                $gauge = Get-CharWin $ov $u 6
                if ($stage -and $quests -and $gauge) { break }
                Wait-LiveMs $ov 400
            } while ($tw.ElapsedMilliseconds -lt 8000)
            Check $id ([bool]$stage -and [bool]$quests -and [bool]$gauge -and (Test-CharInside $stage $wa) -and (Test-CharInside $quests $wa) -and (Test-CharInside $gauge $wa)) "[$name] stage $(Format-CharRect $stage), quests $(Format-CharRect $quests), gauges $(Format-CharRect $gauge): all on the work area"
            foreach ($pair in @(@('stage', $stage), @('quests', $quests), @('gauges', $gauge))) {
                if (-not $pair[1]) { Check $id $false "[$name] the $($pair[0]) window is not up"; continue }
                $bm = Get-CharShot $ov $pair[1] (Join-Path $sb.Shots "$name-$($pair[0]).png")
                Check $id (-not (Test-LiveBlank $bm)) "[$name] the $($pair[0]) window draws (shots\$name-$($pair[0]).png)"
                $bm.Dispose()
            }
            # a quest row found where it is drawn: a rest on it brings its chip
            foreach ($r in $rows) {
                $chip = Get-CharChip $ov $r.key
                Check $id ($chip -eq $r.key) "[$name] a rest on the quest '$($r.title)' finds it: chip='$chip'"
            }
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 500
            # a gauge card's ASK key lands
            $n0 = Get-CharCmdCount $ov 'refresh'
            $null = Send-LiveDrive $ov 'gauge-click claude' -SettleMs 900
            Check $id ((Get-CharCmdCount $ov 'refresh') -gt $n0) "[$name] the gauge card's ASK key lands (refresh sent)"
            # the box's reply near the edge
            $null = Send-LiveScene $ov 'say {"name":"visor","text":"Near the edge.","replies":[{"id":"edge","label":"Got it","primary":true}]}' -SettleMs 1200
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 300
            $x = Get-LiveUi $ov
            $box = if ($x.drawn.visible[5]) { Get-CharWin $ov $x 5 } else { $null }
            Check $id ([bool]$box -and (Test-CharInside $box $wa)) "[$name] the box stands on the screen: $(Format-CharRect $box)"
            $null = Send-LiveDrive $ov 'say-pick 0' -SettleMs 1000
            Check $id ("" + (Read-LiveFile (Join-Path $ov.Data 'scene-out')) -match 'scene edge') "[$name] the box's reply lands"
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'the curve itself on a real display (flat centre, crisp text, nothing cut off, stage not jumping) at 100% and 150%, a real window drag, a second monitor, and the hover card growing when the real pointer moves onto it'
    } }

$sc['loading-screen.1'] = @{ What = 'the loading screen at start in Character view: bottom centre of the screen wherever the character stands, whole, filling; animations off still; again after a restart'; Run = {
        $id = 'loading-screen.1'
        $wa = [CharWin]::WorkArea()
        $runs = @(@('on-left', 'on', ($wa[0] + 262)), @('on-right', 'on', ($wa[0] + $wa[2] - 136)), @('off', 'off', 800))
        foreach ($run in $runs) {
            $name = $run[0]
            $sb = New-LiveSandbox "load-$name"
            Write-LiveSnap $sb -Rows (New-CharRows) -Config @{ animations = $run[1] }
            $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ disguise = $false; x = $run[2]; y = 200 } -SettleMs 0
            $t = Watch-CharLoading $ov 9000
            Check $id ($t.First -ge 0) "[$name] the loading window is up at the start (first seen at $($t.First) ms, last at $($t.Last) ms)"
            if ($t.First -ge 0) {
                $w = $t.Rect
                $cx = $w.X + $w.W / 2
                $px = $w.W / 280.0
                $foot = $wa[1] + $wa[3] - [Math]::Round(24 * $px)
                Check $id ([Math]::Abs($cx - ($wa[0] + $wa[2] / 2)) -le 3 -and [Math]::Abs(($w.Y + $w.H) - $foot) -le 3) "[$name] it stands at the work area's bottom centre, whole: $(Format-CharRect $w) in $($wa -join ',')"
                Check $id ((Test-CharInside $w $wa)) "[$name] wholly on the work area"
                Check $id ($t.Frames.Count -ge 2) "[$name] its frames draw ($($t.Frames.Count) non-blank captured, $($t.Blank) blank captures retried)"
                if ($t.Frames.Count -ge 2) {
                    # the ring sits over the bar at the window's top middle: it turns with animations on, stands still off.
                    # Consecutive pairs: a frame caught mid-fade or mid-load differs once, a running ring differs in every pair
                    $ring = @([int](100 * $px), [int](4 * $px), [int](80 * $px), [int](60 * $px))
                    $ds = @(1..($t.Frames.Count - 1) | ForEach-Object { (Get-LiveDiff $t.Frames[$_ - 1] $t.Frames[$_] -Rect $ring).Count })
                    $dm = ($ds | Measure-Object -Minimum -Maximum)
                    if ($run[1] -eq 'on') { Check $id ($dm.Maximum -gt 20) "[$name] animations on: the ring turns (pairs of frames 500 ms apart differ by $($ds -join ',') pixels in the ring)" }
                    else { Check $id ($dm.Minimum -eq 0) "[$name] animations off: the ring stands still (pairs of frames 500 ms apart differ by $($ds -join ',') pixels in the ring)" }
                }
                for ($i = 0; $i -lt $t.Frames.Count; $i++) { $t.Frames[$i].Save((Join-Path $sb.Shots "loading-$i.png"), [System.Drawing.Imaging.ImageFormat]::Png) }
            }
            $t.Frames | ForEach-Object { $_.Dispose() }
            Check $id ($t.Last -ge 0 -and $t.Last -lt 8500) "[$name] the loading screen ends (gone after $($t.Last) ms)"
            $u = Get-LiveUi $ov
            $stage = Get-CharWin $ov $u 0
            $bm = Get-CharShot $ov $stage $null 6000
            Check $id (-not (Test-LiveBlank $bm)) "[$name] the stage is in after it (drawn)"
            $bm.Dispose()
            if ($name -eq 'on-right') {
                # quit and start again: the loading shows again
                $ov = Restart-CharOverlay $ov
                $t2 = Watch-CharLoading $ov 6000
                Check $id ($t2.First -ge 0) "[restart] the loading screen shows again at the next start (first seen $($t2.First) ms)"
                $t2.Frames | ForEach-Object { $_.Dispose() }
            }
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'the second monitor''s bottom centre, the stage flickering in by eye, and Quit from the real tray then `cyberdeck` (the tray Quit and the launcher)'
    } }

$sc['hud-flatline.1'] = @{ What = 'a 5 h window run out brings the full screen (not for one first seen empty), the setting kept when it closes at 60 s; a usage ask and a usage drop in the gauges'; Run = {
        $id = 'hud-flatline.1'
        $sb = New-LiveSandbox 'flat1'
        $wa = [CharWin]::WorkArea()
        $rows = New-CharRows
        Write-LiveSnap $sb -Rows $rows -Header @{ usage = (New-CharUsage -Five 40 -Week 20) }
        $ov = Start-CharOverlay $sb -Character -SettleMs 4500
        $u = Get-LiveUi $ov
        $auto0 = "$($u.drawn.auto)"
        Check $id (-not [bool]$u.drawn.visible[9]) 'no flatline screen at rest with the window at 40 percent'
        $cmd0 = "" + (Read-LiveFile (Join-Path $ov.Data 'overlay-cmd'))
        # the window runs out: the snapshot says 100 percent used
        $t0 = [Diagnostics.Stopwatch]::StartNew()
        Write-LiveSnap $sb -Rows $rows -Header @{ usage = (New-CharUsage -Five 100 -Week 20) }
        $u = Wait-LiveUi $ov { param($u) $u.drawn -and [bool]$u.drawn.visible[9] } -Timeout 6000
        Check $id ([bool]$u -and [bool]$u.drawn.visible[9]) "the full screen comes up when the 5 h window runs out (after $($t0.ElapsedMilliseconds) ms)"
        $flat = if ($u) { Get-CharWin $ov $u 9 } else { $null }
        Check $id ([bool]$flat -and $flat.X -eq $wa[0] -and $flat.Y -eq $wa[1] -and $flat.W -eq $wa[2] -and $flat.H -eq $wa[3]) "it covers the whole work area: $(Format-CharRect $flat) over $($wa -join ',')"
        if ($flat) {
            # the failure screen builds about 3 s in, the menu stands at 4.3 s: a frame at each
            while ($t0.ElapsedMilliseconds -lt 3000) { Wait-LiveMs $ov 100 }
            $f1 = Save-LiveCapture $flat.Hwnd (Join-Path $sb.Shots 'flat-3s.png')
            while ($t0.ElapsedMilliseconds -lt 7000) { Wait-LiveMs $ov 100 }
            $f2 = Save-LiveCapture $flat.Hwnd (Join-Path $sb.Shots 'flat-7s.png')
            $f3 = Save-LiveCapture $flat.Hwnd (Join-Path $sb.Shots 'flat-7s-b.png')
            Check $id ((-not (Test-LiveBlank $f1)) -and (-not (Test-LiveBlank $f2))) "the screen draws at 3 s and at 7 s (shots\flat-3s.png, flat-7s.png)"
            Check $id ((Get-LiveDiff $f1 $f2).Count -gt 5000) "the screen moves from the failure screen to the menu: $((Get-LiveDiff $f1 $f2).Count) pixels"
            # the menu's bracket and cursor may still blink: a few hundred pixels of a work-area-wide frame, no more
            $rest = (Get-LiveDiff $f2 $f3).Count
            Check $id ($rest -lt 3000) "at rest (the menu up) two frames are alike: $rest pixels apart"
            $f1.Dispose(); $f2.Dispose(); $f3.Dispose()
        }
        # the hold: left alone it goes at 60 s after it settles, the setting kept
        $u = Wait-LiveUi $ov { param($u) $u.drawn -and -not [bool]$u.drawn.visible[9] } -Timeout 70000
        $up = [int]$t0.ElapsedMilliseconds
        Check $id ([bool]$u -and $up -ge 60000 -and $up -le 72000) "left alone the screen goes at about 64 s (gone after $up ms)"
        $cmd1 = "" + (Read-LiveFile (Join-Path $ov.Data 'overlay-cmd'))
        Check $id ($cmd1 -eq $cmd0 -and "$($u.drawn.auto)" -eq $auto0) "the Cut off setting kept: still `"$($u.drawn.auto)`", no auto- verb sent"
        # a window first seen empty is no running out: the same snapshot after a restart
        $ov = Restart-CharOverlay $ov
        $null = Wait-LiveMs $ov 4500
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.visible[9]) 'started with the window already out, no screen plays'
        Check $id (Test-CharLog $ov 'a usage window is at its limit') 'the face says a usage window is at its limit'
        # the gauges: a usage ask makes the cards vanish and come back
        $g = Get-CharWin $ov $u 6
        Check $id ([bool]$g) "the gauge window is up: $(Format-CharRect $g)"
        if ($g) {
            $base = Save-LiveCapture $g.Hwnd
            $null = Send-LiveDrive $ov 'gauge-click claude' -SettleMs 0
            # the cards vanish for a moment (bars::VANISH_MS) and build back: frames in a quick run
            $most = 0
            $mid = $null
            foreach ($i in 1..12) {
                $bm = Save-LiveCapture $g.Hwnd
                $d = (Get-LiveDiff $base $bm).Count
                if ($d -gt $most) { $most = $d; if ($mid) { $mid.Dispose() }; $mid = $bm } else { $bm.Dispose() }
            }
            if ($mid) { $mid.Save((Join-Path $sb.Shots 'gauge-ask.png'), [System.Drawing.Imaging.ImageFormat]::Png) }
            Check $id ($most -gt 200) "after the ask the cards go and build back: the frames differ from before by up to $most pixels"
            Check $id ("" + (Read-LiveFile (Join-Path $ov.Data 'overlay-cmd')) -match 'refresh') 'the ask was sent to the host (refresh)'
            Wait-LiveMs $ov 9000
            $back = Save-LiveCapture $g.Hwnd (Join-Path $sb.Shots 'gauge-back.png')
            Check $id ((Get-LiveDiff $base $back).Count -lt 50) "the cards come back as they were: $((Get-LiveDiff $base $back).Count) pixels from before"
            # a real change of usage: the week bar falls, plays its drop, and rests on the new look
            Write-LiveSnap $sb -Rows $rows -Header @{ usage = (New-CharUsage -Five 100 -Week 60) }
            # the drop plays for a couple of seconds from the snapshot's pick-up: the frame furthest from before
            $drop = $null
            $dropPx = 0
            $tw = [Diagnostics.Stopwatch]::StartNew()
            while ($tw.ElapsedMilliseconds -lt 3000) {
                Wait-LiveMs $ov 200
                $bm = Save-LiveCapture $g.Hwnd
                $d = (Get-LiveDiff $back $bm).Count
                if ($d -gt $dropPx) { $dropPx = $d; if ($drop) { $drop.Dispose() }; $drop = $bm } else { $bm.Dispose() }
            }
            if ($drop) { $drop.Save((Join-Path $sb.Shots 'gauge-drop.png'), [System.Drawing.Imaging.ImageFormat]::Png) }
            Wait-LiveMs $ov 5000
            $rest = Save-LiveCapture $g.Hwnd (Join-Path $sb.Shots 'gauge-rest.png')
            $rest2 = Save-LiveCapture $g.Hwnd
            Check $id ($dropPx -gt 100) "the fall plays: the frames differ from before by up to $dropPx pixels"
            Check $id ((Get-LiveDiff $back $rest).Count -gt 50) "it rests on the new share: $((Get-LiveDiff $back $rest).Count) pixels from the old look"
            Check $id (-not (Test-LiveDiffers $rest $rest2)) 'at rest again the cards stand still'
            foreach ($b in @($base, $mid, $back, $drop, $rest, $rest2)) { if ($b) { $b.Dispose() } }
        }
        Hand $id 'the menu picks (REBOOT AT RESET, ASK PER CHAT, JACK OUT, a click off it: the drive has no pointer for the full screen, flatlined.rs tests cover the pick) and that the setting after a pick shows in the Cut off row, words never cut, the look of the tears and the red pips, and a real usage change'
        $null = Stop-LiveOverlay $ov } }

$sc['host-supervisor.1'] = @{ What = 'the real host in a throwaway root: the checker killed three times goes off for this run; the host killed three times in 10 min is not started again, by name it is; no orphan'; Run = {
        $id = 'host-supervisor.1'
        $sb = New-LiveSandbox 'host1'
        $exe = Get-LiveOverlayExe -Exe $script:Exe
        $log = Join-Path $sb.Data 'logs\overlay.log'
        $chk = Join-Path $sb.Data 'logs\overlay-check.log'
        $starts = Join-Path $sb.Data 'native\host-starts.json'
        # a loader of its own whose check host waits on its stdin, and a config asking for a check day
        [IO.File]::WriteAllText((Join-Path $sb.Root 'Chat-Session-Agent-Mk5.ps1'), "function Start-ChatOverlayCheckHost { param([int]`$HostPid) [void][Console]::In.ReadToEnd() }`r`n")
        [IO.File]::WriteAllText((Join-Path $sb.Data 'config.json'), '{"overlay":{"hostCheck":true}}')
        $count = { param($f, $pat) $t = Read-LiveFile $f; if ($t) { @([regex]::Matches($t, $pat)).Count } else { 0 } }
        $panels = { param($h) @(Get-CharKids $h.Id | Where-Object { $_.Name -eq 'chatq-overlay.exe' }) }
        # the checker is the pid its last `check: started` line names (the steps run in powershell.exe too)
        $checker = { $m = [regex]::Matches("" + (Read-LiveFile $chk), 'check: started (\d+)'); if ($m.Count) { [int]$m[$m.Count - 1].Groups[1].Value } else { 0 } }
        $mine = New-Object System.Collections.ArrayList
        $ver = ''
        try {
            # ---- run 1: the checker killed three times
            $h = Start-CharHost $sb $exe
            $null = $mine.Add($h.Id)
            $up = Wait-CharUntil { (& $count $chk 'check: started') -ge 1 -and @(& $panels $h).Count -eq 1 } 20000
            $t = Read-LiveFile $log
            if ($t -match 'started \(([^,]+), rust\)') { $ver = $Matches[1] }
            Check $id ($up -and $ver) "the Rust host starts on the throwaway root ($ver): its panel and one checker beside it"
            Check $id ($t -match 'check: on' -and $t -match 'usage: no Claude login found') 'a check day, and no login in the sandbox home: the usage ask goes nowhere'
            foreach ($k in Get-CharKids $h.Id) { $null = $mine.Add($k.Id) }
            foreach ($i in 1..3) {
                $c = & $checker
                if (-not $c -or -not (Test-CharAlive $c)) { Check $id $false "kill ${i}: no checker to kill"; break }
                $null = $mine.Add($c)
                Stop-Process -Id $c -Force
                if ($i -lt 3) {
                    $want = $i + 1
                    $ok = Wait-CharUntil { (& $count $chk 'check: started') -ge $want } 15000
                    Check $id $ok "checker kill ${i}: started again ($((& $count $chk 'check: started')) starts)"
                } else {
                    $ok = Wait-CharUntil { (& $count $chk 'keeps ending - off for this run') -ge 1 } 15000
                    Check $id $ok 'checker kill 3: the checker keeps ending - off for this run (said once)'
                }
            }
            Start-Sleep -Seconds 6
            Check $id ((& $count $chk 'check: started') -eq 3 -and (& $count $chk 'off for this run') -eq 1) "off stays off: 3 starts and one off line after 6 s more ($((& $count $chk 'check: started')), $((& $count $chk 'off for this run')))"
            Check $id (-not $h.HasExited -and -not (Test-CharAlive (& $checker)) -and @(& $panels $h).Count -eq 1) 'the host and its panel go on, no checker left'
            # ---- the host killed, three times in all
            $kids = @(& $panels $h)
            $h.Kill(); $null = $h.WaitForExit(5000)
            $gone = Wait-CharUntil { -not (@($kids | Where-Object { Test-CharAlive $_.Id }).Count) } 10000
            Check $id $gone 'run 1 killed: its panel went with it (no orphan)'
            foreach ($run in 2..3) {
                $h = Start-CharHost $sb $exe
                $null = $mine.Add($h.Id)
                $up = Wait-CharUntil { (& $count $log 'started \(') -ge $run -and @(& $panels $h).Count -eq 1 -and (Test-CharAlive (& $checker)) } 20000
                Check $id $up "run $run starts (panel and checker up)"
                $kids = @(& $panels $h) + @([pscustomobject]@{ Id = (& $checker); Name = 'checker' })
                foreach ($k in $kids) { $null = $mine.Add($k.Id) }
                $h.Kill(); $null = $h.WaitForExit(5000)
                $gone = Wait-CharUntil { -not (@($kids | Where-Object { Test-CharAlive $_.Id }).Count) } 10000
                Check $id $gone "run $run killed: its panel and checker went with it (no orphan)"
            }
            $j = try { [IO.File]::ReadAllText($starts) | ConvertFrom-Json } catch { $null }
            Check $id ($j -and @($j.starts).Count -eq 3 -and @($j.starts | Where-Object { -not $_.clean }).Count -eq 3) 'host-starts.json holds three starts, none ended in order'
            # ---- the fourth start gives up
            $h = Start-CharHost $sb $exe
            $null = $mine.Add($h.Id)
            $ended = $h.WaitForExit(20000)
            Check $id ($ended -and $h.ExitCode -eq 0) "the fourth start ends by itself: exit $(if ($ended) { $h.ExitCode } else { 'still up' })"
            Check $id ((Read-LiveFile $log) -match "the Rust host ended unasked 3 times in 10 minutes under $([regex]::Escape($ver)) - not started again") 'overlay.log says: ended unasked 3 times in 10 minutes ... not started again'
            Check $id ((& $count $log 'started \(') -eq 3) 'no fourth started line, no panel for it'
            $j = try { [IO.File]::ReadAllText($starts) | ConvertFrom-Json } catch { $null }
            Check $id ($j -and @($j.starts).Count -eq 3) 'the give-up writes nothing to host-starts.json'
            # ---- cyberdeck by name deletes host-starts.json: the host starts again at once
            Remove-Item -LiteralPath $starts -Force
            $h = Start-CharHost $sb $exe
            $null = $mine.Add($h.Id)
            $up = Wait-CharUntil { (& $count $log 'started \(') -ge 4 -and @(& $panels $h).Count -eq 1 -and (Test-CharAlive (& $checker)) } 20000
            Check $id ($up -and -not $h.HasExited) 'with host-starts.json gone the host starts and stays up, its panel and checker with it'
            $kids = @(& $panels $h) + @([pscustomobject]@{ Id = (& $checker); Name = 'checker' })
            foreach ($k in $kids) { $null = $mine.Add($k.Id) }
            # a stop in order: no strike, no orphan
            [IO.File]::AppendAllText((Join-Path $sb.Data 'overlay-cmd'), ([DateTime]::UtcNow.ToString('o') + " stop`n"))
            $ended = $h.WaitForExit(20000)
            Check $id ($ended -and $h.ExitCode -eq 0) "a stop verb ends it in order: exit $(if ($ended) { $h.ExitCode } else { 'still up' })"
            $gone = Wait-CharUntil { -not (@($kids | Where-Object { Test-CharAlive $_.Id }).Count) } 10000
            Check $id $gone 'at the stop the panel and the checker are gone (no orphan)'
            $j = try { [IO.File]::ReadAllText($starts) | ConvertFrom-Json } catch { $null }
            Check $id ($j -and @($j.starts).Count -eq 1 -and $j.starts[0].clean) 'the stop is kept as an end in order (clean) in host-starts.json'
            Check $id ((Read-LiveFile $log) -match 'stopped \(') 'overlay.log says the host stopped'
        } finally {
            foreach ($p in $mine) { if (Test-CharAlive $p) { Stop-Process -Id $p -Force -ErrorAction SilentlyContinue } }
        }
        Hand $id 'a real day on live data beside the PowerShell checker (the agree lines of overlay-check.log, the hourly sample memory bounds over 20 h) and the real `cyberdeck -Stop` / `cyberdeck` by name; the vector parity checks are Tier 0 (tests/vectors.ps1 under both PowerShells, run by check.ps1''s native section)'
    } }

$sc['host-supervisor.2'] = @{ What = 'a look that hangs or panics is given up, a step that fails is logged, the host runs on (cargo Tier 0, end to end by hand)'; Run = {
        $id = 'host-supervisor.2'
        # A source-text search proves nothing, so none is made. Both are a cargo Tier 0 matter: the look is the host's own code, no step.
        Write-Host "TIER0 $id : a look past 30 s or one that panics is given up with its words: cargo test -p chatq-overlay-collect host::lookscan (a_scan_past_its_time_is_abandoned_with_its_words, a_scan_that_panicked_says_it_gave_no_answer)"
        Write-Host "TIER0 $id : a step that fails, hangs or answers badly is logged and the next goes: cargo test -p chatq-overlay-collect host::act (an_answer_a_failure_a_hang_and_bad_json_each_end_and_the_next_goes, a_failure_is_logged_in_its_verbs_words_and_nothing_followed_up)"
        Hand $id 'end to end: a broken src/overlay-step.ps1 in a scratch copy and an act that still needs a step (a live alert is one): its "helper step" line in overlay.log, once in 5 minutes, and the host still running'
    } }

exit (Invoke-LiveScenarios -Script 'overlay-character' -Scenarios $sc -Only $Only -List:$List)
