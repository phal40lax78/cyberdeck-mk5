<#
The Slint console end to end with no real input (TESTING.md,
docs/console-slint-spec.md): the release chatq-overlay.exe as `--console
<data> --host-pid <pid> --open show|quiet`, its window cloaked (CHATQ_CLOAK) and
never in front (CHATQ_NOFRONT), a stand-in host process whose pid it watches,
the host's lines written to its stdin, a synthetic overlay.json shaped as the
headless host writes it, the console driven through CHATQ_CONSOLE_DRIVE
(native/overlay/src/console/drive.rs, the grammar is in console/mod.rs), and
what it says read back from console-ui.json, overlay-cmd, its log and the
`text <id>` files. A scenario is one console, started and ended in turn; the
checks are named as the K table's L column names them, and later sections append
theirs below. -Data is a folder named data (one that is not gets a data
inside it): the console takes its parent for the repo root, so the stand-in
src\overlay-step.ps1 the later scenarios use goes beside it. It stops only the processes it started.
#>
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Data)
$ErrorActionPreference = 'Stop'
$Exe = [IO.Path]::GetFullPath($Exe)
$Data = [IO.Path]::GetFullPath($Data).TrimEnd('\')
# the console takes the parent of its data folder for the repo root (where it
# looks for src\overlay-step.ps1), so the folder is one named data
if ((Split-Path $Data -Leaf) -ne 'data') { $Data = Join-Path $Data 'data' }
if (Test-Path -LiteralPath $Data) { Remove-Item -LiteralPath $Data -Recurse -Force }
New-Item -ItemType Directory -Force $Data | Out-Null
$drive = Join-Path $Data 'drive'
$cmdFile = Join-Path $Data 'overlay-cmd'
$wordFile = Join-Path $Data 'console-ui.json'
$sid = [guid]::NewGuid().ToString()
$script:n = 0
$script:snapAge = 0
$script:keepSnap = $true
# what the snapshot carries of the header's line and the panel's config
$script:snapHeader = @{}
$script:snapCounts = @{}
$script:snapConfig = @{}
# the chats the snapshot holds: $script:snapCustom when set, else $script:snapRows plain ones
$script:snapRows = 12
$script:snapCustom = $null
# the VS Code windows the snapshot names ({window, cwd}), none named while $null
$script:snapWindows = $null
$script:started = @()
$script:pass = 0
$script:fail = 0
function Check([string]$Name, [bool]$Ok, [string]$Detail = '') {
    if ($Ok) { $script:pass++; "PASS $Name" } else { $script:fail++; "FAIL $Name : $Detail" }
}
# overlay.json as the headless host writes it (Invoke-ChatOverlayCollectLoop),
# $script:snapAge ms old
function Write-Snap([int]$Rows = -1) {
    $script:n++
    if ($Rows -lt 0) { $Rows = $script:snapRows }
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - $script:snapAge
    # @(...) around the whole if: one chat would else be unrolled to an object, not a one-item array
    $list = @(if ($script:snapCustom) { @($script:snapCustom) } elseif ($Rows -gt 0) {
        @(1..$Rows | ForEach-Object { [ordered]@{ key = "s:$sid-$_"; kind = 'session'; status = 'idle'; where = 'here'; sessionId = "$sid-$_"; title = "chat $_"; cwd = 'C:\nowhere\m9-loop-leaf' } })
    } else { @() })
    $snap = [ordered]@{
        schema = 1; version = '0.0.0'; pid = $PID; at = $now; header = $script:snapHeader; counts = $script:snapCounts; config = $script:snapConfig
        commands = @(); rows = $list; recent = @(); recentMore = @(); events = @()
        ui = [ordered]@{ spin = $false; console = $false; closing = $false; script = ''; claudeHome = (Join-Path $Data 'claude'); tabs = @() }
    }
    if ($null -ne $script:snapWindows) { $snap.ui['windows'] = @($script:snapWindows) }
    $tmp = Join-Path $Data 'overlay.json.tmp'
    [IO.File]::WriteAllText($tmp, (ConvertTo-Json $snap -Depth 8 -Compress))
    Move-Item -LiteralPath $tmp (Join-Path $Data 'overlay.json') -Force
}
# chat-index.csv as the loader writes it (core.ps1's columns), the file stamped $Written; $Ids
# name the chats, else recent-0, recent-1...
function Write-Index([string[]]$Titles, [datetime]$Written, [string[]]$Ids = @()) {
    $rows = for ($i = 0; $i -lt $Titles.Count; $i++) {
        [pscustomobject][ordered]@{
            Provider = 'claude'; Path = "C:\nowhere\r$i.jsonl"; Size = 10; Mtime = 1; Id = $(if ($Ids.Count -gt $i) { $Ids[$i] } else { "recent-$i" }); Title = $Titles[$i]; Titled = 'False'; Group = 'g'
            Cwd = 'C:\nowhere'; NoCwd = 'False'; Hidden = 'False'; When = ([datetime]::UtcNow.AddHours(-3 - $i).ToString('o')); First = ''; Last = ''
        }
    }
    $f = Join-Path $Data 'chat-index.csv'
    # 5.1 writes a type line unless told not to; 6 and up has no such line and warns of the switch
    if ($PSVersionTable.PSVersion.Major -ge 6) { $rows | Export-Csv -LiteralPath $f -Encoding UTF8 } else { $rows | Export-Csv -LiteralPath $f -NoTypeInformation -Encoding UTF8 }
    (Get-Item -LiteralPath $f).LastWriteTime = $Written
}
function Wait-For([scriptblock]$Ok, [int]$Ms = 5000) {
    $t = [Diagnostics.Stopwatch]::StartNew()
    $last = -1
    # the look that ends the wait is the answer: one more could meet a file being written
    while (-not (& $Ok)) {
        if ($t.ElapsedMilliseconds -ge $Ms) { return $false }
        Start-Sleep -Milliseconds 100
        $s = [int]($t.ElapsedMilliseconds / 1000)
        if ($script:keepSnap -and $s -ne $last) { $last = $s; Write-Snap }
    }
    $true
}
function Get-Word { try { [IO.File]::ReadAllText($wordFile) | ConvertFrom-Json } catch { $null } }
function Get-Cmd { if (Test-Path -LiteralPath $cmdFile) { [IO.File]::ReadAllText($cmdFile) } else { '' } }
# the console's own log, read while it still writes it
function Get-Log {
    $f = Join-Path $Data 'logs\overlay-console.log'
    if (-not (Test-Path -LiteralPath $f)) { return '' }
    $s = [IO.File]::Open($f, 'Open', 'Read', 'ReadWrite, Delete')
    try { ([IO.StreamReader]::new($s)).ReadToEnd() } finally { $s.Dispose() }
}
function Test-Stopped($P, [string]$Why) { (Get-Log) -match "console $($P.Id) stopped \($Why\)" }
# a drive line, written whole by a rename so the console never reads half
# (File.Exists, not Test-Path: Test-Path throws access denied while the console
# is taking the file away, and a thrown wait ends the run)
function Send-Drive([string]$Line) {
    $null = Wait-For { -not [IO.File]::Exists($drive) }
    $tmp = "$drive.tmp"
    [IO.File]::WriteAllText($tmp, $Line)
    Move-Item -LiteralPath $tmp $drive -Force
    $null = Wait-For { -not [IO.File]::Exists($drive) }
    Start-Sleep -Milliseconds 300
}
# an element's text, as `text <id>` has the console write it
function Get-Text([string]$Id) {
    $f = Join-Path $Data "drive-text\$Id.txt"
    Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue
    Send-Drive "text $Id"
    $null = Wait-For { [IO.File]::Exists($f) } 3000; if (-not [IO.File]::Exists($f)) { Send-Drive "text $Id"; $null = Wait-For { [IO.File]::Exists($f) } 6000 }
    try { [IO.File]::ReadAllText($f) } catch { $null }
}
# the new chat's form opened where it is not: `newin:` with no folder keeps the folder box's, else takes the last used
function Open-Form { if ((Get-Text 'compose') -eq 'none') { Send-Drive 'click newin:' } }
# the console's windows as Windows has them, read and (for a minimize and a
# close) sent a message, never an input: the biggest shown top-level window
# of a process, whether it is cloaked or minimized
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class ConWin {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool ShowWindowAsync(IntPtr h, int how);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr h, out uint key, out byte alpha, out uint flags);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int v, int size);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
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
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder s, int n);
    public static string Title(IntPtr h) { var s = new System.Text.StringBuilder(256); GetWindowTextW(h, s, 256); return s.ToString(); }
    public static bool Iconic(IntPtr h) { return IsIconic(h); }
    public static bool Cloaked(IntPtr h) { int v; return DwmGetWindowAttribute(h, 14, out v, 4) == 0 && v != 0; }
    public static void Minimize(IntPtr h) { ShowWindowAsync(h, 7); }
    public static void Close(IntPtr h) { PostMessageW(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
    // the alpha Windows holds for the window, 255 while it is not layered
    public static int Alpha(IntPtr h) { uint k, f; byte a; return GetLayeredWindowAttributes(h, out k, out a, out f) ? a : 255; }
    public static int[] Size(IntPtr h) { RECT r; GetWindowRect(h, out r); return new[] { r.Right - r.Left, r.Bottom - r.Top }; }
}
'@
# a process that only lives, for the console to take as its host
function New-Host {
    $psi = [Diagnostics.ProcessStartInfo]::new((Get-Process -Id $PID).Path, '-NoProfile -Command "Start-Sleep -Seconds 7200"')
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $h = [Diagnostics.Process]::Start($psi)
    $script:started += @($h)
    $h
}
# the draft each console saves as it ends (its words, and the new chat's form where it was open) is the next console's to
# restore, as the WPF console's is; once the draft checks are done every console starts with none, so the form opens only
# when a test says so
function Clear-Draft {
    if (-not [IO.File]::Exists($stateFile)) { return }
    $st = Read-ChatConsoleState
    Set-ChatqProp $st 'draft' $null
    Save-ChatqJson $stateFile $st
}
# a console on the data folder, driven, its stdin ours
# $Extra: environment for it; a null value takes a variable away. It syncs no index of its own unless a test says so
function Start-Console([string]$Open = 'show', $HostProc = $script:hostProc, [hashtable]$Extra = @{}) {
    $psi = [Diagnostics.ProcessStartInfo]::new($Exe, ('--console "{0}" --host-pid {1} --open {2}' -f $Data, $HostProc.Id, $Open))
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true
    foreach ($k in 'CHATQ_CLOAK', 'CHATQ_NOFRONT') { $psi.Environment[$k] = '1' }
    $psi.Environment['CHATQ_CONSOLE_DRIVE'] = $drive
    $psi.Environment['CHATQ_CONSOLE_NOSYNC'] = '1'
    foreach ($k in $Extra.Keys) { if ($null -eq $Extra[$k]) { $null = $psi.Environment.Remove($k) } else { $psi.Environment[$k] = [string]$Extra[$k] } }
    if ($script:cleanDraft) { Clear-Draft }
    Remove-Item -LiteralPath $drive -Force -ErrorAction SilentlyContinue
    $p = [Diagnostics.Process]::Start($psi)
    $script:started += @($p)
    # its stdin as UTF-8 with no byte order mark, whatever this shell's encoding
    $p | Add-Member -NotePropertyName In -NotePropertyValue ([IO.StreamWriter]::new($p.StandardInput.BaseStream, [Text.UTF8Encoding]::new($false)))
    $p
}
function Send-Line($P, [string]$Line) { $P.In.WriteLine($Line); $P.In.Flush() }
# its word is up: its own pid, shown
function Wait-Word($P, [bool]$Shown = $true, [int]$Ms = 15000) {
    Wait-For { $w = Get-Word; $w -and $w.pid -eq $P.Id -and [bool]$w.shown -eq $Shown } $Ms
}
function Stop-Console($P) {
    if (-not $P.HasExited) { try { $P.StandardInput.Close() } catch { } ; $null = $P.WaitForExit(10000) }
}
# --- the window's helpers (K7 to K14)
# a control's rect in the window's logical pixels, as `text zones` lists them
function Get-Zone([string]$Name) {
    foreach ($l in ((Get-Text 'zones') -split "`n")) {
        $f = $l.Trim() -split ' '
        if ($f[0] -eq $Name) { return [pscustomobject]@{ X = [double]$f[1]; Y = [double]$f[2]; W = [double]$f[3]; H = [double]$f[4] } }
    }
}
# a text of whole numbers ("l t r b"), as ints
function Get-Ints([string]$Id) { @((Get-Text $Id) -split ' ' | ForEach-Object { [int]$_ }) }
# pointer lines for the drive: `down`, `move` and `up` at a point of the window
function Get-Ptr([string]$Kind, [double]$X, [double]$Y) { 'pointer {0} {1} {2}' -f $Kind, [int][Math]::Round($X), [int][Math]::Round($Y) }
function Write-Utf8([string]$Path, [string]$Text) { [IO.File]::WriteAllText($Path, $Text, [Text.UTF8Encoding]::new($false)) }
# the verbs the console has written to overlay-cmd, by their words
function Get-Verbs([string]$Verb) { @((Get-Cmd) -split "`n" | Where-Object { $_ -match " $([regex]::Escape($Verb))\s*$" }).Count }
# a pick: the chat handed to the panel in console-write.json and the host told `write`, the
# console staying up beside the card. $Line is the drive line that asks
function Send-Ask($P, [string]$Line) {
    Remove-Item -LiteralPath $writeFile -Force -ErrorAction SilentlyContinue
    $before = Get-Verbs 'write'
    Send-Drive $Line
    $null = Wait-For { (Get-Verbs 'write') -gt $before } 10000
    $ask = try { [IO.File]::ReadAllText($writeFile) | ConvertFrom-Json } catch { $null }
    [pscustomobject]@{ Ask = $ask; Verbs = (Get-Verbs 'write') - $before; Stayed = [bool](-not $P.WaitForExit(700) -and (Get-Word).shown) }
}
# $R (Send-Ask's) asked for the card of chat $Id, once, and stayed up
function Test-Asked($R, [string]$Id) {
    [bool]($R.Stayed -and $R.Verbs -eq 1 -and $R.Ask.sessionId -eq $Id -and $R.Ask.kind -eq 'recent' -and $R.Ask.key -eq "recent:$Id" -and (Get-Log) -match "console: asked for the card of chat $([regex]::Escape($Id))")
}
# the PowerShell functions the console's state and look are held to, taken
# from their files by their syntax tree and defined here: nothing of the WPF
# console runs but them, and its own are the frozen copies in
# tests/vectors/oracle/console.ps1
function Get-PsFunctionText([string]$File, [string]$Name) {
    $ast = [Management.Automation.Language.Parser]::ParseFile($File, [ref]$null, [ref]$null)
    $f = $ast.Find({ param($a) $a -is [Management.Automation.Language.FunctionDefinitionAst] -and $a.Name -eq $Name }, $true)
    if (-not $f) { throw "no function $Name in $File" }
    $f.Extent.Text
}
$src = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\src'))
$oracle = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\vectors\oracle'))
foreach ($spec in @(
        @($oracle, 'console.ps1', 'Read-ChatConsoleState'), @($oracle, 'console.ps1', 'Save-ChatConsoleDraft'),
        @($oracle, 'console.ps1', 'Get-ChatConsoleHeaderText'), @($src, 'live-chats.ps1', 'Get-ChatField'), @($src, 'alerts.ps1', 'Set-ChatqProp'),
        @($oracle, 'console.ps1', 'Restore-ChatConsoleDraft'),
        @($src, 'queue.ps1', 'New-ChatqDir'), @($src, 'queue.ps1', 'Read-ChatqJson'), @($src, 'queue.ps1', 'Save-ChatqText'), @($src, 'queue.ps1', 'Save-ChatqJson'))) {
    . ([scriptblock]::Create((Get-PsFunctionText (Join-Path $spec[0] $spec[1]) $spec[2])))
}
function Write-ChatOverlayLog { param($Message) }
$stateFile = Join-Path $Data 'console-state.json'
$uiFile = Join-Path $Data 'overlay-ui.json'
$writeFile = Join-Path $Data 'console-write.json'
$script:ChatConsoleStatePath = $stateFile
$script:ChatqData = $Data
$script:ChatConsoleDraftDir = Join-Path (Join-Path $Data 'console') 'draft'
$script:ChatqDot = [string][char]0xB7
$script:hostProc = New-Host
try {
    # --- K1, K4, K57: started, its word, cloaked and painted, ended by its stdin
    Write-Snap
    $p = Start-Console 'show'
    $up = Wait-Word $p
    $w = Get-Word
    $hwnd = [ConWin]::Of($p.Id)
    $painted = Wait-For { [int](Get-Text 'paints') -ge 1 } 8000
    $sz = if ($hwnd -ne [IntPtr]::Zero) { [ConWin]::Size($hwnd) } else { @(0, 0) }
    $cloaked = $hwnd -ne [IntPtr]::Zero -and [ConWin]::Cloaked($hwnd)
    $log = Get-Log
    Check 'the real exe starts, says its word and ends with its stdin' (
        $up -and $w.pid -eq $p.Id -and $w.shown -eq $true -and $log -match "console $($p.Id) started" -and (Get-Cmd) -match '(?m) console-ui$') "word $(ConvertTo-Json $w -Compress) / cmd $(Get-Cmd) / log $log"
    Check 'the window is made, painted and, under CHATQ_CLOAK, still cloaked' ($hwnd -ne [IntPtr]::Zero -and $painted -and $cloaked -and $sz[0] -ge 340 -and $sz[1] -gt 300) "hwnd $hwnd painted $painted cloaked $cloaked size $($sz -join 'x')"
    Check 'the window: no new chat''s form, the keys in the search box' (
        (Get-Text 'compose') -eq 'none' -and (Get-Text 'sheet') -eq '' -and (Get-Text 'title') -eq 'Queue view' -and [ConWin]::Title($hwnd) -eq 'Queue view' -and (Get-Text 'focus') -eq 'search') "title $(Get-Text 'title') window $([ConWin]::Title($hwnd)) compose $(Get-Text 'compose') focus $(Get-Text 'focus')"
    foreach ($l in 'set prompt hello  world', 'set when tomorrow 9:00', 'pick s:abc-1', 'drop C:\x\y.txt', 'what is this') { Send-Drive $l }
    Check 'the drive file: set and text read back; a pick of no chat picks none; a drop of a file that is not there stages nothing; a word that is none is said so' (
        (Get-Text 'prompt') -eq 'hello  world' -and (Get-Text 'when') -eq 'tomorrow 9:00' -and (Get-Text 'picked') -eq '' -and
        (Get-Log) -match 'console: pick s:abc-1: no such chat in the list' -and
        (Get-Log) -match 'console: dropped C:\\x\\y.txt' -and (Get-Text 'staged') -eq '' -and (Get-Log) -match 'is not a drive word') (Get-Log)
    $word1 = (Get-Word).at
    $moved = Wait-For { (Get-Word).at -gt $word1 } 6000
    Check 'its word is kept new by its 3 s timer' $moved "at $word1 then $((Get-Word).at)"
    Send-Drive 'click nowhere'
    Check 'a click on an element it has not got does nothing' (-not $p.HasExited)
    Stop-Console $p
    Check 'ends when its stdin closes' ($p.HasExited -and $p.ExitCode -eq 0 -and (Test-Stopped $p 'eof') -and -not (Get-Word).shown) "exit $($p.ExitCode) / $(Get-Log)"

    # --- K1: the other door, `--open quiet`: up, the keys nowhere
    $p = Start-Console 'quiet'
    $up = Wait-Word $p
    Check 'the real exe started with --open quiet shows too, and takes no keys' ($up -and (Get-Text 'focus') -eq '') "word $(ConvertTo-Json (Get-Word) -Compress) focus [$(Get-Text 'focus')]"
    Stop-Console $p

    # --- K2: `quiet` leaves a window put away alone, `show` brings it forward
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $hwnd = [ConWin]::Of($p.Id)
    [ConWin]::Minimize($hwnd)
    $mini = Wait-For { [ConWin]::Iconic($hwnd) } 3000
    Send-Line $p 'quiet'
    $heard = Wait-For { (Get-Log) -match 'console: line quiet' } 5000
    Start-Sleep -Milliseconds 500
    $still = [ConWin]::Iconic($hwnd)
    Send-Line $p 'show'
    $back = Wait-For { -not [ConWin]::Iconic($hwnd) } 5000
    # The window restores before the console writes its word and log line.
    $worded = Wait-For { (Get-Word).shown -and (Get-Log) -match 'console: line show' } 5000
    Check 'quiet leaves a minimized window, show brings it forward' (
        $mini -and $heard -and $still -and $back -and -not $p.HasExited -and $worded) "minimized $mini quiet heard $heard kept $still restored $back / $(Get-Log)"
    Stop-Console $p

    # --- K3: Esc clears a typed search and with nothing open does nothing; the window's own close asks the host,
    # and ends the console only when there is no host to ask
    $p = Start-Console 'show'
    $null = Wait-Word $p
    Send-Drive 'key esc'
    $idle = -not $p.WaitForExit(700) -and (Get-Word).shown
    Send-Drive 'set search zz'
    Send-Drive 'key esc'
    Check 'Esc clears a typed search, and with nothing open does nothing: the console stays' (
        $idle -and -not $p.HasExited -and (Get-Text 'search') -eq '') "idle $idle search [$(Get-Text 'search')] / $(Get-Log)"
    $before = Get-Verbs 'console-back'
    [ConWin]::Close([ConWin]::Of($p.Id))
    $asked = Wait-For { (Get-Verbs 'console-back') -gt $before } 5000
    Check 'close is back (the window''s close, Alt+F4): the host is told console-back, and the console stays for its answer' (
        $asked -and -not $p.WaitForExit(700) -and (Get-Word).shown) "asked $asked / $(Get-Cmd) / $(Get-Log)"
    Send-Line $p 'back'
    $gone = $p.WaitForExit(10000)
    Check 'a back line from the host ends it' ($gone -and $p.ExitCode -eq 0 -and (Test-Stopped $p 'back') -and -not (Get-Word).shown) "gone $gone / $(Get-Log)"
    $script:snapAge = 60000
    Write-Snap
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $null = Wait-For { (Get-Text 'acts') -eq 'held' } 6000
    [ConWin]::Close([ConWin]::Of($p.Id))
    $gone = $p.WaitForExit(10000)
    Check 'close with the overlay not updating ends it at once' ($gone -and $p.ExitCode -eq 0 -and (Test-Stopped $p 'back') -and -not (Get-Word).shown) "gone $gone / $(Get-Log)"
    $script:snapAge = 0
    Write-Snap

    # --- K4: its word, and why it ended
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $w = Get-Word
    $age = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - $w.at
    $names = @($w.PSObject.Properties.Name) -join ','
    Check 'the Slint console''s word' (
        $names -eq 'pid,at,shown,underWay,events,request,hwnd' -and $w.hwnd -ne 0 -and $w.pid -eq $p.Id -and $w.shown -eq $true -and $w.underWay -eq $false -and @($w.events).Count -eq 0 -and $null -eq $w.request -and $age -lt 10000) "word $(ConvertTo-Json $w -Compress) age $age"
    $wakes = ([regex]::Matches((Get-Cmd), '(?m) console-ui$')).Count
    Start-Sleep -Milliseconds 3500
    Check 'its word kept new does not wake the host again' (([regex]::Matches((Get-Cmd), '(?m) console-ui$')).Count -eq $wakes) (Get-Cmd)
    $victim = New-Host
    Stop-Console $p
    $p = Start-Console 'show' $victim
    $null = Wait-Word $p
    $victim.Kill()
    $gone = $p.WaitForExit(15000)
    Check 'ends when its host is gone' ($gone -and $p.ExitCode -eq 0 -and (Test-Stopped $p 'host') -and -not (Get-Word).shown) "gone $gone / $(Get-Log)"
    $p = Start-Console 'show'
    $null = Wait-Word $p
    Send-Drive 'panic'
    $gone = $p.WaitForExit(10000)
    Check 'a panic ends it, its last word shown false' ($gone -and $p.ExitCode -eq 1 -and (Test-Stopped $p 'failed') -and -not (Get-Word).shown) "gone $gone exit $($p.ExitCode) / $(Get-Log)"

    # --- K5: one at a time
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $second = Start-Console 'show'
    $gone = $second.WaitForExit(10000)
    $w = Get-Word
    Check 'a second Slint console finds the lock' (
        $gone -and $second.ExitCode -eq 0 -and (Test-Stopped $second 'running') -and -not $p.HasExited -and $w.pid -eq $p.Id -and $w.shown -eq $true) "gone $gone exit $($second.ExitCode) word $(ConvertTo-Json $w -Compress) / $(Get-Log)"
    Stop-Console $p

    # --- K56: no snapshot yet, a stale one, a fresh one
    Remove-Item -LiteralPath (Join-Path $Data 'overlay.json') -Force
    $script:keepSnap = $false
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $said = Wait-For { (Get-Text 'status') -eq 'waiting for the overlay''s first pass' } 6000
    Check 'no snapshot yet lists the pool' ($said -and (Get-Text 'rows') -eq '0' -and (Get-Text 'acts') -eq 'open') "status $(Get-Text 'status')"
    Write-Snap 5
    $took = Wait-For { (Get-Text 'rows') -eq '5' } 6000
    Check 'the overlay''s first pass comes: its chats held, the status line clear' ($took -and (Get-Text 'status') -eq '') "rows $(Get-Text 'rows') status $(Get-Text 'status')"
    $script:snapAge = 60000
    Write-Snap 5
    $said = Wait-For { (Get-Text 'status') -like 'the overlay has not updated for *' } 6000
    Check 'a stale snapshot is said and its host acts held' ($said -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'acts') -eq 'held' -and (Get-Text 'rows') -eq '5') "status $(Get-Text 'status') acts $(Get-Text 'acts')"
    $script:snapAge = 0
    Write-Snap 7
    $fresh = Wait-For { (Get-Text 'status') -eq '' -and (Get-Text 'rows') -eq '7' } 6000
    Check 'a fresh snapshot again: the words go, the host acts open' ($fresh -and (Get-Text 'acts') -eq 'open') "status $(Get-Text 'status') acts $(Get-Text 'acts')"
    $script:keepSnap = $true
    Stop-Console $p

    # --- K7: it opens cloaked, a column: flush beside the edge overlay-ui.json's `queueAt` gives, at its top and
    # height, as wide as the state's dockW says (400 where it says none); with no panel to say, at the top right of the
    # work area. The work area and scale are the console's own report; the state is the real Save-ChatConsoleDraft's
    Remove-Item -LiteralPath $stateFile, $uiFile -Force -ErrorAction SilentlyContinue
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $work = Get-Ints 'work'
    $scale = [double](Get-Text 'scale')
    $rect = Get-Ints 'rect'
    $wide = [int][Math]::Round(400 * $scale)
    $high = [int][Math]::Min([Math]::Round(680 * $scale), $work[3] - $work[1])
    Check 'with no panel to say, it opens at the top right of the work area, 400 wide' (
        $rect[2] -eq $work[2] -and $rect[1] -eq $work[1] -and $rect[2] - $rect[0] -eq $wide -and $rect[3] - $rect[1] -eq $high) "rect $($rect -join ',') want $wide x $high at the top right of $($work -join ',') scale $scale"
    Stop-Console $p
    Remove-Item -LiteralPath $stateFile -Force -ErrorAction SilentlyContinue
    $edge = $work[2] - 430
    $top = $work[1] + 60
    $high = [int][Math]::Min(700, $work[3] - $top)
    function Write-QueueAt([int]$Left) {
        Write-Utf8 $uiFile (ConvertTo-Json ([ordered]@{ queueAt = @($edge, $top, $high, $Left); at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }) -Compress)
    }
    function Test-Column([int[]]$R, [int]$Wide) { $R[0] -eq $edge - $Wide -and $R[1] -eq $top -and $R[2] -eq $edge -and $R[3] -eq $top + $high }
    Write-QueueAt 1
    # a size the old window of its own saved says nothing of the column
    Write-Utf8 $stateFile '{"w":1000,"h":700,"units":true}'
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $rect = Get-Ints 'rect'
    Check 'it opens flush beside the edge queueAt gives, and a size the old window saved is not taken: it is 400 wide' (
        (Test-Column $rect $wide)) "rect $($rect -join ',') want edge $edge top $top $wide x $high"
    Stop-Console $p
    Remove-Item -LiteralPath $stateFile -Force -ErrorAction SilentlyContinue
    $st = Read-ChatConsoleState
    Set-ChatqProp $st 'upright' $true
    Set-ChatqProp $st 'w' 1000
    Set-ChatqProp $st 'h' 700
    Set-ChatqProp $st 'units' $true
    # saved maximized, as the WPF console (or this one before it lost Maximize) could leave it: it must still open as a column
    Set-ChatqProp $st 'max' $true
    # and the column's own width, which the console keeps
    Set-ChatqProp $st 'dockW' 500
    $H = @{ Mode = 'overlay'; Con = @{
            State = $st; Target = @{ Kind = 'session'; Id = 'abc-1'; Provider = 'claude'; Title = 'a chat'; Project = 'proj'; Cwd = 'C:\x'; Path = '' }
            Prompt = $null; Text = 'a draft the WPF console kept'; Staged = @(); When = 'next'; WhenBox = $null; WhenValue = 'tomorrow 9:00'
            Mode = 'send'; Model = 'opus'; Sandbox = ''; FolderBox = $null; NewCwd = 'C:\x'; NameBox = $null; NewName = 'n'
            Dirty = 1; LeftCol = $null; QueueRow = $null; Win = $null; Max = $false } }
    Save-ChatConsoleDraft $H
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $hwnd = [ConWin]::Of($p.Id)
    $rect = Get-Ints 'rect'
    $nw = $rect[2] - $rect[0]
    $nh = $rect[3] - $rect[1]
    Check 'it opens cloaked beside the panel at its kept width, though the state says max' (
        $hwnd -ne [IntPtr]::Zero -and [ConWin]::Cloaked($hwnd) -and (Test-Column $rect ([int][Math]::Round(500 * $scale)))) "rect $($rect -join ',') want edge $edge top $top height $high work $($work -join ',') scale $scale / $(Get-Log)"

    # --- K9, K10: no header and no Maximize: the width is resized by the strip along the outer edge, away from the panel
    # WM_NCHITTEST asked of the real window: HTLEFT (10) or HTRIGHT (11) in the strip, HTCLIENT (1) elsewhere
    $mid = [int]($nh / 2)
    function Get-Hits {
        $hits = @()
        foreach ($pt in @(@(2, $mid), @(($nw - 3), $mid), @(($nw - 3), ($nh - 3)), @(150, 300))) {
            Send-Drive "hit $($pt[0]) $($pt[1])"
            $hits += Get-Text 'hit'
        }
        $hits -join ','
    }
    $hits = Get-Hits
    Check 'left of the panel, the resize strip is the left edge and nowhere else' ($hits -eq '10,1,1,1') "hits $hits"
    # the panel on the other side: queueAt is read again within a quarter second
    Write-QueueAt 0
    Start-Sleep -Milliseconds 900
    $hits = Get-Hits
    Check 'right of the panel, the resize strip is the right edge' ($hits -eq '1,11,11,1') "hits $hits"
    Write-QueueAt 1
    Start-Sleep -Milliseconds 900
    $zn = @((Get-Text 'zones') -split "`n" | ForEach-Object { ($_ -split ' ')[0] })
    Check 'no Maximize, theme chips, Back, slider or Log: none is a zone' (
        $zn -contains 'search' -and -not @($zn | Where-Object { @('max', 'theme', 'back', 'slider', 'log') -contains $_ }).Count) "zones $($zn -join ',')"

    # --- K11: one list the window wide: no splitter; with no job's box up its pencil, plane and bin are nowhere
    $box3 = @('pencil', 'plane', 'bin' | ForEach-Object { Get-Zone $_ })
    Check 'there is no splitter, and with no job''s box up its pencil, plane and bin are nowhere' (
        $zn -notcontains 'split-left' -and $zn -notcontains 'split-queue' -and $zn -notcontains 'sheetclose' -and $zn -notcontains 'newchat' -and
        $box3.Count -eq 3 -and @($box3 | Where-Object { $_.W -ne 0 -or $_.H -ne 0 }).Count -eq 0 -and (Get-Text 'sheet') -eq '') "zones $($zn -join ',') box $($box3 | ConvertTo-Json -Compress) sheet $(Get-Text 'sheet')"
    Send-Line $p 'back'
    $null = $p.WaitForExit(10000)
    $kept = ConvertFrom-Json ([IO.File]::ReadAllText($stateFile))
    # w, h, left and queue are the WPF console's window and panes, left as the file had them; no `list` is written
    Check 'the state has the column''s width as it ends, the WPF console''s size and panes as they were, and no list width' (
        $p.HasExited -and $kept.PSObject.Properties.Name -notcontains 'list' -and $kept.left -eq 300 -and $kept.queue -eq 230 -and $kept.max -eq $false -and $kept.units -eq $true -and $kept.w -eq 1000 -and $kept.h -eq 700 -and $kept.dockW -eq [Math]::Round($nw / $scale)) "state $(ConvertTo-Json $kept -Compress)"

    # --- K8: a draft crosses consoles, both ways, through the real PowerShell
    # functions on a fixture $H. The WPF console's draft went through this
    # console untouched; what this console wrote is read by the WPF's reader
    # and written back by the WPF's writer with its own keys kept
    # a draft the WPF console kept for a chat: the form stays shut, so the draft saved names no target, its words kept
    Check 'a draft crosses consoles: from the WPF console to this one' (
        $kept.draft.text -eq 'a draft the WPF console kept' -and $null -eq $kept.draft.target -and $kept.draft.whenValue -eq 'tomorrow 9:00' -and $kept.draft.when -eq 'next' -and $kept.draft.model -eq 'opus' -and @($kept.folders).Count -eq 0) "draft $(ConvertTo-Json $kept.draft -Compress)"
    $st = Read-ChatConsoleState
    $okRead = $st.left -eq 300 -and $st.queue -eq 230 -and $st.units -eq $true -and $st.max -eq $false -and $st.w -ge 400 -and $st.draft.text -eq 'a draft the WPF console kept'
    $H.Con.State = $st
    $H.Con.Text = 'a second draft, from the WPF console again'
    Save-ChatConsoleDraft $H
    $kept2 = ConvertFrom-Json ([IO.File]::ReadAllText($stateFile))
    Check 'a draft crosses consoles: from this one to the WPF console, its panes and size kept' (
        $okRead -and $kept2.draft.text -eq 'a second draft, from the WPF console again' -and $kept2.left -eq 300 -and $kept2.queue -eq 230 -and $kept2.w -eq $kept.w -and $kept2.h -eq $kept.h -and $kept2.units -eq $true) "read $okRead state $(ConvertTo-Json $kept2 -Compress)"

    # --- K12, K13, K14: the counts line, the opacity, the theme, on a console that
    # opens on that state; the snapshot has the usage, the counts, the config
    $script:snapHeader = @{ usage = @(@{ provider = 'Claude'; windows = @(@{ label = '5h'; percent = 42 }, @{ label = '7d'; percent = 13 }) }) }
    $script:snapCounts = @{ queued = 1; running = 2; cutOff = 3 }
    $script:snapConfig = @{ opacity = 0.8; theme = 'light' }
    Write-Snap
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $hwnd = [ConWin]::Of($p.Id)
    $snapNow = ConvertFrom-Json ([IO.File]::ReadAllText((Join-Path $Data 'overlay.json')))
    $wantCounts = Get-ChatConsoleHeaderText $null $snapNow.counts
    $null = Wait-For { (Get-Text 'counts') -eq $wantCounts } 6000
    Check 'the counts line says the counts, as Get-ChatConsoleHeaderText does' (
        (Get-Text 'counts') -eq $wantCounts -and $wantCounts -eq '1 queued, 2 running, 3 cut off') "counts [$(Get-Text 'counts')] want [$wantCounts]"
    $null = Wait-For { (Get-Text 'opacity') -eq '0.80' } 6000
    Check 'the config''s opacity is the window''s, by LWA_ALPHA' ((Get-Text 'opacity') -eq '0.80' -and [ConWin]::Alpha($hwnd) -eq 204 -and (Get-Text 'alpha') -eq '204') "opacity $(Get-Text 'opacity') alpha $([ConWin]::Alpha($hwnd))"
    Check 'the config''s theme is the window''s look' ((Get-Text 'theme') -eq 'light' -and (Get-Text 'palette') -eq 'light') "theme $(Get-Text 'theme') palette $(Get-Text 'palette')"
    # the slider is the panel's: the console follows the setting and sends none of its own
    $live = 0.65
    $script:snapConfig = @{ opacity = $live; theme = 'light' }
    Write-Snap
    $null = Wait-For { (Get-Text 'opacity') -eq '0.65' } 6000
    Check 'the opacity follows the panel''s setting, and the console sends no config opacity' (
        (Get-Text 'opacity') -eq '0.65' -and [ConWin]::Alpha($hwnd) -eq 166 -and ([regex]::Matches((Get-Cmd), 'config opacity')).Count -eq 0) "opacity $(Get-Text 'opacity') alpha $([ConWin]::Alpha($hwnd)) cmd $(Get-Cmd)"
    # the console has no theme chips: it follows the panel's setting, which the snapshot's config carries, and sends none of its own
    $script:snapConfig = @{ opacity = $live; theme = 'dark' }
    Write-Snap
    $null = Wait-For { (Get-Text 'palette') -eq 'dark' } 6000
    Check 'the panel''s theme setting is the window''s look, and the console sends no config theme' ((Get-Text 'theme') -eq 'dark' -and (Get-Text 'palette') -eq 'dark' -and (Get-Verbs 'config theme dark') -eq 0) "cmd $(Get-Cmd) theme $(Get-Text 'theme') palette $(Get-Text 'palette')"
    Send-Drive 'dark no'
    $script:snapConfig = @{ opacity = $live; theme = 'system' }
    Write-Snap
    $null = Wait-For { (Get-Text 'palette') -eq 'light' } 6000
    $light = (Get-Text 'palette') -eq 'light' -and (Get-Text 'theme') -eq 'system' -and (Get-Verbs 'config theme system') -eq 0
    Send-Drive 'dark yes'
    $followed = Wait-For { (Get-Text 'palette') -eq 'dark' } 9000
    Check 'system follows Windows, read again every few seconds' ($light -and $followed) "light $light followed $followed palette $(Get-Text 'palette')"
    Send-Line $p 'back'
    $null = $p.WaitForExit(10000)
    $kept3 = ConvertFrom-Json ([IO.File]::ReadAllText($stateFile))
    Check 'a draft crosses consoles: this console keeps the WPF''s second draft too' ($p.HasExited -and $kept3.draft.text -eq 'a second draft, from the WPF console again' -and $kept3.left -eq 300) "state $(ConvertTo-Json $kept3 -Compress)"
    $script:cleanDraft = $true
    # --- the chats (K15-K19, K23, K24, K27, K51): the list, the search, the pick, the index
    $dot = [string][char]0xB7
    $indexCsv = Join-Path $Data 'chat-index.csv'
    $recentTitles = @('write the release notes', 'port the index reader', 'what did the watcher log')
    # the list the console holds, a line a line: kind, key, title, project, clock, words, tone, unread
    function Get-List { $r = @((Get-Text 'list') -split "`n" | Where-Object { $_ } | ForEach-Object { , @($_ -split "`t") }); , $r }
    $nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $chatRows = @(
        [ordered]@{ key = 'c:cut1'; kind = 'cutoff'; status = 'cutoff'; sessionId = 'cut1'; title = 'finish the queue pane'; project = 'Mk5'; stateText = 'cut off - limit over'; since = $nowMs - 60000; cwd = $Data; where = 'vscode' }
        [ordered]@{ key = 's:open1'; kind = 'session'; status = 'busy'; sessionId = 'open1'; title = 'add the search box'; project = 'Mk5'; stateText = 'busy'; since = $nowMs - 754000; cwd = $Data; where = 'vscode'; unread = $true }
    )

    # --- K51, K18: the index is read off the window's thread; a search that waits for it says so. With no search only
    # the Cut off chats are listed, and here there are none
    $script:snapRows = 0
    $script:snapHeader = @{ ask = @{ count = 1; resetsAt = $null; restart = 0; keys = @('cut1') }; watcher = 'stopped' }
    $script:snapCounts = @{ queued = 1; running = 0; cutOff = 1 }
    $script:snapConfig = @{}
    Write-Index $recentTitles ([datetime]::Now)
    Write-Snap
    $p = Start-Console 'show' -Extra @{ CHATQ_CONSOLE_INDEX_SLOW = '6000' }
    $null = Wait-Word $p
    $index0 = Get-Text 'index'
    $bare = Get-List
    # every title here has "the"
    Send-Drive 'set search the'
    $list = Get-List
    Check 'reading the chats... then the list: while the index is read, a search says so; with no search nothing is listed' (
        $bare.Count -eq 0 -and $index0 -match '^(reading|none) 0 chats' -and $list.Count -eq 1 -and $list[0][0] -eq 'empty' -and $list[0][2] -eq 'reading the chats...') "index $index0 bare $($bare.Count) list $(Get-Text 'list')"
    $null = Wait-For { (Get-Text 'index') -match '^read 3 chats' } 20000
    $list = Get-List
    $kinds = ($list | ForEach-Object { $_[0] }) -join ','
    Check 'reading the chats... then the list: then the index'' chats, newest first, each with its age' (
        $kinds -eq 'head,recent,recent,recent' -and $list[0][2] -eq 'Recent (3)' -and $list[1][2] -eq $recentTitles[0] -and $list[2][2] -eq $recentTitles[1] -and $list[3][2] -eq $recentTitles[2] -and
        $list[1][5] -eq "claude $dot 3h" -and $list[1][4] -eq '' -and $list[1][6] -eq 'faint') "index $(Get-Text 'index') / $(Get-Text 'list')"

    # --- K19, K23, K24: the chats of the snapshot come, Cut off first, Open in VS Code, Recent
    $script:snapCustom = $chatRows
    Write-Snap
    $null = Wait-For { (Get-Text 'rows') -eq '2' } 6000
    $list = Get-List
    $kinds = ($list | ForEach-Object { $_[0] }) -join ','
    Check 'the sections: Cut off first, with the ask and its count, then Open in VS Code, then Recent' (
        $kinds -eq 'head,chat,head,chat,head,recent,recent,recent' -and $list[0][2] -like "Cut off (1) $dot*1 can continue" -and $list[2][2] -eq 'Open in VS Code (1)' -and $list[4][2] -eq 'Recent (3)' -and
        $list[1][1] -eq 'cutoff:cut1' -and $list[3][1] -eq 'session:open1') "list $(Get-Text 'list')"
    Check 'a session line: its clock, project, title, words, tone and unread dot; the cut-off one in its own tone' (
        $list[3][2] -eq 'add the search box' -and $list[3][3] -eq 'Mk5' -and $list[3][4] -eq ' 0h12' -and $list[3][5] -ne '' -and $list[3][6] -eq 'dim' -and $list[3][7] -eq 'unread' -and $list[1][4] -ne '' -and $list[1][6] -eq 'cutoff' -and $list[1][7] -eq '') "$($list[3] -join '|') / $($list[1] -join '|')"
    Send-Drive 'set search'
    $list = Get-List
    Check 'with no search only the Cut off chats are listed' ((($list | ForEach-Object { $_[1] }) -join ',') -eq 'head:cutoff,cutoff:cut1') "list $(Get-Text 'list')"
    # --- K16: the watcher word, from the snapshot
    $null = Wait-For { (Get-Text 'queue') -eq 'watcher stopped - jobs wait' } 6000
    $word0 = Get-Text 'queue'
    $script:snapHeader = @{ ask = @{ count = 1; resetsAt = $null; restart = 0; keys = @('cut1') }; watcher = 'running' }
    Write-Snap
    $null = Wait-For { (Get-Text 'queue') -eq 'watcher running' } 6000
    $word1 = Get-Text 'queue'
    $script:snapCounts = @{ queued = 0; running = 0; cutOff = 1 }
    $script:snapHeader = @{ ask = @{ count = 1; resetsAt = $null; restart = 0; keys = @('cut1') }; watcher = 'none' }
    Write-Snap
    $null = Wait-For { (Get-Text 'queue') -eq 'watcher idle' } 6000
    Check 'the watcher word comes from the snapshot: stopped with jobs, running, idle' (
        $word0 -eq 'watcher stopped - jobs wait' -and $word1 -eq 'watcher running' -and (Get-Text 'queue') -eq 'watcher idle') "words $word0 / $word1 / $(Get-Text 'queue')"

    # --- K19 (4.1): with overlay.cutOff off the snapshot has no Cut off chats, and the ask's keys and titles make them
    $script:snapCustom = @($chatRows[1])
    $script:snapConfig = @{ cutOff = $false }
    $script:snapHeader = @{ ask = @{ count = 2; resetsAt = $null; restart = 0; keys = @('cutaaa_100', 'cutbbb_200'); titles = @('first ask chat', 'second ask chat') }; watcher = 'none' }
    Write-Snap
    $null = Wait-For { (Get-Text 'list') -like '*cutoff:cutaaa*' } 6000
    $list = Get-List
    $headActs = Get-Text 'head-acts'
    Check 'rows off: the ask''s chats make the Cut off section, each with Continue, and the header has Leave them' (
        (($list | ForEach-Object { $_[1] }) -join ',') -eq 'head:cutoff,cutoff:cutaaa,cutoff:cutbbb' -and $list[0][2] -like 'Cut off (2)*' -and $list[1][2] -eq 'first ask chat' -and $list[2][2] -eq 'second ask chat' -and
        $headActs -like 'head:cutoff*' -and ((Get-Text 'row-acts') -match "cutoff:cutaaa`tContinue`t`t") ) "list $(Get-Text 'list') head $headActs acts $(Get-Text 'row-acts')"
    $script:snapCustom = $chatRows
    $script:snapConfig = @{}
    $script:snapHeader = @{ ask = @{ count = 1; resetsAt = $null; restart = 0; keys = @('cut1') }; watcher = 'none' }
    Write-Snap
    $null = Wait-For { (Get-Text 'list') -like '*cutoff:cut1*' -and (Get-Text 'list') -notlike '*cutaaa*' } 6000

    # --- K17: the search, every word, in the title or the project
    Send-Drive 'set search Mk5 SEARCH'
    $list = Get-List
    Check 'the search keeps the chats whose title and project hold every word, in any case' (
        (($list | ForEach-Object { $_[1] }) -join ',') -eq 'head:open,session:open1') "list $(Get-Text 'list')"
    Send-Drive 'set search watcher'
    $list = Get-List
    Check 'the search reaches the Recent chats by their title' ((($list | ForEach-Object { $_[1] }) -join ',') -eq 'head:recent,recent:recent-2') "list $(Get-Text 'list')"
    Send-Drive 'set search zzzz'
    $list = Get-List
    Check 'a search that matches nothing says no chat matches' ($list.Count -eq 1 -and $list[0][0] -eq 'empty' -and $list[0][2] -eq 'no chat matches') "list $(Get-Text 'list')"
    Send-Drive 'set search'
    Check 'a cleared search is the Cut off chats alone again' ((Get-List).Count -eq 2) "list $(Get-Text 'list')"
    function Get-Ring { $s = @(); foreach ($i in 1..6) { Send-Drive 'key tab'; $s += (Get-Text 'focus') }; (@($s | Sort-Object -Unique)) -join ',' }
    Send-Drive 'set search Mk5'
    $during = Get-Ring
    Send-Drive 'set search'
    $after = Get-Ring
    Check 'while a search is typed the queue gives its place to what it finds, and is back once it is emptied' ($during -eq 'chats,search' -and $after -eq 'queue,search') "during $during after $after"

    # --- K27, K15: the pick asks for the chat's card, the console staying; what each action says
    Send-Drive 'pick nothing-like-this'
    Check 'every action says what it did: a pick that finds no chat says so, and picks none' (
        (Get-Text 'status') -eq 'no chat nothing-like-this in the list' -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'picked') -eq '') "status $(Get-Text 'status') picked $(Get-Text 'picked')"
    Send-Drive 'pick s:open1'
    Check 'a pick reaches only what is listed: with no search an open chat is not, and nothing is asked' (
        (Get-Text 'status') -eq 'no chat s:open1 in the list' -and -not $p.HasExited -and -not (Test-Path -LiteralPath $writeFile)) "status $(Get-Text 'status')"
    Send-Line $p 'say warn the chats changed - here they are now'
    $null = Wait-For { (Get-Text 'status') -eq 'the chats changed - here they are now' } 4000
    Check 'every action says what it did: a line from the host says it in its tone' ((Get-Text 'status') -eq 'the chats changed - here they are now' -and (Get-Text 'status-tone') -eq 'warn') "status $(Get-Text 'status') tone $(Get-Text 'status-tone')"
    Send-Line $p 'say error the watcher did not start'
    $null = Wait-For { (Get-Text 'status-tone') -eq 'error' } 4000
    Send-Line $p 'say loud not a tone'
    Start-Sleep -Milliseconds 700
    Check 'every action says what it did: error is a tone too, and a tone that is not one says nothing' (
        (Get-Text 'status') -eq 'the watcher did not start' -and (Get-Text 'status-tone') -eq 'error') "status $(Get-Text 'status') tone $(Get-Text 'status-tone')"
    Send-Drive 'set search the'
    $r = Send-Ask $p 'pick s:open1'
    Check 'a pick asks for the card: the chat goes to the panel in console-write.json, the host is told write, and the console stays up beside it' (
        (Test-Asked $r 'open1') -and $r.Ask.title -eq 'add the search box' -and $r.Ask.cwd -eq $Data -and (Get-Log) -match 'console: said \(dim\) opening add the search box') "ask $(ConvertTo-Json $r.Ask -Compress) verbs $($r.Verbs) stayed $($r.Stayed) / $(Get-Log)"
    Stop-Console $p
    $p = Start-Console 'show'
    $null = Wait-Word $p
    Send-Drive 'set search the'
    $null = Wait-For { (Get-Text 'list') -like '*recent:recent-0*' } 8000
    $r = Send-Ask $p 'pick recent-0'
    # the console holds no folder for a chat of the index (as the WPF console's list): the send finds it from the transcript
    Check 'a pick of a chat of the index asks for its card with its provider, title and transcript, and no folder' (
        (Test-Asked $r 'recent-0') -and $r.Ask.provider -eq 'claude' -and $r.Ask.title -eq $recentTitles[0] -and $r.Ask.cwd -eq '' -and $r.Ask.path -eq 'C:\nowhere\r0.jsonl') "ask $(ConvertTo-Json $r.Ask -Compress) verbs $($r.Verbs) stayed $($r.Stayed)"
    Stop-Console $p
    $script:snapCustom = $null

    # --- K18: nothing in the index and none read
    Remove-Item -LiteralPath $indexCsv -Force
    Write-Snap
    $p = Start-Console 'show'
    $null = Wait-Word $p
    $null = Wait-For { (Get-Text 'index') -match '^none 0 chats' } 8000
    $bare = Get-List
    Send-Drive 'set search anything'
    $null = Wait-For { (Get-Text 'list') -match "`tno chat matches`t" } 8000
    $list = Get-List
    Check 'a list with no chat and no index: nothing with no search, no chat matches for one' ($bare.Count -eq 0 -and $list.Count -eq 1 -and $list[0][2] -eq 'no chat matches') "bare $($bare.Count) list $(Get-Text 'list') index $(Get-Text 'index')"
    Stop-Console $p

    # --- K51: an index 10 minutes old is synced once, in the console's own process (1.3.37), from the homes the environment names
    $root = Split-Path $Data -Parent
    $stub = Join-Path $root 'src\overlay-step.ps1'
    New-Item -ItemType Directory -Force (Split-Path $stub -Parent) | Out-Null
    try {
        # the stand-in step of the later scenarios; this one must not run it, so it counts its runs
        $ran = Join-Path $Data 'native\console-index-ran.txt'
        New-Item -ItemType Directory -Force (Split-Path $ran -Parent) | Out-Null
        Set-Content -LiteralPath $stub -Encoding Ascii -Value @'
param([string]$In, [string]$Out, [int]$Watcher, [int64]$WatcherStart)
$op = (Get-Content -LiteralPath $In -Raw | ConvertFrom-Json).op
Add-Content -LiteralPath (Join-Path (Split-Path $Out -Parent) 'console-index-ran.txt') -Value $op
Set-Content -LiteralPath $Out -Encoding Ascii -Value '{"v":1,"ok":true,"error":null,"result":{"done":true,"say":[],"request":null}}'
exit 0
'@
        # a Claude home and a Codex home of its own: one transcript the old index does not hold
        $syncClaude = Join-Path $Data 'claude-sync'
        $syncCodex = Join-Path $Data 'codex-sync'
        $syncProj = Join-Path $syncClaude 'projects\m9-sync'
        New-Item -ItemType Directory -Force $syncProj, $syncCodex | Out-Null
        $syncId = [guid]::NewGuid().ToString()
        Write-Utf8 (Join-Path $syncProj "$syncId.jsonl") ((@{ type = 'user'; sessionId = $syncId; cwd = $Data; message = @{ role = 'user'; content = 'a chat the sync finds' } } | ConvertTo-Json -Compress) + "`n")
        $syncEnv = @{ CHATQ_CONSOLE_NOSYNC = $null; CLAUDE_CONFIG_DIR = $syncClaude; CODEX_HOME = $syncCodex }
        Write-Index @('an old chat') ([datetime]::Now.AddHours(-1))
        Write-Snap
        $p = Start-Console 'show' -Extra $syncEnv
        $null = Wait-Word $p
        $syncing = Wait-For { (Get-Text 'index') -match ' 1 syncs$' -and (Get-Log) -match 'console: index synced \(fresh 1, wrote true\) in \d+ ms' -and (Get-Text 'index') -match '^read 1 chats' } 25000
        Start-Sleep -Milliseconds 3500
        $csv = [IO.File]::ReadAllText((Join-Path $Data 'chat-index.csv'))
        Check 'an old index syncs once: the console reads the homes in its own process, writes the index, reads it again, and the next passes do not sync it again' (
            $syncing -and (Get-Text 'index') -match '^read 1 chats, 1 syncs$' -and ([regex]::Matches((Get-Log), 'syncing it')).Count -eq 1 -and ([regex]::Matches((Get-Log), 'index synced')).Count -eq 1 -and $csv.Contains($syncId) -and -not $csv.Contains('an old chat')) "index $(Get-Text 'index') csv $csv / $(Get-Log)"
        Check 'the index sync starts no step' (-not (Test-Path -LiteralPath $ran)) "ran $(Get-Content -LiteralPath $ran -ErrorAction SilentlyContinue)"
        Stop-Console $p
        Remove-Item -LiteralPath $syncClaude, $syncCodex -Recurse -Force -ErrorAction SilentlyContinue
        # an index written now is not old: no sync
        Remove-Item -LiteralPath $ran -Force -ErrorAction SilentlyContinue
        Write-Index @('a new chat') ([datetime]::Now)
        $p = Start-Console 'show' -Extra @{ CHATQ_CONSOLE_NOSYNC = $null }
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 1 chats' } 8000
        Start-Sleep -Milliseconds 2500
        Check 'a new index is not synced' ((Get-Text 'index') -eq 'read 1 chats, 0 syncs' -and -not (Test-Path -LiteralPath $ran)) "index $(Get-Text 'index')"
        Stop-Console $p
        # --- the chat acts (K20, K21, K22, K25, K26): the buttons of the chat list, pressed by the drive line `click <id>`
        $g = @(1..6 | ForEach-Object { [guid]::NewGuid().ToString() })
        $queueDir = Join-Path $Data 'queue'
        $projDir = Join-Path $Data 'claude\projects\m9-acts'
        $openLog = Join-Path $Data 'open-seam.txt'
        New-Item -ItemType Directory -Force $queueDir, $projDir | Out-Null
        function New-Transcript([string]$Id) {
            $f = Join-Path $projDir "$Id.jsonl"
            Write-Utf8 $f ((@{ type = 'user'; sessionId = $Id; cwd = $Data; message = @{ role = 'user'; content = 'a prompt' } } | ConvertTo-Json -Compress) + "`n")
            $f
        }
        function New-Job([hashtable]$J) { Write-Utf8 (Join-Path $queueDir "$($J.id).json") (ConvertTo-Json ([pscustomobject]$J) -Depth 5) }
        $nowA = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        function New-Row([string]$Key, [string]$Kind, [string]$Status, [string]$Id, [string]$Title, [hashtable]$More = @{}) {
            $r = [ordered]@{ key = $Key; kind = $Kind; status = $Status; provider = 'claude'; sessionId = $Id; title = $Title; project = 'Mk5'; stateText = $Status; since = $nowA - 60000; cwd = $Data; where = 'vscode' }
            foreach ($k in $More.Keys) { $r[$k] = $More[$k] }
            $r
        }
        $actRows = @(
            (New-Row "c:$($g[0])" 'cutoff' 'cutoff' $g[0] 'finish the queue pane')
            (New-Row "c:$($g[1])" 'cutoff' 'cutoff' $g[1] 'a queued continue' @{ auto = @{ state = 'armed'; jobId = 'job-dc' } })
            (New-Row "s:$($g[2])" 'session' 'idle' $g[2] 'delete me' @{ where = 'here' })
            (New-Row "s:$($g[3])" 'session' 'idle' $g[3] 'a queued prompt holds me' @{ where = 'here' })
            (New-Row "s:$($g[4])" 'session' 'busy' $g[4] 'busy chat')
        )
        New-Job @{ id = 'job-dc'; seq = 7; state = 'queued'; sessionId = $g[1]; title = 'queued continue'; cutUuid = 'cut-uu'; auto = @{ why = 'limit' } }
        New-Job @{ id = 'job-dj'; seq = 9; state = 'queued'; sessionId = $g[5]; title = 'another continue'; cutUuid = 'cut-vv'; auto = @{ why = 'limit' } }
        New-Job @{ id = 'job-q3'; seq = 8; state = 'queued'; sessionId = $g[3]; title = 'a queued prompt' }
        $t2 = New-Transcript $g[2]
        $t3 = New-Transcript $g[3]
        $t5 = New-Transcript $g[5]
        Remove-Item -LiteralPath $openLog, $ran -Force -ErrorAction SilentlyContinue
        $script:snapRows = 0
        $script:snapCustom = $actRows
        $script:snapHeader = @{ ask = @{ count = 2; resetsAt = $null; restart = 0; keys = @('k1', 'k2') }; watcher = 'running' }
        $script:snapCounts = @{ queued = 2; running = 0; cutOff = 2 }
        $script:snapConfig = @{}
        Write-Index @('a pool chat to delete') ([datetime]::Now) @($g[5])
        Write-Snap
        $p = Start-Console 'show' -Extra @{ CHATQ_CONSOLE_OPEN = $openLog }
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'rows') -eq '5' -and (Get-Text 'index') -match '^read 1 chats' } 8000
        $bare = Get-List
        $bareKeys = ($bare | ForEach-Object { $_[1] }) -join ','
        $bareActs = Get-Text 'row-acts'
        Check 'with no search the list is the Cut off chats alone, with their buttons' (
            $bareKeys -eq "head:cutoff,cutoff:$($g[0]),cutoff:$($g[1])" -and $bareActs -match "cutoff:$($g[0])`tContinue`t" -and $bareActs -notmatch 'session:') "keys $bareKeys acts $bareActs"
        # every chat here has a "t" in its title or project: the open and recent lines come with it
        Send-Drive 'set search t'
        $acts = @{}
        foreach ($l in @((Get-Text 'row-acts') -split "`n" | Where-Object { $_ })) { $f = @($l -split "`t"); $acts[$f[0]] = $f }
        $head = @((Get-Text 'head-acts') -split "`n" | Where-Object { $_ } | ForEach-Object { , @($_ -split "`t") })
        Check 'the buttons of each line: Continue or Don''t continue, Open, Delete as the chat allows, and the header''s tips' (
            $acts["cutoff:$($g[0])"][1] -eq 'Continue' -and $acts["cutoff:$($g[0])"][2] -eq 'Open' -and $acts["cutoff:$($g[0])"][3] -eq 'Delete' -and $acts["cutoff:$($g[0])"][4] -ne '' -and
            $acts["cutoff:$($g[1])"][1] -eq 'Don''t continue' -and $acts["session:$($g[2])"][1] -eq '' -and $acts["session:$($g[2])"][3] -eq 'Delete' -and
            $acts["session:$($g[4])"][2] -eq 'Open' -and $acts["session:$($g[4])"][3] -eq '' -and
            $head.Count -eq 1 -and $head[0][1] -ne '' -and $head[0][2] -ne '') "acts $(Get-Text 'row-acts') / head $(Get-Text 'head-acts')"

        # --- K20: Continue, Continue all
        Write-Snap
        Send-Drive "click continue:cutoff:$($g[0])"
        $c1 = Get-Verbs "continue c:$($g[0])"
        $st1 = Get-Text 'status'
        Send-Drive "click continue:cutoff:$($g[0])"
        $c2 = Get-Verbs "continue c:$($g[0])"
        Check 'continue writes the verb line with the chat''s snapshot key, and says a moment while the host has not answered' (
            $c1 -eq 1 -and $c2 -eq 1 -and $st1 -like 'a moment*' -and (Get-Text 'status') -eq 'a moment') "verbs $c1 $c2 status $st1 / $(Get-Text 'status') / $(Get-Cmd)"
        Send-Line $p "say dim Queued #4, a continue for finish the queue pane"
        $null = Wait-For { (Get-Text 'status') -like 'Queued #4*' } 4000
        Write-Snap
        Send-Drive "click continue-all"
        Check 'continue all writes one verb line with every cut-off chat in the list''s order, after the host has answered' (
            (Get-Verbs "continue c:$($g[0]),c:$($g[1])") -eq 1 -and (Get-Text 'status') -like 'a moment*') "cmd $(Get-Cmd) status $(Get-Text 'status')"

        # --- K21: Leave them, and an answer that is stale
        Send-Line $p "say dim Queued #5 and #6"
        $null = Wait-For { (Get-Text 'status') -like 'Queued #5*' } 4000
        Write-Snap
        Send-Drive 'click leave'
        Check 'leave writes ask-leave with the ask''s own keys' ((Get-Verbs 'ask-leave k1,k2') -eq 1 -and (Get-Text 'status') -eq 'leaving them as they are') "cmd $(Get-Cmd) status $(Get-Text 'status')"
        $script:snapCustom = @($actRows | Where-Object { $_.key -ne "s:$($g[4])" })
        Write-Snap
        Send-Line $p 'answer stale'
        $null = Wait-For { (Get-Text 'status') -eq 'the chats changed - here they are now' } 4000
        $list = Get-List
        Check 'an answer that is stale redraws the list and says the chats changed' (
            (Get-Text 'status') -eq 'the chats changed - here they are now' -and (Get-Text 'status-tone') -eq 'warn' -and ((($list | ForEach-Object { $_[1] }) -join ',') -notlike "*session:$($g[4])*")) "status $(Get-Text 'status') list $(Get-Text 'list')"
        $script:snapCustom = $actRows
        Write-Snap
        $null = Wait-For { (Get-Text 'rows') -eq '5' } 4000

        # --- K22: Don't continue, from a row and from a queued job
        $jobDc = Join-Path $queueDir 'job-dc.json'
        $jobDj = Join-Path $queueDir 'job-dj.json'
        Send-Drive "click dont:cutoff:$($g[1])"
        $null = Wait-For { -not (Test-Path -LiteralPath $jobDc) } 4000
        $jobsLog = Join-Path $Data 'logs\jobs.log'
        Check 'don''t continue removes the continue: the job''s file goes, the status says so, the jobs log names the console' (
            -not (Test-Path -LiteralPath $jobDc) -and (Get-Text 'status') -like '#7 removed - *will not be continued after this reset' -and (Get-Text 'status-tone') -eq 'dim' -and
            (Test-Path -LiteralPath $jobsLog) -and ([IO.File]::ReadAllText($jobsLog) -match 'removed by the console')) "status $(Get-Text 'status') log $(if (Test-Path -LiteralPath $jobsLog) { [IO.File]::ReadAllText($jobsLog) })"
        Send-Drive "click dont:cutoff:$($g[1])"
        Check 'don''t continue on a continue that is gone says so' ((Get-Text 'status') -eq 'that continue is gone already' -and (Get-Text 'status-tone') -eq 'warn') "status $(Get-Text 'status')"
        Send-Drive 'click dontjob:job-dj'
        $null = Wait-For { -not (Test-Path -LiteralPath $jobDj) } 4000
        Check 'don''t continue by a queued job''s id removes it with no row' (-not (Test-Path -LiteralPath $jobDj) -and (Get-Text 'status') -like '#9 removed - *') "status $(Get-Text 'status')"

        # --- K25: Open, through the seam
        Send-Drive "click open:session:$($g[2])"
        $null = Wait-For { (Test-Path -LiteralPath $openLog) -and (Get-Verbs "opened s:$($g[2]) 0") -eq 1 } 5000
        $seam = if (Test-Path -LiteralPath $openLog) { [IO.File]::ReadAllText($openLog) } else { '' }
        Check 'open starts the child: its command line reaches the seam with the chat, its folder and the claude home, and the host is told how it ended' (
            $seam -like "*Show-ChatFresh -Via chip -SessionId '$($g[2])' -Cwd '$Data'*" -and $seam -like "*-ConfigDir '$(Join-Path $Data 'claude')'*" -and (Get-Verbs "opened s:$($g[2]) 0") -eq 1 -and (Get-Text 'status') -eq 'now tracking ''delete me''') "seam $seam status $(Get-Text 'status') cmd $(Get-Cmd)"

        # --- K26: Delete asks first, a double-click is no answer, an ask runs out, the second click deletes
        Write-Snap
        Send-Drive "click delete:session:$($g[2])`nclick delete:session:$($g[2])"
        Check 'delete asks first: the first click asks sure?, the double-click''s second half is no answer, nothing is deleted' (
            (Get-Text 'delete-arm') -eq "session:$($g[2])" -and (Test-Path -LiteralPath $t2) -and ((Get-Text 'row-acts') -match "session:$($g[2])`t`t[^`t]*`tsure\?`t")) "arm $(Get-Text 'delete-arm') acts $(Get-Text 'row-acts')"
        $ran4 = Wait-For { (Get-Text 'delete-arm') -eq '' } 9000
        Check 'delete''s ask runs out by itself and the line has Delete again' ($ran4 -and (Test-Path -LiteralPath $t2) -and ((Get-Text 'row-acts') -match "session:$($g[2])`t`t[^`t]*`tDelete`t")) "arm $(Get-Text 'delete-arm')"
        Send-Drive "click delete:session:$($g[4])"
        Check 'a chat that works is not deleted: it says why and asks nothing' ((Get-Text 'delete-arm') -eq '' -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'status') -like 'not while this chat works*') "status $(Get-Text 'status')"
        Write-Snap
        Send-Drive "click delete:session:$($g[2])"
        Start-Sleep -Milliseconds 700
        Send-Drive "click delete:session:$($g[2])"
        $null = Wait-For { -not (Test-Path -LiteralPath $t2) } 8000
        Check 'delete deletes on the second click: the transcript goes, the status says Deleted, the ask is gone' (
            -not (Test-Path -LiteralPath $t2) -and (Get-Text 'delete-arm') -eq '' -and (Get-Text 'status') -like 'Deleted "*"*') "status $(Get-Text 'status') file $(Test-Path -LiteralPath $t2)"
        # a queued prompt holds the chat: the step `delete` does it, not this process
        Write-Snap
        Send-Drive "click delete:session:$($g[3])"
        Start-Sleep -Milliseconds 700
        Send-Drive "click delete:session:$($g[3])"
        $null = Wait-For { (Test-Path -LiteralPath $ran) -and (Get-Text 'status') -eq 'Deleted.' } 20000
        $stepRuns = @(Get-Content -LiteralPath $ran -ErrorAction SilentlyContinue)
        Check 'a chat a queued prompt holds is deleted by the step delete, in Windows PowerShell, and its words are said' (
            $stepRuns.Count -eq 1 -and $stepRuns[0] -eq 'delete' -and (Test-Path -LiteralPath $t3) -and (Get-Text 'status') -eq 'Deleted.') "runs $($stepRuns -join ',') status $(Get-Text 'status')"
        # a chat of the index with no row of the snapshot
        $poolKey = "recent:$($g[5])"
        Write-Snap
        $null = Wait-For { (Get-Text 'list') -match [regex]::Escape($poolKey) } 6000
        Send-Drive "click delete:$poolKey"
        Check 'a pool chat asks first too' ((Get-Text 'delete-arm') -eq $poolKey -and (Test-Path -LiteralPath $t5)) "arm $(Get-Text 'delete-arm')"
        Start-Sleep -Milliseconds 700
        Send-Drive "click delete:$poolKey"
        $null = Wait-For { -not (Test-Path -LiteralPath $t5) } 8000
        Check 'a pool chat deletes: the index''s chat, found on disk by its id' (-not (Test-Path -LiteralPath $t5) -and (Get-Text 'status') -like 'Deleted "*"*') "status $(Get-Text 'status')"
        Stop-Console $p

        # --- K25: no seam and no script to run: the open says it did not start, and the host is told. On the PowerShell
        # route (CHATQ_OPEN=ps): the native open, the default, starts no script and ends with its own code
        $script:snapCustom = $actRows
        Write-Snap
        $p = Start-Console 'show' -Extra @{ CHATQ_OPEN = 'ps' }
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'rows') -eq '5' } 6000
        Send-Drive 'set search t'
        Send-Drive "click open:session:$($g[4])"
        $null = Wait-For { (Get-Verbs "opened s:$($g[4]) nostart") -eq 1 } 4000
        Check 'an open that cannot start says so and tells the host nostart' (
            (Get-Verbs "opened s:$($g[4]) nostart") -eq 1 -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'status') -like 'could not open*') "status $(Get-Text 'status') cmd $(Get-Cmd)"
        Stop-Console $p
        $script:snapCustom = $null

        # --- the queue (K40, K41, K43, K49, K50): the queue list and the details of the job picked
        # the jobs in files of their own, the claude and codex homes and the user profile in this folder, so the
        # watcher's blocks are read from nowhere else
        $homeQ = Join-Path $Data 'home'
        $logsDir = Join-Path $Data 'logs'
        $autoDir = Join-Path $Data 'auto'
        New-Item -ItemType Directory -Force $homeQ, (Join-Path $Data 'claude'), (Join-Path $Data 'codex'), $logsDir, $autoDir | Out-Null
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force
        $inv = [Globalization.CultureInfo]::InvariantCulture
        function Get-Ago([double]$Minutes) { [DateTime]::UtcNow.AddMinutes(-$Minutes).ToString('yyyy-MM-ddTHH:mm:ssZ', $inv) }
        function Get-Jobs { @((Get-Text 'jobs') -split "`n" | Where-Object { $_ } | ForEach-Object { , @($_ -split "`t") }) }
        function Get-JobLines { @((Get-Text 'job-lines') -split "`n" | Where-Object { $_ }) }
        function Get-JobActs { $a = @{}; foreach ($l in ((Get-Text 'job-acts') -split "`n" | Where-Object { $_ })) { $f = @($l -split "`t"); $a[$f[0]] = $f }; $a }
        # the box's top line: number, title, state words, tone, the bin's words, id and tip
        function Get-Head { , @((Get-Text 'job-head') -split "`t") }
        function Select-Job([string]$Id) { Send-Drive "click job:$Id"; $null = Wait-For { (Get-Text 'job') -eq $Id } 4000 }
        # the words of the bin on a job's row: Remove, sure?, or none
        function Get-Bin([string]$Id) { $r = @(Get-Jobs | Where-Object { $_[0] -eq $Id }); if ($r.Count) { "$($r[0][7])" } else { 'no row' } }
        $sq = [guid]::NewGuid().ToString()
        $sqa = [guid]::NewGuid().ToString()
        New-Job @{ id = 'jq-run'; seq = 21; state = 'running'; title = 'run the build'; provider = 'claude'; kind = 'followup'; cwd = $Data; sessionId = $sq; startedAt = (Get-Ago 30); promptFile = 'jq-run.prompt.md' }
        Write-Utf8 (Join-Path $queueDir 'jq-run.prompt.md') "Run the build and say what broke`n"
        New-Job @{ id = 'jq-wait'; seq = 22; state = 'queued'; title = 'write the notes'; provider = 'claude'; kind = 'followup'; mode = 'acceptEdits'; cwd = $Data; sessionId = $sq
            deferUntil = (Get-Ago -180); deferSince = (Get-Ago 10); deferWhy = 'background'; deferNote = 'npm run build'; promptFile = 'jq-wait.prompt.md' }
        Write-Utf8 (Join-Path $queueDir 'jq-wait.prompt.md') "Summarise the build for the changelog`nand keep it short`n"
        New-Job @{ id = 'jq-cont'; seq = 23; state = 'queued'; title = 'a plain continue'; provider = 'claude'; kind = 'continue'; cwd = $Data; sessionId = [guid]::NewGuid().ToString(); cutUuid = 'cut-p' }
        New-Job @{ id = 'jq-auto'; seq = 24; state = 'queued'; title = 'finish the queue pane'; provider = 'claude'; kind = 'continue'; cwd = $Data; sessionId = $sqa; cutUuid = 'cut-a'; auto = @{ why = 'limit' } }
        Write-Utf8 (Join-Path $autoDir "${sqa}_cut-a.json") (ConvertTo-Json @{ why = 'overloaded'; cutAt = (Get-Ago 20) })
        $hist = @(1..7 | ForEach-Object { @{ at = (Get-Ago (60 - $_)); state = 'queued'; why = "step $_" } })
        # its chat's transcript is a file, so the details offer Open in VS Code
        $chatFile = Join-Path $Data 'jq-done-chat.jsonl'
        Write-Utf8 $chatFile '{}'
        New-Job @{ id = 'jq-done'; seq = 25; state = 'done'; title = 'add the search box'; provider = 'claude'; kind = 'followup'; cwd = $Data; sessionId = $sq; path = $chatFile; endedAt = (Get-Ago 5); result = @{ excerpt = 'kept' }; history = $hist; promptFile = 'jq-done.prompt.md' }
        Write-Utf8 (Join-Path $queueDir 'jq-done.prompt.md') "Add a search box above the list`n"
        New-Item -ItemType Directory -Force (Join-Path $queueDir 'jq-done') | Out-Null
        Write-Utf8 (Join-Path $queueDir 'jq-done\a.txt') '12345'
        Write-Utf8 (Join-Path $queueDir 'jq-done\b.txt') '1234567890'
        Write-Utf8 (Join-Path $logsDir 'jq-done.jsonl') (@(
                '{"type":"system","subtype":"init","session_id":"x","model":"m","permissionMode":"p","claude_code_version":"1"}'
                '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"a.txt"}}]}}'
                '{"type":"assistant","message":{"content":[{"type":"text","text":"All done with the search box."}]}}'
                '{"type":"result","subtype":"success","num_turns":2,"duration_ms":1000}'
            ) -join "`n")
        New-Job @{ id = 'jq-fail'; seq = 26; state = 'failed'; title = 'port the index reader'; provider = 'claude'; kind = 'followup'; cwd = $Data; endedAt = (Get-Ago 120); result = @{ reason = 'it broke' } }
        New-Job @{ id = 'jq-old'; seq = 27; state = 'done'; title = 'too old to list'; provider = 'claude'; kind = 'followup'; cwd = $Data; endedAt = (Get-Ago (3 * 24 * 60)) }
        New-Job @{ id = 'jq-big'; seq = 28; state = 'done'; title = 'a very long run'; provider = 'claude'; kind = 'followup'; cwd = $Data; endedAt = (Get-Ago 60); result = @{ excerpt = 'kept' } }
        $sw = [IO.StreamWriter]::new((Join-Path $logsDir 'jq-big.jsonl'), $false, [Text.UTF8Encoding]::new($false))
        for ($i = 1; $i -le 30000; $i++) { $sw.Write('{"type":"assistant","message":{"content":[{"type":"text","text":"line ' + $i.ToString('000000') + ' xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"}]}}' + "`n") }
        $sw.Dispose()
        $script:snapRows = 0
        $script:snapCustom = $null
        $script:snapHeader = @{ watcher = 'running' }
        $script:snapCounts = @{}
        Write-Snap
        $qOpen = Join-Path $Data 'open-queue.txt'
        $box = @{ CLAUDE_CONFIG_DIR = (Join-Path $Data 'claude'); CODEX_HOME = (Join-Path $Data 'codex'); GEMINI_CLI_HOME = (Join-Path $Data 'gemini-cli'); USERPROFILE = $homeQ; CHATQ_CONSOLE_OPEN = $qOpen }
        $p = Start-Console 'show' -Extra $box
        $null = Wait-Word $p
        $null = Wait-For { (Get-Jobs).Count -eq 7 } 10000
        $jobs = Get-Jobs
        $ids = @($jobs | ForEach-Object { $_[0] })
        $by = @{}
        foreach ($j in $jobs) { $by[$j[0]] = $j }
        # K40: the open jobs first, then the last day's, the latest end first; a job of 3 days ago is not there
        Check 'queue list: the open jobs first, then the last day''s newest first, and not the old' (
            $ids.Count -eq 7 -and (@($ids[0..3] | Sort-Object) -join ',') -eq 'jq-auto,jq-cont,jq-run,jq-wait' -and ($ids[4..6] -join ',') -eq 'jq-done,jq-big,jq-fail' -and -not $by.ContainsKey('jq-old')) "ids $($ids -join ',')"
        Check 'queue list: a line says its number, title, prompt''s first line and where it stands, in the state''s tone' (
            $by['jq-run'][1] -eq '#21' -and $by['jq-run'][2] -eq 'run the build' -and $by['jq-run'][3] -eq 'Run the build and say what broke' -and $by['jq-run'][4] -like 'running since*' -and $by['jq-run'][5] -eq 'running' -and
            $by['jq-wait'][3] -eq 'Summarise the build for the changelog' -and $by['jq-wait'][4] -like 'waits for a background command*' -and $by['jq-wait'][5] -eq 'queued' -and
            $by['jq-cont'][3] -eq 'continue' -and $by['jq-auto'][4] -like 'auto-continues*' -and
            $by['jq-done'][4] -like 'done*' -and $by['jq-done'][5] -eq 'busy' -and $by['jq-fail'][4] -eq 'failed - it broke' -and $by['jq-fail'][5] -eq 'error' -and
            -not ($jobs | Where-Object { $_[6] -eq '1' })) "jobs $(Get-Text 'jobs')"
        Check 'queue list: nothing is picked, and no sheet is up' ((Get-Text 'job') -eq '' -and (Get-Text 'sheet') -eq '' -and (Get-Text 'job-lines') -eq '') "job $(Get-Text 'job') sheet $(Get-Text 'sheet')"

        $g1 = @((Get-Text 'groups') -split "`n" | Where-Object { $_ })
        $gf = @("$($g1[0])" -split "`t")
        Check 'queue list: the jobs stand under their project''s heading, which says its name, folder and how many' (
            $g1.Count -eq 1 -and $gf[0] -ne '' -and $gf[1] -eq $Data -and $gf[2] -eq '7') "groups $(Get-Text 'groups')"

        $dirPlus = Join-Path $Data 'claude'
        Send-Drive "click newin:$Data"
        $plus1 = "$(Get-Text 'sheet')|$(Get-Text 'focus')|$(Get-Text 'folder')"
        Send-Drive "click newin:$dirPlus"
        $plus2 = "$(Get-Text 'sheet')|$(Get-Text 'focus')|$(Get-Text 'folder')"
        Send-Drive "click newin:$dirPlus"
        $plus3 = Get-Text 'sheet'
        Check 'a heading''s + opens the form for its folder, the prompt with the keys; another project''s + moves it; the same + again shuts it' (
            $plus1 -eq "form|prompt|$Data" -and $plus2 -eq "form|prompt|$dirPlus" -and $plus3 -eq '') "first $plus1 second $plus2 third $plus3"

        Send-Drive "click newin:$Data"
        $formed = Get-Text 'sheet'
        Select-Job 'jq-run'
        $null = Wait-For { (Get-Text 'sheet') -eq 'details' } 4000
        Check 'a job picked puts its details where the new chat''s form was' ($formed -eq 'form' -and (Get-Text 'sheet') -eq 'details' -and (Get-Text 'compose') -eq 'none' -and (Get-Text 'job') -eq 'jq-run') "sheet $formed then $(Get-Text 'sheet') compose $(Get-Text 'compose') job $(Get-Text 'job')"

        # K41: the details of a waiting job: the top line, the box with its prompt, provider line, held command, When
        Select-Job 'jq-wait'
        $null = Wait-For { (Get-Text 'edit-shown') -eq 'true' -and (Get-Text 'edit') -like 'Summarise*' } 6000
        $jl = Get-JobLines
        $ja = Get-JobActs
        $hd = Get-Head
        Check 'details: the top line has the number, title, state words and Remove; the lines the provider line and the command a background hold waits for' (
            $hd[0] -eq '#22' -and $hd[1] -eq 'write the notes' -and $hd[2] -like 'waits for a background command*' -and $hd[3] -eq 'queued' -and $hd[4] -eq 'Remove' -and $hd[5] -eq 'remove:jq-wait' -and
            $jl[0] -like "faint`tclaude ? followup ? acceptEdits ? *" -and ($jl -contains "dim`tthe command: npm run build")) "head $($hd -join ' | ') lines $($jl -join ' | ')"
        Check 'details: a waiting job''s box holds its prompt, with the pencil, the plane and the bin, a When list on In turn; no Write to this chat, Try now, First, Remove, Log or Cancel button' (
            (Get-Text 'edit-shown') -eq 'true' -and (Get-Text 'edit') -like 'Summarise the build*' -and (Get-Zone 'pencil').W -gt 0 -and (Get-Zone 'plane').W -gt 0 -and (Get-Zone 'bin').W -gt 0 -and
            ($jl -contains "chips`tWhen`tNow`tNext in line`t*In turn") -and (Get-Bin 'jq-wait') -eq 'Remove' -and
            -not $ja.ContainsKey('Write to this chat') -and -not $ja.ContainsKey('Try now') -and -not $ja.ContainsKey('First') -and -not $ja.ContainsKey('Remove') -and -not $ja.ContainsKey('Log') -and -not $ja.ContainsKey('Cancel')) "acts $(Get-Text 'job-acts') lines $($jl -join ' | ') bin $(Get-Bin 'jq-wait') edit [$(Get-Text 'edit')]"
        Select-Job 'jq-run'
        $ja = Get-JobActs
        $hd = Get-Head
        Check 'details: a running job''s bin is Cancel, its box empty for a message with no pencil, no When list, no bin on its row' (
            $hd[4] -eq 'Cancel' -and $hd[5] -eq 'cancel:jq-run' -and $hd[6] -like 'Stop the run*' -and (Get-Text 'edit-shown') -eq 'true' -and (Get-Text 'edit') -eq '' -and (Get-Zone 'pencil').W -eq 0 -and (Get-Zone 'plane').W -gt 0 -and
            -not $ja.ContainsKey('Cancel') -and -not (@(Get-JobLines) -like "chips`tWhen`t*") -and (Get-Bin 'jq-run') -eq '') "head $($hd -join ' | ') acts $(Get-Text 'job-acts') bin $(Get-Bin 'jq-run')"
        # K25 (D17): a Claude chat's run is watched from its details, by the same open as a list line's
        Check 'details: a running Claude job has Watch in VS Code, on, and no Open' (
            $ja.ContainsKey('Watch in VS Code') -and $ja['Watch in VS Code'][1] -eq 'jobopen:jq-run' -and $ja['Watch in VS Code'][2] -eq 'on' -and -not $ja.ContainsKey('Open in VS Code')) "acts $(Get-Text 'job-acts')"
        Send-Drive 'click jobopen:jq-run'
        $null = Wait-For { (Test-Path -LiteralPath $qOpen) -and ([IO.File]::ReadAllText($qOpen)) -like '*Show-ChatFresh*' } 6000
        $seam = if (Test-Path -LiteralPath $qOpen) { [IO.File]::ReadAllText($qOpen) } else { '' }
        Check 'details: Watch in VS Code starts the open for the job''s chat, its session and folder on the seam' (
            $seam -like "*Show-ChatFresh -Via chip -SessionId '$sq' -Cwd '$Data'*") "seam $seam status $(Get-Text 'status')"

        Send-Drive 'click cancel:jq-run'
        Check 'the Cancel bin asks first: sure?, and the run is left alone' (
            (Get-Text 'job-arm') -eq 'cancel:jq-run' -and (Get-Head)[4] -eq 'sure?' -and (Get-Text 'status') -eq 'cancel #21? Click the bin again within 5 s' -and
            ([IO.File]::ReadAllText((Join-Path $queueDir 'jq-run.json')) | ConvertFrom-Json).state -eq 'running') "arm $(Get-Text 'job-arm') status $(Get-Text 'status')"

        # K41: a continue auto-continue queued: its marker's note and Don't continue
        Select-Job 'jq-auto'
        $null = Wait-For { (Get-JobLines) -like "dim`t*529*" } 6000
        $jl = Get-JobLines
        $hd = Get-Head
        Check 'details: the auto-continue''s job says why its chat was cut off, and its bin is Don''t continue with the tip' (
            @($jl -like "dim`t*529*").Count -ge 1 -and $hd[4] -eq 'Don''t continue' -and $hd[5] -eq 'dontjob:jq-auto' -and $hd[6] -like 'Not for this 529 - *' -and (Get-Bin 'jq-auto') -eq '') "lines $($jl -join ' | ') head $($hd -join ' | ')"
        Send-Drive 'click dontjob:jq-auto'
        $null = Wait-For { -not (Test-Path -LiteralPath (Join-Path $queueDir 'jq-auto.json')) } 4000
        Check 'details: Don''t continue from the details removes the job and says so' (
            -not (Test-Path -LiteralPath (Join-Path $queueDir 'jq-auto.json')) -and (Get-Text 'status') -like '#24 removed - *') "status $(Get-Text 'status')"

        # K41, K49, K50: a job that is done: its reply, its attachments, the last six history rows
        Select-Job 'jq-done'
        $null = Wait-For { @(Get-JobLines | Where-Object { $_ -like "text`tAll done with the search box." }).Count -eq 1 } 8000
        $jl = Get-JobLines
        $ja = Get-JobActs
        $hd = Get-Head
        Check 'details: a finished job shows the reply, the last words of its run, Requeue (on), its bin Remove' (
            ($jl -contains "text`tAll done with the search box.") -and $ja['Requeue'][2] -eq 'on' -and $ja['Requeue'][3] -like 'Send it again*' -and (Get-Bin 'jq-done') -eq 'Remove' -and $hd[4] -eq 'Remove' -and $hd[5] -eq 'remove:jq-done' -and
            -not $ja.ContainsKey('Remove') -and -not $ja.ContainsKey('Log')) "lines $($jl -join ' | ') head $($hd -join ' | ')"
        Check 'details: a finished job whose chat has a transcript has Open in VS Code, on; one without has none' (
            $ja.ContainsKey('Open in VS Code') -and $ja['Open in VS Code'][1] -eq 'jobopen:jq-done' -and $ja['Open in VS Code'][2] -eq 'on' -and -not $ja.ContainsKey('Watch in VS Code')) "acts $(Get-Text 'job-acts')"
        Check 'attachments: a line says the files and their names' (@($jl -like "faint`t2 files (*): a.txt, b.txt").Count -eq 1) "lines $($jl -join ' | ')"
        Check 'details: the last six rows of the history, not the first' (
            @($jl -like "faint`t*  queued  step ?").Count -eq 6 -and -not (@($jl -like '*step 1').Count) -and @($jl -like '*step 7').Count -eq 1) "lines $($jl -join ' | ')"
        # K50: a log over 2 MB is read from its last 2 MB: the run's last words are its end's
        $bigLen = (Get-Item -LiteralPath (Join-Path $logsDir 'jq-big.jsonl')).Length
        Select-Job 'jq-big'
        $null = Wait-For { @(Get-JobLines | Where-Object { $_ -like "text`tline 030000 x*" }).Count -eq 1 } 15000
        $txt = Get-Text 'job-lines'
        Check 'last words: a log over 2 MB gives the last words of its end' (
            $bigLen -gt 3MB -and $txt.Contains("text`tline 030000 ") -and -not $txt.Contains('line 029999 ')) "len $bigLen"
        Select-Job 'jq-done'
        $null = Wait-For { (Get-JobLines) -contains "text`tAll done with the search box." } 8000
        Check 'last words: the next job picked has its own, not the one''s before' (
            ((Get-JobLines) -contains "text`tAll done with the search box.") -and -not (Get-Text 'job-lines').Contains('line 030000 ')) "lines $((Get-JobLines) -join ' | ')"

        # K43: the row's bin asks first, a double-click is no answer, an ask runs out, the second click removes
        $fj = Join-Path $queueDir 'jq-fail.json'
        Select-Job 'jq-fail'
        Send-Drive "click remove:jq-fail`nclick remove:jq-fail"
        $arm1 = Get-Text 'job-arm'
        $bin1 = Get-Bin 'jq-fail'
        Check 'remove asks first: the first click asks sure?, the double-click''s second half is no answer, nothing is removed' (
            $arm1 -eq 'jq-fail' -and (Test-Path -LiteralPath $fj) -and $bin1 -eq 'sure?' -and (Get-Text 'status') -like 'a double-click is not an answer*' -and (Get-Text 'status-tone') -eq 'warn') "arm $arm1 status $(Get-Text 'status') bin $bin1"
        $ran5 = Wait-For { (Get-Text 'job-arm') -eq '' } 9000
        Check 'remove asks first: the ask runs out by itself, the status says it was kept, the row has the bin again' (
            $ran5 -and (Test-Path -LiteralPath $fj) -and (Get-Text 'status') -like '#26 kept*' -and (Get-Bin 'jq-fail') -eq 'Remove') "status $(Get-Text 'status') bin $(Get-Bin 'jq-fail')"
        Select-Job 'jq-run'
        Send-Drive 'click remove:jq-run'
        Start-Sleep -Milliseconds 700
        Send-Drive 'click remove:jq-run'
        Check 'remove asks first: a running job is not removed, and it says to cancel it first' (
            (Test-Path -LiteralPath (Join-Path $queueDir 'jq-run.json')) -and (Get-Text 'status') -eq '#21 is running - cancel it first' -and (Get-Text 'status-tone') -eq 'warn') "status $(Get-Text 'status')"
        Select-Job 'jq-fail'
        Send-Drive 'click remove:jq-fail'
        Start-Sleep -Milliseconds 700
        Send-Drive 'click remove:jq-fail'
        $null = Wait-For { -not (Test-Path -LiteralPath $fj) } 5000
        Check 'remove asks first: the second click removes the job''s file, says so, and the sheet is gone' (
            -not (Test-Path -LiteralPath $fj) -and (Wait-For { (Get-Text 'sheet') -eq '' } 4000) -and (Get-Text 'status') -like 'removed #26*the chat itself stays' -and (Get-Text 'job-arm') -eq '' -and (Get-Text 'job') -eq '') "status $(Get-Text 'status') job $(Get-Text 'job')"
        $null = Wait-For { -not (Get-Jobs | Where-Object { $_[0] -eq 'jq-fail' }) } 5000
        Check 'queue list: a removed job is gone from the list' (-not (Get-Jobs | Where-Object { $_[0] -eq 'jq-fail' })) "jobs $(Get-Text 'jobs')"

        # K40: a job that appears in a file is read within a few seconds, with no one asking
        $reads = [int](Get-Text 'queue-reads')
        New-Job @{ id = 'jq-new'; seq = 29; state = 'queued'; title = 'written while it ran'; provider = 'claude'; kind = 'followup'; cwd = $Data }
        $seen = Wait-For { @(Get-Jobs | Where-Object { $_[0] -eq 'jq-new' }).Count -eq 1 } 6000
        Check 'queue list: a job file that appears is on the list within a few seconds, by a read of its own' ($seen -and [int](Get-Text 'queue-reads') -gt $reads) "reads $reads -> $(Get-Text 'queue-reads')"

        # an ended job of a project with no VS Code window is left out, unless searched; an open folder has a heading
        $dirWin = Join-Path $Data 'open-project'
        $script:snapWindows = @(@{ window = 'open-project'; cwd = $dirWin })
        Write-Snap
        $hid = Wait-For { (Get-Jobs).Count -eq 4 } 6000
        $heads = @((Get-Text 'groups') -split "`n" | Where-Object { $_ } | ForEach-Object { $f = @($_ -split "`t"); "$($f[1])=$($f[2])" })
        Check 'queue list: with VS Code''s windows named, ended jobs of a project with none are hidden and a folder open with no job has its heading' (
            $hid -and -not (Get-Jobs | Where-Object { $_[0] -eq 'jq-done' }) -and $heads.Count -eq 2 -and $heads -contains "$Data=4" -and $heads -contains "$dirWin=0") "jobs $(Get-Text 'jobs') groups $(Get-Text 'groups')"
        Send-Drive 'set search search box'
        Check 'queue list: a search shows a matching job, hidden or not' (@(Get-Jobs | Where-Object { $_[0] -eq 'jq-done' }).Count -eq 1) "jobs $(Get-Text 'jobs')"
        Send-Drive 'set search'
        $script:snapWindows = $null
        Write-Snap
        $null = Wait-For { (Get-Jobs).Count -eq 6 } 6000

        Select-Job 'jq-wait'
        $null = Wait-For { (Get-Text 'edit-shown') -eq 'true' } 4000
        $seen = @()
        foreach ($i in 1..8) { Send-Drive 'key tab'; $seen += (Get-Text 'focus') }
        Check 'key tab: with a job''s box up, its text, the search box and the queue go round' ((@($seen | Sort-Object -Unique) -join ',') -eq 'edit,queue,search') "seen $($seen -join ',')"
        Send-Drive 'click sheetclose'

        # the job's box and the form: each is shut by the sheetclose act and by Esc, the console still there; Esc with neither up does nothing
        foreach ($shut in @('click sheetclose', 'key esc')) {
            Select-Job 'jq-run'
            $null = Wait-For { (Get-Text 'sheet') -eq 'details' } 4000
            $was = Get-Text 'sheet'
            $bin = (Get-Zone 'bin').W
            Send-Drive $shut
            Check "$shut shuts a job's box: no job picked, the console still there" (
                $was -eq 'details' -and $bin -gt 0 -and (Get-Zone 'bin').W -eq 0 -and (Get-Text 'sheet') -eq '' -and (Get-Text 'job') -eq '' -and (Get-Text 'job-lines') -eq '' -and -not $p.HasExited) "sheet $was then $(Get-Text 'sheet') bin $bin job $(Get-Text 'job')"
            Send-Drive "click newin:$Data"
            $was = Get-Text 'sheet'
            Send-Drive $shut
            Check "$shut shuts the new chat's form, the console still there" (
                $was -eq 'form' -and (Get-Text 'sheet') -eq '' -and (Get-Text 'compose') -eq 'none' -and -not $p.HasExited) "sheet $was then $(Get-Text 'sheet') compose $(Get-Text 'compose')"
        }
        Send-Drive 'key esc'
        Check 'Esc after the sheet is shut does nothing: the console stays' (-not $p.WaitForExit(1000) -and (Get-Word).shown) (Get-Log)
        Stop-Console $p
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force
        $script:snapCustom = $null
        # --- the polish (K54, K55): the tips the window holds, the Tab ring, Enter and Space on a stop,
        # Up and Down in the two lists. One console with more chats and jobs than its lists show, so they scroll
        New-Job @{ id = 'job-dc'; seq = 7; state = 'queued'; sessionId = $g[1]; title = 'queued continue'; cutUuid = 'cut-uu'; auto = @{ why = 'limit' } }
        foreach ($i in 1..40) { New-Job @{ id = "jq-k$i"; seq = 40 + $i; state = 'queued'; title = "key job $i"; provider = 'claude'; kind = 'followup'; cwd = $Data } }
        $manyRows = @(1..30 | ForEach-Object { New-Row "s:$($g[0])-m$_" 'session' 'idle' "$($g[0])-m$_" "scroll chat $_" @{ where = 'here' } })
        $script:snapCustom = @($actRows) + $manyRows
        $script:snapHeader = @{ ask = @{ count = 2; resetsAt = $null; restart = 0; keys = @('k1', 'k2') }; watcher = 'running' }
        $script:snapCounts = @{ queued = 41; running = 0; cutOff = 2 }
        Write-Snap
        $p = Start-Console 'show' -Extra $box
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'rows') -eq '35' -and (Get-Jobs).Count -ge 43 } 12000
        function Get-LineRow([string]$Key) {
            $i = 0
            foreach ($l in (Get-List)) {
                if ($l[1] -eq $Key) { return $i }
                $i++
            }
            -1
        }
        function Get-View([string]$Id) { $v = @((Get-Text $Id) -split ' '); , @($v | ForEach-Object { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) }) }
        # the stops with the form open and no search: the chat list's is there only while a search is typed
        $ring = @('prompt', 'folder', 'when', 'send', 'search', 'queue')

        # the chats cut off are the queue's first rows, with their buttons' label
        $rows = Get-Jobs
        $cutActs = @{}
        foreach ($l in ((Get-Text 'row-acts') -split "`n" | Where-Object { $_ })) { $f = @($l -split "`t"); $cutActs[$f[0]] = $f }
        Check 'queue list: the chats cut off are its first rows, marked cut, with no first line, their state words, tone and Delete' (
            $rows.Count -eq 43 -and $rows[0][0] -eq "cutoff:$($g[0])" -and $rows[1][0] -eq "cutoff:$($g[1])" -and $rows[0][1] -eq 'cut' -and $rows[1][1] -eq 'cut' -and $rows[2][1] -like '#*' -and
            $rows[0][2] -eq 'finish the queue pane' -and $rows[0][3] -eq '' -and $rows[0][4] -ne '' -and $rows[0][5] -eq 'cutoff' -and $rows[0][7] -eq 'Delete' -and $rows[0][7] -eq $cutActs["cutoff:$($g[0])"][3]) "rows $($rows.Count): $($rows[0] -join '|') / $($rows[1] -join '|')"
        function Move-To([string]$Stop) {
            for ($i = 0; $i -lt 9 -and (Get-Text 'focus') -ne $Stop; $i++) { Send-Drive 'key tab' }
            (Get-Text 'focus') -eq $Stop
        }

        # K54: the tips of the window's own, and the ones a line carries
        $tl = @((Get-Text 'tips') -split "`n" | Where-Object { $_ } | ForEach-Object { , @($_ -split "`t") })
        Check 'tooltips: the window holds each tip of its own by its id, in the words of the WPF console' (
            (($tl | ForEach-Object { $_[0] }) -join ',') -eq 'search,prompt,folder,send,browse,name,whenbox,edit,queuetask' -and
            $tl[3][1] -eq 'Ctrl+Enter' -and $tl[0][1] -eq 'Search all chats: every word, in the title or the project. A chat clicked opens its card.' -and $tl[6][1] -eq 'how long from now: 90m, 2h, 1d' -and $tl[7][1] -eq 'Edits count until it sends' -and @($tl | Where-Object { -not $_[1] }).Count -eq 0) "tips $(Get-Text 'tips')"
        Send-Drive 'set search t'
        $rt = @{}
        foreach ($l in ((Get-Text 'row-tips') -split "`n" | Where-Object { $_ })) { $f = @($l -split "`t"); $rt[$f[0]] = $f }
        Check 'tooltips: a chat line''s Continue, Open and Delete have the panel''s words, Don''t continue says why, the header has Continue all and Leave them' (
            $rt["cutoff:$($g[0])"][1] -like 'Queue "Continue from where you left off."*' -and $rt["cutoff:$($g[0])"][2] -like 'Open this chat as a tab in its VS Code window*' -and $rt["cutoff:$($g[0])"][3] -like 'Delete this chat for good*' -and
            $rt["cutoff:$($g[1])"][1] -like '*Don''t send "continue" to this chat*' -and $rt["session:$($g[4])"][3] -eq '' -and $rt['head:cutoff'][4] -like 'Queue "Continue from where you left off."*' -and $rt['head:cutoff'][5] -ne '') "tips $(Get-Text 'row-tips')"

        Send-Drive 'set search'

        # K55: Tab goes round the ring in the order the spec gives, Shift+Tab the other way. The form's stops (prompt,
        # folder, When, Send) are there only while + has it open: without it the search box and the queue go round
        $seen = @()
        foreach ($i in 1..7) { Send-Drive 'key tab'; $seen += (Get-Text 'focus') }
        Check 'key tab: with no form and no search, the search box and the queue go round' (
            (@($seen | Sort-Object -Unique) -join ',') -eq 'queue,search' -and $seen[2] -eq $seen[0] -and $seen[3] -eq $seen[1]) "seen $($seen -join ',')"
        Send-Drive "click newin:$Data"
        $seen = @()
        foreach ($i in 1..9) { Send-Drive 'key tab'; $seen += (Get-Text 'focus') }
        $i0 = [array]::IndexOf($ring, $seen[0])
        $want = @(0..8 | ForEach-Object { $ring[($i0 + $_) % 6] })
        Check 'key tab: the keys go prompt, folder, When, Send, the search box, the queue, and round' (
            $i0 -ge 0 -and ($seen -join ',') -eq ($want -join ',') -and @($seen[0..5] | Sort-Object -Unique).Count -eq 6) "seen $($seen -join ',')"
        $seen = @()
        foreach ($i in 1..9) { Send-Drive 'key shift+tab'; $seen += (Get-Text 'focus') }
        $j0 = [array]::IndexOf($ring, $seen[0])
        $want = @(0..8 | ForEach-Object { $ring[(($j0 - $_) % 6 + 6) % 6] })
        Check 'key shift+tab: the same ring the other way, and round' ($j0 -ge 0 -and ($seen -join ',') -eq ($want -join ',')) "seen $($seen -join ',')"

        # K55: Enter and Space press the stop that has the keys
        # Send acts for real (the send section below): a new chat with nothing typed is refused here in the job's words, so each
        # press is told by the act in the log, and the write is waited out before the next line
        # a folder that is there, so the empty prompt is what is refused
        Send-Drive "set folder $Data"
        $onSend = Move-To 'send'
        Send-Drive 'key enter'
        $null = Wait-For { (Get-Log) -match 'console: act send' } 4000
        $null = Wait-For { $w = Get-Word; $w -and $w.underWay -eq $false } 15000
        $byEnter = ([regex]::Matches((Get-Log), 'console: act send')).Count
        Send-Line $p 'say dim cleared'
        $null = Wait-For { (Get-Text 'status') -eq 'cleared' } 3000
        Send-Drive 'key space'
        $null = Wait-For { ([regex]::Matches((Get-Log), 'console: act send')).Count -eq 2 } 4000
        $null = Wait-For { $w = Get-Word; $w -and $w.underWay -eq $false } 15000
        Check 'key enter and key space on Send press it: each is the Send act, and the window still has the keys on it' (
            $onSend -and -not $p.HasExited -and $byEnter -eq 1 -and ([regex]::Matches((Get-Log), 'console: act send')).Count -eq 2 -and (Get-Text 'focus') -eq 'send' -and (Get-Text 'status') -ne 'send: next wave') "focus $(Get-Text 'focus') status $(Get-Text 'status') acts $byEnter"

        # K55: Up and Down in the queue move a cursor of its own, bring it in view, and Enter or Space pick its line
        $jobIds = @(Get-Jobs | ForEach-Object { $_[0] })
        $onQueue = Move-To 'queue'
        $q0 = Get-Text 'queue-cursor'
        Send-Drive 'key down'
        $q1 = Get-Text 'queue-cursor'
        Send-Drive 'key down'
        $q2 = Get-Text 'queue-cursor'
        Send-Drive 'key up'
        $q3 = Get-Text 'queue-cursor'
        Check 'key down and key up in the queue: the first Down comes to the first row (a chat cut off), each key one line, nothing is picked' (
            $onQueue -and $jobIds.Count -eq 43 -and $jobIds[0] -eq "cutoff:$($g[0])" -and $q0 -eq '' -and $q1 -eq $jobIds[0] -and $q2 -eq $jobIds[1] -and $q3 -eq $jobIds[0] -and (Get-Text 'job') -eq '') "jobs $($jobIds.Count) cursor [$q0] [$q1] [$q2] [$q3] job $(Get-Text 'job')"
        Send-Drive ((1..30 | ForEach-Object { 'key down' }) -join "`n")
        $qdeep = Get-Text 'queue-cursor'
        $qat = [array]::IndexOf($jobIds, $qdeep)
        $qview = Get-View 'queue-view'
        # its project's heading is the line above the first job
        $qline = $qat + 1
        Check 'key down in the queue: the cursor''s line is scrolled into view' (
            $qat -eq 30 -and $qview[0] -lt 0 -and $qline * 22 -ge -$qview[0] -and $qline * 22 + 22 -le -$qview[0] + $qview[1]) "cursor $qdeep at $qat view $($qview -join ' ')"
        Send-Drive 'key enter'
        $null = Wait-For { (Get-Text 'sheet') -eq 'details' } 4000
        Check 'key enter in the queue picks the job the cursor is on: its details show' ((Get-Text 'job') -eq $qdeep -and (Get-Text 'sheet') -eq 'details') "job $(Get-Text 'job') sheet $(Get-Text 'sheet') cursor $(Get-Text 'queue-cursor')"
        $null = Move-To 'queue'
        Send-Drive 'key up'
        Send-Drive 'key space'
        Check 'key space in the queue picks as Enter does' ((Get-Text 'job') -eq $jobIds[29]) "job $(Get-Text 'job')"

        # K55: the same in the chat list, which a search fills
        Send-Drive 'click sheetclose'
        Send-Drive 'set search t'
        $onChats = Move-To 'chats'
        $allLines = Get-List
        $ckeys = @($allLines | Where-Object { $_[0] -eq 'chat' -or $_[0] -eq 'recent' } | ForEach-Object { $_[1] })
        $c0 = Get-Text 'cursor'
        Send-Drive 'key down'
        $c1 = Get-Text 'cursor'
        Send-Drive 'key down'
        $c2 = Get-Text 'cursor'
        Send-Drive 'key up'
        $c3 = Get-Text 'cursor'
        Send-Drive 'key up'
        Send-Drive 'key up'
        $c4 = Get-Text 'cursor'
        Check 'key down and key up in the chats: the first Down comes to the first chat, each key one line, the ends hold, nothing is picked' (
            $onChats -and $ckeys.Count -ge 30 -and $c0 -eq '' -and $c1 -eq $ckeys[0] -and $c2 -eq $ckeys[1] -and $c3 -eq $ckeys[0] -and $c4 -eq $ckeys[0] -and (Get-Text 'picked') -eq '') "keys $($ckeys.Count) cursor [$c0] [$c1] [$c2] [$c3] [$c4] picked $(Get-Text 'picked')"
        Send-Drive ((1..25 | ForEach-Object { 'key down' }) -join "`n")
        $deep = Get-Text 'cursor'
        # a ListView takes every line to be the average one tall: the line's place is its row times that
        $row = Get-LineRow $deep
        $view = Get-View 'chats-view'
        $rowH = $view[2] / $allLines.Count
        $top = $row * $rowH
        Check 'key down in the chats: the cursor''s line is scrolled into view' (
            $deep -eq $ckeys[25] -and $view[1] -gt 100 -and $view[0] -lt 0 -and $top -ge -$view[0] - 1 -and $top + $rowH -le -$view[0] + $view[1] + 1) "cursor $deep row $row top $top view $($view -join ' ')"
        $r = Send-Ask $p 'key enter'
        Check 'key enter in the chats picks the line the cursor is on: its card is asked for and the console stays' (
            (Test-Asked $r ($deep -replace '^[a-z]+:', ''))) "cursor $deep ask $(ConvertTo-Json $r.Ask -Compress) verbs $($r.Verbs) stayed $($r.Stayed)"
        Stop-Console $p
        $p = Start-Console 'show' -Extra $box
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'rows') -eq '35' } 12000
        Send-Drive 'set search t'
        $null = Move-To 'chats'
        Send-Drive ((1..27 | ForEach-Object { 'key down' }) -join "`n")
        $at26 = Get-Text 'cursor'
        $r = Send-Ask $p 'key space'
        Check 'key space in the chats picks as Enter does' ($at26 -eq $ckeys[26] -and (Test-Asked $r ($ckeys[26] -replace '^[a-z]+:', ''))) "cursor $at26 ask $(ConvertTo-Json $r.Ask -Compress) verbs $($r.Verbs) stayed $($r.Stayed)"
        Stop-Console $p

        # K55: Enter on a cut row of the queue is a pick of that chat
        $p = Start-Console 'show' -Extra $box
        $null = Wait-Word $p
        $null = Wait-For { (Get-Jobs).Count -ge 43 } 12000
        $onQueue = Move-To 'queue'
        Send-Drive 'key down'
        $first = Get-Text 'queue-cursor'
        $r = Send-Ask $p 'key enter'
        Check 'key enter on a cut row asks for that chat''s card and the console stays' (
            $onQueue -and $first -eq "cutoff:$($g[0])" -and (Test-Asked $r $g[0])) "cursor $first ask $(ConvertTo-Json $r.Ask -Compress) verbs $($r.Verbs) stayed $($r.Stayed)"
        Stop-Console $p

        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force
        $script:snapCustom = $null
        # --- the data side (K29, K39, K42 to K48): Send and the job buttons. Send makes a new Claude chat, written in the
        # console's process; what the step is for (a new chat with a file or a link) and each job button it leaves go to
        # a stand-in step that logs what it was asked and answers as the real ops do
        Set-Content -LiteralPath $stub -Encoding Ascii -Value @'
param([string]$In, [string]$Out, [int]$Watcher, [int64]$WatcherStart)
$dir = Split-Path $Out -Parent
$a = Get-Content -LiteralPath $In -Raw | ConvertFrom-Json
[IO.File]::AppendAllText((Join-Path $dir 'c3-steps.jsonl'), ((@{ op = $a.op; args = $a.args } | ConvertTo-Json -Depth 5 -Compress) + "`n"))
if (Test-Path -LiteralPath (Join-Path $dir 'c3-slow.txt')) { Start-Sleep -Milliseconds 4000 }
$x = $a.args
$done = $true; $tone = 'dim'
switch ($a.op) {
    'console-send' {
        $text = "stub queued $($x.kind)"
        $req = '{"error":null,"wake":"poke","files":0,"missed":0,"job":{"id":"stub-job","seq":9,"sessionId":"s","title":"t","cwd":"c","path":"p","provider":"claude"}}'
        if ($x.kind -eq 'new') {
            # the job a new chat makes: its own session, the folder and name it was given
            $job = [ordered]@{ id = 'stub-new'; seq = 10; sessionId = '99999999-aaaa-4bbb-8ccc-000000000001'; title = $(if ($x.title) { $x.title } else { 'a new chat' }); cwd = $x.cwd; path = 'C:\nowhere\new.jsonl'; provider = 'claude' }
            $req = (ConvertTo-Json ([ordered]@{ error = $null; wake = 'poke'; files = 0; missed = 0; job = $job }) -Compress -Depth 4)
        }
    }
    'console-job' {
        $text = "stub job $($x.act)[$($x.value)][$($x.text)]"; $wake = 'poke'; $seq = 1
        if ("$($x.id)" -like 'jw-*') {
            # a job of the jobs section answers in the real step's words and does to its file what the real one does
            # (Invoke-ChatOverlayConsoleJob, proven for real in tests/sections/overlay-act.ps1)
            $jf = Join-Path (Join-Path (Split-Path $dir -Parent) 'queue') "$($x.id).json"
            $j = Get-Content -LiteralPath $jf -Raw | ConvertFrom-Json
            $seq = [int]$j.seq; $wake = $null
            $put = { param($n, $v) if ($j.PSObject.Properties[$n]) { $j.$n = $v } else { Add-Member -InputObject $j -NotePropertyName $n -NotePropertyValue $v } }
            switch ($x.act) {
                'now' { $wake = 'now'; $text = "#$seq tried now - it sends if nothing holds it" }
                'first' { $wake = 'poke'; $text = "#$seq is next in line" }
                'turn' { $wake = 'poke'; $text = "#$seq waits its turn" }
                { $_ -in 'mode', 'model' } {
                    if ($j.state -ne 'queued') { $text = "#$seq is $($j.state) - its $($x.act) is fixed now"; $tone = 'warn'; $done = $false; break }
                    $v = [string]$x.value
                    & $put $(if ($x.act -eq 'model') { 'runModel' } else { 'mode' }) $(if ($v) { $v } else { $null })
                    $text = "#$seq runs $(if ($x.act -eq 'mode') { 'in' } else { 'on' }) $(if ($v) { $v } else { 'the one its chat has' })"
                }
                'cancel' {
                    if ($j.state -ne 'running') { $text = "#$seq had already ended - $($j.state)"; $done = $false; break }
                    & $put 'state' 'failed'
                    $text = "#$seq was left running by a watcher that stopped - marked failed"
                }
                'requeue' {
                    if ($j.state -notin 'failed', 'needs-input', 'done', 'skipped') { $text = "#$seq is $($j.state) - nothing to requeue"; $done = $false; break }
                    & $put 'state' 'queued'
                    $wake = 'poke'; $text = "#$seq queued again"
                }
                'save' {
                    if ($j.state -ne 'queued') { $text = "#$seq is $($j.state) - an edit now changes nothing"; $done = $false; break }
                    $pf = Join-Path (Split-Path $jf -Parent) $j.promptFile
                    $old = [IO.File]::ReadAllText($pf)
                    $head = [regex]::Match($old, '^\s*<!--\s*chatq:.*?-->\s*', [Text.RegularExpressions.RegexOptions]::Singleline).Value
                    [IO.File]::WriteAllText($pf, $head + [string]$x.text, [Text.UTF8Encoding]::new($false))
                    $text = "#$seq prompt saved"
                }
            }
            if ($done) { [IO.File]::WriteAllText($jf, (ConvertTo-Json $j -Depth 6), [Text.UTF8Encoding]::new($false)) }
        }
        $req = (ConvertTo-Json ([ordered]@{ job = [string]$x.id; seq = $seq; wake = $wake }) -Compress)
    }
    default { $text = "stub auto $($x.value)"; $req = '{"id":"x","value":"x","removed":0}' }
}
$o = [ordered]@{ v = 1; ok = $true; error = $null; result = [ordered]@{ done = $done; say = @(@{ kind = 'said'; text = $text; tone = $tone }); request = ($req | ConvertFrom-Json) } }
Set-Content -LiteralPath $Out -Encoding Ascii -Value ($o | ConvertTo-Json -Depth 6 -Compress)
exit 0
'@
        $c3Id = [guid]::NewGuid().ToString()
        $c3Proj = Join-Path $Data 'claude\projects\m9-c3'
        $c3Seam = Join-Path $Data 'watch-seam.txt'
        $c3Steps = Join-Path $Data 'native\c3-steps.jsonl'
        $c3Slow = Join-Path $Data 'native\c3-slow.txt'
        $c3Home = Join-Path $Data 'home-c3'
        New-Item -ItemType Directory -Force $c3Proj, $c3Home, (Join-Path $Data 'native') | Out-Null
        Remove-Item -LiteralPath $c3Steps, $c3Seam, $c3Slow -Force -ErrorAction SilentlyContinue
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force
        $c3File = Join-Path $c3Proj "$c3Id.jsonl"
        Write-Utf8 $c3File ((@{ type = 'user'; sessionId = $c3Id; cwd = $Data; message = @{ role = 'user'; content = 'a prompt' } } | ConvertTo-Json -Compress) + "`n")
        $c3Row = [pscustomobject][ordered]@{
            Provider = 'claude'; Path = $c3File; Size = 10; Mtime = 1; Id = $c3Id; Title = 'c3 chat'; Titled = 'False'; Group = 'm9-c3'
            Cwd = $Data; NoCwd = 'False'; Hidden = 'False'; When = ([datetime]::UtcNow.AddHours(-3).ToString('o')); First = ''; Last = ''
        }
        $c3Csv = Join-Path $Data 'chat-index.csv'
        if ($PSVersionTable.PSVersion.Major -ge 6) { $c3Row | Export-Csv -LiteralPath $c3Csv -Encoding UTF8 } else { $c3Row | Export-Csv -LiteralPath $c3Csv -NoTypeInformation -Encoding UTF8 }
        (Get-Item -LiteralPath $c3Csv).LastWriteTime = [datetime]::Now
        # a file the stand-in step or the console is appending to, read while it does
        function Read-Lines([string]$Path) {
            if (-not [IO.File]::Exists($Path)) { return @() }
            for ($try = 0; $try -lt 20; $try++) {
                try {
                    $s = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite, Delete')
                    try { return @(([IO.StreamReader]::new($s)).ReadToEnd() -split "`r?`n" | Where-Object { $_ }) } finally { $s.Dispose() }
                }
                catch [IO.IOException] { Start-Sleep -Milliseconds 50 }
            }
            @()
        }
        function Get-Steps { @(Read-Lines $c3Steps | ForEach-Object { $_ | ConvertFrom-Json }) }
        # the asks of the watcher: the seam also holds the launch each ask would have made
        # a step and its words are done: the console says it is under way no longer
        function Wait-Step([int]$N) {
            $null = Wait-For { @(Get-Steps).Count -eq $N } 15000
            $null = Wait-For { $w = Get-Word; $w -and $w.underWay -eq $false } 15000
        }
        function Get-Seam { , @(Read-Lines $c3Seam | Where-Object { $_ -match '^(poke|now) alive=' }) }
        function Get-QueueJobs { @(Get-ChildItem -LiteralPath $queueDir -Filter '*.json' -ErrorAction SilentlyContinue | ForEach-Object { [IO.File]::ReadAllText($_.FullName) | ConvertFrom-Json }) }
        $script:snapRows = 0
        $script:snapCustom = $null
        $script:snapHeader = @{ watcher = 'running' }
        $script:snapCounts = @{}
        $script:snapConfig = @{}
        Write-Snap
        $p = Start-Console 'show' -Extra @{ CLAUDE_CONFIG_DIR = (Join-Path $Data 'claude'); CODEX_HOME = (Join-Path $Data 'codex'); GEMINI_CLI_HOME = (Join-Path $Data 'gemini-cli'); USERPROFILE = $c3Home; CHATQ_CONSOLE_WATCH = $c3Seam }
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 1 chats' } 8000
        # K39: a new chat with no files and no link: written here
        Send-Drive ('send ' + (@{ cwd = $Data; title = 'c3 new'; prompt = 'C3 by the native write'; when = 'next' } | ConvertTo-Json -Compress))
        $null = Wait-For { (Get-Text 'send') -like 'native*' } 6000
        $made = @(Get-QueueJobs)
        $sendText = Get-Text 'send'
        Check 'send queues the job in the console''s process: a new chat with a session of its own, the When fields on the record, its prompt file there, the words are the step''s, no step ran' (
            $made.Count -eq 1 -and $sendText -match "^native`tqueued`t$([regex]::Escape($made[0].id))$" -and $made[0].state -eq 'queued' -and $made[0].kind -eq 'new' -and $made[0].rule -eq 'new' -and "$($made[0].sessionId)".Length -eq 36 -and $made[0].sessionId -ne $c3Id -and $made[0].title -eq 'c3 new' -and
            $made[0].sendNow -eq $true -and [bool]$made[0].first -and $null -eq $made[0].notBefore -and
            (Get-Content -LiteralPath (Join-Path $queueDir $made[0].promptFile) -Raw) -like '*C3 by the native write' -and
            (Get-Text 'status') -eq "queued #$($made[0].seq) for 'c3 new'" -and (Get-Text 'status-tone') -eq 'dim' -and @(Get-Steps).Count -eq 0) "send $sendText jobs $($made.Count) status $(Get-Text 'status') steps $(@(Get-Steps).Count)"
        Check 'send asks the watcher with a poke natively, by the seam: no watcher starts' ((Get-Seam).Count -eq 1 -and (Get-Seam)[0] -match '^poke alive=') "seam $(Get-Seam)"
        $jid = $made[0].id
        # a refusal is New-ChatqJob's own words, and queues nothing
        Send-Drive ('send ' + (@{ cwd = $Data; title = 'c3 new'; prompt = '   ' } | ConvertTo-Json -Compress))
        $null = Wait-For { (Get-Text 'status') -eq 'empty prompt - nothing queued' } 4000
        Check 'a send refused says why in warn and queues nothing' ((Get-Text 'status') -eq 'empty prompt - nothing queued' -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'send') -like "native`trefused`t" -and @(Get-QueueJobs).Count -eq 1 -and (Get-Seam).Count -eq 1) "status $(Get-Text 'status') tone $(Get-Text 'status-tone') send [$(Get-Text 'send')] jobs $(@(Get-QueueJobs).Count) seam $((Get-Seam).Count)"
        Send-Drive ('send ' + (@{ cwd = $Data; prompt = 'x'; when = 'in'; value = 'banana' } | ConvertTo-Json -Compress))
        $null = Wait-For { (Get-Text 'status') -like "'banana'*" } 4000
        Check 'a When that is no time says so, and queues nothing' ((Get-Text 'status') -eq "'banana' is not a time - 90m, 2h or 1d" -and @(Get-QueueJobs).Count -eq 1) "status $(Get-Text 'status') jobs $(@(Get-QueueJobs).Count)"
        Send-Drive ('send ' + (@{ cwd = $Data; title = 'c3 later'; prompt = 'later'; when = 'in'; value = '2h'; mode = 'plan'; model = 'opus' } | ConvertTo-Json -Compress))
        $null = Wait-For { @(Get-QueueJobs).Count -eq 2 } 4000
        $later = @(Get-QueueJobs | Where-Object { $_.id -ne $jid })[0]
        # pwsh 7 reads the stamp as a date already, 5.1 leaves the text
        $nb = if ($later) { $later.notBefore } else { $null }
        $due = if ($nb -is [datetime]) { $nb.ToUniversalTime() } elseif ($nb) { [datetime]::Parse([string]$nb, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime() } else { $null }
        Check 'send In 2h with a mode and a model: not before in two hours, no first, the choices on the record' (
            $later -and $due -and [math]::Abs(($due - [datetime]::UtcNow).TotalMinutes - 120) -lt 3 -and $null -eq $later.first -and $later.sendNow -eq $false -and $later.mode -eq 'plan' -and $later.runModel -eq 'opus' -and $later.seq -gt $made[0].seq) "later $($later | ConvertTo-Json -Compress)"
        # what native does not write goes to the step, with its fields: a new chat with a file, and one with a link
        $sendStage = Join-Path $Data 'native\send-stage'
        New-Item -ItemType Directory -Force $sendStage | Out-Null
        $sfile = Join-Path $sendStage 'a.txt'
        Write-Utf8 $sfile 'one file'
        Send-Drive ('send ' + (@{ cwd = $Data; title = 'a new one with a file'; prompt = 'start here'; files = @($sfile) } | ConvertTo-Json -Compress))
        Wait-Step 1
        $null = Wait-For { (Get-Text 'send') -like 'step*' } 6000
        $s1 = @(Get-Steps)
        Check 'a new chat with a file is still the step console-send: its folder, name and the staged path as the step reads them, its words said, the watcher asked' (
            $s1.Count -eq 1 -and $s1[0].op -eq 'console-send' -and $s1[0].args.kind -eq 'new' -and $s1[0].args.cwd -eq $Data -and $s1[0].args.title -eq 'a new one with a file' -and $s1[0].args.prompt -eq 'start here' -and @($s1[0].args.files).Count -eq 1 -and $s1[0].args.files -eq $sfile -and
            (Get-Text 'status') -eq 'stub queued new' -and (Get-Text 'send') -eq "step`tqueued`tstub-new" -and (Get-Seam).Count -eq 3 -and @(Get-QueueJobs).Count -eq 2 -and [IO.File]::Exists($sfile)) "steps $($s1.Count) status $(Get-Text 'status') send $(Get-Text 'send') seam $(Get-Seam)"
        Write-Utf8 (Join-Path $queueDir 'shot.png') 'pic'
        Send-Drive ('send ' + (@{ cwd = $Data; title = 'a new one with a link'; prompt = 'see [the shot](shot.png) now' } | ConvertTo-Json -Compress))
        Wait-Step 2
        $null = Wait-For { (Get-Seam).Count -eq 4 } 6000
        $s2 = @(Get-Steps)
        Check 'a new chat with a link in its prompt is the step''s too: the prompt as typed and no files, no job written here, the linked file left where it is' (
            $s2.Count -eq 2 -and $s2[1].args.kind -eq 'new' -and $s2[1].args.prompt -eq 'see [the shot](shot.png) now' -and @($s2[1].args.files).Count -eq 0 -and (Get-Text 'send') -eq "step`tqueued`tstub-new" -and (Get-Seam).Count -eq 4 -and @(Get-QueueJobs).Count -eq 2 -and [IO.File]::Exists((Join-Path $queueDir 'shot.png'))) "steps $($s2.Count) send $(Get-Text 'send') seam $(Get-Seam)"
        Remove-Item -LiteralPath (Join-Path $queueDir 'shot.png') -Force
        # + New chat written here: the folder trimmed, a session of its own, the path New-ChatqJob makes
        Send-Drive ('send ' + (@{ cwd = "$Data\"; title = 'a new one'; prompt = 'start here'; when = 'turn' } | ConvertTo-Json -Compress))
        $null = Wait-For { @(Get-QueueJobs).Count -eq 3 -and (Get-Text 'status') -like "*'a new one'" } 6000
        $wn = @(Get-QueueJobs | Where-Object { $_.title -eq 'a new one' })[0]
        Check '+ New chat is written here: kind new, the folder with its trailing separator cut, a session and a transcript path of its own under the claude home, the name, no first, no step ran' (
            $wn -and $wn.kind -eq 'new' -and $wn.rule -eq 'new' -and $wn.cwd -eq $Data -and $wn.provider -eq 'claude' -and "$($wn.sessionId)".Length -eq 36 -and $wn.modeAtQueue -eq 'default' -and $wn.sendNow -eq $false -and $null -eq $wn.first -and
            $wn.path -like (Join-Path $Data 'claude\projects\*') -and $wn.path -like "*\$($wn.sessionId).jsonl" -and (Get-Content -LiteralPath (Join-Path $queueDir $wn.promptFile) -Raw) -like '*start here' -and
            (Get-Text 'status') -eq "queued #$($wn.seq) for 'a new one'" -and (Get-Text 'status-tone') -eq 'dim' -and (Get-Text 'send') -eq "native`tqueued`t$($wn.id)" -and (Get-Seam).Count -eq 5 -and @(Get-Steps).Count -eq 2) "job $($wn | ConvertTo-Json -Compress) status $(Get-Text 'status') seam $(Get-Seam) steps $(@(Get-Steps).Count)"
        # K42 to K47: the job buttons, each answered in the console's process: the act writes the job's file itself, says
        # PowerShell's words, asks the watcher where the step would have, and runs no step (the step stays for a job the
        # console leaves to it: a file that is a list, one that was repaired - the jobs section proves that below)
        $before = (Get-Seam).Count
        $seq1 = $made[0].seq
        $jobFile = Join-Path $queueDir "$jid.json"
        $promptFile = Join-Path $queueDir $made[0].promptFile
        function Get-Job1 { [IO.File]::ReadAllText($jobFile) | ConvertFrom-Json }
        Send-Drive "click jobact:first:$jid"
        # The watcher is asked after the words are said, so wait for both.
        $null = Wait-For { (Get-Text 'status') -eq "#$seq1 is next in line" -and (Get-Seam).Count -eq $before + 1 } 4000
        Check 'Next in line is written here with its act and the job, its words said, the watcher poked, no step' (
            (Get-Text 'status') -eq "#$seq1 is next in line" -and (Get-Text 'status-tone') -eq 'dim' -and [bool](Get-Job1).first -and (Get-Seam).Count -eq $before + 1 -and (Get-Seam)[-1] -match '^poke alive=' -and @(Get-Steps).Count -eq 2) "status $(Get-Text 'status') seam $(Get-Seam) steps $(@(Get-Steps).Count)"
        $said = @()
        foreach ($c in @(
                @("click jobact:mode=plan:$jid", "#$seq1 runs in plan"),
                @("click jobact:model=:$jid", "#$seq1 runs on the model its chat has"),
                @("click jobact:save=a: b = c:$jid", "#$seq1 prompt saved"),
                @("click jobact:cancel:$jid", "#$seq1 had already ended - queued"),
                @("click jobact:requeue:$jid", "#$seq1 is queued - nothing to requeue"))) {
            Send-Drive $c[0]
            $null = Wait-For { (Get-Text 'status') -eq $c[1] } 4000
            $said += (Get-Text 'status')
        }
        $j1 = Get-Job1
        Check 'a run-as chip carries its choice, an empty one the chat''s own, Save the text (colon and equals sign kept), Cancel and Requeue only the act: each written here, its words said, no step' (
            $said[0] -eq "#$seq1 runs in plan" -and $j1.mode -eq 'plan' -and $said[1] -eq "#$seq1 runs on the model its chat has" -and $null -eq $j1.runModel -and
            $said[2] -eq "#$seq1 prompt saved" -and (Get-Content -LiteralPath $promptFile -Raw) -like '*a: b = c' -and $said[3] -eq "#$seq1 had already ended - queued" -and
            $said[4] -eq "#$seq1 is queued - nothing to requeue" -and $j1.state -eq 'queued' -and (Get-Seam).Count -eq $before + 1 -and @(Get-Steps).Count -eq 2) "said $($said -join ' / ') mode $($j1.mode) steps $(@(Get-Steps).Count) seam $((Get-Seam).Count)"
        Send-Drive "click jobact:frob:$jid"
        $frob = Get-Text 'status'
        Send-Drive 'click jobact:now'
        $bare = Get-Text 'status'
        Check 'a button not known and one with no job run no step and say so' ($frob -eq 'no job button frob' -and $bare -eq 'no job button now' -and @(Get-Steps).Count -eq 2) "status $frob / $bare steps $(@(Get-Steps).Count)"
        # 4.3 one at a time, 4.5 underWay: a step that takes its time (a send with a link to a name Windows keeps for a
        # device, which native leaves to the step) holds a job button's click and the host's restart
        Set-Content -LiteralPath $c3Slow -Value '1'
        Send-Drive ('send ' + (@{ cwd = $Data; title = 'slow'; prompt = 'a slow one [x](nul)' } | ConvertTo-Json -Compress))
        $up = Wait-For { $w = Get-Word; $w -and $w.underWay -eq $true } 4000
        Send-Drive "click jobact:first:$jid"
        $moment = Get-Text 'status'
        $null = Wait-For { $w = Get-Word; $w -and $w.underWay -eq $false } 15000
        $null = Wait-For { (Get-Text 'status') -eq 'stub queued new' } 4000
        Remove-Item -LiteralPath $c3Slow -Force
        Check 'while a step runs underWay is true and a second click says a moment and starts nothing; when it ends underWay is false and its words are said' (
            $up -and $moment -eq 'a moment' -and (Get-Word).underWay -eq $false -and @(Get-Steps).Count -eq 3 -and @(Get-Steps)[2].op -eq 'console-send' -and @(Get-Steps)[2].args.prompt -eq 'a slow one [x](nul)' -and (Get-Text 'status') -eq 'stub queued new') "moment $moment word $(ConvertTo-Json (Get-Word) -Compress) steps $(@(Get-Steps).Count) status $(Get-Text 'status')"
        # the plane over a waiting job, its words unchanged, sends it now
        Select-Job $jid
        $null = Wait-For { (Get-Text 'edit-shown') -eq 'true' -and (Get-Text 'edit') -like '*a: b = c*' } 6000
        $before = (Get-Seam).Count
        Send-Drive 'click boxsend'
        $null = Wait-For { (Get-Text 'status') -like "#$seq1 tried now*" -and (Get-Seam).Count -eq $before + 1 } 6000
        Check 'the plane over a waiting job sends it now: written here, the watcher asked to try now, no step' (
            (Get-Text 'status') -eq "#$seq1 tried now - it sends if nothing holds it" -and (Get-Seam).Count -eq $before + 1 -and (Get-Seam)[-1] -match '^now alive=' -and @(Get-Steps).Count -eq 3) "status $(Get-Text 'status') edit [$(Get-Text 'edit')] seam $(Get-Seam) steps $(@(Get-Steps).Count)"
        Stop-Console $p
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force
        $script:snapCustom = $null

        # --- the new chat's form (K30 to K32, K36, K37, K52, K58): + New chat, the folder and its dialog, the draft,
        # When, the choices and the preview. The dialog is the seam's, never a real one: a drive file has none. Send's own
        # act is the send section's, so nothing here queues a job or starts a step
        function Get-Draft { try { ConvertFrom-Json (Get-Text 'draft') } catch { $null } }
        function Get-Kept { try { (ConvertFrom-Json ([IO.File]::ReadAllText($stateFile))).draft } catch { $null } }
        function Get-Chips { , @((Get-Text 'chips') -split "`n") }
        $dirA = $Data
        $dirB = Join-Path $Data 'claude'
        $dirC = Join-Path $Data 'claude\projects'
        $dirT = Join-Path $Data 'typed folder'
        $env3 = @{ CLAUDE_CONFIG_DIR = (Join-Path $Data 'claude'); CODEX_HOME = (Join-Path $Data 'codex'); GEMINI_CLI_HOME = (Join-Path $Data 'gemini-cli'); USERPROFILE = $c3Home; CHATQ_CONSOLE_WATCH = $c3Seam }
        # the index also holds a Codex chat, whose rollout is not there
        $cxRoll = Join-Path $Data 'codex\sessions\rollout-cx1.jsonl'
        $cxRow = [pscustomobject][ordered]@{
            Provider = 'codex'; Path = $cxRoll; Size = 10; Mtime = 1; Id = 'codex-cx1'; Title = 'a codex chat'; Titled = 'False'; Group = 'cx'
            Cwd = $Data; NoCwd = 'False'; Hidden = 'False'; When = ([datetime]::UtcNow.AddHours(-4).ToString('o')); First = ''; Last = ''
        }
        $rows2 = @($c3Row, $cxRow)
        if ($PSVersionTable.PSVersion.Major -ge 6) { $rows2 | Export-Csv -LiteralPath $c3Csv -Encoding UTF8 } else { $rows2 | Export-Csv -LiteralPath $c3Csv -NoTypeInformation -Encoding UTF8 }
        (Get-Item -LiteralPath $c3Csv).LastWriteTime = [datetime]::Now
        $st = Read-ChatConsoleState
        Set-ChatqProp $st 'folders' @($dirA, $dirB)
        Save-ChatqJson $stateFile $st
        $stepsBefore = @(Get-Steps).Count
        Write-Snap
        $p = Start-Console 'show' -Extra $env3
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 2 chats' } 8000
        Send-Drive 'click send'
        Check 'no form: nothing is composed, no recent folder is offered, and Send says to press a project''s + first and sends nothing' (
            (Get-Text 'compose') -eq 'none' -and (Get-Text 'folders') -eq '' -and (Get-Text 'status') -eq 'press a project''s + first: Send here starts a new chat' -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'send') -eq '' -and @(Get-Steps).Count -eq $stepsBefore) "compose $(Get-Text 'compose') status $(Get-Text 'status')"

        # K30, K58: a new chat, the folder left to the last one used
        Send-Drive 'click newin:'
        $d = Get-Draft
        Check 'the form focuses the prompt: a new Claude chat in the last folder used, no chat is picked' (
            (Get-Text 'focus') -eq 'prompt' -and (Get-Text 'compose') -eq "new`tclaude`tnext`t`t" -and (Get-Text 'folder') -eq $dirA -and (Get-Text 'picked') -eq '' -and
            $d.target.Kind -eq 'new' -and $d.target.Provider -eq 'claude' -and $null -eq $d.target.Id -and $d.target.Cwd -eq $dirA) "focus $(Get-Text 'focus') compose $(Get-Text 'compose') folder $(Get-Text 'folder') draft $(Get-Text 'draft')"
        $ch = Get-Chips
        Check 'a new chat is Claude only: When, Mode and Model rows, no Sandbox, and the hint of the mode it will start in' (
            $ch.Count -eq 3 -and $ch[0] -eq "When`tnext`tNext in line|In turn|After a delay" -and $ch[1] -eq "Mode`t`tdefault|acceptEdits|auto|plan|bypassPermissions" -and $ch[2] -eq "Model`t`tdefault|opus|sonnet|haiku" -and
            (Get-Text 'hints') -eq 'anything that would ask is denied unattended - acceptEdits or auto lets it edit') "chips $(Get-Text 'chips') hints $(Get-Text 'hints')"
        Check 'the preview says what Send will do for a new chat, and Send is Send' (
            (Get-Text 'preview') -like 'sends within a few seconds - a new chat - a VS Code window on that folder is offered a reload to pick it up*' -and (Get-Text 'preview-tone') -eq 'dim' -and (Get-Text 'send-label') -eq 'Send') "preview $(Get-Text 'preview') tone $(Get-Text 'preview-tone') label $(Get-Text 'send-label')"

        # K31: the folder box, its recent folders, Name
        Check 'the recent folders are the state''s, newest first' ((Get-Text 'folders') -eq "$dirA`n$dirB") "folders $(Get-Text 'folders')"
        Send-Drive 'click folderchip:1'
        $viaChip = Get-Text 'folder'
        Send-Drive "set folder $dirT"
        Send-Drive 'set name the release notes'
        $d = Get-Draft
        Check 'a recent folder''s chip fills the box; typing the folder moves the new chat there; the name is kept' (
            $viaChip -eq $dirB -and (Get-Text 'folder') -eq $dirT -and (Get-Text 'name') -eq 'the release notes' -and $d.target.Cwd -eq $dirT -and $d.newCwd -eq $dirT -and $d.newName -eq 'the release notes') "chip $viaChip draft $(Get-Text 'draft')"
        Send-Drive 'click folderchip:9'
        Check 'a recent folder that is not there says so, and changes nothing' ((Get-Text 'status') -eq 'no recent folder 9' -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'folder') -eq $dirT) "status $(Get-Text 'status')"

        Send-Drive 'set prompt kept through a close'
        Send-Drive "click newin:$dirT"
        $shut = Get-Text 'compose'
        $shutTarget = (Get-Draft).target
        Send-Drive "click newin:$dirT"
        Check '+ once more shuts the form, what is in it kept: the draft names no new chat while it is shut, and + brings the words back' (
            $shut -eq 'none' -and $null -eq $shutTarget -and (Get-Text 'compose') -like "new`t*" -and (Get-Text 'prompt') -eq 'kept through a close' -and (Get-Text 'folder') -eq $dirT -and (Get-Text 'name') -eq 'the release notes') "shut $shut compose $(Get-Text 'compose') draft $(Get-Text 'draft')"
        Send-Drive 'set prompt'

        # K52: the folder dialog, by its seam
        Send-Drive 'click browse'
        $refused = Get-Text 'status'
        Check 'Browse under a drive file with no seam shows no real dialog: it says so, and nothing is up' (
            $refused -like 'browse: a drive file has no dialog*' -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'dialog') -eq 'none' -and (Get-Text 'folder') -eq $dirT) "status $refused dialog $(Get-Text 'dialog')"
        Send-Drive "dialog $dirC"
        Send-Drive 'click browse'
        Check 'the dialog seam: a path is what Browse picks, into the box, the new chat and the draft' (
            (Get-Text 'folder') -eq $dirC -and (Get-Text 'dialog') -eq 'none' -and (Get-Draft).target.Cwd -eq $dirC -and (Get-Draft).newCwd -eq $dirC -and (Get-Log) -match 'console: the folder dialog picked') "folder $(Get-Text 'folder') dialog $(Get-Text 'dialog')"
        Send-Drive 'dialog cancel'
        Send-Drive "set folder $dirT"
        Send-Drive 'click browse'
        Check 'the dialog seam: cancel leaves the folder as it was' ((Get-Text 'folder') -eq $dirT -and (Get-Text 'dialog') -eq 'none' -and (Get-Log) -match 'console: the folder dialog was cancelled') "folder $(Get-Text 'folder')"
        Send-Drive 'dialog real'

        # K32: the draft is written a second after the last change, not on each key; this console's file is the WPF's own
        Start-Sleep -Milliseconds 1600
        $n0 = [int](Get-Text 'draft-saves')
        Send-Drive 'set prompt typed once'
        Send-Drive 'set prompt typed twice'
        $early = Get-Kept
        $wrote = Wait-For { (Get-Kept).text -eq 'typed twice' } 4000
        Check 'typing keeps its draft: written a second after the last change, once for the two' (
            $early.text -ne 'typed twice' -and $wrote -and [int](Get-Text 'draft-saves') -eq $n0 + 1) "early [$($early.text)] wrote $wrote saves $n0 -> $(Get-Text 'draft-saves')"
        Stop-Console $p
        $kd = (ConvertFrom-Json ([IO.File]::ReadAllText($stateFile))).draft
        $keys = @($kd.PSObject.Properties.Name) -join ','
        $tkeys = @($kd.target.PSObject.Properties.Name) -join ','
        $stRt = Read-ChatConsoleState
        $H.Con.State = $stRt
        $H.Con.Target = @{ Kind = $kd.target.Kind; Id = $kd.target.Id; Provider = $kd.target.Provider; Title = $kd.target.Title; Project = $kd.target.Project; Cwd = $kd.target.Cwd; Path = $kd.target.Path }
        $H.Con.Text = $kd.text; $H.Con.Staged = @(); $H.Con.When = $kd.when; $H.Con.WhenValue = $kd.whenValue; $H.Con.Mode = $kd.mode; $H.Con.Model = $kd.model; $H.Con.Sandbox = $kd.sandbox
        $H.Con.NewCwd = $kd.newCwd; $H.Con.NewName = $kd.newName
        Save-ChatConsoleDraft $H
        $was = ConvertTo-Json $kd -Compress -Depth 5
        $now = ConvertTo-Json (ConvertFrom-Json ([IO.File]::ReadAllText($stateFile))).draft -Compress -Depth 5
        Check 'the draft is Save-ChatConsoleDraft''s: its keys in its order, and the WPF writer writes the same back' (
            $keys -eq 'target,text,files,when,whenValue,mode,model,sandbox,newCwd,newName' -and $tkeys -eq 'Kind,Id,Provider,Title,Project,Cwd,Path' -and $kd.text -eq 'typed twice' -and $kd.newCwd -eq $dirT -and $was -eq $now) "keys $keys / $tkeys was $was now $now"
        $script:cleanDraft = $false
        $p = Start-Console 'show' -Extra $env3
        $script:cleanDraft = $true
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 2 chats' } 8000
        Check 'typing keeps its draft: a console opened again has the form, the keys in its prompt, the folder and the name' (
            (Get-Text 'prompt') -eq 'typed twice' -and (Get-Text 'folder') -eq $dirT -and (Get-Text 'name') -eq 'the release notes' -and (Get-Text 'compose') -eq "new`tclaude`tnext`t`t" -and (Get-Text 'focus') -eq 'prompt') "prompt $(Get-Text 'prompt') folder $(Get-Text 'folder') compose $(Get-Text 'compose')"

        # K36: When
        Send-Drive 'click when:in'
        Check 'When In: its field has the keys, the label says Queue, the draft keeps the choice' (
            (Get-Text 'focus') -eq 'when' -and ((Get-Text 'compose') -split "`t")[2] -eq 'in' -and (Get-Text 'send-label') -eq 'Queue' -and (Get-Draft).when -eq 'in') "focus $(Get-Text 'focus') compose $(Get-Text 'compose') label $(Get-Text 'send-label')"
        Send-Drive 'set when 90m'
        Check 'When In 90m: the preview says the earliest time, and the draft keeps the 90m' (
            (Get-Text 'preview') -like 'sends * at the earliest*' -and (Get-Text 'preview-tone') -eq 'dim' -and (Get-Draft).whenValue -eq '90m') "preview $(Get-Text 'preview') draft $(Get-Text 'draft')"
        Send-Drive 'set when banana'
        Check 'When In with no time says so in warn' ((Get-Text 'preview') -eq "'banana' is not a time - 90m, 2h or 1d" -and (Get-Text 'preview-tone') -eq 'warn') "preview $(Get-Text 'preview')"
        Send-Drive 'click when:turn'
        $turn = (Get-Text 'compose') -split "`t"
        $turnLabel = Get-Text 'send-label'
        Send-Drive 'click when-step:-1'
        Check 'When In turn and a step back to Next in line: the label says Queue, then Send' ($turn[2] -eq 'turn' -and $turnLabel -eq 'Queue' -and ((Get-Text 'compose') -split "`t")[2] -eq 'next' -and (Get-Text 'send-label') -eq 'Send') "turn $($turn -join ',') label $turnLabel now $(Get-Text 'compose')"
        Send-Drive 'click when:bogus'
        Check 'a When choice that is none says so, and keeps the one it has' ((Get-Text 'status') -eq 'no When choice bogus' -and ((Get-Text 'compose') -split "`t")[2] -eq 'next') "status $(Get-Text 'status')"
        # an At draft, the WPF console's own (D27 took At away): it opens as In, its time kept
        Stop-Console $p
        $H.Con.State = (Read-ChatConsoleState)
        $H.Con.Target = @{ Kind = 'new'; Id = $null; Provider = 'claude'; Title = $null; Project = $null; Cwd = $dirA; Path = $null }
        $H.Con.Text = 'an at draft'; $H.Con.When = 'at'; $H.Con.WhenValue = '14:30'; $H.Con.Mode = 'plan'; $H.Con.Model = ''; $H.Con.Sandbox = ''; $H.Con.NewCwd = $dirA; $H.Con.NewName = ''
        Save-ChatConsoleDraft $H
        $script:cleanDraft = $false
        $p = Start-Console 'show' -Extra $env3
        $script:cleanDraft = $true
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 2 chats' } 8000
        Check 'a draft with At opens as In, its time kept, with its mode and text' (
            ((Get-Text 'compose') -split "`t")[2] -eq 'in' -and (Get-Text 'when') -eq '14:30' -and (Get-Text 'prompt') -eq 'an at draft' -and ((Get-Text 'compose') -split "`t")[3] -eq 'plan' -and (Get-Draft).when -eq 'in') "compose $(Get-Text 'compose') when $(Get-Text 'when')"
        Send-Drive 'click when:next'

        # K37: the form's choices: Mode and Model, and no Sandbox (a new chat is Claude's)
        Send-Drive 'click mode:plan'
        Send-Drive 'click model:opus'
        $ch = Get-Chips
        $d = Get-Draft
        Check 'the form''s Mode and Model picks are in force, with the hint of the mode, and the draft keeps them' (
            $ch.Count -eq 3 -and $ch[1] -eq "Mode`tplan`tdefault|acceptEdits|auto|plan|bypassPermissions" -and $ch[2] -eq "Model`topus`tdefault|opus|sonnet|haiku" -and (Get-Text 'hints') -eq 'plan mode stops at a plan - auto lets it act' -and
            $d.target.Kind -eq 'new' -and $d.mode -eq 'plan' -and $d.model -eq 'opus') "chips $(Get-Text 'chips') hints $(Get-Text 'hints') draft $(Get-Text 'draft')"
        Send-Drive 'click mode:bogus'
        Check 'a mode that is none says so, and the one in force stays' ((Get-Text 'status') -eq 'no mode bogus' -and (Get-Text 'status-tone') -eq 'warn' -and ((Get-Text 'compose') -split "`t")[3] -eq 'plan') "status $(Get-Text 'status')"
        Send-Drive 'click sandbox:read-only'
        Check 'the form has no Sandbox: a press for one is no button' ((Get-Text 'status') -eq 'no button sandbox:read-only' -and (Get-Text 'status-tone') -eq 'warn') "status $(Get-Text 'status')"

        # a draft kept for a chat (the WPF console's, or an older one's): the form stays shut, its words kept for +
        Stop-Console $p
        $H.Con.State = (Read-ChatConsoleState)
        $H.Con.Target = @{ Kind = 'session'; Id = $c3Id; Provider = 'claude'; Title = 'c3 chat'; Project = 'proj'; Cwd = $dirA; Path = $c3File }
        $H.Con.Text = 'meant for a chat'; $H.Con.When = 'next'; $H.Con.WhenValue = ''; $H.Con.Mode = ''; $H.Con.Model = ''; $H.Con.Sandbox = ''; $H.Con.NewCwd = $dirA; $H.Con.NewName = ''
        Save-ChatConsoleDraft $H
        $script:cleanDraft = $false
        $p = Start-Console 'show' -Extra $env3
        $script:cleanDraft = $true
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 2 chats' } 8000
        $c = Get-Text 'compose'
        $pr = Get-Text 'prompt'
        $fo = Get-Text 'focus'
        Send-Drive 'click newin:'
        Check 'a draft kept for a chat restores with the form shut and the keys in the search box, and + brings its words back' (
            $c -eq 'none' -and $fo -eq 'search' -and $pr -eq 'meant for a chat' -and (Get-Text 'compose') -like "new`t*" -and (Get-Text 'prompt') -eq 'meant for a chat') "compose $c then $(Get-Text 'compose') focus $fo prompt [$pr]"

        # K52, 4.6: the dialog up. The window takes no key and no click, underWay is true, and a back waits for it
        Open-Form
        Send-Drive "set folder $dirA"
        Send-Drive 'dialog hold'
        Send-Drive 'click browse'
        $held = Wait-For { (Get-Text 'dialog') -eq 'up held 0' } 4000
        $under = Wait-For { $w = Get-Word; $w -and $w.underWay -eq $true } 4000
        $focus0 = Get-Text 'focus'
        $compose0 = Get-Text 'compose'
        Send-Drive 'key tab'
        Send-Drive 'click when:in'
        Send-Drive 'click mode:auto'
        Check 'the folder dialog up: underWay is true, a key and a click do nothing and are logged as held off' (
            $held -and $under -and (Get-Text 'focus') -eq $focus0 -and (Get-Text 'compose') -eq $compose0 -and (Get-Text 'dialog') -eq 'up held 0' -and (Get-Log) -match 'click mode:auto: the folder dialog is up' -and (Get-Log) -match 'key: the folder dialog is up') "dialog $(Get-Text 'dialog') focus $focus0 / $(Get-Text 'focus') compose $compose0 / $(Get-Text 'compose')"
        Send-Line $p 'back'
        Start-Sleep -Milliseconds 1200
        Check 'back while the folder dialog is up waits for it: the console is there, the back is held and said' (
            -not $p.HasExited -and (Get-Text 'dialog') -eq 'up held 1' -and (Get-Text 'status') -eq 'back waits for the folder dialog' -and (Get-Word).shown -eq $true -and (Get-Word).underWay -eq $true) "dialog $(Get-Text 'dialog') status $(Get-Text 'status') word $(ConvertTo-Json (Get-Word) -Compress)"
        Send-Drive "dialog $dirB"
        $gone = $p.WaitForExit(10000)
        $kept = Get-Kept
        Check 'the dialog''s answer is taken first, then the back runs: it ends on back with the folder picked in the draft saved after it' (
            $gone -and $p.ExitCode -eq 0 -and (Test-Stopped $p 'back') -and -not (Get-Word).shown -and $kept.newCwd -eq $dirB -and $kept.target.Kind -eq 'new' -and $kept.target.Cwd -eq $dirB -and (Get-Log) -match 'console: running a line held for the dialog') "gone $gone kept $(ConvertTo-Json $kept -Compress)"
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force

        # --- the attach pane (K33 to K35): a paste, a drop and the staging. The clipboard is the seam's (a file
        # of JSON, never the real one) and the files are ours; the staged copies sit in data\console\draft where the WPF
        # console keeps its own, so a draft crosses with them. Send's step is the stand-in
        $attDir = Join-Path $Data 'attach'
        $draftRoot = Join-Path $Data 'console\draft'
        New-Item -ItemType Directory -Force $attDir | Out-Null
        $attA = Join-Path $attDir 'a.txt'
        $attB = Join-Path $attDir 'b b.txt'
        $attFolder = Join-Path $attDir 'afolder'
        New-Item -ItemType Directory -Force $attFolder | Out-Null
        Write-Utf8 $attA 'alpha'
        Write-Utf8 $attB ('x' * 3000)
        Add-Type -AssemblyName System.Drawing
        $attPng = Join-Path $attDir 'shot.png'
        $attBmp = Join-Path $attDir 'shot.bmp'
        $bm = [System.Drawing.Bitmap]::new(6, 4)
        try {
            $bm.SetPixel(0, 0, [System.Drawing.Color]::Red)
            $bm.SetPixel(5, 3, [System.Drawing.Color]::Blue)
            $bm.Save($attPng, [System.Drawing.Imaging.ImageFormat]::Png)
            $bm.Save($attBmp, [System.Drawing.Imaging.ImageFormat]::Bmp)
        }
        finally { $bm.Dispose() }
        $attSeam = Join-Path $attDir 'clip-seam.json'
        function Set-ClipSeam($Obj) { Write-Utf8 $attSeam (ConvertTo-Json $Obj -Compress); Send-Drive "clip $attSeam" }
        # a line a chip: its words, text or error, where its copy is
        function Get-Staged { , @((Get-Text 'staged') -split "`n" | Where-Object { $_ } | ForEach-Object { , @($_ -split "`t") }) }
        function Wait-Copied { Wait-For { (Get-Text 'staged') -notlike '*copying*' } 8000 }
        function Get-StageKey($Chip) { Split-Path (Split-Path $Chip[2] -Parent) -Leaf }
        function Test-PngOf([string]$File, [int]$W, [int]$H2) {
            $b = [IO.File]::ReadAllBytes($File)
            $b.Length -gt 24 -and $b[0] -eq 0x89 -and $b[1] -eq 0x50 -and $b[2] -eq 0x4E -and $b[3] -eq 0x47 -and $b[19] -eq $W -and $b[23] -eq $H2
        }
        $warnWords = 'that is a lot for one run - every file costs context, and usage'
        Get-ChildItem -LiteralPath $draftRoot -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force
        Write-Snap
        $p = Start-Console 'show' -Extra $env3
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 2 chats' } 8000
        Check 'nothing staged to begin with: no chips, no warning, nothing pasted' ((Get-Text 'staged') -eq '' -and (Get-Text 'staged-warn') -eq '' -and (Get-Text 'paste') -eq '') "staged [$(Get-Text 'staged')]"
        # a file needs the form; a folder dropped opens it
        Send-Drive "drop $attA"
        Check 'a file dropped with no form is turned away, in warn, and stages nothing' (
            (Get-Text 'status') -eq 'press a project''s + first: a file goes with a new chat''s prompt' -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'staged') -eq '' -and (Get-Text 'compose') -eq 'none') "status $(Get-Text 'status') staged $(Get-Text 'staged')"
        Send-Drive "drop $attFolder"
        Check 'a folder dropped with no form opens it on that folder' ((Get-Text 'compose') -like "new`t*" -and (Get-Text 'folder') -eq $attFolder -and (Get-Text 'staged') -eq '') "compose $(Get-Text 'compose') folder $(Get-Text 'folder')"
        $null = Move-To 'prompt'

        # K34, K35: a drop stages a file, copied into a folder of its own
        Send-Drive "drop $attA"
        $copied = Wait-Copied
        $s1 = Get-Staged
        $aPath = if ($s1.Count) { $s1[0][2] } else { '' }
        $aDir = if ($aPath) { Split-Path $aPath -Parent } else { '' }
        Check 'drop: a file is staged as a chip with its name and size, copied into a folder of its own, 12 hex, in data\console\draft; the original stays' (
            $copied -and $s1.Count -eq 1 -and $s1[0][0] -eq 'a.txt (1 KB)' -and $s1[0][1] -eq 'text' -and (Split-Path $aDir -Parent) -eq $draftRoot -and (Split-Path $aDir -Leaf) -match '^[0-9a-f]{12}$' -and
            [IO.File]::Exists($aPath) -and [IO.File]::ReadAllText($aPath) -eq 'alpha' -and [IO.File]::Exists($attA)) "staged $(Get-Text 'staged')"
        $null = Wait-For { @((Get-Kept).files).Count -eq 1 } 4000
        $kf = @((Get-Kept).files)
        Check 'a staged file is in the draft as the WPF console writes it: Name, Path, Dir, Size' (
            $kf.Count -eq 1 -and (@($kf[0].PSObject.Properties.Name) -join ',') -eq 'Name,Path,Dir,Size' -and $kf[0].Name -eq 'a.txt' -and $kf[0].Path -eq $aPath -and $kf[0].Dir -eq $aDir -and $kf[0].Size -eq 5) "draft files $(ConvertTo-Json $kf -Compress)"
        Send-Drive "set folder $dirA"
        Send-Drive "drop $attFolder"
        Check 'a folder dropped on a new chat is its folder: the box, the new chat and the draft; the staged file stays' (
            (Get-Text 'folder') -eq $attFolder -and (Get-Draft).newCwd -eq $attFolder -and (Get-Draft).target.Cwd -eq $attFolder -and (Get-Staged).Count -eq 1) "folder $(Get-Text 'folder') draft $(Get-Text 'draft')"
        $null = Move-To 'prompt'

        # K33: Ctrl+V reads the clipboard in the order Get-ChatConsoleClipboard does
        Set-ClipSeam @{ files = @($attB) }
        Send-Drive 'key ctrl+v'
        $null = Wait-Copied
        $s2 = Get-Staged
        Check 'paste: files on the clipboard are staged as a drop stages them, and the box takes no paste' (
            (Get-Text 'paste') -eq 'files 1' -and $s2.Count -eq 2 -and $s2[1][0] -eq 'b b.txt (3 KB)' -and (Get-Text 'prompt') -eq '') "paste $(Get-Text 'paste') staged $(Get-Text 'staged')"
        Set-ClipSeam @{ text = $true; png = $attPng }
        Send-Drive 'key ctrl+v'
        Check 'paste: text wins over a picture - nothing staged, and under the seam nothing is pasted into the box' ((Get-Text 'paste') -eq 'text' -and (Get-Staged).Count -eq 2 -and (Get-Text 'prompt') -eq '') "paste $(Get-Text 'paste') staged $(Get-Text 'staged')"
        Set-ClipSeam @{ files = @($attA); text = $true; png = $attPng }
        Send-Drive 'key ctrl+v'
        $null = Wait-Copied
        $s3 = Get-Staged
        Check 'paste: files win over text and a picture; the same name again is a folder of its own' (
            (Get-Text 'paste') -eq 'files 1' -and $s3.Count -eq 3 -and $s3[2][0] -eq 'a.txt (1 KB)' -and (Get-StageKey $s3[2]) -ne (Get-StageKey $s3[0]) -and [IO.File]::Exists($s3[2][2])) "staged $(Get-Text 'staged')"
        Set-ClipSeam @{ png = $attPng }
        Send-Drive 'key ctrl+v'
        $s4 = Get-Staged
        Check 'paste: a PNG on the clipboard is written as it is, as clip.png' (
            (Get-Text 'paste') -eq 'png' -and $s4.Count -eq 4 -and $s4[3][0] -like 'clip.png (* KB)' -and (Split-Path $s4[3][2] -Leaf) -eq 'clip.png' -and
            [Convert]::ToBase64String([IO.File]::ReadAllBytes($s4[3][2])) -eq [Convert]::ToBase64String([IO.File]::ReadAllBytes($attPng))) "staged $(Get-Text 'staged')"
        Send-Drive 'key ctrl+v'
        $s5 = Get-Staged
        Check 'paste: a second picture is clip-2.png' ($s5.Count -eq 5 -and $s5[4][0] -like 'clip-2.png (* KB)') "staged $(Get-Text 'staged')"
        Set-ClipSeam @{ bmp = $attBmp }
        Send-Drive 'key ctrl+v'
        $null = Wait-Copied
        $s6 = Get-Staged
        Check 'paste: a bitmap with no PNG is encoded to a PNG of its size, as clip-3.png' (
            (Get-Text 'paste') -eq 'bitmap' -and $s6.Count -eq 6 -and $s6[5][0] -like 'clip-3.png (* KB)' -and (Test-PngOf $s6[5][2] 6 4)) "staged $(Get-Text 'staged')"
        Set-ClipSeam @{}
        Send-Drive 'key ctrl+v'
        $paste0 = Get-Text 'paste'
        Send-Drive 'clip C:\nowhere\no-such-seam.json'
        Send-Drive 'key ctrl+v'
        Check 'paste: an empty clipboard is nothing, a seam that is not there an error; neither stages, neither pastes' (
            $paste0 -eq 'nothing' -and (Get-Text 'paste') -eq 'error' -and (Get-Staged).Count -eq 6 -and (Get-Text 'prompt') -eq '') "paste $paste0 / $(Get-Text 'paste')"

        # K35: the draft keeps the staged files; too many is said; an x leaves one out
        $null = Wait-For { @((Get-Kept).files).Count -eq 6 } 4000
        Check 'the draft names every staged file, none still copying' (@((Get-Kept).files).Count -eq 6 -and @((Get-Kept).files | Where-Object { $_.Size -le 0 }).Count -eq 0) "draft files $(ConvertTo-Json @((Get-Kept).files) -Compress)"
        1..5 | ForEach-Object { Write-Utf8 (Join-Path $attDir "lot$_.txt") "lot $_" }
        Send-Drive ((1..5 | ForEach-Object { 'drop ' + (Join-Path $attDir "lot$_.txt") }) -join "`n")
        $null = Wait-For { (Get-Staged).Count -eq 11 } 6000
        $null = Wait-Copied
        Check 'past ten files the chips say it is a lot' ((Get-Staged).Count -eq 11 -and (Get-Text 'staged-warn') -eq $warnWords) "warn [$(Get-Text 'staged-warn')] count $((Get-Staged).Count)"
        $s11 = Get-Staged
        $lotKey = Get-StageKey $s11[10]
        $lotDir = Split-Path $s11[10][2] -Parent
        Send-Drive "click unstage:$lotKey"
        Check 'the x leaves a file out: its chip and its folder go, and with ten the warning goes' (
            (Get-Staged).Count -eq 10 -and (Get-Text 'staged-warn') -eq '' -and -not [IO.Directory]::Exists($lotDir) -and [IO.File]::Exists($attA)) "staged $((Get-Staged).Count) warn [$(Get-Text 'staged-warn')]"
        Send-Drive 'click unstage:no-such-key'
        Check 'an x for a file that is not staged does nothing' ((Get-Staged).Count -eq 10) "staged $((Get-Staged).Count)"
        $s10 = Get-Staged
        foreach ($c in $s10[5..9]) { Send-Drive "click unstage:$(Get-StageKey $c)" }
        $null = Wait-For { @((Get-Kept).files).Count -eq 5 } 4000
        Check 'chips taken out one by one leave the first five, in order, and the draft follows' (
            (Get-Staged).Count -eq 5 -and (((Get-Staged) | ForEach-Object { $_[0] -replace ' \(.*$', '' }) -join ',') -eq 'a.txt,b b.txt,a.txt,clip.png,clip-2.png' -and @((Get-Kept).files).Count -eq 5) "staged $(Get-Text 'staged')"
        Stop-Console $p

        # K35: a stray draft dir is swept when a console starts; a draft's staged folders are not. The console before kept
        # five files in the draft, and the clean-draft start below drops the draft, so all five are strays too
        $stray = Join-Path $draftRoot 'deadbeefcafe'
        New-Item -ItemType Directory -Force $stray | Out-Null
        Write-Utf8 (Join-Path $stray 'left.txt') 'a crash left this'
        Write-Utf8 (Join-Path $draftRoot 'note.txt') 'not a folder'
        $dirsBefore = @(Get-ChildItem -LiteralPath $draftRoot -Directory).Count
        $p = Start-Console 'show' -Extra $env3
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 2 chats' } 8000
        Check 'a stray draft dir is swept when the console starts, as the WPF console does; a file that is no folder is left' (
            $dirsBefore -eq 6 -and @(Get-ChildItem -LiteralPath $draftRoot -Directory).Count -eq 0 -and [IO.File]::Exists((Join-Path $draftRoot 'note.txt')) -and (Get-Text 'staged') -eq '' -and (Get-Log) -match 'console: swept the stray draft') "dirs $dirsBefore -> $(@(Get-ChildItem -LiteralPath $draftRoot -Directory).Count)"
        Stop-Console $p

        # K35: the copy is off the UI thread. A slow copy shows `copying`, an x on it leaves it out and the folder goes
        # once the copy lets go; Send waits for a copy, and refuses a file that could not be copied
        $p = Start-Console 'show' -Extra ($env3 + @{ CHATQ_CONSOLE_COPY_SLOW = 2500 })
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 2 chats' } 8000
        Open-Form
        Send-Drive "drop $attB"
        $sc1 = Get-Staged
        $slowDir = if ($sc1.Count) { Split-Path $sc1[0][2] -Parent } else { '' }
        $slowKey = if ($sc1.Count) { Get-StageKey $sc1[0] } else { '' }
        Check 'a slow copy shows copying on its chip, and the window answers meanwhile' (
            $sc1.Count -eq 1 -and $sc1[0][0] -eq 'b b.txt (3 KB) - copying' -and (Get-Text 'title') -eq 'Queue view') "staged $(Get-Text 'staged')"
        $stepsN = @(Get-Steps).Count
        $jobsN = @(Get-QueueJobs).Count
        Send-Drive 'send {"prompt":"too soon","staged":true}'
        Check 'Send while a file is still being copied says so, in warn, and sends nothing' (
            (Get-Text 'status') -eq 'a file is still being copied - a moment' -and (Get-Text 'status-tone') -eq 'warn' -and @(Get-Steps).Count -eq $stepsN -and @(Get-QueueJobs).Count -eq $jobsN -and (Get-Staged).Count -eq 1) "status $(Get-Text 'status') staged $(Get-Text 'staged')"
        Send-Drive "click unstage:$slowKey"
        $goneAtOnce = (Get-Staged).Count -eq 0
        $dirGone = Wait-For { -not [IO.Directory]::Exists($slowDir) } 10000
        Check 'an x on a file still being copied leaves it out at once, and its folder goes when the copy lets go' ($goneAtOnce -and $dirGone) "gone at once $goneAtOnce dir gone $dirGone"
        $attGone = Join-Path $attDir 'gone.txt'
        Write-Utf8 $attGone 'here a moment'
        Send-Drive "drop $attGone"
        Remove-Item -LiteralPath $attGone -Force
        $failed = Wait-For { (Get-Text 'staged') -like '*gone.txt*error*' } 8000
        $sf = Get-Staged
        Check 'a copy that fails says why on its chip, in the error colour' ($failed -and $sf.Count -eq 1 -and $sf[0][0] -like 'gone.txt (1 KB) - *' -and $sf[0][0] -notlike '*os error*' -and $sf[0][1] -eq 'error') "staged $(Get-Text 'staged')"
        Send-Drive 'send {"prompt":"never copied","staged":true}'
        Check 'Send with a file that could not be copied says so, in warn, and sends nothing; the draft does not name it' (
            (Get-Text 'status') -eq 'a file could not be copied - x it out, or drop it again' -and (Get-Text 'status-tone') -eq 'warn' -and @(Get-Steps).Count -eq $stepsN -and @((Get-Draft).files).Count -eq 0) "status $(Get-Text 'status') draft $(Get-Text 'draft')"
        Send-Drive "click unstage:$(Get-StageKey $sf[0])"
        Send-Drive "drop $attA"
        $null = Wait-Copied
        Set-ClipSeam @{ png = $attPng }
        $null = Move-To 'prompt'
        Send-Drive 'key ctrl+v'
        $null = Wait-Copied
        $sg = Get-Staged
        $sendDirs = @($sg | ForEach-Object { Split-Path $_[2] -Parent })
        $sendPaths = @($sg | ForEach-Object { $_[2] })
        Send-Drive "set folder $Data"
        Send-Drive 'send {"prompt":"with the staged files","staged":true}'
        Wait-Step ($stepsN + 1)
        $null = Wait-For { (Get-Text 'send') -like 'step*' } 6000
        $ss = @(Get-Steps)[$stepsN]
        Check 'Send takes the staged files with it: a new chat with files is the step''s, which gets their paths in order; its words said, no job written here' (
            $sg.Count -eq 2 -and $ss.op -eq 'console-send' -and $ss.args.kind -eq 'new' -and $ss.args.cwd -eq $Data -and $ss.args.prompt -eq 'with the staged files' -and (@($ss.args.files) -join '|') -eq ($sendPaths -join '|') -and
            @(Get-QueueJobs).Count -eq $jobsN -and (Get-Text 'status') -eq 'stub queued new' -and (Get-Text 'send') -eq "step`tqueued`tstub-new") "step $($ss | ConvertTo-Json -Compress -Depth 5) status $(Get-Text 'status') send $(Get-Text 'send') steps $(@(Get-Steps).Count)"
        $null = Wait-For { @((Get-Kept).files).Count -eq 0 } 4000
        Check 'what was staged went in with the Send: the chips and their folders are gone, and the draft names none' (
            (Get-Staged).Count -eq 0 -and @($sendDirs | Where-Object { [IO.Directory]::Exists($_) }).Count -eq 0 -and @((Get-Kept).files).Count -eq 0) "staged $(Get-Text 'staged') kept $(ConvertTo-Json (Get-Kept) -Compress)"
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force

        # K35, K8: a draft crosses consoles with its staged files, both ways, through the WPF functions
        Open-Form
        Send-Drive "drop $attA"
        Set-ClipSeam @{ png = $attPng }
        $null = Move-To 'prompt'
        Send-Drive 'key ctrl+v'
        $null = Wait-Copied
        $null = Wait-For { @((Get-Kept).files).Count -eq 2 } 4000
        Stop-Console $p
        $kd = (ConvertFrom-Json ([IO.File]::ReadAllText($stateFile))).draft
        $nameList = @($kd.files | ForEach-Object { $_.Name }) -join ','
        $H.Con.State = Read-ChatConsoleState
        $H.Con.Staged = [System.Collections.Generic.List[object]]::new()
        Restore-ChatConsoleDraft $H
        $wpfNames = @($H.Con.Staged | ForEach-Object { $_.Name }) -join ','
        $wpfSizes = @($H.Con.Staged | ForEach-Object { $_.Size -is [int64] -and $_.Size -gt 0 }) -join ','
        $wpfKept = @(Get-ChildItem -LiteralPath $draftRoot -Directory).Count
        $filesBefore = ConvertTo-Json @($kd.files) -Compress -Depth 4
        Save-ChatConsoleDraft $H
        $filesAfter = ConvertTo-Json @((ConvertFrom-Json ([IO.File]::ReadAllText($stateFile))).draft.files) -Compress -Depth 4
        Check 'a draft with staged files crosses to the WPF console: its Restore finds them, sweeps no folder of the draft, and its Save writes the same files back' (
            $nameList -eq 'a.txt,clip.png' -and $wpfNames -eq 'a.txt,clip.png' -and $wpfSizes -eq 'True,True' -and $wpfKept -eq 2 -and $filesBefore -eq $filesAfter) "names $nameList / $wpfNames kept $wpfKept before $filesBefore after $filesAfter"
        $wDir = Join-Path $draftRoot 'abcdef012345'
        New-Item -ItemType Directory -Force $wDir | Out-Null
        Write-Utf8 (Join-Path $wDir 'w.txt') 'from the WPF'
        $H.Con.Staged.Add(@{ Name = 'w.txt'; Path = (Join-Path $wDir 'w.txt'); Dir = $wDir; Size = [int64]12; Task = $null; Error = $null })
        Save-ChatConsoleDraft $H
        $strayW = Join-Path $draftRoot 'feedfacecafe'
        New-Item -ItemType Directory -Force $strayW | Out-Null
        $script:cleanDraft = $false
        $p = Start-Console 'show' -Extra $env3
        $script:cleanDraft = $true
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 2 chats' } 8000
        $sw = Get-Staged
        Check 'a draft with staged files crosses from the WPF console: this one shows them, keeps their folders, and sweeps the stray one' (
            (($sw | ForEach-Object { $_[0] -replace ' \(.*$', '' }) -join ',') -eq 'a.txt,clip.png,w.txt' -and $sw[2][0] -eq 'w.txt (1 KB)' -and $sw[2][2] -eq (Join-Path $wDir 'w.txt') -and -not [IO.Directory]::Exists($strayW) -and @(Get-ChildItem -LiteralPath $draftRoot -Directory).Count -eq 3) "staged $(Get-Text 'staged') dirs $(@(Get-ChildItem -LiteralPath $draftRoot -Directory).Count)"
        Send-Drive "click unstage:abcdef012345"
        Check 'an x on a file the WPF console staged leaves it out and removes its folder' ((Get-Staged).Count -eq 2 -and -not [IO.Directory]::Exists($wDir)) "staged $(Get-Text 'staged')"
        Stop-Console $p
        Get-ChildItem -LiteralPath $draftRoot -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force

        # --- the send (K29, K39, K58): Send itself - the button, Ctrl+Enter, what a send leaves of the window. A new chat
        # with nothing the step is for is written to the sandbox queue here; the rest is the stand-in step's
        Remove-Item -LiteralPath $c3Slow -Force -ErrorAction SilentlyContinue
        $oldFolders = @(0..9 | ForEach-Object { Join-Path $Data "old-folder-$_" })
        $st = Read-ChatConsoleState
        Set-ChatqProp $st 'folders' $oldFolders
        Save-ChatqJson $stateFile $st
        $script:snapHeader = @{ watcher = 'running'; autoContinue = 'ask' }
        Write-Snap
        $p = Start-Console 'show' -Extra $env3
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'index') -match '^read 2 chats' } 8000
        $s0 = @(Get-Steps).Count
        Send-Drive 'click send'
        Check 'Send with no form says to press a project''s + first, in warn, and sends nothing' (
            (Get-Text 'status') -eq 'press a project''s + first: Send here starts a new chat' -and (Get-Text 'status-tone') -eq 'warn' -and @(Get-Steps).Count -eq $s0 -and @(Get-QueueJobs).Count -eq 0 -and (Get-Text 'send') -eq '') "status $(Get-Text 'status') send [$(Get-Text 'send')]"

        # K39: a new chat with no files and no link is written here, by the button
        $seam0 = (Get-Seam).Count
        Open-Form
        Send-Drive "set folder $Data"
        Send-Drive 'set name c3 button'
        Send-Drive 'set prompt Hello from the button'
        Send-Drive 'click send'
        $null = Wait-For { @(Get-QueueJobs).Count -eq 1 } 6000
        $null = Wait-For { (Get-Text 'send') -like 'native*' } 4000
        # at once, while the box is still empty from it: the second click of a double-click
        Send-Drive 'click send'
        Start-Sleep -Milliseconds 500
        $j1 = @(Get-QueueJobs)
        $sendText = Get-Text 'send'
        $words1 = Get-Text 'status'
        Check 'send queues the job in the console''s process: the record has the new chat, the rule and the When fields, its prompt is in its file, the words are the step''s, no step ran, the watcher is asked' (
            $j1.Count -eq 1 -and $sendText -match "^native`tqueued`t$([regex]::Escape($j1[0].id))$" -and $j1[0].state -eq 'queued' -and $j1[0].kind -eq 'new' -and $j1[0].rule -eq 'new' -and $j1[0].title -eq 'c3 button' -and $j1[0].sendNow -eq $true -and [bool]$j1[0].first -and $null -eq $j1[0].notBefore -and
            (Get-Content -LiteralPath (Join-Path $queueDir $j1[0].promptFile) -Raw) -like '*Hello from the button' -and $words1 -eq "queued #$($j1[0].seq) for 'c3 button'" -and (Get-Text 'status-tone') -eq 'dim' -and @(Get-Steps).Count -eq $s0 -and (Get-Seam).Count -eq $seam0 + 1) "send $sendText jobs $($j1.Count) status $words1 steps $(@(Get-Steps).Count) seam $((Get-Seam).Count) / $seam0"
        Check 'a second Send within 2 s, with the box it just emptied, does nothing: no second job, no step, its words stay' (
            @(Get-QueueJobs).Count -eq 1 -and @(Get-Steps).Count -eq $s0 -and $words1 -like 'queued #*' -and (Get-Text 'send') -eq $sendText) "jobs $(@(Get-QueueJobs).Count) status $words1"
        $null = Wait-For { (Get-Text 'job') -eq $j1[0].id } 4000
        $null = Wait-For { (Get-Kept).text -eq '' } 4000
        $null = Wait-For { (Get-Text 'sheet') -eq 'details' } 4000
        Check 'what a queued send leaves: the form shut, the job''s details up, the box and name empty, the job picked in the queue, no chat picked, the draft saved empty' (
            (Get-Text 'compose') -eq 'none' -and (Get-Text 'sheet') -eq 'details' -and (Get-Text 'prompt') -eq '' -and (Get-Text 'name') -eq '' -and (Get-Text 'job') -eq $j1[0].id -and (Get-Text 'picked') -eq '' -and $null -eq (Get-Draft).target -and (Get-Kept).text -eq '') "prompt [$(Get-Text 'prompt')] job $(Get-Text 'job') draft $(Get-Text 'draft')"
        Start-Sleep -Milliseconds 2200
        Open-Form
        Send-Drive 'click send'
        $null = Wait-For { (Get-Text 'status') -eq 'empty prompt - nothing queued' } 4000
        Check 'after the 2 s an empty Send is the job''s own refusal, in warn, and queues nothing' (
            (Get-Text 'status') -eq 'empty prompt - nothing queued' -and (Get-Text 'status-tone') -eq 'warn' -and (Get-Text 'send') -eq "native`trefused`t" -and @(Get-QueueJobs).Count -eq 1) "status $(Get-Text 'status') send [$(Get-Text 'send')]"
        Send-Drive 'set prompt by ctrl+enter'
        $null = Move-To 'prompt'
        Send-Drive 'key ctrl+enter'
        $null = Wait-For { @(Get-QueueJobs).Count -eq 2 } 6000
        Check 'Ctrl+Enter in the prompt queues the same job, and empties the box' (
            @(Get-QueueJobs).Count -eq 2 -and (Get-Text 'send') -like "native`tqueued`t*" -and (Wait-For { (Get-Text 'prompt') -eq '' } 3000) -and @(Get-Steps).Count -eq $s0) "jobs $(@(Get-QueueJobs).Count) send $(Get-Text 'send') prompt [$(Get-Text 'prompt')]"
        # In 2h, a mode and a model: the choices on the record, and Send reads Queue
        Open-Form
        Send-Drive 'click when:in'
        Send-Drive 'set when 2h'
        Send-Drive 'click mode:plan'
        Send-Drive 'click model:opus'
        Send-Drive 'set prompt later please'
        $null = Wait-For { (Get-Text 'send-label') -eq 'Queue' } 3000
        $label = Get-Text 'send-label'
        Send-Drive 'click send'
        $null = Wait-For { @(Get-QueueJobs).Count -eq 3 } 6000
        $later = @(Get-QueueJobs | Sort-Object { [int]$_.seq })[2]
        $nb = if ($later) { $later.notBefore } else { $null }
        $due = if ($nb -is [datetime]) { $nb.ToUniversalTime() } elseif ($nb) { [datetime]::Parse([string]$nb, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime() } else { $null }
        Check 'Queue with In 2h, a mode and a model: not before in two hours, no first, the choices on the record' (
            $label -eq 'Queue' -and $later -and $due -and [math]::Abs(($due - [datetime]::UtcNow).TotalMinutes - 120) -lt 3 -and $null -eq $later.first -and $later.sendNow -eq $false -and $later.mode -eq 'plan' -and $later.runModel -eq 'opus') "label $label later $($later | ConvertTo-Json -Compress)"

        # K35, K39: staged then sent. A When that is no time refuses and keeps the file; the next Send takes it
        Open-Form
        Send-Drive "set folder $Data"
        Send-Drive "drop $attA"
        $null = Wait-Copied
        $stg = Get-Staged
        $stgPath = if ($stg.Count) { $stg[0][2] } else { '' }
        $stgDir = if ($stgPath) { Split-Path $stgPath -Parent } else { '' }
        Send-Drive 'set when banana'
        Send-Drive 'set prompt with a file'
        Send-Drive 'click send'
        $null = Wait-For { (Get-Text 'status') -like "'banana'*" } 4000
        Check 'a When that is no time says so through Send, in warn; the staged file stays and nothing is sent' (
            (Get-Text 'status') -eq "'banana' is not a time - 90m, 2h or 1d" -and (Get-Text 'status-tone') -eq 'warn' -and @(Get-Steps).Count -eq $s0 -and (Get-Staged).Count -eq 1 -and @(Get-QueueJobs).Count -eq 3 -and (Get-Text 'prompt') -eq 'with a file') "status $(Get-Text 'status') staged $(Get-Text 'staged')"
        Send-Drive 'click when:next'
        Send-Drive 'click send'
        Wait-Step ($s0 + 1)
        $null = Wait-For { (Get-Text 'send') -like 'step*' } 6000
        $ss = @(Get-Steps)[$s0]
        $null = Wait-For { @((Get-Kept).files).Count -eq 0 } 4000
        Check 'staged then sent: the step gets the new chat with the staged file, the prompt and the choices; its words are said' (
            $ss.op -eq 'console-send' -and $ss.args.kind -eq 'new' -and $ss.args.cwd -eq $Data -and $ss.args.prompt -eq 'with a file' -and (@($ss.args.files) -join '|') -eq $stgPath -and $ss.args.mode -eq 'plan' -and $ss.args.model -eq 'opus' -and [bool]$ss.args.first -and $ss.args.sendNow -eq $true -and
            (Get-Text 'status') -eq 'stub queued new' -and (Get-Text 'send') -eq "step`tqueued`tstub-new" -and @(Get-QueueJobs).Count -eq 3) "step $($ss | ConvertTo-Json -Compress -Depth 5) status $(Get-Text 'status') send $(Get-Text 'send')"
        Check 'what the send took is gone from the window: the form shut, the chip, its folder, the words in the box, and the draft names no file' (
            (Get-Text 'compose') -eq 'none' -and (Get-Staged).Count -eq 0 -and $stgDir -and -not [IO.Directory]::Exists($stgDir) -and (Get-Text 'prompt') -eq '' -and @((Get-Kept).files).Count -eq 0 -and [IO.File]::Exists($attA)) "staged $(Get-Text 'staged') dir $stgDir prompt [$(Get-Text 'prompt')]"

        # 4.3 one at a time: a second Send while the step runs says a moment; what is typed meanwhile is not emptied by the first's end
        Set-Content -LiteralPath $c3Slow -Value '1'
        Open-Form
        Send-Drive "drop $attA"
        $null = Wait-Copied
        Send-Drive 'set prompt slow one [x](nul)'
        Send-Drive 'click send'
        $up = Wait-For { $w = Get-Word; $w -and $w.underWay -eq $true } 4000
        Send-Drive 'set prompt typed meanwhile'
        Send-Drive 'click send'
        $moment = Wait-For { (Get-Text 'status') -eq 'a moment' } 3000
        # a file dropped while the step runs is not in that Send: its chip and folder stay, the sent file's chip does not x out
        $sentKey = Get-StageKey (Get-Staged)[0]
        Send-Drive "drop $attB"
        $null = Wait-Copied
        Send-Drive "click unstage:$sentKey"
        $null = Wait-For { $w = Get-Word; $w -and $w.underWay -eq $false } 15000
        Remove-Item -LiteralPath $c3Slow -Force
        $null = Wait-For { (Get-Text 'status') -eq 'stub queued new' } 4000
        $late = Get-Staged
        Check 'a second Send while a step runs says a moment and starts nothing; the first''s end leaves what was typed meanwhile in the box, the form open' (
            $up -and $moment -and @(Get-Steps).Count -eq $s0 + 2 -and (Get-Text 'prompt') -eq 'typed meanwhile' -and (Get-Text 'compose') -like "new`t*" -and (Get-Text 'status') -eq 'stub queued new') "up $up moment $moment steps $(@(Get-Steps).Count) prompt [$(Get-Text 'prompt')] staged $(Get-Text 'staged')"
        Check 'a file dropped while the step ran stays staged, its folder kept, when the Send ends queued; the sent one is gone' (
            $late.Count -eq 1 -and $late[0][0] -like '*b b.txt*' -and [IO.File]::Exists($late[0][2])) "staged $(Get-Text 'staged')"
        Send-Drive "click unstage:$(Get-StageKey $late[0])"
        Send-Drive 'set prompt'

        # K58: + New chat is Claude's, and its job is written here, with the folder and the name trimmed
        $sn = @(Get-Steps).Count
        $asked = Get-Verbs 'write'
        Open-Form
        Send-Drive "set folder $Data"
        Send-Drive 'set name    a new one'
        Send-Drive 'set prompt start here'
        Send-Drive 'click when:turn'
        Send-Drive 'click send'
        $null = Wait-For { @(Get-QueueJobs | Where-Object { $_.title -eq 'a new one' }).Count -eq 1 } 6000
        $nj = @(Get-QueueJobs | Where-Object { $_.title -eq 'a new one' })[0]
        $null = Wait-For { (Get-Text 'job') -eq $nj.id } 4000
        Check '+ New chat makes a Claude job here: kind new, the folder, the name trimmed, the prompt, a session of its own and a When of In turn; no step ran' (
            $nj -and $nj.kind -eq 'new' -and $nj.rule -eq 'new' -and $nj.provider -eq 'claude' -and $nj.cwd -eq $Data -and (Get-Content -LiteralPath (Join-Path $queueDir $nj.promptFile) -Raw) -like '*start here' -and $nj.first -eq $null -and $nj.sendNow -eq $false -and "$($nj.sessionId)".Length -eq 36 -and
            @(Get-Steps).Count -eq $sn -and (Get-Text 'status') -eq "queued #$($nj.seq) for 'a new one'" -and (Get-Text 'send') -eq "native`tqueued`t$($nj.id)") "job $($nj | ConvertTo-Json -Compress) status $(Get-Text 'status') send $(Get-Text 'send') steps $(@(Get-Steps).Count) / $sn"
        Check 'the chat a new chat makes is not made a target: the form shut, its job picked, no card asked for' (
            (Get-Text 'compose') -eq 'none' -and (Get-Text 'name') -eq '' -and (Get-Text 'prompt') -eq '' -and (Get-Text 'job') -eq $nj.id -and (Get-Text 'picked') -eq '' -and (Get-Verbs 'write') -eq $asked -and -not $p.HasExited) "compose $(Get-Text 'compose') job $(Get-Text 'job') picked $(Get-Text 'picked')"
        $kept = @((ConvertFrom-Json ([IO.File]::ReadAllText($stateFile))).folders)
        Check 'the folder a new chat started in goes first of the ten kept: the others follow in order and the oldest drops' (
            $kept.Count -eq 10 -and $kept[0] -eq $Data -and $kept[1] -eq $oldFolders[0] -and $kept[9] -eq $oldFolders[8]) "folders $($kept -join ' | ')"

        # Back while a Send step runs waits for it, so the draft it saves is the one after the send
        $sb = @(Get-Steps).Count
        Open-Form
        Send-Drive "drop $attA"
        $null = Wait-Copied
        Send-Drive 'set prompt sent before back [x](nul)'
        Set-Content -LiteralPath $c3Slow -Value '1'
        Send-Drive 'click send'
        $null = Wait-For { $w = Get-Word; $w -and $w.underWay -eq $true } 4000
        Send-Line $p 'back'
        Start-Sleep -Milliseconds 800
        $heldBack = -not $p.HasExited -and (Get-Text 'status') -eq 'back waits for the send'
        Remove-Item -LiteralPath $c3Slow -Force
        $goneBack = $p.WaitForExit(15000)
        $keptBack = Get-Kept
        Check 'back while a Send step runs waits for it: the console is there and says so, then ends on back with the draft of the box and files after the send' (
            $heldBack -and $goneBack -and (Test-Stopped $p 'back') -and @(Get-Steps).Count -eq $sb + 1 -and $keptBack.text -eq '' -and @($keptBack.files).Count -eq 0) "held $heldBack gone $goneBack steps $(@(Get-Steps).Count) kept $(ConvertTo-Json $keptBack -Compress)"
        Stop-Console $p
        Get-ChildItem -LiteralPath $draftRoot -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force

        # --- the jobs (K42 to K48): the details - When (Now, Next in line, In turn), Cancel, Requeue, the run-as chips, the
        # text box with its pencil and plane. The console answers each itself, in the step's words (the vectors overlay-consolejob*
        # pin them), writing the job's file, so what it reads after each is the effect; the step is for a file it leaves to
        # PowerShell (the stand-in answers that one, proven for real in tests/sections/overlay-act.ps1). No job here is run: the sandbox's running one has no process
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force
        $script:snapRows = 0
        $script:snapCustom = $null
        $script:snapHeader = @{ watcher = 'running' }
        Write-Snap
        $jwHead = "<!-- chatq: job jw -->`n"
        New-Job @{ id = 'jw-wait'; seq = 31; state = 'queued'; title = 'c3 chat'; provider = 'claude'; kind = 'followup'; cwd = $Data; sessionId = $c3Id; path = $c3File
            deferUntil = (Get-Ago -180); deferSince = (Get-Ago 10); deferWhy = 'background'; deferNote = 'npm run build'; promptFile = 'jw-wait.prompt.md' }
        Write-Utf8 (Join-Path $queueDir 'jw-wait.prompt.md') ($jwHead + "Summarise v1.3.11 for the changelog`nand keep it short`n")
        New-Job @{ id = 'jw-run'; seq = 32; state = 'running'; title = 'c3 chat'; provider = 'claude'; kind = 'followup'; cwd = $Data; sessionId = $c3Id; path = $c3File; startedAt = (Get-Ago 30); promptFile = 'jw-run.prompt.md'; history = @(@{ at = (Get-Ago 30); state = 'running'; why = 'started' }) }
        Write-Utf8 (Join-Path $queueDir 'jw-run.prompt.md') ($jwHead + "Run the build`n")
        New-Job @{ id = 'jw-race'; seq = 35; state = 'queued'; title = 'c3 chat'; provider = 'claude'; kind = 'followup'; cwd = $Data; sessionId = $c3Id; path = $c3File; promptFile = 'jw-race.prompt.md' }
        Write-Utf8 (Join-Path $queueDir 'jw-race.prompt.md') ($jwHead + "Not yet`n")
        $p = Start-Console 'show' -Extra $env3
        $null = Wait-Word $p
        $null = Wait-For { (Get-Text 'jobs') -like '*jw-run*' } 8000
        $jwSteps = @(Get-Steps).Count
        $jwSeam = (Get-Seam).Count
        function Get-JobFile([string]$Id) { [IO.File]::ReadAllText((Join-Path $queueDir "$Id.json")) | ConvertFrom-Json }

        # K42: When's Now asks the watcher now, Next in line and In turn poke it; each says what it did, in the console's process
        Select-Job 'jw-wait'
        Send-Drive 'click jobact:now:jw-wait'
        $null = Wait-For { (Get-Text 'status') -like '#31 tried now*' } 4000
        $seamNow = Get-Seam
        Check 'now says what it did: written here with the real words on the status line, the watcher asked to try now, and no step' (
            (Get-Text 'status') -eq '#31 tried now - it sends if nothing holds it' -and (Get-Text 'status-tone') -eq 'dim' -and [bool](Get-JobFile 'jw-wait').first -and
            $seamNow.Count -eq $jwSeam + 1 -and $seamNow[-1] -match '^now alive=' -and @(Get-Steps).Count -eq $jwSteps) "status $(Get-Text 'status') seam $($seamNow -join ' / ') steps $(@(Get-Steps).Count) / $jwSteps"
        Send-Drive 'click jobact:first:jw-wait'
        $null = Wait-For { (Get-Text 'status') -like '#31 is next*' } 4000
        $seamFirst = Get-Seam
        Check 'next in line says what it did, and the watcher is poked' (
            (Get-Text 'status') -eq '#31 is next in line' -and $seamFirst.Count -eq $jwSeam + 2 -and $seamFirst[-1] -match '^poke alive=' -and @(Get-Steps).Count -eq $jwSteps) "status $(Get-Text 'status') seam $($seamFirst -join ' / ')"
        Send-Drive 'click jobact:turn:jw-wait'
        $null = Wait-For { (Get-Text 'status') -eq '#31 waits its turn' -and (Get-Seam).Count -eq $jwSeam + 3 } 4000
        $onTurn = Wait-For { @(Get-JobLines) -contains "chips`tWhen`tNow`tNext in line`t*In turn" } 6000
        $seamTurn = Get-Seam
        Check 'in turn takes the job from the front, says so, pokes the watcher, and When shows it' (
            $onTurn -and (Get-Text 'status') -eq '#31 waits its turn' -and -not (Get-JobFile 'jw-wait').first -and $seamTurn.Count -eq $jwSeam + 3 -and $seamTurn[-1] -match '^poke alive=' -and @(Get-Steps).Count -eq $jwSteps) "status $(Get-Text 'status') seam $($seamTurn -join ' / ') lines $((Get-JobLines) -join ' | ')"
        # the asks counted below leave out In turn's
        $jwSeam++

        # K46: the run-as chips, the one in force marked; a refusal says why and changes nothing
        $null = Wait-For { @(Get-JobLines | Where-Object { $_ -like "chips`t*" }).Count -ge 2 } 4000
        Send-Drive 'click jobact:mode=plan:jw-wait'
        $null = Wait-For { @(Get-JobLines | Where-Object { $_ -match "^chips`t.*\*plan" }).Count -eq 1 } 6000
        $words = Get-Text 'status'
        Check 'a run-as chip is written here with its choice, says what it did, and the job''s file and the chips follow it' (
            $words -eq '#31 runs in plan' -and (Get-JobFile 'jw-wait').mode -eq 'plan' -and @(Get-JobLines | Where-Object { $_ -match "^chips`t.*\*plan" }).Count -eq 1 -and @(Get-Steps).Count -eq $jwSteps) "status $words mode $((Get-JobFile 'jw-wait').mode) lines $((Get-JobLines) -join ' | ')"
        Send-Drive 'click jobact:model=opus:jw-wait'
        $null = Wait-For { (Get-Text 'status') -eq '#31 runs on opus' } 4000
        Check 'a model chip says what it did too' (
            (Get-Text 'status') -eq '#31 runs on opus' -and (Get-JobFile 'jw-wait').runModel -eq 'opus') "status $(Get-Text 'status')"
        Select-Job 'jw-race'
        $null = Wait-For { @(Get-JobLines | Where-Object { $_ -like "chips`t*" }).Count -ge 2 } 4000
        $raceFile = Join-Path $queueDir 'jw-race.json'
        $rj = [IO.File]::ReadAllText($raceFile) | ConvertFrom-Json
        $rj.state = 'running'
        Write-Utf8 $raceFile (ConvertTo-Json $rj -Depth 5)
        Send-Drive 'click jobact:mode=plan:jw-race'
        $null = Wait-For { (Get-Text 'status') -like '#35 is running*' } 4000
        Check 'run-as refused says why, in warn: a job the watcher started meanwhile keeps its mode, and nothing is asked of the watcher' (
            (Get-Text 'status') -eq '#35 is running - its mode is fixed now' -and (Get-Text 'status-tone') -eq 'warn' -and $null -eq (Get-JobFile 'jw-race').mode -and (Get-Seam).Count -eq $jwSeam + 2 -and @(Get-Steps).Count -eq $jwSteps) "status $(Get-Text 'status') tone $(Get-Text 'status-tone') mode $((Get-JobFile 'jw-race').mode)"

        # K47: the box shows the prompt without its head, Save keeps the head
        Select-Job 'jw-wait'
        $null = Wait-For { (Get-Text 'edit-shown') -eq 'true' -and (Get-Text 'edit') -like 'Summarise*' } 6000
        $box = (Get-Text 'edit') -replace '\s+', ' '
        Check 'the prompt of a waiting job is in a box without its head' (
            $box -eq 'Summarise v1.3.11 for the changelog and keep it short' -and $box -notmatch 'chatq' -and (Get-Text 'edit-shown') -eq 'true') "edit-shown $(Get-Text 'edit-shown') edit [$(Get-Text 'edit')]"
        Send-Drive 'set edit Summarise v1.3.11 in two lines'
        Send-Drive 'click editsave'
        $null = Wait-For { (Get-Text 'status') -eq '#31 prompt saved' } 4000
        $saved = [IO.File]::ReadAllText((Join-Path $queueDir 'jw-wait.prompt.md'))
        Check 'a saved prompt keeps its head: the box''s words are written here, the file is the head and the words, and the box shows them as typed' (
            (Get-Text 'status') -eq '#31 prompt saved' -and @(Get-Steps).Count -eq $jwSteps -and
            $saved -eq ($jwHead + 'Summarise v1.3.11 in two lines') -and (Get-Text 'edit') -eq 'Summarise v1.3.11 in two lines') "status $(Get-Text 'status') file [$saved] edit [$(Get-Text 'edit')]"

        # K44, K45: Cancel on a running job no process holds, Requeue on the failed job it leaves; each says what it did
        Select-Job 'jw-run'
        $null = Wait-For { (Get-Head)[4] -eq 'Cancel' -and (Get-Text 'edit-shown') -eq 'true' } 4000
        $empty = Get-Text 'edit'
        Send-Drive 'click editsave'
        Check 'a running job''s box is empty, for a message: there is no prompt to save, and its bin is Cancel' (
            $empty -eq '' -and (Get-Head)[4] -eq 'Cancel' -and (Get-Text 'status') -eq 'no waiting prompt to save' -and (Get-Text 'status-tone') -eq 'warn') "edit [$empty] head $(Get-Text 'job-head') status $(Get-Text 'status')"
        Send-Drive 'click cancel:jw-run'
        Check 'the Cancel bin asks first, and nothing changes' (
            (Get-Text 'status') -eq 'cancel #32? Click the bin again within 5 s' -and (Get-Text 'job-arm') -eq 'cancel:jw-run' -and (Get-JobFile 'jw-run').state -eq 'running') "status $(Get-Text 'status') arm $(Get-Text 'job-arm')"
        Start-Sleep -Milliseconds 700
        Send-Drive 'click cancel:jw-run'
        $null = Wait-For { (Get-JobActs).ContainsKey('Requeue') } 6000
        Check 'cancel says what it did: with no process held by a watcher the job is marked failed, and its details read it again' (
            (Get-Text 'status') -eq '#32 was left running by a watcher that stopped - marked failed' -and (Get-JobFile 'jw-run').state -eq 'failed' -and (Get-JobActs).ContainsKey('Requeue') -and (Get-Head)[4] -eq 'Remove' -and (Get-Seam).Count -eq $jwSeam + 2 -and @(Get-Steps).Count -eq $jwSteps) "status $(Get-Text 'status') state $((Get-JobFile 'jw-run').state) head $(Get-Text 'job-head')"
        Send-Drive 'click jobact:cancel:jw-run'
        $null = Wait-For { (Get-Text 'status') -eq '#32 had already ended - failed' } 4000
        Check 'cancel on a job that has ended says so and changes nothing' (
            (Get-Text 'status') -eq '#32 had already ended - failed' -and (Get-JobFile 'jw-run').state -eq 'failed') "status $(Get-Text 'status')"
        Send-Drive 'click jobact:requeue:jw-run'
        $null = Wait-For { (Get-JobFile 'jw-run').state -eq 'queued' -and (Get-Seam).Count -eq $jwSeam + 3 } 4000
        Check 'requeue says what it did: the failed job is queued again, and the watcher poked' (
            (Get-Text 'status') -eq '#32 queued again' -and (Get-JobFile 'jw-run').state -eq 'queued' -and (Get-Seam).Count -eq $jwSeam + 3 -and (Get-Seam)[-1] -match '^poke alive=' -and @(Get-Steps).Count -eq $jwSteps) "status $(Get-Text 'status') seam $((Get-Seam).Count)"
        Send-Drive 'click jobact:requeue:jw-run'
        $null = Wait-For { (Get-Text 'status') -eq '#32 is queued - nothing to requeue' } 4000
        Check 'requeue of a job that waits says why not' ((Get-Text 'status') -eq '#32 is queued - nothing to requeue') "status $(Get-Text 'status')"
        # a failed Codex job is requeued here too: its rollout is read for the prompt (wrapped in the IDE's context, so
        # found inside the turn), which landed, so it goes again as "continue"
        $cxJobRoll = Join-Path $Data 'codex\sessions\rollout-jw-cx.jsonl'
        New-Item -ItemType Directory -Force (Split-Path $cxJobRoll -Parent) | Out-Null
        Write-Utf8 $cxJobRoll ((@{ timestamp = (Get-Ago 20); type = 'response_item'; payload = @{ type = 'message'; role = 'user'; content = @(@{ type = 'input_text'; text = "# Context from my IDE`nFix the codex build please" }) } } | ConvertTo-Json -Compress -Depth 6) + "`n")
        New-Job @{ id = 'jw-cx'; seq = 37; state = 'failed'; title = 'a codex chat'; provider = 'codex'; kind = 'followup'; cwd = $Data; sessionId = 'codex-cx1'; path = $cxJobRoll; startedAt = (Get-Ago 30); promptFile = 'jw-cx.prompt.md'; history = @(@{ at = (Get-Ago 30); state = 'running'; why = 'started' }, @{ at = (Get-Ago 10); state = 'failed'; why = 'exit 1' }) }
        Write-Utf8 (Join-Path $queueDir 'jw-cx.prompt.md') ($jwHead + "Fix the codex build please`n")
        Send-Drive 'click jobact:requeue:jw-cx'
        $null = Wait-For { (Get-JobFile 'jw-cx').state -eq 'queued' -and (Get-Seam).Count -eq $jwSeam + 4 } 4000
        Check 'requeue of a failed Codex job is written here: its rollout shows the prompt went in, so it is queued again as continue, the watcher poked, no step' (
            (Get-Text 'status') -eq '#37 queued again, as "continue" - the prompt already reached the chat' -and (Get-JobFile 'jw-cx').state -eq 'queued' -and (Get-JobFile 'jw-cx').retryAs -eq 'continue' -and (Get-Seam).Count -eq $jwSeam + 4 -and (Get-Seam)[-1] -match '^poke alive=' -and @(Get-Steps).Count -eq $jwSteps) "status $(Get-Text 'status') job $((Get-JobFile 'jw-cx') | ConvertTo-Json -Compress -Depth 5) seam $((Get-Seam).Count) / $jwSeam steps $(@(Get-Steps).Count) / $jwSteps"
        Remove-Item -LiteralPath (Join-Path $queueDir 'jw-cx.json'), (Join-Path $queueDir 'jw-cx.prompt.md') -Force -ErrorAction SilentlyContinue
        # a job file that is a list of one job (SPEC 2.2) is written here like any other
        $jl = [ordered]@{ v = 1; id = 'jl-list'; seq = 36; provider = 'claude'; sessionId = $c3Id; title = 'c3 chat'; cwd = $Data; kind = 'prompt'; promptFile = 'jl-list.prompt.md'; state = 'queued'; attempts = 0; createdAt = (Get-Ago 5) }
        Write-Utf8 (Join-Path $queueDir 'jl-list.json') ('[' + (ConvertTo-Json $jl -Compress -Depth 5) + ']')
        Write-Utf8 (Join-Path $queueDir 'jl-list.prompt.md') ($jwHead + "Listed`n")
        Send-Drive 'click jobact:first:jl-list'
        $null = Wait-For { (Get-Text 'status') -like '#36 is next*' -and (Get-Seam).Count -eq $jwSeam + 5 } 4000
        Check 'a job file that is a list of one job is written here too: next in line, the watcher poked, no step' (
            (Get-Text 'status') -eq '#36 is next in line' -and [bool]@(Get-JobFile 'jl-list')[0].first -and (Get-Seam).Count -eq $jwSeam + 5 -and (Get-Seam)[-1] -match '^poke alive=' -and @(Get-Steps).Count -eq $jwSteps) "status $(Get-Text 'status') job $((Get-JobFile 'jl-list') | ConvertTo-Json -Compress -Depth 5) seam $((Get-Seam).Count) / $jwSeam steps $(@(Get-Steps).Count) / $jwSteps"
        Remove-Item -LiteralPath (Join-Path $queueDir 'jl-list.json'), (Join-Path $queueDir 'jl-list.prompt.md') -Force -ErrorAction SilentlyContinue

        # K48, as the box has it: the plane over a running job queues a message to its chat; no step runs
        $steps0 = @(Get-Steps).Count
        Send-Drive 'click sheetclose'
        Send-Drive 'click boxsend'
        Check 'the plane with no job open says so, in warn' ((Get-Text 'status') -eq 'no job is open to send' -and (Get-Text 'status-tone') -eq 'warn') "status $(Get-Text 'status')"
        Select-Job 'jw-race'
        $null = Wait-For { (Get-Head)[4] -eq 'Cancel' -and (Get-Text 'edit-shown') -eq 'true' } 6000
        Send-Drive 'click boxsend'
        Check 'the plane with nothing written says so' ((Get-Text 'status') -eq 'nothing written yet' -and (Get-Text 'status-tone') -eq 'warn') "status $(Get-Text 'status')"
        $jobs0 = @(Get-QueueJobs).Count
        $seam0 = (Get-Seam).Count
        Send-Drive 'set edit one more thing'
        Send-Drive 'click boxsend'
        $null = Wait-For { @(Get-QueueJobs).Count -eq $jobs0 + 1 -and (Get-Text 'status') -like 'queued #*' -and (Get-Text 'edit') -eq '' } 6000
        $msg = @(Get-QueueJobs | Where-Object { $_.id -notlike 'jw-*' })
        Check 'the plane over a running job queues the words as the next job of its chat: its session, folder and transcript, the box emptied, the job still picked' (
            $msg.Count -eq 1 -and @(Get-QueueJobs).Count -eq $jobs0 + 1 -and $msg[0].sessionId -eq $c3Id -and $msg[0].kind -ne 'new' -and $msg[0].cwd -eq $Data -and $msg[0].path -eq $c3File -and
            (Get-Content -LiteralPath (Join-Path $queueDir $msg[0].promptFile) -Raw) -like '*one more thing' -and (Get-Text 'status') -eq "queued #$($msg[0].seq) for 'c3 chat'" -and (Get-Text 'send') -eq "native`tqueued`t$($msg[0].id)" -and
            (Get-Text 'edit') -eq '' -and (Get-Text 'job') -eq 'jw-race' -and (Get-Seam).Count -eq $seam0 + 1 -and @(Get-Steps).Count -eq $steps0) "job $($msg | ConvertTo-Json -Compress -Depth 5) status $(Get-Text 'status') send $(Get-Text 'send') edit [$(Get-Text 'edit')] steps $(@(Get-Steps).Count) / $steps0"
        Stop-Console $p
        Get-ChildItem -LiteralPath $draftRoot -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force
        Get-ChildItem -LiteralPath $queueDir -Force | Remove-Item -Recurse -Force
    }
    finally { Remove-Item -LiteralPath $stub -Force -ErrorAction SilentlyContinue }
}
finally {
    foreach ($q in $script:started) { if (-not $q.HasExited) { $q.Kill(); 'killed our own process' } }
}
"console loopback: $script:pass passed, $script:fail failed"
exit $script:fail
