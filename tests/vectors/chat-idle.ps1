# tests/vectors/chat-idle.ps1: native/vectors/chat-idle.json, Test-ChatIdle
# (src/chatrm.ps1) over a made project, with Get-ChatLastWritten,
# Test-ChatWrittenSince and Test-ChatTranscriptBusy under it, as
# native/crates/chatq-core/src/live/chatidle.rs ports it.
# It is the text as it stands after the merge of the cwd-less registry
# branch: a chat of -Live whose transcript is not among the project's files is
# told ours by its cwd (the entry's, else the registry's). The Rust runner is
# native/crates/chatq-core/tests/chat_idle_vectors.rs. Every case runs in Korea
# Standard Time with the clock at input.now, and -Live always given, so no
# claude agents is run.
#
# THE INPUT. Plain data, the same on every PC. {D} in a path is the case's own
# folder; the Claude home (-ConfigDir) is {D}\h.
#
#   zone, now      the zone and the clock, 'o' text with Z
#   cwd            -Cwd
#   seconds        -Seconds
#   envHome        home: $script:ChatClaudeHome (CLAUDE_CONFIG_DIR) is the
#                  Claude home; env: it is {D}\e. It supplies projects\<slug>
#                  alone.
#   except         null, or a file as files names it (at, name) with upper:
#                  whether its path is given in upper case: -Except
#   files          the files of the project's folders: { at, name, mtime,
#                  lines, bom, crlf, pad }. at is where: '@' {envHome}\projects\
#                  <slug of cwd>, 'c@' the same under the Claude home, 'e:<d>' and
#                  'c:<d>' folder <d> of either projects; name '' is <sid>.jsonl;
#                  mtime 'o' text with Z; lines are the text's lines, joined with
#                  LF (CRLF with crlf), a final one ended; bom puts a byte-order
#                  mark first; pad puts that many 190-byte lines of no message
#                  and no time after the first line
#   index          data/chat-index.csv rows, { at, name, group }: the file at
#                  that place; group '@' is the slug of cwd. [] is no index.
#   live           -Live: [{ pid, sid, status, kind, entrypoint, startedAt,
#                  cwd }]; a key left out is not in the entry. A pid is made
#                  up (4000001 ...); the generator checks that none runs, so
#                  Get-ChatqEntryStart of one with no startedAt is MinValue.
#   registry       the Claude home's sessions folder: [{ pid, sid, cwd }], a
#                  file each, cwd left out when not given
#
# THE ANSWER. idle: $true, $false or $null.

$script:NvIdleSid = 'aaaaaaaa-1111-4111-8111-000000000001'
$script:NvIdleSid2 = 'bbbbbbbb-2222-4222-8222-000000000002'
$script:NvIdleNow = '2026-12-04T05:00:00.0000000Z'

# --- the cases' side -------------------------------------------------------------

function Get-NvIdleMs([string]$At) {
    return ([DateTimeOffset]::Parse($At, $script:NvInv)).ToUnixTimeMilliseconds()
}

function Get-NvIdleAt([string]$T) {
    # '04:59:50' is that time on the case's day; a text with a T is as it is
    if ($T.Contains('T')) { return $T }
    return '2026-12-04T' + $T + '.000Z'
}

function Get-NvIdleUser([string]$T, [string]$Sid = $script:NvIdleSid) {
    return '{"type":"user","message":{"role":"user","content":"hello"},"timestamp":"' + (Get-NvIdleAt $T) + '","sessionId":"' + $Sid + '"}'
}

function Get-NvIdleReply([string]$T, [string]$Stop = 'end_turn') {
    return '{"type":"assistant","message":{"role":"assistant","stop_reason":"' + $Stop + '","content":[{"type":"text","text":"done"}]},"timestamp":"' + (Get-NvIdleAt $T) + '"}'
}

function Get-NvIdleBg([string]$T, [string]$Kind = 'workflow', [string]$Entrypoint = 'claude-vscode') {
    # a tool result line for a workflow or an agent sent to the background
    $r = if ($Kind -eq 'agent') { [ordered]@{ isAsync = $true; status = 'async_launched'; agentId = 'a1'; description = 'map it' } }
    else { [ordered]@{ status = 'async_launched'; taskId = 'w1'; taskType = 'local_workflow'; workflowName = 'review'; runId = 'wf_run-1' } }
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'
                message = [ordered]@{ role = 'user'; content = @([ordered]@{ tool_use_id = 'toolu_bg'; type = 'tool_result'; content = 'launched' }) }
                toolUseResult = $r; timestamp = (Get-NvIdleAt $T); sessionId = $script:NvIdleSid; entrypoint = $Entrypoint }) -Compress)
}

function Get-NvIdleNote([string]$T) {
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'
                content = "<task-notification>`n<task-id>w1</task-id>`n<status>completed</status>`n</task-notification>" }; timestamp = (Get-NvIdleAt $T) }) -Compress)
}

function New-NvIdleFile([string]$At = '@', [string]$FileName = '', $Lines = $null, [string]$Mtime = '04:00:00', $Over = $null) {
    # a transcript; by default a turn that ended an hour ago
    if ($null -eq $Lines) { $Lines = @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '04:00:00')) }
    $f = [ordered]@{ at = $At; name = $FileName; mtime = (Get-NvIdleAt $Mtime); lines = @($Lines) }
    if ($Over) { foreach ($k in @($Over.Keys)) { $f[[string]$k] = $Over[$k] } }
    return $f
}

function New-NvIdleRow([string]$At = '@', [string]$FileName = '', [string]$Group = '@') {
    return [ordered]@{ at = $At; name = $FileName; group = $Group }
}

function New-NvIdleEntry([int]$EntryPid, [string]$Sid, [string]$Status = 'idle', $Over = $null) {
    # a live entry; a key of $Over that is $null is taken out
    $e = [ordered]@{ pid = $EntryPid; sid = $Sid; status = $Status; kind = 'interactive'; entrypoint = 'claude-vscode'; startedAt = (Get-NvIdleMs '2026-12-04T03:00:00.000Z') }
    if ($Over) {
        foreach ($k in @($Over.Keys | Sort-Object)) {
            if ($null -eq $Over[$k]) { $e.Remove($k) } else { $e[$k] = $Over[$k] }
        }
    }
    return $e
}

function New-NvIdleInput($Over = $null) {
    $in = [ordered]@{
        zone = 'Korea Standard Time'; now = $script:NvIdleNow; cwd = '{D}\p'; seconds = 60; envHome = 'home'; except = $null
        files = @((New-NvIdleFile)); index = @((New-NvIdleRow)); live = @(); registry = @()
    }
    if ($Over) {
        foreach ($k in @($Over.Keys)) {
            if (-not $in.Contains([string]$k)) { throw "New-NvIdleInput: there is no input field '$k'" }
            $in[[string]$k] = $Over[$k]
        }
    }
    return $in
}

# --- the Expect side: what the case makes real -----------------------------------

function Get-NvIdleKey([string]$Text) {
    # a short, fixed name for a case's folder: a long one would put the slug
    # of its cwd past MAX_PATH, and the slug is the cwd's whole path again
    [long]$sum = 7
    foreach ($c in $Text.ToCharArray()) { $sum = ($sum * 31 + [int]$c) % 1000000007 }
    return $sum.ToString('x8')
}

function Get-NvIdleFolder([string]$At, $Ctx) {
    if ($At -eq '@') { return (Join-Path (Join-Path $Ctx.Env 'projects') $Ctx.Slug) }
    if ($At -eq 'c@') { return (Join-Path (Join-Path $Ctx.Cfg 'projects') $Ctx.Slug) }
    if ($At.StartsWith('e:')) { return (Join-Path (Join-Path $Ctx.Env 'projects') $At.Substring(2)) }
    if ($At.StartsWith('c:')) { return (Join-Path (Join-Path $Ctx.Cfg 'projects') $At.Substring(2)) }
    throw "a file or index row at '$At': @, c@, e:<dir> or c:<dir>"
}

function Get-NvIdlePath($F, $Ctx) {
    $n = if ([string]$F.name) { [string]$F.name } else { $script:NvIdleSid + '.jsonl' }
    return (Join-Path (Get-NvIdleFolder ([string]$F.at) $Ctx) $n)
}

function Write-NvIdleFiles($In, $Ctx) {
    foreach ($f in @($In.files)) {
        if (-not $f) { continue }
        $null = New-Item -ItemType Directory -Path (Get-NvIdleFolder ([string]$f.at) $Ctx) -Force
        $p = Get-NvIdlePath $f $Ctx
        $lines = New-Object System.Collections.Generic.List[string]
        foreach ($l in @($f.lines)) { $lines.Add([string]$l) }
        if ((Get-NvHas $f 'pad') -and [int]$f.pad -gt 0) {
            $filler = '{"type":"attachment","note":"' + ('x' * 158) + '"}'
            $lines.InsertRange(1, [string[]]@(1..[int]$f.pad | ForEach-Object { $filler }))
        }
        $eol = if ((Get-NvHas $f 'crlf') -and $f.crlf) { "`r`n" } else { "`n" }
        $text = if ($lines.Count) { ($lines -join $eol) + $eol } else { '' }
        $bytes = $script:NvUtf8.GetBytes($text)
        if ((Get-NvHas $f 'bom') -and $f.bom) { $bytes = [byte[]](0xEF, 0xBB, 0xBF) + $bytes }
        [IO.File]::WriteAllBytes($p, $bytes)
        [IO.File]::SetLastWriteTimeUtc($p, ([datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)).ToUniversalTime())
    }
}

function Write-NvIdleIndex($In, $Ctx) {
    # data/chat-index.csv as Export-Csv writes it; none for no rows
    $rows = @($In.index)
    if (-not $rows.Count) { return }
    $q = { param([string]$s) '"' + $s.Replace('"', '""') + '"' }
    $csv = New-Object System.Text.StringBuilder
    [void]$csv.Append('"Provider","Path","Size","Mtime","Id","Title","Titled","Group","Hidden","When","First","Last","Cwd","NoCwd"' + "`r`n")
    foreach ($r in $rows) {
        $group = if ([string]$r.group -eq '@') { [string]$Ctx.Slug } else { [string]$r.group }
        $path = Get-NvIdlePath $r $Ctx
        [void]$csv.Append((@('claude', $path, '1', '1', $script:NvIdleSid, 't', 't', $group, 'False', '', '', '', '', 'False' | ForEach-Object { & $q $_ }) -join ',') + "`r`n")
    }
    [IO.File]::WriteAllBytes($script:ChatIndexPath, $script:NvUtf8.GetBytes($csv.ToString()))
}

function Write-NvIdleRegistry($In, $Ctx) {
    foreach ($e in @($In.registry)) {
        if (-not $e) { continue }
        $d = Join-Path $Ctx.Cfg 'sessions'
        $null = New-Item -ItemType Directory -Path $d -Force
        $o = [ordered]@{ pid = [int]$e.pid; sessionId = [string]$e.sid }
        if (Get-NvHas $e 'cwd') { $o['cwd'] = ([string]$e.cwd).Replace('{D}', [string]$Ctx.Dir) }
        $o['status'] = 'idle'
        [IO.File]::WriteAllText((Join-Path $d ([string][int]$e.pid + '.json')), (ConvertTo-NvJson $o -Compress), $script:NvUtf8)
    }
}

function Get-NvIdleLive($In, $Ctx) {
    $out = New-Object System.Collections.Generic.List[object]
    foreach ($e in @($In.live)) {
        if (-not $e) { continue }
        if (-not (Get-NvHas $e 'startedAt') -and (Get-Process -Id ([int]$e.pid) -EA SilentlyContinue)) { throw "pid $($e.pid) runs, and the case calls its start unknown" }
        $o = [ordered]@{ Pid = [int]$e.pid; SessionId = [string]$e.sid; Status = [string]$e.status }
        if (Get-NvHas $e 'kind') { $o['Kind'] = [string]$e.kind }
        if (Get-NvHas $e 'entrypoint') { $o['Entrypoint'] = [string]$e.entrypoint }
        if (Get-NvHas $e 'startedAt') { $o['StartedAt'] = [int64]$e.startedAt }
        if (Get-NvHas $e 'cwd') { $o['Cwd'] = ([string]$e.cwd).Replace('{D}', [string]$Ctx.Dir) }
        $out.Add([pscustomobject]$o)
    }
    return , $out.ToArray()
}

function Invoke-NvChatIdle($In, [string]$Name) {
    $dir = Enter-NvData ('ci' + (Get-NvIdleKey $Name))
    $cwd = ([string]$In.cwd).Replace('{D}', $dir)
    $cfg = Join-Path $dir 'h'
    $envHome = if ([string]$In.envHome -eq 'env') { Join-Path $dir 'e' } else { $cfg }
    $ctx = @{ Dir = $dir; Cwd = $cwd; Cfg = $cfg; Env = $envHome; Slug = (Get-ChatSlug $cwd) }
    $was = @{ Home = $script:ChatClaudeHome }
    try {
        $script:ChatClaudeHome = $envHome
        $script:ChatIndexCache = $null
        $script:ChatIndexStamp = $null
        Write-NvIdleFiles $In $ctx
        Write-NvIdleIndex $In $ctx
        Write-NvIdleRegistry $In $ctx
        $live = Get-NvIdleLive $In $ctx
        $except = ''
        if ($null -ne $In.except) {
            $except = Get-NvIdlePath $In.except $ctx
            if ((Get-NvHas $In.except 'upper') -and $In.except.upper) { $except = $except.ToUpperInvariant() }
        }
        # the zone's block answers in a holder: its answer may be $null
        $held = Use-NvTimeZone ([string]$In.zone) {
            Use-NvClock ([string]$In.now) {
                @{ v = (Test-ChatIdle -Seconds ([int]$In.seconds) -Cwd $cwd -Except $except -ConfigDir $cfg -Live $live) }
            }
        }
        return [ordered]@{ idle = $held.v }
    }
    finally {
        $script:ChatClaudeHome = $was.Home
        $script:ChatIndexCache = $null
        $script:ChatIndexStamp = $null
    }
}

Register-NvVector -Name 'chat-idle' -About 'Test-ChatIdle (src/chatrm.ps1) over a made project: its index, transcripts, registry and the live list, with Get-ChatLastWritten, Test-ChatWrittenSince and Test-ChatTranscriptBusy under it, the cwd-less registry branch included - true, false or null. Rust: live::chatidle::chat_idle' -Cases {
    $S = $script:NvIdleSid
    $S2 = $script:NvIdleSid2
    $mk = { param([string]$N, $Over) [ordered]@{ name = $N; input = (New-NvIdleInput $Over) } }
    $ent = { param([int]$P, [string]$Sid, [string]$Status = 'idle', $Over = $null) New-NvIdleEntry $P $Sid $Status $Over }
    $own = '{D}\p'
    # a turn that ended after a background start, as a file of lines
    $bgLines = { param([string]$Kind = 'workflow', [string]$Entrypoint = 'claude-vscode', [string]$At = '04:20:00') @((Get-NvIdleUser '03:50:00'), (Get-NvIdleBg $At $Kind $Entrypoint), (Get-NvIdleReply '04:30:00')) }
    # a file written just now by a turn that has not ended
    $hot = { param([string]$At = '@', [string]$Name = '') New-NvIdleFile $At $Name @((Get-NvIdleUser '04:59:40'), (Get-NvIdleReply '04:59:50' 'tool_use')) '04:59:50' }

    & $mk 'idle: the turn ended an hour ago' ([ordered]@{})
    & $mk 'no index: cannot tell' ([ordered]@{ index = @() })
    & $mk 'a session with nothing out' ([ordered]@{ live = @((& $ent 4000001 $S)) })
    & $mk 'a busy session' ([ordered]@{ live = @((& $ent 4000001 $S 'busy')) })
    & $mk 'a waiting session' ([ordered]@{ live = @((& $ent 4000001 $S 'waiting')) })
    & $mk 'a busy session, its id in another case' ([ordered]@{ live = @((& $ent 4000001 $S.ToUpperInvariant() 'busy')) })
    & $mk 'a busy session, its status in another case' ([ordered]@{ live = @((& $ent 4000001 $S 'BUSY')) })

    # the cwd-less branch: a chat of live whose transcript is not among the files
    & $mk 'busy, its transcript not among the files, its cwd given' ([ordered]@{ live = @((& $ent 4000002 $S2 'busy' ([ordered]@{ cwd = $own }))) })
    & $mk 'busy, its transcript not among the files, its cwd in the registry' ([ordered]@{ live = @((& $ent 4000002 $S2 'busy')); registry = @([ordered]@{ pid = 4000010; sid = $S2; cwd = $own }) })
    & $mk 'busy, its cwd nowhere: cannot tell' ([ordered]@{ live = @((& $ent 4000002 $S2 'busy')) })
    & $mk 'busy, a registry entry that names no cwd: cannot tell' ([ordered]@{ live = @((& $ent 4000002 $S2 'busy')); registry = @([ordered]@{ pid = 4000010; sid = $S2 }) })
    & $mk 'waiting, its cwd nowhere: cannot tell' ([ordered]@{ live = @((& $ent 4000002 $S2 'waiting')) })
    & $mk 'busy in another project' ([ordered]@{ live = @((& $ent 4000002 $S2 'busy' ([ordered]@{ cwd = '{D}\other' }))) })
    & $mk 'busy in this project, its cwd in another case' ([ordered]@{ live = @((& $ent 4000002 $S2 'busy' ([ordered]@{ cwd = '{D}\P' }))) })
    & $mk 'idle, its cwd nowhere' ([ordered]@{ live = @((& $ent 4000002 $S2)) })
    & $mk 'idle, its cwd given, no transcript anywhere' ([ordered]@{ live = @((& $ent 4000002 $S2 'idle' ([ordered]@{ cwd = $own }))) })
    $c2 = { param([string]$At = 'c@', $Lines = $null, [string]$Mtime = '04:30:00') New-NvIdleFile $At ($S2 + '.jsonl') $Lines $Mtime }
    $c2Bg = @((Get-NvIdleUser '03:50:00' $S2), (Get-NvIdleBg '04:20:00'), (Get-NvIdleReply '04:30:00'))
    & $mk 'idle, found under the Claude home, work out' ([ordered]@{ envHome = 'env'; files = @((New-NvIdleFile), (& $c2 'c@' $c2Bg)); live = @((& $ent 4000002 $S2 'idle' ([ordered]@{ cwd = $own }))) })
    & $mk 'idle, found under the Claude home, its cwd in the registry' ([ordered]@{ envHome = 'env'; files = @((New-NvIdleFile), (& $c2 'c@' $c2Bg)); live = @((& $ent 4000002 $S2)); registry = @([ordered]@{ pid = 4000010; sid = $S2; cwd = $own }) })
    & $mk 'idle, found under the Claude home, the work reported back' ([ordered]@{ envHome = 'env'; files = @((New-NvIdleFile), (& $c2 'c@' @((Get-NvIdleUser '03:50:00' $S2), (Get-NvIdleBg '04:20:00'), (Get-NvIdleNote '04:25:00'), (Get-NvIdleReply '04:30:00')))); live = @((& $ent 4000002 $S2 'idle' ([ordered]@{ cwd = $own }))) })
    & $mk 'idle, found in another project folder of the Claude home' ([ordered]@{ envHome = 'env'; files = @((New-NvIdleFile), (& $c2 'c:zz-other' $c2Bg)); live = @((& $ent 4000002 $S2 'idle' ([ordered]@{ cwd = $own }))) })
    & $mk 'idle, found under the Claude home, untouched since it started' ([ordered]@{ envHome = 'env'; files = @((New-NvIdleFile), (& $c2 'c@' $c2Bg)); live = @((& $ent 4000002 $S2 'idle' ([ordered]@{ cwd = $own; startedAt = (Get-NvIdleMs '2026-12-04T04:40:00.000Z') }))) })

    # background work
    & $mk 'a background workflow out since the start' ([ordered]@{ files = @((New-NvIdleFile '@' '' (& $bgLines) '04:30:00')); live = @((& $ent 4000001 $S)) })
    & $mk 'a background agent out since the start' ([ordered]@{ files = @((New-NvIdleFile '@' '' (& $bgLines 'agent') '04:30:00')); live = @((& $ent 4000001 $S)) })
    & $mk 'a background workflow that reported back' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), (Get-NvIdleBg '04:20:00'), (Get-NvIdleNote '04:25:00'), (Get-NvIdleReply '04:30:00')) '04:30:00')); live = @((& $ent 4000001 $S)) })
    & $mk 'a background workflow started before the process' ([ordered]@{ files = @((New-NvIdleFile '@' '' (& $bgLines 'workflow' 'claude-vscode' '02:00:00') '04:30:00')); live = @((& $ent 4000001 $S)) })
    & $mk 'a background workflow, the file untouched since the process started' ([ordered]@{ files = @((New-NvIdleFile '@' '' (& $bgLines 'workflow' 'claude-vscode' '03:55:00') '04:00:00')); live = @((& $ent 4000001 $S 'idle' ([ordered]@{ startedAt = (Get-NvIdleMs '2026-12-04T04:30:00.000Z') }))) })
    & $mk 'a background workflow, the process start unknown' ([ordered]@{ files = @((New-NvIdleFile '@' '' (& $bgLines 'workflow' 'claude-vscode' '02:00:00') '04:30:00')); live = @((& $ent 4000001 $S 'idle' ([ordered]@{ startedAt = $null }))) })
    & $mk 'a print-mode run''s workflow, no print-mode process of the chat' ([ordered]@{ files = @((New-NvIdleFile '@' '' (& $bgLines 'workflow' 'sdk-cli') '04:30:00')); live = @((& $ent 4000001 $S)) })
    & $mk 'a print-mode run''s workflow, a print-mode process of the chat alive' ([ordered]@{ files = @((New-NvIdleFile '@' '' (& $bgLines 'workflow' 'sdk-cli') '04:30:00')); live = @((& $ent 4000001 $S), (& $ent 4000003 $S 'idle' ([ordered]@{ kind = 'print' }))) })
    & $mk 'a print-mode run''s workflow, an sdk-cli process of the chat alive' ([ordered]@{ files = @((New-NvIdleFile '@' '' (& $bgLines 'workflow' 'sdk-cli') '04:30:00')); live = @((& $ent 4000001 $S), (& $ent 4000003 $S 'idle' ([ordered]@{ entrypoint = 'sdk-cli' }))) })
    & $mk 'a print-mode run''s workflow, the print-mode process of another chat' ([ordered]@{ files = @((New-NvIdleFile '@' '' (& $bgLines 'workflow' 'sdk-cli') '04:30:00')); live = @((& $ent 4000001 $S), (& $ent 4000003 $S2 'idle' ([ordered]@{ kind = 'print' }))) })

    # what the files say
    & $mk 'written within the seconds' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '04:59:00'), (Get-NvIdleReply '04:59:30')) '04:59:30')) })
    & $mk 'touched with no record: stays idle' ([ordered]@{ files = @((New-NvIdleFile '@' '' $null '04:59:30')) })
    & $mk 'a record time past the file''s is capped at it' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '2026-12-04T05:30:00.000Z')) '04:30:00')) })
    & $mk 'written exactly at the cut' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '04:58:00'), (Get-NvIdleReply '04:59:00')) '04:59:00')) })
    & $mk 'written one second inside the cut' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '04:58:00'), (Get-NvIdleReply '04:59:01')) '04:59:01')) })
    & $mk 'a wider window reaches back' ([ordered]@{ seconds = 600; files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '04:54:00'), (Get-NvIdleReply '04:55:00')) '04:55:00')) })
    & $mk 'the default window does not' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '04:54:00'), (Get-NvIdleReply '04:55:00')) '04:55:00')) })
    & $mk 'mid-turn: a tool_use last' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '04:00:00' 'tool_use')))) })
    & $mk 'mid-turn: a user record last' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleReply '03:50:00'), (Get-NvIdleUser '04:00:00')))) })
    & $mk 'mid-turn: the stop reason in upper case' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '04:00:00' 'TOOL_USE')))) })
    & $mk 'an unknown type with a message last: idle' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '03:55:00' 'tool_use'), '{"type":"system","message":{"level":"info"}}'))) })
    & $mk 'an assistant record whose message is empty is skipped' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), '{"type":"assistant","message":"","timestamp":"2026-12-04T04:00:00.000Z"}'))) })
    & $mk 'a line that does not parse is skipped' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), 'not json at all'))) })
    & $mk 'records with no message trail the turn' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), '{"type":"ai-title","aiTitle":"a chat"}', '{"type":"mode","mode":"plan"}'))) })
    & $mk 'an upper-case .JSONL transcript, mid-turn' ([ordered]@{ files = @((New-NvIdleFile '@' ($S + '.JSONL') @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '04:00:00' 'tool_use')))) })
    & $mk 'a busy session whose transcript is an upper-case .JSONL' ([ordered]@{ files = @((New-NvIdleFile '@' ($S + '.JSONL'))); live = @((& $ent 4000001 $S 'busy')) })
    & $mk 'older than 12 hours is not opened' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '2026-12-03T15:50:00.000Z'), (Get-NvIdleReply '2026-12-03T16:00:00.000Z' 'tool_use')) '2026-12-03T16:30:00.000Z')) })
    & $mk 'just inside 12 hours is' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '2026-12-03T17:20:00.000Z'), (Get-NvIdleReply '2026-12-03T17:30:00.000Z' 'tool_use')) '2026-12-03T17:30:00.000Z')) })
    & $mk 'a byte-order mark at the head' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleReply '04:00:00' 'tool_use')) '04:00:00' ([ordered]@{ bom = $true }))) })
    & $mk 'CRLF line ends' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '04:00:00' 'tool_use')) '04:00:00' ([ordered]@{ crlf = $true }))) })
    & $mk 'a long transcript: the tail decides, mid-turn' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '04:00:00' 'tool_use')) '04:00:00' ([ordered]@{ pad = 400 }))) })
    & $mk 'a long transcript: the tail decides, ended' ([ordered]@{ files = @((New-NvIdleFile '@' '' @((Get-NvIdleReply '03:50:00' 'tool_use'), (Get-NvIdleReply '04:00:00')) '04:00:00' ([ordered]@{ pad = 400 }))) })

    # except
    & $mk 'a hot transcript, except none' ([ordered]@{ files = @((& $hot)) })
    & $mk 'except: that transcript, exactly' ([ordered]@{ files = @((& $hot)); except = [ordered]@{ at = '@'; name = ''; upper = $false } })
    & $mk 'except: that transcript, in another case' ([ordered]@{ files = @((& $hot)); except = [ordered]@{ at = '@'; name = ''; upper = $true } })
    & $mk 'except: another file' ([ordered]@{ files = @((& $hot)); except = [ordered]@{ at = '@'; name = 'other.jsonl'; upper = $false } })
    & $mk 'except leaves what a busy session says' ([ordered]@{ files = @((& $hot)); live = @((& $ent 4000001 $S 'busy')); except = [ordered]@{ at = '@'; name = ''; upper = $false } })

    # the project's files
    $side = { param([string]$Name) New-NvIdleFile '@' $Name @('{}') '04:59:50' }
    & $mk 'a .json sidecar written just now' ([ordered]@{ files = @((New-NvIdleFile), (& $side 'meta.json')) })
    & $mk 'a .txt written just now' ([ordered]@{ files = @((New-NvIdleFile), (& $side 'notes.txt')) })
    & $mk 'a sidecar written long ago' ([ordered]@{ files = @((New-NvIdleFile), (New-NvIdleFile '@' 'meta.json' @('{}') '03:00:00')) })
    & $mk 'a renamed project: the index folder is gone' ([ordered]@{ index = @((New-NvIdleRow 'e:old')) })
    & $mk 'a renamed project: the index folder is gone, mid-turn' ([ordered]@{ index = @((New-NvIdleRow 'e:old')); files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '04:00:00' 'tool_use')))) })
    & $mk 'no row in the project: every row''s folder, a recent write' ([ordered]@{ index = @((New-NvIdleRow 'e:other' '' 'other-project')); files = @((& $hot 'e:other' 'x.jsonl')) })
    & $mk 'a row in the project: only its folders' ([ordered]@{ index = @((New-NvIdleRow), (New-NvIdleRow 'e:other' '' 'other-project')); files = @((New-NvIdleFile), (& $hot 'e:other' 'x.jsonl')) })
    & $mk 'index folders that differ only in case' ([ordered]@{ index = @((New-NvIdleRow 'e:Dir'), (New-NvIdleRow 'e:dir')); files = @((& $hot 'e:Dir' 'x.jsonl')) })
    $dupBg = New-NvIdleFile 'e:yy' '' (& $bgLines) '04:30:00'
    $dupOld = New-NvIdleFile 'e:zz'
    & $mk 'one id in two folders: the last wins, ended' ([ordered]@{ index = @((New-NvIdleRow 'e:yy'), (New-NvIdleRow 'e:zz')); files = @($dupBg, $dupOld); live = @((& $ent 4000001 $S 'idle' ([ordered]@{ startedAt = (Get-NvIdleMs '2026-12-04T04:10:00.000Z') }))) })
    $dupBg2 = New-NvIdleFile 'e:zz' '' (& $bgLines) '04:30:00'
    $dupOld2 = New-NvIdleFile 'e:yy'
    & $mk 'one id in two folders: the last wins, work out' ([ordered]@{ index = @((New-NvIdleRow 'e:yy'), (New-NvIdleRow 'e:zz')); files = @($dupOld2, $dupBg2); live = @((& $ent 4000001 $S 'idle' ([ordered]@{ startedAt = (Get-NvIdleMs '2026-12-04T04:10:00.000Z') }))) })
    & $mk 'CLAUDE_CONFIG_DIR apart from the Claude home' ([ordered]@{ envHome = 'env' })
    & $mk 'CLAUDE_CONFIG_DIR apart from the Claude home, mid-turn' ([ordered]@{ envHome = 'env'; files = @((New-NvIdleFile '@' '' @((Get-NvIdleUser '03:50:00'), (Get-NvIdleReply '04:00:00' 'tool_use')))) })
} -Expect {
    param($In, $Name)
    Invoke-NvChatIdle $In $Name
}
