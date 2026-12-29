<#
The user-approved REAL-INPUT run of the overlay's by-hand steps: a real
chatq-overlay.exe on a sandbox data folder (tests/live/overlay-kit.ps1), SEEN
(not cloaked), with no drive (so it reads the real pointer, which the drive
would shadow), driven by the real mouse and keyboard through
tests/live/real-input-kit.ps1. The host is stood in by this file, as
overlay-card.ps1 does: it writes overlay.json, answers the panel's
`card <key>` with data\card.json and reads the verbs from data\overlay-cmd.

NOT part of check.ps1, never unattended: it moves the user's pointer and types.
Run it only with the user away from the PC and having said so; the kit stops
the whole run when the cursor is not where it left it ("user is back"). Never
run two at once (one mouse). Only the overlay this script starts is stopped;
the user's own live overlay is never touched, and the pointer never goes
within 70 px of its windows.

Run:   powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\overlay-real-input.ps1 [-Only <id>[,<id>]] [-List] [-Exe <chatq-overlay.exe>]
-HoverSeconds N sets card hover-card.4's rest (the step says a minute: 60).
Artifacts (sandboxes, PNG captures, screen copies) stay under
data\live\overlay-real-input\.

What it cannot see: with no drive the panel writes no `drawn` to
overlay-ui.json, so what is on screen is read from the overlay's windows
(Get-RealWins: size, place, ex-style), PrintWindow captures, screen copies,
data\overlay-cmd and the panel's log. The look (blink, slide, wipe) is for the
screen copies, read by eye.

A step whose keys are the global hotkeys of the user's own overlay (Ctrl+Alt+
Shift+D, the console hotkey) is skipped: the live overlay owns them.
#>
param([string[]]$Only, [switch]$List, [string]$Exe, [int]$HoverSeconds = 60)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'real-input-kit.ps1')
# the console's sandbox, process and drive readbacks (the console scenarios)
. (Join-Path $PSScriptRoot 'console-kit.ps1')
$script:Exe = $Exe

if (-not ('RealPix' -as [type])) {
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

public static class RealPix {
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
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    // a test window raised over every normal window but under the topmost overlay:
    // into the topmost band and straight out again lands it at the top of the normal band
    public static void AboveNormal(long h) {
        SetWindowPos(new IntPtr(h), new IntPtr(-1), 0, 0, 0, 0, 0x13);
        SetWindowPos(new IntPtr(h), new IntPtr(-2), 0, 0, 0, 0, 0x13);
    }
    [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr h, out uint key, out byte alpha, out uint flags);
    // LWA_ALPHA's byte of a window, -1 when it is not layered by alpha
    public static int Alpha(long h) {
        uint k, f; byte a;
        if (!GetLayeredWindowAttributes(new IntPtr(h), out k, out a, out f)) return -1;
        return (f & 2) != 0 ? a : -1;
    }
    // a test-made window (the director's console) moved and sized, not activated
    public static void Place(long h, int x, int y, int w, int ht) {
        SetWindowPos(new IntPtr(h), IntPtr.Zero, x, y, w, ht, 0x0014);
    }
}
'@
}

$script:WS_EX_TRANSPARENT = 0x20L; $script:WS_EX_TOOLWINDOW = 0x80L; $script:WS_EX_NOACTIVATE = 0x08000000L
# the HUD card's colours (native/overlay/src/card.rs QUEST_*)
$script:Yellow = @(0xF8, 0xF8, 0x50); $script:Green = @(0x64, 0xFF, 0xB9); $script:Red = @(0xFF, 0x5D, 0x54)
$script:RealRigs = New-Object System.Collections.ArrayList
$script:RealForms = New-Object System.Collections.ArrayList

# ---- the host's stand-ins (as tests/live/overlay-card.ps1 has them) ----------------

function Get-CardNow { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }

function New-CardTodo { param([string]$Text, [string]$State) [ordered]@{ Text = $Text; State = $State } }

function New-CardTurn { param([string]$Who, [string]$At, [string]$Text) [ordered]@{ Who = $Who; At = $At; Text = $Text } }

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

function New-CardUsage { param([string]$Provider = 'claude', [int]$Percent = 42, [bool]$Limited = $false, [string]$Severity = 'ok')
    $now = Get-CardNow
    [ordered]@{ provider = $Provider; status = 'ok'; stale = $false
        windows = @([ordered]@{ label = '5h'; percent = $Percent; limited = $Limited; severity = $Severity; resetsAt = ($now + 3600000) }) }
}

function Get-ColorCount {
    param([Parameter(Mandatory)]$Bitmap, [Parameter(Mandatory)][int[]]$Rgb, [int]$Tolerance = 24)
    [RealPix]::Count($Bitmap, 0, 0, $Bitmap.Width, $Bitmap.Height, $Rgb[0], $Rgb[1], $Rgb[2], $Tolerance)
}

# the cast of overlay-card.ps1's New-KeysRig: an idle chat, a working one, two more idle ones
function New-RealCast {
    [ordered]@{
        idle  = (New-LiveRow -Title 'quest idle' -Status idle -Project alpha)
        busy  = (New-LiveRow -Title 'quest busy' -Status busy -Project beta -Prompt 'work')
        idle2 = (New-LiveRow -Title 'quest idle two' -Status idle -Project gamma)
        idle3 = (New-LiveRow -Title 'quest idle three' -Status idle -Project delta)
    }
}

function Get-CastModel {
    param($Row, [string]$Label = 'FINISHED', [string]$Tone = 'idle', [string]$Tool, [string]$What = '', $Turns, $Todos)
    $a = @{ Project = $Row.project; Title = $Row.title; Label = $Label; Tone = $Tone; What = $What }
    if ($Tool) { $a.Tool = $Tool }
    if ($Turns) { $a.Turns = $Turns }
    if ($Todos) { $a.Todos = $Todos }
    New-CardModel @a
}

# ---- the real rig -------------------------------------------------------------

# A sandbox overlay SEEN, with no drive, at x,y: Panel view (-Panel) or Character view. Returns the kit's handle
# plus Base (the windows up when it settled) and Px (the monitor scale). The run's pids are the overlay's and
# this PowerShell's own (the test windows); the user's own overlay's windows are fenced off.
function New-RealRig {
    param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)]$Rows, $Header, [hashtable]$Config, [switch]$Panel, [switch]$Tray,
        [int]$X = 600, [int]$Y = 250, [hashtable]$Env, [int]$SettleMs = 5500, [switch]$SceneSeam, [hashtable]$State, [scriptblock]$Prep)
    $sb = New-LiveSandbox $Name
    if ($Prep) { & $Prep $sb }
    # none: a rig with a tray never takes the live overlay's next-chat chord
    $cfg = @{ characterSize = 100; nextHotkey = 'none' }
    if ($Config) { foreach ($k in $Config.Keys) { $cfg[$k] = $Config[$k] } }
    $wr = @{ Rows = @($Rows); Config = $cfg }
    if ($Header) { $wr.Header = $Header }
    Write-LiveSnap $sb @wr
    $st = @{ disguise = [bool]$Panel; x = $X; y = $Y }
    if ($State) { foreach ($k in $State.Keys) { $st[$k] = $State[$k] } }
    $so = @{ Sandbox = $sb; Exe = $script:Exe; State = $st; NoDrive = $true; Seen = $true }
    if ($Tray) { $so.Tray = $true }
    if ($Env) { $so.Env = $Env }
    if ($SceneSeam) { $so.SceneSeam = $true }
    $ov = Start-LiveOverlay @so
    Set-RealPids @($ov.Pid, $PID)
    $others = @(Get-Process -Name 'chatq-overlay' -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $ov.Pid } | ForEach-Object { $_.Id })
    Set-RealAvoid $others
    $script:RealShots = $sb.Shots
    # with no drive there is no `drawn`; the panel's log says `ui: shown`, which
    # took over 10 s on a loaded PC - a baseline taken before it holds no windows
    # and every window reads as new
    $null = Wait-LiveLog $ov.LogFile 'ui: shown' -Timeout 30000 -Overlay $ov
    Wait-RealMs $SettleMs $ov
    $w = @(Get-RealWins $ov)
    $ov | Add-Member -NotePropertyName Base -NotePropertyValue $w -Force
    $ov | Add-Member -NotePropertyName Px -NotePropertyValue $(if ($w.Count) { [RealIn]::Dpi($w[0].Hwnd) / 96.0 } else { 1.0 }) -Force
    $ov | Add-Member -NotePropertyName IsPanel -NotePropertyValue ([bool]$Panel) -Force
    $null = $script:RealRigs.Add($ov)
    $ov
}

function Stop-RealRig {
    param($Overlay)
    if ($Overlay) { $null = Stop-LiveOverlay $Overlay; $script:RealRigs.Remove($Overlay) }
}

function Remove-RealForms {
    foreach ($f in @($script:RealForms)) { try { $f.Close(); $f.Dispose() } catch { } }
    $script:RealForms.Clear()
}

# sleeps -Ms with the snapshot and (given a key and model) the host's card kept fresh; -Until is a scriptblock on the windows
# (Get-RealWins) and returns them as soon as it says true, else $null at the end
function Wait-RealCard {
    param([Parameter(Mandatory)]$Overlay, [Parameter(Mandatory)][int]$Ms, [string]$Key, $Model, [scriptblock]$Until, [scriptblock]$Tick)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $next = 0
    while ($t.ElapsedMilliseconds -lt $Ms) {
        if ($t.ElapsedMilliseconds -ge $next) {
            Write-LiveSnap $Overlay.Sandbox
            if ($Key -and $Model) { Set-HostCard $Overlay $Key $Model }
            $next = $t.ElapsedMilliseconds + 700
        }
        if ($Tick) { & $Tick }
        if ($Until) { $w = @(Get-RealWins $Overlay); if (& $Until $w) { return $w } }
        [Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 30
    }
    $null
}

# windows up now that were not in the rig's baseline (by place and size)
function Get-RealNew {
    param([Parameter(Mandatory)]$Overlay, $Wins)
    if ($null -eq $Wins) { $Wins = @(Get-RealWins $Overlay) }
    $base = @($Overlay.Base | ForEach-Object { "$($_.X),$($_.Y),$($_.W),$($_.H)" })
    @($Wins | Where-Object { $base -notcontains "$($_.X),$($_.Y),$($_.W),$($_.H)" })
}

# the card window: the biggest new window (the chip is a small one)
function Get-RealCardWin {
    param([Parameter(Mandatory)]$Overlay, $Wins, [int]$MinH = 60)
    @(Get-RealNew $Overlay $Wins | Where-Object { $_.H -ge $MinH } | Sort-Object { $_.W * $_.H } -Descending) | Select-Object -First 1
}

function Save-RealWin {
    param([Parameter(Mandatory)]$Overlay, $Win, [Parameter(Mandatory)][string]$Name)
    if (-not $Win) { return $null }
    $bm = Save-LiveCapture $Win.Hwnd (Join-Path $Overlay.Sandbox.Shots "$Name.png")
    $bm
}

# a test-made window (a borderless WinForms form with a text box) at x,y,w,h: counts the clicks and holds the typed text
function New-RealForm {
    param([Parameter(Mandatory)][int[]]$Rect, [string]$Title = 'real-input target')
    $f = New-Object Windows.Forms.Form
    $f.Text = $Title
    $f.FormBorderStyle = 'None'
    $f.StartPosition = 'Manual'
    $f.ShowInTaskbar = $false
    $f.BackColor = [Drawing.Color]::FromArgb(40, 90, 160)
    $f.Bounds = [Drawing.Rectangle]::new($Rect[0], $Rect[1], $Rect[2], $Rect[3])
    $f.Tag = [pscustomobject]@{ Downs = 0; Ups = 0; Where = New-Object System.Collections.ArrayList }
    $tb = New-Object Windows.Forms.TextBox
    $tb.Multiline = $true
    $tb.Dock = 'Fill'
    $tb.Name = 'typed'
    # an empty context menu: a real right-click on the box would else run its own menu's modal loop on this thread
    $tb.ContextMenu = New-Object Windows.Forms.ContextMenu
    $f.Controls.Add($tb)
    $log = $f.Tag
    $down = { param($s, $e) $log.Downs++; $null = $log.Where.Add("$($e.X),$($e.Y)") }.GetNewClosure()
    $f.Add_MouseDown($down)
    $tb.Add_MouseDown($down)
    $f.Show()
    [RealPix]::AboveNormal($f.Handle.ToInt64())
    $null = $script:RealForms.Add($f)
    $f.Bounds = [Drawing.Rectangle]::new($Rect[0], $Rect[1], $Rect[2], $Rect[3])
    Wait-RealMs 200
    $f
}

function Get-RealFormText { param($Form) $Form.Controls['typed'].Text }

# ---- the scenario runner's guard -------------------------------------------------

# true (and a HAND line) when the user came back earlier in the run; else the cursor's start is noted
function Test-RealSkip {
    param([string]$Id)
    if ($script:RealStopped) { Hand $Id 'skipped: user is back'; return $true }
    Save-RealStart
    $false
}

function Stop-RealAll {
    Remove-RealForms
    foreach ($ov in @($script:RealRigs)) { try { $null = Stop-LiveOverlay $ov -WaitMs 3000 } catch { } }
    $script:RealRigs.Clear()
    Restore-RealPointer
}

function Finish-Real {
    Remove-RealForms
    foreach ($ov in @($script:RealRigs)) { try { $null = Stop-LiveOverlay $ov -WaitMs 3000 } catch { } }
    $script:RealRigs.Clear()
    Restore-RealPointer
}

function Show-RealWins {
    param($Overlay, [string]$Tag)
    foreach ($w in @(Get-RealWins $Overlay)) { Write-Host ("  [{0}] {1}" -f $Tag, (Format-LiveWindow $w)) }
}

# Panel view: the centre of row n (0 based) of the panel at the rig's x,y - the rows are 33 x 25 px apart per scale unit (read off a screen copy)
function Get-RealPanelRow {
    param([Parameter(Mandatory)]$Overlay, [int]$Index = 0, [int]$X = 600, [int]$Y = 250)
    $px = $Overlay.Px
    @([int][Math]::Round($X + 48 * $px), [int][Math]::Round($Y + (38 + 32 * $Index) * $px))
}

# Character view's windows told apart by where they stand (the drive's drawn.pos is not written without a drive):
# Gauge top left, Quests top right, Say at the foot, Stage the big one
function Get-RealHud {
    param([Parameter(Mandatory)]$Overlay)
    # by place, not size: with four rows the quest list outgrows the stage
    $b = @($Overlay.Base)
    $quests = @($b | Sort-Object { $_.X + $_.W } -Descending | Select-Object -First 1)[0]
    $gauge = @($b | Where-Object { $_.Y -lt 200 -and $_.Hwnd -ne $quests.Hwnd } | Sort-Object X | Select-Object -First 1)[0]
    $rest = @($b | Where-Object { $_.Hwnd -ne $quests.Hwnd -and $_.Hwnd -ne $gauge.Hwnd })
    [pscustomobject]@{
        Stage = @($rest | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1)[0]
        Quests = $quests
        Gauge = $gauge
        Say = @($rest | Sort-Object Y -Descending | Select-Object -First 1)[0]
    }
}

# Character view: the point on quest row n (0 based) - the title line of the row in the quests window
function Get-RealQuestRow {
    param([Parameter(Mandatory)]$Overlay, [int]$Index = 0)
    $q = (Get-RealHud $Overlay).Quests
    $px = $Overlay.Px
    # read off layout.1's capture of the four-row cast: titles 83.5 units apart from 64, their text from 70
    @([int]($q.X + 112 * $px), [int]($q.Y + (64 + 83.5 * $Index) * $px))
}

$sc = [ordered]@{}

# ===== the scenarios =================================================================

$sc['card-hover.2'] = @{ What = 'card-hover.2 (S53): the real pointer rests on a Panel view row (the chip and the short card come), slides onto the card (it expands, the chip stays), leaves (both go)'; Run = {
        $id = 'card-hover.2'
        if (Test-RealSkip $id) { return }
        try {
            $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
            $row2 = New-LiveRow -Title 'quest two' -Status idle -Project beta
            $m = New-CardModel -Project alpha -Title 'quest one' -Tool Bash -What 'build the relay'
            $ov = New-RealRig 'card-hover-2' @($row, $row2) -Panel -X 600 -Y 250
            $head0 = $ov.Base | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            $p = Get-RealPanelRow $ov 0 600 250
            Move-RealPointer 300 600 -Overlay $ov
            Check $id (@(Get-RealNew $ov).Count -eq 0) 'the pointer far off the panel: no chip, no card'
            Move-RealPointer $p[0] $p[1] -Overlay $ov
            $t = [Diagnostics.Stopwatch]::StartNew()
            $w = Wait-RealCard $ov 9000 $row.key $m -Until { param($w) $null -ne (Get-RealCardWin $ov $w 200) }
            $ms = $t.ElapsedMilliseconds
            Check $id ([bool]$w) "a real pointer resting on the row brings the short card after $ms ms (windows: $(@(Get-RealNew $ov $w | ForEach-Object { "$($_.W)x$($_.H)" }) -join ', '))"
            if (-not $w) { return }
            Wait-RealCard $ov 1800 $row.key $m | Out-Null
            $card = Get-RealCardWin $ov $null 200
            $chip = @(Get-RealNew $ov | Where-Object { $_.H -lt 60 -and $_.Hwnd -ne $card.Hwnd }) | Select-Object -First 1
            Check $id ([bool]$chip) 'the chip (a small ring on the row) is up'
            $null = Save-RealScreen @(300, 150, 1000, 600) 'short'
            $b0 = Save-RealWin $ov $card 'card-short'
            $v0 = (Get-LivePixelStats $b0).Visible
            # negative control: the pointer only rests - the card does not widen by itself
            Wait-RealCard $ov 2000 $row.key $m | Out-Null
            $b0n = Save-LiveCapture $card.Hwnd
            Check $id ((Get-LiveDiff $b0 $b0n).Count -eq 0) 'negative: resting on the row only, the short card stays the short card (no change in 2 s)'
            $b0n.Dispose()
            $chipRect0 = "$($chip.X),$($chip.Y),$($chip.W),$($chip.H)"
            # the pointer slides from the row onto the card itself
            Move-RealPointer ($card.X + 70) ($card.Y + 45) -Steps 14 -Overlay $ov
            Wait-RealCard $ov 1800 $row.key $m | Out-Null
            $card1 = Get-RealCardWin $ov $null 200
            $b1 = Save-RealWin $ov $card1 'card-open'
            $v1 = if ($b1) { (Get-LivePixelStats $b1).Visible } else { 0 }
            $d = if ($b1) { (Get-LiveDiff $b0 $b1).Count } else { 0 }
            $null = Save-RealScreen @(300, 150, 1000, 600) 'open'
            # Panel view's card is open as it comes (pointer.rs the_card_is_asked_once_shut_and_again_only_while_open):
            # the step's 'short card that grows' is the old one; the pointer onto it keeps it, as it is
            Check $id ([bool]$card1 -and $card1.Hwnd -eq $card.Hwnd -and $d -eq 0) "the pointer on the card: the card, open as it came, stays as it is ($d pixels differ; drawn pixels $v0 -> $v1)"
            $chip1 = @(Get-RealNew $ov | Where-Object { $_.H -lt 60 -and $_.Hwnd -ne $card1.Hwnd }) | Select-Object -First 1
            Check $id ($chip1 -and "$($chip1.X),$($chip1.Y),$($chip1.W),$($chip1.H)" -eq $chipRect0) "the chip stays where it was ($chipRect0)"
            $head1 = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $head0.Hwnd }) | Select-Object -First 1
            Check $id ($head1 -and $head1.X -eq $head0.X -and $head1.Y -eq $head0.Y) "the head (the panel window) does not move ($($head0.X),$($head0.Y) -> $($head1.X),$($head1.Y))"
            $asks = @(Get-HostCmds $ov | Where-Object { $_ -like "card $($row.key)*" }).Count
            Check $id ($asks -ge 1) "the host was asked for the card ($asks ask verbs in overlay-cmd)"
            # leaving: both go
            Move-RealPointer 300 600 -Steps 14 -Overlay $ov
            $w2 = Wait-RealCard $ov 6000 -Until { param($w) @(Get-RealNew $ov $w).Count -eq 0 }
            Check $id ([bool]$w2) 'the pointer away: the chip and the card are gone'
            foreach ($b in $b0, $b1) { if ($b) { $b.Dispose() } }
            Hand $id 'by eye: card-hover-2 shots short.png (the row, chip and short card) and open.png (the pointer on the card: the card as it came, the chip and head have not moved)'
        } finally { Finish-Real }
    } }

$sc['quest-tracker.1'] = @{ What = 'quest-tracker.1: the real pointer rests on the quest row in Character view while the host swaps model A for B - the doing todo turns green and blinks, the next slides in; animations off: no blink; Panel view: TASKS on the card needs the pointer on the card'; Run = {
        $id = 'quest-tracker.1'
        if (Test-RealSkip $id) { return }
        try {
            $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
            $A = New-CardModel -Project alpha -Title 'quest one' -Tool Bash -What 'build' -Todos @((New-CardTodo 'Reach the relay tower' 'doing'), (New-CardTodo 'Find the key' 'todo'))
            $B = New-CardModel -Project alpha -Title 'quest one' -Tool Bash -What 'build' -Todos @((New-CardTodo 'Reach the relay tower' 'done'), (New-CardTodo 'Find the key' 'doing'), (New-CardTodo 'Open the door' 'todo'))
            foreach ($mode in 'on', 'off') {
                $ov = New-RealRig "tracker-$mode" @($row) -Config @{ characterSize = 100; animations = $mode }
                $p = Get-RealQuestRow $ov 0
                Move-RealPointer 300 700 -Overlay $ov
                # negative: the pointer off the row - no card, no green
                Wait-RealCard $ov 1200 $row.key $A | Out-Null
                Check $id (-not (Get-RealCardWin $ov $null 100)) "animations $mode : negative, the pointer off the row: no card on screen"
                Move-RealPointer $p[0] $p[1] -Overlay $ov
                $w = Wait-RealCard $ov 9000 $row.key $A -Until { param($w) $null -ne (Get-RealCardWin $ov $w 100) }
                Check $id ([bool]$w) "animations $mode : the real pointer on the quest row brings its card"
                if (-not $w) { Save-RealScreen @(1000, 60, 920, 500) "tracker-$mode-nocard" | Out-Null; continue }
                Wait-RealCard $ov 2500 $row.key $A | Out-Null
                $card = Get-RealCardWin $ov $null 100
                $bm = Save-RealWin $ov $card "tracker-$mode-before"
                $y0 = Get-ColorCount $bm $script:Yellow
                $g0 = Get-ColorCount $bm $script:Green
                Check $id ($y0 -gt 40) "animations $mode : the tracker is drawn in the yellow of a todo being done ($y0 yellow, $g0 green pixels)"
                $bm.Dispose()
                $null = Save-RealScreen @(700, 60, 1220, 560) "tracker-$mode-before"
                # the todo finishes: the host's next answer carries it as done and a third row
                $frames = New-Object System.Collections.ArrayList
                $shots = 0
                $t = [Diagnostics.Stopwatch]::StartNew()
                $next = 0
                while ($t.ElapsedMilliseconds -lt 3600) {
                    if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $ov.Sandbox; Set-HostCard $ov $row.key $B; $next = $t.ElapsedMilliseconds + 700 }
                    $c = Get-RealCardWin $ov $null 100
                    if ($c) { $null = $frames.Add((Save-LiveCapture $c.Hwnd)) }
                    if ($shots -lt 3 -and $t.ElapsedMilliseconds -gt (400 + 500 * $shots)) { $null = Save-RealScreen @(700, 60, 1220, 560) "tracker-$mode-mid$shots"; $shots++ }
                    [Windows.Forms.Application]::DoEvents()
                    Start-Sleep -Milliseconds 60
                }
                $changes = 0
                for ($i = 1; $i -lt $frames.Count; $i++) { if ((Get-LiveDiff $frames[$i - 1] $frames[$i]).Count -gt 0) { $changes++ } }
                $green = ($frames | ForEach-Object { Get-ColorCount $_ $script:Green } | Measure-Object -Maximum).Maximum
                $null = Save-RealScreen @(700, 60, 1220, 560) "tracker-$mode-after"
                Check $id ($green -gt 40) "animations $mode : the finished todo is green ($green pixels at most in $($frames.Count) frames)"
                if ($mode -eq 'on') { Check $id ($changes -ge 2) "animations on : the finished row blinks and the next slides in - $changes of $($frames.Count) frames moved" }
                else { Check $id ($changes -le 2) "animations off : no blink - $changes of $($frames.Count) frames moved (the host's answer taken, then still)" }
                foreach ($f in $frames) { $f.Dispose() }
                # the pointer leaves: the card goes
                Move-RealPointer 300 700 -Overlay $ov
                $w2 = Wait-RealCard $ov 6000 -Until { param($w) -not (Get-RealCardWin $ov $w 100) }
                Check $id ([bool]$w2) "animations $mode : the pointer leaving takes the card away"
                Stop-RealRig $ov
            }
            # Panel view: its card is open as it comes (pointer.rs the_card_is_asked_once_shut_and_again_only_while_open),
            # so the TASKS line is there with the pointer on the row; it is the model's Tasks (the chat's background
            # tasks, card.rs chat), not its todos, which only Character view's tracker draws
            $B.Tasks = '1 of 2 - Reach the relay tower'
            $ov = New-RealRig 'tracker-panel' @($row) -Panel -X 600 -Y 250
            $pr = Get-RealPanelRow $ov 0 600 250
            Move-RealPointer 300 700 -Overlay $ov
            Move-RealPointer $pr[0] $pr[1] -Overlay $ov
            $w = Wait-RealCard $ov 9000 $row.key $B -Until { param($w) $null -ne (Get-RealCardWin $ov $w 200) }
            Check $id ([bool]$w) 'panel view : the pointer on the row brings the short card'
            if ($w) {
                Wait-RealCard $ov 1500 $row.key $B | Out-Null
                $card = Get-RealCardWin $ov $null 200
                $bm0 = Save-RealWin $ov $card 'tracker-panel-row'
                $null = Save-RealScreen @(300, 150, 1000, 600) 'tracker-panel-row'
                # the same model without its Tasks: the line's pixels are what differs
                $noTasks = [ordered]@{}; foreach ($k in $B.Keys) { if ($k -ne 'Tasks') { $noTasks[$k] = $B[$k] } }
                Wait-RealCard $ov 2500 $row.key $noTasks | Out-Null
                $bm1 = Save-RealWin $ov $card 'tracker-panel-notasks'
                $d = (Get-LiveDiff $bm0 $bm1).Count
                Check $id ($d -gt 100) "panel view : the TASKS line is drawn on the card with the pointer on the row - the open card as it comes ($d pixels differ from the same card without Tasks)"
                $bm0.Dispose(); $bm1.Dispose()
            }
            Hand $id 'by eye: tracker-on-before / -mid0..2 / -after .png (the 1 s blink and the slide from the right as they look) against tracker-off-*; tracker-panel-row.png against tracker-panel-notasks.png (the TASKS line)'
        } finally { Finish-Real }
    } }

# points read off layout.1's captures at 1.25 scale (offsets / 1.25 = design px), a usage header on:
# Panel view at x,y - the gauge bars, row n; Character view - the gauge window's bars
function Get-RealPanelGauge { param($Overlay, [int]$X = 600, [int]$Y = 250) @([int]($X + 68 * $Overlay.Px), [int]($Y + 32 * $Overlay.Px)) }
function Get-RealPanelRowH { param($Overlay, [int]$Index = 0, [int]$X = 600, [int]$Y = 250) @([int]($X + 68 * $Overlay.Px), [int]($Y + (70 + 42 * $Index) * $Overlay.Px)) }
function Get-RealHudGauge { param($Overlay, [int]$Dx = 58) $g = (Get-RealHud $Overlay).Gauge; @([int]($g.X + $Dx * $Overlay.Px), [int]($g.Y + 32 * $Overlay.Px)) }

# samples the windows every ~40 ms for -Ms: how many samples had a card window (H >= MinH), of how many
function Measure-RealCard {
    param($Overlay, [int]$Ms, [string]$Key, $Model, [int]$MinH = 100)
    $n = 0; $up = 0
    $t = [Diagnostics.Stopwatch]::StartNew(); $next = 0
    while ($t.ElapsedMilliseconds -lt $Ms) {
        if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $Overlay.Sandbox; if ($Key -and $Model) { Set-HostCard $Overlay $Key $Model }; $next = $t.ElapsedMilliseconds + 700 }
        $n++
        if (Get-RealCardWin $Overlay $null $MinH) { $up++ }
        Start-Sleep -Milliseconds 40
    }
    [pscustomobject]@{ N = $n; Up = $up }
}

$sc['chip-delay.1'] = @{ What = 'chip-delay.1 (S33.18): the real pointer arrives on a Panel view row and keeps still - the chip comes after about 0.5 s; leaving before 0.3 s brings none'; Run = {
        $id = 'chip-delay.1'
        if (Test-RealSkip $id) { return }
        try {
            $row = New-LiveRow -Title 'quest one' -Status idle -Project alpha
            $row2 = New-LiveRow -Title 'quest two' -Status idle -Project beta
            $hdr = @{ usage = @((New-CardUsage -Percent 42)) }
            $m = New-CardModel -Project alpha -Title 'quest one' -Label FINISHED -Tone idle
            $ov = New-RealRig 'chip-delay' @($row, $row2) -Header $hdr -Panel
            $p = Get-RealPanelRowH $ov 0
            Move-RealPointer 300 700 -Overlay $ov
            # negative: a pass over the row, gone within 0.25 s
            Move-RealPointer $p[0] $p[1] -Steps 2 -Overlay $ov
            Start-Sleep -Milliseconds 200
            Move-RealPointer 300 700 -Steps 2 -Overlay $ov
            $w = Wait-RealCard $ov 1500 $row.key $m -Until { param($w) @(Get-RealNew $ov $w).Count -gt 0 }
            Check $id (-not $w) 'negative: the pointer gone within 0.25 s - no chip, no card'
            Wait-RealCard $ov 800 | Out-Null
            Move-RealPointer $p[0] $p[1] -Steps 2 -Overlay $ov
            $t = [Diagnostics.Stopwatch]::StartNew()
            $w = Wait-RealCard $ov 5000 $row.key $m -Until { param($w) @(Get-RealNew $ov $w).Count -gt 0 }
            $ms = $t.ElapsedMilliseconds
            Check $id ([bool]$w -and $ms -ge 300) "the chip comes $ms ms after the pointer came to rest (0.3 s or more; the step says about 0.5)"
        } finally { Finish-Real }
    } }

$sc['card-hover.3'] = @{ What = 'card-hover.3: the real pointer rests on Panel view''s usage gauge - the gauge card comes and stays, no flash, for 3.2 s; on a row the row''s card comes instead'; Run = {
        $id = 'card-hover.3'
        if (Test-RealSkip $id) { return }
        try {
            $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
            $hdr = @{ usage = @((New-CardUsage -Percent 42)) }
            $m = New-CardModel -Project alpha -Title 'quest one' -Tool Bash -What 'build the relay'
            $ov = New-RealRig 'gauge-panel' @($row) -Header $hdr -Panel
            $g = Get-RealPanelGauge $ov
            Move-RealPointer 300 700 -Overlay $ov
            Move-RealPointer $g[0] $g[1] -Overlay $ov
            $w = Wait-RealCard $ov 6000 -Until { param($w) $null -ne (Get-RealCardWin $ov $w 60) }
            Check $id ([bool]$w) 'the real pointer on the gauge brings its card'
            if (-not $w) { return }
            $c0 = Get-RealCardWin $ov $null 60
            $null = Save-RealWin $ov $c0 'gauge-card'
            $s = Measure-RealCard $ov 3200 -MinH 60
            Check $id ($s.Up -eq $s.N) "the card stays up in every sample for 3.2 s, no flash ($($s.Up) of $($s.N))"
            # negative: onto the row, the card is another (the row's)
            $p = Get-RealPanelRowH $ov 0
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealCard $ov 1500 | Out-Null
            Move-RealPointer $p[0] $p[1] -Overlay $ov
            $null = Wait-RealCard $ov 9000 $row.key $m -Until { param($w) $x = Get-RealCardWin $ov $w 60; $x -and "$($x.W)x$($x.H)" -ne "$($c0.W)x$($c0.H)" }
            $c1 = Get-RealCardWin $ov $null 60
            Check $id ($c1 -and "$($c1.W)x$($c1.H)" -ne "$($c0.W)x$($c0.H)") "negative: on the row the card is the row's ($($c0.W)x$($c0.H) -> $($c1.W)x$($c1.H))"
        } finally { Finish-Real }
    } }

$sc['card-hover.1'] = @{ What = 'card-hover.1: Character view - the real pointer on a row (titles type in, the card wipes), then on the gauge (badge, then bars ~0.8 s on): frames kept for the look'; Run = {
        $id = 'card-hover.1'
        if (Test-RealSkip $id) { return }
        try {
            $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
            $hdr = @{ usage = @((New-CardUsage -Percent 42)) }
            $m = New-CardModel -Project alpha -Title 'quest one' -Tool Bash -What 'build the relay' -Turns @((New-CardTurn 'YOU' '12:00' 'build the relay'), (New-CardTurn 'CLAUDE' '12:01' 'on it'))
            $ov = New-RealRig 'hover-char' @($row) -Header $hdr
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealCard $ov 1000 | Out-Null
            Check $id (-not (Get-RealCardWin $ov $null 100)) 'negative: the pointer off the rows and the gauge: no card'
            foreach ($what in 'row', 'gauge') {
                $p = if ($what -eq 'row') { Get-RealQuestRow $ov 0 } else { Get-RealHudGauge $ov }
                Move-RealPointer $p[0] $p[1] -Overlay $ov
                # Character view's gauge card is its keys alone (app.rs keys_only): a short window
                $minH = if ($what -eq 'row') { 60 } else { 10 }
                $w = Wait-RealCard $ov 6000 $row.key $m -Until { param($w) $null -ne (Get-RealCardWin $ov $w $minH) }
                Check $id ([bool]$w) "the real pointer on the $what brings a card$(if ($w) { ' (' + (@(Get-RealNew $ov $w | ForEach-Object { "$($_.W)x$($_.H)" }) -join ', ') + ')' })"
                if (-not $w) { continue }
                $frames = @(); $t = [Diagnostics.Stopwatch]::StartNew(); $k = 0
                while ($t.ElapsedMilliseconds -lt 1600) {
                    $c = Get-RealCardWin $ov $null $minH
                    if ($c -and $k -lt 8) { $b = Save-RealWin $ov $c "$what-f$k"; if ($b) { $frames += $b }; $k++ }
                    Set-HostCard $ov $row.key $m
                    Start-Sleep -Milliseconds 150
                }
                $moved = 0
                for ($i = 1; $i -lt $frames.Count; $i++) { if ($frames[$i - 1].Width -ne $frames[$i].Width -or $frames[$i - 1].Height -ne $frames[$i].Height -or (Get-LiveDiff $frames[$i - 1] $frames[$i]).Count -gt 0) { $moved++ } }
                # the play-in is often over before the first frame is taken: by eye, not a check
                if ($what -eq 'row') { Write-Host "  note: the row card, $moved of $($frames.Count) frames over 1.6 s differ" }
                else { Check $id ($frames.Count -and $frames[0].Height -lt 60) "the gauge's card is its keys alone, the gauge itself the picture ($($frames[0].Width)x$($frames[0].Height)); the badge-then-bars play is the ask's (character-card-keys.4)" }
                foreach ($f in $frames) { $f.Dispose() }
                Move-RealPointer 300 700 -Overlay $ov
                Wait-RealCard $ov 2000 | Out-Null
            }
            Hand $id 'by eye: hover-char shots row-f0..7 (titles typing in, the wipe) and gauge-f0..7 (badge first, the bars about 0.8 s on)'
        } finally { Finish-Real }
    } }

# a Character view chat card's key, its centre: the keys row at the card window's foot (read off card-hover.1's row-f0, 517x566 at 1.25)
function Get-RealCardKey {
    param($Card, [ValidateSet('open', 'read', 'archive', 'delete')][string]$Key)
    $dx = @{ open = 32; read = 138; archive = 270; delete = 407 }[$Key]
    @([int]($Card.X + $dx), [int]($Card.Y + $Card.H - 19))
}

# A test window under the whole card while a key is clicked or held: the card's window lets the
# pointer through to Windows (WindowFromPoint finds what is under it), so without one the press
# could land on the user's own window. Returns the form; its Tag.Downs says whether the press fell through.
function New-RealUnder {
    param($Card)
    New-RealForm @($Card.X, $Card.Y, $Card.W, $Card.H) 'under the card'
}

# from the quest row into its card and down to a key: straight across first, at the row's height,
# then down inside the card. A diagonal from the row crosses the rows under it, and the card
# follows the pointer to theirs, as it does for a hand.
function Move-RealToKey {
    param($Overlay, $Card, [int[]]$Key)
    $at = [RealIn]::Cursor()
    $y = [math]::Min([math]::Max($at[1], $Card.Y + 20), $Card.Y + $Card.H - 20)
    Move-RealPointer ($Card.X + [int]($Card.W / 2)) $y -Overlay $Overlay
    Move-RealPointer $Key[0] $Key[1] -Overlay $Overlay
}

# rests the real pointer on a Character view quest row until its card is up; returns the card window
function Show-RealCharCard {
    param($Overlay, [int]$Index, [string]$Key, $Model)
    Move-RealPointer 300 700 -Overlay $Overlay
    Wait-RealCard $Overlay 900 | Out-Null
    $p = Get-RealQuestRow $Overlay $Index
    Move-RealPointer $p[0] $p[1] -Overlay $Overlay
    # the card is a window of its own: the baseline's (stage, quests, gauge, say) may change size, so they are left out by handle
    $base = @($Overlay.Base | ForEach-Object { $_.Hwnd })
    $pick = { param($w) @(Get-RealNew $Overlay $w | Where-Object { $_.H -ge 200 -and $base -notcontains $_.Hwnd } | Sort-Object { $_.W * $_.H } -Descending) | Select-Object -First 1 }
    $null = Wait-RealCard $Overlay 9000 $Key $Model -Until { param($w) $null -ne (& $pick $w) }
    Wait-RealCard $Overlay 1500 $Key $Model | Out-Null
    & $pick @(Get-RealWins $Overlay)
}

$sc['character-keys.real'] = @{ What = 'Character view by real mouse - character-card-keys.3 (a click on the quest list lands on the window under it; OPEN by a real click opens the chat), .11 (R taken: unread, lit again; X on a working chat refused: dim), .12 (Z and X held: under 0.8 s nothing, past it archive and delete), .4 (a click on the gauge lands under it; its card''s ASK key sends one refresh)'; Run = {
        $id = 'character-keys.real'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            $ov = New-RealRig 'char-keys' @($c.Values) -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $hud = Get-RealHud $ov
            $q = $hud.Quests
            # .3 click-through: a test window under the quest list, a real click on a quest title
            $f = New-RealForm @($q.X, $q.Y, $q.W, $q.H) 'under the quests'
            Wait-RealMs 300 $ov
            $p = Get-RealQuestRow $ov 1
            Invoke-RealClick $p[0] $p[1] -Overlay $ov
            Wait-RealMs 400 $ov
            Check 'character-card-keys.3' ($f.Tag.Downs -ge 1) "a real click on the quest list lands on the window under it ($($f.Tag.Downs) mouse-downs at $($f.Tag.Where -join ' '))"
            Remove-RealForms
            # .3 OPEN by a real click
            $m = Get-CastModel $c.idle
            # the quest list's order (layout.1): busy, idle, idle two, idle three
            $card = Show-RealCharCard $ov 1 $c.idle.key $m
            Check 'character-card-keys.3' ([bool]$card) 'the idle chat''s card is up under the real pointer'
            if ($card) {
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                $b = Save-RealWin $ov $card 'keys-before'; if ($b) { $b.Dispose() }
                $under = New-RealUnder $card
                $k = Get-RealCardKey $card 'read'
                Move-RealToKey $ov $card $k
                Invoke-RealClick $k[0] $k[1] -Overlay $ov -NoMove
                Wait-RealMs 900 $ov { Set-HostCard $ov $c.idle.key $m }
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'character-card-keys.11' ($cmds -contains "unread $($c.idle.key)") "a real click on R sends 'unread <key>' ($($cmds -join ' | '))"
                $n1 = @(Get-HostCmds $ov -NoCard).Count
                $k = Get-RealCardKey $card 'open'
                Invoke-RealClick $k[0] $k[1] -Overlay $ov
                Wait-RealMs 1500 $ov { Set-HostCard $ov $c.idle.key $m }
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n1)
                Check 'character-card-keys.3' (@($cmds -match 'open').Count -ge 1) "a real click on OPEN opens the chat: the host heard '$($cmds -join ' | ')'"
                Check 'character-card-keys.3' ($under.Tag.Downs -eq 0) "...and neither click on the card's keys fell through to the window under it ($($under.Tag.Downs) downs)"
                Remove-RealForms
            }
            # .11 X on the working chat: refused, dim
            $mb = Get-CastModel $c.busy -Label NOW -Tone busy -Tool Bash -What 'build'
            $card = Show-RealCharCard $ov 0 $c.busy.key $mb
            if ($card) {
                $b0 = Save-RealWin $ov $card 'keys-busy-before'
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                $under = New-RealUnder $card
                $k = Get-RealCardKey $card 'delete'
                Move-RealToKey $ov $card $k
                Invoke-RealClick $k[0] $k[1] -Overlay $ov -NoMove
                # the same card window (by handle) every 120 ms: the dim may be brief
                $bf = New-Object System.Collections.ArrayList
                Wait-RealMs 1000 $ov { Set-HostCard $ov $c.busy.key $mb; if ($bf.Count -lt 8) { $null = $bf.Add((Save-RealWin $ov $card "keys-busy-after-$($bf.Count)")) } }
                Check 'character-card-keys.11' (@(Get-HostCmds $ov -NoCard).Count -eq $n0) 'a real click on X on a working chat sends nothing'
                $still = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $card.Hwnd }).Count -gt 0
                Check 'character-card-keys.11' $still '...the card stays up after the refused click'
                $d = 0; foreach ($x in $bf) { if ($b0 -and $x) { $d = [math]::Max($d, (Get-LiveDiff $b0 $x).Count) } }
                Check 'character-card-keys.11' ($d -gt 0) "...and its key goes dim ($d pixels differ at most, $($bf.Count) frames)"
                foreach ($x in @($bf) + $b0) { if ($x) { $x.Dispose() } }
                Remove-RealForms
            } else { Check 'character-card-keys.11' $false 'the working chat''s card came' }
            # .12 Z held: 400 ms nothing, then 1200 ms archive; X held past 0.8 s on another: delete
            # the loop variable is $hold, not $t: the kit's waits keep a stopwatch in $t, which the ticks would see
            # idle three (the last row) first: a row that leaves the list after its key would move the rows below it up
            foreach ($hold in @(@{ Row = $c.idle3; Key = 'delete'; Ix = 3 }, @{ Row = $c.idle2; Key = 'archive'; Ix = 2 })) {
                $holdM = Get-CastModel $hold.Row
                $card = Show-RealCharCard $ov $hold.Ix $hold.Row.key $holdM
                if (-not $card) { Check 'character-card-keys.12' $false "the card of $($hold.Row.title) came"; continue }
                $under = New-RealUnder $card
                $k = Get-RealCardKey $card $hold.Key
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                Move-RealToKey $ov $card $k
                Invoke-RealHold $k[0] $k[1] 400 -Overlay $ov -Tick { Set-HostCard $ov $hold.Row.key $holdM }
                Wait-RealMs 900 $ov { Set-HostCard $ov $hold.Row.key $holdM }
                Check 'character-card-keys.12' (@(Get-HostCmds $ov -NoCard).Count -eq $n0) "$($hold.Key) held 0.4 s: nothing sent"
                $frames = New-Object System.Collections.ArrayList
                $tick = { Set-HostCard $ov $hold.Row.key $holdM; if ($frames.Count -lt 6) { $null = $frames.Add((Save-RealWin $ov $card "hold-$($hold.Key)-$($frames.Count)")) } }
                Invoke-RealHold $k[0] $k[1] 1300 -Overlay $ov -Tick $tick
                $null = Wait-RealCard $ov 3000 -Until { param($w) @(Get-HostCmds $ov -NoCard) -contains "$($hold.Key) $($hold.Row.key)" }
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'character-card-keys.12' ($cmds -contains "$($hold.Key) $($hold.Row.key)") "$($hold.Key) held 1.3 s by the real button sends '$($hold.Key) <key>' ($($cmds -join ' | '))"
                $moved = 0; for ($i = 1; $i -lt $frames.Count; $i++) { if ($frames[$i] -and $frames[$i - 1] -and (Get-LiveDiff $frames[$i - 1] $frames[$i]).Count -gt 0) { $moved++ } }
                Check 'character-card-keys.12' ($moved -ge 1) "...the ring fills while it is held ($moved of $($frames.Count) frames differ)"
                foreach ($x in $frames) { if ($x) { $x.Dispose() } }
                Check 'character-card-keys.12' ($under.Tag.Downs -eq 0) "...and the held presses never fell through to the window under the card ($($under.Tag.Downs) downs)"
                Remove-RealForms
                Move-RealPointer 300 700 -Overlay $ov
                Wait-RealMs 1500 $ov
            }
            # .4 the gauge: a real click lands under it; its card's ASK key sends one refresh
            $g = $hud.Gauge
            $f = New-RealForm @($g.X, $g.Y, $g.W, $g.H) 'under the gauge'
            Wait-RealMs 300 $ov
            $gp = Get-RealHudGauge $ov 260
            $n0 = @(Get-HostCmds $ov -NoCard).Count
            Invoke-RealClick $gp[0] $gp[1] -Overlay $ov
            Wait-RealMs 600 $ov
            Check 'character-card-keys.4' ($f.Tag.Downs -ge 1 -and @(Get-HostCmds $ov -NoCard).Count -eq $n0) "a real click on the gauge lands on the window under it ($($f.Tag.Downs) downs) and sends nothing"
            Remove-RealForms
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 800 $ov
            $gp = Get-RealHudGauge $ov
            Move-RealPointer $gp[0] $gp[1] -Overlay $ov
            $baseH = @($ov.Base | ForEach-Object { $_.Hwnd })
            $pickK = { param($w) @($w | Where-Object { $baseH -notcontains $_.Hwnd -and $_.H -ge 10 -and $_.H -lt 100 }) | Select-Object -First 1 }
            $w = Wait-RealCard $ov 6000 -Until { param($w) $null -ne (& $pickK $w) }
            $kc = & $pickK @(Get-RealWins $ov)
            Check 'character-card-keys.4' ([bool]$kc) 'the gauge''s keys card is up'
            if ($kc) {
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                $gauge0 = Save-LiveCapture $g.Hwnd
                Invoke-RealClick ($kc.X + [int]($kc.W / 2)) ($kc.Y + [int]($kc.H / 2)) -Overlay $ov
                $gf = New-Object System.Collections.ArrayList
                $t = [Diagnostics.Stopwatch]::StartNew()
                while ($t.ElapsedMilliseconds -lt 2000) { if ($gf.Count -lt 10) { $null = $gf.Add((Save-LiveCapture $g.Hwnd (Join-Path $ov.Sandbox.Shots "ask-gauge-$($gf.Count).png"))) }; Start-Sleep -Milliseconds 150 }
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'character-card-keys.4' (@($cmds -match '^refresh').Count -eq 1) "a real click on its ASK key sends one refresh ($($cmds -join ' | '))"
                $gone = @($gf | Where-Object { $_ -and (Get-LiveDiff $gauge0 $_).Count -gt 0 }).Count
                Check 'character-card-keys.4' ($gone -ge 1) "the gauge's bars go and come back after the ask ($gone of $($gf.Count) frames differ from before)"
                foreach ($x in @($gf) + $gauge0) { if ($x) { $x.Dispose() } }
            }
            Hand $id 'by eye: char-keys shots hold-archive-*, hold-delete-* (the ring), keys-busy-before/after (X dim), ask-gauge-* (the bars going, the badge standing, the bars back - no pulse)'
        } finally { Finish-Real }
    } }

# Panel view: rests on row Index until a card is up, then goes straight across onto it (at the row's
# height, so no other row is crossed); returns the card window as it is with the pointer on it
function Enter-RealPanelCard {
    param($Overlay, [int]$Index, [string]$Key, $Model)
    Move-RealPointer 300 700 -Overlay $Overlay
    $null = Wait-RealCard $Overlay 6000 -Until { param($w) @(Get-RealNew $Overlay $w).Count -eq 0 }
    $p = Get-RealPanelRowH $Overlay $Index
    Move-RealPointer $p[0] $p[1] -Overlay $Overlay
    # the card is the wide new window: the edges window that comes with the pointer on the panel is the panel's size
    $pick = { param($w) @(Get-RealNew $Overlay $w | Where-Object { $_.W -ge 300 -and $_.H -ge 60 }) | Select-Object -First 1 }
    $w = Wait-RealCard $Overlay 9000 $Key $Model -Until { param($w) $null -ne (& $pick $w) }
    if (-not $w) { Write-Host "no card: new windows $((Get-RealNew $Overlay | ForEach-Object { "$($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; '); pointer $((Get-RealCursor) -join ',')"; return $null }
    Wait-RealCard $Overlay 1200 $Key $Model | Out-Null
    $card = & $pick $null
    $y = [math]::Min([math]::Max($p[1], $card.Y + 20), $card.Y + $card.H - 20)
    Move-RealPointer ($card.X + [int]($card.W / 2)) $y -Steps 14 -Overlay $Overlay
    Wait-RealCard $Overlay 1500 $Key $Model | Out-Null
    & $pick $null
}

$sc['panel-card.real'] = @{ What = 'hover-card.1 (Panel view: the pointer onto the working chat''s card; typing in another window keeps its keys while the card is up; a click on the panel itself is the panel''s, not the window under it) and character-card-keys.9 (the real wheel scrolls a long talk on the card in both views, the card staying; a click on it still opens the chat)'; Run = {
        $id = 'panel-card.real'
        if (Test-RealSkip $id) { return }
        try {
            $busy = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
            $long = New-LiveRow -Title 'long chat' -Status idle -Project beta
            $mb = New-CardModel -Project alpha -Title 'quest one' -Label NOW -Tone busy -Tool Bash -What 'build the relay' -From ((Get-CardNow) - 20000)
            $turns = @(1..10 | ForEach-Object { [ordered]@{ Who = $(if ($_ % 2) { 'YOU' } else { 'CLAUDE' }); At = ('10:{0:00}' -f $_); Text = "Turn $_ of the long talk: " + ('words ' * 30) } })
            $ml = New-CardModel -Project beta -Title 'long chat' -Label FINISHED -Tone idle -Turns $turns
            $ov = New-RealRig 'panel-card' @($busy, $long) -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
            # hover-card.1: onto the working chat's card
            $card = Enter-RealPanelCard $ov 0 $busy.key $mb
            Check 'hover-card.1' ([bool]$card) "the real pointer onto the working chat's card: it is up ($($card.W)x$($card.H) at $($card.X),$($card.Y))"
            if ($card) {
                $b = Save-RealWin $ov $card 'busy-open'; if ($b) { $b.Dispose() }
                $null = Save-RealScreen @(550, 150, 1200, 700) 'busy-open-screen'
                Check 'hover-card.1' (($card.ExStyle -band 0x08000000) -ne 0) "the card window takes no activation (ex-style 0x$('{0:x8}' -f $card.ExStyle))"
                # typing in another window while the card is up: a test window far from the card takes the front
                $f = New-RealForm @(80, 700, 360, 160) 'typing target'
                $front = Set-RealFront $f.Handle
                Check 'hover-card.1' $front 'the test window took the real foreground with the card up'
                if ($front) {
                    foreach ($ch in 'q', 'w', 'e') { Send-RealKey $ch -Overlay $ov -Tick { Set-HostCard $ov $busy.key $mb } }
                    Wait-RealMs 300 $ov
                    $typed = Get-RealFormText $f
                    Check 'hover-card.1' ($typed -eq 'qwe') "typing reaches the test window while the card is up (typed '$typed')"
                    Check 'hover-card.1' ((Test-RealForeground).Hwnd -eq $f.Handle) 'the test window keeps the foreground'
                    Check 'hover-card.1' (@(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $card.Hwnd }).Count -eq 1) 'the card stays up while the other window types'
                }
                Remove-RealForms
            }
            # character-card-keys.9, Panel view: the long talk's card, the real wheel on it
            $card = Enter-RealPanelCard $ov 1 $long.key $ml
            Check 'character-card-keys.9' ([bool]$card) "panel view : the long chat's card is up under the real pointer ($($card.W)x$($card.H))"
            if ($card) {
                $under = New-RealUnder $card
                Wait-RealMs 300 $ov { Set-HostCard $ov $long.key $ml }
                $at = Get-RealCursor
                $b0 = Save-RealWin $ov $card 'talk-panel-0'
                Invoke-RealWheel $at[0] $at[1] 3 -Overlay $ov
                Wait-RealMs 600 $ov { Set-HostCard $ov $long.key $ml }
                $b1 = Save-RealWin $ov $card 'talk-panel-up'
                Invoke-RealWheel $at[0] $at[1] -3 -Overlay $ov
                Wait-RealMs 600 $ov { Set-HostCard $ov $long.key $ml }
                $b2 = Save-RealWin $ov $card 'talk-panel-down'
                $d1 = (Get-LiveDiff $b0 $b1).Count; $d2 = (Get-LiveDiff $b1 $b2).Count
                Check 'character-card-keys.9' ($d1 -gt 0) "panel view : the wheel up scrolls the talk ($d1 pixels differ)"
                Check 'character-card-keys.9' ($d2 -gt 0) "panel view : the wheel down scrolls it back ($d2 pixels differ; $((Get-LiveDiff $b0 $b2).Count) from the first)"
                Check 'character-card-keys.9' (@(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $card.Hwnd }).Count -eq 1) 'panel view : the card stays up through the wheel'
                foreach ($x in $b0, $b1, $b2) { if ($x) { $x.Dispose() } }
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                Invoke-RealClick $at[0] $at[1] -Overlay $ov -NoMove
                Wait-RealMs 1500 $ov { Set-HostCard $ov $long.key $ml }
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'character-card-keys.9' (@($cmds -match '^open').Count -ge 1) "panel view : a click on the card opens the chat ($($cmds -join ' | '))"
                Check 'character-card-keys.9' ($under.Tag.Downs -eq 0) "panel view : the click on the card did not fall through ($($under.Tag.Downs) downs)"
                Remove-RealForms
            }
            # hover-card.1 negative: a click on the panel itself (a row) is the panel's
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 1500 $ov
            $pw = $ov.Base | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            $f = New-RealForm @($pw.X, $pw.Y, $pw.W, $pw.H) 'under the panel'
            Wait-RealMs 300 $ov
            $p = Get-RealPanelRowH $ov 0
            $n0 = @(Get-HostCmds $ov -NoCard).Count
            Invoke-RealClick $p[0] $p[1] -Overlay $ov
            Wait-RealMs 1500 $ov { Set-HostCard $ov $busy.key $mb }
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'hover-card.1' ($f.Tag.Downs -eq 0) "negative: a click on the panel's row does not reach the window under the panel ($($f.Tag.Downs) downs; the panel sent: $($cmds -join ' | '))"
            Remove-RealForms
            Stop-RealRig $ov
            # character-card-keys.9, Character view
            $ov = New-RealRig 'talk-char' @($long) -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $card = Show-RealCharCard $ov 0 $long.key $ml
            Check 'character-card-keys.9' ([bool]$card) "character view : the long chat's card is up ($($card.W)x$($card.H))"
            if ($card) {
                $under = New-RealUnder $card
                $mid = @(($card.X + [int]($card.W / 2)), ($card.Y + [int]($card.H / 2)))
                Move-RealToKey $ov $card $mid
                Wait-RealMs 500 $ov { Set-HostCard $ov $long.key $ml }
                $b0 = Save-RealWin $ov $card 'talk-char-0'
                Invoke-RealWheel $mid[0] $mid[1] 3 -Overlay $ov
                Wait-RealMs 600 $ov { Set-HostCard $ov $long.key $ml }
                $b1 = Save-RealWin $ov $card 'talk-char-up'
                Invoke-RealWheel $mid[0] $mid[1] -3 -Overlay $ov
                Wait-RealMs 600 $ov { Set-HostCard $ov $long.key $ml }
                $b2 = Save-RealWin $ov $card 'talk-char-down'
                $d1 = (Get-LiveDiff $b0 $b1).Count; $d2 = (Get-LiveDiff $b1 $b2).Count
                Check 'character-card-keys.9' ($d1 -gt 0) "character view : the wheel up scrolls the talk ($d1 pixels differ)"
                Check 'character-card-keys.9' ($d2 -gt 0) "character view : the wheel down scrolls it back ($d2 pixels differ)"
                Check 'character-card-keys.9' (@(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $card.Hwnd }).Count -eq 1) 'character view : the card stays up through the wheel'
                foreach ($x in $b0, $b1, $b2) { if ($x) { $x.Dispose() } }
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                Invoke-RealClick $mid[0] $mid[1] -Overlay $ov -NoMove
                Wait-RealMs 1500 $ov { Set-HostCard $ov $long.key $ml }
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'character-card-keys.9' (@($cmds -match '^open').Count -ge 1) "character view : a click on the card opens the chat ($($cmds -join ' | '))"
                Check 'character-card-keys.9' ($under.Tag.Downs -eq 0) "character view : the click did not fall through ($($under.Tag.Downs) downs)"
                Remove-RealForms
            }
            Hand $id 'by eye: panel-card shots busy-open*.png (NOW and the call on the open card), talk-panel-0/up/down and talk-char-0/up/down (older turns up, the newest back at the foot, the scrollbar)'
        } finally { Finish-Real }
    } }

# a point inside Win whose capture is a clear 7x7 block (pure black: the layered window draws
# nothing there, so the pointer goes through it), at least 6 px in from its edges; $null if none
function Find-RealClearPoint {
    param([Parameter(Mandatory)]$Win, [Parameter(Mandatory)][Drawing.Bitmap]$Bm)
    for ($y = $Bm.Height - 8; $y -ge 8; $y -= 3) {
        for ($x = 8; $x -lt $Bm.Width - 8; $x += 3) {
            $clear = $true
            for ($dy = -3; $dy -le 3 -and $clear; $dy++) {
                for ($dx = -3; $dx -le 3; $dx++) {
                    $c = $Bm.GetPixel($x + $dx, $y + $dy)
                    if ($c.R -or $c.G -or $c.B) { $clear = $false; break }
                }
            }
            if ($clear) { return @(($Win.X + $x), ($Win.Y + $y)) }
        }
    }
    $null
}

function Test-RealOpened {
    param($Overlay, [int]$N0)
    $cmds = @(Get-HostCmds $Overlay -NoCard | Select-Object -Skip $N0)
    $log = Read-LiveFile $Overlay.LogFile
    [pscustomobject]@{ Cmds = $cmds; Open = (@($cmds -match '^open').Count -ge 1); Log = @([regex]::Matches("$log", 'open: \S+ native')).Count }
}

$sc['panel-tiles.real'] = @{ What = 'panel-tiles.7 (a pointer parked where the chip comes up opens nothing with its next click; moved onto the chip first, the click opens; a click on a bare part of the panel goes to the window under it), .8 (a sweep with the button held over the bar''s place shows no bar; a rest without the button does), .6 (the panel dragged to the screen foot by a real row drag; the usage card stands beside the panel at the top and there)'; Run = {
        $id = 'panel-tiles.real'
        if (Test-RealSkip $id) { return }
        try {
            $rows = @((New-LiveRow -Title 'rest one' -Status idle -Project 'rs1'), (New-LiveRow -Title 'rest two' -Status idle -Project 'rs1'))
            $hdr = @{ usage = @((New-CardUsage -Percent 42)) }
            $cfg = @{ chipDelayMs = 400 }
            # one row first: the second comes under a parked pointer later
            $ov = New-RealRig 'panel-tiles' @($rows[0]) -Panel -X 600 -Y 250 -Header $hdr -Config $cfg
            $pw = $ov.Base | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            $isChip = { param($w) @(Get-RealNew $ov $w | Where-Object { $_.H -lt 60 -and $_.W -lt 200 }) }
            # the tiles by the panel's foot, 10 under the last (panel.rs PAD_BOTTOM and EDGE) and 36 tall: a folder's
            # header stands over the first, where Get-RealPanelRowH still points. One folder, so 42 to the next
            $tile = { param($i) @([int]($pw.X + 68 * $ov.Px), [int]($pw.Y + $pw.H + (42 * $i - 28) * $ov.Px)) }
            $row0 = & $tile 0; $row1 = & $tile 1
            # .7 negative: a rest on the row brings the chip, and a click then opens the chat
            $p = $row0
            Move-RealPointer $p[0] $p[1] -Overlay $ov
            $chipUp = Wait-RealCard $ov 6000 -Until { param($w) @(& $isChip $w).Count -ge 1 }
            Check 'panel-tiles.7' ([bool]$chipUp) 'negative: a rest on the row brings the chip'
            Wait-RealMs 600 $ov
            $n0 = @(Get-HostCmds $ov -NoCard).Count; $l0 = (Test-RealOpened $ov 0).Log
            Invoke-RealClick $p[0] $p[1] -Overlay $ov -NoMove
            Wait-RealMs 1800 $ov
            $o = Test-RealOpened $ov $n0
            Check 'panel-tiles.7' ($o.Open -or $o.Log -gt $l0) "negative: ...and a click after the rest opens the chat (verbs: $($o.Cmds -join ' | '); native opens $l0 -> $($o.Log))"
            # .7 parked: the pointer kept still where the second row will come (a test window under it
            # for now, the panel being one row short of it); the host's next snapshot adds the row
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 2000 $ov
            $p1 = $row1
            $f = New-RealForm @(($pw.X - 20), $pw.Y, ($pw.W + 40), 260) 'under the parked pointer'
            Wait-RealMs 300 $ov
            Move-RealPointer $p1[0] $p1[1] -Overlay $ov
            Wait-RealMs 1200 $ov
            $before = Test-RealTarget $p1[0] $p1[1]
            Write-LiveSnap $ov.Sandbox -Rows $rows -Config (@{ characterSize = 100 } + $cfg) -Header $hdr
            $null = Wait-RealCard $ov 8000 -Until { param($w) (Test-RealTarget $p1[0] $p1[1]).Pid -eq $ov.Pid }
            $after = Test-RealTarget $p1[0] $p1[1]
            Check 'panel-tiles.7' ($before.Pid -ne $ov.Pid -and $after.Pid -eq $ov.Pid) "the second row came under the parked pointer (under it: pid $($before.Pid) -> $($after.Pid), the overlay $($ov.Pid))"
            Wait-RealMs 1800 $ov
            Check 'panel-tiles.7' (@(& $isChip $null).Count -eq 0) 'parked: no chip comes while the pointer keeps still'
            $n0 = @(Get-HostCmds $ov -NoCard).Count; $l0 = (Test-RealOpened $ov 0).Log; $d0 = $f.Tag.Downs
            Invoke-RealClick $p1[0] $p1[1] -Overlay $ov -NoMove
            Wait-RealMs 1800 $ov
            $o = Test-RealOpened $ov $n0
            Check 'panel-tiles.7' (-not $o.Open -and $o.Log -eq $l0) "parked: its next click opens nothing (verbs: $($o.Cmds -join ' | '); native opens $l0 -> $($o.Log); the window under: $($f.Tag.Downs - $d0) downs)"
            $n0 = @(Get-HostCmds $ov -NoCard).Count; $l0 = $o.Log
            Invoke-RealClick $p1[0] $p1[1] -Overlay $ov -NoMove
            Wait-RealMs 1800 $ov
            $o = Test-RealOpened $ov $n0
            Write-Host "INFO panel-tiles.7 : the click after that, still not moved: verbs $($o.Cmds -join ' | '); native opens $l0 -> $($o.Log)"
            Remove-RealForms
            # .7 a bare part of the panel (its corner, outside the rounded frame) lets the click through
            Move-RealPointer 300 700 -Overlay $ov
            $null = Wait-RealCard $ov 6000 -Until { param($w) @(Get-RealNew $ov $w).Count -eq 0 }
            Wait-RealMs 800 $ov
            $pw = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pw.Hwnd }) | Select-Object -First 1
            $bm = Save-RealWin $ov $pw 'panel-bare'
            $bare = $null
            if ($bm) { foreach ($xy in @(1, 1), @(($bm.Width - 2), ($bm.Height - 2))) { $c = $bm.GetPixel($xy[0], $xy[1]); if (-not $bare -and -not ($c.R -or $c.G -or $c.B)) { $bare = @(($pw.X + $xy[0]), ($pw.Y + $xy[1])) } }; $bm.Dispose() }
            if ($bare) {
                $f = New-RealForm @(($pw.X - 20), ($pw.Y - 20), ($pw.W + 40), ($pw.H + 40)) 'under the panel'
                Wait-RealMs 300 $ov
                Invoke-RealClick $bare[0] $bare[1] -Overlay $ov
                Wait-RealMs 400 $ov
                Check 'panel-tiles.7' ($f.Tag.Downs -ge 1) "a click on the panel's bare corner ($($bare -join ',')) goes to the window under it ($($f.Tag.Downs) downs)"
                Remove-RealForms
            } else { Hand 'panel-tiles.7' 'the panel''s corners are drawn: the click-through on its bare parts is by hand' }
            # .8 the bar: a rest on its place shows it; a sweep with the button held shows nothing
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 2500 $ov
            $barAt = @(($pw.X + [int]($pw.W / 2)), ($pw.Y + [int](13 * $ov.Px)))
            $s0 = Save-RealScreen @($pw.X, $pw.Y, $pw.W, [int](30 * $ov.Px)) 'bar-none'
            Move-RealPointer $barAt[0] $barAt[1] -Overlay $ov
            Wait-RealMs 1500 $ov
            $s1 = Save-RealScreen @($pw.X, $pw.Y, $pw.W, [int](30 * $ov.Px)) 'bar-rest'
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 2500 $ov
            $f = New-RealForm @(200, 600, 200, 200) 'drag source'
            Wait-RealMs 300 $ov
            # pressed on the test window, held over the bar's place 1.5 s, back and let go on the test window
            $held = New-Object System.Collections.ArrayList
            $tick = { $c = [RealIn]::Cursor(); if ($held.Count -lt 1 -and [math]::Abs($c[1] - $barAt[1]) -le 2 -and [math]::Abs($c[0] - $barAt[0]) -le 2 -and $script:heldAt -and $script:heldAt.ElapsedMilliseconds -gt 1200) { $null = $held.Add((Save-RealScreen @($pw.X, $pw.Y, $pw.W, [int](30 * $ov.Px)) 'bar-held')) } elseif (-not $script:heldAt -and [math]::Abs($c[1] - $barAt[1]) -le 2) { $script:heldAt = [Diagnostics.Stopwatch]::StartNew() } }
            $script:heldAt = $null
            Invoke-RealDrag 300 700 $barAt[0] $barAt[1] -Steps 16 -Overlay $ov -HoldMs 1500 -Back -Tick $tick
            Wait-RealMs 1500 $ov
            $n = @(Get-HostCmds $ov -NoCard).Count
            Remove-RealForms
            $load = { param($path) if ($path -and (Test-Path $path)) { $b = [Drawing.Bitmap]::FromFile($path); $c = New-Object Drawing.Bitmap $b; $b.Dispose(); $c } }
            $b0 = & $load $s0; $b1 = & $load $s1; $b2 = & $load ($held | Select-Object -First 1)
            $dRest = if ($b0 -and $b1) { (Get-LiveDiff $b0 $b1).Count } else { -1 }
            $dHeld = if ($b0 -and $b2) { (Get-LiveDiff $b0 $b2).Count } else { -1 }
            Check 'panel-tiles.8' ($dRest -gt 50) "a rest on the bar's place shows the bar ($dRest pixels differ from no pointer)"
            Check 'panel-tiles.8' ($b2 -and $dHeld -lt [math]::Max(20, $dRest / 5)) "the same place with the button held (a drag from another window) shows no bar ($dHeld pixels differ from no pointer; held shot taken $([bool]$b2))"
            foreach ($x in $b0, $b1, $b2) { if ($x) { $x.Dispose() } }
            # .6 the panel dragged down by a real row drag (mostly vertical: the panel's move) to the screen foot
            $wa = [RealIn]::Virtual()
            $p = $row0
            $g0 = Get-RealPanelGauge $ov
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 1500 $ov
            # the usage card beside the panel, never over its tiles: at the top first
            $beside = { param($w, $p) $w -and ($w.X -ge $p.X + $p.W - 10 -or $w.X + $w.W -le $p.X + 10) }
            Move-RealPointer $g0[0] $g0[1] -Overlay $ov
            $usageWin = { param($w) @(Get-RealNew $ov $w | Where-Object { $_.W -ge 300 }) | Select-Object -First 1 }
            $null = Wait-RealCard $ov 6000 -Until { param($w) $null -ne (& $usageWin $w) }
            Wait-RealMs 800 $ov
            $ct = & $usageWin $null
            Check 'panel-tiles.6' ((& $beside $ct $pw) -and [math]::Abs($ct.Y - $g0[1]) -le 60) "near the screen top the usage card stands beside the panel, level with the gauge (card $($ct.X),$($ct.Y) $($ct.W)x$($ct.H); panel $($pw.X),$($pw.Y) $($pw.W)x$($pw.H); gauge at y $($g0[1]))"
            $null = Save-RealScreen @(450, 150, 900, 500) 'usage-top'
            Move-RealPointer 300 700 -Overlay $ov
            $null = Wait-RealCard $ov 6000 -Until { param($w) $null -eq (& $usageWin $w) }
            $pw = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pw.Hwnd }) | Select-Object -First 1
            $down = 1080 - 40 - $pw.H - $pw.Y
            Invoke-RealDrag $p[0] $p[1] $p[0] ($p[1] + $down) -Steps 20 -Overlay $ov
            Wait-RealMs 1500 $ov
            $pw1 = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pw.Hwnd }) | Select-Object -First 1
            Check 'panel-tiles.6' ($pw1 -and $pw1.Y -gt $pw.Y + $down / 2) "a real drag of a row straight down moves the panel ($($pw.X),$($pw.Y) -> $($pw1.X),$($pw1.Y))"
            if ($pw1) {
                $g1 = Get-RealPanelGauge $ov $pw1.X $pw1.Y
                Move-RealPointer ($g1[0] - 200) ($g1[1]) -Overlay $ov
                Wait-RealMs 800 $ov
                Move-RealPointer $g1[0] $g1[1] -Overlay $ov
                $null = Wait-RealCard $ov 6000 -Until { param($w) $null -ne (& $usageWin $w) }
                Wait-RealMs 800 $ov
                $cb = & $usageWin $null
                Check 'panel-tiles.6' ((& $beside $cb $pw1) -and $cb.Y + $cb.H -le $wa[1] + $wa[3]) "at the screen foot the usage card stands beside the panel and on the screen (card $($cb.X),$($cb.Y) $($cb.W)x$($cb.H); panel $($pw1.X),$($pw1.Y) $($pw1.W)x$($pw1.H))"
                $null = Save-RealScreen @(450, ($pw1.Y - 300), 900, [math]::Min(500, 1080 - ($pw1.Y - 300))) 'usage-foot'
                Move-RealPointer ($g1[0] - 200) $g1[1] -Overlay $ov
            }
            Hand $id 'by eye: panel-tiles shots bar-none/bar-rest/bar-held.png, usage-top.png and usage-foot.png (the tail at the gauge), panel-bare.png'
        } finally { Finish-Real }
    } }

function New-RealFoldModel {
    $turns = @(
        [ordered]@{ Who = 'YOU'; At = '10:00'; Text = 'run the overlay tests, then fix what fails' },
        [ordered]@{ Who = 'CALL'; At = '10:01'; Tool = 'Bash'; Label = 'Run overlay tests'; What = 'cargo test'; Id = 'toolu_fold1' },
        [ordered]@{ Who = 'CALL'; At = '10:01'; Tool = 'Edit'; Label = 'Fix the fold'; What = 'card.rs'; Id = 'toolu_fold2' },
        [ordered]@{ Who = 'CALL'; At = '10:02'; Tool = 'Read'; Label = 'Read the log'; What = 'run.log'; Id = 'toolu_fold3' },
        [ordered]@{ Who = 'CLAUDE'; At = '10:03'; Text = 'The tests pass.' })
    New-CardModel -Project alpha -Title 'quest one' -Label NOW -Tone busy -Tool Bash -What 'npm test' -At '10:03' -Turns $turns
}

$sc['fold.real'] = @{ What = 'hover-card.7: a real click on the fold chip of a busy chat''s card opens the run out and a second folds it, in Panel and Character view, the chat never opened; a click on the card away from the chip opens the chat'; Run = {
        $id = 'fold.real'
        if (Test-RealSkip $id) { return }
        try {
            $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
            $row2 = New-LiveRow -Title 'quest two' -Status idle -Project beta
            $m = New-RealFoldModel
            # the chip's place in each card window for this model, from fold-<view>-folded.png (physical px at 120 dpi)
            foreach ($view in 'panel', 'character') {
                if ($view -eq 'panel') {
                    $ov = New-RealRig 'fold-panel' @($row, $row2) -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
                    $card = Enter-RealPanelCard $ov 0 $row.key $m
                    $chipAt = @(80, 152)
                } else {
                    $ov = New-RealRig 'fold-char' @($row, $row2)
                    $card = Show-RealCharCard $ov 0 $row.key $m
                    $chipAt = @(150, 104)
                }
                Check 'hover-card.7' ([bool]$card) "$view view : the busy chat's card is up ($($card.W)x$($card.H) at $($card.X),$($card.Y))"
                if (-not $card) { Stop-RealRig $ov; continue }
                $under = New-RealUnder $card
                $chip = @(($card.X + $chipAt[0]), ($card.Y + $chipAt[1]))
                Move-RealToKey $ov $card $chip
                Wait-RealMs 800 $ov { Set-HostCard $ov $row.key $m }
                $f0 = Save-RealWin $ov $card "fold-$view-folded"
                $n0 = @(Get-HostCmds $ov -NoCard).Count; $l0 = (Test-RealOpened $ov 0).Log
                Invoke-RealClick $chip[0] $chip[1] -Overlay $ov -NoMove
                Wait-RealMs 1200 $ov { Set-HostCard $ov $row.key $m }
                $f1 = Save-RealWin $ov $card "fold-$view-opened"
                $d1 = if ($f0 -and $f1) { (Get-LiveDiff $f0 $f1).Count } else { 0 }
                $o = Test-RealOpened $ov $n0
                Check 'hover-card.7' ($d1 -gt 100) "$view view : a real click on the chip opens the run out ($d1 pixels differ)"
                Check 'hover-card.7' (-not $o.Open -and $o.Log -eq $l0) "$view view : ...and opens no chat (verbs: $($o.Cmds -join ' | '); native opens $l0 -> $($o.Log))"
                Invoke-RealClick $chip[0] $chip[1] -Overlay $ov -NoMove
                Wait-RealMs 1200 $ov { Set-HostCard $ov $row.key $m }
                $f2 = Save-RealWin $ov $card "fold-$view-again"
                $d2 = if ($f0 -and $f2) { (Get-LiveDiff $f0 $f2).Count } else { -1 }
                $o = Test-RealOpened $ov $n0
                Check 'hover-card.7' ($d2 -ge 0 -and $d2 -lt [math]::Max(50, $d1 / 10)) "$view view : a second click folds it again ($d2 pixels differ from the first folded card)"
                Check 'hover-card.7' (-not $o.Open -and $o.Log -eq $l0) "$view view : ...still no chat opened (verbs: $($o.Cmds -join ' | '))"
                Check 'hover-card.7' ($under.Tag.Downs -eq 0) "$view view : the chip clicks did not fall through ($($under.Tag.Downs) downs)"
                foreach ($x in $f0, $f1, $f2) { if ($x) { $x.Dispose() } }
                # negative: a click on the card away from the chip opens the chat
                $away = @(($card.X + [int]($card.W / 2)), ($card.Y + [int]($card.H * 0.7)))
                Move-RealPointer $away[0] $away[1] -Steps 6 -Overlay $ov
                Wait-RealMs 300 $ov
                $n0 = @(Get-HostCmds $ov -NoCard).Count; $l0 = (Test-RealOpened $ov 0).Log
                Invoke-RealClick $away[0] $away[1] -Overlay $ov -NoMove
                Wait-RealMs 1800 $ov
                $o = Test-RealOpened $ov $n0
                Check 'hover-card.7' ($o.Open -or $o.Log -gt $l0) "$view view : negative: a click on the card away from the chip opens the chat (verbs: $($o.Cmds -join ' | '))"
                Remove-RealForms
                Stop-RealRig $ov
            }
            Hand $id 'by eye: fold-<view>-folded / -opened / -again .png (the chip, the calls opened out, folded back)'
        } finally { Finish-Real }
    } }

# the middle of a bitmap's red (the bin's block), in screen px with the window at Win; $null if under 30 pixels
function Find-RealRed {
    param([Parameter(Mandatory)]$Win, [Parameter(Mandatory)][Drawing.Bitmap]$Bm)
    $sx = 0; $sy = 0; $n = 0
    for ($y = 0; $y -lt $Bm.Height; $y += 2) {
        for ($x = 0; $x -lt $Bm.Width; $x += 2) {
            $c = $Bm.GetPixel($x, $y)
            if ($c.R -gt 170 -and $c.G -lt 110 -and $c.B -lt 110) { $sx += $x; $sy += $y; $n++ }
        }
    }
    if ($n -lt 30) { return $null }
    @(($Win.X + [int]($sx / $n)), ($Win.Y + [int]($sy / $n)), $n)
}

# the banner: a new window at the work area's left edge
function Get-RealBanner {
    param($Overlay, $Wins)
    @(Get-RealNew $Overlay $Wins | Where-Object { $_.X -le 60 -and $_.W -ge 150 }) | Select-Object -First 1
}

$sc['banners.real'] = @{ What = 'quest-banners.5 (a real swipe of a Panel view row: short springs back, past the kill distance it stays open, its bin''s click deletes), .3 (a real click on the banner reaches the window under it), .2 (a second quest deleted while the banner shows replaces it), by the real DELETE hold in Character view'; Run = {
        $id = 'banners.real'
        if (Test-RealSkip $id) { return }
        try {
            # Panel view: the row swipe
            $rows = @((New-LiveRow -Title 'swipe one' -Status idle -Project 'sw1'), (New-LiveRow -Title 'swipe two' -Status idle -Project 'sw2'))
            $ov = New-RealRig 'swipe' $rows -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $pw = $ov.Base | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            $p = Get-RealPanelRowH $ov 0
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 1500 $ov
            $b0 = Save-RealWin $ov $pw 'swipe-before'
            $n0 = @(Get-HostCmds $ov -NoCard).Count
            # the pointer kept still for 0.5 s after the let go
            Invoke-RealDrag $p[0] $p[1] ($p[0] - 30) $p[1] -Steps 8 -Overlay $ov
            Wait-RealMs 500 $ov
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 1500 $ov
            $b1 = Save-RealWin $ov $pw 'swipe-short'
            $red1 = if ($b1) { Find-RealRed $pw $b1 } else { $null }
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'quest-banners.5' ($cmds.Count -eq 0 -and -not $red1) "negative: a short real swipe (30 px) springs back: nothing sent ($($cmds -join ' | ')), no bin left open ($(if ($red1) { "$($red1[2]) red" } else { 'no red' }))"
            # the same short swipe with the pointer going on at once after the let go (a hand moving on)
            Invoke-RealDrag $p[0] $p[1] ($p[0] - 30) $p[1] -Steps 8 -Overlay $ov
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 1500 $ov
            $b1b = Save-RealWin $ov $pw 'swipe-short-moving-on'
            $red1b = if ($b1b) { Find-RealRed $pw $b1b } else { $null }
            Write-Host "INFO quest-banners.5 : the short swipe with the pointer moving on at once after the let go: $(if ($red1b) { "the row stays open ($($red1b[2]) red)" } else { 'springs back' })"
            if ($b1b) { $b1b.Dispose() }
            # a click on the panel away from the open row closes it (any other press)
            if ($red1 -or $red1b) { Invoke-RealClick (Get-RealPanelRowH $ov 1)[0] (Get-RealPanelRowH $ov 1)[1] -Overlay $ov; Move-RealPointer 300 700 -Overlay $ov; Wait-RealMs 1500 $ov }
            Invoke-RealDrag $p[0] $p[1] ($p[0] - 110) $p[1] -Steps 14 -Overlay $ov
            Wait-RealMs 1200 $ov
            $pw2 = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pw.Hwnd }) | Select-Object -First 1
            $b2 = Save-RealWin $ov $pw2 'swipe-open'
            $red = if ($b2) { Find-RealRed $pw2 $b2 } else { $null }
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'quest-banners.5' ($cmds.Count -eq 0) "a real swipe past the kill distance sends nothing yet ($($cmds -join ' | '))"
            Check 'quest-banners.5' ([bool]$red) "...and leaves the row open, its red bin showing ($(if ($red) { "$($red[2]) red pixels at $($red[0]),$($red[1])" } else { 'no red' }))"
            if ($red) {
                Invoke-RealClick $red[0] $red[1] -Overlay $ov
                Wait-RealMs 1500 $ov
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'quest-banners.5' ($cmds -contains "delete $($rows[0].key)") "a real click on the bin sends the delete ($($cmds -join ' | '))"
                $b3 = Save-RealWin $ov $pw2 'swipe-deleted'; if ($b3) { $b3.Dispose() }
            }
            foreach ($x in $b0, $b1, $b2) { if ($x) { $x.Dispose() } }
            Stop-RealRig $ov
            # Character view: DELETE held on a quest's card brings QUEST COMPLETE at the screen's left
            $c = New-RealCast
            $ov = New-RealRig 'banners' @($c.Values)
            $first = $null
            foreach ($q in @(@{ Row = $c.idle3; Ix = 3; Name = 'first' }, @{ Row = $c.idle2; Ix = 2; Name = 'second' })) {
                $qm = Get-CastModel $q.Row
                $card = Show-RealCharCard $ov $q.Ix $q.Row.key $qm
                if (-not $card) { Check 'quest-banners.2' $false "the card of $($q.Row.title) came"; continue }
                $under = New-RealUnder $card
                $k = Get-RealCardKey $card 'delete'
                Move-RealToKey $ov $card $k
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                Invoke-RealHold $k[0] $k[1] 1300 -Overlay $ov -Tick { Set-HostCard $ov $q.Row.key $qm }
                Remove-RealForms
                $w = Wait-RealCard $ov 3000 -Until { param($w) $null -ne (Get-RealBanner $ov $w) }
                $bn = Get-RealBanner $ov $null
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'quest-banners.5' ($cmds -contains "delete $($q.Row.key)") "character view : DELETE held on the $($q.Name) quest's card sends its delete ($($cmds -join ' | '))"
                Check 'quest-banners.2' ([bool]$bn) "the $($q.Name) delete brings the banner window ($(if ($bn) { "$($bn.X),$($bn.Y) $($bn.W)x$($bn.H)" }))"
                if (-not $bn) { continue }
                Move-RealPointer 300 700 -Overlay $ov
                Wait-RealMs 1100 $ov
                $shot = Save-RealWin $ov $bn "banner-$($q.Name)"
                if (-not $first) {
                    $first = $shot
                    # .3: a real click on the banner reaches the window under it
                    $f = New-RealForm @($bn.X, $bn.Y, $bn.W, $bn.H) 'under the banner'
                    Wait-RealMs 200 $ov
                    # left of the stage (Character view's stage takes clicks, and stands over the banner's middle)
                    $mid = @(($bn.X + 90), ($bn.Y + [int]($bn.H / 2)))
                    $up = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $bn.Hwnd }).Count -eq 1
                    Invoke-RealClick $mid[0] $mid[1] -Overlay $ov
                    Wait-RealMs 300 $ov
                    Check 'quest-banners.3' ($up -and $f.Tag.Downs -ge 1) "a real click on the banner's middle ($($mid -join ',')) lands on the window under it ($($f.Tag.Downs) downs; banner up at the click: $up)"
                    Remove-RealForms
                } else {
                    $d = if ($first -and $shot) { (Get-LiveDiff $first $shot).Count } else { 0 }
                    Check 'quest-banners.2' ($d -gt 150) "the second quest's banner names it: $d pixels differ from the first's"
                }
            }
            if ($first) { $first.Dispose() }
            Hand $id 'by eye: swipe shots swipe-short / swipe-open (the dots and the red bin) / swipe-deleted; banners shots banner-first / banner-second against goldens hud-done-*'
        } finally { Finish-Real }
    } }

$sc['long-hover.real'] = @{ What = 'hover-card.4: the real pointer rests on a working chat''s row -HoverSeconds (60) in Panel view: the clock counts on (frames differ), the calls stay in time order among the bubbles with the state at the foot, the reply comes in when the host''s model changes halfway; the log has no card: error line'; Run = {
        $id = 'long-hover.real'
        if (Test-RealSkip $id) { return }
        try {
            $busy = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
            $idle = New-LiveRow -Title 'quest two' -Status idle -Project beta
            $from = (Get-CardNow) - 20000
            $t1 = @(
                [ordered]@{ Who = 'YOU'; At = '10:00'; Text = 'build the relay, then test it' },
                [ordered]@{ Who = 'CALL'; At = '10:01'; Tool = 'Bash'; Label = 'Build'; What = 'cargo build'; Id = 'toolu_lh1' },
                [ordered]@{ Who = 'CALL'; At = '10:02'; Tool = 'Read'; Label = 'Read the log'; What = 'build.log'; Id = 'toolu_lh2' })
            $m1 = New-CardModel -Project alpha -Title 'quest one' -Label NOW -Tone busy -Tool Bash -What 'cargo test' -From $from -Turns $t1
            $t2 = @($t1) + @([ordered]@{ Who = 'CLAUDE'; At = '10:03'; Text = 'The relay builds and its tests pass.' })
            $m2 = New-CardModel -Project alpha -Title 'quest one' -Label NOW -Tone busy -Tool Bash -What 'cargo test' -From $from -Turns $t2
            $ov = New-RealRig 'long-hover' @($busy, $idle) -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $card = Enter-RealPanelCard $ov 0 $busy.key $m1
            Check 'hover-card.4' ([bool]$card) "the working chat's card is up under the real pointer ($($card.W)x$($card.H))"
            if ($card) {
                $frames = New-Object System.Collections.ArrayList
                $t = [Diagnostics.Stopwatch]::StartNew()
                $half = $HoverSeconds * 500
                $next = 0
                $gone = 0
                while ($t.ElapsedMilliseconds -lt $HoverSeconds * 1000) {
                    $m = if ($t.ElapsedMilliseconds -lt $half) { $m1 } else { $m2 }
                    Set-HostCard $ov $busy.key $m
                    if ($t.ElapsedMilliseconds -ge $next) {
                        if (@(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $card.Hwnd }).Count -eq 0) { $gone++ }
                        $null = $frames.Add((Save-RealWin $ov $card ('long-{0:00}' -f [int]($t.ElapsedMilliseconds / 1000))))
                        $next += 5000
                    }
                    Wait-RealMs 250 $ov
                }
                $moved = 0; for ($i = 1; $i -lt $frames.Count; $i++) { if ($frames[$i] -and $frames[$i - 1] -and (Get-LiveDiff $frames[$i - 1] $frames[$i]).Count -gt 0) { $moved++ } }
                Check 'hover-card.4' ($gone -eq 0) "the card stays up the whole $HoverSeconds s ($gone of $($frames.Count) looks found it gone)"
                Check 'hover-card.4' ($moved -ge $frames.Count - 2) "the clock counts on: $moved of $($frames.Count - 1) frames 5 s apart differ"
                $pre = $frames[[int]($frames.Count / 2) - 1]; $post = $frames[$frames.Count - 1]
                $d = if ($pre -and $post) { (Get-LiveDiff $pre $post).Count } else { 0 }
                Check 'hover-card.4' ($d -gt 500) "the reply comes in after the host's model changes halfway ($d pixels differ between the last frame before and the last after)"
                foreach ($x in $frames) { if ($x) { $x.Dispose() } }
                $log = Read-LiveFile $ov.LogFile
                Check 'hover-card.4' (-not ("$log" -match '(?m) card: ')) 'the panel log has no card: error line'
            }
            Hand $id 'by eye: long-hover shots long-00..55 (the clock with no stutter between frames, the calls in time order among the bubbles, the state at the foot, the reply arriving)'
        } finally { Finish-Real }
    } }

$sc['letters.real'] = @{ What = 'character-card-keys.13 (the gauge''s F: with the pointer on the gauge a real F asks usage and the typing window gets none; moved off, F reaches the window) and .7 (a card''s letters by the real keyboard: R flips read, Z held under 0.8 s does nothing, X held past it deletes; with the card gone the letters reach the typing window and the host hears nothing) - the letters are RegisterHotKey on the tray, so this rig has a tray (its own) and hotkeys that are not the live overlay''s'; Run = {
        $id = 'letters.real'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            $cfg = @{ hotkey = 'Ctrl+Alt+Shift+F11'; consoleHotkey = 'Ctrl+Alt+Shift+F10' }
            $ov = New-RealRig 'letters' @($c.Values) -Tray -Config $cfg -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $f = New-RealForm @(80, 760, 360, 140) 'typing target'
            $front = Set-RealFront $f.Handle
            Check $id $front 'the typing window has the real foreground'
            if (-not $front) { return }
            $typed = { Get-RealFormText $f }
            # .13 the gauge's keys card: F asks usage while the pointer is on the gauge
            $gp = Get-RealHudGauge $ov
            Move-RealPointer $gp[0] $gp[1] -Overlay $ov
            $baseH = @($ov.Base | ForEach-Object { $_.Hwnd })
            $keysCard = { param($w) @($w | Where-Object { $baseH -notcontains $_.Hwnd -and $_.H -ge 10 -and $_.H -lt 100 }) | Select-Object -First 1 }
            $up = Wait-RealCard $ov 6000 -Until { param($w) $null -ne (& $keysCard $w) }
            Check 'character-card-keys.13' ([bool]$up) 'the gauge''s keys card is up under the real pointer'
            Wait-RealMs 500 $ov
            $n0 = @(Get-HostCmds $ov -NoCard).Count; $x0 = & $typed
            Send-RealKey 'f' -Overlay $ov
            Wait-RealMs 900 $ov
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'character-card-keys.13' (@($cmds -match '^refresh').Count -eq 1 -and (& $typed) -eq $x0) "negative: F with the pointer on the gauge asks usage once ($($cmds -join ' | ')) and the typing window gets no F (text '$(& $typed)')"
            Move-RealPointer 300 700 -Overlay $ov
            $null = Wait-RealCard $ov 4000 -Until { param($w) $null -eq (& $keysCard $w) }
            Wait-RealMs 500 $ov
            $n0 = @(Get-HostCmds $ov -NoCard).Count
            Send-RealKey 'f' -Overlay $ov
            Wait-RealMs 600 $ov
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'character-card-keys.13' ((& $typed) -eq "$($x0)f" -and $cmds.Count -eq 0) "the pointer moved off: the real F reaches the typing window (text '$(& $typed)'), the host hears nothing ($($cmds -join ' | '))"
            # .7 a quest card's letters, the pointer on its row
            $m = Get-CastModel $c.idle
            $card = Show-RealCharCard $ov 1 $c.idle.key $m
            Check 'character-card-keys.7' ([bool]$card) 'the idle quest''s card is up, the pointer on its row'
            if ($card) {
                $x0 = & $typed
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                Send-RealKey 'r' -Overlay $ov -Tick { Set-HostCard $ov $c.idle.key $m }
                Wait-RealMs 900 $ov { Set-HostCard $ov $c.idle.key $m }
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'character-card-keys.7' ($cmds -contains "unread $($c.idle.key)" -and (& $typed) -eq $x0) "a real R flips read: '$($cmds -join ' | ')', the typing window gets no R (text '$(& $typed)')"
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                Send-RealKey 'z' -HoldMs 400 -Overlay $ov -Tick { Set-HostCard $ov $c.idle.key $m }
                Wait-RealMs 1200 $ov { Set-HostCard $ov $c.idle.key $m }
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'character-card-keys.7' ($cmds.Count -eq 0 -and (& $typed) -eq $x0) "Z held 0.4 s by the real key: nothing sent ($($cmds -join ' | ')), no Z typed"
                $frames = New-Object System.Collections.ArrayList
                $tick = { Set-HostCard $ov $c.idle.key $m; if ($frames.Count -lt 5) { $null = $frames.Add((Save-RealWin $ov $card "key-x-$($frames.Count)")) } }
                Send-RealKey 'x' -HoldMs 1300 -Overlay $ov -Tick $tick
                $null = Wait-RealCard $ov 3000 -Until { param($w) @(Get-HostCmds $ov -NoCard) -contains "delete $($c.idle.key)" }
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'character-card-keys.7' ($cmds -contains "delete $($c.idle.key)" -and (& $typed) -eq $x0) "X held 1.3 s by the real key deletes ('$($cmds -join ' | ')'), no X typed"
                $moved = 0; for ($i = 1; $i -lt $frames.Count; $i++) { if ($frames[$i] -and $frames[$i - 1] -and (Get-LiveDiff $frames[$i - 1] $frames[$i]).Count -gt 0) { $moved++ } }
                Check 'character-card-keys.7' ($moved -ge 1) "...the ring fills while the key is held ($moved of $($frames.Count) frames differ)"
                foreach ($x in $frames) { if ($x) { $x.Dispose() } }
            }
            # .7 negative: the card gone, the letters are the typing window's
            Move-RealPointer 300 700 -Overlay $ov
            Wait-RealMs 2500 $ov
            $x0 = & $typed
            $n0 = @(Get-HostCmds $ov -NoCard).Count
            foreach ($ch in 'f', 'r', 'z', 'x') { Send-RealKey $ch -Overlay $ov }
            Wait-RealMs 600 $ov
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'character-card-keys.7' ((& $typed) -eq "$($x0)frzx" -and $cmds.Count -eq 0) "negative: with no card up, F R Z X reach the typing window (text '$(& $typed)') and the host hears nothing ($($cmds -join ' | '))"
            Hand $id 'by eye: letters shots key-x-* (the ring round X filling under the real key)'
        } finally { Finish-Real }
    } }

function New-RealAskRows {
    $cut = New-LiveRow -Title 'cut chat' -Status cutoff -Project 'cut1' -Extra @{ auto = @{ state = 'armed'; long = 'auto 13:01' } }
    $old = New-LiveRow -Title 'old chat' -Status idle -Project 'old1'
    $ask = [ordered]@{ key = 'ask'; kind = 'ask'; tone = 'cutoff'; status = 'cutoff'; title = 'continue cut-off chats'; count = 1; restart = 0; keys = @($old.key); titles = @('old chat') }
    @($cut, $ask, $old)
}

$sc['chip-words.real'] = @{ What = 'auto-continue-skip.1 (a real press on Don''t continue dragged onto the ring''s open and let go there does nothing; pressed and let go on it, it sends the skip) and host-native-paths.5 (a real click on the ask''s leave them sends the leave; a click beside the words sends nothing), with the host stood in by an armed auto row and an ask row'; Run = {
        $id = 'chip-words.real'
        if (Test-RealSkip $id) { return }
        try {
            $rows = New-RealAskRows
            $ov = New-RealRig 'chip-words' $rows -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $px = $ov.Px
            # the words' places from chip-words.look (physical px at 120 dpi, the panel at 600,250)
            $dont = @(830, 337); $ring = @(635, 337); $leave = @(910, 390); $beside = @(1000, 430)
            $f = New-RealForm @(770, 300, 300, 160) 'under the words'
            Wait-RealMs 300 $ov
            $chipOf = { param($i) $p = Get-RealPanelRowH $ov $i; Move-RealPointer 300 700 -Overlay $ov; Wait-RealMs 1500 $ov; Move-RealPointer $p[0] $p[1] -Overlay $ov; Wait-RealCard $ov 6000 -Until { param($w) @(Get-RealNew $ov $w | Where-Object { $_.H -lt 60 -and $_.W -ge 120 }).Count -ge 1 } }
            # auto-continue-skip.1: pressed on Don't continue, dragged onto the ring, let go there
            $up = & $chipOf 0
            Check 'auto-continue-skip.1' ([bool]$up) 'the armed row''s chip is up with Don''t continue beside the panel'
            Move-RealPointer $ring[0] $ring[1] -Steps 4 -Overlay $ov
            Move-RealPointer $dont[0] $dont[1] -Steps 10 -Overlay $ov
            Wait-RealMs 500 $ov
            $n0 = @(Get-HostCmds $ov -NoCard).Count; $l0 = (Test-RealOpened $ov 0).Log; $d0 = $f.Tag.Downs
            Invoke-RealDrag $dont[0] $dont[1] $ring[0] $ring[1] -Steps 12 -Overlay $ov
            Wait-RealMs 1500 $ov
            $o = Test-RealOpened $ov $n0
            Check 'auto-continue-skip.1' ($o.Cmds.Count -eq 0 -and $o.Log -eq $l0) "a real press on Don't continue dragged onto the ring and let go there sends nothing and opens nothing (verbs: $($o.Cmds -join ' | '); native opens $l0 -> $($o.Log); the window under: $($f.Tag.Downs - $d0) downs)"
            # negative: pressed and let go on it (an unarmed first click may only say click again: up to two)
            $up = & $chipOf 0
            Move-RealPointer $ring[0] $ring[1] -Steps 4 -Overlay $ov
            Move-RealPointer $dont[0] $dont[1] -Steps 10 -Overlay $ov
            Wait-RealMs 500 $ov
            $n0 = @(Get-HostCmds $ov -NoCard).Count
            $clicks = 0
            for ($i = 0; $i -lt 2; $i++) {
                Invoke-RealClick $dont[0] $dont[1] -Overlay $ov -NoMove; $clicks++
                Wait-RealMs 1200 $ov
                if (@(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0).Count) { break }
            }
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'auto-continue-skip.1' (@($cmds -match 'dont|skip').Count -ge 1) "negative: pressed and let go on Don't continue, the skip is sent after $clicks click(s) ($($cmds -join ' | '))"
            # host-native-paths.5: the ask's leave them
            $up = & $chipOf 1
            Check 'host-native-paths.5' ([bool]$up) 'the ask row''s words are up beside the panel'
            Move-RealPointer $leave[0] $leave[1] -Steps 10 -Overlay $ov
            Wait-RealMs 500 $ov
            # negative first: a click beside the words
            $n0 = @(Get-HostCmds $ov -NoCard).Count; $d0 = $f.Tag.Downs
            Invoke-RealClick $beside[0] $beside[1] -Overlay $ov
            Wait-RealMs 800 $ov
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'host-native-paths.5' ($cmds.Count -eq 0) "negative: a click beside the words sends nothing ($($cmds -join ' | '); it went to the window under: $($f.Tag.Downs - $d0) downs)"
            $up = & $chipOf 1
            Move-RealPointer $leave[0] $leave[1] -Steps 10 -Overlay $ov
            Wait-RealMs 500 $ov
            $n0 = @(Get-HostCmds $ov -NoCard).Count
            $clicks = 0
            for ($i = 0; $i -lt 2; $i++) {
                Invoke-RealClick $leave[0] $leave[1] -Overlay $ov -NoMove; $clicks++
                Wait-RealMs 1200 $ov
                if (@(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0).Count) { break }
            }
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'host-native-paths.5' (@($cmds -match 'leave').Count -ge 1) "a real click on leave them sends the leave after $clicks click(s) ($($cmds -join ' | '))"
            Remove-RealForms
            Hand $id 'the host''s half (ask: left N as they are, its mark in data/auto, the row skipped) is the headless overlay-host-a scenarios'
        } finally { Finish-Real }
    } }

$sc['plate.real'] = @{ What = 'panel-lines-plate.1: Panel view''s line card (panelLines on) by the real pointer - a click on the panel''s gauge leaves the line; a real drag from the card moves nothing; a real click on the card puts the line away (ui: line dismissed); each on a fresh line, a line left alone goes by itself'; Run = {
        $id = 'plate.real'
        if (Test-RealSkip $id) { return }
        try {
            $rows = @((New-LiveRow -Title 'plate one' -Status busy -Project 'pl1' -Prompt 'working'), (New-LiveRow -Title 'plate two' -Status idle -Project 'pl2'))
            $ov = New-RealRig 'plate' $rows -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) } -Config @{ panelLines = 'on' } -SceneSeam
            $pw = $ov.Base | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            $plateOf = { param($w) @(Get-RealNew $ov $w | Where-Object { $_.W -ge 150 -and $_.H -ge 30 -and -not ($_.X -eq $pw.X - 5 -and $_.Y -eq $pw.Y - 5) }) | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1 }
            $dismissed = { @((Read-LiveFile $ov.LogFile) -split "`r?`n" | Where-Object { $_ -match 'ui: line dismissed' }).Count }
            $fire = {
                Move-RealPointer 300 700 -Overlay $ov
                $null = Wait-RealCard $ov 20000 -Until { param($w) $null -eq (& $plateOf $w) }
                $null = Send-LiveScene $ov 'fire done' -SettleMs 0
                $null = Wait-RealCard $ov 8000 -Until { param($w) $null -ne (& $plateOf $w) }
                Wait-RealMs 700 $ov
                & $plateOf $null
            }
            $f = New-RealForm @(770, 340, 420, 200) 'under the plate'
            # negative: a click on the panel's gauge leaves the line
            $pl = & $fire
            Check 'panel-lines-plate.1' ([bool]$pl) "the line's card is up beside the panel ($(if ($pl) { "$($pl.X),$($pl.Y) $($pl.W)x$($pl.H)" }))"
            if (-not $pl) { return }
            $b = Save-RealWin $ov $pl 'plate'; if ($b) { $b.Dispose() }
            $g = Get-RealPanelGauge $ov
            $k0 = & $dismissed
            Invoke-RealClick $g[0] $g[1] -Overlay $ov
            Wait-RealMs 400 $ov
            $up = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pl.Hwnd }).Count -eq 1
            Check 'panel-lines-plate.1' ($up -and (& $dismissed) -eq $k0) "negative: a real click on the panel's gauge leaves the line (card up $up; line dismissed lines $k0 -> $(& $dismissed))"
            # a real drag from the card: nothing moves (looked at during the drag too)
            $pl = & $fire
            if ($pl) {
                $mid = @(($pl.X + [int]($pl.W / 2)), ($pl.Y + [int]($pl.H / 2)))
                Move-RealPointer $mid[0] $mid[1] -Steps 8 -Overlay $ov
                Wait-RealMs 300 $ov
                $seen = New-Object System.Collections.ArrayList
                $look = { $w = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pl.Hwnd }) | Select-Object -First 1; if ($w) { $null = $seen.Add("$($w.X),$($w.Y)") } }
                $p0 = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pw.Hwnd }) | Select-Object -First 1
                Invoke-RealDrag $mid[0] $mid[1] ($mid[0] + 60) ($mid[1] + 70) -Steps 12 -HoldMs 300 -Overlay $ov -Tick $look
                Wait-RealMs 500 $ov
                $p1 = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pw.Hwnd }) | Select-Object -First 1
                $moved = @($seen | Where-Object { $_ -ne "$($pl.X),$($pl.Y)" })
                Check 'panel-lines-plate.1' ($seen.Count -ge 1 -and $moved.Count -eq 0) "a real drag from the card does not move it ($($seen.Count) looks during the drag, $($moved.Count) off its place $($pl.X),$($pl.Y))"
                Check 'panel-lines-plate.1' ($p1.X -eq $p0.X -and $p1.Y -eq $p0.Y) "...nor the panel ($($p0.X),$($p0.Y) -> $($p1.X),$($p1.Y))"
                $after = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pl.Hwnd }).Count -eq 1
                Write-Host "INFO panel-lines-plate.1 : after the drag the card is $(if ($after) { 'up' } else { 'gone' }); line dismissed lines: $(& $dismissed)"
            } else { Check 'panel-lines-plate.1' $false 'a second line came for the drag' }
            # a real click on the card puts the line away
            $pl = & $fire
            if ($pl) {
                $mid = @(($pl.X + [int]($pl.W / 2)), ($pl.Y + [int]($pl.H / 2)))
                Move-RealPointer $mid[0] $mid[1] -Steps 8 -Overlay $ov
                Wait-RealMs 300 $ov
                $k0 = & $dismissed; $d0 = $f.Tag.Downs
                Invoke-RealClick $mid[0] $mid[1] -Overlay $ov -NoMove
                $gone = Wait-RealCard $ov 3000 -Until { param($w) @($w | Where-Object { $_.Hwnd -eq $pl.Hwnd }).Count -eq 0 }
                Check 'panel-lines-plate.1' ([bool]$gone -and (& $dismissed) -eq $k0 + 1 -and $f.Tag.Downs -eq $d0) "a real click on the card puts the line away (gone $([bool]$gone); line dismissed lines $k0 -> $(& $dismissed); the window under got $($f.Tag.Downs - $d0) downs)"
            } else { Check 'panel-lines-plate.1' $false 'a third line came for the click' }
            Remove-RealForms
            Hand $id 'by eye: plate shot plate.png (the line''s card beside the panel)'
        } finally { Finish-Real }
    } }

Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class RealCur {
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct CURSORINFO { public int cbSize; public int flags; public IntPtr hCursor; public POINT pt; }
    [DllImport("user32.dll")] static extern bool GetCursorInfo(ref CURSORINFO ci);
    [DllImport("user32.dll")] static extern IntPtr LoadCursor(IntPtr inst, IntPtr id);
    public static string Shape() {
        CURSORINFO ci = new CURSORINFO(); ci.cbSize = Marshal.SizeOf(typeof(CURSORINFO));
        if (!GetCursorInfo(ref ci)) return "?";
        int[] ids = { 32512, 32646, 32645, 32644, 32649, 32642, 32643, 32513, 32515 };
        string[] names = { "arrow", "sizeall", "sizens", "sizewe", "hand", "sizenwse", "sizenesw", "ibeam", "cross" };
        for (int i = 0; i < ids.Length; i++) if (LoadCursor(IntPtr.Zero, new IntPtr(ids[i])) == ci.hCursor) return names[i];
        return "other:" + ci.hCursor.ToInt64().ToString("x");
    }
}
'@

$sc['panel-bar.real'] = @{ What = 'Panel view''s bar and edges by the real pointer - hud-bar.2 / panel-bar-settings.1 (a rest on a bar button brings its tooltip, off it goes; the cursor a four-way arrow on the bar''s strip and a plain arrow on a button; the 30% look), panel-bar-settings.1 (a rest brings the edges, a quick sweep across does not), .2 (a jittering rest keeps one chip), panel-edge-resize.1 (the resize cursor and blue line on the top and bottom edges and their ends at the corners, nothing on the sides)'; Run = {
        $id = 'panel-bar.real'
        if (Test-RealSkip $id) { return }
        try {
            $rows = @((New-LiveRow -Title 'bar one' -Status idle -Project 'b1'), (New-LiveRow -Title 'bar two' -Status idle -Project 'b2'))
            $ov = New-RealRig 'panel-bar' $rows -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $pw = $ov.Base | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            $edgesOf = { param($w) @($w | Where-Object { $_.X -eq $pw.X - 5 -and $_.Y -eq $pw.Y - 5 }) | Select-Object -First 1 }
            $away = { Move-RealPointer 300 700 -Overlay $ov; $null = Wait-RealCard $ov 3000 -Until { param($w) @(Get-RealNew $ov $w).Count -eq 0 }; Wait-RealMs 400 $ov }
            # tips: a rest on a button, the pointer come from above the bar
            $btn = [ordered]@{ fold = 635; gear = 661; min = 687; max = 717; close = 745 }
            $tipOf = { param($w, $x) @($w | Where-Object { $_.Y -eq 292 -and $_.X -eq $x -and $_.H -ge 20 -and $_.H -lt 60 }) | Select-Object -First 1 }
            $miss = @()
            foreach ($k in $btn.Keys) {
                for ($r = 0; $r -lt 2; $r++) {
                    & $away
                    Move-RealPointer $btn[$k] 200 -Overlay $ov
                    Wait-RealMs 300 $ov
                    Move-RealPointer $btn[$k] 267 -Steps 6 -Overlay $ov
                    $x = $btn[$k]
                    $w = Wait-RealCard $ov 2500 -Until { param($w) $null -ne (& $tipOf $w $x) }
                    if (-not $w) { $miss += "$k#$r" }
                    elseif ($r -eq 0) {
                        $tw = & $tipOf $w $x; $b = Save-RealWin $ov $tw "tip-$k"; if ($b) { $b.Dispose() }
                        if ($k -eq 'max') {
                            Move-RealPointer 300 700 -Overlay $ov
                            $gone = Wait-RealCard $ov 2000 -Until { param($w) $null -eq (& $tipOf $w $x) }
                            Check 'hud-bar.2' ([bool]$gone) 'negative: the pointer off the bar, the tip goes'
                        }
                    }
                }
            }
            Check 'hud-bar.2' ($miss -notcontains 'max#0' -and $miss -notcontains 'max#1') "a real rest on the bar's console button brings its tooltip under the pointer (missed: $($miss -join ', '))"
            Check 'panel-bar-settings.1' ($miss.Count -eq 0) "a real rest on each bar button brings its tooltip, two rests each ($($miss.Count) of $(2 * $btn.Count) missed: $($miss -join ', '))"
            # the same rest come at from the panel's body below, or from the side
            $miss2 = @()
            foreach ($k in 'gear', 'max', 'close') {
                foreach ($from in @(@($btn[$k], 330), @(820, 267))) {
                    & $away
                    Move-RealPointer $from[0] $from[1] -Overlay $ov
                    Wait-RealMs 800 $ov
                    Move-RealPointer $btn[$k] 267 -Steps 6 -Overlay $ov
                    $x = $btn[$k]
                    $w = Wait-RealCard $ov 2500 -Until { param($w) $null -ne (& $tipOf $w $x) }
                    if (-not $w) { $miss2 += "$k from $($from -join ',')" }
                }
            }
            Check 'panel-bar-settings.1' ($miss2.Count -eq 0) "a real rest on a bar button come at from the panel's body or from the side brings its tooltip too ($($miss2.Count) of 6 missed: $($miss2 -join '; '))"
            # the cursor's shape
            & $away
            Move-RealPointer 615 200 -Overlay $ov; Move-RealPointer 615 267 -Steps 6 -Overlay $ov; Wait-RealMs 600 $ov
            $sStrip = [RealCur]::Shape()
            Move-RealPointer 661 267 -Steps 4 -Overlay $ov; Wait-RealMs 600 $ov
            $sGear = [RealCur]::Shape()
            Check 'panel-bar-settings.1' ($sStrip -eq 'sizeall' -and $sGear -eq 'arrow') "the real cursor: '$sStrip' on the bar's strip (four-way), '$sGear' on the gear"
            & $away
            $sOff = [RealCur]::Shape()
            Check 'panel-bar-settings.1' ($sOff -ne 'sizeall') "negative: off the panel the cursor is the desktop's ('$sOff')"
            # the edges' line: a rest on the top edge brings it, a quick sweep across the top and bottom edges does not
            $lineOf = { param($w) $e = & $edgesOf $w; if (-not $e) { return 0 }; $bm = Save-LiveCapture $e.Hwnd $null; if (-not $bm) { return 0 }; try { Get-ColorCount $bm @(93, 245, 254) 30 } finally { $bm.Dispose() } }
            & $away
            Move-RealPointer 685 205 -Overlay $ov; Wait-RealMs 600 $ov
            $most = 0
            for ($i = 1; $i -le 10; $i++) {
                $ny = 205 + 27 * $i
                Assert-RealUserAway; Assert-RealNotUsers 685 $ny
                [RealIn]::MoveTo(685, $ny); $script:RealLast = Get-RealCursor; Wait-RealMs 15 $ov
                $n = & $lineOf @(Get-RealWins $ov); if ($n -gt $most) { $most = $n }
            }
            Wait-RealMs 1200 $ov
            $after = & $lineOf @(Get-RealWins $ov)
            Check 'panel-bar-settings.1' ($most -lt 20 -and $after -lt 20) "negative: a 150 ms real sweep down across the top and bottom edges draws no edge line (most $most line pixels during, $after after)"
            & $away
            Move-RealPointer 685 205 -Overlay $ov; Wait-RealMs 300 $ov
            Move-RealPointer 685 247 -Steps 4 -Overlay $ov
            $w = Wait-RealCard $ov 2500 -Until { param($w) (& $lineOf $w) -ge 100 }
            Check 'panel-bar-settings.1' ([bool]$w) "a real rest on the top edge draws its line ($(& $lineOf @(Get-RealWins $ov)) line pixels)"
            # .2: a jittering rest on a row keeps one chip
            & $away
            $p = Get-RealPanelRowH $ov 0
            Move-RealPointer $p[0] $p[1] -Overlay $ov
            $chipOf = { param($w) @(Get-RealNew $ov $w | Where-Object { $_.H -lt 60 -and $_.W -ge 100 -and $_.Y -gt 300 }) | Select-Object -First 1 }
            $c0 = $null; $w = Wait-RealCard $ov 3000 -Until { param($w) $null -ne (& $chipOf $w) }
            if ($w) { $c0 = & $chipOf $w }
            $looks = New-Object System.Collections.ArrayList
            for ($i = 0; $i -lt 30; $i++) {
                $dx = if ($i % 2) { 2 } else { -2 }; $dy = if ([int][Math]::Floor($i / 2) % 2) { 2 } else { -2 }
                Assert-RealUserAway; [RealIn]::MoveTo($p[0] + $dx, $p[1] + $dy); $script:RealLast = Get-RealCursor
                Wait-RealMs 100 $ov
                $c = & $chipOf @(Get-RealWins $ov)
                $null = $looks.Add($(if ($c) { "$($c.Hwnd) $($c.X),$($c.Y)" } else { 'none' }))
            }
            $kinds = @($looks | Select-Object -Unique)
            Check 'panel-bar-settings.2' ($c0 -and $kinds.Count -eq 1 -and $kinds[0] -ne 'none') "a real 2 px jitter every 100 ms for 3 s on a row keeps one chip in all $($looks.Count) looks ($($kinds -join ' | '))"
            $p1 = Get-RealPanelRowH $ov 1
            Move-RealPointer $p1[0] $p1[1] -Steps 4 -Overlay $ov
            $w = Wait-RealCard $ov 3000 -Until { param($w) $c = & $chipOf $w; $c -and $c0 -and $c.Y -ne $c0.Y }
            Check 'panel-bar-settings.2' ([bool]$w) 'negative: moved to the second row the chip moves to it'
            # panel-edge-resize.1: cursor and line on the edges (the sides first, then the edges, then the sides again)
            $shapes = [ordered]@{}; $lines = [ordered]@{}
            $spots = [ordered]@{ left = @(597, 340); right = @(772, 340); top = @(685, 247); bottom = @(685, 431); topleft = @(597, 247); bottomright = @(772, 431); middle = @(685, 340); left2 = @(597, 340); right2 = @(772, 340) }
            foreach ($k in $spots.Keys) {
                & $away
                Move-RealPointer 685 340 -Overlay $ov
                $null = Wait-RealCard $ov 2500 -Until { param($w) $null -ne (& $edgesOf $w) }
                Move-RealPointer $spots[$k][0] $spots[$k][1] -Steps 4 -Overlay $ov
                Wait-RealMs 1500 $ov
                $shapes[$k] = [RealCur]::Shape()
                # on the screen (the edges window's own capture keeps an old line): the line's colour in the top and bottom bands
                $sp = Save-RealScreen @(580, 230, 210, 220) "edge-$k-screen"
                $bm = [Drawing.Bitmap]::new($sp)
                try { $lines[$k] = @([RealPix]::Count($bm, 30, 13, 150, 11, 93, 245, 254, 40), [RealPix]::Count($bm, 30, 192, 150, 14, 93, 245, 254, 40)) } finally { $bm.Dispose() }
            }
            $base = $lines.left
            $raw = ($lines.Keys | ForEach-Object { "$_ $($lines[$_] -join '/')" }) -join ', '
            Write-Host "INFO panel-edge-resize.1 : the line's colour in the top/bottom bands on screen: $raw"
            # a band's line: its count over the bare border's (the first rest on the left side)
            $tb = @{}; foreach ($k in @($lines.Keys)) { $tb[$k] = @(($lines[$k][0] - $base[0]), ($lines[$k][1] - $base[1])) }
            foreach ($k in @($lines.Keys)) { $lines[$k] = [Math]::Max($tb[$k][0], $tb[$k][1]) }
            Write-Host "INFO panel-edge-resize.1 : cursor / line pixels: $(($shapes.Keys | ForEach-Object { "$_ $($shapes[$_]) $($lines[$_])" }) -join ', ')"
            Check 'panel-edge-resize.1' ($shapes.top -eq 'sizens' -and $shapes.bottom -eq 'sizens' -and $tb.top[0] -ge 100 -and $tb.bottom[1] -ge 100) "a real rest on the top and bottom edges: the up-down resize cursor ($($shapes.top), $($shapes.bottom)) and the line on that edge (top band +$($tb.top[0]), bottom band +$($tb.bottom[1]) px)"
            Check 'panel-edge-resize.1' ($shapes.left -ne 'sizens' -and $shapes.right -ne 'sizens' -and $shapes.left2 -ne 'sizens' -and $shapes.right2 -ne 'sizens') "the sides: no resize cursor ($($shapes.left), $($shapes.right); after the edges $($shapes.left2), $($shapes.right2))"
            Check 'panel-edge-resize.1' ($lines.left -lt 20 -and $lines.right -lt 20 -and $lines.left2 -lt 20 -and $lines.right2 -lt 20) "the sides: no line ($($lines.left), $($lines.right) px; after the edges $($lines.left2), $($lines.right2) px)"
            # the strips run the window's whole width, so a corner is the end of the top or bottom edge (controls.rs, the_panels_corners_are_the_ends_of_the_top_and_bottom_strips)
            Check 'panel-edge-resize.1' ($shapes.topleft -eq 'sizens' -and $shapes.bottomright -eq 'sizens') "the corners are the ends of the top and bottom edges: the same resize cursor ($($shapes.topleft), $($shapes.bottomright))"
            Check 'panel-edge-resize.1' ($lines.middle -lt 20) "negative: a rest in the middle draws no line ($($lines.middle) px)"
            # the 30% look
            & $away
            Write-LiveSnap $ov.Sandbox -Config @{ opacity = 0.3 }
            Wait-RealMs 1500 $ov
            $null = Save-RealScreen @(560, 210, 260, 260) 'opacity-30-screen'
            Hand $id 'by eye: panel-bar shots tip-*, edge-top/bottom (the blue line), opacity-30-screen (the 30% look)'
        } finally { Finish-Real }
    } }

$sc['panel-drag.real'] = @{ What = 'Panel view by real press and keys - panel-window-styles.1 (a click on a row is the panel''s and typing stays in the window you were in), panel-click-through.1 (a click on the body reaches nothing under it; beside the panel it does), panel-swipe-delete.1 (Esc springs an open row back; a working chat''s bin is faint), panel-tiles.2 (the bottom edge dragged follows the pointer; a body drag leaves the height), panel-move-placement.1 (the bar dragged to the left edge, the place kept over a restart)'; Run = {
        $id = 'panel-drag.real'
        if (Test-RealSkip $id) { return }
        try {
            $idle = New-LiveRow -Title 'drag idle' -Status idle -Project 'dr1'
            $busy = New-LiveRow -Title 'drag busy' -Status busy -Project 'dr2' -Prompt 'working'
            $ov = New-RealRig 'panel-drag' @($idle, $busy) -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $pw = $ov.Base | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            $panelNow = { @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $pw.Hwnd }) | Select-Object -First 1 }
            $away = { Move-RealPointer 300 700 -Overlay $ov; $null = Wait-RealCard $ov 3000 -Until { param($w) @(Get-RealNew $ov $w).Count -eq 0 }; Wait-RealMs 400 $ov }
            # panel-window-styles.1: the typing window keeps the foreground and its keys over a click on a row
            $t = New-RealForm @(900, 560, 320, 120) 'typing target'
            $front = Set-RealFront $t.Handle
            # Windows' foreground lock may refuse Set-RealFront: a real click on the run's own window takes it
            if (-not $front) { Invoke-RealClick 1060 620 -Overlay $ov; Wait-RealMs 300 $ov; $front = ([RealIn]::Foreground())[0] -eq $t.Handle.ToInt64() }
            Check 'panel-window-styles.1' $front 'the typing window has the real foreground'
            $p = Get-RealPanelRowH $ov 0
            Move-RealPointer $p[0] $p[1] -Overlay $ov
            Wait-RealMs 1200 $ov
            $n0 = @(Get-HostCmds $ov -NoCard).Count; $l0 = (Test-RealOpened $ov 0).Log
            Invoke-RealClick $p[0] $p[1] -Overlay $ov -NoMove
            Wait-RealMs 1200 $ov
            $o = Test-RealOpened $ov $n0
            $fg = [RealIn]::Foreground()
            Check 'panel-window-styles.1' ($o.Log -gt $l0 -and $fg[0] -eq $t.Handle.ToInt64()) "a real click on a row is the panel's (native opens $l0 -> $($o.Log); verbs $($o.Cmds -join ' | ')) and the typing window keeps the foreground (fg $($fg[0]), the window $($t.Handle.ToInt64()))"
            if ($fg[0] -eq $t.Handle.ToInt64()) {
                foreach ($ch in 'a', 'b', 'c') { Send-RealKey $ch -Overlay $ov }
                Wait-RealMs 400 $ov
                Check 'panel-window-styles.1' ((Get-RealFormText $t) -eq 'abc') "typed on the real keyboard after the click, 'abc' lands in the typing window ('$(Get-RealFormText $t)')"
            }
            & $away
            $n0 = @(Get-HostCmds $ov -NoCard).Count; $l0 = (Test-RealOpened $ov 0).Log
            Invoke-RealClick 1000 640 -Overlay $ov
            Wait-RealMs 700 $ov
            $o = Test-RealOpened $ov $n0
            Check 'panel-window-styles.1' ($o.Cmds.Count -eq 0 -and $o.Log -eq $l0 -and ([RealIn]::Foreground())[0] -eq $t.Handle.ToInt64()) "negative: a click on the typing window itself: it keeps the foreground, the panel does nothing ($($o.Cmds -join ' | '))"
            Remove-RealForms
            # panel-click-through.1: a click on the body reaches nothing under it; beside the panel it does
            & $away
            $u = New-RealForm @(560, 230, 260, 230) 'under the panel'
            Wait-RealMs 300 $ov
            $p = Get-RealPanelRowH $ov 1
            Move-RealPointer $p[0] $p[1] -Overlay $ov
            Wait-RealMs 1200 $ov
            $d0 = $u.Tag.Downs
            $wp = [RealIn]::Under($p[0], $p[1])
            Invoke-RealClick $p[0] $p[1] -Overlay $ov -NoMove
            Wait-RealMs 600 $ov
            Check 'panel-click-through.1' ($u.Tag.Downs -eq $d0 -and $wp[1] -eq $ov.Pid) "a real click on a row's body reaches nothing under it ($($u.Tag.Downs - $d0) downs; the window at the point is pid $($wp[1]), the overlay's $($ov.Pid))"
            & $away
            $d0 = $u.Tag.Downs
            Invoke-RealClick 800 440 -Overlay $ov
            Wait-RealMs 400 $ov
            Check 'panel-click-through.1' ($u.Tag.Downs -eq $d0 + 1) "negative: a real click beside the panel reaches the window under ($($u.Tag.Downs - $d0) downs)"
            Remove-RealForms
            # panel-swipe-delete.1: Esc springs an open row back; the working chat's bin is faint
            & $away
            $f = New-RealForm @(900, 560, 320, 120) 'esc target'
            if (-not (Set-RealFront $f.Handle)) { Invoke-RealClick 1060 620 -Overlay $ov; Wait-RealMs 300 $ov }
            $reds = @{}
            foreach ($i in 0, 1) {
                & $away
                $p = Get-RealPanelRowH $ov $i
                Invoke-RealDrag $p[0] $p[1] ($p[0] - 110) $p[1] -Steps 14 -Overlay $ov
                Wait-RealMs 1000 $ov
                $pn = & $panelNow
                $bm = Save-RealWin $ov $pn "swipe-row$i"
                $reds[$i] = if ($bm) { $r = Find-RealRed $pn $bm; if ($r) { $r[2] } else { 0 } } else { 0 }
                $dim = if ($bm) { [RealPix]::Count($bm, 0, 0, $bm.Width, $bm.Height, 120, 40, 40, 45) } else { 0 }
                Write-Host "INFO panel-swipe-delete.1 : row $i swiped open: $($reds[$i]) bright red px, $dim dark red px"
                if ($i -eq 0 -and $reds[0]) {
                    Move-RealPointer 300 700 -Overlay $ov
                    Wait-RealMs 400 $ov
                    $front = (Test-RealForeground).Ok
                    if ($front) { Send-RealKey 0x1B -Overlay $ov }
                    Wait-RealMs 1200 $ov
                    $b2 = Save-RealWin $ov (& $panelNow) 'swipe-esc'
                    $r2 = if ($b2) { Find-RealRed (& $panelNow) $b2 } else { $null }
                    Check 'panel-swipe-delete.1' ($front -and -not $r2) "a real Esc springs the open row back (foreground the run's: $front; red after: $(if ($r2) { $r2[2] } else { 0 }))"
                    if ($b2) { $b2.Dispose() }
                }
                if ($bm) { $bm.Dispose() }
                # put it back: a click away
                Move-RealPointer 300 700 -Overlay $ov
                if (-not (Test-RealForeground).Ok) { $null = Set-RealFront $f.Handle }
                Send-RealKey 0x1B -Overlay $ov
                Wait-RealMs 800 $ov
            }
            Check 'panel-swipe-delete.1' ($reds[0] -gt 30 -and $reds[1] -lt $reds[0]) "the working chat's bin is faint: $($reds[1]) bright red px against the idle one's $($reds[0])"
            $cmds = @(Get-HostCmds $ov -NoCard | Where-Object { $_ -match '^delete' })
            Check 'panel-swipe-delete.1' ($cmds.Count -eq 0) "negative: no delete sent by the swipes alone ($($cmds -join ' | '))"
            Remove-RealForms
            # panel-tiles.2: the bottom edge dragged 80 px follows the pointer (the snapshot has Recent lines to take; the host stand-in only records the verb)
            Write-LiveSnap $ov.Sandbox -Recent @(foreach ($i in 1..8) { New-LiveRow -Title "recent $i" -Status idle -Project "rc$i" }) -Config @{ recent = 2 }
            & $away
            Wait-RealMs 1500 $ov
            $n0 = @(Get-HostCmds $ov -NoCard).Count
            $p0 = & $panelNow
            $by = $p0.Y + $p0.H + 2
            Move-RealPointer 685 340 -Overlay $ov; Wait-RealMs 600 $ov
            Move-RealPointer 685 $by -Steps 4 -Overlay $ov; Wait-RealMs 1200 $ov
            Write-Host "INFO panel-tiles.2 : at the bottom edge ($by) the cursor is $([RealCur]::Shape()); windows $((@(Get-RealWins $ov) | ForEach-Object { "$($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; ')"
            $null = Save-RealScreen @(560, ($by - 200), 260, 260) 'edge-drag-before'
            $track = New-Object System.Collections.ArrayList
            $look = { $w = & $panelNow; $c = Get-RealCursor; if ($w) { $null = $track.Add("$($c[1] - $by):$($w.H - $p0.H)") } }
            Invoke-RealDrag 685 $by 685 ($by + 80) -Steps 8 -StepMs 60 -Overlay $ov -Tick $look
            Wait-RealMs 800 $ov
            $p1 = & $panelNow
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Write-Host "INFO panel-tiles.2 : pointer:height change during the drag: $(@($track | Select-Object -Unique) -join ' '); verbs: $($cmds -join ' | ')"
            Check 'panel-tiles.2' ($p1.H -gt $p0.H + 40 -and $p1.Y -eq $p0.Y) "the bottom edge dragged 80 px down by the real mouse: the panel $($p0.H) -> $($p1.H) px tall, its top kept ($($p0.Y) -> $($p1.Y))"
            & $away
            $p0 = & $panelNow
            $p = Get-RealPanelRowH $ov 0
            Invoke-RealDrag $p[0] $p[1] $p[0] ($p[1] + 40) -Steps 8 -Overlay $ov
            Wait-RealMs 800 $ov
            $p1 = & $panelNow
            Check 'panel-tiles.2' ($p1.H -eq $p0.H) "negative: a drag from the body leaves the height ($($p0.H) -> $($p1.H); the panel moved $($p0.X),$($p0.Y) -> $($p1.X),$($p1.Y))"
            # panel-move-placement.1: the bar's strip dragged to the left edge
            & $away
            $p0 = & $panelNow
            $sx = $p0.X + 15; $sy = $p0.Y + 17
            Move-RealPointer $sx ($p0.Y - 40) -Overlay $ov; Wait-RealMs 300 $ov
            Move-RealPointer $sx $sy -Steps 4 -Overlay $ov; Wait-RealMs 800 $ov
            Invoke-RealDrag $sx $sy 2 $sy -Steps 20 -HoldMs 400 -Overlay $ov
            Wait-RealMs 1500 $ov
            $p1 = & $panelNow
            Check 'panel-move-placement.1' ($p1.X -le 10 -and $p1.Y -eq $p0.Y) "the bar dragged by the real mouse to the left edge: the panel $($p0.X),$($p0.Y) -> $($p1.X),$($p1.Y)"
            $null = Save-RealScreen @(0, ($p1.Y - 20), 260, ($p1.H + 40)) 'left-edge-screen'
            $sf = Join-Path $ov.Sandbox.Data 'overlay-state.json'
            $st = if (Test-Path $sf) { Get-Content $sf -Raw | ConvertFrom-Json } else { $null }
            Write-Host "INFO panel-move-placement.1 : overlay-state.json $(if ($st) { $st | ConvertTo-Json -Compress })"
            & $away
            $sb = $ov.Sandbox
            Stop-RealRig $ov
            Wait-RealMs 800
            $ov2 = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -NoDrive -Seen
            Set-RealPids @($ov2.Pid, $PID)
            $null = $script:RealRigs.Add($ov2)
            $null = Wait-LiveLog $ov2.LogFile 'ui: shown' -Timeout 30000 -Overlay $ov2
            Wait-RealMs 3000 $ov2
            $p2 = @(Get-RealWins $ov2) | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            Check 'panel-move-placement.1' ($p2 -and $p2.X -eq $p1.X -and $p2.Y -eq $p1.Y) "restarted on the same data: the panel stands where the drag left it ($($p1.X),$($p1.Y) -> $(if ($p2) { "$($p2.X),$($p2.Y)" }))"
            Hand $id 'by eye: panel-drag shots swipe-row0 / swipe-row1 (the faint bin), left-edge-screen (the bar at the edge)'
        } finally { Finish-Real }
    } }

$sc['char.look'] = @{ What = 'discovery: Character view''s windows and the stage''s region (which points are the overlay''s, by WindowFromPoint), no input'; Run = {
        $id = 'char.look'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            $ov = New-RealRig 'char-look' @($c.Values) -Header @{ usage = @((New-CardUsage -Percent 42)) }
            foreach ($w in @(Get-RealWins $ov)) {
                Write-Host "win $($w.Hwnd) $($w.X),$($w.Y) $($w.W)x$($w.H)"
                $b = Save-RealWin $ov $w "win-$($w.X)-$($w.Y)"; if ($b) { $b.Dispose() }
            }
            $st = @(Get-RealWins $ov | Where-Object { $_.X -lt 1000 -and $_.H -gt 300 }) | Select-Object -First 1
            $lines = @()
            for ($y = $st.Y; $y -lt $st.Y + $st.H; $y += 15) {
                $l = ''
                for ($x = $st.X; $x -lt $st.X + $st.W; $x += 10) { $u = [RealIn]::Under($x, $y); $l += $(if ($u[1] -eq $ov.Pid) { '#' } else { '.' }) }
                $lines += "{0,4} $l" -f $y
            }
            Write-Host "stage $($st.X),$($st.Y) $($st.W)x$($st.H); x step 10 from $($st.X), y step 15"
            $lines | ForEach-Object { Write-Host $_ }
            $null = Save-RealScreen @(($st.X - 20), ($st.Y - 20), ($st.W + 40), ($st.H + 40)) 'stage-screen'
            Check $id $false 'discovery only'
        } finally { Finish-Real }
    } }

$sc['char.real'] = @{ What = 'Character view by the real mouse - character-lock-removed.1 (a locked state: the move cursor on the character, the lock gone after a drag), character-click-through.1 (a click in the stage''s rect off the character reaches the window under; on the character it does not), character-card-keys.1 (a click on the character opens the talk hub; Esc and a click elsewhere close it), character-view-live.2 (a right-click opens the menu at the pointer; a drag moves the character and the state follows)'; Run = {
        $id = 'char.real'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            # the tray: its keys (RegisterHotKey) are the hub's Esc; hotkeys not the live overlay's
            $ov = New-RealRig 'char' @($c.Values) -Tray -Config @{ hotkey = 'Ctrl+Alt+Shift+F11'; consoleHotkey = 'Ctrl+Alt+Shift+F10' } -Header @{ usage = @((New-CardUsage -Percent 42)) } -State @{ locked = $true; stageLocked = $true; hidden = $false; collapsed = $false }
            $stage = @(Get-RealWins $ov | Where-Object { $_.X -lt 1000 -and $_.H -gt 300 }) | Select-Object -First 1
            $stageNow = { @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $stage.Hwnd }) | Select-Object -First 1 }
            # the character's middle: the stage's own region, found by WindowFromPoint
            $pts = @(for ($y = $stage.Y; $y -lt $stage.Y + $stage.H; $y += 10) { for ($x = $stage.X; $x -lt $stage.X + $stage.W; $x += 10) { $u = [RealIn]::Under($x, $y); if ($u[1] -eq $ov.Pid) { , @($x, $y) } } })
            Check $id ($pts.Count -gt 20) "the character's region found: $($pts.Count) points"
            if ($pts.Count -le 20) { return }
            $cx = [int](($pts | ForEach-Object { $_[0] } | Measure-Object -Average).Average); $cy = [int](($pts | ForEach-Object { $_[1] } | Measure-Object -Average).Average)
            $gap = @(($stage.X + 25), ($stage.Y + 25))
            $sf = Join-Path $ov.Sandbox.Data 'overlay-state.json'
            $away = { Move-RealPointer 150 760 -Overlay $ov; Wait-RealMs 500 $ov }
            # character-lock-removed.1: the move cursor on the character of a locked state
            & $away
            Move-RealPointer $cx $cy -Overlay $ov; Wait-RealMs 800 $ov
            $shape = [RealCur]::Shape()
            $null = Save-RealScreen @(($stage.X), ($stage.Y), ($stage.W), ($stage.H)) 'locked-look'
            Check 'character-lock-removed.1' ($shape -eq 'sizeall') "the real cursor on the character of a locked state is the move cursor ('$shape')"
            # character-click-through.1: a click in the stage's rect off the character reaches the window under
            & $away
            $f = New-RealForm @(($stage.X + 5), ($stage.Y + 5), ($stage.W - 10), ($stage.H - 10)) 'under the stage'
            Wait-RealMs 300 $ov
            $d0 = $f.Tag.Downs
            $wp = [RealIn]::Under($gap[0], $gap[1])
            Invoke-RealClick $gap[0] $gap[1] -Overlay $ov
            Wait-RealMs 400 $ov
            Check 'character-click-through.1' ($f.Tag.Downs -eq $d0 + 1 -and $wp[1] -ne $ov.Pid) "a real click in the stage's rect off the character ($($gap -join ',')) lands on the window under it ($($f.Tag.Downs - $d0) downs; pid at the point $($wp[1]))"
            # character-card-keys.1: a click on the character opens the hub, not the window under
            $hubOf = { param($w) @(Get-RealNew $ov $w | Where-Object { $_.H -ge 60 -and $_.Hwnd -ne $f.Handle.ToInt64() }) | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1 }
            Move-RealPointer $cx $cy -Overlay $ov; Wait-RealMs 600 $ov
            $d0 = $f.Tag.Downs
            Invoke-RealClick $cx $cy -Overlay $ov -NoMove
            $w = Wait-RealCard $ov 4000 -Until { param($w) $null -ne (& $hubOf $w) }
            $hub = if ($w) { & $hubOf $w } else { $null }
            Check 'character-click-through.1' ($f.Tag.Downs -eq $d0) "negative: a real click on the character does not reach the window under ($($f.Tag.Downs - $d0) downs)"
            Check 'character-card-keys.1' ([bool]$hub) "a real click on the character opens the talk hub ($(if ($hub) { "$($hub.X),$($hub.Y) $($hub.W)x$($hub.H)" }))"
            if ($hub) {
                Wait-RealMs 1500 $ov
                $b = Save-RealWin $ov $hub 'hub'; if ($b) { $b.Dispose() }
                $null = Save-RealScreen @(($hub.X - 20), ($hub.Y - 20), ($hub.W + 40), ($hub.H + 40)) 'hub-screen'
                # Esc: whatever has the foreground now, it must be the run's
                $fg = Test-RealForeground
                Write-Host "INFO character-card-keys.1 : with the hub up the foreground is hwnd $($fg.Hwnd) pid $($fg.Pid) (the overlay $($ov.Pid), the form $($f.Handle.ToInt64()))"
                if ($fg.Ok) {
                    # Esc is read system-wide by a poll (dialog.rs shuts): a quick 60 ms tap first, then a 200 ms press
                    Send-RealKey 0x1B -Overlay $ov
                    $quick = Wait-RealCard $ov 1500 -Until { param($w) @($w | Where-Object { $_.Hwnd -eq $hub.Hwnd }).Count -eq 0 }
                    $gone = $quick
                    if (-not $quick) {
                        Send-RealKey 0x1B -HoldMs 200 -Overlay $ov
                        $gone = Wait-RealCard $ov 2500 -Until { param($w) @($w | Where-Object { $_.Hwnd -eq $hub.Hwnd }).Count -eq 0 }
                    }
                    Write-Host "INFO character-card-keys.1 : a 60 ms Esc tap closed the hub: $([bool]$quick); a 200 ms press: $(if ($quick) { 'not needed' } else { [bool]$gone })"
                    Check 'character-card-keys.1' ([bool]$gone) 'a real Esc, the pointer on the character, closes the hub'
                } else { Check 'character-card-keys.1' $false 'the foreground is not the run''s: no Esc sent' }
                # again, then a click elsewhere
                & $away
                Move-RealPointer $cx $cy -Overlay $ov; Wait-RealMs 600 $ov
                Invoke-RealClick $cx $cy -Overlay $ov -NoMove
                $w = Wait-RealCard $ov 4000 -Until { param($w) $null -ne (& $hubOf $w) }
                $hub = if ($w) { & $hubOf $w } else { $null }
                if ($hub) {
                    Wait-RealMs 800 $ov
                    Invoke-RealClick $gap[0] $gap[1] -Overlay $ov
                    $gone = Wait-RealCard $ov 2500 -Until { param($w) @($w | Where-Object { $_.Hwnd -eq $hub.Hwnd }).Count -eq 0 }
                    Check 'character-card-keys.1' ([bool]$gone) 'a real click elsewhere (the window under the stage) closes the hub'
                } else { Check 'character-card-keys.1' $false 'the hub came again' }
                # negative: Esc with no hub up changes nothing
                & $away
                if (-not (Set-RealFront $f.Handle)) { Invoke-RealClick $gap[0] $gap[1] -Overlay $ov; Wait-RealMs 300 $ov }
                $w0 = @(Get-RealWins $ov | ForEach-Object { "$($_.X),$($_.Y),$($_.W),$($_.H)" }) -join ';'
                if ((Test-RealForeground).Ok) { Send-RealKey 0x1B -Overlay $ov }
                Wait-RealMs 800 $ov
                $w1 = @(Get-RealWins $ov | ForEach-Object { "$($_.X),$($_.Y),$($_.W),$($_.H)" }) -join ';'
                Check 'character-card-keys.1' ($w0 -eq $w1) 'negative: Esc with no hub up changes no window'
            }
            # character-view-live.2: a right-click on the character opens the menu at the pointer
            & $away
            Move-RealPointer $cx $cy -Overlay $ov; Wait-RealMs 600 $ov
            Invoke-RealClick $cx $cy -Button right -Overlay $ov -NoMove
            $menuOf = { param($w) @(Get-RealNew $ov $w | Where-Object { $_.W -ge 250 -and $_.H -ge 150 -and $_.Hwnd -ne $f.Handle.ToInt64() }) | Select-Object -First 1 }
            $w = Wait-RealCard $ov 3000 -Until { param($w) $null -ne (& $menuOf $w) }
            $m = if ($w) { & $menuOf $w } else { $null }
            Check 'character-view-live.2' ($m -and [Math]::Abs($m.X - $cx) -le 40 -and [Math]::Abs($m.Y - $cy) -le 40) "a real right-click on the character opens the menu at the pointer ($cx,$cy): $(if ($m) { "$($m.X),$($m.Y) $($m.W)x$($m.H)" } else { 'none' })"
            if ($m) {
                $null = Save-RealScreen @(($m.X - 20), ($m.Y - 20), ($m.W + 40), ($m.H + 40)) 'menu-screen'
                Invoke-RealClick $gap[0] $gap[1] -Overlay $ov
                $null = Wait-RealCard $ov 2500 -Until { param($w) @($w | Where-Object { $_.Hwnd -eq $m.Hwnd }).Count -eq 0 }
            }
            # negative: a right-click off the character (the form under) opens no menu
            & $away
            $n0 = @(Get-RealNew $ov | Where-Object { $_.W -ge 250 -and $_.H -ge 150 }).Count
            Invoke-RealClick $gap[0] $gap[1] -Button right -Overlay $ov
            Wait-RealMs 1200 $ov
            $n1 = @(Get-RealNew $ov | Where-Object { $_.W -ge 250 -and $_.H -ge 150 }).Count
            Check 'character-view-live.2' ($n1 -eq $n0) "negative: a real right-click in the stage's rect off the character opens no menu ($n0 -> $n1)"
            Remove-RealForms
            # the drag: the character pressed and moved 100 px; the stage and the state follow, the lock gone
            & $away
            $s0 = & $stageNow
            $st0 = if (Test-Path $sf) { Get-Content $sf -Raw } else { '' }
            Move-RealPointer $cx $cy -Overlay $ov; Wait-RealMs 600 $ov
            $l0 = @((Read-LiveFile $ov.LogFile) -split "`r?`n").Count
            $wp = [RealIn]::Under($cx, $cy)
            Invoke-RealDrag $cx $cy ($cx + 100) ($cy + 40) -Steps 14 -Overlay $ov
            Wait-RealMs 1500 $ov
            $s1 = & $stageNow
            $ll = @((Read-LiveFile $ov.LogFile) -split "`r?`n" | Select-Object -Skip $l0 | Where-Object { $_ -match 'ui: ' -and $_ -notmatch 'ui slow' })
            Write-Host "INFO character-view-live.2 : the press point's window pid $($wp[1]) (the overlay $($ov.Pid)); log over the drag: $($ll -join ' | ')"
            $st1 = if (Test-Path $sf) { Get-Content $sf -Raw } else { '' }
            Write-Host "INFO character-view-live.2 : state before $st0"
            Write-Host "INFO character-view-live.2 : state after  $st1"
            # the press's first steps may go to the drag's start (seen: 100,40 / 86,34 / once 0,0 in three runs)
            Check 'character-view-live.2' ([Math]::Abs($s1.X - $s0.X - 100) -le 20 -and [Math]::Abs($s1.Y - $s0.Y - 40) -le 10) "a real drag of the character by 100,40 moves the stage by $($s1.X - $s0.X),$($s1.Y - $s0.Y)"
            Check 'character-view-live.2' ($st1 -ne $st0) 'overlay-state.json follows the drag'
            Check 'character-lock-removed.1' ($st1 -notmatch '"locked"\s*:\s*true' -and $st1 -notmatch '"stageLocked"\s*:\s*true') 'after the drag the state file has no locked / stageLocked'
            Hand $id 'by eye: char shots locked-look (no padlock or red edge), hub / hub-screen (the rows and turns), menu-screen (the menu at the pointer)'
        } finally { Finish-Real }
    } }

# overlay-scene.ps1's New-ScenePack: the default skin as 'twoturn', its poke line two turns
function New-RealScenePack {
    param($Sandbox)
    $dst = Join-Path $Sandbox.Data 'skins\twoturn'
    New-Item -ItemType Directory -Force $dst | Out-Null
    Copy-Item -Recurse -Force -Path (Join-Path (Get-LiveRoot) 'skins\default\*') -Destination $dst
    $enc = New-Object System.Text.UTF8Encoding($false)
    $lines = Join-Path $dst 'lines.json'
    $t = [IO.File]::ReadAllText($lines, $enc)
    $want = '{waiting} chats are waiting.'
    if ($t.IndexOf($want) -lt 0) { throw 'the default skin no longer has its poke line' }
    $t = [regex]::Replace($t, '"' + [regex]::Escape($want) + '"[^\]]*', '"Alpha part one.\nBeta part two."')
    [IO.File]::WriteAllText($lines, $t, $enc)
    $skin = Join-Path $dst 'skin.json'
    $s = [IO.File]::ReadAllText($skin, $enc)
    $s = $s.Replace('"id": "default"', '"id": "twoturn"').Replace('"name": "Sparky"', '"name": "Two turns"')
    [IO.File]::WriteAllText($skin, $s, $enc)
}

$sc['say.real'] = @{ What = 'speech-box.1 (a real click on the box twice puts the line away; a 1.5 s rest on the character pokes, 0.5 s does not), speech-box.2 / character-picker-keys.1 (the ask''s box: keys with the box not clicked pick nothing; clicked, Down and Up move the pick, Enter sends it; the plate over a white window)'; Run = {
        $id = 'say.real'
        if (Test-RealSkip $id) { return }
        try {
            $rows = @((New-LiveRow -Title 'cut one' -Status cutoff -Project 'c1'), (New-LiveRow -Title 'idle two' -Status idle -Project 'c2'))
            $ov = New-RealRig 'say' $rows -SceneSeam -State @{ skin = 'twoturn' } -Prep { param($sb) New-RealScenePack $sb }
            $logN = { param($re) @((Read-LiveFile $ov.LogFile) -split "`r?`n" | Where-Object { $_ -match $re }).Count }
            $stage = @(Get-RealWins $ov | Where-Object { $_.X -lt 1000 -and $_.H -gt 300 }) | Select-Object -First 1
            $pts = @(for ($y = $stage.Y; $y -lt $stage.Y + $stage.H; $y += 10) { for ($x = $stage.X; $x -lt $stage.X + $stage.W; $x += 10) { $u = [RealIn]::Under($x, $y); if ($u[1] -eq $ov.Pid) { , @($x, $y) } } })
            $cx = [int](($pts | ForEach-Object { $_[0] } | Measure-Object -Average).Average); $cy = [int](($pts | ForEach-Object { $_[1] } | Measure-Object -Average).Average)
            Check $id ($pts.Count -gt 20) "the character is at $cx,$cy ($($pts.Count) points)"
            $away = { Move-RealPointer 150 760 -Overlay $ov; Wait-RealMs 500 $ov }
            $boxOf = { param($w) @(Get-RealNew $ov $w | Where-Object { $_.H -ge 40 -and $_.W -ge 200 }) | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1 }
            # speech-box.1: a line up, two real clicks on its box
            & $away
            $null = Send-LiveScene $ov 'fire poke' -SettleMs 0
            $w = Wait-RealCard $ov 5000 -Until { param($w) $null -ne (& $boxOf $w) }
            $box = if ($w) { & $boxOf $w } else { $null }
            Check 'speech-box.1' ([bool]$box) "the line's box is up ($(if ($box) { "$($box.X),$($box.Y) $($box.W)x$($box.H)" }))"
            if ($box) {
                $b = Save-RealWin $ov $box 'line-box'; if ($b) { $b.Dispose() }
                # the box's own region (WindowFromPoint), a form under the rest so no click reaches a window not the run's
                $under = New-RealUnder $box
                Wait-RealMs 300 $ov
                $hits = @(for ($y = $box.Y + 2; $y -lt $box.Y + $box.H; $y += 6) { for ($x = $box.X + 2; $x -lt $box.X + $box.W; $x += 8) { $u = [RealIn]::Under($x, $y); if ($u[0] -eq $box.Hwnd) { , @($x, $y) } } })
                Write-Host "INFO speech-box.1 : the line's box takes clicks at $($hits.Count) of its points$(if ($hits.Count) { ", x $(($hits | ForEach-Object { $_[0] } | Measure-Object -Minimum -Maximum) | ForEach-Object { "$($_.Minimum)..$($_.Maximum)" }) y $(($hits | ForEach-Object { $_[1] } | Measure-Object -Minimum -Maximum) | ForEach-Object { "$($_.Minimum)..$($_.Maximum)" })" })"
                # the point nearest their middle: the plate's soft margin takes the pointer too, but no click there counts
                $hx = ($hits | ForEach-Object { $_[0] } | Measure-Object -Average).Average; $hy = ($hits | ForEach-Object { $_[1] } | Measure-Object -Average).Average
                $mid = if ($hits.Count) { $hits | Sort-Object { [math]::Abs($_[0] - $hx) + [math]::Abs($_[1] - $hy) } | Select-Object -First 1 } else { @(($box.X + [int]($box.W / 2)), ($box.Y + [int]($box.H / 2))) }
                # the scan took the line's time: a fresh line, the pointer already on its box's place
                $null = Wait-RealCard $ov 15000 -Until { param($w) @($w | Where-Object { $_.Hwnd -eq $box.Hwnd }).Count -eq 0 }
                Move-RealPointer $mid[0] $mid[1] -Overlay $ov; Wait-RealMs 300 $ov
                $null = Send-LiveScene $ov 'fire poke' -SettleMs 0
                $w = Wait-RealCard $ov 5000 -Until { param($w) $null -ne (& $boxOf $w) }
                if ($w) { $box = & $boxOf $w }
                Wait-RealMs 300 $ov
                $k0 = & $logN 'ui: line dismissed'
                Invoke-RealClick $mid[0] $mid[1] -Overlay $ov -NoMove
                Wait-RealMs 500 $ov
                $up1 = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $box.Hwnd }).Count -eq 1
                Invoke-RealClick $mid[0] $mid[1] -Overlay $ov -NoMove
                $gone = Wait-RealCard $ov 3000 -Until { param($w) @($w | Where-Object { $_.Hwnd -eq $box.Hwnd }).Count -eq 0 }
                Check 'speech-box.1' ($up1 -and [bool]$gone -and (& $logN 'ui: line dismissed') -eq $k0 + 1) "two real clicks on the box: up after the first ($up1), gone after the second ($([bool]$gone)), ui: line dismissed $k0 -> $(& $logN 'ui: line dismissed')"
                Remove-RealForms
            }
            # a rest on the character: 0.5 s says nothing, 1.5 s pokes
            & $away
            Wait-RealMs 2500 $ov
            $p0 = & $logN 'ui: line poke'
            Move-RealPointer $cx $cy -Overlay $ov; Wait-RealMs 500 $ov
            & $away
            Wait-RealMs 1500 $ov
            $p1 = & $logN 'ui: line poke'
            Check 'speech-box.1' ($p1 -eq $p0) "negative: a 0.5 s real rest on the character pokes nothing (ui: line poke $p0 -> $p1)"
            Move-RealPointer $cx $cy -Overlay $ov; Wait-RealMs 1500 $ov
            $null = Wait-RealCard $ov 2000 -Until { param($w) (& $logN 'ui: line poke') -gt $p1 }
            $p2 = & $logN 'ui: line poke'
            Check 'speech-box.1' ($p2 -gt $p1) "a 1.5 s real rest on the character pokes (ui: line poke $p1 -> $p2)"
            & $away
            $null = Wait-RealCard $ov 15000 -Until { param($w) $null -eq (& $boxOf $w) }
            # speech-box.2 / character-picker-keys.1: the ask's box
            $t = New-RealForm @(900, 600, 320, 100) 'typing target'
            $front = Set-RealFront $t.Handle
            if (-not $front) { Invoke-RealClick 1060 650 -Overlay $ov; Wait-RealMs 300 $ov; $front = ([RealIn]::Foreground())[0] -eq $t.Handle.ToInt64() }
            $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
            $ask = [ordered]@{ count = 1; restart = $false; keys = @($rows[0].key); titles = @('cut one'); cause = 'limit'; resetsAt = $now + 1800000; at = $now }
            Write-LiveSnap $ov.Sandbox -Header @{ ask = $ask }
            $w = Wait-RealCard $ov 20000 -Until { param($w) $null -ne (& $boxOf $w) }
            $box = if ($w) { & $boxOf $w } else { $null }
            Check 'speech-box.2' ([bool]$box) "the ask's box is up ($(if ($box) { "$($box.X),$($box.Y) $($box.W)x$($box.H)" }))"
            if ($box -and $front) {
                Wait-RealMs 7000 $ov
                $grab = { param($n) Save-RealWin $ov $box $n }
                $a0 = & $grab 'ask-0'
                $null = Save-RealScreen @(($box.X - 10), ($box.Y - 10), ($box.W + 20), ($box.H + 20)) 'ask-screen'
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                $x0 = Get-RealFormText $t
                foreach ($k in 0x28, 0x26, 0x0D) { Send-RealKey $k -Overlay $ov; Wait-RealMs 300 $ov }
                Send-RealKey '2' -Overlay $ov
                Wait-RealMs 800 $ov
                $a1 = & $grab 'ask-keys-unclicked'
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                $d = if ($a0 -and $a1) { (Get-LiveDiff $a0 $a1).Count } else { -1 }
                Check 'speech-box.2' ($d -eq 0) "negative: the keys with the box not clicked leave the pick where it was ($d px differ)"
                Check 'character-picker-keys.1' ($cmds.Count -eq 0 -and @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $box.Hwnd }).Count -eq 1) "negative: Down, Up, Enter and 2 on the real keyboard with the box not clicked pick nothing ($($cmds -join ' | ')); the box stays (its look changed by $d px); the typing window got '$((Get-RealFormText $t).Substring($x0.Length))'"
                # a real click on the box's line (its top, above the rows), then the keys
                $tx = @(($box.X + [int]($box.W / 2)), ($box.Y + 18))
                Move-RealPointer $tx[0] $tx[1] -Overlay $ov; Wait-RealMs 400 $ov
                Invoke-RealClick $tx[0] $tx[1] -Overlay $ov -NoMove
                Wait-RealMs 600 $ov
                $fg = Test-RealForeground
                Write-Host "INFO character-picker-keys.1 : after the click on the box's line the foreground is pid $($fg.Pid) (the overlay $($ov.Pid))"
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                $still = @(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $box.Hwnd }).Count -eq 1
                Check 'character-picker-keys.1' ($still -and $cmds.Count -eq 0) "a real click on the box's line picks nothing and the box stays ($still; $($cmds -join ' | '))"
                if ($still -and $fg.Ok) {
                    $b1 = & $grab 'ask-clicked'
                    Send-RealKey 0x28 -Overlay $ov; Wait-RealMs 500 $ov
                    $b2 = & $grab 'ask-down'
                    Send-RealKey 0x26 -Overlay $ov; Wait-RealMs 500 $ov
                    $b3 = & $grab 'ask-up'
                    $dq = if ($b1 -and $b3) { (Get-LiveDiff $b1 $b3).Count } else { -1 }
                    if ($dq -gt 50) {
                        # the 60 ms tap missed? a 200 ms press
                        if ($b3) { $b3.Dispose() }
                        Send-RealKey 0x26 -HoldMs 200 -Overlay $ov; Wait-RealMs 500 $ov
                        $b3 = & $grab 'ask-up-long'
                        Write-Host "INFO speech-box.2 : a 60 ms Up tap left the pick ($dq px from the first); a 200 ms press: $(if ($b1 -and $b3) { (Get-LiveDiff $b1 $b3).Count }) px from the first"
                    }
                    $dDown = if ($b1 -and $b2) { (Get-LiveDiff $b1 $b2).Count } else { -1 }
                    $dUp = if ($b1 -and $b3) { (Get-LiveDiff $b1 $b3).Count } else { -1 }
                    Check 'speech-box.2' ($dDown -gt 50 -and $dUp -lt $dDown) "clicked, a real Down moves the pick ($dDown px differ) and Up brings it back ($dUp px from the first)"
                    Send-RealKey 0x0D -Overlay $ov
                    $null = Wait-RealCard $ov 3000 -Until { param($w) @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0).Count -gt 0 }
                    $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                    Check 'character-picker-keys.1' (@($cmds -match '^ask-').Count -eq 1) "Enter sends the pick ($($cmds -join ' | '))"
                    foreach ($x in $b1, $b2, $b3) { if ($x) { $x.Dispose() } }
                }
                foreach ($x in $a0, $a1) { if ($x) { $x.Dispose() } }
            }
            # the plate over a white window: a line again, a white form under it
            Remove-RealForms
            & $away
            $null = Wait-RealCard $ov 8000 -Until { param($w) $null -eq (& $boxOf $w) }
            $null = Send-LiveScene $ov 'fire poke' -SettleMs 0
            $w = Wait-RealCard $ov 5000 -Until { param($w) $null -ne (& $boxOf $w) }
            $box = if ($w) { & $boxOf $w } else { $null }
            if ($box) {
                $wf = New-RealForm @(($box.X - 40), ($box.Y - 30), ($box.W + 80), ($box.H + 60)) 'white under the box'
                $wf.BackColor = [Drawing.Color]::White; $wf.Controls['typed'].BackColor = [Drawing.Color]::White
                Wait-RealMs 600 $ov
                $null = Save-RealScreen @(($box.X - 40), ($box.Y - 30), ($box.W + 80), ($box.H + 60)) 'line-over-white'
            }
            Hand $id 'by eye: say shots line-box, ask-screen, ask-down/ask-up (the gold pick), line-over-white (legible over white); Alt+F4 and the Alt+Tab list are not done (the kit refuses F4; Alt+Tab would bring the user''s windows)'
        } finally { Finish-Real }
    } }

function New-RealUsage {
    param([int]$Five = 40, [int]$Week = 20)
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    @(@{ provider = 'claude'; status = 'ok'; stale = $false; windows = @(
                @{ label = '5h'; percent = $Five; limited = ($Five -ge 100); severity = 'ok'; resetsAt = ($now + 5 * 3600000) },
                @{ label = 'week'; percent = $Week; limited = $false; severity = 'ok'; resetsAt = ($now + 3 * 86400000) }) })
}

# Character view at 40 %, then the 5 h window run out: the full screen (a window the size of the work area); $null if none came
function Show-RealFlat {
    param($Overlay, $Rows)
    Write-LiveSnap $Overlay.Sandbox -Rows $Rows -Header @{ usage = (New-RealUsage -Five 100 -Week 20) }
    $w = Wait-RealCard $Overlay 8000 -Until { param($w) @($w | Where-Object { $_.W -ge 1500 -and $_.H -ge 800 }).Count -ge 1 }
    if (-not $w) { return $null }
    @($w | Where-Object { $_.W -ge 1500 -and $_.H -ge 800 }) | Select-Object -First 1
}

$sc['flat.look'] = @{ What = 'discovery: the flatline full screen''s menu (where its picks stand), no input but the pointer parked'; Run = {
        $id = 'flat.look'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            $rows = @($c.Values)
            $ov = New-RealRig 'flat-look' $rows -Header @{ usage = (New-RealUsage -Five 40 -Week 20) }
            Move-RealPointer 960 900 -Overlay $ov
            $f = Show-RealFlat $ov $rows
            Write-Host "flat: $(if ($f) { "$($f.Hwnd) $($f.X),$($f.Y) $($f.W)x$($f.H)" } else { 'none' })"
            if ($f) {
                Wait-RealMs 7000 $ov
                $b = Save-RealWin $ov $f 'flat-7s'; if ($b) { $b.Dispose() }
            }
            Check $id $false 'discovery only'
        } finally { Finish-Real }
    } }

$sc['flat.real'] = @{ What = 'hud-flatline.1: the flatline full screen''s menu by the real mouse - REBOOT AT RESET, ASK PER CHAT and JACK OUT each sends its setting and the screen goes; a click off the menu picks nothing'; Run = {
        $id = 'flat.real'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            $rows = @($c.Values)
            $ov = New-RealRig 'flat' $rows -Header @{ usage = (New-RealUsage -Five 40 -Week 20) }
            $picks = [ordered]@{ 'REBOOT AT RESET' = @(350, 570); 'ASK PER CHAT' = @(330, 645); 'JACK OUT' = @(298, 717); 'off the menu' = @(1200, 400) }
            foreach ($k in $picks.Keys) {
                Write-LiveSnap $ov.Sandbox -Rows $rows -Header @{ usage = (New-RealUsage -Five 40 -Week 20) }
                Wait-RealMs 2500 $ov
                Move-RealPointer 960 900 -Overlay $ov
                $f = Show-RealFlat $ov $rows
                if (-not $f) { Check 'hud-flatline.1' $false "the full screen came for $k"; continue }
                Wait-RealMs 7000 $ov
                $n0 = @(Get-HostCmds $ov -NoCard).Count
                $p = $picks[$k]
                Move-RealPointer $p[0] $p[1] -Steps 10 -Overlay $ov
                Wait-RealMs 600 $ov
                $b = Save-RealWin $ov $f ("flat-hover-" + ($k -replace '\W', '')); if ($b) { $b.Dispose() }
                $u = [RealIn]::Under($p[0], $p[1]); $fg = Test-RealForeground
                Write-Host "INFO hud-flatline.1 : $k at $($p -join ','): under hwnd $($u[0]) pid $($u[1]) (flat $($f.Hwnd), overlay $($ov.Pid)); foreground pid $($fg.Pid); flat still $(@(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $f.Hwnd }).Count)"
                # the flat screen steps aside from itself for about a second now and then (the full-screen query): wait it out
                try { Invoke-RealClick $p[0] $p[1] -Overlay $ov -NoMove } catch {
                    if ("$_" -notmatch 'unsafe target') { throw }
                    $script:FlatGaps++
                    Write-Host "INFO hud-flatline.1 : $k - the flat screen was not under the pointer ($_); again in 1.5 s"
                    Wait-RealMs 1500 $ov
                    Invoke-RealClick $p[0] $p[1] -Overlay $ov -NoMove
                }
                $gone = Wait-RealCard $ov 5000 -Until { param($w) @($w | Where-Object { $_.Hwnd -eq $f.Hwnd }).Count -eq 0 }
                Wait-RealMs 800 $ov
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                if ($k -in 'off the menu', 'JACK OUT') {
                    Check 'hud-flatline.1' (@($cmds -match '^auto').Count -eq 0 -and [bool]$gone) "a real click $(if ($k -eq 'JACK OUT') { 'on JACK OUT' } else { 'off the menu (as JACK OUT)' }) sends no setting ($($cmds -join ' | ')) and the screen goes ($([bool]$gone))"
                } else {
                    Check 'hud-flatline.1' (@($cmds -match '^auto').Count -eq 1 -and [bool]$gone) "a real click on $k sends its setting ($($cmds -join ' | ')) and the screen goes ($([bool]$gone))"
                }
                if (-not $gone) { $null = Wait-RealCard $ov 70000 -Until { param($w) @($w | Where-Object { $_.Hwnd -eq $f.Hwnd }).Count -eq 0 } }
            }
            Hand $id 'by eye: flat shots flat-hover-* (the bracket on the item under the pointer); the Cut off row showing the pick, the tears and the red pips'
        } finally { Finish-Real }
    } }

$sc['flat.map'] = @{ What = 'discovery: which points of the flatline full screen are the overlay''s (WindowFromPoint), no input but the pointer parked'; Run = {
        $id = 'flat.map'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            $rows = @($c.Values)
            $ov = New-RealRig 'flat-map' $rows -Header @{ usage = (New-RealUsage -Five 40 -Week 20) }
            Move-RealPointer 960 900 -Overlay $ov
            $f = Show-RealFlat $ov $rows
            Write-Host "flat: $(if ($f) { "$($f.Hwnd) $($f.X),$($f.Y) $($f.W)x$($f.H)" } else { 'none' })"
            if ($f) {
                Wait-RealMs 7000 $ov
                foreach ($y in 0..35) {
                    $yy = $y * 30 + 5
                    $l = ''
                    foreach ($x in 0..63) { $u = [RealIn]::Under(($x * 30 + 5), $yy); $l += $(if ($u[1] -eq $ov.Pid) { if ($u[0] -eq $f.Hwnd) { '#' } else { '+' } } else { '.' }) }
                    Write-Host ("{0,4} $l" -f $yy)
                }
                foreach ($p in @(350, 570), @(330, 645), @(298, 717), @(1760, 1030)) {
                    $u = [RealIn]::Under($p[0], $p[1]); Write-Host "at $($p -join ','): hwnd $($u[0]) pid $($u[1])"
                }
                Write-Host "wins: $((Get-RealWins $ov | ForEach-Object { "$($_.Hwnd) $($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; ')"
            }
            Check $id $false 'discovery only'
        } finally { Finish-Real }
    } }

$sc['flat.probe'] = @{ What = 'discovery: how often a point of the flatline full screen is not the overlay''s (WindowFromPoint sampled for 12 s), no input but the pointer parked'; Run = {
        $id = 'flat.probe'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            $rows = @($c.Values)
            $ov = New-RealRig 'flat-probe' $rows -Header @{ usage = (New-RealUsage -Five 40 -Week 20) }
            Move-RealPointer 960 900 -Overlay $ov
            $f = Show-RealFlat $ov $rows
            Write-Host "flat: $(if ($f) { "$($f.Hwnd) $($f.X),$($f.Y) $($f.W)x$($f.H)" } else { 'none' })"
            if ($f) {
                $pts = @(@(350, 570), @(330, 645), @(298, 717), @(1200, 400), @(960, 900), @(100, 100))
                Wait-RealMs 7000 $ov
                if ($env:FLAT_HOVER) { Move-RealPointer 350 570 -Steps 10 -Overlay $ov }
                $t0 = [DateTimeOffset]::Now
                $miss = @{}; $n = 0; $first = @{}
                $sw = [Diagnostics.Stopwatch]::StartNew()
                $next = 0
                $was = $true; $runs = @()
                while ($sw.ElapsedMilliseconds -lt 40000) {
                    $u0 = [RealIn]::Under(350, 570); $is = $u0[0] -eq $f.Hwnd
                    if ($is -ne $was) { $runs += "$($sw.ElapsedMilliseconds + 7000) ms: $(if ($is) { 'flat' } else { "other hwnd $($u0[0]) / flat listed $(@(Get-RealWins $ov | Where-Object { $_.Hwnd -eq $f.Hwnd }).Count)" })"; $was = $is }
                    if ($sw.ElapsedMilliseconds -ge $next) { Write-LiveSnap $ov.Sandbox; $next = $sw.ElapsedMilliseconds + 700 }
                    $n++
                    foreach ($p in $pts) {
                        $u = [RealIn]::Under($p[0], $p[1])
                        if ($u[0] -ne $f.Hwnd) {
                            $k = $p -join ','
                            $miss[$k] = 1 + [int]$miss[$k]
                            if (-not $first[$k]) { $first[$k] = "$($sw.ElapsedMilliseconds) ms: hwnd $($u[0]) pid $($u[1])" }
                        }
                    }
                    [Windows.Forms.Application]::DoEvents()
                    Start-Sleep -Milliseconds 5
                }
                Write-Host "samples per point: $n"
                $runs | ForEach-Object { Write-Host "edge: $_" }
                Write-Host "sampling began $($t0.ToString('HH:mm:ss.fff'))"
                (Read-LiveFile $ov.LogFile) -split "`r?`n" | Select-Object -Last 40 | ForEach-Object { Write-Host "log: $_" }
                foreach ($p in $pts) { $k = $p -join ','; Write-Host "at ${k}: misses $([int]$miss[$k]) first $($first[$k])" }
            }
            Check $id $false 'discovery only'
        } finally { Finish-Real }
    } }

$sc['flat.hover'] = @{ What = 'hud-flatline.1: the pointer moves the bracket - a rest on each item, the menu copied from the screen (no clicks)'; Run = {
        $id = 'flat.hover'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            $rows = @($c.Values)
            $ov = New-RealRig 'flat-hover' $rows -Header @{ usage = (New-RealUsage -Five 40 -Week 20) }
            Move-RealPointer 960 900 -Overlay $ov
            $f = Show-RealFlat $ov $rows
            if (-not $f) { Check 'hud-flatline.1' $false 'the full screen came'; return }
            Wait-RealMs 7000 $ov
            # the picked item's words are gold (flatlined.rs PICKED), the rest red
            $gold = { param($y) $path = Save-RealScreen @(236, ($y - 14), 240, 28) 'gold-probe'; $b = New-Object Drawing.Bitmap $path; $n = 0; for ($i = 0; $i -lt $b.Width; $i++) { for ($j = 0; $j -lt $b.Height; $j++) { $p = $b.GetPixel($i, $j); if ($p.R -gt 200 -and $p.G -gt 190 -and $p.B -lt 190) { $n++ } } }; $b.Dispose(); $n }
            $asides = { @((Read-LiveFile $ov.LogFile) -split "`r?`n" | Where-Object { $_ -match 'out of its way' }).Count }
            $items = [ordered]@{ 'REBOOT AT RESET' = 570; 'ASK PER CHAT' = 645; 'JACK OUT' = 717 }
            foreach ($round in 1..6) {
                foreach ($k in $items.Keys) {
                    $y = $items[$k]
                    $s0 = & $asides
                    Move-RealPointer 320 $y -Steps 8 -Overlay $ov
                    Wait-RealMs 700 $ov
                    $u = [RealIn]::Under(320, $y)
                    $marks = foreach ($k2 in $items.Keys) { @{ k = $k2; n = (& $gold $items[$k2]) } }
                    $null = Save-RealScreen @(150, 500, 560, 260) ("menu-$round-" + ($k -replace '\W', ''))
                    $top = @($marks | Sort-Object { $_.n } -Descending)[0]
                    Check 'hud-flatline.1' ($top.k -eq $k -and $top.n -gt 50) "round ${round}: a real rest on $k puts the gold on it (gold px by item: $(($marks | ForEach-Object { "$($_.k)=$($_.n)" }) -join ', '); flat under: $($u[0] -eq $f.Hwnd); step-asides during the move and rest: $((& $asides) - $s0))"
                }
            }
            Move-RealPointer 960 900 -Overlay $ov
        } finally { Finish-Real }
    } }

$sc['vis.real'] = @{ What = 'visor-bend.1 at this display''s scale: the HUD at the screen''s left, centre and right (the windows copied for the eye), a real rest on a quest row grows its chip into the card; a rest on empty desktop brings none'; Run = {
        $id = 'vis.real'
        if (Test-RealSkip $id) { return }
        $wa = @(0, 0, 1920, 1080)
        $ps = 1.25
        $places = [ordered]@{ left = ($wa[0] + [int][Math]::Ceiling(262 * $ps) + 2); centre = [int]($wa[0] + $wa[2] / 2); right = ($wa[0] + $wa[2] - [int][Math]::Ceiling(136 * $ps) - 2) }
        foreach ($name in $places.Keys) {
            try {
                $c = New-RealCast
                $rows = @($c.Values)
                $ov = New-RealRig "vis-$name" $rows -Header @{ usage = @((New-CardUsage -Percent 42)) } -X $places[$name] -Y 200
                $wins = @(Get-RealWins $ov)
                Write-Host "INFO visor-bend.1 : [$name] x $($places[$name]): $(($wins | ForEach-Object { "$($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; ')"
                $in = @($wins | Where-Object { $_.X -lt $wa[0] -or $_.Y -lt $wa[1] -or $_.X + $_.W -gt $wa[2] -or $_.Y + $_.H -gt $wa[3] })
                Check 'visor-bend.1' ($wins.Count -ge 3 -and $in.Count -eq 0) "[$name] $($wins.Count) windows, all on the work area ($($in.Count) off)"
                foreach ($w in $wins) { $b = Save-RealWin $ov $w "$name-$($w.X)-$($w.Y)"; if ($b) { $b.Dispose() } }
                # the quests window: the biggest on the right half other than the stage
                $stage = @($wins | Where-Object { $_.H -gt 300 } | Sort-Object { [Math]::Abs(($_.X + $_.W / 2) - $places[$name]) }) | Select-Object -First 1
                $quests = @($wins | Where-Object { $_.Hwnd -ne $stage.Hwnd -and $_.H -gt 200 }) | Select-Object -First 1
                if (-not $quests) { Check 'visor-bend.1' $false "[$name] no quests window"; continue }
                # the window is click-through (its rows found by the pointer poll); the card comes with the host's model of the row
                # Get-RealQuestRow's: the stage at the right is further right than the quests, so the quests window from above
                $qx = [int]($quests.X + 112 * $ov.Px); $qy = [int]($quests.Y + 64 * $ov.Px)
                $key = $c.busy.key
                $m = New-CardModel -Project beta -Title 'quest busy' -Tool Bash -What 'build the relay'
                $baseH = @($ov.Base | ForEach-Object { $_.Hwnd })
                Move-RealPointer 150 760 -Overlay $ov; Wait-RealMs 800 $ov
                Move-RealPointer $qx $qy -Steps 10 -Overlay $ov
                $script:VisSizes = @(); $script:VisShot = $false; $t = [Diagnostics.Stopwatch]::StartNew()
                $null = Wait-RealCard $ov 5000 $key $m -Until { param($w)
                    $n = @(Get-RealNew $ov $w | Where-Object { $baseH -notcontains $_.Hwnd } | Sort-Object { $_.W * $_.H } -Descending) | Select-Object -First 1
                    $s = if ($n) { "$($n.W)x$($n.H)" } else { '-' }
                    if (-not $script:VisSizes.Count -or $script:VisSizes[-1].S -ne $s) { $script:VisSizes += [pscustomobject]@{ Ms = $t.ElapsedMilliseconds; S = $s; A = $(if ($n) { $n.W * $n.H } else { 0 }) } }
                    if ($n -and -not $script:VisShot) { $script:VisShot = $true; $null = Save-RealScreen @($n.X, $n.Y, $n.W, $n.H) "$name-card-0ms" }
                    $false }
                $sizes = $script:VisSizes
                $last = $sizes[-1]; $firstUp = @($sizes | Where-Object { $_.A -gt 0 }) | Select-Object -First 1
                $card = Get-RealCardWin $ov
                if ($card) { $null = Save-RealScreen @(($card.X - 10), ($card.Y - 10), ($card.W + 20), ($card.H + 20)) "$name-card-screen" }
                Check 'visor-bend.1' ($firstUp -and $card -and $card.H -ge 200) "[$name] a real rest on the first quest row ($qx,$qy) brings its card (the growth is drawn in a window of the card's full size; by eye: $name-card-0ms against $name-card-screen): $(($sizes | ForEach-Object { "$($_.Ms) ms $($_.S)" }) -join ' -> ')"
                # negative: a rest on empty desktop
                Move-RealPointer 150 760 -Overlay $ov
                $null = Wait-RealCard $ov 3000 -Until { param($w) @(Get-RealNew $ov $w).Count -eq 0 }
                Wait-RealMs 1500 $ov
                $left = @(Get-RealNew $ov)
                Check 'visor-bend.1' ($left.Count -eq 0) "[$name] negative: a 1.5 s real rest on empty desktop brings no chip or card ($(($left | ForEach-Object { "$($_.W)x$($_.H)" }) -join ', '))"
            } finally { Finish-Real }
        }
        Hand $id 'by eye: vis-<place> shots (the bend: flat centre, crisp text, nothing cut off) and <place>-card-screen; this display is 125 %, not the 100 % / 150 % the step names; no second monitor'
    } }

$sc['scene.real'] = @{ What = 'scene-director.3 by the real mouse and keyboard: tools/scenes/example.json played by the director in a console of its own (conhost), a real click on a reply takes its branch, a real Ctrl+C in the console stops the director and the scene ends'; Run = {
        $id = 'scene.real'
        if (Test-RealSkip $id) { return }
        $procs = New-Object System.Collections.ArrayList
        try {
            $py = @(Get-Command python -All -ErrorAction SilentlyContinue | Where-Object { $_.Source -and $_.Source -notmatch 'WindowsApps' } | ForEach-Object { $_.Source }) | Select-Object -First 1
            if (-not $py) { Check 'scene-director.3' $false 'no python'; return }
            $rows = @((New-LiveRow -Title 'host idle one' -Status idle -Project 'h1'), (New-LiveRow -Title 'host idle two' -Status idle -Project 'h2'))
            $ov = New-RealRig 'scene' $rows -SceneSeam
            $data = $ov.Sandbox.Data
            $argv = @("`"$py`"", '-I', '-X', 'utf8', "`"$(Join-Path (Get-LiveRoot) 'tools\overlay_scene.py')`"", "`"$(Join-Path (Get-LiveRoot) 'tools\scenes\example.json')`"", '--live', "`"$data`"")
            $con = Start-Process -FilePath (Join-Path $env:SystemRoot 'System32\conhost.exe') -ArgumentList $argv -PassThru
            $null = $procs.Add($con)
            # the console's window: conhost's own
            $cw = $null; $tw = [Diagnostics.Stopwatch]::StartNew()
            # the console window's owner reads as conhost or as the program in it
            $pyp = @()
            while (-not $cw -and $tw.ElapsedMilliseconds -lt 12000) {
                $pyp = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($con.Id)" | ForEach-Object { [int]$_.ProcessId })
                $cw = @(@($con.Id) + $pyp | ForEach-Object { [LiveWin]::Windows($_) } | Where-Object { $_.Class -eq 'ConsoleWindowClass' -and $_.W -gt 100 }) | Select-Object -First 1
                Wait-RealMs 100 $ov
            }
            foreach ($q in $pyp) { try { $null = $procs.Add((Get-Process -Id $q)) } catch { } }
            Set-RealPids (@($ov.Pid, $PID, $con.Id) + $pyp)
            Check 'scene-director.3' ([bool]$cw -and $pyp.Count -ge 1) "the director runs in a console of its own: conhost $($con.Id), window $(if ($cw) { "$($cw.Hwnd) $($cw.X),$($cw.Y) $($cw.W)x$($cw.H)" } else { 'none' }), python $($pyp -join ',')"
            if (-not $cw) {
                foreach ($q in @($con.Id) + $pyp) { Write-Host "INFO pid $q windows: $((@([LiveWin]::Windows($q)) | ForEach-Object { "$($_.Hwnd) $($_.Class) $($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; ')" }
                Write-Host "INFO the foreground: $((Test-RealForeground).Pid) / $([RealIn]::Foreground()[0])"
                return
            }
            # the console out of the stage's way: the run's own window, moved by its handle
            [RealPix]::Place($cw.Hwnd, 1100, 650, 700, 300)
            # the ask: the box with its replies (the start line first, 3 s)
            $boxOf = { param($w) @(Get-RealNew $ov $w | Where-Object { $_.H -ge 40 -and $_.W -ge 200 -and $_.Y -ge 500 -and $_.Hwnd -ne $cw.Hwnd }) | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1 }
            $null = Wait-RealCard $ov 8000 -Until { param($w) $null -ne (& $boxOf $w) }
            Wait-RealMs 5000 $ov
            $box = & $boxOf @(Get-RealWins $ov)
            if (-not $box) { Check 'scene-director.3' $false 'the box came'; return }
            $null = Save-RealScreen @(($box.X - 10), ($box.Y - 10), ($box.W + 20), ($box.H + 20)) 'ask-box'
            if ($env:SCENE_LOOK) {
                foreach ($s in 1..4) { Wait-RealMs 2500 $ov; $b2 = & $boxOf @(Get-RealWins $ov); Write-Host "INFO look $s : box $($b2.X),$($b2.Y) $($b2.W)x$($b2.H); wins $((Get-RealWins $ov | ForEach-Object { "$($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; ')"; $null = Save-RealScreen @(0, 400, 1100, 400) "look-$s" }
                return
            }
            # the replies, read off the look run's capture (the box takes the pointer only once it is near, by the poll):
            # Markdown at the box's +160,+99, HTML at +130,+144; HTML, the one that is not the default
            $rx = $box.X + 130; $ry = $box.Y + 144
            $outF = Join-Path $data 'scene-out'
            $o0 = Read-LiveFile $outF
            Move-RealPointer $rx $ry -Steps 10 -Overlay $ov; Wait-RealMs 500 $ov
            $null = Save-RealScreen @(($box.X - 10), ($box.Y - 10), ($box.W + 20), ($box.H + 20)) 'ask-box-hover'
            Invoke-RealClick $rx $ry -Overlay $ov -NoMove
            $null = Wait-RealCard $ov 4000 -Until { param($w) (Read-LiveFile $outF) -match 'scene (md|html)' }
            $o1 = Read-LiveFile $outF
            $pick = if ($o1 -match 'scene (md|html)') { $Matches[1] } else { '' }
            Check 'scene-director.3' ([bool]$pick) "a real click on a reply ($rx,$ry) is the pick: scene-out '$(($o1 -replace '\s+', ' ').Trim())'"
            Wait-RealMs 1200 $ov
            $null = Save-RealScreen @(($box.X - 10), ($box.Y - 10), ($box.W + 20), ($box.H + 20)) "branch-$pick"
            # Ctrl+C in the console, mid-branch (its 3 s wait)
            Move-RealPointer 150 760 -Overlay $ov
            if (-not (Set-RealFront $cw.Hwnd)) { Invoke-RealClick 1450 800 -Overlay $ov; Wait-RealMs 300 $ov }
            $fg = Test-RealForeground
            Write-Host "INFO scene-director.3 : the foreground before Ctrl+C is hwnd $($fg.Hwnd) pid $($fg.Pid) (console $($cw.Hwnd))"
            if ($fg.Hwnd -ne $cw.Hwnd) { Check 'scene-director.3' $false 'the console has the foreground for Ctrl+C'; return }
            $alive0 = @($pyp | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count
            Send-RealChord @(0x11) 'C' -Overlay $ov
            $tw.Restart()
            while ($tw.ElapsedMilliseconds -lt 5000 -and @($pyp | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count) { Wait-RealMs 100 $ov }
            $alive1 = @($pyp | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count
            Check 'scene-director.3' ($alive0 -ge 1 -and $alive1 -eq 0) "a real Ctrl+C in the console stops the director (python alive $alive0 -> $alive1)"
            $gone = Wait-RealCard $ov 5000 -Until { param($w) $null -eq (& $boxOf $w) }
            $log = Read-LiveFile $ov.LogFile
            Check 'scene-director.3' ([bool]$gone) "the box goes with the director ($(@(($log -split "`r?`n") | Where-Object { $_ -match 'ui scene' } | Select-Object -Last 3) -join ' | '))"
            Hand $id 'by eye: scene shots ask-box, ask-box-hover (the reply lit), branch-<pick> (its line)'
        } finally {
            foreach ($p in @($procs)) { try { if (-not $p.HasExited) { $p.Kill() } } catch { } }
            Finish-Real
        }
    } }

$sc['tray.look'] = @{ What = 'discovery: the sandbox tray icon (where; its look), a rest on it (the tooltip), a real right-click (the menu: its windows and look); Esc closes'; Run = {
        $id = 'tray.look'
        if (Test-RealSkip $id) { return }
        try {
            $c = New-RealCast
            $ov = New-RealRig 'tray-look' @($c.Values) -Tray -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $r = Get-RealTrayRect $ov
            Write-Host "tray icon: $(if ($r) { $r -join ',' } else { 'overflow' })"
            foreach ($o in @(Get-Process -Name 'chatq-overlay' -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne [int]$ov.Pid })) {
                $h = [RealIn]::FindOwned('chatq-overlay-tray', $o.Id)
                if ($h) { $u = [RealIn]::TrayRect($h, 1); Write-Host "the user's overlay pid $($o.Id) tray icon: $(if ($u) { $u -join ',' } else { 'overflow' })" }
            }
            if (-not $r) { Check $id $false 'the icon is in the overflow'; return }
            $null = Save-RealScreen @(($r[0] - 60), ($r[1] - 4), ($r[2] + 120), ($r[3] + 8)) 'icon'
            $null = Invoke-RealTrayClick $ov -Hover -RestMs 1800
            $null = Save-RealScreen @(($r[0] - 300), ($r[1] - 120), 600, 120) 'tooltip'
            $w0 = @([LiveWin]::Windows($ov.Pid) | Where-Object { $_.Visible } | ForEach-Object { $_.Hwnd })
            $null = Invoke-RealTrayClick $ov -Button right
            Wait-RealMs 1200 $ov
            $new = @([LiveWin]::Windows($ov.Pid) | Where-Object { $_.Visible -and $w0 -notcontains $_.Hwnd })
            foreach ($w in $new) { Write-Host "new: $($w.Hwnd) $($w.Class) $($w.X),$($w.Y) $($w.W)x$($w.H)" }
            $fg = Test-RealForeground
            Write-Host "foreground: hwnd $($fg.Hwnd) pid $($fg.Pid) ok $($fg.Ok)"
            $m = @($new | Sort-Object { $_.W * $_.H } -Descending) | Select-Object -First 1
            if ($m) {
                $null = Save-RealScreen @(($m.X - 10), ($m.Y - 10), ($m.W + 20), ($m.H + 20)) 'menu'
                # its submenus: rest on each row in turn, 30 px apart, and copy any window that comes
                if ($fg.Ok) { Send-RealKey 0x1B -Overlay $ov; Wait-RealMs 600 $ov }
            }
            $left = @([LiveWin]::Windows($ov.Pid) | Where-Object { $_.Visible -and $w0 -notcontains $_.Hwnd })
            Write-Host "after Esc: $($left.Count) new windows left"
            Check $id $false 'discovery only'
        } finally { Finish-Real }
    } }

$sc['menu.real'] = @{ What = 'panel-settings-box.1 by the real mouse: a click on the gear opens its menu, and with it up a real key goes to the focused test window, not the panel; a click away shuts it and sends nothing'; Run = {
        $id = 'menu.real'
        if (Test-RealSkip $id) { return }
        try {
            $rows = @((New-LiveRow -Title 'menu one' -Status idle -Project 'm1'), (New-LiveRow -Title 'menu two' -Status idle -Project 'm2'))
            $ov = New-RealRig 'menu' $rows -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $f = New-RealForm @(60, 700, 360, 200) 'elsewhere'
            $menuOf = { param($w) @(Get-RealNew $ov $w | Where-Object { $_.W -ge 300 -and $_.H -ge 200 }) | Select-Object -First 1 }
            Move-RealPointer 661 200 -Overlay $ov
            Move-RealPointer 661 267 -Steps 4 -Overlay $ov
            Wait-RealMs 500 $ov
            Invoke-RealClick 661 267 -Overlay $ov -NoMove
            $m = Wait-RealCard $ov 3000 -Until { param($w) $null -ne (& $menuOf $w) }
            if (-not $m) { Check 'panel-settings-box.1' $false 'a real click on the gear opened no menu'; return }
            Wait-RealMs 600 $ov
            $null = Save-RealScreen @(600, 150, 900, 750) 'menu-screen'
            # with the menu up, the test window in front: a real key goes to it
            $front = Set-RealFront $f.Handle
            if (-not $front) { Write-Host 'INFO the form did not take the front by handle' }
            $still = $null -ne (& $menuOf @(Get-RealWins $ov))
            $x0 = Get-RealFormText $f
            $n0 = @(Get-HostCmds $ov -NoCard).Count
            if ((Test-RealForeground).Hwnd -eq $f.Handle.ToInt64()) {
                Send-RealKey 'K' -Overlay $ov; Wait-RealMs 500 $ov
                $got = (Get-RealFormText $f).Substring($x0.Length)
                $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
                Check 'panel-settings-box.1' ($got -match 'k' -and $cmds.Count -eq 0) "with the menu up ($still) a real key goes to the test window in front ('$got') and the panel sends nothing ($($cmds -join ' | '))"
            } else { Check 'panel-settings-box.1' $false "the test window is not in front (pid $((Test-RealForeground).Pid))" }
            Invoke-RealClick 240 800 -Overlay $ov
            $gone = Wait-RealCard $ov 3000 -Until { param($w) $null -eq (& $menuOf $w) }
            $cmds = @(Get-HostCmds $ov -NoCard | Select-Object -Skip $n0)
            Check 'panel-settings-box.1' ([bool]$gone -and $cmds.Count -eq 0) "negative: a real click away shuts the menu and sends nothing ($($cmds -join ' | '))"
            Hand $id 'menu shot menu-screen; the picks the menu had (rows, opacity, cut-off chats) are in the Settings window now, driven by overlay-panel-a.ps1 and overlay-host-a.ps1'
        } finally { Finish-Real }
    } }

function Open-RealConsole {
    param([string]$Box, [int]$Chats = 2, [switch]$NoDrive)
    $script:ConsoleName = 'console-real'
    $script:ConsoleExe = $script:Exe
    $null = New-ConsoleSandbox $Box
    $script:CS.Config = @{ characterSize = 100 }
    for ($i = 1; $i -le $Chats; $i++) { $null = New-ConsoleChat -Title "chat $i" }
    Write-ConsoleSnap
    # no drive: the header's move loop is not started while a drive file is read (console/window.rs bar_move)
    $extra = @{ CHATQ_CLOAK = $null; CHATQ_NOFRONT = $null }
    if ($NoDrive) { $extra['CHATQ_CONSOLE_DRIVE'] = $null }
    $p = Start-ConsoleProc -Open 'show' -Extra $extra
    $up = Wait-ConsoleUi $p
    if ($NoDrive) { Start-Sleep -Milliseconds 2000 } else { $null = Wait-ConsoleFor { [int](Get-ConsoleText 'paints') -ge 1 } 8000 }
    if (-not $up) { throw "the console did not say shown: $(Get-ConsoleLog)" }
    Set-RealPids @($p.Id, $PID)
    Set-RealAvoid @(Get-Process -Name 'chatq-overlay' -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $p.Id } | ForEach-Object { $_.Id })
    $script:RealShots = Join-Path $script:CS.Base 'shots'
    $p
}

$sc['console.look'] = @{ What = 'discovery: the sandbox console uncloaked - its window, scale and zones, a capture; no input'; Run = {
        $id = 'console.look'
        if (Test-RealSkip $id) { return }
        $p = $null
        try {
            $p = Open-RealConsole 'look'
            $w = Get-ConsoleWindow $p
            Write-Host "window $($w.Hwnd) $($w.Rect -join ',') cloaked $($w.Cloaked); scale $(Get-ConsoleText 'scale'); focus '$(Get-ConsoleText 'focus')'"
            Write-Host "foreground pid $((Test-RealForeground).Pid) (console $($p.Id))"
            (Get-ConsoleText 'zones') -split "`n" | ForEach-Object { Write-Host "zone: $_" }
            $b = Save-LiveCapture ([int64]$w.Hwnd) (Join-Path $script:RealShots 'console.png'); if ($b) { $b.Dispose() }
            Check $id $false 'discovery only'
        } finally {
            if ($p) { try { Stop-ConsoleProc $p } catch { } }
            foreach ($q in @($script:ConsoleStarted)) { try { if (-not $q.HasExited) { $q.Kill() } } catch { } }
            Finish-Real
        }
    } }

$sc['console.real'] = @{ What = 'the console by the real mouse and keyboard - smoke.1 / console-os-behaviour.1 / console-focus-tooltip.1 (keys typed unfocused go elsewhere; a click on the prompt and typed letters land; the cursor on the header and grip), console-keys.1 (Tab through the stops, Shift+Tab back), console-keys.2 (arrows on When), console-opacity-slider.1 (a drag past the end clamps, a short one moves a little), console-placement.1 / console-window.1 (the header drags the window, the grip sizes it, the body does neither), console-tips.1 / console-send.5 (a rest on each control brings its tip), console-send.4 (the chips, Send with no chat and with one), Esc ends it'; Run = {
        $id = 'console.real'
        if (Test-RealSkip $id) { return }
        $p = $null
        try {
            $p = Open-RealConsole 'real'
            $h = [int64](Get-ConsoleWindow $p).Hwnd
            $sc0 = [double](Get-ConsoleText 'scale')
            # away from the user's own overlay at the screen's right: the console's window put at the left by its handle
            [RealPix]::Place($h, 40, 60, 1225, 850)
            Wait-RealMs 800
            Write-Host "INFO console.real : the console at $((Get-ConsoleWindow $p).Rect -join ','); the user's overlay kept clear: $(($script:RealAvoid | ForEach-Object { $_ -join ',' }) -join ' ; ')"
            $script:ConNext = 0; $sw = [Diagnostics.Stopwatch]::StartNew()
            $tick = { if ($sw.ElapsedMilliseconds -ge $script:ConNext) { Write-ConsoleSnap; $script:ConNext = $sw.ElapsedMilliseconds + 1000 } }
            $wait = { param($ms) Wait-RealMs $ms -Tick $tick }
            $rect = { (Get-ConsoleWindow $p).Rect }
            $pt = { param($zone, [double]$fx = 0.5, [double]$fy = 0.5) $z = Get-ConsoleZone $zone; $r = & $rect; @([int]($r[0] + ($z.X + $z.W * $fx) * $sc0), [int]($r[1] + ($z.Y + $z.H * $fy) * $sc0)) }
            $shot = { param($n) Save-LiveCapture $h (Join-Path $script:RealShots "$n.png") }
            # --- negative first: a test window in front, real keys go to it, not the prompt
            $f = New-RealForm @(60, 700, 400, 200) 'typing elsewhere'
            if (-not (Set-RealFront $f.Handle)) { Invoke-RealClick 260 800; & $wait 300 }
            $x0 = Get-RealFormText $f
            if ((Test-RealForeground).Hwnd -eq $f.Handle.ToInt64()) {
                foreach ($k in 'X', 'Y') { Send-RealKey $k; & $wait 120 }
                Check 'console-os-behaviour.1' ((Get-ConsoleText 'prompt') -eq '' -and (Get-RealFormText $f).Substring($x0.Length) -eq 'xy') "negative: real keys with the console behind go to the window in front ('$((Get-RealFormText $f).Substring($x0.Length))'); the prompt stays '$(Get-ConsoleText 'prompt')'"
            } else { Check 'console-os-behaviour.1' $false 'the test window did not come to the front' }
            # --- a click on the prompt, typed letters
            $q = & $pt 'prompt'
            Invoke-RealClick $q[0] $q[1]
            & $wait 400
            $fg = Test-RealForeground
            foreach ($k in 'H', 'E', 'L', 'L', 'O') { Send-RealKey $k; & $wait 80 }
            & $wait 400
            $typed = Get-ConsoleText 'prompt'
            Check 'console-focus-tooltip.1' ($fg.Pid -eq $p.Id -and $typed -eq 'hello') "a real click on the prompt brings the console to the front (pid $($fg.Pid)) and real keys type into it ('$typed')"
            Check 'smoke.1' ($typed -eq 'hello') "typed by the real keyboard: '$typed'"
            $b = & $shot 'typed'; if ($b) { $b.Dispose() }
            # --- the cursor on the header and the grip
            $q = & $pt 'drag'; Move-RealPointer $q[0] $q[1]; & $wait 400; $c1 = [RealCur]::Shape()
            $r = & $rect; Move-RealPointer ($r[0] + $r[2] - 6) ($r[1] + $r[3] - 6); & $wait 400; $c2 = [RealCur]::Shape()
            $q = & $pt 'prompt'; Move-RealPointer $q[0] $q[1]; & $wait 400; $c3 = [RealCur]::Shape()
            Check 'console-os-behaviour.1' ($c2 -eq 'sizenwse' -and $c3 -eq 'ibeam') "the real cursor: header '$c1', grip '$c2' (sizenwse), prompt '$c3' (ibeam)"
            # another program may take the front meanwhile (Google Drive did): the prompt clicked again
            $refront = { if ((Test-RealForeground).Pid -ne $p.Id) { Write-Host "INFO console.real : the front was pid $((Test-RealForeground).Pid); the prompt clicked"; $q = & $pt 'prompt'; Invoke-RealClick $q[0] $q[1]; & $wait 400 } }
            & $refront
            # --- Tab through the stops, Shift+Tab back
            $fwd = @(Get-ConsoleText 'focus')
            for ($i = 0; $i -lt 8; $i++) { Send-RealKey 0x09; & $wait 250; $fwd += (Get-ConsoleText 'focus') }
            $back = @($fwd[-1])
            for ($i = 0; $i -lt 8; $i++) { Send-RealChord @(0x10) 0x09; & $wait 250; $back += (Get-ConsoleText 'focus') }
            $rev = @($fwd); [array]::Reverse($rev)
            Check 'console-keys.1' ((@($fwd | Select-Object -Unique).Count -ge 4) -and (($back -join ',') -eq ($rev -join ','))) "real Tab walks the stops ($($fwd -join ' > ')) and Shift+Tab walks them back ($($back -join ' > '))"
            # --- arrows on When
            & $refront
            $whenAt = -1
            for ($i = 0; $i -lt 14 -and (Get-ConsoleText 'focus') -notmatch 'when'; $i++) { Send-RealKey 0x09; & $wait 200 }
            $fw = Get-ConsoleText 'focus'
            if ($fw -match 'when') {
                $w0 = Get-ConsoleText $fw
                $b0 = & $shot 'when-0'
                Send-RealKey 0x27; & $wait 400
                $b1 = & $shot 'when-right'
                Send-RealKey 0x25; & $wait 400
                $b2 = & $shot 'when-left'
                $d1 = (Get-LiveDiff $b0 $b1).Count; $d2 = (Get-LiveDiff $b0 $b2).Count
                Check 'console-keys.2' ($d1 -gt 100 -and $d2 -lt $d1) "on When ('$fw'), a real Right moves the pick ($d1 px differ) and Left brings it back ($d2 px from the first)"
                foreach ($x in $b0, $b1, $b2) { if ($x) { $x.Dispose() } }
            } else { Check 'console-keys.2' $false "When is not a stop of Tab (last focus '$fw')" }
            # --- the opacity slider: a short drag, then one past the end
            $a0 = [RealPix]::Alpha($h)
            $z = Get-ConsoleZone 'slider'; $r = & $rect
            $ty = [int]($r[1] + ($z.Y + $z.H / 2) * $sc0)
            $tx = [int]($r[0] + ($z.X + $z.W * 0.86) * $sc0)
            Invoke-RealDrag $tx $ty ($tx - 15) $ty -Steps 6 -Tick $tick
            & $wait 500; $a1 = [RealPix]::Alpha($h)
            $tx = $tx - 15
            Invoke-RealDrag $tx $ty ([int]($r[0] + ($z.X - 60) * $sc0)) $ty -Steps 12 -Tick $tick
            & $wait 500; $a2 = [RealPix]::Alpha($h)
            $tx2 = [int]($r[0] + ($z.X + 5) * $sc0)
            Invoke-RealDrag $tx2 $ty ([int]($r[0] + ($z.X + $z.W + 80) * $sc0)) $ty -Steps 14 -Tick $tick
            & $wait 500; $a3 = [RealPix]::Alpha($h)
            Check 'console-opacity-slider.1' ($a1 -lt $a0 -and $a0 - $a1 -lt 60 -and $a2 -lt $a1 -and $a3 -ge 250) "the window's alpha: $a0 at first, $a1 after a short real drag left, $a2 after one past the left end (the least), $a3 after one past the right end (full)"
            # --- the header drags the window; the body does not; the grip sizes it
            $r0 = & $rect
            $q = & $pt 'drag' 0.6 0.5
            Invoke-RealDrag $q[0] $q[1] ($q[0] - 200) ($q[1] + 60) -Steps 14 -Tick $tick
            & $wait 600; $r1 = & $rect
            # the drive file this run reads keeps the header's move loop off (console/window.rs bar_move); console.drag drags it without one
            Write-Host "INFO the header drag under the drive moved $($r1[0] - $r0[0]),$($r1[1] - $r0[1]) (none expected; see console.drag)"
            # the body: the Details pane's empty middle
            $bx = $r1[0] + [int]($r1[2] * 0.82); $by = $r1[1] + [int]($r1[3] * 0.85)
            Invoke-RealDrag $bx $by ($bx - 120) ($by - 50) -Steps 10 -Tick $tick
            & $wait 500; $r2 = & $rect
            Check 'console-placement.1' (($r2 -join ',') -eq ($r1 -join ',')) "negative: a real drag on the body moves nothing ($($r1 -join ',') -> $($r2 -join ','))"
            $gx = $r2[0] + $r2[2] - 6; $gy = $r2[1] + $r2[3] - 6
            Invoke-RealDrag $gx $gy ($gx - 100) ($gy - 80) -Steps 12 -Tick $tick
            & $wait 700; $r3 = & $rect
            Check 'console-window.1' ($r3[0] -eq $r2[0] -and $r3[1] -eq $r2[1] -and [Math]::Abs(($r2[2] - $r3[2]) - 100) -le 3 -and [Math]::Abs(($r2[3] - $r3[3]) - 80) -le 3) "a real drag of the grip by -100,-80 sizes the window $($r2[2])x$($r2[3]) -> $($r3[2])x$($r3[3]), its corner kept"
            # --- tips: a rest on each control
            $tips = @()
            foreach ($zn in 'back', 'slider', 'newchat', 'search', 'send') {
                Move-RealPointer ($r3[0] + 40) ($r3[1] + $r3[3] - 30); & $wait 900
                $b0 = & $shot "tip-$zn-0"
                $q = & $pt $zn; Move-RealPointer $q[0] $q[1] -Steps 6; & $wait 1400
                $b1 = & $shot "tip-$zn"
                $zz = Get-ConsoleZone $zn
                $top = [int][math]::Ceiling(($zz.Y + $zz.H) * $sc0) + 6
                $d = if ($b0 -and $b1) { (Get-LiveDiff $b0 $b1 -Rect @(0, $top, $b0.Width, ($b0.Height - $top))).Count } else { -1 }
                $tips += "$zn=$d"
                foreach ($x in $b0, $b1) { if ($x) { $x.Dispose() } }
            }
            $none = @($tips | Where-Object { [int]($_ -split '=')[1] -lt 200 })
            Check 'console-tips.1' ($none.Count -eq 0) "a 1.4 s real rest brings a tip under each control (px changed below it: $($tips -join ', '))"
            Check 'console-send.5' (@($tips | Where-Object { $_ -match '^send=' -and [int]($_ -split '=')[1] -ge 200 }).Count -eq 1) "a real rest on Send brings its tip ($(@($tips -match '^send=')))"
            # --- the chips and Send
            & $refront
            $b0 = & $shot 'chips-0'
            # read off console.look's capture: from the prompt box's bottom left, In turn +155,+21, plan +392,+58, opus +165,+96 (physical)
            $chip = { param($dx, $dy) $z = Get-ConsoleZone 'prompt'; $r = & $rect; Invoke-RealClick ([int]($r[0] + $z.X * $sc0) + $dx) ([int]($r[1] + ($z.Y + $z.H) * $sc0) + $dy); & $wait 400 }
            & $chip 155 21; & $chip 392 58; & $chip 165 96
            $b1 = & $shot 'chips-1'
            $d = if ($b0 -and $b1) { (Get-LiveDiff $b0 $b1).Count } else { -1 }
            $jobs0 = @(Get-ChromeJobsReal).Count
            $q = & $pt 'send'; Invoke-RealClick $q[0] $q[1]; & $wait 800
            $jobs1 = @(Get-ChromeJobsReal).Count
            Check 'console-send.4' ($d -gt 300 -and $jobs1 -eq $jobs0) "real clicks on In turn, plan and opus light them ($d px changed); Send with no chat picked queues nothing ($jobs0 -> $jobs1)"
            # a chat picked (chat 1 in the list), then Send
            # chat 1: from the search box's bottom left +127,+55 (physical)
            $z = Get-ConsoleZone 'search'; $r = & $rect
            Invoke-RealClick ([int]($r[0] + $z.X * $sc0) + 127) ([int]($r[1] + ($z.Y + $z.H) * $sc0) + 55); & $wait 600
            $q = & $pt 'send'; Invoke-RealClick $q[0] $q[1]; & $wait 1200
            $jobs2 = @(Get-ChromeJobsReal)
            Check 'console-send.4' ($jobs2.Count -eq $jobs0 + 1) "chat 1 picked by a real click, Send queues one job ($jobs0 -> $($jobs2.Count)): $(if ($jobs2.Count) { ($jobs2[-1] | ConvertTo-Json -Compress -Depth 4).Substring(0, [Math]::Min(300, ($jobs2[-1] | ConvertTo-Json -Compress -Depth 4).Length)) })"
            $b = & $shot 'sent'; if ($b) { $b.Dispose() }
            foreach ($x in $b0, $b1) { if ($x) { $x.Dispose() } }
            # --- Esc ends it (the console in front)
            if ((Test-RealForeground).Pid -eq $p.Id) {
                $q = & $pt 'prompt'; Invoke-RealClick $q[0] $q[1]; & $wait 300
                Send-RealKey 0x1B -Tick $tick
                $ended = $p.WaitForExit(8000)
                Check 'console-switch.1' ($ended -and (Test-ConsoleStopped $p 'back')) "a real Esc ends the console ($ended; $(((Get-ConsoleLog).TrimEnd() -split "`n" | Select-Object -Last 1)))"
            } else { Check 'console-switch.1' $false 'the console is not in front for Esc' }
            Hand $id 'by eye: console-real shots typed, when-*, tip-*, chips-1, sent; Alt+F4 / Alt+Tab, the clipboard keys (Ctrl+A/X/V: the user''s own clipboard) and a file dropped are not done'
        } finally {
            if ($p) { try { if (-not $p.HasExited) { Stop-ConsoleProc $p } } catch { } }
            foreach ($q in @($script:ConsoleStarted)) { try { if (-not $q.HasExited) { $q.Kill() } } catch { } }
            Finish-Real
        }
    } }

function Get-ChromeJobsReal { @(Get-ChildItem -LiteralPath (Join-Path $script:CS.Data 'queue') -Filter '*.json' -ErrorAction SilentlyContinue) }

$sc['console.drag'] = @{ What = 'console-placement.1 probe: a real drag of the console''s header, three ways (quick, slow with a hold, from the title words), the window''s rect read after each'; Run = {
        $id = 'console.drag'
        if (Test-RealSkip $id) { return }
        $p = $null
        try {
            $p = Open-RealConsole 'drag' -NoDrive
            $h = [int64](Get-ConsoleWindow $p).Hwnd
            $sc0 = 1.25
            [RealPix]::Place($h, 40, 60, 1225, 850)
            Wait-RealMs 800
            $rect = { (Get-ConsoleWindow $p).Rect }
            # console.look's zones (no drive here to ask)
            $z = [pscustomobject]@{ X = 12.0; Y = 0.0; W = 284.5; H = 34.0 }
            Write-Host "INFO drag zone $($z.X),$($z.Y) $($z.W)x$($z.H) (logical)"
            $tries = @(
                @{ n = 'quick, zone middle'; fx = 0.5; fy = 0.5; steps = 14; ms = 20; hold = 0 },
                @{ n = 'slow, zone middle'; fx = 0.5; fy = 0.5; steps = 20; ms = 50; hold = 400 },
                @{ n = 'title words'; fx = 0.15; fy = 0.6; steps = 20; ms = 50; hold = 400 },
                @{ n = 'right of the title'; fx = 0.9; fy = 0.5; steps = 20; ms = 50; hold = 400 }
            )
            $moves = @()
            foreach ($t in $tries) {
                $r0 = & $rect
                $x = [int]($r0[0] + ($z.X + $z.W * $t.fx) * $sc0); $y = [int]($r0[1] + ($z.Y + $z.H * $t.fy) * $sc0)
                $hit = [RealIn]::Under($x, $y)
                Move-RealPointer $x $y; Wait-RealMs 300
                $cur = [RealCur]::Shape()
                Invoke-RealDrag $x $y ($x + 150) ($y + 50) -Steps $t.steps -StepMs $t.ms -HoldMs $t.hold
                Wait-RealMs 700
                $r1 = & $rect
                Write-Host "INFO $($t.n) at $x,$y (cursor $cur; under pid $($hit[1])): moved $($r1[0] - $r0[0]),$($r1[1] - $r0[1])"
                $moves += ,@(($r1[0] - $r0[0]), ($r1[1] - $r0[1]))
            }
            $log = @(((Get-ConsoleLog) -split "`r?`n") | Where-Object { $_ -match 'drag|move|pointer' } | Select-Object -Last 8)
            $log | ForEach-Object { Write-Host "log: $_" }
            $ok = @($moves | Where-Object { $_[0] -ge 120 -and $_[1] -ge 35 }).Count -eq $tries.Count
            Check 'console-placement.1' $ok "a real drag of the header moves the console by about the drag, four ways ($(($moves | ForEach-Object { $_ -join ',' }) -join ' / ') for 150,50 each); no drive file, which keeps the move loop off"
        } finally {
            if ($p) { try { if (-not $p.HasExited) { Stop-ConsoleProc $p } } catch { } }
            foreach ($q in @($script:ConsoleStarted)) { try { if (-not $q.HasExited) { $q.Kill() } } catch { } }
            Finish-Real
        }
    } }

$sc['bar.look'] = @{ What = 'discovery: Panel view''s bar and edges under a resting real pointer - their windows, captures and the cursor''s shape at the bar, edges and corner'; Run = {
        $id = 'bar.look'
        if (Test-RealSkip $id) { return }
        try {
            $rows = @((New-LiveRow -Title 'bar one' -Status idle -Project 'b1'), (New-LiveRow -Title 'bar two' -Status idle -Project 'b2'))
            $ov = New-RealRig 'bar-look' $rows -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
            $pw = $ov.Base | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            Write-Host "panel $($pw.X),$($pw.Y) $($pw.W)x$($pw.H); base: $((@($ov.Base) | ForEach-Object { "$($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; ')"
            $tipOf = { param($from, $to, $name)
                Move-RealPointer 300 700 -Overlay $ov
                Wait-RealMs 1500 $ov
                Move-RealPointer $from[0] $from[1] -Overlay $ov
                Wait-RealMs 800 $ov
                Move-RealPointer $to[0] $to[1] -Steps 6 -Overlay $ov
                $seen = @{}
                $sw = [Diagnostics.Stopwatch]::StartNew()
                while ($sw.ElapsedMilliseconds -lt 2500) { foreach ($w in @(Get-RealNew $ov)) { $r = "$($w.X),$($w.Y) $($w.W)x$($w.H)"; if (-not $seen.ContainsKey($r)) { $seen[$r] = $sw.ElapsedMilliseconds } }; Wait-RealMs 100 $ov }
                Write-Host "$name from $($from -join ',') to $($to -join ','): $(($seen.Keys | ForEach-Object { "$_ @$($seen[$_])ms" }) -join ' ; ')"
            }
            & $tipOf @(717, 200) @(717, 267) 'max from above'
            & $tipOf @(717, 300) @(717, 267) 'max from the panel'
            & $tipOf @(661, 200) @(661, 267) 'gear from above'
            & $tipOf @(661, 300) @(661, 267) 'gear from the panel'
            & $tipOf @(615, 200) @(615, 267) 'strip from above'
            & $tipOf @(615, 300) @(615, 267) 'strip from the panel'
            & $tipOf @(800, 267) @(745, 267) 'close from the side'
            # the gear's click: its menu
            Move-RealPointer 661 267 -Overlay $ov
            Wait-RealMs 400 $ov
            $before = @(Get-RealWins $ov)
            Invoke-RealClick 661 267 -Overlay $ov -NoMove
            Wait-RealMs 1500 $ov
            $all = @(Get-RealWins $ov)
            Write-Host "after the gear click: $(($all | ForEach-Object { "$($_.Hwnd) $($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; ')"
            $j = 0; foreach ($w in $all) { $b = Save-RealWin $ov $w "menu-win$j"; if ($b) { $b.Dispose() }; $j++ }
            $null = Save-RealScreen @(400, 100, 800, 700) 'menu-screen'
            Get-Process -Id $ov.Pid | Out-Null
            Write-Host "foreground: $([RealIn]::Foreground() -join ',')"
            Check $id $false 'discovery only'
        } finally { Finish-Real }
    } }

$sc['chip-words.look'] = @{ What = 'discovery: the chip of an armed auto-continue row and of the ask row, in Panel view - their windows and captures, to place the real pointer on the words'; Run = {
        $id = 'chip-words.look'
        if (Test-RealSkip $id) { return }
        try {
            $rows = New-RealAskRows
            $ov = New-RealRig 'chip-words' $rows -Panel -X 600 -Y 250 -Header @{ usage = @((New-CardUsage -Percent 42)) }
            Write-Host "base: $((@($ov.Base) | ForEach-Object { "$($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; ')"
            $pw = $ov.Base | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1
            $bm = Save-RealWin $ov $pw 'panel'; if ($bm) { $bm.Dispose() }
            for ($i = 0; $i -lt 3; $i++) {
                $p = Get-RealPanelRowH $ov $i
                Move-RealPointer 300 700 -Overlay $ov
                Wait-RealMs 1500 $ov
                Move-RealPointer $p[0] $p[1] -Overlay $ov
                Wait-RealMs 2500 $ov
                $new = @(Get-RealNew $ov)
                Write-Host "row $i at $($p -join ','): $(($new | ForEach-Object { "$($_.X),$($_.Y) $($_.W)x$($_.H)" }) -join ' ; ')"
                $j = 0
                foreach ($w in $new) { $b = Save-RealWin $ov $w "row$i-win$j"; if ($b) { $b.Dispose() }; $j++ }
                $null = Save-RealScreen @(450, 200, 700, 400) "row$i-screen"
            }
        } finally { Finish-Real }
    } }

$sc['layout.1'] = @{ What = 'layout.1: no input - each view''s windows, their rects and a capture of each, to place the real pointer'; Run = {
        $id = 'layout.1'
        try {
            $row = New-LiveRow -Title 'quest one' -Status busy -Project alpha -Prompt 'work'
            $row2 = New-LiveRow -Title 'quest two' -Status idle -Project beta
            $hdr = @{ usage = @((New-CardUsage -Percent 42)) }
            foreach ($v in 'panel', 'character') {
                $ov = New-RealRig "layout-$v" @((New-RealCast).Values) -Header $hdr -Panel:($v -eq 'panel') -X 600 -Y 250
                $i = 0
                foreach ($w in @(Get-RealWins $ov)) {
                    Write-Host ("  [$v $i] " + (Format-LiveWindow $w))
                    $b = Save-LiveCapture $w.Hwnd (Join-Path $ov.Sandbox.Shots "$v-$i.png"); if ($b) { $b.Dispose() }
                    $i++
                }
                Write-Host "  shots $($ov.Sandbox.Shots) px $($ov.Px)"
                Stop-RealRig $ov
            }
            Check $id $true 'captured'
        } finally { Finish-Real }
    } }

# ===== the end ========================================================================
# pinned: the exe is found (built when older than the sources) once, before any scenario; nothing rebuilds mid-run
if (-not $List) { $script:Exe = Get-LiveOverlayExe -Exe $script:Exe }
try { $code = Invoke-LiveScenarios -Script 'overlay-real-input' -Scenarios $sc -Only $Only -List:$List }
finally { Stop-RealAll }
exit $code
