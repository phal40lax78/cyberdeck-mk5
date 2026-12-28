<#
The Settings window's Phone alerts pages end to end with no real input
(TESTING.md, docs/phone-setup-slint-spec.md, 10.4;
docs/settings-window-spec.md): the release chatq-overlay.exe as
`--settings phone --root <root>`, its window cloaked (CHATQ_CLOAK) and never
in front (CHATQ_NOFRONT), driven through CHATQ_SETTINGS_DRIVE
(native/overlay/src/phone/drive.rs has the grammar: lines acted on through
Slint's own dispatch_event and callbacks, never a real key or mouse), and read
back through `text <id>` files in data/drive-text. Every flow that would send
runs on CHATQ_PHONE_OPS_FAKE (a folder of canned answers and a calls.jsonl of
what was asked, secrets masked); `read` and `save` of the first-run and
no-secret checks run on the real PowerShell helper, over a sandbox root (the
loader and src/ copied in, since data/ is beside the script) and a config with
no channel, so nothing is sent. The window is only ever sent WM_CLOSE (a
message) and asked questions (its place, its styles, whether it is cloaked or
in front). A scenario is one window, started and ended in turn. -Data is a
folder named data (one that is not gets a data inside it): the sandbox root is
its parent. It stops only the processes it started.

L-exit-69-on-no-window runs on CHATQ_SETTINGS_NO_WINDOW, the seam that fails
the window's making. The QR and listener features (spec 7) run on the fake as
well: the QR code and its readback, Forget and Cancel, the countdown and expiry
line, the listener line. L-old-phone-line-opens-none starts the old command line,
`--phone <data>`, which opens no window.
#>
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Data)
$ErrorActionPreference = 'Stop'
$Exe = [IO.Path]::GetFullPath($Exe)
$Data = [IO.Path]::GetFullPath($Data).TrimEnd('\')
if ((Split-Path $Data -Leaf) -ne 'data') { $Data = Join-Path $Data 'data' }
$Root = Split-Path $Data -Parent
$Repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
# the root is wiped for a clean run: only one that is the repo's own or above it
# is refused outright, and only an empty one or one this script marked is wiped
$marker = '.phone-loopback-sandbox'
$repoFull = $Repo.TrimEnd('\') + '\'
if ($Root -eq [IO.Path]::GetPathRoot($Root) -or $repoFull.StartsWith($Root.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw "-Data would make $Root the sandbox root: it is the repo, above it or a drive root"
}
if (Test-Path -LiteralPath $Root) {
    if (-not (Test-Path -LiteralPath (Join-Path $Root $marker)) -and (Get-ChildItem -LiteralPath $Root -Force | Select-Object -First 1)) {
        throw "$Root is not empty and holds no $marker (a sandbox this script made): not wiping it"
    }
    Remove-Item -LiteralPath $Root -Recurse -Force
}
New-Item -ItemType Directory -Force $Data | Out-Null
New-Item -ItemType File -Force (Join-Path $Root $marker) | Out-Null
# the sandbox root: the loader and src/ beside data/, which is where the real
# helper finds them and the data it works on
Copy-Item -LiteralPath (Join-Path $Repo 'Chat-Session-Agent-Mk5.ps1') $Root
Copy-Item -LiteralPath (Join-Path $Repo 'src') (Join-Path $Root 'src') -Recurse
$drive = Join-Path $Data 'drive'
$fake = Join-Path $Data 'fake'
$textDir = Join-Path $Data 'drive-text'
# the phone ops' lines; the window's own starts and refusals are in setup.log
$logFile = Join-Path $Data 'logs\phone-setup.log'
$setupLog = Join-Path $Data 'logs\setup.log'
$script:pass = 0
$script:fail = 0
$script:started = @()
$script:winTitle = 'Cyberdeck Mk.5 - Settings'
function Check([string]$Name, [bool]$Ok, [string]$Detail = '') {
    if ($Ok) { $script:pass++; "PASS $Name" } else { $script:fail++; "FAIL $Name : $Detail" }
}
function Wait-For([scriptblock]$Ok, [int]$Ms = 5000) {
    $t = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $Ok) -and $t.ElapsedMilliseconds -lt $Ms) { Start-Sleep -Milliseconds 100 }
    [bool](& $Ok)
}
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class PhWin {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr h, int i);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int v, int size);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    // the biggest visible top-level window of a process
    public static IntPtr Of(int pid) {
        IntPtr best = IntPtr.Zero; long area = 0;
        EnumWindows((h, l) => {
            uint p; RECT r;
            GetWindowThreadProcessId(h, out p);
            if (p == pid && IsWindowVisible(h) && GetWindowRect(h, out r)) {
                long a = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
                if (a > area) { area = a; best = h; }
            }
            return true;
        }, IntPtr.Zero);
        return best;
    }
    public static string Title(IntPtr h) { var s = new StringBuilder(256); GetWindowTextW(h, s, 256); return s.ToString(); }
    // how many windows of this process carry exactly this title (the restore
    // finds them by it); a phone dialog of the user's own is not counted
    public static int Titled(int pid, string title) {
        int n = 0;
        EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && Title(h) == title) n++; return true; }, IntPtr.Zero);
        return n;
    }
    public static bool Iconic(IntPtr h) { return IsIconic(h); }
    public static bool Cloaked(IntPtr h) { int v; return DwmGetWindowAttribute(h, 14, out v, 4) == 0 && v != 0; }
    public static bool InFront(IntPtr h) { return GetForegroundWindow() == h; }
    public static void Close(IntPtr h) { PostMessageW(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
    public static int Style(IntPtr h) { return GetWindowLongW(h, -16); }
    // WS_EX_TOOLWINDOW (0x80) would take the taskbar button away
    public static int ExStyle(IntPtr h) { return GetWindowLongW(h, -20); }
    public static int[] Size(IntPtr h) { RECT r; GetWindowRect(h, out r); return new[] { r.Right - r.Left, r.Bottom - r.Top }; }
}
'@

function Write-Utf8([string]$Path, [string]$Text) {
    New-Item -ItemType Directory -Force (Split-Path $Path -Parent) | Out-Null
    [IO.File]::WriteAllText($Path, $Text, [Text.UTF8Encoding]::new($false))
}
function Get-Iso([int]$Seconds = 0) { [DateTimeOffset]::Now.AddSeconds($Seconds).ToString('o') }

# --- the fake's answers (spec 4.1: <op>.json, or <op>-<n>.json for the n-th call)
function New-Form([hashtable]$With = @{}) {
    $f = [ordered]@{
        hasKey = $false; device = ''; deviceName = ''; devices = @()
        allEvents = @('started', 'needs input', 'done', 'failed', 'limited')
        events = @('started', 'needs input', 'done', 'failed', 'limited')
        quiet = '5'; present = $false; live = $true; toast = $true
        replyOn = $false; replyFresh = $true; trustJoin = $false
        permit = $false; permitWait = 10; ask = $true
        full = $true; compose = $true; listen = $false; tunnel = ''
        hasTopic = $false; hasToken = $false; server = ''; command = ''; commandLinks = $false
        usage = $true; usageAt = '90'; reset = $true
        tasks = $true; taskMin = '30'
        quietHours = $false; from = '00:00'; to = '07:00'; urgent = @('failed')
        say = @(); sayEvents = @('done', 'failed', 'test')
    }
    foreach ($k in $With.Keys) { $f[$k] = $With[$k] }
    $f
}
function New-Reply([hashtable]$With = @{}) {
    $r = [ordered]@{
        linkChannel = $false; phoneChannel = $false; paired = $false; pairId = $null
        until = $null; trusted = $false; qr = $false; status = 'not paired'; candidates = @()
    }
    foreach ($k in $With.Keys) { $r[$k] = $With[$k] }
    $r
}
function Set-Fake([string]$Name, $Fields = @{}) {
    $a = [ordered]@{ ok = $true; code = $null; error = $null; lines = @() }
    foreach ($k in $Fields.Keys) { $a[$k] = $Fields[$k] }
    # written aside and moved in, so a read the window makes at that moment
    # sees the old answer or the new one, never half of one
    $path = Join-Path $fake "$Name.json"
    Write-Utf8 "$path.tmp" (ConvertTo-Json $a -Depth 10 -Compress)
    Move-Item -LiteralPath "$path.tmp" $path -Force
}
function Set-FakeRead($Form, $Reply, [string]$Name = 'read') { Set-Fake $Name @{ form = $Form; reply = $Reply } }
function Set-FakeSave($Form, $Reply, [hashtable]$Next = @{}, $Warn = $null, [string]$Name = 'save', [int]$DelayMs = 0) {
    $n = [ordered]@{ pair = $false; ask = $null; askHeld = $false }
    foreach ($k in $Next.Keys) { $n[$k] = $Next[$k] }
    $f = @{ nothing = $false; warn = $Warn; read = [ordered]@{ form = $Form; reply = $Reply }; next = $n }
    if ($DelayMs) { $f.delayMs = $DelayMs }
    Set-Fake $Name $f
}
function Reset-Fake {
    if (Test-Path -LiteralPath $fake) { Remove-Item -LiteralPath $fake -Recurse -Force }
    New-Item -ItemType Directory -Force $fake | Out-Null
}
# what the fake was asked, in order: each call's JSON, secrets masked
function Get-Calls {
    $f = Join-Path $fake 'calls.jsonl'
    if (-not (Test-Path -LiteralPath $f)) { return @() }
    $s = [IO.File]::Open($f, 'Open', 'Read', 'ReadWrite, Delete')
    try { $t = ([IO.StreamReader]::new($s)).ReadToEnd() } finally { $s.Dispose() }
    @($t -split "`n" | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json })
}
function Get-CallOps { @(Get-Calls | ForEach-Object { $_.op }) }
function Get-Log([string]$File = $logFile) {
    if (-not (Test-Path -LiteralPath $File)) { return '' }
    $s = [IO.File]::Open($File, 'Open', 'Read', 'ReadWrite, Delete')
    try { ([IO.StreamReader]::new($s)).ReadToEnd() } finally { $s.Dispose() }
}

# --- the window
# $Fake: the folder of answers (CHATQ_PHONE_OPS_FAKE), or none for the real helper
function Start-Phone([switch]$Real, [hashtable]$Extra = @{}) {
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe, ('--settings phone --root "{0}"' -f $Root))
    $psi.UseShellExecute = $false
    foreach ($k in 'CHATQ_CLOAK', 'CHATQ_NOFRONT') { $psi.Environment[$k] = '1' }
    $psi.Environment['CHATQ_SETTINGS_DRIVE'] = $drive
    if ($Real) { $null = $psi.Environment.Remove('CHATQ_PHONE_OPS_FAKE') } else { $psi.Environment['CHATQ_PHONE_OPS_FAKE'] = $fake }
    foreach ($k in $Extra.Keys) { if ($null -eq $Extra[$k]) { $null = $psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$Extra[$k] } }
    Remove-Item -LiteralPath $drive -Force -ErrorAction SilentlyContinue
    $p = [Diagnostics.Process]::Start($psi)
    $script:started += @($p)
    $p
}
function Send-Drive($Lines) {
    $null = Wait-For { -not [IO.File]::Exists($drive) } 8000
    $tmp = "$drive.tmp"
    Write-Utf8 $tmp ((@($Lines) -join "`n") + "`n")
    Move-Item -LiteralPath $tmp $drive -Force
    $null = Wait-For { -not [IO.File]::Exists($drive) } 8000
    Start-Sleep -Milliseconds 150
}
# an element's text as `text <id>` has the window write it: the phone pages'
# ids in phone-<id>.txt, the window's own in settings-<id>.txt
function Get-Text([string]$Id) {
    $kind = if ($Id -cin 'title', 'page', 'sidebar') { 'settings' } else { 'phone' }
    $f = Join-Path $textDir ('{0}-{1}.txt' -f $kind, $Id.Replace(':', '-'))
    Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue
    Send-Drive "text $Id"
    $null = Wait-For { [IO.File]::Exists($f) } 4000
    try { [IO.File]::ReadAllText($f) } catch { $null }
}
# a note: its tone, then its words
function Get-Note([string]$Id) {
    $t = Get-Text $Id
    if ($null -eq $t) { return [pscustomobject]@{ Tone = ''; Text = '' } }
    $i = $t.IndexOf("`n")
    if ($i -lt 0) { return [pscustomobject]@{ Tone = $t; Text = '' } }  # a note with no words
    [pscustomobject]@{ Tone = $t.Substring(0, $i); Text = $t.Substring($i + 1) }
}
function Get-First([string]$Id) { $t = Get-Text $Id; if ($null -eq $t) { '' } else { ($t -split "`n")[0] } }
function Wait-Note([string]$Id, [scriptblock]$Cond, [int]$Ms = 10000) {
    # not named $Ok: Wait-For's own $Ok would shadow it inside the block (dynamic scope)
    $null = Wait-For { $n = Get-Note $Id; & $Cond $n } $Ms
    Get-Note $Id
}
# the window is up: found by its title, past the first read
function Wait-Ready($P, [int]$Ms = 40000) {
    $null = Wait-For { [PhWin]::Of($P.Id) -ne [IntPtr]::Zero } $Ms
    Wait-For { (Get-Note 'Status').Text -ne 'reading the settings...' -and (Get-Note 'Status').Tone -ne '' } $Ms
}
function Stop-Phone($P) {
    if (-not $P.HasExited) {
        $h = [PhWin]::Of($P.Id)
        if ($h -ne [IntPtr]::Zero) { [PhWin]::Close($h) }
        if (-not $P.WaitForExit(8000)) { try { $P.Kill() } catch { } ; $null = $P.WaitForExit(5000) }
    }
}
function Clear-Run {
    Remove-Item -LiteralPath $textDir -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $Data 'logs') -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $Data 'setup') -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $Data 'config.json') -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $Data 'replies.json') -Force -ErrorAction SilentlyContinue
}
$hex32 = '0123456789abcdef0123456789abcdef'
# every note the window has, to be read for words that name a switch
$notes = 'Status', 'DeviceNote', 'TestNote', 'SayNote', 'ReplyStatus', 'PairNote', 'ListenerNote', 'Countdown', 'NtfyServerNote', 'PermitHint'
$switchWords = [regex]'chatnotify|(^|\s)-[A-Z][A-Za-z]+\b'
# every note, on whichever tab holds it (a note on a tab not shown reads hidden); the window is left on Connections
function Get-AllNotes {
    $all = foreach ($t in 'Connections', 'Replies', 'Alerts') {
        Send-Drive ('click Tab' + $t)
        ($notes | ForEach-Object { (Get-Note $_).Text }) -join "`n"
    }
    Send-Drive 'click TabConnections'
    $all -join "`n"
}
# the four secret boxes, all on the Connections tab; the window is left there
$secretBoxes = @('KeyBox', 'NtfyTopicBox', 'NtfyTokenBox', 'CommandBox')
function Get-SecretBoxes { Send-Drive 'click TabConnections'; foreach ($b in $secretBoxes) { Get-First $b } }
function Read-SecretBoxes { Send-Drive 'click TabConnections'; foreach ($b in $secretBoxes) { $null = Get-Text $b } }

try {
    # ------------------------------------------------------------------
    # the real helper: first start on a sandbox with no config at all
    Clear-Run
    $p = Start-Phone -Real
    $up = Wait-Ready $p 60000
    $h = [PhWin]::Of($p.Id)
    $note = Get-Note 'Status'
    $lockFile = Join-Path $Data 'setup\window.up'
    $held = $false
    try { $fs = [IO.File]::Open($lockFile, 'Open', 'ReadWrite', 'None'); $fs.Dispose() } catch { $held = $true }
    Check 'L-opens-and-reads: the window is made, titled as the dialog was, cloaked and not in front' (
        $up -and $h -ne [IntPtr]::Zero -and [PhWin]::Title($h) -eq $script:winTitle -and [PhWin]::Cloaked($h) -and -not [PhWin]::InFront($h)) "up $up hwnd $h title $(if ($h -ne [IntPtr]::Zero) { [PhWin]::Title($h) }) status $($note.Text)"
    $st = [PhWin]::Style($h)
    $ex = [PhWin]::ExStyle($h)
    $size = [PhWin]::Size($h)
    Check 'L-opens-and-reads: a framed window with minimize and close, resizable, maximizable, 760 wide, on the taskbar' (
        ($st -band 0xC00000) -eq 0xC00000 -and ($st -band 0x20000) -ne 0 -and ($st -band 0x10000) -ne 0 -and ($st -band 0x40000) -ne 0 -and $size[0] -ge 760 -and $size[0] -le 780 -and
        ($ex -band 0x80) -eq 0) "style 0x$($st.ToString('x')) ex 0x$($ex.ToString('x')) size $($size -join 'x')"
    Check 'L-opens-and-reads: window.up is held while it is open' $held "lock $lockFile"
    Check 'L-opens-and-reads: --settings phone opens on Phone alerts, its Connections page' ((Get-Text 'page') -eq 'phone:connections') "page $(Get-Text 'page')"
    # no config at all: the form is the defaults of a first setup
    # the window opens on the Connections tab, each tab read by turn
    $tabAtOpen = Get-Text 'Tab'
    $keyAtOpen = Get-First 'KeyBox'
    $saveAtOpen = Get-First 'SaveBtn'
    $barAtOpen = Get-Text 'Bar'
    Send-Drive 'click TabReplies'
    $replyAtOpen = Get-First 'ReplyBox'
    $askAtOpen = Get-First 'MayPanel:1'
    Send-Drive 'click TabAlerts'
    $toastAtOpen = Get-First 'AlsoPanel:2'
    $ev = (Get-Text 'EventsPanel') -split "`n"
    Send-Drive 'click TabConnections'
    Check 'L-opens-and-reads: the window opens on the Connections tab' ($tabAtOpen -eq 'Connections') "tab $tabAtOpen"
    Check 'L-opens-and-reads: the first read gave the defaults: no key, replies ticked, the questions row on, the save off' (
        $keyAtOpen -eq 'empty' -and $replyAtOpen -eq 'on' -and $askAtOpen -eq 'on' -and
        $saveAtOpen -eq 'disabled' -and $barAtOpen -eq 'hidden' -and $toastAtOpen -eq 'on') "key $keyAtOpen reply $replyAtOpen ask $askAtOpen save $saveAtOpen"
    Check 'L-opens-and-reads: the events come from the backend: a box each, all ticked' ($ev.Count -ge 5 -and -not ($ev | Where-Object { $_ -notmatch '^on enabled' })) ($ev -join '|')
    Check 'L-opens-and-reads: the window says its own title' ((Get-Text 'title') -eq $script:winTitle) ''

    # a second start finds the window open: it leaves its ask, restores by
    # title and goes (under CHATQ_NOFRONT restore_titled only restores a
    # minimized window, and takes no front)
    $titled = [PhWin]::Titled($p.Id, $script:winTitle)
    $second = Start-Phone -Real
    $gone = $second.WaitForExit(15000)
    Check 'L-second-start-defers: a second start finds the window open, says so in setup.log and ends 0; the first is still the one window of its title' (
        $titled -eq 1 -and $gone -and $second.ExitCode -eq 0 -and (Get-Log $setupLog) -match 'settings is already open' -and -not $p.HasExited -and [PhWin]::Titled($p.Id, $script:winTitle) -eq 1) "titled $titled exit $(if ($gone) { $second.ExitCode } else { 'running' }) log $(Get-Log $setupLog)"
    Stop-Phone $p
    Check 'L-opens-and-reads: the window ends 0 on a close message and lets the lock go' ($p.HasExited -and $p.ExitCode -eq 0) "exit $($p.ExitCode)"
    $freed = $true
    try { $fs = [IO.File]::Open($lockFile, 'OpenOrCreate', 'ReadWrite', 'None'); $fs.Dispose() } catch { $freed = $false }
    Check 'L-opens-and-reads: the lock is free after it' $freed ''

    # ------------------------------------------------------------------
    # the ask: an open window on another page turns to the one asked. A home
    # of its own, so the Maintenance page reads nothing of the user's
    Clear-Run; Reset-Fake
    Set-FakeRead (New-Form) (New-Reply)
    $homeDir = Join-Path $Root 'home'
    $homeEnv = @{
        USERPROFILE = $homeDir; HOME = $homeDir
        APPDATA = (Join-Path $homeDir 'AppData\Roaming'); LOCALAPPDATA = (Join-Path $homeDir 'AppData\Local')
        CLAUDE_CONFIG_DIR = (Join-Path $homeDir '.claude'); CODEX_HOME = (Join-Path $homeDir '.codex')
    }
    New-Item -ItemType Directory -Force $homeDir | Out-Null
    $p = Start-Phone -Extra $homeEnv
    $null = Wait-Ready $p
    Send-Drive 'page export'
    $away = Get-Text 'page'
    $held = $false
    try { $fs = [IO.File]::Open($lockFile, 'Open', 'ReadWrite', 'None'); $fs.Dispose() } catch { $held = $true }
    $second = Start-Phone -Extra $homeEnv
    $gone = $second.WaitForExit(15000)
    $null = Wait-For { (Get-Text 'page') -like 'phone:*' } 8000
    $back = Get-Text 'page'
    Check 'L-ask-switches-page: window.up is held on a Maintenance page, and a second --settings phone turns the open window back to Phone alerts' (
        $away -eq 'export' -and $held -and $gone -and $second.ExitCode -eq 0 -and $back -like 'phone:*' -and -not $p.HasExited) "away $away held $held exit $(if ($gone) { $second.ExitCode } else { 'running' }) back $back"
    Stop-Phone $p

    # ------------------------------------------------------------------
    # the fake: the first setup, a key pasted as a URL, Enter, Find, the test
    Clear-Run; Reset-Fake
    $dev = @(
        [ordered]@{ id = 'aaaa1111'; name = 'Pixel 8'; model = 'Pixel 8'; type = 'android' },
        [ordered]@{ id = 'bbbb2222'; name = 'Tablet'; model = ''; type = 'android' })
    Set-FakeRead (New-Form) (New-Reply)
    Set-Fake 'devices' @{ devices = $dev }
    $savedForm = New-Form @{ hasKey = $true; device = 'aaaa1111'; deviceName = 'Pixel 8'; replyFresh = $false; replyOn = $true; devices = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8'; model = ''; type = 'android' }) }
    Set-FakeSave $savedForm (New-Reply @{ linkChannel = $true; phoneChannel = $true })
    Set-Fake 'test' @{ sent = $true }
    $p = Start-Phone
    $up = Wait-Ready $p
    Check 'L-first-setup: opens on the fake: status past reading, no key' ($up -and (Get-First 'KeyBox') -eq 'empty') "up $up"
    Check 'L-first-setup: the first read asks the backend nothing but read' ((Get-CallOps) -join ',' -eq 'read') ((Get-CallOps) -join ',')
    # the first focus is the key box (B5): a typed key lands in it
    Send-Drive "type key-not-hex"
    Check 'L-first-setup: with no key saved the key box has the keys (B5): typed text lands in it, masked in the readback' (
        (Get-Text 'KeyBox') -eq "filled`nenabled") "key $(Get-Text 'KeyBox')"
    Check 'L-first-setup: a typed key makes the form dirty: Save on' ((Get-First 'SaveBtn') -eq 'enabled') ''
    # the tabs: the strip names the shown one and dots the Connections tab for the typed key; the other tabs' controls read hidden
    $tp = Get-Text 'TabConnections'
    Check 'L-tabs: the Connections tab is shown and dotted by the typed key; a control of another tab reads hidden' (
        $tp -eq "shown`nchanged`nConnections" -and (Get-Text 'ReplyBox') -eq 'hidden' -and (Get-Text 'EventsPanel') -eq 'hidden' -and (Get-Text 'SayPanel') -eq 'hidden' -and (Get-Text 'PairBtn') -eq 'hidden' -and (Get-Text 'TunnelBox') -eq 'hidden') "tab $tp"
    Send-Drive 'key ctrl+tab'
    $t1 = Get-Text 'Tab'
    Send-Drive 'key ctrl+tab'
    $t2 = Get-Text 'Tab'
    Send-Drive 'key ctrl+shift+tab'
    $t3 = Get-Text 'Tab'
    Send-Drive 'key ctrl+pageup'
    $t4 = Get-Text 'Tab'
    Check 'L-tabs: Ctrl+Tab and Ctrl+PageUp cycle the tabs: Replies, Alerts, back with Shift to Replies, back to Connections' ("$t1,$t2,$t3,$t4" -eq 'Replies,Alerts,Replies,Connections') "$t1,$t2,$t3,$t4"
    # the tunnel box is on Replies (no fold), the relay box on Connections: each reads hidden on the other tab
    Send-Drive 'click TabReplies'
    $tunnel1 = Get-Text 'TunnelBox'
    $relay1 = Get-Text 'RelayBox'
    Send-Drive 'click TabConnections'
    $relay2 = Get-Text 'RelayBox'
    $tunnel2 = Get-Text 'TunnelBox'
    Check 'L-tabs: the tunnel box is on Replies and the relay box on Connections, each hidden on the other' (
        $tunnel1 -eq "`nenabled" -and $relay1 -eq 'hidden' -and $relay2 -eq "`nenabled" -and $tunnel2 -eq 'hidden') "$tunnel1 | $relay1 | $relay2 | $tunnel2"
    # a reply tick is ticked on a first setup
    Send-Drive 'click TabReplies'
    $replyTick = Get-First 'ReplyBox'
    Send-Drive @('click TabConnections', 'focus KeyBox')
    Check 'L-first-setup: the reply box is ticked (Replies tab)' ($replyTick -eq 'on') "reply $replyTick"
    # Enter finds
    Send-Drive 'key enter'
    $null = Wait-For { (Get-CallOps) -contains 'devices' } 8000
    $n = Wait-Note 'DeviceNote' { param($x) $x.Text -match '^Found' }
    Check 'L-enter-finds: Enter in the key box asks for the devices; the answer lists them, the note counts them' (
        (Get-CallOps) -contains 'devices' -and $n.Text -match '^Found 2 devices\. Tick where alerts go\.$' -and $n.Tone -eq 'ok') "ops $((Get-CallOps) -join ',') note $($n.Text)"
    $rows = (Get-Text 'DevicePanel') -split "`n"
    Check 'L-find-devices: the devices are listed one a row, none ticked (two real ones), the form the WPF window had' (
        $rows.Count -eq 5 -and $rows[0] -match "^off enabled`tPixel 8$" -and $rows[1] -match "^off enabled`tTablet$" -and -not ($rows | Where-Object { $_ -notmatch '^off enabled' })) ($rows -join '|')
    $c = Get-Calls | Where-Object { $_.op -eq 'devices' } | Select-Object -First 1
    Check 'L-find-devices: the key went to the backend (as typed), and the call log holds none of it' ($c.key -eq '<filled>' -and -not (Get-Content -LiteralPath (Join-Path $fake 'calls.jsonl') -Raw).Contains('key-not-hex')) ''
    # Find devices again: the button says it is busy while the answer is out
    Set-Fake 'devices-2' @{ devices = $dev; delayMs = 2500 }
    Send-Drive 'click FindBtn'
    $busy = Wait-For { (Get-Text 'FindBtn') -match "^disabled`nFinding\.\.\.$" } 4000
    $n = Wait-Note 'DeviceNote' { param($x) $x.Text -match '^Found' } 12000
    Check 'L-find-devices: Find devices reads Finding... and is off while the lookup runs, and is back after' (
        $busy -and (Get-Text 'FindBtn') -match "^enabled`nFind devices$") "busy $busy btn $(Get-Text 'FindBtn')"
    Send-Drive 'tick DevicePanel:0 on'
    $n = Get-Note 'DeviceNote'
    Check 'L-find-devices: a device ticked is ticked' ((Get-Text 'DevicePanel:0') -eq "on`nenabled") (Get-Text 'DevicePanel')
    # a sixth is not the case with two; a group is exclusive in the model's tests
    # Send test saves first, then sends
    Send-Drive 'click TestBtn'
    $null = Wait-For { (Get-CallOps) -contains 'test' } 10000
    $tn = Wait-Note 'TestNote' { param($x) $x.Text -eq 'sent - check your phone' }
    $ops = Get-CallOps
    Check 'L-test-saves-then-sends: the save goes first, then the test; the note says it went' (
        ($ops -join ',') -match 'read,devices,devices,save,test' -and $tn.Text -eq 'sent - check your phone' -and $tn.Tone -eq 'ok') "ops $($ops -join ',') note $($tn.Text)"
    $sv = Get-Calls | Where-Object { $_.op -eq 'save' } | Select-Object -First 1
    Check 'L-first-setup: the save carries the form as typed and the device ticked, the key masked, and does not pair' (
        $sv.form.key -eq '<filled>' -and $sv.pair -eq $false -and @($sv.form.devices | Where-Object { $_.ticked }).Count -eq 1 -and $sv.form.devices[0].id -eq 'aaaa1111') (ConvertTo-Json $sv -Depth 6 -Compress)
    $st = Wait-Note 'Status' { param($x) $x.Text -match '^saved \d\d:\d\d$' }
    Check 'L-first-setup: Status says saved HH:mm (ok) and the key box is empty again, the form clean' (
        $st.Text -match '^saved \d\d:\d\d$' -and $st.Tone -eq 'ok' -and (Get-First 'KeyBox') -eq 'empty' -and (Get-First 'SaveBtn') -eq 'disabled') "status $($st.Text) key $(Get-First 'KeyBox') save $(Get-First 'SaveBtn')"
    Stop-Phone $p

    # ------------------------------------------------------------------
    # a pasted push URL: the key comes out of it (B6)
    Clear-Run; Reset-Fake
    Set-FakeRead (New-Form) (New-Reply)
    Set-Fake 'devices' @{ devices = $dev }
    $p = Start-Phone
    $null = Wait-Ready $p
    $url = "https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?apikey=$hex32&deviceId=bbbb2222&text=x"
    Send-Drive "set KeyBox $url"
    $s = Wait-Note 'Status' { param($x) $x.Text -match 'took the key out' }
    $n = Wait-Note 'DeviceNote' { param($x) $x.Text -match '^Found' }
    $rows = (Get-Text 'DevicePanel') -split "`n"
    Check 'L-key-paste-url: a pasted push URL leaves the key in the box, says so, looks the devices up at once and ticks the device the URL named' (
        $s.Text -eq 'took the key out of the URL you pasted' -and (Get-Text 'KeyBox') -eq "filled`nenabled" -and $n.Text -match '^Found 2 devices' -and $rows[1] -match '^on enabled' -and $rows[0] -match '^off ') "status $($s.Text) note $($n.Text) rows $($rows -join '|')"
    $c = Get-Calls | Where-Object { $_.op -eq 'devices' } | Select-Object -First 1
    Check 'L-key-paste-url: the lookup was asked with the bare key, never the URL' (-not (Get-Content -LiteralPath (Join-Path $fake 'calls.jsonl') -Raw).Contains('appspot') -and $c.key -eq '<filled>') ''
    Stop-Phone $p

    # ------------------------------------------------------------------
    # the keys: Ctrl+S saves with a saved key and no click first; Esc closes a clean form, and asks of a dirty one
    Clear-Run; Reset-Fake
    $paired = New-Form @{ hasKey = $true; device = 'aaaa1111'; deviceName = 'Pixel 8'; replyFresh = $false; replyOn = $true; devices = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8'; model = ''; type = 'android' }) }
    $pairedReply = New-Reply @{ linkChannel = $true; phoneChannel = $true; paired = $true; status = 'paired with Pixel 8' }
    Set-FakeRead $paired $pairedReply
    $cleanSaved = New-Form @{ hasKey = $true; device = 'aaaa1111'; deviceName = 'Pixel 8'; replyFresh = $false; replyOn = $true; present = $true; devices = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8'; model = ''; type = 'android' }) }
    Set-FakeSave $cleanSaved $pairedReply
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive 'key ctrl+s'
    $n = Get-Note 'Status'
    Check 'L-ctrl-s-saves: Ctrl+S on a clean form is not gated: Status says nothing to save (dim)' ($n.Text -eq 'nothing to save' -and $n.Tone -eq 'dim' -and (Get-CallOps) -join ',' -eq 'read') "status $($n.Text) ops $((Get-CallOps) -join ',')"
    Send-Drive @('click TabAlerts', 'tick AtPcPanel:0 on')
    Check 'L-ctrl-s-saves: a tick makes the form dirty: Save on' ((Get-First 'SaveBtn') -eq 'enabled' -and (Get-First 'AtPcPanel:0') -eq 'on') ''
    Send-Drive 'key ctrl+s'
    $st = Wait-Note 'Status' { param($x) $x.Text -match '^saved \d\d:\d\d$' }
    Check 'L-ctrl-s-saves: Ctrl+S saves (with no click in the window first), the form is clean after' (
        $st.Text -match '^saved' -and (Get-CallOps) -contains 'save' -and (Get-First 'SaveBtn') -eq 'disabled') "status $($st.Text) ops $((Get-CallOps) -join ',')"
    Send-Drive 'key esc'
    $gone = $p.WaitForExit(8000)
    Check 'L-esc: Esc on a clean form closes the window at once, exit 0' ($gone -and $p.ExitCode -eq 0) "exited $gone"

    # a dirty form: Esc asks, Esc again hides the bar, the X asks again, Discard closes
    Clear-Run; Reset-Fake
    Set-FakeRead $paired $pairedReply
    Set-FakeSave $cleanSaved $pairedReply
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive @('click TabAlerts', 'tick AtPcPanel:0 on')
    Send-Drive 'key esc'
    $bar1 = Get-Text 'Bar'
    Send-Drive 'key esc'
    $bar2 = Get-Text 'Bar'
    Check 'L-esc: on a dirty form Esc shows the bar, the next Esc hides it, and the window stays' ($bar1 -eq 'shown' -and $bar2 -eq 'hidden' -and -not $p.HasExited) "bar $bar1 then $bar2"
    $h = [PhWin]::Of($p.Id)
    [PhWin]::Close($h)
    $null = Wait-For { (Get-Text 'Bar') -eq 'shown' } 5000
    Check 'L-close-dirty-shows-bar: the title bar X (WM_CLOSE) on a dirty form shows the bar and the window stays' ((Get-Text 'Bar') -eq 'shown' -and -not $p.HasExited -and (Get-First 'BarSave') -eq 'enabled') ''
    Send-Drive 'click BarKeep'
    Check 'L-close-dirty-shows-bar: Keep editing hides it again' ((Get-Text 'Bar') -eq 'hidden') ''
    Send-Drive 'click CloseBtn'
    Check 'L-close-dirty-shows-bar: the Close button on a dirty form shows it too' ((Get-Text 'Bar') -eq 'shown') ''
    Send-Drive 'click BarDiscard'
    $gone = $p.WaitForExit(8000)
    Check 'L-bar-discard-closes: Discard closes at once with nothing saved' ($gone -and $p.ExitCode -eq 0 -and (Get-CallOps) -join ',' -eq 'read') "ops $((Get-CallOps) -join ',')"

    Clear-Run; Reset-Fake
    Set-FakeRead $paired $pairedReply
    Set-FakeSave $cleanSaved $pairedReply
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive @('click TabAlerts', 'tick AtPcPanel:0 on')
    Send-Drive 'close'
    Check 'L-bar-save-closes: the drive close asks like the X: the bar is up' ((Get-Text 'Bar') -eq 'shown') ''
    Send-Drive 'click BarSave'
    $gone = $p.WaitForExit(15000)
    Check 'L-bar-save-closes: Save and close saves, then closes, exit 0' ($gone -and $p.ExitCode -eq 0 -and (Get-CallOps) -contains 'save') "exited $gone ops $((Get-CallOps) -join ',')"

    # ------------------------------------------------------------------
    # Pair phone: the save carries the pairing, the alert goes, the answer waits for a code, Confirm pairs
    Clear-Run; Reset-Fake
    $freshForm = New-Form @{ hasKey = $true; device = 'aaaa1111'; deviceName = 'Pixel 8'; replyFresh = $true; replyOn = $false; devices = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8'; model = ''; type = 'android' }) }
    $freshReply = New-Reply @{ linkChannel = $true; phoneChannel = $true }
    $until = Get-Iso 900
    $waitingReply = New-Reply @{ linkChannel = $true; phoneChannel = $true; pairId = 'pairidabcd'; until = $until; status = 'waiting for the phone' }
    $replyOnForm = New-Form @{ hasKey = $true; device = 'aaaa1111'; deviceName = 'Pixel 8'; replyFresh = $false; replyOn = $true; devices = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8'; model = ''; type = 'android' }) }
    Set-FakeRead $freshForm $freshReply 'read-1'
    $cand = [ordered]@{ id = 'cand-one'; label = 'a phone'; code = '123 456'; at = (Get-Iso -30) }
    $waitingCand = New-Reply @{ linkChannel = $true; phoneChannel = $true; pairId = 'pairidabcd'; until = $until; status = 'waiting for the phone'; candidates = @($cand) }
    Set-FakeRead $replyOnForm $waitingCand 'read-2'
    Set-FakeRead $replyOnForm $waitingCand 'read'
    Set-FakeSave $replyOnForm $waitingReply @{ pair = $true }
    Set-Fake 'pair' @{ sent = $true; until = $until; trusted = $false; paired = $false; watcher = $null }
    Set-Fake 'confirm' @{ label = 'a phone'; sent = $true }
    $p = Start-Phone
    $null = Wait-Ready $p
    $pairReplyTick = $null
    Send-Drive 'click TabReplies'
    $pairReplyTick = Get-First 'ReplyBox'
    Check 'L-pair-sends: first setup with a key saved: the reply box is ticked and the Pair button is on' ($pairReplyTick -eq 'on' -and (Get-First 'PairBtn') -eq 'enabled') ''
    Send-Drive 'click PairBtn'
    $null = Wait-For { (Get-CallOps) -contains 'pair' } 12000
    $pn = Wait-Note 'PairNote' { param($x) $x.Text -match '^sent' }
    # the files its poll reads now say what the fake's reads say: a pairing
    # waits and one answer is in. Without them each poll finds no pairing and
    # empties the answers on show until the next read puts them back, and a
    # click on Confirm in that gap does nothing
    $cfgPairing = [ordered]@{ reply = [ordered]@{ on = $true; pairing = [ordered]@{ id = 'pairidabcd'; expires = $until } } } | ConvertTo-Json -Depth 5 -Compress
    Write-Utf8 (Join-Path $Data 'config.json') $cfgPairing
    $repliesCand = [ordered]@{ pairCandidates = @([ordered]@{ id = $cand.id; pid = 'pairidabcd'; d = 'stand-in'; label = $cand.label; code = '123456'; at = $cand.at; expires = $until }) } | ConvertTo-Json -Depth 5 -Compress
    Write-Utf8 (Join-Path $Data 'replies.json') $repliesCand
    $ops = Get-CallOps
    Check 'L-pair-sends: Pair phone saves with the pairing asked, then sends the alert; the note says to tap it and confirm the code here' (
        $ops[1] -eq 'save' -and $ops[2] -eq 'pair' -and $pn.Text -eq 'sent - tap it on the phone, then Pair; confirm its code here' -and $pn.Tone -eq 'ok') "ops $($ops -join ',') note $($pn.Text)"
    $sv = Get-Calls | Where-Object { $_.op -eq 'save' } | Select-Object -First 1
    Check 'L-pair-sends: the save said pair, with the reply box ticked' ($sv.pair -eq $true -and $sv.form.replyOn -eq $true) (ConvertTo-Json $sv -Depth 5 -Compress)
    $null = Wait-For { (Get-Text 'CandPanel') -match '123 456' } 8000
    $cand1 = (Get-Text 'CandPanel') -split "`t"
    Check 'L-confirm: the answer that came in is listed with its code, its label and the Confirm button' (
        $cand1[0] -eq '123 456' -and $cand1[1] -match 'a phone' -and (Get-Text 'Confirm:cand-one') -match '^enabled') "cands $(Get-Text 'CandPanel')"
    Send-Drive 'click Confirm:cand-one'
    $null = Wait-For { (Get-CallOps) -contains 'confirm' } 8000
    $cf = Get-Calls | Where-Object { $_.op -eq 'confirm' } | Select-Object -First 1
    $st = Wait-Note 'Status' { param($x) $x.Text -match '^paired with' }
    Check 'L-confirm: Confirm sends the answer''s id; Status says paired with the label (ok)' ($cf.id -eq 'cand-one' -and $st.Text -eq 'paired with a phone' -and $st.Tone -eq 'ok') "call $(ConvertTo-Json $cf -Compress) status $($st.Text)"
    Stop-Phone $p

    # a pairing waits; the file turns to paired during the wait (B24)
    Clear-Run; Reset-Fake
    $until = Get-Iso 900
    $cfgWaiting = [ordered]@{ reply = [ordered]@{ on = $true; pairing = [ordered]@{ id = 'pairidabcd'; expires = $until } } } | ConvertTo-Json -Depth 5 -Compress
    Write-Utf8 (Join-Path $Data 'config.json') $cfgWaiting
    $w = New-Reply @{ linkChannel = $true; phoneChannel = $true; pairId = 'pairidabcd'; until = $until; status = 'waiting for the phone' }
    Set-FakeRead $replyOnForm $w 'read-1'
    Set-FakeRead $replyOnForm $pairedReply 'read'
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive 'click TabReplies'
    Check 'L-paired-from-file: a pairing the file shows waiting is shown waiting' ((Get-Note 'ReplyStatus').Text -match 'waiting|pairing') "reply $((Get-Note 'ReplyStatus').Text)"
    $cfgPaired = [ordered]@{ reply = [ordered]@{ on = $true; key = 'sealed-key-stand-in' } } | ConvertTo-Json -Depth 5 -Compress
    Write-Utf8 (Join-Path $Data 'config.json') $cfgPaired
    $st = Wait-Note 'Status' { param($x) $x.Text -eq 'the phone is paired' } 12000
    Check 'L-paired-from-file: the file turned to paired during the wait: the window reads it and Status says the phone is paired (ok), the pair note empty' (
        $st.Text -eq 'the phone is paired' -and $st.Tone -eq 'ok' -and (Get-Note 'PairNote').Text -eq '') "status $($st.Text) pair $((Get-Note 'PairNote').Text) reply $((Get-Note 'ReplyStatus').Text)"
    Stop-Phone $p

    # ------------------------------------------------------------------
    # the new features (spec 7): the QR code, Cancel, the countdown, the expiry line
    Clear-Run; Reset-Fake
    $until = Get-Iso 900
    $qrRows = @(0..24 | ForEach-Object { $y = $_; -join (0..24 | ForEach-Object { if ((($_ * 7) + ($y * 13) + ($_ * $y)) % 3 -eq 0) { '1' } else { '0' } }) })
    $waitingQr = New-Reply @{ linkChannel = $true; phoneChannel = $true; pairId = 'pairidqr12'; until = $until; qr = $true; status = 'waiting for the phone' }
    Set-FakeRead $freshForm $freshReply 'read-1'
    # the window reads again while it waits (the fake's pairing is not in the
    # files its poll looks at, so each read asks for another), and every one of
    # those must see the pairing: the swap to the file Cancel leaves behind is
    # made only once the cancel op has been asked, below
    Set-FakeRead $replyOnForm $waitingQr 'read'
    Set-FakeSave $replyOnForm $waitingQr @{ pair = $true }
    Set-Fake 'pairqr' @{ until = $until; watcher = $null; qr = [ordered]@{ version = 3; size = 25; rows = $qrRows } }
    # the answer is held, so the swap below is in before the read that follows it
    Set-Fake 'cancel' @{ was = $true; delayMs = 1500 }
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive 'click TabReplies'
    Check 'L-qr-shows-and-reads-back: before a pairing the QR code button is on and no code is shown' (
        (Get-Text 'QrBtn') -eq "enabled`nQR code" -and (Get-Text 'QrImage') -eq 'none' -and (Get-Text 'CancelBtn') -eq 'hidden' -and (Get-Text 'ForgetBtn') -eq 'hidden') "qr $(Get-Text 'QrBtn') img $(Get-Text 'QrImage')"
    Send-Drive 'click QrBtn'
    $null = Wait-For { (Get-CallOps) -contains 'pairqr' } 12000
    $null = Wait-For { (Get-Text 'QrImage') -ne 'none' } 8000
    $ops = Get-CallOps
    $hint = (Get-Text 'QrHint') -split "`n"
    Check 'L-qr-shows-and-reads-back: QR code saves with the pairing asked, then makes the code; it reads back as its version and size and nothing else' (
        $ops[1] -eq 'save' -and $ops[2] -eq 'pairqr' -and (Get-Text 'QrImage') -eq 'version 3 size 25') "ops $($ops -join ',') img $(Get-Text 'QrImage')"
    Check 'L-qr-shows-and-reads-back: the two lines under it say scan by HH:mm and to confirm only the phone''s own code' (
        $hint[0] -match '^scan it with the phone''s camera by \d\d:\d\d, then Pair on the page that opens$' -and $hint[1] -eq 'whoever scans it can only ask to pair - confirm only the code your own phone shows') "hint $($hint -join '|')"
    # every text the window can show is read first, so the readback is whole
    foreach ($id in 'Status', 'PairNote', 'Countdown', 'ListenerNote', 'ReplyStatus') { $null = Get-Text $id }
    $tx = (Get-ChildItem -LiteralPath $textDir -File -ErrorAction SilentlyContinue | ForEach-Object { [IO.File]::ReadAllText($_.FullName) }) -join "`n"
    $seen = $tx + "`n" + (Get-Log)
    # the calls file holds only the inputs of ops (the code is an answer), so it is not a witness here
    $hit = @($qrRows | Where-Object { $seen.Contains($_) }) + @($(if ($seen.Contains(($qrRows[0..2] -join ''))) { 'joined' }))
    Check 'L-qr-shows-and-reads-back: none of the code''s rows, whole or joined, is in the readback of every text or in the window log' (
        $seen.Length -gt 0 -and $hit.Count -eq 0) "found $($hit -join ',')"
    $cd = Wait-Note 'Countdown' { param($x) $x.Text -match 'left to answer$' }
    Check 'L-countdown: a pairing that waits shows the time left, dim, as M:SS under 10 minutes or MM:SS from it' (
        $cd.Tone -eq 'dim' -and $cd.Text -match '^(1[0-5]:\d\d|\d:\d\d) left to answer$') "countdown $($cd.Tone) $($cd.Text)"
    Check 'L-cancel: while the pairing waits, Cancel pairing is shown and on, Forget phone is not' (
        (Get-Text 'CancelBtn') -eq "enabled`nCancel pairing" -and (Get-Text 'ForgetBtn') -eq 'hidden') "cancel $(Get-Text 'CancelBtn') forget $(Get-Text 'ForgetBtn')"
    Send-Drive 'click CancelBtn'
    $null = Wait-For { (Get-CallOps) -contains 'cancel' } 8000
    # a read the window made before this point could have shown the pairing
    # gone and hidden the button before the click (the click on a hidden
    # button is dropped); the call is logged when asked, the answer is held
    # 1.5 s, and a read that began before the op ended is dropped
    Set-FakeRead $replyOnForm $freshReply 'read'
    $st = Wait-Note 'Status' { param($x) $x.Text -eq 'pairing cancelled' }
    # the read that follows the op shows the file without the pairing
    $null = Wait-For { (Get-Note 'Countdown').Text -eq '' } 8000
    Check 'L-cancel: Cancel pairing runs the cancel op at once; Status says it, the code, the countdown and the note go' (
        $st.Text -eq 'pairing cancelled' -and $st.Tone -eq 'ok' -and (Get-Text 'QrImage') -eq 'none' -and (Get-Note 'Countdown').Text -eq '' -and (Get-Note 'PairNote').Text -eq '' -and (Get-Text 'CancelBtn') -eq 'hidden') "status $($st.Text) img $(Get-Text 'QrImage') count $((Get-Note 'Countdown').Text) ops $((Get-CallOps) -join ',')"
    Stop-Phone $p

    # a pairing that runs out, and a watcher that is not there
    Clear-Run; Reset-Fake
    Set-FakeRead $freshForm $freshReply 'read-1'
    Set-FakeRead $replyOnForm $waitingReply 'read'
    Set-FakeSave $replyOnForm $waitingReply @{ pair = $true }
    Set-Fake 'pair' @{ sent = $true; until = $until; trusted = $false; paired = $false; watcher = 'no node' }
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive @('click TabReplies', 'click PairBtn')
    $null = Wait-For { (Get-CallOps) -contains 'pair' } 12000
    $pn = Wait-Note 'PairNote' { param($x) $x.Text -match '^sent' }
    $early = (Get-Note 'ListenerNote').Text
    Send-Drive 'clock +25'
    $ln = Wait-Note 'ListenerNote' { param($x) $x.Text -ne '' } 5000
    Check 'L-listener-missing: no watcher holds its lock: nothing is said for the first 20 s, then a warn line with the reason the pairing op gave' (
        $early -eq '' -and $ln.Tone -eq 'warn' -and $ln.Text -eq 'nothing on this PC is reading the answer yet - the watcher did not start: no node' -and $pn.Tone -eq 'ok') "early '$early' line $($ln.Tone) $($ln.Text)"
    Send-Drive 'clock +900'
    $ex = Wait-Note 'Countdown' { param($x) $x.Text -match '^the pairing ran out' } 5000
    Check 'L-countdown: past the time the countdown goes, a warn line says the pairing ran out at HH:mm, and the listener line goes with the wait' (
        $ex.Tone -eq 'warn' -and $ex.Text -match '^the pairing ran out at \d\d:\d\d - nobody confirmed; Pair phone or QR code starts another$' -and (Get-Note 'ListenerNote').Text -eq '' -and (Get-Note 'PairNote').Text -eq '') "expiry $($ex.Tone) $($ex.Text) listener $((Get-Note 'ListenerNote').Text)"
    Stop-Phone $p

    # Forget phone asks first
    Clear-Run; Reset-Fake
    # every read sees the phone paired until the forget op has been asked (as
    # with Cancel above): a read before the click showing it gone would hide
    # the button and the click would do nothing
    Set-FakeRead $paired $pairedReply 'read'
    Set-Fake 'forget' @{ was = $true; delayMs = 1500 }
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive 'click TabReplies'
    Check 'L-forget: a paired phone shows Forget phone, on, and no question yet' (
        (Get-Text 'ForgetBtn') -eq "enabled`nForget phone" -and (Get-Text 'ForgetAsk') -eq 'hidden' -and (Get-Text 'CancelBtn') -eq 'hidden') "forget $(Get-Text 'ForgetBtn') ask $(Get-Text 'ForgetAsk')"
    Send-Drive 'click ForgetBtn'
    Check 'L-forget: the click asks one line first and runs nothing; Esc keeps the phone' (
        (Get-Text 'ForgetAsk') -eq 'shown' -and (Get-Text 'ForgetYes') -eq "enabled`nForget" -and (Get-Text 'ForgetKeep') -eq "enabled`nKeep" -and (Get-CallOps) -join ',' -eq 'read') "ask $(Get-Text 'ForgetAsk') ops $((Get-CallOps) -join ',')"
    Send-Drive 'key esc'
    Check 'L-forget: Esc drops the question and the window stays' ((Get-Text 'ForgetAsk') -eq 'hidden' -and -not $p.HasExited -and (Get-CallOps) -join ',' -eq 'read') ''
    Send-Drive 'click ForgetBtn'
    Send-Drive 'click ForgetKeep'
    Check 'L-forget: Keep drops it too' ((Get-Text 'ForgetAsk') -eq 'hidden' -and (Get-CallOps) -join ',' -eq 'read') ''
    Send-Drive 'click ForgetBtn'
    Send-Drive 'click ForgetYes'
    $null = Wait-For { (Get-CallOps) -contains 'forget' } 8000
    Set-FakeRead $replyOnForm $freshReply 'read'
    $st = Wait-Note 'Status' { param($x) $x.Text -match 'forgotten' }
    $null = Wait-For { (Get-Text 'ForgetBtn') -eq 'hidden' } 8000
    Check 'L-forget: Forget runs the forget op; Status says the phone is forgotten (ok), the question and the button go' (
        $st.Text -eq 'the phone is forgotten - Pair phone pairs one again' -and $st.Tone -eq 'ok' -and (Get-Text 'ForgetAsk') -eq 'hidden' -and (Get-Text 'ForgetBtn') -eq 'hidden') "status $($st.Text) forget $(Get-Text 'ForgetBtn') ops $((Get-CallOps) -join ',')"
    Stop-Phone $p

    # ------------------------------------------------------------------
    # the question hook runs after a save that changes it (B19, B20)
    Clear-Run; Reset-Fake
    Set-FakeRead $paired $pairedReply
    $askOff = New-Form @{ hasKey = $true; device = 'aaaa1111'; deviceName = 'Pixel 8'; replyFresh = $false; replyOn = $true; ask = $false; devices = @([ordered]@{ id = 'aaaa1111'; name = 'Pixel 8'; model = ''; type = 'android' }) }
    Set-FakeSave $askOff $pairedReply @{ ask = 'off' }
    Set-Fake 'ask' @{ messages = @(); on = $false }
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive @('click TabReplies', 'tick MayPanel:1 off')
    Check 'L-ask-runs-after-save: unticking the questions row of Phone may is a change: Save on' ((Get-First 'MayPanel:1') -eq 'off' -and (Get-First 'SaveBtn') -eq 'enabled') ''
    Send-Drive 'click SaveBtn'
    $null = Wait-For { (Get-CallOps) -contains 'ask' } 12000
    $a = Get-Calls | Where-Object { $_.op -eq 'ask' } | Select-Object -First 1
    $st = Wait-Note 'Status' { param($x) $x.Text -eq 'the question hook is done' } 8000
    $ops = Get-CallOps
    Check 'L-ask-runs-after-save: the ask op runs after the save, off, and Status says the hook is done' (
        $ops[1] -eq 'save' -and $ops[2] -eq 'ask' -and $a.on -eq $false -and $st.Text -eq 'the question hook is done') "ops $($ops -join ',') status $($st.Text)"
    Stop-Phone $p

    # ------------------------------------------------------------------
    # a first read that fails: the warning, Retry beside it, and Retry reads at
    # once. The fake fails the first three reads and answers the fourth. The
    # timer's own retry is brought on with `clock` (it moves the model's time,
    # not the machine's) until three have failed, so its next try is 15 s of
    # model time away and only Retry can have caused the fourth read.
    Clear-Run; Reset-Fake
    foreach ($n in 1..3) { Set-Fake "read-$n" @{ ok = $false; code = 'load'; error = 'the backend would not load' } }
    Set-FakeRead (New-Form) (New-Reply) 'read'
    function Get-ReadCalls { @(Get-CallOps | Where-Object { $_ -eq 'read' }).Count }
    $p = Start-Phone
    $null = Wait-Ready $p
    # (the Pair button is on Replies; the tabs work while the first read runs)
    Send-Drive 'click TabReplies'
    # one round trip, so the timer's retry (5 s) has no time to move the answers
    Send-Drive @('text RetryBtn', 'text Status', 'text PairBtn')
    $rt = [IO.File]::ReadAllText((Join-Path $textDir 'phone-RetryBtn.txt'))
    $pt = [IO.File]::ReadAllText((Join-Path $textDir 'phone-PairBtn.txt'))
    $st = Get-Note 'Status'
    Check 'L-first-read-retry: a first read that failed says so (warn, no switch name), shows Retry beside it, and leaves the form off' (
        $st.Tone -eq 'warn' -and $st.Text -eq 'chatq''s scripts did not load - data/logs/phone-setup.log says why' -and $rt -match '^(enabled|disabled)\nRetry$' -and $pt -match '^disabled') "status $($st.Tone) $($st.Text) retry '$rt' pair '$pt'"
    $null = Wait-For { (Get-ReadCalls) -ge 1 } 4000
    for ($i = 0; $i -lt 8 -and (Get-ReadCalls) -lt 3; $i++) {
        $before = Get-ReadCalls
        Send-Drive 'clock +100'
        $null = Wait-For { (Get-ReadCalls) -gt $before } 4000
    }
    $null = Wait-For { (Get-Text 'RetryBtn') -eq "enabled`nRetry" } 5000
    $reads3 = Get-ReadCalls
    $since = [Diagnostics.Stopwatch]::StartNew()
    Send-Drive 'click RetryBtn'
    $null = Wait-For { (Get-ReadCalls) -ge 4 } 8000
    $quick = $since.Elapsed.TotalSeconds
    $st = Wait-Note 'Status' { param($x) $x.Text -eq '' }
    $null = Wait-For { (Get-Text 'RetryBtn') -eq 'hidden' } 5000
    Check 'L-first-read-retry: Retry starts a read at once (the fourth read, well inside the 15 s the timer waits), and the read that answers hides it, clears the warning and turns the form on' (
        $reads3 -eq 3 -and (Get-ReadCalls) -eq 4 -and $quick -lt 10 -and (Get-Text 'RetryBtn') -eq 'hidden' -and $st.Text -eq '' -and (Get-Text 'PairBtn') -match '^enabled') "reads before $reads3 after $(Get-ReadCalls) in $quick s retry $(Get-Text 'RetryBtn') status $($st.Tone) '$($st.Text)' pair $(Get-Text 'PairBtn')"
    Stop-Phone $p

    # ------------------------------------------------------------------
    # close with a job on its way (D12)
    Clear-Run; Reset-Fake
    Set-FakeRead $freshForm $freshReply 'read-1'
    Set-FakeRead $replyOnForm $waitingReply 'read'
    Set-FakeSave $replyOnForm $waitingReply @{ pair = $true }
    Set-Fake 'pair' @{ sent = $true; until = $until; trusted = $false; paired = $false; watcher = $null; delayMs = 20000 }
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive @('click TabReplies', 'click PairBtn')
    $null = Wait-For { (Get-CallOps) -contains 'pair' } 12000
    Send-Drive 'close'
    $gone = $p.WaitForExit(10000)
    Check 'L-close-while-pairing: the window closes with the pairing alert on its way; the calls file shows the pair op; the log says it goes on' (
        $gone -and $p.ExitCode -eq 0 -and (Get-CallOps) -contains 'pair' -and (Get-Log) -match 'closed while the pairing alert was on its way - it goes on') "exited $gone ops $((Get-CallOps) -join ',') log $(Get-Log)"

    Clear-Run; Reset-Fake
    Set-FakeRead $paired $pairedReply
    Set-FakeSave $cleanSaved $pairedReply @{} $null 'save' 300000
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive @('click TabAlerts', 'tick AtPcPanel:0 on', 'key ctrl+s')
    $null = Wait-For { (Get-CallOps) -contains 'save' } 8000
    # the form is dirty while the save runs, so a close asks first (the bar);
    # Discard is what reaches the save's 60 s rule
    Send-Drive @('close', 'click BarDiscard')
    $st = Get-Note 'Status'
    Check 'L-close-while-saving: a close while the save is under 60 s old is refused, and Status says so' ((-not $p.HasExited) -and $st.Text -eq 'wait - saving' -and $st.Tone -eq 'warn') "status $($st.Text) exited $($p.HasExited)"
    # a box the view has off takes no text from the drive either (the quiet
    # hours are off in this form, so their time boxes are)
    Send-Drive 'click TabAlerts'
    $fromWas = Get-First 'QuietFromBox'
    Send-Drive 'set QuietFromBox 09:30'
    $dnote = Join-Path $textDir 'phone-drive.log'
    $dlog = if (Test-Path -LiteralPath $dnote) { [IO.File]::ReadAllText($dnote) } else { '' }
    Check 'L-set-refuses-a-disabled-box: a set of a box the view has off is refused and said in the drive log; the text stays' (
        (Get-Text 'QuietFromBox') -match '\ndisabled$' -and $dlog -match 'set QuietFromBox: disabled' -and (Get-First 'QuietFromBox') -eq $fromWas) "log $dlog box $(Get-Text 'QuietFromBox')"
    Send-Drive @('clock +61', 'close', 'click BarDiscard')
    $gone = $p.WaitForExit(10000)
    Check 'L-close-while-saving: past 60 s on the model clock the close goes through and the log says the save goes on' (
        $gone -and $p.ExitCode -eq 0 -and (Get-Log) -match 'closed while saving - it goes on') "exited $gone log $(Get-Log)"

    # ------------------------------------------------------------------
    # no secret in the log, the readback or the call log: four strings typed, saved on the fake and on the real helper
    $secrets = @('key-secret-0042', 'topic-secret-0042-abcdefgh', 'token-secret-0042', 'cmd-secret-0042')
    Clear-Run; Reset-Fake
    Set-FakeRead (New-Form) (New-Reply)
    Set-FakeSave (New-Form @{ hasKey = $true; hasTopic = $true; hasToken = $true; command = ''; replyFresh = $false }) (New-Reply)
    $p = Start-Phone
    $null = Wait-Ready $p
    # (each line in parentheses: in an array a comma binds tighter than +)
    # (all four are on the Connections tab, which the window opens on)
    Send-Drive @(('set KeyBox ' + $secrets[0]), ('set NtfyTopicBox ' + $secrets[1]), ('set NtfyTokenBox ' + $secrets[2]), ('set CommandBox ' + $secrets[3]))
    # read back while the boxes hold the typed text, then again after the save
    $before = @(Get-SecretBoxes)
    Send-Drive @('click SaveBtn')
    $null = Wait-For { (Get-CallOps) -contains 'save' } 8000
    Read-SecretBoxes
    Stop-Phone $p
    $calls = Get-Content -LiteralPath (Join-Path $fake 'calls.jsonl') -Raw
    $texts = (Get-ChildItem -LiteralPath $textDir -File -ErrorAction SilentlyContinue | ForEach-Object { [IO.File]::ReadAllText($_.FullName) }) -join "`n"
    $leak = @($secrets | Where-Object { $calls.Contains($_) -or $texts.Contains($_) -or (Get-Log).Contains($_) -or (Get-Log $setupLog).Contains($_) })
    Check 'L-no-secret-in-log: on the fake, the four strings are in none of the call log, the readback and the log' ($leak.Count -eq 0 -and $calls -match '"<filled>"' -and -not ($before | Where-Object { $_ -ne 'filled' })) "leaked $($leak -join ',') before $($before -join ',')"

    # the real helper saves the four strings. The reply box is unticked first:
    # a first setup has it ticked, and a saved key or topic is a way to the
    # phone, so the save would chain a real pairing alert to Join and ntfy.sh.
    # With it off the save is all that runs: nothing is sent.
    Clear-Run
    $p = Start-Phone -Real
    $up = Wait-Ready $p 60000
    Send-Drive @('click TabReplies', 'tick ReplyBox off', 'click TabConnections', ('set KeyBox ' + $secrets[0]), ('set NtfyTopicBox ' + $secrets[1]), ('set NtfyTokenBox ' + $secrets[2]), ('set CommandBox ' + $secrets[3]))
    # read back while the boxes still hold the typed text: this is where a
    # secret dumped by the readback would show
    $before = @(Get-SecretBoxes)
    Send-Drive 'click SaveBtn'
    $st = Wait-Note 'Status' { param($x) $x.Text -match '^saved|^not saved' } 60000
    Read-SecretBoxes
    Send-Drive 'click TabReplies'
    $pairNote = (Get-Note 'PairNote').Text
    $texts = (Get-ChildItem -LiteralPath $textDir -File -ErrorAction SilentlyContinue | ForEach-Object { [IO.File]::ReadAllText($_.FullName) }) -join "`n"
    $log = (Get-Log) + (Get-Log $setupLog)
    Stop-Phone $p
    $leak = @($secrets | Where-Object { $texts.Contains($_) -or $log.Contains($_) })
    $cfgFile = Join-Path $Data 'config.json'
    $cfgText = if (Test-Path -LiteralPath $cfgFile) { [IO.File]::ReadAllText($cfgFile) } else { '' }
    $cfg = try { $cfgText | ConvertFrom-Json } catch { $null }
    Check 'L-no-secret-in-log: on the real helper, the four boxes read back filled before the save, and the four strings are in neither the log nor the readback' (
        $up -and -not ($before | Where-Object { $_ -ne 'filled' }) -and $leak.Count -eq 0) "before $($before -join ',') leaked $($leak -join ',')"
    Check 'L-no-secret-in-log: the real save said saved, sent no pairing alert, and wrote the key and the topic into the config sealed (protected, never as typed)' (
        $st.Text -match '^saved' -and $pairNote -eq '' -and $cfg -and $cfg.join.apiKey.protected -eq $true -and $cfg.join.apiKey.value -and $cfg.ntfy.topic.protected -eq $true -and $cfg.ntfy.topic.value -and
        -not $cfgText.Contains($secrets[0]) -and -not $cfgText.Contains($secrets[1])) "config $cfgText status $($st.Text) pair $pairNote"

    # ------------------------------------------------------------------
    # no switch name in any word the window shows, even for the backend's own switch-naming messages
    Clear-Run; Reset-Fake
    Set-FakeRead $freshForm $freshReply
    $warn = [ordered]@{ code = 'reply-no-channel'; text = 'a reply needs an alert to tap - set up Join first (chatnotify -Setup, or -ApiKey)' }
    Set-FakeSave $replyOnForm $freshReply @{ pair = $true } $warn
    Set-Fake 'pair' @{ ok = $false; code = 'no-link-channel'; error = 'no phone channel can carry the pairing link - set up Join, ntfy on an https server, or a command given the link (chatnotify -CommandLinks on)'; sent = $false }
    $p = Start-Phone
    $null = Wait-Ready $p
    Send-Drive @('click TabReplies', 'click PairBtn')
    $null = Wait-For { (Get-CallOps) -contains 'pair' } 12000
    $pn = Wait-Note 'PairNote' { param($x) $x.Text -match 'not sent' }
    $all = Get-AllNotes
    Check 'L-no-switch-names-shown: after a warning and a refusal that name switches in the backend, no note of the window does' (
        $pn.Text -match '^pairing not sent' -and -not $switchWords.IsMatch($all)) "notes: $all"
    Stop-Phone $p

    # ------------------------------------------------------------------
    # a package that left the helper script out (1.5.3): the real helper over
    # a root with no src/phone-setup-ops.ps1. The window says so in its own
    # words, with no path, and the log gets the line with the op, what
    # happened and the script's path (C2). The sandbox's copy is put back.
    Clear-Run
    $opsScript = Join-Path $Root 'src\phone-setup-ops.ps1'
    Move-Item -LiteralPath $opsScript "$opsScript.away"
    try {
        $p = Start-Phone -Real
        $null = Wait-Ready $p
        $st = Get-Note 'Status'
        $null = Wait-For { (Get-Log) -match 'no-script' } 8000
        $lines = @((Get-Log) -split "`r?`n" | Where-Object { $_ -match 'no-script' })
        Stop-Phone $p
    }
    finally { Move-Item -LiteralPath "$opsScript.away" $opsScript -Force }
    $logPath = ([regex]::Escape($opsScript))
    Check 'L-no-helper-script: the window says the helper script is not there, with no path, and the log has a line for it: the op, no-script, the script''s path' (
        $st.Tone -eq 'warn' -and $st.Text -like 'the helper script src/phone-setup-ops.ps1 is not there*' -and $st.Text -notmatch 'Users|:\\' -and
        $lines.Count -ge 1 -and @($lines | Where-Object { $_ -match "  read: no-script - the helper script is not there - $logPath$" }).Count -eq $lines.Count) "status $($st.Tone) $($st.Text) / log $($lines -join ' | ')"

    # ------------------------------------------------------------------
    # no window can be made: exit 69, and the lock never taken (D16), so the
    # caller (Start-ChatqPhoneSetup, the host's thread) does not take it for "it is open"
    Clear-Run; Reset-Fake
    $p = Start-Phone -Extra @{ CHATQ_SETTINGS_NO_WINDOW = '1' }
    $ended = $p.WaitForExit(20000)
    $code = if ($ended) { $p.ExitCode } else { $null }
    $lockFile = Join-Path $Data 'setup\window.up'
    $lockFree = $true
    if ([IO.File]::Exists($lockFile)) {
        try { [IO.File]::Open($lockFile, 'Open', 'ReadWrite', 'None').Dispose() } catch { $lockFree = $false }
    }
    Check 'L-exit-69-on-no-window: a backend that fails ends the process with 69, takes no lock, and says why in setup.log' (
        $ended -and $code -eq 69 -and $lockFree -and (Get-Log $setupLog) -match 'error: no window could be made') "ended $ended code $code lockFree $lockFree log $(Get-Log $setupLog)"

    # ------------------------------------------------------------------
    # the old command line is an unknown first word: no window, no lock
    Clear-Run; Reset-Fake
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe, ('--phone "{0}"' -f $Data))
    $psi.UseShellExecute = $false
    foreach ($k in 'CHATQ_CLOAK', 'CHATQ_NOFRONT') { $psi.Environment[$k] = '1' }
    $p = [Diagnostics.Process]::Start($psi)
    $script:started += @($p)
    $titled = 0
    $t = [Diagnostics.Stopwatch]::StartNew()
    do {
        $titled = [Math]::Max($titled, [PhWin]::Titled($p.Id, $script:winTitle))
        $ended = $p.WaitForExit(100)
    } while (-not $ended -and $t.ElapsedMilliseconds -lt 20000)
    $code = if ($ended) { $p.ExitCode } else { $null }
    Check 'L-old-phone-line-opens-none: --phone <data> ends nonzero, takes no window.up and makes no window of the Settings title' (
        $ended -and $code -ne 0 -and -not [IO.File]::Exists($lockFile) -and $titled -eq 0) "ended $ended code $code titled $titled lock $([IO.File]::Exists($lockFile))"
}
finally {
    foreach ($q in $script:started) {
        if ($q -and -not $q.HasExited) { try { $q.Kill() } catch { } }
    }
}
"{0} passed, {1} failed" -f $script:pass, $script:fail
if ($script:fail -gt 0) { exit 1 }
