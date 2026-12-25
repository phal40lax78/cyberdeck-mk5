# tests/vectors/run-live.ps1: native/vectors/run-live.json.
# What the post-run reads of the
# live chats: the transcript's last turn, whether a prompt landed, the late
# window, the new chat's path and title, the chat listed again, and what the
# run's end asks of Show-ChatFresh. Read by
# native/crates/chatq-core/tests/run_live_vectors.rs, which gives
# chatq_core::{transcript, runlive} the same inputs. input.kind:
#
#   turn     the real Get-ChatqLastTurn of input.file -> {uuid, limit,
#            overloaded, resetsMs, atMs, cwd, kind, text, stopReason}, null, or
#            {error} ('cast' or 'range'). input.absent: no file.
#   landed   the real Test-ChatqPromptLanded of input.file, input.prompt,
#            input.since (a stamp or null), input.provider (input.mode: file,
#            absent or empty path) -> {landed}.
#   listed   the real Repair-ChatListed of input.file, input.sid and
#            input.live (entries {sessionId, status, kind, entrypoint}) ->
#            {result, grew (bytes added), tail (the file's last 140 chars),
#            mtimeKept}. input.absent: no file.
#   path     the real Update-ChatqNewChatPath of input.job (provider,
#            sessionId, cwd, kind; home null or 'custom'; path null, 'missing'
#            or 'file:<id>'), the transcripts input.files written under the
#            Claude home or, with `under`, 'custom' -> {changed, path (from
#            the data folder, with '/'), group}.
#   adopt    the real Set-ChatqAgyChat of input.job (provider, sessionId, kind;
#            path null or a name under the data folder) and input.session, with
#            the Antigravity home the case's `agy/` -> {changed, sessionId,
#            path (from the data folder, with '/')}.
#   title    the real Update-ChatqHeldTitle of input.job (titleHeld, provider,
#            sessionId, title; path 'file:<id>' or 'missing' or null), the
#            transcript input.file, input.marks (data/held-titles.json before,
#            null for none) -> {returned, title, titleHeld, marks (the file's
#            sessionIds and titles after, null for no file)}.
#   window   the late window's test of Complete-ChatqJobRun, copied here from
#            src/watcher.ps1 (it is inline there), over input.entries
#            (sessionId, kind, entrypoint, startedAtMs or a pid with no
#            process) at input.runStart -> {late}.
#   quiet    Get-ChatqQuietMinutes, the `-Seconds` and `-Away` of the run's
#            Show-ChatFresh and the rest of its arguments, over input.cfg,
#            input.idle (Get-ChatqIdleSeconds stood in for: a number or null),
#            input.job, input.handover and input.hostPids -> {quiet, seconds,
#            away, auto, pids, jobId} or {error}.
#   show     which of Show-ChatFresh and Write-ChatReloadRequest the run's end
#            makes (the conditions copied from src/watcher.ps1) over
#            input.wasLive, byStop, wasCancelled, outKind and input.job (kind,
#            newOffered, path null, 'file:<id>' or 'missing') -> {show}.
#   hold     the real Get-ChatShowHold of input.sid at input.now, over the files
#            data/reload-request (input.reload), data/open-request (input.open)
#            and data/run-state (input.runState), each the text written or null
#            for no file, the files input.runStates (name -> text) in
#            data/run-states, where there are any, and input.holdSeconds (a
#            number) -> {untilMs}.
#   autohold the real Get-ChatqAutoHold of input.job at input.now over
#            input.entries (as window's), the marker input.marker (text or
#            null) written as data/auto/<input.markerFile>.json -> {untilMs}.
#   terminal the real Test-ChatqAutoTerminal of input.job over input.entries
#            -> {terminal}.
#   action   the real Resolve-ChatqLiveAction of input.job (provider,
#            sessionId, path null, 'missing' or 'file:<id>') over input.entries
#            at input.now, the transcript input.file, the files input.extra
#            under its session folder ({rel, mtime, lines}), data/config.json
#            input.config (null for none) and the shell count under each pid,
#            input.shells ({"<pid>": n or null}), as ChatShellChildSeam gives
#            it -> {action (lower case: callers compare it blind), livePids,
#            why, sinceMs, note, shellOnly, beside}.
#
# The world: the zone Korea Standard Time (+9), an empty data/ of the case's
# own with the Claude home `claude/` and the other `custom/` in it. A file is
# lines joined by input eol (LF unless said), after a BOM when input.bom, a
# line a string or a recipe {head, repeat, count, tail}.

$script:NvRlZone = 'Korea Standard Time'
$script:NvRlId = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0001'

function Get-NvRlLine($L) {
    if ($L -is [string]) { return $L }
    return ([string]$L.head) + ([string]$L.repeat * [int]$L.count) + ([string]$L.tail)
}

function New-NvRlFile([string]$Id, $Lines, $Extra = $null) {
    $f = [ordered]@{ id = $Id; lines = @($Lines); mtime = '2026-10-15T01:00:00Z' }
    if ($Extra) { foreach ($k in $Extra.Keys) { $f[$k] = $Extra[$k] } }
    return $f
}

function Get-NvRlPath([string]$Data, $F) {
    $under = if ($F.PSObject.Properties['under']) { [string]$F.under } else { 'claude' }
    $dirName = if ($F.PSObject.Properties['dir']) { [string]$F.dir } else { 'D--work-proj' }
    return (Join-Path (Join-Path (Join-Path (Join-Path $Data $under) 'projects') $dirName) "$($F.id).jsonl")
}

function Write-NvRlFile([string]$Data, $F) {
    $utf8 = New-Object System.Text.UTF8Encoding $false
    $p = Get-NvRlPath $Data $F
    $dir = Split-Path $p -Parent
    $null = New-Item -ItemType Directory -Path $dir -Force
    $eol = if ($F.PSObject.Properties['eol']) { [string]$F.eol } else { "`n" }
    $text = if (@($F.lines).Count) { (@(@($F.lines) | ForEach-Object { Get-NvRlLine $_ }) -join $eol) + $eol } else { '' }
    if ($F.PSObject.Properties['noFinalEol'] -and $F.noFinalEol -and $text.EndsWith($eol)) { $text = $text.Substring(0, $text.Length - $eol.Length) }
    $bytes = $utf8.GetBytes($text)
    if ($F.PSObject.Properties['bom'] -and $F.bom) { $bytes = [byte[]](@(0xEF, 0xBB, 0xBF) + $bytes) }
    [IO.File]::WriteAllBytes($p, $bytes)
    [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$F.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    if ($F.PSObject.Properties['sidecar']) {
        $sd = Join-Path $dir ([string]$F.id)
        $null = New-Item -ItemType Directory -Path $sd -Force
        [IO.File]::WriteAllText((Join-Path $sd 'custom-title.json'), [string]$F.sidecar, $utf8)
    }
    return $p
}

function Get-NvRlMs($When) {
    if ($null -eq $When) { return $null }
    return [int64](ConvertTo-ChatOverlayMs $When)
}

function Get-NvRlErr([string]$Message) {
    if ($Message -match '^Cannot convert') { return 'cast' }
    if ($Message -match 'Valid values are between') { return 'range' }
    return $Message
}

function Get-NvRlRel([string]$Data, [string]$Path) {
    if ($Path.StartsWith($Data, [StringComparison]::OrdinalIgnoreCase)) { return ($Path.Substring($Data.Length).TrimStart('\', '/') -replace '\\', '/') }
    return $Path
}

function Resolve-NvRlJobPath([string]$Data, $Spec) {
    # a job's path: none, a file that is not there, or one the case wrote
    if ($null -eq $Spec) { return $null }
    $s = [string]$Spec
    if ($s -eq 'missing') { return (Join-Path (Join-Path (Join-Path (Join-Path $Data 'claude') 'projects') 'D--work-proj') 'gone.jsonl') }
    return (Get-NvRlPath $Data ([pscustomobject]@{ id = $s.Substring(5) }))
}

function Use-NvRlWorld([string]$Case, [scriptblock]$Block) {
    $data = Enter-NvData $Case
    $null = New-Item -ItemType Directory -Path (Join-Path (Join-Path $data 'claude') 'projects') -Force
    $was = $script:ChatClaudeHome
    $script:ChatClaudeHome = Join-Path $data 'claude'
    try { return (& $Block $data) }
    finally { $script:ChatClaudeHome = $was }
}

function Get-NvRlEntries($Entries) {
    # registry entries as Get-ChatqLiveSessions makes them
    foreach ($e in @($Entries)) {
        $o = [ordered]@{ SessionId = [string]$e.sessionId; Status = [string]$e.status; Kind = [string]$e.kind; Entrypoint = [string]$e.entrypoint; Pid = [int]$e.pid }
        if ($e.PSObject.Properties['startedAtMs']) { $o['StartedAt'] = [int64]$e.startedAtMs }
        [pscustomobject]$o
    }
}

Register-NvVector -Name 'run-live' -About 'What the post-run reads of the live chats (src/queue.ps1, src/live-chats.ps1, src/alerts.ps1, src/watcher.ps1). input.kind: turn (Get-ChatqLastTurn of file) -> {uuid, limit, overloaded, resetsMs, atMs, cwd, kind, text, stopReason}, null or {error}; landed (Test-ChatqPromptLanded of file, prompt, since, provider, mode) -> {landed}; listed (Repair-ChatListed of file, sid, live) -> {result, grew, tail, mtimeKept}; path (Update-ChatqNewChatPath of job over files) -> {changed, path, group}; title (Update-ChatqHeldTitle of job over file and marks) -> {returned, title, titleHeld, marks}; window (the late window of Complete-ChatqJobRun, copied) -> {late}; quiet (Get-ChatqQuietMinutes, the -Seconds, -Away, -Auto, -HandoverPids and -JobId of the run''s Show-ChatFresh) -> {quiet, seconds, away, auto, pids, jobId} or {error}; show (the choice the run''s end makes between Show-ChatFresh and Write-ChatReloadRequest, copied) -> {show}; hold (Get-ChatShowHold over the request files and run-state) -> {untilMs}; autohold (Get-ChatqAutoHold over the marker and entries) -> {untilMs}; terminal (Test-ChatqAutoTerminal) -> {terminal}; action (Resolve-ChatqLiveAction over entries, the transcript, its session folder, config and the shell seam) -> {action, livePids, why, sinceMs, note, shellOnly, beside}. The zone is Korea Standard Time. Rust: transcript, runlive and prelive' -Cases {
    $id = $script:NvRlId
    $ts = '2026-10-15T03:00:10.000Z'
    $user = { param($t, $at = $ts, $x = '') '{"type":"user"' + $(if ($at) { ',"timestamp":"' + $at + '"' } else { '' }) + $x + ',"cwd":"D:\\work\\proj","message":{"role":"user","content":"' + $t + '"}}' }
    $userList = { param($t, $at = $ts) '{"type":"user","timestamp":"' + $at + '","message":{"role":"user","content":[{"type":"text","text":"' + $t + '"}]}}' }
    $asst = { param($t, $x = '', $at = $ts) '{"type":"assistant","uuid":"a-1","timestamp":"' + $at + '"' + $x + ',"message":{"role":"assistant","content":[{"type":"text","text":"' + $t + '"}]}}' }
    $codex = { param($t, $at = $ts, $marker = '"role":"user"') '{"timestamp":"' + $at + '","type":"response_item","payload":{"type":"message",' + $marker + ',"content":[{"type":"input_text","text":"' + $t + '"}]}}' }
    # the keys in ordinal order: a hashtable's own order differs by edition
    $mk = { param($n, $k, $f) $i = [ordered]@{ kind = $k }; $keys = [string[]]@($f.Keys); [Array]::Sort($keys, [StringComparer]::Ordinal); foreach ($x in $keys) { $i[$x] = $f[$x] }; [ordered]@{ name = $n; input = $i } }
    $file = { param($lines, $extra = $null) New-NvRlFile $id $lines $extra }
    # Antigravity's USER_INPUT step: the prompt inside <USER_REQUEST>, the metadata after it dropped
    $agyIn = { param($t, $at = $ts, $marker = '"type":"USER_INPUT"', $wrap = $true)
        '{"step_index":0,' + $marker + ',"status":"DONE","created_at":"' + $at + '","content":"' + $(if ($wrap) { '<USER_REQUEST>\n' + $t + '\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current time is now.\n</ADDITIONAL_METADATA>' } else { $t }) + '"}' }

    # --- turn: Get-ChatqLastTurn -------------------------------------------------
    $hit = 'You''ve hit your limit'
    $lim = ',"isApiErrorMessage":true,"error":"rate_limit"'
    $turn = { param($n, $lines, $extra = $null) & $mk "turn: $n" 'turn' @{ file = (& $file $lines $extra) } }
    & $turn 'a user prompt, then the limit message' @((& $user 'fix it'), (& $asst $hit $lim))
    & $turn 'the limit by its words alone' @((& $asst $hit ',"isApiErrorMessage":true'))
    & $turn 'the limit by its error alone' @((& $asst 'x' ',"error":"rate_limit"'))
    & $turn 'a 529 by its status' @((& $asst 'busy' ',"isApiErrorMessage":true,"apiErrorStatus":529'))
    & $turn 'a 529 by its words' @((& $asst 'API Error: 529 overloaded_error' ',"isApiErrorMessage":true'))
    & $turn 'a 4xx status is no 529' @((& $asst 'bad' ',"isApiErrorMessage":true,"apiErrorStatus":400'))
    & $turn 'the reset time' @((& $asst $hit ($lim + ',"quotaLimits":{"resetsAt":1792000000}')))
    & $turn 'a reset time out of range' @((& $asst $hit ($lim + ',"quotaLimits":{"resetsAt":99999999999999}')))
    & $turn 'a reset time that is no number' @((& $asst $hit ($lim + ',"quotaLimits":{"resetsAt":"soon"}')))
    & $turn 'a sidechain record is passed over' @((& $user 'a'), (& $asst 'x' ',"isSidechain":true'))
    $note = { param($o = '{"kind":"task-notification"}') & $user '<task-notification>' $ts (',"uuid":"tn-1","origin":' + $o) }
    & $turn 'a task-notification line after the limit message is passed over' @((& $user 'fix it'), (& $asst $hit $lim), (& $note))
    & $turn 'a task-notification line after a reply is passed over' @((& $user 'a'), (& $asst 'done' ',"x":1'), (& $note))
    & $turn 'a task-notification line alone is no turn' @((& $note))
    & $turn 'a task-notification kind in capitals is passed over' @((& $asst $hit $lim), (& $note '{"kind":"Task-Notification"}'))
    & $turn 'a human origin is a turn' @((& $asst $hit $lim), (& $note '{"kind":"human"}'))
    & $turn 'an origin that is a string is a turn' @((& $asst $hit $lim), (& $note '"task-notification"'))
    & $turn 'state lines after the turn are passed over' @((& $asst 'done' ',"x":1'), '{"type":"ai-title","aiTitle":"T"}', '{"type":"last-prompt","lastPrompt":"p"}')
    & $turn 'no record with a message' @('{"type":"ai-title","aiTitle":"T"}')
    & $turn 'an empty file' @()
    & $turn 'the cwd of the record' @((& $user 'a' $ts))
    & $turn 'the cwd from an earlier record' @((& $user 'a'), (& $asst 'x'))
    & $turn 'a BOM before the first line' @((& $asst $hit $lim)) @{ bom = $true }
    & $turn 'CRLF line ends' @((& $user 'a'), (& $asst $hit $lim)) @{ eol = "`r`n" }
    & $turn 'no final line end' @((& $user 'a'), (& $asst $hit $lim)) @{ noFinalEol = $true }
    & $turn 'a timestamp that is no time' @((& $asst 'x' '' 'never'))
    & $turn 'a record that is not JSON' @((& $asst $hit $lim), 'not json "message":')
    & $turn 'the message past 64 KB from the end' @((& $asst $hit $lim), [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 70000; tail = '"}' })
    & $turn 'the message past 256 KB from the end' @((& $asst $hit $lim), [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 300000; tail = '"}' })
    & $mk 'turn: a file that is not there' 'turn' @{ absent = $true; file = (& $file @()) }

    # --- landed: Test-ChatqPromptLanded ------------------------------------------
    $landed = { param($n, $lines, $prompt, $since = $null, $provider = 'claude', $extra = $null, $mode = 'file', $zoneIn = $null)
        $f = @{ file = (& $file $lines $extra); prompt = $prompt; since = $since; provider = $provider; mode = $mode }
        if ($zoneIn) { foreach ($k in $zoneIn.Keys) { $f[$k] = $zoneIn[$k] } }
        & $mk "landed: $n" 'landed' $f }
    $since = '2026-10-15T03:00:00.000Z'
    & $landed 'the same prompt' @((& $user 'fix the build')) 'fix the build'
    & $landed 'a prompt that begins the record' @((& $user 'fix the build now please')) 'fix the build'
    & $landed 'another prompt' @((& $user 'something else')) 'fix the build'
    & $landed 'white space as one space' @((& $user 'fix   the\tbuild')) "fix the`nbuild"
    & $landed 'the first 60 characters only' @((& $user (('a' * 60) + ' and the rest'))) (('a' * 60) + ' differs')
    & $landed 'a record longer than the prompt' @((& $user 'fix')) 'fix the build'
    & $landed 'text parts as a list' @((& $userList 'fix the build')) 'fix the build'
    & $landed 'a tool result is no prompt' @('{"type":"user","timestamp":"' + $ts + '","message":{"role":"user","content":[{"type":"tool_result","content":"fix the build"}]}}') 'fix the build'
    & $landed 'a meta record counts' @((& $user 'fix the build' $ts ',"isMeta":true')) 'fix the build'
    & $landed 'written after the start' @((& $user 'fix the build' '2026-10-15T03:00:30.000Z')) 'fix the build' $since
    & $landed 'written before the start' @((& $user 'fix the build' '2026-10-15T02:00:00.000Z')) 'fix the build' $since
    & $landed 'written 5 s before the start' @((& $user 'fix the build' '2026-10-15T02:59:55.000Z')) 'fix the build' $since
    & $landed 'written 6 s before the start' @((& $user 'fix the build' '2026-10-15T02:59:54.000Z')) 'fix the build' $since
    & $landed 'no time on the record, a start given' @((& $user 'fix the build' '')) 'fix the build' $since
    & $landed 'no time on the record, no start' @((& $user 'fix the build' '')) 'fix the build'
    & $landed 'a time that is no time, a start given' @((& $user 'fix the build' 'never')) 'fix the build' $since
    & $landed 'a start that is no time' @((& $user 'fix the build')) 'fix the build' 'never'
    & $landed 'a start with an offset' @((& $user 'fix the build' '2026-10-15T12:00:30.000+09:00')) 'fix the build' '2026-10-15T12:00:00.000+09:00'
    # the floor is compared on wall times, as two DateTimes: across a clock change
    # the instants and the wall times disagree (zone, change, before, after as stamps.ps1)
    $spring = @{ zone = 'Pacific Standard Time'; change = '2026-03-08T10:00:00Z'; before = -480; after = -420 }
    $fall = @{ zone = 'Pacific Standard Time'; change = '2026-11-01T09:00:00Z'; before = -420; after = -480 }
    & $landed 'written 2 s before the start by the clock, an hour before it by the wall, across a spring change' @((& $user 'fix the build' '2026-03-08T09:59:58.000Z')) 'fix the build' '2026-03-08T10:00:02.000Z' 'claude' $null 'file' $spring
    & $landed 'written 40 min before the start by the clock, after it by the wall, across a fall change' @((& $user 'fix the build' '2026-11-01T08:30:00.000Z')) 'fix the build' '2026-11-01T09:10:00.000Z' 'claude' $null 'file' $fall
    $many = @(1..45 | ForEach-Object { & $user "prompt $_" })
    & $landed 'the 40th from the end' $many 'prompt 6'
    & $landed 'the 41st from the end' $many 'prompt 5'
    & $landed 'the first prompt of a long chat' $many 'prompt 1'
    & $landed 'a line that is not JSON is passed over' @((& $user 'fix the build'), '{"type":"user" broken') 'fix the build'
    & $landed 'a BOM before the first line' @((& $user 'fix the build')) 'fix the build' $null 'claude' @{ bom = $true }
    & $landed 'CRLF line ends' @((& $user 'one'), (& $user 'fix the build')) 'fix the build' $null 'claude' @{ eol = "`r`n" }
    & $landed 'a prompt of white space only' @((& $user 'x')) ' '
    & $landed 'no prompt' @((& $user 'x')) ''
    & $landed 'no file at the path' @() 'x' $null 'claude' $null 'absent'
    & $landed 'no path' @() 'x' $null 'claude' $null 'empty'
    & $landed 'a 4-byte character in the prompt' @((& $user ("a" * 58 + [char]0xD83D + [char]0xDE00 + ' b'))) (("a" * 58) + [char]0xD83D + [char]0xDE00 + ' b')
    & $landed 'codex: the user turn' @((& $codex 'fix the build')) 'fix the build' $null 'codex'
    & $landed 'codex: inside the IDE''s wrapper' @((& $codex '# Context from my IDE\n## My request for Codex:\nfix the build')) 'fix the build' $null 'codex'
    & $landed 'codex: the spaced marker' @((& $codex 'fix the build' $ts '"role": "user"')) 'fix the build' $null 'codex'
    & $landed 'codex: another prompt' @((& $codex 'something else')) 'fix the build' $null 'codex'
    & $landed 'codex: a Claude file' @((& $user 'fix the build')) 'fix the build' $null 'codex'
    & $landed 'claude: a Codex file' @((& $codex 'fix the build')) 'fix the build'
    & $landed 'antigravity: the USER_INPUT step' @((& $agyIn 'fix the build')) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: a prompt that begins the record' @((& $agyIn 'fix the build now please')) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: a record that is only the start of the prompt is no match' @((& $agyIn 'fix')) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: another prompt' @((& $agyIn 'something else')) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: a plan run''s /plan' @((& $agyIn '/plan fix the build')) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: /plan as the prompt itself is no prompt' @((& $agyIn '/plan')) '/plan' $null 'antigravity'
    & $landed 'antigravity: the spaced marker' @((& $agyIn 'fix the build' $ts '"type": "USER_INPUT"')) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: no wrapper, the content as it is' @((& $agyIn 'fix the build' $ts '"type":"USER_INPUT"' $false)) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: the metadata only' @('{"step_index":0,"type":"USER_INPUT","status":"DONE","created_at":"' + $ts + '","content":"fix the build\n<ADDITIONAL_METADATA>\nx\n</ADDITIONAL_METADATA>"}') 'fix the build' $null 'antigravity'
    & $landed 'antigravity: white space as one space' @((& $agyIn 'fix   the\tbuild')) "fix the`nbuild" $null 'antigravity'
    & $landed 'antigravity: the first 60 characters only' @((& $agyIn (('a' * 60) + ' and the rest'))) (('a' * 60) + ' differs') $null 'antigravity'
    & $landed 'antigravity: written after the start' @((& $agyIn 'fix the build' '2026-10-15T03:00:30.000Z')) 'fix the build' $since 'antigravity'
    & $landed 'antigravity: written before the start' @((& $agyIn 'fix the build' '2026-10-15T02:00:00.000Z')) 'fix the build' $since 'antigravity'
    & $landed 'antigravity: written 5 s before the start' @((& $agyIn 'fix the build' '2026-10-15T02:59:55.000Z')) 'fix the build' $since 'antigravity'
    & $landed 'antigravity: written 6 s before the start' @((& $agyIn 'fix the build' '2026-10-15T02:59:54.000Z')) 'fix the build' $since 'antigravity'
    & $landed 'antigravity: no time on the step, a start given' @((& $agyIn 'fix the build' '')) 'fix the build' $since 'antigravity'
    & $landed 'antigravity: the stamp is read from created_at, not timestamp' @('{"type":"USER_INPUT","timestamp":"2026-10-15T03:00:30.000Z","content":"<USER_REQUEST>\nfix the build\n</USER_REQUEST>"}') 'fix the build' $since 'antigravity'
    & $landed 'antigravity: an earlier prompt, then the one asked' @((& $agyIn 'one'), (& $agyIn 'fix the build')) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: a Claude file' @((& $user 'fix the build')) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: a Codex file' @((& $codex 'fix the build')) 'fix the build' $null 'antigravity'
    & $landed 'antigravity: a model step is no prompt' @('{"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","created_at":"' + $ts + '","content":"fix the build"}') 'fix the build' $null 'antigravity'
    & $landed 'antigravity: a line that is not JSON is passed over' @((& $agyIn 'fix the build'), '{"type":"USER_INPUT" broken') 'fix the build' $null 'antigravity'
    & $landed 'antigravity: the provider in capitals' @((& $agyIn 'fix the build')) 'fix the build' $null 'Antigravity'
    & $landed 'antigravity: no file at the path' @() 'x' $null 'antigravity' $null 'absent'
    & $landed 'claude: an Antigravity file' @((& $agyIn 'fix the build')) 'fix the build'
    & $landed 'codex: an Antigravity file' @((& $agyIn 'fix the build')) 'fix the build' $null 'codex'
    # Claude Code records a slash command as tags, not the words sent
    $slashTags = '<command-message>save-resume</command-message>\n<command-name>/save-resume</command-name>\n<command-args>resume</command-args>'
    & $landed 'a slash command with arguments' @((& $user $slashTags)) '/save-resume resume'
    & $landed 'a slash command with no arguments' @((& $user '<command-message>compact</command-message>\n<command-name>/compact</command-name>\n<command-args></command-args>')) '/compact'
    & $landed 'a slash command with no args tag' @((& $user '<command-message>compact</command-message>\n<command-name>/compact</command-name>')) '/compact'
    & $landed 'a slash command, the name tag first' @((& $user '<command-name>/save-resume</command-name>\n<command-message>save-resume</command-message>\n<command-args>resume</command-args>')) '/save-resume resume'
    & $landed 'a slash command, arguments over two lines' @((& $user '<command-name>/review</command-name>\n<command-args>the card\nand more</command-args>')) '/review the card and more'
    & $landed 'a different slash command' @((& $user $slashTags)) '/save-other resume'
    & $landed 'a different argument to the slash command' @((& $user $slashTags)) '/save-resume other'
    & $landed 'a slash command prompt past 60 characters' @((& $user ('<command-name>/review</command-name>\n<command-args>' + ('x' * 70) + '</command-args>'))) ('/review ' + ('x' * 70))
    & $landed 'a slash command, a Codex prompt is not rebuilt' @((& $codex $slashTags)) '/save-resume resume' $null 'codex'

    # --- listed: Repair-ChatListed ----------------------------------------------
    $sid = $id
    $ep = { param($v) '{"type":"user","entrypoint":"' + $v + '","n":1}' }
    $fill = [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 70000; tail = '"}' }
    $live = { param($status, $kind = 'interactive', $entrypoint = 'claude-vscode', $s = $sid) @{ sessionId = $s; status = $status; kind = $kind; entrypoint = $entrypoint; pid = 4242 } }
    $listed = { param($n, $lines, $entries = @(), $extra = $null, $s = $sid, $absent = $false)
        & $mk "listed: $n" 'listed' @{ file = (& $file $lines $extra); sid = $s; live = @($entries); absent = $absent } }
    & $listed 'a chat its head lists' @((& $ep 'claude-vscode'), '{"n":2}')
    & $listed 'a chat with no entrypoint at all' @('{"type":"user","n":1}')
    & $listed 'a head that says an SDK' @((& $ep 'sdk-cli'), '{"n":2}')
    & $listed 'an SDK of another kind in the head' @((& $ep 'sdk-ts'))
    & $listed 'an SDK in capitals is no SDK' @((& $ep 'SDK-CLI'))
    & $listed 'its tail says an SDK, the head none' @($fill, (& $ep 'sdk-cli'))
    & $listed 'its tail says an SDK, no final line end' @($fill, (& $ep 'sdk-cli')) @() @{ noFinalEol = $true }
    & $listed 'its tail says an SDK, CRLF' @($fill, (& $ep 'sdk-cli')) @() @{ eol = "`r`n" }
    & $listed 'the spaced entrypoint' @($fill, '{"type":"user","entrypoint": "sdk-cli"}')
    & $listed 'the last entrypoint of the tail is the one' @($fill, (& $ep 'sdk-cli'), (& $ep 'claude-vscode'))
    & $listed 'a chat busy in a window' @($fill, (& $ep 'sdk-cli')) @((& $live 'busy'))
    & $listed 'a chat waiting in a window' @($fill, (& $ep 'sdk-cli')) @((& $live 'waiting'))
    & $listed 'a chat idle in a window' @($fill, (& $ep 'sdk-cli')) @((& $live 'idle'))
    & $listed 'busy in capitals' @($fill, (& $ep 'sdk-cli')) @((& $live 'BUSY'))
    & $listed 'busy in another chat' @($fill, (& $ep 'sdk-cli')) @((& $live 'busy' 'interactive' 'claude-vscode' 'other-id'))
    & $listed 'a print run holds it' @($fill, (& $ep 'sdk-cli')) @((& $live 'idle' 'print' 'cli'))
    & $listed 'an SDK''s entry holds it' @($fill, (& $ep 'sdk-cli')) @((& $live 'idle' 'interactive' 'sdk-cli'))
    & $listed 'an entry of no kind does not' @($fill, (& $ep 'sdk-cli')) @((& $live 'idle' '' 'cli'))
    & $listed 'the session id in capitals' @($fill, (& $ep 'sdk-cli')) @((& $live 'busy' 'interactive' 'claude-vscode' $sid.ToUpperInvariant()))
    & $listed 'a session id with a quote' @($fill, (& $ep 'sdk-cli')) @() $null 'a"b'
    & $listed 'an empty file' @()
    & $listed 'a file that is not there' @() @() $null $sid $true
    & $listed 'a big file: the head names none, the tail an SDK' @([ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 70000; tail = '"}' }, (& $ep 'sdk-cli'))
    & $listed 'a big file: the head says an SDK' @((& $ep 'sdk-cli'), [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 70000; tail = '"}' })

    # --- path: Update-ChatqNewChatPath ------------------------------------------
    $path = { param($n, $job, $files, $extra = $null)
        $j = [ordered]@{ provider = 'claude'; sessionId = $sid; cwd = 'D:\work\proj'; kind = 'new'; home = $null; path = $null }
        foreach ($k in $job.Keys) { $j[$k] = $job[$k] }
        & $mk "path: $n" 'path' @{ job = $j; files = @($files) } }
    $line = @((& $user 'hi'))
    & $path 'found where its folder says' @{} @((& $file $line))
    & $path 'found in another project folder' @{} @((& $file $line @{ dir = 'D--moved-proj' }))
    & $path 'its own folder first' @{} @((& $file $line @{ dir = 'A--other' }), (& $file $line))
    & $path 'not found' @{} @()
    & $path 'a path that is there is kept' @{ path = "file:$id" } @((& $file $line))
    & $path 'a path that is not there is looked for again' @{ path = 'missing' } @((& $file $line @{ dir = 'D--moved-proj' }))
    & $path 'the job''s own home' @{ home = 'custom' } @((& $file $line @{ under = 'custom' }))
    & $path 'the job''s home is not the Claude home' @{ home = 'custom' } @((& $file $line))
    & $path 'a Codex job' @{ provider = 'codex' } @((& $file $line))
    & $path 'an Antigravity job' @{ provider = 'antigravity' } @((& $file $line))
    & $path 'a provider in capitals' @{ provider = 'Claude' } @((& $file $line))
    & $path 'no session id' @{ sessionId = '' } @((& $file $line))
    & $path 'a session id in capitals' @{ sessionId = $id.ToUpperInvariant() } @((& $file $line))
    & $path 'no cwd' @{ cwd = '' } @((& $file $line))
    # --- adopt: Set-ChatqAgyChat (a new Antigravity chat takes agy's id and transcript path) ---
    $agyId = '5b5b5b5b-5b5b-4b5b-8b5b-5b5b5b5b5b5b'
    $adopt = { param($n, $job, $session)
        $j = [ordered]@{ provider = 'antigravity'; sessionId = $null; kind = 'new'; path = $null }
        foreach ($k in $job.Keys) { $j[$k] = $job[$k] }
        & $mk "adopt: $n" 'adopt' @{ job = $j; session = $session } }
    & $adopt 'the id and the path from the init line' @{} $agyId
    & $adopt 'the id in capitals' @{} $agyId.ToUpperInvariant()
    & $adopt 'an empty id of the job' @{ sessionId = '' } $agyId
    & $adopt 'a second look changes nothing' @{ sessionId = $agyId; path = 'agy/brain/x/.system_generated/logs/transcript.jsonl' } $agyId
    & $adopt 'an id the job has: another one is not taken' @{ sessionId = '6c6c6c6c-6c6c-4c6c-8c6c-6c6c6c6c6c6c' } $agyId
    & $adopt 'an id with no path: the path follows' @{ sessionId = $agyId } $null
    & $adopt 'a path the job has is kept' @{ path = 'elsewhere/transcript.jsonl' } $agyId
    & $adopt 'no id in the stream' @{} $null
    & $adopt 'an empty id in the stream' @{} ''
    & $adopt 'an id that is no guid' @{} 'not-a-conversation'
    & $adopt 'an id one digit short' @{} '5b5b5b5b-5b5b-4b5b-8b5b-5b5b5b5b5b5'
    # .NET's $ also takes one final newline (runlive.rs is_guid mimics it): both ends must agree on it, and on spaces, which it does not take
    & $adopt 'an id ending in a newline' @{} "$agyId`n"
    & $adopt 'an id ending in two newlines' @{} "$agyId`n`n"
    & $adopt 'an id with a space before it' @{} " $agyId"
    & $adopt 'an id with a space after it' @{} "$agyId "
    & $adopt 'an existing chat with no path' @{ kind = 'prompt'; sessionId = $agyId } $null
    & $adopt 'a provider in capitals' @{ provider = 'Antigravity' } $agyId
    & $adopt 'a Claude job' @{ provider = 'claude' } $agyId
    & $adopt 'a Codex job' @{ provider = 'codex'; sessionId = $agyId } $agyId
    # --- title: Update-ChatqHeldTitle ------------------------------------------
    $stamp = '2026-10-14T03:00:00.0000000Z'
    $marks = [ordered]@{ $id = [ordered]@{ title = 'phone chat 14:02'; at = $stamp }; 'other-chat' = [ordered]@{ title = 'phone chat 09:00'; at = '2026-10-13T03:00:00.0000000Z' } }
    $title = { param($n, $lines, $job = @{}, $extra = $null, $m = $marks)
        $j = [ordered]@{ titleHeld = $true; provider = 'claude'; sessionId = $id; title = 'phone chat 14:02'; path = "file:$id" }
        foreach ($k in $job.Keys) { $j[$k] = $job[$k] }
        & $mk "title: $n" 'title' @{ job = $j; file = (& $file $lines $extra); marks = $m } }
    $ai = '{"type":"ai-title","aiTitle":"Fix the build"}'
    & $title 'Claude''s AI title' @((& $user 'hi'), $ai)
    & $title 'a rename wins over the AI title' @((& $user 'hi'), $ai, '{"type":"custom-title","customTitle":"My name"}')
    & $title 'the last of two renames' @('{"type":"custom-title","customTitle":"One"}', '{"type":"custom-title","customTitle":"Two"}')
    & $title 'the spaced form' @('{"type":"ai-title", "aiTitle": "Spaced"}')
    & $title 'an escaped quote in the title' @('{"type":"ai-title","aiTitle":"Say \"hi\" now"}')
    & $title 'a title of 80 characters is cut' @(('{"type":"ai-title","aiTitle":"' + ('abcdefghij' * 8) + '"}'))
    & $title 'a title of white space only' @('{"type":"ai-title","aiTitle":"   "}')
    & $title 'the sidecar rename' @((& $user 'hi')) @{} @{ sidecar = '{"customTitle":"From the panel"}' }
    & $title 'a sidecar with no rename' @((& $user 'hi')) @{} @{ sidecar = '{"other":1}' }
    & $title 'a sidecar that is no JSON' @((& $user 'hi')) @{} @{ sidecar = 'nope' }
    & $title 'the AI title wins over the sidecar' @($ai) @{} @{ sidecar = '{"customTitle":"From the panel"}' }
    & $title 'no title of Claude''s own' @((& $user 'hi'))
    & $title 'not held' @($ai) @{ titleHeld = $false }
    & $title 'no titleHeld at all' @($ai) @{ titleHeld = $null }
    & $title 'a Codex job' @($ai) @{ provider = 'codex' }
    & $title 'an Antigravity job' @($ai) @{ provider = 'antigravity' }
    & $title 'no path' @($ai) @{ path = $null }
    & $title 'a path that is not there' @($ai) @{ path = 'missing' }
    & $title 'no mark held' @($ai) @{} $null $null
    & $title 'a mark for another chat only' @($ai) @{} $null ([ordered]@{ 'other-chat' = [ordered]@{ title = 'phone chat 09:00'; at = '2026-10-13T03:00:00.0000000Z' } })
    & $title 'the only mark' @($ai) @{} $null ([ordered]@{ $id = [ordered]@{ title = 'phone chat 14:02'; at = $stamp } })
    & $title 'a mark under the id in capitals' @($ai) @{} $null ([ordered]@{ $id.ToUpperInvariant() = [ordered]@{ title = 'phone chat 14:02'; at = $stamp } })
    & $title 'no session id' @($ai) @{ sessionId = '' }
    # --- window: the late window --------------------------------------------------
    $win = { param($n, $entries, $run = '2026-10-15T03:00:00Z', $sidArg = $sid)
        & $mk "window: $n" 'window' @{ entries = @($entries); sid = $sidArg; runStart = $run } }
    $ent = { param($ms, $kind = 'interactive', $entrypoint = 'claude-vscode', $s = $sid) @{ sessionId = $s; status = 'idle'; kind = $kind; entrypoint = $entrypoint; pid = 2147000001; startedAtMs = $ms } }
    $t0 = 1792033200000
    & $win 'a window opened after the start' @((& $ent ($t0 + 1000)))
    & $win 'opened at the start' @((& $ent $t0))
    & $win 'opened just before the start' @((& $ent ($t0 - 1)))
    & $win 'opened long before' @((& $ent ($t0 - 3600000)))
    & $win 'no entry' @()
    & $win 'another chat''s window' @((& $ent ($t0 + 1000) 'interactive' 'claude-vscode' 'other-id'))
    & $win 'the session id in capitals' @((& $ent ($t0 + 1000) 'interactive' 'claude-vscode' $id.ToUpperInvariant()))
    & $win 'a print entry' @((& $ent ($t0 + 1000) 'print' 'cli'))
    & $win 'an entry of no kind' @((& $ent ($t0 + 1000) '' 'cli'))
    & $win 'a kind in capitals' @((& $ent ($t0 + 1000) 'INTERACTIVE'))
    & $win 'an SDK''s entry' @((& $ent ($t0 + 1000) 'interactive' 'sdk-cli'))
    & $win 'an SDK''s entry in capitals' @((& $ent ($t0 + 1000) 'interactive' 'SDK-CLI'))
    & $win 'no entrypoint' @((& $ent ($t0 + 1000) 'interactive' ''))
    & $win 'one old, one new' @((& $ent ($t0 - 5000)), (& $ent ($t0 + 5000)))
    & $win 'no start, no such process' @(@{ sessionId = $sid; status = 'idle'; kind = 'interactive'; entrypoint = 'claude-vscode'; pid = 2147000001 })
    # --- quiet: the arguments of Show-ChatFresh -----------------------------------
    $q = { param($n, $cfg, $idle, $handover = $false, $pids = @(), $job = @{ id = '20261015-120000-ab12'; auto = $false })
        & $mk "quiet: $n" 'quiet' @{ cfg = $cfg; idle = $idle; handover = $handover; hostPids = @($pids); job = $job } }
    & $q 'no config' $null 400
    & $q 'an empty config' @{} 299
    & $q 'an empty config, idle 300' @{} 300
    & $q 'quietMinutes 10' @{ quietMinutes = 10 } 599
    & $q 'quietMinutes 10, idle 600' @{ quietMinutes = 10 } 600
    & $q 'quietMinutes 0 is never away' @{ quietMinutes = 0 } 100000
    & $q 'quietMinutes null is 0' @{ quietMinutes = $null } 100000
    & $q 'quietMinutes 0.5' @{ quietMinutes = 0.5 } 30
    & $q 'quietMinutes 1.25 is 75 s' @{ quietMinutes = 1.25 } 75
    & $q 'quietMinutes 0.01 is 60 at least' @{ quietMinutes = 0.01 } 1
    & $q 'quietMinutes 1.5 rounds up to 90' @{ quietMinutes = 1.5 } 90
    & $q 'quietMinutes 0.0125 is 0.75 s: 60' @{ quietMinutes = 0.0125 } 60
    & $q 'quietMinutes 1.0083333 is 60.5 s' @{ quietMinutes = 1.0083333 } 61
    & $q 'quietMinutes 1.0250000001' @{ quietMinutes = 1.0250000001 } 62
    & $q 'quietMinutes negative' @{ quietMinutes = -5 } 100000
    & $q 'quietMinutes as text' @{ quietMinutes = '7' } 500
    & $q 'quietMinutes as padded text' @{ quietMinutes = ' 7 ' } 500
    & $q 'quietMinutes true' @{ quietMinutes = $true } 100
    & $q 'quietMinutes that is no number' @{ quietMinutes = 'soon' } 100
    & $q 'quietMinutes a list' @{ quietMinutes = @(1, 2) } 100
    & $q 'quietMinutes too big for seconds' @{ quietMinutes = 1e9 } 100
    & $q 'quietMinutes at the limit' @{ quietMinutes = 35791394 } 100
    & $q 'quietMinutes just over the limit' @{ quietMinutes = 35791395 } 100
    & $q 'the idle clock cannot be read' @{} $null
    & $q 'an idle clock of 0' @{} 0
    & $q 'a handover names its windows' @{} 1 $true @(4242, 4343)
    & $q 'no handover names none' @{} 1 $false @(4242)
    & $q 'a handover with no windows' @{} 1 $true @()
    & $q 'an auto job' @{} 1 $false @() @{ id = 'j9'; auto = $true }
    & $q 'auto as text' @{} 1 $false @() @{ id = 'j9'; auto = 'yes' }
    & $q 'no auto field' @{} 1 $false @() @{ id = 'j9' }
    # --- show: Show-ChatFresh or a reload request ---------------------------------
    $show = { param($n, $wasLive, $byStop, $wasCancelled, $outKind, $job = @{})
        $j = [ordered]@{ kind = 'prompt'; newOffered = $null; path = $null }
        foreach ($k in $job.Keys) { $j[$k] = $job[$k] }
        & $mk "show: $n" 'show' @{ wasLive = $wasLive; byStop = $byStop; wasCancelled = $wasCancelled; outKind = $outKind; job = $j } }
    $newj = @{ kind = 'new'; path = "file:$id" }
    & $show 'a live chat, the run done' $true $false $false 'done'
    & $show 'a live chat, the run failed' $true $false $false 'failed'
    & $show 'a live chat, the limit cut it' $true $false $false 'limited'
    & $show 'a live chat, a 529 cut it' $true $false $false 'overloaded'
    & $show 'a live chat, the network went' $true $false $false 'network'
    & $show 'a live chat, cancelled' $true $false $true 'done'
    & $show 'a live chat, cancelled by chatqrun -Stop' $true $true $true 'done'
    & $show 'a live chat, stopped by hand, not cancelled' $true $true $false 'done'
    & $show 'a limit kind in capitals' $true $false $false 'LIMITED'
    & $show 'a chat not live' $false $false $false 'done'
    & $show 'a new chat that finished' $false $false $false 'done' $newj
    & $show 'a new chat, offered before' $false $false $false 'done' @{ kind = 'new'; path = "file:$id"; newOffered = $true }
    & $show 'a new chat, newOffered false' $false $false $false 'done' @{ kind = 'new'; path = "file:$id"; newOffered = $false }
    & $show 'a new chat, cancelled' $false $false $true 'done' $newj
    & $show 'a new chat that the limit cut' $false $false $false 'limited' $newj
    & $show 'a new chat that overloaded' $false $false $false 'overloaded' $newj
    & $show 'a new chat the network cut' $false $false $false 'network' $newj
    & $show 'a new chat that needs a login' $false $false $false 'auth' $newj
    & $show 'a new chat that failed' $false $false $false 'failed' $newj
    & $show 'a new chat with no transcript' $false $false $false 'done' @{ kind = 'new'; path = 'missing' }
    & $show 'a new chat with no path' $false $false $false 'done' @{ kind = 'new' }
    & $show 'a kind of new in capitals' $false $false $false 'done' @{ kind = 'NEW'; path = "file:$id" }
    & $show 'a live new chat shows fresh, not the offer' $true $false $false 'done' $newj
    & $show 'a live new chat the limit cut is offered nothing' $true $false $false 'limited' @{ kind = 'new'; path = "file:$id"; newOffered = $true }
    # the reload is for a VS Code window's Claude list: an Antigravity chat is not offered it
    & $show 'a new Claude chat that finished, its provider named' $false $false $false 'done' @{ kind = 'new'; path = "file:$id"; provider = 'claude' }
    & $show 'a new Antigravity chat that finished is not offered' $false $false $false 'done' @{ kind = 'new'; path = "file:$id"; provider = 'antigravity' }
    & $show 'a new Antigravity chat in capitals is not offered' $false $false $false 'done' @{ kind = 'new'; path = "file:$id"; provider = 'ANTIGRAVITY' }
    & $show 'a live new Antigravity chat shows fresh' $true $false $false 'done' @{ kind = 'new'; path = "file:$id"; provider = 'antigravity' }

    # === the pre-run's set ===================================================
    $nowS = '2026-10-15T03:00:00.000Z'
    $ago = { param($s) ([datetime]::Parse($nowS, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).AddSeconds(-$s)).ToString('yyyy-MM-ddTHH:mm:ss.fffZ', $script:NvInv) }
    $ms = { param($z) [int64]([datetimeoffset]::Parse($z, $script:NvInv, [System.Globalization.DateTimeStyles]::AssumeUniversal)).ToUnixTimeMilliseconds() }

    # --- hold: Get-ChatShowHold --------------------------------------------------------
    $req = { param($kind, $at, $s = $id, $rid = 'r1') '{"id":"' + $rid + '","kind":"' + $kind + '","sessionId":"' + $s + '"' + $(if ($null -ne $at) { ',"at":"' + $at + '"' } else { '' }) + '}' }
    $hold = { param($n, $reload = $null, $open = $null, $state = $null, $secs = 30, $s = $id, $states = $null)
        $in = @{ now = $nowS; sid = $s; reload = $reload; open = $open; runState = $state; holdSeconds = $secs }
        if ($states) { $in.runStates = $states }
        & $mk "hold: $n" 'hold' $in }
    & $hold 'a run the window is showing' (& $req 'ran' (& $ago 10))
    & $hold 'the chip''s open request' $null (& $req 'open' (& $ago 5))
    & $hold 'a request past its 30 s' (& $req 'ran' (& $ago 40))
    & $hold 'a request at its 30 s to the instant' (& $req 'ran' (& $ago 30))
    & $hold 'a request 29 s ago' (& $req 'ran' (& $ago 29))
    & $hold 'another chat''s request' (& $req 'ran' (& $ago 10) 'other-chat')
    & $hold 'the chat in capitals' (& $req 'ran' (& $ago 10) $id.ToUpperInvariant())
    & $hold 'a kind that holds nothing' (& $req 'reload' (& $ago 10))
    & $hold 'a kind in capitals' (& $req 'RAN' (& $ago 10))
    & $hold 'no kind' ('{"id":"r1","sessionId":"' + $id + '","at":"' + (& $ago 10) + '"}')
    & $hold 'no time' (& $req 'ran' $null)
    & $hold 'a time that is none' (& $req 'ran' 'never')
    & $hold 'a time with an offset' (& $req 'ran' '2026-10-15T11:59:50.000+09:00')
    & $hold 'the later of the two files' (& $req 'ran' (& $ago 20)) (& $req 'open' (& $ago 5))
    & $hold 'the later of the two files, the other way' (& $req 'ran' (& $ago 5)) (& $req 'open' (& $ago 20))
    $earlier = { param($own, $older) '{"id":"r9","kind":"' + $own.kind + '","sessionId":"' + $own.sid + '","at":"' + $own.at + '","earlier":[' + (@($older | ForEach-Object { '{"id":"' + $_.id + '","kind":"' + $_.kind + '","sessionId":"' + $_.sid + '","at":"' + $_.at + '"}' }) -join ',') + ']}' }
    & $hold 'a request the file carries under earlier' (& $earlier @{ kind = 'ran'; sid = 'other-chat'; at = (& $ago 2) } @(@{ id = 'r2'; kind = 'ran'; sid = $id; at = (& $ago 15) }))
    & $hold 'the latest of the carried requests' (& $earlier @{ kind = 'ran'; sid = 'other-chat'; at = (& $ago 2) } @(@{ id = 'r2'; kind = 'ran'; sid = $id; at = (& $ago 25) }, @{ id = 'r3'; kind = 'open'; sid = $id; at = (& $ago 12) }))
    & $hold 'a carried request that is out of date' (& $earlier @{ kind = 'ran'; sid = 'other-chat'; at = (& $ago 2) } @(@{ id = 'r2'; kind = 'ran'; sid = $id; at = (& $ago 90) }))
    & $hold 'a carried request with no id is no request' ('{"id":"r9","kind":"ran","sessionId":"other-chat","at":"' + (& $ago 2) + '","earlier":[{"kind":"ran","sessionId":"' + $id + '","at":"' + (& $ago 10) + '"}]}')
    & $hold 'a file that is no object' ('[{"id":"r1","kind":"ran","sessionId":"' + $id + '","at":"' + (& $ago 10) + '"}]')
    & $hold 'a file that is no JSON' 'not json'
    & $hold 'a file with a BOM' ([string][char]0xFEFF + (& $req 'ran' (& $ago 10)))
    $ended = { param($at, $sid, $hid = 'h1', $phase = 'ended') '{"id":"x1","phase":"' + $phase + '","sessionId":"' + $sid + '","at":"' + $at + '"' + $(if ($null -ne $hid) { ',"handoverId":"' + $hid + '"' } else { '' }) + '}' }
    & $hold 'a handed-over run that ended' $null $null (& $ended (& $ago 10) $id)
    & $hold 'an end with no handover id holds nothing' $null $null (& $ended (& $ago 10) $id $null)
    & $hold 'an end with an empty handover id' $null $null (& $ended (& $ago 10) $id '')
    & $hold 'a run still going holds nothing' $null $null (& $ended (& $ago 10) $id 'h1' 'running')
    & $hold 'an end in capitals' $null $null (& $ended (& $ago 10) $id 'h1' 'ENDED')
    & $hold 'an end of another chat' $null $null (& $ended (& $ago 10) 'other-chat')
    & $hold 'an end past its 30 s' $null $null (& $ended (& $ago 40) $id)
    & $hold 'the run-state later than a request' (& $req 'ran' (& $ago 20)) $null (& $ended (& $ago 3) $id)
    & $hold 'a run-state that is no JSON' (& $req 'ran' (& $ago 10)) $null '{'
    & $hold 'a run-state that is a list' $null $null ('[' + (& $ended (& $ago 10) $id) + ']')
    # --- one file per job (parallel jobs): every job's end holds, not the last write's
    $endedFor = { param($job, $secs, $sid = $id, $hid = 'h1') $t = & $ended (& $ago $secs) $sid $hid; $t.Replace('{"id":"x1"', '{"id":"x-' + $job + '","jobId":"' + $job + '"') }
    & $hold 'a job''s end the slot has lost to another job''s write' $null $null (& $endedFor 'job-b' 2 'other-chat' 'h2') 30 $id ([ordered]@{ 'job-a.json' = (& $endedFor 'job-a' 10) })
    & $hold 'two jobs ended in one chat: the later hold' $null $null $null 30 $id ([ordered]@{ 'job-a.json' = (& $endedFor 'job-a' 20); 'job-b.json' = (& $endedFor 'job-b' 5) })
    & $hold 'a job''s end past its 30 s beside one inside it' $null $null $null 30 $id ([ordered]@{ 'job-a.json' = (& $endedFor 'job-a' 40); 'job-b.json' = (& $endedFor 'job-b' 25) })
    & $hold 'another chat''s end and this chat''s' $null $null $null 30 $id ([ordered]@{ 'job-a.json' = (& $endedFor 'job-a' 2 'other-chat'); 'job-b.json' = (& $endedFor 'job-b' 12) })
    & $hold 'a job still running beside an end' $null $null $null 30 $id ([ordered]@{ 'job-a.json' = (& $ended (& $ago 3) $id 'h1' 'running'); 'job-b.json' = (& $endedFor 'job-b' 15) })
    & $hold 'a file that is no JSON beside an end' $null $null $null 30 $id ([ordered]@{ 'job-a.json' = '{'; 'job-b.json' = (& $endedFor 'job-b' 15) })
    & $hold 'a file''s end with no handover id holds nothing' $null $null $null 30 $id ([ordered]@{ 'job-a.json' = (& $endedFor 'job-a' 5 $id $null) })
    & $hold 'a request later than a file''s end' (& $req 'ran' (& $ago 2)) $null $null 30 $id ([ordered]@{ 'job-a.json' = (& $endedFor 'job-a' 20) })
    & $hold 'a file''s end later than a request' (& $req 'ran' (& $ago 20)) $null $null 30 $id ([ordered]@{ 'job-a.json' = (& $endedFor 'job-a' 3) })
    & $hold 'the slot of the same job, later than its file' $null $null (& $endedFor 'job-a' 4) 30 $id ([ordered]@{ 'job-a.json' = (& $endedFor 'job-a' 20) })
    & $hold 'a hold of 60 s' (& $req 'ran' (& $ago 40)) $null $null 60
    & $hold 'a hold of 0 s holds nothing' (& $req 'ran' (& $ago 1)) $null $null 0
    & $hold 'a negative hold holds nothing' (& $req 'ran' (& $ago 1)) $null $null (-5)
    & $hold 'no chat' (& $req 'ran' (& $ago 10) '') $null $null 30 ''

    # --- autohold, terminal: Get-ChatqAutoHold, Test-ChatqAutoTerminal -------------------
    $cut = 'cut-1'
    $mkey = "${id}_$cut"
    $entry = { param($kind = 'interactive', $entrypoint = 'claude-vscode', $s = $id, $status = 'idle') @{ sessionId = $s; status = $status; kind = $kind; entrypoint = $entrypoint; pid = 4242 } }
    $ah = { param($n, $reset, $entries = @((& $entry)), $job = @{}, $marker = 'default', $mfile = $mkey)
        $j = [ordered]@{ auto = $true; sessionId = $id; cutUuid = $cut }
        foreach ($k in $job.Keys) { $j[$k] = $job[$k] }
        $m = if ($marker -eq 'default') { '{"sessionId":"' + $id + '","resetsAt":"' + $reset + '","why":"limit"}' } else { $marker }
        & $mk "autohold: $n" 'autohold' @{ now = $nowS; job = $j; entries = @($entries); marker = $m; markerFile = $mfile } }
    & $ah 'the reset ahead, a panel holds the chat' (& $ago -600)
    & $ah 'the reset 4 minutes ago' (& $ago 240)
    & $ah 'the reset 5 minutes ago to the instant' (& $ago 300)
    & $ah 'the reset 6 minutes ago' (& $ago 360)
    & $ah 'no panel, a terminal holds it' (& $ago -600) @((& $entry 'interactive' 'cli'))
    & $ah 'no entry at all' (& $ago -600) @()
    & $ah 'another chat''s panel' (& $ago -600) @((& $entry 'interactive' 'claude-vscode' 'other-chat'))
    & $ah 'a panel of no kind' (& $ago -600) @((& $entry '' 'claude-vscode'))
    & $ah 'a print entry on the panel''s entrypoint' (& $ago -600) @((& $entry 'print' 'claude-vscode'))
    & $ah 'the entrypoint in capitals' (& $ago -600) @((& $entry 'interactive' 'CLAUDE-VSCODE'))
    & $ah 'the chat in capitals' (& $ago -600) @((& $entry 'interactive' 'claude-vscode' $id.ToUpperInvariant()))
    & $ah 'a terminal and a panel' (& $ago -600) @((& $entry 'interactive' 'cli'), (& $entry))
    & $ah 'not an auto job' (& $ago -600) @((& $entry)) @{ auto = $false }
    & $ah 'no auto field' (& $ago -600) @((& $entry)) @{ auto = $null }
    & $ah 'no session id' (& $ago -600) @((& $entry)) @{ sessionId = '' }
    & $ah 'no cutUuid: no marker to read' (& $ago -600) @((& $entry)) @{ cutUuid = $null }
    & $ah 'a key with a character a file name must not have' (& $ago -600) @((& $entry)) @{ cutUuid = 'cut 1' } 'default' "${id}_cut_1"
    & $ah 'a key with a second underscore' (& $ago -600) @((& $entry)) @{ cutUuid = 'a_b' } 'default' "${id}_a_b"
    & $ah 'a key of letters, digits and dashes' (& $ago -600) @((& $entry)) @{ cutUuid = 'Ab-9' } 'default' "${id}_Ab-9"
    & $ah 'no marker file' (& $ago -600) @((& $entry)) @{} 'default' 'someone-else_cut-9'
    & $ah 'a marker that is no JSON' (& $ago -600) @((& $entry)) @{} 'oops'
    & $ah 'an empty marker' (& $ago -600) @((& $entry)) @{} '{}'
    & $ah 'a marker with no reset' (& $ago -600) @((& $entry)) @{} ('{"sessionId":"' + $id + '","why":"limit"}')
    & $ah 'a marker with a reset that is none' (& $ago -600) @((& $entry)) @{} ('{"resetsAt":"never"}')
    & $ah 'a marker with a null reset' (& $ago -600) @((& $entry)) @{} ('{"resetsAt":null}')
    & $ah 'a 529: the cut-off and 5 minutes' (& $ago -600) @((& $entry)) @{} ('{"why":"overloaded","cutAt":"' + (& $ago 120) + '","resetsAt":"' + (& $ago -3600) + '"}')
    & $ah 'a 529 past its 5 minutes' (& $ago -600) @((& $entry)) @{} ('{"why":"overloaded","cutAt":"' + (& $ago 400) + '","resetsAt":"' + (& $ago -3600) + '"}')
    & $ah 'a 529 in capitals' (& $ago -600) @((& $entry)) @{} ('{"why":"OVERLOADED","cutAt":"' + (& $ago 100) + '"}')
    & $ah 'a 529 with no cut-off' (& $ago -600) @((& $entry)) @{} ('{"why":"overloaded","resetsAt":"' + (& $ago -600) + '"}')
    & $ah 'a limit marker with a cut-off alone' (& $ago -600) @((& $entry)) @{} ('{"why":"limit","cutAt":"' + (& $ago 100) + '"}')
    & $ah 'a reset with an offset' (& $ago -600) @((& $entry)) @{} ('{"resetsAt":"2026-10-15T12:01:00+09:00"}')
    & $ah 'a marker that is a list' (& $ago -600) @((& $entry)) @{} ('[{"resetsAt":"' + (& $ago -600) + '"}]')
    $tm = { param($n, $entries, $job = @{})
        $j = [ordered]@{ auto = $true; sessionId = $id }
        foreach ($k in $job.Keys) { $j[$k] = $job[$k] }
        & $mk "terminal: $n" 'terminal' @{ job = $j; entries = @($entries) } }
    & $tm 'a terminal holds it' @((& $entry 'interactive' 'cli'))
    & $tm 'a panel holds it' @((& $entry))
    & $tm 'no entry' @()
    & $tm 'a panel and a terminal' @((& $entry), (& $entry 'interactive' 'cli'))
    & $tm 'a print run' @((& $entry 'print' 'cli'))
    & $tm 'a panel''s print run' @((& $entry 'print' 'claude-vscode'))
    & $tm 'an SDK run' @((& $entry 'interactive' 'sdk-cli'))
    & $tm 'a panel of no kind' @((& $entry '' 'claude-vscode'))
    & $tm 'an entry of no entrypoint' @((& $entry 'interactive' ''))
    & $tm 'the entrypoint in capitals' @((& $entry 'interactive' 'CLAUDE-VSCODE'))
    & $tm 'another chat''s terminal' @((& $entry 'interactive' 'cli' 'other-chat'))
    & $tm 'the chat in capitals' @((& $entry 'interactive' 'cli' $id.ToUpperInvariant()))
    & $tm 'not an auto job' @((& $entry 'interactive' 'cli')) @{ auto = $false }
    & $tm 'no auto field' @((& $entry 'interactive' 'cli')) @{ auto = $null }
    & $tm 'auto as text' @((& $entry 'interactive' 'cli')) @{ auto = 'yes' }

    # --- action: Resolve-ChatqLiveAction over Get-ChatqLiveBackground --------------------
    $ps0 = '2026-10-15T01:00:00.000Z'
    $ent = { param($status = 'idle', $procId = 4242, $startMs = (& $ms $ps0), $kind = 'interactive', $entrypoint = 'claude-vscode', $s = $id)
        $e = @{ sessionId = $s; status = $status; kind = $kind; entrypoint = $entrypoint; pid = $procId }
        if ($null -ne $startMs) { $e['startedAtMs'] = $startMs }
        $e }
    $tuLine = { param($at, $result, $x = '') '{"type":"user"' + $(if ($at) { ',"timestamp":"' + $at + '"' } else { '' }) + $x + ',"toolUseResult":' + $result + ',"message":{"role":"user","content":"ok"}}' }
    $agentR = { param($aid = 'a1', $desc = 'review the tests') '{"status":"async_launched","agentId":"' + $aid + '","description":"' + $desc + '"}' }
    $shellR = { param($sid = 'b1', $cmd = 'npm run dev') '{"backgroundTaskId":"' + $sid + '","command":"' + $cmd + '"}' }
    $flowR = { param($tid = 'w1', $run = 'run1') '{"status":"async_launched","taskId":"' + $tid + '","taskType":"local_workflow","workflowName":"build","runId":"' + $run + '"}' }
    $at1 = '2026-10-15T02:00:00.000Z'
    $mt = '2026-10-15T02:30:00Z'
    $act = { param($n, $lines, $entries = @((& $ent)), $o = @{})
        $i = @{ now = $nowS; job = @{ provider = 'claude'; sessionId = $id; path = $(if ($null -eq $lines) { $null } else { "file:$id" }) }
            file = $(if ($null -eq $lines) { $null } else { $fx = [ordered]@{ mtime = $(if ($o.mtime) { $o.mtime } else { $mt }) }; if ($o.fileExtra) { foreach ($k in $o.fileExtra.Keys) { $fx[$k] = $o.fileExtra[$k] } }; & $file $lines $fx })
            entries = @($entries); config = $o.config; shells = $(if ($o.shells) { $o.shells } else { @{} }); extra = @(if ($o.extra) { $o.extra }) }
        if ($o.job) { foreach ($k in $o.job.Keys) { $i.job[$k] = $o.job[$k] } }
        & $mk "action: $n" 'action' $i }
    $agentL = @((& $tuLine $at1 (& $agentR)))
    & $act 'another tool''s job' $agentL @((& $ent)) @{ job = @{ provider = 'codex' } }
    & $act 'an Antigravity job' $agentL @((& $ent)) @{ job = @{ provider = 'antigravity' } }
    & $act 'a provider in capitals' $agentL @((& $ent)) @{ job = @{ provider = 'CLAUDE' } }
    & $act 'no live entry' $agentL @()
    & $act 'only another chat''s entry' $agentL @((& $ent 'busy' 4242 (& $ms $ps0) 'interactive' 'claude-vscode' 'other-chat'))
    & $act 'the chat in capitals' $agentL @((& $ent 'busy' 4242 (& $ms $ps0) 'interactive' 'claude-vscode' $id.ToUpperInvariant()))
    & $act 'a busy chat' $agentL @((& $ent 'busy'))
    & $act 'a waiting chat' $agentL @((& $ent 'waiting'))
    & $act 'busy in capitals' $agentL @((& $ent 'BUSY'))
    & $act 'one busy of two' $agentL @((& $ent 'idle' 4242), (& $ent 'busy' 4343))
    & $act 'an idle chat with no config' @()
    & $act 'liveIdle warn' @() @((& $ent)) @{ config = @{ liveIdle = 'warn' } }
    & $act 'liveIdle stop' @() @((& $ent)) @{ config = @{ liveIdle = 'stop' } }
    & $act 'liveIdle in capitals' @() @((& $ent)) @{ config = @{ liveIdle = 'STOP' } }
    & $act 'liveIdle that is neither' @() @((& $ent)) @{ config = @{ liveIdle = 'sometimes' } }
    & $act 'liveIdle a number' @() @((& $ent)) @{ config = @{ liveIdle = 5 } }
    & $act 'a config with no liveIdle' @() @((& $ent)) @{ config = @{ other = 1 } }
    & $act 'an idle chat, no transcript path' $null @((& $ent)) @{ config = @{ liveIdle = 'stop' } }
    & $act 'an idle chat, the transcript is gone' @() @((& $ent)) @{ job = @{ path = 'missing' } }
    & $act 'an idle chat with nothing out' @((& $user 'hi'), (& $asst 'done')) @((& $ent)) @{ config = @{ liveIdle = 'stop' } }
    & $act 'an agent out' $agentL
    & $act 'an agent out, liveIdle stop (defer still)' $agentL @((& $ent)) @{ config = @{ liveIdle = 'stop' } }
    & $act 'an agent that began before the process' @((& $tuLine '2026-10-15T00:30:00.000Z' (& $agentR)))
    & $act 'an agent that began at the process''s start' @((& $tuLine $ps0 (& $agentR)))
    & $act 'a resumed agent' @((& $tuLine $at1 '{"resumedAgentId":"a7","description":"resumed"}'))
    & $act 'an agent with no description' @((& $tuLine $at1 '{"status":"async_launched","agentId":"a1"}'))
    & $act 'a print run''s agent is dead with it' @((& $tuLine $at1 (& $agentR) ',"entrypoint":"sdk-cli"'))
    & $act 'an agent that ended (TaskStop)' @((& $tuLine $at1 (& $agentR)), (& $tuLine '2026-10-15T02:10:00.000Z' '{"task_id":"a1","task_type":"local_agent"}'))
    & $act 'an agent that reported back' @((& $tuLine $at1 (& $agentR)), '{"type":"user","message":{"role":"user","content":"<task-notification><task-id>a1</task-id></task-notification>"}}')
    & $act 'an agent whose own transcript says it ended' $agentL @((& $ent)) @{ extra = @(@{ rel = 'subagents/agent-a1.jsonl'; mtime = '2026-10-15T02:20:00Z'; lines = @('{"type":"assistant","message":{"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"done"}]}}') }) }
    & $act 'an agent whose own transcript says it goes on' $agentL @((& $ent)) @{ extra = @(@{ rel = 'subagents/agent-a1.jsonl'; mtime = '2026-10-15T02:20:00Z'; lines = @('{"type":"assistant","message":{"role":"assistant","stop_reason":"tool_use","content":[{"type":"text","text":"x"}]}}') }) }
    & $act 'a workflow out' @((& $tuLine $at1 (& $flowR)))
    & $act 'a workflow whose run record was written since' @((& $tuLine $at1 (& $flowR))) @((& $ent)) @{ extra = @(@{ rel = 'workflows/run1.json'; mtime = '2026-10-15T02:20:00Z'; lines = @('{}') }) }
    & $act 'a workflow whose run record is older' @((& $tuLine $at1 (& $flowR))) @((& $ent)) @{ extra = @(@{ rel = 'workflows/run1.json'; mtime = '2026-10-15T01:20:00Z'; lines = @('{}') }) }
    & $act 'a shell with one under the process' @((& $tuLine $at1 (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 1 } }
    & $act 'a shell with none under the process' @((& $tuLine $at1 (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 0 } }
    & $act 'a shell that cannot be counted' @((& $tuLine $at1 (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = $null } }
    & $act 'a shell, no count given for the pid' @((& $tuLine $at1 (& $shellR)))
    & $act 'two shells, one under the process: the newer' @((& $tuLine $at1 (& $shellR 'b1' 'npm run dev')), (& $tuLine '2026-10-15T02:10:00.000Z' (& $shellR 'b2' 'python serve.py'))) @((& $ent)) @{ shells = @{ '4242' = 1 } }
    & $act 'two shells, three under the process' @((& $tuLine $at1 (& $shellR 'b1')), (& $tuLine '2026-10-15T02:10:00.000Z' (& $shellR 'b2' 'x'))) @((& $ent)) @{ shells = @{ '4242' = 3 } }
    & $act 'a shell out 19 minutes' @((& $tuLine '2026-10-15T02:41:00.000Z' (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 1 } }
    & $act 'a shell out 20 minutes' @((& $tuLine '2026-10-15T02:40:00.000Z' (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 1 } }
    & $act 'a shell out 21 minutes, liveIdle warn' @((& $tuLine '2026-10-15T02:39:00.000Z' (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 1 } }
    & $act 'a shell out 21 minutes, liveIdle stop' @((& $tuLine '2026-10-15T02:39:00.000Z' (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 1 }; config = @{ liveIdle = 'stop' } }
    & $act 'a shell just started, a prompt from the phone: beside it at once' @((& $tuLine '2026-10-15T02:59:00.000Z' (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 1 }; job = @{ rule = 'phone' } }
    & $act 'a shell just started, a prompt from the phone, liveIdle stop' @((& $tuLine '2026-10-15T02:59:00.000Z' (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 1 }; config = @{ liveIdle = 'stop' }; job = @{ rule = 'Phone' } }
    & $act 'a shell just started, a job by another rule: waits' @((& $tuLine '2026-10-15T02:59:00.000Z' (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 1 }; job = @{ rule = 'exact' } }
    & $act 'a prompt from the phone, an agent and a shell out: waits' @((& $tuLine '2026-10-15T02:58:00.000Z' (& $agentR)), (& $tuLine '2026-10-15T02:59:00.000Z' (& $shellR))) @((& $ent)) @{ shells = @{ '4242' = 1 }; job = @{ rule = 'phone' } }
    & $act 'a prompt from the phone, a busy chat: waits' @((& $tuLine '2026-10-15T02:59:00.000Z' (& $shellR))) @((& $ent 'busy')) @{ shells = @{ '4242' = 1 }; job = @{ rule = 'phone' } }
    & $act 'a shell out long, with an agent beside it' @((& $tuLine '2026-10-15T02:00:00.000Z' (& $shellR)), (& $tuLine '2026-10-15T02:50:00.000Z' (& $agentR))) @((& $ent)) @{ shells = @{ '4242' = 1 } }
    & $act 'a shell and an agent: the older one is the since' @((& $tuLine '2026-10-15T02:50:00.000Z' (& $shellR)), (& $tuLine '2026-10-15T02:20:00.000Z' (& $agentR))) @((& $ent)) @{ shells = @{ '4242' = 1 } }
    & $act 'the oldest has no note, another has' @((& $tuLine '2026-10-15T02:00:00.000Z' '{"status":"async_launched","agentId":"a1"}'), (& $tuLine '2026-10-15T02:10:00.000Z' (& $agentR 'a2' 'second')))
    & $act 'a start with no time' @((& $tuLine $null (& $agentR)))
    & $act 'a start with no time and one with' @((& $tuLine $null (& $agentR 'a1' 'untimed')), (& $tuLine '2026-10-15T02:10:00.000Z' (& $agentR 'a2' 'timed')))
    & $act 'a workflow and an agent: the workflow''s note' @((& $tuLine '2026-10-15T02:00:00.000Z' (& $flowR)), (& $tuLine '2026-10-15T02:10:00.000Z' (& $agentR)))
    & $act 'the transcript older than the process' $agentL @((& $ent 'idle' 4242 (& $ms '2026-10-15T02:45:00.000Z')))
    & $act 'a process with no start and no such process' $agentL @((& $ent 'idle' 2147000001 $null))
    & $act 'an SDK''s entry is not the chat''s window' $agentL @((& $ent 'idle' 4242 (& $ms $ps0) 'interactive' 'sdk-cli'))
    & $act 'an SDK entry in capitals counts as a window' $agentL @((& $ent 'idle' 4242 (& $ms $ps0) 'interactive' 'SDK-CLI'))
    & $act 'a print entry is not the chat''s window' $agentL @((& $ent 'idle' 4242 (& $ms $ps0) 'print' 'cli'))
    & $act 'an entry of no kind is' $agentL @((& $ent 'idle' 4242 (& $ms $ps0) '' 'cli'))
    & $act 'an entry''s kind in capitals' $agentL @((& $ent 'idle' 4242 (& $ms $ps0) 'INTERACTIVE' 'cli'))
    & $act 'a print entry and a window' $agentL @((& $ent 'idle' 4343 (& $ms $ps0) 'print' 'cli'), (& $ent))
    & $act 'two windows see the one agent once' $agentL @((& $ent 'idle' 4242), (& $ent 'idle' 4343))
    & $act 'two windows, the agent began after the second' @((& $tuLine '2026-10-15T02:00:00.000Z' (& $agentR))) @((& $ent 'idle' 4242 (& $ms $ps0)), (& $ent 'idle' 4343 (& $ms '2026-10-15T02:45:00.000Z')))
    & $act 'two windows, the agent began after the first only' @((& $tuLine '2026-10-15T02:00:00.000Z' (& $agentR))) @((& $ent 'idle' 4343 (& $ms '2026-10-15T02:45:00.000Z')), (& $ent 'idle' 4242 (& $ms $ps0)))
    & $act 'a start id in capitals is the same start' @((& $tuLine '2026-10-15T02:00:00.000Z' (& $agentR 'A1' 'one')), (& $tuLine '2026-10-15T02:10:00.000Z' (& $agentR 'a1' 'again')))
    & $act 'a transcript with a BOM and CRLF' @((& $tuLine $at1 (& $agentR))) @((& $ent)) @{ fileExtra = [ordered]@{ bom = $true; eol = "`r`n" } }
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    Use-NvTimeZone $(if ($In.PSObject.Properties['zone']) { [string]$In.zone } else { $script:NvRlZone }) {
        switch ($kind) {
            'turn' {
                Use-NvRlWorld $Name {
                    param($data)
                    $p = Get-NvRlPath $data $In.file
                    if ($In.PSObject.Properties['absent'] -and $In.absent) { $null = New-Item -ItemType Directory -Path (Split-Path $p -Parent) -Force }
                    else { $p = Write-NvRlFile $data $In.file }
                    try { $r = Get-ChatqLastTurn $p } catch { return [ordered]@{ error = (Get-NvRlErr $_.Exception.Message) } }
                    if ($null -eq $r) { return $null }
                    return [ordered]@{ uuid = [string]$r.Uuid; limit = [bool]$r.Limit; overloaded = [bool]$r.Overloaded; resetsMs = (Get-NvRlMs $r.ResetsAt); atMs = (Get-NvRlMs $r.At)
                        cwd = $(if ($null -eq $r.Cwd) { $null } else { [string]$r.Cwd }); kind = [string]$r.Type; text = [string]$r.Text; stopReason = [string]$r.StopReason }
                }
            }
            'landed' {
                Use-NvRlWorld $Name {
                    param($data)
                    $p = Get-NvRlPath $data $In.file
                    if ($In.mode -eq 'file') { $p = Write-NvRlFile $data $In.file }
                    elseif ($In.mode -eq 'empty') { $p = '' }
                    $got = Test-ChatqPromptLanded $p ([string]$In.prompt) $In.since ([string]$In.provider)
                    return [ordered]@{ landed = [bool]$got }
                }
            }
            'listed' {
                Use-NvRlWorld $Name {
                    param($data)
                    $p = Get-NvRlPath $data $In.file
                    $was = [datetime]::Parse([string]$In.file.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime()
                    if (-not ($In.PSObject.Properties['absent'] -and $In.absent)) { $p = Write-NvRlFile $data $In.file }
                    $before = if (Test-Path -LiteralPath $p) { ([IO.FileInfo]::new($p)).Length } else { 0 }
                    $got = Repair-ChatListed -Path $p -SessionId ([string]$In.sid) -Live @(Get-NvRlEntries $In.live)
                    $text = if (Test-Path -LiteralPath $p) { $script:NvUtf8.GetString([IO.File]::ReadAllBytes($p)) } else { '' }
                    $after = if (Test-Path -LiteralPath $p) { ([IO.FileInfo]::new($p)).Length } else { 0 }
                    $kept = if (Test-Path -LiteralPath $p) { ([IO.FileInfo]::new($p)).LastWriteTimeUtc.Ticks -eq $was.Ticks } else { $false }
                    return [ordered]@{ result = [string]$got; grew = ($after - $before); tail = $text.Substring([Math]::Max(0, $text.Length - 140)); mtimeKept = $kept }
                }
            }
            'path' {
                Use-NvRlWorld $Name {
                    param($data)
                    foreach ($f in @($In.files)) { $null = Write-NvRlFile $data $f }
                    $job = [pscustomobject][ordered]@{ provider = $In.job.provider; sessionId = $In.job.sessionId; cwd = $In.job.cwd; kind = $In.job.kind
                        home = $(if ($In.job.home) { Join-Path $data ([string]$In.job.home) } else { $null }); path = (Resolve-NvRlJobPath $data $In.job.path) }
                    $was = [string]$job.path
                    Update-ChatqNewChatPath $job
                    $changed = ([string]$job.path -ne $was)
                    return [ordered]@{ changed = $changed; path = $(if ($job.path) { Get-NvRlRel $data ([string]$job.path) } else { $null }); group = $(if ($job.PSObject.Properties['group']) { [string]$job.group } else { $null }) }
                }
            }
            'adopt' {
                Use-NvRlWorld $Name {
                    param($data)
                    $wasAgy = $script:ChatAgyHome
                    $script:ChatAgyHome = Join-Path $data 'agy'
                    try {
                        $job = [pscustomobject][ordered]@{ provider = $In.job.provider; sessionId = $In.job.sessionId; kind = $In.job.kind
                            path = $(if ($In.job.path) { Join-Path $data ([string]$In.job.path) } else { $null }) }
                        $changed = Set-ChatqAgyChat $job ([string]$In.session)
                        return [ordered]@{ changed = [bool]$changed; sessionId = $(if ($job.sessionId) { [string]$job.sessionId } else { $null })
                            path = $(if ($job.path) { Get-NvRlRel $data ([string]$job.path) } else { $null }) }
                    }
                    finally { $script:ChatAgyHome = $wasAgy }
                }
            }
            'title' {
                Use-NvRlWorld $Name {
                    param($data)
                    $null = Write-NvRlFile $data $In.file
                    if ($null -ne $In.marks) { [IO.File]::WriteAllText($script:ChatqHeldTitlesPath, (ConvertTo-NvJson $In.marks), $script:NvUtf8) }
                    $j = [ordered]@{ titleHeld = $In.job.titleHeld; provider = $In.job.provider; sessionId = $In.job.sessionId; title = $In.job.title; path = (Resolve-NvRlJobPath $data $In.job.path) }
                    $job = [pscustomobject]$j
                    $got = Update-ChatqHeldTitle $job
                    $after = $null
                    if (Test-Path -LiteralPath $script:ChatqHeldTitlesPath) {
                        $o = Get-Content -LiteralPath $script:ChatqHeldTitlesPath -Raw | ConvertFrom-Json
                        $after = [ordered]@{}
                        foreach ($p in $o.PSObject.Properties) { $after[$p.Name] = [string]$p.Value.title }
                    }
                    return [ordered]@{ returned = [bool]$got; title = [string]$job.title; titleHeld = $job.titleHeld; marks = $after }
                }
            }
            'window' {
                $runStart = [datetime]::Parse([string]$In.runStart, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
                $jobSid = [string]$In.sid
                # the test of Complete-ChatqJobRun's late window, over the entries
                # Get-ChatqLiveSessions -RegistryOnly would have given
                $late = @(@(Get-NvRlEntries $In.entries) | Where-Object {
                        [string]$_.SessionId -eq $jobSid -and (-not $_.Kind -or $_.Kind -eq 'interactive') -and
                        [string](Get-ChatField $_ 'Entrypoint') -cnotin $script:ChatSdkEntrypoints -and
                        (Get-ChatqEntryStart $_) -ge $runStart })
                return [ordered]@{ late = [bool]$late }
            }
            'quiet' {
                $script:NvRlIdle = $In.idle
                function Get-ChatqIdleSeconds { return $script:NvRlIdle }
                try {
                    $quiet = Get-ChatqQuietMinutes $In.cfg
                    $recent = [int][Math]::Max(60, (Get-ChatqQuietMinutes $In.cfg) * 60)
                    $asked = if ($In.handover) { [int[]]@($In.hostPids) } else { [int[]]@() }
                    $away = [bool](Test-ChatqUserAway $In.cfg)
                    return [ordered]@{ quiet = [double]$quiet; seconds = $recent; away = $away; auto = [bool](Get-ChatField $In.job 'auto'); pids = @($asked); jobId = [string]$In.job.id }
                }
                catch { return [ordered]@{ error = (Get-NvRlErr $_.Exception.Message) } }
            }
            'show' {
                Use-NvRlWorld $Name {
                    param($data)
                    $null = Write-NvRlFile $data ([pscustomobject]@{ id = $script:NvRlId; lines = @('{}'); mtime = '2026-10-15T01:00:00Z' })
                    $Job = [pscustomobject][ordered]@{ kind = $In.job.kind; newOffered = $In.job.newOffered; path = (Resolve-NvRlJobPath $data $In.job.path) }
                    if ($null -eq $In.job.newOffered) { $Job = [pscustomobject][ordered]@{ kind = $In.job.kind; path = $Job.path } }
                    $Job | Add-Member -NotePropertyName provider -NotePropertyValue $(if ($In.job.PSObject.Properties['provider']) { [string]$In.job.provider } else { 'claude' })
                    $wasLive = [bool]$In.wasLive; $byStop = [bool]$In.byStop; $wasCancelled = [bool]$In.wasCancelled
                    $out = [pscustomobject]@{ kind = [string]$In.outKind }
                    $word = 'neither'
                    # the conditions of Complete-ChatqJobRun
                    if ($wasLive -and ($byStop -or -not $wasCancelled) -and $out.kind -notin 'limited', 'overloaded') { $word = 'fresh' }
                    elseif ($Job.kind -eq 'new' -and $Job.provider -ne 'antigravity' -and -not ($Job.PSObject.Properties['newOffered'] -and $Job.newOffered) -and -not $wasCancelled -and
                        $out.kind -notin 'limited', 'overloaded', 'network', 'auth' -and $Job.path -and (Test-Path -LiteralPath $Job.path)) { $word = 'offer' }
                    return [ordered]@{ show = $word }
                }
            }
            'hold' {
                Use-NvRlWorld $Name {
                    param($data)
                    foreach ($pair in @(@($script:ChatReloadPath, $In.reload), @($script:ChatOpenPath, $In.open), @($script:ChatRunStatePath, $In.runState))) {
                        if ($null -ne $pair[1]) { [IO.File]::WriteAllText([string]$pair[0], [string]$pair[1], $script:NvUtf8) }
                    }
                    if ($In.runStates) {
                        $null = New-Item -ItemType Directory -Path $script:ChatRunStatesDir -Force
                        foreach ($rsf in $In.runStates.PSObject.Properties) { [IO.File]::WriteAllText((Join-Path $script:ChatRunStatesDir $rsf.Name), [string]$rsf.Value, $script:NvUtf8) }
                    }
                    $was = $script:ChatShowHoldSeconds
                    $script:ChatShowHoldSeconds = [int]$In.holdSeconds
                    try { $got = Use-NvClock ([string]$In.now) { Get-ChatShowHold ([string]$In.sid) (Get-Date) } }
                    finally { $script:ChatShowHoldSeconds = $was }
                    return [ordered]@{ untilMs = (Get-NvRlMs $got) }
                }
            }
            'autohold' {
                Use-NvRlWorld $Name {
                    param($data)
                    $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir -Force
                    if ($null -ne $In.marker) { [IO.File]::WriteAllText((Join-Path $script:ChatqAutoDir "$($In.markerFile).json"), [string]$In.marker, $script:NvUtf8) }
                    $got = Use-NvClock ([string]$In.now) { Get-ChatqAutoHold $In.job @(Get-NvRlEntries $In.entries) (Get-Date) }
                    return [ordered]@{ untilMs = (Get-NvRlMs $got) }
                }
            }
            'terminal' {
                return [ordered]@{ terminal = [bool](Test-ChatqAutoTerminal $In.job @(Get-NvRlEntries $In.entries)) }
            }
            'action' {
                Use-NvRlWorld $Name {
                    param($data)
                    $jobPath = [string]$In.job.path
                    if ($jobPath.StartsWith('file:')) {
                        $p = Write-NvRlFile $data $In.file
                        foreach ($x in @(@($In.extra) | Where-Object { $_ -and $_.PSObject.Properties["rel"] })) {
                            $xp = Join-Path (Join-Path (Split-Path $p -Parent) $script:NvRlId) ([string]$x.rel)
                            $null = New-Item -ItemType Directory -Path (Split-Path $xp -Parent) -Force
                            [IO.File]::WriteAllText($xp, ((@($x.lines) -join "`n") + "`n"), $script:NvUtf8)
                            [IO.File]::SetLastWriteTimeUtc($xp, [datetime]::Parse([string]$x.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
                        }
                    }
                    if ($null -ne $In.config) { [IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson $In.config), $script:NvUtf8) }
                    $job = [pscustomobject][ordered]@{ provider = $In.job.provider; sessionId = $In.job.sessionId; path = (Resolve-NvRlJobPath $data $In.job.path); rule = (Get-ChatField $In.job 'rule') }
                    $counts = $In.shells
                    $script:ChatShellChildSeam = { param($p) $pr = $counts.PSObject.Properties[[string]$p]; if ($pr) { $pr.Value } else { $null } }.GetNewClosure()
                    try { $r = Use-NvClock ([string]$In.now) { Resolve-ChatqLiveAction $job @(Get-NvRlEntries $In.entries) (Get-Date) } }
                    finally { $script:ChatShellChildSeam = $null }
                    # the action in lower case: every caller compares it case-blind, and a
                    # liveIdle of STOP comes back as written
                    return [ordered]@{
                        action = ([string]$r.Action).ToLowerInvariant()
                        livePids = @(@($r.Live) | Where-Object { $null -ne $_ } | ForEach-Object { [int]$_.Pid })
                        why = $(if ($null -eq $r.Why) { $null } else { [string]$r.Why })
                        sinceMs = (Get-NvRlMs $r.Since)
                        note = $(if ($null -eq $r.Note) { $null } else { [string]$r.Note })
                        shellOnly = [bool]$r.ShellOnly
                        beside = [bool]$r.Beside
                    }
                }
            }
            default { throw "run-live: no kind '$kind'" }
        }
    }
}
