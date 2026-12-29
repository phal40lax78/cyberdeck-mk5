<#
tests/live/overlay-skins.ps1 - the by-hand steps about the mascot, its moods,
the Skin menu, the skin's lines, skin pack .zips and the tray's lifecycle,
run headless on the real chatq-overlay.exe.

Stands in for (in docs/testing-by-hand.md, "Character view and skins"
and "Overlay panel"):
  - The mascot animating and what it costs: the timer runs while
    the HUD shows, its quest list folded or not, and stops hidden or out
    of a full screen's way (App::sync_mascot, App::mascot_step), and its
    cost.
  - The mood on a live panel: the face follows a real snapshot, frame 0
    on a switch, the timer follows the face's fps, no leak over a
    dozen switches (App::sync_mood, anim::Anim::set_mood).
  - The overlay's menu and its Skin submenu: hover, right click, the keys,
    menu-close, both views and themes, Demo (Record) mode refused outside a checkout.
  - Switching skins live: App::skin_verb, App::wear_skin, App::skin_gone
    (a pack deleted under the running panel), Refresh, memory.
  - The skin's lines live: pacing, rank, hold, 45 s spacing, the
    skin-state.json history across a restart (App::lines_tick,
    pick::Engine).
  - Minimize, the queue button, close and the tray icon (panel side).
  - The tray menu and tooltip.
  - Skin pack .zip import and export (packcli, packzip), run as the
    exe's command line on fixture zips, and the VS Code messages.
  - A private pack's tray icon, and the shard when the pack is gone.
  - The shard (skins/default/stills/tray.png).
  - The tray's menu and balloon clicks (the spike's stand-in not run).

How to run (any cwd; the exe is built by the kit when missing or stale, or
named with -Exe):
  powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\overlay-skins.ps1 [-Only mascot,skin-menu.2] [-List] [-Exe path]
Output: PASS/FAIL/HAND <id> : ... lines and a last line `pass N fail N hand N`;
the exit code is the number of FAIL lines. Artifacts (sandboxes, shots, the
packs and zips it builds) stay under <repo>/data/live/overlay-skins/. The
overlays run cloaked, without a tray, without taking the foreground, on a
sandbox data folder and claude home (the kit sets all of it); a pack is
built with System.Drawing from solid-colour frames, so a picture says which
face and which frame it wears. No input is sent to the screen: the drive
and scene seams, window reads and PrintWindow only.

How the mascot's timer is proved: a capture of the stage a few frames apart
differs only inside the character's box while it runs. Its stop is proved
by a pack of 1 fps solid frames: the frame on show before a fold, a hide or
a full screen is the one on show after it (a timer that kept running would
have moved on by the seconds spent away). The processor reading is the
exe's own cycle count (QueryProcessCycleTime) against a calibrated busy
loop; the panel's other work, not the mascot, dominates at this size, so
the reading is a budget check, not a proof of the stop.

Stays by hand (Hand lines say which): the real tray icon and its menu (a real
right click, foreground rights, 150 % scaling, the shard's look at 16 px,
Explorer's balloon), Record mode for real, the native Open/Save windows,
Explorer/Finder zips, sign out and in, an hour's memory, the spike's
tray::standin (it makes a real tray icon, so it is not run here).
Covered by Tier 0, named in the Hand lines: tooltip vector overlay-clock.json,
the pick vectors skin-pick.json, overlay-closed.json and collect's closed.rs.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')
$script:Exe = $Exe
$script:Repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
try { Add-Type -AssemblyName System.Drawing } catch {}
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

# the exe's own cycle count, and what one core's busy loop gives per second
if (-not ('SkinCycles' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
public static class SkinCycles {
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr h, out ulong c);
    [DllImport("kernel32.dll")] static extern bool QueryThreadCycleTime(IntPtr h, out ulong c);
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentThread();
    public static ulong Proc(IntPtr h) { ulong c; QueryProcessCycleTime(h, out c); return c; }
    public static double Busy() {
        ulong a, b; var t = GetCurrentThread(); QueryThreadCycleTime(t, out a);
        var sw = Stopwatch.StartNew(); long x = 0;
        while (sw.ElapsedMilliseconds < 500) { x++; }
        QueryThreadCycleTime(t, out b);
        return (double)(b - a) / sw.Elapsed.TotalSeconds;
    }
}
'@
}

# ---- helpers ---------------------------------------------------------------

function Write-SkText {
    param([string]$Path, [string]$Text)
    $dir = Split-Path -Parent $Path
    if ($dir -and -not (Test-Path -LiteralPath $dir)) { $null = New-Item -ItemType Directory -Force -Path $dir }
    [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding $false))
}

# one solid-colour atlas: a frame per colour, one row, 320x256 a frame
function Write-SkAtlas {
    param([string]$Path, $Colors)
    $n = @($Colors).Count
    $bm = New-Object System.Drawing.Bitmap ($n * 320), 256
    $g = [System.Drawing.Graphics]::FromImage($bm)
    for ($i = 0; $i -lt $n; $i++) {
        $c = @($Colors)[$i]
        $br = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, $c[0], $c[1], $c[2]))
        $g.FillRectangle($br, $i * 320, 0, 320, 256)
        $br.Dispose()
    }
    $g.Dispose()
    $bm.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bm.Dispose()
}

# a pack of solid frames: $Moods is name -> @{ Fps; Colors }, idle first. A face the
# pack does not ship wears ready (or idle where there is no ready).
function New-SkPack {
    param($Sb, [string]$Id, $Moods, [string]$Version = '1.0.0', [string]$Name, [switch]$Still, [string]$Dir)
    if (-not $Dir) { $Dir = Join-Path $Sb.Data "skins\$Id" }
    if (Test-Path -LiteralPath $Dir) { Remove-Item -LiteralPath $Dir -Recurse -Force }
    $null = New-Item -ItemType Directory -Force -Path (Join-Path $Dir 'moods')
    $have = @($Moods.Keys)
    $base = if ($have -contains 'ready') { 'ready' } else { 'idle' }
    $fallback = [ordered]@{}
    foreach ($m in 'ready', 'pleased', 'sad', 'smug', 'angry', 'scared') {
        if ($have -notcontains $m) { $fallback[$m] = $(if ($m -eq 'ready') { 'idle' } else { $base }) }
    }
    if (-not $Name) { $Name = $Id }
    $skin = [ordered]@{
        format = 1; id = $Id; name = $Name; version = $Version; voice = 'SKT'
        mascot = [ordered]@{ w = 160; h = 128; scale = 2 }
        moods = @($have)
        fallback = $fallback
        tray = [ordered]@{ mood = 'idle'; frame = 0; crop = @(0, 0, 128, 128) }
    }
    Write-SkText (Join-Path $Dir 'skin.json') (ConvertTo-Json $skin -Depth 6)
    foreach ($m in $have) {
        $cols = @($Moods[$m].Colors)
        $meta = [ordered]@{ frames = $cols.Count; fps = [int]$Moods[$m].Fps; w = 320; h = 256; cols = $cols.Count; play = 'loop' }
        Write-SkText (Join-Path $Dir "moods\$m.json") (ConvertTo-Json $meta -Compress)
        Write-SkAtlas (Join-Path $Dir "moods\$m.png") $cols
    }
    if ($Still) {
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $Dir 'stills')
        # the pack's own tray still: a 128 square, an orange block on clear
        $sq = New-Object System.Drawing.Bitmap 128, 128
        $g = [System.Drawing.Graphics]::FromImage($sq)
        $g.Clear([System.Drawing.Color]::Transparent)
        $g.FillRectangle([System.Drawing.Brushes]::DarkOrange, 24, 24, 80, 80)
        $g.Dispose()
        $sq.Save((Join-Path $Dir 'stills\tray.png'), [System.Drawing.Imaging.ImageFormat]::Png)
        $sq.Dispose()
    }
    $Dir
}

# the palette the tests read faces by: name -> rgb
$script:SkRed = @(255, 0, 70)
$script:SkIdle = @(@(255, 0, 255), @(0, 255, 0), @(255, 140, 0))
$script:SkReady = @(@(0, 150, 255), @(255, 255, 0), @(150, 0, 255), @(255, 0, 70))
$script:SkPleased = @(,@(0, 255, 200))
$script:SkSad = @(,@(255, 255, 255))

function New-SkMoodPack {
    param($Sb, [string]$Id)
    $m = [ordered]@{
        idle = @{ Fps = 1; Colors = $script:SkIdle }
        ready = @{ Fps = 4; Colors = $script:SkReady }
        pleased = @{ Fps = 1; Colors = $script:SkPleased }
        sad = @{ Fps = 1; Colors = $script:SkSad }
    }
    New-SkPack $Sb $Id $m
}

function Get-SkMoodPalette {
    $p = [ordered]@{}
    $i = 0; foreach ($c in $script:SkIdle) { $p["idle$i"] = $c; $i++ }
    $i = 0; foreach ($c in $script:SkReady) { $p["ready$i"] = $c; $i++ }
    $i = 0; foreach ($c in $script:SkPleased) { $p["pleased$i"] = $c; $i++ }
    $i = 0; foreach ($c in $script:SkSad) { $p["sad$i"] = $c; $i++ }
    $p
}

# the stage window: the largest visible one standing at drawn.pos[0]
function Get-SkStage {
    param($Ov)
    $u = Get-LiveUi $Ov
    if (-not $u) { return $null }
    $at = @($u.drawn.pos[0])
    $w = @(Get-LiveWindows $Ov -Visible | Where-Object { $_.X -eq $at[0] -and $_.Y -eq $at[1] } | Sort-Object { $_.W * $_.H } -Descending)
    if ($w.Count -eq 0) { return $null }
    $w[0]
}

# the palette entry most of the points round the stage's middle are nearest to ('' when
# none is within reach, so a hidden picture reads as none)
function Get-SkNearest {
    param($Bm, $Palette)
    $cx = [int]($Bm.Width / 2) + 20; $cy = [int]($Bm.Height / 2) + 10
    $votes = @{}
    foreach ($dx in -35, -15, 0, 15, 35) {
        foreach ($dy in -25, -10, 0, 10, 25) {
            $c = Get-LiveColorAt $Bm ($cx + $dx) ($cy + $dy)
            $best = ''; $bd = 100000
            foreach ($k in $Palette.Keys) {
                $p = $Palette[$k]
                $d = [Math]::Abs($c[1] - $p[0]) + [Math]::Abs($c[2] - $p[1]) + [Math]::Abs($c[3] - $p[2])
                if ($d -lt $bd) { $bd = $d; $best = $k }
            }
            if ($bd -gt 150) { $best = '' }
            $votes[$best] = 1 + [int]$votes[$best]
        }
    }
    $top = ''; $n = 0
    foreach ($k in $votes.Keys) { if ($votes[$k] -gt $n) { $n = $votes[$k]; $top = $k } }
    if ($n -lt 10) { return '' }
    $top
}

# the face on the stage now: a palette name, '' when none reads, $null with no stage window
function Read-SkFace {
    param($Ov, $Palette)
    $st = Get-SkStage $Ov
    if (-not $st) { return $null }
    $bm = Save-LiveCapture $st.Hwnd
    try { Get-SkNearest $bm $Palette } finally { $bm.Dispose() }
}

# poll a predicate, the snapshot kept fresh between looks
function Wait-SkFor {
    param($Ov, [scriptblock]$Pred, [int]$Timeout = 6000)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $Timeout) {
        if (& $Pred) { return $true }
        Wait-LiveMs $Ov 250
    }
    [bool](& $Pred)
}

function Get-SkLog { param($Ov) $t = Read-LiveFile $Ov.LogFile; if ($null -eq $t) { '' } else { [string]$t } }

# the log's lines matching a pattern, each as @{ At = seconds since start; Text }
function Get-SkLogLines {
    param($Ov, [string]$Pattern)
    $out = @()
    foreach ($l in ((Get-SkLog $Ov) -split "`r?`n")) {
        if ($l -match '^\s*(\d+(?:\.\d+)?)s \d\d:\d\d:\d\d (.*)$') {
            $at = [double]$Matches[1]; $text = [string]$Matches[2]
            if ($text -match $Pattern) { $out += [pscustomobject]@{ At = $at; Text = $text } }
        }
    }
    @($out)
}

function Get-SkState { param($Ov) try { [IO.File]::ReadAllText((Join-Path $Ov.Data 'overlay-state.json')) | ConvertFrom-Json } catch { $null } }
function Get-SkCmd { param($Ov) $t = Read-LiveFile (Join-Path $Ov.Data 'overlay-cmd'); if ($null -eq $t) { '' } else { [string]$t } }
function Get-SkMB { param($Ov) $Ov.Process.Refresh(); [Math]::Round($Ov.Process.PrivateMemorySize64 / 1MB, 1) }

# the overlay in Character view (the HUD, the character) unless -Panel
function Start-SkOverlay {
    param($Sb, [string]$Skin = 'default', [switch]$Panel, [hashtable]$State = @{}, [hashtable]$Env, [switch]$SceneSeam)
    $st = @{ skin = $Skin }
    if ($Panel) { $st.disguise = $true } else { $st.disguise = $false }
    foreach ($k in $State.Keys) { $st[$k] = $State[$k] }
    $a = @{ Sandbox = $Sb; State = $st; Exe = $script:Exe }
    if ($Env) { $a.Env = $Env }
    if ($SceneSeam) { $a.SceneSeam = $true }
    Start-LiveOverlay @a
}

# the skin's lines muted for a day (skin-state.json muteUntil): a chat that waits would
# otherwise be said by a line whose own mood is held over the snapshot's
function Write-SkMute {
    param($Sb)
    $until = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + 86400000
    Write-SkText (Join-Path $Sb.Data 'skin-state.json') (ConvertTo-Json ([ordered]@{ schema = 1; muteUntil = $until }) -Compress)
}

# the exe's command line for packs: its JSON answer, its exit code
function Invoke-SkPackCli {
    param([string]$ExePath, [string[]]$Arguments, [int]$TimeoutMs = 30000)
    $psi = New-Object Diagnostics.ProcessStartInfo
    $psi.FileName = $ExePath
    $q = foreach ($a in $Arguments) { '"' + ($a -replace '"', '\"') + '"' }
    $psi.Arguments = $q -join ' '
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.CreateNoWindow = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
    $p = [Diagnostics.Process]::Start($psi)
    $so = $p.StandardOutput.ReadToEndAsync()
    $se = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($TimeoutMs)) { try { $p.Kill() } catch {}; return [pscustomobject]@{ Exit = -1; Json = $null; Out = 'timed out'; Err = '' } }
    $p.WaitForExit()
    $out = [string]$so.Result
    $json = $null
    try { $json = ($out.Trim() -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -Last 1) | ConvertFrom-Json } catch {}
    [pscustomobject]@{ Exit = $p.ExitCode; Json = $json; Out = $out; Err = [string]$se.Result }
}

# a pack folder zipped by hand, entries named as the maker names them
function New-SkZip {
    param([string]$Zip, [string]$PackDir, [string]$Wrap = '', [string]$Sep = '/', [string[]]$Extra = @(), [switch]$Stored)
    if (Test-Path -LiteralPath $Zip) { Remove-Item -LiteralPath $Zip -Force }
    $fs = [IO.File]::Create($Zip)
    $za = New-Object IO.Compression.ZipArchive ($fs, [IO.Compression.ZipArchiveMode]::Create, $false, (New-Object Text.UTF8Encoding $true))
    try {
        $root = (Resolve-Path -LiteralPath $PackDir).Path.TrimEnd('\')
        foreach ($f in (Get-ChildItem -LiteralPath $PackDir -Recurse -File)) {
            $rel = $f.FullName.Substring($root.Length + 1).Replace('\', $Sep)
            $name = if ($Wrap) { $Wrap + $Sep + $rel } else { $rel }
            $lvl = if ($Stored) { [IO.Compression.CompressionLevel]::NoCompression } else { [IO.Compression.CompressionLevel]::Optimal }
            $e = $za.CreateEntry($name, $lvl)
            $s = $e.Open(); $b = [IO.File]::ReadAllBytes($f.FullName); $s.Write($b, 0, $b.Length); $s.Dispose()
        }
        foreach ($x in $Extra) {
            $e = $za.CreateEntry($x)
            $s = $e.Open(); $b = [Text.Encoding]::UTF8.GetBytes('junk'); $s.Write($b, 0, $b.Length); $s.Dispose()
        }
    } finally { $za.Dispose(); $fs.Dispose() }
}

# a zip's Deflate entries relabelled Deflate64 (method 9), both headers: the exe must say so
function Set-SkZipMethod9 {
    param([string]$Zip)
    $b = [IO.File]::ReadAllBytes($Zip)
    for ($i = 0; $i -lt $b.Length - 12; $i++) {
        if ($b[$i] -eq 0x50 -and $b[$i + 1] -eq 0x4B) {
            if ($b[$i + 2] -eq 3 -and $b[$i + 3] -eq 4 -and $b[$i + 8] -eq 8) { $b[$i + 8] = 9 }
            elseif ($b[$i + 2] -eq 1 -and $b[$i + 3] -eq 2 -and $b[$i + 10] -eq 8) { $b[$i + 10] = 9 }
        }
    }
    [IO.File]::WriteAllBytes($Zip, $b)
}

$sc = [ordered]@{}

# ---- mascot ------------------------------------------------

$sc['mascot.1'] = @{ What = 'the mascot animates on the live panel, its timer runs with the quest list folded, stops hidden and out of a full screen and resumes on the frame it left; its processor and private bytes'; Run = {
        $id = 'mascot.1'
        # (a) the default skin, idle at 10 fps: stage captures a few frames apart differ, inside the character's box only
        $sb = New-LiveSandbox 'mascot1a'
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'mascot idle' -Status idle))
        $ov = Start-SkOverlay $sb
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 2500
        $st = Get-SkStage $ov
        Check $id ([bool]$st) 'the stage window is up in Character view'
        $bms = @()
        for ($i = 0; $i -lt 6; $i++) { $bms += Save-LiveCapture $st.Hwnd (Join-Path $sb.Shots "frame$i.png"); Start-Sleep -Milliseconds 130 }
        $moved = 0; $minx = 99999; $miny = 99999; $maxx = -1; $maxy = -1
        for ($i = 1; $i -lt $bms.Count; $i++) {
            $d = Get-LiveDiff $bms[$i - 1] $bms[$i]
            if ($d.Count -gt 0) { $moved++; $b = @($d.Box); $minx = [Math]::Min($minx, $b[0]); $miny = [Math]::Min($miny, $b[1]); $maxx = [Math]::Max($maxx, $b[2]); $maxy = [Math]::Max($maxy, $b[3]) }
        }
        foreach ($b in $bms) { $b.Dispose() }
        Check $id ($moved -ge 3) "the mascot animates, $moved of 5 capture pairs differ ($($st.W)x$($st.H) stage)"
        $area = [Math]::Max(0, ($maxx - $minx)) * [Math]::Max(0, ($maxy - $miny))
        Check $id ($moved -gt 0 -and $area -lt 0.5 * $st.W * $st.H) "the change stays inside the character's box ($minx,$miny to $maxx,$maxy of $($st.W)x$($st.H))"
        # the budget, open: the exe's cycles over 12 s against one core's busy loop
        $cps = [SkinCycles]::Busy()
        $h = $ov.Process.Handle
        $a = [SkinCycles]::Proc($h); Wait-LiveMs $ov 12000; $b = [SkinCycles]::Proc($h)
        $pct = [Math]::Round((($b - $a) / 12 / $cps) * 100, 1)
        $mb = Get-SkMB $ov
        Check $id ($pct -lt 15) "open at 10 fps the exe takes $pct % of a core over 12 s (budget 15 %)"
        Check $id ($mb -lt 60) "private bytes $mb MB with the default atlas on show (budget 60 MB)"
        # a face switch has played the swap's own sheet, which is let go with it
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'mascot idle' -Status busy))
        Wait-LiveMs $ov 4000
        $mb = Get-SkMB $ov
        Check $id ((Get-SkLogLines $ov '^ui: mood ready').Count -eq 1 -and $mb -lt 60) "private bytes $mb MB after a face switch (budget 60 MB)"
        $null = Stop-LiveOverlay $ov

        # (b) a 1 fps pack of five solid frames: the frame on show is the proof of the timer
        $sb = New-LiveSandbox 'mascot1b'
        $five = @(@(255, 0, 255), @(0, 255, 0), @(255, 140, 0), @(0, 150, 255), @(255, 255, 0))
        $null = New-SkPack $sb 'sk-clock' ([ordered]@{ idle = @{ Fps = 1; Colors = $five } })
        $pal = [ordered]@{}; for ($i = 0; $i -lt 5; $i++) { $pal["f$i"] = $five[$i] }
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'clock idle' -Status idle))
        $ov = Start-SkOverlay $sb -Skin 'sk-clock'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 1500
        $seen = @{}
        for ($i = 0; $i -lt 12; $i++) { $f = Read-SkFace $ov $pal; if ($f) { $seen[$f] = 1 }; Wait-LiveMs $ov 400 }
        Check $id ($seen.Count -ge 3) "the 1 fps pack steps its frames while shown (saw $(@($seen.Keys | Sort-Object) -join ' ') in 4.8 s)"
        $trips = @(
            @{ Name = 'hidden'; Away = { $null = Send-LiveDrive $ov 'hotkey' -SettleMs 800 }; Back = { $null = Send-LiveDrive $ov 'tray-left' -SettleMs 300 } },
            @{ Name = 'full screen'; Away = { $null = Send-LiveDrive $ov 'full-screen on' -SettleMs 1500 }; Back = { $null = Send-LiveDrive $ov 'full-screen off' -SettleMs 300 } })
        foreach ($t in $trips) {
            # one trip may be read at the instant a frame turns (a capture is not the paint): a second try is taken
            # of a trip that advanced, and said; a timer really left running advances in both
            $tries = @()
            for ($try = 0; $try -lt 2; $try++) {
                $f0 = Read-SkFace $ov $pal
                & $t.Away
                Wait-LiveMs $ov 3200
                & $t.Back
                $f1 = $null
                for ($k = 0; $k -lt 6 -and -not $f1; $k++) { $f1 = Read-SkFace $ov $pal; if (-not $f1) { Start-Sleep -Milliseconds 100 } }
                $n0 = if ($f0) { [int]$f0.Substring(1) } else { -1 }
                $n1 = if ($f1) { [int]$f1.Substring(1) } else { -1 }
                $adv = if ($n0 -ge 0 -and $n1 -ge 0) { ($n1 - $n0 + 5) % 5 } else { -1 }
                $tries += $adv
                if ($adv -ge 0 -and $adv -le 1) { break }
                Wait-LiveMs $ov 1200
            }
            $note = if ($tries.Count -gt 1) { "; the first try advanced $($tries[0])" } else { '' }
            Check $id ($adv -ge 0 -and $adv -le 1) "$($t.Name) for 3.2 s: the frame left was $f0, the frame back is $f1 (advanced $adv; a timer left running would have moved 3$note)"
        }
        $lg = Get-SkLog $ov
        Check $id ($lg -match 'ui: a full screen - out of its way' -and $lg -match 'ui: the full screen is gone') 'the full screen drive was seen by the panel (out of its way, then gone)'
        # it goes on after all of that
        $f0 = Read-SkFace $ov $pal; Wait-LiveMs $ov 2300; $f1 = Read-SkFace $ov $pal
        Check $id ($f0 -and $f1 -and $f0 -ne $f1) "the timer is running again after the trips ($f0 then $f1 2.3 s later)"
        # folded, only the quest list folds: the character goes on
        $null = Send-LiveDrive $ov 'click fold' -SettleMs 800
        $f0 = Read-SkFace $ov $pal; Wait-LiveMs $ov 2300; $f1 = Read-SkFace $ov $pal
        Check $id ($f0 -and $f1 -and $f0 -ne $f1) "with the quest list folded the timer runs on ($f0 then $f1 2.3 s later)"
        $null = Send-LiveDrive $ov 'click fold' -SettleMs 300
        $null = Stop-LiveOverlay $ov
        Hand $id 'by eye: the mascot looks right while it animates; the processor over a full minute and the private bytes against 6.8 MB plus one decoded atlas (47,185,920 B) on this PC. The panel itself, not the mascot, is the load at this size, so the cycles are a budget, not the proof of the stop; the frame test above is the proof' } }

# ---- mascot ------------------------------------------------

$sc['mascot.2'] = @{ What = 'the face follows the snapshot (idle, ready, pleased 7 s, sad), frame 0 on a switch, the timer follows the face fps, a dozen switches leak nothing'; Run = {
        $id = 'mascot.2'
        $sb = New-LiveSandbox 'mascot2'
        $null = New-SkMoodPack $sb 'sk-moods'
        Write-SkMute $sb
        $pal = Get-SkMoodPalette
        $sid = [guid]::NewGuid().ToString()
        $row = { param([string]$s) New-LiveRow -Title 'mood chat' -Status $s -SessionId $sid -Project 'alpha' }
        $quiet = { param($Ov) $null = Send-LiveDrive $Ov 'hover -' -SettleMs 200 }
        Write-LiveSnap $sb -Rows @(& $row 'idle')
        $ov = Start-SkOverlay $sb -Skin 'sk-moods'
        & $quiet $ov
        $face = { Read-SkFace $ov $pal }
        $lead = { param($f) if ($f) { $f -replace '\d+$', '' } else { '' } }
        # idle: nothing running, the idle atlas (3 frames, 1 fps)
        Wait-LiveMs $ov 1500
        $f = & $face
        Check $id ((& $lead $f) -eq 'idle') "nothing running wears the idle face (the stage reads $f)"
        $mb0 = Get-SkMB $ov
        # a chat at work: ready, a 4 fps atlas; the timer takes the new rate
        Write-LiveSnap $sb -Rows @(& $row 'busy')
        $ok = Wait-SkFor $ov { [bool](Get-SkLogLines $ov 'ui: mood ready, the face ready: chats are working') } 8000
        Check $id $ok 'a chat at work: the log says "ui: mood ready, the face ready: chats are working"'
        $set = @{}
        for ($i = 0; $i -lt 16; $i++) { $f = & $face; if ($f) { $set[$f] = 1 }; Start-Sleep -Milliseconds 100 }
        $readySeen = @($set.Keys | Where-Object { $_ -like 'ready*' }).Count
        Check $id ($readySeen -ge 3 -and @($set.Keys | Where-Object { $_ -like 'idle*' }).Count -eq 0) "the ready atlas steps at 4 fps once it is on show, none of the idle one left ($(@($set.Keys | Sort-Object) -join ' ') in 1.6 s)"
        # the chat finishes: pleased for 7 s, frame 0, then idle
        Write-LiveSnap $sb -Rows @(& $row 'idle')
        $ok = Wait-SkFor $ov { [bool](Get-SkLogLines $ov 'ui: mood pleased, the face pleased: a chat just finished') } 8000
        $t1 = [Diagnostics.Stopwatch]::StartNew()
        Check $id $ok 'a chat finishing: the log says "ui: mood pleased ... a chat just finished"'
        # a poll, not one read after a fixed sleep: a display reflow can blank a single read. $t1
        # was started above and keeps running, so the poll does not move the 7 s check below.
        $ok = Wait-SkFor $ov { $script:skF = & $face; $script:skF -eq 'pleased0' } 2000
        $f = $script:skF
        Check $id $ok "the pleased face is on show ($f)"
        $ok = Wait-SkFor $ov { [bool](Get-SkLogLines $ov 'ui: mood idle, the face idle: nothing is running') } 12000
        $held = $t1.Elapsed.TotalSeconds
        Check $id ($ok -and $held -gt 5 -and $held -lt 10) ("pleased goes after about 7 s, back to idle ({0:N1} s after the log line)" -f $held)
        # frame 0 on the switch back to idle: sample right after the log line until the idle atlas
        # is on show (the pleased face may still be up for a beat); the FIRST idle sample must be
        # frame 0, a later one would be frame 1 at 1 fps and so proves nothing
        $firstIdle = ''
        $sw = [Diagnostics.Stopwatch]::StartNew()
        while ($sw.ElapsedMilliseconds -lt 5000) {
            $f = & $face
            if ((& $lead $f) -eq 'idle') { $firstIdle = $f; break }
        }
        Check $id ($firstIdle -eq 'idle0') "the idle atlas starts again at frame 0 (the first idle sample is '$firstIdle')"
        # a chat waits for you: sad
        Write-LiveSnap $sb -Rows @(& $row 'waiting')
        $ok = Wait-SkFor $ov { [bool](Get-SkLogLines $ov 'ui: mood sad, the face sad: a chat waits for your answer') } 8000
        Check $id $ok 'a chat waiting: the log says "ui: mood sad ... a chat waits for your answer"'
        Start-Sleep -Milliseconds 700
        $f = & $face
        Check $id ($f -eq 'sad0') "the sad face is on show ($f)"
        # a dozen switches: the old image is let go
        $mbBefore = Get-SkMB $ov
        for ($i = 0; $i -lt 12; $i++) {
            $s = @('busy', 'waiting', 'idle')[$i % 3]
            Write-LiveSnap $sb -Rows @(& $row $s)
            Wait-LiveMs $ov 1100
        }
        $mbAfter = Get-SkMB $ov
        Check $id (($mbAfter - $mbBefore) -lt 25) "private bytes after a dozen switches: $mbBefore MB before, $mbAfter MB after (idle at start $mb0 MB; limit +25 MB)"
        $n = @(Get-SkLogLines $ov '^ui: mood ').Count
        Check $id ($n -ge 12) "every switch is one 'ui: mood' line ($n lines)"
        $null = Stop-LiveOverlay $ov
        Hand $id 'with a real chat (Start a chat, let it finish, leave one waiting): the faces on a real screen. The snapshot here is the kit''s; the rules are mood.rs''s tests (idle_with_nothing_running_and_ready_while_chats_work, pleased_for_7_s, sad_at_a_limit, every_moodfor_vector)' } }

# ---- mascot: a pack's swap atlas on a real screen ------------------------------

# the face at rest: the union box of its art over -Ms of captures every 80 ms (a face loops; the
# union is where its art can be), as @{ Box = x0,y0,x1,y1; MaxN = most art pixels in one }
function Get-SkRest {
    param($Ov, [int64]$Hwnd, [int]$Ms = 6200)
    $u = $null; $mx = 0
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $Ms) {
        $bm = Save-LiveCapture $Hwnd
        try { $b = Get-LiveBox $bm -MinLum 32 } finally { $bm.Dispose() }
        if ($b.Count -gt 0) {
            $mx = [Math]::Max($mx, $b.Count)
            $u = if ($u) { @([Math]::Min($u[0], $b.Box[0]), [Math]::Min($u[1], $b.Box[1]), [Math]::Max($u[2], $b.Box[2]), [Math]::Max($u[3], $b.Box[3])) } else { @($b.Box) }
        }
        Wait-LiveMs $Ov 60
    }
    @{ Box = $u; MaxN = $mx }
}

# a burst's pictures read: start ms, art pixels, art box, hash and the window region's box of each
function Read-SkBurst {
    param($Burst)
    $out = @()
    for ($i = 0; $i -lt $Burst.Shots.Count; $i++) {
        $b = Get-LiveBox $Burst.Shots[$i] -MinLum 32
        $out += [pscustomobject]@{ I = $i; T = [double]$Burst.Start[$i]; N = [int]$b.Count; Box = @($b.Box); Hash = Get-LiveHash $Burst.Shots[$i]; Region = @($Burst.Region[$i]) }
    }
    @($out)
}

# one scene line (a mood switch) sent in the middle of a burst of captures of the stage:
# @{ Burst; Reads; Fired }. The file is written first and moved at -TriggerMs, so the panel's
# pick-up is the only delay between that and the first frame of the switch.
function Invoke-SkSwitch {
    param($Ov, [int64]$Hwnd, [string]$Line, [int]$TotalMs = 1500, [int]$TriggerMs = 200)
    $f = $Ov.Scene
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ((Test-LivePath $f) -and $t.ElapsedMilliseconds -lt 5000) { Start-Sleep -Milliseconds 50 }
    Write-LiveSnap $Ov.Sandbox
    [IO.File]::WriteAllText("$f.tmp", "$Line`n")
    $b = Get-LiveBurst $Hwnd -TotalMs $TotalMs -TriggerMs $TriggerMs -From "$f.tmp" -To $f
    $r = Read-SkBurst $b
    @{ Burst = $b; Reads = $r; Fired = [double]$b.FiredAt }
}

# the runs of one picture in a switch, from its first empty capture (the swap's frame 0 is empty) on:
# each @{ T first seen; Last seen; N; Box; Count captures; Region }, in order
function Get-SkRuns {
    param($Reads, [double]$From)
    $runs = @()
    foreach ($r in @($Reads | Where-Object { $_.T -ge $From })) {
        if ($runs.Count -gt 0 -and $runs[-1].Hash -eq $r.Hash) { $runs[-1].Last = $r.T; $runs[-1].Count++ }
        else { $runs += [pscustomobject]@{ T = $r.T; Last = $r.T; N = $r.N; Box = @($r.Box); Region = @($r.Region); Hash = $r.Hash; Count = 1; I = $r.I } }
    }
    @($runs)
}

function Dispose-SkBurst { param($Sw) foreach ($s in $Sw.Burst.Shots) { $s.Dispose() } }

# a contact sheet of burst pictures $Idx, in order, each cut to the stage's box of interest and
# labelled with its ms: the face's rest box in yellow, the window region in cyan
function Save-SkSheet {
    param([string]$Path, $Sw, [int[]]$Idx, $RestBox, [int]$Cols = 8)
    $shots = $Sw.Burst.Shots
    $first = $shots[$Idx[0]]
    $pad = 20
    $x0 = [Math]::Max(0, $RestBox[0] - 160); $y0 = [Math]::Max(0, $RestBox[1] - $pad)
    $x1 = [Math]::Min($first.Width, $RestBox[2] + 160); $y1 = [Math]::Min($first.Height, $RestBox[3] + $pad)
    $cw = $x1 - $x0; $ch = $y1 - $y0
    $k = 0.5
    $tw = [int]($cw * $k) + 4; $th = [int]($ch * $k) + 18
    $rows = [int][Math]::Ceiling($Idx.Count / $Cols)
    $sheet = New-Object System.Drawing.Bitmap ($Cols * $tw), ($rows * $th)
    $g = [System.Drawing.Graphics]::FromImage($sheet)
    $g.Clear([System.Drawing.Color]::FromArgb(255, 36, 36, 44))
    $font = New-Object System.Drawing.Font 'Consolas', 8
    $penR = New-Object System.Drawing.Pen ([System.Drawing.Color]::Yellow), 1
    $penW = New-Object System.Drawing.Pen ([System.Drawing.Color]::Cyan), 1
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    for ($n = 0; $n -lt $Idx.Count; $n++) {
        $i = $Idx[$n]
        $ox = ($n % $Cols) * $tw + 2; $oy = [int][Math]::Floor($n / $Cols) * $th + 16
        $dst = New-Object System.Drawing.RectangleF $ox, $oy, ($cw * $k), ($ch * $k)
        $src = New-Object System.Drawing.RectangleF $x0, $y0, $cw, $ch
        $g.DrawImage($shots[$i], $dst, $src, [System.Drawing.GraphicsUnit]::Pixel)
        $g.DrawRectangle($penR, $ox + ($RestBox[0] - $x0) * $k, $oy + ($RestBox[1] - $y0) * $k, ($RestBox[2] - $RestBox[0]) * $k, ($RestBox[3] - $RestBox[1]) * $k)
        $rg = @($Sw.Burst.Region[$i])
        if ($rg[0] -ge 0) { $g.DrawRectangle($penW, $ox + ($rg[0] - $x0) * $k, $oy + ($rg[1] - $y0) * $k, ($rg[2] - $rg[0]) * $k, ($rg[3] - $rg[1]) * $k) }
        $rd = $Sw.Reads[$i]
        $g.DrawString(('{0}ms n={1}' -f [int]($rd.T - $Sw.Fired), $rd.N), $font, [System.Drawing.Brushes]::White, $ox - 1, $oy - 15)
    }
    $g.Dispose()
    New-Item -ItemType Directory -Force (Split-Path -Parent $Path) | Out-Null
    $sheet.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    $sheet.Dispose()
}

# the warp a switch played, read from its burst: the span from the first empty capture to the last
# empty one (the swap's frame 0 and its empty end), and what the pictures in it were
function Get-SkWarp {
    param($Sw, $RestBox, [int]$MaxN)
    $reads = @($Sw.Reads | Where-Object { $_.T -ge $Sw.Fired })
    $empties = @($reads | Where-Object { $_.N -eq 0 -and $_.T -le $Sw.Fired + 900 })
    $o = [ordered]@{ Reads = $reads; First = $null; Last = $null; Frames = @(); Small = 0; Wide = 0; Clipped = 0; Empty = $empties.Count }
    if ($empties.Count -eq 0) { return [pscustomobject]$o }
    $o.First = $empties[0]; $o.Last = $empties[-1]
    $span = @($reads | Where-Object { $_.I -ge $o.First.I -and $_.I -le $o.Last.I })
    $runs = @(); $prev = $null
    foreach ($r in $span) { if ($r.Hash -ne $prev) { $runs += $r }; $prev = $r.Hash }
    $o.Frames = $runs
    foreach ($r in $span) {
        if ($r.N -eq 0) { continue }
        if ($r.N -lt 0.4 * $MaxN) { $o.Small++ }
        if ($r.Box[0] -lt $RestBox[0] - 25 -or $r.Box[2] -gt $RestBox[2] + 25) { $o.Wide++ }
        $g = @($r.Region)
        if ($g[0] -ge 0 -and ($r.Box[0] -le $g[0] -or $r.Box[2] -ge $g[2] - 1 -or $r.Box[1] -le $g[1] -or $r.Box[3] -ge $g[3] - 1)) { $o.Clipped++ }
    }
    [pscustomobject]$o
}

# what a face switch with a pack's swap atlas must show: -Label names the switch
function Test-SkWarp {
    param([string]$Id, [string]$Label, $Sw, $RestBox, [int]$MaxN, [int]$SwapMs, [string]$Sheet)
    $w = Get-SkWarp $Sw $RestBox $MaxN
    $ok = $w.Empty -ge 1 -and $w.First -and $w.Last
    Check $Id ($ok -and $w.Small -ge 1) "$Label`: a capture with the art much smaller than the face's (under 40 % of its $MaxN lit px): $($w.Small) captures"
    Check $Id ($ok -and $w.Wide -ge 1) "$Label`: a capture with the art reaching more than 25 px wider than the face's resting rect on either side (arms flung wide): $($w.Wide) captures"
    Check $Id ($ok -and $w.Clipped -eq 0) "$Label`: no capture in the warp has art touching the window region's edge (none cut off): $($w.Clipped) of the span"
    Check $Id ($ok -and $w.Empty -ge 2) "$Label`: empty captures (frame 0 and the end): $($w.Empty)"
    if (-not $ok) { return $w }
    # from the first lit picture to the empty one that ends it: every frame but the two empty ones.
    # Not from the first empty capture: that one is asked for while the sheets are decoded on the
    # UI thread (App.swap_start, before the warp's clock), so its time is the ask's, not frame 0's
    $lit = @($w.Frames | Where-Object { $_.N -gt 0 })
    $end = if ($lit.Count) { @($w.Frames | Where-Object { $_.N -eq 0 -and $_.I -gt $lit[-1].I }) | Select-Object -First 1 } else { $null }
    $len = if ($end) { $end.T - $lit[0].T } else { 0 }
    $want = $SwapMs * 14 / 16
    Check $Id ($len -gt $want - 70 -and $len -lt $want + 70) ("$Label`: from the first lit picture to the empty end, {0:N0} ms (14 of the atlas's 16 frames: {1:N0} ms; pick-up {2:N0} ms after the switch file was moved)" -f $len, $want, ($w.First.T - $Sw.Fired))
    # the step between the frames seen after the first one: 30 fps is 33.3 ms
    $f = @($w.Frames | Where-Object { $_.N -gt 0 }); $steps = @()
    for ($i = 1; $i -lt $f.Count; $i++) { $steps += $f[$i].T - $f[$i - 1].T }
    $mean = if ($steps.Count) { ($steps | Measure-Object -Average).Average } else { 0 }
    $ts = ($w.Frames | ForEach-Object { '{0:N0}{1}' -f ($_.T - $Sw.Fired), $(if ($_.N -eq 0) { 'e' } else { '' }) }) -join ' '
    Check $Id ($steps.Count -ge 5 -and $mean -gt 22 -and $mean -lt 48) ("$Label`: {0} distinct pictures in the warp, a new one every {1:N1} ms on average (33.3 at 30 fps; a capture is 16 ms); first seen at ms after the file: {2}" -f $w.Frames.Count, $mean, $ts)
    # after it: the new face at rest, then animating
    $after = @($w.Reads | Where-Object { $_.I -gt $w.Last.I })
    $rest = @($after | Where-Object { $_.T -le $w.Last.T + 700 })
    $hs = @($rest | ForEach-Object { $_.Hash } | Select-Object -Unique)
    $g = @($after[0].Region)
    Check $Id ($after.Count -gt 5 -and $after[0].N -gt 0.6 * $MaxN -and $after[0].Box[0] -gt $g[0] -and $after[0].Box[2] -lt $g[2]) "$Label`: the picture after the end is a whole face ($($after[0].N) px, box $($after[0].Box -join ','), region $($g -join ',')), the window region back to the face's"
    Check $Id ($hs.Count -ge 3) "$Label`: the face then animates (the warp's end to 700 ms on: $($hs.Count) distinct pictures)"
    if ($Sheet) {
        $idx = @($w.Frames | ForEach-Object { $_.I })
        Save-SkSheet $Sheet $Sw $idx $RestBox
    }
    $w
}

$sc['mascot.3'] = @{ What = 'Tier 1 of a pack''s swap atlas (private Skippy pack): a face switch plays moods/swap.* once at 30 fps in the face''s place (tiny, wide, empty frames, none cut off by the window region), ends on the new face and animates on, a second switch plays it again; a pack with no swap files still pops'; Run = {
        $id = 'mascot.3'
        $pack = Join-Path $script:Repo 'data\skins\skippy'
        if (-not ((Test-Path -LiteralPath (Join-Path $pack 'skin.json')) -and (Test-Path -LiteralPath (Join-Path $pack 'moods\swap.png')) -and (Test-Path -LiteralPath (Join-Path $pack 'moods\swap.json')))) {
            Hand $id 'skipped: the private Skippy pack (data/skins/skippy with moods/swap.json and swap.png) is not on this PC, so its warp is not run'
            return
        }
        $meta = Get-Content -Raw -LiteralPath (Join-Path $pack 'moods\swap.json') | ConvertFrom-Json
        $swapMs = [int][Math]::Floor(([int]$meta.frames * 1000 + [int]$meta.fps - 1) / [int]$meta.fps)
        $out = Join-Path $script:Repo 'data\live\overlay-skins\mascot.3'
        New-Item -ItemType Directory -Force $out | Out-Null
        # a sandbox wearing a copy of the pack, its lines muted so none holds a mood over the scene's
        $new = {
            param([string]$Name, [switch]$NoSwap)
            $sb = New-LiveSandbox $Name
            Copy-LiveSkin $sb $pack
            if ($NoSwap) {
                $d = Join-Path $sb.Data 'skins\skippy\moods'
                Remove-Item -LiteralPath (Join-Path $d 'swap.json'), (Join-Path $d 'swap.png') -Force
            }
            Write-SkMute $sb
            $sb
        }
        $up = {
            param($Sb)
            $ov = Start-SkOverlay $Sb -Skin 'skippy' -SceneSeam
            $null = Send-LiveDrive $ov 'hover -' -SettleMs 2000
            $ov
        }

        # (A) the real pack: idle -> angry -> idle
        $sb = & $new 'mascot3a'
        $ov = & $up $sb
        $st = Get-SkStage $ov
        Check $id ([bool]$st) 'the stage window is up in Character view wearing skippy'
        if (-not $st) { $null = Stop-LiveOverlay $ov; return }
        $rest = Get-SkRest $ov $st.Hwnd
        $rb = @($rest.Box)
        Check $id ($rb.Count -eq 4 -and $rest.MaxN -gt 5000) ("the idle face at rest: art box $($rb -join ',') ($($rb[2] - $rb[0] + 1)x$($rb[3] - $rb[1] + 1) px, up to $($rest.MaxN) px lit) in a $($st.W)x$($st.H) window")
        $n = 0
        foreach ($m in 'angry', 'idle') {
            $n++
            Wait-LiveMs $ov 1500
            $sw = Invoke-SkSwitch $ov $st.Hwnd "mood $m 600000"
            $w = Test-SkWarp $id "switch $n (-> $m)" $sw $rb $rest.MaxN $swapMs (Join-Path $out "warp-switch$n.png")
            if ($w.First) {
                $held = $w.Frames | Where-Object { $_.N -gt 0 } | Select-Object -First 1
                $stall = if ($held) { $held.T - $w.First.T } else { 0 }
                if ($stall -gt 100) {
                    Hand $id ("switch ${n}: {0:N0} ms from the pick-up to the warp's first lit picture: the new face's sheet (and the swap's) is decoded on the UI thread before the warp's clock starts (App.swap_start; FUTURE_WORK 'A mood switch decodes on the UI thread'), the old face standing still meanwhile. No frame is lost to it. Lit pictures seen: {1}" -f $stall, ($w.Frames | Where-Object { $_.N -gt 0 } | Measure-Object).Count)
                }
            }
            Dispose-SkBurst $sw
        }
        $lg = Get-SkLog $ov
        Check $id ((@(Get-SkLogLines $ov '^ui: mood angry').Count -eq 1) -and (@(Get-SkLogLines $ov '^ui: mood idle, ').Count -ge 1)) 'the log has one "ui: mood angry" line and the switch back to idle'
        Check $id ($lg -notmatch '(?i)no swap|swap\.png|swap atlas') 'the log has no "no swap" or swap decode failure line'
        $null = Stop-LiveOverlay $ov

        # (E) the same pack with no swap files: the old pop, and swap never in the log
        $sb = & $new 'mascot3b' -NoSwap
        $ov = & $up $sb
        $st = Get-SkStage $ov
        Check $id ([bool]$st) 'no-swap copy: the stage window is up'
        if (-not $st) { $null = Stop-LiveOverlay $ov; return }
        $rest = Get-SkRest $ov $st.Hwnd 3000
        $rb = @($rest.Box)
        Wait-LiveMs $ov 800
        $sw = Invoke-SkSwitch $ov $st.Hwnd 'mood angry 600000'
        $reads = @($sw.Reads | Where-Object { $_.T -ge $sw.Fired })
        $emp = @($reads | Where-Object { $_.N -eq 0 -and $_.T -le $sw.Fired + 900 })
        $after = if ($emp.Count) { @($reads | Where-Object { $_.I -gt $emp[-1].I }) } else { @() }
        Check $id ($emp.Count -ge 1) "no-swap copy: the old pop plays (a capture with the picture gone: $($emp.Count))"
        if ($emp.Count) {
            $endAt = $emp[-1].T - $sw.Fired
            Check $id ($endAt -lt 400) ("no-swap copy: the pop's last empty capture is {0:N0} ms after the file (its 200 ms and the pick-up; the warp's is about 570)" -f $endAt)
            Check $id ($after.Count -gt 5 -and $after[0].N -gt 0.6 * $rest.MaxN) "no-swap copy: then the new face ($($after[0].N) px lit)"
        }
        Check $id ((Get-SkLog $ov) -notmatch '(?i)swap') 'no-swap copy: the log never says swap'
        Dispose-SkBurst $sw
        $null = Stop-LiveOverlay $ov
        Hand $id 'the warp''s look at the real 30 fps on the user''s own overlay (PrintWindow takes a picture about every 16 ms, so it shows which pictures were drawn and about when, not that the eye sees smooth motion); the pop''s look; the same on a high-DPI screen'
    } }

# ---- the menu -------------------------------------------------------

# the visible windows of the overlay that were not there before (by handle), the largest first
function Get-SkNewWindows {
    param($Ov, $Before)
    $known = @{}; foreach ($w in $Before) { $known["$($w.Hwnd)"] = 1 }
    @(Get-LiveWindows $Ov -Visible | Where-Object { -not $known["$($_.Hwnd)"] } | Sort-Object { $_.W * $_.H } -Descending)
}

$sc['skin-menu.1'] = @{ What = 'the menu by the drive in both views and both themes - hover, right, click gear, the keys, enter, esc, menu-close; Demo (Record) mode refused outside a checkout; --settings export opens the Export page'; Run = {
        $id = 'skin-menu.1'
        $sb = New-LiveSandbox 'menu1'
        Write-SkMute $sb
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'menu idle' -Status idle), (New-LiveRow -Title 'menu busy' -Status busy))
        $ov = Start-SkOverlay $sb
        $null = Send-LiveDrive $ov 'hover hud' -SettleMs 600
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.hud) 'Character view is up and the pointer rests on the HUD (hover hud)'
        $menu = { (Get-LiveUi $ov).drawn.menu }
        $before = @(Get-LiveWindows $ov -Visible)
        $null = Send-LiveDrive $ov 'right' -SettleMs 700
        $m = & $menu
        Check $id ([bool]$m.open) 'a right click on the HUD opens the menu'
        $new = @(Get-SkNewWindows $ov $before)
        Check $id ($new.Count -ge 1) "the menu is a window of its own ($($new.Count) new: $(if ($new.Count) { Format-LiveWindow $new[0] }))"
        $darkMean = -1
        if ($new.Count) {
            $bm = Save-LiveCapture $new[0].Hwnd (Join-Path $sb.Shots 'menu-dark.png')
            $stt = Get-LivePixelStats $bm
            Check $id (-not (Test-LiveBlank $bm)) "the menu draws something ($($stt.Distinct) colours, mean $([int]$stt.MeanR),$([int]$stt.MeanG),$([int]$stt.MeanB))"
            $darkMean = ($stt.MeanR + $stt.MeanG + $stt.MeanB) / 3
            $bm.Dispose()
        }
        # the keys: down lights the first row, down to the Skin head, right opens it (the first pack lit), esc shuts a level
        $null = Send-LiveDrive $ov 'menu-key down' -SettleMs 200
        $m = & $menu
        Check $id ([bool]@($m.lit)[0]) "a key on the menu lights a row ($(@($m.lit)[0]))"
        $n = 0
        while (@((& $menu).lit)[0] -ne 'skin' -and $n -lt 30) { $null = Send-LiveDrive $ov 'menu-key down' -SettleMs 120; $n++ }
        $m = & $menu
        Check $id (@($m.lit)[0] -eq 'skin') "down $n times reaches the Skin head ($(@($m.lit) -join '/'))"
        $null = Send-LiveDrive $ov 'menu-key right' -SettleMs 500
        $m = & $menu
        Check $id ([bool]$m.sub -and @($m.lit)[1] -eq 'skin-pack') "right opens the Skin submenu with a pack lit first ($(@($m.lit) -join '/'))"
        $null = Send-LiveDrive $ov 'menu-key esc' -SettleMs 400
        $m = & $menu
        Check $id ($m.open -and -not $m.sub) 'esc shuts the Skin level, the menu stays'
        $null = Send-LiveDrive $ov 'menu-key esc' -SettleMs 400
        $m = & $menu
        Check $id (-not $m.open) 'esc again shuts the menu'
        # enter on Panel view: the other view
        $null = Send-LiveDrive $ov 'right' -SettleMs 500
        $n = 0
        while (@((& $menu).lit)[0] -ne 'panel-view' -and $n -lt 30) { $null = Send-LiveDrive $ov 'menu-key down' -SettleMs 120; $n++ }
        $null = Send-LiveDrive $ov 'menu-key enter' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.menu.open -and -not $u.drawn.hud -and (Get-SkLog $ov) -match 'ui: disguise on') 'enter on Panel view shuts the menu and puts the tile panel on (ui: disguise on)'
        # Panel view: the bar's gear and a right click open it, menu-close shuts it
        $null = Send-LiveDrive $ov 'click gear' -SettleMs 600
        Check $id ([bool](& $menu).open) 'Panel view: the bar''s gear opens the menu'
        $null = Send-LiveDrive $ov 'menu-close' -SettleMs 300
        Check $id (-not (& $menu).open) 'menu-close shuts it'
        $null = Send-LiveDrive $ov 'right' -SettleMs 500
        Check $id ([bool](& $menu).open) 'Panel view: a right click opens it'
        $null = Send-LiveDrive $ov 'menu-close' -SettleMs 300
        # the theme: the light menu is brighter than the dark one
        Write-LiveSnap $sb -Config @{ theme = 'light' }
        $ok = Wait-SkFor $ov { (Get-LiveUi $ov).drawn.theme -eq 'light' } 8000
        Check $id $ok 'the config theme light is drawn (drawn.theme light)'
        $before = @(Get-LiveWindows $ov -Visible)
        $null = Send-LiveDrive $ov 'right' -SettleMs 700
        $new = @(Get-SkNewWindows $ov $before)
        if ($new.Count -and $darkMean -ge 0) {
            $bm = Save-LiveCapture $new[0].Hwnd (Join-Path $sb.Shots 'menu-light.png')
            $stt = Get-LivePixelStats $bm
            $lightMean = ($stt.MeanR + $stt.MeanG + $stt.MeanB) / 3
            $bm.Dispose()
            Check $id ($lightMean -gt $darkMean + 40) ("the menu in the light theme is brighter than in the dark ({0:N0} against {1:N0} mean)" -f $lightMean, $darkMean)
        } else { Check $id $false "the light menu window was not found ($($new.Count) new windows)" }
        $null = Send-LiveDrive $ov 'menu-close' -SettleMs 300
        # Demo mode (the Record mode the step names; no menu item of its own, so the drive asks for it): a data folder that is no checkout refuses it
        $null = Send-LiveDrive $ov 'menu demo' -SettleMs 600
        $lg = Get-SkLog $ov
        Check $id ($lg -notmatch 'ui: menu demo' -and $lg -notmatch 'ui: demo mode') 'Demo mode is refused here (no tools/overlay_scene.py beside the data folder): a drive asking for it does nothing'
        $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
        Check $id ([bool](Get-LiveUi $ov).drawn.hud -and (Get-SkLog $ov) -match 'ui: menu character-view') 'the menu item Character view brings the HUD back, and a pick that is not refused is logged (the control of the Demo line above)'
        $null = Stop-LiveOverlay $ov
        # Export has left the menu for the Settings window: the exe on the sandbox root, cloaked, over a home of its own
        Write-SkText (Join-Path $sb.Root 'Chat-Session-Agent-Mk5.ps1') "# loader`n"
        $userHome = Join-Path $sb.Root 'home'
        $null = New-Item -ItemType Directory -Force -Path $userHome
        $drive = Join-Path $sb.Data 'settings-drive'
        $read = Join-Path $sb.Data 'drive-text\settings-page.txt'
        $psi = [Diagnostics.ProcessStartInfo]::new($ov.Exe, ('--settings export --root "{0}"' -f $sb.Root))
        $psi.UseShellExecute = $false
        $psi.WorkingDirectory = $userHome
        foreach ($k in 'CHATQ_CLOAK', 'CHATQ_NOFRONT') { $psi.Environment[$k] = '1' }
        $psi.Environment['CHATQ_SETTINGS_DRIVE'] = $drive
        foreach ($k in 'USERPROFILE', 'HOME') { $psi.Environment[$k] = $userHome }
        $psi.Environment['APPDATA'] = Join-Path $userHome 'AppData\Roaming'
        $psi.Environment['LOCALAPPDATA'] = Join-Path $userHome 'AppData\Local'
        $psi.Environment['CLAUDE_CONFIG_DIR'] = $sb.Claude
        $psi.Environment['CODEX_HOME'] = Join-Path $userHome '.codex'
        $p = [Diagnostics.Process]::Start($psi)
        $send = { param($line) Write-SkText "$drive.tmp" "$line`n"; Move-Item -LiteralPath "$drive.tmp" $drive -Force }
        try {
            $page = ''
            $t = [Diagnostics.Stopwatch]::StartNew()
            while ($page -ne 'export' -and -not $p.HasExited -and $t.ElapsedMilliseconds -lt 30000) {
                if (-not (Test-LivePath $drive)) { & $send 'text page' }
                Start-Sleep -Milliseconds 300
                try { $page = [IO.File]::ReadAllText($read) } catch { }
            }
            Check $id ($page -eq 'export') "--settings export opens the Settings window on its Export page (page '$page')"
            while ((Test-LivePath $drive) -and -not $p.HasExited -and $t.ElapsedMilliseconds -lt 35000) { Start-Sleep -Milliseconds 100 }
            if (-not $p.HasExited) { & $send 'close' }
            $gone = $p.WaitForExit(15000)
            Check $id ($gone -and $p.ExitCode -eq 0) "the Settings window closes and ends 0 ($(if ($gone) { $p.ExitCode } else { 'still running' }))"
        } finally { if (-not $p.HasExited) { try { $p.Kill() } catch { } } }
        Hand $id 'Record mode for real (Demo mode in a checkout starts a console and the director, tests/live/overlay-scene.ps1 scene-director.4 drives its one-shots); the menu''s look against the goldens menu-dark, menu-light and menu-skin-lit is Tier 0 (menu.rs and the golden compare), here only brightness and colours are read' } }

# ---- switching skins -----------------------------------------

$sc['skin-menu.2'] = @{ What = 'Skin menu picks wear a pack, a broken one is greyed, a pack deleted under the running panel falls back to the default in a second with one log line, Refresh brings it back, a dozen switches leak nothing'; Run = {
        $id = 'skin-menu.2'
        $sb = New-LiveSandbox 'menu2'
        Write-SkMute $sb
        $mA = [ordered]@{ idle = @{ Fps = 1; Colors = @(, @(255, 0, 255)) } }
        $mB = [ordered]@{ idle = @{ Fps = 1; Colors = @(, @(0, 255, 0)) } }
        $null = New-SkPack $sb 'sk-a' $mA -Version '2.0.0' -Name 'Pack A'
        $null = New-SkPack $sb 'sk-b' $mB
        $bad = New-SkPack $sb 'sk-bad' $mB
        Remove-Item -LiteralPath (Join-Path $bad 'moods\idle.png') -Force
        $pal = [ordered]@{ a = @(255, 0, 255); b = @(0, 255, 0) }
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'skin idle' -Status idle))
        $ov = Start-SkOverlay $sb
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 300
        $skin = { (Get-LiveUi $ov).drawn.skin }
        Check $id ((& $skin) -eq 'default') 'the built-in skin is worn at the start'
        # a pick of a pack
        $null = Send-LiveDrive $ov 'menu skin sk-a' -SettleMs 1200
        Check $id ((& $skin) -eq 'sk-a') "a Skin menu pick wears the pack (drawn.skin $(& $skin))"
        $f = Read-SkFace $ov $pal
        Check $id ($f -eq 'a') "its face is on the stage ($f)"
        Check $id ((Get-SkState $ov).skin -eq 'sk-a') 'overlay-state.json keeps the pick (skin sk-a)'
        # a broken pack is greyed: a pick does nothing
        $null = Send-LiveDrive $ov 'menu skin sk-bad' -SettleMs 800
        Check $id ((& $skin) -eq 'sk-a' -and (Get-SkLog $ov) -notmatch 'ui: skin sk-bad') 'the broken pack is greyed (moods/idle.png gone): a pick of it does nothing'
        # the pack deleted while shown: the default within a second, one line, the pick kept
        Remove-Item -LiteralPath (Join-Path $sb.Data 'skins\sk-a') -Recurse -Force
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $ok = $false
        while ($sw.ElapsedMilliseconds -lt 5000 -and -not $ok) { $ok = ((& $skin) -eq 'default'); if (-not $ok) { Start-Sleep -Milliseconds 100 } }
        $took = $sw.ElapsedMilliseconds
        Check $id ($ok -and $took -lt 2500) "the pack deleted under the running panel: the default is worn after $took ms"
        Wait-LiveMs $ov 1500
        $gone = @(Get-SkLogLines $ov '^skin sk-a: .*; using default$')
        Check $id ($gone.Count -eq 1) "one log line says it, $($gone.Count) found ($(if ($gone.Count) { $gone[0].Text }))"
        Check $id ((Get-SkState $ov).skin -eq 'sk-a') 'the pick is kept in overlay-state.json, so Refresh or the next start brings it back'
        $f = Read-SkFace $ov $pal
        Check $id ($f -ne 'a') "the stage is not the pack's face any more ($(if ($f) { $f } else { 'the default art' }))"
        # put it back and Refresh
        $null = New-SkPack $sb 'sk-a' $mA -Version '2.0.0' -Name 'Pack A'
        $null = Send-LiveDrive $ov 'menu skin-refresh' -SettleMs 1200
        Check $id ((& $skin) -eq 'sk-a' -and (Read-SkFace $ov $pal) -eq 'a') 'the folder put back and Refresh: the pack is worn again'
        # a dozen switches, begun and ended on the default, whose sheet is the largest here
        $null = Send-LiveDrive $ov 'menu skin default' -SettleMs 1200
        $mb0 = Get-SkMB $ov
        $wrong = 0
        for ($i = 0; $i -lt 12; $i++) {
            $want = @('sk-b', 'sk-a', 'default')[$i % 3]
            $null = Send-LiveDrive $ov "menu skin $want" -SettleMs 500
            if ((& $skin) -ne $want) { $wrong++ }
        }
        $mb1 = Get-SkMB $ov
        Check $id ($wrong -eq 0) "twelve picks in a row, each one worn ($wrong wrong)"
        Check $id (($mb1 - $mb0) -lt 25) "private bytes after a dozen switches $mb0 MB before, $mb1 MB after (limit +25 MB)"
        $null = Stop-LiveOverlay $ov
        Hand $id 'on a real screen: the real tray''s Skin submenu (a tick, the greyed pack''s tooltip) and the Refresh button of the Settings window''s Skin page, by real clicks with its foreground rights and keyboard, mixed DPI, and the tray icon''s look after a switch (the icon swap is App::wear_skin''s set_art; CHATQ_NOTRAY keeps it from being read here)' } }

# ---- the skin's lines ---------------------------------------

# One run of the real overlay on a fresh data folder (no skin-state.json): a chat goes to
# a permission ask and stays, then finishes; the rank-2 finish line waits its 45 s; then
# a restart on the same folder and a second chat's ask. Both scenarios below read it.
function Invoke-SkLinesRun {
    if ($script:SkLines) { return $script:SkLines }
    $r = [ordered]@{}
    $sb = New-LiveSandbox 'lines'
    $sid = [guid]::NewGuid().ToString()
    $row = { param([string]$s, [string]$sess, [string]$detail) $x = @{}; if ($detail) { $x.detail = $detail }; New-LiveRow -Title 'lines chat' -Status $s -SessionId $sess -Project 'alpha' -Extra $x }
    $perm = 'Waiting for permission to use Bash'
    Write-LiveSnap $sb -Rows @(& $row 'idle' $sid '')
    $ov = Start-SkOverlay $sb
    $null = Send-LiveDrive $ov 'hover -' -SettleMs 300
    Wait-LiveMs $ov 3000
    $r.MB0 = Get-SkMB $ov
    $r.Said0 = [string](Get-LiveUi $ov).drawn.said
    Write-LiveSnap $sb -Rows @(& $row 'needs-input' $sid $perm)
    $r.PermUp = Wait-SkFor $ov { [bool](Get-SkLogLines $ov '^ui: line perm P1$') } 15000
    $null = Wait-SkFor $ov { [string](Get-LiveUi $ov).drawn.said -ne '' } 4000
    $r.SaidPerm = [string](Get-LiveUi $ov).drawn.said
    Wait-LiveMs $ov 12000
    $r.SaidHeld = [string](Get-LiveUi $ov).drawn.said
    $r.LinesWhileHeld = @(Get-SkLogLines $ov '^ui: line ').Count
    $r.FlipSec = ((Get-Date) - $ov.Process.StartTime).TotalSeconds
    Write-LiveSnap $sb -Rows @(& $row 'idle' $sid '')
    $sw = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Milliseconds 200
    $r.PermEnded = Wait-SkFor $ov { [string](Get-LiveUi $ov).drawn.said -ne $r.SaidPerm } 6000
    $r.PermEndMs = $sw.ElapsedMilliseconds
    $r.DoneUp = Wait-SkFor $ov { [bool](Get-SkLogLines $ov '^ui: line done P2$') } 80000
    $d = @(Get-SkLogLines $ov '^ui: line done P2$')
    $r.DoneAt = if ($d.Count) { $d[0].At } else { -1 }
    $null = Wait-SkFor $ov { [string](Get-LiveUi $ov).drawn.said -ne '' } 4000
    $r.SaidDone = [string](Get-LiveUi $ov).drawn.said
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $r.DoneGone = Wait-SkFor $ov { [string](Get-LiveUi $ov).drawn.said -eq '' } 20000
    $r.DoneShownS = $sw.Elapsed.TotalSeconds
    $r.Lines = @(Get-SkLogLines $ov '^ui: line ')
    $r.LineMood = @(Get-SkLogLines $ov '^ui: mood .*: a line is said$').Count
    # the line's end switches the face back: its transition's sheet is held while it plays (0.6 s)
    Wait-LiveMs $ov 2000
    $r.MB1 = Get-SkMB $ov
    $r.Log1 = Get-SkLog $ov
    $null = Stop-LiveOverlay $ov
    $f = Join-Path $sb.Data 'skin-state.json'
    $r.StateFile = Test-Path -LiteralPath $f
    $r.State1 = if ($r.StateFile) { try { [IO.File]::ReadAllText($f) | ConvertFrom-Json } catch { $null } } else { $null }
    # a restart on the same folder: its first look is the baseline again, then a second chat asks
    $sid2 = [guid]::NewGuid().ToString()
    Write-LiveSnap $sb -Rows @(& $row 'idle' $sid2 '')
    $ov = Start-SkOverlay $sb
    $null = Send-LiveDrive $ov 'hover -' -SettleMs 300
    Wait-LiveMs $ov 3000
    Write-LiveSnap $sb -Rows @(& $row 'needs-input' $sid2 $perm)
    $r.Perm2Up = Wait-SkFor $ov { [string](Get-LiveUi $ov).drawn.said -ne '' } 15000
    $r.SaidPerm2 = [string](Get-LiveUi $ov).drawn.said
    Wait-LiveMs $ov 1500
    $null = Stop-LiveOverlay $ov
    $r.State2 = try { [IO.File]::ReadAllText($f) | ConvertFrom-Json } catch { $null }
    $script:SkLines = $r
    $r
}

$sc['skin-lines.1'] = @{ What = 'the skin''s lines appear live - a permission ask is said and held, the finish waits its 45 s, skin-state.json keeps them across a restart'; Run = {
        $id = 'skin-lines.1'
        $r = Invoke-SkLinesRun
        Check $id ($r.Said0 -eq '') 'nothing is said at the start (the first look is the baseline)'
        Check $id ($r.PermUp -and $r.SaidPerm) "a chat that asks for permission is said at once: `"$($r.SaidPerm)`""
        Check $id ($r.SaidHeld -eq $r.SaidPerm) 'the line is still the one on the slot 12 s on, while the chat has not answered'
        Check $id ($r.PermEnded) "it comes off the slot when the chat moves on ($($r.PermEndMs) ms)"
        $gap = $r.DoneAt - $r.FlipSec
        Check $id ($r.DoneUp -and $gap -ge 43 -and $gap -le 63) ("the finish line comes {0:N1} s after the first one ended (the 45 s spacing)" -f $gap)
        Check $id ($r.SaidDone -and $r.SaidDone -ne $r.SaidPerm) "the finish line is another line: `"$($r.SaidDone)`""
        Check $id ($r.StateFile) 'skin-state.json is written under the data folder'
        $h1 = @($r.State1.hist)
        Check $id ($h1.Count -ge 2 -and @($h1 | Where-Object { $_.id -eq 'perm' -and $_.pri -eq 'P1' }).Count -ge 1 -and @($h1 | Where-Object { $_.id -eq 'done' -and $_.pri -eq 'P2' }).Count -ge 1) "its history has the permission line (P1) and the finish line (P2) ($($h1.Count) entries)"
        Check $id ($r.Perm2Up) 'after a restart a second chat''s ask is said again'
        $h2 = @($r.State2.hist)
        $same = $h2.Count -ge 2 -and $h1.Count -ge 2 -and $h2[0].at -eq $h1[0].at -and $h2[1].at -eq $h1[1].at -and $h2[1].text -eq $h1[1].text
        Check $id ($h2.Count -gt $h1.Count -and $same) "the history survived the restart whole and grew ($($h1.Count) to $($h2.Count) entries); the second ask was said as `"$($r.SaidPerm2)`""
        Hand $id 'on a real chat: the lines in the speech box beside real work, their pacing over minutes. Here the clock''s lines (morning, late, back) are off under the drive, so only the snapshot''s events speak; the rules over a fixed clock are Tier 0 (skin-pick.json, pick.rs every_pick_vector_says_its_lines, events.rs and overlay-events.json)' } }

$sc['skin-lines-judge.1'] = @{ What = 'the lines engine (not collect judge.rs/chip.rs: those are TIER0/HAND) - the skin''s line engine live - ranks in the log, the permission line held until answered, the finish line short, 45 s spacing, the face held while a line is said, the history, no repeat after a restart, memory flat'; Run = {
        $id = 'skin-lines-judge.1'
        $r = Invoke-SkLinesRun
        $l = @($r.Lines)
        $seq = ($l | ForEach-Object { ($_.Text -replace '^ui: line ', '') }) -join ' | '
        Check $id ($l.Count -ge 2 -and $l[0].Text -eq 'ui: line perm P1' -and $l[1].Text -eq 'ui: line done P2') "the log lines are 'ui: line <id> <rank>': perm P1, then done P2 ($seq)"
        Check $id ($r.LinesWhileHeld -eq 1) "the permission line holds with no other line over 12 s ($($r.LinesWhileHeld) line while it held)"
        Check $id ($r.PermEnded -and $r.PermEndMs -lt 4000) "it is off the slot within 4 s of the chat's answer ($($r.PermEndMs) ms)"
        $gap = $r.DoneAt - $r.FlipSec
        Check $id ($gap -ge 43) ("the rank-2 line waited the 45 s since the last one ended ({0:N1} s)" -f $gap)
        Check $id ($r.DoneGone -and $r.DoneShownS -ge 1.5 -and $r.DoneShownS -le 14) ("the finish line is on the slot for {0:N1} s, a few seconds" -f $r.DoneShownS)
        Check $id ($r.LineMood -ge 1) "the face is held while a line is said ('ui: mood ...: a line is said', $($r.LineMood) lines)"
        $h = @($r.State1.hist)
        $p = @($h | Where-Object { $_.id -eq 'perm' })
        $d = @($h | Where-Object { $_.id -eq 'done' })
        Check $id ($p.Count -ge 1 -and $d.Count -ge 1 -and ($d[0].at - $p[0].at) -ge 55000) "skin-state.json hist records both with their times ($(if ($p.Count -and $d.Count) { [int](($d[0].at - $p[0].at) / 1000) } else { '?' }) s apart: 12 s held, then the 45 s)"
        Check $id (($r.State1.lastP1 -gt 0) -and ($r.State1.lastP2 -gt 0) -and $r.State1.lastEv -eq 'done') 'lastP1, lastP2 and lastEv are kept (the engine''s marks)'
        Check $id ($r.State2.cool.done -eq $r.State1.cool.done -and $r.State2.lastP2 -eq $r.State1.lastP2 -and @($r.State2.bags.PSObject.Properties).Count -ge 2) 'after the restart the engine''s marks are the ones it left (the finish line''s 2 min cooldown, lastP2, the shuffle bags): nothing is said twice for a restart (the default bank has one wording per event, so a changed wording cannot be read here)'
        Check $id (($r.MB1 - $r.MB0) -lt 15) "private bytes $($r.MB0) MB at the start, $($r.MB1) MB after the lines (an hour is by hand)"
        Hand $id 'with a real chat''s permission ask, five minutes of work and an hour of private bytes. The rank and throttle rules over a fixed clock are Tier 0: native/vectors/skin-pick.json (pick.rs), overlay-events.json (events.rs). overlay-judge.json and collect/tests/judge.rs are not about the lines: they decide who holds a chat when the chip opens it' } }

# ---- minimize, the queue button, close and the tray -----------

function Get-SkSeen { param($Ov) @(Get-LiveWindows $Ov -Visible).Count }
function Get-SkNowMs { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }

$sc['panel-lifecycle-tray.1'] = @{ What = 'S23.7: hiding (the hotkey; the X does it only with a tray icon) hides the panel and bar, the tray icon brings it back, also across a restart while hidden; the bar''s queue button opens the column beside the panel, which stays, the hotkey hides both, the host''s queue off closes the column; close hides it for the host; a balloon is shown once'; Run = {
        $id = 'panel-lifecycle-tray.1'
        $sb = New-LiveSandbox 'life1'
        Write-SkMute $sb
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'life idle' -Status idle), (New-LiveRow -Title 'life busy' -Status busy))
        $ov = Start-SkOverlay $sb -Panel
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 300
        $up = Get-SkSeen $ov
        Check $id ($up -ge 2) "the panel and its bar are up ($up windows)"
        # hide (no minimize button now; the X hides only with a tray icon, which this run has none of, so the hotkey stands in): hidden at once, the place kept in overlay-state.json, no verb to the host
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 700
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.hidden -and (Get-SkSeen $ov) -eq 0 -and (Get-SkState $ov).hidden -eq $true) "hiding hides panel and bar both (drawn.hidden $($u.drawn.hidden), $(Get-SkSeen $ov) windows up, overlay-state.json hidden $((Get-SkState $ov).hidden))"
        # the tray icon brings it back, and takes it away again
        $null = Send-LiveDrive $ov 'tray-left' -SettleMs 900
        Check $id (-not (Get-LiveUi $ov).drawn.hidden -and (Get-SkSeen $ov) -ge 2) 'a click on the tray icon (tray-left) brings the panel and bar back'
        $null = Send-LiveDrive $ov 'tray-left' -SettleMs 700
        Check $id ([bool](Get-LiveUi $ov).drawn.hidden -and (Get-SkSeen $ov) -eq 0) 'a click on it again hides them'
        # stop and start while hidden: still hidden, the tray icon brings it back
        $null = Stop-LiveOverlay $ov
        $ov = Start-SkOverlay $sb -Panel -State @{ hidden = $true }
        Wait-LiveMs $ov 1000
        Check $id ([bool](Get-LiveUi $ov).drawn.hidden -and (Get-SkSeen $ov) -eq 0) 'stopped and started while hidden: it starts hidden (the state file keeps it)'
        $null = Send-LiveDrive $ov 'tray-left' -SettleMs 900
        Check $id (-not (Get-LiveUi $ov).drawn.hidden -and (Get-SkSeen $ov) -ge 2) 'the tray icon brings it back after the restart'
        # the queue button (drive: max): queue-show to the host, the column kept open and said in queueAt; the panel stays though the snapshot says the console is up
        $null = Send-LiveDrive $ov 'click max' -SettleMs 600
        Check $id ((Get-SkCmd $ov) -match '(?m) queue-show$' -and (Get-SkState $ov).queue -eq $true) 'the bar''s queue button sends queue-show to the host and keeps the column open (overlay-state.json queue)'
        Write-LiveSnap $sb -Ui @{ console = $true }
        Wait-LiveMs $ov 1500
        $u = Get-LiveUi $ov
        Check $id ((Get-SkSeen $ov) -ge 2 -and $null -ne $u.queueAt) "with the snapshot saying the console is up (ui.console) the panel stays, the column's place in queueAt ($(@($u.queueAt) -join ','))"
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 500
        $ok = Wait-SkFor $ov { (Get-SkSeen $ov) -eq 0 -and (Get-SkCmd $ov) -match '(?m) queue-hide$' } 6000
        Check $id ($ok -and (Get-SkState $ov).queue -eq $true) 'the hotkey hides the panel and takes the column with it: queue-hide to the host, the column still kept open'
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 500
        $ok = Wait-SkFor $ov { (Get-SkSeen $ov) -ge 2 -and (Get-SkCmd $ov) -match '(?m) queue-quiet$' } 6000
        Check $id $ok 'and again: the panel is back, the column with it without the keyboard (queue-quiet)'
        # the console asking to close (Alt+F4) reaches the panel as the host's `queue off`
        Write-LiveSnap $sb -Ui @{ console = $false } -Commands @(@{ id = 9402; at = (Get-SkNowMs); verb = 'queue off' })
        $ok = Wait-SkFor $ov { (Get-SkState $ov).queue -eq $false -and $null -eq (Get-LiveUi $ov).queueAt } 6000
        Check $id ($ok -and (Get-SkSeen $ov) -ge 2 -and [regex]::Matches((Get-SkCmd $ov), '(?m) queue-hide$').Count -eq 2) 'the host''s queue off closes the column and leaves the panel: a second queue-hide, queueAt null'
        # close: the verb, then the host's closing word hides the panel for good
        $null = Send-LiveDrive $ov 'click close' -SettleMs 600
        Check $id ((Get-SkCmd $ov) -match '(?m) close$') 'the X sends close to the host'
        Write-LiveSnap $sb -Ui @{ closing = $true }
        $ok = Wait-SkFor $ov { (Get-SkSeen $ov) -eq 0 } 6000
        Check $id $ok 'the host says closing (ui.closing): panel and bar are gone'
        Write-LiveSnap $sb -Ui @{ closing = $false }
        $ok = Wait-SkFor $ov { (Get-SkSeen $ov) -ge 2 } 6000
        Check $id $ok 'the host asked for again (cyberdeck) takes it back: ui.closing false, the panel is up'
        # a balloon is shown once: the same event id in every later snapshot says nothing more
        $ev = [ordered]@{ id = 'life-1'; at = (Get-SkNowMs); kind = 'balloon'; title = 'Mk.5'; text = 'Hidden. The tray icon brings it back.'; ms = 3000; icon = 'Info' }
        Write-LiveSnap $sb -Events @($ev)
        $ok = Wait-SkFor $ov { @(Get-SkLogLines $ov '^ui: balloon').Count -ge 1 } 6000
        Wait-LiveMs $ov 4000
        $n = @(Get-SkLogLines $ov '^ui: balloon').Count
        Check $id ($ok -and $n -eq 1) "a balloon event is shown once ($n 'ui: balloon' lines over 4 s of snapshots carrying it)"
        $null = Stop-LiveOverlay $ov
        Hand $id 'the balloon''s once-only rule is the host''s (the host decides when to send the event); a new shell or VS Code window not starting a closed overlay, and cyberdeck starting it, are the PowerShell side: Tier 0 overlay-closed.json (collect/tests/closed.rs) and tests/sections/overlay.ps1. The real Explorer tray icon and its real balloon are by hand' } }

$sc['panel-lifecycle-tray.2'] = @{ What = 'S23.18: a close by hand held in the panel - closing from the first snapshot keeps the panel away, the tray icon and hotkey only ask the host to show it, a snapshot without closing brings it back; the host''s part is Tier 0'; Run = {
        $id = 'panel-lifecycle-tray.2'
        $sb = New-LiveSandbox 'life2'
        Write-SkMute $sb
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'closed idle' -Status idle)) -Ui @{ closing = $true }
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -SettleMs 800 -TimeoutMs 25000
        Wait-LiveMs $ov 1500
        Check $id ((Get-SkSeen $ov) -eq 0) 'the first snapshot says closing: no window of the panel is up (a closed overlay stays closed in the new shell)'
        $null = Send-LiveDrive $ov 'tray-left' -SettleMs 500
        $c = Get-SkCmd $ov
        Check $id ($c -match '(?m) show$' -and (Get-SkSeen $ov) -eq 0) 'while closing the tray icon only asks the host: show goes to overlay-cmd and the panel stays away until the host answers'
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 500
        Check $id ((Get-SkCmd $ov) -match '(?m) hotkey$') 'the hotkey too is passed to the host'
        $null = Send-LiveDrive $ov 'click fold' -SettleMs 500
        Check $id ((Get-SkSeen $ov) -eq 0 -and (Get-SkCmd $ov) -notmatch '(?m) (hide|collapse)$') 'nothing else takes the panel out of the closing state (a verb of the bar is dropped)'
        Write-LiveSnap $sb -Ui @{ closing = $false }
        $ok = Wait-SkFor $ov { (Get-SkSeen $ov) -ge 1 } 8000
        Check $id $ok 'the host starting it again (ui.closing false: cyberdeck inside the balloon''s 4 s, chatinstall) brings the panel up'
        $null = Stop-LiveOverlay $ov
        Hand $id 'the host''s half, by Tier 0 not by this file: close -> balloon "Closed until you next sign in", 4 s hold, host end, closedSignIn in overlay-state.json against the sign-in, lifted at every start (collect/src/host/close.rs and host/mod.rs tests; native/vectors/overlay-closed.json via collect/tests/closed.rs). chatuninstall then chatinstall and a new shell are PowerShell commands that need a real profile (tests/sections/overlay.ps1, lazy-shell.ps1). Real sign-out and sign-in is by hand' } }

# ---- the tray icon's tooltip and menu ---------------------------------

$sc['tray-menu.1'] = @{ What = 'S23.9: the tooltip is TIER0 (not asserted here), the menu items the tray no longer has and what stands in for each, the host reset sending the panel to its top right'; Run = {
        $id = 'tray-menu.1'
        # the tooltip text and its cap: only the Tier 0 vector reaches the tooltip builder, a read of the vector file here proved nothing of the code
        Write-Host "TIER0 $id : the tooltip words ('Mk.5: no chats open', every count, week holds, reloads) and the cut at 127 UTF-16 units with an ellipsis (the old 63 cut, with its 'resets 13:00' case, is now 127): native/vectors/overlay-clock.json through native/overlay/src/clock.rs''s tests; the exe makes no tray icon here, so no running overlay shows one"
        # the menu items the step names, Lock / Hide / Collapse / Refresh usage / Move to top right / Quit: the tray menu is no longer that list
        foreach ($old in 'Lock', 'Hide', 'Collapse', 'Refresh usage', 'Move to top right', 'Quit') {
            Hand $id "tray menu item '$old' is obsolete, the tray menu no longer has it (the panel's bar buttons, the tray icon click and the host's commands do these things; the tray menu is the skin and Character view's)"
        }
        # what stands in for them, driven: the tray click hides and shows, the bar's collapse folds, the host's reset goes to the top right
        $sb = New-LiveSandbox 'menu1'
        Write-SkMute $sb
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'tray idle' -Status idle))
        $ov = Start-SkOverlay $sb -Panel
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 300
        $null = Send-LiveDrive $ov 'tray-left' -SettleMs 700
        Check $id ([bool](Get-LiveUi $ov).drawn.hidden) 'stand-in (not a tray menu item): the tray icon click hides the panel'
        $null = Send-LiveDrive $ov 'tray-left' -SettleMs 700
        Check $id (-not (Get-LiveUi $ov).drawn.hidden) 'stand-in: the tray icon click again shows it'
        $null = Send-LiveDrive $ov 'click fold' -SettleMs 700
        Check $id ([bool](Get-LiveUi $ov).drawn.collapsed) 'stand-in (not a tray menu item): the bar fold button folds the panel'
        $null = Send-LiveDrive $ov 'click fold' -SettleMs 700
        Check $id (-not (Get-LiveUi $ov).drawn.collapsed) 'stand-in: the fold button again unfolds it'
        $spot0 = @((Get-LiveUi $ov).drawn.pos[0])
        $null = Send-LiveDrive $ov 'move -80 60' -SettleMs 700
        $away = @((Get-LiveUi $ov).drawn.pos[0])
        Check $id ($away[0] -ne $spot0[0] -or $away[1] -ne $spot0[1]) "stand-in: the panel moved from $($spot0 -join ',') to $($away -join ',')"
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'tray idle' -Status idle)) -Commands @(@{ id = 9401; at = (Get-SkNowMs); verb = 'reset' })
        $ok = Wait-SkFor $ov { $p = @((Get-LiveUi $ov).drawn.pos[0]); $p[0] -eq $spot0[0] -and $p[1] -eq $spot0[1] } 6000
        Check $id $ok "stand-in (not a tray menu item): the host reset puts the panel back at $($spot0 -join ',') (the place when nothing was dragged)"
        $null = Send-LiveDrive $ov 'click max' -SettleMs 500
        $opened = (Get-SkCmd $ov) -match '(?m) queue-show$'
        $null = Send-LiveDrive $ov 'click max' -SettleMs 500
        Check $id ($opened -and (Get-SkCmd $ov) -match '(?m) queue-hide$') 'stand-in (not a tray menu item): the bar''s queue button opens the queue and closes it: queue-show, then queue-hide to the host'
        $null = Stop-LiveOverlay $ov
        # the same menu in Character view: the skin verbs the tray shows now
        $ov = Start-SkOverlay $sb
        $null = Send-LiveDrive $ov 'right' -SettleMs 600
        $m = (Get-LiveUi $ov).drawn.menu
        Check $id ([bool]$m.open) 'stand-in: a right-click on the character opens its menu'
        $null = Send-LiveDrive $ov 'menu-close' -SettleMs 300
        $null = Stop-LiveOverlay $ov
        Hand $id 'the real tray icon (a click on it, its tooltip over it, its right-click menu in the real Explorer tray) and the icon art at 150 percent display scaling are by hand; the icon art itself is read in shard-icon.1; the tooltip text and cap are Tier 0 (overlay-clock.json via native/overlay/src/clock.rs''s tests)' } }

# ---- a pack as a .zip ------------------------------------------------

$sc['skin-pack-zip.1'] = @{ What = 'S23.20: the exe''s import, export and list on zips as Explorer, 7-Zip, Finder and a Korean-named folder make them, every refusal in its words and exit code, replace, export then import again, a running panel wearing the new pack; the extension''s own checks are TIER0'; Run = {
        $id = 'skin-pack-zip.1'
        $exe = Get-LiveOverlayExe -Exe $script:Exe
        $sb = New-LiveSandbox 'zip1'
        $src = Join-Path $sb.Root 'src'
        $zips = Join-Path $sb.Root 'zips'
        $out = Join-Path $sb.Root 'out'
        foreach ($d in $src, $zips, $out) { $null = New-Item -ItemType Directory -Force -Path $d }
        $moods = [ordered]@{ idle = @{ Fps = 1; Colors = @(, @(255, 0, 255)) } }
        $cli = { param([string[]]$a) Invoke-SkPackCli $exe $a }
        $mk = { param([string]$pid2, [string]$ver = '1.0.0') New-SkPack $sb $pid2 $moods -Version $ver -Dir (Join-Path $src $pid2) }
        $skins = Join-Path $sb.Data 'skins'

        # the zips the four makers make, each one imports as its own pack
        $ko = -join @([char]0xD55C, [char]0xAE00)
        $cases = @(
            @{ Id = 'zp-explorer'; Tag = 'Explorer (a folder in the .zip, backslashes in the names)'; Wrap = 'zp-explorer'; Sep = '\'; Extra = @() },
            @{ Id = 'zp-sevenzip'; Tag = '7-Zip (the files flat, no folder)'; Wrap = ''; Sep = '/'; Extra = @() },
            @{ Id = 'zp-finder'; Tag = 'Finder (__MACOSX and .DS_Store beside it)'; Wrap = 'zp-finder'; Sep = '/'; Extra = @('__MACOSX/zp-finder/._skin.json', 'zp-finder/.DS_Store') },
            @{ Id = 'zp-korean'; Tag = 'a Korean-named folder'; Wrap = "$ko-zp-korean"; Sep = '/'; Extra = @() })
        foreach ($c in $cases) {
            $dir = & $mk $c.Id
            $z = Join-Path $zips "$($c.Id).zip"
            New-SkZip -Zip $z -PackDir $dir -Wrap $c.Wrap -Sep $c.Sep -Extra $c.Extra
            $r = & $cli @('--skin-import', $sb.Data, $z)
            $j = $r.Json
            Check $id ($r.Exit -eq 0 -and $j.outcome -eq 'imported' -and $j.id -eq $c.Id -and $j.version -eq '1.0.0') "$($c.Tag): exit $($r.Exit), $($j.outcome) $($j.id) $($j.version)"
            Check $id ((Test-Path -LiteralPath (Join-Path $skins "$($c.Id)\skin.json")) -and (Test-Path -LiteralPath (Join-Path $skins "$($c.Id)\moods\idle.png"))) "$($c.Tag): skins\$($c.Id) holds skin.json and moods\idle.png"
            Check $id ($j.skippedCount -eq 0 -and $j.overlay -eq 'off') "$($c.Tag): nothing left out ($($j.skippedCount)), no overlay running ($($j.overlay))"
        }
        # a file a pack does not hold is left out and said
        $dir = & $mk 'zp-extra'
        $z = Join-Path $zips 'zp-extra.zip'
        New-SkZip -Zip $z -PackDir $dir -Wrap 'zp-extra' -Extra @('zp-extra/notes.txt', 'zp-extra/drafts/a.txt')
        $r = & $cli @('--skin-import', $sb.Data, $z)
        Check $id ($r.Exit -eq 0 -and $r.Json.skippedCount -eq 2 -and (Test-Path -LiteralPath (Join-Path $skins 'zp-extra\skin.json')) -and -not (Test-Path -LiteralPath (Join-Path $skins 'zp-extra\notes.txt'))) "two files a pack does not hold are left out and named (skippedCount $($r.Json.skippedCount): $(@($r.Json.skipped) -join ', '))"

        # the refusals, each with its words, exit 1
        $none = Join-Path $src 'nopack'
        $null = New-Item -ItemType Directory -Force -Path $none
        Write-SkText (Join-Path $none 'notes.txt') 'not a pack'
        New-SkZip -Zip (Join-Path $zips 'nopack.zip') -PackDir $none
        $twoDir = Join-Path $src 'two'
        $null = New-SkPack $sb 'zp-two-a' $moods -Dir (Join-Path $twoDir 'a')
        $null = New-SkPack $sb 'zp-two-b' $moods -Dir (Join-Path $twoDir 'b')
        New-SkZip -Zip (Join-Path $zips 'two.zip') -PackDir $twoDir
        $d64 = & $mk 'zp-d64'
        New-SkZip -Zip (Join-Path $zips 'd64.zip') -PackDir $d64 -Wrap 'zp-d64'
        Set-SkZipMethod9 (Join-Path $zips 'd64.zip')
        Write-SkText (Join-Path $zips 'junk.zip') 'this is not a zip file at all'
        $dd = New-SkPack $sb 'default' $moods -Dir (Join-Path $src 'defaultid')
        New-SkZip -Zip (Join-Path $zips 'defaultid.zip') -PackDir $dd -Wrap 'default'
        $refuse = @(
            @{ Zip = 'nopack.zip'; Like = 'No skin.json in this .zip*'; Tag = 'no skin.json' },
            @{ Zip = 'two.zip'; Like = 'This .zip holds more than one pack (*'; Tag = 'two packs in one .zip' },
            @{ Zip = 'd64.zip'; Like = '*Deflate64*'; Tag = 'Deflate64' },
            @{ Zip = 'junk.zip'; Like = 'This file is not a .zip, or it is damaged.'; Tag = 'not a .zip' },
            @{ Zip = 'defaultid.zip'; Like = '*built-in skin''s id*'; Tag = 'the built-in skin''s id' })
        foreach ($c in $refuse) {
            $r = & $cli @('--skin-import', $sb.Data, (Join-Path $zips $c.Zip))
            Check $id ($r.Exit -eq 1 -and $r.Json.outcome -eq 'refused' -and $r.Json.ok -eq $false -and ([string]$r.Json.error) -like $c.Like) "refused, $($c.Tag): exit $($r.Exit), '$($r.Json.error)'"
            Check $id ($r.Json.help -eq $true -and $r.Json.shown -eq $false) "refused, $($c.Tag): help offered (the format page), nothing shown by a box in a plain run (help $($r.Json.help), shown $($r.Json.shown))"
        }
        Check $id (-not (Test-Path -LiteralPath (Join-Path $skins 'zp-d64')) -and -not (Test-Path -LiteralPath (Join-Path $skins 'default')) -and @(Get-ChildItem -LiteralPath $skins -Force -Directory | Where-Object { $_.Name -like '.import-*' }).Count -eq 0) 'a refused import leaves no pack and no staging folder behind'

        # a pack there already: exit 3, and --replace keeps the old one in .replaced
        $z = Join-Path $zips 'zp-explorer.zip'
        $r = & $cli @('--skin-import', $sb.Data, $z)
        Check $id ($r.Exit -eq 3 -and $r.Json.outcome -eq 'exists' -and $r.Json.oldVersion -eq '1.0.0') "the same pack again: exit $($r.Exit) '$($r.Json.outcome)' (nothing replaced without --replace)"
        $r = & $cli @('--skin-import', $sb.Data, $z, '--replace')
        Check $id ($r.Exit -eq 0 -and ([string]$r.Json.replaced) -like '.replaced/zp-explorer-*' -and (Test-Path -LiteralPath (Join-Path $skins ([string]$r.Json.replaced)))) "with --replace: exit $($r.Exit), the old one kept in skins\$($r.Json.replaced)"

        # a working folder is never replaced
        $wk = New-SkPack $sb 'zp-work' $moods -Dir (Join-Path $skins 'zp-work')
        $null = New-Item -ItemType Directory -Force -Path (Join-Path $wk '.git')
        Write-SkText (Join-Path $wk '.git\config') 'x'
        Write-SkText (Join-Path $wk 'README.md') 'x'
        $wkSrc = & $mk 'zp-work' '2.0.0'
        New-SkZip -Zip (Join-Path $zips 'zp-work.zip') -PackDir $wkSrc -Wrap 'zp-work'
        $r = & $cli @('--skin-import', $sb.Data, (Join-Path $zips 'zp-work.zip'), '--replace')
        Check $id ($r.Exit -eq 1 -and ([string]$r.Json.error) -like '*author''s working folder*' -and (Test-Path -LiteralPath (Join-Path $wk '.git\config'))) "a folder with .git and README.md is never replaced, even with --replace: exit $($r.Exit), its files kept"

        # export: Default as a starter, a pack of the user's, and what is saved imports again
        $r = & $cli @('--skin-export', $sb.Data, 'default', (Join-Path $out 'my-pack.zip'))
        Check $id ($r.Exit -eq 0 -and $r.Json.outcome -eq 'exported' -and $r.Json.id -eq 'my-pack' -and $r.Json.starter -eq $true -and $r.Json.files -eq 22 -and (Test-Path -LiteralPath (Join-Path $out 'my-pack.zip'))) "Default exports as a new pack named after the file: exit $($r.Exit), id $($r.Json.id), starter $($r.Json.starter), $($r.Json.files) files"
        $r = & $cli @('--skin-import', $sb.Data, (Join-Path $out 'my-pack.zip'))
        Check $id ($r.Exit -eq 0 -and $r.Json.id -eq 'my-pack' -and $r.Json.version -eq '0.1.0') "that starter imports as a pack of its own: exit $($r.Exit), $($r.Json.id) $($r.Json.version)"
        $r = & $cli @('--skin-export', $sb.Data, 'zp-explorer', (Join-Path $out 'zp-explorer-1.0.0.zip'))
        Check $id ($r.Exit -eq 0 -and $r.Json.starter -eq $false -and $r.Json.id -eq 'zp-explorer') "a pack of the user's exports as itself: exit $($r.Exit), starter $($r.Json.starter)"
        $data2 = Join-Path $sb.Root 'data2'
        $null = New-Item -ItemType Directory -Force -Path $data2
        $r = & $cli @('--skin-import', $data2, (Join-Path $out 'zp-explorer-1.0.0.zip'))
        Check $id ($r.Exit -eq 0 -and $r.Json.id -eq 'zp-explorer' -and (Test-Path -LiteralPath (Join-Path $data2 'skins\zp-explorer\moods\idle.png'))) "that export imports into another data folder: exit $($r.Exit), $($r.Json.id)"
        # export onto a .zip another program holds open: refused in words, not a crash
        $held = Join-Path $out 'held.zip'
        Write-SkText $held 'held'
        $fs = [IO.File]::Open($held, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
        try { $r = & $cli @('--skin-export', $sb.Data, 'zp-explorer', $held) } finally { $fs.Dispose() }
        Check $id ($r.Exit -eq 1 -and $r.Json.outcome -eq 'refused' -and ([string]$r.Json.error) -like 'Could not write*') "a .zip held open by another program: exit $($r.Exit), '$($r.Json.error)'"
        $r = & $cli @('--skin-export', $sb.Data, 'nobody', (Join-Path $out 'nobody.zip'))
        Check $id ($r.Exit -eq 1 -and $r.Json.outcome -eq 'refused' -and -not (Test-Path -LiteralPath (Join-Path $out 'nobody.zip'))) "a pack that is not there: exit $($r.Exit), no file written ('$($r.Json.error)')"
        $r = & $cli @('--skin-export', $sb.Data, 'zp-explorer', (Join-Path $out 'wrong.txt'))
        Check $id ($r.Exit -eq 1 -and $r.Json.error -eq 'The file name must end in .zip.') "a name that does not end in .zip: exit $($r.Exit), '$($r.Json.error)'"

        # the list, and the usage line
        $r = & $cli @('--skin-list', $sb.Data)
        $ids = @($r.Json.packs | ForEach-Object { $_.id })
        $def = @($r.Json.packs)[0]
        Check $id ($r.Exit -eq 0 -and $ids[0] -eq 'default' -and $def.starter -eq $true -and $def.file -eq 'my-pack.zip' -and $ids -contains 'zp-korean' -and $ids -contains 'my-pack') "--skin-list: Default first as a starter (file $($def.file)), then the imported packs ($($ids -join ','))"
        $broken = @($r.Json.packs | Where-Object { $_.broken })
        Check $id ($broken.Count -eq 0) "none of the packs imported here is broken ($($broken.Count))"
        $r = & $cli @('--skin-import', $sb.Data)
        Check $id ($r.Exit -eq 2 -and $r.Json.outcome -eq 'usage' -and ([string]$r.Json.error) -like 'usage: chatq-overlay --skin-import*') "a call with too few words: exit $($r.Exit), the usage line"
        $r = & $cli @('--skin-import', $sb.Data, (Join-Path $zips 'no-such.zip'))
        Check $id ($r.Exit -eq 1 -and $r.Json.outcome -eq 'refused') "a .zip that is not there: exit $($r.Exit) ('$($r.Json.error)')"

        # a running overlay is told of the new pack and wears it. The CLI tells it through the host's lock
        # (overlay.lock is the Rust host's, none runs here: 'off', and 'told' is packcli's own Tier 0 test);
        # what the host then does with that line is a skin verb in the snapshot's commands[], sent here by hand
        $sb2 = New-LiveSandbox 'zip2'
        Write-SkMute $sb2
        $live = New-SkPack $sb2 'zp-live' ([ordered]@{ idle = @{ Fps = 1; Colors = @(, @(255, 0, 255)) } }) -Dir (Join-Path $sb2.Root 'src-live')
        New-SkZip -Zip (Join-Path $sb2.Root 'zp-live.zip') -PackDir $live -Wrap 'zp-live'
        $ov = Start-SkOverlay $sb2
        $r = Invoke-SkPackCli $exe @('--skin-import', $sb2.Data, (Join-Path $sb2.Root 'zp-live.zip'))
        Check $id ($r.Exit -eq 0 -and $r.Json.overlay -eq 'off' -and (Get-LiveUi $ov).drawn.skin -eq 'default') "an import with no host running says the overlay was not told (exit $($r.Exit), overlay '$($r.Json.overlay)'), and the panel still wears $((Get-LiveUi $ov).drawn.skin)"
        Write-LiveSnap $sb2 -Commands @(@{ id = 9801; at = (Get-SkNowMs); verb = 'skin zp-live' })
        $ok = Wait-SkFor $ov { (Get-LiveUi $ov).drawn.skin -eq 'zp-live' } 8000
        Check $id $ok "the host's skin verb for the new pack and the running overlay wears it (drawn.skin $((Get-LiveUi $ov).drawn.skin))"
        $null = Stop-LiveOverlay $ov

        # the extension's own side: tests/extension-check.js writes under tests/.sandbox (outside data/live) and ran EBUSY beside other processes, so it is not run from here
        Write-Host "TIER0 $id : the extension's skin pack commands: node tests/extension-check.js (run it alone; it keeps its files in tests/.sandbox, outside data/live)"
        Hand $id 'by hand: the real Open and Save windows and the replace box (the --pick runs: picker.rs, and the "ui: pack <op> exit <code>" log line of the panel with them); zips made by the real Explorer, Finder and 7-Zip (this file builds their entry names, the programs themselves are not run); how the balloon reads after an import; the CLI telling a running Rust host ("overlay": "told", the host relaying the skin line from overlay-cmd) needs the real host, which is not run here. Tier 0: packzip.rs and packcli.rs tests in the overlay crate' } }

# ---- the tray icon of a private pack, the shard, the balloon seam ----

$sc['tray-icon-private-pack.1'] = @{ What = 'S23.21: a pack with its own stills/tray.png (the shipped icon of a private pack) starts quietly as the state skin, and gone from disk it falls back to the default in one log line; the tray''s own still is Tier 0 (the exe makes no tray icon here)'; Run = {
        $id = 'tray-icon-private-pack.1'
        $sb = New-LiveSandbox 'trayicon1'
        Write-SkMute $sb
        $moods = [ordered]@{ idle = @{ Fps = 1; Colors = @(, @(255, 0, 255)) } }
        $dir = New-SkPack $sb 'sk-private' $moods -Still
        $png = Join-Path $dir 'stills\tray.png'
        $bm = [System.Drawing.Bitmap]::FromFile($png)
        $shape = "$($bm.Width)x$($bm.Height)"
        $mid = $bm.GetPixel(64, 64); $corner = $bm.GetPixel(2, 2)
        $bm.Dispose()
        Check $id ($shape -eq '128x128' -and $mid.A -eq 255 -and $corner.A -eq 0) "the pack's own still is a 128 square, a block on clear ($shape, middle alpha $($mid.A), corner alpha $($corner.A))"
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'private idle' -Status idle))
        $ov = Start-SkOverlay $sb -Skin 'sk-private'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 1200
        Check $id ((Get-LiveUi $ov).drawn.skin -eq 'sk-private') "the state's skin starts worn (drawn.skin $((Get-LiveUi $ov).drawn.skin))"
        Check $id (@(Get-SkLogLines $ov '^skin sk-private').Count -eq 0) 'a pack with a good still logs nothing of its own (no "skin sk-private:" line at start)'
        $null = Stop-LiveOverlay $ov
        # the folder gone while the state still names it: the default, once, the pick kept for when it comes back
        Rename-Item -LiteralPath $dir -NewName 'sk-private-away'
        $ov = Start-SkOverlay $sb -Skin 'sk-private'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 1200
        $gone = @(Get-SkLogLines $ov '^skin sk-private: .*not found; using default$')
        Check $id ($gone.Count -eq 1 -and (Get-LiveUi $ov).drawn.skin -eq 'default') "the pack's folder away: one 'not found; using default' line ($($gone.Count)), the panel wears $((Get-LiveUi $ov).drawn.skin)"
        $null = Stop-LiveOverlay $ov
        Rename-Item -LiteralPath (Join-Path $sb.Data 'skins\sk-private-away') -NewName 'sk-private'
        $ov = Start-SkOverlay $sb -Skin 'sk-private'
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 1200
        Check $id ((Get-LiveUi $ov).drawn.skin -eq 'sk-private') 'the folder back, the pack is worn again'
        $null = Stop-LiveOverlay $ov
        # the extension's Marketplace icon is the shard, whatever pack is worn
        $ic = [System.Drawing.Bitmap]::FromFile((Join-Path $script:Repo 'extension\icon.png'))
        $sz = "$($ic.Width)x$($ic.Height)"
        $ic.Dispose()
        Check $id ($sz -eq '256x256') "extension/icon.png, the Join alerts' icon, is the repo's file ($sz), no pack touches it"
        Hand $id 'not run here: the tray icon itself. The exe makes none under the harness (CHATQ_NOTRAY), so trayicon::still_of and its "skin <id>: stills/tray.png: <rule>; the tray''s still is its crop" line cannot be seen live. Tier 0 covers it: trayicon.rs tests a_packs_tray_png_wins_over_its_crop and a_bad_tray_png_gives_the_crop_in_one_note (square, 1024 a side, not a PNG, cut short). By hand: the pack''s still in the real taskbar tray and in Alt+Tab, and VS Code''s Marketplace listing keeping the shard' } }

$sc['shard-icon.1'] = @{ What = 'S23.19: the shard icon - skins/default/stills/tray.png and extension/icon.png are the cyan shard with a yellow plate on clear, square, and keep both colours and the clear corners when shrunk to 48, 32 and 16 px'; Run = {
        $id = 'shard-icon.1'
        $classify = {
            param([System.Drawing.Bitmap]$b)
            $cy = 0; $yel = 0; $clear = 0; $other = 0
            for ($y = 0; $y -lt $b.Height; $y++) { for ($x = 0; $x -lt $b.Width; $x++) {
                    $c = $b.GetPixel($x, $y)
                    if ($c.A -lt 40) { $clear++ }
                    elseif ($c.B -gt 180 -and $c.G -gt 180 -and $c.R -lt 120) { $cy++ }
                    elseif ($c.R -gt 180 -and $c.G -gt 170 -and $c.B -lt 110) { $yel++ }
                    else { $other++ }
                } }
            [pscustomobject]@{ Clear = $clear; Cyan = $cy; Yellow = $yel; Other = $other }
        }
        $files = @(
            @{ Rel = 'skins\default\stills\tray.png'; Side = 128; Sizes = @(48, 32, 16); Tag = 'the built-in tray still' },
            @{ Rel = 'extension\icon.png'; Side = 256; Sizes = @(128, 48, 32); Tag = 'the extension icon' })
        foreach ($f in $files) {
            $b = [System.Drawing.Bitmap]::FromFile((Join-Path $script:Repo $f.Rel))
            $k = & $classify $b
            $corners = @($b.GetPixel(0, 0), $b.GetPixel($b.Width - 1, 0), $b.GetPixel(0, $b.Height - 1), $b.GetPixel($b.Width - 1, $b.Height - 1))
            Check $id ($b.Width -eq $f.Side -and $b.Height -eq $f.Side) "$($f.Tag) ($($f.Rel)) is $($b.Width)x$($b.Height), a square of $($f.Side)"
            Check $id (@($corners | Where-Object { $_.A -ne 0 }).Count -eq 0) "$($f.Tag): all four corners are clear"
            Check $id ($k.Cyan -gt 0 -and $k.Yellow -gt 0 -and $k.Cyan -gt $k.Yellow) "$($f.Tag): the cyan shard ($($k.Cyan) px) with a yellow plate ($($k.Yellow) px), clear around ($($k.Clear) px)"
            # shrunk as the shell does: both colours stay and the corners stay clear
            foreach ($n in $f.Sizes) {
                $s = New-Object System.Drawing.Bitmap $n, $n
                $g = [System.Drawing.Graphics]::FromImage($s)
                $g.Clear([System.Drawing.Color]::Transparent)
                $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $g.DrawImage($b, 0, 0, $n, $n)
                $g.Dispose()
                $ks = & $classify $s
                $sc4 = @($s.GetPixel(0, 0), $s.GetPixel($n - 1, 0), $s.GetPixel(0, $n - 1), $s.GetPixel($n - 1, $n - 1))
                $s.Dispose()
                Check $id ($ks.Cyan -ge 1 -and $ks.Yellow -ge 1 -and @($sc4 | Where-Object { $_.A -gt 40 }).Count -eq 0) "$($f.Tag) at $n px: cyan $($ks.Cyan) px, yellow $($ks.Yellow) px, corners clear"
            }
            $b.Dispose()
        }
        Hand $id 'the extension icon is the Marketplace and sidebar icon, never shown at 16 px: shrunk that far its cyan core blends away (0 pure cyan px), so only the tray still is held to 16 px above'
        Hand $id 'how the shard reads at 16 px in the real tray, on a light and a dark taskbar, and at 150 percent scaling, is a look; the pixel counts above only prove the cyan core and the clear corners survive the shrink' } }

$sc['tray-balloon-seam.1'] = @{ What = 'S28: the tray and balloon seams without the real tray - a tray-left click, a balloon click and a menu open each reach the panel by the drive, and none of them takes the foreground'; Run = {
        $id = 'tray-balloon-seam.1'
        $sb = New-LiveSandbox 'seam1'
        Write-SkMute $sb
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'seam ask' -Status needs-input))
        $ov = Start-SkOverlay $sb -Panel
        $null = Send-LiveDrive $ov 'hover -' -SettleMs 600
        $fg0 = Get-LiveForeground
        $null = Send-LiveDrive $ov 'tray-left' -SettleMs 700
        $h1 = [bool](Get-LiveUi $ov).drawn.hidden
        $null = Send-LiveDrive $ov 'tray-left' -SettleMs 700
        $h2 = [bool](Get-LiveUi $ov).drawn.hidden
        Check $id ($h1 -and -not $h2) "tray-left through the drive seam hides then shows (hidden $h1 then $h2)"
        # a balloon with a click: the balloon-click seam does what a click on it does
        $ev = [ordered]@{ id = 'seam-1'; at = (Get-SkNowMs); kind = 'balloon'; title = 'Mk.5'; text = 'A chat asks you.'; ms = 3000; icon = 'Info'; click = 'ask' }
        Write-LiveSnap $sb -Events @($ev) -Rows @((New-LiveRow -Title 'seam ask' -Status needs-input))
        $ok = Wait-SkFor $ov { @(Get-SkLogLines $ov '^ui: balloon').Count -ge 1 } 6000
        Check $id $ok 'the snapshot event reaches the panel as a balloon (ui: balloon in the log)'
        $null = Send-LiveDrive $ov 'balloon-click' -SettleMs 700
        $cmd = Get-SkCmd $ov
        Check $id ($cmd -match '(?m) queue-show$') "balloon-click on an ask balloon opens the queue (overlay-cmd: $((($cmd -split "`n") | Where-Object { $_ } | Select-Object -Last 1)))"
        # the menu opens by the seam, and closes
        $null = Send-LiveDrive $ov 'click gear' -SettleMs 500
        Check $id ([bool](Get-LiveUi $ov).drawn.menu.open) 'the gear opens the menu through the seam'
        $null = Send-LiveDrive $ov 'menu-close' -SettleMs 300
        # none of it took the foreground (the overlay runs cloaked and never raises itself)
        $fg1 = Get-LiveForeground
        $pidNow = Get-LiveWindowPid $fg1
        $mine = @(Get-LiveWindows $ov | ForEach-Object { $_.Hwnd }) -contains $fg1
        Check $id (-not $mine -and $pidNow -ne $ov.Pid) "the foreground window is not one of the overlay's after the seams (pid $pidNow, the overlay's $($ov.Pid); before: $(Get-LiveWindowPid $fg0))"
        $null = Stop-LiveOverlay $ov
        # Character view drops a balloon: nothing opens for it
        $sb2 = New-LiveSandbox 'seam2'
        Write-SkMute $sb2
        Write-LiveSnap $sb2 -Rows @((New-LiveRow -Title 'seam char' -Status idle))
        $ov = Start-SkOverlay $sb2
        $ev2 = [ordered]@{ id = 'seam-2'; at = (Get-SkNowMs); kind = 'balloon'; title = 'Mk.5'; text = 'A chat asks you.'; ms = 3000; icon = 'Info'; click = 'ask' }
        Write-LiveSnap $sb2 -Events @($ev2) -Rows @((New-LiveRow -Title 'seam char' -Status idle))
        Wait-LiveMs $ov 2000
        $null = Send-LiveDrive $ov 'balloon-click' -SettleMs 600
        Check $id ((Get-SkCmd $ov) -notmatch '(?m) queue-(show|quiet)$') 'in Character view the balloon is dropped and a balloon-click opens nothing'
        $null = Stop-LiveOverlay $ov
        Hand $id 'not run: the spike stand-in (the tray module''s standin, a real tray icon with a real balloon) - it puts an icon in the user''s real Explorer tray, so it is by hand only. Also by hand: a real balloon arriving and its click, the icon staying (no ghost icon) after the exe is ended, and the icon coming back after Explorer restarts' } }

#END-OF-SCENARIOS
exit (Invoke-LiveScenarios -Script 'overlay-skins' -Scenarios $sc -Only $Only -List:$List)
