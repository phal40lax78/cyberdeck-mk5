# tests/vectors/overlay-text.ps1: native/vectors/overlay-text.json, what
# each open chat said last, as the overlay reads it from its transcript
# (native/overlay/collect/src/tail.rs and text.rs). Five kinds of case:
# - tail: a transcript made from a recipe, read by Find-ChatTailRecords
#   with a From, a Budget and -Mode; the answer is every field it returns;
# - line: one reader on one text - Read-ClaudePrompt, Read-ClaudeSlashCommand,
#   Test-ChatNoise, Get-ChatSlug, Get-ChatLastStamp (as epoch ms),
#   Get-ChatLastMode, Get-ChatLineStamp, Get-ChatJsonLines;
# - update: a scripted run of Update-ChatOverlayText over a transcript that
#   is written, grows, shrinks, goes and comes back, with its sidecar and
#   the clock moved; the answer is the chat's entry after each update;
# - find: Find-ChatOverlayTranscript over a made Claude home. files lists
#   what is made under projects: {dir} a folder holding <sid>.jsonl ('@' is
#   the cwd's own folder, '@<cwd>' another cwd's), {dir, name} another file
#   there, {dir, plain} a plain file; noProjects leaves projects out. The
#   answer is the path under the home, or null;
# - findpath: Find-ChatTranscriptPath over that home and a made
#   data/chat-index.csv. index lists its rows: {dir, group} a folder
#   (<case>/out/<dir>, or the home's projects/<dir> with at = 'home') holding
#   <sid>.jsonl, absent = $true for none, group '@' the cwd's slug, provider,
#   rowCwd. The answer is the path under the case's folder, or null.
# A transcript recipe is a list of items: a string is a line (an LF, or
# input.eol, after it); {fill: n} a system record padded with n 'z's,
# {fill: n, mode: m} that with a permissionMode after the pad; {pad: n} a
# tool_result user record of n 'y's; {repeat: k, line: s} k copies of a
# line; {hex: h} raw bytes and {open: s} a line with no end, both as is.
# Every case runs in Korea Standard Time (or the zone it names) and en-US.

function Get-NvOverlayTextBytes($Items, [string]$Eol) {
    # a recipe's bytes
    $ms = New-Object System.IO.MemoryStream
    $u8 = $script:NvUtf8
    $put = { param([string]$s) $b = $u8.GetBytes($s); $ms.Write($b, 0, $b.Length) }
    if (-not $Eol) { $Eol = "`n" }
    foreach ($it in @($Items)) {
        if ($it -is [string]) { & $put ($it + $Eol); continue }
        if (Get-NvHas $it 'hex') { $b = ConvertFrom-NvHex ([string]$it.hex); $ms.Write($b, 0, $b.Length); continue }
        if (Get-NvHas $it 'open') { & $put ([string]$it.open); continue }
        if (Get-NvHas $it 'pad') { & $put ('{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"' + ('y' * [int]$it.pad) + '"}]}}' + $Eol); continue }
        if (Get-NvHas $it 'repeat') { for ($i = 0; $i -lt [int]$it.repeat; $i++) { & $put ([string]$it.line + $Eol) }; continue }
        if (Get-NvHas $it 'fill') {
            $m = if (Get-NvHas $it 'mode') { ',"permissionMode":"' + [string]$it.mode + '"' } else { '' }
            & $put ('{"type":"system","pad":"' + ('z' * [int]$it.fill) + '"' + $m + '}' + $Eol)
            continue
        }
        throw "an item of no known kind: $(ConvertTo-NvJson $it -Compress)"
    }
    return , $ms.ToArray()
}

function Use-NvOverlayTextZone($In, [scriptblock]$Block) {
    $id = if (Get-NvHas $In 'zone') { [string]$In.zone.id } else { 'Korea Standard Time' }
    Use-NvCulture 'en-US' { Use-NvTimeZone $id $Block }
}

# deterministic records, as Claude Code writes them (by hand: 5.1's
# ConvertTo-Json would escape the angle brackets)
function Get-NvOverlayTextStamp([string]$At) { if ($At) { ',"timestamp":"' + $At + '"' } else { '' } }
function Get-NvOverlayTextUser([string]$Text, [string]$At = '', [string]$More = '') { '{"type":"user","message":{"role":"user","content":"' + $Text + '"},"uuid":"u"' + (Get-NvOverlayTextStamp $At) + $More + '}' }
function Get-NvOverlayTextReply([string]$At = '') { '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}' + (Get-NvOverlayTextStamp $At) + '}' }
function Get-NvOverlayTextLast([string]$Text) { '{"type":"last-prompt","lastPrompt":"' + $Text + '","sessionId":"x"}' }
function Get-NvOverlayTextTitle([string]$Text) { '{"type":"ai-title","aiTitle":"' + $Text + '","sessionId":"x"}' }
function Get-NvOverlayTextTail { '{"type":"system","subtype":"turn_duration","durationMs":1234}' }
function Get-NvOverlayTextQueue([string]$Op, [string]$At) { '{"type":"queue-operation","operation":"' + $Op + '","timestamp":"' + $At + '","sessionId":"x"}' }
function Get-NvOverlayTextCommand([string]$Name, [string]$Rest = '', [string]$At = '') { '{"type":"user","message":{"role":"user","content":"<command-name>/' + $Name + '</command-name>\n            <command-message>' + $Name + '</command-message>\n            <command-args>' + $Rest + '</command-args>"},"uuid":"c"' + (Get-NvOverlayTextStamp $At) + '}' }

function New-NvOverlayTextTail([string]$Name, $Lines, [hashtable]$More) {
    $in = [ordered]@{ kind = 'tail'; lines = @($Lines); from = 0; budget = 16777216; mode = $false }
    if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $in[$k] = $More[$k] } }
    [ordered]@{ name = "tail: $Name"; input = $in }
}

function New-NvOverlayTextLine([string]$Fn, [string]$Name, [string]$Text, [hashtable]$More) {
    $in = [ordered]@{ kind = 'line'; fn = $Fn; text = $Text }
    # sorted: pwsh 7 seeds string hashes per process, so a hashtable's key
    # order differs run to run, and with it the input both editions share
    if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $in[$k] = $More[$k] } }
    [ordered]@{ name = "$($Fn): $Name"; input = $in }
}

function New-NvOverlayTextUpdate([string]$Name, [string]$Cwd, $Steps, [hashtable]$More) {
    $in = [ordered]@{ kind = 'update'; sid = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a01'; cwd = $Cwd; clock = '2026-10-15T03:00:00Z'; steps = @($Steps) }
    if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $in[$k] = $More[$k] } }
    [ordered]@{ name = "update: $Name"; input = $in }
}

function New-NvOverlayTextFind([string]$Name, [string]$Cwd, [string]$Sid, $Files, [hashtable]$More) {
    $in = [ordered]@{ kind = 'find'; cwd = $Cwd; sid = $Sid; files = @($Files) }
    if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $in[$k] = $More[$k] } }
    [ordered]@{ name = "find: $Name"; input = $in }
}

function New-NvOverlayTextFindPath([string]$Name, [string]$Cwd, [string]$Sid, $Files, $Index) {
    [ordered]@{ name = "findpath: $Name"; input = [ordered]@{ kind = 'findpath'; cwd = $Cwd; sid = $Sid; files = @($Files); index = @($Index) } }
}

function New-NvOverlayTextHome($In, [string]$Dir) {
    # a find case's Claude home under $Dir, with what its files list made
    $homeDir = Join-Path $Dir 'home'
    $root = Join-Path $homeDir 'projects'
    if (-not ((Get-NvHas $In 'noProjects') -and $In.noProjects)) { $null = New-Item -ItemType Directory -Path $root -Force }
    foreach ($f in @($In.files)) {
        $d = [string]$f.dir
        # '@' alone is the cwd's folder, '@<cwd>' another cwd's
        if ($d -eq '@') { $d = Get-ChatSlug ([string]$In.cwd) }
        elseif ($d.StartsWith('@')) { $d = Get-ChatSlug $d.Substring(1) }
        if ((Get-NvHas $f 'plain') -and $f.plain) { [IO.File]::WriteAllText((Join-Path $root $d), 'x'); continue }
        $fd = Join-Path $root $d
        $null = New-Item -ItemType Directory -Path $fd -Force
        $n = if (Get-NvHas $f 'name') { [string]$f.name } else { ([string]$In.sid) + '.jsonl' }
        [IO.File]::WriteAllText((Join-Path $fd $n), '{}')
    }
    return $homeDir
}

function Write-NvOverlayTextIndex($In, [string]$Dir, [string]$HomeDir) {
    # data/chat-index.csv with a row for each of the case's index: where
    # 'home' is a folder of the home's projects, else of <case>/out; group
    # '@' is the cwd's slug, rowCwd the row's Cwd column; the folder holds
    # the id's file unless absent
    $q = { param([string]$s) '"' + $s.Replace('"', '""') + '"' }
    $csv = [System.Text.StringBuilder]::new()
    [void]$csv.Append('"Provider","Path","Size","Mtime","Id","Title","Titled","Group","Hidden","When","First","Last","Cwd","NoCwd"' + "`r`n")
    foreach ($r in @($In.index)) {
        $base = if ((Get-NvHas $r 'at') -and $r.at -eq 'home') { Join-Path $HomeDir 'projects' } else { Join-Path $Dir 'out' }
        $fd = Join-Path $base ([string]$r.dir)
        $path = Join-Path $fd (([string]$In.sid) + '.jsonl')
        if (-not ((Get-NvHas $r 'absent') -and $r.absent)) {
            $null = New-Item -ItemType Directory -Path $fd -Force
            [IO.File]::WriteAllText($path, '{}')
        }
        $group = if ([string]$r.group -eq '@') { Get-ChatSlug ([string]$In.cwd) } else { [string]$r.group }
        $provider = if (Get-NvHas $r 'provider') { [string]$r.provider } else { 'claude' }
        $rowCwd = if (Get-NvHas $r 'rowCwd') { [string]$r.rowCwd } else { '' }
        [void]$csv.Append((@($provider, $path, '1', '1', ([string]$In.sid), 't', 't', $group, 'False', '', '', '', $rowCwd, 'False' | ForEach-Object { & $q $_ }) -join ',') + "`r`n")
    }
    [IO.File]::WriteAllBytes($script:ChatIndexPath, $script:NvUtf8.GetBytes($csv.ToString()))
}

function Get-NvOverlayTextRefreshBlock {
    # the cycle's text part, $order to the prune, as the function has it
    $text = (Get-Command Invoke-ChatOverlayCycle).Definition
    $m = [regex]::Match($text, '(?s)\$order = @\(\$live \| Sort-Object.*?foreach \(\$k in @\(\$Ctx\.Text\.Keys\)\) \{ if \(-not \$open\[\$k\]\) \{ \$Ctx\.Text\.Remove\(\$k\) \} \}')
    if (-not $m.Success) { throw 'the text part of Invoke-ChatOverlayCycle is not where this generator looks' }
    return [scriptblock]::Create($m.Value)
}

function New-NvOverlayTextRefresh([string]$Name, $Live, $Tabs, $Text, $Missing, [long]$Elapsed = 0) {
    [ordered]@{ name = "refresh: $Name"; input = [ordered]@{ kind = 'refresh'; live = @($Live); tabs = @($Tabs); text = @($Text); missing = @($Missing); elapsed = $Elapsed } }
}

function Get-NvOverlayTextSorted($Keys) {
    $k = [string[]]@($Keys)
    [Array]::Sort($k, [StringComparer]::Ordinal)
    return , @($k)
}

function Get-NvOverlayTextEntry($Ctx, [string]$Sid, [string]$HomeDir) {
    $st = $Ctx.Text[$Sid]
    $path = if ($st.Path) { ([string]$st.Path).Substring($HomeDir.Length + 1).Replace('\', '/') } else { $null }
    $mt = if ($st.Mtime) { [DateTimeOffset]::new($st.Mtime).ToUnixTimeMilliseconds() } else { $null }
    return [ordered]@{
        path = $path; len = [int64]$st.Len; lineEnd = [int64]$st.LineEnd; prompt = $st.Prompt; promptKind = $st.PromptKind; last = $st.Last
        commandAt = $st.CommandAt; pending = $st.Pending; aiTitle = $st.AiTitle; customTitle = $st.CustomTitle; sidecar = $st.Sidecar; first = $st.First
        mtime = $mt; typedAt = $st.TypedAt; mode = $st.Mode; activeAt = $st.ActiveAt; missing = [bool]$Ctx.Missing.ContainsKey($Sid)
    }
}

Register-NvVector -Name 'overlay-text' -About 'What each open chat said last: Find-ChatTailRecords over transcript recipes (every field), the line readers it uses (Read-ClaudePrompt, Read-ClaudeSlashCommand, Test-ChatNoise, Get-ChatSlug, Get-ChatLastStamp, Get-ChatLastMode, Get-ChatLineStamp, Get-ChatJsonLines), and Update-ChatOverlayText run over a transcript as it is written, grows, shrinks and goes, the entry after each update' -Cases {
    $user = { param($t, $at = '', $more = '') Get-NvOverlayTextUser $t $at $more }
    $reply = { param($at = '') Get-NvOverlayTextReply $at }
    $last = { param($t) Get-NvOverlayTextLast $t }
    $title = { param($t) Get-NvOverlayTextTitle $t }
    $tail = Get-NvOverlayTextTail
    $t1 = '2026-10-15T01:00:00.1234567Z'
    $t2 = '2026-10-15T01:00:30.5000000Z'
    $t3 = '2026-10-15T01:01:00.9999999Z'
    $t4 = '2026-10-15T02:30:00.0000000Z'

    # --- tail ----------------------------------------------------------
    $o1 = @((& $user 'the very first ask'), (& $reply), [ordered]@{ pad = 3000000 }, (& $user 'fix the loader'), (& $reply), (& $last 'fix the loader'), (& $title 'Loader fixes'), $tail, $tail, $tail)
    New-NvOverlayTextTail 'the newest prompt and title from the last 256 KB of a 3 MB chat' $o1
    $o2 = @((& $user 'a prompt from before the pad'), (& $reply), [ordered]@{ pad = 3000000 }, (& $title 'Deep chat'), $tail)
    New-NvOverlayTextTail 'read back past a 3 MB line' $o2
    New-NvOverlayTextTail 'a 1 MB budget stops it, keeping the title' $o2 @{ budget = 1048576 }
    New-NvOverlayTextTail 'a 262144 budget reads one block' $o2 @{ budget = 262144 }
    New-NvOverlayTextTail 'a last-prompt that is machinery falls back to the real prompt' @((& $user 'the real ask'), (& $reply), (& $last '<command-name>/compact</command-name>'), (& $title 'Noisy chat'), $tail)
    $hg = (U '\uD55C\uAE00') * 300
    $lead = '{"type":"last-prompt","lastPrompt":"'
    $lpLine = $lead + $hg + '","sessionId":"x"}'
    $ttLine = & $title 'Boundary'
    $u8 = $script:NvUtf8
    $fill = 262144 - ($u8.GetByteCount($lpLine) + 1 - ($u8.GetByteCount($lead) + 1)) - ($u8.GetByteCount($ttLine) + 1)
    New-NvOverlayTextTail 'a UTF-8 character cut by the block edge is put back together' @((& $user 'earlier'), (& $reply), $lpLine, $ttLine, [ordered]@{ fill = ($fill - 27) })
    $q = Get-NvOverlayTextQueue 'enqueue' $t2
    $dq = Get-NvOverlayTextQueue 'dequeue' $t2
    $o9 = @((& $user 'continue' $t1), (& $reply $t1), (& $last 'continue'), (& $title 'Compacting chat'), $tail, $q, $dq)
    New-NvOverlayTextTail 'what a running command took off the queue is pending' $o9
    $after = @((& $last 'continue'), (& $title 'Compacting chat'), '{"type":"system","subtype":"compact_boundary","content":"Conversation compacted"}',
        '{"type":"user","isCompactSummary":true,"isVisibleInTranscriptOnly":true,"message":{"role":"user","content":"This session is being continued from a previous conversation."}}',
        '{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>Caveat: the messages below were generated by the user</local-command-caveat>"}}',
        (Get-NvOverlayTextCommand 'compact' '' $t3), '{"type":"user","message":{"role":"user","content":"<local-command-stdout>Compacted </local-command-stdout>"}}',
        (& $last 'continue'), (& $title 'Compacting chat'), $tail, [ordered]@{ fill = 100000 })
    New-NvOverlayTextTail 'once it ends, the command is the newest thing sent' (@($o9) + @($after))
    New-NvOverlayTextTail 'a prompt after a command wins, After set' @((& $user 'first'), (Get-NvOverlayTextCommand 'model' 'opus[1m]' $t1), (& $user 'after the switch' $t2), (& $reply), (& $last 'after the switch'), (& $title 'Switched'), $tail)
    New-NvOverlayTextTail 'a command typed, its message tag first and marked typed (2.1.334), is the newest thing sent, past five skills the model loads' (@((& $user 'push' $t1), (& $reply), (& $last 'push'), (& $title 'Typed command'),
        ('{"type":"user","message":{"role":"user","content":"<command-message>clean-thread</command-message>\n<command-name>/clean-thread</command-name>"},"origin":{"kind":"human"},"uuid":"c","timestamp":"' + $t2 + '"}'),
        '{"type":"user","isMeta":true,"message":{"role":"user","content":[{"type":"text","text":"Base directory for this skill: C:\\x"}]}}', (& $last 'push')) +
        @(1..5 | ForEach-Object { '{"type":"user","isMeta":true,"message":{"role":"user","content":"<command-message>workflow-authoring</command-message>\n<command-name>workflow-authoring</command-name>"}}' }) + @($tail))
    New-NvOverlayTextTail 'ActiveAt is the newest timestamp, not the records after with none' @((& $user 'old ask' $t1), (& $reply $t2), (& $last 'old ask'), (& $title 'Old chat'), $tail, '{"type":"cost-state","sessionId":"x"}')
    New-NvOverlayTextTail 'a first block with no LF: LineEnd is its start' @((& $user 'before' $t1), (& $title 'T'), [ordered]@{ open = ('{"type":"system","pad":"' + ('z' * 300000)) })
    New-NvOverlayTextTail 'a line over 256 KB inside a block is skipped' @((& $user 'before' $t1), (& $title 'Skipped'), [ordered]@{ fill = 600000 }, $tail)
    $straddle = @((& $user 'first' $t1 ',"permissionMode":"default"'), (& $last 'first'), (& $title 'Straddle'), [ordered]@{ fill = 500000 }, [ordered]@{ fill = 900000; mode = 'plan' }, $tail)
    New-NvOverlayTextTail 'a 900 KB line across one block edge is kept: its mode' $straddle @{ mode = $true }
    New-NvOverlayTextTail 'the same, not asking for the mode' $straddle
    New-NvOverlayTextTail 'a last line still being written: its time and its user record count' @((& $user 'a' $t1), (& $reply $t2), (& $last 'a'), (& $title 'Partial'), [ordered]@{ open = ('{"type":"user","message":{"role":"user","content":"typing"},"timestamp":"' + $t3 + '"') })
    $deep = @((& $user 'oldest' $t1), [ordered]@{ fill = 300000 }, (& $user 'first' $t2), (Get-NvOverlayTextCommand 'compact' '' $t3), (& $user 'typed after' $t4), [ordered]@{ repeat = 70; line = '{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"yy"}]}}' }, (& $title 'Far'))
    New-NvOverlayTextTail 'a prompt after the command past 64 tries: the next block is read' $deep
    New-NvOverlayTextTail 'tries run out: 9 noisy last-prompts, two empty titles' @((& $user 'real'), (& $title 'Good'), (& $title ''), (& $title ' '), [ordered]@{ repeat = 9; line = (& $last '<x>') })
    $moded = @((& $user 'a' $t1 ',"permissionMode":"plan"'), [ordered]@{ fill = 400000 }, (& $last 'a'), (& $title 'Mode'))
    New-NvOverlayTextTail '-Mode reads on past the prompt' $moded @{ mode = $true }
    New-NvOverlayTextTail 'without -Mode it stops at prompt and title' $moded
    New-NvOverlayTextTail 'a compaction summary is no prompt' @((& $user 'real ask' $t1), '{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"summary text"},"timestamp":"' + $t2 + '"}', (& $title 'Compacted'))
    New-NvOverlayTextTail 'ISO stamps as prompt, last prompt and title' @((& $user '2026-10-15T01:02:03Z' $t1), (& $last '2026-10-15T01:02:03Z'), (& $title '2026-10-15T01:02:03+05:00'), '{"type":"custom-title","customTitle":"2026-10-15T01:02:03","sessionId":"x"}')
    New-NvOverlayTextTail 'a TimeStamp key in another case' @((& $user 'a' $t1), '{"type":"queue-operation","operation":"dequeue","TimeStamp":"' + $t2 + '"}', (& $title 'Case'))
    New-NvOverlayTextTail 'CRLF line ends' @((& $user 'a' $t1), (& $reply $t2), (& $last 'a'), (& $title 'Crlf'), (Get-NvOverlayTextQueue 'enqueue' $t3), (Get-NvOverlayTextQueue 'dequeue' $t3)) @{ eol = "`r`n" }
    New-NvOverlayTextTail 'CRLF line ends, a command' @((& $user 'a' $t1), (Get-NvOverlayTextCommand 'compact' '' $t2), (& $last 'a'), (& $title 'Crlf')) @{ eol = "`r`n" }
    $pac = [ordered]@{ id = 'Pacific Standard Time'; before = -420; after = -480; at = '2026-11-01T09:00:00Z' }
    New-NvOverlayTextTail 'times in the hour DST repeats' @((& $user 'a' '2026-11-01T08:30:00.0000000Z'), (& $reply '2026-11-01T08:40:00Z'), (& $last 'a'), (& $title 'Dst'), (Get-NvOverlayTextQueue 'dequeue' '2026-11-01T09:30:00.0000000Z')) @{ zone = $pac }
    New-NvOverlayTextTail 'ISO stamps on each side of a DST change: the offset at each date' @((& $user '2026-07-01T12:00:00Z' $t1), (& $last '2026-07-01T12:00:00Z'), (& $title '2026-12-01T12:00:00+00:00'), '{"type":"custom-title","customTitle":"2026-12-01T12:00:00-03:00","sessionId":"x"}') @{ zone = $pac }
    New-NvOverlayTextTail 'a BOM, bad bytes, and a character cut at the end' @(
        [ordered]@{ hex = ('efbbbf' + (ConvertTo-NvHex ($u8.GetBytes((& $user 'bom first' $t1) + "`n")))) },
        [ordered]@{ hex = ((ConvertTo-NvHex ($u8.GetBytes('{"type":"last-prompt","lastPrompt":"a'))) + 'e080' + 'c0af' + 'eda080' + (ConvertTo-NvHex ($u8.GetBytes('b","sessionId":"x"}' + "`n")))) },
        (& $title 'Bytes'),
        [ordered]@{ hex = ((ConvertTo-NvHex ($u8.GetBytes('{"type":"last-prompt","lastPrompt":"'))) + 'ed95') })
    New-NvOverlayTextTail 'an empty file' @()
    New-NvOverlayTextTail 'no file' @() @{ missing = $true }
    $grown = @((& $user 'old' $t1), (& $last 'old'), (& $title 'Grown'), (& $user 'new' $t2), (& $reply $t3))
    $fromAt = $u8.GetByteCount((& $user 'old' $t1) + "`n" + (& $last 'old') + "`n" + (& $title 'Grown') + "`n")
    New-NvOverlayTextTail 'from a line end: only what follows' $grown @{ from = $fromAt }
    New-NvOverlayTextTail 'from inside a line' $grown @{ from = ($fromAt - 5) }
    New-NvOverlayTextTail 'a slash command whose prompt follows on the last line' @((& $user 'a' $t1), (Get-NvOverlayTextCommand 'clear' '' $t2), [ordered]@{ open = (& $user 'b' $t3) })
    New-NvOverlayTextTail 'odd records: type true, a list of one, duplicate names' @(
        '{"type":true,"message":{"role":"user","content":"type is true"}}',
        '[{"type":"last-prompt","lastPrompt":"in a list"}]',
        '{"type":"ai-title","aiTitle":"one","AITITLE":"two"}',
        '{"type":"ai-title","aiTitle":["x","y"]}')

    # --- line ----------------------------------------------------------
    $ws = U '  a\tb\u0085c\u00a0d\u3000e\u200bf\ufeffg\u180eh\u2028i  '
    $esc = { param($s) ($s -replace '\\', '\\' -replace '"', '\"' -replace "`t", '\t') }
    foreach ($c in @(
            @('a plain prompt', (& $user 'fix  the   loader')),
            @('white space of every kind', ('{"type":"user","message":{"content":"' + (& $esc $ws) + '"}}')),
            @('a list of parts', '{"type":"user","message":{"content":[{"type":"text","text":"one"},{"type":"image","source":{}},{"type":"TEXT","text":"two"},{"type":"text"},{"type":"text","text":5},{"type":"text","text":["p","q"]},"str",{"type":["text"],"text":"three"}]}}'),
            @('a list of nothing typed', '{"type":"user","message":{"content":[{"type":"image"}]}}'),
            @('meta', '{"type":"user","isMeta":true,"message":{"content":"x"}}'),
            @('meta in other case', '{"type":"user","ISMETA":TRUE,"message":{"content":"x"}}'),
            @('a tool result', '{"type":"user","message":{"content":[{"type":"tool_result","content":"x"}]}}'),
            @('a system reminder in any case', '{"type":"user","message":{"content":"see System-Reminder here"}}'),
            @('a long s reminder', ('{"type":"user","message":{"content":"' + (U '\u017Fystem-reminder') + '"}}')),
            @('a dotless i reminder', ('{"type":"user","message":{"content":"' + (U 'system-rem\u0131nder') + '"}}')),
            @('a dotted I meta', ('{"type":"user","' + (U '\u0130') + 'sMeta":true,"message":{"content":"x"}}')),
            @('command output', '{"type":"user","message":{"content":"<local-command-stdout>x</local-command-stdout>"}}'),
            @('a caveat', '{"type":"user","message":{"content":"Caveat: generated"}}'),
            @('an interruption', '{"type":"user","message":{"content":"[request INTERRUPTED by user]"}}'),
            @('USER in capitals', '{"type":"USER","message":{"content":"shouted"}}'),
            @('an assistant', '{"type":"assistant","message":{"content":"x"}}'),
            @('type true', '{"type":true,"message":{"content":"bool type"}}'),
            @('type false', '{"type":false,"message":{"content":"x"}}'),
            @('type a list', '{"type":["user"],"message":{"content":"listed"}}'),
            @('type a list of two', '{"type":["user","x"],"message":{"content":"two types"}}'),
            @('content a number', '{"type":"user","message":{"content":5}}'),
            @('message a string', '{"type":"user","message":"x"}'),
            @('not JSON', '{"type":"user","message":{"content":"x"'),
            @('names twice by case', '{"type":"user","Type":"user","message":{"content":"x"}}'),
            @('a soft hyphen before <', ('{"type":"user","message":{"content":"' + (U '\u00ad') + '<x>"}}')),
            @('a zero-width space before <', ('{"type":"user","message":{"content":"' + (U '\u200b') + '<x>"}}')),
            @('a NUL before <', '{"type":"user","message":{"content":"\u0000<x>"}}'),
            @('an ISO stamp', '{"type":"user","message":{"content":"2026-10-15T01:02:03Z"}}'),
            @('an ISO stamp part', '{"type":"user","message":{"content":[{"type":"text","text":"2026-10-15T01:02:03Z"}]}}'),
            @('a /Date', '{"type":"user","message":{"content":"\/Date(1760490123000)\/"}}'),
            @('only white space', '{"type":"user","message":{"content":"   "}}'),
            @('single quotes', "{'type':'user','message':{'content':'quoted'}}"),
            @('a comment', '{"type":"user",/* c */"message":{"content":"commented"}}'),
            @('a BOM before it', ((U '\ufeff') + '{"type":"user","message":{"content":"bom"}}')))) {
        New-NvOverlayTextLine 'prompt' $c[0] $c[1]
    }
    foreach ($c in @(
            @('a command with args', (Get-NvOverlayTextCommand 'model' 'opus[1m]')),
            @('no args', (Get-NvOverlayTextCommand 'compact')),
            @('args of white space runs', (Get-NvOverlayTextCommand 'x' '  a \n  b  ')),
            @('tags in capitals', '{"type":"user","message":{"content":"<COMMAND-NAME>/Loud</COMMAND-NAME><COMMAND-ARGS>it</COMMAND-ARGS>"}}'),
            @('a name padded', '{"type":"user","message":{"content":"<command-name> /compact </command-name>"}}'),
            @('a skill', '{"type":"user","message":{"role":"user","content":"<command-message>workflow-authoring</command-message>\n<command-name>workflow-authoring</command-name>"}}'),
            @('meta', '{"type":"user","isMeta":true,"message":{"content":"<command-name>/x</command-name>"}}'),
            @('content a list', '{"type":"user","message":{"content":[{"type":"text","text":"<command-name>/x</command-name>"}]}}'),
            @('an assistant', '{"type":"assistant","message":{"content":"<command-name>/x</command-name>"}}'),
            @('a name with a slash only', '{"type":"user","message":{"content":"<command-name>/</command-name><command-name>/y</command-name>"}}'),
            @('two args tags', '{"type":"user","message":{"content":"<command-name>/a</command-name><command-args>1</command-args><command-args>2</command-args>"}}'))) {
        New-NvOverlayTextLine 'slash' $c[0] $c[1]
    }
    foreach ($c in @(
            @('<', '<x'), @('Caveat', 'Caveat: x'), @('caveat in lower case', 'caveat: x'), @('a space before <', ' <x'),
            @('a soft hyphen before <', (U '\u00ad<x')), @('a zero-width space before <', (U '\u200b<x')), @('a zero-width joiner before <', (U '\u200d<x')),
            @('a BOM before <', (U '\ufeff<x')), @('a NUL before <', (U '\u0000<x')), @('a soft hyphen in Caveat', (U 'Ca\u00adveat')),
            @('a combining mark after <', (U '<\u0301x')), @('a reminder', 'x SYSTEM-reminder y'), @('an interruption', '[Request interrupted'),
            @('an interruption shouted', '[REQUEST interrupted'), @('an interruption inside', 'x[Request interrupted'), @('a long s', (U '\u017Fystem-reminder')),
            @('a dotless i', (U 'system-rem\u0131nder')), @('a dotted I', (U 'SYSTEM-REM\u0130NDER')), @('nothing', ''), @('words', 'just words'))) {
        New-NvOverlayTextLine 'noise' $c[0] $c[1]
    }
    foreach ($c in @(
            @('a Windows path', 'D:\work\proj'), @('a drive root', 'C:\'), @('a drive', 'C:'), @('a drive root with /', 'C:/'), @('a slash after', 'D:\p\'),
            @('two after', 'D:\p\/'), @('a POSIX path', '/home/u/p'), @('root', '/'), @('an emoji', ('D:\p\' + (U '\ud83d\ude00'))), @('a Kelvin sign', ('D:\' + (U '\u212A') + 'elvin')),
            @('a dotted I', ('D:\' + (U '\u0130') + 'x')), @('a long s', ('D:\' + (U '\u017F') + 'x')), @('a dotless i', ('D:\' + (U '\u0131') + 'x')), @('an e acute', ('D:\caf' + (U '\u00e9'))),
            @('a Kelvin drive', ((U '\u212A') + ':\')), @('a digit drive', '1:\'), @('Hangul', ('D:\' + (U '\uD55C\uAE00'))), @('a soft hyphen alone', ((U '\u00ad') + '\')))) {
        New-NvOverlayTextLine 'slug' $c[0] $c[1]
    }
    foreach ($c in @(
            @('one', '{"timestamp":"2026-10-15T01:02:03.123Z"}'),
            @('the last of two', ('{"timestamp":"2026-10-15T01:02:03Z"}' + "`n" + '{"timestamp":"2026-10-15T01:05:00Z"}')),
            @('the last does not parse', ('{"timestamp":"2026-10-15T01:02:03Z"}' + "`n" + '{"timestamp":"soon"}')),
            @('no zone', '{"timestamp":"2026-10-15T01:02:03"}'),
            @('an offset', '{"timestamp":"2026-10-15T01:02:03+05:30"}'),
            @('spaced', '{"timestamp" : "2026-10-15T01:02:03Z"}'),
            @('another case', '{"TimeStamp":"2026-10-15T01:02:03Z"}'),
            @('seven digits', '{"timestamp":"2026-10-15T01:02:03.9999999Z"}'),
            @('a date only', '{"timestamp":"2026-10-15"}'),
            @('empty', '{"timestamp":""}'),
            @('none', '{"type":"x"}'))) {
        New-NvOverlayTextLine 'lastStamp' $c[0] $c[1]
    }
    foreach ($c in @(
            @('one', '{"permissionMode":"plan"}'), @('the last of two', '{"permissionMode":"plan"} {"permissionMode":"acceptEdits"}'),
            @('a last with a dash', '{"permissionMode":"plan"} {"permissionMode":"bypass-x"}'), @('spaced', '{"permissionMode" : "default"}'),
            @('another case', '{"PermissionMode":"plan"}'), @('none', '{}'))) {
        New-NvOverlayTextLine 'lastMode' $c[0] $c[1]
    }
    $two = '{"a":1,"timestamp":"2026-10-15T01:00:00Z"}' + "`n" + '{"b":2,"TimeStamp":"2026-10-15T01:00:01Z","timestamp":"2026-10-15T01:00:02Z"}' + "`n" + '{"c":3}'
    $crlf = $two -replace "`n", "`r`n"
    New-NvOverlayTextLine 'lineStamp' 'the first line' $two @{ at = 0 }
    New-NvOverlayTextLine 'lineStamp' 'the first stamp of a line, any case' $two @{ at = ($two.IndexOf([char]10) + 1) }
    New-NvOverlayTextLine 'lineStamp' 'a line with none' $two @{ at = ($two.LastIndexOf([char]10) + 1) }
    New-NvOverlayTextLine 'lineStamp' 'CRLF' $crlf @{ at = ($crlf.IndexOf([char]10) + 1) }
    New-NvOverlayTextLine 'lineStamp' 'CRLF, a line with none' $crlf @{ at = ($crlf.LastIndexOf([char]10) + 1) }
    $jl = @('{"type":"user","message":{"content":[{"type":"tool_result"}]}}', '{"type":"user","isMeta":true}', '{"type":"assistant"}', '{"type":"user","n":1}',
        '{"type":"user","n":2,"x":"System-Reminder"}', '{"type":"user","n":3}', '{"type":"user","n":4}', '{"type":"user","n":5}', '{"type":"user","n":6}') -join "`n"
    New-NvOverlayTextLine 'jsonLines' 'four, past the skipped' $jl @{ marker = '"type":"user"'; count = 4 }
    New-NvOverlayTextLine 'jsonLines' 'CRLF' ($jl -replace "`n", "`r`n") @{ marker = '"type":"user"'; count = 4 }
    New-NvOverlayTextLine 'jsonLines' 'no marker' $jl @{ marker = '"type":"nothing"'; count = 4 }

    # --- update --------------------------------------------------------
    $cwd = 'D:\work\projO'
    $w = { param($lines, [hashtable]$more) $s = [ordered]@{ op = 'write'; lines = @($lines) }; if ($more) { foreach ($k in $more.Keys) { $s[$k] = $more[$k] } }; $s }
    $a = { param($lines) [ordered]@{ op = 'append'; lines = @($lines) } }
    $up = { param($status = $null, $tab = $false) $s = [ordered]@{ op = 'update' }; if ($status) { $s['status'] = $status }; if ($tab) { $s['tab'] = $true }; $s }
    $clock = { param($at) [ordered]@{ op = 'clock'; at = $at } }
    $o9u = @((& $user 'continue' $t1), (& $reply $t1), (& $last 'continue'), (& $title 'Compacting chat'), $tail, $q, $dq)
    New-NvOverlayTextUpdate 'a command: pending, settled, kept, then replaced' $cwd @(
        (& $w $o9u), (& $up 'busy'),
        (& $a @((Get-NvOverlayTextQueue 'enqueue' $t3))), (& $up 'busy'),
        (& $a $after), (& $up 'busy'),
        (& $a @((& $last 'continue'), $tail)), (& $up),
        (& $a @((& $user 'continue' $t4), (& $reply), (& $last 'continue'), $tail)), (& $up),
        (& $a @((& $user 'next ask'), (& $reply), (& $last 'next ask'), $tail)), (& $up))
    New-NvOverlayTextUpdate 'a command read alone stays as the old last-prompt follows' $cwd @(
        (& $w @((& $user 'continue' $t1), (& $reply), (& $last 'continue'), (& $title 'Command chat'), $tail)), (& $up),
        (& $a @((Get-NvOverlayTextCommand 'compact' '' $t2), '{"type":"user","message":{"role":"user","content":"<local-command-stdout>Compacted </local-command-stdout>"}}')), (& $up),
        (& $a @((& $last 'continue'), $tail)), (& $up))
    New-NvOverlayTextUpdate 'the keep rule compares Last without case' $cwd @(
        (& $w @((& $user 'Continue' $t1), (& $reply), (& $last 'Continue'), (& $title 'Case chat'))), (& $up),
        (& $a @((Get-NvOverlayTextCommand 'compact' '' $t2))), (& $up),
        (& $a @((& $last 'continue'))), (& $up))
    $cut = Get-NvOverlayTextLast 'second ask'
    New-NvOverlayTextUpdate 'a line still being written is taken whole by the next read' $cwd @(
        (& $w @((& $user 'first ask'), (& $reply), (& $last 'first ask'), (& $title 'Cut chat'), $tail)), (& $up),
        (& $a @([ordered]@{ open = $cut.Substring(0, 20) })), (& $up),
        (& $a @([ordered]@{ open = ($cut.Substring(20) + "`n") })), (& $up))
    New-NvOverlayTextUpdate 'ActiveAt stays as reopening writes records with no time' $cwd @(
        (& $w @((& $user 'old ask' $t1), (& $reply $t2), (& $last 'old ask'), (& $title 'Old chat'), $tail)), (& $up),
        (& $a @((& $last 'old ask'), '{"type":"cost-state","sessionId":"x"}', '{"type":"mode","mode":"normal","sessionId":"x"}')), (& $up))
    New-NvOverlayTextUpdate 'no transcript yet: looked for every 30 s, every 2 s at work' $cwd @(
        (& $up 'idle'), (& $w @((& $user 'first prompt'), (& $last 'first prompt'))), (& $clock '2026-10-15T03:00:03Z'), (& $up 'idle'),
        (& $up 'Busy'), (& $clock '2026-10-15T03:00:04Z'), (& $up 'busy'))
    New-NvOverlayTextUpdate 'a tab: 30 s whatever it does' $cwd @(
        (& $up $null $true), (& $w @((& $user 'tab prompt'), (& $last 'tab prompt'))), (& $clock '2026-10-15T03:00:29.9000000Z'), (& $up $null $true),
        (& $clock '2026-10-15T03:00:30Z'), (& $up $null $true))
    New-NvOverlayTextUpdate 'a transcript that shrank is read afresh' $cwd @(
        (& $w @((& $user 'one' $t1), (& $reply $t2), (& $last 'one'), (& $title 'Long title'), '{"type":"x","permissionMode":"plan"}', [ordered]@{ fill = 1000 })), (& $up),
        (& $w @((& $user 'two'), (& $last 'two'))), (& $up))
    New-NvOverlayTextUpdate 'the same length again is not read' $cwd @(
        (& $w @((& $user 'aaa'), (& $last 'aaa'), (& $title 'Same'))), (& $up),
        (& $w @((& $user 'bbb'), (& $last 'bbb'), (& $title 'Same'))), (& $up))
    New-NvOverlayTextUpdate 'grown past 8 MB: read from 8 MB before the end' $cwd @(
        (& $w @((& $user 'small' $t1), (& $last 'small'), (& $title 'Big'), '{"x":1,"permissionMode":"plan"}')), (& $up),
        (& $a @([ordered]@{ fill = 8500000 }, (& $user 'after the pad' $t2))), (& $up))
    New-NvOverlayTextUpdate 'a sidecar: with a BOM, without the name, empty, bad, a stamp' $cwd @(
        (& $w @((& $user 'side'), (& $last 'side'), (& $title 'Auto'))),
        [ordered]@{ op = 'sidecar'; hex = ('efbbbf' + (ConvertTo-NvHex ($u8.GetBytes('{"customTitle":"Renamed  in\tpanel"}')))) }, (& $up),
        [ordered]@{ op = 'sidecar'; text = '{"other":1}' }, (& $a @($tail)), (& $up),
        [ordered]@{ op = 'sidecar'; text = '{"customTitle":"Back"}' }, (& $a @($tail)), (& $up),
        [ordered]@{ op = 'sidecar'; text = '' }, (& $a @($tail)), (& $up),
        [ordered]@{ op = 'sidecar'; text = '{"customTitle":"Back"}' }, (& $a @($tail)), (& $up),
        [ordered]@{ op = 'sidecar'; text = '  ' }, (& $a @($tail)), (& $up),
        [ordered]@{ op = 'sidecar'; text = '{"customTitle":' }, (& $a @($tail)), (& $up),
        [ordered]@{ op = 'sidecar'; text = '{"CUSTOMTITLE":7}' }, (& $a @($tail)), (& $up),
        [ordered]@{ op = 'sidecar'; text = '{"customTitle":"2026-10-15T01:02:03Z"}' }, (& $a @($tail)), (& $up))
    New-NvOverlayTextUpdate 'the first prompt, past noise, while nothing titles the chat' $cwd @(
        (& $w @('{"type":"user","message":{"content":[{"type":"tool_result","content":"x"}]}}',
            '{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>Caveat: x</local-command-caveat>"}}',
            (Get-NvOverlayTextCommand 'clear'), (& $user 'the real first'), (& $user 'the second'), (& $last 'the second'))), (& $up),
        (& $a @((& $title 'Titled now'))), (& $up))
    New-NvOverlayTextUpdate 'the first prompt can be a compaction summary' $cwd @(
        (& $w @('{"type":"user","isCompactSummary":true,"message":{"role":"user","content":"This session is being continued"}}', (& $user 'later'))), (& $up))
    New-NvOverlayTextUpdate 'a slug that misses: the folder scan finds it' 'D:\Work\Elsewhere' @(
        [ordered]@{ op = 'write'; dir = 'zz-other'; lines = @((& $user 'scanned'), (& $last 'scanned'), (& $title 'Scan')) }, (& $up))
    New-NvOverlayTextUpdate 'deleted, then back' $cwd @(
        (& $w @((& $user 'here' $t1), (& $last 'here'), (& $title 'Gone'))), (& $up),
        [ordered]@{ op = 'delete' }, (& $up), (& $clock '2026-10-15T03:00:31Z'),
        (& $w @((& $user 'back'), (& $last 'back'))), (& $up))
    New-NvOverlayTextUpdate 'a CRLF transcript' $cwd @(
        (& $w @((& $user 'first' $t1), (Get-NvOverlayTextCommand 'compact' '' $t2), (& $user 'second' $t3), (Get-NvOverlayTextQueue 'dequeue' $t4)) @{ eol = "`r`n" }), (& $up 'busy'))
    New-NvOverlayTextUpdate 'TypedAt is the newest typed, kept' $cwd @(
        (& $w @((& $user 'a' $t3), (& $last 'a'), (& $title 'Typed'))), (& $up),
        (& $a @((& $user 'b' $t1), (& $last 'b'))), (& $up),
        (& $a @((Get-NvOverlayTextCommand 'x' '' $t4))), (& $up))

    # --- refresh -------------------------------------------------------
    $lv = { param($sid, $status, $at, $cwd = 'D:\work\p') $o = [ordered]@{ sid = $sid; status = $status; cwd = $cwd }; if ($null -ne $at) { $o['updatedAt'] = $at }; $o }
    $tb = { param($sid, $cwd = 'D:\work\tab') [ordered]@{ sid = $sid; cwd = $cwd } }
    New-NvOverlayTextRefresh 'the ones at work first, then UpdatedAt newest first' @(
        (& $lv 'a' 'idle' 9), (& $lv 'b' 'busy' 1), (& $lv 'c' 'waiting' 2), (& $lv 'd' 'idle' 5), (& $lv 'e' 'idle' $null),
        (& $lv 'f' 'idle' '3.5'), (& $lv 'g' 'BUSY' 0)) @() @() @()
    New-NvOverlayTextRefresh 'the first entry per session wins, case-blind' @(
        (& $lv 'X' 'busy' 1 'D:\one'), (& $lv 'x' 'idle' 9 'D:\two'), (& $lv 'Y' 'idle' 4 'D:\three'), (& $lv 'y' 'idle' 6 'D:\four')) @() @() @()
    New-NvOverlayTextRefresh 'tabs only when not already open, with no Status; Text pruned, Missing kept' @((& $lv 'a' 'idle' 1)) @(
        (& $tb 'A'), (& $tb 't1'), (& $tb 'T1' 'D:\again'), (& $tb 't2')) @('old', 'T1', 'a') @('gone', 'a')
    $sl = @((& $lv 'a' 'busy' 2), (& $lv 'b' 'idle' 1))
    $st = @((& $tb 'c'), (& $tb 'd'))
    New-NvOverlayTextRefresh 'past the slice, only a chat never read' $sl $st @('A', 'c', 'zz') @('b', 'zz') 400
    New-NvOverlayTextRefresh 'at the slice, 250 ms is not past it' $sl $st @('A', 'c', 'zz') @('b', 'zz') 250
    # a Codex job's watch tab has no Claude transcript: no read, no missing mark, and its text
    # (a stale one) is pruned as a closed chat's; a Claude tab of a job is read as any
    $cxt = { param($sid, $provider) $o = & $tb $sid; $o['provider'] = $provider; $o }
    New-NvOverlayTextRefresh 'a Codex tab is not read, nor kept; a claude tab and one with no provider are' @((& $lv 'a' 'idle' 1)) @(
        (& $cxt 'cx1' 'codex'), (& $cxt 'cl1' 'claude'), (& $tb 'pl1'), (& $cxt 'a' 'codex')) @('cx1', 'cl1', 'a') @('cx1', 'cx2')

    # --- find ----------------------------------------------------------
    $fsid = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a02'
    $mine = [ordered]@{ dir = '@' }
    New-NvOverlayTextFind 'a cwd with spaces' 'D:\Work\My Project' $fsid @($mine)
    New-NvOverlayTextFind 'a cwd with dots' 'D:\Work\my.project.v2' $fsid @($mine)
    New-NvOverlayTextFind 'a cwd with non-ASCII' ('D:\Work\' + (U '\uD55C\uAE00') + ' caf' + (U '\u00E9')) $fsid @($mine)
    New-NvOverlayTextFind 'a drive root' 'D:\' $fsid @($mine)
    New-NvOverlayTextFind 'a UNC cwd' '\\server\share\proj' $fsid @($mine)
    New-NvOverlayTextFind 'a sid file in other case' 'D:\Work\p' ($fsid.ToUpperInvariant()) @($mine)
    New-NvOverlayTextFind 'two cwds that munge to one folder' 'D:\a b' $fsid @([ordered]@{ dir = '@D:\a.b' })
    New-NvOverlayTextFind 'the cwd folder wins over another with the file' 'D:\Work\p' $fsid @([ordered]@{ dir = 'aa-other' }, $mine)
    New-NvOverlayTextFind 'a slug that misses: the first folder with the file' 'D:\Work\p' $fsid @([ordered]@{ dir = 'zz-last' }, [ordered]@{ dir = 'bb-second' }, [ordered]@{ dir = 'aa-first' })
    New-NvOverlayTextFind 'a folder without the file, and another file there' 'D:\Work\p' $fsid @([ordered]@{ dir = 'aa-x'; name = 'other.jsonl' }, [ordered]@{ dir = 'bb-y' })
    New-NvOverlayTextFind 'no cwd: the folder scan' '' $fsid @([ordered]@{ dir = 'cc-any' })
    New-NvOverlayTextFind 'no file anywhere' 'D:\Work\p' $fsid @([ordered]@{ dir = 'aa-x'; name = 'other.jsonl' })
    New-NvOverlayTextFind 'a plain file in projects is no folder to search' 'D:\Work\p' $fsid @([ordered]@{ dir = 'aa-x'; plain = $true })
    New-NvOverlayTextFind 'no projects folder' 'D:\Work\p' $fsid @() @{ noProjects = $true }
    New-NvOverlayTextFind 'a projects folder with nothing in it' 'D:\Work\p' $fsid @()

    # --- findpath: Find-ChatTranscriptPath, the index's folders first ------
    # a row's `at` is 'home' (a folder of the home's projects) or out (of
    # <case>/out); group '@' is the cwd's slug
    $fp = 'D:\Work\p'
    New-NvOverlayTextFindPath 'only the index finds it: a folder outside the home' $fp $fsid @() @([ordered]@{ dir = 'renamed'; group = '@' })
    New-NvOverlayTextFindPath 'the index names the folder, though another of the home has it first' $fp $fsid @([ordered]@{ dir = 'aa-other' }) @([ordered]@{ at = 'home'; dir = 'zz-mine'; group = '@' })
    New-NvOverlayTextFindPath 'no index: the folder scan, as find' $fp $fsid @([ordered]@{ dir = 'aa-first' }) @()
    New-NvOverlayTextFindPath 'the cwd folder with no row of the project in the index' $fp $fsid @($mine) @([ordered]@{ dir = 'else'; group = 'D--Other' })
    New-NvOverlayTextFindPath 'a row of another project is no folder to look in' $fp $fsid @() @([ordered]@{ dir = 'else'; group = 'D--Other' }, [ordered]@{ dir = 'mine'; group = '@'; absent = $true })
    New-NvOverlayTextFindPath 'no row of the project: every row is used' $fp $fsid @() @([ordered]@{ dir = 'else'; group = 'D--Other' })
    New-NvOverlayTextFindPath 'a folder of the project and the cwd folder both hold it: the first sorted' $fp $fsid @($mine) @([ordered]@{ dir = 'renamed'; group = '@' })
    New-NvOverlayTextFindPath 'a row in the project by its group, in other case' $fp $fsid @() @([ordered]@{ dir = 'renamed'; group = (Get-ChatSlug $fp).ToLowerInvariant() })
    New-NvOverlayTextFindPath 'a Codex row is in the project by its whole folder' $fp $fsid @() @([ordered]@{ dir = 'codex'; provider = 'codex'; group = 'other'; rowCwd = 'd:/work/p/' }, [ordered]@{ dir = 'else'; group = 'D--Other' })
    New-NvOverlayTextFindPath 'a Codex row of another folder is not' $fp $fsid @() @([ordered]@{ dir = 'codex'; provider = 'codex'; group = 'p'; rowCwd = 'D:\Work\q' }, [ordered]@{ dir = 'mine'; group = '@'; absent = $true })
    New-NvOverlayTextFindPath 'a Copilot row is in the project by the folder leaf' $fp $fsid @() @([ordered]@{ dir = 'copilot'; provider = 'copilot'; group = 'p' }, [ordered]@{ dir = 'else'; group = 'D--Other' })
    New-NvOverlayTextFindPath 'a drive root cwd' 'D:\' $fsid @() @([ordered]@{ dir = 'renamed'; group = 'D-' })
    New-NvOverlayTextFindPath 'nothing anywhere' $fp $fsid @() @([ordered]@{ dir = 'renamed'; group = '@'; absent = $true })
} -Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'tail' {
            $dir = Enter-NvData $Name
            $p = Join-Path $dir 't.jsonl'
            if (-not ((Get-NvHas $In 'missing') -and $In.missing)) {
                $eol = if (Get-NvHas $In 'eol') { [string]$In.eol } else { '' }
                [IO.File]::WriteAllBytes($p, (Get-NvOverlayTextBytes $In.lines $eol))
            }
            $r = Use-NvOverlayTextZone $In { Find-ChatTailRecords $p -From ([int64]$In.from) -Budget ([int64]$In.budget) -Mode:([bool]$In.mode) }
            return [ordered]@{
                prompt = $r.Prompt; promptKind = $r.PromptKind; last = $r.Last; after = [bool]$r.After; userAt = $r.UserAt; commandAt = $r.CommandAt
                pending = $r.Pending; settled = [bool]$r.Settled; activeAt = $r.ActiveAt; aiTitle = $r.AiTitle; customTitle = $r.CustomTitle; mode = $r.Mode
                length = [int64]$r.Length; lineEnd = [int64]$r.LineEnd; scanned = [int64]$r.Scanned
            }
        }
        'line' {
            $t = [string]$In.text
            return Use-NvOverlayTextZone $In {
                switch ([string]$In.fn) {
                    'prompt' { Read-ClaudePrompt $t }
                    'slash' { Read-ClaudeSlashCommand $t }
                    'noise' { [bool](Test-ChatNoise $t) }
                    'slug' { Get-ChatSlug $t }
                    'lastStamp' { $d = Get-ChatLastStamp $t; if ($d) { ConvertTo-ChatOverlayMs $d } else { $null } }
                    'lastMode' { Get-ChatLastMode $t }
                    'lineStamp' { Get-ChatLineStamp $t ([int]$In.at) }
                    'jsonLines' { $l = Get-ChatJsonLines $t ([string]$In.marker) ([int]$In.count); , @($l) }
                }
            }
        }
        'update' {
            $dir = Enter-NvData $Name
            $homeDir = Join-Path $dir 'home'
            $null = New-Item -ItemType Directory -Path (Join-Path $homeDir 'projects') -Force
            $sid = [string]$In.sid
            $ctx = @{ ClaudeHome = $homeDir; Text = @{}; Missing = @{} }
            $out = New-Object System.Collections.Generic.List[object]
            Use-NvOverlayTextZone $In {
                Use-NvClock ([string]$In.clock) {
                    $file = $null
                    foreach ($s in @($In.steps)) {
                        $now = (Get-Date).ToUniversalTime()
                        switch ([string]$s.op) {
                            'write' {
                                $folder = if (Get-NvHas $s 'dir') { [string]$s.dir } else { Get-ChatSlug ([string]$In.cwd) }
                                $fd = Join-Path (Join-Path $homeDir 'projects') $folder
                                $null = New-Item -ItemType Directory -Path $fd -Force
                                $file = Join-Path $fd "$sid.jsonl"
                                $eol = if (Get-NvHas $s 'eol') { [string]$s.eol } else { '' }
                                [IO.File]::WriteAllBytes($file, (Get-NvOverlayTextBytes $s.lines $eol))
                                [IO.File]::SetLastWriteTimeUtc($file, $now)
                            }
                            'append' {
                                $b = Get-NvOverlayTextBytes $s.lines ''
                                $fs = [IO.File]::Open($file, 'Append', 'Write')
                                try { $fs.Write($b, 0, $b.Length) } finally { $fs.Dispose() }
                                [IO.File]::SetLastWriteTimeUtc($file, $now)
                            }
                            'delete' { Remove-Item -LiteralPath $file -Force }
                            'sidecar' {
                                $sd = Join-Path (Split-Path -Parent $file) $sid
                                $null = New-Item -ItemType Directory -Path $sd -Force
                                $b = if (Get-NvHas $s 'hex') { ConvertFrom-NvHex ([string]$s.hex) } else { , $script:NvUtf8.GetBytes([string]$s.text) }
                                [IO.File]::WriteAllBytes((Join-Path $sd 'custom-title.json'), $b)
                            }
                            'clock' { Set-NvClock ([string]$s.at) }
                            'update' {
                                $st = if (Get-NvHas $s 'status') { [string]$s.status } else { $null }
                                $sess = if ((Get-NvHas $s 'tab') -and $s.tab) { [pscustomobject]@{ SessionId = $sid; Cwd = [string]$In.cwd; Label = 'tab' } }
                                else { [pscustomobject]@{ SessionId = $sid; Cwd = [string]$In.cwd; Status = $st } }
                                $e = $null
                                try { Update-ChatOverlayText $ctx $sess } catch { $e = $true }
                                $ent = Get-NvOverlayTextEntry $ctx $sid $homeDir
                                if ($e) { $ent['error'] = $true }
                                [void]$out.Add($ent)
                            }
                        }
                    }
                }
            }
            return , $out.ToArray()
        }
        'find' {
            $dir = Enter-NvData $Name
            $homeDir = New-NvOverlayTextHome $In $dir
            $p = Use-NvOverlayTextZone $In { Find-ChatOverlayTranscript $homeDir ([string]$In.cwd) ([string]$In.sid) }
            if ($p) { return ([string]$p).Substring($homeDir.Length + 1).Replace('\', '/') }
            return $null
        }
        'findpath' {
            # the path is under the case's folder, not its home: an index row
            # may name a folder outside it
            $dir = Enter-NvData $Name
            $homeDir = New-NvOverlayTextHome $In $dir
            Write-NvOverlayTextIndex $In $dir $homeDir
            $wasHome = $script:ChatClaudeHome
            $script:ChatIndexStamp = $null
            $script:ChatIndexCache = $null
            $script:ChatClaudeHome = $homeDir
            try { $p = Use-NvOverlayTextZone $In { Find-ChatTranscriptPath ([string]$In.sid) ([string]$In.cwd) $homeDir } }
            finally { $script:ChatClaudeHome = $wasHome; $script:ChatIndexStamp = $null }
            if ($p) { return ([string]$p).Substring($dir.Length + 1).Replace('\', '/') }
            return $null
        }
        'refresh' {
            # the real block, with Update-ChatOverlayText a stand-in that
            # logs each read, and the tabs as read 0 s ago
            $block = Get-NvOverlayTextRefreshBlock
            return & {
                $calls = New-Object System.Collections.Generic.List[object]
                function Update-ChatOverlayText($C, $S) { [void]$calls.Add([ordered]@{ sid = [string]$S.SessionId; cwd = [string]$S.Cwd; status = $S.Status }) }
                $live = @(@($In.live) | Where-Object { $_ } | ForEach-Object {
                        $o = [pscustomobject]@{ SessionId = [string]$_.sid; Cwd = [string]$_.cwd; Status = [string]$_.status; UpdatedAt = $null }
                        if (Get-NvHas $_ 'updatedAt') { $o.UpdatedAt = $_.updatedAt }
                        $o
                    })
                $now = Get-Date
                $Ctx = @{ Text = @{}; Missing = @{}; TabsAt = $now
                    Tabs = @(@($In.tabs) | Where-Object { $_ } | ForEach-Object { [pscustomobject]@{ SessionId = [string]$_.sid; Cwd = [string]$_.cwd; Label = 'tab'; Window = ''; HostPid = 0; Provider = [string](Get-ChatField $_ 'provider') } })
                }
                foreach ($k in @($In.text)) { if ($k) { $Ctx.Text[[string]$k] = @{ Len = 1 } } }
                foreach ($k in @($In.missing)) { if ($k) { $Ctx.Missing[[string]$k] = $now } }
                $sw = [pscustomobject]@{ ElapsedMilliseconds = [long]$In.elapsed }
                $err = $null
                . $block
                [ordered]@{ reads = @($calls.ToArray()); text = (Get-NvOverlayTextSorted $Ctx.Text.Keys); missing = (Get-NvOverlayTextSorted $Ctx.Missing.Keys) }
            }
        }
    }
}
