<#
Headless stand-ins for TESTING.md's real-CLI spikes and long-run comparisons.
Built on tests/live/real-kit.ps1 (dot-sourced at the top). Without -Real
nothing real is run: the two log analyzers are proved on a made-up sandbox
pair of logs, and every real half prints  HAND <id> : run with -Real (<what
it calls>).

    powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\real-spikes.ps1 [-Only <id>[,<id>]] [-List] [-Real] [-LogRoot <folder>]
    pwsh       -NoProfile -File tests/live/real-spikes.ps1

Scenario (TESTING.md section)
  shadow-day.1         the analyzer for a working day of the
                       Rust host's shadow beside the PowerShell host. Reads
                       overlay-shadow.log (the shadow's: `diff <path> ...`,
                       `hostwork: <pid> ...`, `alert candidate <event> <sid>`) and
                       overlay.log (PowerShell's: `phone: <event> alert for <sid>`)
                       and reports: header.watcher differences, a hostwork line
                       with no later `agree`, an alert candidate with no PowerShell
                       alert and a PowerShell alert with no candidate. The default
                       run feeds it a made-up pair with a known difference and a
                       known match (and a clean pair that must report nothing).
                       -Real reads -LogRoot (default data\logs) and FAILs on any
                       difference. The live half (a real VS Code chat's host-work note,
                       a job closed skipped, the live-alert step) stays HAND.
  night-compare.1      S57 step 1: the analyzer for the native watcher's night
                       against a PowerShell watcher's night. Reads
                       <LogRoot>\ps\watcher.log, <LogRoot>\native\watcher.log and
                       <LogRoot>\native\chatqd.log (each also under logs\ or
                       data\logs\ of that folder); masks stamps and clock times as
                       the twin run does (tests/sections/native.ps1 Get-NvMask) plus
                       one extra, the pid of the `watcher <pid> started` line;
                       reports the lines only one night has, and the
                       steps an hour by op from chatqd.log's `step <n> <op> exited
                       <code> after <ms> ms`. Default run: a made-up pair (a clean
                       one that must diff clean, one with a known extra and a known
                       missing line) and a chatqd.log with known counts. -Real reads
                       -LogRoot (default data\nights) and FAILs on a difference.
  vscode-code-n.1      S30 item 8: `code -n <folder>` on a folder already open
                       brings that window forward and opens no second; with none
                       open it opens one. -Real only: a throwaway folder, the real
                       code CLI, windows counted by title with EnumWindows (read
                       only); the window it opened is closed with WM_CLOSE.
  bg-entrypoint.1      S30 item 18: the real claude -p told to start a
                       background agent in a throwaway chat; the async_launched
                       record's entrypoint (that key only), the sessions/ file of
                       the claude -p while it runs (kind, entrypoint, status), then a
                       second claude -p --resume of the chat and its records'
                       entrypoint. -Real only.
  print-session-entry.1  S38 item 5: a claude -p running in a throwaway folder:
                       does its ~/.claude/sessions entry say busy while it runs, and
                       its kind. -Real only.

Not here (UI hands, see the run's report): S30 item 17 (Reload Webviews and
editor.open(<new id>) need a Claude Code tab) and S48 item 4 (Session history
in a tab, then closing it).

-Real uses the real claude / code on this PC with the real ~/.claude (a logged-in
claude is the point), but only a throwaway folder under data/live/real-spikes and
chats with ids this script makes; their transcripts are deleted afterwards. The
records are copied to data/live/real-spikes/<name>/out. The exit code is the
number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [switch]$Real, [string]$LogRoot)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'real-kit.ps1')

$script:SpRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$script:SpUtf8 = New-Object System.Text.UTF8Encoding $false

# --- helpers ------------------------------------------------------------------------

function Read-SpFile([string]$Path) {
    # a file another process may be appending to: shared read, '' when absent
    if (-not $Path -or -not (Test-Path -LiteralPath $Path)) { return '' }
    try {
        $fs = New-Object System.IO.FileStream($Path, 'Open', 'Read', 'ReadWrite,Delete')
        try { $r = New-Object System.IO.StreamReader($fs, $script:SpUtf8); return $r.ReadToEnd() } finally { $fs.Dispose() }
    }
    catch { return '' }
}

function Find-SpLog([string]$Dir, [string]$Name) {
    # the log in $Dir, or in its logs\ or data\logs\
    foreach ($c in @((Join-Path $Dir $Name), (Join-Path (Join-Path $Dir 'logs') $Name), (Join-Path (Join-Path (Join-Path $Dir 'data') 'logs') $Name))) {
        if (Test-Path -LiteralPath $c) { return $c }
    }
    return $null
}

function Read-SpLines([string]$Path) {
    # "<stamp>  <text>" lines: @{ At (DateTimeOffset or $null); Text }
    $out = New-Object System.Collections.ArrayList
    foreach ($l in ((Read-SpFile $Path) -split "`r?`n")) {
        if (-not $l.Trim()) { continue }
        $at = $null; $text = $l
        if ($l -match '^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)?)\s+(.*)$') {
            $text = $Matches[2]
            try { $at = [DateTimeOffset]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture) } catch { $at = $null }
        }
        [void]$out.Add([pscustomobject]@{ At = $at; Text = $text })
    }
    return , @($out)
}

function Get-SpMedian($Values) {
    $s = @($Values | Sort-Object)
    if (-not $s.Count) { return $null }
    $m = [int][math]::Floor($s.Count / 2)
    if ($s.Count % 2) { return [double]$s[$m] }
    return ([double]$s[$m - 1] + [double]$s[$m]) / 2
}

function Assert-SpSelf([string]$Id, [bool]$Ok, [string]$Detail) {
    # a check of this script's own analyzer on its own fixture: it says so, so a PASS here is never read as the step proved
    return (Assert-RealCheck $Id $Ok ('analyzer self-test: ' + $Detail))
}

function Add-SpLogLine([string]$Path, [DateTimeOffset]$At, [string]$Text) {
    $d = Split-Path -Parent $Path
    if (-not (Test-Path -LiteralPath $d)) { $null = New-Item -ItemType Directory -Path $d -Force }
    [System.IO.File]::AppendAllText($Path, ($At.ToString('o') + '  ' + $Text + "`r`n"), $script:SpUtf8)
}

# --- analyzer 1: the shadow's day beside the PowerShell host ---------------------------

function Get-SpShadowReport([string]$Dir) {
    <#
    Reads the shadow's overlay-shadow.log and PowerShell's overlay.log in $Dir.
    HeaderWatcher : `diff header.watcher...` lines (a difference past its hold)
    OtherDiffs    : the other `diff <path>` lines, counted by path (information)
    HostworkOpen  : pids whose last hostwork line is not `agree`
    HostworkLines : how many hostwork lines the day had
    RustOnly      : alert candidates no PowerShell alert answers ("<event> <sid>")
    PsOnly        : PowerShell alerts with no candidate
    Missing       : the log files not found
    #>
    $shPath = Find-SpLog $Dir 'overlay-shadow.log'
    $psPath = Find-SpLog $Dir 'overlay.log'
    $r = [ordered]@{ HeaderWatcher = @(); OtherDiffs = @{}; HostworkOpen = @(); HostworkLines = 0; RustOnly = @(); PsOnly = @(); RustAlerts = 0; PsAlerts = 0; Missing = @() }
    if (-not $shPath) { $r.Missing += 'overlay-shadow.log' }
    if (-not $psPath) { $r.Missing += 'overlay.log' }
    $hw = [ordered]@{}
    $cand = @{}
    foreach ($l in (Read-SpLines $shPath)) {
        if ($l.Text -match '^diff (\S+)') {
            if ($Matches[1] -like 'header.watcher*') { $r.HeaderWatcher += $l.Text }
            else { $p = $Matches[1]; if ($r.OtherDiffs.ContainsKey($p)) { $r.OtherDiffs[$p]++ } else { $r.OtherDiffs[$p] = 1 } }
        }
        elseif ($l.Text -match '^hostwork: (\S+) (.*)$') {
            $r.HostworkLines++
            $hw[$Matches[1]] = $Matches[2]
        }
        elseif ($l.Text -match '^alert candidate (\S+) (\S+)') {
            $r.RustAlerts++
            $k = "$($Matches[1]) $($Matches[2])"
            if ($cand.ContainsKey($k)) { $cand[$k]++ } else { $cand[$k] = 1 }
        }
    }
    foreach ($p in $hw.Keys) { if ($hw[$p] -ne 'agree') { $r.HostworkOpen += "$p ($($hw[$p]))" } }
    $ps = @{}
    foreach ($l in (Read-SpLines $psPath)) {
        # "phone: no done alert for ..." (a settled one) and the reset ask's alert are not candidates
        if ($l.Text -match '^phone: (?!no )(\S+) alert for (\S+)' -and $Matches[1] -ne 'reset') {
            $r.PsAlerts++
            $k = "$($Matches[1]) $($Matches[2])"
            if ($ps.ContainsKey($k)) { $ps[$k]++ } else { $ps[$k] = 1 }
        }
    }
    foreach ($k in $cand.Keys) { $n = $cand[$k] - $(if ($ps.ContainsKey($k)) { $ps[$k] } else { 0 }); for ($i = 0; $i -lt $n; $i++) { $r.RustOnly += $k } }
    foreach ($k in $ps.Keys) { $n = $ps[$k] - $(if ($cand.ContainsKey($k)) { $cand[$k] } else { 0 }); for ($i = 0; $i -lt $n; $i++) { $r.PsOnly += $k } }
    return [pscustomobject]$r
}

function Format-SpShadowReport($R) {
    "headerWatcher=$($R.HeaderWatcher.Count) hostworkLines=$($R.HostworkLines) hostworkOpen=$($R.HostworkOpen.Count) candidates=$($R.RustAlerts) psAlerts=$($R.PsAlerts) rustOnly=[$($R.RustOnly -join '; ')] psOnly=[$($R.PsOnly -join '; ')] otherDiffPaths=$($R.OtherDiffs.Count)"
}

# --- analyzer 2: a night of the native watcher against a night of the PowerShell one ----

function ConvertTo-SpMasked([string]$Text) {
    # the same masks as the twin run's Get-NvMask (tests/sections/native.ps1):
    # stamps and clock times. Get-NvMask also masks the run's root and its one
    # known pid; two nights' logs carry no root, and each night has its own pid,
    # so the one EXTRA mask here is the pid in the watcher's own start line
    # (`watcher <pid> started (<version>)`, Write-ChatqWatchLog in
    # src/watcher.ps1). Nothing else is masked: a job number or path that
    # differs between the nights is a difference and is reported.
    $t = $Text
    $t = $t -replace '\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)?', '<at>'
    $t = $t -replace '\b\d\d?:\d\d(:\d\d)?\b', '<hh:mm>'
    $t = $t -replace '^watcher \d+ started', 'watcher <pid> started'
    return $t
}

function Get-SpNightReport([string]$Dir) {
    <#
    <Dir>\ps\watcher.log against <Dir>\native\watcher.log, masked.
    PsOnly / NativeOnly : masked lines one night has more of than the other
    Steps               : by op from native chatqd.log: Op, Count, NonZero, MedianMs, PerHour
    SpanHours           : first to last stamp of chatqd.log
    #>
    $psW = Find-SpLog (Join-Path $Dir 'ps') 'watcher.log'
    $naW = Find-SpLog (Join-Path $Dir 'native') 'watcher.log'
    $naD = Find-SpLog (Join-Path $Dir 'native') 'chatqd.log'
    $r = [ordered]@{ Missing = @(); PsLines = 0; NativeLines = 0; PsOnly = @(); NativeOnly = @(); Steps = @(); SpanHours = $null }
    if (-not $psW) { $r.Missing += 'ps\watcher.log' }
    if (-not $naW) { $r.Missing += 'native\watcher.log' }
    if (-not $naD) { $r.Missing += 'native\chatqd.log' }
    $count = {
        param($Path)
        $h = @{}
        $n = 0
        foreach ($l in (Read-SpLines $Path)) { $n++; $k = ConvertTo-SpMasked $l.Text; if ($h.ContainsKey($k)) { $h[$k]++ } else { $h[$k] = 1 } }
        return @{ N = $n; H = $h }
    }
    $a = & $count $psW
    $b = & $count $naW
    $r.PsLines = $a.N; $r.NativeLines = $b.N
    foreach ($k in $a.H.Keys) { $d = $a.H[$k] - $(if ($b.H.ContainsKey($k)) { $b.H[$k] } else { 0 }); for ($i = 0; $i -lt $d; $i++) { $r.PsOnly += $k } }
    foreach ($k in $b.H.Keys) { $d = $b.H[$k] - $(if ($a.H.ContainsKey($k)) { $a.H[$k] } else { 0 }); for ($i = 0; $i -lt $d; $i++) { $r.NativeOnly += $k } }
    $first = $null; $last = $null
    $ops = [ordered]@{}
    foreach ($l in (Read-SpLines $naD)) {
        if ($l.At) { if (-not $first -or $l.At -lt $first) { $first = $l.At }; if (-not $last -or $l.At -gt $last) { $last = $l.At } }
        if ($l.Text -match '^step (\d+) (\S+) exited (-?\d+) after (\d+) ms') {
            $op = $Matches[2]
            if (-not $ops.Contains($op)) { $ops[$op] = New-Object System.Collections.ArrayList }
            [void]$ops[$op].Add([pscustomobject]@{ Code = [int]$Matches[3]; Ms = [double]$Matches[4] })
        }
    }
    if ($first -and $last) { $r.SpanHours = ($last - $first).TotalHours }
    foreach ($op in $ops.Keys) {
        $rows = @($ops[$op])
        $per = $null
        if ($r.SpanHours -and $r.SpanHours -gt 0) { $per = [math]::Round($rows.Count / $r.SpanHours, 2) }
        $r.Steps += [pscustomobject]@{ Op = $op; Count = $rows.Count; NonZero = @($rows | Where-Object { $_.Code -ne 0 }).Count; MedianMs = (Get-SpMedian ($rows | ForEach-Object { $_.Ms })); PerHour = $per }
    }
    return [pscustomobject]$r
}

function Format-SpNightReport($R) {
    $st = ($R.Steps | ForEach-Object { "$($_.Op) x$($_.Count) nonzero=$($_.NonZero) median=$($_.MedianMs)ms perHour=$($_.PerHour)" }) -join '; '
    "psLines=$($R.PsLines) nativeLines=$($R.NativeLines) psOnly=$($R.PsOnly.Count) nativeOnly=$($R.NativeOnly.Count) spanHours=$($R.SpanHours) steps=[$st]"
}

# --- fixtures -----------------------------------------------------------------------------

function New-SpShadowFixture([string]$Dir, [switch]$Dirty) {
    $sh = Join-Path $Dir 'overlay-shadow.log'
    $ps = Join-Path $Dir 'overlay.log'
    # Line shapes from the real writers: `hostwork: <pid> agree` / `hostwork: <pid>
    # differ at chats` (native/overlay/collect/src/hostwork.rs), `diff <path> ps=..
    # rust=..` (shadow.rs), PowerShell's `phone: <ev> alert for <sid> (<title>)
    # handed to the outbox`, `phone: no done alert ..`, `phone: reset alert ..`
    # (Send-ChatPhoneAlert in src/phone.ps1). INVENTED, the writer being gone (the
    # shadow was removed in 0.12.0): `alert candidate <event> <sid>`, and the
    # `differ at chats` / `diff header.watcher` payload text after the path.
    $t = [DateTimeOffset]::Now.AddHours(-8)
    # a hostwork pair that ends in agree: the known match
    Add-SpLogLine $sh $t.AddMinutes(10) 'hostwork: 7001 differ at chats'
    Add-SpLogLine $sh $t.AddMinutes(11) 'hostwork: 7001 agree'
    # an alert both sides have: the known match
    Add-SpLogLine $sh $t.AddMinutes(30) 'alert candidate done sess-aaaa'
    Add-SpLogLine $ps $t.AddMinutes(30) 'phone: done alert for sess-aaaa (a chat) handed to the outbox'
    # lines that are not alerts and must not count
    Add-SpLogLine $ps $t.AddMinutes(31) 'phone: no done alert for sess-zzzz - you stopped it'
    Add-SpLogLine $ps $t.AddMinutes(32) 'phone: reset alert for 2 chats handed to the outbox'
    if ($Dirty) {
        Add-SpLogLine $sh $t.AddMinutes(40) 'diff header.watcher ps=running rust=off'
        Add-SpLogLine $sh $t.AddMinutes(41) 'diff rows[2].why ps=a rust=b'
        Add-SpLogLine $sh $t.AddMinutes(50) 'hostwork: 7002 differ at chats'
        Add-SpLogLine $sh $t.AddMinutes(60) 'alert candidate needs-input sess-bbbb'
        Add-SpLogLine $ps $t.AddMinutes(70) 'phone: done alert for sess-cccc (other) handed to the outbox'
    }
}

function New-SpNightFixture([string]$Dir, [switch]$Dirty) {
    $ps = Join-Path (Join-Path $Dir 'ps') 'logs\watcher.log'
    $na = Join-Path (Join-Path $Dir 'native') 'logs\watcher.log'
    $nd = Join-Path (Join-Path $Dir 'native') 'logs\chatqd.log'
    $t1 = [DateTimeOffset]::Now.AddHours(-12)
    $t2 = $t1.AddMinutes(7)
    # watcher.log line shapes are the real writer's (Write-ChatqWatchLog in
    # src/watcher.ps1; the native watcher writes the same): `watcher <pid> started
    # (<version>)`, `#<seq> running: <title>`, `#<seq> limited until HH:mm`,
    # `woken: -Now`, `#<seq> done`, `#<seq> failed: <reason>`. chatqd.log: `seam
    # spawn: launches recorded in <path>` (seams.rs) and `step <n> <op> exited
    # <code> after <ms> ms` (watch/step.rs) are real; INVENTED, no writer: the
    # closing `watcher idle`, which nothing reads.
    $lines = {
        param($T, $WPid)
        $hm = $T.AddHours(3).ToString('HH:mm')
        return @(
            @(0, "watcher $WPid started (1.3.17)"),
            @(1, '#1 running: twin job'),
            @(2, "#1 limited until $hm"),
            @(190, 'woken: -Now'),
            @(200, '#1 done'),
            @(201, '#2 running: other job'),
            @(210, '#2 done'))
    }
    foreach ($case in @(@{ P = $ps; T = $t1; W = 4242; Native = $false }, @{ P = $na; T = $t2; W = 9191; Native = $true })) {
        foreach ($row in (& $lines $case.T $case.W)) {
            # the known difference: the native night lacks the "#2 running" line and has a failure the PowerShell one does not
            if ($Dirty -and $case.Native -and $row[1] -like '#2 running*') { continue }
            Add-SpLogLine $case.P $case.T.AddMinutes($row[0]) $row[1]
        }
        if ($Dirty -and $case.Native) { Add-SpLogLine $case.P $case.T.AddMinutes(220) '#1 failed: exit 5' }
    }
    # chatqd.log: 3 reply steps (1000, 3000, 2000 ms), 1 block step, over exactly 2 h
    $c0 = [DateTimeOffset]::Now.AddHours(-12)
    Add-SpLogLine $nd $c0 'seam spawn: launches recorded'
    Add-SpLogLine $nd $c0.AddMinutes(1) 'step 1 reply exited 0 after 1000 ms'
    Add-SpLogLine $nd $c0.AddMinutes(30) 'step 2 reply exited 0 after 3000 ms'
    Add-SpLogLine $nd $c0.AddMinutes(60) 'step 3 block exited 0 after 500 ms'
    Add-SpLogLine $nd $c0.AddMinutes(90) 'step 4 reply exited 5 after 2000 ms'
    Add-SpLogLine $nd $c0.AddMinutes(120) 'watcher idle'
}

# --- scenarios ------------------------------------------------------------------------------

$S = [ordered]@{}

$S['shadow-day.1'] = @{ What = 'H4 Tier 1: default run is an analyzer self-test only (this script''s analyzer on its own made-up logs); the day itself is proved only with -Real on the real day''s logs (-LogRoot)'; Run = {
        $sb = New-RealSandbox -Name 'shadow-day' -NoTool
        $clean = Join-Path $sb.Root 'clean'
        $dirty = Join-Path $sb.Root 'dirty'
        New-SpShadowFixture $clean
        New-SpShadowFixture $dirty -Dirty
        $c = Get-SpShadowReport $clean
        $d = Get-SpShadowReport $dirty
        $cl = Format-SpShadowReport $c
        $dl = Format-SpShadowReport $d
        $null = Assert-SpSelf 'shadow-day.1' (($c.Missing.Count -eq 0) -and $c.HeaderWatcher.Count -eq 0 -and $c.HostworkOpen.Count -eq 0 -and $c.RustOnly.Count -eq 0 -and $c.PsOnly.Count -eq 0 -and $c.HostworkLines -eq 2 -and $c.RustAlerts -eq 1 -and $c.PsAlerts -eq 1) "the matching pair reports nothing (the settled 'no done alert' and the reset alert are not counted): $cl"
        $null = Assert-SpSelf 'shadow-day.1' ($d.HeaderWatcher.Count -eq 1) "the known header.watcher difference is reported once ($dl)"
        $null = Assert-SpSelf 'shadow-day.1' ($d.HostworkOpen.Count -eq 1 -and $d.HostworkOpen[0] -like '7002*') "the hostwork line with no agree after it (7002) is reported; 7001, which agreed, is not: [$($d.HostworkOpen -join '; ')]"
        $null = Assert-SpSelf 'shadow-day.1' ($d.RustOnly.Count -eq 1 -and $d.RustOnly[0] -eq 'needs-input sess-bbbb') "the candidate PowerShell sent no alert for is reported: [$($d.RustOnly -join '; ')]"
        $null = Assert-SpSelf 'shadow-day.1' ($d.PsOnly.Count -eq 1 -and $d.PsOnly[0] -eq 'done sess-cccc') "the PowerShell alert with no candidate is reported: [$($d.PsOnly -join '; ')]"
        $null = Assert-SpSelf 'shadow-day.1' ($d.OtherDiffs.ContainsKey('rows[2].why') -and $d.OtherDiffs.Count -eq 1) 'another diff path is counted apart from header.watcher'
        $none = Get-SpShadowReport (Join-Path $sb.Root 'nothing-here')
        $null = Assert-SpSelf 'shadow-day.1' ($none.Missing.Count -eq 2) "a folder with no logs says what is missing, not a clean day: [$($none.Missing -join ', ')]"
        Write-RealHand 'shadow-day.1' 'the live half (a real VS Code chat has its note in data/host-work/<pid>.json, gone 30 s after stop; a job answered in its chat closed skipped; away from the PC a finished chat goes to a live-alert step) needs real VS Code chats and a real away state'
        if (Assert-RealGate 'shadow-day.1' "reads the real shadow day's overlay-shadow.log and overlay.log from -LogRoot, default data\logs" -Real:$Real) {
            $root = if ($LogRoot) { $LogRoot } else { Join-Path $script:SpRoot 'data\logs' }
            $r = Get-SpShadowReport $root
            if ($r.Missing.Count) { Write-RealHand 'shadow-day.1' "no $($r.Missing -join ' / ') under $root (the shadow was removed in 0.12.0: point -LogRoot at a day's copy)" }
            else {
                Write-Host ("REPORT shadow-day.1 : " + (Format-SpShadowReport $r))
                foreach ($x in $r.HeaderWatcher) { Write-Host "  header.watcher: $x" }
                foreach ($x in $r.HostworkOpen) { Write-Host "  hostwork never agreed: $x" }
                foreach ($x in $r.OtherDiffs.Keys) { Write-Host "  diff $x x$($r.OtherDiffs[$x])" }
                if ($r.HostworkLines -lt 1 -or ($r.RustAlerts + $r.PsAlerts) -lt 1) {
                    $why = "no activity in the logs to compare (hostwork lines $($r.HostworkLines), alert candidate lines $($r.RustAlerts), PowerShell alert lines $($r.PsAlerts))"
                    if ($r.RustAlerts -eq 0) { $why += "; no 'alert candidate <event> <sid>' line matched the expected form" }
                    Write-RealHand 'shadow-day.1' $why
                }
                else { $null = Assert-RealCheck 'shadow-day.1' ($r.HeaderWatcher.Count -eq 0 -and $r.HostworkOpen.Count -eq 0 -and $r.RustOnly.Count -eq 0 -and $r.PsOnly.Count -eq 0) "the real day from ${root} ($($r.HostworkLines) hostwork lines, $($r.RustAlerts) candidates, $($r.PsAlerts) PowerShell alerts): no header.watcher difference, every hostwork line followed by agree, candidates and alerts match" }
            }
        }
    }
}

$S['night-compare.1'] = @{ What = 'S57 step 1: default run is an analyzer self-test only (this script''s analyzer on its own made-up logs); the step itself is proved only with -Real on the real nights'' logs (-LogRoot)'; Run = {
        $sb = New-RealSandbox -Name 'night-compare' -NoTool
        $clean = Join-Path $sb.Root 'clean'
        $dirty = Join-Path $sb.Root 'dirty'
        New-SpNightFixture $clean
        New-SpNightFixture $dirty -Dirty
        $c = Get-SpNightReport $clean
        $d = Get-SpNightReport $dirty
        $null = Assert-SpSelf 'night-compare.1' (($c.Missing.Count -eq 0) -and $c.PsLines -eq 7 -and $c.NativeLines -eq 7 -and $c.PsOnly.Count -eq 0 -and $c.NativeOnly.Count -eq 0) "two nights that differ only in stamps, clock times and the watcher's own pid diff clean: $(Format-SpNightReport $c)"
        $null = Assert-SpSelf 'night-compare.1' ($d.PsOnly.Count -eq 1 -and $d.PsOnly[0] -like '#2 running*') "the line the native night lacks is reported as the PowerShell night's: [$($d.PsOnly -join '; ')]"
        $null = Assert-SpSelf 'night-compare.1' ($d.NativeOnly.Count -eq 1 -and $d.NativeOnly[0] -like '#1 failed*') "the line only the native night has is reported: [$($d.NativeOnly -join '; ')]"
        $reply = @($c.Steps | Where-Object { $_.Op -eq 'reply' })[0]
        $block = @($c.Steps | Where-Object { $_.Op -eq 'block' })[0]
        $null = Assert-SpSelf 'night-compare.1' ($c.SpanHours -ge 1.999 -and $c.SpanHours -le 2.001) "chatqd.log's span is read as 2 h: $($c.SpanHours)"
        $null = Assert-SpSelf 'night-compare.1' ($reply -and $reply.Count -eq 3 -and $reply.NonZero -eq 1 -and $reply.MedianMs -eq 2000 -and $reply.PerHour -eq 1.5) "reply: 3 steps (one exited 5), median 2000 ms, 1.5 an hour: $($reply | ConvertTo-Json -Compress)"
        $null = Assert-SpSelf 'night-compare.1' ($block -and $block.Count -eq 1 -and $block.PerHour -eq 0.5) "block: 1 step, 0.5 an hour: $($block | ConvertTo-Json -Compress)"
        $none = Get-SpNightReport (Join-Path $sb.Root 'nothing-here')
        $null = Assert-SpSelf 'night-compare.1' ($none.Missing.Count -eq 3) "a folder with no logs says what is missing, not a clean night: [$($none.Missing -join ', ')]"
        Write-RealHand 'night-compare.1' 'a real Claude job and a real Codex job queued behind a real limit overnight (the nights themselves)'
        if (Assert-RealGate 'night-compare.1' "reads the real nights' ps\watcher.log, native\watcher.log and native\chatqd.log from -LogRoot, default data\nights" -Real:$Real) {
            $root = if ($LogRoot) { $LogRoot } else { Join-Path $script:SpRoot 'data\nights' }
            $r = Get-SpNightReport $root
            if ($r.Missing.Count) { Write-RealHand 'night-compare.1' "no $($r.Missing -join ' / ') under $root (copy the two nights there: ps\ and native\)" }
            else {
                Write-Host ("REPORT night-compare.1 : " + (Format-SpNightReport $r))
                foreach ($x in $r.PsOnly) { Write-Host "  only the PowerShell night: $x" }
                foreach ($x in $r.NativeOnly) { Write-Host "  only the native night: $x" }
                if ($r.PsLines -lt 2 -or $r.NativeLines -lt 2 -or $r.Steps.Count -lt 1) {
                    Write-RealHand 'night-compare.1' "too little in the logs to compare (ps watcher.log $($r.PsLines) lines, native watcher.log $($r.NativeLines) lines, chatqd.log steps $($r.Steps.Count)); a night needs lines beyond the start line in both watcher.log files and at least one step in chatqd.log"
                }
                else { $null = Assert-RealCheck 'night-compare.1' ($r.PsOnly.Count -eq 0 -and $r.NativeOnly.Count -eq 0) "the real nights from ${root}: watcher.log diffs clean under the masking ($($r.PsLines) and $($r.NativeLines) lines, $($r.Steps.Count) step ops)" }
            }
        }
    }
}

# --- the real halves (-Real only) -----------------------------------------------------------

function Get-SpClaudeHome {
    if ($env:CLAUDE_CONFIG_DIR) { return $env:CLAUDE_CONFIG_DIR }
    return (Join-Path $env:USERPROFILE '.claude')
}

function Get-SpClaudeExe {
    $c = Get-Command claude -CommandType Application -EA SilentlyContinue | Select-Object -First 1
    if ($c) { return $c.Source }
    return $null
}

function Read-SpSessionEntries([string]$Dir, [string]$SessionId) {
    # the fields of ~/.claude/sessions/*.json this spike notes (cwd and sessionId, to tell the throwaway's entry from another chat's)
    $o = @{}
    if (-not (Test-Path -LiteralPath $Dir)) { return $o }
    foreach ($f in @(Get-ChildItem -LiteralPath $Dir -Filter '*.json' -File -EA SilentlyContinue)) {
        $j = try { (Read-SpFile $f.FullName) | ConvertFrom-Json } catch { $null }
        if (-not $j) { continue }
        $e = [ordered]@{ file = $f.Name }
        foreach ($k in 'sessionId', 'cwd', 'kind', 'entrypoint', 'status', 'busy', 'state') { if ($j.PSObject.Properties[$k]) { $e[$k] = [string]$j.$k } }
        $o[$f.Name] = $e
    }
    return $o
}

function Remove-SpClaudeChat([string]$Id) {
    # the transcript (and its folder) of a chat this script made: matched on the exact id
    $proj = Join-Path (Get-SpClaudeHome) 'projects'
    if (-not (Test-Path -LiteralPath $proj)) { return }
    foreach ($d in @(Get-ChildItem -LiteralPath $proj -Directory -EA SilentlyContinue)) {
        $f = Join-Path $d.FullName "$Id.jsonl"
        if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f -Force -EA SilentlyContinue }
        $s = Join-Path $d.FullName $Id
        if (Test-Path -LiteralPath $s) { Remove-Item -LiteralPath $s -Recurse -Force -EA SilentlyContinue }
    }
}

function Find-SpTranscript([string]$Id) {
    $proj = Join-Path (Get-SpClaudeHome) 'projects'
    foreach ($d in @(Get-ChildItem -LiteralPath $proj -Directory -EA SilentlyContinue)) {
        $f = Join-Path $d.FullName "$Id.jsonl"
        if (Test-Path -LiteralPath $f) { return $f }
    }
    return $null
}

function Get-SpEntrypoints([string[]]$Lines) {
    # the "entrypoint" key alone, of each line
    $o = New-Object System.Collections.ArrayList
    foreach ($l in $Lines) { if ($l -match '"entrypoint"\s*:\s*"([^"]*)"') { [void]$o.Add($Matches[1]) } }
    return , @($o | Select-Object -Unique)
}

function Start-SpClaude {
    # a real claude -p, started here and watched while it runs; returns the Process and its readers
    param([string]$Exe, [string[]]$Arguments, [string]$WorkDir)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = ConvertTo-RealArgLine $Arguments
    $psi.WorkingDirectory = $WorkDir
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardInput = $true
    $p = New-Object System.Diagnostics.Process
    $p.StartInfo = $psi
    [void]$p.Start()
    $p.StandardInput.Close()
    return [pscustomobject]@{ Proc = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
}

function Watch-SpClaude {
    # polls sessions/ until the run ends or $TimeoutSec: every distinct entry state seen, for entries not there before
    # Only an entry whose cwd is $Cwd (the throwaway folder) or whose sessionId is $ChatId
    # (the id this script passed) is kept: an unrelated chat's entry is never recorded.
    param($Run, [string]$SessDir, $Before, [int]$TimeoutSec = 180, [string]$Cwd, [string]$ChatId)
    $normCwd = if ($Cwd) { $Cwd.Replace('/', '\').TrimEnd('\') } else { $null }
    $seen = New-Object System.Collections.ArrayList
    $keys = @{}
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $timedOut = $false
    while (-not $Run.Proc.HasExited) {
        if ($sw.Elapsed.TotalSeconds -gt $TimeoutSec) { $timedOut = $true; & taskkill.exe /T /F /PID $Run.Proc.Id 2>&1 | Out-Null; break }
        $now = Read-SpSessionEntries $SessDir $null
        foreach ($n in $now.Keys) {
            if ($Before.ContainsKey($n)) { continue }
            $ecwd = if ($now[$n].Contains('cwd')) { ([string]$now[$n]['cwd']).Replace('/', '\').TrimEnd('\') } else { $null }
            $mine = ($normCwd -and $ecwd -and $ecwd -ieq $normCwd) -or ($ChatId -and $now[$n].Contains('sessionId') -and $now[$n]['sessionId'] -eq $ChatId)
            if (-not $mine) { continue }
            $k =($now[$n].GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ','
            if (-not $keys.ContainsKey($k)) { $keys[$k] = $true; [void]$seen.Add([pscustomobject]@{ AtMs = [int]$sw.ElapsedMilliseconds; Entry = $now[$n] }) }
        }
        Start-Sleep -Milliseconds 250
    }
    [void]$Run.Proc.WaitForExit(10000)
    [void]$Run.Out.Wait(5000); [void]$Run.Err.Wait(5000)
    return [pscustomobject]@{ Seen = @($seen); TimedOut = $timedOut; Exit = $(if ($timedOut) { -1 } else { $Run.Proc.ExitCode }); Ms = [int]$sw.ElapsedMilliseconds }
}

$S['bg-entrypoint.1'] = @{ What = 'S30 item 18: the real claude -p starts a background agent in a throwaway chat; the async_launched entrypoint, the sessions/ entry (kind, entrypoint) while it runs, then own claude -p --resume and its entrypoint; behind -Real'; Run = {
        $id = 'bg-entrypoint.1'
        if (-not (Assert-RealGate $id 'claude -p --session-id <new> asking for a background agent in a throwaway folder, then claude -p --resume <id>; reads ~/.claude/sessions and the transcript''s entrypoint key; deletes the chat after' -Real:$Real)) { return }
        $exe = Get-SpClaudeExe
        if (-not $exe) { Write-RealHand $id 'no claude on the PATH'; return }
        $sb = New-RealSandbox -Name 'bg-entrypoint' -NoTool
        $cwd = Join-Path $sb.Work 'bg'
        $null = New-Item -ItemType Directory -Path $cwd -Force
        $chat = [guid]::NewGuid().ToString()
        $sess = Join-Path (Get-SpClaudeHome) 'sessions'
        try {
            $before = Read-SpSessionEntries $sess $null
            $prompt = 'Start one background agent (the Task tool, run_in_background true) whose whole job is to reply with the word hi, then answer only the word launched.'
            $run = Start-SpClaude -Exe $exe -Arguments @('-p', $prompt, '--session-id', $chat, '--permission-mode', 'acceptEdits') -WorkDir $cwd
            $w = Watch-SpClaude -Run $run -SessDir $sess -Before $before -TimeoutSec 240 -Cwd $cwd -ChatId $chat
            $tr = Find-SpTranscript $chat
            $lines = if ($tr) { @((Read-SpFile $tr) -split "`r?`n" | Where-Object { $_ }) } else { @() }
            $async = @($lines | Where-Object { $_ -like '*async_launched*' })
            $asyncEp = Get-SpEntrypoints $async
            $allEp = Get-SpEntrypoints $lines
            $rec = [ordered]@{ chat = $chat; exit = $w.Exit; timedOut = $w.TimedOut; ms = $w.Ms; asyncLaunchedRecords = $async.Count; asyncEntrypoints = $asyncEp; allEntrypoints = $allEp; sessionsEntries = @($w.Seen | ForEach-Object { $_.Entry }) }
            # the user's own claude -p --resume into the same chat: the entrypoint its new records carry
            $n0 = $lines.Count
            $r2 = Invoke-RealCmd -Sandbox $sb -Name 'resume' -File $exe -Arguments @('-p', 'Reply with the word ok.', '--resume', $chat, '--permission-mode', 'acceptEdits') -TimeoutSec 180 -WorkDir $cwd
            $lines2 = if ($tr) { @((Read-SpFile $tr) -split "`r?`n" | Where-Object { $_ }) } else { @() }
            $newEp = Get-SpEntrypoints @($lines2 | Select-Object -Skip $n0)
            $rec.resumeExit = $r2.Exit; $rec.resumeEntrypoints = $newEp
            [System.IO.File]::WriteAllText((Join-Path $sb.Out 'bg-entrypoint.json'), ($rec | ConvertTo-Json -Depth 6), $script:SpUtf8)
            Write-Host "RECORD $id : async_launched records=$($async.Count) entrypoint=[$($asyncEp -join ',')]; sessions/ entries while it ran=[$((@($w.Seen | ForEach-Object { 'kind=' + $_.Entry['kind'] + ' entrypoint=' + $_.Entry['entrypoint'] + ' status=' + $_.Entry['status'] }) -join ' | '))]; own resume entrypoint=[$($newEp -join ',')] (saved to $($sb.Out)\bg-entrypoint.json)"
            if (-not $async.Count) { Write-RealHand $id 'the prompt started no background agent (no async_launched record): reword it, or queue it through chatq into an idle side-bar chat as the step says' }
            else { $null = Assert-RealCheck $id (($asyncEp -contains 'sdk-cli') -and ($newEp -contains 'sdk-cli')) "async_launched's entrypoint [$($asyncEp -join ',')] and a resumed claude -p's [$($newEp -join ',')] are sdk-cli (what Get-ChatBackgroundTasks -SkipPrint goes by)" }
            if (-not $w.Seen.Count) { Write-RealHand $id 'no sessions/ file appeared for the claude -p: with none, only the queue tells chatq a run is under way (note it)' }
            Write-RealHand $id 'Show it afterwards ending the old process rather than reading the chat as held, for a chat idle in the side bar, needs the real panel'
        }
        finally { Remove-SpClaudeChat $chat }
    }
}

$S['print-session-entry.1'] = @{ What = 'S38 item 5: a real claude -p running in a throwaway folder: its ~/.claude/sessions entry while it runs - busy or not, and its kind; behind -Real'; Run = {
        $id = 'print-session-entry.1'
        if (-not (Assert-RealGate $id 'claude -p --session-id <new> on a long answer in a throwaway folder; reads ~/.claude/sessions while it runs; deletes the chat after' -Real:$Real)) { return }
        $exe = Get-SpClaudeExe
        if (-not $exe) { Write-RealHand $id 'no claude on the PATH'; return }
        $sb = New-RealSandbox -Name 'print-session-entry' -NoTool
        $cwd = Join-Path $sb.Work 'p'
        $null = New-Item -ItemType Directory -Path $cwd -Force
        $chat = [guid]::NewGuid().ToString()
        $sess = Join-Path (Get-SpClaudeHome) 'sessions'
        try {
            $before = Read-SpSessionEntries $sess $null
            $run = Start-SpClaude -Exe $exe -Arguments @('-p', 'Write the numbers one to three hundred, each on its own line, with a short comment after each.', '--session-id', $chat) -WorkDir $cwd
            $w = Watch-SpClaude -Run $run -SessDir $sess -Before $before -TimeoutSec 240 -Cwd $cwd -ChatId $chat
            $rec = [ordered]@{ chat = $chat; exit = $w.Exit; ms = $w.Ms; samples = @($w.Seen | ForEach-Object { [ordered]@{ atMs = $_.AtMs; entry = $_.Entry } }) }
            [System.IO.File]::WriteAllText((Join-Path $sb.Out 'print-session-entry.json'), ($rec | ConvertTo-Json -Depth 6), $script:SpUtf8)
            $txt = (@($w.Seen | ForEach-Object { ($_.Entry.GetEnumerator() | Where-Object { $_.Name -ne 'file' } | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ' ' }) -join ' | ')
            Write-Host "RECORD $id : states seen in the sessions/ entry of the claude -p while it ran (ms $($w.Ms), exit $($w.Exit)): $txt (saved to $($sb.Out)\print-session-entry.json)"
            if (-not $w.Seen.Count) { Write-RealHand $id 'no new sessions/ file appeared for the claude -p: the extension''s hold and Repair-ChatListed then have nothing to rest on (note it)' }
            else {
                # a recording spike: the RECORD line above (states, kind) is for a person to read; it is not judged
                $null = Assert-RealCheck $id ($w.Seen.Count -ge 1 -and $w.Exit -eq 0) "a sessions/ entry of this run's own folder or chat appeared and the claude -p exited 0 (that and nothing more: the states are in the RECORD line, not judged)"
            }
        }
        finally { Remove-SpClaudeChat $chat }
    }
}

# code -n: windows of Code by title, read with EnumWindows; closed only with WM_CLOSE
if (-not ('SpWin' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class SpWin {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static string[] Find(string needle) {
        var o = new List<string>();
        EnumWindows((h, l) => {
            if (!IsWindowVisible(h)) return true;
            var sb = new StringBuilder(512);
            GetWindowText(h, sb, 512);
            var t = sb.ToString();
            if (t.Length > 0 && t.IndexOf(needle, StringComparison.OrdinalIgnoreCase) >= 0 && t.IndexOf("Visual Studio Code", StringComparison.OrdinalIgnoreCase) >= 0) {
                uint pid; GetWindowThreadProcessId(h, out pid);
                o.Add(h.ToInt64().ToString() + "|" + pid.ToString() + "|" + t);
            }
            return true;
        }, IntPtr.Zero);
        return o.ToArray();
    }
    public static void Close(long h) { PostMessage(new IntPtr(h), 0x0010, IntPtr.Zero, IntPtr.Zero); }
}
'@
}

$S['vscode-code-n.1'] = @{ What = 'S30 item 8: code -n <folder> with no window on it opens one, and again on it opens no second (windows counted by title); behind -Real'; Run = {
        $id = 'vscode-code-n.1'
        if (-not (Assert-RealGate $id 'the real code CLI: code -n <throwaway folder> twice; windows listed by title (EnumWindows, read only); the one it opened closed with WM_CLOSE' -Real:$Real)) { return }
        $cli = Get-RealVsCodeCli
        if (-not $cli.Found) { Write-RealHand $id 'no VS Code code CLI found'; return }
        $sb = New-RealSandbox -Name 'vscode-code-n' -NoTool
        $leaf = 'spike-code-n-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
        $folder = Join-Path $sb.Work $leaf
        $null = New-Item -ItemType Directory -Path $folder -Force
        # windows whose title holds the throwaway folder's name (a fresh guid-suffixed leaf), by handle, before the run
        $preHandles = @(@([SpWin]::Find($leaf)) | ForEach-Object { $_.Split('|')[0] })
        try {
            $null = Invoke-RealCmd -Sandbox $sb -Name 'code-1' -File $cli.Path -Arguments @('-n', $folder) -TimeoutSec 60
            $ok = $false
            # the window may take a while on a cold start: wait up to 60 s
            for ($i = 0; $i -lt 120 -and -not $ok; $i++) { Start-Sleep -Milliseconds 500; $ok = (@([SpWin]::Find($leaf)).Count -ge 1) }
            $w1 = @([SpWin]::Find($leaf))
            $null = Assert-RealCheck $id ($w1.Count -eq 1) "code -n on a fresh throwaway folder opened one window: $($w1.Count) window(s) titled with it"
            $null = Invoke-RealCmd -Sandbox $sb -Name 'code-2' -File $cli.Path -Arguments @('-n', $folder) -TimeoutSec 60
            Start-Sleep -Seconds 6
            $w2 = @([SpWin]::Find($leaf))
            $same = ($w1.Count -eq 1 -and $w2.Count -eq 1 -and $w1[0].Split('|')[0] -eq $w2[0].Split('|')[0])
            $null = Assert-RealCheck $id $same "code -n on the open folder opened no second window and kept the first ($($w2.Count) window(s))"
            Write-RealHand $id 'that the window was brought forward (the foreground) is for the eyes: this reads only that none was added'
        }
        finally {
            # every window titled with the throwaway folder's name that was not there when the run began
            foreach ($w in @([SpWin]::Find($leaf))) {
                $h = $w.Split('|')[0]
                if ($h -notin $preHandles) { [SpWin]::Close([long]$h) }
            }
        }
    }
}

exit (Invoke-RealScenarios -Name 'real-spikes' -Scenarios $S -Only $Only -List:$List -Real:$Real)
