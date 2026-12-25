<#
The overlay kit: dot-sourced by the tests/live/overlay-*.ps1 scenario files
(and by anything else that wants a real chatq-overlay on a sandbox). It
stands in for the by-hand panel steps of TESTING.md: a real
chatq-overlay.exe on a data folder of its own, hidden (CHATQ_CLOAK), with no
tray (CHATQ_NOTRAY) and never in front (CHATQ_NOFRONT), a synthetic
overlay.json standing in for the host, the panel driven through
CHATQ_PANEL_DRIVE ([App.drive_line](native/overlay/src/app/pointer.rs)) and
its scene seam CHATQ_PANEL_SCENE ([App.cue_line](native/overlay/src/app/cue.rs)),
what it says read back from overlay-ui.json ([App.write_ui] and
[App.drawn](native/overlay/src/app.rs)), its windows read as Windows has them
and captured with PrintWindow flag 2.

Nothing here drives the real mouse, keyboard or foreground: the panel is
moved only by its own seams. Every artifact goes under
<repo>/data/live/<script>/<name>/ (data/ is git-ignored); the user's real
data folder and %USERPROFILE%\.claude are never touched.

Use, from a scenario file (see tests/live/overlay-smoke.ps1):

    . (Join-Path $PSScriptRoot 'overlay-kit.ps1')
    $sc = [ordered]@{ 'group.1' = @{ What = 'one line'; Run = { ... } } }
    exit (Invoke-LiveScenarios -Script 'overlay-group' -Scenarios $sc -Only $Only -List:$List)

Pure ASCII, Windows PowerShell 5.1 and pwsh 7.
#>

$ErrorActionPreference = 'Stop'
$script:LiveKitDir = $PSScriptRoot
$script:LiveRoot = Split-Path (Split-Path $PSScriptRoot)
$script:LiveScript = $null
$script:LiveStarted = New-Object System.Collections.ArrayList
$script:LivePass = 0
$script:LiveFail = 0
$script:LiveHand = 0

if (-not ('LiveWin' -as [type])) {
    # Windows PowerShell compiles against the framework; pwsh 7 needs the .NET assemblies named
    $refs = @('System.Drawing')
    if ($PSVersionTable.PSVersion.Major -ge 6) {
        $null = [Drawing.Bitmap]
        $dir = Split-Path ([Drawing.Bitmap].Assembly.Location)
        $refs = @('System.Runtime', 'System.Collections', 'System.Runtime.InteropServices', 'System.Drawing.Common', 'System.Drawing.Primitives', 'System.Text.Encoding.Extensions') +
            @(Get-ChildItem -LiteralPath $dir -Filter 'System.Private.Windows.*.dll' | ForEach-Object { $_.FullName })
    }
    Add-Type -ReferencedAssemblies $refs -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public class LiveWinInfo {
    public long Hwnd; public int Pid; public bool Visible;
    public int X, Y, W, H; public long ExStyle; public int Cloaked;
    public string Title; public string Class;
}
public class LivePixStat { public int Total, Visible, Distinct, MeanR, MeanG, MeanB; }

public static class LiveWin {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] static extern IntPtr GetWindowLongPtr(IntPtr h, int i);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int v, int size);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }

    // physical pixels, whatever this process's own DPI awareness
    static IntPtr Aware() { try { return SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) { return IntPtr.Zero; } }
    static void Back(IntPtr was) { if (was != IntPtr.Zero) SetThreadDpiAwarenessContext(was); }

    public static List<LiveWinInfo> Windows(int pid) {
        var all = new List<LiveWinInfo>();
        var was = Aware();
        try {
            EnumWindows((h, l) => {
                uint p; RECT r;
                GetWindowThreadProcessId(h, out p);
                if (p == pid && GetWindowRect(h, out r)) {
                    var w = new LiveWinInfo();
                    w.Hwnd = h.ToInt64(); w.Pid = (int)p; w.Visible = IsWindowVisible(h);
                    w.X = r.Left; w.Y = r.Top; w.W = r.Right - r.Left; w.H = r.Bottom - r.Top;
                    w.ExStyle = GetWindowLongPtr(h, -20).ToInt64();
                    int c = 0;
                    // DWMWA_CLOAKED (14), the read side of the cloak the panel sets
                    if (DwmGetWindowAttribute(h, 14, out c, 4) != 0) c = 0;
                    w.Cloaked = c;
                    var t = new StringBuilder(256); GetWindowText(h, t, 256); w.Title = t.ToString();
                    var k = new StringBuilder(256); GetClassName(h, k, 256); w.Class = k.ToString();
                    all.Add(w);
                }
                return true;
            }, IntPtr.Zero);
        } finally { Back(was); }
        return all;
    }

    public static long Foreground() { return GetForegroundWindow().ToInt64(); }

    public static int PidOf(long hwnd) {
        uint p = 0;
        if (hwnd != 0) GetWindowThreadProcessId(new IntPtr(hwnd), out p);
        return (int)p;
    }

    // x, y, w, h of the virtual screen, in physical pixels
    public static int[] VirtualScreen() {
        var was = Aware();
        try { return new[] { GetSystemMetrics(76), GetSystemMetrics(77), GetSystemMetrics(78), GetSystemMetrics(79) }; }
        finally { Back(was); }
    }

    // PrintWindow(hwnd, hdc, 2) (PW_RENDERFULLCONTENT) into a bitmap of the window's size
    public static Bitmap Capture(long hwnd) {
        var h = new IntPtr(hwnd);
        var was = Aware();
        int w, ht;
        try {
            RECT r;
            if (!GetWindowRect(h, out r)) throw new InvalidOperationException("no such window " + hwnd);
            w = r.Right - r.Left; ht = r.Bottom - r.Top;
        } finally { Back(was); }
        if (w <= 0 || ht <= 0) throw new InvalidOperationException("window " + hwnd + " is " + w + "x" + ht);
        var bmp = new Bitmap(w, ht, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(bmp)) {
            var dc = g.GetHdc();
            try { PrintWindow(h, dc, 2); } finally { g.ReleaseHdc(dc); }
        }
        return bmp;
    }

    // Captures the window back to back for totalMs, each with its start and end in ms on one
    // stopwatch (times: start0, end0, start1, end1, ...). At triggerMs (when >= 0) it moves
    // the file `from` to `to` (a scene or drive line) between two captures, and says when in
    // fired[0]; that is how a burst shows what follows a command, at the pace PrintWindow allows.
    [DllImport("user32.dll")] static extern int GetWindowRgn(IntPtr h, IntPtr rgn);
    [DllImport("gdi32.dll")] static extern IntPtr CreateRectRgn(int l, int t, int r, int b);
    [DllImport("gdi32.dll")] static extern int GetRgnBox(IntPtr rgn, out RECT r);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);

    // the window region's bounding box in window coordinates: { left, top, right, bottom }, { -1, -1, -1, -1 } for none
    public static int[] RegionBox(long hwnd) {
        var rgn = CreateRectRgn(0, 0, 0, 0);
        var was = Aware();
        try {
            if (GetWindowRgn(new IntPtr(hwnd), rgn) <= 0) return new[] { -1, -1, -1, -1 };
            RECT r; GetRgnBox(rgn, out r);
            return new[] { r.Left, r.Top, r.Right, r.Bottom };
        } finally { Back(was); DeleteObject(rgn); }
    }

    // an FNV-1a hash of every pixel: two captures with the same picture have the same one
    public static long Hash(Bitmap b) {
        int stride; var bytes = Bits(b, new Rectangle(0, 0, b.Width, b.Height), out stride);
        ulong h = 14695981039346656037UL;
        for (int j = 0; j < b.Height; j++) {
            for (int i = 0; i < b.Width * 4; i++) { h ^= bytes[j * stride + i]; h *= 1099511628211UL; }
        }
        return (long)h;
    }

    public static List<Bitmap> Burst(long hwnd, int totalMs, int triggerMs, string from, string to, List<double> times, double[] fired, List<int> regions) {
        var shots = new List<Bitmap>();
        var sw = System.Diagnostics.Stopwatch.StartNew();
        bool done = triggerMs < 0;
        fired[0] = -1;
        while (sw.Elapsed.TotalMilliseconds < totalMs) {
            if (!done && sw.Elapsed.TotalMilliseconds >= triggerMs) {
                if (System.IO.File.Exists(to)) System.IO.File.Delete(to);
                System.IO.File.Move(from, to);
                fired[0] = sw.Elapsed.TotalMilliseconds; done = true;
            }
            double a = sw.Elapsed.TotalMilliseconds;
            var rb = RegionBox(hwnd);
            var b = Capture(hwnd);
            regions.AddRange(rb);
            times.Add(a); times.Add(sw.Elapsed.TotalMilliseconds);
            shots.Add(b);
        }
        return shots;
    }

    // the bounding box of the pixels with alpha >= minAlpha and a channel >= minLum (a window
    // PrintWindow gives on black, all opaque: the art is what is not black): { count, x0, y0, x1, y1 }
    // (box -1 when none)
    public static int[] Box(Bitmap b, int minAlpha, int minLum) {
        var o = new[] { 0, -1, -1, -1, -1 };
        int stride; var bytes = Bits(b, new Rectangle(0, 0, b.Width, b.Height), out stride);
        int x0 = int.MaxValue, y0 = int.MaxValue, x1 = -1, y1 = -1, n = 0;
        for (int j = 0; j < b.Height; j++) {
            for (int i = 0; i < b.Width; i++) {
                int p = j * stride + i * 4;
                if (bytes[p + 3] < minAlpha) continue;
                if (Math.Max(bytes[p], Math.Max(bytes[p + 1], bytes[p + 2])) < minLum) continue;
                n++;
                if (i < x0) x0 = i; if (j < y0) y0 = j; if (i > x1) x1 = i; if (j > y1) y1 = j;
            }
        }
        o[0] = n;
        if (n > 0) { o[1] = x0; o[2] = y0; o[3] = x1; o[4] = y1; }
        return o;
    }

    static byte[] Bits(Bitmap b, Rectangle r, out int stride) {
        var d = b.LockBits(r, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        try {
            stride = Math.Abs(d.Stride);
            var bytes = new byte[stride * r.Height];
            Marshal.Copy(d.Scan0, bytes, 0, bytes.Length);
            return bytes;
        } finally { b.UnlockBits(d); }
    }

    static Rectangle Clip(Rectangle r, int w, int h) {
        return Rectangle.Intersect(r, new Rectangle(0, 0, w, h));
    }

    // pixel count, pixels with any alpha, distinct colours (to 4096), their mean colour
    public static LivePixStat Stats(Bitmap b, int x, int y, int w, int h) {
        var r = Clip(new Rectangle(x, y, w, h), b.Width, b.Height);
        var s = new LivePixStat();
        if (r.Width <= 0 || r.Height <= 0) return s;
        int stride; var bytes = Bits(b, r, out stride);
        var seen = new HashSet<int>();
        long sr = 0, sg = 0, sb = 0;
        for (int j = 0; j < r.Height; j++) {
            for (int i = 0; i < r.Width; i++) {
                int o = j * stride + i * 4;
                int a = bytes[o + 3];
                s.Total++;
                if (a == 0) continue;
                s.Visible++;
                sb += bytes[o]; sg += bytes[o + 1]; sr += bytes[o + 2];
                if (seen.Count < 4096) seen.Add((bytes[o + 2] << 16) | (bytes[o + 1] << 8) | bytes[o]);
            }
        }
        s.Distinct = seen.Count;
        if (s.Visible > 0) { s.MeanR = (int)(sr / s.Visible); s.MeanG = (int)(sg / s.Visible); s.MeanB = (int)(sb / s.Visible); }
        return s;
    }

    // pixels differing by more than tol in any channel inside the box (clipped to both), and
    // the differing pixels' bounding box: { count, x0, y0, x1, y1 } (box -1 when none)
    public static int[] Diff(Bitmap a, Bitmap b, int x, int y, int w, int h, int tol) {
        var r = Clip(Clip(new Rectangle(x, y, w, h), a.Width, a.Height), b.Width, b.Height);
        var o = new[] { 0, -1, -1, -1, -1 };
        if (r.Width <= 0 || r.Height <= 0) return o;
        int sa, sb; var ba = Bits(a, r, out sa); var bb = Bits(b, r, out sb);
        int x0 = int.MaxValue, y0 = int.MaxValue, x1 = -1, y1 = -1, n = 0;
        for (int j = 0; j < r.Height; j++) {
            for (int i = 0; i < r.Width; i++) {
                int pa = j * sa + i * 4, pb = j * sb + i * 4;
                bool d = false;
                for (int c = 0; c < 4; c++) if (Math.Abs(ba[pa + c] - bb[pb + c]) > tol) { d = true; break; }
                if (!d) continue;
                n++;
                if (i < x0) x0 = i; if (j < y0) y0 = j; if (i > x1) x1 = i; if (j > y1) y1 = j;
            }
        }
        o[0] = n;
        if (n > 0) { o[1] = r.X + x0; o[2] = r.Y + y0; o[3] = r.X + x1; o[4] = r.Y + y1; }
        return o;
    }
}
'@
}

# ---- counters and the check lines ------------------------------------------

function Check {
    param([Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][bool]$Ok, [string]$Detail = '')
    $tail = if ($Detail) { " : $Detail" } else { '' }
    if ($Ok) { $script:LivePass++; Write-Host "PASS $Id$tail" } else { $script:LiveFail++; Write-Host "FAIL $Id$tail" }
}

function Hand {
    param([Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$Text)
    $script:LiveHand++
    Write-Host "HAND $Id : $Text"
}

# ---- the exe ---------------------------------------------------------------

function Get-LiveRoot { $script:LiveRoot }

# The overlay exe: -Exe as given, else the live target dir's, built first
# unless it is newer than every file under the overlay's own sources
# (native/overlay/src, native/overlay/collect/src, the core crates' src, the
# manifests). Built into its own target dir, never the launcher's.
function Get-LiveOverlayExe {
    param([string]$Exe, [switch]$Force)
    if ($Exe) {
        if (-not (Test-Path -LiteralPath $Exe)) { throw "the overlay exe $Exe does not exist" }
        return (Resolve-Path -LiteralPath $Exe).Path
    }
    $root = $script:LiveRoot
    $target = Join-Path $root 'native\overlay\target\live'
    $built = Join-Path $target 'release\chatq-overlay.exe'
    $newest = [datetime]::MinValue
    $dirs = @('native\overlay\src', 'native\overlay\collect\src') + @(
        Get-ChildItem -LiteralPath (Join-Path $root 'native\crates') -Directory -ErrorAction SilentlyContinue |
            ForEach-Object { Join-Path 'native\crates' (Join-Path $_.Name 'src') })
    foreach ($d in $dirs) {
        $p = Join-Path $root $d
        if (-not (Test-Path -LiteralPath $p)) { continue }
        foreach ($f in Get-ChildItem -LiteralPath $p -Recurse -File) { if ($f.LastWriteTime -gt $newest) { $newest = $f.LastWriteTime } }
    }
    foreach ($f in 'native\overlay\Cargo.toml', 'native\overlay\build.rs', 'native\overlay\collect\Cargo.toml') {
        $p = Join-Path $root $f
        if ((Test-Path -LiteralPath $p) -and (Get-Item -LiteralPath $p).LastWriteTime -gt $newest) { $newest = (Get-Item -LiteralPath $p).LastWriteTime }
    }
    if (-not $Force -and (Test-Path -LiteralPath $built) -and (Get-Item -LiteralPath $built).LastWriteTime -ge $newest) { return $built }
    $log = Join-Path $root "data\live\overlay-build-$PID.log"
    New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null
    Write-Host "building the overlay exe into $target (log $log)"
    $was = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & cargo build --release --manifest-path (Join-Path $root 'native\overlay\Cargo.toml') --config (Join-Path $root 'native\.cargo\config.toml') --target-dir $target -p chatq-overlay -j 4 2>&1 | Out-File -LiteralPath $log -Encoding ascii
        $code = $LASTEXITCODE
    } finally { $ErrorActionPreference = $was }
    if ($code -or -not (Test-Path -LiteralPath $built)) { throw "cargo build failed ($code), see $log" }
    $built
}

# ---- the sandbox -----------------------------------------------------------

function Remove-LiveTree {
    param([Parameter(Mandatory)][string]$Path)
    $live = Join-Path $script:LiveRoot 'data\live'
    $full = [IO.Path]::GetFullPath($Path)
    if (-not $full.StartsWith([IO.Path]::GetFullPath($live) + '\', [StringComparison]::OrdinalIgnoreCase)) { throw "refusing to remove ${full}: not under $live" }
    for ($i = 0; $i -lt 20 -and (Test-Path -LiteralPath $full); $i++) {
        try { Remove-Item -LiteralPath $full -Recurse -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 250 }
    }
    if (Test-Path -LiteralPath $full) { throw "could not remove $full (a process still holds it?)" }
}

# data/live/<script>/<name>/ wiped and made: data\ (the overlay's data
# folder, its claude\ the snapshot's claudeHome) and shots\ (captures). The
# script defaults to the running scenario file's name.
function New-LiveSandbox {
    param([Parameter(Mandatory)][string]$Name, [string]$Script)
    if (-not $Script) { $Script = $script:LiveScript }
    if (-not $Script) {
        $f = (Get-PSCallStack | Where-Object { $_.ScriptName -and (Split-Path $_.ScriptName -Leaf) -ne 'overlay-kit.ps1' } | Select-Object -First 1).ScriptName
        $Script = if ($f) { [IO.Path]::GetFileNameWithoutExtension($f) } else { 'adhoc' }
    }
    $root = Join-Path $script:LiveRoot "data\live\$Script\$Name"
    Remove-LiveTree $root
    $data = Join-Path $root 'data'
    $claude = Join-Path $data 'claude'
    $shots = Join-Path $root 'shots'
    foreach ($d in $data, $claude, $shots) { New-Item -ItemType Directory -Force $d | Out-Null }
    $sb = [pscustomobject]@{ Name = $Name; Script = $Script; Root = $root; Data = $data; Claude = $claude; Shots = $shots; Snap = $null; LastAt = [int64]0 }
    $sb.Snap = @{
        Rows = @(New-LiveRow -Title 'live chat 1'); Recent = @(); RecentMore = @(); Events = @(); Commands = @(); Counts = $null
        Header = [ordered]@{}
        Config = [ordered]@{ characterSize = 100 }
        Ui = [ordered]@{ spin = $false; console = $false; closing = $false; script = ''; claudeHome = $claude; tabs = @() }
    }
    $sb
}

# a skin pack folder (one with skin.json) copied into the sandbox's skins\
function Copy-LiveSkin {
    param([Parameter(Mandatory)]$Sandbox, [Parameter(Mandatory)][string]$Pack)
    $dst = Join-Path $Sandbox.Data 'skins'
    New-Item -ItemType Directory -Force $dst | Out-Null
    Copy-Item -Recurse -Force -LiteralPath $Pack -Destination $dst
}

# ---- the snapshot ----------------------------------------------------------

# A row as the host writes one (the python director's Scene.row): key
# s:<sessionId>, a cutoff row's stop and resetsAt, a queued row a job with a
# sendAt. -Extra keys are laid over.
function New-LiveRow {
    param([string]$Title = 'live chat', [string]$Status = 'idle', [string]$Kind, [string]$Provider = 'claude',
        [string]$Project = 'live', [string]$Cwd, [string]$Prompt = '', [string]$StateText = '', [string]$SessionId,
        [string]$Where = 'here', [int64]$Since = 0, [hashtable]$Extra)
    if (-not $SessionId) { $SessionId = [guid]::NewGuid().ToString() }
    if (-not $Cwd) { $Cwd = "C:\nowhere\$Project" }
    if (-not $Kind) { $Kind = switch ($Status) { 'cutoff' { 'cutoff' } 'queued' { 'job' } default { 'session' } } }
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    if ($Since -le 0) { $Since = $now }
    $r = [ordered]@{ key = "s:$SessionId"; kind = $Kind; provider = $Provider; status = $Status; where = $Where; sessionId = $SessionId
        title = $Title; project = $Project; cwd = $Cwd; prompt = $Prompt; stateText = $StateText; since = $Since }
    if ($Status -eq 'cutoff') { $r.stop = 'limit'; $r.resetsAt = $now + 30 * 60000 }
    if ($Status -eq 'queued') { $r.sendAt = $Since + 30 * 60000 }
    if ($Extra) { foreach ($k in $Extra.Keys) { $r[$k] = $Extra[$k] } }
    $r
}

# counts by the python director's COUNTS: the tray's dot and the head read these
function Get-LiveCounts {
    param($Rows)
    $map = @{ 'waiting' = 'waiting'; 'needs-input' = 'needsInput'; 'busy' = 'busy'; 'running' = 'running'; 'idle' = 'idle'; 'queued' = 'queued'; 'cutoff' = 'cutOff' }
    $c = [ordered]@{ waiting = 0; needsInput = 0; busy = 0; running = 0; idle = 0; queued = 0; cutOff = 0; unread = 0; auto = 0 }
    foreach ($r in @($Rows)) { $k = $map[[string]$r.status]; if ($k) { $c[$k]++ } }
    $c
}

# overlay.json, written whole through a rename, its `at` always newer than
# the last (the panel drops a snapshot whose `at` did not move, and one not
# renewed for 20 s ends the panel). Named parts are kept in the sandbox and
# written again by every later call, so a refresh is Write-LiveSnap $sb:
#   -Rows -Recent -RecentMore -Events -Commands   arrays (New-LiveRow rows)
#   -Header -Config -Ui                           tables, laid over the defaults key by key
#   -Counts                                       a table; unset, worked out from the rows
function Write-LiveSnap {
    param([Parameter(Mandatory)]$Sandbox, $Rows, $Recent, $RecentMore, $Events, $Commands, $Counts, $Header, $Config, $Ui)
    $s = $Sandbox.Snap
    foreach ($k in 'Rows', 'Recent', 'RecentMore', 'Events', 'Commands') {
        if ($PSBoundParameters.ContainsKey($k)) { $s[$k] = @($PSBoundParameters[$k]) }
    }
    if ($PSBoundParameters.ContainsKey('Counts')) { $s.Counts = $Counts }
    foreach ($k in 'Header', 'Config', 'Ui') {
        if (-not $PSBoundParameters.ContainsKey($k) -or -not $PSBoundParameters[$k]) { continue }
        $src = $PSBoundParameters[$k]
        foreach ($key in @($src.Keys)) { $s[$k][$key] = $src[$key] }
    }
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $at = [Math]::Max($now, $Sandbox.LastAt + 1)
    $Sandbox.LastAt = $at
    $counts = if ($s.Counts) { $s.Counts } else { Get-LiveCounts $s.Rows }
    $snap = [ordered]@{ schema = 1; version = '0.0.0'; pid = $PID; at = $at; header = $s.Header; counts = $counts; config = $s.Config
        commands = @($s.Commands); rows = @($s.Rows); recent = @($s.Recent); recentMore = @($s.RecentMore); events = @($s.Events); ui = $s.Ui }
    $tmp = Join-Path $Sandbox.Data 'overlay.json.tmp'
    $dst = Join-Path $Sandbox.Data 'overlay.json'
    [IO.File]::WriteAllText($tmp, (ConvertTo-Json $snap -Depth 10 -Compress))
    for ($i = 0; $i -lt 5; $i++) {
        try { Move-Item -LiteralPath $tmp -Destination $dst -Force -ErrorAction Stop; break } catch { Start-Sleep -Milliseconds 40 }
    }
}

# ---- the process -----------------------------------------------------------

# Starts the overlay on the sandbox: cloaked, no tray, never in front,
# CHATQ_PANEL_DRIVE at <data>\drive (-NoDrive leaves it out), and
# CHATQ_PANEL_SCENE at -Scene's file, or <data>\scene-in with -SceneSeam.
# -Seen leaves CHATQ_CLOAK out (a real pointer needs a window it can see), -Tray leaves CHATQ_NOTRAY out.
# -State is written as overlay-state.json first (skin, disguise = Panel view,
# hidden, collapsed, x, y). -Env lays more variables over the child's.
# Waits for overlay-ui.json to say `drawn`, then -SettleMs more; throws when
# it does not come. Returns the handle every other call takes:
#   Process Pid Data Drive Scene UiFile LogFile Sandbox Exe Env
function Start-LiveOverlay {
    param([Parameter(Mandatory)]$Sandbox, [string]$Exe, [hashtable]$State, [hashtable]$Env, [string]$Scene, [switch]$SceneSeam,
        [switch]$NoDrive, [switch]$Seen, [switch]$Tray, [int64]$Since = 0, [int]$TimeoutMs = 20000, [int]$SettleMs = 1500)
    $Exe = Get-LiveOverlayExe -Exe $Exe
    $data = $Sandbox.Data
    $drive = Join-Path $data 'drive'
    if ($SceneSeam -and -not $Scene) { $Scene = Join-Path $data 'scene-in' }
    foreach ($n in 'drive', 'drive.tmp', 'scene-in', 'scene-in.tmp', 'overlay-ui.json', 'overlay-cmd') {
        $p = Join-Path $data $n
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
    }
    if ($State) { [IO.File]::WriteAllText((Join-Path $data 'overlay-state.json'), (ConvertTo-Json $State -Compress)) }
    if ($Since -le 0) { $Since = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe, ('"' + $data + '" --since ' + $Since))
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.WorkingDirectory = $data
    foreach ($k in 'CHATQ_CLOAK', 'CHATQ_NOTRAY', 'CHATQ_NOFRONT') { $psi.Environment[$k] = '1' }
    # -Seen / -Tray serve the approved real-input run (tests/live/overlay-real-input.ps1): the panel reads
    # CHATQ_CLOAK and CHATQ_NOTRAY with var_os().is_some(), so an empty value would still cloak: remove them
    if ($Seen) { $null = $psi.Environment.Remove('CHATQ_CLOAK') }
    if ($Tray) { $null = $psi.Environment.Remove('CHATQ_NOTRAY') }
    foreach ($k in 'CHATQ_PANEL_DRIVE', 'CHATQ_PANEL_SCENE') { if ($psi.Environment.ContainsKey($k)) { $null = $psi.Environment.Remove($k) } }
    $psi.Environment['CLAUDE_CONFIG_DIR'] = $Sandbox.Claude
    if (-not $NoDrive) { $psi.Environment['CHATQ_PANEL_DRIVE'] = $drive }
    if ($Scene) { $psi.Environment['CHATQ_PANEL_SCENE'] = $Scene }
    if ($Env) { foreach ($k in $Env.Keys) { $psi.Environment[$k] = [string]$Env[$k] } }
    Write-LiveSnap $Sandbox
    $p = [Diagnostics.Process]::Start($psi)
    $ov = [pscustomobject]@{ Process = $p; Pid = $p.Id; Data = $data; Drive = $drive; Scene = $Scene; UiFile = (Join-Path $data 'overlay-ui.json')
        LogFile = (Join-Path $data 'logs\overlay-panel.log'); Sandbox = $Sandbox; Exe = $Exe; Env = $Env }
    $null = $script:LiveStarted.Add($ov)
    if ($NoDrive) { return $ov }
    $t = [Diagnostics.Stopwatch]::StartNew()
    $u = $null
    while ($t.ElapsedMilliseconds -lt $TimeoutMs) {
        $u = Get-LiveUi $ov
        if ($u -and $u.drawn) { break }
        if ($p.HasExited) { throw "the overlay exited ($($p.ExitCode)) before it drew; log $($ov.LogFile)" }
        Start-Sleep -Milliseconds 200
        Write-LiveSnap $Sandbox
    }
    if (-not ($u -and $u.drawn)) { throw "no overlay-ui.json with drawn in $TimeoutMs ms; log $($ov.LogFile)" }
    Wait-LiveMs $ov $SettleMs
    $ov
}

# sleeps -Ms, writing a fresh snapshot each second so the panel stays up
function Wait-LiveMs {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][int]$Ms)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $next = 0
    while ($t.ElapsedMilliseconds -lt $Ms) {
        if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $Overlay.Sandbox; $next += 1000 }
        Start-Sleep -Milliseconds ([Math]::Min(100, [Math]::Max(1, $Ms - $t.ElapsedMilliseconds)))
    }
}

# ---- the drive and the scene seam ------------------------------------------

# Test-Path that counts "Access is denied" as still there: while the panel
# deletes a drive or scene file it can sit delete-pending and Test-Path throws.
function Test-LivePath {
    param([Parameter(Mandatory)][string]$Path)
    try { Test-Path -LiteralPath $Path -ErrorAction Stop } catch { $true }
}

# Writes one drive line (or several, an array) as one file and waits until
# the panel has taken it (the file gone: App::drive_poll), then -SettleMs:
# 400 for a click, about 2500 past a view's cross-fade. Returns false when
# the line was not taken in -TakenMs, or the panel is gone.
function Send-LiveDrive {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)]$Line, [int]$SettleMs = 400, [int]$TakenMs = 5000)
    if ($Overlay.Process.HasExited) { return $false }
    $drive = $Overlay.Drive
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ((Test-LivePath $drive) -and $t.ElapsedMilliseconds -lt $TakenMs) { Start-Sleep -Milliseconds 50 }
    Write-LiveSnap $Overlay.Sandbox
    $tmp = "$drive.tmp"
    [IO.File]::WriteAllText($tmp, ((@($Line) -join "`n") + "`n"))
    # the panel may still hold the last file while it deletes it: on a
    # loaded PC the move can meet "Access is denied" for a moment
    for ($i = 0; ; $i++) {
        try { Move-Item -LiteralPath $tmp -Destination $drive -Force -ErrorAction Stop; break }
        catch { if ($i -ge 40) { throw }; Start-Sleep -Milliseconds 50 }
    }
    $t.Restart()
    while ((Test-LivePath $drive) -and $t.ElapsedMilliseconds -lt $TakenMs) { Start-Sleep -Milliseconds 50 }
    $taken = -not (Test-LivePath $drive)
    Wait-LiveMs $Overlay $SettleMs
    $taken
}

# One scene line (say <json>, mood <name> [ms], clear, end, patch <json>,
# unpatch, lines on|off, fire <event> [w], drive <line>), the file written
# whole through a rename once the last has gone, then waited for to be taken.
function Send-LiveScene {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)]$Line, [int]$SettleMs = 300, [int]$TakenMs = 5000)
    if (-not $Overlay.Scene) { throw 'the overlay was started with no scene seam (-SceneSeam)' }
    $f = $Overlay.Scene
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ((Test-LivePath $f) -and $t.ElapsedMilliseconds -lt $TakenMs) { Start-Sleep -Milliseconds 50 }
    $tmp = "$f.tmp"
    [IO.File]::WriteAllText($tmp, ((@($Line) -join "`n") + "`n"))
    Move-Item -LiteralPath $tmp -Destination $f -Force
    $t.Restart()
    while ((Test-LivePath $f) -and $t.ElapsedMilliseconds -lt $TakenMs) { Start-Sleep -Milliseconds 50 }
    $taken = -not (Test-LivePath $f)
    Wait-LiveMs $Overlay $SettleMs
    $taken
}

# ---- what the panel says ---------------------------------------------------

# overlay-ui.json parsed (the file is written whole through a rename); null when absent or caught mid-write
function Get-LiveUi {
    param([Parameter(Mandatory)]$Overlay)
    try { [IO.File]::ReadAllText($Overlay.UiFile) | ConvertFrom-Json } catch { $null }
}

# Polls overlay-ui.json until -Predicate says yes ({ param($u) $u.drawn.hud } or { $_.drawn.hud }), refreshing the snapshot; returns the ui, or $null at -Timeout ms
function Wait-LiveUi {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][scriptblock]$Predicate, [int]$Timeout = 5000)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $next = 0
    while ($true) {
        $u = Get-LiveUi $Overlay
        if ($u) {
            $ok = $false
            try { $ok = [bool]($u | ForEach-Object { & $Predicate $_ } | Select-Object -Last 1) } catch { $ok = $false }
            if ($ok) { return $u }
        }
        if ($t.ElapsedMilliseconds -ge $Timeout -or $Overlay.Process.HasExited) { return $null }
        if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $Overlay.Sandbox; $next += 1000 }
        Start-Sleep -Milliseconds 100
    }
}

# a log file read while its writer still has it open
function Read-LiveFile {
    param([Parameter(Mandatory)][string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    $s = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite, Delete')
    try { ([IO.StreamReader]::new($s)).ReadToEnd() } finally { $s.Dispose() }
}

# Polls a file (the panel's log: $ov.LogFile) for a regex; returns the Match, or $null at -Timeout ms. -Overlay keeps its snapshot fresh while waiting.
function Wait-LiveLog {
    param([Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][string]$Pattern, [int]$Timeout = 5000, $Overlay)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $next = 0
    while ($true) {
        $m = [regex]::Match((Read-LiveFile $Path), $Pattern)
        if ($m.Success) { return $m }
        if ($t.ElapsedMilliseconds -ge $Timeout) { return $null }
        if ($Overlay) {
            if ($Overlay.Process.HasExited) { return $null }
            if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $Overlay.Sandbox; $next += 1000 }
        }
        Start-Sleep -Milliseconds 100
    }
}

# ---- the windows -----------------------------------------------------------

# The process's top-level windows: Hwnd Pid Visible X Y W H (physical px)
# ExStyle Cloaked (DWM, non-zero = cloaked) Title Class. -Visible: shown ones
# only; -All: winit's helper window too (left out by default).
function Get-LiveWindows {
    param([Parameter(Mandatory)]$Overlay, [switch]$Visible, [switch]$All)
    $found = @([LiveWin]::Windows([int]$Overlay.Pid))
    # winit's own 18x18 event-target window (a layered, input-less helper) is no panel window
    if (-not $All) { $found = @($found | Where-Object { $_.Class -ne 'Winit Thread Event Target' }) }
    if ($Visible) { $found = @($found | Where-Object { $_.Visible }) }
    $found
}

function Get-LiveForeground { [LiveWin]::Foreground() }

# the process id that owns a window (the foreground's, to tell it is not ours)
function Get-LiveWindowPid { param([Parameter(Mandatory)][int64]$Hwnd) [LiveWin]::PidOf($Hwnd) }

function Format-LiveWindow {
    param($W)
    '0x{0:x} {1},{2} {3}x{4} vis={5} cloaked={6} ex=0x{7:x} {8}' -f $W.Hwnd, $W.X, $W.Y, $W.W, $W.H, $W.Visible, $W.Cloaked, $W.ExStyle, $W.Class
}

# a window nobody can see: not shown, cloaked, or wholly off the virtual screen
function Test-LiveWindowUnseen {
    param([Parameter(Mandatory)]$W)
    if (-not $W.Visible -or $W.Cloaked) { return $true }
    $v = [LiveWin]::VirtualScreen()
    $W.X + $W.W -le $v[0] -or $W.Y + $W.H -le $v[1] -or $W.X -ge $v[0] + $v[2] -or $W.Y -ge $v[1] + $v[3]
}

# PrintWindow(hwnd, hdc, 2) into a bitmap of the window's size, saved as a PNG at -Path when given; returns the Bitmap (the caller disposes it)
function Save-LiveCapture {
    param([Parameter(Mandatory)][int64]$Hwnd, [string]$Path)
    $bm = [LiveWin]::Capture($Hwnd)
    if ($Path) {
        New-Item -ItemType Directory -Force (Split-Path -Parent $Path) | Out-Null
        $bm.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    }
    $bm
}

# Back-to-back PrintWindow captures of a window for -TotalMs, as fast as it goes. -Trigger moves
# the file -From to -To (the scene seam's line, a drive line) at -TriggerMs into the burst.
# Returns @{ Shots (Bitmaps, the caller disposes them); Start, End (ms of each capture on the
# burst's own clock); FiredAt (ms the file was moved, -1 for none) }
function Get-LiveBurst {
    param([Parameter(Mandatory)][int64]$Hwnd, [int]$TotalMs = 1000, [int]$TriggerMs = -1, [string]$From, [string]$To)
    $t = New-Object 'System.Collections.Generic.List[double]'
    $fired = New-Object 'double[]' 1
    $rg = New-Object 'System.Collections.Generic.List[int]'
    $shots = [LiveWin]::Burst($Hwnd, $TotalMs, $TriggerMs, $From, $To, $t, $fired, $rg)
    $n = $shots.Count
    @{ Shots = @($shots); Start = @(for ($i = 0; $i -lt $n; $i++) { $t[2 * $i] }); End = @(for ($i = 0; $i -lt $n; $i++) { $t[2 * $i + 1] })
        Region = @(for ($i = 0; $i -lt $n; $i++) { , @($rg[4 * $i], $rg[4 * $i + 1], $rg[4 * $i + 2], $rg[4 * $i + 3]) }); FiredAt = $fired[0] }
}

# a picture's hash: equal pictures, equal hashes
function Get-LiveHash { param([Parameter(Mandatory)]$Bitmap) [LiveWin]::Hash($Bitmap) }

# Count and bounding box (x0,y0,x1,y1; empty when none) of the pixels with alpha >= -MinAlpha and
# a channel >= -MinLum (PrintWindow gives a window opaque on black: -MinLum 32 is "not black")
function Get-LiveBox {
    param([Parameter(Mandatory)]$Bitmap, [int]$MinAlpha = 16, [int]$MinLum = 0)
    $r = [LiveWin]::Box($Bitmap, $MinAlpha, $MinLum)
    [pscustomobject]@{ Count = $r[0]; Box = if ($r[0]) { @($r[1], $r[2], $r[3], $r[4]) } else { @() } }
}

function ConvertTo-LiveRect {
    param($Rect, $Bm)
    if ($Rect) { return @([int]$Rect[0], [int]$Rect[1], [int]$Rect[2], [int]$Rect[3]) }
    @(0, 0, [int]$Bm.Width, [int]$Bm.Height)
}

# Total, Visible (any alpha), Distinct (colours, to 4096), MeanR/G/B of a region (-Rect x,y,w,h; all when left out)
function Get-LivePixelStats {
    param([Parameter(Mandatory)]$Bitmap, [int[]]$Rect)
    $r = ConvertTo-LiveRect $Rect $Bitmap
    [LiveWin]::Stats($Bitmap, $r[0], $r[1], $r[2], $r[3])
}

# a region with nothing drawn: no pixel with alpha, or fewer than -MinColors distinct colours
function Test-LiveBlank {
    param([Parameter(Mandatory)]$Bitmap, [int[]]$Rect, [int]$MinColors = 4)
    $s = Get-LivePixelStats $Bitmap -Rect $Rect
    $s.Visible -eq 0 -or $s.Distinct -lt $MinColors
}

# Count and bounding box (Box = x0,y0,x1,y1; empty when none) of the pixels that differ by more than -Tolerance in any channel
function Get-LiveDiff {
    param([Parameter(Mandatory)]$A, [Parameter(Mandatory)]$B, [int[]]$Rect, [int]$Tolerance = 8)
    $r = if ($Rect) { ConvertTo-LiveRect $Rect $A } else { @(0, 0, [Math]::Min($A.Width, $B.Width), [Math]::Min($A.Height, $B.Height)) }
    $d = [LiveWin]::Diff($A, $B, $r[0], $r[1], $r[2], $r[3], $Tolerance)
    [pscustomobject]@{ Count = $d[0]; Box = if ($d[0]) { @($d[1], $d[2], $d[3], $d[4]) } else { @() } }
}

# two captures differ by at least -MinPixels pixels (in -Rect when given)
function Test-LiveDiffers {
    param([Parameter(Mandatory)]$A, [Parameter(Mandatory)]$B, [int[]]$Rect, [int]$Tolerance = 8, [int]$MinPixels = 1)
    (Get-LiveDiff $A $B -Rect $Rect -Tolerance $Tolerance).Count -ge $MinPixels
}

# two captures differ, and only inside -Box (x,y,w,h): "only this box changed"
function Test-LiveDiffOnlyIn {
    param([Parameter(Mandatory)]$A, [Parameter(Mandatory)]$B, [Parameter(Mandatory)][int[]]$Box, [int]$Tolerance = 8)
    $d = Get-LiveDiff $A $B -Tolerance $Tolerance
    $d.Count -gt 0 -and $d.Box[0] -ge $Box[0] -and $d.Box[1] -ge $Box[1] -and $d.Box[2] -lt $Box[0] + $Box[2] -and $d.Box[3] -lt $Box[1] + $Box[3]
}

# the pixel at x,y as @(a, r, g, b)
function Get-LiveColorAt {
    param([Parameter(Mandatory)]$Bitmap, [Parameter(Mandatory)][int]$X, [Parameter(Mandatory)][int]$Y)
    $c = $Bitmap.GetPixel($X, $Y)
    @([int]$c.A, [int]$c.R, [int]$c.G, [int]$c.B)
}

# the pixel at x,y is -Rgb (r,g,b) within -Tolerance per channel
function Test-LiveColorAt {
    param([Parameter(Mandatory)]$Bitmap, [Parameter(Mandatory)][int]$X, [Parameter(Mandatory)][int]$Y, [Parameter(Mandatory)][int[]]$Rgb, [int]$Tolerance = 12)
    $c = Get-LiveColorAt $Bitmap $X $Y
    ([Math]::Abs($c[1] - $Rgb[0]) -le $Tolerance) -and ([Math]::Abs($c[2] - $Rgb[1]) -le $Tolerance) -and ([Math]::Abs($c[3] - $Rgb[2]) -le $Tolerance)
}

# ---- the end ---------------------------------------------------------------

# stdin closed (the panel's quit), waited for, else killed; only the process this kit started. Returns @{ Exited; Killed; ExitCode }
function Stop-LiveOverlay {
    param([Parameter(Mandatory)]$Overlay, [int]$WaitMs = 8000)
    $p = $Overlay.Process
    $killed = $false
    if (-not $p.HasExited) {
        try { $p.StandardInput.Close() } catch { }
        if (-not $p.WaitForExit($WaitMs)) { try { $p.Kill(); $null = $p.WaitForExit(5000) } catch { }; $killed = $true }
    }
    $script:LiveStarted.Remove($Overlay)
    [pscustomobject]@{ Exited = $p.HasExited; Killed = $killed; ExitCode = if ($p.HasExited) { $p.ExitCode } else { $null } }
}

# every overlay this kit started that is still up: the runner's finally
function Stop-LiveAll {
    foreach ($ov in @($script:LiveStarted)) { try { $null = Stop-LiveOverlay $ov -WaitMs 3000 } catch { } }
}

# The runner. -Scenarios: an ordered table id -> @{ What = '...'; Run = { ... } }.
# -List prints each id and its What; -Only takes ids (smoke.1) or a group
# (smoke) and runs those, else all. A scenario's checks are Check / Hand
# lines; one that throws is a FAIL, one that checks nothing a FAIL. Overlays
# a scenario left up are stopped after it. Prints `pass N fail N hand N` and
# returns the exit code: the FAIL lines, at most 255.
function Invoke-LiveScenarios {
    param([Parameter(Mandatory)][string]$Script, [Parameter(Mandatory)][System.Collections.IDictionary]$Scenarios, [string[]]$Only, [switch]$List)
    $script:LiveScript = $Script
    if ($List) {
        foreach ($id in $Scenarios.Keys) { Write-Host ('{0} : {1}' -f $id, $Scenarios[$id].What) }
        return 0
    }
    $want = @($Only | Where-Object { $_ } | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
    $script:LivePass = 0; $script:LiveFail = 0; $script:LiveHand = 0
    foreach ($w in $want) {
        if (-not ($Scenarios.Keys | Where-Object { $_ -eq $w -or $_ -like "$w.*" })) { $script:LiveFail++; Write-Host "FAIL $w : no such scenario in $Script" }
    }
    try {
        foreach ($id in @($Scenarios.Keys)) {
            if ($want -and -not ($want | Where-Object { $_ -eq $id -or $id -like "$_.*" })) { continue }
            $before = $script:LivePass + $script:LiveFail + $script:LiveHand
            try { & $Scenarios[$id].Run }
            catch { $script:LiveFail++; Write-Host "FAIL $id : threw $($_.Exception.Message) at $($_.InvocationInfo.PositionMessage -replace '\s+', ' ')" }
            finally { Stop-LiveAll }
            if ($script:LivePass + $script:LiveFail + $script:LiveHand -eq $before) { $script:LiveFail++; Write-Host "FAIL $id : the scenario checked nothing" }
        }
    } finally { Stop-LiveAll }
    Write-Host "pass $script:LivePass fail $script:LiveFail hand $script:LiveHand"
    [Math]::Min($script:LiveFail, 255)
}
