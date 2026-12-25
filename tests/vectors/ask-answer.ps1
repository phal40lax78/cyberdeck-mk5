# tests/vectors/ask-answer.ps1: native/vectors/ask-answer.json.
# What the ask hook takes as the phone's answer: the real Test-ChatqAskAnswer
# (src/ask.ps1) over a sealed message in input.ans.raw (a chatq1 from an
# alert's page or a chatq3c from the board), opened with input.master, the
# phone's key D as hex (null: no phone paired), against the hook's own record
# input.req {rid, digest, atMs, untilMs (Unix milliseconds), questions (the
# raw JSON)}; input.used lists the nonces taken before.
# -> {ok, why, answers: [{k, v}], taken: the nonce this call took, or null}.
# Read by native/crates/chatq-send/tests/ask_answer_vectors.rs, which gives
# chatq_send::answer::ask the same files.
#
# The first two cases are tests/fixtures/ask-vector.json's messages, sealed by
# Node's crypto; the rest are sealed here by Protect-ChatqReplyMessage and
# Protect-ChatqComposeMessage with a fixed iv, so they are the same bytes every
# time. A payload that does not read as UTF-8 or as JSON fails with .NET's own
# exception text, which native does not reproduce: its why is cut at
# 'could not be read'. A payload that is a list, a version written 1.0 (5.1
# keeps it as text '1.0', pwsh 7 reads a double) and a ts written 0x10 (only
# pwsh 7 reads it) are no cases: the editions differ.

$script:NvAnsKey = '000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f'
$script:NvAnsKey2 = 'f0e1d2c3b4a5968778695a4b3c2d1e0f00112233445566778899aabbccddeeff'
$script:NvAnsIv = ConvertFrom-NvHex '101112131415161718191a1b1c1d1e1f'
$script:NvAnsQs = '[{"question":"Which one?","header":"Pick","multiSelect":false,"options":[{"label":"A","description":"first"},{"label":"B","description":"second"},{"label":"C","description":"third"}]},{"question":"Which more?","header":"Many","multiSelect":true,"options":[{"label":"x","description":"ex"},{"label":"y","description":"why"},{"label":"z","description":"zed"}]}]'
$script:NvAnsTs = 1790000000000
$script:NvAnsRid = 'mnopqrstuv'
$script:NvAnsQh = 'QUJDREVGR0hJSktMTU5PUA'
$script:NvAnsNonce = 'AAAAAAAAAAAAAAAAAAAAAA'

function New-NvAnsPayload([string]$Layout, $Over) {
    # the JSON text of a payload, field by field in the page's order; $Over maps
    # a field to its JSON literal, or $null to leave it out
    $f = if ($Layout -eq 'compose') {
        [ordered]@{ v = '3'; act = '"answer"'; h = '"k3m2qa"'; id = '"1a2b3c4d"'; rid = ('"' + $script:NvAnsRid + '"'); qh = ('"' + $script:NvAnsQh + '"'); a = '[[0],[1,2]]'; o = '["","free text \ud55c\uae00"]'; nonce = ('"' + $script:NvAnsNonce + '"'); ts = [string]$script:NvAnsTs }
    }
    else {
        [ordered]@{ v = '1'; act = '"answer"'; text = '""'; nonce = ('"' + $script:NvAnsNonce + '"'); ts = [string]$script:NvAnsTs; rid = ('"' + $script:NvAnsRid + '"'); qh = ('"' + $script:NvAnsQh + '"'); a = '[[0],[1,2]]'; o = '["","free text \ud55c\uae00"]' }
    }
    if ($Over) { foreach ($k in @($Over.Keys)) { if ($null -eq $Over[$k]) { $f.Remove($k) } else { $f[$k] = [string]$Over[$k] } } }
    return ('{' + ((@(foreach ($k in $f.Keys) { '"' + $k + '":' + $f[$k] })) -join ',') + '}')
}

function Protect-NvAnsMessage([string]$Layout, [string]$Payload, [string]$KeyHex = $script:NvAnsKey) {
    $b64 = ConvertTo-ChatqB64Url (ConvertFrom-NvHex $KeyHex)
    if ($Layout -eq 'compose') { return (Protect-ChatqComposeMessage -Key $b64 -Cid 'klmnopqrst' -Payload $Payload -Iv $script:NvAnsIv) }
    return (Protect-ChatqReplyMessage -Key $b64 -Aid 'abcdefghij' -Payload $Payload -Iv $script:NvAnsIv)
}

function Edit-NvAnsMac([string]$Message) {
    # the MAC's first character changed: its last one carries bits no decoder reads
    $p = $Message -split '\.'
    $p[4] = $(if ($p[4][0] -ceq 'A') { 'B' } else { 'A' }) + $p[4].Substring(1)
    return ($p -join '.')
}

function New-NvAnsCase {
    param([string]$Name, $Raw, $Master = $script:NvAnsKey, $Used = @(), $Req = $null, $Ans = $null, [string]$Device)
    $r = [ordered]@{ rid = $script:NvAnsRid; digest = $script:NvAnsQh; atMs = ($script:NvAnsTs - 10000); untilMs = ($script:NvAnsTs + 600000); questions = $script:NvAnsQs }
    if ($Req) { foreach ($k in @($Req.Keys)) { $r[$k] = $Req[$k] } }
    $a = if ($Ans) { $Ans } else { [ordered]@{ raw = $Raw } }
    $in = [ordered]@{ master = $Master }
    if ($Device) { $in['device'] = $Device }
    $in['req'] = $r; $in['ans'] = $a; $in['used'] = @($Used | Where-Object { $null -ne $_ })
    return [ordered]@{ name = "ask: $Name"; input = $in }
}

Register-NvVector -Name 'ask-answer' -About 'Test-ChatqAskAnswer (src/ask.ps1) over input.ans.raw, a sealed chatq1 or chatq3c, opened with input.master (the phone''s key D, hex; null is no phone paired), against input.req {rid, digest, atMs, untilMs, questions}, with the nonces in input.used taken already. -> {ok, why (cut at ''could not be read'' where .NET''s exception text follows), answers: [{k, v}], taken: the nonce this call took}. Rust: chatq_send::answer::ask' -Cases {
    $fix = Get-Content -Raw -LiteralPath (Join-Path $root 'tests/fixtures/ask-vector.json') | ConvertFrom-Json
    $c = { param($n, $raw, $over = $null) New-NvAnsCase $n $raw -Used $over.used -Master $(if ($over -and $over.Contains('master')) { $over.master } else { $script:NvAnsKey }) -Req $over.req -Ans $over.ans }
    $alert = { param($over, $key = $script:NvAnsKey) Protect-NvAnsMessage 'alert' (New-NvAnsPayload 'alert' $over) $key }
    $compose = { param($over, $key = $script:NvAnsKey) Protect-NvAnsMessage 'compose' (New-NvAnsPayload 'compose' $over) $key }
    $good = & $alert $null

    New-NvAnsCase 'the fixture chatq1, sealed by Node' $fix.alertMessage
    New-NvAnsCase 'the fixture chatq3c, sealed by Node' $fix.composeMessage
    & $c 'a chatq1 sealed here' $good
    & $c 'a chatq3c sealed here' (& $compose $null)
    & $c 'version 2 of a chatq1' (& $alert @{ v = '2' })
    & $c 'version 1 written as text' (& $alert @{ v = '"1"' })
    & $c 'version 3 in a chatq1' (& $alert @{ v = '3' })
    & $c 'version 3 written as text in a chatq3c' (& $compose @{ v = '"3"' })
    & $c 'version 1 in a chatq3c' (& $compose @{ v = '1' })
    & $c 'version 2 in a chatq3c' (& $compose @{ v = '2' })
    & $c 'no version' (& $alert @{ v = $null })
    & $c 'no act, which the opener refuses' (& $alert @{ act = $null })
    & $c 'an empty act, which the opener refuses' (& $alert @{ act = '""' })
    & $c 'a null act' (& $alert @{ act = 'null' })
    & $c 'act in another case' (& $alert @{ act = '"ANSWER"' })
    & $c 'act prompt, as an ordinary reply' (& $alert @{ act = '"prompt"' })
    & $c 'act answerx' (& $alert @{ act = '"answerx"' })
    & $c 'act permit' (& $compose @{ act = '"permit"' })
    & $c 'act a number' (& $alert @{ act = '5' })

    & $c 'another question''s rid' (& $alert @{ rid = '"abcdefghij"' })
    & $c 'the rid in capitals (-cne is case-sensitive)' (& $alert @{ rid = '"MNOPQRSTUV"' })
    & $c 'no rid' (& $alert @{ rid = $null })
    & $c 'a rid that is a number' (& $alert @{ rid = '5' })
    & $c 'another digest' (& $alert @{ qh = '"QUJDREVGR0hJSktMTU5PUB"' })
    & $c 'the digest in another case' (& $alert @{ qh = '"quJDREVGR0hJSktMTU5PUA"' })
    & $c 'no digest' (& $compose @{ qh = $null })

    $atMs = $script:NvAnsTs - 10000
    $untilMs = $script:NvAnsTs + 600000
    & $c 'a ts a minute before the ask' (& $alert @{ ts = [string]($atMs - 60000) })
    & $c 'a ts a millisecond too early' (& $alert @{ ts = [string]($atMs - 60001) })
    & $c 'a ts a minute after the deadline' (& $alert @{ ts = [string]($untilMs + 60000) })
    & $c 'a ts a millisecond too late' (& $alert @{ ts = [string]($untilMs + 60001) })
    & $c 'a ts as text' (& $alert @{ ts = ('"' + $script:NvAnsTs + '"') })
    & $c 'a ts as text with white space around it' (& $alert @{ ts = ('" ' + $script:NvAnsTs + ' "') })
    & $c 'a ts as a fraction' (& $alert @{ ts = ([string]$script:NvAnsTs + '.5') })
    & $c 'a ts in exponent form' (& $alert @{ ts = '1.79e12' })
    & $c 'a ts as text that is no number' (& $alert @{ ts = '"soon"' })
    & $c 'a ts of NaN as text, which neither bound rejects' (& $alert @{ ts = '"NaN"' })
    & $c 'a ts of nan in lower case (only pwsh 7 reads a NaN)' (& $alert @{ ts = '"nan"' })
    & $c 'a ts of +NaN (only pwsh 7 reads a NaN)' (& $alert @{ ts = '"+NaN"' })
    & $c 'a ts of -NaN with white space (only pwsh 7 reads a NaN)' (& $alert @{ ts = '" -NaN "' })
    & $c 'a ts of null' (& $alert @{ ts = 'null' })
    & $c 'a ts of true' (& $alert @{ ts = 'true' })
    & $c 'no ts' (& $compose @{ ts = $null })
    & $c 'a ts that is a list' (& $alert @{ ts = '[1790000000000]' })

    & $c 'a nonce used before' $good @{ used = @($script:NvAnsNonce) }
    & $c 'a nonce used before, in another case' $good @{ used = @($script:NvAnsNonce.ToLowerInvariant()) }
    & $c 'another nonce used before' $good @{ used = @('BBBBBBBBBBBBBBBBBBBBBB', 'CCCCCCCCCCCCCCCCCCCCCC') }
    & $c 'no nonce' (& $alert @{ nonce = $null })
    & $c 'an empty nonce' (& $alert @{ nonce = '""' })
    & $c 'a nonce that is a number' (& $alert @{ nonce = '7' })
    & $c 'a nonce taken, then the answers do not fit' (& $alert @{ a = '[[0]]' })

    & $c 'no a' (& $alert @{ a = $null })
    & $c 'a of null' (& $alert @{ a = 'null' })
    & $c 'an answer to one question of two' (& $alert @{ a = '[[0]]' })
    & $c 'an answer to three questions of two' (& $alert @{ a = '[[0],[1],[2]]' })
    & $c 'an index that is text' (& $alert @{ a = '[["0"],[1]]' })
    & $c 'an index out of range' (& $alert @{ a = '[[0],[3]]' })
    & $c 'a negative index' (& $alert @{ a = '[[-1],[1]]' })
    & $c 'indexes out of order' (& $alert @{ a = '[[0],[2,1]]' })
    & $c 'an index twice' (& $alert @{ a = '[[0],[1,1]]' })
    & $c 'nothing on a single choice' (& $alert @{ a = '[[],[1]]' })
    & $c 'two on a single choice' (& $alert @{ a = '[[0,1],[1]]' })
    & $c 'nothing on a multiple choice' (& $alert @{ a = '[[0],[]]' })
    & $c 'Other alone on a single choice' (& $alert @{ a = '[[],[1]]'; o = '["my own",""]' })
    & $c 'Other with a choice on a single choice' (& $alert @{ a = '[[0],[1]]'; o = '["my own",""]' })
    & $c 'Other with white space and control characters' (& $alert @{ a = '[[],[0]]'; o = '["x\u0000y\u200bz  ","  and\tmore\n"]' })
    & $c 'no o' (& $alert @{ o = $null })
    & $c 'one Other for two questions' (& $alert @{ o = '[""]' })
    & $c 'Other as a number' (& $alert @{ a = '[[0],[1]]'; o = '["",5]' })
    & $c 'an answer that is a number, one index for a question' (& $alert @{ a = '[0,[1]]' })
    & $c 'a null among the indexes' (& $alert @{ a = '[[0],[null,2]]' })
    & $c 'Other of 501 characters' (& $alert @{ a = '[[],[0]]'; o = ('["' + ('q' * 501) + '",""]') })
    & $c 'no questions at all' $good @{ req = @{ questions = '' } }

    & $c 'a bad MAC' (Edit-NvAnsMac $good)
    & $c 'a bad MAC on a chatq3c' (Edit-NvAnsMac (& $compose $null))
    & $c 'sealed under another key' (& $alert $null $script:NvAnsKey2)
    & $c 'no phone paired' $good @{ master = $null }
    & $c 'a phone key of 31 bytes' $good @{ master = $script:NvAnsKey.Substring(0, 62) }
    & $c 'white space around the message' ("  `r`n" + $good + "`t ")
    & $c 'white space before a chatq3c, which is read as a chatq1' ("  " + (& $compose $null))
    & $c 'an empty message' ''
    & $c 'a message of another kind' ($good -replace '^chatq1\.', 'chatq1c.')
    & $c 'the prefix in capitals' ($good -replace '^chatq1\.', 'CHATQ1.')
    & $c 'four parts' (($good -split '\.')[0..3] -join '.')
    & $c 'six parts' ($good + '.x')
    & $c 'an id of capitals' ($good -replace '^chatq1\.abcdefghij\.', 'chatq1.ABCDEFGHIJ.')
    $p = @($good -split '\.')
    $p[2] = 'EBES'
    & $c 'an iv that is not 16 bytes' ($p -join '.')
    & $c 'text that is no base64' ($good -replace '\.[^.]+$', '.!!!')
    & $c 'the raw in another case of the name' $null @{ ans = [ordered]@{ Raw = $good } }
    & $c 'no raw' $null @{ ans = [ordered]@{ act = 'answer' } }
    & $c 'a raw that is a number' $null @{ ans = [ordered]@{ raw = 5 } }

    # a payload the opener cannot read
    $ks = Get-ChatqReplyKeys (ConvertFrom-NvHex $script:NvAnsKey) 'abcdefghij'
    & $c 'a payload that is no JSON' (Protect-NvAnsMessage 'alert' 'not json')
    & $c 'a payload that is null' (Protect-NvAnsMessage 'alert' 'null')
    & $c 'a payload that is a number' (Protect-NvAnsMessage 'alert' '5')
    & $c 'a payload that is a text' (Protect-NvAnsMessage 'alert' '"answer"')
    & $c 'a payload that is an empty object' (Protect-NvAnsMessage 'alert' '{}')
    & $c 'a payload that is not UTF-8' (Protect-ChatqSealed $ks 'chatq1' 'abcdefghij' ([byte[]](0x7B, 0xFF, 0xFE, 0x7D)) $script:NvAnsIv)

    # --- with the desk device's key beside the phone's; the device sends h empty
    $dev = $script:NvAnsKey2
    $d = { param($n, $raw, $used = @()) New-NvAnsCase $n $raw -Used $used -Device $dev }
    $devGood = & $compose @{ h = '""'; o = '["",""]' } $dev
    & $d 'the device key''s answer' $devGood
    & $d 'sealed under neither key' (& $compose @{ h = '""'; o = '["",""]' } ('a5' * 32))
    & $d 'the phone''s chatq1 with a device key present' $good
    & $d 'the phone''s chatq3c with a device key present' (& $compose $null)
    & $d 'the device''s answer with a nonce the phone used' $devGood @($script:NvAnsNonce)
    & $d 'the phone''s answer with a nonce the device used' (& $compose $null) @($script:NvAnsNonce)
    & $d 'a late device answer' (& $compose @{ h = '""'; o = '["",""]'; ts = [string]($untilMs + 60001) } $dev)
}-Expect {
    param($In, $Name)
    $master = if ($null -eq $In.master) { $null } else { ConvertFrom-NvHex ([string]$In.master) }
    $req = [pscustomobject]@{
        Rid = [string]$In.req.rid; Digest = [string]$In.req.digest
        At = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$In.req.atMs).UtcDateTime
        Until = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$In.req.untilMs).UtcDateTime
        Questions = @(Get-ChatqAskQuestionsOf ([string]$In.req.questions))
    }
    $state = @{ Nonces = @{} }
    foreach ($n in @($In.used)) { $state.Nonces[[string]$n] = $true }
    $device = if ($In.PSObject.Properties['device'] -and $null -ne $In.device) { ConvertFrom-NvHex ([string]$In.device) } else { $null }
    $r = Test-ChatqAskAnswer $req $In.ans (Select-ChatqAnswerKey $In.ans $master $device) $state
    $why = if ($null -eq $r.Why) { $null } else { [string]$r.Why -replace 'could not be read: .*\)$', 'could not be read)' }
    $pairs = @()
    if ($r.Ok) { $pairs = @(foreach ($k in $r.Answers.Keys) { [ordered]@{ k = [string]$k; v = [string]$r.Answers[$k] } }) }
    $taken = @($state.Nonces.Keys | Where-Object { @($In.used) -cnotcontains $_ })
    return [ordered]@{ ok = [bool]$r.Ok; why = $why; answers = @($pairs); taken = $(if ($taken.Count) { [string]$taken[0] } else { $null }) }
}
