# tests/vectors/send-seal.ps1: native/vectors/send-seal.json, the seal the
# PC puts on what the phone reads: the
# whole answer on the down topic (Protect-ChatqDownMessage), the permit
# card (Protect-ChatqPermitCard), the down topic and the pick tag, the
# alert's random name, and ConvertTo-ChatqUriPart, which the link and
# Join's URL take their text through. chatq-send's seal.rs and join.rs run
# the same cases.
#
# A seal with a fixed -Iv is deterministic, so these are compared byte for
# byte; the deflate is not: no two encoders agree, and .NET's own
# differ between Windows PowerShell 5.1 and pwsh 7, and between pwsh
# versions. So no case holds bytes this PowerShell's own DeflateStream
# made as an answer. seal-down-deflated gives the bytes (-Deflated) and
# compares the sealed text; seal-down-json lets the function deflate and
# compares what opening gives back; net-inflate hands both PowerShell and
# Rust bytes .NET deflated (made once under 5.1 and under pwsh 7.7, kept
# here as hex) and compares what they inflate to (as hex; a long one as its
# length, a colon and its SHA-256). The other way, Rust's
# seals opened by PowerShell and by the page, is the Rust test
# send_seal_out with tests/send-seal-check.ps1 and
# tests/send-seal-page-check.js.
#
# ConvertTo-ChatqUriPart is where the editions differ: 5.1's EscapeDataString
# keeps !*'() and throws on some lone halves of a surrogate pair (the function
# then writes a ? for each), pwsh 7's escapes the marks and never throws, so
# those answers are by edition (join.rs says which halves throw).

function ConvertTo-NvSealHex([byte[]]$Bytes) {
    # ConvertTo-NvHex, with one zero byte still '00' (its -not reads a
    # one-byte array as that byte) and $null kept
    if ($null -eq $Bytes) { return $null }
    return (-join @(foreach ($b in $Bytes) { $b.ToString('x2') }))
}

function New-NvSealHexRun([int]$Count, [int]$Step) {
    # $Count bytes, each $Step more than the last, wrapping at 256
    return (-join @(for ($i = 0; $i -lt $Count; $i++) { (($i * $Step + 1) % 256).ToString('x2') }))
}

Register-NvVector -Name 'send-seal' -About 'The seal chatq-send puts on what the phone reads: Protect-ChatqDownMessage with its bytes given (-Deflated) or deflated by the function (compared by what opens, since no two deflaters agree), Protect-ChatqPermitCard, Get-ChatqDownTopic, Get-ChatqPickTag (an aid with one final line feed passes, as .NET''s $ lets it), New-ChatqRandomName over fixed bytes, Expand-ChatqBytes over bytes .NET deflated (made under 5.1 and under pwsh 7.7) and ConvertTo-ChatqUriPart, whose answer is by edition for !*''() (5.1 keeps them) and for half of a surrogate pair (5.1 throws on some and writes a ? for each lone half, else U+FFFD; pwsh 7 writes U+FFFD). input.d is the phone''s key D in hex, iv and random hex, units a text as UTF-16 code units.' -Cases {
    $d1 = '000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f'
    $d2 = 'f0e1d2c3b4a5968778695a4b3c2d1e0f00112233445566778899aabbccddeeff'
    $iv1 = '101112131415161718191a1b1c1d1e1f'
    $iv2 = 'a0a1a2a3a4a5a6a7a8a9aaabacadaeaf'
    $ko = [string][char]0xD55C + [char]0xAE00
    $net51 = 'ab562a53b232d6512a4a4d53b2524a4c4a4e494d4bcfc8cc52d2512a49ad28018abd9d3ae7d58e0685c4bce2f2d4221d1cb4522d00'
    $net7 = 'ab562a53b232d6512a4a4d53b2524a4c4a4e494d4bcfc8cc52d2512a49ad2851b2527a3b75ceab1d0d0a8979c5e5a9453a3868a55a00'
    $a51 = 'edc13101000000c2a0aceb5fc2147e4001000000006f03'
    $a7 = 'edc13101000000c2a0aceb5fc2147e4001000000009d0d'
    $short = $d1.Substring(0, 62)
    $long = $d1 + '20'

    foreach ($s in @(@('D 1', $d1), @('D 2', $d2), @('a key of 31 bytes', $short), @('a key of 33 bytes', $long), @('an empty key', ''), @('no key', $null))) {
        [ordered]@{ name = "topic: $($s[0])"; input = [ordered]@{ op = 'topic'; d = $s[1] } }
    }
    foreach ($s in @(
            @('D 1 and an aid', $d1, 'abcdefghij'), @('D 2 and another aid', $d2, 'mnopqr2345'),
            @('an aid with a final line feed, which -cnotmatch lets by', $d1, "abcdefghij`n"),
            @('an aid with two final line feeds', $d1, "abcdefghij`n`n"), @('an aid in capitals', $d1, 'ABCDEFGHIJ'),
            @('an aid of 9 letters', $d1, 'abcdefghi'), @('an aid with a 1', $d1, 'abcdefghi1'),
            @('no key', $null, 'abcdefghij'), @('a key of 31 bytes', $short, 'abcdefghij'))) {
        [ordered]@{ name = "pick: $($s[0])"; input = [ordered]@{ op = 'pick'; d = $s[1]; aid = $s[2] } }
    }
    [ordered]@{ name = 'name: ten bytes at the edges of 32'; input = [ordered]@{ op = 'name'; len = 10; random = '00011f20215fff80c8e0' } }
    [ordered]@{ name = 'name: three bytes'; input = [ordered]@{ op = 'name'; len = 3; random = '1a1b1c' } }

    foreach ($s in @(
            @('3 bytes', 3, 7), @('16 bytes, one block', 16, 5), @('17 bytes, a second block', 17, 3), @('100 bytes', 100, 11))) {
        [ordered]@{ name = "seal down, deflated given: $($s[0])"; input = [ordered]@{ op = 'seal-down-deflated'; d = $d1; did = 'abcdefghij'; iv = $iv1; deflated = (New-NvSealHexRun $s[1] $s[2]) } }
    }
    [ordered]@{ name = 'seal down, deflated given: D 2, another did and iv'; input = [ordered]@{ op = 'seal-down-deflated'; d = $d2; did = 'mnopqr2345'; iv = $iv2; deflated = (New-NvSealHexRun 40 13) } }
    [ordered]@{ name = 'seal down, deflated given: a did with a final line feed'; input = [ordered]@{ op = 'seal-down-deflated'; d = $d1; did = "abcdefghij`n"; iv = $iv1; deflated = (New-NvSealHexRun 20 3) } }
    [ordered]@{ name = 'seal down: a key of 31 bytes throws'; input = [ordered]@{ op = 'seal-down-error'; d = $short; did = 'abcdefghij'; iv = $iv1; deflated = (New-NvSealHexRun 20 3) } }
    [ordered]@{ name = 'seal down: no key throws'; input = [ordered]@{ op = 'seal-down-error'; d = $null; did = 'abcdefghij'; iv = $iv1; deflated = (New-NvSealHexRun 20 3) } }
    [ordered]@{ name = 'seal down: a did in capitals throws'; input = [ordered]@{ op = 'seal-down-error'; d = $d1; did = 'ABCDEFGHIJ'; iv = $iv1; deflated = (New-NvSealHexRun 20 3) } }
    [ordered]@{ name = 'seal down: a did of 9 letters throws'; input = [ordered]@{ op = 'seal-down-error'; d = $d1; did = 'abcdefghi'; iv = $iv1; deflated = (New-NvSealHexRun 20 3) } }
    [ordered]@{ name = 'seal down: a good key and did seal'; input = [ordered]@{ op = 'seal-down-error'; d = $d1; did = 'abcdefghij'; iv = $iv1; deflated = (New-NvSealHexRun 20 3) } }

    [ordered]@{ name = 'seal down, deflated here: a short answer'; input = [ordered]@{ op = 'seal-down-json'; d = $d1; did = 'abcdefghij'; iv = $iv1; payload = '{"v":3,"ref":"abcdefghij","kind":"reply","event":"done","title":"docs","parts":[]}' } }
    [ordered]@{ name = 'seal down, deflated here: Hangul'; input = [ordered]@{ op = 'seal-down-json'; d = $d2; did = 'mnopqr2345'; iv = $iv2; payload = ('{"v":3,"ref":"mnopqr2345","kind":"reply","title":"' + $ko + '","parts":[{"role":"assistant","text":"' + $ko + ' ' + $ko + '"}]}') } }
    [ordered]@{ name = 'seal down, deflated here: a long answer that compresses'; input = [ordered]@{ op = 'seal-down-json'; d = $d1; did = 'abcdefghij'; iv = $iv1; payload = ('{"v":3,"ref":"abcdefghij","kind":"reply","parts":[{"role":"assistant","text":"' + ('the same line again. ' * 120) + '"}]}') } }

    [ordered]@{ name = 'inflate: bytes 5.1 deflated'; input = [ordered]@{ op = 'net-inflate'; deflated = $net51; max = 4194304 } }
    [ordered]@{ name = 'inflate: bytes pwsh 7.7 deflated'; input = [ordered]@{ op = 'net-inflate'; deflated = $net7; max = 4194304 } }
    [ordered]@{ name = 'inflate: 5000 bytes of one letter, 5.1 deflated, at the limit'; input = [ordered]@{ op = 'net-inflate'; deflated = $a51; max = 5000 } }
    [ordered]@{ name = 'inflate: 5000 bytes of one letter, pwsh 7.7 deflated, at the limit'; input = [ordered]@{ op = 'net-inflate'; deflated = $a7; max = 5000 } }
    [ordered]@{ name = 'inflate: 5000 bytes of one letter, one over the limit'; input = [ordered]@{ op = 'net-inflate'; deflated = $a51; max = 4999 } }
    [ordered]@{ name = 'inflate: 5000 bytes of one letter, pwsh 7.7 deflated, one over the limit'; input = [ordered]@{ op = 'net-inflate'; deflated = $a7; max = 4999 } }
    [ordered]@{ name = 'inflate: a block type no deflate has'; input = [ordered]@{ op = 'net-inflate'; deflated = '07'; max = 4194304 } }
    [ordered]@{ name = 'inflate: a stored block'; input = [ordered]@{ op = 'net-inflate'; deflated = '010500faff68656c6c6f'; max = 4194304 } }

    foreach ($s in @(
            @('a card', $d1, 'abcdefghij', $iv1, '{"v":1,"t":"Bash","w":"git status","d":"","f":"proj","c":"docs","n":3,"h":"Ab3_Ab3_Ab3_Ab3_Ab3_Ab","u":1790000000000}'),
            @('a card in Hangul', $d2, 'mnopqr2345', $iv2, ('{"v":1,"t":"Bash","w":"echo ' + $ko + '","u":1790000000000,"h":"Ab3_Ab3_Ab3_Ab3_Ab3_Ab","x":1}')),
            @('a card of exactly 16 bytes', $d1, 'abcdefghij', $iv2, '0123456789abcdef'),
            @('an empty card', $d1, 'abcdefghij', $iv1, ''))) {
        [ordered]@{ name = "card: $($s[0])"; input = [ordered]@{ op = 'card'; d = $s[1]; aid = $s[2]; iv = $s[3]; card = $s[4] } }
    }

    $emoji = [char]::ConvertFromUtf32(0x1F600)
    $hi = [string][char]0xD83D
    $lo = [string][char]0xDE00
    foreach ($s in @(
            @('plain letters and digits', 'abcXYZ019'), @('the unreserved marks', '-._~'), @('what EscapeDataString does escape', "a b&c=d/e?f#g!*'()+,;:@`$%"),
            @('Hangul', "$ko $ko"), @('an emoji, a whole pair', "a${emoji}b"), @('a line feed and a tab', "a`nb`tc"), @('an empty text', ''),
            @('a high half alone', "a${hi}b"), @('a low half alone', "a${lo}b"), @('a high half at the end', "ab${hi}"), @('a low half at the start', "${lo}ab"),
            @('a low half then a high half', "${lo}${hi}"), @('two high halves then a low', "${hi}${hi}${lo}"), @('a pair then a lone low', "${hi}${lo}${lo}"),
            @('a cut emoji in a title', "x ${hi}"),
            # 5.1 throws only on a run of non-ASCII characters that ends in a
            # high half and is that half alone or reaches the end of the text;
            # else the next character joins the run (so a b is %62) and a lone
            # half is U+FFFD. The run is cut at 39 characters
            @('Hangul, a high half, then a letter', "${ko}${hi}b"), @('Hangul and a high half at the end', "${ko}${hi}"),
            @('Hangul, a high half, Hangul', "${ko}${hi}${ko}"), @('a high half then Hangul', "${hi}${ko}"),
            @('a letter, a high half, Hangul, a letter', "a${hi}${ko}b"), @('Hangul, a pair, a high half, a letter', "a${ko}${emoji}${hi}b"),
            @('two high halves and a letter', "${hi}${hi}b"), @('a low half at the end', "a${lo}"),
            @('38 Hangul, a high half, a letter', ((([string][char]0xD55C) * 38) + $hi + 'b')),
            @('39 Hangul, a high half, a letter', ((([string][char]0xD55C) * 39) + $hi + 'b')),
            @('40 Hangul, a high half, a letter', ((([string][char]0xD55C) * 40) + $hi + 'b')))) {
        [ordered]@{ name = "uri: $($s[0])"; input = [ordered]@{ op = 'uri'; units = (ConvertTo-NvUnits $s[1]) } }
    }
} -Expect {
    param($In, $Name)
    $key = if ($null -eq $In.d) { $null } else { ConvertFrom-NvHex $In.d }
    switch ([string]$In.op) {
        'topic' { return (Get-ChatqDownTopic $key) }
        'pick' { return (Get-ChatqPickTag $key ([string]$In.aid)) }
        'name' {
            # tool code asks New-ChatqRandomBytes: this one's in this scope,
            # which that function's call finds before the tool's
            $rnd = ConvertFrom-NvHex $In.random
            function New-ChatqRandomBytes { param([int]$Count) return , ([byte[]]$rnd[0..($Count - 1)]) }
            return (New-ChatqRandomName ([int]$In.len))
        }
        'seal-down-deflated' {
            return (Protect-ChatqDownMessage -Master $key -Did ([string]$In.did) -Iv (ConvertFrom-NvHex $In.iv) -Deflated (ConvertFrom-NvHex $In.deflated))
        }
        'seal-down-error' {
            try { return [ordered]@{ message = (Protect-ChatqDownMessage -Master $key -Did ([string]$In.did) -Iv (ConvertFrom-NvHex $In.iv) -Deflated (ConvertFrom-NvHex $In.deflated)) } }
            catch { return [ordered]@{ error = [string]$_.Exception.Message } }
        }
        'seal-down-json' {
            $iv = ConvertFrom-NvHex $In.iv
            $msg = Protect-ChatqDownMessage -Master $key -Did ([string]$In.did) -Iv $iv -Payload ([string]$In.payload)
            $r = Unprotect-ChatqDownMessage $msg $key ([string]$In.did)
            $p = @($msg -split '\.')
            $shape = ($p.Count -eq 5 -and $p[0] -ceq 'chatq3d' -and $p[1] -ceq [string]$In.did -and $p[2] -ceq (ConvertTo-ChatqB64Url $iv))
            return [ordered]@{ ok = [bool]$r.Ok; opened = $r.Json; shape = [bool]$shape }
        }
        'net-inflate' {
            $out = Expand-ChatqBytes (ConvertFrom-NvHex $In.deflated) ([int]$In.max)
            if ($null -eq $out) { return $null }
            # a long text goes as its length and SHA-256, so the file stays small
            if ($out.Length -le 128) { return (ConvertTo-NvSealHex $out) }
            $sha = [System.Security.Cryptography.SHA256]::Create()
            try { return "$($out.Length):$(ConvertTo-NvSealHex ($sha.ComputeHash($out)))" } finally { $sha.Dispose() }
        }
        'card' { return (Protect-ChatqPermitCard -Master $key -Aid ([string]$In.aid) -Card ([string]$In.card) -Iv (ConvertFrom-NvHex $In.iv)) }
        'uri' { return (ConvertTo-ChatqUriPart (ConvertFrom-NvUnits $In.units)) }
        default { throw "no such op: $($In.op)" }
    }
}
