# tests/vectors/send-down.ps1: native/vectors/send-down.json, the down topic
# and the whole answer: Send-ChatqDown
# (src/phone-down.ps1) over a recording seam in place of the network - what it
# sends, to where, with which headers, and what the page opens - with the rows
# it halves and the parts it cuts; Add-ChatqDownCount over replies.json;
# Send-ChatqReplyText over a transcript or a job's own log; and
# Update-ChatqReplyFull, the link made again. native/crates/chatq-send/tests/
# send_down_vectors.rs checks chatq_send::down and reply::update_full against
# it.
#
# With a relay (reply.relay) the same seam takes its keep POST: refuse's KEEP
# is that one, so the relay and ntfy.sh refuse apart.
#
# No two deflaters agree, so no case holds a sealed text as an answer:
# each message is opened (Unprotect-ChatqDownMessage) and its JSON is the
# answer. Where a cut depends on the sealed size, the cases keep well clear of
# 3,900 either way, so both encoders stop at the same round. The sealed
# length itself is in an error's text only as <N> characters sealed. The
# body's ts and the link's o= are the real clock's ([DateTimeOffset]::UtcNow,
# which no seam moves): they are written now where they are within 5 minutes
# of it. What the alert's chat is asked about (Get-ChatqAskView) is not
# here: chatqd has none, and a Rust test has it.
#
# Where PowerShell never leaves its loop (a cut whose max is 1 or 2, which
# [int]($max * 0.75) keeps) no case goes: Rust ends it with an error.

function Get-NvDownKey {
    # a phone's key as config.json keeps it: bytes 0 to 31 in base64url
    return 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8'
}

function New-NvDownConfig {
    # a reply block switched on, topic and key stored as Protect-ChatqSecret
    # stores them off Windows; $Set's fields over those, a $null value drops
    param([System.Collections.IDictionary]$Set)
    $rp = [ordered]@{
        on = $true
        topic = [ordered]@{ value = 'topic-one'; protected = $false }
        key = [ordered]@{ value = (Get-NvDownKey); protected = $false }
    }
    if ($Set) {
        foreach ($k in @($Set.Keys)) {
            if ($null -eq $Set[$k]) { $rp.Remove($k) } else { $rp[$k] = $Set[$k] }
        }
    }
    return [ordered]@{ reply = $rp }
}

function New-NvDownNoise {
    # $N letters and digits that do not deflate: the sealed size follows
    # the length. A multiplicative sequence, so both editions write the same
    param([int]$N, [int]$Seed)
    $abc = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789'
    [long]$x = 12345 + $Seed * 7919
    $sb = New-Object System.Text.StringBuilder
    for ($i = 0; $i -lt $N; $i++) {
        $x = ($x * 1103515245 + 12345) % 2147483648
        $null = $sb.Append($abc[[int](($x / 65536) % 62)])
    }
    return $sb.ToString()
}

function ConvertTo-NvDownLiteral {
    # a JSON string literal: only the characters that must be escaped are
    param([string]$S)
    return '"' + $S.Replace('\', '\\').Replace('"', '\"').Replace("`n", '\n') + '"'
}

function New-NvDownUser {
    return '{"type":"user","message":{"role":"user","content":"do it"}}'
}

function New-NvDownAssistant {
    # one assistant record: its blocks as New-NvDownText and New-NvDownTool make them
    param([string]$At, [object[]]$Blocks, [string]$Model = 'm')
    $bs = foreach ($b in $Blocks) {
        if ($b.type -eq 'text') { '{"type":"text","text":' + (ConvertTo-NvDownLiteral $b.text) + '}' }
        else { '{"type":"tool_use","name":' + (ConvertTo-NvDownLiteral $b.name) + ',"input":{"' + $b.key + '":' + (ConvertTo-NvDownLiteral $b.arg) + '}}' }
    }
    $ts = if ($At) { '"timestamp":"' + $At + '",' } else { '' }
    return '{"type":"assistant",' + $ts + '"message":{"model":"' + $Model + '","content":[' + ($bs -join ',') + ']}}'
}

function New-NvDownText { param([string]$S) return [ordered]@{ type = 'text'; text = $S } }
function New-NvDownTool { param([string]$Name, [string]$Key, [string]$Arg) return [ordered]@{ type = 'tool_use'; name = $Name; key = $Key; arg = $Arg } }

function New-NvDownCase {
    # one case: KST, now 12:00Z, $More's keys over those
    param([string]$Name, [string]$Op, [System.Collections.IDictionary]$More)
    $in = [ordered]@{ op = $Op; utcOffsetMinutes = 540; now = '2026-10-15T12:00:00Z'; config = (New-NvDownConfig); file = $null }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return [ordered]@{ name = $Name; input = $in }
}

function ConvertTo-NvDownOrdered {
    # what Send-ChatqDown takes as a body: an ordered hashtable, v first, its
    # lists as arrays - not the PSCustomObject a case is read back as
    param($O)
    if ($null -eq $O -or $O -is [string] -or $O -is [ValueType]) { return $O }
    if ($O -is [System.Collections.IEnumerable]) { return , @(foreach ($i in $O) { ConvertTo-NvDownOrdered $i }) }
    $h = [ordered]@{}
    foreach ($p in $O.PSObject.Properties) { $h[$p.Name] = ConvertTo-NvDownOrdered $p.Value }
    return $h
}

function Get-NvDownFile {
    # replies.json as the answer: parsed, or its text where it does not parse
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $text = [IO.File]::ReadAllText($Path, $script:NvUtf8)
    try { return (Read-NvJson $text) } catch { return [ordered]@{ raw = $text } }
}

function Get-NvDownLog {
    # replies.log as its lines, the sealed length in an error's text as N
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return , @() }
    $text = [IO.File]::ReadAllText($Path, $script:NvUtf8)
    return , @(foreach ($l in ($text -split "`n")) { if ($l) { $l -replace '\d+ characters sealed', 'N characters sealed' } })
}

Register-NvVector -Name 'send-down' -About ('The down topic and the whole answer: Send-ChatqDown (op down) over a seam that records each request in place of the network - ' +
    'method, url, headers in order and the message opened as the page does (a deflated text differs by encoder) - with the rows it halves and the parts it cuts, ' +
    'and its answer (ok, error, attached, cut; the sealed length is bytesMatch, whether it is the last request''s body length); Add-ChatqDownCount (op count) over ' +
    'replies.json; Send-ChatqReplyText (op text) over a transcript or a job''s own log, its Why and the replies.json and replies.log it leaves; Update-ChatqReplyFull ' +
    '(op update), the link made again. refuse {PUT|POST|KEEP: text} makes that verb fail with that text, KEEP being the POST to a relay''s keep route (config reply.relay); ' +
    'again is minutes later, when the same send is made once more; op down''s count and noFallback are Send-ChatqDown''s -Count and -NoFallback, which mean ' +
    'something with a relay only, and its answer says kept and spent where true. ' +
    'ts and o= are the real clock''s and are written now; the sealed length in an error''s text is N. Each case is KST at now.') -Cases {
    $ko = U '\uD55C\uAE00'
    $emoji = U '\uD83D\uDE00'
    $abc = 'abcdefghij'

    # --- Send-ChatqDown
    $reply = { param([object[]]$Parts, $Set) $b = [ordered]@{ v = 3; kind = 'reply'; ref = $abc; ts = 1790000000000; event = 'done'; title = 'fix the build'; at = '2026-10-15T11:59:30.0000000Z'; cut = 0; parts = $Parts }; if ($Set) { foreach ($k in @($Set.Keys)) { $b[$k] = $Set[$k] } }; $b }
    $dn = { param([string]$Name, $Body, $More) $m = [ordered]@{ did = $abc; body = $Body }; if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }; New-NvDownCase $Name 'down' $m }
    $one = @([ordered]@{ t = 'text'; s = 'All done.' })
    $noPut = [ordered]@{ PUT = 'HTTP 413' }
    $rows = { param([int]$N, [int]$Seed) , @(for ($i = 0; $i -lt $N; $i++) { [ordered]@{ id = "c$i"; t = (New-NvDownNoise 200 ($Seed + $i)) } }) }

    & $dn 'a short answer goes inline as a POST' (& $reply $one $null) $null
    & $dn 'a title in Hangul and an emoji, and a part with both' (& $reply @([ordered]@{ t = 'text'; s = "$ko $emoji" }) ([ordered]@{ title = "$ko $emoji" })) $null
    & $dn 'a part with the marks 5.1 escapes in JSON' (& $reply @([ordered]@{ t = 'text'; s = "a <b> & 'c' `"d`" \e`nf" }) $null) $null
    & $dn 'no parts: a board with a few rows' ([ordered]@{ v = 3; kind = 'board'; ref = $abc; recent = @([ordered]@{ id = 'c1'; t = 'one' }, [ordered]@{ id = 'c2'; t = 'two' }) }) $null
    & $dn 'an answer too long to go inline goes as one attachment' (& $reply @([ordered]@{ t = 'text'; s = (New-NvDownNoise 6000 1) }) $null) $null
    & $dn 'a refused attachment: the answer is cut to go inline' (& $reply @([ordered]@{ t = 'text'; s = (New-NvDownNoise 9500 2) }) $null) ([ordered]@{ refuse = $noPut })
    & $dn 'a refused attachment, a cut already there' (& $reply @([ordered]@{ t = 'text'; s = (New-NvDownNoise 9500 3) }) ([ordered]@{ cut = 100 })) ([ordered]@{ refuse = $noPut })
    & $dn 'a refused attachment, three parts: the front ones go' (& $reply @([ordered]@{ t = 'text'; s = (New-NvDownNoise 3000 4) }, [ordered]@{ t = 'tool'; s = 'Bash ls' }, [ordered]@{ t = 'text'; s = (New-NvDownNoise 6500 5) }) $null) ([ordered]@{ refuse = $noPut })
    & $dn 'a refused attachment, the cut keeps a pair of an emoji whole' (& $reply @([ordered]@{ t = 'text'; s = ((New-NvDownNoise 3000 6) + ($emoji * 3000)) }) $null) ([ordered]@{ refuse = $noPut })
    & $dn 'a refused attachment and a refused post: the error' (& $reply @([ordered]@{ t = 'text'; s = (New-NvDownNoise 9500 7) }) $null) ([ordered]@{ refuse = [ordered]@{ PUT = 'HTTP 413'; POST = 'HTTP 429' } })
    & $dn 'a board too long for an inline message: its recent rows halve' ([ordered]@{ v = 3; kind = 'board'; ref = $abc; recent = (& $rows 40 100); queue = @([ordered]@{ id = 'q1' }) }) ([ordered]@{ refuse = $noPut })
    & $dn 'a list too long: its chats halve, more already counted' ([ordered]@{ v = 3; kind = 'list'; ref = $abc; chats = (& $rows 30 200); more = 5 }) ([ordered]@{ refuse = $noPut })
    & $dn 'a board whose recent is one row too long: it goes to none' ([ordered]@{ v = 3; kind = 'board'; ref = $abc; recent = @([ordered]@{ id = 'c1'; t = (New-NvDownNoise 6000 300) }) }) ([ordered]@{ refuse = $noPut })
    & $dn 'a board with the rows of two lists: recent first, then folders' ([ordered]@{ v = 3; kind = 'board'; ref = $abc; folders = (& $rows 12 400); recent = (& $rows 12 500) }) ([ordered]@{ refuse = $noPut })
    & $dn 'too long and no parts and no rows: the error' ([ordered]@{ v = 3; kind = 'x'; ref = $abc; title = (New-NvDownNoise 6000 8) }) ([ordered]@{ refuse = $noPut })
    & $dn 'a post refused: its text' (& $reply $one $null) ([ordered]@{ refuse = [ordered]@{ POST = 'The operation has timed out.' } })
    & $dn 'a post refused twice 9 minutes apart: one line in the log' (& $reply $one $null) ([ordered]@{ refuse = [ordered]@{ POST = 'HTTP 500' }; again = 9 })
    & $dn 'a post refused twice 11 minutes apart: two lines' (& $reply $one $null) ([ordered]@{ refuse = [ordered]@{ POST = 'HTTP 500' }; again = 11 })
    & $dn 'a post refused with no words goes as sent' (& $reply $one $null) ([ordered]@{ refuse = [ordered]@{ POST = '' } })
    & $dn 'no phone paired' (& $reply $one $null) ([ordered]@{ config = (New-NvDownConfig ([ordered]@{ key = $null })) })
    & $dn 'a server of its own' (& $reply $one $null) ([ordered]@{ config = (New-NvDownConfig ([ordered]@{ server = 'https://ntfy.example.org' })) })

    # --- Send-ChatqDown with a relay: kept there, else ntfy.sh where asked for
    $rly = New-NvDownConfig ([ordered]@{ relay = 'https://relay.example.workers.dev' })
    $rlyOne = New-NvDownConfig ([ordered]@{ relay = 'https://relay.example.workers.dev'; downPerDay = 1 })
    $rlyNew = New-NvDownConfig ([ordered]@{ relay = 'https://relay.example.workers.dev'; pairedRelay = '' })
    $out = [ordered]@{ KEEP = 'HTTP 503' }
    $board = [ordered]@{ v = 3; kind = 'board'; ref = $abc; recent = @([ordered]@{ id = 'c1'; t = 'one' }); left = 7 }
    $long = & $reply @([ordered]@{ t = 'text'; s = (New-NvDownNoise 6000 12) }) $null
    & $dn 'a relay keeps a short answer: nothing to ntfy.sh' (& $reply $one $null) ([ordered]@{ config = $rly; count = 'full' })
    & $dn 'a relay the phone was not paired through: straight to ntfy.sh' (& $reply $one $null) ([ordered]@{ config = $rlyNew; count = 'full' })
    & $dn 'a relay keeps a long answer whole, one POST' $long ([ordered]@{ config = $rly; count = 'full' })
    & $dn 'a relay keeps a board without its left' $board ([ordered]@{ config = $rly; count = 'other' })
    & $dn 'a relay keeps one with the day used, nothing counted' (& $reply $one $null) ([ordered]@{ config = $rlyOne; count = 'full'; file = [ordered]@{ json = [ordered]@{ down = [ordered]@{ day = '2026-10-15'; full = 1; other = 50 } } } })
    & $dn 'the relay out: a board goes to ntfy.sh with its left, counted' $board ([ordered]@{ config = $rly; count = 'other'; refuse = $out })
    & $dn 'the relay out: a long answer goes to ntfy.sh as an attachment, counted' $long ([ordered]@{ config = $rly; count = 'full'; refuse = $out })
    & $dn 'the relay out and no fallback: not sent, not counted' (& $reply $one $null) ([ordered]@{ config = $rly; count = 'full'; noFallback = $true; refuse = $out })
    & $dn 'the relay out twice 9 minutes apart: one line in the log' (& $reply $one $null) ([ordered]@{ config = $rly; noFallback = $true; refuse = $out; again = 9 })
    & $dn 'the relay out and the day used: spent, nothing to ntfy.sh' (& $reply $one $null) ([ordered]@{ config = $rlyOne; count = 'full'; refuse = $out; file = [ordered]@{ json = [ordered]@{ down = [ordered]@{ day = '2026-10-15'; full = 1; other = 0 } } } })
    & $dn 'the relay and ntfy.sh both refuse: ntfy.sh''s error, the count taken' (& $reply $one $null) ([ordered]@{ config = $rly; count = 'full'; refuse = [ordered]@{ KEEP = 'HTTP 404'; POST = 'HTTP 429' } })

    # --- Add-ChatqDownCount
    $ct = { param([string]$Name, [string[]]$Kinds, $More) $m = [ordered]@{ kinds = $Kinds }; if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }; New-NvDownCase $Name 'count' $m }
    $day = { param([int]$Full, [int]$Other, [string]$Day = '2026-10-15'); [ordered]@{ json = [ordered]@{ down = [ordered]@{ day = $Day; full = $Full; other = $Other } } } }
    & $ct 'the first of the day, a whole answer and another' @('full', 'other') $null
    & $ct 'a cap of 2: the third whole answer is refused' @('full', 'full', 'full') ([ordered]@{ config = (New-NvDownConfig ([ordered]@{ downPerDay = 2 })) })
    & $ct 'a cap of 2: the others go on after it, to 52 in all' @('other', 'other', 'other') ([ordered]@{ config = (New-NvDownConfig ([ordered]@{ downPerDay = 2 })); file = (& $day 2 49) })
    & $ct 'a cap of 2: the others stop at 52 in all' @('other') ([ordered]@{ config = (New-NvDownConfig ([ordered]@{ downPerDay = 2 })); file = (& $day 2 50) })
    & $ct 'a whole answer is not held to the others' @('full') ([ordered]@{ config = (New-NvDownConfig ([ordered]@{ downPerDay = 2 })); file = (& $day 1 60) })
    & $ct 'no cap set: 150' @('full', 'full') ([ordered]@{ file = (& $day 149 0) })
    & $ct 'a cap of 0 is 150' @('full') ([ordered]@{ config = (New-NvDownConfig ([ordered]@{ downPerDay = 0 })); file = (& $day 150 0) })
    & $ct 'yesterday''s count starts over' @('full') ([ordered]@{ config = (New-NvDownConfig ([ordered]@{ downPerDay = 1 })); file = (& $day 1 9 '2026-10-14') })
    & $ct 'the day is the local date: 15:30Z is the next day in KST' @('full', 'full') ([ordered]@{ now = '2026-10-15T15:30:00Z'; config = (New-NvDownConfig ([ordered]@{ downPerDay = 1 })) })
    & $ct 'a registry that is not JSON counts as none left' @('full') ([ordered]@{ file = [ordered]@{ text = '{not json' } })

    # --- Send-ChatqReplyText
    $tx = { param([string]$Name, $Job, $More) $m = [ordered]@{ aid = $abc; event = 'done'; job = $Job; again = $false }; if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }; New-NvDownCase $Name 'text' $m }
    $chat = { param($Set) $j = [ordered]@{ sessionId = 's-0001'; provider = 'claude'; title = 'fix the build'; cwd = 'C:\work\proj' }; if ($Set) { foreach ($k in @($Set.Keys)) { if ($null -eq $Set[$k]) { $j.Remove($k) } else { $j[$k] = $Set[$k] } } }; $j }
    $turn = @((New-NvDownUser),
        (New-NvDownAssistant '2026-10-15T11:59:00.000Z' @((New-NvDownText 'working'), (New-NvDownTool 'Bash' 'command' "ls -la`nmore"))),
        (New-NvDownAssistant '2026-10-15T11:59:30.000Z' @((New-NvDownText 'All done.'))))
    $tr = [ordered]@{ lines = $turn }
    $perm = [ordered]@{ downSent = [ordered]@{ $abc = [ordered]@{ at = '2026-10-15T11:30:00.0000000Z'; attached = $false } } }
    $att = [ordered]@{ downSent = [ordered]@{ $abc = [ordered]@{ at = '2026-10-15T11:30:00.0000000Z'; attached = $true } } }
    $init = '{"type":"system","subtype":"init","model":"m"}'
    $lone = { param([string]$S, [string]$At = '2026-10-15T11:59:30.000Z') [ordered]@{ lines = @((New-NvDownUser), (New-NvDownAssistant $At @((New-NvDownText $S)))) } }

    & $tx 'a done answer from the chat''s own transcript' (& $chat $null) ([ordered]@{ transcript = $tr })
    & $tx 'a failed alert, the event in capitals' (& $chat $null) ([ordered]@{ event = 'FAILED'; transcript = $tr })
    & $tx 'a limited alert about a chat brings its answer too' (& $chat $null) ([ordered]@{ event = 'limited'; transcript = $tr })
    & $tx 'a needs input alert for a job chatq ran (no question asked)' (& $chat ([ordered]@{ id = 'j-0001'; endedAt = '2026-10-15T11:58:00.0000000Z' })) ([ordered]@{ event = 'needs input'; jobLog = [ordered]@{ id = 'j-0001'; lines = @($init, (New-NvDownAssistant $null @((New-NvDownText 'old'))), $init, (New-NvDownAssistant $null @((New-NvDownText 'working'), (New-NvDownTool 'Read' 'file_path' 'C:\a.txt'))), (New-NvDownAssistant $null @((New-NvDownText 'All done.')))) } })
    & $tx 'a job chatq ran with no log: its transcript' (& $chat ([ordered]@{ id = 'j-0002'; endedAt = '2026-10-15T11:58:00.0000000Z' })) ([ordered]@{ transcript = $tr })
    & $tx 'a codex job''s own log' (& $chat ([ordered]@{ id = 'j-0003'; provider = 'codex'; endedAt = '2026-10-15T11:57:00.0000000Z' })) ([ordered]@{ jobLog = [ordered]@{ id = 'j-0003'; lines = @('{"type":"item.completed","item":{"type":"agent_message","text":"Codex says hi"}}', '{"type":"item.completed","item":{"type":"command_execution","command":"dir"}}') } })
    & $tx 'a started alert has no answer' (& $chat $null) ([ordered]@{ event = 'started'; transcript = $tr })
    & $tx 'no job' $null ([ordered]@{ transcript = $tr })
    & $tx 'a limited alert about no chat (the reset ask)' $null ([ordered]@{ event = 'limited'; transcript = $tr })
    & $tx 'a job with no session' (& $chat ([ordered]@{ sessionId = $null })) ([ordered]@{ transcript = $tr })
    & $tx 'replies off' (& $chat $null) ([ordered]@{ transcript = $tr; config = (New-NvDownConfig ([ordered]@{ on = $false })) })
    & $tx 'whole answers off, a failed alert' (& $chat $null) ([ordered]@{ event = 'failed'; transcript = $tr; config = (New-NvDownConfig ([ordered]@{ full = $false })) })
    & $tx 'a chat with no transcript' (& $chat ([ordered]@{ path = 'C:\no\such.jsonl' })) $null
    & $tx 'a chat with a transcript that has no turn' (& $chat $null) ([ordered]@{ transcript = [ordered]@{ lines = @((New-NvDownUser)) } })
    & $tx 'a note from Claude Code itself, in order' (& $chat $null) ([ordered]@{ transcript = [ordered]@{ lines = @((New-NvDownUser), (New-NvDownAssistant '2026-10-15T11:59:00.000Z' @((New-NvDownText 'Limit reached')) '<synthetic>'), (New-NvDownAssistant $null @((New-NvDownText 'later')))) } })
    & $tx 'only what follows the last prompt' (& $chat $null) ([ordered]@{ transcript = [ordered]@{ lines = @((New-NvDownUser), (New-NvDownAssistant $null @((New-NvDownText 'first turn'))), (New-NvDownUser), (New-NvDownAssistant '2026-10-15T11:59:30.000Z' @((New-NvDownText 'second turn')))) } })
    & $tx 'Hangul in the answer and the title' (& $chat ([ordered]@{ title = "$ko $emoji" })) ([ordered]@{ transcript = (& $lone "$ko $emoji") })
    & $tx 'an answer longer than reply.fullMax loses its front' (& $chat $null) ([ordered]@{ transcript = (& $lone (New-NvDownNoise 3000 9)); config = (New-NvDownConfig ([ordered]@{ fullMax = 2000 })) })
    & $tx 'fullMax cuts between the halves of an emoji: it keeps the pair whole' (& $chat $null) ([ordered]@{ transcript = (& $lone ('x' + ($emoji * 1500) + 'y')); config = (New-NvDownConfig ([ordered]@{ fullMax = 2000 })) })
    & $tx 'a long answer goes as an attachment, noted as one' (& $chat $null) ([ordered]@{ transcript = (& $lone (New-NvDownNoise 6000 10)) })
    & $tx 'a long answer the server will not keep as an attachment: cut to go inline' (& $chat $null) ([ordered]@{ refuse = $noPut; transcript = (& $lone (New-NvDownNoise 9500 11)) })
    & $tx 'the server refuses the post: ntfy.sh did not take it' (& $chat $null) ([ordered]@{ refuse = [ordered]@{ POST = 'HTTP 500' }; transcript = $tr })
    & $tx 'the day''s whole answers are used' (& $chat $null) ([ordered]@{ transcript = $tr; config = (New-NvDownConfig ([ordered]@{ downPerDay = 3 })); file = (& $day 3 0) })
    & $tx 'the day''s whole answers are used, the others have room' (& $chat $null) ([ordered]@{ transcript = $tr; config = (New-NvDownConfig ([ordered]@{ downPerDay = 3 })); file = (& $day 3 10) })
    & $tx 'sent before, not asked again: sent again and not counted' (& $chat $null) ([ordered]@{ transcript = $tr; file = [ordered]@{ json = [ordered]@{ down = [ordered]@{ day = '2026-10-15'; full = 1; other = 0 }; downSent = $perm.downSent } } })
    & $tx 'asked again 30 minutes after an inline send: left as it is' (& $chat $null) ([ordered]@{ again = $true; transcript = $tr; file = [ordered]@{ json = $perm } })
    & $tx 'asked again 30 minutes after an attachment: sent again' (& $chat $null) ([ordered]@{ again = $true; transcript = $tr; file = [ordered]@{ json = $att } })
    & $tx 'asked again 3 hours after an inline send: sent again' (& $chat $null) ([ordered]@{ again = $true; now = '2026-10-15T14:30:00Z'; transcript = $tr; file = [ordered]@{ json = $perm } })
    & $tx 'asked again, nothing sent before: sent and counted' (& $chat $null) ([ordered]@{ again = $true; transcript = $tr })

    & $tx 'a relay keeps the whole answer: noted as an attachment is, not counted' (& $chat $null) ([ordered]@{ config = $rly; transcript = $tr })
    & $tx 'a relay keeps it with the day''s whole answers used' (& $chat $null) ([ordered]@{ config = $rlyOne; transcript = $tr; file = (& $day 1 0) })
    & $tx 'a relay keeps a long answer whole' (& $chat $null) ([ordered]@{ config = $rly; transcript = (& $lone (New-NvDownNoise 6000 13)) })
    & $tx 'the relay out, an answer with an alert: not sent, not counted, not noted' (& $chat $null) ([ordered]@{ config = $rly; refuse = $out; transcript = $tr })
    & $tx 'a relay keeps one asked again after an inline send: sent again' (& $chat $null) ([ordered]@{ again = $true; config = $rly; transcript = $tr; file = [ordered]@{ json = $perm } })
    & $tx 'the relay out, asked by read: through ntfy.sh, counted' (& $chat $null) ([ordered]@{ again = $true; config = $rly; refuse = $out; transcript = $tr })
    & $tx 'kept by the relay before, asked again with it out: through ntfy.sh, counted' (& $chat $null) ([ordered]@{ again = $true; config = $rly; refuse = $out; transcript = $tr; file = [ordered]@{ json = $att } })
    & $tx 'kept by the relay before, asked again: kept again' (& $chat $null) ([ordered]@{ again = $true; config = $rly; transcript = $tr; file = [ordered]@{ json = $att } })
    & $tx 'the relay out, asked by read with the day used: the day''s words' (& $chat $null) ([ordered]@{ again = $true; config = $rlyOne; refuse = $out; transcript = $tr; file = (& $day 1 0) })
    & $tx 'the relay and ntfy.sh refuse a read: ntfy.sh did not take it' (& $chat $null) ([ordered]@{ again = $true; config = $rly; refuse = [ordered]@{ KEEP = 'HTTP 503'; POST = 'HTTP 500' }; transcript = $tr })

    # --- Update-ChatqReplyFull
    $up = { param([string]$Name, $Job, $More) $m = [ordered]@{ event = 'done'; job = $Job; reply = [ordered]@{ aid = $abc; usageKind = 'soon'; card = 'chatq1c.abcdefghij.AAAA.BBBB.CCCC'; status = '5h 90%' } }; if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }; New-NvDownCase $Name 'update' $m }
    & $up 'the whole answer went: f=1, o= the time, the rest of the first link kept' (& $chat $null) ([ordered]@{ transcript = $tr })
    & $up 'the answer did not go: no f=1' (& $chat ([ordered]@{ path = 'C:\no\such.jsonl' })) $null
    & $up 'the server refuses it: no f=1' (& $chat $null) ([ordered]@{ transcript = $tr; refuse = [ordered]@{ POST = 'HTTP 500' } })
    & $up 'an alert with no name is left alone' (& $chat $null) ([ordered]@{ transcript = $tr; reply = [ordered]@{ aid = ''; usageKind = ''; card = ''; status = ''; link = 'stale' } })
    & $up 'no reply config' (& $chat $null) ([ordered]@{ transcript = $tr; config = (New-NvDownConfig ([ordered]@{ on = $false })) })
    & $up 'a relay keeps it: f=1' (& $chat $null) ([ordered]@{ transcript = $tr; config = $rly })
    & $up 'the relay out: no f=1, nothing to ntfy.sh' (& $chat $null) ([ordered]@{ transcript = $tr; config = $rly; refuse = $out })
} -Expect {
    param($In, $Name)
    $dnData = Enter-NvData $Name
    [IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson $In.config -Compress), $script:NvUtf8)
    if ($null -ne $In.file) {
        # as text: an empty one is no bytes, which WriteAllBytes does not take
        $dnText = if (Get-NvHas $In.file 'text') { [string]$In.file.text } else { ConvertTo-NvJson $In.file.json -Compress }
        [IO.File]::WriteAllText($script:ChatqReplyPath, $dnText, $script:NvUtf8)
    }
    # a copy: the engine compares the case's input after it ran
    $dnJob = if ($null -ne $In.job) { $In.job.PSObject.Copy() } else { $null }
    if (Get-NvHas $In 'transcript') {
        $dnPath = (Join-Path $dnData 'chat.jsonl') -replace '\\', '/'
        [IO.File]::WriteAllText($dnPath, ((@($In.transcript.lines) -join "`n") + "`n"), $script:NvUtf8)
        if ($null -ne $dnJob) { $dnJob | Add-Member -NotePropertyName path -NotePropertyValue $dnPath -Force }
    }
    if (Get-NvHas $In 'jobLog') {
        $null = New-Item -ItemType Directory -Path $script:ChatqLogDir -Force
        [IO.File]::WriteAllText((Join-Path $script:ChatqLogDir ([string]$In.jobLog.id + '.jsonl')), ((@($In.jobLog.lines) -join "`n") + "`n"), $script:NvUtf8)
    }
    # tool code asks New-ChatqRandomBytes and Write-ChatqWatchLog: these, in
    # this scope, are found before the tool's. The IV is the same each time
    $dnWatch = [System.Collections.Generic.List[string]]::new()
    function New-ChatqRandomBytes { param([int]$Count) return , ([byte[]](0x10..(0x10 + $Count - 1))) }
    function Write-ChatqWatchLog { param([string]$Text) $dnWatch.Add($Text) }
    # the seam takes the network's place and keeps what it was sent
    $dnCalls = [System.Collections.Generic.List[object]]::new()
    $dnRefuse = if (Get-NvHas $In 'refuse') { $In.refuse } else { $null }
    $dnNow = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $script:ChatqDownSeam = {
        param($Method, $Url, $Headers, $Body)
        $hd = [ordered]@{}
        foreach ($k in @($Headers.Keys)) { $hd[[string]$k] = [string]$Headers[$k] }
        $dnCalls.Add([ordered]@{ method = $Method; url = $Url; headers = $hd; body = $Body })
        $verb = if ($Url -match '/keep\?title=') { 'KEEP' } else { $Method }
        if ($dnRefuse -and $dnRefuse.PSObject.Properties[$verb]) { return [string]$dnRefuse.$verb }
        return $null
    }.GetNewClosure()
    $script:ChatqDownErrAt = $null
    $dnAns = [ordered]@{}
    try {
        Use-NvTimeZone 'Korea Standard Time' {
            Use-NvCulture 'en-US' {
                Use-NvClock ([string]$In.now) {
                    $dnRc = Get-ChatqReplyConfig
                    switch ([string]$In.op) {
                        'down' {
                            $dnRes = [System.Collections.Generic.List[object]]::new()
                            for ($i = 0; $i -lt 1 + [int](Get-NvHas $In 'again'); $i++) {
                                if ($i -gt 0) { Set-NvClock ([datetime]::Parse([string]$In.now, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).AddMinutes([int]$In.again).ToString('o')) }
                                # a body is changed as it is sent: each send gets its own
                                $dnSend = @{}
                                if (Get-NvHas $In 'count') { $dnSend['Count'] = [string]$In.count }
                                if (Get-NvHas $In 'noFallback') { $dnSend['NoFallback'] = [bool]$In.noFallback }
                                $r = Send-ChatqDown $dnRc ([string]$In.did) (ConvertTo-NvDownOrdered $In.body) @dnSend
                                $dnOne = [ordered]@{ ok = [bool]$r.Ok; error = $(if ($r.Error) { ([string]$r.Error) -replace '\d+ characters sealed', 'N characters sealed' } else { $null }); attached = [bool]$r.Attached; cut = [int]$r.Cut; bytesMatch = [bool]($r.Ok -and $dnCalls.Count -gt 0 -and $r.Bytes -eq ([string]$dnCalls[$dnCalls.Count - 1].body).Length) }
                                if ($r.Kept) { $dnOne['kept'] = $true }
                                if ($r.Spent) { $dnOne['spent'] = $true }
                                $dnRes.Add($dnOne)
                            }
                            $dnAns['returned'] = if ($dnRes.Count -eq 1) { $dnRes[0] } else { $dnRes.ToArray() }
                        }
                        'count' {
                            $dnRes = foreach ($k in @($In.kinds)) { [bool](Add-ChatqDownCount $dnRc ([string]$k)) }
                            $dnAns['returned'] = @($dnRes)
                        }
                        'text' {
                            $dnArgs = @{}
                            if ($In.again) { $dnArgs['Again'] = $true }
                            $dnR = Send-ChatqReplyText $dnRc ([string]$In.aid) ([string]$In.event) $dnJob @dnArgs
                            $dnAns['returned'] = [bool]$dnR
                            $dnAns['why'] = if ($script:ChatqReplyTextWhy) { [string]$script:ChatqReplyTextWhy } else { $null }
                        }
                        'update' {
                            $dnReply = [pscustomobject]@{ Aid = [string]$In.reply.aid; Link = $(if (Get-NvHas $In.reply 'link') { [string]$In.reply.link } else { 'stale' }); UsageKind = [string]$In.reply.usageKind; Card = [string]$In.reply.card; Status = [string]$In.reply.status }
                            Update-ChatqReplyFull $dnRc $dnReply ([string]$In.event) $dnJob
                            $dnNowS = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
                            $dnAns['link'] = [regex]::Replace($dnReply.Link, '(?<=&o=)(\d+)', { param($m) if ([math]::Abs([int64]$m.Value - $dnNowS) -lt 300) { 'NOW' } else { $m.Value } })
                        }
                        default { throw "no such op: $($In.op)" }
                    }
                }
            }
        }
    }
    finally { $script:ChatqDownSeam = $null }
    if ([string]$In.op -ne 'count') {
        # each message opened as the page does, the real clock's ts as now
        $dnMaster = (Get-ChatqReplyConfig).Master
        $dnOut = foreach ($c in $dnCalls) {
            $o = Unprotect-ChatqDownMessage ([string]$c.body) $dnMaster ([string]$c.headers['X-Title'])
            $c.body = if ($o.Ok) {
                $p = Read-NvJson $o.Json
                if ($p.PSObject.Properties['ts'] -and $p.ts -is [ValueType] -and [math]::Abs([int64]$p.ts - $dnNow) -lt 300000) { $p.ts = 'now' }
                $p
            }
            else { [ordered]@{ unreadable = [string]$o.Error } }
            $c
        }
        $dnAns['calls'] = @($dnOut)
    }
    $dnAns['file'] = Get-NvDownFile $script:ChatqReplyPath
    $dnAns['log'] = Get-NvDownLog (Join-Path $script:ChatqLogDir 'replies.log')
    $dnAns['watch'] = @(foreach ($w in $dnWatch) { $w -replace '\d+ characters sealed', 'N characters sealed' })
    return $dnAns
}
