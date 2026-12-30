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
  collect-row-states.2    the Rust side, cargo test of collect/tests/recent.rs.
  chatqd-throwaway-root.1 a real chatqd on a throwaway root (the sandbox's tool copy):
                          queue empty, then a queued job picked and run on the stub
                          claude, lock freed, nothing handed over.
  chatqd-throwaway-root.4 a job put off, chatqd waiting: the now wake runs it, the
                          stop file frees the lock.
  chatqd-throwaway-root.5 chatqd killed while the stub claude runs: the stub ends with
                          it, and the next watcher marks the job interrupted
                          (native/SPEC.md, "Orphan semantics").
  chatqd-throwaway-root.6 chatqd's private bytes while it waits (wake touched) and the
                          step's peak while the stub runs.
  chatqd-throwaway-root.7 no visible top-level window from chatqd or its steps while
                          steps run, and chatqd is a GUI-subsystem exe.
  host-soak-hour.1        the hour's soak of the Rust host (-Real gate; the host's
                          children are sampled by overlay-host-a.ps1).

Stays by hand: the real Codex panel, VS Code's own Ctrl+V, the real hour against
ntfy.sh and this PC's firewall GPO, a real Claude /clear, AV prompts.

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
    . (Join-Path $PSScriptRoot 'rig-exe.ps1')
    $from = Get-RigExeFolder -Repo $script:RealRoot
    if ($from -and (Test-Path -LiteralPath (Join-Path $from 'chatqd.exe'))) {
        $v = Invoke-WaProc (Join-Path $from 'chatqd.exe') @('version', '--root', $script:RealRoot) 20
        if ($v.Exit -eq 0 -and $v.Out.Trim() -eq "chatqd $want $script:WaTarget") { $script:WaExe = Join-Path $from 'chatqd.exe'; return $script:WaExe }
    }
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
    # the sandbox came with a chatqd.exe (New-RealSandbox): none is the case here
    if ($NoExe) { Remove-Item -LiteralPath (Join-Path $sb.Tool "bin\current\$script:WaTarget\chatqd.exe") -Force -EA SilentlyContinue }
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
$d = Join-Path $script:ChatRoot 'data'
$null = New-Item -ItemType Directory -Path $d -Force
$lk = [System.IO.File]::Open((Join-Path $d 'watcher.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq '__ID__' -Prompt '__PROMPT__' *> $null } finally { $lk.Dispose() }
$f = @(Get-ChildItem -LiteralPath (Join-Path $d 'queue') -Filter '*.json' -File | Sort-Object LastWriteTimeUtc)[-1].FullName
$j = [System.IO.File]::ReadAllText($f, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
if ('__DEFER__' -eq '1') {
    $j | Add-Member -NotePropertyName deferUntil -NotePropertyValue ((Get-Date).AddHours(1).ToUniversalTime().ToString('o')) -Force
    [System.IO.File]::WriteAllText($f, ($j | ConvertTo-Json -Depth 10), (New-Object System.Text.UTF8Encoding $false))
}
'RESULT ' + (@{ id = [string]$j.id; seq = [int]$j.seq; state = [string]$j.state } | ConvertTo-Json -Compress)
'@
    $cmd = $cmd.Replace('__ID__', $Chat.Id).Replace('__PROMPT__', $Prompt).Replace('__DEFER__', $(if ($Defer) { '1' } else { '0' }))
    $r = Invoke-WaPs $sb $Name $cmd -TimeoutSec 120
    return (Get-WaResult $r)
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
'RESULT ' + (@{ text = ((chatrestore *>&1 | Out-String -Width 400) -replace '\s+', ' ') } | ConvertTo-Json -Compress)
'@
        $r = Invoke-WaPs $sb 'list' $cmd -TimeoutSec 120
        $res = Get-WaResult $r
        $null = Assert-RealCheck 'codex-archive.1' ($res -and $res.text.Contains($title) -and $res.text.Contains($title2)) "chatrestore lists both chatq's archive (manifest) and one archived the panel's way (file moved by this script; no manifest) ($(if ($res) { $res.text } else { Get-WaWhy $r }))"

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
$d = Join-Path $script:ChatRoot 'data'
$null = New-Item -ItemType Directory -Path $d -Force
$lk = [System.IO.File]::Open((Join-Path $d 'watcher.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq 'Wa paste chat' *> $null } finally { $lk.Dispose() }
$q = Join-Path $d 'queue'
$j = [System.IO.File]::ReadAllText(@(Get-ChildItem -LiteralPath $q -Filter '*.json' -File)[-1].FullName, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
$files = @(Get-ChildItem -LiteralPath (Join-Path $q $j.id) -File -EA SilentlyContinue)
$list = (chatq *>&1 | Out-String -Width 400)
'RESULT ' + (@{ id = [string]$j.id; files = @($files | ForEach-Object { [string]$_.Name }); prompt = [System.IO.File]::ReadAllText((Join-Path $q $j.promptFile), [System.Text.Encoding]::UTF8); list = ($list -replace '\s+', ' '); queueImage = (Test-Path -LiteralPath (Join-Path $q 'image.png')) } | ConvertTo-Json -Compress)
'@
        $r = Invoke-WaPs $sb 'paste' $cmd -TimeoutSec 180 -Env @{ CHATQ_EDITOR = $editor }
        $res = Get-WaResult $r
        $null = Assert-RealCheck 'attach-clipboard.1' ($res -and @($res.files).Count -eq 1 -and @($res.files)[0] -eq 'image.png' -and -not $res.queueImage) "the pasted image moved into the job's folder ($(if ($res) { 'files ' + (@($res.files) -join ',') } else { Get-WaWhy $r }))"
        $null = Assert-RealCheck 'attach-clipboard.1' ($res -and ([string]$res.prompt).Contains("($($res.id)/image.png)")) "the prompt's link follows it: <job id>/image.png ($(if ($res) { $res.prompt -replace '\s+', ' ' }))"
        $null = Assert-RealCheck 'attach-clipboard.1' ($res -and $res.list -like '*+1 file*') "the list says +1 file ($(if ($res) { $res.list }))"
        Write-RealHand 'attach-clipboard.1' "where VS Code really saves a pasted image (its own save location) is by hand: the editor stub here writes image.png beside the prompt itself, so the checks above prove chatq's pickup of a file beside the prompt (also TIER0 in the Rust tests), not VS Code's paste"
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
            # a job, then the watcher again: picked and run on the stub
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
            $null = Assert-RealCheck $id ($wl2 -match 'queue empty' -and (Test-WaLockFree (Join-Path $sb.Data 'watcher.lock')) -and @(Get-ChildItem -LiteralPath $sb.Capture -Filter 'spawn-*.json' -EA SilentlyContinue).Count -eq 0) 'queue empty after it, the lock freed, no launch recorded (nothing handed over)'
        }
        finally { Stop-WaProcs; Stop-WaSandboxProcs $sb }
        Write-RealHand $id "a handoff is obsolete: the pick replaced it; a launch on this PC's real data/ stays by hand"
    } }

$S['chatqd-throwaway-root.4'] = @{ What = 'a job put off, chatqd waiting: the now wake runs it, the stop file frees the lock'; Run = {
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
            $null = Invoke-WaPs $sb 'now' '[System.IO.File]::WriteAllText((Join-Path $script:ChatRoot ''data\wake''), ''now'')' -TimeoutSec 60
            $ran = Wait-WaUntil 150 { @(Get-WaJobs $sb)[0].state -eq 'done' }
            $null = Assert-RealCheck $id ($ran -and (Read-WaFile $wl) -match 'woken: -Now') "the now wake woke it ('woken: -Now') and the job ran to done ($(@(Get-WaJobs $sb)[0].state))"
            # a second job, put off again, then stop
            $null = Add-WaJob $sb $chat 'wa stop me' -Defer -Name 'addjob2'
            $null = $p.WaitForExit(60000)
            $p = Start-WaChatqd $sb
            $null = Wait-WaUntil 120 { $l = Read-WaJson (Join-Path $sb.Data 'native\last.json'); $l -and $l.state -eq 'holding' -and [int]$l.pid -eq $p.Id }
            [System.IO.File]::WriteAllText((Join-Path $sb.Data 'stop'), '', $script:RealUtf8)
            $exited = $p.WaitForExit(30000)
            $last = Read-WaJson (Join-Path $sb.Data 'native\last.json')
            $null = Assert-RealCheck $id ($exited -and $p.ExitCode -eq 0 -and (Test-WaLockFree (Join-Path $sb.Data 'watcher.lock')) -and (Read-WaFile $wl) -match 'stop requested') "the stop file: chatqd ended (exit $(if ($exited) { $p.ExitCode } else { 'never' })), 'stop requested', the lock freed"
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
    $running = Wait-WaUntil 400 { @(Get-WaJobs $sb)[0].state -eq 'running' }
    return [pscustomobject]@{ Proc = $p; Job = $job; Chat = $chat; Running = $running }
}

$S['chatqd-throwaway-root.5'] = @{ What = 'chatqd killed while the stub claude runs: the stub ends with it, and the next watcher marks the job interrupted'; Run = {
        if (-not (Get-WaExe)) { Write-RealHand 'chatqd-throwaway-root.5' "no chatqd: $script:WaExeWhy"; return }
        $id = 'chatqd-throwaway-root.5'
        $sb = New-WaRoot 'midstep'
        try {
            $run = Start-WaBusyRun $sb 60
            $null = Assert-RealCheck $id $run.Running 'the job is running on the slow stub'
            $kids = @(Get-WaDescendants $run.Proc.Id | Where-Object { $_.Name -match '^(powershell|pwsh)\.exe$' })
            $null = Assert-RealCheck $id ($kids.Count -ge 1) "the stub's PowerShell is under chatqd, which runs the CLI itself ($(($kids | ForEach-Object { $_.ProcessId }) -join ','))"
            # one that outlives the kill keeps the sandbox cwd open: remember it to stop it in finally
            # (wait until the stub itself is under chatqd: the job is 'running' a moment before the stub starts)
            $rootPid = $run.Proc.Id
            $script:WaOrphans = @()
            $null = Wait-WaUntil 30 {
                $script:WaOrphans = @(Get-WaDescendants $rootPid | ForEach-Object { [pscustomobject]@{ Pid = [int]$_.ProcessId; Name = [string]$_.Name } })
                @($script:WaOrphans | Where-Object { $_.Name -match '^fake' -or $_.Name -eq 'cmd.exe' }).Count -ge 1
            }
            $orphans = @($script:WaOrphans)
            Stop-Process -Id $run.Proc.Id -Force
            $script:WaStill = @()
            $null = Wait-WaUntil 20 {
                $script:WaStill = @($script:WaOrphans | Where-Object { $q = Get-Process -Id $_.Pid -EA SilentlyContinue; $q -and ($q.ProcessName + '.exe') -eq $_.Name })
                $script:WaStill.Count -eq 0
            }
            $still = @($script:WaStill)
            $null = Assert-RealCheck $id ($orphans.Count -ge 1 -and $still.Count -eq 0) "what chatqd had started ended with it ($($orphans.Count) before, left: $(($still | ForEach-Object { "$($_.Name) $($_.Pid)" }) -join ', '))"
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

# --- the host's hour --------------------------------------------------------------------

$S['host-soak-hour.1'] = @{ What = "an hour of the Rust host with autoContinue ask: no PowerShell started for its looks, memory flat (HAND: nothing short of the hour proves it; -Real gate)"; Run = {
        $id = 'host-soak-hour.1'
        Write-RealHand $id "the hour is by hand: Get-Process pwsh count and the host exe's WorkingSet flat over 60 min. The host's children (no PowerShell under it) are TIER0 / sampled by tests/live/overlay-host-a.ps1 host-native-paths.2/.3, not asserted here"
        if (Assert-RealGate $id 'chatq-overlay.exe --host on a sandbox, autoContinue ask, sampled once a minute for 60 min: Get-Process pwsh count and the exe WorkingSet') {
            Write-RealHand $id '-Real given: the hour is not run from here (tests/live/overlay-soak.ps1 -Minutes 60 measures the host; this one needs the go-ahead)'
        }
    } }

try { $code = Invoke-RealScenarios -Name 'real-watch-a' -Scenarios $S -Only $Only -List:$List -Real:$Real }
finally { Stop-WaProcs }
exit $code
