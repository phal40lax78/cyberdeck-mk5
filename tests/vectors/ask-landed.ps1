# tests/vectors/ask-landed.ps1: native/vectors/ask-landed.json, whether each
# answer the phone sent landed (chatq-core's asklanded::look, read by
# native/crates/chatq-core/tests/ask_landed_vectors.rs): Test-ChatqAskLanded
# with Get-ChatqAskResult (src/ask.ps1), over a data/ of the case's own.
#
# An input is {now, sent, [chat], [reqs]}. {D} in a text stands for the case's
# folder.
# - now: the clock, a UTC stamp; the zone is Korea's, UTC+9.
# - sent: what $script:ChatqAskSent holds, each {rid, at, toolUseId, answers,
#   transcript, sessionId, title}, answers a list of [question, answer].
# - chat: the lines of {D}\chat.jsonl, joined by a line feed with a final one;
#   none, and there is no such file. cut true leaves the final one off.
# - reqs: request files {rid, text} in data/ask.
#
# The answer is {left, outcomes, alerts, log, missed}:
# - left: the rids still held after, sorted.
# - outcomes: [rid, outcome] pairs by rid.
# - alerts: each Send-ChatqAlert, {event, text, priority, loud, quick, job}, by
#   text.
# - log: replies.log's lines with the stamp off, sorted.
# - missed: data/ask/missed.json read back, or null.

$script:NvAskNow = '2026-10-19T03:00:00.0000000Z'

function New-NvAskSent([string]$Rid = 'r1', [double]$Age = 30, $Answers = @(, @('Which one?', 'The first')), $Transcript = '{D}\chat.jsonl', $ToolUseId = 'toolu_1', $Title = 'Fix the build', $SessionId = 'sess-1') {
    $at = [datetime]::Parse($script:NvAskNow, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).AddTicks([long](-$Age * 10000000))
    [ordered]@{ rid = $Rid; at = $at.ToString('o'); toolUseId = $ToolUseId; answers = @($Answers); transcript = $Transcript; sessionId = $SessionId; title = $Title }
}

function New-NvAskLine {
    # the user record that holds a call's tool_result; -Result is the JSON text
    # of its toolUseResult, none for a record without one
    param([string]$Id = 'toolu_1', $Result = '{"questions":[],"answers":{"Which one?":"The first"}}', [string]$Type = 'user')
    '{"type":"' + $Type + '","timestamp":"2026-10-19T02:59:50.000Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"' + $Id + '","content":"ok"}]}' + $(if ($null -ne $Result) { ',"toolUseResult":' + $Result }) + '}'
}

function New-NvAskCase([string]$Name, $Sent, $Chat = $null, $Reqs = $null, [switch]$Cut) {
    $i = [ordered]@{ now = $script:NvAskNow; sent = @($Sent) }
    if ($null -ne $Chat) { $i['chat'] = @($Chat) }
    if ($Cut) { $i['cut'] = $true }
    if ($null -ne $Reqs) { $i['reqs'] = @($Reqs) }
    [ordered]@{ name = $Name; input = $i }
}

function New-NvAskReq([string]$Text, [string]$Rid = 'r1') { [ordered]@{ rid = $Rid; text = $Text } }

Register-NvVector -Name 'ask-landed' -About 'Test-ChatqAskLanded with Get-ChatqAskResult (src/ask.ps1): what each answer the phone sent came to, 20 s on. An input is {now, sent, [chat], [cut], [reqs]}, {D} the case''s folder: the answers sent, the lines of the chat''s transcript and the hook''s request files. The answer is {left, outcomes, alerts, log, missed}: the rids still held, each outcome, the alerts, replies.log''s lines with the stamp off, and data/ask/missed.json. The zone is UTC+9.' -Cases {
    $use = '{"type":"assistant","timestamp":"2026-10-19T02:59:00.000Z","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_1","name":"AskUserQuestion","input":{}}]}}'
    $two = @(@('Which one?', 'The first'), @('How many?', 'Two'))

    # --- when ---
    New-NvAskCase 'when: 19.999 s after, not looked at yet' (New-NvAskSent -Age 19.999) @($use, (New-NvAskLine))
    New-NvAskCase 'when: 20 s after' (New-NvAskSent -Age 20) @($use, (New-NvAskLine))
    New-NvAskCase 'when: none sent' @()
    New-NvAskCase 'when: one due, one not' @((New-NvAskSent), (New-NvAskSent 'r2' 5 -ToolUseId 'toolu_2')) @($use, (New-NvAskLine))
    New-NvAskCase 'when: two due, one landed and one not' @((New-NvAskSent), (New-NvAskSent 'r2' 60 -ToolUseId 'toolu_2' -Title 'Other')) @($use, (New-NvAskLine))

    # --- landed, the PC's, dropped ---
    New-NvAskCase 'landed: two questions' (New-NvAskSent -Answers $two) @($use, (New-NvAskLine -Result '{"answers":{"How many?":"Two","Which one?":"The first"}}'))
    New-NvAskCase 'landed: the last line has no line feed yet' (New-NvAskSent) @($use, (New-NvAskLine)) -Cut
    New-NvAskCase 'landed: the first of two records has no answers' (New-NvAskSent) @((New-NvAskLine -Result $null), (New-NvAskLine))
    New-NvAskCase 'landed: the second of two records has no answers' (New-NvAskSent) @((New-NvAskLine), (New-NvAskLine -Result $null))
    New-NvAskCase 'landed: an answer that is a number' (New-NvAskSent -Answers (, @('How many?', '2'))) @((New-NvAskLine -Result '{"answers":{"How many?":2}}'))
    New-NvAskCase 'landed: no question was sent' (New-NvAskSent -Answers @()) @((New-NvAskLine))
    New-NvAskCase 'landed: Korean text' (New-NvAskSent -Answers (, @((U '\uC5B4\uB290 \uAC83?'), (U '\uCCAB\uC9F8'))) -Title (U '\uBE4C\uB4DC')) @((New-NvAskLine -Result (U '{"answers":{"\uC5B4\uB290 \uAC83?":"\uCCAB\uC9F8"}}')))
    New-NvAskCase 'landed: no title' (New-NvAskSent -Title $null) @((New-NvAskLine))
    New-NvAskCase 'pc first: another answer' (New-NvAskSent) @((New-NvAskLine -Result '{"answers":{"Which one?":"The second"}}'))
    New-NvAskCase 'pc first: the answer in other letters' (New-NvAskSent) @((New-NvAskLine -Result '{"answers":{"Which one?":"the first"}}'))
    New-NvAskCase 'pc first: one of two differs' (New-NvAskSent -Answers $two) @((New-NvAskLine -Result '{"answers":{"Which one?":"The first","How many?":"Three"}}'))
    New-NvAskCase 'pc first: the later record wins' (New-NvAskSent) @((New-NvAskLine), (New-NvAskLine -Result '{"answers":{"Which one?":"The second"}}'))
    New-NvAskCase 'dropped: a question with no answer' (New-NvAskSent -Answers $two) @((New-NvAskLine))
    New-NvAskCase 'dropped: one missing, one other' (New-NvAskSent -Answers $two) @((New-NvAskLine -Result '{"answers":{"Which one?":"The second"}}'))
    New-NvAskCase 'dropped: a question in other letters' (New-NvAskSent) @((New-NvAskLine -Result '{"answers":{"which one?":"The first"}}'))
    New-NvAskCase 'dropped: answers is empty' (New-NvAskSent) @((New-NvAskLine -Result '{"answers":{}}'))
    New-NvAskCase 'dropped: answers is null' (New-NvAskSent) @((New-NvAskLine -Result '{"answers":null}'))
    New-NvAskCase 'dropped: no toolUseResult' (New-NvAskSent) @((New-NvAskLine -Result $null))
    New-NvAskCase 'dropped: a toolUseResult that is text' (New-NvAskSent) @((New-NvAskLine -Result '"User declined to answer"'))
    New-NvAskCase 'dropped: no title' (New-NvAskSent -Title $null -SessionId $null) @((New-NvAskLine -Result $null))

    # --- not taken ---
    New-NvAskCase 'not taken: the call has no result' (New-NvAskSent) @($use)
    New-NvAskCase 'not taken: another call''s result' (New-NvAskSent) @($use, (New-NvAskLine -Id 'toolu_10'))
    New-NvAskCase 'not taken: the record is no user''s' (New-NvAskSent) @((New-NvAskLine -Type 'progress'))
    New-NvAskCase 'not taken: a line cut short' (New-NvAskSent) @((New-NvAskLine).Substring(0, 150))
    New-NvAskCase 'not taken: no transcript' (New-NvAskSent)
    New-NvAskCase 'not taken: an empty transcript' (New-NvAskSent) @('')
    New-NvAskCase 'not taken: no path' (New-NvAskSent -Transcript $null) @((New-NvAskLine))
    New-NvAskCase 'not taken: no call id' (New-NvAskSent -ToolUseId '') @((New-NvAskLine))
    New-NvAskCase 'not taken: a request file that does not parse' (New-NvAskSent) @($use) (New-NvAskReq 'not json')
    New-NvAskCase 'not taken: the request is answered' (New-NvAskSent) @($use) (New-NvAskReq '{"state":"answered","badAnswer":"x"}')
    New-NvAskCase 'not taken: the request is open, no bad answer' (New-NvAskSent) @($use) (New-NvAskReq '{"state":"open"}')
    foreach ($s in 'declined', 'timeout', 'gone', 'off', 'Declined') {
        New-NvAskCase "held back: the request is $s" (New-NvAskSent) @($use) (New-NvAskReq ('{"state":"' + $s + '"}'))
    }
    New-NvAskCase 'refused by the hook: open, with a bad answer' (New-NvAskSent) @($use) (New-NvAskReq '{"state":"open","badAnswer":"answers do not fit"}')
    New-NvAskCase 'landed whatever the request file says' (New-NvAskSent) @((New-NvAskLine)) (New-NvAskReq '{"state":"timeout"}')
    New-NvAskCase 'not taken: a title with a line break' (New-NvAskSent -Title "Fix`nit") @($use)
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData $Name
    $askRun = @{ Alerts = (New-Object System.Collections.Generic.List[object]) }
    function Send-ChatqAlert {
        param([string]$Event, [string]$Text, [int]$Priority = 0, $Job, [switch]$Loud, [switch]$Quick)
        $j = [ordered]@{}
        foreach ($p in $Job.PSObject.Properties) { $j[$p.Name] = $(if ($p.Value -is [string]) { $p.Value.Replace($dir, '{D}') } else { $p.Value }) }
        $askRun.Alerts.Add([ordered]@{ event = $Event; text = $Text; priority = $Priority; loud = [bool]$Loud; quick = [bool]$Quick; job = $j })
        return $true
    }
    $null = New-Item -ItemType Directory -Path $script:ChatqAskDir -Force
    if (Get-NvHas $In 'chat') {
        [IO.File]::WriteAllText((Join-Path $dir 'chat.jsonl'), ((@($In.chat) -join "`n") + $(if (Get-NvHas $In 'cut') { '' } else { "`n" })), $script:NvUtf8)
    }
    if (Get-NvHas $In 'reqs') {
        foreach ($r in @($In.reqs)) { [IO.File]::WriteAllText((Join-Path $script:ChatqAskDir "$($r.rid).req.json"), [string]$r.text, $script:NvUtf8) }
    }
    $was = $script:ChatqAskSent
    try {
        Use-NvTimeZone 'Korea Standard Time' {
            Use-NvClock ([string]$In.now) {
                $script:ChatqAskSent = @{}
                foreach ($e in @($In.sent)) {
                    $a = New-Object System.Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal)
                    foreach ($p in @($e.answers)) { $a[[string]$p[0]] = [string]$p[1] }
                    $path = if ($null -ne $e.transcript) { ([string]$e.transcript).Replace('{D}', $dir) } else { $null }
                    $script:ChatqAskSent[[string]$e.rid] = @{
                        Rid = [string]$e.rid; At = [datetime]::Parse([string]$e.at, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
                        ToolUseId = [string]$e.toolUseId; Answers = $a; Transcript = $path; SessionId = $e.sessionId; Title = $e.title
                    }
                }
                $got = Test-ChatqAskLanded
                $rids = [string[]]@($got.Keys)
                [Array]::Sort($rids, [StringComparer]::Ordinal)
                $left = [string[]]@($script:ChatqAskSent.Keys)
                [Array]::Sort($left, [StringComparer]::Ordinal)
                $lp = Join-Path $script:ChatqLogDir 'replies.log'
                $log = [string[]]@(if (Test-Path -LiteralPath $lp) { [IO.File]::ReadAllText($lp, $script:NvUtf8).TrimEnd("`n") -split "`n" | ForEach-Object { $_ -replace '^\S+  ', '' } })
                [Array]::Sort($log, [StringComparer]::Ordinal)
                $mp = Join-Path $script:ChatqAskDir 'missed.json'
                [ordered]@{
                    left = @($left)
                    outcomes = @(foreach ($r in $rids) { , @($r, [string]$got[$r]) })
                    alerts = @($askRun.Alerts | Sort-Object { $_.text })
                    log = @($log)
                    missed = $(if (Test-Path -LiteralPath $mp) { Read-NvJson ([IO.File]::ReadAllText($mp, $script:NvUtf8)) } else { $null })
                }
            }
        }
    }
    finally { $script:ChatqAskSent = $was }
}
