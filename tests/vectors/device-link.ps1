# tests/vectors/device-link.ps1: native/vectors/device-link.json, the desk
# device's link (docs/desk-device-spec.md 6.2 and 6.3): the handshake's four
# bodies and frames, the proofs and keys derived from the link key and the two
# nonces, sealed frames (AES-256-CBC with PKCS7, then HMAC-SHA256 over kind,
# counter, iv and ciphertext), the length limits checked before a frame is
# taken in, and what each broken rule ends a session with.
#
# There is no PowerShell function for the link: the PC's side is Rust
# (native/overlay/src/device/frame.rs and seal.rs, which run these cases) and
# the device's is C (device/test/, made from this file by a script that is a
# later piece of work). So the Expect block here is an independent reading of
# the spec, written with .NET's HMACSHA256 and Aes and no code shared with
# the Rust: a mistake in one is a mismatch with the other. The limits it works
# out from the body limits (65,536, 8,192, 4,096) the way the spec's text does,
# not from the table's numbers.
#
# Every case is {op, ...}. Bytes are lowercase hex, texts are strings, the
# field names are flat and fixed (the C copy's generator reads them):
#   handshake {L, np, nd}            -> the four bodies and frames, T, ka, the
#                                       proofs, ks and the four direction keys
#   seal {enc, mac, counter, iv, kind, body}  -> {frame}
#   open {enc, mac, from, ready, counter, frame}
#                                    -> {ok, body} or {ok:false, end}; counter
#                                       is the one the opener expects next
#   head {from, ready, head}         -> {ok} or {ok:false, end}: the 4 length
#                                       bytes, and the kind byte when there
#   tamper {L, np, nd, part, at, xor}-> {end:'proof'}: one byte of hello or
#                                       welcome changed on the way
#   welcome {text}                   -> {ok, nd} or {ok:false, end}
# An `end` is the word of frame.rs's End: limit, kind, blocks, mac, counter,
# padding, json, nonce, v, proof.
#
# Output is the same under 5.1 and pwsh 7, so each case has a plain `expect`.

function New-NvDeviceLinkRun([int]$Count, [int]$Start, [int]$Step) {
    # $Count bytes as hex, each $Step more than the last, wrapping at 256
    return (-join @(for ($i = 0; $i -lt $Count; $i++) { (($Start + $i * $Step) % 256).ToString('x2') }))
}

function Get-NvDeviceLinkUtf8([string]$Text) {
    return , [Text.Encoding]::UTF8.GetBytes($Text)
}

function Join-NvDeviceLinkBytes {
    $l = New-Object 'System.Collections.Generic.List[byte]'
    foreach ($p in $args) { $l.AddRange([byte[]]$p) }
    return , $l.ToArray()
}

function ConvertTo-NvDeviceLinkB64([byte[]]$Bytes) {
    # base64url, the '=' trimmed
    return ([Convert]::ToBase64String($Bytes)).TrimEnd('=').Replace('+', '-').Replace('/', '_')
}

function ConvertFrom-NvDeviceLinkB64([string]$Text) {
    # strict, as the spec has it: no padding, nothing outside [A-Za-z0-9_-],
    # never 4n+1 characters. $null where the text is not base64url.
    if ($Text -cnotmatch '\A[A-Za-z0-9_-]*\z' -or $Text.Length % 4 -eq 1) { return $null }
    $s = $Text.Replace('-', '+').Replace('_', '/')
    while ($s.Length % 4) { $s += '=' }
    return , [Convert]::FromBase64String($s)
}

function Get-NvDeviceLinkHmac([byte[]]$Key, [byte[]]$Data) {
    $h = New-Object System.Security.Cryptography.HMACSHA256
    try { $h.Key = $Key; return , $h.ComputeHash($Data) } finally { $h.Dispose() }
}

function Invoke-NvDeviceLinkAes([byte[]]$Key, [byte[]]$Iv, [byte[]]$Data, [string]$Padding, [bool]$Encrypt) {
    $a = [System.Security.Cryptography.Aes]::Create()
    try {
        $a.Mode = [System.Security.Cryptography.CipherMode]::CBC
        $a.Padding = [System.Security.Cryptography.PaddingMode]$Padding
        $a.Key = $Key
        $a.IV = $Iv
        $t = if ($Encrypt) { $a.CreateEncryptor() } else { $a.CreateDecryptor() }
        try { return , $t.TransformFinalBlock($Data, 0, $Data.Length) } finally { $t.Dispose() }
    }
    finally { $a.Dispose() }
}

function Get-NvDeviceLinkKeys([byte[]]$L, [byte[]]$H, [byte[]]$W) {
    # section 6.3, line by line
    $t = Join-NvDeviceLinkBytes ([BitConverter]::GetBytes([uint32]$H.Length)) $H ([BitConverter]::GetBytes([uint32]$W.Length)) $W
    $ka = Get-NvDeviceLinkHmac $L (Get-NvDeviceLinkUtf8 'chatq-link-auth')
    $ks = Get-NvDeviceLinkHmac $L (Join-NvDeviceLinkBytes (Get-NvDeviceLinkUtf8 'chatq-link-key') $t)
    return [ordered]@{
        t        = $t
        ka       = $ka
        devProof = Get-NvDeviceLinkHmac $ka (Join-NvDeviceLinkBytes (Get-NvDeviceLinkUtf8 'dev') $t)
        pcProof  = Get-NvDeviceLinkHmac $ka (Join-NvDeviceLinkBytes (Get-NvDeviceLinkUtf8 'pc') $t)
        ks       = $ks
        encPc    = Get-NvDeviceLinkHmac $ks (Get-NvDeviceLinkUtf8 'enc:pc')
        macPc    = Get-NvDeviceLinkHmac $ks (Get-NvDeviceLinkUtf8 'mac:pc')
        encDev   = Get-NvDeviceLinkHmac $ks (Get-NvDeviceLinkUtf8 'enc:dev')
        macDev   = Get-NvDeviceLinkHmac $ks (Get-NvDeviceLinkUtf8 'mac:dev')
    }
}

function New-NvDeviceLinkClear([string]$Text) {
    # u32le(1 + n) || 0 || the JSON
    $b = Get-NvDeviceLinkUtf8 $Text
    return , (Join-NvDeviceLinkBytes ([BitConverter]::GetBytes([uint32](1 + $b.Length))) ([byte[]]@(0)) $b)
}

function New-NvDeviceLinkSealed([byte[]]$Enc, [byte[]]$Mac, [uint64]$Counter, [byte[]]$Iv, [int]$Kind, [byte[]]$Body, [string]$Padding = 'PKCS7') {
    # u32le(len) || kind || counter || iv || ciphertext || HMAC(mac, kind || counter || iv || ciphertext)
    $ct = Invoke-NvDeviceLinkAes $Enc $Iv $Body $Padding $true
    $signed = Join-NvDeviceLinkBytes ([byte[]]@($Kind)) ([BitConverter]::GetBytes($Counter)) $Iv $ct
    $tag = Get-NvDeviceLinkHmac $Mac $signed
    return , (Join-NvDeviceLinkBytes ([BitConverter]::GetBytes([uint32]($signed.Length + 32))) $signed $tag)
}

function Get-NvDeviceLinkMax([int]$BodyMax) {
    # a sealed frame's length field: 57 (kind, counter, iv, MAC) plus the body
    # padded up to the next 16 (PKCS7 always adds a byte)
    return (57 + ([math]::Floor($BodyMax / 16) + 1) * 16)
}

function Get-NvDeviceLinkHead([string]$From, [bool]$Ready, [long]$Len, $Kind) {
    # $null when the head passes, else the word. $Kind is $null when only the
    # four length bytes are known.
    if ($Len -eq 0) { return 'kind' }
    if (-not $Ready -and $Len -gt 512) { return 'limit' }
    if ($null -eq $Kind) { return $null }
    $max = 0
    if ($Kind -eq 0) {
        # the handshake's kind: not once the session is ready
        if ($Ready) { return 'kind' }
        return $null
    }
    elseif ($Kind -eq 1) {
        if (-not $Ready) { return 'kind' }
        $max = if ($From -eq 'pc') { Get-NvDeviceLinkMax 65536 } else { Get-NvDeviceLinkMax 8192 }
    }
    elseif ($Kind -eq 2) {
        if (-not $Ready -or $From -ne 'pc') { return 'kind' }
        $max = Get-NvDeviceLinkMax 4096
    }
    else { return 'kind' }
    if ($Len -gt $max) { return 'limit' }
    $ct = $Len - 57
    if ($ct -lt 16 -or $ct % 16 -ne 0) { return 'blocks' }
    return $null
}

function ConvertTo-NvDeviceLinkHead([long]$Len, $Kind) {
    $b = [BitConverter]::GetBytes([uint32]$Len)
    if ($null -ne $Kind) { $b = Join-NvDeviceLinkBytes $b ([byte[]]@([int]$Kind)) }
    return (ConvertTo-NvHex $b)
}

function Test-NvDeviceLinkBody([string]$Text) {
    # UTF-8 text that is one JSON object with a text `t`
    try { $o = $Text | ConvertFrom-Json } catch { return $false }
    return [bool](($o -is [pscustomobject]) -and $o.PSObject.Properties['t'] -and ($o.t -is [string]))
}

function Get-NvDeviceLinkOpen($In) {
    # what a receiver does with a frame, in the spec's order: the head's limits,
    # the MAC (before anything is decrypted), the counter, the padding, the body
    $f = ConvertFrom-NvHex $In.frame
    $len = [long][BitConverter]::ToUInt32($f, 0)
    $why = Get-NvDeviceLinkHead ([string]$In.from) ([bool]$In.ready) $len ([int]$f[4])
    if ($why) { return [ordered]@{ ok = $false; end = $why } }
    $kind = [int]$f[4]
    $counter = [BitConverter]::ToUInt64($f, 5)
    $iv = [byte[]]$f[13..28]
    $ct = [byte[]]$f[29..($len - 29)]
    $tag = [byte[]]$f[($len - 28)..($len + 3)]
    $want = Get-NvDeviceLinkHmac (ConvertFrom-NvHex $In.mac) ([byte[]]$f[4..($len - 29)])
    if ((ConvertTo-NvHex $want) -cne (ConvertTo-NvHex $tag)) { return [ordered]@{ ok = $false; end = 'mac' } }
    if ([uint64]$In.counter -ne $counter) { return [ordered]@{ ok = $false; end = 'counter' } }
    try { $plain = Invoke-NvDeviceLinkAes (ConvertFrom-NvHex $In.enc) $iv $ct 'PKCS7' $false }
    catch { return [ordered]@{ ok = $false; end = 'padding' } }
    $text = [Text.Encoding]::UTF8.GetString($plain)
    # only a JSON frame (kind 1) holds a body; kind 2 is file bytes
    if ($kind -eq 1 -and -not (Test-NvDeviceLinkBody $text)) { return [ordered]@{ ok = $false; end = 'json' } }
    return [ordered]@{ ok = $true; body = $text }
}

function Get-NvDeviceLinkWelcome([string]$Text) {
    try { $o = $Text | ConvertFrom-Json } catch { return [ordered]@{ ok = $false; end = 'json' } }
    if (-not ($o -is [pscustomobject]) -or $o.t -cne 'welcome') { return [ordered]@{ ok = $false; end = 'json' } }
    if ($null -eq $o.v -or $o.v -ne 1) { return [ordered]@{ ok = $false; end = 'v' } }
    $nd = ConvertFrom-NvDeviceLinkB64 ([string]$o.nd)
    if ($null -eq $nd -or $nd.Length -ne 16) { return [ordered]@{ ok = $false; end = 'nonce' } }
    return [ordered]@{ ok = $true; nd = (ConvertTo-NvHex $nd) }
}

function Get-NvDeviceLinkBodies([string]$NpHex, [string]$NdHex) {
    # the exact texts of hello and welcome (no spaces, this order of keys)
    return [ordered]@{
        hello   = '{"t":"hello","v":1,"np":"' + (ConvertTo-NvDeviceLinkB64 (ConvertFrom-NvHex $NpHex)) + '"}'
        welcome = '{"t":"welcome","v":1,"nd":"' + (ConvertTo-NvDeviceLinkB64 (ConvertFrom-NvHex $NdHex)) + '"}'
    }
}

Register-NvVector -Name 'device-link' -About 'The desk device''s link (docs/desk-device-spec.md 6.2 and 6.3), made by an independent reading of the spec in .NET (HMACSHA256, Aes), since the PC''s side is Rust and the device''s is C: the handshake''s four bodies and clear frames, T, the proofs and the four direction keys from L and the two nonces; sealed frames (AES-256-CBC, PKCS7, HMAC-SHA256 over kind, counter, iv and ciphertext); what a receiver does with a frame in the spec''s order (open: the head''s limits, the MAC before the decryption, the counter, the padding, the body); the length limits checked on the head alone (head); one changed byte of hello or welcome (tamper: the proofs differ); and the PC''s reading of welcome. input.op says which; bytes are lowercase hex, an end is the word of the Rust End (limit, kind, blocks, mac, counter, padding, json, nonce, v, proof).' -Cases {
    $set1 = @{ L = (New-NvDeviceLinkRun 32 0 1); np = (New-NvDeviceLinkRun 16 16 1); nd = (New-NvDeviceLinkRun 16 160 1) }
    $set2 = @{ L = (New-NvDeviceLinkRun 32 224 7); np = (New-NvDeviceLinkRun 16 51 3); nd = (New-NvDeviceLinkRun 16 128 5) }
    foreach ($s in @(@('set 1', $set1), @('set 2', $set2))) {
        [ordered]@{ name = "handshake: $($s[0])"; input = [ordered]@{ op = 'handshake'; L = $s[1].L; np = $s[1].np; nd = $s[1].nd } }
    }

    # the keys of set 1, for the sealed frames
    $b1 = Get-NvDeviceLinkBodies $set1.np $set1.nd
    $k1 = Get-NvDeviceLinkKeys (ConvertFrom-NvHex $set1.L) (Get-NvDeviceLinkUtf8 $b1.hello) (Get-NvDeviceLinkUtf8 $b1.welcome)
    $encPc = ConvertTo-NvHex $k1.encPc
    $macPc = ConvertTo-NvHex $k1.macPc
    $encDev = ConvertTo-NvHex $k1.encDev
    $macDev = ConvertTo-NvHex $k1.macDev
    $iv1 = New-NvDeviceLinkRun 16 64 1
    $iv2 = New-NvDeviceLinkRun 16 192 3
    $ping = '{"t":"ping"}'

    # seal: the body's length against the pad (12, 15, 16, a longer one), the
    # counter (0, 1, 2^32 + 1), kind 2, and a frame each way
    foreach ($s in @(
            @('a ping, counter 0', 0, 1, $ping, $iv1),
            @('a body of 15 bytes, one pad byte', 1, 1, 'abcdefghijklmno', $iv2),
            @('a body of 16 bytes, a whole pad block', 2, 1, 'abcdefghijklmnop', $iv1),
            @('a body of 17 bytes', 3, 1, 'abcdefghijklmnopq', $iv2),
            @('a time message, counter 2^32 + 1', 4294967297, 1, '{"t":"time","utc":1765843200000,"tz":540}', $iv1),
            @('file bytes, kind 2', 5, 2, 'file bytes: 0123456789', $iv2))) {
        [ordered]@{ name = "seal, PC keys: $($s[0])"; input = [ordered]@{ op = 'seal'; enc = $encPc; mac = $macPc; counter = $s[1]; iv = $s[4]; kind = $s[2]; body = $s[3] } }
    }
    [ordered]@{ name = 'seal, device keys: a stat'; input = [ordered]@{ op = 'seal'; enc = $encDev; mac = $macDev; counter = 0; iv = $iv2; kind = 1; body = '{"t":"stat","id":"abcdefghij","fw":"0.1.0","proto":1,"ip":"192.168.0.31","free":17301504,"packs":[]}' } }
    [ordered]@{ name = 'seal, device keys: a pong, counter 7'; input = [ordered]@{ op = 'seal'; enc = $encDev; mac = $macDev; counter = 7; iv = $iv1; kind = 1; body = '{"t":"pong"}' } }

    # open: frames made here, then broken one way each
    $iv = [byte[]](ConvertFrom-NvHex $iv1)
    $pcEnc = ConvertFrom-NvHex $encPc
    $pcMac = ConvertFrom-NvHex $macPc
    $devEnc = ConvertFrom-NvHex $encDev
    $devMac = ConvertFrom-NvHex $macDev
    $good = ConvertTo-NvHex (New-NvDeviceLinkSealed $pcEnc $pcMac 0 $iv 1 (Get-NvDeviceLinkUtf8 $ping))
    $flipCt = $good.Substring(0, 58) + ('{0:x2}' -f ([Convert]::ToInt32($good.Substring(58, 2), 16) -bxor 1)) + $good.Substring(60)
    $flipTag = $good.Substring(0, $good.Length - 2) + ('{0:x2}' -f ([Convert]::ToInt32($good.Substring($good.Length - 2), 16) -bxor 128))
    $openPc = { param($n, $fr, $counter, $ready = $true) [ordered]@{ name = "open: $n"; input = [ordered]@{ op = 'open'; enc = $encPc; mac = $macPc; from = 'pc'; ready = $ready; counter = $counter; frame = $fr } } }
    & $openPc 'a good frame from the PC' $good 0
    & $openPc 'a good frame, the fifth' (ConvertTo-NvHex (New-NvDeviceLinkSealed $pcEnc $pcMac 4 $iv 1 (Get-NvDeviceLinkUtf8 $ping))) 4
    & $openPc 'a good file frame from the PC' (ConvertTo-NvHex (New-NvDeviceLinkSealed $pcEnc $pcMac 0 $iv 2 (Get-NvDeviceLinkUtf8 'file bytes'))) 0
    [ordered]@{ name = 'open: a good frame from the device'; input = [ordered]@{ op = 'open'; enc = $encDev; mac = $macDev; from = 'device'; ready = $true; counter = 0; frame = (ConvertTo-NvHex (New-NvDeviceLinkSealed $devEnc $devMac 0 $iv 1 (Get-NvDeviceLinkUtf8 '{"t":"pong"}'))) } }
    [ordered]@{ name = 'open: a file frame from the device'; input = [ordered]@{ op = 'open'; enc = $encDev; mac = $macDev; from = 'device'; ready = $true; counter = 0; frame = (ConvertTo-NvHex (New-NvDeviceLinkSealed $devEnc $devMac 0 $iv 2 (Get-NvDeviceLinkUtf8 'file bytes'))) } }
    & $openPc 'one ciphertext byte flipped: a bad MAC' $flipCt 0
    & $openPc 'one tag byte flipped: a bad MAC' $flipTag 0
    & $openPc 'a skipped counter, validly MACed' (ConvertTo-NvHex (New-NvDeviceLinkSealed $pcEnc $pcMac 1 $iv 1 (Get-NvDeviceLinkUtf8 $ping))) 0
    & $openPc 'a replayed counter, validly MACed' $good 1
    & $openPc 'bad padding under a good MAC' (ConvertTo-NvHex (New-NvDeviceLinkSealed $pcEnc $pcMac 0 $iv 1 (ConvertFrom-NvHex (New-NvDeviceLinkRun 16 65 1)) 'None')) 0
    & $openPc 'a ciphertext of 15 bytes' ((ConvertTo-NvHex ([BitConverter]::GetBytes([uint32](57 + 15)))) + '01' + (New-NvDeviceLinkRun 8 0 0) + $iv1 + (New-NvDeviceLinkRun 15 9 1) + (New-NvDeviceLinkRun 32 7 1)) 0
    & $openPc 'a body that is an array' (ConvertTo-NvHex (New-NvDeviceLinkSealed $pcEnc $pcMac 0 $iv 1 (Get-NvDeviceLinkUtf8 '[]'))) 0
    & $openPc 'a body with no t' (ConvertTo-NvHex (New-NvDeviceLinkSealed $pcEnc $pcMac 0 $iv 1 (Get-NvDeviceLinkUtf8 '{"x":1}'))) 0
    & $openPc 'a body whose t is not a text' (ConvertTo-NvHex (New-NvDeviceLinkSealed $pcEnc $pcMac 0 $iv 1 (Get-NvDeviceLinkUtf8 '{"t":5}'))) 0
    & $openPc 'a clear frame after ready' (ConvertTo-NvHex (New-NvDeviceLinkClear $b1.hello)) 0
    & $openPc 'a sealed frame before ready' $good 0 $false

    # head: the length checks, with the frame not yet taken in
    foreach ($s in @(
            @('pc', $false, 512, $null), @('pc', $false, 513, $null), @('device', $false, 4294967295, $null), @('pc', $false, 512, 0),
            @('pc', $true, 65609, 1), @('pc', $true, 65610, 1), @('device', $true, 8265, 1), @('device', $true, 8266, 1),
            @('pc', $true, 4169, 2), @('pc', $true, 4170, 2), @('device', $true, 73, 2),
            @('pc', $true, 100, 0), @('device', $true, 100, 0), @('pc', $false, 73, 1), @('pc', $true, 73, 3),
            @('pc', $true, 72, 1), @('pc', $true, 57, 1), @('pc', $true, 73, 1), @('device', $true, 89, 1))) {
        $what = if ($null -eq $s[3]) { 'the length alone' } else { "kind $($s[3])" }
        $when = if ($s[1]) { 'after ready' } else { 'before ready' }
        [ordered]@{ name = "head: $($s[0]) to $(if ($s[0] -eq 'pc') { 'device' } else { 'PC' }), $when, length $($s[2]), $what"; input = [ordered]@{ op = 'head'; from = $s[0]; ready = $s[1]; head = (ConvertTo-NvDeviceLinkHead $s[2] $s[3]) } }
    }

    # tamper: a byte inside the nonce text, so the JSON still parses
    foreach ($s in @(@('set 1', $set1), @('set 2', $set2))) {
        [ordered]@{ name = "tamper: hello's nonce, $($s[0])"; input = [ordered]@{ op = 'tamper'; L = $s[1].L; np = $s[1].np; nd = $s[1].nd; part = 'hello'; at = 30; xor = 1 } }
        [ordered]@{ name = "tamper: welcome's nonce, $($s[0])"; input = [ordered]@{ op = 'tamper'; L = $s[1].L; np = $s[1].np; nd = $s[1].nd; part = 'welcome'; at = 34; xor = 32 } }
    }

    # welcome: what the PC makes of the device's second body
    $nd16 = ConvertTo-NvDeviceLinkB64 (ConvertFrom-NvHex $set1.nd)
    $w = { param($n, $text) [ordered]@{ name = "welcome: $n"; input = [ordered]@{ op = 'welcome'; text = $text } } }
    & $w 'a good one' ('{"t":"welcome","v":1,"nd":"' + $nd16 + '"}')
    & $w 'v 2' ('{"t":"welcome","v":2,"nd":"' + $nd16 + '"}')
    & $w 'no v' ('{"t":"welcome","nd":"' + $nd16 + '"}')
    & $w 'a nonce of 15 bytes' '{"t":"welcome","v":1,"nd":"AAAAAAAAAAAAAAAAAAAA"}'
    & $w 'a nonce of 17 bytes' '{"t":"welcome","v":1,"nd":"AAAAAAAAAAAAAAAAAAAAAAAA"}'
    & $w 'a nonce of 16 bytes with padding' '{"t":"welcome","v":1,"nd":"AAAAAAAAAAAAAAAAAAAAAA=="}'
    & $w 'a nonce with a character outside the alphabet' '{"t":"welcome","v":1,"nd":"AAAAAAAAAAAAAAAAAA+/AA"}'
    & $w 'no nonce' '{"t":"welcome","v":1}'
    & $w 'not JSON' 'welcome'
    & $w 'a hello in its place' ('{"t":"hello","v":1,"np":"' + $nd16 + '"}')
} -Expect {
    param($In, $Name)
    switch ([string]$In.op) {
        'handshake' {
            $b = Get-NvDeviceLinkBodies ([string]$In.np) ([string]$In.nd)
            $k = Get-NvDeviceLinkKeys (ConvertFrom-NvHex $In.L) (Get-NvDeviceLinkUtf8 $b.hello) (Get-NvDeviceLinkUtf8 $b.welcome)
            $proof = '{"t":"proof","p":"' + (ConvertTo-NvDeviceLinkB64 $k.devProof) + '"}'
            $ready = '{"t":"ready","p":"' + (ConvertTo-NvDeviceLinkB64 $k.pcProof) + '"}'
            return [ordered]@{
                hello        = $b.hello
                welcome      = $b.welcome
                proof        = $proof
                ready        = $ready
                helloFrame   = ConvertTo-NvHex (New-NvDeviceLinkClear $b.hello)
                welcomeFrame = ConvertTo-NvHex (New-NvDeviceLinkClear $b.welcome)
                proofFrame   = ConvertTo-NvHex (New-NvDeviceLinkClear $proof)
                readyFrame   = ConvertTo-NvHex (New-NvDeviceLinkClear $ready)
                t            = ConvertTo-NvHex $k.t
                ka           = ConvertTo-NvHex $k.ka
                devProof     = ConvertTo-NvHex $k.devProof
                pcProof      = ConvertTo-NvHex $k.pcProof
                ks           = ConvertTo-NvHex $k.ks
                encPc        = ConvertTo-NvHex $k.encPc
                macPc        = ConvertTo-NvHex $k.macPc
                encDev       = ConvertTo-NvHex $k.encDev
                macDev       = ConvertTo-NvHex $k.macDev
            }
        }
        'seal' {
            $f = New-NvDeviceLinkSealed (ConvertFrom-NvHex $In.enc) (ConvertFrom-NvHex $In.mac) ([uint64]$In.counter) (ConvertFrom-NvHex $In.iv) ([int]$In.kind) (Get-NvDeviceLinkUtf8 ([string]$In.body))
            return [ordered]@{ frame = ConvertTo-NvHex $f }
        }
        'open' { return (Get-NvDeviceLinkOpen $In) }
        'head' {
            $h = ConvertFrom-NvHex $In.head
            $why = Get-NvDeviceLinkHead ([string]$In.from) ([bool]$In.ready) ([long][BitConverter]::ToUInt32($h, 0)) $(if ($h.Length -gt 4) { [int]$h[4] } else { $null })
            if ($why) { return [ordered]@{ ok = $false; end = $why } }
            return [ordered]@{ ok = $true }
        }
        'tamper' {
            $b = Get-NvDeviceLinkBodies ([string]$In.np) ([string]$In.nd)
            $h = Get-NvDeviceLinkUtf8 $b.hello
            $w = Get-NvDeviceLinkUtf8 $b.welcome
            $l = ConvertFrom-NvHex $In.L
            # one side's proof is over the bytes it saw, the other checks it over
            # its own: the device saw a changed hello, the PC a changed welcome
            $h2 = [byte[]]$h.Clone()
            $w2 = [byte[]]$w.Clone()
            if ([string]$In.part -ceq 'hello') { $h2[[int]$In.at] = $h2[[int]$In.at] -bxor [int]$In.xor } else { $w2[[int]$In.at] = $w2[[int]$In.at] -bxor [int]$In.xor }
            $made = if ([string]$In.part -ceq 'hello') { Get-NvDeviceLinkKeys $l $h2 $w } else { Get-NvDeviceLinkKeys $l $h $w }
            $checked = if ([string]$In.part -ceq 'hello') { Get-NvDeviceLinkKeys $l $h $w } else { Get-NvDeviceLinkKeys $l $h $w2 }
            return [ordered]@{ end = $(if ((ConvertTo-NvHex $made.devProof) -cne (ConvertTo-NvHex $checked.devProof)) { 'proof' } else { 'none' }) }
        }
        'welcome' { return (Get-NvDeviceLinkWelcome ([string]$In.text)) }
        default { throw "no such op: $($In.op)" }
    }
}
