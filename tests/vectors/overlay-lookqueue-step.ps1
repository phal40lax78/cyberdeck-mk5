# tests/vectors/overlay-lookqueue-step.ps1: native/vectors/overlay-lookqueue-step.json,
# the look-queue step the Rust host runs itself (native/overlay/collect/src/
# lookstep.rs): Invoke-ChatOverlayLookQueue (src/overlay-host.ps1) as the host
# sends it its args - the crash continue on args.crash
# (Invoke-ChatqCrashContinue) and auto-continue's scan on args.auto
# (Update-ChatOverlayAuto -Scan, Invoke-ChatqAutoContinueScan, New-ChatqAutoJob),
# the first continue it queued said in the balloon (Show-ChatOverlayAutoQueued).
# The runner is native/overlay/collect/tests/lookqueue_step.rs.
#
# An input is one call, in a data/ of the case's own, {D} standing for it (the
# drive letter upper case, {d} lower), {G} for the slug of {D}\proj, the folder
# Claude files a chat of that cwd under. In a line of a transcript, a queue
# file, a marker or a racer {D} is written with its backslashes doubled, as the
# JSON holds it. Times are UTC stamps; the clock is pinned at input.now, in the
# zone input.zone ({id: its Windows id, utcOffsetMinutes}), where the balloon's
# and the jobs.log lines' clock times are read.
# - config, autoState: the text of data/config.json and data/auto-continue.json,
#   where the case has one. The crash switch is the config's autoContinueCrash
#   (Get-ChatqAutoContinueCrash), the auto switch its autoContinue and the
#   chats' always and never the state's chats.
# - mkdirs: folders of {D} made first (default proj, the chats' cwd; none, and
#   the chat cannot say where it ran).
# - files: transcripts {id, dir, lines, mtime}, claude/projects/<dir>/<id>.jsonl,
#   lines joined by a line feed with a final one; a chat with none is not found.
# - queue: job files {name, text} left in data/queue; markers: files {name, text,
#   mtime} left in data/auto (the answered cut-offs and the jobs' markers; the
#   mtime always given, as the scan prunes those over 8 days old by it).
# - sessions: registry files {pid, sessionId, kind, entrypoint}, claude/sessions/
#   <pid>.json, started at 01:00:00; args.procs lists the processes the host
#   found {pid, parent, name, start}: a chat is alive where its pid is among
#   them as a claude or node that started within 10 s of the file's startedAt.
# - racers: markers {name, text} another scan makes between this one's read of
#   data/auto and its New-ChatqAutoMarker of that name, so the exclusive create
#   finds the name taken.
# - watcher: ok (default) or throw, what Request-ChatqWatcher does.
# - args: {procs, crash, auto, claudeHome}: the rows of ask::step_row (id,
#   title, why, resetsAt, at, cwd, path, cause, group, limitUuid, mid, hostPid,
#   tasks), crash those of a restart, auto the cut-offs the pass found.
#   claudeHome is the case's {D}\claude, which the runner adds; the stub host
#   state's Ctx.ClaudeHome and CLAUDE_CONFIG_DIR are the same folder. Where a
#   case holds rawArgs, args is that and nothing else (the empty one).
#
# The answer is {result, log, watcher, balloons, autoQueued, saved, autoState,
# jobs, prompts, jobsLog, markers}:
# - result: the step's {queued, crash, auto}, queued a bool and the others
#   the numbers each queued.
# - log: the overlay log lines in the order written {text, always}, every one
#   (the host keeps a line that is not always once in 5 minutes; here none is
#   held back). The .NET text of an unreadable file is not here.
# - watcher: Request-ChatqWatcher's calls, the wake of each (poke).
# - balloons: what Show-ChatOverlayBalloon was given {text, ms}.
# - autoQueued: the jobs $Ctx.AutoQueued held when Show-ChatOverlayAutoQueued
#   began, in the order the scan queued them {seq, id, title}.
# - saved: the keys Save-ChatqAskAnswer marked answered in $Ctx.AskState (the
#   crash continue's), sorted ordinally.
# - autoState: data/auto-continue.json after, {since, told}, or null where
#   there is none.
# - jobs: every data/queue/*.json read back, by name, its keys sorted ordinally,
#   a path made {D}, {d} and {G}; prompts: the other files of data/queue, by
#   name, their text as the file holds it (a mark would show); jobsLog: jobs.log
#   cut at each line feed, the stamp taken off the front.
# - markers: every file of data/auto after, by name: its JSON read back, keys
#   sorted ordinally, or its text where it is none (a marker caught mid-write);
#   a file the scan pruned is not there.
# A job's own id and seq follow the clock and the queue; the seeded jobs keep
# the ones they were given.

$script:NvLookNow = '2026-10-19T03:00:00.0000000Z'
$script:NvLookStart = '2026-10-19T01:00:00.0000000Z'

function Get-NvLookId([int]$N) { '{0:x2}{0:x2}{0:x2}{0:x2}-0b0b-40b0-80b0-0b0b0b0b{0:x4}' -f $N }
function Get-NvLookMs([string]$Stamp) { [int64][DateTimeOffset]::Parse($Stamp, $script:NvInv).ToUnixTimeMilliseconds() }

function New-NvLookChat([int]$N, [string]$Title = 'Fix the build', [string]$Mode = '', [string]$Model = 'claude-opus-4-1') {
    # a transcript: the prompt that titles the chat and a reply that names its model
    $extra = if ($Mode) { ',"permissionMode":"' + $Mode + '"' } else { '' }
    [ordered]@{
        id = (Get-NvLookId $N); dir = '{G}'; mtime = '2026-10-19T02:00:00Z'
        lines = @(
            ('{"type":"user","timestamp":"2026-10-19T01:00:00.000Z","cwd":"{D}\\proj"' + $extra + ',"message":{"role":"user","content":"' + $Title + '"}}'),
            ('{"type":"assistant","timestamp":"2026-10-19T01:00:05.000Z","cwd":"{D}\\proj","message":{"model":"' + $Model + '","role":"assistant","content":[{"type":"text","text":"ok"}]}}')
        )
    }
}

function New-NvLookRow([int]$N, [string]$Title = 'Fix the build', [string]$Why = 'limit', [string]$At = '', $ResetsAt = $null, [string]$Uuid = '', [string]$Cause = '', [bool]$Mid = $false, $Tasks = @(), $HostPid = $null, [string]$Id = '') {
    # a cut-off as ask::step_row sends it
    if (-not $Id) { $Id = Get-NvLookId $N }
    [ordered]@{
        id = $Id; title = $Title; why = $Why; resetsAt = $ResetsAt; at = $At; cwd = '{D}\proj'
        path = ('{D}\claude\projects\{G}\' + $Id + '.jsonl'); cause = $Cause; group = '{G}'
        limitUuid = $Uuid; mid = $Mid; hostPid = $HostPid; tasks = @($Tasks)
    }
}

function New-NvLookCrashRow([int]$N, [string]$Title = 'Fix the build', [string]$Cause = 'oom', [string]$Uuid = 'h4242', [bool]$Mid = $false, $Tasks = @(), [string]$At = '2026-10-19T02:57:00.0000000Z') {
    # a chat a VS Code window's restart cut off, 3 minutes ago
    New-NvLookRow $N $Title 'restart' $At $null $Uuid $Cause $Mid $Tasks 4242
}

function New-NvLookLimitRow([int]$N, [string]$Title = 'Fix the build', [string]$At = '2026-10-19T02:00:00.0000000Z', $Resets = '2026-10-19T04:00:00.0000000Z', [string]$Uuid = '') {
    # a chat the limit cut off at 11:00, resetting at 13:00 (Seoul)
    if (-not $Uuid) { $Uuid = "u-$N" }
    New-NvLookRow $N $Title 'limit' $At $Resets $Uuid
}

function New-NvLookOverloadedRow([int]$N, [string]$Title = 'Fix the build', [string]$At = '2026-10-19T02:50:00.0000000Z', [string]$Uuid = '') {
    if (-not $Uuid) { $Uuid = "o-$N" }
    New-NvLookRow $N $Title 'overloaded' $At $null $Uuid
}

function New-NvLookTask([string]$Kind, [string]$Id, [string]$Note) { [ordered]@{ kind = $Kind; id = $Id; note = $Note } }

function New-NvLookJob([string]$Id, [int]$Seq, [string]$State, [string]$Kind, [string]$Session, $More) {
    # <Id>.json: a job another process left in the queue, created at 01:<seq>
    $o = [ordered]@{
        id = $Id; seq = $Seq; kind = $Kind; state = $State; provider = 'claude'; sessionId = $Session
        title = "Job $Seq"; createdAt = ('2026-10-19T01:{0:d2}:00.0000000Z' -f $Seq); promptFile = $null; rule = $null; home = $null
    }
    if ($More) { foreach ($k in @($More.Keys)) { $o[$k] = $More[$k] } }
    [ordered]@{ name = "$Id.json"; text = (ConvertTo-NvJson $o -Compress) }
}

function New-NvLookMarker([string]$Name, [string]$Text, [string]$Mtime = '2026-10-19T02:30:00Z') {
    [ordered]@{ name = $Name; text = $Text; mtime = $Mtime }
}

function New-NvLookSession([int]$ProcId, [int]$N, [string]$Kind = 'interactive', [string]$Entry = 'claude-vscode') {
    [ordered]@{ pid = $ProcId; sessionId = (Get-NvLookId $N); kind = $Kind; entrypoint = $Entry }
}

function New-NvLookProc([int]$ProcId, [string]$Name = 'claude', [string]$Start = '') {
    if (-not $Start) { $Start = $script:NvLookStart }
    [ordered]@{ pid = $ProcId; parent = 1; name = $Name; start = $Start }
}

function Get-NvLookConfig([string]$Crash = '', [string]$Auto = '') {
    # config.json: $Crash and $Auto are what the key holds, as JSON text; none, no key
    $p = @()
    if ($Auto) { $p += '"autoContinue":' + $Auto }
    if ($Crash) { $p += '"autoContinueCrash":' + $Crash }
    return '{' + ($p -join ',') + '}'
}

function Get-NvLookAutoState($Since = '2026-10-19T00:00:00.0000000Z', [bool]$Told = $false, $Chats = $null, $Streak = $null) {
    # auto-continue.json: -Chats {session id: always|never}, -Streak {session id: n}
    $c = [ordered]@{}
    foreach ($k in @(if ($Chats) { $Chats.Keys })) { $c[$k] = [ordered]@{ auto = [string]$Chats[$k]; at = 'x'; title = 't' } }
    $s = [ordered]@{}
    foreach ($k in @(if ($Streak) { $Streak.Keys })) { $s[$k] = [ordered]@{ n = [int]$Streak[$k]; uuid = $null } }
    ConvertTo-NvJson ([ordered]@{ v = 1; since = $Since; noticed = $true; told = $Told; chats = $c; streak = $s }) -Compress
}

function New-NvLookCase([string]$Name, $F) {
    $z = [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 }
    $i = [ordered]@{ zone = $z; now = $script:NvLookNow }
    foreach ($k in 'config', 'autoState') { if ($F.Contains($k)) { $i[$k] = $F[$k] } }
    $i['mkdirs'] = $(if ($F.Contains('mkdirs')) { @($F['mkdirs']) } else { @('proj') })
    foreach ($k in 'files', 'queue', 'markers', 'sessions', 'racers') { if ($F.Contains($k)) { $i[$k] = @($F[$k]) } }
    if ($F.Contains('watcher')) { $i['watcher'] = $F['watcher'] }
    if ($F.Contains('rawArgs')) { $i['args'] = $F['rawArgs'] }
    else {
        $i['args'] = [ordered]@{
            procs = @(if ($F.Contains('procs')) { $F['procs'] })
            crash = @(if ($F.Contains('crash')) { $F['crash'] })
            auto  = @(if ($F.Contains('auto')) { $F['auto'] })
        }
    }
    [ordered]@{ name = $Name; input = $i }
}

# --- the fixture ---------------------------------------------------------------

function Expand-NvLookText([string]$S, [string]$Data, [switch]$Json) {
    $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
    $low = $Data.Substring(0, 1).ToLowerInvariant() + $Data.Substring(1)
    $slug = Get-ChatSlug ($up + '\proj')
    if ($Json) { $up = $up.Replace('\', '\\'); $low = $low.Replace('\', '\\') }
    return $S.Replace('{D}', $up).Replace('{d}', $low).Replace('{G}', $slug)
}

function Convert-NvLookBack($S, [string]$Data) {
    # an answer's paths with the case's folder put back as {D}, {d} and {G}
    if ($null -eq $S) { return $null }
    $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
    $low = $Data.Substring(0, 1).ToLowerInvariant() + $Data.Substring(1)
    $slug = Get-ChatSlug ($up + '\proj')
    return ([string]$S).Replace($up, '{D}').Replace($low, '{d}').Replace($slug, '{G}')
}

function ConvertTo-NvLookNorm($V, [string]$Data) {
    # a value read back: paths made {D}, an object's keys sorted ordinally
    if ($null -eq $V) { return $null }
    if ($V -is [string]) { return (Convert-NvLookBack $V $Data) }
    $pairs = $null
    if ($V -is [System.Management.Automation.PSCustomObject]) { $pairs = @($V.PSObject.Properties | ForEach-Object { , @($_.Name, $_.Value) }) }
    elseif ($V -is [System.Collections.IDictionary]) { $pairs = @($V.PSBase.Keys | ForEach-Object { , @([string]$_, $V[$_]) }) }
    if ($null -ne $pairs) {
        $names = [string[]]@($pairs | ForEach-Object { $_[0] })
        [Array]::Sort($names, [StringComparer]::Ordinal)
        $o = [ordered]@{}
        foreach ($n in $names) { $o[$n] = ConvertTo-NvLookNorm (@($pairs | Where-Object { $_[0] -ceq $n })[0][1]) $Data }
        return $o
    }
    if ($V -is [System.Collections.IEnumerable]) { return , @(foreach ($x in $V) { , (ConvertTo-NvLookNorm $x $Data) }) }
    return $V
}

function Set-NvLookFiles($In, [string]$Data) {
    $u8 = $script:NvUtf8
    $chatHome = Join-Path $Data 'claude'
    $null = New-Item -ItemType Directory -Path (Join-Path $chatHome 'projects') -Force
    foreach ($d in @($In.mkdirs)) { $null = New-Item -ItemType Directory -Path (Join-Path $Data ([string]$d)) -Force }
    foreach ($f in @(@{ k = 'config'; n = 'config.json' }, @{ k = 'autoState'; n = 'auto-continue.json' })) {
        if (Get-NvHas $In $f.k) { [IO.File]::WriteAllBytes((Join-Path $Data $f.n), $u8.GetBytes([string]$In.($f.k))) }
    }
    foreach ($f in @(if (Get-NvHas $In 'files') { $In.files })) {
        $dir = Join-Path (Join-Path $chatHome 'projects') (Expand-NvLookText ([string]$f.dir) $Data)
        $null = New-Item -ItemType Directory -Path $dir -Force
        $p = Join-Path $dir "$($f.id).jsonl"
        $text = (@(@($f.lines) | ForEach-Object { Expand-NvLookText ([string]$_) $Data -Json }) -join "`n") + "`n"
        [IO.File]::WriteAllBytes($p, $u8.GetBytes($text))
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
    foreach ($f in @(if (Get-NvHas $In 'queue') { $In.queue })) {
        $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
        [IO.File]::WriteAllBytes((Join-Path $script:ChatqQueueDir ([string]$f.name)), $u8.GetBytes((Expand-NvLookText ([string]$f.text) $Data -Json)))
    }
    foreach ($f in @(if (Get-NvHas $In 'markers') { $In.markers })) {
        $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir -Force
        $p = Join-Path $script:ChatqAutoDir ([string]$f.name)
        [IO.File]::WriteAllBytes($p, $u8.GetBytes((Expand-NvLookText ([string]$f.text) $Data -Json)))
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
    foreach ($s in @(if (Get-NvHas $In 'sessions') { $In.sessions })) {
        $d = Join-Path $chatHome 'sessions'
        $null = New-Item -ItemType Directory -Path $d -Force
        $o = [ordered]@{
            pid = [int]$s.pid; sessionId = [string]$s.sessionId; cwd = (Join-Path $Data 'proj'); status = 'idle'
            kind = [string]$s.kind; entrypoint = [string]$s.entrypoint; startedAt = (Get-NvLookMs $script:NvLookStart)
        }
        [IO.File]::WriteAllBytes((Join-Path $d "$([int]$s.pid).json"), $u8.GetBytes((ConvertTo-NvJson $o -Compress)))
    }
}

# --- the step, under the seams -------------------------------------------------

function Read-NvLookJsonOrText([string]$Path, [string]$Data) {
    $text = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($Path))
    if (-not $text.Trim()) { return $text }
    try { return (ConvertTo-NvLookNorm (Read-NvJson $text) $Data) }
    catch { return (Convert-NvLookBack $text $Data) }
}

function Get-NvLookFiles([string]$Dir, [string]$Data) {
    # a folder's files, sorted ordinally: name, path
    $names = [string[]]@(if (Test-Path -LiteralPath $Dir) { Get-ChildItem -LiteralPath $Dir -File -Force | ForEach-Object { $_.Name } })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    return $names
}

# the step in a function of its own, so that the functions it defines are the
# tool's callees' to find: the overlay log, the watcher request, the marker's
# exclusive create (a racer takes the name first) and the balloon's list
function Invoke-NvLookRun($In, [string]$Data, [string]$ChatHome) {
    $script:NvLookLog = [System.Collections.Generic.List[object]]::new()
    $script:NvLookWake = [System.Collections.Generic.List[string]]::new()
    $script:NvLookQueued = @()
    $script:NvLookThrows = (Get-NvHas $In 'watcher') -and [string]$In.watcher -eq 'throw'
    $script:NvLookRacers = @(if (Get-NvHas $In 'racers') { $In.racers })
    $script:NvLookMarkerFn = Get-Command New-ChatqAutoMarker -CommandType Function
    $script:NvLookQueuedFn = Get-Command Show-ChatOverlayAutoQueued -CommandType Function
    $script:NvLookClaudeBlockFn = Get-Command Get-ChatqClaudeBlock -CommandType Function
    $script:NvLookCodexBlockFn = Get-Command Get-ChatqCodexBlock -CommandType Function
    $script:ChatqAutoCache = $null
    $script:ChatqAutoSaid = @{}
    # Get-ChatqHomeDir ignores CLAUDE_CONFIG_DIR on purpose, so a vector must
    # seam the block readers: Get-ChatqBlocks asks for the lane of a job with
    # no 'home' with no ConfigDir, which would read the real ~/.claude (a
    # 'rejected' record there made job #1 blocked) and ~/.codex.
    function Get-ChatqClaudeBlock {
        param([string]$ConfigDir)
        & $script:NvLookClaudeBlockFn -ConfigDir $(if ($ConfigDir) { $ConfigDir } else { $ChatHome })
    }
    function Get-ChatqCodexBlock {
        param([string]$ConfigDir)
        & $script:NvLookCodexBlockFn -ConfigDir $(if ($ConfigDir) { $ConfigDir } else { Join-Path $Data 'codex' })
    }
    function Write-ChatOverlayLog {
        param([string]$Text, [switch]$Always)
        [void]$script:NvLookLog.Add([ordered]@{ text = $Text; always = [bool]$Always })
    }
    function Request-ChatqWatcher {
        param([string]$Wake = 'poke')
        [void]$script:NvLookWake.Add($Wake)
        if ($script:NvLookThrows) { throw 'boom' }
        return [pscustomobject]@{ Alive = $true; Spawned = $false; Respawned = $false; At = (Get-Date) }
    }
    function New-ChatqAutoMarker {
        param([string]$Key, $Fields)
        foreach ($r in $script:NvLookRacers) {
            $p = Join-Path $script:ChatqAutoDir ([string]$r.name)
            if ([string]$r.name -ceq "$Key.json" -and -not (Test-Path -LiteralPath $p)) {
                $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir -Force
                [IO.File]::WriteAllBytes($p, $script:NvUtf8.GetBytes((Expand-NvLookText ([string]$r.text) $Data -Json)))
            }
        }
        return (& $script:NvLookMarkerFn -Key $Key -Fields $Fields)
    }
    function Show-ChatOverlayAutoQueued {
        param($H)
        $script:NvLookQueued = @(foreach ($j in @($H.Ctx.AutoQueued)) { [ordered]@{ seq = [int]$j.seq; id = [string]$j.id; title = [string]$j.title } })
        & $script:NvLookQueuedFn $H
    }
    $ctx = New-ChatOverlayContext -ClaudeHome $ChatHome
    $ctx.WantAsk = $true
    $ctx.WantAuto = $true
    $ctx.WantPhone = $false
    $H = [pscustomobject]@{
        Ctx = $ctx; Snap = $null; Events = [System.Collections.Generic.List[object]]::new(); EventBase = 'step'; EventN = 0
        Standalone = $true; Closing = $false; EventOwner = $null; BalloonKind = ''; BalloonKeys = @()
    }
    $A = Read-NvJson (Expand-NvLookText (ConvertTo-NvJson $In.args -Compress) $Data -Json)
    $before = @(if (Test-Path -LiteralPath $script:ChatqAutoDir) { Get-ChildItem -LiteralPath $script:ChatqAutoDir -Filter *.json -File | ForEach-Object { $_.BaseName } })
    $r = Invoke-ChatOverlayLookQueue $H $A
    $saved = [string[]]@(@($ctx.AskState.Keys) | Where-Object { $_ -cnotin $before })
    [Array]::Sort($saved, [StringComparer]::Ordinal)
    return [pscustomobject]@{ Result = $r; Host = $H; Saved = $saved }
}

Register-NvVector -Name 'overlay-lookqueue-step' -About "the look-queue step the Rust host runs itself (native/overlay/collect/src/lookstep.rs): Invoke-ChatOverlayLookQueue's crash continue (Invoke-ChatqCrashContinue) and auto-continue's scan (Invoke-ChatqAutoContinueScan, New-ChatqAutoJob, Update-ChatOverlayAuto's tail, Show-ChatOverlayAutoQueued), as the step's {queued, crash, auto}, the overlay log lines, the watcher's calls, the balloon, and the jobs, prompts, jobs.log lines, data/auto markers and auto-continue.json they leave; the input is one call over a data folder, {D}, {d} and {G} standing for it and the slug of its proj folder" -Cases {
    $a1, $a2, $a3, $a4 = 1, 2, 3, 4
    $i1 = Get-NvLookId 1
    $i2 = Get-NvLookId 2
    $i3 = Get-NvLookId 3
    $i4 = Get-NvLookId 4
    $c1, $c2, $c3, $c4 = (New-NvLookChat 1), (New-NvLookChat 2 'Review the diff'), (New-NvLookChat 3 'Rebuild the cache'), (New-NvLookChat 4 'Update the docs')
    $hangul = U '\uD55C\uAE00'
    $cfgCrash = Get-NvLookConfig 'true'
    $cfgAuto = Get-NvLookConfig '' '"on"'
    $cfgBoth = Get-NvLookConfig 'true' '"on"'
    $stAuto = Get-NvLookAutoState
    $mk = { param($n, $f) New-NvLookCase $n $f }
    $cr1 = New-NvLookCrashRow 1
    $cr2 = New-NvLookCrashRow 2 'Review the diff'
    $tOld = '2026-10-19T02:49:00.0000000Z'
    $crash = { param($n, $rows, $files, $extra = $null)
        $f = [ordered]@{ config = $cfgCrash; files = @($files); crash = @($rows) }
        if ($extra) { foreach ($k in @($extra.Keys)) { $f[$k] = $extra[$k] } }
        & $mk $n $f
    }
    $autoc = { param($n, $rows, $files, $extra = $null)
        $f = [ordered]@{ config = $cfgAuto; autoState = $stAuto; files = @($files); auto = @($rows) }
        if ($extra) { foreach ($k in @($extra.Keys)) { $f[$k] = $extra[$k] } }
        & $mk $n $f
    }

    # --- the crash switch: Get-ChatqAutoContinueCrash ----------------------------------
    foreach ($v in @('true', '"on"', '"TRUE"', '" on "', '"true"')) {
        & $mk "crash on: autoContinueCrash $v" ([ordered]@{ config = (Get-NvLookConfig $v); files = @($c1); crash = @($cr1) })
    }
    foreach ($v in @('"yes"', '1', '"1"', 'null', '""')) {
        & $mk "crash on, unknown: autoContinueCrash $v" ([ordered]@{ config = (Get-NvLookConfig $v); files = @($c1); crash = @($cr1) })
        & $mk "crash off, unknown and autoContinue off: autoContinueCrash $v" ([ordered]@{ config = (Get-NvLookConfig $v '"off"'); files = @($c1); crash = @($cr1) })
    }
    foreach ($v in @('false', '"off"', '"false"', '" OFF "')) {
        & $mk "crash off: autoContinueCrash $v" ([ordered]@{ config = (Get-NvLookConfig $v); files = @($c1); crash = @($cr1) })
    }
    & $mk 'crash on: no autoContinueCrash in the config' ([ordered]@{ config = '{}'; files = @($c1); crash = @($cr1) })
    & $mk 'crash on: no config.json' ([ordered]@{ files = @($c1); crash = @($cr1) })
    & $mk 'crash on: no key, the auto switch on' ([ordered]@{ config = $cfgAuto; autoState = $stAuto; files = @($c1); crash = @($cr1) })
    & $mk 'crash off: no key, the auto switch off' ([ordered]@{ config = (Get-NvLookConfig '' '"off"'); files = @($c1); crash = @($cr1) })
    & $mk 'crash on: chosen, the auto switch off' ([ordered]@{ config = (Get-NvLookConfig 'true' '"off"'); files = @($c1); crash = @($cr1) })
    & $mk 'crash on: nothing to continue' ([ordered]@{ config = $cfgCrash; files = @($c1) })

    # --- the crash continue ---------------------------------------------------------------
    & $crash 'crash: one chat continued' @($cr1) @($c1)
    & $crash 'crash: two chats continued, numbered in turn' @($cr1, $cr2) @($c1, $c2)
    & $crash 'crash: three chats, the watcher poked once' @($cr1, $cr2, (New-NvLookCrashRow 3 'Rebuild the cache')) @($c1, $c2, $c3)
    & $crash 'crash: mid false is no mid-turn' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242' $false)) @($c1)
    & $crash 'crash: mid true says mid-turn' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242' $true)) @($c1)
    & $crash 'crash: a crash, not an out-of-memory' @((New-NvLookCrashRow 1 'Fix the build' 'crash')) @($c1)
    & $crash 'crash: a chat of a mode keeps it' @($cr1) @((New-NvLookChat 1 'Fix the build' 'plan' 'claude-sonnet-4-5'))
    & $crash 'crash: an h<pid> limit uuid is no restartUuid, the marker is named by it' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242')) @($c1)
    & $crash 'crash: a message uuid is the job''s restartUuid' @((New-NvLookCrashRow 1 'Fix the build' 'oom' '11111111-2222-4333-8444-555555555555')) @($c1)
    & $crash 'crash: no uuid, the key is the time''s ticks' @((New-NvLookCrashRow 1 'Fix the build' 'oom' '')) @($c1)
    & $crash 'crash: tasks the restart took with it are in the prompt' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242' $true @((New-NvLookTask 'workflow' 'wf-1' 'build the docs'), (New-NvLookTask 'agent' 'ag-2' '')))) @($c1)
    & $crash 'crash: only a background command lost is continued' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242' $false @((New-NvLookTask 'shell' 'b1' '')))) @($c1)
    & $crash 'crash: a background command lost mid-turn is continued' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242' $true @((New-NvLookTask 'shell' 'b1' '')))) @($c1)
    & $crash 'crash: a background command and an agent lost is continued' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242' $false @((New-NvLookTask 'shell' 'b1' ''), (New-NvLookTask 'agent' 'ag-2' 'map it')))) @($c1)
    & $crash 'crash: a Korean title' @((New-NvLookCrashRow 1 $hangul)) @((New-NvLookChat 1 $hangul))
    & $crash 'crash: a cut-off 10 minutes old is continued' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242' $false @() '2026-10-19T02:50:01.0000000Z')) @($c1)
    & $crash 'crash: a cut-off 11 minutes old is continued' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242' $false @() $tOld)) @($c1)
    & $crash 'crash: a reload has no cause, and is continued' @((New-NvLookCrashRow 1 'Fix the build' '')) @($c1)
    & $crash 'crash: another cause is continued' @((New-NvLookCrashRow 1 'Fix the build' 'reload')) @($c1)
    & $crash 'crash: the cause in capitals is the same cause' @((New-NvLookCrashRow 1 'Fix the build' 'OOM')) @($c1)
    & $crash 'crash: a limit row is no restart, and is left' @((New-NvLookLimitRow 1)) @($c1)
    & $crash 'crash: no uuid and no time is no key' @((New-NvLookCrashRow 1 'Fix the build' 'oom' '' $false @() '')) @($c1)
    & $crash 'crash: a uuid that would not make a file name is no key' @((New-NvLookCrashRow 1 'Fix the build' 'oom' 'a_b')) @($c1)
    & $crash 'crash: a chat with no id is left' @((New-NvLookRow 1 'No id' 'restart' '2026-10-19T02:57:00.0000000Z' $null 'h1' 'oom' $false @() 4242 'x')) @()
    & $crash 'crash: two of different ages, both continued' @($cr1, (New-NvLookCrashRow 2 'Review the diff' 'oom' 'h4242' $false @() $tOld)) @($c1, $c2)
    & $crash 'crash: two rows of one chat, the second is had' @($cr1, (New-NvLookCrashRow 1 'Fix the build' 'oom' 'h5151')) @($c1)

    # --- the crash continue left to the others --------------------------------------------
    $busy = { param($st) @((New-NvLookJob 'j-busy' 1 $st 'prompt' $i1)) }
    & $crash 'crash: a job queued for the chat' @($cr1) @($c1) ([ordered]@{ queue = (& $busy 'queued') })
    & $crash 'crash: a job running for the chat' @($cr1) @($c1) ([ordered]@{ queue = (& $busy 'running') })
    & $crash 'crash: a job needing input is no hold' @($cr1) @($c1) ([ordered]@{ queue = (& $busy 'needs-input') })
    & $crash 'crash: a job done is no hold' @($cr1) @($c1) ([ordered]@{ queue = (& $busy 'done') })
    & $crash 'crash: a job of another chat is no hold' @($cr1) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-other' 1 'queued' 'prompt' $i2)) })
    & $crash 'crash: the job in capitals is no hold' @($cr1) @($c1) ([ordered]@{ queue = (& $busy 'Queued') })
    & $crash 'crash: answered already: the key''s marker' @($cr1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i1}_h4242.json" '{"answer":"leave","source":"overlay","seq":[]}')) })
    & $crash 'crash: answered already: a .shown mark is no answer' @($cr1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i1}_h4242.shown" '')) })
    & $crash 'crash: answered over 8 days ago is pruned, and the chat continued' @($cr1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i1}_h4242.json" '{"answer":"leave"}' '2026-10-10T00:00:00Z')) })
    & $crash 'crash: continued from another cut-off an hour ago is no hold' @($cr1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i1}_h1111.json" '{"answer":"continue","source":"crash","seq":[3]}' '2026-10-19T02:00:00Z')) })
    & $crash 'crash: the chat set to never is left' @($cr1) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'never' }) })
    & $crash 'crash: the chat set to always is continued as any' @($cr1) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'always' }) })

    # --- the crash continue left to a terminal's claude ----------------------------------------
    $live = { param($n, $s, $p, $rows = @($cr1)) & $crash $n $rows @($c1, $c2) ([ordered]@{ sessions = @($s); procs = @($p) }) }
    & $live 'crash held: a terminal''s claude' (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4100)
    & $live 'crash held: a background session' (New-NvLookSession 4100 1 'bg' 'claude-vscode') (New-NvLookProc 4100)
    & $live 'crash held: a node process' (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4100 'node')
    & $live 'crash held: a panel of VS Code is no hold' (New-NvLookSession 4100 1 'interactive' 'claude-vscode') (New-NvLookProc 4100)
    & $live 'crash held: kind and entrypoint empty are no hold' (New-NvLookSession 4100 1 '' '') (New-NvLookProc 4100)
    & $live 'crash held: only the entrypoint says' (New-NvLookSession 4100 1 '' 'cli') (New-NvLookProc 4100)
    & $live 'crash held: only the kind says' (New-NvLookSession 4100 1 'bg' '') (New-NvLookProc 4100)
    & $live 'crash held: its process is gone' (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4101)
    & $live 'crash held: another program under that pid' (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4100 'chrome')
    & $live 'crash held: a pid another process took 11 s later' (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4100 'claude' '2026-10-19T01:00:11.0000000Z')
    & $live 'crash held: a start 10 s later still counts' (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4100 'claude' '2026-10-19T01:00:10.0000000Z')
    & $live 'crash held: the other chat is the terminal''s, this one continued' (New-NvLookSession 4100 2 'interactive' 'cli') (New-NvLookProc 4100) @($cr1)
    & $live 'crash held: the first held, the second continued' (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4100) @($cr1, $cr2)

    # --- the crash continue that fails ---------------------------------------------------------
    & $crash 'crash fails: no such chat' @($cr1) @()
    & $crash 'crash fails: the chat''s folder is gone' @($cr1) @($c1) ([ordered]@{ mkdirs = @() })
    & $crash 'crash fails: the first continued, the second is not found' @($cr1, $cr2) @($c1)
    & $crash 'crash fails: the first is not found, the second continued' @($cr1, $cr2) @($c2)
    & $crash 'crash fails: both are not found' @($cr1, $cr2) @()
    & $crash 'crash fails: a title with a colon' @((New-NvLookCrashRow 1 'a: b')) @()
    & $crash 'crash: the watcher cannot be asked, the answer is saved all the same' @($cr1) @($c1) ([ordered]@{ watcher = 'throw' })
    & $crash 'crash fails: a Korean title that is not found' @((New-NvLookCrashRow 1 $hangul)) @()

    # --- the auto scan: what it queues --------------------------------------------------------
    & $autoc 'auto: a limit, its reset ahead' @((New-NvLookLimitRow 1)) @($c1)
    & $autoc 'auto: a limit, its reset past, within 30 minutes' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-19T01:30:00.0000000Z' '2026-10-19T02:50:00.0000000Z')) @($c1)
    & $autoc 'auto: a limit, its reset a day on' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-19T02:00:00.0000000Z' '2026-10-20T01:00:00.0000000Z')) @($c1)
    & $autoc 'auto: a 529' @((New-NvLookOverloadedRow 1)) @($c1)
    & $autoc 'auto: a 529 a minute ago' @((New-NvLookOverloadedRow 1 'Fix the build' '2026-10-19T02:59:00.0000000Z')) @($c1)
    & $autoc 'auto: any why but limit is a 529' @((New-NvLookRow 1 'Fix the build' 'server' '2026-10-19T02:50:00.0000000Z' $null 'o-1')) @($c1)
    & $autoc 'auto: the reset on a 529 row is not read' @((New-NvLookRow 1 'Fix the build' 'overloaded' '2026-10-19T02:50:00.0000000Z' '2026-10-19T04:00:00.0000000Z' 'o-1')) @($c1)
    & $autoc 'auto: a chat of a mode and model' @((New-NvLookLimitRow 1)) @((New-NvLookChat 1 'Fix the build' 'plan' 'claude-sonnet-4-5'))
    & $autoc 'auto: a long title is cut in the log and the balloon' @((New-NvLookLimitRow 1 'Refactor the whole authentication module')) @((New-NvLookChat 1 'Refactor the whole authentication module'))
    & $autoc 'auto: a title of 24 characters is whole' @((New-NvLookLimitRow 1 'abcdefghijklmnopqrstuvwx')) @((New-NvLookChat 1 'abcdefghijklmnopqrstuvwx'))
    & $autoc 'auto: a title of 25 characters is cut' @((New-NvLookLimitRow 1 'abcdefghijklmnopqrstuvwxy')) @((New-NvLookChat 1 'abcdefghijklmnopqrstuvwxy'))
    & $autoc 'auto: a Korean title' @((New-NvLookLimitRow 1 $hangul)) @((New-NvLookChat 1 $hangul))
    & $autoc 'auto: two chats, the first one said' @((New-NvLookLimitRow 1), (New-NvLookLimitRow 2 'Review the diff')) @($c1, $c2)
    & $autoc 'auto: three chats, numbered in turn' @((New-NvLookLimitRow 1), (New-NvLookLimitRow 2 'Review the diff'), (New-NvLookOverloadedRow 3 'Rebuild the cache')) @($c1, $c2, $c3)
    & $autoc 'auto: two rows of one chat queue one' @((New-NvLookLimitRow 1), (New-NvLookLimitRow 1 'Fix the build' '2026-10-19T02:05:00.0000000Z' '2026-10-19T04:00:00.0000000Z' 'u-9')) @($c1)
    & $autoc 'auto: the chat and the cut-off by its time, no uuid' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-19T02:00:00.0000000Z' '2026-10-19T04:00:00.0000000Z' 'x')) @($c1)
    & $autoc 'auto: a uuid that would not make a file name is no key' @((New-NvLookRow 1 'Fix the build' 'limit' '2026-10-19T02:00:00.0000000Z' '2026-10-19T04:00:00.0000000Z' 'a_b')) @($c1)
    & $autoc 'auto: no time of the cut-off is no key when it has no uuid' @((New-NvLookRow 1 'Fix the build' 'limit' '' '2026-10-19T04:00:00.0000000Z' '')) @($c1)
    & $autoc 'auto: a restart is never queued here' @((New-NvLookCrashRow 1)) @($c1)

    # --- the auto scan: what the switch and the chat say -----------------------------------------
    $row1 = New-NvLookLimitRow 1
    foreach ($v in @('"ask"', '"off"', 'null', '"maybe"')) {
        & $mk "auto not wanted: autoContinue $v" ([ordered]@{ config = (Get-NvLookConfig '' $v); autoState = $stAuto; files = @($c1); auto = @($row1) })
    }
    & $mk 'auto not wanted: no config' ([ordered]@{ autoState = $stAuto; files = @($c1); auto = @($row1) })
    & $mk 'auto not wanted: nothing wanted writes no since' ([ordered]@{ config = (Get-NvLookConfig '' '"ask"'); files = @($c1); auto = @($row1) })
    & $mk 'auto: on, a chat set to never' ([ordered]@{ config = $cfgAuto; autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'never' }); files = @($c1); auto = @($row1) })
    & $mk 'auto: off, a chat set to always is queued' ([ordered]@{ config = (Get-NvLookConfig '' '"off"'); autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'always' }); files = @($c1); auto = @($row1) })
    & $mk 'auto: ask, a chat set to always is queued' ([ordered]@{ config = (Get-NvLookConfig '' '"ask"'); autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'always' }); files = @($c1); auto = @($row1) })
    & $mk 'auto: off, another chat set to always wants the scan, this one is not queued' ([ordered]@{ config = (Get-NvLookConfig '' '"off"'); autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i2 = 'always' }); files = @($c1, $c2); auto = @($row1, (New-NvLookLimitRow 2 'Review the diff')) })
    & $mk 'auto: a chat set to never beside one that is queued' ([ordered]@{ config = $cfgAuto; autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'never' }); files = @($c1, $c2); auto = @($row1, (New-NvLookLimitRow 2 'Review the diff')) })
    & $mk 'auto: the crash switch on and the auto switch off' ([ordered]@{ config = (Get-NvLookConfig 'true' '"off"'); autoState = $stAuto; files = @($c1); auto = @($row1) })
    & $autoc 'auto: the streak stopped it' @($row1) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false $null @{ $i1 = 2 }) })
    & $autoc 'auto: a streak of one is no stop' @($row1) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false $null @{ $i1 = 1 }) })

    # --- the auto scan: since, age and lateness -------------------------------------------------
    & $autoc 'since: none is written now, the cut-off before it is far' @($row1) @($c1) ([ordered]@{ autoState = $null })
    & $mk 'since: none, the switch on by hand, written now' ([ordered]@{ config = $cfgAuto; files = @($c1); auto = @($row1) })
    & $mk 'since: none, the state has no since' ([ordered]@{ config = $cfgAuto; autoState = (ConvertTo-NvJson ([ordered]@{ v = 1; noticed = $true; told = $false; chats = [ordered]@{}; streak = [ordered]@{} }) -Compress); files = @($c1); auto = @($row1) })
    & $mk 'since: none, a chat set to always, the cut-off before it is far' ([ordered]@{ config = (Get-NvLookConfig '' '"ask"'); autoState = (Get-NvLookAutoState $null $false @{ $i1 = 'always' }); files = @($c1); auto = @($row1) })
    & $autoc 'since: a cut-off just after it is queued' @($row1) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T01:59:59.0000000Z') })
    & $autoc 'since: a cut-off just before it is far' @($row1) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T02:00:01.0000000Z') })
    & $autoc 'since: a since in another zone' @($row1) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T10:30:00.0000000+09:00') })
    $old = [ordered]@{ autoState = (Get-NvLookAutoState '2026-10-17T00:00:00.0000000Z') }
    & $autoc 'far: over 12 hours old' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-18T14:59:00.0000000Z' '2026-10-19T04:00:00.0000000Z')) @($c1) $old
    & $autoc 'far: just under 12 hours old' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-18T15:01:00.0000000Z' '2026-10-19T04:00:00.0000000Z')) @($c1) $old
    & $autoc 'far: a reset over 24 hours after the cut-off' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-19T02:00:00.0000000Z' '2026-10-20T02:01:00.0000000Z')) @($c1)
    & $autoc 'far: no reset recorded on a limit' @((New-NvLookRow 1 'Fix the build' 'limit' '2026-10-19T02:00:00.0000000Z' $null 'u-1')) @($c1)
    & $autoc 'far: no time recorded' @((New-NvLookRow 1 'Fix the build' 'limit' '' '2026-10-19T04:00:00.0000000Z' 'u-1')) @($c1)
    & $autoc 'late: first seen over 30 minutes after its reset' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-19T01:00:00.0000000Z' '2026-10-19T02:29:00.0000000Z')) @($c1)
    & $autoc 'late: first seen just under 30 minutes after its reset' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-19T01:00:00.0000000Z' '2026-10-19T02:31:00.0000000Z')) @($c1)
    & $autoc 'late: a 529 over 30 minutes old' @((New-NvLookOverloadedRow 1 'Fix the build' '2026-10-19T02:29:00.0000000Z')) @($c1)
    & $autoc 'late: a 529 just under 30 minutes old' @((New-NvLookOverloadedRow 1 'Fix the build' '2026-10-19T02:31:00.0000000Z')) @($c1)

    # --- the auto scan: markers and the queue ----------------------------------------------------
    $key1 = "${i1}_u-1"
    & $autoc 'marker present: the cut-off''s own (no queue)' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "$key1.json" '{"at":"2026-10-19T02:30:00Z","answer":"continue","source":"overlay","seq":[],"sessionId":"x","jobId":null}')) })
    & $autoc 'marker present: the reset ask left it as it was' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "$key1.json" '{"at":"2026-10-19T02:30:00Z","answer":"leave","source":"overlay","seq":[]}')) })
    & $autoc 'marker present: a marker caught mid-write still counts' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "$key1.json" '')) })
    & $autoc 'marker present: one that says it failed (no queue)' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "$key1.json" '{"answer":"continue","source":"overlay","seq":[],"error":"the chat could not be read"}')) })
    & $autoc 'marker present: its job failed' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "$key1.json" ('{"answer":"continue","source":"overlay","seq":[7],"sessionId":"' + $i1 + '","jobId":"j-gone"}'))); queue = @((New-NvLookJob 'j-gone' 7 'failed' 'continue' $i1 ([ordered]@{ auto = $true; result = [ordered]@{ reason = 'no go' } }))) })
    & $autoc 'marker present: the same reset under another uuid holds it' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i1}_u-0.json" ('{"answer":"continue","source":"overlay","seq":[],"sessionId":"' + $i1 + '","resetsAt":"2026-10-19T04:00:30.0000000Z"}'))) })
    & $autoc 'marker present: another reset is no hold' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i1}_u-0.json" ('{"answer":"continue","source":"overlay","seq":[],"sessionId":"' + $i1 + '","resetsAt":"2026-10-19T04:02:00.0000000Z"}'))) })
    & $autoc 'marker present: one that errored is no hold for another uuid' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i1}_u-0.json" ('{"answer":"continue","seq":[],"sessionId":"' + $i1 + '","resetsAt":"2026-10-19T04:00:00.0000000Z","error":"x"}'))) })
    & $autoc 'marker present: the ask''s marker of the chat by its key name, no sessionId' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i1}_u-0.json" '{"answer":"continue","seq":[],"resetsAt":"2026-10-19T04:00:00.0000000Z"}')) })
    & $autoc 'marker present: another chat''s marker is no hold' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i2}_u-1.json" '{"answer":"continue","seq":[]}')) })
    & $autoc 'marker present: over 8 days old is pruned, and the chat queued' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "$key1.json" '{"answer":"leave"}' '2026-10-10T00:00:00Z'), (New-NvLookMarker "${i2}_u-1.json" '{"answer":"leave"}' '2026-10-11T02:59:59Z')) })
    & $autoc 'marker present: a marker a hair under 8 days old stays' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "$key1.json" '{"answer":"leave"}' '2026-10-11T03:00:01Z')) })
    & $autoc 'marker present: the pruning takes the other chats'' markers too' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i3}_u-3.json" '{"answer":"leave"}' '2026-10-01T00:00:00Z'), (New-NvLookMarker "${i3}_u-3.shown" '' '2026-10-01T00:00:00Z')) })
    & $autoc 'marker present: the crash''s marker of the chat is no hold on the limit' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "${i1}_h4242.json" ('{"answer":"continue","source":"crash","seq":[3],"sessionId":"' + $i1 + '","resetsAt":null,"why":"restart"}'))) })
    & $autoc 'busy: a job queued for the chat' @($row1) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-busy' 1 'queued' 'prompt' $i1)) })
    & $autoc 'busy: a job running for the chat' @($row1) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-busy' 1 'running' 'prompt' $i1)) })
    & $autoc 'busy: a job needing input is no hold' @($row1) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-busy' 1 'needs-input' 'prompt' $i1)) })
    & $autoc 'busy: a job done is no hold' @($row1) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-busy' 1 'done' 'prompt' $i1)) })
    & $autoc 'busy: a job of another chat is no hold' @($row1) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-busy' 1 'queued' 'prompt' $i2)) })
    & $autoc 'busy: a job of no chat is no hold' @($row1) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-busy' 1 'queued' 'prompt' '')) })
    & $autoc 'busy: the first chat is busy, the second queued' @($row1, (New-NvLookLimitRow 2 'Review the diff')) @($c1, $c2) ([ordered]@{ queue = @((New-NvLookJob 'j-busy' 1 'queued' 'prompt' $i1)) })
    & $autoc 'busy: a queued continue of the chat auto-continue made' @($row1) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-auto' 4 'queued' 'continue' $i1 ([ordered]@{ auto = $true; rule = 'auto'; cutUuid = 'u-1' }))) })

    # --- the auto scan: the order of the queue -------------------------------------------------------
    $due = New-NvLookLimitRow 1 'Fix the build' '2026-10-19T01:30:00.0000000Z' '2026-10-19T02:50:00.0000000Z'
    $qFirst = New-NvLookJob 'j-first' 1 'queued' 'prompt' $i2 ([ordered]@{ first = '2026-10-19T01:05:00.0000000Z' })
    $qCont = New-NvLookJob 'j-cont' 2 'queued' 'continue' $i3 ([ordered]@{ rule = 'continue' })
    $qRest = New-NvLookJob 'j-rest' 3 'queued' 'prompt' $i4 ([ordered]@{ rule = 'restart' })
    $qPlain = New-NvLookJob 'j-plain' 6 'queued' 'prompt' (Get-NvLookId 7)
    & $autoc 'order: behind nothing, a reset past, goes next' @($due) @($c1)
    & $autoc 'order: behind plain prompts only, a reset past, goes first' @($due) @($c1) ([ordered]@{ queue = @($qPlain, (New-NvLookJob 'j-plain2' 7 'queued' 'prompt' (Get-NvLookId 8))) })
    & $autoc 'order: after a job put first' @($due) @($c1) ([ordered]@{ queue = @($qFirst, $qPlain) })
    & $autoc 'order: after a continue' @($due) @($c1) ([ordered]@{ queue = @($qCont, $qPlain) })
    & $autoc 'order: after a restart''s prompt' @($due) @($c1) ([ordered]@{ queue = @($qRest, $qPlain) })
    & $autoc 'order: after all three, ahead of the prompts' @($due) @($c1) ([ordered]@{ queue = @($qPlain, $qRest, $qCont, $qFirst) })
    & $autoc 'order: the continue made last of two is behind the first' @($due) @($c1) ([ordered]@{ queue = @($qCont, (New-NvLookJob 'j-cont2' 5 'queued' 'continue' (Get-NvLookId 9) ([ordered]@{ rule = 'continue' }))) })
    & $autoc 'order: the rule in capitals is no restart' @($due) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-rest' 3 'queued' 'prompt' $i4 ([ordered]@{ rule = 'Restart' })), $qPlain) })
    & $autoc 'order: a first that is empty is no first' @($due) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-first' 1 'queued' 'prompt' $i2 ([ordered]@{ first = $null })), $qPlain) })
    & $autoc 'order: a running job is ahead of it' @($due) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-run' 5 'running' 'prompt' $i2), $qPlain) })
    & $autoc 'order: a running continue, then a queued one' @($due) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-run' 5 'running' 'continue' $i2 ([ordered]@{ rule = 'continue' })), $qCont) })
    & $autoc 'order: a job that is done is not in the queue' @($due) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-done' 5 'done' 'continue' $i2), $qPlain) })
    & $autoc 'order: a job that waits for a time, the reset ahead takes its place' @($row1) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-wait' 5 'queued' 'continue' $i2 ([ordered]@{ rule = 'continue'; notBefore = '2026-10-19T05:00:00.0000000Z' }))) })
    & $autoc 'order: the reset ahead behind a continue that goes at once' @($row1) @($c1) ([ordered]@{ queue = @($qCont) })
    & $autoc 'order: a 529 behind a continue' @((New-NvLookOverloadedRow 1)) @($c1) ([ordered]@{ queue = @($qCont) })
    & $autoc 'order: the same createdAt, by seq' @($due) @($c1) ([ordered]@{ queue = @((New-NvLookJob 'j-c1' 5 'queued' 'continue' $i2 ([ordered]@{ createdAt = '2026-10-19T01:00:00.0000000Z'; rule = 'continue' })), (New-NvLookJob 'j-c0' 4 'queued' 'continue' $i3 ([ordered]@{ createdAt = '2026-10-19T01:00:00.0000000Z'; rule = 'continue' }))) })
    & $autoc 'order: two queued, the first gets in front' @($due, (New-NvLookLimitRow 2 'Review the diff' '2026-10-19T01:30:00.0000000Z' '2026-10-19T02:50:00.0000000Z')) @($c1, $c2) ([ordered]@{ queue = @($qCont, $qPlain) })

    # --- the auto scan: a chat open in a VS Code panel holds the continue ----------------------------------
    $panel = { param($n, $rows, $s = (New-NvLookSession 4100 1), $p = (New-NvLookProc 4100)) & $autoc $n $rows @($c1) ([ordered]@{ sessions = @($s); procs = @($p) }) }
    & $panel 'vscode: a limit, the reset ahead, the hold runs 5 minutes past it' @($row1)
    & $panel 'vscode: a limit, the reset past, the hold has passed' @($due)
    & $panel 'vscode: a limit, the reset 2 minutes ago, the hold runs on' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-19T01:30:00.0000000Z' '2026-10-19T02:58:00.0000000Z'))
    & $panel 'vscode: a 529 seconds ago, the hold runs from the cut-off' @((New-NvLookOverloadedRow 1 'Fix the build' '2026-10-19T02:57:00.0000000Z'))
    & $panel 'vscode: a 529 six minutes ago, the hold has passed' @((New-NvLookOverloadedRow 1 'Fix the build' '2026-10-19T02:54:00.0000000Z'))
    & $panel 'vscode: a reset a day on, Tue in the balloon' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-19T02:00:00.0000000Z' '2026-10-20T01:00:00.0000000Z'))
    & $panel 'vscode: a panel of kind empty holds it too' @($row1) (New-NvLookSession 4100 1 '' 'claude-vscode')
    & $panel 'vscode: the panel''s process is gone, no hold' @($row1) (New-NvLookSession 4100 1) (New-NvLookProc 4101)
    & $panel 'vscode: a panel of another chat, no hold' @($row1) (New-NvLookSession 4100 2) (New-NvLookProc 4100)
    & $panel 'vscode: no entrypoint is the terminal''s, not a panel' @($row1) (New-NvLookSession 4100 1 'interactive' '') (New-NvLookProc 4100)
    & $panel 'terminal: its claude holds the chat, not queued' @($row1) (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4100)
    & $panel 'terminal: a background session holds it' @($row1) (New-NvLookSession 4100 1 'bg' 'claude-vscode') (New-NvLookProc 4100)
    & $panel 'terminal: a 529 of a chat in a terminal' @((New-NvLookOverloadedRow 1)) (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4100)
    & $panel 'terminal: its process gone, the chat is queued' @($row1) (New-NvLookSession 4100 1 'interactive' 'cli') (New-NvLookProc 4101)
    & $autoc 'terminal: the first chat is the terminal''s, the second queued' @($row1, (New-NvLookLimitRow 2 'Review the diff')) @($c1, $c2) ([ordered]@{ sessions = @((New-NvLookSession 4100 1 'interactive' 'cli')); procs = @((New-NvLookProc 4100)) })
    & $autoc 'terminal: a panel and a terminal of the one chat' @($row1) @($c1) ([ordered]@{ sessions = @((New-NvLookSession 4100 1), (New-NvLookSession 4101 1 'interactive' 'cli')); procs = @((New-NvLookProc 4100), (New-NvLookProc 4101)) })

    # --- the auto scan: what it says when it does not queue ----------------------------------------------
    & $autoc 'said: never, once for the cut-off' @($row1) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'never' }) })
    & $autoc 'said: two rows of one chat set to never, each' @($row1, (New-NvLookLimitRow 1 'Fix the build' '2026-10-19T02:05:00.0000000Z' '2026-10-19T04:00:00.0000000Z' 'u-9')) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'never' }) })
    & $autoc 'said: the same cut-off twice, said once' @($row1, $row1) @($c1) ([ordered]@{ autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'never' }) })
    & $autoc 'said: far, with the id short of 8 characters' @((New-NvLookRow 1 'Short' 'limit' '2026-10-18T01:00:00.0000000Z' '2026-10-19T04:00:00.0000000Z' 'u-1' '' $false @() $null 'abc')) @()
    & $autoc 'said: a restart row says nothing' @((New-NvLookCrashRow 1)) @($c1)
    & $autoc 'said: a declined one says nothing' @($row1) @($c1) ([ordered]@{ markers = @((New-NvLookMarker "$key1.json" '{"answer":"leave"}')) })

    # --- the auto scan: the job that cannot be made -----------------------------------------------------------
    & $autoc 'error: no such chat, the marker says so' @($row1) @()
    & $autoc 'error: the folder the chat ran in is gone' @($row1) @($c1) ([ordered]@{ mkdirs = @() })
    & $autoc 'error: the first chat is not found, the second queued' @($row1, (New-NvLookLimitRow 2 'Review the diff')) @($c2)
    & $autoc 'error: the first queued, the second is not found' @($row1, (New-NvLookLimitRow 2 'Review the diff')) @($c1)
    & $autoc 'error: a 529 whose chat is not found' @((New-NvLookOverloadedRow 1)) @()
    & $autoc 'error: nothing queued says nothing in the balloon' @($row1) @()
    & $autoc 'error: a transcript with a sidechain is no chat' @($row1) @((New-NvLookChat 1 'Fix the build')) ([ordered]@{ files = @([ordered]@{ id = $i1; dir = '{G}'; mtime = '2026-10-19T02:00:00Z'; lines = @('{"type":"user","timestamp":"2026-10-19T01:00:00.000Z","cwd":"{D}\\proj","isSidechain":true,"message":{"role":"user","content":"x"}}') }) })
    & $autoc 'racer: another scan made the marker first' @($row1) @($c1) ([ordered]@{ racers = @([ordered]@{ name = "$key1.json"; text = '{"at":"2026-10-19T03:00:00Z","answer":"continue","source":"watcher","seq":[],"sessionId":"x","jobId":"j-theirs"}' }) })
    & $autoc 'racer: it made the first chat''s marker, the second is queued' @($row1, (New-NvLookLimitRow 2 'Review the diff')) @($c1, $c2) ([ordered]@{ racers = @([ordered]@{ name = "$key1.json"; text = '{"answer":"continue","source":"watcher"}' }) })
    & $autoc 'racer: a marker caught mid-write' @($row1) @($c1) ([ordered]@{ racers = @([ordered]@{ name = "$key1.json"; text = '' }) })
    & $autoc 'racer: for another name is no racer' @($row1) @($c1) ([ordered]@{ racers = @([ordered]@{ name = "${i2}_u-2.json"; text = '{}' }) })

    # --- the auto scan: the watcher, the balloon and what it keeps ------------------------------------------------
    & $autoc 'watcher: it cannot be asked, the continue stays queued' @($row1) @($c1) ([ordered]@{ watcher = 'throw' })
    & $mk 'told: the first continue was said before' ([ordered]@{ config = $cfgAuto; autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $true); files = @($c1); auto = @($row1) })
    & $mk 'told: said before, two chats' ([ordered]@{ config = $cfgAuto; autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $true); files = @($c1, $c2); auto = @($row1, (New-NvLookLimitRow 2 'Review the diff')) })
    & $mk 'told: not said, nothing queued, stays not said' ([ordered]@{ config = $cfgAuto; autoState = $stAuto; files = @($c1); auto = @() })
    & $mk 'told: said, nothing queued, stays said' ([ordered]@{ config = $cfgAuto; autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $true); files = @($c1); auto = @() })
    & $mk 'told: the state keeps its chats and streaks when it is said' ([ordered]@{ config = $cfgAuto; autoState = (Get-NvLookAutoState '2026-10-19T00:00:00.0000000Z' $false ([ordered]@{ $i3 = 'always'; $i4 = 'never' }) @{ $i4 = 1 }); files = @($c1); auto = @($row1) })
    & $mk 'told: a state of the old shape is written whole' ([ordered]@{ config = $cfgAuto; autoState = '{"since":"2026-10-19T00:00:00Z","streak":{"x":2},"chats":{}}'; files = @($c1); auto = @($row1) })

    # --- both, and the step with nothing to do -------------------------------------------------------------------------
    & $mk 'both: a crash continued and a limit queued' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c1, $c2); crash = @($cr1); auto = @((New-NvLookLimitRow 2 'Review the diff')) })
    & $mk 'both: a crash continued and a 529 queued, a poke each' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c1, $c2); crash = @($cr1); auto = @((New-NvLookOverloadedRow 2 'Review the diff')) })
    & $mk 'both: the crash continue is first in the queue and the auto behind it' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c1, $c2); crash = @($cr1); auto = @((New-NvLookLimitRow 2 'Review the diff' '2026-10-19T01:30:00.0000000Z' '2026-10-19T02:50:00.0000000Z')) })
    & $mk 'both: the crash off, the auto queued' ([ordered]@{ config = $cfgAuto; autoState = $stAuto; files = @($c1, $c2); crash = @($cr1); auto = @((New-NvLookLimitRow 2 'Review the diff')) })
    & $mk 'both: the crash continued, the auto not wanted' ([ordered]@{ config = $cfgCrash; files = @($c1, $c2); crash = @($cr1); auto = @((New-NvLookLimitRow 2 'Review the diff')) })
    & $mk 'both: the crash fails, the auto queued' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c2); crash = @($cr1); auto = @((New-NvLookLimitRow 2 'Review the diff')) })
    & $mk 'both: the one chat in both lists, the crash continue is its job' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c1); crash = @($cr1); auto = @($row1) })
    & $mk 'both: the watcher cannot be asked for either' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c1, $c2); watcher = 'throw'; crash = @($cr1); auto = @((New-NvLookLimitRow 2 'Review the diff')) })
    & $mk 'empty: no rows, no processes' ([ordered]@{ config = $cfgBoth; autoState = $stAuto })
    & $mk 'empty: no config, no files, no rows' ([ordered]@{})
    & $mk 'empty: args with nothing in them' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; rawArgs = [ordered]@{} })
    & $mk 'empty: args that name no list' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; rawArgs = [ordered]@{ claudeHome = '{D}\claude' } })
    & $mk 'empty: rows that are null' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c1); rawArgs = [ordered]@{ procs = @($null); crash = @($null); auto = @($null) } })
    & $mk 'empty: processes that are null' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c1); rawArgs = [ordered]@{ procs = @($null, (New-NvLookProc 4100)); crash = @($cr1); auto = @() } })
    & $mk 'empty: a registry with files that are no entry' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c1); crash = @($cr1); procs = @((New-NvLookProc 4100)) })
    & $mk 'empty: the queue holds an old job of another chat' ([ordered]@{ config = $cfgBoth; autoState = $stAuto; files = @($c1); queue = @((New-NvLookJob 'j-old' 9 'done' 'prompt' $i2)); crash = @($cr1) })
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    $chatHome = Join-Path $data 'claude'
    $wasHome = $script:ChatClaudeHome
    $wasConfig = $env:CLAUDE_CONFIG_DIR
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone.id) {
            Use-NvClock ([string]$In.now) {
                Set-NvLookFiles $In $data
                $script:ChatIndexStamp = $null
                $script:ChatIndexCache = $null
                $script:ChatClaudeHome = $chatHome
                $env:CLAUDE_CONFIG_DIR = $chatHome
                try {
                    $run = Invoke-NvLookRun $In $data $chatHome
                    $r = $run.Result
                    $o = [ordered]@{}
                    $o['result'] = [ordered]@{ queued = [bool]$r.queued; crash = [int]$r.crash; auto = [int]$r.auto }
                    $o['log'] = @($script:NvLookLog | ForEach-Object { [ordered]@{ text = [string]$_.text; always = [bool]$_.always } })
                    $o['watcher'] = [string[]]@($script:NvLookWake)
                    $o['balloons'] = @(foreach ($e in @($run.Host.Events)) { if ([string]$e.kind -eq 'balloon') { [ordered]@{ text = [string]$e.text; ms = [int]$e.ms } } })
                    $o['autoQueued'] = @($script:NvLookQueued)
                    $o['saved'] = [string[]]@($run.Saved)
                    $st = $script:ChatqAutoPath
                    $o['autoState'] = $(if (Test-Path -LiteralPath $st) {
                            $j = Read-NvJson ($script:NvUtf8.GetString([IO.File]::ReadAllBytes($st)))
                            [ordered]@{ since = $(if ($null -eq $j.since) { $null } else { [string]$j.since }); told = [bool]$j.told }
                        } else { $null })
                    $jobs = [ordered]@{}
                    $prompts = [ordered]@{}
                    foreach ($n in (Get-NvLookFiles $script:ChatqQueueDir $data)) {
                        $p = Join-Path $script:ChatqQueueDir $n
                        if ($n.EndsWith('.json', [StringComparison]::Ordinal)) { $jobs[$n] = Read-NvLookJsonOrText $p $data }
                        else { $prompts[$n] = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($p)) }
                    }
                    $o['jobs'] = $jobs
                    $o['prompts'] = $prompts
                    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
                    $o['jobsLog'] = @(if (Test-Path -LiteralPath $lp) {
                            $parts = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($lp)).Split("`n")
                            foreach ($line in $parts) { if ($line) { Convert-NvLookBack ([regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '')) $data } }
                        })
                    $markers = [ordered]@{}
                    foreach ($n in (Get-NvLookFiles $script:ChatqAutoDir $data)) {
                        $markers[$n] = Read-NvLookJsonOrText (Join-Path $script:ChatqAutoDir $n) $data
                    }
                    $o['markers'] = $markers
                    $o
                }
                finally {
                    $script:ChatClaudeHome = $wasHome
                    $env:CLAUDE_CONFIG_DIR = $wasConfig
                }
            }
        }
    }
}
