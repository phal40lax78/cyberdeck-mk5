# Whether a chat or its job went on at the PC after the phone was shown it:
# Get-ChatqLineRecord, Get-ChatqTypedAfter and Get-ChatqMovedOn over fixed
# transcripts and jobs. Loaded by tests\vectors.ps1.

function Get-NvMovedAt([string]$Clock) {
    # a time of 2026-10-15, UTC
    return "2026-10-15T$($Clock):00.000Z"
}

function Get-NvMovedMs([string]$Clock) {
    return [DateTimeOffset]::Parse((Get-NvMovedAt $Clock), [System.Globalization.CultureInfo]::InvariantCulture).ToUnixTimeMilliseconds()
}

function Get-NvMovedLine([string]$Clock, [string]$Kind = 'typed', [string]$Text = 'do it') {
    # one line of a Claude transcript, or with -Kind codex... of a rollout
    $t = Get-NvMovedAt $Clock
    $head = '{"parentUuid":null,"isSidechain":false,'
    $tail = ',"uuid":"u1","timestamp":"' + $t + '"}'
    $user = '"type":"user","message":{"role":"user","content":"' + $Text + '"}'
    switch ($Kind) {
        'typed' { return $head + $user + $tail }
        'human' { return $head + $user + ',"origin":{"kind":"human"}' + $tail }
        'assistant' { return $head + '"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"ok"}]}' + $tail }
        'tool' { return $head + '"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"' + $Text + '"}]}' + $tail }
        'side' { return '{"parentUuid":null,"isSidechain":true,' + $user + $tail }
        'meta' { return $head + $user + ',"isMeta":true' + $tail }
        'compact' { return $head + $user + ',"isCompactSummary":true' + $tail }
        'system' { return $head + $user + ',"promptSource":"system"' + $tail }
        'queued' { return $head + '"type":"attachment","attachment":{"type":"queued_command","prompt":"' + $Text + '","commandMode":"prompt","origin":{"kind":"human"}}' + $tail }
        'codex' { return '{"timestamp":"' + $t + '","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"' + $Text + '"}]}}' }
        'codex-reply' { return '{"timestamp":"' + $t + '","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"ok"}]}}' }
        default { throw "no line of kind $Kind" }
    }
}

function New-NvMovedLineCase([string]$Name, [string]$Line, [string]$Provider = 'claude', [bool]$Long = $false) {
    return ([ordered]@{ name = "line: $Name"; input = [ordered]@{ kind = 'line'; provider = $Provider; long = $Long; line = $Line } })
}

function New-NvMovedFileCase([string]$Name, $Lines, [string]$After, $More) {
    $in = [ordered]@{ kind = 'file'; provider = 'claude'; lines = @($Lines); after = (Get-NvMovedMs $After) }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return ([ordered]@{ name = "file: $Name"; input = $in })
}

function Get-NvMovedJob([string]$State, [string]$Ended, $More) {
    # a job that ran from 10:00 to -Ended, or has not ended
    $h = @([ordered]@{ at = (Get-NvMovedAt '09:00'); state = 'queued' })
    $end = $null
    if ($Ended) {
        $h += [ordered]@{ at = (Get-NvMovedAt '10:00'); state = 'running' }
        $h += [ordered]@{ at = (Get-NvMovedAt $Ended); state = $State }
        $end = Get-NvMovedAt $Ended
    }
    elseif ($State -eq 'running') { $h += [ordered]@{ at = (Get-NvMovedAt '10:00'); state = 'running' } }
    $j = [ordered]@{ id = '20261015-090000-ab12'; seq = 4; state = $State; attempts = 1; endedAt = $end; sessionId = 's-1'; provider = 'claude'; rule = 'title'; history = @($h) }
    if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
    return $j
}

function Get-NvMovedMark([string]$State, [string]$Ended, [int]$Attempts = 1) {
    return "$Attempts|$State|$(if ($Ended) { Get-NvMovedMs $Ended })"
}

function New-NvMovedJobCase([string]$Name, $Job, [string]$Mark, $Lines, $More) {
    $in = [ordered]@{ kind = 'job'; job = $Job; mark = $Mark; since = (Get-NvMovedAt '12:00'); lines = @($Lines); path = 'chat'; provider = 'claude'; sessionId = 's-1'; loose = $true; jobOnly = $false; jobs = @() }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return ([ordered]@{ name = "job: $Name"; input = $in })
}

function Expand-NvMovedLines($Lines) {
    foreach ($l in @($Lines)) {
        if ($l -is [string]) { $l }
        else { [string]$l.head + ('x' * [int]$l.n) + [string]$l.tail }
    }
}

function Get-NvMovedOffset([string[]]$Lines, [int]$Count) {
    $n = 0
    for ($i = 0; $i -lt $Count; $i++) { $n += $Lines[$i].Length + 1 }
    return $n
}

function Invoke-NvMoved($In) {
    if ($In.kind -eq 'line') {
        $r = Get-ChatqLineRecord ([string]$In.line) -Long:([bool]$In.long) -Provider ([string]$In.provider)
        return ([ordered]@{ at = $(if ($null -ne $r.At) { [int64]$r.At } else { $null }); dated = [bool]$r.Dated; typed = [bool]$r.Typed; human = [bool]$r.Human })
    }
    $dir = Enter-NvData 'phone-moved-on'
    try {
        $lines = [string[]]@(Expand-NvMovedLines $In.lines)
        $text = $lines -join "`n"
        if ($lines.Count -and -not $In.noEnd) { $text += "`n" }
        $chat = Join-Path $dir 'chat.jsonl'
        [System.IO.File]::WriteAllText($chat, $text, $script:NvUtf8)
        if ($In.kind -eq 'file') {
            $from = $null
            if (Get-NvHas $In 'fromLine') { $from = (Get-NvMovedOffset $lines ([int]$In.fromLine)) + [int]$In.fromPlus }
            elseif (Get-NvHas $In 'from') { $from = [int64]$In.from }
            $r = Get-ChatqTypedAfter -Path $chat -After ([int64]$In.after) -Skip @($In.skip) -From $from -Budget ([int64]$In.budget) -Provider ([string]$In.provider)
            return ([ordered]@{
                    at = $(if ($null -ne $r.At) { [int64]$r.At } else { $null })
                    reached = $(if ($null -ne $r.Reached) { [int64]$r.Reached } else { $null })
                    done = [bool]$r.Done
                })
        }
        New-ChatqDir $script:ChatqQueueDir
        foreach ($j in @($In.jobs)) {
            if ($j) { [System.IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir "$($j.id).json"), (ConvertTo-NvJson $j), $script:NvUtf8) }
        }
        $job = $null
        if ($In.job) {
            $job = Read-NvJson (ConvertTo-NvJson $In.job)
            if (Get-NvHas $In 'endLine') { $job | Add-Member -NotePropertyName endLen -NotePropertyValue (Get-NvMovedOffset $lines ([int]$In.endLine)) }
        }
        $sinceLen = if (Get-NvHas $In 'sinceLine') { Get-NvMovedOffset $lines ([int]$In.sinceLine) } else { $null }
        $path = switch ([string]$In.path) { 'chat' { $chat } 'gone' { Join-Path $dir 'gone.jsonl' } default { '' } }
        $r = Get-ChatqMovedOn -Job $job -Mark ([string]$In.mark) -Since $In.since -SinceLen $sinceLen -Path $path -Provider ([string]$In.provider) -SessionId ([string]$In.sessionId) -Loose:([bool]$In.loose) -JobOnly:([bool]$In.jobOnly)
        return ([ordered]@{ why = $r.Why; typedAt = $(if ($null -ne $r.TypedAt) { [int64]$r.TypedAt } else { $null }) })
    }
    finally { Exit-NvData }
}

Register-NvVector -Name 'phone-moved-on' -About ('Get-ChatqLineRecord, Get-ChatqTypedAfter and Get-ChatqMovedOn (src/phone.ps1), ' +
    'in Korea Standard Time. kind line: what one transcript line says (long: its two ends put together). kind file: the lines ' +
    '(a {head, n, tail} is head + n x + tail), each ended by a line feed unless noEnd, the newest prompt after `after` (epoch ms) ' +
    'outside the windows `skip`, read from the byte fromLine lines and fromPlus bytes in (or from), within budget. kind job: the ' +
    'job (endLine: its endLen, that many lines), the mark the phone saw, since, sinceLine lines in, the transcript (path chat, ' +
    'gone or none), the other jobs of the queue; the answer is why it moved on (null: it did not) and typedAt. Rust: movedon') -Cases {
    # --- one line --------------------------------------------------------------
    foreach ($k in 'typed', 'human', 'assistant', 'tool', 'side', 'meta', 'compact', 'system', 'queued') { New-NvMovedLineCase $k (Get-NvMovedLine '10:00' $k) }
    New-NvMovedLineCase 'a slash command' (Get-NvMovedLine '10:00' 'typed' '<command-name>/compact</command-name>\n<command-message>compact</command-message>\n<command-args></command-args>')
    New-NvMovedLineCase 'a queued note of a task' '{"isSidechain":false,"type":"attachment","attachment":{"type":"queued_command","prompt":"done","commandMode":"task-notification","origin":{"kind":"human"}},"uuid":"u1","timestamp":"2026-10-15T10:00:00.000Z"}'
    New-NvMovedLineCase 'a time inside, before the record''s own' '{"type":"user","toolUseResult":{"timestamp":"2020-01-01T00:00:00.000Z"},"message":{"role":"user","content":"hi"},"uuid":"u1","timestamp":"2026-10-15T10:00:00.000Z"}'
    New-NvMovedLineCase 'no time' '{"type":"user","message":{"role":"user","content":"hi"},"uuid":"u1"}'
    New-NvMovedLineCase 'a system record' '{"type":"system","subtype":"info","uuid":"u1","timestamp":"2026-10-15T10:00:00.000Z"}'
    New-NvMovedLineCase 'an empty prompt' (Get-NvMovedLine '10:00' 'typed' '')
    New-NvMovedLineCase 'a long prompt with an image' '{"type":"user","message":{"role":"user","content":[{"type":"image","source":{"type":"base64","data":"AAAAAAAA"}},{"type":"text","text":"what is this"}]},"uuid":"u1","timestamp":"2026-10-15T10:00:00.000Z"}' 'claude' $true
    New-NvMovedLineCase 'a long tool result' (Get-NvMovedLine '10:00' 'tool') 'claude' $true
    New-NvMovedLineCase 'codex, a prompt' (Get-NvMovedLine '10:00' 'codex' 'fix it') 'codex'
    New-NvMovedLineCase 'codex, a reply' (Get-NvMovedLine '10:00' 'codex-reply') 'codex'
    New-NvMovedLineCase 'codex, the AGENTS.md preamble' (Get-NvMovedLine '10:00' 'codex' '# AGENTS.md instructions for C:\\work') 'codex'
    New-NvMovedLineCase 'codex, the environment block' (Get-NvMovedLine '10:00' 'codex' '<environment_context>\n  <cwd>C:\\work</cwd>\n</environment_context>') 'codex'
    New-NvMovedLineCase 'codex, the IDE''s wrapper around a request' (Get-NvMovedLine '10:00' 'codex' '# Context from my IDE setup:\n\n## My request for Codex:\nfix it') 'codex'
    New-NvMovedLineCase 'codex, the IDE''s wrapper around nothing' (Get-NvMovedLine '10:00' 'codex' '# Context from my IDE setup:\n\n## Open tabs:\n- a.txt') 'codex'
    New-NvMovedLineCase 'codex, no time first' '{"type":"response_item","timestamp":"2026-10-15T10:00:00.000Z"}' 'codex'
    New-NvMovedLineCase 'codex, a compacted record' '{"timestamp":"2026-10-15T10:00:00.000Z","type":"compacted","payload":{"message":"summary"}}' 'codex'
    foreach ($c in @(
            , @('a long prompt', 'fix it')
            , @('a long preamble', '\n  # AGENTS.md instructions')
            , @('a long environment block', '<environment_context>')
            , @('a long block, its bracket escaped', '\u003cenvironment_context>')
            , @('a long wrapper with a request', '# Context from my IDE setup:\n## My request for Codex:\nfix')
            , @('a long wrapper with none', '# Context from my IDE setup:\n## Open tabs:'))) {
        New-NvMovedLineCase "codex, $($c[0])" (Get-NvMovedLine '10:00' 'codex' $c[1]) 'codex' $true
    }
    New-NvMovedLineCase 'codex, a long line with no text' '{"timestamp":"2026-10-15T10:00:00.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_image","image_url":"data:AAAA"}]}}' 'codex' $true

    # --- a transcript ----------------------------------------------------------
    $four = @((Get-NvMovedLine '10:00'), (Get-NvMovedLine '10:01' 'assistant'), (Get-NvMovedLine '11:00'), (Get-NvMovedLine '11:01' 'assistant'))
    New-NvMovedFileCase 'a prompt after' $four '10:30'
    New-NvMovedFileCase 'nothing after' $four '11:30'
    New-NvMovedFileCase 'from the start of a line' $four '09:00' ([ordered]@{ fromLine = 2 })
    New-NvMovedFileCase 'from inside a line' $four '09:00' ([ordered]@{ fromLine = 2; fromPlus = 5 })
    New-NvMovedFileCase 'from the end' $four '09:00' ([ordered]@{ fromLine = 4 })
    New-NvMovedFileCase 'from past the end' $four '10:30' ([ordered]@{ from = 999999 })
    New-NvMovedFileCase 'from 0' $four '10:30' ([ordered]@{ from = 0 })
    New-NvMovedFileCase 'more written than the budget' $four '09:00' ([ordered]@{ from = 0; budget = 100 })
    $huge = [ordered]@{ head = '{"type":"assistant","message":{"role":"assistant","content":"'; n = 300000; tail = '"},"uuid":"u2","timestamp":"2026-10-15T11:00:00.000Z"}' }
    New-NvMovedFileCase 'back past the budget' @((Get-NvMovedLine '10:00'), $huge) '09:00' ([ordered]@{ budget = 1000 })
    New-NvMovedFileCase 'back over a long line' @((Get-NvMovedLine '10:00'), $huge) '09:00'
    $image = [ordered]@{ head = '{"type":"user","message":{"role":"user","content":[{"type":"image","source":{"data":"'; n = 300000; tail = '"}},{"type":"text","text":"look"}]},"uuid":"u3","timestamp":"2026-10-15T11:30:00.000Z"}' }
    New-NvMovedFileCase 'a long prompt, back' @((Get-NvMovedLine '10:00' 'assistant'), $image, (Get-NvMovedLine '11:31' 'assistant')) '11:00'
    New-NvMovedFileCase 'a long prompt, written since' @((Get-NvMovedLine '10:00' 'assistant'), $image) '11:00' ([ordered]@{ fromLine = 1 })
    $window = @(, @((Get-NvMovedMs '10:55'), (Get-NvMovedMs '11:05')))
    New-NvMovedFileCase 'a job''s own prompt' $four '10:30' ([ordered]@{ skip = $window })
    New-NvMovedFileCase 'a job''s own prompt, written since' $four '10:30' ([ordered]@{ skip = $window; fromLine = 2 })
    New-NvMovedFileCase 'a person''s inside a job''s run' @((Get-NvMovedLine '10:00'), (Get-NvMovedLine '11:00' 'human')) '10:30' ([ordered]@{ skip = $window })
    New-NvMovedFileCase 'a prompt queued by a person' @((Get-NvMovedLine '10:00' 'assistant'), (Get-NvMovedLine '11:00' 'queued')) '10:30'
    New-NvMovedFileCase 'only what is no prompt' @((Get-NvMovedLine '10:00'), (Get-NvMovedLine '11:00' 'tool'), (Get-NvMovedLine '11:01' 'meta'), (Get-NvMovedLine '11:02' 'compact')) '10:30'
    New-NvMovedFileCase 'junk and blank lines' @((Get-NvMovedLine '11:00'), '', 'not json', '{"type":"summary"}') '10:30'
    New-NvMovedFileCase 'no line feed at the end' $four '10:30' ([ordered]@{ noEnd = $true })
    New-NvMovedFileCase 'an empty file' @() '10:30'
    New-NvMovedFileCase 'an older record written last ends the walk' @((Get-NvMovedLine '12:00'), (Get-NvMovedLine '10:00' 'assistant')) '11:00'
    New-NvMovedFileCase 'written since, out of order' @((Get-NvMovedLine '12:00'), (Get-NvMovedLine '10:00' 'assistant')) '11:00' ([ordered]@{ from = 0 })
    $rollout = @((Get-NvMovedLine '10:00' 'codex' 'fix it'), (Get-NvMovedLine '11:00' 'codex' 'and this'), (Get-NvMovedLine '11:01' 'codex-reply'))
    New-NvMovedFileCase 'a rollout' $rollout '10:30' ([ordered]@{ provider = 'codex' })
    New-NvMovedFileCase 'a rollout, a job''s own' $rollout '10:30' ([ordered]@{ provider = 'codex'; skip = $window })

    # --- a chat and its job ----------------------------------------------------
    $quiet = @((Get-NvMovedLine '10:00'), (Get-NvMovedLine '10:01' 'assistant'))
    $later = $quiet + @((Get-NvMovedLine '12:30'))
    $done = Get-NvMovedJob 'done' '11:00'
    $doneMark = Get-NvMovedMark 'done' '11:00'
    New-NvMovedJobCase 'as it was' $done $doneMark $quiet
    New-NvMovedJobCase 'typed since' $done $doneMark $later
    New-NvMovedJobCase 'typed after the job, before the alert' $done $doneMark ($quiet + @((Get-NvMovedLine '11:30')))
    New-NvMovedJobCase 'typed since, only what was written after read' $done $doneMark $later ([ordered]@{ sinceLine = 3 })
    New-NvMovedJobCase 'typed since the length it had' $done $doneMark $later ([ordered]@{ sinceLine = 2 })
    New-NvMovedJobCase 'queued then, running now' (Get-NvMovedJob 'running' $null) (Get-NvMovedMark 'queued' $null) $quiet
    New-NvMovedJobCase 'the running job''s own prompt' (Get-NvMovedJob 'running' $null) (Get-NvMovedMark 'queued' $null) $later
    New-NvMovedJobCase 'queued then, done now' $done (Get-NvMovedMark 'queued' $null 0) $quiet
    New-NvMovedJobCase 'queued then, done now, not loose' $done (Get-NvMovedMark 'queued' $null 0) $quiet ([ordered]@{ loose = $false })
    New-NvMovedJobCase 'ended again' $done (Get-NvMovedMark 'done' '10:30') $quiet
    New-NvMovedJobCase 'queued again' (Get-NvMovedJob 'queued' $null) $doneMark $quiet
    New-NvMovedJobCase 'stopped on a question since' (Get-NvMovedJob 'needs-input' '11:00') (Get-NvMovedMark 'queued' $null 0) $quiet
    New-NvMovedJobCase 'no mark' $done '' $quiet
    $asks = Get-NvMovedJob 'needs-input' '11:00'
    $asksMark = Get-NvMovedMark 'needs-input' '11:00'
    New-NvMovedJobCase 'answered in the chat' $asks $asksMark ($quiet + @((Get-NvMovedLine '11:30')))
    New-NvMovedJobCase 'answered, not loose' $asks $asksMark ($quiet + @((Get-NvMovedLine '11:30'))) ([ordered]@{ loose = $false })
    New-NvMovedJobCase 'still waiting on input' $asks $asksMark $quiet
    New-NvMovedJobCase 'answered, past its endLen' $asks $asksMark ($quiet + @((Get-NvMovedLine '11:30'))) ([ordered]@{ endLine = 2 })
    New-NvMovedJobCase 'nothing past its endLen' $asks $asksMark ($quiet + @((Get-NvMovedLine '11:30'))) ([ordered]@{ endLine = 3 })
    New-NvMovedJobCase 'the job''s own run' $done $doneMark @((Get-NvMovedLine '10:30')) ([ordered]@{ since = (Get-NvMovedAt '10:15') })
    New-NvMovedJobCase 'a person during the job''s run' $done $doneMark @((Get-NvMovedLine '10:30' 'human')) ([ordered]@{ since = (Get-NvMovedAt '10:15') })
    $phone = [ordered]@{ id = '20261015-120000-cd34'; seq = 5; state = 'done'; attempts = 1; sessionId = 's-1'; provider = 'claude'; rule = 'phone'; history = @([ordered]@{ at = (Get-NvMovedAt '12:20'); state = 'running' }, [ordered]@{ at = (Get-NvMovedAt '12:40'); state = 'done' }) }
    New-NvMovedJobCase 'another phone job''s run' $done $doneMark $later ([ordered]@{ jobs = @(, $phone) })
    $typed = [ordered]@{}
    foreach ($k in @($phone.Keys)) { $typed[$k] = $phone[$k] }
    $typed['rule'] = 'title'
    New-NvMovedJobCase 'another job''s run, not the phone''s' $done $doneMark $later ([ordered]@{ jobs = @(, $typed) })
    $else = [ordered]@{}
    foreach ($k in @($phone.Keys)) { $else[$k] = $phone[$k] }
    $else['sessionId'] = 's-2'
    New-NvMovedJobCase 'a phone job of another chat' $done $doneMark $later ([ordered]@{ jobs = @(, $else) })
    New-NvMovedJobCase 'no job, typed since' $null '' $later
    New-NvMovedJobCase 'no job, nothing since' $null '' $quiet
    New-NvMovedJobCase 'no time to look from' $done $doneMark $later ([ordered]@{ since = $null })
    foreach ($p in 'copilotcli', 'antigravity') { New-NvMovedJobCase "typed since, a $p chat" $null '' $later ([ordered]@{ provider = $p }) }
    New-NvMovedJobCase 'typed since, a codex chat' $null '' @((Get-NvMovedLine '12:30' 'codex' 'fix it')) ([ordered]@{ provider = 'codex' })
    New-NvMovedJobCase 'no provider named, the job''s own' $done $doneMark $later ([ordered]@{ provider = '' })
    New-NvMovedJobCase 'the transcript gone' $done $doneMark $later ([ordered]@{ path = 'gone' })
    New-NvMovedJobCase 'no transcript' $done $doneMark $later ([ordered]@{ path = 'none' })
    New-NvMovedJobCase 'the job alone, typed since' $done $doneMark $later ([ordered]@{ jobOnly = $true; loose = $false })
    New-NvMovedJobCase 'the job alone, run again' $done (Get-NvMovedMark 'failed' '10:30') $quiet ([ordered]@{ jobOnly = $true; loose = $false })
} -Expect {
    param($In, $Name)
    Use-NvTimeZone 'Korea Standard Time' {
        Use-NvCulture 'en-US' { $script:NvMovedAnswer = Invoke-NvMoved $In }
    }
    return $script:NvMovedAnswer
}
