<#
Kit for the console scenarios of tests/live (dot-sourced, never run): the
native Slint console, `chatq-overlay.exe --console <data> --host-pid <pid>
--open show|quiet`, started cloaked and never in front on a sandbox data
folder, driven through CHATQ_CONSOLE_DRIVE and read back through `text <id>`,
console-ui.json, overlay-cmd and its log. It stands in for the by-hand steps of
TESTING.md's console sections (the Slint console, docs/console-slint-spec.md).
The rules of the drive file are those of [Shell.poll_drive](native/overlay/src/console/mod.rs)
and its grammar is [drive.parse](native/overlay/src/console/drive.rs); the
pattern is tests/m9/console-loopback.ps1, which this is the reusable half of.

A scenario file:

    param([string[]]$Only, [switch]$List, [string]$Exe)
    . (Join-Path $PSScriptRoot 'console-kit.ps1')
    Add-ConsoleScenario 'smoke.1' 'what it proves, one line' {
        $null = New-ConsoleSandbox 'one'
        $c = New-ConsoleChat -Title 'first chat'
        Write-ConsoleSnap
        $p = Start-ConsoleProc
        $null = Wait-ConsoleUi $p
        Send-ConsoleDrive 'set prompt hello'
        Assert-Console 'smoke.1' ((Get-ConsoleText 'prompt') -eq 'hello') 'prompt read back'
        Send-ConsoleLine $p 'back'
        Assert-Console 'smoke.1' ($p.WaitForExit(10000) -and (Test-ConsoleStopped $p 'back')) (Get-ConsoleLog)
    }
    exit (Invoke-ConsoleScenarios -Name 'my-script' -Only $Only -List:$List -Exe $Exe)

Every run is sandboxed under <repo>/data/live/<name>/<box>/data (a folder named
data: the console takes its parent for the repo root), the claude and codex
homes and the user profile pointed into it, the Open and Watch seams on files
there: no real claude, VS Code or watcher is started. Only the processes it
started are stopped. The file is pure ASCII and runs in Windows PowerShell 5.1
and pwsh 7.
#>
$ErrorActionPreference = 'Stop'

$script:ConsoleRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$script:ConsoleExe = $null
$script:ConsoleName = 'console'
$script:ConsolePass = 0
$script:ConsoleFail = 0
$script:ConsoleHand = 0
$script:ConsoleScenarios = [Collections.Generic.List[object]]::new()
$script:ConsoleStarted = [Collections.Generic.List[object]]::new()
# the sandbox in use (New-ConsoleSandbox): Data, Drive, Cmd, Ui, Home, Rows, Header, Counts, Config, Host
$script:CS = $null
# the snapshot is kept new while the kit waits (a feed older than a few seconds is stale to the console)
$script:ConsoleKeepSnap = $true
$script:ConsoleSnapN = 0

# --- the windows, as Windows has them: read, and sent a close; never an input
if (-not ('ConsoleWin' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ConsoleWin {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool ShowWindowAsync(IntPtr h, int how);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int v, int size);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    // the biggest shown top-level window of a process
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
    public static bool Iconic(IntPtr h) { return IsIconic(h); }
    public static bool Cloaked(IntPtr h) { int v; return DwmGetWindowAttribute(h, 14, out v, 4) == 0 && v != 0; }
    public static void Minimize(IntPtr h) { ShowWindowAsync(h, 7); }
    public static void Close(IntPtr h) { PostMessageW(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
    public static int[] Rect(IntPtr h) { RECT r; GetWindowRect(h, out r); return new[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top }; }
}
'@
}

# --- reporting: PASS / FAIL / HAND, one line each, then the totals
function Assert-Console([string]$Id, [bool]$Ok, [string]$Detail = '') {
    if ($Ok) { $script:ConsolePass++; Write-Host "PASS $Id : $Detail" } else { $script:ConsoleFail++; Write-Host "FAIL $Id : $Detail" }
}
function Write-ConsoleHand([string]$Id, [string]$Text) {
    $script:ConsoleHand++
    Write-Host "HAND $Id : $Text"
}

# --- the exe: built into its own target dir, never the launcher's
function Resolve-ConsoleExe([string]$Exe = '') {
    if ($Exe) { return [IO.Path]::GetFullPath($Exe) }
    $t = Join-Path $script:ConsoleRoot 'native\overlay\target\live'
    $exe = Join-Path $t 'release\chatq-overlay.exe'
    $stale = $true
    if ([IO.File]::Exists($exe)) {
        $built = (Get-Item -LiteralPath $exe).LastWriteTimeUtc
        # the Cargo.tomls too: a version bump alone must rebuild, or the
        # helper step refuses the exe ("version 1.3.23 is not 1.3.22")
        $newer = Get-ChildItem -LiteralPath (Join-Path $script:ConsoleRoot 'native\overlay\src'), (Join-Path $script:ConsoleRoot 'native\overlay\collect\src'), (Join-Path $script:ConsoleRoot 'native\overlay\Cargo.toml'), (Join-Path $script:ConsoleRoot 'native\overlay\collect\Cargo.toml') -Recurse -File -ErrorAction SilentlyContinue |
            Where-Object { $_.LastWriteTimeUtc -gt $built } | Select-Object -First 1
        $stale = [bool]$newer
    }
    if ($stale) {
        & cargo build --release --manifest-path (Join-Path $script:ConsoleRoot 'native\overlay\Cargo.toml') --config (Join-Path $script:ConsoleRoot 'native\.cargo\config.toml') --target-dir $t -p chatq-overlay -j 4
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    }
    $exe
}

# --- the sandbox: <repo>/data/live/<script>/<box>/data, wiped at start
function New-ConsoleSandbox([string]$Box = 'box') {
    $base = Join-Path $script:ConsoleRoot ('data\live\' + $script:ConsoleName + '\' + $Box)
    if (Test-Path -LiteralPath $base) { Remove-Item -LiteralPath $base -Recurse -Force }
    $data = Join-Path $base 'data'
    $home1 = Join-Path $data 'home'
    New-Item -ItemType Directory -Force $data, $home1, (Join-Path $data 'queue'), (Join-Path $data 'logs'), (Join-Path $data 'claude\projects\live'), (Join-Path $data 'codex') | Out-Null
    $script:CS = @{
        Box = $Box; Base = $base; Data = $data; Home = $home1
        Drive = Join-Path $data 'drive'; Cmd = Join-Path $data 'overlay-cmd'; Ui = Join-Path $data 'console-ui.json'
        State = Join-Path $data 'console-state.json'
        Rows = [Collections.Generic.List[object]]::new(); Header = @{}; Counts = @{}; Config = @{}
        Windows = @()
        OpenSeam = Join-Path $data 'open-seam.txt'; WatchSeam = Join-Path $data 'watch-seam.txt'
        Host = $null; Sid = [guid]::NewGuid().ToString()
    }
    $script:ConsoleSnapN = 0
    $script:CS
}
function Write-ConsoleUtf8([string]$Path, [string]$Text) {
    New-Item -ItemType Directory -Force (Split-Path $Path) | Out-Null
    [IO.File]::WriteAllText($Path, $Text, [Text.UTF8Encoding]::new($false))
}

# overlay.json as the headless host writes it (Invoke-ChatOverlayCollectLoop); $AgeMs old
function Write-ConsoleSnap([int]$AgeMs = 0) {
    $script:ConsoleSnapN++
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - $AgeMs
    $snap = [ordered]@{
        schema = 1; version = '0.0.0'; pid = $PID; at = $now; header = $script:CS.Header; counts = $script:CS.Counts; config = $script:CS.Config
        commands = @(); rows = @($script:CS.Rows.ToArray()); recent = @(); recentMore = @(); events = @()
        ui = [ordered]@{ spin = $false; console = $false; closing = $false; script = ''; claudeHome = (Join-Path $script:CS.Data 'claude'); tabs = @() }
    }
    # the VS Code windows, only where a scenario names some: one with nothing queued is a bare heading of the queue
    if ($script:CS.Windows.Count) { $snap.ui.windows = @($script:CS.Windows) }
    $tmp = Join-Path $script:CS.Data 'overlay.json.tmp'
    [IO.File]::WriteAllText($tmp, (ConvertTo-Json $snap -Depth 8 -Compress))
    Move-Item -LiteralPath $tmp (Join-Path $script:CS.Data 'overlay.json') -Force
}

# a chat in the sandbox: a transcript under claude\projects\live and its snapshot row (key s:<id>, or c:<id> for -Kind cutoff)
function New-ConsoleChat([string]$Title = 'a chat', [string]$Id = '', [string]$Kind = 'session', [string]$Status = 'idle', [hashtable]$More = @{}) {
    if (-not $Id) { $Id = [guid]::NewGuid().ToString() }
    $line = (@{ type = 'user'; sessionId = $Id; cwd = $script:CS.Data; message = @{ role = 'user'; content = 'a prompt' } } | ConvertTo-Json -Compress) + "`n"
    $file = Join-Path $script:CS.Data "claude\projects\live\$Id.jsonl"
    Write-ConsoleUtf8 $file $line
    $pre = if ($Kind -eq 'cutoff') { 'c' } else { 's' }
    $row = [ordered]@{
        key = "${pre}:$Id"; kind = $Kind; status = $Status; provider = 'claude'; sessionId = $Id; title = $Title; project = 'live'; stateText = $Status
        since = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - 60000; cwd = $script:CS.Data; where = 'here'
    }
    foreach ($k in $More.Keys) { $row[$k] = $More[$k] }
    $script:CS.Rows.Add($row)
    [pscustomobject]@{ Id = $Id; Key = $row.key; Title = $Title; Path = $file; Row = $row }
}

# a job file in the queue folder (+ its prompt file when -Prompt is given)
function New-ConsoleJob([hashtable]$Job, [string]$Prompt = '') {
    $dir = Join-Path $script:CS.Data 'queue'
    if ($Prompt) {
        $Job.promptFile = "$($Job.id).prompt.md"
        Write-ConsoleUtf8 (Join-Path $dir $Job.promptFile) ($Prompt + "`n")
    }
    Write-ConsoleUtf8 (Join-Path $dir "$($Job.id).json") (ConvertTo-Json ([pscustomobject]$Job) -Depth 5)
}

# chat-index.csv as the loader writes it; the file stamped $Written
function Write-ConsoleIndex([string[]]$Titles, [datetime]$Written = [datetime]::Now, [string[]]$Ids = @()) {
    $rows = for ($i = 0; $i -lt $Titles.Count; $i++) {
        [pscustomobject][ordered]@{
            Provider = 'claude'; Path = "C:\nowhere\r$i.jsonl"; Size = 10; Mtime = 1; Id = $(if ($Ids.Count -gt $i) { $Ids[$i] } else { "recent-$i" }); Title = $Titles[$i]; Titled = 'False'; Group = 'g'
            Cwd = 'C:\nowhere'; NoCwd = 'False'; Hidden = 'False'; When = ([datetime]::UtcNow.AddHours(-3 - $i).ToString('o')); First = ''; Last = ''
        }
    }
    $f = Join-Path $script:CS.Data 'chat-index.csv'
    if ($PSVersionTable.PSVersion.Major -ge 6) { $rows | Export-Csv -LiteralPath $f -Encoding UTF8 } else { $rows | Export-Csv -LiteralPath $f -NoTypeInformation -Encoding UTF8 }
    (Get-Item -LiteralPath $f).LastWriteTime = $Written
}

# --- waiting, keeping the snapshot new
function Wait-ConsoleFor([scriptblock]$Ok, [int]$Ms = 5000) {
    $t = [Diagnostics.Stopwatch]::StartNew()
    $last = -1
    while (-not (& $Ok) -and $t.ElapsedMilliseconds -lt $Ms) {
        Start-Sleep -Milliseconds 100
        $s = [int]($t.ElapsedMilliseconds / 1000)
        if ($script:ConsoleKeepSnap -and $script:CS -and $s -ne $last) { $last = $s; Write-ConsoleSnap }
    }
    [bool](& $Ok)
}

# --- the readbacks
# console-ui.json, the console's word (pid, at, shown, underWay, events, request)
function Get-ConsoleUi { try { [IO.File]::ReadAllText($script:CS.Ui) | ConvertFrom-Json } catch { $null } }
function Wait-ConsoleUi($P, [bool]$Shown = $true, [int]$Ms = 15000) {
    Wait-ConsoleFor { $w = Get-ConsoleUi; $w -and $w.pid -eq $P.Id -and [bool]$w.shown -eq $Shown } $Ms
}
# overlay-cmd: the verbs the console wrote for the host (one line each). Opened to share: a plain read shuts the console
# out for as long as it takes, and the verb it was writing is lost
function Get-ConsoleCmd {
    if (-not [IO.File]::Exists($script:CS.Cmd)) { return '' }
    $s = [IO.File]::Open($script:CS.Cmd, 'Open', 'Read', 'ReadWrite, Delete')
    try { ([IO.StreamReader]::new($s)).ReadToEnd() } finally { $s.Dispose() }
}
# how many overlay-cmd lines end in the verb text (e.g. "continue c:<id>")
function Get-ConsoleVerbs([string]$Verb) { @((Get-ConsoleCmd) -split "`n" | Where-Object { $_ -match " $([regex]::Escape($Verb))\s*$" }).Count }
# the console's own log, read while it still writes it
function Get-ConsoleLog {
    $f = Join-Path $script:CS.Data 'logs\overlay-console.log'
    if (-not [IO.File]::Exists($f)) { return '' }
    $s = [IO.File]::Open($f, 'Open', 'Read', 'ReadWrite, Delete')
    try { ([IO.StreamReader]::new($s)).ReadToEnd() } finally { $s.Dispose() }
}
# the stop line: `console <pid> stopped (<why>)`, why = eof | host | back | failed | running
function Test-ConsoleStopped($P, [string]$Why) { (Get-ConsoleLog) -match "console $($P.Id) stopped \($Why\)" }

# a drive line (or several, one per line), written whole by a rename so the console never reads half;
# File.Exists, not Test-Path, which throws access denied while the console takes the file away
function Send-ConsoleDrive([string]$Line) {
    $d = $script:CS.Drive
    $null = Wait-ConsoleFor { -not [IO.File]::Exists($d) }
    $tmp = "$d.tmp"
    [IO.File]::WriteAllText($tmp, $Line)
    Move-Item -LiteralPath $tmp $d -Force
    $null = Wait-ConsoleFor { -not [IO.File]::Exists($d) }
    Start-Sleep -Milliseconds 300
}
# an element's text, as `text <id>` has the console write it to <data>\drive-text\<id>.txt
function Get-ConsoleText([string]$Id) {
    $f = Join-Path $script:CS.Data "drive-text\$Id.txt"
    Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue
    Send-ConsoleDrive "text $Id"
    $null = Wait-ConsoleFor { [IO.File]::Exists($f) } 3000
    if (-not [IO.File]::Exists($f)) { Send-ConsoleDrive "text $Id"; $null = Wait-ConsoleFor { [IO.File]::Exists($f) } 6000 }
    try { [IO.File]::ReadAllText($f) } catch { $null }
}
# a text of tab-separated lines, as arrays
function Get-ConsoleRows([string]$Id) { @((Get-ConsoleText $Id) -split "`n" | Where-Object { $_ } | ForEach-Object { , @($_ -split "`t") }) }
# a text of whole numbers ("l t r b"), as ints
function Get-ConsoleInts([string]$Id) { @((Get-ConsoleText $Id) -split ' ' | ForEach-Object { [int]$_ }) }
# a control's rect in the window's logical pixels, as `text zones` lists them
function Get-ConsoleZone([string]$Name) {
    foreach ($l in ((Get-ConsoleText 'zones') -split "`n")) {
        $f = $l.Trim() -split ' '
        if ($f[0] -eq $Name) { return [pscustomobject]@{ X = [double]$f[1]; Y = [double]$f[2]; W = [double]$f[3]; H = [double]$f[4] } }
    }
}
# a pointer drive line at a point of the window
function Get-ConsolePointer([string]$Kind, [double]$X, [double]$Y) { 'pointer {0} {1} {2}' -f $Kind, [int][Math]::Round($X), [int][Math]::Round($Y) }

# the console's window as Windows has it: hwnd, cloaked, iconic, size
function Get-ConsoleWindow($P) {
    $h = [ConsoleWin]::Of($P.Id)
    if ($h -eq [IntPtr]::Zero) { return [pscustomobject]@{ Hwnd = $h; Found = $false; Cloaked = $false; Iconic = $false; Rect = @(0, 0, 0, 0) } }
    [pscustomobject]@{ Hwnd = $h; Found = $true; Cloaked = [ConsoleWin]::Cloaked($h); Iconic = [ConsoleWin]::Iconic($h); Rect = [ConsoleWin]::Rect($h) }
}
function Close-ConsoleWindow($P) { [ConsoleWin]::Close([ConsoleWin]::Of($P.Id)) }
function Minimize-ConsoleWindow($P) { [ConsoleWin]::Minimize([ConsoleWin]::Of($P.Id)) }

# --- the processes
# a process that only lives, for the console to take as its host (--host-pid)
function New-ConsoleHost {
    $psi = [Diagnostics.ProcessStartInfo]::new((Get-Process -Id $PID).Path, '-NoProfile -Command "Start-Sleep -Seconds 900"')
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $h = [Diagnostics.Process]::Start($psi)
    $script:ConsoleStarted.Add($h)
    $h
}
# the draft each console saves as it ends is the next console's to restore; a test that is not about drafts starts with none
function Clear-ConsoleDraft {
    $f = $script:CS.State
    if (-not [IO.File]::Exists($f)) { return }
    try {
        $st = [IO.File]::ReadAllText($f) | ConvertFrom-Json
        if ($st.PSObject.Properties['draft']) { $st.PSObject.Properties.Remove('draft'); Write-ConsoleUtf8 $f (ConvertTo-Json $st -Depth 8 -Compress) }
    } catch { Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue }
}
# a console on the sandbox, driven, its stdin ours. $Extra: more environment (a null value takes a variable away).
# Cloaked, never in front, no tray, no index sync, and the claude / codex homes, the profile, the Open and Watch seams in the sandbox.
function Start-ConsoleProc([string]$Open = 'show', $HostProc = $null, [hashtable]$Extra = @{}, [switch]$KeepDraft) {
    if (-not $script:ConsoleExe) { $script:ConsoleExe = Resolve-ConsoleExe }
    if (-not $HostProc) {
        if (-not $script:CS.Host -or $script:CS.Host.HasExited) { $script:CS.Host = New-ConsoleHost }
        $HostProc = $script:CS.Host
    }
    $psi = [Diagnostics.ProcessStartInfo]::new($script:ConsoleExe, ('--console "{0}" --host-pid {1} --open {2}' -f $script:CS.Data, $HostProc.Id, $Open))
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    foreach ($k in 'CHATQ_CLOAK', 'CHATQ_NOFRONT', 'CHATQ_NOTRAY') { $psi.Environment[$k] = '1' }
    $psi.Environment['CHATQ_CONSOLE_DRIVE'] = $script:CS.Drive
    $psi.Environment['CHATQ_CONSOLE_NOSYNC'] = '1'
    $psi.Environment['CLAUDE_CONFIG_DIR'] = Join-Path $script:CS.Data 'claude'
    $psi.Environment['CODEX_HOME'] = Join-Path $script:CS.Data 'codex'
    $psi.Environment['GEMINI_CLI_HOME'] = Join-Path $script:CS.Data 'gemini-cli'
    $psi.Environment['USERPROFILE'] = $script:CS.Home
    $psi.Environment['CHATQ_CONSOLE_OPEN'] = $script:CS.OpenSeam
    $psi.Environment['CHATQ_CONSOLE_WATCH'] = $script:CS.WatchSeam
    foreach ($k in $Extra.Keys) { if ($null -eq $Extra[$k]) { $null = $psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$Extra[$k] } }
    if (-not $KeepDraft) { Clear-ConsoleDraft }
    Remove-Item -LiteralPath $script:CS.Drive -Force -ErrorAction SilentlyContinue
    $p = [Diagnostics.Process]::Start($psi)
    $script:ConsoleStarted.Add($p)
    # its stdin as UTF-8 with no byte order mark, whatever this shell's encoding
    $p | Add-Member -NotePropertyName In -NotePropertyValue ([IO.StreamWriter]::new($p.StandardInput.BaseStream, [Text.UTF8Encoding]::new($false)))
    $p
}
# a host line to the console's stdin: show, quiet, back, reload, chat <session id>, answer, say dim|warn|error <text>
function Send-ConsoleLine($P, [string]$Line) { $P.In.WriteLine($Line); $P.In.Flush() }
# ends it the way its host does: stdin closed (the stop line says eof)
function Stop-ConsoleProc($P) {
    if (-not $P.HasExited) { try { $P.StandardInput.Close() } catch { } ; $null = $P.WaitForExit(10000) }
}
# every process the kit started, killed (a console still up, the stand-in hosts)
function Stop-ConsoleAll {
    foreach ($p in $script:ConsoleStarted) { try { if (-not $p.HasExited) { $p.Kill() } } catch { } }
    $script:ConsoleStarted.Clear()
}

# --- the runner
function Add-ConsoleScenario([string]$Id, [string]$What, [scriptblock]$Body) {
    $script:ConsoleScenarios.Add([pscustomobject]@{ Id = $Id; What = $What; Body = $Body })
}
# runs the scenarios (-Only: ids; none = all; -List prints them) and returns the FAIL count, for `exit`
function Invoke-ConsoleScenarios([string]$Name, [string[]]$Only = @(), [switch]$List, [string]$Exe = '') {
    $script:ConsoleName = $Name
    if ($List) {
        foreach ($s in $script:ConsoleScenarios) { Write-Host "$($s.Id) : $($s.What)" }
        return 0
    }
    $Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
    $todo = @($script:ConsoleScenarios | Where-Object { $Only.Count -eq 0 -or $Only -contains $_.Id })
    foreach ($o in $Only) { if (-not ($script:ConsoleScenarios | Where-Object { $_.Id -eq $o })) { $script:ConsoleFail++; Write-Host "FAIL $o : no such scenario" } }
    if ($todo.Count -gt 0) {
        try { $script:ConsoleExe = Resolve-ConsoleExe $Exe }
        catch { $script:ConsoleFail++; Write-Host "FAIL $Name : the exe: $($_.Exception.Message)"; $todo = @() }
    }
    foreach ($s in $todo) {
        try { & $s.Body }
        catch { $script:ConsoleFail++; Write-Host "FAIL $($s.Id) : threw $($_.Exception.Message) at $($_.InvocationInfo.PositionMessage -replace '\s+', ' ')" }
        finally { Stop-ConsoleAll }
    }
    Write-Host "pass $script:ConsolePass fail $script:ConsoleFail hand $script:ConsoleHand"
    $script:ConsoleFail
}
