# tests/vectors/overlay-consolejob-requeue.ps1: native/vectors/overlay-consolejob-requeue.json,
# the Requeue button of the Slint console's details pane, answered by the
# console itself (native/overlay/collect/src/consolejob.rs, its requeue arm over
# requeue::reset_job): the `console-job` step's Invoke-ChatOverlayConsoleJob
# (src/overlay-host.ps1) with act requeue - its words, its tone, whether the act
# happened, and its request {job, seq, wake} - and the files it leaves. What the
# job's reset itself does is jobs-reset's (tests/vectors/jobs-reset.ps1); this
# vector holds the console's words round it. The runner is
# native/overlay/collect/tests/consolejob_requeue.rs.
#
# An input is one call: the data/ it starts with - files {path, text | hex}, a
# path under data/ with "/" between its names, its content as UTF-8 text or as
# bytes in hex; {D} in the text of a .json file is that data/'s own path, JSON
# escaped (a job's `path` to its transcript) - and args {id, act, value, text},
# as the console sends them. The clock is input.now, which Get-ChatqStamp and
# the jobs.log lines read.
# viaStep: the call is one the console leaves to the step - a Codex chat with a
# `payload` that is a list or a `content` with a list among its parts (what
# jobs-reset leaves to the step, and says why), or a job with no history
# (Set-ChatqJobState throws there: the answer is then `threw`, its words
# empty). The answer is the step's; the Rust side answers none and writes
# nothing, which its runner asserts, and compares nothing else.
#
# The answer is {answer, files, log}. answer is {text, tone, done, request} as
# New-ChatOverlayConsoleAnswer makes it. files is every file of data/
# afterwards but logs/jobs.log and the lock files: a .json read back as JSON
# with data/'s path put back as {D} (all text in a viaStep case), any other as
# text; by path, sorted ordinally. log is jobs.log's lines with the stamp cut off.
#
# What the vector leaves out: a job file removed between Find-ChatqJob and the
# save, which PowerShell makes again and Rust does not (the console says it is
# gone, as the step would for it).

$script:NvConsoleJobRequeueNow = '2026-10-19T20:30:15.2500001Z'
$script:NvConsoleJobRequeueId = '20261019-203015-0c0c'
$script:NvConsoleJobRequeuePath = '{D}/t/chat.jsonl'
$script:NvConsoleJobRequeueWords = 'Fix the build and run the tests.'

function New-NvConsoleJobRequeueData {
    # a job as a PowerShell watcher leaves it in its file, after its run
    param([string]$Id = $script:NvConsoleJobRequeueId, [string]$State = 'failed', $Seq = 4, [string]$Title = 'Fix the build', $Path = $null, $Result = $null, [string]$Provider = 'claude', [string]$RetryAs = 'full')
    $at = '2026-10-19T11:00:00.1234567Z'
    $start = '2026-10-19T12:00:00.7654321Z'
    $end = '2026-10-19T12:30:00.1234567Z'
    if ($null -eq $Result) { $Result = [ordered]@{ kind = 'failed'; reason = 'the run stopped' } }
    return [ordered]@{
        v = 1; id = $Id; seq = $Seq; provider = $Provider; sessionId = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b0b'
        title = $Title; group = 'proj'; path = $Path; cwd = 'proj'; home = $null; kind = 'prompt'; promptFile = '#4 Fix the build.md'
        mode = $null; modeAtQueue = 'default'; model = $null; runModel = $null; first = $null; state = $State
        attempts = 1; retryAs = $RetryAs; autoContinue = $true; createdAt = $at; startedAt = $start; endedAt = $end
        runnerPid = $null; result = $Result; sendNow = $false
        history = @([ordered]@{ at = $at; state = 'queued'; why = 'added' }, [ordered]@{ at = $start; state = 'running'; why = 'started' }, [ordered]@{ at = $end; state = $State; why = 'ended' })
    }
}

function New-NvConsoleJobRequeueFile([string]$Path, [string]$Text) {
    return [ordered]@{ path = $Path; text = $Text }
}

function Get-NvConsoleJobRequeueStock {
    # a job's files: its job file and its prompt, with the head the queue writes
    param($Job, [string]$Prompt = "<!-- chatq: prompt for 'Fix the build'. -->`n`nFix the build and run the tests.")
    if (-not $Job) { $Job = New-NvConsoleJobRequeueData }
    return @((New-NvConsoleJobRequeueFile "queue/$($Job['id']).json" (ConvertTo-NvJson $Job -Compress)), (New-NvConsoleJobRequeueFile 'queue/#4 Fix the build.md' $Prompt))
}

function New-NvConsoleJobRequeueChat {
    # the transcript file: the turn the prompt went in as, at the time given
    param([string]$At = '2026-10-19T12:00:05.0000000Z', [string]$Words = $script:NvConsoleJobRequeueWords)
    $o = [ordered]@{ type = 'user'; timestamp = $At; message = [ordered]@{ role = 'user'; content = $Words } }
    return (New-NvConsoleJobRequeueFile 't/chat.jsonl' ((ConvertTo-NvJson $o -Compress) + "`n"))
}

function New-NvConsoleJobRequeueCodexChat {
    # the transcript file of a Codex chat: the user's turn a response_item message
    # whose content is the parts given, at the time given
    param([string]$At = '2026-10-19T12:00:05.0000000Z', [string]$Words = $script:NvConsoleJobRequeueWords, [string]$Raw)
    if ($Raw) { return (New-NvConsoleJobRequeueFile 't/chat.jsonl' ($Raw + "`n")) }
    $o = [ordered]@{ timestamp = $At; type = 'response_item'; payload = [ordered]@{ type = 'message'; role = 'user'; content = @([ordered]@{ type = 'input_text'; text = $Words }) } }
    return (New-NvConsoleJobRequeueFile 't/chat.jsonl' ((ConvertTo-NvJson $o -Compress) + "`n"))
}

function New-NvConsoleJobRequeueCase {
    param([Parameter(Mandatory)][string]$Name, $Files = @(), [string]$Id = $script:NvConsoleJobRequeueId, [string]$Act = 'requeue', [switch]$ViaStep)
    $in = [ordered]@{ now = $script:NvConsoleJobRequeueNow; files = @($Files) }
    $in['args'] = [ordered]@{ id = $Id; act = $Act; value = ''; text = '' }
    if ($ViaStep) { $in['viaStep'] = $true }
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'overlay-consolejob-requeue' -About 'the Requeue button of the Slint console''s details pane, answered by the console itself (native/overlay/collect/src/consolejob.rs, requeue::reset_job): Invoke-ChatOverlayConsoleJob (src/overlay-host.ps1) with act requeue - "#<seq> queued again", with ", as "continue" - the prompt already reached the chat" where it had (Test-ChatqPromptLanded reads a Claude chats transcript, and a Codex chats), the watcher poked; a job not finished said with done false; a job gone - over a data/ folder, and the files and jobs.log lines each leaves. input: now, files {path under data/, text | hex; {D} in a .json file is data/''s path}, args {id, act, value, text}, viaStep (a Codex transcript with a list in it where PowerShell reads each member, and a job with no history: the Rust side answers none and writes nothing). expect: {answer: {text, tone, done, request}; files: every file of data/ but logs/jobs.log and the locks, a .json read back with data/ put back as {D}, by path; log: jobs.log''s lines, the stamp cut off}' -Cases {
    $id = $script:NvConsoleJobRequeueId
    $id2 = '20261019-203016-0c0d'
    $path = $script:NvConsoleJobRequeuePath
    $hangul = -join @([char]0xD55C, [char]0xAE00)
    $mk = { param($n, $files, $o, [switch]$ViaStep) New-NvConsoleJobRequeueCase -Name $n -Files $files -ViaStep:$ViaStep @o }
    $stock = { param($state, $o) Get-NvConsoleJobRequeueStock (New-NvConsoleJobRequeueData -State $state @o) }
    $cx0 = @{ Provider = 'codex'; Path = $path }
    $ide0 = "# Context from my IDE setup:`n`n## Active file: src/a.ps1`n`n## My request for Codex:`n"
    $twin = New-NvConsoleJobRequeueFile 'queue/copy of the job.json' (ConvertTo-NvJson (New-NvConsoleJobRequeueData) -Compress)

    # --- the words ---------------------------------------------------------------------------------------------
    foreach ($s in 'failed', 'skipped') {
        & $mk "words: a $s job that never reached the chat is queued again" (& $stock $s @{}) @{}
    }
    foreach ($s in 'needs-input', 'done') {
        & $mk "words: a $s job had reached the chat" (& $stock $s @{}) @{}
    }
    & $mk 'words: a job already retried as continue' (& $stock 'failed' @{ RetryAs = 'continue' }) @{}
    & $mk 'words: a job whose prompt is in its chat' (@(& $stock 'failed' @{ Path = $path }) + @(New-NvConsoleJobRequeueChat)) @{}
    & $mk 'words: a job whose chat does not hold its prompt' (@(& $stock 'failed' @{ Path = $path }) + @(New-NvConsoleJobRequeueChat -Words 'Something else entirely.')) @{}
    & $mk 'words: a job whose chat is not there' (& $stock 'failed' @{ Path = $path }) @{}
    & $mk 'words: a job whose prompt is in its chat from before the run' (@(& $stock 'failed' @{ Path = $path }) + @(New-NvConsoleJobRequeueChat -At '2026-10-19T11:30:00.0000000Z')) @{}
    & $mk 'words: parked behind a question it never went in' (& $stock 'needs-input' @{ Result = [ordered]@{ kind = 'failed'; behindAsk = $true } }) @{}
    & $mk 'words: the seq a string' (Get-NvConsoleJobRequeueStock (New-NvConsoleJobRequeueData -Seq '12')) @{}
    & $mk 'words: the seq with a fraction' (Get-NvConsoleJobRequeueStock (New-NvConsoleJobRequeueData -Seq 7.5)) @{}
    & $mk 'words: a Korean title and the log line' (Get-NvConsoleJobRequeueStock (New-NvConsoleJobRequeueData -Title "$hangul title")) @{}
    & $mk 'words: the other jobs'' files are not touched' (@(Get-NvConsoleJobRequeueStock) + @(Get-NvConsoleJobRequeueStock (New-NvConsoleJobRequeueData -Id $id2 -State 'running'))) @{}

    # --- a Codex job: its chat's transcript is read as Test-ChatqPromptLanded reads it ------------------------------
    & $mk 'codex: a job whose prompt is in its chat' (@(& $stock 'failed' $cx0) + @(New-NvConsoleJobRequeueCodexChat)) @{}
    & $mk 'codex: a job whose prompt is in its chat, wrapped in the IDE''s context' (@(& $stock 'failed' $cx0) + @(New-NvConsoleJobRequeueCodexChat -Words "$ide0$($script:NvConsoleJobRequeueWords)")) @{}
    & $mk 'codex: a skipped job whose prompt is in its chat' (@(& $stock 'skipped' $cx0) + @(New-NvConsoleJobRequeueCodexChat)) @{}
    & $mk 'codex: a job whose chat does not hold its prompt' (@(& $stock 'failed' $cx0) + @(New-NvConsoleJobRequeueCodexChat -Words 'Something else entirely.')) @{}
    & $mk 'codex: a job whose chat is not there' (& $stock 'failed' $cx0) @{}
    & $mk 'codex: a job whose prompt is in its chat from before the run' (@(& $stock 'failed' $cx0) + @(New-NvConsoleJobRequeueCodexChat -At '2026-10-19T11:30:00.0000000Z')) @{}
    & $mk 'codex: a job whose chat holds a Claude turn is not landed' (@(& $stock 'failed' $cx0) + @(New-NvConsoleJobRequeueChat)) @{}
    & $mk 'codex: a job already retried as continue' (& $stock 'failed' @{ Provider = 'codex'; RetryAs = 'continue' }) @{}
    & $mk 'codex: needs-input had reached the chat' (& $stock 'needs-input' @{ Provider = 'codex' }) @{}
    & $mk 'codex: parked behind a question it never went in, its prompt in the chat' (@(& $stock 'needs-input' @{ Provider = 'codex'; Path = $path; Result = [ordered]@{ kind = 'failed'; behindAsk = $true } }) + @(New-NvConsoleJobRequeueCodexChat)) @{}
    & $mk 'codex: a job that is not finished is refused' (& $stock 'running' @{ Provider = 'codex' }) @{}

    # --- a job that is not finished ------------------------------------------------------------------------------
    foreach ($s in 'queued', 'running', 'cancelling', 'waiting') {
        & $mk "refused: a $s job" (& $stock $s @{}) @{}
    }
    & $mk 'queued: the state in another case is the state' (& $stock 'Done' @{}) @{}
    & $mk 'refused: the seq a string' (Get-NvConsoleJobRequeueStock (New-NvConsoleJobRequeueData -State 'running' -Seq '12')) @{}
    & $mk 'refused: a job with no history' @((New-NvConsoleJobRequeueFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"state":"running","title":"T"}'))) @{}

    # --- the job is gone ----------------------------------------------------------------------------------------------
    & $mk 'gone: no job file' @() @{}
    & $mk 'gone: another job''s file only' (Get-NvConsoleJobRequeueStock (New-NvConsoleJobRequeueData -Id $id2)) @{}
    & $mk 'gone: an id in two job files is no job' (@(Get-NvConsoleJobRequeueStock) + @($twin)) @{}
    & $mk 'gone: an empty id' (Get-NvConsoleJobRequeueStock) @{ Id = '' }
    & $mk 'gone: a part of the id is not the job' (Get-NvConsoleJobRequeueStock) @{ Id = '20261019-203015' }

    # --- how the job is found ------------------------------------------------------------------------------------------
    & $mk 'found: by its id with a # before it' (Get-NvConsoleJobRequeueStock) @{ Id = "#$id" }
    & $mk 'found: by its id with spaces round it' (Get-NvConsoleJobRequeueStock) @{ Id = "  $id " }
    & $mk 'found: by its id in upper case, the job''s own id said' (Get-NvConsoleJobRequeueStock) @{ Id = $id.ToUpperInvariant() }
    & $mk 'found: a job file named otherwise' @((New-NvConsoleJobRequeueFile 'queue/misnamed.json' (ConvertTo-NvJson (New-NvConsoleJobRequeueData) -Compress))) @{}
    & $mk 'found: another job with a like id is no twin' (@(Get-NvConsoleJobRequeueStock) + @(New-NvConsoleJobRequeueFile "queue/$id-2.json" (ConvertTo-NvJson (New-NvConsoleJobRequeueData -Id "$id-2") -Compress))) @{}

    # --- the acts that are no requeue -----------------------------------------------------------------------------------
    & $mk 'act: Requeue in another case is no button' (Get-NvConsoleJobRequeueStock) @{ Act = 'Requeue' } -ViaStep

    # --- the step's ---------------------------------------------------------------------------------------------------
    & $mk 'step: a Codex chat whose payload is a list' (@(& $stock 'failed' $cx0) + @(New-NvConsoleJobRequeueCodexChat -Raw ('{"timestamp":"2026-10-19T12:00:05.0000000Z","type":"response_item","payload":[{"type":"message","role":"user","content":[{"type":"input_text","text":"' + $script:NvConsoleJobRequeueWords + '"}]}]}'))) @{} -ViaStep
    & $mk 'step: a job with no history' @((New-NvConsoleJobRequeueFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"state":"failed","title":"T"}'))) @{} -ViaStep
    & $mk 'file: a job file with a lone surrogate escape' @((New-NvConsoleJobRequeueFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"state":"failed","title":"a \ud800 b","history":[]}'))) @{}
    & $mk 'file: a job file that is a list of one job' @((New-NvConsoleJobRequeueFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvConsoleJobRequeueData) -Compress) + ']'))) @{}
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
    # a zone with no daylight time, as jobs-reset has it
    $r = Use-NvTimeZone 'Korea Standard Time' {
        Use-NvClock ([string]$In.now) {
            # Set-ChatqJobState throws for a job with no history: the step's error, no answer
            try { Invoke-ChatOverlayConsoleJob $In.args } catch { [pscustomobject]@{ Text = ''; Tone = ''; Done = $false; Request = $null } }
        }
    }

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
    $res = [ordered]@{ answer = [ordered]@{ text = [string]$r.Text; tone = [string]$r.Tone; done = [bool]$r.Done; request = $r.Request }; files = $files; log = @() }
    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
    if (Test-Path -LiteralPath $lp) {
        $parts = [IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n")
        if ($parts[$parts.Count - 1] -eq '') { $parts = $parts[0..($parts.Count - 2)] }
        $res.log = @(foreach ($line in $parts) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') })
    }
    return $res
}
