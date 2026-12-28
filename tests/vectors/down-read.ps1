# tests/vectors/down-read.ps1: native/vectors/down-read.json, what the
# phone's board reads of a chat: Get-ChatqTurnText with -From, -SkipSummary
# and -End, Get-ChatqEarlierText (src/phone-down.ps1), and the read and
# earlier acts of Invoke-ChatqCompose (src/phone-board.ps1) up to their send.
# native/crates/chatq-send/tests/down_read_vectors.rs checks
# chatq_send::down against it. Loaded by tests\vectors.ps1.

function New-NvReadUser([string]$Text, [string]$More) {
    return '{"type":"user",' + $More + '"message":{"role":"user","content":"' + $Text + '"}}'
}

function New-NvReadSay([string]$Text, [string]$More) {
    return '{"type":"assistant",' + $More + '"message":{"model":"m","content":[{"type":"text","text":"' + $Text + '"}]}}'
}

function Get-NvReadChats {
    # one transcript a provider: an older turn, then the last one
    $ko = U '\uD55C\uAE00'
    $claude = @(
        (New-NvReadUser "first $ko")
        (New-NvReadSay 'one' '"timestamp":"2026-10-15T10:00:00Z",')
        '{"type":"system","subtype":"compact_boundary","content":"Conversation compacted","timestamp":"2026-10-15T10:01:00Z"}'
        (New-NvReadUser 'the summary' '"isCompactSummary":true,')
        (New-NvReadUser '<command-name>/model</command-name> <command-args>opus  4</command-args>')
        (New-NvReadUser '<local-command-stdout>ok</local-command-stdout>')
        (New-NvReadUser 'do it')
        '{"type":"assistant","timestamp":"2026-10-15T11:00:00Z","message":{"model":"m","content":[{"type":"tool_use","name":"Bash","input":{"command":"ls -l\nsecond"}},{"type":"text","text":"looking"}]}}'
        (New-NvReadUser 'after a mid-turn summary' '"isCompactSummary":true,')
        '{"type":"user","toolUseResult":{"questions":[{"question":"which?"}],"answers":{"which?":"the first"}},"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t"}]}}'
        (New-NvReadSay 'API Error: 529' '"isSidechain":true,')
        '{"type":"assistant","timestamp":"2026-10-15T11:30:00Z","message":{"model":"<synthetic>","content":[{"type":"text","text":"a limit"}]}}'
        (New-NvReadSay "done $ko" '"timestamp":"2026-10-15T11:59:30Z",')
    )
    $codex = @(
        '{"timestamp":"2026-10-15T09:00:00Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"first"}]}}'
        '{"timestamp":"2026-10-15T09:01:00Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"one"}]}}'
        '{"timestamp":"2026-10-15T10:00:00Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"go on"}]}}'
        '{"timestamp":"2026-10-15T10:01:00Z","type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"command\":[\"rg\",\"x\"]}"}}'
        '{"timestamp":"2026-10-15T10:02:00Z","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"two"}]}}'
    )
    $agy = @(
        '{"type":"USER_INPUT","content":"<USER_REQUEST>\nfirst\n</USER_REQUEST>"}'
        '{"type":"PLANNER_RESPONSE","content":"one","created_at":"2026-10-15T09:00:00Z"}'
        '{"type":"USER_INPUT","content":"<USER_REQUEST>\ngo on\n</USER_REQUEST>"}'
        '{"type":"PLANNER_RESPONSE","content":"two","tool_calls":[{"name":"run","args":{"CommandLine":"\"ls\""}}],"created_at":"2026-10-15T10:00:00Z"}'
    )
    $copilot = @(
        '{"type":"user.message","data":{"content":"first"},"timestamp":"2026-10-15T09:00:00Z"}'
        '{"type":"assistant.message","data":{"content":"one"},"timestamp":"2026-10-15T09:01:00Z"}'
        '{"type":"user.message","data":{"content":"go on"},"timestamp":"2026-10-15T10:00:00Z"}'
        '{"type":"tool.execution_start","data":{"toolName":"shell","arguments":{"command":"ls"}},"timestamp":"2026-10-15T10:01:00Z"}'
        '{"type":"assistant.message","data":{"content":"two"},"timestamp":"2026-10-15T10:02:00Z"}'
    )
    return [ordered]@{ claude = $claude; codex = $codex; antigravity = $agy; copilotcli = $copilot }
}

function Write-NvReadFile([string]$Path, $Lines) {
    # its lines, each with its \n; Ends is where each ends, the next's start
    New-ChatqDir (Split-Path -Parent $Path)
    $ms = New-Object System.IO.MemoryStream
    $ends = @(foreach ($l in @($Lines)) {
            $b = $script:NvUtf8.GetBytes([string]$l + "`n")
            $ms.Write($b, 0, $b.Length)
            $ms.Length
        })
    [System.IO.File]::WriteAllBytes($Path, $ms.ToArray())
    return , $ends
}

function ConvertTo-NvReadParts($Parts) {
    return , @(foreach ($p in @($Parts)) { [ordered]@{ t = [string]$p.t; s = [string]$p.s } })
}

# an offset in a case: -1 and 0 and past-the-end as written, "L<n>" the end of
# line n (from 1) with "+k" bytes added
function Get-NvReadOffset($Want, $Ends) {
    if ([string]$Want -match '^L(\d+)([+-]\d+)?$') { return [int64]$Ends[[int]$Matches[1] - 1] + [int64]$Matches[2] }
    return [int64]$Want
}

Register-NvVector -Name 'down-read' -About ('What the phone board reads of a chat (src/phone-down.ps1), of a file of lines each ending in \n. ' +
    'op turn: Get-ChatqTurnText -From with max, skipSummary and end. op earlier: Get-ChatqEarlierText from before, with max, window and cap. ' +
    'op act: the read or earlier of Invoke-ChatqCompose (src/phone-board.ps1) over a claude or copilotcli chat named by a pick (len: the alert''s; alert: an alert''s id named it; ' +
    'pickPath: another file): what it says, the body sent less ref and ts, and the len the pick keeps. An offset "L3+1" is one byte past line 3''s end. ' +
    'long is a line of that many letters put before the others. Zone is KST. Rust: chatq_send::down') -Cases {
    $chats = Get-NvReadChats
    foreach ($who in $chats.Keys) {
        foreach ($c in @(@('', 30000, $false, 0), @(' cut', 6, $false, 0), @(' skipping summaries', 30000, $true, 0), @(' as of a line', 30000, $false, 'L2'), @(' as of past the file', 30000, $false, 'L4+999999'))) {
            [ordered]@{ name = "turn $who$($c[0])"; input = [ordered]@{ op = 'turn'; provider = $who; lines = @($chats[$who]); max = $c[1]; skipSummary = $c[2]; end = $c[3] } }
        }
        foreach ($c in @(@('all of it', 'L999', 30000, 8388608, 16777216), @('from a line', 'L3', 30000, 8388608, 16777216), @('to max', 'L999', 5, 8388608, 16777216), @('not a line start', 'L3+1', 30000, 8388608, 16777216), @('before the start', -1, 30000, 8388608, 16777216), @('past the end', 'L999+5', 30000, 8388608, 16777216), @('a small window', 'L999', 30000, 64, 4096))) {
            $before = [string]$c[1] -replace 'L999', "L$(@($chats[$who]).Count)"
            [ordered]@{ name = "earlier $who $($c[0])"; input = [ordered]@{ op = 'earlier'; provider = $who; lines = @($chats[$who]); before = $before; max = $c[2]; window = $c[3]; cap = $c[4] } }
        }
    }
    [ordered]@{ name = 'turn with no prompt'; input = [ordered]@{ op = 'turn'; provider = 'claude'; lines = @((New-NvReadSay 'alone')); max = 30000; skipSummary = $true; end = 0 } }
    [ordered]@{ name = 'turn of an unknown provider'; input = [ordered]@{ op = 'turn'; provider = 'other'; lines = @($chats['claude']); max = 30000; skipSummary = $false; end = 0 } }
    [ordered]@{ name = 'turn of nothing'; input = [ordered]@{ op = 'turn'; provider = 'claude'; lines = @(); max = 30000; skipSummary = $false; end = 0 } }
    [ordered]@{ name = 'earlier past a line too long'; input = [ordered]@{ op = 'earlier'; provider = 'claude'; lines = @((New-NvReadUser 'first'), 'x', (New-NvReadUser 'last')); long = 300; before = 'L2'; max = 30000; window = 64; cap = 128 } }

    $claude = @($chats['claude'])
    $act = {
        param([string]$Name, [string]$Act, $More)
        $in = [ordered]@{ op = 'act'; act = $Act; provider = 'claude'; lines = $claude; max = 30000; full = $true; from = $null; alert = $false; len = $null; pickPath = $false }
        if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
        [ordered]@{ name = "act $Name"; input = $in }
    }
    & $act 'read' 'read'
    & $act 'read, a length from before' 'read' ([ordered]@{ len = 7 })
    & $act 'read, the handle on another file' 'read' ([ordered]@{ len = 7; pickPath = $true })
    & $act 'read, whole answers off' 'read' ([ordered]@{ full = $false })
    & $act 'read, the chat gone' 'read' ([ordered]@{ lines = $null })
    & $act 'read, no answer yet' 'read' ([ordered]@{ lines = @((New-NvReadUser 'hello')) })
    & $act 'read copilot' 'read' ([ordered]@{ provider = 'copilotcli'; lines = @($chats['copilotcli']) })
    & $act 'earlier' 'earlier' ([ordered]@{ from = 'L7' })
    & $act 'earlier, from -1 by a board handle' 'earlier' ([ordered]@{ from = -1 })
    & $act 'earlier, from as text' 'earlier' ([ordered]@{ from = 'text' })
    & $act 'earlier, from a fraction' 'earlier' ([ordered]@{ from = 1.5 })
    & $act 'earlier, no line start' 'earlier' ([ordered]@{ from = 3 })
    & $act 'earlier, whole answers off' 'earlier' ([ordered]@{ full = $false; from = 'L7' })
    & $act 'earlier, the chat gone' 'earlier' ([ordered]@{ lines = $null; from = 1 })
    & $act 'earlier of an alert, first page' 'earlier' ([ordered]@{ alert = $true; from = -1 })
    & $act 'earlier of an alert, as of its len' 'earlier' ([ordered]@{ alert = $true; from = -1; len = 'L8' })
    & $act 'earlier of an alert, the file shorter' 'earlier' ([ordered]@{ alert = $true; from = -1; len = 'L13+999999' })
    & $act 'earlier of an alert, the first turn' 'earlier' ([ordered]@{ alert = $true; from = -1; len = 'L2' })
    & $act 'earlier of an alert, a later page' 'earlier' ([ordered]@{ alert = $true; from = 'L7' })
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData 'down-read'
    $sid = '0a1b2c3d-1111-2222-3333-444455556666'
    $who = [string]$In.provider
    $path = if ($who -eq 'copilotcli') { Join-Path $dir "$sid\events.jsonl" } else { Join-Path $dir "$sid.jsonl" }
    $lines = @($In.lines)
    if (Get-NvHas $In 'long') { $lines = @($lines[0], ('x' * [int]$In.long)) + @($lines | Select-Object -Skip 1) }
    $ends = if ($null -ne $In.lines) { Write-NvReadFile $path $lines } else { @() }
    $ans = $null
    Use-NvTimeZone 'Korea Standard Time' {
        switch ([string]$In.op) {
            'turn' {
                $t = Get-ChatqTurnText $path ([int]$In.max) -From -SkipSummary:([bool]$In.skipSummary) -End (Get-NvReadOffset $In.end $ends) -Provider $who
                if ($t) { $script:NvReadAns = [ordered]@{ parts = (ConvertTo-NvReadParts $t.Parts); cut = [int]$t.Cut; from = [int64]$t.From; at = $(if ($t.At) { $t.At.ToUniversalTime().ToString('o') } else { $null }) } }
                else { $script:NvReadAns = $null }
            }
            'earlier' {
                $e = Get-ChatqEarlierText $path (Get-NvReadOffset $In.before $ends) ([int]$In.max) -Window ([int64]$In.window) -Cap ([int64]$In.cap) -Provider $who
                if ($e) { $script:NvReadAns = [ordered]@{ parts = (ConvertTo-NvReadParts $e.Parts); cut = [int]$e.Cut; from = [int64]$e.From; top = [bool]$e.Top } }
                else { $script:NvReadAns = $null }
            }
            'act' {
                # these shadow the tool's own for what is called from here
                function Send-ChatqAlert { return $true }
                function Write-ChatqReplyLog { }
                function Send-ChatqComposeAck { param($Rc, $Cid, $Act, $Ok, $Say, $Seq) return $true }
                function Send-ChatqComposeDown { param($Rc, $Cid, $Body, $Kind) $script:NvReadBody = $Body; return [pscustomobject]@{ Ok = $true; Spent = $false; Error = $null } }
                $script:NvReadBody = $null
                $pickPath = if ($In.pickPath) { Join-Path $dir 'other.jsonl' } else { $path }
                $pick = [ordered]@{ kind = 'chat'; sessionId = $sid; provider = $who; path = $pickPath; cwd = $dir; home = $null; expires = '2099-01-01T00:00:00Z' }
                if ($In.alert) { $pick['alert'] = 'abcdefghij' }
                if ($null -ne $In.len) { $pick['len'] = Get-NvReadOffset $In.len $ends }
                # the handle means $pickPath, the row the chat's own file
                if ($In.pickPath) {
                    function Get-ChatqRowById { return [pscustomobject]@{ Provider = $who; Path = $path; Title = "first $(U '\uD55C\uAE00')"; Id = $sid } }
                }
                $payload = [ordered]@{ act = [string]$In.act; h = 'abcdef' }
                if ($null -ne $In.from) {
                    $payload['from'] = if ([string]$In.from -match '^L') { Get-NvReadOffset $In.from $ends } else { $In.from }
                }
                New-ChatqDir (Split-Path -Parent $script:ChatqReplyPath)
                [System.IO.File]::WriteAllText($script:ChatqReplyPath, (ConvertTo-NvJson ([ordered]@{ picks = [ordered]@{ abcdef = $pick } })), $script:NvUtf8)
                $rc = [pscustomobject]@{ Full = [bool]$In.full; FullMax = [int]$In.max; Hours = [double]12; MaxMode = $null; DownPerDay = 150; Keep = $null }
                $r = Invoke-ChatqCompose ([pscustomobject]$payload) $pick -Cid 'klmnopqrst' -Rc $rc -Raw 'x'
                $body = $null
                if ($script:NvReadBody) {
                    $body = [ordered]@{}
                    foreach ($k in @($script:NvReadBody.Keys)) {
                        if ($k -in 'ref', 'ts') { continue }
                        $body[$k] = if ($k -eq 'parts') { ConvertTo-NvReadParts $script:NvReadBody[$k] } else { $script:NvReadBody[$k] }
                    }
                }
                $saved = Read-NvJson ([System.IO.File]::ReadAllText($script:ChatqReplyPath))
                $kept = Get-ChatField $saved.picks.abcdef 'len'
                $script:NvReadAns = [ordered]@{ say = $(if ($body) { $null } else { [string]$r.Say }); body = $body; len = $(if ($null -ne $kept) { [int64]$kept } else { $null }) }
            }
        }
    }
    return $script:NvReadAns
}
