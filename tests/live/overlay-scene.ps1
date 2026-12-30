<#
Headless stand-ins for the by-hand overlay steps about the scene
(docs/testing-by-hand.md, "Character view and skins" and "Overlay panel"): the
speech box, the dark look and its goldens, the scene director and Demo mode,
and the quest banners. Each scenario runs a real chatq-overlay (cloaked, on a
sandbox data folder, tests/live/overlay-kit.ps1) and reads what it says
([App.drawn](native/overlay/src/app.rs): overlay-ui.json), its log, its
windows and PrintWindow captures. Nothing here drives the real mouse,
keyboard or foreground: the panel is moved by CHATQ_PANEL_DRIVE
([App.drive_line](native/overlay/src/app/pointer.rs)) and the scene seam
([App.cue_line](native/overlay/src/app/cue.rs)); the scene director is the
real tools/overlay_scene.py, its CLI used as a person would.

Run:   powershell -NoProfile -ExecutionPolicy Bypass -File tests/live/overlay-scene.ps1 [-Only speech-box.1] [-List] [-Exe <chatq-overlay.exe>] [-Cargo]
       pwsh -NoProfile -File tests/live/overlay-scene.ps1
The exe is the live target dir's (built first when older than the sources);
-Exe names another. -Cargo adds goldens.3, the whole overlay crate's
`cargo test` (every golden compared pixel for pixel) built in
native/overlay/target/live-scene-test; without it goldens.3 prints HAND.

Scenarios:
  speech-box.1        a skin line on the live panel, its turns, a click on the
                      character, a drag, idle CPU and bytes
  speech-box.2        the speech box as a game's dialogue: a pack line then a
                      cut-off ask, its replies, a pick that cuts the box
  goldens.1           the side card's lines and warn edge, the panel lines setting
  goldens.2           text layout parity with the retired WPF panel (obsolete)
  goldens.3           cargo test goldens (-Cargo)
  dark-look-goldens.1 dark and light on a live panel, red and green, Bahnschrift
  dark-look-goldens.2 Character view with a pack and with the built-in skin
  scene-director.1    overlay_scene.py --live then --status/--pause/--resume/--pick/--stop
  scene-director.2    the director's console-close handler ends the scene in 5 s
  scene-director.3    tools/scenes/example.json played, a reply picked, ended
  scene-director.4    --say/--mood/--end one-shots on a live overlay
  scene-director.5    Demo mode: promo chats and gauges, --lines/--usage/--chat/
                      --limit/--fire/--end and the restore
  quest-banners.1     a finishing chat's done blink (animations on, off)
  quest-banners.2     a second quest's banner replaces the first; a fold ends it
  quest-banners.3     the banner window is click-through
  quest-banners.4     NEW QUEST on a chat new to the list
  quest-banners.5     QUEST COMPLETE on a quest deleted from its card
  quest-banners.6     QUEST FAILED on a quest archived from its card

Stays by hand: how any of it looks (art, fonts, colours at 150% scaling, over a
white window); a person's real pointer (a click on the speech box, a rest on the
character 1.5 s, a drag with SetCapture, a click through the banner); the
tray's Demo mode and Record mode items and the console they open; Ctrl+C. The
drive says none of the user's or the clock's lines (App.user_line), so the
poke and drag lines come only by the scene seam's `fire`. Only the overlays and
python processes this script starts are stopped. Exit code = the number of FAIL
lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe, [switch]$Cargo)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')
$script:Exe = $Exe
$script:Root = Get-LiveRoot
$script:Procs = New-Object System.Collections.ArrayList

# ---- a few Win32 reads the kit lacks (no input is sent) --------------------------
if (-not ('SceneLive' -as [type])) {
    $refs = @('System.Drawing')
    if ($PSVersionTable.PSVersion.Major -ge 6) {
        $null = [Drawing.Bitmap]
        $dir = Split-Path ([Drawing.Bitmap].Assembly.Location)
        $refs = @('System.Runtime', 'System.Collections', 'System.Runtime.InteropServices', 'System.Drawing.Common', 'System.Drawing.Primitives', 'System.Text.Encoding.Extensions') +
            @(Get-ChildItem -LiteralPath $dir -Filter 'System.Private.Windows.*.dll' | ForEach-Object { $_.FullName })
    }
    Add-Type -ReferencedAssemblies $refs -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class SceneLive {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
    [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] static extern bool SpiRect(uint a, uint b, out RECT r, uint f);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(PT p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);

    // the primary work area, x y w h in physical pixels
    public static int[] WorkArea() {
        IntPtr was = IntPtr.Zero;
        try { was = SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) { }
        try {
            RECT r; SpiRect(0x30, 0, out r, 0);
            return new[] { r.L, r.T, r.R - r.L, r.B - r.T };
        } finally { if (was != IntPtr.Zero) SetThreadDpiAwarenessContext(was); }
    }

    // the top-level window under a screen point (a read; click-through windows are passed over)
    public static long TopAt(int x, int y) {
        IntPtr was = IntPtr.Zero;
        try { was = SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) { }
        try {
            PT p; p.X = x; p.Y = y;
            IntPtr h = WindowFromPoint(p);
            if (h == IntPtr.Zero) return 0;
            return GetAncestor(h, 2).ToInt64();
        } finally { if (was != IntPtr.Zero) SetThreadDpiAwarenessContext(was); }
    }

    static byte[] Bits(Bitmap b, out int stride) {
        BitmapData d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        try {
            stride = Math.Abs(d.Stride);
            byte[] bytes = new byte[stride * b.Height];
            Marshal.Copy(d.Scan0, bytes, 0, bytes.Length);
            return bytes;
        } finally { b.UnlockBits(d); }
    }

    // mean brightness (r+g+b over 3) of the bitmap, x1000
    public static long Lum(Bitmap b) {
        int stride; byte[] p = Bits(b, out stride);
        long sum = 0;
        for (int y = 0; y < b.Height; y++) for (int x = 0; x < b.Width; x++) {
            int i = y * stride + x * 4; sum += p[i] + p[i + 1] + p[i + 2];
        }
        return sum * 1000 / (3L * b.Width * b.Height);
    }

    // pixels by hue class: green, coral, gold, white, cyan, lit (any colour above black), amber
    public static int[] Hues(Bitmap b) {
        int stride; byte[] p = Bits(b, out stride);
        int g = 0, c = 0, go = 0, wh = 0, cy = 0, lit = 0;
        for (int y = 0; y < b.Height; y++) for (int x = 0; x < b.Width; x++) {
            int i = y * stride + x * 4; int bb = p[i], gg = p[i + 1], r = p[i + 2];
            if (r + gg + bb > 120) lit++;
            if (gg > 150 && gg > r + 50 && gg > bb + 20) g++;
            else if (r > 190 && gg < 130 && bb < 150 && r - gg > 90) c++;
            else if (r > 180 && gg > 130 && bb < 110 && r - bb > 100) go++;
            else if (r > 215 && gg > 215 && bb > 215) wh++;
            else if (bb > 170 && gg > 170 && r < 140) cy++;
        }
        return new[] { g, c, go, wh, cy, lit };
    }
}
'@
}

# ---- helpers ---------------------------------------------------------------------

# a step an existing Tier 0 test already proves: printed, counted with HAND (not a failure, not a PASS)
function Tier0 {
    param([Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$Text)
    $script:LiveHand++
    Write-Host "TIER0 $Id : $Text"
}

function Get-SceneHues {
    param($Bitmap)
    $h = [SceneLive]::Hues($Bitmap)
    [pscustomobject]@{ Green = $h[0]; Coral = $h[1]; Gold = $h[2]; White = $h[3]; Cyan = $h[4]; Lit = $h[5] }
}

function Format-SceneHues {
    param($H)
    "green $($H.Green) coral $($H.Coral) gold $($H.Gold) white $($H.White) cyan $($H.Cyan) lit $($H.Lit)"
}

# the window of drawn.pos[i] (0 panel, 5 say, 6 gauge, 7 quests, 8 done, 9 flat, 11 aside): hidden ones too unless -Visible
function Get-SceneWin {
    param($Ov, [int]$Index, [switch]$Visible)
    $u = Get-LiveUi $Ov
    if (-not $u) { return $null }
    $at = @($u.drawn.pos[$Index])
    $w = @(Get-LiveWindows $Ov -Visible:$Visible | Where-Object { $_.X -eq $at[0] -and $_.Y -eq $at[1] } | Sort-Object { $_.W * $_.H } -Descending)
    if ($w.Count) { $w[0] } else { $null }
}

# a capture of window i as a Bitmap (the caller disposes), saved to shots\<name>.png; $null when no such window
function Save-SceneShot {
    param($Ov, [int]$Index, [string]$Name, [switch]$Visible)
    $w = Get-SceneWin $Ov $Index -Visible:$Visible
    if (-not $w) { return $null }
    Save-LiveCapture $w.Hwnd (Join-Path $Ov.Sandbox.Shots "$Name.png")
}

# polls until the banner window (drawn.pos[8]) is shown or gone; true when it got there
function Wait-SceneDone {
    param($Ov, [bool]$Shown, [int]$Timeout = 4000)
    $t = [Diagnostics.Stopwatch]::StartNew()
    $next = 0
    do {
        $w = Get-SceneWin $Ov 8 -Visible
        if ([bool]$w -eq $Shown) { return $true }
        if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $Ov.Sandbox; $next += 1000 }
        Start-Sleep -Milliseconds 50
    } while ($t.ElapsedMilliseconds -lt $Timeout)
    $false
}

# Character view up: the kit starts in Panel view
function Enter-SceneCharacter {
    param($Ov, [string]$Id)
    $null = Send-LiveDrive $Ov 'menu character-view' -SettleMs 3500
    $u = Wait-LiveUi $Ov { param($u) $u.drawn.hud } -Timeout 5000
    Check $Id ([bool]$u) 'Character view up (drawn.hud)'
}

# a row dropped into the snapshot the way the host would have it after a delete or an archive
function Set-SceneRows {
    param($Ov, $Rows)
    Write-LiveSnap $Ov.Sandbox -Rows @($Rows)
}

function Read-SceneLog {
    param($Ov)
    Read-LiveFile $Ov.LogFile
}

function Read-SceneCmd {
    param($Ov)
    Read-LiveFile (Join-Path $Ov.Data 'overlay-cmd')
}

# a skin pack of our own (the built-in default's, its poke line made two turns, its id twoturn) in the sandbox
function New-ScenePack {
    param($Sandbox)
    $dst = Join-Path $Sandbox.Data 'skins\twoturn'
    New-Item -ItemType Directory -Force $dst | Out-Null
    Copy-Item -Recurse -Force -Path (Join-Path $script:Root 'skins\default\*') -Destination $dst
    $enc = New-Object System.Text.UTF8Encoding($false)
    $lines = Join-Path $dst 'lines.json'
    $t = [IO.File]::ReadAllText($lines, $enc)
    $want = '{waiting} chats are waiting.'
    if ($t.IndexOf($want) -lt 0) { throw 'the default skin no longer has its poke line' }
    # the pool's other lines go: which one is drawn is chance
    $t = [regex]::Replace($t, '"' + [regex]::Escape($want) + '"[^\]]*', '"Alpha part one.\nBeta part two."')
    [IO.File]::WriteAllText($lines, $t, $enc)
    $skin = Join-Path $dst 'skin.json'
    $s = [IO.File]::ReadAllText($skin, $enc)
    $s = $s.Replace('"id": "default"', '"id": "twoturn"').Replace('"name": "Sparky"', '"name": "Two turns"')
    [IO.File]::WriteAllText($skin, $s, $enc)
}

function Get-ScenePython {
    $c = @(Get-Command python -All -ErrorAction SilentlyContinue | Where-Object { $_.Source -and $_.Source -notmatch 'WindowsApps' })
    if ($c.Count) { return $c[0].Source }
    $c = @(Get-Command python -ErrorAction SilentlyContinue)
    if ($c.Count) { return $c[0].Source }
    $null
}

# tools/overlay_scene.py's CLI, run as a person would: returns Code and Out
function Invoke-SceneCli {
    param([string[]]$CliArgs)
    $was = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $out = & $script:Py -I -X utf8 (Join-Path $script:Root 'tools\overlay_scene.py') @CliArgs 2>&1 | Out-String
        $code = $LASTEXITCODE
    } finally { $ErrorActionPreference = $was }
    [pscustomobject]@{ Code = $code; Out = $out.Trim() }
}

# a background python (the director, or a harness of ours) with its output in files under the sandbox; killed by Stop-SceneProcs
function Start-ScenePython {
    param($Ov, [string]$Tag, [string[]]$PyArgs)
    $log = Join-Path $Ov.Sandbox.Root "$Tag.log"
    $argv = @('-I', '-X', 'utf8') + @($PyArgs | ForEach-Object { '"' + $_ + '"' })
    $p = Start-Process -FilePath $script:Py -ArgumentList $argv -RedirectStandardOutput $log -RedirectStandardError "$log.err" -WindowStyle Hidden -PassThru
    $null = $p.Handle
    $null = $script:Procs.Add($p)
    [pscustomobject]@{ Process = $p; Log = $log }
}

function Stop-SceneProcs {
    foreach ($p in @($script:Procs)) { try { if (-not $p.HasExited) { $p.Kill() } } catch { } }
    $script:Procs.Clear()
}

# the director's own words (stdout and stderr), for a failure's detail
function Read-ScenePyLog {
    param($Run)
    $t = ''
    foreach ($f in $Run.Log, "$($Run.Log).err") { if (Test-Path -LiteralPath $f) { $t += (Read-LiveFile $f) } }
    ($t -replace '\s+', ' ').Trim()
}

# a scene file of ours, written under the sandbox
function Write-SceneFile {
    param($Ov, [string]$Name, $Scene)
    $p = Join-Path $Ov.Sandbox.Root $Name
    [IO.File]::WriteAllText($p, (ConvertTo-Json $Scene -Depth 12), (New-Object System.Text.UTF8Encoding($false)))
    $p
}

# the data folder's one-line scene status as the CLI prints it
function Get-SceneStatus {
    param($Ov)
    (Invoke-SceneCli @('--live', $Ov.Data, '--status')).Out
}

# polls overlay-ui.json (drawn) until the predicate holds; the ui or $null
function Wait-SceneDrawn {
    param($Ov, [scriptblock]$Predicate, [int]$Timeout = 6000)
    Wait-LiveUi $Ov $Predicate -Timeout $Timeout
}

# the skin speaks again: a chat at work in the snapshot goes idle, and the line's words reach drawn.said
function Test-SceneSkinSpeaks {
    param($Ov, $Rows, [string]$Id, [int]$Timeout = 25000)
    # after the scene ended the skin speaks on its own (a line in the log that is no scene's)
    $n = Wait-LiveLog $Ov.LogFile 'ui scene: end[\s\S]*?ui: line \w+ P\d' -Timeout 12000 -Overlay $Ov
    if ($n) { Check $Id $true "the skin speaks again on its own after the end: $($n.Value -replace '\s+', ' ' -replace '^.*(ui: line)', '$1')"; return }
    # else a chat at work finishes, and its done line is said
    $busy = $Rows | Select-Object -First 1
    $work = [ordered]@{}
    foreach ($k in $busy.Keys) { $work[$k] = $busy[$k] }
    $work.status = 'busy'
    $work.since = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    Set-SceneRows $Ov (@($work) + @($Rows | Select-Object -Skip 1))
    Wait-LiveMs $Ov 2500
    $done = [ordered]@{}
    foreach ($k in $busy.Keys) { $done[$k] = $busy[$k] }
    $done.status = 'idle'
    $done.since = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    Set-SceneRows $Ov (@($done) + @($Rows | Select-Object -Skip 1))
    $u = Wait-SceneDrawn $Ov { param($u) $u.drawn.said -match 'finished' } -Timeout $Timeout
    $said = if ($u) { $u.drawn.said } else { '' }
    Check $Id ([bool]$u) "the skin speaks again: drawn.said '$said'"
}

# ---- the scenarios ----------------------------------------------------------------
$sc = [ordered]@{}

# --- speech-box ---------------------------------------------------------------------

$sc['speech-box.1'] = @{ What = 'as the product now behaves: a seam-fired skin line shown in whole turns at once (no typing), the character click opens the hub, the panel move is kept, idle CPU and bytes'; Run = {
        $id = 'speech-box.1'
        $sb = New-LiveSandbox 'lines'
        New-ScenePack $sb
        $rows = @((New-LiveRow -Title 'speech one' -Status idle -Project 'p1'), (New-LiveRow -Title 'speech two' -Status idle -Project 'p2'))
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ skin = 'twoturn' } -SceneSeam
        Enter-SceneCharacter $ov $id
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.skin -eq 'twoturn') "the synthetic two-turn pack is worn: skin $($u.drawn.skin)"
        # a line comes: the scene seam's fire poke says the pack's poke line (a rest on the mascot cannot run under the drive)
        $null = Send-LiveScene $ov 'fire poke' -SettleMs 100
        $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.key -like 'line:*' } -Timeout 4000
        if (-not $u) { $u = Get-LiveUi $ov }
        $first = [string]$u.drawn.say.text
        Check $id ($u.drawn.say.key -like 'line:*' -and $first -ceq 'Alpha part one.') "the box is up with the line's first turn, whole at once: key '$($u.drawn.say.key)' text '$first'"
        Check $id (([string]$u.drawn.said) -match 'Alpha part one\.\s+Beta part two\.') "the said slot holds both turns: '$($u.drawn.said -replace '\s+', ' ')'"
        Start-Sleep -Milliseconds 200
        $again = [string](Get-LiveUi $ov).drawn.say.text
        Check $id ($again -ceq $first) "no typing: 300 ms later the turn is the same whole text '$again'"
        $log = Read-SceneLog $ov
        Check $id ($log -match 'ui scene: fire poke' -and $log -match 'ui: line poke P4') 'the log says the fired poke and its line (ui: line poke P4)'
        $u2 = Wait-SceneDrawn $ov { param($u) $u.drawn.say.text -ceq 'Beta part two.' } -Timeout 6000
        Check $id ([bool]$u2) "the second turn follows on its own, never a mix of the two: '$($u2.drawn.say.text)'"
        $u3 = Wait-SceneDrawn $ov { param($u) -not $u.drawn.said } -Timeout 15000
        Check $id ([bool]$u3) 'the line ends and the slot is empty again'
        # the driven character-click (not a box click or a rest): it opens the talk, never a poke; a second click shuts it
        $pokes = ([regex]::Matches((Read-SceneLog $ov), 'ui: line poke')).Count
        $null = Send-LiveDrive $ov 'character-click' -SettleMs 300
        $u = Wait-SceneDrawn $ov { param($u) $u.drawn.talk -eq 'hub' } -Timeout 5000
        if (-not $u) { $u = Get-LiveUi $ov }
        Check $id ($u.drawn.talk -eq 'hub') "a click on the character opens the dialog hub: drawn.talk '$($u.drawn.talk)'"
        Check $id ((([regex]::Matches((Read-SceneLog $ov), 'ui: line poke')).Count) -eq $pokes) 'and says no poke line'
        $null = Send-LiveDrive $ov 'character-click' -SettleMs 300
        $u = Wait-SceneDrawn $ov { param($u) -not $u.drawn.talk } -Timeout 5000
        if (-not $u) { $u = Get-LiveUi $ov }
        Check $id (-not $u.drawn.talk) 'a second click shuts the dialog'
        # the driven panel move (the 'move' verb, not a character drag with SetCapture): the place is kept (end_drag saves it)
        $x0 = [int]$u.drawn.pos[0][0]; $y0 = [int]$u.drawn.pos[0][1]
        $null = Send-LiveDrive $ov 'move -120 60' -SettleMs 900
        $u = Get-LiveUi $ov
        $x1 = [int]$u.drawn.pos[0][0]; $y1 = [int]$u.drawn.pos[0][1]
        Check $id ($x1 -ne $x0 -or $y1 -ne $y0) "the driven move moved the panel from $x0,$y0 to $x1,$y1"
        $stf = Join-Path $ov.Data 'overlay-state.json'
        $st = if (Test-Path -LiteralPath $stf) { Get-Content -LiteralPath $stf -Raw | ConvertFrom-Json } else { $null }
        Check $id ($st -and $null -ne $st.x -and $null -ne $st.y) "overlay-state.json keeps a place after the drag: x $($st.x), y $($st.y)"
        # idle: no 18 ms timer, so a still panel costs next to nothing
        $null = Wait-SceneDrawn $ov { param($u) -not $u.drawn.said } -Timeout 15000
        Wait-LiveMs $ov 1500
        $p = $ov.Process
        $p.Refresh(); $c0 = $p.TotalProcessorTime.TotalMilliseconds
        Wait-LiveMs $ov 5000
        $p.Refresh(); $c1 = $p.TotalProcessorTime.TotalMilliseconds
        $pct = [Math]::Round(($c1 - $c0) / 5000 * 100, 1)
        Check $id ($pct -lt 8) "nothing typing: $pct % of one core over 5 s (an 18 ms timer would show as much more)"
        # bytes: a run of lines leaves the working set where it was, give or take
        $p.Refresh(); $m0 = $p.PrivateMemorySize64
        for ($i = 0; $i -lt 14; $i++) { $null = Send-LiveScene $ov 'fire poke' -SettleMs 250 }
        Wait-LiveMs $ov 2000
        $p.Refresh(); $m1 = $p.PrivateMemorySize64
        $mb = [Math]::Round(($m1 - $m0) / 1MB, 1)
        Check $id ($mb -lt 40) "private bytes after 14 more lines: $mb MB more than before ($([Math]::Round($m0 / 1MB, 1)) MB)"
        Hand $id 'typing a character at a time is not what the box does now (whole turns, asserted above) so that part of the old check is stale; by hand: a real click on the box twice (the rest at once, then ui: line dismissed), a real rest of 1.5 s on the character (ui: poke), a real drag of the character with SetCapture (ui: drag and its line; a two-part line keeps its first part), no poke under a chip or card, bytes flat over an hour: the drive says none of the user lines (App.user_line), cargo covers speech_click and end_drag'
    } }

$sc['speech-box.2'] = @{ What = 'the speech box as a game dialogue: a pack line, then a cut-off ask with its replies, a pick cuts the box at once'; Run = {
        $id = 'speech-box.2'
        $sb = New-LiveSandbox 'dialogue'
        New-ScenePack $sb
        $rows = @((New-LiveRow -Title 'cut one' -Status cutoff -Project 'c1'), (New-LiveRow -Title 'idle two' -Status idle -Project 'c2'))
        $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $ask = [ordered]@{ count = 1; restart = $false; keys = @($rows[0].key); titles = @('cut one'); cause = 'limit'; resetsAt = $now + 1800000; at = $now }
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ skin = 'twoturn' } -SceneSeam
        Enter-SceneCharacter $ov $id
        # the pack line first, then the host's ask comes while it is up and waits its turn
        $null = Send-LiveScene $ov 'fire poke' -SettleMs 100
        $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.key -like 'line:*' } -Timeout 4000
        if (-not $u) { $u = Get-LiveUi $ov }
        Write-LiveSnap $sb -Header @{ ask = $ask }
        Check $id ($u.drawn.say.key -like 'line:*' -and $u.drawn.say.replies.Count -eq 0) "a pack line is in the box with no rows: '$($u.drawn.say.text)'"
        $sh = Save-SceneShot $ov 5 'say-line' -Visible
        if ($sh) {
            $h = Get-SceneHues $sh
            Check $id ((-not (Test-LiveBlank $sh)) -and $h.Cyan -ge 20) "the line is cyan on its own plate: $(Format-SceneHues $h), mean luminance $([SceneLive]::Lum($sh) / 1000)"
            $sh.Dispose()
        } else { Check $id $false 'no speech window to capture' }
        $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.key -like 'ask:*' } -Timeout 20000
        Check $id ([bool]$u) 'the cut-off ask takes the box when the line is over'
        $u = Get-LiveUi $ov
        $labels = @($u.drawn.say.replies)
        Check $id ($labels.Count -eq 2 -and $labels[0] -eq 'Continue 1' -and $labels[1] -eq 'Leave them') "the ask's rows: $($labels -join ' | ')"
        Wait-LiveMs $ov 4000
        $sh = Save-SceneShot $ov 5 'say-ask' -Visible
        if ($sh) {
            $h = Get-SceneHues $sh
            Check $id ((-not (Test-LiveBlank $sh)) -and $h.Lit -ge 200) "the ask's box is drawn with its rows: $(Format-SceneHues $h)"
            $sh.Dispose()
        } else { Check $id $false 'no speech window to capture for the ask' }
        # a pick cuts the box at once, and is sent
        $null = Send-LiveDrive $ov 'say-pick 0' -SettleMs 100
        $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.key -notlike 'ask:*' } -Timeout 3000
        Check $id ([bool]$u) "a pick cuts the ask box at once: key now '$($u.drawn.say.key)'"
        $n = Wait-LiveLog (Join-Path $ov.Data 'overlay-cmd') 'ask-go' -Timeout 3000 -Overlay $ov
        Check $id ([bool]$n) "and the pick is sent to the host (ask-go in overlay-cmd): $((Read-SceneCmd $ov) -replace '\s+', ' ')"
        Hand $id 'at 100% and 150% Windows scaling: Rajdhani for the line and Bahnschrift for the rows, the coral name, the gold selected row with its cut corner, hover and the 1, 2, Up, Down keys wiping the plate, the line legible over a real white window: the goldens hud-say-* and hud_say tests hold the draws, PostMessage keys reach no box that has no focus'
    } }

# --- goldens -----------------------------------------------------------------------

$sc['goldens.1'] = @{ What = 'the side card (panel lines) live in Panel view, folded or not, its warn edge, the panel lines setting (no golden compare: that is goldens.3)'; Run = {
        $id = 'goldens.1'
        $sb = New-LiveSandbox 'aside'
        $rows = @((New-LiveRow -Title 'aside one' -Status busy -Project 'a1' -Prompt 'working'), (New-LiveRow -Title 'aside two' -Status idle -Project 'a2'))
        Write-LiveSnap $sb -Rows $rows -Config @{ panelLines = 'on' }
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -SceneSeam
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.hud) 'Panel view'
        $null = Send-LiveScene $ov 'fire done' -SettleMs 1200
        $u = Wait-SceneDrawn $ov { param($u) $u.drawn.aside.shown } -Timeout 6000
        Check $id ([bool]$u) "a line comes as a card beside the panel: aside text '$($u.drawn.aside.text)' turns $($u.drawn.aside.turns) warn $($u.drawn.aside.warn)"
        Check $id ($u -and -not $u.drawn.aside.warn) 'a plain line is no warning'
        Wait-LiveMs $ov 1200
        $sh = Save-SceneShot $ov 11 'aside-plain' -Visible
        $plain = $null
        if ($sh) { $plain = Get-SceneHues $sh; Check $id (-not (Test-LiveBlank $sh)) "the card's capture is drawn: $(Format-SceneHues $plain)"; $sh.Dispose() } else { Check $id $false 'no side card window to capture' }
        # a warning line (a crash is the P1 the card marks warn)
        $null = Wait-SceneDrawn $ov { param($u) -not $u.drawn.aside.shown } -Timeout 15000
        $null = Send-LiveScene $ov 'fire crash' -SettleMs 1200
        $u = Wait-SceneDrawn $ov { param($u) $u.drawn.aside.shown } -Timeout 6000
        Check $id ($u -and $u.drawn.aside.warn) "a crash line is a warning on the card: warn $($u.drawn.aside.warn) text '$($u.drawn.aside.text)'"
        Wait-LiveMs $ov 1200
        $sh = Save-SceneShot $ov 11 'aside-warn' -Visible
        if ($sh -and $plain) {
            $w = Get-SceneHues $sh
            Check $id (($w.Coral + $w.Gold) -gt ($plain.Coral + $plain.Gold)) "the warn card carries more amber or coral than the plain one: warn $(Format-SceneHues $w) | plain $(Format-SceneHues $plain)"
            $sh.Dispose()
        } else { Check $id $false 'no warn card capture' }
        # folded: the card still stands (a fresh overlay folded from its state file; a warning line holds the slot of the first)
        $null = Stop-LiveOverlay $ov
        $sb = New-LiveSandbox 'aside-folded'
        Write-LiveSnap $sb -Rows $rows -Config @{ panelLines = 'on' }
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -SceneSeam -State @{ collapsed = $true }
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.collapsed -and -not $u.drawn.hud) 'folded (drawn.collapsed)'
        $null = Send-LiveScene $ov 'fire done' -SettleMs 300
        $u = Wait-SceneDrawn $ov { param($u) $u.drawn.aside.shown -and $u.drawn.aside.text -match 'finished' } -Timeout 6000
        Check $id ([bool]$u) "folded, the line is the card beside the strip too: '$($u.drawn.aside.text)'"
        Wait-LiveMs $ov 1200
        $sh = Save-SceneShot $ov 11 'aside-folded' -Visible
        if ($sh) { Check $id (-not (Test-LiveBlank $sh)) "the folded card's capture is drawn: $(Format-SceneHues (Get-SceneHues $sh))"; $sh.Dispose() } else { Check $id $false 'no side card window to capture when folded' }
        # the panel lines setting, by the drive (the Settings window holds it now; prefs::drive_pick): the verb it sends is the toggle
        $null = Send-LiveDrive $ov 'menu lines' -SettleMs 500
        $n = Wait-LiveLog (Join-Path $ov.Data 'overlay-cmd') 'config panelLines (on|off)' -Timeout 3000 -Overlay $ov
        Check $id ([bool]$n) "menu lines sends the panel lines config: $((Read-SceneCmd $ov) -replace '\s+', ' ')"
        Hand $id 'one human look that the card (plate voice, turn text, amber edge and wash) reads right on a real screen: aside-dark, aside-light-warn and aside-turns-dark were looked at when kept; their pixel compare is TIER0 goldens.3 (cargo test)'
    } }

$sc['goldens.2'] = @{ What = 'text layout parity with the WPF panel - the WPF panel no longer exists, so the covering checks are named'; Run = {
        $id = 'goldens.2'
        Tier0 $id 'cargo test -p chatq-overlay (the goldens panel-dark, panel-folded, panel-capped, card-chat-right, card-hud-status, hud-gauges, hud-quests and the wrap/elision tests in panel.rs, card.rs, hud.rs, clock.rs); also goldens.3 -Cargo runs it from here'
        Hand $id 'obsolete as written: the WPF panel is gone, so there is nothing to lay the native text beside by eye (overlay-text.json holds only the transcript readers, not panel text)'
    } }

$sc['goldens.3'] = @{ What = 'cargo test of the overlay crate compares every golden (-Cargo)'; Run = {
        $id = 'goldens.3'
        if (-not $Cargo) {
            Tier0 $id 'cargo test -p chatq-overlay compares every golden pixel for pixel; run it here with -Cargo (minutes on a cold target), so a default run of this file holds no golden compare'
            return
        }
        $log = Join-Path $script:Root 'data\live\overlay-scene\cargo-test.log'
        New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null
        $was = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            & cargo test --manifest-path (Join-Path $script:Root 'native\overlay\Cargo.toml') --config (Join-Path $script:Root 'native\.cargo\config.toml') --target-dir (Join-Path $script:Root 'native\overlay\target\live-scene-test') -p chatq-overlay -j 4 2>&1 | Out-File -LiteralPath $log -Encoding ascii
            $code = $LASTEXITCODE
        } finally { $ErrorActionPreference = $was }
        $txt = Read-LiveFile $log
        $m = [regex]::Matches($txt, 'test result: (\w+)\. (\d+) passed; (\d+) failed')
        $passed = 0; $failed = 0
        foreach ($x in $m) { $passed += [int]$x.Groups[2].Value; $failed += [int]$x.Groups[3].Value }
        Check $id ($code -eq 0 -and $failed -eq 0 -and $passed -gt 100) "cargo test: exit $code, $passed passed, $failed failed (log $log)"
        $gd = Join-Path $script:Root 'native\overlay\goldens'
        $stray = @(Get-ChildItem -LiteralPath $gd -Filter '*.actual.png' -ErrorAction SilentlyContinue)
        Check $id ($stray.Count -eq 0) "no golden left a .actual.png: $(($stray | ForEach-Object { $_.Name }) -join ', ')"
        Hand $id 'a golden new or rewritten is still looked at once by a person (TESTING.md says which)'
    } }

# --- dark-look-goldens --------------------------------------------------------------

$sc['dark-look-goldens.1'] = @{ What = 'the dark look on a live panel (against the light), the red and green marks, Bahnschrift in WPF'; Run = {
        $id = 'dark-look-goldens.1'
        $sb = New-LiveSandbox 'dark'
        $rows = @((New-LiveRow -Title 'dark idle' -Status idle -Project 'd1'), (New-LiveRow -Title 'dark busy' -Status busy -Project 'd2' -Prompt 'building'),
            (New-LiveRow -Title 'dark waiting' -Status waiting -Project 'd3'), (New-LiveRow -Title 'dark cutoff' -Status cutoff -Project 'd4'))
        Write-LiveSnap $sb -Rows $rows -Config @{ theme = 'dark' }
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.theme -eq 'dark' -and $u.drawn.look -eq 'dark') "dark look: theme $($u.drawn.theme), look $($u.drawn.look)"
        $sh = Save-SceneShot $ov 0 'panel-dark' -Visible
        $dark = $null; $darkHue = $null
        if ($sh) { $dark = [SceneLive]::Lum($sh); $darkHue = Get-SceneHues $sh; Check $id ((-not (Test-LiveBlank $sh)) -and $dark -lt 110000) "Panel view dark: mean luminance $($dark / 1000) of 255, $(Format-SceneHues $darkHue)"; $sh.Dispose() } else { Check $id $false 'no panel window' }
        Check $id ($darkHue -and $darkHue.Coral -gt 20) "the cut-off row's red is on the panel: coral pixels $($darkHue.Coral)"
        $null = Send-LiveDrive $ov 'menu theme:light' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.theme -eq 'light') "the light look is the contrast: theme $($u.drawn.theme)"
        $sh = Save-SceneShot $ov 0 'panel-light' -Visible
        if ($sh -and $dark) { $light = [SceneLive]::Lum($sh); Check $id ($light -gt $dark + 30000) "light is lighter than dark: $($light / 1000) against $($dark / 1000)"; $sh.Dispose() } else { Check $id $false 'no panel capture in the light look' }
        $null = Send-LiveDrive $ov 'menu theme:dark' -SettleMs 2500
        $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 3500
        $null = Send-LiveDrive $ov 'hover hud' -SettleMs 800
        $sh = Save-SceneShot $ov 7 'quests-dark' -Visible
        if ($sh) { $h = Get-SceneHues $sh; Check $id ((-not (Test-LiveBlank $sh)) -and $h.Lit -gt 300) "Character view dark: the quest list is drawn, $(Format-SceneHues $h)"; $sh.Dispose() } else { Check $id $false 'no quest window in Character view' }
        # Bahnschrift in WPF: the face resolves to Bahnschrift itself and draws differently from the fallback
        $wpf = & {
            Add-Type -AssemblyName PresentationCore, PresentationFramework, WindowsBase
            $tf = New-Object Windows.Media.Typeface('Bahnschrift')
            $gt = $null
            $ok = $tf.TryGetGlyphTypeface([ref]$gt)
            $fam = if ($ok) { ($gt.Win32FamilyNames.Values -join '/') } else { '' }
            $ft = { param($face) $f = New-Object Windows.Media.FormattedText('HAMBURGEFONS 0123 ready', [Globalization.CultureInfo]::InvariantCulture, [Windows.FlowDirection]::LeftToRight, (New-Object Windows.Media.Typeface($face)), 24, [Windows.Media.Brushes]::White); $f.Width }
            [pscustomobject]@{ Ok = $ok; Family = $fam; Width = (& $ft 'Bahnschrift'); Other = (& $ft 'Consolas') }
        }
        Check $id ($wpf.Ok -and $wpf.Family -match 'Bahnschrift' -and [Math]::Abs($wpf.Width - $wpf.Other) -gt 1) "WPF resolves Bahnschrift: family '$($wpf.Family)', its text is $([Math]::Round($wpf.Width, 1)) wide against $([Math]::Round($wpf.Other, 1)) in Consolas"
        Hand $id 'the panel, console and setup window judged by eye in the dark look on a real screen, and WPF showing the default instance of Bahnschrift: the setup window heading font list is held by the phone section of tests/check.ps1 self-test, the console shots by the console scenarios, the goldens by goldens.3 -Cargo'
    } }

$sc['dark-look-goldens.2'] = @{ What = 'Character view in the cyan and gold look with a pack and with the built-in skin, the cut-off red'; Run = {
        $id = 'dark-look-goldens.2'
        $rows = @((New-LiveRow -Title 'cyan idle' -Status idle -Project 'g1'), (New-LiveRow -Title 'cyan busy' -Status busy -Project 'g2' -Prompt 'building'), (New-LiveRow -Title 'cyan cutoff' -Status cutoff -Project 'g3'))
        $hues = @{}
        foreach ($case in @(@('builtin', $null), @('pack', 'twoturn'))) {
            $name = $case[0]
            $sb = New-LiveSandbox "look-$name"
            if ($case[1]) { New-ScenePack $sb }
            Write-LiveSnap $sb -Rows $rows
            $o = @{ Sandbox = $sb; Exe = $script:Exe }
            if ($case[1]) { $o.State = @{ skin = $case[1] } }
            $ov = Start-LiveOverlay @o
            Enter-SceneCharacter $ov $id
            $null = Send-LiveDrive $ov 'hover hud' -SettleMs 1000
            $u = Get-LiveUi $ov
            $want = if ($case[1]) { $case[1] } else { 'default' }
            Check $id ($u.drawn.skin -eq $want -and $u.drawn.theme -eq 'vscode' -and $u.drawn.look -eq 'dark') "$name : skin $($u.drawn.skin), dark look"
            $sh = Save-SceneShot $ov 0 "stage-$name" -Visible
            if ($sh) { $h = Get-SceneHues $sh; Check $id (-not (Test-LiveBlank $sh)) "$name : the stage is drawn, $(Format-SceneHues $h)"; $sh.Dispose() } else { Check $id $false "$name : no stage window" }
            $sh = Save-SceneShot $ov 7 "quests-$name" -Visible
            if ($sh) {
                $h = Get-SceneHues $sh
                $hues[$name] = $h
                Check $id ($h.Lit -gt 300 -and $h.Coral -gt 100 -and $h.Gold -gt 100) "$name : the quest list has the cut-off red and the gold: $(Format-SceneHues $h)"
                $sh.Dispose()
            } else { Check $id $false "$name : no quest window" }
            $null = Stop-LiveOverlay $ov
        }
        Check $id ($hues.builtin -and $hues.pack -and [Math]::Abs($hues.builtin.Lit - $hues.pack.Lit) -lt 0.3 * [Math]::Max($hues.builtin.Lit, 1)) 'the HUD is the one look under a pack and the built-in skin: the quest list lights about the same pixels'
        Hand $id 'the first look at a new palette (cyan, gold, cut-off red) in the panel, console, setup window and Character view on a real screen, by eye; tests/m9/hud-bar-skin.ps1 holds the bar with a pack and the built-in skin and goldens.3 -Cargo the hud-* and card-hud-cutoff draws'
    } }

# --- scene-director -----------------------------------------------------------------

function Start-SceneDemoOverlay {
    param([string]$Name, $Rows, $Header)
    $sb = New-LiveSandbox $Name
    $w = @{ Rows = @($Rows) }
    if ($Header) { $w.Header = $Header }
    Write-LiveSnap $sb @w
    $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe
    $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 3500
    $ov
}

$sc['scene-director.1'] = @{ What = 'overlay_scene.py --live on a sandbox overlay; --status, --pause, --resume, --pick, --stop steer it'; Run = {
        $id = 'scene-director.1'
        $script:Py = Get-ScenePython
        Check $id ([bool]$script:Py) "python found: $script:Py"
        if (-not $script:Py) { return }
        $rows = @((New-LiveRow -Title 'host busy' -Status busy -Project 'hb' -Prompt 'working'), (New-LiveRow -Title 'host idle' -Status idle -Project 'hi'))
        $ov = Start-SceneDemoOverlay 'director' $rows
        try {
            $run = Start-ScenePython $ov 'director' @((Join-Path $script:Root 'tools\overlay_scene.py'), (Join-Path $script:Root 'tools\scenes\example.json'), '--live', $ov.Data)
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.key -like 'scene:*' } -Timeout 12000
            Check $id ([bool]$u) "the director's first box is up: key '$($u.drawn.say.key)' text '$($u.drawn.say.text)'"
            Check $id ($u -and $u.drawn.say.text -ceq 'The docs chat started work.') 'it is the scene file s first line'
            $st = Get-SceneStatus $ov
            Check $id ($st -match "scene 'example'" -and $st -match 'playing') "--status: $st"
            $r = Invoke-SceneCli @('--live', $ov.Data, '--pause')
            Check $id ($r.Code -eq 0 -and $r.Out -match 'sent: pause') "--pause: $($r.Out)"
            $st = Get-SceneStatus $ov
            Check $id ($st -match 'paused') "--status says paused: $st"
            # the box as it stood once the director reported paused (under load the pause can land a step later than the first box)
            $atPause = [string](Get-LiveUi $ov).drawn.say.text
            Wait-LiveMs $ov 4500
            $u = Get-LiveUi $ov
            Check $id ($atPause -and ([string]$u.drawn.say.text) -ceq $atPause) "paused, the box stays on its step ('$atPause') past the 3 s a step waits"
            $r = Invoke-SceneCli @('--live', $ov.Data, '--resume')
            Check $id ($r.Code -eq 0 -and $r.Out -match 'sent: resume') "--resume: $($r.Out)"
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.replies.Count -eq 2 } -Timeout 12000
            Check $id ([bool]$u) "the box follows to the ask with its rows: $(@($u.drawn.say.replies) -join ' | ')"
            $st = Get-SceneStatus $ov
            Check $id ($st -match 'waiting for a pick') "--status names the wait: $st"
            $r = Invoke-SceneCli @('--live', $ov.Data, '--pick', 'md')
            Check $id ($r.Code -eq 0 -and $r.Out -match 'sent: pick md') "--pick md: $($r.Out)"
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.text -match 'Markdown it is' } -Timeout 8000
            Check $id ([bool]$u) "the pick took its branch: '$($u.drawn.say.text)'"
            $r = Invoke-SceneCli @('--live', $ov.Data, '--stop')
            Check $id ($r.Code -eq 0 -and $r.Out -match 'sent: stop') "--stop: $($r.Out)"
            $u = Wait-SceneDrawn $ov { param($u) -not $u.drawn.say.key } -Timeout 8000
            Check $id ([bool]$u) 'after --stop the scene box is gone'
            $t = [Diagnostics.Stopwatch]::StartNew()
            while ($t.ElapsedMilliseconds -lt 6000 -and -not $run.Process.HasExited) { Wait-LiveMs $ov 200 }
            Check $id ($run.Process.HasExited) 'the director process ended'
            $st = Get-SceneStatus $ov
            Check $id ($st -eq 'no scene') "--status says: $st"
            $log = Read-SceneLog $ov
            Check $id ($log -match 'ui scene: end') 'the overlay logged the end'
            Test-SceneSkinSpeaks $ov $rows $id
        } finally { Stop-SceneProcs }
        Hand $id 'the director run from a real console with the keys (Space, R, Q), watched on a real screen'
    } }

$sc['scene-director.2'] = @{ What = 'a closed console ends the scene within 5 s - the director s own console-close handler called as Windows calls it'; Run = {
        $id = 'scene-director.2'
        $script:Py = Get-ScenePython
        Check $id ([bool]$script:Py) "python found: $script:Py"
        if (-not $script:Py) { return }
        $rows = @((New-LiveRow -Title 'host busy' -Status busy -Project 'hb' -Prompt 'working'), (New-LiveRow -Title 'host idle' -Status idle -Project 'hi'))
        $ov = Start-SceneDemoOverlay 'closed' $rows
        try {
            $harness = Join-Path $ov.Sandbox.Root 'close-harness.py'
            $py = @"
import argparse, sys, threading, time
from pathlib import Path
sys.path.insert(0, r'$($script:Root)\tools')
import overlay_scene as o
data = Path(r'$($ov.Data)')
p = Path(r'$($script:Root)\tools\scenes\example.json')
args = argparse.Namespace(live=str(data), selftest=False, start_from=None)
t = threading.Thread(target=o.run_live, args=(o.load_scene(p), p, 0, args), daemon=True)
t.start()
for _ in range(200):
    if o.read_status(data) is not None:
        break
    time.sleep(0.05)
time.sleep(4.5)
print('status', o.read_status(data) is not None, flush=True)
print('closer', o._CLOSER is not None, flush=True)
print('CLOSE', time.time(), flush=True)
print('handled', o._CLOSER(2), flush=True)
time.sleep(8)
"@
            [IO.File]::WriteAllText($harness, $py, (New-Object System.Text.UTF8Encoding($false)))
            $run = Start-ScenePython $ov 'harness' @($harness)
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.key -like 'scene:*' } -Timeout 12000
            Check $id ([bool]$u) "the scene's box is up: '$($u.drawn.say.text)'"
            $c = Wait-LiveLog $run.Log 'handled' -Timeout 12000 -Overlay $ov
            Check $id ([bool]$c) 'the close handler ran (the harness calls the CTRL_CLOSE_EVENT handler as Windows does)'
            $t = [Diagnostics.Stopwatch]::StartNew()
            $n = Wait-LiveLog $ov.LogFile 'ui scene: end' -Timeout 5000 -Overlay $ov
            Check $id ([bool]$n) "the overlay logged ui scene: end $($t.ElapsedMilliseconds) ms after the handler (inside the 5 s Windows gives)"
            $u = Wait-SceneDrawn $ov { param($u) -not $u.drawn.say.key } -Timeout 5000
            Check $id ([bool]$u) 'the box is gone'
            $said = Read-ScenePyLog $run
            Check $id ($said -match 'handled (True|1)') "the handler took the close (returned true): $said"
            $log = Read-SceneLog $ov
            Test-SceneSkinSpeaks $ov $rows $id
            Check $id (-not ($log -match 'ui scene: say[\s\S]*ui scene: end[\s\S]*ui scene: say')) 'nothing of the scene spoke after the end'
        } finally { Stop-SceneProcs }
        Hand $id 'the tray Demo mode click that starts the console and the close button (X) of that console'
    } }

$sc['scene-director.3'] = @{ What = 'tools/scenes/example.json plays on a sandbox overlay, a reply picked through the box s own say-pick takes its branch, no skin line breaks in, the scene ends clean'; Run = {
        $id = 'scene-director.3'
        $script:Py = Get-ScenePython
        Check $id ([bool]$script:Py) "python found: $script:Py"
        if (-not $script:Py) { return }
        $rows = @((New-LiveRow -Title 'host idle one' -Status idle -Project 'h1'), (New-LiveRow -Title 'host idle two' -Status idle -Project 'h2'))
        $ov = Start-SceneDemoOverlay 'example' $rows
        try {
            $run = Start-ScenePython $ov 'director' @((Join-Path $script:Root 'tools\overlay_scene.py'), (Join-Path $script:Root 'tools\scenes\example.json'), '--live', $ov.Data)
            $broke = New-Object System.Collections.ArrayList
            $u = $null
            $t = [Diagnostics.Stopwatch]::StartNew()
            while ($t.ElapsedMilliseconds -lt 20000) {
                $u = Get-LiveUi $ov
                if ($u -and $u.drawn.said) { $null = $broke.Add([string]$u.drawn.said) }
                if ($u -and $u.drawn.say.replies.Count -eq 2) { break }
                Wait-LiveMs $ov 150
            }
            Check $id ($u -and $u.drawn.say.replies.Count -eq 2) "the box with its replies is up in Character view: $(@($u.drawn.say.replies) -join ' | ')"
            $null = Send-LiveDrive $ov 'say-pick 0' -SettleMs 300
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.text -match 'Markdown it is' } -Timeout 8000
            Check $id ([bool]$u) "a click on reply 0 took the branch: '$($u.drawn.say.text)'"
            $out = Read-LiveFile (Join-Path $ov.Data 'scene-out')
            Check $id ($out -match 'scene md') "scene-out records the pick: $($out -replace '\s+', ' ')"
            $t.Restart()
            while ($t.ElapsedMilliseconds -lt 25000 -and -not $run.Process.HasExited) {
                $u = Get-LiveUi $ov
                if ($u -and $u.drawn.said) { $null = $broke.Add([string]$u.drawn.said) }
                Wait-LiveMs $ov 150
            }
            Check $id ($run.Process.HasExited -and $run.Process.ExitCode -eq 0) "the scene ran to its end and the director exited clean: exit $($run.Process.ExitCode); $(Read-ScenePyLog $run)"
            $u = Wait-SceneDrawn $ov { param($u) -not $u.drawn.say.key } -Timeout 5000
            Check $id ([bool]$u) 'after the scene the box is gone'
            Check $id ($broke.Count -eq 0) "no skin or clock line broke in during the scene: $(($broke | Select-Object -Unique) -join ' | ')"
            Check $id ((Get-SceneStatus $ov) -eq 'no scene') 'no scene is left'
        } finally { Stop-SceneProcs }
        Hand $id 'a real mouse click on a reply and the real Ctrl+C chord: --stop is the headless Q (scene-director.1) and tests/scene-headless-check.py holds the key faked'
    } }

$sc['scene-director.4'] = @{ What = 'Record mode s one-shots - --say with --mood puts a box up on the live overlay, --end takes it down, the real chats unchanged'; Run = {
        $id = 'scene-director.4'
        $script:Py = Get-ScenePython
        Check $id ([bool]$script:Py) "python found: $script:Py"
        if (-not $script:Py) { return }
        $rows = @((New-LiveRow -Title 'real one' -Status idle -Project 'r1'), (New-LiveRow -Title 'real two' -Status busy -Project 'r2' -Prompt 'working'))
        $ov = Start-SceneDemoOverlay 'record' $rows
        try {
            $u0 = Get-LiveUi $ov
            $quests0 = @($u0.drawn.quests) -join ','
            $r = Invoke-SceneCli @('--live', $ov.Data, '--say', 'recorded line x', '--mood', 'smug')
            Check $id ($r.Code -eq 0 -and $r.Out -match 'sent') "--say 'x' --mood smug: $($r.Out)"
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.key -like 'scene:*' } -Timeout 6000
            Check $id ($u -and $u.drawn.say.text -ceq 'recorded line x') "the box is up: key '$($u.drawn.say.key)' text '$($u.drawn.say.text)'"
            Wait-LiveMs $ov 1500
            $sh = Save-SceneShot $ov 5 'record-say' -Visible
            if ($sh) { $h = Get-SceneHues $sh; Check $id ((-not (Test-LiveBlank $sh)) -and $h.Lit -gt 100) "the box is drawn: $(Format-SceneHues $h)"; $sh.Dispose() } else { Check $id $false 'no speech window to capture' }
            $u = Get-LiveUi $ov
            Check $id ((@($u.drawn.quests) -join ',') -eq $quests0 -and $u.drawn.skin -eq 'default') 'the real chats and the skin are as they were'
            $r = Invoke-SceneCli @('--live', $ov.Data, '--end')
            Check $id ($r.Code -eq 0) "--end: $($r.Out)"
            $u = Wait-SceneDrawn $ov { param($u) -not $u.drawn.say.key } -Timeout 6000
            Check $id ([bool]$u) 'the box is down after --end'
            Check $id ((Read-SceneLog $ov) -match 'ui scene: end') 'the overlay logged the end'
        } finally { Stop-SceneProcs }
        Hand $id 'the tray Record mode item, the console it opens that plays the promo lines, a reply picked and Ctrl+C at the end (the director s picks are scene-director.3)'
    } }

$sc['scene-director.5'] = @{ What = 'Demo mode - the promo s two chats and gauges only, --lines/--usage/--chat/--limit/--fire move them, --end restores everything'; Run = {
        $id = 'scene-director.5'
        $script:Py = Get-ScenePython
        Check $id ([bool]$script:Py) "python found: $script:Py"
        if (-not $script:Py) { return }
        $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $usage = @([ordered]@{ provider = 'codex'; status = 'ok'; stale = $false; windows = @([ordered]@{ label = '5h'; percent = 20; limited = $false; severity = 'ok'; resetsAt = $now + 7200000 }) })
        $rows = @((New-LiveRow -Title 'host real one' -Status idle -Project 'hr1'), (New-LiveRow -Title 'host real two' -Status idle -Project 'hr2'))
        $ov = Start-SceneDemoOverlay 'demo' $rows @{ usage = $usage }
        try {
            $u0 = Get-LiveUi $ov
            $hostQuests = @($u0.drawn.quests) -join ','
            $hostGauges = @($u0.drawn.gauges) -join ','
            # the promo's own chats and usage, its steps cut to one long wait so the scene stays on
            $promo = Get-Content -LiteralPath (Join-Path $script:Root 'design\skippy\demo\promo.json') -Raw -Encoding UTF8 | ConvertFrom-Json
            $scene = [ordered]@{ name = 'promo-live'; skin = (Join-Path $script:Root 'skins\default'); view = 'character'; only = $true
                chats = $promo.chats; usage = $promo.usage
                steps = @([ordered]@{ id = 'hold'; after = 1; say = [ordered]@{ name = 'DEMO'; text = 'The promo is on.' }; wait = 120 }) }
            $file = Write-SceneFile $ov 'promo-live.json' $scene
            $run = Start-ScenePython $ov 'director' @((Join-Path $script:Root 'tools\overlay_scene.py'), $file, '--live', $ov.Data)
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.say.key -like 'scene:*' } -Timeout 12000
            Check $id ([bool]$u) "Demo mode is on: box '$($u.drawn.say.text)'; director: $(if (-not $u) { Read-ScenePyLog $run })"
            Wait-LiveMs $ov 1500
            $u = Get-LiveUi $ov
            $q = @($u.drawn.quests)
            Check $id ($q.Count -eq 2 -and ($q | Where-Object { $_ -notlike 'demo:*' }).Count -eq 0) "only the promo's two chats show: $($q -join ',')"
            Check $id (@($u.drawn.gauges).Count -ge 1 -and (@($u.drawn.gauges) -join ',') -ne $hostGauges) "the gauges are the promo's: $(@($u.drawn.gauges) -join ',') (the host's were '$hostGauges')"
            # --lines on, --usage claude 5h 91: the bar moves and the u90 line is said
            $g0 = Save-SceneShot $ov 6 'gauge-before' -Visible
            $r = Invoke-SceneCli @('--live', $ov.Data, '--lines', 'on', '--usage', 'claude', '5h', '91')
            Check $id ($r.Code -eq 0) "--lines on --usage claude 5h 91: $($r.Out)"
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.said -match '91' } -Timeout 8000
            Check $id ([bool]$u) "the u90 line is said: '$($u.drawn.said -replace '\s+', ' ')'"
            Wait-LiveMs $ov 1500
            $g1 = Save-SceneShot $ov 6 'gauge-after' -Visible
            if ($g0 -and $g1) { $d = Get-LiveDiff $g0 $g1; Check $id ($d.Count -gt 40) "the 5h bar moved: $($d.Count) gauge pixels changed"; $g0.Dispose(); $g1.Dispose() } else { Check $id $false 'no gauge window to compare' }
            # a chat at work then done: its done line
            $null = Wait-SceneDrawn $ov { param($u) -not $u.drawn.said } -Timeout 20000
            $r = Invoke-SceneCli @('--live', $ov.Data, '--chat', 'api', 'busy')
            Check $id ($r.Code -eq 0) "--chat api busy: $($r.Out)"
            Wait-LiveMs $ov 1500
            $r = Invoke-SceneCli @('--live', $ov.Data, '--chat', 'api', 'done')
            Check $id ($r.Code -eq 0) "--chat api done: $($r.Out)"
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.said -match 'finished' } -Timeout 8000
            Check $id ([bool]$u) "the chat's done line is said: '$($u.drawn.said -replace '\s+', ' ')'"
            # --limit claude: the 5 h flatline over the screen
            $seen = @(Get-LiveWindows $ov -Visible | ForEach-Object { $_.Hwnd })
            $r = Invoke-SceneCli @('--live', $ov.Data, '--limit', 'claude')
            Check $id ($r.Code -eq 0) "--limit claude: $($r.Out)"
            $t = [Diagnostics.Stopwatch]::StartNew()
            $flat = @()
            while ($t.ElapsedMilliseconds -lt 8000 -and -not $flat.Count) { $flat = @(Get-LiveWindows $ov -Visible | Where-Object { $seen -notcontains $_.Hwnd -and $_.W -ge 600 }); if (-not $flat.Count) { Wait-LiveMs $ov 200 } }
            Check $id ($flat.Count -ge 1) "a new wide window is up, the 5 h flatline over the screen: $(if ($flat.Count) { Format-LiveWindow $flat[0] })"
            if ($flat.Count) {
                # the window can be up before its first frame: retry the capture until it is not blank
                $drawn = $false
                $t.Restart()
                do {
                    $sh = Save-LiveCapture $flat[0].Hwnd (Join-Path $ov.Sandbox.Shots 'flatline.png')
                    $drawn = -not (Test-LiveBlank $sh)
                    $sh.Dispose()
                    if (-not $drawn) { Wait-LiveMs $ov 250 }
                } while (-not $drawn -and $t.ElapsedMilliseconds -lt 15000)
                Check $id $drawn 'and it is drawn (not blank within 15 s)'
            }
            Check $id ((Read-SceneLog $ov) -match 'ui scene: patch') 'the limit went in as a patch'
            # --fire morning
            $null = Wait-SceneDrawn $ov { param($u) -not $u.drawn.said } -Timeout 20000
            $r = Invoke-SceneCli @('--live', $ov.Data, '--fire', 'morning')
            Check $id ($r.Code -eq 0) "--fire morning: $($r.Out)"
            $u = Wait-SceneDrawn $ov { param($u) $u.drawn.said } -Timeout 8000
            Check $id ([bool]$u) "the morning line is said: '$($u.drawn.said -replace '\s+', ' ')'"
            # --end restores everything
            $r = Invoke-SceneCli @('--live', $ov.Data, '--end')
            Check $id ($r.Code -eq 0) "--end: $($r.Out)"
            $u = Wait-SceneDrawn $ov { param($u) (@($u.drawn.quests) -join ',') -eq $hostQuests -and (@($u.drawn.gauges) -join ',') -eq $hostGauges -and -not $u.drawn.say.key } -Timeout 10000
            Check $id ([bool]$u) "everything is the host's again: quests '$(@($u.drawn.quests) -join ',')', gauges '$(@($u.drawn.gauges) -join ',')'"
            $t.Restart()
            $up = $true
            while ($t.ElapsedMilliseconds -lt 80000 -and $up) {
                $up = $false
                foreach ($f in $flat) {
                    $w = @(Get-LiveWindows $ov -Visible | Where-Object { $_.Hwnd -eq $f.Hwnd })
                    if ($w.Count) {
                        $bm = Save-LiveCapture $f.Hwnd (Join-Path $ov.Sandbox.Shots 'flatline-after.png')
                        if (-not (Test-LiveBlank $bm)) { $up = $true }
                        $bm.Dispose()
                    }
                }
                if ($up) { Wait-LiveMs $ov 300 }
            }
            Check $id ($flat.Count -ge 1 -and -not $up) 'the flatline, its own screen with a 60 s hold, plays out by itself after the demo ended (its window hidden or drawn blank)'
        } finally { Stop-SceneProcs }
        Hand $id 'the tray Demo mode item itself; how the gauge, the QUEST COMPLETE blink and the flatline look'
    } }

# --- quest-banners -------------------------------------------------------------------

# a quest hovered and its card key sent, as a held key would end: the card's DELETE or ARCHIVE
function Send-SceneQuestKey {
    param($Ov, [string]$Row, [string]$Key)
    $null = Send-LiveDrive $Ov "hover $Row" -SettleMs 1300
    $null = Send-LiveDrive $Ov "key $Key" -SettleMs 100
}

# the banner held (about 2 s in): its capture, hue counts
function Get-SceneBanner {
    param($Ov, [string]$Name)
    $sh = Save-SceneShot $Ov 8 $Name -Visible
    if (-not $sh) { return $null }
    try { [pscustomobject]@{ Hues = (Get-SceneHues $sh); Blank = (Test-LiveBlank $sh); Lum = [SceneLive]::Lum($sh) } } finally { $sh.Dispose() }
}

function Get-SceneGoldenHues {
    param([string]$Name)
    $bm = New-Object Drawing.Bitmap((Join-Path $script:Root "native\overlay\goldens\$Name.png"))
    try { Get-SceneHues $bm } finally { $bm.Dispose() }
}

function New-QuestRows {
    param([string[]]$Titles)
    $i = 0
    @($Titles | ForEach-Object { $i++; New-LiveRow -Title $_ -Status idle -Project "q$i" })
}

$sc['quest-banners.1'] = @{ What = 'a chat finishing in Character view blinks its row (animations on) or just changes (off)'; Run = {
        $id = 'quest-banners.1'
        foreach ($mode in 'on', 'off') {
            $sb = New-LiveSandbox "blink-$mode"
            $rows = @((New-LiveRow -Title 'blink working' -Status busy -Project 'bk1' -Prompt 'building'), (New-LiveRow -Title 'blink idle' -Status idle -Project 'bk2'))
            Write-LiveSnap $sb -Rows $rows -Config @{ animations = $mode }
            $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe
            Enter-SceneCharacter $ov $id
            Wait-LiveMs $ov 2500
            $q = Get-SceneWin $ov 7 -Visible
            if (-not $q) { Check $id $false "animations $mode : no quest window"; $null = Stop-LiveOverlay $ov; continue }
            # the chat finishes: its row goes idle in the snapshot, and the quest window is sampled as fast as PrintWindow goes
            $done = [ordered]@{}
            foreach ($k in $rows[0].Keys) { $done[$k] = $rows[0][$k] }
            $done.status = 'idle'; $done.since = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
            $samples = New-Object System.Collections.ArrayList
            $t = [Diagnostics.Stopwatch]::StartNew()
            Write-LiveSnap $sb -Rows @(@($done), $rows[1])
            $next = 1000
            while ($t.ElapsedMilliseconds -lt 4200) {
                $bm = Save-LiveCapture $q.Hwnd
                $null = $samples.Add([pscustomobject]@{ T = $t.ElapsedMilliseconds; L = [SceneLive]::Lum($bm) })
                $bm.Dispose()
                if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $sb; $next += 1000 }
            }
            $early = @($samples | Where-Object { $_.T -lt 2000 } | ForEach-Object { $_.L })
            $late = @($samples | Where-Object { $_.T -gt 3300 } | ForEach-Object { $_.L })
            $lo = ($early | Measure-Object -Minimum).Minimum; $hi = ($early | Measure-Object -Maximum).Maximum
            $mid = ($lo + $hi) / 2
            # on to off crossings of the middle, with a margin so noise is not a flash
            $flashes = 0; $moves = 0; $state = $false
            foreach ($v in $early) {
                if (-not $state -and $v -gt $mid + 0.15 * ($hi - $lo)) { $state = $true; $flashes++; $moves++ }
                elseif ($state -and $v -lt $mid - 0.15 * ($hi - $lo)) { $state = $false; $moves++ }
            }
            $lateSpread = (($late | Measure-Object -Maximum).Maximum - ($late | Measure-Object -Minimum).Minimum)
            Write-Host "     animations $mode : $($samples.Count) frames, $($early.Count) in the first 2 s, luminance $([Math]::Round($lo / 1000, 2))..$([Math]::Round($hi / 1000, 2)), $flashes flashes, late spread $([Math]::Round($lateSpread / 1000, 3))"
            if ($mode -eq 'on') {
                Check $id ($samples.Count -gt 20 -and $hi -gt $lo -and $flashes -ge 3 -and $moves -ge 5) "animations on: the row blinks - $flashes flashes, $moves moves in the first 2 s (the card's blink is 400 ms a period for 1.95 s)"
                Check $id ($lateSpread -lt 0.15 * ($hi - $lo)) 'and settles: after 3.3 s the quest window no longer changes'
            } else {
                Check $id ($samples.Count -gt 20 -and $moves -le 2) "animations off: it just changes - $moves brightness moves in the first 2 s (on blinks to and fro)"
            }
            $null = Stop-LiveOverlay $ov
        }
        Hand $id 'the flash rate and the teal wash judged by eye (the step text says six flashes in under a second; the card draws 400 ms a period for 1.95 s - see the notes); a click on a quest row no longer blinks it (obsolete: an open does not restamp the sign, a_click_on_a_quest_row_restamps_its_sign_and_a_swipe_does_not was removed) and no cyan rectangle is drawn by a chip on a quest (chip-quest-says)'
    } }

$sc['quest-banners.2'] = @{ What = 'a second quest deleted while the banner shows waits its turn and plays after it; a fold to Panel view mid-banner and back leaves none'; Run = {
        $id = 'quest-banners.2'
        $sb = New-LiveSandbox 'replace'
        $rows = New-QuestRows @('first quest alpha', 'second quest bravo longer title', 'third quest charlie', 'fourth quest delta')
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe
        Enter-SceneCharacter $ov $id
        Send-SceneQuestKey $ov $rows[0].key 'key:delete'
        Check $id (Wait-SceneDone $ov $true) 'the first quest deleted: its banner is up'
        Wait-LiveMs $ov 2300
        $b1 = Get-SceneBanner $ov 'banner-first'
        Check $id ($b1 -and -not $b1.Blank -and $b1.Hues.Green -gt 300) "the first banner holds: $(Format-SceneHues $b1.Hues)"
        $sh1 = Save-SceneShot $ov 8 'banner-first-held' -Visible
        # the second, while it shows
        Send-SceneQuestKey $ov $rows[1].key 'key:delete'
        # banners take turns (stage::banner_put): the one on keeps its place, the second's waits
        $up = Get-SceneWin $ov 8 -Visible
        Check $id ([bool]$up) 'a second quest deleted: the banner window is still up'
        $now = Save-SceneShot $ov 8 'banner-first-still' -Visible
        $d0 = if ($sh1 -and $now) { (Get-LiveDiff $sh1 $now).Count } else { -1 }
        Check $id ($d0 -ge 0 -and $d0 -le 150) "the first banner keeps its place: $d0 pixels differ from it held"
        if ($now) { $now.Dispose() }
        # the second's beginning is a near-bare frame once the first is over
        $minGreen = [int]::MaxValue; $frames = 0
        $t = [Diagnostics.Stopwatch]::StartNew(); $next = 0
        while ($b1 -and $t.ElapsedMilliseconds -lt 9000 -and $minGreen -ge 0.5 * $b1.Hues.Green) {
            if ($t.ElapsedMilliseconds -ge $next) { Write-LiveSnap $ov.Sandbox; $next += 1000 }
            $up = Get-SceneWin $ov 8 -Visible
            if (-not $up) { continue }
            $bm = Save-LiveCapture $up.Hwnd
            try { $g = (Get-SceneHues $bm).Green } finally { $bm.Dispose() }
            $frames++
            if ($g -lt $minGreen) { $minGreen = $g }
        }
        Check $id ($b1 -and $minGreen -lt 0.5 * $b1.Hues.Green) "the second banner begins after the first: a frame of $frames has green $minGreen against $($b1.Hues.Green) held"
        Wait-LiveMs $ov 2300
        $sh2 = Save-SceneShot $ov 8 'banner-second-held' -Visible
        if ($sh1 -and $sh2) {
            $d = Get-LiveDiff $sh1 $sh2
            Check $id ($d.Count -gt 150) "held, it names the second quest: $($d.Count) pixels differ from the first (title region $($d.Box -join ','))"
        } else { Check $id $false 'no banner captures to compare' }
        Check $id (Wait-SceneDone $ov $false 9000) 'and it goes by itself'
        foreach ($s in $sh1, $sh2) { if ($s) { $s.Dispose() } }
        # a fold mid-banner: gone, and not resumed at the unfold
        Set-SceneRows $ov @($rows[2], $rows[3])
        Send-SceneQuestKey $ov $rows[2].key 'key:delete'
        Check $id (Wait-SceneDone $ov $true) 'a third deleted: its banner is up'
        Wait-LiveMs $ov 800
        $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.hud -and -not (Get-SceneWin $ov 8 -Visible)) 'folded to Panel view mid-banner: Character view and the banner are gone'
        $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 3500
        Wait-LiveMs $ov 1500
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.hud -and -not (Get-SceneWin $ov 8 -Visible)) 'back in Character view: the banner is not resumed'
        Hand $id 'a real swipe in Character view (a quest has no swipe now: its delete is the card DELETE key, as here) and how the replacement looks'
    } }

$sc['quest-banners.3'] = @{ What = 'the banner window is click-through (extended style, region, what lies under it) - no click injected'; Run = {
        $id = 'quest-banners.3'
        $sb = New-LiveSandbox 'through'
        $rows = New-QuestRows @('through one', 'through two')
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe
        Enter-SceneCharacter $ov $id
        $hid = Get-SceneWin $ov 8
        Check $id ([bool]$hid) 'the banner window exists (hidden)'
        Send-SceneQuestKey $ov $rows[0].key 'key:delete'
        Check $id (Wait-SceneDone $ov $true) 'the banner is up'
        Wait-LiveMs $ov 1200
        $b = Get-SceneWin $ov 8 -Visible
        $panel = Get-SceneWin $ov 0 -Visible
        $quests = Get-SceneWin $ov 7 -Visible
        $trans = 0x20; $lay = 0x80000
        Check $id ($b -and ($b.ExStyle -band $trans) -ne 0 -and ($b.ExStyle -band $lay) -ne 0) "the banner is WS_EX_TRANSPARENT and WS_EX_LAYERED: $(if ($b) { Format-LiveWindow $b })"
        Check $id ($panel -and ($panel.ExStyle -band $trans) -eq 0) "the stage, which takes clicks, is not: $(if ($panel) { Format-LiveWindow $panel })"
        Check $id ($quests -and ($quests.ExStyle -band $trans) -ne 0) 'the quest window, click-through by the same call, is too'
        $wa = [SceneLive]::WorkArea()
        $px = [Math]::Max(1.0, [double]$b.H / 180.0)
        Check $id ($b -and $b.X -ge $wa[0] -and $b.X -le $wa[0] + 40 * $px -and [Math]::Abs($b.Y - ($wa[1] + [Math]::Round(0.44 * $wa[3]))) -le 3) "it stands at the work area's left edge at 44% of its height: $($b.X),$($b.Y) in work area $($wa -join ',')"
        # what a click at its middle would reach: the window under that point is not the banner
        $mx = $b.X + [int]($b.W / 2); $my = $b.Y + [int]($b.H / 2)
        $top = [SceneLive]::TopAt($mx, $my)
        Check $id ($top -ne $b.Hwnd) "the window under the banner's middle ($mx,$my) is 0x$('{0:x}' -f $top), not the banner 0x$('{0:x}' -f $b.Hwnd)"
        $sh = Save-SceneShot $ov 8 'banner-through' -Visible
        if ($sh) { Check $id (-not (Test-LiveBlank $sh)) 'and it is drawn while it does not take the click'; $sh.Dispose() }
        Hand $id 'a real click delivered through the banner to the window beneath it'
    } }

$sc['quest-banners.4'] = @{ What = 'a chat new to the quest list brings NEW QUEST in the banner window'; Run = {
        $id = 'quest-banners.4'
        $sb = New-LiveSandbox 'begun'
        $rows = New-QuestRows @('begun one', 'begun two')
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe
        Enter-SceneCharacter $ov $id
        Wait-LiveMs $ov 2500
        Check $id (-not (Get-SceneWin $ov 8 -Visible)) 'no banner with the first snapshot s chats (the list s start)'
        $new = New-LiveRow -Title 'a brand new quest' -Status busy -Project 'qnew' -Prompt 'starting' -Extra @{ titled = $true }
        Set-SceneRows $ov @($rows[0], $rows[1], $new)
        Check $id (Wait-SceneDone $ov $true 6000) 'a chat started while Character view is up: the banner window comes'
        Wait-LiveMs $ov 2300
        $b = Get-SceneBanner $ov 'banner-new'
        $g = Get-SceneGoldenHues 'hud-begun'
        Check $id ($b -and -not $b.Blank -and $b.Hues.White -gt 200 -and $b.Hues.Green -lt 60 -and $b.Hues.Coral -lt 100) "NEW QUEST's colours (white title, gold badge, no green or coral): $(Format-SceneHues $b.Hues)"
        Check $id ($g.White -gt 200 -and $g.Green -lt 60) "the golden hud-begun is the same kind: $(Format-SceneHues $g)"
        Check $id (Wait-SceneDone $ov $false 9000) 'and the banner goes by itself'
        Hand $id 'how NEW QUEST looks against the capture (hud-begun-*), by eye'
    } }

$sc['quest-banners.5'] = @{ What = 'a quest deleted in Character view brings QUEST COMPLETE'; Run = {
        $id = 'quest-banners.5'
        $sb = New-LiveSandbox 'complete'
        $rows = New-QuestRows @('complete one', 'complete two')
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe
        Enter-SceneCharacter $ov $id
        $u = Get-LiveUi $ov
        $before = @($u.drawn.quests).Count
        Send-SceneQuestKey $ov $rows[0].key 'key:delete'
        Check $id ((Read-SceneCmd $ov) -match [regex]::Escape("delete $($rows[0].key)")) 'the delete is sent to the host (overlay-cmd)'
        Check $id (Wait-SceneDone $ov $true) 'the banner window comes'
        Wait-LiveMs $ov 2300
        $b = Get-SceneBanner $ov 'banner-complete'
        $g = Get-SceneGoldenHues 'hud-done'
        Check $id ($b -and -not $b.Blank -and $b.Hues.Green -gt 300 -and $b.Hues.Coral -lt 100) "QUEST COMPLETE is the green one: $(Format-SceneHues $b.Hues)"
        Check $id ($g.Green -gt 300 -and $g.Coral -lt 100) "the golden hud-done is green too: $(Format-SceneHues $g)"
        $u = Get-LiveUi $ov
        Check $id (@($u.drawn.quests).Count -eq $before - 1) "the quest is off the list: $before to $(@($u.drawn.quests).Count)"
        Check $id (Wait-SceneDone $ov $false 9000) 'the banner goes by itself'
        Hand $id 'a real swipe past the kill distance (Panel view s row swipe; Character view deletes from the card) and the look against hud-done-*'
    } }

$sc['quest-banners.6'] = @{ What = 'a quest archived from its card s ARCHIVE key brings QUEST FAILED'; Run = {
        $id = 'quest-banners.6'
        $sb = New-LiveSandbox 'failed'
        $rows = New-QuestRows @('failed one', 'failed two')
        Write-LiveSnap $sb -Rows $rows
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe
        Enter-SceneCharacter $ov $id
        Send-SceneQuestKey $ov $rows[0].key 'key:archive'
        Check $id ((Read-SceneCmd $ov) -match [regex]::Escape("archive $($rows[0].key)")) 'the archive is sent to the host (overlay-cmd)'
        Check $id (Wait-SceneDone $ov $true) 'the banner window comes'
        Wait-LiveMs $ov 2300
        $b = Get-SceneBanner $ov 'banner-failed'
        $g = Get-SceneGoldenHues 'hud-failed'
        Check $id ($b -and -not $b.Blank -and $b.Hues.Coral -gt 300 -and $b.Hues.Green -lt 60) "QUEST FAILED is the coral one: $(Format-SceneHues $b.Hues)"
        Check $id ($g.Coral -gt 300 -and $g.Green -lt 60) "the golden hud-failed is coral too: $(Format-SceneHues $g)"
        Check $id (Wait-SceneDone $ov $false 9000) 'the banner goes by itself'
        Hand $id 'the look against hud-failed-*, by eye'
    } }

exit (Invoke-LiveScenarios -Script 'overlay-scene' -Scenarios $sc -Only $Only -List:$List)
