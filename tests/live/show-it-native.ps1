<#
The Tier 1 rig for "Show it in Rust":
chatq-overlay.exe --show-it against Show-ChatFresh -Via button in powershell.exe,
and the extension's way between the two. Written to be run on this PC with the
user's go (TESTING.md Tier 1); nothing in the plan that wrote it ran it.

Never drives the real mouse, keyboard or foreground. Nothing here sends a click:
T7 (-Real) only waits for the user's own click and reads what it left in
watcher.log.

The exe is windows_subsystem = "windows", so `& exe` neither waits nor captures
stdout: every run goes through System.Diagnostics.Process with redirected
output, as node's execFile does for the extension.

Sandbox. Everything is under data/live/show-it-native/ (wiped as a run starts):
  tool\      a copy of the script and its src\, an empty data\ (the exe's --root;
             wiped before each case), and bin\<ver>\x86_64-pc-windows-msvc\
             chatq-overlay.exe where the extension's exeFor looks
  fake\<c>\  per case: Code.exe and claude.exe (or the decoy's name), each a
             copy of cmd.exe
  cases\<c>\ per case: claude\ (a sandbox Claude home: sessions\, projects\) and
             work\ (the chat's folder)
CLAUDE_CONFIG_DIR and --home both name the case's claude\, so this PC's real
~/.claude registry is never read, and no real process is ended. The exe and
every PowerShell child are given the sandbox tool folder; nothing is written
outside it. Only T1 reads outside it (the user's own data/logs/watcher.log, read
only), and only T7 (-Real) reads it again.

Fake claudes. Code.exe (a copy of cmd.exe) is started first and starts claude.exe
(another copy, which runs ping), so the claude's parent is an image named Code
that began before it: the ownership rule of 5.9. Its sessions\<pid>.json is a
real registry file (entrypoint claude-vscode, idle, procStart and startedAt from
the process's real start). No node is needed for them. The extension's own code
(T5, T6) is run by node with the vscode module stubbed, as tests/extension-check.js
does, so it needs node on PATH.

  T1  before: the last 20 `show (run)` and `show (button)` lines of the user's
      data/logs/watcher.log: the `live` lap and `in N ms` medians
  T2  --show-it --judge-only, -Runs times (20), against Show-ChatFresh -Via button
      in powershell.exe over the same sandbox: identical verdict lines, and the
      medians of each, exe start to exit
  T3  --show-it --grace 2 on a fake idle claude under a fake Code.exe: the tree
      is gone, idle-ended.json has one note, the log has "show: ended idle chat
      process"
  T4  the destructive guards against the built exe (5.9): a decoy image name,
      procStart 3 s and one tick off, another HostPid, a StartedBefore before the
      process began: nothing is ended
  T5  old-exe fallback: the extension's exe is -OldExe (a 1.3.21 or 1.3.22
      chatq-overlay.exe): "Show it check: PowerShell (exit 101)" then
      "(exe exited 101 before)", the verdict PowerShell's, no overlay left running
  T6  CHATQ_SHOWIT=ps: "Show it check: PowerShell (CHATQ_SHOWIT=ps)", and the
      extension started no exe (the rig watches its execFile)
  T7  -Real: the user clicks Show it on an idle chat open in a VS Code tab; the
      rig waits for the watcher.log lines the click leaves and prints them

Run:   pwsh -File tests/live/show-it-native.ps1 [-Only T2,T3] [-List] [-Runs 20]
       powershell -File tests/live/show-it-native.ps1 -OldExe C:\path\to\old\chatq-overlay.exe
       pwsh -File tests/live/show-it-native.ps1 -Only T7 -Real
-Exe is the release build with --show-it (default
native\overlay\target\show-it\release\chatq-overlay.exe; build it with
cargo build --release -p chatq-overlay --manifest-path native/overlay/Cargo.toml
--config native/.cargo/config.toml --target-dir 'native\overlay\target\show-it';
inside the overlay's target, so the Clean task's cargo clean takes it). It is
copied once per run into the sandbox. -Tool is the installed tool folder, for T1
and T7 (default ~\Tools\Chat-Session-Agent-Mk5).

Stays by hand (HAND lines): CHATQ_SHOWIT=ps taking effect after a real VS Code
restart (T6 runs the extension's code in node with the variable set, the same
read), and T7's tab, "process exited with code 1" and the extension log's
"Show it check: native". Exit code = the number of FAIL lines.
#>
param(
    [string[]]$Only, [switch]$List,
    [string]$Exe, [string]$OldExe,
    [int]$Runs = 20,
    [switch]$Real, [int]$WaitSeconds = 180,
    [string]$Tool = (Join-Path $env:USERPROFILE 'Tools\Chat-Session-Agent-Mk5')
)
$ErrorActionPreference = 'Stop'

$script:SitRoot = Split-Path (Split-Path $PSScriptRoot)
$script:SitBox = Join-Path $script:SitRoot 'data\live\show-it-native'
$script:SitTool = Join-Path $script:SitBox 'tool'
$script:SitTarget = 'x86_64-pc-windows-msvc'
$script:SitExe = $null
$script:SitFakes = [System.Collections.ArrayList]::new()
$script:SitPass = 0
$script:SitFail = 0
$script:SitHand = 0

$script:SitSteps = [ordered]@{
    T1 = 'before: the last 20 show (run) and show (button) lines of the user''s watcher.log'
    T2 = '--show-it --judge-only against Show-ChatFresh -Via button, -Runs times: the same verdict line, the medians'
    T3 = '--show-it --grace 2 on a fake idle claude: the tree gone, one idle-ended note, the log line'
    T4 = 'the guards: a decoy name, procStart off, another HostPid, a StartedBefore before it began: nothing ended'
    T5 = 'the old exe: PowerShell (exit 101), then (exe exited 101 before); needs -OldExe'
    T6 = 'CHATQ_SHOWIT=ps: PowerShell (CHATQ_SHOWIT=ps) and no exe started'
    T7 = '-Real: the user clicks Show it in VS Code; the watcher.log lines it leaves'
}
if ($List) { foreach ($k in $script:SitSteps.Keys) { '{0}  {1}' -f $k, $script:SitSteps[$k] }; return }

# ---- the check lines -------------------------------------------------------

function Check {
    param([Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][bool]$Ok, [string]$Detail = '')
    $tail = if ($Detail) { " : $Detail" } else { '' }
    if ($Ok) { $script:SitPass++; Write-Host "PASS $Id$tail" } else { $script:SitFail++; Write-Host "FAIL $Id$tail" }
}

function Hand {
    param([Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$Text)
    $script:SitHand++
    Write-Host "HAND $Id : $Text"
}

function Write-Record {
    param([string]$Text)
    Write-Host "RECORD $Text"
}

function Get-Median {
    param([double[]]$Values)
    $v = @($Values | Sort-Object)
    if (-not $v.Count) { return $null }
    $m = [int][Math]::Floor($v.Count / 2)
    if ($v.Count % 2) { return $v[$m] }
    return (($v[$m - 1] + $v[$m]) / 2)
}

# ---- the sandbox -----------------------------------------------------------

# a folder under the sandbox, and nowhere else, removed (retrying: a process
# that was just ended may hold it a moment)
function Remove-SitTree {
    param([Parameter(Mandatory)][string]$Path)
    $full = [IO.Path]::GetFullPath($Path)
    $box = [IO.Path]::GetFullPath($script:SitBox)
    if ($full -ne $box -and -not $full.StartsWith($box + '\', [StringComparison]::OrdinalIgnoreCase)) { throw "refusing to remove ${full}: not under $box" }
    for ($i = 0; $i -lt 20 -and (Test-Path -LiteralPath $full); $i++) {
        try { Remove-Item -LiteralPath $full -Recurse -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 250 }
    }
    if (Test-Path -LiteralPath $full) { throw "could not remove $full (a process still holds it?)" }
}

function Get-SitExe {
    if ($script:SitExe) { return $script:SitExe }
    $src = $Exe
    if (-not $src) { $src = Join-Path $script:SitRoot 'native\overlay\target\show-it\release\chatq-overlay.exe' }
    if (-not (Test-Path -LiteralPath $src)) {
        throw "the rig exe $src does not exist; build it: cargo build --release -p chatq-overlay --manifest-path native/overlay/Cargo.toml --config native/.cargo/config.toml --target-dir 'native\overlay\target\show-it'"
    }
    $dir = Join-Path $script:SitBox 'exe'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $dst = Join-Path $dir 'chatq-overlay.exe'
    Copy-Item -LiteralPath $src -Destination $dst -Force
    $script:SitExe = $dst
    $dst
}

# the version the loader says, which names the extension's bin\<version>\ folder
function Get-SitVersion {
    $text = [IO.File]::ReadAllText((Join-Path $script:SitRoot 'Chat-Session-Agent-Mk5.ps1'))
    if ($text -match '\$script:ChatVersion\s*=\s*''([^'']+)''') { return $Matches[1] }
    throw 'no $script:ChatVersion in Chat-Session-Agent-Mk5.ps1'
}

function Get-SitBinExe {
    Join-Path $script:SitTool ('bin\{0}\{1}\chatq-overlay.exe' -f (Get-SitVersion), $script:SitTarget)
}

# the sandbox tool folder, once per run: the script and src\ (what the
# PowerShell child loads), the exe where exeFor finds it
function New-SitTool {
    if (Test-Path -LiteralPath $script:SitBox) { Remove-SitTree $script:SitBox }
    New-Item -ItemType Directory -Force $script:SitTool | Out-Null
    Copy-Item -LiteralPath (Join-Path $script:SitRoot 'Chat-Session-Agent-Mk5.ps1') -Destination $script:SitTool
    Copy-Item -LiteralPath (Join-Path $script:SitRoot 'src') -Destination $script:SitTool -Recurse
    $bin = Get-SitBinExe
    New-Item -ItemType Directory -Force (Split-Path $bin) | Out-Null
    Copy-Item -LiteralPath (Get-SitExe) -Destination $bin -Force
}

# One case: a fresh data\ for the tool, a sandbox Claude home and a chat folder
# with one transcript (old enough to be idle). No process yet.
function New-SitCase {
    param([Parameter(Mandatory)][string]$Name)
    $root = Join-Path $script:SitBox "cases\$Name"
    if (Test-Path -LiteralPath $root) { Remove-SitTree $root }
    $data = Join-Path $script:SitTool 'data'
    if (Test-Path -LiteralPath $data) { Remove-SitTree $data }
    $claude = Join-Path $root 'claude'
    $work = Join-Path $root 'work'
    foreach ($d in $data, (Join-Path $claude 'sessions'), $work) { New-Item -ItemType Directory -Force $d | Out-Null }
    $sid = [guid]::NewGuid().ToString()
    $slug = $work -replace '[^A-Za-z0-9]', '-'
    $pdir = Join-Path $claude "projects\$slug"
    New-Item -ItemType Directory -Force $pdir | Out-Null
    $tr = Join-Path $pdir "$sid.jsonl"
    $utf8 = New-Object System.Text.UTF8Encoding $false
    $lines = @(
        ('{{"type":"user","sessionId":"{0}","cwd":{1},"entrypoint":"claude-vscode","message":{{"role":"user","content":"hello"}}}}' -f $sid, ($work | ConvertTo-Json -Compress)),
        ('{{"type":"assistant","sessionId":"{0}","message":{{"role":"assistant","content":[{{"type":"text","text":"hi"}}]}}}}' -f $sid)
    )
    [IO.File]::WriteAllText($tr, (($lines -join "`n") + "`n"), $utf8)
    (Get-Item -LiteralPath $tr).LastWriteTime = (Get-Date).AddMinutes(-10)
    [pscustomobject]@{ Name = $Name; Root = $root; Claude = $claude; Work = $work; Sid = $sid; Transcript = $tr; Data = $data }
}

# ---- the processes ---------------------------------------------------------

function Join-SitArgs {
    param([string[]]$ArgList)
    ($ArgList | ForEach-Object {
        $a = [string]$_
        if ($a -eq '' -or $a -match '[\s"]') { '"' + ($a -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"' } else { $a }
    }) -join ' '
}

# A program run to its end with stdout and stderr read: @{ Code; Out; Err; Ms; TimedOut }.
# -Env is laid over this process's environment.
function Invoke-SitProc {
    param([Parameter(Mandatory)][string]$File, [string[]]$ArgList = @(), [hashtable]$Env = @{}, [int]$TimeoutSec = 60)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $File
    $psi.Arguments = Join-SitArgs $ArgList
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    foreach ($k in $Env.Keys) { $psi.EnvironmentVariables[[string]$k] = [string]$Env[$k] }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $p = [System.Diagnostics.Process]::Start($psi)
    $out = $p.StandardOutput.ReadToEndAsync()
    $err = $p.StandardError.ReadToEndAsync()
    $done = $p.WaitForExit($TimeoutSec * 1000)
    if (-not $done) { try { $p.Kill() } catch {}; $p.WaitForExit(5000) | Out-Null }
    else { $p.WaitForExit() }
    $sw.Stop()
    [pscustomobject]@{ Code = $(if ($done) { $p.ExitCode } else { -1 }); Out = [string]$out.Result; Err = [string]$err.Result; Ms = [int]$sw.ElapsedMilliseconds; TimedOut = (-not $done) }
}

function Stop-SitTree {
    param([int]$ProcessId)
    if ($ProcessId -le 0) { return }
    try {
        Start-Process -FilePath (Join-Path $env:SystemRoot 'System32\taskkill.exe') -ArgumentList "/PID $ProcessId /T /F" -WindowStyle Hidden -Wait | Out-Null
    } catch {}
}

function Test-SitAlive {
    param([int]$ProcessId)
    [bool](Get-Process -Id $ProcessId -ErrorAction SilentlyContinue)
}

function Wait-SitGone {
    param([int[]]$Pids, [int]$Ms = 5000)
    $until = [DateTime]::UtcNow.AddMilliseconds($Ms)
    do {
        $alive = @($Pids | Where-Object { $_ -and (Test-SitAlive $_) })
        if (-not $alive.Count) { return $true }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $until)
    return $false
}

# Code.exe started first, claude.exe (named -ChildName) started by it, and the
# registry file the claude would have written. -ProcStartShift moves procStart
# by ticks off the real start; -Status is the registry's. No node, no VS Code.
function Start-SitFake {
    param([Parameter(Mandatory)]$Case, [string]$ChildName = 'claude.exe', [string]$Status = 'idle', [int64]$ProcStartShift = 0)
    $dir = Join-Path $script:SitBox "fake\$($Case.Name)"
    New-Item -ItemType Directory -Force $dir | Out-Null
    $cmd = Join-Path $env:SystemRoot 'System32\cmd.exe'
    $code = Join-Path $dir 'Code.exe'
    $child = Join-Path $dir $ChildName
    Copy-Item -LiteralPath $cmd -Destination $code -Force
    Copy-Item -LiteralPath $cmd -Destination $child -Force
    $inner = '"' + $child + '" /d /s /c "ping -n 600 127.0.0.1 >nul"'
    $cp = Start-Process -FilePath $code -ArgumentList ('/d /s /c "' + $inner + '"') -WindowStyle Hidden -PassThru
    [void]$script:SitFakes.Add($cp.Id)
    $kid = $null
    for ($i = 0; $i -lt 100 -and -not $kid; $i++) {
        Start-Sleep -Milliseconds 100
        $kid = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($cp.Id)" -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq $ChildName }) | Select-Object -First 1
    }
    if (-not $kid) { throw "the fake $ChildName did not start under Code.exe ($($cp.Id))" }
    $kidPid = [int]$kid.ProcessId
    $grand = @()
    for ($i = 0; $i -lt 30 -and -not $grand.Count; $i++) {
        $grand = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$kidPid" -ErrorAction SilentlyContinue | ForEach-Object { [int]$_.ProcessId })
        if (-not $grand.Count) { Start-Sleep -Milliseconds 100 }
    }
    $start = (Get-Process -Id $kidPid).StartTime
    $codeStart = (Get-Process -Id $cp.Id).StartTime
    $reg = [ordered]@{
        pid = $kidPid; sessionId = $Case.Sid; cwd = $Case.Work; status = $Status; kind = 'interactive'
        procStart = [string]($start.ToFileTimeUtc() + $ProcStartShift)
        startedAt = ([DateTimeOffset]$start).ToUnixTimeMilliseconds()
        updatedAt = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        entrypoint = 'claude-vscode'
    }
    $rf = Join-Path $Case.Claude "sessions\$kidPid.json"
    [IO.File]::WriteAllText($rf, ($reg | ConvertTo-Json -Compress), (New-Object System.Text.UTF8Encoding $false))
    [pscustomobject]@{ CodePid = [int]$cp.Id; Pid = $kidPid; Grand = $grand; Start = $start; CodeStart = $codeStart; Registry = $rf }
}

function Stop-SitFakes {
    foreach ($p in @($script:SitFakes)) { Stop-SitTree $p }
    $script:SitFakes.Clear()
}

# ---- one call each way -----------------------------------------------------

function Get-SitShowArgs {
    param($Case, [switch]$JudgeOnly, [int]$Grace, [int]$HostPid, [string]$StartedBefore)
    $a = @('--show-it', '--root', $script:SitTool, '--sid', $Case.Sid, '--cwd', $Case.Work, '--home', $Case.Claude)
    if ($JudgeOnly) { $a += '--judge-only' }
    if ($Grace -gt 0) { $a += @('--grace', [string]$Grace) }
    if ($HostPid -gt 0) { $a += @('--host-pid', [string]$HostPid) }
    if ($StartedBefore) { $a += @('--started-before', $StartedBefore) }
    $a
}

function Invoke-SitNative {
    param($Case, [switch]$JudgeOnly, [int]$Grace, [int]$HostPid, [string]$StartedBefore)
    $a = Get-SitShowArgs -Case $Case -JudgeOnly:$JudgeOnly -Grace $Grace -HostPid $HostPid -StartedBefore $StartedBefore
    $t = 60 + $Grace
    Invoke-SitProc -File (Get-SitExe) -ArgList $a -Env @{ CLAUDE_CONFIG_DIR = $Case.Claude } -TimeoutSec $t
}

function ConvertTo-SitQuoted { param([string]$Text) "'" + ($Text -replace "'", "''") + "'" }

# the extension's verdictCommand, run as it is: Windows PowerShell 5.1
function Invoke-SitPowerShell {
    param($Case, [switch]$JudgeOnly, [int]$Grace, [int]$HostPid, [string]$StartedBefore)
    $script = Join-Path $script:SitTool 'Chat-Session-Agent-Mk5.ps1'
    $c = '$env:CHATQ_OVERLAY=''1''; . ' + (ConvertTo-SitQuoted $script) + '; $r = @(Show-ChatFresh -Via button -SessionId ' +
        (ConvertTo-SitQuoted $Case.Sid) + ' -Cwd ' + (ConvertTo-SitQuoted $Case.Work) + ' -ConfigDir ' + (ConvertTo-SitQuoted $Case.Claude)
    if ($JudgeOnly) { $c += ' -JudgeOnly' }
    if ($Grace -gt 0) { $c += " -GraceSeconds $Grace" }
    if ($HostPid -gt 0) { $c += " -HostPid $HostPid" }
    if ($StartedBefore) { $c += ' -StartedBefore ' + (ConvertTo-SitQuoted $StartedBefore) }
    $c += ')[-1]; [Console]::Out.WriteLine((ConvertTo-ChatFreshVerdict $r))'
    $enc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($c))
    $ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    Invoke-SitProc -File $ps -ArgList @('-NoProfile', '-NonInteractive', '-EncodedCommand', $enc) -Env @{ CLAUDE_CONFIG_DIR = $Case.Claude } -TimeoutSec (90 + $Grace)
}

# the last line of the output that is a JSON object
function Get-SitVerdictLine {
    param([string]$Text)
    $l = @(([string]$Text -split "\r?\n") | Where-Object { $_.Trim().StartsWith('{') }) | Select-Object -Last 1
    if ($l) { return $l.Trim() }
    return ''
}

function Read-SitVerdict {
    param([string]$Line)
    if (-not $Line) { return $null }
    try { return ($Line | ConvertFrom-Json) } catch { return $null }
}

function Read-SitNotes {
    $p = Join-Path $script:SitTool 'data\idle-ended.json'
    if (-not (Test-Path -LiteralPath $p)) { return @() }
    try { return @((([IO.File]::ReadAllText($p).TrimStart([char]0xFEFF)) | ConvertFrom-Json).notes) } catch { return @() }
}

function Read-SitWatcherLog {
    $p = Join-Path $script:SitTool 'data\logs\watcher.log'
    if (-not (Test-Path -LiteralPath $p)) { return '' }
    [IO.File]::ReadAllText($p)
}

function Get-SitNative {
    param($R)
    $line = Get-SitVerdictLine $R.Out
    [pscustomobject]@{ Line = $line; V = (Read-SitVerdict $line) }
}

# ---- T1 --------------------------------------------------------------------

function Get-SitShowLines {
    param([string]$Log, [string]$Via, [int]$Last = 20)
    $rows = foreach ($l in @(Get-Content -LiteralPath $Log -Encoding UTF8 -ErrorAction Stop)) {
        if ($l -match ('show \(' + $Via + '\) \S+: .* in (\d+) ms \((.*)\)\s*$')) {
            $live = if ($Matches[2] -match '(?:^|, )live (\d+)') { [double]$Matches[1] } else { $null }
            [pscustomobject]@{ Ms = [double]$Matches[1]; Live = $live; Line = $l }
        }
    }
    @($rows | Select-Object -Last $Last)
}

function Test-T1 {
    $log = Join-Path $Tool 'data\logs\watcher.log'
    if (-not (Test-Path -LiteralPath $log)) { Hand 'T1' "no $log to read (-Tool); read the last 20 show (run) and show (button) lines by hand"; return }
    foreach ($via in 'run', 'button') {
        $rows = @(Get-SitShowLines $log $via)
        if (-not $rows.Count) { Hand "T1.$via" "no show ($via) line in $log"; continue }
        $live = @($rows | Where-Object { $null -ne $_.Live } | ForEach-Object { $_.Live })
        $mLive = if ($live.Count) { Get-Median $live } else { $null }
        Check "T1.$via" $true ("{0} lines" -f $rows.Count)
        Write-Record ("T1 show ({0}): n {1}, in-ms median {2}, live-lap median {3}" -f $via, $rows.Count, (Get-Median @($rows | ForEach-Object { $_.Ms })), $(if ($null -ne $mLive) { $mLive } else { 'none' }))
    }
}

# ---- T2 --------------------------------------------------------------------

function Test-T2 {
    $case = New-SitCase 't2'
    $fake = Start-SitFake $case
    try {
        $nat = [System.Collections.ArrayList]::new(); $ps = [System.Collections.ArrayList]::new()
        $bad = [System.Collections.ArrayList]::new()
        for ($i = 1; $i -le $Runs; $i++) {
            $n = Invoke-SitNative $case -JudgeOnly
            $p = Invoke-SitPowerShell $case -JudgeOnly
            $nl = Get-SitVerdictLine $n.Out; $pl = Get-SitVerdictLine $p.Out
            if ($n.Code -ne 0 -or -not $nl) { [void]$bad.Add("run ${i}: native exit $($n.Code), stdout '$($n.Out.Trim())', stderr '$($n.Err.Trim())'") }
            elseif ($nl -ne $pl) { [void]$bad.Add("run ${i}: native $nl, PowerShell $pl") }
            else { [void]$nat.Add($n.Ms); [void]$ps.Add($p.Ms) }
        }
        Check 'T2.live' ($bad.Count -eq 0) $(if ($bad.Count) { "$($bad.Count) of $Runs differ; first: $($bad[0])" } else { "$Runs of $Runs verdict lines identical" })
        $v = Read-SitVerdict (Get-SitVerdictLine (Invoke-SitNative $case -JudgeOnly).Out)
        Check 'T2.live-says-live' ($v -and $v.oldProcess -eq 'live' -and $v.outcome -eq 'ok' -and $null -eq $v.busy -and $v.judged -eq 'only' -and @($v.hostPids) -contains $fake.CodePid) `
            $(if ($v) { ($v | ConvertTo-Json -Compress) } else { 'no verdict' })
        if ($nat.Count) {
            Write-Record ("T2 judge-only, {0} runs: native median {1} ms (exe start to exit), Show-ChatFresh -Via button in powershell.exe median {2} ms" -f $nat.Count, (Get-Median $nat), (Get-Median $ps))
        }
    }
    finally { Stop-SitFakes }
    # no process at all: both say none
    $case2 = New-SitCase 't2-none'
    $n = Invoke-SitNative $case2 -JudgeOnly
    $p = Invoke-SitPowerShell $case2 -JudgeOnly
    $nl = Get-SitVerdictLine $n.Out; $pl = Get-SitVerdictLine $p.Out
    Check 'T2.none' ($n.Code -eq 0 -and $nl -and $nl -eq $pl) "native '$nl' (exit $($n.Code)), PowerShell '$pl'"
}

# ---- T3 --------------------------------------------------------------------

function Test-T3 {
    $case = New-SitCase 't3'
    $fake = Start-SitFake $case
    try {
        $r = Invoke-SitNative $case -Grace 2 -HostPid $fake.CodePid
        $n = Get-SitNative $r
        Check 'T3.exit' ($r.Code -eq 0 -and $n.V) "exit $($r.Code), stdout '$($r.Out.Trim())', stderr '$($r.Err.Trim())'"
        Check 'T3.verdict' ($n.V -and $n.V.oldProcess -eq 'ended' -and $n.V.outcome -eq 'ok') $n.Line
        Check 'T3.tree-gone' (Wait-SitGone (@($fake.Pid) + @($fake.Grand)) 5000) ("claude {0}, its children {1}" -f $fake.Pid, ($fake.Grand -join ','))
        $notes = @(Read-SitNotes)
        Check 'T3.note' ($notes.Count -eq 1 -and $notes[0].sessionId -eq $case.Sid -and [int]$notes[0].hostPid -eq $fake.CodePid) ("{0} note(s): {1}" -f $notes.Count, ($notes | ConvertTo-Json -Compress))
        $log = Read-SitWatcherLog
        Check 'T3.log' ($log -match ('show: ended idle chat process {0} \({1}\)' -f $fake.Pid, $case.Sid.Substring(0, 8))) 'watcher.log has "show: ended idle chat process"'
    }
    finally { Stop-SitFakes }
}

# ---- T4 --------------------------------------------------------------------

# one guard: the process is still there, nothing ended, no note, no "ended" line
function Test-SitGuard {
    param([string]$Id, [string]$ChildName = 'claude.exe', [int64]$ProcStartShift = 0, [string]$What)
    $case = New-SitCase "t4-$Id"
    $fake = Start-SitFake $case -ChildName $ChildName -ProcStartShift $ProcStartShift
    try {
        switch ($Id) {
            'hostpid' { $r = Invoke-SitNative $case -Grace 1 -HostPid $PID }
            'startedbefore' { $r = Invoke-SitNative $case -Grace 1 -StartedBefore ($fake.Start.AddHours(-1).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ')) }
            default { $r = Invoke-SitNative $case -Grace 1 -HostPid $fake.CodePid }
        }
        $n = Get-SitNative $r
        $alive = Test-SitAlive $fake.Pid
        $log = Read-SitWatcherLog
        $notes = @(Read-SitNotes)
        $ok = ($r.Code -eq 0 -and $n.V -and $n.V.oldProcess -ne 'ended' -and $alive -and -not $notes.Count -and $log -notmatch 'show: ended idle chat process')
        Check "T4.$Id" $ok ("$What; exit $($r.Code), verdict '$($n.Line)', process alive $alive, notes $($notes.Count), stderr '$($r.Err.Trim())'")
    }
    finally { Stop-SitFakes }
}

function Test-T4 {
    Test-SitGuard 'decoy' -ChildName 'xclaude.exe' -What 'a child image named xclaude.exe'
    Test-SitGuard 'procstart' -ProcStartShift 30000001 -What 'procStart 3 s and one tick off the real start'
    Test-SitGuard 'hostpid' -What 'a HostPid that is not the chat''s window'
    Test-SitGuard 'startedbefore' -What 'a StartedBefore an hour before the process began'
}

# ---- T5, T6: the extension's own code, in node -----------------------------

$script:SitHarness = @'
'use strict';
// The extension's getVerdict with the vscode module stubbed (tests/extension-check.js
// does the same), and child_process.execFile watched: what it started, in order.
const Module = require('module');
const path = require('path');
const cp = require('child_process');
const cfg = JSON.parse(process.env.SIT_CFG);
const logged = [];
const spawned = [];
const realExecFile = cp.execFile;
cp.execFile = function (file) { spawned.push(path.basename(String(file)).toLowerCase()); return realExecFile.apply(this, arguments); };
const stub = {
    workspace: {
        getConfiguration: (sec) => ({
            get: (k) => (sec === 'chatManager' && k === 'folder' ? cfg.tool : ''),
            inspect: (k) => (sec === 'chatManager' && k === 'folder' ? { key: k, globalValue: cfg.tool } : { key: k })
        }),
        workspaceFolders: []
    },
    window: { createOutputChannel: () => ({ appendLine: (l) => logged.push(l.replace(/^\S+\s+/, '')), show() { } }), state: { focused: true } },
    commands: {},
    ViewColumn: { Active: -1, Beside: -2 },
    Uri: { file: (p) => ({ fsPath: p, scheme: 'file' }) },
    ThemeColor: class { constructor(id) { this.id = id; } },
    extensions: { getExtension: () => undefined },
    TabInputWebview: class { },
    TabInputText: class { }
};
const load = Module._load;
Module._load = function (req) {
    if (req === 'vscode') return stub;
    return load.apply(this, arguments);
};
const ext = require(cfg.extension);
(async () => {
    const verdicts = [];
    for (const c of cfg.calls) verdicts.push(await ext._getVerdict(c.req, cfg.file, c.o));
    process.stdout.write('SIT-RESULT ' + JSON.stringify({ logged, spawned, verdicts }) + '\n');
    process.exit(0);
})();
'@

# getVerdict -Calls times, as the extension runs it; @{ Logged; Spawned; Verdicts } or $null
function Invoke-SitExtension {
    param($Case, [hashtable]$ExtraEnv = @{}, [int]$Calls = 1)
    $node = Get-Command node -ErrorAction SilentlyContinue
    if (-not $node) { return $null }
    $js = Join-Path $script:SitBox 'harness.js'
    [IO.File]::WriteAllText($js, $script:SitHarness, (New-Object System.Text.ASCIIEncoding))
    $req = [ordered]@{ sessionId = $Case.Sid; cwd = $Case.Work; home = $Case.Claude }
    $callList = @(1..$Calls | ForEach-Object { [ordered]@{ req = $req; o = [ordered]@{ judgeOnly = $true } } })
    $cfg = [ordered]@{
        tool = $script:SitTool; extension = (Join-Path $script:SitRoot 'extension\extension.js')
        # signalFiles()[0], as the real caller passes it: getVerdict takes two dirnames
        # of it to find Chat-Session-Agent-Mk5.ps1 in the tool folder
        file = (Join-Path $script:SitTool 'data\reload-request'); calls = $callList
    }
    $env2 = @{ SIT_CFG = ($cfg | ConvertTo-Json -Compress -Depth 6); CLAUDE_CONFIG_DIR = $Case.Claude }
    foreach ($k in $ExtraEnv.Keys) { $env2[$k] = $ExtraEnv[$k] }
    $r = Invoke-SitProc -File $node.Source -ArgList @($js) -Env $env2 -TimeoutSec (60 * $Calls)
    $line = @(($r.Out -split "\r?\n") | Where-Object { $_.StartsWith('SIT-RESULT ') }) | Select-Object -Last 1
    if (-not $line) { Write-Host "  (node said: exit $($r.Code), $($r.Out.Trim()) $($r.Err.Trim()))"; return $null }
    $o = $line.Substring(11) | ConvertFrom-Json
    [pscustomobject]@{ Logged = @($o.logged); Spawned = @($o.spawned); Verdicts = @($o.verdicts) }
}

function Get-SitOverlayProcs {
    param([string]$Path)
    @(Get-Process -Name 'chatq-overlay' -ErrorAction SilentlyContinue | Where-Object { try { $_.Path -eq $Path } catch { $false } })
}

function Test-T5 {
    if (-not $OldExe) { Hand 'T5' 'needs -OldExe, a chatq-overlay.exe of 1.3.21 or 1.3.22 (the old-exe fallback case); not run'; return }
    if (-not (Test-Path -LiteralPath $OldExe)) { Check 'T5.old-exe' $false "$OldExe does not exist"; return }
    if (-not (Get-Command node -ErrorAction SilentlyContinue)) { Hand 'T5' 'needs node on PATH to run the extension code; not run'; return }
    $case = New-SitCase 't5'
    $fake = Start-SitFake $case
    $bin = Get-SitBinExe
    try {
        Copy-Item -LiteralPath $OldExe -Destination $bin -Force
        $x = Invoke-SitExtension $case -Calls 2
        Check 'T5.ran' ($null -ne $x) 'the extension code ran in node'
        if ($x) {
            $first = [array]::IndexOf($x.Logged, 'Show it check: PowerShell (exit 101)')
            $second = [array]::IndexOf($x.Logged, 'Show it check: PowerShell (exe exited 101 before)')
            Check 'T5.log' ($first -ge 0 -and $second -gt $first) ($x.Logged -join ' | ')
            Check 'T5.spawned' (($x.Spawned -join ',') -eq 'chatq-overlay.exe,powershell.exe,powershell.exe') ($x.Spawned -join ',')
            $v = @($x.Verdicts)
            Check 'T5.verdict' ($v.Count -eq 2 -and $v[0] -and $v[1] -and $v[0].oldProcess -eq 'live' -and $v[1].oldProcess -eq 'live') (($v | ForEach-Object { if ($_) { $_ | ConvertTo-Json -Compress } else { 'null' } }) -join ' | ')
        }
        $left = @(Get-SitOverlayProcs $bin)
        Check 'T5.no-overlay' ($left.Count -eq 0) "$($left.Count) chatq-overlay process(es) from the old exe left running"
        foreach ($p in $left) { try { $p.Kill() } catch {} }
    }
    finally {
        Stop-SitFakes
        Copy-Item -LiteralPath (Get-SitExe) -Destination $bin -Force
    }
}

function Test-T6 {
    if (-not (Get-Command node -ErrorAction SilentlyContinue)) { Hand 'T6' 'needs node on PATH to run the extension code; not run'; return }
    $case = New-SitCase 't6'
    $fake = Start-SitFake $case
    try {
        $x = Invoke-SitExtension $case -ExtraEnv @{ CHATQ_SHOWIT = 'ps' } -Calls 1
        Check 'T6.ran' ($null -ne $x) 'the extension code ran in node'
        if ($x) {
            Check 'T6.log' ($x.Logged -contains 'Show it check: PowerShell (CHATQ_SHOWIT=ps)') ($x.Logged -join ' | ')
            Check 'T6.no-exe' (-not ($x.Spawned -contains 'chatq-overlay.exe') -and ($x.Spawned -join ',') -eq 'powershell.exe') ('execFile saw: ' + ($x.Spawned -join ','))
            $v = @($x.Verdicts)
            Check 'T6.verdict' ($v.Count -eq 1 -and $v[0] -and $v[0].oldProcess -eq 'live') $(if ($v.Count -and $v[0]) { $v[0] | ConvertTo-Json -Compress } else { 'null' })
        }
    }
    finally { Stop-SitFakes }
    Hand 'T6.restart' 'CHATQ_SHOWIT=ps is read from the extension host''s environment: with it set, restart VS Code and click Show it once; the Output channel says "Show it check: PowerShell (CHATQ_SHOWIT=ps)"'
}

# ---- T7 --------------------------------------------------------------------

function Test-T7 {
    if (-not $Real) { Hand 'T7' 'by hand, with -Real: the user clicks Show it on an idle chat open in a VS Code tab; not run'; return }
    $log = Join-Path $Tool 'data\logs\watcher.log'
    if (-not (Test-Path -LiteralPath $log)) { Check 'T7.log' $false "no $log"; return }
    $from = (Get-Item -LiteralPath $log).Length
    Write-Host "T7: in VS Code, open an idle chat in a tab and click Show it (waiting up to $WaitSeconds s for the click; nothing is driven from here)."
    $until = [DateTime]::UtcNow.AddSeconds($WaitSeconds)
    $found = @()
    while ([DateTime]::UtcNow -lt $until) {
        Start-Sleep -Milliseconds 500
        $len = (Get-Item -LiteralPath $log).Length
        if ($len -lt $from) { $from = 0 }
        if ($len -eq $from) { continue }
        $fs = [IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
        try {
            [void]$fs.Seek($from, 'Begin')
            $text = (New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8)).ReadToEnd()
        } finally { $fs.Dispose() }
        $from = $len
        $found += @(($text -split "\r?\n") | Where-Object { $_ -match 'show \(button\) ' })
        # a click is a judge-only check, the tab closed, a check with a grace: two lines
        if ($found.Count -ge 2) { break }
    }
    if (-not $found.Count) { Check 'T7.clicked' $false "no show (button) line in $WaitSeconds s"; return }
    foreach ($l in $found) { Write-Host "  $l" }
    $ms = @($found | ForEach-Object { if ($_ -match ' in (\d+) ms') { [double]$Matches[1] } })
    Check 'T7.clicked' ($found.Count -ge 1 -and @($found | Where-Object { $_ -match '-> ok in ' }).Count -ge 1) ("{0} line(s), in-ms {1}" -f $found.Count, ($ms -join ', '))
    Write-Record ("T7 show (button) checks: in-ms {0}" -f ($ms -join ', '))
    Hand 'T7.tab' 'the tab came back fresh, with no "process exited with code 1"'
    Hand 'T7.native' 'the extension log (Output, Cyberdeck) says "Show it check: native"; watcher.log cannot tell the two engines apart'
    Hand 'T7.time' 'click-to-tab time: by hand, for TESTING.md and the CHANGELOG'
}

# ---- run -------------------------------------------------------------------

function Invoke-SitSteps {
    $want = @($script:SitSteps.Keys | Where-Object { -not $Only -or $Only -contains $_ })
    if (-not $want.Count) { throw "no such step: $($Only -join ', '); -List shows them" }
    if ($want | Where-Object { $_ -in 'T2', 'T3', 'T4', 'T5', 'T6' }) { New-SitTool }
    elseif (-not (Test-Path -LiteralPath $script:SitBox)) { New-Item -ItemType Directory -Force $script:SitBox | Out-Null }
    foreach ($s in $want) {
        Write-Host "---- $s  $($script:SitSteps[$s])"
        try {
            switch ($s) {
                'T1' { Test-T1 }
                'T2' { Test-T2 }
                'T3' { Test-T3 }
                'T4' { Test-T4 }
                'T5' { Test-T5 }
                'T6' { Test-T6 }
                'T7' { Test-T7 }
            }
        }
        catch { Check "$s.error" $false ($_.Exception.Message + ' at ' + ($_.ScriptStackTrace -split "\r?\n")[0]) }
    }
}

try { Invoke-SitSteps }
finally { Stop-SitFakes }

Write-Host ("show-it-native: {0} passed, {1} failed, {2} by hand" -f $script:SitPass, $script:SitFail, $script:SitHand)
exit $script:SitFail
