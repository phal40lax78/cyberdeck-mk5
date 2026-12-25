<#
Stands in for these by-hand steps of docs/testing-by-hand.md: "The chip's
open on real chats", Tier 1, the eleven clicks. No
eyes, mouse or keyboard: every click goes through the panel's own seam,
CHATQ_PANEL_DRIVE (App::drive_line in native/overlay/src/app/pointer.rs: a
`hover <key>` and a `click open` line written to the drive file). Nothing here
drives the real mouse, keyboard or foreground; the only window call is a read
of the foreground (-Real).

Two modes.

Sandbox A/B (the default). Each case builds a sandbox host like
overlay-host-b.ps1's (a copy of the tool and its data in
data/live/overlay-open-native/<case>, CLAUDE_CONFIG_DIR a sandbox, cloaked,
CHATQ_NOFRONT=1, a stub code.cmd that records its arguments in CHATQ_CODE) and
clicks the one chat twice, on a fresh sandbox each time: with CHATQ_OPEN=native
and with CHATQ_OPEN=ps (the hidden PowerShell child, Show-ChatFresh -Via chip). VS Code's
windows are stood in for by a small Code.exe this script compiles (csc, once
per run): it shows a window titled "<folder> - Visual Studio Code" far off
screen and parents the fake claude processes, so the judge sees a VS Code
owned chat and the window check sees a window. Per click it records the
panel's `ended` code and ms, the native `judged` ms, watcher.log's
`show (chip)` outcome and ms, the open-request (kind, sessionId, cwd, hostPids,
oldProcess, busy, file; the time fields left out) and what code.cmd was asked.
A case passes when native and PowerShell give the same code, the same request
and the same code.cmd arguments, and native ends sooner. The final table is
case | PS code/ms | native code/ms (judged ms) | same?.

Real (-Real). Tier 1 on this PC's installed tool and real VS Code: the running
host on the tool's data is stopped by an overlay-cmd `stop` line, the rig exe
runs as the host on the same data with CHATQ_PANEL_DRIVE, real chats are
clicked through the seam (never one of -Exclude), and the installed exe is
started again in a finally. -Compare repeats the same clicks with
CHATQ_OPEN=ps. -Real never edits a transcript, a session or a config, and VS Code
is let come to the front (CHATQ_NOFRONT only in the last pass, case 9).

Run:   pwsh -File tests/live/overlay-open-native.ps1 [-Only open-native.c] [-List]
       powershell -File tests/live/overlay-open-native.ps1
       powershell -File tests/live/overlay-open-native.ps1 -Real [-Compare] [-Exclude 0149403f]
-Exe is the release build with the native open (default
native\overlay\target\open\release\chatq-overlay.exe; build it with
cargo build --release -p chatq-overlay --manifest-path native/overlay/Cargo.toml
--target-dir 'native\overlay\target\open'; inside the overlay's target, so the
Clean task's cargo clean takes it). It is copied once per run to
data/live/overlay-open-native-exe/. Everything else is under
data/live/overlay-open-native/.

open-native.a   click 1    idle chat, a tab in its folder's window: 0
open-native.b   click 2    idle chat, no tab, no window: 0
open-native.c   click 3    a tab in another folder's window: what PowerShell answers (25)
open-native.d   click 4    a busy turn: 10
open-native.e   click 5    a chatq job running into the chat: 16
open-native.f   click 6    held by a terminal claude: 20
open-native.g   click 7    an SDK-made chat (sdk-cli in its head): 21 or 26
open-native.h   click 10   a transcript only the index finds: native finds it too, the same code and request as PowerShell
open-native.i   (code)     code.cmd exits non-zero: 41
open-native.j   click 11   the same chat twice, quickly: one ended, one request
open-native.wheel-a  (wheel) a tile's opening wheel stops once its window is raised, the open still running
open-native.wheel-b  (wheel) a Recent line with no window: the wheel turns, nothing hovered, until the end
open-native.real  Tier 1   -Real only: the clicks on this PC's real chats, cases 1-4, 7, 8a, 9, 10, 11

-Real picks (each only when such a chat exists here, never one of -Exclude,
nothing edited; else a HAND line says none was found; -Compare clicks the same
in the PowerShell pass):
  1 idle with a tab in its folder's window      2 idle, no tab, its folder has a window
  3 a chat the host's tabs list in a window whose folder is not the chat's cwd
  4 busy                                        7 an SDK-made chat (sdk-cli/sdk-ts/sdk-py in its transcript head)
  8a idle, its folder has no window             9 as 1 under CHATQ_NOFRONT
  10 a chat whose transcript is in no projects/<slug of cwd>, only where data/chat-index.csv says
  11 the same chat twice, quickly

Stays by hand (HAND lines): the real extension's tab coming up for the sandbox
chats (the stub code.cmd opens nothing), a real window brought to the front
(the sandbox runs under CHATQ_NOFRONT; -Real does the real raise), case 8b (closes
VS Code), case 5 on real data (sends a prompt into a real chat) and case 6 (needs a
terminal claude holding a chat). Exit code = the number of FAIL lines.
#>
param(
    [string[]]$Only, [switch]$List,
    [string]$Exe,
    [switch]$Real, [switch]$Compare,
    [string[]]$Exclude = @('0149403f'),
    [string]$Tool = (Join-Path $env:USERPROFILE 'Tools\Chat-Session-Agent-Mk5')
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

$script:OnRoot = Get-LiveRoot
$script:OnDir = Join-Path $script:OnRoot 'data\live\overlay-open-native-exe'
$script:OnExe = $null
$script:OnCodeExe = $null
$script:OnRigs = [System.Collections.ArrayList]::new()
$script:OnRows = [System.Collections.ArrayList]::new()

# ---- the exe, the fake VS Code ------------------------------------------------

# the rig exe once per run, as a private copy (a copy never changes under a host)
function Get-OnExe {
    if ($script:OnExe) { return $script:OnExe }
    $t = Join-Path $script:OnRoot 'native\overlay\target\open'
    if (-not $Exe) { $Exe = Join-Path $t 'release\chatq-overlay.exe' }
    if (-not (Test-Path -LiteralPath $Exe)) {
        throw "the rig exe $Exe does not exist; build it: cargo build --release -p chatq-overlay --manifest-path native/overlay/Cargo.toml --config native/.cargo/config.toml --target-dir '$t'"
    }
    New-Item -ItemType Directory -Force $script:OnDir | Out-Null
    $dst = Join-Path $script:OnDir 'chatq-overlay.exe'
    try { Copy-Item -LiteralPath $Exe -Destination $dst -Force } catch { if (-not (Test-Path -LiteralPath $dst)) { throw }; Write-Host '  (the exe copy of an earlier run is kept)' }
    $script:OnExe = $dst
    $dst
}

# A Code.exe that stands in for a VS Code window and its extension host: args
# <title|-> <child exe> <count>. It starts <count> children (ping.exe copies named
# claude.exe, so the chats' processes have a parent named Code), then shows a window
# titled <title> far off screen, or just waits for the title -.
function Get-OnCodeExe {
    if ($script:OnCodeExe) { return $script:OnCodeExe }
    New-Item -ItemType Directory -Force $script:OnDir | Out-Null
    $out = Join-Path $script:OnDir 'Code.exe'
    if (-not (Test-Path -LiteralPath $out)) {
        $src = @'
using System;
using System.Diagnostics;
using System.Drawing;
using System.Windows.Forms;
static class FakeCode {
    [STAThread] static void Main(string[] a) {
        string title = a.Length > 0 ? a[0] : "-";
        string child = a.Length > 1 ? a[1] : null;
        int n = a.Length > 2 ? int.Parse(a[2]) : 0;
        for (int i = 0; i < n; i++) {
            var psi = new ProcessStartInfo(child, "-n 900 127.0.0.1");
            psi.CreateNoWindow = true; psi.UseShellExecute = false;
            Process.Start(psi);
        }
        if (title == "-") { System.Threading.Thread.Sleep(900000); return; }
        var f = new Form();
        f.Text = title; f.ShowInTaskbar = false; f.FormBorderStyle = FormBorderStyle.FixedToolWindow;
        f.StartPosition = FormStartPosition.Manual; f.Location = new Point(-20000, -20000); f.Size = new Size(200, 100);
        Application.Run(f);
    }
}
'@
        $cs = Join-Path $script:OnDir 'FakeCode.cs'
        [IO.File]::WriteAllText($cs, $src)
        $csc = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
        if (-not (Test-Path -LiteralPath $csc)) { throw "csc.exe not found at ${csc}: the fake Code.exe cannot be built" }
        $o = & $csc /nologo /target:winexe "/out:$out" /r:System.Windows.Forms.dll /r:System.Drawing.dll $cs 2>&1
        if (-not (Test-Path -LiteralPath $out)) { throw "csc failed: $($o -join ' ')" }
    }
    $script:OnCodeExe = $out
    $out
}

# ---- the host rig (host-b's, trimmed) -------------------------------------------

# A real host on a copy of the tool, cloaked, on a sandbox Claude home, every outside
# program a stub. -Mode native sets CHATQ_OPEN=native, any other ps. -CodeExit is code.cmd's exit
# code, -CodeSecs a wait inside it.
function New-OnRig {
    param([string]$Name, [string]$Mode, [int]$CodeExit = 0, [int]$CodeSecs = 0)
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
    Copy-Item -LiteralPath (Join-Path $script:OnRoot 'Chat-Session-Agent-Mk5.ps1') -Destination $tool
    Copy-Item -Recurse -LiteralPath (Join-Path $script:OnRoot 'src') -Destination $tool
    $cfg = [ordered]@{ overlay = [ordered]@{ liveUsage = $false; copilotUsage = $false; codexUsage = $false; antigravityUsage = $false; autoStart = $false; recent = 5 } }
    [IO.File]::WriteAllText((Join-Path $data 'config.json'), (ConvertTo-Json $cfg -Depth 8))
    $calls = Join-Path $bin 'code-calls.txt'
    $code = Join-Path $bin 'code.cmd'
    $lines = @('@echo off', "echo %* >> `"$calls`"")
    if ($CodeSecs -gt 0) { $lines += "ping -n $($CodeSecs + 1) 127.0.0.1 >nul" }
    $lines += "exit /b $CodeExit"
    [IO.File]::WriteAllText($code, (($lines -join "`r`n") + "`r`n"), [Text.Encoding]::ASCII)
    $env1 = [ordered]@{
        CHATQ_CLOAK = '1'; CHATQ_NOTRAY = '1'; CHATQ_NOFRONT = '1'; CHATQ_WATCHER = '1'; CHATQ_ALLPARTS = '1'
        CLAUDE_CONFIG_DIR = $sb.Claude; CODEX_HOME = (Join-Path $root 'codex'); GEMINI_CLI_HOME = (Join-Path $root 'gemini-cli'); CHAT_CODE_USER = (Join-Path $root 'code-user')
        USERPROFILE = $home1; HOME = $home1
        CHATQ_GH = (Join-Path $bin 'no-such-gh.exe'); CHATQ_CODE = $code
        CHATQ_CLAUDE = (Join-Path $script:OnRoot 'tests\fake-claude.cmd'); CHATQ_CODEX = (Join-Path $bin 'no-such-codex.exe')
        # no console for an unlisted chat: the rig has no window on its folder, so case g would wait, end 22 and open a visible console
        CHATQ_CHIP_CONSOLE = 'off'
        CHATQ_PANEL_DRIVE = (Join-Path $data 'drive')
    }
    # both set: native is the default since 1.3.21, and an older exe reads only 'native'
    $env1['CHATQ_OPEN'] = $(if ($Mode -eq 'native') { 'native' } else { 'ps' })
    $rig = [pscustomobject]@{ Name = $Name; Mode = $Mode; Sb = $sb; Root = $root; Tool = $tool; Data = $data; Bin = $bin; Work = $work; Claude = $sb.Claude
        Env = $env1; CodeCalls = $calls; Host = $null; Ov = $null; Procs = [System.Collections.ArrayList]::new() }
    $null = $script:OnRigs.Add($rig)
    $rig
}

function Get-OnKids([int]$ParentId) {
    @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$ParentId" -ErrorAction SilentlyContinue)
}

# a process and everything under it
function Stop-OnTree([int]$ProcessId) {
    foreach ($k in @(Get-OnKids $ProcessId)) { Stop-OnTree ([int]$k.ProcessId) }
    try { Stop-Process -Id $ProcessId -Force -ErrorAction Stop } catch {}
}

function Wait-OnFor {
    param([scriptblock]$Cond, [int]$Timeout = 8000)
    $onWatch = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $onGot = $false
        try { $onGot = [bool](& $Cond) } catch { $onGot = $false }
        if ($onGot) { return $true }
        if ($onWatch.ElapsedMilliseconds -ge $Timeout) { return $false }
        Start-Sleep -Milliseconds 100
    }
}

# the host started, the panel it spawned drawn
function Start-OnHost {
    param($Rig)
    $exe = Get-OnExe
    $data = $Rig.Data
    foreach ($n in 'drive', 'drive.tmp', 'overlay-ui.json', 'overlay-cmd') {
        $p = Join-Path $data $n
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
    }
    [IO.File]::WriteAllText((Join-Path $data 'overlay-state.json'), (ConvertTo-Json @{ disguise = $true } -Compress))
    $psi = [Diagnostics.ProcessStartInfo]::new($exe, ('--host "' + $data + '"'))
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.WorkingDirectory = $data
    foreach ($k in @($psi.Environment.Keys)) {
        if ($k -like 'FAKE_*' -or $k -like 'CHATQ_*') { $null = $psi.Environment.Remove($k) }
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
        $kid = @(Get-OnKids $p.Id | Where-Object { $_.Name -like 'chatq-overlay*' }) | Select-Object -First 1
        if ($kid) { $ov.PanelPid = [int]$kid.ProcessId }
        $u = Get-LiveUi $ov
        if ($u -and $u.drawn -and $ov.PanelPid) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $ov.PanelPid) { throw "no panel child of the host in 45 s; $data\logs" }
    Start-Sleep -Milliseconds 1500
    $ov
}

function Stop-OnHost {
    param($Rig)
    $p = $Rig.Host
    if ($p -and -not $p.HasExited) {
        $stamp = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffffZ')
        try { [IO.File]::AppendAllText((Join-Path $Rig.Data 'overlay-cmd'), "$stamp stop`n") } catch {}
        if (-not $p.WaitForExit(10000)) { try { $p.Kill() } catch {} }
    }
    if ($p) { foreach ($k in @(Get-OnKids $p.Id)) { try { Stop-Process -Id $k.ProcessId -Force -ErrorAction Stop } catch {} } }
    if ($Rig.Ov -and $Rig.Ov.PanelPid) { try { Stop-Process -Id $Rig.Ov.PanelPid -Force -ErrorAction Stop } catch {} }
    $Rig.Host = $null
}

function Remove-OnRig {
    param($Rig)
    Stop-OnHost $Rig
    foreach ($q in @($Rig.Procs)) { try { if (-not $q.HasExited) { Stop-OnTree $q.Id } } catch {} }
    $Rig.Procs.Clear()
    $null = $script:OnRigs.Remove($Rig)
}

function Stop-OnAll { foreach ($r in @($script:OnRigs)) { try { Remove-OnRig $r } catch {} } }

function Get-OnLog($Rig, [string]$Name = 'overlay-panel.log') {
    $f = Join-Path $Rig.Data "logs\$Name"
    if (-not (Test-Path -LiteralPath $f)) { return '' }
    try { Read-LiveFile $f } catch { '' }
}

function Get-OnRow {
    param($Rig, [string]$SessionId)
    $f = Join-Path $Rig.Data 'overlay.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    $s = $null
    try { $s = (Read-LiveFile $f) | ConvertFrom-Json } catch { return $null }
    if (-not $s) { return $null }
    foreach ($l in 'rows', 'recent', 'recentMore') {
        foreach ($r in @($s.$l)) { if ($r -and [string]$r.sessionId -eq $SessionId) { return [pscustomobject]@{ List = $l; Row = $r } } }
    }
    $null
}

function Wait-OnChat {
    param($Rig, $Chat, [int]$Timeout = 40000)
    Wait-OnFor { [bool](Get-OnRow $Rig $Chat.Id) } $Timeout
}

# one line to the panel's CHATQ_PANEL_DRIVE file, written whole by a rename, then waited for to be taken
function Send-OnDrive {
    param($Ov, [string]$Line, [int]$SettleMs = 300, [int]$TakenMs = 5000)
    $drive = $Ov.Drive
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ([IO.File]::Exists($drive) -and $t.ElapsedMilliseconds -lt $TakenMs) { Start-Sleep -Milliseconds 40 }
    $tmp = "$drive.tmp"
    [IO.File]::WriteAllText($tmp, "$Line`n")
    try { Move-Item -LiteralPath $tmp -Destination $drive -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 200; Move-Item -LiteralPath $tmp -Destination $drive -Force }
    $t.Restart()
    while ([IO.File]::Exists($drive) -and $t.ElapsedMilliseconds -lt $TakenMs) { Start-Sleep -Milliseconds 20 }
    $taken = -not [IO.File]::Exists($drive)
    if ($SettleMs -gt 0) { Start-Sleep -Milliseconds $SettleMs }
    $taken
}

# hover a row and wait for its chip, then wait out the chip's press guard
# (PRESS_MS in native/overlay/src/chip.rs: a press under 300 ms after the chip came up
# is a first click, "click again"). The chip may have come up any time before the ui
# file showed it, so the wait is counted from the moment it was seen: 450 ms is past
# the guard for every case, whatever the drive's and the hover poll's timing.
function Send-OnHoverChip {
    param($Ov, [string]$Key)
    $null = Send-OnDrive $Ov "hover $Key" -SettleMs 300
    $on = Wait-OnFor { (Get-LiveUi $Ov).drawn.chip -eq $Key } 6000
    if ($on) { Start-Sleep -Milliseconds 450 }
    $on
}

# ---- the sandbox's chats and processes -------------------------------------------

# a session id the case makes the same in both modes
function Get-OnSid([string]$Letter) {
    $n = [int][char]$Letter[0]
    '{0:x8}-0000-4000-8000-{1:x12}' -f (0x0a0a0000 + $n), $n
}

# one Claude transcript in the rig's home, as Claude Code writes it
function New-OnChat {
    param($Rig, [string]$Letter, [string]$Title, [string]$Folder, [string]$Entry, [double]$MinutesAgo = 30)
    $cwd = Join-Path $Rig.Work $Folder
    New-Item -ItemType Directory -Force $cwd | Out-Null
    $slug = $cwd.TrimEnd('\') -replace '[^A-Za-z0-9]', '-'
    $pd = Join-Path (Join-Path $Rig.Claude 'projects') $slug
    New-Item -ItemType Directory -Force $pd | Out-Null
    $id = Get-OnSid $Letter
    $t = (Get-Date).ToUniversalTime().AddMinutes(-$MinutesAgo)
    $u = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = "hello $Title" }; uuid = [guid]::NewGuid().ToString(); timestamp = $t.ToString('o'); cwd = $cwd; sessionId = $id }
    if ($Entry) { $u['entrypoint'] = $Entry }
    $a = [ordered]@{ type = 'assistant'; message = [ordered]@{ model = 'claude-opus-5'; id = 'm1'; type = 'message'; role = 'assistant'; content = @(@{ type = 'text'; text = 'hi' }); stop_reason = 'end_turn' }; uuid = [guid]::NewGuid().ToString(); timestamp = $t.AddSeconds(5).ToString('o'); cwd = $cwd; sessionId = $id }
    $ti = [ordered]@{ type = 'ai-title'; aiTitle = $Title; sessionId = $id }
    $path = Join-Path $pd "$id.jsonl"
    [IO.File]::WriteAllText($path, ((@($u, $a, $ti) | ForEach-Object { $_ | ConvertTo-Json -Compress -Depth 6 }) -join "`n") + "`n")
    (Get-Item -LiteralPath $path).LastWriteTime = (Get-Date).AddMinutes(-$MinutesAgo)
    [pscustomobject]@{ Id = $id; Key = "s:$id"; Path = $path; Cwd = $cwd; Title = $Title; Dir = $pd }
}

# a ping.exe copy under a name, kept alive: a claude process with no VS Code above it
function Start-OnFakeProc {
    param($Rig, [string]$Name)
    $exe = Join-Path $Rig.Bin "$Name.exe"
    if (-not (Test-Path -LiteralPath $exe)) { Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $exe }
    $p = Start-Process -FilePath $exe -ArgumentList @('-n', '900', '127.0.0.1') -WindowStyle Hidden -PassThru
    $null = $Rig.Procs.Add($p)
    Start-Sleep -Milliseconds 300
    $p.Refresh()
    $p
}

# The fake VS Code: a Code.exe with a window titled -Title (or none: -) and -Kids claude children.
# Returns Proc (the Code.exe) and Kids (the claude processes, started after it).
function Start-OnCode {
    param($Rig, [string]$Title = '-', [int]$Kids = 0)
    $exe = Get-OnCodeExe
    $ping = Join-Path $Rig.Bin 'claude.exe'
    if (-not (Test-Path -LiteralPath $ping)) { Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $ping }
    $psi = [Diagnostics.ProcessStartInfo]::new($exe, ('"' + $Title + '" "' + $ping + '" ' + $Kids))
    $psi.UseShellExecute = $false
    $p = [Diagnostics.Process]::Start($psi)
    $null = $Rig.Procs.Add($p)
    $kidProcs = @()
    $up = Wait-OnFor {
        $k = @(Get-OnKids $p.Id | Where-Object { $_.Name -eq 'claude.exe' })
        $w = $true
        if ($Title -ne '-') { $w = [bool]@([LiveWin]::Windows($p.Id) | Where-Object { $_.Visible -and $_.Title -eq $Title }).Count }
        $k.Count -ge $Kids -and $w
    } 10000
    if (-not $up) { throw "the fake Code.exe ($Title) did not come up with $Kids child(ren) and its window in 10 s" }
    foreach ($k in @(Get-OnKids $p.Id | Where-Object { $_.Name -eq 'claude.exe' })) { $kidProcs += , (Get-Process -Id $k.ProcessId) }
    $p.Refresh()
    [pscustomobject]@{ Proc = $p; Kids = $kidProcs; Title = $Title }
}

# sessions/<pid>.json as Claude Code writes it: the chat is a live process with a status
function Set-OnSession {
    param($Rig, $Chat, $Proc, [string]$Status, [string]$Entry = 'claude-vscode')
    $began = [DateTimeOffset]::new($Proc.StartTime).ToUnixTimeMilliseconds()
    $at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $o = [ordered]@{ pid = $Proc.Id; sessionId = $Chat.Id; cwd = $Chat.Cwd; status = $Status; kind = 'interactive'; entrypoint = $Entry
        startedAt = $began; procStart = [string]$Proc.StartTime.ToFileTimeUtc(); updatedAt = $at; statusUpdatedAt = $at; version = '2.1.0' }
    [IO.File]::WriteAllText((Join-Path (Join-Path $Rig.Claude 'sessions') "$($Proc.Id).json"), (ConvertTo-Json $o -Compress))
}

# data/open-tabs/<pid>.json as the extension writes it
function Write-OnTabs {
    param($Rig, $Proc, $Chats, [string[]]$Folders, [string]$Window = 'fake window')
    $dir = Join-Path $Rig.Data 'open-tabs'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $tabs = @($Chats | Where-Object { $_ } | ForEach-Object { [ordered]@{ sessionId = $_.Id; cwd = $_.Cwd; label = $_.Title } })
    $fold = if ($Folders) { @($Folders) } else { @($Chats | Where-Object { $_ } | ForEach-Object { $_.Cwd } | Select-Object -Unique) }
    $o = [ordered]@{ v = 1; pid = $Proc.Id; started = [DateTimeOffset]::new($Proc.StartTime).ToUnixTimeMilliseconds(); window = $Window; folders = $fold; tabs = $tabs }
    $f = Join-Path $dir "$($Proc.Id).json"
    [IO.File]::WriteAllText("$f.tmp", (ConvertTo-Json $o -Depth 6))
    Move-Item -LiteralPath "$f.tmp" -Destination $f -Force
}

# ---- one click, and what it left -------------------------------------------------

function Get-OnNew([string]$Text, [int]$From) {
    if ($From -ge $Text.Length) { return '' }
    $Text.Substring($From)
}

# the open-request as a line of the fields the two modes must agree on (ids, times and pids left out; pids as their labels)
function Format-OnRequest {
    param($Rig, [hashtable]$Labels)
    $f = Join-Path $Rig.Data 'open-request'
    if (-not (Test-Path -LiteralPath $f)) { return [pscustomobject]@{ Text = '(none)'; N = 0 } }
    $o = (Read-LiveFile $f) | ConvertFrom-Json
    $esc = { param($v) ([string]$v).Replace($Rig.Root, '<R>') }
    $pids = @(@($o.hostPids) | Where-Object { $null -ne $_ } | ForEach-Object { $k = [string]$_; if ($Labels.ContainsKey($k)) { $Labels[$k] } else { "pid$k" } })
    $n = 1
    if ($o.PSObject.Properties['earlier']) { $n += @($o.earlier).Count }
    $busy = if ($o.PSObject.Properties['busy'] -and $null -ne $o.busy) { [string]$o.busy } else { 'null' }
    $bits = @("kind=$($o.kind)", "sid=$($o.sessionId)", "cwd=$(& $esc $o.cwd)", "hostPids=[$($pids -join ',')]", "old=$($o.oldProcess)", "busy=$busy")
    foreach ($k in 'jobId', 'seq', 'home', 'title', 'file') { if ($o.PSObject.Properties[$k]) { $bits += "$k=$(& $esc $o.$k)" } }
    [pscustomobject]@{ Text = ($bits -join ' '); N = $n }
}

# The chip clicked through the drive seam -Times times (one after the other, -GapMs between), then read back:
# the panel's lines for the chat, watcher.log's show (chip) line, the request, code.cmd's calls.
function Invoke-OnClick {
    param($Rig, $Chat, [hashtable]$Labels = @{}, [int]$Times = 1, [int]$GapMs = 600, [scriptblock]$AfterHover, $Ctx)
    $ov = $Rig.Ov
    $sid8 = $Chat.Id.Substring(0, 8)
    $pOff = (Get-OnLog $Rig 'overlay-panel.log').Length
    $wOff = (Get-OnLog $Rig 'watcher.log').Length
    # a chat with no live process is a `recent:<sid>` row, one with a process an `s:<sid>` row
    $key = [string](Get-OnRow $Rig $Chat.Id).Row.key
    $chip = Send-OnHoverChip $ov $key
    if (-not $chip) { throw "the chip did not come on $key; drawn.chip '$((Get-LiveUi $ov).drawn.chip)'" }
    if ($AfterHover) { & $AfterHover $Rig $Ctx }
    for ($i = 0; $i -lt $Times; $i++) {
        $null = Send-OnDrive $ov 'click open' -SettleMs ($(if ($i -lt $Times - 1) { $GapMs } else { 100 }))
    }
    $ended = Wait-OnFor { [regex]::IsMatch((Get-OnNew (Get-OnLog $Rig 'overlay-panel.log') $pOff), "open: $sid8 ended") } 120000
    $null = Wait-OnFor { [regex]::IsMatch((Get-OnNew (Get-OnLog $Rig 'watcher.log') $wOff), "show \(chip\) ${sid8}:") } 8000
    $code = if ($ended) { [int][regex]::Match((Get-OnNew (Get-OnLog $Rig 'overlay-panel.log') $pOff), "open: $sid8 ended (-?\d+)").Groups[1].Value } else { $null }
    # the window's look: a line of its own once the raise is done (5 s at most)
    if ($ended -and $code -notin 15, 20, 30, 50) { $null = Wait-OnFor { [regex]::IsMatch((Get-OnNew (Get-OnLog $Rig 'overlay-panel.log') $pOff), "open: $sid8 to the front") } 7000 }
    # a second ended line or request would come about as late as code.cmd takes: settle before counting
    if ($Times -gt 1) { Start-Sleep -Seconds 4 }
    $p = Get-OnNew (Get-OnLog $Rig 'overlay-panel.log') $pOff
    $w = Get-OnNew (Get-OnLog $Rig 'watcher.log') $wOff
    $pl = @($p -split "`r?`n" | Where-Object { $_ -match "open: $sid8 " })
    $endedLines = @($pl | Where-Object { $_ -match "open: $sid8 ended" })
    $m = [regex]::Match("$($endedLines | Select-Object -First 1)", 'ended (-?\d+) after (\d+) ms')
    $j = [regex]::Match(($pl -join "`n"), "open: $sid8 judged (-?\d+) after (\d+) ms")
    $fb = [regex]::Match(($pl -join "`n"), "open: $sid8 native fell back - ([^\r\n]*)")
    $fr = @($pl | Where-Object { $_ -match "to the front" }) | Select-Object -First 1
    $wl = @($w -split "`r?`n" | Where-Object { $_ -match "show \(chip\) ${sid8}:" })
    $sm = [regex]::Match("$($wl | Select-Object -Last 1)", "show \(chip\) ${sid8}: (.*?) -> (\S+) in (\d+) ms \((.*)\)")
    $req = Format-OnRequest $Rig $Labels
    $calls = @()
    if (Test-Path -LiteralPath $Rig.CodeCalls) { $calls = @(Get-Content -LiteralPath $Rig.CodeCalls | ForEach-Object { ([string]$_).Replace($Rig.Root, '<R>').Trim() }) }
    [pscustomobject]@{
        Ended = $ended; Code = $code; Ms = $(if ($m.Success) { [int]$m.Groups[2].Value } else { $null }); EndedN = $endedLines.Count
        Native = [bool]($pl | Where-Object { $_ -match "open: $sid8 native$" }); NativeN = @($pl | Where-Object { $_ -match "open: $sid8 native$" }).Count
        Judged = $(if ($j.Success) { [int]$j.Groups[1].Value } else { $null }); JudgedMs = $(if ($j.Success) { [int]$j.Groups[2].Value } else { $null })
        Fell = $(if ($fb.Success) { $fb.Groups[1].Value.Trim() } else { '' })
        Front = [string]$fr
        Outcome = $(if ($sm.Success) { $sm.Groups[2].Value } else { '' }); ShowMs = $(if ($sm.Success) { [int]$sm.Groups[3].Value } else { $null })
        ShowLine = "$($wl | Select-Object -Last 1)"; ShowN = $wl.Count; Laps = $(if ($sm.Success) { $sm.Groups[4].Value } else { '' })
        Req = $req.Text; ReqN = $req.N; Calls = $calls
    }
}

# ---- the cases ---------------------------------------------------------------------
# Setup builds the chat and what stands around it on the rig and returns @{ Chat; Labels } ; Late runs once the host lists the chat.

$script:OnCases = [ordered]@{}

$script:OnCases['a'] = @{ What = 'click 1: an idle chat with a tab in its folder''s window'; Expect = @(0); Setup = { param($rig)
        $c = New-OnChat $rig 'a' 'open a tab' 'ons-a'
        $w = Start-OnCode $rig 'ons-a - Visual Studio Code' 1
        Set-OnSession $rig $c $w.Kids[0] 'idle'
        Write-OnTabs $rig $w.Proc @($c) -Window 'ons-a'
        @{ Chat = $c; Labels = @{ [string]$w.Proc.Id = 'code1' } } } }

$script:OnCases['b'] = @{ What = 'click 2: an idle chat with no tab and no live process, its folder''s window open (the tab opens in that window)'; Expect = @(0); Setup = { param($rig)
        $c = New-OnChat $rig 'b' 'open b no tab' 'ons-b'
        $w = Start-OnCode $rig 'ons-b - Visual Studio Code' 0
        Write-OnTabs $rig $w.Proc @() -Window 'ons-b' -Folders @($c.Cwd)
        @{ Chat = $c; Labels = @{ [string]$w.Proc.Id = 'code1' } } } }

$script:OnCases['c'] = @{ What = 'click 3: a tab in another folder''s window (PowerShell''s answer is the truth, 25 expected)'; Expect = @(); Setup = { param($rig)
        $c = New-OnChat $rig 'c' 'open c other window' 'ons-c'
        $w = Start-OnCode $rig 'ons-c-elsewhere - Visual Studio Code' 1
        Set-OnSession $rig $c $w.Kids[0] 'idle'
        Write-OnTabs $rig $w.Proc @($c) -Window 'ons-c-elsewhere' -Folders @((Join-Path $rig.Work 'ons-c-elsewhere'))
        @{ Chat = $c; Labels = @{ [string]$w.Proc.Id = 'code1' } } } }

$script:OnCases['d'] = @{ What = 'click 4: a busy turn'; Expect = @(10); Setup = { param($rig)
        $c = New-OnChat $rig 'd' 'open d busy turn' 'ons-d'
        $w = Start-OnCode $rig 'ons-d - Visual Studio Code' 1
        Set-OnSession $rig $c $w.Kids[0] 'busy'
        Write-OnTabs $rig $w.Proc @($c) -Window 'ons-d'
        @{ Chat = $c; Labels = @{ [string]$w.Proc.Id = 'code1' } } } }

$script:OnCases['e'] = @{ What = 'click 5: a chatq job running into the chat (a job file and a run state, as the vectors fake them)'; Expect = @(16); Setup = { param($rig)
        $c = New-OnChat $rig 'e' 'open e job' 'ons-e'
        $w = Start-OnCode $rig 'ons-e - Visual Studio Code' 0
        @{ Chat = $c; Labels = @{ [string]$w.Proc.Id = 'code1' }; Code = $w.Proc.Id } }
    Late = { param($rig, $ctx)
        $q = Join-Path $rig.Data 'queue'
        New-Item -ItemType Directory -Force $q | Out-Null
        $job = [ordered]@{ id = 'j-on-e'; seq = 1; kind = 'prompt'; state = 'running'; sessionId = $ctx.Chat.Id; cwd = $ctx.Chat.Cwd; prompt = 'go on'; createdAt = (Get-Date).ToUniversalTime().ToString('o'); title = 'open e job' }
        [IO.File]::WriteAllText((Join-Path $q 'j-on-e.json'), (ConvertTo-Json $job -Compress))
        $rs = [ordered]@{ jobId = 'j-on-e'; phase = 'running'; hostPids = @([int]$ctx.Code); title = 'open e job' }
        [IO.File]::WriteAllText((Join-Path $rig.Data 'run-state'), (ConvertTo-Json $rs -Compress))
        # the host's snapshot takes the job in (its row may change key or state) before the chip is hovered
        Start-Sleep -Seconds 6 } }

$script:OnCases['f'] = @{ What = 'click 6: a chat held by a terminal claude (a claude whose parent is no VS Code)'; Expect = @(20); Setup = { param($rig)
        $c = New-OnChat $rig 'f' 'open f terminal' 'ons-f'
        $p = Start-OnFakeProc $rig 'claude'
        Set-OnSession $rig $c $p 'idle' 'cli'
        @{ Chat = $c; Labels = @{} } } }

$script:OnCases['g'] = @{ What = 'click 7: an SDK-made chat (entrypoint sdk-cli in its head)'; Expect = @(21, 26); Setup = { param($rig)
        $c = New-OnChat $rig 'g' 'open g sdk made' 'ons-g' 'sdk-cli'
        @{ Chat = $c; Labels = @{} } } }

$script:OnCases['h'] = @{ What = 'click 10: a chat whose transcript only the index finds (its file leaves the Claude home once the chip is on, a chat-index.csv row names it): native finds it by the index as PowerShell does - the same code and request, no fell-back line'; Expect = @(0); Setup = { param($rig)
        $c = New-OnChat $rig 'h' 'open h index only' 'ons-h'
        $w = Start-OnCode $rig 'ons-h - Visual Studio Code' 1
        Set-OnSession $rig $c $w.Kids[0] 'idle'
        @{ Chat = $c; Labels = @{ [string]$w.Proc.Id = 'code1' } } }
    # the host lists a chat only by a transcript in the home, so the file leaves it after the chip is on: the folder search finds none, the index row still names it (both modes look it up there)
    AfterHover = { param($rig, $ctx)
        $c = $ctx.Chat
        $out = Join-Path $rig.Root 'elsewhere'
        New-Item -ItemType Directory -Force $out | Out-Null
        $moved = Join-Path $out "$($c.Id).jsonl"
        Move-Item -LiteralPath $c.Path -Destination $moved
        $f = Get-Item -LiteralPath $moved
        $row = [pscustomobject]@{ Provider = 'claude'; Path = $f.FullName; Size = $f.Length; Mtime = [DateTimeOffset]::new($f.LastWriteTimeUtc).ToUnixTimeMilliseconds(); Id = $c.Id
            Title = $c.Title; Titled = 'True'; Group = 'ons-h'; Hidden = 'False'; When = $f.LastWriteTime.ToString('o'); First = 'hello'; Last = 'hi'; Cwd = $c.Cwd; NoCwd = 'False' }
        $row | Export-Csv -LiteralPath (Join-Path $rig.Data 'chat-index.csv') -NoTypeInformation -Encoding UTF8 } }

$script:OnCases['i'] = @{ What = 'a code.cmd that exits 1: 41 in both'; Expect = @(41); CodeExit = 1; Setup = { param($rig)
        $c = New-OnChat $rig 'i' 'open i code fails' 'ons-i'
        @{ Chat = $c; Labels = @{} } } }

$script:OnCases['j'] = @{ What = 'click 11: the same chat twice, quickly (code.cmd takes 3 s): one ended, one request'; Expect = @(0); CodeSecs = 3; Times = 2; Setup = { param($rig)
        $c = New-OnChat $rig 'j' 'open j twice' 'ons-j'
        @{ Chat = $c; Labels = @{} } } }

# one mode of a case on a fresh sandbox, then torn down
function Invoke-OnMode {
    param([string]$Letter, [string]$Mode)
    $case = $script:OnCases[$Letter]
    $ce = if ($case.CodeExit) { [int]$case.CodeExit } else { 0 }
    $cs = if ($case.CodeSecs) { [int]$case.CodeSecs } else { 0 }
    $rig = New-OnRig "ons-$Letter" $Mode $ce $cs
    try {
        $ctx = & $case.Setup $rig
        $null = Start-OnHost $rig
        if (-not (Wait-OnChat $rig $ctx.Chat)) { throw "the host does not list the chat $($ctx.Chat.Id) in 40 s ($Mode); $($rig.Data)\logs" }
        if ($case.Late) { & $case.Late $rig $ctx }
        $times = if ($case.Times) { [int]$case.Times } else { 1 }
        Invoke-OnClick $rig $ctx.Chat $ctx.Labels -Times $times -AfterHover $case.AfterHover -Ctx $ctx
    } finally { Remove-OnRig $rig }
}

function Format-OnMs($v) { if ($null -eq $v) { '-' } else { "$v" } }

# the case run both ways, and the checks between them
function Invoke-OnCase {
    param([string]$Letter)
    $id = "open-native.$Letter"
    $case = $script:OnCases[$Letter]
    $ps = Invoke-OnMode $Letter 'ps'
    $nat = Invoke-OnMode $Letter 'native'
    Write-Host "  PS     : code $($ps.Code) in $(Format-OnMs $ps.Ms) ms; show (chip) '$($ps.ShowLine)'"
    Write-Host "  native : code $($nat.Code) in $(Format-OnMs $nat.Ms) ms, judged $(Format-OnMs $nat.JudgedMs) ms; show (chip) '$($nat.ShowLine)'"
    Write-Host "  PS     : request $($ps.Req) ($($ps.ReqN)); code.cmd $($ps.Calls.Count) call(s) $($ps.Calls -join ' | '); front '$($ps.Front)'"
    Write-Host "  native : request $($nat.Req) ($($nat.ReqN)); code.cmd $($nat.Calls.Count) call(s) $($nat.Calls -join ' | '); front '$($nat.Front)'"
    Check $id ($ps.Ended -and $nat.Ended) "both modes ended: PS $($ps.Ended), native $($nat.Ended)"
    Check $id ($ps.NativeN -eq 0) 'the PowerShell run logged no native line (CHATQ_OPEN=ps)'
    Check $id ($nat.NativeN -eq 1) "the native run logged 'open: <sid8> native' once ($($nat.NativeN))"
    if ($case.Expect.Count) {
        Check $id ($ps.Code -in $case.Expect) "PowerShell's code $($ps.Code) is the spec's $($case.Expect -join ' or ')"
        Check $id ($nat.Code -in $case.Expect) "native's code $($nat.Code) is the spec's $($case.Expect -join ' or ')"
    }
    Check $id ($ps.Code -eq $nat.Code) "same code: PS $($ps.Code), native $($nat.Code)"
    Check $id (($ps.Req -ceq $nat.Req) -and ($ps.ReqN -eq $nat.ReqN)) "same request: PS '$($ps.Req)' x$($ps.ReqN), native '$($nat.Req)' x$($nat.ReqN)"
    Check $id (($ps.Calls -join '|') -ceq ($nat.Calls -join '|')) "same code.cmd calls: PS $($ps.Calls.Count) '$($ps.Calls -join ' | ')', native $($nat.Calls.Count) '$($nat.Calls -join ' | ')'"
    Check $id ($ps.Outcome -eq $nat.Outcome) "same show (chip) outcome: PS '$($ps.Outcome)', native '$($nat.Outcome)'"
    Check $id (($ps.EndedN -eq 1) -and ($nat.EndedN -eq 1)) "one ended line each: PS $($ps.EndedN), native $($nat.EndedN)"
    Check $id ($nat.Fell -eq '') "native did not fall back ('$($nat.Fell)')"
    Check $id (($ps.ShowN -eq 1) -and ($nat.ShowN -eq 1) -and ($nat.ShowLine -match '\(native')) "one show (chip) line each, native's tagged: PS $($ps.ShowN), native $($nat.ShowN)"
    Check $id (($null -ne $nat.Judged) -eq ($nat.Calls.Count -gt 0)) "native logs judged exactly when code.cmd ran: judged '$($nat.Judged)', code.cmd $($nat.Calls.Count) call(s)"
    Check $id (($null -eq $nat.JudgedMs) -or ($nat.JudgedMs -le $nat.Ms)) "judged ($(Format-OnMs $nat.JudgedMs) ms) is not after the end ($(Format-OnMs $nat.Ms) ms)"
    Check $id (($null -ne $nat.Ms) -and ($null -ne $ps.Ms) -and ($nat.Ms -lt $ps.Ms)) "native ends sooner: native $(Format-OnMs $nat.Ms) ms, PS $(Format-OnMs $ps.Ms) ms"
    if ($Letter -eq 'a') {
        Hand $id 'clicks 8 and 9 by hand (a new window to the front with another app in front; the same under CHATQ_NOFRONT) or with -Real: the sandbox runs under CHATQ_NOFRONT and its windows are fake, so the raise is only seen refused'
    }
    $same = ($ps.Code -eq $nat.Code) -and ($ps.Req -ceq $nat.Req) -and (($ps.Calls -join '|') -ceq ($nat.Calls -join '|'))
    $null = $script:OnRows.Add([pscustomobject]@{ Case = $Letter; What = $case.What; Ps = $ps; Nat = $nat; Same = $same })
}

# ---- -Real: Tier 1 on this PC ------------------------------------------------------

# the data path of a host's command line (--host "<path>"), spelled one way: full, backslashes, no trailing slash
function Format-OnDataArg([string]$Cmd) {
    # \s before --host: a console's --host-pid is not a host
    $m = [regex]::Match($Cmd, '\s--host\s+"?([^"]+?)"?\s*$')
    if (-not $m.Success) { return '' }
    try { ([IO.Path]::GetFullPath($m.Groups[1].Value.Trim())).TrimEnd('\').ToLowerInvariant() } catch { '' }
}

function Get-OnHostProcs([string]$Data) {
    $want = ''
    try { $want = ([IO.Path]::GetFullPath($Data)).TrimEnd('\').ToLowerInvariant() } catch {}
    @(Get-CimInstance Win32_Process -Filter "Name LIKE 'chatq-overlay%'" -ErrorAction SilentlyContinue |
            Where-Object { $_.CommandLine -and ($_.CommandLine -match '\s--host\s') -and (
                    ($_.CommandLine.IndexOf($Data, [StringComparison]::OrdinalIgnoreCase) -ge 0) -or ($want -and (Format-OnDataArg $_.CommandLine) -eq $want)) })
}

function Start-OnRealHost {
    param([string]$Exe, [string]$Data, [hashtable]$Env, [string[]]$Drop = @())
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe, ('--host "' + $Data + '"'))
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.WorkingDirectory = $HOME
    foreach ($k in $Drop) { if ($psi.Environment.ContainsKey($k)) { $null = $psi.Environment.Remove($k) } }
    foreach ($k in $Env.Keys) { $psi.Environment[$k] = [string]$Env[$k] }
    [Diagnostics.Process]::Start($psi)
}

# the host stopped by an overlay-cmd line and waited for (never killed); $true when it is gone
function Stop-OnRealHost {
    param([string]$Data, [int]$WaitMs = 15000)
    $stamp = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffffZ')
    [IO.File]::AppendAllText((Join-Path $Data 'overlay-cmd'), "$stamp stop`n")
    Wait-OnFor { -not (Get-OnHostProcs $Data) } $WaitMs
}

# each window with its tabs, from data\open-tabs (only files of a live process)
function Get-OnRealWindows([string]$Data) {
    $dir = Join-Path $Data 'open-tabs'
    if (-not (Test-Path -LiteralPath $dir)) { return @() }
    @(Get-ChildItem -LiteralPath $dir -Filter *.json -File -ErrorAction SilentlyContinue | ForEach-Object {
            try { $o = (Read-LiveFile $_.FullName) | ConvertFrom-Json } catch { return }
            if ($o -and $o.pid -and (Get-Process -Id ([int]$o.pid) -ErrorAction SilentlyContinue)) { $o }
        })
}

function Get-OnRealRows([string]$Data) {
    $f = Join-Path $Data 'overlay.json'
    if (-not (Test-Path -LiteralPath $f)) { return @() }
    $s = (Read-LiveFile $f) | ConvertFrom-Json
    @(foreach ($l in 'rows', 'recent', 'recentMore') { foreach ($r in @($s.$l)) { if ($r -and $r.sessionId -and ([string]$r.provider -in 'claude', '')) { $r } } })
}

function Format-OnPath([string]$p) { ([string]$p).TrimEnd('\', '/').ToLowerInvariant() }

# the newest VS Code extension output log for this extension
function Get-OnExtLog {
    $root = Join-Path $env:APPDATA 'Code\logs'
    if (-not (Test-Path -LiteralPath $root)) { return $null }
    Get-ChildItem -LiteralPath $root -Recurse -File -Filter '*Cyberdeck*' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
}

# the foreground window's process name: a read, nothing more
function Get-OnForeground {
    $h = [LiveWin]::Foreground()
    $fpid = [LiveWin]::PidOf($h)
    $n = '-'
    if ($fpid) { try { $n = (Get-Process -Id $fpid -ErrorAction Stop).ProcessName } catch { $n = "pid$fpid" } }
    [pscustomobject]@{ Hwnd = $h; Name = $n }
}

# One real click, recorded: the panel's lines, watcher.log's, the extension's, the foreground 2 s after the end.
function Invoke-OnRealClick {
    param([string]$Data, $Ov, $Row, [string]$Label, [int]$Times = 1)
    $sid = [string]$Row.sessionId
    $sid8 = $sid.Substring(0, 8)
    $logs = Join-Path $Data 'logs'
    $pf = Join-Path $logs 'overlay-panel.log'
    $wf = Join-Path $logs 'watcher.log'
    $ext = Get-OnExtLog
    $pOff = (Read-LiveFile $pf).Length
    $wOff = (Read-LiveFile $wf).Length
    $eOff = if ($ext) { (Read-LiveFile $ext.FullName).Length } else { 0 }
    $key = [string]$Row.key
    if (-not $key) { $key = "s:$sid" }
    if (-not (Send-OnHoverChip $Ov $key)) { return [pscustomobject]@{ Label = $Label; Sid8 = $sid8; Skipped = "the chip did not come on $key (the row is not drawn in the panel)" } }
    for ($i = 0; $i -lt $Times; $i++) { $null = Send-OnDrive $Ov 'click open' -SettleMs ($(if ($i -lt $Times - 1) { 600 } else { 50 })) }
    $ended = Wait-OnFor { [regex]::IsMatch((Get-OnNew (Read-LiveFile $pf) $pOff), "open: $sid8 ended") } 120000
    $fg = $null
    if ($ended) { Start-Sleep -Seconds 2; $fg = Get-OnForeground }
    $null = Wait-OnFor { [regex]::IsMatch((Get-OnNew (Read-LiveFile $pf) $pOff), "open: $sid8 to the front") } 8000
    $p = Get-OnNew (Read-LiveFile $pf) $pOff
    $pl = @($p -split "`r?`n" | Where-Object { $_ -match "open: $sid8 " })
    $m = [regex]::Match(($pl -join "`n"), "open: $sid8 ended (-?\d+) after (\d+) ms")
    $j = [regex]::Match(($pl -join "`n"), "open: $sid8 judged (-?\d+) after (\d+) ms")
    $fr = "$(@($pl | Where-Object { $_ -match 'to the front' }) | Select-Object -First 1)"
    $frMs = [regex]::Match($fr, '(\d+) ms after the click').Groups[1].Value
    $w = @((Get-OnNew (Read-LiveFile $wf) $wOff) -split "`r?`n" | Where-Object { $_ -match "show \(chip\) ${sid8}:" } | Select-Object -Last 1)
    $extLine = ''
    $ext2 = Get-OnExtLog
    if ($ext2) {
        $off = if ($ext -and $ext.FullName -eq $ext2.FullName) { $eOff } else { 0 }
        $extLine = "$(@((Get-OnNew (Read-LiveFile $ext2.FullName) $off) -split "`r?`n" | Where-Object { $_ -match "open ${sid8}: .*ms -" } | Select-Object -Last 1))"
    }
    $null = Send-OnDrive $Ov 'hover -' -SettleMs 700
    [pscustomobject]@{
        Label = $Label; Sid8 = $sid8; Skipped = ''; Ended = $ended; Code = $(if ($m.Success) { [int]$m.Groups[1].Value } else { $null }); Ms = $(if ($m.Success) { [int]$m.Groups[2].Value } else { $null })
        Judged = $(if ($j.Success) { [int]$j.Groups[2].Value } else { $null }); EndedN = @($pl | Where-Object { $_ -match 'ended' }).Count; NativeN = @($pl | Where-Object { $_ -match "open: $sid8 native$" }).Count
        Fell = "$(@($pl | Where-Object { $_ -match 'native fell back' }) | Select-Object -First 1)"
        Front = $fr; FrontMs = $frMs; Show = "$($w | Select-Object -Last 1)"; Ext = $extLine
        Foreground = $(if ($fg) { $fg.Name } else { '-' })
    }
}

function Write-OnRealResult($r, [string]$Pass) {
    if ($r.Skipped) { Write-Host "SKIP real $Pass $($r.Label) $($r.Sid8): $($r.Skipped)"; return }
    $front = if ($r.Front) { ($r.Front -replace '^.*to the front: ', '') } else { '(no to-the-front line)' }
    Write-Host ("  real {0} {1} {2}: code {3}, click->ended {4} ms, judged {5} ms, front '{6}' ({7} ms after the click), foreground 2 s after: {8}" -f $Pass, $r.Label, $r.Sid8, $r.Code, (Format-OnMs $r.Ms), (Format-OnMs $r.Judged), $front, $(if ($r.FrontMs) { $r.FrontMs } else { '-' }), $r.Foreground)
    Write-Host "       show (chip): $($r.Show)"
    Write-Host "       extension : $(if ($r.Ext) { $r.Ext.Trim() } else { '(no open line)' })"
}

# Deferred: DEFERRED.md "Clicks of the native open not run on real data"
function Invoke-OnReal {
    $id = 'open-native.real'
    $data = Join-Path $Tool 'data'
    $rigExe = Get-OnExe
    if (-not (Test-Path -LiteralPath $data)) { throw "the installed tool's data folder $data does not exist (-Tool $Tool)" }
    $prior = @(Get-OnHostProcs $data)
    $installed = $null
    if ($prior.Count) { $installed = "$(($prior | Where-Object { $_.ExecutablePath } | Select-Object -First 1).ExecutablePath)" }
    if ($prior.Count -and -not $installed) {
        Check $id $false "the installed host's exe path is unreadable (an elevated host?): it could not be started again, so nothing is stopped"
        return
    }
    # a host whose data path this script cannot read might be the real one: do not start a second beside it
    $odd = @(Get-CimInstance Win32_Process -Filter "Name LIKE 'chatq-overlay%'" -ErrorAction SilentlyContinue |
            Where-Object { $_.CommandLine -and ($_.CommandLine -match '\s--host\s') -and -not (Format-OnDataArg $_.CommandLine) })
    if ($odd.Count) {
        Check $id $false "a host process (pid $(($odd | ForEach-Object { $_.ProcessId }) -join ', ')) has a command line whose data path cannot be read; nothing is stopped"
        return
    }
    Write-Host "  the host(s) on $data : $(if ($prior.Count) { ($prior | ForEach-Object { $_.ProcessId }) -join ', ' } else { 'none running' }); exe $installed"
    # the chats, read before the host is touched
    $rows = @(Get-OnRealRows $data)
    $wins = @(Get-OnRealWindows $data)
    $skipPrefix = @($Exclude | Where-Object { $_ })
    $usable = @($rows | Where-Object { $sid = [string]$_.sessionId; -not ($skipPrefix | Where-Object { $sid.StartsWith($_, [StringComparison]::OrdinalIgnoreCase) }) })
    $hasTab = { param($r) [bool]@($wins | Where-Object { @($_.tabs | Where-Object { [string]$_.sessionId -eq [string]$r.sessionId }).Count }).Count }
    $hasWin = { param($r) [bool]@($wins | Where-Object { @($_.folders | Where-Object { (Format-OnPath $_) -eq (Format-OnPath $r.cwd) }).Count }).Count }
    $idle = @($usable | Where-Object { ([string]$_.status -in 'idle', 'recent', '') -and $_.cwd -and (Test-Path -LiteralPath $_.cwd -PathType Container) })
    $pick = [ordered]@{}
    $pick['1 idle with a tab'] = @($idle | Where-Object { (& $hasTab $_) -and (& $hasWin $_) }) | Select-Object -First 1
    $pick['2 idle, no tab, folder has a window'] = @($idle | Where-Object { (-not (& $hasTab $_)) -and (& $hasWin $_) }) | Select-Object -First 1
    $pick['4 busy'] = @($usable | Where-Object { [string]$_.status -eq 'busy' }) | Select-Object -First 1
    $pick['8a folder has no window'] = @($idle | Where-Object { (-not (& $hasTab $_)) -and (-not (& $hasWin $_)) }) | Select-Object -First 1
    # 3: the chat's tab stands in a window, and no window with that tab has the chat's own folder
    $pick['3 tab in another folder''s window'] = @($idle | Where-Object { $r = $_
            (& $hasTab $r) -and -not @($wins | Where-Object { $w = $_
                    @($w.tabs | Where-Object { [string]$_.sessionId -eq [string]$r.sessionId }).Count -and @($w.folders | Where-Object { (Format-OnPath $_) -eq (Format-OnPath $r.cwd) }).Count }).Count }) | Select-Object -First 1
    # 7 and 10 read the transcripts and the index (reads only; nothing is written)
    $claudeHome = if ($env:CLAUDE_CONFIG_DIR) { $env:CLAUDE_CONFIG_DIR } else { Join-Path $env:USERPROFILE '.claude' }
    $projects = Join-Path $claudeHome 'projects'
    $sdkPick = $null
    $idxPick = $null
    if (Test-Path -LiteralPath $projects) {
        $dirs = @(Get-ChildItem -LiteralPath $projects -Directory -ErrorAction SilentlyContinue)
        $byId = @{}
        $idxFile = Join-Path $data 'chat-index.csv'
        if (Test-Path -LiteralPath $idxFile) { try { foreach ($x in @(Import-Csv -LiteralPath $idxFile -Encoding UTF8)) { if ($x.Id) { $byId[[string]$x.Id] = $x } } } catch {} }
        foreach ($r in $idle) {
            $sid = [string]$r.sessionId
            $slug = ([string]$r.cwd).TrimEnd('\', '/') -replace '[^A-Za-z0-9]', '-'
            $own = Join-Path (Join-Path $projects $slug) "$sid.jsonl"
            # 10: the index names a file that is there, and projects/<slug of cwd> has none
            if (-not $idxPick -and -not (Test-Path -LiteralPath $own) -and $byId.ContainsKey($sid) -and $byId[$sid].Path -and (Test-Path -LiteralPath $byId[$sid].Path -PathType Leaf)) { $idxPick = $r }
            # 7: the head's first entrypoint is an SDK's (Get-ChatUnlistedWhy 'head')
            if (-not $sdkPick) {
                $file = if (Test-Path -LiteralPath $own) { $own } else { @($dirs | ForEach-Object { Join-Path $_.FullName "$sid.jsonl" } | Where-Object { Test-Path -LiteralPath $_ }) | Select-Object -First 1 }
                if ($file) {
                    $head = ''
                    try {
                        $fs = [IO.File]::Open($file, 'Open', 'Read', 'ReadWrite')
                        try { $buf = New-Object byte[] 65536; $n = $fs.Read($buf, 0, $buf.Length); $head = [Text.Encoding]::UTF8.GetString($buf, 0, $n) } finally { $fs.Dispose() }
                    } catch {}
                    $em = [regex]::Match($head, '"entrypoint":\s*"([^"]*)"')
                    if ($em.Success -and $em.Groups[1].Value -cin 'sdk-cli', 'sdk-ts', 'sdk-py') { $sdkPick = $r }
                }
            }
            if ($sdkPick -and $idxPick) { break }
        }
    }
    $pick['7 SDK-made (sdk entrypoint in its head)'] = $sdkPick
    $pick['10 transcript only the index finds'] = $idxPick
    $list = @()
    foreach ($k in $pick.Keys) {
        if (-not $pick[$k] -and $k -match '^(3|7|10) ') { Hand $id "case $k : no such chat on this PC (usable rows $($usable.Count) of $($rows.Count)); by hand"; continue }
        if ($pick[$k]) { $list += , @($k, $pick[$k], 1); Write-Host "  picked '$k': $(([string]$pick[$k].sessionId).Substring(0, 8)) $(Format-OnPath $pick[$k].cwd)" }
        else { Write-Host "SKIP real $k : this PC has no such chat (usable rows $($usable.Count) of $($rows.Count), windows with tabs $($wins.Count))" }
    }
    $twice = if ($pick['2 idle, no tab, folder has a window']) { $pick['2 idle, no tab, folder has a window'] } else { $pick['1 idle with a tab'] }
    if ($twice) { $list += , @('11 the same twice', $twice, 2) } else { Write-Host 'SKIP real 11 the same twice : no idle chat to click' }
    $tabChat = $pick['1 idle with a tab']
    if (-not $list.Count) { Check $id $true 'no real chat to click here: every click is a SKIP'; return }
    $rigHost = $null
    try {
        if ($prior.Count) {
            if (-not (Stop-OnRealHost $data 15000)) { Check $id $false "the installed host on $data did not stop in 15 s after the overlay-cmd stop line; nothing killed, no rig started"; return }
            Check $id $true 'the installed host stopped by an overlay-cmd stop line'
        }
        $passes = @(, @('native', $true))
        if ($Compare) { $passes += , @('ps', $false) }
        $got = @{}
        foreach ($pass in $passes) {
            $envp = @{ CHATQ_PANEL_DRIVE = (Join-Path $data 'drive-rig') }
            $envp['CHATQ_OPEN'] = $(if ($pass[1]) { 'native' } else { 'ps' })
            $rigHost = Start-OnRealHost $rigExe $data $envp @('CHATQ_OPEN', 'CHATQ_NOFRONT', 'CHATQ_CLOAK', 'CHATQ_PANEL_DRIVE')
            $ov = [pscustomobject]@{ Process = $rigHost; Drive = (Join-Path $data 'drive-rig'); UiFile = (Join-Path $data 'overlay-ui.json') }
            if (Test-Path -LiteralPath $ov.UiFile) { Remove-Item -LiteralPath $ov.UiFile -Force -ErrorAction SilentlyContinue }
            $up = Wait-OnFor { $u = Get-LiveUi $ov; [bool]($u -and $u.drawn) } 45000
            Check $id $up "the rig host ($($pass[0])) is up and its panel drew"
            if (-not $up) { return }
            Start-Sleep -Seconds 2
            foreach ($c in $list) {
                $r = Invoke-OnRealClick $data $ov $c[1] $c[0] $c[2]
                Write-OnRealResult $r $pass[0]
                if ($r.Skipped) { continue }
                $got["$($pass[0])|$($c[0])"] = $r
                Check $id ([bool]$r.Ended) "$($pass[0]) $($c[0]): an ended line (code $($r.Code), $(Format-OnMs $r.Ms) ms)"
                if ($pass[1]) { Check $id (($r.NativeN -ge 1) -or [bool]$r.Fell) "$($pass[0]) $($c[0]): the native open ran ('open: $($r.Sid8) native')" }
                if ($c[2] -eq 2) { Check $id ($r.EndedN -eq 1) "$($pass[0]) $($c[0]): one ended line for two clicks ($($r.EndedN))" }
                Start-Sleep -Seconds 2
            }
            $null = Stop-OnRealHost $data 15000
            $rigHost = $null
        }
        if ($Compare) {
            foreach ($c in $list) {
                $n = $got["native|$($c[0])"]; $p = $got["ps|$($c[0])"]
                if ($n -and $p) {
                    Check $id ($n.Code -eq $p.Code) "$($c[0]): same code, native $($n.Code) ($(Format-OnMs $n.Ms) ms), PS $($p.Code) ($(Format-OnMs $p.Ms) ms)"
                }
            }
        }
        # case 9: the same as an idle chat with a tab, nothing allowed to come forward
        if ($tabChat) {
            $envp = @{ CHATQ_PANEL_DRIVE = (Join-Path $data 'drive-rig'); CHATQ_OPEN = 'native'; CHATQ_NOFRONT = '1' }
            $rigHost = Start-OnRealHost $rigExe $data $envp @('CHATQ_CLOAK', 'CHATQ_PANEL_DRIVE')
            $ov = [pscustomobject]@{ Process = $rigHost; Drive = (Join-Path $data 'drive-rig'); UiFile = (Join-Path $data 'overlay-ui.json') }
            if (Test-Path -LiteralPath $ov.UiFile) { Remove-Item -LiteralPath $ov.UiFile -Force -ErrorAction SilentlyContinue }
            $up = Wait-OnFor { $u = Get-LiveUi $ov; [bool]($u -and $u.drawn) } 45000
            Check $id $up 'the rig host (native, CHATQ_NOFRONT=1) is up'
            if ($up) {
                Start-Sleep -Seconds 2
                $before = Get-OnForeground
                $r = Invoke-OnRealClick $data $ov $tabChat '9 NOFRONT' 1
                Write-OnRealResult $r 'native'
                if (-not $r.Skipped) {
                    Check $id ([bool]$r.Ended) "9: ended (code $($r.Code))"
                    Check $id ([bool]$r.Front -and ($r.Front -match 'refused|NOFRONT')) "9: the log says the raise was refused: '$($r.Front)'"
                    # CHATQ_NOFRONT holds the overlay's raise only: VS Code's own `code` run and the
                    # extension's open may still bring its window forward (2026-12-02: brave -> Code,
                    # the raise refused), so the foreground is said, not checked
                    Write-Host "  9: the foreground was $($before.Name) before the click, $($r.Foreground) 2 s after (VS Code may bring itself forward)"
                }
            }
            $null = Stop-OnRealHost $data 15000
            $rigHost = $null
        }
    } finally {
        # only the rig host gets a stop line here (the installed one was stopped once, or never); then wait for no host before the restore
        if ($rigHost -and -not $rigHost.HasExited) { $null = Stop-OnRealHost $data 15000 }
        if ($rigHost -and -not $rigHost.HasExited) { Write-Host "  the rig host $($rigHost.Id) is still up after the stop line; left alone, not killed" }
        $null = Wait-OnFor { -not (Get-OnHostProcs $data) } 20000
        if ($installed -and -not (Get-OnHostProcs $data)) {
            $null = Start-OnRealHost $installed $data @{} @('CHATQ_OPEN', 'CHATQ_NOFRONT', 'CHATQ_CLOAK', 'CHATQ_PANEL_DRIVE')
            $t0 = Get-Date
            $ovj = Join-Path $data 'overlay.json'
            $holds = Wait-OnFor { (@(Get-OnHostProcs $data).Count -ge 1) -and (Test-Path -LiteralPath $ovj) -and ((Get-Item -LiteralPath $ovj).LastWriteTime -gt $t0) } 20000
            Check $id $holds "the installed host ($installed) is back on $data and holds (a host process, overlay.json written since)"
        } elseif ($installed) {
            Check $id $false "the installed host could not be started again: a host is already on $data"
        } else {
            Write-Host '  no host was running at the start, so none is started at the end'
        }
    }
    Hand $id 'case 8b by hand: VS Code not running at all (close it, click an idle chat whose folder has no window, expect 0 and in front within 5 s of ended)'
    Hand $id 'cases 5 and 6 on real data by hand: 5 sends a prompt into a real chat, 6 needs a terminal claude holding a chat'
}

# ---- the opening wheel -----------------------------------------------------------------

# the panel's own window (drawn.pos[0], PANEL) of the rig's panel child, $null for none
function Get-OnPanelWindow($Ov) {
    $u = Get-LiveUi $Ov
    if (-not $u -or -not $u.drawn -or -not $u.drawn.pos) { return $null }
    $p = @($u.drawn.pos[0])
    @([LiveWin]::Windows([int]$Ov.PanelPid) | Where-Object { $_.Visible -and $_.X -eq $p[0] -and $_.Y -eq $p[1] -and $_.W -gt 0 }) | Select-Object -First 1
}

# Panel view, native, code.cmd held 6 s so the open lasts: the chat clicked through the
# seam, the pointer taken off the panel (hover -), then the panel's window captured
# while the open runs and after it ends. Since 1.3.21 the wheel stops once the chat's
# window is found and raised (App::wheel), while code -n still runs.
# -Letter: a (a tile, the chat live in its folder's window: the wheel stops at the
# raise, 0.1 s in, with the open still running) or b (a Recent line, no process, and
# no window on its folder: nothing to raise, so the wheel turns until the open ends).
function Invoke-OnWheel {
    param([string]$Letter)
    $id = "open-native.wheel-$Letter"
    $rig = New-OnRig "ons-wheel-$Letter" 'native' 0 6
    try {
        $ctx = if ($Letter -eq 'b') {
            # case b, but the one window is another folder's
            $c = New-OnChat $rig 'b' 'open b no tab' 'ons-b'
            $w = Start-OnCode $rig 'ons-b-elsewhere - Visual Studio Code' 0
            Write-OnTabs $rig $w.Proc @() -Window 'ons-b-elsewhere'
            @{ Chat = $c; Labels = @{ [string]$w.Proc.Id = 'code1' } }
        } else { & $script:OnCases[$Letter].Setup $rig }
        $ov = Start-OnHost $rig
        if (-not (Wait-OnChat $rig $ctx.Chat)) { throw "the host does not list the chat $($ctx.Chat.Id) in 40 s; $($rig.Data)\logs" }
        $row = Get-OnRow $rig $ctx.Chat.Id
        $key = [string]$row.Row.key
        $sid8 = $ctx.Chat.Id.Substring(0, 8)
        $w = Get-OnPanelWindow $ov
        if (-not $w) { throw 'no panel window at drawn.pos[0]' }
        $pOff = (Get-OnLog $rig 'overlay-panel.log').Length
        if (-not (Send-OnHoverChip $ov $key)) { throw "the chip did not come on $key" }
        $null = Send-OnDrive $ov 'click open' -SettleMs 0
        $null = Send-OnDrive $ov 'hover -' -SettleMs 400
        $ui = Get-LiveUi $ov
        $frames = [Collections.ArrayList]::new()
        $t = [Diagnostics.Stopwatch]::StartNew()
        while ($t.ElapsedMilliseconds -lt 1500) { $null = $frames.Add((Save-LiveCapture $w.Hwnd)); Start-Sleep -Milliseconds 70 }
        $log = Get-OnNew (Get-OnLog $rig 'overlay-panel.log') $pOff
        $endedEarly = $log -match "open: $sid8 ended"
        $null = $frames[0].Save((Join-Path $rig.Sb.Shots 'during-0.png'), [Drawing.Imaging.ImageFormat]::Png)
        $null = $frames[[int]($frames.Count / 2)].Save((Join-Path $rig.Sb.Shots 'during-mid.png'), [Drawing.Imaging.ImageFormat]::Png)
        # each frame pair's change: a mark-sized box (20 px a side at the panel's scale), or a wider one
        $scale = [double]$w.W / 136
        $side = [Math]::Ceiling(20 * $scale)
        $moved = 0
        $small = 0
        $wide = [Collections.ArrayList]::new()
        # the union of the mark-sized boxes: where the opening row's mark turns
        $mark = $null
        for ($i = 1; $i -lt $frames.Count; $i++) {
            $d = Get-LiveDiff $frames[$i - 1] $frames[$i]
            if ($d.Count) {
                $moved++
                $bw = $d.Box[2] - $d.Box[0] + 1
                $bh = $d.Box[3] - $d.Box[1] + 1
                if ($bw -le $side -and $bh -le $side) {
                    $small++
                    if (-not $mark) { $mark = @($d.Box) }
                    else { $mark = @([Math]::Min($mark[0], $d.Box[0]), [Math]::Min($mark[1], $d.Box[1]), [Math]::Max($mark[2], $d.Box[2]), [Math]::Max($mark[3], $d.Box[3])) }
                } else { $null = $wide.Add("pair ${i}: $($d.Box -join ',') ${bw}x$bh") }
            }
        }
        $ended = Wait-OnFor { [regex]::IsMatch((Get-OnNew (Get-OnLog $rig 'overlay-panel.log') $pOff), "open: $sid8 ended") } 60000
        Start-Sleep -Milliseconds 800
        $a = Save-LiveCapture $w.Hwnd (Join-Path $rig.Sb.Shots 'after.png')
        Start-Sleep -Milliseconds 400
        $b = Save-LiveCapture $w.Hwnd
        # Stillness is read in the opening row's mark box only (the union of the boxes the
        # wheel moved in, padded 3 px), not over the whole panel: the Recent list redraws
        # on its own (a new line, an age turning over) and has nothing to do with the open.
        # Waiting for the list to settle first was the other way, but a list that never
        # settles would then hang or pass for nothing; the box says what the check means.
        $rect = if ($mark) {
            $x0 = [Math]::Max(0, $mark[0] - 3); $y0 = [Math]::Max(0, $mark[1] - 3)
            @($x0, $y0, ($mark[2] + 4 - $x0), ($mark[3] + 4 - $y0))
        } else { $null }
        $all = (Get-LiveDiff $a $b).Count
        $still = if ($rect) { (Get-LiveDiff $a $b -Rect $rect).Count } else { $all }
        Write-Host "  $key : $($frames.Count) frames in 1.5 s, $moved changed, $small of them mark-sized (${side} px a side, panel $($w.W) px wide); wider: $($wide -join '; '); after the end $still px moved in the mark box ($($rect -join ',')), $all in the whole panel; shots $($rig.Sb.Shots)"
        # reported, not checked: the chip a hover put up may stay while the open runs; it says nothing now (Chip::anew)
        Write-Host "  drawn.chip after hover - : '$($ui.drawn.chip)'"
        Check $id (-not $endedEarly) 'the open still ran while the frames were taken (code.cmd holds 6 s)'
        $raised = $log -match "open: $sid8 to the front: "
        if ($Letter -eq 'b') {
            Check $id (-not $raised) 'no window on the folder was found to raise while the frames were taken'
            Check $id ($small -ge [int](($frames.Count - 1) / 2)) "a mark-sized box moved in $small of $($frames.Count - 1) frame pairs with nothing hovered: the wheel turns until the open ends"
        } else {
            Check $id $raised "the chat's window was found and raised (or refused under CHATQ_NOFRONT) while the open ran"
            Check $id ($small -le 1) "a mark-sized box moved in $small of $($frames.Count - 1) frame pairs: the wheel stopped at the raise, before the open ended"
        }
        Check $id $ended 'the open ended'
        Check $id ($still -eq 0) "the opening row's mark stands still once the open ends ($still px moved in its box in 400 ms)"
        foreach ($f in $frames) { $f.Dispose() }
        $a.Dispose(); $b.Dispose()
    } finally { Remove-OnRig $rig }
}

# ---- the scenarios -------------------------------------------------------------------

$sc = [ordered]@{}
foreach ($k in @($script:OnCases.Keys)) {
    $letter = $k
    $sc["open-native.$letter"] = @{ What = $script:OnCases[$letter].What; Run = [scriptblock]::Create("Invoke-OnCase $letter") }
}
$sc['open-native.wheel-a'] = @{ What = 'the opening wheel on a tile stops once its window is raised, the open still running'; Run = { Invoke-OnWheel 'a' } }
$sc['open-native.wheel-b'] = @{ What = 'the opening wheel on a Recent line with no window turns, nothing hovered, and stops at the end'; Run = { Invoke-OnWheel 'b' } }
if ($Real) {
    $sc['open-native.real'] = @{ What = 'Tier 1 on this PC: real chats clicked through the drive seam (-Compare: native and PowerShell, then case 9, NOFRONT)'; Run = { Invoke-OnReal } }
}

if (-not $List) {
    # fail early and clearly when the exe is missing
    try { $null = Get-OnExe } catch { Write-Host "FAIL open-native : $($_.Exception.Message)"; exit 1 }
}
$onRc = 0
try {
    $onRc = Invoke-LiveScenarios -Script 'overlay-open-native' -Scenarios $sc -Only $Only -List:$List
} finally { Stop-OnAll }

if ($script:OnRows.Count) {
    Write-Host ''
    Write-Host ('{0,-4} {1,-22} {2,-34} {3}' -f 'case', 'PS code/ms', 'native code/ms (judged ms)', 'same?')
    foreach ($r in $script:OnRows) {
        $j = if ($null -ne $r.Nat.JudgedMs) { " ($($r.Nat.JudgedMs))" } else { '' }
        $fb = if ($r.Nat.Fell) { ' fell back' } else { '' }
        Write-Host ('{0,-4} {1,-22} {2,-34} {3}' -f $r.Case, "$($r.Ps.Code) / $(Format-OnMs $r.Ps.Ms)", "$($r.Nat.Code) / $(Format-OnMs $r.Nat.Ms)$j$fb", $(if ($r.Same) { 'yes' } else { 'NO' }))
    }
}
exit $onRc
