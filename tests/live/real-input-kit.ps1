<#
The real-input kit: the REAL mouse and keyboard for the by-hand overlay steps
of TESTING.md that the drive cannot stand in for (a pointer resting on a row,
the card taking the pointer, a wheel, a held key, a click through to the
window beneath). It is for the user-approved by-hand steps only
(tests/live/overlay-real-input.ps1), run with the user away from the PC: it is
NEVER part of check.ps1, never run unattended, and never run while the user
sits there. Every input line below carries
`allow-input-hijack - real-input run the user approved`, which is how the
input guard lets that line through; nothing else in the repo may carry it.

What keeps it safe:
  * Test-RealTarget: before every press or wheel the window under the point
    (WindowFromPoint, then GetAncestor GA_ROOT) must belong to a pid in
    Set-RealPids (the sandbox overlay's, this PowerShell's own for a window
    the test made), and before every key the foreground window must.
    Anything else throws 'unsafe target' and nothing is sent.
  * Assert-RealUserAway: the cursor must be where this kit last put it (the
    user moving the mouse breaks that); if not it throws 'user is back' and
    the scenario runner skips the rest.
  * Every press has its release in a finally; nothing is left down.
  * Save-RealStart / Restore-RealPointer put the cursor back where it began.
  * No Win key, no Alt+F4 (except with Send-RealKey -AllowAltF4 and a
    test-owned foreground), no Ctrl+Alt+Del, no global hotkey chord.

Needs overlay-kit.ps1 (dot-sourced here). Pure ASCII, Windows PowerShell 5.1
and pwsh 7. The whole thread runs per-monitor DPI aware so every coordinate
is a physical pixel, the overlay's own.
#>

. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

if (-not ('RealIn' -as [type])) {
    $refs = @('System.Drawing')
    if ($PSVersionTable.PSVersion.Major -ge 6) {
        $null = [Drawing.Bitmap]
        $dir = Split-Path ([Drawing.Bitmap].Assembly.Location)
        $refs = @('System.Runtime', 'System.Collections', 'System.Runtime.InteropServices', 'System.Drawing.Common', 'System.Drawing.Primitives') +
            @(Get-ChildItem -LiteralPath $dir -Filter 'System.Private.Windows.*.dll' | ForEach-Object { $_.FullName })
    }
    Add-Type -ReferencedAssemblies $refs -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;

public static class RealIn {
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Explicit)] struct INPUTU { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public INPUTU u; }
    [StructLayout(LayoutKind.Sequential)] struct NOTIFYICONIDENTIFIER { public int cbSize; public IntPtr hWnd; public uint uID; public Guid guidItem; }
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }

    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, ref INPUT i, int size); // allow-input-hijack - real-input run the user approved
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y); // allow-input-hijack - real-input run the user approved
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h); // allow-input-hijack - real-input run the user approved
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int vk);
    [DllImport("user32.dll")] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint type);
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref NOTIFYICONIDENTIFIER id, out RECT r);

    // the whole thread per-monitor-v2 aware, once, never put back: every number here is a physical pixel
    public static void Aware() { try { SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) { } }

    public static int[] Cursor() { Aware(); POINT p; GetCursorPos(out p); return new[] { p.X, p.Y }; }

    // x, y, w, h of the virtual screen
    public static int[] Virtual() { Aware(); return new[] { GetSystemMetrics(76), GetSystemMetrics(77), GetSystemMetrics(78), GetSystemMetrics(79) }; }

    // [hwnd of the root window under the point, its pid, hwnd of the leaf]
    public static long[] Under(int x, int y) {
        Aware();
        POINT p; p.X = x; p.Y = y;
        IntPtr leaf = WindowFromPoint(p);
        if (leaf == IntPtr.Zero) return new long[] { 0, 0, 0 };
        IntPtr root = GetAncestor(leaf, 2);
        if (root == IntPtr.Zero) root = leaf;
        uint pid; GetWindowThreadProcessId(root, out pid);
        return new long[] { root.ToInt64(), pid, leaf.ToInt64() };
    }

    public static long[] Foreground() {
        IntPtr h = GetForegroundWindow();
        uint pid = 0;
        if (h != IntPtr.Zero) GetWindowThreadProcessId(h, out pid);
        return new long[] { h.ToInt64(), pid };
    }

    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    public static uint Dpi(long h) { return GetDpiForWindow(new IntPtr(h)); }

    public static bool ButtonDown(int vk) { return (GetAsyncKeyState(vk) & 0x8000) != 0; }

    static void One(INPUT i) {
        if (SendInput(1, ref i, Marshal.SizeOf(typeof(INPUT))) != 1) throw new InvalidOperationException("SendInput refused: " + Marshal.GetLastWin32Error()); // allow-input-hijack - real-input run the user approved
    }

    // a move to x, y (absolute over the virtual screen), as the mouse driver would send it
    public static void MoveTo(int x, int y) {
        Aware();
        int[] v = Virtual();
        INPUT i = new INPUT(); i.type = 0;
        i.u.mi.dx = (int)(((long)(x - v[0]) * 65535 + (v[2] - 1) / 2) / (v[2] - 1));
        i.u.mi.dy = (int)(((long)(y - v[1]) * 65535 + (v[3] - 1) / 2) / (v[3] - 1));
        i.u.mi.flags = 0x0001 | 0x8000 | 0x4000; // MOVE | ABSOLUTE | VIRTUALDESK
        One(i);
        int[] c = Cursor();
        if (Math.Abs(c[0] - x) > 1 || Math.Abs(c[1] - y) > 1) SetCursorPos(x, y); // allow-input-hijack - real-input run the user approved
    }

    // button: 0 left, 1 right, 2 middle; down true/false
    public static void Button(int button, bool down) {
        INPUT i = new INPUT(); i.type = 0;
        uint f = button == 0 ? (down ? 0x0002u : 0x0004u) : button == 1 ? (down ? 0x0008u : 0x0010u) : (down ? 0x0020u : 0x0040u);
        i.u.mi.flags = f;
        One(i);
    }

    // a wheel turn of `delta` (120 = one notch up, -120 one notch down)
    public static void Wheel(int delta) {
        INPUT i = new INPUT(); i.type = 0;
        i.u.mi.flags = 0x0800; i.u.mi.data = unchecked((uint)delta);
        One(i);
    }

    // a key down or up by virtual key (the scan code filled in)
    public static void Key(ushort vk, bool down, bool extended) {
        INPUT i = new INPUT(); i.type = 1;
        i.u.ki.vk = vk;
        // the scan code too: winit reads the key from it (a 0 reads as no key, or the numpad's for an arrow)
        i.u.ki.scan = (ushort)MapVirtualKey(vk, 0);
        i.u.ki.flags = (down ? 0u : 0x0002u) | (extended ? 0x0001u : 0u);
        One(i);
    }

    public static bool Front(long hwnd) { return SetForegroundWindow(new IntPtr(hwnd)); } // allow-input-hijack - real-input run the user approved

    // the tray icon of the window `hwnd` (uID 1): x, y, w, h, or null when Windows has it nowhere on the bar (the overflow)
    public static int[] TrayRect(long hwnd, uint uid) {
        Aware();
        NOTIFYICONIDENTIFIER id = new NOTIFYICONIDENTIFIER();
        id.cbSize = Marshal.SizeOf(typeof(NOTIFYICONIDENTIFIER)); id.hWnd = new IntPtr(hwnd); id.uID = uid;
        RECT r;
        if (Shell_NotifyIconGetRect(ref id, out r) != 0) return null;
        if (r.R - r.L <= 0 || r.B - r.T <= 0) return null;
        return new[] { r.L, r.T, r.R - r.L, r.B - r.T };
    }

    // the top-level window of class `cls` owned by `pid`, 0 for none
    public static long FindOwned(string cls, int pid) {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowEx(IntPtr.Zero, h, cls, null)) != IntPtr.Zero) {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid) return h.ToInt64();
        }
        return 0;
    }

    // a screen copy of a rect (physical pixels) to a PNG
    public static void ScreenPng(int x, int y, int w, int h, string path) {
        Aware();
        using (var bm = new Bitmap(w, h, System.Drawing.Imaging.PixelFormat.Format32bppArgb))
        using (var g = Graphics.FromImage(bm)) {
            g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
            bm.Save(path, System.Drawing.Imaging.ImageFormat.Png);
        }
    }
}
'@
}
Add-Type -AssemblyName System.Windows.Forms
[RealIn]::Aware()

$script:RealPids = @()            # pids a press, wheel or key may land in
$script:RealLast = $null          # where this kit last put the cursor (x, y)
$script:RealStart = $null         # where the cursor was when the run began
$script:RealStopped = $false      # set when the user is back
$script:RealShots = $null         # the folder Save-RealScreen writes into by default
$script:RealAvoid = @()           # rects (l, t, r, b) the pointer never enters: the user's own overlay's windows (Set-RealAvoid)

function Set-RealPids {
    param([Parameter(Mandatory)][int[]]$Pids)
    $script:RealPids = @($Pids)
}

function Get-RealCursor { $c = [RealIn]::Cursor(); @([int]$c[0], [int]$c[1]) }

# remembers where the cursor is now, to put it back at the end of a step
function Save-RealStart {
    if (-not $script:RealStart) { $script:RealStart = Get-RealCursor }
    $script:RealLast = Get-RealCursor
}

# the cursor back where Save-RealStart saw it, provided the user has not moved it meanwhile
function Restore-RealPointer {
    if ($script:RealStopped -or -not $script:RealStart) { return }
    try {
        Assert-RealUserAway
        [RealIn]::MoveTo($script:RealStart[0], $script:RealStart[1])
        $script:RealLast = Get-RealCursor
    } catch { }
}

# throws 'user is back' (and stops the run) when the cursor is not where this kit last put it
function Assert-RealUserAway {
    if ($script:RealStopped) { throw 'user is back' }
    if (-not $script:RealLast) { return }
    $c = Get-RealCursor
    if ([Math]::Abs($c[0] - $script:RealLast[0]) -gt 2 -or [Math]::Abs($c[1] - $script:RealLast[1]) -gt 2) {
        $script:RealStopped = $true
        throw "user is back (the cursor is at $($c -join ','), this kit left it at $($script:RealLast -join ','))"
    }
}

# who is under the point: Ok when the root window's pid is one the run may touch. Returns Ok Pid Hwnd Class
function Test-RealTarget {
    param([Parameter(Mandatory)][int]$X, [Parameter(Mandatory)][int]$Y)
    $u = [RealIn]::Under($X, $Y)
    $cls = ''
    if ($u[0]) { $cls = (Get-LiveWindowClass $u[0]) }
    [pscustomobject]@{ Ok = ($u[0] -ne 0 -and $script:RealPids -contains [int]$u[1]); Pid = [int]$u[1]; Hwnd = $u[0]; Class = $cls }
}

function Get-LiveWindowClass {
    param([int64]$Hwnd)
    $w = @([LiveWin]::Windows([LiveWin]::PidOf($Hwnd)) | Where-Object { $_.Hwnd -eq $Hwnd }) | Select-Object -First 1
    if ($w) { $w.Class } else { '' }
}

# the foreground window's root belongs to the run
function Test-RealForeground {
    $f = [RealIn]::Foreground()
    [pscustomobject]@{ Ok = ($f[0] -ne 0 -and $script:RealPids -contains [int]$f[1]); Pid = [int]$f[1]; Hwnd = $f[0] }
}

function Assert-RealTarget {
    param([Parameter(Mandatory)][int]$X, [Parameter(Mandatory)][int]$Y)
    $t = Test-RealTarget $X $Y
    if (-not $t.Ok) { throw "unsafe target at $X,$Y : pid $($t.Pid) $($t.Class) (hwnd $($t.Hwnd)) is not the run's" }
}

# sleeps -Ms, pumping the test windows' messages and keeping the overlay's snapshot fresh
function Wait-RealMs {
    param([Parameter(Mandatory)][int]$Ms, $Overlay, [scriptblock]$Tick)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $next = 0
    while ($t.ElapsedMilliseconds -lt $Ms) {
        if ($Overlay -and $t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $Overlay.Sandbox; $next = $t.ElapsedMilliseconds + 700 }
        if ($Tick) { & $Tick }
        [Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 10
    }
}

# the pointer glided to x, y in -Steps moves (each checked for the user): no press, only moves
function Move-RealPointer {
    param([Parameter(Mandatory)][int]$X, [Parameter(Mandatory)][int]$Y, [int]$Steps = 8, [int]$StepMs = 12, $Overlay)
    Assert-RealUserAway
    $c = Get-RealCursor
    if (-not $script:RealLast) { $script:RealLast = $c }
    for ($i = 1; $i -le $Steps; $i++) {
        Assert-RealUserAway
        $nx = [int][Math]::Round($c[0] + ($X - $c[0]) * $i / $Steps)
        $ny = [int][Math]::Round($c[1] + ($Y - $c[1]) * $i / $Steps)
        Assert-RealNotUsers $nx $ny
        [RealIn]::MoveTo($nx, $ny)
        $script:RealLast = Get-RealCursor
        Wait-RealMs $StepMs $Overlay
    }
}

# the user's own overlay (its pids, read-only: only its windows' rects) with a 70 px margin: the pointer never goes there
function Set-RealAvoid {
    param([int[]]$Pids)
    $script:RealAvoid = @()
    foreach ($p in @($Pids)) {
        foreach ($w in @([LiveWin]::Windows($p) | Where-Object { $_.Visible -and $_.W -gt 20 -and $_.H -gt 8 })) {
            $script:RealAvoid += , @(($w.X - 70), ($w.Y - 70), ($w.X + $w.W + 70), ($w.Y + $w.H + 70))
        }
    }
}

function Assert-RealNotUsers {
    param([int]$X, [int]$Y)
    foreach ($r in @($script:RealAvoid)) {
        if ($r -and $X -ge $r[0] -and $X -lt $r[2] -and $Y -ge $r[1] -and $Y -lt $r[3]) { throw "unsafe target at $X,$Y : that is the user's own overlay" }
    }
}

# move to x, y, check the window under it, press, hold, release (in finally). -Button left|right|middle
function Invoke-RealClick {
    param([Parameter(Mandatory)][int]$X, [Parameter(Mandatory)][int]$Y, [ValidateSet('left', 'right', 'middle')][string]$Button = 'left', [int]$HoldMs = 70, $Overlay, [switch]$NoMove)
    if (-not $NoMove) { Move-RealPointer $X $Y -Overlay $Overlay }
    Assert-RealUserAway
    Assert-RealTarget $X $Y
    $b = @{ left = 0; right = 1; middle = 2 }[$Button]
    [RealIn]::Button($b, $true)
    try { Wait-RealMs $HoldMs $Overlay; Assert-RealUserAway }
    finally { [RealIn]::Button($b, $false) }
    $script:RealLast = Get-RealCursor
}

# press at x0,y0, glide to x1,y1, release there (in finally): -Steps moves, each checked for the user
function Invoke-RealDrag {
    param([Parameter(Mandatory)][int]$X0, [Parameter(Mandatory)][int]$Y0, [Parameter(Mandatory)][int]$X1, [Parameter(Mandatory)][int]$Y1,
        [int]$Steps = 14, [int]$StepMs = 20, [ValidateSet('left', 'right')][string]$Button = 'left', $Overlay, [scriptblock]$Tick,
        [int]$HoldMs = 0, [switch]$Back)
    Move-RealPointer $X0 $Y0 -Overlay $Overlay
    Assert-RealUserAway
    Assert-RealTarget $X0 $Y0
    $b = @{ left = 0; right = 1 }[$Button]
    [RealIn]::Button($b, $true)
    try {
        Wait-RealMs 80 $Overlay
        for ($i = 1; $i -le $Steps; $i++) {
            Assert-RealUserAway
            [RealIn]::MoveTo([int][Math]::Round($X0 + ($X1 - $X0) * $i / $Steps), [int][Math]::Round($Y0 + ($Y1 - $Y0) * $i / $Steps))
            $script:RealLast = Get-RealCursor
            Wait-RealMs $StepMs $Overlay $Tick
        }
        Wait-RealMs (120 + $HoldMs) $Overlay $Tick
        # -Back: the button still held, back to where it was pressed, and let go there
        if ($Back) {
            for ($i = 1; $i -le $Steps; $i++) {
                Assert-RealUserAway
                [RealIn]::MoveTo([int][Math]::Round($X1 + ($X0 - $X1) * $i / $Steps), [int][Math]::Round($Y1 + ($Y0 - $Y1) * $i / $Steps))
                $script:RealLast = Get-RealCursor
                Wait-RealMs $StepMs $Overlay $Tick
            }
            Wait-RealMs 120 $Overlay
        }
    } finally { [RealIn]::Button($b, $false) }
    $script:RealLast = Get-RealCursor
}

# a press held for -HoldMs at x, y (a button only, the pointer already there), released in finally
function Invoke-RealHold {
    param([Parameter(Mandatory)][int]$X, [Parameter(Mandatory)][int]$Y, [Parameter(Mandatory)][int]$HoldMs, [ValidateSet('left', 'right')][string]$Button = 'left', $Overlay, [scriptblock]$Tick)
    Move-RealPointer $X $Y -Overlay $Overlay
    Assert-RealUserAway
    Assert-RealTarget $X $Y
    $b = @{ left = 0; right = 1 }[$Button]
    [RealIn]::Button($b, $true)
    try { Wait-RealMs $HoldMs $Overlay $Tick; Assert-RealUserAway }
    finally { [RealIn]::Button($b, $false) }
    $script:RealLast = Get-RealCursor
}

# -Notches wheel turns (positive up, negative down) over x, y, each 120 apart by -EveryMs
function Invoke-RealWheel {
    param([Parameter(Mandatory)][int]$X, [Parameter(Mandatory)][int]$Y, [Parameter(Mandatory)][int]$Notches, [int]$EveryMs = 120, $Overlay)
    Move-RealPointer $X $Y -Overlay $Overlay
    $dir = if ($Notches -lt 0) { -1 } else { 1 }
    for ($i = 0; $i -lt [Math]::Abs($Notches); $i++) {
        Assert-RealUserAway
        Assert-RealTarget $X $Y
        [RealIn]::Wheel(120 * $dir)
        Wait-RealMs $EveryMs $Overlay
    }
}

# a key (a virtual-key code, or one letter) pressed, held -HoldMs and released (in finally); the foreground must be the run's
function Send-RealKey {
    param([Parameter(Mandatory)]$Key, [int]$HoldMs = 60, $Overlay, [scriptblock]$Tick)
    $vk = if ($Key -is [string] -and $Key.Length -eq 1) { [int][char]$Key.ToUpperInvariant() } else { [int]$Key }
    if ($vk -in 0x5B, 0x5C, 0x2E -or $vk -eq 0x73) { throw "refusing key 0x$('{0:x}' -f $vk): never the Win key, Delete or F4 here" }
    Assert-RealUserAway
    $f = Test-RealForeground
    if (-not $f.Ok) { throw "unsafe target: the foreground window (hwnd $($f.Hwnd), pid $($f.Pid)) is not the run's" }
    # the arrows, Home/End, Page Up/Down and Insert are extended keys: sent bare they read as the numpad's digits
    $ext = $vk -in 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2D
    [RealIn]::Key([uint16]$vk, $true, $ext)
    try { Wait-RealMs $HoldMs $Overlay $Tick }
    finally { [RealIn]::Key([uint16]$vk, $false, $ext) }
}

# a chord on the real keyboard: the modifiers (vk codes, e.g. 0x11 Ctrl) held round a tap of -Key; the
# foreground must be the run's, and every key is let go whatever happens
function Send-RealChord {
    param([Parameter(Mandatory)][int[]]$Mods, [Parameter(Mandatory)]$Key, [int]$HoldMs = 60, $Overlay)
    $vk = if ($Key -is [string] -and $Key.Length -eq 1) { [int][char]$Key.ToUpperInvariant() } else { [int]$Key }
    foreach ($m in @($Mods) + $vk) { if ($m -in 0x5B, 0x5C, 0x2E, 0x73, 0x12, 0xA4, 0xA5) { throw "refusing key 0x$('{0:x}' -f $m) in a chord: never Win, Alt, Delete or F4 here" } }
    Assert-RealUserAway
    $f = Test-RealForeground
    if (-not $f.Ok) { throw "unsafe target: the foreground window (hwnd $($f.Hwnd), pid $($f.Pid)) is not the run's" }
    $down = New-Object System.Collections.ArrayList
    try {
        foreach ($m in $Mods) { [RealIn]::Key([uint16]$m, $true, $false); $null = $down.Add($m); Wait-RealMs 30 $Overlay }
        [RealIn]::Key([uint16]$vk, $true, $false); $null = $down.Add($vk)
        Wait-RealMs $HoldMs $Overlay
    } finally {
        for ($i = $down.Count - 1; $i -ge 0; $i--) { [RealIn]::Key([uint16]$down[$i], $false, $false) }
    }
}

# the test-made window to the front (the real foreground, for the keys); true when it took it
function Set-RealFront {
    param([Parameter(Mandatory)][int64]$Hwnd)
    if ($script:RealPids -notcontains [int][LiveWin]::PidOf($Hwnd)) { throw 'unsafe target: not a window of the run' }
    $null = [RealIn]::Front($Hwnd)
    Wait-RealMs 250
    (Test-RealForeground).Hwnd -eq $Hwnd
}

# a screen copy of x,y,w,h saved as <shots>\<name>.png (the file's path)
function Save-RealScreen {
    param([Parameter(Mandatory)][int[]]$Rect, [Parameter(Mandatory)][string]$Name, [string]$Dir)
    if (-not $Dir) { $Dir = $script:RealShots }
    if (-not $Dir) { throw 'no folder for the screen copies (Set-RealShots)' }
    New-Item -ItemType Directory -Force $Dir | Out-Null
    $p = Join-Path $Dir "$Name.png"
    [RealIn]::ScreenPng($Rect[0], $Rect[1], $Rect[2], $Rect[3], $p)
    $p
}

# the tray icon of a sandbox overlay started with -Tray: x,y,w,h, or $null when it is in the overflow
function Get-RealTrayRect {
    param([Parameter(Mandatory)]$Overlay)
    $h = [RealIn]::FindOwned('chatq-overlay-tray', [int]$Overlay.Pid)
    if (-not $h) { return $null }
    [RealIn]::TrayRect($h, 1)
}

# a real click (or, -Hover, a rest) on the sandbox overlay's own tray icon. The taskbar is Explorer's, so the
# usual check (the window under is the run's) cannot hold; instead, read again just before the press: the
# point is in the sandbox icon's rect, in no other overlay's icon rect (the user's own), and Explorer's
# taskbar is under it. An icon in the overflow is refused (its flyout is never opened).
function Invoke-RealTrayClick {
    param([Parameter(Mandatory)]$Overlay, [ValidateSet('left', 'right')][string]$Button = 'left', [switch]$Hover, [int]$RestMs = 0)
    $r = Get-RealTrayRect $Overlay
    if (-not $r) { throw 'unsafe target: the sandbox tray icon is in the overflow (not opened)' }
    $x = $r[0] + [int]($r[2] / 2); $y = $r[1] + [int]($r[3] / 2)
    Move-RealPointer $x $y -Overlay $Overlay
    if ($RestMs) { Wait-RealMs $RestMs $Overlay }
    if ($Hover) { return @($x, $y) }
    Assert-RealUserAway
    $r2 = Get-RealTrayRect $Overlay
    if (-not $r2 -or $x -lt $r2[0] -or $x -ge $r2[0] + $r2[2] -or $y -lt $r2[1] -or $y -ge $r2[1] + $r2[3]) { throw "unsafe target at $x,$y : the sandbox tray icon moved ($($r2 -join ','))" }
    foreach ($o in @(Get-Process -Name 'chatq-overlay' -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne [int]$Overlay.Pid })) {
        $h = [RealIn]::FindOwned('chatq-overlay-tray', $o.Id)
        if ($h) { $u = [RealIn]::TrayRect($h, 1); if ($u -and $x -ge $u[0] - 4 -and $x -lt $u[0] + $u[2] + 4 -and $y -ge $u[1] - 4 -and $y -lt $u[1] + $u[3] + 4) { throw "unsafe target at $x,$y : the user's own overlay's tray icon" } }
    }
    $t = [RealIn]::Under($x, $y)
    $pn = try { (Get-Process -Id ([int]$t[1])).ProcessName } catch { '' }
    if ($pn -ne 'explorer' -or (Get-LiveWindowClass $t[0]) -ne 'Shell_TrayWnd') { throw "unsafe target at $x,$y : not the taskbar ($pn $(Get-LiveWindowClass $t[0]))" }
    $b = @{ left = 0; right = 1 }[$Button]
    [RealIn]::Button($b, $true)
    try { Wait-RealMs 70 $Overlay }
    finally { [RealIn]::Button($b, $false) }
    $script:RealLast = Get-RealCursor
    @($x, $y)
}

# the visible, drawn windows of the overlay now (the card, chip, panel ... told apart by size): the drive is off in a real-pointer run, so overlay-ui.json has no `drawn`
function Get-RealWins {
    param([Parameter(Mandatory)]$Overlay)
    @(Get-LiveWindows $Overlay -Visible | Where-Object { $_.W -gt 20 -and $_.H -gt 8 -and -not (Test-LiveWindowUnseen $_) })
}
