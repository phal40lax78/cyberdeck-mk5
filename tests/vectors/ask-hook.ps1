# tests/vectors/ask-hook.ps1: native/vectors/ask-hook.json.
# The ask hook's pure core (src/ask.ps1, src/permit.ps1, src/phone.ps1), what
# Start-ChatqAskHook computes between its reads and writes: the raw cut of
# tool_input.questions (Get-ChatqJsonRaw), the digest, the JSON string, the
# questions and their comparison, the answers and the decision line, the mode
# ladder, the ask block of config.json, the gates (Test-ChatqAskGates over
# registry, config and request files, with lock files held by this generator)
# and the request file's text at each state (Save-ChatqJson, then
# Set-ChatqAskState). Read by native/crates/chatq-core/tests/ask_hook_vectors.rs,
# which gives chatq_core::jsonraw and chatq_core::askhook the same inputs.
#
# Run for real, over a sandbox data/ and config.json: all of it. Stubbed:
# Test-ChatqSessionAlive (an entry is alive when its pid is in the case's
# `alive`; the process table is the machine's). A request with no `lock` is
# read by its hook's process, which no case has: it reads dead.
#
# The decision line and the questions are hand-built text and the same under
# both PowerShells; the request text goes through ConvertTo-Json, which differs
# (the case carries both answers, and the Rust runner checks the Desktop one:
# both hooks run under Windows PowerShell on Windows). A text that is not
# strict JSON is no case: native parses strictly (native/SPEC.md 5.5.6 D3).

$script:NvAskQ1 = '[{"question":"Which one?","header":"Pick","multiSelect":false,"options":[{"label":"A","description":"first"},{"label":"B","description":"second"},{"label":"C","description":"third"}]}]'
$script:NvAskQ2 = '[{"question":"Which one?","header":"Pick","multiSelect":false,"options":[{"label":"A","description":"first"},{"label":"B","description":"second"},{"label":"C","description":"third"}]},{"question":"Which more?","header":"Many","multiSelect":true,"options":[{"label":"x","description":"ex"},{"label":"y","description":"why"},{"label":"z","description":"zed"}]}]'
$script:NvAskKey = 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8'

function Get-NvAskQuestionsView($Qs) {
    return , @(foreach ($q in @($Qs)) {
            [ordered]@{ t = [string]$q.t; h = [string]$q.h; m = [bool]$q.m; o = @(foreach ($o in @($q.o)) { [ordered]@{ l = [string]$o.l; d = [string]$o.d } }) }
        })
}

function Get-NvAskCfg {
    # a config.json that is ready to answer on the phone: replies on, a paired
    # phone with a topic, and Join
    return [ordered]@{
        reply = [ordered]@{
            on = $true
            topic = [ordered]@{ value = 'topic-one'; protected = $false }
            key = [ordered]@{ value = $script:NvAskKey; protected = $false }
        }
        join = [ordered]@{ apiKey = 'k1'; device = 'd1' }
    }
}

function Write-NvAskConfig($In) {
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $script:ChatqConfigPath) -Force
    $text = if ($null -ne $In.PSObject.Properties['configText']) { [string]$In.configText } else { ConvertTo-NvJson $In.config }
    [System.IO.File]::WriteAllText($script:ChatqConfigPath, $text, $script:NvUtf8)
}

function Get-NvAskStdin($Over) {
    $s = [ordered]@{ hook_event_name = 'PermissionRequest'; tool_name = 'AskUserQuestion'; session_id = 's1'; permission_mode = 'default' }
    if ($Over) { foreach ($k in @($Over.Keys | Sort-Object)) { if ($null -eq $Over[$k]) { $s.Remove($k) } else { $s[$k] = $Over[$k] } } }
    return $s
}

function Get-NvAskEntry($Over) {
    $e = [ordered]@{ pid = 101; sessionId = 's1'; cwd = 'C:\w'; status = 'idle'; entrypoint = 'claude-vscode'; version = '2.1.300'; procStart = '134346197461820071'; startedAt = 1700000000000 }
    if ($Over) { foreach ($k in @($Over.Keys | Sort-Object)) { $e[$k] = $Over[$k] } }
    return $e
}

function Get-NvAskReq([string]$Rid, $Over) {
    $r = [ordered]@{ v = 1; rid = $Rid; state = 'open'; why = $null; session = 's1'; at = '2026-10-15T11:55:00.0000000Z'; until = '2026-10-15T15:55:00.0000000Z'; lock = $true }
    if ($Over) { foreach ($k in @($Over.Keys | Sort-Object)) { if ($Over[$k] -is [string] -and $Over[$k] -ceq '<remove>') { $r.Remove($k) } else { $r[$k] = $Over[$k] } } }
    return $r
}

function Invoke-NvAskGates($In, [string]$Case) {
    $dir = Enter-NvData $Case
    $chome = Join-Path $dir 'claude-home'
    $sess = Join-Path $chome 'sessions'
    $null = New-Item -ItemType Directory -Path $sess -Force
    foreach ($e in @($In.entries)) { [IO.File]::WriteAllText((Join-Path $sess "$([int]$e.pid).json"), (ConvertTo-NvJson $e), $script:NvUtf8) }
    Write-NvAskConfig $In
    $null = New-Item -ItemType Directory -Path $script:ChatqAskDir -Force
    $i = 0
    foreach ($r in @($In.requests)) {
        $i++
        $name = if ($null -ne $r.PSObject.Properties['rid'] -and $r.rid) { [string]$r.rid } else { "x$i" }
        [IO.File]::WriteAllText((Join-Path $script:ChatqAskDir "$name.req.json"), (ConvertTo-NvJson $r), $script:NvUtf8)
    }
    function Test-ChatqSessionAlive { param($Entry, $Procs) @($In.alive) -contains [int]$Entry.Pid }
    $held = [System.Collections.Generic.List[object]]::new()
    try {
        foreach ($rid in @($In.locked)) {
            $held.Add([System.IO.FileStream]::new((Join-Path $script:ChatqAskDir "$rid.lock"), [System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None, 1, [System.IO.FileOptions]::DeleteOnClose))
        }
        $script:askCfg = Get-ChatqConfig
        $script:askIn = $In
        $script:askHome = $chome
        $script:askGate = $null
        Use-NvTimeZone ([string]$script:askIn.zone) {
            Use-NvClock ([string]$script:askIn.now) {
                $script:askGate = Test-ChatqAskGates $script:askIn.stdin ([string]$script:askIn.questionsRaw) $script:askCfg $script:askHome
            }
        }
    }
    finally { foreach ($f in $held) { $f.Dispose() } }
    $g = $script:askGate
    $extra = [ordered]@{}
    if ($g.Extra) { foreach ($k in @($g.Extra.Keys | Sort-Object)) { $extra[[string]$k] = [string]$g.Extra[$k] } }
    return [ordered]@{
        ok = [bool]$g.Ok; silent = [bool]$g.Silent; why = $(if ($null -eq $g.Why) { $null } else { [string]$g.Why })
        extra = $extra; entryPid = $(if ($g.Entry) { [int]$g.Entry.Pid } else { $null })
    }
}

function Invoke-NvAskRequest($In, [string]$Case) {
    $null = Enter-NvData $Case
    New-ChatqDir $script:ChatqAskDir
    $rid = [string]$In.rid
    $path = Join-Path $script:ChatqAskDir "$rid.req.json"
    $req = [ordered]@{
        v = 1; rid = $rid; state = [string]$In.state; why = $(if ($null -eq $In.why) { $null } else { [string]$In.why }); session = [string]$In.session
        cwd = [string]$In.cwd; mode = [string]$In.mode; questionsRaw = [string]$In.questionsRaw
        toolUseId = $(if ($null -eq $In.toolUseId) { $null } else { [string]$In.toolUseId }); qh = [string]$In.qh
        at = [string]$In.at; until = [string]$In.until; hookPid = [int]$In.hookPid; cliPid = [int]$In.cliPid; cliStart = $In.cliStart; changedAt = [string]$In.changedAt
    }
    if ($In.lock) { $req.Insert([array]::IndexOf(@($req.Keys), 'changedAt'), 'lock', $true) }
    if ($In.extra) { foreach ($p in @($In.extra.PSObject.Properties)) { $req[[string]$p.Name] = [string]$p.Value } }
    Save-ChatqJson $path $req
    $texts = [System.Collections.Generic.List[string]]::new()
    $texts.Add([IO.File]::ReadAllText($path, $script:NvUtf8))
    $script:askRid = $rid
    foreach ($s in @($In.steps)) {
        $script:askStep = $s
        Use-NvTimeZone 'UTC' {
            Use-NvClock ([string]$script:askStep.now) {
                $more = $null
                if ($script:askStep.answered) { $more = @{ answeredAt = (Get-ChatqStamp) } }
                elseif ($null -ne $script:askStep.bad) { $more = @{ badAnswer = [string]$script:askStep.bad } }
                Set-ChatqAskState ([pscustomobject]@{ rid = $script:askRid }) ([string]$script:askStep.state) $more ([string]$script:askStep.from)
            }
        }
        $texts.Add([IO.File]::ReadAllText($path, $script:NvUtf8))
    }
    return [ordered]@{ texts = @($texts) }
}

# Every UTF-16 unit but the surrogates (a lone one is no JSON), as ranges: white
# is the ones [char]::IsWhiteSpace holds (Get-ChatqJsonRaw's white space),
# control the ones '[\p{Cc}\p{Cf}]' replaces (ConvertTo-ChatqAskAnswers' Other).
function Get-NvAskCharset([string]$Which) {
    $ranges = [System.Collections.Generic.List[object]]::new()
    $open = -1
    for ($i = 0; $i -le 0x10000; $i++) {
        $hit = $false
        if ($i -le 0xFFFF -and ($i -lt 0xD800 -or $i -gt 0xDFFF)) {
            $s = [string][char]$i
            $hit = if ($Which -eq 'white') { [char]::IsWhiteSpace([char]$i) } else { $s -cne ($s -replace '[\p{Cc}\p{Cf}]', ' ') }
        }
        if ($hit -and $open -lt 0) { $open = $i }
        elseif (-not $hit -and $open -ge 0) { $ranges.Add(@($open, ($i - 1))); $open = -1 }
    }
    return [ordered]@{ $Which = @($ranges) }
}

function Invoke-NvAskConfig($In, [string]$Case) {
    $null = Enter-NvData $Case
    Write-NvAskConfig $In
    $cfg = Get-ChatqConfig
    $c = Get-ChatqAskConfig $cfg
    return [ordered]@{ on = [bool]$c.On; waitMinutes = [int]$c.WaitMinutes; maxOpen = [int]$c.MaxOpen; maxMode = [string](Get-ChatqReplyConfig $cfg).MaxMode }
}

function Invoke-NvAskAnswers($In) {
    $qs = @(Get-ChatqAskQuestionsOf ([string]$In.raw))
    $r = ConvertTo-ChatqAskAnswers $qs $In.a $In.o
    $pairs = @()
    $line = $null
    if ($r.Ok) {
        $pairs = @(foreach ($k in $r.Answers.Keys) { [ordered]@{ k = [string]$k; v = [string]$r.Answers[$k] } })
        $line = New-ChatqAskDecision ([string]$In.raw) $r.Answers
    }
    return [ordered]@{ ok = [bool]$r.Ok; why = $(if ($null -eq $r.Why) { $null } else { [string]$r.Why }); answers = @($pairs); line = $line }
}

Register-NvVector -Name 'ask-hook' -About 'The ask hook''s pure core (src/ask.ps1, src/permit.ps1). input.kind: raw (Get-ChatqJsonRaw of json at path) -> {raw: the text, or null}; digest (Get-ChatqAskDigest of rid, session, raw) -> {digest}; jsonstring (ConvertTo-ChatqJsonString of text) -> {json}; questions (Get-ChatqAskQuestionsOf of raw) -> {questions: [{t, h, m, o: [{l, d}]}]}; same (Test-ChatqAskSame of Get-ChatqAskQuestionsOf of a and of b) -> {same}; answers (ConvertTo-ChatqAskAnswers of the questions of raw, a and o, then New-ChatqAskDecision of raw) -> {ok, why, answers: [{k, v}], line: the decision line, null when not ok}; rank (Get-ChatqModeRank of mode) -> {rank}; config (config.json: config, or configText) -> {on, waitMinutes, maxOpen, maxMode: Get-ChatqAskConfig and reply.maxMode of Get-ChatqReplyConfig}; charset (set white or control; every UTF-16 unit but the surrogates) -> {white or control: [[from, to]], the units [char]::IsWhiteSpace holds, or a -replace of [\p{Cc}\p{Cf}] changes}; gates (Test-ChatqAskGates at now, in the Windows zone id zone, over stdin, questionsRaw, config, entries (the registry files; alive: the pids that read alive), requests (the request files, locked: the rids whose lock file the generator holds)) -> {ok, silent, why, extra, entryPid}; request (the request file the hook builds from the fields given, Save-ChatqJson; then each step of Set-ChatqAskState: state, now, answered (adds answeredAt), bad (adds badAnswer), from) -> {texts: the file after the save and after each step}. Rust: jsonraw, askhook' -Cases {
    # --- Get-ChatqJsonRaw ------------------------------------------------------
    $hang = [string][char]0xD55C
    function New-NvAskRawCase([string]$Name, [string]$Json, [string]$Path) {
        return [ordered]@{ name = "raw: $Name"; input = [ordered]@{ kind = 'raw'; json = $Json; path = $Path } }
    }
    $stdin = '{"session_id":"s1","tool_input":{"questions":' + $script:NvAskQ1 + '},"permission_mode":"default"}'
    New-NvAskRawCase 'the questions of a stdin' $stdin 'tool_input.questions'
    New-NvAskRawCase 'a member before it' $stdin 'session_id'
    New-NvAskRawCase 'a member after it' $stdin 'permission_mode'
    New-NvAskRawCase 'the whole object' $stdin 'tool_input'
    New-NvAskRawCase 'a member that is not there' $stdin 'tool_input.nope'
    New-NvAskRawCase 'a path through a text' $stdin 'session_id.x'
    New-NvAskRawCase 'a path through a list' '{"a":[1,2]}' 'a.b'
    New-NvAskRawCase 'white space everywhere' " `t`r`n{ `"tool_input`" :`r`n { `"questions`" :`t[ { `"q`" : `"x`" } ] , `"b`" : 2 } }" 'tool_input.questions'
    New-NvAskRawCase 'white space before the value kept out, after it too' '{"a" :  [ 1 , 2 ]  ,"b":1}' 'a'
    New-NvAskRawCase 'a no-break space and U+2028 count as white space' ('{' + [char]0xA0 + '"a"' + [char]0x2028 + ':' + [char]0x3000 + '[1]}') 'a'
    New-NvAskRawCase 'a byte-order mark in front is not white space' ([string][char]0xFEFF + '{"a":1}') 'a'
    New-NvAskRawCase 'a brace and a quote inside a string' '{"a":["x}\"y]","z"],"b":1}' 'a'
    New-NvAskRawCase 'an escaped backslash before the closing quote' '{"a":"x\\","b":2}' 'a'
    New-NvAskRawCase 'three backslashes before a quote' '{"a":"x\\\"y","b":2}' 'a'
    New-NvAskRawCase 'Hangul in a key and a value' ('{"' + $hang + '":["' + $hang + $hang + '"],"b":1}') $hang
    New-NvAskRawCase 'a key written with an escape is another key' '{"\u0061":1,"a":2}' 'a'
    New-NvAskRawCase 'the key is read as written, so an escaped one does not match' '{"\u0061":1}' 'a'
    New-NvAskRawCase 'the first of two equal keys' '{"a":1,"a":2}' 'a'
    New-NvAskRawCase 'a key in another case' '{"A":1}' 'a'
    New-NvAskRawCase 'a number' '{"a":-12.5e3,"b":1}' 'a'
    New-NvAskRawCase 'a number then a space' '{"a":12 ,"b":1}' 'a'
    New-NvAskRawCase 'a literal' '{"a":true,"b":1}' 'a'
    New-NvAskRawCase 'null' '{"a":null}' 'a'
    New-NvAskRawCase 'a number at the end with no brace' '{"a":12' 'a'
    New-NvAskRawCase 'an empty value' '{"a":,"b":1}' 'a'
    New-NvAskRawCase 'an empty value before a brace' '{"a":}' 'a'
    New-NvAskRawCase 'an empty list' '{"a":[],"b":1}' 'a'
    New-NvAskRawCase 'an empty object' '{"a":{},"b":1}' 'a'
    New-NvAskRawCase 'deep lists' '{"a":[[[[1]]],[{"x":[2]}]],"b":1}' 'a'
    New-NvAskRawCase 'a path of three' '{"a":{"b":{"c":[1, 2]}}}' 'a.b.c'
    New-NvAskRawCase 'a path of three, the first segment twice' '{"a":{"b":1},"a":{"b":{"c":3}}}' 'a.b.c'
    New-NvAskRawCase 'a text that is not an object' '[1,2]' 'a'
    New-NvAskRawCase 'a text that is a string' '"a"' 'a'
    New-NvAskRawCase 'an empty text' '' 'a'
    New-NvAskRawCase 'white space only' '   ' 'a'
    New-NvAskRawCase 'an open brace only' '{' 'a'
    New-NvAskRawCase 'a key with no colon' '{"a" 1}' 'a'
    New-NvAskRawCase 'a key that is not a string' '{a:1}' 'a'
    New-NvAskRawCase 'two members with no comma' '{"b":1 "a":2}' 'a'
    New-NvAskRawCase 'a trailing comma before the member' '{"b":1,}' 'a'
    New-NvAskRawCase 'a truncated list' '{"a":[1,2' 'a'
    New-NvAskRawCase 'a truncated string' '{"a":"abc' 'a'
    New-NvAskRawCase 'a truncated key' '{"ab' 'a'
    New-NvAskRawCase 'a value that opens a string at the end' '{"a":"' 'a'
    New-NvAskRawCase 'an unbalanced close' '{"a":]}' 'a'
    New-NvAskRawCase 'a long string with braces' ('{"a":"' + ('{[' * 500) + '","b":1}') 'a'
    New-NvAskRawCase 'a trailing backslash at the end of the text' '{"a":"x\' 'a'
    # --- Get-ChatqAskDigest ------------------------------------------------------
    function New-NvAskDigestCase([string]$Name, [string]$Rid, [string]$Session, [string]$Raw) {
        return [ordered]@{ name = "digest: $Name"; input = [ordered]@{ kind = 'digest'; rid = $Rid; session = $Session; raw = $Raw } }
    }
    New-NvAskDigestCase 'plain' 'abcdefghij' 's1' $script:NvAskQ1
    New-NvAskDigestCase 'two questions' 'abcdefghij' 's1' $script:NvAskQ2
    New-NvAskDigestCase 'another request id' 'jihgfedcba' 's1' $script:NvAskQ1
    New-NvAskDigestCase 'another chat' 'abcdefghij' 's2' $script:NvAskQ1
    New-NvAskDigestCase 'white space in the raw text counts' 'abcdefghij' 's1' ($script:NvAskQ1 -replace '","', '", "')
    New-NvAskDigestCase 'an empty raw text' 'abcdefghij' 's1' ''
    New-NvAskDigestCase 'Hangul' 'abcdefghij' ('s' + $hang) ('[{"question":"' + $hang + '?"}]')
    New-NvAskDigestCase 'a newline in a part' "ab`ncd" 's1' "[`r`n]"
    New-NvAskDigestCase 'an emoji' 'abcdefghij' 's1' ('["' + [char]0xD83D + [char]0xDE00 + '"]')
    # --- ConvertTo-ChatqJsonString -------------------------------------------------
    function New-NvAskStringCase([string]$Name, [string]$Text) {
        return [ordered]@{ name = "string: $Name"; input = [ordered]@{ kind = 'jsonstring'; text = $Text } }
    }
    New-NvAskStringCase 'plain' 'hello'
    New-NvAskStringCase 'empty' ''
    New-NvAskStringCase 'quote and backslash' 'a"b\c'
    New-NvAskStringCase 'the escaped controls' "a`nb`rc`td"
    New-NvAskStringCase 'the other controls' ((0..31 | ForEach-Object { [string][char]$_ }) -join '')
    New-NvAskStringCase 'DEL and C1' ([string][char]0x7F + [char]0x85 + [char]0x9F)
    New-NvAskStringCase 'angle brackets, ampersand and apostrophe' "<a href='x'>&</a>"
    New-NvAskStringCase 'Hangul' ($hang + $hang + ' ok')
    New-NvAskStringCase 'an emoji' ('x' + [char]0xD83D + [char]0xDE00)
    New-NvAskStringCase 'line and paragraph separators' ([string][char]0x2028 + [char]0x2029)
    New-NvAskStringCase 'a slash' 'a/b'
    # --- Get-ChatqAskQuestionsOf and Test-ChatqAskSame ---------------------------
    function New-NvAskQuestionsCase([string]$Name, [string]$Raw) {
        return [ordered]@{ name = "questions: $Name"; input = [ordered]@{ kind = 'questions'; raw = $Raw } }
    }
    New-NvAskQuestionsCase 'one question' $script:NvAskQ1
    New-NvAskQuestionsCase 'two questions' $script:NvAskQ2
    New-NvAskQuestionsCase 'an empty list' '[]'
    New-NvAskQuestionsCase 'no text' ''
    New-NvAskQuestionsCase 'null' 'null'
    New-NvAskQuestionsCase 'a single object, not a list' '{"question":"Q?","options":[{"label":"A"}]}'
    New-NvAskQuestionsCase 'a text, not a list' '"x"'
    New-NvAskQuestionsCase 'a number' '5'
    New-NvAskQuestionsCase 'items that are skipped' '[null,false,0,"",{"question":"Q?"},[],{}]'
    New-NvAskQuestionsCase 'a list holding a list' '[[1]]'
    # Get-ChatField's `return $p.Value` unrolls a list of one by one level
    New-NvAskQuestionsCase 'a list of one holding the questions' '[[{"question":"Q?","options":[{"label":"A"}]}]]'
    New-NvAskQuestionsCase 'a list of one holding two questions' '[[{"question":"Q?"},{"question":"R?"}]]'
    New-NvAskQuestionsCase 'a list of one in a list of one' '[[[{"question":"Q?"}]]]'
    New-NvAskQuestionsCase 'a list of one holding a question that is an empty list' '[[]]'
    New-NvAskQuestionsCase 'fields given as lists of one' '[{"question":["Q?"],"header":[["h"]],"multiSelect":[true],"options":[[{"label":["A"],"description":[5]}]]}]'
    New-NvAskQuestionsCase 'options as a list of one holding two' '[{"question":"Q?","options":[[{"label":"A"},{"label":"B"}]]}]'
    New-NvAskQuestionsCase 'fields given as lists of two or none' '[{"question":["a","b"],"header":[],"multiSelect":[false,false],"options":[]}]'
    New-NvAskQuestionsCase 'multiSelect as a list of one false and of one empty list' '[{"question":"A","multiSelect":[false]},{"question":"B","multiSelect":[[]]},{"question":"C","multiSelect":[[true]]}]'
    New-NvAskQuestionsCase 'multiSelect as text false' '[{"question":"Q?","multiSelect":"false"}]'
    New-NvAskQuestionsCase 'multiSelect as empty text' '[{"question":"Q?","multiSelect":""}]'
    New-NvAskQuestionsCase 'multiSelect as 0 and 1' '[{"question":"A","multiSelect":0},{"question":"B","multiSelect":1}]'
    New-NvAskQuestionsCase 'multiSelect as null' '[{"question":"Q?","multiSelect":null}]'
    New-NvAskQuestionsCase 'multiSelect true' '[{"question":"Q?","multiSelect":true}]'
    New-NvAskQuestionsCase 'a number as the text' '[{"question":5,"header":1.5,"options":[{"label":7,"description":true}]}]'
    New-NvAskQuestionsCase 'options as one object' '[{"question":"Q?","options":{"label":"A","description":"a"}}]'
    New-NvAskQuestionsCase 'options with items that are skipped' '[{"question":"Q?","options":[null,0,{"label":"A"},""]}]'
    New-NvAskQuestionsCase 'options as null' '[{"question":"Q?","options":null}]'
    New-NvAskQuestionsCase 'keys in other case' '[{"Question":"Q?","HEADER":"h","MultiSelect":true,"Options":[{"Label":"A","DESCRIPTION":"a"}]}]'
    New-NvAskQuestionsCase 'Hangul and escapes' ('[{"question":"' + $hang + '\n\"x\"\u00e9","options":[{"label":"\u d55c"}]}]' -replace '\\u d55c', '\ud55c')
    New-NvAskQuestionsCase 'a truncated list' '[{"question":'
    New-NvAskQuestionsCase 'text after the list' '[{"question":"Q?"}] x'
    New-NvAskQuestionsCase 'a time as a label' '[{"question":"Q?","options":[{"label":"2026-10-15T12:00:00Z","description":"2026-10-15"}]}]'
    function New-NvAskSameCase([string]$Name, [string]$A, [string]$B) {
        return [ordered]@{ name = "same: $Name"; input = [ordered]@{ kind = 'same'; a = $A; b = $B } }
    }
    New-NvAskSameCase 'the same text' $script:NvAskQ2 $script:NvAskQ2
    New-NvAskSameCase 'the same questions written with other white space' $script:NvAskQ1 ($script:NvAskQ1 -replace '","', '" , "')
    New-NvAskSameCase 'another question' $script:NvAskQ1 ($script:NvAskQ1 -replace 'Which one', 'Which two')
    New-NvAskSameCase 'a question in another case' $script:NvAskQ1 ($script:NvAskQ1 -replace 'Which one', 'which one')
    New-NvAskSameCase 'another header' $script:NvAskQ1 ($script:NvAskQ1 -replace 'Pick', 'Pock')
    New-NvAskSameCase 'a label in another case' $script:NvAskQ1 ($script:NvAskQ1 -replace '"A"', '"a"')
    New-NvAskSameCase 'another description' $script:NvAskQ1 ($script:NvAskQ1 -replace 'first', 'First')
    New-NvAskSameCase 'multiSelect flipped' $script:NvAskQ1 ($script:NvAskQ1 -replace 'false', 'true')
    New-NvAskSameCase 'multiSelect as text true against true' '[{"question":"Q?","multiSelect":true}]' '[{"question":"Q?","multiSelect":"yes"}]'
    New-NvAskSameCase 'an option less' $script:NvAskQ1 ($script:NvAskQ1 -replace ',\{"label":"C","description":"third"\}', '')
    New-NvAskSameCase 'options in another order' '[{"question":"Q?","options":[{"label":"A"},{"label":"B"}]}]' '[{"question":"Q?","options":[{"label":"B"},{"label":"A"}]}]'
    New-NvAskSameCase 'questions in another order' $script:NvAskQ2 '[{"question":"Which more?","header":"Many","multiSelect":true,"options":[{"label":"x","description":"ex"},{"label":"y","description":"why"},{"label":"z","description":"zed"}]},{"question":"Which one?","header":"Pick","multiSelect":false,"options":[{"label":"A","description":"first"},{"label":"B","description":"second"},{"label":"C","description":"third"}]}]'
    New-NvAskSameCase 'one against two' $script:NvAskQ1 $script:NvAskQ2
    New-NvAskSameCase 'none against none' '' '[]'
    New-NvAskSameCase 'none against one' '' $script:NvAskQ1
    New-NvAskSameCase 'a missing field against an empty one' '[{"question":"Q?"}]' '[{"question":"Q?","header":"","options":[]}]'
    New-NvAskSameCase 'a number against its text' '[{"question":5}]' '[{"question":"5"}]'
    # --- ConvertTo-ChatqAskAnswers and New-ChatqAskDecision ---------------------
    function New-NvAskAnswersCase([string]$Name, [string]$Raw, $A, $O, [switch]$NoO) {
        $in = [ordered]@{ kind = 'answers'; raw = $Raw; a = $A }
        if (-not $NoO) { $in['o'] = $O }
        return [ordered]@{ name = "answers: $Name"; input = $in }
    }
    New-NvAskAnswersCase 'one choice' $script:NvAskQ1 @(, @(1)) $null -NoO
    New-NvAskAnswersCase 'one choice, an empty Other' $script:NvAskQ1 @(, @(2)) @('')
    New-NvAskAnswersCase 'two questions' $script:NvAskQ2 @(@(0), @(0, 2)) @('', '')
    New-NvAskAnswersCase 'a multiple choice with Other' $script:NvAskQ2 @(@(1), @(0, 1)) @('', 'and more')
    New-NvAskAnswersCase 'Other alone on a single choice' $script:NvAskQ1 @(, @()) @('my own')
    New-NvAskAnswersCase 'Other alone on a multiple choice' '[{"question":"Q?","multiSelect":true,"options":[{"label":"A"}]}]' @(, @()) @('mine')
    New-NvAskAnswersCase 'a choice and Other on a single choice' $script:NvAskQ1 @(, @(0)) @('x')
    New-NvAskAnswersCase 'nothing on a single choice' $script:NvAskQ1 @(, @()) @('')
    New-NvAskAnswersCase 'nothing on a multiple choice' '[{"question":"Q?","multiSelect":true,"options":[{"label":"A"}]}]' @(, @()) @('')
    New-NvAskAnswersCase 'Other made of white space' $script:NvAskQ1 @(, @(0)) @('  ')
    New-NvAskAnswersCase 'Other trimmed' $script:NvAskQ1 @(, @()) @("  hi there`t")
    New-NvAskAnswersCase 'Other with control and format characters' $script:NvAskQ1 @(, @()) @(('a' + [char]0 + 'b' + [char]0x200B + 'c' + [char]0x85 + 'd' + [char]0xAD + 'e' + "`n" + 'f'))
    New-NvAskAnswersCase 'Other with a no-break space around it' $script:NvAskQ1 @(, @()) @(([string][char]0xA0 + 'x' + [char]0x3000))
    New-NvAskAnswersCase 'Other of 500 characters' $script:NvAskQ1 @(, @()) @(('a' * 500))
    New-NvAskAnswersCase 'Other of 501 characters' $script:NvAskQ1 @(, @()) @(('a' * 501))
    New-NvAskAnswersCase 'Other cut between the halves of an emoji' $script:NvAskQ1 @(, @()) @((('a' * 499) + [char]0xD83D + [char]0xDE00 + 'tail'))
    New-NvAskAnswersCase 'Other with an emoji that fits' $script:NvAskQ1 @(, @()) @((('a' * 498) + [char]0xD83D + [char]0xDE00))
    New-NvAskAnswersCase 'Other of Hangul and quotes' $script:NvAskQ1 @(, @()) @(($hang + '"q"\'))
    New-NvAskAnswersCase 'Other as a number' $script:NvAskQ1 @(, @()) @(, 5)
    New-NvAskAnswersCase 'Other as true' $script:NvAskQ1 @(, @()) @(, $true)
    New-NvAskAnswersCase 'Other as null' $script:NvAskQ1 @(, @(1)) @(, $null)
    New-NvAskAnswersCase 'Other as a list' $script:NvAskQ1 @(, @()) @(, @('a', 'b'))
    New-NvAskAnswersCase 'Other as a bare text for one question' $script:NvAskQ1 @(, @(0)) 'x'
    New-NvAskAnswersCase 'Other given as null itself' $script:NvAskQ1 @(, @(0)) $null
    New-NvAskAnswersCase 'an index too high' $script:NvAskQ1 @(, @(3)) @('')
    New-NvAskAnswersCase 'a negative index' $script:NvAskQ1 @(, @(-1)) @('')
    New-NvAskAnswersCase 'an index as text' $script:NvAskQ1 @(, @('0')) @('')
    New-NvAskAnswersCase 'an index as true' $script:NvAskQ1 @(, @($true)) @('')
    New-NvAskAnswersCase 'an index as a fraction' $script:NvAskQ1 @(, @(1.5)) @('')
    New-NvAskAnswersCase 'null items skipped' $script:NvAskQ1 @(, @($null, 1, $null)) @('')
    New-NvAskAnswersCase 'options out of order' $script:NvAskQ2 @(@(0), @(2, 1)) @('', '')
    New-NvAskAnswersCase 'an option twice' $script:NvAskQ2 @(@(0), @(1, 1)) @('', '')
    New-NvAskAnswersCase 'two on a single choice' $script:NvAskQ1 @(, @(0, 1)) @('')
    New-NvAskAnswersCase 'a bare number for the one question' $script:NvAskQ1 1 $null -NoO
    New-NvAskAnswersCase 'a bare number for two questions' $script:NvAskQ2 1 $null -NoO
    New-NvAskAnswersCase 'no answers' $script:NvAskQ1 $null $null -NoO
    New-NvAskAnswersCase 'an empty list of answers' $script:NvAskQ1 @() @('')
    New-NvAskAnswersCase 'one answer for two questions' $script:NvAskQ2 @(, @(0)) @('', '')
    New-NvAskAnswersCase 'two Others for one question' $script:NvAskQ1 @(, @(0)) @('', '')
    New-NvAskAnswersCase 'no Other for two questions' $script:NvAskQ2 @(@(0), @(0)) $null -NoO
    New-NvAskAnswersCase 'no questions' '[]' @() $null -NoO
    New-NvAskAnswersCase 'questions that do not parse' '[{"question":' @(, @(0)) $null -NoO
    New-NvAskAnswersCase 'two questions of one text' '[{"question":"Same","options":[{"label":"A"},{"label":"B"}]},{"question":"Same","options":[{"label":"A"},{"label":"B"}]}]' @(@(0), @(1)) @('', '')
    New-NvAskAnswersCase 'two questions that differ in case' '[{"question":"Same","options":[{"label":"A"},{"label":"B"}]},{"question":"same","options":[{"label":"A"},{"label":"B"}]}]' @(@(0), @(1)) @('', '')
    New-NvAskAnswersCase 'a question without options and Other' '[{"question":"Q?"}]' @(, @()) @('free')
    New-NvAskAnswersCase 'a question without options and an index' '[{"question":"Q?"}]' @(, @(0)) @('')
    New-NvAskAnswersCase 'labels with quotes, brackets and Hangul in the line' ('[{"question":"Q ' + $hang + '?","options":[{"label":"a\"b"},{"label":"<x> & ' + "'" + 'y' + "'" + '"}]}]') @(, @(0, 1)) @('')
    New-NvAskAnswersCase 'the raw text spliced as written' ('[ {"question" : "Q?" , "multiSelect":true, "options":[ {"label":"A"} ]} ]') @(, @(0)) @('')
    New-NvAskAnswersCase 'a label with a newline' '[{"question":"Q?","options":[{"label":"a\nb\t"}]}]' @(, @(0)) @('')
    New-NvAskAnswersCase 'a label that is a number' '[{"question":7,"options":[{"label":3}]}]' @(, @(0)) @('')
    # (a 1.0 or 1e0 cannot be written: the case file holds a whole double as 1)
    New-NvAskAnswersCase 'an index past a long, a double there'$script:NvAskQ1 @(, @([decimal]::Parse('99999999999999999999'))) @('')
    # --- every UTF-16 unit: white space and control or format characters ----------
    [ordered]@{ name = 'charset: the white space of the BMP'; input = [ordered]@{ kind = 'charset'; set = 'white' } }
    [ordered]@{ name = 'charset: the control and format characters of the BMP'; input = [ordered]@{ kind = 'charset'; set = 'control' } }
    # --- Get-ChatqModeRank -----------------------------------------------------
    foreach ($m in '', 'plan', 'default', 'manual', 'acceptEdits', 'auto', 'dontAsk', 'bypassPermissions', 'keep', 'Plan', 'PLAN', 'Keep', 'ACCEPTEDITS', 'weird', ' plan', 'plan ') {
        [ordered]@{ name = "rank: '$m'"; input = [ordered]@{ kind = 'rank'; mode = $m } }
    }
    # --- Get-ChatqAskConfig and reply.maxMode ----------------------------------
    function New-NvAskConfigCase([string]$Name, $Cfg, [string]$Text) {
        $in = [ordered]@{ kind = 'config' }
        if ($Text) { $in['configText'] = $Text } else { $in['config'] = $Cfg }
        return [ordered]@{ name = "config: $Name"; input = $in }
    }
    New-NvAskConfigCase 'empty' ([ordered]@{})
    New-NvAskConfigCase 'no ask block' $null '{}'
    New-NvAskConfigCase 'a null block' ([ordered]@{ ask = $null })
    New-NvAskConfigCase 'a false block' ([ordered]@{ ask = $false })
    New-NvAskConfigCase 'a text block' ([ordered]@{ ask = 'x' })
    New-NvAskConfigCase 'an empty block' ([ordered]@{ ask = [ordered]@{} })
    New-NvAskConfigCase 'a block that is a list of one' $null '{"ask": [{"on": false, "waitMinutes": 30}]}'
    New-NvAskConfigCase 'a block that is a list of two' $null '{"ask": [{"on": false}, {"on": false}]}'
    New-NvAskConfigCase 'a block that is an empty list' $null '{"ask": []}'
    New-NvAskConfigCase 'a block in capitals' $null '{"ASK": {"ON": false, "WaitMinutes": 30, "MAXOPEN": 2}}'
    foreach ($v in $true, $false, 'true', 'false', 'False', 'FALSE', 'no', 'x', '', 0, 1, 2, 0.5, $null, @($false), @($true), @($false, $true), @($false, $false), @(), @(0), @('x'), @($null), [ordered]@{}) {
        $label = if ($null -eq $v) { 'null' } elseif ($v -is [array]) { 'list ' + (($v | ForEach-Object { if ($null -eq $_) { 'null' } else { "$($_.GetType().Name) $_" } }) -join ',') } elseif ($v -is [System.Collections.IDictionary]) { 'object' } else { "$($v.GetType().Name) $v" }
        New-NvAskConfigCase "on $label" ([ordered]@{ ask = [ordered]@{ on = $v } })
    }
    foreach ($w in 0, -5, 4, 5, 6, 239, 240, 241, 719, 720, 721, 2147483647, 7.5, 5.5, 6.5, '7', ' 8 ', '0x10', '1e1', 'x', '', $true, $false, $null, @(30), @(30, 40), [ordered]@{}) {
        $label = if ($null -eq $w) { 'null' } elseif ($w -is [array]) { 'list ' + ($w -join ',') } elseif ($w -is [System.Collections.IDictionary]) { 'object' } else { "$($w.GetType().Name) $w" }
        New-NvAskConfigCase "waitMinutes $label" ([ordered]@{ ask = [ordered]@{ waitMinutes = $w } })
    }
    foreach ($m in 0, -1, 1, 2, 20, 21, 99, 2.5, 1.5, '4', ' 3', 'x', '', $true, $null, @(2), @(2, 3)) {
        $label = if ($null -eq $m) { 'null' } elseif ($m -is [array]) { 'list ' + ($m -join ',') } else { "$($m.GetType().Name) $m" }
        New-NvAskConfigCase "maxOpen $label" ([ordered]@{ ask = [ordered]@{ maxOpen = $m } })
    }
    New-NvAskConfigCase 'all of it' ([ordered]@{ ask = [ordered]@{ on = $true; waitMinutes = 30; maxOpen = 3 } })
    foreach ($mm in 'plan', 'default', 'manual', 'acceptEdits', 'auto', 'dontAsk', 'bypassPermissions', 'keep', 'Keep', 'KEEP', ' keep ', ' ACCEPTedits ', 'PLAN', 'weird', '', '  ', 0, 5, $true, $false, $null, @('plan'), @('plan', 'auto')) {
        $label = if ($null -eq $mm) { 'null' } elseif ($mm -is [array]) { 'list ' + ($mm -join ',') } else { "$($mm.GetType().Name) '$mm'" }
        New-NvAskConfigCase "maxMode $label" ([ordered]@{ reply = [ordered]@{ maxMode = $mm } })
    }
    New-NvAskConfigCase 'maxMode in capitals' $null '{"reply": {"MAXMODE": "auto"}}'
    New-NvAskConfigCase 'a reply block that is a list of one' $null '{"reply": [{"maxMode": "auto"}]}'
    New-NvAskConfigCase 'a reply block that is a text' ([ordered]@{ reply = 'x' })
    # --- Test-ChatqAskGates ----------------------------------------------------------
    function New-NvAskGateCase([string]$Name, $Over) {
        $in = [ordered]@{
            kind = 'gates'; now = '2026-10-15T12:00:00Z'; zone = 'UTC'; stdin = (Get-NvAskStdin $null); questionsRaw = $script:NvAskQ1
            config = (Get-NvAskCfg); entries = @((Get-NvAskEntry $null)); alive = @(101); requests = @(); locked = @()
        }
        if ($Over) { foreach ($k in @($Over.Keys | Sort-Object)) { $in[$k] = $Over[$k] } }
        return [ordered]@{ name = "gates: $Name"; input = $in }
    }
    function Get-NvAskGateCfg($Over) {
        $c = Get-NvAskCfg
        if ($Over) { foreach ($k in @($Over.Keys | Sort-Object)) { if ($null -eq $Over[$k]) { $c.Remove($k) } else { $c[$k] = $Over[$k] } } }
        return $c
    }
    New-NvAskGateCase 'all of it' $null
    New-NvAskGateCase 'the wrong event' @{ stdin = (Get-NvAskStdin @{ hook_event_name = 'PreToolUse' }) }
    New-NvAskGateCase 'the event in other case' @{ stdin = (Get-NvAskStdin @{ hook_event_name = 'permissionrequest' }) }
    New-NvAskGateCase 'no event' @{ stdin = (Get-NvAskStdin @{ hook_event_name = $null }) }
    New-NvAskGateCase 'another tool' @{ stdin = (Get-NvAskStdin @{ tool_name = 'Bash' }) }
    New-NvAskGateCase 'the tool in other case' @{ stdin = (Get-NvAskStdin @{ tool_name = 'askuserquestion' }) }
    New-NvAskGateCase 'the stdin keys in other case' @{ stdin = [ordered]@{ Hook_Event_Name = 'PermissionRequest'; TOOL_NAME = 'AskUserQuestion'; Session_Id = 's1'; Permission_Mode = 'default' } }
    New-NvAskGateCase 'no raw questions' @{ questionsRaw = '' }
    New-NvAskGateCase 'a null raw text' @{ questionsRaw = $null }
    New-NvAskGateCase 'ask off' @{ config = (Get-NvAskGateCfg @{ ask = [ordered]@{ on = $false } }) }
    New-NvAskGateCase 'ask off as text' @{ config = (Get-NvAskGateCfg @{ ask = [ordered]@{ on = 'False' } }) }
    New-NvAskGateCase 'ask on as text' @{ config = (Get-NvAskGateCfg @{ ask = [ordered]@{ on = 'yes' } }) }
    New-NvAskGateCase 'replies off' @{ config = (Get-NvAskGateCfg @{ reply = [ordered]@{ on = $false; topic = [ordered]@{ value = 't'; protected = $false }; key = [ordered]@{ value = $script:NvAskKey; protected = $false } } }) }
    New-NvAskGateCase 'no reply block' @{ config = (Get-NvAskGateCfg @{ reply = $null }) }
    New-NvAskGateCase 'a phone key of the wrong length' @{ config = (Get-NvAskGateCfg @{ reply = [ordered]@{ on = $true; topic = [ordered]@{ value = 't'; protected = $false }; key = [ordered]@{ value = 'AAECAwQ'; protected = $false } } }) }
    New-NvAskGateCase 'no topic' @{ config = (Get-NvAskGateCfg @{ reply = [ordered]@{ on = $true; key = [ordered]@{ value = $script:NvAskKey; protected = $false } } }) }
    New-NvAskGateCase 'no channel for a link' @{ config = (Get-NvAskGateCfg @{ join = $null }) }
    New-NvAskGateCase 'ntfy over http is no channel' @{ config = (Get-NvAskGateCfg @{ join = $null; ntfy = [ordered]@{ topic = 'tt'; server = 'http://x.example' } }) }
    New-NvAskGateCase 'ntfy over https is one' @{ config = (Get-NvAskGateCfg @{ join = $null; ntfy = [ordered]@{ topic = 'tt'; server = 'https://x.example' } }) }
    New-NvAskGateCase 'a command with links is one' @{ config = (Get-NvAskGateCfg @{ join = $null; command = 'notify.cmd'; commandLinks = $true }) }
    New-NvAskGateCase 'another chat' @{ stdin = (Get-NvAskStdin @{ session_id = 's2' }) }
    New-NvAskGateCase 'the chat id in other case' @{ stdin = (Get-NvAskStdin @{ session_id = 'S1' }) }
    New-NvAskGateCase 'no chat id' @{ stdin = (Get-NvAskStdin @{ session_id = $null }) }
    New-NvAskGateCase 'the entry is not alive' @{ alive = @() }
    New-NvAskGateCase 'two entries, the second alive' @{ entries = @((Get-NvAskEntry @{ pid = 101 }), (Get-NvAskEntry @{ pid = 102; cwd = 'C:\other' })); alive = @(102) }
    New-NvAskGateCase 'two entries, both alive: the first read' @{ entries = @((Get-NvAskEntry @{ pid = 101 }), (Get-NvAskEntry @{ pid = 102; cwd = 'C:\other' })); alive = @(101, 102) }
    New-NvAskGateCase 'no entries' @{ entries = @(); alive = @() }
    New-NvAskGateCase 'a terminal chat' @{ entries = @((Get-NvAskEntry @{ entrypoint = 'cli' })) }
    New-NvAskGateCase 'the entrypoint in other case' @{ entries = @((Get-NvAskEntry @{ entrypoint = 'Claude-VSCode' })) }
    New-NvAskGateCase 'an sdk chat' @{ entries = @((Get-NvAskEntry @{ entrypoint = 'sdk-ts' })) }
    New-NvAskGateCase 'no entrypoint' @{ entries = @((Get-NvAskEntry @{ entrypoint = '' })) }
    foreach ($v in '2.1.282', '2.1.283', '2.1.283.1', '2.1.284', '2.2', '2.1', '3.0.0', '1.9.999', 'weird', '2.1.283-beta', '2.1.x', '', '10.0.0', '2', '2.1.283.1.1') {
        New-NvAskGateCase "CLI version '$v'" @{ entries = @((Get-NvAskEntry @{ version = $v })) }
    }
    New-NvAskGateCase 'no CLI version' @{ entries = @([ordered]@{ pid = 101; sessionId = 's1'; cwd = 'C:\w'; entrypoint = 'claude-vscode' }) }
    foreach ($cap in 'keep', 'plan', 'default', 'acceptEdits', 'auto', 'bypassPermissions', 'weird', ' PLAN ', '') {
        foreach ($mode in 'default', 'plan', 'acceptEdits', 'auto', 'bypassPermissions', 'weird', 'Plan', '') {
            New-NvAskGateCase "mode '$mode' under the cap '$cap'" @{
                stdin = (Get-NvAskStdin @{ permission_mode = $mode })
                config = (Get-NvAskGateCfg @{ reply = [ordered]@{ on = $true; maxMode = $cap; topic = [ordered]@{ value = 't'; protected = $false }; key = [ordered]@{ value = $script:NvAskKey; protected = $false } } })
            }
        }
    }
    New-NvAskGateCase 'no mode on stdin' @{ stdin = (Get-NvAskStdin @{ permission_mode = $null }) }
    $open1 = Get-NvAskReq 'r1' @{ session = 's9' }
    New-NvAskGateCase 'one open request, room for more' @{ requests = @($open1); locked = @('r1') }
    New-NvAskGateCase 'open at maxOpen' @{ requests = @($open1); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    New-NvAskGateCase 'open at maxOpen, its lock not held' @{ requests = @($open1); locked = @(); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    New-NvAskGateCase 'open at maxOpen, a lock-less request' @{ requests = @((Get-NvAskReq 'r1' @{ lock = '<remove>' })); locked = @(); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    New-NvAskGateCase 'open at maxOpen, lock false' @{ requests = @((Get-NvAskReq 'r1' @{ lock = $false })); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    New-NvAskGateCase 'open at maxOpen, lock as text' @{ requests = @((Get-NvAskReq 'r1' @{ lock = 'true' })); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    New-NvAskGateCase 'open at maxOpen, past its time' @{ requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T11:59:59.0000000Z' })); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    New-NvAskGateCase 'open at maxOpen, its time is now' @{ requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T12:00:00.0000000Z' })); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    New-NvAskGateCase 'open at maxOpen, no time' @{ requests = @((Get-NvAskReq 'r1' @{ until = '<remove>' })); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    New-NvAskGateCase 'open at maxOpen, a time with an offset' @{ requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T21:30:00.0000000+09:00' })); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    New-NvAskGateCase 'open at maxOpen, a time with no zone' @{ requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T15:00:00' })); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    $kst = 'Korea Standard Time'
    $lima = 'SA Pacific Standard Time'
    $max1 = Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }
    New-NvAskGateCase 'a zoneless time, east of UTC: 20:30 there is before now' @{ zone = $kst; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T20:30:00' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'a zoneless time, east of UTC: 21:00 there is now' @{ zone = $kst; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T21:00:00' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'a zoneless time, east of UTC: 21:00:01 there is after now' @{ zone = $kst; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T21:00:01' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'a zoneless time, east of UTC: 15:00 would be open read as UTC' @{ zone = $kst; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T15:00:00' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'a zoneless time, west of UTC: 06:30 there is after now' @{ zone = $lima; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T06:30:00' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'a zoneless time, west of UTC: 07:00 there is now' @{ zone = $lima; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T07:00:00' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'a zoneless time, west of UTC: 06:59:59 there is before now' @{ zone = $lima; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T06:59:59' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'a zoneless time, west of UTC: 11:30 would be past read as UTC' @{ zone = $lima; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T11:30:00' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'a time with an offset, east of UTC' @{ zone = $kst; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T12:30:00.0000000+00:00' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'a time with Z, west of UTC' @{ zone = $lima; requests = @((Get-NvAskReq 'r1' @{ until = '2026-10-15T12:00:01.0000000Z' })); locked = @('r1'); config = $max1 }
    New-NvAskGateCase 'open at maxOpen, state in capitals' @{ requests = @((Get-NvAskReq 'r1' @{ state = 'OPEN' })); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    foreach ($st in 'answered', 'declined', 'timeout', 'gone', 'pc', 'off') {
        New-NvAskGateCase "a request that is $st does not hold a place" @{ requests = @((Get-NvAskReq 'r1' @{ state = $st })); locked = @('r1'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    }
    New-NvAskGateCase 'two open at maxOpen 2' @{ requests = @($open1, (Get-NvAskReq 'r2' $null)); locked = @('r1', 'r2'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 2 } }) }
    New-NvAskGateCase 'one live and one dead at maxOpen 2' @{ requests = @($open1, (Get-NvAskReq 'r2' $null)); locked = @('r2'); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 2 } }) }
    New-NvAskGateCase 'a request file with no rid is left out' @{ requests = @([ordered]@{ v = 1; state = 'open'; at = '2026-10-15T11:55:00.0000000Z'; until = '2026-10-15T15:55:00.0000000Z'; lock = $true }); config = (Get-NvAskGateCfg @{ ask = [ordered]@{ maxOpen = 1 } }) }
    $hour = {
        param([int]$N, [string]$At)
        @(for ($i = 1; $i -le $N; $i++) { Get-NvAskReq ("h$i") @{ state = 'answered'; at = $At } })
    }
    New-NvAskGateCase '29 in the last hour' @{ requests = (& $hour 29 '2026-10-15T11:30:00.0000000Z') }
    New-NvAskGateCase '30 in the last hour' @{ requests = (& $hour 30 '2026-10-15T11:30:00.0000000Z') }
    New-NvAskGateCase '30 an hour ago to the tick' @{ requests = (& $hour 30 '2026-10-15T11:00:00.0000000Z') }
    New-NvAskGateCase '30 a tick inside the hour' @{ requests = (& $hour 30 '2026-10-15T11:00:00.0000001Z') }
    New-NvAskGateCase '30 older than an hour' @{ requests = (& $hour 30 '2026-10-15T10:59:59.0000000Z') }
    New-NvAskGateCase '30 in the future' @{ requests = (& $hour 30 '2026-10-15T13:00:00.0000000Z') }
    New-NvAskGateCase '30 with no time' @{ requests = @(for ($i = 1; $i -le 30; $i++) { Get-NvAskReq ("h$i") @{ state = 'answered'; at = '<remove>' } }) }
    New-NvAskGateCase '30 with an offset time' @{ requests = (& $hour 30 '2026-10-15T20:30:00.0000000+09:00') }
    New-NvAskGateCase '30 with a zoneless time inside the hour, east of UTC' @{ zone = $kst; requests = (& $hour 30 '2026-10-15T20:30:00') }
    New-NvAskGateCase '30 with a zoneless time an hour ago to the tick, east of UTC' @{ zone = $kst; requests = (& $hour 30 '2026-10-15T20:00:00') }
    New-NvAskGateCase '30 with a zoneless time inside the hour, west of UTC' @{ zone = $lima; requests = (& $hour 30 '2026-10-15T06:30:00') }
    New-NvAskGateCase '30 with a zoneless time that reads as the future, west of UTC' @{ zone = $lima; requests = (& $hour 30 '2026-10-15T11:30:00') }
    New-NvAskGateCase '29 in the hour and 15 before it' @{ requests = @((& $hour 29 '2026-10-15T11:30:00.0000000Z') + @(1..15 | ForEach-Object { Get-NvAskReq ("o$_") @{ state = 'answered'; at = '2026-10-15T09:00:00.0000000Z' } })) }
    New-NvAskGateCase 'busy beats nothing: term comes first' @{ entries = @((Get-NvAskEntry @{ entrypoint = 'cli' })); requests = (& $hour 30 '2026-10-15T11:30:00.0000000Z') }
    New-NvAskGateCase 'mode comes before busy' @{ stdin = (Get-NvAskStdin @{ permission_mode = 'bypassPermissions' }); config = (Get-NvAskGateCfg @{ reply = [ordered]@{ on = $true; maxMode = 'plan'; topic = [ordered]@{ value = 't'; protected = $false }; key = [ordered]@{ value = $script:NvAskKey; protected = $false } } }); requests = (& $hour 30 '2026-10-15T11:30:00.0000000Z') }
    New-NvAskGateCase 'cli comes before mode' @{ entries = @((Get-NvAskEntry @{ version = '2.0.0' })); stdin = (Get-NvAskStdin @{ permission_mode = 'bypassPermissions' }); config = (Get-NvAskGateCfg @{ reply = [ordered]@{ on = $true; maxMode = 'plan'; topic = [ordered]@{ value = 't'; protected = $false }; key = [ordered]@{ value = $script:NvAskKey; protected = $false } } }) }
    # --- the request file ----------------------------------------------------------
    function New-NvAskRequestCase([string]$Name, $Over, $Steps) {
        $in = [ordered]@{
            kind = 'request'; rid = 'abcdefghij'; state = 'open'; why = $null; session = 's1'; cwd = 'C:\w'; mode = 'default'; questionsRaw = $script:NvAskQ1
            toolUseId = 'toolu_01'; qh = 'qhqhqhqhqhqhqhqhqhqhqh'; at = '2026-10-15T12:00:00.0000000Z'; until = '2026-10-15T16:00:00.0000000Z'
            hookPid = 4242; cliPid = 101; cliStart = '134346197461820071'; lock = $true; changedAt = '2026-10-15T12:00:03.0000000Z'; extra = $null; steps = @($Steps)
        }
        if ($Over) { foreach ($k in @($Over.Keys | Sort-Object)) { $in[$k] = $Over[$k] } }
        return [ordered]@{ name = "request: $Name"; input = $in }
    }
    function New-NvAskStep([string]$State, [string]$Now, $Over) {
        $s = [ordered]@{ state = $State; now = $Now; answered = $false; bad = $null; from = '' }
        if ($Over) { foreach ($k in @($Over.Keys | Sort-Object)) { $s[$k] = $Over[$k] } }
        return $s
    }
    New-NvAskRequestCase 'open, held, as the hook saves it' $null @()
    New-NvAskRequestCase 'open with no lock' @{ lock = $false } @()
    New-NvAskRequestCase 'open, its call not found' @{ toolUseId = $null } @()
    New-NvAskRequestCase 'answered' $null @((New-NvAskStep 'answered' '2026-10-15T12:05:00.0000000Z' @{ answered = $true }))
    New-NvAskRequestCase 'a bad answer, then a good one' $null @((New-NvAskStep 'open' '2026-10-15T12:01:00.0000000Z' @{ bad = 'not sealed by the phone (mac: x)' }), (New-NvAskStep 'answered' '2026-10-15T12:02:00.0000000Z' @{ answered = $true }))
    New-NvAskRequestCase 'a bad answer with quotes and Hangul' $null @((New-NvAskStep 'open' '2026-10-15T12:01:00.0000000Z' @{ bad = ('another question' + [char]0x2019 + 's answer: "x" <y> & ' + [char]0xD55C) }))
    New-NvAskRequestCase 'timeout' $null @((New-NvAskStep 'timeout' '2026-10-15T16:00:00.0000000Z' $null))
    New-NvAskRequestCase 'gone' $null @((New-NvAskStep 'gone' '2026-10-15T12:10:00.0000000Z' $null))
    New-NvAskRequestCase 'answered at the PC' $null @((New-NvAskStep 'pc' '2026-10-15T12:10:00.0000000Z' $null))
    New-NvAskRequestCase 'switched off' $null @((New-NvAskStep 'off' '2026-10-15T12:10:00.0000000Z' $null))
    New-NvAskRequestCase 'the watcher moves it only while it is open' $null @((New-NvAskStep 'answered' '2026-10-15T12:05:00.0000000Z' @{ answered = $true }), (New-NvAskStep 'gone' '2026-10-15T12:06:00.0000000Z' @{ from = 'open' }), (New-NvAskStep 'timeout' '2026-10-15T12:07:00.0000000Z' @{ from = 'ANSWERED' }))
    New-NvAskRequestCase 'declined: busy' @{ state = 'declined'; why = 'busy'; toolUseId = $null; lock = $false } @()
    New-NvAskRequestCase 'declined: term' @{ state = 'declined'; why = 'term'; toolUseId = $null; lock = $false } @()
    New-NvAskRequestCase 'declined: cli, with its version' @{ state = 'declined'; why = 'cli'; toolUseId = $null; lock = $false; extra = [ordered]@{ cli = '2.1.200' } } @()
    New-NvAskRequestCase 'declined: cli with no version' @{ state = 'declined'; why = 'cli'; toolUseId = $null; lock = $false; extra = [ordered]@{ cli = '' } } @()
    New-NvAskRequestCase 'declined: mode, which is there already' @{ state = 'declined'; why = 'mode'; mode = 'bypassPermissions'; toolUseId = $null; lock = $false; extra = [ordered]@{ mode = 'bypassPermissions' } } @()
    New-NvAskRequestCase 'declined, then the watcher timing it out' @{ state = 'declined'; why = 'busy'; toolUseId = $null; lock = $false } @((New-NvAskStep 'timeout' '2026-10-15T12:10:00.0000000Z' @{ from = 'open' }))
    New-NvAskRequestCase 'the raw questions are written as a string' @{ questionsRaw = $script:NvAskQ2 } @()
    New-NvAskRequestCase 'raw questions with white space, escapes and Hangul' @{ questionsRaw = ('[ {"question" : "' + $hang + '\n \"q\" <a> & ' + "'" + 'b' + "'" + '"} ]') } @()
    New-NvAskRequestCase 'raw questions with U+2028 and U+0085' @{ questionsRaw = ('[{"question":"a' + [char]0x2028 + 'b' + [char]0x85 + 'c' + [char]0x2029 + '"}]') } @()
    New-NvAskRequestCase 'a cwd with backslashes, an apostrophe and Hangul' @{ cwd = ('C:\it' + "'" + 's\' + $hang) } @()
    New-NvAskRequestCase 'a chat start that is a number' @{ cliStart = 134346197461820071 } @()
    New-NvAskRequestCase 'a chat start that is null' @{ cliStart = $null } @()
    New-NvAskRequestCase 'a chat start that is a small number' @{ cliStart = 5 } @()
    New-NvAskRequestCase 'no mode' @{ mode = '' } @()
    New-NvAskRequestCase 'a hook pid of zero' @{ hookPid = 0; cliPid = 0 } @()
}-Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'raw' { return [ordered]@{ raw = (Get-ChatqJsonRaw ([string]$In.json) ([string]$In.path)) } }
        'digest' { return [ordered]@{ digest = (Get-ChatqAskDigest ([string]$In.rid) ([string]$In.session) ([string]$In.raw)) } }
        'jsonstring' { return [ordered]@{ json = (ConvertTo-ChatqJsonString ([string]$In.text)) } }
        'questions' { return [ordered]@{ questions = (Get-NvAskQuestionsView @(Get-ChatqAskQuestionsOf ([string]$In.raw))) } }
        'same' { return [ordered]@{ same = [bool](Test-ChatqAskSame @(Get-ChatqAskQuestionsOf ([string]$In.a)) @(Get-ChatqAskQuestionsOf ([string]$In.b))) } }
        'answers' { return (Invoke-NvAskAnswers $In) }
        'charset' { return (Get-NvAskCharset ([string]$In.set)) }
        'rank' { return [ordered]@{ rank = [int](Get-ChatqModeRank ([string]$In.mode)) } }
        'config' { return (Invoke-NvAskConfig $In $Name) }
        'gates' { return (Invoke-NvAskGates $In $Name) }
        'request' { return (Invoke-NvAskRequest $In $Name) }
        default { throw "ask-hook: no kind '$($In.kind)'" }
    }
}
