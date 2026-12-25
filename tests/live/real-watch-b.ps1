<#
Headless stand-ins for the by-hand steps of TESTING.md and
docs/testing-by-hand.md about the watcher's wake and
survival, the overlay's start with no exe and its survival, the native
watcher's listening hour and the real-CLI questions. Built on
tests/live/real-kit.ps1 (dot-sourced at the top). Nothing real is run: no
claude, no ntfy.sh, no firewall rule; what needs one prints
HAND <id> : run with -Real (<what it calls>).

    powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\real-watch-b.ps1 [-Only <id>[,<id>]] [-List] [-Real]
    pwsh       -NoProfile -File tests/live/real-watch-b.ps1

Scenario (the by-hand step it stands in for)
  power-request.1          "Keep-awake on a real PC": the real
                           [Set-ChatqKeepAwake](src/watcher.ps1) inside the real
                           [Invoke-ChatqWatchLoop](src/watcher.ps1) of a sandbox copy,
                           SetThreadExecutionState recorded by a stand-in type of the
                           same name: on for a wait under 6 h, off for 7 h, on for an
                           -At 7 h out, released at the loop's end. The OS's own list
                           (powercfg /requests, which needs elevation) is behind -Real.
  overlay-missing-exe.1    S64: [Start-ChatOverlayAuto](src/overlay.ps1) in a child
                           that loaded a sandbox copy with nothing staged: 'off', the miss
                           line once, panel-missing.json, never 'failed'; a newer cargo
                           build in native/overlay/target is not started.
  watcher-survival.1       S9: a real hidden watcher started by
                           [Request-ChatqWatcher](src/commands.ps1) from a stand-in
                           terminal shell, a far-off job making it wait; the shell is
                           killed alone (a closed terminal), then the shell's tree and then
                           a KILL_ON_JOB_CLOSE job are measured.
  overlay-survival.1       S23 item 12: the real exe staged in a sandbox copy,
                           started by chatoverlay from a stand-in terminal; the shell and
                           its launcher end; a KILL_ON_JOB_CLOSE job and the
                           Invoke-CimMethod Win32_Process Create route are measured.
  overlay-launch-survival.1  S33 item 12: the Win32_Process Create launch from a
                           stand-in parent, taskkill /T of the parent's tree, the survivor.
  overlay-step-smoke.1     smoke: the step's look on one cut-off chat under 5.1
                           and pwsh 7, the peak private MB read from a job object
                           against 120/150 MB, cutOff=1 compiles=0 wmi=0, files left.
  watcher-ntfy-soak.1/.2/.3  S59.1, S59.2, S59.7: the real chatqd listening
                           to a loopback fake ntfy for seconds, not an hour: memory
                           samples, junk refused as format, no step run, no false
                           'no ack', the topic in no log. The hour, the day and the
                           firewall rule are behind -Real.
  watcher-junk-throttle.1/.2  S59.4: 20 junk posts, replies.log throttled to one
                           line a stage; the 5 minute roll-over '(and N more' is .2
                           (a 5.5 minute real-time wait, behind -Real).
  real-claude-limit.1..5   S35 open items, S46 spike, S47 open S46 items,
                           S26 item 8, S49 item 1: the stub-able
                           halves; the real CLI halves are behind -Real.
  spike-gate-hour.1        S58 step 8: the spike log's minute 45-60 reader on a
                           fixture; the hour is behind -Real.

What stays by hand: a real machine's power list read elevated, Windows Terminal's and
VS Code's real teardown, the firewall prompt and an hour or a day against ntfy.sh, a
real reset on a real subscription, VS Code's own panel and the terminal prompt,
macOS. Artifacts: data/live/real-watch-b/<name>/. The exit code is the number of FAIL
lines.
#>
param([string[]]$Only, [switch]$List, [switch]$Real)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'real-kit.ps1')

$script:WbRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:WbUtf8 = New-Object System.Text.UTF8Encoding $false
$script:WbPs51 = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'

# --- helpers ------------------------------------------------------------------------

function Read-WbFile([string]$Path) {
    # a file another process may be appending to: shared read, '' when absent
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    try {
        $fs = New-Object System.IO.FileStream($Path, 'Open', 'Read', 'ReadWrite,Delete')
        try { $r = New-Object System.IO.StreamReader($fs, $script:WbUtf8); return $r.ReadToEnd() } finally { $fs.Dispose() }
    }
    catch { return '' }
}

function Wait-WbFor([scriptblock]$Test, [int]$Ms = 20000, [int]$StepMs = 200) {
    $t = [System.Diagnostics.Stopwatch]::StartNew()
    while ($t.ElapsedMilliseconds -lt $Ms) {
        $v = & $Test
        if ($v) { return $true }
        Start-Sleep -Milliseconds $StepMs
    }
    return [bool](& $Test)
}

function Get-WbPwsh7 {
    $c = Get-Command pwsh -CommandType Application -EA SilentlyContinue | Select-Object -First 1
    if ($c) { return $c.Source }
    $d = Join-Path $script:WbRoot 'data\pwsh\pwsh.exe'
    if (Test-Path -LiteralPath $d) { return $d }
    return $null
}

function Test-WbAlive([int]$ProcessId) {
    if ($ProcessId -le 0) { return $false }
    try { $p = [System.Diagnostics.Process]::GetProcessById($ProcessId); $e = $p.HasExited; $p.Dispose(); return (-not $e) } catch { return $false }
}

function Stop-WbPid([int]$ProcessId) {
    # only a pid this script learned of from its own sandbox
    if ($ProcessId -gt 0 -and (Test-WbAlive $ProcessId)) { try { Stop-Process -Id $ProcessId -Force -EA Stop } catch {} }
}

function Get-WbRows([string]$Text, [string]$Tag = 'RESULT') {
    # 'RESULT {json}' lines of a child's output, parsed
    @(foreach ($m in [regex]::Matches($Text, "(?m)^$Tag (\{.*\})\s*$")) { $m.Groups[1].Value | ConvertFrom-Json })
}

# a job object: KILL_ON_JOB_CLOSE, process membership, the peak commit of its members
if (-not ('WbJob' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class WbJob {
    [StructLayout(LayoutKind.Sequential)] struct BASIC { public long PerProcessUserTimeLimit; public long PerJobUserTimeLimit; public uint LimitFlags; public UIntPtr MinWs; public UIntPtr MaxWs; public uint ActiveProcessLimit; public UIntPtr Affinity; public uint PriorityClass; public uint SchedulingClass; }
    [StructLayout(LayoutKind.Sequential)] struct IOC { public ulong a, b, c, d, e, f; }
    [StructLayout(LayoutKind.Sequential)] struct EXT { public BASIC Basic; public IOC Io; public UIntPtr ProcessMemoryLimit; public UIntPtr JobMemoryLimit; public UIntPtr PeakProcessMemoryUsed; public UIntPtr PeakJobMemoryUsed; }
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateJobObjectW(IntPtr a, string name);
    [DllImport("kernel32.dll")] static extern bool SetInformationJobObject(IntPtr job, int cls, ref EXT info, int len);
    [DllImport("kernel32.dll")] static extern bool QueryInformationJobObject(IntPtr job, int cls, out EXT info, int len, IntPtr ret);
    [DllImport("kernel32.dll")] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr proc);
    [DllImport("kernel32.dll")] static extern bool IsProcessInJob(IntPtr proc, IntPtr job, out bool result);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    public static IntPtr Create(bool killOnClose) {
        IntPtr j = CreateJobObjectW(IntPtr.Zero, null);
        if (j == IntPtr.Zero) throw new Exception("CreateJobObject failed " + Marshal.GetLastWin32Error());
        EXT e = new EXT();
        if (killOnClose) e.Basic.LimitFlags = 0x2000;
        if (!SetInformationJobObject(j, 9, ref e, Marshal.SizeOf(typeof(EXT)))) throw new Exception("SetInformationJobObject failed " + Marshal.GetLastWin32Error());
        return j;
    }
    // PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_QUERY_INFORMATION
    public static bool Assign(IntPtr job, int pid) {
        IntPtr p = OpenProcess(0x0100 | 0x0001 | 0x0400, false, pid);
        if (p == IntPtr.Zero) return false;
        try { return AssignProcessToJobObject(job, p); } finally { CloseHandle(p); }
    }
    public static bool InJob(IntPtr job, int pid) {
        IntPtr p = OpenProcess(0x0400, false, pid);
        if (p == IntPtr.Zero) return false;
        try { bool r; return IsProcessInJob(p, job, out r) && r; } finally { CloseHandle(p); }
    }
    public static long PeakProcessBytes(IntPtr job) {
        EXT e; if (!QueryInformationJobObject(job, 9, out e, Marshal.SizeOf(typeof(EXT)), IntPtr.Zero)) return -1;
        return (long)(ulong)e.PeakProcessMemoryUsed;
    }
    public static void Close(IntPtr job) { CloseHandle(job); }
}
'@
}

# the tool copy of a sandbox: the data the loader makes under it, for the log readers
function Get-WbLog($Sb, [string]$Name) { Read-WbFile (Join-Path (Join-Path $Sb.Data 'logs') $Name) }

# a transcript cut off by the limit, as Claude Code writes it (tests/sections/sandbox.ps1 New-FakeChat -CutOff)
function New-WbCutChat {
    param($Sb, [string]$Title, [string]$Folder = 'projCut', [double]$HoursAgo = 2, [long]$ResetsAt, [string]$Id = [guid]::NewGuid().ToString())
    $cwd = Join-Path $Sb.Work $Folder
    $null = New-Item -ItemType Directory -Path $cwd -Force
    $dir = Join-Path (Join-Path $Sb.ClaudeHome 'projects') (Get-RealSlug $cwd)
    $null = New-Item -ItemType Directory -Path $dir -Force
    $path = Join-Path $dir "$Id.jsonl"
    $t = (Get-Date).ToUniversalTime().AddHours(-$HoursAgo)
    $b = New-Object System.Text.StringBuilder
    $ts = $t.AddMinutes(-9).ToString('o')
    [void]$b.AppendLine(([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = 'carry on' }
            uuid = [guid]::NewGuid().ToString(); timestamp = $ts; permissionMode = 'auto'; cwd = $cwd; sessionId = $Id } | ConvertTo-Json -Compress -Depth 6))
    [void]$b.AppendLine(([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = $ts; cwd = $cwd; sessionId = $Id
            message = [ordered]@{ model = 'claude-opus-5'; id = 'msg_1'; type = 'message'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'reply 1' }); stop_reason = 'end_turn' } } | ConvertTo-Json -Compress -Depth 8))
    [void]$b.AppendLine(([ordered]@{ type = 'ai-title'; aiTitle = $Title; sessionId = $Id } | ConvertTo-Json -Compress))
    [void]$b.AppendLine(([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = $t.ToString('o')
            message = [ordered]@{ model = '<synthetic>'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = "You've hit your session limit" }) }
            quotaLimits = [ordered]@{ status = 'rejected'; resetsAt = $ResetsAt; rateLimitType = 'five_hour' }
            error = 'rate_limit'; isApiErrorMessage = $true; cwd = $cwd; sessionId = $Id } | ConvertTo-Json -Compress -Depth 8))
    [System.IO.File]::WriteAllText($path, $b.ToString(), $script:WbUtf8)
    (Get-Item -LiteralPath $path).LastWriteTime = $t.ToLocalTime()
    [pscustomobject]@{ Path = $path; Id = $Id; Cwd = $cwd; Title = $Title }
}

$S = [ordered]@{}

# --- power-request.1 : the keep-awake rule on the real loop --------------------------------------------

$S['power-request.1'] = @{ What = 'the real keep-awake in the real watch loop - on under 6 h, off at 7 h, on for -At 7 h, released at the end; the OS list behind -Real'; Run = {
        $sb = New-RealSandbox 'power'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $chat = New-RealChat $sb -Title 'Power chat' -Prompts @('hello')
        # the loop of the sandbox's copy, SetThreadExecutionState recorded instead of called
        $cmd = @"
Add-Type -TypeDefinition 'public static class ChatqPower { public static System.Collections.Generic.List<uint> Calls = new System.Collections.Generic.List<uint>(); public static uint SetThreadExecutionState(uint f) { Calls.Add(f); return 0; } }'
function Sync-ChatqAskHook { `$null }
function Invoke-ChatqWatchAutoScan { param(`$W) 0 }
function Send-ChatqUsageSoon { param(`$W, `$Queued) `$null }
function Wait-ChatqUntil { param([datetime]`$When) Set-Content -LiteralPath `$script:ChatqStopPath -Value 'stop' -Encoding ASCII }
function Invoke-WbCase([string]`$Name, [string]`$InArg, [int]`$DeferHours) {
    foreach (`$f in @(Get-ChildItem -LiteralPath `$script:ChatqQueueDir -Filter *.json -File -EA SilentlyContinue)) { Remove-Item -LiteralPath `$f.FullName -Force }
    `$lk = [System.IO.File]::Open(`$script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
    try { if (`$InArg) { chatq '$($chat.Id)' -Prompt 'later' -In `$InArg *> `$null } else { chatq '$($chat.Id)' -Prompt 'later' *> `$null } } finally { `$lk.Dispose() }
    `$j = @(Get-ChatqJobs)[-1]
    if (`$DeferHours) { Set-ChatqProp `$j 'deferUntil' ((Get-Date).AddHours(`$DeferHours).ToUniversalTime().ToString('o')); `$null = Save-ChatqJob `$j }
    [ChatqPower]::Calls.Clear()
    `$script:ChatqAwake = `$false
    Remove-Item -LiteralPath `$script:ChatqStopPath -Force -EA SilentlyContinue
    Invoke-ChatqWatchLoop -Foreground *> `$null
    'RESULT ' + (@{ name = `$Name; calls = @([ChatqPower]::Calls | ForEach-Object { [string]`$_ }) } | ConvertTo-Json -Compress)
}
Invoke-WbCase 'in-3h' '3h' 0
Invoke-WbCase 'defer-7h' '' 7
Invoke-WbCase 'at-7h' '7h' 0
Invoke-WbCase 'defer-2h' '' 2
"@
        $r = Invoke-RealPs $sb 'power-loop' $cmd -TimeoutSec 240
        $rows = Get-WbRows $r.Out
        $by = @{}
        foreach ($x in $rows) { $by[[string]$x.name] = @($x.calls) }
        $on = '2147483649'; $off = '2147483648'
        $why = "exit $($r.Exit) timedOut=$($r.TimedOut) rows=$($rows.Count) err: $(($r.Err -replace '\s+', ' ').Trim()) out: $(($r.Out -replace '\s+', ' ').Trim())"
        $null = Assert-RealCheck 'power-request.1' ($rows.Count -eq 4) "the loop ran its four waits in the sandbox copy ($(if ($rows.Count -eq 4) { 'ok' } else { $why }))"
        $c = $by['in-3h']
        $null = Assert-RealCheck 'power-request.1' ($c.Count -eq 2 -and $c[0] -eq $on -and $c[1] -eq $off) "a job -In 3h: the system-required request taken (ES_CONTINUOUS|ES_SYSTEM_REQUIRED = $on), released with ES_CONTINUOUS ($off) when the loop ended: $($c -join ',')"
        $c = $by['defer-7h']
        $null = Assert-RealCheck 'power-request.1' ($rows.Count -ge 2 -and @($c | Where-Object { $_ -eq $on }).Count -eq 0) "a deferral 7 h out (no -At): nothing held awake: [$($c -join ',')]"
        $c = $by['at-7h']
        $null = Assert-RealCheck 'power-request.1' ($c.Count -eq 2 -and $c[0] -eq $on -and $c[1] -eq $off) "-In 7 h (the user's own time): held awake however far, then released: $($c -join ',')"
        $c = $by['defer-2h']
        $null = Assert-RealCheck 'power-request.1' ($c.Count -eq 2 -and $c[0] -eq $on -and $c[1] -eq $off) "a deferral 2 h out: held awake, released at the end: $($c -join ',')"
        if (Assert-RealGate 'power-request.1' 'powercfg /requests, elevated, while Set-ChatqKeepAwake $true holds a real SetThreadExecutionState') {
            $cmd2 = @"
Set-ChatqKeepAwake `$true
`$a = (& powercfg.exe /requests 2>&1 | Out-String)
Set-ChatqKeepAwake `$false
`$b = (& powercfg.exe /requests 2>&1 | Out-String)
'RESULT ' + (@{ held = `$a; released = `$b; pid = `$PID } | ConvertTo-Json -Compress)
"@
            $r2 = Invoke-RealPs $sb 'power-real' $cmd2 -TimeoutSec 60
            $x = @(Get-WbRows $r2.Out)[0]
            if ($x -and ([string]$x.held) -match 'administrator') { Write-RealHand 'power-request.1' 'powercfg /requests needs an elevated shell: run this file from one with -Real' }
            elseif ($x) {
                $name = [regex]::Escape((Split-Path -Leaf $script:WbPs51))
                $null = Assert-RealCheck 'power-request.1' (([string]$x.held) -match "(?s)SYSTEM:.*$name" -and ([string]$x.released) -notmatch "(?s)SYSTEM:\s*\r?\n\[[^\r\n]*$name") "powercfg /requests lists the watcher's PowerShell under SYSTEM while held and not after"
            }
            else { Write-RealFail 'power-request.1' "no RESULT from the real run: $($r2.Out) $($r2.Err)" }
        }
    } }

# --- overlay-missing-exe.1 : S64, no staged exe -------------------------------------------------------------

$S['overlay-missing-exe.1'] = @{ What = 'S64: a start with nothing staged says off, once, with what to do - never failed; a newer cargo build is not started'; Run = {
        $sb = New-RealSandbox 'noexe'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        # the sandbox copy is a checkout (native/overlay/Cargo.toml) with a cargo build newer than anything, and no bin/<version>
        $null = New-Item -ItemType Directory -Path (Join-Path $sb.Tool 'native\overlay\target\release') -Force
        [System.IO.File]::WriteAllText((Join-Path $sb.Tool 'native\overlay\Cargo.toml'), '', $script:WbUtf8)
        [System.IO.File]::WriteAllBytes((Join-Path $sb.Tool 'native\overlay\target\release\chatq-overlay.exe'), [byte[]](1, 2, 3))
        $cmd = @"
Write-Output ('VERSION ' + (Get-ChatOverlayPanelVersion))
`$one = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "`$_" })
Write-Output ('AUTO1 ' + (`$one -join '|'))
`$two = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "`$_" })
Write-Output ('AUTO2 ' + (`$two -join '|'))
`$proc = @(Start-ChatOverlayProcess *>&1)
Write-Output ('PROC ' + ((`$proc | ForEach-Object { if (`$_ -is [System.Management.Automation.InformationRecord]) { 'said:' + ([string]`$_.MessageData).Trim() } else { [string]`$_ } }) -join '|'))
`$by = @(chatoverlay *>&1 | ForEach-Object { "`$_" })
Write-Output ('BYNAME ' + (`$by -join '|'))
Write-Output ('MISSFIX ' + (Get-ChatOverlayPanelMissing (Get-ChatOverlayPanelVersion)).Fix)
"@
        $r = Invoke-RealPs $sb 'noexe' $cmd -TimeoutSec 120
        $line = { param($tag) $m = [regex]::Match($r.Out, "(?m)^$tag (.*)$"); if ($m.Success) { $m.Groups[1].Value.TrimEnd() } else { $null } }
        $ver = & $line 'VERSION'
        $a1 = & $line 'AUTO1'; $a2 = & $line 'AUTO2'; $proc = & $line 'PROC'; $by = & $line 'BYNAME'; $fix = & $line 'MISSFIX'
        $null = Assert-RealCheck 'overlay-missing-exe.1' ($ver -match '^\d+\.\d+\.\d+' -and $a1 -ceq 'off' -and $a2 -ceq 'off') "Start-ChatOverlayAuto says '$a1' then '$a2' for $ver (never 'failed')"
        $log = Get-WbLog $sb 'overlay.log'
        $miss = @([regex]::Matches($log, "(?m)no overlay for $([regex]::Escape([string]$ver)) - ([^\r\n]+)"))
        $null = Assert-RealCheck 'overlay-missing-exe.1' ($miss.Count -eq 1 -and $miss[0].Value -match 'is not there' -and $miss[0].Value -match 'native\\stage\.ps1') "overlay.log has the miss line once for $ver with the stage.ps1 command ($($miss.Count) line(s)): $(if ($miss.Count) { $miss[0].Value })"
        $null = Assert-RealCheck 'overlay-missing-exe.1' ($log -notmatch 'auto-start failed' -and $log -notmatch 'failed to start') "overlay.log says nothing failed"
        $pm = Join-Path $sb.Data 'native\panel-missing.json'
        $pj = if (Test-Path -LiteralPath $pm) { Get-Content -LiteralPath $pm -Raw | ConvertFrom-Json } else { $null }
        $null = Assert-RealCheck 'overlay-missing-exe.1' ($pj -and [string]$pj.version -ceq [string]$ver) "data/native/panel-missing.json keeps the version said ($(if ($pj) { $pj.version } else { 'no file' }))"
        $null = Assert-RealCheck 'overlay-missing-exe.1' ($proc -match 'said:cannot start the overlay: no chatq-overlay.exe for' -and $proc -match '\|False$' -and $by -match 'cannot start the overlay: no chatq-overlay.exe for' -and $by -match 'native\\stage\.ps1') "at the shell: Start-ChatOverlayProcess returns false and says what to do; chatoverlay by name says it again: $proc"
        $alive = @(Get-Process -Name 'chatq-overlay' -EA SilentlyContinue | Where-Object { try { $_.Path -and $_.Path.StartsWith($sb.Root, [StringComparison]::OrdinalIgnoreCase) } catch { $false } })
        $null = Assert-RealCheck 'overlay-missing-exe.1' ($alive.Count -eq 0 -and $fix -match 'native\\stage\.ps1') "the checkout's own cargo build was not started ($($alive.Count) process from the sandbox); the fix is '$fix'"
        Write-RealHand 'overlay-missing-exe.1' 'S64 items 1 and 3 (staged: the real tray, Ctrl+Alt+Shift+D) stay by hand; this was the not-staged half on a sandbox copy'
    } }

# --- processes: a stand-in terminal, a job, a sandbox's own ----------------------------------------

function Get-WbCmdText($P) {
    # a process's command line, a -EncodedCommand body decoded (the watcher and the overlay's launcher start so)
    $c = [string]$P.CommandLine
    if ($c -match '-EncodedCommand\s+([A-Za-z0-9+/=]+)') {
        try { $c += ' :: ' + [System.Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($Matches[1])) } catch {}
    }
    return $c
}

function Get-WbSbProcs([string]$Root) {
    # the processes of one sandbox: its exe path or its command line (decoded) names the sandbox's folder
    @(Get-CimInstance Win32_Process -EA SilentlyContinue | Where-Object {
            $_.ProcessId -ne $PID -and (([string]$_.ExecutablePath).StartsWith($Root, [StringComparison]::OrdinalIgnoreCase) -or
                (Get-WbCmdText $_).IndexOf($Root, [StringComparison]::OrdinalIgnoreCase) -ge 0)
        })
}

function Stop-WbSb([string]$Root) {
    # in a finally: only what names this sandbox's folder
    foreach ($pass in 1, 2) {
        foreach ($p in @(Get-WbSbProcs $Root)) { try { Stop-Process -Id $p.ProcessId -Force -EA Stop } catch {} }
        Start-Sleep -Milliseconds 400
    }
}

function Test-WbLockHeld([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $false }
    try { $fs = [System.IO.File]::Open($Path, 'Open', 'ReadWrite', 'None'); $fs.Dispose(); return $false } catch { return $true }
}

function Start-WbShell {
    # a stand-in terminal: a hidden Windows PowerShell that loads the sandbox's copy of the tool, waits for
    # <Tag>.go, runs -Action (which writes <Tag>.ready) and then idles like a prompt would
    param($Sb, [string]$Tag, [string]$Action, [string]$Lead = '')
    $tool = (Join-Path $Sb.Tool 'Chat-Session-Agent-Mk5.ps1').Replace("'", "''")
    $go = (Join-Path $Sb.Out "$Tag.go").Replace("'", "''")
    $err = (Join-Path $Sb.Out "$Tag.err").Replace("'", "''")
    $body = "$Lead`r`nwhile (-not (Test-Path -LiteralPath '$go')) { Start-Sleep -Milliseconds 100 }`r`n$Action`r`nStart-Sleep -Seconds 900"
    $text = "`$ErrorActionPreference = 'Stop'`r`ntry {`r`n. '$tool'`r`n$(Get-RealSeamPrelude $Sb)`r`n$body`r`n} catch { [System.IO.File]::AppendAllText('$err', (`$_ | Out-String)) }`r`n"
    $null = New-Item -ItemType Directory -Path $Sb.Out -Force
    $f = Join-Path $Sb.Out "$Tag.ps1"
    [System.IO.File]::WriteAllText($f, $text, (New-Object System.Text.UTF8Encoding $true))
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $script:WbPs51
    $psi.Arguments = ConvertTo-RealArgLine @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $f)
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    return [pscustomobject]@{ Proc = $p; Tag = $Tag; Go = (Join-Path $Sb.Out "$Tag.go"); Ready = (Join-Path $Sb.Out "$Tag.ready"); Err = (Join-Path $Sb.Out "$Tag.err") }
}

function Wait-WbShell($Sh, [int]$Ms = 60000) {
    $null = Wait-WbFor { (Test-Path -LiteralPath $Sh.Ready) -or $Sh.Proc.HasExited } $Ms
    $t = Read-WbFile $Sh.Ready
    return $t.Trim()
}

function Get-WbParentPid([int]$ProcessId) {
    $c = Get-CimInstance Win32_Process -Filter "ProcessId=$ProcessId" -EA SilentlyContinue
    if ($c) { return [int]$c.ParentProcessId } else { return 0 }
}

function Get-WbWatcherPid($Sb) {
    $t = (Read-WbFile (Join-Path $Sb.Data 'watcher.pid')).Trim()
    if ($t -match '^\d+$') { return [int]$t } else { return 0 }
}

function Stop-WbWatcher($Sb) {
    # the way the user does: the stop file; the pid it names (this sandbox's own) only when it does not go
    $pidWas = Get-WbWatcherPid $Sb
    if (-not (Test-WbLockHeld (Join-Path $Sb.Data 'watcher.lock'))) { return }
    [System.IO.File]::WriteAllText((Join-Path $Sb.Data 'stop'), 'stop', $script:WbUtf8)
    $null = Wait-WbFor { -not (Test-WbLockHeld (Join-Path $Sb.Data 'watcher.lock')) } 30000
    if ($pidWas -gt 0 -and (Test-WbAlive $pidWas)) { Stop-WbPid $pidWas }
}

function Add-WbQueuedJob($Sb, $Chat, [string]$In = '5h') {
    # one job a long way off, queued with the lock held so nothing starts a watcher
    $cmd = "`$lk = [System.IO.File]::Open(`$script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')`r`n" +
    "try { chatq '$($Chat.Id)' -Prompt 'later' -In '$In' *> `$null } finally { `$lk.Dispose() }`r`n" +
    "'RESULT ' + (@{ n = @(Get-ChatqJobs | Where-Object { `$_.state -eq 'queued' }).Count } | ConvertTo-Json -Compress)"
    $r = Invoke-RealPs $Sb 'queue-far' $cmd -TimeoutSec 90
    $x = @(Get-WbRows $r.Out)[0]
    return [bool]($x -and $x.n -ge 1)
}

function Get-WbQueuedCount($Sb) {
    $d = Join-Path $Sb.Data 'queue'
    if (-not (Test-Path -LiteralPath $d)) { return 0 }
    return @(Get-ChildItem -LiteralPath $d -Filter *.json -File -EA SilentlyContinue | Where-Object { (Read-WbFile $_.FullName) -match '"state"\s*:\s*"queued"' }).Count
}

# --- watcher-survival.1 : S9, the terminal and VS Code go away while the watcher waits ------------------

$S['watcher-survival.1'] = @{ What = 'S9: a real hidden watcher waiting on a far-off job; the terminal shell ends, then a KILL_ON_JOB_CLOSE job closes - kept, or cleanly ended and restartable'; Run = {
        $sb = New-RealSandbox 'wsurv'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $chat = New-RealChat $sb -Title 'Survive chat' -Prompts @('hello')
        $shells = @()
        try {
            $null = Assert-RealCheck 'watcher-survival.1' (Add-WbQueuedJob $sb $chat) 'a job queued -In 5h (the watcher has a wait to hold)'
            $lock = Join-Path $sb.Data 'watcher.lock'
            $act = "`$r = Request-ChatqWatcher`r`n[System.IO.File]::WriteAllText('$($sb.Out.Replace("'", "''"))\@@TAG@@.ready', ('' + `$PID + ' ' + `$r.Spawned + ' ' + `$r.Alive))"

            # A: a terminal that closes - its shell alone ends
            $a = Start-WbShell $sb 'termA' $act.Replace('@@TAG@@', 'termA')
            $shells += $a
            [System.IO.File]::WriteAllText($a.Go, 'go')
            $ra = Wait-WbShell $a
            $up = Wait-WbFor { Test-WbLockHeld $lock } 30000
            $null = Wait-WbFor { (Get-WbWatcherPid $sb) -gt 0 } 15000
            $wp = Get-WbWatcherPid $sb
            $null = Assert-RealCheck 'watcher-survival.1' ($ra -match '^\d+ True' -and $up -and $wp -gt 0 -and (Test-WbAlive $wp)) "Request-ChatqWatcher from the terminal's shell ($ra) started a hidden watcher that holds the lock (pid $wp)"
            $parent = Get-WbParentPid $wp
            $null = Assert-RealCheck 'watcher-survival.1' ($parent -eq $a.Proc.Id) "the watcher is the shell's child (parent $parent, shell $($a.Proc.Id)) - what a closing terminal could take with it"
            $waiting = Wait-WbFor { (Get-WbQueuedCount $sb) -ge 1 -and (Read-WbFile (Join-Path (Join-Path $sb.Data 'logs') 'watcher.log')) -match "watcher $wp started" } 20000
            $null = Assert-RealCheck 'watcher-survival.1' $waiting 'the watcher logged its start and the job is still queued (waiting)'
            Stop-Process -Id $a.Proc.Id -Force
            Start-Sleep -Seconds 3
            $kept = (Test-WbAlive $wp) -and (Test-WbLockHeld $lock) -and (Get-WbWatcherPid $sb) -eq $wp
            $null = Assert-RealCheck 'watcher-survival.1' ((-not (Test-WbAlive $a.Proc.Id)) -and $kept -and (Get-WbQueuedCount $sb) -ge 1) "the terminal's shell ended: the watcher $wp keeps its wait and its lock, the job still queued"
            Stop-WbWatcher $sb
            $stopped = -not (Test-WbLockHeld $lock)
            $null = Assert-RealCheck 'watcher-survival.1' ($stopped -and (Get-WbQueuedCount $sb) -ge 1) 'the stop file ends it by itself, lock released, the job not lost'

            # B: VS Code's way out where a job object closes: the shell, and so what it started, in a KILL_ON_JOB_CLOSE job
            $b = Start-WbShell $sb 'termB' $act.Replace('@@TAG@@', 'termB')
            $shells += $b
            $job = [WbJob]::Create($true)
            try {
                $assigned = [WbJob]::Assign($job, $b.Proc.Id)
                if (-not $assigned) { Write-RealHand 'watcher-survival.1' 'the shell could not be put in a job object on this machine: the job-close half is by hand' }
                else {
                    [System.IO.File]::WriteAllText($b.Go, 'go')
                    $rb = Wait-WbShell $b
                    $up = Wait-WbFor { Test-WbLockHeld $lock } 30000
                    # the pid file follows the lock by an instant, and the first watcher's is still there until then
                    $null = Wait-WbFor { $x = Get-WbWatcherPid $sb; $x -gt 0 -and $x -ne $wp -and (Test-WbAlive $x) } 15000
                    $wp2 = Get-WbWatcherPid $sb
                    $inJob = [WbJob]::InJob($job, $wp2)
                    $null = Assert-RealCheck 'watcher-survival.1' ($rb -match '^\d+ True' -and $up -and $wp2 -gt 0 -and $wp2 -ne $wp) "a second terminal, in a job: its watcher $wp2 is up (in the job: $inJob)"
                }
            }
            finally { [WbJob]::Close($job) }
            if ($assigned) {
                Start-Sleep -Seconds 4
                $alive = Test-WbAlive $wp2
                $lockHeld = Test-WbLockHeld $lock
                $left = Get-WbQueuedCount $sb
                $null = Assert-RealCheck 'watcher-survival.1' ((((-not $alive) -and (-not $lockHeld)) -or ($alive -and $lockHeld)) -and $left -ge 1) "the job closed: the watcher $(if ($alive) { 'lives on (it left the job)' } else { 'ended with it (it was in the job)' }); lock $(if ($lockHeld) { 'held by it' } else { 'free' }); $left job(s) still queued - a clean end loses nothing"
                if (-not $alive) {
                    # C: the next window's own request starts one again
                    $c = Start-WbShell $sb 'termC' $act.Replace('@@TAG@@', 'termC')
                    $shells += $c
                    [System.IO.File]::WriteAllText($c.Go, 'go')
                    $rc = Wait-WbShell $c
                    $up = Wait-WbFor { Test-WbLockHeld $lock } 30000
                    $null = Assert-RealCheck 'watcher-survival.1' ($rc -match '^\d+ True' -and $up) "the next terminal's Request-ChatqWatcher starts a watcher again ($rc), which holds the lock"
                }
                Stop-WbWatcher $sb
            }
            Write-RealHand 'watcher-survival.1' "real Windows Terminal's and VS Code's own teardown (which job and which console they close) stays by hand; this closed a stand-in shell and a KILL_ON_JOB_CLOSE job"
        }
        finally {
            foreach ($s in $shells) { if ($s.Proc -and -not $s.Proc.HasExited) { try { $s.Proc.Kill() } catch {} } }
            Stop-WbWatcher $sb
            Stop-WbSb $sb.Root
        }
    } }

# --- the overlay's exe, staged in a sandbox copy ---------------------------------------------------------------

function Get-WbOverlayExe {
    # the newest built chatq-overlay.exe this checkout holds: the live build, or one staged under bin/
    $c = @()
    $c += Join-Path $script:WbRoot 'native\overlay\target\live\release\chatq-overlay.exe'
    $c += Join-Path $script:WbRoot 'native\overlay\target\release\chatq-overlay.exe'
    foreach ($d in @(Get-ChildItem -LiteralPath (Join-Path $script:WbRoot 'bin') -Directory -EA SilentlyContinue)) {
        $c += Join-Path $d.FullName 'x86_64-pc-windows-msvc\chatq-overlay.exe'
    }
    $found = @($c | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { Get-Item -LiteralPath $_ } | Sort-Object LastWriteTime -Descending)
    if ($found.Count) { return $found[0].FullName } else { return $null }
}

function New-WbOverlayRig {
    # a sandbox whose copy has the exe staged where Get-ChatOverlayPanelExe looks, and a config that reaches nothing
    param([string]$Name, [string]$Exe)
    $sb = New-RealSandbox $Name
    Use-RealStubs $sb
    $null = Set-RealSeams $sb
    $ver = [regex]::Match([System.IO.File]::ReadAllText((Join-Path $sb.Tool 'Chat-Session-Agent-Mk5.ps1')), '(?m)^\$script:ChatVersion = ''([^'']+)''').Groups[1].Value
    $dir = Join-Path $sb.Tool "bin\$ver\x86_64-pc-windows-msvc"
    $null = New-Item -ItemType Directory -Path $dir -Force
    Copy-Item -LiteralPath $Exe -Destination (Join-Path $dir 'chatq-overlay.exe')
    $cfg = [ordered]@{ overlay = [ordered]@{ liveUsage = $false; copilotUsage = $false; codexUsage = $false; antigravityUsage = $false; autoStart = $false } }
    $null = New-Item -ItemType Directory -Path $sb.Data -Force
    [System.IO.File]::WriteAllText((Join-Path $sb.Data 'config.json'), ($cfg | ConvertTo-Json -Depth 5), $script:WbUtf8)
    $sb | Add-Member -NotePropertyName Version -NotePropertyValue $ver
    $sb | Add-Member -NotePropertyName StagedExe -NotePropertyValue (Join-Path $dir 'chatq-overlay.exe')
    return $sb
}

function Get-WbOverlayProcs($Sb) { @(Get-WbSbProcs $Sb.Root | Where-Object { $_.Name -eq 'chatq-overlay.exe' }) }

function New-WbCimLaunchCmd($Sb) {
    # what a Win32_Process Create gets: WMI's own environment, not the caller's - so the cloak and the sandbox are set in the file it runs
    $f = Join-Path $Sb.Bin 'cim-launch.cmd'
    $lines = @('@echo off')
    foreach ($n in 'CHATQ_CLOAK', 'CHATQ_NOTRAY', 'CHATQ_NOFRONT', 'CHATQ_WATCHER', 'CHATQ_ALLPARTS') { $lines += "set $n=1" }
    $lines += "set CLAUDE_CONFIG_DIR=$($Sb.ClaudeHome)"
    $lines += "set CODEX_HOME=$($Sb.CodexHome)"
    $lines += "set GEMINI_CLI_HOME=$(Join-Path $Sb.Home 'gemini-cli')"
    $lines += "set CHAT_CODE_USER=$($Sb.CodeUser)"
    $lines += "set USERPROFILE=$($Sb.Home)"
    $lines += "set HOME=$($Sb.Home)"
    $lines += "set CHATQ_GH=$(Join-Path $Sb.Bin 'no-such-gh.exe')"
    $lines += "set CHATQ_CODE=$(Join-Path $Sb.Bin 'code.cmd')"
    $lines += "set CHATQ_NATIVE_SEAMS=$($Sb.Seams)"
    $lines += "set CHATQ_CLAUDE=$(Join-Path $script:WbRoot 'tests\fake-claude.cmd')"
    $lines += "`"$($Sb.StagedExe)`" --host `"$($Sb.Data)`""
    [System.IO.File]::WriteAllText($f, ($lines -join "`r`n") + "`r`n", [System.Text.Encoding]::ASCII)
    return $f
}

$script:WbCimAction = @'
$cl = 'cmd.exe /c "@@CMD@@"'
$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cl; CurrentDirectory = '@@DATA@@' }
[System.IO.File]::WriteAllText('@@READY@@', ('' + $PID + ' ' + $r.ReturnValue + ' ' + $r.ProcessId))
'@

function Get-WbCimAction($Sb, [string]$Tag) {
    $q = { param($s) ([string]$s).Replace("'", "''") }
    return $script:WbCimAction.Replace('@@CMD@@', (& $q (New-WbCimLaunchCmd $Sb))).Replace('@@DATA@@', (& $q $Sb.Data)).Replace('@@READY@@', (& $q (Join-Path $Sb.Out "$Tag.ready")))
}

function Wait-WbOverlayUp($Sb, [int]$Ms = 60000) {
    return (Wait-WbFor { @(Get-WbOverlayProcs $Sb).Count -ge 1 } $Ms 500)
}

# --- overlay-survival.1 : S23 item 12 -------------------------------------------------------------------

$S['overlay-survival.1'] = @{ What = 'S23.12: the overlay exe started by chatoverlay from a stand-in terminal outlives the shell; inside a KILL_ON_JOB_CLOSE job the Win32_Process Create route does'; Run = {
        $exe = Get-WbOverlayExe
        if (-not $exe) { Write-RealHand 'overlay-survival.1' 'no built chatq-overlay.exe in this checkout (native\overlay\target\live\release, bin\<version>): build it with native\stage.ps1, then run this'; return }
        $sb = New-WbOverlayRig 'osurv' $exe
        $shells = @()
        try {
            # A: started the way chatoverlay does, by Start-ChatOverlayProcess, from a terminal that then closes
            $act = "`$ok = Start-ChatOverlayProcess`r`n[System.IO.File]::WriteAllText('$($sb.Out.Replace("'", "''"))\@@TAG@@.ready', ('' + `$PID + ' ' + `$ok))"
            $a = Start-WbShell $sb 'termA' $act.Replace('@@TAG@@', 'termA')
            $shells += $a
            [System.IO.File]::WriteAllText($a.Go, 'go')
            $ra = Wait-WbShell $a
            $up = Wait-WbOverlayUp $sb
            $null = Assert-RealCheck 'overlay-survival.1' ($ra -match '^\d+ True' -and $up) "Start-ChatOverlayProcess from the terminal's shell ($ra) brought up the overlay exe from the staged copy ($(@(Get-WbOverlayProcs $sb).Count) process(es))"
            Start-Sleep -Seconds 2
            Stop-Process -Id $a.Proc.Id -Force
            Start-Sleep -Seconds 4
            $n = @(Get-WbOverlayProcs $sb).Count
            $null = Assert-RealCheck 'overlay-survival.1' ($n -ge 1) "the terminal's shell ended alone: the overlay exe lives on ($n process(es))"
            Stop-WbSb $sb.Root

            # B: the same inside a job that closes
            $b = Start-WbShell $sb 'termB' $act.Replace('@@TAG@@', 'termB')
            $shells += $b
            $job = [WbJob]::Create($true)
            $assigned = $false
            try {
                $assigned = [WbJob]::Assign($job, $b.Proc.Id)
                if ($assigned) {
                    [System.IO.File]::WriteAllText($b.Go, 'go')
                    $rb = Wait-WbShell $b
                    $upB = Wait-WbOverlayUp $sb
                    $inJob = @(Get-WbOverlayProcs $sb | Where-Object { [WbJob]::InJob($job, [int]$_.ProcessId) }).Count
                    $total = @(Get-WbOverlayProcs $sb).Count
                    $null = Assert-RealCheck 'overlay-survival.1' ($rb -match '^\d+ True' -and $upB) "in a job: the overlay is up ($total process(es), $inJob of them in the job)"
                }
            }
            finally { [WbJob]::Close($job) }
            if ($assigned) {
                Start-Sleep -Seconds 4
                $n = @(Get-WbOverlayProcs $sb).Count
                Write-RealPass 'overlay-survival.1' "the job closed over a Start-Process launch: $n overlay process(es) left ($(if ($n) { 'it left the job' } else { 'it died with the job - why TESTING.md gives the Win32_Process Create route' }))"
                Stop-WbSb $sb.Root
            }
            else { Write-RealHand 'overlay-survival.1' 'the shell could not be put in a job object on this machine: the job-close half is by hand' }

            # C: the documented fallback inside a job: Invoke-CimMethod Win32_Process Create
            $c = Start-WbShell $sb 'termC' (Get-WbCimAction $sb 'termC')
            $shells += $c
            $job = [WbJob]::Create($true)
            $assignedC = $false
            $created = ''
            try {
                $assignedC = [WbJob]::Assign($job, $c.Proc.Id)
                if ($assignedC) {
                    [System.IO.File]::WriteAllText($c.Go, 'go')
                    $created = Wait-WbShell $c
                    $upC = Wait-WbOverlayUp $sb
                    $inJobC = @(Get-WbOverlayProcs $sb | Where-Object { [WbJob]::InJob($job, [int]$_.ProcessId) }).Count
                    $null = Assert-RealCheck 'overlay-survival.1' ($created -match '^\d+ 0 \d+' -and $upC -and $inJobC -eq 0) "Win32_Process Create from the job's shell ($created): the exe is up and outside the job ($inJobC of its processes in it)"
                }
            }
            finally { [WbJob]::Close($job) }
            if ($assignedC) {
                Start-Sleep -Seconds 4
                $n = @(Get-WbOverlayProcs $sb).Count
                $null = Assert-RealCheck 'overlay-survival.1' ($n -ge 1) "the job closed over the Create launch: the overlay exe lives on ($n process(es))"
            }
            else { Write-RealHand 'overlay-survival.1' 'the shell could not be put in a job object on this machine: the Create route half is by hand' }
            Write-RealHand 'overlay-survival.1' "closing a real Windows Terminal window and quitting VS Code (what each really closes) stays by hand; this closed a stand-in shell and a KILL_ON_JOB_CLOSE job, with a copy of $exe"
        }
        finally {
            foreach ($s in $shells) { if ($s.Proc -and -not $s.Proc.HasExited) { try { $s.Proc.Kill() } catch {} } }
            Stop-WbSb $sb.Root
        }
    } }

# --- overlay-launch-survival.1 : S33 item 12 --------------------------------------------------------------

$S['overlay-launch-survival.1'] = @{ What = 'S33.12: a stand-in parent launches the overlay with Invoke-CimMethod Win32_Process Create; taskkill /T of the parent tree leaves it'; Run = {
        $exe = Get-WbOverlayExe
        if (-not $exe) { Write-RealHand 'overlay-launch-survival.1' 'no built chatq-overlay.exe in this checkout: build it with native\stage.ps1, then run this'; return }
        $sb = New-WbOverlayRig 'olaunch' $exe
        $shells = @()
        try {
            $p = Start-WbShell $sb 'parent' (Get-WbCimAction $sb 'parent')
            $shells += $p
            [System.IO.File]::WriteAllText($p.Go, 'go')
            $created = Wait-WbShell $p
            $cp = if ($created -match '^\d+ 0 (\d+)') { [int]$Matches[1] } else { 0 }
            $up = Wait-WbOverlayUp $sb
            $parentOfCreated = Get-WbParentPid $cp
            $null = Assert-RealCheck 'overlay-launch-survival.1' ($created -match '^\d+ 0 \d+' -and $up) "the stand-in parent's Win32_Process Create ($created) brought the overlay exe up"
            $null = Assert-RealCheck 'overlay-launch-survival.1' ($parentOfCreated -ne $p.Proc.Id) "the created process is not the parent's child (its parent is $parentOfCreated, not $($p.Proc.Id)): a tree kill of the parent cannot reach it"
            Start-Sleep -Seconds 2
            $out = (& taskkill.exe /T /F /PID $p.Proc.Id 2>&1 | Out-String)
            Start-Sleep -Seconds 4
            $n = @(Get-WbOverlayProcs $sb).Count
            $null = Assert-RealCheck 'overlay-launch-survival.1' ((-not (Test-WbAlive $p.Proc.Id)) -and $n -ge 1) "taskkill /T /F of the parent's tree: the parent is gone, the overlay exe survives ($n process(es)); taskkill said: $(($out -replace '\s+', ' ').Trim())"
            Write-RealHand 'overlay-launch-survival.1' 'the extension is not what starts it here: the real VS Code job object and its window close stay by hand'
        }
        finally {
            foreach ($s in $shells) { if ($s.Proc -and -not $s.Proc.HasExited) { try { $s.Proc.Kill() } catch {} } }
            Stop-WbSb $sb.Root
        }
    } }

# --- overlay-step-smoke.1 : the step's smoke -----------------------------------------------------------------------

function Get-WbTree([string]$Root) {
    $t = @{}
    foreach ($i in @(Get-ChildItem -LiteralPath $Root -Recurse -Force -EA SilentlyContinue)) { $t[$i.FullName] = if ($i.PSIsContainer) { 'dir' } else { "$($i.Length)" } }
    return $t
}

$S['overlay-step-smoke.1'] = @{ What = 'H1: the overlay step script on one cut-off chat under 5.1 and pwsh 7 - cutOff=1 compiles=0 wmi=0, only the carry left, peak private MB from a job object against 120/150'; Run = {
        $sb = New-RealSandbox 'ostep'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $null = New-Item -ItemType Directory -Path (Join-Path $sb.Data 'native') -Force
        $chat = New-WbCutChat $sb -Title 'Step chat A' -HoursAgo 2 -ResetsAt ([DateTimeOffset]::UtcNow.AddHours(1).ToUnixTimeSeconds())
        $ver = [regex]::Match([System.IO.File]::ReadAllText((Join-Path $sb.Tool 'Chat-Session-Agent-Mk5.ps1')), '(?m)^\$script:ChatVersion = ''([^'']+)''').Groups[1].Value
        $editions = @([pscustomobject]@{ Name = 'Windows PowerShell 5.1'; Exe = $script:WbPs51 })
        $pw7 = Get-WbPwsh7
        if ($pw7) { $editions += [pscustomobject]@{ Name = 'pwsh 7'; Exe = $pw7 } }
        $carry = Join-Path $sb.Data 'native\overlay-carry-look.clixml'
        $startTicks = (Get-Process -Id $PID).StartTime.ToUniversalTime().Ticks
        $n = 0
        foreach ($e in $editions) {
            $n++
            Remove-Item -LiteralPath $carry -Force -EA SilentlyContinue
            $inF = Join-Path $sb.Data "native\ostep-$PID-$n.in.json"
            $outF = Join-Path $sb.Data "native\ostep-$PID-$n.out.json"
            $before = Get-WbTree $sb.Data
            $q = [ordered]@{ v = 1; op = 'look'; version = $ver; hostPid = $PID; args = [ordered]@{ peek = $true; procs = @(); idleSeconds = 12.5 } }
            [System.IO.File]::WriteAllText($inF, ($q | ConvertTo-Json -Depth 8), $script:WbUtf8)
            $psi = New-Object System.Diagnostics.ProcessStartInfo
            $psi.FileName = $e.Exe
            $psi.Arguments = ConvertTo-RealArgLine @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $sb.Tool 'src\overlay-step.ps1'), '-In', $inF, '-Out', $outF, '-Watcher', "$PID", '-WatcherStart', "$startTicks")
            $psi.UseShellExecute = $false
            $psi.CreateNoWindow = $true
            foreach ($k in 'CHATQ_ALLPARTS', 'CHATQ_WATCHER', 'CHATQ_OVERLAY', 'CHATQ_ROLE') { [void]$psi.EnvironmentVariables.Remove($k) }
            $job = [WbJob]::Create($false)
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            $p = [System.Diagnostics.Process]::Start($psi)
            $null = [WbJob]::Assign($job, $p.Id)
            $done = $p.WaitForExit(120000)
            if (-not $done) { try { $p.Kill() } catch {} }
            $ms = $sw.ElapsedMilliseconds
            $peak = [math]::Round([WbJob]::PeakProcessBytes($job) / 1MB, 1)
            $code = if ($done) { $p.ExitCode } else { 'hung' }
            [WbJob]::Close($job)
            $text = Read-WbFile $outF
            Remove-Item -LiteralPath $inF, $outF -Force -EA SilentlyContinue
            $o = if ($text) { $text | ConvertFrom-Json } else { $null }
            $rows = @(if ($o) { $o.result.cutOff })
            $after = Get-WbTree $sb.Data
            $new = @($after.Keys | Where-Object { -not $before.ContainsKey($_) } | ForEach-Object { $_.Substring($sb.Data.Length + 1) })
            $changed = @($before.Keys | Where-Object { $after.ContainsKey($_) -and $after[$_] -ne $before[$_] })
            $id = "overlay-step-smoke.1"
            $null = Assert-RealCheck $id ($code -eq 0 -and $o -and $o.ok -eq $true -and $rows.Count -eq 1 -and $rows[0].id -ceq $chat.Id) "$($e.Name): exit $code in $ms ms, ok, one cut-off row for the stood-in chat ($($rows.Count))$(if ($rows.Count -ne 1) { ' out: ' + $text.Substring(0, [math]::Min(400, $text.Length)) })"
            $null = Assert-RealCheck $id ($o -and $o.result.compiles -eq 0 -and $o.result.wmi -eq 0) "$($e.Name): the look says cutOff=$($rows.Count) compiles=$(if ($o) { $o.result.compiles }) wmi=$(if ($o) { $o.result.wmi })"
            $null = Assert-RealCheck $id ($new.Count -eq 1 -and $new[0] -ceq 'native\overlay-carry-look.clixml' -and -not $changed.Count) "$($e.Name): only the carry is left behind (new: $($new -join ', '); changed: $($changed -join ', '))"
            $null = Assert-RealCheck $id ($peak -gt 0 -and $peak -lt 150) "$($e.Name): peak $peak MB commit of the step's process against 120 (target) and 150 (limit)$(if ($peak -ge 120) { ' - over the 120 target' })"
        }
        if (-not $pw7) { Write-RealHand 'overlay-step-smoke.1' 'no pwsh 7 on PATH or at data\pwsh\pwsh.exe: the pwsh 7 half was not run' }
        Write-RealHand 'overlay-step-smoke.1' 'NOT driven: the overlay exe launching the step (debug chatq-overlay.exe for 9 s, its log line) stays by hand; --shadow is gone since 0.12.0. What PASSed above is src/overlay-step.ps1 run directly, not the overlay-launched path'
    } }

# --- the native watcher listening: chatqd against a loopback fake ntfy -----------------------------------------

$script:WbSoak = $null

function Get-WbChatqdExe {
    $c = @()
    foreach ($d in @(Get-ChildItem -LiteralPath (Join-Path $script:WbRoot 'bin') -Directory -EA SilentlyContinue)) { $c += Join-Path $d.FullName 'x86_64-pc-windows-msvc\chatqd.exe' }
    $c += Join-Path $script:WbRoot 'native\target\release\chatqd.exe'
    $rel = @($c | Where-Object { Test-Path -LiteralPath $_ } | ForEach-Object { Get-Item -LiteralPath $_ } | Sort-Object LastWriteTime -Descending)
    if ($rel.Count) { return [pscustomobject]@{ Path = $rel[0].FullName; Release = $true } }
    $dbg = Join-Path $script:WbRoot 'native\target\debug\chatqd.exe'
    if (Test-Path -LiteralPath $dbg) { return [pscustomobject]@{ Path = $dbg; Release = $false } }
    return $null
}

function Invoke-WbSoak {
    # one run of the real chatqd against a loopback fake ntfy, a minute and a half instead of an hour: shared by the soak scenarios
    if ($script:WbSoak) { return $script:WbSoak }
    $src = Get-WbChatqdExe
    if (-not $src) { $script:WbSoak = [pscustomobject]@{ Skipped = 'no chatqd.exe in this checkout (bin\<version>\..., native\target\release or debug)' }; return $script:WbSoak }
    $sb = New-RealSandbox 'soak'
    $srv = $null
    $p = $null
    $res = [ordered]@{ Skipped = ''; Exe = $src.Path; Release = $src.Release }
    try {
        $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
        $b = New-Object byte[] 12; $rng.GetBytes($b)
        $topic = 'chatqsoak-' + (($b | ForEach-Object { $_.ToString('x2') }) -join '')
        $k = New-Object byte[] 32; $rng.GetBytes($k)
        $key = [Convert]::ToBase64String($k).TrimEnd('=').Replace('+', '-').Replace('/', '_')
        $srv = Start-RealFakeNtfy
        $null = Set-RealSeams $sb -NtfyBase $srv.Base
        Use-RealStubs $sb
        $exe = Join-Path $sb.Bin 'chatqd.exe'
        Copy-Item -LiteralPath $src.Path -Destination $exe
        # the exe's own version: the sandbox copy's loader is made to say it, or chatqd hands the window to the PowerShell watcher
        $loader = Join-Path $sb.Tool 'Chat-Session-Agent-Mk5.ps1'
        $v = (& $exe version --root $sb.Tool 2>&1 | Out-String)
        $res.ExeVersion = if ($v -match 'chatqd (\d+\.\d+\.\d+)') { $Matches[1] } else { '' }
        if ($res.ExeVersion) {
            $t = [System.IO.File]::ReadAllText($loader)
            [System.IO.File]::WriteAllText($loader, [regex]::Replace($t, '(?m)^\$script:ChatVersion = ''[^'']*''', "`$script:ChatVersion = '$($res.ExeVersion)'"), $script:WbUtf8)
        }
        $null = New-Item -ItemType Directory -Path (Join-Path $sb.Data 'ask') -Force
        [System.IO.File]::WriteAllText((Join-Path $sb.Data 'ask\hook.json'), (@{ version = "$($res.ExeVersion)-00000000" } | ConvertTo-Json -Compress), $script:WbUtf8)
        $cfg = [ordered]@{ reply = [ordered]@{ on = $true; topic = @{ value = $topic; protected = $false }; key = @{ value = $key; protected = $false } } }
        [System.IO.File]::WriteAllText((Join-Path $sb.Data 'config.json'), ($cfg | ConvertTo-Json -Depth 5), $script:WbUtf8)
        $until = [DateTime]::UtcNow.AddMinutes(30).ToString('o')
        [System.IO.File]::WriteAllText((Join-Path $sb.Data 'replies.json'), (@{ openUntil = $until } | ConvertTo-Json), $script:WbUtf8)
        $logs = Join-Path $sb.Data 'logs'
        $readLogs = { $t = ''; foreach ($f in @(Get-ChildItem -LiteralPath $logs -File -EA SilentlyContinue)) { $t += (Read-WbFile $f.FullName) + "`n" }; $t }

        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $exe
        $psi.Arguments = ConvertTo-RealArgLine @('watch', '--root', $sb.Tool, '--script', $loader, '--ps', $script:WbPs51)
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        foreach ($n in 'CHATQ_WATCHER', 'CHATQ_ENGINE', 'CHATQ_CHATQD') { [void]$psi.EnvironmentVariables.Remove($n) }
        $p = [System.Diagnostics.Process]::Start($psi)
        $samples = New-Object System.Collections.ArrayList
        $sample = { $p.Refresh(); if (-not $p.HasExited) { $null = $samples.Add([pscustomobject]@{ At = (Get-Date); Mb = [math]::Round($p.PrivateMemorySize64 / 1MB, 2) }) } }
        $ids = @(1..20 | ForEach-Object { 'junksoak{0:D4}' -f $_ })
        $junk = ($ids | ForEach-Object -Begin { $i = 0 } -Process { $i++; (@{ id = $_; time = 1700000000 + $i; event = 'message'; topic = $topic; message = "soak junk $i" } | ConvertTo-Json -Compress) }) -join "`n"
        $t0 = Get-Date
        $listenAt = $null; $junkAt = $null; $junkDone = $null
        while (((Get-Date) - $t0).TotalSeconds -lt 150) {
            if ($p.HasExited) { break }
            & $sample
            $now = Get-Date
            if (-not $listenAt -and (& $readLogs) -match 'listening for phone replies') { $listenAt = $now }
            if ($listenAt -and -not $junkAt -and ($now - $listenAt).TotalSeconds -ge 6) { Set-RealFakeNtfyBody $srv $junk; $junkAt = $now }
            if ($junkAt -and -not $junkDone) {
                $rj = Read-WbFile (Join-Path $sb.Data 'replies.json')
                if ($rj -match '"lastId"\s*:\s*"junksoak0020"') { $junkDone = $now; Set-RealFakeNtfyBody $srv '' }
            }
            if ($junkDone -and ($now - $junkDone).TotalSeconds -ge 25) { break }
            Start-Sleep -Seconds 3
        }
        $res.Listening = [bool]$listenAt
        $res.JunkHandled = [bool]$junkDone
        $res.Samples = @($samples | ForEach-Object { $_.Mb })
        $res.Seconds = [int]((Get-Date) - $t0).TotalSeconds
        $res.Exited = $p.HasExited
        $res.Polls = @($srv.Seen | Where-Object { $_ -like "GET /$topic/json*" }).Count
        # stop it the way the hour's script does
        [System.IO.File]::WriteAllText((Join-Path $sb.Data 'stop'), '', $script:WbUtf8)
        if (-not $p.HasExited -and -not $p.WaitForExit(40000)) { try { $p.Kill() } catch {} }
        $res.ExitCode = if ($p.HasExited) { $p.ExitCode } else { $null }
        $all = & $readLogs
        $dl = Read-WbFile (Join-Path $logs 'chatqd.log')
        # the one log the line is written to for the user: the watcher's own, not chatqd's debug echo of it
        $wl = Read-WbFile (Join-Path $logs 'watcher.log')
        $res.Refused = [regex]::Matches($wl, 'refused - format').Count
        $res.More = [regex]::Matches($wl, 'and \d+ more at this stage').Count
        $res.Steps = @([regex]::Matches($dl, 'step \d+ (\S+) exited') | ForEach-Object { $_.Groups[1].Value })
        $res.NoAck = [regex]::Matches($dl, 'no ack').Count
        $res.Leak = @(Get-ChildItem -LiteralPath $sb.Data -Recurse -File -EA SilentlyContinue | Where-Object { $_.Name -ne 'config.json' -and (Read-WbFile $_.FullName).Contains($topic) } | ForEach-Object { $_.Name })
        $res.Handoffs = @(Get-ChildItem -LiteralPath $sb.Capture -File -Filter 'spawn-*.json' -EA SilentlyContinue).Count
        $lj = Read-WbFile (Join-Path $sb.Data 'native\last.json')
        $res.LastState = if ($lj -match '"state"\s*:\s*"([^"]+)"') { $Matches[1] } else { '<none>' }
        $res.LogTail = (($all -split "`n" | Where-Object { $_ } | Select-Object -Last 12) -join ' | ')
        $res.Sandbox = $sb
    }
    finally {
        if ($p -and -not $p.HasExited) { try { $p.Kill() } catch {} }
        Stop-RealFakeNtfy $srv
        Stop-WbSb $sb.Root
    }
    $script:WbSoak = [pscustomobject]$res
    return $script:WbSoak
}

function Format-WbMb($Soak) {
    $s = @($Soak.Samples)
    if (-not $s.Count) { return 'no samples' }
    $m = $s | Measure-Object -Average -Maximum -Minimum
    return "$($s.Count) samples over $($Soak.Seconds) s: min $([math]::Round($m.Minimum, 2)), mean $([math]::Round($m.Average, 2)), max $($m.Maximum) MB private"
}

$S['watcher-ntfy-soak.1'] = @{ What = 'S59.1: the real chatqd listening to a loopback ntfy for a minute and a half - memory samples, junk refused as format, no step run, topic in no log; the hour and the firewall rule behind -Real'; Run = {
        $z = Invoke-WbSoak
        if ($z.Skipped) { Write-RealHand 'watcher-ntfy-soak.1' $z.Skipped; return }
        $id = 'watcher-ntfy-soak.1'
        $null = Assert-RealCheck $id ($z.Listening -and $z.Polls -ge 1) "chatqd $($z.ExeVersion) ($(if ($z.Release) { 'release' } else { 'DEBUG build - no release chatqd here' }), $($z.Exe)) logged 'listening for phone replies' and polled the fake $($z.Polls) time(s); tail: $($z.LogTail)"
        $null = Assert-RealCheck $id ($z.Samples.Count -ge 5) (Format-WbMb $z)
        $max = if ($z.Samples.Count) { ($z.Samples | Measure-Object -Maximum).Maximum } else { 0 }
        if ($z.Release) { $null = Assert-RealCheck $id ($max -gt 0 -and $max -le 12) "SMOKE only, $($z.Seconds) s not an hour: no blow-up past the loose 12 MB ceiling (max $max MB private)" }
        else { Write-RealHand $id "memory smoke needs a release chatqd; the debug build read max $max MB" }
        Write-RealHand $id "the 8 MB gate (stretch 6) itself is judged over the hour by hand: a $($z.Seconds) s smoke does not satisfy it"
        $null = Assert-RealCheck $id ($z.JunkHandled -and $z.Refused -ge 1) "20 plain-text posts were read as junk: $($z.Refused) 'refused - format' line(s) in the logs, replies.json's lastId at the 20th"
        $null = Assert-RealCheck $id ($z.Steps.Count -eq 0) "no step started for the junk: steps run [$($z.Steps -join ',')]"
        $null = Assert-RealCheck $id ($z.NoAck -eq 0) "smoke: no 'no ack' in chatqd.log of the short run ($($z.NoAck)); not the day's check (watcher-ntfy-soak.3)"
        $null = Assert-RealCheck $id ($z.Leak.Count -eq 0) "the topic is in no file under data/ but the config ($($z.Leak -join ', '))"
        $null = Assert-RealCheck $id ($z.Exited -eq $false -and $z.ExitCode -eq 0 -and $z.LastState -eq 'stopped' -and $z.Handoffs -eq 0) "stopped by the stop file: exit $($z.ExitCode), last.json state $($z.LastState), $($z.Handoffs) handoff(s) recorded"
        if (Assert-RealGate $id 'powershell -File tests\m3\run-5b.ps1 -Minutes 60 -JunkEvery 10  (a release chatqd, real ntfy.sh for an hour; netsh advfirewall add rule ... then delete it)') {
            Write-RealHand $id 'run tests\m3\run-5b.ps1 from a work clone in a normal console, with the outbound allow rule added and removed by hand; read its summary'
        }
    } }

$S['watcher-ntfy-soak.2'] = @{ What = 'S59.2: the listening slope and no handover on the same short run; the day with chatnotify -Listen always behind -Real'; Run = {
        $z = Invoke-WbSoak
        if ($z.Skipped) { Write-RealHand 'watcher-ntfy-soak.2' $z.Skipped; return }
        $id = 'watcher-ntfy-soak.2'
        $s = @($z.Samples)
        $half = [int]($s.Count / 2)
        $a = if ($half -gt 0) { ($s[0..($half - 1)] | Measure-Object -Average).Average } else { 0 }
        $b = if ($half -gt 0) { ($s[$half..($s.Count - 1)] | Measure-Object -Average).Average } else { 0 }
        $null = Assert-RealCheck $id ($s.Count -ge 6 -and ($b - $a) -lt 2) "SMOKE of the slope, not the day: no growth to speak of while listening and refusing junk: first half mean $([math]::Round($a, 2)) MB, second half $([math]::Round($b, 2)) MB ($(Format-WbMb $z))"
        $null = Assert-RealCheck $id ($z.Handoffs -eq 0 -and $z.LastState -eq 'stopped' -and $z.More -eq 0) "no handover to the PowerShell watcher ($($z.Handoffs) spawn record(s)); last.json $($z.LastState)"
        if (Assert-RealGate $id 'chatnotify -Listen always for a day with chatqd staged, private bytes sampled hourly, an outbound firewall allow rule for the exe') {
            Write-RealHand $id 'a day of chatqd against ntfy.sh: sample its private bytes hourly and read watcher.log and chatqd.log at the end'
        }
    } }

$S['watcher-ntfy-soak.3'] = @{ What = 'S59.7: chatqd.log read for a false no ack on the short run; the day behind -Real'; Run = {
        $z = Invoke-WbSoak
        if ($z.Skipped) { Write-RealHand 'watcher-ntfy-soak.3' $z.Skipped; return }
        $id = 'watcher-ntfy-soak.3'
        $null = Assert-RealCheck $id ($z.Listening -and $z.NoAck -eq 0) "SMOKE of the mechanism only (a $($z.Seconds) s run, $($z.Refused) refused post(s)): $($z.NoAck) 'no ack' in chatqd.log; the false-no-ack check over a real day stays by hand"
        if (Assert-RealGate $id 'select-string -Pattern "no ack" data\logs\chatqd.log after a day of listening against ntfy.sh') {
            Write-RealHand $id 'read chatqd.log over the real day for a false no ack'
        }
    } }

$S['watcher-junk-throttle.1'] = @{ What = 'S59.4: 20 plain junk posts in one poll - one refused-format line, the rest counted, no step starts'; Run = {
        $z = Invoke-WbSoak
        if ($z.Skipped) { Write-RealHand 'watcher-junk-throttle.1' $z.Skipped; return }
        $id = 'watcher-junk-throttle.1'
        $null = Assert-RealCheck $id ($z.JunkHandled) 'all 20 posts were taken in (replies.json lastId is the 20th)'
        $null = Assert-RealCheck $id ($z.Refused -eq 1 -and $z.More -eq 0) "first-5-minutes half only: one 'refused - format' line for the stage ($($z.Refused) line(s), $($z.More) with 'and N more'), the other 19 only counted; the '(and N more' summary is NOT asserted here"
        $null = Assert-RealCheck $id ($z.Steps.Count -eq 0) "no step started for any of them: [$($z.Steps -join ',')]"
        Write-Host "TIER0 $id : the '(and N more at this stage since HH:MM)' summary text and the 5 minute roll-over: cargo test -p chatq-core wire junk_is_logged_counted_and_saved; the real-time run is watcher-junk-throttle.2 (HAND, -Real)"
    } }

$S['watcher-junk-throttle.2'] = @{ What = 'S59.4, the 5 minute roll-over: the next junk logs "(and 19 more at this stage since HH:MM)" - a 5.5 minute real-time wait, behind -Real'; Run = {
        $id = 'watcher-junk-throttle.2'
        if (Assert-RealGate $id 'chatqd listening for 5.5 minutes of real time against the loopback fake, a 21st junk post after the first 20') {
            Write-RealHand $id 'run a 5.5 minute listening run (not wired here): the line carries "(and 19 more at this stage since HH:MM)"; the rule itself is held by native/crates/chatq-core wire.rs write_junk tests'
        }
    } }

# --- real-claude-limit.* : what a stub can say of the real CLI's questions ---------------------------------------

$S['real-claude-limit.1'] = @{ What = 'S35 open items: the data deny rule as the run writes it, in the //c/... form; elicitation, the auto classifier and two calls in one message need the real CLI (behind -Real)'; Run = {
        $id = 'real-claude-limit.1'
        $sb = New-RealSandbox 'permit'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $chat = New-RealChat $sb -Title 'Permit chat' -Prompts @('hello')
        # the bridge's launch reads the user's Documents folder (its module path): under a stand-in profile that is empty until the folder is there
        $null = New-Item -ItemType Directory -Path (Join-Path $sb.Home 'Documents') -Force
        $cmd = @"
`$lk = [System.IO.File]::Open(`$script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq '$($chat.Id)' -Prompt 'later' *> `$null } finally { `$lk.Dispose() }
`$j = @(Get-ChatqJobs)[-1]
`$run = New-ChatqPermitRun `$j (Get-ChatqConfig)
`$set = Get-Content -LiteralPath `$run.SettingsPath -Raw | ConvertFrom-Json
`$mcp = Get-Content -LiteralPath `$run.McpPath -Raw | ConvertFrom-Json
'RESULT ' + (@{ rule = (Get-ChatqPermitDataRule); data = `$script:ChatqData; deny = @(`$set.permissions.deny); server = [string]`$mcp.mcpServers.chatqpermit.type; tool = 'mcp__chatqpermit__decide' } | ConvertTo-Json -Compress)
"@
        $r = Invoke-RealPs $sb 'permit-run' $cmd -TimeoutSec 90
        $x = @(Get-WbRows $r.Out)[0]
        $null = Assert-RealCheck $id ($x -and $x.rule -match '^//[a-z]/.+/data/\*\*$') "the data rule is the //<drive>/... form with a lower-case drive letter: $(if ($x) { $x.rule } else { "no result: $($r.Err) $($r.Out)" })"
        $d = if ($x) { @($x.deny) } else { @() }
        $null = Assert-RealCheck $id ($x -and $d -contains 'AskUserQuestion' -and $d -contains "Edit($($x.rule))" -and $d -contains "Write($($x.rule))" -and $d -contains "NotebookEdit($($x.rule))") "the run's own settings.json denies AskUserQuestion and Edit/Write/NotebookEdit of that rule: $($d -join ', ')"
        $null = Assert-RealCheck $id ($x -and $x.server -eq 'stdio') 'mcp.json names the bridge as a stdio server (mcp__chatqpermit__decide)'
        Write-RealHand $id 'two tool calls in one message: held by tests\sections\permit.ps1 ("two waiting, answered in reverse order"); whether the real CLI sends them so is by hand'
        if (Assert-RealGate $id 'claude -p --permission-mode acceptEdits ... (a prompt to edit a file under data/, --settings <run settings.json>, --permission-prompt-tool mcp__chatqpermit__decide) - spends real model calls') {
            Write-RealHand $id 'drive the real CLI with the run settings above: does acceptEdits editing data/ meet the deny rule in the //c/ form; elicitation under host; a call auto sends to a prompt'
        }
    } }

$S['real-claude-limit.2'] = @{ What = 'S46 spike: the hook script as the plugin starts it - exits 0, only a decision line may reach stdout, never a load failure - under 5.1 and pwsh 7; the real-CLI items behind -Real'; Run = {
        $id = 'real-claude-limit.2'
        $sb = New-RealSandbox 'askhook'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $proj = Join-Path $sb.Work 'projAsk'
        $null = New-Item -ItemType Directory -Path $proj -Force
        $null = New-Item -ItemType Directory -Path $sb.Data -Force
        [System.IO.File]::WriteAllText((Join-Path $sb.Data 'config.json'), '{"ask":{"on":true}}', $script:WbUtf8)
        $q = @{ question = 'Which way?'; header = 'Way'; multiSelect = $false; options = @(@{ label = 'A'; description = 'first' }, @{ label = 'B'; description = 'second' }) }
        $payload = @{ session_id = [guid]::NewGuid().ToString(); transcript_path = (Join-Path $proj 'x.jsonl'); cwd = $proj; permission_mode = 'bypassPermissions'; hook_event_name = 'PermissionRequest'
            tool_name = 'AskUserQuestion'; tool_input = @{ questions = @($q) } } | ConvertTo-Json -Compress -Depth 8
        $exes = @([pscustomobject]@{ Name = 'Windows PowerShell 5.1'; Exe = $script:WbPs51 })
        $pw7 = Get-WbPwsh7
        if ($pw7) { $exes += [pscustomobject]@{ Name = 'pwsh 7'; Exe = $pw7 } }
        $hook = Join-Path $sb.Tool 'src\ask-hook.ps1'
        # the native hook too (native/SPEC.md 5.5.3): the plugin's command runs `chatqd ask-hook --root <R>` where
        # the release chatqd of this checkout is built; the same checks of its stdout, exit and log
        $nativeHook = Join-Path $script:RealRoot 'native\target\release\chatqd.exe'
        if (Test-Path -LiteralPath $nativeHook) { $exes += [pscustomobject]@{ Name = 'chatqd ask-hook'; Exe = $nativeHook; Args = @('ask-hook', '--root', $sb.Tool) } }
        else { Write-RealHand $id 'native\target\release\chatqd.exe is not built here: the native hook is not run' }
        foreach ($e in $exes) {
            $psi = New-Object System.Diagnostics.ProcessStartInfo
            $psi.FileName = $e.Exe
            $psi.Arguments = ConvertTo-RealArgLine $(if ($e.Args) { $e.Args } else { @('-NoLogo', '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $hook) })
            $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
            $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
            $psi.StandardOutputEncoding = $script:WbUtf8; $psi.StandardErrorEncoding = $script:WbUtf8
            $psi.EnvironmentVariables['CHATQ_ASK_STEP_MS'] = '100'
            $psi.EnvironmentVariables['CHATQ_ASK_WAIT_SECONDS'] = '60'
            foreach ($k in 'CHATQ_WATCHER', 'CHATQ_ALLPARTS') { [void]$psi.EnvironmentVariables.Remove($k) }
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            $p = [System.Diagnostics.Process]::Start($psi)
            $out = $p.StandardOutput.ReadToEndAsync(); $err = $p.StandardError.ReadToEndAsync()
            $b = [byte[]](0xEF, 0xBB, 0xBF) + $script:WbUtf8.GetBytes($payload)
            $p.StandardInput.BaseStream.Write($b, 0, $b.Length)
            $p.StandardInput.Close()
            $done = $p.WaitForExit(60000)
            if (-not $done) { try { $p.Kill() } catch {} }
            $ms = $sw.ElapsedMilliseconds
            $o = if ($out.Wait(5000)) { $out.Result } else { '' }
            $askLog = Read-WbFile (Join-Path $sb.Data 'logs\ask.log')
            $okOut = ($o.Trim() -eq '') -or ($o.TrimStart().StartsWith('{') -and $o -match '"hookSpecificOutput"')
            $null = Assert-RealCheck $id ($done -and $p.ExitCode -eq 0 -and $okOut -and $askLog -notmatch 'did not load') "$($e.Name): the hook loaded the copy and left in $ms ms with exit $(if ($done) { $p.ExitCode } else { 'hung' }); stdout '$($o.Trim())' (empty, or one decision line); no 'did not load' in ask.log"
        }
        Write-RealHand $id 'S46 items 3, 5, 6, 7, 9 (tool_use in the transcript before the hook reads it, the PermissionRequest hook firing for AskUserQuestion with "timeout" accepted, plan/bypass modes, edited labels, the registry status) need the real CLI; the hook logic is held by tests\sections\ask.ps1 ("the hook, a real child")'
        if (Assert-RealGate $id 'node <the S46 spike script> playing the extension against claude.exe -p --model haiku --tools AskUserQuestion --permission-prompt-tool stdio - spends real haiku calls') {
            Write-RealHand $id 'run the S46 Node spike against claude.exe and read items 3, 5, 6, 7, 9, 10 against TESTING.md S46'
        }
    } }

$S['real-claude-limit.3'] = @{ What = 'S47 open S46 items: the plugin the hook rides in - written, installed through the CLI seam, matcher AskUserQuestion, a command that points at this copy; VS Code and the terminal prompt are by hand'; Run = {
        $id = 'real-claude-limit.3'
        $sb = New-RealSandbox 'askplugin'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $cmd = @"
`$script:AkCli = New-Object System.Collections.Generic.List[string]
`$script:ChatqAskCliSeam = {
    param([string[]]`$ArgList)
    `$line = `$ArgList -join ' '
    `$script:AkCli.Add(`$line)
    if (`$line -eq 'plugin list --json' -or `$line -eq 'plugin marketplace list --json') { return [pscustomobject]@{ Code = 0; Out = '[]' } }
    [pscustomobject]@{ Code = 0; Out = '' }
}
`$null = Set-ChatqNotifyConfig @{ Ask = 'on' }
`$plug = Join-Path `$script:ChatqData 'claude-plugin'
`$h = Read-ChatqJson (Join-Path `$plug 'chatq-ask\hooks\hooks.json')
'RESULT ' + (@{ cli = (`$script:AkCli -join ' | '); matcher = [string]`$h.hooks.PermissionRequest[0].matcher; timeout = [int]`$h.hooks.PermissionRequest[0].hooks[0].timeout; command = [string]`$h.hooks.PermissionRequest[0].hooks[0].command; on = [bool](Get-ChatqAskConfig).On; plug = `$plug } | ConvertTo-Json -Compress)
"@
        $r = Invoke-RealPs $sb 'ask-plugin' $cmd -TimeoutSec 120
        $x = @(Get-WbRows $r.Out)[0]
        $plug = if ($x) { $x.plug } else { '' }
        $null = Assert-RealCheck $id ($x -and $x.cli -eq "plugin list --json | plugin marketplace list --json | plugin marketplace add $plug --scope user | plugin install chatq-ask@chatq-local --scope user") "chatnotify -Ask on: claude's own CLI (a seam here, never run) was asked to add the local marketplace and install chatq-ask: $(if ($x) { $x.cli } else { "$($r.Err) $($r.Out)" })"
        $null = Assert-RealCheck $id ($x -and $x.matcher -ceq 'AskUserQuestion' -and $x.timeout -gt 0 -and $x.on) "the hook is registered for PermissionRequest on AskUserQuestion with a timeout of $(if ($x) { $x.timeout }) s, ask.on set"
        $cmdText = if ($x) { ([string]$x.command).Replace('\', '/') } else { '' }
        $null = Assert-RealCheck $id ($x -and $cmdText -like "*$($sb.Tool.Replace('\', '/'))/src/ask-hook.ps1*") "its command runs ask-hook.ps1 from this copy, not another (with a chatqd at hand, the wrapper holds that line after its `exec`; else it is the line alone): $cmdText"
        Write-RealHand $id 'in real VS Code with the plugin installed: whether the dialog closes when the phone answers, what the panel shows while the hook runs, whether the CLI ends the hook when the PC answers first, whether a hook installed with a chat open is picked up (/reload-plugins or a reload), and the terminal claude prompt - stay by hand'
        if (Assert-RealGate $id 'claude -p with a --settings file naming the hook, no human: read whether the CLI ends the hook when the PC answers first - spends real model calls') {
            Write-RealHand $id 'run the headless claude -p against the installed hook and read whether the CLI ends it'
        }
    } }

$S['real-claude-limit.4'] = @{ What = 'S26.8: Continue all on cut-off chats - one continue job per chat, ahead of a prompt waiting, the first one run through the stub with the continue prompt and --resume; a real reset is by hand'; Run = {
        $id = 'real-claude-limit.4'
        $sb = New-RealSandbox 'continue'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $reset = [DateTimeOffset]::UtcNow.AddMinutes(-30).ToUnixTimeSeconds()
        $c1 = New-WbCutChat $sb -Title 'Cut chat one' -HoursAgo 1 -ResetsAt $reset
        $c2 = New-WbCutChat $sb -Title 'Cut chat two' -HoursAgo 1.2 -ResetsAt $reset
        $c3 = New-WbCutChat $sb -Title 'Cut chat three' -HoursAgo 1.3 -ResetsAt $reset
        $other = New-RealChat $sb -Title 'Other chat' -Prompts @('hello') -Cwd (Join-Path $sb.Work 'projOther')
        $rec = Join-Path $sb.Out 'rec'
        $null = New-Item -ItemType Directory -Path $rec -Force
        $cmd = @"
`$lk = [System.IO.File]::Open(`$script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq '$($other.Id)' -Prompt 'waiting for another chat' *> `$null } finally { `$lk.Dispose() }
`$rows = @(Get-ChatqCutOffChats @() -Hours 168)
`$go = Invoke-ChatqContinueChats -Items `$rows
`$again = Invoke-ChatqContinueChats -Items `$rows
`$order = @(Get-ChatqJobs | ForEach-Object { `$_.kind + ':' + `$_.title }) -join '|'
`$first = @(`$go.Queued)[0]
`$W = New-ChatqWatchState
Invoke-ChatqJob `$W (Find-ChatqJob `$first.id)
`$ran = Find-ChatqJob `$first.id
'RESULT ' + (@{ rows = @(`$rows | ForEach-Object { `$_.Id }); queued = @(`$go.Queued | ForEach-Object { `$_.sessionId }); kinds = @(`$go.Queued | ForEach-Object { `$_.kind }); had = @(`$again.Had); againQueued = @(`$again.Queued).Count; fails = @(`$go.Fails); order = `$order; firstId = `$first.sessionId; state = [string]`$ran.state } | ConvertTo-Json -Compress)
"@
        $r = Invoke-RealPs $sb 'continue-all' $cmd -TimeoutSec 180 -Env @{ FAKE_RECORD = $rec }
        $x = @(Get-WbRows $r.Out)[0]
        $ids = @($c1.Id, $c2.Id, $c3.Id)
        $q = if ($x) { @($x.queued) } else { @() }
        $null = Assert-RealCheck $id ($x -and $q.Count -eq 3 -and (@($ids | Where-Object { $_ -in $q }).Count -eq 3) -and @($x.kinds | Where-Object { $_ -eq 'continue' }).Count -eq 3 -and -not @($x.fails).Count) "Continue all queued one continue job per cut-off chat ($($q.Count) of 3, kinds $(if ($x) { @($x.kinds) -join ',' }), fails $(if ($x) { @($x.fails) -join '|' })) $(if (-not $x) { "$($r.Err) $($r.Out)" })"
        $null = Assert-RealCheck $id ($x -and @($x.had).Count -eq 3 -and [int]$x.againQueued -eq 0) "a second Continue all queues nothing: the three have one already ($(if ($x) { @($x.had).Count }) in Had)"
        $ord = if ($x) { ([string]$x.order) -split '\|' } else { @() }
        $iWait = [array]::IndexOf($ord, 'prompt:Other chat')
        $lastCont = -1; for ($i = 0; $i -lt $ord.Count; $i++) { if ($ord[$i] -like 'continue:*') { $lastCont = $i } }
        $null = Assert-RealCheck $id ($ord.Count -ge 4 -and $iWait -gt $lastCont -and $lastCont -ge 0) "the continues go ahead of the prompt waiting for another chat (the watcher then runs them one at a time): $(if ($x) { $x.order })"
        $argv = Read-WbFile (Join-Path $rec 'argv.txt')
        $stdin = if (Test-Path -LiteralPath (Join-Path $rec 'stdin.bin')) { $script:WbUtf8.GetString([System.IO.File]::ReadAllBytes((Join-Path $rec 'stdin.bin'))) } else { '' }
        $null = Assert-RealCheck $id ($x -and $x.state -ne 'queued' -and $argv -match '--resume' -and $argv.Contains([string]$x.firstId) -and $stdin -match 'Continue from where you left off') "the first one run through the stub: state $(if ($x) { $x.state }), --resume <its chat>, the prompt on stdin is the continue text ('$($stdin.Trim())')"
        Write-RealHand $id 'at a real reset on a real subscription: Continue all one per cut-off chat, the magenta rows becoming jobs - stays by hand; held in Tier 0 by tests\sections\reset-ask.ps1 and auto-continue.ps1'
    } }

$S['real-claude-limit.5'] = @{ What = 'S49.1: the queued run is given the background-tasks-off environment (and a user''s own value wins); the long-suite prompt on the real CLI is behind -Real'; Run = {
        $id = 'real-claude-limit.5'
        $sb = New-RealSandbox 'bgoff'
        Use-RealStubs $sb
        $null = Set-RealSeams $sb
        $chat = New-RealChat $sb -Title 'Background chat' -Prompts @('hello')
        $runs = [ordered]@{}
        foreach ($case in 'default', 'own') {
            $rec = Join-Path $sb.Out "rec-$case"
            $null = New-Item -ItemType Directory -Path $rec -Force
            $cmd = @"
`$lk = [System.IO.File]::Open(`$script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { chatq '$($chat.Id)' -Prompt 'run the long suite' *> `$null } finally { `$lk.Dispose() }
`$j = @(Get-ChatqJobs | Where-Object { `$_.state -eq 'queued' })[-1]
`$W = New-ChatqWatchState
Invoke-ChatqJob `$W (Find-ChatqJob `$j.id)
'RESULT ' + (@{ state = [string](Find-ChatqJob `$j.id).state } | ConvertTo-Json -Compress)
"@
            $envs = @{ FAKE_RECORD = $rec }
            if ($case -eq 'own') { $envs['BASH_DEFAULT_TIMEOUT_MS'] = '600000'; $envs['CLAUDE_CODE_DISABLE_BACKGROUND_TASKS'] = '0' }
            $r = Invoke-RealPs $sb "bg-$case" $cmd -TimeoutSec 120 -Env $envs
            $runs[$case] = [pscustomobject]@{ Env = (Read-WbFile (Join-Path $rec 'env.txt')); Argv = (Read-WbFile (Join-Path $rec 'argv.txt')); Res = @(Get-WbRows $r.Out)[0]; Err = $r.Err }
        }
        $e = $runs['default'].Env
        $get = { param($t, $n) $m = [regex]::Match($t, "(?m)^$n=(.*?)\r?$"); if ($m.Success) { $m.Groups[1].Value } else { $null } }
        $null = Assert-RealCheck $id ($runs['default'].Res -and (& $get $e 'CLAUDE_CODE_DISABLE_BACKGROUND_TASKS') -eq '1' -and (& $get $e 'BASH_MAX_TIMEOUT_MS') -eq '3600000' -and (& $get $e 'BASH_DEFAULT_TIMEOUT_MS') -eq '1800000' -and (& $get $e 'CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS') -eq '3600000') "a queued Claude run's environment: background tasks off, a foreground command up to an hour (30 minutes with no timeout named), print mode waits up to an hour for a workflow or agent: $(($e -split "`n" | Where-Object { $_ -match 'BACKGROUND|BASH_' }) -join ' ')"
        $o = $runs['own'].Env
        $null = Assert-RealCheck $id ($runs['own'].Res -and (& $get $o 'BASH_DEFAULT_TIMEOUT_MS') -eq '600000' -and (& $get $o 'CLAUDE_CODE_DISABLE_BACKGROUND_TASKS') -eq '0' -and (& $get $o 'BASH_MAX_TIMEOUT_MS') -eq '3600000') "a value the watcher's own environment already sets is kept (600000, 0), the others still given: $(($o -split "`n" | Where-Object { $_ -match 'BACKGROUND|BASH_' }) -join ' ')"
        $null = Assert-RealCheck $id ($runs['default'].Argv -notmatch 'run_in_background' -and $runs['default'].Argv -notmatch '--dangerously') "the argv offers no background flag: $((($runs['default'].Argv -split "`n") | Where-Object { $_ -like '-*' }) -join ' ')"
        if (Assert-RealGate $id 'claude -p asked for a long test suite in the background (BASH_* and CLAUDE_CODE_* as above) - spends real model calls') {
            Write-RealHand $id 'run the real CLI with a prompt asking for a long suite in the background: the run log offers no run_in_background, a command past 2 minutes finishes, nothing is killed after the turn'
        }
    } }

# --- spike-gate-hour.1 : S58 steps 8 and 9 --------------------------------------------------------------------

$S['spike-gate-hour.1'] = @{ What = 'S58.8, .9: the spike takes --gate --seconds and logs to data/spike.log; the 3660 s hour and the macOS run need a built spike and a Mac'; Run = {
        $id = 'spike-gate-hour.1'
        $src = Join-Path $script:WbRoot 'native\spikes\overlay\src'
        $hits = @(Get-ChildItem -LiteralPath $src -Recurse -File -Filter *.rs -EA SilentlyContinue | Select-String -Pattern '--gate|"--seconds"|gate summary' -SimpleMatch:$false -EA SilentlyContinue)
        $has = @($hits | ForEach-Object { $_.Line } | Where-Object { $_ -match '--gate' }).Count -ge 1 -and @($hits | ForEach-Object { $_.Line } | Where-Object { $_ -match '--seconds' }).Count -ge 1
        $null = Assert-RealCheck $id $has 'the spike source reads --gate and --seconds (the command in docs/testing-by-hand.md S58 step 8 still names flags it has)'
        $built = @(Get-ChildItem -LiteralPath (Join-Path $script:WbRoot 'native\spikes\overlay\target') -Recurse -File -Filter '*.exe' -EA SilentlyContinue | Where-Object { $_.FullName -match '\\release\\' -and $_.Name -notmatch 'build' })
        if (Assert-RealGate $id "the spike's release exe --gate --seconds 3660, then read minutes 45-60 of <exe dir>\data\spike.log (an hour of a real window; $(if ($built.Count) { "built: $($built[0].FullName)" } else { 'not built here: cargo build --release in native\spikes\overlay' }))") {
            Write-RealHand $id 'run the spike for 3660 s and read the memory gate figure and slope of minutes 45-60 in data\spike.log'
        }
        Write-RealHand $id 'S58 step 9, the spike on macOS, needs a Mac (Tier 2)'
    } }

exit (Invoke-RealScenarios -Name 'real-watch-b' -Scenarios $S -Only $Only -List:$List -Real:$Real)
