# tests/vectors/overlay-autochip.ps1: native/vectors/overlay-autochip.json,
# the auto-chip step the Rust host would run itself (native/overlay/collect/
# src/host/act.rs, job; the chip's answer on a row's don't-continue and continue
# chips): the act-step's `auto-chip` op (Invoke-ChatOverlayActStep in
# src/overlay-host.ps1, through Invoke-ChatOverlayPanelVerb) as the host sends
# it its args, which acts the chip through Invoke-ChatOverlayAutoChip
# (src/auto-continue.ps1): don't continue takes the continue auto-continue
# queued away (Find-ChatqJob -Exact, Get-ChatqAutoJobs, Get-ChatqAutoWhen,
# Remove-ChatqJob), continue queues one (Invoke-ChatqContinueChats,
# Request-ChatqWatcher), and the tray says what was done, its title cut by
# Format-ChatqAutoTitle. The runner is native/overlay/collect/tests/autochip.rs.
#
# An input is one call, in a data/ of the case's own, {D} standing for it (the
# drive letter upper case, {d} lower), {G} for the slug of {D}\proj, the folder
# Claude files a chat of that cwd under. In a line of a transcript, a queue
# file, a marker or the args {D} is written with its backslashes doubled, as the
# JSON holds it. Times are UTC stamps; the clock is pinned at input.now, in the
# zone input.zone ({id: its Windows id, utcOffsetMinutes}), where the jobs.log
# lines' and the new job's clock times are read.
# - mkdirs: folders of {D} made first (default proj, the chats' cwd; none, and
#   a chat cannot say where it ran).
# - files: transcripts {id, dir, lines, mtime}, claude/projects/<dir>/<id>.jsonl,
#   lines joined by a line feed with a final one; a chat with none is not found.
# - queue: files {name, text} left in data/queue: the job files (<id>.json) and
#   the prompts they name; markers: files {name, text, mtime} left in data/auto
#   (<session id>_<cut uuid>.json, which Get-ChatqAutoWhen reads the why of).
# - hold: the name of a queue file the host holds open while the step runs,
#   read-shared and not delete-shared (an open without FileShare.Delete): the
#   job file is read, never removed - the runner opens it the same way, and lets
#   it go as the step answers.
# - watcher: ok (default) or throw, what Request-ChatqWatcher does; no process
#   is started either way.
# - args: {verb, row, claudeHome}, as act::job sends them: verb is "auto-chip
#   <row key> dont|continue", row the panel's row {key, sessionId, kind, title,
#   path, cwd, auto: {state, at, tag, jobId} or null}, claudeHome the case's
#   {D}\claude, which the stub host state's Ctx.ClaudeHome and
#   CLAUDE_CONFIG_DIR are as well. A row the panel has no more is the host's own
#   (`auto-chip: <act>, for a row the panel has no more`), not a case here.
#
# The answer is {answer, log, watcher, queue, jobs, prompts, jobsLog, markers}:
# - answer: the step's {done, say, request}: done whether the chip was acted on
#   (true for every row), say the host's events {kind, title, text, ms, icon,
#   click, keys} - the one balloon the chip says - and request null.
# - log: the overlay log lines in the order written {text, always}, every one
#   (the host keeps a line that is not always once in 5 minutes; here none is
#   held back).
# - watcher: Request-ChatqWatcher's calls, the wake of each (poke).
# - queue: every name in data/queue after, files and folders, sorted ordinally;
#   jobs: the .json files read back, by name, their keys sorted ordinally, a path
#   made {D}, {d} and {G}; prompts: the other files, by name, their text as the
#   file holds it; jobsLog: jobs.log cut at each line feed, the stamp taken off
#   the front.
# - markers: every file of data/auto after, by name: its JSON read back, keys
#   sorted ordinally, or its text where it is none. Don't continue keeps the
#   marker; continue makes none.
# A new job's own id and seq follow the clock and the queue; the seeded jobs keep
# the ones they were given.

$script:NvChipNow = '2026-10-19T03:00:00.0000000Z'

function Get-NvChipId([int]$N) { '{0:x2}{0:x2}{0:x2}{0:x2}-0b0b-40b0-80b0-0b0b0b0b{0:x4}' -f $N }
function Get-NvChipJobId([int]$N) { '20261019-1100{0:d2}-ab{0:d2}' -f $N }

function New-NvChipChat([int]$N, [string]$Title = 'Fix the build') {
    # a transcript: the prompt that titles the chat and a reply that names its model
    [ordered]@{
        id = (Get-NvChipId $N); dir = '{G}'; mtime = '2026-10-19T02:00:00Z'
        lines = @(
            ('{"type":"user","timestamp":"2026-10-19T01:00:00.000Z","cwd":"{D}\\proj","message":{"role":"user","content":"' + $Title + '"}}'),
            ('{"type":"assistant","timestamp":"2026-10-19T01:00:05.000Z","cwd":"{D}\\proj","message":{"model":"claude-opus-4-1","role":"assistant","content":[{"type":"text","text":"ok"}]}}')
        )
    }
}

function New-NvChipRow([string]$Sid, [string]$Title = 'Fix the build', $JobId = $null, [switch]$NoAuto, [string]$Path = '') {
    # a row of the panel, as the host finds it for the chip's key
    if (-not $PSBoundParameters.ContainsKey('Path')) { $Path = '{D}\claude\projects\{G}\' + $Sid + '.jsonl' }
    $auto = $null
    if (-not $NoAuto) { $auto = [ordered]@{ state = 'armed'; at = '13:00'; tag = ''; jobId = $JobId } }
    [ordered]@{ key = "s:$Sid"; sessionId = $Sid; kind = 'session'; title = $Title; path = $Path; cwd = '{D}\proj'; auto = $auto }
}

function New-NvChipJob([int]$N, [string]$State = 'queued', [string]$Sid = '', [string]$Title = 'Fix the build', [bool]$Auto = $true, [switch]$NoCut, [string]$Id = '') {
    # <Id>.json and the prompt it names: a job another process left in the
    # queue, created at 01:<N>; an auto job is one auto-continue queued
    if (-not $Id) { $Id = Get-NvChipJobId $N }
    if (-not $Sid) { $Sid = Get-NvChipId $N }
    $o = [ordered]@{
        id = $Id; seq = $N; kind = 'continue'; state = $State; provider = 'claude'; sessionId = $Sid
        title = $Title; createdAt = ('2026-10-19T01:{0:d2}:00.0000000Z' -f $N); promptFile = "$Id.md"
        rule = $(if ($Auto) { 'auto' } else { 'continue' }); home = $null
    }
    if ($Auto) {
        $o['auto'] = $true
        $o['cutUuid'] = $(if ($NoCut) { $null } else { "u-$N" })
    }
    [ordered]@{ name = "$Id.json"; text = (ConvertTo-NvJson $o -Compress) }
    [ordered]@{ name = "$Id.md"; text = 'Continue from where you left off.' }
}

function New-NvChipMarker([string]$Sid, [string]$Cut, [string]$Why = 'limit', $JobId = $null) {
    # <Sid>_<Cut>.json: the cut-off's marker, as New-ChatqAutoJob makes it
    $o = [ordered]@{
        at = '2026-10-19T02:01:00.0000000Z'; answer = 'continue'; source = 'overlay'; seq = @(); sessionId = $Sid; cutUuid = $Cut
        cutAt = '2026-10-19T02:00:00.0000000Z'; resetsAt = $(if ($Why -eq 'limit') { '2026-10-19T04:00:00.0000000Z' } else { $null })
        jobId = $JobId; why = $Why
    }
    [ordered]@{ name = "${Sid}_$Cut.json"; text = (ConvertTo-NvJson $o -Compress); mtime = '2026-10-19T02:30:00Z' }
}

function New-NvChipCase([string]$Name, [string]$Act, $Row, $F = $null) {
    if (-not $F) { $F = [ordered]@{} }
    $z = [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 }
    $i = [ordered]@{ zone = $z; now = $script:NvChipNow }
    $dirs = @('proj')
    if ($F.Contains('mkdirs')) { $dirs = @($F['mkdirs']) }
    $i['mkdirs'] = $dirs
    foreach ($k in 'files', 'queue', 'markers') { if ($F.Contains($k)) { $i[$k] = @($F[$k]) } }
    foreach ($k in 'hold', 'watcher') { if ($F.Contains($k)) { $i[$k] = $F[$k] } }
    $i['args'] = [ordered]@{ verb = "auto-chip $($Row.key) $Act"; row = $Row; claudeHome = '{D}\claude' }
    [ordered]@{ name = $Name; input = $i }
}

# --- the fixture ---------------------------------------------------------------

function Expand-NvChipText([string]$S, [string]$Data, [switch]$Json) {
    $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
    $low = $Data.Substring(0, 1).ToLowerInvariant() + $Data.Substring(1)
    $slug = Get-ChatSlug ($up + '\proj')
    if ($Json) { $up = $up.Replace('\', '\\'); $low = $low.Replace('\', '\\') }
    return $S.Replace('{D}', $up).Replace('{d}', $low).Replace('{G}', $slug)
}

function Convert-NvChipBack($S, [string]$Data) {
    # an answer's paths with the case's folder put back as {D}, {d} and {G}
    if ($null -eq $S) { return $null }
    $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
    $low = $Data.Substring(0, 1).ToLowerInvariant() + $Data.Substring(1)
    $slug = Get-ChatSlug ($up + '\proj')
    return ([string]$S).Replace($up, '{D}').Replace($low, '{d}').Replace($slug, '{G}')
}

function ConvertTo-NvChipNorm($V, [string]$Data) {
    # a value read back: paths made {D}, an object's keys sorted ordinally
    if ($null -eq $V) { return $null }
    if ($V -is [string]) { return (Convert-NvChipBack $V $Data) }
    $pairs = $null
    if ($V -is [System.Management.Automation.PSCustomObject]) { $pairs = @($V.PSObject.Properties | ForEach-Object { , @($_.Name, $_.Value) }) }
    elseif ($V -is [System.Collections.IDictionary]) { $pairs = @($V.PSBase.Keys | ForEach-Object { , @([string]$_, $V[$_]) }) }
    if ($null -ne $pairs) {
        $names = [string[]]@($pairs | ForEach-Object { $_[0] })
        [Array]::Sort($names, [StringComparer]::Ordinal)
        $o = [ordered]@{}
        foreach ($n in $names) { $o[$n] = ConvertTo-NvChipNorm (@($pairs | Where-Object { $_[0] -ceq $n })[0][1]) $Data }
        return $o
    }
    if ($V -is [System.Collections.IEnumerable]) { return , @(foreach ($x in $V) { , (ConvertTo-NvChipNorm $x $Data) }) }
    return $V
}

function Set-NvChipFiles($In, [string]$Data) {
    $u8 = $script:NvUtf8
    $chatHome = Join-Path $Data 'claude'
    $null = New-Item -ItemType Directory -Path (Join-Path $chatHome 'projects') -Force
    foreach ($d in @($In.mkdirs)) { $null = New-Item -ItemType Directory -Path (Join-Path $Data ([string]$d)) -Force }
    foreach ($f in @(if (Get-NvHas $In 'files') { $In.files })) {
        $dir = Join-Path (Join-Path $chatHome 'projects') (Expand-NvChipText ([string]$f.dir) $Data)
        $null = New-Item -ItemType Directory -Path $dir -Force
        $p = Join-Path $dir "$($f.id).jsonl"
        $text = (@(@($f.lines) | ForEach-Object { Expand-NvChipText ([string]$_) $Data -Json }) -join "`n") + "`n"
        [IO.File]::WriteAllBytes($p, $u8.GetBytes($text))
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
    foreach ($f in @(if (Get-NvHas $In 'queue') { $In.queue })) {
        $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
        [IO.File]::WriteAllBytes((Join-Path $script:ChatqQueueDir ([string]$f.name)), $u8.GetBytes((Expand-NvChipText ([string]$f.text) $Data -Json)))
    }
    foreach ($f in @(if (Get-NvHas $In 'markers') { $In.markers })) {
        $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir -Force
        $p = Join-Path $script:ChatqAutoDir ([string]$f.name)
        [IO.File]::WriteAllBytes($p, $u8.GetBytes((Expand-NvChipText ([string]$f.text) $Data -Json)))
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
}

# --- the step, under the seams -------------------------------------------------

function Read-NvChipJsonOrText([string]$Path, [string]$Data) {
    $text = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($Path))
    if (-not $text.Trim()) { return $text }
    try { return (ConvertTo-NvChipNorm (Read-NvJson $text) $Data) }
    catch { return (Convert-NvChipBack $text $Data) }
}

function Get-NvChipNames([string]$Dir, [switch]$Files) {
    # a folder's names, sorted ordinally: its files, or with folders too
    $names = [string[]]@(if (Test-Path -LiteralPath $Dir) { Get-ChildItem -LiteralPath $Dir -Force -File:$Files | ForEach-Object { $_.Name } })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    return $names
}

# the step in a function of its own, so that the functions it defines are the
# tool's callees' to find: the overlay log and the watcher request. The
# held file is let go as the step answers.
function Invoke-NvChipRun($In, [string]$Data, [string]$ChatHome) {
    $script:NvChipLog = [System.Collections.Generic.List[object]]::new()
    $script:NvChipWake = [System.Collections.Generic.List[string]]::new()
    $script:NvChipThrows = (Get-NvHas $In 'watcher') -and [string]$In.watcher -eq 'throw'
    function Write-ChatOverlayLog {
        param([string]$Text, [switch]$Always)
        [void]$script:NvChipLog.Add([ordered]@{ text = $Text; always = [bool]$Always })
    }
    function Request-ChatqWatcher {
        param([string]$Wake = 'poke')
        [void]$script:NvChipWake.Add($Wake)
        if ($script:NvChipThrows) { throw 'boom' }
        return [pscustomobject]@{ Alive = $true; Spawned = $false; Respawned = $false; At = (Get-Date) }
    }
    $A = Read-NvJson (Expand-NvChipText (ConvertTo-NvJson $In.args -Compress) $Data -Json)
    $held = $null
    try {
        if (Get-NvHas $In 'hold') {
            $held = [IO.File]::Open((Join-Path $script:ChatqQueueDir ([string]$In.hold)), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
        }
        $r = Invoke-ChatOverlayActStep 'auto-chip' $A
    }
    finally { if ($held) { $held.Dispose() } }
    return $r
}

Register-NvVector -Name 'overlay-autochip' -About "the auto-chip step the Rust host would run itself (native/overlay/collect/src/host/act.rs): Invoke-ChatOverlayActStep's auto-chip op, so Invoke-ChatOverlayAutoChip - don't continue (Find-ChatqJob -Exact, Get-ChatqAutoJobs, Get-ChatqAutoWhen, Remove-ChatqJob) and continue (Invoke-ChatqContinueChats, Request-ChatqWatcher), each said in a balloon with Format-ChatqAutoTitle's title - as the step's {done, say, request}, the overlay log lines, the watcher's calls, and the jobs, prompts, jobs.log lines and data/auto markers they leave; the input is one call over a data folder, {D}, {d} and {G} standing for it and the slug of its proj folder" -Cases {
    $s1, $s2, $s3 = (Get-NvChipId 1), (Get-NvChipId 2), (Get-NvChipId 3)
    $j1, $j2, $j3 = (Get-NvChipJobId 1), (Get-NvChipJobId 2), (Get-NvChipJobId 3)
    $c1 = New-NvChipChat 1
    $mk = { param($n, $a, $row, $f) New-NvChipCase $n $a $row $f }
    $long = 'A very long chat title that needs cutting'
    $hangul = (U '\uD55C') * 30
    $emoji = U '\uD83D\uDE00'
    $r1 = New-NvChipRow $s1 'Fix the build' $j1

    # --- don't continue: the job, by its id or by the chat -----------------------------
    & $mk 'dont: by the row''s job id' 'dont' $r1 ([ordered]@{ queue = @(New-NvChipJob 1); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) })
    & $mk 'dont: by job id, a 529 has no reset' 'dont' $r1 ([ordered]@{ queue = @(New-NvChipJob 1); markers = @(New-NvChipMarker $s1 'u-1' 'overloaded' $j1) })
    & $mk 'dont: by job id, no marker left' 'dont' $r1 ([ordered]@{ queue = @(New-NvChipJob 1) })
    & $mk 'dont: by job id, a job with no cut uuid' 'dont' $r1 ([ordered]@{ queue = @(New-NvChipJob 1 -NoCut); markers = @(New-NvChipMarker $s1 'u-1' 'overloaded' $j1) })
    & $mk 'dont: by job id in another case' 'dont' (New-NvChipRow $s1 'Fix the build' $j1.ToUpperInvariant()) ([ordered]@{ queue = @(New-NvChipJob 1); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) })
    & $mk 'dont: by job id, a job done already is removed too' 'dont' $r1 ([ordered]@{ queue = @(New-NvChipJob 1 'done'); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) })
    & $mk 'dont: by session, a row with no auto' 'dont' (New-NvChipRow $s1 -NoAuto) ([ordered]@{ queue = @(New-NvChipJob 1); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) })
    & $mk 'dont: by session, the row names no job' 'dont' (New-NvChipRow $s1) ([ordered]@{ queue = @(New-NvChipJob 1); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) })
    & $mk 'dont: by session, the row''s job id is empty' 'dont' (New-NvChipRow $s1 'Fix the build' '') ([ordered]@{ queue = @(New-NvChipJob 1); markers = @(New-NvChipMarker $s1 'u-1' 'overloaded' $j1) })
    # the first of the chat's queued auto jobs by the queue's order (oldest first),
    # not by name: seq 4's file sorts before seq 3's; the plain job of the chat and
    # the other chat's auto job are not taken
    & $mk 'dont: by session, the oldest of two auto jobs of the chat' 'dont' (New-NvChipRow $s1) ([ordered]@{
            queue = @(New-NvChipJob 1 -Sid $s2; New-NvChipJob 2 -Sid $s1 -Auto $false; New-NvChipJob 3 -Sid $s1; New-NvChipJob 4 -Sid $s1 -Id '20261019-100004-ab04')
            markers = @((New-NvChipMarker $s1 'u-3' 'overloaded' $j3), (New-NvChipMarker $s1 'u-4' 'limit' '20261019-100004-ab04'))
        })
    & $mk 'dont: the job id is gone, the chat''s own auto job is taken' 'dont' (New-NvChipRow $s1 'Fix the build' '20261019-110099-zz99') ([ordered]@{ queue = @(New-NvChipJob 2 -Sid $s1); markers = @(New-NvChipMarker $s1 'u-2' 'limit' $j2) })

    # --- don't continue: nothing to take, or not to be taken -----------------------------
    & $mk 'dont: gone already, no job at all' 'dont' $r1 ([ordered]@{ markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) })
    & $mk 'dont: gone already, no queue folder and no job id' 'dont' (New-NvChipRow $s1 -NoAuto)
    & $mk 'dont: gone already, a plain job of the chat and the auto job of another' 'dont' (New-NvChipRow $s1) ([ordered]@{ queue = @(New-NvChipJob 1 -Sid $s1 -Auto $false; New-NvChipJob 2) })
    & $mk 'dont: gone already, the chat''s auto job is running' 'dont' (New-NvChipRow $s1) ([ordered]@{ queue = @(New-NvChipJob 1 'running') })
    & $mk 'dont: running, by job id' 'dont' $r1 ([ordered]@{ queue = @(New-NvChipJob 1 'running'); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) })
    & $mk 'dont: its file is in use' 'dont' $r1 ([ordered]@{ queue = @(New-NvChipJob 1); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1); hold = "$j1.json" })
    $twin = @(New-NvChipJob 1)
    & $mk 'dont: an id in two job files is not removed' 'dont' $r1 ([ordered]@{ queue = @($twin[0], $twin[1], [ordered]@{ name = "$j1-copy.json"; text = $twin[0].text }); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) })

    # --- the title Format-ChatqAutoTitle cuts at 24 -----------------------------------------
    $qt = [ordered]@{ queue = @(New-NvChipJob 1); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) }
    & $mk 'title: 24 characters are whole' 'dont' (New-NvChipRow $s1 '123456789012345678901234' $j1) $qt
    & $mk 'title: 25 characters are cut to 23 and an ellipsis' 'dont' (New-NvChipRow $s1 '1234567890123456789012345' $j1) $qt
    & $mk 'title: a long title is cut' 'dont' (New-NvChipRow $s1 $long $j1) $qt
    & $mk 'title: the cut falls inside an emoji, which goes' 'dont' (New-NvChipRow $s1 (('a' * 22) + $emoji + 'bc') $j1) $qt
    & $mk 'title: the cut follows an emoji, which stays' 'dont' (New-NvChipRow $s1 (('a' * 21) + $emoji + 'bcd') $j1) $qt
    & $mk 'title: the cut leaves a space, which stays' 'dont' (New-NvChipRow $s1 (('a' * 22) + ' bcd') $j1) $qt
    & $mk 'title: a Korean title is cut by UTF-16 units' 'dont' (New-NvChipRow $s1 $hangul $j1) $qt
    & $mk 'title: a title with no text' 'dont' (New-NvChipRow $s1 '' $j1) $qt

    # --- a session id shorter than 8 -------------------------------------------------------
    $sh = 'abc'
    & $mk 'dont: a session id under 8 characters' 'dont' (New-NvChipRow $sh 'Fix the build' $j1) ([ordered]@{ queue = @(New-NvChipJob 1 -Sid $sh); markers = @(New-NvChipMarker $sh 'u-1' 'limit' $j1) })
    & $mk 'continue: a session id under 8 characters' 'continue' (New-NvChipRow $sh) ([ordered]@{})

    # --- continue: queued ------------------------------------------------------------------
    & $mk 'continue: queued' 'continue' $r1 ([ordered]@{ files = @($c1) })
    & $mk 'continue: queued behind other jobs, numbered after them' 'continue' $r1 ([ordered]@{ files = @($c1); queue = @(New-NvChipJob 3 -Sid $s2 -Auto $false; New-NvChipJob 7 'done' -Sid $s3 -Auto $false) })
    & $mk 'continue: queued, the watcher request fails' 'continue' $r1 ([ordered]@{ files = @($c1); watcher = 'throw' })
    & $mk 'continue: queued, the row''s title is cut in what is said' 'continue' (New-NvChipRow $s1 $long $j1) ([ordered]@{ files = @($c1) })
    & $mk 'continue: queued, the chat found by its folder when the row has no path' 'continue' (New-NvChipRow $s1 'Fix the build' $j1 -Path '') ([ordered]@{ files = @($c1) })
    & $mk 'continue: queued, a job done does not count' 'continue' $r1 ([ordered]@{ files = @($c1); queue = @(New-NvChipJob 1 'done') })
    & $mk 'continue: queued, a job of another chat does not count' 'continue' $r1 ([ordered]@{ files = @($c1); queue = @(New-NvChipJob 2) })

    # --- continue: had ---------------------------------------------------------------------
    & $mk 'continue: had, the chat''s auto job is queued' 'continue' $r1 ([ordered]@{ files = @($c1); queue = @(New-NvChipJob 1); markers = @(New-NvChipMarker $s1 'u-1' 'limit' $j1) })
    & $mk 'continue: had, a job of the chat is running' 'continue' $r1 ([ordered]@{ files = @($c1); queue = @(New-NvChipJob 1 'running' -Auto $false) })
    & $mk 'continue: had, with the title cut' 'continue' (New-NvChipRow $s1 $long $j1) ([ordered]@{ files = @($c1); queue = @(New-NvChipJob 1 -Auto $false) })

    # --- continue: not found, refused -------------------------------------------------------
    & $mk 'continue: not found, the chat has no transcript' 'continue' $r1 ([ordered]@{})
    & $mk 'continue: not found, with the title cut' 'continue' (New-NvChipRow $s1 $long $j1) ([ordered]@{})
    & $mk 'continue: refused, the chat''s folder is gone' 'continue' $r1 ([ordered]@{ files = @($c1); mkdirs = @() })
    & $mk 'continue: refused, a title with a colon in it' 'continue' (New-NvChipRow $s1 'Fix: the build' $j1) ([ordered]@{ files = @($c1); mkdirs = @() })
    & $mk 'continue: refused, a title that ends in a not found' 'continue' (New-NvChipRow $s1 'Fix: not found' $j1) ([ordered]@{ files = @($c1); mkdirs = @() })
}  -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    $chatHome = Join-Path $data 'claude'
    $wasHome = $script:ChatClaudeHome
    $wasConfig = $env:CLAUDE_CONFIG_DIR
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone.id) {
            Use-NvClock ([string]$In.now) {
                Set-NvChipFiles $In $data
                $script:ChatIndexStamp = $null
                $script:ChatIndexCache = $null
                $script:ChatClaudeHome = $chatHome
                $env:CLAUDE_CONFIG_DIR = $chatHome
                try {
                    $r = Invoke-NvChipRun $In $data $chatHome
                    $o = [ordered]@{}
                    $o['answer'] = [ordered]@{
                        done = [bool]$r.done
                        say = @(foreach ($e in @($r.say)) { $e })
                        request = $r.request
                    }
                    $o['log'] = @($script:NvChipLog | ForEach-Object { [ordered]@{ text = [string]$_.text; always = [bool]$_.always } })
                    $o['watcher'] = [string[]]@($script:NvChipWake)
                    $o['queue'] = [string[]]@(Get-NvChipNames $script:ChatqQueueDir)
                    $jobs = [ordered]@{}
                    $prompts = [ordered]@{}
                    foreach ($n in (Get-NvChipNames $script:ChatqQueueDir -Files)) {
                        $p = Join-Path $script:ChatqQueueDir $n
                        if ($n.EndsWith('.json', [StringComparison]::Ordinal)) { $jobs[$n] = Read-NvChipJsonOrText $p $data }
                        else { $prompts[$n] = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($p)) }
                    }
                    $o['jobs'] = $jobs
                    $o['prompts'] = $prompts
                    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
                    $o['jobsLog'] = @(if (Test-Path -LiteralPath $lp) {
                            $parts = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($lp)).Split("`n")
                            foreach ($line in $parts) { if ($line) { Convert-NvChipBack ([regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '')) $data } }
                        })
                    $markers = [ordered]@{}
                    foreach ($n in (Get-NvChipNames $script:ChatqAutoDir -Files)) {
                        $markers[$n] = Read-NvChipJsonOrText (Join-Path $script:ChatqAutoDir $n) $data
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
