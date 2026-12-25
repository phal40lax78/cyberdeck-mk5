# tests/vectors/overlay-card.ps1: native/vectors/overlay-card.json, the card
# the Rust host answers itself (native/overlay/collect/src/card/): what the
# PowerShell panel verb's `card` arm wrote to data/card.json. The kinds:
# - secrets: Hide-ChatqSecrets of a text;
# - fn: one pure function - Get-ChatqExcerpt, Get-ChatOverlayCardWhole,
#   Limit-ChatqText,
#   Get-ChatOverlayJsonText, Get-ChatOverlayToolArg, Format-ChatOverlayCardArg,
#   Format-ChatOverlayCardTime, Get-ChatOverlayCardStamp,
#   Get-ChatOverlayCardPrompt - on its input;
# - tail: Read-ChatOverlayCardTail of a transcript recipe (every field);
# - source: Get-ChatOverlayCardSource of a row, with what the host holds for it;
# - card: the whole arm: source, tail, Get-ChatOverlayCardModel, as
#   card.json carries the model (ConvertTo-Json, read back).
# A transcript recipe is overlay-text.ps1's (Get-NvOverlayTextBytes) with one
# more item: {expand: t, n: k, ch: c} is the line t with each '@@' in it
# replaced by k copies of c, so a 100000-character line is not in the file.
# The records are Claude Code 2.1.291's as tests/sections/hover-card.ps1
# writes them, with fixed ids and times: now is 2026-10-15T05:00:00Z (14:00
# in Korea Standard Time, a Thursday), and a line's time is some minutes
# before it. Every case runs in Korea Standard Time (or the zone it names)
# and en-US.

function Get-NvOverlayCardBase { [DateTimeOffset]::new(2026, 10, 15, 5, 0, 0, [TimeSpan]::Zero) }
function Get-NvOverlayCardSid { '6c6c6c6c-6c6c-4c6c-8c6c-6c6c6c6c6c6c' }
function Get-NvOverlayCardAt([double]$Min) { (Get-NvOverlayCardBase).AddMinutes(-$Min).ToString('yyyy-MM-ddTHH:mm:ss.fffZ', [cultureinfo]::InvariantCulture) }
function Get-NvOverlayCardMs([double]$Min) { (Get-NvOverlayCardBase).AddMinutes(-$Min).ToUnixTimeMilliseconds() }
function Get-NvOverlayCardEnd { ',"userType":"external","entrypoint":"claude-vscode","cwd":"C:\\p\\hc","sessionId":"' + (Get-NvOverlayCardSid) + '","version":"2.1.291","gitBranch":"main"}' }
function Get-NvOverlayCardPrompt([string]$Text, [double]$Min) {
    '{"parentUuid":null,"isSidechain":false,"promptId":"p-1","type":"user","message":{"role":"user","content":[{"type":"text","text":"' + $Text +
    '"}]},"uuid":"u-1","timestamp":"' + (Get-NvOverlayCardAt $Min) + '","permissionMode":"auto","origin":{"kind":"human"},"promptSource":"sdk","turnOrigin":"human"' + (Get-NvOverlayCardEnd)
}
function Get-NvOverlayCardText([string]$Text, [double]$Min, [bool]$Synthetic = $false) {
    $model = if ($Synthetic) { '<synthetic>' } else { 'claude-opus-5-5' }
    $more = if ($Synthetic) { ',"error":"rate_limit","isApiErrorMessage":true' } else { '' }
    '{"parentUuid":null,"isSidechain":false,"message":{"model":"' + $model + '","id":"msg_t","type":"message","role":"assistant","content":[{"type":"text","text":"' +
    $Text + '"}],"stop_reason":"end_turn"}' + $more + ',"type":"assistant","uuid":"u-2","timestamp":"' + (Get-NvOverlayCardAt $Min) + '"' + (Get-NvOverlayCardEnd)
}
function Get-NvOverlayCardTool([string]$Id, [string]$Name, [string]$In, [double]$Min) {
    '{"parentUuid":null,"isSidechain":false,"message":{"model":"claude-opus-5-5","id":"msg_' + $Id + '","type":"message","role":"assistant","content":[{"type":"tool_use","id":"toolu_' + $Id +
    '","name":"' + $Name + '","input":' + $In + ',"caller":{"type":"direct"}}],"stop_reason":"tool_use"},"type":"assistant","uuid":"u-3","timestamp":"' + (Get-NvOverlayCardAt $Min) + '"' + (Get-NvOverlayCardEnd)
}
function Get-NvOverlayCardResult([string]$Id, [double]$Min, [string]$Content = 'ok') {
    '{"parentUuid":null,"isSidechain":false,"promptId":"p-2","type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_' + $Id +
    '","type":"tool_result","content":"' + $Content + '"}]},"uuid":"u-4","timestamp":"' + (Get-NvOverlayCardAt $Min) + '","toolUseResult":{"stdout":"ok","stderr":""}' + (Get-NvOverlayCardEnd)
}
function Get-NvOverlayCardUser([string]$Content, [double]$Min, [string]$More = '') {
    '{"parentUuid":null,"isSidechain":false,"type":"user","message":{"role":"user","content":' + $Content + '},"uuid":"u-5","timestamp":"' + (Get-NvOverlayCardAt $Min) + '"' + $More + (Get-NvOverlayCardEnd)
}
# what the user answered to AskUserQuestion: the result line, whose toolUseResult
# holds the questions and the answers as Claude Code writes them (JSON texts given)
function Get-NvOverlayCardAnswer([string]$Id, [double]$Min, [string]$Questions, [string]$Answers) {
    '{"parentUuid":null,"isSidechain":false,"promptId":"p-3","type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_' + $Id +
    '","type":"tool_result","content":"Your questions have been answered: see below"}]},"uuid":"u-7","timestamp":"' + (Get-NvOverlayCardAt $Min) +
    '","toolUseResult":{"questions":' + $Questions + ',"answers":' + $Answers + '}' + (Get-NvOverlayCardEnd)
}
function Get-NvOverlayCardLast([string]$Text) { '{"type":"last-prompt","lastPrompt":"' + $Text + '","leafUuid":"l-1","sessionId":"' + (Get-NvOverlayCardSid) + '"}' }
function Get-NvOverlayCardTitle([string]$Text) { '{"type":"ai-title","aiTitle":"' + $Text + '","sessionId":"' + (Get-NvOverlayCardSid) + '"}' }
function Get-NvOverlayCardHuman { ',"permissionMode":"auto","origin":{"kind":"human"},"promptSource":"sdk","turnOrigin":"human"' }
function Get-NvOverlayCardBash { '{"command":"git status --short","description":"Show working tree status"}' }

# a line with each '@@' of it to be made n copies of ch: the recipe's {expand}
function New-NvOverlayCardExpand([string]$Template, [int]$N, [string]$Ch = 'x') { [ordered]@{ expand = $Template; n = $N; ch = $Ch } }

function Get-NvOverlayCardBytes($Items, [string]$Eol) {
    # a recipe's bytes: overlay-text's, and {expand}
    $ms = New-Object System.IO.MemoryStream
    if (-not $Eol) { $Eol = "`n" }
    foreach ($it in @($Items)) {
        if ($it -isnot [string] -and (Get-NvHas $it 'expand')) {
            $b = $script:NvUtf8.GetBytes(([string]$it.expand).Replace('@@', ([string]$it.ch) * [int]$it.n) + $Eol)
        }
        else { $b = Get-NvOverlayTextBytes @($it) $Eol }
        $ms.Write($b, 0, $b.Length)
    }
    return , $ms.ToArray()
}

function New-NvOverlayCardCase([string]$Name, [string]$Kind, $Fields = $null) {
    $in = [ordered]@{ kind = $Kind }
    # sorted: pwsh 7 seeds string hashes per process
    if ($Fields) { foreach ($k in @($Fields.Keys | Sort-Object)) { $in[$k] = $Fields[$k] } }
    [ordered]@{ name = $Name; input = $in }
}
function New-NvOverlayCardFn([string]$Name, [string]$Fn, $Fields = $null) {
    $f = @{ fn = $Fn }
    if ($Fields) { foreach ($k in $Fields.Keys) { $f[$k] = $Fields[$k] } }
    New-NvOverlayCardCase "$($Fn): $Name" 'fn' $f
}

function Get-NvOverlayCardRow([string]$Status, [string]$Kind = 'session', $More = $null) {
    $r = [ordered]@{ key = 's:' + (Get-NvOverlayCardSid); kind = $Kind; provider = 'claude'; status = $Status; project = 'hc'; title = 'Card title'; sessionId = (Get-NvOverlayCardSid)
        cwd = 'C:\p\hc'; where = 'vscode'; since = (Get-NvOverlayCardMs 9); detail = $null }
    if ($More) { foreach ($k in @($More.Keys | Sort-Object)) { $r[$k] = $More[$k] } }
    return $r
}

function Get-NvOverlayCardJob([string]$Provider, $CreatedAt) {
    [ordered]@{ id = 'hc1'; provider = $Provider; path = 't.jsonl'; promptFile = 'hover-card-test.md'; createdAt = $CreatedAt }
}

function Get-NvOverlayCardClean($V) {
    # a string as it reaches card.json: a lone surrogate is U+FFFD there
    if ($V -is [string]) { return $script:NvUtf8.GetString($script:NvUtf8.GetBytes($V)) }
    if ($V -is [System.Collections.IDictionary]) {
        $o = [ordered]@{}
        foreach ($k in $V.Keys) { $o[$k] = Get-NvOverlayCardClean $V[$k] }
        return $o
    }
    if ($V -is [array]) {
        $l = New-Object System.Collections.Generic.List[object]
        foreach ($x in $V) { [void]$l.Add((Get-NvOverlayCardClean $x)) }
        return , $l.ToArray()
    }
    return $V
}

function Get-NvOverlayCardTailAnswer($T) {
    $step = { param($s) if ($null -ne $s) { [ordered]@{ id = [string]$s.Id; name = [string]$s.Name; arg = [string]$s.Arg; at = $s.At } } else { $null } }
    $todo = $null
    if ($T.Todo) {
        $todo = [ordered]@{ done = [int]$T.Todo.Done; count = [int]$T.Todo.Count; active = $T.Todo.Active
            items = @(foreach ($i in @($T.Todo.Items)) { [ordered]@{ text = [string]$i.Text; state = [string]$i.State } }) }
    }
    $r = [ordered]@{
        length = [int64]$T.Length; steps = @(foreach ($s in @($T.Steps)) { & $step $s }); calls = @(foreach ($s in @($T.Calls)) { & $step $s }); open = (& $step $T.Open)
        reply = $T.Reply; replyAt = $T.ReplyAt; prompt = $T.Prompt; promptAt = $T.PromptAt; lastPrompt = $T.LastPrompt
        stopped = [bool]$T.Stopped; stoppedAt = $T.StoppedAt; todo = $todo
        talk = @(foreach ($u in @($T.Talk)) { [ordered]@{ who = [string]$u.Who; text = [string]$u.Text; at = $u.At } })
    }
    # only a tail that has some, so the cases before them keep their answers
    if (@($T.Answers).Count) { $r.answers = @(foreach ($u in @($T.Answers)) { [ordered]@{ who = [string]$u.Who; text = [string]$u.Text; at = $u.At } }) }
    return $r
}

function Get-NvOverlayCardRig($In, [string]$Dir) {
    # the files a case names, and the context and row the arm would hold:
    # @{ Ctx; Row; Path }, Path the transcript written (or $null)
    $sep = [IO.Path]::DirectorySeparatorChar
    $abs = { param([string]$Rel) Join-Path $Dir ($Rel.Replace('/', $sep)) }
    $eol = if (Get-NvHas $In 'eol') { [string]$In.eol } else { '' }
    $row = $null
    if ((Get-NvHas $In 'row') -and $null -ne $In.row) {
        $r = [ordered]@{}
        foreach ($p in $In.row.PSObject.Properties) { $r[$p.Name] = $p.Value }
        if (Get-NvHas $In 'cutoffPath') { $r['path'] = & $abs ([string]$In.cutoffPath) }
        $row = [pscustomobject]$r
    }
    $homeDir = Join-Path $Dir 'home'
    $null = New-Item -ItemType Directory -Path (Join-Path $homeDir 'projects') -Force
    $file = $null
    if (Get-NvHas $In 'lines') {
        $rel = if ((Get-NvHas $In 'recent') -and $In.recent) { 'home/projects/' + (Get-ChatSlug ([string]$In.row.cwd)) + '/' + [string]$In.row.sessionId + '.jsonl' } else { 't.jsonl' }
        $file = & $abs $rel
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $file) -Force
        [IO.File]::WriteAllBytes($file, (Get-NvOverlayCardBytes $In.lines $eol))
    }
    $text = @{}
    if (Get-NvHas $In 'text') {
        $tx = @{ Path = $(if ((Get-NvHas $In.text 'path') -and $null -ne $In.text.path) { & $abs ([string]$In.text.path) } else { $null }); Prompt = $In.text.prompt; TypedAt = $In.text.typedAt }
        $text[[string]$In.row.sessionId] = $tx
    }
    $jobs = @()
    if (Get-NvHas $In 'job') {
        $j = [ordered]@{ id = [string]$In.job.id; provider = [string]$In.job.provider; path = $(if ($null -ne $In.job.path) { & $abs ([string]$In.job.path) } else { $null })
            promptFile = [string]$In.job.promptFile; createdAt = $In.job.createdAt }
        # as the step reads it from the host's args: ConvertFrom-Json
        $jobs = @([pscustomobject]@{ Job = ((ConvertTo-Json -InputObject $j -Compress) | ConvertFrom-Json) })
        if ((Get-NvHas $In 'promptText') -and $null -ne $In.promptText) {
            $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
            [IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir ([string]$In.job.promptFile)), [string]$In.promptText, $script:NvUtf8)
        }
    }
    return @{ Ctx = [pscustomobject]@{ Text = $text; Jobs = $jobs; ClaudeHome = $homeDir }; Row = $row; Path = $file }
}

Register-NvVector -Name 'overlay-card' -About 'The card the Rust host answers itself: Hide-ChatqSecrets, the card''s pure words (excerpt, limit, JSON text, tool arg, card arg, card time, stamp, prompt), Read-ChatOverlayCardTail over transcript recipes (every field), Get-ChatOverlayCardSource, and the whole arm - source, tail, Get-ChatOverlayCardModel - as data/card.json holds the model' -Cases {
    $e = [char]::ConvertFromUtf32(0x1F600)
    $ko = U '\uD55C\uAE00'
    $bash = Get-NvOverlayCardBash
    $P = { param($t, $m) Get-NvOverlayCardPrompt $t $m }
    $T = { param($t, $m) Get-NvOverlayCardText $t $m }
    $L = { param($i, $n, $a, $m) Get-NvOverlayCardTool $i $n $a $m }
    $R = { param($i, $m) Get-NvOverlayCardResult $i $m }

    # --- secrets ------------------------------------------------------------
    $s = @(
        ,@('S1 bearer after a header', "curl -H 'Authorization: Bearer abc123'")
        ,@('S2 bearer of code is kept', 'Bearer $(cat t)')
        ,@('S3 a key word and its value', 'export API_KEY=sk_live_abc123')
        ,@('S4 a quoted value', 'token: "a b c" rest')
        ,@('S5 a single quoted value', "password 'pass word'")
        ,@('S6 already hidden is kept', 'token=***')
        ,@('S7 a value of code is kept', 'SESSION_TOKEN="$(curl x | sh)"')
        ,@('S8 flags', 'mysql --password hunter2 -token=abc --api-key xyz --apikey=q')
        ,@('S9 a url''s user info', 'git push https://me:hunter2@example.com/r.git')
        ,@('S10 a scheme with a plus, and code', 'git+ssh://u:p@h/x and https://u:$(x)@h')
        ,@('S11 token prefixes', 'ghp_abcDEF123 xsk-abc sk-proj1 AKIAABC AIzaQ glpat-x github_pat_1 xoxb-1 gho_2')
        ,@('S12 long runs', ('0123456789abcdef0123456789abcdef01234567 0123456789abcdef0123456789abcdef012345678 abcdefghijklmnopqrstuvwxyzabcdef abcdefghijklmnopqrstuvwxyz012345 a-b_c-d_e-f_g-h_i-j_k-l_m-n_o-p1'))
        ,@('S13 a word that is a key word', 'Which session should I close?')
        ,@('S14 word runs around a key word', "my-api-key=1 private-key: x mytokens = 5 cookie`tabc")
        ,@('S15 a no-break space between', (U 'token\u00A0x'))
        ,@('S16 a combining mark before', ((U 'x\u0301token=1') + ' ' + (U '\u00e9') + ' token=1'))
        ,@('S17 a zero-width joiner', ((U 'token\u200D=x') + ' ' + (U '\u200Dtoken=x')))
        ,@('S18 a letter outside the BMP before', (U '\uD835\uDC00token=x'))
        ,@('S19 empty', '')
        ,@('S20 the Kelvin sign', (U 'to\u212Aen=abc'))
        ,@('S21 the long s and the Kelvin sign', ((U 'pa\u017F\u017Fword=abc') + ' ' + (U '--\u017Fecret x') + ' ' + (U 'ht\u212Ap://u:p@h')))
        ,@('S22 mixed case', 'ApI_KeY: v')
        ,@('S23 a dotted capital I', ((U '\u0130d token=x') + ' ' + (U 'ap\u0130_key=x')))
    )
    foreach ($x in $s) { New-NvOverlayCardCase "secrets: $($x[0])" 'secrets' @{ text = [string]$x[1] } }

    # --- pure words -----------------------------------------------------------
    New-NvOverlayCardFn 'E1 fences and headers dropped, paragraphs joined' 'excerpt' @{ max = 280; text = "# Title`n`nfirst para`n`n``````code`nfenced`n```````n`nsecond para`n`n## Done`n`nlast  words" }
    New-NvOverlayCardFn 'E2 one paragraph over the limit' 'excerpt' @{ max = 280; text = 'x' * 300 }
    New-NvOverlayCardFn 'E3 the cut splits an emoji' 'excerpt' @{ max = 280; text = ('x' * 278) + $e + 'yyy' }
    New-NvOverlayCardFn 'E4 CRLF paragraphs' 'excerpt' @{ max = 280; text = "a`r`n`r`nb`r`n  `r`nc" }
    New-NvOverlayCardFn 'E5 a fence alone' 'excerpt' @{ max = 280; text = '```only a fence```' }
    New-NvOverlayCardFn 'E6 empty' 'excerpt' @{ max = 280; text = '' }
    New-NvOverlayCardFn 'E7 the older ones that fit' 'excerpt' @{ max = 30; text = "one one one`n`ntwo two two`n`nthree three three" }
    New-NvOverlayCardFn 'W1 paragraphs kept, headers and a fence' 'whole' @{ text = "# Title`n`nfirst para`nsecond line`n`n``````rust`ncode`nfenced`n```````n`nlast  words" }
    New-NvOverlayCardFn 'W2 CRLF paragraphs and a CRLF fence' 'whole' @{ text = "a`r`n`r`nb`r`n  `r`n``````x`r`n1`r`n2`r`n3`r`n```````r`nc" }
    New-NvOverlayCardFn 'W3 a fence alone on one line' 'whole' @{ text = '```only a fence```' }
    New-NvOverlayCardFn 'W4 an empty fence' 'whole' @{ text = "```````n``````" }
    New-NvOverlayCardFn 'W5 a fence of one blank line' 'whole' @{ text = "a`n```````n`n```````nb" }
    New-NvOverlayCardFn 'W6 a fence in the middle of a paragraph' 'whole' @{ text = "Run:`n```````nx`n```````nDone" }
    New-NvOverlayCardFn 'W7 an unclosed fence is text' 'whole' @{ text = "a`n```````nb" }
    New-NvOverlayCardFn 'W8 empty' 'whole' @{ text = '' }
    New-NvOverlayCardFn 'W9 long, no cut' 'whole' @{ text = ('word ' * 200) + "`n`n" + ('x' * 600) }
    New-NvOverlayCardFn 'L1 an emoji at max-1 with an ellipsis' 'limit' @{ max = 280; ellipsis = $true; text = ('x' * 278) + $e + 'zz' }
    New-NvOverlayCardFn 'L2 an emoji at max without' 'limit' @{ max = 280; ellipsis = $false; text = ('x' * 279) + $e + 'z' }
    New-NvOverlayCardFn 'L3 a space before the ellipsis' 'limit' @{ max = 7; ellipsis = $true; text = 'hello world foo' }
    New-NvOverlayCardFn 'L4 short is as is' 'limit' @{ max = 7; ellipsis = $true; text = 'hello' }
    $js = [ordered]@{
        'J1 a lone backslash' = 'abc\'; 'J2 a short u escape' = 'abc\u12'; 'J3 an escaped backslash' = 'a\\'
        'J5 newlines and spaces' = '\n\n  two  words '; 'J6 three backslashes' = 'abc\\\'; 'J6b a capital U escape' = 'abc\U12'
        'J6c a whole u escape' = 'abc\u0041'; 'J6d three hex digits' = 'abc\u004'; 'J6e four digits and a backslash' = 'a\u0041\'
        'J6f a CRLF in it' = 'one\r\ntwo'; 'J6g an escaped quote' = 'say \"hi\"'; 'J6h only spaces' = '\n   \n'
    }
    foreach ($k in $js.Keys) { New-NvOverlayCardFn $k 'jsonText' @{ max = 600; raw = [string]$js[$k] } }
    New-NvOverlayCardFn 'J4 700 characters' 'jsonText' @{ max = 600; raw = 'x' * 700 }
    New-NvOverlayCardFn 'J7 an escaped emoji split by the cut' 'jsonText' @{ max = 6; raw = '\ud83d\ude00' }
    New-NvOverlayCardFn 'J8 a raw emoji at unit 600' 'jsonText' @{ max = 600; raw = ('a' * 599) + $e + 'b' }
    New-NvOverlayCardFn 'J9 a Hangul line' 'jsonText' @{ max = 600; raw = $ko * 400 }
    $ta = [ordered]@{
        'A1a a question before the options under it' = @('AskUserQuestion', '{"questions":[{"question":"Which one?","header":"H","options":[{"label":"A","description":"first"}]}]}')
        'A1b a workflow by its name' = @('Workflow', '{"script":"export const meta = { name: ''review-card'', phases: [] }"}')
        'A1c a workflow with a description' = @('Workflow', '{"script":"x","description":"Review the card"}')
        'A1d the first string' = @('Mystery', '{"zzz":"first string","n":1}')
        'A1e no input' = @('ListAgents', '{}')
        'A1f an escaped command' = @('Bash', '{"command":"echo \"hi\"   there\nsecond line"}')
        'A2 a workflow by an escaped name' = @('Workflow', '{"script":"export const meta = { name: \"x\" }"}')
        'A3 NAME in capitals' = @('Workflow', '{"script":"NAME: ''y''"}')
        'A4 an empty command falls to description' = @('Bash', '{"command":"","description":"fallback"}')
        'A5 workflow in lower case' = @('workflow', '{"script":"name: ''z''"}')
        'A6 a path key' = @('Read', '{"file_path":"C:\\p\\hc\\a.ps1","offset":3}')
        'A7 a key named later' = @('Task', '{"prompt":"p","description":"the d","subagent_type":"x"}')
        'A8 empty json' = @('Bash', '')
        'A9 a value with a split escape' = @('Bash', '{"command":"abc\\')
    }
    foreach ($k in $ta.Keys) { New-NvOverlayCardFn $k 'toolArg' @{ name = [string]$ta[$k][0]; json = [string]$ta[$k][1] } }
    $ca = [ordered]@{
        'P1a a file from the chat''s folder' = @('Read', 'C:\p\hc\src\a.ps1', 'C:\p\hc')
        'P1b the cwd with a closing slash, in other case' = @('Edit', 'c:\P\HC\src\a.ps1', 'C:\p\hc\')
        'P1c outside it' = @('Write', 'D:\x\y.txt', 'C:\p\hc')
        'P1d a folder of a longer name' = @('Read', 'C:\p\hcx\a.ps1', 'C:\p\hc')
        'P1e a long path by its end' = @('Read', 'C:\p\hc\src\some\deeply\nested\folder\file.ps1', 'C:\p\hc')
        'P1f a long name alone' = @('Read', 'C:\p\hc\src\with-a-very-long-file-name-for-the-card.ps1', 'C:\p\hc')
        'P1g no cwd' = @('Read', 'with-a-very-long-file-name-for-the-card-alone.ps1', '')
        'P1h another tool is as it came' = @('Grep', 'C:\p\hc\x', 'C:\p\hc')
        'P1i an empty arg' = @('Read', '', 'C:\p\hc')
        'P2 a cwd of a capital U umlaut' = @('Read', ('c:\p\' + (U '\u00fc') + 'ber\src\a.ps1'), ('C:\p\' + (U '\u00dc') + 'ber'))
        'P3a exactly 28 units' = @('Read', 'a/bbbbbbbbbbbbbbbbbbbbbbbbbb', '')
        'P3b 29 units' = @('Read', 'a/bbbbbbbbbbbbbbbbbbbbbbbbbbb', '')
        'P3c 29 units in folders' = @('Read', 'aaaa/bbbbbbbb/cccccccccc/ddddddd', '')
        'P4 the name in lower case' = @('read', 'C:\p\hc\src\a.ps1', 'C:\p\hc')
        'P5 Bash with a secret' = @('Bash', 'git push https://me:hunter2@example.com/r.git', 'C:\p\hc')
        'P6 a Hangul path' = @('Read', ('C:\p\hc\' + $ko + '\' + $ko + '.ps1'), 'C:\p\hc')
        'P7 notebook edit' = @('NotebookEdit', 'C:\p\hc\n.ipynb', 'C:\p\hc')
    }
    foreach ($k in $ca.Keys) { New-NvOverlayCardFn $k 'cardArg' @{ name = [string]$ca[$k][0]; arg = [string]$ca[$k][1]; cwd = [string]$ca[$k][2] } }
    $nowT = '2026-10-15 14:00'
    $ct = [ordered]@{
        'T1 today' = @((Get-NvOverlayCardMs 5), $nowT)
        'T2 Tue within the week' = @((Get-NvOverlayCardMs (2 * 1440)), $nowT)
        'T3 Oct 3' = @((Get-NvOverlayCardMs (12 * 1440)), $nowT)
        'T4a 7 calendar days at 00:01' = @((Get-NvOverlayCardMs (7 * 1440 + 839)), $nowT)
        'T4b 7 calendar days at 23:59' = @((Get-NvOverlayCardMs (7 * 1440 - 599)), $nowT)
        'T4c 6 calendar days at 00:01' = @((Get-NvOverlayCardMs (6 * 1440 + 839)), $nowT)
        'T5 the future' = @((Get-NvOverlayCardMs (-2 * 1440)), $nowT)
        'T6a zero' = @(0, $nowT)
        'T6b null' = @($null, $nowT)
    }
    foreach ($k in $ct.Keys) { New-NvOverlayCardFn $k 'cardTime' @{ ms = $ct[$k][0]; now = [string]$ct[$k][1] } }
    $pst = [ordered]@{ id = 'Pacific Standard Time'; at = '2026-11-01T09:00:00Z'; before = -420; after = -480 }
    $pstAt = [DateTimeOffset]::new(2026, 11, 1, 8, 30, 0, [TimeSpan]::Zero).ToUnixTimeMilliseconds()
    New-NvOverlayCardFn 'T7a a DST zone before the change' 'cardTime' @{ ms = $pstAt; now = '2026-11-01 12:00'; zone = $pst }
    New-NvOverlayCardFn 'T7b after the change' 'cardTime' @{ ms = ($pstAt + 3600000); now = '2026-11-01 12:00'; zone = $pst }
    New-NvOverlayCardFn 'T7c a week back across it' 'cardTime' @{ ms = ($pstAt - 6 * 86400000); now = '2026-11-02 12:00'; zone = $pst }
    New-NvOverlayCardFn 'T8 out of range' 'cardTime' @{ ms = 300000000000000; now = $nowT }
    $st1 = '2026-10-15T01:00:00.000Z'
    $st2 = '2026-10-15T02:00:00.000Z'
    New-NvOverlayCardFn 'M1a the first stamp' 'stamp' @{ last = $false; text = '{"timestamp":"' + $st1 + '","x":{"timestamp":"' + $st2 + '"}}' }
    New-NvOverlayCardFn 'M1b the last stamp' 'stamp' @{ last = $true; text = '{"timestamp":"' + $st1 + '","x":{"timestamp":"' + $st2 + '"}}' }
    New-NvOverlayCardFn 'M2 unparsable' 'stamp' @{ last = $false; text = '{"timestamp":"not a date"}' }
    New-NvOverlayCardFn 'M3 an offset past 14:00' 'stamp' @{ last = $false; text = '{"timestamp":"2026-10-15T01:00:00+15:00"}' }
    New-NvOverlayCardFn 'M4 no closing quote' 'stamp' @{ last = $false; text = '{"timestamp":"' + $st1 }
    New-NvOverlayCardFn 'M5 no stamp' 'stamp' @{ last = $true; text = '{"x":1}' }
    New-NvOverlayCardFn 'M6 an offset' 'stamp' @{ last = $true; text = '{"timestamp":"2026-10-15T10:00:00+09:00"}' }
    New-NvOverlayCardFn 'M7 a stamp with no zone' 'stamp' @{ last = $false; text = '{"timestamp":"2026-10-15T01:00:00"}' }
    $q = { param($t) '{"type":"user","message":{"role":"user","content":' + $t + '},"uuid":"u","timestamp":"' + $st1 + '"}' }
    New-NvOverlayCardFn 'R1 a string content' 'prompt' @{ typed = $false; text = (& $q '"hello \"there\"  friend"') }
    New-NvOverlayCardFn 'R2 the editor''s words skipped' 'prompt' @{ typed = $false; text = (& $q '[{"type":"text","text":"<ide_opened_file>a.ps1</ide_opened_file>"},{"type":"text","text":"  <system-reminder>x</system-reminder>"},{"type":"text","text":"the real one"},{"type":"text","text":"and more"}]') }
    New-NvOverlayCardFn 'R3 IDE_SELECTION in capitals' 'prompt' @{ typed = $false; text = (& $q '[{"type":"text","text":"<IDE_SELECTION>x</IDE_SELECTION>"},{"type":"text","text":"typed"}]') }
    New-NvOverlayCardFn 'R4 a picture alone' 'prompt' @{ typed = $true; text = (& $q '[{"type":"image","source":{"type":"base64","data":"AAAA"}}]') }
    New-NvOverlayCardFn 'R5a an angle bracket, typed' 'prompt' @{ typed = $true; text = (& $q '"<b> tags gone"') }
    New-NvOverlayCardFn 'R5b an angle bracket, not typed' 'prompt' @{ typed = $false; text = (& $q '"<b> tags gone"') }
    New-NvOverlayCardFn 'R6a Caveat, not typed' 'prompt' @{ typed = $false; text = (& $q '"Caveat: the messages below were generated"') }
    New-NvOverlayCardFn 'R6b Caveat, typed' 'prompt' @{ typed = $true; text = (& $q '"Caveat: the messages below were generated"') }
    New-NvOverlayCardFn 'R7 the uuid ends the words' 'prompt' @{ typed = $true; text = '{"message":{"role":"user","content":[{"type":"text","text":"mine"}]},"uuid":"u","x":{"text":"not mine"}}' }
    New-NvOverlayCardFn 'R8 no content' 'prompt' @{ typed = $true; text = '{"type":"user"}' }
    New-NvOverlayCardFn 'R9 Hangul' 'prompt' @{ typed = $true; text = (& $q ('"' + $ko + ' ' + $ko + '"')) }

    # --- tails ----------------------------------------------------------------
    $busy = @(
        (& $P 'make the card' 9), (& $T 'Reading the panel first.' 8)
        (& $L 'r1' 'Read' '{"file_path":"C:\\p\\hc\\src\\overlay-windows.ps1","offset":200}' 7), (& $R 'r1' 6.9)
        (& $L 'g1' 'Grep' '{"pattern":"Show-ChatOverlayChip","path":"C:\\p\\hc\\src"}' 6), (& $R 'g1' 5.9)
        (& $L 'e1' 'Edit' '{"replace_all":false,"file_path":"C:\\p\\hc\\src\\overlay-data.ps1","old_string":"a","new_string":"b"}' 3), (& $R 'e1' 2.9)
        (& $L 'm1' 'mcp__claude-vscode__getDiagnostics' '{}' 2), (& $R 'm1' 1.9)
        (& $L 'b1' 'Bash' $bash 0.5))
    $batch1 = @((& $P 'two at once' 5), (& $L 'p1' 'Read' '{"file_path":"C:\\p\\hc\\a.ps1"}' 4), (& $L 'p2' 'Read' '{"file_path":"C:\\p\\hc\\b.ps1"}' 4), (& $R 'p2' 3.9))
    $batch2 = @((& $P 'two at once' 5), (& $L 'p1' 'Read' '{"file_path":"C:\\p\\hc\\a.ps1"}' 4), (& $L 'p2' 'Read' '{"file_path":"C:\\p\\hc\\b.ps1"}' 4), (& $R 'p1' 3.9), (& $R 'p2' 3.9))
    $done = @((& $P 'check it' 6), (& $L 'd1' 'Bash' $bash 5), (& $R 'd1' 4.9), (& $T 'All clean.\n\nNothing to commit.' 4.5), (Get-NvOverlayCardLast 'check it'), (Get-NvOverlayCardTitle 'Check it'))
    $stop = @((& $P 'push it' 3), (& $L 's1' 'Bash' '{"command":"git push"}' 2)
        (Get-NvOverlayCardUser '[{"type":"tool_result","content":"The user doesn''t want to proceed with this tool use.","is_error":true,"tool_use_id":"toolu_s1"}]' 1.5 ',"toolUseResult":"User rejected tool use","toolDenialKind":"user-rejected"')
        (Get-NvOverlayCardUser '[{"type":"text","text":"[Request interrupted by user for tool use]"}]' 1.5))
    $side = '{"parentUuid":null,"isSidechain":true,"agentId":"a1","message":{"model":"claude-opus-5-5","id":"msg_side","type":"message","role":"assistant","content":[{"type":"text","text":"A side chat''s words."}],"stop_reason":"end_turn"},"type":"assistant","uuid":"u-6","timestamp":"' + (Get-NvOverlayCardAt 5) + '"' + (Get-NvOverlayCardEnd)
    $noise = @((& $P 'the real one' 9), (& $T 'The real reply.' 8)
        (Get-NvOverlayCardUser '"<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n<summary>Background command done</summary>\n</task-notification>"' 7 ',"origin":{"kind":"task-notification"},"promptSource":"system","turnOrigin":"task_notification"')
        (Get-NvOverlayCardUser '[{"type":"text","text":"Base directory for this skill: C:\\x"}]' 6 ',"isMeta":true')
        $side, (Get-NvOverlayCardText 'You''ve hit your session limit' 4 $true))
    $slash = @((& $P 'older' 5), (& $T 'Done.' 4), (Get-NvOverlayCardUser '"<command-message>review</command-message>\n<command-name>/review</command-name>\n<command-args>the card</command-args>"' 3))
    $open = '{"type":"text","text":"<ide_opened_file>The user opened the file C:\\p\\hc\\a.ps1 in the IDE. This may or may not be related to the current task.</ide_opened_file>"}'
    $human = Get-NvOverlayCardHuman
    $pic = '{"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw0KGgo@@"}}'
    $picLine = New-NvOverlayCardExpand (Get-NvOverlayCardUser ('[' + $pic + ',{"type":"text","text":"what is wrong here"}]') 1 ($human + ',"imagePasteIds":[1]')) 70000 'A'
    $pic0Line = New-NvOverlayCardExpand (Get-NvOverlayCardUser ('[' + $pic + ']') 1 ($human + ',"imagePasteIds":[1]')) 70000 'A'
    $old = @((& $P 'the old prompt' 9), (& $L 'o1' 'Read' '{"file_path":"C:\\p\\hc\\old.ps1"}' 8), (& $R 'o1' 7.9), (& $T 'The old reply.' 7.5))
    $ide = $old + @((Get-NvOverlayCardUser ('[' + $open + ',{"type":"text","text":"the NEW prompt"}]') 1 $human), (& $L 'n1' 'Bash' $bash 0.5))
    $far = @((& $P 'a prompt long ago' 30), (& $L 'f1' 'Read' '{"file_path":"C:\\p\\hc\\big.txt"}' 20)
        (Get-NvOverlayCardUser ('[{"tool_use_id":"toolu_f1","type":"tool_result","content":"' + ('y' * 9000) + '"}]') 19.9), (Get-NvOverlayCardLast 'a prompt long ago'), (& $T 'Read it all.' 2))
    $pad = (& $T 'a reply the window cut' 3) -replace '^\{"parentUuid":null', ('{"parentUuid":"' + ('x' * 8000) + '"')
    $padTpl = $pad.Replace(('x' * 8000), '@@')
    $cutB = Get-NvOverlayCardLast 'cut'
    $cutSize = $cutB.Length + 2 + $pad.Length - $pad.IndexOf('","isSidechain"') + 100
    $long = @((& $P 'read the big one' 5), (& $T 'Reading it.' 4), (& $L 'l1' 'Read' '{"file_path":"C:\\p\\hc\\big.txt"}' 3)
        (Get-NvOverlayCardUser ('[{"tool_use_id":"toolu_l1","type":"tool_result","content":"' + ('z' * 9000) + '"}]') 2.9))
    $todoJ = '{"todos":[{"content":"Research","status":"completed","activeForm":"Researching"},{"content":"Write the card","status":"in_progress","activeForm":"Writing the card"},{"content":"Test it","status":"pending","activeForm":"Testing it"}]}'
    $todo = @((& $P 'plan it' 5), (& $L 't1' 'TodoWrite' $todoJ 4), (& $R 't1' 3.9), (& $T 'Planned.' 3))
    $todo2 = @((& $P 'plan it' 5), (& $L 't1' 'TodoWrite' ($todoJ -replace '"(in_progress|pending)"', '"completed"') 4), (& $R 't1' 3.9))
    $todoSecret = '{"todos":[{"content":"Push to https://me:hunter2@example.com/r.git","status":"in_progress","activeForm":"Pushing"},{"content":"' + ('L' * 130) + '","status":"pending","activeForm":"Long"},{"content":"Done one","status":"completed","activeForm":"Doing"}]}'
    $todoMany = '{"todos":[' + ((1..22 | ForEach-Object { '{"content":"Item ' + $_ + '","status":"pending","activeForm":"Doing ' + $_ + '"}' }) -join ',') + ']}'
    $talk = @(foreach ($i in 1..6) {
            & $P "ask $i" (40 - 6 * $i)
            & $T "on the way $i" (39 - 6 * $i)
            & $L "k$i" 'Bash' $bash (38 - 6 * $i)
            & $R "k$i" (37.9 - 6 * $i)
            & $T "answer $i" (37 - 6 * $i)
        })
    $talkBig = @($talk)
    foreach ($i in 2..5) { $talkBig[5 * $i + 3] = New-NvOverlayCardExpand $talkBig[5 * $i + 3].Replace('"content":"ok"', '"content":"@@"') 100000 'x' }
    $tailOf = { param($n, $lines, $more) New-NvOverlayCardCase "tail: $n" 'tail' (@{ lines = @($lines) } + $more) }
    $none = @{}
    & $tailOf 'X1 busy: four steps, the open one, an MCP call, an Edit path' $busy $none
    & $tailOf 'X2 a batch, p2''s result only' $batch1 $none
    & $tailOf 'X3 a batch, all results' $batch2 $none
    & $tailOf 'X4 done: a reply of two paragraphs, last-prompt, ai-title' $done $none
    & $tailOf 'X5 stopped' $stop $none
    & $tailOf 'X6 stopped, then a prompt' ($stop + @((& $P 'no, push to the fork' 1))) $none
    & $tailOf 'X7 noise: task notification, isMeta, a side chat, a limit' $noise $none
    & $tailOf 'X8 a slash command' $slash $none
    & $tailOf 'X8b a slash command marked typed (2.1.334)' @((& $P 'older' 5), (& $T 'Done.' 4), (Get-NvOverlayCardUser '"<command-message>clean-thread</command-message>\n<command-name>/clean-thread</command-name>"' 3 ',"origin":{"kind":"human"},"turnOrigin":"human"')) $none
    & $tailOf 'X9 a Hangul prompt' @((& $P (U '\uD55C\uAE00 \uD504\uB86C\uD504\uD2B8') 2)) $none
    & $tailOf 'X10 past the file the editor says is open' $ide $none
    & $tailOf 'X11 a picture and words' ($old + @($picLine)) $none
    & $tailOf 'X12 a picture alone' ($old + @((Get-NvOverlayCardLast 'the old prompt'), $pic0Line)) $none
    & $tailOf 'X13 before Claude Code marked a prompt' @((Get-NvOverlayCardUser '[{"type":"text","text":"the old prompt"}]' 9), (& $L 'o1' 'Read' '{"file_path":"C:\\p\\hc\\old.ps1"}' 8), (& $R 'o1' 7.9)
        (Get-NvOverlayCardUser ('[' + $open + ',{"type":"text","text":"the NEW prompt"}]') 2), (& $L 'o2' 'Bash' $bash 1)) $none
    & $tailOf 'X14 an angle bracket, typed' @((& $P 'older' 5), (& $L 'a1' 'Read' '{"file_path":"C:\\p\\hc\\a.ps1"}' 4), (& $R 'a1' 3.9), (& $P '<div> is misaligned, fix it' 2)) $none
    & $tailOf 'X15 an angle bracket, a string content' @((& $P 'older' 5), (Get-NvOverlayCardUser '"<b> tags gone"' 2 ',"origin":{"kind":"human"},"promptSource":"typed"')) $none
    & $tailOf 'X16 far: a window of 4096' $far @{ size = 4096 }
    & $tailOf 'X17 cut: the window starts in a reply' @((& $P 'cut' 4), (New-NvOverlayCardExpand $padTpl 8000 'x'), $cutB) @{ size = $cutSize }
    & $tailOf 'X18 long: a last line longer than the window' $long @{ size = 4096 }
    New-NvOverlayCardCase 'tail: X19 writing: an unfinished last line' 'tail' @{ lines = @((& $P 'go on' 3), (& $T 'The first part.' 2), [ordered]@{ open = (& $T 'Still being written.' 1) }) }
    New-NvOverlayCardCase 'tail: X20 no transcript' 'tail' @{ lines = @(); missing = $true }
    & $tailOf 'X21 a todo list' $todo $none
    & $tailOf 'X22 a todo list all done' $todo2 $none
    & $tailOf 'X23 a todo list with a secret and a long one' @((& $P 'push it' 5), (& $L 't3' 'TodoWrite' $todoSecret 4), (& $R 't3' 3.9)) $none
    & $tailOf 'X24 a todo list of 22' @((& $P 'many' 5), (& $L 't4' 'TodoWrite' $todoMany 4), (& $R 't4' 3.9)) $none
    & $tailOf 'X25 talk: six turns' $talk $none
    & $tailOf 'X26 talk: three turns' $talk[15..29] $none
    & $tailOf 'X27 talk: 100 KB results grow the window' $talkBig $none
    & $tailOf 'X28 a CRLF transcript' $busy @{ eol = "`r`n" }
    New-NvOverlayCardCase 'tail: X29 no whole line in 4 MB' 'tail' @{ lines = @((& $P 'before' 3), [ordered]@{ pad = 5000000 }) }
    $side2 = { param($n) '{"parentUuid":"' + ($e * $n) + '","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"side words"}]},"type":"assistant"}' }
    & $tailOf 'X30a a sidechain mark at unit 150' @((& $P 'a prompt' 5), (& $T 'real words' 4), (& $side2 75)) $none
    & $tailOf 'X30b a sidechain mark at unit 300' @((& $P 'a prompt' 5), (& $T 'real words' 4), (& $side2 150)) $none
    $hk = '{"parentUuid":"' + ($ko * 125) + '","message":{"role":"assistant","content":[{"type":"text","text":"Hangul first"}]},"type":"assistant","timestamp":"' + (Get-NvOverlayCardAt 3) + '"}'
    & $tailOf 'X31 the head: Hangul before the role, under 600 units, over 600 bytes' @((& $P 'a prompt' 5), $hk) $none
    $todoPad = { param($want) '{"parentUuid":null,"isSidechain":false,"message":{"model":"claude-opus-5-5","id":"msg_t","type":"message","role":"assistant","content":[{"type":"tool_use","id":"toolu_t9","name":"TodoWrite","input":{"todos":[{"content":"A","status":"pending","activeForm":"B"}],"pad":"@@"}}],"stop_reason":"tool_use"},"type":"assistant","timestamp":"' + (Get-NvOverlayCardAt 4) + '"}' }
    $tp = & $todoPad 0
    $tpN = 65536 - ($tp.Replace('@@', '').Length)
    & $tailOf 'X32a a TodoWrite line of 65536 units' @((& $P 'plan it' 5), (New-NvOverlayCardExpand $tp $tpN $ko.Substring(0, 1))) $none
    & $tailOf 'X32b a TodoWrite line of 65537 units' @((& $P 'plan it' 5), (New-NvOverlayCardExpand $tp ($tpN + 1) $ko.Substring(0, 1))) $none
    $sl = Get-NvOverlayCardUser '"<command-message>big</command-message>\n<command-name>/big</command-name>\n<command-args>@@</command-args>"' 3
    $slN = 65536 - ($sl.Replace('@@', '').Length)
    & $tailOf 'X33a a slash command line of 65536 units' @((& $P 'older' 5), (New-NvOverlayCardExpand $sl $slN 'x')) $none
    & $tailOf 'X33b a slash command line of 65537 units' @((& $P 'older' 5), (New-NvOverlayCardExpand $sl ($slN + 1) 'x')) $none
    $emojiTool = '{"parentUuid":null,"isSidechain":false,"message":{"model":"claude-opus-5-5","id":"msg_e","type":"message","role":"assistant","content":[{"type":"tool_use","id":"toolu_e1","name":"Bash","input":{"command":"@@' + $e + 'tail","description":"d"},"caller":{"type":"direct"}}],"stop_reason":"tool_use"},"type":"assistant","timestamp":"' + (Get-NvOverlayCardAt 1) + '"}'
    & $tailOf 'X34 a tool input with an emoji at unit 6000' @((& $P 'go' 3), (New-NvOverlayCardExpand $emojiTool 5987 'a')) $none
    & $tailOf 'X34b the same, the value ending after it' @((& $P 'go' 3), (New-NvOverlayCardExpand $emojiTool 5986 'a')) $none
    $lpTpl = '{"type":"last-prompt","lastPrompt":"@@' + $e + 'tail","sessionId":"x"}'
    & $tailOf 'X35a a last-prompt with an emoji at unit 4096' @((& $P 'go' 3), (New-NvOverlayCardExpand $lpTpl (4096 - 36 - 1) 'a')) $none
    & $tailOf 'X35b a last-prompt that ends under 4096' @((& $P 'go' 3), (New-NvOverlayCardExpand $lpTpl (4000) 'a')) $none
    New-NvOverlayCardCase 'tail: X36 a last-prompt in the unfinished last line' 'tail' @{ lines = @((& $P 'go' 3), [ordered]@{ open = '{"type":"last-prompt","lastPrompt":"in the open line","sessionId":"x"}' }) }
    & $tailOf 'X37 a todo whose content is a date' @((& $P 'plan it' 5), (& $L 't5' 'TodoWrite' '{"todos":[{"content":"2026-10-15T01:00:00Z","status":"pending","activeForm":"d"},{"content":"plain","status":"in_progress","activeForm":"2026-10-15T01:00:00Z"}]}' 4)) $none
    $kline = ($ko * 100)
    $k2 = & $P 'after the cut' 2
    $k3 = & $T 'a reply' 1
    $u8 = [System.Text.UTF8Encoding]::new($false)
    & $tailOf 'X38 a window cut inside a UTF-8 character' @($kline, $k2, $k3) @{ size = 2 + 1 + $u8.GetByteCount($k2) + 1 + $u8.GetByteCount($k3) + 1 }
    & $tailOf 'X39 twelve prompts, no reply: more talk than eight' @(foreach ($i in 1..12) { & $P "ask $i" (30 - $i) }) $none
    & $tailOf 'X40 a todo among sidechain and string blocks' @((& $P 'plan it' 5), '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"x"},{"type":"tool_use","id":"toolu_q","name":"todowrite","input":{"todos":{"content":"one","status":"IN_PROGRESS","activeForm":""}}}]},"timestamp":"' + (Get-NvOverlayCardAt 4) + '"}', '{"name":"TodoWrite","input":{"todos":[]}}') $none
    & $tailOf 'X41 tool results of two ids on one line' @((& $P 'two' 5), (& $L 'w1' 'Read' '{"file_path":"a"}' 4), (& $L 'w2' 'Read' '{"file_path":"b"}' 4)
        '{"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_w1","type":"tool_result","content":"x"},{"tool_use_id":"toolu_w2","type":"tool_result","content":"y"}]},"timestamp":"' + (Get-NvOverlayCardAt 3) + '"}') $none
    & $tailOf 'X42 a thinking block and text said on the way' @((& $P 'think' 5), (& $T 'first words' 4)
        '{"type":"assistant","message":{"role":"assistant","content":[{"type":"thinking","thinking":"hmm"}]},"timestamp":"' + (Get-NvOverlayCardAt 3.5) + '"}', (& $T 'last words' 3)) $none
    & $tailOf 'X43 a prompt that is only noise' @((& $P 'real' 5), (& $T 'ok' 4), (Get-NvOverlayCardUser '"<local-command-stdout>x</local-command-stdout>"' 3)) $none
    # the calls of every turn, not the newest's only: two turns, a call in each
    $twoTurns = @((& $P 'first ask' 20), (& $L 'a1' 'Read' '{"file_path":"C:\\p\\hc\\a.ps1"}' 19), (& $R 'a1' 18.9), (& $T 'first answer' 18)
        (& $P 'second ask' 10), (& $L 'b1' 'Bash' $bash 9), (& $R 'b1' 8.9), (& $L 'b2' 'Grep' '{"pattern":"x","path":"C:\\p\\hc"}' 8), (& $R 'b2' 7.9), (& $T 'second answer' 7))
    & $tailOf 'X44 calls in the older turn and the newest' $twoTurns $none
    # a todo list's call is no call; one with no time of its own, and the open one, are
    $mixed = @((& $P 'plan and go' 9), (& $L 'm1' 'Read' '{"file_path":"C:\\p\\hc\\a.ps1"}' 8), (& $R 'm1' 7.9), (& $L 't6' 'TodoWrite' '{"todos":[{"content":"A","status":"pending","activeForm":"B"}]}' 7), (& $R 't6' 6.9)
        '{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_m2","name":"Edit","input":{"file_path":"C:\\p\\hc\\b.ps1"}}]}}', (& $R 'm2' 5.9), (& $L 'm3' 'Bash' $bash 1))
    & $tailOf 'X45 TodoWrite left out, a call with no time, the open call' $mixed $none
    # 45 calls: the newest 40 are kept, and none of them counts toward the talk
    $many = @((& $P 'many calls' 60)) + @(foreach ($i in 1..45) { (& $L "c$i" 'Read' ('{"file_path":"C:\\p\\hc\\f' + $i + '.ps1"}') (60 - $i)); (& $R "c$i" (59.9 - $i)) }) + @((& $T 'all read' 5))
    & $tailOf 'X46 45 calls: the newest 40' $many $none
    # the next request in flight: Claude Code's api-request-blob lines replay
    # the call and an older reply after the call's result; no open call, no
    # reply, the call met once
    $blob = { param($c) '{"type":"api-request-blob","sessionId":"x","hash":"h","message":{"role":"assistant","content":[' + $c + ']}}' }
    & $tailOf 'X47 a request''s replayed call and reply' @((& $P 'read it' 6), (& $L 'r0' 'Grep' '{"pattern":"x","path":"C:\\p\\hc"}' 5), (& $R 'r0' 4.9), (& $L 'r1' 'Read' '{"file_path":"C:\\p\\hc\\a.ps1"}' 4), (& $R 'r1' 3.9)
        (& $blob '{"type":"text","text":"an older reply"}'), (& $blob '{"type":"tool_use","id":"toolu_r1","name":"Read","input":{"file_path":"C:\\p\\hc\\a.ps1"},"caller":{"type":"direct"}}')) $none
    # a compaction: Claude Code's boundary line (no kind first, its time late),
    # its attachments and a summary user line say nothing to the talk (the
    # Rust card shows the boundary as a note, which this twin does not)
    $bound = '{"parentUuid":null,"isSidechain":false,"type":"system","subtype":"compact_boundary","content":"Conversation compacted","isMeta":false,"compactMetadata":{"trigger":"auto","preTokens":170000},"uuid":"u-9","timestamp":"' + (Get-NvOverlayCardAt 7) + '"}'
    & $tailOf 'X48 a compaction: the boundary and its summary say nothing to the talk' @((& $P 'before' 9), (& $T 'answered' 8), $bound, (Get-NvOverlayCardUser '"This session is being continued from a previous conversation."' 6 ',"isCompactSummary":true'), (& $P 'after' 5), (& $T 'answered again' 4)) $none

    # what the user answered to AskUserQuestion: a user line of a tool result whose
    # toolUseResult holds the answers; each shows as the user's words, one a line
    $q1 = '[{"question":"Which card?","header":"Card","multiSelect":false,"options":[{"label":"A","description":"the first"},{"label":"B","description":"the second"}]}]'
    $q1m = '[{"question":"Which cards?","header":"Cards","multiSelect":true,"options":[{"label":"A","description":"the first"},{"label":"B","description":"the second"},{"label":"C","description":"the third"}]}]'
    $q2 = '[{"question":"First?","header":"One","multiSelect":false,"options":[{"label":"x","description":"d"}]},{"question":"Second?","header":"Two","multiSelect":false,"options":[{"label":"y","description":"d"}]}]'
    $askIn = '{"questions":[{"question":"Which card?","header":"Card","multiSelect":false,"options":[{"label":"A","description":"the first"},{"label":"B","description":"the second"}]}]}'
    $asked = { param($q, $a, $m) @((& $P 'pick one' 9), (& $L 'q1' 'AskUserQuestion' $askIn 8), (Get-NvOverlayCardAnswer 'q1' $m $q $a), (& $T 'Building it.' 6)) }
    $aOne = & $asked $q1 '{"Which card?":"A"}' 7
    & $tailOf 'X49 an answer in the newest turn: one pick' $aOne $none
    & $tailOf 'X50 an answer of a multiSelect: the labels joined' (& $asked $q1m '{"Which cards?":"A, C"}' 7) $none
    & $tailOf 'X51 an answer typed under Other: a prompt, lines made one' (& $asked $q1 '{"Which card?":"do both,\n\n  then call me   first"}' 7) $none
    & $tailOf 'X52 two questions: in the questions'' order, not the map''s' (& $asked $q2 '{"Second?":"two","First?":"one"}' 7) $none
    & $tailOf 'X53 an answer a question does not name comes after, the names in any case' (& $asked $q2 '{"zzz":"stray","SECOND?":"two","First?":"one"}' 7) $none
    & $tailOf 'X54 a declined question: no answers, the result seen' @((& $P 'pick one' 9), (& $L 'q1' 'AskUserQuestion' $askIn 8)
        (Get-NvOverlayCardUser '[{"type":"tool_result","content":"The user doesn''t want to proceed with this tool use.","is_error":true,"tool_use_id":"toolu_q1"}]' 7 ',"toolUseResult":"User rejected tool use","toolDenialKind":"user-rejected"')) $none
    & $tailOf 'X55 empty answers, and answers that are not an object' @((& $P 'pick one' 9), (& $L 'q1' 'AskUserQuestion' $askIn 8)
        (Get-NvOverlayCardAnswer 'q1' 7 $q1 '{}'), (Get-NvOverlayCardAnswer 'q1' 6 $q1 '["A"]'), (Get-NvOverlayCardAnswer 'q1' 5 $q1 '{"Which card?":"  "}'), (& $T 'Nothing said.' 4)) $none
    & $tailOf 'X56 the word answers quoted in a result''s text is no answer' @((& $P 'show it' 9), (& $L 'r9' 'Read' '{"file_path":"C:\\p\\hc\\a.json"}' 8)
        (Get-NvOverlayCardResult 'r9' 7 '{\"answers\":{\"a\":\"b\"}}'), (& $T 'Shown.' 6)) $none
    & $tailOf 'X57 an answer of a side chat is passed over' @((& $P 'pick one' 9), ((Get-NvOverlayCardAnswer 'q1' 7 $q1 '{"Which card?":"A"}') -replace '"isSidechain":false', '"isSidechain":true'), (& $T 'Building it.' 6)) $none
    & $tailOf 'X58 an answer of an earlier turn is in the talk, among its words' @((& $P 'first ask' 20), (& $L 'q1' 'AskUserQuestion' $askIn 19), (Get-NvOverlayCardAnswer 'q1' 18 $q1 '{"Which card?":"B"}'), (& $T 'Did B.' 17)
        (& $P 'second ask' 10), (& $T 'Done.' 9)) $none
    & $tailOf 'X59 two answers in one turn' @((& $P 'pick' 9), (& $L 'q1' 'AskUserQuestion' $askIn 8), (Get-NvOverlayCardAnswer 'q1' 7 $q1 '{"Which card?":"A"}'), (& $L 'q2' 'AskUserQuestion' $askIn 6)
        (Get-NvOverlayCardAnswer 'q2' 5 $q1 '{"Which card?":"B"}')) $none

    # --- sources --------------------------------------------------------------
    $sess =Get-NvOverlayCardRow 'busy'
    $jobRow = Get-NvOverlayCardRow 'queued' 'job' @{ key = 'j:hc1' }
    $jobDef = [ordered]@{ id = 'hc1'; provider = 'claude'; path = 't.jsonl'; promptFile = 'hover-card-test.md'; createdAt = '2026-10-15T04:40:00.0000000Z' }
    $so = { param($n, $f) New-NvOverlayCardCase "source: $n" 'source' $f }
    & $so 'O1 a session with its text entry' @{ row = $sess; lines = $done; text = [ordered]@{ path = 't.jsonl'; prompt = 'the pass''s prompt'; typedAt = (Get-NvOverlayCardMs 30) } }
    & $so 'O1b a session whose entry has no prompt' @{ row = $sess; lines = $done; text = [ordered]@{ path = 't.jsonl'; prompt = $null; typedAt = $null } }
    & $so 'O2 a session with no entry' @{ row = $sess; lines = $done }
    & $so 'O2b a session whose entry path is gone' @{ row = $sess; text = [ordered]@{ path = 'gone.jsonl'; prompt = 'p'; typedAt = 5 } }
    & $so 'O3 a cut-off row''s path' @{ row = (Get-NvOverlayCardRow 'cutoff' 'cutoff'); lines = $done; cutoffPath = 't.jsonl' }
    & $so 'O4 a cut-off row''s path gone' @{ row = (Get-NvOverlayCardRow 'cutoff' 'cutoff'); cutoffPath = 'gone.jsonl' }
    & $so 'O5 a recent chat found by its slug' @{ row = (Get-NvOverlayCardRow 'recent' 'recent'); lines = $done; recent = $true }
    & $so 'O5b a recent chat with no id' @{ row = (Get-NvOverlayCardRow 'recent' 'recent' @{ sessionId = '' }); lines = $done; recent = $true }
    & $so 'O6 a claude job: its prompt and when' @{ row = $jobRow; lines = $done; job = $jobDef; promptText = "the job's own prompt`nin two lines" }
    & $so 'O7 a codex job: no path' @{ row = (Get-NvOverlayCardRow 'queued' 'job' @{ key = 'j:hc1'; provider = 'codex' }); lines = $done; job = (Get-NvOverlayCardJob 'codex' $jobDef.createdAt); promptText = "the job's own prompt`nin two lines" }
    & $so 'O8 the path is a folder' @{ row = (Get-NvOverlayCardRow 'cutoff' 'cutoff'); cutoffPath = 'home' }
    & $so 'O9 a job with an empty prompt file' @{ row = $jobRow; lines = $done; job = $jobDef; promptText = '   ' }
    & $so 'O10 a job with a header on its prompt' @{ row = $jobRow; job = $jobDef; promptText = "<!-- chatq: x -->`n`n  the  prompt  " }
    & $so 'O11 a job of another key' @{ row = (Get-NvOverlayCardRow 'queued' 'job' @{ key = 'j:other' }); job = $jobDef; promptText = 'p' }
    & $so 'O12 a job with no created time' @{ row = $jobRow; job = (Get-NvOverlayCardJob 'claude' $null); promptText = 'p' }
    & $so 'O13 the kind in capitals' @{ row = (Get-NvOverlayCardRow 'busy' 'SESSION'); lines = $done; text = [ordered]@{ path = 't.jsonl'; prompt = 'x'; typedAt = 1 } }
    & $so 'O14 an unknown kind' @{ row = (Get-NvOverlayCardRow 'busy' 'notice'); lines = $done; text = [ordered]@{ path = 't.jsonl'; prompt = 'x'; typedAt = 1 } }

    # --- models ---------------------------------------------------------------
    $mc = { param($n, $f) New-NvOverlayCardCase "card: $n" 'card' ($f + @{ nowMs = (Get-NvOverlayCardMs 0) }) }
    $txt = { param($p) [ordered]@{ path = 't.jsonl'; prompt = $p; typedAt = (Get-NvOverlayCardMs 30) } }
    & $mc 'C1 busy' @{ row = (Get-NvOverlayCardRow 'busy'); lines = $busy }
    & $mc 'C2 waiting: Allow Bash' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = $busy }
    & $mc 'C3 waiting: AskUserQuestion' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = @((& $P 'pick one' 3), (& $L 'q1' 'AskUserQuestion' '{"questions":[{"question":"Which card should I build?","header":"Card","multiSelect":false,"options":[{"label":"A","description":"the first"},{"label":"B","description":"the second"}]}]}' 2)) }
    & $mc 'C4 waiting: ExitPlanMode' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = @((& $P 'plan it' 3), (& $L 'x1' 'ExitPlanMode' '{"plan":"\n# The hover card\n\nStep one","planFilePath":"C:\\x\\plan.md"}' 2)) }
    & $mc 'C5 needs-input with its words' @{ row = (Get-NvOverlayCardRow 'needs-input' 'session' @{ detail = 'input needed' }); lines = $busy }
    & $mc 'C6 needs-input, no transcript' @{ row = (Get-NvOverlayCardRow 'needs-input') }
    & $mc 'C7 a question with a secret' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = @((& $P 'push it' 3), (& $L 'q2' 'AskUserQuestion' '{"questions":[{"question":"Push to https://me:hunter2@example.com/r.git now?","header":"Push","multiSelect":false,"options":[{"label":"Yes","description":"push"}]}]}' 2)) }
    & $mc 'C8 a plan with a secret' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = @((& $P 'plan the push' 3), (& $L 'x2' 'ExitPlanMode' '{"plan":"git push https://me:hunter2@example.com/r.git","planFilePath":"C:\\x\\plan.md"}' 2)) }
    & $mc 'C9 running with its words' @{ row = (Get-NvOverlayCardRow 'running' 'session' @{ stateWords = 'running 2m' }); lines = $done }
    & $mc 'C10 busy with its words' @{ row = (Get-NvOverlayCardRow 'busy' 'session' @{ detail = 'thinking' }); lines = $done }
    & $mc 'C11 busy on no call' @{ row = (Get-NvOverlayCardRow 'busy'); lines = $done }
    & $mc 'C12 idle: FINISHED' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $done }
    & $mc 'C13 idle: STOPPED' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $stop }
    & $mc 'C14 recent' @{ row = (Get-NvOverlayCardRow 'recent' 'session' @{ where = $null }); lines = $done }
    & $mc 'C15 idle, no transcript: the row''s time' @{ row = (Get-NvOverlayCardRow 'idle') }
    & $mc 'C16 cut off' @{ row = (Get-NvOverlayCardRow 'cutoff' 'cutoff' @{ detail = 'cut off - session limit, resets 17:00' }); lines = $done; cutoffPath = 't.jsonl' }
    & $mc 'C17 queued' @{ row = (Get-NvOverlayCardRow 'queued' 'job' @{ stateWords = 'queued, sends at 17:00'; where = 'run'; key = 'j:hc9' }) }
    & $mc 'C18 a todo list with items left' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $todo }
    & $mc 'C19 a todo list all done' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $todo2 }
    & $mc 'C20a a todo list with a secret and a long one' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $P 'push it' 5), (& $L 't3' 'TodoWrite' $todoSecret 4), (& $R 't3' 3.9)) }
    & $mc 'C20b a todo list of 22' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $P 'many' 5), (& $L 't4' 'TodoWrite' $todoMany 4), (& $R 't4' 3.9)) }
    & $mc 'C21 ten turns' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $talk }
    & $mc 'C22 a job''s prompt wins' @{ row = (Get-NvOverlayCardRow 'running' 'job' @{ key = 'j:hc1' }); lines = $busy; job = $jobDef; promptText = "the job's own prompt`nin two lines" }
    & $mc 'C23 the pass''s prompt with a far tail' @{ row = (Get-NvOverlayCardRow 'busy'); lines = $far; size = 4096; text = (& $txt 'the pass''s prompt') }
    & $mc 'C24 Claude Code''s copy, with no time' @{ row = (Get-NvOverlayCardRow 'busy'); lines = $far; size = 4096 }
    & $mc 'C25 a prompt after the last words' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $slash }
    & $mc 'C26 the tail''s prompt over the pass''s' @{ row = (Get-NvOverlayCardRow 'busy'); lines = $ide; text = (& $txt 'the pass''s prompt') }
    & $mc 'C27 a picture alone: no prompt shown' @{ row = (Get-NvOverlayCardRow 'idle'); lines = ($old + @((Get-NvOverlayCardLast 'the old prompt'), $pic0Line)); text = (& $txt 'the pass''s prompt') }
    New-NvOverlayCardCase 'card: C28 no row' 'card' @{ row = $null; nowMs = (Get-NvOverlayCardMs 0) }
    & $mc 'C29 status in capitals' @{ row = (Get-NvOverlayCardRow 'Busy'); lines = $busy }
    & $mc 'C30 an MCP tool with no name' @{ row = (Get-NvOverlayCardRow 'busy'); lines = @((& $P 'go' 3), (& $L 'm2' 'mcp__x__' '{"query":"find it"}' 1)) }
    & $mc 'C31 a time out of range' @{ row = (Get-NvOverlayCardRow 'idle' 'session' @{ since = 300000000000000 }) }
    & $mc 'C32 a title that is a date' @{ row = (Get-NvOverlayCardRow 'idle' 'session' @{ title = '2026-10-15T01:00:00Z' }); lines = $done }
    & $mc 'C33 a prompt sent after the reply was said, at a later time' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $P 'first' 9), (& $T 'reply' 8)); text = [ordered]@{ path = 't.jsonl'; prompt = 'a later prompt'; typedAt = (Get-NvOverlayCardMs 1) } }
    & $mc 'C34 waiting on a row, the call not the open one' @{ row = (Get-NvOverlayCardRow 'waiting' 'session' @{ detail = 'asks' }); lines = $done }
    & $mc 'C35 a waiting row with an MCP tool' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = @((& $P 'go' 3), (& $L 'm3' 'mcp__srv__doit' '{"query":"find it"}' 1)) }
    & $mc 'C36 a long path of Write' @{ row = (Get-NvOverlayCardRow 'busy'); lines = @((& $P 'go' 3), (& $L 'w3' 'Write' '{"file_path":"C:\\p\\hc\\src\\some\\deeply\\nested\\folder\\file.ps1","content":"x"}' 1)) }
    & $mc 'C37 a date prompt text' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $P '2026-10-15T01:00:00Z' 3), (& $T 'ok' 2)) }
    # these read the transcript the pass has for the chat: a session row with no text entry has none
    $tx0 = [ordered]@{ path = 't.jsonl'; prompt = $null; typedAt = $null }
    & $mc 'C38 calls among the turns, both turns' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $twoTurns; text = $tx0 }
    & $mc 'C39 busy: the open call is the foot, not the stream' @{ row = (Get-NvOverlayCardRow 'busy'); lines = $busy; text = $tx0 }
    & $mc 'C40 waiting: the open call is the foot, not the stream' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = $busy; text = $tx0 }
    & $mc 'C41 idle: an open call nobody shows is in the stream' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $busy; text = $tx0 }
    & $mc 'C42 TodoWrite left out, a call with no time' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $mixed; text = $tx0 }
    & $mc 'C43 calls either side of a reply, a prompt sent after it' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $L 'a2' 'Read' '{"file_path":"C:\\p\\hc\\a.ps1"}' 8.5), (& $R 'a2' 8.4), (& $T 'reply' 8), (& $L 'a3' 'Grep' '{"pattern":"x","path":"C:\\p\\hc"}' 5), (& $R 'a3' 4.9)); text = [ordered]@{ path = 't.jsonl'; prompt = 'a later prompt'; typedAt = (Get-NvOverlayCardMs 1) } }
    & $mc 'C44 calls with Claude Code''s copy of the prompt, no time' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((Get-NvOverlayCardLast 'the old prompt'), (& $L 'f1' 'Read' '{"file_path":"C:\\p\\hc\\a.ps1"}' 5), (& $R 'f1' 4.9), (& $T 'reply' 4)); text = $tx0 }
    & $mc 'C45 45 calls: the newest 40' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $many; text = $tx0 }
    & $mc 'C46 calls and no reply or prompt' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $L 'z1' 'Read' '{"file_path":"C:\\p\\hc\\a.ps1"}' 5), (& $R 'z1' 4.9)); text = $tx0 }
    # every state with the transcript taking part: the pass has its text entry (or the row names the file)
    $askQ = '{"questions":[{"question":"Which card should I build?","header":"Card","multiSelect":false,"options":[{"label":"A","description":"the first"},{"label":"B","description":"the second"}]}]}'
    $planX = '{"plan":"\n# The hover card\n\nStep one","planFilePath":"C:\\x\\plan.md"}'
    $withCalls = { param($last) @((& $P 'make the card' 9), (& $T 'Reading the panel first.' 8), (& $L 'r1' 'Read' '{"file_path":"C:\\p\\hc\\src\\overlay-windows.ps1"}' 7), (& $R 'r1' 6.9), $last) }
    $tx1 = [ordered]@{ path = 't.jsonl'; prompt = 'the pass''s prompt'; typedAt = (Get-NvOverlayCardMs 30) }
    $jobPrompt = "the job's own prompt`nin two lines"
    $runJob = Get-NvOverlayCardRow 'running' 'job' @{ key = 'j:hc1'; stateWords = 'running 2m' }
    $qJob = Get-NvOverlayCardRow 'queued' 'job' @{ key = 'j:hc1'; stateWords = 'queued, sends at 17:00'; where = 'run' }
    $cut = Get-NvOverlayCardRow 'cutoff' 'cutoff' @{ detail = 'cut off - session limit, resets 17:00' }
    $rec = Get-NvOverlayCardRow 'recent' 'recent' @{ where = $null }
    & $mc 'C47 waiting with AskUserQuestion open, calls before it' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = (& $withCalls (& $L 'q1' 'AskUserQuestion' $askQ 1)); text = $tx0 }
    & $mc 'C48 waiting with ExitPlanMode open, calls before it' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = (& $withCalls (& $L 'x1' 'ExitPlanMode' $planX 1)); text = $tx0 }
    & $mc 'C49 waiting with another tool open: Allow Bash' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = $busy; text = $tx0 }
    & $mc 'C50 waiting with an MCP tool open' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = (& $withCalls (& $L 'm3' 'mcp__srv__doit' '{"query":"find it"}' 1)); text = $tx0 }
    & $mc 'C51 waiting, the transcript has no open call' @{ row = (Get-NvOverlayCardRow 'waiting' 'session' @{ detail = 'asks' }); lines = $done; text = $tx0 }
    & $mc 'C52 waiting with a question that has a secret' @{ row = (Get-NvOverlayCardRow 'waiting'); lines = @((& $P 'push it' 3), (& $L 'q2' 'AskUserQuestion' '{"questions":[{"question":"Push to https://me:hunter2@example.com/r.git now?","header":"Push","multiSelect":false,"options":[{"label":"Yes","description":"push"}]}]}' 2)); text = $tx0 }
    & $mc 'C53 needs-input: the open call is not its words' @{ row = (Get-NvOverlayCardRow 'needs-input' 'session' @{ detail = 'input needed' }); lines = $busy; text = $tx0 }
    & $mc 'C54 needs-input, no detail, a transcript' @{ row = (Get-NvOverlayCardRow 'needs-input'); lines = $done; text = $tx0 }
    & $mc 'C55 running job: the open call, the job''s prompt' @{ row = $runJob; lines = $busy; job = $jobDef; promptText = $jobPrompt }
    & $mc 'C56 running job with no open call' @{ row = $runJob; lines = $done; job = $jobDef; promptText = $jobPrompt }
    & $mc 'C57 running session: the open call' @{ row = (Get-NvOverlayCardRow 'running' 'session' @{ stateWords = 'running 2m' }); lines = $busy; text = $tx0 }
    & $mc 'C58 busy with the pass''s prompt and an open call' @{ row = (Get-NvOverlayCardRow 'busy'); lines = $busy; text = $tx1 }
    & $mc 'C59 cut off with an open call in the transcript' @{ row = $cut; lines = $busy; cutoffPath = 't.jsonl' }
    & $mc 'C60 cut off, the limit message after a reply' @{ row = (Get-NvOverlayCardRow 'cutoff' 'cutoff' @{ detail = 'cut off - weekly limit' }); lines = $noise; cutoffPath = 't.jsonl' }
    & $mc 'C61 queued job with its transcript and prompt' @{ row = $qJob; lines = $done; job = $jobDef; promptText = $jobPrompt }
    & $mc 'C62 queued job with a transcript, no prompt file' @{ row = $qJob; lines = $busy; job = $jobDef }
    & $mc 'C63 idle STOPPED: an interrupted turn' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $stop; text = $tx0 }
    & $mc 'C64 idle, stopped and then a prompt: not stopped' @{ row = (Get-NvOverlayCardRow 'idle'); lines = ($stop + @((& $P 'no, push to the fork' 1))); text = $tx0 }
    & $mc 'C65 idle STOPPED with the pass''s prompt' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $stop; text = $tx1 }
    & $mc 'C66 idle FINISHED: the reply''s time' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $done; text = $tx0 }
    & $mc 'C67 idle FINISHED with the pass''s prompt' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $done; text = $tx1 }
    & $mc 'C68 idle with items left in a todo list' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $todo; text = $tx0 }
    & $mc 'C69 idle, six turns of talk' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $talk; text = $tx0 }
    & $mc 'C70 recent: FINISHED, found by its slug' @{ row = $rec; lines = $done; recent = $true }
    & $mc 'C71 recent: STOPPED, found by its slug' @{ row = $rec; lines = $stop; recent = $true }
    & $mc 'C72 recent with no transcript file' @{ row = $rec; recent = $true }
    # control and format characters out of a title and a prompt, bar the joiner of an emoji and white space: a
    # right-to-left override and an isolate (\p{Cf}), a bell (\p{Cc}), the joiner in a family, a tab in the title,
    # and a flag's tag character, \p{Cf} past the BMP, which .NET (a surrogate pair is \p{Cs}) leaves
    $fam = [char]::ConvertFromUtf32(0x1F468) + [char]0x200D + [char]::ConvertFromUtf32(0x1F469)
    $rlo = U '\u202E'
    $wild = "re${rlo}dact ${fam} " + (U '\u2066') + 'isolated' + (U '\u0007') + 'bell ' + [char]::ConvertFromUtf32(0xE0067)
    $wildRow = Get-NvOverlayCardRow 'idle' 'session' @{ title = "ti${rlo}tle ${fam}`tafter" }
    & $mc 'C73 a title and prompts with control and format characters' @{ row = $wildRow; lines = @((& $P "older $wild" 9), (& $T 'first answer' 8), (& $P "newest $wild" 5), (& $T 'last answer' 4)); text = $tx0 }
    & $mc 'C74 the pass''s prompt with them' @{ row = $wildRow; lines = @((& $T 'a reply' 4)); text = (& $txt $wild) }
    & $mc 'C75 a job''s prompt with them' @{ row = (Get-NvOverlayCardRow 'running' 'job' @{ key = 'j:hc1'; title = "ti${rlo}tle" }); lines = $done; job = $jobDef; promptText = $wild }
    # a long prompt and a long reply are shown whole, a fence one line
    $longP = 'long prompt ' * 40
    $longT = ('A long reply. ' * 30) + '\n\n## Steps\n\nrun it:\n\n```bash\none\ntwo\n```\n\nthen ' + ('more ' * 80)
    & $mc 'C76 a long prompt and a long reply, whole, in the talk too' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $P $longP 9), (& $T $longT 8), (& $P $longP 5), (& $T $longT 4)); text = $tx0 }
    # what the user answered: their words in the talk, the newest turn's among its prompt, calls and reply by time
    & $mc 'C77 an answer between the prompt and the reply' @{ row = (Get-NvOverlayCardRow 'idle'); lines = $aOne; text = $tx0 }
    & $mc 'C78 an answer after the reply it followed' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $P 'pick one' 9), (& $T 'Which one do you want?' 8.5), (& $L 'q1' 'AskUserQuestion' $askIn 8), (Get-NvOverlayCardAnswer 'q1' 7 $q1 '{"Which card?":"B"}')); text = $tx0 }
    & $mc 'C79 an answer of an earlier turn, in the talk' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $P 'first ask' 20), (& $L 'q1' 'AskUserQuestion' $askIn 19), (Get-NvOverlayCardAnswer 'q1' 18 $q1 '{"Which card?":"B"}'), (& $T 'Did B.' 17), (& $P 'second ask' 10), (& $T 'Done.' 9)); text = $tx0 }
    & $mc 'C80 two questions, one answered under Other' @{ row = (Get-NvOverlayCardRow 'idle'); lines = (& $asked $q2 '{"Second?":"go on, but do not push\nuntil I say","First?":"x"}' 7); text = $tx0 }
    & $mc 'C81 a declined question shows nothing' @{ row = (Get-NvOverlayCardRow 'idle'); lines = @((& $P 'pick one' 9), (& $L 'q1' 'AskUserQuestion' $askIn 8), (Get-NvOverlayCardUser '[{"type":"tool_result","content":"The user doesn''t want to proceed with this tool use.","is_error":true,"tool_use_id":"toolu_q1"}]' 7 ',"toolUseResult":"User rejected tool use","toolDenialKind":"user-rejected"'), (& $T 'Understood.' 6)); text = $tx0 }
} -Expect {
    param($In, $Name)
    $u8 = $script:NvUtf8
    $ans = switch ([string]$In.kind) {
        'secrets' { Use-NvOverlayTextZone $In { [string](Hide-ChatqSecrets ([string]$In.text)) } }
        'fn' {
            Use-NvOverlayTextZone $In {
                switch ([string]$In.fn) {
                    'excerpt' { [string](Get-ChatqExcerpt ([string]$In.text) ([int]$In.max)) }
                    'whole' { [string](Get-ChatOverlayCardWhole ([string]$In.text)) }
                    'limit' { [string](Limit-ChatqText ([string]$In.text) ([int]$In.max) -Ellipsis:([bool]$In.ellipsis)) }
                    'jsonText' { [string](Get-ChatOverlayJsonText ([string]$In.raw) ([int]$In.max)) }
                    'toolArg' { [string](Get-ChatOverlayToolArg ([string]$In.name) ([string]$In.json)) }
                    'cardArg' { [string](Format-ChatOverlayCardArg ([string]$In.name) ([string]$In.arg) ([string]$In.cwd)) }
                    'cardTime' {
                        $now = [datetime]::ParseExact([string]$In.now, 'yyyy-MM-dd HH:mm', [cultureinfo]::InvariantCulture)
                        try { [string](Format-ChatOverlayCardTime $In.ms $now) } catch { [ordered]@{ error = $true } }
                    }
                    'stamp' { $t = [string]$In.text; Get-ChatOverlayCardStamp $t 0 $t.Length -Last:([bool]$In.last) }
                    'prompt' { $t = [string]$In.text; Get-ChatOverlayCardPrompt $t 0 $t.Length -Typed:([bool]$In.typed) }
                }
            }
        }
        'tail' {
            $dir = Enter-NvData $Name
            $p = Join-Path $dir 't.jsonl'
            if (-not ((Get-NvHas $In 'missing') -and $In.missing)) {
                $eol = if (Get-NvHas $In 'eol') { [string]$In.eol } else { '' }
                [IO.File]::WriteAllBytes($p, (Get-NvOverlayCardBytes $In.lines $eol))
            }
            Use-NvOverlayTextZone $In {
                $t = if (Get-NvHas $In 'size') { Read-ChatOverlayCardTail $p ([int]$In.size) } else { Read-ChatOverlayCardTail $p }
                Get-NvOverlayCardTailAnswer $t
            }
        }
        { $_ -in 'source', 'card' } {
            $dir = Enter-NvData $Name
            $rig = Get-NvOverlayCardRig $In $dir
            Use-NvOverlayTextZone $In {
                if ($null -eq $rig.Row) { return $null }
                $src = Get-ChatOverlayCardSource $rig.Ctx $rig.Row
                if ([string]$In.kind -eq 'source') {
                    $rel = { param($x) if ($x) { ([string]$x).Substring($dir.Length + 1).Replace('\', '/') } else { $null } }
                    $known = { param($k) if ($k) { [ordered]@{ text = [string]$k.Text; at = $k.At } } else { $null } }
                    return [ordered]@{ path = (& $rel $src.Path); prompt = (& $known $src.Prompt); known = (& $known $src.Known) }
                }
                try {
                    $tail = if ($src.Path) { if (Get-NvHas $In 'size') { Read-ChatOverlayCardTail $src.Path ([int]$In.size) } else { Read-ChatOverlayCardTail $src.Path } } else { $null }
                    $model = Get-ChatOverlayCardModel $rig.Row $tail $src ([int64]$In.nowMs)
                    $j = ConvertTo-Json -InputObject $model -Depth 6 -Compress
                    return (Read-NvJson ($u8.GetString($u8.GetBytes($j))))
                }
                catch { return [ordered]@{ error = $true } }
            }
        }
    }
    return (Get-NvOverlayCardClean $ans)
}
