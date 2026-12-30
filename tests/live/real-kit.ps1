<#
Kit for the "real" live scripts (tests/live/real-<topic>.ps1): dot-sourced, never run on its own.

What it stands in for: the TESTING.md steps that call a real claude, codex,
gh, ntfy.sh/Join, VS Code's code CLI or a marketplace. Every such step gets a
sandboxed, stubbed run here, and its real half sits behind a -Real switch:
without it the script prints  HAND <id> : run with -Real (<what it calls>).

Use, from a scenario script (see tests/live/real-smoke.ps1):

    param([string[]]$Only, [switch]$List, [switch]$Real)
    . (Join-Path $PSScriptRoot 'real-kit.ps1')
    $S = [ordered]@{ 'x.1' = @{ What = 'one line'; Run = { ... } } }
    exit (Invoke-RealScenarios -Name 'real-x' -Scenarios $S -Only $Only -List:$List -Real:$Real)

Kit pieces: Invoke-RealScenarios (runner), Write-RealPass/Fail/Hand and
Assert-RealCheck (the PASS/FAIL/HAND lines), Assert-RealGate (-Real gate),
New-RealSandbox, Use-RealStubs / Restore-RealEnv, Set-RealSeams,
Get-RealSeamPrelude, New-RealChat, Invoke-RealCmd, Invoke-RealPs,
Start-RealFakeNtfy / Set-RealFakeNtfyBody / Stop-RealFakeNtfy,
Get-RealVsCodeCli (only detects; never launches).

Nothing here touches the user's real data/, ~/.claude or the network: every
CHATQ_* and HOME-like variable points into data/live/<script>/<name>, and
every stand-in is the existing one (tests/fake-claude.cmd + fake-agent.ps1,
the ChatqXxxSeam hooks, the CHATQ_NATIVE_SEAMS file). Pure ASCII; runs under
Windows PowerShell 5.1 and pwsh 7.
#>

$script:RealKitDir = $PSScriptRoot
$script:RealRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:RealOn = $false
$script:RealScriptName = 'real'
$script:RealCount = @{ pass = 0; fail = 0; hand = 0 }
$script:RealEnvSaved = $null
$script:RealUtf8 = New-Object System.Text.UTF8Encoding $false

# --- the PASS / FAIL / HAND lines ------------------------------------------

function Write-RealPass([string]$Id, [string]$Detail) { $script:RealCount.pass++; Write-Host "PASS $Id : $Detail" }
function Write-RealFail([string]$Id, [string]$Detail) { $script:RealCount.fail++; Write-Host "FAIL $Id : $Detail" }
function Write-RealHand([string]$Id, [string]$Text) { $script:RealCount.hand++; Write-Host "HAND $Id : $Text" }

function Assert-RealCheck {
    # one check: PASS with $Detail, or FAIL with $Detail; returns $Ok
    param([string]$Id, [bool]$Ok, [string]$Detail)
    if ($Ok) { Write-RealPass $Id $Detail } else { Write-RealFail $Id $Detail }
    return $Ok
}

function Assert-RealGate {
    <#
    The -Real gate. True when the run was started with -Real (the runner's
    switch, or -Real here): the caller then makes the real call. Otherwise it
    prints  HAND <id> : run with -Real (<cmd>)  and returns $false: the caller
    skips the real part. $Cmd names what the real run calls ("claude -p ...").
    #>
    param([string]$Id, [string]$Cmd, [switch]$Real)
    if ($Real -or $script:RealOn) { return $true }
    Write-RealHand $Id "run with -Real ($Cmd)"
    return $false
}

# --- the -Only / -List runner -------------------------------------------------

function Invoke-RealScenarios {
    <#
    $Scenarios: an ordered hashtable, id -> @{ What = one line; Run = scriptblock }.
    A scenario's block takes no arguments and reports through Write-RealPass /
    Write-RealFail / Write-RealHand / Assert-RealCheck / Assert-RealGate; one
    that throws is a FAIL. The environment is put back after each one.
    -List prints ids and what; -Only runs the named ids (none = all).
    Returns the number of FAIL lines: `exit (Invoke-RealScenarios ...)`.
    #>
    param([string]$Name, $Scenarios, [string[]]$Only, [switch]$List, [switch]$Real)
    $script:RealScriptName = $Name
    $script:RealOn = [bool]$Real
    $script:RealCount = @{ pass = 0; fail = 0; hand = 0 }
    if ($List) {
        foreach ($id in $Scenarios.Keys) { Write-Host "$id : $($Scenarios[$id].What)" }
        return 0
    }
    $ids = @($Scenarios.Keys)
    if ($Only -and $Only.Count) {
        $want = @($Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
        foreach ($w in $want) { if ($w -notin $ids) { Write-RealFail $w 'no such scenario (-List shows them)' } }
        $ids = @($ids | Where-Object { $_ -in $want })
    }
    foreach ($id in $ids) {
        try { & $Scenarios[$id].Run }
        catch { Write-RealFail $id ("threw: " + ($_.Exception.Message -replace '\s+', ' ')) }
        finally { Restore-RealEnv }
    }
    Write-Host "pass $($script:RealCount.pass) fail $($script:RealCount.fail) hand $($script:RealCount.hand)"
    return [int]$script:RealCount.fail
}

# --- the sandbox ------------------------------------------------------------------

function New-RealSandbox {
    <#
    A throwaway repo-like root under data/live/<script>/<name>, wiped first:
      Root          the sandbox folder
      Tool          a copy of Chat-Session-Agent-Mk5.ps1 + src/, with chatq-cli.exe
                    and chatqd.exe in its bin/ (rig-exe.ps1) (its data/ follows
                    the script, so the copy gets a data folder of its own)
      Data          Tool\data - the "data folder" of the copy
      ClaudeHome    stand-in ~/.claude (CLAUDE_CONFIG_DIR)
      CodexHome     stand-in CODEX_HOME
      Home          stand-in user profile (USERPROFILE/HOME for children)
      Work          project folders for chats
      Bin           stub executables (code.cmd; the no-such-gh.exe path)
      Capture       where seam captures and spawn records go
      Out           command captures, FAKE_RECORD folders, copied-out logs
      Seams         the CHATQ_NATIVE_SEAMS file's path
    #>
    param([Parameter(Mandatory)][string]$Name, [string]$Script = $script:RealScriptName, [switch]$NoTool)
    $root = Join-Path (Join-Path (Join-Path (Join-Path $script:RealRoot 'data') 'live') $Script) $Name
    $liveRoot = Join-Path (Join-Path $script:RealRoot 'data') 'live'
    if (-not $root.StartsWith($liveRoot, [StringComparison]::OrdinalIgnoreCase)) { throw "sandbox outside data/live: $root" }
    if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force }
    $sb = [pscustomobject]@{
        Name = $Name; Root = $root
        Tool = (Join-Path $root 'tool'); Data = (Join-Path (Join-Path $root 'tool') 'data')
        ClaudeHome = (Join-Path $root 'claude'); CodexHome = (Join-Path $root 'codex')
        Home = (Join-Path $root 'home'); Work = (Join-Path $root 'work'); Bin = (Join-Path $root 'bin')
        Capture = (Join-Path $root 'capture'); Out = (Join-Path $root 'out')
        Seams = (Join-Path $root 'seams.json'); CodeUser = (Join-Path $root 'code-user')
    }
    foreach ($d in $sb.Root, $sb.Tool, $sb.ClaudeHome, $sb.CodexHome, $sb.Home, $sb.Work, $sb.Bin, $sb.Capture, $sb.Out, $sb.CodeUser) {
        $null = New-Item -ItemType Directory -Path $d -Force
    }
    if (-not $NoTool) {
        Copy-Item -LiteralPath (Join-Path $script:RealRoot 'Chat-Session-Agent-Mk5.ps1') -Destination $sb.Tool
        Copy-Item -LiteralPath (Join-Path $script:RealRoot 'src') -Destination $sb.Tool -Recurse
        . (Join-Path $script:RealKitDir 'rig-exe.ps1')
        Copy-RigExe -Repo $script:RealRoot -Tool $sb.Tool
        $null = New-Item -ItemType Directory -Path $sb.Data -Force
    }
    return $sb
}

function Set-RealSeams {
    <#
    Writes the CHATQ_NATIVE_SEAMS file (native/crates/chatqd/src/seams.rs):
    capture + spawn on (launches and alerts are
    recorded under Capture, never started or sent), plus the named extras:
    -NtfyBase (loopback only), -Clock (seconds from now or a stamp),
    -IdleSeconds, -Alive, -ConnectForbidden, -Panic, -Extra (a hashtable of any
    other key). Returns the path.
    #>
    param($Sandbox, [string]$NtfyBase, $Clock, $IdleSeconds, $Alive, [switch]$ConnectForbidden, [switch]$Panic, [hashtable]$Extra, [switch]$NoSpawn)
    $o = [ordered]@{ capture = $Sandbox.Capture; spawn = (-not $NoSpawn) }
    if ($NtfyBase) { $o.ntfyBase = $NtfyBase }
    if ($null -ne $Clock) { $o.clock = $Clock }
    if ($null -ne $IdleSeconds) { $o.idleSeconds = $IdleSeconds }
    if ($null -ne $Alive) { $o.alive = [bool]$Alive }
    if ($ConnectForbidden) { $o.connectForbidden = $true }
    if ($Panic) { $o.panic = $true }
    if ($Extra) { foreach ($k in $Extra.Keys) { $o[$k] = $Extra[$k] } }
    [System.IO.File]::WriteAllText($Sandbox.Seams, ($o | ConvertTo-Json -Depth 6), $script:RealUtf8)
    return $Sandbox.Seams
}

function Use-RealStubs {
    <#
    Points this process (and every child it starts) at the sandbox and at the
    stand-ins. Remembers what it changes; Restore-RealEnv (the runner calls it
    after each scenario) puts every variable back.

    Variables set:
      CLAUDE_CONFIG_DIR, CODEX_HOME, GEMINI_CLI_HOME, CHAT_CODE_USER, USERPROFILE, HOME   the sandbox's
      CHATQ_CLAUDE, CHATQ_CODEX   tests/fake-claude.cmd (-> fake-agent.ps1; FAKE_* steer it)
      CHATQ_GH                    a path that does not exist (no gh login is ever reached)
      CHATQ_CODE                  the sandbox's bin\code.cmd: records its arguments in
                                  bin\code-calls.txt and exits 0 (no VS Code is started)
      CHATQ_NATIVE_SEAMS          the sandbox's seams.json (Set-RealSeams)
      CHATQ_WATCHER=1             a load starts no watcher
      CHATQ_ALLPARTS=1            all 25 parts load
      CHATQ_NOFRONT, CHATQ_NOTRAY, CHATQ_CLOAK = 1   nothing comes to the front
    Variables removed: FAKE_*, CHATQ_CHATQD, CHATQ_ENGINE, CHATQ_RUST_HOST,
    CHATQ_OVERLAY, CHATQ_ROLE, CHATQ_EDITOR, CHATQ_CLIP_OUT.
    #>
    param($Sandbox)
    if (-not $script:RealEnvSaved) { $script:RealEnvSaved = @{} }
    $set = {
        param([string]$Name, $Value)
        if (-not $script:RealEnvSaved.ContainsKey($Name)) { $script:RealEnvSaved[$Name] = [Environment]::GetEnvironmentVariable($Name, 'Process') }
        [Environment]::SetEnvironmentVariable($Name, $Value, 'Process')
    }
    $code = Join-Path $Sandbox.Bin 'code.cmd'
    $calls = Join-Path $Sandbox.Bin 'code-calls.txt'
    [System.IO.File]::WriteAllText($code, "@echo off`r`necho %* >> `"$calls`"`r`nexit /b 0`r`n", [System.Text.Encoding]::ASCII)
    if (-not (Test-Path -LiteralPath $Sandbox.Seams)) { $null = Set-RealSeams $Sandbox }
    $fake = Join-Path (Join-Path $script:RealRoot 'tests') 'fake-claude.cmd'
    & $set 'CLAUDE_CONFIG_DIR' $Sandbox.ClaudeHome
    & $set 'CODEX_HOME' $Sandbox.CodexHome
    & $set 'GEMINI_CLI_HOME' (Join-Path $Sandbox.Home 'gemini-cli')
    & $set 'CHAT_CODE_USER' $Sandbox.CodeUser
    & $set 'USERPROFILE' $Sandbox.Home
    & $set 'HOME' $Sandbox.Home
    & $set 'CHATQ_CLAUDE' $fake
    & $set 'CHATQ_CODEX' $fake
    & $set 'CHATQ_GH' (Join-Path $Sandbox.Bin 'no-such-gh.exe')
    & $set 'CHATQ_CODE' $code
    & $set 'CHATQ_NATIVE_SEAMS' $Sandbox.Seams
    foreach ($n in 'CHATQ_WATCHER', 'CHATQ_ALLPARTS', 'CHATQ_NOFRONT', 'CHATQ_NOTRAY', 'CHATQ_CLOAK') { & $set $n '1' }
    $drop = @('CHATQ_CHATQD', 'CHATQ_ENGINE', 'CHATQ_RUST_HOST', 'CHATQ_OVERLAY', 'CHATQ_ROLE', 'CHATQ_EDITOR', 'CHATQ_CLIP_OUT')
    $drop += @([Environment]::GetEnvironmentVariables('Process').Keys | Where-Object { $_ -like 'FAKE_*' })
    foreach ($n in $drop) { & $set $n $null }
}

function Restore-RealEnv {
    if (-not $script:RealEnvSaved) { return }
    foreach ($k in @($script:RealEnvSaved.Keys)) { [Environment]::SetEnvironmentVariable($k, $script:RealEnvSaved[$k], 'Process') }
    $script:RealEnvSaved = $null
}

function Get-RealSeamPrelude {
    <#
    PowerShell text that sets the in-process seams, for a child that loads the
    sandbox's copy of the tool (Invoke-RealPs puts it after the load): toast,
    ntfy, Join, down-topic and live alerts are written to Capture\seams.log as
    one line each (kind<TAB>json) and never sent; the idle clock reads 99999 s.
    The seams (every ChatqXxxSeam in src/, what each stands in for) are listed in
    this kit's kitApi notes; these five plus idle are the ones a run reaches
    without being asked.
    #>
    param($Sandbox)
    $log = $Sandbox.Capture.Replace("'", "''") + '\seams.log'
    return @"
`$script:RealSeamLog = '$log'
function Add-RealSeamLine([string]`$Kind, `$Rec) { [System.IO.File]::AppendAllText(`$script:RealSeamLog, (`$Kind + [char]9 + (`$Rec | ConvertTo-Json -Compress -Depth 6) + [Environment]::NewLine)) }
`$script:ChatqToastSeam = { param(`$Title, `$Text) Add-RealSeamLine 'toast' ([ordered]@{ title = `$Title; text = `$Text }) }
`$script:ChatqNtfySeam = { param(`$server, `$body, `$headers) Add-RealSeamLine 'ntfy' ([ordered]@{ server = `$server; body = `$body }) }
`$script:ChatqJoinSeam = { param(`$url) Add-RealSeamLine 'join' ([ordered]@{ url = `$url }); `$null }
`$script:ChatqDownSeam = { param(`$Method, `$Url, `$Headers, `$Body) Add-RealSeamLine 'down' ([ordered]@{ method = `$Method; url = `$Url; body = `$Body }); `$null }
`$script:ChatqLiveSendSeam = { param(`$o) Add-RealSeamLine 'live' ([ordered]@{ alert = `$o }) }
`$script:ChatqIdleSeam = 99999
"@
}

# --- a stand-in chat -----------------------------------------------------------

function Get-RealSlug([string]$Path) { $Path.TrimEnd('\', '/') -replace '[^A-Za-z0-9]', '-' }

function New-RealChat {
    <#
    One Claude transcript in the sandbox's ClaudeHome, as Claude Code writes it
    (a prompt and a reply per entry in $Prompts, then the title record), so the
    PowerShell path can resolve and resume it. Returns @{ Path; Id; Cwd; Title }.
    #>
    param($Sandbox, [string]$Id = [guid]::NewGuid().ToString(), [string]$Title = 'Sandbox chat', [string]$Cwd, [string[]]$Prompts = @('hello'), [double]$HoursAgo = 1, [string]$Mode = 'auto')
    if (-not $Cwd) { $Cwd = Join-Path $Sandbox.Work 'projA' }
    $null = New-Item -ItemType Directory -Path $Cwd -Force
    $dir = Join-Path (Join-Path $Sandbox.ClaudeHome 'projects') (Get-RealSlug $Cwd)
    $null = New-Item -ItemType Directory -Path $dir -Force
    $path = Join-Path $dir "$Id.jsonl"
    $t = (Get-Date).ToUniversalTime().AddHours(-$HoursAgo)
    $sbuf = New-Object System.Text.StringBuilder
    $k = 0
    foreach ($p in $Prompts) {
        $k++
        $ts = $t.AddMinutes(-10 + $k).ToString('o')
        $u = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = $p }
            uuid = [guid]::NewGuid().ToString(); timestamp = $ts; permissionMode = $Mode; cwd = $Cwd; sessionId = $Id }
        [void]$sbuf.AppendLine(($u | ConvertTo-Json -Compress -Depth 6))
        $a = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = $ts; cwd = $Cwd; sessionId = $Id
            message = [ordered]@{ model = 'claude-opus-5'; id = 'msg_1'; type = 'message'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = "reply $k" }); stop_reason = 'end_turn' } }
        [void]$sbuf.AppendLine(($a | ConvertTo-Json -Compress -Depth 8))
    }
    [void]$sbuf.AppendLine(([ordered]@{ type = 'ai-title'; aiTitle = $Title; sessionId = $Id } | ConvertTo-Json -Compress))
    [System.IO.File]::WriteAllText($path, $sbuf.ToString(), $script:RealUtf8)
    (Get-Item -LiteralPath $path).LastWriteTime = $t.ToLocalTime()
    return [pscustomobject]@{ Path = $path; Id = $Id; Cwd = $Cwd; Title = $Title }
}

# --- running a command ------------------------------------------------------------

function ConvertTo-RealArgLine {
    # the MSVCRT quoting a child's command line needs: spaces and quotes
    param([string[]]$Arguments)
    $parts = foreach ($a in $Arguments) {
        if ($null -eq $a) { continue }
        if ($a -ne '' -and $a -notmatch '[\s"]') { $a; continue }
        '"' + (($a -replace '(\\*)"', '$1$1\"') -replace '(\\+)$', '$1$1') + '"'
    }
    return ($parts -join ' ')
}

function Invoke-RealCmd {
    <#
    Runs $File with $Arguments, waits at most $TimeoutSec (then kills that
    process tree - only the one it started), and writes
    <Sandbox.Out>\<Name>.stdout / .stderr / .exit. Returns
    @{ Exit; Out; Err; TimedOut; Ms; Dir }. -Env sets variables for the child
    only (a $null value removes one); -InputText is sent on stdin, which is then
    closed; -WorkDir is its cwd. Nothing here is gated: put Assert-RealGate
    before a call that is the real thing.
    #>
    param($Sandbox, [string]$Name, [Parameter(Mandatory)][string]$File, [string[]]$Arguments = @(), [int]$TimeoutSec = 60,
        [hashtable]$Env, [string]$InputText, [string]$WorkDir)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $File
    $psi.Arguments = ConvertTo-RealArgLine $Arguments
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardInput = $true
    $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $psi.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    if ($WorkDir) { $psi.WorkingDirectory = $WorkDir }
    if ($Env) {
        foreach ($k in $Env.Keys) {
            if ($null -eq $Env[$k]) { [void]$psi.EnvironmentVariables.Remove($k) } else { $psi.EnvironmentVariables[$k] = [string]$Env[$k] }
        }
    }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $p = New-Object System.Diagnostics.Process
    $p.StartInfo = $psi
    $timedOut = $false
    $out = ''; $err = ''; $code = -1
    try {
        [void]$p.Start()
        $tOut = $p.StandardOutput.ReadToEndAsync()
        $tErr = $p.StandardError.ReadToEndAsync()
        if ($InputText) { $b = $script:RealUtf8.GetBytes($InputText); $p.StandardInput.BaseStream.Write($b, 0, $b.Length); $p.StandardInput.BaseStream.Flush() }
        $p.StandardInput.Close()
        if (-not $p.WaitForExit($TimeoutSec * 1000)) {
            $timedOut = $true
            & taskkill.exe /T /F /PID $p.Id 2>&1 | Out-Null
            [void]$p.WaitForExit(5000)
        }
        else { $p.WaitForExit() }
        [void]$tOut.Wait(5000); [void]$tErr.Wait(5000)
        if ($tOut.IsCompleted) { $out = $tOut.Result }
        if ($tErr.IsCompleted) { $err = $tErr.Result }
        $code = if ($timedOut) { -1 } else { $p.ExitCode }
    }
    finally {
        if (-not $p.HasExited) { try { & taskkill.exe /T /F /PID $p.Id 2>&1 | Out-Null } catch {} }
        $p.Dispose()
    }
    $sw.Stop()
    if ($Sandbox -and $Name) {
        $null = New-Item -ItemType Directory -Path $Sandbox.Out -Force
        $base = Join-Path $Sandbox.Out $Name
        [System.IO.File]::WriteAllText("$base.stdout", $out, $script:RealUtf8)
        [System.IO.File]::WriteAllText("$base.stderr", $err, $script:RealUtf8)
        [System.IO.File]::WriteAllText("$base.exit", "$code`r`n", $script:RealUtf8)
    }
    return [pscustomobject]@{ Exit = $code; Out = $out; Err = $err; TimedOut = $timedOut; Ms = [int]$sw.ElapsedMilliseconds; Dir = $Sandbox.Out }
}

function Invoke-RealPs {
    <#
    Runs PowerShell $Command in a child that has loaded the sandbox's copy of
    the tool (so chatq, chatrm, ... exist and its data/ is the
    sandbox's), with the in-process seams of Get-RealSeamPrelude set (-NoSeams
    leaves them out). The command is written to <Out>\<Name>.ps1 and run with -File;
    -Pwsh uses pwsh 7 instead of Windows PowerShell 5.1. $Env: child-only variables
    (FAKE_RECORD, FAKE_SCENARIO ...). The child runs under ErrorActionPreference
    Stop. Returns what Invoke-RealCmd does.
    #>
    param($Sandbox, [string]$Name, [Parameter(Mandatory)][string]$Command, [int]$TimeoutSec = 120, [hashtable]$Env, [switch]$Pwsh, [switch]$NoSeams)
    $exe = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    if ($Pwsh) {
        $c = Get-Command pwsh -CommandType Application -EA SilentlyContinue | Select-Object -First 1
        if (-not $c) { throw 'pwsh not found' }
        $exe = $c.Source
    }
    $tool = (Join-Path $Sandbox.Tool 'Chat-Session-Agent-Mk5.ps1').Replace("'", "''")
    $seams = if ($NoSeams) { '' } else { Get-RealSeamPrelude $Sandbox }
    $text = "`$ErrorActionPreference = 'Stop'`r`n. '$tool'`r`n$seams`r`n$Command`r`n"
    $null = New-Item -ItemType Directory -Path $Sandbox.Out -Force
    $f = Join-Path $Sandbox.Out "$Name.ps1"
    # a BOM: 5.1 reads a BOM-less file in the ANSI code page
    [System.IO.File]::WriteAllText($f, $text, (New-Object System.Text.UTF8Encoding $true))
    return (Invoke-RealCmd -Sandbox $Sandbox -Name $Name -File $exe -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $f) -TimeoutSec $TimeoutSec -Env $Env)
}

# --- a fake ntfy on loopback ----------------------------------------------------------

function Start-RealFakeNtfy {
    <#
    A loopback HTTP server standing in for ntfy.sh / a reply server / Join's API
    (as tests/sections/native.ps1 Start-NvFakeNtfy and chatqd's tests/watch.rs
    fake_ntfy do). Every GET is answered 200 with $Body (NDJSON, one message per
    line; change it later with Set-RealFakeNtfyBody); every POST/PUT is recorded
    and answered 200 {}. Returns @{ Base; Port; Requests; Seen; State; Listener;
    Rs } - Base is http://127.0.0.1:<port>, the value for the ntfyBase seam
    (Set-RealSeams -NtfyBase) or the config's reply server. Requests holds
    @{ Line; Method; Path; Headers; Body } per request in order; Seen the
    request lines alone. Stop it with Stop-RealFakeNtfy.
    #>
    param([string]$Body = '')
    $l = New-Object System.Net.Sockets.TcpListener ([System.Net.IPAddress]::Loopback), 0
    $l.Start()
    $state = [hashtable]::Synchronized(@{ Body = $Body })
    $reqs = [System.Collections.ArrayList]::Synchronized((New-Object System.Collections.ArrayList))
    $seen = [System.Collections.ArrayList]::Synchronized((New-Object System.Collections.ArrayList))
    $rs = [powershell]::Create()
    $null = $rs.AddScript({
            param($L, $State, $Reqs, $Seen)
            $utf8 = New-Object System.Text.UTF8Encoding $false
            while ($true) {
                try { $c = $L.AcceptTcpClient() } catch { return }
                try {
                    $s = $c.GetStream()
                    $head = New-Object System.Text.StringBuilder
                    while (-not $head.ToString().EndsWith("`r`n`r`n")) { $x = $s.ReadByte(); if ($x -lt 0) { break }; $null = $head.Append([char]$x) }
                    $lines = $head.ToString() -split "`r`n"
                    $first = $lines[0]
                    $len = 0
                    foreach ($h in $lines) { if ($h -match '^(?i)content-length:\s*(\d+)') { $len = [int]$Matches[1] } }
                    $bodyBytes = New-Object byte[] $len
                    $got = 0
                    while ($got -lt $len) { $n = $s.Read($bodyBytes, $got, $len - $got); if ($n -le 0) { break }; $got += $n }
                    $parts = $first -split ' '
                    $null = $Seen.Add($first)
                    $null = $Reqs.Add([pscustomobject]@{ Line = $first; Method = $parts[0]; Path = $parts[1]
                            Headers = (($lines | Select-Object -Skip 1) -join "`n").Trim(); Body = $utf8.GetString($bodyBytes, 0, $got) })
                    if ($parts[0] -eq 'GET') { $ct = 'application/x-ndjson'; $text = [string]$State.Body } else { $ct = 'application/json'; $text = '{}' }
                    $b = $utf8.GetBytes($text)
                    $h = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: $ct`r`nContent-Length: $($b.Length)`r`nConnection: close`r`n`r`n")
                    $s.Write($h, 0, $h.Length); $s.Write($b, 0, $b.Length); $s.Flush()
                }
                catch { }
                finally { $c.Close() }
            }
        }).AddArgument($l).AddArgument($state).AddArgument($reqs).AddArgument($seen)
    $null = $rs.BeginInvoke()
    $port = ([System.Net.IPEndPoint]$l.LocalEndpoint).Port
    return [pscustomobject]@{ Base = "http://127.0.0.1:$port"; Port = $port; Requests = $reqs; Seen = $seen; State = $state; Listener = $l; Rs = $rs }
}

function Set-RealFakeNtfyBody { param($Server, [string]$Body) $Server.State.Body = $Body }

function Stop-RealFakeNtfy {
    param($Server)
    if (-not $Server) { return }
    try { $Server.Listener.Stop() } catch {}
    try { $Server.Rs.Stop() } catch {}
    try { $Server.Rs.Dispose() } catch {}
}

# --- VS Code's code CLI: found, never launched ---------------------------------------------

function Get-RealVsCodeCli {
    <#
    Where VS Code's code CLI is: the bin\code.cmd beside a running Code.exe, code on PATH, then the
    user and system install places. Only detects: it starts nothing and runs no
    code --version. Returns @{ Found; Path; From; Version; Running } - Version
    from the install's resources\app\package.json when readable, Running the
    count of running Code processes seen.
    #>
    $r = [pscustomobject]@{ Found = $false; Path = $null; From = $null; Version = $null; Running = 0 }
    $procs = @(Get-Process -Name 'Code', 'Code - Insiders' -EA SilentlyContinue)
    $r.Running = $procs.Count
    $cand = New-Object System.Collections.ArrayList
    foreach ($pr in $procs) {
        $exe = try { $pr.Path } catch { $null }
        if (-not $exe) { continue }
        foreach ($n in 'code.cmd', 'code-insiders.cmd') { [void]$cand.Add(@((Join-Path (Join-Path (Split-Path $exe -Parent) 'bin') $n), 'running')) }
    }
    $c = Get-Command code -CommandType Application -EA SilentlyContinue | Select-Object -First 1
    if ($c) { [void]$cand.Add(@($c.Source, 'PATH')) }
    if ($env:LOCALAPPDATA) { [void]$cand.Add(@((Join-Path $env:LOCALAPPDATA 'Programs\Microsoft VS Code\bin\code.cmd'), 'user install')) }
    if ($env:ProgramFiles) { [void]$cand.Add(@((Join-Path $env:ProgramFiles 'Microsoft VS Code\bin\code.cmd'), 'system install')) }
    foreach ($x in $cand) {
        if (-not (Test-Path -LiteralPath $x[0])) { continue }
        $r.Found = $true; $r.Path = $x[0]; $r.From = $x[1]
        $pkg = Join-Path (Split-Path (Split-Path $x[0] -Parent) -Parent) 'resources\app\package.json'
        if (Test-Path -LiteralPath $pkg) {
            try { $r.Version = [string](Get-Content -LiteralPath $pkg -Raw -Encoding UTF8 | ConvertFrom-Json).version } catch {}
        }
        break
    }
    return $r
}
