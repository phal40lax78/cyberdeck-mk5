<#
Live scenarios for the console's compose, attach and send checks of
docs/testing-by-hand.md "Console" (the Slint console: a new chat's Send and
the watcher, a project's +, the job's box and buttons, drops and pastes, drafts, the
Korean text, the Tab ring, the Cancel of a held run). They stand in for parts
of S26 items 2 to 7, 9, 10, 12, 14 and 15 and S33 item 29 there, and of the
checks with no number.

What runs for real: the native console (chatq-overlay.exe --console), cloaked,
never in front, on a sandbox data folder, driven by CHATQ_CONSOLE_DRIVE
(native/overlay/src/console/drive.rs), which sends and acts in its own
process; the real watcher (chatqd watch, the sandbox's copy of chatqd.exe (rig-exe.ps1),
over a copy of the tool in the sandbox) running the queued jobs against the
stand-in agent tests/fake-claude.cmd. No real claude, codex, gh, VS Code, ntfy or Join,
no network: the stand-ins are CHATQ_CLAUDE / CHATQ_CODEX, CHATQ_GH, CHATQ_CODE
in the child PowerShells the ChatqXxxSeam hooks, in chatqd CHATQ_NATIVE_SEAMS
(alerts recorded, connects refused), and the console's Open and Watch seams.

  powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\console-compose.ps1 [-Only console-send.1,...] [-List] [-Exe <chatq-overlay.exe>]

Without -Exe the kit builds native\overlay\target\live when the exe is older
than the sources. Artifacts: data\live\console-compose\<box>\ (the console's
data folder is <box>\data). Only the processes it started are stopped.

The clipboard: nothing here touches the real Windows clipboard. The Ctrl+V
steps use the console's own seam (clip <file> in console/drive.rs, the JSON
console/clip.rs documents), which builds the same Clip through the same order
as the real read. The real clipboard read itself, and text landing in a box
from it (the seam holds no text), stay by hand.

Typing as WM_CHAR posted to the cloaked console window does not reach its boxes
(a window that is never focused takes no keys), so the drive types for it:
`focus <box>`, `type <text>` (a key per character into the box that has the
keys, through Slint's own dispatch_event, `edited` called as a real key calls
it) and the edit keys `key backspace|delete|left|right|home|end|ctrl+a|ctrl+z|
ctrl+y` (native/overlay/src/console/drive.rs). console-compose-keys.1,
console-compose-keys.2, console-ime.1 and console-compose.4 use them. A
Hangul syllable arrives whole, as an IME's finished one does.

The console writes to no existing chat (that is the card's): a job for one is
made by the sandbox's own engine (New-CcShellJob), as the card's send makes it,
and the console shows it.

What stays by hand (each scenario prints a HAND line): a real Explorer or
Snipping Tool drag and copy (OLE), what Excel itself puts on the clipboard, the
real Korean IME (composition, candidate window, a Ctrl+Enter mid-syllable),
Ctrl+C and Ctrl+X in a box (Slint would write the real clipboard, so the drive
has no such key), a real VS Code window and its reload offer, a real claude, the real folder dialog, and how smooth typing
feels. Pure ASCII; runs under Windows PowerShell 5.1 and pwsh 7.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
. (Join-Path $PSScriptRoot 'console-kit.ps1')

$script:CcPs51 = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$script:CcFakeAgent = Join-Path $script:ConsoleRoot 'tests\fake-agent.ps1'

# --- the box: the console's data folder inside a copy of the tool, so the
# child PowerShells and the watcher find the same data folder the console has
function New-CcBox([string]$Box) {
    $cs = New-ConsoleSandbox $Box
    Copy-Item -LiteralPath (Join-Path $script:ConsoleRoot 'Chat-Session-Agent-Mk5.ps1') -Destination $cs.Base
    Copy-Item -LiteralPath (Join-Path $script:ConsoleRoot 'src') -Destination $cs.Base -Recurse
    . (Join-Path $PSScriptRoot 'rig-exe.ps1')
    Copy-RigExe -Repo $script:ConsoleRoot -Tool $cs.Base
    foreach ($d in 'work', 'out', 'rec', 'bin', 'code-user') { $null = New-Item -ItemType Directory -Force (Join-Path $cs.Base $d) }
    $bin = Join-Path $cs.Base 'bin'
    # code.cmd: records its arguments, starts nothing
    [IO.File]::WriteAllText((Join-Path $bin 'code.cmd'), ("@echo off`r`necho %* >> `"" + (Join-Path $bin 'code-calls.txt') + "`"`r`nexit /b 0`r`n"), [Text.Encoding]::ASCII)
    # agent.cmd: tests\fake-claude.cmd, and a line per call in bin\agent-calls.txt
    [IO.File]::WriteAllText((Join-Path $bin 'agent.cmd'), ("@echo off`r`nset `"FAKE_ARGV=%*`"`r`necho %* >> `"" + (Join-Path $bin 'agent-calls.txt') + "`"`r`npowershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$script:CcFakeAgent`"`r`n"), [Text.Encoding]::ASCII)
    $cs.Header = @{ watcher = 'running' }
    $cs
}
function Get-CcDir([string]$Name) { Join-Path $script:CS.Base $Name }

# the environment the console and the children run in: the stand-in agent, gh and code, no watcher started by a load
function Get-CcEnv([hashtable]$More = @{}) {
    $cs = $script:CS
    $agent = Join-Path $cs.Base 'bin\agent.cmd'
    $e = @{
        CHATQ_CLAUDE = $agent; CHATQ_CODEX = $agent
        CHATQ_GH = (Join-Path $cs.Base 'bin\no-such-gh.exe'); CHATQ_CODE = (Join-Path $cs.Base 'bin\code.cmd')
        CHAT_CODE_USER = (Join-Path $cs.Base 'code-user'); HOME = $cs.Home
        CHATQ_WATCHER = '1'; CHATQ_ALLPARTS = '1'
    }
    foreach ($n in 'CHATQ_CHATQD', 'CHATQ_ENGINE', 'CHATQ_RUST_HOST', 'CHATQ_OVERLAY', 'CHATQ_ROLE', 'CHATQ_EDITOR', 'CHATQ_CLIP_OUT', 'CHATQ_NATIVE_SEAMS') { $e[$n] = $null }
    foreach ($k in [Environment]::GetEnvironmentVariables('Process').Keys) { if ([string]$k -like 'FAKE_*') { $e[[string]$k] = $null } }
    foreach ($k in $More.Keys) { $e[$k] = $More[$k] }
    $e
}
function Start-CcConsole([hashtable]$More = @{}, [string]$Open = 'show', [switch]$KeepDraft) {
    $p = Start-ConsoleProc -Open $Open -Extra (Get-CcEnv $More) -KeepDraft:$KeepDraft
    $null = Wait-ConsoleUi $p
    $p
}
# the window's close only asks the panel now (console-back): the script says back, as the panel would
function Close-CcConsole($P) {
    Close-ConsoleWindow $P
    $null = Wait-ConsoleFor { $P.HasExited -or (Get-ConsoleVerbs 'console-back') } 4000
    if (-not $P.HasExited) { Send-ConsoleLine $P 'back' }
}

# --- a chat: its transcript where Claude Code keeps it (a folder named for its cwd), the index row, the snapshot row
function New-CcChat([string]$Title = 'a chat', [string]$Cwd = '', [string]$Id = '') {
    if (-not $Id) { $Id = [guid]::NewGuid().ToString() }
    if (-not $Cwd) { $Cwd = Join-Path (Get-CcDir 'work') 'projA' }
    $null = New-Item -ItemType Directory -Force $Cwd
    $dir = Join-Path $script:CS.Data ('claude\projects\' + ($Cwd.TrimEnd('\', '/') -replace '[^A-Za-z0-9]', '-'))
    $null = New-Item -ItemType Directory -Force $dir
    $t = (Get-Date).ToUniversalTime().AddHours(-3)
    $u = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = 'first prompt' }
        uuid = [guid]::NewGuid().ToString(); timestamp = $t.ToString('o'); permissionMode = 'default'; cwd = $Cwd; sessionId = $Id }
    $a = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = $t.AddMinutes(1).ToString('o'); cwd = $Cwd; sessionId = $Id
        message = [ordered]@{ model = 'claude-opus-5'; id = 'msg_1'; type = 'message'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'reply 1' }); stop_reason = 'end_turn' } }
    $ti = [ordered]@{ type = 'ai-title'; aiTitle = $Title; sessionId = $Id }
    $text = ((ConvertTo-Json $u -Compress -Depth 6), (ConvertTo-Json $a -Compress -Depth 8), (ConvertTo-Json $ti -Compress)) -join "`n"
    $path = Join-Path $dir "$Id.jsonl"
    Write-ConsoleUtf8 $path ($text + "`n")
    (Get-Item -LiteralPath $path).LastWriteTime = $t.ToLocalTime()
    $row = [ordered]@{
        key = "s:$Id"; kind = 'session'; status = 'idle'; provider = 'claude'; sessionId = $Id; title = $Title; project = 'live'; stateText = 'idle'
        since = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - 60000; cwd = $Cwd; where = 'here'
    }
    $script:CS.Rows.Add($row)
    [pscustomobject]@{ Id = $Id; Key = $row.key; Title = $Title; Path = $path; Cwd = $Cwd; Row = $row }
}
# chat-index.csv with the real transcript paths (what a native send reads the chat from)
function Write-CcIndex($Chats) {
    $rows = foreach ($c in @($Chats)) {
        [pscustomobject][ordered]@{
            Provider = 'claude'; Path = $c.Path; Size = 10; Mtime = 1; Id = $c.Id; Title = $c.Title; Titled = 'False'; Group = 'live'
            Cwd = $c.Cwd; NoCwd = 'False'; Hidden = 'False'; When = ([datetime]::UtcNow.AddHours(-3).ToString('o')); First = ''; Last = ''
        }
    }
    $f = Join-Path $script:CS.Data 'chat-index.csv'
    if ($PSVersionTable.PSVersion.Major -ge 6) { $rows | Export-Csv -LiteralPath $f -Encoding UTF8 } else { $rows | Export-Csv -LiteralPath $f -NoTypeInformation -Encoding UTF8 }
    (Get-Item -LiteralPath $f).LastWriteTime = [datetime]::Now
}
function Wait-CcIndex([int]$N = 1) { Wait-ConsoleFor { (Get-ConsoleText 'index') -match "^read $N chats" } 10000 }

# --- the job store, read from disk
function Get-CcJobs {
    $q = Join-Path $script:CS.Data 'queue'
    @(Get-ChildItem -LiteralPath $q -Filter '*.json' -File -ErrorAction SilentlyContinue | Sort-Object Name | ForEach-Object {
            try { [IO.File]::ReadAllText($_.FullName) | ConvertFrom-Json } catch { }
        } | Where-Object { $_ -and $_.PSObject.Properties['id'] })
}
function Get-CcJob([string]$Id) { Get-CcJobs | Where-Object { $_.id -eq $Id } | Select-Object -First 1 }
function Get-CcPrompt($Job) {
    $f = Join-Path $script:CS.Data ('queue\' + $Job.promptFile)
    if ([IO.File]::Exists($f)) { [IO.File]::ReadAllText($f) } else { '' }
}
# a file another process is appending to
function Read-CcFile([string]$Path) {
    if (-not [IO.File]::Exists($Path)) { return '' }
    for ($i = 0; $i -lt 20; $i++) {
        try {
            $s = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite, Delete')
            try { return ([IO.StreamReader]::new($s, [Text.Encoding]::UTF8)).ReadToEnd() } finally { $s.Dispose() }
        }
        catch [IO.IOException] { Start-Sleep -Milliseconds 50 }
    }
    ''
}
function Get-CcSeam { @((Read-CcFile $script:CS.WatchSeam) -split "`r?`n" | Where-Object { $_ -match '^(poke|now) alive=' }) }
function Get-CcAgentCalls { @((Read-CcFile (Join-Path $script:CS.Base 'bin\agent-calls.txt')) -split "`r?`n" | Where-Object { $_ }) }

# --- a child PowerShell that has loaded the sandbox's copy of the tool, with the in-process seams set
$script:CcPrelude = @'
$script:ChatqToastSeam = { param($Title, $Text) }
$script:ChatqNtfySeam = { param($server, $body, $headers) }
$script:ChatqJoinSeam = { param($url) $null }
$script:ChatqDownSeam = { param($Method, $Url, $Headers, $Body) $null }
$script:ChatqLiveSendSeam = { param($o) }
$script:ChatqIdleSeam = 99999
'@
function Start-CcPs([string]$Name, [string]$Command, [hashtable]$More = @{}) {
    $cs = $script:CS
    $tool = (Join-Path $cs.Base 'Chat-Session-Agent-Mk5.ps1').Replace("'", "''")
    $f = Join-Path $cs.Base "out\$Name.ps1"
    $text = "`$ErrorActionPreference = 'Stop'`r`n. '$tool'`r`n$script:CcPrelude`r`n$Command`r`n"
    [IO.File]::WriteAllText($f, $text, [Text.UTF8Encoding]::new($true))
    Start-CcProc $script:CcPs51 ('-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "{0}"' -f $f) $More
}
function Start-CcProc([string]$Exe, [string]$Line, [hashtable]$More = @{}) {
    $cs = $script:CS
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe, $Line)
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardInput = $true
    $psi.WorkingDirectory = $cs.Base
    foreach ($k in 'CHATQ_NOFRONT', 'CHATQ_NOTRAY', 'CHATQ_CLOAK') { $psi.Environment[$k] = '1' }
    $psi.Environment['CLAUDE_CONFIG_DIR'] = Join-Path $cs.Data 'claude'
    $psi.Environment['CODEX_HOME'] = Join-Path $cs.Data 'codex'
    $psi.Environment['GEMINI_CLI_HOME'] = Join-Path $cs.Data 'gemini-cli'
    $psi.Environment['USERPROFILE'] = $cs.Home
    $env0 = Get-CcEnv $More
    foreach ($k in $env0.Keys) { if ($null -eq $env0[$k]) { $null = $psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$env0[$k] } }
    $p = [Diagnostics.Process]::Start($psi)
    $script:ConsoleStarted.Add($p)
    $p.StandardInput.Close()
    $p | Add-Member -NotePropertyName OutTask -NotePropertyValue $p.StandardOutput.ReadToEndAsync()
    $p | Add-Member -NotePropertyName ErrTask -NotePropertyValue $p.StandardError.ReadToEndAsync()
    $p
}
function Get-CcPsOut($P) {
    $null = $P.WaitForExit(5000)
    $o = if ($P.OutTask.Wait(3000)) { $P.OutTask.Result } else { '' }
    $e = if ($P.ErrTask.Wait(3000)) { $P.ErrTask.Result } else { '' }
    ($o + ' ' + $e) -replace '\s+', ' '
}
function Invoke-CcPs([string]$Name, [string]$Command, [hashtable]$More = @{}, [int]$TimeoutSec = 120) {
    $p = Start-CcPs $Name $Command $More
    if (-not $p.WaitForExit($TimeoutSec * 1000)) { try { $p.Kill() } catch { } }
    Get-CcPsOut $p
}
# the real watcher, with the arguments a launch gives it
function Start-CcWatcher([hashtable]$More = @{}, [hashtable]$ExtraSeams = @{}) {
    $base = $script:CS.Base
    $exe = Join-Path $base 'bin\current\x86_64-pc-windows-msvc\chatqd.exe'   # New-CcBox's copy
    if (-not [IO.File]::Exists($exe)) { throw "no $exe" }
    $seams = Join-Path $base 'out\seams.json'
    $all = @{ capture = (Join-Path $base 'out\alerts'); idleSeconds = 99999; connectForbidden = $true }
    foreach ($k in $ExtraSeams.Keys) { $all[$k] = $ExtraSeams[$k] }
    Write-ConsoleUtf8 $seams (ConvertTo-Json $all)
    $env1 = @{ CHATQ_NATIVE_SEAMS = $seams }
    foreach ($k in $More.Keys) { $env1[$k] = $More[$k] }
    Start-CcProc $exe ('watch --root "{0}" --script "{1}" --ps "{2}"' -f $base, (Join-Path $base 'Chat-Session-Agent-Mk5.ps1'), $script:CcPs51) $env1
}
# the watcher until it finds the queue empty (or $TimeoutSec); its log, for a failed check to show
function Invoke-CcWatcher([hashtable]$More = @{}, [int]$TimeoutSec = 300) {
    $p = Start-CcWatcher $More
    if (-not $p.WaitForExit($TimeoutSec * 1000)) { try { $p.Kill() } catch { } }
    (Get-CcPsOut $p) + ' ' + ((Get-CcWatchLog) -replace '\s+', ' ')
}
function Get-CcWatchLog { Read-CcFile (Join-Path $script:CS.Data 'logs\watcher.log') }
function Get-CcArgv([string]$Rec) { Read-CcFile (Join-Path $Rec 'argv.txt') }
function Get-CcStdin([string]$Rec) { Read-CcFile (Join-Path $Rec 'stdin.bin') }

# --- scenarios ---------------------------------------------------------------

Add-ConsoleScenario 'console-compose-send.1' 'a native Send starts a new chat and asks the watcher, a real watcher loop runs it on the stand-in agent, the console shows it done' {
    $id = 'console-compose-send.1'
    $null = New-CcBox 'send4'
    $chat = New-CcChat -Title 'an older chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $rec = Get-CcDir 'rec'
    $p = Start-CcConsole @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' }
    $null = Wait-CcIndex 1
    Send-ConsoleDrive ('send ' + (ConvertTo-Json ([ordered]@{ cwd = $chat.Cwd; prompt = 'hello from the console'; when = 'turn' }) -Compress))
    $null = Wait-ConsoleFor { (Get-ConsoleText 'send') -like 'native*' } 8000
    $jobs = @(Get-CcJobs)
    $j = $jobs | Select-Object -First 1
    Assert-Console $id ($jobs.Count -eq 1 -and $j.state -eq 'queued' -and $j.kind -eq 'new' -and ([string]$j.cwd).TrimEnd('\') -eq $chat.Cwd -and (Get-ConsoleText 'send') -like "native`tqueued`t$($j.id)") "queued job $($j.id) $($j.state) kind $($j.kind) send [$(Get-ConsoleText 'send')]"
    Assert-Console $id (@(Get-CcSeam).Count -ge 1 -and @(Get-CcSeam)[0] -match '^poke alive=') "the watcher was asked: $(@(Get-CcSeam) -join ' | ')"
    $out = Invoke-CcWatcher @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' }
    $j2 = Get-CcJob $j.id
    Assert-Console $id ($j2.state -eq 'done') "the watcher ran it: state $($j2.state) $(if ($j2.state -ne 'done') { $out })"
    $calls = (Get-CcAgentCalls) -join ' | '
    Assert-Console $id ($calls -match [regex]::Escape("--session-id $($j2.sessionId)") -and (Get-CcStdin $rec) -match 'hello from the console') "the stand-in made the new chat and read the prompt: $calls"
    $words = Wait-ConsoleFor { (Get-ConsoleText 'jobs') -match "$([regex]::Escape($j.id))" } 8000
    $row = (Get-ConsoleRows 'jobs' | Where-Object { $_[0] -eq $j.id } | Select-Object -First 1) -join ' / '
    Assert-Console $id ($words -and $row -match 'done') "the console's queue shows it: $row"
    Write-ConsoleHand $id 'a real claude answering in a real chat stays by hand'
}

function Get-CcStaged { @((Get-ConsoleText 'staged') -split "`n" | Where-Object { $_ } | ForEach-Object { , @($_ -split "`t") }) }
function Wait-CcCopied([int]$N, [int]$Ms = 15000) {
    Wait-ConsoleFor { $s = @(Get-CcStaged); $s.Count -eq $N -and -not (@($s | Where-Object { $_[0] -match 'copying' }).Count) } $Ms
}
function Get-CcStageKey([string]$Path) { Split-Path -Leaf (Split-Path -Parent $Path) }
function New-CcFile([string]$Name, [string]$Text = '') {
    $d = Get-CcDir 'files'
    $null = New-Item -ItemType Directory -Force $d
    $f = Join-Path $d $Name
    [IO.File]::WriteAllText($f, $(if ($Text) { $Text } else { "contents of $Name" }), [Text.UTF8Encoding]::new($false))
    $f
}
# Korean from code points (this file stays ASCII)
function Get-CcKo([int[]]$Codes) { -join ($Codes | ForEach-Object { [string][char]$_ }) }
function Get-CcKoText([int]$Len) {
    $sb = [Text.StringBuilder]::new()
    $i = 0
    while ($sb.Length -lt $Len) {
        if ($sb.Length % 7 -eq 6) { [void]$sb.Append(' ') } else { [void]$sb.Append([char](0xAC00 + (($i * 53) % 11172))); $i++ }
    }
    $sb.ToString()
}
# a prompt file without the head the queue writes
function Get-CcBody($Job) { ((Get-CcPrompt $Job) -replace '(?s)^\s*<!--\s*chatq:.*?-->\s*', '').TrimEnd() }

if (-not ('CcWin' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class CcWin {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
'@
}

# --- the clip seam: what a paste finds, as console/clip.rs documents it (no real clipboard)
function Set-CcClipSeam([hashtable]$Spec) {
    $f = Join-Path (Get-CcDir 'files') 'clip-seam.json'
    $null = New-Item -ItemType Directory -Force (Get-CcDir 'files')
    Write-ConsoleUtf8 $f (ConvertTo-Json $Spec -Compress)
    Send-ConsoleDrive "clip $f"
}
function New-CcBmp([string]$Path, [int]$W = 40, [int]$H = 30) {
    Add-Type -AssemblyName System.Drawing
    $bm = [System.Drawing.Bitmap]::new($W, $H)
    try { $bm.SetPixel(0, 0, [System.Drawing.Color]::SteelBlue); $bm.Save($Path, [System.Drawing.Imaging.ImageFormat]::Bmp) } finally { $bm.Dispose() }
}

# --- scenarios ---------------------------------------------------------------

Add-ConsoleScenario 'console-send.1' 'Send (Next in line) with a staged file starts a new chat the console writes itself, a watcher runs it on the stand-in agent, the reply is there' {
    $id = 'console-send.1'
    $null = New-CcBox 'send248'
    $chat = New-CcChat -Title 'idle chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $rec = Get-CcDir 'rec'
    $f = New-CcFile 'notes248.txt' 'the notes file of this check'
    $p = Start-CcConsole @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' }
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "set folder $($chat.Cwd)"
    Send-ConsoleDrive "drop $f"
    $copied = Wait-CcCopied 1
    Send-ConsoleDrive 'send {"prompt":"read the file and tell me what it says","when":"next","staged":true}'
    $null = Wait-ConsoleFor { (Get-ConsoleText 'send') -like 'native*' } 30000
    $null = Wait-ConsoleFor { $w = Get-ConsoleUi; $w -and $w.underWay -eq $false } 20000
    $jobs = @(Get-CcJobs)
    $j = $jobs | Select-Object -First 1
    Assert-Console $id ($copied -and $jobs.Count -eq 1 -and (Get-ConsoleText 'send') -eq "native`tqueued`t$($j.id)" -and $j.state -eq 'queued' -and $j.kind -eq 'new' -and $j.sendNow -eq $true) "the console queued it: send [$(Get-ConsoleText 'send')] state $($j.state) sendNow $($j.sendNow) status [$(Get-ConsoleText 'status')]"
    $att = Join-Path $script:CS.Data "queue\$($j.id)\notes248.txt"
    Assert-Console $id ([IO.File]::Exists($att) -and -not (Get-ConsoleText 'staged')) "the file went into the job's folder and the chips are emptied: $att staged [$(Get-ConsoleText 'staged')]"
    Assert-Console $id (@(Get-CcSeam).Count -ge 1) "the watcher was asked: $(@(Get-CcSeam) -join ' | ')"
    $out = Invoke-CcWatcher @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' }
    $j2 = Get-CcJob $j.id
    Assert-Console $id ($j2.state -eq 'done' -and (Get-CcStdin $rec) -match 'notes248\.txt' -and (Get-CcStdin $rec) -match 'read the file') "run done on the stand-in, the prompt it read names the file: $($j2.state) $(if ($j2.state -ne 'done') { $out })"
    $null = Wait-ConsoleFor { (Get-ConsoleRows 'jobs' | Where-Object { $_[0] -eq $j.id } | Select-Object -First 1) -join ' ' -match 'done' } 10000
    $row = (Get-ConsoleRows 'jobs' | Where-Object { $_[0] -eq $j.id } | Select-Object -First 1) -join ' / '
    Assert-Console $id ($row -match 'done') "the console's queue shows the reply done: $row"
    Write-ConsoleHand $id 'a real claude starting the chat and replying stays by hand; a send into an existing chat and its reload offer are the card''s'
}

Add-ConsoleScenario 'console-send.2' 'a job sent Next in line into a chat that is busy (made as the card makes it) waits (deferred 30 s), the console says why, and it goes once the chat is idle' {
    $id = 'console-send.2'
    $null = New-CcBox 'send249'
    $chat = New-CcChat -Title 'busy chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $rec = Get-CcDir 'rec'
    $host1 = New-ConsoleHost
    $script:CS.Host = $host1
    # the chat's line in Claude's sessions registry, which the watcher reads; its process is this rig's, so the
    # seam `alive` answers for it
    $sessions = Join-Path $script:CS.Data 'claude\sessions'
    $null = New-Item -ItemType Directory -Force $sessions
    $agents = Join-Path $sessions "$($host1.Id).json"
    $entry = { param($st) '{"sessionId":"' + $chat.Id + '","pid":' + $host1.Id + ',"status":"' + $st + '","kind":"interactive","entrypoint":"claude-vscode","startedAt":' + [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + '}' }
    Write-ConsoleUtf8 $agents (& $entry 'busy')
    $more = @{ FAKE_RECORD = $rec }
    $p = Start-CcConsole $more
    $null = Wait-CcIndex 1
    $j = New-CcShellJob $chat 'go when you are idle' -Next
    # the card's Next is chatq's -First and `sendNow` too, which no chatq flag sets: put on the record before the
    # watcher starts
    $jf = Join-Path $script:CS.Data "queue\$($j.id).json"
    Write-ConsoleUtf8 $jf ([IO.File]::ReadAllText($jf) -replace '"sendNow"\s*:\s*false', '"sendNow": true')
    $j = Get-CcJob $j.id
    Assert-Console $id ($j -and $j.state -eq 'queued' -and $j.first -and $j.sendNow -eq $true) "queued as Next: $($j.state) first $($j.first) sendNow $($j.sendNow)"
    # the watcher in the background, the chat busy
    $w = Start-CcWatcher $more @{ alive = $true }
    # the watcher's first minute is its own start (plugin checks against the stand-in), then its first look at the job
    $got = Wait-ConsoleFor { $x = Get-CcJob $j.id; $x -and $x.deferUntil } 270000
    $j1 = Get-CcJob $j.id
    $secs = if ($j1.deferUntil) { [int](([datetime]$j1.deferUntil).ToUniversalTime() - [datetime]::UtcNow).TotalSeconds } else { -1 }
    Assert-Console $id ($got -and $j1.state -eq 'queued' -and $j1.deferWhy -eq 'busy' -and $secs -ge 15 -and $secs -le 32) "waits while busy: state $($j1.state) why $($j1.deferWhy) looked at again in $secs s"
    Assert-Console $id ((Get-CcWatchLog) -match "#$($j1.seq) deferred" -and -not @(Get-CcAgentCalls | Where-Object { $_ -match "--resume $($chat.Id)" }).Count) "the watcher log says deferred and nothing was sent to the chat"
    $rowWords = (Get-ConsoleRows 'jobs' | Where-Object { $_[0] -eq $j.id } | Select-Object -First 1) -join ' / '
    Assert-Console $id ($rowWords -match 'busy|wait|defer|in use') "the console's queue says why: $rowWords"
    # the chat goes idle: the next look (within 30 s) sends it
    $t0 = [Diagnostics.Stopwatch]::StartNew()
    Write-ConsoleUtf8 $agents (& $entry 'idle')
    $done = $w.WaitForExit(180000)
    $j2 = Get-CcJob $j.id
    Assert-Console $id ($done -and $j2.state -eq 'done' -and $t0.Elapsed.TotalSeconds -le 75 -and (Get-CcStdin $rec) -match 'go when you are idle') "went within $([int]$t0.Elapsed.TotalSeconds) s of idle: state $($j2.state) $(if (-not $done) { 'watcher still up' })"
    Write-ConsoleHand $id 'a chat really working in VS Code (the live registry of a real claude) stays by hand'
}

Add-ConsoleScenario 'console-send.3' '+ New chat in a folder (console) and chatq -New (shell): the job runs, the chat is made and listed, chatq <id8> picks it' {
    $id = 'console-send.3'
    $null = New-CcBox 'send250'
    $anchor = New-CcChat -Title 'an older chat'
    Write-CcIndex $anchor
    Write-ConsoleSnap
    $rec = Get-CcDir 'rec'
    $folder = Join-Path (Get-CcDir 'work') 'newproj'
    $null = New-Item -ItemType Directory -Force $folder
    $p = Start-CcConsole @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' }
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$folder"
    Send-ConsoleDrive "set folder $folder"
    Send-ConsoleDrive 'set name Scratch from console'
    Send-ConsoleDrive 'set prompt say hi from the new chat'
    $null = Move-CcTo 'prompt'
    Send-ConsoleDrive 'key ctrl+enter'
    $null = Wait-ConsoleFor { (Get-ConsoleText 'send') -like 'native*' } 30000
    $null = Wait-ConsoleFor { $w = Get-ConsoleUi; $w -and $w.underWay -eq $false } 20000
    $j = Get-CcJobs | Where-Object { $_.kind -eq 'new' } | Select-Object -First 1
    Assert-Console $id ($j -and $j.state -eq 'queued' -and $j.title -eq 'Scratch from console' -and ([string]$j.cwd).TrimEnd('\') -eq $folder -and (Get-ConsoleText 'send') -eq "native`tqueued`t$($j.id)") "a new-chat job: $($j.state) '$($j.title)' cwd $($j.cwd) send [$(Get-ConsoleText 'send')] status [$(Get-ConsoleText 'status')]"
    $out = Invoke-CcWatcher @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' }
    $j2 = Get-CcJob $j.id
    $made = @(Get-ChildItem -LiteralPath (Join-Path $script:CS.Data 'claude\projects') -Filter "$($j2.sessionId).jsonl" -Recurse -File -ErrorAction SilentlyContinue)
    Assert-Console $id ($j2.state -eq 'done' -and $j2.sessionId -and $made.Count -eq 1 -and (Get-CcAgentCalls | Where-Object { $_ -match "--session-id $($j2.sessionId)" -and $_ -match '--name' }).Count -ge 1) "the job ran and made the chat: $($j2.state) session $($j2.sessionId) transcript $($made.Count) $(if ($j2.state -ne 'done') { $out })"
    # the shell's own verbs, in the folder
    $cmd = "Set-Location '$(Get-CcDir 'work')'`r`nchatq -New .\newproj2 'Scratch' -Prompt 'say hi' *> `$null`r`n`$j = @(Get-ChildItem -LiteralPath (Join-Path `$script:ChatRoot 'data\queue') -Filter '*.json' -File | ForEach-Object { [IO.File]::ReadAllText(`$_.FullName) | ConvertFrom-Json } | Sort-Object seq | Where-Object { `$_.title -eq 'Scratch' })[0]`r`n'RESULT ' + (@{ id = [string]`$j.id; kind = [string]`$j.kind; cwd = [string]`$j.cwd; state = [string]`$j.state } | ConvertTo-Json -Compress)"
    $null = New-Item -ItemType Directory -Force (Join-Path (Get-CcDir 'work') 'newproj2')
    # the queue lock held, as a running watcher holds it: chatq queues and starts none
    $lock = "`$null = New-Item -ItemType Directory -Path (Join-Path `$script:ChatRoot 'data') -Force`r`n`$lk = [System.IO.File]::Open((Join-Path `$script:ChatRoot 'data\watcher.lock'), 'OpenOrCreate', 'ReadWrite', 'None')`r`ntry {`r`n$cmd`r`n} finally { `$lk.Dispose() }"
    $r1 = Invoke-CcPs 'chatq-new' $lock @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' } 90
    $m = [regex]::Match($r1, 'RESULT (\{.*?\})')
    $q = if ($m.Success) { $m.Groups[1].Value | ConvertFrom-Json } else { $null }
    Assert-Console $id ($q -and $q.kind -eq 'new' -and $q.state -eq 'queued' -and ([string]$q.cwd).TrimEnd('\') -eq (Join-Path (Get-CcDir 'work') 'newproj2')) "chatq -New queued a new-chat job in the folder: $r1"
    $out2 = Invoke-CcWatcher @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' } 150
    $q2 = Get-CcJob $q.id
    Assert-Console $id ($q2.state -eq 'done' -and $q2.sessionId) "the watcher ran it: $($q2.state) session $($q2.sessionId) $(if ($q2.state -ne 'done') { $out2 })"
    # the chat is listed once the index has it; chatq <id8> then finds that chat
    $id8 = ([string]$q2.sessionId).Substring(0, 8)
    $pick = "chatindex *> `$null`r`n`$null = New-Item -ItemType Directory -Path (Join-Path `$script:ChatRoot 'data') -Force`r`n`$lk = [System.IO.File]::Open((Join-Path `$script:ChatRoot 'data\watcher.lock'), 'OpenOrCreate', 'ReadWrite', 'None')`r`ntry { chatq $id8 -Prompt 'and again' *> `$null } finally { `$lk.Dispose() }`r`n`$j = @(Get-ChildItem -LiteralPath (Join-Path `$script:ChatRoot 'data\queue') -Filter '*.json' -File | ForEach-Object { [IO.File]::ReadAllText(`$_.FullName) | ConvertFrom-Json } | Sort-Object seq | Where-Object { `$_.sessionId -eq '$($q2.sessionId)' -and `$_.state -eq 'queued' })[0]`r`n'RESULT ' + (@{ id = [string]`$j.id; sessionId = [string]`$j.sessionId; title = [string]`$j.title; rule = [string]`$j.rule } | ConvertTo-Json -Compress)"
    $r2 = Invoke-CcPs 'chatq-id8' $pick @{ FAKE_RECORD = $rec } 120
    $m2 = [regex]::Match($r2, 'RESULT (\{.*?\})')
    $q3 = if ($m2.Success) { $m2.Groups[1].Value | ConvertFrom-Json } else { $null }
    Assert-Console $id ($q3 -and $q3.sessionId -eq $q2.sessionId -and $q3.title) "chatq $id8 picked the new chat and queued for it: $r2"
    # and a search finds it: its index is read again; emptied, the search lists it no more
    Send-ConsoleDrive 'set search Scratch'
    $null = Wait-ConsoleFor { (Get-ConsoleText 'list') -match [regex]::Escape([string]$q2.sessionId) } 20000
    $listed = (Get-ConsoleText 'list') -match [regex]::Escape([string]$q2.sessionId)
    Assert-Console $id $listed "a search shows the new chat in the console's list: $((Get-ConsoleText 'index'))"
    Send-ConsoleDrive 'set search '
    Assert-Console $id ((Get-ConsoleText 'list') -notmatch [regex]::Escape([string]$q2.sessionId)) "the search emptied, the chat is not listed: [$((Get-ConsoleText 'list') -replace "`n", ' | ')]"
    Write-ConsoleHand $id 'a real VS Code window offering reload, and the real claude making the chat, stay by hand'
}

# --- more helpers --------------------------------------------------------------
# the console's act is done and its words said: it is under way no longer
function Wait-CcStep { Wait-ConsoleFor { $w = Get-ConsoleUi; $w -and $w.underWay -eq $false } 90000 }
function Wait-CcStatus([string]$Like, [int]$Ms = 90000) { Wait-ConsoleFor { (Get-ConsoleText 'status') -like $Like } $Ms }
# Tab round the ring to a stop (view.rs stop-names)
function Move-CcTo([string]$Stop) {
    for ($i = 0; $i -lt 13 -and (Get-ConsoleText 'focus') -ne $Stop; $i++) { Send-ConsoleDrive 'key tab' }
    (Get-ConsoleText 'focus') -eq $Stop
}
function Select-CcJob([string]$Id) {
    $null = Wait-ConsoleFor { (Get-ConsoleText 'jobs') -match [regex]::Escape($Id) } 8000
    Send-ConsoleDrive "click job:$Id"
    $null = Wait-ConsoleFor { (Get-ConsoleText 'job') -eq $Id } 4000
}
function Get-CcJobActs { $a = @{}; foreach ($l in ((Get-ConsoleText 'job-acts') -split "`n" | Where-Object { $_ })) { $f = @($l -split "`t"); $a[$f[0]] = $f }; $a }
# a job for an existing chat, queued by the sandbox's chatq, the queue lock held as a running watcher holds it so none is
# started; -Next is Next in line, else In turn
function New-CcShellJob($Chat, [string]$Prompt, [switch]$Next) {
    $q = { param($s) "'" + ([string]$s).Replace("'", "''") + "'" }
    $first = if ($Next) { ' -First' } else { '' }
    $cmd = "`$d = Join-Path `$script:ChatRoot 'data'`r`n`$null = New-Item -ItemType Directory -Path `$d -Force`r`n`$lk = [System.IO.File]::Open((Join-Path `$d 'watcher.lock'), 'OpenOrCreate', 'ReadWrite', 'None')`r`ntry {`r`nchatq $(& $q $Chat.Id) -Prompt $(& $q $Prompt)$first *> `$null`r`n'RESULT ' + @(Get-ChildItem -LiteralPath (Join-Path `$d 'queue') -Filter '*.json' -File | Sort-Object LastWriteTimeUtc)[-1].BaseName + ' END'`r`n} finally { `$lk.Dispose() }"
    $r = Invoke-CcPs "job-$([guid]::NewGuid().ToString('n').Substring(0, 8))" $cmd
    $m = [regex]::Match($r, 'RESULT (\S+) END')
    if (-not $m.Success) { throw "no job made: $r" }
    Get-CcJob $m.Groups[1].Value
}
function Get-CcJobFile([string]$Id) { [IO.File]::ReadAllText((Join-Path $script:CS.Data "queue\$Id.json")) | ConvertFrom-Json }
function New-CcPng([string]$Path, [int]$W = 6, [int]$H = 4) {
    Add-Type -AssemblyName System.Drawing
    $bm = [System.Drawing.Bitmap]::new($W, $H)
    try { $bm.SetPixel(0, 0, [System.Drawing.Color]::Red); $bm.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png) } finally { $bm.Dispose() }
}
function Test-CcPngOf([string]$File, [int]$W, [int]$H) {
    if (-not [IO.File]::Exists($File)) { return $false }
    $b = [IO.File]::ReadAllBytes($File)
    $b.Length -gt 24 -and $b[0] -eq 0x89 -and $b[1] -eq 0x50 -and $b[2] -eq 0x4E -and $b[3] -eq 0x47 -and $b[19] -eq $W -and $b[23] -eq $H
}
function Get-CcPidOf([string]$Rec) { $t = (Read-CcFile (Join-Path $Rec 'pid.txt')).Trim(); if ($t -match '^\d+$') { [int]$t } else { 0 } }
function Get-CcState { if ([IO.File]::Exists($script:CS.State)) { try { [IO.File]::ReadAllText($script:CS.State) | ConvertFrom-Json } catch { $null } } }
function Get-CcDraft { $s = Get-CcState; if ($s) { $s.draft } }

# --- scenarios: the job buttons ---------------------------------------------------

Add-ConsoleScenario 'console-jobs.1' 'the details of a waiting job in the console - When (Now, In turn, Next in line), Mode and Model chips, the pencil keeps the chatq head and the place, the paper plane saves and sends now - each says what it did; the top line has the bin' {
    $id = 'console-jobs.1'
    $null = New-CcBox 'jobs66'
    $chat = New-CcChat -Title 'jobs chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    $j = New-CcShellJob $chat "Summarise the notes`nand keep it short"
    $jid = $j.id
    $seq = $j.seq
    $head = (Get-CcPrompt $j) -match '^\s*<!--\s*chatq:'
    Select-CcJob $jid
    $acts = Get-CcJobActs
    $when = { @((Get-ConsoleText 'job-lines') -split "`n" | Where-Object { $_ -like "chips`tWhen`t*" }) -join '' }
    $bin = "$(@(Get-ConsoleRows 'jobs' | Where-Object { $_[0] -eq $jid })[0][7])"
    $gone0 = @(@('Cancel', 'Remove', 'Log', 'Reply', 'Save the prompt', 'Write to this chat', 'Try now', 'First') | Where-Object { $acts.ContainsKey($_) })
    $top = @((Get-ConsoleText 'job-head') -split "`t")
    Assert-Console $id ($head -and (& $when) -eq "chips`tWhen`tNow`tNext in line`t*In turn" -and $bin -eq 'Remove' -and $gone0.Count -eq 0) "a waiting job's When is on In turn [$(& $when)], its row has the bin [$bin], its buttons are ($(@($acts.Keys) -join ', ')), none the box or the top line replaced [$($gone0 -join ', ')], and its prompt file has the chatq head"
    Assert-Console $id ($top[0] -eq "#$seq" -and $top[1] -eq 'jobs chat' -and $top[4] -eq 'Remove' -and $top[5] -eq "remove:$jid") "the box's top line: number, title, the Remove bin: [$($top -join ' / ')]"
    $s0 = @(Get-CcSeam).Count
    Send-ConsoleDrive "click jobact:now:$jid"
    $said = Wait-CcStatus "#$seq tried now*"
    $null = Wait-CcStep
    $seam = @(Get-CcSeam)
    Assert-Console $id ($said -and (Get-ConsoleText 'status') -eq "#$seq tried now - it sends if nothing holds it" -and $seam.Count -eq $s0 + 1 -and $seam[-1] -match '^now alive=') "Now says what it did, and asks the watcher now: status [$(Get-ConsoleText 'status')] seam $($seam -join ' | ')"
    Send-ConsoleDrive "click jobact:turn:$jid"
    $said = Wait-CcStatus "#$seq waits*"
    $null = Wait-CcStep
    $seam = @(Get-CcSeam)
    Assert-Console $id ($said -and (Get-ConsoleText 'status') -eq "#$seq waits its turn" -and -not (Get-CcJobFile $jid).first -and $seam.Count -eq $s0 + 2 -and $seam[-1] -match '^poke alive=') "In turn takes the job from the front in its file and pokes the watcher: status [$(Get-ConsoleText 'status')] first $((Get-CcJobFile $jid).first)"
    Send-ConsoleDrive "click jobact:first:$jid"
    $said = Wait-CcStatus "#$seq is next*"
    $null = Wait-CcStep
    $seam = @(Get-CcSeam)
    $on = Wait-ConsoleFor { (& $when) -eq "chips`tWhen`tNow`t*Next in line`tIn turn" } 6000
    Assert-Console $id ($said -and $on -and (Get-ConsoleText 'status') -eq "#$seq is next in line" -and (Get-CcJobFile $jid).first -and $seam.Count -eq $s0 + 3 -and $seam[-1] -match '^poke alive=') "Next in line puts the job first in its file, pokes the watcher, and When shows it: status [$(Get-ConsoleText 'status')] first $((Get-CcJobFile $jid).first) [$(& $when)]"
    Send-ConsoleDrive "click jobact:mode=plan:$jid"
    $said = Wait-CcStatus "#$seq runs in plan"
    $null = Wait-CcStep
    Send-ConsoleDrive "click jobact:model=opus:$jid"
    $said2 = Wait-CcStatus "#$seq runs on opus"
    $null = Wait-CcStep
    $jf = Get-CcJobFile $jid
    Assert-Console $id ($said -and $said2 -and $jf.mode -eq 'plan' -and $jf.runModel -eq 'opus') "the Mode and Model chips are in the job's file: mode $($jf.mode) runModel $($jf.runModel)"
    $null = Wait-ConsoleFor { (Get-ConsoleText 'edit') -like 'Summarise*' } 6000
    $box = (Get-ConsoleText 'edit') -replace '\s+', ' '
    Assert-Console $id ($box -eq 'Summarise the notes and keep it short' -and $box -notmatch 'chatq') "the waiting job's prompt is in a box without its head: [$box]"
    Send-ConsoleDrive 'set edit Summarise the notes in two lines'
    Send-ConsoleDrive 'click editsave'
    $said = Wait-CcStatus "#$seq prompt saved"
    $null = Wait-CcStep
    $raw = Get-CcPrompt (Get-CcJob $jid)
    Assert-Console $id ($said -and $raw -match '^\s*<!--\s*chatq:' -and (Get-CcBody (Get-CcJob $jid)) -eq 'Summarise the notes in two lines' -and (Get-CcJobFile $jid).first) "the pencil keeps the chatq head, puts the box's words after it and keeps the job's place (first $((Get-CcJobFile $jid).first)): [$($raw -replace '\s+', ' ')]"
    # the paper plane over a waiting job: a change is saved first, then the job is sent now
    Send-ConsoleDrive 'set edit Summarise the notes in three lines'
    Send-ConsoleDrive 'click boxsend'
    $said = Wait-CcStatus "#$seq tried now*"
    $null = Wait-CcStep
    $seam = @(Get-CcSeam)
    Assert-Console $id ($said -and (Get-CcBody (Get-CcJob $jid)) -eq 'Summarise the notes in three lines' -and @(Get-CcJobs).Count -eq 1 -and $seam[-1] -match '^now alive=') "the paper plane saves the change and sends this job now, no second job: status [$(Get-ConsoleText 'status')] jobs $(@(Get-CcJobs).Count) seam $($seam[-1])"
    Write-ConsoleHand $id 'a click by a real mouse on these buttons stays by hand (the drive presses the same press() the buttons call); Cancel of a real claude run is console-job-cancel.1'
}

Add-ConsoleScenario 'console-send.4' 'the bin of a queue row asks twice (a double-click is no answer), and the edited waiting prompt is what the watcher sends' {
    $id = 'console-send.4'
    $null = New-CcBox 'send252'
    $chat = New-CcChat -Title 'jobs chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $rec = Get-CcDir 'rec'
    $p = Start-CcConsole @{ FAKE_RECORD = $rec }
    $null = Wait-CcIndex 1
    $a = New-CcShellJob $chat 'original words'
    $b = New-CcShellJob $chat 'to be removed'
    Select-CcJob $b.id
    # a click and its second half within 0.4 s: asked once, and the second half answers nothing
    Send-ConsoleDrive "click remove:$($b.id)`nclick remove:$($b.id)"
    $armed = Wait-ConsoleFor { (Get-ConsoleText 'job-arm') -eq $b.id } 3000
    $st1 = Get-ConsoleText 'status'
    $bin = "$(@(Get-ConsoleRows 'jobs' | Where-Object { $_[0] -eq $b.id })[0][7])"
    Assert-Console $id ($armed -and $bin -eq 'sure?' -and $st1 -like 'a double-click is not an answer*' -and (Get-CcJob $b.id)) "the first click on the bin asks (the row says [$bin]), its double-click half is turned away and the job is still there: armed $armed status [$st1]"
    Assert-Console $id (@((Get-ConsoleText 'job-head') -split "`t")[4] -eq 'sure?') "the box's own bin says sure? too: [$((Get-ConsoleText 'job-head') -replace "`t", ' / ')]"
    Start-Sleep -Milliseconds 700
    Send-ConsoleDrive "click remove:$($b.id)"
    $gone = Wait-ConsoleFor { -not (Get-CcJob $b.id) } 6000
    $st2 = Get-ConsoleText 'status'
    Assert-Console $id ($gone -and $st2 -eq "removed #$($b.seq) - the queued prompt; the chat itself stays" -and (Get-CcJob $a.id) -and -not [IO.File]::Exists((Join-Path $script:CS.Data ('queue\' + $b.promptFile)))) "the second click removes it with its prompt, the other job stays: [$st2]"
    Select-CcJob $a.id
    $null = Wait-ConsoleFor { (Get-ConsoleText 'edit-shown') -eq 'true' -and (Get-ConsoleText 'edit') -like 'original*' } 6000
    Send-ConsoleDrive 'set edit edited words'
    Send-ConsoleDrive 'click editsave'
    $null = Wait-CcStatus "#$($a.seq) prompt saved"
    $null = Wait-CcStep
    $out = Invoke-CcWatcher @{ FAKE_RECORD = $rec }
    $j2 = Get-CcJob $a.id
    $in = Get-CcStdin $rec
    $resumes = @(Get-CcAgentCalls | Where-Object { $_ -match '--resume' }).Count
    Assert-Console $id ($j2.state -eq 'done' -and $in -match 'edited words' -and $in -notmatch 'original words' -and $resumes -eq 1) "the watcher sent the edited prompt, once, and nothing of the removed job: state $($j2.state) resumes $resumes $(if ($j2.state -ne 'done') { $out })"
    Write-ConsoleHand $id 'the Cancel half of this step is console-job-cancel.1'
}

Add-ConsoleScenario 'console-send.5' 'the Mode and Model chips of a waiting job are the CLI flags of its run; Open in VS Code asks for the chat' {
    $id = 'console-send.5'
    $null = New-CcBox 'send256'
    $chat = New-CcChat -Title 'flags chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $rec = Get-CcDir 'rec'
    $p = Start-CcConsole @{ FAKE_RECORD = $rec }
    $null = Wait-CcIndex 1
    $j = New-CcShellJob $chat 'run as asked'
    Select-CcJob $j.id
    Send-ConsoleDrive "click jobact:mode=plan:$($j.id)"
    $m = Wait-CcStatus "#$($j.seq) runs*plan*"
    $null = Wait-CcStep
    Send-ConsoleDrive "click jobact:model=opus:$($j.id)"
    $m2 = Wait-CcStatus "#$($j.seq) runs on opus"
    $null = Wait-CcStep
    Assert-Console $id ($m -and $m2) "both chips said what they did: [$(Get-ConsoleText 'status')]"
    $acts = Get-CcJobActs
    Send-ConsoleDrive "click jobopen:$($j.id)"
    $null = Wait-ConsoleFor { (Read-CcFile $script:CS.OpenSeam) -match $chat.Id.Substring(0, 8) } 6000
    $open = Read-CcFile $script:CS.OpenSeam
    Assert-Console $id ($acts.ContainsKey('Open in VS Code') -and $open -match $chat.Id.Substring(0, 8)) "Open in VS Code is offered and asks to open the chat (the console's open command, taken by its seam instead of starting a VS Code): [$(($open -replace '\s+', ' ').Trim())]"
    $out = Invoke-CcWatcher @{ FAKE_RECORD = $rec }
    $j2 = Get-CcJob $j.id
    $call = @(Get-CcAgentCalls | Where-Object { $_ -match "--resume $($chat.Id)" }) | Select-Object -First 1
    Assert-Console $id ($j2.state -eq 'done' -and $call -match '--permission-mode plan' -and $call -match '--model opus') "the run had the chips' flags: state $($j2.state) call [$call] $(if ($j2.state -ne 'done') { $out })"
    Write-ConsoleHand $id 'the VS Code window that Open in VS Code really opens (the seam only takes its command line) stays by hand'
}

Add-ConsoleScenario 'console-job-cancel.1' 'the bin of a run a live watcher holds asks, then says cancelling, the run is stopped and the job failed; its box writes to the chat as a new job; Requeue queues it again' {
    $id = 'console-job-cancel.1'
    $null = New-CcBox 'cancel181'
    $chat = New-CcChat -Title 'long run chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $rec = Get-CcDir 'rec'
    $bin = Join-Path $script:CS.Base 'bin'
    # the stand-in agent that hangs for the resume call only (its plugin and version calls answer at once)
    $slow = Join-Path $bin 'agent-slow.cmd'
    [IO.File]::WriteAllText($slow, ("@echo off`r`nset `"FAKE_ARGV=%*`"`r`necho %* >> `"" + (Join-Path $bin 'agent-calls.txt') + "`"`r`necho %* | findstr /C:`"--resume`" >nul && set FAKE_SLEEP=300`r`npowershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$script:CcFakeAgent`"`r`n"), [Text.Encoding]::ASCII)
    $more = @{ FAKE_RECORD = $rec; CHATQ_CLAUDE = $slow; CHATQ_CODEX = $slow }
    $p = Start-CcConsole $more
    $null = Wait-CcIndex 1
    $j = New-CcShellJob $chat 'a long run'
    $w = Start-CcWatcher $more
    $running = Wait-ConsoleFor { (Get-CcJob $j.id).state -eq 'running' -and ((Get-CcArgv $rec) -match '--resume') } 270000
    $agentPid = Get-CcPidOf $rec
    $alive = $agentPid -and [bool](Get-Process -Id $agentPid -ErrorAction SilentlyContinue)
    Assert-Console $id ($running -and $alive) "the job is running on the stand-in agent (pid $agentPid) under a live watcher"
    Select-CcJob $j.id
    $bin0 = { @((Get-ConsoleText 'job-head') -split "`t") }
    $null = Wait-ConsoleFor { (& $bin0)[5] -eq "cancel:$($j.id)" } 8000
    $top = @(& $bin0)
    Assert-Console $id ($top[4] -eq 'Cancel' -and $top[5] -eq "cancel:$($j.id)" -and -not (Get-CcJobActs).ContainsKey('Cancel')) "a running job's bin is Cancel, on the top line: [$($top -join ' / ')], buttons $(@((Get-CcJobActs).Keys) -join ', ')"
    Send-ConsoleDrive "click cancel:$($j.id)"
    $armed = Wait-ConsoleFor { (Get-ConsoleText 'job-arm') -eq "cancel:$($j.id)" } 3000
    Assert-Console $id ($armed -and (& $bin0)[4] -eq 'sure?' -and (Get-ConsoleText 'status') -like "cancel #$($j.seq)? Click the bin again*" -and (Get-CcJob $j.id).state -eq 'running') "the first click asks and cancels nothing: armed $armed status [$(Get-ConsoleText 'status')] state $((Get-CcJob $j.id).state)"
    Start-Sleep -Milliseconds 700
    Send-ConsoleDrive "click cancel:$($j.id)"
    $said = Wait-CcStatus "#$($j.seq) cancelling*stopped within a few seconds*"
    $null = Wait-CcStep
    Assert-Console $id $said "the second says it is cancelling: [$(Get-ConsoleText 'status')]"
    $failed = Wait-ConsoleFor { (Get-CcJob $j.id).state -eq 'failed' } 60000
    $j2 = Get-CcJob $j.id
    $goneRun = Wait-ConsoleFor { -not (Get-Process -Id $agentPid -ErrorAction SilentlyContinue) } 20000
    Assert-Console $id ($failed -and $goneRun) "the watcher read the cancel: the run is gone and the job is failed ($($j2.state) $($j2.result.reason)), the stand-in pid $agentPid ended: $goneRun"
    $null = $w.WaitForExit(60000)
    $null = Wait-ConsoleFor { (Get-CcJobActs).ContainsKey('Requeue') } 8000
    $null = Wait-ConsoleFor { (& $bin0)[5] -eq "remove:$($j.id)" } 8000
    Assert-Console $id ((Get-CcJobActs).ContainsKey('Requeue') -and (& $bin0)[4] -eq 'Remove') "the failed job offers Requeue, its bin removes: $(Get-ConsoleText 'job-acts'); bin [$((& $bin0)[4])]"
    # the box over an ended job is empty, a message to its chat: Ctrl+Enter queues it as a job of its own
    $box0 = (Get-ConsoleText 'edit-shown') -eq 'true' -and (Get-ConsoleText 'edit') -eq ''
    Send-ConsoleDrive 'set edit and one more thing'
    $onBox = Move-CcTo 'edit'
    Send-ConsoleDrive 'key ctrl+enter'
    $two = Wait-ConsoleFor { @(Get-CcJobs).Count -eq 2 } 40000
    $null = Wait-CcStep
    $n = Get-CcJobs | Where-Object { $_.id -ne $j.id } | Select-Object -First 1
    Assert-Console $id ($box0 -and $onBox -and $two -and $n.sessionId -eq $chat.Id -and $n.state -eq 'queued' -and $n.sendNow -eq $true -and (Get-CcBody $n) -eq 'and one more thing' -and (Get-CcJob $j.id).state -eq 'failed' -and (Get-ConsoleText 'edit') -eq '') "the box's message is the chat's next job: box empty before $box0, job $($n.state) sendNow $($n.sendNow) [$(if ($n) { Get-CcBody $n })], the box emptied [$(Get-ConsoleText 'edit')], status [$(Get-ConsoleText 'status')]"
    $s0 = @(Get-CcSeam).Count
    Send-ConsoleDrive "click jobact:requeue:$($j.id)"
    $said = Wait-CcStatus "#$($j.seq) queued again*"
    $null = Wait-CcStep
    Assert-Console $id ($said -and (Get-CcJob $j.id).state -eq 'queued' -and @(Get-CcSeam).Count -eq $s0 + 1) "Requeue queues it again and pokes the watcher: [$(Get-ConsoleText 'status')] state $((Get-CcJob $j.id).state)"
    Write-ConsoleHand $id 'a real claude/codex run being cancelled (the process tree of a real CLI) stays by hand'
}

# --- scenarios: keys, Tab, Korean text ---------------------------------------------------

Add-ConsoleScenario 'console-compose-keys.1' 'a 200-character Korean paragraph set whole in the prompt, Ctrl+Enter - no syllable lost or doubled in the job (typing and Backspace stay by hand)' {
    $id = 'console-compose-keys.1'
    $null = New-CcBox 'keys176'
    $chat = New-CcChat -Title 'korean chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "set folder $($chat.Cwd)"
    $null = Move-CcTo 'prompt'
    $ko = Get-CcKoText 200
    Send-ConsoleDrive "set prompt $ko"
    $null = Move-CcTo 'prompt'
    Send-ConsoleDrive 'key ctrl+enter'
    $null = Wait-ConsoleFor { @(Get-CcJobs).Count -eq 1 } 10000
    $j = Get-CcJobs | Select-Object -First 1
    $body = if ($j) { Get-CcBody $j } else { '' }
    Assert-Console $id ($j -and $body -ceq $ko -and $body.Length -eq 200 -and $body -notmatch [string][char]0xFFFD) "Ctrl+Enter sent the 200 characters whole: the job's prompt is the paragraph, $($body.Length) characters, no replacement character"
    Assert-Console $id ((Get-ConsoleText 'prompt') -eq '' -and (Get-ConsoleText 'compose') -eq 'none') "the box is empty after the send and the form shut"
    # typed key by key (the drive's type: a key event per character): a syllable, Backspace through
    # a syllable and the one after, more typed over it, then sent - what the box holds is the job
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "set folder $($chat.Cwd)"
    Send-ConsoleDrive 'focus prompt'
    $on = (Get-ConsoleText 'focus') -eq 'prompt'
    $ko20 = Get-CcKoText 20
    Send-ConsoleDrive "type $ko20"
    $typed = Get-ConsoleText 'prompt'
    Assert-Console $id ($on -and $typed -ceq $ko20) "20 Korean syllables typed key by key into the prompt are all there, none lost or doubled: $($typed.Length) of 20"
    Send-ConsoleDrive "key backspace`nkey backspace"
    $cut = Get-ConsoleText 'prompt'
    Assert-Console $id ($cut -ceq $ko20.Substring(0, 18)) "two Backspaces took exactly the last two syllables: $($cut.Length) of 18"
    $tail = Get-CcKo 0xD68C, 0xC758
    Send-ConsoleDrive "type $tail"
    Send-ConsoleDrive 'key left'
    Send-ConsoleDrive 'key backspace'
    $mid = Get-ConsoleText 'prompt'
    $wantMid = $ko20.Substring(0, 18) + $tail.Substring(1)
    Assert-Console $id ($mid -ceq $wantMid) "Left then Backspace takes the syllable before the caret, not the last: $($mid.Length) of $($wantMid.Length)"
    Send-ConsoleDrive 'key ctrl+enter'
    $null = Wait-ConsoleFor { @(Get-CcJobs).Count -eq 2 } 10000
    $j2 = Get-CcJobs | Where-Object { $_.id -ne $j.id } | Select-Object -First 1
    $body2 = if ($j2) { Get-CcBody $j2 } else { '' }
    Assert-Console $id ($j2 -and $body2 -ceq $wantMid -and $body2 -notmatch [string][char]0xFFFD) "Ctrl+Enter sent what was typed and cut: the second job's prompt is the $($wantMid.Length) characters, no replacement character"
    Write-ConsoleHand $id 'a Ctrl+Enter mid-syllable (a syllable the IME still holds open) and Backspace through a syllable being composed stay by hand: the drive types finished characters'
    Write-ConsoleHand $id 'the real Microsoft Korean IME (composition underline, the candidate window at the caret, a Ctrl+Enter mid-syllable) stays by hand: no automation can drive an IME'
}

Add-ConsoleScenario 'console-compose-keys.2' 'Ctrl+Enter sends and adds no newline; Ctrl+V of a text clipboard (the seam) is read as text in the prompt and the folder box' {
    $id = 'console-compose-keys.2'
    $null = New-CcBox 'keys177'
    $chat = New-CcChat -Title 'keys chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "set folder $($chat.Cwd)"
    # a Send that is refused keeps the box: Ctrl+Enter put no newline in it
    Send-ConsoleDrive 'click when:in'
    Send-ConsoleDrive 'set when banana'
    Send-ConsoleDrive 'set prompt abc'
    $null = Move-CcTo 'prompt'
    Send-ConsoleDrive 'key ctrl+enter'
    $kept = Get-ConsoleText 'prompt'
    Assert-Console $id ($kept -ceq 'abc' -and @(Get-CcJobs).Count -eq 0) "a refused Ctrl+Enter leaves the box exactly 'abc' (no newline): [$($kept -replace "`n", '\n')] status [$(Get-ConsoleText 'status')]"
    Send-ConsoleDrive 'click when:next'
    $null = Move-CcTo 'prompt'
    Send-ConsoleDrive 'key ctrl+enter'
    $null = Wait-ConsoleFor { @(Get-CcJobs).Count -eq 1 } 10000
    $j = Get-CcJobs | Select-Object -First 1
    $raw = if ($j) { (Get-CcPrompt $j) -replace '(?s)^\s*<!--\s*chatq:.*?-->\s*', '' } else { '' }
    Assert-Console $id ($j -and $raw.TrimEnd("`r", "`n") -ceq 'abc' -and $raw -notmatch "abc\s*`n\s*\S" -and (Get-ConsoleText 'prompt') -eq '') "Ctrl+Enter sent 'abc' and nothing after it: job prompt [$($raw -replace "`n", '\n')]"
    # Ctrl+V of text: the console reads the clipboard kind; the box pastes the text itself (the seam holds none)
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Set-CcClipSeam @{ text = $true }
    $null = Move-CcTo 'prompt'
    Send-ConsoleDrive 'key ctrl+v'
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'text' -and @(Get-CcStaged).Count -eq 0) "Ctrl+V in the prompt reads a text clipboard as text and stages no file: paste [$(Get-ConsoleText 'paste')]"
    Send-ConsoleDrive 'set folder '
    $null = Move-CcTo 'folder'
    Send-ConsoleDrive 'key ctrl+v'
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'text') "Ctrl+V in the folder box reads it as text too: paste [$(Get-ConsoleText 'paste')]"
    # Ctrl+A / Ctrl+Z / Ctrl+Y in the folder box and the prompt, through the boxes' own key handling
    foreach ($box in 'folder', 'prompt') {
        Send-ConsoleDrive "set $box "
        Send-ConsoleDrive "focus $box"
        Send-ConsoleDrive 'type abc def'
        $typed = Get-ConsoleText $box
        Send-ConsoleDrive "key ctrl+a`ntype X"
        $over = Get-ConsoleText $box
        Send-ConsoleDrive 'key ctrl+z'
        $undone = Get-ConsoleText $box
        Send-ConsoleDrive 'key ctrl+y'
        $redone = Get-ConsoleText $box
        Assert-Console $id ($typed -ceq 'abc def' -and $over -ceq 'X' -and ($undone -ceq '' -or $undone -ceq 'abc def') -and $redone -ceq 'X') "$box box: typed [$typed], Ctrl+A then X leaves [$over], Ctrl+Z takes it back ([$undone]), Ctrl+Y puts it again ([$redone])"
    }
    Write-ConsoleHand $id 'Ctrl+C and Ctrl+X in the two boxes (they write the real clipboard, so the drive has no such key), and the pasted text landing in a box from the real clipboard, stay by hand: the clip seam holds no text'
}

Add-ConsoleScenario 'console-compose-keys.3' 'Tab from the search box goes through every control and round, Shift+Tab the other way; every control has its tip' {
    $id = 'console-compose-keys.3'
    $null = New-CcBox 'keys180'
    $chat = New-CcChat -Title 'tab chat'
    Write-CcIndex $chat
    # a cut-off chat, a row of the queue while nothing is searched
    $null = New-ConsoleChat -Title 'cut off chat' -Kind cutoff -Status cutoff -More @{ stop = 'limit'; resetsAt = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + 1800000 }
    Write-ConsoleSnap
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    # + New chat makes the prompt, the folder box, When and Send stops: 6 in all, the last the queue with no search and the chats with one
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    $on = Move-CcTo 'search'
    $seen = @()
    foreach ($i in 1..6) { Send-ConsoleDrive 'key tab'; $seen += Get-ConsoleText 'focus' }
    $want = @('queue', 'prompt', 'folder', 'when', 'send', 'search')
    Assert-Console $id ($on -and ($seen -join ',') -eq ($want -join ',')) "Tab from the search box goes through all 6 stops and comes round to it: $($seen -join ',')"
    $back = @()
    foreach ($i in 1..6) { Send-ConsoleDrive 'key shift+tab'; $back += Get-ConsoleText 'focus' }
    $wantBack = @('send', 'when', 'folder', 'prompt', 'queue', 'search')
    Assert-Console $id (($back -join ',') -eq ($wantBack -join ',')) "Shift+Tab goes the other way round: $($back -join ',')"
    # a search typed: the chats found stand where the queue did
    Send-ConsoleDrive 'set search tab'
    $null = Wait-ConsoleFor { (Get-ConsoleText 'list') -match [regex]::Escape($chat.Id) } 8000
    $on = Move-CcTo 'search'
    $seen = @()
    foreach ($i in 1..6) { Send-ConsoleDrive 'key tab'; $seen += Get-ConsoleText 'focus' }
    $back = @()
    foreach ($i in 1..6) { Send-ConsoleDrive 'key shift+tab'; $back += Get-ConsoleText 'focus' }
    $want = @('chats', 'prompt', 'folder', 'when', 'send', 'search')
    $wantBack = @('send', 'when', 'folder', 'prompt', 'chats', 'search')
    Assert-Console $id ($on -and ($seen -join ',') -eq ($want -join ',') -and ($back -join ',') -eq ($wantBack -join ',')) "with a search the chats take the queue's stop: $($seen -join ',') / back $($back -join ',')"
    $tl = @((Get-ConsoleText 'tips') -split "`n" | Where-Object { $_ } | ForEach-Object { , @($_ -split "`t") })
    $tip = @{}
    foreach ($t in $tl) { $tip[$t[0]] = $t[1] }
    Assert-Console $id ($tl.Count -eq 9 -and @($tl | Where-Object { -not $_[1] }).Count -eq 0 -and $tip['send'] -eq 'Ctrl+Enter' -and -not $tip.ContainsKey('back')) "the window holds a tip for each of its controls ($(@($tip.Keys) -join ',')); Send's is [$($tip['send'])]"
    Write-ConsoleHand $id 'the tip drawn on a real hover (the pointer resting on Send) stays by hand: the text each tip holds is asserted, not its popup'
}

Add-ConsoleScenario 'console-ime.1' 'Korean words set whole in the search box keep the chats that hold every word (typing and Backspace stay by hand)' {
    $id = 'console-ime.1'
    $null = New-CcBox 'ime58'
    $t = [ordered]@{
        a = (Get-CcKo 0xD68C, 0xC758) + ' ' + (Get-CcKo 0xB178, 0xD2B8)
        b = (Get-CcKo 0xD68C, 0xC758) + ' ' + (Get-CcKo 0xC694, 0xC57D)
        c = (Get-CcKo 0xBC30, 0xD3EC) + ' ' + (Get-CcKo 0xB178, 0xD2B8)
        d = (Get-CcKo 0xC815, 0xB9AC)
    }
    $chats = @($t.Values | ForEach-Object { New-CcChat -Title $_ })
    Write-CcIndex $chats
    Write-ConsoleSnap
    $p = Start-CcConsole
    $null = Wait-CcIndex 4
    function Get-ShownTitles { @(Get-ConsoleRows 'list' | Where-Object { $t.Values -contains $_[2] } | ForEach-Object { $_[2] } | Sort-Object) }
    function Get-Want([string]$Query) {
        $words = @($Query -split '\s+' | Where-Object { $_ })
        @($t.Values | Where-Object { $ti = $_; -not @($words | Where-Object { $ti.IndexOf($_, [StringComparison]::OrdinalIgnoreCase) -lt 0 }).Count } | Sort-Object)
    }
    $w1 = Get-CcKo 0xD68C, 0xC758
    $w2 = Get-CcKo 0xB178, 0xD2B8
    $w3 = Get-CcKo 0xBC30, 0xD3EC
    $first = Get-CcKo 0xD68C
    Assert-Console $id (@(Get-ShownTitles).Count -eq 0) "with nothing searched none of these chats is listed: $(@(Get-ShownTitles).Count)"
    $bad = @()
    foreach ($q in @("$w1 $w2", "$w2 $w1", $w1, $w2, "$w1 $w3", $first)) {
        Send-ConsoleDrive "set search $q"
        $got = Get-ShownTitles
        $want = Get-Want $q
        if (($got -join '|') -cne ($want -join '|')) { $bad += "[$q] got $($got.Count) want $($want.Count)" }
    }
    $one = Get-Want "$w1 $w2"
    Assert-Console $id ($bad.Count -eq 0 -and $one.Count -eq 1) "the list keeps the chats that hold every word, in any order, and a half word too: $(if ($bad.Count) { $bad -join '; ' } else { 'six searches all as wanted' })"
    # the same words typed key by key into the search box: the list follows each key, and Backspace takes one syllable
    Send-ConsoleDrive 'set search '
    Send-ConsoleDrive 'focus search'
    $on = (Get-ConsoleText 'focus') -eq 'search'
    $typedBad = @()
    $q = "$w1 $w2"
    Send-ConsoleDrive "type $q"
    $got = Get-ShownTitles
    $want = Get-Want $q
    if ((Get-ConsoleText 'search') -cne $q) { $typedBad += "typed [$(Get-ConsoleText 'search')]" }
    if (($got -join '|') -cne ($want -join '|') -or $want.Count -ne 1) { $typedBad += "[$q] got $($got.Count) want $($want.Count)" }
    # Backspace through the second word: [w1 + space + one syllable] still has the chat of two words; then the whole second word gone
    Send-ConsoleDrive 'key backspace'
    $q1 = $q.Substring(0, $q.Length - 1)
    $got = Get-ShownTitles
    $want = Get-Want $q1
    if ((Get-ConsoleText 'search') -cne $q1) { $typedBad += "after one Backspace [$(Get-ConsoleText 'search')]" }
    if (($got -join '|') -cne ($want -join '|')) { $typedBad += "[$q1] got $($got.Count) want $($want.Count)" }
    Send-ConsoleDrive "key backspace`nkey backspace"
    $q2 = $w1
    $got = Get-ShownTitles
    $want = Get-Want $q2
    if ((Get-ConsoleText 'search') -cne $q2) { $typedBad += "after three Backspaces [$(Get-ConsoleText 'search')]" }
    if (($got -join '|') -cne ($want -join '|') -or $want.Count -lt 2) { $typedBad += "[$q2] got $($got.Count) want $($want.Count)" }
    Assert-Console $id ($on -and $typedBad.Count -eq 0) "typed key by key, the list follows the search box at once, and each Backspace takes one syllable: $(if ($typedBad.Count) { $typedBad -join '; ' } else { 'two words, one Backspace, two more - all as wanted' })"
    Write-ConsoleHand $id 'a syllable still being composed by the real IME (the half-formed jamo, the candidate window, Backspace through a jamo) stays by hand'
}

Add-ConsoleScenario 'console-ime.2' 'Korean in the prompt, the folder, the name and the search box; Ctrl+Enter sends it whole; closed mid-sentence, the draft is back as the console opens' {
    $id = 'console-ime.2'
    $null = New-CcBox 'ime67'
    $chat = New-CcChat -Title 'ime chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "set folder $($chat.Cwd)"
    $ko = Get-CcKoText 80
    Send-ConsoleDrive "set prompt $ko"
    $null = Move-CcTo 'prompt'
    Send-ConsoleDrive 'key ctrl+enter'
    $null = Wait-ConsoleFor { @(Get-CcJobs).Count -eq 1 } 10000
    $j = Get-CcJobs | Select-Object -First 1
    Assert-Console $id ($j -and (Get-CcBody $j) -ceq $ko) "Ctrl+Enter in the prompt sends the Korean text whole: $(if ($j) { (Get-CcBody $j).Length } else { 0 }) of $($ko.Length) characters"
    # a second new chat: Korean folder, name and prompt
    $kfolder = Join-Path (Get-CcDir 'work') ((Get-CcKo 0xD55C, 0xAE00) + ' folder')
    $null = New-Item -ItemType Directory -Force $kfolder
    $kname = (Get-CcKo 0xC0C8) + ' ' + (Get-CcKo 0xB300, 0xD654)
    $kprompt = Get-CcKoText 40
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "set folder $kfolder"
    Send-ConsoleDrive "set name $kname"
    Send-ConsoleDrive "set prompt $kprompt"
    Assert-Console $id ((Get-ConsoleText 'folder') -ceq $kfolder -and (Get-ConsoleText 'name') -ceq $kname) "the folder and name boxes hold the Korean text whole"
    # the name box is no Tab stop: `focus name` gives it the keys, and typed Korean lands there, not in the prompt
    Send-ConsoleDrive 'set name '
    Send-ConsoleDrive 'focus name'
    Send-ConsoleDrive "type $kname"
    Assert-Console $id ((Get-ConsoleText 'name') -ceq $kname -and (Get-ConsoleText 'prompt') -ceq $kprompt) "typed key by key after 'focus name', the name box holds the Korean name and the prompt is as it was"
    $null = Move-CcTo 'prompt'
    Send-ConsoleDrive 'key ctrl+enter'
    $null = Wait-ConsoleFor { @(Get-CcJobs).Count -eq 2 } 30000
    $null = Wait-CcStep
    $n = Get-CcJobs | Where-Object { $_.id -ne $j.id } | Select-Object -First 1
    Assert-Console $id ($n -and $n.title -ceq $kname -and ([string]$n.cwd).TrimEnd('\') -ceq $kfolder -and (Get-CcBody $n) -ceq $kprompt) "the new chat's job has the Korean name, folder and prompt whole: title [$($n.title)] cwd [$($n.cwd)]"
    # the draft: closed in mid-sentence, opened again
    $mid = Get-CcKoText 33
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "set prompt $mid"
    Close-CcConsole $p
    $ended = $p.WaitForExit(10000)
    if (-not $ended) { Stop-ConsoleProc $p }
    $d = Get-CcDraft
    Assert-Console $id ($d -and $d.text -ceq $mid) "closed mid-sentence ($(if ($ended) { 'the window close and the back line ended it' } else { 'the window close and the back line did not end it; stdin closed' })): the draft on disk holds the sentence: [$(if ($d) { $d.text.Length } else { -1 })] of $($mid.Length) characters"
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p2 = Start-CcConsole -KeepDraft
    $shownMs = $sw.ElapsedMilliseconds
    $back = Get-ConsoleText 'prompt'
    Assert-Console $id ($back -ceq $mid) "opened again, the draft is back as the console is up ($shownMs ms to the window, then the first read): $($back.Length) of $($mid.Length) characters"
    Write-ConsoleHand $id 'a real IME composition cut by Ctrl+Enter (never half a character in the job file) stays by hand'
}

# --- scenarios: new chat, drops, pastes, drafts ---------------------------------------------

Add-ConsoleScenario 'console-newchat.1' 'a project''s + (the prompt has the keys, its folder in the box, Mode and Model rows and no Sandbox; another project''s + moves the form, the same + again shuts it), Browse with the folder dialog held (input off, a back line waits), a picked folder, name, prompt and Send make a Claude new-chat job; a folder dropped opens the form as its folder, a file dropped with the form shut is turned away' {
    $id = 'console-newchat.1'
    $null = New-CcBox 'newchat64'
    $chat = New-CcChat -Title 'an older chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $folderA = Join-Path (Get-CcDir 'work') 'fold-a'
    $folderB = Join-Path (Get-CcDir 'work') 'fold-b'
    $null = New-Item -ItemType Directory -Force $folderA, $folderB
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    $ch = @((Get-ConsoleText 'chips') -split "`n")
    Assert-Console $id ((Get-ConsoleText 'focus') -eq 'prompt' -and (Get-ConsoleText 'folder') -eq $chat.Cwd -and (Get-ConsoleText 'compose') -eq "new`tclaude`tnext`t`t" -and $ch.Count -eq 3 -and $ch[0] -like "When`t*" -and $ch[1] -like "Mode`t*" -and $ch[2] -like "Model`t*" -and (Get-ConsoleText 'chips') -notmatch 'Sandbox') "a project's + gives the prompt the keys, its folder in the box; the chips are When, Mode and Model, no Sandbox: focus [$(Get-ConsoleText 'focus')] folder [$(Get-ConsoleText 'folder')] chips [$(($ch -join ' / '))]"
    Send-ConsoleDrive "click newin:$folderA"
    $moved = ((Get-ConsoleText 'compose') -split "`t")[0] -eq 'new' -and (Get-ConsoleText 'folder') -eq $folderA
    Send-ConsoleDrive "click newin:$folderA"
    $again = Get-ConsoleText 'compose'
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Assert-Console $id ($moved -and $again -eq 'none' -and ((Get-ConsoleText 'compose') -split "`t")[0] -eq 'new') "another project's + moves the form ($moved), the same + again shuts it (compose $again), and it opens again"
    Send-ConsoleDrive 'click browse'
    Assert-Console $id ((Get-ConsoleText 'status') -like 'browse: a drive file has no dialog*' -and (Get-ConsoleText 'dialog') -eq 'none') "Browse under a drive file never opens a real folder dialog: [$(Get-ConsoleText 'status')]"
    Send-ConsoleDrive "set folder $folderA"
    Send-ConsoleDrive 'dialog hold'
    Send-ConsoleDrive 'click browse'
    $held = Wait-ConsoleFor { (Get-ConsoleText 'dialog') -eq 'up held 0' } 4000
    $under = Wait-ConsoleFor { $w = Get-ConsoleUi; $w -and $w.underWay -eq $true } 4000
    $focus0 = Get-ConsoleText 'focus'
    $compose0 = Get-ConsoleText 'compose'
    Send-ConsoleDrive 'key tab'
    Send-ConsoleDrive 'click mode:auto'
    $log = Get-ConsoleLog
    Assert-Console $id ($held -and $under -and (Get-ConsoleText 'focus') -eq $focus0 -and (Get-ConsoleText 'compose') -eq $compose0 -and $log -match 'click mode:auto: the folder dialog is up' -and $log -match 'key: the folder dialog is up') "with the folder dialog up, input is off (a key and a click are held off and logged) and the console is under way"
    Send-ConsoleLine $p 'back'
    Start-Sleep -Milliseconds 1200
    Assert-Console $id (-not $p.HasExited -and (Get-ConsoleText 'status') -eq 'back waits for the folder dialog' -and (Get-ConsoleText 'dialog') -eq 'up held 1') "a back line waits for the dialog: the console is still there, status [$(Get-ConsoleText 'status')]"
    Send-ConsoleDrive "dialog $folderB"
    $gone = $p.WaitForExit(10000)
    $d = Get-CcDraft
    Assert-Console $id ($gone -and (Test-ConsoleStopped $p 'back') -and $d -and $d.newCwd -eq $folderB) "the dialog's folder is taken first, then the back line runs: the draft keeps $($d.newCwd)"
    # the second console: the draft is the new chat in the folder the dialog picked
    $p = Start-CcConsole -KeepDraft
    $null = Wait-CcIndex 1
    Assert-Console $id ((Get-ConsoleText 'folder') -eq $folderB -and ((Get-ConsoleText 'compose') -split "`t")[0] -eq 'new') "the new chat is still there with the picked folder: [$(Get-ConsoleText 'folder')]"
    Send-ConsoleDrive 'set name Scratch from the picker'
    Send-ConsoleDrive 'set prompt say hi from a picked folder'
    Send-ConsoleDrive 'click send'
    $null = Wait-ConsoleFor { (Get-ConsoleText 'send') -like 'native*' } 30000
    $null = Wait-CcStep
    $j = Get-CcJobs | Where-Object { $_.kind -eq 'new' } | Select-Object -First 1
    Assert-Console $id ($j -and $j.state -eq 'queued' -and $j.provider -eq 'claude' -and $j.title -eq 'Scratch from the picker' -and ([string]$j.cwd).TrimEnd('\') -eq $folderB -and (Get-CcBody $j) -eq 'say hi from a picked folder') "Send made a Claude new-chat job in the picked folder, with the name and the prompt: $($j.state) '$($j.title)' $($j.cwd)"
    # a folder dropped with the form shut opens it as its folder; a file dropped with the form shut is turned away
    $shut = (Get-ConsoleText 'compose') -eq 'none'
    Send-ConsoleDrive "drop $folderA"
    $d2 = (Get-ConsoleText 'draft') | ConvertFrom-Json
    Assert-Console $id ($shut -and ((Get-ConsoleText 'compose') -split "`t")[0] -eq 'new' -and (Get-ConsoleText 'folder') -eq $folderA -and $d2.newCwd -eq $folderA) "a folder dropped with the form shut ($shut) opens it as its folder: box [$(Get-ConsoleText 'folder')]"
    Send-ConsoleDrive "click newin:$folderA"
    $loose = New-CcFile 'loose.txt' 'no form to go with'
    Send-ConsoleDrive "drop $loose"
    Assert-Console $id ((Get-ConsoleText 'compose') -eq 'none' -and (Get-ConsoleText 'status') -eq 'press a project''s + first: a file goes with a new chat''s prompt' -and (Get-ConsoleText 'status-tone') -eq 'warn' -and -not (Get-ConsoleText 'staged')) "a file dropped with the form shut is turned away: [$(Get-ConsoleText 'status')]"
    Write-ConsoleHand $id 'the real Windows folder picker (modal, the console under it) and a real claude starting the chat stay by hand; the job runs on the stand-in in console-send.3'
}

Add-ConsoleScenario 'console-attach.1' 'a file, 20 files and a folder dropped (each path in the log), the warning past ten, the x leaving them out, a screenshot paste, Ctrl+Enter - the run reads both files' {
    $id = 'console-attach.1'
    $null = New-CcBox 'attach63'
    $chat = New-CcChat -Title 'attach chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $rec = Get-CcDir 'rec'
    $warn = 'that is a lot for one run - every file costs context, and usage'
    $one = New-CcFile 'one.txt' 'the first file says: apples'
    $bulk = @(1..20 | ForEach-Object { New-CcFile ('bulk{0:00}.txt' -f $_) "bulk file $_" })
    $folder = Join-Path (Get-CcDir 'files') 'afolder'
    $null = New-Item -ItemType Directory -Force $folder
    $shot = Join-Path (Get-CcDir 'files') 'shot.png'
    New-CcPng $shot
    $seam = Join-Path (Get-CcDir 'files') 'clip-seam.json'
    $p = Start-CcConsole @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' }
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "set folder $($chat.Cwd)"
    Send-ConsoleDrive "drop $one"
    $c1 = Wait-CcCopied 1
    Send-ConsoleDrive (($bulk | ForEach-Object { "drop $_" }) -join "`n")
    $c21 = Wait-CcCopied 21 40000
    Send-ConsoleDrive "drop $folder"
    $log = Get-ConsoleLog
    $missing = @(@($one) + $bulk + @($folder) | Where-Object { $log -notmatch [regex]::Escape("console: dropped $_") })
    Assert-Console $id ($c1 -and $c21 -and $missing.Count -eq 0) "a file, 20 files and a folder dropped: each path is in the console's log ($($missing.Count) missing), 21 chips copied: $(@(Get-CcStaged).Count)"
    Assert-Console $id ((Get-ConsoleText 'folder') -eq $folder -and @(Get-CcStaged).Count -eq 21 -and (Get-ConsoleText 'staged-warn') -eq $warn) "the folder is the new chat's folder and no chip, and past ten files the chips warn: [$(Get-ConsoleText 'folder')] [$(Get-ConsoleText 'staged-warn')]"
    Send-ConsoleDrive "set folder $($chat.Cwd)"
    $chips = @(Get-CcStaged)
    $keys = @($chips | ForEach-Object { Get-CcStageKey $_[2] })
    Send-ConsoleDrive ((10..20 | ForEach-Object { "click unstage:$($keys[$_])" }) -join "`n")
    $ten = Wait-ConsoleFor { @(Get-CcStaged).Count -eq 10 } 8000
    Assert-Console $id ($ten -and (Get-ConsoleText 'staged-warn') -eq '' -and [IO.File]::Exists($bulk[0])) "the x on 11 chips leaves ten, the warning goes, the originals stay: $(@(Get-CcStaged).Count) chips"
    Send-ConsoleDrive ((2..9 | ForEach-Object { "click unstage:$($keys[$_])" }) -join "`n")
    $two = Wait-ConsoleFor { @(Get-CcStaged).Count -eq 2 } 8000
    # the screenshot, as the Snipping Tool's PNG on the clipboard: the seam stands in for it
    Write-ConsoleUtf8 $seam (ConvertTo-Json @{ png = $shot } -Compress)
    Send-ConsoleDrive "clip $seam"
    $null = Move-CcTo 'prompt'
    Send-ConsoleDrive 'key ctrl+v'
    $c3 = Wait-CcCopied 3
    $s = @(Get-CcStaged)
    Assert-Console $id ($two -and $c3 -and (Get-ConsoleText 'paste') -eq 'png' -and $s[2][0] -like 'clip.png (*' -and (Test-CcPngOf $s[2][2] 6 4)) "the screenshot is a clip.png chip, written as it is: $(($s | ForEach-Object { $_[0] }) -join ', ')"
    # two files left (one.txt and bulk01 - drop the second for a name that is plain)
    $keyBulk = Get-CcStageKey $s[1][2]
    Send-ConsoleDrive "click unstage:$keyBulk"
    Send-ConsoleDrive 'set prompt which fruit does the file name, and what does the picture show?'
    $null = Move-CcTo 'prompt'
    Send-ConsoleDrive 'key ctrl+enter'
    $null = Wait-ConsoleFor { (Get-ConsoleText 'send') -like 'native*' } 40000
    $null = Wait-CcStep
    $j = Get-CcJobs | Select-Object -First 1
    $att = if ($j) { Join-Path $script:CS.Data "queue\$($j.id)" } else { '' }
    $have = if ($att -and (Test-Path -LiteralPath $att)) { @(Get-ChildItem -LiteralPath $att -File | ForEach-Object { $_.Name } | Sort-Object) } else { @() }
    Assert-Console $id ($j -and ($have -join ',') -eq 'clip.png,one.txt' -and -not (Get-ConsoleText 'staged')) "Ctrl+Enter sent the two files in the job's folder and emptied the chips: [$($have -join ',')]"
    $out = Invoke-CcWatcher @{ FAKE_RECORD = $rec; FAKE_NEW_CHAT = '1' }
    $j2 = Get-CcJob $j.id
    $in = Get-CcStdin $rec
    Assert-Console $id ($j2.state -eq 'done' -and $in -match 'one\.txt' -and $in -match 'clip\.png' -and $in -match 'which fruit') "the run (the stand-in) was given a prompt that names both files: state $($j2.state) $(if ($j2.state -ne 'done') { $out })"
    Write-ConsoleHand $id 'a real Win+Shift+S bitmap, a real Explorer OLE drag of the files, and a real claude answering about both files stay by hand'
}

Add-ConsoleScenario 'console-attach.2' 'the clipboard kinds (via the clip seam) - an Explorer file copy, the Snipping Tool PNG, a bare bitmap, Excel cells (text and picture), nothing - read by the console on Ctrl+V in the order the code gives' {
    $id = 'console-attach.2'
    $null = New-CcBox 'clip150'
    $chat = New-CcChat -Title 'clip chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $f1 = New-CcFile 'copied1.txt' 'copied in Explorer, one'
    $f2 = New-CcFile 'copied2.txt' 'copied in Explorer, two'
    $pngf = Join-Path (Get-CcDir 'files') 'snip.png'
    $bmpf = Join-Path (Get-CcDir 'files') 'bare.bmp'
    New-CcPng $pngf 40 30
    New-CcBmp $bmpf 40 30
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    $null = Move-CcTo 'prompt'
    # an Explorer copy: files, and the file names as text as well - the files win
    Set-CcClipSeam @{ files = @($f1, $f2); text = $true }
    Send-ConsoleDrive 'key ctrl+v'
    $null = Wait-CcCopied 2
    $s = @(Get-CcStaged)
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'files 2' -and $s.Count -eq 2 -and $s[0][0] -like 'copied1.txt (*' -and $s[1][0] -like 'copied2.txt (*' -and [IO.File]::ReadAllText($s[1][2]) -eq 'copied in Explorer, two' -and (Get-ConsoleText 'prompt') -eq '') "files: both files are chips, copied, and the box got no text: paste [$(Get-ConsoleText 'paste')] $(($s | ForEach-Object { $_[0] }) -join ', ')"
    # the Snipping Tool: a PNG, no text
    Set-CcClipSeam @{ png = $pngf }
    Send-ConsoleDrive 'key ctrl+v'
    $null = Wait-CcCopied 3
    $s = @(Get-CcStaged)
    $png = $s | Where-Object { $_[0] -like 'clip*.png*' } | Select-Object -First 1
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'png' -and $png -and (Test-CcPngOf $png[2] 40 30)) "the Snipping Tool's PNG is a clip.png chip, a 40x30 PNG: paste [$(Get-ConsoleText 'paste')] $(if ($png) { $png[0] })"
    # a bare bitmap: the DIB, encoded to a PNG
    $before = @(Get-CcStaged).Count
    Set-CcClipSeam @{ bmp = $bmpf }
    Send-ConsoleDrive 'key ctrl+v'
    $null = Wait-CcCopied ($before + 1)
    $s = @(Get-CcStaged)
    $bm = $s | Select-Object -Last 1
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'bitmap' -and $s.Count -eq $before + 1 -and $bm -and $bm[0] -like 'clip*.png*' -and (Test-CcPngOf $bm[2] 40 30)) "a bare picture is encoded to a PNG chip of its size: paste [$(Get-ConsoleText 'paste')] $(if ($bm) { $bm[0] })"
    # Excel cells: text and a picture of the cells - text wins, so no picture is staged
    $before = @(Get-CcStaged).Count
    Set-CcClipSeam @{ text = $true; png = $pngf }
    Send-ConsoleDrive 'key ctrl+v'
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'text' -and @(Get-CcStaged).Count -eq $before) "Excel's cells (text and a picture) are read as text, not as their picture: paste [$(Get-ConsoleText 'paste')] chips $(@(Get-CcStaged).Count) of $before"
    # nothing on the clipboard
    Set-CcClipSeam @{}
    Send-ConsoleDrive 'key ctrl+v'
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'nothing' -and @(Get-CcStaged).Count -eq $before) "an empty clipboard is nothing: [$(Get-ConsoleText 'paste')]"
    Write-ConsoleHand $id 'the real clipboard read (the exact formats a real Explorer copy, Win+Shift+S and Excel put there), plain text landing in the box from it, and a Ctrl+V typed on a real keyboard stay by hand: the seam builds the same Clip through the same order, never from the real clipboard'
}

Add-ConsoleScenario 'console-compose.1' 'files dropped on the prompt become chips (a big file shows copying), a folder dropped on New chat is its folder box' {
    $id = 'console-compose.1'
    $null = New-CcBox 'drop245'
    $chat = New-CcChat -Title 'drop chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $small = New-CcFile 'small.txt' 'small'
    $big = Join-Path (Get-CcDir 'files') 'big.bin'
    $null = New-Item -ItemType Directory -Force (Get-CcDir 'files')
    [IO.File]::WriteAllBytes($big, (New-Object byte[] (6 * 1024 * 1024)))
    $folder = Join-Path (Get-CcDir 'work') 'dropped-folder'
    $null = New-Item -ItemType Directory -Force $folder
    $p = Start-CcConsole @{ CHATQ_CONSOLE_COPY_SLOW = '2500' }
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "drop $big"
    $s1 = @(Get-CcStaged)
    Assert-Console $id ($s1.Count -eq 1 -and $s1[0][0] -like 'big.bin*copying') "a big file shows copying on its chip while it is copied: [$($s1[0][0])]"
    Send-ConsoleDrive "drop $small"
    $done = Wait-CcCopied 2
    $s2 = @(Get-CcStaged)
    Assert-Console $id ($done -and $s2[0][0] -like 'big.bin (*)' -and $s2[0][0] -notlike '*copying*' -and $s2[1][0] -eq 'small.txt (1 KB)' -and (Get-Item -LiteralPath $s2[0][2]).Length -eq 6MB) "both are chips once copied, the copy whole: $(($s2 | ForEach-Object { $_[0] }) -join ', ')"
    Send-ConsoleDrive "drop $folder"
    $dr = (Get-ConsoleText 'draft') | ConvertFrom-Json
    Assert-Console $id ((Get-ConsoleText 'folder') -eq $folder -and $dr.newCwd -eq $folder -and $dr.target.Kind -eq 'new') "a folder dropped on New chat is its folder box and the draft's folder: [$(Get-ConsoleText 'folder')]"
    Write-ConsoleHand $id 'a real OLE drag from Explorer (the winit drop target taking the paths) stays by hand: the drive line drop <path> is what winit hands the console'
}

Add-ConsoleScenario 'console-compose.2' 'Ctrl+V of a picture, of files and of text through the clipboard seam makes the chips (clip.png, files) or leaves the box the text' {
    $id = 'console-compose.2'
    $null = New-CcBox 'paste246'
    $chat = New-CcChat -Title 'paste chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $f = New-CcFile 'pasted.txt' 'pasted file'
    $png = Join-Path (Get-CcDir 'files') 'shot.png'
    New-CcPng $png
    $seam = Join-Path (Get-CcDir 'files') 'seam.json'
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    $null = Move-CcTo 'prompt'
    Write-ConsoleUtf8 $seam (ConvertTo-Json @{ png = $png } -Compress)
    Send-ConsoleDrive "clip $seam"
    Send-ConsoleDrive 'key ctrl+v'
    $null = Wait-CcCopied 1
    $s = @(Get-CcStaged)
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'png' -and $s.Count -eq 1 -and $s[0][0] -like 'clip.png (*' -and (Test-CcPngOf $s[0][2] 6 4)) "a picture on the clipboard is a clip.png chip: $(($s | ForEach-Object { $_[0] }) -join ', ')"
    Write-ConsoleUtf8 $seam (ConvertTo-Json @{ files = @($f) } -Compress)
    Send-ConsoleDrive 'key ctrl+v'
    $null = Wait-CcCopied 2
    $s = @(Get-CcStaged)
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'files 1' -and $s.Count -eq 2 -and $s[1][0] -like 'pasted.txt (*') "copied files are chips: paste [$(Get-ConsoleText 'paste')] $(($s | ForEach-Object { $_[0] }) -join ', ')"
    Write-ConsoleUtf8 $seam (ConvertTo-Json @{ text = $true } -Compress)
    Send-ConsoleDrive 'key ctrl+v'
    Assert-Console $id ((Get-ConsoleText 'paste') -eq 'text' -and @(Get-CcStaged).Count -eq 2) "text is the box's own paste, no chip: paste [$(Get-ConsoleText 'paste')]"
    Write-ConsoleHand $id 'what a real Snipping Tool and a real Explorer put on the clipboard stay by hand (console-attach.2 goes through the clip seam too: no scenario here touches the real clipboard)'
}

Add-ConsoleScenario 'console-compose.3' 'closed mid-sentence with a file attached, the console opened again has the new chat''s form, folder, text and file (and after a crash, the draft that was saved)' {
    $id = 'console-compose.3'
    $null = New-CcBox 'draft253'
    $chat = New-CcChat -Title 'draft chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $f = New-CcFile 'kept.txt' 'a file that must survive'
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Send-ConsoleDrive "set folder $($chat.Cwd)"
    Send-ConsoleDrive 'set prompt half of a sentence and'
    Send-ConsoleDrive "drop $f"
    $null = Wait-CcCopied 1
    $staged1 = (@(Get-CcStaged))[0][2]
    Close-CcConsole $p
    $ended = $p.WaitForExit(10000)
    if (-not $ended) { Stop-ConsoleProc $p }
    $d = Get-CcDraft
    Assert-Console $id ($d -and $d.text -eq 'half of a sentence and' -and $d.target.Kind -eq 'new' -and $d.newCwd -eq $chat.Cwd -and @($d.files).Count -eq 1 -and $d.files[0].Name -eq 'kept.txt') "the draft on disk has the new chat, its folder, the text and the file: text [$($d.text)] target $($d.target.Kind) folder $($d.newCwd) files $(@($d.files).Count)"
    $p = Start-CcConsole -KeepDraft
    $null = Wait-CcIndex 1
    $st = @(Get-CcStaged)
    Assert-Console $id ((Get-ConsoleText 'prompt') -eq 'half of a sentence and' -and ((Get-ConsoleText 'compose') -split "`t")[0] -eq 'new' -and (Get-ConsoleText 'folder') -eq $chat.Cwd -and $st.Count -eq 1 -and $st[0][0] -like 'kept.txt (*' -and $st[0][2] -eq $staged1 -and [IO.File]::ReadAllText($st[0][2]) -eq 'a file that must survive') "opened again: the form is open with the folder, the text is back and the file is a chip, its copy intact: compose [$(Get-ConsoleText 'compose')] folder [$(Get-ConsoleText 'folder')] chips $($st.Count)"
    # a crash: the draft saved a second after the last change is what is there
    Send-ConsoleDrive 'set prompt typed after the reopen'
    Start-Sleep -Milliseconds 1800
    Send-ConsoleDrive 'panic'
    $died = $p.WaitForExit(10000)
    $p = Start-CcConsole -KeepDraft
    $null = Wait-CcIndex 1
    Assert-Console $id ($died -and (Get-ConsoleText 'prompt') -eq 'typed after the reopen' -and @(Get-CcStaged).Count -eq 1) "after the console failed (panic) a second after typing, the text and the file are back: exit $($p.ExitCode) text [$(Get-ConsoleText 'prompt')]"
    Write-ConsoleHand $id 'restarting the overlay host itself (a separate process from the console) while the console is closed stays by hand; the console state is a file, so it does not depend on the host'
}

Add-ConsoleScenario 'console-compose.4' 'typing stays quick while the collector rewrites a 400-row snapshot every few hundred ms (150 type lines, a key each, all reach the box and the window keeps painting; real typing stays by hand)' {
    $id = 'console-compose.4'
    $null = New-CcBox 'smooth254'
    $chat = New-CcChat -Title 'typing chat'
    foreach ($i in 1..400) {
        $script:CS.Rows.Add([ordered]@{ key = "s:load-$i"; kind = 'session'; status = 'idle'; provider = 'claude'; sessionId = "load-$i"; title = "load chat $i"; project = 'live'; stateText = 'idle'
                since = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - 60000; cwd = $chat.Cwd; where = 'here' })
    }
    Write-CcIndex $chat
    Write-ConsoleSnap
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    # the 400 rows are listed only for a search
    Send-ConsoleDrive 'set search load chat'
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    $null = Move-CcTo 'prompt'
    $n = 150
    $paints0 = [int](Get-ConsoleText 'paints')
    $sw = [Diagnostics.Stopwatch]::StartNew()
    # the drive's type, a line a key, under the same snapshot load
    Send-ConsoleDrive 'focus prompt'
    $lines = foreach ($i in 1..$n) { 'type x' }
    $sw.Restart()
    for ($i = 0; $i -lt $n; $i += 25) { Send-ConsoleDrive ($lines[$i..($i + 24)] -join "`n"); Write-ConsoleSnap }
    # wait on the condition (a generous deadline), not a time bound: a loaded PC only makes it slower
    $reached = Wait-ConsoleFor { (Get-ConsoleText 'prompt').Length -eq $n } 60000
    $len = (Get-ConsoleText 'prompt').Length
    $ms = $sw.ElapsedMilliseconds
    Start-Sleep -Milliseconds 600
    $paints1 = [int](Get-ConsoleText 'paints')
    Assert-Console $id ($reached -and $len -eq $n -and $paints1 -gt $paints0) "$n typed keys under a 400-row snapshot load all reached the box ($len characters, $ms ms) and the window kept painting: $($paints1 - $paints0) paints"
    Write-ConsoleHand $id 'how smooth typing feels to a person, with the real collector running and a real keyboard, and any speed bound, stay by hand: this asserts every typed key is taken and the window still paints under the same snapshot load'
}

Add-ConsoleScenario 'console-compose.5' 'a file dropped on a console that is minimized (covered), on the prompt and on New chat folder box, is taken without the console coming to the front' {
    $id = 'console-compose.5'
    $null = New-CcBox 'cover308'
    $chat = New-CcChat -Title 'cover chat'
    Write-CcIndex $chat
    Write-ConsoleSnap
    $f = New-CcFile 'under.txt' 'dropped on a covered console'
    $folder = Join-Path (Get-CcDir 'work') 'cover-folder'
    $null = New-Item -ItemType Directory -Force $folder
    $p = Start-CcConsole
    $null = Wait-CcIndex 1
    Send-ConsoleDrive "click newin:$($chat.Cwd)"
    Minimize-ConsoleWindow $p
    $null = Wait-ConsoleFor { (Get-ConsoleWindow $p).Iconic } 4000
    $fg0 = [CcWin]::GetForegroundWindow()
    Send-ConsoleDrive "drop $f"
    $c = Wait-CcCopied 1
    Send-ConsoleDrive "drop $folder"
    $w = Get-ConsoleWindow $p
    $fg1 = [CcWin]::GetForegroundWindow()
    Assert-Console $id ($c -and (Get-ConsoleText 'folder') -eq $folder) "the file is a chip and the folder is the new chat's folder: chips $(@(Get-CcStaged).Count) folder [$(Get-ConsoleText 'folder')]"
    Assert-Console $id ($w.Iconic -and $fg0 -eq $fg1) "the covered console stayed minimized and the foreground window did not change ($fg0 -> $fg1): iconic $($w.Iconic)"
    Write-ConsoleHand $id 'a real Explorer window dropping onto the covered console with the real mouse stays by hand'
}

exit (Invoke-ConsoleScenarios -Name 'console-compose' -Only $Only -List:$List -Exe $Exe)
