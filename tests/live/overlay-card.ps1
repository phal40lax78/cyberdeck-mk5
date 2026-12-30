<#
Headless stand-ins for the by-hand overlay-card steps: the hover
card, the quest tracker, the card's keys, the ask's picker and timer, the
dialog hub and the cut-off look, on a real chatq-overlay (cloaked, on a
sandbox data folder, tests/live/overlay-kit.ps1). The host is stood in by this
file: it writes overlay.json (the kit), answers the panel's `card <key>` with
data/card.json as the host words it, and reads the verbs the
panel sends from data/overlay-cmd.

Stands in for the steps of docs/testing-by-hand.md "Overlay card" (S53, the
hover card, among them), "The dialog hub", "The visor", "The ask's picker and its
keys" and "The ask's timer"; and of TESTING.md:
S33 item 17 (the unread dot) and S41 item 1 (the cut-off look).

Run:   powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\overlay-card.ps1 [-Only <id>[,<id>]] [-List] [-Exe <chatq-overlay.exe>]
       pwsh -File tests\live\overlay-card.ps1
-HoverSeconds N sets hover-card.4's rest (the step says a minute: 60).
The exe is the live target dir's (built first when older than the sources);
-Exe names another. Artifacts (sandboxes, PNG captures) stay under
data\live\overlay-card\ for a look.

Scenarios (ids):
  quest-tracker.1 character-picker-keys.1 ask-timer.1 card-hover.1 .. .3
  character-card-keys.1 .. .13  unread-dot.1  cutoff-card-hud.1  hover-card.1 .. .7

Stays by hand: how any of it looks (colour, blink and slide timing by eye);
the real pointer going onto the card (the drive's pointer is a point on a
row), the real mouse wheel, the real keyboard (the card's letters are
RegisterHotKey, which needs the tray the cloaked run leaves out), click-through
of layered windows, Alt+Tab and the real foreground, a real subscription limit.
Only the overlay this script starts is stopped. Exit code = the number of FAIL
lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe, [int]$HoverSeconds = 60)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')
$script:Exe = $Exe

# ---- this file's own natives and pixel counts --------------------------------

if (-not ('CardNative' -as [type])) {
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
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class CardNative {
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    // a message posted to a window (WM_CLOSE, WM_KEYDOWN, WM_ACTIVATE ...): never input
    public static bool Post(long h, uint m, long w, long l) { return PostMessage(new IntPtr(h), m, new IntPtr(w), new IntPtr(l)); }
    public static uint Dpi(long h) { return GetDpiForWindow(new IntPtr(h)); }
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint a, uint b, ref RECT r, uint c);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    // the primary monitor's work area in real pixels (the overlay's own): left, top, right, bottom.
    // Windows PowerShell 5.1 is DPI-unaware, so the call is made per-monitor aware or it returns the virtualized size.
    public static int[] WorkArea() {
        IntPtr old = IntPtr.Zero;
        try { old = SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) { }
        var r = new RECT(); SystemParametersInfo(0x30, 0, ref r, 0);
        if (old != IntPtr.Zero) SetThreadDpiAwarenessContext(old);
        return new int[] { r.L, r.T, r.R, r.B };
    }

    // pixels of the rect within tol (each channel) of the colour
    public static int Count(Bitmap b, int x, int y, int w, int h, int r, int g, int bl, int tol) {
        var rc = Rectangle.Intersect(new Rectangle(x, y, w, h), new Rectangle(0, 0, b.Width, b.Height));
        if (rc.Width <= 0 || rc.Height <= 0) return 0;
        var d = b.LockBits(rc, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        int n = 0;
        try {
            int stride = Math.Abs(d.Stride);
            var bytes = new byte[stride * rc.Height];
            Marshal.Copy(d.Scan0, bytes, 0, bytes.Length);
            for (int j = 0; j < rc.Height; j++)
                for (int i = 0; i < rc.Width; i++) {
                    int o = j * stride + i * 4;
                    if (Math.Abs(bytes[o + 2] - r) <= tol && Math.Abs(bytes[o + 1] - g) <= tol && Math.Abs(bytes[o] - bl) <= tol) n++;
                }
        } finally { b.UnlockBits(d); }
        return n;
    }
}
'@
}

$script:WM_CLOSE = 0x10; $script:WM_KEYDOWN = 0x100; $script:WM_KEYUP = 0x101; $script:WM_ACTIVATE = 0x6
$script:WS_EX_TRANSPARENT = 0x20L; $script:WS_EX_TOOLWINDOW = 0x80L; $script:WS_EX_NOACTIVATE = 0x08000000L
# the HUD card's colours (native/overlay/src/card.rs QUEST_*)
$script:Yellow = @(0xF8, 0xF8, 0x50); $script:Green = @(0x64, 0xFF, 0xB9); $script:Red = @(0xFF, 0x5D, 0x54)

# ---- the host's stand-ins ---------------------------------------------------------

function Get-CardNow { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }

function New-CardTodo { param([string]$Text, [string]$State) [ordered]@{ Text = $Text; State = $State } }

# a chat's card model as the host words it
function New-CardModel {
    param([string]$Project = 'alpha', [string]$Title = 'quest one', [string]$Label = 'NOW', [string]$Tone = 'busy',
        [string]$Tool, [string]$What = '', $Todos, $Turns, $Steps, [string]$Tasks, [int64]$From = 0, [string]$At = '')
    $m = [ordered]@{ Project = $Project; Title = $Title; Label = $Label; Tone = $Tone }
    if ($Tool) { $m.Tool = $Tool }
    $m.What = $What
    if ($From) { $m.From = $From }
    if ($At) { $m.At = $At }
    if ($Steps) { $m.Steps = @($Steps) }
    if ($Tasks) { $m.Tasks = $Tasks }
    if ($Todos) { $m.Todos = @($Todos) }
    if ($Turns) { $m.Turns = @($Turns) }
    $m
}

# data/card.json, the panel's `card <key>` answered
function Set-HostCard {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][string]$Key, [Parameter(Mandatory)]$Model)
    $o = [ordered]@{ key = $Key; at = (Get-CardNow); model = $Model }
    $f = Join-Path $Overlay.Data 'card.json'
    [IO.File]::WriteAllText("$f.tmp", (ConvertTo-Json $o -Depth 8 -Compress))
    for ($i = 0; $i -lt 5; $i++) {
        try { Move-Item -LiteralPath "$f.tmp" -Destination $f -Force -ErrorAction Stop; break } catch { Start-Sleep -Milliseconds 40 }
    }
}

# the verbs the panel sent the host, data/overlay-cmd without their timestamps
function Get-HostCmds {
    param([Parameter(Mandatory)]$Overlay, [switch]$NoCard)
    $f = Join-Path $Overlay.Data 'overlay-cmd'
    $t = Read-LiveFile $f
    if (-not $t) { return @() }
    $all = @($t -split "`r?`n" | Where-Object { $_ } | ForEach-Object { ($_ -replace '^\S+Z\s+', '') })
    if ($NoCard) { @($all | Where-Object { $_ -notmatch '^card ' }) } else { $all }
}

# sleeps -Ms with the snapshot (and, given a key and model, the card) kept fresh; with -Until
# returns the ui as soon as it says true, else $null at the end
function Wait-Card {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][int]$Ms, [string]$Key, $Model, [scriptblock]$Until)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $next = 0
    while ($t.ElapsedMilliseconds -lt $Ms) {
        if ($t.ElapsedMilliseconds -ge $next) {
            Write-LiveSnap $Overlay.Sandbox
            if ($Key -and $Model) { Set-HostCard $Overlay $Key $Model }
            $next = $t.ElapsedMilliseconds + 700
        }
        if ($Until) { $u = Get-LiveUi $Overlay; if ($u -and (& $Until $u)) { return $u } }
        Start-Sleep -Milliseconds 50
    }
    $null
}

# a started overlay on a fresh sandbox, in Character view (or Panel view), rows and header laid in
function New-CardRig {
    param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)]$Rows, $Header, $Config, $Ui, [switch]$Panel, [switch]$SceneSeam, [hashtable]$State, [hashtable]$Env)
    $sb = New-LiveSandbox $Name
    $wr = @{ Rows = @($Rows) }
    if ($Header) { $wr.Header = $Header }
    if ($Config) { $wr.Config = $Config }
    if ($Ui) { $wr.Ui = $Ui }
    Write-LiveSnap $sb @wr
    $so = @{ Sandbox = $sb; Exe = $script:Exe }
    if ($SceneSeam) { $so.SceneSeam = $true }
    if ($State) { $so.State = $State }
    if ($Env) { $so.Env = $Env }
    $ov = Start-LiveOverlay @so
    if (-not $Panel) {
        $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
        $u = Wait-LiveUi $ov { param($u) $u.drawn.hud } -Timeout 6000
        if (-not $u) { throw 'Character view did not come up' }
    }
    $ov
}

function New-CardUsage { param([string]$Provider = 'claude', [int]$Percent = 42, [bool]$Limited = $false, [string]$Severity = 'ok')
    $now = Get-CardNow
    [ordered]@{ provider = $Provider; status = 'ok'; stale = $false
        windows = @([ordered]@{ label = '5h'; percent = $Percent; limited = $Limited; severity = $Severity; resetsAt = ($now + 3600000) }) }
}

# the pointer rested on a row (the drive's `hover <key>`) until its card shows (-Until overrides)
function Enter-CardHover {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][string]$Key, $Model, [int]$Timeout = 9000, [scriptblock]$Until)
    $null = Send-LiveDrive $Overlay "hover $Key" -SettleMs 150
    if (-not $Until) { $Until = { param($u) $u.drawn.card -eq $Key }.GetNewClosure() }
    Wait-Card $Overlay $Timeout $Key $Model $Until
}

function Get-DrawnWindow {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][int]$Index)
    $u = Get-LiveUi $Overlay
    if (-not $u -or -not $u.drawn -or -not $u.drawn.pos) { return $null }
    $p = @($u.drawn.pos[$Index])
    @(Get-LiveWindows $Overlay -Visible | Where-Object { $_.X -eq $p[0] -and $_.Y -eq $p[1] -and $_.W -gt 0 }) | Select-Object -First 1
}

# PrintWindow of the window at drawn.pos[Index] to shots\<name>.png (a bitmap; the caller disposes), $null for none
function Grab-Drawn {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][int]$Index, [string]$Name)
    $w = Get-DrawnWindow $Overlay $Index
    if (-not $w) { return $null }
    $png = if ($Name) { Join-Path $Overlay.Sandbox.Shots "$Name.png" } else { $null }
    if ($png) { Save-LiveCapture $w.Hwnd $png } else { Save-LiveCapture $w.Hwnd }
}

# frames of a window every -EveryMs for -Ms; the host's card kept fresh. Returns the bitmaps
function Get-DrawnFrames {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][int]$Index, [Parameter(Mandatory)][int]$Ms, [int]$EveryMs = 60, [string]$Key, $Model)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $next = 0
    $out = New-Object System.Collections.ArrayList
    while ($t.ElapsedMilliseconds -lt $Ms) {
        if ($t.ElapsedMilliseconds -ge $next) {
            Write-LiveSnap $Overlay.Sandbox
            if ($Key -and $Model) { Set-HostCard $Overlay $Key $Model }
            $next = $t.ElapsedMilliseconds + 700
        }
        $bm = Grab-Drawn $Overlay $Index
        if ($bm) { $null = $out.Add($bm) }
        Start-Sleep -Milliseconds $EveryMs
    }
    ,$out.ToArray()
}

# how many neighbouring frames differ
function Get-FrameChanges {
    param($Frames, [int]$Tolerance = 8)
    $n = 0
    for ($i = 1; $i -lt $Frames.Count; $i++) { if ((Get-LiveDiff $Frames[$i - 1] $Frames[$i] -Tolerance $Tolerance).Count -gt 0) { $n++ } }
    $n
}

# waits on a condition, not a sleep: grabs the window until two frames in a row are the same picture (or -Ms runs out); $true when it settled
function Wait-DrawnSettled {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][int]$Index, [int]$Ms = 4000, [string]$Key, $Model)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $prev = $null; $same = $false
    while ($t.ElapsedMilliseconds -lt $Ms -and -not $same) {
        Write-LiveSnap $Overlay.Sandbox
        if ($Key -and $Model) { Set-HostCard $Overlay $Key $Model }
        $bm = Grab-Drawn $Overlay $Index
        if ($bm) {
            if ($prev -and (Get-LiveDiff $prev $bm -Tolerance 8).Count -eq 0) { $same = $true }
            if ($prev) { $prev.Dispose() }
            $prev = $bm
        }
        if (-not $same) { Start-Sleep -Milliseconds 150 }
    }
    if ($prev) { $prev.Dispose() }
    $same
}

# polls window Index (host card kept fresh) until its capture differs from -Base by a count that -Until accepts (or -Ms runs out);
# returns @{ Bitmap; Count } of the last capture (the caller disposes the bitmap), Count -1 when no window was grabbed
function Wait-DrawnDiff {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][int]$Index, [Parameter(Mandatory)]$Base, [Parameter(Mandatory)][scriptblock]$Until, [int]$Ms = 9000, [string]$Key, $Model)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $last = $null; $n = -1
    while ($true) {
        Write-LiveSnap $Overlay.Sandbox
        if ($Key -and $Model) { Set-HostCard $Overlay $Key $Model }
        $bm = Grab-Drawn $Overlay $Index
        if ($bm) {
            if ($last) { $last.Dispose() }
            $last = $bm
            $n = (Get-LiveDiff $Base $bm).Count
            if (& $Until $n) { break }
        }
        if ($t.ElapsedMilliseconds -ge $Ms) { break }
        Start-Sleep -Milliseconds 150
    }
    @{ Bitmap = $last; Count = $n }
}

function Remove-Frames { param($Frames) foreach ($f in @($Frames)) { if ($f) { $f.Dispose() } } }

function Get-ColorCount {
    param([Parameter(Mandatory)]$Bitmap, [Parameter(Mandatory)][int[]]$Rgb, [int]$Tolerance = 24)
    [CardNative]::Count($Bitmap, 0, 0, $Bitmap.Width, $Bitmap.Height, $Rgb[0], $Rgb[1], $Rgb[2], $Tolerance)
}

# the y of a card capture's first rule: the first row under the border where nearly every sample of the
# middle differs from the card's background; -1 for none
function Get-CardRuleRow {
    param([Parameter(Mandatory)]$Bitmap)
    $bg = $Bitmap.GetPixel([int]($Bitmap.Width * 0.6), [int]($Bitmap.Height / 2))
    foreach ($y in 6..([int]($Bitmap.Height / 3))) {
        $n = 0; $hit = 0
        for ($x = [int]($Bitmap.Width * 0.3); $x -lt $Bitmap.Width * 0.9; $x += 4) {
            $c = $Bitmap.GetPixel($x, $y)
            $n++
            if ([Math]::Abs($c.R - $bg.R) + [Math]::Abs($c.G - $bg.G) + [Math]::Abs($c.B - $bg.B) -gt 24) { $hit++ }
        }
        if ($hit -ge 0.95 * $n) { return $y }
    }
    -1
}

# unseen, foreground unmoved: the run's constants
function Test-CardUnseen {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][string]$Id, [int64]$Foreground)
    $wins = @(Get-LiveWindows $Overlay -Visible)
    $seen = @($wins | Where-Object { -not (Test-LiveWindowUnseen $_) })
    Check $Id ($wins.Count -gt 0 -and $seen.Count -eq 0) "every window of the overlay cloaked or off screen ($($wins.Count) windows, $($seen.Count) on screen)"
    if ($Foreground) { Check $Id ((Get-LiveForeground) -eq $Foreground) 'the foreground window is where it was' }
}

function Save-Frame { param($Bitmap, $Overlay, [string]$Name) if ($Bitmap) { $Bitmap.Save((Join-Path $Overlay.Sandbox.Shots "$Name.png"), [Drawing.Imaging.ImageFormat]::Png) } }

$sc = [ordered]@{}

# =====================================================================================
# The quest tracker on a live card (docs/testing-by-hand.md, "The quest tracker on a live card"; Character view).
$sc['quest-tracker.1'] = @{ What = 'hover a live chat with a todo list - yellow tracker; a finished todo blinks green and settles, the next slides in; the view switch and back; animations off: no blink'; Run = {
        $fg0 = Get-LiveForeground
        $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
        $A = New-CardModel -Project alpha -Title 'quest one' -Tool Bash -What 'build' -Todos @((New-CardTodo 'Reach the relay tower' 'doing'), (New-CardTodo 'Find the key' 'todo'))
        $B = New-CardModel -Project alpha -Title 'quest one' -Tool Bash -What 'build' -Todos @((New-CardTodo 'Reach the relay tower' 'done'), (New-CardTodo 'Find the key' 'doing'), (New-CardTodo 'Open the door' 'todo'))
        foreach ($mode in 'on', 'off') {
            $id = 'quest-tracker.1'
            $ov = New-CardRig "tracker-$mode" @($row) -Config @{ characterSize = 100; animations = $mode }
            $u = Enter-CardHover $ov $row.key $A
            Check $id ([bool]$u) "animations $mode : hover on the quest row brings its card (chip $($u.drawn.chip), card $($u.drawn.card))"
            if (-not $u) { $null = Stop-LiveOverlay $ov; continue }
            Wait-Card $ov 2500 $row.key $A | Out-Null
            $bm = Grab-Drawn $ov 4 "tracker-$mode-before"
            $y0 = Get-ColorCount $bm $script:Yellow
            Check $id ($y0 -gt 40) "animations $mode : the tracker is drawn in the yellow of a todo being done ($y0 pixels)"
            $bm.Dispose()
            # the todo finishes: the host's next answer carries it as done and a third row
            $frames = Get-DrawnFrames $ov 4 3600 70 $row.key $B
            $changes = Get-FrameChanges $frames
            $green = ($frames | ForEach-Object { Get-ColorCount $_ $script:Green } | Measure-Object -Maximum).Maximum
            $last = $frames.Count - 1
            Save-Frame $frames[$last] $ov "tracker-$mode-after"
            Check $id ($green -gt 40) "animations $mode : the finished todo is green ($green pixels at most)"
            # waits until two frames in a row match, not a fixed count of frames (the host's refresh can land in the last pair)
            $settled = Wait-DrawnSettled $ov 4 5000 $row.key $B
            Check $id $settled "animations $mode : it settles - two frames in a row are the same picture"
            if ($mode -eq 'on') {
                Check $id ($changes -ge 2) "animations on : the finished row blinks and the next slides in - $changes of $($frames.Count) frames moved"
            } else {
                Check $id ($changes -le 2) "animations off : the tracker is just there, no blink - $changes of $($frames.Count) frames moved (the host's answer taken, then still)"
            }
            Remove-Frames $frames
            if ($mode -eq 'on') {
                # Panel view and back: the tracker returns on the same chat
                $null = Send-LiveDrive $ov 'hover -' -SettleMs 300
                $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
                $u = Wait-LiveUi $ov { param($u) $u.drawn -and -not $u.drawn.hud } -Timeout 6000
                Check $id ([bool]$u) 'switched to Panel view'
                $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
                $u = Enter-CardHover $ov $row.key $B
                Check $id ([bool]$u) "back in Character view the quest's card comes again (card $($u.drawn.card))"
                Wait-Card $ov 2500 $row.key $B | Out-Null
                $bm = Grab-Drawn $ov 4 'tracker-back'
                $y1 = Get-ColorCount $bm $script:Yellow
                $g1 = Get-ColorCount $bm $script:Green
                Check $id ($y1 -gt 40 -and $g1 -gt 40) "back in Character view the tracker shows its rows again (yellow $y1, green $g1)"
                $bm.Dispose()
            }
            Test-CardUnseen $ov $id $fg0
            $null = Stop-LiveOverlay $ov
        }
        Hand 'quest-tracker.1' 'by eye: the 1 s blink and the slide from the right as they look; TASKS on the Panel view card needs the pointer on the card (covered: the_tracker_takes_the_titles_place_and_the_tasks_line); the Windows-wide animations flag itself (the run uses the overlay''s own Animations: off)'
    } }

# =====================================================================================
# The ask's picker and its timer (docs/testing-by-hand.md, "The ask's picker and
# its keys" and "The ask's timer").

function New-CardAsk {
    param([string[]]$Keys = @('k1'), [string]$Title = 'forge build', [int64]$DeadlineMs = 0)
    $now = Get-CardNow
    $a = [ordered]@{ count = @($Keys).Count; restart = 0; keys = @($Keys); titles = @($Title); left = @(); cause = 'limit'; resetsAt = ($now + 1800000); at = $now }
    if ($DeadlineMs) { $a.deadline = $DeadlineMs }
    $a
}

# a click on the box as its window hears it: activated by a click (WM_ACTIVATE, WA_CLICKACTIVE), then given the focus
# (WM_SETFOCUS) - messages posted to it, never the real mouse
function Click-CardBox { param([Parameter(Mandatory)][int64]$Hwnd) $null = [CardNative]::Post($Hwnd, $script:WM_ACTIVATE, 2, 0); $null = [CardNative]::Post($Hwnd, 0x7, 0, 0) }

# a key posted to a window as the keyboard's message: down and up (a message, not input). Preceded by the click's
# activation again, as a real click is just before its key. -NoClick: the key alone
function Send-CardKey {
    param([Parameter(Mandatory)][int64]$Hwnd, [Parameter(Mandatory)][int]$Vk, [Parameter(Mandatory)][int]$Scan, [bool]$Extended = $false, [switch]$NoClick)
    $ext = if ($Extended) { 0x01000000L } else { 0L }
    if (-not $NoClick) { $null = [CardNative]::Post($Hwnd, $script:WM_ACTIVATE, 2, 0); Start-Sleep -Milliseconds 30 }
    $null = [CardNative]::Post($Hwnd, $script:WM_KEYDOWN, $Vk, (0x00000001L -bor ([int64]$Scan -shl 16) -bor $ext))
    Start-Sleep -Milliseconds 80
    $null = [CardNative]::Post($Hwnd, $script:WM_KEYUP, $Vk, (0xC0000001L -bor ([int64]$Scan -shl 16) -bor $ext))
}

$sc['character-picker-keys.1'] = @{ What = 'the picker''s keys - box takes none until a click; 2/Up/Enter pick once; Alt+F4 does nothing; styles keep it off Alt+Tab and un-activatable with a line only'; Run = {
        $id = 'character-picker-keys.1'
        $fg0 = Get-LiveForeground
        $row = New-LiveRow -Title 'forge build' -Status cutoff -Project forge
        $hdr = @{ usage = @((New-CardUsage -Percent 100 -Limited $true -Severity 'limit')); ask = (New-CardAsk -Keys @('k1')) }
        $ov = New-CardRig 'picker' @($row) -Header $hdr -SceneSeam
        $u = Wait-Card $ov 8000 -Until { param($u) "$($u.drawn.say.key)".StartsWith('ask:') }
        Check $id ([bool]$u) "the ask is up in the box: key $($u.drawn.say.key), replies $(@($u.drawn.say.replies) -join ' / ')"
        if (-not $u) { $null = Stop-LiveOverlay $ov; return }
        Check $id ((@($u.drawn.say.replies) -join '|') -eq 'Continue 1|Leave them') 'the picker offers Continue and Leave them'
        $w = Get-DrawnWindow $ov 5
        Check $id ([bool]$w) 'the box has a window'
        $hwnd = $w.Hwnd
        # the box is off the taskbar and Alt+Tab (WS_EX_TOOLWINDOW) and, with a choice waiting, may be clicked active
        Check $id (($w.ExStyle -band $script:WS_EX_TOOLWINDOW) -ne 0) "the box keeps WS_EX_TOOLWINDOW: Alt+Tab never lists it (ex 0x$('{0:x}' -f $w.ExStyle))"
        Check $id (($w.ExStyle -band $script:WS_EX_NOACTIVATE) -eq 0) 'with a choice waiting the box may take a click (WS_EX_NOACTIVATE off)'
        # keys posted to the box before any click: none of them picks (Windows' hand-over is not a click)
        $before = @(Get-HostCmds $ov).Count
        Send-CardKey $hwnd 0x31 0x02 -NoClick
        Send-CardKey $hwnd 0x0D 0x1C -NoClick
        Wait-Card $ov 900 | Out-Null
        $u = Get-LiveUi $ov
        Check $id ((@(Get-HostCmds $ov).Count -eq $before) -and "$($u.drawn.say.key)".StartsWith('ask:')) 'the box not clicked: 1 and Enter pick nothing, the ask stays'
        # a click activates it (WM_ACTIVATE with WA_CLICKACTIVE, the message a click makes; Send-CardKey posts it): now the
        # keys are the box's. What a key chose shows in what Enter picks (a repaint of the cloaked box is no reliable read)
        Click-CardBox $hwnd
        Wait-Card $ov 1500 | Out-Null
        Send-CardKey $hwnd 0x32 0x03
        Wait-Card $ov 500 | Out-Null
        # Alt+F4 on the clicked box: the close is refused, the box stays and the panel runs
        $null = [CardNative]::Post($hwnd, $script:WM_CLOSE, 0, 0)
        Wait-Card $ov 800 | Out-Null
        $u = Get-LiveUi $ov
        Check $id ((-not $ov.Process.HasExited) -and "$($u.drawn.say.key)".StartsWith('ask:') -and [bool](Get-DrawnWindow $ov 5)) 'Alt+F4 (WM_CLOSE) on the clicked box: it stays, the panel runs on'
        Send-CardKey $hwnd 0x0D 0x1C
        $u = Wait-Card $ov 5000 -Until { param($u) -not "$($u.drawn.say.key)".StartsWith('ask:') }
        $cmds = @(Get-HostCmds $ov | Where-Object { $_ -like 'ask-*' })
        Check $id ([bool]$u -and $cmds.Count -eq 1 -and $cmds[0] -eq 'ask-leave k1') "clicked: 2 selected Leave them and Enter picked it, once - the box is cut and the host got exactly '$($cmds -join ' | ')'"
        # a fresh ask (other keys): 2 then Up goes back to Continue; another: Down goes on to Leave them
        $nextAsk = {
            param([string]$k)
            Write-LiveSnap $ov.Sandbox -Header @{ ask = (New-CardAsk -Keys @($k) -Title "chat $k") }
            $null = Wait-Card $ov 8000 -Until ({ param($u) "$($u.drawn.say.key)" -eq "ask:$k" }.GetNewClosure())
            Wait-Card $ov 3000 | Out-Null
            $h = (Get-DrawnWindow $ov 5).Hwnd
            Click-CardBox $h
            Wait-Card $ov 1500 | Out-Null
            $h
        }
        $hwnd = & $nextAsk 'k3'
        Send-CardKey $hwnd 0x32 0x03
        Wait-Card $ov 400 | Out-Null
        Send-CardKey $hwnd 0x26 0x48 $true
        Wait-Card $ov 400 | Out-Null
        Send-CardKey $hwnd 0x0D 0x1C
        Wait-Card $ov 1200 | Out-Null
        $cmds = @(Get-HostCmds $ov | Where-Object { $_ -like 'ask-*' })
        Check $id ($cmds.Count -eq 2 -and $cmds[1] -eq 'ask-go k3') "2, Up, Enter: Up went back to Continue ($($cmds -join ' | '))"
        $hwnd = & $nextAsk 'k4'
        Send-CardKey $hwnd 0x28 0x50 $true
        Send-CardKey $hwnd 0x0D 0x1C
        Wait-Card $ov 1200 | Out-Null
        $cmds = @(Get-HostCmds $ov | Where-Object { $_ -like 'ask-*' })
        Check $id ($cmds.Count -eq 3 -and $cmds[2] -eq 'ask-leave k4') "Down, Enter: Down went on to Leave them ($($cmds -join ' | '))"
        Wait-Card $ov 700 | Out-Null
        $w = Get-DrawnWindow $ov 5
        $ex = if ($w) { $w.ExStyle } else { -1 }
        Check $id ((-not $w) -or (($ex -band $script:WS_EX_NOACTIVATE) -ne 0)) 'with the box gone (or no choice), the window behind has the keyboard again: WS_EX_NOACTIVATE back'
        # a line with no choice: the box cannot be activated at all
        $null = Send-LiveScene $ov 'say {"name":"SKIPPY","text":"A line and no choice.","replies":[],"mood":"idle"}' -SettleMs 1500
        $w = $null
        $t = [Diagnostics.Stopwatch]::StartNew()
        while (-not $w -and $t.ElapsedMilliseconds -lt 5000) { Wait-Card $ov 200 | Out-Null; $w = Get-DrawnWindow $ov 5 }
        $u = Get-LiveUi $ov
        Check $id ("$($u.drawn.say.key)" -like 'scene*' -and [bool]$w) "a scene's line is up with no replies (key $($u.drawn.say.key))"
        if ($w) { Check $id (($w.ExStyle -band $script:WS_EX_NOACTIVATE) -ne 0) "with a line only the box cannot be activated: WS_EX_NOACTIVATE on (ex 0x$('{0:x}' -f $w.ExStyle))" }
        # the drive's pick: a fresh ask, say-pick 1 sends Leave them for its keys, once
        $null = Send-LiveScene $ov 'clear' -SettleMs 600
        $hdr2 = @{ ask = (New-CardAsk -Keys @('k2') -Title 'second chat') }
        Write-LiveSnap $ov.Sandbox -Header $hdr2
        $u = Wait-Card $ov 8000 -Until { param($u) "$($u.drawn.say.key)" -eq 'ask:k2' }
        Check $id ([bool]$u) 'a new ask (other keys) comes as a new box'
        $null = Send-LiveDrive $ov 'say-pick 1' -SettleMs 900
        $cmds = @(Get-HostCmds $ov | Where-Object { $_ -like 'ask-*' })
        Check $id ($cmds.Count -eq 4 -and $cmds[3] -eq 'ask-leave k2') "say-pick 1 sent Leave them for its keys once ($($cmds -join ' | '))"
        Check $id ((Get-LiveForeground) -eq $fg0) 'the foreground window never moved'
        Hand $id 'by hand: the real foreground after Alt+F4 of another window (Windows may hand the box the activation: keys_clicked keeps the picker closed to it) and the Alt+Tab list itself; a real click on the box''s text'
        $null = Stop-LiveOverlay $ov
    } }

$sc['ask-timer.1'] = @{ What = 'the ask''s timer - a cut-off ask with a deadline: the red timer drains to 0 and the box shows it; a click on Leave them cancels it (the host''s auto-continue and its log line stay Tier 0)'; Run = {
        $id = 'ask-timer.1'
        $row = New-LiveRow -Title 'forge build' -Status cutoff -Project forge
        $hdr = @{ usage = @((New-CardUsage -Percent 100 -Limited $true -Severity 'limit')) }
        $ov = New-CardRig 'timer' @($row) -Header $hdr -SceneSeam
        # the host's deadline of overlay.askAutoSeconds: here 14 s from now (the config's 20 is the host's to count)
        $deadline = (Get-CardNow) + 14000
        Write-LiveSnap $ov.Sandbox -Header @{ ask = (New-CardAsk -Keys @('k1') -DeadlineMs $deadline) }
        $u = Wait-Card $ov 8000 -Until { param($u) "$($u.drawn.say.key)" -eq 'ask:k1' }
        Check $id ([bool]$u) 'the cut-off ask is up in the box with a deadline'
        if (-not $u) { $null = Stop-LiveOverlay $ov; return }
        $red = @(); $stamps = @()
        $t = [Diagnostics.Stopwatch]::StartNew()
        while ((Get-CardNow) -lt $deadline - 800) {
            Wait-Card $ov 2200 | Out-Null
            $bm = Grab-Drawn $ov 5
            if ($bm) { $red += (Get-ColorCount $bm $script:Red 60); $stamps += [int]$t.ElapsedMilliseconds; $bm.Dispose() }
        }
        $bm = Grab-Drawn $ov 5 'timer-late'; if ($bm) { $bm.Dispose() }
        Check $id ($red.Count -ge 3) "the box was sampled while the timer ran ($($red.Count) frames: red pixels $($red -join ' / '))"
        $red = @($red | Select-Object -Skip 1)   # the first frame may still be the box coming in
        $mono = $true; for ($i = 1; $i -lt $red.Count; $i++) { if ($red[$i] -gt $red[$i - 1] + 8) { $mono = $false } }
        Check $id ($mono -and $red.Count -ge 3 -and $red[$red.Count - 1] -lt $red[0]) "the red timer only drains: $($red[0]) red pixels at the start, $($red[$red.Count - 1]) near the deadline"
        # the deadline passes: the box still shows the ask until the host answers (it stands in for no host here); nothing is sent by the panel itself
        Wait-Card $ov 1800 | Out-Null
        $cmds = @(Get-HostCmds $ov | Where-Object { $_ -like 'ask-*' })
        Check $id ($cmds.Count -eq 0) "the panel sends no answer of its own at the deadline - the host answers it ('ask: no answer in N s'): $($cmds.Count) ask verbs"
        # again, a click on Leave them: the answer goes once and the timer is gone with the box
        $null = Send-LiveScene $ov 'clear' -SettleMs 300
        Write-LiveSnap $ov.Sandbox -Header @{ ask = (New-CardAsk -Keys @('k2') -Title 'second chat' -DeadlineMs ((Get-CardNow) + 30000)) }
        $u = Wait-Card $ov 8000 -Until { param($u) "$($u.drawn.say.key)" -eq 'ask:k2' }
        Check $id ([bool]$u) 'a second ask with a deadline comes as a new box'
        Wait-Card $ov 1500 | Out-Null
        $null = Send-LiveDrive $ov 'say-pick 1' -SettleMs 900
        $cmds = @(Get-HostCmds $ov | Where-Object { $_ -like 'ask-*' })
        $u = Get-LiveUi $ov
        Check $id ($cmds.Count -eq 1 -and $cmds[0] -eq 'ask-leave k2' -and -not "$($u.drawn.say.key)".StartsWith('ask:')) "Leave them: sent once ($($cmds -join ' | ')) and the box with its timer is cut"
        Hand $id 'covered by Tier 0, not here: the host''s own half - the ask timer (collect/tests/asktimer.rs) counting overlay.askAutoSeconds, the one auto-continue at 0 and its overlay.log line ''ask: no answer in 20 s'' (tests/vectors overlay-snapshot, the reset-ask section); how much of the bar is left at a given time (hud::ask_timer, golden hud-say-choice-timer); the timer''s look by eye'
        $null = Stop-LiveOverlay $ov
    } }

# =====================================================================================
# The card's appear animation and its lifecycle on a hovered row (the drive's pointer is a point).

$sc['card-hover.1'] = @{ What = 'hover a chat''s row in Character view, then the gauge - each card comes and settles into one picture, and none is on screen before the pointer rests (run under the overlay''s animations on and then off, but the assertions are the same in both: that the setting changes the entrance is not asserted); the entrance (titles as the dialog''s line, the wipe) is HAND / Tier 0'; Run = {
        $id = 'card-hover.1'
        $fg0 = Get-LiveForeground
        $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
        $m = New-CardModel -Project alpha -Title 'quest one' -Tool Bash -What 'build the relay' -Turns @([ordered]@{ Who = 'YOU'; At = '10:00'; Text = 'build it' }, [ordered]@{ Who = 'CLAUDE'; At = '10:01'; Text = 'It builds.' })
        $hdr = @{ usage = @((New-CardUsage -Percent 42)) }
        foreach ($mode in 'on', 'off') {
            $ov = New-CardRig "hover-$mode" @($row) -Header $hdr -Config @{ characterSize = 100; animations = $mode }
            $w0 = Get-DrawnWindow $ov 4
            Check $id (-not $w0) "animations $mode : before the pointer rests there is no card window on screen"
            $null = Send-LiveDrive $ov "hover $($row.key)" -SettleMs 100
            $frames = Get-DrawnFrames $ov 4 3000 60 $row.key $m
            $u = Get-LiveUi $ov
            Check $id ("$($u.drawn.card)" -eq $row.key -and $frames.Count -ge 3) "animations $mode : resting on the row brings its card ($($frames.Count) frames of it, card $($u.drawn.card), chip $($u.drawn.chip))"
            $changes = Get-FrameChanges $frames
            $n = $frames.Count
            if ($frames.Count -ge 2) { Save-Frame $frames[$n - 1] $ov "hover-$mode-card" }
            # the entrance is a few frames at most and cannot be told from "no animation" by a sampler: only what holds in both modes is asserted - the card is there and settles; the entrance itself is HAND / Tier 0 below
            Check $id (Wait-DrawnSettled $ov 4 4000 $row.key $m) "animations $mode : the card settles into one picture ($changes of $n frames moved on the way in; the entrance itself is not asserted)"
            Remove-Frames $frames
            # the gauge: its card (the keys, ASK) comes at once, the badge and then the bars of the gauge on the stage
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 700
            $null = Send-LiveDrive $ov 'hover usage:claude' -SettleMs 100
            $frames = Get-DrawnFrames $ov 4 2500 60
            $u = Get-LiveUi $ov
            Check $id ("$($u.drawn.card)" -eq 'usage:claude' -and $frames.Count -ge 2) "animations $mode : resting on the gauge brings its card (card $($u.drawn.card), $($frames.Count) frames of it)"
            $gc = Get-FrameChanges $frames
            Check $id (Wait-DrawnSettled $ov 4 4000) "animations $mode : the gauge's card settles into one picture ($gc of $($frames.Count) frames moved on the way in; the entrance itself is not asserted)"
            if ($frames.Count) { Save-Frame $frames[$frames.Count - 1] $ov "hover-$mode-gauge-card" }
            Remove-Frames $frames
            Test-CardUnseen $ov $id $fg0
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'by eye: the titles coming in as the dialog''s line, the card wiping, the gauge badge then bars after about 0.8 s, with Windows'' own animations off (the run uses the overlay''s Animations: off); covered by Tier 0: the_short_cards_titles_play_the_dialogs_line, the_gauges_card_plays_the_line_then_the_entrance, the_cards_appear_plays_with_windows_animations_off_as_the_dialog_does'
    } }

$sc['card-hover.2'] = @{ What = 'rest on a chat''s row in Panel and in Character view - chip and card come, both gone when the pointer leaves, resting again shows the card at once; the card is open as it comes in both views, so the host is asked again every 2 s'; Run = {
        $id = 'card-hover.2'
        $fg0 = Get-LiveForeground
        $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
        $row2 = New-LiveRow -Title 'quest two' -Status idle -Project beta
        $m = New-CardModel -Project alpha -Title 'quest one' -Tool Bash -What 'build the relay'
        foreach ($view in 'panel', 'character') {
            $ov = if ($view -eq 'panel') { New-CardRig "lifecycle-$view" @($row, $row2) -Panel } else { New-CardRig "lifecycle-$view" @($row, $row2) }
            $null = Send-LiveDrive $ov "hover $($row.key)" -SettleMs 100
            $u = Wait-Card $ov 8000 $row.key $m -Until { param($u) $u.drawn.card -eq $row.key }
            Check $id ([bool]$u) "$view view : resting on a row brings its chip and its card (chip $($u.drawn.chip), card $($u.drawn.card), acts $($u.drawn.acts -join ','))"
            if ($u) {
                # the host is asked: a card in either view is open at once (App::card_tick) and asked again every 2 s
                $before = @(Get-HostCmds $ov | Where-Object { $_ -like "card $($row.key)*" }).Count
                Wait-Card $ov 6500 $row.key $m | Out-Null
                $asks = @(Get-HostCmds $ov | Where-Object { $_ -like "card $($row.key)*" }).Count
                Check $id ($asks -ge 3) "$view view : the open card asks again while it is open ($asks ask verbs in 6.5 s)"
            }
            # the pointer leaves: both gone
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 100
            $u = Wait-Card $ov 6000 -Until { param($u) -not $u.drawn.card -and -not $u.drawn.chip }
            Check $id ([bool]$u) "$view view : the pointer leaving takes the chip and the card away"
            # resting again: the short card comes at once (the host's answer is kept), not after a wait
            $t = [Diagnostics.Stopwatch]::StartNew()
            $null = Send-LiveDrive $ov "hover $($row.key)" -SettleMs 50
            $u = Wait-Card $ov 4000 $row.key $m -Until { param($u) $u.drawn.card -eq $row.key }
            Check $id ([bool]$u) "$view view : resting on the row again brings its card back (after $($t.ElapsedMilliseconds) ms)"
            Test-CardUnseen $ov $id $fg0
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'by hand: the pointer going onto the card (it expands, the head does not move) - the drive''s pointer is a point on a row, so the expanded card and its refresh are Tier 0 (chip.rs the_pointer_on_the_card_keeps_the_chip_and_leaving_both_hides_it, the_card_waits_half_a_second_and_a_return_keeps_it; app/pointer.rs the_card_is_asked_once_shut_and_again_only_while_open, a_panel_views_card_opens_at_once, the_titles_stay_put_when_the_card_opens); Windows'' animations flag'
    } }

# =====================================================================================
# The card's keys, the gauge's card, the dialog hub (Character view; the keys are the drive's `key key:<id>`).

# a rig with the usual cast: an idle chat, a working one (its delete is refused), two more idle ones; usage at 42 %
function New-KeysRig {
    param([string]$Name, [hashtable]$Config, [switch]$Panel, [switch]$SceneSeam)
    $cast = [ordered]@{
        idle  = (New-LiveRow -Title 'quest idle' -Status idle -Project alpha)
        busy  = (New-LiveRow -Title 'quest busy' -Status busy -Project beta -Prompt 'work')
        idle2 = (New-LiveRow -Title 'quest idle two' -Status idle -Project gamma)
        idle3 = (New-LiveRow -Title 'quest idle three' -Status idle -Project delta)
    }
    $cfg = @{ characterSize = 100 }
    if ($Config) { foreach ($k in $Config.Keys) { $cfg[$k] = $Config[$k] } }
    $a = @{ Name = $Name; Rows = @($cast.Values); Header = @{ usage = @((New-CardUsage -Percent 42)) }; Config = $cfg }
    if ($Panel) { $a.Panel = $true }
    if ($SceneSeam) { $a.SceneSeam = $true }
    $cast.ov = New-CardRig @a
    $cast
}

# the card model of one of the cast
function Get-CastModel {
    param($Row, [string]$Label = 'FINISHED', [string]$Tone = 'idle', [string]$Tool, [string]$What = '', $Turns, $Todos)
    $a = @{ Project = $Row.project; Title = $Row.title; Label = $Label; Tone = $Tone; What = $What }
    if ($Tool) { $a.Tool = $Tool }
    if ($Turns) { $a.Turns = $Turns }
    if ($Todos) { $a.Todos = $Todos }
    New-CardModel @a
}

# the pointer rests on the row until its card shows; the settled picture of the card window
function Show-CardOf {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][string]$Key, [Parameter(Mandatory)]$Model, [int]$SettleMs = 1400)
    $u = Enter-CardHover $Overlay $Key $Model
    if (-not $u) { return $null }
    Wait-Card $Overlay $SettleMs $Key $Model | Out-Null
    $u
}

# frames of the card window for -Ms after a drive line, then the settled one apart; returns @{ Frames; Settled }
function Get-KeyFrames {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][string]$Line, [Parameter(Mandatory)][string]$Key, [Parameter(Mandatory)]$Model, [int]$Ms = 700)
    $null = Send-LiveDrive $Overlay $Line -SettleMs 20
    $f = Get-DrawnFrames $Overlay 4 $Ms 30 $Key $Model
    Wait-Card $Overlay 900 $Key $Model | Out-Null
    @{ Frames = $f; Settled = (Grab-Drawn $Overlay 4) }
}

$sc['character-card-keys.1'] = @{ What = 'the dialog hub - click the character, walk all five rows, close by the drive''s routes, it opens with the lines muted (the real Esc and a click elsewhere stay by hand)'; Run = {
        $id = 'character-card-keys.1'
        $pack = Join-Path $script:LiveRoot 'data\skins\skippy'
        if (-not (Test-Path -LiteralPath (Join-Path $pack 'skin.json'))) {
            Hand $id "the Skippy pack is not at $pack (a private pack, installed by hand): the hub with five rows stays by hand; the default skin's three rows are covered by cargo dialog.rs / talk.rs"
            return
        }
        $row = New-LiveRow -Title 'quest one' -Status idle -Project alpha
        foreach ($mode in 'lines on', 'lines muted') {
            $muted = $mode -eq 'lines muted'
            $sb = New-LiveSandbox "hub-$($mode -replace ' ', '-')"
            Copy-LiveSkin $sb $pack
            Write-LiveSnap $sb -Rows @($row) -Header @{ usage = @((New-CardUsage -Percent 42)) } -Config @{ characterSize = 100; panelLines = $(if ($muted) { 'off' } else { 'on' }) }
            $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ skin = 'skippy' }
            $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
            $u = Wait-LiveUi $ov { param($u) $u.drawn.hud } -Timeout 6000
            Check $id ([bool]$u -and "$($u.drawn.skin)" -eq 'skippy') "$mode : Character view with Skippy worn (skin $($u.drawn.skin))"
            if (-not $u) { $null = Stop-LiveOverlay $ov; continue }
            $null = Send-LiveDrive $ov 'character-click' -SettleMs 300
            $u = Wait-Card $ov 6000 -Until { param($u) "$($u.drawn.say.key)".StartsWith('talk:') -and @($u.drawn.say.replies).Count -ge 5 }
            Check $id ([bool]$u) "$mode : a click on the character opens the hub with its five rows ($(@($u.drawn.say.replies) -join ' / '))"
            if (-not $u) { $null = Stop-LiveOverlay $ov; continue }
            $none = @(Get-HostCmds $ov -NoCard).Count
            Check $id ($none -eq 0) "$mode : the hub is the character's own - it sends the host nothing ($none verbs)"
            if (-not $muted) {
                for ($i = 0; $i -lt 5; $i++) {
                    $u0 = Get-LiveUi $ov
                    $key0 = "$($u0.drawn.say.key)"
                    if (-not $key0.StartsWith('talk:') -or @($u0.drawn.say.replies).Count -lt 5) {
                        $null = Send-LiveDrive $ov 'character-click' -SettleMs 300
                        $u0 = Wait-Card $ov 6000 -Until { param($u) "$($u.drawn.say.key)".StartsWith('talk:') -and @($u.drawn.say.replies).Count -ge 5 }
                        $key0 = "$($u0.drawn.say.key)"
                    }
                    $label = @($u0.drawn.say.replies)[$i]
                    $null = Send-LiveDrive $ov "say-pick $i" -SettleMs 300
                    $u1 = Wait-Card $ov 7000 -Until ({ param($u) "$($u.drawn.say.key)" -ne $key0 -or -not $u.drawn.talk }.GetNewClosure())
                    $now = Get-LiveUi $ov
                    Check $id ([bool]$u1) "row $($i + 1) '$label' ran: the box went on from $key0 to '$($now.drawn.say.key)' (talk node $($now.drawn.talk))"
                    $null = Send-LiveDrive $ov 'talk-close' -SettleMs 300
                }
            }
            # the close routes the drive has: another click on the character, and the talk-close line
            $null = Send-LiveDrive $ov 'talk-close' -SettleMs 300
            $null = Send-LiveDrive $ov 'character-click' -SettleMs 300
            $u = Wait-Card $ov 6000 -Until { param($u) "$($u.drawn.say.key)".StartsWith('talk:') }
            Check $id ([bool]$u) "$mode : the hub opens again"
            $null = Send-LiveDrive $ov 'character-click' -SettleMs 400
            $u = Get-LiveUi $ov
            Check $id (-not $u.drawn.talk) "$mode : a second click on the character closes it (talk $($u.drawn.talk))"
            $null = Send-LiveDrive $ov 'character-click' -SettleMs 300
            $null = Wait-Card $ov 4000 -Until { param($u) $u.drawn.talk }
            $null = Send-LiveDrive $ov 'talk-close' -SettleMs 400
            $u = Get-LiveUi $ov
            Check $id (-not $u.drawn.talk) "$mode : the close line (Esc or a click elsewhere, which the drive cannot make) closes it (talk $($u.drawn.talk))"
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'by hand: the real Esc and a real click elsewhere closing it (the drive''s pointer is a point: talk_poll reads the real keyboard and mouse, and sits out under the drive); how the rows and turns read; covered: dialog.rs and talk.rs tests incl. a_plain_click_on_the_character_talks_and_never_pokes, goldens hud-say-talk-*'
    } }

$sc['character-card-keys.2'] = @{ What = 'hover a quest row in Character view - the card is its box alone, no tooltip comes'; Run = {
        $id = 'character-card-keys.2'
        $c = New-KeysRig 'bare'
        $ov = $c.ov
        $m = Get-CastModel $c.idle
        $u = Show-CardOf $ov $c.idle.key $m 600
        Check $id ([bool]$u) "resting on a quest row brings its card (card $($u.drawn.card))"
        if (-not $u) { $null = Stop-LiveOverlay $ov; return }
        Check $id ($u.drawn.quests -contains $c.idle.key) 'the row is one of the quests on the quest window'
        Wait-Card $ov 2500 $c.idle.key $m | Out-Null
        $u = Get-LiveUi $ov
        Check $id ("$($u.drawn.card)" -eq $c.idle.key -and "$($u.drawn.tip)" -eq '') "after the tooltip's wait the card is still up and no tooltip came (tip '$($u.drawn.tip)')"
        $w = Get-DrawnWindow $ov 4
        $bm = Grab-Drawn $ov 4 'bare-card'
        $px = [CardNative]::Dpi($w.Hwnd) / 96.0
        $bare = Get-CardRuleRow $bm
        $bm.Dispose()
        $null = Stop-LiveOverlay $ov
        # no height tells the box alone from a whole card (both are as tall as the talk view), so look at
        # where the first rule is: a whole card (Panel view's) has its project and title over it
        $c2 = New-KeysRig 'whole' -Panel
        $u2 = Show-CardOf $c2.ov $c2.idle.key (Get-CastModel $c2.idle) 600
        $w2 = if ($u2) { Get-DrawnWindow $c2.ov 4 } else { $null }
        $bm2 = if ($w2) { Grab-Drawn $c2.ov 4 'whole-card' } else { $null }
        $whole = if ($bm2) { Get-CardRuleRow $bm2 } else { -1 }
        if ($bm2) { $bm2.Dispose() }
        Check $id ($bare -gt 0 -and $whole -gt 0 -and $bare -lt $whole - 25 * $px) "the card is its box alone: its first rule is $bare px down, the same chat's whole card has it $whole px down, under its project and title (scale $px)"
        Hand $id 'by eye: the card shows the box only (no project or title line); covered: a_quest_rows_card_is_its_box_alone, character_view_has_no_tooltips, a_quest_rows_card_opens_at_once, golden card-hud-usage'
        $null = Stop-LiveOverlay $c2.ov
    } }

$sc['character-card-keys.3'] = @{ What = 'the card''s keys do what the row menu and the bins do - OPEN, READ/UNREAD, ARCHIVE, DELETE; a refused DELETE on a working chat blinks and goes dim'; Run = {
        $id = 'character-card-keys.3'
        $c = New-KeysRig 'keys'
        $ov = $c.ov
        $fg0 = Get-LiveForeground
        $m = Get-CastModel $c.idle
        $null = Show-CardOf $ov $c.idle.key $m
        $before = Grab-Drawn $ov 4 'keys-before'
        Check $id ([bool]$before) 'the idle chat''s card is up with its keys'
        if (-not $before) { $null = Stop-LiveOverlay $ov; return }
        # READ / UNREAD: taken - the row menu's own verb, the key blinks and is lit again
        $r = Get-KeyFrames $ov 'key key:read' $c.idle.key $m
        $cmds = @(Get-HostCmds $ov -NoCard)
        Check $id ($cmds -contains "unread $($c.idle.key)") "UNREAD sent the row menu's verb 'unread <key>' ($($cmds -join ' | '))"
        Check $id ((Get-LiveDiff $before $r.Settled).Count -eq 0) 'the taken key is lit again after its blink (the picture is the one before)'
        Remove-Frames $r.Frames; $r.Settled.Dispose()
        # OPEN: the chat opens by the host's own open (here the stub: CHATQ_NOFRONT), the key is taken
        $null = Send-LiveDrive $ov 'key key:open' -SettleMs 1500
        $cmds2 = @(Get-HostCmds $ov -NoCard)
        Check $id ($cmds2.Count -gt $cmds.Count -and (@($cmds2 | Select-Object -Skip $cmds.Count) -match 'open')) "OPEN opened the chat: the host heard '$(@($cmds2 | Select-Object -Skip $cmds.Count) -join ' | ')'"
        # DELETE on the working chat: refused - nothing is sent, the key blinks and stays dim
        $mb = Get-CastModel $c.busy -Label NOW -Tone busy -Tool Bash -What 'build'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 700
        $null = Show-CardOf $ov $c.busy.key $mb
        $b0 = Grab-Drawn $ov 4 'keys-busy-before'
        $n0 = @(Get-HostCmds $ov -NoCard).Count
        $r = Get-KeyFrames $ov 'key key:delete' $c.busy.key $mb 900
        $dim = (Get-LiveDiff $b0 $r.Settled).Count
        Check $id (@(Get-HostCmds $ov -NoCard).Count -eq $n0) 'DELETE on a working chat sent nothing (the bin and the row menu refuse it too)'
        Check $id ($dim -gt 0) "...its key went dim after the blink ($dim pixels differ from the lit card)"
        Wait-Card $ov 1500 $c.busy.key $mb | Out-Null
        $again = Grab-Drawn $ov 4
        Check $id ((Get-LiveDiff $r.Settled $again).Count -eq 0) '...and it stays dim'
        $b0.Dispose(); $again.Dispose(); Remove-Frames $r.Frames; $r.Settled.Dispose()
        # DELETE on an idle chat: the bin's verb, the card goes after the key's blink, QUEST COMPLETE comes
        $m2 = Get-CastModel $c.idle2
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 700
        $null = Show-CardOf $ov $c.idle2.key $m2
        $null = Send-LiveDrive $ov 'key key:delete' -SettleMs 200
        $u = Wait-Card $ov 3000 -Until ({ param($u) @(Get-HostCmds $ov -NoCard) -contains "delete $($c.idle2.key)" }.GetNewClosure())
        Check $id ([bool]$u) "DELETE on an idle chat sent the bin's verb 'delete <key>' ($(@(Get-HostCmds $ov -NoCard) -join ' | '))"
        Wait-Card $ov 1500 | Out-Null
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.card -or "$($u.drawn.card)" -ne $c.idle2.key) 'the card went with the key''s blink'
        # ARCHIVE: its verb, and the QUEST FAILED banner takes the row's place
        $m3 = Get-CastModel $c.idle3
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 700
        $null = Show-CardOf $ov $c.idle3.key $m3
        $null = Send-LiveDrive $ov 'key key:archive' -SettleMs 200
        $u = Wait-Card $ov 3000 -Until ({ param($u) @(Get-HostCmds $ov -NoCard) -contains "archive $($c.idle3.key)" }.GetNewClosure())
        Check $id ([bool]$u) "ARCHIVE sent the row menu's verb 'archive <key>' ($(@(Get-HostCmds $ov -NoCard) -join ' | '))"
        $before.Dispose()
        Test-CardUnseen $ov $id $fg0
        Hand $id 'by hand: a click on the quest list landing on the window under it and a click on the card opening the chat (click-through of the layered quest window and a real click; covered: a_click_on_a_quest_rows_card_blinks_its_open_key_not_the_row, the_cards_keys_do_the_row_menus_and_the_bins, a_refused_key_blinks_three_times_and_goes_dim, golden card-keys)'
        $null = Stop-LiveOverlay $ov
    } }

$sc['character-card-keys.4'] = @{ What = 'a gauge''s card has an ASK key - the key and the drive''s gauge-click each send the host one refresh, the gauge window takes no pointer and the card goes and returns'; Run = {
        $id = 'character-card-keys.4'
        $c = New-KeysRig 'gauge-ask'
        $ov = $c.ov
        $null = Send-LiveDrive $ov 'hover usage:claude' -SettleMs 100
        $u = Wait-Card $ov 6000 -Until { param($u) $u.drawn.card -eq 'usage:claude' }
        Check $id ([bool]$u) "resting on the gauge brings its card (card $($u.drawn.card))"
        if (-not $u) { $null = Stop-LiveOverlay $ov; return }
        Wait-Card $ov 1200 | Out-Null
        $gw = Get-DrawnWindow $ov 6
        $quest = Get-DrawnWindow $ov 7
        # the gauge's and the quests' windows let the pointer through: WS_EX_TRANSPARENT
        Check $id ($gw -and (($gw.ExStyle -band $script:WS_EX_TRANSPARENT) -ne 0)) "the gauge window takes no pointer: WS_EX_TRANSPARENT (ex 0x$('{0:x}' -f $gw.ExStyle))"
        Check $id ($quest -and (($quest.ExStyle -band $script:WS_EX_TRANSPARENT) -ne 0)) "the quest window takes no pointer: WS_EX_TRANSPARENT (ex 0x$('{0:x}' -f $quest.ExStyle))"
        $n0 = @(Get-HostCmds $ov -NoCard | Where-Object { $_ -eq 'refresh' }).Count
        $seen = New-Object System.Collections.ArrayList
        $null = Send-LiveDrive $ov 'key key:ask' -SettleMs 20
        $t = [Diagnostics.Stopwatch]::StartNew()
        while ($t.ElapsedMilliseconds -lt 3500) { $x = Get-LiveUi $ov; $null = $seen.Add("$($x.drawn.card)"); Wait-Card $ov 100 | Out-Null }
        $n1 = @(Get-HostCmds $ov -NoCard | Where-Object { $_ -eq 'refresh' }).Count
        Check $id ($n1 - $n0 -eq 1) "the ASK key sent one refresh ($($n1 - $n0))"
        $vanished = $seen -contains ''
        $returned = $vanished -and ($seen[$seen.Count - 1] -eq 'usage:claude')
        Check $id ($seen[$seen.Count - 1] -eq 'usage:claude') "after the ask the gauge's card is up again (the card was $(if ($vanished) { 'gone and back' } else { 'there throughout' }); last $($seen[$seen.Count - 1]))"
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 600
        $null = Send-LiveDrive $ov 'gauge-click claude' -SettleMs 1500
        $n2 = @(Get-HostCmds $ov -NoCard | Where-Object { $_ -eq 'refresh' }).Count
        Check $id ($n2 - $n1 -eq 1) "the drive's gauge-click (the gauge's own click, now the key's) sent one more refresh ($($n2 - $n1))"
        Hand $id 'by hand: a real click on the gauge landing on the window under it (click-through of the layered window) and no pulse as the card vanishes and returns by eye; covered: a_gauges_card_has_an_ask_key_and_the_gauge_takes_no_click, goldens hud-gauges, card-hud-usage'
        $null = Stop-LiveOverlay $ov
    } }

$sc['character-card-keys.5'] = @{ What = 'the quick look near the lists - a gauge''s and a quest''s card come within an absolute ceiling of 2.5 s (not "no later than the version before": that baseline stays by hand) and the overlay at rest stays under 8 % of a core'; Run = {
        $id = 'character-card-keys.5'
        $c = New-KeysRig 'quick'
        $ov = $c.ov
        $m = Get-CastModel $c.idle
        $t = [Diagnostics.Stopwatch]::StartNew()
        $null = Send-LiveDrive $ov "hover $($c.idle.key)" -SettleMs 0
        $u = Wait-Card $ov 6000 $c.idle.key $m -Until ({ param($u) $u.drawn.card -eq $c.idle.key }.GetNewClosure())
        $tq = $t.ElapsedMilliseconds
        Check $id ([bool]$u -and $tq -lt 2500) "a quest's card came $tq ms after the pointer rested on it (the chip's own delay is 400 ms)"
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 700
        $t.Restart()
        $null = Send-LiveDrive $ov 'hover usage:claude' -SettleMs 0
        $u = Wait-Card $ov 6000 -Until { param($u) $u.drawn.card -eq 'usage:claude' }
        $tg = $t.ElapsedMilliseconds
        Check $id ([bool]$u -and $tg -lt 2500) "a gauge's card came $tg ms after the pointer rested on it"
        # at rest: no card, the pointer parked off - the process's CPU over a few seconds
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 1500
        $p = Get-Process -Id $ov.Pid
        $c0 = $p.TotalProcessorTime.TotalMilliseconds; $w0 = [Diagnostics.Stopwatch]::StartNew()
        Wait-Card $ov 6000 | Out-Null
        $p.Refresh()
        $cpu = ($p.TotalProcessorTime.TotalMilliseconds - $c0) / $w0.ElapsedMilliseconds * 100
        Check $id ($cpu -lt 8) ("the overlay at rest used {0:N1} % of a core over {1:N1} s (this run's snapshot writes included)" -f $cpu, ($w0.ElapsedMilliseconds / 1000))
        Hand $id 'by hand: Task Manager''s CPU against the baseline of the version before (a run here has no before); covered: the_hover_looks_quickly_only_near_the_lists, a_quick_tick_with_the_pointer_still_does_nothing, the_chip_check_copies_only_the_rows_under_the_pointer'
        $null = Stop-LiveOverlay $ov
    } }

$sc['character-card-keys.6'] = @{ What = 'a quest moved under its card - UNREAD then READ on the card, the card stays bare and in its place'; Run = {
        $id = 'character-card-keys.6'
        $c = New-KeysRig 'moved'
        $ov = $c.ov
        $m = Get-CastModel $c.idle
        $null = Show-CardOf $ov $c.idle.key $m
        # where the card sits against the quest window: the gap between them, and its height and top
        $stand = {
            $cw = Get-DrawnWindow $ov 4; $qw = Get-DrawnWindow $ov 7
            if (-not $cw -or -not $qw) { return $null }
            @{ Gap = [Math]::Min([Math]::Abs($cw.X + $cw.W - $qw.X), [Math]::Abs($cw.X - ($qw.X + $qw.W))); Y = $cw.Y; H = $cw.H; Text = "card $($cw.X),$($cw.Y) $($cw.W)x$($cw.H) beside quests $($qw.X),$($qw.Y) $($qw.W)x$($qw.H)" }
        }
        $s0 = & $stand
        Check $id ([bool]$s0) "the quest's card is up: $($s0.Text)"
        if (-not $s0) { $null = Stop-LiveOverlay $ov; return }
        $same = { param($a, $b) $a -and $b -and [Math]::Abs($a.Gap - $b.Gap) -le 2 -and [Math]::Abs($a.Y - $b.Y) -le 2 -and $a.H -eq $b.H }
        # UNREAD: the host takes it and the row comes back with its dot; the pointer is still on the quest
        $null = Send-LiveDrive $ov 'key key:read' -SettleMs 200
        $c.idle.unread = $true
        Write-LiveSnap $ov.Sandbox -Rows @($c.idle, $c.busy, $c.idle2, $c.idle3)
        Wait-Card $ov 1500 $c.idle.key $m | Out-Null
        $null = Send-LiveDrive $ov "hover $($c.idle.key)" -SettleMs 100
        $null = Wait-Card $ov 4000 $c.idle.key $m -Until ({ param($u) $u.drawn.card -eq $c.idle.key }.GetNewClosure())
        Wait-Card $ov 800 $c.idle.key $m | Out-Null
        $s1 = & $stand
        Check $id (& $same $s0 $s1) "after UNREAD the quest's card is bare and beside its quest as it was: $($s1.Text)"
        $cmds = @(Get-HostCmds $ov -NoCard)
        $null = Send-LiveDrive $ov 'key key:read' -SettleMs 200
        $c.idle.unread = $false
        Write-LiveSnap $ov.Sandbox -Rows @($c.idle, $c.busy, $c.idle2, $c.idle3)
        Wait-Card $ov 1500 $c.idle.key $m | Out-Null
        $null = Send-LiveDrive $ov "hover $($c.idle.key)" -SettleMs 100
        $null = Wait-Card $ov 4000 $c.idle.key $m -Until ({ param($u) $u.drawn.card -eq $c.idle.key }.GetNewClosure())
        Wait-Card $ov 800 $c.idle.key $m | Out-Null
        $s2 = & $stand
        $cmds2 = @(Get-HostCmds $ov -NoCard)
        Check $id ($cmds -contains "unread $($c.idle.key)" -and $cmds2 -contains "read $($c.idle.key)") "the key said UNREAD then READ to the host ($($cmds2 -join ' | '))"
        Check $id (& $same $s0 $s2) "after READ too it stays bare and beside its quest: $($s2.Text)"
        $null = Stop-LiveOverlay $ov
    } }

$sc['character-card-keys.7'] = @{ What = 'only the precondition of the letters is checked - the card is up with the pointer on its row and gone with it off (the letters are the keyboard''s only then); the R flip, the Z and X 0.8 s holds with their ring, F R Z X typing and Notepad''s WM_CHAR are HAND / Tier 0'; Run = {
        $id = 'character-card-keys.7'
        $c = New-KeysRig 'letters'
        $ov = $c.ov
        $m = Get-CastModel $c.idle
        $u = Show-CardOf $ov $c.idle.key $m 500
        Check $id ([bool]$u) 'the pointer on a quest brings its card: the card''s letters F R Z X are the keyboard''s now'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 100
        $u = Wait-Card $ov 6000 -Until { param($u) -not $u.drawn.card }
        Check $id ([bool]$u) 'the pointer off the row and card: the card is gone, so nothing of the keyboard is taken (card_letters_at needs the card up)'
        $w = Get-DrawnWindow $ov 4
        Check $id (-not $w) 'no card window stays on screen to hold the letters'
        Hand $id 'by hand: R flipping read, Z and X held under 0.8 s (the ring fills and empties, nothing done) and through (archived, deleted), by mouse and keyboard; F R Z X typing in an editor with the pointer off the card; Notepad keeping its keys while the card is up and the pointer elsewhere. The letters are RegisterHotKey on the tray (the cloaked run has none) and the drive skips the hold; covered: archive_and_delete_are_done_by_a_hold, the_card_keys_letters_are_the_keyboards, golden card-keys'
        $null = Stop-LiveOverlay $ov
    } }

$sc['character-card-keys.8'] = @{ What = 'UNREAD on a chat only a tab holds - R puts the dot on, R again takes it off; the dot''s own rules (a tab brought to front clears it) are the host''s and stay Tier 0'; Run = {
        $id = 'character-card-keys.8'
        $tabbed = New-LiveRow -Title 'tab chat' -Status idle -Project alpha -Extra @{ tab = $true }
        $other = New-LiveRow -Title 'other chat' -Status idle -Project beta
        $ov = New-CardRig 'tabdot' @($tabbed, $other) -Header @{ usage = @((New-CardUsage -Percent 42)) }
        $m = New-CardModel -Project alpha -Title 'tab chat' -Label FINISHED -Tone idle
        $null = Show-CardOf $ov $tabbed.key $m
        $qw = Get-DrawnWindow $ov 7
        $q0 = if ($qw) { Save-LiveCapture $qw.Hwnd (Join-Path $ov.Sandbox.Shots 'tabdot-0.png') } else { $null }
        $null = Send-LiveDrive $ov 'key key:read' -SettleMs 200
        Check $id (@(Get-HostCmds $ov -NoCard) -contains "unread $($tabbed.key)") "R on the tab-only chat's card asked the host to put the dot on ($(@(Get-HostCmds $ov -NoCard) -join ' | '))"
        # the host puts the dot on: the row's unread flag
        $tabbed.unread = $true
        Write-LiveSnap $ov.Sandbox -Rows @($tabbed, $other) -Counts ([ordered]@{ waiting = 0; needsInput = 0; busy = 0; running = 0; idle = 2; queued = 0; cutOff = 0; unread = 1; auto = 0 })
        Check $id ([bool]$q0) 'the quest window was captured before the dot'
        $r1 = if ($q0) { Wait-DrawnDiff $ov 7 $q0 { param($n) $n -gt 0 } 9000 $tabbed.key $m } else { @{ Bitmap = $null; Count = 0 } }
        $q1 = $r1.Bitmap
        if ($q1) { Save-Frame $q1 $ov 'tabdot-1' }
        $d1 = $r1.Count
        Check $id ($d1 -gt 0) "the dot shows on the quest ($d1 pixels of the quest window changed, waited on)"
        # R again: READ, the dot off
        $null = Send-LiveDrive $ov 'key key:read' -SettleMs 200
        Check $id (@(Get-HostCmds $ov -NoCard) -contains "read $($tabbed.key)") 'R again asked the host to take the dot off (read <key>)'
        $tabbed.unread = $false
        Write-LiveSnap $ov.Sandbox -Rows @($tabbed, $other) -Counts ([ordered]@{ waiting = 0; needsInput = 0; busy = 0; running = 0; idle = 2; queued = 0; cutOff = 0; unread = 0; auto = 0 })
        $lim = [math]::Floor($d1 / 4)
        $r2 = if ($q0 -and $d1 -gt 0) { Wait-DrawnDiff $ov 7 $q0 ({ param($n) $n -lt $lim }.GetNewClosure()) 9000 $tabbed.key $m } else { @{ Bitmap = $null; Count = -1 } }
        $q2 = $r2.Bitmap
        if ($q2) { Save-Frame $q2 $ov 'tabdot-2' }
        $d2 = $r2.Count
        Check $id ($d1 -gt 0 -and $d2 -ge 0 -and $d2 -lt $lim) "the dot is gone again: the quest window is the picture it was but for $d2 pixels (with it $d1; only judged once the dot showed)"
        foreach ($b in $q0, $q1, $q2) { if ($b) { $b.Dispose() } }
        Hand $id 'covered by Tier 0, not here: the host''s half - the dot staying put, a tab brought to the front clearing it (tests/vectors overlay-unread tab-only case; cargo an_unread_sets_a_tab_chats_dot, the_row_menu_greys_what_the_row_cannot_take)'
        $null = Stop-LiveOverlay $ov
    } }

$sc['character-card-keys.9'] = @{ What = 'ten turns on a chat''s card - the long talk''s card comes in both views; in Character view (the open card) it is a real card, taller than a titles-only one and no taller than the work area (Panel view: only that the card comes and is drawn, its size is HAND); the wheel, the newest turn at the foot and the scrollbar are HAND / Tier 0'; Run = {
        $id = 'character-card-keys.9'
        $row = New-LiveRow -Title 'long chat' -Status idle -Project alpha
        $turns = @(1..10 | ForEach-Object { [ordered]@{ Who = $(if ($_ % 2) { 'YOU' } else { 'CLAUDE' }); At = ('10:{0:00}' -f $_); Text = "Turn $_ of the long talk: " + ('words ' * 30) } })
        $m = New-CardModel -Project alpha -Title 'long chat' -Label FINISHED -Tone idle -Turns $turns
        foreach ($view in 'panel', 'character') {
            $ov = if ($view -eq 'panel') { New-CardRig "talk-$view" @($row) -Panel -Header @{ usage = @((New-CardUsage -Percent 42)) } } else { New-CardRig "talk-$view" @($row) -Header @{ usage = @((New-CardUsage -Percent 42)) } }
            $u = Show-CardOf $ov $row.key $m 1500
            Check $id ([bool]$u) "$view view : the long chat's card comes (card $($u.drawn.card))"
            $w = Get-DrawnWindow $ov 4
            if ($w) {
                $bm = Grab-Drawn $ov 4 "talk-$view"
                $waH = [CardNative]::WorkArea(); $waH = $waH[3] - $waH[1]
                if ($view -eq 'character') { Check $id ($w.H -gt 150 -and $w.H -le $waH) "character view : the open card is $($w.W) x $($w.H) px - a real card, no taller than the work area ($waH px) with ten turns" }
                else { Hand $id "panel view : the card is $($w.W) x $($w.H) px, the short one (titles only until the pointer is on it); its size cannot tell a long talk from a short one here, so by eye: the ten turns on the open card in Panel view" }
                Check $id (-not (Test-LiveBlank $bm)) "$view view : the card is drawn (not blank)"
                $bm.Dispose()
            } else { Check $id $false "$view view : the card has a window" }
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'by hand: the wheel scrolling older turns up and the newest back down with the card staying up, and a click on the card still opening the chat - the drive has no wheel and its pointer is a point on the row; covered: the_wheel_scrolls_the_cards_talk_within_its_ends, a_long_talk_opens_on_the_newest_and_scrolls_back, character_views_talk_scrolls_too, goldens card-chat-talk, card-hud-talk'
    } }

$sc['character-card-keys.10'] = @{ What = 'the hover card 25 % larger - the card window is CARD_ZOOM over the panel''s scale, grows with the HUD size in Character view, and its keys keep their old size'; Run = {
        $id = 'character-card-keys.10'
        $row = New-LiveRow -Title 'quest one' -Status idle -Project alpha
        $m = New-CardModel -Project alpha -Title 'quest one' -Label FINISHED -Tone idle
        # Panel view: the card is (CARD_WIDTH + CARD_TAIL) * zoom * the monitor's scale wide
        $ov = New-CardRig 'zoom-panel' @($row) -Panel -Header @{ usage = @((New-CardUsage -Percent 42)) }
        $u = Show-CardOf $ov $row.key $m 800
        $w = Get-DrawnWindow $ov 4
        Check $id ([bool]$w) 'Panel view: the card is up'
        if ($w) {
            $px = [CardNative]::Dpi($w.Hwnd) / 96.0
            $want = [Math]::Ceiling((280 + 7) * 1.25 * $px)
            Check $id ([Math]::Abs($w.W - $want) -le 3) "Panel view: the card is $($w.W) px wide: (280 + 7) x 1.25 x scale $px = $want"
            $bm = Grab-Drawn $ov 4 'zoom-panel'; $bm.Dispose()
        }
        $null = Stop-LiveOverlay $ov
        # Character view: the card follows the HUD size, and the keys strip under it is the unzoomed 34 px high
        $sizes = @{}
        foreach ($hud in 100, 200) {
            $ov = New-CardRig "zoom-char-$hud" @($row) -Header @{ usage = @((New-CardUsage -Percent 42)) } -Config @{ characterSize = 100; hudSize = $hud }
            $null = Send-LiveDrive $ov 'hover usage:claude' -SettleMs 100
            $u = Wait-Card $ov 6000 -Until { param($u) $u.drawn.card -eq 'usage:claude' }
            Wait-Card $ov 1000 | Out-Null
            $g = Get-DrawnWindow $ov 4
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 700
            $null = Show-CardOf $ov $row.key $m 800
            $q = Get-DrawnWindow $ov 4
            $sizes[$hud] = @{ Keys = $g; Card = $q }
            $null = Stop-LiveOverlay $ov
        }
        $k100 = $sizes[100].Keys; $k200 = $sizes[200].Keys
        if ($k100 -and $k200) {
            Check $id ([Math]::Abs($k200.H / [double]$k100.H - 2.0) -lt 0.15) "the gauge's keys strip follows the HUD size: $($k100.H) px high at 100, $($k200.H) at 200 (twice)"
        } else { Check $id $false "the keys strips came (100: $([bool]$k100), 200: $([bool]$k200))" }
        $c100 = $sizes[100].Card; $c200 = $sizes[200].Card
        if ($c100 -and $c200) { Check $id ($c200.W -gt $c100.W -and $c200.H -gt $c100.H) "a quest's card grows with the HUD size too: $($c100.W)x$($c100.H) at 100, $($c200.W)x$($c200.H) at 200" }
        else { Check $id $false "the quest cards came (100: $([bool]$c100), 200: $([bool]$c200))" }
        Hand $id 'by eye: the text sharp at the real display''s scale and the card beside its row, titles clear of the character, the keys clickable; covered: the_hud_size_scales_character_view_only, the_character_size_scales_the_stage_and_its_bar (pin CARD at CARD_ZOOM)'
    } }

$sc['character-card-keys.11'] = @{ What = 'the card''s keys blink when clicked - a taken key (R, ASK) blinks and stays lit, a refused one (X on a working chat) blinks and goes dim; the same with the animations on and off'; Run = {
        $id = 'character-card-keys.11'
        foreach ($mode in 'on', 'off') {
            $c = New-KeysRig "blink-$mode" -Config @{ animations = $mode }
            $ov = $c.ov
            $m = Get-CastModel $c.idle
            $null = Show-CardOf $ov $c.idle.key $m
            $b0 = Grab-Drawn $ov 4
            $r = Get-KeyFrames $ov 'key key:read' $c.idle.key $m 600
            $moved = Get-FrameChanges $r.Frames
            Check $id ((Get-LiveDiff $b0 $r.Settled).Count -eq 0) "animations $mode : R taken - the key is lit again afterwards ($moved of $($r.Frames.Count) frames moved while it blinked)"
            Check $id (@(Get-HostCmds $ov -NoCard) -contains "unread $($c.idle.key)") "animations $mode : R sent the host its verb"
            Remove-Frames $r.Frames; $r.Settled.Dispose(); $b0.Dispose()
            # F ASK on a gauge
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 700
            $null = Send-LiveDrive $ov 'hover usage:claude' -SettleMs 100
            $null = Wait-Card $ov 6000 -Until { param($u) $u.drawn.card -eq 'usage:claude' }
            Wait-Card $ov 1000 | Out-Null
            $n0 = @(Get-HostCmds $ov -NoCard | Where-Object { $_ -eq 'refresh' }).Count
            $null = Send-LiveDrive $ov 'key key:ask' -SettleMs 800
            Check $id (@(Get-HostCmds $ov -NoCard | Where-Object { $_ -eq 'refresh' }).Count -eq $n0 + 1) "animations $mode : F ASK on the gauge sent a refresh once"
            # X on the working chat: refused, dim
            $mb = Get-CastModel $c.busy -Label NOW -Tone busy -Tool Bash -What 'build'
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 700
            $null = Show-CardOf $ov $c.busy.key $mb
            $b1 = Grab-Drawn $ov 4
            $n1 = @(Get-HostCmds $ov -NoCard).Count
            $r = Get-KeyFrames $ov 'key key:delete' $c.busy.key $mb 700
            Check $id ((Get-LiveDiff $b1 $r.Settled).Count -gt 0 -and @(Get-HostCmds $ov -NoCard).Count -eq $n1) "animations $mode : X on a working chat is refused: nothing sent, the key is dim ($((Get-LiveDiff $b1 $r.Settled).Count) pixels off the lit card)"
            Remove-Frames $r.Frames; $r.Settled.Dispose(); $b1.Dispose()
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'by eye: the blink itself (three quick dips, 50 ms each, regardless of the Animations setting) - frames of it are too short to sample reliably; covered: a_taken_key_blinks_three_times_and_stays_lit, a_refused_key_blinks_three_times_and_goes_dim'
    } }

$sc['character-card-keys.12'] = @{ What = 'the OPEN key opens the chat once (the stubbed open, CHATQ_NOFRONT) and the quest window does not blink; OPEN''s own three blinks (too short to sample) and the held Z/X flow are HAND / Tier 0'; Run = {
        $id = 'character-card-keys.12'
        $c = New-KeysRig 'open-blink'
        $ov = $c.ov
        $m = Get-CastModel $c.idle
        $null = Show-CardOf $ov $c.idle.key $m
        $q0 = Grab-Drawn $ov 7
        $cmds0 = @(Get-HostCmds $ov -NoCard).Count
        $null = Send-LiveDrive $ov 'key key:open' -SettleMs 20
        $frames = Get-DrawnFrames $ov 7 1500 60 $c.idle.key $m
        $opened = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $cmds0)
        Check $id ($opened.Count -eq 1 -and $opened[0] -like "opened $($c.idle.key)*") "OPEN opened the chat once ($($opened -join ' | '))"
        $moved = Get-FrameChanges $frames
        Check $id ($moved -eq 0 -and (Get-LiveDiff $q0 $frames[$frames.Count - 1]).Count -eq 0) "the quest window did not blink: $moved of $($frames.Count) frames moved, and the last is the one before the click"
        $q0.Dispose(); Remove-Frames $frames
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.quests -contains $c.idle.key) 'the quest row is still on the list'
        Hand $id 'by hand: the real ~500 ms freeze of the open with VS Code and OPEN''s blink carried across it; the held Z ARCHIVE and X DELETE (ring fills, banner starts, key blinks, card goes) - the drive skips the hold; covered: a_stall_does_not_eat_a_keys_blink, a_click_on_a_quest_rows_card_blinks_its_open_key_not_the_row, card_goes_after_blink in the three hold tests'
        $null = Stop-LiveOverlay $ov
    } }

$sc['character-card-keys.13'] = @{ What = 'a gauge brings its keys alone - only the keys row beside it, no card; F asks usage; the F key''s release to other programs when the pointer leaves (the real keyboard stays by hand)'; Run = {
        $id = 'character-card-keys.13'
        $c = New-KeysRig 'keys-alone' -Config @{ hudSize = 150 }
        $ov = $c.ov
        $null = Send-LiveDrive $ov 'hover usage:claude' -SettleMs 100
        $u = Wait-Card $ov 6000 -Until { param($u) $u.drawn.card -eq 'usage:claude' }
        Check $id ([bool]$u) "the pointer on the gauge brings its card (card $($u.drawn.card))"
        Wait-Card $ov 1200 | Out-Null
        $w = Get-DrawnWindow $ov 4
        if ($w) {
            $px = [CardNative]::Dpi($w.Hwnd) / 96.0
            Check $id ($w.H -le [Math]::Ceiling(34 * $px) + 2) "only the keys row appears: the window is $($w.W) x $($w.H) px (KEYS_H 34 x scale $px = $([Math]::Ceiling(34 * $px)) high), no card above it"
            $bm = Grab-Drawn $ov 4 'keys-alone'; $bm.Dispose()
        } else { Check $id $false 'the keys row has a window' }
        $n0 = @(Get-HostCmds $ov -NoCard | Where-Object { $_ -eq 'refresh' }).Count
        $null = Send-LiveDrive $ov 'key key:ask' -SettleMs 600
        Check $id (@(Get-HostCmds $ov -NoCard | Where-Object { $_ -eq 'refresh' }).Count -eq $n0 + 1) 'F (the ASK key) with the pointer still on the card asked for usage once'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 100
        $u = Wait-Card $ov 6000 -Until { param($u) -not $u.drawn.card }
        Check $id ([bool]$u -and -not (Get-DrawnWindow $ov 4)) 'the pointer off: the keys row is gone, nothing holds the F key any more'
        Hand $id 'by hand: typing F in another program after leaving (a real F; the card''s letters are RegisterHotKey on the tray, which the cloaked run does not have); covered: a_gauges_card_has_an_ask_key_and_the_gauge_takes_no_click, golden for the keys-only card'
        $null = Stop-LiveOverlay $ov
    } }

# =====================================================================================
# S33 item 17: the unread dot. The host's half (foreground and open-tabs files) is Tier 0.
$sc['unread-dot.1'] = @{ What = 'the unread blue dot - a chat the host marks unread has its dot in the panel and a different quest in Character view, the dot goes when the host takes it back, and the card''s R key asks the host to mark it; the host''s foreground detection, the "1 new" tray tooltip and the chip are Tier 0'; Run = {
        $id = 'unread-dot.1'
        $a = New-LiveRow -Title 'read me' -Status idle -Project alpha
        $b = New-LiveRow -Title 'other chat' -Status idle -Project beta
        $au = New-LiveRow -Title 'read me' -Status idle -Project alpha -SessionId $a.sessionId -Since $a.since -Extra @{ unread = $true }
        $c0 = Get-LiveCounts @($a, $b)
        $c1 = Get-LiveCounts @($au, $b); $c1.unread = 1
        $ov = New-CardRig 'unread-panel' @($a, $b) -Panel
        Wait-LiveMs $ov 1200
        $p0 = Grab-Drawn $ov 0 'unread-none'
        Write-LiveSnap $ov.Sandbox -Rows @($au, $b) -Counts $c1
        Wait-LiveMs $ov 1500
        $p1 = Grab-Drawn $ov 0 'unread-dot'
        Check $id ($p0 -and $p1 -and (Get-LiveDiff $p0 $p1).Count -gt 0) "Panel view: the unread row is drawn differently - its dot ($((Get-LiveDiff $p0 $p1).Count) pixels)"
        Write-LiveSnap $ov.Sandbox -Rows @($a, $b) -Counts $c0
        Wait-LiveMs $ov 1500
        $p2 = Grab-Drawn $ov 0 'unread-taken-back'
        Check $id ($p2 -and (Get-LiveDiff $p1 $p2).Count -gt 0 -and (Get-LiveDiff $p0 $p2).Count -lt (Get-LiveDiff $p0 $p1).Count) "the host taking the dot back clears it ($((Get-LiveDiff $p0 $p2).Count) pixels off the first picture, against $((Get-LiveDiff $p0 $p1).Count) with the dot)"
        Remove-Frames @($p0, $p1, $p2)
        $null = Stop-LiveOverlay $ov
        # Character view: the unread quest is not the read one; R on its card asks the host to mark it
        $ov = New-CardRig 'unread-char' @($au, $b) -Header @{ usage = @((New-CardUsage -Percent 42)) }
        Write-LiveSnap $ov.Sandbox -Rows @($au, $b) -Counts $c1
        Wait-LiveMs $ov 1200
        $q1 = Grab-Drawn $ov 7 'unread-quests-dot'
        Write-LiveSnap $ov.Sandbox -Rows @($a, $b) -Counts $c0
        Wait-LiveMs $ov 1500
        $q0 = Grab-Drawn $ov 7 'unread-quests-none'
        Check $id ($q0 -and $q1 -and (Get-LiveDiff $q0 $q1).Count -gt 0) "Character view: the quest of an unread chat is drawn differently from a read one ($(if ($q0 -and $q1) { (Get-LiveDiff $q0 $q1).Count } else { 'no window' }) pixels)"
        Remove-Frames @($q0, $q1)
        $m = New-CardModel -Project alpha -Title 'read me' -Label FINISHED -Tone idle
        $null = Show-CardOf $ov $a.key $m
        $null = Send-LiveDrive $ov 'key key:read' -SettleMs 700
        Check $id (@(Get-HostCmds $ov -NoCard) -contains "unread $($a.key)") "R on a read chat's card asks the host to mark it unread ($(@(Get-HostCmds $ov -NoCard) -join ' | '))"
        $null = Stop-LiveOverlay $ov
        Hand $id 'by hand: the real dot after a prompt sent and another program brought front (the host''s foreground detection, VS Code''s open-tabs front true, terminal chats in Windows Terminal), the tray tooltip "1 new", the chip clearing, a restart clearing it, and the snapshot''s time under 250 ms in overlay.log; covered: native/overlay/collect/tests/unread.rs, the tooltip in clock.rs, tests/vectors overlay-snapshot'
    } }

# =====================================================================================
# S41 item 1: the cut-off look before the reset.
$sc['cutoff-card-hud.1'] = @{ What = 'before the reset - the gauge at 100 % drained and flagged with its reset time beside it, the cut-off row on the list, nothing asking; the text changes once the reset has passed and the bar fills with the percentage; the card''s own words (Panel view) and the tray tooltip stay Tier 0'; Run = {
        $id = 'cutoff-card-hud.1'
        $row = New-LiveRow -Title 'forge build' -Status cutoff -Project forge
        $idle = New-LiveRow -Title 'quiet' -Status idle -Project alpha
        $ov = New-CardRig 'cutoff' @($row, $idle) -Header @{ usage = @((New-CardUsage -Percent 42)) }
        Wait-LiveMs $ov 1200
        $g0 = Grab-Drawn $ov 6 'gauge-42'
        $r0 = if ($g0) { Get-ColorCount $g0 $script:Red 60 } else { 0 }
        # 100 %, limited: the health bar runs dry - the skull, FLAT, 0 % - and its reset time stays beside it
        $full = New-CardUsage -Percent 100 -Limited $true -Severity 'limit'
        Write-LiveSnap $ov.Sandbox -Header @{ usage = @($full) }
        Wait-LiveMs $ov 1500
        $g1 = Grab-Drawn $ov 6 'gauge-100'
        $r1 = if ($g1) { Get-ColorCount $g1 $script:Red 60 } else { 0 }
                # the flagged gauge's red is a flat bar plus a skull (it pulses), so its red count is not compared with the 42 % one: the whole picture must differ
        Check $id ($g0 -and $g1 -and (Get-LiveDiff $g0 $g1).Count -gt 500) "the gauge is drained and flagged: $((Get-LiveDiff $g0 $g1).Count) pixels differ from 42 % (red $r1 px against $r0 px, not compared)"
        $null = Send-LiveDrive $ov 'hover usage:claude' -SettleMs 100
        $u = Wait-Card $ov 6000 -Until { param($u) $u.drawn.card -eq 'usage:claude' }
        Wait-Card $ov 1200 | Out-Null
        $c1 = Grab-Drawn $ov 4 'card-100'
        Check $id ([bool]$u -and $c1 -and -not (Test-LiveBlank $c1)) 'hovering the gauge brings its keys (ASK)'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 700
        $ui = Get-LiveUi $ov
        $asks = @(Get-HostCmds $ov -NoCard | Where-Object { $_ -like 'ask-*' })
        Check $id (-not "$($ui.drawn.say.key)".StartsWith('ask:') -and $asks.Count -eq 0) "nothing asks while the window is shut (say $($ui.drawn.say.key), ask verbs $($asks.Count))"
        $q = Get-DrawnWindow $ov 7
        Check $id ([bool]$q) 'the cut-off row is on the quest list'
        # the reset passes: its time goes from beside the gauge
        $past = New-CardUsage -Percent 100 -Limited $true -Severity 'limit'
        $past.windows[0].resetsAt = (Get-CardNow) - 60000
        Write-LiveSnap $ov.Sandbox -Header @{ usage = @($past) }
        Wait-LiveMs $ov 1500
        $g3 = Grab-Drawn $ov 6 'gauge-reset-passed'
        Check $id ($g1 -and $g3 -and (Get-LiveDiff $g1 $g3).Count -gt 0) "once the reset time has passed the gauge's text changes ($(if ($g1 -and $g3) { (Get-LiveDiff $g1 $g3).Count } else { 'none' }) pixels)"
        # the percentage drops: the bar fills again
        Write-LiveSnap $ov.Sandbox -Header @{ usage = @((New-CardUsage -Percent 30)) }
        # the bar shows what is left, so 30 % used has more red than 42 % used. The drained gauge is no
        # measure: it pulses, and its red count moves several times over between two looks
        $g2 = $null; $r2 = 0
        $tm = [Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            Write-LiveSnap $ov.Sandbox
            if ($g2) { $g2.Dispose() }
            $g2 = Grab-Drawn $ov 6 'gauge-30'
            $r2 = if ($g2) { Get-ColorCount $g2 $script:Red 60 } else { 0 }
            if (($r2 -gt $r0 -and (Get-LiveDiff $g1 $g2).Count -gt 500) -or $tm.ElapsedMilliseconds -ge 9000) { break }
            Start-Sleep -Milliseconds 200
        }
        Check $id ($g2 -and $r2 -gt $r0 -and (Get-LiveDiff $g1 $g2).Count -gt 500) "the percentage dropping fills the bar again: $r2 red pixels at 30 % used, more than the $r0 at 42 %, and not the drained picture ($((Get-LiveDiff $g1 $g2).Count) pixels differ)"
        Remove-Frames @($g0, $g1, $g2, $g3, $c1)
        $null = Stop-LiveOverlay $ov
        Hand $id 'by eye: the red gauge, the magenta rows and the usage card''s rows (5h 100% and the reset mark with 13:00, in Panel view where the card is the open one) against the goldens; the tray tooltip - the run has no tray; a real subscription limit; covered: collect/tests/cutoff.rs, usage.rs, goldens card-hud-cutoff and card-usage-*, tests/sections/limits.ps1 and reset-ask.ps1, clock.rs tooltip tests'
    } }

# =====================================================================================
# S53: the hover card.
function New-HoverRows {
    $busy = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
    $r2 = New-LiveRow -Title 'quest two' -Status idle -Project beta
    $r3 = New-LiveRow -Title 'quest three' -Status idle -Project gamma
    @($r2, $r3, $busy)
}

$sc['hover-card.1'] = @{ What = 'rest on a working chat''s row in Panel view - the card beside the panel on the side with more room, level with the row, its clock counting, gone when the pointer leaves, never taking the keyboard; the real click through and typing stay by hand'; Run = {
        $id = 'hover-card.1'
        $fg0 = Get-LiveForeground
        $wa = [CardNative]::WorkArea()
        $rows = New-HoverRows
        $busy = $rows[2]
        $m = New-CardModel -Project alpha -Title 'quest one' -Label NOW -Tone busy -Tool Bash -What 'build the relay' -From ((Get-CardNow) - 20000)
        $places = [ordered]@{ left = @{ x = ($wa[0] + 20); y = ($wa[1] + 200) }; right = @{ x = ($wa[2] - 330); y = ($wa[1] + 200) } }
        foreach ($side in $places.Keys) {
            $ov = New-CardRig "side-$side" $rows -Panel -State $places[$side]
            $u = Enter-CardHover $ov $busy.key $m
            Check $id ([bool]$u) "panel at the $side : resting on the working row brings its card (card $($u.drawn.card))"
            Wait-Card $ov 800 $busy.key $m | Out-Null
            $p = Get-DrawnWindow $ov 0
            $c = Get-DrawnWindow $ov 4
            if ($p -and $c) {
                if ($side -eq 'left') { Check $id ($c.X -ge $p.X + $p.W - 12) "the card is right of the panel, the roomier side (card x $($c.X), panel $($p.X)..$($p.X + $p.W))" }
                else { Check $id ($c.X + $c.W -le $p.X + 12) "the card is left of the panel, the roomier side (card right edge $($c.X + $c.W), panel x $($p.X))" }
                Check $id ($c.Y -ge $p.Y - 60 -and $c.Y -le $p.Y + $p.H) "the card is level with the row, beside the panel (card y $($c.Y), panel $($p.Y)..$($p.Y + $p.H))"
                # the card carries a message box: WS_EX_NOACTIVATE is off while it shows, so a click in
                # the box can type there (win32::type_in). Coming up, it takes no front all the same
                Check $id (($c.ExStyle -band $script:WS_EX_NOACTIVATE) -eq 0) "the card with its message box may take a click there (ex 0x$('{0:x}' -f $c.ExStyle))"
                Check $id ((Get-LiveForeground) -ne $c.Hwnd) 'the card came up without taking the foreground (a typing window keeps its keys)'
                $f0 = Grab-Drawn $ov 4 "card-$side"
                if ($f0) { $f0.Dispose() }
            } else { Check $id $false "the panel and the card have windows (panel $([bool]$p), card $([bool]$c))" }
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 100
            $u = Wait-Card $ov 6000 -Until { param($u) -not $u.drawn.card }
            Check $id ([bool]$u) "the pointer leaving takes the card away"
            Test-CardUnseen $ov $id $fg0
            $null = Stop-LiveOverlay $ov
        }
        # the open card (Character view's is open at once) counts the call's clock
        $ov = New-CardRig 'clock' $rows
        $u = Show-CardOf $ov $busy.key $m 600
        $f0 = Grab-Drawn $ov 4 'clock-first'
        $null = Wait-Card $ov 2300 $busy.key $m
        $f1 = Grab-Drawn $ov 4 'clock-later'
        Check $id ([bool]$u -and $f0 -and $f1 -and (Get-LiveDiff $f0 $f1).Count -gt 0) "the open card's clock counts: its picture moved in 2.3 s ($(if ($f0 -and $f1) { (Get-LiveDiff $f0 $f1).Count } else { 'none' }) pixels)"
        Remove-Frames @($f0, $f1)
        $null = Stop-LiveOverlay $ov
        Hand $id 'by hand: in Panel view the short card is the row''s titles only - NOW and the call open it by the real pointer going onto the card (the drive''s pointer is a point on a row), so the clock above is Character view''s open card; a click through the card landing on the window under it, and typing in another window keeping its keys while the card is up (OS behaviour; the drive has no real pointer; a click outside the card''s message box is answered MA_NOACTIVATE); the look against goldens card-chat-right and card-chat-left-light (cargo test goldens); covered: collect/tests/card.rs'
    } }

$sc['hover-card.2'] = @{ What = 'a chat waiting to run Bash and one asking a question - proves only that the overlay draws each host model (label, tool, command) as its own picture (three cards drawn and told apart); what the words read (WAITS, the command, Asks, the question) is HAND / Tier 0'; Run = {
        $id = 'hover-card.2'
        $w = New-LiveRow -Title 'needs a go' -Status waiting -Project alpha
        $q = New-LiveRow -Title 'has a question' -Status 'needs-input' -Project beta
        $n = New-LiveRow -Title 'working' -Status busy -Project gamma -Prompt 'work'
        $ov = New-CardRig 'waits-asks' @($w, $q, $n)
        $mw = New-CardModel -Project alpha -Title 'needs a go' -Label WAITS -Tone waiting -Tool Bash -What 'npm run build'
        $mq = New-CardModel -Project beta -Title 'has a question' -Label WAITS -Tone waiting -Tool Asks -What 'Which colour should the tower be?'
        $mn = New-CardModel -Project gamma -Title 'working' -Label NOW -Tone busy -Tool Bash -What 'npm run build' -From ((Get-CardNow) - 20000)
        $pics = [ordered]@{}
        foreach ($t in @(@('waits', $w, $mw), @('asks', $q, $mq), @('now', $n, $mn))) {
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 600
            $u = Show-CardOf $ov $t[1].key $t[2]
            Check $id ([bool]$u) "$($t[0]) : the card comes"
            $pics[$t[0]] = Grab-Drawn $ov 4 "card-$($t[0])"
            Check $id ($pics[$t[0]] -and -not (Test-LiveBlank $pics[$t[0]])) "$($t[0]) : the card is drawn"
        }
        Check $id ($pics.waits -and $pics.asks -and (Get-LiveDiff $pics.waits $pics.asks).Count -gt 0) 'the Bash ask and the question are told apart'
        Check $id ($pics.waits -and $pics.now -and (Get-LiveDiff $pics.waits $pics.now).Count -gt 0) 'WAITS and NOW are told apart'
        Remove-Frames @($pics.Values)
        $null = Stop-LiveOverlay $ov
        Hand $id 'by eye: WAITS and the command spelt out, "Asks" and the question; the words are the host''s, covered by collect/tests/card.rs; golden card-hud-ask'
    } }

$sc['hover-card.3'] = @{ What = 'a finished chat and an Esc-stopped one - proves only that the two host models (FINISHED, STOPPED) are drawn as cards that differ; what the words and times read (YOU, CLAUDE, STOPPED) is HAND / Tier 0'; Run = {
        $id = 'hover-card.3'
        $f = New-LiveRow -Title 'all done' -Status idle -Project alpha
        $s = New-LiveRow -Title 'esc pressed' -Status idle -Project beta
        $ov = New-CardRig 'done-stopped' @($f, $s)
        $turns = @([ordered]@{ Who = 'YOU'; At = '10:02'; Text = 'build the relay' }, [ordered]@{ Who = 'CLAUDE'; At = '10:03'; Text = 'It builds, the relay is up.' })
        $mf = New-CardModel -Project alpha -Title 'all done' -Label FINISHED -Tone idle -At '10:03' -Turns $turns
        $ms = New-CardModel -Project beta -Title 'esc pressed' -Label STOPPED -Tone idle -At '10:04' -Turns $turns
        $pf = $null; $ps = $null
        foreach ($t in @(@('finished', $f, $mf), @('stopped', $s, $ms))) {
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 600
            $u = Show-CardOf $ov $t[1].key $t[2]
            Check $id ([bool]$u) "$($t[0]) : the card comes"
            $bm = Grab-Drawn $ov 4 "card-$($t[0])"
            Check $id ($bm -and -not (Test-LiveBlank $bm)) "$($t[0]) : the card is drawn ($(if ($bm) { "$($bm.Width) x $($bm.Height)" } else { 'no window' }))"
            if ($t[0] -eq 'finished') { $pf = $bm } else { $ps = $bm }
        }
        Check $id ($pf -and $ps -and (Get-LiveDiff $pf $ps).Count -gt 0) 'FINISHED and STOPPED are told apart'
        Remove-Frames @($pf, $ps)
        $null = Stop-LiveOverlay $ov
        Hand $id 'by eye: FINISHED with YOU and CLAUDE and their times, STOPPED for an Esc; the words and times are the host''s (collect/tests/card.rs, says.rs)'
    } }

$sc['hover-card.4'] = @{ What = 'rest on a working row for a minute (-HoverSeconds) - the card stays up, a reply that follows comes in, the clock goes on, overlay-panel.log has no card: line'; Run = {
        $id = 'hover-card.4'
        $rows = New-HoverRows
        $busy = $rows[2]
        $from = (Get-CardNow) - 20000
        $t1 = @([ordered]@{ Who = 'YOU'; At = '10:00'; Text = 'build it' })
        $m1 = New-CardModel -Project alpha -Title 'quest one' -Label NOW -Tone busy -Tool Bash -What 'build the relay' -From $from -Turns $t1
        $m2 = New-CardModel -Project alpha -Title 'quest one' -Label NOW -Tone busy -Tool Bash -What 'build the relay' -From $from -Turns ($t1 + @([ordered]@{ Who = 'CLAUDE'; At = '10:01'; Text = 'It builds. The relay is up and the tower is lit.' }))
        $ov = New-CardRig 'long-hover' $rows
        $u = Enter-CardHover $ov $busy.key $m1
        Check $id ([bool]$u) 'resting on the working row brings its card'
        $half = [int]($HoverSeconds * 500)
        Wait-Card $ov $half $busy.key $m1 | Out-Null
        $a = Grab-Drawn $ov 4 'long-first'
        $mid = Get-LiveUi $ov
        Wait-Card $ov ([int]($HoverSeconds * 1000) - $half) $busy.key $m2 | Out-Null
        $b = Grab-Drawn $ov 4 'long-last'
        $end = Get-LiveUi $ov
        Check $id ("$($mid.drawn.card)" -eq $busy.key -and "$($end.drawn.card)" -eq $busy.key) "the card stayed up for $HoverSeconds s (mid $($mid.drawn.card), end $($end.drawn.card))"
        Check $id ($a -and $b -and (Get-LiveDiff $a $b).Count -gt 0) "the reply and the clock came in while it rested ($(if ($a -and $b) { (Get-LiveDiff $a $b).Count } else { 'none' }) pixels)"
        Remove-Frames @($a, $b)
        $log = [string](Read-LiveFile $ov.LogFile)
        Check $id ($log -notmatch '(?m)\bcard:') 'overlay-panel.log has no card: line'
        Check $id (-not $ov.Process.HasExited) 'the overlay is still running'
        $null = Stop-LiveOverlay $ov
        Hand $id 'by eye: no stutter on the clock, the calls in time order among the bubbles with the state at the foot, and the reply following (needs a real transcript growing); covered: frame timing in tests/live/overlay-soak.ps1, collect/tests/card.rs'
    } }

$sc['hover-card.5'] = @{ What = 'the light look with the panel at the screen''s left and right edges and near its foot - the card on the roomier side, whole on screen, drawn; the bubble''s tail, seam and trim, and the other monitor scale, stay by hand and in the goldens'; Run = {
        $id = 'hover-card.5'
        $wa = [CardNative]::WorkArea()
        $rows = New-HoverRows
        $busy = $rows[2]
        $m = New-CardModel -Project alpha -Title 'quest one' -Label NOW -Tone busy -Tool Bash -What 'build the relay' -From ((Get-CardNow) - 20000)
        $places = [ordered]@{
            left  = @{ x = ($wa[0] + 20); y = ($wa[1] + 200) }
            right = @{ x = ($wa[2] - 330); y = ($wa[1] + 200) }
            foot  = @{ x = ($wa[0] + 400); y = ($wa[3] - 230) }
        }
        foreach ($name in $places.Keys) {
            $ov = New-CardRig "light-$name" $rows -Panel -State $places[$name] -Config @{ theme = 'light' }
            $u = Enter-CardHover $ov $busy.key $m
            Check $id ([bool]$u -and "$($u.drawn.look)" -eq 'light') "$name : the light look, the card comes (look $($u.drawn.look), card $($u.drawn.card))"
            Wait-Card $ov 900 $busy.key $m | Out-Null
            $p = Get-DrawnWindow $ov 0
            $c = Get-DrawnWindow $ov 4
            if ($p -and $c) {
                Check $id ($c.X -ge $wa[0] -and $c.X + $c.W -le $wa[2] -and $c.Y -ge $wa[1] -and $c.Y + $c.H -le $wa[3]) "$name : the card is whole on the screen (card $($c.X),$($c.Y) $($c.W) x $($c.H) in the work area $($wa -join ','))"
                if ($name -eq 'left') { Check $id ($c.X -ge $p.X + $p.W - 12) 'left edge: the card is on the right of the panel' }
                if ($name -eq 'right') { Check $id ($c.X + $c.W -le $p.X + 12) 'right edge: the card is on the left of the panel' }
                $bm = Grab-Drawn $ov 4 "light-$name"
                Check $id ($bm -and -not (Test-LiveBlank $bm)) "$name : the card is drawn (picture saved as light-$name.png)"
                if ($bm) { $bm.Dispose() }
            } else { Check $id $false "$name : the panel and the card have windows (panel $([bool]$p), card $([bool]$c))" }
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'by eye: the bubble''s tail pointing at the middle of its row, no seam between the tail and the body, the trim unbroken, and the other monitor scale; covered: goldens card-chat-left-light, card-chat-compact-right, card-usage-others-light (cargo test goldens)'
    } }

$sc['hover-card.6'] = @{ What = 'a chat whose foreground Agent runs a Bash call that asks - note what the row and the card say; no check exists (the transcript''s record shape is the host''s)'; Run = {
        $id = 'hover-card.6'
        Hand $id 'by hand, note-taking: with a chat whose foreground Agent runs a Bash call that asks, write down what the row and the card say; the overlay only draws the model the host writes (collect/src/card), and no Tier 0 check pins a subagent ask yet'
    } }

$sc['hover-card.7'] = @{ What = 'a run of calls folded to a chip on a busy chat''s card - in Panel and in Character view the card draws the chip (drawn.folds), the drive''s `key fold:<id>` opens the run out (drawn.open_runs, a different picture) and again folds it, and the chat is never opened (the host got no open verb); the real pointer click on the chip is HAND'; Run = {
        $id = 'hover-card.7'
        $first = 'toolu_fold1'
        $fold = "fold:$first"
        $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
        $row2 = New-LiveRow -Title 'quest two' -Status idle -Project beta
        $turns = @(
            [ordered]@{ Who = 'YOU'; At = '10:00'; Text = 'run the overlay tests, then fix what fails' },
            [ordered]@{ Who = 'CALL'; At = '10:01'; Tool = 'Bash'; Label = 'Run overlay tests'; What = 'cargo test'; Id = $first },
            [ordered]@{ Who = 'CALL'; At = '10:01'; Tool = 'Edit'; Label = 'Fix the fold'; What = 'card.rs'; Id = 'toolu_fold2' },
            [ordered]@{ Who = 'CALL'; At = '10:02'; Tool = 'Read'; Label = 'Read the log'; What = 'run.log'; Id = 'toolu_fold3' },
            [ordered]@{ Who = 'CLAUDE'; At = '10:03'; Text = 'The tests pass.' })
        $m = New-CardModel -Project alpha -Title 'quest one' -Label NOW -Tone busy -Tool Bash -What 'npm test' -At '10:03' -Turns $turns
        foreach ($view in 'panel', 'character') {
            $ov = if ($view -eq 'panel') { New-CardRig "fold-$view" @($row, $row2) -Panel } else { New-CardRig "fold-$view" @($row, $row2) }
            $null = Send-LiveDrive $ov "hover $($row.key)" -SettleMs 100
            $u = Wait-Card $ov 9000 $row.key $m -Until ({ param($u) $u.drawn.card -eq $row.key -and @($u.drawn.folds) -contains $fold }.GetNewClosure())
            Check $id ([bool]$u) "$view view : resting on the row brings a card with the run's chip (card $($u.drawn.card), folds $(@($u.drawn.folds) -join ','), open runs $(@($u.drawn.open_runs) -join ','))"
            if (-not $u) { $null = Stop-LiveOverlay $ov; continue }
            Check $id (@($u.drawn.open_runs).Count -eq 0) "$view view : the run is folded at first"
            Check $id (Wait-DrawnSettled $ov 4 4000 $row.key $m) "$view view : the folded card settles"
            $f0 = Grab-Drawn $ov 4 "fold-$view-folded"
            Check $id ($f0 -and -not (Test-LiveBlank $f0)) "$view view : the folded card is drawn (fold-$view-folded.png)"
            # the click on the chip, as the drive sends it
            $null = Send-LiveDrive $ov "key $fold" -SettleMs 100
            $u = Wait-Card $ov 6000 $row.key $m -Until ({ param($u) @($u.drawn.open_runs) -contains $first }.GetNewClosure())
            Check $id ([bool]$u) "$view view : the click on the chip opens the run out (open runs $(@($u.drawn.open_runs) -join ','))"
            # an open the panel starts itself writes no host verb until its child ends (App::open_row): drawn.opening says it at once
            Check $id ($u -and -not $u.drawn.opening) "$view view : the click opened no chat (drawn.opening $($u.drawn.opening))"
            Check $id (Wait-DrawnSettled $ov 4 4000 $row.key $m) "$view view : the opened card settles"
            $f1 = Grab-Drawn $ov 4 "fold-$view-opened"
            $diff = if ($f0 -and $f1) { (Get-LiveDiff $f0 $f1).Count } else { 0 }
            $sized = $f0 -and $f1 -and ($f0.Width -ne $f1.Width -or $f0.Height -ne $f1.Height)
            Check $id ($f1 -and ($diff -gt 100 -or $sized)) "$view view : the opened card is another picture than the folded one ($diff pixels differ; sizes $(if ($f0) { "$($f0.Width)x$($f0.Height)" }) -> $(if ($f1) { "$($f1.Width)x$($f1.Height)" }); fold-$view-opened.png)"
            $cmds = @(Get-HostCmds $ov -NoCard)
            Check $id (@($cmds | Where-Object { $_ -match '^open' }).Count -eq 0) "$view view : the host was sent no open verb for the chat (verbs besides card asks: $(if ($cmds.Count) { $cmds -join ' | ' } else { 'none' }))"
            Check $id ("$($u.drawn.card)" -eq $row.key) "$view view : the card is still the chat's"
            # and again: folded
            $null = Send-LiveDrive $ov "key $fold" -SettleMs 100
            $u = Wait-Card $ov 6000 $row.key $m -Until { param($u) @($u.drawn.open_runs).Count -eq 0 }
            Check $id ([bool]$u) "$view view : the second click folds the run again (open runs $(@($u.drawn.open_runs) -join ',' ))"
            Check $id (@($u.drawn.folds) -contains $fold) "$view view : the chip is still there"
            Check $id ($u -and -not $u.drawn.opening) "$view view : the second click opened no chat (drawn.opening $($u.drawn.opening))"
            $cmds = @(Get-HostCmds $ov -NoCard)
            Check $id (@($cmds | Where-Object { $_ -match '^open' }).Count -eq 0) "$view view : still no open verb after the second click"
            Remove-Frames @($f0, $f1)
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'by hand: the real pointer click on the chip (the drive''s key stands in for it: the hit, its press and let go over the chip, are Tier 0 - app/pointer.rs a_click_on_a_fold_chip_toggles_its_run_and_does_not_open_the_chat); and how the chip and the opened calls look (fold-<view>-folded.png and -opened.png under data\live\overlay-card)'
    } }

$sc['card-hover.3'] = @{ What = 'rest on Panel view''s usage gauge - its card is drawn as usage:claude and stays (sampled for 3 s, every sample the gauge''s card); before card::from_row and the gate in App::card_target it flashed up for one frame and went'; Run = {
        $id = 'card-hover.3'
        $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
        $hdr = @{ usage = @((New-CardUsage -Percent 42)) }
        $ov = New-CardRig 'gauge-panel' @($row) -Panel -Header $hdr
        $null = Send-LiveDrive $ov 'hover usage:claude' -SettleMs 100
        $u = Wait-Card $ov 8000 -Until { param($u) $u.drawn.card -eq 'usage:claude' }
        Check $id ([bool]$u) "panel view : resting on the usage gauge brings its card (chip $($u.drawn.chip), card $($u.drawn.card))"
        if ($u) {
            $seen = New-Object System.Collections.ArrayList
            $t = [Diagnostics.Stopwatch]::StartNew()
            $next = 0
            while ($t.ElapsedMilliseconds -lt 3200) {
                if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $ov.Sandbox; $next = $t.ElapsedMilliseconds + 700 }
                $x = Get-LiveUi $ov
                if ($x) { $null = $seen.Add("$($x.drawn.card)") }
                Start-Sleep -Milliseconds 40
            }
            $bad = @($seen | Where-Object { $_ -ne 'usage:claude' })
            Check $id ($seen.Count -ge 20 -and $bad.Count -eq 0) "panel view : the gauge's card stayed for 3.2 s ($($seen.Count) samples, $($bad.Count) of them not usage:claude: $(@($bad | Select-Object -Unique) -join ','))"
            $w = Get-DrawnWindow $ov 4
            Check $id ([bool]$w) 'panel view : the gauge card has a window on screen'
            $f = Grab-Drawn $ov 4 'gauge-panel-card'
            Check $id ($f -and -not (Test-LiveBlank $f)) 'panel view : the gauge''s card is drawn (gauge-panel-card.png)'
            if ($f) { $f.Dispose() }
        }
        $null = Stop-LiveOverlay $ov
        Hand $id 'by eye: the real pointer resting on the gauge, the card staying up without a flash (the drive''s pointer is a point; the gate is Tier 0 in app.rs and card::from_row)'
    } }

# =====================================================================================
exit (Invoke-LiveScenarios -Script 'overlay-card' -Scenarios $sc -Only $Only -List:$List)
