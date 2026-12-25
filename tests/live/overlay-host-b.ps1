<#
Stands in for these by-hand steps of TESTING.md and docs/testing-by-hand.md:
"The open's wait in the logs" (Tier 1), S23 item 6 (Refresh and the usage
cards), S33 item 37 (a stale registry entry), S41 items 2 to 6 (the ask at a
real limit), docs/testing-by-hand.md "What the host does for the panel" (acting
on a chat), "Usage and its history" and "A restart held while the panel is in
use" (the memory restart too),
"The tile panel's swipe to delete" (0.11.48, the usage Tier 1), "Settings, Animations" and "Character size
apart from HUD size (1.0.1)". No eyes, mouse or keyboard: the real
`chatq-overlay.exe --host <data>` runs cloaked on a sandbox (a copy of the tool
in <sandbox>\tool, its data in tool\data, CLAUDE_CONFIG_DIR a sandbox, claude,
codex, gh and code stubs) and is driven by what a person's actions come to: the
panel's CHATQ_PANEL_DRIVE seam (App::drive_line in
native/overlay/src/app/pointer.rs), `overlay-cmd` verbs, `chatoverlay` run as a
shell would, transcripts, registry, open-tabs and reload-pending files written as
Claude Code and the extension write them. What happened is read back from
overlay.json, overlay-ui.json, config.json, data\logs (overlay.log,
overlay-panel.log, watcher.log), the files the act steps leave (auto, queue,
card.json, reload-answer), the host's child processes (Win32_Process) and
PrintWindow captures. Two scenarios (settings-verbs.2) use the kit's panel-only
overlay on a synthetic snapshot.

Run:   pwsh -File tests/live/overlay-host-b.ps1 [-Only reset-ask.1] [-List] [-Exe <chatq-overlay.exe>]
       powershell -File tests/live/overlay-host-b.ps1
The exe is the live target dir's (built first when older than the sources);
-Exe names another. -Only takes an id or a group (reset-ask). Everything is
written under data/live/overlay-host-b/; no real claude, codex, gh, code or
network call is made: the usage fetches meet an expired login, a fake gh and a
fake codex, never api.anthropic.com.

open-wait-logs        five opens from the tiles: overlay-panel.log 'ended', watcher.log 'show (chip)', the step that holds the wait
panel-usage-refresh   refresh outside a wait, just asked, live usage off; Codex last run; -Print and -UsageView
overlay-act-verbs     delete, reload answer, setting, card hover and Continue on the real host, no `helper step`
usage-live            the expired login, gh's Copilot, codex's figures, the gauge click, the process tree, the handover
under-way-hold        a loader bump held by the pointer on the panel; the memory restart (cargo only)
settings-verbs        Animations on/off/windows; character size apart from HUD size
registry-stale        a registry entry whose pid is some other program
reset-ask             the ask at a real limit's reset: toast, console, chips, tray, restart
pace-context-next     a gauge's pace, a chat's context and branch, the key to the next chat that needs you

Stays by hand (HAND lines): the real extension's `ms -` line, a real limit and
Claude Code continuing by itself, the real login's figures, the real
usage endpoint, a real tray, Win+L and the real 10 minute bound, a real Task
Manager kill and pid reuse. Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

$script:Exe = $Exe
$script:HbRoot = Get-LiveRoot
$script:HbRigs = [System.Collections.ArrayList]::new()
$script:HbExe = $null

# The overlay exe once per run, as a private copy (parallel runs relink the live target's; a copy never changes under a host). A cargo build that cannot run now (another run holds the target) falls back to the exe already built.
function Get-HbExe {
    if ($script:HbExe) { return $script:HbExe }
    $src = $null
    try { $src = Get-LiveOverlayExe -Exe $script:Exe }
    catch {
        $built = Join-Path $script:HbRoot 'native\overlay\target\live\release\chatq-overlay.exe'
        if ($script:Exe -or -not (Test-Path -LiteralPath $built)) { throw }
        Write-Host "  (no fresh build: $($_.Exception.Message); using the exe already built)"
        $src = $built
    }
    $dir = Join-Path $script:HbRoot 'data\live\overlay-host-b-exe'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $dst = Join-Path $dir 'chatq-overlay.exe'
    try { Copy-Item -LiteralPath $src -Destination $dst -Force } catch { if (-not (Test-Path -LiteralPath $dst)) { throw }; Write-Host '  (the exe copy of an earlier run is kept)' }
    $script:HbExe = $dst
    $dst
}

# ---- the host rig ------------------------------------------------------------

# A real host on a copy of the tool, cloaked, on a sandbox Claude home, every
# outside program a stub. -Overlay is laid under config.json's `overlay`, -Top
# at its top level, -Env over the child's variables.
function New-HbRig {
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
    Copy-Item -LiteralPath (Join-Path $script:HbRoot 'Chat-Session-Agent-Mk5.ps1') -Destination $tool
    Copy-Item -Recurse -LiteralPath (Join-Path $script:HbRoot 'src') -Destination $tool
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
        CHATQ_CLAUDE = (Join-Path $script:HbRoot 'tests\fake-claude.cmd'); CHATQ_CODEX = (Join-Path $bin 'no-such-codex.exe')
        CHATQ_PANEL_DRIVE = (Join-Path $data 'drive')
    }
    if ($Env) { foreach ($k in $Env.Keys) { $env1[$k] = [string]$Env[$k] } }
    $rig = [pscustomobject]@{ Name = $Name; Sb = $sb; Root = $root; Tool = $tool; Data = $data; Bin = $bin; Work = $work; Claude = $sb.Claude
        Env = $env1; CodeCalls = $calls; Host = $null; Ov = $null; Procs = [System.Collections.ArrayList]::new() }
    $null = $script:HbRigs.Add($rig)
    $rig
}

function Get-HbKids([int]$ParentId) {
    @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$ParentId" -ErrorAction SilentlyContinue)
}

# the host started, the panel it spawned drawn; the handle is the kit's for the
# host, PanelPid the panel's own
function Start-HbHost {
    param($Rig, [hashtable]$State)
    $exe = Get-HbExe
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
        if ($k -like 'FAKE_*' -or $k -in 'CHATQ_ENGINE', 'CHATQ_CHATQD', 'CHATQ_RUST_HOST', 'CHATQ_OVERLAY', 'CHATQ_ROLE', 'CHATQ_EDITOR', 'CHATQ_PANEL_SCENE', 'CHATQ_CONSOLE', 'CHATQ_CONSOLE_DRIVE') { $null = $psi.Environment.Remove($k) }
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
        $kid = @(Get-HbKids $p.Id | Where-Object { $_.Name -like 'chatq-overlay*' }) | Select-Object -First 1
        if ($kid) { $ov.PanelPid = [int]$kid.ProcessId }
        $u = Get-LiveUi $ov
        if ($u -and $u.drawn -and $ov.PanelPid) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $ov.PanelPid) { throw "no panel child of the host in 45 s; $data\logs" }
    Start-Sleep -Milliseconds 1500
    $ov
}

# a line for the host in overlay-cmd, as the panel writes one
function Add-HbHostCmd($Rig, [string]$Verb) {
    $stamp = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.ffffffZ')
    [IO.File]::AppendAllText((Join-Path $Rig.Data 'overlay-cmd'), "$stamp $Verb`n")
}

function Stop-HbHost {
    param($Rig, [switch]$Kill)
    $p = $Rig.Host
    if ($p -and -not $p.HasExited) {
        if (-not $Kill) { Add-HbHostCmd $Rig 'stop' }
        if ($Kill -or -not $p.WaitForExit(10000)) { try { $p.Kill() } catch {} }
    }
    if ($p) { foreach ($k in @(Get-HbKids $p.Id)) { try { Stop-Process -Id $k.ProcessId -Force -ErrorAction Stop } catch {} } }
    if ($Rig.Ov -and $Rig.Ov.PanelPid) { try { Stop-Process -Id $Rig.Ov.PanelPid -Force -ErrorAction Stop } catch {} }
    $Rig.Host = $null
}

function Remove-HbRig {
    param($Rig)
    Stop-HbHost $Rig
    try { Stop-HbWatcher $Rig } catch {}
    foreach ($q in @($Rig.Procs)) { try { if (-not $q.HasExited) { $q.Kill() } } catch {} }
    $Rig.Procs.Clear()
}

function Stop-HbAll { foreach ($r in @($script:HbRigs)) { try { Remove-HbRig $r } catch {} }; $script:HbRigs.Clear() }

function Get-HbSnap($Rig) {
    $f = Join-Path $Rig.Data 'overlay.json'
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

function Get-HbConfig($Rig) {
    $f = Join-Path $Rig.Data 'config.json'
    try { (Read-LiveFile $f) | ConvertFrom-Json } catch { $null }
}

# a log of the rig's data\logs, whole ('' while there is none): overlay.log is the host's, overlay-panel.log the panel's, watcher.log the tool's
function Get-HbLog($Rig, [string]$Name = 'overlay.log') {
    $f = Join-Path $Rig.Data "logs\$Name"
    if (-not (Test-Path -LiteralPath $f)) { return '' }
    try { Read-LiveFile $f } catch { '' }
}

function Get-HbLogCount($Rig, [string]$Regex, [string]$Name = 'overlay.log') {
    @((Get-HbLog $Rig $Name) -split "`r?`n" | Where-Object { $_ -match $Regex }).Count
}


# polls { } until true; $true or $false. The names are odd on purpose: the { } sees this function's variables first.
function Wait-HbFor {
    param([scriptblock]$Cond, [int]$Timeout = 8000)
    $hbWatch = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $hbGot = $false
        try { $hbGot = [bool](& $Cond) } catch { $hbGot = $false }
        if ($hbGot) { return $true }
        if ($hbWatch.ElapsedMilliseconds -ge $Timeout) { return $false }
        Start-Sleep -Milliseconds 150
    }
}

# Send-LiveDrive, but a read of the drive file the panel is just deleting is the panel taking it
function Send-HbDrive {
    param($Ov, $Line, [int]$SettleMs = 400)
    try { Send-LiveDrive $Ov $Line -SettleMs $SettleMs }
    catch { Start-Sleep -Milliseconds 400; -not (Test-Path -LiteralPath $Ov.Drive) }
}

# one Claude transcript in the rig's home, as Claude Code writes it
function New-HbChat {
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

# a chat the usage limit cut off: the synthetic record Claude Code ends the turn with, its reset -ResetMin minutes from now (negative: past)
function New-HbCutOffChat {
    param($Rig, [string]$Title, [string]$Folder, [double]$ResetMin = -10)
    $c = New-HbChat $Rig $Title $Folder 90
    $r = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = [guid]::NewGuid().ToString()
        message = [ordered]@{ model = '<synthetic>'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = "You've hit your session limit" }) }
        quotaLimits = [ordered]@{ status = 'rejected'; resetsAt = [DateTimeOffset]::UtcNow.AddMinutes($ResetMin).ToUnixTimeSeconds(); rateLimitType = 'five_hour' }
        error = 'rate_limit'; isApiErrorMessage = $true; sessionId = $c.Id; cwd = $c.Cwd
        timestamp = (Get-Date).ToUniversalTime().AddMinutes(-60).ToString('o') }
    [IO.File]::AppendAllText($c.Path, ((ConvertTo-Json $r -Compress -Depth 8) + "`n"))
    (Get-Item -LiteralPath $c.Path).LastWriteTime = (Get-Date).AddMinutes(-60)
    $c
}

# a ping.exe copy under a name, kept alive: the stand-in for a claude process or a VS Code window's host
function Start-HbFakeProc {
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
function Set-HbSession {
    param($Rig, $Chat, $Proc, [string]$Status, [string]$Entry = 'cli', [string]$Kind = 'interactive', [double]$SecondsAgo = 0)
    $began = [DateTimeOffset]::new($Proc.StartTime).ToUnixTimeMilliseconds()
    $at = [DateTimeOffset]::UtcNow.AddSeconds(-$SecondsAgo).ToUnixTimeMilliseconds()
    $o = [ordered]@{ pid = $Proc.Id; sessionId = $Chat.Id; cwd = $Chat.Cwd; status = $Status; kind = $Kind; entrypoint = $Entry
        startedAt = $began; procStart = [string]$Proc.StartTime.ToFileTimeUtc(); updatedAt = $at; statusUpdatedAt = $at; version = '2.1.0' }
    [IO.File]::WriteAllText((Join-Path (Join-Path $Rig.Claude 'sessions') "$($Proc.Id).json"), (ConvertTo-Json $o -Compress))
}

# data/open-tabs/<pid>.json as the extension writes it: { v, pid, started, window, folders, tabs }
function Write-HbTabs {
    param($Rig, $Proc, $Chats, [string[]]$Folders, [string]$Window = 'fake window')
    $dir = Join-Path $Rig.Data 'open-tabs'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $tabs = @($Chats | Where-Object { $_ } | ForEach-Object { [ordered]@{ sessionId = $_.Id; cwd = $_.Cwd; label = $_.Title } })
    $fold = if ($Folders) { @($Folders) } else { @($Chats | Where-Object { $_ } | ForEach-Object { $_.Cwd } | Select-Object -Unique) }
    $o = [ordered]@{ v = 1; pid = $Proc.Id; started = [DateTimeOffset]::new($Proc.StartTime).ToUnixTimeMilliseconds(); window = $Window; folders = $fold; tabs = $tabs }
    $f = Join-Path $dir "$($Proc.Id).json"
    [IO.File]::WriteAllText("$f.tmp", (ConvertTo-Json $o -Depth 6))
    Move-Item -LiteralPath "$f.tmp" -Destination $f -Force
    $f
}

# a chat's row in the host's snapshot: @{ List; Row; Index }, or $null
function Get-HbRow {
    param($Rig, [string]$SessionId)
    $s = Get-HbSnap $Rig
    if (-not $s) { return $null }
    foreach ($l in 'rows', 'recent', 'recentMore') {
        $i = 0
        foreach ($r in @($s.$l)) { if ($r -and [string]$r.sessionId -eq $SessionId) { return [pscustomobject]@{ List = $l; Row = $r; Index = $i } }; $i++ }
    }
    $null
}

# the tool's Windows PowerShell run on the rig (a child of this script, the rig's env), output returned
function Invoke-HbPs {
    param($Rig, [string]$Name, [string]$Command, [int]$TimeoutSec = 90, [switch]$Pwsh)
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

# every process that is a descendant of the host now (name, pid, parent)
function Get-HbTree($Rig) {
    $all = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue)
    $mine = [System.Collections.Generic.HashSet[int]]::new()
    $null = $mine.Add([int]$Rig.Host.Id)
    $grew = $true
    while ($grew) {
        $grew = $false
        foreach ($p in $all) { if ($mine.Contains([int]$p.ParentProcessId) -and $mine.Add([int]$p.ProcessId)) { $grew = $true } }
    }
    @($all | Where-Object { $mine.Contains([int]$_.ProcessId) -and $_.ProcessId -ne $Rig.Host.Id })
}

# the host up with these chats listed: waits for the snapshot to carry them all (rows, recent or more)
function Wait-HbChats {
    param($Rig, $Chats, [int]$Timeout = 40000)
    Wait-HbFor { $ok = $true; foreach ($c in @($Chats)) { if (-not (Get-HbRow $Rig $c.Id)) { $ok = $false } }; $ok } $Timeout
}

# hover a row and wait for its chip
function Send-HbHoverChip {
    param($Ov, [string]$Key)
    $null = Send-HbDrive $Ov "hover $Key" -SettleMs 300
    Wait-HbFor { (Get-LiveUi $Ov).drawn.chip -eq $Key } 6000
}

# ---- usage stand-ins ---------------------------------------------------------

# config.json's overlay.<key> set (the file a person edits, or chatoverlay writes)
function Set-HbOverlayConfig {
    param($Rig, [hashtable]$Set)
    $f = Join-Path $Rig.Data 'config.json'
    $o = (Read-LiveFile $f) | ConvertFrom-Json
    foreach ($k in $Set.Keys) {
        if ($o.overlay.PSObject.Properties[$k]) { $o.overlay.$k = $Set[$k] } else { $o.overlay | Add-Member -NotePropertyName $k -NotePropertyValue $Set[$k] }
    }
    [IO.File]::WriteAllText($f, ($o | ConvertTo-Json -Depth 8))
}

# Claude Code's own copy of the usage, <claude home>\.claude.json cachedUsageUtilization: a 5 h and a week window
function Set-HbClaudeCache {
    param($Rig, [int]$Percent = 33, [int]$WeekPercent = 12, [double]$AgeSec = 20)
    $fetched = [DateTimeOffset]::UtcNow.AddSeconds(-$AgeSec).ToUnixTimeMilliseconds()
    $o = [ordered]@{ userID = 'x'; cachedUsageUtilization = [ordered]@{ fetchedAtMs = $fetched; utilization = [ordered]@{ limits = @(
                    [ordered]@{ kind = 'session'; percent = $Percent; resets_at = [DateTime]::UtcNow.AddHours(3).ToString('o') }
                    [ordered]@{ kind = 'weekly_all'; percent = $WeekPercent; resets_at = [DateTime]::UtcNow.AddDays(4).ToString('o') }) } } }
    [IO.File]::WriteAllText((Join-Path $Rig.Claude '.claude.json'), (ConvertTo-Json $o -Depth 8))
}

# Claude Code's login file, <claude home>\.credentials.json: -ExpiredMin minutes ago (default), or valid for an hour (-Valid)
function Set-HbCreds {
    param($Rig, [switch]$Valid, [double]$ExpiredMin = 30)
    $at = if ($Valid) { [DateTimeOffset]::UtcNow.AddHours(1).ToUnixTimeMilliseconds() } else { [DateTimeOffset]::UtcNow.AddMinutes(-$ExpiredMin).ToUnixTimeMilliseconds() }
    $o = [ordered]@{ claudeAiOauth = [ordered]@{ accessToken = 'sk-test-not-a-token'; refreshToken = 'x'; expiresAt = $at } }
    [IO.File]::WriteAllText((Join-Path $Rig.Claude '.credentials.json'), (ConvertTo-Json $o -Depth 4))
}

# a Codex rollout with a rate_limits snapshot (what Codex writes after a turn), $CODEX_HOME\sessions\y\m\d\rollout-*.jsonl
function Add-HbCodexRollout {
    param($Rig, [int]$Primary = 41, [int]$Secondary = 9)
    $dir = Join-Path $Rig.Root 'codex\sessions\2026\12\01'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $now = [DateTimeOffset]::UtcNow
    $rec = [ordered]@{ timestamp = $now.AddMinutes(-2).ToString('o'); type = 'event_msg'; payload = [ordered]@{ type = 'token_count'; rate_limits = [ordered]@{
                primary = [ordered]@{ used_percent = $Primary; window_minutes = 300; resets_at = $now.AddHours(3).ToUnixTimeSeconds() }
                secondary = [ordered]@{ used_percent = $Secondary; window_minutes = 10080; resets_at = $now.AddDays(4).ToUnixTimeSeconds() } } } }
    $f = Join-Path $dir 'rollout-2026-12-01T00-00-00-test.jsonl'
    [IO.File]::WriteAllText($f, ((ConvertTo-Json $rec -Compress -Depth 8) + "`n"))
    $f
}

# a gh that answers `gh api copilot_internal/user` after -WaitSec seconds; the argument lines go to bin\gh-calls.txt. -Fail: not logged in.
function Set-HbFakeGh {
    param($Rig, [int]$WaitSec = 0, [int]$Used = 30, [switch]$Fail)
    $calls = Join-Path $Rig.Bin 'gh-calls.txt'
    $json = Join-Path $Rig.Bin 'gh-answer.json'
    $ans = [ordered]@{ quota_reset_date = '2026-12-31'; quota_snapshots = [ordered]@{ premium_interactions = [ordered]@{ entitlement = 300; percent_remaining = (100 - $Used); unlimited = $false } } }
    [IO.File]::WriteAllText($json, (ConvertTo-Json $ans -Depth 6 -Compress))
    $lines = @('@echo off', "echo %* >> `"$calls`"")
    if ($Fail) { $lines += 'echo To get started with GitHub CLI, please run:  gh auth login 1>&2'; $lines += 'exit /b 4' }
    else {
        if ($WaitSec -gt 0) { $lines += "ping -n $($WaitSec + 1) 127.0.0.1 >nul" }
        $lines += "type `"$json`""
    }
    $cmd = Join-Path $Rig.Bin 'gh.cmd'
    [IO.File]::WriteAllText($cmd, (($lines -join "`r`n") + "`r`n"), [Text.Encoding]::ASCII)
    $Rig.Env['CHATQ_GH'] = $cmd
    $cmd
}

# a codex that is 0.200.0 and answers account/rateLimits/read over app-server's JSON lines after -WaitSec seconds
function Set-HbFakeCodex {
    param($Rig, [int]$WaitSec = 0, [int]$Used = 55, [int]$ResetSec = 0)
    $calls = Join-Path $Rig.Bin 'codex-calls.txt'
    $ps1 = Join-Path $Rig.Bin 'fake-codex.ps1'
    # the 5 h window's reset: 2 h on, or -ResetSec seconds after each answer is asked for (a reset that passes while the host runs)
    $reset = if ($ResetSec -gt 0) { "[DateTimeOffset]::UtcNow.AddSeconds($ResetSec).ToUnixTimeSeconds()" } else { [DateTimeOffset]::UtcNow.AddHours(2).ToUnixTimeSeconds() }
    $reset2 = [DateTimeOffset]::UtcNow.AddDays(3).ToUnixTimeSeconds()
    $body = @"
`$ErrorActionPreference = 'Stop'
Add-Content -LiteralPath '$calls' -Value ('app-server ' + (Get-Date -Format o))
while (`$true) {
    `$l = [Console]::In.ReadLine()
    if (`$null -eq `$l) { break }
    if (`$l -match '"method"\s*:\s*"initialize"') { [Console]::Out.WriteLine('{"id":0,"result":{"userAgent":"fake"}}'); [Console]::Out.Flush() }
    if (`$l -match 'account/rateLimits/read') {
        Start-Sleep -Seconds $WaitSec
        `$r1 = $reset
        [Console]::Out.WriteLine('{"id":1,"result":{"rateLimits":{"planType":"plus","primary":{"usedPercent":$Used,"windowDurationMins":300,"resetsAt":' + `$r1 + '},"secondary":{"usedPercent":8,"windowDurationMins":10080,"resetsAt":$reset2}}}}')
        [Console]::Out.Flush()
        break
    }
}
"@
    [IO.File]::WriteAllText($ps1, $body)
    $cmd = Join-Path $Rig.Bin 'codex.cmd'
    $lines = @('@echo off', "if `"%1`"==`"--version`" (echo codex-cli 0.200.0& exit /b 0)",
        "powershell -NoProfile -ExecutionPolicy Bypass -File `"$ps1`" %*")
    [IO.File]::WriteAllText($cmd, (($lines -join "`r`n") + "`r`n"), [Text.Encoding]::ASCII)
    $Rig.Env['CHATQ_CODEX'] = $cmd
    $cmd
}

# header.usage entries of the snapshot (provider, status, windows, at, source)
function Get-HbUsage($Rig) {
    $s = Get-HbSnap $Rig
    if (-not $s -or -not $s.header) { return @() }
    @($s.header.usage | Where-Object { $_ })
}

function Get-HbUsageOf($Rig, [string]$Provider) { Get-HbUsage $Rig | Where-Object { $_.provider -eq $Provider } | Select-Object -First 1 }

# the snapshot polled every 100 ms for -Ms: the statuses a provider's gauge showed in order, whether ui.spin came on, usageWhy
function Watch-HbUsage {
    param($Rig, [string]$Provider = 'Claude', [int]$Ms = 6000)
    $seen = [System.Collections.Generic.List[string]]::new()
    $spin = $false
    $why = ''
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ($t.ElapsedMilliseconds -lt $Ms) {
        $s = Get-HbSnap $Rig
        if ($s) {
            $e = @($s.header.usage | Where-Object { $_ -and $_.provider -eq $Provider }) | Select-Object -First 1
            $st = if ($e) { [string]$e.status } else { '(none)' }
            $key = $st -replace '\d\d:\d\d:\d\d', 'HH:mm:ss' -replace '\d\d:\d\d$', 'HH:mm'
            if ($seen.Count -eq 0 -or $seen[$seen.Count - 1] -ne $st) { $seen.Add($st) }
            if ($s.ui -and $s.ui.spin) { $spin = $true }
            if ($s.header.usageWhy) { $why = [string]$s.header.usageWhy }
        }
        Start-Sleep -Milliseconds 100
    }
    [pscustomobject]@{ Seen = @($seen); Spin = $spin; Why = $why }
}

# the gauge's ASK as a person's click does it: the panel's gauge-click verb; it falls back to the verb the click writes when the gauge is not drawn
function Send-HbAsk {
    param($Rig, [string]$Provider = 'claude')
    $ov = $Rig.Ov
    $null = Send-HbDrive $ov "hover usage:$Provider" -SettleMs 100
    $up = Wait-HbFor { (Get-LiveUi $ov).drawn.card -eq "usage:$Provider" } 6000
    $ok = Send-HbDrive $ov "gauge-click $Provider" -SettleMs 200
    $null = Send-HbDrive $ov 'hover -' -SettleMs 100
    $ok -and $up
}

# ---- the reset ask rig ---------------------------------------------------------

# the watcher a Continue starts (data\watcher.pid) and what it ran: ended with the rig
function Stop-HbWatcher($Rig) {
    $f = Join-Path $Rig.Data 'watcher.pid'
    if (-not (Test-Path -LiteralPath $f)) { return }
    $wid = 0
    try { $wid = [int]((Read-LiveFile $f).Trim()) } catch { return }
    if ($wid -le 0) { return }
    foreach ($k in @(Get-HbKids $wid)) { try { Stop-Process -Id $k.ProcessId -Force -ErrorAction Stop } catch {} }
    try { Stop-Process -Id $wid -Force -ErrorAction Stop } catch {}
}

# a line for the console's CHATQ_CONSOLE_DRIVE file, written whole by a rename
function Send-HbConsole($Rig, [string]$Line) {
    $d = $Rig.Env['CHATQ_CONSOLE_DRIVE']
    $null = Wait-HbFor { -not [IO.File]::Exists($d) } 5000
    [IO.File]::WriteAllText("$d.tmp", $Line)
    Move-Item -LiteralPath "$d.tmp" -Destination $d -Force
    $null = Wait-HbFor { -not [IO.File]::Exists($d) } 8000
    Start-Sleep -Milliseconds 300
}

# an element's text as the console writes it for `text <id>`, $null when it never came
function Get-HbConsoleText($Rig, [string]$Id) {
    $f = Join-Path $Rig.Data "drive-text\$Id.txt"
    Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue
    Send-HbConsole $Rig "text $Id"
    $null = Wait-HbFor { [IO.File]::Exists($f) } 4000
    if (-not [IO.File]::Exists($f)) { return $null }
    try { [IO.File]::ReadAllText($f) } catch { $null }
}

# jobs in data\queue, parsed
function Get-HbJobs($Rig) {
    $d = Join-Path $Rig.Data 'queue'
    if (-not (Test-Path -LiteralPath $d)) { return @() }
    @(Get-ChildItem -LiteralPath $d -Filter *.json -File -ErrorAction SilentlyContinue | ForEach-Object { try { (Read-LiveFile $_.FullName) | ConvertFrom-Json } catch { $null } } | Where-Object { $_ })
}

# data\auto\<key>.json answered files, parsed (the .shown marks left out)
function Get-HbAuto($Rig) {
    $d = Join-Path $Rig.Data 'auto'
    if (-not (Test-Path -LiteralPath $d)) { return @() }
    @(Get-ChildItem -LiteralPath $d -Filter *.json -File -ErrorAction SilentlyContinue | ForEach-Object { try { $o = (Read-LiveFile $_.FullName) | ConvertFrom-Json; $o | Add-Member -NotePropertyName File -NotePropertyValue $_.Name -PassThru } catch { $null } } | Where-Object { $_ })
}

# Continue is a PowerShell step of the host, killed at 30 s ("reset ask: helper step ran past 30000 ms"): on a PC short of memory it can be, and it leaves half its work. The answer is then given again on a fresh rig, not on the half-answered one. $Act takes the rig object ($A, or the fresh one).
function Invoke-HbContinue {
    param([string]$Name, $A, [scriptblock]$Act, [int]$Tries = 3)
    $cur = $A
    for ($i = 1; $i -le $Tries; $i++) {
        & $Act $cur
        if (Wait-HbFor { (Get-HbLogCount $cur.Rig 'ask: continued 2') -ge 1 } 100000) { return [pscustomobject]@{ A = $cur; Done = $true; Tries = $i } }
        if ($i -eq $Tries) { break }
        Write-Host "  (the host's step ran past its 30 s on this slow PC; answering again on a fresh rig, try $($i + 1))"
        Stop-HbHost $cur.Rig
        Stop-HbWatcher $cur.Rig
        $cur = Start-HbAskRig "$Name$($i + 1)"
        if (-not $cur.Asked) { break }
    }
    [pscustomobject]@{ A = $cur; Done = $false; Tries = $i }
}

# a host with two chats the 5 h limit cut off six and seven minutes ago, autoContinue ask, up to its ask
function Start-HbAskRig {
    param([string]$Name, [switch]$NoHost)
    $rig = New-HbRig $Name @{ recent = 5 } @{ autoContinue = 'ask' } @{ CHATQ_CONSOLE = 'native'; CHATQ_CONSOLE_NOSYNC = '1' }
    $rig.Env['CHATQ_CONSOLE_DRIVE'] = Join-Path $rig.Data 'console-drive'
    Set-HbClaudeCache $rig 33 12
    $c1 = New-HbCutOffChat $rig 'ask one' 'ka' -6
    $c2 = New-HbCutOffChat $rig 'ask two' 'kb' -7
    $o = [pscustomobject]@{ Rig = $rig; C1 = $c1; C2 = $c2; Ov = $null; Asked = $false }
    if (-not $NoHost) {
        $o.Ov = Start-HbHost $rig @{ disguise = $true }
        $o.Asked = Wait-HbFor { (Get-HbLogCount $rig 'ask: 2 cut-off chats can continue') -ge 1 } 40000
        $null = Wait-HbFor { (Get-LiveUi $o.Ov).drawn.items -contains 'ask' } 10000
    }
    $o
}

# ---- scenarios --------------------------------------------------------------

$sc = [ordered]@{}

# where the panel-open wait is spent, per chat state
$sc['open-wait-logs.1'] = @{ What = 'five opens from the tiles (idle with tab, idle without, other window, busy turn, the same twice): the panel''s ended-after line, watcher.log''s show (chip) line, the step that holds the wait'; Run = {
        $id = 'open-wait-logs.1'
        $rig = New-HbRig 'open' @{ recent = 5 }
        # the chats: a has a tab and a live process in window A; b a live process and no tab; c a tab in window B while its process lives under A's folder; d a print-mode claude going into it (a busy turn); e is a again
        $ca = New-HbChat $rig 'open a tab' 'oa' 20
        $cb = New-HbChat $rig 'open b no tab' 'ob' 21
        $cc = New-HbChat $rig 'open c other window' 'oc' 22
        $cd = New-HbChat $rig 'open d busy turn' 'od' 23
        $winA = Start-HbFakeProc $rig 'nodehostA'
        $winB = Start-HbFakeProc $rig 'nodehostB'
        $pa = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $ca $pa 'idle' 'claude-vscode'
        $pb = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $cb $pb 'idle' 'claude-vscode'
        $pc = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $cc $pc 'idle' 'claude-vscode'
        $pd = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $cd $pd 'busy' 'sdk-cli'
        $null = Write-HbTabs $rig $winA @($ca) -Window 'window A'
        $null = Write-HbTabs $rig $winB @($cc) -Window 'window B' -Folders @((Join-Path $rig.Work 'elsewhere'))
        $ov = Start-HbHost $rig @{ disguise = $true }
        $listed = Wait-HbChats $rig @($ca, $cb, $cc, $cd)
        Check $id $listed "the host lists the five chat states: $((@($ca, $cb, $cc, $cd) | ForEach-Object { $r = Get-HbRow $rig $_.Id; if ($r) { "$($_.Title)=$($r.List)/$($r.Row.status)" } else { "$($_.Title)=missing" } }) -join ', ')"
        $steps = @(@('idle with a tab', $ca), @('idle without a tab', $cb), @('in another window', $cc), @('a busy turn', $cd), @('the same twice', $ca))
        $got = @()
        foreach ($s in $steps) {
            $c = $s[1]
            $sid8 = $c.Id.Substring(0, 8)
            $beforeP = [regex]::Matches((Get-HbLog $rig 'overlay-panel.log'), "open: $sid8 ended").Count
            $beforeW = [regex]::Matches((Get-HbLog $rig 'watcher.log'), "show \(chip\) ${sid8}:").Count
            $chip = Send-HbHoverChip $ov $c.Key
            if (-not $chip) { Check $id $false "$($s[0]): the chip did not come on $($c.Key); drawn.chip '$((Get-LiveUi $ov).drawn.chip)'"; continue }
            $null = Send-HbDrive $ov 'click open' -SettleMs 300
            $ended = Wait-HbFor { [regex]::Matches((Get-HbLog $rig 'overlay-panel.log'), "open: $sid8 ended").Count -gt $beforeP } 180000
            $null = Wait-HbFor { [regex]::Matches((Get-HbLog $rig 'watcher.log'), "show \(chip\) ${sid8}:").Count -gt $beforeW } 5000
            $pl = @((Get-HbLog $rig 'overlay-panel.log') -split "`r?`n" | Where-Object { $_ -match "open: $sid8 ended" })[-1]
            $wl = @((Get-HbLog $rig 'watcher.log') -split "`r?`n" | Where-Object { $_ -match "show \(chip\) ${sid8}:" })[-1]
            $m1 = [regex]::Match([string]$pl, "ended (-?\d+) after (\d+) ms")
            $m2 = [regex]::Match([string]$wl, "show \(chip\) ${sid8}: (.*?) -> (\S+) in (\d+) ms \((.*)\)")
            $laps = [ordered]@{}
            if ($m2.Success) { foreach ($p in ($m2.Groups[4].Value -split ', ')) { $kv = $p -split ' '; if ($kv.Count -eq 2) { $laps[$kv[0]] = [int]$kv[1] } } }
            $top = if ($laps.Count) { ($laps.GetEnumerator() | Sort-Object { $_.Value } -Descending | Select-Object -First 1) } else { $null }
            $got += , @($s[0], $m1.Success, $m2.Success, $laps)
            Check $id ($ended -and $m1.Success -and $m2.Success) "$($s[0]): panel log '$($m1.Value)', watcher.log '$($m2.Groups[2].Value)' in $($m2.Groups[3].Value) ms ($($m2.Groups[4].Value)); the wait is held by '$($top.Key)' ($($top.Value) ms of $($m1.Groups[2].Value))"
            if ($m1.Success -and $m2.Success) {
                Check $id ([int]$m1.Groups[2].Value -ge [int]$m2.Groups[3].Value) "$($s[0]): the child's whole run ($($m1.Groups[2].Value) ms, its process start included) is not shorter than Show-ChatFresh's own ($($m2.Groups[3].Value) ms)"
                # the native chip open (chip.rs) leads its laps with a bare 'native' where Show-ChatFresh writes 'start N'; the lap parser above drops 'native' (no number), so the lead is matched on the raw text
                Check $id (($m2.Groups[4].Value -match '^(native|start \d+)') -and $laps.Contains('find') -and $laps.Contains('live')) "$($s[0]): the line names the steps it went through (native or start, find, live): $($m2.Groups[4].Value)"
            }
            $null = Send-HbDrive $ov 'hover -' -SettleMs 700
            $null = Wait-HbFor { -not (Get-LiveUi $ov).drawn.opening } 20000
        }
        $codeCalls = if (Test-Path -LiteralPath $rig.CodeCalls) { @(Get-Content -LiteralPath $rig.CodeCalls).Count } else { 0 }
        Check $id $true "the fake code.cmd was asked $codeCalls time(s) (what a window switch would have asked of VS Code); the real one is never run (CHATQ_CODE)"
        Check $id ((Get-HbLogCount $rig 'helper step') -eq 0) "overlay.log has no 'helper step' line while the five opens ran"
        Hand $id 'by hand: the extension''s own `ms -` line (its open handler in a real VS Code window with real tabs) and which step of the real window holds the wait; the numbers above are this PC''s with stub chats and a fake code.cmd'
        Hand $id 'by hand: the numbers go into FUTURE_WORK.md (docs/testing-by-hand.md "The open''s wait in the logs") - copy them from the lines above'
        Stop-HbHost $rig } }

# S23 item 6: the gauge's ASK outside a wait, twice within 20 s, with live usage off, Codex's last run, -Print and -UsageView
$sc['panel-usage-refresh.1'] = @{ What = 'the gauge click: live usage off says so, an ask spins and says asking, a second click within 20 s says just asked; Codex says last run; chatoverlay -Print shows Copilot from gh and its time moves; -UsageView bars'; Run = {
        $id = 'panel-usage-refresh.1'
        $rig = New-HbRig 'usage40' @{ liveUsage = $false; codexUsage = $false; antigravityUsage = $false; copilotUsage = $false }
        Set-HbClaudeCache $rig 33 12
        $null = Add-HbCodexRollout $rig 41 9
        Set-HbCreds $rig
        # a slow fake gh: once Copilot is switched on below, the gauge click's ask has it out for 5 s, which is what turns the icon (Claude's own ask meets the expired login and ends at once)
        $null = Set-HbFakeGh $rig 5 30
        # a Claude chat open: the Character view's gauge window draws a card for a provider with a chat open
        $chat = New-HbChat $rig 'usage chat' 'u40' 10
        $pr = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $chat $pr 'idle' 'claude-vscode'
        $ov = Start-HbHost $rig @{ disguise = $false; x = 800; y = 100 }
        $got = Wait-HbFor { (Get-HbUsageOf $rig 'Claude') -and (Get-HbUsageOf $rig 'Codex') } 20000
        $null = Wait-HbFor { (Get-LiveUi $ov).drawn.gauges -contains 'usage:claude' } 15000
        $cl = Get-HbUsageOf $rig 'Claude'; $cx = Get-HbUsageOf $rig 'Codex'
        Check $id $got "the snapshot carries the Claude cache and Codex's rollout: Claude '$($cl.status)' ($($cl.windows.Count) windows), Codex '$($cx.status)'"
        Check $id ([string]$cx.status -match '^last run') "Codex's line says its last run: '$($cx.status)'"
        Check $id ([string]$cl.status -match '^cached') "Claude's own copy says cached: '$($cl.status)'"
        # live usage off: the click answers 'live usage off', nothing asked
        $taken = Send-HbAsk $rig 'claude'
        $w = Watch-HbUsage $rig 'Claude' 4000
        $w2 = Watch-HbUsage $rig 'Claude' 11000
        # (on a slow PC the note can come after the first look: the two looks are one)
        $off = @($w.Seen) + @($w2.Seen)
        Check $id (((Get-HbLogCount $rig 'ui: sent refresh' 'overlay-panel.log') -ge 1) -and ($off -contains 'live usage off')) "live usage off: the click is taken and the gauge says: $($off -join ' | ')"
        Check $id (-not ($w.Spin -or $w2.Spin)) 'live usage off: the refresh icon does not turn'
        Check $id ($w2.Seen[-1] -match '^cached') "10 s on the note is gone: '$($w2.Seen -join ' | ')'"
        # live usage on, the login expired (no network is ever asked): the icon turns, 'asking...'; the second click within 20 s
        Set-HbOverlayConfig $rig @{ liveUsage = $true; copilotUsage = $true }
        Add-HbHostCmd $rig 'reload'
        # the host asks on its own at once; a click inside 20 s of that says 'just asked' and asks nothing, so the click waits it out
        Start-Sleep -Seconds 24
        $w3 = $null
        for ($try = 0; $try -lt 3; $try++) {
            $null = Send-HbAsk $rig 'claude'
            $w3 = Watch-HbUsage $rig 'Claude' 5000
            if ($w3.Spin -or ($w3.Seen -contains 'asking...')) { break }
            Start-Sleep -Seconds 22
        }
        Check $id ($w3.Spin -or ($w3.Seen -contains 'asking...')) "an ask outside a wait: the icon turned ($($w3.Spin)), the gauge said: $($w3.Seen -join ' | ')"
        $null = Send-HbAsk $rig 'claude'
        $w4 = Watch-HbUsage $rig 'Claude' 4000
        Check $id ($w4.Seen -contains 'just asked') "a second click within 20 s says just asked: $($w4.Seen -join ' | ')"
        Check $id ((Get-HbLog $rig) -match 'usage: the login expired') "overlay.log says why nothing was fetched: $(((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'usage:' } | Select-Object -First 1))"
        Stop-HbHost $rig
        Write-Host "TIER0 $id : the words 'checked HH:mm:ss' (10 s after an answer) and 'not asked - wait' (inside a named wait): native/vectors/overlay-usage-live.json (cases checked and not asked - wait) through tests/vectors/overlay-usage-live.ps1 and the usage.rs note tests (cargo test -p chatq-overlay-collect usage)"
        Hand $id 'by hand: "checked HH:mm:ss" after a real answer and "not asked - wait" in a real 429 Retry-After wait: this PC''s expired login never answers and the endpoint is never asked here; Codex''s last run is read from a fake rollout file, Copilot with a real gh login'
        # chatoverlay -Print with gh logged in: Copilot's line, its time moves
        $rig2 = New-HbRig 'usage40-print' @{ liveUsage = $false; copilotUsage = $true; codexUsage = $false; antigravityUsage = $false }
        $null = Set-HbFakeGh $rig2 0 30
        $a = Invoke-HbPs $rig2 'print1' 'chatoverlay -Print'
        $m1 = (Get-Date).ToString('HH:mm')
        while ((Get-Date).ToString('HH:mm') -eq $m1) { Start-Sleep -Milliseconds 500 }
        $b = Invoke-HbPs $rig2 'print2' 'chatoverlay -Print'
        $l1 = @($a.Out -split "`r?`n" | Where-Object { $_ -match '^\s*Copilot' })[0]
        $l2 = @($b.Out -split "`r?`n" | Where-Object { $_ -match '^\s*Copilot' })[0]
        $t1 = [regex]::Match([string]$l1, '(\d\d:\d\d)\s*$').Groups[1].Value
        $t2 = [regex]::Match([string]$l2, '(\d\d:\d\d)\s*$').Groups[1].Value
        Check $id ($a.Exit -eq 0 -and $l1 -match 'premium 30%') "chatoverlay -Print with a logged-in gh shows Copilot: '$($l1 -replace '\s+', ' ')'"
        Check $id ($l2 -match 'premium 30%' -and $t1 -and $t2 -and $t1 -ne $t2) "a minute later its time has moved: '$t1' then '$t2'"
        $c1 = if (Test-Path -LiteralPath (Join-Path $rig2.Bin 'gh-calls.txt')) { @(Get-Content (Join-Path $rig2.Bin 'gh-calls.txt')).Count } else { 0 }
        Check $id ($c1 -ge 1) "gh was asked $c1 time(s) as 'gh api copilot_internal/user' (the fake, never a real gh)"
        $r = Invoke-HbPs $rig2 'bars' 'chatoverlay -UsageView bars'
        Check $id ($r.Exit -eq 0 -and $r.Out -match 'usage as bars') "chatoverlay -UsageView bars said: $(($r.Out -replace '\s+', ' ').Trim())"
        $d = Invoke-HbPs $rig2 'print3' 'chatoverlay -Print'
        Check $id ($d.Out -match '\[#+-*\]' -and $d.Out -match 'premium') "-Print now draws a bar per window: $((@($d.Out -split "`r?`n" | Where-Object { $_ -match 'premium' })[0]) -replace '\s+', ' ')"
        Hand $id 'by hand: Copilot with a real gh login, its figure moving against the real endpoint'
        Stop-HbHost $rig2 } }

# the acting verbs on the real host, each as a person's action comes to it in the panel
$sc['overlay-act-verbs.1'] = @{ What = 'on the Rust host a swiped tile deleted by its red block, a reload ask answered, a setting changed, a row hovered for its card, Cut-off set to Continue: each done as PowerShell did, overlay.log with no helper step line'; Run = {
        $id = 'overlay-act-verbs.1'
        $rig = New-HbRig 'act' @{ recent = 5 } @{ autoContinue = 'ask' }
        $cdel = New-HbChat $rig 'act delete me' 'ad' 40
        $ccard = New-HbChat $rig 'act card chat' 'ac' 20
        $pcard = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $ccard $pcard 'idle' 'claude-vscode'
        $winR = Start-HbFakeProc $rig 'nodehostR'
        $ov = Start-HbHost $rig @{ disguise = $true }
        Check $id (Wait-HbChats $rig @($cdel, $ccard)) "the host lists both chats: $((Get-HbRow $rig $cdel.Id).List), $((Get-HbRow $rig $ccard.Id).List)"
        $sid8 = $cdel.Id.Substring(0, 8)
        # a chat with no process lists as a Recent line, keyed recent:<id>
        $dkey = [string](Get-HbRow $rig $cdel.Id).Row.key
        $null = Wait-HbFor { (Get-LiveUi $ov).drawn.items -contains $dkey } 10000
        # delete: press the line, pull it past the kill distance, let go, click the red block it holds open
        $null = Send-HbDrive $ov "row-press $dkey" -SettleMs 200
        $null = Send-HbDrive $ov "row-move $dkey 70 0" -SettleMs 300
        $null = Send-HbDrive $ov 'row-release' -SettleMs 800
        $null = Send-HbDrive $ov 'bin-click' -SettleMs 300
        $gone = Wait-HbFor { -not (Test-Path -LiteralPath $cdel.Path) } 90000
        $logged = Wait-HbFor { (Get-HbLogCount $rig "delete: $sid8 deleted") -ge 1 } 20000
        Check $id $gone "delete: the swiped chat's transcript is gone from disk after the red block"
        Check $id $logged "delete: overlay.log says 'delete: $sid8 deleted': $(((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'delete' } | Select-Object -First 1))"
        Check $id ((Get-HbLogCount $rig 'ui: sent delete' 'overlay-panel.log') -ge 1) "delete: the panel's log shows the verb it sent ('ui: sent delete')"
        $null = Wait-HbFor { -not ((Get-LiveUi $ov).drawn.items -contains $dkey) } 10000
        $stay = Get-HbRow $rig $cdel.Id
        Check $id (-not ((Get-LiveUi $ov).drawn.items -contains $dkey)) "delete: the panel shows the line gone and keeps it gone (the host's own snapshot still lists it in '$(if ($stay) { $stay.List } else { 'nothing' })', which the panel hides until the host's list drops it)"
        # a reload ask: a window's reload-pending file, answered by the chip's reload
        $pend = Join-Path $rig.Data 'reload-pending'
        New-Item -ItemType Directory -Force $pend | Out-Null
        $started = [DateTimeOffset]::new($winR.StartTime).ToUnixTimeMilliseconds()
        $ask = [ordered]@{ v = 1; pid = $winR.Id; started = $started; window = 'act window'; asks = @([ordered]@{ id = 'r1'; state = 'offered'; say = 'a chat deleted - the chat list still shows it'; text = 'reload to see it'; at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }) }
        [IO.File]::WriteAllText((Join-Path $pend "$($winR.Id).json"), (ConvertTo-Json $ask -Depth 5 -Compress))
        $rkey = "reload:$($winR.Id)"
        $seen = Wait-HbFor { (Get-LiveUi $ov).drawn.items -contains $rkey } 15000
        Check $id $seen "reload: the panel draws the ask as the row $rkey (header.reload: $((Get-HbSnap $rig).header.reload | ConvertTo-Json -Compress))"
        if ($seen) {
            Check $id (Send-HbHoverChip $ov $rkey) 'reload: the chip came on the ask'
            $null = Send-HbDrive $ov 'click reload-go' -SettleMs 300
            $answer = Join-Path $rig.Data "reload-answer\$($winR.Id).json"
            $got = Wait-HbFor { Test-Path -LiteralPath $answer } 120000
            $aj = if ($got) { (Read-LiveFile $answer) | ConvertFrom-Json } else { $null }
            Check $id ($got -and $aj.id -eq 'r1' -and $aj.answer -eq 'reload') "reload: data\reload-answer\$($winR.Id).json says $(if ($aj) { ConvertTo-Json $aj -Compress } else { 'nothing' })"
            $null = Wait-HbFor { (Get-HbLogCount $rig 'reload: reload, to the window of pid') -ge 1 } 10000
            Check $id ((Get-HbLogCount $rig "reload: reload, to the window of pid $($winR.Id)") -ge 1) 'reload: overlay.log says the answer went to the window'
            $null = Send-HbDrive $ov 'hover -' -SettleMs 500
        }
        # a setting: Panel rows 8 from the menu
        $null = Send-HbDrive $ov 'menu rows:8' -SettleMs 500
        $ok = Wait-HbFor { (Get-HbConfig $rig).overlay.maxRows -eq 8 } 120000
        Check $id $ok "setting: Panel rows 8 reached config.json (overlay.maxRows $((Get-HbConfig $rig).overlay.maxRows)), log 'settings: maxRows from the panel' x$(Get-HbLogCount $rig 'settings: maxRows from the panel')"
        # hover for the card
        $null = Send-HbDrive $ov "hover $($ccard.Key)" -SettleMs 500
        $cardf = Join-Path $rig.Data 'card.json'
        $cok = Wait-HbFor { (Test-Path -LiteralPath $cardf) -and ((Read-LiveFile $cardf) -match [regex]::Escape($ccard.Id)) } 120000
        $cj = if (Test-Path -LiteralPath $cardf) { (Read-LiveFile $cardf) | ConvertFrom-Json } else { $null }
        Check $id ($cok -and $cj.key -eq $ccard.Key -and $cj.model) "card: hovering the row wrote data\card.json for it ($(if ($cj) { "key $($cj.key), model: $([bool]$cj.model)" } else { 'no file' }))"
        $null = Send-HbDrive $ov 'hover -' -SettleMs 500
        # Cut-off chats: Continue
        $null = Send-HbDrive $ov 'menu cut:continue' -SettleMs 500
        $ok = Wait-HbFor { (Get-HbConfig $rig).autoContinue -eq 'on' } 120000
        Check $id $ok "cut-off: Settings -> Cut-off chats -> Continue set config.json's autoContinue to '$((Get-HbConfig $rig).autoContinue)'"
        Check $id (Wait-HbFor { (Get-HbLogCount $rig 'auto-continue on from overlay-cmd') -ge 1 } 10000) "cut-off: overlay.log says 'auto-continue on from overlay-cmd'"
        Check $id ((Get-HbLogCount $rig 'helper step') -eq 0) 'overlay.log has no `helper step` line over all five actions'
        Stop-HbHost $rig } }

# S41 items 2, 3: the ask at a real limit's reset - toast, magenta marker, card, the toast's click opening the console
$sc['reset-ask.1'] = @{ What = 'two chats cut off by the 5 h limit, six minutes past its reset: overlay.log says ask: 2 cut-off chats can continue, the toast (ask), the marker and its chip, the toast click opens the console on "limit over at HH:mm - 2 can continue" and answers nothing'; Run = {
        $id = 'reset-ask.1'
        $a = Start-HbAskRig 'ask1'
        $rig = $a.Rig; $ov = $a.Ov
        Check $id $a.Asked "overlay.log says 'ask: 2 cut-off chats can continue': $(((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'ask:' } | Select-Object -First 1))"
        $s = Get-HbSnap $rig
        $ask = $s.header.ask
        Check $id ($ask -and [int]$ask.count -eq 2 -and @($ask.keys).Count -eq 2) "the snapshot's header.ask names both chats: $(if ($ask) { ConvertTo-Json $ask -Compress -Depth 4 } else { 'none' })"
        $st = @($s.rows | Where-Object { $_.sessionId -in $a.C1.Id, $a.C2.Id } | ForEach-Object { [string]$_.status })
        Check $id ($st.Count -eq 2 -and @($st | Where-Object { $_ -eq 'cutoff' }).Count -eq 2) "both chats are rows with the cut-off status (the magenta line): $($st -join ', ')"
        Check $id (Wait-HbFor { (Get-HbLogCount $rig 'ui: balloon ask' 'overlay-panel.log') -ge 1 } 15000) "the toast: overlay-panel.log says 'ui: balloon ask' x$(Get-HbLogCount $rig 'ui: balloon ask' 'overlay-panel.log')"
        $u = Get-LiveUi $ov
        Check $id ($u.drawn.balloon -and $u.drawn.balloon.kind -eq 'ask') "the toast is the panel's balloon of kind ask: title '$($u.drawn.balloon.title)', text '$($u.drawn.balloon.text)'"
        Check $id ($u.drawn.items -contains 'ask') "the banner marker is drawn as the item 'ask' among: $(@($u.drawn.items) -join ', ')"
        # the card: the pointer rests on the marker
        $chip = Send-HbHoverChip $ov 'ask'
        $u = Get-LiveUi $ov
        Check $id ($chip -and @($u.drawn.acts) -contains 'ask-go' -and @($u.drawn.acts) -contains 'ask-leave') "resting on the marker brings its chip with Continue and Leave: chip '$($u.drawn.chip)', acts $(@($u.drawn.acts) -join ',')"
        # the card: the marker's card is up, drawn from header.ask (its count and the two chats' titles)
        $ah = (Get-HbSnap $rig).header.ask
        $titles = @($ah.titles) -join ' / '
        Check $id ([bool]$ah -and [int]$ah.count -eq 2 -and $titles -match 'ask one' -and $titles -match 'ask two' -and [string]$u.drawn.card -eq 'ask') "the card up on the marker is '$($u.drawn.card)' and its data names the count and both chats: count $($ah.count), titles $titles"
        $null = Send-HbDrive $ov 'hover -' -SettleMs 400
        Check $id (-not (Test-Path -LiteralPath (Join-Path $rig.Data 'auto')) -or @(Get-HbAuto $rig).Count -eq 0) 'a hover answers nothing: data\auto holds no answer'
        # the toast's click
        $null = Send-HbDrive $ov 'balloon-click' -SettleMs 500
        Check $id (Wait-HbFor { (Get-HbLogCount $rig 'ui: sent queue-show' 'overlay-panel.log') -ge 1 } 8000) "the toast's click opens the queue: overlay-panel.log 'ui: sent queue-show' x$(Get-HbLogCount $rig 'ui: sent queue-show' 'overlay-panel.log')"
        $list = $null
        $ok = Wait-HbFor { $t = Get-HbConsoleText $rig 'list'; if ($t -match 'can continue') { $script:hbList = $t; $true } else { $false } } 150000
        $list = [string]$script:hbList
        $headLine = @($list -split "`n" | Where-Object { $_ -match 'can continue' }) | Select-Object -First 1
        Check $id $ok "the console opened with the chats listed: $((($list -split "`n") | Where-Object { $_ } | ForEach-Object { ($_ -split "`t")[0..2] -join '/' }) -join ' | ')"
        Check $id ([string]$headLine -match 'limit over at \d\d:\d\d - 2 can continue') "the Cut off header reads 'limit over at HH:mm - 2 can continue': '$(([string]$headLine) -replace "`t", ' | ')'"
        Check $id ($list -match 'ask one' -and $list -match 'ask two') 'and both chats are on the list'
        Check $id (@(Get-HbAuto $rig).Count -eq 0 -and @(Get-HbJobs $rig).Count -eq 0) "opening the console answered nothing: data\auto $(@(Get-HbAuto $rig).Count) file(s), queue $(@(Get-HbJobs $rig).Count) job(s)"
        Check $id ((Get-HbLogCount $rig 'ask: (continued|left)') -eq 0) 'overlay.log has no continued or left line'
        Hand $id 'by hand: the tray icon''s tooltip (CHATQ_NOTRAY here), the real Windows toast, and whether Claude Code continued by itself at the real reset (spike A1)'
        Stop-HbHost $rig } }

# S41 item 4: the marker's chip answers: a parked pointer nothing, Continue queues two jobs, Leave marks two
$sc['reset-ask.2'] = @{ What = 'the chips on the ask marker: a parked pointer answers nothing, Leave marks both answered with no job, Continue queues two jobs, a balloon and two data\auto files'; Run = {
        $id = 'reset-ask.2'
        $a = Start-HbAskRig 'ask2'
        $rig = $a.Rig; $ov = $a.Ov
        Check $id $a.Asked 'the ask is up (overlay.log: ask: 2 cut-off chats can continue)'
        $chip = Send-HbHoverChip $ov 'ask'
        Check $id $chip "the pointer on the marker brings the chip: '$((Get-LiveUi $ov).drawn.chip)', acts $(@((Get-LiveUi $ov).drawn.acts) -join ',')"
        Wait-LiveMs $ov 4000
        Check $id ((Get-HbLogCount $rig 'ask: (continued|left)') -eq 0 -and @(Get-HbAuto $rig).Count -eq 0 -and @(Get-HbJobs $rig).Count -eq 0) 'the pointer parked on the chip for 4 s answers nothing: no log line, no data\auto file, no job'
        Check $id ((Get-HbLogCount $rig 'ui: sent ask-(go|leave)' 'overlay-panel.log') -eq 0) 'and the panel sent no ask-go or ask-leave'
        # Continue: the chip's Continue
        $r = Invoke-HbContinue 'ask2' $a { param($x) $null = Send-HbHoverChip $x.Ov 'ask'; $null = Send-HbDrive $x.Ov 'click ask-go' -SettleMs 400 }
        $a = $r.A; $rig = $a.Rig; $ov = $a.Ov; $done = $r.Done
        Check $id ((Get-HbLogCount $rig 'ui: sent ask-go' 'overlay-panel.log') -ge 1) "Continue: overlay-panel.log 'ui: sent ask-go' x$(Get-HbLogCount $rig 'ui: sent ask-go' 'overlay-panel.log')"
        Check $id $done "overlay.log says: $(((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'ask: continued' } | Select-Object -First 1))"
        $jobs = @(Get-HbJobs $rig)
        $sids = @($jobs | ForEach-Object { [string]$_.sessionId })
        Check $id ($jobs.Count -eq 2 -and $a.C1.Id -in $sids -and $a.C2.Id -in $sids) "two jobs are queued, one per chat: $(@($jobs | ForEach-Object { "#$($_.seq) $($_.kind) $($_.state)" }) -join ', ')"
        $au = @(Get-HbAuto $rig)
        Check $id ($au.Count -eq 2 -and @($au | Where-Object { $_.answer -eq 'continue' }).Count -eq 2) "data\auto holds two answered files: $(@($au | ForEach-Object { "$($_.File) $($_.answer) seq $(@($_.seq) -join ',')" }) -join '; ')"
        Check $id (Wait-HbFor { -not ((Get-HbSnap $rig).header.ask) } 20000) 'the ask is gone from the snapshot, so the marker and the banner are'
        $null = Wait-HbFor { -not ((Get-LiveUi $ov).drawn.items -contains 'ask') } 10000
        Check $id (-not ((Get-LiveUi $ov).drawn.items -contains 'ask')) 'the marker is no longer drawn'
        # a step that ran past the host's 30 s on a slow PC is logged as such and says nothing more: the balloon is only asked of one that finished in time
        $said = Wait-HbFor { (Get-HbLogCount $rig 'ui: balloon' 'overlay-panel.log') -ge 2 } 20000
        $long = (Get-HbLogCount $rig 'reset ask: helper step ran past') -ge 1
        Check $id ($said -or $long) "a balloon said so: overlay-panel.log 'ui: balloon' x$(Get-HbLogCount $rig 'ui: balloon' 'overlay-panel.log')$(if (-not $said -and $long) { ' (the step ran past 30 s on this slow PC, which says nothing more)' })"
        Stop-HbHost $rig
        Stop-HbWatcher $rig
        Hand $id 'by hand: the replies in the ask''s card on the real panel (the golden card-ask-replies.png pins them) and the real toast'
        # Leave: its own run, a fresh ask
        $b = Start-HbAskRig 'ask2leave'
        $rig2 = $b.Rig; $ov2 = $b.Ov
        Check $id $b.Asked 'Leave: the ask is up on a second rig'
        $null = Send-HbHoverChip $ov2 'ask'
        $null = Send-HbDrive $ov2 'click ask-leave' -SettleMs 400
        Check $id (Wait-HbFor { (Get-HbLogCount $rig2 'ask: left 2 as they are') -ge 1 } 120000) "Leave: overlay.log says '$(((Get-HbLog $rig2) -split "`r?`n" | Where-Object { $_ -match 'ask: left' } | Select-Object -First 1))'"
        $au2 = @(Get-HbAuto $rig2)
        Check $id ($au2.Count -eq 2 -and @($au2 | Where-Object { $_.answer -eq 'leave' }).Count -eq 2 -and @(Get-HbJobs $rig2).Count -eq 0) "Leave: two answered files (leave), no job: $(@($au2 | ForEach-Object { "$($_.File) $($_.answer)" }) -join '; '), queue $(@(Get-HbJobs $rig2).Count)"
        Check $id (Wait-HbFor { -not ((Get-HbSnap $rig2).header.ask) } 20000) 'Leave: the ask is gone from the snapshot'
        $st2 = @((Get-HbSnap $rig2).rows | Where-Object { $_.sessionId -in $b.C1.Id, $b.C2.Id } | ForEach-Object { [string]$_.status })
        Check $id ($st2.Count -eq 2 -and @($st2 | Where-Object { $_ -eq 'cutoff' }).Count -eq 2) "Leave: both rows keep the cut-off status (magenta): $($st2 -join ', ')"
        Stop-HbHost $rig2 } }

# S41 item 5: the tray's Continue / Leave and the console's Leave and Continue all
$sc['reset-ask.3'] = @{ What = 'the tray''s Continue N cut-off chats and Leave them, the console''s Leave them (rows stay magenta, nothing queued) and Continue all (still works)'; Run = {
        $id = 'reset-ask.3'
        # the tray's Leave
        $a = Start-HbAskRig 'ask3a'
        $rig = $a.Rig; $ov = $a.Ov
        Check $id $a.Asked 'tray: the ask is up'
        $null = Send-HbDrive $ov 'menu ask-leave' -SettleMs 500
        Check $id (Wait-HbFor { (Get-HbLogCount $rig 'ask: left 2 as they are') -ge 1 } 120000) "tray Leave them: overlay.log says '$(((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'ask: left' } | Select-Object -First 1))'"
        $au = @(Get-HbAuto $rig)
        Check $id ($au.Count -eq 2 -and @($au | Where-Object { $_.answer -eq 'leave' }).Count -eq 2 -and @(Get-HbJobs $rig).Count -eq 0) "tray Leave them: two answered files (leave) and nothing queued: queue $(@(Get-HbJobs $rig).Count)"
        $st = @((Get-HbSnap $rig).rows | Where-Object { $_.sessionId -in $a.C1.Id, $a.C2.Id } | ForEach-Object { [string]$_.status })
        Check $id ($st.Count -eq 2 -and @($st | Where-Object { $_ -eq 'cutoff' }).Count -eq 2) "tray Leave them: the rows stay cut-off (magenta): $($st -join ', ')"
        Stop-HbHost $rig
        # the tray's Continue
        $b = Start-HbAskRig 'ask3b'
        $rig2 = $b.Rig; $ov2 = $b.Ov
        Check $id $b.Asked 'tray: a second ask is up'
        $r2 = Invoke-HbContinue 'ask3b' $b { param($x) $null = Send-HbDrive $x.Ov 'menu ask-go' -SettleMs 500 }
        $b = $r2.A; $rig2 = $b.Rig; $ov2 = $b.Ov; $done2 = $r2.Done
        Check $id $done2 "tray Continue N cut-off chats: overlay.log says '$(((Get-HbLog $rig2) -split "`r?`n" | Where-Object { $_ -match 'ask: continued' } | Select-Object -First 1))'"
        Check $id (@(Get-HbJobs $rig2).Count -eq 2 -and @(Get-HbAuto $rig2).Count -eq 2) "tray Continue: two jobs queued, two answered files: jobs $(@(Get-HbJobs $rig2).Count), auto $(@(Get-HbAuto $rig2).Count)"
        Stop-HbHost $rig2
        Stop-HbWatcher $rig2
        # the console's Leave them
        $c = Start-HbAskRig 'ask3c'
        $rig3 = $c.Rig; $ov3 = $c.Ov
        Check $id $c.Asked 'console: the ask is up'
        $null = Wait-HbFor { (Get-HbLogCount $rig3 'ui: balloon ask' 'overlay-panel.log') -ge 1 } 40000
        $null = Send-HbDrive $ov3 'balloon-click' -SettleMs 500
        $ok = Wait-HbFor { $t = Get-HbConsoleText $rig3 'list'; $t -match 'can continue' } 150000
        Check $id $ok 'console: opened on the Cut off header'
        Send-HbConsole $rig3 'click leave'
        Check $id (Wait-HbFor { (Get-HbLogCount $rig3 'ask: left 2 as they are') -ge 1 } 120000) "console Leave them: overlay.log says '$(((Get-HbLog $rig3) -split "`r?`n" | Where-Object { $_ -match 'ask: left' } | Select-Object -First 1))'"
        $st3 = @((Get-HbSnap $rig3).rows | Where-Object { $_.sessionId -in $c.C1.Id, $c.C2.Id } | ForEach-Object { [string]$_.status })
        Check $id (@(Get-HbJobs $rig3).Count -eq 0 -and $st3.Count -eq 2 -and @($st3 | Where-Object { $_ -eq 'cutoff' }).Count -eq 2) "console Leave them: nothing queued ($(@(Get-HbJobs $rig3).Count)), the rows stay cut-off: $($st3 -join ', ')"
        # then Continue all still works: the Cut off header's button, with the ask answered
        Send-HbConsole $rig3 'click continue-all'
        $okc = Wait-HbFor { @(Get-HbJobs $rig3).Count -ge 2 } 240000
        Check $id $okc "console Continue all, after Leave, still queues the chats: $(@(Get-HbJobs $rig3 | ForEach-Object { "#$($_.seq) $($_.kind)" }) -join ', ')"
        Stop-HbHost $rig3
        Stop-HbWatcher $rig3
        Hand $id 'by hand: the real tray menu''s wording ("Continue N cut-off chats", "Leave them") and a real click on it; the menu pick here is the panel''s own verb' } }

# S41 item 6: the overlay stopped and started again during an ask
$sc['reset-ask.4'] = @{ What = 'the overlay stopped and started again during an ask: no second toast in overlay.log, the banner marker still there'; Run = {
        $id = 'reset-ask.4'
        $a = Start-HbAskRig 'ask4'
        $rig = $a.Rig; $ov = $a.Ov
        Check $id $a.Asked 'the ask is up'
        # the host keeps an event until the panel says it has seen it (overlay-ui.json seen: after the balloon's own time on show, 10 s here), and a next host reads it back: a restart before then shows it again, by design (host/events.rs)
        $null = Wait-HbFor { (Get-HbLogCount $rig 'ui: balloon ask' 'overlay-panel.log') -ge 1 } 40000
        $seenUp = Wait-HbFor { @((Get-LiveUi $ov).seen).Count -ge 1 } 60000
        $n1 = Get-HbLogCount $rig 'ui: balloon ask' 'overlay-panel.log'
        $a1 = Get-HbLogCount $rig 'ask: 2 cut-off chats can continue'
        Check $id ($n1 -ge 1 -and $seenUp) "the first toast was shown and the panel says it has seen it: 'ui: balloon ask' x$n1, overlay-ui.json seen $(@((Get-LiveUi $ov).seen).Count)"
        Start-Sleep -Seconds 4
        Stop-HbHost $rig
        $ov2 = Start-HbHost $rig @{ disguise = $true }
        $null = Wait-HbFor { (Get-LiveUi $ov2).drawn.items -contains 'ask' } 30000
        Wait-LiveMs $ov2 6000
        $n2 = Get-HbLogCount $rig 'ui: balloon ask' 'overlay-panel.log'
        $a2 = Get-HbLogCount $rig 'ask: 2 cut-off chats can continue'
        $stopped = @((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'stop' }).Count
        Check $id (((Get-HbSnap $rig).header.ask) -and [int](Get-HbSnap $rig).header.ask.count -eq 2) "after the restart the snapshot's ask still names both chats (log shows $stopped stop line(s))"
        Check $id ((Get-LiveUi $ov2).drawn.items -contains 'ask') 'the banner marker is drawn again'
        Check $id ($n2 -eq $n1) "no second toast: overlay-panel.log 'ui: balloon ask' x$n1 before, x$n2 after the restart"
        Check $id ($a1 -ge 1 -and $a2 -eq $a1) "overlay.log's 'ask: 2 cut-off chats can continue' x$a1 before, x$a2 after: no fresh offer (the shown marks under data\auto are kept, so the new host does not offer the same chats again)"
        Stop-HbHost $rig } }


# the Rust host's usage: the expired login, gh's Copilot, codex's figures, the processes, the handover
$sc['usage-live.1'] = @{ What = 'with live usage on: an expired login says the login expired, a fake gh fills Copilot, a fake codex fills Codex, gh and codex seen under the host and then gone'; Run = {
        $id = 'usage-live.1'
        $rig = New-HbRig 'usage76' @{ liveUsage = $true; copilotUsage = $true; codexUsage = $true }
        Set-HbClaudeCache $rig 33 12
        Set-HbCreds $rig
        $null = Set-HbFakeGh $rig 8 30
        $null = Set-HbFakeCodex $rig 8 55
        $chat = New-HbChat $rig 'usage live chat' 'u76' 10
        $pr = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $chat $pr 'idle' 'claude-vscode'
        $ov = Start-HbHost $rig @{ disguise = $false; x = 800; y = 100 }
        # the asks are out for 8 s each: gh (cmd.exe running gh.cmd) and codex's app-server (cmd.exe -> powershell fake-codex.ps1) are the host's descendants
        $seenGh = $false; $seenCx = $false; $names = ''
        $t = [Diagnostics.Stopwatch]::StartNew()
        while ($t.ElapsedMilliseconds -lt 30000 -and -not ($seenGh -and $seenCx)) {
            $tree = @(Get-HbTree $rig)
            if (@($tree | Where-Object { [string]$_.CommandLine -match 'gh\.cmd|copilot_internal' }).Count) { $seenGh = $true }
            if (@($tree | Where-Object { [string]$_.CommandLine -match 'fake-codex\.ps1|codex\.cmd|app-server' }).Count) { $seenCx = $true }
            $names = (@($tree | ForEach-Object { $_.Name }) | Select-Object -Unique) -join ', '
            Start-Sleep -Milliseconds 300
        }
        Check $id $seenGh "gh is visible under the host while the Copilot ask runs (tree: $names)"
        Check $id $seenCx "codex app-server is visible under the host while the Codex ask runs (tree: $names)"
        $got = Wait-HbFor { (Get-HbUsageOf $rig 'Copilot') -and (Get-HbUsageOf $rig 'Codex') -and ([string](Get-HbUsageOf $rig 'Codex').status -notmatch 'last run') } 60000
        $cp = Get-HbUsageOf $rig 'Copilot'; $cx = Get-HbUsageOf $rig 'Codex'; $cl = Get-HbUsageOf $rig 'Claude'
        Check $id $got "the snapshot carries both: Copilot '$($cp.status)' ($(@($cp.windows | ForEach-Object { "$($_.label) $($_.percent)%" }) -join ', ')), Codex '$($cx.status)' ($(@($cx.windows | ForEach-Object { "$($_.label) $($_.percent)%" }) -join ', '))"
        Check $id (@($cp.windows | Where-Object { [int]$_.percent -eq 30 }).Count -ge 1) "Copilot fills from gh: premium 30% ($(@($cp.windows | ForEach-Object { "$($_.label) $($_.percent)%" }) -join ', '))"
        Check $id (@($cx.windows | Where-Object { [int]$_.percent -eq 55 }).Count -ge 1) "Codex fills from codex app-server: 5 h at 55% ($(@($cx.windows | ForEach-Object { "$($_.label) $($_.percent)%" }) -join ', '))"
        $null = Wait-HbFor { (Get-HbLogCount $rig 'usage: the login expired') -ge 1 } 40000
        Check $id ((Get-HbLogCount $rig 'usage: the login expired') -ge 1) "the expired login says so: overlay.log '$(((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'usage:' } | Select-Object -First 1))'"
        Check $id ((Get-HbLogCount $rig 'usage: (copilot|codex|gh)') -eq 0) 'no usage failure line for Copilot or Codex'
        Check $id ($cl -and [string]$cl.status) "Claude's gauge still has its words: '$($cl.status)'"
        $gone = Wait-HbFor { $tree = @(Get-HbTree $rig); -not (@($tree | Where-Object { [string]$_.CommandLine -match 'gh\.cmd|copilot_internal|fake-codex\.ps1|codex\.cmd|app-server' }).Count) } 30000
        Check $id $gone "gh and codex are gone from the host's tree once they have answered (tree: $((@(Get-HbTree $rig) | ForEach-Object { $_.Name } | Select-Object -Unique) -join ', '))"
        Check $id ((Get-HbLogCount $rig 'helper step') -eq 0) 'overlay.log has no helper step line'
        $ghCalls = if (Test-Path -LiteralPath (Join-Path $rig.Bin 'gh-calls.txt')) { @(Get-Content (Join-Path $rig.Bin 'gh-calls.txt')).Count } else { 0 }
        Check $id ($ghCalls -ge 1) "the fake gh was asked $ghCalls time(s); the real gh, codex and endpoint never"
        Stop-HbHost $rig
        Hand $id 'by hand: ASK with a real Claude login (spin, update, the real endpoint), a real gh sign-in and a real codex 0.159+'
        Hand $id 'by hand: `cargo test --manifest-path native/overlay/collect/Cargo.toml usage_endpoint -- --ignored` sends one real unauthenticated request to the Claude usage endpoint and expects 401 or 403: a network call, so not run here (rig.Env sets CHATQ_GH, CHATQ_CODEX and an expired login: nothing here leaves this PC)' } }

$sc['usage-live.2'] = @{ What = 'the gauge click asks (asking..., then checked), a second click says just asked, no refresh button or tooltip, a 5 h reset passing asks again, gh and codex gone after, the figures survive a host restart'; Run = {
        $id = 'usage-live.2'
        $rig = New-HbRig 'usage80' @{ liveUsage = $true; copilotUsage = $true; codexUsage = $true }
        Set-HbClaudeCache $rig 33 12
        Set-HbCreds $rig
        $null = Set-HbFakeGh $rig 0 30
        $null = Set-HbFakeCodex $rig 0 55 25
        $chat = New-HbChat $rig 'usage 80 chat' 'u80' 10
        $pr = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $chat $pr 'idle' 'claude-vscode'
        $ov = Start-HbHost $rig @{ disguise = $false; x = 800; y = 100 }
        $null = Wait-HbFor { (Get-HbUsageOf $rig 'Copilot') -and (Get-HbUsageOf $rig 'Codex') -and ([string](Get-HbUsageOf $rig 'Codex').status -notmatch 'last run') } 60000
        $u = Get-LiveUi $ov
        Check $id ((Get-HbLogCount $rig 'usage: (copilot|codex|gh)') -eq 0) "the usage lines show live figures with no usage: failure of their own (Claude's expired login says '$(((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'usage:' } | Select-Object -First 1))')"
        $gauges = @($u.drawn.gauges)
        Write-Host "  (gauges drawn: $($gauges -join ', '))"
        # the gauge click: the Claude gauge is the one drawn (a chat is open); its ask meets the expired login
        Check $id ($gauges -contains 'usage:claude') "the Claude gauge is drawn: $($gauges -join ', ')"
        $null = Send-HbDrive $ov 'hover usage:claude' -SettleMs 400
        $up = Wait-HbFor { if ((Get-LiveUi $ov).drawn.card -ne 'usage:claude') { $null = Send-HbDrive $ov 'hover -' -SettleMs 300; $null = Send-HbDrive $ov 'hover usage:claude' -SettleMs 600 }; (Get-LiveUi $ov).drawn.card -eq 'usage:claude' } 40000
        $uc = Get-LiveUi $ov
        Check $id $up "the pointer on the gauge brings its card: card '$($uc.drawn.card)' (gauges $(@($uc.drawn.gauges) -join ','), chip '$($uc.drawn.chip)')"
        Check $id (-not (@($uc.drawn.acts) -match 'refresh')) 'no refresh button on the card (acts name none)'
        Check $id (-not [string]$uc.drawn.tip) "no tooltip over the gauge (drawn.tip '$($uc.drawn.tip)')"
        $null = Send-HbDrive $ov 'hover -' -SettleMs 300
        # the host's own first ask of Claude was at its start: a click inside 20 s of any ask says just asked
        $null = Wait-HbFor { (Get-HbLogCount $rig 'usage: the login expired') -ge 1 } 60000
        # (the host's own retries can fall inside the 20 s as well on a slow PC: wait and click again)
        for ($try = 1; $try -le 3; $try++) {
            Start-Sleep -Seconds 22
            $null = Send-HbAsk $rig 'claude'
            $w = Watch-HbUsage $rig 'Claude' 5000
            if ($w.Spin -or ($w.Seen -contains 'asking...')) { break }
            Write-Host "  (the click said: $($w.Seen -join ' | '); clicking again, try $($try + 1))"
        }
        Check $id ($w.Spin -or ($w.Seen -contains 'asking...')) "the click asks: the icon turned ($($w.Spin)), the gauge said: $($w.Seen -join ' | ')"
        Check $id ((Get-HbLogCount $rig 'ui: sent refresh' 'overlay-panel.log') -ge 1) "the click's verb reached the host: overlay-panel.log 'ui: sent refresh' x$(Get-HbLogCount $rig 'ui: sent refresh' 'overlay-panel.log')"
        # the first ask must be over (its note is 'asking...' while it is out, and a click then answers 'asking...' again): the second click comes right after it ended
        $null = Wait-HbFor { -not [bool](Get-HbUsageOf $rig 'Claude') -or [string](Get-HbUsageOf $rig 'Claude').status -notmatch 'asking' } 40000
        $null = Send-HbAsk $rig 'claude'
        $w2 = Watch-HbUsage $rig 'Claude' 4000
        Check $id ($w2.Seen -contains 'just asked') "a second click within 20 s says just asked: $($w2.Seen -join ' | ')"
        # a drag on the gauge moves the panel and asks nothing
        $cmdsBefore = Get-HbLogCount $rig 'ui: sent refresh' 'overlay-panel.log'
        $null = Send-HbDrive $ov 'move 40 20' -SettleMs 500
        $cmdsAfter = Get-HbLogCount $rig 'ui: sent refresh' 'overlay-panel.log'
        Check $id ($cmdsAfter -eq $cmdsBefore) "a drag of the panel asks nothing: 'ui: sent refresh' x$cmdsBefore before, x$cmdsAfter after"
        # Codex: its 5 h window resets 25 s after each answer: past it, the host asks again within about 5 s
        $cdx = Join-Path $rig.Bin 'codex-calls.txt'
        $n0 = if (Test-Path -LiteralPath $cdx) { @(Get-Content $cdx).Count } else { 0 }
        $again = Wait-HbFor { (Test-Path -LiteralPath $cdx) -and @(Get-Content $cdx).Count -gt $n0 } 70000
        $n1 = if (Test-Path -LiteralPath $cdx) { @(Get-Content $cdx).Count } else { 0 }
        Check $id $again "a window's reset passing asks again: codex app-server was started $n0 time(s), then $n1"
        $gone = Wait-HbFor { -not (@(Get-HbTree $rig | Where-Object { [string]$_.CommandLine -match 'gh\.cmd|copilot_internal|fake-codex\.ps1|codex\.cmd|app-server' }).Count) } 30000
        Check $id $gone 'and gh and codex are gone from the tree again'
        # the handover: the last figures in overlay.json before the host stops, after a new host starts
        $before = @(Get-HbUsage $rig | ForEach-Object { "$($_.provider):" + (@($_.windows | ForEach-Object { "$($_.label)=$($_.percent)" }) -join '/') }) | Sort-Object
        Stop-HbHost $rig
        $ov2 = Start-HbHost $rig @{ disguise = $false; x = 800; y = 100 }
        $null = Wait-HbFor { (Get-HbUsageOf $rig 'Copilot') -and (Get-HbUsageOf $rig 'Codex') } 60000
        $after = @(Get-HbUsage $rig | ForEach-Object { "$($_.provider):" + (@($_.windows | ForEach-Object { "$($_.label)=$($_.percent)" }) -join '/') }) | Sort-Object
        $cpa = ($after | Where-Object { $_ -like 'Copilot:*' }); $cpb = ($before | Where-Object { $_ -like 'Copilot:*' })
        $cla = ($after | Where-Object { $_ -like 'Claude:*' }); $clb = ($before | Where-Object { $_ -like 'Claude:*' })
        $cxa = [regex]::Match([string]($after | Where-Object { $_ -like 'Codex:*' }), 'week=\d+').Value; $cxb = [regex]::Match([string]($before | Where-Object { $_ -like 'Codex:*' }), 'week=\d+').Value
        Check $id ($cpa -and $cpa -eq $cpb -and $cla -eq $clb -and $cxa -and $cxa -eq $cxb) "a second host start shows the same figures (the Codex 5 h window had reset to 0 by then and is read fresh, so its week is the one compared): before [$($before -join ' ; ')], after [$($after -join ' ; ')]"
        Stop-HbHost $rig
        Hand $id 'by hand: live Claude figures with a real login and the real "checked HH:mm:ss" (the fake codex answers here; Claude''s expired login never does), and the PowerShell host half of the handover (CHATQ_RUST_HOST=0 is ignored on Windows since 0.12.0: see under-way-hold.1)' } }

# a code restart held by under way
$sc['under-way-hold.1'] = @{ What = 'the loader''s version bumped on a running host: the pointer resting on the panel holds the restart (said once), moving it off lets the host restart; CHATQ_RUST_HOST=0 is ignored on Windows since 0.12.0'; Run = {
        $id = 'under-way-hold.1'
        $rig = New-HbRig 'hold' @{ recent = 5 }
        $chat = New-HbChat $rig 'hold chat' 'hd' 10
        $pr = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $chat $pr 'idle' 'claude-vscode'
        $ov = Start-HbHost $rig @{ disguise = $true }
        Check $id (Wait-HbChats $rig @($chat)) "the host lists the chat: $((Get-HbRow $rig $chat.Id).List)"
        $key = [string](Get-HbRow $rig $chat.Id).Row.key
        $null = Send-HbDrive $ov "hover $key" -SettleMs 500
        $loader = Join-Path $rig.Tool 'Chat-Session-Agent-Mk5.ps1'
        $bytes = [IO.File]::ReadAllBytes($loader)
        $bom = $bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF
        $text = [IO.File]::ReadAllText($loader)
        $new = [regex]::Replace($text, '\$script:ChatVersion = ''[^'']*''', '$script:ChatVersion = ''1.3.99''')
        Check $id ($new -ne $text) 'the scratch copy''s loader has its version line bumped to 1.3.99'
        [IO.File]::WriteAllText($loader, $new, (New-Object Text.UTF8Encoding $bom))
        # the host looks at the version every 60 s and holds it 5 s: the pointer is kept on the row meanwhile
        $said = $false
        $t = [Diagnostics.Stopwatch]::StartNew()
        while ($t.ElapsedMilliseconds -lt 200000 -and -not $said) {
            if ($rig.Host.HasExited) { break }
            if (($t.ElapsedMilliseconds % 15000) -lt 1500) { $null = Send-HbDrive $ov "hover $key" -SettleMs 200 }
            $said = (Get-HbLogCount $rig 'the code on disk is 1\.3\.99 - waiting: the panel under way') -ge 1
            Start-Sleep -Milliseconds 500
        }
        Check $id $said "the host logs the wait once the pointer is on the panel: '$(((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'code on disk' } | Select-Object -First 1))' after $([int]($t.ElapsedMilliseconds / 1000)) s"
        Check $id ((Get-HbLogCount $rig 'ui: under way: pointer' 'overlay-panel.log') -ge 1) "overlay-panel.log says 'ui: under way: pointer' x$(Get-HbLogCount $rig 'ui: under way: pointer' 'overlay-panel.log')"
        # held: 25 s on, still one line, the host still up
        $t2 = [Diagnostics.Stopwatch]::StartNew()
        while ($t2.ElapsedMilliseconds -lt 25000) { if (($t2.ElapsedMilliseconds % 10000) -lt 1200) { $null = Send-HbDrive $ov "hover $key" -SettleMs 200 }; Start-Sleep -Milliseconds 500 }
        Check $id ((Get-HbLogCount $rig 'waiting: the panel under way') -eq 1) "the wait is said once: x$(Get-HbLogCount $rig 'waiting: the panel under way')"
        Check $id (-not $rig.Host.HasExited) 'the host is still running, held'
        Check $id ((Get-HbLogCount $rig 'restarting on it') -eq 0) 'no restart line while the pointer rests'
        # the pointer leaves: the host restarts on the new code
        $null = Send-HbDrive $ov 'hover -' -SettleMs 300
        $went = Wait-HbFor { (Get-HbLogCount $rig 'the code on disk is 1\.3\.99 - restarting on it') -ge 1 } 60000
        Check $id $went "moving the pointer off: overlay.log says '$(((Get-HbLog $rig) -split "`r?`n" | Where-Object { $_ -match 'restarting on it' } | Select-Object -First 1))'"
        $ended = $rig.Host.WaitForExit(30000)
        Check $id $ended "the host process ended to restart (exit $(if ($rig.Host.HasExited) { $rig.Host.ExitCode } else { 'still running' }); no exe is staged in bin\1.3.99, so nothing relaunched in this sandbox)"
        Stop-HbHost $rig -Kill
        # CHATQ_RUST_HOST=0: ignored on Windows since 0.12.0, said once a version
        $rig2 = New-HbRig 'hold-ps' @{ recent = 5 } $null @{ CHATQ_RUST_HOST = '0' }
        $r = Invoke-HbPs $rig2 'psnote' 'Write-ChatOverlayPsHostNote'
        $line = @((Get-HbLog $rig2) -split "`r?`n" | Where-Object { $_ -match 'is ignored on Windows since 0\.12\.0' }) | Select-Object -First 1
        Check $id ($r.Exit -eq 0 -and $line -match 'CHATQ_RUST_HOST=0 is ignored on Windows since 0\.12\.0') "not a repeat of the hold (the PowerShell host was removed in 0.12.0): Write-ChatOverlayPsHostNote with CHATQ_RUST_HOST=0 logs '$(([string]$line) -replace '^\S+\s+', '')'"
        Write-Host "TIER0 $id : the 10 minute bound (held 10 min by the panel): cargo test -p chatq-overlay-collect host::life CodeHold and host::tests with code_wait_max 0"
        Hand $id 'by hand: the real 10 minute bound (the loader hold here is 5 s), Win+L clearing the pointer ("ui: nothing under way"), and the headless PowerShell host (obsolete: removed in 0.12.0)' } }

# the memory restart held by the panel
$sc['under-way-hold.2'] = @{ What = 'the memory restart held by the pointer is not reachable headless (due::restart_over wants a run over 60 minutes old and 50 MB over where it settled): printed as TIER0 (the cargo tests) and HAND; asserts nothing itself'; Run = {
        $id = 'under-way-hold.2'
        Write-Host "TIER0 $id : restartMB in config.json holds the Rust host to it: cargo test -p chatq-overlay-collect host::tests restart_mb_in_config_json_holds_the_rust_host_to_it"
        Write-Host "TIER0 $id : a memory restart held past its bound is taken anyway: cargo test -p chatq-overlay-collect host::tests a_memory_restart_held_past_its_bound_is_taken_anyway"
        Write-Host "TIER0 $id : the hold is said once, then goes at its bound: cargo test -p chatq-overlay-collect host::due mem_hold_goes_at_once_with_nothing_under_way_says_a_hold_once_then_goes_at_its_bound"
        Hand $id 'by hand: a run over an hour old and 50 MB over where it settled, with restartMB set to 1 and the pointer resting: "the memory restart is due - waiting: the panel under way", the 10 minute bound, then the restart; put restartMB back. Not reachable headless: a fresh host with restartMB 1 never restarts whether or not the hold works, so no live check here could fail on a regression' } }

# Settings -> Animations
$sc['settings-verbs.1'] = @{ What = 'the setting (a swiped Recent tile as the proxy): Animations On, Off and As Windows by the menu pick anim:<word>: config.json''s overlay.animations, no restart, the tile slides out (on) or goes at once (off), the pick kept across a restart; As Windows only for the branch this PC''s real setting selects; the HUD box slide and quest banner are HAND'; Run = {
        $id = 'settings-verbs.1'
        if (-not ('HbSpi' -as [type])) { Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class HbSpi { [DllImport("user32.dll", SetLastError=true)] public static extern bool SystemParametersInfo(uint a, uint b, ref int c, uint d); }' }
        $v = 1
        $null = [HbSpi]::SystemParametersInfo(0x1042, 0, [ref]$v, 0)
        $winOn = ($v -ne 0)
        $rig = New-HbRig 'anim' @{ recent = 5; animations = 'on' }
        $chats = @(1..4 | ForEach-Object { New-HbChat $rig "anim swipe $_" "an$_" (30 + $_) })
        $ov = Start-HbHost $rig @{ disguise = $true }
        Check $id (Wait-HbChats $rig $chats) "the host lists four Recent chats to swipe: $(@($chats | ForEach-Object { (Get-HbRow $rig $_.Id).List }) -join ', ')"
        $hostPid = $rig.Host.Id; $panelPid = $ov.PanelPid
        # a swipe to the red block and a click on it: whether the row is still drawn the instant it is sent (the 300 ms slide out) or gone at once
        $swipe = {
            param($chat)
            $k = [string](Get-HbRow $rig $chat.Id).Row.key
            $null = Wait-HbFor { (Get-LiveUi $ov).drawn.items -contains $k } 10000
            $null = Send-HbDrive $ov "row-press $k" -SettleMs 150
            $null = Send-HbDrive $ov "row-move $k 70 0" -SettleMs 250
            $null = Send-HbDrive $ov 'row-release' -SettleMs 700
            $null = Send-HbDrive $ov 'bin-click' -SettleMs 0
            $sw = [Diagnostics.Stopwatch]::StartNew()
            while ($sw.ElapsedMilliseconds -lt 8000 -and ((Get-LiveUi $ov).drawn.items -contains $k)) { Start-Sleep -Milliseconds 5 }
            [int]$sw.ElapsedMilliseconds
        }
        $pick = {
            param($word, $cfg)
            $null = Send-HbDrive $ov "menu anim:$word" -SettleMs 500
            $ok = Wait-HbFor { (Get-HbConfig $rig).overlay.animations -eq $cfg } 60000
            $ok -and (-not $rig.Host.HasExited) -and $rig.Host.Id -eq $hostPid -and (Get-Process -Id $panelPid -ErrorAction SilentlyContinue)
        }
        # a slide can only be seen when the poll starts inside its 300 ms: on a loaded PC the drive round trip alone can outlast it, so a "gone at once" reading where a slide is expected is retried on a fresh chat (up to 3 tries); a build that never slides still fails every try
        $slide = {
            param($chat)
            $ms = & $swipe $chat
            for ($try = 2; $try -le 3 -and $ms -lt 250; $try++) {
                $more = New-HbChat $rig "anim retry $try $([guid]::NewGuid().ToString('N').Substring(0, 4))" "ar$try$(Get-Random)" (40 + $try)
                $null = Wait-HbChats $rig @($more)
                $ms = & $swipe $more
            }
            $ms
        }
        $s1 = & $slide $chats[0]
        Check $id ($s1 -ge 250) "On: a swiped tile slides out - still drawn $s1 ms after its delete is sent (the slide and the slot closing take 300 ms)"
        Check $id (& $pick 'off' 'off') "Off: config.json overlay.animations is '$((Get-HbConfig $rig).overlay.animations)', the host (pid $hostPid) and the panel (pid $panelPid) run on, no restart"
        $s2 = & $swipe $chats[1]
        Check $id ($s2 -lt 250) "Off: a swiped tile goes at once - gone $s2 ms after its delete is sent"
        Check $id (& $pick 'windows' 'windows') "As Windows: config.json overlay.animations is '$((Get-HbConfig $rig).overlay.animations)', same host and panel"
        $s3 = if ($winOn) { & $slide $chats[2] } else { & $swipe $chats[2] }
        Check $id (($s3 -ge 250) -eq $winOn) "As Windows: Windows' Animation effects are $(if ($winOn) { 'on' } else { 'off' }) (read, never set), so the tile $(if ($s3 -ge 250) { 'slid out' } else { 'went at once' }) ($s3 ms)"
        Check $id (& $pick 'on' 'on') "On again: config.json overlay.animations is '$((Get-HbConfig $rig).overlay.animations)'"
        $null = & $pick 'off' 'off'
        Check $id ((Get-HbLogCount $rig 'helper step') -eq 0 -and (Get-HbLogCount $rig 'restart') -eq 0) "overlay.log shows no restart and no helper step across the picks ($(Get-HbLogCount $rig 'restart') restart line(s))"
        # the pick kept across a restart
        Stop-HbHost $rig
        $ov = Start-HbHost $rig @{ disguise = $true }
        $chats2 = @(New-HbChat $rig 'anim swipe 5' 'an5' 36)
        $null = Wait-HbChats $rig $chats2
        Check $id ((Get-HbConfig $rig).overlay.animations -eq 'off') "after a restart config.json still says '$((Get-HbConfig $rig).overlay.animations)'"
        $s5 = & $swipe $chats2[0]
        Check $id ($s5 -lt 250) "and the restarted panel wears it: a swiped tile goes at once ($s5 ms)"
        Stop-HbHost $rig
        Hand $id "by hand: the other As Windows branch (this run read Windows' Animation effects as $(if ($winOn) { 'on' } else { 'off' }) and never sets it), the overlay-cmd 'config animations' verb (the pick here is the menu's anim: item), the HUD box's slide and the swiped quest's banner in Character view with Windows' Animation effects off (the tile slide here is only a proxy), the tray's Settings pick, and toggling Windows' own setting" } }

# character size apart from HUD size
$sc['settings-verbs.2'] = @{ What = 'Character view with Character size 50 and HUD size 200, then swapped: config.json''s two sizes, the stage window''s size and top right corner, a PNG of each'; Run = {
        $id = 'settings-verbs.2'
        $rig = New-HbRig 'sizes' @{ recent = 5 }
        $chat = New-HbChat $rig 'size chat' 'sz' 10
        $pr = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $chat $pr 'busy' 'claude-vscode'
        $ov = Start-HbHost $rig @{ disguise = $true; x = 600; y = 120 }
        $null = Wait-HbChats $rig @($chat)
        $null = Send-HbDrive $ov 'menu character-view' -SettleMs 2500
        $u = Wait-LiveUi $ov { param($u) $u.drawn.hud } 15000
        Check $id ([bool]$u) 'Character view is up (drawn.hud)'
        $pshim = [pscustomobject]@{ Pid = $ov.PanelPid }
        $stage = {
            $u = Get-LiveUi $ov
            $p0 = @($u.drawn.pos)[0]
            $w = @(Get-LiveWindows $pshim -Visible | Where-Object { $_.X -eq [int]$p0[0] -and $_.Y -eq [int]$p0[1] }) | Select-Object -First 1
            if (-not $w) { $w = @(Get-LiveWindows $pshim -Visible | Sort-Object { $_.W * $_.H } -Descending) | Select-Object -First 1 }
            $w
        }
        $set = {
            param($ch, $hu)
            $null = Send-HbDrive $ov "menu char:$ch" -SettleMs 1500
            $null = Send-HbDrive $ov "menu hud:$hu" -SettleMs 2500
            $null = Wait-HbFor { $c = (Get-HbConfig $rig).overlay; [int]$c.characterSize -eq $ch -and [int]$c.hudSize -eq $hu } 60000
        }
        $w0 = & $stage
        $right0 = $w0.X + $w0.W; $top0 = $w0.Y
        Check $id ($w0.W -gt 0) "the stage window at 100/100: $(Format-LiveWindow $w0)"
        & $set 50 200
        $c = (Get-HbConfig $rig).overlay
        Check $id ([int]$c.characterSize -eq 50 -and [int]$c.hudSize -eq 200) "config.json says characterSize $($c.characterSize), hudSize $($c.hudSize)"
        $u1 = Get-LiveUi $ov
        $w1 = & $stage
        Check $id ($u1.drawn.hud -and $w1) "Character view still up; the stage window now: $(Format-LiveWindow $w1)"
        Check $id (($w1.X + $w1.W) -eq $right0 -and $w1.Y -eq $top0) "the stage keeps its top right through the change: right edge $($w1.X + $w1.W) (was $right0), top $($w1.Y) (was $top0)"
        $dir = Join-Path $rig.Root 'shots'
        New-Item -ItemType Directory -Force $dir | Out-Null
        $bm1 = Save-LiveCapture $w1.Hwnd (Join-Path $dir 'char50-hud200.png')
        $s1 = Get-LivePixelStats $bm1
        $bm1.Dispose()
        Check $id ($s1.Distinct -ge 4) "the capture char50-hud200.png has content ($($s1.Distinct) colours) in $dir"
        $sz1 = [int]$w1.W * [int]$w1.H
        & $set 200 50
        $c = (Get-HbConfig $rig).overlay
        Check $id ([int]$c.characterSize -eq 200 -and [int]$c.hudSize -eq 50) "swapped: config.json says characterSize $($c.characterSize), hudSize $($c.hudSize)"
        $w2 = & $stage
        Check $id (($w2.X + $w2.W) -eq $right0 -and $w2.Y -eq $top0) "swapped: the stage keeps its top right: right edge $($w2.X + $w2.W), top $($w2.Y): $(Format-LiveWindow $w2)"
        Check $id (([int]$w2.W * [int]$w2.H) -ne $sz1) "the swap changes the stage's size: $($w1.W)x$($w1.H) -> $($w2.W)x$($w2.H)"
        $bm2 = Save-LiveCapture $w2.Hwnd (Join-Path $dir 'char200-hud50.png')
        $bm2.Dispose()
        Stop-HbHost $rig
        Hand $id "by hand: look at the two PNGs under $dir (small character with the bar on its head and large gauges and quests; then the swap) and that the speech box's tail still points at the mouth" } }

# S33 item 37: a stale registry entry
$sc['registry-stale.1'] = @{ What = 'sessions/<pid>.json whose pid is another program (or a claude started later): the chat lists with no state and opens from disk; a live claude lists as a row'; Run = {
        $id = 'registry-stale.1'
        $rig = New-HbRig 'stale' @{ recent = 5 }
        $cs = New-HbChat $rig 'stale other program' 'sa' 15
        $cr = New-HbChat $rig 'stale pid reused' 'sb' 16
        $cc = New-HbChat $rig 'stale control' 'sc' 17
        $po = Start-HbFakeProc $rig 'otherprog'
        Set-HbSession $rig $cs $po 'busy' 'claude-vscode'
        $pr = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $cr $pr 'busy' 'claude-vscode'
        # that claude started an hour after the entry says: the pid was reused
        $f = Join-Path (Join-Path $rig.Claude 'sessions') "$($pr.Id).json"
        $o = (Read-LiveFile $f) | ConvertFrom-Json
        $o.procStart = [string]($pr.StartTime.ToFileTimeUtc() - 36000000000)
        [IO.File]::WriteAllText($f, (ConvertTo-Json $o -Compress))
        $pc = Start-HbFakeProc $rig 'claude'
        Set-HbSession $rig $cc $pc 'idle' 'claude-vscode'
        $ov = Start-HbHost $rig @{ disguise = $true }
        $listed = Wait-HbChats $rig @($cs, $cr, $cc)
        $rs = Get-HbRow $rig $cs.Id; $rr = Get-HbRow $rig $cr.Id; $rc = Get-HbRow $rig $cc.Id
        Check $id $listed "all three chats are listed: other program=$($rs.List), pid reused=$($rr.List), control=$($rc.List)"
        Check $id ($rc.List -eq 'rows' -and $rc.Row.status -eq 'idle') "the control chat, whose pid is a claude of the right start, is a live row: $($rc.List)/$($rc.Row.status)"
        Check $id ($rs.List -eq 'recent' -and [string]$rs.Row.status -ne 'busy') "the chat whose pid is another program lists in recent with no state (status '$($rs.Row.status)', not busy)"
        Check $id ($rr.List -eq 'recent' -and [string]$rr.Row.status -ne 'busy') "the chat whose pid was reused (a claude started later) lists in recent too (status '$($rr.Row.status)')"
        # it opens from disk: the chip's Open on the stale chat
        $sid8 = $cs.Id.Substring(0, 8)
        $beforeW = Get-HbLogCount $rig "show \(chip\) ${sid8}:" 'watcher.log'
        $chip = Send-HbHoverChip $ov ([string]$rs.Row.key)
        Check $id $chip "the pointer on its line brings the chip: '$((Get-LiveUi $ov).drawn.chip)'"
        $null = Send-HbDrive $ov 'click open' -SettleMs 300
        # the panel waits 60 s for the watcher's answer and then logs "no answer after 60 s": on a PC short of memory the watcher's own start can take longer than that
        $null = Wait-HbFor { (Get-HbLogCount $rig "open: $sid8 (ended|no answer)" 'overlay-panel.log') -ge 1 } 90000
        $ended = (Get-HbLogCount $rig "open: $sid8 ended" 'overlay-panel.log') -ge 1
        $slow = (Get-HbLogCount $rig "open: $sid8 no answer" 'overlay-panel.log') -ge 1
        $null = Wait-HbFor { (Get-HbLogCount $rig "show \(chip\) ${sid8}:" 'watcher.log') -gt $beforeW } 240000
        $wl = @((Get-HbLog $rig 'watcher.log') -split "`r?`n" | Where-Object { $_ -match "show \(chip\) ${sid8}:" }) | Select-Object -Last 1
        $why = if ($ended) { "panel log 'open: $sid8 ended'" } elseif ($slow) { "the panel gave up at 60 s while the watcher was still starting (a slow PC), and the watcher answered all the same" } else { 'the panel logged neither' }
        Check $id (($ended -or $slow) -and $wl -match '-> ok') "it opens from disk: $why, watcher.log '$(([string]$wl) -replace '^\S+\s+', '')'"
        Check $id ($wl -notmatch 'error|failed|not found') "and the open did not fail: '$(([string]$wl) -replace '^\S+\s+', '')'"
        Check $id (Test-Path -LiteralPath $cs.Path) 'the transcript is still on disk, untouched'
        $null = Send-HbDrive $ov 'hover -' -SettleMs 300
        Stop-HbHost $rig
        Hand $id 'by hand: ending a real chat''s claude in Task Manager and starting programs until one takes its pid; the by-name and by-start-time checks here are the same two tests registry.rs makes (is_claude_process)' } }

# the pace on a gauge, a chat's context and branch, and the key to the next chat that needs you, from files Claude Code writes
$sc['pace-context-next.1'] = @{ What = 'the real host reads a 5 h window at 62% with 2 h gone, a chat 155k into a window that compacts at 250k and the branch of its folder; two presses of the next chat key open the two waiting chats, the longest wait first'; Run = {
        $id = 'pace-context-next.1'
        $rig = New-HbRig 'pace' @{ recent = 5 }
        Set-HbClaudeCache $rig 62 12
        [IO.File]::WriteAllText((Join-Path $rig.Claude 'settings.json'), '{"autoCompactWindow":250000}')
        $old = New-HbChat $rig 'waits longest' 'pa' 20
        $new = New-HbChat $rig 'waits since' 'pb' 10
        $idle = New-HbChat $rig 'needs nothing' 'pc' 5
        $git = Join-Path $old.Cwd '.git'
        New-Item -ItemType Directory -Force $git | Out-Null
        [IO.File]::WriteAllText((Join-Path $git 'HEAD'), "ref: refs/heads/fix/login`n")
        $a = [ordered]@{ type = 'assistant'; message = [ordered]@{ model = 'claude-opus-5-6'; id = 'm2'; type = 'message'; role = 'assistant'; content = @(@{ type = 'text'; text = 'which one?' }); stop_reason = 'end_turn'
                usage = [ordered]@{ input_tokens = 1000; cache_creation_input_tokens = 4000; cache_read_input_tokens = 149000; output_tokens = 1000 } }
            uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().AddMinutes(-19).ToString('o'); cwd = $old.Cwd; sessionId = $old.Id }
        [IO.File]::AppendAllText($old.Path, ((ConvertTo-Json $a -Compress -Depth 8) + "`n"))
        $win = Start-HbFakeProc $rig 'nodehostA'
        foreach ($x in @(@($old, 'waiting', 900), @($new, 'waiting', 300), @($idle, 'idle', 100))) {
            $p = Start-HbFakeProc $rig 'claude'
            Set-HbSession $rig $x[0] $p $x[1] 'claude-vscode' -SecondsAgo $x[2]
        }
        $null = Write-HbTabs $rig $win @($old, $new, $idle)
        $ov = Start-HbHost $rig @{ disguise = $true }
        $null = Wait-HbChats $rig @($old, $new, $idle)
        $null = Wait-HbFor { (Get-HbRow $rig $old.Id).Row.ctx } 15000
        $r = (Get-HbRow $rig $old.Id).Row
        Check $id ($r.branch -eq 'branch fix/login') "the branch of the chat's folder: '$($r.branch)'"
        Check $id ($r.ctx.used -ge 154000 -and $r.ctx.used -le 155000 -and $r.ctx.ceiling -eq 250000 -and $r.ctx.compacts) "its context: $(ConvertTo-Json $r.ctx -Compress)"
        $null = Wait-HbFor { Get-HbUsageOf $rig 'Claude' } 15000
        $u = Get-HbUsageOf $rig 'Claude'
        Check $id ([bool]$u) "the gauge has its figures: $(ConvertTo-Json $u -Compress -Depth 6)"
        $chip = Send-HbHoverChip $ov $old.Key
        Wait-LiveMs $ov 1500
        $n = 0
        foreach ($w in @(Get-LiveWindows ([pscustomobject]@{ Pid = $ov.PanelPid }) -Visible)) { $n++; (Save-LiveCapture $w.Hwnd (Join-Path $rig.Sb.Shots "window$n.png")).Dispose() }
        Check $id ($chip -and $n -ge 2) "its card is up, $n windows captured"
        $null = Send-HbDrive $ov 'hover -' -SettleMs 700
        foreach ($x in @(@('the longest wait first', $old), @('then the next', $new))) {
            $sid8 = $x[1].Id.Substring(0, 8)
            $null = Send-HbDrive $ov 'hotkey next' -SettleMs 300
            $ok = Wait-HbFor { (Get-HbLogCount $rig "open: $sid8 ended" 'overlay-panel.log') -ge 1 } 60000
            Check $id $ok "$($x[0]): '$($x[1].Title)' opened"
            $null = Wait-HbFor { -not (Get-LiveUi $ov).drawn.opening } 20000
        }
        Check $id ((Get-HbLogCount $rig "open: $($idle.Id.Substring(0, 8))" 'overlay-panel.log') -eq 0) 'the idle chat was not opened'
        Hand $id "by hand: the look of $($rig.Sb.Shots) (amber or red gauge with its mark, the card's context and branch line), and a real press of the chord"
        Stop-HbHost $rig } }


# ---- the end ---------------------------------------------------------------

# the exe found or built once, before any scenario: a build inside one
# outlasts its ping copy standing in for claude (900 s), and the host then
# finds no live chat. Pinned, nothing rebuilds mid-run either.
if (-not $List) { $script:Exe = Get-LiveOverlayExe -Exe $script:Exe }
try { exit (Invoke-LiveScenarios -Script 'overlay-host-b' -Scenarios $sc -Only $Only -List:$List) }
finally { Stop-HbAll }
