<#
Headless stand-ins for TESTING.md's by-hand steps about the watcher, its
alerts and the queue, on stubs and a sandbox (tests/live/real-kit.ps1). Nothing
real is run: no claude/codex/gh/ntfy.sh/Join call, no network beyond 127.0.0.1,
no real mouse or keyboard, never the user's data/, ~/.claude or CHATQ_* values.
Every real call sits behind -Real and prints "HAND <id> : run with -Real (...)"
without it. The sandboxes are wiped at the start of a scenario and left behind
under data/live/real-watch-a/<name>.

    powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\real-watch-a.ps1 [-Only <id>[,<id>]] [-List] [-Real]
    pwsh       -NoProfile -File tests/live/real-watch-a.ps1

The chatqd scenarios need a chatqd built for this checkout's version. One is
built into data/live/real-watch-a-build (cargo build --offline, a debug build
of native/Cargo.toml's chatqd) when none is there or its version is not the
loader's; no cargo means those scenarios say HAND.

  codex-archive.1         a Codex thread archived and unarchived by chatq (codex
                          stub moving the rollout) and one archived "from the panel" (moved
                          by hand) sit in the same archived_sessions layout, and chatrestore
                          brings both back.
  attach-clipboard.1      a prompt tab (CHATQ_EDITOR stub) that gets a pasted image
                          the way VS Code saves it (image.png beside the prompt in
                          data/queue): the job lists +1 file and its prompt links <job
                          id>/image.png.
  chatqd-ntfy-hour.1      the hour's logic, scaled: a real chatqd listening against a
                          loopback fake ntfy - junk refused as format, no failed polls, no
                          false no-ack, clean stop (last.json stopped), the topic in no log,
                          private MB sampled.
  chatqd-ntfy-hour.2      this PC's firewall default for outbound, read only (netsh).
  chatqd-ntfy-hour.3      tests/m3/run-5b.ps1 for the hour against ntfy.sh (-Real gate).
  collect-row-states.1    the three /clear cases of native/vectors/overlay-recent.json
                          replayed through the real Read-ChatOverlayRecentItem.
  collect-row-states.2    the Rust side, cargo test of collect/tests/recent.rs.
  chatqd-throwaway-root.1 a real chatqd on a throwaway root (the sandbox's tool copy
                          and its real native-step.ps1): queue empty, then a queued job picked
                          and run on the stub claude, lock freed, nothing handed over.
  chatqd-throwaway-root.2 chatqd killed (TerminateProcess) while it waits: the next
                          launch decision records one crash strike and goes PowerShell.
  chatqd-throwaway-root.3 the exe's folder renamed (PowerShell, no strike, no alert);
                          the loader bumped with only the new bin/<v>/ (native at the new
                          version, and a real launch there).
  chatqd-throwaway-root.4 a job put off, chatqd waiting: chatqrun -Now runs it,
                          chatqrun -Stop frees the lock.
  chatqd-throwaway-root.5 chatqd killed while the stub claude runs: the stub's own
                          PowerShell ends within 30 s and the next watcher marks the job
                          interrupted.
  chatqd-throwaway-root.6 chatqd's private bytes while it waits (wake touched) and the
                          step's peak while the stub runs.
  chatqd-throwaway-root.7 no visible top-level window from chatqd or its steps while
                          steps run, and chatqd is a GUI-subsystem exe.
  live-alerts-phone.1     Update-ChatqLiveAlerts on planted chats: done once, needs
                          input once after 20 s, a stopped chat none, no repeat.
  live-alerts-phone.2     Update-ChatqUsageAlerts: one heads-up per threshold per window.
  live-alerts-phone.3     quiet hours hold the phone's alerts, the summary goes at
                          the window's end and the overlay's kick within a minute of it.
  live-alerts-ask.1       the reset ask on planted limited chats: row kept, one ask,
                          the 60 s timer, continue, Leave, one phone alert.
  host-soak-hour.1        the hour's soak of the Rust host (-Real gate; the host's
                          children are sampled by overlay-host-a.ps1).
  auto-continue-clock.1   a closed chat is continued a minute after its reset; one
                          open in a VS Code panel waits to reset + 5 min.
  auto-continue-clock.2   a chat held by a terminal's claude is left alone, queued
                          by the next scan once it is gone.

Stays by hand: the real Codex panel, VS Code's own Ctrl+V, the real hour against
ntfy.sh and this PC's firewall GPO, a real Claude /clear, AV prompts, a real
phone, the real clock and a real limit reset.

Artifacts stay under data/live/real-watch-a/. The exit code is the number of FAIL
lines. This file is ASCII.
#>
param([string[]]$Only, [switch]$List, [switch]$Real)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'real-kit.ps1')

$script:WaTarget = 'x86_64-pc-windows-msvc'
$script:WaPs51 = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$script:WaProcs = New-Object System.Collections.ArrayList
$script:WaExe = $null
$script:WaExeWhy = $null

# --- helpers -----------------------------------------------------------------------------

function Set-WaEnv([string]$Name, $Value) {
    if (-not $script:RealEnvSaved) { $script:RealEnvSaved = @{} }
    if (-not $script:RealEnvSaved.ContainsKey($Name)) { $script:RealEnvSaved[$Name] = [Environment]::GetEnvironmentVariable($Name, 'Process') }
    [Environment]::SetEnvironmentVariable($Name, $Value, 'Process')
}

# under pwsh 7 the Windows PowerShell children inherit its PSModulePath and cannot load
# Microsoft.PowerShell.Security (ConvertTo-SecureString): give them their own default
$script:WaModPath5 = (@("$env:USERPROFILE\Documents\WindowsPowerShell\Modules", "$env:ProgramFiles\WindowsPowerShell\Modules", "$env:SystemRoot\System32\WindowsPowerShell\v1.0\Modules") -join ';')

function Invoke-WaPs($sb, [string]$Name, [string]$Command, [int]$TimeoutSec = 120, [hashtable]$Env = @{}) {
    $e = @{} + $Env
    if ($PSVersionTable.PSVersion.Major -ge 6 -and -not $e.ContainsKey('PSModulePath')) { $e['PSModulePath'] = $script:WaModPath5 }
    return (Invoke-RealPs $sb $Name $Command -TimeoutSec $TimeoutSec -Env $e)
}

function Get-WaResult($Run) {
    $m = [regex]::Match([string]$Run.Out, 'RESULT (\{.*\})')
    if ($m.Success) { return ($m.Groups[1].Value | ConvertFrom-Json) }
    return $null
}

function Get-WaWhy($Run) {
    "exit $($Run.Exit) timedOut=$($Run.TimedOut) err: $((([string]$Run.Err) -replace '\s+', ' ').Trim()) out: $((([string]$Run.Out) -replace '\s+', ' ').Trim())"
}

function Read-WaFile([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    try {
        $fs = [System.IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
        try { $sr = New-Object System.IO.StreamReader($fs, [System.Text.Encoding]::UTF8); return $sr.ReadToEnd() } finally { $fs.Dispose() }
    }
    catch { return '' }
}

function Read-WaJson([string]$Path) {
    $t = Read-WaFile $Path
    if (-not $t.Trim()) { return $null }
    try { return ($t | ConvertFrom-Json) } catch { return $null }
}

function Wait-WaUntil([int]$Sec, [scriptblock]$Cond) {
    $end = [DateTime]::UtcNow.AddSeconds($Sec)
    while ([DateTime]::UtcNow -lt $end) {
        if (& $Cond) { return $true }
        Start-Sleep -Milliseconds 200
    }
    return [bool](& $Cond)
}

function Test-WaLockFree([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $true }
    try { $fs = [System.IO.File]::Open($Path, 'Open', 'ReadWrite', 'None'); $fs.Dispose(); return $true } catch { return $false }
}

function Invoke-WaProc([string]$Exe, [string[]]$ArgList, [int]$TimeoutSec = 60) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = (($ArgList | ForEach-Object { '"' + $_ + '"' }) -join ' ')
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $so = $p.StandardOutput.ReadToEndAsync()
    $se = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($TimeoutSec * 1000)) { try { & taskkill /T /F /PID $p.Id *> $null } catch {}; return [pscustomobject]@{ Exit = -1; Out = ''; Err = 'timeout' } }
    $p.WaitForExit()
    return [pscustomobject]@{ Exit = $p.ExitCode; Out = $so.Result; Err = $se.Result }
}

function Get-WaLoaderVersion([string]$ToolDir) {
    $t = [System.IO.File]::ReadAllText((Join-Path $ToolDir 'Chat-Session-Agent-Mk5.ps1'), [System.Text.Encoding]::GetEncoding(28591))
    $m = [regex]::Match($t, '\$script:ChatVersion = ''(\d+\.\d+\.\d+)''')
    if ($m.Success) { return $m.Groups[1].Value }
    return $null
}

# the built chatqd: data/live/real-watch-a-build/target/debug/chatqd.exe, built once for this checkout's version
function Get-WaExe {
    if ($script:WaExe) { return $script:WaExe }
    if ($script:WaExeWhy) { return $null }
    $want = Get-WaLoaderVersion $script:RealRoot
    $buildDir = Join-Path $script:RealRoot 'data\live\real-watch-a-build'
    $exe = Join-Path $buildDir 'target\debug\chatqd.exe'
    $ok = $false
    if (Test-Path -LiteralPath $exe) {
        $v = Invoke-WaProc $exe @('version', '--root', $script:RealRoot) 20
        $ok = ($v.Exit -eq 0 -and $v.Out.Trim() -eq "chatqd $want $script:WaTarget")
    }
    if (-not $ok) {
        $cargo = Get-Command cargo -CommandType Application -EA SilentlyContinue | Select-Object -First 1
        if (-not $cargo) { $script:WaExeWhy = 'no built chatqd for this version and no cargo to build one'; return $null }
        $null = New-Item -ItemType Directory -Path $buildDir -Force
        $b = Invoke-WaProc $cargo.Source @('build', '--offline', '--manifest-path', (Join-Path $script:RealRoot 'native\Cargo.toml'), '-p', 'chatqd', '--target-dir', (Join-Path $buildDir 'target')) 580
        if ($b.Exit -ne 0 -or -not (Test-Path -LiteralPath $exe)) { $script:WaExeWhy = "cargo build failed (exit $($b.Exit)): $((([string]$b.Err) -split "`n" | Select-Object -Last 3) -join ' ')"; return $null }
        $v = Invoke-WaProc $exe @('version', '--root', $script:RealRoot) 20
        if (-not ($v.Exit -eq 0 -and $v.Out.Trim() -eq "chatqd $want $script:WaTarget")) { $script:WaExeWhy = "the built chatqd says '$($v.Out.Trim())', not $want"; return $null }
    }
    $script:WaExe = $exe
    return $exe
}

# a sandbox with the stubs on, the seams file written (capture + spawn), the question hook marked and,
# unless -NoExe, the built chatqd in the tool copy's bin/<version>/<target>/
function New-WaRoot([string]$Name, [string]$NtfyBase, [switch]$NoExe) {
    $sb = New-RealSandbox $Name
    if ($NtfyBase) { $null = Set-RealSeams $sb -NtfyBase $NtfyBase } else { $null = Set-RealSeams $sb }
    Use-RealStubs $sb
    $ver = Get-WaLoaderVersion $sb.Tool
    $null = New-Item -ItemType Directory -Path (Join-Path $sb.Data 'ask') -Force
    [System.IO.File]::WriteAllText((Join-Path $sb.Data 'ask\hook.json'), (@{ version = "$ver-00000000" } | ConvertTo-Json -Compress), (New-Object System.Text.UTF8Encoding $false))
    $exe = $null
    if (-not $NoExe) {
        $src = Get-WaExe
        if ($src) {
            $dir = Join-Path $sb.Tool "bin\$ver\$script:WaTarget"
            $null = New-Item -ItemType Directory -Path $dir -Force
            $exe = Join-Path $dir 'chatqd.exe'
            Copy-Item -LiteralPath $src -Destination $exe
        }
    }
    $sb | Add-Member NoteProperty Ver $ver
    $sb | Add-Member NoteProperty Exe $exe
    $sb | Add-Member NoteProperty Loader (Join-Path $sb.Tool 'Chat-Session-Agent-Mk5.ps1')
    $sb | Add-Member NoteProperty Rec (Join-Path $sb.Out 'fake-record')
    $null = New-Item -ItemType Directory -Path $sb.Rec -Force
    return $sb
}

function Start-WaChatqd($sb) {
    if ($PSVersionTable.PSVersion.Major -ge 6) { Set-WaEnv 'PSModulePath' $script:WaModPath5 }
    $a = @('watch', '--root', $sb.Tool, '--script', $sb.Loader, '--ps', $script:WaPs51)
    $line = ($a | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $p = Start-Process -FilePath $sb.Exe -ArgumentList $line -WindowStyle Hidden -PassThru
    [void]$script:WaProcs.Add($p)
    return $p
}

function Stop-WaProcs {
    foreach ($p in @($script:WaProcs)) {
        try { if (-not $p.HasExited) { & taskkill /T /F /PID $p.Id *> $null } } catch {}
    }
    $script:WaProcs.Clear()
}

# processes whose executable is under a sandbox root (a chatqd a child shell launched)
function Stop-WaSandboxProcs($sb) {
    try {
        foreach ($c in @(Get-CimInstance Win32_Process -EA SilentlyContinue)) {
            if ($c.ExecutablePath -and $c.ExecutablePath.StartsWith($sb.Root, [StringComparison]::OrdinalIgnoreCase)) {
                try { & taskkill /T /F /PID $c.ProcessId *> $null } catch {}
            }
        }
    }
    catch {}
}

function Get-WaDescendants([int]$RootPid) {
    $all = @(Get-CimInstance Win32_Process -EA SilentlyContinue)
    $out = New-Object System.Collections.ArrayList
    $queue = New-Object System.Collections.Queue
    $queue.Enqueue($RootPid)
    while ($queue.Count) {
        $n = $queue.Dequeue()
        foreach ($c in $all) {
            if ([int]$c.ParentProcessId -eq $n -and [int]$c.ProcessId -ne $n) { [void]$out.Add($c); $queue.Enqueue([int]$c.ProcessId) }
        }
    }
    return @($out)
}

function Get-WaJobs($sb) {
    $q = Join-Path $sb.Data 'queue'
    if (-not (Test-Path -LiteralPath $q)) { return @() }
    return @(Get-ChildItem -LiteralPath $q -Filter '*.json' -File | ForEach-Object { Read-WaJson $_.FullName } | Where-Object { $_ -and $_.id } | Sort-Object seq)
}

# a queued job through the PowerShell path (the queue lock held as a running watcher holds it, so chatq starts nothing)
function Add-WaJob($sb, $Chat, [string]$Prompt = 'wa prompt', [switch]$Defer, [string]$Name = 'addjob') {
    $cmd = @'
$script:ChatqSpawn = { param($l) $true }
$null = New-Item -ItemType Directory -Path $script:ChatqData -Force
$lk = [System.IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq '__ID__' -Prompt '__PROMPT__' *> $null } finally { $lk.Dispose() }
$j = @(Get-ChatqJobs)[-1]
if ('__DEFER__' -eq '1') { Set-ChatqProp $j 'deferUntil' ((Get-Date).AddHours(1).ToUniversalTime().ToString('o')); Save-ChatqJob $j }
'RESULT ' + (@{ id = [string]$j.id; seq = [int]$j.seq; state = [string]$j.state } | ConvertTo-Json -Compress)
'@
    $cmd = $cmd.Replace('__ID__', $Chat.Id).Replace('__PROMPT__', $Prompt).Replace('__DEFER__', $(if ($Defer) { '1' } else { '0' }))
    $r = Invoke-WaPs $sb $Name $cmd -TimeoutSec 120
    return (Get-WaResult $r)
}

# the child that reads the launch decision, as a launch asks it
function Get-WaEngine($sb, [string]$Name = 'engine') {
    $cmd = @'
$script:ChatqSpawn = { param($l) $true }
$e = Get-ChatqWatcherEngine (Join-Path $script:ChatRoot 'Chat-Session-Agent-Mk5.ps1')
$fz = Read-ChatqJson (Get-ChatqNativeFile 'fuse.json')
'RESULT ' + (@{ engine = [string]$e.Engine; exe = [string]$e.Exe; why = [string]$e.Why; version = [string]$e.Version; struck = @($e.Strikes | ForEach-Object { [string]$_ })
    fuse = $(if ($fz) { @($fz.strikes | ForEach-Object { [string]$_.why }) } else { @() }) } | ConvertTo-Json -Compress)
'@
    $r = Invoke-WaPs $sb $Name $cmd -TimeoutSec 120
    $res = Get-WaResult $r
    if (-not $res) { throw "no engine answer: $(Get-WaWhy $r)" }
    return $res
}

function New-WaLimitLine([string]$Id, [string]$Cwd, [double]$MinutesAgo, [double]$ResetInMin) {
    $t = (Get-Date).ToUniversalTime().AddMinutes(-$MinutesAgo)
    $s = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = $t.ToString('o')
        message = [ordered]@{ model = '<synthetic>'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = "You've hit your session limit" }) }
        quotaLimits = [ordered]@{ status = 'rejected'; resetsAt = [DateTimeOffset]::UtcNow.AddMinutes($ResetInMin).ToUnixTimeSeconds(); rateLimitType = 'five_hour' }
        error = 'rate_limit'; isApiErrorMessage = $true; cwd = $Cwd; sessionId = $Id }
    return (($s | ConvertTo-Json -Compress -Depth 8) + "`n")
}

# a chat the limit cut off: a transcript of its own and the limit record at its end
function New-WaCutChat($sb, [string]$Title, [double]$MinutesAgo, [double]$ResetInMin, [string]$Id = [guid]::NewGuid().ToString()) {
    $chat = New-RealChat $sb -Id $Id -Title $Title -Prompts @('do the thing') -HoursAgo 0.5
    [System.IO.File]::AppendAllText($chat.Path, (New-WaLimitLine $chat.Id $chat.Cwd $MinutesAgo $ResetInMin), $script:RealUtf8)
    return $chat
}

function Get-WaSeamLines($sb, [string]$Kind) {
    $f = Join-Path $sb.Capture 'seams.log'
    if (-not (Test-Path -LiteralPath $f)) { return @() }
    return @([System.IO.File]::ReadAllLines($f) | Where-Object { $_.StartsWith("$Kind`t") })
}

$S = [ordered]@{}

# --- the Codex archive ----------------------------------------------------------

$S['codex-archive.1'] = @{ What = 'a Codex thread archived by chatarchive and restored by chatrestore through the codex stub (a panel-style archive stands in as a file move; the real panel is HAND)'; Run = {
        $sb = New-RealSandbox 'codex'
        Use-RealStubs $sb
        $id = '01900000-0000-7000-8000-0000000000a1'
        $id2 = '01900000-0000-7000-8000-0000000000a2'
        $title = 'Wa codex thread'
        $title2 = 'Wa panel thread'
        $cwd = Join-Path $sb.Work 'projCx'
        $null = New-Item -ItemType Directory -Path $cwd -Force
        $dir = Join-Path $sb.CodexHome 'sessions\2026\09\20'
        $null = New-Item -ItemType Directory -Path $dir -Force
        $t0 = (Get-Date).AddHours(-3).ToUniversalTime().ToString('o')
        $mk = {
            param($tid, $text)
            $lines = @(
                ([ordered]@{ timestamp = $t0; type = 'session_meta'; payload = [ordered]@{ session_id = $tid; id = $tid; cwd = $cwd; originator = 'codex_vscode' } } | ConvertTo-Json -Compress -Depth 6)
                ([ordered]@{ timestamp = $t0; type = 'response_item'; payload = [ordered]@{ type = 'message'; role = 'user'; content = @([ordered]@{ type = 'input_text'; text = $text }) } } | ConvertTo-Json -Compress -Depth 6)
            )
            $p = Join-Path $dir "rollout-2026-09-20T10-00-00-$tid.jsonl"
            [System.IO.File]::WriteAllText($p, ($lines -join "`n") + "`n", $script:RealUtf8)
            (Get-Item -LiteralPath $p).LastWriteTime = (Get-Date).AddHours(-3)
            $p
        }
        $p1 = & $mk $id 'add the codex gitignore'
        $p2 = & $mk $id2 'second thread'
        $idx = @(
            ([ordered]@{ id = $id; thread_name = $title; updated_at = $t0 } | ConvertTo-Json -Compress)
            ([ordered]@{ id = $id2; thread_name = $title2; updated_at = $t0 } | ConvertTo-Json -Compress)
        )
        [System.IO.File]::WriteAllText((Join-Path $sb.CodexHome 'session_index.jsonl'), ($idx -join "`n") + "`n", $script:RealUtf8)
        $arch1 = Join-Path $sb.CodexHome "archived_sessions\2026\09\20\rollout-2026-09-20T10-00-00-$id.jsonl"
        $arch2 = Join-Path $sb.CodexHome "archived_sessions\2026\09\20\rollout-2026-09-20T10-00-00-$id2.jsonl"

        $r = Invoke-WaPs $sb 'archive' "chatarchive '$title' -Force -NoWait *> `$null" -TimeoutSec 120
        $man = Join-Path $sb.Data "archive\codex\$id\manifest.json"
        $null = Assert-RealCheck 'codex-archive.1' ((Test-Path -LiteralPath $arch1) -and -not (Test-Path -LiteralPath $p1) -and (Test-Path -LiteralPath $man)) "chatarchive: the rollout moved to archived_sessions under the same dated path, manifest kept ($(Get-WaWhy $r))"

        # the panel's own archive, by hand: the same file move codex archive makes
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $arch2) -Force
        Move-Item -LiteralPath $p2 -Destination $arch2
        $cmd = @'
$rows = @(Get-ChatArchive)
'RESULT ' + (@{ rows = @($rows | ForEach-Object { @{ id = [string]$_.Id; provider = [string]$_.Provider; home = [string]$_.CodexHome; hasManifest = [bool]$_.Manifest } }) } | ConvertTo-Json -Compress -Depth 5)
'@
        $r = Invoke-WaPs $sb 'list' $cmd -TimeoutSec 120
        $res = Get-WaResult $r
        $row1 = if ($res) { @($res.rows | Where-Object { $_.id -eq $id })[0] }
        $row2 = if ($res) { @($res.rows | Where-Object { $_.id -eq $id2 })[0] }
        $null = Assert-RealCheck 'codex-archive.1' ($row1 -and $row1.provider -eq 'codex' -and $row1.hasManifest -and $row2 -and $row2.provider -eq 'codex' -and -not $row2.hasManifest -and $row2.home -eq $sb.CodexHome) "chatrestore lists both chatq's archive (manifest) and one archived the panel's way (file moved by this script; no manifest), each in this Codex home ($(if ($res) { 'listed' } else { Get-WaWhy $r }))"

        $r = Invoke-WaPs $sb 'restore' "chatrestore '$title' *> `$null; chatrestore '$title2' *> `$null" -TimeoutSec 120
        $null = Assert-RealCheck 'codex-archive.1' ((Test-Path -LiteralPath $p1) -and (Test-Path -LiteralPath $p2) -and -not (Test-Path -LiteralPath $arch1) -and -not (Test-Path -LiteralPath $arch2) -and -not (Test-Path -LiteralPath $man)) "chatrestore (codex unarchive via the stub) brought both back to sessions/, the manifest gone ($(Get-WaWhy $r))"
        Write-RealHand 'codex-archive.1' "archiving 'from the Codex panel' and the panel re-listing the thread after unarchive need the real Codex panel (the panel-style archive here is a file move by this script, not a chatq or Codex code path)"
        if (Assert-RealGate 'codex-archive.1' 'the real Codex panel listing the thread after codex unarchive') { Write-RealHand 'codex-archive.1' '-Real given: the real panel is looked at by hand (nothing to run here)' }
    } }

# --- a pasted image ---------------------------------------------------------------

$S['attach-clipboard.1'] = @{ What = 'chatq side only: an image.png the editor stub leaves beside the prompt is moved into the job; the job lists +1 file and links <job id>/image.png (VS Code''s own paste is HAND)'; Run = {
        $sb = New-RealSandbox 'paste'
        Use-RealStubs $sb
        $null = New-RealChat $sb -Title 'Wa paste chat' -Prompts @('first')
        $stub = Join-Path $sb.Bin 'paste-editor.ps1'
        # what VS Code does on Ctrl+V in the tab: the image saved beside the prompt file, a link written into it
        $code = @'
param([string]$Path)
$dir = Split-Path -Parent $Path
[System.IO.File]::WriteAllBytes((Join-Path $dir 'image.png'), [byte[]](0x89, 0x50, 0x4E, 0x47, 13, 10, 26, 10, 1, 2, 3))
[System.IO.File]::AppendAllText($Path, "`r`nlook at this ![image](image.png)`r`n")
'@
        [System.IO.File]::WriteAllText($stub, $code, [System.Text.Encoding]::ASCII)
        $editor = "$script:WaPs51 -NoProfile -ExecutionPolicy Bypass -File $stub"
        $cmd = @'
$script:ChatqSpawn = { param($l) $true }
$null = New-Item -ItemType Directory -Path $script:ChatqData -Force
$lk = [System.IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq 'Wa paste chat' *> $null } finally { $lk.Dispose() }
$j = @(Get-ChatqJobs)[-1]
$files = @(Get-ChatqAttachments $j)
$list = (Write-ChatqList 6>&1 | Out-String -Width 400)
'RESULT ' + (@{ id = [string]$j.id; files = @($files | ForEach-Object { [string]$_.Name }); prompt = (Read-ChatqPrompt $j); list = ($list -replace '\s+', ' '); queueImage = (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir 'image.png')) } | ConvertTo-Json -Compress)
'@
        $r = Invoke-WaPs $sb 'paste' $cmd -TimeoutSec 180 -Env @{ CHATQ_EDITOR = $editor }
        $res = Get-WaResult $r
        $null = Assert-RealCheck 'attach-clipboard.1' ($res -and @($res.files).Count -eq 1 -and @($res.files)[0] -eq 'image.png' -and -not $res.queueImage) "the pasted image moved into the job's folder ($(if ($res) { 'files ' + (@($res.files) -join ',') } else { Get-WaWhy $r }))"
        $null = Assert-RealCheck 'attach-clipboard.1' ($res -and ([string]$res.prompt).Contains("($($res.id)/image.png)")) "the prompt's link follows it: <job id>/image.png ($(if ($res) { $res.prompt -replace '\s+', ' ' }))"
        $null = Assert-RealCheck 'attach-clipboard.1' ($res -and $res.list -like '*+1 file*') "the list says +1 file ($(if ($res) { $res.list }))"
        Write-RealHand 'attach-clipboard.1' "where VS Code really saves a pasted image (its own save location) is by hand: the editor stub here writes image.png beside the prompt itself, so the checks above prove chatq's pickup of a file beside the prompt (also TIER0 tests/sections/attachments.ps1), not VS Code's paste"
        if (Assert-RealGate 'attach-clipboard.1' "VS Code's own Ctrl+V into the prompt tab chatq opens") { Write-RealHand 'attach-clipboard.1' '-Real given: VS Code is not driven from here (by hand)' }
    } }

# --- the hour of listening, scaled ----------------------------------------------------

$S['chatqd-ntfy-hour.1'] = @{ What = 'scaled: a real chatqd listening on a loopback fake ntfy - junk refused as format, no failed poll, no false no-ack, clean stop, topic in no log, private MB sampled'; Run = {
        if (-not (Get-WaExe)) { Write-RealHand 'chatqd-ntfy-hour.1' "no chatqd: $script:WaExeWhy"; return }
        $topic = 'chatqwa-' + ([guid]::NewGuid().ToString('N').Substring(0, 20))
        $msg = (@{ id = 'aaa1'; event = 'message'; topic = $topic; message = 'hello' } | ConvertTo-Json -Compress)
        $srv = Start-RealFakeNtfy -Body $msg
        try {
            $sb = New-WaRoot 'listen' -NtfyBase $srv.Base
            $cfg = @{ reply = @{ on = $true; topic = @{ value = $topic; protected = $false }; key = @{ value = 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8'; protected = $false } } }
            $utf8 = New-Object System.Text.UTF8Encoding $false
            [System.IO.File]::WriteAllText((Join-Path $sb.Data 'config.json'), ($cfg | ConvertTo-Json -Depth 5), $utf8)
            [System.IO.File]::WriteAllText((Join-Path $sb.Data 'replies.json'), (@{ openUntil = [DateTime]::UtcNow.AddMinutes(30).ToString('o') } | ConvertTo-Json), $utf8)
            $wlog = Join-Path $sb.Data 'logs\watcher.log'
            $p = Start-WaChatqd $sb
            $up = Wait-WaUntil 120 { (Read-WaFile $wlog) -match 'listening for phone replies until' }
            $null = Assert-RealCheck 'chatqd-ntfy-hour.1' $up "chatqd listens natively: 'listening for phone replies until' in watcher.log ($(if (-not $up) { (Read-WaFile $wlog) -replace '\s+', ' ' }))"
            if ($up) {
                $polls0 = $srv.Requests.Count
                $cad = Wait-WaUntil 150 { $srv.Requests.Count -ge ($polls0 + 2) }
                $mb = [Math]::Round((Get-Process -Id $p.Id).PrivateMemorySize64 / 1MB, 1)
                $polls = $srv.Requests.Count
                $null = Assert-RealCheck 'chatqd-ntfy-hour.1' $cad "polled the loopback server on its cadence ($polls requests, $($polls - $polls0) new since it was up; first: $(@($srv.Seen)[0]))"
                $null = Assert-RealCheck 'chatqd-ntfy-hour.1' ($mb -lt 20) "private MB while listening $mb (a debug build here, under 20 MB; the release build on the real hour is by hand)"
            }
            [System.IO.File]::WriteAllText((Join-Path $sb.Data 'stop'), '', $utf8)
            $exited = $p.WaitForExit(30000)
            $lines = Read-WaFile $wlog
            $null = Assert-RealCheck 'chatqd-ntfy-hour.1' ($exited -and $p.ExitCode -eq 0 -and $lines -match 'stop requested' -and $lines -match ' stopped') "a clean stop: exit $(if ($exited) { $p.ExitCode } else { 'never' }), 'stop requested' and 'stopped' in watcher.log"
            $last = Read-WaJson (Join-Path $sb.Data 'native\last.json')
            $null = Assert-RealCheck 'chatqd-ntfy-hour.1' ($last -and $last.state -eq 'stopped' -and $last.engine -eq 'native') "last.json says stopped by the native engine ($(if ($last) { $last.state }))"
            $null = Assert-RealCheck 'chatqd-ntfy-hour.1' ($lines -match 'phone: reply aaa1 refused - format') "the junk post is refused as format ($(([regex]::Match($lines, 'phone: reply[^\r\n]*')).Value))"
            $dl = Read-WaFile (Join-Path $sb.Data 'logs\chatqd.log')
            $rl = Read-WaFile (Join-Path $sb.Data 'logs\replies.log')
            $null = Assert-RealCheck 'chatqd-ntfy-hour.1' ($rl -notmatch 'poll failed' -and $dl -notmatch 'no ack' -and $dl -notmatch 'handing over') "0 failed polls, no false no-ack, no handing over"
            $leak = @(Get-ChildItem -LiteralPath (Join-Path $sb.Data 'logs') -File -EA SilentlyContinue | Where-Object { (Read-WaFile $_.FullName).Contains($topic) })
            $null = Assert-RealCheck 'chatqd-ntfy-hour.1' ($leak.Count -eq 0) "the topic is in no log ($(($leak | ForEach-Object Name) -join ','))"
        }
        finally { Stop-WaProcs; Stop-RealFakeNtfy $srv }
    } }

$S['chatqd-ntfy-hour.2'] = @{ What = "this PC's outbound firewall default, read only (netsh advfirewall ... firewallpolicy)"; Run = {
        $r = Invoke-WaProc (Join-Path $env:SystemRoot 'System32\netsh.exe') @('advfirewall', 'show', 'allprofiles', 'firewallpolicy') 30
        $pol = @([regex]::Matches($r.Out, '(?m)^\s*Firewall Policy\s+(\S+)') | ForEach-Object { $_.Groups[1].Value })
        if ($r.Exit -ne 0 -or -not $pol.Count) { Write-RealHand 'chatqd-ntfy-hour.2' "netsh could not be read here (exit $($r.Exit)); check the outbound rule by hand"; return }
        $blocks = @($pol | Where-Object { $_ -match 'BlockOutbound' }).Count
        if (-not $blocks) {
            $null = Assert-RealCheck 'chatqd-ntfy-hour.2' ($blocks -eq 0) "firewall policies (inbound,outbound) per profile: $($pol -join ' | ') - outbound allowed by default, so a new chatqd.exe needs no rule"
            return
        }
        # outbound is blocked by default: the step needs an allow rule naming the exe - read the rules, read only
        $rr = Invoke-WaProc (Join-Path $env:SystemRoot 'System32\netsh.exe') @('advfirewall', 'firewall', 'show', 'rule', 'name=all', 'dir=out', 'verbose') 60
        $rules = @(([string]$rr.Out) -split '(?m)^\s*Rule Name:' | Where-Object { $_ -match '(?im)^\s*Program:\s*.*chatqd' -and $_ -match '(?im)^\s*Enabled:\s*Yes' -and $_ -match '(?im)^\s*Action:\s*Allow' })
        if ($rules.Count) { $null = Assert-RealCheck 'chatqd-ntfy-hour.2' $true "outbound is blocked by default ($($pol -join ' | ')) and an enabled allow rule names chatqd ($($rules.Count) rule)" }
        else { Write-RealHand 'chatqd-ntfy-hour.2' "outbound is blocked by default here ($($pol -join ' | ')) and no enabled allow rule names chatqd.exe: add one for the release exe before the hour (by hand)" }
    } }

$S['chatqd-ntfy-hour.3'] = @{ What = 'tests/m3/run-5b.ps1 for an hour against ntfy.sh (release chatqd, real network)'; Run = {
        $run5b = Test-Path -LiteralPath (Join-Path $script:RealRoot 'tests\m3\run-5b.ps1')
        $null = Assert-RealCheck 'chatqd-ntfy-hour.3' $run5b 'tests/m3/run-5b.ps1 is there'
        if (Assert-RealGate 'chatqd-ntfy-hour.3' 'tests\m3\run-5b.ps1 -Minutes 60 -JunkEvery 10: a release chatqd against ntfy.sh, a netsh allow rule for the exe, the gate 60 s after the 10th poll') {
            Write-RealHand 'chatqd-ntfy-hour.3' '-Real given: the hour needs the go-ahead, a release build and an outbound allow rule; run it by hand from a work clone'
        }
    } }

# --- /clear in the Recent list ------------------------------------------------------

$S['collect-row-states.1'] = @{ What = 'the three /clear cases of overlay-recent.json through the real Read-ChatOverlayRecentItem'; Run = {
        $sb = New-RealSandbox 'recent'
        Use-RealStubs $sb
        $vec = Get-Content -LiteralPath (Join-Path $script:RealRoot 'native\vectors\overlay-recent.json') -Raw | ConvertFrom-Json
        $cases = @($vec.cases | Where-Object { $_.name -like 'item a /clear*' -or $_.name -like 'item a real chat with a /clear*' })
        $null = Assert-RealCheck 'collect-row-states.1' ($cases.Count -eq 3) "the vector holds the three /clear cases ($(($cases | ForEach-Object { $_.name }) -join ' | '))"
        $utf8 = New-Object System.Text.UTF8Encoding $false
        $i = 0
        $plan = foreach ($c in $cases) {
            $i++
            $f = @($c.input.files)[0]
            $dir = Join-Path $sb.ClaudeHome 'projects\D--work-proj'
            $null = New-Item -ItemType Directory -Path $dir -Force
            $path = Join-Path $dir "case$i-$($f.id).jsonl"
            [System.IO.File]::WriteAllText($path, ((@($f.lines) -join "`n") + "`n"), $utf8)
            [System.IO.File]::SetLastWriteTimeUtc($path, [datetime]::Parse([string]$f.mtime, [System.Globalization.CultureInfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::RoundtripKind))
            @{ name = [string]$c.name; path = $path; expectNull = ($null -eq $c.expect); title = $(if ($c.expect) { [string]$c.expect.title } else { '' }); cwd = $(if ($c.expect) { [string]$c.expect.cwd } else { '' }) }
        }
        $planFile = Join-Path $sb.Out 'plan.json'
        [System.IO.File]::WriteAllText($planFile, (@($plan) | ConvertTo-Json -Depth 5), $utf8)
        $cmd = @'
$plan = Get-Content -LiteralPath '__PLAN__' -Raw | ConvertFrom-Json
$out = foreach ($c in @($plan)) {
    $r = Read-ChatOverlayRecentItem ([System.IO.FileInfo]::new([string]$c.path))
    @{ name = [string]$c.name; listed = [bool]$r; title = $(if ($r) { [string]$r.Title } else { '' }); cwd = $(if ($r) { [string]$r.Cwd } else { '' }) }
}
'RESULT ' + (@{ rows = @($out) } | ConvertTo-Json -Compress -Depth 5)
'@
        $r = Invoke-WaPs $sb 'recent' $cmd.Replace('__PLAN__', $planFile.Replace("'", "''")) -TimeoutSec 120
        $res = Get-WaResult $r
        if (-not $res) { $null = Assert-RealCheck 'collect-row-states.1' $false (Get-WaWhy $r); return }
        foreach ($p in @($plan)) {
            $row = @($res.rows | Where-Object { $_.name -eq $p.name })[0]
            $ok = if ($p.expectNull) { $row -and -not $row.listed } else { $row -and $row.listed -and $row.title -eq $p.title -and $row.cwd -eq $p.cwd }
            $null = Assert-RealCheck 'collect-row-states.1' $ok "$($p.name): listed=$($row.listed) title='$($row.title)' (wanted $(if ($p.expectNull) { 'not listed' } else { "'$($p.title)'" }))"
        }
        Write-RealHand 'collect-row-states.1' "a real Claude Code /clear writing this transcript shape is by hand"
    } }

$S['collect-row-states.2'] = @{ What = 'the Rust side, cargo test of native/overlay/collect/tests/recent.rs'; Run = {
        $cargo = Get-Command cargo -CommandType Application -EA SilentlyContinue | Select-Object -First 1
        if (-not $cargo) { Write-RealHand 'collect-row-states.2' 'no cargo here: cargo test -p chatq-overlay-collect --test recent by hand'; return }
        $tgt = Join-Path $script:RealRoot 'data\live\real-watch-a-build\overlay-target'
        $null = New-Item -ItemType Directory -Path $tgt -Force
        $r = Invoke-WaProc $cargo.Source @('test', '--offline', '--manifest-path', (Join-Path $script:RealRoot 'native\overlay\Cargo.toml'), '-p', 'chatq-overlay-collect', '--test', 'recent', '--target-dir', $tgt) 590
        $tail = (([string]$r.Out + [string]$r.Err) -split "`n" | Where-Object { $_ -match 'test result|error|FAILED' } | Select-Object -First 3) -join ' | '
        $null = Assert-RealCheck 'collect-row-states.2' ($r.Exit -eq 0 -and $tail -match 'test result: ok') "cargo test --test recent: $tail"
    } }

# --- chatqd on a throwaway root -------------------------------------------------

$S['chatqd-throwaway-root.1'] = @{ What = 'queue empty, then a queued job picked and run on the stub claude; lock freed, nothing handed over'; Run = {
        if (-not (Get-WaExe)) { Write-RealHand 'chatqd-throwaway-root.1' "no chatqd: $script:WaExeWhy"; return }
        $id = 'chatqd-throwaway-root.1'
        $sb = New-WaRoot 'empty'
        try {
            $p = Start-WaChatqd $sb
            $done = $p.WaitForExit(120000)
            $wl = Read-WaFile (Join-Path $sb.Data 'logs\watcher.log')
            $last = Read-WaJson (Join-Path $sb.Data 'native\last.json')
            $null = Assert-RealCheck $id ($done -and $p.ExitCode -eq 0 -and $wl -match 'queue empty' -and $wl -match ' started \(' -and $wl -match ' stopped') "an empty queue: chatqd started, said 'queue empty', stopped, exit $(if ($done) { $p.ExitCode } else { 'never' })"
            $null = Assert-RealCheck $id ($last -and $last.state -eq 'empty' -and $last.engine -eq 'native' -and $last.version -eq $sb.Ver) "last.json: state empty, engine native, version $($sb.Ver) ($(if ($last) { $last.state + '/' + $last.version }))"
            $null = Assert-RealCheck $id ((Test-WaLockFree (Join-Path $sb.Data 'watcher.lock')) -and -not (Test-Path -LiteralPath (Join-Path $sb.Data 'watcher.pid'))) 'the lock is free and watcher.pid gone'
            # a job, then the watcher again: picked through the real native-step.ps1, run on the stub
            $chat = New-RealChat $sb -Title 'Wa chatqd chat' -Prompts @('first')
            $job = Add-WaJob $sb $chat 'wa pick me'
            Set-WaEnv 'FAKE_RECORD' $sb.Rec
            $p2 = Start-WaChatqd $sb
            $done2 = $p2.WaitForExit(180000)
            $j = @(Get-WaJobs $sb)[0]
            $argv = Read-WaFile (Join-Path $sb.Rec 'argv.txt')
            $stdin = Read-WaFile (Join-Path $sb.Rec 'stdin.bin')
            $wl2 = Read-WaFile (Join-Path $sb.Data 'logs\watcher.log')
            $null = Assert-RealCheck $id ($done2 -and $p2.ExitCode -eq 0 -and $j -and $j.state -eq 'done') "the queued job #$($job.seq) ran to done through chatqd ($(if ($j) { $j.state } else { 'no job' }), exit $(if ($done2) { $p2.ExitCode } else { 'never' }))"
            $null = Assert-RealCheck $id ($argv.Contains($chat.Id) -and $stdin.Contains('wa pick me')) 'the stub claude was resumed on the chat and read the prompt'
            $null = Assert-RealCheck $id ($wl2 -match 'queue empty' -and (Test-WaLockFree (Join-Path $sb.Data 'watcher.lock')) -and @(Get-ChildItem -LiteralPath $sb.Capture -Filter 'spawn-*.json' -EA SilentlyContinue).Count -eq 0) 'queue empty after it, the lock freed, no launch recorded (nothing handed over to a PowerShell watcher)'
        }
        finally { Stop-WaProcs; Stop-WaSandboxProcs $sb }
        Write-RealHand $id "a handoff is obsolete: the pick replaced it; a launch on this PC's real data/ stays by hand"
    } }

$S['chatqd-throwaway-root.2'] = @{ What = 'chatqd killed while it waits: the next launch decision records one crash strike in fuse.json and goes PowerShell'; Run = {
        if (-not (Get-WaExe)) { Write-RealHand 'chatqd-throwaway-root.2' "no chatqd: $script:WaExeWhy"; return }
        $id = 'chatqd-throwaway-root.2'
        $sb = New-WaRoot 'crash'
        try {
            $chat = New-RealChat $sb -Title 'Wa crash chat'
            $null = Add-WaJob $sb $chat 'wa wait' -Defer
            $p = Start-WaChatqd $sb
            $waiting = Wait-WaUntil 120 { $s = Read-WaJson (Join-Path $sb.Data 'state.json'); $s -and $s.next -and -not (Test-WaLockFree (Join-Path $sb.Data 'watcher.lock')) }
            $last = Read-WaJson (Join-Path $sb.Data 'native\last.json')
            $null = Assert-RealCheck $id ($waiting -and $last -and $last.state -eq 'holding') "chatqd is waiting on the deferred job: lock held, last.json holding ($(if ($last) { $last.state }))"
            $pidKilled = $p.Id
            Stop-Process -Id $pidKilled -Force
            $null = $p.WaitForExit(10000)
            $null = Assert-RealCheck $id ((Test-WaLockFree (Join-Path $sb.Data 'watcher.lock')) -and (Test-Path -LiteralPath (Join-Path $sb.Data 'watcher.pid'))) 'killed: the lock is free and watcher.pid is left behind, as a crash leaves them'
            $e = Get-WaEngine $sb 'engine1'
            $fz = Read-WaJson (Join-Path $sb.Data 'native\fuse.json')
            $strikes = @(if ($fz) { $fz.strikes })
            $null = Assert-RealCheck $id ($e.engine -eq 'ps' -and $strikes.Count -eq 1 -and $strikes[0].why -eq 'crash' -and [int]$strikes[0].pid -eq $pidKilled) "the next launch decision: PowerShell ($($e.why)), one crash strike for pid $pidKilled in fuse.json ($(($strikes | ConvertTo-Json -Compress -Depth 4)))"
            $dl = Read-WaFile (Join-Path $sb.Data 'logs\chatqd.log')
            $null = Assert-RealCheck $id ($dl -match 'fuse strike: the native watcher \d+ died holding the lock') 'chatqd.log says the strike'
            $null = Get-WaEngine $sb 'engine2'
            $fz2 = Read-WaJson (Join-Path $sb.Data 'native\fuse.json')
            $null = Assert-RealCheck $id (@($fz2.strikes).Count -eq 1) "a second launch counts the same death once ($(@($fz2.strikes).Count) strike)"
            # the launch itself: the PowerShell watcher's, through the launch seam
            $cmd = @'
$script:WaLaunch = $null
$script:ChatqSpawn = { param($l) $script:WaLaunch = $l; $true }
$ok = Start-ChatqWatcherProcess
'RESULT ' + (@{ ok = [bool]$ok; engine = [string]$script:WaLaunch.Engine } | ConvertTo-Json -Compress)
'@
            Remove-Item -LiteralPath (Join-Path $sb.Data 'native\fuse.json') -Force
            [System.IO.File]::WriteAllText((Join-Path $sb.Data 'native\last.json'), (@{ pid = $pidKilled; version = $sb.Ver; engine = 'native'; state = 'holding'; at = (Get-Date).ToUniversalTime().ToString('o') } | ConvertTo-Json -Compress), $script:RealUtf8)
            $r = Invoke-WaPs $sb 'launch' $cmd -TimeoutSec 120
            $res = Get-WaResult $r
            $null = Assert-RealCheck $id ($res -and $res.ok -and $res.engine -eq 'ps') "the launch that records the strike starts a PowerShell watcher ($(if ($res) { $res.engine } else { Get-WaWhy $r }))"
        }
        finally { Stop-WaProcs; Stop-WaSandboxProcs $sb }
    } }

$S['chatqd-throwaway-root.3'] = @{ What = 'the exe folder renamed (PowerShell, no strike, no alert); the loader bumped with only the new bin/<v>/ (native at the new version, a real launch there)'; Run = {
        if (-not (Get-WaExe)) { Write-RealHand 'chatqd-throwaway-root.3' "no chatqd: $script:WaExeWhy"; return }
        $id = 'chatqd-throwaway-root.3'
        $sb = New-WaRoot 'engine'
        try {
            $e = Get-WaEngine $sb 'e-here'
            $null = Assert-RealCheck $id ($e.engine -eq 'native' -and $e.exe -like "*\bin\$($sb.Ver)\$script:WaTarget\chatqd.exe" -and $e.version -eq $sb.Ver) "the exe in bin/$($sb.Ver): native, preflight passed ($($e.engine) $($e.why))"
            $ver = Join-Path $sb.Tool "bin\$($sb.Ver)"
            Rename-Item -LiteralPath $ver -NewName "$($sb.Ver)-moved"
            $e = Get-WaEngine $sb 'e-renamed'
            $fz = Join-Path $sb.Data 'native\fuse.json'
            $null = Assert-RealCheck $id ($e.engine -eq 'ps' -and $e.why -like 'no runnable chatqd*' -and -not (Test-Path -LiteralPath $fz)) "the exe's folder renamed: PowerShell ($($e.why)), no fuse.json, so no strike"
            $alerts = @(Get-WaSeamLines $sb 'toast').Count + @(Get-WaSeamLines $sb 'ntfy').Count + @(Get-WaSeamLines $sb 'join').Count
            $null = Assert-RealCheck $id ($alerts -eq 0 -and @(Get-ChildItem -LiteralPath $sb.Capture -Filter 'toast-*.json' -EA SilentlyContinue).Count -eq 0) 'and no alert went out'
            Rename-Item -LiteralPath "$ver-moved" -NewName $sb.Ver
            # the bump: scripts of the version before, only the new bin/<v>/ on disk
            $parts = $sb.Ver.Split('.')
            $old = "$($parts[0]).$($parts[1]).$([Math]::Max(0, [int]$parts[2] - 1))"
            $text = [System.IO.File]::ReadAllText($sb.Loader, [System.Text.Encoding]::GetEncoding(28591))
            [System.IO.File]::WriteAllText($sb.Loader, $text.Replace("`$script:ChatVersion = '$($sb.Ver)'", "`$script:ChatVersion = '$old'"), [System.Text.Encoding]::GetEncoding(28591))
            $e = Get-WaEngine $sb 'e-old'
            $null = Assert-RealCheck $id ($e.engine -eq 'ps' -and $e.version -eq $old -and $e.why -like "no runnable chatqd at*$old*") "scripts at $old with only bin/$($sb.Ver): PowerShell ($($e.why))"
            [System.IO.File]::WriteAllText($sb.Loader, $text, [System.Text.Encoding]::GetEncoding(28591))
            $e = Get-WaEngine $sb 'e-new'
            $null = Assert-RealCheck $id ($e.engine -eq 'native' -and $e.version -eq $sb.Ver) "bumped to $($sb.Ver): native at the new version ($($e.engine) $($e.version))"
            # and the real launch at that version
            $cmd = @'
$ok = Start-ChatqWatcherProcess
'RESULT ' + (@{ ok = [bool]$ok } | ConvertTo-Json -Compress)
'@
            $null = Invoke-WaPs $sb 'launch' $cmd -TimeoutSec 120
            $up = Wait-WaUntil 90 { $l = Read-WaJson (Join-Path $sb.Data 'native\last.json'); $l -and $l.engine -eq 'native' -and $l.version -eq $sb.Ver }
            $null = Assert-RealCheck $id $up "a real launch at $($sb.Ver) comes up as chatqd of that version (last.json)"
            $null = Wait-WaUntil 60 { Test-WaLockFree (Join-Path $sb.Data 'watcher.lock') }
        }
        finally { Stop-WaProcs; Stop-WaSandboxProcs $sb }
    } }

$S['chatqd-throwaway-root.4'] = @{ What = 'a job put off, chatqd waiting: chatqrun -Now runs it, chatqrun -Stop frees the lock'; Run = {
        if (-not (Get-WaExe)) { Write-RealHand 'chatqd-throwaway-root.4' "no chatqd: $script:WaExeWhy"; return }
        $id = 'chatqd-throwaway-root.4'
        $sb = New-WaRoot 'wake'
        try {
            Set-WaEnv 'FAKE_RECORD' $sb.Rec
            $chat = New-RealChat $sb -Title 'Wa wake chat'
            $null = Add-WaJob $sb $chat 'wa wake me' -Defer
            $p = Start-WaChatqd $sb
            $wl = Join-Path $sb.Data 'logs\watcher.log'
            $waiting = Wait-WaUntil 120 { $s = Read-WaJson (Join-Path $sb.Data 'state.json'); $s -and $s.next }
            $null = Assert-RealCheck $id ($waiting -and @(Get-WaJobs $sb)[0].state -eq 'queued') 'the put-off job waits, chatqd holds the lock'
            $null = Invoke-WaPs $sb 'now' "`$script:ChatqSpawn = { param(`$l) `$true }`nchatqrun -Now *> `$null" -TimeoutSec 60
            $ran = Wait-WaUntil 150 { @(Get-WaJobs $sb)[0].state -eq 'done' }
            $null = Assert-RealCheck $id ($ran -and (Read-WaFile $wl) -match 'woken: -Now') "chatqrun -Now woke it ('woken: -Now') and the job ran to done ($(@(Get-WaJobs $sb)[0].state))"
            # a second job, put off again, then -Stop
            $null = Add-WaJob $sb $chat 'wa stop me' -Defer -Name 'addjob2'
            $null = $p.WaitForExit(60000)
            $p = Start-WaChatqd $sb
            $null = Wait-WaUntil 120 { $l = Read-WaJson (Join-Path $sb.Data 'native\last.json'); $l -and $l.state -eq 'holding' -and [int]$l.pid -eq $p.Id }
            $null = Invoke-WaPs $sb 'stop' "`$script:ChatqSpawn = { param(`$l) `$true }`nchatqrun -Stop *> `$null" -TimeoutSec 60
            $exited = $p.WaitForExit(30000)
            $last = Read-WaJson (Join-Path $sb.Data 'native\last.json')
            $null = Assert-RealCheck $id ($exited -and $p.ExitCode -eq 0 -and (Test-WaLockFree (Join-Path $sb.Data 'watcher.lock')) -and (Read-WaFile $wl) -match 'stop requested') "chatqrun -Stop: chatqd ended (exit $(if ($exited) { $p.ExitCode } else { 'never' })), 'stop requested', the lock freed"
            $null = Assert-RealCheck $id ($last -and $last.state -eq 'stopped') "last.json says stopped ($(if ($last) { $last.state }))"
        }
        finally { Stop-WaProcs; Stop-WaSandboxProcs $sb }
    } }

# a job that keeps the stub claude busy for $Sec seconds, chatqd started on it; returns when the job runs
function Start-WaBusyRun($sb, [int]$Sec) {
    Set-WaEnv 'FAKE_RECORD' $sb.Rec
    Set-WaEnv 'FAKE_SLEEP' ([string]$Sec)
    $chat = New-RealChat $sb -Title 'Wa busy chat'
    $job = Add-WaJob $sb $chat 'wa busy'
    $p = Start-WaChatqd $sb
    $running = Wait-WaUntil 150 { @(Get-WaJobs $sb)[0].state -eq 'running' }
    return [pscustomobject]@{ Proc = $p; Job = $job; Chat = $chat; Running = $running }
}

$S['chatqd-throwaway-root.5'] = @{ What = 'chatqd killed while the stub claude runs: the stub''s own PowerShell ends within 30 s and the next watcher marks the job interrupted'; Run = {
        if (-not (Get-WaExe)) { Write-RealHand 'chatqd-throwaway-root.5' "no chatqd: $script:WaExeWhy"; return }
        $id = 'chatqd-throwaway-root.5'
        $sb = New-WaRoot 'midstep'
        try {
            $run = Start-WaBusyRun $sb 60
            $null = Assert-RealCheck $id $run.Running 'the job is running on the slow stub'
            $kids = @(Get-WaDescendants $run.Proc.Id | Where-Object { $_.Name -match '^(powershell|pwsh)\.exe$' })
            $null = Assert-RealCheck $id ($kids.Count -ge 1) "the stub's PowerShell is under chatqd, which runs the CLI itself ($(($kids | ForEach-Object { $_.ProcessId }) -join ','))"
            # the stub claude under chatqd is orphaned by the kill and keeps the sandbox cwd open: remember it to stop it in finally
            # (wait until the stub itself is under chatqd: the job is 'running' a moment before the stub starts)
            $rootPid = $run.Proc.Id
            $script:WaOrphans = @()
            $null = Wait-WaUntil 30 {
                $script:WaOrphans = @(Get-WaDescendants $rootPid | ForEach-Object { [pscustomobject]@{ Pid = [int]$_.ProcessId; Name = [string]$_.Name } })
                @($script:WaOrphans | Where-Object { $_.Name -match '^fake' -or $_.Name -eq 'cmd.exe' }).Count -ge 1
            }
            $orphans = @($script:WaOrphans)
            $t0 = Get-Date
            Stop-Process -Id $run.Proc.Id -Force
            $kidPids = @($kids | ForEach-Object { [int]$_.ProcessId })
            $gone = Wait-WaUntil 30 { -not @($kidPids | Where-Object { Get-Process -Id $_ -EA SilentlyContinue }).Count }
            $secs = [Math]::Round(((Get-Date) - $t0).TotalSeconds, 1)
            $null = Assert-RealCheck $id $gone "the stub's PowerShell ended within 30 s of chatqd, before its own 60 s sleep was up (waited $secs s)"
            # the next watcher: its start repairs the job a dead run left 'running'
            Set-WaEnv 'FAKE_SLEEP' $null
            $p2 = Start-WaChatqd $sb
            $null = $p2.WaitForExit(150000)
            $j = @(Get-WaJobs $sb)[0]
            $jl = Read-WaFile (Join-Path $sb.Data 'logs\jobs.log')
            $null = Assert-RealCheck $id ($j.state -eq 'failed' -and [string]$j.result.reason -like 'interrupted*' -and $jl -match 'interrupted') "the next watcher marked it interrupted ($($j.state): $($j.result.reason))"
        }
        finally {
            Stop-WaProcs; Stop-WaSandboxProcs $sb
            # whatever the killed chatqd (or its stub) started, also after the capture, is a child of one of the captured pids
            $mine = @($orphans | ForEach-Object { $_.Pid })
            foreach ($c in @(Get-CimInstance Win32_Process -EA SilentlyContinue | Where-Object { $mine -contains [int]$_.ParentProcessId })) {
                & taskkill /T /F /PID $c.ProcessId *> $null
            }
            foreach ($o in @($orphans)) {
                $q = Get-Process -Id $o.Pid -EA SilentlyContinue
                if ($q -and ($q.ProcessName + '.exe') -eq $o.Name) { & taskkill /T /F /PID $o.Pid *> $null }
            }
        }
    } }

$S['chatqd-throwaway-root.6'] = @{ What = "chatqd's private bytes while it waits (wake touched) and the step's peak while the stub runs, against the PowerShell watcher's 104 MB"; Run = {
        if (-not (Get-WaExe)) { Write-RealHand 'chatqd-throwaway-root.6' "no chatqd: $script:WaExeWhy"; return }
        $id = 'chatqd-throwaway-root.6'
        $sb = New-WaRoot 'memory'
        try {
            $chat = New-RealChat $sb -Title 'Wa memory chat'
            $null = Add-WaJob $sb $chat 'wa wait' -Defer
            $p = Start-WaChatqd $sb
            $waiting = Wait-WaUntil 120 { $s = Read-WaJson (Join-Path $sb.Data 'state.json'); $s -and $s.next }
            [System.IO.File]::WriteAllText((Join-Path $sb.Data 'wake'), "poke`r`n", $script:RealUtf8)
            Start-Sleep -Seconds 5
            $mbWait = [Math]::Round((Get-Process -Id $p.Id).PrivateMemorySize64 / 1MB, 1)
            $null = Assert-RealCheck $id ($waiting -and $mbWait -lt 104) "chatqd waiting, wake touched: private $mbWait MB (a debug build; the PowerShell watcher's figure is 104 MB)"
            [System.IO.File]::WriteAllText((Join-Path $sb.Data 'stop'), '', $script:RealUtf8)
            $null = $p.WaitForExit(30000)
            Remove-Item -LiteralPath (Join-Path $sb.Data 'queue') -Recurse -Force -EA SilentlyContinue
            $run = Start-WaBusyRun $sb 20
            $peakSelf = 0.0
            $peakStep = 0.0
            $end = [DateTime]::UtcNow.AddSeconds(60)
            while ($run.Running -and [DateTime]::UtcNow -lt $end -and -not $run.Proc.HasExited) {
                try { $peakSelf = [Math]::Max($peakSelf, (Get-Process -Id $run.Proc.Id -EA Stop).PrivateMemorySize64 / 1MB) } catch {}
                foreach ($k in @(Get-WaDescendants $run.Proc.Id | Where-Object { $_.Name -match '^(powershell|pwsh)\.exe$' })) {
                    try { $peakStep = [Math]::Max($peakStep, (Get-Process -Id $k.ProcessId -EA Stop).PrivateMemorySize64 / 1MB) } catch {}
                }
                Start-Sleep -Milliseconds 500
            }
            $null = $run.Proc.WaitForExit(120000)
            $null = Assert-RealCheck $id ($run.Running -and $peakStep -gt 0 -and $peakSelf -gt 0 -and $peakSelf -lt 104) ("while a step runs: chatqd (what stays resident) peak $([Math]::Round($peakSelf, 1)) MB, under the PowerShell watcher's 104 MB (a debug build; the release figure is by hand)")
            Write-RealHand $id "the step's own peak against 104 MB is read by hand from Task Manager: it is the transient PowerShell step and is measured here ($([Math]::Round($peakStep, 1)) MB) but not judged"
        }
        finally { Stop-WaProcs; Stop-WaSandboxProcs $sb }
    } }

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class WaWin {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    public static List<uint> VisiblePids() {
        var r = new List<uint>();
        EnumWindows(delegate (IntPtr h, IntPtr l) { uint pid; GetWindowThreadProcessId(h, out pid); if (IsWindowVisible(h)) r.Add(pid); return true; }, IntPtr.Zero);
        return r;
    }
}
'@

$S['chatqd-throwaway-root.7'] = @{ What = 'no visible top-level window from chatqd or its steps while steps run; chatqd is a GUI-subsystem exe'; Run = {
        if (-not (Get-WaExe)) { Write-RealHand 'chatqd-throwaway-root.7' "no chatqd: $script:WaExeWhy"; return }
        $id = 'chatqd-throwaway-root.7'
        $sb = New-WaRoot 'windows'
        try {
            $bytes = [System.IO.File]::ReadAllBytes($sb.Exe)
            $pe = [BitConverter]::ToInt32($bytes, 0x3C)
            $sub = [BitConverter]::ToUInt16($bytes, $pe + 24 + 68)
            $null = Assert-RealCheck $id ($sub -eq 2) "chatqd.exe's PE subsystem is $sub (2 = Windows GUI: it has no console of its own)"
            $chat = New-RealChat $sb -Title 'Wa window chat'
            Set-WaEnv 'FAKE_RECORD' $sb.Rec
            Set-WaEnv 'FAKE_SLEEP' '12'
            $null = Add-WaJob $sb $chat 'wa windows'
            $p = Start-WaChatqd $sb
            $seen = New-Object 'System.Collections.Generic.HashSet[int]'
            [void]$seen.Add($p.Id)
            $shown = New-Object System.Collections.ArrayList
            $end = [DateTime]::UtcNow.AddSeconds(150)
            while (-not $p.HasExited -and [DateTime]::UtcNow -lt $end) {
                foreach ($k in @(Get-WaDescendants $p.Id)) { [void]$seen.Add([int]$k.ProcessId) }
                foreach ($w in [WaWin]::VisiblePids()) { if ($seen.Contains([int]$w)) { [void]$shown.Add([int]$w) } }
                Start-Sleep -Milliseconds 100
            }
            $steps = $seen.Count - 1
            $null = Assert-RealCheck $id ($steps -ge 2 -and $shown.Count -eq 0) "$steps step processes seen under chatqd (powershell, the stub), $($shown.Count) visible top-level windows from them"
            $j = @(Get-WaJobs $sb)[0]
            $null = Assert-RealCheck $id ($j -and $j.state -eq 'done') "the run itself finished ($($j.state))"
        }
        finally { Stop-WaProcs; Stop-WaSandboxProcs $sb }
        Write-RealHand $id 'an AV prompt or quarantine observed overnight on this PC is by hand'
    } }

# --- the live alerts ----------------------------------------------------------------

function New-WaPhoneConfigPrelude {
    return @'
$script:ChatqSpawn = { param($l) $true }
$null = New-Item -ItemType Directory -Path $script:ChatqData -Force
$null = Set-ChatqNotifyConfig @{ ApiKey = '0123456789abcdef0123456789abcdef'; Device = 'group.phone'; Events = 'all' }
'@
}

$S['live-alerts-phone.1'] = @{ What = 'the PowerShell alert logic only (injected clock and send seam; not the Rust host nor the outbox push): Update-ChatqLiveAlerts on planted chats - done once, needs input once after 20 s, a stopped chat none, no repeat'; Run = {
        $id = 'live-alerts-phone.1'
        $sb = New-RealSandbox 'live'
        Use-RealStubs $sb
        $ca = New-RealChat $sb -Title 'Wa done chat' -Cwd (Join-Path $sb.Work 'pa')
        $cb = New-RealChat $sb -Title 'Wa stopped chat' -Cwd (Join-Path $sb.Work 'pb')
        $cc = New-RealChat $sb -Title 'Wa waiting chat' -Cwd (Join-Path $sb.Work 'pc')
        $stop = [ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = '[Request interrupted by user]' }; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); cwd = $cb.Cwd; sessionId = $cb.Id }
        [System.IO.File]::AppendAllText($cb.Path, (($stop | ConvertTo-Json -Compress -Depth 5) + "`n"), $script:RealUtf8)
        $cmd = (New-WaPhoneConfigPrelude) + "`n" + @'
$script:WaSent = New-Object System.Collections.ArrayList
$script:ChatqLiveSendSeam = { param($o) [void]$script:WaSent.Add($o) }
$ctx = @{ ClaudeHome = $script:ChatClaudeHome }
$ent = { param($sid, $cwd, $st) [pscustomobject]@{ SessionId = $sid; Kind = 'interactive'; Entrypoint = 'claude-vscode'; Status = $st; Cwd = $cwd; Name = '' } }
$A = @('__A__', '__ACWD__'); $B = @('__B__', '__BCWD__'); $C = @('__C__', '__CCWD__')
$t = Get-Date
$pass = { param($sa, $sb2, $sc, $sec) Update-ChatqLiveAlerts $ctx @((& $ent $A[0] $A[1] $sa), (& $ent $B[0] $B[1] $sb2), (& $ent $C[0] $C[1] $sc)) -Now $t.AddSeconds($sec) }
& $pass 'busy' 'busy' 'busy' 0
& $pass 'idle' 'idle' 'waiting' 1
& $pass 'idle' 'idle' 'waiting' 3
$n3 = $script:WaSent.Count
& $pass 'idle' 'idle' 'waiting' 10
$n10 = @($script:WaSent | ForEach-Object { [string]$_.event })
& $pass 'idle' 'idle' 'waiting' 25
$n25 = @($script:WaSent | ForEach-Object { [string]$_.event })
& $pass 'idle' 'idle' 'waiting' 400
$n400 = $script:WaSent.Count
$ol = if (Test-Path -LiteralPath (Join-Path $script:ChatqLogDir 'overlay.log')) { [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'overlay.log')) } else { '' }
'RESULT ' + (@{ at3 = $n3; at10 = @($n10); at25 = @($n25); at400 = $n400
    sids = @($script:WaSent | ForEach-Object { [string]$_.sessionId }); outbox = @(Get-ChildItem -LiteralPath $script:ChatqOutboxDir -Filter '*.json' -EA SilentlyContinue).Count
    stoppedLogged = ($ol -match 'no done alert for __B__ - you stopped it') } | ConvertTo-Json -Compress -Depth 5)
'@
        $cmd = $cmd.Replace('__A__', $ca.Id).Replace('__B__', $cb.Id).Replace('__C__', $cc.Id).Replace('__ACWD__', $ca.Cwd).Replace('__BCWD__', $cb.Cwd).Replace('__CCWD__', $cc.Cwd)
        $r = Invoke-WaPs $sb 'live' $cmd -TimeoutSec 120
        $res = Get-WaResult $r
        if (-not $res) { $null = Assert-RealCheck $id $false (Get-WaWhy $r); return }
        $null = Assert-RealCheck $id ($res.at3 -eq 0 -and (@($res.at10) -join ',') -eq 'done') "done goes once, 5 s after the chat settled, and nothing before ($($res.at3) at 3 s, then $(@($res.at10) -join ','))"
        $null = Assert-RealCheck $id ((@($res.at25) -join ',') -eq 'done,needs input') "the chat left waiting 20 s alerts needs input ($(@($res.at25) -join ','))"
        $null = Assert-RealCheck $id (@($res.sids) -notcontains $cb.Id -and $res.stoppedLogged) 'the chat you stopped sent none, and overlay.log says you stopped it'
        $null = Assert-RealCheck $id ($res.at400 -eq 2 -and $res.outbox -eq 2) "no repeat later: $($res.at400) alerts, $($res.outbox) files in data/outbox"
        Write-RealHand $id 'not covered here: the Rust host (overlay.host) running this loop and writing the real overlay.log, the real clock, and the push on a real phone are by hand (this checks Update-ChatqLiveAlerts through its send seam on a faked clock)'
    } }

$S['live-alerts-phone.2'] = @{ What = 'PowerShell logic, send seam, injected clock: Update-ChatqUsageAlerts - one heads-up per threshold per window, data/usage-alerts.json keeps it'; Run = {
        $id = 'live-alerts-phone.2'
        $sb = New-RealSandbox 'usage'
        Use-RealStubs $sb
        $cmd = (New-WaPhoneConfigPrelude) + "`n" + @'
$script:WaSent = New-Object System.Collections.ArrayList
$script:ChatqLiveSendSeam = { param($o) [void]$script:WaSent.Add($o) }
$ctx = @{ ClaudeHome = $script:ChatClaudeHome }
$now = Get-Date
$ms = { param($d) [DateTimeOffset]::new($d).ToUnixTimeMilliseconds() }
$u = { param($pct, $reset) @([pscustomobject]@{ provider = 'Claude'; at = (& $ms $now); windows = @([pscustomobject]@{ label = '5h'; percent = $pct; resetsAt = (& $ms $reset) }) }) }
$r1 = $now.AddHours(2)
Update-ChatqUsageAlerts $ctx (& $u 80 $r1) @() -Now $now
$a = $script:WaSent.Count
Update-ChatqUsageAlerts $ctx (& $u 92 $r1) @() -Now $now
$b = $script:WaSent.Count
Update-ChatqUsageAlerts $ctx (& $u 94 $r1) @() -Now $now
$c = $script:WaSent.Count
$ctx2 = @{ ClaudeHome = $script:ChatClaudeHome }
Update-ChatqUsageAlerts $ctx2 (& $u 95 $r1) @() -Now $now
$c2 = $script:WaSent.Count
Update-ChatqUsageAlerts $ctx2 (& $u 91 $now.AddHours(7)) @() -Now $now
$d = $script:WaSent.Count
$state = Read-ChatqJson $script:ChatqUsageAlertPath
'RESULT ' + (@{ below = $a; crossed = $b; samewindow = $c; restarted = $c2; newwindow = $d; text = [string]@($script:WaSent)[0].text; event = [string]@($script:WaSent)[0].event; keys = @($state.PSObject.Properties).Count } | ConvertTo-Json -Compress)
'@
        $r = Invoke-WaPs $sb 'usage' $cmd -TimeoutSec 120
        $res = Get-WaResult $r
        if (-not $res) { $null = Assert-RealCheck $id $false (Get-WaWhy $r); return }
        $null = Assert-RealCheck $id ($res.below -eq 0 -and $res.crossed -eq 1 -and $res.text -like 'Claude 5h at 92%*' -and $res.event -eq 'usage') "80% sends nothing, 92% one heads-up ($($res.text))"
        $null = Assert-RealCheck $id ($res.samewindow -eq 1 -and $res.restarted -eq 1) "the same window never again, not by a restarted overlay either (usage-alerts.json: $($res.keys) keys)"
        $null = Assert-RealCheck $id ($res.newwindow -eq 2) 'the next window (a new reset) starts clean and sends once more'
        Write-RealHand $id 'the real usage endpoint and a push reaching a real phone are by hand'
    } }

$S['live-alerts-phone.3'] = @{ What = "PowerShell logic, join/kick seams, ChatqClockSeam: quiet hours hold the phone's alerts; the summary goes at the window's end and the overlay's kick within a minute of it"; Run = {
        $id = 'live-alerts-phone.3'
        $sb = New-RealSandbox 'quiet'
        Use-RealStubs $sb
        $cmd = (New-WaPhoneConfigPrelude) + "`n" + @'
$null = Set-ChatqNotifyConfig @{ QuietHours = '00:00-07:00' }
$script:WaJoins = New-Object System.Collections.ArrayList
$script:ChatqJoinSeam = { param($u) [void]$script:WaJoins.Add($u); $null }
$script:WaKick = 0
$script:ChatqHeldKickSeam = { $script:WaKick++ }
$day = (Get-Date).Date
$job = [pscustomobject]@{ id = 'xp'; seq = 14; sessionId = $null; provider = 'claude'; title = 'Parser rewrite'; state = 'done' }
$script:ChatqClockSeam = $day.AddHours(3)
$d = Send-ChatqAlert 'done' 'Parser rewrite - finished' 1 -Job $job
$held = @(Get-ChatqHeldItems $script:ChatqHeldPath).Count
$f = Send-ChatqAlert 'failed' 'Parser rewrite - boom' 2 -Job $job
$joinsNight = $script:WaJoins.Count
$ctx = @{ ClaudeHome = $script:ChatClaudeHome }
$script:ChatqClockSeam = $day.AddHours(6).AddMinutes(59)
Update-ChatqHeldKick $ctx $day.AddHours(6).AddMinutes(59)
$kickIn = $script:WaKick
$script:ChatqClockSeam = $day.AddHours(7).AddSeconds(30)
Update-ChatqHeldKick $ctx $day.AddHours(7).AddSeconds(30)
$kickOut = $script:WaKick
$sum = Send-ChatqHeldSummary -Force
$last = [uri]::UnescapeDataString([string]$script:WaJoins[$script:WaJoins.Count - 1])
'RESULT ' + (@{ heldSent = [bool]$d; held = $held; failedSent = [bool]$f; joinsNight = $joinsNight; kickIn = $kickIn; kickOut = $kickOut; summary = [bool]$sum
    summaryText = ($last -replace '\s+', ' '); heldLeft = (Test-Path -LiteralPath $script:ChatqHeldPath) } | ConvertTo-Json -Compress)
'@
        $r = Invoke-WaPs $sb 'quiet' $cmd -TimeoutSec 120
        $res = Get-WaResult $r
        if (-not $res) { $null = Assert-RealCheck $id $false (Get-WaWhy $r); return }
        $null = Assert-RealCheck $id (-not $res.heldSent -and $res.held -eq 1 -and $res.failedSent -and $res.joinsNight -eq 1) "03:00: a done is held (not sent, 1 in held.jsonl), a failed (urgent) goes ($($res.joinsNight) push)"
        $null = Assert-RealCheck $id ($res.kickIn -eq 0 -and $res.kickOut -eq 1) "the overlay's kick: none at 06:59, one at 07:00:30 ($($res.kickIn)/$($res.kickOut))"
        $null = Assert-RealCheck $id ($res.summary -and $res.summaryText -like '*held 00:00-07:00: 1 done*' -and -not $res.heldLeft) "the summary goes after the window and clears the file ($($res.summaryText.Substring(0, [Math]::Min(120, $res.summaryText.Length))))"
        Write-RealHand $id 'the real clock crossing quiet hours and the push on a real phone are by hand'
    } }

# --- the ask ---------------------------------------------------------------------------

$S['live-alerts-ask.1'] = @{ What = 'the reset ask on planted limited chats - one ask, the askAutoSeconds timer and its own continue at the deadline (Invoke-ChatOverlayCycle), answers continue and Leave, one phone alert (send seam)'; Run = {
        $id = 'live-alerts-ask.1'
        $sb = New-RealSandbox 'ask'
        Use-RealStubs $sb
        $null = New-WaCutChat $sb 'Wa ask chat one' 70 -10
        $null = New-WaCutChat $sb 'Wa ask chat two' 70 -10
        $cmd = (New-WaPhoneConfigPrelude) + "`n" + @'
$script:WaSent = New-Object System.Collections.ArrayList
$script:ChatqLiveSendSeam = { param($o) [void]$script:WaSent.Add($o) }
$cfg = Get-ChatqConfig
Set-ChatqProp $cfg 'autoContinue' 'ask'
Save-ChatqJson $script:ChatqConfigPath $cfg
$now = Get-Date
$cuts = @(Get-ChatqCutOffChats @() -Hours 48)
$ask = Get-ChatqResetAsk -CutOff $cuts -Held @{} -Asked (Read-ChatqAskState) -Jobs @(Get-ChatqJobs) -Limited $false -Now $now
$ctx = @{ ClaudeHome = $script:ChatClaudeHome; Ask = $ask; Config = [pscustomobject]@{ askAutoSeconds = 60 }; AskDue = $null }
$d0 = Update-ChatOverlayAskTimer $ctx $now
$d1 = Update-ChatOverlayAskTimer $ctx $now.AddSeconds(30)
$sent1 = Send-ChatqResetAskAlert $ctx $ask $ask.Keys $now
$sent2 = $script:WaSent.Count
# Leave: the first chat only, then the timer's continue for the second
$keyA = @($ask.Keys)[0]
$left = Complete-ChatqResetAsk $ctx -Answer leave -Keys @($keyA) -Source tray
$ask2 = Get-ChatqResetAsk -CutOff @(Get-ChatqCutOffChats @() -Hours 48) -Held @{} -Asked (Read-ChatqAskState) -Jobs @(Get-ChatqJobs) -Limited $false -Now $now
$ctx.Ask = $ask2
$ctx.AskDue = $null
$due2 = Update-ChatOverlayAskTimer $ctx $now
$cont = Complete-ChatqResetAsk $ctx -Answer continue -Keys @($ask2.Keys) -Source overlay
$again = Complete-ChatqResetAsk $ctx -Answer continue -Keys @($ask2.Keys) -Source overlay
$ol = if (Test-Path -LiteralPath (Join-Path $script:ChatqLogDir 'overlay.log')) { [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'overlay.log')) } else { '' }
'RESULT ' + (@{ askCount = [int]$ask.Count; due0 = ($d0 - $now).TotalSeconds; due1 = ($d1 - $now).TotalSeconds; phone = [string]$sent1; phoneAlerts = $sent2
    leftStale = [bool]$left.Stale; askAfterLeave = [int]$ask2.Count; due2 = ($due2 - $now).TotalSeconds
    queued = @($cont.Queued).Count; seq = @($cont.Queued | ForEach-Object { [int]$_.seq }); againStale = [bool]$again.Stale
    jobs = @(Get-ChatqJobs | Where-Object { $_.state -eq 'queued' }).Count
    continuedLines = ([regex]::Matches($ol, 'ask: continued')).Count; marks = @((Read-ChatqAskState).Keys).Count } | ConvertTo-Json -Compress -Depth 5)
'@
        $r = Invoke-WaPs $sb 'ask' $cmd -TimeoutSec 120
        $res = Get-WaResult $r
        if (-not $res) { $null = Assert-RealCheck $id $false (Get-WaWhy $r); return }
        $null = Assert-RealCheck $id ($res.askCount -eq 2) "a chat cut off by the limit, reset passed: one ask for the $($res.askCount) chats"
        $null = Assert-RealCheck $id ([Math]::Abs($res.due0 - 60) -lt 1 -and [Math]::Abs($res.due1 - 60) -lt 1) "askAutoSeconds 60: the deadline is 60 s from the first look and does not move ($([Math]::Round($res.due0)) / $([Math]::Round($res.due1)))"
        $null = Assert-RealCheck $id ($res.phone -eq 'sent' -and $res.phoneAlerts -eq 1) "away from the PC the ask's alert is handed to the outbox once ($($res.phone))"
        $null = Assert-RealCheck $id (-not $res.leftStale -and $res.askAfterLeave -eq 1) "Leave on one chat is accepted and only that chat leaves the ask; the other chat is still asked ($($res.askAfterLeave))"
        $null = Assert-RealCheck $id ($res.queued -eq 1 -and $res.jobs -eq 1 -and $res.againStale) "the answer continue queued one job (#$(@($res.seq) -join ',')) and a second click finds nothing to answer"
        $null = Assert-RealCheck $id ($res.continuedLines -eq 1) "'ask: continued' once in overlay.log ($($res.continuedLines))"

        # the deadline itself: the host's real pass (Invoke-ChatOverlayCycle) on a fresh sandbox - the
        # 60 s timer carries the ask, and once it is due the pass continues the chats by itself
        $sb2 = New-RealSandbox 'ask-timer'
        Use-RealStubs $sb2
        $t1 = New-WaCutChat $sb2 'Wa timer chat one' 70 -10
        $t2 = New-WaCutChat $sb2 'Wa timer chat two' 70 -10
        $cmd2 = (New-WaPhoneConfigPrelude) + "`n" + @'
$cfg = Get-ChatqConfig
Set-ChatqProp $cfg 'autoContinue' 'ask'
Save-ChatqJson $script:ChatqConfigPath $cfg
$script:ChatOverlayUsageSeam = { @{ Ok = $true; Status = 200; Windows = @() } }
$cx = New-ChatOverlayContext
$cx.WantAsk = $true
$cx.WantUnread = $false
$cx.WantRecent = $false
$cx.Config.askAutoSeconds = 60
$t0 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$sn1 = Invoke-ChatOverlayCycle $cx
$t1 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$dl =[int64](Get-ChatField $sn1.header.ask 'deadline')
$before = @(Get-ChatqJobs | Where-Object { $_.kind -eq 'continue' }).Count
$askBefore = [int]$cx.Ask.Count
# the deadline passes: the next pass continues them
$cx.AskDue.At = (Get-Date).AddSeconds(-1)
$cx.CutAt = [datetime]::MinValue
$sn2 = Invoke-ChatOverlayCycle $cx
$jobs = @(Get-ChatqJobs | Where-Object { $_.kind -eq 'continue' -and $_.state -eq 'queued' })
$marks = @((Read-ChatqAskState).Keys).Count
$ol = if (Test-Path -LiteralPath (Join-Path $script:ChatqLogDir 'overlay.log')) { [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'overlay.log')) } else { '' }
'RESULT ' + (@{ ask = $askBefore; dlLo = ($dl - $t0) / 1000.0; dlHi = ($dl - $t1) / 1000.0;before = $before; queued = $jobs.Count; marks = $marks; askGone = ($null -eq $cx.Ask -and $null -eq $sn2.header.ask)
    answered = [bool]($cx.AskAnswer -and -not $cx.AskAnswer.Stale); timerLog = ([regex]::Matches($ol, 'ask: no answer in 60 s - continuing them')).Count } | ConvertTo-Json -Compress)
'@
        $r2 = Invoke-WaPs $sb2 'asktimer' $cmd2 -TimeoutSec 120
        $res2 = Get-WaResult $r2
        if (-not $res2) { $null = Assert-RealCheck $id $false "the host pass did not answer: $(Get-WaWhy $r2)" }
        else {
            $null = Assert-RealCheck $id ($res2.ask -eq 2 -and $res2.dlLo -ge 59 -and $res2.dlHi -le 61 -and $res2.before -eq 0) "the host's pass asks about both chats and its deadline is 60 s after the pass itself (pass start +$($res2.dlLo) s, pass end +$($res2.dlHi) s), nothing continued before it"
            $null = Assert-RealCheck $id ($res2.queued -eq 2 -and $res2.marks -ge 2 -and $res2.askGone -and $res2.answered -and $res2.timerLog -eq 1) "at the deadline the pass continued both by itself: $($res2.queued) jobs queued, the ask gone, 'no answer in 60 s' in overlay.log"
        }
        Write-RealHand $id 'the magenta row on screen, the real tray/chip click, the balloon and the real limit reset are by hand (tests/live/overlay-host-a.ps1 holds the host fake steps)'
    } }

# --- the host's hour --------------------------------------------------------------------

$S['host-soak-hour.1'] = @{ What = "an hour of the Rust host with autoContinue ask: no PowerShell started for its looks, memory flat (HAND: nothing short of the hour proves it; -Real gate)"; Run = {
        $id = 'host-soak-hour.1'
        Write-RealHand $id "the hour is by hand: Get-Process pwsh count and the host exe's WorkingSet flat over 60 min. The host's children (no PowerShell under it) are TIER0 / sampled by tests/live/overlay-host-a.ps1 host-native-paths.2/.3, not asserted here"
        if (Assert-RealGate $id 'chatq-overlay.exe --host on a sandbox, autoContinue ask, sampled once a minute for 60 min: Get-Process pwsh count and the exe WorkingSet') {
            Write-RealHand $id '-Real given: the hour is not run from here (tests/live/overlay-soak.ps1 -Minutes 60 measures the host; this one needs the go-ahead)'
        }
    } }

# --- auto-continue ------------------------------------------------------------------

$script:WaAutoPrelude = @'
$script:ChatqSpawn = { param($l) $true }
$null = New-Item -ItemType Directory -Path $script:ChatqData -Force
$cfg = Get-ChatqConfig
Set-ChatqProp $cfg 'autoContinue' 'on'
Save-ChatqJson $script:ChatqConfigPath $cfg
$null = Update-ChatqAutoState { param($v) $v.Since = (Get-Date).AddHours(-2) }
'@

$S['auto-continue-clock.1'] = @{ What = 'a closed chat is continued a minute after its reset; one open in a VS Code panel waits to reset + 5 min'; Run = {
        $id = 'auto-continue-clock.1'
        $sb = New-RealSandbox 'clock'
        Use-RealStubs $sb
        $c1 = New-WaCutChat $sb 'Wa closed chat' 2 45
        $c2 = New-WaCutChat $sb 'Wa panel chat' 2 30
        $cmd = $script:WaAutoPrelude + "`n" + @'
$cuts = @(Get-ChatqCutOffChats @() -Hours 48)
$cut1 = @($cuts | Where-Object { $_.Id -eq '__C1__' })[0]
$cut2 = @($cuts | Where-Object { $_.Id -eq '__C2__' })[0]
$r1 = Invoke-ChatqAutoContinueScan -CutOff @($cut1) -Jobs @(Get-ChatqJobs) -Live @() -Source watcher
$panel = [pscustomobject]@{ SessionId = '__C2__'; Pid = 4343; Status = 'idle'; Kind = 'interactive'; Entrypoint = 'claude-vscode' }
$r2 = Invoke-ChatqAutoContinueScan -CutOff @($cut2) -Jobs @(Get-ChatqJobs) -Live @($panel) -Source watcher
$j1 = @($r1.Queued)[0]; $j2 = @($r2.Queued)[0]
$now = Get-Date
$mk = { param($j, $cut)
    $W = New-ChatqWatchState
    $W.blocked[(Get-ChatqLane $j)] = @{ Until = $cut.ResetsAt; Type = 'limit'; Source = 'test'; At = $now }
    Get-ChatqDueTime $W $j $now }
$due1 = & $mk $j1 $cut1
$due2 = & $mk $j2 $cut2
'RESULT ' + (@{ q1 = @($r1.Queued).Count; q2 = @($r2.Queued).Count; kind1 = [string]$j1.kind; defer1 = [string]$j1.deferUntil; defer2 = [string]$j2.deferUntil; why2 = [string]$j2.deferWhy
    dueAfterReset1 = ($due1 - $cut1.ResetsAt).TotalSeconds; dueAfterReset2 = ($due2 - $cut2.ResetsAt).TotalSeconds
    deferAfterReset2 = ((ConvertTo-ChatqDate $j2.deferUntil) - $cut2.ResetsAt).TotalSeconds } | ConvertTo-Json -Compress)
'@
        $cmd = $cmd.Replace('__C1__', $c1.Id).Replace('__C2__', $c2.Id)
        $r = Invoke-WaPs $sb 'clock' $cmd -TimeoutSec 120
        $res = Get-WaResult $r
        if (-not $res) { $null = Assert-RealCheck $id $false (Get-WaWhy $r); return }
        $null = Assert-RealCheck $id ($res.q1 -eq 1 -and $res.kind1 -eq 'continue' -and -not $res.defer1) "a chat with its tab closed: one continue queued, no hold ($($res.kind1))"
        $null = Assert-RealCheck $id ([Math]::Abs($res.dueAfterReset1 - 60) -lt 2) "the watcher picks it $([Math]::Round($res.dueAfterReset1)) s after the reset - a minute"
        $null = Assert-RealCheck $id ($res.q2 -eq 1 -and $res.why2 -eq 'vscode' -and [Math]::Abs($res.deferAfterReset2 - 300) -lt 2 -and [Math]::Abs($res.dueAfterReset2 - 300) -lt 2) "open in a panel: held to reset + $([Math]::Round($res.deferAfterReset2)) s ($($res.why2)), due then"
        Write-RealHand $id 'a real limit reset on a real chat is by hand'
    } }

$S['auto-continue-clock.2'] = @{ What = "a chat held by a terminal's claude is left alone (logged once), queued by the next scan once it is gone"; Run = {
        $id = 'auto-continue-clock.2'
        $sb = New-RealSandbox 'terminal'
        Use-RealStubs $sb
        $c = New-WaCutChat $sb 'Wa terminal chat' 2 30
        $cmd = $script:WaAutoPrelude + "`n" + @'
$cut = @(Get-ChatqCutOffChats @() -Hours 48 | Where-Object { $_.Id -eq '__C__' })[0]
$term = [pscustomobject]@{ SessionId = '__C__'; Pid = 4344; Status = 'idle'; Kind = 'interactive'; Entrypoint = 'cli' }
$r1 = Invoke-ChatqAutoContinueScan -CutOff @($cut) -Jobs @(Get-ChatqJobs) -Live @($term) -Source watcher
$r1b = Invoke-ChatqAutoContinueScan -CutOff @($cut) -Jobs @(Get-ChatqJobs) -Live @($term) -Source watcher
$none = @(Get-ChatqJobs | Where-Object { $_.state -eq 'queued' }).Count
$r2 = Invoke-ChatqAutoContinueScan -CutOff @($cut) -Jobs @(Get-ChatqJobs) -Live @() -Source watcher
$wl = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'watcher.log'))
'RESULT ' + (@{ queued1 = @($r1.Queued).Count; skipped = @($r1.Skipped | ForEach-Object { [string]$_.State }); none = $none; queued2 = @($r2.Queued).Count
    saidOnce = ([regex]::Matches($wl, 'not queued - in a terminal')).Count; queuedLog = ($wl -match 'auto-continue: queued #') } | ConvertTo-Json -Compress)
'@
        $r = Invoke-WaPs $sb 'terminal' $cmd.Replace('__C__', $c.Id) -TimeoutSec 120
        $res = Get-WaResult $r
        if (-not $res) { $null = Assert-RealCheck $id $false (Get-WaWhy $r); return }
        $null = Assert-RealCheck $id ($res.queued1 -eq 0 -and (@($res.skipped) -join ',') -eq 'terminal' -and $res.none -eq 0) "a terminal's claude holds the chat: nothing queued, skipped as $(@($res.skipped) -join ',')"
        $null = Assert-RealCheck $id ($res.saidOnce -eq 1) "watcher.log says 'not queued - in a terminal' once ($($res.saidOnce))"
        $null = Assert-RealCheck $id ($res.queued2 -eq 1 -and $res.queuedLog) 'the claude gone: the next look queues one'
        Write-RealHand $id "a real terminal claude waiting out a real limit is by hand"
    } }

try { $code = Invoke-RealScenarios -Name 'real-watch-a' -Scenarios $S -Only $Only -List:$List -Real:$Real }
finally { Stop-WaProcs }
exit $code
