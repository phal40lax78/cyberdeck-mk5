# tests/vectors/pair-state.ps1: native/vectors/pair-state.json, what pairing
# changes: config.json and data/replies.json before and after a start, an
# answer (taken, the same again, a sixth, refused by each check), a confirm
# and its refusals, a cancel and a forget - Start-ChatqReplyPairing,
# Receive-ChatqPairing, Confirm-ChatqPairCandidate, Stop-ChatqReplyPairing
# and Remove-ChatqReplyPhone (src/phone.ps1) over an Enter-NvData data/ -
# and the pure ones: Get-ChatqPairLink, Test-ChatqLinkChannel,
# Get-ChatqPairChannels and PairTrusted. chatq_core::pairing and
# chatq_core::replystate are the native side, run by
# native/crates/chatq-core/tests/pair_state_vectors.rs.
#
# No clock can be given to these functions, so a time in an input is '@+600'
# or '@-60', seconds from now, and a time in an answer is 'now+600', to the
# minute. A secret is {seal: <text>} both ways. This PC's name is 'PC', the
# random names are the alphabet's start, the key pair is the fixture's and
# the send is recorded. Every topic and key here is made up.

function Get-NvPairStateKey {
    # a phone's key: 32 bytes of $Fill, in base64url
    param([int]$Fill)
    return ConvertTo-ChatqB64Url ([byte[]](, [byte]$Fill * 32))
}

function Get-NvPairStateRsa {
    $p = (Get-Content -LiteralPath (Join-Path $root 'tests\fixtures\pair-vector.json') -Raw | ConvertFrom-Json).private
    $kp = New-Object System.Security.Cryptography.RSAParameters
    foreach ($n in 'Modulus', 'Exponent', 'D', 'P', 'Q', 'DP', 'DQ', 'InverseQ') { $kp.$n = [Convert]::FromBase64String([string]$p.$n) }
    $o = [pscustomobject]@{ Kp = $kp }
    $o | Add-Member -MemberType ScriptMethod -Name ExportParameters -Value { param($x) return $this.Kp }
    $o | Add-Member -MemberType ScriptMethod -Name Dispose -Value { }
    return $o
}

function Expand-NvPairState {
    # '@+n' as the stamp n seconds from $Now; {seal} sealed as config.json
    # and replies.json keep a secret
    param($V, [DateTimeOffset]$Now)
    if ($V -is [string]) {
        if ($V -cmatch '^@([+-]\d+)$') { return $Now.AddSeconds([int]$Matches[1]).UtcDateTime.ToString('o') }
        return $V
    }
    if ($null -eq $V -or $V -is [ValueType]) { return $V }
    if ($V.GetType().FullName -eq 'System.Management.Automation.PSCustomObject') {
        $names = @($V.PSObject.Properties | ForEach-Object { $_.Name })
        if ($names.Count -eq 1 -and $names[0] -ceq 'seal') { return [pscustomobject](Protect-ChatqSecret ([string]$V.seal)) }
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[$p.Name] = Expand-NvPairState $p.Value $Now }
        return [pscustomobject]$o
    }
    return , @(foreach ($x in $V) { Expand-NvPairState $x $Now })
}

function Hide-NvPairStateSecret {
    # {value, protected} as {seal: <what it opens to>}; a private key as '*'
    param($V)
    if ($null -eq $V -or $V -is [string] -or $V -is [ValueType]) { return $V }
    if ($V.GetType().FullName -eq 'System.Management.Automation.PSCustomObject') {
        $names = @($V.PSObject.Properties | ForEach-Object { $_.Name })
        if ($names.Count -eq 2 -and $names -ccontains 'value' -and $names -ccontains 'protected') {
            $t = [string](Unprotect-ChatqSecret $V)
            if ($t.StartsWith('{"Modulus"')) { $t = '*' }
            return [ordered]@{ seal = $t }
        }
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[$p.Name] = Hide-NvPairStateSecret $p.Value }
        return $o
    }
    return , @(foreach ($x in $V) { Hide-NvPairStateSecret $x })
}

function Read-NvPairStateFile {
    # a file of data/ with its times as ages and its secrets opened
    param([string]$Path, [DateTimeOffset]$Now)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $text = [IO.File]::ReadAllText($Path)
    $age = {
        param($m)
        $s = ([DateTimeOffset]::Parse($m.Value, [Globalization.CultureInfo]::InvariantCulture) - $Now).TotalSeconds
        $r = [int]([math]::Round($s / 60) * 60)
        if ($r -ge 0) { "now+$r" } else { "now$r" }
    }
    $text = [regex]::Replace($text, '\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)', [System.Text.RegularExpressions.MatchEvaluator]$age)
    $o = $text | ConvertFrom-Json
    if ($o.PSObject.Properties['since'] -and $null -ne $o.since) {
        $r = [int]([math]::Round(($o.since - $Now.ToUnixTimeSeconds()) / 60.0) * 60)
        $o.since = if ($r -ge 0) { "now+$r" } else { "now$r" }
    }
    return Hide-NvPairStateSecret $o
}

function New-NvPairStateConfig {
    # join alone, replies on with a topic; $Reply's fields over that, a
    # $null value dropping one
    param([System.Collections.IDictionary]$Reply, [System.Collections.IDictionary]$More)
    $rp = [ordered]@{ on = $true; topic = [ordered]@{ seal = 'topic-old' } }
    if ($Reply) { foreach ($k in @($Reply.Keys)) { if ($null -eq $Reply[$k]) { $rp.Remove($k) } else { $rp[$k] = $Reply[$k] } } }
    $c = [ordered]@{ join = [ordered]@{ apiKey = 'k'; device = 'd' }; reply = $rp }
    if ($More) { foreach ($k in @($More.Keys)) { $c[$k] = $More[$k] } }
    return $c
}

function New-NvPairStatePairing {
    param([System.Collections.IDictionary]$More, [string]$Expires = '@+600')
    $p = [ordered]@{ id = 'pairidabcd'; key = [ordered]@{ seal = '{"Modulus":"AQAB"}' }; expires = $Expires; relay = '' }
    if ($More) { foreach ($k in @($More.Keys)) { $p[$k] = $More[$k] } }
    return $p
}

function New-NvPairStateCandidate {
    param([string]$Id, [int]$Fill, [string]$Code, [string]$PairId = 'pairidabcd')
    $d = Get-NvPairStateKey $Fill
    if (-not $Code) { $Code = Get-ChatqPairCode (ConvertFrom-ChatqB64Url $d) -Spaced }
    return [ordered]@{ id = $Id; pid = $PairId; d = [ordered]@{ seal = $d }; label = "phone $Fill"; code = $Code; at = '@-60'; expires = '@+600' }
}

function New-NvPairStateReplies {
    param([object[]]$Candidates = @(), [System.Collections.IDictionary]$More)
    $alert = [ordered]@{ at = '@-60'; expires = '@+3600'; event = 'done'; jobId = 'j1'; seq = 1; sessionId = 's'; provider = 'claude'; title = 't'; uses = 0; path = ''; cwd = '' }
    $s = [ordered]@{ openUntil = '@+1800'; lastId = 'before'; alerts = [ordered]@{ al1 = $alert }; refused = [ordered]@{ al1 = '@-60' }; pairCandidates = @($Candidates) }
    if ($More) { foreach ($k in @($More.Keys)) { $s[$k] = $More[$k] } }
    return $s
}

function New-NvPairStateOp {
    param([string]$Name, [System.Collections.IDictionary]$In, $Config, $Replies)
    if ($null -ne $Config) { $In['config'] = $Config }
    if ($null -ne $Replies) { $In['replies'] = $Replies }
    return [ordered]@{ name = $Name; input = $In }
}

Register-NvVector -Name 'pair-state' -About 'What pairing changes (src/phone.ps1): config.json and replies.json after a start, an answer to it, a confirm, a cancel and a forget, and what each answers; the pairing link, the channels that can carry it and whether a pairing is trusted. A time in an input is @+n seconds from now and in an answer now+n to the minute; a secret is {seal: text}; a private key is *; this PC is PC.' -Cases {
    # --- the link and who carries it ------------------------------------------
    $link = [ordered]@{ kind = 'link'; server = 'https://ntfy.sh'; relay = $null; topic = 'chatq-topic'; page = 'https://pages.example/reply.html'; joinOnly = $false }
    [ordered]@{ name = 'a link'; input = $link }
    [ordered]@{ name = 'a link, Join alone'; input = [ordered]@{ kind = 'link'; server = 'https://ntfy.example/x y'; relay = $null; topic = 'chatq-topic'; page = 'https://pages.example/reply.html'; joinOnly = $true } }
    [ordered]@{ name = 'a link through a relay'; input = [ordered]@{ kind = 'link'; server = 'https://ntfy.sh'; relay = 'https://relay.example/a&b=#'; topic = 'chatq-topic'; page = 'https://pages.example/reply.html'; joinOnly = $false } }
    $chan = [ordered]@{
        'nothing' = [ordered]@{}
        'join' = [ordered]@{ join = [ordered]@{ apiKey = 'k'; device = 'd' } }
        'join with no device' = [ordered]@{ join = [ordered]@{ apiKey = 'k' } }
        'ntfy on its own server' = [ordered]@{ ntfy = [ordered]@{ topic = 't' } }
        'ntfy over https in capitals' = [ordered]@{ ntfy = [ordered]@{ topic = 't'; server = 'HTTPS://n.example' } }
        'ntfy over http' = [ordered]@{ ntfy = [ordered]@{ topic = 't'; server = 'http://n.example' } }
        'ntfy with no topic' = [ordered]@{ ntfy = [ordered]@{ server = 'https://n.example' } }
        'a command without the link' = [ordered]@{ command = 'x' }
        'a command with the link' = [ordered]@{ command = 'x'; commandLinks = $true }
        'Web Push alone' = [ordered]@{ push = [ordered]@{ on = $true; subs = @([ordered]@{ endpoint = 'https://p.example/1' }) } }
        'join and ntfy' = [ordered]@{ join = [ordered]@{ apiKey = 'k'; device = 'd' }; ntfy = [ordered]@{ topic = 't' } }
    }
    foreach ($k in @($chan.Keys)) { [ordered]@{ name = "channels: $k"; input = [ordered]@{ kind = 'channels'; config = $chan[$k] } } }
    $trust = New-NvPairStatePairing ([ordered]@{ joinOnly = $true })
    [ordered]@{ name = 'trusted'; input = [ordered]@{ kind = 'channels'; config = (New-NvPairStateConfig ([ordered]@{ trustJoin = $true; pairing = $trust })) } }
    [ordered]@{ name = 'trustJoin off since'; input = [ordered]@{ kind = 'channels'; config = (New-NvPairStateConfig ([ordered]@{ pairing = $trust })) } }
    [ordered]@{ name = 'not marked Join-only'; input = [ordered]@{ kind = 'channels'; config = (New-NvPairStateConfig ([ordered]@{ trustJoin = $true; pairing = (New-NvPairStatePairing) })) } }
    [ordered]@{ name = 'a trusted pairing run out'; input = [ordered]@{ kind = 'channels'; config = (New-NvPairStateConfig ([ordered]@{ trustJoin = $true; pairing = (New-NvPairStatePairing ([ordered]@{ joinOnly = $true }) '@-60') })) } }

    # --- start ----------------------------------------------------------------
    $push = [ordered]@{ on = $true; vapid = 'kept'; subs = @([ordered]@{ endpoint = 'https://p.example/1' }) }
    $paired = [ordered]@{ key = [ordered]@{ seal = (Get-NvPairStateKey 9) }; phone = 'old'; pairedAt = '@-600'; pairedRelay = '' }
    New-NvPairStateOp 'start, no reply block' ([ordered]@{ kind = 'start'; qr = $false; sent = $true; via = @('join') }) ([ordered]@{ join = [ordered]@{ apiKey = 'k'; device = 'd' } })
    New-NvPairStateOp 'start over a paired phone, its alerts and its Web Push' ([ordered]@{ kind = 'start'; qr = $false; sent = $true; via = @('join') }) (New-NvPairStateConfig $paired ([ordered]@{ push = $push })) (New-NvPairStateReplies @((New-NvPairStateCandidate 'c1' 1)))
    New-NvPairStateOp 'start with a relay' ([ordered]@{ kind = 'start'; qr = $false; sent = $true; via = @('join') }) (New-NvPairStateConfig ([ordered]@{ relay = 'HTTPS://Relay.Example/' }))
    New-NvPairStateOp 'start, Join alone and trusted' ([ordered]@{ kind = 'start'; qr = $false; sent = $true; via = @('join') }) (New-NvPairStateConfig ([ordered]@{ trustJoin = $true }))
    New-NvPairStateOp 'start trusted, sent by more than Join' ([ordered]@{ kind = 'start'; qr = $false; sent = $true; via = @('join', 'ntfy') }) (New-NvPairStateConfig ([ordered]@{ trustJoin = $true }))
    New-NvPairStateOp 'start, the alert not sent' ([ordered]@{ kind = 'start'; qr = $false; sent = $false; via = @() }) (New-NvPairStateConfig $paired)
    New-NvPairStateOp 'start as a QR code, never trusted' ([ordered]@{ kind = 'start'; qr = $true; sent = $false; via = @() }) (New-NvPairStateConfig ([ordered]@{ trustJoin = $true }))
    New-NvPairStateOp 'start with no channel' ([ordered]@{ kind = 'start'; qr = $false; sent = $true; via = @() }) ([ordered]@{ reply = [ordered]@{ on = $false } })

    # --- an answer ------------------------------------------------------------
    $waiting = New-NvPairStateConfig ([ordered]@{ pairing = (New-NvPairStatePairing) })
    $good = Get-NvPairStateKey 1
    $answers = [ordered]@{
        'good' = [ordered]@{ d = $good; label = 'Pixel 9'; age = 0 }
        'with no label' = [ordered]@{ d = $good; age = 5 }
        'with control and format characters' = [ordered]@{ d = $good; label = ([string][char]0x202E + " a`tb" + [char]0x200B + "c`r`n "); age = 0 }
        'with a label of 50, an emoji across the cut' = [ordered]@{ d = $good; label = (('x' * 39) + [char]0xD83D + [char]0xDE00 + 'yyyy'); age = 0 }
        'with a number for a label' = [ordered]@{ d = $good; label = 7; age = 0 }
        '19 minutes old' = [ordered]@{ d = $good; age = 1140 }
        '19 minutes ahead' = [ordered]@{ d = $good; age = -1140 }
        'too old' = [ordered]@{ d = $good; age = 5000 }
        'too far ahead' = [ordered]@{ d = $good; age = -5000 }
        'with no ts' = [ordered]@{ d = $good }
        'with a ts that is no number' = [ordered]@{ d = $good; ts = 'soon' }
        'with a ts far past what [int] holds' = [ordered]@{ d = $good; ts = 1e300 }
        'with a ts far before what [int] holds' = [ordered]@{ d = $good; ts = -1e300 }
        'with no key' = [ordered]@{ age = 0 }
        'with a key of 31 bytes' = [ordered]@{ d = (ConvertTo-ChatqB64Url (New-Object 'byte[]' 31)); age = 0 }
        'with a key that is no base64url' = [ordered]@{ d = ($good.Substring(0, 42) + '='); age = 0 }
    }
    foreach ($k in @($answers.Keys)) { New-NvPairStateOp "answer $k" ([ordered]@{ kind = 'receive'; id = 'msg1'; payload = $answers[$k] }) $waiting (New-NvPairStateReplies) }
    $other = New-NvPairStateCandidate 'c0' 9 -PairId 'pairolder0'
    $one = New-NvPairStateCandidate 'c1' 1
    New-NvPairStateOp 'answer beside another pairing''s' ([ordered]@{ kind = 'receive'; id = 'msg1'; payload = [ordered]@{ d = (Get-NvPairStateKey 2); age = 0 } }) $waiting (New-NvPairStateReplies @($other, $one))
    New-NvPairStateOp 'answer again' ([ordered]@{ kind = 'receive'; id = 'msg2'; payload = [ordered]@{ d = $good; label = 'Pixel 9'; age = 0 } }) $waiting (New-NvPairStateReplies @($one))
    $five = @(1..5 | ForEach-Object { New-NvPairStateCandidate "c$_" $_ })
    New-NvPairStateOp 'a sixth answer' ([ordered]@{ kind = 'receive'; id = 'msg6'; payload = [ordered]@{ d = (Get-NvPairStateKey 6); age = 0 } }) $waiting (New-NvPairStateReplies $five)
    New-NvPairStateOp 'the fifth of five again' ([ordered]@{ kind = 'receive'; id = 'msg6'; payload = [ordered]@{ d = (Get-NvPairStateKey 5); age = 0 } }) $waiting (New-NvPairStateReplies $five)
    New-NvPairStateOp 'answer by a relay id' ([ordered]@{ kind = 'receive'; id = ('keep' + ('0' * 28)); payload = [ordered]@{ d = $good; age = 0 } }) $waiting (New-NvPairStateReplies)

    # --- confirm --------------------------------------------------------------
    $two = @($one, (New-NvPairStateCandidate 'c2' 2))
    $code = Get-ChatqPairCode (ConvertFrom-ChatqB64Url $good)
    $confirm = {
        param($Name, $Code, $Id, $Config, $Candidates)
        New-NvPairStateOp $Name ([ordered]@{ kind = 'confirm'; code = $Code; id = $Id }) $Config (New-NvPairStateReplies @($Candidates))
    }
    & $confirm 'confirm by code' $code $null $waiting $two
    & $confirm 'confirm by code with a space' ($code.Substring(0, 3) + ' ' + $code.Substring(3)) $null $waiting $two
    & $confirm 'confirm by id' $null 'c2' $waiting $two
    & $confirm 'confirm, replies.listen always' $code $null (New-NvPairStateConfig ([ordered]@{ listen = 'always'; pairing = (New-NvPairStatePairing) })) $two
    & $confirm 'confirm over a relay''s pairing' $code $null (New-NvPairStateConfig ([ordered]@{ pairing = (New-NvPairStatePairing ([ordered]@{ relay = 'https://relay.example' })) })) $two
    $bare = New-NvPairStatePairing
    $bare.Remove('relay')
    & $confirm 'confirm a pairing that names no relay' $code $null (New-NvPairStateConfig ([ordered]@{ pairedRelay = 'https://old.example'; pairing = $bare })) $two
    & $confirm 'confirm with five digits' '12345' $null $waiting $two
    & $confirm 'confirm with an id of another' $null 'zz' $waiting $two
    & $confirm 'confirm a code nobody has' '000000' $null $waiting $two
    & $confirm 'confirm with nothing in yet' '000000' $null $waiting @()
    & $confirm 'confirm with no pairing' $code $null (New-NvPairStateConfig) $two
    & $confirm 'confirm a pairing run out' $code $null (New-NvPairStateConfig ([ordered]@{ pairing = (New-NvPairStatePairing $null '@-60') })) $two
    & $confirm 'confirm two with one code' $code $null $waiting @($one, (New-NvPairStateCandidate 'c3' 3 (Get-ChatqPairCode (ConvertFrom-ChatqB64Url $good) -Spaced)))
    $unreadable = New-NvPairStateCandidate 'c1' 1
    $unreadable['d'] = [ordered]@{ value = '414243'; protected = $true }
    & $confirm 'confirm a key that does not open' $code $null $waiting @($unreadable)

    # --- cancel and forget ----------------------------------------------------
    $mine = New-NvPairStateReplies @($one)
    $with = [ordered]@{ key = [ordered]@{ seal = (Get-NvPairStateKey 9) }; phone = 'old'; pairedAt = '@-600'; pairedRelay = '' }
    $both = $with + [ordered]@{ pairing = (New-NvPairStatePairing) }
    foreach ($k in 'cancel', 'forget') {
        New-NvPairStateOp "$k, a pairing waiting" ([ordered]@{ kind = $k }) $waiting $mine
        New-NvPairStateOp "$k, a pairing waiting beside a phone" ([ordered]@{ kind = $k }) (New-NvPairStateConfig $both ([ordered]@{ push = $push })) $mine
        New-NvPairStateOp "$k, a phone and no pairing" ([ordered]@{ kind = $k }) (New-NvPairStateConfig $with) $mine
        New-NvPairStateOp "$k, a pairing run out" ([ordered]@{ kind = $k }) (New-NvPairStateConfig ([ordered]@{ pairing = (New-NvPairStatePairing $null '@-60') })) $mine
        New-NvPairStateOp "$k, a run that ended between the saves" ([ordered]@{ kind = $k }) (New-NvPairStateConfig) $mine
        New-NvPairStateOp "$k, no reply block" ([ordered]@{ kind = $k }) ([ordered]@{}) $mine
    }
} -Expect {
    param($In, $Name)
    if ($In.kind -eq 'link') {
        $rc = [pscustomobject]@{ Server = [string]$In.server; Relay = $In.relay; Topic = [string]$In.topic; Page = [string]$In.page }
        $kp = (Get-NvPairStateRsa).Kp
        $l = Get-ChatqPairLink $rc 'pairidabcd' $kp.Modulus $kp.Exponent -JoinOnly:([bool]$In.joinOnly)
        return [ordered]@{ link = ($l -replace '&h=[^&]*', '&h=PC') }
    }
    $dir = Enter-NvData $Name
    $now = [DateTimeOffset]::UtcNow
    $cfgPath = Join-Path $dir 'config.json'
    $write = {
        param($Path, $Value)
        [IO.File]::WriteAllText($Path, (ConvertTo-Json -InputObject (Expand-NvPairState $Value $now) -Depth 8))
    }
    if ($null -ne $In.config) { & $write $cfgPath $In.config }
    if ($In.kind -eq 'channels') {
        $cfg = Get-ChatqConfig
        return [ordered]@{
            link = [bool](Test-ChatqLinkChannel $cfg -NoPush); channels = @(Get-ChatqPairChannels $cfg)
            trusted = [bool](Get-ChatqReplyConfig $cfg).PairTrusted
        }
    }
    if ($null -ne $In.replies) { & $write $script:ChatqReplyPath $In.replies }
    $keep = @{}
    foreach ($f in 'New-ChatqRsa', 'New-ChatqRandomName', 'Send-ChatqAlert', 'Get-ChatqPairLink', 'Write-ChatqReplyLog', 'Test-ChatqWatcherAlive', 'Start-ChatqWatcherProcess') {
        $keep[$f] = (Get-Item "function:$f").ScriptBlock
    }
    $script:NvPairStateLink = $keep['Get-ChatqPairLink']
    $script:NvPairStateLog = New-Object System.Collections.ArrayList
    $script:NvPairStateSent = $null
    $script:NvPairStateSend = $In
    try {
        Set-Item function:script:New-ChatqRsa { param($Bits) Get-NvPairStateRsa }
        Set-Item function:script:New-ChatqRandomName { param([int]$Length) 'abcdefghijklmnopqrstuvwxyz234567'.Substring(0, $Length) }
        Set-Item function:script:Get-ChatqPairLink {
            param($Rc, [string]$PairId, [byte[]]$Modulus, [byte[]]$Exponent, [switch]$JoinOnly)
            (& $script:NvPairStateLink $Rc $PairId $Modulus $Exponent -JoinOnly:$JoinOnly) -replace '&h=[^&]*', '&h=PC'
        }
        Set-Item function:script:Write-ChatqReplyLog { param([string]$Text) [void]$script:NvPairStateLog.Add($Text) }
        Set-Item function:script:Test-ChatqWatcherAlive { $true }
        Set-Item function:script:Start-ChatqWatcherProcess { $false }
        Set-Item function:script:Send-ChatqAlert {
            param($Kind, $Text, $Priority, [switch]$Loud, [string]$PairLink, [switch]$Quick)
            if ($PairLink) { $script:NvPairStateSent = $PairLink }
            $script:ChatqLastPairVia = @($script:NvPairStateSend.via)
            $script:ChatqLastAlertError = $null
            if ($Kind -eq 'pair') { return [bool]$script:NvPairStateSend.sent }
            return $true
        }
        $script:ChatqReplyJunkLog = @{}
        $script:ChatqReplyHandled = @{}
        $res = [ordered]@{}
        switch ([string]$In.kind) {
            'start' {
                $r = Start-ChatqReplyPairing -Qr:([bool]$In.qr)
                $res.code = $r.Code
                $res.trusted = [bool]$r.Trusted
                $res.link = if ($r.Qr) { $r.Link } else { $script:NvPairStateSent }
            }
            'receive' {
                $pl = [ordered]@{ v = '2' }
                foreach ($p in $In.payload.PSObject.Properties) {
                    if ($p.Name -ceq 'age') { $pl.ts = $now.ToUnixTimeMilliseconds() - 1000 * [long]$p.Value }
                    else { $pl[$p.Name] = $p.Value }
                }
                $opened = [pscustomobject]@{ Ok = $true; Error = $null; Payload = [pscustomobject]$pl }
                $r = Receive-ChatqPairing (Get-ChatqReplyConfig (Get-ChatqConfig)) ([string]$In.id) 'x' $opened
                $log = @($script:NvPairStateLog) -join "`n"
                $res.taken = if ($log -cmatch ' refused - five answers') { 'full' }
                elseif ($log -cmatch '^pairing \S+ refused - (.*)$') { 'refused' }
                elseif ($log -cmatch ' again, code ') { 'again' }
                else { 'added' }
                # an age is counted from the call, so it may be a second on
                if ($res.taken -eq 'refused') { $res.why = $Matches[1] -replace '\d+ s ', '# s ' }
                if ($r -and $r -isnot [string]) { $res.label = $r.Label; $res.codeShown = $r.Code }
            }
            'confirm' {
                $r = Confirm-ChatqPairCandidate -Code ([string]$In.code) -Id ([string]$In.id)
                $res.code = $r.Code; $res.error = $r.Error; $res.label = $r.Label
            }
            'cancel' { $r = Stop-ChatqReplyPairing; $res.code = $r.Code; $res.was = [bool]$r.Was }
            'forget' { $r = Remove-ChatqReplyPhone; $res.code = $r.Code; $res.was = [bool]$r.Was }
        }
    }
    finally {
        foreach ($f in @($keep.Keys)) { Set-Item "function:script:$f" $keep[$f] }
    }
    $res.config = Read-NvPairStateFile $cfgPath $now
    $res.replies = Read-NvPairStateFile $script:ChatqReplyPath $now
    return $res
}
