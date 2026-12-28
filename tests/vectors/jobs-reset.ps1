# tests/vectors/jobs-reset.ps1: native/vectors/jobs-reset.json - a finished job
# queued again, as the console's Requeue button does it: Reset-ChatqJob
# (src/commands.ps1) over the job found by its id (Find-ChatqJob -Exact), with
# Read-ChatqPrompt and Test-ChatqPromptLanded (src/queue.ps1) reading the chat's
# transcript, and Set-ChatqJobState's history entry and jobs.log line.
# Rust: chatq-core's requeue::reset_job, read by
# native/crates/chatq-core/tests/jobs_reset.rs; the console's wrapper of it,
# chatq-overlay-collect's requeue::reset_job, by
# native/overlay/collect/tests/jobs_reset.rs, over the cases with no mode.
#
# An input is one call: the data/ it starts with - files {path, text | hex}, a
# path under data/ with "/" between its names, its content as UTF-8 text or as
# bytes in hex; {D} in the text of a .json file is that data/'s own path, JSON
# escaped (a job's `path` to its transcript) - and the job's id, and, where the
# case is a phone's requeue, Reset-ChatqJob's -Mode as input.mode. The clock is
# input.now, which Get-ChatqStamp and the jobs.log lines read.
# viaStep: the call is one the console leaves to the step - a chat with a line
# that is a list of two records, a Codex chat with a `payload` that is a list or
# a `content` with a list among its parts (PowerShell reads each member of
# those, Rust does not), or one with no history. The answer is what the step
# does; the Rust side says so and writes nothing, which its runner asserts, and
# compares nothing else.
#
# A Codex chat's transcript (Test-ChatqPromptLanded's Codex branch) is read as
# a Claude chat's is: the user's turn is a line holding "role":"user" (else
# "role": "user", whichever of the two the text has first), its words the
# input_text parts of payload.content joined by a space, and the prompt is
# looked for at the start of them or anywhere in them (the IDE wraps a Codex
# prompt in context).
#
# The answer is {result, error, landed, files, log}. result: queued, refused
# (error is Reset-ChatqJob's), gone (Find-ChatqJob -Exact finds none: no file
# holds the id, or two do) or threw. landed is Reset-ChatqJob's own. files is
# every file of data/ afterwards but logs/jobs.log and the lock files: a .json
# read back as JSON (all text in a viaStep case) with data/'s path put back as
# {D}, any other as text; by path, sorted ordinally. log is jobs.log's lines
# with the stamp cut off.
#
# What the vector leaves out: a number JSON cannot hold (`NaN`), which 5.1
# writes back bare and Rust as text (native/SPEC.md 8; a unit test of
# chatq-core's jobs holds it);
# a job file removed between Find-ChatqJob and
# the save, which PowerShell makes again (Set-ChatqJobState saves without
# -Existing) and Rust does not; and -Mode, which the console does not pass.

$script:NvJobsResetNow = '2026-10-19T20:30:15.2500001Z'
$script:NvJobsResetId = '20261019-203015-0c0c'
$script:NvJobsResetPath = '{D}/t/chat.jsonl'
$script:NvJobsResetStart = '2026-10-19T12:00:00.0000001Z'
$script:NvJobsResetEnd = '2026-10-19T12:30:00.0000001Z'
$script:NvJobsResetPrompt = "<!-- chatq: prompt for 'Fix the build'. -->`n`nFix the build and run the tests."
$script:NvJobsResetWords = 'Fix the build and run the tests.'

function New-NvJobsResetJob {
    # a job as a PowerShell watcher leaves it in its file, after its run
    param([string]$Id = $script:NvJobsResetId, [string]$State = 'failed', $Seq = 4, [string]$Title = 'Fix the build', [string]$PromptFile = '#4 Fix the build.md',
        $Path = $null, $StartedAt = $script:NvJobsResetStart, $EndedAt = $script:NvJobsResetEnd, $Extra)
    $at = '2026-10-19T11:00:00.1234567Z'
    $j = [ordered]@{
        v = 1; id = $Id; seq = $Seq; provider = 'claude'; sessionId = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b0b'
        title = $Title; group = 'proj'; path = $Path; cwd = 'proj'; home = $null; kind = 'prompt'; promptFile = $PromptFile
        mode = $null; modeAtQueue = 'default'; model = $null; runModel = $null; first = $null; state = $State
        attempts = 1; retryAs = 'full'; autoContinue = $true; createdAt = $at; startedAt = $StartedAt; endedAt = $EndedAt
        runnerPid = $null; result = [ordered]@{ kind = 'failed'; reason = 'the run stopped' }; sendNow = $false
        history = @([ordered]@{ at = $at; state = 'queued'; why = 'added' }, [ordered]@{ at = $StartedAt; state = 'running'; why = 'started' }, [ordered]@{ at = $EndedAt; state = $State; why = 'ended' })
    }
    if ($Extra) { foreach ($k in @($Extra.Keys)) { $j[$k] = $Extra[$k] } }
    return $j
}

function New-NvJobsResetFile([string]$Path, [string]$Text) {
    return [ordered]@{ path = $Path; text = $Text }
}

function New-NvJobsResetJobFile([string]$Name, $Data) {
    return (New-NvJobsResetFile "queue/$Name" (ConvertTo-NvJson $Data -Compress))
}

function Get-NvJobsResetStock {
    # a job's files: its job file and its prompt, which holds the head the queue writes
    param($Job, [string]$Prompt = $script:NvJobsResetPrompt, [switch]$NoPrompt)
    if (-not $Job) { $Job = New-NvJobsResetJob }
    $out = @(New-NvJobsResetJobFile "$($Job['id']).json" $Job)
    if (-not $NoPrompt) { $out += , (New-NvJobsResetFile 'queue/#4 Fix the build.md' $Prompt) }
    return $out
}

function New-NvJobsResetTurn {
    # a record of the chat's transcript, compact as Claude writes it
    param($Content, $At = '2026-10-19T12:00:05.0000000Z', [string]$Type = 'user', [switch]$Meta)
    $o = [ordered]@{ type = $Type }
    if ($At) { $o['timestamp'] = $At }
    if ($Meta) { $o['isMeta'] = $true }
    $o['message'] = [ordered]@{ role = 'user'; content = $Content }
    return (ConvertTo-NvJson $o -Compress)
}

function New-NvJobsResetCodexTurn {
    # a record of a Codex rollout, compact as Codex writes it: a message of the
    # payload, its content the parts of the turn. -Spaced puts a space after
    # the colon of "role":"user", as a writer that pads its JSON does
    param($Content, $At = '2026-10-19T12:00:05.0000000Z', [string]$Role = 'user', [switch]$Spaced)
    $o = [ordered]@{}
    if ($At) { $o['timestamp'] = $At }
    $o['type'] = 'response_item'
    $o['payload'] = [ordered]@{ type = 'message'; role = $Role; content = $Content }
    $t = ConvertTo-NvJson $o -Compress
    if ($Spaced) { $t = $t.Replace('"role":"user"', '"role": "user"') }
    return $t
}

function New-NvJobsResetChat {
    # the transcript file, one record a line
    param([string[]]$Lines)
    return (New-NvJobsResetFile 't/chat.jsonl' (($Lines -join "`n") + "`n"))
}

function New-NvJobsResetCase {
    param([Parameter(Mandatory)][string]$Name, $Files = @(), [string]$Id = $script:NvJobsResetId, [switch]$ViaStep, [string]$Mode)
    $in = [ordered]@{ now = $script:NvJobsResetNow; op = 'reset'; id = $Id; files = @($Files) }
    if ($Mode) { $in['mode'] = $Mode }
    if ($ViaStep) { $in['viaStep'] = $true }
    return [ordered]@{ name = $Name; input = $in }
}

function Get-NvJobsResetAnswer {
    # the call: its result word, Reset-ChatqJob's Error, and its Landed
    param($In)
    $j = Find-ChatqJob ([string]$In.id) -Exact
    if (-not $j) { return [ordered]@{ result = 'gone'; error = ''; landed = $false } }
    try { $r = Reset-ChatqJob $j ([string]$In.mode) }
    catch { return [ordered]@{ result = 'threw'; error = ''; landed = $false } }
    if ($r.Error) { return [ordered]@{ result = 'refused'; error = [string]$r.Error; landed = [bool]$r.Landed } }
    return [ordered]@{ result = 'queued'; error = ''; landed = [bool]$r.Landed }
}

Register-NvVector -Name 'jobs-reset' -About 'a finished job queued again, as the console''s Requeue button does it: Reset-ChatqJob (src/commands.ps1) over the job Find-ChatqJob -Exact finds - only from failed, needs-input, done or skipped; retryAs continue where the prompt already landed (the state needs-input or done, a retryAs already continue, or Test-ChatqPromptLanded over the chat''s transcript, a Claude turn or a Codex one (its input_text parts, the prompt at their start or anywhere in them), from startedAt, else endedAt, but never behind a question: result.behindAsk), else full; autoContinue false, the defer and retry stamps null, the counts 0; Set-ChatqJobState queued requeued (the history entry, the jobs.log line). input: now, files {path under data/, text | hex; {D} in a .json file is data/''s path}, op reset, id, viaStep (a transcript line that is a list of two records, a Codex payload or content with a list in it, and a job with no history: the Rust side answers none and writes nothing). expect: {result: queued | refused | gone | threw, error, landed, files: every file of data/ but logs/jobs.log and the locks, a .json read back with data/ put back as {D}, by path; log: jobs.log''s lines, the stamp cut off}. Rust: requeue::reset_job' -Cases {
    $id = $script:NvJobsResetId
    $id2 = '20261019-203016-0c0d'
    $hangul = -join @([char]0xD55C, [char]0xAE00)
    $path = $script:NvJobsResetPath
    $words = $script:NvJobsResetWords
    $mk = { param($n, $files, [switch]$ViaStep) New-NvJobsResetCase -Name $n -Files $files -ViaStep:$ViaStep }
    $stock = { param($state, $extra) Get-NvJobsResetStock (New-NvJobsResetJob -State $state -Extra $extra) }
    $chat = { param($lines, $extra, $state) $s = if ($state) { $state } else { 'failed' }; $e = [ordered]@{}; if ($extra) { foreach ($k in @($extra.Keys)) { $e[$k] = $extra[$k] } }; @(Get-NvJobsResetStock (New-NvJobsResetJob -State $s -Path $path -Extra $e)) + @(New-NvJobsResetChat $lines) }
    $turn = { param($t, $at) New-NvJobsResetTurn $t $at }
    $other = & $turn 'Something else entirely.' '2026-10-19T12:00:03.0000000Z'
    $hit = & $turn $words '2026-10-19T12:00:05.0000000Z'

    # --- the states it queues again from, and those it does not -------------------------
    foreach ($s in 'failed', 'needs-input', 'done', 'skipped') {
        & $mk "state: a $s job is queued again" (& $stock $s)
    }
    & $mk 'state: the state in another case is the state' (& $stock 'DONE')
    foreach ($s in 'queued', 'running', 'cancelling', 'waiting', 'Queued') {
        & $mk "state: a $s job is not finished" (& $stock $s)
    }
    & $mk 'state: a job with no state is not finished' @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; title = 'T'; history = @() })))
    & $mk 'state: the seq a string' (Get-NvJobsResetStock (New-NvJobsResetJob -State 'running' -Seq '12'))
    & $mk 'state: the seq a string, queued again' (Get-NvJobsResetStock (New-NvJobsResetJob -State 'done' -Seq '12'))
    & $mk 'state: the other jobs'' files are not touched' (@(& $stock 'failed') + @(Get-NvJobsResetStock (New-NvJobsResetJob -Id $id2 -State 'failed' -Title 'the other')))

    # --- what it changes ---------------------------------------------------------------------
    $busy = [ordered]@{ deferUntil = '2026-10-20T01:00:00.0000000Z'; deferredSince = '2026-10-19T20:00:00.0000000Z'; retryAt = '2026-10-19T21:00:00.0000000Z'; noProgress = 3; netRetries = 5; autoContinue = $true; retryAs = 'full' }
    & $mk 'changes: the defer and retry fields are cleared, the counts start over' (& $stock 'failed' $busy)
    & $mk 'changes: a job that has none of those fields gets them at the end' @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'failed'; title = 'T'; history = @([ordered]@{ at = '2026-10-19T11:00:00.1234567Z'; state = 'queued'; why = 'added' }) })))
    & $mk 'changes: a property in another case keeps its spelling' @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; State = 'failed'; title = 'T'; RetryAs = 'full'; NoProgress = 2; history = @() })))
    & $mk 'changes: a Korean title and the log line' (Get-NvJobsResetStock (New-NvJobsResetJob -State 'failed' -Title "$hangul $([char]0xB7) job"))
    & $mk 'changes: the job''s other fields are kept as they are' @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'done'; title = 'T'; note = 'x'; nested = [ordered]@{ deep = @(1, [ordered]@{ k = $null }) }; history = @([ordered]@{ at = '2026-10-19T11:00:00.1234567Z'; state = 'queued'; why = 'added' }) })))
    & $mk 'changes: a job file named otherwise' @((New-NvJobsResetJobFile 'misnamed.json' (New-NvJobsResetJob)), (New-NvJobsResetFile 'queue/#4 Fix the build.md' $script:NvJobsResetPrompt))
    New-NvJobsResetCase -Name 'changes: the id asked for in upper case finds the job' -Files (& $stock 'failed') -Id $id.ToUpperInvariant()
    & $mk 'changes: a single history entry stays one before the new one' @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'failed'; title = 'T'; history = [ordered]@{ at = '2026-10-19T11:00:00.1234567Z'; state = 'queued'; why = 'added' } })))
    & $mk 'changes: an empty history gets the one entry' @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'failed'; title = 'T'; history = @() })))
    & $mk 'changes: a null history is a list of one null' @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'failed'; title = 'T'; history = $null })))

    # --- the prompt landed, by the state and by retryAs -----------------------------------------
    & $mk 'landed: a failed job whose prompt never reached the chat goes in full' (& $stock 'failed')
    & $mk 'landed: needs-input is landed' (& $stock 'needs-input')
    & $mk 'landed: done is landed' (& $stock 'done')
    & $mk 'landed: skipped is not landed by its state' (& $stock 'skipped')
    & $mk 'landed: a retryAs already continue is landed' (& $stock 'failed' ([ordered]@{ retryAs = 'continue' }))
    & $mk 'landed: continue in another case is continue' (& $stock 'failed' ([ordered]@{ retryAs = 'Continue' }))
    & $mk 'landed: a retryAs of full says nothing' (& $stock 'failed' ([ordered]@{ retryAs = 'full' }))
    & $mk 'landed: a retryAs of true is continue as well' (& $stock 'failed' ([ordered]@{ retryAs = $true }))
    & $mk 'landed: a retryAs a list holding continue' (& $stock 'failed' ([ordered]@{ retryAs = @('full', 'continue') }))
    & $mk 'landed: a retryAs null' (& $stock 'failed' ([ordered]@{ retryAs = $null }))

    # --- parked behind a question: its prompt never went in --------------------------------------
    $ask = [ordered]@{ kind = 'failed'; behindAsk = $true }
    & $mk 'parked: needs-input behind an ask goes in full' (& $stock 'needs-input' ([ordered]@{ result = $ask }))
    & $mk 'parked: done behind an ask goes in full' (& $stock 'done' ([ordered]@{ result = $ask }))
    & $mk 'parked: a retryAs of continue behind an ask goes in full' (& $stock 'failed' ([ordered]@{ result = $ask; retryAs = 'continue' }))
    & $mk 'parked: a transcript that holds the prompt, behind an ask' (& $chat @($hit) ([ordered]@{ result = $ask }))
    & $mk 'parked: behindAsk false is no ask' (& $stock 'done' ([ordered]@{ result = [ordered]@{ kind = 'done'; behindAsk = $false } }))
    & $mk 'parked: behindAsk in another case is the ask' (& $stock 'done' ([ordered]@{ result = [ordered]@{ kind = 'failed'; BehindAsk = $true } }))
    & $mk 'parked: behindAsk a word is an ask' (& $stock 'done' ([ordered]@{ result = [ordered]@{ behindAsk = 'yes' } }))
    & $mk 'parked: a result with no ask' (& $stock 'done' ([ordered]@{ result = [ordered]@{ kind = 'done' } }))
    & $mk 'parked: a result that is a word' (& $stock 'done' ([ordered]@{ result = 'done' }))
    & $mk 'parked: no result at all' (& $stock 'done' ([ordered]@{ result = $null }))

    # --- the prompt landed, by the transcript -------------------------------------------------------
    & $mk 'transcript: the prompt is there after the start' (& $chat @($other, $hit))
    & $mk 'transcript: other words only' (& $chat @($other))
    & $mk 'transcript: no turn at all' (& $chat @((New-NvJobsResetTurn 'x' '2026-10-19T12:00:05.0000000Z' 'assistant')))
    & $mk 'transcript: the chat file is not there' (Get-NvJobsResetStock (New-NvJobsResetJob -Path $path))
    & $mk 'transcript: the job names no chat' (Get-NvJobsResetStock (New-NvJobsResetJob -Path $null))
    & $mk 'transcript: the chat file is a folder' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path '{D}/t')) + @(New-NvJobsResetFile 't/x.txt' 'x'))
    & $mk 'transcript: an empty chat file' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path)) + @(New-NvJobsResetFile 't/chat.jsonl' ''))
    & $mk 'transcript: skipped, the prompt there' (& $chat @($hit) $null 'skipped')
    & $mk 'transcript: a prompt that went in as a list of text parts' (& $chat @((& $turn @([ordered]@{ type = 'text'; text = $words }) '2026-10-19T12:00:05.0000000Z')))
    & $mk 'transcript: parts joined by a space' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt "<!-- chatq: x -->`n`nFix the build`nand run it.") + @(New-NvJobsResetChat @((& $turn @([ordered]@{ type = 'text'; text = 'Fix the build' }, [ordered]@{ type = 'image'; source = 'x' }, [ordered]@{ type = 'text'; text = 'and run it.' }) '2026-10-19T12:00:05.0000000Z'))))
    & $mk 'transcript: the turn goes on past the prompt' (& $chat @((& $turn "$words And then some more." '2026-10-19T12:00:05.0000000Z')))
    & $mk 'transcript: the words in the middle of a turn are not it' (& $chat @((& $turn "Please $words" '2026-10-19T12:00:05.0000000Z')))
    & $mk 'transcript: white space is one space' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt "<!-- chatq: x -->`r`n`r`n  Fix   the`tbuild`r`nand run the tests.  ") + @(New-NvJobsResetChat @((& $turn "  Fix the build and run`n the tests.`n" '2026-10-19T12:00:05.0000000Z'))))
    & $mk 'transcript: letters in another case are other letters' (& $chat @((& $turn $words.ToUpperInvariant() '2026-10-19T12:00:05.0000000Z')))
    & $mk 'transcript: the content a number' (& $chat @((& $turn 7 '2026-10-19T12:00:05.0000000Z')))
    & $mk 'transcript: the content null' (& $chat @((& $turn $null '2026-10-19T12:00:05.0000000Z')))
    & $mk 'transcript: a line that is no JSON is passed over' (& $chat @('{"type":"user" not json', $hit))
    & $mk 'transcript: a line that is a list of one record' (& $chat @(('[' + $hit + ']')))
    & $mk 'transcript: a line that is a list of two records' (& $chat @(('[' + $hit + ',' + $hit + ']'))) -ViaStep
    & $mk 'transcript: a line that is a record with no message' (& $chat @('{"type":"user","timestamp":"2026-10-19T12:00:05.0000000Z"}'))
    & $mk 'transcript: a tool result with the prompt in it is not a turn' (& $chat @((& $turn @([ordered]@{ type = 'tool_result'; content = $words }) '2026-10-19T12:00:05.0000000Z')))
    & $mk 'transcript: a meta record is still a turn' (& $chat @((New-NvJobsResetTurn $words '2026-10-19T12:00:05.0000000Z' 'user' -Meta)))
    & $mk 'transcript: a turn that quotes a system reminder is still a turn' (& $chat @((& $turn "$words <system-reminder>x</system-reminder>" '2026-10-19T12:00:05.0000000Z')))
    & $mk 'transcript: the prompt text in Korean' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt "<!-- chatq: x -->`n`n$hangul $hangul") + @(New-NvJobsResetChat @((& $turn "$hangul $hangul" '2026-10-19T12:00:05.0000000Z'))))

    # the first 60 characters are looked for, counted in UTF-16 units
    $long = 'abcdefghij' * 7
    $longPrompt = "<!-- chatq: x -->`n`n$long"
    & $mk 'transcript: only the first 60 characters are asked for' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt $longPrompt) + @(New-NvJobsResetChat @((& $turn ($long.Substring(0, 60) + 'XYZ') '2026-10-19T12:00:05.0000000Z'))))
    & $mk 'transcript: a difference at the 60th character' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt $longPrompt) + @(New-NvJobsResetChat @((& $turn ($long.Substring(0, 59) + 'X') '2026-10-19T12:00:05.0000000Z'))))
    & $mk 'transcript: a turn shorter than the 60 is not it' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt $longPrompt) + @(New-NvJobsResetChat @((& $turn ($long.Substring(0, 59)) '2026-10-19T12:00:05.0000000Z'))))
    $face = [char]::ConvertFromUtf32(0x1F600)
    $cut = ('a' * 59) + $face + 'tail'
    & $mk 'transcript: a pair of surrogates cut by the 60 units' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt "<!-- chatq: x -->`n`n$cut") + @(New-NvJobsResetChat @((& $turn $cut '2026-10-19T12:00:05.0000000Z'))))
    & $mk 'transcript: a pair of surrogates cut, another face' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt "<!-- chatq: x -->`n`n$cut") + @(New-NvJobsResetChat @((& $turn (('a' * 59) + [char]::ConvertFromUtf32(0x1F601) + 'tail') '2026-10-19T12:00:05.0000000Z'))))

    # Claude Code records a slash command as tags, not the words sent
    $slash = { param($sent, $turnText, $prov) @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra $(if ($prov) { [ordered]@{ provider = $prov } })) -Prompt "<!-- chatq: x -->`n`n$sent") + @(New-NvJobsResetChat @((& $turn $turnText '2026-10-19T12:00:05.0000000Z')))) }
    $slashTags = "<command-message>save-resume</command-message>`n<command-name>/save-resume</command-name>`n<command-args>resume</command-args>"
    & $mk 'transcript: a slash command with arguments' (& $slash '/save-resume resume' $slashTags)
    & $mk 'transcript: a slash command with no arguments' (& $slash '/compact' "<command-message>compact</command-message>`n<command-name>/compact</command-name>`n<command-args></command-args>")
    & $mk 'transcript: a slash command with no args tag' (& $slash '/compact' "<command-message>compact</command-message>`n<command-name>/compact</command-name>")
    & $mk 'transcript: a slash command, the name tag first' (& $slash '/save-resume resume' "<command-name>/save-resume</command-name>`n<command-message>save-resume</command-message>`n<command-args>resume</command-args>")
    & $mk 'transcript: a slash command, arguments over two lines' (& $slash '/review the card and more' "<command-name>/review</command-name>`n<command-args>the card`nand more</command-args>")
    & $mk 'transcript: a different slash command' (& $slash '/save-other resume' $slashTags)
    & $mk 'transcript: a different argument to the slash command' (& $slash '/save-resume other' $slashTags)
    & $mk 'transcript: a slash command prompt past 60 characters' (& $slash ('/review ' + ('x' * 70)) ("<command-name>/review</command-name>`n<command-args>" + ('x' * 70) + '</command-args>'))
    & $mk 'transcript: a Codex turn of slash tags is not rebuilt' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra ([ordered]@{ provider = 'codex' })) -Prompt "<!-- chatq: x -->`n`n/save-resume resume") + @(New-NvJobsResetChat @((New-NvJobsResetCodexTurn @([ordered]@{ type = 'input_text'; text = $slashTags }) '2026-10-19T12:00:05.0000000Z'))))

    # the prompt file is the one as it is now
    & $mk 'prompt: the head and the white space round it are not asked for' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt "  `n<!--chatq:x`ny-->  `r`n`t$words  ") + @(New-NvJobsResetChat @($hit)))
    & $mk 'prompt: a prompt with no head' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt $words) + @(New-NvJobsResetChat @($hit)))
    & $mk 'prompt: a head that is never closed is no head' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt "<!-- chatq: x`n$words") + @(New-NvJobsResetChat @($hit)))
    & $mk 'prompt: edited since it was queued' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt "<!-- chatq: x -->`n`nSomething I wrote later.") + @(New-NvJobsResetChat @($hit)))
    & $mk 'prompt: the file is not there' @(@(Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -NoPrompt) + @(New-NvJobsResetChat @($hit)))
    & $mk 'prompt: only a head' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -Prompt "<!-- chatq: x -->`n") + @(New-NvJobsResetChat @($hit)))
    & $mk 'prompt: a file with a byte order mark' @((New-NvJobsResetJobFile "$id.json" (New-NvJobsResetJob -Path $path)), ([ordered]@{ path = 'queue/#4 Fix the build.md'; hex = ('efbbbf' + (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes($script:NvJobsResetPrompt)))) }), (New-NvJobsResetChat @($hit)))
    & $mk 'prompt: the prompt file is a folder' @(@(Get-NvJobsResetStock (New-NvJobsResetJob -Path $path) -NoPrompt) + @(New-NvJobsResetFile 'queue/#4 Fix the build.md/x.txt' 'x') + @(New-NvJobsResetChat @($hit)))
    & $mk 'prompt: needs-input asks for no prompt' (Get-NvJobsResetStock (New-NvJobsResetJob -State 'needs-input') -NoPrompt)
    & $mk 'prompt: a job that names no prompt file where none is wanted' @((New-NvJobsResetJobFile "$id.json" (New-NvJobsResetJob -State 'done' -PromptFile '')))
    & $mk 'prompt: a job that names no prompt file reads as no prompt' @((New-NvJobsResetJobFile "$id.json" (New-NvJobsResetJob -PromptFile '')))

    # --- from when the transcript is looked at ---------------------------------------------------------
    $at = { param($s) & $turn $words $s }
    & $mk 'since: a turn from before the run is an earlier one' (& $chat @((& $at '2026-10-19T11:30:00.0000000Z')))
    & $mk 'since: a turn 3 seconds before the start is the run''s' (& $chat @((& $at '2026-10-19T11:59:57.0000001Z')))
    & $mk 'since: a turn 5 seconds before the start is the run''s' (& $chat @((& $at '2026-10-19T11:59:55.0000001Z')))
    & $mk 'since: a turn 6 seconds before the start is not' (& $chat @((& $at '2026-10-19T11:59:54.0000001Z')))
    & $mk 'since: an earlier turn and the run''s own' (& $chat @((& $at '2026-10-19T11:30:00.0000000Z'), (& $at '2026-10-19T12:00:02.0000000Z')))
    & $mk 'since: the turn stamped with an offset' (& $chat @((& $at '2026-10-19T21:00:05.0000000+09:00')))
    & $mk 'since: an earlier turn stamped with an offset' (& $chat @((& $at '2026-10-19T20:00:05.0000000+09:00')))
    & $mk 'since: the turn stamped to the millisecond' (& $chat @((& $at '2026-10-19T12:00:05.123Z')))
    & $mk 'since: the turn stamped with no zone' (& $chat @((& $at '2026-10-19T12:00:05')))
    & $mk 'since: a turn with no time of its own is passed over' (& $chat @((New-NvJobsResetTurn $words $null)))
    & $mk 'since: a turn whose time is no time is passed over' (& $chat @((& $at 'sometime')))
    & $mk 'since: a job that never started is looked at from its end: after' (& $chat @((& $at '2026-10-19T12:30:05.0000000Z')) ([ordered]@{ startedAt = $null }))
    & $mk 'since: a job that never started, a turn before its end is an earlier one' (& $chat @((& $at '2026-10-19T12:00:05.0000000Z')) ([ordered]@{ startedAt = $null }))
    & $mk 'since: a job that never started, a turn 5 seconds before its end' (& $chat @((& $at '2026-10-19T12:29:55.0000001Z')) ([ordered]@{ startedAt = $null }))
    & $mk 'since: a start that is an empty word is none' (& $chat @((& $at '2026-10-19T12:30:05.0000000Z')) ([ordered]@{ startedAt = '' }))
    & $mk 'since: a job with neither start nor end takes any turn' (& $chat @((& $at '2026-10-19T08:00:00.0000000Z')) ([ordered]@{ startedAt = $null; endedAt = $null }))
    & $mk 'since: no start nor end, a turn with no time is a turn' (& $chat @((New-NvJobsResetTurn $words $null)) ([ordered]@{ startedAt = $null; endedAt = $null }))
    & $mk 'since: a start that is no time looks at every turn' (& $chat @((& $at '2026-10-19T08:00:00.0000000Z')) ([ordered]@{ startedAt = 'yesterday-ish' }))
    & $mk 'since: a start with no zone' (& $chat @((& $at '2026-10-19T12:00:05.0000000Z')) ([ordered]@{ startedAt = '2026-10-19T12:00:00' }))

    # the last 40 turns of the chat
    $filler = @(1..39 | ForEach-Object { & $turn "Another $_." '2026-10-19T12:10:00.0000000Z' })
    & $mk 'window: the prompt then 39 turns is among the last 40' (& $chat (@($hit) + $filler))
    & $mk 'window: the prompt then 40 turns is past them' (& $chat (@($hit) + $filler + @((& $turn 'Another 40.' '2026-10-19T12:10:00.0000000Z'))))

    # --- a Codex chat ----------------------------------------------------------------------------------------
    $cx = [ordered]@{ provider = 'codex' }
    $cchat = { param($lines, $extra, $state) $e = [ordered]@{ provider = 'codex' }; if ($extra) { foreach ($k in @($extra.Keys)) { $e[$k] = $extra[$k] } }; & $chat $lines $e $state }
    $part = { param($t) [ordered]@{ type = 'input_text'; text = $t } }
    $cturn = { param($t, $at) New-NvJobsResetCodexTurn @(& $part $t) $at }
    $cprompt = { param($prompt, $lines, $crlf) $f = New-NvJobsResetChat $lines; if ($crlf) { $f = New-NvJobsResetFile 't/chat.jsonl' (($lines -join "`r`n") + "`r`n") }; @(Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra $cx) -Prompt "<!-- chatq: x -->`n`n$prompt") + @($f) }
    $cat = '2026-10-19T12:00:05.0000000Z'
    $cother = & $cturn 'Something else entirely.' '2026-10-19T12:00:03.0000000Z'
    $chit = & $cturn $words $cat
    $ide = "# Context from my IDE setup:`n`n## Active file: src/a.ps1`n`n## My request for Codex:`n"

    # the prompt landed, by the transcript: where it is and is not
    & $mk 'codex: the prompt is there after the start' (& $cchat @($cother, $chit))
    & $mk 'codex: other words only' (& $cchat @($cother))
    & $mk 'codex: the provider in another case' (& $cchat @($chit) ([ordered]@{ provider = 'Codex' }))
    & $mk 'codex: the provider in upper case' (& $cchat @($chit) ([ordered]@{ provider = 'CODEX' }))
    & $mk 'codex: another provider reads the chat as Claude''s' (& $cchat @($chit) ([ordered]@{ provider = 'codex-cli' }))
    & $mk 'codex: a Claude job does not read a Codex turn' (& $chat @($chit))
    & $mk 'codex: skipped, the prompt there' (& $cchat @($chit) $null 'skipped')
    & $mk 'codex: the chat file is not there' (Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra $cx))
    & $mk 'codex: an empty chat file' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra $cx)) + @(New-NvJobsResetFile 't/chat.jsonl' ''))
    & $mk 'codex: the job names no chat' (Get-NvJobsResetStock (New-NvJobsResetJob -Path $null -Extra $cx))
    & $mk 'codex: the prompt wrapped in the IDE''s context is found inside the turn' (& $cchat @((& $cturn "$ide$words" $cat)))
    & $mk 'codex: the words in the middle of a turn are it' (& $cchat @((& $cturn "Please $words" $cat)))
    & $mk 'codex: the turn goes on past the prompt' (& $cchat @((& $cturn "$words And then some more." $cat)))
    & $mk 'codex: letters in another case are other letters' (& $cchat @((& $cturn "$ide$($words.ToUpperInvariant())" $cat)))
    & $mk 'codex: a turn that quotes a system reminder is still a turn' (& $cchat @((& $cturn "$words <system-reminder>x</system-reminder>" $cat)))
    & $mk 'codex: a Claude record in the chat reads as no words' (& $cchat @($hit))
    & $mk 'codex: the user''s message of an event is no turn' (& $cchat @(('{"timestamp":"' + $cat + '","type":"event_msg","payload":{"type":"user_message","message":"' + $words + '"}}')))
    & $mk 'codex: a message of the assistant is no turn' (& $cchat @((New-NvJobsResetCodexTurn @(& $part $words) $cat 'assistant')))

    # a turn's content: which parts are the user's words
    $cc = { param($content, $extra) & $cchat @((New-NvJobsResetCodexTurn $content $cat)) $extra }
    & $mk 'codex: parts joined by a space, the others passed over' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra $cx) -Prompt "<!-- chatq: x -->`n`nFix the build`nand run it.") + @(New-NvJobsResetChat @((New-NvJobsResetCodexTurn @((& $part 'Fix the build'), [ordered]@{ type = 'input_image'; image_url = 'x' }, (& $part 'and run it.')) $cat))))
    & $mk 'codex: the second part is the one that holds it, wrapped' (& $cc @((& $part $ide), (& $part $words)))
    & $mk 'codex: the words span two parts, past the first' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra $cx) -Prompt "<!-- chatq: x -->`n`nFix the build and run the tests.") + @(New-NvJobsResetChat @((New-NvJobsResetCodexTurn @((& $part "${ide}Fix the build"), (& $part 'and run the tests.')) $cat))))
    & $mk 'codex: a part of the type in another case' (& $cc @([ordered]@{ type = 'INPUT_TEXT'; text = $words }))
    & $mk 'codex: an output_text part is not the user''s' (& $cc @([ordered]@{ type = 'output_text'; text = $words }))
    & $mk 'codex: a text part is no input_text' (& $cc @([ordered]@{ type = 'text'; text = $words }))
    & $mk 'codex: a part with no type' (& $cc @([ordered]@{ text = $words }))
    & $mk 'codex: the content one part, no list' (& $cc ([ordered]@{ type = 'input_text'; text = $words }))
    & $mk 'codex: the content a string has no parts' (& $cc $words)
    & $mk 'codex: the content a number' (& $cc 7)
    & $mk 'codex: the content null' (& $cc $null)
    & $mk 'codex: the content an empty list' (& $cc @())
    & $mk 'codex: an input_text with no words' (& $cc @((& $part '')))
    & $mk 'codex: an input_text whose text is null' (& $cc @([ordered]@{ type = 'input_text'; text = $null }))
    & $mk 'codex: an input_text with no text' (& $cc @([ordered]@{ type = 'input_text' }))
    & $mk 'codex: an empty part before the words' (& $cc @((& $part ''), (& $part $words)))
    & $mk 'codex: a text that is a number' @((Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra $cx) -Prompt "<!-- chatq: x -->`n`n7") + @(New-NvJobsResetChat @((New-NvJobsResetCodexTurn @([ordered]@{ type = 'input_text'; text = 7 }) $cat))))
    & $mk 'codex: a text that is a time' (& $cprompt '2026-10-19T12:00:05' @((& $cturn '2026-10-19T12:00:05' $cat)))
    & $mk 'codex: the payload a word' (& $cchat @(('{"timestamp":"' + $cat + '","type":"response_item","payload":"role user","role":"user"}')))
    & $mk 'codex: the payload null' (& $cchat @(('{"timestamp":"' + $cat + '","type":"response_item","payload":null,"role":"user"}')))
    & $mk 'codex: a record with no payload' (& $cchat @(('{"timestamp":"' + $cat + '","role":"user"}')))
    & $mk 'codex: a payload that is a list is the step''s' (& $cchat @(('{"timestamp":"' + $cat + '","type":"response_item","payload":[{"type":"message","role":"user","content":[{"type":"input_text","text":"' + $words + '"}]}]}'))) -ViaStep
    & $mk 'codex: a content with a list among its parts is the step''s' (& $cchat @(('{"timestamp":"' + $cat + '","type":"response_item","payload":{"type":"message","role":"user","content":[[{"type":"input_text","text":"' + $words + '"}]]}}'))) -ViaStep
    & $mk 'codex: a turn found before a list is answered first' (& $cchat @($chit, ('{"timestamp":"' + $cat + '","type":"response_item","payload":[{"role":"user"}]}')))
    & $mk 'codex: a list before the turn is the step''s' (& $cchat @(('{"timestamp":"' + $cat + '","type":"response_item","payload":[{"role":"user"}]}'), $chit)) -ViaStep

    # white space is one space, and the line ends of the file
    & $mk 'codex: white space is one space' (& $cprompt "`r`n  Fix   the`tbuild`r`nand run the tests.  " @((& $cturn "$ide  Fix the build and run`n the tests.`n" $cat)))
    & $mk 'codex: white space, a turn that starts at the prompt' (& $cprompt "Fix   the`tbuild`r`nand run the tests." @((& $cturn "  Fix the build and run`n the tests.`n" $cat)))
    & $mk 'codex: the chat file with CRLF line ends' (& $cprompt $words @($cother, $chit) $true)
    & $mk 'codex: the chat file with CRLF line ends, the turn after other lines' (& $cprompt $words @($cother, $cother, $chit, $cother) $true)
    & $mk 'codex: the chat file with CRLF line ends, other words only' (& $cprompt $words @($cother) $true)

    # the first 60 characters are looked for, counted in UTF-16 units
    $cl = ('abcdefghij' * 7)
    & $mk 'codex: only the first 60 characters are asked for' (& $cprompt $cl @((& $cturn ($cl.Substring(0, 60) + 'XYZ') $cat)))
    & $mk 'codex: the first 60, found inside context' (& $cprompt $cl @((& $cturn "$ide$($cl.Substring(0, 60))XYZ" $cat)))
    & $mk 'codex: a difference at the 60th character' (& $cprompt $cl @((& $cturn ($cl.Substring(0, 59) + 'X') $cat)))
    & $mk 'codex: a difference at the 60th character, inside context' (& $cprompt $cl @((& $cturn "$ide$($cl.Substring(0, 59))X" $cat)))
    & $mk 'codex: a turn shorter than the 60 is not it' (& $cprompt $cl @((& $cturn $cl.Substring(0, 59) $cat)))
    & $mk 'codex: the words after the 60th are not looked for' (& $cprompt $cl @((& $cturn "$ide$($cl.Substring(0, 60))" $cat)))
    $cface = [char]::ConvertFromUtf32(0x1F600)
    $ccut = ('a' * 59) + $cface + 'tail'
    & $mk 'codex: a pair of surrogates cut by the 60 units' (& $cprompt $ccut @((& $cturn $ccut $cat)))
    & $mk 'codex: a pair of surrogates cut, found inside context' (& $cprompt $ccut @((& $cturn "$ide$ccut" $cat)))
    & $mk 'codex: a pair cut, another face, inside context' (& $cprompt $ccut @((& $cturn ($ide + ('a' * 59) + [char]::ConvertFromUtf32(0x1F601) + 'tail') $cat)))
    & $mk 'codex: a pair cut, the 60th a letter, inside context' (& $cprompt $ccut @((& $cturn ($ide + ('a' * 59) + 'b') $cat)))
    $hangul35 = $hangul * 35
    & $mk 'codex: Korean text, the first 60 units' (& $cprompt $hangul35 @((& $cturn ($hangul35.Substring(0, 60) + 'X') $cat)))
    & $mk 'codex: Korean text, a difference at the 60th unit' (& $cprompt $hangul35 @((& $cturn ($hangul35.Substring(0, 59) + 'X') $cat)))
    & $mk 'codex: Korean text, the first 60 units inside context' (& $cprompt $hangul35 @((& $cturn "$ide$($hangul35.Substring(0, 60))X" $cat)))
    $faces = $cface * 40
    & $mk 'codex: 60 units are 30 faces, not 60 characters' (& $cprompt $faces @((& $cturn (($cface * 30) + 'zzzz') $cat)))
    & $mk 'codex: 60 units are 30 faces, 29 is too few' (& $cprompt $faces @((& $cturn (($cface * 29) + 'zzzz') $cat)))

    # the role marker: compact, or padded with a space
    & $mk 'codex: the marker padded with a space' (& $cchat @((New-NvJobsResetCodexTurn @(& $part $words) $cat 'user' -Spaced)))
    & $mk 'codex: the marker padded, wrapped in context' (& $cchat @((New-NvJobsResetCodexTurn @(& $part "$ide$words") $cat 'user' -Spaced)))
    & $mk 'codex: the marker padded, other words only' (& $cchat @((New-NvJobsResetCodexTurn @(& $part 'Something else entirely.') $cat 'user' -Spaced)))
    & $mk 'codex: both spellings, the compact one is the one read' (& $cchat @((New-NvJobsResetCodexTurn @(& $part $words) $cat 'user' -Spaced), $cother))
    & $mk 'codex: both spellings, the prompt in the compact one' (& $cchat @((New-NvJobsResetCodexTurn @(& $part 'Something else entirely.') $cat 'user' -Spaced), $chit))

    # the turns of the chat: the last 40, no tool results
    $cfiller = @(1..39 | ForEach-Object { & $cturn "Another $_." '2026-10-19T12:10:00.0000000Z' })
    & $mk 'codex: the prompt then 39 turns is among the last 40' (& $cchat (@($chit) + $cfiller))
    & $mk 'codex: the prompt then 40 turns is past them' (& $cchat (@($chit) + $cfiller + @((& $cturn 'Another 40.' '2026-10-19T12:10:00.0000000Z'))))
    & $mk 'codex: the prompt then 40 turns, found inside context, is past them' (& $cchat (@((& $cturn "$ide$words" $cat)) + $cfiller + @((& $cturn 'Another 40.' '2026-10-19T12:10:00.0000000Z'))))
    $creply = @(1..60 | ForEach-Object { New-NvJobsResetCodexTurn @([ordered]@{ type = 'output_text'; text = "reply $_" }) '2026-10-19T12:10:00.0000000Z' 'assistant' })
    & $mk 'codex: records of the assistant are not counted' (& $cchat (@($chit) + $creply))
    $cresult = New-NvJobsResetCodexTurn @([ordered]@{ type = 'input_text'; text = 'out'; kind = 'tool_result' }) '2026-10-19T12:10:00.0000000Z'
    & $mk 'codex: tool results are no turns and are not counted' (& $cchat (@($chit) + @(1..45 | ForEach-Object { $cresult })))
    & $mk 'codex: a tool result with the prompt in it is not a turn' (& $cchat @((New-NvJobsResetCodexTurn @([ordered]@{ type = 'input_text'; text = $words; kind = 'tool_result' }) $cat)))
    & $mk 'codex: a turn that only quotes tool_result is a turn' (& $cchat @((& $cturn "$words and the word ""tool_result""" $cat)))
    & $mk 'codex: a line that is no JSON is passed over' (& $cchat @('{"role":"user" not json', $chit))
    & $mk 'codex: a line that is a list of one record' (& $cchat @(('[' + $chit + ']')))
    & $mk 'codex: a line that is a list of two records' (& $cchat @(('[' + $chit + ',' + $chit + ']'))) -ViaStep

    # from when the chat is looked at
    $cat2 = { param($s) & $cturn $words $s }
    & $mk 'codex: a turn from before the run is an earlier one' (& $cchat @((& $cat2 '2026-10-19T11:30:00.0000000Z')))
    & $mk 'codex: a turn 5 seconds before the start is the run''s' (& $cchat @((& $cat2 '2026-10-19T11:59:55.0000001Z')))
    & $mk 'codex: a turn 6 seconds before the start is not' (& $cchat @((& $cat2 '2026-10-19T11:59:54.0000001Z')))
    & $mk 'codex: an earlier turn and the run''s own' (& $cchat @((& $cat2 '2026-10-19T11:30:00.0000000Z'), (& $cat2 '2026-10-19T12:00:02.0000000Z')))
    & $mk 'codex: the turn stamped with an offset' (& $cchat @((& $cat2 '2026-10-19T21:00:05.0000000+09:00')))
    & $mk 'codex: an earlier turn stamped with an offset' (& $cchat @((& $cat2 '2026-10-19T20:00:05.0000000+09:00')))
    & $mk 'codex: the turn stamped with no zone' (& $cchat @((& $cat2 '2026-10-19T12:00:05')))
    & $mk 'codex: a turn with no time of its own is passed over' (& $cchat @((New-NvJobsResetCodexTurn @(& $part $words) $null)))
    & $mk 'codex: a turn whose time is no time is passed over' (& $cchat @((& $cat2 'sometime')))
    & $mk 'codex: a job that never started is looked at from its end: after' (& $cchat @((& $cat2 '2026-10-19T12:30:05.0000000Z')) ([ordered]@{ startedAt = $null }))
    & $mk 'codex: a job that never started, a turn before its end is an earlier one' (& $cchat @((& $cat2 '2026-10-19T12:00:05.0000000Z')) ([ordered]@{ startedAt = $null }))
    & $mk 'codex: a job with neither start nor end takes any turn' (& $cchat @((& $cat2 '2026-10-19T08:00:00.0000000Z')) ([ordered]@{ startedAt = $null; endedAt = $null }))
    & $mk 'codex: no start nor end, a turn with no time is a turn' (& $cchat @((New-NvJobsResetCodexTurn @(& $part $words) $null)) ([ordered]@{ startedAt = $null; endedAt = $null }))

    # the states, a parked job, and the prompt file: the transcript is not asked for what is decided before it
    & $mk 'codex: needs-input is landed with no transcript' (& $stock 'needs-input' $cx)
    & $mk 'codex: a retryAs of continue is landed with no transcript' (& $stock 'failed' ([ordered]@{ provider = 'codex'; retryAs = 'continue' }))
    & $mk 'codex: behind an ask it is not landed with no transcript' (& $stock 'failed' ([ordered]@{ provider = 'codex'; result = $ask }))
    & $mk 'codex: parked behind an ask, a transcript that holds the prompt' (& $cchat @($chit) ([ordered]@{ result = $ask }))
    & $mk 'codex: a refusal needs no transcript' (& $stock 'running' $cx)
    & $mk 'codex: a prompt file that is not there' @(@(Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra $cx) -NoPrompt) + @(New-NvJobsResetChat @($chit)))
    & $mk 'codex: a prompt file that is a folder' @(@(Get-NvJobsResetStock (New-NvJobsResetJob -Path $path -Extra $cx) -NoPrompt) + @(New-NvJobsResetFile 'queue/#4 Fix the build.md/x.txt' 'x') + @(New-NvJobsResetChat @($chit)))
    & $mk 'codex: the head of the prompt file is not asked for' (& $cprompt $words @($chit))
    & $mk 'codex: a prompt edited since it was queued' (& $cprompt 'Something I wrote later.' @($chit))

    # --- a mode, as a phone's retry or allow passes one ----------------------------------------------------------
    $md = { param($name, $mode, $state, $extra) $s = if ($state) { $state } else { 'failed' }; New-NvJobsResetCase -Name "mode: $name" -Files (& $stock $s $extra) -Mode $mode }
    & $md 'set on a job that has one' 'acceptEdits' 'needs-input' ([ordered]@{ mode = 'plan' })
    & $md 'set on a job that has none, at the end' 'plan'
    & $md 'set on a property in another case, its spelling kept' 'default' 'failed' ([ordered]@{ Mode = 'bypassPermissions' })
    & $md 'a Codex sandbox word on a Codex job' 'workspace-write' 'failed' ([ordered]@{ provider = 'codex'; sandbox = 'danger-full-access' })
    & $md 'a Claude mode on a Codex job is refused' 'plan' 'failed' ([ordered]@{ provider = 'codex' })
    & $md 'a sandbox word on an Antigravity job is refused' 'read-only' 'failed' ([ordered]@{ provider = 'antigravity' })
    & $md 'a mode Antigravity does not take is refused' 'bypassPermissions' 'failed' ([ordered]@{ provider = 'antigravity' })
    & $md 'a mode Antigravity takes' 'acceptEdits' 'failed' ([ordered]@{ provider = 'antigravity' })
    & $md 'a mode Copilot CLI does not take is refused' 'acceptEdits' 'failed' ([ordered]@{ provider = 'copilotcli' })
    & $md 'a mode Copilot CLI takes' 'default' 'failed' ([ordered]@{ provider = 'copilotcli' })
    & $md 'the state is refused before the mode' 'plan' 'running' ([ordered]@{ provider = 'codex' })
    New-NvJobsResetCase -Name 'mode: refused on a job with no history, before the throw' -Files @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'failed'; title = 'T'; provider = 'codex' }))) -Mode 'plan'

    # --- the job is gone, or no one job -------------------------------------------------------------------------
    $twin = New-NvJobsResetJobFile 'copy of the job.json' (New-NvJobsResetJob)
    & $mk 'gone: no job file at all' @()
    & $mk 'gone: another job''s file only' (Get-NvJobsResetStock (New-NvJobsResetJob -Id $id2))
    & $mk 'gone: two job files hold the id' (@(& $stock 'failed') + @($twin))
    & $mk 'gone: two job files hold the id, the second not finished' (@(& $stock 'failed') + @(New-NvJobsResetJobFile 'copy of the job.json' (New-NvJobsResetJob -State 'running')))
    & $mk 'gone: another job with a like id is no twin' (@(& $stock 'failed') + @(New-NvJobsResetJobFile "$id-2.json" (New-NvJobsResetJob -Id "$id-2")))
    & $mk 'gone: a file that is no job is let be' (@(& $stock 'failed') + @((New-NvJobsResetFile 'queue/broken.json' '{"id":"x"'), (New-NvJobsResetFile 'queue/note.txt' 'x')))

    # --- the files as they read (SPEC 2.2) ---------------------------------------------------------------------------
    $bom = 'efbbbf' + (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes((ConvertTo-NvJson (New-NvJobsResetJob -State 'done') -Compress))))
    & $mk 'file: a file with a BOM is written without it' @(([ordered]@{ path = "queue/$id.json"; hex = $bom }))
    & $mk 'file: a file with a lone surrogate escape' @((New-NvJobsResetFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"state":"done","title":"a \ud800 b","history":[]}')))
    $badHex = (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes(('{"id":"' + $id + '","seq":4,"state":"done","title":"a')))) + 'ff' + (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes('b","history":[]}')))
    & $mk 'file: a file with a byte that is no UTF-8' @(([ordered]@{ path = "queue/$id.json"; hex = $badHex }))
    & $mk 'file: a file that is a list of one job' @((New-NvJobsResetFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvJobsResetJob -State 'done') -Compress) + ']')))
    & $mk 'file: a file that is a list of one job not finished is refused' @((New-NvJobsResetFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvJobsResetJob -State 'running') -Compress) + ']')))
    & $mk 'file: a job with no history' @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'failed'; title = 'T' }))) -ViaStep
    & $mk 'file: a job with no history that is not finished is refused' @((New-NvJobsResetJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'running'; title = 'T' })))
} -Expect {
    param($In, $Name)
    $d = Enter-NvData $Name
    $sep = [IO.Path]::DirectorySeparatorChar
    $esc = $d.Replace('\', '\\')
    foreach ($f in @($In.files)) {
        $fp = Join-Path $d ([string]$f.path).Replace('/', $sep)
        $null = New-Item -ItemType Directory -Path (Split-Path $fp -Parent) -Force
        if (Get-NvHas $f 'hex') { [byte[]]$bytes = ConvertFrom-NvHex ([string]$f.hex) }
        else {
            $text = [string]$f.text
            if (([string]$f.path).EndsWith('.json', [StringComparison]::Ordinal)) { $text = $text.Replace('{D}', $esc) }
            [byte[]]$bytes = $script:NvUtf8.GetBytes($text)
        }
        [IO.File]::WriteAllBytes($fp, $bytes)
    }
    # a zone with no daylight time: a stamp with no zone is read in it (pwsh 7)
    $r = Use-NvTimeZone 'Korea Standard Time' { Use-NvClock ([string]$In.now) { Get-NvJobsResetAnswer $In } }

    $rels = [string[]]@(Get-ChildItem -LiteralPath $d -Recurse -Force -File -EA SilentlyContinue | ForEach-Object {
            $rel = $_.FullName.Substring($d.Length + 1).Replace($sep, '/')
            if ($rel -ne 'logs/jobs.log' -and -not $rel.EndsWith('.lock', [StringComparison]::Ordinal)) { $rel }
        })
    [Array]::Sort($rels, [StringComparer]::Ordinal)
    $files = [ordered]@{}
    foreach ($rel in $rels) {
        $text = $script:NvUtf8.GetString([IO.File]::ReadAllBytes((Join-Path $d $rel.Replace('/', $sep))))
        # data/'s path as {D} in a viaStep case's text too: the sandbox is
        # wherever the run is, and the file says it as the run found it
        if ($rel.EndsWith('.json', [StringComparison]::Ordinal)) { $text = $text.Replace($esc, '{D}') }
        $v = $text
        if (-not (Get-NvHas $In 'viaStep') -and $rel.EndsWith('.json', [StringComparison]::Ordinal)) { try { $v = Read-NvJson $text } catch { $v = $text } }
        $files[$rel] = $v
    }
    $res = [ordered]@{ result = [string]$r.result; error = [string]$r.error; landed = [bool]$r.landed; files = $files; log = @() }
    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
    if (Test-Path -LiteralPath $lp) {
        $parts = [IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n")
        if ($parts[$parts.Count - 1] -eq '') { $parts = $parts[0..($parts.Count - 2)] }
        $res.log = @(foreach ($line in $parts) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') })
    }
    return $res
}
