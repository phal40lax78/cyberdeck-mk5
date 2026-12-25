# tests/vectors/device-answer.ps1: native/vectors/device-answer.json, the
# answers the desk device seals (docs/desk-device-spec.md 8.5). The device's
# side is C++ (device/src/link/snap.cpp and seal.cpp) and has no PowerShell,
# so this is a reading of the spec with .NET's HMACSHA256 and Aes and no code
# shared with it: one fixed key, iv, nonce and time, a `cards` in, the payload,
# the sealed message and the `ans` out.
#
# A case is {op, akey, iv, nonce, ts, n, atMs, cards, allow} for a permit and
# {..., mid, picks, questions} for an ask. Bytes are lowercase hex, `picks` is
# one bit mask of options a question, `mid` the 10 random bytes of an ask's id.

function ConvertFrom-NvAnswerHex([string]$Hex) {
    $b = New-Object byte[] ($Hex.Length / 2)
    for ($i = 0; $i -lt $b.Length; $i++) { $b[$i] = [Convert]::ToByte($Hex.Substring($i * 2, 2), 16) }
    return , $b
}

function ConvertTo-NvAnswerB64([byte[]]$Bytes) {
    return ([Convert]::ToBase64String($Bytes)).TrimEnd('=').Replace('+', '-').Replace('/', '_')
}

function Get-NvAnswerHmac([byte[]]$Key, [string]$Text) {
    $h = New-Object System.Security.Cryptography.HMACSHA256
    try { $h.Key = $Key; return , $h.ComputeHash([Text.Encoding]::UTF8.GetBytes($Text)) } finally { $h.Dispose() }
}

function New-NvAnswerSealed([byte[]]$A, [string]$Prefix, [string]$Label, [string]$Mid, [byte[]]$Iv, [string]$Payload) {
    $k = Get-NvAnswerHmac $A ($Label + $Mid)
    $aes = [System.Security.Cryptography.Aes]::Create()
    try {
        $aes.Mode = [System.Security.Cryptography.CipherMode]::CBC
        $aes.Padding = [System.Security.Cryptography.PaddingMode]::PKCS7
        $aes.Key = Get-NvAnswerHmac $k 'enc'
        $aes.IV = $Iv
        $data = [Text.Encoding]::UTF8.GetBytes($Payload)
        $t = $aes.CreateEncryptor()
        try { $ct = $t.TransformFinalBlock($data, 0, $data.Length) } finally { $t.Dispose() }
    }
    finally { $aes.Dispose() }
    $head = $Prefix, $Mid, (ConvertTo-NvAnswerB64 $Iv), (ConvertTo-NvAnswerB64 $ct) -join '.'
    return $head + '.' + (ConvertTo-NvAnswerB64 (Get-NvAnswerHmac (Get-NvAnswerHmac $k 'mac') $head))
}

function Get-NvDeviceAnswer($In) {
    # every text in it is plain ASCII with nothing to escape, so the JSON is
    # written out as the spec has it
    $a = ConvertFrom-NvAnswerHex $In.akey
    $iv = ConvertFrom-NvAnswerHex $In.iv
    $nonce = ConvertTo-NvAnswerB64 (ConvertFrom-NvAnswerHex $In.nonce)
    if ($In.op -ceq 'permit') {
        $card = @($In.cards.permit)[0]
        $act = if ($In.allow) { 'permit' } else { 'refuse' }
        $mid = [string]$card.aid
        $payload = '{"v":1,"act":"' + $act + '","text":"","nonce":"' + $nonce + '","ts":' + $In.ts
        if ($In.allow) { $payload += ',"h":"' + $card.h + '"' }
        $payload += '}'
        $raw = New-NvAnswerSealed $a 'chatq1' 'chatq-alert:' $mid $iv $payload
        $ans = '{"t":"ans","n":' + $In.n + ',"kind":"permit","rid":"' + $card.rid + '","job":"' + $card.job + '","act":"' + $act + '","raw":"' + $raw + '"}'
    }
    else {
        $card = @($In.cards.ask)[0]
        $mid = -join @(foreach ($b in (ConvertFrom-NvAnswerHex $In.mid)) { 'abcdefghijklmnopqrstuvwxyz234567'[$b -band 31] })
        $picks = @($In.picks)
        $lists = @(); $other = @()
        for ($q = 0; $q -lt @($card.q).Count; $q++) {
            $on = @(for ($i = 0; $i -lt @(@($card.q)[$q].o).Count; $i++) { if (([int]$picks[$q] -shr $i) -band 1) { $i } })
            $lists += '[' + ($on -join ',') + ']'
            $other += '""'
        }
        $payload = '{"v":3,"act":"answer","h":"","id":"' + $card.sid8 + '","rid":"' + $card.rid + '","qh":"' + $card.qh +
            '","a":[' + ($lists -join ',') + '],"o":[' + ($other -join ',') + '],"nonce":"' + $nonce + '","ts":' + $In.ts + '}'
        $raw = New-NvAnswerSealed $a 'chatq3c' 'chatq-phone:' $mid $iv $payload
        $ans = '{"t":"ans","n":' + $In.n + ',"kind":"ask","rid":"' + $card.rid + '","raw":"' + $raw + '"}'
    }
    return [ordered]@{ mid = $mid; payload = $payload; raw = $raw; ans = $ans }
}

function New-NvAnswerRun([int]$Start, [int]$Count) { return (-join @(for ($i = 0; $i -lt $Count; $i++) { ($Start + $i).ToString('x2') })) }

function New-NvAnswerCase([string]$Name, [string]$Op, [int]$Seed, [int]$N, $Permit, $Ask, $More) {
    $in = [ordered]@{
        op = $Op; akey = (New-NvAnswerRun 0xa0 32); iv = (New-NvAnswerRun $Seed 16); nonce = (New-NvAnswerRun ($Seed + 40) 16)
        ts = 1766480000000; n = $N; atMs = 1766479940000
        cards = [ordered]@{ t = 'cards'; permit = @($Permit | Where-Object { $_ }); ask = @($Ask | Where-Object { $_ }) }
    }
    foreach ($k in $More.Keys) { $in[$k] = $More[$k] }
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'device-answer' -About 'The desk device''s answers (docs/desk-device-spec.md 8.5), one fixed key, iv, nonce and time: the firmware seals each `cards` entry and must make these bytes (device/test), and chatq-send''s own answer::permit and answer::ask must take them (native/crates/chatq-send/tests/device_answer_vectors.rs).' -Cases {
    $permit = [ordered]@{
        rid = '0f9c2b7a4d1e4c33a1b2c3d4e5f60718'; job = '20261223-101500-ab12'; n = 12; aid = 'k3n7q2m5xa'
        h = '85441a43c7cb9f242a5c20c6648026689c795ad4e8321e215bf68d48fc9a4b1c'; tool = 'Bash'; what = 'git push origin main'
        about = 'Push the branch'; folder = 'proj'; chat = 'Port the card'; until = 1766480300000; part = $false; btn = $true
    }
    $ask = [ordered]@{
        rid = '5e1d0a9b8c7f46e2b3a4958677a8b9c0'
        qh = '2f2fc7f2e9ce13b09b84f63d54d0b4a59f4dbd46aea41da67023817e2d0c5e59'
        sid8 = '9a8b7c6d'
        until = 1766480300000
        btn = $true
        chat = 'Tidy the notes'
        why = ''
        q = @(
            [ordered]@{ head = 'Branch'; text = 'Which branch should the fix go to?'; multi = $false; o = @(([ordered]@{ l = 'main'; d = 'the default one' }), ([ordered]@{ l = 'release'; d = '' })) }
            [ordered]@{ head = 'Checks'; text = 'Which checks should run?'; multi = $true; o = @(([ordered]@{ l = 'Tests'; d = '' }), ([ordered]@{ l = 'Clippy'; d = '' }), ([ordered]@{ l = 'Format'; d = '' })) }
        )
    }
    New-NvAnswerCase 'permit allow' 'permit' 1 7 $permit $null ([ordered]@{ allow = $true })
    New-NvAnswerCase 'permit deny' 'permit' 2 8 $permit $null ([ordered]@{ allow = $false })
    New-NvAnswerCase 'a question with single and multi select' 'ask' 3 9 $null $ask ([ordered]@{ mid = (New-NvAnswerRun 0x30 10); picks = @(2, 5); questions = '[{"question":"Which branch should the fix go to?","header":"Branch","multiSelect":false,"options":[{"label":"main","description":"the default one"},{"label":"release","description":""}]},{"question":"Which checks should run?","header":"Checks","multiSelect":true,"options":[{"label":"Tests","description":""},{"label":"Clippy","description":""},{"label":"Format","description":""}]}]' })
} -Expect {
    param($In, $Name)
    return (Get-NvDeviceAnswer $In)
}
