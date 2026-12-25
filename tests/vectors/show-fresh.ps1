# tests/vectors/show-fresh.ps1: native/vectors/show-fresh.json, Show-ChatFresh
# (src/live-chats.ps1) -Via button and -Via run, with Stop-ChatIdleProcess,
# Test-ChatIdle, Write-ChatReloadRequest and Add-ChatIdleEnded under it, as
# native/crates/chatq-core/src/fresh.rs ports them.
# The Rust runner is native/crates/chatq-core/tests/show_fresh_vectors.rs;
# it drives show_it (button) and after_run (run) with the case's seams, under
# both flavours where a case carries expectByEdition. Every case runs in
# Korea Standard Time with the clock at input.now; no case holds a lock inside
# the clock (Open-ChatqLock's wait reads Get-Date).
#
# THE INPUT. Plain data, the same on every PC: no pid, time or path that
# differs from run to run. {D} in a path is the case's own folder. A pid in an
# input is a made-up one (4000001 ...): the generator maps it to a real
# process only where procs says so, and maps it back in every answer.
#
#   via            button (Show it: judge, then end what is left) or run (a
#                  queued run's end: judges only, writes the reload request)
#   zone, now      the zone and the clock, 'o' text with Z
#   machine        what [Environment]::MachineName answers: {M} in a
#                  pidDomain is it, {m} the same in lower case. (The generator
#                  writes this PC's real name there; the Rust runner this one.)
#   sid, cwd, make, title
#                  Show-ChatFresh's own; make: whether the folder exists
#   config         home: -ConfigDir is {D}\h; none: it is '' (the registry is
#                  then $HOME\.claude's, which Rust reads as an empty user_home)
#   envHome        home: $script:ChatClaudeHome (CLAUDE_CONFIG_DIR) is {D}\h;
#                  env: it is {D}\e. It supplies projects\<slug> alone.
#   judgeOnly, grace, hostPid, startedBefore
#                  button's switches; grace is GraceSeconds, hostPid 0 is none,
#                  startedBefore null or text (as the extension sends it)
#   seconds, away, auto, jobId, handoverPids
#                  run's: -Seconds (a button always has 60), -Away (null,
#                  true, false), -Auto, -JobId, -HandoverPids
#   runTranscript  file: the run is given the case's own transcript (the first
#                  file with no name); empty: it is given none and finds it
#   files          the transcripts: { at, name, mtime, lines }. at is where:
#                  '@' {envHome}\projects\<slug of cwd>, 'c@' the same under
#                  the --home, 'e:<d>' and 'c:<d>' folder <d> of either
#                  projects; name '' is <sid>.jsonl; mtime 'o' text with Z;
#                  lines are the JSON lines, joined with LF
#   index          data/chat-index.csv rows, { at, name, group }: the file at
#                  that place; group '@' is the slug of cwd. [] is no index.
#   registry       the sessions folder's files, one per entry: { pid, sid,
#                  status, kind, entrypoint, startedAt, procStart, pidDomain,
#                  cwd, home }. A key left out is not in the file. startedAt
#                  is epoch ms, or { proc, ms }: that process's start (its
#                  created below) plus ms. procStart is a FILETIME, or { proc,
#                  ticks }: its created plus ticks. cwd is the case's cwd
#                  unless given. home is config (the --home, the default) or
#                  env (envHome's sessions). The file name is <real pid>.json.
#   parents        what ChatParentSeam answers by the entry's pid: { pid,
#                  name, start } (start a FILETIME, null for none: MinValue)
#                  or null (no parent). An entry left out has Code, 4242, no
#                  start. The process table the idle-ended note reads holds
#                  these parents (a start as given) and that default.
#   jobs           queue files: { id, seq, state, sid }
#   earlier        the text of the reload-request file there before the call
#                  (the carry), or null
#   procs, alivePids
#                  the real processes the case relies on, each { pid, parent,
#                  name, created, real }: pid made up, created a FILETIME made
#                  up (2026-12-05), real how PowerShell makes it, self (this
#                  process) or child (a copy of cmd.exe renamed claude-vec.exe,
#                  killed after the case). alivePids is the pids Get-Process
#                  finds; every other pid is gone, and the generator checks it
#                  is. The Rust runner: procs is the table, alive(pid) is
#                  "in alivePids", lookup answers parents and never says gone,
#                  child_start is created.
#   alive          null: ChatqAliveSeam unset, Test-ChatqSessionAlive real over
#                  procs. A map: the seam, entry pid to a list of answers, used
#                  in order and the last repeated; a pid left out answers as
#                  the key '*' does, else true. It is asked by every
#                  Test-ChatqSessionAlive: the registry read of a button, each
#                  Get-ChatqStillThere. The calls are counted per pid, from 1.
#   onAlive        [{ pid, call, remove, write }]: after that pid's call-th
#                  answer, the file of made-up pid remove is deleted and/or the
#                  entry write (as in registry) is written. (How "the file is
#                  gone after live was read" is staged.)
#   stopDefault, stop
#                  ChatStopSeam: ended, other or gone, by the entry's pid, else
#                  stopDefault
#   onSleep        [{ step, remove, write }] likewise, after the step-th call
#                  of ChatGraceSleepSeam
#   live           run only: what Get-ChatqLiveSessions answered at the run's
#                  end, [{ pid, sid, status, kind, entrypoint, startedAt }]
#                  with a field null left out; the Rust runner passes it as
#                  after_run's live. Here claude agents (FAKE_AGENTS) answers
#                  it, and the generator asks Get-ChatqLiveSessions itself
#                  first and stops if its answer differs from this.
#
# THE ANSWER.
#   result    Outcome, ExitCode, Busy, OldProcess, HostPids, Stopped (made-up
#             pids), JudgedOnly: what Show-ChatFresh returned
#   verdict   ConvertTo-ChatFreshVerdict of it (one line)
#   sleeps    how many times ChatGraceSleepSeam was called
#   log       data/logs/watcher.log, a line each without its stamp: a pid is
#             the made-up one, and ' in N ms (find N, live N, ...)' of a show
#             line is ' in # ms (find #, live #, ...)'
#   request   data/reload-request parsed (null when none): id is '<id>'; cwd,
#             home and file have {D} as <D>, the cwd's slug as <G> and / for
#             \; its keys in file order under '<order>'. Compared as parsed
#             JSON, never as text: 5.1 escapes ' < > & and 7 does not.
#   idleEnded data/idle-ended.json as text (null when none), exact under
#             Windows PowerShell 5.1; pwsh 7 reads a kept note's dates as
#             dates, hence expectByEdition
#
# A case that cannot be told on both PowerShells says so itself: nothing here
# depends on Get-Process but through procs, alive, and a gone pid.

$script:NvFreshSid = 'aaaaaaaa-1111-4111-8111-000000000001'
$script:NvFreshSid2 = 'bbbbbbbb-2222-4222-8222-000000000002'
$script:NvFreshNow = '2026-12-04T05:00:00.0000000Z'
# a made-up process start, 2026-12-05T00:00:00Z, and a made-up window's, 2026-12-04T00:00:00Z
$script:NvFreshCreated = 134409024000000000
$script:NvFreshHostStart = 134408160000000000
$script:NvFresh = $null

# --- the cases' side -------------------------------------------------------------

function Get-NvFreshMs([string]$At) {
    return ([DateTimeOffset]::Parse($At, $script:NvInv)).ToUnixTimeMilliseconds()
}

function Merge-NvFreshOver($A, $B) {
    # a copy of $A with $B's keys over it, in order
    $o = [ordered]@{}
    if ($A) { foreach ($k in @($A.Keys)) { $o[[string]$k] = $A[$k] } }
    if ($B) { foreach ($k in @($B.Keys)) { $o[[string]$k] = $B[$k] } }
    return $o
}

function New-NvFreshEntry([int]$EntryPid, [string]$Status = 'idle', $Over = $null) {
    # a registry entry; a key of $Over that is $null is taken out
    $e = [ordered]@{ pid = $EntryPid; sid = $script:NvFreshSid; status = $Status; kind = 'interactive'; entrypoint = 'claude-vscode'; startedAt = (Get-NvFreshMs '2026-12-04T03:00:00.000Z') }
    if ($Over) {
        foreach ($k in @($Over.Keys | Sort-Object)) {
            if ($null -eq $Over[$k]) { $e.Remove($k) } else { $e[$k] = $Over[$k] }
        }
    }
    return $e
}

function New-NvFreshParent([int]$ParentPid, [string]$ParentName = 'Code', $Start = $null) {
    return [ordered]@{ pid = $ParentPid; name = $ParentName; start = $Start }
}

function Format-NvFreshLive([int]$EntryPid, [string]$Sid, [string]$Status, $Kind, $Entrypoint, $StartedAt) {
    # a live row: a field that is null is left out, so that what claude agents
    # says (no procStart, no waitingFor) and what an input says compare equal
    $r = [ordered]@{ pid = $EntryPid; sid = $Sid; status = $Status }
    if ($null -ne $Kind) { $r['kind'] = [string]$Kind }
    if ($null -ne $Entrypoint) { $r['entrypoint'] = [string]$Entrypoint }
    if ($null -ne $StartedAt) { $r['startedAt'] = [int64]$StartedAt }
    return $r
}

function ConvertTo-NvFreshLiveList($Registry) {
    # the run's recorded list for a registry, as claude agents would list it
    $rows = New-Object System.Collections.Generic.List[object]
    foreach ($e in @($Registry)) {
        if (-not $e) { continue }
        if ($e.Contains('home') -and [string]$e['home'] -eq 'env') { continue }
        if ($e['startedAt'] -is [System.Collections.IDictionary]) { throw 'a live row from an entry whose start is a process''s' }
        $rows.Add((Format-NvFreshLive ([int]$e['pid']) ([string]$e['sid']) ([string]$e['status']) $e['kind'] $e['entrypoint'] $e['startedAt']))
    }
    return , $rows.ToArray()
}

function Get-NvFreshUserLine([string]$At) {
    return '{"type":"user","message":{"role":"user","content":"hello"},"timestamp":"' + $At + '","sessionId":"' + $script:NvFreshSid + '"}'
}

function Get-NvFreshReplyLine([string]$At, [string]$Stop = 'end_turn') {
    return '{"type":"assistant","message":{"role":"assistant","stop_reason":"' + $Stop + '","content":[{"type":"text","text":"done"}]},"timestamp":"' + $At + '"}'
}

function Get-NvFreshBgLine([string]$At) {
    # a tool result line for a workflow sent to the background, a window's
    $wf = [ordered]@{ status = 'async_launched'; taskId = 'w1'; taskType = 'local_workflow'; workflowName = 'review'; runId = 'wf_run-1' }
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'
                message = [ordered]@{ role = 'user'; content = @([ordered]@{ tool_use_id = 'toolu_bg'; type = 'tool_result'; content = 'launched' }) }
                toolUseResult = $wf; timestamp = $At; sessionId = $script:NvFreshSid; entrypoint = 'claude-vscode' }) -Compress)
}

function Get-NvFreshNoteLine([string]$At) {
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'
                content = "<task-notification>`n<task-id>w1</task-id>`n<status>completed</status>`n</task-notification>" }; timestamp = $At }) -Compress)
}

function New-NvFreshFile([string]$At = '@', [string]$FileName = '', $Lines = $null, [string]$Mtime = '2026-12-04T04:00:00.000Z') {
    # a transcript; by default a turn that ended an hour ago
    if ($null -eq $Lines) { $Lines = @((Get-NvFreshUserLine '2026-12-04T03:50:00.000Z'), (Get-NvFreshReplyLine '2026-12-04T04:00:00.000Z')) }
    return [ordered]@{ at = $At; name = $FileName; mtime = $Mtime; lines = @($Lines) }
}

function New-NvFreshRow([string]$At = '@', [string]$FileName = '', [string]$Group = '@') {
    return [ordered]@{ at = $At; name = $FileName; group = $Group }
}

function New-NvFreshInput($Over = $null) {
    $in = [ordered]@{
        via = 'button'; zone = 'Korea Standard Time'; now = $script:NvFreshNow; machine = 'VECPC'
        sid = $script:NvFreshSid; cwd = '{D}\p'; make = $true; title = 'a chat'
        config = 'home'; envHome = 'home'
        judgeOnly = $false; grace = 0; hostPid = 0; startedBefore = $null
        seconds = 60; away = $null; auto = $false; jobId = ''; handoverPids = @(); runTranscript = 'file'
        files = @((New-NvFreshFile)); index = @((New-NvFreshRow))
        registry = @(); parents = [ordered]@{}; jobs = @(); earlier = $null
        procs = @(); alivePids = @()
        alive = [ordered]@{}; onAlive = @(); stopDefault = 'gone'; stop = [ordered]@{}; onSleep = @()
        live = $null
    }
    if ($Over) {
        foreach ($k in @($Over.Keys)) {
            if (-not $in.Contains([string]$k)) { throw "New-NvFreshInput: there is no input field '$k'" }
            $in[[string]$k] = $Over[$k]
        }
    }
    return $in
}

# --- the Expect side: what the case makes real -----------------------------------

function Get-NvFreshKey([string]$Text) {
    # a short, fixed name for a case's folder: a long one would put the slug
    # of its cwd past MAX_PATH, and the slug is the cwd's whole path again
    [long]$h = 2166136261
    foreach ($c in $Text.ToCharArray()) { $h = (($h -bxor [int]$c) * 16777619) -band 4294967295 }
    return $h.ToString('x8')
}

function ConvertTo-NvFreshFake([int]$P) {
    $f = $script:NvFresh.Fake
    if ($f.ContainsKey($P)) { return [int]$f[$P] }
    return $P
}

function ConvertTo-NvFreshReal([int]$P) {
    $r = $script:NvFresh.Real
    if ($r.ContainsKey($P)) { return [int]$r[$P] }
    return $P
}

function Get-NvFreshUnixMs([long]$Ft) {
    return [DateTimeOffset]::new([DateTime]::FromFileTimeUtc($Ft), [TimeSpan]::Zero).ToUnixTimeMilliseconds()
}

function Get-NvFreshFolder([string]$At, $Ctx) {
    if ($At -eq '@') { return (Join-Path (Join-Path $Ctx.Env 'projects') $Ctx.Slug) }
    if ($At -eq 'c@') { return (Join-Path (Join-Path $Ctx.Cfg 'projects') $Ctx.Slug) }
    if ($At.StartsWith('e:')) { return (Join-Path (Join-Path $Ctx.Env 'projects') $At.Substring(2)) }
    if ($At.StartsWith('c:')) { return (Join-Path (Join-Path $Ctx.Cfg 'projects') $At.Substring(2)) }
    throw "a file or index row at '$At': @, c@, e:<dir> or c:<dir>"
}

function Get-NvFreshTranscript($In, $Ctx) {
    # the path of the case's own transcript, '' for none
    foreach ($f in @($In.files)) {
        if (-not $f) { continue }
        if ([string]$f.name -and [string]$f.name -ne ([string]$In.sid + '.jsonl')) { continue }
        return (Join-Path (Get-NvFreshFolder ([string]$f.at) $Ctx) ([string]$In.sid + '.jsonl'))
    }
    return ''
}

function Start-NvFreshChild {
    # a copy of cmd.exe named claude-vec.exe, so that its process name is one
    # Test-ChatqClaudeProcess takes for claude's
    $bin = Join-Path $script:NvScratch 'fresh-bin'
    $null = New-Item -ItemType Directory -Path $bin -Force
    $exe = Join-Path $bin 'claude-vec.exe'
    if (-not (Test-Path -LiteralPath $exe)) { Copy-Item -LiteralPath (Join-Path ([Environment]::SystemDirectory) 'cmd.exe') -Destination $exe }
    $p = Start-Process -FilePath $exe -ArgumentList '/c ping -n 60 127.0.0.1' -WindowStyle Hidden -PassThru
    for ($i = 0; $i -lt 50; $i++) {
        $q = Get-Process -Id $p.Id -EA SilentlyContinue
        if ($q) {
            $s = try { $q.StartTime } catch { $null }
            if ($s) { return @{ Proc = $p; Start = $s } }
        }
        Start-Sleep -Milliseconds 100
    }
    throw 'the claude-vec child did not start'
}

function Start-NvFreshProcs($In, $St) {
    foreach ($r in @($In.procs)) {
        if (-not $r) { continue }
        $fp = [int]$r.pid
        $kind = [string]$r.real
        $rp = 0
        $ft = [long]0
        if ($kind -eq 'self') {
            $rp = $PID
            $ft = [long](Get-Process -Id $PID).StartTime.ToFileTimeUtc()
        }
        elseif ($kind -eq 'child') {
            $k = Start-NvFreshChild
            $St.Kids.Add($k.Proc)
            $rp = $k.Proc.Id
            $ft = [long]$k.Start.ToFileTimeUtc()
        }
        else { throw "a procs row whose real is '$kind': self or child" }
        $St.Real[$fp] = [int]$rp
        $St.Fake[[int]$rp] = $fp
        $St.StartFt[$fp] = $ft
    }
}

function Stop-NvFreshProcs($St) {
    # not @($St.Kids): Windows PowerShell 5.1 here throws 'Argument types do
    # not match' on an array subexpression of an empty List[object]
    foreach ($k in $St.Kids.ToArray()) {
        try { $null = & (Join-Path ([Environment]::SystemDirectory) 'taskkill.exe') /PID $k.Id /T /F 2>&1 }
        catch { Stop-Process -Id $k.Id -Force -EA SilentlyContinue }
        try { $k.Dispose() } catch {}
    }
}

function Test-NvFreshProcs($In, $St, [string]$When) {
    # the real processes are the ones alivePids names, and running; every other
    # pid a case names is not
    $want = @(@($In.alivePids) | ForEach-Object { [int]$_ } | Sort-Object)
    $have = @($St.Real.Keys | ForEach-Object { [int]$_ } | Sort-Object)
    if (($want -join ',') -ne ($have -join ',')) { throw "alivePids ($($want -join ',')) are not the processes procs makes ($($have -join ','))" }
    foreach ($fp in $have) {
        if (-not (Get-Process -Id $St.Real[[int]$fp] -EA SilentlyContinue)) { throw "the process behind pid $fp is not running $When" }
    }
    $gone = New-Object 'System.Collections.Generic.HashSet[int]'
    foreach ($e in @($In.registry)) { if ($e) { [void]$gone.Add([int]$e.pid) } }
    foreach ($e in @($In.live)) { if ($e) { [void]$gone.Add([int]$e.pid) } }
    foreach ($a in @(@($In.onAlive) + @($In.onSleep))) {
        if (-not $a) { continue }
        if (Get-NvHas $a 'write') { [void]$gone.Add([int]$a.write.pid) }
    }
    foreach ($fp in $gone) {
        if ($St.Real.ContainsKey($fp)) { continue }
        if (Get-Process -Id $fp -EA SilentlyContinue) { throw "pid $fp is a running process, and the case calls it gone ($When)" }
    }
}

function Resolve-NvFreshNumber($V, [string]$Field) {
    # a startedAt or procStart as the file holds it
    if ($V -is [System.Management.Automation.PSCustomObject]) {
        $fp = [int]$V.proc
        if (-not $script:NvFresh.StartFt.ContainsKey($fp)) { throw "a start relative to pid $fp, which procs does not make" }
        $ft = [long]$script:NvFresh.StartFt[$fp]
        if ($Field -eq 'startedAt') { return ((Get-NvFreshUnixMs $ft) + [long]$V.ms) }
        return ($ft + [long]$V.ticks)
    }
    return [long]$V
}

function Write-NvFreshRegistry($E) {
    $ctx = $script:NvFresh.Ctx
    $homeDir = if ((Get-NvHas $E 'home') -and [string]$E.home -eq 'env') { [string]$ctx.Env } else { [string]$ctx.Cfg }
    if (-not $homeDir) { throw 'a registry entry for a case with no --home: it says home = env' }
    $d = Join-Path $homeDir 'sessions'
    $null = New-Item -ItemType Directory -Path $d -Force
    $rp = ConvertTo-NvFreshReal ([int]$E.pid)
    $o = [ordered]@{ pid = $rp; sessionId = [string]$E.sid }
    $o['cwd'] = if (Get-NvHas $E 'cwd') { ([string]$E.cwd).Replace('{D}', [string]$ctx.Dir) } else { [string]$ctx.Cwd }
    $o['status'] = [string]$E.status
    foreach ($k in 'kind', 'entrypoint') {
        if ((Get-NvHas $E $k) -and $null -ne $E.$k) { $o[$k] = [string]$E.$k }
    }
    if ((Get-NvHas $E 'startedAt') -and $null -ne $E.startedAt) { $o['startedAt'] = Resolve-NvFreshNumber $E.startedAt 'startedAt' }
    if ((Get-NvHas $E 'procStart') -and $null -ne $E.procStart) { $o['procStart'] = Resolve-NvFreshNumber $E.procStart 'procStart' }
    if ((Get-NvHas $E 'pidDomain') -and $null -ne $E.pidDomain) {
        $mn = [Environment]::MachineName
        $o['pidDomain'] = ([string]$E.pidDomain).Replace('{M}', $mn).Replace('{m}', $mn.ToLowerInvariant())
    }
    [IO.File]::WriteAllText((Join-Path $d ([string]$rp + '.json')), (ConvertTo-NvJson $o -Compress), $script:NvUtf8)
}

function Write-NvFreshFiles($In, $Ctx) {
    foreach ($f in @($In.files)) {
        if (-not $f) { continue }
        $fd = Get-NvFreshFolder ([string]$f.at) $Ctx
        $null = New-Item -ItemType Directory -Path $fd -Force
        $n = if ([string]$f.name) { [string]$f.name } else { [string]$In.sid + '.jsonl' }
        $p = Join-Path $fd $n
        $text = if (@($f.lines).Count) { (@($f.lines) -join "`n") + "`n" } else { '' }
        [IO.File]::WriteAllText($p, $text, $script:NvUtf8)
        [IO.File]::SetLastWriteTimeUtc($p, ([datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)).ToUniversalTime())
    }
}

function Write-NvFreshIndex($In, $Ctx) {
    # data/chat-index.csv as Export-Csv writes it; none for no rows
    $rows = @($In.index)
    if (-not $rows.Count) { return }
    $q = { param([string]$s) '"' + $s.Replace('"', '""') + '"' }
    $csv = New-Object System.Text.StringBuilder
    [void]$csv.Append('"Provider","Path","Size","Mtime","Id","Title","Titled","Group","Hidden","When","First","Last","Cwd","NoCwd"' + "`r`n")
    foreach ($r in $rows) {
        $fd = Get-NvFreshFolder ([string]$r.at) $Ctx
        $n = if ([string]$r.name) { [string]$r.name } else { [string]$In.sid + '.jsonl' }
        $group = if ([string]$r.group -eq '@') { [string]$Ctx.Slug } else { [string]$r.group }
        $path = Join-Path $fd $n
        [void]$csv.Append((@('claude', $path, '1', '1', [string]$In.sid, 't', 't', $group, 'False', '', '', '', '', 'False' | ForEach-Object { & $q $_ }) -join ',') + "`r`n")
    }
    [IO.File]::WriteAllBytes($script:ChatIndexPath, $script:NvUtf8.GetBytes($csv.ToString()))
}

function Write-NvFreshJobs($In) {
    foreach ($j in @($In.jobs)) {
        if (-not $j) { continue }
        $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
        $o = [ordered]@{ id = [string]$j.id; seq = [int]$j.seq; kind = 'prompt'; state = [string]$j.state; sessionId = [string]$j.sid; createdAt = '2026-12-04T04:00:00.000Z' }
        [IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir ([string]$j.id + '.json')), (ConvertTo-NvJson $o -Compress), $script:NvUtf8)
    }
}

# --- the seams -----------------------------------------------------------------------

function Invoke-NvFreshAction($A) {
    # a side effect of onAlive or onSleep: a registry file deleted, or written
    if ((Get-NvHas $A 'remove') -and $null -ne $A.remove) {
        $ctx = $script:NvFresh.Ctx
        $p = Join-Path (Join-Path ([string]$ctx.Cfg) 'sessions') ([string](ConvertTo-NvFreshReal ([int]$A.remove)) + '.json')
        Remove-Item -LiteralPath $p -Force -EA SilentlyContinue
    }
    if ((Get-NvHas $A 'write') -and $null -ne $A.write) { Write-NvFreshRegistry $A.write }
}

function Step-NvFreshAlive($Entry) {
    # ChatqAliveSeam: the pid's next answer, then its side effects
    $st = $script:NvFresh
    $fp = ConvertTo-NvFreshFake ([int]$Entry.Pid)
    $key = [string]$fp
    $n = 1 + [int]$st.Calls[$key]
    if (-not $st.Quiet) { $st.Calls[$key] = $n }
    $prop = $st.In.alive.PSObject.Properties[$key]
    if (-not $prop) { $prop = $st.In.alive.PSObject.Properties['*'] }
    $ans = $true
    $seq = if ($prop) { @($prop.Value) } else { @() }
    if ($seq.Count) {
        $i = if ($st.Quiet) { 0 } else { [Math]::Min($n, $seq.Count) - 1 }
        $ans = [bool]$seq[$i]
    }
    if (-not $st.Quiet) {
        foreach ($a in @($st.In.onAlive)) {
            if ($a -and [int]$a.pid -eq $fp -and [int]$a.call -eq $n) { Invoke-NvFreshAction $a }
        }
    }
    return $ans
}

function Step-NvFreshSleep {
    # ChatGraceSleepSeam: counted, and its side effects
    $st = $script:NvFresh
    $st.Sleeps = [int]$st.Sleeps + 1
    foreach ($a in @($st.In.onSleep)) {
        if ($a -and [int]$a.step -eq [int]$st.Sleeps) { Invoke-NvFreshAction $a }
    }
}

function Get-NvFreshStop($Entry) {
    $fp = ConvertTo-NvFreshFake ([int]$Entry.Pid)
    $prop = $script:NvFresh.In.stop.PSObject.Properties[[string]$fp]
    if ($prop) { return [string]$prop.Value }
    return [string]$script:NvFresh.In.stopDefault
}

function ConvertTo-NvFreshStart($Ft) {
    if ($null -eq $Ft) { return [datetime]::MinValue }
    return [datetime]::FromFileTime([long]$Ft)
}

function Get-NvFreshParent($Entry) {
    $fp = ConvertTo-NvFreshFake ([int]$Entry.Pid)
    $prop = $script:NvFresh.In.parents.PSObject.Properties[[string]$fp]
    if (-not $prop) { return @{ Pid = 4242; Name = 'Code'; StartTime = [datetime]::MinValue } }
    $v = $prop.Value
    if ($null -eq $v) { return $null }
    return @{ Pid = [int]$v.pid; Name = [string]$v.name; StartTime = (ConvertTo-NvFreshStart $v.start) }
}

function Get-NvFreshTable($In) {
    # the process table the idle-ended note's host lookup reads: the parents the
    # case names, and the default one
    $rows = New-Object System.Collections.Generic.List[object]
    $seen = @{}
    $all = New-Object System.Collections.Generic.List[object]
    foreach ($pp in $In.parents.PSObject.Properties) { $all.Add($pp.Value) }
    $all.Add([pscustomobject]@{ pid = 4242; name = 'Code'; start = $null })
    foreach ($p in $all) {
        if ($null -eq $p) { continue }
        $id = [int]$p.pid
        if ($seen.ContainsKey($id)) { continue }
        $seen[$id] = $true
        $start = if ($null -eq $p.start) { $null } else { [datetime]::FromFileTime([long]$p.start) }
        $rows.Add([pscustomobject]@{ ProcessId = $id; ParentProcessId = 0; Name = [string]$p.name; CreationDate = $start })
    }
    return , $rows.ToArray()
}

# --- the answer ------------------------------------------------------------------------

function ConvertTo-NvFreshPath($V, $Ctx) {
    # a path with the case's folder <D>, its cwd's slug <G> and slashes forward
    if ($null -eq $V) { return $null }
    $s = [string]$V
    if ($s.StartsWith([string]$Ctx.Dir, [StringComparison]::OrdinalIgnoreCase)) { $s = '<D>' + $s.Substring(([string]$Ctx.Dir).Length) }
    if ([string]$Ctx.Slug) { $s = $s.Replace([string]$Ctx.Slug, '<G>') }
    return $s.Replace('\', '/')
}

function ConvertTo-NvFreshPlain($V) {
    # parsed JSON as dictionaries and lists, for ConvertTo-NvJson
    if ($null -eq $V) { return $null }
    if ($V -is [string] -or $V -is [bool] -or $V -is [int] -or $V -is [long] -or $V -is [double] -or $V -is [decimal]) { return $V }
    if ($V -is [System.Management.Automation.PSCustomObject]) {
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[[string]$p.Name] = ConvertTo-NvFreshPlain $p.Value }
        return $o
    }
    if ($V -is [System.Collections.IEnumerable]) { return , [object[]]@(foreach ($x in $V) { , (ConvertTo-NvFreshPlain $x) }) }
    return $V
}

function Get-NvFreshRequest($Ctx) {
    $p = $script:ChatReloadPath
    if (-not (Test-Path -LiteralPath $p)) { return $null }
    $o = Read-NvJson ([IO.File]::ReadAllText($p, $script:NvUtf8))
    $guid = '^[0-9a-f]{8}-([0-9a-f]{4}-){3}[0-9a-f]{12}$'
    $keys = [ordered]@{}
    foreach ($k in $o.PSObject.Properties) {
        $v = $k.Value
        $kn = [string]$k.Name
        if ($kn -ceq 'id') { $keys['id'] = $(if ([string]$v -match $guid) { '<id>' } else { $v }) }
        elseif ($kn -ceq 'cwd' -or $kn -ceq 'home' -or $kn -ceq 'file') { $keys[$kn] = ConvertTo-NvFreshPath $v $Ctx }
        elseif ($kn -ceq 'hostPids') { $keys[$kn] = [object[]]@(foreach ($x in @($v)) { [int]$x }) }
        else { $keys[$kn] = ConvertTo-NvFreshPlain $v }
    }
    $keys['<order>'] = [object[]]@($o.PSObject.Properties | ForEach-Object { [string]$_.Name })
    return $keys
}

function Get-NvFreshLog {
    $p = Join-Path $script:ChatqLogDir 'watcher.log'
    if (-not (Test-Path -LiteralPath $p)) { return , [object[]]@() }
    $out = New-Object System.Collections.Generic.List[object]
    foreach ($l in [IO.File]::ReadAllText($p, $script:NvUtf8).Split("`n")) {
        if (-not $l) { continue }
        # the stamp, then two spaces
        $t = $l -replace '^\S+  ', ''
        $m = [regex]::Match($t, '^(.*chat process )(\d+)( \(.*)$')
        if ($m.Success) { $t = $m.Groups[1].Value + [string](ConvertTo-NvFreshFake ([int]$m.Groups[2].Value)) + $m.Groups[3].Value }
        $m = [regex]::Match($t, '^(show \(.*) in \d+ ms \((.*)\)$')
        if ($m.Success) {
            $laps = @(foreach ($lap in ($m.Groups[2].Value -split ', ')) { $lap -replace ' \d+$', ' #' })
            $t = $m.Groups[1].Value + ' in # ms (' + ($laps -join ', ') + ')'
        }
        $out.Add($t)
    }
    return , $out.ToArray()
}

function Format-NvFreshGot($G) {
    # a row of what Get-ChatqLiveSessions answered, as an input's live row
    return (Format-NvFreshLive (ConvertTo-NvFreshFake ([int]$G.Pid)) ([string]$G.SessionId) ([string]$G.Status) $G.Kind $G.Entrypoint $G.StartedAt)
}

function Invoke-NvFreshCall {
    # the call and its answer, inside the zone and the clock
    $st = $script:NvFresh
    $In = $st.In
    $ctx = $st.Ctx
    $via = [string]$In.via
    $script:ChatqAliveSeam = if ($null -eq $In.alive) { $null } else { { param($Entry) Step-NvFreshAlive $Entry } }
    $script:ChatStopSeam = { param($e) Get-NvFreshStop $e }
    $script:ChatParentSeam = { param($e) Get-NvFreshParent $e }
    $script:ChatGraceSleepSeam = { param($ms) Step-NvFreshSleep }
    $table = Get-NvFreshTable $In
    $script:ChatProcessTableSeam = { return @($script:NvFresh.Table) }
    $st.Table = $table

    $a = @{ SessionId = [string]$In.sid; Cwd = [string]$ctx.Cwd; Title = [string]$In.title; ConfigDir = [string]$ctx.Cfg; Via = $via }
    if ($via -eq 'run') {
        $a['Seconds'] = [int]$In.seconds
        $a['Away'] = $In.away
        if ($In.auto) { $a['Auto'] = $true }
        $a['HandoverPids'] = [int[]]@($In.handoverPids)
        $a['JobId'] = [string]$In.jobId
        $tp = Get-NvFreshTranscript $In $ctx
        if ([string]$In.runTranscript -eq 'file' -and $tp) { $a['Transcript'] = $tp }
        # claude agents says what the case recorded; Get-ChatqLiveSessions is
        # asked here too, apart from the seams' counts and effects, and must
        # say the same
        $live = @(foreach ($e in @($In.live)) { if ($e) { $e } })
        if ($live.Count) {
            $items = foreach ($e in $live) {
                $o = [ordered]@{ pid = (ConvertTo-NvFreshReal ([int]$e.pid)); sessionId = [string]$e.sid }
                if ($null -ne $e.kind) { $o['kind'] = [string]$e.kind }
                $o['status'] = [string]$e.status
                if ($null -ne $e.startedAt) { $o['startedAt'] = [int64]$e.startedAt }
                if ($null -ne $e.entrypoint) { $o['entrypoint'] = [string]$e.entrypoint }
                ConvertTo-NvJson $o -Compress
            }
            $env:FAKE_AGENTS = '[' + (@($items) -join ',') + ']'
        }
        else { Remove-Item env:FAKE_AGENTS -EA SilentlyContinue }
        $st.Quiet = $true
        $got = @(Get-ChatqLiveSessions ([string]$ctx.Cfg))
        $st.Quiet = $false
        $gotRows = @(foreach ($g in $got) { Format-NvFreshGot $g })
        $wantRows = @(foreach ($e in $live) { Format-NvFreshLive ([int]$e.pid) ([string]$e.sid) ([string]$e.status) $e.kind $e.entrypoint $e.startedAt })
        $gt = ConvertTo-NvJson $gotRows -Compress
        $wt = ConvertTo-NvJson $wantRows -Compress
        if ($gt -cne $wt) { throw "the recorded live list is not what Get-ChatqLiveSessions answers: it says $gt, the case $wt" }
    }
    else {
        if ($In.judgeOnly) { $a['JudgeOnly'] = $true }
        if ([int]$In.grace -gt 0) { $a['GraceSeconds'] = [int]$In.grace }
        if ([int]$In.hostPid -gt 0) { $a['HostPid'] = [int]$In.hostPid }
        if ($null -ne $In.startedBefore) { $a['StartedBefore'] = [string]$In.startedBefore }
    }

    $r = @(Show-ChatFresh @a)[-1]
    if ($null -eq $r -or $null -eq $r.PSObject.Properties['Outcome']) { throw 'Show-ChatFresh gave no result' }
    $res = [ordered]@{
        outcome    = [string]$r.Outcome
        exitCode   = [int]$r.ExitCode
        busy       = $r.Busy
        oldProcess = [string]$r.OldProcess
        hostPids   = [object[]]@(foreach ($x in @($r.HostPids)) { [int]$x })
        stopped    = [object[]]@(foreach ($x in @($r.Stopped)) { ConvertTo-NvFreshFake ([int]$x) })
        judgedOnly = [bool]$r.JudgedOnly
    }
    $ie = if (Test-Path -LiteralPath $script:ChatIdleEndedPath) { [IO.File]::ReadAllText($script:ChatIdleEndedPath, $script:NvUtf8) } else { $null }
    return [ordered]@{
        result    = $res
        verdict   = (ConvertTo-ChatFreshVerdict $r)
        sleeps    = [int]$st.Sleeps
        log       = (Get-NvFreshLog)
        request   = (Get-NvFreshRequest $ctx)
        idleEnded = $ie
    }
}

function Invoke-NvFresh($In, [string]$Name) {
    $dir = Enter-NvData ('sf' + (Get-NvFreshKey $Name))
    $cwd = ([string]$In.cwd).Replace('{D}', $dir)
    $cfg = if ([string]$In.config -eq 'home') { Join-Path $dir 'h' } else { '' }
    $envHome = if ([string]$In.envHome -eq 'env') { Join-Path $dir 'e' } else { Join-Path $dir 'h' }
    $ctx = @{ Dir = $dir; Cwd = $cwd; Cfg = $cfg; Env = $envHome; Slug = (Get-ChatSlug $cwd) }
    $st = @{ In = $In; Ctx = $ctx; Real = @{}; Fake = @{}; StartFt = @{}; Kids = (New-Object System.Collections.Generic.List[object]); Calls = @{}; Sleeps = 0; Quiet = $false; Table = @() }
    $was = @{ Alive = $script:ChatqAliveSeam; Stop = $script:ChatStopSeam; Parent = $script:ChatParentSeam; Sleep = $script:ChatGraceSleepSeam
        Table = $script:ChatProcessTableSeam; Home = $script:ChatClaudeHome; Agents = $env:FAKE_AGENTS }
    $script:NvFresh = $st
    try {
        if ($In.make) { $null = New-Item -ItemType Directory -Path $cwd -Force }
        # real processes first: their start is read outside the case's zone,
        # as a FILETIME, which no zone changes
        Start-NvFreshProcs $In $st
        Test-NvFreshProcs $In $st 'before the case'
        $script:ChatClaudeHome = $envHome
        $script:ChatIndexCache = $null
        $script:ChatIndexStamp = $null
        Write-NvFreshFiles $In $ctx
        Write-NvFreshIndex $In $ctx
        foreach ($e in @($In.registry)) { if ($e) { Write-NvFreshRegistry $e } }
        Write-NvFreshJobs $In
        if ($null -ne $In.earlier) { [IO.File]::WriteAllText($script:ChatReloadPath, [string]$In.earlier, $script:NvUtf8) }
        # the zone's block answers in a holder: its answer is a dictionary
        $held = Use-NvTimeZone ([string]$In.zone) {
            Use-NvClock ([string]$In.now) {
                @{ v = (Invoke-NvFreshCall) }
            }
        }
        Test-NvFreshProcs $In $st 'after the case'
        return $held.v
    }
    finally {
        Stop-NvFreshProcs $st
        $script:ChatqAliveSeam = $was.Alive
        $script:ChatStopSeam = $was.Stop
        $script:ChatParentSeam = $was.Parent
        $script:ChatGraceSleepSeam = $was.Sleep
        $script:ChatProcessTableSeam = $was.Table
        $script:ChatClaudeHome = $was.Home
        $script:ChatIndexCache = $null
        $script:ChatIndexStamp = $null
        if ($null -eq $was.Agents) { Remove-Item env:FAKE_AGENTS -EA SilentlyContinue } else { $env:FAKE_AGENTS = $was.Agents }
        $script:NvFresh = $null
    }
}

Register-NvVector -Name 'show-fresh' -About 'Show-ChatFresh (src/live-chats.ps1) -Via button and -Via run over a made chat: its registry, transcripts, index, queue and processes, with Stop-ChatIdleProcess, Test-ChatIdle, Write-ChatReloadRequest and Add-ChatIdleEnded under it - the result, the verdict line, the grace''s sleeps, watcher.log, the reload request parsed and data/idle-ended.json; real processes only through procs and alivePids (see the generator''s head), Windows PowerShell 5.1 and pwsh 7 each in their own shapes where they differ. Rust: fresh::show_it and fresh::after_run' -Cases {
    $S = $script:NvFreshSid
    $S2 = $script:NvFreshSid2
    $ent = { param([int]$P, [string]$Status = 'idle', $Over = $null) New-NvFreshEntry $P $Status $Over }
    $mk = { param([string]$N, $Over) [ordered]@{ name = $N; input = (New-NvFreshInput $Over) } }
    # the same base three ways: button judge-only, button with a grace (its
    # window, a cut after every start, ended by the stop seam), and run
    $trio = {
        param([string]$N, $Over = $null)
        $b = if ($Over) { $Over } else { [ordered]@{} }
        & $mk "$N | button judge" (Merge-NvFreshOver ([ordered]@{ judgeOnly = $true }) $b)
        & $mk "$N | button grace" (Merge-NvFreshOver ([ordered]@{ grace = 2; hostPid = 4242; startedBefore = '2026-12-04T05:30:00.000Z'; stopDefault = 'ended' }) $b)
        $r = Merge-NvFreshOver ([ordered]@{ via = 'run' }) $b
        if (-not $r.Contains('live')) { $r['live'] = (ConvertTo-NvFreshLiveList $(if ($r.Contains('registry')) { $r['registry'] } else { @() })) }
        & $mk "$N | run" $r
    }
    $e1 = & $ent 4000001
    $e2 = & $ent 4000003
    $term = [ordered]@{ '4000001' = (New-NvFreshParent 4242 'pwsh') }
    $startMs = Get-NvFreshMs '2026-12-04T03:00:00.000Z'
    $liveE1 = Format-NvFreshLive 4000001 $S 'idle' 'interactive' 'claude-vscode' $startMs

    # --- 1. basics: bad, missing, none, the find lap ------------------------------
    & $mk 'bad: a sid that is not a GUID' ([ordered]@{ sid = 'not-a-sid'; judgeOnly = $true })
    & $mk 'bad: a sid a hex digit short' ([ordered]@{ sid = 'aaaaaaaa-1111-4111-8111-00000000001'; judgeOnly = $true })
    & $mk 'bad: a folder that is not there' ([ordered]@{ cwd = '{D}\nope'; make = $false; judgeOnly = $true })
    & $mk 'bad: no folder' ([ordered]@{ cwd = ''; make = $false; judgeOnly = $true })
    & $mk 'bad: a run, a sid that is not a GUID' ([ordered]@{ via = 'run'; sid = 'x'; live = @() })
    & $mk 'bad: a run, a folder that is not there' ([ordered]@{ via = 'run'; cwd = '{D}\nope'; make = $false; live = @() })
    & $mk 'missing: no transcript anywhere' ([ordered]@{ judgeOnly = $true; files = @(); index = @() })
    & $mk 'missing: no transcript, a live entry' ([ordered]@{ grace = 2; hostPid = 4242; files = @(); index = @(); registry = @($e1) })
    & $trio 'none: no live entry'
    & $trio 'none: an entry of another chat' ([ordered]@{ registry = @((& $ent 4000005 'idle' ([ordered]@{ sid = $S2 }))) })
    & $mk 'find lap: a run, an empty transcript, the file found' ([ordered]@{ via = 'run'; live = @(); runTranscript = 'empty' })
    & $mk 'find lap: a run, an empty transcript, none on disk' ([ordered]@{ via = 'run'; live = @(); runTranscript = 'empty'; files = @(); index = @() })
    & $mk 'find lap: a run, an empty transcript, found by the Claude home' ([ordered]@{ via = 'run'; live = @(); runTranscript = 'empty'; files = @((New-NvFreshFile 'c@')); index = @() })
    & $mk 'find lap: a run, a transcript the index does not list' ([ordered]@{ via = 'run'; live = @(); files = @((New-NvFreshFile 'c@')); index = @() })
    & $mk 'find lap: a button, found by the Claude home, no index: busy unknown' ([ordered]@{ judgeOnly = $true; files = @((New-NvFreshFile 'c@')); index = @() })

    # --- 2. liveness: ChatqAliveSeam unset, the process real -------------------------------
    $child = [ordered]@{ pid = 4000011; parent = 4242; name = 'claude-vec'; created = $script:NvFreshCreated; real = 'child' }
    $self = [ordered]@{ pid = 4000010; parent = 4242; name = 'host'; created = $script:NvFreshCreated; real = 'self' }
    $lv = {
        param([string]$N, $Entry, $Rows, $Extra = $null)
        $o = [ordered]@{ judgeOnly = $true; alive = $null; registry = @($Entry); procs = @($Rows); alivePids = @($Rows | ForEach-Object { $_['pid'] }) }
        & $mk "liveness: $N" (Merge-NvFreshOver $o $Extra)
    }
    $here = 'win32:{M}'
    $cEntry = { param($Over) & $ent 4000011 'idle' (Merge-NvFreshOver ([ordered]@{ pidDomain = $here; startedAt = [ordered]@{ proc = 4000011; ms = -9000 } }) $Over) }
    & $lv 'a pid with no process' (& $ent 4000001 'idle' ([ordered]@{ pidDomain = $here })) @()
    & $lv 'a process that is not a claude' (& $ent 4000010 'idle' ([ordered]@{ pidDomain = $here })) @($self)
    & $lv 'a foreign machine' (& $cEntry ([ordered]@{ pidDomain = 'win32:OTHERHOST' })) @($child)
    & $lv 'started 11 s before its process: dropped' (& $cEntry ([ordered]@{ startedAt = [ordered]@{ proc = 4000011; ms = -11000 } })) @($child)
    & $lv 'started 9 s before its process: kept' (& $cEntry) @($child)
    & $lv 'the machine''s name in another case' (& $cEntry ([ordered]@{ pidDomain = 'win32:{m}' })) @($child)
    & $lv 'no startedAt: kept' (& $cEntry ([ordered]@{ startedAt = $null })) @($child)
    & $lv 'a procStart 2 s from its process: kept' (& $cEntry ([ordered]@{ procStart = [ordered]@{ proc = 4000011; ticks = 20000000 } })) @($child)
    & $lv 'a procStart 4 s from its process: dropped' (& $cEntry ([ordered]@{ procStart = [ordered]@{ proc = 4000011; ticks = 40000000 } })) @($child)
    & $mk 'liveness: a kept process, a grace, ended by the seam' ([ordered]@{ grace = 2; hostPid = 4242; startedBefore = '2099-01-01T00:00:00.000Z'; alive = $null; registry = @((& $cEntry)); procs = @($child); alivePids = @(4000011); stopDefault = 'ended' })

    # --- 3. ownership --------------------------------------------------------------------
    & $trio 'ownership: a window''s idle process' ([ordered]@{ registry = @($e1) })
    & $trio 'ownership: a terminal''s parent' ([ordered]@{ registry = @($e1); parents = $term })
    & $trio 'ownership: a terminal''s busy claude' ([ordered]@{ registry = @((& $ent 4000001 'busy')); parents = $term })
    & $trio 'ownership: a cli entrypoint under Code' ([ordered]@{ registry = @((& $ent 4000001 'idle' ([ordered]@{ entrypoint = 'cli' }))) })
    & $trio 'ownership: no entrypoint at all' ([ordered]@{ registry = @((& $ent 4000001 'idle' ([ordered]@{ entrypoint = $null }))) })
    & $trio 'ownership: no parent to be read' ([ordered]@{ registry = @($e1); parents = [ordered]@{ '4000001' = $null } })
    & $trio 'ownership: a parent pid of 0' ([ordered]@{ registry = @($e1); parents = [ordered]@{ '4000001' = (New-NvFreshParent 0) }; hostPid = 0 })
    & $trio 'ownership: Code - Insiders' ([ordered]@{ registry = @($e1); parents = [ordered]@{ '4000001' = (New-NvFreshParent 4242 'Code - Insiders') } })
    & $trio 'ownership: the parent''s name in lower case' ([ordered]@{ registry = @($e1); parents = [ordered]@{ '4000001' = (New-NvFreshParent 4242 'code') } })
    & $trio 'ownership: Code.exe is not Code' ([ordered]@{ registry = @($e1); parents = [ordered]@{ '4000001' = (New-NvFreshParent 4242 'Code.exe') } })
    & $trio 'ownership: two windows' ([ordered]@{ registry = @($e1, $e2); parents = [ordered]@{ '4000003' = (New-NvFreshParent 5151) }; hostPid = 0 })
    & $trio 'ownership: two processes in one window' ([ordered]@{ registry = @($e1, $e2) })
    & $trio 'ownership: a window and a terminal' ([ordered]@{ registry = @($e1, $e2); parents = [ordered]@{ '4000003' = (New-NvFreshParent 9 'pwsh') }; hostPid = 0 })

    # --- 4. held ---------------------------------------------------------------------------
    $bgOpen = New-NvFreshFile '@' '' @((Get-NvFreshUserLine '2026-12-04T03:10:00.000Z'), (Get-NvFreshBgLine '2026-12-04T03:30:00.000Z'))
    $bgDone = New-NvFreshFile '@' '' @((Get-NvFreshUserLine '2026-12-04T03:10:00.000Z'), (Get-NvFreshBgLine '2026-12-04T03:30:00.000Z'), (Get-NvFreshNoteLine '2026-12-04T03:55:00.000Z'))
    $bgOld = New-NvFreshFile '@' '' @((Get-NvFreshBgLine '2026-12-04T02:30:00.000Z')) '2026-12-04T02:45:00.000Z'
    & $trio 'held: busy' ([ordered]@{ registry = @((& $ent 4000001 'busy')) })
    & $trio 'held: waiting' ([ordered]@{ registry = @((& $ent 4000001 'waiting')) })
    & $trio 'held: a status in capitals' ([ordered]@{ registry = @((& $ent 4000001 'BUSY')) })
    & $trio 'held: one of two busy' ([ordered]@{ registry = @($e1, (& $ent 4000003 'busy')) })
    & $trio 'held: a workflow open since the start' ([ordered]@{ registry = @($e1); files = @($bgOpen) })
    & $trio 'held: a workflow that ended' ([ordered]@{ registry = @($e1); files = @($bgDone) })
    & $trio 'held: a transcript older than the entry''s start is not looked at' ([ordered]@{ registry = @($e1); files = @($bgOld) })
    & $trio 'held: a print-mode entry by its entrypoint' ([ordered]@{ registry = @((& $ent 4000001 'idle' ([ordered]@{ entrypoint = 'sdk-cli' }))) })
    & $trio 'held: a print-mode entry by its kind' ([ordered]@{ registry = @((& $ent 4000001 'idle' ([ordered]@{ kind = 'print'; entrypoint = 'sdk-cli' }))) })
    & $trio 'held: a window''s process and a print-mode run of the chat' ([ordered]@{ registry = @($e1, (& $ent 4000003 'idle' ([ordered]@{ entrypoint = 'sdk-cli' }))) })
    & $trio 'held: another chat''s print-mode run is nothing to it' ([ordered]@{ registry = @($e1, (& $ent 4000005 'idle' ([ordered]@{ sid = $S2; entrypoint = 'sdk-cli' }))) })
    & $trio 'held: SDK-CLI in capitals is not print mode' ([ordered]@{ registry = @((& $ent 4000001 'idle' ([ordered]@{ entrypoint = 'SDK-CLI' }))) })

    # --- 5. the queue: a running job (button only) ---------------------------------------------
    $jobOf = { param([string]$St, [string]$Sid) [ordered]@{ id = 'j1'; seq = 1; state = $St; sid = $Sid } }
    & $trio 'jobs: a running job' ([ordered]@{ registry = @($e1); jobs = @((& $jobOf 'running' $S)) })
    & $trio 'jobs: a running job and no live entry' ([ordered]@{ jobs = @((& $jobOf 'running' $S)) })
    & $trio 'jobs: a job in capitals' ([ordered]@{ registry = @($e1); jobs = @((& $jobOf 'Running' $S)) })
    & $trio 'jobs: a queued job is not running' ([ordered]@{ registry = @($e1); jobs = @((& $jobOf 'queued' $S)) })
    & $trio 'jobs: a running job of another chat' ([ordered]@{ registry = @($e1); jobs = @((& $jobOf 'running' $S2)) })

    # --- 6. the grace, and the stop loop (button) -----------------------------------------------
    $g = [ordered]@{ grace = 2; hostPid = 4242; startedBefore = '2026-12-04T05:30:00.000Z' }
    $gc = { param([string]$N, $Over) & $mk "grace: $N" (Merge-NvFreshOver $g $Over) }
    $p5151 = [ordered]@{ '4000001' = (New-NvFreshParent 5151 'Code' $script:NvFreshHostStart) }
    & $gc 'ended, the window noted' ([ordered]@{ registry = @($e1); stopDefault = 'ended' })
    & $gc 'ended, the window''s start noted' ([ordered]@{ registry = @($e1); stopDefault = 'ended'; hostPid = 5151; parents = $p5151 })
    & $gc 'the seam says gone: nothing ended' ([ordered]@{ registry = @($e1) })
    & $gc 'the seam says other: kept' ([ordered]@{ registry = @($e1); stop = [ordered]@{ '4000001' = 'other' } })
    & $gc 'left by itself, the first branch' ([ordered]@{ registry = @($e1); onSleep = @([ordered]@{ step = 2; remove = 4000001 }) })
    & $gc 'left by itself, the second branch (gone after live was read)' ([ordered]@{ registry = @($e1); onAlive = @([ordered]@{ pid = 4000001; call = 1; remove = 4000001 }) })
    & $gc 'kept: gone from the registry, but its pid runs' ([ordered]@{ registry = @((& $ent 4000010)); procs = @($self); alivePids = @(4000010); onAlive = @([ordered]@{ pid = 4000010; call = 1; remove = 4000010 }) })
    & $gc 'killed, its file left behind' ([ordered]@{ registry = @($e1); alive = [ordered]@{ '4000001' = @($true, $false) } })
    & $gc 'the pid is another chat''s now' ([ordered]@{ registry = @($e1); stopDefault = 'ended'; onSleep = @([ordered]@{ step = 1; write = (& $ent 4000001 'idle' ([ordered]@{ sid = $S2 })) }) })
    & $gc 'the pid is the same chat''s, its id in capitals' ([ordered]@{ registry = @($e1); stopDefault = 'ended'; onSleep = @([ordered]@{ step = 1; write = (& $ent 4000001 'idle' ([ordered]@{ sid = $S.ToUpperInvariant() })) }) })
    & $gc 'held mid-loop: the second process busy by now' ([ordered]@{ registry = @($e1, (& $ent 4000003)); hostPid = 0; stopDefault = 'ended'; parents = [ordered]@{ '4000003' = (New-NvFreshParent 5151) }; onSleep = @([ordered]@{ step = 1; write = (& $ent 4000003 'busy') }) })
    & $gc 'two windows ended, two notes' ([ordered]@{ registry = @($e1, (& $ent 4000003)); hostPid = 0; stopDefault = 'ended'; parents = [ordered]@{ '4000003' = (New-NvFreshParent 5151) } })
    & $gc 'one ended and one left by itself' ([ordered]@{ registry = @($e1, (& $ent 4000003)); hostPid = 0; stop = [ordered]@{ '4000001' = 'ended' }; parents = [ordered]@{ '4000003' = (New-NvFreshParent 5151) }; onAlive = @([ordered]@{ pid = 4000003; call = 1; remove = 4000003 }) })
    & $gc 'no registry file for the process: kept' ([ordered]@{ registry = @($e1); onAlive = @([ordered]@{ pid = 4000001; call = 1; remove = 4000001 }); grace = 0; hostPid = 0; startedBefore = $null })

    # --- 7. the filters --------------------------------------------------------------------------
    $zMs = Get-NvFreshMs '2026-12-04T01:02:03.456Z'
    $two = @((& $ent 4000001 'idle' ([ordered]@{ startedAt = ($zMs - 1000) })), (& $ent 4000003 'idle' ([ordered]@{ startedAt = ($zMs + 1000) })))
    $p2 = [ordered]@{ '4000003' = (New-NvFreshParent 5151) }
    & $gc 'started before: one entry before the cut, one after' ([ordered]@{ registry = $two; startedBefore = '2026-12-04T01:02:03.456Z'; hostPid = 0; stopDefault = 'ended'; parents = $p2 })
    & $gc 'started before: at the entry''s start exactly' ([ordered]@{ registry = @((& $ent 4000001 'idle' ([ordered]@{ startedAt = $zMs }))); startedBefore = '2026-12-04T01:02:03.456Z'; stopDefault = 'ended' })
    & $gc 'started before: the same instant with an offset' ([ordered]@{ registry = $two; startedBefore = '2026-12-04T10:02:03.456+09:00'; hostPid = 0; stopDefault = 'ended'; parents = $p2 })
    & $gc 'started before: no startedAt and a gone pid passes' ([ordered]@{ registry = @((& $ent 4000001 'idle' ([ordered]@{ startedAt = $null }))); startedBefore = '2026-12-04T01:02:03.456Z'; stopDefault = 'ended' })
    & $gc 'host pid: the second process''s window' ([ordered]@{ registry = @($e1, $e2); hostPid = 5151; stopDefault = 'ended'; parents = $p2 })
    & $gc 'host pid: the first''s, the default window' ([ordered]@{ registry = @($e1, $e2); hostPid = 4242; stopDefault = 'ended'; parents = $p2 })
    & $gc 'host pid: no window of that pid' ([ordered]@{ registry = @($e1, $e2); hostPid = 9999; stopDefault = 'ended'; parents = $p2 })

    # --- 8. the run's live list from claude agents --------------------------------------------------
    & $mk 'agents: a process only claude agents lists' ([ordered]@{ via = 'run'; live = @($liveE1) })
    & $mk 'agents: a busy process only claude agents lists' ([ordered]@{ via = 'run'; live = @((Format-NvFreshLive 4000001 $S 'busy' 'interactive' 'claude-vscode' $startMs)) })
    & $mk 'agents: a print-mode run only claude agents lists' ([ordered]@{ via = 'run'; live = @((Format-NvFreshLive 4000001 $S 'idle' 'interactive' 'sdk-cli' $startMs)) })
    & $mk 'agents: a process only the registry lists, agents says none' ([ordered]@{ via = 'run'; registry = @($e1); live = @(); alive = [ordered]@{ '4000001' = @($false) } })

    # --- 9. the two homes -----------------------------------------------------------------------------
    & $trio 'homes: --home differs from CLAUDE_CONFIG_DIR' ([ordered]@{ envHome = 'env'; registry = @($e1) })
    & $mk 'homes: no --home, the registry under CLAUDE_CONFIG_DIR is not read' ([ordered]@{ judgeOnly = $true; config = 'none'; envHome = 'env'; registry = @((& $ent 4000001 'idle' ([ordered]@{ home = 'env' }))); alive = [ordered]@{ '*' = @($false); '4000001' = @($true) } })
    & $mk 'homes: no --home, a run: the request has no home' ([ordered]@{ via = 'run'; config = 'none'; envHome = 'env'; live = @($liveE1) })

    # --- 10. the run's request --------------------------------------------------------------------------
    $rq = { param([string]$N, $Over = $null) & $mk "request: $N" (Merge-NvFreshOver ([ordered]@{ via = 'run'; registry = @($e1); live = @($liveE1) }) $Over) }
    $prior = {
        param([string]$Id, [string]$At, $Earlier = $null)
        $o = [ordered]@{ id = $Id; kind = 'deleted'; cwd = 'C:\x'; title = 't'; busy = $false; away = $null; at = $At }
        if ($Earlier) { $o['earlier'] = @($Earlier) }
        $o
    }
    $carry = ConvertTo-NvJson (& $prior 'prior-top' '2026-12-04T13:59:50.0000000+09:00' @((& $prior 'prior-old' '2026-12-04T13:30:00.0000000+09:00'), (& $prior 'prior-0' '2026-12-04T13:59:40.0000000+09:00'))) -Compress
    $odd = "it's <b> & ""q"" \ " + (U '\ud55c\uae00 \ud83d\ude00')
    $bust = New-NvFreshFile '@' 'other.jsonl' @((Get-NvFreshUserLine '2026-12-04T04:59:50.000Z')) '2026-12-04T04:59:50.000Z'
    $recent = New-NvFreshFile '@' '' @((Get-NvFreshUserLine '2026-12-04T04:59:40.000Z'), (Get-NvFreshReplyLine '2026-12-04T04:59:50.000Z')) '2026-12-04T04:59:50.000Z'
    & $rq 'away true' ([ordered]@{ away = $true })
    & $rq 'away false' ([ordered]@{ away = $false })
    & $rq 'away null' ([ordered]@{ away = $null })
    & $rq 'auto' ([ordered]@{ auto = $true })
    & $rq 'a job id' ([ordered]@{ jobId = 'job-7' })
    & $rq 'auto, a job id and another window of seconds' ([ordered]@{ auto = $true; jobId = 'job-8'; away = $true; seconds = 120 })
    & $rq 'handover pids when no window holds it' ([ordered]@{ registry = @(); live = @(); handoverPids = @(7001, 0, 7002) })
    & $rq 'handover pids when the window is known' ([ordered]@{ handoverPids = @(7001) })
    & $rq 'handover pids that are all zero' ([ordered]@{ registry = @(); live = @(); handoverPids = @(0) })
    & $rq 'no --home' ([ordered]@{ config = 'none'; envHome = 'env'; registry = @() })
    & $rq 'a carry of earlier requests' ([ordered]@{ earlier = $carry })
    & $rq 'a title with quotes, markup and non-ASCII' ([ordered]@{ title = $odd })
    & $rq 'no title' ([ordered]@{ title = '' })
    & $rq 'a folder with a space and a subfolder' ([ordered]@{ cwd = '{D}\p q\r' })
    & $rq 'another chat in the folder writing: busy' ([ordered]@{ files = @((New-NvFreshFile), $bust) })
    & $rq 'the run''s own transcript is left out: not busy' ([ordered]@{ files = @($recent) })
    & $rq 'no index: busy unknown' ([ordered]@{ files = @((New-NvFreshFile 'c@')); index = @() })
    & $rq 'a held chat' ([ordered]@{ live = @((Format-NvFreshLive 4000001 $S 'busy' 'interactive' 'claude-vscode' $startMs)) })
    & $rq 'a terminal''s chat' ([ordered]@{ parents = $term })
    & $rq 'a print-mode run of the chat' ([ordered]@{ live = @((Format-NvFreshLive 4000001 $S 'idle' 'interactive' 'sdk-cli' $startMs)) })
    & $rq 'two windows' ([ordered]@{ live = @($liveE1, (Format-NvFreshLive 4000003 $S 'idle' 'interactive' 'claude-vscode' $startMs)); registry = @($e1, $e2); parents = $p2 })

    # --- 11. the verdict line -----------------------------------------------------------------------------
    & $trio 'verdict: a zero among the host pids is dropped' ([ordered]@{ registry = @($e1, $e2); parents = [ordered]@{ '4000001' = (New-NvFreshParent 0) }; hostPid = 0 })
    & $trio 'verdict: busy is true when another chat writes' ([ordered]@{ registry = @($e1); files = @((New-NvFreshFile), $bust) })

    # --- 12. a busy chat with no cwd of its own in the list ----------------------------------------------------
    $busy2 = { param($Over) & $ent 4000005 'busy' (Merge-NvFreshOver ([ordered]@{ sid = $S2 }) $Over) }
    & $trio 'cwd-less: a busy chat in another folder' ([ordered]@{ registry = @($e1, (& $busy2 ([ordered]@{ cwd = '{D}\x' }))) })
    & $trio 'cwd-less: a busy chat in this folder, its file not among the project''s' ([ordered]@{ registry = @($e1, (& $busy2 ([ordered]@{ cwd = '{D}\p' }))) })
    & $trio 'cwd-less: a busy chat whose folder cannot be had' ([ordered]@{ registry = @($e1, (& $busy2 ([ordered]@{ cwd = '' }))) })
} -Expect {
    param($In, $Name)
    return (Invoke-NvFresh $In $Name)
}
