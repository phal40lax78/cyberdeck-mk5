# tests/vectors/permit-answer.ps1: native/vectors/permit-answer.json.
# What the permit bridge takes as the phone's answer: the real
# Test-ChatqPermitAnswer (src/permit.ps1) over input.ans {raw: the sealed
# message, act: what the watcher's file claims}, opened with input.master (the
# phone's key D as hex; null: no phone paired), against the bridge's own record
# input.req {aid (null: none yet), digest, atMs, untilMs (Unix milliseconds)};
# input.used {nonces, aids} are the ones taken before.
# -> {verdict, note, why, nonce, aid: what this call took, or null}.
# Read by native/crates/chatq-send/tests/permit_answer_vectors.rs, which gives
# chatq_send::answer::permit the same files.
#
# The first case is tests/fixtures/card-vector.json's permitMessage, sealed by
# Node's crypto; the rest are sealed here by Protect-ChatqReplyMessage and
# Protect-ChatqComposeMessage with a fixed iv. A refuse that does not verify
# still refuses (refuse-unverified), when the file or the opened payload
# claims it: every failure case below says which. A payload that does not read
# says why with .NET's exception text, cut at 'could not be read' as
# ask-answer.json does. A note keeps to control characters both PowerShells
# see (U+00AD is a format character only pwsh 7 knows).

$script:NvPaKey = '000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f'
$script:NvPaKey2 = 'f0e1d2c3b4a5968778695a4b3c2d1e0f00112233445566778899aabbccddeeff'
$script:NvPaIv = ConvertFrom-NvHex '101112131415161718191a1b1c1d1e1f'
$script:NvPaAid = 'abcdefghij'
$script:NvPaDigest = '4toRh710vsr7n0tJt7X02Q'
$script:NvPaTs = 1790000000000
$script:NvPaNonce = 'AAAAAAAAAAAAAAAAAAAAAA'

function New-NvPaPayload([string]$Act, $Over) {
    # the JSON text of a payload in the page's order; $Over maps a field to its
    # JSON literal, or $null to leave it out. A permit names its request in h
    $f = [ordered]@{ v = '1'; act = ('"' + $Act + '"'); text = '""'; nonce = ('"' + $script:NvPaNonce + '"'); ts = [string]$script:NvPaTs }
    if ($Act -ceq 'permit') { $f['h'] = ('"' + $script:NvPaDigest + '"') }
    if ($Over) { foreach ($k in @($Over.Keys)) { if ($null -eq $Over[$k]) { $f.Remove($k) } else { $f[$k] = [string]$Over[$k] } } }
    return ('{' + ((@(foreach ($k in $f.Keys) { '"' + $k + '":' + $f[$k] })) -join ',') + '}')
}

function Protect-NvPaMessage([string]$Payload, [string]$KeyHex = $script:NvPaKey, [string]$Aid = $script:NvPaAid, [switch]$Compose) {
    $b64 = ConvertTo-ChatqB64Url (ConvertFrom-NvHex $KeyHex)
    if ($Compose) { return (Protect-ChatqComposeMessage -Key $b64 -Cid $Aid -Payload $Payload -Iv $script:NvPaIv) }
    return (Protect-ChatqReplyMessage -Key $b64 -Aid $Aid -Payload $Payload -Iv $script:NvPaIv)
}

function Edit-NvPaMac([string]$Message) {
    # the MAC's first character changed: its last one carries bits no decoder reads
    $p = $Message -split '\.'
    $p[4] = $(if ($p[4][0] -ceq 'A') { 'B' } else { 'A' }) + $p[4].Substring(1)
    return ($p -join '.')
}

function New-NvPaCase {
    param([string]$Name, $Raw, [string]$Claim = '', $Master = $script:NvPaKey, $Used = $null, $Req = $null, $Ans = $null, [string]$Device)
    $r = [ordered]@{ aid = $script:NvPaAid; digest = $script:NvPaDigest; atMs = ($script:NvPaTs - 10000); untilMs = ($script:NvPaTs + 600000) }
    if ($Req) { foreach ($k in @($Req.Keys)) { $r[$k] = $Req[$k] } }
    $a = if ($Ans) { $Ans } else { [ordered]@{ act = $Claim; raw = $Raw } }
    $u = [ordered]@{ nonces = @(); aids = @() }
    if ($Used) { foreach ($k in @($Used.Keys)) { $u[$k] = @($Used[$k]) } }
    $in = [ordered]@{ master = $Master }
    if ($Device) { $in['device'] = $Device }
    $in['req'] = $r; $in['ans'] = $a; $in['used'] = $u
    return [ordered]@{ name = "permit: $Name"; input = $in }
}

Register-NvVector -Name 'permit-answer' -About 'Test-ChatqPermitAnswer (src/permit.ps1) over input.ans {raw, act}, a sealed message opened with input.master (the phone''s key D, hex; null is no phone paired), against input.req {aid, digest, atMs, untilMs}, with input.used {nonces, aids} taken already. -> {verdict (wait, allow, refuse or refuse-unverified), note, why (cut at ''could not be read'' where .NET''s exception text follows), nonce, aid: what the call took}. Rust: chatq_send::answer::permit' -Cases {
    $fix = Get-Content -Raw -LiteralPath (Join-Path $root 'tests/fixtures/card-vector.json') | ConvertFrom-Json
    $c = { param($n, $raw, $claim = '', $over = $null) New-NvPaCase $n $raw $claim -Used $over.used -Master $(if ($over -and $over.Contains('master')) { $over.master } else { $script:NvPaKey }) -Req $over.req -Ans $over.ans }
    $permit = { param($over = $null) Protect-NvPaMessage (New-NvPaPayload 'permit' $over) }
    $refuse = { param($over = $null) Protect-NvPaMessage (New-NvPaPayload 'refuse' $over) }
    $atMs = $script:NvPaTs - 10000
    $untilMs = $script:NvPaTs + 600000

    New-NvPaCase 'the fixture permit, sealed by Node' $fix.permitMessage 'permit'
    & $c 'a permit' (& $permit) 'permit'
    & $c 'a permit, the file claiming nothing' (& $permit)
    & $c 'a refuse with no note' (& $refuse) 'refuse'
    & $c 'a refuse with a note' (& $refuse @{ text = '"not that one"' }) 'refuse'
    & $c 'a refuse note with control characters, trimmed' (& $refuse @{ text = '"  no\u0000way\u200b \n"' }) 'refuse'
    & $c 'a refuse note of white space only' (& $refuse @{ text = '"  \t "' }) 'refuse'
    & $c 'a refuse note in Hangul' (& $refuse @{ text = '"\ud55c\uae00"' }) 'refuse'
    & $c 'a refuse note of 501 characters' (& $refuse @{ text = ('"' + ('n' * 501) + '"') }) 'refuse'
    & $c 'a refuse note cut between the halves of an emoji' (& $refuse @{ text = ('"' + ('n' * 499) + '\ud83d\ude00tail"') }) 'refuse'
    & $c 'a refuse note that is a number' (& $refuse @{ text = '12' }) 'refuse'
    & $c 'a refuse with no text field' (& $refuse @{ text = $null }) 'refuse'
    & $c 'a refuse naming no request' (& $refuse) 'refuse'
    & $c 'a refuse naming another request' (& $refuse @{ h = '"other"' }) 'refuse'
    & $c 'version 2' (& $permit @{ v = '2' }) 'permit'
    & $c 'version 1 written as text' (& $permit @{ v = '"1"' }) 'permit'
    & $c 'the act in other case, a permit' (& $permit @{ act = '"PERMIT"' }) 'permit'
    & $c 'the act in other case, a refuse' (& $refuse @{ act = '"Refuse"' }) 'refuse'
    & $c 'the claim in other case, a permit that fails' (& $permit @{ h = '"x"' }) 'PERMIT'

    # --- a permit that does not verify waits; a refuse that does not, refuses
    & $c 'a permit for another request' (& $permit @{ h = '"4toRh710vsr7n0tJt7X02R"' }) 'permit'
    & $c 'a permit with its digest in other case' (& $permit @{ h = '"4TORH710vsr7n0tJt7X02Q"' }) 'permit'
    & $c 'a permit naming no request' (& $permit @{ h = $null }) 'permit'
    & $c 'a permit the file claims as a refuse, which it is not' (& $permit @{ h = '"x"' }) 'refuse'
    & $c 'a refuse the file claims as a permit, with a ts outside' (& $refuse @{ ts = '1' }) 'permit'
    & $c 'act prompt' (& $permit @{ act = '"prompt"' }) 'refuse'
    & $c 'act prompt, claimed as a permit' (& $permit @{ act = '"prompt"' }) 'permit'
    & $c 'act answer' (& $permit @{ act = '"answer"' }) ''
    & $c 'no act, which the opener refuses' (& $permit @{ act = $null }) 'refuse'
    & $c 'version 3, which a chatq1 does not take' (& $refuse @{ v = '3' }) 'refuse'
    & $c 'version 3, claimed as a permit' (& $permit @{ v = '3' }) 'permit'
    & $c 'another aid in the request' (& $refuse) 'refuse' @{ req = @{ aid = 'mnopqr2345' } }
    & $c 'another aid in the request, a permit' (& $permit) 'permit' @{ req = @{ aid = 'mnopqr2345' } }
    & $c 'the aid in capitals in the request' (& $refuse) 'refuse' @{ req = @{ aid = 'ABCDEFGHIJ' } }
    & $c 'no aid in the request yet' (& $refuse) 'refuse' @{ req = @{ aid = $null } }
    & $c 'an empty aid in the request' (& $refuse) 'refuse' @{ req = @{ aid = '' } }
    & $c 'sealed under another aid than the request''s' (Protect-NvPaMessage (New-NvPaPayload 'refuse') $script:NvPaKey 'mnopqr2345') 'refuse'
    & $c 'a ts a minute before the ask' (& $refuse @{ ts = [string]($atMs - 60000) }) 'refuse'
    & $c 'a ts a millisecond too early' (& $refuse @{ ts = [string]($atMs - 60001) }) 'refuse'
    & $c 'a ts a minute after the deadline' (& $refuse @{ ts = [string]($untilMs + 60000) }) 'refuse'
    & $c 'a ts a millisecond too late' (& $refuse @{ ts = [string]($untilMs + 60001) }) 'refuse'
    & $c 'a late ts of a permit' (& $permit @{ ts = [string]($untilMs + 60001) }) 'permit'
    & $c 'a ts as text' (& $permit @{ ts = ('"' + $script:NvPaTs + '"') }) 'permit'
    & $c 'a ts that is no number' (& $refuse @{ ts = '"soon"' }) 'refuse'
    & $c 'no ts' (& $refuse @{ ts = $null }) 'refuse'
    & $c 'a ts of NaN as text, which neither bound rejects' (& $permit @{ ts = '"NaN"' }) 'permit'
    & $c 'a ts of nan in lower case (only pwsh 7 reads a NaN)' (& $permit @{ ts = '"nan"' }) 'permit'
    & $c 'a ts of -NaN (only pwsh 7 reads a NaN)' (& $permit @{ ts = '"-NaN"' }) 'permit'
    & $c 'a nonce used before' (& $refuse) 'refuse' @{ used = @{ nonces = @($script:NvPaNonce) } }
    & $c 'a nonce used before, in other case' (& $refuse) 'refuse' @{ used = @{ nonces = @($script:NvPaNonce.ToLowerInvariant()) } }
    & $c 'a nonce used before, on a permit' (& $permit) 'permit' @{ used = @{ nonces = @($script:NvPaNonce) } }
    & $c 'another nonce used before' (& $permit) 'permit' @{ used = @{ nonces = @('BBBBBBBBBBBBBBBBBBBBBB') } }
    & $c 'no nonce' (& $refuse @{ nonce = $null }) 'refuse'
    & $c 'an empty nonce' (& $permit @{ nonce = '""' }) 'permit'
    & $c 'an alert answered before' (& $refuse) 'refuse' @{ used = @{ aids = @($script:NvPaAid) } }
    & $c 'an alert answered before, on a permit' (& $permit) 'permit' @{ used = @{ aids = @($script:NvPaAid) } }
    & $c 'an alert answered before, in capitals' (& $permit) 'permit' @{ used = @{ aids = @($script:NvPaAid.ToUpperInvariant()) } }
    & $c 'another alert answered before' (& $permit) 'permit' @{ used = @{ aids = @('mnopqr2345') } }

    # --- the opener's failures
    & $c 'a bad MAC, claimed a refuse' (Edit-NvPaMac (& $refuse)) 'refuse'
    & $c 'a bad MAC, claimed a refuse in other case' (Edit-NvPaMac (& $refuse)) 'REFUSE'
    & $c 'a bad MAC, claimed a permit' (Edit-NvPaMac (& $permit)) 'permit'
    & $c 'a bad MAC, no claim' (Edit-NvPaMac (& $permit)) ''
    & $c 'sealed under another key, claimed a refuse' (Protect-NvPaMessage (New-NvPaPayload 'refuse') $script:NvPaKey2) 'refuse'
    & $c 'sealed under another key, claimed a permit' (Protect-NvPaMessage (New-NvPaPayload 'permit') $script:NvPaKey2) 'permit'
    & $c 'no phone paired, claimed a refuse' (& $refuse) 'refuse' @{ master = $null }
    & $c 'a phone key of 31 bytes, claimed a permit' (& $permit) 'permit' @{ master = $script:NvPaKey.Substring(0, 62) }
    $cid = Protect-NvPaMessage '{"v":3,"act":"refuse","nonce":"AAAAAAAAAAAAAAAAAAAAAA","ts":1790000000000}' $script:NvPaKey 'klmnopqrst' -Compose
    & $c 'a chatq3c, claimed a refuse' $cid 'refuse'
    & $c 'a chatq3c, claimed a permit' $cid 'permit'
    & $c 'a chatq3c carrying an answer, claimed a refuse' (Protect-NvPaMessage (New-NvPaPayload 'refuse' @{ v = '3' }) $script:NvPaKey $script:NvPaAid -Compose) 'refuse'
    & $c 'white space around the message' ("  `r`n" + (& $permit) + "`t ") 'permit'
    & $c 'an empty message, claimed a refuse' '' 'refuse'
    & $c 'a message of another kind' ((& $refuse) -replace '^chatq1\.', 'chatq1c.') 'refuse'
    & $c 'the prefix in capitals' ((& $refuse) -replace '^chatq1\.', 'CHATQ1.') 'refuse'
    $p = @((& $refuse) -split '\.')
    $p[2] = 'EBES'
    & $c 'an iv that is not 16 bytes' ($p -join '.') 'refuse'
    & $c 'no raw, claimed a refuse' $null '' @{ ans = [ordered]@{ act = 'refuse' } }
    & $c 'the raw and act in other case of the names' $null '' @{ ans = [ordered]@{ ACT = 'refuse'; Raw = (Edit-NvPaMac (& $refuse)) } }
    & $c 'a claim that is a list' (Edit-NvPaMac (& $refuse)) '' @{ ans = [ordered]@{ act = @('refuse'); raw = (Edit-NvPaMac (& $refuse)) } }

    $ks = Get-ChatqReplyKeys (ConvertFrom-NvHex $script:NvPaKey) $script:NvPaAid
    & $c 'a payload that is no JSON, claimed a refuse' (Protect-NvPaMessage 'not json') 'refuse'
    & $c 'a payload that is null, claimed a refuse' (Protect-NvPaMessage 'null') 'refuse'
    & $c 'a payload that is not UTF-8, claimed a permit' (Protect-ChatqSealed $ks 'chatq1' $script:NvPaAid ([byte[]](0x7B, 0xFF, 0xFE, 0x7D)) $script:NvPaIv) 'permit'

    # --- with the desk device's key beside the phone's
    $dev = $script:NvPaKey2
    $d = { param($n, $raw, $claim, $used = $null) New-NvPaCase $n $raw $claim -Used $used -Device $dev }
    $devPermit = Protect-NvPaMessage (New-NvPaPayload 'permit') $dev
    & $d 'the device key''s Allow' $devPermit 'permit'
    & $d 'the device key''s Deny' (Protect-NvPaMessage (New-NvPaPayload 'refuse') $dev) 'refuse'
    & $d 'sealed under neither key, claimed an allow' (Protect-NvPaMessage (New-NvPaPayload 'permit') ('a5' * 32)) 'permit'
    & $d 'sealed under neither key, claimed a refuse' (Protect-NvPaMessage (New-NvPaPayload 'refuse') ('a5' * 32)) 'refuse'
    & $d 'the phone''s Allow with a device key present' (& $permit) 'permit'
    & $d 'the device''s Allow with a nonce the phone used' $devPermit 'permit' @{ nonces = @($script:NvPaNonce) }
    & $d 'the phone''s Allow with a nonce the device used' (& $permit) 'permit' @{ nonces = @($script:NvPaNonce) }
    & $d 'the device''s Allow for an alert answered before' $devPermit 'permit' @{ aids = @($script:NvPaAid) }
    & $d 'a late device Allow' (Protect-NvPaMessage (New-NvPaPayload 'permit' @{ ts = [string]($untilMs + 60001) }) $dev) 'permit'
}-Expect {
    param($In, $Name)
    $master = if ($null -eq $In.master) { $null } else { ConvertFrom-NvHex ([string]$In.master) }
    $req = [pscustomobject]@{
        Aid = $(if ($null -eq $In.req.aid) { $null } else { [string]$In.req.aid }); Digest = [string]$In.req.digest
        At = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$In.req.atMs).UtcDateTime
        Until = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$In.req.untilMs).UtcDateTime
    }
    $state = @{ Nonces = @{}; Aids = @{} }
    foreach ($n in @($In.used.nonces)) { $state.Nonces[[string]$n] = $true }
    foreach ($n in @($In.used.aids)) { $state.Aids[[string]$n] = $true }
    $device = if ($In.PSObject.Properties['device'] -and $null -ne $In.device) { ConvertFrom-NvHex ([string]$In.device) } else { $null }
    $r = Test-ChatqPermitAnswer $req $In.ans (Select-ChatqAnswerKey $In.ans $master $device) $state
    $why = if ($null -eq $r.Why) { $null } else { [string]$r.Why -replace 'could not be read: .*\)$', 'could not be read)' }
    $nonce = @($state.Nonces.Keys | Where-Object { @($In.used.nonces) -cnotcontains $_ })
    $aid = @($state.Aids.Keys | Where-Object { @($In.used.aids) -cnotcontains $_ })
    return [ordered]@{
        verdict = [string]$r.Verdict; note = $(if ($null -eq $r.Note) { $null } else { [string]$r.Note }); why = $why
        nonce = $(if ($nonce.Count) { [string]$nonce[0] } else { $null }); aid = $(if ($aid.Count) { [string]$aid[0] } else { $null })
    }
}
