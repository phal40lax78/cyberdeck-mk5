# A verified phone reply taken and acted on: Receive-ChatqReply's block and
# Invoke-ChatqReply's words for the acts chatqd takes itself, over fixed
# state, the alert sender stubbed. Loaded by tests\vectors.ps1.

function Get-NvReceiveStamp([int]$Minutes) {
    return ([datetime]::SpecifyKind([datetime]'2026-10-15T12:00:00', 'Utc')).AddMinutes($Minutes).ToString('o')
}

function Get-NvReceiveEntry($More) {
    # an alert in data/replies.json: an open one about job j1
    $e = [ordered]@{ at = (Get-NvReceiveStamp -60); expires = (Get-NvReceiveStamp 600); event = 'done'; jobId = '20261015-100000-ab12'; seq = 4; sessionId = 's-1'; provider = 'claude'; title = 'Fix the build'; uses = 0; path = $null; cwd = 'C:\work\app'; home = $null; live = $false; mark = '1|queued|' }
    foreach ($k in @($More.Keys)) { $e[$k] = $More[$k] }
    return $e
}

function Get-NvReceiveJob($More) {
    $j = [ordered]@{ id = '20261015-100000-ab12'; seq = 4; state = 'queued'; kind = 'prompt'; provider = 'claude'; title = 'Fix the build'; sessionId = 's-1'; createdAt = (Get-NvReceiveStamp -90); attempts = 1; endedAt = $null; runId = 'run-1'; history = @() }
    foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] }
    return $j
}

function New-NvReceiveCase([string]$Name, [string]$Act, $More) {
    # input: entry (null: the alert is unknown), jobs, payload's extra fields,
    # tsAge (seconds since the phone sealed it) or tsRaw, and what else the
    # act reads
    $in = [ordered]@{ id = 'MsG1'; aid = 'a1'; hours = 12; act = $Act; tsAge = 30; nonce = 'n-1'; entry = (Get-NvReceiveEntry ([ordered]@{})); jobs = @(, (Get-NvReceiveJob ([ordered]@{}))) }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return ([ordered]@{ name = $Name; input = $in })
}

function Get-NvReceiveLine([string]$Clock, [string]$Type, $Content, [string]$Mode) {
    # one line of the chat a prompt goes into, at 2026-10-15 <Clock> UTC
    $m = [ordered]@{ role = $Type; content = $Content }
    $r = [ordered]@{ parentUuid = $null; isSidechain = $false; type = $Type; message = $m; uuid = "u-$Clock"; timestamp = "2026-10-15T$($Clock):00.000Z"; cwd = '%ROOT%/work'; sessionId = 's-1' }
    if ($Mode) { $r['permissionMode'] = $Mode }
    return (ConvertTo-NvJson $r -Compress)
}

function Get-NvReceivePromptJob($More) {
    # the job a prompt's alert is about: ran until 10:30 and is done
    $j = Get-NvReceiveJob ([ordered]@{ state = 'done'; endedAt = '2026-10-15T10:30:00.000Z'; path = '%ROOT%/s-1.jsonl'; cwd = '%ROOT%/work'; home = $null })
    foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] }
    return $j
}

function New-NvReceivePromptCase([string]$Name, $More, [string]$Act = 'prompt') {
    # a prompt over a real transcript, %ROOT% the case's data folder: a job
    # that ran until 10:30 and is done, unless -More says otherwise. handed:
    # chatqd leaves this one to the reply step, so only PowerShell answers it
    $done = [DateTimeOffset]::Parse('2026-10-15T10:30:00Z', [System.Globalization.CultureInfo]::InvariantCulture).ToUnixTimeMilliseconds()
    $path = '%ROOT%/s-1.jsonl'
    $job = Get-NvReceivePromptJob ([ordered]@{})
    $in = [ordered]@{
        entry = (Get-NvReceiveEntry ([ordered]@{ mark = "1|done|$done"; path = $path; cwd = '%ROOT%/work' })); jobs = @(, $job)
        fields = [ordered]@{ text = 'now run the tests' }
        chatFile = 's-1.jsonl'
        chat = @((Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'), (Get-NvReceiveLine '10:29' 'assistant' @(, [ordered]@{ type = 'text'; text = 'built' })))
    }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return New-NvReceiveCase $Name $Act $in
}

function New-NvReceiveRequeueCase([string]$Name, [string]$Act, $Job, $More) {
    # retry or allow over the same transcript: the alert's job failed at
    # 10:30, its prompt (prompts, written beside it) the chat's first turn;
    # -Job goes over the job, and the entry's mark follows it
    $j = Get-NvReceivePromptJob ([ordered]@{ state = 'failed'; startedAt = '2026-10-15T09:59:00.000Z'; promptFile = 'p.md' })
    if ($Job) { foreach ($k in @($Job.Keys)) { $j[$k] = $Job[$k] } }
    $end = if ($j.endedAt) { [DateTimeOffset]::Parse([string]$j.endedAt, [System.Globalization.CultureInfo]::InvariantCulture).ToUnixTimeMilliseconds() } else { '' }
    $in = [ordered]@{
        entry = (Get-NvReceiveEntry ([ordered]@{ mark = "1|$($j.state)|$end"; path = [string]$j.path; cwd = '%ROOT%/work' }))
        jobs = @(, $j)
        prompts = [ordered]@{ 'p.md' = 'start the build' }
    }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return New-NvReceivePromptCase $Name $in $Act
}

function Hide-NvReceiveVaries([string]$Text) {
    # this PC's name, and the seconds counted against the real clock
    return (($Text.Replace([Environment]::MachineName, '%PC%') -replace '(sent|after) \d+ s', '$1 # s') -replace '\d+ s ahead', '# s ahead')
}

function Invoke-NvReceive($In) {
    $dir = Enter-NvData 'reply-receive'
    if ($In.chat) {
        $In = Read-NvJson ((ConvertTo-NvJson $In -Compress).Replace('%ROOT%', $dir.Replace('\', '/')))
        $null = New-Item -ItemType Directory -Path (Join-Path $dir 'work') -Force
        [System.IO.File]::WriteAllText((Join-Path $dir $In.chatFile), ((@($In.chat) -join "`n") + "`n"), $script:NvUtf8)
        New-ChatqDir $script:ChatqQueueDir
        if ($In.index) { [System.IO.File]::WriteAllText($script:ChatIndexPath, ((@($In.index) -join "`r`n") + "`r`n"), $script:NvUtf8) }
    }
    $wasAlive = $script:ChatqAskAliveSeam
    $wasWake = $script:ChatqPhoneWakeAt
    $wasHandled = $script:ChatqReplyHandled
    $wasSeen = $script:ChatqReplySeen
    $wasSent = $script:ChatqAskSent
    $wasConfigDir = $env:CLAUDE_CONFIG_DIR
    try {
        if ($In.configDir) { $env:CLAUDE_CONFIG_DIR = [string]$In.configDir }
        $script:ChatqReplyHandled = @{}
        $script:ChatqReplySeen = @{}
        $script:ChatqAskSent = @{}
        $script:ChatqAskCache = @{}
        $script:ChatqPhoneWakeAt = $null
        $sent = New-Object System.Collections.Generic.List[object]
        # these shadow the tool's own for what is called from here
        function Send-ChatqAlert {
            param($Kind, $Say, $Priority, [switch]$Loud, $Job, [switch]$NoReply, [switch]$Quick)
            $about = $null
            if ($Job) { $about = [ordered]@{ id = $Job.id; seq = $Job.seq; state = [string]$Job.state; sessionId = $Job.sessionId; provider = $Job.provider; title = $Job.title; live = [bool](Get-ChatField $Job 'live') } }
            $sent.Add([ordered]@{ say = (Hide-NvReceiveVaries $Say); noReply = [bool]$NoReply; about = $about })
            return $true
        }
        function Test-ChatqWatcherAlive { return [bool]$In.watcher }
        # the report itself is phone-status's: here only what follows it
        if ($In.report) { function Get-ChatqPhoneStatusReport { return [string]$In.report } }
        $asked = New-Object System.Collections.Generic.List[object]
        $acks = New-Object System.Collections.Generic.List[object]
        if ($In.read) {
            # the send itself is send-down's: here only what it is told and
            # what comes of its answer
            function Send-ChatqReplyText {
                param($SendRc, $SendAid, $SendEvent, $SendJob, [switch]$Again)
                $about = $null
                if ($SendJob) { $about = [ordered]@{ id = $SendJob.id; seq = $SendJob.seq; state = [string]$SendJob.state; sessionId = $SendJob.sessionId; provider = $SendJob.provider; title = $SendJob.title; live = [bool](Get-ChatField $SendJob 'live') } }
                $asked.Add([ordered]@{ event = [string]$SendEvent; again = [bool]$Again; job = $about })
                $script:ChatqReplyTextWhy = $In.read.why
                return [bool]$In.read.sent
            }
            function Send-ChatqComposeAck {
                param($AckRc, $Cid, $Act, $Ok, $Say)
                $acks.Add([ordered]@{ ref = $Cid; act = $Act; ok = [bool]$Ok; say = $Say })
                return $true
            }
        }
        function Get-ChatqAskTranscript { param($SessionId, $Cwd, $AskHome) return $null }
        if ($In.chat) {
            # the chat is read for real; only what runs is stubbed
            function Get-ChatqLiveSessions {
                param($ConfigDir, [switch]$RegistryOnly)
                return @($In.sessions | Where-Object { $_ } | ForEach-Object { [pscustomobject]@{ SessionId = $_.sessionId; Status = $_.status } })
            }
        }
        else {
            function Get-ChatqRowById { param($Id, $Provider, $Path, $Cwd) return $null }
            function Get-ChatqPendingAsk {
                param($Transcript)
                if (-not $In.pending) { return $null }
                return [pscustomobject]@{ Questions = @(Get-ChatqAskQuestionsOf ([string]$In.pending.raw)); ToolUseId = [string]$In.pending.toolUseId }
            }
        }

        $utf8 = New-Object System.Text.UTF8Encoding $false
        $put = {
            param($path, $obj)
            New-ChatqDir (Split-Path -Parent $path)
            [System.IO.File]::WriteAllText($path, (ConvertTo-NvJson $obj), $utf8)
        }
        $state = [ordered]@{ lastId = 'MsG0'; alerts = [ordered]@{}; seen = [ordered]@{}; refused = [ordered]@{} }
        if ($In.entry) { $state.alerts['a1'] = $In.entry }
        if ($In.used) { $state['down'] = [ordered]@{ day = (Get-Date).ToString('yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture); full = 0; other = 500 } }
        if ($In.lenOfChat) { $In.entry | Add-Member -NotePropertyName len -NotePropertyValue ([int64](Get-Item -LiteralPath (Join-Path $dir $In.chatFile)).Length) }
        if ($In.seen) { $state.seen['n-1'] = (Get-NvReceiveStamp -1) }
        if ($null -ne $In.refusedAgo) { $state.refused['a1'] = (Get-NvReceiveStamp (-[int]$In.refusedAgo)) }
        & $put $script:ChatqReplyPath $state
        foreach ($j in @($In.jobs)) { if ($j) { & $put (Join-Path $script:ChatqQueueDir "$($j.id).json") $j } }
        if ($In.prompts) { foreach ($p in $In.prompts.PSObject.Properties) { [System.IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir $p.Name), [string]$p.Value, $utf8) } }
        if ($In.twin) { & $put (Join-Path $script:ChatqQueueDir 'twin.json') @($In.jobs)[0] }
        if ($In.marker) { & $put (Get-ChatqAutoMarkerPath (@($In.jobs)[0])) $In.marker }
        if ($In.config) { & $put $script:ChatqConfigPath $In.config }
        if ($In.request) { & $put (Join-Path (Join-Path $script:ChatqPermitDir '20261015-100000-ab12') "$($In.request.rid).req.json") $In.request }
        if ($In.ask) { & $put (Join-Path $script:ChatqAskDir "$($In.ask.rid).req.json") $In.ask }
        $alive = [bool]$In.hookAlive
        $script:ChatqAskAliveSeam = { param($Req) $alive }.GetNewClosure()
        if ($null -ne $In.wakeAgo) { $script:ChatqPhoneWakeAt = (Get-Date).AddMinutes(-[double]$In.wakeAgo) }

        $payload = [ordered]@{ v = 1; act = [string]$In.act }
        if ($In.nonce) { $payload['nonce'] = [string]$In.nonce }
        if ($null -ne $In.tsAge) { $payload['ts'] = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - [int64]$In.tsAge * 1000 }
        elseif (Get-NvHas $In 'tsRaw') { $payload['ts'] = $In.tsRaw }
        if ($In.fields) { foreach ($p in $In.fields.PSObject.Properties) { $payload[$p.Name] = $p.Value } }
        $reply = if ($In.unreadable) { [pscustomobject]@{ Ok = $false; Stage = [string]$In.unreadable.stage; Error = [string]$In.unreadable.error; Aid = 'a1'; Payload = $null } }
        else { [pscustomobject]@{ Ok = $true; Stage = $null; Error = $null; Aid = 'a1'; Payload = [pscustomobject]$payload } }
        $checked = [pscustomobject]@{ Pair = $null; Junk = $false; Stage = $null; Error = $null; Reply = $reply }
        $rc = [pscustomobject]@{ Topic = 'nv-topic'; Hours = [double]$In.hours; MaxMode = $In.maxMode; Keep = $(if ($In.keep) { 'https://relay.invalid' }); DownPerDay = $In.downPerDay }

        $got = Receive-ChatqReply $rc ([string]$In.id) 'sealed-as-posted' -Checked $checked
        $result = if ($got -is [string]) { $got } elseif ($got) { 'acted' } else { $null }

        $saved = Read-NvJson ([System.IO.File]::ReadAllText($script:ChatqReplyPath))
        $names = {
            param($o)
            $n = @(if ($o) { $o.PSObject.Properties | ForEach-Object { $_.Name } })
            [Array]::Sort($n, [StringComparer]::Ordinal)
            return , $n
        }
        $uses = $null
        $permit = $null
        if ($saved.alerts -and $saved.alerts.PSObject.Properties['a1']) {
            $a = $saved.alerts.a1
            $uses = [int]$a.uses
            if ($a.PSObject.Properties['permit'] -and $a.permit) { $permit = [ordered]@{ state = $a.permit.state; answered = [bool]$a.permit.answeredAt } }
        }
        $jobs = @(foreach ($j in @($In.jobs)) {
                if (-not $j) { continue }
                $now = Read-NvJson ([System.IO.File]::ReadAllText((Join-Path $script:ChatqQueueDir "$($j.id).json")))
                $last = @($now.history) | Where-Object { $_ } | Select-Object -Last 1
                [ordered]@{ state = [string]$now.state; result = $now.result; why = $(if ($last) { [string]$last.why } else { $null }) }
            })
        $files = [ordered]@{}
        $root = (Split-Path -Parent $script:ChatqQueueDir).TrimEnd('\')
        $found = @(Get-ChildItem -LiteralPath $root -Recurse -File | Where-Object { $_.Name -eq 'wake' -or $_.Name -like '*.cancel' -or $_.Name -like '*.ans.json' } | ForEach-Object { $_.FullName })
        [Array]::Sort($found, [StringComparer]::Ordinal)
        foreach ($f in $found) {
            $rel = $f.Substring($root.Length + 1).Replace('\', '/')
            $text = [System.IO.File]::ReadAllText($f).Trim()
            if ($rel.EndsWith('.ans.json')) {
                $o = Read-NvJson $text
                $o.at = [bool]$o.at
                $files[$rel] = $o
            }
            else { $files[$rel] = $text }
        }
        $askState = $null
        if ($In.ask) { $askState = [string](Read-NvJson ([System.IO.File]::ReadAllText((Join-Path $script:ChatqAskDir "$($In.ask.rid).req.json")))).state }
        $logPath = Join-Path $script:ChatqLogDir 'replies.log'
        $log = @(if (Test-Path -LiteralPath $logPath) {
                [System.IO.File]::ReadAllLines($logPath) | ForEach-Object {
                    Hide-NvReceiveVaries ($_ -replace '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '')
                }
            })
        $out = ([ordered]@{
            result = $result
            sent = $sent.ToArray()
            lastId = $saved.lastId
            lastReplyAt = [bool]$saved.lastReplyAt
            seen = (& $names $saved.seen)
            refused = (& $names $saved.refused)
            uses = $uses
            permit = $permit
            jobs = $jobs
            files = $files
            askState = $askState
            log = $log
        })
        if ($In.read) {
            $out['asked'] = $asked.ToArray()
            $out['acks'] = $acks.ToArray()
            $out['counted'] = if ($saved.PSObject.Properties['down'] -and $saved.down) { [int]$saved.down.other } else { $null }
        }
        if ($In.chat) {
            # the job the prompt made, if it made one
            $had = @($In.jobs | Where-Object { $_ } | ForEach-Object { "$($_.id).json" })
            if ($In.twin) { $had += 'twin.json' }
            $made = $null
            foreach ($f in @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter *.json -File | Where-Object { $had -notcontains $_.Name })) {
                $j = Read-NvJson ([System.IO.File]::ReadAllText($f.FullName))
                $made = [ordered]@{ seq = $j.seq; state = $j.state; kind = $j.kind; rule = $j.rule; mode = $j.mode; title = $j.title; sessionId = $j.sessionId; provider = $j.provider; home = $j.home; behindAsk = $j.behindAsk; prompt = [string](Read-ChatqPrompt $j) }
            }
            $out['made'] = $made
        }
        if ($In.act -in 'retry', 'allow') {
            # what a requeue writes of each job, and its jobs.log lines
            $out['requeued'] = @(foreach ($j in @($In.jobs)) {
                    if (-not $j) { continue }
                    $now = Read-NvJson ([System.IO.File]::ReadAllText((Join-Path $script:ChatqQueueDir "$($j.id).json")))
                    [ordered]@{ mode = $now.mode; retryAs = $now.retryAs; autoContinue = $now.autoContinue; deferUntil = $now.deferUntil; retryAt = $now.retryAt; limitTries = $now.limitTries }
                })
            $jobsLog = Join-Path $script:ChatqLogDir 'jobs.log'
            $out['jobsLog'] = @(if (Test-Path -LiteralPath $jobsLog) {
                    [System.IO.File]::ReadAllLines($jobsLog) | ForEach-Object { $_ -replace '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '' }
                })
        }
        return $out
    }
    finally {
        $script:ChatqAskAliveSeam = $wasAlive
        $script:ChatqPhoneWakeAt = $wasWake
        $script:ChatqReplyHandled = $wasHandled
        $script:ChatqReplySeen = $wasSeen
        $script:ChatqAskSent = $wasSent
        $env:CLAUDE_CONFIG_DIR = $wasConfigDir
        Exit-NvData
    }
}

Register-NvVector -Name 'reply-receive' -About ('Receive-ChatqReply and Invoke-ChatqReply (src/phone.ps1) for a reply already opened, ' +
    'at 2026-10-15T12:00:00Z in Korea Standard Time: the alert a1 (entry; null: unknown), seen (its nonce is in the file), ' +
    'refusedAgo (minutes), jobs, the act, nonce, tsAge (seconds since sealed, taken off the real clock) or tsRaw, the payload''s ' +
    'other fields, unreadable (what the opener said), and what the act reads (marker, watcher, wakeAgo minutes, request, config, ' +
    'ask, hookAlive, pending). A prompt also has chat (the transcript''s lines, written as chatFile; %ROOT% is the data ' +
    'folder), sessions (what runs), maxMode and handed, and answers made, the new job; configDir is the environment''s ' +
    'CLAUDE_CONFIG_DIR, lenOfChat gives the entry the written transcript''s length as len. The answer: result (acted, unsaved, null), ' +
    'the alerts sent, the saved state, the jobs, the files ' +
    'written (at as a bool), the ask request''s state and replies.log without stamps. The PC''s name is %PC%, the seconds since ' +
    'sealed #. Acts: ping, skip, stop, wake, permit, refuse, answer, prompt, retry, allow, read, status (report: what Get-ChatqPhoneStatusReport, stubbed, says), '+
    'moved-on, live-refused, and one unknown. A read has read (what Send-ChatqReplyText, stubbed, says: sent, why), ' +
    'keep (a relay), used (the day''s down messages gone) and answers asked (what the send was told), acks and counted. A retry or an allow is a ' +
    'prompt''s case with prompts (files in the queue folder) and twin (a second file of the job), and answers requeued (what a ' +
    'requeue writes of each job) and jobsLog too. Rust: replystate, replyacts, phonejob') -Cases {
    # --- the checks before any act ---------------------------------------------
    New-NvReceiveCase 'ping' 'ping'
    New-NvReceiveCase 'ping in capitals' 'PING'
    New-NvReceiveCase 'an unknown act' 'dance'
    New-NvReceiveCase 'a nonce seen before' 'ping' ([ordered]@{ seen = $true })
    New-NvReceiveCase 'no nonce' 'ping' ([ordered]@{ nonce = '' })
    New-NvReceiveCase 'unreadable' 'ping' ([ordered]@{ unreadable = [ordered]@{ stage = 'decrypt'; error = 'bad padding' }; nonce = '' })
    New-NvReceiveCase 'unreadable, told 5 minutes ago' 'ping' ([ordered]@{ unreadable = [ordered]@{ stage = 'decrypt'; error = 'bad padding' }; nonce = ''; refusedAgo = 5 })
    New-NvReceiveCase 'unreadable, told 20 minutes ago' 'ping' ([ordered]@{ unreadable = [ordered]@{ stage = 'decrypt'; error = 'bad padding' }; nonce = ''; refusedAgo = 20 })
    New-NvReceiveCase 'too old for ping' 'ping' ([ordered]@{ tsAge = 700 })
    New-NvReceiveCase 'young enough for skip' 'skip' ([ordered]@{ tsAge = 700 })
    New-NvReceiveCase 'too old for skip' 'skip' ([ordered]@{ tsAge = 3700 })
    New-NvReceiveCase 'too far ahead' 'skip' ([ordered]@{ tsAge = -3700 })
    New-NvReceiveCase 'too old, told 5 minutes ago' 'skip' ([ordered]@{ tsAge = 3700; refusedAgo = 5 })
    New-NvReceiveCase 'reply.hours shorter than the act''s age' 'skip' ([ordered]@{ tsAge = 1200; hours = 0.1 })
    New-NvReceiveCase 'no ts' 'ping' ([ordered]@{ tsAge = $null })
    New-NvReceiveCase 'a ts that is no number' 'ping' ([ordered]@{ tsAge = $null; tsRaw = 'soon' })
    New-NvReceiveCase 'an unknown alert' 'ping' ([ordered]@{ entry = $null })
    New-NvReceiveCase 'an expired alert' 'ping' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ expires = (Get-NvReceiveStamp -1) })) })
    New-NvReceiveCase 'an expired alert, told 5 minutes ago' 'ping' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ expires = (Get-NvReceiveStamp -1) })); refusedAgo = 5 })
    New-NvReceiveCase 'a used up alert' 'ping' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ uses = 20 })) })
    New-NvReceiveCase 'the twentieth use' 'ping' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ uses = 19 })) })
    # --- skip and stop ---------------------------------------------------------
    foreach ($st in 'queued', 'failed', 'needs-input', 'running', 'done', 'skipped') {
        New-NvReceiveCase "skip a $st job" 'skip' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = "1|$st|" })); jobs = @(, (Get-NvReceiveJob ([ordered]@{ state = $st }))) })
        New-NvReceiveCase "stop a $st job" 'stop' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = "1|$st|" })); jobs = @(, (Get-NvReceiveJob ([ordered]@{ state = $st }))) })
    }
    New-NvReceiveCase 'stop, the watcher alive' 'stop' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = '1|running|' })); jobs = @(, (Get-NvReceiveJob ([ordered]@{ state = 'running' }))); watcher = $true })
    New-NvReceiveCase 'skip, the job gone' 'skip' ([ordered]@{ jobs = @() })
    New-NvReceiveCase 'stop, the job gone, no seq' 'stop' ([ordered]@{ jobs = @(); entry = (Get-NvReceiveEntry ([ordered]@{ seq = $null })) })
    New-NvReceiveCase 'skip with no job' 'Skip' ([ordered]@{ jobs = @(); entry = (Get-NvReceiveEntry ([ordered]@{ jobId = $null })) })
    New-NvReceiveCase 'skip a job that moved on' 'skip' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = '0|queued|' })); jobs = @(, (Get-NvReceiveJob ([ordered]@{ state = 'failed' }))) })
    New-NvReceiveCase 'Stop a job that moved on' 'Stop' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = '1|needs-input|' })); jobs = @(, (Get-NvReceiveJob ([ordered]@{ state = 'running' }))) })
    New-NvReceiveCase 'skip a job the watcher took up by itself' 'skip' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = '0|running|' })); jobs = @(, (Get-NvReceiveJob ([ordered]@{ state = 'queued' }))) })
    New-NvReceiveCase 'skip with no mark' 'skip' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = $null })); jobs = @(, (Get-NvReceiveJob ([ordered]@{ state = 'failed' }))) })
    New-NvReceiveCase 'skip an auto continue' 'skip' ([ordered]@{ jobs = @(, (Get-NvReceiveJob ([ordered]@{ auto = $true; kind = 'continue'; cutUuid = 'c-1' }))) })
    New-NvReceiveCase 'skip an auto continue of a 529' 'skip' ([ordered]@{ jobs = @(, (Get-NvReceiveJob ([ordered]@{ auto = $true; kind = 'continue'; cutUuid = 'c-1' }))); marker = [ordered]@{ why = 'overloaded' } })
    New-NvReceiveCase 'skip about a chat you run yourself' 'skip' ([ordered]@{ jobs = @(); entry = (Get-NvReceiveEntry ([ordered]@{ live = $true; jobId = $null; seq = $null })) })
    New-NvReceiveCase 'stop about a chat you run yourself' 'stop' ([ordered]@{ jobs = @(); entry = (Get-NvReceiveEntry ([ordered]@{ live = $true; jobId = $null; seq = $null; provider = $null })) })
    New-NvReceiveCase 'ping about a chat you run yourself' 'ping' ([ordered]@{ jobs = @(); entry = (Get-NvReceiveEntry ([ordered]@{ live = $true; jobId = $null; seq = $null })) })
    # --- wake ------------------------------------------------------------------
    $soon = Get-NvReceiveEntry ([ordered]@{ event = 'usage'; usage = 'soon'; jobId = $null; seq = $null; sessionId = $null; mark = $null })
    New-NvReceiveCase 'wake with two queued' 'wake' ([ordered]@{ entry = $soon; jobs = @((Get-NvReceiveJob ([ordered]@{})), (Get-NvReceiveJob ([ordered]@{ id = '20261015-100001-cd34'; seq = 5 }))) })
    New-NvReceiveCase 'wake with none queued' 'wake' ([ordered]@{ entry = $soon; jobs = @() })
    New-NvReceiveCase 'wake asked a moment ago' 'wake' ([ordered]@{ entry = $soon; wakeAgo = 0.2 })
    New-NvReceiveCase 'wake asked a minute and a half ago' 'wake' ([ordered]@{ entry = $soon; wakeAgo = 1.5 })
    New-NvReceiveCase 'wake asked 3 minutes ago' 'wake' ([ordered]@{ entry = $soon; wakeAgo = 3 })
    New-NvReceiveCase 'wake on an alert that is not a soon one' 'wake'
    # --- permit and refuse -----------------------------------------------------
    function New-NvReceivePermitCase([string]$Name, [string]$Act, $Permit, $Fields, $More) {
        $p = [ordered]@{ run = 'run-1'; rid = 'r-1'; digest = 'DiGeSt'; until = (Get-NvReceiveStamp 5); state = 'open'; tool = 'Bash'; toolUseId = 'tu-1'; asked = (Get-NvReceiveStamp -5); answeredAt = $null }
        foreach ($k in @($Permit.Keys)) { $p[$k] = $Permit[$k] }
        $f = [ordered]@{ h = 'DiGeSt' }
        foreach ($k in @($Fields.Keys)) { $f[$k] = $Fields[$k] }
        $in = [ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ event = 'permit'; mark = '1|running|'; permit = $p })); jobs = @(, (Get-NvReceiveJob ([ordered]@{ state = 'running' }))); fields = $f; request = [ordered]@{ rid = 'r-1'; tool = 'Bash' } }
        foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] }
        return New-NvReceiveCase $Name $Act $in
    }
    New-NvReceivePermitCase 'permit' 'permit' ([ordered]@{}) ([ordered]@{}) ([ordered]@{})
    New-NvReceivePermitCase 'refuse' 'refuse' ([ordered]@{}) ([ordered]@{}) ([ordered]@{})
    New-NvReceivePermitCase 'refuse with a note' 'Refuse' ([ordered]@{}) ([ordered]@{ h = 'other'; text = 'not that' }) ([ordered]@{})
    New-NvReceivePermitCase 'refuse with a blank note' 'refuse' ([ordered]@{}) ([ordered]@{ text = '  ' }) ([ordered]@{})
    New-NvReceivePermitCase 'permit naming another request' 'permit' ([ordered]@{}) ([ordered]@{ h = 'digest' }) ([ordered]@{})
    New-NvReceivePermitCase 'permit already allowed' 'permit' ([ordered]@{ state = 'allowed'; answeredAt = (Get-NvReceiveStamp -2) }) ([ordered]@{}) ([ordered]@{})
    New-NvReceivePermitCase 'permit already refused' 'permit' ([ordered]@{ state = 'refused'; answeredAt = (Get-NvReceiveStamp -2) }) ([ordered]@{}) ([ordered]@{})
    New-NvReceivePermitCase 'permit after its timeout' 'permit' ([ordered]@{ state = 'timeout' }) ([ordered]@{}) ([ordered]@{})
    New-NvReceivePermitCase 'permit once gone' 'refuse' ([ordered]@{ state = 'gone' }) ([ordered]@{}) ([ordered]@{})
    New-NvReceivePermitCase 'permit past its deadline' 'permit' ([ordered]@{ until = (Get-NvReceiveStamp -1) }) ([ordered]@{}) ([ordered]@{})
    New-NvReceivePermitCase 'permit the bridge already allowed' 'refuse' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ request = [ordered]@{ rid = 'r-1'; answer = 'allowed' } })
    New-NvReceivePermitCase 'permit the bridge already refused' 'permit' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ request = [ordered]@{ rid = 'r-1'; answer = 'refused' } })
    New-NvReceivePermitCase 'permit with the request gone' 'permit' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ request = $null })
    New-NvReceivePermitCase 'permit with the request withdrawn' 'permit' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ request = [ordered]@{ rid = 'r-1'; withdrawn = $true } })
    New-NvReceivePermitCase 'permit for another run' 'permit' ([ordered]@{ run = 'run-0' }) ([ordered]@{}) ([ordered]@{})
    New-NvReceivePermitCase 'permit for a job no longer running' 'permit' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ jobs = @(, (Get-NvReceiveJob ([ordered]@{ state = 'done' }))) })
    New-NvReceivePermitCase 'permit with the job gone' 'refuse' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ jobs = @() })
    New-NvReceiveCase 'permit on an alert that asked nothing' 'permit'
    New-NvReceiveCase 'refuse on an alert that asked nothing' 'refuse'
    # --- answer ----------------------------------------------------------------
    $raw = '[{"question":"Which colour?","header":"Colour","multiSelect":false,"options":[{"label":"Red","description":"warm"},{"label":"Blue","description":"cool"}]}]'
    $rid = 'abcdefgh23'
    $qh = Get-ChatqAskDigest $rid 's-1' $raw
    function New-NvReceiveAskCase([string]$Name, $Req, $Fields, $More) {
        $r = [ordered]@{ rid = $rid; session = 's-1'; until = (Get-NvReceiveStamp 30); state = 'open'; questionsRaw = $raw; toolUseId = 'tu-1' }
        foreach ($k in @($Req.Keys)) { $r[$k] = $Req[$k] }
        $f = [ordered]@{ rid = $rid; qh = $qh; a = @(, @(1)); o = @('') }
        foreach ($k in @($Fields.Keys)) { $f[$k] = $Fields[$k] }
        $in = [ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ event = 'needs-input'; live = $true; jobId = $null; seq = $null; mark = $null })); jobs = @(); fields = $f; ask = $r; config = [ordered]@{ ask = [ordered]@{ on = $true } }; hookAlive = $true; pending = [ordered]@{ raw = $raw; toolUseId = 'tu-1' } }
        foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] }
        return New-NvReceiveCase $Name 'answer' $in
    }
    New-NvReceiveAskCase 'answer' ([ordered]@{}) ([ordered]@{}) ([ordered]@{})
    New-NvReceiveAskCase 'answer with Other text' ([ordered]@{}) ([ordered]@{ a = @(, @()); o = @('green') }) ([ordered]@{})
    New-NvReceiveAskCase 'answer switched off' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ config = [ordered]@{ ask = [ordered]@{ on = $false } } })
    New-NvReceiveAskCase 'answer with no request' ([ordered]@{}) ([ordered]@{ rid = 'zzzzzzzz22' }) ([ordered]@{})
    New-NvReceiveAskCase 'answer with an rid that names no file' ([ordered]@{}) ([ordered]@{ rid = '..\x' }) ([ordered]@{})
    New-NvReceiveAskCase 'answer for another chat' ([ordered]@{ session = 's-2' }) ([ordered]@{}) ([ordered]@{})
    New-NvReceiveAskCase 'answer already answered at the PC' ([ordered]@{ state = 'pc' }) ([ordered]@{}) ([ordered]@{})
    New-NvReceiveAskCase 'answer already answered from the phone' ([ordered]@{ state = 'answered'; answeredAt = (Get-NvReceiveStamp -3) }) ([ordered]@{}) ([ordered]@{})
    New-NvReceiveAskCase 'answer to a declined question' ([ordered]@{ state = 'declined'; why = 'too long' }) ([ordered]@{}) ([ordered]@{})
    New-NvReceiveAskCase 'answer to a gone question' ([ordered]@{ state = 'gone' }) ([ordered]@{}) ([ordered]@{})
    New-NvReceiveAskCase 'answer too late' ([ordered]@{ until = (Get-NvReceiveStamp -1) }) ([ordered]@{}) ([ordered]@{})
    New-NvReceiveAskCase 'answer with the hook dead' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ hookAlive = $false })
    New-NvReceiveAskCase 'answer to a changed question' ([ordered]@{}) ([ordered]@{ qh = 'nope' }) ([ordered]@{})
    New-NvReceiveAskCase 'answer, nothing pending' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ pending = $null })
    New-NvReceiveAskCase 'answer, another call pending' ([ordered]@{}) ([ordered]@{}) ([ordered]@{ pending = [ordered]@{ raw = $raw; toolUseId = 'tu-2' } })
    New-NvReceiveAskCase 'answer that answers nothing' ([ordered]@{}) ([ordered]@{ a = @(, @()) }) ([ordered]@{})
    # --- status, and an act named as a branch is -------------------------------
    $report = "chatq 1 queued`n#4 Fix the build"
    New-NvReceiveCase 'status' 'status' ([ordered]@{ report = $report })
    New-NvReceiveCase 'status in capitals, the job gone' 'STATUS' ([ordered]@{ report = $report; jobs = @() })
    $mine = Get-NvReceiveEntry ([ordered]@{ live = $true; jobId = $null; seq = $null; mark = $null })
    New-NvReceiveCase 'status of a chat you run yourself' 'status' ([ordered]@{ report = $report; entry = $mine; jobs = @() })
    New-NvReceiveCase 'an act named moved-on' 'moved-on'
    New-NvReceiveCase 'an act named Moved-On, the job gone' 'Moved-On' ([ordered]@{ jobs = @() })
    New-NvReceiveCase 'an act named moved-on, nothing to name' 'moved-on' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ title = $null; jobId = $null; sessionId = $null })); jobs = @() })
    New-NvReceiveCase 'an act named live-refused' 'live-refused'
    New-NvReceiveCase 'an act named live-refused, a chat you run yourself' 'live-refused' ([ordered]@{ entry = $mine; jobs = @() })
    # --- read ------------------------------------------------------------------
    $sentIt = [ordered]@{ sent = $true; why = $null }
    $off = [ordered]@{ sent = $false; why = 'whole answers are off on the PC - chatnotify -FullText on' }
    $mute = [ordered]@{ sent = $false; why = $null }
    New-NvReceiveCase 'read, sent' 'read' ([ordered]@{ read = $sentIt })
    New-NvReceiveCase 'read in capitals' 'READ' ([ordered]@{ read = $sentIt })
    New-NvReceiveCase 'read, not sent' 'read' ([ordered]@{ read = $off })
    New-NvReceiveCase 'read, not sent, no words why' 'read' ([ordered]@{ read = $mute })
    New-NvReceiveCase 'read, not sent, with a relay' 'read' ([ordered]@{ read = $off; keep = $true })
    New-NvReceiveCase 'read, sent, with a relay' 'read' ([ordered]@{ read = $sentIt; keep = $true })
    New-NvReceiveCase 'read, not sent, the day used up' 'read' ([ordered]@{ read = $off; used = $true })
    New-NvReceiveCase 'read, not sent, the day used up, with a relay' 'read' ([ordered]@{ read = $off; used = $true; keep = $true })
    New-NvReceiveCase 'read of a job that is gone' 'read' ([ordered]@{ read = $sentIt; jobs = @() })
    $ran = Get-NvReceiveEntry ([ordered]@{ event = 'done'; live = $true; jobId = $null; seq = $null; mark = $null })
    New-NvReceiveCase 'read of a chat you run yourself' 'read' ([ordered]@{ read = $sentIt; entry = $ran; jobs = @() })
    $codex = Get-NvReceiveEntry ([ordered]@{ live = $true; jobId = $null; seq = $null; mark = $null; provider = 'codex' })
    New-NvReceiveCase 'read of a Codex chat' 'read' ([ordered]@{ read = $sentIt; entry = $codex; jobs = @() })
    $none = Get-NvReceiveEntry ([ordered]@{ jobId = $null; seq = $null; sessionId = $null; mark = $null })
    New-NvReceiveCase 'read of an alert about no chat' 'read' ([ordered]@{ read = [ordered]@{ sent = $false; why = 'that alert is not about a chat' }; entry = $none; jobs = @() })
    # a chat that waits on a question: the answer carries it
    $colour = '[{"question":"Which colour?","header":"Colour","multiSelect":false,"options":[{"label":"Red","description":"warm"},{"label":"Blue","description":"cool"}]}]'
    $waits = @((Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'), (Get-NvReceiveLine '10:29' 'assistant' @(, [ordered]@{ type = 'tool_use'; id = 'tu-9'; name = 'AskUserQuestion'; input = [ordered]@{ questions = (Read-NvJson $colour) } })))
    $mine = Get-NvReceiveEntry ([ordered]@{ event = 'needs input'; live = $true; jobId = $null; seq = $null; mark = $null; path = '%ROOT%/s-1.jsonl'; cwd = '%ROOT%/work' })
    New-NvReceivePromptCase 'read of a chat waiting on a question' ([ordered]@{ read = $sentIt; entry = $mine; jobs = @(); chat = $waits }) 'read'
    New-NvReceivePromptCase 'read of a chat with no question open' ([ordered]@{ read = $sentIt; entry = $mine; jobs = @() }) 'read'
    $asksJob = Get-NvReceivePromptJob ([ordered]@{ state = 'needs-input' })
    New-NvReceivePromptCase 'read of a job whose chat asks' ([ordered]@{ read = $sentIt; entry = (Get-NvReceiveEntry ([ordered]@{ event = 'needs input'; path = '%ROOT%/s-1.jsonl'; cwd = '%ROOT%/work' })); jobs = @(, $asksJob); chat = $waits }) 'read'
    # --- prompt ----------------------------------------------------------------
    $path = '%ROOT%/s-1.jsonl'
    $asks = Get-NvReceiveJob ([ordered]@{ state = 'needs-input'; endedAt = '2026-10-15T10:30:00.000Z'; path = $path; cwd = '%ROOT%/work'; home = $null })
    $asksMark = "1|needs-input|$([DateTimeOffset]::Parse('2026-10-15T10:30:00Z', [System.Globalization.CultureInfo]::InvariantCulture).ToUnixTimeMilliseconds())"
    New-NvReceivePromptCase 'prompt after a done job'
    New-NvReceivePromptCase 'prompt closes a job waiting on input' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ event = 'needs-input'; mark = $asksMark; path = $path; cwd = '%ROOT%/work' })); jobs = @(, $asks) })
    New-NvReceivePromptCase 'prompt to a chat that moved on' ([ordered]@{ handed = $true; chat = @((Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'), (Get-NvReceiveLine '11:30' 'user' 'typed at the PC' 'default')) })
    $own = Get-NvReceiveEntry ([ordered]@{ event = 'permit'; live = $true; jobId = $null; seq = $null; mark = $null; path = $path; cwd = '%ROOT%/work' })
    New-NvReceivePromptCase 'prompt to a chat you run yourself' ([ordered]@{ entry = $own; jobs = @(); sessions = @(, [ordered]@{ sessionId = 's-1'; status = 'idle' }) })
    New-NvReceivePromptCase 'prompt to a chat on a permission prompt' ([ordered]@{ entry = $own; jobs = @(); sessions = @(, [ordered]@{ sessionId = 's-1'; status = 'waiting' }) })
    $question = @((Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'), (Get-NvReceiveLine '10:29' 'assistant' @(, [ordered]@{ type = 'tool_use'; id = 'tu-9'; name = 'AskUserQuestion'; input = [ordered]@{ questions = @() } })))
    New-NvReceivePromptCase 'prompt to a chat waiting on a question' ([ordered]@{ entry = $own; jobs = @(); chat = $question; sessions = @(, [ordered]@{ sessionId = 's-1'; status = 'waiting' }) })
    New-NvReceivePromptCase 'prompt under a cap' ([ordered]@{ maxMode = 'acceptEdits'; chat = @(, (Get-NvReceiveLine '10:00' 'user' 'start the build' 'bypassPermissions')) })
    New-NvReceivePromptCase 'prompt on a used up alert' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ uses = 20; path = $path; cwd = '%ROOT%/work' })) })
    # the job's own mode, unless the chat's lower one wins: typed into after the
    # job ended, or the job closed as answered there
    $edits = Get-NvReceivePromptJob ([ordered]@{ mode = 'acceptEdits' })
    New-NvReceivePromptCase 'prompt in the job''s own mode' ([ordered]@{ jobs = @(, $edits) })
    New-NvReceivePromptCase 'prompt after the chat was put in plan at the PC' ([ordered]@{ jobs = @(, $edits); chat = @((Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'), (Get-NvReceiveLine '10:45' 'user' 'only plan the rest' 'plan')) })
    $closed = [DateTimeOffset]::Parse('2026-10-15T10:50:00Z', [System.Globalization.CultureInfo]::InvariantCulture).ToUnixTimeMilliseconds()
    $answered = Get-NvReceivePromptJob ([ordered]@{ state = 'skipped'; endedAt = '2026-10-15T10:50:00.000Z'; mode = 'acceptEdits'; result = [ordered]@{ kind = 'skipped'; reason = 'answered in the chat' } })
    New-NvReceivePromptCase 'prompt to a job answered in the chat' ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = "1|skipped|$closed"; path = $path; cwd = '%ROOT%/work' })); jobs = @(, $answered) })
    $doneMark = "1|done|$([DateTimeOffset]::Parse('2026-10-15T10:30:00Z', [System.Globalization.CultureInfo]::InvariantCulture).ToUnixTimeMilliseconds())"
    # what the phone was shown: seen over at, len, and a transcript found again
    New-NvReceivePromptCase 'prompt to a chat typed into after it was seen' ([ordered]@{ handed = $true
            entry = (Get-NvReceiveEntry ([ordered]@{ mark = $doneMark; path = $path; cwd = '%ROOT%/work'; seen = (Get-NvReceiveStamp -80) }))
            chat = @((Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'), (Get-NvReceiveLine '10:50' 'user' 'typed at the PC' 'default'))
        })
    New-NvReceivePromptCase 'prompt where the line was there when the phone was shown it' ([ordered]@{ lenOfChat = $true; chat = @((Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'), (Get-NvReceiveLine '11:30' 'user' 'typed at the PC' 'default')) })
    $old = '%ROOT%/old/s-1.jsonl'
    New-NvReceivePromptCase 'prompt to a chat that moved on, its transcript moved' ([ordered]@{ handed = $true
            entry = (Get-NvReceiveEntry ([ordered]@{ mark = $doneMark; path = $old; cwd = '%ROOT%/work' }))
            jobs = @(, (Get-NvReceivePromptJob ([ordered]@{ path = $old })))
            chat = @((Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'), (Get-NvReceiveLine '11:30' 'user' 'typed at the PC' 'default'))
            index = @('"Provider","Path","Size","Mtime","Id","Title","Titled","Group","Hidden","When","First","Last","Cwd","NoCwd"', '"claude","%ROOT%/s-1.jsonl","1","1","s-1","start the build","first message","work","False","2026-10-15T10:00:00.0000000+00:00","","","%ROOT%/work","False"')
        })
    # the config dir: the job's, else what the alert says - the default one is
    # said as null - else the environment's
    New-NvReceivePromptCase 'prompt keeps the job''s config dir' ([ordered]@{ configDir = 'C:/cfg/env'
            entry = (Get-NvReceiveEntry ([ordered]@{ mark = $doneMark; path = $path; cwd = '%ROOT%/work'; home = 'C:/cfg/alert' }))
            jobs = @(, (Get-NvReceivePromptJob ([ordered]@{ home = 'C:/cfg/job' })))
        })
    $idle = @(, [ordered]@{ sessionId = 's-1'; status = 'idle' })
    New-NvReceivePromptCase 'prompt with the alert saying the default config dir' ([ordered]@{ configDir = 'C:/cfg/env'; entry = $own; jobs = @(); sessions = $idle })
    $bare = Get-NvReceiveEntry ([ordered]@{ event = 'permit'; live = $true; jobId = $null; seq = $null; mark = $null; path = $path; cwd = '%ROOT%/work' })
    $bare.Remove('home')
    New-NvReceivePromptCase 'prompt with no config dir on the alert' ([ordered]@{ configDir = 'C:/cfg/env'; entry = $bare; jobs = @(); sessions = $idle })
    # a Codex chat is a row only once indexed
    $sid = '0a1b2c3d-0000-4000-8000-000000000009'
    $file = "rollout-2026-10-15T09-00-00-$sid.jsonl"
    $rollout = "%ROOT%/$file"
    $codex = @(
        ('{"timestamp":"2026-10-15T09:00:00.000Z","type":"session_meta","payload":{"id":"' + $sid + '","cwd":"%ROOT%/work","originator":"codex_cli_rs"}}')
        '{"timestamp":"2026-10-15T09:00:01.000Z","type":"turn_context","payload":{"cwd":"%ROOT%/work","sandbox_policy":{"type":"danger-full-access"}}}'
        '{"timestamp":"2026-10-15T09:00:02.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"start the build"}]}}'
    )
    $index = @(
        '"Provider","Path","Size","Mtime","Id","Title","Titled","Group","Hidden","When","First","Last","Cwd","NoCwd"'
        ('"codex","' + $rollout + '","1","1","' + $sid + '","start the build","first message","work","False","2026-10-15T09:00:02.0000000+00:00","","","%ROOT%/work","False"')
    )
    New-NvReceivePromptCase 'prompt to a Codex chat you run yourself, capped' ([ordered]@{ maxMode = 'acceptEdits'; jobs = @(); chatFile = $file; chat = $codex; index = $index
            entry = (Get-NvReceiveEntry ([ordered]@{ event = 'permit'; provider = 'codex'; sessionId = $sid; live = $true; jobId = $null; seq = $null; mark = $null; path = $rollout; cwd = '%ROOT%/work' })) })
    # --- retry and allow -------------------------------------------------------
    New-NvReceiveRequeueCase 'retry a failed job whose prompt landed' 'retry' ([ordered]@{ deferUntil = '2026-10-15T13:00:00.000Z'; retryAt = '2026-10-15T13:00:00.000Z'; limitTries = 3; autoContinue = $true })
    New-NvReceiveRequeueCase 'retry a failed job whose prompt did not land' 'retry' $null ([ordered]@{ prompts = [ordered]@{ 'p.md' = 'something else' } })
    New-NvReceiveRequeueCase 'retry a job that never started' 'retry' ([ordered]@{ startedAt = $null })
    New-NvReceiveRequeueCase 'RETRY a job that needs input' 'RETRY' ([ordered]@{ state = 'needs-input' }) ([ordered]@{ prompts = [ordered]@{} })
    New-NvReceiveRequeueCase 'retry a job already retried as continue' 'retry' ([ordered]@{ retryAs = 'continue' }) ([ordered]@{ prompts = [ordered]@{} })
    New-NvReceiveRequeueCase 'retry a job parked behind a question' 'retry' ([ordered]@{ state = 'needs-input'; result = [ordered]@{ kind = 'needs-input'; behindAsk = 'tu-1' } })
    foreach ($st in 'done', 'skipped', 'queued', 'running') {
        New-NvReceiveRequeueCase "retry a $st job" 'retry' ([ordered]@{ state = $st })
        New-NvReceiveRequeueCase "allow a $st job" 'allow' ([ordered]@{ state = $st })
    }
    New-NvReceiveRequeueCase 'allow a failed job' 'allow'
    New-NvReceiveRequeueCase 'retry, the job gone' 'retry' $null ([ordered]@{ jobs = @() })
    $noSeq = Get-NvReceiveEntry ([ordered]@{ seq = $null; mark = $null; path = '%ROOT%/s-1.jsonl'; cwd = '%ROOT%/work' })
    New-NvReceiveRequeueCase 'ALLOW, the job gone, no seq' 'ALLOW' $null ([ordered]@{ jobs = @(); entry = $noSeq })
    New-NvReceiveRequeueCase 'retry on an alert with no job' 'retry' $null ([ordered]@{ jobs = @(); entry = (Get-NvReceiveEntry ([ordered]@{ jobId = $null; mark = $null; path = '%ROOT%/s-1.jsonl'; cwd = '%ROOT%/work' })) })
    New-NvReceiveRequeueCase 'retry with two files of the job' 'retry' $null ([ordered]@{ twin = $true })
    foreach ($act in 'retry', 'Allow') {
        New-NvReceiveRequeueCase "$act about a chat you run yourself" $act $null ([ordered]@{ jobs = @(); entry = $own; sessions = $idle })
    }
    # the chat or the job went on at the PC
    $typed = @((Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'), (Get-NvReceiveLine '11:30' 'user' 'typed at the PC' 'default'))
    New-NvReceiveRequeueCase 'retry a job that moved on' 'retry' ([ordered]@{ state = 'done' }) ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = '1|failed|1'; path = '%ROOT%/s-1.jsonl'; cwd = '%ROOT%/work' })) })
    New-NvReceiveRequeueCase 'allow a job answered in the chat' 'allow' ([ordered]@{ state = 'needs-input' }) ([ordered]@{ chat = $typed })
    New-NvReceiveRequeueCase 'allow a job closed as answered already' 'allow' ([ordered]@{ state = 'skipped'; result = [ordered]@{ kind = 'skipped'; reason = 'answered in the chat' } }) ([ordered]@{ entry = (Get-NvReceiveEntry ([ordered]@{ mark = '1|needs-input|1'; path = '%ROOT%/s-1.jsonl'; cwd = '%ROOT%/work' })) })
    New-NvReceiveRequeueCase 'retry after typing, the job titled' 'retry' $null ([ordered]@{ chat = $typed })
    New-NvReceiveRequeueCase 'allow after typing, the entry titled' 'allow' ([ordered]@{ title = '' }) ([ordered]@{ chat = $typed })
    $untitled = Get-NvReceiveEntry ([ordered]@{ title = $null; jobId = $null; mark = $null; path = '%ROOT%/s-1.jsonl'; cwd = '%ROOT%/work' })
    New-NvReceiveRequeueCase 'retry after typing, nothing titled' 'retry' $null ([ordered]@{ jobs = @(); entry = $untitled; chat = $typed })
    New-NvReceiveRequeueCase 'retry after typing, the transcript moved' 'retry' ([ordered]@{ path = '%ROOT%/old/s-1.jsonl' }) ([ordered]@{ chat = $typed
            index = @('"Provider","Path","Size","Mtime","Id","Title","Titled","Group","Hidden","When","First","Last","Cwd","NoCwd"', '"claude","%ROOT%/s-1.jsonl","1","1","s-1","start the build","first message","work","False","2026-10-15T10:00:00.0000000+00:00","","","%ROOT%/work","False"')
        })
    # the mode under the cap: retry's is the job's, else the one it had when
    # queued; allow's is up to acceptEdits
    foreach ($cap in 'keep', 'plan', 'default', 'acceptEdits', 'bypassPermissions') {
        foreach ($mode in 'plan', 'acceptEdits', 'bypassPermissions') {
            New-NvReceiveRequeueCase "retry a $mode job under $cap" 'retry' ([ordered]@{ mode = $mode }) ([ordered]@{ maxMode = $cap })
            New-NvReceiveRequeueCase "allow a $mode job under $cap" 'allow' ([ordered]@{ mode = $mode; state = 'needs-input' }) ([ordered]@{ maxMode = $cap })
        }
    }
    New-NvReceiveRequeueCase 'retry under a cap, the mode from queueing' 'retry' ([ordered]@{ mode = $null; modeAtQueue = 'bypassPermissions' }) ([ordered]@{ maxMode = 'acceptEdits' })
    New-NvReceiveRequeueCase 'retry with no mode under plan' 'retry' $null ([ordered]@{ maxMode = 'plan' })
    foreach ($m in 'default', 'plan', 'manual', '') {
        New-NvReceiveRequeueCase "allow from '$m'" 'allow' ([ordered]@{ modeAtQueue = $m; state = 'needs-input' })
    }
    New-NvReceiveRequeueCase 'allow above acceptEdits' 'allow' ([ordered]@{ mode = 'auto'; state = 'needs-input' })
    New-NvReceiveRequeueCase 'allow, the mode differing from the cap by case' 'allow' ([ordered]@{ mode = 'AcceptEdits'; state = 'needs-input' }) ([ordered]@{ maxMode = 'acceptEdits' })
    # a Codex job: its own pick, else its chat's
    $codexAt = [ordered]@{ provider = 'codex'; sessionId = $sid; path = $rollout; sandbox = 'danger-full-access' }
    function New-NvReceiveCodexCase([string]$Name, [string]$Act, $Over, $Cap) {
        $job = [ordered]@{}
        foreach ($k in @($codexAt.Keys)) { $job[$k] = $codexAt[$k] }
        foreach ($k in @($Over.Keys)) { $job[$k] = $Over[$k] }
        $e = Get-NvReceiveEntry ([ordered]@{ provider = 'codex'; sessionId = $sid; mark = '1|failed|1792060200000'; path = $rollout; cwd = '%ROOT%/work' })
        if ($job.state -eq 'needs-input') { $e.mark = '1|needs-input|1792060200000' }
        return New-NvReceiveRequeueCase $Name $Act $job ([ordered]@{ entry = $e; chatFile = $file; chat = $codex; index = $index; maxMode = $Cap })
    }
    New-NvReceiveCodexCase 'retry a Codex job under a cap' 'retry' ([ordered]@{}) 'acceptEdits'
    New-NvReceiveCodexCase 'retry a Codex job, no cap' 'retry' ([ordered]@{}) 'keep'
    New-NvReceiveCodexCase 'retry a Codex job picked wider than its chat' 'retry' ([ordered]@{ mode = 'danger-full-access'; sandbox = 'workspace-write' }) 'plan'
    New-NvReceiveCodexCase 'retry a Codex job picked within the cap' 'retry' ([ordered]@{ mode = 'read-only' }) 'plan'
    New-NvReceiveCodexCase 'retry a Codex job whose chat is read-only' 'retry' ([ordered]@{ sandbox = 'readOnly' }) 'default'
    New-NvReceiveCodexCase 'retry a Codex job of a chat in camel case' 'retry' ([ordered]@{ sandbox = 'dangerFullAccess' }) 'default'
    New-NvReceiveCodexCase 'allow a Codex job' 'allow' ([ordered]@{ state = 'needs-input' }) 'keep'
    foreach ($provider in 'antigravity', 'copilot', 'copilotcli', 'gemini') {
        foreach ($cap in 'keep', 'plan', 'default', 'acceptEdits') {
            New-NvReceiveRequeueCase "retry a $provider job under $cap" 'retry' ([ordered]@{ provider = $provider }) ([ordered]@{ maxMode = $cap })
        }
    }
    foreach ($provider in 'antigravity', 'copilot', 'copilotcli') {
        foreach ($cap in 'manual', 'acceptEdits') {
            New-NvReceiveRequeueCase "retry a bypassPermissions $provider job under $cap" 'retry' ([ordered]@{ provider = $provider; mode = 'bypassPermissions' }) ([ordered]@{ maxMode = $cap })
        }
    }
    # PowerShell's alone: chatqd hands these over unsaved
    New-NvReceiveRequeueCase 'retry over a transcript record that is a list' 'retry' $null ([ordered]@{ handed = $true; chat = @(, "[$(Get-NvReceiveLine '10:00' 'user' 'start the build' 'default'),$(Get-NvReceiveLine '10:01' 'user' 'more' 'default')]") })
    New-NvReceiveRequeueCase 'retry a Codex job whose sandbox word is not ASCII' 'retry' ([ordered]@{ provider = 'codex'; sandbox = "managed$([char]0x00E9)" }) ([ordered]@{ handed = $true; maxMode = 'plan' })
} -Expect {
    param($In, $Name)
    $r = $null
    Use-NvTimeZone 'Korea Standard Time' {
        Use-NvCulture 'en-US' {
            Use-NvClock '2026-10-15T12:00:00Z' { $script:NvReceiveAnswer = Invoke-NvReceive $In }
        }
    }
    return $script:NvReceiveAnswer
}
