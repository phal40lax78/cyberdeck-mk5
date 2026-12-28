# Cyberdeck Mk.5, src/phone-down.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region phone: the PC -> phone channel -------------------------------------------
# Until 0.9.0 nothing went from the PC to the phone but a push, and a push is
# no place for a whole answer, a list of chats or the queue: Join's push is a
# GET its servers log, and 1,900 characters at most. So the PC also posts to a
# second ntfy.sh topic of its own - the down topic - sealed the way the phone
# seals its replies, and the page fetches from it:
#   a whole answer   with a done, needs input, failed or limited alert (kind reply)
#   a list, a board  what the phone asked for from a bookmark (kind list, board)
#   an ack           the PC's answer to anything else the phone asked (kind ack)
# The down topic is worked out from the phone's key D every time and is in no
# push, link or file, so nobody else knows where to read or post. Knowing it
# proves nothing all the same: every message on it is sealed and MACed.
#   downTopic = "chatq-" + 24 of [a-z2-7]: byte i of HMAC(D, "chatq-down-topic") mod 32
#   k_down    = HMAC(D, "chatq-down:" + did)      PC -> phone
#   k_phone   = HMAC(D, "chatq-phone:" + cid)     phone -> PC, not about an alert
#   enc = HMAC(k, "enc"), mac = HMAC(k, "mac")    as for every other k
#   head      = "chatq3d." + did + "." + b64url(iv) + "." + b64url(AES-CBC(enc, iv, deflateRaw(json)))
#   message   = head + "." + b64url(HMAC(mac, head))
# and "chatq3c." + cid for the phone's, its JSON not deflated. Each label is
# its own, so a message sealed one way never opens another way: one of these
# posted back to the reply topic fails the watcher's MAC, and the reverse.
#
# Deflate before the cipher: most answers then fit inline, which ntfy.sh
# keeps 12 hours, where an attachment lasts 3. It tells ntfy.sh the
# compressed length, which it sees to 16 bytes either way, and nothing an
# attacker chooses is mixed with a secret in a message they can make again.
#
# With a relay (reply.relay, tools/relay/worker.js) the sealed message goes to
# it first and is kept there, which spends none of ntfy.sh's day; ntfy.sh is
# what is left when the relay will not take it (Send-ChatqDown).

# a whole answer's sealed text inline up to this many characters; past it, an
# attachment. ntfy's message body is 4,096 bytes and a longer one turns into
# an attachment by itself, so there is room left for its own framing
$script:ChatqDownInline = 3900
# ntfy.sh takes a 2 MB attachment from an address without an account
$script:ChatqDownAttachMax = 1900000
# when a send to the down topic last failed, for one log line per 10 minutes
$script:ChatqDownErrAt = $null
# why the last Send-ChatqReplyText sent nothing, in words for the phone
$script:ChatqReplyTextWhy = $null
# a VS Code Remote Tunnel's name as reply.tunnel takes it: what goes into a
# URL's path as it is (Complete-ChatqDownHeader). docs/reply.html's
# tunnelUrl checks the same. \z, not $: .NET's $ lets a last newline by.
$script:ChatqTunnelNameRx = '^[A-Za-z0-9][A-Za-z0-9_-]{0,59}\z'

function Get-ChatqDownSettings {
    <#
    config.json's reply block, the part the down channel reads, with its
    defaults: Full (the whole answer with done, needs input, failed and
    limited alerts, on), FullMax (30000 characters, 2000 to 200000), Compose (the
    phone may list chats, queue to any and start new ones, on), NewMode (a
    chat the phone starts runs in this, then capped - default), Listen
    (alerts, or always), DownPerDay (150 whole answers a day) and Tunnel
    (this PC's VS Code Remote Tunnel name for the board's Open in VS Code
    link, '' for none or a name that is not one). -Master
    is the phone's key, for the down topic. Get-ChatqReplyConfig hands these
    on as its own fields.
    #>
    param($Reply, [byte[]]$Master)
    $has = { param($n) [bool]($Reply -and $Reply.PSObject.Properties[$n] -and $null -ne $Reply.$n -and '' -ne $Reply.$n) }
    $max = 30000
    if ((& $has 'fullMax') -and ($Reply.fullMax -as [int]) -ge 2000 -and ($Reply.fullMax -as [int]) -le 200000) { $max = [int]$Reply.fullMax }
    $day = 150
    if ((& $has 'downPerDay') -and ($Reply.downPerDay -as [int]) -ge 1) { $day = [Math]::Min(200, [int]$Reply.downPerDay) }
    $newMode = if ((& $has 'newMode') -and ([string]$Reply.newMode) -cin $script:ChatqModeLadder) { [string]$Reply.newMode } else { 'default' }
    [pscustomobject]@{
        Full = -not ((& $has 'full') -and $Reply.full -eq $false)
        FullMax = $max
        Compose = -not ((& $has 'compose') -and $Reply.compose -eq $false)
        NewMode = $newMode
        Listen = $(if ((& $has 'listen') -and [string]$Reply.listen -eq 'always') { 'always' } else { 'alerts' })
        DownPerDay = $day
        DownTopic = (Get-ChatqDownTopic $Master)
        Tunnel = $(if ((& $has 'tunnel') -and ([string]$Reply.tunnel) -cmatch $script:ChatqTunnelNameRx) { [string]$Reply.tunnel } else { '' })
    }
}

function Get-ChatqDownTopic {
    # the down topic of the phone's key D, or $null with no key
    param([byte[]]$Master)
    if ($null -eq $Master -or $Master.Length -ne 32) { return $null }
    $h = Get-ChatqHmac $Master ((New-Object System.Text.UTF8Encoding $false).GetBytes('chatq-down-topic'))
    $abc = 'abcdefghijklmnopqrstuvwxyz234567'
    return 'chatq-' + (-join @(for ($i = 0; $i -lt 24; $i++) { $abc[$h[$i] % 32] }))
}

function Get-ChatqPickTag {
    # The i= of an alert link: 8 letters of HMAC(D, 'chatq-pick:' + aid), the
    # down topic's mapping. The page makes the same tag from each pairing it
    # holds, and the one that matches is the PC that sent the alert. The alert
    # id is fresh each time, so two alerts' tags say nothing of each other or
    # of the PC. $null with no key, or an id that is not New-ChatqRandomName's
    # (10 letters of a-z2-7)
    param([byte[]]$Master, [string]$Aid)
    if ($null -eq $Master -or $Master.Length -ne 32) { return $null }
    if ($Aid -cnotmatch '^[a-z2-7]{10}$') { return $null }
    $h = Get-ChatqHmac $Master ((New-Object System.Text.UTF8Encoding $false).GetBytes('chatq-pick:' + $Aid))
    $abc = 'abcdefghijklmnopqrstuvwxyz234567'
    return (-join @(for ($i = 0; $i -lt 8; $i++) { $abc[$h[$i] % 32] }))
}

function Get-ChatqLabelKeys {
    # One message's keys under a label of its own: k from the phone's key D,
    # the label and the message's id, then enc and mac from k, as
    # Get-ChatqReplyKeys does for an alert's
    param([byte[]]$Master, [string]$Label, [string]$Id)
    $u = New-Object System.Text.UTF8Encoding $false
    $k = Get-ChatqHmac $Master ($u.GetBytes($Label + $Id))
    return (Get-ChatqReplyKeys -K $k)
}

function Protect-ChatqSealed {
    # The sealing every message shares, under one message's keys -Keys
    # (Get-ChatqReplyKeys, Get-ChatqLabelKeys): head = -Prefix + "." + -Id +
    # "." + b64url(iv) + "." + b64url(AES-CBC(enc, iv, -Data)), then "." +
    # b64url(HMAC(mac, head)). -Iv fixes what is otherwise random.
    param($Keys, [string]$Prefix, [string]$Id, [byte[]]$Data, [byte[]]$Iv)
    $u = New-Object System.Text.UTF8Encoding $false
    if (-not $Iv) { $Iv = New-ChatqRandomBytes 16 }
    $ct = Invoke-ChatqAes $Keys.Enc $Iv $Data -Encrypt
    $head = $Prefix + '.' + $Id + '.' + (ConvertTo-ChatqB64Url $Iv) + '.' + (ConvertTo-ChatqB64Url $ct)
    return $head + '.' + (ConvertTo-ChatqB64Url (Get-ChatqHmac $Keys.Mac ($u.GetBytes($head))))
}

function Compress-ChatqBytes {
    # raw deflate, RFC 1951 with no header: what the page's
    # DecompressionStream('deflate-raw') reads
    param([byte[]]$Bytes)
    $ms = [System.IO.MemoryStream]::new()
    $z = [System.IO.Compression.DeflateStream]::new($ms, [System.IO.Compression.CompressionLevel]::Optimal, $true)
    try { if ($Bytes.Length) { $z.Write($Bytes, 0, $Bytes.Length) } }
    finally { $z.Dispose() }
    return , $ms.ToArray()
}

function Expand-ChatqBytes {
    # Raw deflate opened, or $null: bytes that are not raw deflate, or that
    # would come to more than -MaxBytes - a few kilobytes can inflate to
    # gigabytes, so the output is counted as it comes
    param([byte[]]$Bytes, [int]$MaxBytes = 4MB)
    try {
        $in = [System.IO.MemoryStream]::new($Bytes)
        $z = [System.IO.Compression.DeflateStream]::new($in, [System.IO.Compression.CompressionMode]::Decompress)
        $out = [System.IO.MemoryStream]::new()
        $buf = New-Object byte[] 65536
        try {
            while ($true) {
                $n = $z.Read($buf, 0, $buf.Length)
                if ($n -le 0) { break }
                if ($out.Length + $n -gt $MaxBytes) { return $null }
                $out.Write($buf, 0, $n)
            }
        }
        finally { $z.Dispose() }
        return , $out.ToArray()
    }
    catch { return $null }
}

function Open-ChatqSealed {
    <#
    The checks every sealed message from the phone or for it is opened with,
    up to the MAC: the parts and -Prefix (else -NotText), the id -OnlyId
    when given, the encoding, the phone's key, then the MAC in constant time
    under -Label's keys for the id (Get-ChatqLabelKeys). Says how far it got
    on $R - Stage, Error, and the id as $R.<-IdField> - and decrypts nothing.
    @{ Iv; Ct; Keys } once the MAC checks out, else $null.
    #>
    param($R, [string]$Message, [byte[]]$Master, [string]$Prefix, [string]$NotText, [string]$Label, [string]$IdField, [string]$OnlyId)
    $p = @(([string]$Message).Trim() -split '\.')
    if ($p.Count -ne 5 -or $p[0] -cne $Prefix -or $p[1] -cnotmatch '^[a-z2-7]{10}$') { $R.Error = $NotText; return $null }
    if ($OnlyId -and $p[1] -cne $OnlyId) { $R.Error = 'for another request'; return $null }
    $iv = ConvertFrom-ChatqB64Url $p[2]
    $ct = ConvertFrom-ChatqB64Url $p[3]
    $mac = ConvertFrom-ChatqB64Url $p[4]
    if ($null -eq $iv -or $iv.Length -ne 16 -or $null -eq $ct -or $ct.Length -eq 0 -or ($ct.Length % 16) -or $null -eq $mac -or $mac.Length -ne 32) { $R.Error = 'bad encoding'; return $null }
    if ($null -eq $Master -or $Master.Length -ne 32) { $R.Error = 'no phone paired'; return $null }
    $R.$IdField = $p[1]
    $R.Stage = 'mac'
    $ks = Get-ChatqLabelKeys $Master $Label $p[1]
    if (-not (Test-ChatqSameBytes (Get-ChatqHmac $ks.Mac ((New-Object System.Text.UTF8Encoding $false).GetBytes(($p[0..3] -join '.')))) $mac)) { $R.Error = 'the MAC does not match'; return $null }
    return [pscustomobject]@{ Iv = $iv; Ct = $ct; Keys = $ks }
}

function Protect-ChatqDownMessage {
    <#
    Seal a PC -> phone message: -Payload is the JSON, raw-deflated and then
    sealed under k_down of -Did. -Master is the phone's key D (or -Key, as
    base64url). -Iv and -Deflated fix what is otherwise random or made here -
    the test vector's bytes come from Node's zlib, and deflaters differ.
    #>
    param([byte[]]$Master, [string]$Key, [string]$Did, [string]$Payload, [byte[]]$Iv, [byte[]]$Deflated)
    $u = New-Object System.Text.UTF8Encoding $false
    if (-not $Master -and $Key) { $Master = ConvertFrom-ChatqB64Url $Key }
    if ($null -eq $Master -or $Master.Length -ne 32) { throw 'the phone''s key must be 32 bytes' }
    if ($Did -cnotmatch '^[a-z2-7]{10}$') { throw 'a message id is 10 of [a-z2-7]' }
    $ks = Get-ChatqLabelKeys $Master 'chatq-down:' $Did
    [byte[]]$z = if ($Deflated) { $Deflated } else { Compress-ChatqBytes ($u.GetBytes($Payload)) }
    return (Protect-ChatqSealed $ks 'chatq3d' $Did $z $Iv)
}

function Unprotect-ChatqDownMessage {
    <#
    Open a PC -> phone message as the page does, for the tests: the parts,
    the prefix and -Did, the MAC in constant time, then decrypt, inflate
    (-MaxBytes at most) and the JSON, whose v is 3 and ref its did. Returns
    @{ Ok; Stage; Error; Did; Payload; Json }, never a throw.
    #>
    param([string]$Message, [byte[]]$Master, [string]$Did, [int]$MaxBytes = 4MB)
    $r = [pscustomobject]@{ Ok = $false; Stage = 'format'; Error = $null; Did = $null; Payload = $null; Json = $null }
    $s = Open-ChatqSealed $r $Message $Master 'chatq3d' 'not a chatq down message' 'chatq-down:' 'Did' $Did
    if (-not $s) { return $r }
    $r.Stage = 'decrypt'
    $z = $null
    try { $z = Invoke-ChatqAes $s.Keys.Enc $s.Iv $s.Ct } catch { $r.Error = "could not be decrypted: $($_.Exception.Message)"; return $r }
    $r.Stage = 'inflate'
    $plain = Expand-ChatqBytes $z $MaxBytes
    if ($null -eq $plain) { $r.Error = 'not raw deflate, or over the size allowed'; return $r }
    $r.Stage = 'json'
    try {
        $r.Json = (New-Object System.Text.UTF8Encoding $false, $true).GetString($plain)
        $o = $r.Json | ConvertFrom-Json
    }
    catch { $r.Error = "could not be read: $($_.Exception.Message)"; return $r }
    if (-not $o -or [string]$o.v -ne '3' -or [string]$o.ref -cne $r.Did) { $r.Error = 'not a version 3 message for this id'; return $r }
    $r.Payload = $o
    $r.Ok = $true
    $r.Stage = 'ok'
    return $r
}

function Protect-ChatqComposeMessage {
    <#
    Seal a phone -> PC message that is about no alert ("chatq3c.") as the
    page does. The page is what sends them; this is for the tests. -Key is
    the phone's key D as base64url, -Cid the message's id, -Payload the JSON
    sealed exactly as given.
    #>
    param([string]$Key, [string]$Cid, [string]$Payload, [byte[]]$Iv)
    $u = New-Object System.Text.UTF8Encoding $false
    $master = ConvertFrom-ChatqB64Url $Key
    if ($null -eq $master -or $master.Length -ne 32) { throw 'the reply key must be 32 bytes, base64url' }
    if (-not $Cid) { $Cid = New-ChatqRandomName 10 }
    $ks = Get-ChatqLabelKeys $master 'chatq-phone:' $Cid
    return (Protect-ChatqSealed $ks 'chatq3c' $Cid ($u.GetBytes($Payload)) $Iv)
}

function Unprotect-ChatqComposeMessage {
    <#
    Open a phone -> PC message about no alert with the phone's key as it is
    now. The stages and the constant-time MAC of Unprotect-ChatqReplyMessage:
    nothing is decrypted before the MAC checks out. The payload's v must be
    3, or 1 for a push act (native/SPEC.md 2.13). Returns @{ Ok; Stage; Error; Cid; Payload }.
    #>
    param([string]$Message, [byte[]]$Master)
    $r = [pscustomobject]@{ Ok = $false; Stage = 'format'; Error = $null; Cid = $null; Payload = $null }
    $s = Open-ChatqSealed $r $Message $Master 'chatq3c' 'not a chatq message from the phone' 'chatq-phone:' 'Cid'
    if (-not $s) { return $r }
    $r.Stage = 'decrypt'
    try {
        $pt = Invoke-ChatqAes $s.Keys.Enc $s.Iv $s.Ct
        $o = (New-Object System.Text.UTF8Encoding $false, $true).GetString($pt) | ConvertFrom-Json
    }
    catch { $r.Error = "could not be read: $($_.Exception.Message)"; return $r }
    if (-not $o -or -not $o.act -or -not ([string]$o.v -eq '3' -or ([string]$o.v -eq '1' -and [string]$o.act -eq 'push'))) { $r.Error = 'not a version 3 payload'; return $r }
    $r.Payload = $o
    $r.Ok = $true
    $r.Stage = 'ok'
    return $r
}

function Invoke-ChatqDownRequest {
    # One request to the down topic: $null when it went, else what went
    # wrong. $script:ChatqDownSeam (tests) gets it in place of the network.
    param([string]$Method, [string]$Url, $Headers, [string]$Body)
    if ($script:ChatqDownSeam) { return (& $script:ChatqDownSeam $Method $Url $Headers $Body) }   # tests
    try {
        Enable-ChatqTls12
        $hd = @{}
        foreach ($k in @($Headers.Keys)) { $hd[[string]$k] = [string]$Headers[$k] }
        $bytes = (New-Object System.Text.UTF8Encoding $false).GetBytes($Body)
        $null = Invoke-WebRequest -Uri $Url -Method $Method -Body $bytes -ContentType 'text/plain' -Headers $hd -TimeoutSec 8 -UseBasicParsing
        return $null
    }
    catch { return [string]$_.Exception.Message }
}

function Write-ChatqDownError {
    # a failed send, in replies.log: one line per 10 minutes, as a failed poll
    param([string]$Text)
    if ($script:ChatqDownErrAt -and ((Get-Date) - $script:ChatqDownErrAt).TotalMinutes -lt 10) { return }
    $script:ChatqDownErrAt = Get-Date
    Write-ChatqReplyLog "down: $Text"
}

function Select-ChatqPartsTail {
    <#
    The end of a turn in -Max characters: parts dropped from the front, the
    first one kept cut to what is left - never between the two halves of a
    surrogate pair. The conclusion is at the end, so that is what stays.
    @{ Parts; Cut }, Cut the characters left out.
    #>
    param([object[]]$Parts, [int]$Max)
    $total = 0
    foreach ($p in @($Parts)) { $total += ([string]$p.s).Length }
    if ($total -le $Max) { return [pscustomobject]@{ Parts = @($Parts); Cut = 0 } }
    $keep = [System.Collections.Generic.List[object]]::new()
    $room = [Math]::Max(0, $Max)
    for ($i = @($Parts).Count - 1; $i -ge 0 -and $room -gt 0; $i--) {
        $s = [string]$Parts[$i].s
        if ($s.Length -le $room) { $keep.Insert(0, $Parts[$i]); $room -= $s.Length; continue }
        $from = $s.Length - $room
        if ($from -lt $s.Length -and [char]::IsLowSurrogate($s[$from])) { $from++ }
        if ($from -lt $s.Length) { $keep.Insert(0, [ordered]@{ t = [string]$Parts[$i].t; s = $s.Substring($from) }) }
        $room = 0
    }
    $kept = 0
    foreach ($p in $keep) { $kept += ([string]$p.s).Length }
    return [pscustomobject]@{ Parts = $keep.ToArray(); Cut = $total - $kept }
}

function Send-ChatqDown {
    <#
    One message to the down topic: -Body (an ordered hashtable, v first) as
    JSON, sealed for -Did (Protect-ChatqDownMessage). Up to 3,900 sealed
    characters it goes inline - a POST, text/plain - kept by ntfy.sh 12
    hours. Longer, as one attachment - a PUT with X-Filename - kept 3 hours
    and 2 MB at most for an address with no account: one message whatever
    its size, where chunks would spend the 250 a day the alerts share. Over
    that, or a server that refuses the PUT (a self-hosted ntfy without
    attachments answers 400 or 413), a whole answer's parts are cut from the
    front until it fits inline, and its cut says how much. Every one carries
    X-Title <did>, so the page asks for exactly its own; X-Firebase no, so
    ntfy.sh hands nothing to Google; priority 1. One try, 8 s: it goes ahead
    of the push, which must not wait on it.

    With a relay the phone looks at (-Rc.Keep) the whole sealed text, however long, is first
    POSTed to <relay>/<topic>/keep?title=<did>. Kept there, that is all:
    nothing goes to ntfy.sh and nothing is counted. Not kept, for any reason
    (a relay with no store answers 404): -NoFallback stops there; else -Count
    (full or other) is taken from the day's count, and it goes to ntfy.sh as
    above, or not at all with the count used (Spent). Both switches mean
    nothing without a relay, where the caller has counted already.

    Returns @{ Ok; Error; Bytes; Attached; Cut; Kept; Spent }, never a throw;
    failures go to replies.log.
    #>
    param($Rc, [string]$Did, $Body, [string]$Count, [switch]$NoFallback)
    $out = [pscustomobject]@{ Ok = $false; Error = $null; Bytes = 0; Attached = $false; Cut = 0; Kept = $false; Spent = $false }
    try {
        $topic = Get-ChatqDownTopic $Rc.Master
        if (-not $topic) { $out.Error = 'no phone paired'; return $out }
        $url = "$($Rc.Server)/$topic"
        $seal = { param($b) Protect-ChatqDownMessage -Master $Rc.Master -Did $Did -Payload ($b | ConvertTo-Json -Compress -Depth 8) }
        $said = $false
        if ($Rc.Keep) {
            # a board's "left" counts ntfy.sh's day, which a kept one does not
            # spend: it goes without, so the page warns of nothing. Only a
            # board that falls back on ntfy.sh carries it
            $keep = $Body
            if ($Body -is [System.Collections.IDictionary] -and $Body.Contains('left')) {
                $keep = [ordered]@{}
                foreach ($k in @($Body.Keys)) { if ($k -ne 'left') { $keep[$k] = $Body[$k] } }
            }
            $sealed = & $seal $keep
            $err = Invoke-ChatqDownRequest 'POST' "$($Rc.Keep)/$topic/keep?title=$Did" ([ordered]@{}) $sealed
            if (-not $err) { $out.Ok = $true; $out.Kept = $true; $out.Bytes = $sealed.Length; return $out }
            $at = $script:ChatqDownErrAt
            Write-ChatqDownError "the relay did not keep $Did - $err"
            # that line took the 10 minutes' one: ntfy.sh refusing too still says so
            $said = $script:ChatqDownErrAt -ne $at
            if ($NoFallback) { $out.Error = $err; return $out }
            # counted here, in a lock block of its own, never around a send
            if ($Count -and -not (Add-ChatqDownCount $Rc $Count)) { $out.Spent = $true; $out.Error = 'the day''s budget is used'; return $out }
        }
        $sealed = & $seal $Body
        $h = [ordered]@{ 'X-Title' = $Did; 'X-Firebase' = 'no'; 'X-Cache' = 'yes'; 'X-Priority' = '1' }
        if ($sealed.Length -gt $script:ChatqDownInline -and $sealed.Length -le $script:ChatqDownAttachMax) {
            $ph = [ordered]@{}
            foreach ($k in $h.Keys) { $ph[$k] = $h[$k] }
            $ph['X-Filename'] = "$Did.txt"
            $ph['X-Message'] = 'chatq'
            $err = Invoke-ChatqDownRequest 'PUT' $url $ph $sealed
            if (-not $err) { $out.Ok = $true; $out.Attached = $true; $out.Bytes = $sealed.Length; return $out }
            Write-ChatqDownError "an attachment for $Did was refused ($err) - cut to go inline"
        }
        if ($sealed.Length -gt $script:ChatqDownInline -and $Body -is [System.Collections.IDictionary] -and -not $Body.Contains('parts')) {
            # A board or a list too long to go inline, and no attachment: the
            # rows that matter least go first - recent chats, the chats of a
            # list, folders, then the queue's tail - half of what is left of
            # one each time, and "more" says how many went.
            foreach ($key in 'recent', 'chats', 'folders', 'queue', 'cut', 'open') {
                while ($sealed.Length -gt $script:ChatqDownInline -and $Body.Contains($key) -and @($Body[$key]).Count) {
                    $rows = @($Body[$key])
                    $keep = [int][Math]::Floor($rows.Count / 2)
                    $Body[$key] = @($(if ($keep) { $rows[0..($keep - 1)] }))
                    $Body['more'] = [int]$Body['more'] + ($rows.Count - $keep)
                    $sealed = & $seal $Body
                }
            }
        }
        if ($sealed.Length -gt $script:ChatqDownInline) {
            # only a whole answer can be cut: its parts, from the front
            $parts = if ($Body -is [System.Collections.IDictionary] -and $Body.Contains('parts')) { @($Body['parts']) } else { @() }
            if (-not $parts.Count) { $out.Error = "$($sealed.Length) characters sealed, too long to go inline"; Write-ChatqDownError $out.Error; return $out }
            $total = 0
            foreach ($p in $parts) { $total += ([string]$p.s).Length }
            $cut0 = [int]$Body['cut']
            $max = $total
            while ($sealed.Length -gt $script:ChatqDownInline -and $max -gt 0) {
                $max = [int]($max * 0.75)
                $sel = Select-ChatqPartsTail $parts $max
                $Body['parts'] = @($sel.Parts)
                $Body['cut'] = $cut0 + $sel.Cut
                $out.Cut = $sel.Cut
                $sealed = & $seal $Body
            }
        }
        $err = Invoke-ChatqDownRequest 'POST' $url $h $sealed
        if ($err) {
            $out.Error = $err
            if ($said) { $script:ChatqDownErrAt = $null }
            Write-ChatqDownError "$Did not sent - $err"
            return $out
        }
        $out.Ok = $true
        $out.Bytes = $sealed.Length
        return $out
    }
    catch {
        $out.Error = $_.Exception.Message
        Write-ChatqDownError "$Did not sent - $($out.Error)"
        return $out
    }
}

function Add-ChatqDownSpent {
    # One down message on the day's count in replies.json's state $St, inside
    # a Use-ChatqReplyState block: a whole answer (-Kind full) while the day
    # has fewer than -Cap, anything else while all of them come to fewer than
    # -Cap + 50. The day is -Now's local date. $true when this one may go.
    param($St, [string]$Kind, [int]$Cap, [datetime]$Now)
    $day = $Now.ToString('yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture)
    if (-not $St.down -or [string]$St.down.day -ne $day) { $St.down = @{ day = $day; full = 0; other = 0 } }
    $f = [int]$St.down.full
    $o = [int]$St.down.other
    if ($Kind -eq 'full') {
        if ($f -ge $Cap) { return $false }
        $St.down.full = $f + 1
    }
    else {
        if ($f + $o -ge $Cap + 50) { return $false }
        $St.down.other = $o + 1
    }
    return $true
}

function Add-ChatqDownCount {
    <#
    The day's down messages, counted before one is sent - in a lock block of
    its own, never around the send. ntfy.sh gives an address with no account
    250 messages a day, and alerts through ntfy spend the same ones: whole
    answers stop at reply.downPerDay (150), and lists, boards and acks at 50
    more, which leaves the rest to the alerts. The day is the local date.
    $true when this one may go; $false too when replies.json cannot be saved.
    #>
    param($Rc, [ValidateSet('full', 'other')][string]$Kind)
    $downCap = if ($Rc -and [int]$Rc.DownPerDay -gt 0) { [int]$Rc.DownPerDay } else { 150 }
    $downKind = $Kind
    try {
        return [bool](Use-ChatqReplyState { param($st) Add-ChatqDownSpent $st $downKind $downCap (Get-Date) } $Rc.Hours)
    }
    catch { return $false }
}

function Get-ChatqDownLeft {
    # how many lists, boards and acks today still has, for the board's
    # "few refreshes left today"
    param($Rc, $State)
    $cap = if ($Rc -and [int]$Rc.DownPerDay -gt 0) { [int]$Rc.DownPerDay } else { 150 }
    $day = (Get-Date).ToString('yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture)
    $d = if ($State) { $State.down } else { $null }
    if (-not $d -or [string]$d.day -ne $day) { return $cap + 50 }
    return [Math]::Max(0, $cap + 50 - [int]$d.full - [int]$d.other)
}

function Test-ChatqRealPrompt {
    # A transcript line that is something typed: a user record, not a side
    # chat's, not Claude Code's own (isMeta), whose content is text - a
    # string, or blocks with text in them and no tool result
    param([string]$Line)
    if ($Line.IndexOf('"type":"user"', [StringComparison]::Ordinal) -lt 0) { return $false }
    if ($Line.IndexOf('"type":"tool_result"', [StringComparison]::Ordinal) -ge 0) { return $false }
    $o = try { $Line | ConvertFrom-Json } catch { $null }
    if (-not $o -or [string]$o.type -ne 'user' -or $o.isSidechain -eq $true -or $o.isMeta -eq $true -or -not $o.message) { return $false }
    $c = $o.message.content
    if ($c -is [string]) { return [bool]$c.Trim() }
    $blocks = @($c)
    if (@($blocks | Where-Object { $_ -and $_.type -eq 'tool_result' }).Count) { return $false }
    return [bool]@($blocks | Where-Object { $_ -and $_.type -eq 'text' -and $_.text }).Count
}

function Get-ChatqToolLine {
    # a tool call in a few words, as chatqlog shows it: its name and the
    # first line of what it ran, the file or the pattern
    param($Block)
    $in = $Block.input
    $arg = if ($in -and $in.command) { $in.command } elseif ($in -and $in.file_path) { $in.file_path } elseif ($in -and $in.pattern) { $in.pattern } else { '' }
    return ("$($Block.name) $(([string]$arg -split "`n")[0])").Trim()
}

function Read-ChatqBytesAt {
    # -Count bytes of an open file from -At, as bytes: fewer where the file
    # ends first. Read until it has them all - one Read may hand back less
    param($Stream, [int64]$At, [int]$Count)
    $buf = [byte[]]::new($Count)
    $null = $Stream.Seek($At, [System.IO.SeekOrigin]::Begin)
    $n = 0
    while ($n -lt $Count) {
        $got = $Stream.Read($buf, $n, $Count - $n)
        if ($got -le 0) { break }
        $n += $got
    }
    if ($n -lt $Count) {
        $short = [byte[]]::new($n)
        [Array]::Copy($buf, $short, $n)
        return , $short
    }
    return , $buf
}

function Get-ChatqLineIndex {
    <#
    Where the whole lines of a byte buffer are, found on the raw bytes: @{ S;
    E }, the buffer position of each line's first byte and of the byte past
    its last, the \n not in it. Offsets never come from a decoded string - a
    cut first character, a BOM or U+FFFD changes its length, not the file's.
    -DropFirst: the buffer was read from past the file's start, so its first
    piece is part of a line and is left out. -KeepTail: a last piece with no
    \n after it counts as a line (the buffer ends where the file does).
    #>
    param([byte[]]$Buf, [switch]$DropFirst, [switch]$KeepTail)
    $s = [System.Collections.Generic.List[int]]::new()
    $e = [System.Collections.Generic.List[int]]::new()
    $pos = 0
    $first = $true
    while ($pos -lt $Buf.Length) {
        $skip = $first -and $DropFirst
        $nl = [Array]::IndexOf($Buf, [byte]10, $pos)
        if ($nl -lt 0) {
            if ($KeepTail -and -not $skip) { $s.Add($pos); $e.Add($Buf.Length) }
            break
        }
        if (-not $skip) { $s.Add($pos); $e.Add($nl) }
        $first = $false
        $pos = $nl + 1
    }
    return [pscustomobject]@{ S = $s; E = $e }
}

function Get-ChatqLineText {
    # line $I of a Get-ChatqLineIndex, decoded on its own
    param([byte[]]$Buf, $Ix, [int]$I)
    return [System.Text.Encoding]::UTF8.GetString($Buf, $Ix.S[$I], $Ix.E[$I] - $Ix.S[$I])
}

function Get-ChatqAssistantParts {
    # what an assistant record says, in order: its text (a note when Claude
    # Code wrote it itself, <synthetic> - a limit, a 529) and a line for each
    # tool it called. $O is the parsed record.
    param($O)
    $out = [System.Collections.Generic.List[object]]::new()
    $synthetic = [string]$O.message.model -eq '<synthetic>'
    foreach ($b in @($O.message.content)) {
        if (-not $b) { continue }
        if ($b.type -eq 'text' -and ([string]$b.text).Trim()) {
            $out.Add([ordered]@{ t = $(if ($synthetic) { 'note' } else { 'text' }); s = [string]$b.text })
        }
        elseif ($b.type -eq 'tool_use') { $out.Add([ordered]@{ t = 'tool'; s = (Get-ChatqToolLine $b) }) }
    }
    return $out.ToArray()
}

function Get-ChatqAskAnswerText {
    <#
    What the user answered Claude's AskUserQuestion, from the transcript line
    that holds the answer (a user record whose tool_result block carries a
    toolUseResult with answers): the answers only, one a line, in the order
    of the questions (the answers' own order when the record names none), no
    question, header or note. An answer is the option picked, the options
    joined with ", " for a multi-select, or the text typed under Other,
    which is often a real prompt. $null for any other line, a side chat's,
    a refused or errored call, or one with no answer in it. The line is
    looked at only when it has "toolUseResult" and "answers" in it.
    #>
    param([string]$Text)
    foreach ($k in '"type":"user"', '"toolUseResult"', '"answers"') {
        if ($Text.IndexOf($k, [StringComparison]::Ordinal) -lt 0) { return $null }
    }
    $o = try { ConvertFrom-ChatqAskJson $Text } catch { $null }
    if (-not $o -or [string]$o.type -ne 'user' -or $o.isSidechain -eq $true -or -not $o.message) { return $null }
    if ($o.message.content -is [string]) { return $null }
    $res = @(@($o.message.content) | Where-Object { $_ -and $_.type -eq 'tool_result' })
    if (-not $res.Count -or @($res | Where-Object { $_.is_error -eq $true }).Count) { return $null }
    $tr = Get-ChatField $o 'toolUseResult'
    $a = Get-ChatField $tr 'answers'
    if (-not $a -or $a -is [string]) { return $null }
    $given = [ordered]@{}
    foreach ($p in $a.PSObject.Properties) { $given[[string]$p.Name] = ([string]$p.Value).Trim() }
    $lines = [System.Collections.Generic.List[string]]::new()
    foreach ($q in @(Get-ChatField $tr 'questions')) {
        $name = [string](Get-ChatField $q 'question')
        if ($name -and $given.Contains($name) -and $given[$name]) { $lines.Add($given[$name]); $given.Remove($name) }
    }
    foreach ($v in $given.Values) { if ($v) { $lines.Add($v) } }
    if (-not $lines.Count) { return $null }
    return ($lines -join "`n")
}

function Get-ChatqTalkLine {
    <#
    What one transcript line of any provider says on the phone - the one
    reader the last turn and the earlier pages share, a small parser per
    provider over the same offsets, windows and tail. -Provider in any case.
    @{ Prompt; Parts; At }: Prompt is whether the line is something the user
    typed; Parts what it shows, @{ t = you|text|tool|note|cmp; s } in order
    (a typed prompt is its you part); At when it was written, or $null. An
    unknown provider, and every line that is not talk, shows nothing.
    claude: Test-ChatqRealPrompt and Get-ChatqEarlierLineParts as they are
    (At is not read - Get-ChatqTurnText keeps its own Claude reading).
    codex: a rollout's response_item - a typed prompt (Read-CodexPrompt: the
    harness's own user messages are none), the assistant's output_text joined
    by a blank line, a tool call as "<name> <first line of what it ran>"
    (custom_tool_call input; function_call arguments' command or cmd;
    local_shell_call action.command; web_search_call, its query). All else -
    developer messages, reasoning, outputs, event_msg - shows nothing.
    antigravity: a transcript step - USER_INPUT a typed prompt
    (Read-AgyPrompt), PLANNER_RESPONSE its content as text and a tool line for
    each tool call, the first argument's value decoded when it is a JSON
    string; thinking, SYSTEM_MESSAGE and GENERIC (results) show nothing.
    copilotcli: a line of events.jsonl - user.message a typed prompt
    (Read-CopilotCliPrompt), assistant.message its content as text,
    tool.execution_start "<name> <first line of its command, else path>".
    #>
    param([string]$Provider, [string]$Text)
    $none = [pscustomobject]@{ Prompt = $false; Parts = @(); At = $null }
    $cmd = {
        # a tool call in a few words: its name and the first line of what it ran
        param($Name, $Arg)
        $a = if ($Arg -is [array]) { $Arg -join ' ' } else { [string]$Arg }
        return ("$Name $(($a -split "`n")[0])").Trim()
    }
    switch ($Provider) {
        'claude' {
            return [pscustomobject]@{ Prompt = (Test-ChatqRealPrompt $Text); Parts = @(Get-ChatqEarlierLineParts $Text); At = $null }
        }
        'codex' {
            if ($Text.IndexOf('"response_item"', [StringComparison]::Ordinal) -lt 0) { return $none }
            $o = try { $Text | ConvertFrom-Json } catch { $null }
            if (-not $o -or [string](Get-ChatField $o 'type') -ne 'response_item') { return $none }
            $p = Get-ChatField $o 'payload'
            $at = ConvertTo-ChatqDate (Get-ChatField $o 'timestamp')
            $parts = [System.Collections.Generic.List[object]]::new()
            switch ([string](Get-ChatField $p 'type')) {
                'message' {
                    $role = [string](Get-ChatField $p 'role')
                    if ($role -eq 'user') {
                        $you = Read-CodexPrompt $Text
                        if ($you) { return [pscustomobject]@{ Prompt = $true; Parts = @([ordered]@{ t = 'you'; s = [string]$you }); At = $at } }
                    }
                    elseif ($role -eq 'assistant') {
                        $say = @(@(Get-ChatField $p 'content') | Where-Object { $_ -and [string](Get-ChatField $_ 'type') -eq 'output_text' -and ([string](Get-ChatField $_ 'text')).Trim() } | ForEach-Object { [string](Get-ChatField $_ 'text') })
                        if ($say.Count) { $parts.Add([ordered]@{ t = 'text'; s = ($say -join "`n`n") }) }
                    }
                }
                'custom_tool_call' { $parts.Add([ordered]@{ t = 'tool'; s = (& $cmd (Get-ChatField $p 'name') (Get-ChatField $p 'input')) }) }
                'function_call' {
                    $a = try { [string](Get-ChatField $p 'arguments') | ConvertFrom-Json } catch { $null }
                    $run = Get-ChatField $a 'command'
                    if (-not $run) { $run = Get-ChatField $a 'cmd' }
                    $parts.Add([ordered]@{ t = 'tool'; s = (& $cmd (Get-ChatField $p 'name') $run) })
                }
                'local_shell_call' { $parts.Add([ordered]@{ t = 'tool'; s = (& $cmd 'local_shell' (Get-ChatField (Get-ChatField $p 'action') 'command')) }) }
                'web_search_call' { $parts.Add([ordered]@{ t = 'tool'; s = (& $cmd 'web_search' (Get-ChatField (Get-ChatField $p 'action') 'query')) }) }
            }
            return [pscustomobject]@{ Prompt = $false; Parts = $parts.ToArray(); At = $at }
        }
        'antigravity' {
            if ($Text.IndexOf('"USER_INPUT"', [StringComparison]::Ordinal) -ge 0) {
                $you = Read-AgyPrompt $Text
                if ($you) { return [pscustomobject]@{ Prompt = $true; Parts = @([ordered]@{ t = 'you'; s = [string]$you }); At = $null } }
                return $none
            }
            if ($Text.IndexOf('"PLANNER_RESPONSE"', [StringComparison]::Ordinal) -lt 0) { return $none }
            $o = try { $Text | ConvertFrom-Json } catch { $null }
            if (-not $o -or [string](Get-ChatField $o 'type') -ne 'PLANNER_RESPONSE') { return $none }
            $parts = [System.Collections.Generic.List[object]]::new()
            $say = Get-ChatField $o 'content'
            if ($say -is [string] -and $say.Trim()) { $parts.Add([ordered]@{ t = 'text'; s = $say }) }
            foreach ($c in @(Get-ChatField $o 'tool_calls')) {
                if (-not $c) { continue }
                $arg = $null
                $given = Get-ChatField $c 'args'
                $first = if ($given) { @($given.PSObject.Properties) | Select-Object -First 1 }
                if ($first) {
                    $arg = $first.Value
                    if ($arg -is [string]) { $d = try { $arg | ConvertFrom-Json } catch { $null }; if ($d -is [string]) { $arg = $d } }
                    elseif ($null -ne $arg) { $arg = ConvertTo-Json $arg -Compress -Depth 5 }
                }
                $parts.Add([ordered]@{ t = 'tool'; s = (& $cmd (Get-ChatField $c 'name') $arg) })
            }
            return [pscustomobject]@{ Prompt = $false; Parts = $parts.ToArray(); At = (ConvertTo-ChatqDate (Get-ChatField $o 'created_at')) }
        }
        'copilotcli' {
            if ($Text -notmatch '"(user\.message|assistant\.message|tool\.execution_start)"') { return $none }
            $o = try { $Text | ConvertFrom-Json } catch { $null }
            if (-not $o) { return $none }
            $data = Get-ChatField $o 'data'
            $at = ConvertTo-ChatqDate (Get-ChatField $o 'timestamp')
            $parts = [System.Collections.Generic.List[object]]::new()
            switch ([string](Get-ChatField $o 'type')) {
                'user.message' {
                    $you = Read-CopilotCliPrompt $Text
                    if ($you) { return [pscustomobject]@{ Prompt = $true; Parts = @([ordered]@{ t = 'you'; s = [string]$you }); At = $at } }
                }
                'assistant.message' {
                    $say = Get-ChatField $data 'content'
                    if ($say -is [string] -and $say.Trim()) { $parts.Add([ordered]@{ t = 'text'; s = $say.Trim() }) }
                }
                'tool.execution_start' {
                    $a = Get-ChatField $data 'arguments'
                    $run = Get-ChatField $a 'command'
                    if ($null -eq $run) { $run = Get-ChatField $a 'path' }
                    $parts.Add([ordered]@{ t = 'tool'; s = (& $cmd (Get-ChatField $data 'toolName') $run) })
                }
            }
            return [pscustomobject]@{ Prompt = $false; Parts = $parts.ToArray(); At = $at }
        }
    }
    return $none
}

# Deferred: DEFERRED.md "Earlier talk: the risks it accepts"
function Get-ChatqTurnText {
    <#
    The last turn of a transcript, for the phone: everything after the
    last real prompt (Test-ChatqRealPrompt) - Claude's text, one line per
    tool it used, and Claude Code's own <synthetic> records (a limit, a 529)
    as a note - in order. The tail is read, 4 MB and then 16 MB when the
    prompt is further back; a turn longer than that is the part that fits.
    Over -Max characters the front goes (Select-ChatqPartsTail). Returns
    @{ Parts; Cut; At } - parts @{ t = text|tool|note; s } - or $null.
    -SkipSummary: a compaction's summary (isCompactSummary) is no prompt, so
    after an auto-compaction in the middle of a turn the turn still starts at
    the prompt that was typed. -From: also @{ From }, the byte offset of the
    line the turn's earliest part came from - the prompt's line when nothing
    was cut, the first kept part's when the front was, the first whole line
    read when there was no prompt - where Get-ChatqEarlierText goes on. Both
    for the board's read; the alert's send leaves them off, and its result is
    what it always was.
    -End: read as if the file ended there - the transcript's length as an
    alert went (its entry's len) - so the alert page's first earlier page is
    the same however the chat went on after it. 0 is the file as it is;
    past the file's length is $null (it was rewritten).
    -Provider: whose transcript it is, any case (claude by default, as it was).
    Codex and Antigravity are read with Get-ChatqTalkLine - the prompt is its
    Prompt, the parts after it its Parts, At the last line that showed
    something - the rest (bytes, tail, -Max, -From, -End) is this one's;
    -SkipSummary does nothing for them. An unknown provider shows no parts.
    #>
    param([string]$Path, [int]$Max = 30000, [switch]$From, [switch]$SkipSummary, [int64]$End = 0, [string]$Provider = 'claude')
    $claude = $Provider -eq 'claude'
    if (-not $Path -or -not (Test-Path -LiteralPath $Path)) { return $null }
    try { $fs = Open-ChatRead $Path } catch { return $null }
    try {
        # the length once, from the handle the bytes are read through
        $len = $fs.Length
        if ($End -gt 0) {
            if ($End -gt $len) { return $null }
            $len = $End
        }
        if ($len -le 0) { return $null }
        foreach ($size in 4MB, 16MB) {
            $start = [Math]::Max([int64]0, $len - $size)
            $buf = Read-ChatqBytesAt $fs $start ([int]($len - $start))
            # the first line of a tail is cut in two
            $ix = Get-ChatqLineIndex $buf -DropFirst:($start -gt 0) -KeepTail
            $n = $ix.S.Count
            $prompt = -1
            for ($i = $n - 1; $i -ge 0; $i--) {
                $l = Get-ChatqLineText $buf $ix $i
                if ($claude) {
                    if ($SkipSummary -and $l.IndexOf('"isCompactSummary":true', [StringComparison]::Ordinal) -ge 0) { continue }
                    if (Test-ChatqRealPrompt $l) { $prompt = $i; break }
                }
                elseif ((Get-ChatqTalkLine $Provider $l).Prompt) { $prompt = $i; break }
            }
            if ($prompt -lt 0 -and $start -gt 0) { continue }
            $parts = [System.Collections.Generic.List[object]]::new()
            $partAt = [System.Collections.Generic.List[int64]]::new()
            $at = $null
            for ($i = $prompt + 1; $i -lt $n; $i++) {
                $l = Get-ChatqLineText $buf $ix $i
                if (-not $claude) {
                    $tl = Get-ChatqTalkLine $Provider $l
                    foreach ($p in @($tl.Parts)) { $parts.Add($p); $partAt.Add($start + $ix.S[$i]) }
                    if (@($tl.Parts).Count -and $tl.At) { $at = $tl.At }
                    continue
                }
                if ($l.IndexOf('"type":"assistant"', [StringComparison]::Ordinal) -lt 0) {
                    # what the user answered Claude's question is a part of the talk, in its place
                    $ans = Get-ChatqAskAnswerText $l
                    if ($null -ne $ans) { $parts.Add([ordered]@{ t = 'you'; s = $ans }); $partAt.Add($start + $ix.S[$i]) }
                    continue
                }
                $o = try { $l | ConvertFrom-Json } catch { $null }
                if (-not $o -or [string]$o.type -ne 'assistant' -or $o.isSidechain -eq $true -or -not $o.message) { continue }
                if ($o.timestamp) { $at = $o.timestamp }
                foreach ($p in @(Get-ChatqAssistantParts $o)) { $parts.Add($p); $partAt.Add($start + $ix.S[$i]) }
            }
            $sel = Select-ChatqPartsTail $parts.ToArray() $Max
            $res = [ordered]@{ Parts = @($sel.Parts); Cut = $sel.Cut; At = (ConvertTo-ChatqDate $at) }
            if ($From) {
                $res['From'] = [int64]$(
                    if ($sel.Cut -gt 0) { $partAt[$parts.Count - @($sel.Parts).Count] }
                    elseif ($prompt -ge 0) { $start + $ix.S[$prompt] }
                    elseif ($n -gt 0) { $start + $ix.S[0] }
                    else { $start })
            }
            return [pscustomobject]$res
        }
        return $null
    }
    finally { $fs.Dispose() }
}

function Get-ChatqEarlierLineParts {
    <#
    What one transcript line shows on the phone as earlier talk, as parts
    @{ t; s } in order - none for most lines: a compact_boundary system record
    (not a side chat's) is a cmp, its content as written and the time it was
    made; a prompt that was typed is a you (a slash command by its name, text
    that is no tag Claude Code wrote - local command output is one); Claude's
    text, tools and notes as in Get-ChatqTurnText. A compaction's own summary
    is never a you.
    #>
    param([string]$Text)
    if ($Text.IndexOf('"subtype":"compact_boundary"', [StringComparison]::Ordinal) -ge 0) {
        $o = try { $Text | ConvertFrom-Json } catch { $null }
        if ($o -and [string]$o.type -eq 'system' -and [string]$o.subtype -eq 'compact_boundary' -and $o.isSidechain -ne $true -and $o.content -is [string]) {
            $when = ConvertTo-ChatqDate $o.timestamp
            $s = [string]$o.content
            if ($when) { $s += " $([char]0xB7) " + $when.ToString('HH:mm', [System.Globalization.CultureInfo]::InvariantCulture) }
            return [ordered]@{ t = 'cmp'; s = $s }
        }
        return @()
    }
    if ($Text.IndexOf('"type":"user"', [StringComparison]::Ordinal) -ge 0) {
        if ($Text.IndexOf('"isCompactSummary":true', [StringComparison]::Ordinal) -ge 0) { return @() }
        $ans = Get-ChatqAskAnswerText $Text
        if ($null -ne $ans) { return [ordered]@{ t = 'you'; s = $ans } }
        if (-not (Test-ChatqRealPrompt $Text)) { return @() }
        $slash = Read-ClaudeSlashCommand $Text
        if ($slash) { return [ordered]@{ t = 'you'; s = $slash } }
        $o = try { $Text | ConvertFrom-Json } catch { $null }
        if (-not $o) { return @() }
        $c = $o.message.content
        $say = if ($c -is [string]) { $c.Trim() }
        else { (@(@($c) | Where-Object { $_ -and $_.type -eq 'text' -and ([string]$_.text).Trim() -and -not ([string]$_.text).TrimStart().StartsWith('<', [StringComparison]::Ordinal) } | ForEach-Object { ([string]$_.text).Trim() }) -join "`n`n") }
        if (-not $say -or $say.StartsWith('<', [StringComparison]::Ordinal)) { return @() }
        return [ordered]@{ t = 'you'; s = $say }
    }
    if ($Text.IndexOf('"type":"assistant"', [StringComparison]::Ordinal) -ge 0) {
        $o = try { $Text | ConvertFrom-Json } catch { $null }
        if (-not $o -or [string]$o.type -ne 'assistant' -or $o.isSidechain -eq $true -or -not $o.message) { return @() }
        return (Get-ChatqAssistantParts $o)
    }
    return @()
}

function Get-ChatqEarlierText {
    <#
    The talk before a line start, for the phone's "earlier messages": whole
    lines back from -Before (a line start, so the byte before it is \n) until
    their text reaches -Max characters, or the window's lines are used up -
    8 MB of transcript, grown x4 up to -Cap while it holds no whole line.
    A line longer than that is skipped unread, its place found by walking the
    bytes back to the \n before it, and said in a note part. Returns @{ Parts;
    Cut; From; Top }: parts @{ t = you|text|tool|note|cmp; s } oldest first,
    From the line start of the earliest line looked at (Before for the next
    page), Top when that is the file's start. $null when there is no file,
    Before is not a line start inside it, or it cannot be read. The edge
    always moves back, so a page that shows nothing is not a loop.
    -Provider: whose transcript it is, any case; what a line shows is
    Get-ChatqTalkLine's (claude: Get-ChatqEarlierLineParts, as it was).
    #>
    param([string]$Path, [int64]$Before, [int]$Max = 30000, [int64]$Window = 8MB, [int64]$Cap = 16MB, [string]$Provider = 'claude')
    if (-not $Path -or -not (Test-Path -LiteralPath $Path) -or $Before -lt 1) { return $null }
    try { $fs = Open-ChatRead $Path } catch { return $null }
    try {
        if ($Before -gt $fs.Length) { return $null }
        $last = Read-ChatqBytesAt $fs ($Before - 1) 1
        if ($last.Length -ne 1 -or $last[0] -ne 10) { return $null }
        $size = [Math]::Max([int64]1, $Window)
        $Cap = [Math]::Max($Cap, $size)
        while ($true) {
            $start = [Math]::Max([int64]0, $Before - $size)
            $buf = Read-ChatqBytesAt $fs $start ([int]($Before - $start))
            $ix = Get-ChatqLineIndex $buf -DropFirst:($start -gt 0)
            if ($ix.S.Count -or $start -eq 0) { break }
            if ($size -ge $Cap) {
                # one line longer than the cap: past it, unread
                $at = $start
                $found = -1
                while ($at -gt 0 -and $found -lt 0) {
                    $n = [int][Math]::Min([int64]1MB, $at)
                    $at -= $n
                    $chunk = Read-ChatqBytesAt $fs $at $n
                    $k = [Array]::LastIndexOf($chunk, [byte]10)
                    if ($k -ge 0) { $found = $at + $k }
                }
                $edge = $found + 1
                return [pscustomobject]@{ Parts = @([ordered]@{ t = 'note'; s = 'a line too long to read was left out' }); Cut = 0; From = [int64]$edge; Top = ($edge -eq 0) }
            }
            $size = [Math]::Min($size * 4, $Cap)
        }
        $groups = [System.Collections.Generic.List[object]]::new()
        $total = 0
        $edge = $Before
        for ($i = $ix.S.Count - 1; $i -ge 0; $i--) {
            $edge = $start + $ix.S[$i]
            $lp = @((Get-ChatqTalkLine $Provider (Get-ChatqLineText $buf $ix $i)).Parts)
            if ($lp.Count) {
                $groups.Add($lp)
                foreach ($p in $lp) { $total += ([string]$p.s).Length }
            }
            if ($total -ge $Max) { break }
        }
        $parts = [System.Collections.Generic.List[object]]::new()
        for ($g = $groups.Count - 1; $g -ge 0; $g--) { foreach ($p in $groups[$g]) { $parts.Add($p) } }
        $sel = Select-ChatqPartsTail $parts.ToArray() $Max
        return [pscustomobject]@{ Parts = @($sel.Parts); Cut = $sel.Cut; From = [int64]$edge; Top = ($edge -eq 0) }
    }
    finally { $fs.Dispose() }
}

function Get-ChatqJobTurnText {
    <#
    The last turn of a job chatq ran, from its own log: the entries after the
    log's last init - one run - its text and tool lines, Claude, Codex and
    Antigravity alike (Get-ChatqLogEntries reads all three). The whole log, so the run's
    start is found however long it ran: the reader keeps only the lines it
    turns into entries, and a 10 MB run began before its log's last 8 MB.
    A job with no log falls back on its transcript, whichever provider's. The shape of
    Get-ChatqTurnText, or $null.
    #>
    param($Job, [int]$Max = 30000)
    $log = Join-Path $script:ChatqLogDir "$($Job.id).jsonl"
    if (Test-Path -LiteralPath $log) {
        $e = @(Get-ChatqLogEntries $Job)
        $last = -1
        for ($i = 0; $i -lt $e.Count; $i++) { if ($e[$i].Type -eq 'init') { $last = $i } }
        $parts = [System.Collections.Generic.List[object]]::new()
        for ($i = $last + 1; $i -lt $e.Count; $i++) {
            if ($e[$i].Type -eq 'text' -and ([string]$e[$i].Text).Trim()) { $parts.Add([ordered]@{ t = 'text'; s = [string]$e[$i].Text }) }
            elseif ($e[$i].Type -eq 'tool') { $parts.Add([ordered]@{ t = 'tool'; s = [string]$e[$i].Text }) }
        }
        if ($parts.Count) {
            $sel = Select-ChatqPartsTail $parts.ToArray() $Max
            $when = ConvertTo-ChatqDate $Job.endedAt
            if (-not $when) { $when = try { [System.IO.File]::GetLastWriteTime($log) } catch { $null } }
            return [pscustomobject]@{ Parts = @($sel.Parts); Cut = $sel.Cut; At = $when }
        }
    }
    if ((Get-ChatField $Job 'provider') -and (Get-ChatField $Job 'path')) { return (Get-ChatqTurnText ([string]$Job.path) $Max -Provider ([string]$Job.provider)) }
    return $null
}

function Get-ChatqDownSent {
    # the whole answer already sent for an alert: @{ At; Attached }, or $null
    param([string]$Aid)
    try {
        $st = Get-ChatqReplyState
        $x = $st.downSent[$Aid]
        if (-not $x) { return $null }
        return [pscustomobject]@{ At = (ConvertTo-ChatqDate $x.at); Attached = [bool]$x.attached }
    }
    catch { return $null }
}

function Send-ChatqReplyText {
    <#
    The whole answer of an alert's chat, on the down topic for the page to
    show above its box: only with reply.full on, for done, needs input,
    failed and limited (a turn the usage limit ended), about a chat, when
    there is text, and while the day's whole answers are under
    reply.downPerDay - counted once per alert, before it goes. From the
    job's own log for a job chatq ran, else the transcript of a chat you
    run yourself. -Again: the phone asked (act read); within 3
    hours of the first send it is sent again only when that one went as an
    attachment, which ntfy.sh keeps 3 hours where it keeps an inline one 12 -
    or whenever there is a relay to keep it.
    A chat you run yourself that waits on a question (needs input): the
    question goes along as ask (Get-ChatqAskView) - with whole answers off
    too, alone then (parts empty, counted with the boards, not the whole
    answers). $true when the message went. Never throws.
    With a relay the count is Send-ChatqDown's, taken only on the way to
    ntfy.sh, and only what was asked for goes that way: without -Again an
    answer the relay will not keep is not sent at all - not counted, not in
    downSent, no f=1 in the link - and the page asks for it when opened.
    #>
    param($Rc, [string]$Aid, [string]$Event, $Job, [switch]$Again)
    $script:ChatqReplyTextWhy = $null
    try {
        if (-not ($Rc -and $Rc.Links)) { $script:ChatqReplyTextWhy = 'replies are off on the PC'; return $false }
        if ($Event -notin 'done', 'needs input', 'failed', 'limited') { $script:ChatqReplyTextWhy = "a $Event alert has no answer to send"; return $false }
        if (-not ($Job -and $Job.sessionId)) { $script:ChatqReplyTextWhy = 'that alert is not about a chat'; return $false }
        # a queued run cannot ask, so only a live alert's transcript is looked at
        $ask = if ($Event -eq 'needs input' -and -not $Job.id -and $Job.path) { Get-ChatqAskView ([string]$Job.sessionId) ([string]$Job.path) $Rc } else { $null }
        if (-not $Rc.Full -and -not $ask) { $script:ChatqReplyTextWhy = 'whole answers are off on the PC - chatnotify -FullText on'; return $false }
        $turn = if (-not $Rc.Full) { $null } elseif ($Job.id) { Get-ChatqJobTurnText $Job $Rc.FullMax } elseif ($Job.path) { Get-ChatqTurnText ([string]$Job.path) $Rc.FullMax -Provider $(if (Get-ChatField $Job 'provider') { [string](Get-ChatField $Job 'provider') } else { 'claude' }) } else { $null }
        $parts = if ($turn) { @($turn.Parts) } else { @() }
        if (-not $parts.Count -and -not $ask) { $script:ChatqReplyTextWhy = 'the chat has no answer to send'; return $false }
        $countAs = if ($parts.Count) { 'full' } else { 'other' }
        $before = Get-ChatqDownSent $Aid
        # with a relay it is sent again all the same: kept, it costs nothing, and
        # the refusal's ack would be all the relay answers with for this alert
        if ($Again -and -not $Rc.Keep -and $before -and $before.At -and ((Get-Date) - $before.At).TotalHours -lt 3 -and -not $before.Attached) {
            Write-ChatqReplyLog "read $Aid - the answer went inline at $($before.At.ToString('HH:mm')) and is still there - not sent again"
            $script:ChatqReplyTextWhy = "it went at $($before.At.ToString('HH:mm')) and ntfy.sh still has it - reload the page"
            return $false
        }
        $used = {
            Write-ChatqReplyLog "whole answer for $Aid not sent - the day's $($Rc.DownPerDay) are used (reply.downPerDay)"
            $script:ChatqReplyTextWhy = "today's $($Rc.DownPerDay) whole answers are used (ntfy.sh's free limit)"
        }
        if (-not $Rc.Keep -and -not $before -and -not (Add-ChatqDownCount $Rc $countAs)) { & $used; return $false }
        $at = if ($turn -and $turn.At) { $turn.At.ToUniversalTime().ToString('o') } else { $null }
        $body = [ordered]@{
            v = 3; kind = 'reply'; ref = $Aid; ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); event = $Event
            title = [string]$Job.title; at = $at; cut = $(if ($turn) { [int]$turn.Cut } else { 0 }); parts = @($parts)
        }
        if ($ask) { $body['ask'] = $ask }
        # with a relay every send that reaches ntfy.sh is counted, $before or
        # not: one the relay kept was never counted, and downSent does not say
        # which it was
        $r = Send-ChatqDown $Rc $Aid $body -Count $countAs -NoFallback:(-not $Again)
        if (-not $r.Ok) {
            if ($r.Spent) { & $used }
            else { $script:ChatqReplyTextWhy = if ($Rc.Keep -and -not $Again) { 'the relay did not take it' } else { 'ntfy.sh did not take it' } }
            return $false
        }
        # a kept one is noted as an attachment is, so a later read sends it
        # again within the 3 hours: that costs nothing
        $attached = [bool]($r.Attached -or $r.Kept)
        try { $null = Use-ChatqReplyState { param($st) $st.downSent[$Aid] = @{ at = (Get-ChatqStamp); attached = $attached } } $Rc.Hours } catch {}
        return $true
    }
    catch {
        Write-ChatqReplyLog "whole answer for ${Aid}: $($_.Exception.Message)"
        return $false
    }
}

function Update-ChatqReplyFull {
    <#
    Send-ChatqAlert's part, once an answerable alert is registered and before
    its push goes: the whole answer on the down topic (Send-ChatqReplyText),
    then the alert's link made again - f=1 when the whole answer went, so
    the page waits for it rather than offering to ask, and o= the alert's
    time, which tells the page how far back to look. (The spec named them
    r and w; the permission cards and the usage heads-ups of 0.9.0 took
    those letters for links of their own.) Never throws.
    #>
    param($Rc, $Reply, [string]$Event, $Job)
    try {
        if (-not ($Rc -and $Reply -and $Reply.Aid)) { return }
        $full = [bool](Send-ChatqReplyText $Rc $Reply.Aid $Event $Job)
        # made with what the first link carried too: a soon usage alert's
        # w=1 and a permission request's sealed card (New-ChatqReplyAlert)
        $Reply.Link = Get-ChatqReplyLink $Rc $Reply.Aid $Event $Job -Full:$full -At ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) `
            -UsageKind ([string](Get-ChatField $Reply 'UsageKind')) -Card ([string](Get-ChatField $Reply 'Card')) -Status ([string](Get-ChatField $Reply 'Status'))
    }
    catch {}
}

# Deferred: DEFERRED.md "The phone board answers in seconds, not at once"
function Get-ChatqReplyPollSeconds {
    <#
    How long between two looks at the reply topic. ntfy.sh lets an address
    burst 60 requests and then refills one per 5 s - one per 10 s by its
    FAQ, which is what this is built for: 15 s while an alert is out, 20 s
    when only listening all the time, and 6 s for the 2 minutes after the
    phone asked for something (hotUntil) - a board or a list is usually
    followed by a send. That runs over the refill and lives off the burst,
    the one place that does. -InRun: the poll from inside a run, 30 s, and
    10 s while hot.
    #>
    param([switch]$InRun)
    $hot = $false
    $open = $false
    try {
        $st = Read-ChatqJson $script:ChatqReplyPath
        if ($st) {
            $h = ConvertTo-ChatqDate (Get-ChatField $st 'hotUntil')
            $hot = [bool]($h -and $h -gt (Get-Date))
            $u = ConvertTo-ChatqDate (Get-ChatField $st 'openUntil')
            $open = [bool]($u -and $u -gt (Get-Date))
        }
    }
    catch {}
    if ($InRun) { if ($hot) { return 10 } else { return 30 } }
    if ($hot) { return 6 }
    if ($open) { return 15 }
    return 20
}

function Get-ChatqReplyListenText {
    # the watcher's log line as it starts to listen: until when, or all the time
    try {
        $st = Get-ChatqReplyState
        $u = ConvertTo-ChatqDate $st.openUntil
        if ($u -and $u -gt (Get-Date)) { return "until $($u.ToString('HH:mm'))" }
        if ($st.standing) { return 'all the time' }
    }
    catch {}
    return 'until'
}

# Deferred: DEFERRED.md "Listening all the time off Windows"
function Start-ChatqReplyStanding {
    <#
    reply.listen always: the watcher listens while a phone is paired, alert
    or not, so the phone's board and a new chat reach the PC from a bookmark.
    This marks replies.json standing - a no-op unless replies are on, a phone
    is paired and listen is always. Called by chatnotify -Listen always (and
    the setup window's Save), a shell's start and the Windows overlay's
    start; a stop (chatqrun -Stop) clears it until one of those runs again.
    Polling that was not going on starts a minute back, as a window that
    opens does. Cheap when standing already: one read. $true when standing.
    Never throws.
    #>
    param($Cfg)
    try {
        if (-not $Cfg) { $Cfg = Get-ChatqConfig }
        $rp = if ($Cfg.PSObject.Properties['reply']) { $Cfg.reply } else { $null }
        if (-not ($rp -and $rp.on -eq $true -and $rp.topic -and $rp.key -and [string](Get-ChatField $rp 'listen') -eq 'always')) { return $false }
        $now = Read-ChatqJson $script:ChatqReplyPath
        if ($now -and (Get-ChatField $now 'standing') -eq $true) { return $true }
        $null = Use-ChatqReplyState {
            param($st)
            $u = ConvertTo-ChatqDate $st.openUntil
            if (-not $st.standing -and -not ($u -and $u -gt (Get-Date))) {
                $st.since = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 60
                $st.lastId = $null
            }
            $st.standing = $true
        }
        return $true
    }
    catch { return $false }
}

function Stop-ChatqReplyStanding {
    # listening all the time ends: -Listen alerts; a stop clears it too
    try { if (Test-Path -LiteralPath $script:ChatqReplyPath) { $null = Use-ChatqReplyState { param($st) $st.standing = $false } }; return $true }
    catch { return $false }
}

function Get-ChatqBoardState {
    <#
    What replies.json keeps for the phone's board and the down topic, from
    the state Get-ChatqReplyState read, pruned for Save-ChatqReplyState:
    picks past their expiry and never more than 300, the oldest going first;
    compose acts older than the hour they are counted over; whole answers
    sent more than 12 hours ago (an inline message lives that long).
    #>
    param($State, [datetime]$Now)
    if ($Now.Kind -ne [System.DateTimeKind]::Utc) { $Now = $Now.ToUniversalTime() }
    $picks = [ordered]@{}
    $live = @(@(if ($State.picks) { $State.picks.GetEnumerator() }) | Where-Object {
            $x = ConvertTo-ChatqDate $_.Value.expires
            $x -and $x.ToUniversalTime() -gt $Now
        } | Sort-Object { [string]$_.Value.at } | Select-Object -Last 300)
    foreach ($e in $live) {
        $o = [ordered]@{}
        foreach ($k in 'kind', 'sessionId', 'provider', 'path', 'cwd', 'home', 'title', 'jobId', 'seq', 'mark', 'len', 'at', 'expires') {
            if ($e.Value.ContainsKey($k)) { $o[$k] = $e.Value[$k] }
        }
        $picks[$e.Key] = $o
    }
    $compose = @(foreach ($c in @($State.compose)) {
            if (-not $c) { continue }
            $x = ConvertTo-ChatqDate $c.at
            if ($x -and $x.ToUniversalTime() -gt $Now.AddHours(-1)) { [ordered]@{ at = $c.at; act = $c.act } }
        })
    $sent = [ordered]@{}
    foreach ($e in @(if ($State.downSent) { $State.downSent.GetEnumerator() })) {
        $x = ConvertTo-ChatqDate $e.Value.at
        if ($x -and $x.ToUniversalTime() -gt $Now.AddHours(-12)) { $sent[$e.Key] = [ordered]@{ at = $e.Value.at; attached = [bool]$e.Value.attached } }
    }
    $down = if ($State.down) { [ordered]@{ day = [string]$State.down.day; full = [int]$State.down.full; other = [int]$State.down.other } } else { $null }
    return [pscustomobject]@{
        Picks = $picks; Standing = [bool]$State.standing; Compose = @($compose); Down = $down; DownSent = $sent
        RefusedAt = $State.composeRefusedAt; HotUntil = $State.hotUntil
    }
}

function Initialize-ChatqBoardState {
    # the fields this file adds to Get-ChatqReplyState's fresh state, so a
    # block that changes them finds them there whether or not the file had them
    param($S)
    $S.picks = @{}
    $S.standing = $false
    $S.compose = @()
    $S.down = $null
    $S.downSent = @{}
    $S.composeRefusedAt = $null
    $S.hotUntil = $null
}

function Read-ChatqBoardState {
    # Get-ChatqReplyState's half for the board: the fields of replies.json
    # this file adds, read into $S (the state hashtable) as hashtables, dates
    # as UTC strings. A file from before 0.9.0 has none of them.
    param($S, $J)
    $iso = { param($v) $x = ConvertTo-ChatqDate $v; if ($x) { $x.ToUniversalTime().ToString('o') } else { $null } }
    $S.standing = [bool]($J.PSObject.Properties['standing'] -and $J.standing -eq $true)
    $S.composeRefusedAt = if ($J.PSObject.Properties['composeRefusedAt']) { & $iso $J.composeRefusedAt } else { $null }
    $S.hotUntil = if ($J.PSObject.Properties['hotUntil']) { & $iso $J.hotUntil } else { $null }
    if ($J.PSObject.Properties['picks'] -and $J.picks) {
        foreach ($p in $J.picks.PSObject.Properties) {
            $v = $p.Value
            if (-not $v -or $p.Name -cnotmatch '^[a-z2-7]{6}$') { continue }
            $e = @{ kind = [string]$v.kind; at = & $iso $v.at; expires = & $iso $v.expires }
            # mark: a job as the board showed it (Get-ChatqJobMark)
            foreach ($k in 'sessionId', 'provider', 'path', 'cwd', 'title', 'jobId', 'mark') { if ($v.PSObject.Properties[$k] -and $v.$k) { $e[$k] = [string]$v.$k } }
            # no number: as if not there, as Get-ChatqReplyState reads an alert's
            if ($v.PSObject.Properties['seq'] -and $v.seq -and $null -ne ($v.seq -as [int])) { $e['seq'] = $v.seq -as [int] }
            # the transcript's length when the phone was shown it (Get-ChatqMovedOn)
            if ($v.PSObject.Properties['len'] -and $null -ne ($v.len -as [int64])) { $e['len'] = [int64]$v.len }
            # home only when it says: $null there is the default config dir
            if ($v.PSObject.Properties['home']) { $e['home'] = $(if ($v.home) { [string]$v.home } else { $null }) }
            $S.picks[$p.Name] = $e
        }
    }
    if ($J.PSObject.Properties['compose'] -and $J.compose) {
        $S.compose = @(foreach ($c in @($J.compose)) { if ($c -and $c.at) { @{ at = & $iso $c.at; act = [string]$c.act } } })
    }
    if ($J.PSObject.Properties['down'] -and $J.down -and $J.down.day) {
        # a count that is no number as 0, as one not there
        $S.down = @{ day = [string]$J.down.day; full = [int]($J.down.full -as [int]); other = [int]($J.down.other -as [int]) }
    }
    if ($J.PSObject.Properties['downSent'] -and $J.downSent) {
        foreach ($p in $J.downSent.PSObject.Properties) { if ($p.Value) { $S.downSent[$p.Name] = @{ at = & $iso $p.Value.at; attached = [bool]$p.Value.attached } } }
    }
}

#endregion
