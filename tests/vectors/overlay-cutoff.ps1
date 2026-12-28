# tests/vectors/overlay-cutoff.ps1: native/vectors/overlay-cutoff.json, the
# overlay's cut-off look (native/overlay/collect/src/cutoff.rs): the chats the
# limit, or a 529, stopped mid-task. Five kinds of case, each in a zone
# (input.zone: its Windows id, and the offsets the Rust runner reads it by):
#
# - turn: Get-ChatqLastTurn of one transcript written from input.file -
#   {uuid, limit, overloaded, resetsMs, atMs, cwd} (and, where input.fields,
#   kind, text, stopReason: what the restart look reads), null, or {error} where a
#   value in the record cannot be cast ('cast') or is no time ('range').
# - title: the claude provider's Describe of one transcript - {title}.
# - scan: Get-ChatqCutOffChats over a Claude home of input.files, pass by
#   pass (input.passes: the pass's now, skip ids, files touched or removed
#   first); per pass the rows, the transcripts read, the cache's keys and the
#   error a throw gives (the rows then empty: the caller keeps its last).
#   Paths are the transcript's, from the projects folder, with '/'.
# - key: Get-ChatqCutKey of a row {id, limitUuid, atMs, atTicks}: atTicks, a
#   string, is the time to 100 ns where the row has it (else atMs stands).
# - keep: the 12 hours a row stays in Update-ChatOverlayData's list (that
#   filter is inline there; this repeats it with the clock pinned), as the
#   indexes of input.rows kept.
#
# Not pinned: a line that is a JSON list (5.1 reads its members as the
# record, 7 skips it), a timestamp that is a fraction such as 1.5 (a day of
# the year the clock is in), and a title file in UTF-16 (FUTURE_WORK.md
# "The cut-off look's edges").
#
# A file is lines joined by input eol (LF, or CRLF), with a final one, after
# a BOM when input.bom; a line is a string or a recipe {head, repeat, count,
# tail}. Times are UTC stamps; answers hold epoch ms.

function Get-NvCutoffKst { [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 } }
function Get-NvCutoffPacific { [ordered]@{ id = 'Pacific Standard Time'; change = '2026-11-01T09:00:00Z'; before = -420; after = -480 } }

function Get-NvCutoffMsg([string]$Content, [string]$Extra = '', [string]$Uuid = 'lim-1', [string]$At = '2026-10-19T10:00:00.000Z') {
    # a record carrying a message; Content, Extra are raw JSON
    $u = if ($Uuid) { ',"uuid":"' + $Uuid + '"' } else { '' }
    $t = if ($At) { ',"timestamp":"' + $At + '"' } else { '' }
    '{"type":"assistant"' + $u + $t + $Extra + ',"message":{"role":"assistant","content":' + $Content + '}}'
}
function Get-NvCutoffText([string]$S) { '[{"type":"text","text":"' + $S + '"}]' }
function Get-NvCutoffUser([string]$Text, [string]$Cwd = 'D:\\work\\proj', [string]$Extra = '') {
    '{"type":"user"' + $Extra + ',"cwd":"' + $Cwd + '","message":{"role":"user","content":"' + $Text + '"}}'
}
function Get-NvCutoffId([int]$N) { '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c{0:x4}' -f $N }

function New-NvCutoffFile([string]$Id, $Lines, [string]$Mtime, $Extra) {
    $f = [ordered]@{ id = $Id; lines = @($Lines); mtime = $Mtime }
    if ($Extra) { foreach ($k in $Extra.Keys) { $f[$k] = $Extra[$k] } }
    return $f
}

function Get-NvCutoffLine($L) {
    if ($L -is [string]) { return $L }
    return ([string]$L.head) + ([string]$L.repeat * [int]$L.count) + ([string]$L.tail)
}

function Get-NvCutoffPath([string]$Projects, $F) {
    $dirName = if ($F.PSObject.Properties['dir']) { [string]$F.dir } else { 'D--work-proj' }
    $name = if ($F.PSObject.Properties['name']) { [string]$F.name } else { "$($F.id).jsonl" }
    return (Join-Path (Join-Path $Projects $dirName) $name)
}

function Find-NvCutoffFile([string]$Projects, [string]$Id) {
    # the transcript of an id, in whichever project folder it was written
    return @(Get-ChildItem -LiteralPath $Projects -Recurse -File -Filter "$Id.jsonl")[0].FullName
}

function Write-NvCutoffFiles([string]$Projects, $Files) {
    $utf8 = New-Object System.Text.UTF8Encoding $false
    foreach ($f in @($Files)) {
        if ($null -eq $f) { continue }
        $p = Get-NvCutoffPath $Projects $f
        $dir = Split-Path $p -Parent
        $null = New-Item -ItemType Directory -Path $dir -Force
        if ($f.PSObject.Properties['isDir'] -and $f.isDir) { continue }
        $eol = if ($f.PSObject.Properties['eol']) { [string]$f.eol } else { "`n" }
        $text = if (@($f.lines).Count) { (@(@($f.lines) | ForEach-Object { Get-NvCutoffLine $_ }) -join $eol) + $eol } else { "" }
        if ($f.PSObject.Properties['noFinalEol'] -and $f.noFinalEol -and $text.EndsWith($eol)) { $text = $text.Substring(0, $text.Length - $eol.Length) }
        $bytes = $utf8.GetBytes($text)
        if ($f.PSObject.Properties['bom'] -and $f.bom) { $bytes = [byte[]](@(0xEF, 0xBB, 0xBF) + $bytes) }
        [IO.File]::WriteAllBytes($p, $bytes)
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
        if ($f.PSObject.Properties['sidecar']) {
            $sd = Join-Path $dir ([string]$f.id)
            $null = New-Item -ItemType Directory -Path $sd -Force
            [IO.File]::WriteAllText((Join-Path $sd 'custom-title.json'), [string]$f.sidecar, $utf8)
        }
    }
}

function Get-NvCutoffMs($When) {
    if ($null -eq $When) { return $null }
    return [int64](ConvertTo-ChatOverlayMs $When)
}

function Get-NvCutoffErr([string]$Message) {
    if ($Message -match '^Cannot convert') { return 'cast' }
    if ($Message -match 'Valid values are between') { return 'range' }
    return $Message
}

function Get-NvCutoffTitle($T) {
    # a title cut inside a surrogate pair goes as UTF-16 units
    if ($null -eq $T) { return [ordered]@{ title = $null } }
    $s = [string]$T
    if ($s -match '[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]') { return [ordered]@{ titleUnits = (ConvertTo-NvUnits $s) } }
    return [ordered]@{ title = $s }
}

function Get-NvCutoffRel([string]$Projects, [string]$Path) {
    return ($Path.Substring($Projects.Length).TrimStart('\', '/') -replace '\\', '/')
}

function ConvertTo-NvCutoffRow($R, [string]$Projects) {
    $row = [ordered]@{ id = [string]$R.Id; group = [string]$R.Group; atMs = (Get-NvCutoffMs $R.At); resetsMs = (Get-NvCutoffMs $R.ResetsAt)
        why = [string]$R.Why; atTicks = $(if ($R.At -is [datetime]) { [string]$R.At.ToUniversalTime().Ticks } else { $null }); path = (Get-NvCutoffRel $Projects ([string]$R.Path)); cwd = [string]$R.Cwd; limitUuid = [string]$R.LimitUuid }
    $t = Get-NvCutoffTitle $R.Title
    foreach ($k in $t.Keys) { $row[$k] = $t[$k] }
    return $row
}

Register-NvVector -Name 'overlay-cutoff' -About "The overlay's cut-off look: Get-ChatqLastTurn of one transcript, the claude Describe's title, Get-ChatqCutOffChats pass by pass (rows, reads, cache, errors), Get-ChatqCutKey and the 12-hour keep" -Cases {
    $kst = Get-NvCutoffKst
    $pac = Get-NvCutoffPacific
    $m0 = '2026-10-20T01:00:00Z'
    $id = Get-NvCutoffId 1
    $T = { param($s) Get-NvCutoffText $s }
    $M = { param($c, $x = '', $u = 'lim-1', $at = '2026-10-19T10:00:00.000Z') Get-NvCutoffMsg $c $x $u $at }
    $U = { param($t, $c = 'D:\\work\\proj', $x = '') Get-NvCutoffUser $t $c $x }
    $lim = ',"isApiErrorMessage":true,"error":"rate_limit"'
    $api = ',"isApiErrorMessage":true'
    $hit = & $T 'You''ve hit your limit'
    $limit1 = & $M $hit $lim
    $filler = { param($n) [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = $n; tail = '"}' } }
    $turn = { param($n, $lines, $extra, $zone = $kst, $mtime = $m0)
        [ordered]@{ name = "turn $n"; input = [ordered]@{ kind = 'turn'; zone = $zone; file = (New-NvCutoffFile $id @($lines) $mtime $extra) } } }
    # one record that carries Extra, with a limit text unless said
    $rec = { param($n, $x, $c = $hit, $zone = $kst) & $turn $n @((& $M $c $x)) $null $zone }

    # --- Get-ChatqLastTurn: what makes a limit ----------------------------
    & $turn 'a rate_limit error, the user line before it' @((& $U 'hello'), $limit1)
    & $rec 'limit text on an api error' $api (& $T 'You''ve hit your session limit')
    & $rec 'usage limit in capitals' $api (& $T 'USAGE LIMIT reached')
    & $rec 'Hit Your Weekly LIMIT, mixed case' $api (& $T 'Hit Your Weekly LIMIT')
    & $rec 'limit text without the api flag' '' $hit
    & $rec 'limit text with the api flag false' ',"isApiErrorMessage":false' $hit
    & $rec 'limit text, the flag a 1' ',"isApiErrorMessage":1' $hit
    & $rec 'limit text, the flag the word false' ',"isApiErrorMessage":"false"' $hit
    & $rec 'a no-break space is no space' $api (& $T 'hit\u00a0your limit')
    & $rec 'hit your .* limit does not cross a line' $api (& $T 'hit your\nlimit')
    & $rec 'usage limit across a line is still usage limit' $api (& $T 'usage limit\nsoon')
    & $rec 'the text in a string content' $api '"You''ve hit your limit"'
    & $rec 'the text in two parts, joined by a space' $api '[{"type":"text","text":"You''ve hit your"},{"type":"text","text":"limit"}]'
    & $rec 'parts of another type are not read' $api '[{"type":"tool_use","text":"hit your limit"},{"type":"text","text":"fine"}]'
    & $rec 'a part typed in capitals' $api '[{"type":"TEXT","text":"hit your limit"}]'
    & $rec 'no content' $api '""'
    & $rec 'error in capitals' ',"error":"RATE_LIMIT"' (& $T 'x')
    & $rec 'error padded' ',"error":" rate_limit"' (& $T 'x')
    & $rec 'error true' ',"error":true' (& $T 'x')
    & $rec 'error false' ',"error":false' (& $T 'x')
    & $rec 'error a number' ',"error":5' (& $T 'x')
    & $rec 'error a list holding the word' ',"error":["x","rate_limit"]' (& $T 'x')
    & $rec 'error a list of others' ',"error":["x","y"]' (& $T 'x')
    & $rec 'error an object' ',"error":{"a":1}' (& $T 'x')
    & $rec 'error null' ',"error":null' (& $T 'x')
    & $rec 'error twice, differing by case' ',"error":"x","ERROR":"rate_limit"' (& $T 'x')
    & $turn 'a plain reply is no cut-off' @((& $U 'hello'), (& $M (& $T 'done') ''))
    $note = { param($o = '{"kind":"task-notification"}') & $U '<task-notification>' 'D:\\work\\proj' (',"origin":' + $o) }
    & $turn 'a task-notification line after the limit message is passed over' @((& $U 'hello'), $limit1, (& $note))
    & $turn 'a task-notification line alone is no turn' @((& $note))
    $blob = { param($r, $c) '{"type":"api-request-blob","sessionId":"x","hash":"h","message":{"role":"' + $r + '","content":' + $c + '}}' }
    & $turn 'the request in flight after a message is passed over' @((& $U 'hello'), (& $blob 'assistant' (& $T 'earlier')), (& $blob 'user' (& $T 'hello')))
    & $turn 'the request in flight alone is no turn' @((& $blob 'user' (& $T 'hello')))
    & $turn 'a human origin after the limit message is a turn' @($limit1, (& $note '{"kind":"human"}'))

    # --- the 529 -----------------------------------------------------------
    foreach ($s in '529', '500', '499', '"529"', '499.4', '499.5', '500.5', '"0x1F4"', '"1e9"', 'true', '0', 'null', '"  "') {
        & $rec "status $s" "$api,""apiErrorStatus"":$s" (& $T 'oops')
    }
    & $rec 'status 0 with the word in the text' "$api,""apiErrorStatus"":0" (& $T 'API Error: 529 overloaded_error')
    & $rec 'API Error: 503 in the text' $api (& $T 'API Error: 503 service')
    & $rec 'API Error:  502 spaced' $api (& $T 'api error:   502')
    & $rec 'API Error: 429 is no overload' $api (& $T 'API Error: 429 too many')
    & $rec 'the word overloaded' $api (& $T 'Overloaded')
    & $rec 'overloaded_error' $api (& $T 'type overloaded_error here')
    & $rec 'unoverloaded is no word' $api (& $T 'unoverloadedx')
    & $rec 'status 529 without the api flag' ',"apiErrorStatus":529' (& $T 'oops')
    & $rec 'the limit wins over a 529' "$lim,""apiErrorStatus"":529" $hit
    & $rec 'a limit skips the status cast' "$lim,""apiErrorStatus"":""abc""" $hit
    & $rec 'no api flag skips the status cast' ',"apiErrorStatus":"abc"' (& $T 'x')
    & $rec 'status a word' "$api,""apiErrorStatus"":""abc""" (& $T 'x')
    & $rec 'status 1e12 is no int' "$api,""apiErrorStatus"":1e12" (& $T 'x')
    & $rec 'status an object' "$api,""apiErrorStatus"":{""a"":1}" (& $T 'x')
    & $rec 'status a list of one' "$api,""apiErrorStatus"":[529]" (& $T 'x')

    # --- the reset ---------------------------------------------------------
    foreach ($r in '1790000000', '"1790000000"', '0', '-1', '1790000000.5', '1790000001.5', '"0x10"', '"1e9"', 'true', '""', 'null', '253402300799', '"  "') {
        & $rec "resetsAt $r" "$lim,""quotaLimits"":{""resetsAt"":$r}"
    }
    foreach ($r in '253402300800', '-62135596801', '99999999999999') { & $rec "resetsAt $r is no time" "$lim,""quotaLimits"":{""resetsAt"":$r}" }
    foreach ($r in '"abc"', '{"a":1}', '[1790000000]', '9223372036854775808') { & $rec "resetsAt $r is no int64" "$lim,""quotaLimits"":{""resetsAt"":$r}" }
    & $rec 'quotaLimits without resetsAt' "$lim,""quotaLimits"":{""x"":1}"
    & $rec 'quotaLimits false' "$lim,""quotaLimits"":false"
    & $rec 'quotaLimits a number' "$lim,""quotaLimits"":5"
    & $rec 'resetsAt in a record that is no limit' ',"quotaLimits":{"resetsAt":1790000000}' (& $T 'x')
    & $rec 'resetsAt, the Pacific fall-back hour, first' "$lim,""quotaLimits"":{""resetsAt"":1793521800}" $hit $pac
    & $rec 'resetsAt, the Pacific fall-back hour, second' "$lim,""quotaLimits"":{""resetsAt"":1793525400}" $hit $pac

    # --- uuid and stamps ---------------------------------------------------
    & $turn 'no uuid' @((& $M $hit $lim '')) $null
    & $turn 'a number uuid' @((& $M $hit "$lim,""uuid"":5" '')) $null
    & $turn 'a true uuid' @((& $M $hit "$lim,""uuid"":true" '')) $null
    & $turn 'no timestamp' @((& $M $hit $lim 'lim-1' '')) $null
    & $turn 'a timestamp that is no time' @((& $M $hit $lim 'lim-1' 'yesterday')) $null
    & $turn 'a timestamp with an offset' @((& $M $hit $lim 'lim-1' '2026-10-19T19:00:00+09:00')) $null
    & $turn 'a timestamp with no zone, Seoul' @((& $M $hit $lim 'lim-1' '2026-10-19T10:00:00')) $null
    & $turn 'a timestamp with no zone, Pacific' @((& $M $hit $lim 'lim-1' '2026-10-19T10:00:00')) $null $pac
    & $turn 'a timestamp in the Pacific fall-back hour' @((& $M $hit $lim 'lim-1' '2026-11-01T08:30:00.250Z')) $null $pac
    & $turn 'a timestamp, seven digits' @((& $M $hit $lim 'lim-1' '2026-10-19T10:00:00.1234567Z')) $null
    # a number is cast to a string and parsed, and a whole number is no date on
    # either edition: no time (a 1.5 would be 5 January of the year the clock is in)
    foreach ($n in '1760000000', '1760000000000', '20261019', '0', 'true') {
        & $turn "a timestamp that is the number $n" @((& $M $hit "$lim,""timestamp"":$n" 'lim-1' '')) $null
    }

    # --- where it ran ------------------------------------------------------
    & $rec 'the record''s own cwd' "$lim,""cwd"":""E:\\own"""
    & $turn 'cwd from the line before' @((& $U 'hi' 'D:\\before'), $limit1)
    & $turn 'the last cwd of the window wins' @((& $U 'one' 'D:\\one'), (& $U 'two' 'D:\\two'), $limit1)
    & $turn 'an empty cwd is skipped' @((& $U 'one' 'D:\\one'), (& $U 'two' ''), $limit1)
    & $rec 'an empty own cwd falls back' "$lim,""cwd"":"""""
    & $rec 'a false own cwd falls back' "$lim,""cwd"":false"
    & $rec 'a number own cwd' "$lim,""cwd"":7"
    & $rec 'an escaped own cwd' "$lim,""cwd"":""D:\\caf\u00e9\\x"""
    & $turn 'an escaped cwd in the window' @((& $U 'hi' 'D:\\caf\u00e9\\q\""r'), $limit1)
    & $turn 'no cwd anywhere' @($limit1)
    & $turn 'a cwd 256 KB back is found past 64 KB' @((& $U 'hi' 'D:\\early'), (& $filler 100000), $limit1)
    & $turn 'a cwd past 256 KB is not' @((& $U 'hi' 'D:\\early'), (& $filler 300000), $limit1)
    & $turn 'a cwd in the window of the second read' @((& $U 'hi' 'D:\\early'), $limit1, (& $filler 70000))

    # --- the windows -------------------------------------------------------
    & $turn 'the message past 64 KB, found in 256 KB' @($limit1, (& $filler 70000), '{"type":"last-prompt","lastPrompt":"x"}')
    & $turn 'the message past 256 KB, found in 4 MB' @($limit1, (& $filler 300000))
    & $turn 'the message past 4 MB is not found' @($limit1, (& $filler 4300000))
    & $turn 'a message line of its own 70 KB' @((& $M (& $T ('You''ve hit your limit ' + ('a' * 70000))) $lim))
    & $turn 'no final line feed' @($limit1) ([ordered]@{ noFinalEol = $true })
    & $turn 'CRLF' @((& $U 'hi'), $limit1) ([ordered]@{ eol = "`r`n" })
    & $turn 'a BOM before the line' @($limit1) ([ordered]@{ bom = $true })
    & $turn 'state lines after the message' @($limit1, '{"type":"ai-title","aiTitle":"t"}', '{"type":"last-prompt","lastPrompt":"p"}', '{"type":"queue-operation","operation":"enqueue"}')
    & $turn 'a line that is no JSON, past it' @($limit1, 'garbage "message": not json')
    & $turn 'a side chat last' @($limit1, (& $M (& $T 'side') ',"isSidechain":true'))
    & $turn 'isSidechain the word false' @($limit1, (& $M (& $T 'side') ',"isSidechain":"false"'))
    & $turn 'isSidechain 0' @((& $M $hit "$lim,""isSidechain"":0"))
    & $turn 'isSidechain an empty string' @((& $M $hit "$lim,""isSidechain"":"""""))
    & $turn 'isSidechain 1' @($limit1, (& $M (& $T 'side') ',"isSidechain":1'))
    & $turn 'message an empty string' @($limit1, '{"type":"assistant","message":""}')
    & $turn 'message zero' @($limit1, '{"type":"assistant","message":0}')
    & $turn 'message false' @($limit1, '{"type":"assistant","message":false}')
    & $turn 'message null' @($limit1, '{"type":"assistant","message":null}')
    & $turn 'message an empty list' @($limit1, '{"type":"assistant","message":[]}')
    & $turn 'message an empty object' @($limit1, '{"type":"assistant","message":{}}')
    & $turn 'message a string' @('{"type":"assistant","uuid":"s-1","isApiErrorMessage":true,"error":"rate_limit","message":"text"}')
    & $turn 'message a number' @('{"type":"assistant","uuid":"s-2","error":"rate_limit","message":7}')
    & $turn 'a limit record is the last message' @($limit1, (& $U 'continue'))
    & $turn 'only state lines' @('{"type":"ai-title","aiTitle":"t"}', '{"type":"mode","mode":"default"}')
    & $turn 'an empty file' @()
    [ordered]@{ name = 'turn a file that is not there'; input = [ordered]@{ kind = 'turn'; zone = $kst; absent = $true; file = (New-NvCutoffFile $id @() $m0 $null) } }

    # --- Get-ChatqLastTurn: the message the restart look reads (fields) ----
    $tf = { param($n, $lines) [ordered]@{ name = "turn fields $n"; input = [ordered]@{ kind = 'turn'; zone = $kst; fields = $true; file = (New-NvCutoffFile $id @($lines) $m0 $null) } } }
    $asst = { param($c, $stop) '{"type":"assistant","uuid":"a-1","timestamp":"2026-10-19T10:00:00.000Z","message":{"role":"assistant","content":' + $c + $stop + '}}' }
    & $tf 'an assistant record stopped for a tool' @((& $asst (& $T 'run it') ',"stop_reason":"tool_use"'))
    & $tf 'an assistant record that ended its turn' @((& $asst (& $T 'done') ',"stop_reason":"end_turn"'))
    & $tf 'a stop sequence, a null reason, none' @((& $U 'go'), (& $asst (& $T 'x') ',"stop_reason":"stop_sequence"'))
    & $tf 'a null stop reason' @((& $asst (& $T 'x') ',"stop_reason":null'))
    & $tf 'no stop reason' @((& $asst (& $T 'x') ''))
    & $tf 'a stop reason a number' @((& $asst (& $T 'x') ',"stop_reason":7'))
    & $tf 'a stop reason in capitals' @((& $asst (& $T 'x') ',"stop_reason":"TOOL_USE"'))
    & $tf 'a user prompt' @((& $U 'do the thing'))
    & $tf 'a user stop by hand' @((& $U '[Request interrupted by user]'))
    & $tf 'a user stop by hand for a tool' @((& $U '  [Request interrupted by user for tool use]'))
    & $tf 'a user command record' @((& $U '<command-name>/clear</command-name>'))
    & $tf 'a user list content: its text parts, joined by a space' @('{"type":"user","cwd":"D:\work\proj","message":{"role":"user","content":[{"type":"tool_result","content":"r"},{"type":"text","text":"a"},{"type":"text","text":"b"}]}}')
    & $tf 'a user list content without text' @('{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t","content":"r"}]}}')
    & $tf 'a type in capitals' @('{"type":"USER","message":{"role":"user","content":"hi"}}')
    & $tf 'no type' @('{"message":{"role":"user","content":"hi"}}')
    & $tf 'a type that is a number' @('{"type":5,"message":{"role":"user","content":"hi"}}')
    & $tf 'a system record' @('{"type":"system","message":{"content":"x"}}')

    # --- the title ---------------------------------------------------------
    $ai = { param($t) '{"type":"ai-title","aiTitle":"' + $t + '","sessionId":"x"}' }
    $rn = { param($t) '{"type":"custom-title","customTitle":"' + $t + '","sessionId":"x"}' }
    $title = { param($n, $lines, $extra, $zone = $kst)
        [ordered]@{ name = "title $n"; input = [ordered]@{ kind = 'title'; zone = $zone; file = (New-NvCutoffFile $id @($lines) $m0 $extra) } } }
    & $title 'Claude''s title' @((& $U 'ask'), $limit1, (& $ai 'Claude title'))
    & $title 'a rename beats it' @((& $U 'ask'), $limit1, (& $ai 'Auto'), (& $rn 'Renamed'))
    & $title 'the newest title wins' @((& $U 'ask'), (& $ai 'Older'), $limit1, (& $ai 'Newer'))
    & $title 'the sidecar' @((& $U 'ask'), $limit1) ([ordered]@{ sidecar = '{"customTitle":"From the panel"}' })
    & $title 'the first prompt' @((& $U 'the first   ask'), $limit1)
    & $title 'noise first' @((& $U '<command-name>/clear</command-name>'), (& $U 'Caveat: below'), (& $U 'the real one'), $limit1)
    & $title 'escapes' @((& $U 'ask'), $limit1, (& $ai 'a \"q\" \u00e9 \\ b\nc'))
    & $title 'a Hangul title' @((& $U 'ask'), $limit1, (& $ai '\ud55c\uae00 \uc81c\ubaa9'))
    & $title 'a long title cut inside a pair' @((& $U 'ask'), $limit1, (& $ai (('x' * 59) + '\ud83d\ude00 tail')))
    & $title 'no prompt, no title' @($limit1)
    & $title 'only a mode line' @('{"type":"mode","mode":"default"}')
    & $title 'an empty file' @()
    & $title 'a BOM' @((& $ai 'Bom title'), (& $U 'ask'), $limit1) ([ordered]@{ bom = $true })
    & $title 'CRLF' @((& $U 'crlf ask'), $limit1, (& $ai 'CRLF title')) ([ordered]@{ eol = "`r`n" })
    & $title 'big: the prompt in the head, the title in the tail' @((& $U 'ask'), (& $filler 600000), (& $U 'late'), (& $ai 'Tail title'))
    & $title 'big: both ends have prompts' @((& $U 'head ask'), (& $filler 600000), (& $U 'tail ask'), $limit1)
    & $title 'big: no prompt in the tail, read whole' @((& $U 'head ask'), (& $filler 600000), $limit1, (& $ai 'Whole title'))
    & $title 'big: the title in the middle is missed' @((& $U 'head ask'), (& $filler 300000), (& $ai 'Middle'), (& $filler 300000), (& $U 'tail ask'))
    & $title 'big: the first prompt past the head' @((& $filler 600000), (& $U 'late ask'), $limit1, (& $ai 'Late title'))
    & $title 'big: a rename in the head' @((& $rn 'Head rename'), (& $U 'head ask'), (& $filler 600000), (& $U 'tail ask'))
    & $title 'a sidecar of spaces' @((& $U 'ask'), $limit1) ([ordered]@{ sidecar = '{"customTitle":"   "}' })
    & $title 'a sidecar that is a number' @((& $U 'ask'), $limit1) ([ordered]@{ sidecar = '{"customTitle":5}' })

    # --- the scan ----------------------------------------------------------
    $now0 = '2026-10-20T03:00:00Z'
    $base = [datetime]::Parse($now0, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    $mins = { param($k) $base.AddMinutes(-$k).ToString('yyyy-MM-ddTHH:mm:ssZ', $script:NvInv) }
    $secs = { param($k) $base.AddSeconds($k).ToString('yyyy-MM-ddTHH:mm:ssZ', $script:NvInv) }
    $cid = { param($n) Get-NvCutoffId $n }
    # a chat the limit cut off: its transcript, written $ago minutes before
    # now; Uuid, stamp and extras of the limit record as asked
    $chat = { param($n, $ago, $at = '2026-10-19T10:00:00.000Z', $x = $lim, $extra = $null, $cwd = 'D:\\work\\proj', $tail = $null)
        $lines = @((& $U "ask $n" $cwd), (& $M $hit $x "lim-$n" $at))
        if ($tail) { $lines += @($tail) }
        New-NvCutoffFile (& $cid $n) $lines (& $mins $ago) $extra }
    $done = { param($n, $ago) New-NvCutoffFile (& $cid $n) @((& $U "ask $n"), (& $M (& $T 'finished') '' "ok-$n")) (& $mins $ago) $null }
    $pass = { param($at, $o) $p = [ordered]@{ now = $at; skip = @() }; if ($o) { foreach ($k in $o.Keys) { $p[$k] = $o[$k] } }; $p }
    $scan = { param($n, $files, $passes, $o)
        $in = [ordered]@{ kind = 'scan'; zone = $kst; hours = 168; files = @($files); passes = @($passes) }
        if ($o) { foreach ($k in $o.Keys) { $in[$k] = $o[$k] } }
        [ordered]@{ name = "scan $n"; input = $in } }
    $one = @(& $pass $now0)

    & $scan 'a limit chat is found, a finished one is not' @((& $chat 1 30), (& $done 2 20)) $one
    & $scan 'the limit followed by a prompt is not cut off' @((& $chat 1 30 '2026-10-19T10:00:00.000Z' $lim $null 'D:\\work\\proj' (& $U 'continue'))) $one
    & $scan 'no projects root' @() $one ([ordered]@{ noRoot = $true })
    & $scan 'an empty projects root' @() $one
    & $scan 'a 529 is overloaded' @((& $chat 1 30 '2026-10-19T10:00:00.000Z' "$api,""apiErrorStatus"":529")) $one
    & $scan 'a limit beats a 529' @((& $chat 1 30 '2026-10-19T10:00:00.000Z' "$lim,""apiErrorStatus"":529")) $one
    & $scan 'the reset, the cwd and the uuid' @((& $chat 1 30 '2026-10-19T10:00:00.000Z' "$lim,""quotaLimits"":{""resetsAt"":1790000000}" $null 'E:\\elsewhere')) $one
    # a cd leaves the shell's folder on the records after it
    & $scan 'a limit in a subfolder keeps the folder the chat is filed under' @((New-NvCutoffFile (& $cid 1) @((& $U 'ask 1' 'D:\\work\\proj'), (& $U 'went in' 'D:\\work\\proj\\sub'), (& $M $hit "$lim,""cwd"":""D:\\work\\proj\\sub""" 'lim-1')) (& $mins 30) $null)) $one
    & $scan 'a limit in a subfolder, the own folder named only after it' @((New-NvCutoffFile (& $cid 1) @((& $U 'ask 1' 'D:\\work\\proj\\sub'), (& $M $hit "$lim,""cwd"":""D:\\work\\proj\\sub""" 'lim-1'), '{"type":"system","cwd":"d:\\work\\proj"}') (& $mins 30) $null)) $one
    & $scan 'a skip id, in other case' @((& $chat 1 30), (& $chat 2 31)) @(& $pass $now0 ([ordered]@{ skip = @((& $cid 1).ToUpperInvariant(), '') }))
    & $scan 'the window is 168 hours: a file at its edge is out' @((& $chat 1 (168 * 60 - 1)), (& $chat 2 (168 * 60 + 1)), (New-NvCutoffFile (& $cid 3) @((& $M $hit $lim 'lim-3')) (& $secs (-168 * 3600)) $null)) $one
    & $scan 'hours 12' @((& $chat 1 (11 * 60)), (& $chat 2 (13 * 60))) $one ([ordered]@{ hours = 12 })
    # now is 10:00 in Seattle on Nov 3, the fall-back behind it: 168 wall hours
    # back is Oct 27 10:00 PDT = 17:00Z, 169 real hours
    $nowP = '2026-11-03T18:00:00Z'
    & $scan 'the window counts wall hours across the Pacific fall-back' @(
        (New-NvCutoffFile (& $cid 1) @((& $M $hit $lim 'lim-1')) '2026-10-27T17:30:00Z' $null),
        (New-NvCutoffFile (& $cid 2) @((& $M $hit $lim 'lim-2')) '2026-10-27T16:30:00Z' $null)) @(& $pass $nowP) ([ordered]@{ zone = $pac })
    & $scan 'names that are no transcript' @(
        (& $chat 1 30),
        (New-NvCutoffFile 'notes' @($limit1) (& $mins 1) ([ordered]@{ name = 'notes.jsonl' })),
        (New-NvCutoffFile ('0c0c0c0c-0c0c-40c0-80c0-0c0c0c0g') @($limit1) (& $mins 2) ([ordered]@{ name = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0cg000.jsonl' })),
        (New-NvCutoffFile (& $cid 4) @($limit1) (& $mins 3) ([ordered]@{ name = "$(& $cid 4).json" })),
        (New-NvCutoffFile (& $cid 5) @($limit1) (& $mins 4) ([ordered]@{ name = "$(& $cid 5).jsonl.bak" })),
        (New-NvCutoffFile (& $cid 6) @($limit1) (& $mins 5) ([ordered]@{ name = "$((& $cid 6).Substring(1)).jsonl" })),
        (New-NvCutoffFile (& $cid 7) @($limit1) (& $mins 6) ([ordered]@{ name = "x$(& $cid 7).jsonl" })),
        (New-NvCutoffFile (& $cid 8) @($limit1) (& $mins 7) ([ordered]@{ dir = "D--work-proj\$(& $cid 1)\subagents" })),
        (New-NvCutoffFile (& $cid 9) @($limit1) (& $mins 8) ([ordered]@{ name = "$((& $cid 9).ToUpperInvariant()).JSONL" })),
        (New-NvCutoffFile ('-' * 36) @($limit1) (& $mins 9) $null),
        (New-NvCutoffFile (& $cid 10) @($limit1) (& $mins 10) ([ordered]@{ name = 'x'; dir = "D--work-proj\$(& $cid 10).jsonl"; isDir = $true }))) $one
    & $scan 'newest cut-off first, whatever the write time or folder' @(
        (& $chat 1 10 '2026-10-19T08:00:00.000Z' $lim ([ordered]@{ dir = 'C--a' })),
        (& $chat 2 20 '2026-10-19T09:00:00.000Z' $lim ([ordered]@{ dir = 'B--b' })),
        (& $chat 3 30 '2026-10-19T07:00:00.000Z' $lim ([ordered]@{ dir = 'A--c' })),
        (& $chat 4 40 '2026-10-19T10:00:00.000Z' $lim ([ordered]@{ dir = 'D--d' }))) $one
    & $scan 'rows cut off at the same time, in listing order' @(
        (& $chat 1 10 '2026-10-19T08:00:00.000Z' $lim ([ordered]@{ dir = 'C--a' })),
        (& $chat 2 20 '2026-10-19T08:00:00.000Z' $lim ([ordered]@{ dir = 'B--b' })),
        (& $chat 3 30 '2026-10-19T08:00:00.000Z' $lim ([ordered]@{ dir = 'A--c' })),
        (& $chat 4 40 '2026-10-19T08:00:00.000Z' $lim ([ordered]@{ dir = 'D--d' })),
        (& $chat 5 50 '2026-10-19T08:00:00.000Z' $lim ([ordered]@{ dir = 'E--e' })),
        (& $chat 6 60 '2026-10-19T08:00:00.000Z' $lim ([ordered]@{ dir = 'F--f' }))) $one
    & $scan 'a row with no time sorts last' @(
        (& $chat 1 10 '' $lim), (& $chat 2 20 '2026-10-19T09:00:00.000Z' $lim ([ordered]@{ dir = 'B--b' })), (& $chat 3 30 'yesterday' $lim ([ordered]@{ dir = 'C--c' })),
        (& $chat 4 40 '2026-10-19T07:00:00.000Z' $lim ([ordered]@{ dir = 'D--d' }))) $one
    & $scan 'the title from the transcript' @((& $chat 1 30 '2026-10-19T10:00:00.000Z' $lim ([ordered]@{ sidecar = '{"customTitle":"Panel name"}' }) 'D:\\work\\proj' (& $ai 'Claude title'))) $one
    & $scan 'a chat with no prompt takes its id as the title' @((New-NvCutoffFile (& $cid 1) @($limit1) (& $mins 30) $null)) $one
    & $scan 'a chat with no title and no prompt text takes its id' @((New-NvCutoffFile (& $cid 1) @((& $M $hit $lim 'lim-1' '2026-10-19T10:00:00.000Z' ), '{"type":"mode","mode":"x"}') (& $mins 30) $null)) $one
    & $scan 'the time of a record keeps its 7 fraction digits' @((& $chat 1 30 '2026-10-19T10:00:00.1234567Z')) $one
    & $scan 'no cwd' @((New-NvCutoffFile (& $cid 1) @($limit1) (& $mins 30) $null)) $one
    $grow = [ordered]@{ id = (& $cid 1); add = @((& $M (& $T 'went on') '' 'ok-1')); mtime = (& $secs 20) }
    $bump = [ordered]@{ id = (& $cid 2); add = @(); mtime = (& $secs 40) }
    & $scan 'read once, again when its length or time moved, forgotten when gone' @((& $chat 1 30), (& $chat 2 31), (& $chat 3 32), (& $done 4 33)) @(
        (& $pass $now0), (& $pass (& $secs 10)), (& $pass (& $secs 30) ([ordered]@{ touch = @($grow) })), (& $pass (& $secs 50) ([ordered]@{ touch = @($bump) })),
        (& $pass (& $secs 60) ([ordered]@{ remove = @((& $cid 2)) })), (& $pass (& $secs 70) ([ordered]@{ skip = @((& $cid 3)) })), (& $pass (& $secs 80)))
    & $scan 'a skipped chat is not read' @((& $chat 1 30), (& $chat 2 31)) @((& $pass $now0 ([ordered]@{ skip = @((& $cid 1)) })), (& $pass (& $secs 10)))
    & $scan 'a file that fell out of the window leaves the cache' @((& $chat 1 30), (& $chat 2 (168 * 60 - 2))) @((& $pass $now0), (& $pass (& $secs 600)))
    $bad = { param($n, $ago, $dir) New-NvCutoffFile (& $cid $n) @((& $M $hit "$lim,""quotaLimits"":{""resetsAt"":""abc""}" "lim-$n")) (& $mins $ago) ([ordered]@{ dir = $dir }) }
    & $scan 'a record that cannot be cast ends the scan, the cache as it stood' @((& $chat 1 30 '2026-10-19T10:00:00.000Z' $lim ([ordered]@{ dir = 'A--a' })), (& $bad 2 31 'B--b'), (& $chat 3 32 '2026-10-19T10:00:00.000Z' $lim ([ordered]@{ dir = 'C--c' }))) @(
        (& $pass $now0), (& $pass (& $secs 10)))
    $range = { param($n, $ago, $dir) New-NvCutoffFile (& $cid $n) @((& $M $hit "$lim,""quotaLimits"":{""resetsAt"":99999999999999}" "lim-$n")) (& $mins $ago) ([ordered]@{ dir = $dir }) }
    & $scan 'a reset that is no time ends the scan, nothing forgotten' @((& $chat 1 30 '2026-10-19T10:00:00.000Z' $lim ([ordered]@{ dir = 'A--a' })), (& $chat 2 31 '2026-10-19T10:00:00.000Z' $lim ([ordered]@{ dir = 'B--b' }))) @(
        (& $pass $now0), (& $pass (& $secs 60) ([ordered]@{ remove = @((& $cid 2)); add = @((& $range 3 1 'C--c')) })))
    & $scan 'a status that cannot be cast ends the scan' @((New-NvCutoffFile (& $cid 1) @((& $M (& $T 'x') "$api,""apiErrorStatus"":""abc""" 'bad-1')) (& $mins 30) $null)) $one

    # --- the cut-off key ---------------------------------------------------
    $key = { param($n, $row, $zone = $kst) [ordered]@{ name = "key $n"; input = [ordered]@{ kind = 'key'; zone = $zone; row = $row } } }
    $at1 = 1760868000123
    & $key 'the chat and the limit record' ([ordered]@{ id = (& $cid 1); limitUuid = 'a1b2-c3'; atMs = $at1 })
    & $key 'no uuid: the time stands in' ([ordered]@{ id = (& $cid 1); limitUuid = ''; atMs = $at1 })
    & $key 'no uuid, a time at the epoch' ([ordered]@{ id = (& $cid 1); limitUuid = ''; atMs = 0 })
    & $key 'no uuid, a time before the epoch' ([ordered]@{ id = (& $cid 1); limitUuid = ''; atMs = -86400000 })
    & $key 'no uuid and no time' ([ordered]@{ id = (& $cid 1); limitUuid = ''; atMs = $null })
    & $key 'a uuid and no time' ([ordered]@{ id = (& $cid 1); limitUuid = 'u1'; atMs = $null })
    & $key 'no id' ([ordered]@{ id = ''; limitUuid = 'u1'; atMs = $at1 })
    & $key 'an id with an underscore' ([ordered]@{ id = 'a_b'; limitUuid = 'u1'; atMs = $at1 })
    & $key 'an id with a space' ([ordered]@{ id = 'a b'; limitUuid = 'u1'; atMs = $at1 })
    & $key 'an id of letters in capitals and a dash' ([ordered]@{ id = 'ABC-def-0'; limitUuid = 'U-1'; atMs = $at1 })
    & $key 'a uuid with an underscore' ([ordered]@{ id = 'a'; limitUuid = 'u_1'; atMs = $at1 })
    & $key 'a uuid with a dot' ([ordered]@{ id = 'a'; limitUuid = 'u.1'; atMs = $at1 })
    & $key 'a uuid with a colon' ([ordered]@{ id = 'a'; limitUuid = 'toolu_01:x'; atMs = $at1 })
    & $key 'a uuid ending in a line feed' ([ordered]@{ id = 'a'; limitUuid = "u1`n"; atMs = $at1 })
    & $key 'a uuid with a line feed inside' ([ordered]@{ id = 'a'; limitUuid = "u`n1"; atMs = $at1 })
    & $key 'a uuid with two line feeds at its end' ([ordered]@{ id = 'a'; limitUuid = "u1`n`n"; atMs = $at1 })
    & $key 'a uuid with an accented letter' ([ordered]@{ id = 'a'; limitUuid = 'u\u00e91'; atMs = $at1 })
    & $key 'an id with an accented letter' ([ordered]@{ id = 'caf\u00e9'; limitUuid = 'u1'; atMs = $at1 })
    & $key 'a uuid of spaces' ([ordered]@{ id = 'a'; limitUuid = '   '; atMs = $at1 })
    & $key 'a uuid that is the string 0' ([ordered]@{ id = 'a'; limitUuid = '0'; atMs = $at1 })
    & $key 'no uuid: the time keeps its 100 ns ticks' ([ordered]@{ id = (& $cid 1); limitUuid = ''; atMs = $at1; atTicks = '638964648001234567' })
    & $key 'a uuid beats the ticks' ([ordered]@{ id = (& $cid 1); limitUuid = 'a1b2-c3'; atMs = $at1; atTicks = '638964648001234567' })
    & $key 'a time, the Pacific fall-back hour' ([ordered]@{ id = 'a'; limitUuid = ''; atMs = 1793521800000 }) $pac
    & $key 'a time, the Pacific fall-back hour, second' ([ordered]@{ id = 'a'; limitUuid = ''; atMs = 1793525400000 }) $pac
    & $key 'a time, the Pacific, outside it' ([ordered]@{ id = 'a'; limitUuid = ''; atMs = 1793540400000 }) $pac

    # --- the 12-hour keep --------------------------------------------------
    $keep = { param($n, $now, $rows, $zone = $kst) [ordered]@{ name = "keep $n"; input = [ordered]@{ kind = 'keep'; zone = $zone; now = $now; rows = @($rows) } } }
    $nowMs = 1792465200000
    $h = 3600000
    $row = { param($at, $rs) [ordered]@{ atMs = $at; resetsMs = $rs } }
    & $keep 'a reset ahead' $now0 @((& $row ($nowMs - 30 * $h) ($nowMs + 2 * $h)))
    & $keep 'a reset 11 hours behind' $now0 @((& $row ($nowMs - 30 * $h) ($nowMs - 11 * $h)))
    & $keep 'a reset 13 hours behind, cut off 1 hour ago' $now0 @((& $row ($nowMs - 1 * $h) ($nowMs - 13 * $h)))
    & $keep 'both past 12 hours' $now0 @((& $row ($nowMs - 14 * $h) ($nowMs - 13 * $h)))
    & $keep 'exactly 12 hours is out, a second more in' $now0 @((& $row ($nowMs - 12 * $h) $null), (& $row ($nowMs - 12 * $h + 1000) $null), (& $row $null ($nowMs - 12 * $h)), (& $row $null ($nowMs - 12 * $h + 1000)))
    & $keep 'no time at all' $now0 @((& $row $null $null))
    & $keep 'a reset at the epoch is 0, still a time' $now0 @((& $row $null 0))
    & $keep 'rows kept and dropped, in order' $now0 @((& $row ($nowMs - 20 * $h) $null), (& $row ($nowMs - 2 * $h) $null), (& $row $null ($nowMs + $h)), (& $row ($nowMs - 30 * $h) ($nowMs - 29 * $h)))
    # 04:00 PST Nov 1 after the fall-back: 12 wall hours back is 16:00 PDT =
    # 23:00Z, 13 real hours; a minute under is kept, a minute over is not
    & $keep 'the Pacific fall-back counts wall hours' '2026-11-01T12:00:00Z' @((& $row 1793489400000 $null), (& $row 1793487540000 $null), (& $row $null 1793489400000), (& $row $null 1793487540000)) $pac
    & $keep 'cut off 11 hours 59 minutes ago, no reset' $now0 @((& $row ($nowMs - 12 * $h + 60000) $null))
    & $keep 'a reset ahead and a recent cut-off' $now0 @((& $row ($nowMs - $h) ($nowMs + $h)))
    & $keep 'a cut-off time in the future' $now0 @((& $row ($nowMs + $h) $null))
    & $keep 'a reset before the epoch, cut off an hour ago' $now0 @((& $row ($nowMs - $h) (-86400000)))
    # 05:00 PDT Mar 8 after the spring-forward: 12 wall hours back is 17:00 PST
    # = 01:00Z, 11 real hours; a minute over is kept, a minute under is not
    & $keep 'the Pacific spring-forward counts wall hours' '2026-03-08T12:00:00Z' @((& $row 1772931660000 $null), (& $row 1772931540000 $null), (& $row $null 1772931660000), (& $row $null 1772931540000)) ([ordered]@{ id = 'Pacific Standard Time'; change = '2026-03-08T10:00:00Z'; before = -480; after = -420 })
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    $ms2local = { param($v) if ($null -eq $v) { $null } else { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$v).LocalDateTime } }
    Use-NvTimeZone ([string]$In.zone.id) {
        if ($kind -eq 'key') {
            $r = $In.row
            $at = if ($r.PSObject.Properties['atTicks'] -and $r.atTicks) { [datetime]::new([int64]$r.atTicks, [DateTimeKind]::Utc).ToLocalTime() } else { & $ms2local $r.atMs }
            $k = Get-ChatqCutKey ([pscustomobject]@{ Id = [string]$r.id; LimitUuid = [string]$r.limitUuid; At = $at })
            return [ordered]@{ key = $(if ($null -eq $k) { $null } else { [string]$k }) }
        }
        if ($kind -eq 'keep') {
            $now = [datetime]::Parse([string]$In.now, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
            $i = 0
            $rows = @(foreach ($r in @($In.rows)) { [pscustomobject]@{ Idx = $i++; At = (& $ms2local $r.atMs); ResetsAt = (& $ms2local $r.resetsMs) } })
            $kept = @($rows | Where-Object { $_ -and (($_.ResetsAt -and $_.ResetsAt -gt $now.AddHours(-12)) -or ($_.At -and $_.At -gt $now.AddHours(-12))) })
            return [ordered]@{ kept = [int[]]@($kept | ForEach-Object { $_.Idx }) }
        }
        $data = Enter-NvData $Name
        $hm = Join-Path $data 'claude'
        $projects = Join-Path $hm 'projects'
        $absent = $In.PSObject.Properties['absent'] -and $In.absent
        $noRoot = $In.PSObject.Properties['noRoot'] -and $In.noRoot
        if ($kind -eq 'turn' -and $absent) { $null = New-Item -ItemType Directory -Path $projects -Force }
        elseif (-not $noRoot) {
            $null = New-Item -ItemType Directory -Path $projects -Force
            Write-NvCutoffFiles $projects $(if ($kind -eq 'scan') { $In.files } else { @($In.file) })
        }
        $wasHome = $script:ChatClaudeHome
        $script:ChatClaudeHome = $hm
        try {
            if ($kind -eq 'turn') {
                $p = Get-NvCutoffPath $projects $In.file
                try { $r = Get-ChatqLastTurn $p } catch { return [ordered]@{ error = (Get-NvCutoffErr $_.Exception.Message) } }
                if ($null -eq $r) { return $null }
                $o = [ordered]@{ uuid = [string]$r.Uuid; limit = [bool]$r.Limit; overloaded = [bool]$r.Overloaded
                    resetsMs = (Get-NvCutoffMs $r.ResetsAt); atMs = (Get-NvCutoffMs $r.At); cwd = $(if ($null -eq $r.Cwd) { $null } else { [string]$r.Cwd }) }
                if ($In.PSObject.Properties['fields']) { $o['kind'] = [string]$r.Type; $o['text'] = [string]$r.Text; $o['stopReason'] = [string]$r.StopReason }
                return $o
            }
            if ($kind -eq 'title') {
                $p = Get-NvCutoffPath $projects $In.file
                $rec = & $script:ChatProviders['claude'].Describe ([IO.FileInfo]::new($p))
                if (-not $rec) { return [ordered]@{ title = $null } }
                return (Get-NvCutoffTitle $rec.Title)
            }
            # scan
            $cache = @{}
            $out = New-Object System.Collections.Generic.List[object]
            Use-NvClock ([string]@($In.passes)[0].now) {
                foreach ($p in @($In.passes)) {
                    Set-NvClock ([string]$p.now)
                    if ($p.PSObject.Properties['touch']) {
                        foreach ($t in @($p.touch)) {
                            $tp = Find-NvCutoffFile $projects ([string]$t.id)
                            if (@($t.add).Count) { [IO.File]::AppendAllText($tp, ((@(@($t.add) | ForEach-Object { Get-NvCutoffLine $_ }) -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false)) }
                            [IO.File]::SetLastWriteTimeUtc($tp, [datetime]::Parse([string]$t.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
                        }
                    }
                    if ($p.PSObject.Properties['remove']) {
                        foreach ($x in @($p.remove)) { Remove-Item -LiteralPath (Find-NvCutoffFile $projects ([string]$x)) -Force }
                    }
                    if ($p.PSObject.Properties['add']) { Write-NvCutoffFiles $projects $p.add }
                    $reads = $script:ChatqCutOffReads
                    $err = $null
                    $rows = @()
                    try { $rows = @(Get-ChatqCutOffChats @() -Hours ([int]$In.hours) -Cache $cache -Skip @($p.skip | ForEach-Object { [string]$_ })) } catch { $err = Get-NvCutoffErr $_.Exception.Message }
                    $ck = [string[]]@($cache.Keys | ForEach-Object { Get-NvCutoffRel $projects $_ })
                    [Array]::Sort($ck, [StringComparer]::Ordinal)
                    [void]$out.Add([ordered]@{
                            rows = @($rows | ForEach-Object { ConvertTo-NvCutoffRow $_ $projects }); reads = [int]($script:ChatqCutOffReads - $reads)
                            cache = @($ck); error = $err })
                }
            }
            return [ordered]@{ passes = $out.ToArray() }
        }
        finally { $script:ChatClaudeHome = $wasHome }
    }
}
