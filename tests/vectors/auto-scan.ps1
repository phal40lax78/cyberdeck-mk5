# tests/vectors/auto-scan.ps1: native/vectors/auto-scan.json, the watcher's own
# auto-continue scan (chatq-core's autoscan::watch_scan, read by
# native/crates/chatq-core/tests/auto_scan_vectors.rs): Invoke-ChatqWatchAutoScan
# (src/auto-continue.ps1) - the switch (Test-ChatqAutoWanted), the chats working
# or with a job (Get-ChatqLiveSessions -RegistryOnly, Get-ChatqJobs), the
# transcripts' cut-offs (Get-ChatqCutOffChats, 24 hours back), the checks of
# Get-ChatqAutoState and, for each chat that passes them, New-ChatqAutoJob
# (Invoke-ChatqAutoContinueScan -Source watcher) - and what it says in
# watcher.log (Write-ChatqWatchLog) for each.
#
# An input is one or more passes over a data/ of the case's own, {D} standing
# for it (the drive letter upper case, {d} lower), {G} for the slug of
# {D}\proj, the folder Claude files a chat of that cwd under. In a line of a
# transcript, a queue file, a marker or a racer {D} is written with its
# backslashes doubled, as the JSON holds it. Times are UTC stamps; the clock is
# pinned at input.now, in the zone input.zone ({id: its Windows id,
# utcOffsetMinutes}), where the jobs.log lines' clock times are read.
# - passes: how many times the scan runs over the same folder, the same
#   $W.CutCache and the same said-set (default 1): the lines it says once.
# - config, autoState: the text of data/config.json and data/auto-continue.json,
#   where the case has one. The switch is the config's autoContinue; the chats'
#   always and never, the streaks and `since` are the state's.
# - mkdirs: folders of {D} made first (default proj, the chats' cwd; none, and
#   the chat cannot say where it ran).
# - files: transcripts {id, dir, lines, mtime}, claude/projects/<dir>/<id>.jsonl,
#   lines joined by a line feed with a final one. The cut-off is the last
#   record: New-NvScnChat makes one, a limit or a 529.
# - queue: job files {name, text} left in data/queue; markers: files {name,
#   text, mtime} left in data/auto (the mtime always given: the scan prunes
#   those over 8 days old by it).
# - sessions: registry files {pid, sessionId, kind, entrypoint, status, alive},
#   claude/sessions/<pid>.json; alive false is a process the seam says is gone
#   ($script:ChatqAliveSeam).
# - racers: markers {name, text} another scan makes between this one's read of
#   data/auto and its New-ChatqAutoMarker of that name, so the exclusive create
#   finds the name taken.
#
# The answer is {counts, log, autoState, jobs, jobsLog, markers}:
# - counts: what each pass returned, the number it queued.
# - log: the watcher log lines in the order written, every pass.
# - autoState: data/auto-continue.json after, {since, told}, or null where
#   there is none.
# - jobs: every data/queue/*.json read back, by name, its keys sorted ordinally,
#   a path made {D}, {d} and {G}; jobsLog: jobs.log cut at each line feed, the
#   stamp taken off the front.
# - markers: every file of data/auto after, by name: its JSON read back, keys
#   sorted ordinally, or its text where it is none (a marker caught mid-write);
#   a file the scan pruned is not there.
# A job's own id and seq follow the clock and the queue; the seeded jobs keep
# the ones they were given.

$script:NvScnNow = '2026-10-19T03:00:00.0000000Z'

function Get-NvScnId([int]$N) { '{0:x2}{0:x2}{0:x2}{0:x2}-0b0b-40b0-80b0-0b0b0b0b{0:x4}' -f $N }
function Get-NvScnSecs([string]$Stamp) { [int64][DateTimeOffset]::Parse($Stamp, $script:NvInv).ToUnixTimeSeconds() }
function Get-NvScnMs([string]$Stamp) { [int64][DateTimeOffset]::Parse($Stamp, $script:NvInv).ToUnixTimeMilliseconds() }

function New-NvScnChat([int]$N, [string]$Title = 'Fix the build', [string]$At = '2026-10-19T02:00:00Z', [string]$Resets = '2026-10-19T04:00:00Z', [string]$Mtime = '2026-10-19T02:30:00Z', [switch]$Overloaded) {
    # a transcript: the prompt that titles the chat, a reply that names its model,
    # and last the record the limit (or a 529) left
    $stamp = ([DateTimeOffset]::Parse($At, $script:NvInv).UtcDateTime).ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", $script:NvInv)
    $cut = if ($Overloaded) {
        '{"type":"assistant","uuid":"o-' + $N + '","timestamp":"' + $stamp + '","cwd":"{D}\\proj","isApiErrorMessage":true,"apiErrorStatus":529,"message":{"role":"assistant","content":[{"type":"text","text":"API Error: 529 overloaded"}]}}'
    }
    else {
        '{"type":"assistant","uuid":"u-' + $N + '","timestamp":"' + $stamp + '","cwd":"{D}\\proj","error":"rate_limit","quotaLimits":{"resetsAt":' + (Get-NvScnSecs $Resets) + '},"message":{"role":"assistant","content":[{"type":"text","text":"limit"}]}}'
    }
    [ordered]@{
        id = (Get-NvScnId $N); dir = '{G}'; mtime = $Mtime
        lines = @(
            ('{"type":"user","timestamp":"2026-10-19T01:00:00.000Z","cwd":"{D}\\proj","message":{"role":"user","content":"' + $Title + '"}}'),
            '{"type":"assistant","timestamp":"2026-10-19T01:00:05.000Z","cwd":"{D}\\proj","message":{"model":"claude-opus-4-1","role":"assistant","content":[{"type":"text","text":"ok"}]}}',
            $cut
        )
    }
}

function New-NvScnJob([string]$Id, [int]$Seq, [string]$State, [string]$Kind, [string]$Session, $More) {
    # <Id>.json: a job another process left in the queue, created at 01:<seq>
    $o = [ordered]@{
        id = $Id; seq = $Seq; kind = $Kind; state = $State; provider = 'claude'; sessionId = $Session
        title = "Job $Seq"; createdAt = ('2026-10-19T01:{0:d2}:00.0000000Z' -f $Seq); promptFile = $null; rule = $null; home = $null
    }
    if ($More) { foreach ($k in @($More.Keys)) { $o[$k] = $More[$k] } }
    [ordered]@{ name = "$Id.json"; text = (ConvertTo-NvJson $o -Compress) }
}

function New-NvScnMarker([string]$Name, [string]$Text, [string]$Mtime = '2026-10-19T02:30:00Z') {
    [ordered]@{ name = $Name; text = $Text; mtime = $Mtime }
}

function New-NvScnSession([int]$ProcId, [int]$N, [string]$Status = 'idle', [string]$Kind = 'interactive', [string]$Entry = 'claude-vscode', [bool]$Alive = $true) {
    [ordered]@{ pid = $ProcId; sessionId = (Get-NvScnId $N); kind = $Kind; entrypoint = $Entry; status = $Status; alive = $Alive }
}

function Get-NvScnConfig([string]$Auto = '') {
    # config.json: $Auto is what autoContinue holds, as JSON text; none, no key
    if ($Auto) { return ('{"autoContinue":' + $Auto + '}') }
    return '{}'
}

function Get-NvScnState($Since = '2026-10-19T00:00:00.0000000Z', [bool]$Told = $false, $Chats = $null, $Streak = $null) {
    # auto-continue.json: -Chats {session id: always|never}, -Streak {session id: n}
    $c = [ordered]@{}
    foreach ($k in @(if ($Chats) { $Chats.Keys })) { $c[$k] = [ordered]@{ auto = [string]$Chats[$k]; at = 'x'; title = 't' } }
    $s = [ordered]@{}
    foreach ($k in @(if ($Streak) { $Streak.Keys })) { $s[$k] = [ordered]@{ n = [int]$Streak[$k]; uuid = $null } }
    ConvertTo-NvJson ([ordered]@{ v = 1; since = $Since; noticed = $true; told = $Told; chats = $c; streak = $s }) -Compress
}

function New-NvScnCase([string]$Name, $F) {
    $z = [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 }
    $i = [ordered]@{ zone = $z; now = $script:NvScnNow; passes = $(if ($F.Contains('passes')) { [int]$F['passes'] } else { 1 }) }
    foreach ($k in 'config', 'autoState') { if ($F.Contains($k)) { $i[$k] = $F[$k] } }
    $i['mkdirs'] = $(if ($F.Contains('mkdirs')) { @($F['mkdirs']) } else { @('proj') })
    foreach ($k in 'files', 'queue', 'markers', 'sessions', 'racers') { if ($F.Contains($k)) { $i[$k] = @($F[$k]) } }
    [ordered]@{ name = $Name; input = $i }
}

# --- the fixture ---------------------------------------------------------------

function Expand-NvScnText([string]$S, [string]$Data, [switch]$Json) {
    $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
    $low = $Data.Substring(0, 1).ToLowerInvariant() + $Data.Substring(1)
    $slug = Get-ChatSlug ($up + '\proj')
    if ($Json) { $up = $up.Replace('\', '\\'); $low = $low.Replace('\', '\\') }
    return $S.Replace('{D}', $up).Replace('{d}', $low).Replace('{G}', $slug)
}

function Convert-NvScnBack($S, [string]$Data) {
    # an answer's paths with the case's folder put back as {D}, {d} and {G}
    if ($null -eq $S) { return $null }
    $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
    $low = $Data.Substring(0, 1).ToLowerInvariant() + $Data.Substring(1)
    $slug = Get-ChatSlug ($up + '\proj')
    return ([string]$S).Replace($up, '{D}').Replace($low, '{d}').Replace($slug, '{G}')
}

function ConvertTo-NvScnNorm($V, [string]$Data) {
    # a value read back: paths made {D}, an object's keys sorted ordinally
    if ($null -eq $V) { return $null }
    if ($V -is [string]) { return (Convert-NvScnBack $V $Data) }
    $pairs = $null
    if ($V -is [System.Management.Automation.PSCustomObject]) { $pairs = @($V.PSObject.Properties | ForEach-Object { , @($_.Name, $_.Value) }) }
    elseif ($V -is [System.Collections.IDictionary]) { $pairs = @($V.PSBase.Keys | ForEach-Object { , @([string]$_, $V[$_]) }) }
    if ($null -ne $pairs) {
        $names = [string[]]@($pairs | ForEach-Object { $_[0] })
        [Array]::Sort($names, [StringComparer]::Ordinal)
        $o = [ordered]@{}
        foreach ($n in $names) { $o[$n] = ConvertTo-NvScnNorm (@($pairs | Where-Object { $_[0] -ceq $n })[0][1]) $Data }
        return $o
    }
    if ($V -is [System.Collections.IEnumerable]) { return , @(foreach ($x in $V) { , (ConvertTo-NvScnNorm $x $Data) }) }
    return $V
}

function Set-NvScnFiles($In, [string]$Data) {
    $u8 = $script:NvUtf8
    $chatHome = Join-Path $Data 'claude'
    $null = New-Item -ItemType Directory -Path (Join-Path $chatHome 'projects') -Force
    foreach ($d in @($In.mkdirs)) { $null = New-Item -ItemType Directory -Path (Join-Path $Data ([string]$d)) -Force }
    foreach ($f in @(@{ k = 'config'; n = 'config.json' }, @{ k = 'autoState'; n = 'auto-continue.json' })) {
        if (Get-NvHas $In $f.k) { [IO.File]::WriteAllBytes((Join-Path $Data $f.n), $u8.GetBytes([string]$In.($f.k))) }
    }
    foreach ($f in @(if (Get-NvHas $In 'files') { $In.files })) {
        $dir = Join-Path (Join-Path $chatHome 'projects') (Expand-NvScnText ([string]$f.dir) $Data)
        $null = New-Item -ItemType Directory -Path $dir -Force
        $p = Join-Path $dir "$($f.id).jsonl"
        $text = (@(@($f.lines) | ForEach-Object { Expand-NvScnText ([string]$_) $Data -Json }) -join "`n") + "`n"
        [IO.File]::WriteAllBytes($p, $u8.GetBytes($text))
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
    foreach ($f in @(if (Get-NvHas $In 'queue') { $In.queue })) {
        $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
        [IO.File]::WriteAllBytes((Join-Path $script:ChatqQueueDir ([string]$f.name)), $u8.GetBytes((Expand-NvScnText ([string]$f.text) $Data -Json)))
    }
    foreach ($f in @(if (Get-NvHas $In 'markers') { $In.markers })) {
        $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir -Force
        $p = Join-Path $script:ChatqAutoDir ([string]$f.name)
        [IO.File]::WriteAllBytes($p, $u8.GetBytes((Expand-NvScnText ([string]$f.text) $Data -Json)))
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
    foreach ($s in @(if (Get-NvHas $In 'sessions') { $In.sessions })) {
        $d = Join-Path $chatHome 'sessions'
        $null = New-Item -ItemType Directory -Path $d -Force
        $o = [ordered]@{
            pid = [int]$s.pid; sessionId = [string]$s.sessionId; cwd = (Join-Path $Data 'proj'); status = [string]$s.status
            kind = [string]$s.kind; entrypoint = [string]$s.entrypoint; startedAt = (Get-NvScnMs '2026-10-19T01:00:00.0000000Z')
        }
        [IO.File]::WriteAllBytes((Join-Path $d "$([int]$s.pid).json"), $u8.GetBytes((ConvertTo-NvJson $o -Compress)))
    }
}

# --- the scan, under the seams -------------------------------------------------

function Read-NvScnJsonOrText([string]$Path, [string]$Data) {
    $text = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($Path))
    if (-not $text.Trim()) { return $text }
    try { return (ConvertTo-NvScnNorm (Read-NvJson $text) $Data) }
    catch { return (Convert-NvScnBack $text $Data) }
}

function Get-NvScnFiles([string]$Dir) {
    # a folder's files, sorted ordinally
    $names = [string[]]@(if (Test-Path -LiteralPath $Dir) { Get-ChildItem -LiteralPath $Dir -File -Force | ForEach-Object { $_.Name } })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    return $names
}

# the passes in a function of their own, so that the functions it defines are
# the scan's callees' to find: the watcher log, the marker's exclusive create
# (a racer takes the name first) and the block readers
function Invoke-NvScnRun($In, [string]$Data, [string]$ChatHome) {
    $script:NvScnLog = [System.Collections.Generic.List[string]]::new()
    $script:NvScnRacers = @(if (Get-NvHas $In 'racers') { $In.racers })
    $script:NvScnDead = @(if (Get-NvHas $In 'sessions') { foreach ($s in @($In.sessions)) { if (-not $s.alive) { [int]$s.pid } } })
    $script:NvScnMarkerFn = Get-Command New-ChatqAutoMarker -CommandType Function
    $script:NvScnClaudeBlockFn = Get-Command Get-ChatqClaudeBlock -CommandType Function
    $script:NvScnCodexBlockFn = Get-Command Get-ChatqCodexBlock -CommandType Function
    $script:ChatqAutoCache = $null
    $script:ChatqAutoSaid = @{}
    # Get-ChatqHomeDir ignores CLAUDE_CONFIG_DIR on purpose, so a vector must
    # seam the block readers: Get-ChatqBlocks asks for the lane of a job with
    # no 'home' with no ConfigDir, which would read the real ~/.claude and ~/.codex.
    function Get-ChatqClaudeBlock {
        param([string]$ConfigDir)
        & $script:NvScnClaudeBlockFn -ConfigDir $(if ($ConfigDir) { $ConfigDir } else { $ChatHome })
    }
    function Get-ChatqCodexBlock {
        param([string]$ConfigDir)
        & $script:NvScnCodexBlockFn -ConfigDir $(if ($ConfigDir) { $ConfigDir } else { Join-Path $Data 'codex' })
    }
    function Write-ChatqWatchLog {
        param([string]$Text)
        [void]$script:NvScnLog.Add($Text)
    }
    function New-ChatqAutoMarker {
        param([string]$Key, $Fields)
        foreach ($r in $script:NvScnRacers) {
            $p = Join-Path $script:ChatqAutoDir ([string]$r.name)
            if ([string]$r.name -ceq "$Key.json" -and -not (Test-Path -LiteralPath $p)) {
                $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir -Force
                [IO.File]::WriteAllBytes($p, $script:NvUtf8.GetBytes((Expand-NvScnText ([string]$r.text) $Data -Json)))
            }
        }
        return (& $script:NvScnMarkerFn -Key $Key -Fields $Fields)
    }
    $was = $script:ChatqAliveSeam
    $script:ChatqAliveSeam = { param($Entry) [int]$Entry.Pid -notin $script:NvScnDead }
    $counts = @()
    try {
        $w = @{ CutCache = @{} }
        for ($n = 0; $n -lt [int]$In.passes; $n++) { $counts += , [int](Invoke-ChatqWatchAutoScan $w) }
    }
    finally { $script:ChatqAliveSeam = $was }
    return $counts
}

Register-NvVector -Name 'auto-scan' -About "the watcher's own auto-continue scan, Invoke-ChatqWatchAutoScan (src/auto-continue.ps1): the switch, the chats working or with a job, the transcripts' cut-offs of the last 24 hours, the checks of Get-ChatqAutoState and, for each chat that passes, the marker, the job and the log line of New-ChatqAutoJob with -Source watcher, and the line the watcher log says once for each it did not queue; the input is one or more passes over a data folder, {D}, {d} and {G} standing for it and the slug of its proj folder; the answer the numbers queued, the watcher log lines, auto-continue.json's since and told, the jobs, the jobs.log lines and the data/auto markers. Rust: autoscan::watch_scan" -Cases {
    $i1, $i2, $i3 = (Get-NvScnId 1), (Get-NvScnId 2), (Get-NvScnId 3)
    $c1, $c2, $c3 = (New-NvScnChat 1), (New-NvScnChat 2 'Review the diff'), (New-NvScnChat 3 'Rebuild the cache')
    $hangul = U '\uD55C\uAE00'
    $cfgOn = Get-NvScnConfig '"on"'
    $st = Get-NvScnState
    $key1 = "${i1}_u-1"
    $mk = { param($n, $f) New-NvScnCase $n $f }
    $on = { param($n, $files, $extra = $null)
        $f = [ordered]@{ config = $cfgOn; autoState = $st; files = @($files) }
        if ($extra) { foreach ($k in @($extra.Keys)) { $f[$k] = $extra[$k] } }
        & $mk $n $f
    }

    # --- what it queues ---------------------------------------------------------------------
    & $on 'queued: a limit, its reset ahead' @($c1)
    & $on 'queued: a limit, its reset past, within 30 minutes' @((New-NvScnChat 1 'Fix the build' '2026-10-19T01:30:00Z' '2026-10-19T02:50:00Z'))
    & $on 'queued: a 529' @((New-NvScnChat 1 'Fix the build' '2026-10-19T02:50:00Z' '' -Overloaded))
    & $on 'queued: a 529 a minute ago' @((New-NvScnChat 1 'Fix the build' '2026-10-19T02:59:00Z' '' -Overloaded))
    & $on 'queued: a Korean title' @((New-NvScnChat 1 $hangul))
    & $on 'queued: a long title' @((New-NvScnChat 1 'Refactor the whole authentication module'))
    & $on 'queued: two chats, numbered in turn' @($c1, $c2)
    & $on 'queued: three chats, a 529 among them' @($c1, $c2, (New-NvScnChat 3 'Rebuild the cache' '2026-10-19T02:50:00Z' '' -Overloaded))
    & $on 'queued: an old done job of another chat is no matter' @($c1) ([ordered]@{ queue = @((New-NvScnJob 'j-old' 9 'done' 'prompt' $i2)) })
    & $mk 'queued: always on a chat, the switch ask' ([ordered]@{ config = (Get-NvScnConfig '"ask"'); autoState = (Get-NvScnState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'always' }); files = @($c1, $c2) })
    & $mk 'queued: always on a chat, the switch off' ([ordered]@{ config = (Get-NvScnConfig '"off"'); autoState = (Get-NvScnState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'always' }); files = @($c1, $c2) })
    & $on 'queued: a reset 23 hours on is still queued' @((New-NvScnChat 1 'Fix the build' '2026-10-19T02:00:00Z' '2026-10-20T01:00:00Z'))
    & $on 'said: far, a reset over 24 hours on is a weekly limit' @((New-NvScnChat 1 'Fix the build' '2026-10-19T02:00:00Z' '2026-10-20T03:00:00Z'))
    & $on 'queued: a transcript touched 25 hours ago is not looked at' @((New-NvScnChat 1 'Fix the build' '2026-10-19T02:00:00Z' '2026-10-19T04:00:00Z' '2026-10-18T01:00:00Z'))

    # --- the switch ----------------------------------------------------------------------------
    foreach ($v in @('"ask"', '"off"', 'null', '"maybe"', 'false')) {
        & $mk "not wanted: autoContinue $v" ([ordered]@{ config = (Get-NvScnConfig $v); autoState = $st; files = @($c1) })
    }
    & $mk 'not wanted: no config' ([ordered]@{ autoState = $st; files = @($c1) })
    & $mk 'not wanted: nothing wanted writes no since' ([ordered]@{ config = (Get-NvScnConfig '"ask"'); files = @($c1) })
    & $mk 'wanted: on in capitals' ([ordered]@{ config = (Get-NvScnConfig '" ON "'); autoState = $st; files = @($c1) })
    & $mk 'wanted: no cut-off, no state writes since' ([ordered]@{ config = $cfgOn })
    & $mk 'wanted: no cut-off, the state is kept' ([ordered]@{ config = $cfgOn; autoState = (Get-NvScnState '2026-10-19T00:00:00.0000000Z' $true) })

    # --- what it says when it does not queue -----------------------------------------------------
    $never = Get-NvScnState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'never' }
    & $on 'said: never' @($c1) ([ordered]@{ autoState = $never })
    & $on 'said: never, twice, said once' @($c1) ([ordered]@{ autoState = $never; passes = 2 })
    & $on 'said: never for one chat of two' @($c1, $c2) ([ordered]@{ autoState = $never })
    & $on 'said: a terminal' @($c1) ([ordered]@{ sessions = @((New-NvScnSession 4100 1 'idle' 'interactive' 'cli')) })
    & $on 'said: a terminal, three passes, said once' @($c1) ([ordered]@{ sessions = @((New-NvScnSession 4100 1 'idle' 'interactive' 'cli')); passes = 3 })
    & $on 'said: a background session' @($c1) ([ordered]@{ sessions = @((New-NvScnSession 4100 1 'idle' 'bg' 'claude-vscode')) })
    & $on 'said: a terminal whose process is gone, queued' @($c1) ([ordered]@{ sessions = @((New-NvScnSession 4100 1 'idle' 'interactive' 'cli' $false)) })
    & $on 'said: far, the chat cut off before since' @($c1) ([ordered]@{ autoState = (Get-NvScnState '2026-10-19T02:30:00.0000000Z') })
    & $on 'said: far, twice, said once' @($c1) ([ordered]@{ autoState = (Get-NvScnState '2026-10-19T02:30:00.0000000Z'); passes = 2 })
    & $on 'said: far, over 12 hours old' @((New-NvScnChat 1 'Fix the build' '2026-10-18T13:00:00Z' '2026-10-19T04:00:00Z'))
    & $mk 'said: far, no state yet: the scan writes since, now' ([ordered]@{ config = $cfgOn; files = @($c1) })
    & $on 'said: late, its reset 40 minutes ago' @((New-NvScnChat 1 'Fix the build' '2026-10-19T01:50:00Z' '2026-10-19T02:20:00Z'))
    & $on 'said: late, a 529 40 minutes ago' @((New-NvScnChat 1 'Fix the build' '2026-10-19T02:20:00Z' '' -Overloaded))
    & $on 'said: late, the same twice, said once' @((New-NvScnChat 1 'Fix the build' '2026-10-19T01:50:00Z' '2026-10-19T02:20:00Z')) ([ordered]@{ passes = 2 })
    & $on 'said: stopped, two failures in a row' @($c1) ([ordered]@{ autoState = (Get-NvScnState '2026-10-19T00:00:00.0000000Z' $false $null @{ $i1 = 2 }) })
    & $on 'said: one failure is no stop' @($c1) ([ordered]@{ autoState = (Get-NvScnState '2026-10-19T00:00:00.0000000Z' $false $null @{ $i1 = 1 }) })
    & $on 'said: stopped, but always tries again' @($c1) ([ordered]@{ autoState = (Get-NvScnState '2026-10-19T00:00:00.0000000Z' $false @{ $i1 = 'always' } @{ $i1 = 2 }) })
    & $on 'said: a declined one says nothing' @($c1) ([ordered]@{ markers = @((New-NvScnMarker "$key1.json" '{"answer":"leave"}')) })
    & $on 'said: a continued one says nothing' @($c1) ([ordered]@{ markers = @((New-NvScnMarker "$key1.json" '{"answer":"continue","source":"overlay","seq":[3],"jobId":"j-x"}')) })
    & $on 'said: a marker over 8 days old is pruned, the chat queued' @($c1) ([ordered]@{ markers = @((New-NvScnMarker "$key1.json" '{"answer":"leave"}' '2026-10-10T00:00:00Z')) })
    & $on 'said: never then a terminal for two chats' @($c1, $c2) ([ordered]@{ autoState = $never; sessions = @((New-NvScnSession 4100 2 'idle' 'interactive' 'cli')) })

    # --- the chats working, and those with a job ------------------------------------------------
    & $on 'skip: busy, the chat is not looked at' @($c1) ([ordered]@{ sessions = @((New-NvScnSession 4100 1 'busy')) })
    & $on 'skip: waiting, the chat is not looked at' @($c1) ([ordered]@{ sessions = @((New-NvScnSession 4100 1 'waiting')) })
    & $on 'skip: busy in capitals' @($c1) ([ordered]@{ sessions = @((New-NvScnSession 4100 1 'BUSY')) })
    & $on 'skip: busy but its process is gone, queued' @($c1) ([ordered]@{ sessions = @((New-NvScnSession 4100 1 'busy' 'interactive' 'claude-vscode' $false)) })
    & $on 'skip: the other chat busy, this one queued' @($c1, $c2) ([ordered]@{ sessions = @((New-NvScnSession 4100 2 'busy')) })
    & $on 'skip: idle in a panel, queued with its hold' @($c1) ([ordered]@{ sessions = @((New-NvScnSession 4100 1 'idle')) })
    & $on 'skip: a job queued for the chat' @($c1) ([ordered]@{ queue = @((New-NvScnJob 'j-busy' 1 'queued' 'prompt' $i1)) })
    & $on 'skip: a job running for the chat' @($c1) ([ordered]@{ queue = @((New-NvScnJob 'j-busy' 1 'running' 'prompt' $i1)) })
    & $on 'skip: a job in capitals' @($c1) ([ordered]@{ queue = @((New-NvScnJob 'j-busy' 1 'Queued' 'prompt' $i1)) })
    & $on 'skip: a job needing input is no hold' @($c1) ([ordered]@{ queue = @((New-NvScnJob 'j-busy' 1 'needs-input' 'prompt' $i1)) })
    & $on 'skip: a job done is no hold' @($c1) ([ordered]@{ queue = @((New-NvScnJob 'j-busy' 1 'done' 'prompt' $i1)) })
    & $on 'skip: a job of another chat is no hold' @($c1) ([ordered]@{ queue = @((New-NvScnJob 'j-other' 1 'queued' 'prompt' $i2)) })
    & $on 'skip: its own job queued by the first pass, the second says nothing' @($c1) ([ordered]@{ passes = 2 })

    # --- the job that cannot be made ---------------------------------------------------------------
    & $on 'error: the folder the chat ran in is gone' @($c1) ([ordered]@{ mkdirs = @() })
    & $on 'error: the first chat cannot, the second is queued' @($c1, $c2) ([ordered]@{ mkdirs = @() })
    & $on 'error: a sidechain transcript is no chat' @() ([ordered]@{ files = @([ordered]@{ id = $i1; dir = '{G}'; mtime = '2026-10-19T02:30:00Z'; lines = @('{"type":"user","timestamp":"2026-10-19T01:00:00.000Z","cwd":"{D}\\proj","isSidechain":true,"message":{"role":"user","content":"x"}}') }) })

    # --- another scan at the same time ----------------------------------------------------------------
    & $on 'racer: another scan made the marker first' @($c1) ([ordered]@{ racers = @([ordered]@{ name = "$key1.json"; text = '{"at":"2026-10-19T03:00:00Z","answer":"continue","source":"overlay","seq":[],"sessionId":"x","jobId":"j-theirs"}' }) })
    & $on 'racer: it made the first chat''s marker, the second is queued' @($c1, $c2) ([ordered]@{ racers = @([ordered]@{ name = "$key1.json"; text = '{"answer":"continue","source":"overlay"}' }) })
    & $on 'racer: a marker caught mid-write' @($c1) ([ordered]@{ racers = @([ordered]@{ name = "$key1.json"; text = '' }) })
    & $on 'racer: for another name is no racer' @($c1) ([ordered]@{ racers = @([ordered]@{ name = "${i2}_u-2.json"; text = '{}' }) })

    # --- the state it keeps ---------------------------------------------------------------------------------
    & $mk 'state: said before, kept' ([ordered]@{ config = $cfgOn; autoState = (Get-NvScnState '2026-10-19T00:00:00.0000000Z' $true); files = @($c1) })
    & $mk 'state: chats and streaks kept' ([ordered]@{ config = $cfgOn; autoState = (Get-NvScnState '2026-10-19T00:00:00.0000000Z' $false ([ordered]@{ $i3 = 'always' }) @{ $i3 = 1 }); files = @($c1) })
    & $mk 'state: an old shape without since gets it' ([ordered]@{ config = $cfgOn; autoState = '{"streak":{"x":2},"chats":{}}'; files = @($c1) })
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    $chatHome = Join-Path $data 'claude'
    $wasHome = $script:ChatClaudeHome
    $wasConfig = $env:CLAUDE_CONFIG_DIR
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone.id) {
            Use-NvClock ([string]$In.now) {
                Set-NvScnFiles $In $data
                $script:ChatIndexStamp = $null
                $script:ChatIndexCache = $null
                $script:ChatClaudeHome = $chatHome
                $env:CLAUDE_CONFIG_DIR = $chatHome
                try {
                    $counts = Invoke-NvScnRun $In $data $chatHome
                    $o = [ordered]@{}
                    $o['counts'] = [int[]]@($counts)
                    $o['log'] = [string[]]@($script:NvScnLog | ForEach-Object { Convert-NvScnBack $_ $data })
                    $st = $script:ChatqAutoPath
                    $o['autoState'] = $(if (Test-Path -LiteralPath $st) {
                            $j = Read-NvJson ($script:NvUtf8.GetString([IO.File]::ReadAllBytes($st)))
                            [ordered]@{ since = $(if ($null -eq $j.since) { $null } else { [string]$j.since }); told = [bool]$j.told }
                        } else { $null })
                    $jobs = [ordered]@{}
                    foreach ($n in (Get-NvScnFiles $script:ChatqQueueDir)) {
                        if ($n.EndsWith('.json', [StringComparison]::Ordinal)) { $jobs[$n] = Read-NvScnJsonOrText (Join-Path $script:ChatqQueueDir $n) $data }
                    }
                    $o['jobs'] = $jobs
                    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
                    $o['jobsLog'] = @(if (Test-Path -LiteralPath $lp) {
                            $parts = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($lp)).Split("`n")
                            foreach ($line in $parts) { if ($line) { Convert-NvScnBack ([regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '')) $data } }
                        })
                    $markers = [ordered]@{}
                    foreach ($n in (Get-NvScnFiles $script:ChatqAutoDir)) {
                        $markers[$n] = Read-NvScnJsonOrText (Join-Path $script:ChatqAutoDir $n) $data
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
