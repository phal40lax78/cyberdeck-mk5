<#
The window and the doors of the native console, on a real chatq-overlay.exe
--console, with no real input: checks of docs/testing-by-hand.md "Console"
(there S26 items 1 and 13 and S33 items 28 to 34, and K1/P8, P9, K7/K10,
K13/K14, K54, K55, K25/K26 and K39 of docs/console-slint-spec.md, and the
soak). The console is the column beside the panel: here it is cloaked, never in
front, with no tray, on a sandbox under data\live\console-chrome\<box>\data;
it is driven by CHATQ_CONSOLE_DRIVE and read back by `text <id>`, by Windows
(the window's rect, styles, alpha, placement, PrintWindow captures) and by its
own log. The panel scenarios (console-entry, console-switch, console-tray) run
a second real chatq-overlay.exe on the same data, the script playing the host:
it reads overlay-cmd, starts the console and tells it lines as the host would,
hands the panel the host's commands, and says ui.console and ui.consoleWin in
the snapshot.

  powershell -File tests\live\console-chrome.ps1 [-Only console-front.1,...] [-List] [-Exe <chatq-overlay.exe>]

Nothing here sends a key, a click or the foreground to a window: the drive
seams, PostMessage of keys and WM_CLOSE, and SetWindowPos on our own console
are all it uses. Exit code = the number of FAIL lines. Only the processes it
started are stopped.

Stays by hand: a person's real keys, pointer, cursor shapes, the real
foreground rules, a second monitor and a mixed-DPI move, Alt+Tab, the real
global hotkey and tray, and how anything looks.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
. (Join-Path $PSScriptRoot 'console-kit.ps1')
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')
$ErrorActionPreference = 'Stop'

# --- what Windows says of the console's window (read, plus the console's own size set, a key posted, a close)
if (-not ('ChromeWin' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class ChromeWin {
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] static extern IntPtr GetLong(IntPtr h, int i);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr h, out uint key, out byte alpha, out uint flags);
    [DllImport("user32.dll")] static extern bool GetWindowPlacement(IntPtr h, ref WINDOWPLACEMENT p);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint f);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool ShowWindowAsync(IntPtr h, int how);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct WINDOWPLACEMENT { public int length, flags, showCmd; public POINT ptMin, ptMax; public RECT rcNormal; }
    static IntPtr Aware() { try { return SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) { return IntPtr.Zero; } }
    static void Back(IntPtr was) { if (was != IntPtr.Zero) SetThreadDpiAwarenessContext(was); }
    // x, y, w, h in physical pixels, whatever this process's own DPI awareness
    public static int[] Rect(long h) {
        var was = Aware();
        try { RECT r; GetWindowRect(new IntPtr(h), out r); return new[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top }; } finally { Back(was); }
    }
    // physical, as winit sets it
    public static void Move(long h, int x, int y, int w, int ht) {
        var was = Aware();
        try { SetWindowPos(new IntPtr(h), IntPtr.Zero, x, y, w, ht, 0x0014); } finally { Back(was); }
    }
    public static long Style(long h) { return GetLong(new IntPtr(h), -16).ToInt64(); }
    public static long ExStyle(long h) { return GetLong(new IntPtr(h), -20).ToInt64(); }
    public static string Title(long h) { var s = new StringBuilder(256); GetWindowTextW(new IntPtr(h), s, 256); return s.ToString(); }
    // LWA_ALPHA's byte, or -1 for a window that is not layered by alpha
    public static int Alpha(long h) {
        uint k, f; byte a;
        if (!GetLayeredWindowAttributes(new IntPtr(h), out k, out a, out f)) return -1;
        return (f & 2) != 0 ? a : -1;
    }
    public static int ShowCmd(long h) { var p = new WINDOWPLACEMENT(); p.length = Marshal.SizeOf(p); GetWindowPlacement(new IntPtr(h), ref p); return p.showCmd; }
    public static int Dpi(long h) { return (int)GetDpiForWindow(new IntPtr(h)); }
    // what the window procedure answers WM_GETMINMAXINFO with, physical pixels: the least width and height (ptMinTrackSize)
    // and the greatest width (ptMaxTrackSize), the bounds the resize strip's drag loop holds to
    public static int[] Track(long h) {
        IntPtr m = Marshal.AllocHGlobal(40);
        try {
            for (int i = 0; i < 40; i += 4) Marshal.WriteInt32(m, i, 0);
            SendMessageW(new IntPtr(h), 0x24, IntPtr.Zero, m);
            return new[] { Marshal.ReadInt32(m, 24), Marshal.ReadInt32(m, 28), Marshal.ReadInt32(m, 32) };
        } finally { Marshal.FreeHGlobal(m); }
    }
    public static void Restore(long h) { ShowWindowAsync(new IntPtr(h), 9); }
    // a key posted to the window's queue, as a keyboard would put it there: down, then up
    public static void Key(long h, int vk) {
        PostMessageW(new IntPtr(h), 0x100, new IntPtr(vk), new IntPtr(1));
        PostMessageW(new IntPtr(h), 0x101, new IntPtr(vk), new IntPtr(unchecked((int)0xC0000001)));
    }
    // a typed letter as the keyboard puts it: key down, the character it makes, key up
    public static void Char(long h, char c) {
        int vk = System.Char.ToUpperInvariant(c);
        PostMessageW(new IntPtr(h), 0x100, new IntPtr(vk), new IntPtr(1));
        PostMessageW(new IntPtr(h), 0x102, new IntPtr((int)c), new IntPtr(1));
        PostMessageW(new IntPtr(h), 0x101, new IntPtr(vk), new IntPtr(unchecked((int)0xC0000001)));
    }
    // WM_NCHITTEST asked of the window procedure, at a screen point (physical pixels)
    // (sent from a per-monitor aware thread: from an unaware one Windows scales the point by the window's DPI)
    public static int NcHit(long h, int x, int y) {
        var was = Aware();
        try {
            IntPtr l = new IntPtr((y << 16) | (x & 0xFFFF));
            return (int)(SendMessageW(new IntPtr(h), 0x84, IntPtr.Zero, l).ToInt64() & 0xFFFF);
        } finally { Back(was); }
    }
}
'@
}

# --- the sandbox, the console, the readbacks of this file
function New-ChromeBox([string]$Box, [int]$Chats = 2, [hashtable]$More = @{}) {
    $null = New-ConsoleSandbox $Box
    $script:ConsoleKeepSnap = $true
    $script:CS.Config = @{ characterSize = 100 }
    $made = @()
    for ($i = 1; $i -le $Chats; $i++) { $made += New-ConsoleChat -Title "chat $i" -More $More }
    Write-ConsoleSnap
    , $made
}
# a console opened and waited for until it says shown and has painted
function Open-Chrome([string]$Open = 'show', [hashtable]$Extra = @{}, [switch]$KeepDraft) {
    $p = Start-ConsoleProc -Open $Open -Extra $Extra -KeepDraft:$KeepDraft
    $up = Wait-ConsoleUi $p
    $null = Wait-ConsoleFor { [int](Get-ConsoleText 'paints') -ge 1 } 8000
    if (-not $up) { throw "the console did not say shown: $(Get-ConsoleLog)" }
    $p
}
function Get-ChromeHwnd($P) { ([ConsoleWin]::Of($P.Id)).ToInt64() }
function Wait-ChromeGone($P, [string]$Why, [int]$Ms = 10000) { $P.WaitForExit($Ms) -and (Test-ConsoleStopped $P $Why) }
function Format-Rect($R) { ($R | ForEach-Object { $_ }) -join ',' }
# the stop line of the console's log, last
function Get-ChromeLastLine { ((Get-ConsoleLog).TrimEnd() -split "`n" | Select-Object -Last 1) }
# a setting of console-state.json, as the console keeps it when it ends
function Get-ChromeState { try { [IO.File]::ReadAllText($script:CS.State) | ConvertFrom-Json } catch { $null } }
# where the panel says the column is: overlay-ui.json's `queueAt` [edge, y, h, left], screen pixels (app/dock.rs writes it);
# left 1: the column ends at `edge`, else it starts there
function Write-ChromeQueueAt([int[]]$At) {
    Write-ConsoleUtf8 (Join-Path $script:CS.Data 'overlay-ui.json') (ConvertTo-Json ([ordered]@{ queueAt = $At; at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }) -Compress)
}
# the queueAt as it now stands; nothing where there is none
function Get-ChromeQueueAt {
    $u = $null
    try { $u = [IO.File]::ReadAllText((Join-Path $script:CS.Data 'overlay-ui.json')) | ConvertFrom-Json } catch { }
    if ($u -and $null -ne $u.queueAt) { $u.queueAt }
}
# a window's rect [x, y, w, h] stands flush at a queueAt, with its y and height
function Test-ChromeFlush([int[]]$Rect, $At) {
    if (@($At).Count -ne 4) { return $false }
    $edge = if ($At[3] -ne 0) { $Rect[0] + $Rect[2] } else { $Rect[0] }
    $edge -eq $At[0] -and $Rect[1] -eq $At[1] -and $Rect[3] -eq $At[2]
}
# the host's `back`, and the console gone by it
function Close-ChromeBack($P) { Send-ConsoleLine $P 'back'; Wait-ChromeGone $P 'back' }
# a sandbox config line and the snapshot written again
function Set-ChromeConfig([hashtable]$Config) { $script:CS.Config = $Config; Write-ConsoleSnap }
# the job files of the queue folder, parsed
function Get-ChromeJobs { @(Get-ChildItem -LiteralPath (Join-Path $script:CS.Data 'queue') -Filter '*.json' -ErrorAction SilentlyContinue | ForEach-Object { [IO.File]::ReadAllText($_.FullName) | ConvertFrom-Json }) }
# a line of a file the console appends to, read while it does
function Read-ChromeLines([string]$Path) {
    if (-not [IO.File]::Exists($Path)) { return @() }
    for ($try = 0; $try -lt 20; $try++) {
        try {
            $s = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite, Delete')
            try { return @(([IO.StreamReader]::new($s)).ReadToEnd() -split "`r?`n" | Where-Object { $_ }) } finally { $s.Dispose() }
        } catch [IO.IOException] { Start-Sleep -Milliseconds 50 }
    }
    @()
}
# tabs the keys to a stop of the ring, up to $Max presses
function Move-ChromeTo([string]$Stop, [int]$Max = 13) {
    for ($i = 0; $i -lt $Max -and (Get-ConsoleText 'focus') -ne $Stop; $i++) { Send-ConsoleDrive 'key tab' }
    (Get-ConsoleText 'focus') -eq $Stop
}
# the pointer put on a zone's middle, rested $RestMs, and the window captured; the pointer left to a quiet point after
function Get-ChromeHover($P, [string]$Zone, [string]$Shots, [long]$Base, [int]$RestMs = 1200, [double]$FracY = 0.5) {
    # bare-list is no zone of the window's: a point of the list under its few rows, at the default 400x680, with no sheet up
    # plus is the first project heading's + (zone row:in:<folder>:plus; a folder may have spaces, so it is read from the end)
    $z = if ($Zone -eq 'bare-list') { [pscustomobject]@{ X = 290.0; Y = 590.0; W = 20.0; H = 20.0 } }
    elseif ($Zone -eq 'plus') { $m = [regex]::Match((Get-ConsoleText 'zones'), '(?m)^row:in:.*:plus (\S+) (\S+) (\S+) (\S+?)\r?$'); if ($m.Success) { [pscustomobject]@{ X = [double]$m.Groups[1].Value; Y = [double]$m.Groups[2].Value; W = [double]$m.Groups[3].Value; H = [double]$m.Groups[4].Value } } }
    else { Get-ConsoleZone $Zone }
    if (-not $z -or $z.W -le 0 -or $z.H -le 0) { return $null }
    $h = Get-ChromeHwnd $P
    $b0 = Save-LiveCapture $h (Join-Path $Shots 'base.png')
    # FracY: how far down the control the pointer rests; a box taller than its tip (the prompt) is rested low, so the tip hangs below it
    Send-ConsoleDrive (Get-ConsolePointer 'move' ($z.X + $z.W / 2) ($z.Y + $z.H * $FracY))
    $b1 = Save-LiveCapture $h (Join-Path $Shots "$Zone-soon.png")
    Start-Sleep -Milliseconds $RestMs
    $b2 = Save-LiveCapture $h (Join-Path $Shots "$Zone-rest.png")
    Send-ConsoleDrive (Get-ConsolePointer 'move' 8 500)
    Start-Sleep -Milliseconds 900
    $b3 = Save-LiveCapture $h (Join-Path $Shots "$Zone-left.png")
    # Soon: what the hover changes at once (the control lit; a drive line takes 0.3 s, so the tip may be coming); Tip: what differs from the base
    # below the control (the tip hangs under the pointer, the control's own lighting is inside its rect); Left: what still differs once the
    # pointer has gone (a blinking caret is a few pixels)
    $sc = [double](Get-ConsoleText 'scale')
    $top = [int][math]::Ceiling(($z.Y + $z.H) * $sc) + 6
    $r = [pscustomobject]@{ Zone = $z; Soon = (Get-LiveDiff $b0 $b1).Count; Rest = (Get-LiveDiff $b0 $b2); Tip = (Get-LiveDiff $b0 $b2 -Rect @(0, $top, $b0.Width, ($b0.Height - $top))); Left = (Get-LiveDiff $b0 $b3).Count; Width = $b0.Width; Height = $b0.Height }
    foreach ($b in $b0, $b1, $b2, $b3) { $b.Dispose() }
    $r
}

# the window's own tips as native\overlay\src\console\tips.rs words them: tip id -> text (the id is the const's name, lower case)
function Get-ChromeTipSource {
    $s = [IO.File]::ReadAllText((Join-Path $script:ConsoleRoot 'native\overlay\src\console\tips.rs'))
    $t = @{}
    foreach ($m in [regex]::Matches($s, '(?m)^pub const (\w+): &str =\s*"((?:[^"\\]|\\.)*)";')) { $t[$m.Groups[1].Value.ToLowerInvariant()] = $m.Groups[2].Value }
    $t
}

# --- console-front: how the column opens, what gives it the keys, and what ends it
Add-ConsoleScenario 'console-front.1' 'the doors of the console: show opens with the search box focused (the prompt when the new-chat form is kept open) and never takes the foreground under the seam, quiet opens it with the keys nowhere, a show line gives them and restores a minimized one, Esc shuts a sheet or clears the search and never ends it, the back line does' {
    $id = 'console-front.1'
    $null = New-ChromeBox 'front' 2
    $fg0 = Get-LiveForeground
    # the panel's queue button (--open show): shown, the search box has the keys (the new-chat form is shut)
    $p = Open-Chrome 'show'
    $w = Get-ConsoleUi
    $win = Get-ConsoleWindow $p
    $fg1 = Get-LiveForeground
    Assert-Console $id ($w.shown -eq $true -and $win.Found -and $win.Cloaked -and (Get-ConsoleText 'focus') -eq 'search' -and (Get-ConsoleText 'prompt-focus') -eq 'false') "word shown $($w.shown), window found $($win.Found) cloaked $($win.Cloaked), focus $(Get-ConsoleText 'focus')"
    Assert-Console $id ($fg1 -eq $fg0 -and (Get-LiveWindowPid $fg1) -ne $p.Id) "the foreground was not taken: 0x$('{0:x}' -f $fg0) -> 0x$('{0:x}' -f $fg1), ours $((Get-LiveWindowPid $fg1) -eq $p.Id)"
    # Esc clears what is searched for; with nothing up and nothing searched it does nothing
    Send-ConsoleDrive 'set search chat'
    $typed = Get-ConsoleText 'search'
    Send-ConsoleDrive 'key esc'
    $cleared = Get-ConsoleText 'search'
    Send-ConsoleDrive 'key esc'
    $stayed = -not $p.WaitForExit(1500)
    Assert-Console $id ($typed -eq 'chat' -and $cleared -eq '' -and $stayed -and (Get-ConsoleUi).shown -eq $true) "Esc clears the search ([$typed] -> [$cleared]), a second Esc leaves the console up ($stayed)"
    # the host's back ends it
    Send-ConsoleLine $p 'back'
    Assert-Console $id ((Wait-ChromeGone $p 'back') -and -not (Get-ConsoleUi).shown) "the host's back ends it: $(Get-ChromeLastLine)"
    # quiet (the column coming back with the panel): shown, nothing has the keys; a quiet line does nothing, a show line gives them
    $null = New-ChromeBox 'front2' 2
    $p = Open-Chrome 'quiet'
    $win = Get-ConsoleWindow $p
    $foc = Get-ConsoleText 'focus'
    Assert-Console $id ($win.Found -and $win.Cloaked -and $foc -eq '' -and (Get-ConsoleText 'prompt-focus') -eq 'false' -and (Get-ConsoleLog) -match 'console: window up for --open quiet') "opened quiet: window found $($win.Found) cloaked $($win.Cloaked), the keys on no stop [$foc]"
    Minimize-ConsoleWindow $p
    $min = Wait-ConsoleFor { (Get-ConsoleWindow $p).Iconic } 4000
    Send-ConsoleLine $p 'quiet'
    $heard = Wait-ConsoleFor { (Get-ConsoleLog) -match 'console: line quiet' } 5000
    Start-Sleep -Milliseconds 500
    $still = (Get-ConsoleWindow $p).Iconic
    Assert-Console $id ($min -and $heard -and $still -and -not $p.HasExited) "a quiet line to a minimized console leaves it minimized: minimized $min, heard $heard, still $still"
    Send-ConsoleLine $p 'show'
    $back = Wait-ConsoleFor { $x = Get-ConsoleWindow $p; $x.Found -and -not $x.Iconic } 6000
    $x = Get-ConsoleWindow $p
    $null = Wait-ConsoleFor { (Get-ConsoleText 'focus') -eq 'search' } 4000
    Assert-Console $id ($back -and $x.Cloaked -and (Get-ConsoleText 'focus') -eq 'search') "a show line brings it back from the taskbar with the search box focused: iconic $($x.Iconic), focus $(Get-ConsoleText 'focus') (still cloaked by the seam: $($x.Cloaked))"
    Assert-Console $id ((Get-LiveForeground) -eq $fg0) 'the foreground is still the one before the run'
    $null = Close-ChromeBack $p
    # with the new-chat form left open the draft keeps it, and the next show is in its prompt
    $null = New-ChromeBox 'front4' 2
    $p = Open-Chrome 'show'
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    Send-ConsoleDrive 'set prompt kept for the next open'
    $null = Close-ChromeBack $p
    $p = Open-Chrome 'show' -KeepDraft
    Assert-Console $id ((Get-ConsoleText 'focus') -eq 'prompt' -and (Get-ConsoleText 'prompt-focus') -eq 'true' -and (Get-ConsoleText 'prompt') -eq 'kept for the next open') "the form kept open: on show the prompt has the keys, focus $(Get-ConsoleText 'focus'), prompt [$(Get-ConsoleText 'prompt')]"
    # Esc with the sheet up shuts it, the draft kept, and the console stays; the next Esc does nothing
    Send-ConsoleDrive 'key esc'
    $shut = Get-ConsoleText 'sheet'
    $compose = Get-ConsoleText 'compose'
    Assert-Console $id (-not $p.HasExited -and $shut -eq '' -and $compose -eq 'none') "Esc with the form up shuts it and the console stays: sheet [$shut], compose $compose"
    Send-ConsoleDrive 'key esc'
    Assert-Console $id (-not $p.WaitForExit(1500)) "Esc with no sheet up and no search leaves the console up: $(Get-ChromeLastLine)"
    $null = Close-ChromeBack $p
    $p = Open-Chrome 'show' -KeepDraft
    Assert-Console $id ((Get-ConsoleText 'sheet') -eq '' -and (Get-ConsoleText 'focus') -eq 'search' -and (Get-ConsoleText 'prompt') -eq 'kept for the next open') "a form Esc shut opens shut, its draft kept: sheet [$(Get-ConsoleText 'sheet')], focus $(Get-ConsoleText 'focus'), prompt [$(Get-ConsoleText 'prompt')]"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'a real foreground grant from the panel or a terminal and the real global hotkey stay by hand; here the console is cloaked and never in front'
}

# --- console-cost: time to a drawn window, private memory, nothing left after the close
Add-ConsoleScenario 'console-cost.1' 'the console opened three times: first frame and window drawn within 2.1 s, private memory small, no chatq-overlay --console left after the back line' {
    $id = 'console-cost.1'
    $null = New-ChromeBox 'cost' 2
    $rows = @()
    for ($i = 1; $i -le 3; $i++) {
        $t = [Diagnostics.Stopwatch]::StartNew()
        $p = Start-ConsoleProc -Open 'show'
        $drawn = Wait-ConsoleUi $p
        $ms = $t.ElapsedMilliseconds
        $null = Wait-ConsoleFor { [int](Get-ConsoleText 'paints') -ge 1 } 8000
        $null = Wait-ConsoleFor { (Get-ConsoleLog) -match 'first frame \d+ ms after spawn' } 5000
        $m = [regex]::Match((Get-ConsoleLog), 'first frame (\d+) ms after spawn, ([\d.]+) MB private')
        $p.Refresh()
        $priv = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
        $ws = [math]::Round($p.WorkingSet64 / 1MB, 1)
        $rows += [pscustomobject]@{ N = $i; Shown = $ms; First = [int]$m.Groups[1].Value; LogMb = [double]$m.Groups[2].Value; Private = $priv; Ws = $ws; Matched = $m.Success }
        Send-ConsoleLine $p 'back'
        $gone = $p.WaitForExit(10000)
        $left = @(Get-CimInstance Win32_Process -Filter "Name='chatq-overlay.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like "*--console*$($script:CS.Data)*" }).Count
        Assert-Console $id ($gone -and $left -eq 0 -and (Test-ConsoleStopped $p 'back')) "open $i : process gone after the back line $gone, left with our data folder $left"
        Start-Sleep -Milliseconds 300
    }
    foreach ($r in $rows) {
        Assert-Console $id ($r.Matched -and $r.First -lt 2100 -and $r.Shown -lt 6000) "open $($r.N) ($(if ($r.N -eq 1) { 'cold' } else { 'warm' })): first frame $($r.First) ms after spawn, shown word after $($r.Shown) ms (file-polled, so a ceiling), $($r.LogMb) MB private by its log, $($r.Private) MB private / $($r.Ws) MB working set by Windows"
    }
    $maxPriv = ($rows | Measure-Object -Property Private -Maximum).Maximum
    Assert-Console $id ($maxPriv -lt 16) "private memory stays small: $maxPriv MB at most (about 7 MB is the by-hand figure)"
    Write-ConsoleHand $id 'the click-to-window feel on a real desktop and the Task Manager figure on a loaded machine stay by hand'
}

# --- console-placement: the column beside the panel's queueAt, at its screen's DPI, its resize strip and its height
Add-ConsoleScenario 'console-placement.1' 'the column stands flush beside queueAt at the screen DPI (the top right of the work area with none), its resize strip on the outer edge, 340 to 640 wide, no Maximize; it takes a new y, height and side from a changed queueAt, grows for a box and shrinks after' {
    $id = 'console-placement.1'
    $null = New-ChromeBox 'place' 2
    $p = Open-Chrome
    $h = Get-ChromeHwnd $p
    $work = Get-ConsoleInts 'work'
    $scale = [double](Get-ConsoleText 'scale')
    $dpi = [ChromeWin]::Dpi($h)
    Assert-Console $id ([math]::Abs($scale - $dpi / 96.0) -lt 0.01 -and $work[2] -gt $work[0]) "the console's scale $scale is the window's DPI $dpi / 96, work area $($work -join ',')"
    # no queueAt: the top right of the work area, 400x680 units
    $rect = Get-ConsoleInts 'rect'
    $os = [ChromeWin]::Rect($h)
    $nw = $rect[2] - $rect[0]
    $nh = $rect[3] - $rect[1]
    Assert-Console $id ($os[0] -eq $rect[0] -and $os[1] -eq $rect[1] -and $os[2] -eq $nw -and $os[3] -eq $nh) "Windows' rect (physical) $($os -join ',') is the console's $($rect -join ',')"
    $wantW = [int][math]::Round(400 * $scale)
    $wantH = [math]::Min([int][math]::Round(680 * $scale), $work[3] - $work[1])
    Assert-Console $id ($rect[2] -eq $work[2] -and $rect[1] -eq $work[1] -and $nw -eq $wantW -and $nh -eq $wantH) "with no queueAt it opens at the top right of the work area: $($rect -join ',') = ${nw}x${nh} (wanted ${wantW}x$wantH)"
    # nothing of the old window: no back, slider, look, Maximize or theme chips
    $zn = @((Get-ConsoleText 'zones') -split "`n" | ForEach-Object { ($_ -split ' ')[0] })
    Assert-Console $id (@($zn | Where-Object { $_ -in 'back', 'slider', 'look', 'max', 'theme' }).Count -eq 0 -and $zn -contains 'search') "the zones are $($zn -join ',') (no back, slider, look, max or theme)"
    $track = [ChromeWin]::Track($h)
    Assert-Console $id ([math]::Abs($track[0] - [math]::Round(340 * $scale)) -le 1 -and [math]::Abs($track[2] - [math]::Round(640 * $scale)) -le 1) "the window procedure's WM_GETMINMAXINFO holds the width between $($track[0]) and $($track[2]) (340 and 640 units at $scale)"
    $null = Close-ChromeBack $p
    # left of a panel: the column ends at the edge the panel says, at its y and height
    $edge = $work[2] - 430
    $y = $work[1] + 60
    $tall = [int][math]::Min(500 * $scale, $work[3] - $work[1] - 120)
    Write-ChromeQueueAt @($edge, $y, $tall, 1)
    $p = Open-Chrome
    $h = Get-ChromeHwnd $p
    $os = [ChromeWin]::Rect($h)
    $m = [regex]::Matches((Get-ConsoleLog), 'console: placed \d+x\d+ at -?\d+,-?\d+ for \[([^\]]*)\]') | Select-Object -Last 1
    $said = if ($m) { $m.Groups[1].Value -replace ' ', '' } else { 'no placed line' }
    Assert-Console $id ((Test-ChromeFlush $os @($edge, $y, $tall, 1)) -and $os[2] -eq $wantW -and $said -eq "$edge,$y,$tall,1") "queueAt [$edge,$y,$tall,1]: the window is $($os -join ',') (flush, ending at the edge), the log placed it for [$said]"
    # the resize strip: the outer edge, away from the panel
    $hits = @()
    foreach ($pt in @(2, 200, ($os[2] - 3))) { Send-ConsoleDrive "hit $pt 100"; $hits += Get-ConsoleText 'hit' }
    Assert-Console $id (($hits -join ',') -eq '10,1,1') "left of the panel the strip is its left edge: hit codes $($hits -join ',') (10 HTLEFT, 1 client)"
    # a changed queueAt: the panel moves the window itself; the console takes the y and height, and turns its strip to the new side
    $edge2 = $work[0] + 30
    $y2 = $work[1] + 90
    $tall2 = [int][math]::Round(200 * $scale)
    Write-ChromeQueueAt @($edge2, $y2, $tall2, 0)
    $flipped = Wait-ConsoleFor { Send-ConsoleDrive "hit $($os[2] - 3) 100"; (Get-ConsoleText 'hit') -eq '11' } 6000
    Send-ConsoleDrive 'hit 2 100'
    Assert-Console $id ($flipped -and (Get-ConsoleText 'hit') -eq '1') "right of the panel the strip is its right edge: the right hit is 11 (HTRIGHT) $flipped, the left one now $(Get-ConsoleText 'hit')"
    # a box needs more than 200 units: the window grows down to it, and goes back to the panel's height when it shuts
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    $grew = Wait-ConsoleFor { ([ChromeWin]::Rect($h))[3] -gt $tall2 } 6000
    $g = [ChromeWin]::Rect($h)
    Assert-Console $id ($grew -and $g[1] -eq $y2 -and $g[3] -ge [int][math]::Floor(378 * $scale) -and $g[1] + $g[3] -le $work[3] -and $g[2] -eq $wantW) "with the new-chat box up it grows from the changed queueAt's y $y2 and height $tall2 : $($g -join ',')"
    Send-ConsoleDrive 'key esc'
    $shrunk = Wait-ConsoleFor { ([ChromeWin]::Rect($h))[3] -eq $tall2 } 6000
    $g = [ChromeWin]::Rect($h)
    Assert-Console $id ($shrunk -and $g[1] -eq $y2) "the box shut: back to y $y2, height $tall2 : $($g -join ',')"
    # at the bottom of the work area it grows upward
    $y3 = $work[3] - $tall2
    Write-ChromeQueueAt @($edge2, $y3, $tall2, 0)
    Start-Sleep -Milliseconds 900
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    $grew = Wait-ConsoleFor { ([ChromeWin]::Rect($h))[3] -gt $tall2 } 6000
    $g = [ChromeWin]::Rect($h)
    Assert-Console $id ($grew -and $g[1] -lt $y3 -and $g[1] + $g[3] -eq $work[3]) "a column at the bottom grows upward: $($g -join ',') (work bottom $($work[3]))"
    Send-ConsoleDrive 'key esc'
    $shrunk = Wait-ConsoleFor { $r = [ChromeWin]::Rect($h); $r[1] -eq $y3 -and $r[3] -eq $tall2 } 6000
    Assert-Console $id $shrunk "and back to y $y3, height $tall2 after: $([ChromeWin]::Rect($h) -join ',')"
    $null = Close-ChromeBack $p
    # a state saved maximized (by the WPF console) opens as the column it is, and is saved normal
    $st = Get-ChromeState
    $st.max = $true
    Write-ConsoleUtf8 $script:CS.State (ConvertTo-Json $st -Depth 8 -Compress)
    Write-ChromeQueueAt @($edge, $y, $tall, 1)
    $p = Open-Chrome
    $os = [ChromeWin]::Rect((Get-ChromeHwnd $p))
    Assert-Console $id ((Test-ChromeFlush $os @($edge, $y, $tall, 1)) -and $os[2] -eq $wantW) "state max true: it opens beside the panel as before, $($os -join ','), not the work area $($work -join ',')"
    $null = Close-ChromeBack $p
    Assert-Console $id ((Get-ChromeState).max -eq $false) "ended: state max $((Get-ChromeState).max)"
    Write-ConsoleHand $id 'a real second monitor and its per-monitor scale, the taskbar on another screen, the resize cursor and the OS drag loop (SetCapture) stay by hand; the maths of placement is the cargo console::frame tests and the panel''s app::dock tests'
}

# --- console-window: the window's own styles, minimize and restore with a draft, its close, the width kept in units
Add-ConsoleScenario 'console-window.1' 'the console is a topmost tool window with no taskbar button and its title, minimize and restore keep the draft, a close of the window asks the host (console-back) and waits for it, a resize is kept as the width in units and reopened at it, a kept width outside 340 to 640 is held to it' {
    $id = 'console-window.1'
    $null = New-ChromeBox 'window' 2
    $p = Open-Chrome
    $h = Get-ChromeHwnd $p
    $work = Get-ConsoleInts 'work'
    $scale = [double](Get-ConsoleText 'scale')
    $ex = [ChromeWin]::ExStyle($h)
    $title = [ChromeWin]::Title($h)
    # the panel's column: a tool window on top, as the panel's own windows, that can still be activated
    Assert-Console $id (($ex -band 0x80) -ne 0 -and ($ex -band 0x40000) -eq 0 -and ($ex -band 0x08000000) -eq 0 -and ($ex -band 0x8) -ne 0 -and $title -ceq 'Queue view' -and (Get-ConsoleText 'title') -ceq 'Queue view') "ex-style 0x$('{0:x}' -f $ex) (WS_EX_TOOLWINDOW 0x80 and TOPMOST 0x8; no APPWINDOW 0x40000, no NOACTIVATE 0x08000000), title '$title', text title '$(Get-ConsoleText 'title')'"
    # a draft survives a minimize and a restore
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    Send-ConsoleDrive "set folder $($script:CS.Data)"
    Send-ConsoleDrive 'set prompt half of a prompt, minimized and back'
    Minimize-ConsoleWindow $p
    $min = Wait-ConsoleFor { (Get-ConsoleWindow $p).Iconic } 4000
    $cmdMin = [ChromeWin]::ShowCmd($h)
    [ChromeWin]::Restore($h)
    $res = Wait-ConsoleFor { $x = Get-ConsoleWindow $p; $x.Found -and -not $x.Iconic } 4000
    Assert-Console $id ($min -and $res -and $cmdMin -eq 2 -and (Get-ConsoleText 'prompt') -eq 'half of a prompt, minimized and back' -and (Get-ConsoleText 'folder') -eq $script:CS.Data) "minimized $min (showCmd $cmdMin), restored $res, prompt [$(Get-ConsoleText 'prompt')], folder [$(Get-ConsoleText 'folder')]"
    # a close of the window (Alt+F4) is the host's to carry out: it is asked, and the window stays until told back
    Close-ConsoleWindow $p
    $asked = Wait-ConsoleFor { (Get-ConsoleVerbs 'console-back') -ge 1 } 6000
    Start-Sleep -Milliseconds 700
    Assert-Console $id ($asked -and -not $p.HasExited -and (Get-ConsoleWindow $p).Found) "the window's close: console-back x$(Get-ConsoleVerbs 'console-back') to the host, the console still up ($(-not $p.HasExited))"
    $gone = Close-ChromeBack $p
    $p = Open-Chrome 'show' -KeepDraft
    $comp = Get-ConsoleText 'compose'
    Assert-Console $id ($gone -and (Get-ConsoleText 'prompt') -eq 'half of a prompt, minimized and back' -and (Get-ConsoleText 'folder') -eq $script:CS.Data -and $comp -like "new`tclaude*" -and (Get-ConsoleText 'sheet') -eq 'form') "after the host's back (ended $gone) the next open has the draft in the new-chat form: prompt [$(Get-ConsoleText 'prompt')], folder [$(Get-ConsoleText 'folder')], compose $($comp -replace "`t", ' / ')"
    $null = Close-ChromeBack $p
    # a resize is kept as the width in units, so the next open at any scale has the same one
    $edge = $work[2] - 430
    $y = $work[1] + 60
    Write-ChromeQueueAt @($edge, $y, [int][math]::Min(500 * $scale, $work[3] - $work[1] - 120), 1)
    $p = Open-Chrome 'show' -KeepDraft
    $h = Get-ChromeHwnd $p
    $os = [ChromeWin]::Rect($h)
    $wantW = [int][math]::Round(560 * $scale)
    [ChromeWin]::Move($h, $os[0] + $os[2] - $wantW, $os[1], $wantW, $os[3])
    Start-Sleep -Milliseconds 700
    $grown = [ChromeWin]::Rect($h)
    $null = Close-ChromeBack $p
    $st = Get-ChromeState
    Assert-Console $id ($grown[2] -eq $wantW -and $st.dockW -eq 560) "resized to $($grown[2]) px wide; the state keeps it in units: dockW $($st.dockW)"
    $p = Open-Chrome 'show' -KeepDraft
    $again = [ChromeWin]::Rect((Get-ChromeHwnd $p))
    Assert-Console $id ($again[2] -eq $wantW -and $again[0] + $again[2] -eq $edge -and $again[1] -eq $y) "reopened $($again[2]) px wide, ending at the panel's edge $edge : $($again -join ',')"
    $null = Close-ChromeBack $p
    foreach ($c in @(@(100, 340), @(1200, 640))) {
        $st = Get-ChromeState
        $st.dockW = $c[0]
        Write-ConsoleUtf8 $script:CS.State (ConvertTo-Json $st -Depth 8 -Compress)
        $p = Open-Chrome 'show' -KeepDraft
        $r = [ChromeWin]::Rect((Get-ChromeHwnd $p))
        Assert-Console $id ($r[2] -eq [int][math]::Round($c[1] * $scale) -and $r[0] + $r[2] -eq $edge) "a kept width of $($c[0]) units opens at $($c[1]): $($r[2]) px at $scale, still ending at the edge"
        $null = Close-ChromeBack $p
    }
    Write-ConsoleHand $id 'that no taskbar button or Alt+Tab entry shows, the real drag of the resize strip and Alt+F4, and the column on a 100 percent and a 150 percent monitor stay by hand'
}

# --- console-os-behaviour: what the by-hand list of the end-to-end section called not covered, as far as a posted message reaches it
Add-ConsoleScenario 'console-os-behaviour.1' 'keys posted to the window reach it, WM_NCHITTEST asked of the window procedure, the window placement, the DPI of the window' {
    $id = 'console-os-behaviour.1'
    $null = New-ChromeBox 'os' 2
    $p = Open-Chrome
    $h = Get-ChromeHwnd $p
    # a character posted to the queue reaches the search box (it has the keys after a show)
    [ChromeWin]::Char($h, [char]'h')
    [ChromeWin]::Char($h, [char]'i')
    $typed = Wait-ConsoleFor { (Get-ConsoleText 'search') -eq 'hi' } 4000
    $typedNow = Get-ConsoleText 'search'
    if ($typed) { Assert-Console $id $true "two WM_CHARs posted to the window are in the search box: [$typedNow]" }
    else {
        Write-ConsoleHand $id "a posted WM_CHAR does not reach the search box (it read [$typedNow]): Windows keeps real keys to the thread's input state, so a real key into the text box stays by hand"
        Send-ConsoleDrive 'set search hi'
    }
    # a posted Escape (WM_KEYDOWN, WM_KEYUP) clears the search
    [ChromeWin]::Key($h, 0x1B)
    $cleared = Wait-ConsoleFor { (Get-ConsoleText 'search') -eq '' } 4000
    if ($cleared) { Assert-Console $id (-not $p.HasExited) 'a posted VK_ESCAPE clears the search as Esc does, the console stays' }
    else { Write-ConsoleHand $id 'a posted WM_KEYDOWN VK_ESCAPE does not reach the console (winit reads keys by the thread input state); Esc is driven by the drive line instead'; Send-ConsoleDrive 'key esc' }
    [ChromeWin]::Key($h, 0x1B)
    Assert-Console $id (-not $p.WaitForExit(1500)) 'a second Escape, with nothing up or searched, leaves the console up'
    $null = Close-ChromeBack $p
    # WM_NCHITTEST asked of the window procedure itself, in screen pixels
    $null = New-ChromeBox 'os2' 2
    $p = Open-Chrome
    $h = Get-ChromeHwnd $p
    $os = [ChromeWin]::Rect($h)
    $outer = [ChromeWin]::NcHit($h, $os[0] + 2, $os[1] + 300)
    $inner = [ChromeWin]::NcHit($h, $os[0] + $os[2] - 3, $os[1] + 300)
    $mid = [ChromeWin]::NcHit($h, $os[0] + 200, $os[1] + 300)
    Assert-Console $id ($outer -eq 10 -and $inner -eq 1 -and $mid -eq 1) "WM_NCHITTEST by the window procedure, at the right of the screen: left edge $outer (HTLEFT 10), right edge $inner, inside $mid (HTCLIENT 1)"
    # placement and DPI as Windows has them
    $cmd0 = [ChromeWin]::ShowCmd($h)
    Minimize-ConsoleWindow $p
    $null = Wait-ConsoleFor { (Get-ConsoleWindow $p).Iconic } 4000
    $cmd1 = [ChromeWin]::ShowCmd($h)
    [ChromeWin]::Restore($h)
    $null = Wait-ConsoleFor { -not (Get-ConsoleWindow $p).Iconic } 4000
    $cmd2 = [ChromeWin]::ShowCmd($h)
    $dpi = [ChromeWin]::Dpi($h)
    Assert-Console $id ($cmd0 -eq 1 -and $cmd1 -eq 2 -and $cmd2 -eq 1 -and $dpi -ge 96 -and [math]::Abs([double](Get-ConsoleText 'scale') - $dpi / 96.0) -lt 0.01) "GetWindowPlacement showCmd normal $cmd0, minimized $cmd1, restored $cmd2; window DPI $dpi is the console's scale $(Get-ConsoleText 'scale')"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'a real key reaching a text box through the OS input queue, the real foreground taken on show, the drop target, the cursor shape of the resize strip and a move between screens of different scale stay by hand'
}

# --- console-opacity: the console takes the panel's opacity, having no slider of its own
Add-ConsoleScenario 'console-opacity.1' 'the window''s alpha follows the opacity of the snapshot''s config as it changes, held between 0.3 and 1.0 (0.94 with none), and the console sends no config opacity' {
    $id = 'console-opacity.1'
    $null = New-ChromeBox 'opacity' 2
    Set-ChromeConfig @{ characterSize = 100; opacity = 0.8; theme = 'light' }
    $p = Open-Chrome
    $h = Get-ChromeHwnd $p
    $null = Wait-ConsoleFor { (Get-ConsoleText 'opacity') -eq '0.80' } 6000
    Assert-Console $id ((Get-ConsoleText 'opacity') -eq '0.80' -and [ChromeWin]::Alpha($h) -eq 204 -and (Get-ConsoleText 'alpha') -eq '204') "the config's 0.8 is the window's alpha 204: opacity $(Get-ConsoleText 'opacity'), Windows alpha $([ChromeWin]::Alpha($h))"
    foreach ($c in @(@(0.5, '0.50', 128), @(0.1, '0.30', 77), @(2.0, '1.00', 255), @(0, '0.94', 240))) {
        Set-ChromeConfig @{ characterSize = 100; opacity = $c[0]; theme = 'light' }
        $null = Wait-ConsoleFor { (Get-ConsoleText 'opacity') -eq $c[1] } 6000
        $a = [ChromeWin]::Alpha($h)
        Assert-Console $id ((Get-ConsoleText 'opacity') -eq $c[1] -and ($a -eq $c[2] -or ($c[2] -eq 255 -and $a -eq -1))) "config opacity $($c[0]): opacity $(Get-ConsoleText 'opacity') (wanted $($c[1])), Windows alpha $a (wanted $($c[2]))"
    }
    $zn = @((Get-ConsoleText 'zones') -split "`n" | ForEach-Object { ($_ -split ' ')[0] })
    Assert-Console $id ($zn -notcontains 'slider' -and ([regex]::Matches((Get-ConsoleCmd), 'config opacity')).Count -eq 0) "no slider among the zones, and no config opacity sent"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'the panel settings slider S58.5 itself stays by hand'
}

# --- console-theme: opacity 0.3 and the panel's theme setting (no chips), system following Windows; a theme switch in the middle of a draft
Add-ConsoleScenario 'console-theme.1' 'opacity 0.3 is alpha 77 on the window, the panel''s theme setting (light, dark) changes the window and the console sends no config theme, system follows the Windows dark word within seconds, the pixels of the window follow' {
    $id = 'console-theme.1'
    $null = New-ChromeBox 'theme' 2
    Set-ChromeConfig @{ characterSize = 100; opacity = 0.3; theme = 'dark' }
    $p = Open-Chrome
    $h = Get-ChromeHwnd $p
    $shots = Join-Path $script:CS.Base 'shots'
    $null = Wait-ConsoleFor { (Get-ConsoleText 'palette') -eq 'dark' -and (Get-ConsoleText 'alpha') -eq '77' } 6000
    Assert-Console $id ((Get-ConsoleText 'opacity') -eq '0.30' -and [ChromeWin]::Alpha($h) -eq 77 -and (Get-ConsoleText 'palette') -eq 'dark') "opacity 0.3 is Windows alpha $([ChromeWin]::Alpha($h)) (77), palette $(Get-ConsoleText 'palette')"
    $bd = Save-LiveCapture $h (Join-Path $shots 'dark.png')
    $sd = Get-LivePixelStats $bd
    $bd.Dispose()
    Set-ChromeConfig @{ characterSize = 100; opacity = 0.3; theme = 'light' }
    $null = Wait-ConsoleFor { (Get-ConsoleText 'palette') -eq 'light' } 8000
    $bl = Save-LiveCapture $h (Join-Path $shots 'light.png')
    $sl = Get-LivePixelStats $bl
    $bl.Dispose()
    $md = ($sd.MeanR + $sd.MeanG + $sd.MeanB) / 3
    $ml = ($sl.MeanR + $sl.MeanG + $sl.MeanB) / 3
    Assert-Console $id ((Get-ConsoleText 'theme') -eq 'light' -and (Get-ConsoleText 'palette') -eq 'light' -and ([regex]::Matches((Get-ConsoleCmd), 'config theme')).Count -eq 0 -and $ml - $md -gt 60) "the panel's light: theme $(Get-ConsoleText 'theme'), palette $(Get-ConsoleText 'palette'), no config theme sent; the window's mean brightness $([int]$md) -> $([int]$ml)"
    Set-ChromeConfig @{ characterSize = 100; opacity = 0.3; theme = 'dark' }
    $null = Wait-ConsoleFor { (Get-ConsoleText 'palette') -eq 'dark' } 8000
    Assert-Console $id ((Get-ConsoleText 'theme') -eq 'dark' -and ([regex]::Matches((Get-ConsoleCmd), 'config theme')).Count -eq 0) "the panel's dark: $(Get-ConsoleText 'theme') / $(Get-ConsoleText 'palette'), no config theme sent"
    # system: the Windows word is the seam's; the console reads it at once when the setting changes, then again every few seconds
    Send-ConsoleDrive 'dark no'
    Set-ChromeConfig @{ characterSize = 100; opacity = 0.3; theme = 'system' }
    $lightNow = Wait-ConsoleFor { (Get-ConsoleText 'palette') -eq 'light' } 8000
    Send-ConsoleDrive 'dark yes'
    $t = [Diagnostics.Stopwatch]::StartNew()
    $followed = Wait-ConsoleFor { (Get-ConsoleText 'palette') -eq 'dark' } 9000
    Assert-Console $id ($lightNow -and $followed -and (Get-ConsoleText 'theme') -eq 'system' -and ([regex]::Matches((Get-ConsoleCmd), 'config theme')).Count -eq 0) "system: light on a light Windows ($lightNow), dark $([int]$t.Elapsed.TotalSeconds) s after the word turned dark ($followed)"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'the real Windows AppsUseLightTheme switch (the user''s registry, not touched here: the dark seam stands in for it), and whether text reads well through 0.3 opacity, stay by hand; the look of each theme is the cargo golden_console_* tests'
}

Add-ConsoleScenario 'console-theme.2' 'a draft in the making (a new chat''s folder and prompt, a dropped file) is kept whole when the config theme changes under it and when the Windows word flips' {
    $id = 'console-theme.2'
    $null = New-ChromeBox 'theme2' 2
    Set-ChromeConfig @{ characterSize = 100; theme = 'dark' }
    $attach = Join-Path $script:CS.Base 'attach.txt'
    Write-ConsoleUtf8 $attach "a file for the draft`n"
    $p = Open-Chrome
    $h = Get-ChromeHwnd $p
    $null = Wait-ConsoleFor { (Get-ConsoleText 'palette') -eq 'dark' } 6000
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    Send-ConsoleDrive "set folder $($script:CS.Data)"
    Send-ConsoleDrive 'set prompt half a prompt, the theme changes under it'
    Send-ConsoleDrive "drop $attach"
    $staged0 = Get-ConsoleText 'staged'
    $draft0 = Get-ConsoleText 'draft'
    Assert-Console $id ((Get-ConsoleText 'compose') -like "new`t*" -and $staged0 -like '*attach.txt*') "the draft is made: compose [$((Get-ConsoleText 'compose') -replace "`t", ' / ')], staged [$($staged0 -replace "`n", ' | ')]"
    # chatoverlay -Theme light, as the host puts it in the config
    Set-ChromeConfig @{ characterSize = 100; theme = 'light' }
    $light = Wait-ConsoleFor { (Get-ConsoleText 'palette') -eq 'light' } 8000
    Assert-Console $id ($light -and (Get-ConsoleText 'prompt') -eq 'half a prompt, the theme changes under it' -and (Get-ConsoleText 'folder') -eq $script:CS.Data -and (Get-ConsoleText 'staged') -eq $staged0 -and (Get-ConsoleText 'draft') -eq $draft0) "light from the config: palette $(Get-ConsoleText 'palette'), prompt [$(Get-ConsoleText 'prompt')], folder [$(Get-ConsoleText 'folder')], staged kept $((Get-ConsoleText 'staged') -eq $staged0), draft kept $((Get-ConsoleText 'draft') -eq $draft0)"
    # and system, flipped by the Windows word
    Set-ChromeConfig @{ characterSize = 100; theme = 'system' }
    Send-ConsoleDrive 'dark no'
    $null = Wait-ConsoleFor { (Get-ConsoleText 'palette') -eq 'light' } 8000
    Send-ConsoleDrive 'dark yes'
    $dark = Wait-ConsoleFor { (Get-ConsoleText 'palette') -eq 'dark' } 9000
    Assert-Console $id ($dark -and (Get-ConsoleText 'prompt') -eq 'half a prompt, the theme changes under it' -and (Get-ConsoleText 'folder') -eq $script:CS.Data -and (Get-ConsoleText 'staged') -eq $staged0) "the Windows word dark: palette $(Get-ConsoleText 'palette'), prompt kept $((Get-ConsoleText 'prompt').Length) chars, staged kept $((Get-ConsoleText 'staged') -eq $staged0)"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'the host verb chatoverlay -Theme light (a PowerShell command) is stood in for by the config word it writes; how the redrawn console looks is the cargo golden_console_layout_* and golden_console_compose_* tests'
}

# --- console-keys: the Tab ring, Enter and Space on a stop, the lists' cursors, Esc from every stop; the ring with a chat and with a new chat, When and Send
Add-ConsoleScenario 'console-keys.1' 'Tab and Shift+Tab go round the ring, Up Down Enter and Space in the chats and the queue (a pick asks for the card and the console stays), Delete on a cut-off row asks sure?, a search swaps the queue for the chats in the ring, Esc from every stop shuts the sheet, else clears the search, else does nothing' {
    $id = 'console-keys.1'
    $null = New-ChromeBox 'keys' 0
    # with no search the cut-off chats are the queue's first rows; the chat list is there only for a search
    $reset = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + 1800000
    foreach ($i in 1..6) { $null = New-ConsoleChat -Title "cut $i" -Kind cutoff -Status cutoff -More @{ stop = 'limit'; resetsAt = $reset } }
    Write-ConsoleSnap
    foreach ($i in 1..4) { New-ConsoleJob @{ id = "jq-k$i"; seq = 40 + $i; state = 'queued'; title = "key job $i"; provider = 'claude'; kind = 'followup'; cwd = $script:CS.Data } }
    Set-ChromeConfig @{ characterSize = 100; theme = 'dark' }
    $write = Join-Path $script:CS.Data 'console-write.json'
    $getAsked = { if ([IO.File]::Exists($write)) { ([IO.File]::ReadAllText($write) | ConvertFrom-Json).sessionId } else { '' } }
    $found = { @(Get-ConsoleRows 'list' | Where-Object { $_[0] -eq 'chat' -or $_[0] -eq 'recent' }) }
    $ready = { (Get-ConsoleText 'rows') -eq '6' -and @(Get-ConsoleRows 'jobs' | Where-Object { $_[1] -eq 'cut' }).Count -eq 6 -and @(Get-ConsoleRows 'jobs' | Where-Object { $_[1] -like '#*' }).Count -eq 4 }
    $p = Open-Chrome
    $null = Wait-ConsoleFor $ready 12000
    # one project, one heading over its ten rows
    $heads = @((Get-ConsoleText 'groups') -split "`n" | Where-Object { $_ })
    $hf = @(([string]$heads[0]) -split "`t")
    Assert-Console $id ($heads.Count -eq 1 -and $hf[1] -eq $script:CS.Data -and $hf[2] -eq '10') "the 6 cut off and 4 jobs of one folder are under one project heading: [$($heads -join ' | ' -replace "`t", ' / ')]"
    $seen = @()
    foreach ($i in 1..10) { Send-ConsoleDrive 'key tab'; $seen += (Get-ConsoleText 'focus') }
    $ring = @($seen[0..1] | Sort-Object -Unique)
    Assert-Console $id (($ring -join ',') -eq 'queue,search' -and $seen[2] -eq $seen[0] -and $seen[9] -eq $seen[1]) "the form shut, no search: Tab goes round 2 stops (search, queue) and starts again: $($seen -join ',')"
    $back = @()
    foreach ($i in 1..6) { Send-ConsoleDrive 'key shift+tab'; $back += (Get-ConsoleText 'focus') }
    # 10 Tabs ended on the second stop seen, so each Shift+Tab is the one before it
    $want = @(1..6 | ForEach-Object { $seen[(9 - $_) % 2] })
    Assert-Console $id (($back -join ',') -eq ($want -join ',')) "Shift+Tab goes round the same stops the other way: $($back -join ',') (wanted $($want -join ','))"
    # a typed search takes the queue's place with the chats; emptied, the queue is back. Typed from the box, as a person
    # would: keys left on the queue as it goes are on no stop
    Send-ConsoleDrive 'focus search'
    Send-ConsoleDrive 'set search cut'
    $null = Wait-ConsoleFor { @(& $found).Count -ge 6 } 8000
    $seen = @()
    foreach ($i in 1..6) { Send-ConsoleDrive 'key tab'; $seen += (Get-ConsoleText 'focus') }
    $typedRing = (@($seen | Sort-Object -Unique) -join ',')
    Send-ConsoleDrive 'focus search'
    Send-ConsoleDrive 'set search '
    $seen = @()
    foreach ($i in 1..6) { Send-ConsoleDrive 'key tab'; $seen += (Get-ConsoleText 'focus') }
    Assert-Console $id ($typedRing -eq 'chats,search' -and (@($seen | Sort-Object -Unique) -join ',') -eq 'queue,search') "a search typed: the ring is $typedRing; emptied: $(@($seen | Sort-Object -Unique) -join ',')"
    # the chats list: Down comes to the first chat found, the cursor alone moves
    Send-ConsoleDrive 'set search cut'
    $null = Wait-ConsoleFor { @(& $found).Count -ge 6 } 8000
    $ckeys = @(& $found | ForEach-Object { $_[1] })
    $onChats = Move-ChromeTo 'chats'
    $c0 = Get-ConsoleText 'cursor'
    Send-ConsoleDrive 'key down'
    $c1 = Get-ConsoleText 'cursor'
    Send-ConsoleDrive 'key down'
    $c2 = Get-ConsoleText 'cursor'
    Send-ConsoleDrive 'key up'
    $c3 = Get-ConsoleText 'cursor'
    Assert-Console $id ($onChats -and $ckeys.Count -ge 6 -and $c0 -eq '' -and $c1 -eq $ckeys[0] -and $c2 -eq $ckeys[1] -and $c3 -eq $ckeys[0] -and (Get-ConsoleText 'picked') -eq '' -and -not [IO.File]::Exists($write)) "Down and Up in the chats move a cursor one line, nothing picked: [$c0] [$c1] [$c2] [$c3] of $($ckeys.Count)"
    # Enter picks: the chat's card is asked for and the console stays up beside the panel
    Send-ConsoleDrive 'key down'
    Send-ConsoleDrive 'key enter'
    $want = ($ckeys[1] -split ':', 2)[1]
    $null = Wait-ConsoleFor { (& $getAsked) -eq $want } 8000
    $stayed = -not $p.WaitForExit(1500)
    $asked = & $getAsked
    Assert-Console $id ($stayed -and $asked -eq $want -and (Get-ConsoleVerbs 'write') -eq 1) "Enter on the line under the cursor ($($ckeys[1])) asks for its card and the console stays: asked [$asked], write verbs $(Get-ConsoleVerbs 'write'), up $stayed"
    $null = Close-ChromeBack $p
    # Space does the same
    Remove-Item -LiteralPath $write -Force -ErrorAction SilentlyContinue
    $p = Open-Chrome
    $null = Wait-ConsoleFor $ready 12000
    Send-ConsoleDrive 'set search cut'
    $null = Wait-ConsoleFor { @(& $found).Count -ge 6 } 8000
    $null = Move-ChromeTo 'chats'
    Send-ConsoleDrive 'key down'
    Send-ConsoleDrive 'key space'
    $want = ($ckeys[0] -split ':', 2)[1]
    $null = Wait-ConsoleFor { (& $getAsked) -eq $want } 8000
    $stayed = -not $p.WaitForExit(1500)
    $asked = & $getAsked
    Assert-Console $id ($stayed -and $asked -eq $want -and (Get-ConsoleVerbs 'write') -eq 2) "Space picks as Enter does: asked [$asked] wanted $want, write verbs $(Get-ConsoleVerbs 'write'), up $stayed"
    $null = Close-ChromeBack $p
    # a cut-off row of the queue: Enter, Space and a click on it each pick its chat
    $n = 2
    foreach ($how in 'key enter', 'key space', 'click') {
        Remove-Item -LiteralPath $write -Force -ErrorAction SilentlyContinue
        $p = Open-Chrome
        $null = Wait-ConsoleFor $ready 12000
        $first = @(Get-ConsoleRows 'jobs' | ForEach-Object { $_[0] })[0]
        $cur = ''
        if ($how -eq 'click') { Send-ConsoleDrive "click job:$first" }
        else {
            $null = Move-ChromeTo 'queue'
            Send-ConsoleDrive 'key down'
            $cur = Get-ConsoleText 'queue-cursor'
            Send-ConsoleDrive $how
        }
        $n++
        $null = Wait-ConsoleFor { (& $getAsked) -eq ($first -split ':', 2)[1] } 8000
        $stayed = -not $p.WaitForExit(1500)
        $asked = & $getAsked
        Assert-Console $id ($stayed -and $first -like 'cutoff:*' -and ($how -eq 'click' -or $cur -eq $first) -and $asked -eq ($first -split ':', 2)[1] -and (Get-ConsoleVerbs 'write') -eq $n) "$how on a cut-off row of the queue ($first, cursor [$cur]) asks for that chat's card and the console stays: asked [$asked], write verbs $(Get-ConsoleVerbs 'write'), up $stayed"
        $null = Close-ChromeBack $p
    }
    # the queue: its own cursor goes over the cut-off rows and the jobs, Delete asks on a cut-off one, Enter picks a job
    $p = Open-Chrome
    $null = Wait-ConsoleFor $ready 12000
    $rowIds = @(Get-ConsoleRows 'jobs' | ForEach-Object { $_[0] })
    $jobAt = @($rowIds | Where-Object { $_ -notlike 'cutoff:*' })
    $onQueue = Move-ChromeTo 'queue'
    $q0 = Get-ConsoleText 'queue-cursor'
    Send-ConsoleDrive 'key down'
    $q1 = Get-ConsoleText 'queue-cursor'
    Send-ConsoleDrive 'key down'
    $q2 = Get-ConsoleText 'queue-cursor'
    Send-ConsoleDrive 'key up'
    $q3 = Get-ConsoleText 'queue-cursor'
    Assert-Console $id ($onQueue -and $rowIds.Count -eq 10 -and $rowIds[5] -like 'cutoff:*' -and $rowIds[6] -eq $jobAt[0] -and $q0 -eq '' -and $q1 -eq $rowIds[0] -and $q2 -eq $rowIds[1] -and $q3 -eq $rowIds[0] -and (Get-ConsoleText 'job') -eq '') "Down and Up in the queue: [$q0] [$q1] [$q2] [$q3] of $($rowIds.Count) rows (6 cut off first), none picked"
    Send-ConsoleDrive 'key delete'
    $arm = Get-ConsoleText 'delete-arm'
    $label = [string](@(Get-ConsoleRows 'jobs' | Where-Object { $_[0] -eq $rowIds[0] })[0])[7]
    Assert-Console $id ($arm -eq $rowIds[0] -and $label -eq 'sure?') "Delete on a cut-off row is its Delete: armed [$arm], the row says [$label]"
    foreach ($i in 1..6) { Send-ConsoleDrive 'key down' }
    $on = Get-ConsoleText 'queue-cursor'
    Send-ConsoleDrive 'key enter'
    $up = Wait-ConsoleFor { (Get-ConsoleText 'sheet') -eq 'details' } 6000
    Assert-Console $id ($on -eq $jobAt[0] -and (Get-ConsoleText 'job') -eq $jobAt[0] -and $up) "Enter in the queue picks the job and its sheet is up: cursor $on, job $(Get-ConsoleText 'job'), sheet [$(Get-ConsoleText 'sheet')]"
    # with the job's box up its text is a stop too
    $seen = @()
    foreach ($i in 1..8) { Send-ConsoleDrive 'key tab'; $seen += (Get-ConsoleText 'focus') }
    $boxRing = (@($seen | Sort-Object -Unique) -join ',')
    Assert-Console $id ($boxRing -eq 'edit,queue,search' -and $seen[3] -eq $seen[0]) "a job picked: the ring is its text, search and the queue: $($seen -join ',')"
    $null = Close-ChromeBack $p
    # Esc from every stop of the ring: it shuts the sheet where one is up, else clears the search, else does nothing
    $cases = @(
        @('search', ''), @('queue', ''), @('chats', ''),
        @('prompt', 'form'), @('folder', 'form'), @('when', 'form'), @('send', 'form'),
        @('queue', 'details'), @('search', 'details'), @('edit', 'details')
    )
    $failed = @()
    foreach ($c in $cases) {
        $stop = $c[0]
        $sheet = $c[1]
        $p = Open-Chrome
        $null = Wait-ConsoleFor $ready 12000
        if ($sheet -eq 'form') { Send-ConsoleDrive "click newin:$($script:CS.Data)" }
        if ($sheet -eq 'details') { Send-ConsoleDrive 'click job:jq-k1' }
        $searched = -not $sheet -and $stop -in 'search', 'chats'
        if ($searched) { Send-ConsoleDrive 'set search cut'; $null = Wait-ConsoleFor { @(& $found).Count -ge 1 } 8000 }
        $ok = Wait-ConsoleFor { (Get-ConsoleText 'sheet') -eq $sheet } 6000
        $ok = (Move-ChromeTo $stop) -and $ok
        if ($sheet) {
            Send-ConsoleDrive 'key esc'
            $ok = $ok -and -not $p.HasExited -and (Get-ConsoleText 'sheet') -eq '' -and (Get-ConsoleText 'job') -eq ''
        }
        if ($searched) {
            Send-ConsoleDrive 'key esc'
            $ok = $ok -and -not $p.HasExited -and (Get-ConsoleText 'search') -eq ''
        }
        Send-ConsoleDrive 'key esc'
        $ok = $ok -and -not $p.WaitForExit(700) -and (Get-ConsoleText 'sheet') -eq '' -and (Get-ConsoleText 'search') -eq ''
        if (-not $ok) { $failed += "$stop$(if ($sheet) { " ($sheet)" })" }
        if (-not (Close-ChromeBack $p)) { Stop-ConsoleProc $p }
    }
    Assert-Console $id ($failed.Count -eq 0) "Esc from each of the $($cases.Count) places (a sheet up: it shuts; a search: it clears; then nothing, the console up): those that did not: $(if ($failed.Count) { $failed -join ',' } else { 'none' })"
    # a sheet and a search at once: the sheet first
    $p = Open-Chrome
    $null = Wait-ConsoleFor $ready 12000
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    Send-ConsoleDrive 'set search cut'
    Send-ConsoleDrive 'focus search'
    Send-ConsoleDrive 'key esc'
    $first = "$(Get-ConsoleText 'sheet')/$(Get-ConsoleText 'search')"
    Send-ConsoleDrive 'key esc'
    $second = "$(Get-ConsoleText 'sheet')/$(Get-ConsoleText 'search')"
    Assert-Console $id ($first -eq '/cut' -and $second -eq '/' -and -not $p.HasExited) "a form up over a search (sheet/search): the first Esc leaves [$first], the second [$second]"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'the keys of a real keyboard (real Tab through the OS and the marks drawn on each stop as the eye sees them) stay by hand; the drive dispatches the same KeyPressed events into Slint, and the focus marks are the cargo golden_console_focus_* pictures'
}

Add-ConsoleScenario 'console-keys.2' 'the ring has 2 stops with the new-chat form shut and 6 with it open, Shift+Tab walks it backward, When steps with its arrows (the press they send), Enter and Space on Send each queue a new chat, shut the form and pick the job' {
    $id = 'console-keys.2'
    $null = New-ChromeBox 'keys2' 0
    # two cut-off chats, rows of the queue
    $reset = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + 1800000
    foreach ($i in 1..2) { $null = New-ConsoleChat -Title "cut $i" -Kind cutoff -Status cutoff -More @{ stop = 'limit'; resetsAt = $reset } }
    Write-ConsoleSnap
    $p = Open-Chrome
    $null = Wait-ConsoleFor { (Get-ConsoleText 'rows') -eq '2' } 8000
    $seen = @()
    foreach ($i in 1..9) { Send-ConsoleDrive 'key tab'; $seen += (Get-ConsoleText 'focus') }
    Assert-Console $id ((@($seen[0..1] | Sort-Object -Unique) -join ',') -eq 'queue,search' -and $seen[2] -eq $seen[0]) "the form shut: 2 stops: $($seen -join ',')"
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    $ring = @('prompt', 'folder', 'when', 'send', 'search', 'queue')
    $seen = @()
    foreach ($i in 1..9) { Send-ConsoleDrive 'key tab'; $seen += (Get-ConsoleText 'focus') }
    $i0 = [array]::IndexOf($ring, $seen[0])
    $want = @(0..8 | ForEach-Object { $ring[($i0 + $_) % 6] })
    Assert-Console $id ($i0 -ge 0 -and ($seen -join ',') -eq ($want -join ',') -and @($seen[0..5] | Sort-Object -Unique).Count -eq 6) "a new chat: 6 stops in the order prompt, folder, When, Send, search, queue: $($seen -join ',')"
    $seen = @()
    foreach ($i in 1..9) { Send-ConsoleDrive 'key shift+tab'; $seen += (Get-ConsoleText 'focus') }
    $j0 = [array]::IndexOf($ring, $seen[0])
    $want = @(0..8 | ForEach-Object { $ring[(($j0 - $_) % 6 + 6) % 6] })
    Assert-Console $id ($j0 -ge 0 -and ($seen -join ',') -eq ($want -join ',')) "Shift+Tab goes the other way round: $($seen -join ',')"
    # When: its stop is in the ring, and its arrows send when-step:-1 and when-step:1 (the press the drive can name)
    $null = Move-ChromeTo 'when'
    $w0 = (Get-ConsoleText 'compose') -split "`t"
    Send-ConsoleDrive 'click when-step:1'
    $w1 = ((Get-ConsoleText 'compose') -split "`t")[2]
    Send-ConsoleDrive 'click when-step:1'
    $w2 = ((Get-ConsoleText 'compose') -split "`t")[2]
    Send-ConsoleDrive 'click when-step:1'
    $w3 = ((Get-ConsoleText 'compose') -split "`t")[2]
    Send-ConsoleDrive 'click when-step:-1'
    $w4 = ((Get-ConsoleText 'compose') -split "`t")[2]
    Assert-Console $id ($w0[2] -eq 'next' -and $w1 -eq 'turn' -and $w2 -eq 'in' -and $w3 -eq 'in' -and $w4 -eq 'turn') "When steps next -> turn -> in, holds at the end, and back: $($w0[2]) $w1 $w2 $w3 $w4"
    # Enter and Space on Send: a folder and a prompt, the job is written each time, the form shuts and the job is picked
    Send-ConsoleDrive "set folder $($script:CS.Data)"
    Send-ConsoleDrive 'set prompt first, by Enter'
    $onSend = Move-ChromeTo 'send'
    Send-ConsoleDrive 'key enter'
    $one = Wait-ConsoleFor { @(Get-ChromeJobs).Count -ge 1 } 8000
    $shut1 = Wait-ConsoleFor { (Get-ConsoleText 'compose') -eq 'none' -and (Get-ConsoleText 'sheet') -eq 'details' } 8000
    # a project's + with the job's details up: the form takes the sheet
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    $form2 = Get-ConsoleText 'sheet'
    Send-ConsoleDrive "set folder $($script:CS.Data)"
    Send-ConsoleDrive 'set prompt second, by Space'
    $onSend2 = Move-ChromeTo 'send'
    Send-ConsoleDrive 'key space'
    $two = Wait-ConsoleFor { @(Get-ChromeJobs).Count -ge 2 } 8000
    $shut2 = Wait-ConsoleFor { (Get-ConsoleText 'compose') -eq 'none' -and (Get-ConsoleText 'sheet') -eq 'details' } 8000
    $kinds = @(Get-ChromeJobs | ForEach-Object { $_.kind } | Sort-Object -Unique) -join ','
    Assert-Console $id ($onSend -and $onSend2 -and $one -and $two -and $shut1 -and $shut2 -and $form2 -eq 'form' -and @(Get-ChromeJobs).Count -eq 2 -and $kinds -eq 'new') "Enter and Space on Send each queue a new chat: $(@(Get-ChromeJobs).Count) in the queue (kind $kinds), the form shut and the job's details up after each ($shut1, $shut2), a project's + over the details opens the form ($form2), status [$(Get-ConsoleText 'status')]"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'the arrow keys on When themselves are Slint key events the drive has no name for: the when-step press they send is what is driven here'
}

# --- console-tips: the tips the window holds and the hover; console-focus-tooltip: the focus stand-in and the tooltip's hover
Add-ConsoleScenario 'console-tips.1' 'the 9 tips of the window have words, a line''s tips have the panel''s words, the compose chip tips are in both sources, and a rest of the pointer on each of 12 controls (the search box, a project''s +, the prompt, Send, Folder, Browse, Name, the When field, the job''s box, its pencil, paper plane and bin) draws a tip inside the window, in the words of tips.rs, that goes when it leaves' {
    $id = 'console-tips.1'
    $null = New-ChromeBox 'tips' 2
    New-ConsoleChat -Title 'cut off chat' -Kind cutoff -Status cutoff -More @{ stop = 'limit'; resetsAt = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + 1800000 } | Out-Null
    # an open window with nothing under it: a bare heading, whose + is there at rest, as every heading's is
    $empty = Join-Path $script:CS.Data 'empty'
    $null = New-Item -ItemType Directory -Force $empty
    $script:CS.Windows = @(@{ window = 'empty'; cwd = $empty })
    Write-ConsoleSnap
    $p = Open-Chrome
    $h = Get-ChromeHwnd $p
    $shots = Join-Path $script:CS.Base 'shots'
    $tl = @((Get-ConsoleText 'tips') -split "`n" | Where-Object { $_ } | ForEach-Object { , @($_ -split "`t") })
    $ids = ($tl | ForEach-Object { $_[0] }) -join ','
    $empty = @($tl | Where-Object { -not $_[1] } | ForEach-Object { $_[0] })
    Assert-Console $id ($ids -eq 'search,prompt,folder,send,browse,name,whenbox,edit,queuetask' -and $empty.Count -eq 0) "the window holds $($tl.Count) tips ($ids), each with words; empty: [$($empty -join ',')]"
    $compose = @('prompt', 'folder', 'send', 'browse', 'name', 'whenbox', 'edit')
    $got = @($tl | Where-Object { $compose -contains $_[0] -and $_[1] })
    Assert-Console $id ($got.Count -eq 7) "the 7 compose controls (prompt, folder, Send, Browse, Name, When, the job edit box) have a tip each: $($got.Count)"
    # the chips' tips are the pane's (compose.rs); they are not readable from a window, so the source is held to the words
    $rs = [IO.File]::ReadAllText((Join-Path $script:ConsoleRoot 'native\overlay\src\console\compose.rs'))
    $chipTips = @('At the front of the queue: it goes next - within seconds, or once the job running now ends', 'Behind what is queued - the continues, then the prompts waiting', 'Not before so long from now: 90m, 2h, 1d')
    $off = @($chipTips | Where-Object { -not $rs.Contains($_) })
    Assert-Console $id ($off.Count -eq 0) "the 3 When chip tips are in compose.rs; off: [$($off -join ' | ')]"
    # a chat line's own tips
    $rt = @{}
    foreach ($l in ((Get-ConsoleText 'row-tips') -split "`n" | Where-Object { $_ })) { $f = @($l -split "`t"); $rt[$f[0]] = $f }
    $cut = @($rt.Keys | Where-Object { $_ -like 'cutoff:*' })
    $okRow = $cut.Count -ge 1 -and $rt[$cut[0]][1] -like 'Queue "Continue from where you left off."*' -and $rt[$cut[0]][2] -like 'Open this chat as a tab in its VS Code window*' -and $rt[$cut[0]][3] -like 'Delete this chat for good*'
    Assert-Console $id $okRow "a cut-off line's Continue, Open and Delete have the panel's words ($($cut.Count) cut-off line, $($rt.Count) lines with tips)"
    # the hover: the pointer rests, a tip is drawn after a moment inside the window, it goes when the pointer leaves
    # every control with a tip of the window's own, in the state that shows it: the tip is drawn, it goes, and the words the window
    # holds for it are those of tips.rs (the source the WPF words were taken into; the zone's name is the tip's id)
    $src = Get-ChromeTipSource
    $hover = {
        param([string]$zn, [double]$fy = 0.5)
        $r = Get-ChromeHover $p $zn $shots 1 1500 $fy
        # the chat lines' ages tick by the minute, which moves a few hundred pixels of a capture taken seconds apart: one more look, no more
        if ($r -and $r.Left -ge 100) { $r = Get-ChromeHover $p $zn $shots 1 1500 $fy }
        if (-not $r) { Assert-Console $id $false "the $zn zone has a rect to hover: [$((Get-ConsoleText 'zones') -replace "`n", ' | ')]"; return }
        $inside = $r.Tip.Count -gt 500 -and $r.Tip.Box[0] -ge 0 -and $r.Tip.Box[1] -ge 0 -and $r.Tip.Box[2] -lt $r.Width -and $r.Tip.Box[3] -lt $r.Height
        $held = (@($tl | Where-Object { $_[0] -eq $zn }) | Select-Object -First 1)[1]
        $want = $src[$zn]
        $same = $want -and $held -ceq $want
        Assert-Console $id ($inside -and $r.Left -lt 100 -and $same) "the $zn tip (tips.rs: [$want]): the window holds [$held]; the hover changed $($r.Soon) px at once, the rest drew a tip ($($r.Tip.Count) px, box $($r.Tip.Box -join ',') of $($r.Width)x$($r.Height)), after the pointer left $($r.Left) px differ"
    }
    # a tip that comes with its control, not from the window's table: held as `zone-tips` has it, against tips.rs's const
    $own = {
        param([string]$zn, [string]$const)
        # read before the hover
        $pat = if ($zn -eq 'plus') { '^row:in:.*:plus\t' } else { "^$zn\t" }
        $held = ([string](@((Get-ConsoleText 'zone-tips') -split "`n" | Where-Object { $_ -match $pat }) | Select-Object -First 1) -split "`t")[-1].TrimEnd("`r")
        $r = Get-ChromeHover $p $zn $shots 1 1500
        if ($r -and $r.Left -ge 100) { $r = Get-ChromeHover $p $zn $shots 1 1500 }
        if (-not $r) { Assert-Console $id $false "the $zn zone has a rect to hover: [$((Get-ConsoleText 'zones') -replace "`n", ' | ')]"; return }
        $inside = $r.Tip.Count -gt 500 -and $r.Tip.Box[0] -ge 0 -and $r.Tip.Box[1] -ge 0 -and $r.Tip.Box[2] -lt $r.Width -and $r.Tip.Box[3] -lt $r.Height
        $want = $src[$const]
        Assert-Console $id ($inside -and $r.Left -lt 100 -and $want -and $held -ceq $want) "the $zn tip (tips.rs: [$want]): the window holds [$held]; the rest drew a tip ($($r.Tip.Count) px, box $($r.Tip.Box -join ',') of $($r.Width)x$($r.Height)), after the pointer left $($r.Left) px differ"
    }
    # the place that lets the detector fail: the empty list under its rows has no tip, and resting on it draws none
    $none = Get-ChromeHover $p 'bare-list' $shots 1 1500
    Assert-Console $id ($none -and $none.Tip.Count -lt 100) "a place with no tip (the empty list under its rows) draws none after the same rest: $(if ($none) { "$($none.Tip.Count) px" } else { 'no zone' })"
    & $hover 'search'
    & $own 'plus' 'plus'
    # a project's +: the prompt, Send, the Folder and Name boxes and Browse show, and In asks for its field
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    $null = Wait-ConsoleFor { ((Get-ConsoleText 'compose') -split "`t")[0] -eq 'new' } 4000
    & $hover 'send'
    & $hover 'prompt' 0.9
    foreach ($zn in 'folder', 'browse', 'name') { & $hover $zn }
    Send-ConsoleDrive 'click when:in'
    $null = Wait-ConsoleFor { (Get-ConsoleZone 'whenbox').W -gt 0 } 4000
    & $hover 'whenbox'
    # a job waiting: the box of its prompt shows under the details, which take the form's place in the sheet
    Send-ConsoleDrive ('send ' + (ConvertTo-Json ([ordered]@{ cwd = $script:CS.Data; prompt = 'a waiting prompt'; when = 'turn' }) -Compress))
    $job = $null
    $null = Wait-ConsoleFor { $script:j = @(Get-ChromeJobs) | Select-Object -First 1; [bool]$script:j } 10000
    $job = $script:j
    Send-ConsoleDrive "click job:$($job.id)"
    $null = Wait-ConsoleFor { (Get-ConsoleText 'edit-shown') -eq 'true' -and (Get-ConsoleZone 'edit').W -gt 0 } 6000
    & $hover 'edit' 0.9
    & $own 'pencil' 'pencil'
    & $own 'plane' 'plane_now'
    & $own 'bin' 'remove'
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'the exact delay of a real mouse hover (about half a second), a tip on a line''s buttons and on the chips (the Mode, Model and When chips, a Codex job''s Sandbox chips, the recent folders), and how each tip is worded in place stay by hand; the words are held here by the window''s own tips table, the hover by the 12 controls above'
}

Add-ConsoleScenario 'console-focus-tooltip.1' 'a console shown has the search box focused (the stand-in for Focused(true)), and the pointer resting on it draws its tooltip in the window and takes it away on leaving' {
    $id = 'console-focus-tooltip.1'
    $null = New-ChromeBox 'focustip' 2
    $p = Open-Chrome 'show'
    $h = Get-ChromeHwnd $p
    $shots = Join-Path $script:CS.Base 'shots'
    $w = Get-ConsoleUi
    Assert-Console $id ($w.shown -eq $true -and (Get-ConsoleText 'focus') -eq 'search' -and (Get-ConsoleText 'prompt-focus') -eq 'false') "after a show the keys are in the search box: focus $(Get-ConsoleText 'focus'), prompt-focus $(Get-ConsoleText 'prompt-focus')"
    # a character posted to the window's queue lands in the focused search box
    [ChromeWin]::Char($h, [char]'o')
    [ChromeWin]::Char($h, [char]'k')
    $typed = Wait-ConsoleFor { (Get-ConsoleText 'search') -eq 'ok' } 4000
    Assert-Console $id $typed "keys posted to the window reach the search box that has the focus: [$(Get-ConsoleText 'search')]"
    $r = Get-ChromeHover $p 'search' $shots 1 1500
    Assert-Console $id ($r.Tip.Count -gt 500 -and $r.Left -lt 100 -and (Get-ConsoleText 'focus') -eq 'search') "the tooltip: the hover changed $($r.Soon) px at once, the rest drew a tip under the search box ($($r.Tip.Count) px at $($r.Tip.Box -join ',')), after the pointer left $($r.Left) px differ; the focus stays in the search box"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'a real Focused(true) from the OS after a real show (the stand-in puts the keys in the search box; the real foreground grant is not made under CHATQ_NOFRONT) stays by hand'
}

# --- console-open-delete: Open on a chat with a folder, Delete asks and a second click inside the window deletes
Add-ConsoleScenario 'console-open-delete.1' 'Open on a chat starts the VS Code tab open (the seam gets the command with the chat and its folder, the host is told), Delete asks sure?, an ask runs out in a few seconds, and a second click inside it deletes the transcript' {
    $id = 'console-open-delete.1'
    $c = New-ChromeBox 'opendel' 3
    $p = Open-Chrome
    $null = Wait-ConsoleFor { (Get-ConsoleText 'rows') -eq '3' } 8000
    $cid = $c[0].Id
    # a chat's line is listed only for a search
    Send-ConsoleDrive 'set search chat'
    $null = Wait-ConsoleFor { (Get-ConsoleText 'row-acts') -match "session:$cid" } 8000
    $acts = @{}
    foreach ($l in @((Get-ConsoleText 'row-acts') -split "`n" | Where-Object { $_ })) { $f = @($l -split "`t"); $acts[$f[0]] = $f }
    Assert-Console $id ($acts["session:$cid"][2] -eq 'Open' -and $acts["session:$cid"][3] -eq 'Delete') "the chat's line has Open and Delete: $($acts["session:$cid"] -join ' / ')"
    # Open: the VS Code tab. The seam stands in for the child process that brings it forward (CHATQ_CONSOLE_OPEN); nothing starts
    Send-ConsoleDrive "click open:session:$cid"
    $null = Wait-ConsoleFor { [IO.File]::Exists($script:CS.OpenSeam) -and (Get-ConsoleVerbs "opened s:$cid 0") -eq 1 } 6000
    $seam = if ([IO.File]::Exists($script:CS.OpenSeam)) { [IO.File]::ReadAllText($script:CS.OpenSeam) } else { '' }
    Assert-Console $id ($seam -like "*Show-ChatFresh -Via chip -SessionId '$cid' -Cwd '$($script:CS.Data)'*" -and $seam -like "*-ConfigDir '$(Join-Path $script:CS.Data 'claude')'*" -and (Get-ConsoleVerbs "opened s:$cid 0") -eq 1 -and (Get-ConsoleText 'status') -like "now tracking*") "Open: the seam has the chat's id and folder and the claude home, the host is told opened, status [$(Get-ConsoleText 'status')]"
    # Delete: the first click asks; a second at once is the double-click's other half and is no answer; the ask runs out
    $file = $c[0].Path
    Send-ConsoleDrive "click delete:session:$cid`nclick delete:session:$cid"
    $asked = (Get-ConsoleText 'delete-arm') -eq "session:$cid" -and [IO.File]::Exists($file) -and ((Get-ConsoleText 'row-acts') -match "session:$cid`t`t[^`t]*`tsure\?`t")
    $t = [Diagnostics.Stopwatch]::StartNew()
    $ran = Wait-ConsoleFor { (Get-ConsoleText 'delete-arm') -eq '' } 9000
    $secs = $t.Elapsed.TotalSeconds
    Assert-Console $id ($asked -and $ran -and $secs -gt 1.5 -and $secs -lt 7 -and [IO.File]::Exists($file) -and ((Get-ConsoleText 'row-acts') -match "session:$cid`t`t[^`t]*`tDelete`t")) "Delete asked (sure? on the line), the double-click's second half deleted nothing, the ask ran out after about $([int]$secs) s and the line has Delete again"
    # inside the window: the second click deletes
    Send-ConsoleDrive "click delete:session:$cid"
    Start-Sleep -Milliseconds 700
    Send-ConsoleDrive "click delete:session:$cid"
    $gone = Wait-ConsoleFor { -not [IO.File]::Exists($file) } 8000
    Assert-Console $id ($gone -and (Get-ConsoleText 'delete-arm') -eq '' -and (Get-ConsoleText 'status') -like 'Deleted "*"*') "the second click inside the window deletes the transcript ($gone): status [$(Get-ConsoleText 'status')]"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'the real VS Code tab coming forward (the seam is what the open would have started, and CHATQ_CODE is not used) stays by hand'
}

# --- console-codex: a Codex chat is searched and picked like any, a Codex job has the Sandbox row, no Codex in + New chat
Add-ConsoleScenario 'console-codex.1' 'a Codex chat is found by the search and its pick asks for its card as a Codex chat, a queued Codex job has the Sandbox row (as it ran, read-only, workspace-write, full access) in its details and a pick there is written on the job, and a project''s + offers Claude only' {
    $id = 'console-codex.1'
    $null = New-ChromeBox 'codex' 1
    # a Codex chat is one of the index's (the snapshot's rows are Claude's): chat-index.csv with a codex line, written fresh
    $row = [pscustomobject][ordered]@{
        Provider = 'codex'; Path = 'C:\nowhere\cx1.jsonl'; Size = 10; Mtime = 1; Id = 'codex-cx1'; Title = 'a codex chat'; Titled = 'False'; Group = 'cx'
        Cwd = 'C:\nowhere'; NoCwd = 'False'; Hidden = 'False'; When = ([datetime]::UtcNow.AddHours(-3).ToString('o')); First = ''; Last = ''
    }
    $csv = Join-Path $script:CS.Data 'chat-index.csv'
    if ($PSVersionTable.PSVersion.Major -ge 6) { $row | Export-Csv -LiteralPath $csv -Encoding UTF8 } else { $row | Export-Csv -LiteralPath $csv -NoTypeInformation -Encoding UTF8 }
    $cx = [pscustomobject]@{ Id = 'codex-cx1'; Key = 'recent:codex-cx1' }
    New-ConsoleJob @{ id = 'jq-cx'; seq = 51; state = 'queued'; title = 'a codex job'; provider = 'codex'; kind = 'followup'; sessionId = $cx.Id; cwd = $script:CS.Data; mode = ''; history = @() } -Prompt 'a prompt for codex'
    Write-ConsoleSnap
    $p = Open-Chrome
    # a new chat offers Claude only
    Send-ConsoleDrive "click newin:$($script:CS.Data)"
    $comp = (Get-ConsoleText 'compose') -split "`t"
    $ch = @((Get-ConsoleText 'chips') -split "`n")
    Assert-Console $id ($comp[0] -eq 'new' -and $comp[1] -eq 'claude' -and $ch.Count -eq 3 -and $ch[1] -like 'Mode*' -and $ch[2] -like 'Model*' -and (Get-ConsoleText 'chips') -notlike '*Sandbox*') "a new chat offers Claude only: $($comp[0..1] -join ' / '), rows [$($ch | ForEach-Object { ($_ -split "`t")[0] })]"
    # the job's details: the Sandbox row, and a pick in it written on the job
    $null = Wait-ConsoleFor { @(Get-ConsoleRows 'jobs').Count -ge 1 } 8000
    Send-ConsoleDrive 'click job:jq-cx'
    $sheet = Get-ConsoleText 'sheet'
    Assert-Console $id ($sheet -eq 'details') "a job picked with the form up: its details take the sheet [$sheet]"
    $lines = [string](Get-ConsoleText 'job-lines')
    Assert-Console $id ($lines -match "chips`tSandbox`t\*as it ran`tread-only`tworkspace-write`tfull access" -and $lines -notmatch "chips`t(Mode|Model)`t") "a Codex job's details have the Sandbox row in place of Mode and Model: [$($lines -replace "`n", ' || ')]"
    Send-ConsoleDrive 'click jobact:mode=read-only:jq-cx'
    $set = Wait-ConsoleFor { @(Get-ChromeJobs | Where-Object { $_.id -eq 'jq-cx' -and $_.mode -eq 'read-only' }).Count -eq 1 } 8000
    Assert-Console $id ($set -and (Get-ConsoleText 'status') -like '#51 runs in read-only*') "read-only picked: written on the job ($set), status [$(Get-ConsoleText 'status')]"
    # a search finds the Codex chat; a pick asks for its card
    Send-ConsoleDrive 'set search codex'
    $found = Wait-ConsoleFor { (Get-ConsoleText 'list') -match 'codex-cx1' } 8000
    Send-ConsoleDrive "pick $($cx.Key)"
    $write = Join-Path $script:CS.Data 'console-write.json'
    $null = Wait-ConsoleFor { [IO.File]::Exists($write) } 8000
    $stayed = -not $p.WaitForExit(1500)
    $asked = if ([IO.File]::Exists($write)) { [IO.File]::ReadAllText($write) | ConvertFrom-Json } else { $null }
    Assert-Console $id ($found -and $stayed -and $asked.provider -eq 'codex' -and $asked.sessionId -eq $cx.Id -and (Get-ConsoleVerbs 'write') -eq 1) "the Codex chat picked: its card is asked for as $($asked.provider) $($asked.sessionId), the console stays ($stayed)"
    $null = Close-ChromeBack $p
    Write-ConsoleHand $id 'writing to a Codex chat and its sandbox are on the card now (the panel), not in this window'
}

# --- console-soak: many opens doing work, nothing failed
Add-ConsoleScenario 'console-soak.1' 'twenty opens in a row, each by a different door and ended a different way, doing work (the new-chat form, a draft, a Send): none ends failed, none leaves a process, the log has no panic' {
    $id = 'console-soak.1'
    $null = New-ChromeBox 'soak' 4
    $n = 20
    $ends = @('esc', 'close', 'line', 'eof')
    $doors = @('show', 'quiet')
    $bad = @()
    $t0 = [Diagnostics.Stopwatch]::StartNew()
    for ($i = 0; $i -lt $n; $i++) {
        $p = Open-Chrome $doors[$i % 2] -KeepDraft:($i % 3 -eq 0)
        # + toggles: a kept draft comes back with the form open
        if ((Get-ConsoleText 'compose') -eq 'none') { Send-ConsoleDrive "click newin:$($script:CS.Data)" }
        Send-ConsoleDrive "set folder $($script:CS.Data)"
        Send-ConsoleDrive "set prompt soak $i"
        if ($i % 2 -eq 0) {
            $had = @(Get-ChromeJobs).Count
            Send-ConsoleDrive 'click send'
            $null = Wait-ConsoleFor { @(Get-ChromeJobs).Count -gt $had } 8000
        }
        $how = $ends[$i % 4]
        switch ($how) {
            # (an esc open always sent: the first Esc shuts the job's sheet, the second does nothing, the host's back ends it)
            'esc' {
                if (-not (Wait-ConsoleFor { (Get-ConsoleText 'sheet') -eq 'details' } 8000)) { $bad += "open $i (esc) had no details sheet" }
                Send-ConsoleDrive 'key esc'
                if ($p.HasExited -or (Get-ConsoleText 'sheet') -ne '') { $bad += "open $i (esc) the first Esc did not just shut the sheet" }
                Send-ConsoleDrive 'key esc'
                if ($p.WaitForExit(700)) { $bad += "open $i (esc) the second Esc ended it" }
                Send-ConsoleLine $p 'back'
            }
            # the window's close asks the host, which answers with back
            'close' {
                $b = Get-ConsoleVerbs 'console-back'
                Close-ConsoleWindow $p
                if (-not (Wait-ConsoleFor { (Get-ConsoleVerbs 'console-back') -gt $b } 6000)) { $bad += "open $i (close) did not say console-back" }
                Send-ConsoleLine $p 'back'
            }
            'line' { Send-ConsoleLine $p 'back' }
            'eof' { Stop-ConsoleProc $p }
        }
        if (-not $p.WaitForExit(12000)) { $bad += "open $i ($how) did not end"; Stop-ConsoleProc $p; continue }
        if ($p.ExitCode -ne 0) { $bad += "open $i ($how) exit $($p.ExitCode)" }
    }
    $log = Get-ConsoleLog
    $stops = [regex]::Matches($log, 'stopped \((\w+)\)') | ForEach-Object { $_.Groups[1].Value }
    $failed = @($stops | Where-Object { $_ -notin 'back', 'eof', 'host' })
    $left = @($script:ConsoleStarted | Where-Object { -not $_.HasExited -and $_.ProcessName -eq 'chatq-overlay' })
    $jobs = @(Get-ChromeJobs)
    Assert-Console $id ($bad.Count -eq 0 -and $stops.Count -eq $n -and $failed.Count -eq 0 -and $log -notmatch 'panicked|stopped \(failed\)') "$n opens in $([int]$t0.Elapsed.TotalSeconds) s: $($stops.Count) stop lines, odd ends [$($failed -join ',')], problems [$($bad -join '; ')]"
    Assert-Console $id ($left.Count -eq 0 -and $jobs.Count -eq $n / 2) "no console of ours left running ($($left.Count)), $($jobs.Count) of the $($n / 2) Sends made a job"
    Write-ConsoleHand $id 'seven days of real use with at least twenty opens doing real work, and the overlay.log of that run, stay by hand; this is the same twenty doors in one go on a sandbox'
}

# --- console-goldens: the console_chats_* goldens are kept, not left mismatched
Add-ConsoleScenario 'console-goldens.1' 'cargo test golden_console passes (each render matches its kept PNG), every golden_console_* name the tests check is a kept PNG, the chats ones the by-hand step names (the two empty states, cut-off and open chats, Recent, a line''s buttons, sure? and the bin in dark and light) are real pictures of the size the test cuts, none has an .actual.png left by a mismatch' {
    $id = 'console-goldens.1'
    $dir = Join-Path $script:ConsoleRoot 'native\overlay\goldens'
    $src = [IO.File]::ReadAllText((Join-Path $script:ConsoleRoot 'native\overlay\src\console\view.rs'))
    $names = @([regex]::Matches($src, 'golden::check\(\s*"(console_[a-z_0-9]+)"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
    $missing = @($names | Where-Object { -not [IO.File]::Exists((Join-Path $dir "$_.png")) })
    Assert-Console $id ($names.Count -ge 30 -and $missing.Count -eq 0) "$($names.Count) console goldens named in view.rs, missing PNGs [$($missing -join ',')]"
    # the real compare: cargo test golden_console renders each view and compares it to its kept PNG (a changed render fails it).
    # Its own target dir (the same as the overlay exe's); no network, no real service.
    $before = @(Get-ChildItem -LiteralPath $dir -Filter 'console_*.actual.png' -ErrorAction SilentlyContinue | ForEach-Object { $_.Name })
    $tlog = Join-Path $script:CS.Base 'golden-console-test.log'
    $was = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & cargo test --release --manifest-path (Join-Path $script:ConsoleRoot 'native\overlay\Cargo.toml') --config (Join-Path $script:ConsoleRoot 'native\.cargo\config.toml') --target-dir (Join-Path $script:ConsoleRoot 'native\overlay\target\live') -p chatq-overlay -j 4 golden_console 2>&1 | Out-File -LiteralPath $tlog -Encoding ascii
        $code = $LASTEXITCODE
    } finally { $ErrorActionPreference = $was }
    $txt = [IO.File]::ReadAllText($tlog)
    $m = [regex]::Match($txt, 'test result: ok\. (\d+) passed; (\d+) failed')
    $passed = if ($m.Success) { [int]$m.Groups[1].Value } else { 0 }
    Assert-Console $id ($code -eq 0 -and $m.Success -and $m.Groups[2].Value -eq '0' -and $passed -ge $names.Count) "cargo test golden_console: exit $code, $passed passed, $($m.Groups[2].Value) failed, against $($names.Count) goldens named in view.rs (log $tlog)"
    $left = @(Get-ChildItem -LiteralPath $dir -Filter 'console_*.actual.png' -ErrorAction SilentlyContinue | ForEach-Object { $_.Name } | Where-Object { $before -notcontains $_ })
    Assert-Console $id ($left.Count -eq 0 -and $before.Count -eq 0) "no .actual.png beside a console golden (a mismatch run leaves one): before [$($before -join ',')], new [$($left -join ',')]"
    $step = @('console_chats_loading_dark', 'console_chats_nomatch_dark', 'console_chats_sessions_dark', 'console_chats_recent_dark', 'console_chats_buttons_dark', 'console_chats_sure_dark', 'console_chats_sure_light', 'console_chats_bin_light')
    $bad = @()
    foreach ($nm in $step) {
        $f = Join-Path $dir "$nm.png"
        if (-not [IO.File]::Exists($f)) { $bad += "$nm missing"; continue }
        $bm = [Drawing.Bitmap]::new($f)
        try {
            $st = Get-LivePixelStats $bm
            if ($nm -like 'console_chats_*' -and ($bm.Width -ne 400 -or $bm.Height -ne 520)) { $bad += "$nm is $($bm.Width)x$($bm.Height)" }
            elseif ($st.Distinct -lt 8) { $bad += "$nm has $($st.Distinct) colours" }
        } finally { $bm.Dispose() }
    }
    $dark = [Drawing.Bitmap]::new((Join-Path $dir 'console_chats_sure_dark.png'))
    $light = [Drawing.Bitmap]::new((Join-Path $dir 'console_chats_sure_light.png'))
    $md = Get-LivePixelStats $dark
    $ml = Get-LivePixelStats $light
    $dark.Dispose()
    $light.Dispose()
    $diff = (($ml.MeanR + $ml.MeanG + $ml.MeanB) - ($md.MeanR + $md.MeanG + $md.MeanB)) / 3
    Assert-Console $id ($bad.Count -eq 0 -and $diff -gt 60) "the $($step.Count) goldens of the step are pictures (400x520 windows, many colours), the sure? picture is light in light and dark in dark (mean brightness differs by $([int]$diff)); problems [$($bad -join '; ')]"
    Write-ConsoleHand $id 'a new golden is written with CHATQ_GOLDENS=write and approved by eye the first time; whether the chats list looks right is judged by eye; the compare itself is run here through cargo test golden_console'
}

# --- the panel rig: a second real chatq-overlay.exe (the panel) on the console's own data, the script playing the host.
# The host's work for the console (host/mod.rs, host/console.rs) is done here: the panel's `queue-show`, `queue-quiet` and
# `queue-hide` start the console or tell the one that runs `show`, `quiet` or `back`; `console` (what chatconsole sends),
# `console-key` and `console-back` come back to the panel as its commands `queue on`, `queue key` and `queue off`, and so
# does a console that ended unasked. While the console says it shows (console-ui.json, under 30 s old) the snapshot has
# ui.console and its window in ui.consoleWin, which the panel moves beside itself.
# The panel and the console share <data>\overlay.json (written by the rig alone), overlay-cmd and the folder; the console's
# drive file is <data>\console-drive, the panel's <data>\drive.
$script:ChromeKitSnap = (Get-Command Write-ConsoleSnap -CommandType Function).ScriptBlock
$script:ChromeRig = $null
# the kit's waits keep the snapshot new through this: with a rig up it is the rig's pass, else the kit's own
function Write-ConsoleSnap([int]$AgeMs = 0) {
    if ($script:ChromeRig -and $script:ChromeRig.Panel) { Step-ChromeRig } else { & $script:ChromeKitSnap $AgeMs }
}
function New-ChromeRig([string]$Box, [int]$Chats = 2) {
    $null = New-ChromeBox $Box $Chats
    $cs = $script:CS
    $cs.Drive = Join-Path $cs.Data 'console-drive'
    $sb = [pscustomobject]@{ Name = $Box; Script = 'console-chrome'; Root = $cs.Base; Data = $cs.Data; Claude = (Join-Path $cs.Data 'claude'); Shots = (Join-Path $cs.Base 'shots'); Snap = $null; LastAt = [int64]0 }
    New-Item -ItemType Directory -Force $sb.Shots | Out-Null
    $sb.Snap = @{
        Rows = @($cs.Rows.ToArray()); Recent = @(); RecentMore = @(); Events = @(); Commands = @(); Counts = $null
        Header = [ordered]@{}; Config = [ordered]@{ characterSize = 100 }
        Ui = [ordered]@{ spin = $false; console = $false; consoleWin = 0; closing = $false; script = ''; claudeHome = $sb.Claude; tabs = @() }
    }
    $script:ChromeRig = [pscustomobject]@{ Sb = $sb; Panel = $null; Con = $null; Seen = 0; Told = [Collections.Generic.List[string]]::new(); Log = [Collections.Generic.List[string]]::new(); Up = $false; Win = [int64]0; At = 0; Busy = $false; Heard = 0
        # the host's commands to the panel, one not yet in a snapshot, and whether the console has been told back
        Commands = [Collections.Generic.List[object]]::new(); Dirty = $false; Backed = $false }
    $script:ChromeRig
}
function Start-ChromeRig([hashtable]$State) {
    $rig = $script:ChromeRig
    $a = @{ Sandbox = $rig.Sb; Exe = $script:ConsoleExe; SettleMs = 800 }
    if ($State) { $a.State = $State }
    $rig.Panel = Start-LiveOverlay @a
    $rig.Seen = 0
    $rig.Panel
}
function Stop-ChromeRig {
    $rig = $script:ChromeRig
    $script:ChromeRig = $null
    if ($rig -and $rig.Panel) { try { $null = Stop-LiveOverlay $rig.Panel -WaitMs 4000 } catch { } }
    Stop-ConsoleAll
}
# a command of the host's for the panel, in the snapshot from the next pass on (the panel runs each id once)
function Add-ChromeCommand($Rig, [string]$Verb) {
    $Rig.Commands.Add(@{ id = $Rig.Commands.Count + 1; at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); verb = $Verb })
    $Rig.Dirty = $true
}
# a console started, or the one that runs told how (show, quiet), as the host's Console::start does; one told back is let
# go first
function Send-ChromeDoor($Rig, [string]$How, [string]$Chat) {
    if ($Rig.Con -and $Rig.Backed) { $null = $Rig.Con.WaitForExit(10000) }
    if ($Rig.Con -and -not $Rig.Con.HasExited) {
        Send-ConsoleLine $Rig.Con $How
        $Rig.Log.Add("told $($Rig.Con.Id) $How")
    } else {
        $Rig.Con = Start-ConsoleProc -Open $How -HostProc $Rig.Panel.Process -KeepDraft
        $Rig.Log.Add("start $($Rig.Con.Id) $How")
    }
    $Rig.Backed = $false
    if ($Chat) { Send-ConsoleLine $Rig.Con "chat $Chat" }
}
# one pass of the host: the verbs the panel wrote since the last, the console's word, the snapshot
function Step-ChromeRig {
    $rig = $script:ChromeRig
    if (-not $rig -or -not $rig.Panel -or $rig.Busy) { return }
    $rig.Busy = $true
    try {
        $lines = @(Read-ChromeLines $script:CS.Cmd)
        for ($i = $rig.Seen; $i -lt $lines.Count; $i++) {
            $f = @(($lines[$i] -replace '^\S+\s+', '').Trim() -split '\s+')
            $word = $f[0]
            $rig.Told.Add($word)
            switch ($word) {
                'queue-show' { Send-ChromeDoor $rig 'show' $f[1] }
                'queue-quiet' { Send-ChromeDoor $rig 'quiet' }
                'queue-hide' {
                    if ($rig.Con -and -not $rig.Con.HasExited -and -not $rig.Backed) {
                        Send-ConsoleLine $rig.Con 'back'
                        $rig.Log.Add("told $($rig.Con.Id) back")
                        $rig.Backed = $true
                    }
                }
                'console' { Add-ChromeCommand $rig 'queue on' }
                'console-key' { Add-ChromeCommand $rig 'queue key' }
                'console-back' { Add-ChromeCommand $rig 'queue off' }
                'hotkey' { Add-ChromeCommand $rig 'hotkey' }
            }
        }
        $rig.Seen = $lines.Count
        if ($rig.Con -and $rig.Con.HasExited) {
            if (-not $rig.Backed) { Add-ChromeCommand $rig 'queue off' }
            $rig.Con = $null
            $rig.Backed = $false
        }
        $up = $rig.Up
        $win = $rig.Win
        if ($rig.Con) {
            $w = Get-ConsoleUi
            if ($w) {
                $up = [bool]($w.pid -eq $rig.Con.Id -and $w.shown -eq $true -and ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - [int64]$w.at) -lt 30000)
                $win = if ($up) { [int64]$w.hwnd } else { [int64]0 }
            }
        } else { $up = $false; $win = [int64]0 }
        $now = [Environment]::TickCount
        if ($up -ne $rig.Up -or $win -ne $rig.Win -or $rig.Dirty -or ($now - $rig.At) -gt 700 -or ($now - $rig.At) -lt 0) {
            Write-LiveSnap $rig.Sb -Rows @($script:CS.Rows.ToArray()) -Commands @($rig.Commands.ToArray()) -Config $script:CS.Config -Header $script:CS.Header -Ui @{ console = $up; consoleWin = $win }
            $rig.Up = $up
            $rig.Win = $win
            $rig.Dirty = $false
            $rig.At = $now
        }
    } finally { $rig.Busy = $false }
}
# the panel's drive line, taken, and a pass of the host after it
function Send-ChromePanel([string]$Line) {
    $null = Send-LiveDrive $script:ChromeRig.Panel $Line -SettleMs 100
    Step-ChromeRig
}
function Wait-ChromeRig([scriptblock]$Ok, [int]$Ms = 20000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        Step-ChromeRig
        if (& $Ok) { return $true }
        if ($sw.ElapsedMilliseconds -ge $Ms) { return $false }
        Start-Sleep -Milliseconds 100
    }
}
function Wait-ChromeMs([int]$Ms) { $null = Wait-ChromeRig { $false } $Ms }
# what the host and the panel say now: ui.console as written, the console process, the panel's drawn state, its rect and
# whether it has the column open (overlay-state.json's queue)
function Get-ChromeSeen {
    $rig = $script:ChromeRig
    Step-ChromeRig
    $u = Get-LiveUi $rig.Panel
    $st = $null
    try { $st = [string](Read-LiveFile (Join-Path $script:CS.Data 'overlay-state.json')) | ConvertFrom-Json } catch { }
    [pscustomobject]@{ Up = $rig.Up; Con = $rig.Con; Shown = [bool]$u.drawn.shown; Hidden = [bool]$u.drawn.hidden; Collapsed = [bool]$u.drawn.collapsed; Rect = (@($u.rect) -join ','); Queue = [bool]$st.queue }
}
# the panel's state once its rect has held still for 1.5 s (its first moments are the loading screen's, which sizes it again)
function Get-ChromeSettled([int]$Ms = 15000) {
    $total = [Diagnostics.Stopwatch]::StartNew()
    $still = [Diagnostics.Stopwatch]::StartNew()
    $last = $null
    while ($true) {
        $s = Get-ChromeSeen
        if ($s.Rect -ne $last) { $last = $s.Rect; $still.Restart() }
        elseif ($still.ElapsedMilliseconds -ge 1500) { return $s }
        if ($total.ElapsedMilliseconds -ge $Ms) { return $s }
        Start-Sleep -Milliseconds 150
    }
}
# the console's window where the panel's queueAt says: flush with its edge, at its y and height
function Test-ChromeColumn {
    $rig = $script:ChromeRig
    [bool]($rig.Con -and -not $rig.Con.HasExited -and (Test-ChromeFlush ([ChromeWin]::Rect((Get-ChromeHwnd $rig.Con))) @(Get-ChromeQueueAt)))
}
# queueAt's edge is the panel's: its left side with the column left of it, else its right
function Test-ChromeBeside($Seen) {
    $at = @(Get-ChromeQueueAt)
    if ($at.Count -ne 4) { return $false }
    $r = @($Seen.Rect -split ',' | ForEach-Object { [int]$_ })
    $at[0] -eq $(if ($at[3] -ne 0) { $r[0] } else { $r[0] + $r[2] })
}
# (the panel's own log says when it has read ui.console)
function Get-ChromePanelHeard([string]$Word) { [regex]::Matches([string](Read-LiveFile $script:ChromeRig.Panel.LogFile), "ui: console $Word, ").Count }
# the console up beside the shown panel, and moved there / the console gone, the panel shown or not as asked
function Wait-ChromeUp {
    $rig = $script:ChromeRig
    $want = $rig.Heard + 1
    $ok = Wait-ChromeRig { $s = Get-ChromeSeen; $s.Up -and $s.Con -and $s.Shown -and (Get-ChromePanelHeard 'true') -ge $want }
    if ($ok) { $rig.Heard = $want; $ok = Wait-ChromeRig { Test-ChromeColumn } 8000 }
    $ok
}
function Wait-ChromeDown([bool]$PanelShown = $true) {
    $rig = $script:ChromeRig
    Wait-ChromeRig { $s = Get-ChromeSeen; -not $s.Up -and -not $s.Con -and $s.Shown -eq $PanelShown -and (Get-ChromePanelHeard 'false') -ge $rig.Heard }
}
function Get-ChromeTold([string]$Word) { Step-ChromeRig; @($script:ChromeRig.Told | Where-Object { $_ -eq $Word }).Count }
function Get-ChromeConsoles { @(Get-CimInstance Win32_Process -Filter "Name='chatq-overlay.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like "*--console*$($script:CS.Data)*" }) }
# who has the foreground: whether its process is the panel's or one of the consoles this rig started (the desktop's own window moves, a person working, are not ours)
function Get-ChromeFg {
    $rig = $script:ChromeRig
    $fg = Get-LiveForeground
    $owner = Get-LiveWindowPid $fg
    $ours = @($rig.Panel.Pid) + @($rig.Log | ForEach-Object { if ($_ -match '^start (\d+)') { [int]$Matches[1] } })
    [pscustomobject]@{ Fg = $fg; Pid = $owner; Ours = [bool]($ours -contains $owner); Text = ('0x{0:x} of process {1}' -f $fg, $owner) }
}
function Get-ChromeLogCount([string]$Pattern) { [regex]::Matches((Get-ConsoleLog), $Pattern).Count }

# --- console-entry: the doors into the console from a real panel
Add-ConsoleScenario 'console-entry.1' 'the doors into the console from a real panel: the bar''s queue button, the tray menu item and the console hotkey each open it beside the panel, which stays up; it follows the panel''s drag, Esc leaves it, the button and the menu item close it; asked again (chatconsole, the hotkey) the same one is brought forward' {
    $id = 'console-entry.1'
    try {
        $rig = New-ChromeRig 'entry' 2
        $fg0 = Get-LiveForeground
        $pan = Start-ChromeRig @{ disguise = $true }
        $s = Get-ChromeSettled
        Assert-Console $id ($s.Shown -and -not $s.Hidden -and -not $s.Up -and -not $s.Queue -and @(Get-ChromeConsoles).Count -eq 0) "the panel is up and shown at $($s.Rect), no console yet: ui.console $($s.Up), console processes $(@(Get-ChromeConsoles).Count)"
        # 1: the bar's queue button (drive: max)
        Send-ChromePanel 'click max'
        $ok = Wait-ChromeUp
        $p1 = $rig.Con
        $w = Get-ConsoleUi
        $s = Get-ChromeSeen
        Assert-Console $id ($ok -and (Get-ChromeTold 'queue-show') -eq 1 -and @(Get-ChromeConsoles).Count -eq 1 -and $w.shown -eq $true -and $w.pid -eq $p1.Id -and $s.Shown -and $s.Queue) "click max: the panel said queue-show x$(Get-ChromeTold 'queue-show'), one console process ($(@(Get-ChromeConsoles).Count)), its word shown $($w.shown), the panel stays shown ($($s.Shown)) with the queue open ($($s.Queue))"
        Assert-Console $id ((Test-ChromeColumn) -and (Test-ChromeBeside $s)) "the column stands flush beside the panel: queueAt $(@(Get-ChromeQueueAt) -join ','), console $([ChromeWin]::Rect((Get-ChromeHwnd $p1)) -join ','), panel $($s.Rect)"
        $fg = Get-ChromeFg
        Assert-Console $id (-not $fg.Ours) "the foreground (now $($fg.Text), before 0x$('{0:x}' -f $fg0)) is neither the panel's nor the console's"
        Send-ConsoleDrive 'key esc'
        Wait-ChromeMs 1500
        Assert-Console $id (-not $p1.HasExited -and (Get-ChromeSeen).Up) 'Esc with nothing up or searched leaves the column open'
        # the panel dragged: the column follows
        $r0 = (Get-ChromeSeen).Rect
        Send-ChromePanel 'move -160 70'
        $moved = Wait-ChromeRig { $t = Get-ChromeSeen; $t.Rect -ne $r0 -and (Test-ChromeColumn) -and (Test-ChromeBeside $t) } 10000
        $s = Get-ChromeSettled
        Assert-Console $id ($moved -and (Test-ChromeColumn)) "the panel moved $r0 -> $($s.Rect): the column follows it, queueAt $(@(Get-ChromeQueueAt) -join ','), console $([ChromeWin]::Rect((Get-ChromeHwnd $p1)) -join ',')"
        $rect1 = $s.Rect
        Send-ChromePanel 'click max'
        $ok = Wait-ChromeDown
        $s = Get-ChromeSeen
        Assert-Console $id ($ok -and (Get-ChromeTold 'queue-hide') -eq 1 -and (Test-ConsoleStopped $p1 'back') -and -not $s.Queue -and @(Get-ChromeQueueAt).Count -eq 0 -and $s.Rect -eq $rect1 -and @(Get-ChromeConsoles).Count -eq 0) "click max again: queue-hide x$(Get-ChromeTold 'queue-hide'), the console stopped (back), the queue closed ($($s.Queue)), no queueAt, the panel at $($s.Rect) (was $rect1)"
        # 2: the tray menu's Open queue; chatconsole while it shows brings the same one forward
        Send-ChromePanel 'menu console'
        $ok = Wait-ChromeUp
        $p2 = $rig.Con
        $n0 = Get-ChromeLogCount 'console: line show'
        Add-ChromeCommand $rig 'queue on'
        $line = Wait-ChromeRig { (Get-ChromeLogCount 'console: line show') -gt $n0 } 8000
        Assert-Console $id ($ok -and $line -and $rig.Con.Id -eq $p2.Id -and @(Get-ChromeConsoles).Count -eq 1 -and (Get-ChromeTold 'queue-show') -eq 3) "menu console: one console (pid $($p2.Id)); the host's queue on (chatconsole) has it told show (its log says line show $line), no second process ($(@(Get-ChromeConsoles).Count)), the panel said queue-show x$(Get-ChromeTold 'queue-show') in all"
        Send-ChromePanel 'menu console'
        $ok = Wait-ChromeDown
        Assert-Console $id ($ok -and (Test-ConsoleStopped $p2 'back') -and -not (Get-ChromeSeen).Queue) "menu console again (Close queue): the console stopped (back), the queue closed"
        # 3: the console hotkey, the search box has the keys; again it brings the same one forward
        Send-ChromePanel 'hotkey console'
        $ok = Wait-ChromeUp
        $p3 = $rig.Con
        $null = Wait-ConsoleFor { [int](Get-ConsoleText 'paints') -ge 1 } 8000
        $null = Wait-ConsoleFor { (Get-ConsoleText 'focus') -eq 'search' } 4000
        $foc = Get-ConsoleText 'focus'
        $pf = Get-ConsoleText 'prompt-focus'
        Assert-Console $id ($ok -and $rig.Log -contains "start $($p3.Id) show" -and $foc -eq 'search' -and $pf -eq 'false') "hotkey console: the console started with show, focus $foc, prompt-focus $pf; rig log $($rig.Log -join ' | ')"
        $n1 = Get-ChromeLogCount 'console: line show'
        Send-ChromePanel 'hotkey console'
        $line = Wait-ChromeRig { (Get-ChromeLogCount 'console: line show') -gt $n1 } 8000
        Assert-Console $id ($line -and -not $p3.HasExited -and $rig.Con.Id -eq $p3.Id) "the hotkey again brings the same one forward (line show $line); a driven run is never in front, so it does not close"
        $fg = Get-ChromeFg
        Assert-Console $id (-not $fg.Ours) "the foreground ($($fg.Text)) is still neither the panel's nor the console's: the panel never took focus"
        Send-ChromePanel 'click max'
        $null = Wait-ChromeDown
        $plog = [string](Read-LiveFile $rig.Panel.LogFile)
        Assert-Console $id ($plog -notmatch 'panic' -and (Get-ConsoleLog) -notmatch 'panic') 'neither the panel''s log nor the console''s has a panic'
        Write-ConsoleHand $id 'chatconsole typed in a real shell, and with no overlay running at all (--open console starts the host), the real RegisterHotKey, the real tray icon and its menu, and the real foreground rules stay by hand; overlay-host-a.ps1 console-front.1 and .2 run the PowerShell side and the real host'
    } finally { Stop-ChromeRig }
}

Add-ConsoleScenario 'console-entry.2' 'the console opened by the panel is placed by the panel''s queueAt (the log''s placed line), and ends with its state not maximized (it has no Maximize)' {
    $id = 'console-entry.2'
    try {
        $rig = New-ChromeRig 'entry2' 2
        $pan = Start-ChromeRig @{ disguise = $true }
        $s = Get-ChromeSettled
        Send-ChromePanel 'hotkey console'
        $ok = Wait-ChromeUp
        $p = $rig.Con
        $null = Wait-ConsoleFor { [int](Get-ConsoleText 'paints') -ge 1 } 8000
        $at = @(Get-ChromeQueueAt) -join ','
        $m = [regex]::Matches((Get-ConsoleLog), 'console: placed \d+x\d+ at -?\d+,-?\d+ for \[([^\]]*)\]') | Select-Object -Last 1
        $said = if ($m) { $m.Groups[1].Value -replace ' ', '' } else { 'no placed line' }
        Assert-Console $id ($ok -and $said -eq $at -and (Test-ChromeBeside (Get-ChromeSeen))) "the console is placed by the panel's queueAt: log says [$said], overlay-ui.json says [$at], panel $($s.Rect)"
        Send-ChromePanel 'click max'
        $ok = Wait-ChromeDown
        $st = Get-ChromeState
        Assert-Console $id ($ok -and $st.max -eq $false -and (Test-ConsoleStopped $p 'back') -and (Get-ChromeSeen).Rect -eq $s.Rect) "ended: console-state.json max $($st.max), the panel is where it was: $((Get-ChromeSeen).Rect)"
        Write-ConsoleHand $id 'the look of the column beside the panel on a real monitor with the taskbar showing stays by hand'
    } finally { Stop-ChromeRig }
}

# --- console-switch: open and closed every way, the panel as it should be; what hides the panel takes the column
Add-ConsoleScenario 'console-switch.1' 'the console opened and closed every way (the queue button, tray item, hotkey, chatconsole in; the button, menu item, window close out) with the panel shown, collapsed and hidden: the panel is unfolded and shown for it and stays so after, one console at a time' {
    $id = 'console-switch.1'
    $cases = @(
        @{ Name = 'shown'; State = @{ disguise = $true }; In = 'click max'; Out = 'click max' },
        @{ Name = 'collapsed'; State = @{ disguise = $true; collapsed = $true }; In = 'menu console'; Out = 'menu console' },
        @{ Name = 'hidden'; State = @{ disguise = $true; hidden = $true }; In = 'hotkey console'; Out = 'close' },
        @{ Name = 'chatconsole'; State = @{ disguise = $true }; In = 'command'; Out = 'close' }
    )
    foreach ($c in $cases) {
        try {
            $rig = New-ChromeRig "switch-$($c.Name)" 2
            $pan = Start-ChromeRig $c.State
            $s0 = Get-ChromeSettled
            $wantHidden = [bool]$c.State.hidden
            $wantCollapsed = [bool]$c.State.collapsed
            Assert-Console $id ($s0.Hidden -eq $wantHidden -and $s0.Collapsed -eq $wantCollapsed -and $s0.Shown -eq (-not $wantHidden)) "$($c.Name): the panel starts hidden $($s0.Hidden), collapsed $($s0.Collapsed), shown $($s0.Shown) at $($s0.Rect)"
            if ($c.In -eq 'command') { Add-ChromeCommand $rig 'queue on' } else { Send-ChromePanel $c.In }
            $ok = Wait-ChromeUp
            $p = $rig.Con
            $s1 = Get-ChromeSettled
            $ok = (Wait-ChromeRig { Test-ChromeColumn } 8000) -and $ok
            $fg = Get-ChromeFg
            Assert-Console $id ($ok -and $s1.Up -and $s1.Queue -and @(Get-ChromeConsoles).Count -eq 1 -and $s1.Shown -and -not $s1.Hidden -and -not $s1.Collapsed -and (Test-ChromeBeside $s1) -and ($wantHidden -or $wantCollapsed -or $s1.Rect -eq $s0.Rect) -and -not $fg.Ours) "$($c.Name): in by '$($c.In)': one console (pid $($p.Id)) flush beside the panel at $($s1.Rect), the panel shown $($s1.Shown), hidden $($s1.Hidden), collapsed $($s1.Collapsed), foreground $($fg.Text) not ours"
            if ($c.Out -eq 'close') { Close-ConsoleWindow $p } else { Send-ChromePanel $c.Out }
            $ok = Wait-ChromeDown
            $s2 = Get-ChromeSeen
            Assert-Console $id ($ok -and (Test-ConsoleStopped $p 'back') -and -not $s2.Queue -and $s2.Shown -and -not $s2.Hidden -and -not $s2.Collapsed -and $s2.Rect -eq $s1.Rect -and @(Get-ChromeConsoles).Count -eq 0 -and ($c.Out -ne 'close' -or (Get-ChromeTold 'console-back') -eq 1)) "$($c.Name): out by '$($c.Out)': the console stopped (back), the queue closed, the panel hidden $($s2.Hidden), collapsed $($s2.Collapsed), shown $($s2.Shown), at $($s2.Rect) (was $($s1.Rect)), console processes $(@(Get-ChromeConsoles).Count)"
        } finally { Stop-ChromeRig }
    }
    Write-ConsoleHand $id 'Alt+F4 and the real RegisterHotKey stay by hand (the window close here is the WM_CLOSE that Alt+F4 sends)'
}

Add-ConsoleScenario 'console-switch.2' 'what hides the panel takes the column and what brings it back returns it without the keys (the panel hotkey, the fold button), the console hotkey brings it forward with the search box focused, and the queue stays open through all of it until it is closed' {
    $id = 'console-switch.2'
    try {
        $rig = New-ChromeRig 'switch2' 2
        New-ConsoleJob @{ id = 'jq-sw'; seq = 61; state = 'queued'; title = 'a queued job'; provider = 'claude'; kind = 'followup'; cwd = $script:CS.Data }
        $fg0 = Get-LiveForeground
        $pan = Start-ChromeRig @{ disguise = $true }
        $rect0 = (Get-ChromeSettled).Rect
        # the hotkey with no console starts one, the search box has the keys
        Send-ChromePanel 'hotkey console'
        $ok = Wait-ChromeUp
        $p = $rig.Con
        $null = Wait-ConsoleFor { [int](Get-ConsoleText 'paints') -ge 1 } 8000
        $null = Wait-ConsoleFor { (Get-ConsoleText 'focus') -eq 'search' -and @(Get-ConsoleRows 'jobs').Count -ge 1 } 8000
        Assert-Console $id ($ok -and (Get-ConsoleText 'focus') -eq 'search' -and (Get-ConsoleText 'prompt-focus') -eq 'false') "no console: the hotkey starts one, focus $(Get-ConsoleText 'focus'), prompt-focus $(Get-ConsoleText 'prompt-focus')"
        # the keys moved off the search box: the hotkey gives them back, the console stays up
        Send-ConsoleDrive 'key tab'
        $off = Get-ConsoleText 'focus'
        $n0 = Get-ChromeLogCount 'console: line show'
        Send-ChromePanel 'hotkey console'
        $shown = Wait-ChromeRig { (Get-ChromeLogCount 'console: line show') -gt $n0 } 8000
        $null = Wait-ConsoleFor { (Get-ConsoleText 'focus') -eq 'search' } 4000
        Assert-Console $id ($off -ne 'search' -and $shown -and -not $p.HasExited -and (Get-ConsoleText 'focus') -eq 'search' -and (Get-ChromeSeen).Up) "focus on $off : the hotkey brings it forward ($shown) with focus $(Get-ConsoleText 'focus'), still up"
        # the panel's own hotkey, then the fold button: the column goes with the panel and comes back quietly with it
        foreach ($way in @(@{ Name = 'the panel hotkey'; Line = 'hotkey main'; Hides = $true }, @{ Name = 'fold'; Line = 'click fold'; Hides = $false })) {
            $p = $rig.Con
            Send-ChromePanel $way.Line
            $ok = Wait-ChromeDown (-not $way.Hides)
            $s = Get-ChromeSeen
            Assert-Console $id ($ok -and (Test-ConsoleStopped $p 'back') -and $s.Queue -and $s.Hidden -eq $way.Hides -and $s.Collapsed -eq (-not $way.Hides) -and @(Get-ChromeQueueAt).Count -eq 0) "$($way.Name): the console stopped (back), the queue still open ($($s.Queue)), the panel hidden $($s.Hidden), collapsed $($s.Collapsed), no queueAt"
            Send-ChromePanel $way.Line
            $ok = Wait-ChromeUp
            $p = $rig.Con
            $null = Wait-ConsoleFor { [int](Get-ConsoleText 'paints') -ge 1 } 8000
            $s = Get-ChromeSettled
            $ok = (Wait-ChromeRig { Test-ChromeColumn } 8000) -and $ok
            $foc = Get-ConsoleText 'focus'
            Assert-Console $id ($ok -and $rig.Log -contains "start $($p.Id) quiet" -and $foc -eq '' -and $s.Rect -eq $rect0) "$($way.Name) again: a console started quiet (pid $($p.Id)), the keys on no stop [$foc], flush beside the panel at $($s.Rect) (was $rect0)"
        }
        # chatconsole (the host's queue on) while it shows: it stays, only shown
        $p = $rig.Con
        $n1 = Get-ChromeLogCount 'console: line show'
        Add-ChromeCommand $rig 'queue on'
        $line = Wait-ChromeRig { (Get-ChromeLogCount 'console: line show') -gt $n1 } 8000
        Wait-ChromeMs 1500
        Assert-Console $id ($line -and -not $p.HasExited -and $rig.Con.Id -eq $p.Id -and (Get-ChromeSeen).Up -and (Get-ChromeTold 'console-back') -eq 0) "chatconsole with it up: told show, it stays (pid $($p.Id)), no back was asked"
        # closed, it stays closed through a hide and a show
        Send-ChromePanel 'click max'
        $null = Wait-ChromeDown
        $q0 = Get-ChromeTold 'queue-quiet'
        Send-ChromePanel 'hotkey main'
        $null = Wait-ChromeDown $false
        Send-ChromePanel 'hotkey main'
        $ok = Wait-ChromeDown
        Wait-ChromeMs 1500
        Assert-Console $id ($ok -and -not (Get-ChromeSeen).Queue -and (Get-ChromeTold 'queue-quiet') -eq $q0 -and @(Get-ChromeConsoles).Count -eq 0) "closed, then the panel hidden and shown: no queue-quiet, no console"
        $fg = Get-ChromeFg
        Assert-Console $id (-not $fg.Ours) "CHATQ_NOFRONT held through the whole run: the foreground ($($fg.Text), before 0x$('{0:x}' -f $fg0)) was never the panel's or a console of this run"
        Write-ConsoleHand $id 'the hotkey closing a column that is really in front (cargo test the_hotkey_closes_only_a_column_in_front), the real RegisterHotKey, a full-screen app taking the column, and the macOS hotkey stay by hand'
    } finally { Stop-ChromeRig }
}

# --- console-tray: the tray's left click, the bar's collapse and close, the folder picker over the console
Add-ConsoleScenario 'console-tray.1' 'with the queue open the tray''s left click takes panel and column, again brings both; a collapse takes the column and an expand returns it, the close goes to the host, and with the folder picker up the console''s back waits for it while a show does not' {
    $id = 'console-tray.1'
    try {
        $rig = New-ChromeRig 'tray' 2
        $pan = Start-ChromeRig @{ disguise = $true }
        Send-ChromePanel 'click max'
        $ok = Wait-ChromeUp
        $p = $rig.Con
        $h0 = Get-ChromeTold 'queue-hide'
        Send-ChromePanel 'tray-left'
        $ok2 = Wait-ChromeDown $false
        $s = Get-ChromeSeen
        Assert-Console $id ($ok -and $ok2 -and (Get-ChromeTold 'queue-hide') -eq $h0 + 1 -and (Test-ConsoleStopped $p 'back') -and $s.Hidden -and -not $s.Shown -and $s.Queue) "tray left with the queue open: queue-hide x$((Get-ChromeTold 'queue-hide') - $h0), the console stopped (back), the panel hidden $($s.Hidden), the queue still open $($s.Queue)"
        Send-ChromePanel 'tray-left'
        $ok = Wait-ChromeUp
        $s = Get-ChromeSeen
        Assert-Console $id ($ok -and -not $s.Hidden -and $s.Shown -and (Get-ChromeTold 'queue-quiet') -ge 1) "tray left again: the panel shown (hidden $($s.Hidden)) and the column back beside it (queue-quiet x$(Get-ChromeTold 'queue-quiet'))"
        # the close of the bar goes to the host; the collapse takes the column, the expand returns it
        $p = $rig.Con
        $c0 = Get-ChromeTold 'close'
        Send-ChromePanel 'click close'
        $h0 = Get-ChromeTold 'queue-hide'
        Send-ChromePanel 'click fold'
        $ok2 = Wait-ChromeDown
        $s = Get-ChromeSeen
        Assert-Console $id ($ok2 -and (Get-ChromeTold 'close') -eq $c0 + 1 -and (Get-ChromeTold 'queue-hide') -eq $h0 + 1 -and (Test-ConsoleStopped $p 'back') -and $s.Collapsed -and $s.Shown -and $s.Queue) "close x$((Get-ChromeTold 'close') - $c0) went to the host; collapse: queue-hide x$((Get-ChromeTold 'queue-hide') - $h0), the console stopped (back), the panel collapsed $($s.Collapsed), shown $($s.Shown)"
        Send-ChromePanel 'click fold'
        $ok = Wait-ChromeUp
        Assert-Console $id ($ok -and -not (Get-ChromeSeen).Collapsed) 'expanded: the column is back beside it'
        # the folder picker over the console (held): a back waits for it, a show does not
        $p = $rig.Con
        $null = Wait-ConsoleFor { [int](Get-ConsoleText 'paints') -ge 1 } 8000
        Send-ConsoleDrive "click newin:$($script:CS.Data)"
        Send-ConsoleDrive "set folder $($script:CS.Data)"
        Send-ConsoleDrive 'dialog hold'
        Send-ConsoleDrive 'click browse'
        $held = Wait-ConsoleFor { (Get-ConsoleText 'dialog') -eq 'up held 0' } 4000
        $n0 = Get-ChromeLogCount 'console: line show'
        Send-ChromePanel 'hotkey console'
        $shown = Wait-ChromeRig { (Get-ChromeLogCount 'console: line show') -gt $n0 } 6000
        Send-ChromePanel 'hotkey main'
        $backHeld = Wait-ChromeRig { (Get-ChromeLogCount 'console: back held for the folder dialog') -ge 1 } 6000
        $dlg = Get-ConsoleText 'dialog'
        $s = Get-ChromeSeen
        Assert-Console $id ($ok -and $held -and $shown -and $backHeld -and -not $p.HasExited -and $dlg -eq 'up held 1' -and $s.Hidden) "the picker up: the console hotkey's show ran ($shown), the panel hotkey hid the panel ($($s.Hidden)) and its back is held for the picker ($backHeld, dialog '$dlg'), the console still up"
        Send-ConsoleDrive 'dialog cancel'
        $ok = Wait-ChromeDown $false
        $s = Get-ChromeSeen
        Assert-Console $id ($ok -and (Test-ConsoleStopped $p 'back') -and (Get-ConsoleLog) -match 'console: running a line held for the dialog' -and $s.Queue) "the picker closed: the held back ran, the console stopped (back), the queue still open ($($s.Queue))"
        # the form was open: kept, it would come back open and the column stand taller than this short panel
        Clear-ConsoleDraft
        Send-ChromePanel 'hotkey main'
        $ok = Wait-ChromeUp
        Assert-Console $id ($ok -and (Get-ChromeSeen).Shown) 'the panel shown again: the column is back beside it'
        Write-ConsoleHand $id 'the real tray icon click, the real Windows folder picker (a held seam stands in for it here) and Quit from the tray stay by hand; the close here is checked as the verb the host gets, which in the real host ends the console and the overlay'
    } finally { Stop-ChromeRig }
}

# @@TAIL
exit (Invoke-ConsoleScenarios -Name 'console-chrome' -Only $Only -List:$List -Exe $Exe)
