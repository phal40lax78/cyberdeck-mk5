<#
Stands in for the by-hand steps of TESTING.md S33 item 9 (cyberdeck -Width /
-Rows), S41 item 8 and S42 items 1, 5 and 6 (the cut-off switch on every
surface, the chip's skip, the auto-continue schedule), S23 items 15 and 17
(/compact and background work on a row), docs/testing-by-hand.md "Console"
(S26 item 1, "The Settings window, from the tray"),
docs/testing-by-hand.md "Replies on a cut-off chat" (the chip),
docs/testing-by-hand.md "What the host does for the panel", "Cut-off chats
and the reset ask" and "A window with no chat shows its
project", and the live alert of "The alerts the overlay's host sends". No eyes, mouse or keyboard: the real
`chatq-overlay.exe --host <data>` runs cloaked on a sandbox (a copy of the tool
in <sandbox>\tool, its data in tool\data, CLAUDE_CONFIG_DIR a sandbox, claude,
codex, gh and code stubs) and is driven by what a person's actions come to: the
panel's CHATQ_PANEL_DRIVE seam (App::drive_line in
native/overlay/src/app/pointer.rs), `overlay-cmd` verbs, `chatq` and
`cyberdeck` run as a shell would, transcripts and open-tabs files written as
Claude Code and the extension write them. What happened is read back from
overlay.json, overlay-ui.json, config.json, data\logs\overlay.log, the files the
act steps leave (outbox, auto, queue), the host's child processes
(Win32_Process) and a loopback ntfy server for the live alert.

Run:   pwsh -File tests/live/overlay-host-a.ps1 [-Only auto-continue-switch.1] [-List] [-Exe <chatq-overlay.exe>]
       powershell -File tests/live/overlay-host-a.ps1
The exe is the live target dir's (built first when older than the sources);
-Exe names another. -Only takes an id or a group (host-native-paths).

cli-config-setters       S33.9   cyberdeck -Width/-Rows: saved and followed, out of range said and kept out
collect-row-states       S23.15, S23.17  /compact reads 'command running'; background work words
live-alert-real-overlay  phone   the real host sends a live alert to a loopback ntfy
console-front            doors   the queue column's doors, its close and the log lines
live-alerts-chip         live alerts item 3   the chip's don't continue and continue, the balloon
host-native-paths        card, look, settings, ask, windows  no PowerShell step for any of them
auto-continue-switch     S41.8, S42.1, S42.6  the switch on every surface, the schedule
auto-continue-skip       S42.5   Don't continue: '- skipped'

Stays by hand (HAND lines): a real sleep and resume, a real limit and a real
phone, the console's real foreground over another window, a real tray menu, a
real click on a gear menu list, a real drag onto another button, a real balloon on the
desktop. Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

$script:Exe = $Exe
$script:HaRoot = Get-LiveRoot
$script:HaRigs = [System.Collections.ArrayList]::new()
$script:HaNtfys = [System.Collections.ArrayList]::new()

# ---- the host rig ------------------------------------------------------------

# A real host on a copy of the tool, cloaked, on a sandbox Claude home, every
# outside program a stub. -Config is laid under config.json's `overlay`,
# -Top at config.json's top level.
function New-HaRig {
    param([string]$Name, [hashtable]$Overlay, [hashtable]$Top, [hashtable]$Env)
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
    Copy-Item -LiteralPath (Join-Path $script:HaRoot 'Chat-Session-Agent-Mk5.ps1') -Destination $tool
    Copy-Item -Recurse -LiteralPath (Join-Path $script:HaRoot 'src') -Destination $tool
    . (Join-Path $PSScriptRoot 'rig-exe.ps1')
    Copy-RigExe -Repo $script:HaRoot -Tool $tool
    $ov = [ordered]@{ liveUsage = $false; copilotUsage = $false; codexUsage = $false; antigravityUsage = $false; autoStart = $false }
    if ($Overlay) { foreach ($k in $Overlay.Keys) { $ov[$k] = $Overlay[$k] } }
    $cfg = [ordered]@{ overlay = $ov }
    if ($Top) { foreach ($k in $Top.Keys) { $cfg[$k] = $Top[$k] } }
    [IO.File]::WriteAllText((Join-Path $data 'config.json'), (ConvertTo-Json $cfg -Depth 8))
    $calls = Join-Path $bin 'code-calls.txt'
    $code = Join-Path $bin 'code.cmd'
    [IO.File]::WriteAllText($code, "@echo off`r`necho %* >> `"$calls`"`r`nexit /b 0`r`n", [Text.Encoding]::ASCII)
    $env1 = [ordered]@{
        CHATQ_CLOAK = '1'; CHATQ_NOTRAY = '1'; CHATQ_NOFRONT = '1'; CHATQ_WATCHER = '1'; CHATQ_ALLPARTS = '1'
        CLAUDE_CONFIG_DIR = $sb.Claude; CODEX_HOME = (Join-Path $root 'codex'); GEMINI_CLI_HOME = (Join-Path $root 'gemini-cli'); CHAT_CODE_USER = (Join-Path $root 'code-user')
        USERPROFILE = $home1; HOME = $home1
        CHATQ_GH = (Join-Path $bin 'no-such-gh.exe'); CHATQ_CODE = $code
        CHATQ_CLAUDE = (Join-Path $script:HaRoot 'tests\fake-claude.cmd'); CHATQ_CODEX = (Join-Path $script:HaRoot 'tests\fake-claude.cmd')
        CHATQ_PANEL_DRIVE = (Join-Path $data 'drive')
    }
    if ($Env) { foreach ($k in $Env.Keys) { $env1[$k] = [string]$Env[$k] } }
    $rig = [pscustomobject]@{ Name = $Name; Sb = $sb; Root = $root; Tool = $tool; Data = $data; Bin = $bin; Work = $work; Claude = $sb.Claude
        Env = $env1; CodeCalls = $calls; Host = $null; Ov = $null; Procs = [System.Collections.ArrayList]::new(); Steps = (Start-HaStepWatch $data) }
    $null = $script:HaRigs.Add($rig)
    $rig
}

function Get-HaKids([int]$ParentId) {
    @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$ParentId" -ErrorAction SilentlyContinue)
}

# the host started, the panel it spawned drawn (-NoPanel: the host only, as a
# console-only run); the handle is the kit's for the host, PanelPid the panel's
function Start-HaHost {
    param($Rig, [hashtable]$State, [string[]]$HostArgs = @())
    $exe = Get-LiveOverlayExe -Exe $script:Exe
    $data = $Rig.Data
    foreach ($n in 'drive', 'drive.tmp', 'overlay-ui.json', 'overlay-cmd') {
        $p = Join-Path $data $n
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
    }
    if ($State) { [IO.File]::WriteAllText((Join-Path $data 'overlay-state.json'), (ConvertTo-Json $State -Compress)) }
    $psi = [Diagnostics.ProcessStartInfo]::new($exe, ((@('--host', ('"' + $data + '"')) + $HostArgs) -join ' '))
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    $psi.WorkingDirectory = $data
    foreach ($k in @($psi.Environment.Keys)) {
        if ($k -like 'FAKE_*' -or $k -in 'CHATQ_ENGINE', 'CHATQ_CHATQD', 'CHATQ_RUST_HOST', 'CHATQ_OVERLAY', 'CHATQ_ROLE', 'CHATQ_EDITOR', 'CHATQ_PANEL_SCENE', 'CHATQ_CONSOLE', 'CHATQ_CONSOLE_DRIVE') { $null = $psi.Environment.Remove($k) }
    }
    foreach ($k in $Rig.Env.Keys) { $psi.Environment[$k] = [string]$Rig.Env[$k] }
    $p = [Diagnostics.Process]::Start($psi)
    $ov = [pscustomobject]@{ Process = $p; Pid = $p.Id; Data = $data; Drive = (Join-Path $data 'drive'); Scene = $null; UiFile = (Join-Path $data 'overlay-ui.json')
        LogFile = (Join-Path $data 'logs\overlay-panel.log'); Sandbox = $Rig.Sb; Exe = $exe; Env = $null; PanelPid = 0 }
    $Rig.Host = $p
    $Rig.Ov = $ov
    $null = $Rig.Steps.Pids.Add([string]$p.Id)
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.ElapsedMilliseconds -lt 45000) {
        if ($p.HasExited) { throw "the host exited ($($p.ExitCode)) before the panel drew; $data\logs" }
        $kid = @(Get-HaKids $p.Id | Where-Object { $_.Name -like 'chatq-overlay*' }) | Select-Object -First 1
        if ($kid) { $ov.PanelPid = [int]$kid.ProcessId }
        $u = Get-LiveUi $ov
        if ($u -and $u.drawn -and $ov.PanelPid) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $ov.PanelPid) { throw "no panel child of the host in 45 s; $data\logs" }
    Start-Sleep -Milliseconds 1500
    $ov
}

function Add-HaHostCmd($Rig, [string]$Verb) {
    $stamp = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffffZ')
    [IO.File]::AppendAllText((Join-Path $Rig.Data 'overlay-cmd'), "$stamp $Verb`n")
}

function Stop-HaHost {
    param($Rig)
    $p = $Rig.Host
    if ($p -and -not $p.HasExited) {
        Add-HaHostCmd $Rig 'stop'
        if (-not $p.WaitForExit(10000)) { try { $p.Kill() } catch {} }
    }
    if ($p) { foreach ($k in @(Get-HaKids $p.Id)) { try { Stop-Process -Id $k.ProcessId -Force -ErrorAction Stop } catch {} } }
    if ($Rig.Ov -and $Rig.Ov.PanelPid) { try { Stop-Process -Id $Rig.Ov.PanelPid -Force -ErrorAction Stop } catch {} }
    # the watcher the host respawned: this rig's own, by the folder in its command line
    $wf = Join-Path $Rig.Data 'watcher.pid'
    if (Test-Path -LiteralPath $wf) {
        try {
            $wp = [int](Read-LiveFile $wf).Trim()
            $c = Get-CimInstance Win32_Process -Filter "ProcessId=$wp" -ErrorAction SilentlyContinue
            if ($c -and (Get-HaCmdText $c).Contains($Rig.Root)) { Stop-Process -Id $wp -Force -ErrorAction SilentlyContinue }
        } catch {}
    }
    $Rig.Host = $null
}

function Remove-HaRig {
    param($Rig)
    Stop-HaHost $Rig
    Stop-HaStepWatch $Rig.Steps
    foreach ($q in @($Rig.Procs)) { try { if (-not $q.HasExited) { $q.Kill() } } catch {} }
    $Rig.Procs.Clear()
    # what those started in turn (the ping copy under a cmd copy) and a host or console the rig's own
    # commands started (cyberdeck -Open console): this rig's, by the path of its exe or its data folder
    foreach ($w in @(Get-HaWatcherProcs $Rig)) { try { Stop-Process -Id $w.ProcessId -Force -ErrorAction Stop } catch {} }
    foreach ($o in @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object {
                ([string]$_.ExecutablePath).StartsWith($Rig.Bin, [StringComparison]::OrdinalIgnoreCase) -or
                ($_.Name -eq 'chatq-overlay.exe' -and ([string]$_.CommandLine).IndexOf($Rig.Data, [StringComparison]::OrdinalIgnoreCase) -ge 0)
            })) {
        try { Stop-Process -Id $o.ProcessId -Force -ErrorAction Stop } catch {}
    }
}

function Stop-HaAll {
    foreach ($r in @($script:HaRigs)) { try { Remove-HaRig $r } catch {} }
    $script:HaRigs.Clear()
    foreach ($n in @($script:HaNtfys)) { try { Stop-HaNtfy $n } catch {} }
    $script:HaNtfys.Clear()
}

# ---- a loopback ntfy ----------------------------------------------------------

# A server on 127.0.0.1 standing in for ntfy: every request recorded as
# @{ Line; Method; Path; Body } and answered 200 {} (as tests/live/real-kit.ps1
# Start-RealFakeNtfy does; copied, not dot-sourced: that file is another kit's).
function Start-HaNtfy {
    $l = New-Object System.Net.Sockets.TcpListener ([System.Net.IPAddress]::Loopback), 0
    $l.Start()
    $reqs = [System.Collections.ArrayList]::Synchronized((New-Object System.Collections.ArrayList))
    $rs = [powershell]::Create()
    $null = $rs.AddScript({
            param($L, $Reqs)
            $utf8 = New-Object System.Text.UTF8Encoding $false
            while ($true) {
                try { $c = $L.AcceptTcpClient() } catch { return }
                try {
                    $s = $c.GetStream()
                    $head = New-Object System.Text.StringBuilder
                    while (-not $head.ToString().EndsWith("`r`n`r`n")) { $x = $s.ReadByte(); if ($x -lt 0) { break }; $null = $head.Append([char]$x) }
                    $lines = $head.ToString() -split "`r`n"
                    $len = 0
                    foreach ($h in $lines) { if ($h -match '^(?i)content-length:\s*(\d+)') { $len = [int]$Matches[1] } }
                    $bytes = New-Object byte[] $len
                    $got = 0
                    while ($got -lt $len) { $n = $s.Read($bytes, $got, $len - $got); if ($n -le 0) { break }; $got += $n }
                    $parts = $lines[0] -split ' '
                    $null = $Reqs.Add([pscustomobject]@{ Line = $lines[0]; Method = $parts[0]; Path = $parts[1]; Body = $utf8.GetString($bytes, 0, $got) })
                    $b = $utf8.GetBytes('{}')
                    $h = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: application/json`r`nContent-Length: $($b.Length)`r`nConnection: close`r`n`r`n")
                    $s.Write($h, 0, $h.Length); $s.Write($b, 0, $b.Length); $s.Flush()
                }
                catch { }
                finally { $c.Close() }
            }
        }).AddArgument($l).AddArgument($reqs)
    $null = $rs.BeginInvoke()
    $port = ([System.Net.IPEndPoint]$l.LocalEndpoint).Port
    $n = [pscustomobject]@{ Base = "http://127.0.0.1:$port"; Port = $port; Requests = $reqs; Listener = $l; Rs = $rs }
    $null = $script:HaNtfys.Add($n)
    $n
}

function Stop-HaNtfy($N) {
    try { $N.Listener.Stop() } catch {}
    try { $N.Rs.Stop() } catch {}
    try { $N.Rs.Dispose() } catch {}
}

function Get-HaSnap($Rig) {
    $f = Join-Path $Rig.Data 'overlay.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

function Get-HaConfig($Rig) {
    $f = Join-Path $Rig.Data 'config.json'
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

# data\logs\overlay.log, the host's own, whole ('' while there is none)
function Get-HaLog($Rig) {
    $f = Join-Path $Rig.Data 'logs\overlay.log'
    if (-not (Test-Path -LiteralPath $f)) { return '' }
    try { Read-LiveFile $f } catch { '' }
}

# how many lines of the host's log match
function Get-HaLogCount($Rig, [string]$Regex) {
    @((Get-HaLog $Rig) -split "`r?`n" | Where-Object { $_ -match $Regex }).Count
}

# polls { } until true; $true or $false. The names are odd on purpose: the
# { } sees this function's variables first.
function Wait-HaFor {
    param([scriptblock]$Cond, [int]$Timeout = 8000)
    $haWatch = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $haGot = $false
        try { $haGot = [bool](& $Cond) } catch { $haGot = $false }
        if ($haGot) { return $true }
        if ($haWatch.ElapsedMilliseconds -ge $Timeout) { return $false }
        Start-Sleep -Milliseconds 150
    }
}

# Send-LiveDrive, but a read of the drive file the panel is just deleting is the panel taking it
function Send-HaDrive {
    param($Ov, $Line, [int]$SettleMs = 400)
    try { Send-LiveDrive $Ov $Line -SettleMs $SettleMs }
    catch { Start-Sleep -Milliseconds 400; -not (Test-Path -LiteralPath $Ov.Drive) }
}

# one JSON record as Claude Code writes it: Windows PowerShell 5.1 escapes the characters < > & and the
# apostrophe as backslash-u-00xx, which the transcript readers' text matches (the command-name of a
# /compact) do not see; the escapes are turned back to the characters
function ConvertTo-HaJson($Obj, [int]$Depth = 8) {
    $t = ConvertTo-Json $Obj -Compress -Depth $Depth
    [regex]::Replace($t, ('\' + '\' + 'u00(3c|3e|26|27)'), { param($m) [string][char][Convert]::ToInt32($m.Groups[1].Value, 16) }, 'IgnoreCase')
}

# one Claude transcript in the rig's home, as Claude Code writes it. -Extra:
# further records (hashtables) appended in order, each given a timestamp
# -MinutesAgo + its offset (seconds, default 10 after the reply).
function New-HaChat {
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
    [IO.File]::WriteAllText($path, ((@($u, $a, $ti) | ForEach-Object { ConvertTo-HaJson $_ 6 }) -join "`n") + "`n")
    $when = (Get-Date).AddMinutes(-$MinutesAgo)
    (Get-Item -LiteralPath $path).LastWriteTime = $when
    [pscustomobject]@{ Id = $id; Key = "s:$id"; Path = $path; Cwd = $cwd; Title = $Title; Dir = $pd }
}

# a line appended to a chat's transcript, a hashtable written as one JSON record
function Add-HaRecord {
    param($Chat, [System.Collections.IDictionary]$Record, [double]$SecondsAgo = 0)
    $r = [ordered]@{}
    foreach ($k in $Record.Keys) { $r[$k] = $Record[$k] }
    if (-not $r.Contains('timestamp')) { $r['timestamp'] = (Get-Date).ToUniversalTime().AddSeconds(-$SecondsAgo).ToString('o') }
    if (-not $r.Contains('sessionId')) { $r['sessionId'] = $Chat.Id }
    if (-not $r.Contains('cwd')) { $r['cwd'] = $Chat.Cwd }
    [IO.File]::AppendAllText($Chat.Path, ((ConvertTo-HaJson $r 8) + "`n"))
}

# the synthetic record Claude Code ends a cut-off turn with
function Add-HaLimit {
    param($Chat, [double]$MinutesAgo = 1, [double]$ResetInMin = 60)
    $r = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = [guid]::NewGuid().ToString()
        message = [ordered]@{ model = '<synthetic>'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = "You've hit your session limit" }) }
        quotaLimits = [ordered]@{ status = 'rejected'; resetsAt = [DateTimeOffset]::UtcNow.AddMinutes($ResetInMin).ToUnixTimeSeconds(); rateLimitType = 'five_hour' }
        error = 'rate_limit'; isApiErrorMessage = $true }
    Add-HaRecord $Chat $r -SecondsAgo ($MinutesAgo * 60)
    $r.uuid
}

# a ping.exe copy under a name, kept alive: the stand-in for a claude process
# or a VS Code window's host
function Start-HaFakeProc {
    param($Rig, [string]$Name)
    $exe = Join-Path $Rig.Bin "$Name.exe"
    if (-not (Test-Path -LiteralPath $exe)) { Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $exe }
    $p = Start-Process -FilePath $exe -ArgumentList @('-n', '900', '127.0.0.1') -WindowStyle Hidden -PassThru
    $null = $Rig.Procs.Add($p)
    Start-Sleep -Milliseconds 300
    $p.Refresh()
    $p
}

# sessions/<pid>.json as Claude Code writes it: the chat is a live process with a status
function Set-HaSession {
    param($Rig, $Chat, $Proc, [string]$Status, [string]$Entry = 'cli', [double]$SecondsAgo = 0)
    $began = [DateTimeOffset]::new($Proc.StartTime).ToUnixTimeMilliseconds()
    $at = [DateTimeOffset]::UtcNow.AddSeconds(-$SecondsAgo).ToUnixTimeMilliseconds()
    $o = [ordered]@{ pid = $Proc.Id; sessionId = $Chat.Id; cwd = $Chat.Cwd; status = $Status; kind = 'interactive'; entrypoint = $Entry
        startedAt = $began; procStart = [string]$Proc.StartTime.ToFileTimeUtc(); updatedAt = $at; statusUpdatedAt = $at; version = '2.1.0' }
    [IO.File]::WriteAllText((Join-Path (Join-Path $Rig.Claude 'sessions') "$($Proc.Id).json"), (ConvertTo-Json $o -Compress))
}

# data/open-tabs/<pid>.json as the extension writes it: { v, pid, started, window, folders, tabs }
function Write-HaTabs {
    param($Rig, $Proc, $Chats, [string[]]$Folders, [string]$Window = 'fake window')
    $dir = Join-Path $Rig.Data 'open-tabs'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $tabs = @($Chats | Where-Object { $_ } | ForEach-Object { [ordered]@{ sessionId = $_.Id; cwd = $_.Cwd; label = $_.Title } })
    $fold = if ($Folders) { @($Folders) } else { @($Chats | Where-Object { $_ } | ForEach-Object { $_.Cwd } | Select-Object -Unique) }
    $o = [ordered]@{ v = 1; pid = $Proc.Id; started = [DateTimeOffset]::new($Proc.StartTime).ToUnixTimeMilliseconds(); window = $Window; folders = @($fold); tabs = @($tabs) }
    $f = Join-Path $dir "$($Proc.Id).json"
    [IO.File]::WriteAllText("$f.tmp", (ConvertTo-Json $o -Depth 6))
    Move-Item -LiteralPath "$f.tmp" -Destination $f -Force
    $f
}

# a chat's row in the host's snapshot: @{ List; Row; Index }, or $null
function Get-HaRow {
    param($Rig, [string]$SessionId)
    $s = Get-HaSnap $Rig
    if (-not $s) { return $null }
    foreach ($l in 'rows', 'recent', 'recentMore') {
        $i = 0
        foreach ($r in @($s.$l)) { if ($r -and [string]$r.sessionId -eq $SessionId) { return [pscustomobject]@{ List = $l; Row = $r; Index = $i } }; $i++ }
    }
    $null
}

# the tool's PowerShell run on the rig (a child of this script, the rig's env), output returned
function Invoke-HaPs {
    param($Rig, [string]$Name, [string]$Command, [int]$TimeoutSec = 90)
    $exe = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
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

# polls until the chat's row in the host's snapshot satisfies { param($row) ... }; the row, or $null at -Timeout ms
function Wait-HaRow {
    param($Rig, [string]$Sid, [scriptblock]$Pred, [int]$Timeout = 20000)
    $haW = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $haR = Get-HaRow $Rig $Sid
        if ($haR) { $haOk = $false; try { $haOk = [bool](& $Pred $haR.Row) } catch {}; if ($haOk) { return $haR.Row } }
        if ($haW.ElapsedMilliseconds -ge $Timeout) { return $null }
        Start-Sleep -Milliseconds 200
    }
}

# every PowerShell process that is a descendant of the host (its steps), now
function Get-HaPwshKids($Rig) {
    $all = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
    $mine = [System.Collections.Generic.HashSet[int]]::new()
    $null = $mine.Add([int]$Rig.Host.Id)
    $grew = $true
    while ($grew) {
        $grew = $false
        foreach ($p in $all) { if ($mine.Contains([int]$p.ParentProcessId) -and $mine.Add([int]$p.ProcessId)) { $grew = $true } }
    }
    @($all | Where-Object { $mine.Contains([int]$_.ProcessId) -and $_.Name -match '^(powershell|pwsh)\.exe$' })
}

# The files of steps, watched from the rig's start: a step that works logs
# nothing and its data\native\ostep-<pid>-<n>.* files are gone when it ends, so
# a look at the folder afterwards sees none. The watch is tried on a file of its
# own first: one that misses it stops the rig, as it would pass every check.
function Start-HaStepWatch([string]$Data) {
    $d = Join-Path $Data 'native'
    New-Item -ItemType Directory -Force $d | Out-Null
    $id = 'ha-steps-' + [guid]::NewGuid().ToString('N')
    $w = [IO.FileSystemWatcher]::new($d, 'ostep-*')
    Register-ObjectEvent -InputObject $w -EventName Created -SourceIdentifier $id
    $w.EnableRaisingEvents = $true
    $probe = Join-Path $d 'ostep-probe'
    [IO.File]::WriteAllText($probe, '')
    Remove-Item -LiteralPath $probe -Force
    $t = [Diagnostics.Stopwatch]::StartNew()
    while (-not @(Get-Event -SourceIdentifier $id -ErrorAction SilentlyContinue).Count) {
        if ($t.ElapsedMilliseconds -gt 5000) { throw "the watch on $d saw no file made in it" }
        Start-Sleep -Milliseconds 50
    }
    [pscustomobject]@{ Id = $id; Watcher = $w; Pids = [System.Collections.ArrayList]::new() }
}

function Stop-HaStepWatch($Watch) {
    $Watch.Watcher.Dispose()
    Unregister-Event -SourceIdentifier $Watch.Id -ErrorAction SilentlyContinue
    Remove-Event -SourceIdentifier $Watch.Id -ErrorAction SilentlyContinue
}

# the steps the rig's hosts have run (a console's own steps are not theirs), each `ostep-<pid>-<n>` once
function Get-HaSteps($Rig) {
    @(Get-Event -SourceIdentifier $Rig.Steps.Id -ErrorAction SilentlyContinue |
            ForEach-Object { if ([string]$_.SourceEventArgs.Name -match '^ostep-(\d+)-\d+' -and $Rig.Steps.Pids -contains $Matches[1]) { $Matches[0] } } | Select-Object -Unique)
}

# ---- scenarios --------------------------------------------------------------

$sc = [ordered]@{}

# S33.9: cyberdeck -Width / -Rows
$sc['cli-config-setters.1'] = @{ What = 'S33.9: cyberdeck -Width 460 -Rows 12 on the running host saves and the panel follows; -Width 200 and -Rows 31 print their range and save nothing'; Run = {
        $id = 'cli-config-setters.1'
        $rig = New-HaRig 'cli' @{ recent = 3 }
        $ov = Start-HaHost $rig @{ disguise = $true }
        $r = Invoke-HaPs $rig 'cli-ok' 'cyberdeck -Width 460 -Rows 12'
        Check $id ($r.Exit -eq 0 -and $r.Out -match 'width: 460' -and $r.Out -match 'rows: 12 at most') "cyberdeck -Width 460 -Rows 12 said: $(($r.Out -replace '\s+', ' ').Trim())"
        $c = Get-HaConfig $rig
        Check $id ([int]$c.overlay.width -eq 460 -and [int]$c.overlay.maxRows -eq 12) "config.json overlay.width $($c.overlay.width), maxRows $($c.overlay.maxRows)"
        $ok = Wait-HaFor { [int](Get-HaSnap $rig).config.maxRows -eq 12 } 15000
        Check $id $ok "the running host follows: its snapshot's config.maxRows is $((Get-HaSnap $rig).config.maxRows)"
        $before = [IO.File]::ReadAllText((Join-Path $rig.Data 'config.json'))
        $r1 = Invoke-HaPs $rig 'cli-w' 'cyberdeck -Width 200'
        $r2 = Invoke-HaPs $rig 'cli-w2' 'cyberdeck -Width 801'
        $r3 = Invoke-HaPs $rig 'cli-r' 'cyberdeck -Rows 31'
        $r4 = Invoke-HaPs $rig 'cli-r2' 'cyberdeck -Rows 0'
        Check $id ($r1.Out -match '-Width takes 260 to 800' -and $r2.Out -match '-Width takes 260 to 800') "-Width 200 / 801 say: $(($r1.Out -replace '\s+', ' ').Trim()) | $(($r2.Out -replace '\s+', ' ').Trim())"
        Check $id ($r3.Out -match '-Rows takes 1 to 30' -and $r4.Out -match '-Rows takes 1 to 30') "-Rows 31 / 0 say: $(($r3.Out -replace '\s+', ' ').Trim()) | $(($r4.Out -replace '\s+', ' ').Trim())"
        $after = [IO.File]::ReadAllText((Join-Path $rig.Data 'config.json'))
        $c = Get-HaConfig $rig
        Check $id ($after -eq $before -and [int]$c.overlay.width -eq 460 -and [int]$c.overlay.maxRows -eq 12) "the four refused calls saved nothing: config.json byte for byte, width $($c.overlay.width), maxRows $($c.overlay.maxRows)"
        Remove-HaRig $rig } }

# ---- row states from the transcript ------------------------------------------

# S23.15: /compact
$sc['collect-row-states.1'] = @{ What = 'S23.15: a /compact running reads "command running" on the row and in cyberdeck -Print, and "/compact" once it ends'; Run = {
        $id = 'collect-row-states.1'
        $rig = New-HaRig 'compact' @{ recent = 3 }
        $c = New-HaChat $rig 'compact chat' 'cmpproj' 20
        $p = Start-HaFakeProc $rig 'claude'
        Set-HaSession $rig $c $p 'busy' 'cli'
        # what Claude Code writes as /compact starts: the queue's dequeue is the newest record, and nothing is said after it
        Add-HaRecord $c ([ordered]@{ type = 'queue-operation'; operation = 'dequeue' }) -SecondsAgo 10
        $ov = Start-HaHost $rig @{ disguise = $true }
        $row = Wait-HaRow $rig $c.Id { param($r) [string]$r.prompt -eq 'command running' } 25000
        Check $id ([bool]$row -and [string]$row.status -eq 'busy') "the host's row: status '$($row.status)', prompt '$($row.prompt)', promptKind '$($row.promptKind)'"
        $r = Invoke-HaPs $rig 'print-running' 'cyberdeck -Print'
        Check $id ($r.Exit -eq 0 -and $r.Out -match 'compact chat' -and $r.Out -match 'command running') "cyberdeck -Print while it runs shows 'command running' under the row: $((($r.Out -split "`r?`n" | Where-Object { $_ -match 'compact chat|command running' }) -join ' / ') -replace '\s+', ' ')"
        # it ends: the chat idles, the command's own records and the reply follow the dequeue
        Add-HaRecord $c ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = '<command-name>/compact</command-name>' + "`n" + '<command-message>compact</command-message>' }; uuid = [guid]::NewGuid().ToString() }) -SecondsAgo 6
        Add-HaRecord $c ([ordered]@{ type = 'assistant'; message = [ordered]@{ model = 'claude-opus-5'; id = 'm2'; type = 'message'; role = 'assistant'; content = @(@{ type = 'text'; text = 'Compacted.' }); stop_reason = 'end_turn' }; uuid = [guid]::NewGuid().ToString() }) -SecondsAgo 5
        Set-HaSession $rig $c $p 'idle' 'cli'
        $row = Wait-HaRow $rig $c.Id { param($r) [string]$r.prompt -eq '/compact' } 25000
        Check $id ([bool]$row) "once it ends the row's prompt is '$($row.prompt)' (promptKind '$($row.promptKind)'), status '$($row.status)'"
        $r = Invoke-HaPs $rig 'print-ended' 'cyberdeck -Print'
        Check $id ($r.Exit -eq 0 -and $r.Out -match '/compact' -and $r.Out -notmatch 'command running') "cyberdeck -Print after: shows '/compact' and no 'command running': $((($r.Out -split "`r?`n" | Where-Object { $_ -match 'compact' }) -join ' / ') -replace '\s+', ' ')"
        Hand $id 'S23.15 by hand: the panel row showing no prompt either way - the native panel row is its tile alone (Add-ChatOverlayTileRow), drawn pixels with no prompt field to read; a real /compact in a real Claude Code'
        Remove-HaRig $rig } }

# S23.17: background work
$sc['collect-row-states.2'] = @{ What = 'S23.17: an idle chat with a workflow, an agent or a shell out reads busy and "workflow" / "agent" / "shell", its clock from the launch, and idles once the report lands or the shell ends'; Run = {
        $id = 'collect-row-states.2'
        $rig = New-HaRig 'background' @{ recent = 5 }
        $cw = New-HaChat $rig 'workflow chat' 'bgwf' 20
        $ca = New-HaChat $rig 'agent chat' 'bgag' 20
        $cs = New-HaChat $rig 'shell chat' 'bgsh' 20
        $pw = Start-HaFakeProc $rig 'claudew'; Set-HaSession $rig $cw $pw 'idle' 'cli'
        $pa = Start-HaFakeProc $rig 'claudea'; Set-HaSession $rig $ca $pa 'idle' 'cli'
        # the shell leg needs a real shell child under the claude process: a cmd.exe copy named claude, running a ping copy named bash
        $bash = Join-Path $rig.Bin 'bash.exe'
        Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\PING.EXE') -Destination $bash -Force
        $cl = Join-Path $rig.Bin 'claudes.exe'
        Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\cmd.exe') -Destination $cl -Force
        $ps = Start-Process -FilePath $cl -ArgumentList @('/c', ('"' + $bash + '" -n 900 127.0.0.1')) -WindowStyle Hidden -PassThru
        $null = $rig.Procs.Add($ps)
        Start-Sleep -Milliseconds 800
        $ps.Refresh()
        Set-HaSession $rig $cs $ps 'idle' 'cli'
        # the launches come after the processes started (work out from before a process began is none of its)
        Start-Sleep -Seconds 4
        $launch = (Get-Date).ToUniversalTime().AddSeconds(-2)
        $launches = @(
            @($cw, ([ordered]@{ status = 'async_launched'; taskId = 'wf-1'; taskType = 'local_workflow'; workflowName = 'build all'; runId = 'run-1' })),
            @($ca, ([ordered]@{ status = 'async_launched'; agentId = 'ag-1'; description = 'look it up' })),
            @($cs, ([ordered]@{ backgroundTaskId = 'sh-1'; command = 'npm run watch' })))
        foreach ($l in $launches) {
            Add-HaRecord $l[0] ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = @(@{ type = 'tool_result'; tool_use_id = 'tu1'; content = 'started' }) }; toolUseResult = $l[1]; uuid = [guid]::NewGuid().ToString(); timestamp = $launch.ToString('o') })
        }
        $ov = Start-HaHost $rig @{ disguise = $true }
        $row = Wait-HaRow $rig $cw.Id { param($r) [string]$r.detail -eq 'workflow' } 60000
        Check $id ([bool]$row -and [string]$row.status -eq 'busy') "workflow: the idle chat's row is status '$($row.status)', detail '$($row.detail)', background $(($row.background | ConvertTo-Json -Compress))"
        $off = if ($row) { [Math]::Abs([int64]$row.since - [DateTimeOffset]::new($launch).ToUnixTimeMilliseconds()) } else { -1 }
        Check $id ($row -and $off -lt 3000) "its tile clock runs from the launch: since is $off ms from the launch record's time"
        $row = Wait-HaRow $rig $ca.Id { param($r) [string]$r.detail -eq 'agent' } 40000
        Check $id ([bool]$row -and [string]$row.status -eq 'busy') "agent: status '$($row.status)', detail '$($row.detail)'"
        $row = Wait-HaRow $rig $cs.Id { param($r) [string]$r.detail -eq 'shell' } 40000
        Check $id ([bool]$row -and [string]$row.status -eq 'busy') "shell: a background command with its shell child alive: status '$($row.status)', detail '$($row.detail)'"
        # the report lands: the workflow's notification names its task
        Add-HaRecord $cw ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = '<task-notification><task-id>wf-1</task-id><status>completed</status></task-notification>' }; uuid = [guid]::NewGuid().ToString() })
        $t0 = [Diagnostics.Stopwatch]::StartNew()
        $row = Wait-HaRow $rig $cw.Id { param($r) [string]$r.status -eq 'idle' } 15000
        Check $id ([bool]$row -and $t0.ElapsedMilliseconds -lt 8000) "the report: the workflow chat is '$($row.status)' again $($t0.ElapsedMilliseconds) ms after it landed"
        # the shell ends: its child stopped, the row idles
        $kids = @(Get-HaKids $ps.Id | Where-Object { $_.Name -eq 'bash.exe' })
        foreach ($k in $kids) { Stop-Process -Id $k.ProcessId -Force -ErrorAction SilentlyContinue }
        $t0.Restart()
        $row = Wait-HaRow $rig $cs.Id { param($r) [string]$r.status -eq 'idle' } 15000
        Check $id ($kids.Count -ge 1 -and [bool]$row) "stopping the background command ($($kids.Count) shell child): the shell chat is '$($row.status)' $($t0.ElapsedMilliseconds) ms later (the row idles within the 5 s of the shell list's cache and a pass)"
        Hand $id 'S23.17 by hand: what real Claude Code 2.1.291 and 2.1.283 write when a workflow is interrupted with Esc or reject, and a real workflow run; the transcript records here are the shapes background.rs step_line reads (async_launched, backgroundTaskId, the <task-id> notice)'
        Remove-HaRig $rig } }

# ---- the host's own code: no PowerShell step ---------------------------------

# the PowerShell processes under the host seen over -Ms (sampled every ~300 ms): the pids
function Watch-HaPwsh {
    param($Rig, [int]$Ms, [hashtable]$Events)
    $seen = @{}
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.ElapsedMilliseconds -lt $Ms) {
        foreach ($p in @(Get-HaPwshKids $Rig)) { if (-not $seen.ContainsKey([int]$p.ProcessId)) { $seen[[int]$p.ProcessId] = $p } }
        if ($Events) { Add-HaEvents $Rig $Events }
        Start-Sleep -Milliseconds 150
    }
    @($seen.Values)
}

# the host's balloons as the panel is handed them: id -> text, over every call (the snapshot keeps one a few seconds)
function Add-HaEvents {
    param($Rig, [hashtable]$Acc)
    $s = Get-HaSnap $Rig
    if (-not $s) { return }
    foreach ($e in @($s.events)) { if ($e -and $e.id -and -not $Acc.ContainsKey([string]$e.id)) { $Acc[[string]$e.id] = [string]$e.text } }
}

# the PowerShell processes seen under the host that are not the watcher it respawned (a step, or a check, is one of these)
function Get-HaStrayPwsh {
    param($Rig, $Seen)
    @($Seen | Where-Object { $_ -and (Get-HaCmdText $_) -notmatch 'Invoke-ChatqWatchLoop|fake-agent\.ps1' })
}

# a process's command line, with a -EncodedCommand body decoded (the host starts the watcher that way)
function Get-HaCmdText($Proc) {
    $c = [string]$Proc.CommandLine
    if ($c -match '-EncodedCommand\s+([A-Za-z0-9+/=]+)') {
        try { $c += ' :: ' + [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($Matches[1])) } catch {}
    }
    $c
}

function Format-HaProcs($Procs) {
    (@($Procs) | ForEach-Object { $t = ((Get-HaCmdText $_) -replace '\s+', ' '); if ($t.Length -gt 140) { $t = $t.Substring(0, 140) }; "$($_.ProcessId): $t" }) -join ' | '
}

# the steps the host has run, and the `helper step` log lines of failed ones
function Get-HaStepTrace($Rig) {
    $s = @(Get-HaSteps $Rig)
    $l = Get-HaLogCount $Rig 'ostep|helper step'
    "$($s.Count) step(s) $($s -join ', '), $l log lines"
}

# the look, the ask, the look queue
$sc['host-native-paths.2'] = @{ What = 'The look in the host: a limit-cut chat gives one ask line, one balloon and a .shown mark; with autoContinue on a fresh cut-off is queued once and an old one is "not queued" once; no ostep and no pwsh under the host'; Run = {
        $id = 'host-native-paths.2'
        $rig = New-HaRig 'look' @{ recent = 3 } @{ autoContinue = 'ask' }
        $c1 = New-HaChat $rig 'old cut-off chat' 'lookproj1' 90
        $null = Add-HaLimit $c1 -MinutesAgo 70 -ResetInMin -60
        (Get-Item -LiteralPath $c1.Path).LastWriteTime = (Get-Date).AddMinutes(-69)
        $ov = Start-HaHost $rig @{ disguise = $true }
        $sid8 = $c1.Id.Substring(0, 8)
        $ok = Wait-HaFor { (Get-HaLogCount $rig 'ask: 1 cut-off chat can continue after') -ge 1 } 40000
        Check $id $ok "the limit-cut chat is announced: $(@((Get-HaLog $rig) -split "`r?`n" | Where-Object { $_ -match 'ask: ' }) -join ' | ')"
        $seen = Watch-HaPwsh $rig 9000
        Check $id ((Get-HaLogCount $rig 'ask: 1 cut-off chat can continue after') -eq 1) "after more passes there is still one 'ask:' line, naming $sid8"
        $shown = @(Get-ChildItem -LiteralPath (Join-Path $rig.Data 'auto') -Filter "$($c1.Id)_*.shown" -ErrorAction SilentlyContinue)
        Check $id ($shown.Count -eq 1) "a .shown mark in data/auto: $(($shown | ForEach-Object Name) -join ', ')"
        $evf = Join-Path $rig.Data 'overlay-events.json'
        $ev = if (Test-Path -LiteralPath $evf) { Read-LiveFile $evf } else { '' }
        $nb = ([regex]::Matches($ev, 'can continue: ')).Count
        Check $id ($nb -eq 1) "one balloon for it in overlay-events.json ($nb): $(if ($ev.Length -gt 220) { $ev.Substring(0, 220) } else { $ev })"
        $stray = @(Get-HaStrayPwsh $rig $seen)
        Check $id ($stray.Count -eq 0) "no PowerShell process under the host in the 9 s of passes after the ask ($($stray.Count) seen $(Format-HaProcs $stray))"
        Check $id ((Get-HaSteps $rig).Count -eq 0 -and (Get-HaLogCount $rig 'ostep') -eq 0) "no ostep: $(Get-HaStepTrace $rig)"
        Hand $id 'The look in the host by hand: the balloon on the real desktop, and Task Manager over a real minute (here the host''s children are sampled every 250 ms over 9 s windows)'
        Remove-HaRig $rig } }

# the queue half, and S42.1 / S42.6: the switch turned on with an old cut-off about
$sc['host-native-paths.3'] = @{ What = 'The look queue in the host: auto-continue turned on with an old cut-off about says "not queued" once and a balloon once; a cut-off after it is queued once with its VS Code hold (reset + 5 min) and its row reads "#n auto HH:mm"; no ostep, no pwsh'; Run = {
        $id = 'host-native-paths.3'
        $rig = New-HaRig 'queue' @{ recent = 3 } @{ autoContinue = 'ask' }
        $ov = Start-HaHost $rig @{ disguise = $true }
        $null = Wait-HaFor { [string](Get-LiveUi $ov).drawn.auto -eq 'ask' } 10000
        $evs = @{}
        $null = Send-HaDrive $ov 'menu cut:continue' -SettleMs 100
        $ok = Wait-HaFor { Add-HaEvents $rig $evs; [string](Get-HaConfig $rig).autoContinue -eq 'on' -and (Get-HaLogCount $rig 'auto-continue on from overlay-cmd') -ge 1 } 10000
        Check $id $ok "menu cut:continue: config.json autoContinue '$((Get-HaConfig $rig).autoContinue)', log 'auto-continue on from overlay-cmd' x$(Get-HaLogCount $rig 'auto-continue on from overlay-cmd')"
        $ok = Wait-HaFor { Add-HaEvents $rig $evs; [bool](Get-HaAutoSince $rig) } 5000
        Check $id $ok "turning it on set 'since' in auto-continue.json: $(Get-HaAutoSince $rig)"
        # one chat cut off before it was on, one after it, left open in VS Code (a live claude-vscode entry)
        Start-Sleep -Milliseconds 1500
        $c1 = New-HaChat $rig 'old cut-off chat' 'queueproj1' 90
        $null = Add-HaLimit $c1 -MinutesAgo 70 -ResetInMin -60
        (Get-Item -LiteralPath $c1.Path).LastWriteTime = (Get-Date).AddMinutes(-69)
        $c2 = New-HaChat $rig 'fresh cut-off chat' 'queueproj2' 5
        $null = Add-HaLimit $c2 -MinutesAgo 0 -ResetInMin 60
        $reset = [DateTimeOffset]::UtcNow.AddMinutes(60)
        $px = Start-HaFakeProc $rig 'claude'
        Set-HaSession $rig $c2 $px 'idle' 'claude-vscode'
        $sid8 = $c1.Id.Substring(0, 8)
        $q = Join-Path $rig.Data 'queue'
        $ok = Wait-HaFor { Add-HaEvents $rig $evs; @(Get-ChildItem -LiteralPath $q -Filter '*.json' -ErrorAction SilentlyContinue).Count -ge 1 } 45000
        $jobs = @(Get-ChildItem -LiteralPath $q -Filter '*.json' -ErrorAction SilentlyContinue)
        Check $id ($ok -and $jobs.Count -eq 1) "the cut-off after the switch is queued: $($jobs.Count) job file(s) in data/queue"
        $seen = Watch-HaPwsh $rig 9000 $evs
        $jobs = @(Get-ChildItem -LiteralPath $q -Filter '*.json' -ErrorAction SilentlyContinue)
        $job = if ($jobs.Count) { (Read-LiveFile $jobs[0].FullName) | ConvertFrom-Json } else { $null }
        Check $id ($jobs.Count -eq 1 -and $job -and [string]$job.sessionId -eq $c2.Id -and (Get-HaLogCount $rig 'auto-continue: queued #') -eq 1) "queued once for the fresh chat and not again over more passes: $($jobs.Count) job(s), $(Get-HaLogCount $rig 'auto-continue: queued #') 'queued #' line(s)"
        Check $id ((Get-HaLogCount $rig "auto-continue: $sid8 not queued") -eq 1) "the old cut-off: 'auto-continue: $sid8 not queued' x$(Get-HaLogCount $rig "auto-continue: $sid8 not queued"): $(@((Get-HaLog $rig) -split "`r?`n" | Where-Object { $_ -match 'not queued' }) -join ' | ')"
        $stray = @(Get-HaStrayPwsh $rig $seen)
        Check $id ($stray.Count -eq 0 -and (Get-HaSteps $rig).Count -eq 0 -and (Get-HaLogCount $rig 'ostep') -eq 0) "no ostep for look-queue, no pwsh under the host besides the watcher it respawned: $(Get-HaStepTrace $rig), $($stray.Count) other pwsh $(Format-HaProcs $stray) (of $(@($seen).Count): $(Format-HaProcs $seen))"
        # S42.1: held for the VS Code panel until reset + 5 min, and the row says when
        # from the file's own text: pwsh 7's ConvertFrom-Json turns the stamp into a local DateTime, its zone gone
        $jobText = if ($jobs.Count) { Read-LiveFile $jobs[0].FullName } else { '' }
        $dm = [regex]::Match($jobText, '"deferUntil"\s*:\s*"([^"]+)"')
        $hold = if ($dm.Success) { [DateTimeOffset]::Parse($dm.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AssumeUniversal) } else { $null }
        $gap = if ($hold) { [Math]::Abs(($hold - $reset.AddMinutes(5)).TotalSeconds) } else { -1 }
        Check $id ($hold -and $gap -lt 90 -and [string]$job.deferWhy -eq 'vscode') "the job waits for the open VS Code chat until reset + 5 min: deferUntil $($dm.Groups[1].Value) (off by $([int]$gap) s from reset+5), deferWhy $($job.deferWhy)"
        $ok = Wait-HaFor { Add-HaEvents $rig $evs; $r = Get-HaRow $rig $c2.Id; $r -and [string]$r.Row.stateText -match '^#\d+ auto (\w{3} )?\d\d:\d\d' } 20000
        $row = Get-HaRow $rig $c2.Id
        Check $id $ok "the chat's row reads '#n auto HH:mm': stateText '$($row.Row.stateText)', auto.state '$($row.Row.auto.state)', job eta '$($row.Row.job.eta)'"
        $old = Get-HaRow $rig $c1.Id
        Check $id ($old -and [string]$old.Row.auto.state -eq 'far') "the old cut-off's row is by hand: stateText '$(([string]$old.Row.stateText) -replace '[^\x20-\x7e]', '.')', auto.state '$($old.Row.auto.state)'"
        # the one-time notice for turning it on, once
        $notice = @($evs.Values | Where-Object { $_ -match 'now continues chats the usage limit cuts off' })
        Check $id ($notice.Count -eq 1) "one balloon for turning it on ($($notice.Count) of $($evs.Count) event(s) seen): $(($evs.Values | ForEach-Object { if ($_.Length -gt 60) { $_.Substring(0, 60) } else { $_ } }) -join ' | ')"
        Hand $id 'S42.1 by hand: a real limit reached, the phone getting a limited alert with Don''t continue, and the watcher.log line "held: auto-continue waits until" (that line is the watcher''s, native/crates/chatq-core/src/runpre.rs, not run here; tests/sections/auto-continue.ps1 stands in with moved clocks)'
        Hand $id 'S42.6 by hand: the one-time balloon on the real desktop (the host''s event is read here)'
        Remove-HaRig $rig } }

# the `since` auto-continue.json holds (when it was last turned on), or $null
function Get-HaAutoSince($Rig) {
    $f = Join-Path $Rig.Data 'auto-continue.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { $j = (Read-LiveFile $f) | ConvertFrom-Json; if ($j.since) { [string]$j.since } else { $null } } catch { $null }
}

# ---- auto-continue switch ----------------------------------------------------

# S41.8, S42.6: the cut-off switch from the panel's menu and from chatq, each seen by the other
$sc['auto-continue-switch.1'] = @{ What = 'S41.8/S42.6: the panel''s cut-off pick and chatq -AutoContinue on|ask|off each set config.json and show in the others at once'; Run = {
        $id = 'auto-continue-switch.1'
        $rig = New-HaRig 'switch' @{ recent = 3 } @{ autoContinue = 'ask' }
        $ov = Start-HaHost $rig @{ disguise = $true }
        $null = Wait-HaFor { [string](Get-LiveUi $ov).drawn.auto -ne '' } 10000
        Check $id ([string](Get-LiveUi $ov).drawn.auto -eq 'ask') "start: config.json autoContinue ask, the panel's choice is $((Get-LiveUi $ov).drawn.auto)"
        foreach ($pick in 'continue:on', 'leave:off', 'ask:ask') {
            $word, $val = $pick -split ':'
            $null = Send-HaDrive $ov "menu cut:$word" -SettleMs 300
            $ok = Wait-HaFor { [string](Get-HaConfig $rig).autoContinue -eq $val } 10000
            Check $id $ok "menu cut:$word -> config.json autoContinue is '$((Get-HaConfig $rig).autoContinue)' (wanted $val)"
            $ok = Wait-HaFor { [string](Get-HaSnap $rig).config.autoContinue -eq $val } 15000
            Check $id $ok "and the host's snapshot follows: config.autoContinue '$((Get-HaSnap $rig).config.autoContinue)'"
            $ok = Wait-HaFor { [string](Get-LiveUi $ov).drawn.auto -eq $val } 8000
            Check $id $ok "and the panel draws it: drawn.auto '$((Get-LiveUi $ov).drawn.auto)'"
            Check $id ((Get-HaLogCount $rig "auto-continue $val from overlay-cmd") -ge 1) "overlay.log has 'auto-continue $val from overlay-cmd'"
        }
        # chatq, as a shell
        foreach ($val in 'on', 'off', 'ask') {
            $r = Invoke-HaPs $rig "chatq-$val" "chatq -AutoContinue $val"
            Check $id ($r.Exit -eq 0 -and $r.Out -match "auto-continue: $val") "chatq -AutoContinue $val said: $(($r.Out -replace '\s+', ' ').Trim())"
            Check $id ([string](Get-HaConfig $rig).autoContinue -eq $val) "config.json autoContinue is '$((Get-HaConfig $rig).autoContinue)'"
            $ok = Wait-HaFor { [string](Get-LiveUi $ov).drawn.auto -eq $val } 20000
            Check $id $ok "the running panel follows chatq: drawn.auto '$((Get-LiveUi $ov).drawn.auto)' (wanted $val)"
        }
        Hand $id 'S41.8 by hand: the Cut-off chats radios of the Settings window as a real click; the drive line "menu cut:<word>" is the panel''s own App::choice, not that window'
        Remove-HaRig $rig } }

# S42.6: the palette command
$sc['auto-continue-switch.2'] = @{ What = 'S42.6: the Auto-continue palette command (chatManager.autoContinue) runs chatq-cli auto-continue on|ask|off as extension-check.js stands it in, and is in the palette'; Run = {
        $id = 'auto-continue-switch.2'
        $node = Get-Command node -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $node) { Hand $id 'S42.6: node is not on PATH, so the palette command check (tests/extension-check.js) did not run'; return }
        $sb = New-LiveSandbox 'palette'
        $outf = Join-Path $sb.Root 'extension-check.txt'
        $psi = [Diagnostics.ProcessStartInfo]::new($node.Source, ('"' + (Join-Path $script:HaRoot 'tests\extension-check.js') + '"'))
        $psi.UseShellExecute = $false; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.CreateNoWindow = $true
        $psi.WorkingDirectory = $script:HaRoot
        $p = [Diagnostics.Process]::Start($psi)
        $so = $p.StandardOutput.ReadToEndAsync(); $se = $p.StandardError.ReadToEndAsync()
        $done = $p.WaitForExit(240000)
        if (-not $done) { try { $p.Kill() } catch {} }
        $p.WaitForExit()
        $text = $so.Result + $se.Result
        [IO.File]::WriteAllText($outf, $text)
        $lines = @($text -split "`r?`n")
        $run = @($lines | Where-Object { $_ -match '^\s+ok\s+auto-continue: Continue, Ask and Leave run chatq-cli auto-continue on\|ask\|off' })
        $fail = @($lines | Where-Object { $_ -match '^\s+(FAIL|fail|not ok)\b' -and $_ -match 'auto-continue' })
        $pal = @($lines | Where-Object { $_ -match '^\s+ok\s+auto-continue: in the palette as Chat Manager' })
        $reg = @($lines | Where-Object { $_ -match '^\s+ok\s+and auto-continue' })
        $sum = @($lines | Where-Object { $_ -match '^\s*\d+ passed, \d+ failed' }) | Select-Object -Last 1
        Check $id ($done -and $run.Count -eq 1 -and $pal.Count -eq 1 -and $reg.Count -eq 1 -and $fail.Count -eq 0) "extension-check.js: palette run ok $($run.Count), in palette ok $($pal.Count), registered ok $($reg.Count), failing auto-continue lines $($fail.Count); $sum; full output $outf"
        Check $id ($sum -match ' 0 failed') "extension-check.js says: $sum"
        Hand $id 'S42.6 by hand: the command run from the real palette in a real VS Code window (the extension-check stands PowerShell in; the chatq run it makes is the one auto-continue-switch.1 runs)' } }

# ---- a live alert from the real host -----------------------------------------

# phone: the host's live-alert step sends a chat's done to a loopback ntfy
$sc['live-alert-real-overlay.1'] = @{ What = 'phone: the real host, with a chat run by hand going busy then idle, sends one "done" live alert (the host''s live-alert step, the outbox, the sender) to a loopback ntfy; nothing before the turn ends, nothing twice'; Run = {
        $id = 'live-alert-real-overlay.1'
        $ntfy = Start-HaNtfy
        $top = @{ ntfy = @{ topic = @{ value = 'ha-live-topic'; protected = $false }; server = $ntfy.Base }; phoneWhilePresent = $true; liveAlerts = $true; toast = $false }
        $rig = New-HaRig 'livealert' @{ recent = 3 } $top
        # the tool loaded once in the sandbox's fresh home first: a cold first
        # load there takes ~27 s on a loaded PC, and the host kills its step at
        # 30 s and tries again only after this test's wait is over
        $null = Invoke-HaPs $rig 'warm' '$null'
        $c = New-HaChat $rig 'live alert chat' 'livealertproj' 20
        $p = Start-HaFakeProc $rig 'claude'
        Set-HaSession $rig $c $p 'busy' 'cli'
        $ov = Start-HaHost $rig @{ disguise = $true }
        $row = Wait-HaRow $rig $c.Id { param($r) [string]$r.status -eq 'busy' } 25000
        Check $id ([bool]$row) "the chat is a busy row of the host's snapshot: status '$($row.status)'"
        # the first pass only notes what every chat is doing; a busy chat sends nothing
        Start-Sleep -Seconds 6
        Check $id ($ntfy.Requests.Count -eq 0) "nothing goes while the chat works: $($ntfy.Requests.Count) request(s) at the ntfy"
        # the turn ends: the registry says idle, and 5 s later the alert is due
        Set-HaSession $rig $c $p 'idle' 'cli'
        # the sender is a hidden PowerShell start: seconds on a quiet PC, a minute or more on a busy one
        $ok = Wait-HaFor { $ntfy.Requests.Count -ge 1 } 180000
        $req = if ($ntfy.Requests.Count) { $ntfy.Requests[0] } else { $null }
        $m = $null
        if ($req) { try { $m = $req.Body | ConvertFrom-Json } catch {} }
        Check $id ($ok -and $req.Method -eq 'POST' -and $m -and [string]$m.topic -eq 'ha-live-topic') "the loopback ntfy got a POST for the topic: $(if ($req) { "$($req.Line) topic '$($m.topic)'" } else { 'no request' })"
        Check $id ($m -and ("$($m.title) $($m.message)" -match 'live alert chat') -and ("$($m.title) $($m.message)" -match 'done')) "its words name the chat and the event: title '$(([string]$m.title) -replace '[^\x20-\x7e]', '.')', message '$(([string]$m.message) -replace '[^\x20-\x7e]', '.')'"
        Check $id ($m -and [int]$m.priority -eq 4) "done is priority 1 for chatq, ntfy's high (4): $($m.priority)"
        $ok = Wait-HaFor { (Get-HaLogCount $rig "phone: done alert for $($c.Id) \(live alert chat\) handed to the outbox") -ge 1 } 5000
        Check $id $ok "overlay.log says it: $(@((Get-HaLog $rig) -split "`r?`n" | Where-Object { $_ -match 'phone: ' }) -join ' | ')"
        $left = @(Get-ChildItem -LiteralPath (Join-Path $rig.Data 'outbox') -Filter '*.json' -ErrorAction SilentlyContinue)
        $ok = Wait-HaFor { @(Get-ChildItem -LiteralPath (Join-Path $rig.Data 'outbox') -Filter '*.json' -ErrorAction SilentlyContinue).Count -eq 0 } 20000
        Check $id $ok "the sender emptied data/outbox ($($left.Count) file(s) when the ntfy had it)"
        # once per chat and event, and not again over more passes
        Start-Sleep -Seconds 12
        Check $id ($ntfy.Requests.Count -eq 1 -and (Get-HaLogCount $rig 'phone: done alert for') -eq 1) "one alert, not repeated over 12 s of passes: $($ntfy.Requests.Count) request(s), $(Get-HaLogCount $rig 'phone: done alert for') log line(s)"
        Hand $id 'phone, by hand: a PC that really sleeps and resumes with an alert or a wait pending (a scheduled wake could stand in for it, a real sleep cycle is physical), and a chat the person runs themselves in a real terminal or VS Code; here the registry entry is a file the test writes and the ntfy is a loopback'
        Remove-HaRig $rig } }

# ---- the console's doors -------------------------------------------------------

# the Slint consoles this rig's host has started: chatq-overlay.exe --console <its data>
function Get-HaConsoles($Rig) {
    @(Get-CimInstance Win32_Process -Filter "Name='chatq-overlay.exe'" -ErrorAction SilentlyContinue | Where-Object {
            $c = [string]$_.CommandLine
            $c.Contains('--console') -and $c.IndexOf($Rig.Data, [StringComparison]::OrdinalIgnoreCase) -ge 0
        })
}

function Get-HaConsoleUi($Rig) { $s = Get-HaSnap $Rig; if ($s -and $s.ui) { [bool]$s.ui.console } else { $false } }
# the panel's side of the column: where it says the column goes (null when not up), and whether it is kept open
function Get-HaQueueAt($Rig) { try { (Read-LiveFile (Join-Path $Rig.Data 'overlay-ui.json') | ConvertFrom-Json).queueAt } catch { $null } }
function Get-HaQueueOpen($Rig) { try { [bool](Read-LiveFile (Join-Path $Rig.Data 'overlay-state.json') | ConvertFrom-Json).queue } catch { $false } }

# the doors to the queue column, its close, the hotkey, phone setup, the log lines
$sc['console-front.1'] = @{ What = 'H3e: the panel''s queue button, the tray''s Open queue item and chatconsole each open (or bring forward) the one console beside the panel, which stays; the console''s close (console-back) closes the column, and the panel hidden by the hotkey takes it along and brings it back; Phone setup starts the Settings window; overlay.log has "console: started", nothing "not taken" or "did not start"'; Run = {
        $id = 'console-front.1'
        # CHATQ_SETTINGS_NO_WINDOW: with no foreground asked for (CHATQ_NOFRONT, set here) the Settings window's exe makes no window and ends with 69
        $rig = New-HaRig 'console' @{ recent = 3 } $null @{ CHATQ_CONSOLE = 'native'; CHATQ_SETTINGS_NO_WINDOW = '1' }
        $c = New-HaChat $rig 'console chat' 'consoleproj' 20
        $ov = Start-HaHost $rig @{ disguise = $true }
        Check $id (-not (Get-HaConsoleUi $rig) -and @(Get-HaConsoles $rig).Count -eq 0) "start: no console yet, ui.console $(Get-HaConsoleUi $rig)"
        # 1: the panel's queue button
        $null = Send-HaDrive $ov 'click max' -SettleMs 300
        $ok = Wait-HaFor { @(Get-HaConsoles $rig).Count -eq 1 -and (Get-HaLogCount $rig 'console: started \d+ \(show\)') -ge 1 } 30000
        $k1 = @(Get-HaConsoles $rig)
        Check $id $ok "the queue button: one console process ($($k1.Count): $(($k1 | ForEach-Object { $_.ProcessId }) -join ',')), overlay.log 'console: started <pid> (show)' x$(Get-HaLogCount $rig 'console: started \d+ \(show\)')"
        $ok = Wait-HaFor { Get-HaConsoleUi $rig } 15000
        Check $id $ok "the host's snapshot says the console shows: ui.console $(Get-HaConsoleUi $rig)"
        $ok = Wait-HaFor { [bool](Get-LiveUi $ov).drawn.shown -and $null -ne (Get-HaQueueAt $rig) } 15000
        Check $id ($ok -and (Get-HaQueueOpen $rig)) "and the panel stays beside it: drawn.shown $((Get-LiveUi $ov).drawn.shown), queueAt $((@(Get-HaQueueAt $rig)) -join ','), kept open $(Get-HaQueueOpen $rig)"
        # 2: the console asks to close (Alt+F4): the panel closes the column, the console process ended
        Add-HaHostCmd $rig 'console-back'
        $ok = Wait-HaFor { -not (Get-HaConsoleUi $rig) -and @(Get-HaConsoles $rig).Count -eq 0 } 20000
        Check $id $ok "console-back: ui.console $(Get-HaConsoleUi $rig), console processes $(@(Get-HaConsoles $rig).Count); log: $(@((Get-HaLog $rig) -split "`r?`n" | Where-Object { $_ -match 'console: ' } | ForEach-Object { ($_ -replace '^\S+\s+', '') }) -join ' | ')"
        $ok = Wait-HaFor { $null -eq (Get-HaQueueAt $rig) -and -not (Get-HaQueueOpen $rig) } 15000
        Check $id ($ok -and [bool](Get-LiveUi $ov).drawn.shown) "and the panel keeps it closed, itself still shown: drawn.shown $((Get-LiveUi $ov).drawn.shown), queueAt $((@(Get-HaQueueAt $rig)) -join ','), kept open $(Get-HaQueueOpen $rig)"
        # 3: the tray's queue item (the drive's menu line is the item both menus open)
        $before = Get-HaLogCount $rig 'console: started \d+ \(show\)'
        $null = Send-HaDrive $ov 'menu console' -SettleMs 300
        $ok = Wait-HaFor { @(Get-HaConsoles $rig).Count -eq 1 -and (Get-HaLogCount $rig 'console: started \d+ \(show\)') -gt $before } 30000
        $k2 = @(Get-HaConsoles $rig)
        Check $id $ok "the tray's Open queue item: one console again ($($k2.Count)), 'console: started' x$(Get-HaLogCount $rig 'console: started \d+ \(show\)')"
        # 4: chatconsole from a terminal, twice: the one console is told, none started
        $pid1 = if ($k2.Count) { [int]$k2[0].ProcessId } else { 0 }
        $started = Get-HaLogCount $rig 'console: started \d+'
        $r1 = Invoke-HaPs $rig 'chatconsole-1' 'chatconsole'
        Start-Sleep -Milliseconds 2500
        $r2 = Invoke-HaPs $rig 'chatconsole-2' 'chatconsole'
        Start-Sleep -Milliseconds 2500
        $k3 = @(Get-HaConsoles $rig)
        Check $id ($r1.Exit -eq 0 -and $r2.Exit -eq 0 -and $r1.Out -match 'console opens' -and $r2.Out -match 'console opens') "chatconsole, twice, said the console opens: $(($r1.Out -replace '\s+', ' ').Trim()) | $(($r2.Out -replace '\s+', ' ').Trim())"
        Check $id ($k3.Count -eq 1 -and [int]$k3[0].ProcessId -eq $pid1 -and (Get-HaLogCount $rig 'console: started \d+') -eq $started) "while it shows chatconsole brings the same console forward, starts no second: pid $pid1 -> $(($k3 | ForEach-Object { $_.ProcessId }) -join ','), 'started' lines $started -> $(Get-HaLogCount $rig 'console: started \d+')"
        # 5: the hotkey hides the panel, the column with it; again, and both are back, the column without the keyboard
        $quiet = Get-HaLogCount $rig 'console: started \d+ \(quiet\)'
        Add-HaHostCmd $rig 'hotkey'
        $ok = Wait-HaFor { -not (Get-HaConsoleUi $rig) -and @(Get-HaConsoles $rig).Count -eq 0 -and -not [bool](Get-LiveUi $ov).drawn.shown } 20000
        Check $id ($ok -and (Get-HaQueueOpen $rig)) "the hotkey while it shows: panel drawn.shown $((Get-LiveUi $ov).drawn.shown), ui.console $(Get-HaConsoleUi $rig), console processes $(@(Get-HaConsoles $rig).Count), kept open $(Get-HaQueueOpen $rig)"
        Add-HaHostCmd $rig 'hotkey'
        $ok = Wait-HaFor { [bool](Get-LiveUi $ov).drawn.shown -and (Get-HaConsoleUi $rig) -and (Get-HaLogCount $rig 'console: started \d+ \(quiet\)') -gt $quiet } 30000
        Check $id $ok "and the hotkey again: panel drawn.shown $((Get-LiveUi $ov).drawn.shown), ui.console $(Get-HaConsoleUi $rig), 'console: started <pid> (quiet)' x$(Get-HaLogCount $rig 'console: started \d+ \(quiet\)')"
        # 6: Phone setup
        $null = Send-HaDrive $ov 'menu phone' -SettleMs 300
        $pl = Join-Path $rig.Data 'logs\setup.log'
        $ok = Wait-HaFor { (Test-Path -LiteralPath $pl) -and (Read-LiveFile $pl) -match 'phone setup could not make its window \(exit 69\)' } 40000
        Check $id $ok "Phone setup: the host started its own exe with --settings phone, which made no window (CHATQ_SETTINGS_NO_WINDOW) and ended with 69, and the host said so in setup.log: $(if (Test-Path -LiteralPath $pl) { ((Read-LiveFile $pl).Trim() -split "`r?`n" | ForEach-Object { ($_ -replace '^\S+\s+', '') }) -join ' | ' } else { 'no file' })"
        $plt = if (Test-Path -LiteralPath $pl) { Read-LiveFile $pl } else { '' }
        Check $id (([regex]::Matches($plt, 'could not make its window')).Count -eq 1 -and $plt -notmatch 'cannot open phone setup') "and no start failed: one 'could not make its window' line, no 'cannot open phone setup'"
        # 7: the log
        $log = Get-HaLog $rig
        Check $id (($log -notmatch 'did not start') -and ($log -notmatch 'not taken')) "overlay.log has no 'did not start' and no 'not taken': $(@($log -split "`r?`n" | Where-Object { $_ -match 'did not start|not taken' }) -join ' | ')"
        Hand $id 'H3e by hand: the console coming to the FRONT over the window that had it (CHATQ_NOFRONT is set here, so no foreground is asked for: no "front granted" line), the tray menu as a real right-click, chatconsole typed in a real terminal, the real hotkey (closing a column in front), the real Settings window (its look, its buttons, a real Save) is Tier 1'
        Remove-HaRig $rig } }

# the console start with the overlay stopped, and the close
$sc['console-front.2'] = @{ What = 'H3e: cyberdeck -Console with the overlay stopped (the -Open console start) starts the host with the column open beside the panel; closing the overlay closes the console too'; Run = {
        $id = 'console-front.2'
        $rig = New-HaRig 'consoleopen' @{ recent = 3 } $null @{ CHATQ_CONSOLE = 'native' }
        $c = New-HaChat $rig 'open console chat' 'consoleopenproj' 20
        $ver = (Invoke-HaPs $rig 'ver' 'Write-Output $script:ChatVersion').Out.Trim()
        $exe = Get-LiveOverlayExe -Exe $script:Exe
        $stage = Join-Path $rig.Tool "bin\$ver\x86_64-pc-windows-msvc"
        New-Item -ItemType Directory -Force $stage | Out-Null
        Copy-Item -LiteralPath $exe -Destination (Join-Path $stage 'chatq-overlay.exe') -Force
        Check $id ($ver -match '^\d+\.\d+\.\d+') "the tool's version '$ver', the exe staged at bin\$ver\x86_64-pc-windows-msvc"
        $r = Invoke-HaPs $rig 'open-console' 'cyberdeck -Console' 120
        Check $id ($r.Exit -eq 0 -and $r.Out -match 'starting the overlay with its console') "cyberdeck -Console with the overlay stopped (it starts the host with --open console) said (exit $($r.Exit)): $(($r.Out -replace '\s+', ' ').Trim()) $(($r.Err -replace '\s+', ' ').Trim())"
        $ok = Wait-HaFor { @(Get-HaConsoles $rig).Count -eq 1 -and (Get-HaLogCount $rig 'console: started \d+ \(show\)') -ge 1 } 60000
        Check $id $ok "the host started with the console: $(@(Get-HaConsoles $rig).Count) console process(es), overlay.log 'console: started <pid> (show)' x$(Get-HaLogCount $rig 'console: started \d+ \(show\)')"
        $ok = Wait-HaFor { Get-HaConsoleUi $rig } 20000
        Check $id $ok "the snapshot holds ui.console from the start: $(Get-HaConsoleUi $rig)"
        $ok = Wait-HaFor { $null -ne (Get-HaQueueAt $rig) } 15000
        Check $id ($ok -and (Get-HaQueueOpen $rig)) "and the panel is shown with the column beside it: queueAt $((@(Get-HaQueueAt $rig)) -join ','), kept open $(Get-HaQueueOpen $rig)"
        $mine = @(Get-CimInstance Win32_Process -Filter "Name='chatq-overlay.exe'" -ErrorAction SilentlyContinue | Where-Object { ([string]$_.CommandLine).IndexOf($rig.Data, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
        $ids = @($mine | ForEach-Object { [int]$_.ProcessId })
        $hosts = @($mine | Where-Object { $ids -notcontains [int]$_.ParentProcessId })
        Check $id ($hosts.Count -eq 1 -and $mine.Count -eq 3) "one host of this sandbox is running, with its panel and its console under it: host $(($hosts | ForEach-Object { $_.ProcessId }) -join ','), $($mine.Count) chatq-overlay processes ($(($mine | ForEach-Object { $_.ProcessId }) -join ','))"
        # closing the overlay (the tray's Close) closes the console too
        Add-HaHostCmd $rig 'close'
        $ok = Wait-HaFor { @(Get-HaConsoles $rig).Count -eq 0 -and @(Get-CimInstance Win32_Process -Filter "Name='chatq-overlay.exe'" -ErrorAction SilentlyContinue | Where-Object { ([string]$_.CommandLine).IndexOf($rig.Data, [StringComparison]::OrdinalIgnoreCase) -ge 0 }).Count -eq 0 } 30000
        Check $id $ok "close: no console and no host of this sandbox is left: $(@(Get-CimInstance Win32_Process -Filter "Name='chatq-overlay.exe'" -ErrorAction SilentlyContinue | Where-Object { ([string]$_.CommandLine).IndexOf($rig.Data, [StringComparison]::OrdinalIgnoreCase) -ge 0 }).Count) process(es)"
        Hand $id 'H3e by hand: the column seen beside the panel on the real screen (here the host''s ui.console, the panel''s queueAt and the process list stand for it)'
        Remove-HaRig $rig } }

# ---- the auto-continue chip ----------------------------------------------------

# The look-queue's fixture, up to a queued continue: auto-continue turned on from the
# panel's menu, then a fresh cut-off chat left open in VS Code (a live claude-vscode entry),
# whose continue the host queues held until reset + 5 min. Returns the chat.
function Initialize-HaAutoChat {
    param($Rig, $Ov, [string]$Folder = 'chipproj')
    $null = Wait-HaFor { [string](Get-LiveUi $Ov).drawn.auto -eq 'ask' } 10000
    $null = Send-HaDrive $Ov 'menu cut:continue' -SettleMs 100
    $null = Wait-HaFor { [string](Get-HaConfig $Rig).autoContinue -eq 'on' -and [bool](Get-HaAutoSince $Rig) } 10000
    Start-Sleep -Milliseconds 1500
    $c = New-HaChat $Rig 'chip chat' $Folder 5
    $null = Add-HaLimit $c -MinutesAgo 0 -ResetInMin 60
    $px = Start-HaFakeProc $Rig 'claude'
    Set-HaSession $Rig $c $px 'idle' 'claude-vscode'
    $q = Join-Path $Rig.Data 'queue'
    $null = Wait-HaFor { @(Get-ChildItem -LiteralPath $q -Filter '*.json' -ErrorAction SilentlyContinue).Count -ge 1 } 45000
    $c
}

function Get-HaQueued($Rig) { @(Get-ChildItem -LiteralPath (Join-Path $Rig.Data 'queue') -Filter '*.json' -ErrorAction SilentlyContinue) }

# the parts the chip offers on the row the pointer rests on, as the panel drew them
function Get-HaChipActs($Ov, [string]$Key) {
    $u = Get-LiveUi $Ov
    if ($u -and [string]$u.drawn.chip -eq $Key) { @($u.drawn.acts) } else { @() }
}

# Rest the pointer on a row until its chip offers the part: the row drawn first, the rest tried again
# (the chip comes after a rest the panel measures itself). $true when the part is offered.
function Enter-HaChip {
    param($Ov, [string]$Key, [string]$Part)
    $null = Wait-HaFor { @((Get-LiveUi $Ov).drawn.items) -contains $Key } 15000
    for ($i = 0; $i -lt 4; $i++) {
        $null = Send-HaDrive $Ov 'hover -' -SettleMs 300
        $null = Send-HaDrive $Ov "hover $Key" -SettleMs 800
        if (Wait-HaFor { (Get-HaChipActs $Ov $Key) -contains $Part } 5000) { return $true }
    }
    $false
}

# live alerts Tier 1 item 3
$sc['live-alerts-chip.1'] = @{ What = 'live alerts item 3: on the panel a row''s chip offers Don''t continue while its continue is queued, the click takes the job away and says so in one balloon, the row reads skipped at the next pass and the chip now offers Continue, whose click queues one again with its balloon'; Run = {
        $id = 'live-alerts-chip.1'
        $rig = New-HaRig 'chip' @{ recent = 3 } @{ autoContinue = 'ask' }
        $ov = Start-HaHost $rig @{ disguise = $true }
        $c = Initialize-HaAutoChat $rig $ov
        $key = $c.Key
        $sid8 = $c.Id.Substring(0, 8)
        $evs = @{}
        $row = Wait-HaRow $rig $c.Id { param($r) [string]$r.auto.state -in 'armed', 'due' } 30000
        Check $id ([bool]$row -and (Get-HaQueued $rig).Count -eq 1) "the cut-off chat's continue is queued and its row says so: auto.state '$($row.auto.state)', stateText '$(([string]$row.stateText) -replace '[^\x20-\x7e]', '.')', $((Get-HaQueued $rig).Count) job(s)"
        # rest the pointer on the row: its chip, with Don't continue
        $ok = Enter-HaChip $ov $key 'dont'
        Check $id $ok "resting on the row brings its chip: drawn.chip '$((Get-LiveUi $ov).drawn.chip)', parts $((Get-HaChipActs $ov $key) -join ',')"
        # the click (press and release on the part, the chip armed by its rest)
        $null = Send-HaDrive $ov 'click dont' -SettleMs 300
        $null = Wait-HaFor { Add-HaEvents $rig $evs; (Get-HaLogCount $rig "auto-continue: don't continue $sid8 from the chip") -ge 1 } 15000
        Check $id ((Get-HaLogCount $rig "auto-continue: don't continue $sid8 from the chip") -eq 1) "click dont: overlay.log has 'auto-continue: don't continue $sid8 from the chip' x$(Get-HaLogCount $rig "auto-continue: don't continue $sid8 from the chip")"
        $null = Wait-HaFor { Add-HaEvents $rig $evs; @($evs.Values | Where-Object { $_ -match 'will not be continued' }).Count -ge 1 } 10000
        $nb = @($evs.Values | Where-Object { $_ -match 'will not be continued' })
        Check $id ($nb.Count -eq 1) "one balloon says it ($($nb.Count)): $($nb -join ' | ')"
        Check $id ((Get-HaQueued $rig).Count -eq 0) "the job is gone from data/queue: $((Get-HaQueued $rig).Count) file(s)"
        $mk = @(Get-ChildItem -LiteralPath (Join-Path $rig.Data 'auto') -Filter "$($c.Id)_*.json" -ErrorAction SilentlyContinue)
        Check $id ($mk.Count -ge 1) "its marker stays in data/auto, so the cut-off is not queued again: $(($mk | ForEach-Object Name) -join ', ')"
        # the next pass: the row reads skipped, the chip offers Continue
        $row = Wait-HaRow $rig $c.Id { param($r) [string]$r.auto.state -eq 'declined' } 20000
        Check $id ([bool]$row) "at the next pass the row is declined: auto.state '$($row.auto.state)', stateText '$(([string]$row.stateText) -replace '[^\x20-\x7e]', '.')'"
        $ok = Enter-HaChip $ov $key 'continue'
        Check $id ($ok -and (Get-HaChipActs $ov $key) -notcontains 'dont') "its chip now offers Continue and no Don't continue: parts $((Get-HaChipActs $ov $key) -join ',')"
        Start-Sleep -Seconds 4
        Check $id ((Get-HaQueued $rig).Count -eq 0) "and nothing is queued again over more passes: $((Get-HaQueued $rig).Count) file(s)"
        # Continue
        $null = Send-HaDrive $ov 'click continue' -SettleMs 300
        $null = Wait-HaFor { Add-HaEvents $rig $evs; (Get-HaLogCount $rig "auto-continue: continue $sid8 from the chip") -ge 1 } 15000
        Check $id ((Get-HaLogCount $rig "auto-continue: continue $sid8 from the chip") -eq 1) "click continue: overlay.log has 'auto-continue: continue $sid8 from the chip' x$(Get-HaLogCount $rig "auto-continue: continue $sid8 from the chip")"
        $null = Wait-HaFor { Add-HaEvents $rig $evs; @($evs.Values | Where-Object { $_ -match '^Queued #\d+, a continue for' }).Count -ge 1 } 10000
        $nq = @($evs.Values | Where-Object { $_ -match '^Queued #\d+, a continue for' })
        Check $id ($nq.Count -eq 1 -and (Get-HaQueued $rig).Count -eq 1) "one balloon and one job: '$($nq -join ' | ')', $((Get-HaQueued $rig).Count) file(s) in data/queue"
        $row = Wait-HaRow $rig $c.Id { param($r) ([string]$r.stateText) -notmatch 'skipped$' -and [string]$r.job.state -eq 'queued' } 20000
        Check $id ([bool]$row) "at the next pass the row no longer reads skipped and shows the queued job: auto.state '$($row.auto.state)', status '$($row.status)', stateText '$(([string]$row.stateText) -replace '[^\x20-\x7e]', '.')', job $((ConvertTo-Json $row.job -Compress -Depth 4) -replace '[^\x20-\x7e]', '.')"
        Check $id ((Get-HaSteps $rig).Count -eq 0 -and (Get-HaLogCount $rig 'ostep') -eq 0) "no step for either click: $(Get-HaStepTrace $rig)"
        Hand $id 'live alerts item 3 by hand: the chip''s look on the real screen (tests/m9 and the chip goldens hold the pixels) and the balloon on the real desktop; here the parts the panel drew (drawn.acts), overlay-events and the queue stand for them'
        Remove-HaRig $rig } }

# S42 item 5
$sc['auto-continue-skip.1'] = @{ What = 'S42.5: Don''t continue from the panel''s chip removes the queued continue, the row reads "- skipped" and nothing runs (no job, no claude); a press on it dragged onto Open does nothing is the chip''s own unit test'; Run = {
        $id = 'auto-continue-skip.1'
        $rig = New-HaRig 'skip' @{ recent = 3 } @{ autoContinue = 'ask' }
        $ov = Start-HaHost $rig @{ disguise = $true }
        $c = Initialize-HaAutoChat $rig $ov 'skipproj'
        $key = $c.Key
        $row = Wait-HaRow $rig $c.Id { param($r) [string]$r.auto.state -in 'armed', 'due' } 30000
        Check $id ([bool]$row -and (Get-HaQueued $rig).Count -eq 1) "queued first: auto.state '$($row.auto.state)', $((Get-HaQueued $rig).Count) job(s)"
        $ok = Enter-HaChip $ov $key 'dont'
        Check $id $ok "the chip offers Don't continue: parts $((Get-HaChipActs $ov $key) -join ',')"
        $null = Send-HaDrive $ov 'click dont' -SettleMs 300
        $row = Wait-HaRow $rig $c.Id { param($r) [string]$r.auto.state -eq 'declined' } 25000
        $txt = ([string]$row.stateText) -replace '[^\x20-\x7e]', '.'
        Check $id ([bool]$row -and $txt -match 'skipped$') "the row reads skipped: stateText '$txt', auto.state '$($row.auto.state)'"
        Start-Sleep -Seconds 5
        $row = (Get-HaRow $rig $c.Id).Row
        $txt = ([string]$row.stateText) -replace '[^\x20-\x7e]', '.'
        Check $id ((Get-HaQueued $rig).Count -eq 0 -and $txt -match 'skipped$') "and nothing runs or is queued over more passes: $((Get-HaQueued $rig).Count) job(s), stateText '$txt'"
        $calls = Join-Path $rig.Root 'claude-calls.txt'
        # queueing the continue starts a watcher; it must have run nothing
        $wl = Join-Path $rig.Data 'logs\watcher.log'
        $ran = @(if (Test-Path -LiteralPath $wl) { (Read-LiveFile $wl) -split "`r?`n" | Where-Object { $_ -match '#\d+ running' } })
        Check $id (-not (Test-Path -LiteralPath $calls) -and $ran.Count -eq 0) "no claude run, and no job was ever run by a watcher ($($ran.Count) 'running' line(s) in watcher.log)"
        Hand $id 'S42.5 by hand: Don''t continue from the console and from the phone page''s two taps (the console''s is the Slint console''s own verb, covered by the console scenarios of the other live files; the page by tests/reply-page-check.js), and a press on Don''t continue dragged onto Open - a pointer gesture: Chip::release acts only on the part it was pressed on (native/overlay/src/chip.rs, its tests), which no drive line can press and release apart'
        Remove-HaRig $rig } }

# ---- more of the host's own code: card, settings, ask, windows -----------------

# data/card.json as the host's card thread wrote it: @{ Key; At; Raw } or $null
function Get-HaCard($Rig) {
    $f = Join-Path $Rig.Data 'card.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { $raw = Read-LiveFile $f; $j = $raw | ConvertFrom-Json; [pscustomobject]@{ Key = [string]$j.key; At = [int64]$j.at; Raw = $raw; Model = $j.model } } catch { $null }
}

# rest the pointer on a row until the host answers its card: the card.json of that key written after the rest began, or $null
function Wait-HaCard {
    param($Rig, $Ov, [string]$Key, [int]$Timeout = 12000)
    $since = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $script:HaCardGot = $null
    # the rest is the panel's own timing: on a busy PC it is tried again (leave the row, rest on it)
    for ($i = 0; $i -lt 3 -and -not $script:HaCardGot; $i++) {
        $null = Send-HaDrive $Ov 'hover -' -SettleMs 300
        $null = Send-HaDrive $Ov "hover $Key" -SettleMs 300
        $null = Wait-HaFor { $x = Get-HaCard $Rig; if ($x -and $x.Key -eq $Key -and $x.At -ge $since) { $script:HaCardGot = $x; $true } else { $false } } ([int]($Timeout / 3))
    }
    $got = $script:HaCardGot; $script:HaCardGot = $null
    $got
}

# many turns of a chat, written at once: -Pairs of a question and an answer, then a last of each saying -Tag
function Add-HaTurns {
    param($Chat, [int]$Pairs, [string]$Tag, [switch]$Tools)
    $lines = [System.Collections.Generic.List[string]]::new()
    $clock = @{ T = (Get-Date).ToUniversalTime().AddMinutes(-30) }
    $add = { param($o) $o['timestamp'] = $clock.T.ToString('o'); $o['sessionId'] = $Chat.Id; $o['cwd'] = $Chat.Cwd; $clock.T = $clock.T.AddSeconds(2); $lines.Add((ConvertTo-HaJson $o 8)) }
    $pad = 'x' * 2000
    for ($i = 0; $i -lt $Pairs; $i++) {
        if ($Tools) {
            & $add ([ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); message = [ordered]@{ role = 'assistant'; model = 'claude-opus-5'; id = "t$i"; content = @([ordered]@{ type = 'tool_use'; id = "tu$i"; name = 'Bash'; input = [ordered]@{ command = "npm test -- part $i" } }) } })
            & $add ([ordered]@{ type = 'user'; uuid = [guid]::NewGuid().ToString(); message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; tool_use_id = "tu$i"; content = "out $i $pad" }) } })
        }
        else {
            & $add ([ordered]@{ type = 'user'; uuid = [guid]::NewGuid().ToString(); message = [ordered]@{ role = 'user'; content = "question $i about the build $pad" } })
            & $add ([ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); message = [ordered]@{ role = 'assistant'; model = 'claude-opus-5'; id = "m$i"; content = @(@{ type = 'text'; text = "answer $i $pad" }); stop_reason = 'end_turn' } })
        }
    }
    & $add ([ordered]@{ type = 'user'; uuid = [guid]::NewGuid().ToString(); message = [ordered]@{ role = 'user'; content = "ASKED-$Tag" } })
    if ($Tools) {
        # the last call has no result yet: the chat is in the middle of it
        & $add ([ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); message = [ordered]@{ role = 'assistant'; model = 'claude-opus-5'; id = "last$Tag"; content = @([ordered]@{ type = 'tool_use'; id = "tulast"; name = 'Bash'; input = [ordered]@{ command = "npm test -- last$Tag" } }) } })
    }
    else {
        & $add ([ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); message = [ordered]@{ role = 'assistant'; model = 'claude-opus-5'; id = "last$Tag"; content = @(@{ type = 'text'; text = "ANSWERED-$Tag" }); stop_reason = 'end_turn' } })
    }
    [IO.File]::AppendAllText($Chat.Path, (($lines -join "`n") + "`n"))
}

# the card read in the host
$sc['host-native-paths.1'] = @{ What = 'The card read in the host: resting on the rows of a long chat and a tool-heavy chat writes data/card.json for each within seconds, with no ostep and no "panel card:" line and no pwsh under the host; a card left open on a working chat moves on when its transcript grows'; Run = {
        $id = 'host-native-paths.1'
        $rig = New-HaRig 'card' @{ recent = 5 }
        $long = New-HaChat $rig 'long chat' 'cardlong' 60
        Add-HaTurns $long 300 'LONG'
        $tool = New-HaChat $rig 'tool chat' 'cardtool' 50
        Add-HaTurns $tool 200 'TOOL' -Tools
        $work = New-HaChat $rig 'working chat' 'cardwork' 40
        $pl = Start-HaFakeProc $rig 'claudel'; Set-HaSession $rig $long $pl 'idle' 'cli'
        $pt = Start-HaFakeProc $rig 'claudet'; Set-HaSession $rig $tool $pt 'busy' 'cli'
        $pw = Start-HaFakeProc $rig 'claudew'; Set-HaSession $rig $work $pw 'busy' 'cli'
        $sizeL = [int]((Get-Item -LiteralPath $long.Path).Length / 1024); $sizeT = [int]((Get-Item -LiteralPath $tool.Path).Length / 1024)
        $ov = Start-HaHost $rig @{ disguise = $true }
        foreach ($c in $long, $tool, $work) { $null = Wait-HaRow $rig $c.Id { param($r) $true } 25000 }
        $seen = @{}
        $watch = { param($ms) foreach ($p in @(Watch-HaPwsh $rig $ms)) { $seen[[int]$p.ProcessId] = $p } }
        $t0 = [Diagnostics.Stopwatch]::StartNew()
        $cl = Wait-HaCard $rig $ov $long.Key 15000
        $msL = $t0.ElapsedMilliseconds
        Check $id ($cl -and $cl.Key -eq $long.Key -and $cl.Raw.Contains('ASKED-LONG') -and $msL -lt 20000) "the long chat ($sizeL KB): its card is written $msL ms after the rest, from the end of the transcript (the last question in it): $(if ($cl) { ($cl.Raw -replace '[^\x20-\x7e]', '.' -replace 'x{5,}', '~') -replace '(\{""Who"":""YOU""[^}]*\},?){3,}', '{YOU turns...}' } else { 'no card' })"
        & $watch 3000
        $tt = Wait-HaCard $rig $ov $tool.Key 15000
        Check $id ($tt -and $tt.Key -eq $tool.Key -and [string]$tt.Model.Tool -eq 'Bash' -and $tt.Raw.Contains('ASKED-TOOL')) "the tool-heavy chat ($sizeT KB): its card is written, naming the tool it is in the middle of: $(if ($tt) { ($tt.Raw -replace '[^\x20-\x7e]', '.' -replace 'x{5,}', '~') } else { 'no card' })"
        & $watch 3000
        Check $id ((Get-HaLogCount $rig 'panel card:') -eq 0 -and (Get-HaLogCount $rig 'ostep') -eq 0 -and (Get-HaSteps $rig).Count -eq 0) "no 'panel card:' line and no ostep: $(Get-HaStepTrace $rig), $(Get-HaLogCount $rig 'panel card:') card line(s)"
        $stray = @(Get-HaStrayPwsh $rig @($seen.Values))
        Check $id ($stray.Count -eq 0) "no PowerShell started under the host over the two cards ($($stray.Count) seen $(Format-HaProcs $stray))"
        # the same card asked again after the transcript grew: the host's tail cache reads the grown file again
        $cw = Wait-HaCard $rig $ov $work.Key 15000
        Check $id ([bool]$cw -and $cw.Key -eq $work.Key -and -not $cw.Raw.Contains('MOVEDON')) "the working chat's card is up: key '$($cw.Key)'"
        $first = if ($cw) { $cw.At } else { 0 }
        $mark = 'MOVEDON-' + [guid]::NewGuid().ToString().Substring(0, 8)
        Add-HaRecord $work ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = "asked $mark" }; uuid = [guid]::NewGuid().ToString() })
        Add-HaRecord $work ([ordered]@{ type = 'assistant'; message = [ordered]@{ role = 'assistant'; model = 'claude-opus-5'; id = 'm9'; type = 'message'; content = @(@{ type = 'text'; text = "reply $mark" }); stop_reason = 'end_turn' }; uuid = [guid]::NewGuid().ToString() })
        # (a rest on another row between, as a person's pointer moves on: the panel does not ask the row it is already on)
        $null = Wait-HaCard $rig $ov $long.Key 15000
        $cw2 = Wait-HaCard $rig $ov $work.Key 15000
        Check $id ($cw2 -and $cw2.At -gt $first -and $cw2.Raw.Contains($mark)) "asked again, the card is a newer card.json holding what the transcript grew by ($mark): $(if ($cw2) { 'written ' + ($cw2.At - $first) + ' ms after the first' } else { 'no card' })"
        & $watch 3000
        $stray = @(Get-HaStrayPwsh $rig @($seen.Values))
        Check $id ($stray.Count -eq 0 -and (Get-HaLogCount $rig 'ostep') -eq 0 -and (Get-HaLogCount $rig 'panel card:') -eq 0) "and still no ostep, no card line, no PowerShell: $($stray.Count) pwsh, $(Get-HaStepTrace $rig)"
        Hand $id 'The card read by hand: the card as pixels on the screen within a frame or two (the host side is what is timed here), Task Manager over a minute, and a real working chat writing its own transcript'
        Remove-HaRig $rig } }

# settings, the chip and the switches in the host
$sc['host-native-paths.4'] = @{ What = 'Settings, the chip and the switches in the host: the opacity and rows steps of the panel save to config.json and hold across a restart (overlay.log "settings: ... from the panel"), a reload notice''s chip answers the window, turning auto-continue on from the menu gives one balloon and "auto-continue on from overlay-cmd"; no ostep, no pwsh'; Run = {
        $id = 'host-native-paths.4'
        $rig = New-HaRig 'settings' @{ recent = 3 } @{ autoContinue = 'ask' }
        # named node*: the host reads a process's start only for claude* and node* and their parents, and a window's file whose host has no start is taken for a reused pid
        $win = Start-HaFakeProc $rig 'nodewin'
        $ov = Start-HaHost $rig @{ disguise = $true }
        $evs = @{}
        # a VS Code window asks for a reload (data/reload-pending/<pid>.json as the extension writes it)
        $pend = Join-Path $rig.Data 'reload-pending'
        New-Item -ItemType Directory -Force $pend | Out-Null
        $began = [DateTimeOffset]::new($win.StartTime).ToUnixTimeMilliseconds()
        $ask = [ordered]@{ v = 1; pid = $win.Id; started = $began; window = 'fake window'
            asks = @([ordered]@{ id = 'r1'; state = 'offered'; say = 'the extension changed'; text = 'Reload the window'; at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }) }
        [IO.File]::WriteAllText((Join-Path $pend "$($win.Id).json"), (ConvertTo-HaJson $ask 6))
        $rk = "reload:$($win.Id)"
        $ok = Enter-HaChip $ov $rk 'reload-later'
        Check $id $ok "the reload notice is on the panel and its chip offers the answers: drawn.chip '$((Get-LiveUi $ov).drawn.chip)', parts $((Get-HaChipActs $ov $rk) -join ','), items $(@((Get-LiveUi $ov).drawn.items) -join ','), snapshot header.reload $(@((Get-HaSnap $rig).header.reload).Count) ask(s)"
        $null = Send-HaDrive $ov 'click reload-later' -SettleMs 300
        $ok = Wait-HaFor { Add-HaEvents $rig $evs; (Get-HaLogCount $rig "reload: later, to the window of pid $($win.Id)") -ge 1 } 15000
        $af = Join-Path $rig.Data "reload-answer\$($win.Id).json"
        $aj = if (Test-Path -LiteralPath $af) { (Read-LiveFile $af) | ConvertFrom-Json } else { $null }
        Check $id ($ok -and $aj -and [string]$aj.id -eq 'r1' -and [string]$aj.answer -eq 'later') "the chip's Later: overlay.log 'reload: later, to the window of pid $($win.Id)' x$(Get-HaLogCount $rig 'reload: later'), reload-answer\$($win.Id).json: $(if ($aj) { ($aj | ConvertTo-Json -Compress) } else { 'none' })"
        $null = Wait-HaFor { Add-HaEvents $rig $evs; @($evs.Values | Where-Object { $_ -match 'left for later' }).Count -ge 1 } 8000
        $nb = @($evs.Values | Where-Object { $_ -match 'left for later' })
        Check $id ($nb.Count -eq 1) "one balloon says it ($($nb.Count)): $($nb -join ' | ')"
        # the steps of the menu: opacity 50 and rows 12, as a rest on them sends
        $null = Send-HaDrive $ov 'menu opacity:50' -SettleMs 300
        $null = Send-HaDrive $ov 'menu rows:12' -SettleMs 300
        $ok = Wait-HaFor { $c = Get-HaConfig $rig; $c.overlay -and [double]$c.overlay.opacity -eq 0.5 -and [int]$c.overlay.maxRows -eq 12 } 15000
        $c = Get-HaConfig $rig
        Check $id $ok "config.json overlay holds opacity $($c.overlay.opacity) and maxRows $($c.overlay.maxRows)"
        Check $id ((Get-HaLogCount $rig 'settings: opacity from the panel') -eq 1 -and (Get-HaLogCount $rig 'settings: maxRows from the panel') -eq 1) "overlay.log: 'settings: opacity from the panel' x$(Get-HaLogCount $rig 'settings: opacity from the panel'), 'settings: maxRows from the panel' x$(Get-HaLogCount $rig 'settings: maxRows from the panel')"
        Check $id ((Get-HaLogCount $rig 'ostep') -eq 0 -and (Get-HaSteps $rig).Count -eq 0) "no ostep for config: $(Get-HaStepTrace $rig)"
        # a restart: the settings hold, and the panel wears them
        Stop-HaHost $rig
        $ov = Start-HaHost $rig @{ disguise = $true }
        $ok = Wait-HaFor { $u = (Get-LiveUi $ov).drawn; [double]$u.opacity -eq 0.5 -and [int]$u.maxRows -eq 12 } 15000
        $c = Get-HaConfig $rig
        Check $id ($ok -and [double]$c.overlay.opacity -eq 0.5 -and [int]$c.overlay.maxRows -eq 12) "after a restart config.json still holds opacity $($c.overlay.opacity), maxRows $($c.overlay.maxRows), and the panel draws opacity $((Get-LiveUi $ov).drawn.opacity), maxRows $((Get-LiveUi $ov).drawn.maxRows)"
        # the switch from the menu: one balloon, the log line, nothing started
        $evs = @{}
        $null = Wait-HaFor { [string](Get-LiveUi $ov).drawn.auto -eq 'ask' } 10000
        $before = Get-HaLogCount $rig 'auto-continue on from overlay-cmd'
        $null = Send-HaDrive $ov 'menu cut:continue' -SettleMs 100
        $seen = Watch-HaPwsh $rig 6000 $evs
        $c = Get-HaConfig $rig
        Check $id ([string]$c.autoContinue -eq 'on' -and (Get-HaLogCount $rig 'auto-continue on from overlay-cmd') -eq ($before + 1)) "menu Cut off > Continue: config.json autoContinue '$($c.autoContinue)', overlay.log 'auto-continue on from overlay-cmd' x$(Get-HaLogCount $rig 'auto-continue on from overlay-cmd')"
        $notice = @($evs.Values | Where-Object { $_ -match 'now continues chats the usage limit cuts off' })
        Check $id ($notice.Count -eq 1) "one balloon for it ($($notice.Count) of $($evs.Count) event(s) seen): $(($evs.Values | ForEach-Object { if ($_.Length -gt 60) { $_.Substring(0, 60) } else { $_ } }) -join ' | ')"
        $stray = @(Get-HaStrayPwsh $rig $seen)
        Check $id ($stray.Count -eq 0 -and (Get-HaLogCount $rig 'ostep') -eq 0 -and (Get-HaSteps $rig).Count -eq 0) "no pwsh start and no ostep for it: $($stray.Count) pwsh $(Format-HaProcs $stray), $(Get-HaStepTrace $rig)"
        Hand $id 'Settings by hand: clicking the opacity and rows lists in the gear menu with a real mouse (the menu steps here send the same config verb at rest; the list''s pixels and the click are the panel''s own tests), the chip''s real click on a real reload notice of the extension, and the balloon on the desktop'
        Remove-HaRig $rig } }

# the PowerShell or native watcher processes of this rig
function Get-HaWatcherProcs($Rig) {
    @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object {
            if ($_.Name -notmatch '^(powershell|pwsh|chatqd)\.exe$') { return $false }
            $t = Get-HaCmdText $_
            $t.IndexOf($Rig.Root, [StringComparison]::OrdinalIgnoreCase) -ge 0 -and $t -match 'Invoke-ChatqWatchLoop|chatqd'
        })
}

# one a watcher: pwsh 7 from the Store is a stub that starts the real pwsh, both with the one command line, and the outer one is counted
function Get-HaWatchers($Rig) {
    $all = @(Get-HaWatcherProcs $Rig)
    $ids = @($all | ForEach-Object { [int]$_.ProcessId })
    @($all | Where-Object { $ids -notcontains [int]$_.ParentProcessId })
}

# the rig's watcher ended, both processes of it
function Stop-HaWatchers($Rig) {
    foreach ($w in @(Get-HaWatcherProcs $Rig)) { try { Stop-Process -Id $w.ProcessId -Force -ErrorAction Stop } catch {} }
    $null = Wait-HaFor { @(Get-HaWatchers $Rig).Count -eq 0 } 10000
    Start-Sleep -Milliseconds 1200
}

# the console's word as a console writes it, with a request standing: { pid, at, shown, underWay, events, request }
function Write-HaConsoleRequest {
    param($Rig, [int]$ConsolePid, [bool]$Alive)
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $o = [ordered]@{ pid = $ConsolePid; at = $now; shown = $true; underWay = $false; events = @(); request = [ordered]@{ alive = $Alive; spawned = $false; at = $now } }
    $f = Join-Path $Rig.Data 'console-ui.json'
    # not console-ui.json.tmp: that is the console's own, and it may hold it
    [IO.File]::WriteAllText("$f.ha", (ConvertTo-Json $o -Compress -Depth 5))
    try { Move-Item -LiteralPath "$f.ha" -Destination $f -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 300 }
}

# the reset ask's leave and continue, the start, the watcher
$sc['host-native-paths.5'] = @{ What = 'The reset ask in the host: Leave on the ask''s chip logs "ask: left N as they are" and leaves a mark in data/auto, Continue queues the chat and logs "ask: continued N", a start with no phone reply standing runs no step, and a watcher gone with a job queued is started again within 10 s of the console''s request; no ostep for ask-answer (leave or continue), startup or ask-watch'; Run = {
        $id = 'host-native-paths.5'
        $rig = New-HaRig 'ask' @{ recent = 3 } @{ autoContinue = 'ask' }
        $c1 = New-HaChat $rig 'old cut-off chat' 'askproj1' 90
        $null = Add-HaLimit $c1 -MinutesAgo 70 -ResetInMin -60
        (Get-Item -LiteralPath $c1.Path).LastWriteTime = (Get-Date).AddMinutes(-69)
        $ov = Start-HaHost $rig @{ disguise = $true }
        $ok = Wait-HaFor { (Get-HaLogCount $rig 'ask: 1 cut-off chat can continue after') -ge 1 } 40000
        Check $id $ok "the ask stands: $(@((Get-HaLog $rig) -split "`r?`n" | Where-Object { $_ -match 'ask: ' }) -join ' | ')"
        Check $id ((Get-HaLogCount $rig 'ostep') -eq 0 -and (Get-HaSteps $rig).Count -eq 0) "the start ran no step with no phone reply standing: $(Get-HaStepTrace $rig); the host's own 'startup' left no ostep"
        $ok = Enter-HaChip $ov 'ask' 'ask-leave'
        Check $id $ok "resting on the ask row brings its chip: drawn.chip '$((Get-LiveUi $ov).drawn.chip)', parts $((Get-HaChipActs $ov 'ask') -join ',')"
        $null = Send-HaDrive $ov 'click ask-leave' -SettleMs 300
        $ok = Wait-HaFor { (Get-HaLogCount $rig 'ask: left 1 as they are') -ge 1 } 15000
        Check $id ($ok -and (Get-HaLogCount $rig 'ask: left 1 as they are') -eq 1) "Leave: overlay.log 'ask: left 1 as they are' x$(Get-HaLogCount $rig 'ask: left 1 as they are')"
        $marks = @(Get-ChildItem -LiteralPath (Join-Path $rig.Data 'auto') -Filter "$($c1.Id)_*" -ErrorAction SilentlyContinue | Where-Object { $_.Extension -ne '.shown' })
        $txt = if ($marks.Count) { Read-LiveFile $marks[0].FullName } else { '' }
        Check $id ($marks.Count -ge 1 -and $txt -match 'leave') "its mark is in data/auto: $(($marks | ForEach-Object Name) -join ', ') says $(($txt -replace '\s+', ' ') -replace '[^\x20-\x7e]', '.')"
        $null = Wait-HaFor { @((Get-LiveUi $ov).drawn.items) -notcontains 'ask' } 15000
        Start-Sleep -Seconds 3
        Check $id (@((Get-LiveUi $ov).drawn.items) -notcontains 'ask' -and (Get-HaLogCount $rig 'ask: 1 cut-off chat can continue after') -eq 1) "the ask is gone from the panel and not asked again: items $(@((Get-LiveUi $ov).drawn.items) -join ',')"
        Check $id ((Get-HaLogCount $rig 'ostep') -eq 0 -and (Get-HaSteps $rig).Count -eq 0) "no ostep for ask-answer: $(Get-HaStepTrace $rig)"
        Remove-HaRig $rig
        # Continue: the chip's other answer, the host's own too
        $rig = New-HaRig 'askgo' @{ recent = 3 } @{ autoContinue = 'ask' }
        $c2 = New-HaChat $rig 'another cut-off chat' 'askgoproj' 90
        $null = Add-HaLimit $c2 -MinutesAgo 70 -ResetInMin -60
        (Get-Item -LiteralPath $c2.Path).LastWriteTime = (Get-Date).AddMinutes(-69)
        $ov = Start-HaHost $rig @{ disguise = $true }
        $ok = Wait-HaFor { (Get-HaLogCount $rig 'ask: 1 cut-off chat can continue after') -ge 1 } 40000
        Check $id $ok 'Continue: the ask stands on a second rig'
        $ok = Enter-HaChip $ov 'ask' 'ask-go'
        Check $id $ok "its chip offers Continue: parts $((Get-HaChipActs $ov 'ask') -join ',')"
        $null = Send-HaDrive $ov 'click ask-go' -SettleMs 300
        $ok = Wait-HaFor { (Get-HaLogCount $rig 'ask: continued 1') -ge 1 } 45000
        Check $id $ok "Continue: overlay.log says '$(@((Get-HaLog $rig) -split "`r?`n" | Where-Object { $_ -match 'ask: continued' }) -join ' | ')'"
        $marks = @(Get-ChildItem -LiteralPath (Join-Path $rig.Data 'auto') -Filter "$($c2.Id)_*" -ErrorAction SilentlyContinue | Where-Object { $_.Extension -ne '.shown' })
        $txt = if ($marks.Count) { Read-LiveFile $marks[0].FullName } else { '' }
        Check $id ((Get-HaQueued $rig).Count -eq 1 -and $txt -match 'continue') "one job queued and marked: $((Get-HaQueued $rig).Count) job(s), $(($marks | ForEach-Object Name) -join ', ')"
        Check $id ((Get-HaLogCount $rig 'ostep') -eq 0 -and (Get-HaSteps $rig).Count -eq 0) "no ostep for the continue: $(Get-HaStepTrace $rig)"
        Stop-HaWatchers $rig
        Remove-HaRig $rig
        # the watcher: a continue standing in the queue, the watcher ended, the console's request
        $rig = New-HaRig 'askwatch' @{ recent = 3 } @{ autoContinue = 'ask' } @{ CHATQ_CONSOLE = 'native' }
        $ov = Start-HaHost $rig @{ disguise = $true }
        $c = Initialize-HaAutoChat $rig $ov 'askwatchproj'
        # the host starts a watcher itself as it queues: ended here, so round 1's can only be the request's
        $null = Wait-HaFor { @(Get-HaWatchers $rig).Count -ge 1 } 10000
        Stop-HaWatchers $rig
        Check $id ((Get-HaQueued $rig).Count -eq 1 -and @(Get-HaWatchers $rig).Count -eq 0) "a continue is queued and no watcher runs: $((Get-HaQueued $rig).Count) job(s), $(@(Get-HaWatchers $rig).Count) watcher process(es)"
        Add-HaHostCmd $rig 'console'
        $ok = Wait-HaFor { @(Get-HaConsoles $rig).Count -eq 1 } 30000
        $k = @(Get-HaConsoles $rig)
        Check $id $ok "the console is up to ask from: $($k.Count) console process(es)"
        $cp = if ($k.Count) { [int]$k[0].ProcessId } else { 0 }
        $pids = @()
        foreach ($round in 1, 2) {
            $t0 = [Diagnostics.Stopwatch]::StartNew()
            $got = @()
            for ($try = 0; $try -lt 3 -and -not $got.Count; $try++) {
                Write-HaConsoleRequest $rig $cp $true
                $null = Wait-HaFor { @(Get-HaWatchers $rig).Count -ge 1 } 6000
                $got = @(Get-HaWatchers $rig)
            }
            $ms = $t0.ElapsedMilliseconds
            $pids += $(if ($got.Count) { [int]$got[0].ProcessId } else { 0 })
            Check $id ($got.Count -eq 1 -and $ms -lt 30000) "round ${round}: the console's request with the watcher gone and a job queued: a watcher is back after $ms ms ($try request word(s) written, 6 s apart where the console's own word wrote over one before a pass read it): $(Format-HaProcs $got)"
            if ($round -eq 1) { Stop-HaWatchers $rig }
        }
        Check $id ($pids[0] -ne 0 -and $pids[1] -ne 0 -and $pids[0] -ne $pids[1]) "ended and started again: pid $($pids[0]) then $($pids[1])"
        Check $id ((Get-HaLogCount $rig 'ostep') -eq 0 -and (Get-HaSteps $rig).Count -eq 0 -and (Get-HaLogCount $rig 'the watcher did not start') -eq 0) "no ostep for ask-watch and no 'did not start': $(Get-HaStepTrace $rig)"
        Hand $id 'The ask by hand: the Leave click on a real ask on the real desktop; the console''s own Continue (the Slint console follows no watcher request, D15, so its request word is written here as the WPF console writes it, console-ui.json); a real chatqd.exe starting from the real binary (here the PowerShell watcher the sandbox copy of the tool starts)'
        Remove-HaRig $rig } }

# a window with no chat shows its project
$sc['host-native-paths.6'] = @{ What = 'A window with no chat: an open-tabs/<pid>.json with a folder and no tab puts the folder in the snapshot''s ui.windows within seconds, a second window on the same folder is listed once, the name goes when the window''s file goes or its process ends'; Run = {
        $id = 'host-native-paths.6'
        $rig = New-HaRig 'windows' @{ recent = 3 }
        $ov = Start-HaHost $rig @{ disguise = $true }
        $folder = Join-Path $rig.Work 'noquestproj'
        New-Item -ItemType Directory -Force $folder | Out-Null
        $names = { $s = Get-HaSnap $rig; @(@($s.ui.windows) | Where-Object { $_ } | ForEach-Object { [string]$_.cwd }) }
        Check $id (@(& $names).Count -eq 0) "start: no window listed: $(@(& $names).Count)"
        # a window's host, as a node* process (see host-native-paths.4)
        $p1 = Start-HaFakeProc $rig 'nodeone'
        $t0 = [Diagnostics.Stopwatch]::StartNew()
        $null = Write-HaTabs $rig $p1 @() @($folder) 'noquestproj - Visual Studio Code'
        $ok = Wait-HaFor { @(& $names | Where-Object { $_ -ieq $folder }).Count -eq 1 } 20000
        $ms = $t0.ElapsedMilliseconds
        $s = Get-HaSnap $rig
        Check $id ($ok -and $ms -lt 15000) "a window on a folder with no chat: ui.windows lists it after $ms ms: $((ConvertTo-Json @($s.ui.windows) -Compress) -replace '[^\x20-\x7e]', '.')"
        $row = @($s.rows) | Where-Object { $_ -and [string]$_.cwd -ieq $folder }
        Check $id (-not $row) "and no chat row is made for it: $(@($s.rows).Count) row(s)"
        # a second window on the same folder, spelled otherwise: listed once
        $p2 = Start-HaFakeProc $rig 'nodetwo'
        $alt = $folder.Replace('\', '/').ToUpperInvariant() + '/'
        $null = Write-HaTabs $rig $p2 @() @($alt) 'second window'
        Start-Sleep -Seconds 4
        $keys = @(& $names | ForEach-Object { ($_.Replace('\', '/').TrimEnd('/')).ToLowerInvariant() } | Select-Object -Unique)
        Check $id (@(& $names).Count -le 2 -and $keys.Count -eq 1) "two windows on the one folder name one project: ui.windows $(@(& $names).Count) entr(ies), $($keys.Count) folder key(s): $(@(& $names) -join ' | ')"
        # Character view draws it as a header (the pixels are the panel's own golden)
        $null = Send-HaDrive $ov 'menu character-view' -SettleMs 400
        $ok = Wait-HaFor { [bool](Get-LiveUi $ov).hud } 10000
        Check $id $ok "Character view is up with the windows in the snapshot: hud $((Get-LiveUi $ov).hud), quests $(@((Get-LiveUi $ov).drawn.quests).Count) chat row(s)"
        $null = Send-HaDrive $ov 'menu character-view' -SettleMs 400
        # the first window goes by its file (the extension's dispose), the second by its process ending
        $f1 = Join-Path $rig.Data "open-tabs\$($p1.Id).json"
        $t1 = [Diagnostics.Stopwatch]::StartNew()
        Remove-Item -LiteralPath $f1 -Force
        $ok = Wait-HaFor { @(& $names | Where-Object { $_ -ceq $alt }).Count -eq 1 -and @(& $names).Count -eq 1 } 20000
        Check $id $ok "the first window's file removed: the folder is still listed, now by the second window's spelling: $(@(& $names).Count) entr(ies) after $($t1.ElapsedMilliseconds) ms: $(@(& $names) -join ' | ')"
        try { $p2.Kill() } catch {}
        $t2 = [Diagnostics.Stopwatch]::StartNew()
        $ok = Wait-HaFor { @(& $names).Count -eq 0 } 40000
        Check $id ($ok -and $t2.ElapsedMilliseconds -lt 30000) "the second window's process ended: ui.windows is empty again after $($t2.ElapsedMilliseconds) ms ($(@(& $names).Count) entr(ies); the host checks the pid every 10 s)"
        Check $id ((Get-HaLogCount $rig 'ostep') -eq 0 -and (Get-HaSteps $rig).Count -eq 0) "no ostep for any of it: $(Get-HaStepTrace $rig)"
        Hand $id 'A window with no chat by hand: a real VS Code window opened on a folder with no Claude tab (the extension''s open-tabs file is written here as tests/extension-check.js proves it writes it), the quest list''s header and the phone board''s project row as pixels (golden hud-quests-windows, tests/board-page-check.js) - here the snapshot they are drawn from is read'
        Remove-HaRig $rig } }

# ---- footer -----------------------------------------------------------------

# the exe found or built once, before any scenario: a build inside one
# outlasts its ping copy standing in for claude (900 s), and the host then
# finds no live chat. Pinned, nothing rebuilds mid-run either.
if (-not $List) { $script:Exe = Get-LiveOverlayExe -Exe $script:Exe }
try { $code = Invoke-LiveScenarios -Script 'overlay-host-a' -Scenarios $sc -Only $Only -List:$List }
finally { Stop-HaAll }
exit $code
