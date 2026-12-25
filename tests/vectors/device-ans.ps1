# tests/vectors/device-ans.ps1: native/vectors/device-ans.json, the desk
# device's `ans` (docs/desk-device-spec.md 8.5, "The link's part"), made by a
# PowerShell reading of the spec: the `cards` last sent, the `ans`, and how
# many seconds ago an answer file there was written (null: none) in; the `ack`
# and the file written, its `at` left out, or neither.

function New-NvDevAnsCase([string]$Name, $Set = @{}, $Age = $null, [string]$Kind = 'permit') {
    $cards = [ordered]@{
        t = 'cards'
        permit = @(
            [ordered]@{ rid = 'abcdefghij'; job = '20261216-101500-4f0c'; aid = 'klmnopqrst'; btn = $true }
            [ordered]@{ rid = 'nobuttons2'; job = '20261216-101500-4f0c'; aid = 'klmnopqrs2'; btn = $false }
        )
        ask = @(
            [ordered]@{ rid = 'uvwxyz2345'; btn = $true }
            [ordered]@{ rid = 'nobuttons3'; btn = $false }
        )
    }
    $ans = if ($Kind -ceq 'permit') {
        [ordered]@{ t = 'ans'; n = 7; kind = 'permit'; rid = 'abcdefghij'; job = '20261216-101500-4f0c'; act = 'permit'; raw = 'chatq1.klmnopqrst.aaaa.bbbb.cc-_' }
    }
    else {
        [ordered]@{ t = 'ans'; n = 8; kind = 'ask'; rid = 'uvwxyz2345'; raw = 'chatq3c.abcdefghij.aaaa.bbbb.cccc' }
    }
    foreach ($k in $Set.Keys) { $ans[$k] = $Set[$k] }
    return [ordered]@{ name = $Name; input = [ordered]@{ cards = $cards; ans = $ans; age = $Age } }
}

Register-NvVector -Name 'device-ans' -About 'The desk device''s ans (docs/desk-device-spec.md 8.5): the cards last sent, the ans and the age of an answer file already there in; the ack and the file written (without at), or the refusal. A card not sent, one with no buttons, a raw too long or of another alphabet, a job or rid with a path in it, an answer file still young.' -Cases {
    New-NvDevAnsCase 'permit: allow'
    New-NvDevAnsCase 'permit: deny' @{ act = 'refuse' }
    New-NvDevAnsCase 'ask' -Kind 'ask'
    New-NvDevAnsCase 'ask: act and job are not read' ([ordered]@{ act = 'permit'; job = '..' }) -Kind 'ask'
    New-NvDevAnsCase 'an old answer is replaced' -Age 4
    New-NvDevAnsCase 'a young answer stands' -Age 1
    New-NvDevAnsCase 'a card not sent' @{ rid = 'qqqqqqqqqq' }
    New-NvDevAnsCase 'an ask not sent' @{ rid = 'qqqqqqqqqq' } -Kind 'ask'
    New-NvDevAnsCase 'another job' @{ job = 'job2' }
    New-NvDevAnsCase 'a job with a path in it' @{ job = '..\..\ask' }
    New-NvDevAnsCase 'a rid with a path in it' @{ rid = '..\abcdefghij' }
    New-NvDevAnsCase 'an ask rid with a path in it' @{ rid = '../uvwxyz2345' } -Kind 'ask'
    New-NvDevAnsCase 'permit: no buttons' @{ rid = 'nobuttons2' }
    New-NvDevAnsCase 'ask: no buttons' @{ rid = 'nobuttons3' } -Kind 'ask'
    New-NvDevAnsCase 'another kind' @{ kind = 't' }
    New-NvDevAnsCase 'permit: another act' @{ act = 'allow' }
    New-NvDevAnsCase 'raw: 4096' @{ raw = ('a' * 4096) }
    New-NvDevAnsCase 'raw: 4097' @{ raw = ('a' * 4097) }
    New-NvDevAnsCase 'raw: empty' @{ raw = '' }
    New-NvDevAnsCase 'raw: a plus sign' @{ raw = 'chatq1.a+b' }
    New-NvDevAnsCase 'raw: a quote and a brace' @{ raw = 'a"}' }
    New-NvDevAnsCase 'raw: a letter outside ASCII' @{ raw = ('a' + [char]0x00E9) }
    New-NvDevAnsCase 'raw: a number' @{ raw = 12 }
    New-NvDevAnsCase 'no number' @{ n = 'x' }
} -Expect {
    param($In, $Name)
    $a = $In.ans
    if (-not ($a.n -is [int] -or $a.n -is [long])) { return [ordered]@{ ack = $null; file = $null; body = $null } }
    $no = { param($Say) [ordered]@{ ack = [ordered]@{ t = 'ack'; n = [long]$a.n; ok = $false; say = $Say }; file = $null; body = $null } }
    $kind = [string]$a.kind
    $card = $null
    if ($kind -ceq 'permit') { $card = @($In.cards.permit | Where-Object { [string]$_.rid -ceq [string]$a.rid -and [string]$_.job -ceq [string]$a.job })[0] }
    if ($kind -ceq 'ask') { $card = @($In.cards.ask | Where-Object { [string]$_.rid -ceq [string]$a.rid })[0] }
    $sealed = $a.raw -is [string] -and $a.raw -cmatch '^[A-Za-z0-9_.-]{1,4096}\z'
    $act = [string]$a.act
    if (-not $card -or -not $card.btn -or -not $sealed -or ($kind -ceq 'permit' -and $act -cne 'permit' -and $act -cne 'refuse')) { return (& $no 'That card is gone.') }
    if ($null -ne $In.age -and $In.age -lt 3) { return (& $no 'Already answered. Wait a moment.') }
    if ($kind -ceq 'ask') {
        $file = "ask/$($card.rid).ans.json"
        $body = [ordered]@{ v = 1; rid = [string]$card.rid; via = 'device'; raw = [string]$a.raw }
    }
    else {
        $file = "permit/$($card.job)/$($card.rid).ans.json"
        $body = [ordered]@{ v = 1; rid = [string]$card.rid; aid = [string]$card.aid; act = $act; raw = [string]$a.raw }
    }
    return [ordered]@{ ack = [ordered]@{ t = 'ack'; n = [long]$a.n; ok = $true; say = '' }; file = $file; body = $body }
}
