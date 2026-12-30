<#
Stands in for the by-hand panel steps of docs/testing-by-hand.md and
TESTING.md, S23 items 1, 4, 8, 10, 20,
21, 22, 23, 24, 25 (the native panel on Windows), S30 items 6 and 19 (the open
chip's rest, the buttons' rest), S33 items 16, 20 and 21 (Recent, the running
place icons, the left edge), S38 item 6 (a parked job answered in its chat),
S42 item 7 (the settings box at the screen's top and foot), "The tile panel's
swipe to delete" (0.11.48), "Lines in Panel view" and "The row
menu and snooze" (0.12.6). No eyes, mouse or keyboard: the panel
(chatq-overlay.exe) runs cloaked on a sandbox and is driven by its own
CHATQ_PANEL_DRIVE seam (App::drive_line in native/overlay/src/app/pointer.rs)
and its scene seam; what it did is read back from overlay-ui.json (drawn),
overlay-cmd (what the panel sends the host), overlay-state.json, its windows'
rects and styles (EnumWindows, GetWindowLongPtr) and PrintWindow captures.

Run:   pwsh -File tests/live/overlay-panel-b.ps1 [-Only panel-tiles.3] [-List] [-Exe <chatq-overlay.exe>]
       powershell -File tests/live/overlay-panel-b.ps1
The exe is the live target dir's (built first when older than the sources);
-Exe names another. -Only takes an id or a group (panel-tiles).

Two rigs, as overlay-panel-a.ps1 has them. Panel only (the kit's): the panel on
a synthetic overlay.json, no host behind it, so every config line it sends
stays in overlay-cmd. Host rig (Pb* helpers, in this file): the real
`chatq-overlay.exe --host` on a copy of the tool (script + src in
<sandbox>\tool, data in tool\data), CLAUDE_CONFIG_DIR a sandbox, claude, codex,
gh and code stubs; it writes config.json, runs the snooze and archive steps and
lists the tabs and Recent. Nothing outside data/live/overlay-panel-b/ is
written; only the processes this script starts are stopped.

panel-window-styles  S23.1, S23.10   tool-window styles, body takes clicks, foreground unmoved
panel-settings-box   S23.4           the Settings menu: opacity, theme, config.json, focus
panel-lock-hotkey    S23.8           no lock any more; the hotkey hides and shows
panel-swipe-delete   swipe to delete swipe both ways, kill, red block, rows close up
panel-lines-plate    Lines in Panel view / dark look: the card beside the panel
row-menu             0.12.6          swipe open, dots menu, unread, snooze, archive
panel-tiles          S23.20-25, S30.6, S30.19, S33.20
panel-move-placement S33.21          the left edge, the place kept over a restart
recent-list          S33.16          a closed tab heads Recent, Off, 10, cyberdeck -Recent
parked-job-row       S38.6           a job answered in its chat is skipped
settings-box-placement S42.7         the menu at the screen's top and foot

Stays by hand (HAND lines): how it all looks to an eye, a real pointer and a real
click reaching the window beneath, the real hotkey chord, Windows' own light and
dark switch, a real full-screen video or game, a real VS Code tab closing.
Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

if (-not ('PbWin' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PbWin {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, ref RECT r, uint c);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    // the main screen's work area in real pixels (the panel's own), whatever this script's DPI awareness
    public static int[] Work() {
        IntPtr old = IntPtr.Zero;
        try { old = SetThreadDpiAwarenessContext(new IntPtr(-4)); } catch (EntryPointNotFoundException) { }
        RECT r = new RECT(); SystemParametersInfoW(0x30, 0, ref r, 0);
        if (old != IntPtr.Zero) SetThreadDpiAwarenessContext(old);
        return new int[] { r.L, r.T, r.R, r.B };
    }
}
'@
}

$script:Exe = $Exe
$script:PbRoot = Get-LiveRoot
$script:PbRigs = [System.Collections.ArrayList]::new()

# ---- small helpers ----------------------------------------------------------

# Send-LiveDrive, but a read of the drive file the panel is just deleting ("Access is denied" on a
# delete-pending file) is the panel taking it, not a failure
function Send-PbDrive {
    param($Ov, $Line, [int]$SettleMs = 400)
    try { Send-LiveDrive $Ov $Line -SettleMs $SettleMs }
    catch { Start-Sleep -Milliseconds 400; Wait-LiveMs $Ov $SettleMs; -not (Test-Path -LiteralPath $Ov.Drive) }
}

# the foreground after driven pointer lines: it must not be one of the overlay's windows. Whether it is also the very window from
# before is only noted: with other programs running (parallel runs, the person at the PC) the foreground may move without us
function Test-PbForegroundKept {
    param($Ov, $Before, $After)
    $mine = @($Ov.Pid, $Ov.PanelPid) | Where-Object { $_ }
    $owner = Get-LiveWindowPid $After
    $ours = [bool]($mine -contains $owner)
    $same = ($After -eq $Before)
    [pscustomobject]@{ Ok = (-not $ours); Text = "foreground 0x$('{0:x}' -f $After) (pid $owner)$(if ($same) { ', the one from before' } else { ", not the one from before (0x$('{0:x}' -f $Before)): another program moved it, none of the overlay's windows has it" }), not the overlay's" }
}

function Get-PbCmd([object]$Ov) { Read-LiveFile (Join-Path $Ov.Data 'overlay-cmd') }
function Test-PbCmd([object]$Ov, [string]$Regex) { [regex]::IsMatch((Get-PbCmd $Ov), $Regex) }

# polls { } until true (the snapshot kept fresh for a panel-only overlay unless -NoSnap); $true or $false
function Wait-PbFor {
    param($Ov, [scriptblock]$Cond, [int]$Timeout = 8000, [switch]$NoSnap)
    # the names are odd on purpose: the { } sees this function's variables first, so a plain $t or $ok of the caller's would be shadowed
    $pbWatch = [Diagnostics.Stopwatch]::StartNew()
    $pbNext = 0
    while ($true) {
        $pbGot = $false
        try { $pbGot = [bool](& $Cond) } catch { $pbGot = $false }
        if ($pbGot) { return $true }
        if ($pbWatch.ElapsedMilliseconds -ge $Timeout) { return $false }
        if (-not $NoSnap -and $pbWatch.ElapsedMilliseconds -ge $pbNext) { Write-LiveSnap $Ov.Sandbox; $pbNext += 1000 }
        Start-Sleep -Milliseconds 100
    }
}

# the window of drawn.pos[i] (0 panel, 1 edges, 2 bar, 3 chip, 4 card, 11 aside, 12 notes, 13.. menu levels)
function Get-PbWin {
    param($Ov, [int]$Index = 0, [switch]$Visible, $Pid1)
    $u = Get-LiveUi $Ov
    if (-not $u -or -not $u.drawn) { return $null }
    $at = @($u.drawn.pos[$Index])
    # a host rig's windows are the panel child's, not the host's
    $p = if ($Pid1) { [pscustomobject]@{ Pid = $Pid1 } } elseif ($Ov.PanelPid) { [pscustomobject]@{ Pid = $Ov.PanelPid } } else { $Ov }
    $w = @(Get-LiveWindows $p -Visible:$Visible | Where-Object { $_.X -eq $at[0] -and $_.Y -eq $at[1] } | Sort-Object { $_.W * $_.H } -Descending)
    if ($w.Count) { $w[0] } else { $null }
}

# whether the overlay says its window i is up (drawn.visible: 0 panel, 1 edges, 2 bar, 3 chip, 4 card ...)
function Test-PbEdges { param($Ov) $u = Get-LiveUi $Ov; [bool]($u -and $u.drawn -and $u.drawn.edges) }
function Test-PbUp { param($Ov, [int]$Index) $u = Get-LiveUi $Ov; [bool]($u -and $u.drawn -and @($u.drawn.visible)[$Index]) }

function Get-PbState([object]$Ov) {
    $f = Join-Path $Ov.Data 'overlay-state.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

# a panel-only overlay on a fresh sandbox, Panel view (disguise) unless told else
function Start-PbPanel {
    param([string]$Name, $Rows, $Recent, $Events, [hashtable]$Config, [hashtable]$Ui, [hashtable]$Header, [hashtable]$State, [hashtable]$Env, [switch]$SceneSeam)
    $sb = New-LiveSandbox $Name
    if (-not $Rows) { $Rows = @((New-LiveRow -Title 'alpha idle' -Status idle -Project 'alpha'), (New-LiveRow -Title 'beta busy' -Status busy -Project 'beta'), (New-LiveRow -Title 'gamma idle' -Status idle -Project 'gamma')) }
    $w = @{ Rows = $Rows }
    if ($Recent) { $w.Recent = $Recent }
    if ($Events) { $w.Events = $Events }
    if ($Config) { $w.Config = $Config }
    if ($Ui) { $w.Ui = $Ui }
    if ($Header) { $w.Header = $Header }
    Write-LiveSnap $sb @w
    if (-not $State) { $State = @{ disguise = $true } }
    Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State $State -Env $Env -SceneSeam:$SceneSeam
}

# the overlay's windows with what Windows says of them: style bits, and whether the shell would list them
function Get-PbShell {
    param($W)
    $ex = [int64]$W.ExStyle
    $tool = [bool]($ex -band 0x80); $app = [bool]($ex -band 0x40000)
    [pscustomobject]@{ Tool = $tool; App = $app; NoActivate = [bool]($ex -band 0x08000000); Topmost = [bool]($ex -band 0x8)
        Transparent = [bool]($ex -band 0x20); Layered = [bool]($ex -band 0x80000)
        # a shown window with no owner gets a taskbar button and an Alt+Tab entry unless it is a tool window, an APPWINDOW overrides
        Listed = ($W.Visible -and ((-not $tool) -or $app)) }
}

# ---- scenarios --------------------------------------------------------------

$sc = [ordered]@{}

# S23.1, S23.10: the windows' styles
$sc['panel-window-styles.1'] = @{ What = 'S23.1/10: every window of the panel is a no-activate tool window (no Alt+Tab, no taskbar), the body takes clicks (no lock), driven clicks leave the foreground alone'; Run = {
        $id = 'panel-window-styles.1'
        $fg0 = Get-LiveForeground
        $rows = @((New-LiveRow -Title 'styles idle' -Status idle -Project 'sty1'), (New-LiveRow -Title 'styles busy' -Status busy -Project 'sty2'), (New-LiveRow -Title 'styles wait' -Status waiting -Project 'sty3'))
        $ov = Start-PbPanel 'styles' -Rows $rows
        foreach ($view in 'panel', 'character') {
            if ($view -eq 'character') {
                $null = Send-PbDrive $ov 'menu character-view' -SettleMs 3000
                $null = Send-PbDrive $ov 'hover hud' -SettleMs 1200
            }
            $all = @(Get-LiveWindows $ov -All)
            $mine = @($all | Where-Object { $_.Title -eq 'chatq-overlay' })
            $bad = @($mine | Where-Object { $s = Get-PbShell $_; -not ($s.Tool -and -not $s.App -and $s.NoActivate -and $s.Topmost) })
            Check $id ($mine.Count -ge 10 -and $bad.Count -eq 0) "$view view: all $($mine.Count) panel windows (shown or waiting off screen), each topmost + no-activate + tool window, none an APPWINDOW$(if ($bad) { ' - off: ' + (($bad | ForEach-Object { Format-LiveWindow $_ }) -join ' | ') })"
            $listed = @($all | Where-Object { (Get-PbShell $_).Listed })
            Check $id ($listed.Count -eq 0) "$view view: no window of the overlay's $($all.Count) (the winit helper included) would show on the taskbar or in Alt+Tab$(if ($listed) { ' - ' + (($listed | ForEach-Object { Format-LiveWindow $_ }) -join ' | ') })"
            $st = Get-PbWin $ov 0 -Visible
            $s = if ($st) { Get-PbShell $st } else { $null }
            Check $id ($s -and -not $s.Transparent) "$view view: the stage is not WS_EX_TRANSPARENT - no lock to click through (0x$('{0:x}' -f $st.ExStyle))"
        }
        $null = Send-PbDrive $ov 'menu panel-view' -SettleMs 3000
        # driven presses on rows, the bar and the gear: the foreground stays where it was and is not ours
        $key = $rows[0].key
        $lines = @("hover $key", 'hover -', "row-press $key", 'row-release', 'hover bar', 'click gear', 'menu-close', 'click fold', 'click fold', 'hover -')
        foreach ($l in $lines) { $null = Send-PbDrive $ov $l -SettleMs 700 }
        $fg = Get-LiveForeground
        $fk = Test-PbForegroundKept $ov $fg0 $fg
        Check $id $fk.Ok "after $($lines.Count) driven pointer lines on rows, the bar, the gear and the fold: $($fk.Text)"
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.shown -and -not $u.drawn.collapsed) 'the panel is up and unfolded after the fold twice'
        Hand $id 'S23.1 by hand: the lock this step describes (rows click through while locked, only the bar takes clicks) no longer exists in the native panel (App::read_place drops the old locked keys): the body takes every click, as S58.4 and panel-a assert. What stays by hand: a real click on a row landing in the panel and not beneath it, and typing staying in the window you were in'
        Hand $id 'S23.10 by hand: look at Alt+Tab and the taskbar once; the style bits asserted above are what Windows decides it by'
        $null = Stop-LiveOverlay $ov } }

# ---- the host rig ------------------------------------------------------------

# A real host (chatq-overlay.exe --host <data>) on a copy of the tool, cloaked,
# on a sandbox Claude home, every outside program a stub.
function New-PbRig {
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
    Copy-Item -LiteralPath (Join-Path $script:PbRoot 'Chat-Session-Agent-Mk5.ps1') -Destination $tool
    Copy-Item -Recurse -LiteralPath (Join-Path $script:PbRoot 'src') -Destination $tool
    . (Join-Path $PSScriptRoot 'rig-exe.ps1')
    Copy-RigExe -Repo $script:PbRoot -Tool $tool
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
        CHATQ_CLAUDE = (Join-Path $script:PbRoot 'tests\fake-claude.cmd'); CHATQ_CODEX = (Join-Path $script:PbRoot 'tests\fake-claude.cmd')
        CHATQ_PANEL_DRIVE = (Join-Path $data 'drive')
    }
    $rig = [pscustomobject]@{ Name = $Name; Sb = $sb; Root = $root; Tool = $tool; Data = $data; Bin = $bin; Work = $work; Claude = $sb.Claude
        Env = $env1; CodeCalls = $calls; Host = $null; Ov = $null; Procs = [System.Collections.ArrayList]::new() }
    $null = $script:PbRigs.Add($rig)
    $rig
}

function Get-PbKids([int]$ParentId) {
    @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$ParentId" -ErrorAction SilentlyContinue)
}

# the host started, the panel it spawned drawn; the handle is the kit's, for the host (PanelPid is the panel's own)
function Start-PbHost {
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
        $kid = @(Get-PbKids $p.Id | Where-Object { $_.Name -like 'chatq-overlay*' }) | Select-Object -First 1
        if ($kid) { $ov.PanelPid = [int]$kid.ProcessId }
        $u = Get-LiveUi $ov
        if ($u -and $u.drawn -and $ov.PanelPid) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $ov.PanelPid) { throw "no panel child of the host in 45 s; $data\logs" }
    Start-Sleep -Milliseconds 1500
    $ov
}

function Add-PbHostCmd($Rig, [string]$Verb) {
    $stamp = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffffZ')
    [IO.File]::AppendAllText((Join-Path $Rig.Data 'overlay-cmd'), "$stamp $Verb`n")
}

function Stop-PbHost {
    param($Rig)
    $p = $Rig.Host
    if ($p -and -not $p.HasExited) {
        Add-PbHostCmd $Rig 'stop'
        if (-not $p.WaitForExit(10000)) { try { $p.Kill() } catch {} }
    }
    if ($p) { foreach ($k in @(Get-PbKids $p.Id)) { try { Stop-Process -Id $k.ProcessId -Force -ErrorAction Stop } catch {} } }
    if ($Rig.Ov -and $Rig.Ov.PanelPid) { try { Stop-Process -Id $Rig.Ov.PanelPid -Force -ErrorAction Stop } catch {} }
    $Rig.Host = $null
}

function Remove-PbRig {
    param($Rig)
    Stop-PbHost $Rig
    foreach ($q in @($Rig.Procs)) { try { if (-not $q.HasExited) { $q.Kill() } } catch {} }
    $Rig.Procs.Clear()
}

function Stop-PbAll { foreach ($r in @($script:PbRigs)) { try { Remove-PbRig $r } catch {} }; $script:PbRigs.Clear() }

function Get-PbSnap($Rig) {
    $f = Join-Path $Rig.Data 'overlay.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

function Get-PbConfig($Rig) {
    $f = Join-Path $Rig.Data 'config.json'
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

# one Claude transcript in the rig's home, as Claude Code writes it
function New-PbChat {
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
    [pscustomobject]@{ Id = $id; Key = "s:$id"; Path = $path; Cwd = $cwd; Title = $Title; Dir = $pd }
}

# a ping.exe copy under a name, kept alive: the stand-in for a VS Code window's host (open-tabs/<pid>.json names it)
function Start-PbFakeProc {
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
function Write-PbTabs {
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

# a chat's row in the host's snapshot: @{ List; Row; Index }, or $null
function Get-PbRow {
    param($Rig, [string]$SessionId)
    $s = Get-PbSnap $Rig
    if (-not $s) { return $null }
    foreach ($l in 'rows', 'recent', 'recentMore') {
        $i = 0
        foreach ($r in @($s.$l)) { if ($r -and [string]$r.sessionId -eq $SessionId) { return [pscustomobject]@{ List = $l; Row = $r; Index = $i } }; $i++ }
    }
    $null
}

# the tool's PowerShell run on the rig (a child of this script, the rig's env), output returned
function Invoke-PbPs {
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

# S23.4: the settings picks, by the panel's drive (the menu no longer holds them: prefs::drive_pick)
$sc['panel-settings-box.1'] = @{ What = 'S23.4: the gear opens the menu; opacity and theme picks reach config.json and redraw, System follows Windows read-only, the foreground stays put'; Run = {
        $id = 'panel-settings-box.1'
        $rig = New-PbRig 'settings' @{ recent = 3; theme = 'dark'; opacity = 1.0 }
        $null = New-PbChat $rig 'settings chat' 'setproj' 40
        $ov = Start-PbHost $rig @{ disguise = $true }
        $null = Wait-PbFor $ov { [int](Get-LiveUi $ov).drawn.recent -ge 1 } 30000 -NoSnap
        $fg0 = Get-LiveForeground
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.theme -eq 'dark' -and [double]$u.drawn.opacity -eq 1.0) "start from config.json: theme $($u.drawn.theme), look $($u.drawn.look), opacity $($u.drawn.opacity)"
        $null = Send-PbDrive $ov 'click gear' -SettleMs 500
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.menu.open) 'the gear opens the menu'
        # the keys: down to the Skin head, right opens its submenu; esc, and on down to the Settings item
        $n = 0
        while ($u.drawn.menu.open -and @($u.drawn.menu.lit)[0] -ne 'skin' -and $n -lt 14) { $null = Send-PbDrive $ov 'menu-key down' -SettleMs 200; $u = Get-LiveUi $ov; $n++ }
        $null = Send-PbDrive $ov 'menu-key right' -SettleMs 500
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.menu.sub -and @($u.drawn.menu.lit)[1] -eq 'skin-pack') "the menu holds the Skin submenu (lit $(@($u.drawn.menu.lit) -join '/'), sub $($u.drawn.menu.sub))"
        $null = Send-PbDrive $ov 'menu-key esc' -SettleMs 300
        $u = Get-LiveUi $ov
        $n = 0
        while ($u.drawn.menu.open -and @($u.drawn.menu.lit)[0] -ne 'settings' -and $n -lt 14) { $null = Send-PbDrive $ov 'menu-key down' -SettleMs 200; $u = Get-LiveUi $ov; $n++ }
        Check $id (@($u.drawn.menu.lit)[0] -eq 'settings' -and -not $u.drawn.menu.sub) "and the Settings item, with no submenu (lit $(@($u.drawn.menu.lit) -join '/'))"
        $null = Send-PbDrive $ov 'menu-close' -SettleMs 300
        # opacity: the pick is drawn at once and config.json has it a moment later
        $null = Send-PbDrive $ov 'menu opacity:50' -SettleMs 300
        $u = Get-LiveUi $ov
        Check $id ([double]$u.drawn.opacity -eq 0.5) "menu opacity:50: drawn at once, drawn.opacity $($u.drawn.opacity)"
        $ok = Wait-PbFor $ov { [double](Get-PbConfig $rig).overlay.opacity -eq 0.5 } 8000 -NoSnap
        Check $id $ok "config.json has opacity $((Get-PbConfig $rig).overlay.opacity) a moment after the pick"
        # the panel sends a pick only when the host's snapshot says something else: let the host's say 0.5
        $null = Wait-PbFor $ov { [double](Get-PbSnap $rig).config.opacity -eq 0.5 } 20000 -NoSnap
        $null = Wait-LiveMs $ov 3000
        $null = Send-PbDrive $ov 'menu opacity:100' -SettleMs 300
        $ok = Wait-PbFor $ov { [double](Get-PbConfig $rig).overlay.opacity -eq 1.0 } 8000 -NoSnap
        Check $id $ok "and back to 100: config.json opacity $((Get-PbConfig $rig).overlay.opacity)"
        $null = Wait-PbFor $ov { [double](Get-LiveUi $ov).drawn.opacity -eq 1.0 } 15000 -NoSnap
        # themes: each pick redraws the panel and is kept
        $st = Get-PbWin $ov 0 -Visible
        $shots = @{}
        $shots['dark'] = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'theme-dark.png')
        foreach ($t in 'light', 'dark', 'system') {
            $null = Send-PbDrive $ov "menu theme:$t" -SettleMs 400
            $ok = Wait-PbFor $ov { [string](Get-PbConfig $rig).overlay.theme -eq $t } 8000 -NoSnap
            $ok2 = Wait-PbFor $ov { [string](Get-LiveUi $ov).drawn.theme -eq $t } 15000 -NoSnap
            $null = Wait-LiveMs $ov 800
            $u = Get-LiveUi $ov
            Check $id ($ok -and $ok2) "menu theme:$t - config.json theme $((Get-PbConfig $rig).overlay.theme), drawn.theme $($u.drawn.theme), look $($u.drawn.look)"
            $st = Get-PbWin $ov 0 -Visible
            if ($st -and $t -ne 'dark') { $shots[$t] = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots "theme-$t.png") }
            if ($t -eq 'light') {
                Check $id ($u.drawn.look -match 'light') "Light: the look is a light one ($($u.drawn.look))"
                Check $id (Test-LiveDiffers $shots['dark'] $shots['light']) 'the Light capture differs from the Dark one'
            }
            if ($t -eq 'system') {
                # read only: Windows' own switch is never flipped here
                $reg = $null
                try { $reg = (Get-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name AppsUseLightTheme -ErrorAction Stop).AppsUseLightTheme } catch {}
                $want = if ($null -ne $reg -and [int]$reg -eq 0) { 'dark' } else { 'light' }
                Check $id ($u.drawn.look -match $want) "System follows Windows (AppsUseLightTheme $reg): look $($u.drawn.look), wanted a $want one"
            }
        }
        foreach ($k in $shots.Keys) { $shots[$k].Dispose() }
        $fg = Get-LiveForeground
        $fk = Test-PbForegroundKept $ov $fg0 $fg
        Check $id $fk.Ok "the menu and its picks left the foreground alone: $($fk.Text)"
        Hand $id 'S23.4 by hand: a real click on an opacity step and a theme in the Settings window, and System following a real Windows light/dark switch within 5 s (flipping the user''s registry is not done here: only the current value is read and compared)'
        Hand $id 'S23.4 by hand: typing in the other window while the menu is up (the foreground check above is what stands in)'
        Remove-PbRig $rig } }

# S23.8: the hotkey (no lock in the native panel)
$sc['panel-lock-hotkey.1'] = @{ What = 'S23.8: no lock any more - the hotkey hides and shows the panel, the queue and view chords reach their verbs, a bar drag and a tile pull both move it'; Run = {
        $id = 'panel-lock-hotkey.1'
        $rows = @((New-LiveRow -Title 'hot one' -Status idle -Project 'hot1'), (New-LiveRow -Title 'hot two' -Status busy -Project 'hot2'))
        $ov = Start-PbPanel 'hotkey' -Rows $rows
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.shown -and -not $u.drawn.hidden) 'the panel is shown at the start'
        $s = Get-PbState $ov
        Check $id ($null -eq $s -or ($s.PSObject.Properties.Name -notcontains 'locked' -and $s.PSObject.Properties.Name -notcontains 'unlocked')) "overlay-state.json has no lock key: $(if ($s) { ($s.PSObject.Properties.Name) -join ',' } else { '(none yet)' })"
        $from = @($u.drawn.pos[0])
        $null = Send-PbDrive $ov 'hotkey' -SettleMs 700
        $u = Get-LiveUi $ov
        $s = Get-PbState $ov
        $w = Get-PbWin $ov 0 -Visible
        Check $id ([bool]$u.drawn.hidden -and -not $u.drawn.shown -and -not $w -and $s.hidden -eq $true) "the hotkey hides it: drawn.hidden $($u.drawn.hidden), no stage window, overlay-state.json hidden $($s.hidden)"
        $null = Send-PbDrive $ov 'hotkey' -SettleMs 900
        $u = Get-LiveUi $ov
        $w = Get-PbWin $ov 0 -Visible
        Check $id ([bool]$u.drawn.shown -and -not $u.drawn.hidden -and $w -and @($u.drawn.pos[0])[0] -eq $from[0] -and @($u.drawn.pos[0])[1] -eq $from[1]) "the hotkey again shows it, where it was ($($from -join ','))"
        # no unlock needed: a bar drag moves it, and a tile pulled up or down moves it too (press elsewhere does nothing)
        $null = Send-PbDrive $ov 'move 25 15' -SettleMs 800
        $u = Get-LiveUi $ov
        $to = @($u.drawn.pos[0])
        Check $id ($to[0] -eq $from[0] + 25 -and $to[1] -eq $from[1] + 15) "a drag of the bar with no unlock step: $($from -join ',') -> $($to -join ',')"
        $key = $rows[0].key
        $null = Send-PbDrive $ov "row-press $key" -SettleMs 150
        $null = Send-PbDrive $ov "row-move $key 0 60" -SettleMs 300
        $null = Send-PbDrive $ov 'row-release' -SettleMs 700
        $u = Get-LiveUi $ov
        $b = @($u.drawn.pos[0])
        Check $id ($b[1] -ne $to[1] -and -not (Test-PbCmd $ov '(?m) delete ')) "a tile pulled down moves the panel: y $($to[1]) -> $($b[1]) and no delete was sent"
        # the other chords
        $null = Send-PbDrive $ov 'hotkey console' -SettleMs 500
        Check $id (Test-PbCmd $ov '(?m) queue-show$') "the console chord opens the queue, sent as queue-show: $((Get-PbCmd $ov) -replace '\s+', ' ')"
        $hud0 = [bool](Get-LiveUi $ov).drawn.hud
        $null = Send-PbDrive $ov 'hotkey disguise' -SettleMs 3000
        $hud1 = [bool](Get-LiveUi $ov).drawn.hud
        $null = Send-PbDrive $ov 'hotkey disguise' -SettleMs 3000
        $hud2 = [bool](Get-LiveUi $ov).drawn.hud
        Check $id ($hud1 -ne $hud0 -and $hud2 -eq $hud0) "the view chord flips Panel and Character view and back: hud $hud0 -> $hud1 -> $hud2"
        Hand $id 'S23.8 by hand: the lock and its two-minute re-lock are gone (App::read_place drops the old locked keys), so unlock-drag-lock and the auto re-lock have nothing to do; what is left by hand is the real chord Ctrl+Alt+Shift+O reaching the window (this run has no tray, so no RegisterHotKey: the drive line is what App::tray does with WM_HOTKEY; parse_hotkey is in the overlay-config vector)'
        $null = Stop-LiveOverlay $ov } }

# the swipe to delete (0.11.48), on the panel alone: what is sent, what stays
$sc['panel-swipe-delete.1'] = @{ What = 'swipe to delete: both ways, short springs back, past the kill stays open, the red block sends delete and the rows close up, a busy row is refused, a press elsewhere shuts it, a vertical pull moves the panel'; Run = {
        $id = 'panel-swipe-delete.1'
        $rows = @((New-LiveRow -Title 'swipe idle one' -Status idle -Project 'sw1'), (New-LiveRow -Title 'swipe idle two' -Status idle -Project 'sw2'), (New-LiveRow -Title 'swipe busy' -Status busy -Project 'sw3' -Prompt 'working'), (New-LiveRow -Title 'swipe idle three' -Status idle -Project 'sw4'))
        $recent = @((New-LiveRow -Title 'recent line' -Status idle -Project 'rc1' -Kind recent))
        $ov = Start-PbPanel 'swipe' -Rows $rows -Recent $recent
        $k1 = $rows[0].key; $k2 = $rows[1].key; $kb = $rows[2].key; $k4 = $rows[3].key; $kr = $recent[0].key
        $swipe = { param($k, $dx) $null = Send-PbDrive $ov "row-press $k" -SettleMs 150; $null = Send-PbDrive $ov "row-move $k $dx 0" -SettleMs 300; $null = Send-PbDrive $ov 'row-release' -SettleMs 700 }
        $u = Get-LiveUi $ov
        Check $id (@($u.drawn.items) -contains $k1 -and @($u.drawn.items) -contains $kr) "the tiles and the Recent line are drawn: $(@($u.drawn.items).Count) items"
        # short of the kill distance: springs back, nothing is open, nothing sent
        & $swipe $k1 15
        $null = Send-PbDrive $ov 'bin-click' -SettleMs 300
        Check $id (-not (Test-PbCmd $ov '(?m) delete ') -and @((Get-LiveUi $ov).drawn.items) -contains $k1) 'a short pull springs back: the red block is not there to click, nothing was sent, the row stays'
        # past it, to the right: stays open, its grey block opens the menu
        & $swipe $k1 120
        $null = Send-PbDrive $ov 'more-click' -SettleMs 400
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.menu.open -and $u.drawn.menu.row -eq $k1) "swiped right past the kill: it stays open, the grey block opens the row's menu (menu.row $($u.drawn.menu.row))"
        $null = Send-PbDrive $ov 'menu-close' -SettleMs 700
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.menu.open -and -not (Test-PbCmd $ov '(?m) delete ')) 'its menu shut: the row springs back, nothing sent'
        # and to the left
        & $swipe $k2 -120
        $null = Send-PbDrive $ov 'more-click' -SettleMs 400
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.menu.open -and $u.drawn.menu.row -eq $k2) "swiped left past the kill: open too (menu.row $($u.drawn.menu.row))"
        $null = Send-PbDrive $ov 'menu-close' -SettleMs 700
        # a press on another row shuts the open one (no click on a block, no delete)
        & $swipe $k1 120
        $null = Send-PbDrive $ov "row-press $k4" -SettleMs 150
        $null = Send-PbDrive $ov 'row-release' -SettleMs 700
        $null = Send-PbDrive $ov 'bin-click' -SettleMs 300
        Check $id (-not (Test-PbCmd $ov '(?m) delete ')) 'a press elsewhere springs the open row back: the red block is gone, nothing sent'
        # a working chat: the bin is locked, IN USE is said, the row stays
        & $swipe $kb 120
        $null = Send-PbDrive $ov 'bin-click' -SettleMs 500
        $u = Get-LiveUi $ov
        Check $id (-not (Test-PbCmd $ov '(?m) delete ') -and [string]$u.drawn.said -match 'in use' -and @($u.drawn.items) -contains $kb) "a working chat: bin-click is refused, the panel says '$($u.drawn.said)', the row stays"
        $null = Send-PbDrive $ov 'menu-close' -SettleMs 300
        $null = Send-PbDrive $ov "row-press $k4" -SettleMs 150
        $null = Send-PbDrive $ov 'row-release' -SettleMs 700
        # the red block on an idle tile: delete sent, the row goes and the rows close up
        $st0 = Get-PbWin $ov 0 -Visible
        $n0 = @((Get-LiveUi $ov).drawn.items).Count
        & $swipe $k2 -120
        $null = Send-PbDrive $ov 'bin-click' -SettleMs 300
        $ok = Wait-PbFor $ov { $x = Get-LiveUi $ov; @($x.drawn.items) -notcontains $k2 } 6000
        Check $id ($ok -and (Test-PbCmd $ov "(?m) delete $([regex]::Escape($k2))$")) "the red block: 'delete $k2' sent, the row left the list"
        $null = Wait-LiveMs $ov 1200
        $st1 = Get-PbWin $ov 0 -Visible
        $u = Get-LiveUi $ov
        Check $id (@($u.drawn.items).Count -lt $n0 -and $st1.H -lt $st0.H) "the rows closed up: $n0 -> $(@($u.drawn.items).Count) items, the stage $($st0.H) -> $($st1.H) px high"
        # a Recent line goes the same way
        & $swipe $kr 120
        $null = Send-PbDrive $ov 'bin-click' -SettleMs 300
        $ok = Wait-PbFor $ov { @((Get-LiveUi $ov).drawn.items) -notcontains $kr } 6000
        Check $id ($ok -and (Test-PbCmd $ov "(?m) delete $([regex]::Escape($kr))$")) "a Recent line swiped and its red block: 'delete $kr' sent"
        # up or down drags the panel, never deletes
        $before = @((Get-LiveUi $ov).drawn.pos[0])
        $null = Send-PbDrive $ov "row-press $k4" -SettleMs 150
        $null = Send-PbDrive $ov "row-move $k4 0 70" -SettleMs 300
        $null = Send-PbDrive $ov 'row-release' -SettleMs 800
        $after = @((Get-LiveUi $ov).drawn.pos[0])
        Check $id ($after[1] -ne $before[1] -and -not (Test-PbCmd $ov "(?m) delete $([regex]::Escape($k4))$")) "a vertical pull moves the panel ($($before -join ',') -> $($after -join ',')) and deletes nothing"
        Hand $id 'swipe by hand: with Windows'' Animation effects off the same ends happen without the slide (App.motion; the drive runs with them as this PC has them), the real VS Code tab closing on a delete (extension-check.js closeTabs and tests/live/overlay-panel-a.ps1 delete-chip.1 cover the host and the file), the faint bin on a working chat (golden panel-swipe-refused), Esc springing an open row back (a real key), and the feel of the drag'
        $null = Stop-LiveOverlay $ov } }

# Lines in Panel view: the card beside the panel
$sc['panel-lines-plate.1'] = @{ What = 'Lines in Panel view: off by default (no card), on gives the card beside the panel, the menu item toggles it, the tiles never leave, folded too'; Run = {
        $id = 'panel-lines-plate.1'
        $rows = @((New-LiveRow -Title 'plate one' -Status busy -Project 'pl1' -Prompt 'working'), (New-LiveRow -Title 'plate two' -Status idle -Project 'pl2'))
        $ov = Start-PbPanel 'plate' -Rows $rows -SceneSeam
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.hud -and -not $u.drawn.aside.shown) "Panel view, panelLines unset: no card ($($u.drawn.aside.shown))"
        # the tiles alone: a notice in the notes' strip is an item too
        $tiles = { param($u) @($u.drawn.items | Where-Object { $_ -in $rows.key }).Count }
        $items0 = & $tiles $u
        $null = Send-LiveScene $ov 'fire done' -SettleMs 1500
        $null = Wait-LiveMs $ov 2500
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.aside.shown) 'a line said with the setting off draws no card: only the notice in the notes'' strip above the panel'
        # on: the host's snapshot carries the setting
        Write-LiveSnap $ov.Sandbox -Config @{ panelLines = 'on' }
        $null = Wait-LiveMs $ov 1500
        $null = Send-LiveScene $ov 'fire done' -SettleMs 300
        $u = Wait-LiveUi $ov { param($u) $u.drawn.aside.shown } -Timeout 6000
        Check $id ([bool]$u) "panelLines on: the card is up with '$($u.drawn.aside.text)'"
        $a = @($u.drawn.aside.rect); $p = Get-PbWin $ov 0 -Visible
        $beside = $p -and (($a[0] + $a[2] -le $p.X + 2) -or ($a[0] -ge $p.X + $p.W - 2)) -and -not ($a[1] + $a[3] -lt $p.Y -or $a[1] -gt $p.Y + $p.H)
        Check $id ([bool]$beside) "the card (rect $($a -join ',')) stands beside the panel ($(if ($p) { Format-LiveWindow $p }))"
        Check $id ($items0 -eq 2 -and (& $tiles $u) -eq $items0) "the tiles never left: $(& $tiles $u), as before"
        Wait-LiveMs $ov 1200 | Out-Null
        $sh = $null
        $cw = Get-PbWin $ov 11 -Visible
        if ($cw) { $sh = Save-LiveCapture $cw.Hwnd (Join-Path $ov.Sandbox.Shots 'plate-card.png'); Check $id (-not (Test-LiveBlank $sh)) "the card's capture is drawn ($($cw.W)x$($cw.H))"; $sh.Dispose() } else { Check $id $false 'no card window to capture' }
        # the menu item turns it off (the verb to the host), the snapshot with it off takes the card away
        $null = Send-PbDrive $ov 'menu lines' -SettleMs 500
        Check $id (Test-PbCmd $ov '(?m) config panelLines off$') "the Settings item sends 'config panelLines off' while it is on: $((Get-PbCmd $ov) -replace '\s+', ' ')"
        Write-LiveSnap $ov.Sandbox -Config @{ panelLines = 'off' }
        $gone = Wait-PbFor $ov { -not (Get-LiveUi $ov).drawn.aside.shown } 45000
        $u = Get-LiveUi $ov
        Check $id ($gone -and (& $tiles $u) -eq $items0) "off again: the card is gone ($gone, aside $(ConvertTo-Json $u.drawn.aside -Compress)), the tiles stay ($(& $tiles $u) of $items0)"
        # folded: the strip's line is a card too
        Write-LiveSnap $ov.Sandbox -Config @{ panelLines = 'on' }
        $null = Send-PbDrive $ov 'click fold' -SettleMs 900
        $null = Wait-PbFor $ov { (Get-LiveUi $ov).drawn.collapsed } 15000
        $null = Send-LiveScene $ov 'fire crash' -SettleMs 300
        # the crash's line, not one still up from before it
        $u = Wait-LiveUi $ov { param($u) $u.drawn.aside.shown -and $u.drawn.aside.warn } -Timeout 15000
        if (-not $u) { $u = Get-LiveUi $ov }
        Check $id ($u -and $u.drawn.collapsed -and $u.drawn.aside.warn) "folded with a P1 said: the card is up and a warning ('$($u.drawn.aside.text)', warn $($u.drawn.aside.warn))"
        Hand $id 'lines plate by hand: a real pointer on the card''s own window and a real drag from it (the drive''s aside-click and hover aside reach the same hit, panel-lines-plate.2 covers them; the logic is the cargo tests a_click_on_the_card_puts_the_line_away and the_drive_clicks_and_hovers_the_card, app.rs). How it looks (the panel''s frame, the words only, no voice name; the frame amber for a warning) is the goldens aside-dark, aside-light-warn and aside-dots-dark, which overlay-scene.ps1 goldens.1 compares and prints'
        $null = Stop-LiveOverlay $ov } }

# a copy of the default skin (id plateturns) whose done line is three turns and whose poke line is one: the card's turns and its read time
function New-PbTurnPack {
    param($Sb)
    $dst = Join-Path $Sb.Data 'skins\plateturns'
    New-Item -ItemType Directory -Force $dst | Out-Null
    Copy-Item -Recurse -Force -Path (Join-Path $script:PbRoot 'skins\default\*') -Destination $dst
    $enc = New-Object System.Text.UTF8Encoding($false)
    $lines = Join-Path $dst 'lines.json'
    $t = [IO.File]::ReadAllText($lines, $enc)
    foreach ($want in '"{chat} finished."', '{waiting} chats are waiting.') { if ($t.IndexOf($want) -lt 0) { throw "the default skin no longer has the line $want" } }
    # the pools' other lines go: which one is drawn is chance
    $t = [regex]::Replace($t, '"\{chat\} finished\."[^\]]*', '"Turn one.\nTurn two.\nTurn three."')
    $t = [regex]::Replace($t, '"\{waiting\} chats are waiting\."[^\]]*', '"Only turn."')
    [IO.File]::WriteAllText($lines, $t, $enc)
    $skin = Join-Path $dst 'skin.json'
    $s = [IO.File]::ReadAllText($skin, $enc)
    $s = $s.Replace('"id": "default"', '"id": "plateturns"').Replace('"name": "Sparky"', '"name": "Plate turns"')
    [IO.File]::WriteAllText($skin, $s, $enc)
}

# the panel window's height, or -1 with no panel window
function Get-PbPanelH { param($Ov) $w = Get-PbWin $Ov 0 -Visible; if ($w) { [int]$w.H } else { -1 } }

# where the side card stands against the panel (drawn.aside.rect, the ui's rect): its side, the gap in pixels and in the card's own units (its width over 300), the bottoms' difference
function Get-PbAsideGeo {
    param($U)
    $p = @($U.rect); $a = @($U.drawn.aside.rect)
    $sc = if ($a[2] -gt 0) { $a[2] / 300.0 } else { 1.0 }
    $left = ($a[0] + $a[2]) -le ($p[0] + 2)
    $gap = if ($left) { $p[0] - ($a[0] + $a[2]) } else { $a[0] - ($p[0] + $p[2]) }
    [pscustomobject]@{ Side = $(if ($left) { 'left' } else { 'right' }); Gap = $gap; Units = [math]::Round($gap / $sc, 1); Bottom = (($p[1] + $p[3]) - ($a[1] + $a[3])); Top = $a[1] }
}

# the card driven: its click, the pointer on it, a drag of the panel, the panel's height, the line running out
$sc['panel-lines-plate.2'] = @{ What = 'Lines card driven: a click shows the next turn and the last puts the line away (the notes'' line stays gone), a pointer on it opens no chip, a drag of the panel takes it to the other side level at the foot, the panel is as tall with the said notice shown as bare (the notice stands above it), a line left alone fades out and goes, the foreground stays'; Run = {
        $id = 'panel-lines-plate.2'
        $fg0 = Get-LiveForeground
        $rows = @((New-LiveRow -Title 'plate one' -Status busy -Project 'pl1' -Prompt 'working'), (New-LiveRow -Title 'plate two' -Status idle -Project 'pl2'))
        $sb = New-LiveSandbox 'plate2'
        New-PbTurnPack $sb
        Write-LiveSnap $sb -Rows $rows -Config @{ panelLines = 'off' }
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ disguise = $true; skin = 'plateturns' } -SceneSeam
        $u = Get-LiveUi $ov
        # Panel view wears the built-in whatever the pick; the pick speaks only with panelLines on (App::sync_speaker)
        Check $id ($u.drawn.skin -eq 'default' -and -not $u.drawn.hud) "Panel view wears the built-in with plateturns picked: skin $($u.drawn.skin), hud $($u.drawn.hud)"
        # d: the panel's height with the option off and the said notice shown, against the bare panel's before it
        $h0 = Get-PbPanelH $ov
        $null = Send-LiveScene $ov 'fire poke' -SettleMs 300
        $u = Wait-LiveUi $ov { param($u) $u.drawn.said } -Timeout 6000
        $hMark = Get-PbPanelH $ov
        Check $id ($u -and "$($u.drawn.said)" -and "$($u.drawn.said)" -notlike '*turn*' -and -not $u.drawn.aside.shown -and $hMark -eq $h0 -and @($u.drawn.items) -contains 'notice:said') "option off: the line is the built-in's, a notice in the notes' strip above the panel ('$($u.drawn.said)'), the panel $hMark px tall as bare ($h0)"
        # the strip's own capture; PrintWindow drops the alpha, so it shows the strip on black
        $nw = Get-PbWin $ov 12 -Visible
        if ($nw) { $sh = Save-LiveCapture $nw.Hwnd (Join-Path $ov.Sandbox.Shots 'notes-strip.png'); Check $id (-not (Test-LiveBlank $sh)) "the notes' strip's capture is drawn ($($nw.W)x$($nw.H), $(Join-Path $ov.Sandbox.Shots 'notes-strip.png'))"; $sh.Dispose() } else { Check $id $false 'no notes window to capture' }
        $null = Wait-PbFor $ov { -not (Get-LiveUi $ov).drawn.said } 20000
        # e, d: on, a one-turn line left alone: the card, its fade out seen, then gone
        Write-LiveSnap $sb -Config @{ panelLines = 'on' }
        Wait-LiveMs $ov 1500
        $null = Send-LiveScene $ov 'fire poke' -SettleMs 0
        $sw = [Diagnostics.Stopwatch]::StartNew(); $next = 1000
        $shown = $false; $sawOut = $false; $gone = $false; $hCard = -1; $hOut = -1; $one = $null
        while ($sw.ElapsedMilliseconds -lt 15000) {
            if ($sw.ElapsedMilliseconds -ge $next) { Write-LiveSnap $sb; $next += 1000 }
            $u = Get-LiveUi $ov
            if ($u -and $u.drawn) {
                $a = $u.drawn.aside
                if ($a.shown) { $shown = $true; if ($hCard -lt 0) { $hCard = Get-PbPanelH $ov; $one = $a } }
                if ($a.fade -eq 'out' -and -not $sawOut) { $sawOut = $true; $hOut = Get-PbPanelH $ov }
                if ($shown -and -not $a.shown) { $gone = $true; break }
            }
            Start-Sleep -Milliseconds 30
        }
        Check $id ($shown -and $one.turns -eq 1) "option on: the one-turn line is a card ('$($one.text)', $($one.turns) turn)"
        $hCard0 = if ($one) { @($one.rect)[3] } else { 0 }
        Check $id ($hCard -eq $hMark) "the panel is as tall with the card ($hCard px) as with the notice ($hMark px)"
        # the ui file lags the 16 ms fade frames, so the 'out' sighting is reported, not required
        Check $id $gone "left alone the card goes by itself ($gone) after $($sw.ElapsedMilliseconds) ms (fade 'out' seen in the ui file: $sawOut, $hOut px then)"
        Wait-LiveMs $ov 600
        $hEnd = Get-PbPanelH $ov
        Check $id ($hEnd -eq $h0) "the line over, the panel's height is as it was: $hEnd px, the bare panel's $h0"
        # a: three turns, all on the card at once, one click puts it away
        $null = Send-LiveScene $ov 'fire done' -SettleMs 0
        $u = Wait-LiveUi $ov { param($u) $u.drawn.aside.shown } -Timeout 6000
        $n = if ($u) { [int]$u.drawn.aside.turns } else { 0 }
        $h1 = if ($u) { @($u.drawn.aside.rect)[3] } else { 0 }
        Check $id ($u -and $n -ge 2 -and $h1 -gt $hCard0) "a line of $n turns is one card, every turn on it ('$($u.drawn.aside.text)'), $h1 px tall"
        Wait-LiveMs $ov 3000
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.aside.shown -and "$($u.drawn.aside.fade)" -ne 'turn' -and @($u.drawn.aside.rect)[3] -eq $h1) "left alone it does not page: still up, no cross-fade, the same $(@($u.drawn.aside.rect)[3]) px"
        $null = Send-PbDrive $ov 'aside-click'
        $u = Wait-LiveUi $ov { param($u) -not $u.drawn.aside.shown } -Timeout 4000
        Check $id ([bool]$u) "one aside-click puts the whole line away (shown $(if ($u) { $u.drawn.aside.shown } else { 'still' }))"
        Wait-LiveMs $ov 1500
        $u = Get-LiveUi $ov
        # the notice is drawn from the said slot (App::foot_said): the slot empty, no card and no said item mean none came back
        Check $id (-not $u.drawn.said -and -not $u.drawn.aside.shown -and (Get-PbPanelH $ov) -eq $h0) "the line is gone and the notice does not come back: said '$($u.drawn.said)', card $($u.drawn.aside.shown), panel $(Get-PbPanelH $ov) px of $h0 bare"
        Check $id ((Read-LiveFile $ov.LogFile) -match 'ui: line dismissed') 'the log says the line was dismissed (ui: line dismissed)'
        # b, c: a fresh line, the pointer on the card, then a drag of the panel
        $null = Send-LiveScene $ov 'fire done' -SettleMs 0
        $u = Wait-LiveUi $ov { param($u) $u.drawn.aside.shown } -Timeout 6000
        Check $id ([bool]$u) 'a fresh three-turn line is the card'
        if ($u) {
            $null = Send-PbDrive $ov 'hover aside' -SettleMs 1500
            $u = Get-LiveUi $ov
            Check $id ($u.drawn.aside.shown -and -not "$($u.drawn.chip)" -and -not "$($u.drawn.card)" -and -not (Test-PbUp $ov 3) -and -not (Test-PbUp $ov 4)) "hover aside: the card stays and no chip or hover card opens (chip '$($u.drawn.chip)', card '$($u.drawn.card)', chip window $(Test-PbUp $ov 3), card window $(Test-PbUp $ov 4))"
            $null = Send-PbDrive $ov 'hover -' -SettleMs 300
            $u = Get-LiveUi $ov
            $g0 = Get-PbAsideGeo $u
            $p0 = @($u.rect)
            $work = [PbWin]::Work()
            $target = if (($p0[0] + $p0[2] / 2) -gt (($work[0] + $work[2]) / 2)) { $work[0] + 40 } else { $work[2] - 40 - $p0[2] }
            $dx = [int]($target - $p0[0])
            $null = Send-PbDrive $ov "move $dx 0" -SettleMs 900
            $side0 = $g0.Side
            $u = Wait-LiveUi $ov { param($u) $u.drawn.aside.shown -and (Get-PbAsideGeo $u).Side -ne $side0 } -Timeout 5000
            if (-not $u) { $u = Get-LiveUi $ov }
            $g = Get-PbAsideGeo $u
            $p1 = @($u.rect)
            Check $id ($p1[0] -ne $p0[0] -and $u.drawn.aside.shown -and $g.Side -ne $side0) "the panel moved $($p0[0]) to $($p1[0]) of the work area $($work -join ','): the card stays up and goes from the $side0 to the $($g.Side)"
            Check $id ($g.Units -ge 7 -and $g.Units -le 9) "beside it, no overlap: gap $($g.Gap) px = $($g.Units) units (8 wanted)"
            Check $id ([math]::Abs($g.Bottom) -le 2 -or $g.Top -le ($work[1] + 2)) "the bottoms are level: $($g.Bottom) px apart (card top $($g.Top), work top $($work[1]))"
        }
        $fk = Test-PbForegroundKept $ov $fg0 (Get-LiveForeground)
        Check $id $fk.Ok "after the card's clicks, the pointer on it and the drag: $($fk.Text)"
        Hand $id 'lines card by hand: the fade in and out are smooth, not a jump, every turn of a line reads at once, and how the card looks beside the panel on each side (the drive reads the ui file, which lags the 16 ms frames; the goldens aside-dark, aside-light-warn and aside-turns-dark are the still look)'
        $null = Stop-LiveOverlay $ov } }

# a tile swiped open (the red and grey blocks waiting): press, pull dx units, let go
function Invoke-PbSwipeOpen {
    param($Ov, [string]$Key, [int]$Dx = 120)
    $null = Send-PbDrive $Ov "row-press $Key" -SettleMs 150
    $null = Send-PbDrive $Ov "row-move $Key $Dx 0" -SettleMs 300
    $null = Send-PbDrive $Ov 'row-release' -SettleMs 700
}

# the row menu (0.12.6) on the panel alone
$sc['row-menu.1'] = @{ What = 'row menu: swipe open and the dots open the menu, Mark unread and Snooze send their verbs, a busy chat keeps its menu with Archive greyed, one gear click shuts it with no tray menu, Archive sends'; Run = {
        $id = 'row-menu.1'
        $rows = @((New-LiveRow -Title 'menu idle one' -Status idle -Project 'rm1'), (New-LiveRow -Title 'menu idle two' -Status idle -Project 'rm2'), (New-LiveRow -Title 'menu busy' -Status busy -Project 'rm3' -Prompt 'working'))
        $ov = Start-PbPanel 'rowmenu' -Rows $rows
        $k1 = $rows[0].key; $k2 = $rows[1].key; $kb = $rows[2].key
        Invoke-PbSwipeOpen $ov $k1 120
        $null = Send-PbDrive $ov 'more-click' -SettleMs 400
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.menu.open -and $u.drawn.menu.row -eq $k1) "swiped open, the dots (grey block) open the row's menu: menu.row $($u.drawn.menu.row)"
        # Mark unread: sent, the menu shut, the row on the list (the host's alone to act)
        $null = Send-PbDrive $ov "menu unread $k1" -SettleMs 500
        $u = Get-LiveUi $ov
        Check $id ((Test-PbCmd $ov "(?m) unread $([regex]::Escape($k1))$") -and -not $u.drawn.menu.open -and @($u.drawn.items) -contains $k1) "Mark unread: 'unread $k1' sent, the menu shut, the row stays on the list"
        # Snooze 1 hour: sent, the row slides out
        Invoke-PbSwipeOpen $ov $k1 -120
        $null = Send-PbDrive $ov 'more-click' -SettleMs 400
        $null = Send-PbDrive $ov "menu snooze $k1 1h" -SettleMs 500
        $ok = Wait-PbFor $ov { @((Get-LiveUi $ov).drawn.items) -notcontains $k1 } 6000
        Check $id ($ok -and (Test-PbCmd $ov "(?m) snooze $([regex]::Escape($k1)) 1h$")) "Snooze 1 hour: 'snooze $k1 1h' sent and the row slid out (the host hides it for the hour)"
        # a busy chat keeps its menu, Archive greyed (a drive pick of a greyed item is passed over)
        Invoke-PbSwipeOpen $ov $kb 120
        $null = Send-PbDrive $ov 'more-click' -SettleMs 400
        $u = Get-LiveUi $ov
        Check $id ([bool]$u.drawn.menu.open -and $u.drawn.menu.row -eq $kb) "a busy chat still has its menu (menu.row $($u.drawn.menu.row))"
        $null = Send-PbDrive $ov 'menu row-archive' -SettleMs 500
        $u = Get-LiveUi $ov
        Check $id (-not (Test-PbCmd $ov '(?m) archive ') -and [bool]$u.drawn.menu.open) 'Archive on the busy chat is greyed: the pick takes no click, nothing sent, the menu stays up'
        # one gear click shuts the row menu and shows no tray menu
        $null = Send-PbDrive $ov 'click gear' -SettleMs 500
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.menu.open) 'one gear click shuts the row menu, and no tray menu comes up in its place'
        # Archive of an idle row sends and the row goes
        Invoke-PbSwipeOpen $ov $k2 120
        $null = Send-PbDrive $ov 'more-click' -SettleMs 400
        $null = Send-PbDrive $ov "menu archive $k2" -SettleMs 500
        $ok = Wait-PbFor $ov { @((Get-LiveUi $ov).drawn.items) -notcontains $k2 } 6000
        Check $id ($ok -and (Test-PbCmd $ov "(?m) archive $([regex]::Escape($k2))$")) "Archive on an idle chat: 'archive $k2' sent, the row slid out"
        Hand $id 'row menu by hand: the grey block and the menu under it as looked at (goldens panel-swipe-open and menu-row), the real Esc and a click elsewhere shutting the menu'
        $null = Stop-LiveOverlay $ov } }

$sc['row-menu.2'] = @{ What = 'row menu on the host: Mark unread puts the dot on an open tab, Snooze hides a chat and says so until HH:mm, the Snoozed tray item wakes it, Archive moves the chat into data/archive'; Run = {
        $id = 'row-menu.2'
        $rig = New-PbRig 'rowmenu-host' @{ recent = 5 }
        $tabA = New-PbChat $rig 'menu tab chat' 'rmTab' 10
        $snz = New-PbChat $rig 'menu snooze me' 'rmSnz' 40
        $arc = New-PbChat $rig 'menu archive me' 'rmArc' 50
        $fake = Start-PbFakeProc $rig 'nodehost'
        $null = Write-PbTabs $rig $fake @($tabA)
        $ov = Start-PbHost $rig @{ disguise = $true }
        $ok = Wait-PbFor $ov { (Get-PbRow $rig $tabA.Id).List -eq 'rows' -and (Get-PbRow $rig $snz.Id) -and (Get-PbRow $rig $arc.Id) -and @((Get-LiveUi $ov).drawn.items) -contains [string](Get-PbRow $rig $snz.Id).Row.key } 40000 -NoSnap
        Check $id $ok "the host lists the open tab ($((Get-PbRow $rig $tabA.Id).List)) and the two Recent chats ($((Get-PbRow $rig $snz.Id).List), $((Get-PbRow $rig $arc.Id).List)), the panel draws them"
        # unread on an open tab
        $ka = [string](Get-PbRow $rig $tabA.Id).Row.key
        Invoke-PbSwipeOpen $ov $ka 120
        $null = Send-PbDrive $ov 'more-click' -SettleMs 400
        $null = Send-PbDrive $ov "menu unread $ka" -SettleMs 400
        $ok = Wait-PbFor $ov { (Get-PbRow $rig $tabA.Id).Row.unread -eq $true } 20000 -NoSnap
        Check $id $ok "Mark unread on the open tab's row: the host's snapshot has unread $((Get-PbRow $rig $tabA.Id).Row.unread)"
        # snooze a Recent chat for an hour
        $ks = [string](Get-PbRow $rig $snz.Id).Row.key
        $t0 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        Invoke-PbSwipeOpen $ov $ks 120
        $null = Send-PbDrive $ov 'more-click' -SettleMs 400
        $null = Send-PbDrive $ov "menu snooze $ks 1h" -SettleMs 400
        $ok = Wait-PbFor $ov { -not (Get-PbRow $rig $snz.Id) -and @((Get-PbSnap $rig).header.snoozed).Count -eq 1 } 25000 -NoSnap
        $sn = @((Get-PbSnap $rig).header.snoozed)[0]
        $mins = if ($sn) { ([double]$sn.until - $t0) / 60000 } else { 0 }
        Check $id ($ok -and $sn.sessionId -eq $snz.Id -and $mins -gt 55 -and $mins -lt 65) "Snooze 1 hour: the row left every list, header.snoozed names it, waking in $([int]$mins) min"
        $ok = Wait-PbFor $ov { @((Get-PbSnap $rig).events | Where-Object { [string]$_.text -match "snoozed .* until \d\d:\d\d|snoozed .*until" }).Count -gt 0 } 15000 -NoSnap
        $ev = @((Get-PbSnap $rig).events | Where-Object { [string]$_.text -match 'snoozed' } | Select-Object -Last 1)[0]
        Check $id $ok "the balloon says it: '$($ev.text)'"
        $log = Read-LiveFile (Join-Path $rig.Data 'logs\overlay.log')
        Check $id ($log -match "snooze: $($snz.Id.Substring(0, 8)) for 1h") 'the host log has the snooze line'
        # the tray's Snoozed item wakes it
        $null = Wait-LiveMs $ov 2000
        $null = Send-PbDrive $ov "menu unsnooze s:$($snz.Id)" -SettleMs 500
        $ok = Wait-PbFor $ov { (Get-PbRow $rig $snz.Id) -and @((Get-PbSnap $rig).header.snoozed).Count -eq 0 } 25000 -NoSnap
        Check $id $ok "the Snoozed item's pick wakes it: back in $((Get-PbRow $rig $snz.Id).List), header.snoozed $(@((Get-PbSnap $rig).header.snoozed).Count)"
        # archive the other Recent chat
        $kc = [string](Get-PbRow $rig $arc.Id).Row.key
        Invoke-PbSwipeOpen $ov $kc 120
        $null = Send-PbDrive $ov 'more-click' -SettleMs 400
        $null = Send-PbDrive $ov "menu archive $kc" -SettleMs 400
        $ok = Wait-PbFor $ov { -not (Test-Path -LiteralPath $arc.Path) } 40000 -NoSnap
        $arch = Join-Path $rig.Data 'archive'
        Check $id ($ok -and (Test-Path -LiteralPath $arch)) "Archive: the transcript left the project folder and data\archive exists ($(@(Get-ChildItem -LiteralPath $arch -Recurse -File -ErrorAction SilentlyContinue).Count) files)"
        # the panel drops the row once the host lets go; the host's own Recent list is a slower scan (panel-a's delete-chip.1 waits it out), so it is not asked of it here
        $gone = Wait-PbFor $ov { @((Get-LiveUi $ov).drawn.items) -notcontains $kc } 60000
        Check $id $gone "and the panel's row is off its list (the host's Recent scan is slow to let go: it still has it in '$((Get-PbRow $rig $arc.Id).List)')"
        Hand $id 'row menu by hand: archiving a chat open in a real VS Code tab closes that tab (extension.js closeTabs, extension-check.js; the host side here is the archived reload request, tests/sections/archive.ps1), the tray balloon and its Snoozed (1) submenu as Windows draws them (this run has no tray; the menu verb is picked through the drive)'
        Remove-PbRig $rig } }

# ---- tiles: bands of a capture and what colour is in them -------------------------

# the scale the panel is drawn at: the stage is 136 units wide with tiles alone
function Get-PbScale { param($Bm) [double]$Bm.Width / 136.0 }

# tile i of a capture (a clone), or a part of it: x0 and w in units from the tile's left. Each tile is the only one
# of its project, so a divider stands over it and the pitch holds that too
function Get-PbBand {
    param($Bm, [int]$I, [int]$X0 = 0, [int]$W = 136, [int]$Top = 54, [int]$Pitch = 64, [int]$H = 30)
    $sc1 = Get-PbScale $Bm
    $x = [int][Math]::Round($X0 * $sc1); $y = [int][Math]::Round(($Top + $Pitch * $I) * $sc1)
    $w = [int][Math]::Round($W * $sc1); $h = [int][Math]::Round($H * $sc1)
    if ($x + $w -gt $Bm.Width) { $w = $Bm.Width - $x }
    if ($y + $h -gt $Bm.Height) { $h = $Bm.Height - $y }
    $Bm.Clone([System.Drawing.Rectangle]::new($x, $y, $w, $h), $Bm.PixelFormat)
}

# where the panel draws each of $Rows, from 0: it sorts them by state
function Get-PbPlace { param($Ov, $Rows) $at = @((Get-LiveUi $Ov).drawn.items); foreach ($r in $Rows) { [array]::IndexOf($at, [string]$r.key) } }

# which colour a band is mostly: green, amber, red, blue, purple, or grey when little in it is coloured
function Get-PbHue {
    param($Bm)
    $n = @{ green = 0; amber = 0; red = 0; blue = 0; purple = 0; grey = 0 }
    for ($y = 0; $y -lt $Bm.Height; $y += 2) {
        for ($x = 0; $x -lt $Bm.Width; $x += 2) {
            $c = $Bm.GetPixel($x, $y)
            $mx = [Math]::Max($c.R, [Math]::Max($c.G, $c.B)); $mn = [Math]::Min($c.R, [Math]::Min($c.G, $c.B))
            if ($mx -lt 70) { continue }
            if (($mx - $mn) -lt 45) { $n.grey++; continue }
            $h = $c.GetHue()
            if ($h -le 12 -or $h -ge 340) { $n.red++ } elseif ($h -lt 75) { $n.amber++ } elseif ($h -lt 175) { $n.green++ } elseif ($h -lt 255) { $n.blue++ } else { $n.purple++ }
        }
    }
    $coloured = $n.green + $n.amber + $n.red + $n.blue + $n.purple
    $top = 'grey'; $best = 0
    foreach ($k in 'green', 'amber', 'red', 'blue', 'purple') { if ($n[$k] -gt $best) { $best = $n[$k]; $top = $k } }
    if ($coloured -lt $n.grey) { $top = 'grey' }
    [pscustomobject]@{ Dominant = $top; Counts = (($n.Keys | Sort-Object | ForEach-Object { "$_ $($n[$_])" }) -join ', ') }
}

# S23.20: out of the way of a full screen
$sc['panel-tiles.1'] = @{ What = 'S23.20: a full screen (the drive''s stand-in for the shell''s answer) takes the panel off within about a second, a presentation too, an app''s own and a failed query not, and it comes back after'; Run = {
        $id = 'panel-tiles.1'
        $ov = Start-PbPanel 'fullscreen'
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $null = Send-PbDrive $ov 'full-screen on' -SettleMs 0
        $got = Wait-PbFor $ov { $x = Get-LiveUi $ov; $x.drawn.fullHidden -and -not $x.drawn.shown } 4000
        $ms = [int]$watch.ElapsedMilliseconds
        Check $id ($got -and $ms -le 2500) "full-screen on: the panel stepped aside in $ms ms (drawn.fullHidden, not shown)"
        $null = Wait-LiveMs $ov 800
        $s = Get-PbState $ov
        Check $id (-not (Get-PbWin $ov 0 -Visible) -and $s.hidden -ne $true) "no stage window is shown, and overlay-state.json does not say hidden (it is not a hide by hand): hidden $($s.hidden)"
        $watch.Restart()
        $null = Send-PbDrive $ov 'full-screen off' -SettleMs 0
        $got = Wait-PbFor $ov { $x = Get-LiveUi $ov; -not $x.drawn.fullHidden -and $x.drawn.shown -and (Get-PbWin $ov 0 -Visible) } 6000
        Check $id $got "full-screen off: the panel is back after $([int]$watch.ElapsedMilliseconds) ms"
        foreach ($c in @(@('2', $true), @('4', $true), @('7', $false), @('fail', $false))) {
            $null = Send-PbDrive $ov "full-screen $($c[0])" -SettleMs 0
            $ok = Wait-PbFor $ov { $x = Get-LiveUi $ov; [bool]$x.drawn.fullHidden -eq $c[1] } 5000
            Check $id $ok "the query answering $($c[0]): $(if ($c[1]) { 'the panel steps aside (busy, a presentation)' } else { 'the panel stays (an app''s own, a failed query)' })"
            $null = Send-PbDrive $ov 'full-screen off' -SettleMs 0
            $null = Wait-PbFor $ov { -not (Get-LiveUi $ov).drawn.fullHidden } 5000
            $null = Wait-LiveMs $ov 1500
        }
        Hand $id 'S23.20 by hand: a real video, game or slideshow in full screen (the shell''s SHQueryUserNotificationState answering for real) and the tray icon staying (no tray in this run: CHATQ_NOTRAY)'
        $null = Stop-LiveOverlay $ov } }

# S23.21: the edges, Recent lines, the Recent choice
$sc['panel-tiles.2'] = @{ What = 'S23.21: the bottom and top edge drags stretch the panel into Recent lines, capped at twenty and floored at none, config.json keeps the count; the Recent choice in the menu lines up with it'; Run = {
        $id = 'panel-tiles.2'
        $rig = New-PbRig 'edges' @{ recent = 5 }
        foreach ($i in 1..13) { $null = New-PbChat $rig "edge chat $i" "edge$i" (20 + $i) }
        $ov = Start-PbHost $rig @{ disguise = $true }
        $null = Wait-PbFor $ov { @((Get-PbSnap $rig).recent).Count -ge 5 -and [int](Get-LiveUi $ov).drawn.recent -ge 5 } 40000 -NoSnap
        $u = Get-LiveUi $ov
        Check $id ([int]$u.drawn.recent -eq 5) "start: $($u.drawn.recent) Recent lines (config recent 5), recentCount $($u.drawn.recentCount)"
        $null = Send-PbDrive $ov 'edge s 2000' -SettleMs 300
        $ok = Wait-PbFor $ov { [int](Get-PbConfig $rig).overlay.recent -gt 5 } 10000 -NoSnap
        $c = [int](Get-PbConfig $rig).overlay.recent
        Check $id ($ok -and $c -le 20) "the bottom edge dragged far down: config.json recent $c (stops at twenty)"
        $null = Wait-PbFor $ov { [int](Get-LiveUi $ov).drawn.recent -eq $c } 20000 -NoSnap
        $u = Get-LiveUi $ov
        Check $id ([int]$u.drawn.recent -eq $c -and [int]$u.drawn.recentCount -eq $c) "the panel draws $($u.drawn.recent) Recent lines, the menu's recentCount $($u.drawn.recentCount)"
        $null = Wait-LiveMs $ov 3000
        $null = Send-PbDrive $ov 'edge s -3000' -SettleMs 300
        $ok = Wait-PbFor $ov { [int](Get-PbConfig $rig).overlay.recent -lt $c } 10000 -NoSnap
        $c2 = [int](Get-PbConfig $rig).overlay.recent
        Check $id ($ok -and $c2 -ge 0) "the bottom edge dragged far up: config.json recent $c2 (not below none)"
        $null = Wait-PbFor $ov { [int](Get-LiveUi $ov).drawn.recentCount -eq $c2 } 20000 -NoSnap
        $null = Wait-LiveMs $ov 3000
        $null = Send-PbDrive $ov 'menu recent:10' -SettleMs 300
        $ok = Wait-PbFor $ov { [int](Get-PbConfig $rig).overlay.recent -eq 10 } 10000 -NoSnap
        $null = Wait-PbFor $ov { [int](Get-LiveUi $ov).drawn.recent -eq 10 } 25000 -NoSnap
        $u = Get-LiveUi $ov
        Check $id ($ok -and [int]$u.drawn.recent -eq 10 -and [int]$u.drawn.recentCount -eq 10) "the menu's Recent 10: config.json recent $((Get-PbConfig $rig).overlay.recent), $($u.drawn.recent) lines drawn"
        $before = [int]$u.drawn.recent
        $null = Wait-LiveMs $ov 3000
        $null = Send-PbDrive $ov 'edge n -120' -SettleMs 300
        $null = Wait-LiveMs $ov 3000
        $c3 = [int](Get-PbConfig $rig).overlay.recent
        $u = Get-LiveUi $ov
        Check $id ($c3 -ge 0 -and $c3 -le 20) "the top edge dragged: config.json recent $c3, the panel $($u.drawn.recent) lines (stays within none to twenty)"
        Hand $id 'S23.21 by hand: the real mouse drag of an edge with its cursor and hint line (goldens edges-hint-*.png), and the dragged edge following the pointer pixel for pixel'
        Remove-PbRig $rig } }

# S23.22: the tile's look per state, the clock, the cost
$sc['panel-tiles.3'] = @{ What = 'S23.22: each state draws its own colour (green busy, amber waiting, grey idle, red cut off, blue running, purple queued), the clocks differ, the panel costs little CPU'; Run = {
        $id = 'panel-tiles.3'
        $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $rows = @(
            (New-LiveRow -Title 'working chat' -Status busy -Project 'p1' -Since ($now - 65000)),
            (New-LiveRow -Title 'needs you chat' -Status waiting -Project 'p2' -Since ($now - 3605000)),
            (New-LiveRow -Title 'idle a day' -Status idle -Project 'p3' -Since ($now - 86400000)),
            (New-LiveRow -Title 'cut off chat' -Status cutoff -Project 'p4'),
            (New-LiveRow -Title 'job running' -Status running -Kind job -Project 'p5' -Since ($now - 30000)),
            (New-LiveRow -Title 'queued with time' -Status queued -Project 'p6'),
            (New-LiveRow -Title 'queued no time' -Status queued -Project 'p7' -Extra @{ sendAt = $null }))
        $ov = Start-PbPanel 'tilelook' -Rows $rows
        $u = Get-LiveUi $ov
        Check $id ([int]$u.drawn.rows -eq 7) "seven tiles drawn: $($u.drawn.rows)"
        $null = Wait-LiveMs $ov 1200
        $st = Get-PbWin $ov 0 -Visible
        $bm = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'tiles.png')
        $want = 'green', 'amber', 'grey', 'red', 'blue', 'purple', 'purple'
        $names = 'busy', 'waiting', 'idle', 'cut off', 'running job', 'queued with a time', 'queued with none'
        $at = @(Get-PbPlace $ov $rows)
        for ($i = 0; $i -lt 7; $i++) {
            $b = Get-PbBand $bm $at[$i]
            $h = Get-PbHue $b
            $b.Dispose()
            Check $id ($h.Dominant -eq $want[$i]) "tile $($i + 1), $($names[$i]): $($h.Dominant) (wanted $($want[$i])) - $($h.Counts)"
        }
        # the two purple tiles differ in their clock part alone (a time against --:--)
        $c6 = Get-PbBand $bm $at[5] -X0 40 -W 90; $c7 = Get-PbBand $bm $at[6] -X0 40 -W 90
        Check $id (Test-LiveDiffers $c6 $c7) 'the clock of a queued prompt with a send time differs from the one with none (--:--)'
        $c6.Dispose(); $c7.Dispose()
        $c1 = Get-PbBand $bm $at[0] -X0 40 -W 90; $c3 = Get-PbBand $bm $at[2] -X0 40 -W 90
        Check $id (Test-LiveDiffers $c1 $c3) 'a minute-old clock and a day-old one are drawn differently'
        $c1.Dispose(); $c3.Dispose(); $bm.Dispose()
        # what it costs: the panel's own CPU over 15 s of a ticking panel
        $p = Get-Process -Id $ov.Pid
        $c0 = $p.TotalProcessorTime.TotalSeconds
        $null = Wait-LiveMs $ov 15000
        $p.Refresh()
        $used = $p.TotalProcessorTime.TotalSeconds - $c0
        $share = 100.0 * $used / 15.0
        Check $id ($share -lt 25) ("the panel used {0:N2} s of CPU in 15 s: {1:N1}% of one core" -f $used, $share)
        Hand $id 'S23.22 by hand: the clock texts as read (m:ss, 1h00, -1h30, --:--) are model::format_row_clock''s, in the overlay-text vector (native/vectors/overlay-text.json); the compact style and the Maximize list are the console''s, not the panel''s; a second skipped or shown twice over real minutes by eye; the one-minute CPU share on a loaded PC'
        $null = Stop-LiveOverlay $ov } }

# S23.23: the dark look
$sc['panel-tiles.4'] = @{ What = 'S23.23: the Dark and Light looks differ and both draw; a Korean title draws; the charlie alias is there'; Run = {
        $id = 'panel-tiles.4'
        $kr = [string][char]0xD55C + [string][char]0xAE00 + ' ' + [string][char]0xC81C + [string][char]0xBAA9
        $rows = @((New-LiveRow -Title "korean $kr" -Status busy -Project 'kr1'), (New-LiveRow -Title 'plain idle' -Status idle -Project 'pl'))
        $ov = Start-PbPanel 'darklook' -Rows $rows -Config @{ theme = 'dark' }
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.theme -eq 'dark' -and $u.drawn.look -match 'dark') "theme $($u.drawn.theme), look $($u.drawn.look)"
        $null = Wait-LiveMs $ov 1000
        $st = Get-PbWin $ov 0 -Visible
        $d = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'dark.png')
        Check $id (-not (Test-LiveBlank $d)) 'the dark capture is drawn'
        $b = Get-PbBand $d 0 -X0 40 -W 90
        Check $id (-not (Test-LiveBlank $b)) 'the tile with the Korean title is drawn, not blank'
        $b.Dispose()
        Write-LiveSnap $ov.Sandbox -Config @{ theme = 'light' }
        $null = Wait-PbFor $ov { $x = Get-LiveUi $ov; $x.drawn.theme -eq 'light' } 8000
        $null = Wait-LiveMs $ov 1200
        $st = Get-PbWin $ov 0 -Visible
        $l = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'light.png')
        $u = Get-LiveUi $ov
        $sd = Get-LivePixelStats $d; $sl = Get-LivePixelStats $l
        $bd = $sd.MeanR + $sd.MeanG + $sd.MeanB; $bl = $sl.MeanR + $sl.MeanG + $sl.MeanB
        Check $id ($u.drawn.look -match 'light' -and (Test-LiveDiffers $d $l) -and $bl -gt $bd) ("Light: look $($u.drawn.look), the capture differs and is brighter ({0:N0} against {1:N0})" -f $bl, $bd)
        $d.Dispose(); $l.Dispose()
        $rig = New-PbRig 'alias'
        $r = Invoke-PbPs $rig 'alias' '(Get-Command charlie, cyberdeck).Name -join ","; (Get-Help charlie).Synopsis'
        Check $id ($r.Exit -eq 0 -and $r.Out -match 'charlie' -and $r.Out -match 'cyberdeck') "the charlie alias and cyberdeck exist in the tool: $($r.Out.Trim() -replace '\s+', ' ') $($r.Err.Trim())"
        Hand $id 'S23.23 by hand: Bahnschrift in the titles, a Korean title''s glyphs reading right (drawn here, not read), lines staying crisp at the fold, at 50% opacity and at 150%, the tray ring''s colour, the chatnotify -Setup heading, and a new shell printing "cyberdeck started"'
        $null = Stop-LiveOverlay $ov } }

# S23.24: the chip on a row
$sc['panel-tiles.5'] = @{ What = 'S23.24: a rest on a row brings its chip up with open, the row''s name takes the chip look, a click on open acts; a working row has its own actions'; Run = {
        $id = 'panel-tiles.5'
        $rows = @((New-LiveRow -Title 'chip idle' -Status idle -Project 'cp1'), (New-LiveRow -Title 'chip busy' -Status busy -Project 'cp2' -Prompt 'working'))
        $ov = Start-PbPanel 'chiprow' -Rows $rows
        $k1 = $rows[0].key; $k2 = $rows[1].key
        $null = Send-PbDrive $ov "hover $k1" -SettleMs 100
        $up = Wait-PbFor $ov { (Get-LiveUi $ov).drawn.chip -eq $k1 } 6000
        $u = Get-LiveUi $ov
        Check $id ($up -and @($u.drawn.acts) -contains 'open') "a rest on the idle row: the chip is up on it with acts $(@($u.drawn.acts) -join ',')"
        $null = Wait-LiveMs $ov 800
        $cw = Get-PbWin $ov 3 -Visible
        Check $id ([bool]$cw) "the chip window is shown$(if ($cw) { ' at ' + $cw.X + ',' + $cw.Y + ' ' + $cw.W + 'x' + $cw.H })"
        if ($cw) {
            $bm = Save-LiveCapture $cw.Hwnd (Join-Path $ov.Sandbox.Shots 'chip.png')
            Check $id (-not (Test-LiveBlank $bm)) 'the chip (the row''s name in its chip look, over the tile) is drawn'
            $bm.Dispose()
        }
        $null = Send-PbDrive $ov 'click open' -SettleMs 700
        Check $id (Test-PbCmd $ov '(?m) (open|opened|card)') "a click on open: the panel tells the host: $((Get-PbCmd $ov) -replace '\s+', ' ')"
        $null = Send-PbDrive $ov 'hover -' -SettleMs 1500
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.chip) 'the pointer gone: the chip goes'
        $null = Send-PbDrive $ov "hover $k2" -SettleMs 100
        $null = Wait-PbFor $ov { (Get-LiveUi $ov).drawn.chip -eq $k2 } 6000
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.chip -eq $k2) "a rest on the working row: its chip too, acts $(@($u.drawn.acts) -join ',')"
        Hand $id 'S23.24: the two-step red "sure?" bin of the old chip is gone (the native panel deletes on the swipe''s red block: panel-swipe-delete.1 and panel-a''s delete-chip.1); by hand: the pixel copy over the row at 150% and the one-frame flicker, the name''s accent colour and underline as an eye reads them, the console''s name lighting with no rest'
        $null = Stop-LiveOverlay $ov } }

# S23.25: tile-alone rows
$sc['panel-tiles.6'] = @{ What = 'S23.25: tile rows keep one pitch, Recent lines are dot lines, the usage gauge has its card, a press without a pull is a click and moves nothing'; Run = {
        $id = 'panel-tiles.6'
        $mk = { param($n) @(1..$n | ForEach-Object { New-LiveRow -Title "tile row $_" -Status idle -Project 'tr' }) }
        $recent = @((New-LiveRow -Title 'dot line one' -Status idle -Project 'rd1' -Kind recent), (New-LiveRow -Title 'dot line two' -Status idle -Project 'rd2' -Kind recent))
        $usage = @{ usage = @(@{ provider = 'claude'; status = 'ok'; stale = $false; windows = @(@{ label = '5h'; percent = 42; limited = $false; severity = 'ok'; resetsAt = ([DateTimeOffset]::UtcNow.AddHours(2).ToUnixTimeMilliseconds()) }) }) }
        $ovA = Start-PbPanel 'pitch3' -Rows (& $mk 3) -Recent $recent -Header $usage
        $wa = Get-PbWin $ovA 0 -Visible
        $null = Stop-LiveOverlay $ovA
        $rows6 = & $mk 6
        $ov = Start-PbPanel 'pitch6' -Rows $rows6 -Recent $recent -Header $usage
        $wb = Get-PbWin $ov 0 -Visible
        $u = Get-LiveUi $ov
        $pitch = ($wb.H - $wa.H) / 3.0
        $scale = $wa.W / 136.0
        Check $id ($wa.W -eq $wb.W -and $pitch / $scale -ge 36 -and $pitch / $scale -le 50) ("each added tile adds {0:N1} px, {1:N1} units at the panel's scale {2:N2} (a tile alone is 36 units tall); the panel is {3} px wide for 3 and 6 rows" -f $pitch, ($pitch / $scale), $scale, $wa.W)
        Check $id ([int]$u.drawn.recent -eq 2) "the two Recent chats are $($u.drawn.recent) dot lines under the tiles"
        $null = Send-PbDrive $ov 'hover usage:claude' -SettleMs 100
        $up = Wait-PbFor $ov { $x = Get-LiveUi $ov; $x.drawn.chip -eq 'usage:claude' } 6000
        $u = Get-LiveUi $ov
        Check $id ($up) "a rest on the gauge: its card comes up (chip '$($u.drawn.chip)', card '$($u.drawn.card)', acts $(@($u.drawn.acts) -join ','))"
        $null = Send-PbDrive $ov 'hover -' -SettleMs 800
        $null = Send-PbDrive $ov 'gauge-click claude' -SettleMs 600
        Check $id (Test-PbCmd $ov '(?m) (ask|card|usage)') "the gauge card's ask key: the host is told: $((Get-PbCmd $ov) -replace '\s+', ' ')"
        # a press let go where it was is a click: nothing moves, nothing goes
        $from = @((Get-LiveUi $ov).drawn.pos[0])
        $k = $rows6[0].key
        $null = Send-PbDrive $ov "row-press $k" -SettleMs 200
        $null = Send-PbDrive $ov 'row-release' -SettleMs 700
        $to = @((Get-LiveUi $ov).drawn.pos[0])
        Check $id ($from[0] -eq $to[0] -and $from[1] -eq $to[1] -and -not (Test-PbCmd $ov '(?m) delete ')) "a press and let go with no pull: the panel stays at $($to -join ','), nothing deleted"
        # a pull up or down drags the panel (panel-lock-hotkey.1 has the numbers); fold wraps the tiles to the strip
        $null = Send-PbDrive $ov 'click fold' -SettleMs 900
        $null = Wait-PbFor $ov { (Get-LiveUi $ov).drawn.collapsed } 5000
        $wf = Get-PbWin $ov 0 -Visible
        Check $id ($wf -and $wf.H -lt $wb.H) "folded: the strip is $($wf.H) px high, was $($wb.H)"
        Hand $id 'S23.25 by hand: the chip ring over a tile''s border at 100 and 150%, the real tail flip of the usage card at the screen foot, restart keeping the place (panel-a''s panel-drag.1), and the settings box''s rows (a menu now: panel-settings-box.1)'
        $null = Stop-LiveOverlay $ov } }

# S30.6: the chip's rest and window
$sc['panel-tiles.7'] = @{ What = 'S30.6: a sweep over a row brings no chip, a rest does, the chip window is a no-activate tool window and never takes the foreground'; Run = {
        $id = 'panel-tiles.7'
        $rows = @((New-LiveRow -Title 'rest one' -Status idle -Project 'rs1'), (New-LiveRow -Title 'rest two' -Status idle -Project 'rs2'))
        $ov = Start-PbPanel 'chiprest' -Rows $rows -Config @{ chipDelayMs = 400 }
        $k = $rows[0].key
        $fg0 = Get-LiveForeground
        $null = Send-PbDrive $ov "hover $k" -SettleMs 0
        $null = Send-PbDrive $ov 'hover -' -SettleMs 2500
        $u = Get-LiveUi $ov
        Check $id (-not $u.drawn.chip) 'a sweep (on the row and off again within a fraction of the delay): no chip'
        $null = Send-PbDrive $ov "hover $k" -SettleMs 0
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $up = Wait-PbFor $ov { (Get-LiveUi $ov).drawn.chip -eq $k } 6000
        Check $id ($up -and $watch.ElapsedMilliseconds -ge 250 -and $watch.ElapsedMilliseconds -le 2500) "a rest of 400 ms: the chip is up after $($watch.ElapsedMilliseconds) ms"
        $null = Wait-LiveMs $ov 700
        $cw = Get-PbWin $ov 3 -Visible
        $s = if ($cw) { Get-PbShell $cw } else { $null }
        Check $id ($s -and $s.Tool -and $s.NoActivate -and $s.Topmost -and -not $s.App -and -not $s.Listed) "the chip window is a topmost no-activate tool window, not in Alt+Tab or on the taskbar$(if ($cw) { ' (0x{0:x})' -f $cw.ExStyle })"
        $null = Send-PbDrive $ov 'click open' -SettleMs 600
        $fg = Get-LiveForeground
        $fk = Test-PbForegroundKept $ov $fg0 $fg
        Check $id $fk.Ok "the rest, the chip and its click left the foreground alone: $($fk.Text)"
        Hand $id 'S30.6 by hand: a pointer parked where a chip comes up never opening anything with its next click, clicks on the rest of the panel going through to what is beneath, and whether a click brings the window forward or only flashes the taskbar (the foreground lock is Windows'' own); the chip delay''s timing is panel-a''s chip-delay.1'
        $null = Stop-LiveOverlay $ov } }

# S30.19: pointing straight at the buttons
$sc['panel-tiles.8'] = @{ What = 'S30.19: a rest at the bar''s place shows the buttons in about a third of a second and they take a click, a sweep shows nothing'; Run = {
        $id = 'panel-tiles.8'
        $rows = @((New-LiveRow -Title 'bar one' -Status idle -Project 'br1'), (New-LiveRow -Title 'bar two' -Status busy -Project 'br2'))
        $ov = Start-PbPanel 'barrest' -Rows $rows
        $null = Send-PbDrive $ov 'hover -' -SettleMs 1200
        Check $id (-not (Test-PbEdges $ov)) "no pointer: no bar shown over the panel (drawn.visible $((Get-LiveUi $ov).drawn.visible -join ','))"
        $null = Send-PbDrive $ov 'hover bar' -SettleMs 0
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $up = Wait-PbFor $ov { Test-PbEdges $ov } 4000
        Check $id ($up -and $watch.ElapsedMilliseconds -le 2000) "a rest on the buttons: the bar is shown after $($watch.ElapsedMilliseconds) ms"
        $null = Send-PbDrive $ov 'click gear' -SettleMs 500
        Check $id ([bool](Get-LiveUi $ov).drawn.menu.open) 'a click on a button works: the gear opened the menu'
        $null = Send-PbDrive $ov 'menu-close' -SettleMs 300
        $null = Send-PbDrive $ov 'hover -' -SettleMs 3000
        Check $id (-not (Test-PbEdges $ov)) 'the pointer gone: the bar goes'
        $null = Send-PbDrive $ov 'hover bar' -SettleMs 0
        $null = Send-PbDrive $ov 'hover -' -SettleMs 2500
        Check $id (-not (Test-PbEdges $ov)) 'a sweep across the bar''s place and off: nothing shown'
        Hand $id 'S30.19 by hand: a tab or file dragged across by a real OLE drag with the button held shows nothing (the drive never reads the real button, so the held-button rule is the controlsShown cases of the overlay-panel vector, native/vectors/overlay-panel.json)'
        $null = Stop-LiveOverlay $ov } }

# S33.20: where a chat runs, at the tile's left
$sc['panel-tiles.9'] = @{ What = 'S33.20: the icon at a tile''s left differs by where the chat runs (VS Code, terminal, run, window; an unknown place draws the window mark) and by job state (ring, filled triangle)'; Run = {
        $id = 'panel-tiles.9'
        $rows = @(
            (New-LiveRow -Title 'in vs code' -Status idle -Project 'wh1' -Where vscode),
            (New-LiveRow -Title 'in a terminal' -Status idle -Project 'wh2' -Where terminal),
            (New-LiveRow -Title 'in a run' -Status idle -Project 'wh3' -Where run),
            (New-LiveRow -Title 'in a window' -Status idle -Project 'wh4' -Where window),
            (New-LiveRow -Title 'job queued' -Status queued -Kind job -Project 'wh5'),
            (New-LiveRow -Title 'job running' -Status running -Kind job -Project 'wh6'))
        $ov = Start-PbPanel 'icons' -Rows $rows
        $null = Wait-LiveMs $ov 1200
        $st = Get-PbWin $ov 0 -Visible
        $bm = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'icons.png')
        $icon = @(Get-PbPlace $ov $rows | ForEach-Object { Get-PbBand $bm $_ -X0 14 -W 32 })
        $names = 'vs code', 'terminal', 'run', 'window', 'job queued', 'job running'
        $bad = @()
        for ($a = 0; $a -lt 6; $a++) { for ($b = $a + 1; $b -lt 6; $b++) { if (-not (Test-LiveDiffers $icon[$a] $icon[$b])) { $bad += "$($names[$a]) = $($names[$b])" } } }
        Check $id ($bad.Count -eq 0) "the six icons are pairwise different$(if ($bad) { ' - same: ' + ($bad -join ', ') })"
        foreach ($i in $icon) { $i.Dispose() }
        $bm.Dispose()
        $rig = New-PbRig 'print'
        $term = New-PbChat $rig 'in the terminal' 'prT' 30
        $vsc = New-PbChat $rig 'in vs code' 'prV' 31
        $p = Start-PbFakeProc $rig 'claude'
        $o = [ordered]@{ pid = $p.Id; sessionId = $term.Id; cwd = $term.Cwd; status = 'idle'; kind = 'interactive'; entrypoint = 'cli'
            startedAt = [DateTimeOffset]::new($p.StartTime).ToUnixTimeMilliseconds(); procStart = [string]$p.StartTime.ToFileTimeUtc(); updatedAt = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); statusUpdatedAt = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); version = '2.1.0' }
        [IO.File]::WriteAllText((Join-Path (Join-Path $rig.Claude 'sessions') "$($p.Id).json"), (ConvertTo-Json $o -Compress))
        $fake = Start-PbFakeProc $rig 'nodehost'
        $null = Write-PbTabs $rig $fake @($vsc)
        $r = Invoke-PbPs $rig 'printrun' 'cyberdeck -Print' -TimeoutSec 120
        $out = $r.Out
        Check $id ($out -match '>_ \S*\s+in the terminal' -and $out -match 'in vs code' -and $out -notmatch '>_ \S*\s+in vs code') "cyberdeck -Print marks the terminal chat with >_ and the VS Code one not: $(($out -split "`n" | Where-Object { $_ -match 'terminal|vs code' } | ForEach-Object { $_.Trim() }) -join ' | ') $($r.Err.Trim())"
        Hand $id 'S33.20: the "|>" of a chat a queued prompt runs in is -Print''s too (the Rust tests check it with a run fixture); the icons as an eye reads them (title bar, >_, play triangle, ring, filled triangle) are the goldens panel-*.png'
        $null = Stop-LiveOverlay $ov
        Remove-PbRig $rig } }

# item 16: a closed tab heads Recent, the chip opens it, Recent off and ten, cyberdeck -Recent 0
$sc['recent-list.1'] = @{ What = 'item 16: a chat whose tab closed heads Recent within seconds, a rest on it and a click on open asks the editor for its folder, Recent off empties the list, 10 lists ten, cyberdeck -Recent 0 turns it off in config.json'; Run = {
        $id = 'recent-list.1'
        $rig = New-PbRig 'recentlist' @{ recent = 5 }
        $tab = New-PbChat $rig 'closing tab chat' 'rlTab' 4
        foreach ($i in 1..11) { $null = New-PbChat $rig "older chat $i" "rlOld$i" (30 + $i * 3) }
        $fake = Start-PbFakeProc $rig 'nodehost'
        $null = Write-PbTabs $rig $fake @($tab)
        $ov = Start-PbHost $rig @{ disguise = $true }
        $ok = Wait-PbFor $ov { (Get-PbRow $rig $tab.Id).List -eq 'rows' -and [int](Get-LiveUi $ov).drawn.recent -ge 5 } 40000 -NoSnap
        $u = Get-LiveUi $ov
        Check $id ($ok -and [int]$u.drawn.recent -eq 5) "start: the tab is an open row ($((Get-PbRow $rig $tab.Id).List)), Recent shows $($u.drawn.recent) lines"
        # the tab closes: its file goes empty, the chat is the newest Recent line
        $null = Write-PbTabs $rig $fake @()
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $ok = Wait-PbFor $ov { $r = Get-PbRow $rig $tab.Id; $r -and $r.List -eq 'recent' -and $r.Index -eq 0 } 20000 -NoSnap
        Check $id ($ok -and $watch.ElapsedMilliseconds -le 8000) "the tab closed: the chat heads the host's Recent after $($watch.ElapsedMilliseconds) ms ($((Get-PbRow $rig $tab.Id).List) #$((Get-PbRow $rig $tab.Id).Index))"
        $key = [string](Get-PbRow $rig $tab.Id).Row.key
        $ok = Wait-PbFor $ov { @((Get-LiveUi $ov).drawn.items) -contains $key } 20000 -NoSnap
        Check $id $ok "the panel draws it ($key)"
        # a rest on it, a click on open: the code stub is asked for its folder
        $null = Send-PbDrive $ov "hover $key" -SettleMs 100
        $up = Wait-PbFor $ov { (Get-LiveUi $ov).drawn.chip -eq $key } 8000 -NoSnap
        $null = Send-PbDrive $ov 'click open' -SettleMs 300
        $ok = Wait-PbFor $ov { (Test-Path -LiteralPath $rig.CodeCalls) -and (Read-LiveFile $rig.CodeCalls) -match 'rlTab' } 180000 -NoSnap
        Check $id ($up -and $ok) "a rest on the Recent line, a click on open: chip up $up, the editor asked to open the folder rlTab"
        $null = Send-PbDrive $ov 'hover -' -SettleMs 1500
        # Recent off empties it
        $null = Send-PbDrive $ov 'menu recent:off' -SettleMs 300
        $ok = Wait-PbFor $ov { [int](Get-PbConfig $rig).overlay.recent -eq 0 } 10000 -NoSnap
        $null = Wait-PbFor $ov { [int](Get-LiveUi $ov).drawn.recent -eq 0 } 25000 -NoSnap
        Check $id ($ok -and [int](Get-LiveUi $ov).drawn.recent -eq 0) "Recent off: config.json recent $((Get-PbConfig $rig).overlay.recent), $((Get-LiveUi $ov).drawn.recent) lines drawn"
        $null = Wait-LiveMs $ov 3000
        # ten lists ten
        $null = Send-PbDrive $ov 'menu recent:10' -SettleMs 300
        $ok = Wait-PbFor $ov { [int](Get-PbConfig $rig).overlay.recent -eq 10 } 10000 -NoSnap
        $null = Wait-PbFor $ov { [int](Get-LiveUi $ov).drawn.recent -eq 10 } 25000 -NoSnap
        Check $id ($ok -and [int](Get-LiveUi $ov).drawn.recent -eq 10) "Recent 10: config.json recent $((Get-PbConfig $rig).overlay.recent), $((Get-LiveUi $ov).drawn.recent) lines drawn"
        # the command line does the same as the menu
        $r = Invoke-PbPs $rig 'recentzero' 'cyberdeck -Recent 0' -TimeoutSec 120
        $ok = Wait-PbFor $ov { [int](Get-PbConfig $rig).overlay.recent -eq 0 } 10000 -NoSnap
        $null = Wait-PbFor $ov { [int](Get-LiveUi $ov).drawn.recent -eq 0 } 25000 -NoSnap
        Check $id ($ok -and [int](Get-LiveUi $ov).drawn.recent -eq 0) "cyberdeck -Recent 0: config.json recent $((Get-PbConfig $rig).overlay.recent), $((Get-LiveUi $ov).drawn.recent) lines drawn (exit $($r.Exit) $($r.Err.Trim()))"
        Hand $id 'item 16 by hand: the timing of a real tab close in VS Code (the extension rewrites open-tabs/<pid>.json, extension.js; the fixture file stands in), and the order and filters of the Recent scan are collect/tests/recent.rs'
        Remove-PbRig $rig } }

# item 21: the panel dragged to the screen's left edge
$sc['panel-move-placement.1'] = @{ What = 'item 21: the panel moved to the screen''s left edge keeps every window and the row chip on the screen, its place is kept and a restart puts it back; one left past every screen comes back onto the main screen'; Run = {
        $id = 'panel-move-placement.1'
        $wa = [PbWin]::Work()
        $rows = @((New-LiveRow -Title 'move one' -Status idle -Project 'mv1'), (New-LiveRow -Title 'move two' -Status busy -Project 'mv2'), (New-LiveRow -Title 'move three' -Status idle -Project 'mv3'))
        $ov = Start-PbPanel 'moveplace' -Rows $rows
        $p0 = @((Get-LiveUi $ov).drawn.pos[0])
        $w = Get-PbWin $ov 0 -Visible
        $null = Send-PbDrive $ov "move $($wa[0] - $w.X) 0" -SettleMs 1200
        $p1 = @((Get-LiveUi $ov).drawn.pos[0])
        $w = Get-PbWin $ov 0 -Visible
        Check $id ($w -and $w.X -eq $wa[0] -and $p1[0] -lt $p0[0]) "moved to the left edge: the stage went from x $($p0[0]) to $($p1[0]), the work area's left is $($wa[0]) ($(if ($w) { Format-LiveWindow $w }))"
        # the bar and the edges come up, the chip on a row: every shown window is on the screen
        $null = Send-PbDrive $ov 'hover bar' -SettleMs 0
        $null = Wait-PbFor $ov { Test-PbEdges $ov } 5000
        $up = Test-PbEdges $ov
        $off = @(Get-LiveWindows $ov -Visible | Where-Object { $_.Title -eq 'chatq-overlay' -and ($_.X -lt $wa[0] - 12 -or $_.Y -lt $wa[1] -or $_.X + $_.W -gt $wa[2] -or $_.Y + $_.H -gt $wa[3]) })
        Check $id ($up -and $off.Count -eq 0) "at the left edge the buttons are up ($up) and every shown window is inside the work area $($wa -join ',')$(if ($off) { ' - outside: ' + (($off | ForEach-Object { Format-LiveWindow $_ }) -join ' | ') })"
        $null = Send-PbDrive $ov 'hover -' -SettleMs 3000
        $key = $rows[0].key
        $null = Send-PbDrive $ov "hover $key" -SettleMs 100
        $ok = Wait-PbFor $ov { (Get-LiveUi $ov).drawn.chip -eq $key } 8000
        $cw = Get-PbWin $ov 3 -Visible
        $st = Get-PbWin $ov 0 -Visible
        Check $id ($ok -and $cw -and $st -and $cw.X -ge $wa[0] -and $cw.X + $cw.W -le $wa[2] -and $cw.Y -ge $wa[1] -and $cw.Y + $cw.H -le $wa[3] -and $cw.Y -ge $st.Y -and $cw.Y + $cw.H -le $st.Y + $st.H) "the chip on a row at the left edge sits on its tile, on the screen ($(if ($cw) { Format-LiveWindow $cw } else { 'no chip window' }) beside $(if ($st) { Format-LiveWindow $st }))"
        $null = Send-PbDrive $ov 'hover -' -SettleMs 1500
        # the place is kept, and a restart puts it back
        $ok = Wait-PbFor $ov { $s = Get-PbState $ov; $s -and $s.x -eq $p1[0] -and $s.y -eq $p1[1] } 8000 -NoSnap
        $s = Get-PbState $ov
        Check $id $ok "overlay-state.json keeps the place: $($s.x),$($s.y) (drawn $($p1 -join ','))"
        $null = Stop-LiveOverlay $ov
        $ov = Start-LiveOverlay -Sandbox $ov.Sandbox -Exe $script:Exe
        $p2 = @((Get-LiveUi $ov).drawn.pos[0])
        Check $id ($p2[0] -eq $p1[0] -and $p2[1] -eq $p1[1]) "stopped and started again: the stage is at $($p2 -join ',') (was $($p1 -join ','))"
        # the drive's move is the drag's own with no clamp: far past every screen it is where it is told, and a restart brings it back onto the main screen
        $null = Send-PbDrive $ov 'move -6000 0' -SettleMs 1200
        $p3 = @((Get-LiveUi $ov).drawn.pos[0])
        $null = Stop-LiveOverlay $ov
        $ov = Start-LiveOverlay -Sandbox $ov.Sandbox -Exe $script:Exe
        $p4 = @((Get-LiveUi $ov).drawn.pos[0])
        $w = Get-PbWin $ov 0 -Visible
        $log = Read-LiveFile $ov.LogFile
        Check $id ($p3[0] -lt $wa[0] - 1000 -and $w -and $w.X -ge $wa[0] -and $w.X + $w.W -le $wa[2] -and $w.Y -ge $wa[1] -and $log -match 'moved back onto a screen from') "left past every screen at $($p3 -join ','), then restarted: back on the screen at $($p4 -join ',') ($(if ($w) { Format-LiveWindow $w }), the log says it moved it back: $($log -match 'moved back onto a screen from'))"
        Hand $id 'item 21 by hand: dragging the bar with the real mouse to the left edge (the drive''s move is the same code path without the pointer: the panel is not stopped by the edge while dragged, only put back on a screen when it is next placed), a second monitor to the left (a drag across to it, a restart finding it there), and the look of the bar at the edge (golden controls-bar)'
        $null = Stop-LiveOverlay $ov } }

# item 6: a job parked on needs-input, then answered in its chat
$sc['parked-job-row.1'] = @{ What = 'item 6: a job parked on needs-input is an amber row that says it needs you; once something is typed into its chat the job is skipped as answered in the chat, the log says it, the row goes and chatqlist no longer lists it as waiting'; Run = {
        $id = 'parked-job-row.1'
        $rig = New-PbRig 'parkedjob' @{ recent = 3 }
        $chat = New-PbChat $rig 'parked chat' 'pjProj' 6
        $mk = @'
$d = Join-Path $script:ChatRoot 'data'
$null = New-Item -ItemType Directory -Path $d -Force
$lk = [System.IO.File]::Open((Join-Path $d 'watcher.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq '__ID__' -Prompt 'from the phone' *> $null } finally { $lk.Dispose() }
# parked by hand, as a run that was denied a tool leaves it
$f = @(Get-ChildItem -LiteralPath (Join-Path $d 'queue') -Filter '*.json' -File | Sort-Object LastWriteTimeUtc)[-1].FullName
$j = [System.IO.File]::ReadAllText($f, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
$set = @{ state = 'needs-input'; endedAt = (Get-Date).ToUniversalTime().ToString('o'); endLen = (Get-Item -LiteralPath '__PATH__').Length
    result = [pscustomobject]@{ kind = 'needs-input'; reason = 'denied Bash(x)' } }
foreach ($k in $set.Keys) { $j | Add-Member -NotePropertyName $k -NotePropertyValue $set[$k] -Force }
[System.IO.File]::WriteAllText($f, ($j | ConvertTo-Json -Depth 10), (New-Object System.Text.UTF8Encoding $false))
Write-Output ('JOB ' + $j.id + ' ' + $j.seq + ' ' + $j.state)
'@
        $mk = $mk.Replace('__ID__', $chat.Id).Replace('__PATH__', $chat.Path.Replace("'", "''"))
        $r = Invoke-PbPs $rig 'mkjob' $mk -TimeoutSec 120
        $m = [regex]::Match($r.Out, 'JOB (\S+) (\d+) (\S+)')
        Check $id ($m.Success -and $m.Groups[3].Value -eq 'needs-input') "the tool parked a job on needs-input: $($r.Out.Trim()) $($r.Err.Trim())"
        if (-not $m.Success) { Remove-PbRig $rig; return }
        $jid = $m.Groups[1].Value; $seq = $m.Groups[2].Value
        $ov = Start-PbHost $rig @{ disguise = $true }
        $isMine = { param($x) $x -and ([string]$x.id -eq $jid -or [string]$x.jobId -eq $jid -or [string]$x.key -match [regex]::Escape($jid)) }
        $ok = Wait-PbFor $ov { @((Get-PbSnap $rig).rows | Where-Object { & $isMine $_ }).Count -gt 0 } 40000 -NoSnap
        $row = @((Get-PbSnap $rig).rows | Where-Object { & $isMine $_ })[0]
        Check $id ($ok -and $row) "the host lists the parked job as a row: $(if ($row) { ConvertTo-Json $row -Compress -Depth 3 } else { 'none in rows: ' + ((@((Get-PbSnap $rig).rows) | ForEach-Object { ConvertTo-Json $_ -Compress -Depth 2 }) -join ' | ') })"
        $kj = [string]$row.key
        $ok = Wait-PbFor $ov { @((Get-LiveUi $ov).drawn.items) -contains $kj } 20000 -NoSnap
        Check $id $ok "the panel draws it ($kj)"
        $null = Wait-LiveMs $ov 1500
        # the tile's colour as drawn: a few looks over a few seconds (a loaded PC may catch it mid-change), the amber one counts
        foreach ($look in 1..5) {
            $st = Get-PbWin $ov 0 -Visible
            $bm = Save-LiveCapture $st.Hwnd (Join-Path $ov.Sandbox.Shots 'parked.png')
            $b = Get-PbBand $bm 0
            $h = Get-PbHue $b
            $b.Dispose(); $bm.Dispose()
            if ($h.Dominant -eq 'amber') { break }
            Wait-LiveMs $ov 1500
        }
        Check $id ($h.Dominant -eq 'amber' -and [string]$row.stateWords -match 'needs you') "the tile is amber and says '$($row.stateWords)': $($h.Dominant) - $($h.Counts)"
        # something typed into the chat after the job stopped
        $typed = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = 'answered it myself in the chat' }; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().AddSeconds(3).ToString('o'); cwd = $chat.Cwd; sessionId = $chat.Id }
        [IO.File]::AppendAllText($chat.Path, (ConvertTo-Json $typed -Compress -Depth 6) + "`
")
        $qf = Join-Path $rig.Tool "data\queue\$jid.json"
        $ok = Wait-PbFor $ov { (Test-Path -LiteralPath $qf) -and ((Read-LiveFile $qf) | ConvertFrom-Json).state -eq 'skipped' } 120000 -NoSnap
        $j = if (Test-Path -LiteralPath $qf) { (Read-LiveFile $qf) | ConvertFrom-Json } else { $null }
        Check $id ($ok -and $j.result.reason -eq 'answered in the chat') "typed into the chat: the job is $($j.state), reason '$($j.result.reason)'"
        $logs = @(Get-ChildItem -LiteralPath (Join-Path $rig.Tool 'data\logs') -Recurse -File -ErrorAction SilentlyContinue | Where-Object { (Read-LiveFile $_.FullName) -match "job $([regex]::Escape($jid)) skipped: answered in the chat" } | ForEach-Object { $_.Name })
        Check $id ($logs.Count -gt 0) "a log says 'job $jid skipped: answered in the chat' ($($logs -join ', '))"
        $ok = Wait-PbFor $ov { -not (@((Get-PbSnap $rig).rows | Where-Object { [string]$_.key -eq $kj -and [string]$_.status -eq 'needs-input' })) } 30000 -NoSnap
        Check $id $ok "the amber needs-you row is gone from the host's snapshot"
        $ls = Invoke-PbPs $rig 'lsone' 'chatqlist' -TimeoutSec 120
        Check $id ($ls.Out -notmatch 'parked chat[^#]*needs you') "chatqlist does not list it as waiting: $(($ls.Out -split "`
" | Where-Object { $_ -match 'parked chat' } | ForEach-Object { $_.Trim() }) -join ' | ')"
        # no overlay at all: chatqlist itself skips a job whose chat was answered
        Stop-PbHost $rig
        $chat2 = New-PbChat $rig 'parked chat two' 'pjProj2' 6
        # the path first: it holds the chat's id, and with that swapped it would no longer be found
        $mk2 = $mk.Replace($chat.Path.Replace("'", "''"), $chat2.Path.Replace("'", "''")).Replace($chat.Id, $chat2.Id)
        $r2 = Invoke-PbPs $rig 'mkjob2' $mk2 -TimeoutSec 120
        $m2 = [regex]::Match($r2.Out, 'JOB (\S+) (\d+) (\S+)')
        $typed2 = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = 'answered without the overlay' }; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().AddSeconds(3).ToString('o'); cwd = $chat2.Cwd; sessionId = $chat2.Id }
        [IO.File]::AppendAllText($chat2.Path, (ConvertTo-Json $typed2 -Compress -Depth 6) + "`
")
        $ls2 = Invoke-PbPs $rig 'lstwo' 'chatqlist' -TimeoutSec 120
        $qf2 = Join-Path $rig.Tool "data\queue\$($m2.Groups[1].Value).json"
        $j2 = if ($m2.Success -and (Test-Path -LiteralPath $qf2)) { (Read-LiveFile $qf2) | ConvertFrom-Json } else { $null }
        Check $id ($j2 -and $j2.state -eq 'skipped' -and $j2.result.reason -eq 'answered in the chat' -and $ls2.Out -notmatch 'parked chat two[^#]*needs you') "with no overlay running, chatqlist itself skips a job answered in its chat: $($j2.state) (made: $($r2.Out.Trim()) $($r2.Err.Trim())) / $(($ls2.Out -split "`
" | Where-Object { $_ -match 'parked chat two' } | ForEach-Object { $_.Trim() }) -join ' | ')"
        Hand $id 'item 6 by hand: answering from the phone with something the chat''s mode denies, and typing into the chat in a real VS Code window; the logic is collect/tests/jobrow.rs and the Rust tests, the fixtures above stand in for both'
        Remove-PbRig $rig } }

# item 7: the panel at the screen's top and foot, the menu open
$sc['settings-box-placement.1'] = @{ What = 'item 7: with the panel at the screen''s top and at its foot, every row''s chip comes up on the screen (the fifth row too), the menu and its Skin submenu are on the screen, a swiped row''s bin works, an auto cutoff row''s chip is on the screen'; Run = {
        $id = 'settings-box-placement.1'
        $wa = [PbWin]::Work()
        $auto = @{ auto = @{ state = 'armed'; long = 'auto 13:01' } }
        $rows = @((New-LiveRow -Title 'place one' -Status idle -Project 'pb1'), (New-LiveRow -Title 'place two' -Status busy -Project 'pb2' -Prompt 'working'), (New-LiveRow -Title 'place three' -Status waiting -Project 'pb3'),
            (New-LiveRow -Title 'place four' -Status idle -Project 'pb4'), (New-LiveRow -Title 'place auto' -Status cutoff -Project 'pb6' -Extra $auto))
        $ov = Start-PbPanel 'setplace' -Rows $rows -Config @{ maxRows = 10 }
        $inside = { param($w) $w -and $w.X -ge $wa[0] -and $w.Y -ge $wa[1] -and $w.X + $w.W -le $wa[2] -and $w.Y + $w.H -le $wa[3] }
        $swiped = 0
        foreach ($place in 'top', 'foot') {
            $w = Get-PbWin $ov 0 -Visible
            $dy = if ($place -eq 'top') { $wa[1] - $w.Y } else { $wa[3] - ($w.Y + $w.H) - 40 }  # the panel keeps to the rows that fit under its top, so a foot with room for all of them
            $null = Send-PbDrive $ov "move 0 $dy" -SettleMs 1200
            $w = Get-PbWin $ov 0 -Visible
            Check $id (& $inside $w) "panel at the $place of the screen: $(if ($w) { Format-LiveWindow $w }), work area $($wa -join ',') ($(@((Get-LiveUi $ov).drawn.items).Count) items)"
            # a rest on each row: its chip is up with actions, on the screen
            $bad = @()
            # a tile swiped away at the top is gone from the panel by the time it is at the foot: it is not one to rest on
            $shown = @($rows | Where-Object { @((Get-LiveUi $ov).drawn.items) -contains $_.key })
            if ($shown.Count -ne $rows.Count - $swiped) { $bad += "only $($shown.Count) of $($rows.Count) rows are drawn ($swiped swiped away; missing: $((@($rows | Where-Object { $shown -notcontains $_ } | ForEach-Object { $_.title }) -join ', ')))" }
            foreach ($r in $shown) {
                $null = Send-PbDrive $ov "hover $($r.key)" -SettleMs 100
                $up = Wait-PbFor $ov { (Get-LiveUi $ov).drawn.chip -eq $r.key } 8000
                $cw = Get-PbWin $ov 3 -Visible
                if (-not ($up -and (& $inside $cw) -and @((Get-LiveUi $ov).drawn.acts).Count -gt 0)) { $bad += "$($r.title): up $up, $(if ($cw) { Format-LiveWindow $cw } else { 'no window' })" }
                $null = Send-PbDrive $ov 'hover -' -SettleMs 600
            }
            Check $id ($bad.Count -eq 0) "at the $place every one of the $($shown.Count) drawn rows' chips comes up with its actions and is on the screen$(if ($bad) { ' - not: ' + ($bad -join ' | ') })"
            # the auto cutoff row's chip: on the screen, and where it sits against the stage
            $ka = $rows[4].key
            $null = Send-PbDrive $ov "hover $ka" -SettleMs 100
            $up = Wait-PbFor $ov { (Get-LiveUi $ov).drawn.chip -eq $ka } 8000
            $cw = Get-PbWin $ov 3 -Visible
            $st = Get-PbWin $ov 0 -Visible
            Check $id ($up -and (& $inside $cw)) "at the $place the auto row's chip is up and on the screen ($(if ($cw) { Format-LiveWindow $cw } else { 'no chip window' }) against the stage $(if ($st) { Format-LiveWindow $st }))"
            $null = Send-PbDrive $ov 'hover -' -SettleMs 800
            # the menu and its Skin submenu
            $null = Send-PbDrive $ov 'click gear' -SettleMs 600
            $u = Get-LiveUi $ov
            $n = 0
            while ($u.drawn.menu.open -and @($u.drawn.menu.lit)[0] -ne 'skin' -and $n -lt 14) { $null = Send-PbDrive $ov 'menu-key down' -SettleMs 200; $u = Get-LiveUi $ov; $n++ }
            $null = Send-PbDrive $ov 'menu-key right' -SettleMs 500
            $u = Get-LiveUi $ov
            if (-not $u.drawn.menu.sub) { $null = Send-PbDrive $ov 'menu-key right' -SettleMs 1200; $u = Get-LiveUi $ov }
            $levels = @(14..15 | Where-Object { @($u.drawn.visible)[$_] })
            $wins = @($levels | ForEach-Object { Get-PbWin $ov $_ -Visible })
            $out = @($wins | Where-Object { -not (& $inside $_) })
            Check $id ($u.drawn.menu.open -and $levels.Count -ge 2 -and $wins.Count -eq $levels.Count -and $out.Count -eq 0 -and $u.drawn.menu.sub) "at the $place the menu and its Skin submenu are open ($($levels.Count) menu windows, lit $(@($u.drawn.menu.lit) -join '/'), sub $($u.drawn.menu.sub)) and every one of them is on the screen$(if ($out) { ' - outside: ' + (($out | ForEach-Object { Format-LiveWindow $_ }) -join ' | ') })"
            $null = Send-PbDrive $ov 'menu-close' -SettleMs 500
            # the bin on a swiped tile still takes its click
            $kd = @($rows[3], $rows[0])[$swiped].key
            Invoke-PbSwipeOpen $ov $kd 120
            $null = Send-PbDrive $ov 'bin-click' -SettleMs 400
            $ok = Wait-PbFor $ov { Test-PbCmd $ov "(?m) delete $([regex]::Escape($kd))$" } 6000
            Check $id $ok "at the $place a swiped tile's red block sends 'delete $kd'"
            $swiped++
            # the rows close up before the panel is moved again
            $left = $rows.Count - $swiped
            $null = Wait-PbFor $ov { @((Get-LiveUi $ov).drawn.items).Count -eq $left } 10000
            Wait-LiveMs $ov 2500
        }
        Hand $id 'item 7 by hand: how the menu and the chips look against the screen''s edge at 125 % and 150 % scaling, and a second monitor above or below; the placement is the goldens menu-*.png and chip-continue-opening-light.png (overlay-scene.ps1 goldens.1) and the cargo tests in panel.rs, popup.rs and chip.rs'
        $null = Stop-LiveOverlay $ov } }

# @@SCENARIOS@@

# the exe found or built once, before any scenario: a build inside one
# outlasts its ping copy standing in for a VS Code window's host (900 s),
# and the host then finds it gone. Pinned, nothing rebuilds mid-run either.
if (-not $List) { $script:Exe = Get-LiveOverlayExe -Exe $script:Exe }
try { $code = Invoke-LiveScenarios -Script 'overlay-panel-b' -Scenarios $sc -Only $Only -List:$List }
finally { Stop-PbAll }
exit $code
