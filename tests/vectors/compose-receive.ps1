# The phone board's send, continue and new, a chatq3c message already opened: taken by
# Receive-ChatqCompose and acted on by Invoke-ChatqCompose, over fixed state,
# the push, the toast and the down topic stubbed. Loaded by tests\vectors.ps1.

function Get-NvComposeStamp([int]$Minutes) {
    return ([datetime]::SpecifyKind([datetime]'2026-10-15T12:00:00', 'Utc')).AddMinutes($Minutes).ToString('o')
}

function Get-NvComposeLine([string]$Clock, [string]$Type, $Content, [string]$Mode, [string]$Sid = 's-1') {
    # one line of the chat the send goes into, at 2026-10-15 <Clock> UTC
    $m = [ordered]@{ role = $Type; content = $Content }
    $r = [ordered]@{ parentUuid = $null; isSidechain = $false; type = $Type; message = $m; uuid = "u-$Clock"; timestamp = "2026-10-15T$($Clock):00.000Z"; cwd = '%ROOT%/work'; sessionId = $Sid }
    if ($Mode) { $r['permissionMode'] = $Mode }
    return (ConvertTo-NvJson $r -Compress)
}

function Get-NvComposeChat([string]$Sid = 's-1', [string]$Mode = 'default') {
    return @((Get-NvComposeLine '10:00' 'user' 'start the build' $Mode $Sid), (Get-NvComposeLine '10:29' 'assistant' @(, [ordered]@{ type = 'text'; text = 'built' }) '' $Sid))
}

function Get-NvComposeCut([string]$Extra, $Uuid = 'lim-1', [string]$Mode = 'default', [string]$Text = 'You''ve hit your limit') {
    # a chat whose last record, at 10:29, carries -Extra (raw JSON): by
    # default a usage limit's cut-off with its reset
    if (-not $Extra) { $Extra = '"isApiErrorMessage":true,"error":"rate_limit","quotaLimits":{"resetsAt":1792069200}' }
    $u = if ($Uuid) { ',"uuid":"' + $Uuid + '"' } else { '' }
    $last = '{"type":"assistant","isSidechain":false' + $u + ',"timestamp":"2026-10-15T10:29:00.000Z","sessionId":"s-1",' + $Extra +
        ',"message":{"role":"assistant","content":[{"type":"text","text":"' + $Text + '"}]}}'
    return @((Get-NvComposeLine '10:00' 'user' 'start the build' $Mode), $last)
}

function Get-NvComposePick($More) {
    # a board handle of a chat in data/replies.json, shown at 11:00
    $p = [ordered]@{ kind = 'chat'; sessionId = 's-1'; provider = 'claude'; path = '%ROOT%/s-1.jsonl'; cwd = '%ROOT%/work'; home = $null; title = 'start the build'; at = (Get-NvComposeStamp -60); expires = (Get-NvComposeStamp 600) }
    if ($More) { foreach ($k in @($More.Keys)) { $p[$k] = $More[$k] } }
    return $p
}

function Get-NvComposeJob([int]$Seq, [string]$State) {
    # a job of the chat's that the send is queued beside
    return ([ordered]@{ id = "20261015-10000$Seq-ab12"; seq = $Seq; state = $State; kind = 'prompt'; provider = 'claude'; title = 'start the build'; sessionId = 's-1'; createdAt = (Get-NvComposeStamp -90); attempts = 1; endedAt = $null; runId = 'run-1'; history = @() })
}

function New-NvComposeCase([string]$Name, $More) {
    # input: act, the handle and the short id the page names, nonce, tsAge
    # (seconds since the phone sealed it), pick (null: no such handle), fields
    # (the payload's others), hour ([minutes ago, act, how many]), and what
    # else the case reads. handed: chatqd leaves it to the reply step, so only
    # PowerShell answers it
    $in = [ordered]@{ id = 'MsG1'; cid = 'klmnopqrst'; hours = 12; on = $true; keep = $null; downPerDay = 150; maxMode = $null; act = 'send'; tsAge = 30; nonce = 'n-1'
        handle = 'abcdef'; shortId = 's-1'; pick = (Get-NvComposePick); fields = [ordered]@{ text = 'now run the tests' }
        chatFile = 's-1.jsonl'; chat = (Get-NvComposeChat) }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return ([ordered]@{ name = $Name; input = $in })
}

function New-NvComposeNewCase([string]$Name, $More, $Fields) {
    # a new chat by a folder's handle, as the board's folders are
    # (New-ChatqPhoneNewChat): -Fields in place of the page's name and text
    $folder = Get-NvComposeFolder
    $in = [ordered]@{ act = 'new'; shortId = ''; pick = $folder; newMode = $null; fields = [ordered]@{ text = 'start the next one'; name = 'Night run' } }
    if ($Fields) { $in['fields'] = $Fields }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return (New-NvComposeCase $Name $in)
}

function New-NvComposeContinueCase([string]$Name, $More) {
    # the board's "Continue at reset": no short id and no other field, into a
    # chat the limit cut off
    $in = [ordered]@{ act = 'continue'; shortId = ''; fields = [ordered]@{}; chat = (Get-NvComposeCut) }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return (New-NvComposeCase $Name $in)
}

function Get-NvComposeFolder($More) {
    $p = [ordered]@{ kind = 'folder'; cwd = '%ROOT%/work'; title = 'work'; at = (Get-NvComposeStamp -60); expires = (Get-NvComposeStamp 600) }
    if ($More) { foreach ($k in @($More.Keys)) { $p[$k] = $More[$k] } }
    return $p
}

function New-NvComposeStatusCase([string]$Name, $More) {
    # the board's status: no handle, and the report stubbed
    $in = [ordered]@{ act = 'status'; handle = ''; shortId = ''; pick = $null; fields = [ordered]@{}; report = "chatq 1 queued`n#4 Fix the build" }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return (New-NvComposeCase $Name $in)
}

function New-NvComposeAnswerCase([string]$Name, $Req, $Fields, $More) {
    # the board's answer to the question the pick's chat waits on: the request
    # the hook holds, whether it is alive, and what the chat has pending
    $raw = '[{"question":"Which colour?","header":"Colour","multiSelect":false,"options":[{"label":"Red","description":"warm"},{"label":"Blue","description":"cool"}]}]'
    $rid = 'abcdefgh23'
    $r = [ordered]@{ rid = $rid; session = 's-1'; until = (Get-NvComposeStamp 30); state = 'open'; questionsRaw = $raw; toolUseId = 'tu-1' }
    if ($Req) { foreach ($k in @($Req.Keys)) { $r[$k] = $Req[$k] } }
    $f = [ordered]@{ rid = $rid; qh = (Get-ChatqAskDigest $rid 's-1' $raw); a = @(, @(1)); o = @('') }
    if ($Fields) { foreach ($k in @($Fields.Keys)) { $f[$k] = $Fields[$k] } }
    $in = [ordered]@{ act = 'answer'; fields = $f; ask = $r; config = [ordered]@{ ask = [ordered]@{ on = $true } }; hookAlive = $true; pending = [ordered]@{ raw = $raw; toolUseId = 'tu-1' } }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return (New-NvComposeCase $Name $in)
}

function Get-NvComposeMs([string]$Clock) {
    return [DateTimeOffset]::Parse("2026-10-15T$($Clock):00Z", [cultureinfo]::InvariantCulture).ToUnixTimeMilliseconds()
}

function Get-NvComposeActJob([string]$State, [string]$End, $More) {
    # job #4, the one a board's job handle names; -End: when it ended, UTC
    $j = Get-NvComposeJob 4 $State
    $j['path'] = '%ROOT%/s-1.jsonl'
    if ($End) { $j['endedAt'] = "2026-10-15T$($End):00.0000000Z"; $j['startedAt'] = '2026-10-15T09:59:00.0000000Z' }
    if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
    return $j
}

function New-NvComposeJobCase([string]$Name, [string]$Act, $Job, $More, $Pick) {
    # a board's job button on -Job: the handle carries its mark as it is now,
    # -Pick over it, and the page's n is its #n
    $end = if ($Job.endedAt) { "$([DateTimeOffset]::Parse($Job.endedAt, [cultureinfo]::InvariantCulture).ToUnixTimeMilliseconds())" } else { '' }
    $p = [ordered]@{ kind = 'job'; jobId = $Job.id; seq = 4; mark = "1|$($Job.state)|$end"; at = (Get-NvComposeStamp -60); expires = (Get-NvComposeStamp 600) }
    if ($Pick) { foreach ($k in @($Pick.Keys)) { $p[$k] = $Pick[$k] } }
    $in = [ordered]@{ act = $Act; shortId = ''; pick = $p; fields = [ordered]@{ n = 4 }; jobs = @(, $Job) }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return (New-NvComposeCase $Name $in)
}

function New-NvComposeMarkCase([string]$Name, [string]$Act, $Row, $More) {
    # the board's seen and unseen: the running overlay's row of the pick's
    # chat (null: none), in a data/overlay.json written as the clock stands
    $r = [ordered]@{ kind = 'session'; key = 's:s-1'; sessionId = 's-1'; status = 'idle'; unread = $false }
    if ($Row) { foreach ($k in @($Row.Keys)) { $r[$k] = $Row[$k] } }
    $in = [ordered]@{ act = $Act; shortId = 's-1'; fields = [ordered]@{}; overlay = [ordered]@{ schema = 1; at = [long]1792065600000; rows = @($r) } }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return (New-NvComposeCase $Name $in)
}

function Hide-NvComposeVaries([string]$Text) {
    # the seconds counted against the real clock
    return ($Text -replace '(sent|after) -?\d+ s', '$1 # s')
}

function Invoke-NvCompose($In) {
    $dir = Enter-NvData 'compose-receive'
    $root = $dir.Replace('\', '/')
    $In = Read-NvJson ((ConvertTo-NvJson $In -Compress).Replace('%ROOT%', $root))
    $back = {
        param($s)
        if ($null -eq $s) { return $null }
        return ([string]$s).Replace($dir, '%ROOT%').Replace($root, '%ROOT%')
    }
    $null = New-Item -ItemType Directory -Path (Join-Path $dir 'work') -Force
    $write = {
        param($name, $text)
        $path = Join-Path $dir $name
        New-ChatqDir (Split-Path -Parent $path)
        [System.IO.File]::WriteAllText($path, $text, $script:NvUtf8)
    }
    & $write $In.chatFile ((@($In.chat) -join "`n") + "`n")
    foreach ($f in @($In.files)) { if ($f) { & $write $f.name ([string]$f.text) } }
    New-ChatqDir $script:ChatqQueueDir
    foreach ($m in @($In.marks)) {
        if (-not $m) { continue }
        New-ChatqDir $script:ChatqAutoDir
        [System.IO.File]::WriteAllText((Join-Path $script:ChatqAutoDir $m.name), [string]$m.text, $script:NvUtf8)
    }
    if ($In.index) { [System.IO.File]::WriteAllText($script:ChatIndexPath, ((@($In.index) -join "`r`n") + "`r`n"), $script:NvUtf8) }
    $wasHandled = $script:ChatqReplyHandled
    $wasSeen = $script:ChatqReplySeen
    $wasCache = $script:ChatqBoardCache
    $wasLimited = $script:ChatqPhoneLimitedAt
    $wasToast = $script:ChatqToastSeam
    $wasConfigDir = $env:CLAUDE_CONFIG_DIR
    $wasClaudeHome = $script:ChatClaudeHome
    $wasAlive = $script:ChatqAskAliveSeam
    $wasAskSent = $script:ChatqAskSent
    $new = [string]$In.act -ieq 'new'
    $jobAct = [string]$In.act -in 'now', 'skip', 'stop', 'retry', 'allow'
    try {
        # where a new chat's transcript will be
        if ($new) { $script:ChatClaudeHome = Join-Path $dir 'claude' }
        if ($In.configDir) { $env:CLAUDE_CONFIG_DIR = [string]$In.configDir }
        $script:ChatqReplyHandled = @{}
        $script:ChatqReplySeen = @{}
        $script:ChatqBoardCache = 'the board sent last'
        $script:ChatqPhoneLimitedAt = $null
        $toasts = New-Object System.Collections.Generic.List[object]
        $script:ChatqToastSeam = { param($t, $x) $toasts.Add([ordered]@{ title = $t; text = $x }) }.GetNewClosure()
        $sent = New-Object System.Collections.Generic.List[object]
        $down = New-Object System.Collections.Generic.List[object]
        # these shadow the tool's own for what is called from here
        function Send-ChatqAlert {
            param($Kind, $Say, $Priority, [switch]$Loud, $Job, [switch]$NoReply, [switch]$Quick)
            $about = $null
            if ($Job) { $about = [ordered]@{ seq = $Job.seq; state = [string]$Job.state; sessionId = $Job.sessionId; provider = $Job.provider; title = $Job.title; live = [bool](Get-ChatField $Job 'live') } }
            $sent.Add([ordered]@{ say = (Hide-NvComposeVaries $Say); noReply = [bool]$NoReply; about = $about })
            return $true
        }
        function Send-ChatqDown {
            param($Rc, $Did, $Body, [string]$Count)
            $b = [ordered]@{}
            foreach ($k in @($Body.Keys)) { if ($k -ne 'ts') { $b[$k] = $Body[$k] } }
            if ($b.Contains('say')) { $b['say'] = Hide-NvComposeVaries $b['say'] }
            $down.Add([ordered]@{ did = $Did; count = $Count; timed = [bool]$Body['ts']; body = $b })
            return [pscustomobject]@{ Ok = $true; Spent = $false }
        }
        function Get-ChatqAskTranscript { param($SessionId, $Cwd, $AskHome) return $null }
        if ($jobAct) {
            # a watcher is there, and none is ever started
            function Test-ChatqWatcherAlive { return $true }
            function Start-ChatqWatcherProcess { throw 'a watcher was started' }
        }
        function Get-ChatqPhoneStatusReport { return [string]$In.report }
        if ($In.ask) {
            function Get-ChatqPendingAsk {
                param($Transcript)
                if (-not $In.pending) { return $null }
                return [pscustomobject]@{ Questions = @(Get-ChatqAskQuestionsOf ([string]$In.pending.raw)); ToolUseId = [string]$In.pending.toolUseId }
            }
        }
        $script:ChatqAskSent = @{}
        $alive = [bool]$In.hookAlive
        $script:ChatqAskAliveSeam = { param($Req) $alive }.GetNewClosure()
        function Get-ChatqLiveSessions {
            param($ConfigDir, [switch]$RegistryOnly)
            return @($In.sessions | Where-Object { $_ } | ForEach-Object { [pscustomobject]@{ SessionId = $_.sessionId; Status = $_.status } })
        }

        $put = {
            param($path, $obj)
            New-ChatqDir (Split-Path -Parent $path)
            [System.IO.File]::WriteAllText($path, (ConvertTo-NvJson $obj), $script:NvUtf8)
        }
        $state = [ordered]@{ lastId = 'MsG0'; alerts = [ordered]@{}; seen = [ordered]@{}; picks = [ordered]@{}; compose = @() }
        if ($In.pick) {
            if ($In.lenOfChat) { $In.pick | Add-Member -NotePropertyName len -NotePropertyValue ([int64](Get-Item -LiteralPath (Join-Path $dir $In.chatFile)).Length) }
            $state.picks['abcdef'] = $In.pick
        }
        if ($In.seen) { $state.seen['n-1'] = (Get-NvComposeStamp -1) }
        $state.compose = @(foreach ($h in @($In.hour)) {
                if (-not $h) { continue }
                for ($i = 0; $i -lt [int]$h[2]; $i++) { [ordered]@{ at = (Get-NvComposeStamp (-[int]$h[0])); act = [string]$h[1] } }
            })
        if ($In.down) { $state['down'] = $In.down }
        & $put $script:ChatqReplyPath $state
        if ($In.overlay) { & $put (Join-Path $script:ChatqData 'overlay.json') $In.overlay }
        if ($In.config) { & $put $script:ChatqConfigPath $In.config }
        if ($In.ask) { & $put (Join-Path $script:ChatqAskDir "$($In.ask.rid).req.json") $In.ask }
        foreach ($j in @($In.jobs)) { if ($j) { & $put (Join-Path $script:ChatqQueueDir "$($j.id).json") $j } }
        if ($In.twin) { [System.IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir 'twin.md'), [string]$In.twin, $script:NvUtf8) }

        $payload = [ordered]@{ v = 3; act = [string]$In.act }
        if ($In.nonce) { $payload['nonce'] = [string]$In.nonce }
        if ($null -ne $In.tsAge) { $payload['ts'] = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - [int64]$In.tsAge * 1000 }
        $payload['h'] = $In.handle
        $payload['id'] = $In.shortId
        if ($In.fields) { foreach ($p in $In.fields.PSObject.Properties) { $payload[$p.Name] = $p.Value } }
        $checked = [pscustomobject]@{ Compose = [pscustomobject]@{ Ok = $true; Cid = [string]$In.cid; Payload = [pscustomobject]$payload; Stage = $null; Error = $null } }
        $rc = [pscustomobject]@{ Topic = 'nv-topic'; Hours = [double]$In.hours; MaxMode = $In.maxMode; NewMode = $In.newMode; Compose = [bool]$In.on; DownPerDay = [int]$In.downPerDay; Keep = $In.keep }

        $got = Receive-ChatqCompose $rc ([string]$In.id) 'sealed-as-posted' -Checked $checked
        $result = if ($got -is [string]) { $got } elseif ($got) { [ordered]@{ act = $got.Act; ok = [bool]$got.Ok } } else { $null }

        $saved = Read-NvJson ([System.IO.File]::ReadAllText($script:ChatqReplyPath))
        $names = @(if ($saved.seen) { $saved.seen.PSObject.Properties | ForEach-Object { $_.Name } })
        $count = $null
        if ($saved.down) { $count = [ordered]@{ day = [string]$saved.down.day; full = [int]$saved.down.full; other = [int]$saved.down.other } }
        $logPath = Join-Path $script:ChatqLogDir 'replies.log'
        $log = @(if (Test-Path -LiteralPath $logPath) {
                [System.IO.File]::ReadAllLines($logPath) | ForEach-Object {
                    Hide-NvComposeVaries ($_ -replace '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '')
                }
            })
        # the job the send made, if it made one
        $had = @($In.jobs | Where-Object { $_ } | ForEach-Object { "$($_.id).json" })
        $made = $null
        $job = $null
        foreach ($f in @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter *.json -File | Where-Object { $had -notcontains $_.Name })) {
            $j = Read-NvJson ([System.IO.File]::ReadAllText($f.FullName))
            $job = $j
            $made = [ordered]@{ seq = $j.seq; state = $j.state; kind = $j.kind; rule = $j.rule; mode = $j.mode; runModel = $j.runModel; title = $j.title; sessionId = $j.sessionId; provider = $j.provider
                home = (& $back $j.home); cwd = (& $back $j.cwd); behindAsk = $j.behindAsk; prompt = [string](Read-ChatqPrompt $j); files = [bool](Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir $j.id))
            }
        }
        # a new chat's session id is random: masked, and its title mark read
        $held = $null
        if ($new -and $made) {
            $sid = [string]$made.sessionId
            if ($sid -cnotmatch '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$') { throw "a new chat's session id is '$sid', no version 4 guid" }
            $made['sessionId'] = '<sid>'
            $made['titleHeld'] = [bool](Get-ChatField $job 'titleHeld')
            foreach ($s in $sent) { if ($s.about -and $s.about.sessionId -ceq $sid) { $s.about['sessionId'] = '<sid>' } }
            if (Test-Path -LiteralPath $script:ChatqHeldTitlesPath) {
                $marks = Read-NvJson ([System.IO.File]::ReadAllText($script:ChatqHeldTitlesPath, $script:NvUtf8))
                $held = @(foreach ($p in $marks.PSObject.Properties) { [ordered]@{ sid = $(if ($p.Name -ceq $sid) { '<sid>' } else { $p.Name }); title = $p.Value.title; at = $p.Value.at } })
            }
        }
        $answer = ([ordered]@{
                result = $result
                sent = $sent.ToArray()
                down = $down.ToArray()
                toasts = $toasts.ToArray()
                lastId = $saved.lastId
                seen = $names
                compose = @(@($saved.compose) | Where-Object { $_ } | ForEach-Object { [string]$_.act })
                hot = [bool]$saved.hotUntil
                budget = $count
                boardDropped = ($null -eq $script:ChatqBoardCache)
                log = $log
                made = $made
            })
        if ($new) { $answer['held'] = $held }
        # what a job button left: each job's file, the wake and cancel files
        if ($jobAct) {
            $answer['queue'] = @(foreach ($f in @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter *.json -File | Sort-Object Name)) {
                    $j = Read-NvJson ([System.IO.File]::ReadAllText($f.FullName))
                    $last = @($j.history) | Where-Object { $_ } | Select-Object -Last 1
                    [ordered]@{ seq = $j.seq; state = [string]$j.state; first = [bool](Get-ChatField $j 'first'); mode = (Get-ChatField $j 'mode')
                        retryAs = (Get-ChatField $j 'retryAs'); result = (Get-ChatField $j 'result'); why = $(if ($last) { [string]$last.why } else { $null })
                    }
                })
            $answer['wake'] = if (Test-Path -LiteralPath $script:ChatqWakePath) { ([System.IO.File]::ReadAllText($script:ChatqWakePath)).Trim() } else { $null }
            $answer['cancel'] = @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter *.cancel -File | ForEach-Object { $_.Name })
        }
        # what an answer left the hook, its request and what is looked at later
        if ([string]$In.act -ieq 'answer') {
            $ansPath = Join-Path $script:ChatqAskDir "$($In.ask.rid).ans.json"
            $ans = $null
            if (Test-Path -LiteralPath $ansPath) {
                $a = Read-NvJson ([System.IO.File]::ReadAllText($ansPath))
                if ([string]$a.at -cnotmatch '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{7}Z$') { throw "ans: at is '$($a.at)', no stamp" }
                $ans = [ordered]@{ v = $a.v; rid = [string]$a.rid; via = [string]$a.via; raw = [string]$a.raw }
            }
            $answer['ans'] = $ans
            $req = Read-NvJson ([System.IO.File]::ReadAllText((Join-Path $script:ChatqAskDir "$($In.ask.rid).req.json")))
            $answer['state'] = [string]$req.state
            $answer['askSent'] = @(foreach ($e in $script:ChatqAskSent.Values) { [ordered]@{ rid = [string]$e.Rid; sessionId = [string]$e.SessionId; title = [string]$e.Title; toolUseId = [string]$e.ToolUseId } })
        }
        # what a mark told the overlay, its stamp masked
        if ([string]$In.act -iin 'seen', 'unseen') {
            $cmdPath = Join-Path $script:ChatqData 'overlay-cmd'
            $cmd = if (Test-Path -LiteralPath $cmdPath) { [System.IO.File]::ReadAllText($cmdPath) } else { '' }
            $answer['cmd'] = $cmd -replace '(?m)^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{7}Z ', '<at> '
        }
        # the cut-offs marked: one the case put there and left is its own
        # text, byte for byte
        if ([string]$In.act -ieq 'continue') {
            $marks = [ordered]@{}
            foreach ($f in @(Get-ChildItem -LiteralPath $script:ChatqAutoDir -File -EA SilentlyContinue | Sort-Object Name)) {
                $text = [System.IO.File]::ReadAllText($f.FullName)
                if (@($In.marks | Where-Object { $_ -and $_.name -ceq $f.Name -and $_.text -ceq $text }).Count) { $marks[$f.Name] = $text; continue }
                $body = Read-NvJson $text
                if ([string]$body.at -cnotmatch '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{7}Z$') { throw "$($f.Name): at is '$($body.at)', no stamp" }
                $body.at = '<at>'
                $marks[$f.Name] = $body
            }
            $answer['marks'] = $marks
        }
        return $answer
    }
    finally {
        $script:ChatqReplyHandled = $wasHandled
        $script:ChatqReplySeen = $wasSeen
        $script:ChatqBoardCache = $wasCache
        $script:ChatqPhoneLimitedAt = $wasLimited
        $script:ChatqToastSeam = $wasToast
        $env:CLAUDE_CONFIG_DIR = $wasConfigDir
        $script:ChatClaudeHome = $wasClaudeHome
        $script:ChatqAskAliveSeam = $wasAlive
        $script:ChatqAskSent = $wasAskSent
        Exit-NvData
    }
}

Register-NvVector -Name 'compose-receive' -About ('Receive-ChatqCompose and Invoke-ChatqCompose (src/phone-board.ps1) for the board''s ' +
    'send, continue, new, status, answer, now, skip, stop, retry and allow, already opened, at 2026-10-15T12:00:00Z in Korea Standard Time: on (reply.compose), keep (the relay''s), downPerDay, ' +
    'maxMode, newMode (new cases), the act, handle and short id the page names, nonce, tsAge (seconds since sealed, taken off the real clock), pick ' +
    '(the handle''s record in data/replies.json; null: none), the payload''s other fields, hour (compose acts already counted: ' +
    '[minutes ago, act, how many]), down (the day''s count), seen (its nonce is in the file), jobs, chat (the transcript''s ' +
    'lines, written as chatFile; %ROOT% is the data folder), marks (files put in data/auto first), files (others beside it), index, sessions (what runs), twin (the queued job''s prompt), configDir (CLAUDE_CONFIG_DIR), ' +
    'lenOfChat (the pick''s len is the written transcript''s), report (what a status says, stubbed), ask (the request ' +
    'the hook holds), config, hookAlive and pending (an answer''s) and handed (chatqd leaves it to the reply step). The answer: ' +
    'result, the pushes, the down topic''s messages without ts, the toasts, the saved state, whether the board kept for a resend ' +
    'was dropped, replies.log without stamps, the job made and for a new chat the marks of data/held-titles.json (held). A new chat''s ' +
    'session id is <sid>. The seconds since sealed are #. For a continue, marks is data/auto after it: name to body, at checked ' +
    'as a stamp and written <at> (one the case put there and left is its text). For an answer, ans is the file left for ' +
    'the hook without its at (null: none), state the request''s after it and askSent what is looked at later. For a job button, queue is each job file after it, wake the text of data/wake and cancel the cancel files. Rust: replystate, phonejob, ' +
    'chatq-send') -Cases {
    # --- an accepted send ------------------------------------------------------
    New-NvComposeCase 'send'
    New-NvComposeCase 'send in another case' ([ordered]@{ act = 'Send' })
    New-NvComposeCase 'send naming more than its text' ([ordered]@{ fields = [ordered]@{ text = 'now run the tests'; mode = 'bypassPermissions'; model = 'opus'; cwd = 'C:/Windows'
                path = 'C:/Windows/x.jsonl'; sessionId = 's-2'; home = 'C:/Windows'; files = @(, [ordered]@{ name = 'a.txt'; data = 'aGk=' })
            }
        })
    New-NvComposeCase 'send under a cap' ([ordered]@{ maxMode = 'acceptEdits'; chat = (Get-NvComposeChat 's-1' 'bypassPermissions') })
    New-NvComposeCase 'send of a long session id by its first 8' ([ordered]@{ shortId = 'abcdef12'; chatFile = 'abcdef12-3456.jsonl'; chat = (Get-NvComposeChat 'abcdef12-3456')
            pick = (Get-NvComposePick ([ordered]@{ sessionId = 'abcdef12-3456'; path = '%ROOT%/abcdef12-3456.jsonl' }))
        })
    # the phone's report of sends ntfy.sh refused
    foreach ($rl in 3, 5000, 0, 'abc') {
        New-NvComposeCase "send reporting rl $rl" ([ordered]@{ fields = [ordered]@{ text = 'now run the tests'; rl = $rl } })
    }
    # --- the day's down messages -----------------------------------------------
    New-NvComposeCase 'send, the day''s down messages used' ([ordered]@{ down = [ordered]@{ day = '2026-10-15'; full = 150; other = 50 } })
    New-NvComposeCase 'send, the day''s last down message' ([ordered]@{ down = [ordered]@{ day = '2026-10-15'; full = 150; other = 49 } })
    New-NvComposeCase 'send, another day''s count' ([ordered]@{ down = [ordered]@{ day = '2026-10-14'; full = 150; other = 50 } })
    New-NvComposeCase 'send by a relay, the day used' ([ordered]@{ keep = 'https://relay.example'; down = [ordered]@{ day = '2026-10-15'; full = 150; other = 50 } })
    # --- what it goes after, or waits on ---------------------------------------
    $idle = @(, [ordered]@{ sessionId = 's-1'; status = 'idle' })
    $waits = @(, [ordered]@{ sessionId = 's-1'; status = 'waiting' })
    $asked = @((Get-NvComposeLine '10:00' 'user' 'start the build' 'default'), (Get-NvComposeLine '10:29' 'assistant' @(, [ordered]@{ type = 'tool_use'; id = 'tu-9'; name = 'AskUserQuestion'; input = [ordered]@{ questions = @() } })))
    New-NvComposeCase 'send to a chat open and idle' ([ordered]@{ sessions = $idle })
    New-NvComposeCase 'send to a chat on a permission prompt' ([ordered]@{ sessions = $waits })
    New-NvComposeCase 'send to a chat waiting on a question' ([ordered]@{ sessions = $waits; chat = $asked })
    New-NvComposeCase 'send behind a job running' ([ordered]@{ jobs = @(, (Get-NvComposeJob 4 'running')) })
    New-NvComposeCase 'send beside a job that needs input' ([ordered]@{ jobs = @(, (Get-NvComposeJob 4 'needs-input')) })
    New-NvComposeCase 'send behind one running, another needing input' ([ordered]@{ jobs = @((Get-NvComposeJob 4 'running'), (Get-NvComposeJob 6 'needs-input')) })
    New-NvComposeCase 'send to a chat on a prompt, a job needing input' ([ordered]@{ sessions = $waits; jobs = @((Get-NvComposeJob 4 'needs-input'), (Get-NvComposeJob 6 'running')) })
    New-NvComposeCase 'send behind a job queued' ([ordered]@{ jobs = @(, (Get-NvComposeJob 4 'queued')) })
    # --- the job's home: the pick's, the default one as null, else the environment's
    New-NvComposeCase 'send keeps the pick''s config dir' ([ordered]@{ configDir = 'C:/cfg/env'; pick = (Get-NvComposePick ([ordered]@{ home = 'C:/cfg/pick' })) })
    New-NvComposeCase 'send with the pick saying the default config dir' ([ordered]@{ configDir = 'C:/cfg/env' })
    $bare = Get-NvComposePick
    $bare.Remove('home')
    New-NvComposeCase 'send with no config dir on the pick' ([ordered]@{ configDir = 'C:/cfg/env'; pick = $bare })
    New-NvComposeCase 'send where the line was there when the board showed it' ([ordered]@{ lenOfChat = $true
            chat = @((Get-NvComposeLine '10:00' 'user' 'start the build' 'default'), (Get-NvComposeLine '11:30' 'user' 'typed at the PC' 'default'))
        })
    # --- the other providers, rows once indexed --------------------------------
    $sid = '0a1b2c3d-0000-4000-8000-000000000009'
    $head = '"Provider","Path","Size","Mtime","Id","Title","Titled","Group","Hidden","When","First","Last","Cwd","NoCwd"'
    $file = "rollout-2026-10-15T09-00-00-$sid.jsonl"
    $codex = @(
        ('{"timestamp":"2026-10-15T09:00:00.000Z","type":"session_meta","payload":{"id":"' + $sid + '","cwd":"%ROOT%/work","originator":"codex_cli_rs"}}')
        '{"timestamp":"2026-10-15T09:00:01.000Z","type":"turn_context","payload":{"cwd":"%ROOT%/work","sandbox_policy":{"type":"danger-full-access"}}}'
        '{"timestamp":"2026-10-15T09:00:02.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"start the build"}]}}'
    )
    # each with its own files where chatq reads the folder and the mode from
    $copilot = @(
        ('{"type":"session.start","timestamp":"2026-10-15T09:00:00.000Z","data":{"sessionId":"' + $sid + '"}}')
        '{"type":"user.message","timestamp":"2026-10-15T09:00:02.000Z","data":{"content":"start the build"}}'
    )
    $agy = @(, '{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-10-15T09:00:02Z","content":"<USER_REQUEST>\nstart the build\n</USER_REQUEST>"}')
    $rows = @(
        @{ p = 'codex'; file = $file; chat = $codex; files = $null }
        @{ p = 'copilotcli'; file = "$sid/events.jsonl"; chat = $copilot
            files = @(, [ordered]@{ name = "$sid/workspace.yaml"; text = "cwd: %ROOT%/work`nname: start the build`n" }) }
        @{ p = 'antigravity'; file = "agy/brain/$sid/.system_generated/logs/transcript.jsonl"; chat = $agy
            files = @(, [ordered]@{ name = 'agy/cache/last_conversations.json'; text = ('{"%ROOT%/work":"' + $sid + '"}') }) }
    )
    foreach ($r in $rows) {
        $path = "%ROOT%/$($r.file)"
        $more = [ordered]@{ maxMode = 'acceptEdits'; shortId = '0a1b2c3d'; chatFile = $r.file; chat = $r.chat
            index = @($head, ('"' + $r.p + '","' + $path + '","1","1","' + $sid + '","start the build","first message","work","False","2026-10-15T09:00:02.0000000+00:00","","","%ROOT%/work","False"'))
            pick = (Get-NvComposePick ([ordered]@{ sessionId = $sid; provider = $r.p; path = $path }))
        }
        if ($r.files) { $more['files'] = $r.files }
        New-NvComposeCase "send to a $($r.p) chat, capped" $more
    }
    # --- the hour's count, by class --------------------------------------------
    New-NvComposeCase 'send, 19 changes this hour beside push acts' ([ordered]@{ hour = @(@(10, 'send', 10), @(10, 'Continue', 9), @(5, 'push', 25)) })
    New-NvComposeCase 'send, 20 changes over an hour ago' ([ordered]@{ hour = @(, @(61, 'send', 20)) })
    # --- handed to the reply step, which refuses in its own words --------------
    New-NvComposeCase 'send, 20 changes this hour' ([ordered]@{ handed = $true; hour = @(@(10, 'send', 19), @(20, 'STOP', 1)) })
    New-NvComposeCase 'send, the chat moved on' ([ordered]@{ handed = $true; chat = @((Get-NvComposeLine '10:00' 'user' 'start the build' 'default'), (Get-NvComposeLine '11:30' 'user' 'typed at the PC' 'default')) })
    New-NvComposeCase 'send, the chat gone' ([ordered]@{ handed = $true; pick = (Get-NvComposePick ([ordered]@{ sessionId = 's-9'; path = '%ROOT%/s-9.jsonl' })); shortId = 's-9' })
    $twin = Get-NvComposeJob 4 'queued'
    $twin['promptFile'] = 'twin.md'
    New-NvComposeCase 'send of words queued already' ([ordered]@{ handed = $true; jobs = @(, $twin); twin = 'now run the tests' })
    New-NvComposeCase 'send of no words' ([ordered]@{ handed = $true; fields = [ordered]@{ text = '  ' } })
    New-NvComposeCase 'send of a number' ([ordered]@{ handed = $true; fields = [ordered]@{ text = 5 } })
    New-NvComposeCase 'send seen before' ([ordered]@{ handed = $true; seen = $true })
    New-NvComposeCase 'send with no nonce' ([ordered]@{ handed = $true; nonce = '' })
    New-NvComposeCase 'send with compose off' ([ordered]@{ handed = $true; on = $false })
    New-NvComposeCase 'send sealed over an hour ago' ([ordered]@{ handed = $true; tsAge = 3700 })
    New-NvComposeCase 'send sealed too far ahead' ([ordered]@{ handed = $true; tsAge = -3700 })
    New-NvComposeCase 'send with no time in it' ([ordered]@{ handed = $true; tsAge = $null })
    New-NvComposeCase 'send by a handle unknown' ([ordered]@{ handed = $true; handle = 'zzzzzz' })
    New-NvComposeCase 'send by a handle in capitals' ([ordered]@{ handed = $true; handle = 'ABCDEF' })
    New-NvComposeCase 'send by an expired handle' ([ordered]@{ handed = $true; pick = (Get-NvComposePick ([ordered]@{ expires = (Get-NvComposeStamp -1) })) })
    New-NvComposeCase 'send by a job''s handle' ([ordered]@{ handed = $true; pick = (Get-NvComposePick ([ordered]@{ kind = 'job' })) })
    New-NvComposeCase 'send naming another chat' ([ordered]@{ handed = $true; shortId = 's-2' })
    New-NvComposeCase 'send naming the chat in another case' ([ordered]@{ handed = $true; shortId = 'S-1' })
    New-NvComposeCase 'send beside 5 new chats this hour' ([ordered]@{ hour = @(, @(10, 'new', 5)) })
    # --- continue at the reset -------------------------------------------------
    New-NvComposeContinueCase 'continue, cut off by the limit'
    New-NvComposeContinueCase 'continue in another case' ([ordered]@{ act = 'Continue' })
    New-NvComposeContinueCase 'continue, overloaded' ([ordered]@{ chat = (Get-NvComposeCut '"isApiErrorMessage":true,"apiErrorStatus":529' -Text 'oops') })
    New-NvComposeContinueCase 'continue, the cut-off with no uuid' ([ordered]@{ chat = (Get-NvComposeCut -Uuid '') })
    New-NvComposeContinueCase 'continue, a uuid that makes no file name' ([ordered]@{ chat = (Get-NvComposeCut -Uuid 'u:1') })
    New-NvComposeContinueCase 'continue, the last turn no cut-off' ([ordered]@{ chat = (Get-NvComposeChat) })
    New-NvComposeContinueCase 'continue, the cut-off marked already' ([ordered]@{ marks = @(, [ordered]@{ name = 's-1_lim-1.json'; text = '{"answer":"leave","source":"pc"}' }) })
    New-NvComposeContinueCase 'continue under a cap' ([ordered]@{ maxMode = 'acceptEdits'; chat = (Get-NvComposeCut -Mode 'bypassPermissions') })
    New-NvComposeContinueCase 'continue with a wrong short id' ([ordered]@{ shortId = 's-9' })
    New-NvComposeContinueCase 'continue naming more than its handle' ([ordered]@{ fields = [ordered]@{ text = 'now run the tests'; mode = 'bypassPermissions'; cwd = 'C:/Windows'; sessionId = 's-2'; home = 'C:/Windows' } })
    New-NvComposeContinueCase 'continue keeps the pick''s config dir' ([ordered]@{ configDir = 'C:/cfg/env'; pick = (Get-NvComposePick ([ordered]@{ home = 'C:/cfg/pick' })) })
    New-NvComposeContinueCase 'continue with the pick saying the default config dir' ([ordered]@{ configDir = 'C:/cfg/env' })
    New-NvComposeContinueCase 'continue with no config dir on the pick' ([ordered]@{ configDir = 'C:/cfg/env'; pick = $bare })
    New-NvComposeContinueCase 'continue beside a job done and one needing input' ([ordered]@{ jobs = @((Get-NvComposeJob 4 'done'), (Get-NvComposeJob 6 'needs-input')) })
    $other = Get-NvComposeJob 4 'queued'
    $other['sessionId'] = 's-2'
    New-NvComposeContinueCase 'continue beside another chat''s queued job' ([ordered]@{ jobs = @(, $other) })
    New-NvComposeContinueCase 'continue of a chat on a prompt at the PC' ([ordered]@{ sessions = $waits })
    New-NvComposeContinueCase 'continue reporting rl 3' ([ordered]@{ fields = [ordered]@{ rl = 3 } })
    New-NvComposeContinueCase 'continue, the day''s down messages used' ([ordered]@{ down = [ordered]@{ day = '2026-10-15'; full = 150; other = 50 } })
    New-NvComposeContinueCase 'continue by a relay, the day used' ([ordered]@{ keep = 'https://relay.example'; down = [ordered]@{ day = '2026-10-15'; full = 150; other = 50 } })
    New-NvComposeContinueCase 'continue, 19 changes this hour' ([ordered]@{ hour = @(@(10, 'send', 10), @(10, 'continue', 9)) })
    foreach ($r in $rows) {
        $path = "%ROOT%/$($r.file)"
        $more = [ordered]@{ maxMode = 'acceptEdits'; chatFile = $r.file; chat = $r.chat
            index = @($head, ('"' + $r.p + '","' + $path + '","1","1","' + $sid + '","start the build","first message","work","False","2026-10-15T09:00:02.0000000+00:00","","","%ROOT%/work","False"'))
            pick = (Get-NvComposePick ([ordered]@{ sessionId = $sid; provider = $r.p; path = $path }))
        }
        if ($r.files) { $more['files'] = $r.files }
        New-NvComposeContinueCase "continue to a $($r.p) chat, capped" $more
    }
    # --- a continue handed to the reply step -----------------------------------
    New-NvComposeContinueCase 'continue, a job of the chat queued' ([ordered]@{ handed = $true; jobs = @(, (Get-NvComposeJob 4 'queued')) })
    New-NvComposeContinueCase 'continue, a job of the chat running' ([ordered]@{ handed = $true; jobs = @(, (Get-NvComposeJob 4 'running')) })
    $auto = Get-NvComposeJob 4 'queued'
    $auto['rule'] = 'auto'
    $auto['kind'] = 'continue'
    New-NvComposeContinueCase 'continue, an automatic one queued' ([ordered]@{ handed = $true; jobs = @(, $auto) })
    $theirs = Get-NvComposeJob 4 'queued'
    $theirs['provider'] = 'codex'
    New-NvComposeContinueCase 'continue, the id queued under another provider' ([ordered]@{ handed = $true; jobs = @(, $theirs) })
    New-NvComposeContinueCase 'continue, the chat moved on' ([ordered]@{ handed = $true; chat = @((Get-NvComposeCut) + (Get-NvComposeLine '11:30' 'user' 'typed at the PC' 'default')) })
    New-NvComposeContinueCase 'continue, the chat gone' ([ordered]@{ handed = $true; pick = (Get-NvComposePick ([ordered]@{ sessionId = 's-9'; path = '%ROOT%/s-9.jsonl' })) })
    New-NvComposeContinueCase 'continue, 20 changes this hour' ([ordered]@{ handed = $true; hour = @(@(10, 'continue', 19), @(20, 'send', 1)) })
    New-NvComposeContinueCase 'continue sealed over an hour ago' ([ordered]@{ handed = $true; tsAge = 3700 })
    New-NvComposeContinueCase 'continue with no time in it' ([ordered]@{ handed = $true; tsAge = $null })
    New-NvComposeContinueCase 'continue with compose off' ([ordered]@{ handed = $true; on = $false })
    New-NvComposeContinueCase 'continue with no nonce' ([ordered]@{ handed = $true; nonce = '' })
    New-NvComposeContinueCase 'continue seen before' ([ordered]@{ handed = $true; seen = $true })
    New-NvComposeContinueCase 'continue by a handle unknown' ([ordered]@{ handed = $true; handle = 'zzzzzz' })
    New-NvComposeContinueCase 'continue by a handle in capitals' ([ordered]@{ handed = $true; handle = 'ABCDEF' })
    New-NvComposeContinueCase 'continue by an expired handle' ([ordered]@{ handed = $true; pick = (Get-NvComposePick ([ordered]@{ expires = (Get-NvComposeStamp -1) })) })
    New-NvComposeContinueCase 'continue by a job''s handle' ([ordered]@{ handed = $true; pick = (Get-NvComposePick ([ordered]@{ kind = 'job' })) })
    New-NvComposeContinueCase 'continue by a folder''s handle' ([ordered]@{ handed = $true; pick = (Get-NvComposeFolder) })
    # --- a new chat ------------------------------------------------------------
    $words = 'start the next one'
    New-NvComposeNewCase 'new'
    New-NvComposeNewCase 'new in another case' ([ordered]@{ act = 'New' })
    New-NvComposeNewCase 'new with no name' -Fields ([ordered]@{ text = $words })
    New-NvComposeNewCase 'new with an empty name' -Fields ([ordered]@{ text = $words; name = '' })
    # the soft hyphen is a format character to pwsh 7 and not to 5.1, an astral
    # one (a flag's tag) is two surrogates to both
    $odd = "`tA" + [char]0x200B + "B`r`n" + [char]0x85 + 'C' + [char]0xAD + 'D' + [char]::ConvertFromUtf32(0xE0041) + ' '
    New-NvComposeNewCase 'new named with control and format characters' -Fields ([ordered]@{ text = $words; name = $odd })
    New-NvComposeNewCase 'new named with nothing but controls' -Fields ([ordered]@{ text = $words; name = " `t`r`n" + [char]0x200B })
    New-NvComposeNewCase 'new with a long name' -Fields ([ordered]@{ text = $words; name = ('n' * 75) })
    New-NvComposeNewCase 'new with a name cut before an emoji' -Fields ([ordered]@{ text = $words; name = ('n' * 59) + [char]::ConvertFromUtf32(0x1F600) })
    New-NvComposeNewCase 'new with a name cut at a space' -Fields ([ordered]@{ text = $words; name = ('n' * 59) + ' more' })
    New-NvComposeNewCase 'new with links in its name and text' -Fields ([ordered]@{ text = 'see [a](C:/x.txt)'; name = '[b](c)' })
    New-NvComposeNewCase 'new naming more than the page sends' -Fields ([ordered]@{ text = $words; name = 'Night run'; cwd = 'C:/Windows'; mode = 'bypassPermissions'; model = 'opus'; home = 'C:/Windows'; sessionId = 's-2' })
    New-NvComposeNewCase 'new in reply.newMode' ([ordered]@{ newMode = 'acceptEdits' })
    New-NvComposeNewCase 'new above maxMode' ([ordered]@{ newMode = 'bypassPermissions'; maxMode = 'acceptEdits' })
    New-NvComposeNewCase 'new below maxMode' ([ordered]@{ newMode = 'plan'; maxMode = 'default' })
    New-NvComposeNewCase 'new with no newMode under plan' ([ordered]@{ maxMode = 'plan' })
    New-NvComposeNewCase 'new in the default config dir' ([ordered]@{ configDir = 'C:/cfg/env' })
    New-NvComposeNewCase 'new, the day''s down messages used' ([ordered]@{ down = [ordered]@{ day = '2026-10-15'; full = 150; other = 50 } })
    New-NvComposeNewCase 'new reporting rl 3' -Fields ([ordered]@{ text = $words; name = 'Night run'; rl = 3 })
    New-NvComposeNewCase 'new, the 5th this hour' ([ordered]@{ hour = @(, @(10, 'new', 4)) })
    New-NvComposeNewCase 'new, 5 new chats over an hour ago' ([ordered]@{ hour = @(, @(61, 'new', 5)) })
    New-NvComposeNewCase 'new, the 6th this hour' ([ordered]@{ handed = $true; hour = @(, @(10, 'new', 5)) })
    New-NvComposeNewCase 'new, the 6th this hour, counted in any case' ([ordered]@{ handed = $true; hour = @(, @(10, 'NEW', 5)) })
    New-NvComposeNewCase 'new, 20 changes this hour' ([ordered]@{ handed = $true; hour = @(, @(10, 'send', 20)) })
    New-NvComposeNewCase 'new in a folder gone' ([ordered]@{ handed = $true; pick = (Get-NvComposeFolder ([ordered]@{ cwd = '%ROOT%/nope' })) })
    New-NvComposeNewCase 'new in what is a file' ([ordered]@{ handed = $true; pick = (Get-NvComposeFolder ([ordered]@{ cwd = '%ROOT%/s-1.jsonl' })) })
    New-NvComposeNewCase 'new by an expired handle' ([ordered]@{ handed = $true; pick = (Get-NvComposeFolder ([ordered]@{ expires = (Get-NvComposeStamp -1) })) })
    New-NvComposeNewCase 'new by a chat''s handle' ([ordered]@{ handed = $true; pick = (Get-NvComposePick) })
    New-NvComposeNewCase 'new by a handle unknown' ([ordered]@{ handed = $true; handle = 'zzzzzz' })
    New-NvComposeNewCase 'new of no words' ([ordered]@{ handed = $true }) -Fields ([ordered]@{ text = '  '; name = 'Night run' })
    New-NvComposeNewCase 'new of a number' ([ordered]@{ handed = $true }) -Fields ([ordered]@{ text = 5 })
    New-NvComposeNewCase 'new named by a number' ([ordered]@{ handed = $true }) -Fields ([ordered]@{ text = $words; name = 7 })
    New-NvComposeNewCase 'new sealed over an hour ago' ([ordered]@{ handed = $true; tsAge = 3700 })
    New-NvComposeNewCase 'new with compose off' ([ordered]@{ handed = $true; on = $false })
    # --- status ----------------------------------------------------------------
    $used = [ordered]@{ day = '2026-10-15'; full = 150; other = 50 }
    New-NvComposeStatusCase 'status'
    New-NvComposeStatusCase 'status in capitals' ([ordered]@{ act = 'STATUS' })
    New-NvComposeStatusCase 'status with compose off' ([ordered]@{ on = $false })
    New-NvComposeStatusCase 'status reporting rl 3' ([ordered]@{ fields = [ordered]@{ rl = 3 } })
    New-NvComposeStatusCase 'status, the day''s down messages used' ([ordered]@{ down = $used })
    New-NvComposeStatusCase 'status by a relay, the day used' ([ordered]@{ keep = 'https://relay.example'; down = $used })
    New-NvComposeStatusCase 'status sealed just under 10 minutes ago' ([ordered]@{ tsAge = 590 })
    New-NvComposeStatusCase 'status, the 30th look this hour' ([ordered]@{ hour = @(@(10, 'status', 20), @(10, 'list', 9)) })
    New-NvComposeStatusCase 'status sealed over 10 minutes ago' ([ordered]@{ handed = $true; tsAge = 610 })
    New-NvComposeStatusCase 'status, 30 looks this hour' ([ordered]@{ handed = $true; hour = @(@(10, 'status', 20), @(10, 'LIST', 10)) })
    New-NvComposeStatusCase 'status seen before' ([ordered]@{ handed = $true; seen = $true })
    New-NvComposeStatusCase 'status with no nonce' ([ordered]@{ handed = $true; nonce = '' })
    # --- answer ----------------------------------------------------------------
    New-NvComposeAnswerCase 'answer'
    New-NvComposeAnswerCase 'answer in another case' $null $null ([ordered]@{ act = 'Answer' })
    New-NvComposeAnswerCase 'answer, the day''s down messages used' $null $null ([ordered]@{ down = $used })
    New-NvComposeAnswerCase 'answer switched off' $null $null ([ordered]@{ config = [ordered]@{ ask = [ordered]@{ on = $false } } })
    New-NvComposeAnswerCase 'answer to a gone request' ([ordered]@{ state = 'gone' })
    New-NvComposeAnswerCase 'answer with no request' $null ([ordered]@{ rid = 'zzzzzzzz22' })
    New-NvComposeAnswerCase 'answer already answered' ([ordered]@{ state = 'answered'; answeredAt = (Get-NvComposeStamp -3) })
    New-NvComposeAnswerCase 'answer to a changed question' $null ([ordered]@{ qh = 'nope' })
    New-NvComposeAnswerCase 'answer with the hook dead' $null $null ([ordered]@{ hookAlive = $false })
    New-NvComposeAnswerCase 'answer sealed just under an hour ago' $null $null ([ordered]@{ tsAge = 3590 })
    New-NvComposeAnswerCase 'answer sealed over an hour ago' $null $null ([ordered]@{ handed = $true; tsAge = 3610 })
    New-NvComposeAnswerCase 'answer, 20 changes this hour' $null $null ([ordered]@{ handed = $true; hour = @(, @(10, 'send', 20)) })
    New-NvComposeAnswerCase 'answer naming another chat' $null $null ([ordered]@{ handed = $true; shortId = 's-2' })
    New-NvComposeAnswerCase 'answer by an expired handle' $null $null ([ordered]@{ handed = $true; pick = (Get-NvComposePick ([ordered]@{ expires = (Get-NvComposeStamp -1) })) })
    New-NvComposeAnswerCase 'answer by a job''s handle' $null $null ([ordered]@{ handed = $true; pick = (Get-NvComposePick ([ordered]@{ kind = 'job' })) })
    New-NvComposeAnswerCase 'answer with compose off' $null $null ([ordered]@{ handed = $true; on = $false })
    # --- the job buttons -------------------------------------------------------
    $queued = Get-NvComposeActJob 'queued'
    $running = Get-NvComposeActJob 'running'
    $failed = Get-NvComposeActJob 'failed' '10:30' ([ordered]@{ promptFile = 'twin.md' })
    $needs = Get-NvComposeActJob 'needs-input' '10:30'
    $done = Get-NvComposeActJob 'done' '10:30'
    $words = [ordered]@{ twin = 'fix it' }
    $later = [ordered]@{ chat = @((Get-NvComposeLine '10:00' 'user' 'start the build' 'default'), (Get-NvComposeLine '11:30' 'user' 'typed at the PC' 'default')) }
    New-NvComposeJobCase 'now' 'now' $queued
    New-NvComposeJobCase 'now in capitals' 'NOW' $queued
    New-NvComposeJobCase 'now on a job that failed' 'now' $failed $words
    New-NvComposeJobCase 'now on a job the watcher started' 'now' $running $null ([ordered]@{ mark = '1|queued|' })
    New-NvComposeJobCase 'now, the chat typed into' 'now' $queued $later
    New-NvComposeJobCase 'now reporting rl 3' 'now' $queued ([ordered]@{ fields = [ordered]@{ n = 4; rl = 3 } })
    New-NvComposeJobCase 'skip' 'skip' $queued
    New-NvComposeJobCase 'skip of a job that failed' 'Skip' $failed $words
    New-NvComposeJobCase 'skip of a job that needs input' 'skip' $needs
    New-NvComposeJobCase 'skip of one auto-continue queued' 'skip' (Get-NvComposeActJob 'queued' $null ([ordered]@{ rule = 'auto'; auto = [ordered]@{ resetsAt = 1792069200 }; kind = 'continue' }))
    New-NvComposeJobCase 'skip of a running job' 'skip' $running
    New-NvComposeJobCase 'skip of a job done' 'skip' $done
    New-NvComposeJobCase 'skip, the chat typed into' 'skip' $queued $later
    New-NvComposeJobCase 'skip, the day''s down messages used' 'skip' $queued ([ordered]@{ down = $used })
    New-NvComposeJobCase 'skip by a relay, the day used' 'skip' $queued ([ordered]@{ keep = 'https://relay.example'; down = $used })
    New-NvComposeJobCase 'skip, the job gone' 'skip' $queued ([ordered]@{ jobs = @() })
    New-NvComposeJobCase 'skip, another job under its id' 'skip' (Get-NvComposeActJob 'queued' $null ([ordered]@{ seq = 5 }))
    New-NvComposeJobCase 'skip, the job ended since' 'skip' $done $null ([ordered]@{ mark = '1|queued|' })
    New-NvComposeJobCase 'skip, the job run again since' 'skip' $failed $words ([ordered]@{ mark = "1|failed|$(Get-NvComposeMs '10:20')" })
    New-NvComposeJobCase 'stop' 'stop' $running
    New-NvComposeJobCase 'stop of a queued job' 'stop' $queued
    New-NvComposeJobCase 'stop, the job ended since' 'Stop' $done $null ([ordered]@{ mark = '1|running|' })
    New-NvComposeJobCase 'stop, the job gone' 'stop' $running ([ordered]@{ jobs = @() })
    New-NvComposeJobCase 'retry' 'retry' $failed $words
    New-NvComposeJobCase 'retry, the prompt had gone in' 'Retry' $failed ([ordered]@{ twin = 'start the build' })
    New-NvComposeJobCase 'retry of a job that needs input' 'retry' $needs
    New-NvComposeJobCase 'retry of a queued job' 'retry' $queued
    New-NvComposeJobCase 'retry above the cap' 'retry' (Get-NvComposeActJob 'needs-input' '10:30' ([ordered]@{ mode = 'bypassPermissions' })) ([ordered]@{ maxMode = 'acceptEdits' })
    New-NvComposeJobCase 'retry, the mode it was queued in above the cap' 'retry' (Get-NvComposeActJob 'needs-input' '10:30' ([ordered]@{ modeAtQueue = 'bypassPermissions' })) ([ordered]@{ maxMode = 'plan' })
    $wide = Get-NvComposeActJob 'needs-input' '10:30' ([ordered]@{ provider = 'codex'; sandbox = 'danger-full-access' })
    New-NvComposeJobCase 'retry, a codex sandbox above the cap' 'retry' $wide ([ordered]@{ maxMode = 'acceptEdits' })
    New-NvComposeJobCase 'retry, a codex sandbox under keep' 'retry' $wide
    New-NvComposeJobCase 'retry, copilot above the cap' 'retry' (Get-NvComposeActJob 'needs-input' '10:30' ([ordered]@{ provider = 'copilotcli'; mode = 'bypassPermissions' })) ([ordered]@{ maxMode = 'acceptEdits' })
    New-NvComposeJobCase 'retry, the chat typed into' 'retry' $failed ([ordered]@{ twin = 'fix it'; chat = $later.chat })
    New-NvComposeJobCase 'retry, typed before the board was drawn' 'retry' $failed ([ordered]@{ twin = 'fix it'; chat = $later.chat }) ([ordered]@{ at = '2026-10-15T11:45:00.0000000Z' })
    New-NvComposeJobCase 'retry, a job with no transcript named' 'retry' (Get-NvComposeActJob 'failed' '10:30' ([ordered]@{ promptFile = 'twin.md'; path = '%ROOT%/gone.jsonl' })) ([ordered]@{ twin = 'fix it'; chat = $later.chat })
    New-NvComposeJobCase 'retry, answered at the PC' 'retry' $needs ([ordered]@{ chat = @((Get-NvComposeLine '10:00' 'user' 'start the build' 'default'), (Get-NvComposeLine '10:45' 'user' 'answered here' 'default')) })
    New-NvComposeJobCase 'skip, answered at the PC' 'skip' $needs ([ordered]@{ chat = @((Get-NvComposeLine '10:00' 'user' 'start the build' 'default'), (Get-NvComposeLine '10:45' 'user' 'answered here' 'default')) })
    New-NvComposeJobCase 'allow' 'allow' $needs
    New-NvComposeJobCase 'allow above the cap' 'Allow' $needs ([ordered]@{ maxMode = 'plan' })
    New-NvComposeJobCase 'allow of a job in bypass' 'allow' (Get-NvComposeActJob 'needs-input' '10:30' ([ordered]@{ mode = 'bypassPermissions' }))
    New-NvComposeJobCase 'allow of a job in bypass, capped' 'allow' (Get-NvComposeActJob 'needs-input' '10:30' ([ordered]@{ mode = 'bypassPermissions' })) ([ordered]@{ maxMode = 'acceptEdits' })
    New-NvComposeJobCase 'allow of a job that failed' 'allow' $failed $words
    New-NvComposeJobCase 'allow of a codex job' 'allow' $wide
    # the handle's #n and the page's n, as the reply step casts them
    New-NvComposeJobCase 'skip naming another n' 'skip' $queued ([ordered]@{ handed = $true; fields = [ordered]@{ n = 5 } })
    New-NvComposeJobCase 'skip naming a fraction' 'skip' $queued ([ordered]@{ handed = $true; fields = [ordered]@{ n = 4.4 } })
    New-NvComposeJobCase 'skip naming its n as text' 'skip' $queued ([ordered]@{ handed = $true; fields = [ordered]@{ n = '4' } })
    New-NvComposeJobCase 'skip naming no n' 'skip' $queued ([ordered]@{ handed = $true; fields = [ordered]@{} })
    New-NvComposeJobCase 'stop by a chat''s handle' 'stop' $running ([ordered]@{ handed = $true; pick = (Get-NvComposePick) })
    New-NvComposeJobCase 'now with compose off' 'now' $queued ([ordered]@{ handed = $true; on = $false })
    New-NvComposeJobCase 'retry, 20 changes this hour' 'retry' $failed ([ordered]@{ handed = $true; twin = 'fix it'; hour = @(, @(10, 'skip', 20)) })

    New-NvComposeMarkCase 'seen' 'seen' ([ordered]@{ unread = $true })
    New-NvComposeMarkCase 'seen of a chat with no dot' 'seen'
    New-NvComposeMarkCase 'unseen' 'unseen'
    New-NvComposeMarkCase 'unseen in capitals' 'UNSEEN'
    New-NvComposeMarkCase 'unseen of a busy chat with no dot' 'unseen' ([ordered]@{ status = 'busy' })
    New-NvComposeMarkCase 'unseen of a busy chat with a dot' 'unseen' ([ordered]@{ status = 'busy'; unread = $true })
    New-NvComposeMarkCase 'unseen of a busy chat with a background command' 'unseen' ([ordered]@{ status = 'busy'; background = $true })
    New-NvComposeMarkCase 'seen of a busy chat' 'seen' ([ordered]@{ status = 'busy' })
    New-NvComposeMarkCase 'seen of a chat no longer open' 'seen' ([ordered]@{ sessionId = 's-2' })
    New-NvComposeMarkCase 'seen of a chat that is only a job''s row' 'seen' ([ordered]@{ kind = 'job' })
    New-NvComposeMarkCase 'seen with the overlay stopped' 'seen' $null ([ordered]@{ overlay = [ordered]@{ schema = 1; at = [long]1792065480000; rows = @() } })
    New-NvComposeMarkCase 'seen with no overlay' 'seen' $null ([ordered]@{ overlay = $null })
    New-NvComposeMarkCase 'unseen of another tool''s chat' 'unseen' $null ([ordered]@{ pick = (Get-NvComposePick ([ordered]@{ provider = 'codex' })) })
    New-NvComposeMarkCase 'seen, the day''s down messages used' 'seen' $null ([ordered]@{ down = $used })
} -Expect {
    param($In, $Name)
    Use-NvTimeZone 'Korea Standard Time' {
        Use-NvCulture 'en-US' {
            Use-NvClock '2026-10-15T12:00:00Z' { $script:NvComposeAnswer = Invoke-NvCompose $In }
        }
    }
    return $script:NvComposeAnswer
}
