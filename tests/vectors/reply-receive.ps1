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

function Hide-NvReceiveVaries([string]$Text) {
    # this PC's name, and the seconds counted against the real clock
    return (($Text.Replace([Environment]::MachineName, '%PC%') -replace '(sent|after) \d+ s', '$1 # s') -replace '\d+ s ahead', '# s ahead')
}

function Invoke-NvReceive($In) {
    $null = Enter-NvData 'reply-receive'
    $wasAlive = $script:ChatqAskAliveSeam
    $wasWake = $script:ChatqPhoneWakeAt
    $wasHandled = $script:ChatqReplyHandled
    $wasSeen = $script:ChatqReplySeen
    $wasSent = $script:ChatqAskSent
    try {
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
        function Get-ChatqRowById { param($Id, $Provider, $Path, $Cwd) return $null }
        function Test-ChatqWatcherAlive { return [bool]$In.watcher }
        function Get-ChatqAskTranscript { param($SessionId, $Cwd, $AskHome) return $null }
        function Get-ChatqPendingAsk {
            param($Transcript)
            if (-not $In.pending) { return $null }
            return [pscustomobject]@{ Questions = @(Get-ChatqAskQuestionsOf ([string]$In.pending.raw)); ToolUseId = [string]$In.pending.toolUseId }
        }

        $utf8 = New-Object System.Text.UTF8Encoding $false
        $put = {
            param($path, $obj)
            New-ChatqDir (Split-Path -Parent $path)
            [System.IO.File]::WriteAllText($path, (ConvertTo-NvJson $obj), $utf8)
        }
        $state = [ordered]@{ lastId = 'MsG0'; alerts = [ordered]@{}; seen = [ordered]@{}; refused = [ordered]@{} }
        if ($In.entry) { $state.alerts['a1'] = $In.entry }
        if ($In.seen) { $state.seen['n-1'] = (Get-NvReceiveStamp -1) }
        if ($null -ne $In.refusedAgo) { $state.refused['a1'] = (Get-NvReceiveStamp (-[int]$In.refusedAgo)) }
        & $put $script:ChatqReplyPath $state
        foreach ($j in @($In.jobs)) { if ($j) { & $put (Join-Path $script:ChatqQueueDir "$($j.id).json") $j } }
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
        $rc = [pscustomobject]@{ Topic = 'nv-topic'; Hours = [double]$In.hours; MaxMode = $null }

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
        return ([ordered]@{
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
    }
    finally {
        $script:ChatqAskAliveSeam = $wasAlive
        $script:ChatqPhoneWakeAt = $wasWake
        $script:ChatqReplyHandled = $wasHandled
        $script:ChatqReplySeen = $wasSeen
        $script:ChatqAskSent = $wasSent
        Exit-NvData
    }
}

Register-NvVector -Name 'reply-receive' -About ('Receive-ChatqReply and Invoke-ChatqReply (src/phone.ps1) for a reply already opened, ' +
    'at 2026-10-15T12:00:00Z in Korea Standard Time: the alert a1 (entry; null: unknown), seen (its nonce is in the file), ' +
    'refusedAgo (minutes), jobs, the act, nonce, tsAge (seconds since sealed, taken off the real clock) or tsRaw, the payload''s ' +
    'other fields, unreadable (what the opener said), and what the act reads (marker, watcher, wakeAgo minutes, request, config, ' +
    'ask, hookAlive, pending). The answer: result (acted, unsaved, null), the alerts sent, the saved state, the jobs, the files ' +
    'written (at as a bool), the ask request''s state and replies.log without stamps. The PC''s name is %PC%, the seconds since ' +
    'sealed #. Acts: ping, skip, stop, wake, permit, refuse, answer, and one unknown. Rust: replystate, replyacts') -Cases {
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
