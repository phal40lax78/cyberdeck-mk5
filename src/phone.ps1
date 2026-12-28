# Cyberdeck Mk.5, src/phone.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region phone: replies from the phone ------------------------------------------
# A phone alert carries a link to a static page (docs/reply.html). What is
# typed there is sealed on the phone - AES-256-CBC under an HMAC - and posted
# to an ntfy.sh topic, which the watcher polls outbound. Nothing listens on
# this PC.
#
# The key is the phone's own. Pairing (chatnotify -Pair) sends one push whose
# link holds an RSA public key made for the occasion; the page makes 32 random
# bytes D, keeps them, and sends them back encrypted to that public key. That
# answer pairs nothing by itself: the public key is in a push that others may
# read too (an ntfy alert topic is often public), so anyone could answer. It
# becomes a candidate with a six-digit code worked out from D, which the
# phone shows as well, and the phone is paired only when you confirm at the
# PC the candidate whose code matches (chatnotify -Confirm, or the setup
# dialog). After that no push carries a secret: an alert's link names the
# alert and nothing else, so neither Join (whose push is a GET, logged in
# full) nor whoever reads an ntfy alert topic can answer one. Only a message
# whose MAC checks out does anything, and a job made or requeued by one runs
# in the chat's own mode - never above reply.maxMode, once you set one.
#
# The wire format, which docs/reply.html must match byte for byte:
#   k      = HMAC-SHA256(D, "chatq-alert:" + aid)          one key per alert
#   enc    = HMAC-SHA256(k, "enc"), mac = HMAC-SHA256(k, "mac")
#   head   = "chatq1." + aid + "." + b64url(iv) + "." + b64url(AES-CBC(enc, iv, json))
#   message = head + "." + b64url(HMAC-SHA256(mac, head))
# and for pairing: "chatq2p." + pid + "." + b64url(RSA-OAEP-SHA256(json)),
# confirmed by code(D) = the first 4 bytes of HMAC-SHA256(D, "chatq-confirm")
# as a big-endian number, mod 1000000, six digits shown as "123 456".

$script:ChatqReplyPath = Join-Path $script:ChatqData 'replies.json'
$script:ChatqReplyLockPath = Join-Path $script:ChatqData 'replies.lock'
# the alerts about chats you run yourself (Update-ChatqLiveAlerts) wait here
# for the hidden process that sends them, which holds the lock while it runs
$script:ChatqOutboxDir = Join-Path $script:ChatqData 'outbox'
$script:ChatqOutboxLockPath = Join-Path $script:ChatqData 'outbox.lock'
$script:ChatqReplyPage ='https://phal40lax78.github.io/cyberdeck-mk5/reply.html'
$script:ChatqReplyServer = 'https://ntfy.sh'
# v is the start of the file's git hash (git hash-object extension/icon.png): a
# phone keeps an icon by its address, so a new picture needs a new one
$script:ChatqJoinIcon = 'https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/extension/icon.png?v=663fd86c'
# the events chatnotify -Events and the setup dialog can hold back from the
# phone; 'test', 'reply' and 'pair' always go
$script:ChatqPhoneEvents = @('started', 'needs input', 'done', 'failed', 'limited', 'overloaded', 'waiting')
# Claude's permission modes from least to most allowed. A mode not on it
# counts as above any cap: a new mode is not trusted until it is placed here.
$script:ChatqModeLadder = @('plan', 'default', 'manual', 'acceptEdits', 'auto', 'dontAsk', 'bypassPermissions')
# reply.maxMode unset: no cap - a phone job keeps the chat's own mode, and
# a Codex chat its sandbox, as the PC would run it. A mode on the ladder set
# there caps it (Limit-ChatqPhoneMode, Test-ChatqPhoneSandbox).
$script:ChatqKeepMode = 'keep'
# the Codex sandboxes a capped phone job may keep; anything else runs
# workspace-write
$script:ChatqSafeSandboxes = @('read-only', 'workspace-write')
# How long after the phone sealed it a reply to an alert is still taken: ten
# minutes for a look, an hour for anything else - the board's own ages
# (ChatqComposeActs). The alert itself lives reply.hours; a reply that waited
# on the way - the watcher down, the phone offline and sent on later - would
# otherwise run hours late into a chat that went on meanwhile.
$script:ChatqReplyActAge = @{ status = 600; ping = 600; read = 600 }
$script:ChatqReplyActAgeDefault = 3600
# this process's own throttles: when it last polled, when it last logged a poll
# that failed or a message with a strange id, when it last saved lastPolledAt
$script:ChatqReplyPolledAt = $null
$script:ChatqReplyErrAt = $null
$script:ChatqReplyBadIdAt = $null
$script:ChatqReplySavedAt = $null
# Junk refused, per stage (format, mac, pairing): when it was last logged and
# how many went unlogged since. The reply topic is no secret once a pairing
# push has gone out, so whoever reads that push can fill the log otherwise.
$script:ChatqReplyJunkLog = @{}
# What this process has already handled, for its whole life: the nonces, and
# the topic|id of every message it recorded. Looked at before the file, so a
# file that lags - a save that failed after the fact, a copy put back from
# elsewhere - never makes the watcher do one thing twice.
$script:ChatqReplySeen = @{}
$script:ChatqReplyHandled = @{}
# The phone's messages the relay kept (tools/relay/worker.js, /up): the last
# one recorded, asked on from; a new process asks for all it still has, and
# those done before go by their nonce. Then until when the relay is not asked,
# after one that failed, and when that was last logged.
$script:ChatqReplyKeptId = ''
$script:ChatqReplyKeptRest = $null
$script:ChatqReplyKeptErrAt = $null

function Test-ChatqKeptId {
    # an id the relay gave, not ntfy.sh: polling ntfy.sh never starts from one
    param([string]$Id)
    return [bool]($Id -cmatch '^keep[0-9a-f]{28}$')
}

function New-ChatqRandomBytes {
    param([int]$Count)
    $b = New-Object byte[] $Count
    $r = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try { $r.GetBytes($b) } finally { $r.Dispose() }
    return , $b
}

function New-ChatqRandomName {
    # [a-z2-7]: 32 letters, so a byte's value mod 32 picks one without bias
    param([int]$Length)
    $abc = 'abcdefghijklmnopqrstuvwxyz234567'
    $b = New-ChatqRandomBytes $Length
    return (-join @(foreach ($x in $b) { $abc[$x % 32] }))
}

function ConvertTo-ChatqB64Url {
    param([byte[]]$Bytes)
    return ([Convert]::ToBase64String($Bytes)).TrimEnd('=').Replace('+', '-').Replace('/', '_')
}

function ConvertFrom-ChatqB64Url {
    # the bytes, or $null for anything that is not base64url
    param([string]$Text)
    if ($null -eq $Text -or $Text -cnotmatch '^[A-Za-z0-9_-]*$') { return $null }
    $s = $Text.Replace('-', '+').Replace('_', '/')
    switch ($s.Length % 4) {
        1 { return $null }
        2 { $s += '==' }
        3 { $s += '=' }
    }
    try { return , [Convert]::FromBase64String($s) } catch { return $null }
}

function ConvertTo-ChatqUriPart {
    # EscapeDataString throws on half a surrogate pair - an emoji cut in two
    # by a trim - so that half becomes a ? instead. Only that half: a whole
    # pair is an emoji the phone can show.
    param([string]$Text)
    try { return [Uri]::EscapeDataString([string]$Text) }
    catch {
        $fixed = [string]$Text -replace '[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]', '?'
        return [Uri]::EscapeDataString($fixed)
    }
}

function Get-ChatqHmac {
    param([byte[]]$Key, [byte[]]$Data)
    $h = [System.Security.Cryptography.HMACSHA256]::new($Key)
    try { return , $h.ComputeHash($Data) } finally { $h.Dispose() }
}

function Invoke-ChatqAes {
    # AES-256-CBC with PKCS7 padding, what WebCrypto's AES-CBC does
    param([byte[]]$Key, [byte[]]$Iv, [byte[]]$Data, [switch]$Encrypt)
    $a = [System.Security.Cryptography.Aes]::Create()
    try {
        $a.Mode = [System.Security.Cryptography.CipherMode]::CBC
        $a.Padding = [System.Security.Cryptography.PaddingMode]::PKCS7
        $a.Key = $Key
        $a.IV = $Iv
        $t = if ($Encrypt) { $a.CreateEncryptor() } else { $a.CreateDecryptor() }
        try { return , $t.TransformFinalBlock($Data, 0, $Data.Length) } finally { $t.Dispose() }
    }
    finally { $a.Dispose() }
}

function Test-ChatqSameBytes {
    # constant time: every byte is looked at, wherever the first difference is
    param([byte[]]$A, [byte[]]$B)
    if ($null -eq $A -or $null -eq $B -or $A.Length -ne $B.Length) { return $false }
    $d = 0
    for ($i = 0; $i -lt $A.Length; $i++) { $d = $d -bor ($A[$i] -bxor $B[$i]) }
    return ($d -eq 0)
}

function Get-ChatqReplyKeys {
    # One alert's keys: k from the phone's key D and the alert's id, then the
    # encryption and MAC keys from k. -K instead of -Master starts from k.
    param([byte[]]$Master, [string]$Aid, [byte[]]$K)
    $u = New-Object System.Text.UTF8Encoding $false
    if (-not $K) { $K = Get-ChatqHmac $Master ($u.GetBytes("chatq-alert:$Aid")) }
    [pscustomobject]@{
        K = $K
        Enc = (Get-ChatqHmac $K ($u.GetBytes('enc')))
        Mac = (Get-ChatqHmac $K ($u.GetBytes('mac')))
    }
}

function Protect-ChatqReplyMessage {
    <#
    Seal a reply as docs/reply.html does. The page is what really sends them;
    this is for the tests and the test vector. -Key is the phone's key D
    (base64url). -Iv, -Nonce and -Ts fix what is otherwise random or now;
    -Payload is the JSON itself, sealed exactly as given.
    #>
    param([string]$Key, [string]$Aid, [string]$Act = 'prompt', [string]$Text = '',
        [byte[]]$Iv, [string]$Nonce, [int64]$Ts = 0, [string]$Payload)
    $u = New-Object System.Text.UTF8Encoding $false
    $master = ConvertFrom-ChatqB64Url $Key
    if ($null -eq $master -or $master.Length -ne 32) { throw 'the reply key must be 32 bytes, base64url' }
    $ks = Get-ChatqReplyKeys $master $Aid
    if (-not $Payload) {
        if (-not $Nonce) { $Nonce = ConvertTo-ChatqB64Url (New-ChatqRandomBytes 16) }
        if (-not $Ts) { $Ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }
        $Payload = [ordered]@{ v = 1; act = $Act; text = $Text; nonce = $Nonce; ts = $Ts } | ConvertTo-Json -Compress
    }
    return (Protect-ChatqSealed $ks 'chatq1' $Aid ($u.GetBytes($Payload)) $Iv)
}

function Unprotect-ChatqReplyMessage {
    <#
    Open a sealed reply with the phone's key as it is now - so after a new
    pairing no old link works. Returns @{ Ok; Stage; Error; Aid; Payload }:
    Stage is how far it got, 'format', 'mac', 'decrypt' or 'ok'. Nothing is
    decrypted before the MAC checks out, and the MAC is compared in constant
    time, so a forged message learns nothing from how it failed.
    #>
    param([string]$Message, [byte[]]$Master)
    $r = [pscustomobject]@{ Ok = $false; Stage = 'format'; Error = $null; Aid = $null; Payload = $null }
    $s = Open-ChatqSealed $r $Message $Master 'chatq1' 'not a chatq reply' 'chatq-alert:' 'Aid'
    if (-not $s) { return $r }
    $r.Stage = 'decrypt'
    try {
        $pt = Invoke-ChatqAes $s.Keys.Enc $s.Iv $s.Ct
        # strict: bytes that are not UTF-8 throw rather than turn into ?
        $json = (New-Object System.Text.UTF8Encoding $false, $true).GetString($pt)
        $o = $json | ConvertFrom-Json
    }
    catch { $r.Error = "could not be read: $($_.Exception.Message)"; return $r }
    # v1 is the sealing; a page that says 2 means the same sealing, paired
    if (-not $o -or [string]$o.v -notin '1', '2' -or -not $o.act) { $r.Error = 'not a chatq reply payload'; return $r }
    $r.Payload = $o
    $r.Ok = $true
    $r.Stage = 'ok'
    return $r
}

function New-ChatqRsa {
    # Windows PowerShell 5.1 has RSACng (its RSACryptoServiceProvider cannot
    # do OAEP with SHA-256); pwsh 7's RSA.Create does, on every OS
    param([int]$Bits = 0)
    if ($PSVersionTable.PSEdition -eq 'Desktop') {
        if ($Bits) { return [System.Security.Cryptography.RSACng]::new($Bits) }
        return [System.Security.Cryptography.RSACng]::new()
    }
    if ($Bits) { return [System.Security.Cryptography.RSA]::Create($Bits) }
    return [System.Security.Cryptography.RSA]::Create()
}

function Resize-ChatqBigEndian {
    # .NET wants D the length of the modulus and P, Q, DP, DQ and InverseQ
    # exactly half of it. A number exported elsewhere (JWK, Node) drops its
    # leading zero bytes, or carries a sign byte: padded or trimmed at the
    # front, which leaves its value alone.
    param([byte[]]$Bytes, [int]$Length)
    if ($null -eq $Bytes) { return $null }
    if ($Bytes.Length -eq $Length) { return , $Bytes }
    if ($Bytes.Length -gt $Length) {
        $extra = $Bytes.Length - $Length
        for ($i = 0; $i -lt $extra; $i++) { if ($Bytes[$i] -ne 0) { throw 'a key number is longer than the key' } }
        return , [byte[]]$Bytes[$extra..($Bytes.Length - 1)]
    }
    $out = New-Object byte[] $Length
    [Array]::Copy($Bytes, 0, $out, $Length - $Bytes.Length, $Bytes.Length)
    return , $out
}

function ConvertTo-ChatqRsaParameters {
    # RSAParameters from an object of standard-base64 fields (Modulus,
    # Exponent, D, P, Q, DP, DQ, InverseQ), as the pairing key is stored
    param($Object)
    $b = { param($n) [Convert]::FromBase64String([string]$Object.$n) }
    $mod = & $b 'Modulus'
    # a sign byte in front of the modulus is not part of the key's size
    while ($mod.Length -gt 1 -and $mod[0] -eq 0) { $mod = [byte[]]$mod[1..($mod.Length - 1)] }
    $n = $mod.Length
    $h = [int][Math]::Ceiling($n / 2)
    $p = New-Object System.Security.Cryptography.RSAParameters
    $p.Modulus = $mod
    $p.Exponent = & $b 'Exponent'
    if ($Object.D) {
        $p.D = Resize-ChatqBigEndian (& $b 'D') $n
        $p.P = Resize-ChatqBigEndian (& $b 'P') $h
        $p.Q = Resize-ChatqBigEndian (& $b 'Q') $h
        $p.DP = Resize-ChatqBigEndian (& $b 'DP') $h
        $p.DQ = Resize-ChatqBigEndian (& $b 'DQ') $h
        $p.InverseQ = Resize-ChatqBigEndian (& $b 'InverseQ') $h
    }
    return $p
}

function Unprotect-ChatqPairMessage {
    <#
    Open a pairing answer: "chatq2p." + pid + "." + b64url(RSA-OAEP-SHA256)
    with the private key saved when the pairing began (-KeyJson, the fields
    of ConvertTo-ChatqRsaParameters as JSON). -PairId is the pairing's id; a
    message for any other is not opened. Returns @{ Ok; Error; Payload;
    Json }, never a throw.
    #>
    param([string]$Message, [string]$KeyJson, [string]$PairId)
    $r = [pscustomobject]@{ Ok = $false; Error = $null; Payload = $null; Json = $null }
    $p = @(([string]$Message).Trim() -split '\.')
    if ($p.Count -ne 3 -or $p[0] -cne 'chatq2p' -or $p[1] -cnotmatch '^[a-z2-7]{10}$') { $r.Error = 'not a pairing message'; return $r }
    if (-not $PairId -or $p[1] -cne $PairId) { $r.Error = 'for no pairing in progress'; return $r }
    $ct = ConvertFrom-ChatqB64Url $p[2]
    if ($null -eq $ct -or $ct.Length -lt 64 -or $ct.Length -gt 1024) { $r.Error = 'bad encoding'; return $r }
    $rsa = $null
    try {
        $rsa = New-ChatqRsa
        $rsa.ImportParameters((ConvertTo-ChatqRsaParameters ($KeyJson | ConvertFrom-Json)))
        $pt = $rsa.Decrypt($ct, [System.Security.Cryptography.RSAEncryptionPadding]::OaepSHA256)
        $json = (New-Object System.Text.UTF8Encoding $false, $true).GetString($pt)
        $r.Json = $json
        $r.Payload = $json | ConvertFrom-Json
    }
    catch { $r.Error = "could not be read: $($_.Exception.Message)"; return $r }
    finally { if ($rsa) { $rsa.Dispose() } }
    if (-not $r.Payload -or [string]$r.Payload.v -ne '2') { $r.Error = 'not a version 2 pairing'; return $r }
    $r.Ok = $true
    return $r
}

function Get-ChatqPairCode {
    <#
    The confirmation code of a phone's key D: the first 4 bytes of
    HMAC-SHA256(D, "chatq-confirm") as a big-endian number, mod 1000000.
    The page works out the same from the D it made and shows it; only the
    phone that made D and this PC, which has it from the answer, can know it.
    Six digits, or -Spaced as shown: "123 456".
    #>
    param([byte[]]$D, [switch]$Spaced)
    $h = Get-ChatqHmac $D ((New-Object System.Text.UTF8Encoding $false).GetBytes('chatq-confirm'))
    $n = ([uint64]$h[0] -shl 24) -bor ([uint64]$h[1] -shl 16) -bor ([uint64]$h[2] -shl 8) -bor [uint64]$h[3]
    $s = ($n % 1000000).ToString('000000')
    if ($Spaced) { return $s.Substring(0, 3) + ' ' + $s.Substring(3) }
    return $s
}

#endregion

#region phone: settings ---------------------------------------------------------

function ConvertTo-ChatqRelayUrl {
    # the one rule for reply.relay, read and written alike (as the page's
    # serverOf): https, no userinfo, query or hash, no final slash. The clean
    # address, or $null for anything else.
    param($Value)
    $s = ([string]$Value).Trim()
    $ru = $null
    if ([Uri]::TryCreate($s, 'Absolute', [ref]$ru) -and $ru.Scheme -eq 'https' -and -not $ru.UserInfo -and
        $ru.Query -eq '' -and $ru.Fragment -eq '' -and $s -notmatch '[?#]') {
        return $ru.GetLeftPart('Authority') + $ru.AbsolutePath.TrimEnd('/')
    }
    return $null
}

function Get-ChatqReplyConfig {
    <#
    config.json's reply block with its secrets opened and its defaults filled
    in. Paired when the phone's key reads back as 32 bytes: a key DPAPI
    cannot open - config.json copied from another user or machine - means
    not paired, not a crash on every alert. On (worth polling) when switched
    on, with a topic, and either paired or a pairing waiting for the phone;
    Links (alerts carry a reply link) only when on and paired. Chosen: reply.on
    exists, true or false - replies were picked one way or the other. Chosen
    false (no reply block, or none with an 'on') is what a first setup looks
    like.
    #>
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $rp = if ($Cfg.PSObject.Properties['reply'] -and $Cfg.reply) { $Cfg.reply } else { [pscustomobject]@{} }
    $has = { param($n) [bool]($rp.PSObject.Properties[$n] -and $null -ne $rp.$n) }
    $topic = if (& $has 'topic') { Unprotect-ChatqSecret $rp.topic } else { $null }
    $key = if (& $has 'key') { Unprotect-ChatqSecret $rp.key } else { $null }
    $master = if ($key) { ConvertFrom-ChatqB64Url $key } else { $null }
    $server = if ((& $has 'server') -and $rp.server) { ([string]$rp.server).TrimEnd('/') } else { $script:ChatqReplyServer }
    $page = if ((& $has 'page') -and $rp.page) { [string]$rp.page } else { $script:ChatqReplyPage }
    # reply.relay: the address the phone's page talks to instead of Server (a
    # relay in front of ntfy.sh): the pairing link carries it, and what goes to
    # the phone is kept there first (Send-ChatqDown, src/phone-down.ps1). Read as
    # the page's serverOf does: https, no userinfo, query or hash, no final
    # slash. A value that fails that is ignored, with no word said.
    $relay = if (& $has 'relay') { ConvertTo-ChatqRelayUrl $rp.relay } else { $null }
    # Keep: where it is kept, which is only where the phone looks. reply.pairedRelay
    # is the relay the pairing link carried ('' none), and one that is not
    # reply.relay means the phone has not heard of this one: ntfy.sh, as before,
    # until it pairs again. A pairing with no note of it is taken to be the relay's
    $keep = if ($relay -and (& $has 'pairedRelay') -and [string](ConvertTo-ChatqRelayUrl $rp.pairedRelay) -cne $relay) { $null } else { $relay }
    $hours = Get-ChatqReplyHours $Cfg
    $wanted = (& $has 'on') -and $rp.on -eq $true
    $paired = [bool]($null -ne $master -and $master.Length -eq 32)
    $pairId = $null
    $pairUntil = $null
    if ((& $has 'pairing') -and $rp.pairing.id) {
        $x = ConvertTo-ChatqDate $rp.pairing.expires
        if ($x -and $x -gt (Get-Date)) { $pairId = [string]$rp.pairing.id; $pairUntil = $x }
    }
    # a mode on the ladder caps; unset, or keep, keeps the chat's own. A
    # hand edit's case and spaces are forgiven, for keep and a mode alike.
    # A word not on the ladder is taken as the strictest step that still
    # lets an edit through, acceptEdits, rather than as no cap at all
    $mm = if ((& $has 'maxMode') -and $rp.maxMode) { ([string]$rp.maxMode).Trim() } else { '' }
    $onLadder = @($script:ChatqModeLadder | Where-Object { $_ -eq $mm })[0]
    $maxMode = if (-not $mm -or $mm -eq $script:ChatqKeepMode) { $script:ChatqKeepMode } elseif ($onLadder) { [string]$onLadder } else { 'acceptEdits' }
    $on = [bool]($wanted -and $topic -and ($paired -or $pairUntil))
    # reply.trustJoin: a pairing push that went through Join alone pairs its
    # first answer (reply.pairing.joinOnly, written once it went out). Read
    # live, so switching it off mid-pairing goes back to the code at once.
    $trustJoin = [bool]((& $has 'trustJoin') -and $rp.trustJoin -eq $true)
    $pairTrusted = [bool]($pairId -and $trustJoin -and $rp.pairing.PSObject.Properties['joinOnly'] -and $rp.pairing.joinOnly -eq $true)
    # a pairing shown as a QR code (chatnotify -Pair -Qr), not sent as a push
    $pairQr = [bool]($pairId -and $rp.pairing.PSObject.Properties['qr'] -and $rp.pairing.qr -eq $true)
    # the PC -> phone channel's settings (src/phone-down.ps1)
    $ds = Get-ChatqDownSettings $rp $master
    [pscustomobject]@{
        On = $on; Wanted = [bool]$wanted; Chosen = [bool](& $has 'on'); Ready = [bool]$topic; Paired = $paired; Links = [bool]($on -and $paired)
        Topic = $topic; Key = $key; Master = $master; Server = $server; Relay = $relay; Keep = $keep; Page = $page; Hours = $hours
        Phone = $(if (& $has 'phone') { [string]$rp.phone } else { $null })
        PairedAt = $(if (& $has 'pairedAt') { ConvertTo-ChatqDate $rp.pairedAt } else { $null })
        PairId = $pairId; PairUntil = $pairUntil; MaxMode = $maxMode
        TrustJoin = $trustJoin; PairTrusted = $pairTrusted; PairQr = $pairQr
        Full = $ds.Full; FullMax = $ds.FullMax; Compose = $ds.Compose; NewMode = $ds.NewMode; Listen = $ds.Listen; DownPerDay = $ds.DownPerDay; DownTopic = $ds.DownTopic
        Tunnel = $ds.Tunnel
    }
}

function Get-ChatqDeviceAnswerKey {
    # the desk device's answer key (config.json device.answerKey), 32 bytes
    # while device.on is true, else $null. Only what acts on an answer reads
    # it: the ask hook and the permit bridge
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $dv = if ($Cfg.PSObject.Properties['device']) { $Cfg.device } else { $null }
    if (-not $dv -or -not ($dv.PSObject.Properties['on'] -and $dv.on -eq $true) -or -not $dv.PSObject.Properties['answerKey']) { return $null }
    $key = Unprotect-ChatqSecret $dv.answerKey
    $b = if ($key) { ConvertFrom-ChatqB64Url $key } else { $null }
    if ($null -eq $b -or $b.Length -ne 32) { return $null }
    return , $b
}

function Test-ChatqAnswerSeal {
    # does an answer's MAC hold under this key? Nothing is decrypted
    param([string]$Raw, [byte[]]$Master)
    $board = $Raw.StartsWith('chatq3c.')
    $r = [pscustomobject]@{ Stage = $null; Error = $null; Id = $null }
    return [bool](Open-ChatqSealed $r $Raw $Master $(if ($board) { 'chatq3c' } else { 'chatq1' }) '' $(if ($board) { 'chatq-phone:' } else { 'chatq-alert:' }) 'Id')
}

function Select-ChatqAnswerKey {
    # the key an answer file (-Ans) is then checked under: the device's only
    # when its seal holds there and not under the phone's, else the phone's,
    # so an answer no key opens fails as it did with one key
    param($Ans, [byte[]]$Master, [byte[]]$Device)
    if ($Device) {
        $raw = [string](Get-ChatField $Ans 'raw')
        if (-not (Test-ChatqAnswerSeal $raw $Master) -and (Test-ChatqAnswerSeal $raw $Device)) { return , $Device }
    }
    return , $Master
}

function Test-ChatqPhoneEvent {
    # config phoneEvents: which events reach the phone. Absent means all;
    # 'test', 'reply' and 'pair' always go - they answer something just done.
    param($Cfg, [string]$Event)
    if ($Event -in 'test', 'reply', 'pair') { return $true }
    # what quiet hours held: every line of it passed this filter already
    if ($Event -eq 'summary') { return $true }
    # a run waits on it, and there is no other way to answer (src/permit.ps1)
    if ($Event -eq 'permission') { return $true }
    if (-not ($Cfg -and $Cfg.PSObject.Properties['phoneEvents'] -and $null -ne $Cfg.phoneEvents)) { return $true }
    return ($Event -in @($Cfg.phoneEvents))
}

function ConvertFrom-ChatqJoinPaste {
    # The Join page hands you a whole push URL, so pasting that is the obvious
    # move: the key and the device come out of it. Anything else is the key.
    param([string]$Text)
    $t = ([string]$Text).Trim()
    if ($t -match '[?&]apikey=([^&\s]+)') {
        $key = $Matches[1]
        $dev = if ($t -match '[?&]device(?:Ids|Id|Names)=([^&\s]+)') { [uri]::UnescapeDataString($Matches[1]) } else { $null }
        return [pscustomobject]@{ Key = $key; Device = $dev; FromUrl = $true }
    }
    return [pscustomobject]@{ Key = $t; Device = $null; FromUrl = $false }
}

function ConvertFrom-ChatqOnOff {
    # a switch's value as Set-ChatqNotifyConfig takes it: a bool as it is,
    # on or off in any case or spacing, else $null
    param($Value)
    if ($Value -is [bool]) { return $Value }
    switch (([string]$Value).Trim().ToLower()) { 'on' { $true } 'off' { $false } default { $null } }
}

# Deferred: DEFERRED.md "The reply page on an origin of its own by default"
function Set-ChatqNotifyConfig {
    <#
    The one way alert settings change - chatnotify and the setup dialog both
    come here. -Changes is a hashtable of what to change; a key left out is
    left alone:
      Off           $true: Join, ntfy, the command and Web Push off (nothing
                    else is read)
      Push          'off': forget the phones Web Push goes to
      ApiKey        Join key, or a whole pasted push URL; '' is ignored
      Device        Join device id, group or name; or up to 5 ids and names,
                    an array or one comma-separated string
      DeviceName    the device's display name, for the dialog
      Icon          Join icon URL; '' none, $null the default again
      PerChat       $true/$false: one notification per chat on the phone
      RemoveJoin    $true: forget Join
      Ntfy          ntfy topic ('' forgets ntfy); NtfyServer, NtfyToken
      Command       your PowerShell per alert; '' removes it
      CommandLinks  $true/$false or 'on'/'off': the command gets the reply
                    link as $env:CHATQ_LINK and goes where the phones go
                    (Test-ChatqCommandLinks)
      Buttons       $true/$false or 'on'/'off': ntfy's notification carries
                    answer buttons that open the reply page with that answer
                    ready (config phoneButtons; on removes the key -
                    Test-ChatqPhoneButtons)
      Toast         $true/$false or 'on'/'off'
      QuietMinutes  0 or more
      Reping        15-720 minutes, or 'off': a needs input nobody answered is
                    said again, twice at most (config repingMinutes;
                    Invoke-ChatqReping)
      WhilePresent  $true/$false or 'on'/'off': the phone is sent to at the PC
                    too (config phoneWhilePresent; off removes the key)
      TrustJoin     $true/$false or 'on'/'off': a pairing alert that went through
                    Join alone pairs its first answer, no code (config
                    reply.trustJoin; off removes the key)
      Events        event names for the phone; 'all', @() or $null = all
      Reply         'on', 'off' or 'renew' (or $true/$false); renew pairs a
                    phone afresh, as Start-ChatqReplyPairing does
      ReplyHours    how long an alert can be answered
      ReplyMaxMode  the highest permission mode a reply may run a job in;
                    keep (the default) for the chat's own mode
      ReplyPage     the reply page's https URL - a copy on an origin of its
                    own; '' or $null the default again
      LiveAlerts    $true/$false or 'on'/'off': alerts about the chats you run
                    yourself, sent while you are away (Update-ChatqLiveAlerts)
      UsageAlerts, UsageAt, UsageReset   usage heads-ups; TaskAlerts, TaskMinSeconds
                    VS Code tasks' alerts; QuietHours ('00:00-07:00'
                    or 'off') and Urgent; Say and SayLanguage, read aloud by
                    Join - all src/phone-extras.ps1's (Read-ChatqNotifyExtras)
      Permit        $true/$false or 'on'/'off': a queued run's permission
                    prompt asks the phone (src/permit.ps1)
      PermitWait    1-25 minutes to answer one; PermitTools the tools the
                    phone may approve, or 'default'
      PermitChats   $true/$false or 'on'/'off': a permission prompt in a chat
                    you run yourself can be answered from the phone too -
                    installs or removes chatq's hook, as Ask does (src/ask.ps1)
      PermitIn      'codex', 'copilotcli' or both, or 'none': the same in those
                    CLIs' chats while PermitChats is on, by a hook in each one's
                    own file
      Ask           $true/$false or 'on'/'off': a question in a chat you run
                    yourself can be answered from the phone - installs or
                    removes chatq's hook, after the rest is saved (src/ask.ps1)
      AskWait       5-720 minutes the hook holds a question; AskManual: print
                    the hook for your settings rather than install the plugin
      FullText, FullMax, Compose, NewMode, Listen, Tunnel, Relay
                    the PC -> phone channel: the whole answer, the board and
                    new chats from the phone, the board's link to this PC's
                    VS Code tunnel, the relay the phone talks to instead of
                    ntfy.sh (Get-ChatqDownChanges)
    Returns @{ Error; Messages; Changed; Config; NeedsPairing }: Messages
    are @{ Text; Color; Code } lines to show, in order. An error changes nothing.
    NeedsPairing: replies are on and no phone is paired - the caller says
    whether to start a pairing (it sends a push; this never does, except for
    renew, which is asked for by name).
    #>
    param([hashtable]$Changes)
    $ch = @{}
    if ($Changes) { foreach ($k in $Changes.Keys) { $ch[[string]$k] = $Changes[$k] } }
    # other spellings of the same keys, so a caller need not guess which
    foreach ($pair in @(@('JoinKey', 'ApiKey'), @('JoinDevice', 'Device'), @('JoinDeviceName', 'DeviceName'), @('JoinIcon', 'Icon'),
            @('JoinPerChat', 'PerChat'), @('NtfyTopic', 'Ntfy'), @('PhoneEvents', 'Events'), @('ReplyOn', 'Reply'), @('MaxMode', 'ReplyMaxMode'))) {
        if ($ch.ContainsKey($pair[0]) -and -not $ch.ContainsKey($pair[1])) { $ch[$pair[1]] = $ch[$pair[0]] }
    }
    if ($ch.ContainsKey('ReplyRenew') -and $ch['ReplyRenew']) { $ch['Reply'] = 'renew' }
    $msgs = [System.Collections.Generic.List[object]]::new()
    $say = { param($t, $c, $k) $msgs.Add([pscustomobject]@{ Text = $t; Color = $c; Code = $k }) }
    $needsPair = $false
    $out = { param($e) [pscustomobject]@{ Error = $e; Messages = $msgs.ToArray(); Changed = $changed; Config = $cfg; NeedsPairing = $needsPair } }
    $changed = $false
    # config.json read, changed and saved under its lock (Lock-ChatqConfig),
    # so a pairing confirmed from the phone while this saves keeps its key;
    # nothing below that sends a push, installs or resets runs inside it
    $cfg = $null
    try { Lock-ChatqConfig }
    catch { & $say "config.json is busy - $($_.Exception.Message); nothing saved, try again" 'Yellow'; return (& $out 'config.json is busy') }
    try {
        $cfg = Get-ChatqConfig
        $d = $script:ChatqDot

        # every check first: a bad value saves nothing at all
        $events = $null
        if ($ch.ContainsKey('Events')) {
            $names = @(@($ch['Events']) | ForEach-Object { [string]$_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
            if (-not $names.Count -or @($names | Where-Object { $_ -eq 'all' }).Count) { $events = 'all' }
            else {
                $events = @()
                foreach ($n in $names) {
                    $want = ($n -replace '[-_]', ' ').ToLower()
                    if ($want -eq 'needsinput') { $want = 'needs input' }
                    if ($want -notin $script:ChatqPhoneEvents) {
                        & $say "no event '$n' - these are: all, $($script:ChatqPhoneEvents -join ', ')" 'Yellow'
                        return (& $out "no event '$n'")
                    }
                    if ($want -notin $events) { $events += $want }
                }
            }
        }
        $reply = $null
        if ($ch.ContainsKey('Reply')) {
            $v = $ch['Reply']
            $reply = if ($v -is [bool]) { if ($v) { 'on' } else { 'off' } } else { ([string]$v).Trim().ToLower() }
            if ($reply -notin 'on', 'off', 'renew') { & $say "-Reply takes on, off or renew, not '$v'" 'Yellow'; return (& $out 'bad reply value') }
        }
        $maxMode = $null
        if ($ch.ContainsKey('ReplyMaxMode') -and $ch['ReplyMaxMode']) {
            $want = ([string]$ch['ReplyMaxMode']).Trim()
            $maxMode = @(@($script:ChatqKeepMode) + $script:ChatqModeLadder | Where-Object { $_ -eq $want })[0]
            if (-not $maxMode) { & $say "a reply's mode cap is $($script:ChatqKeepMode) or one of: $($script:ChatqModeLadder -join ', ')" 'Yellow'; return (& $out 'bad max mode') }
        }
        # The page holds the phone's key under its own origin, and every
        # <user>.github.io project site shares one: a copy served from an origin
        # of its own keeps other pages' scripts away from it. https only - the
        # key is typed into nothing, but the page's code is what seals replies.
        $page = $null
        if ($ch.ContainsKey('ReplyPage')) {
            $page = ([string]$ch['ReplyPage']).Trim()
            if ($page) {
                $pu = $null
                if (-not ([Uri]::TryCreate($page, [UriKind]::Absolute, [ref]$pu) -and $pu.Scheme -eq 'https' -and $pu.Host -and $page -notmatch '[\s#]')) {
                    & $say "the reply page must be an https URL with no #, not '$page'" 'Yellow'
                    return (& $out 'bad reply page')
                }
            }
        }
        # Join's device: one, or a list of up to 5 - given as an array
        # (-Device a, b) or one comma-separated string, or out of a pasted
        # push URL. A group reaches its devices already, so it goes alone.
        # Once each, whatever the case: Join's ids are hex.
        $devList = @()
        $devFrom = if ($ch.ContainsKey('Device') -and $ch['Device']) { $ch['Device'] }
                   elseif ($ch.ContainsKey('ApiKey') -and $ch['ApiKey']) { (ConvertFrom-ChatqJoinPaste ([string]$ch['ApiKey'])).Device }
        if ($devFrom) {
            $seen = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
            $devList = @(@($devFrom) | ForEach-Object { [string]$_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ -and $seen.Add($_) })
            if ($devList.Count -gt 5) { & $say "Join reaches up to 5 devices at once, not $($devList.Count) - or a group: group.phone, group.android, group.all" 'Yellow'; return (& $out 'too many devices') }
            if ($devList.Count -gt 1 -and @($devList | Where-Object { $_ -like 'group.*' }).Count) { & $say 'a group goes alone - it reaches its devices already' 'Yellow'; return (& $out 'group in a device list') }
        }
        $quiet = $null
        if ($ch.ContainsKey('QuietMinutes') -and $null -ne $ch['QuietMinutes']) {
            $quiet = $ch['QuietMinutes'] -as [int]
            if ($null -eq $quiet -or $quiet -lt 0) { & $say "quiet minutes: a whole number, 0 or more" 'Yellow'; return (& $out 'bad quiet minutes') }
        }
        # -Reping: 15 to 720 minutes, or off (Invoke-ChatqReping)
        $reping = $null
        if ($ch.ContainsKey('Reping') -and $null -ne $ch['Reping'] -and '' -ne $ch['Reping']) {
            $v = ([string]$ch['Reping']).Trim()
            if ($v -eq 'off') { $reping = 0 }
            elseif ($v -match '^\d{1,3}$' -and [int]$v -ge 15 -and [int]$v -le 720) { $reping = [int]$v }
            else { & $say "-Reping takes 15 to 720 minutes, or off, not '$v'" 'Yellow'; return (& $out 'bad reping value') }
        }
        $liveOn = $null
        if ($ch.ContainsKey('LiveAlerts') -and $null -ne $ch['LiveAlerts'] -and '' -ne $ch['LiveAlerts']) {
            $v = $ch['LiveAlerts']
            $liveOn = ConvertFrom-ChatqOnOff $v
            if ($null -eq $liveOn) { & $say "-LiveAlerts takes on or off, not '$v'" 'Yellow'; return (& $out 'bad live alerts value') }
        }
        $presentOn = $null
        if ($ch.ContainsKey('WhilePresent') -and $null -ne $ch['WhilePresent'] -and '' -ne $ch['WhilePresent']) {
            $v = $ch['WhilePresent']
            $presentOn = ConvertFrom-ChatqOnOff $v
            if ($null -eq $presentOn) { & $say "-WhilePresent takes on or off, not '$v'" 'Yellow'; return (& $out 'bad while present value') }
        }
        $trustOn = $null
        if ($ch.ContainsKey('TrustJoin') -and $null -ne $ch['TrustJoin'] -and '' -ne $ch['TrustJoin']) {
            $v = $ch['TrustJoin']
            $trustOn = ConvertFrom-ChatqOnOff $v
            if ($null -eq $trustOn) { & $say "-TrustJoin takes on or off, not '$v'" 'Yellow'; return (& $out 'bad trust join value') }
        }
        $linksOn = $null
        if ($ch.ContainsKey('CommandLinks') -and $null -ne $ch['CommandLinks'] -and '' -ne $ch['CommandLinks']) {
            $v = $ch['CommandLinks']
            $linksOn = ConvertFrom-ChatqOnOff $v
            if ($null -eq $linksOn) { & $say "-CommandLinks takes on or off, not '$v'" 'Yellow'; return (& $out 'bad command links value') }
        }
        $buttonsOn = $null
        if ($ch.ContainsKey('Buttons') -and $null -ne $ch['Buttons'] -and '' -ne $ch['Buttons']) {
            $v = $ch['Buttons']
            $buttonsOn = ConvertFrom-ChatqOnOff $v
            if ($null -eq $buttonsOn) { & $say "-Buttons takes on or off, not '$v'" 'Yellow'; return (& $out 'bad buttons value') }
        }
        # usage heads-ups, quiet hours and voice: checked here with the rest
        $extras = Read-ChatqNotifyExtras $ch $msgs $cfg
        if ($extras.Error) { return (& $out $extras.Error) }
        # permissions from the phone (src/permit.ps1), checked with the rest
        $permitCh = Read-ChatqPermitChanges $ch
        if ($permitCh.Error) { & $say $permitCh.Error 'Yellow'; return (& $out $permitCh.Error) }
        # answering Claude's questions from the phone (src/ask.ps1): checked
        # here, installed only once everything else is saved
        $askCh = Read-ChatqAskChanges $ch
        if ($askCh.Error) { & $say $askCh.Error 'Yellow'; return (& $out $askCh.Error) }
        # the PC -> phone channel's keys - FullText, FullMax, Compose, NewMode,
        # Listen, Tunnel, Relay - checked here with the rest (src/phone-board.ps1)
        $downCh = Get-ChatqDownChanges $ch $say
        if ($downCh.Error) { return (& $out $downCh.Error) }

        $save = { Save-ChatqConfig $cfg }
        if ($ch.ContainsKey('Off') -and $ch['Off']) {
            foreach ($k in 'join', 'ntfy', 'command') { if ($cfg.PSObject.Properties[$k]) { $cfg.PSObject.Properties.Remove($k) } }
            $null = Clear-ChatqPushSubs $cfg
            & $save
            $changed = $true
            & $say 'phone alerts and the command off - they still go to data/logs/alerts.log (and the toast)' 'DarkGray'
            return (& $out $null)
        }

        $apiKey = if ($ch.ContainsKey('ApiKey')) { [string]$ch['ApiKey'] } else { '' }
        $device = $devList -join ','
        if ($apiKey.Trim()) {
            $paste = ConvertFrom-ChatqJoinPaste $apiKey
            if ($paste.FromUrl -and $paste.Key) {
                $apiKey = $paste.Key
                & $say 'took the key out of the URL you pasted' 'DarkGray'
            }
        }
        else { $apiKey = '' }
        if ($ch.ContainsKey('RemoveJoin') -and $ch['RemoveJoin'] -and $cfg.PSObject.Properties['join']) {
            $cfg.PSObject.Properties.Remove('join')
            $changed = $true
            & $say 'Join forgotten' 'DarkGray'
        }
        $joinExtras = @('DeviceName', 'Icon', 'PerChat' | Where-Object { $ch.ContainsKey($_) })
        if ($apiKey -or $device.Trim() -or ($joinExtras.Count -and $cfg.PSObject.Properties['join'] -and $cfg.join)) {
            $j = if ($cfg.PSObject.Properties['join'] -and $cfg.join) { $cfg.join } else { [pscustomobject]@{} }
            if ($apiKey) { Set-ChatqProp $j 'apiKey' ([pscustomobject](Protect-ChatqSecret $apiKey.Trim())) }
            if ($device.Trim()) { Set-ChatqProp $j 'device' $device.Trim() }
            if (-not $j.device) { Set-ChatqProp $j 'device' 'group.phone' }
            if ($ch.ContainsKey('DeviceName')) {
                if ($ch['DeviceName']) { Set-ChatqProp $j 'deviceName' ([string]$ch['DeviceName']).Trim() }
                elseif ($j.PSObject.Properties['deviceName']) { $j.PSObject.Properties.Remove('deviceName') }
            }
            if ($ch.ContainsKey('Icon')) {
                if ($null -eq $ch['Icon']) { if ($j.PSObject.Properties['icon']) { $j.PSObject.Properties.Remove('icon') } }
                else { Set-ChatqProp $j 'icon' ([string]$ch['Icon']).Trim() }
            }
            if ($ch.ContainsKey('PerChat')) { Set-ChatqProp $j 'perChat' ([bool]$ch['PerChat']) }
            Set-ChatqProp $cfg 'join' $j
            $changed = $true
            if ($apiKey -or $device.Trim()) {
                & $say "Join saved $d device $($j.device)$(if ($j.apiKey.protected) { " $d key protected with DPAPI" })" 'Green'
            }
        }

        if ($ch.ContainsKey('Push') -and [string]$ch['Push'] -eq 'off') {
            if (Clear-ChatqPushSubs $cfg) { $changed = $true; & $say 'push off - this PC sends to no browser now; turn it on again from the reply page' 'Green' }
            else { & $say 'push was not on' 'DarkGray' }
        }
        $ntfy = if ($ch.ContainsKey('Ntfy')) { [string]$ch['Ntfy'] } else { $null }
        $nServer = if ($ch.ContainsKey('NtfyServer')) { [string]$ch['NtfyServer'] } else { '' }
        $nToken = if ($ch.ContainsKey('NtfyToken')) { [string]$ch['NtfyToken'] } else { '' }
        if ($null -ne $ntfy -and -not $ntfy.Trim() -and $ch.ContainsKey('Ntfy')) {
            if ($cfg.PSObject.Properties['ntfy']) { $cfg.PSObject.Properties.Remove('ntfy'); $changed = $true; & $say 'ntfy forgotten' 'DarkGray' }
        }
        elseif ($ntfy -or $nServer -or $nToken) {
            $n = if ($cfg.PSObject.Properties['ntfy'] -and $cfg.ntfy) { $cfg.ntfy } else { [pscustomobject]@{} }
            if ($ntfy) { Set-ChatqProp $n 'topic' ([pscustomobject](Protect-ChatqSecret $ntfy.Trim())) }
            if ($nServer) { Set-ChatqProp $n 'server' $nServer.Trim().TrimEnd('/') }
            if ($nToken) { Set-ChatqProp $n 'token' ([pscustomobject](Protect-ChatqSecret $nToken.Trim())) }
            Set-ChatqProp $cfg 'ntfy' $n
            $changed = $true
            $shown = Unprotect-ChatqSecret $n.topic
            # never the whole topic: it is the password
            if ($shown) { $shown = $shown.Substring(0, [Math]::Min(3, $shown.Length)) + '...' }
            & $say "ntfy saved $d topic $shown $d $(if ($n.server) { $n.server } else { 'https://ntfy.sh' })" 'Green'
            if ($n.server -and ([string]$n.server) -notmatch '^https://') {
                & $say 'that ntfy server is not https: alerts through it carry no reply link' 'Yellow'
            }
        }
        if ($ch.ContainsKey('Command')) {
            $command = [string]$ch['Command']
            if ($command.Trim()) { Set-ChatqProp $cfg 'command' $command; & $say 'command saved - it runs on every alert' 'Green' }
            elseif ($cfg.PSObject.Properties['command']) { $cfg.PSObject.Properties.Remove('command'); & $say 'command removed' 'DarkGray' }
            $changed = $true
        }
        # The reply link goes wherever your command sends it, and chatq cannot
        # tell whether that is private - so only when asked for by name. The
        # command is then a phone channel: it gets the link where Join and
        # ntfy would go, and still runs, linkless, on an alert that stops
        # short of the phone (Send-ChatqAlert).
        if ($null -ne $linksOn) {
            Set-ChatqProp $cfg 'commandLinks' ([bool]$linksOn)
            $changed = $true
            $hasCmd = $cfg.PSObject.Properties['command'] -and $cfg.command
            if (-not $linksOn) { & $say 'the command gets no reply link - it runs on every alert, as before' 'Green' }
            elseif ($hasCmd) { & $say "the command gets the reply link as `$env:CHATQ_LINK $d on an alert that reaches the phone; at the PC it runs as before, with none" 'Green' }
            else { & $say 'the command will get the reply link - no command is set yet (-Command)' 'Yellow' 'links-no-command' }
        }
        if ($ch.ContainsKey('Toast') -and $null -ne $ch['Toast'] -and '' -ne $ch['Toast']) {
            $t = $ch['Toast']
            $on = if ($t -is [bool]) { $t } else { ([string]$t).Trim() -eq 'on' }
            Set-ChatqProp $cfg 'toast' $on
            $changed = $true
            & $say "desktop toast $(if ($on) { 'on' } else { 'off' })" 'Green'
        }
        if ($null -ne $quiet) {
            Set-ChatqProp $cfg 'quietMinutes' $quiet
            $changed = $true
            $what = if ($quiet) { "the phone stays quiet while you used the PC in the last $quiet min" } else { 'the phone is always sent to' }
            & $say $what 'Green'
        }
        if ($null -ne $reping) {
            # off removes the key: absent is off for Get-ChatqRepingMinutes
            if ($reping) { Set-ChatqProp $cfg 'repingMinutes' $reping }
            elseif ($cfg.PSObject.Properties['repingMinutes']) { $cfg.PSObject.Properties.Remove('repingMinutes') }
            $changed = $true
            $what = if ($reping) { "a needs input nobody answers is said again after $reping min, and once more $reping min later" } else { 'a needs input is said once' }
            & $say $what 'Green'
            if ($reping -and -not (Test-ChatqPhoneEvent $cfg 'needs input')) { & $say "the phone does not get 'needs input' alerts (-Events), so only the toast and your command repeat" 'Yellow' }
        }
        if ($null -ne $presentOn) {
            # off removes the key: absent is off for Test-ChatqPhoneWhilePresent
            # and the overlay host alike
            if ($presentOn) { Set-ChatqProp $cfg 'phoneWhilePresent' $true }
            elseif ($cfg.PSObject.Properties['phoneWhilePresent']) { $cfg.PSObject.Properties.Remove('phoneWhilePresent') }
            $changed = $true
            $what = if ($presentOn) { 'the phone is sent to at the PC too, as soon as it happens' } else { 'the phone is sent to once you are away' }
            & $say $what 'Green'
        }
        if ($null -ne $buttonsOn) {
            # off writes false, on removes the key: absent is on, as for toast
            if ($buttonsOn) { if ($cfg.PSObject.Properties['phoneButtons']) { $cfg.PSObject.Properties.Remove('phoneButtons') } }
            else { Set-ChatqProp $cfg 'phoneButtons' $false }
            $changed = $true
            if ($buttonsOn) {
                & $say 'buttons on the ntfy notification on - a button opens the reply page with its answer ready; you tap it there' 'Green'
                if (-not ($cfg.PSObject.Properties['ntfy'] -and $cfg.ntfy -and ([string]$cfg.ntfy.server -eq '' -or ([string]$cfg.ntfy.server) -match '^https://'))) {
                    & $say 'no ntfy over https set up - Join shows no buttons' 'Yellow'
                }
            }
            else { & $say 'buttons on the ntfy notification off - a tap opens the reply page, as before' 'Green' }
        }
        if ($null -ne $trustOn) {
            # off removes the key: absent is off, as for phoneWhilePresent
            $rp = if ($cfg.PSObject.Properties['reply'] -and $cfg.reply) { $cfg.reply } else { [pscustomobject]@{} }
            if ($trustOn) { Set-ChatqProp $rp 'trustJoin' $true }
            elseif ($rp.PSObject.Properties['trustJoin']) { $rp.PSObject.Properties.Remove('trustJoin') }
            Set-ChatqProp $cfg 'reply' $rp
            $changed = $true
            if ($trustOn) {
                & $say 'pairing: when only Join carries the pairing alert, the first phone to answer is paired - no code' 'Green'
                if (((@(Get-ChatqPairChannels $cfg)) -join ',') -cne 'join') {
                    & $say 'ntfy or your command carries the pairing alert too, so a pairing still asks for its code' 'Yellow'
                }
            }
            else { & $say "pairing: the phone's code is confirmed here" 'Green' }
        }
        if ($null -ne $liveOn) {
            Set-ChatqProp $cfg 'liveAlerts' ([bool]$liveOn)
            $changed = $true
            $what = if ($liveOn) { "chats you run yourself: the phone hears when one waits on you or finishes while you are away" } else { 'chats you run yourself: no phone alerts - only what chatq runs' }
            & $say $what 'Green'
        }
        if ($null -ne $events) {
            if ($events -eq 'all') {
                if ($cfg.PSObject.Properties['phoneEvents']) { $cfg.PSObject.Properties.Remove('phoneEvents') }
                & $say 'the phone gets every alert' 'Green'
            }
            else {
                Set-ChatqProp $cfg 'phoneEvents' @($events)
                & $say "the phone gets: $($events -join ', ') (and tests and replies)" 'Green'
            }
            $changed = $true
        }
        if ($ch.ContainsKey('ReplyHours') -and ($ch['ReplyHours'] -as [double]) -gt 0) {
            $rp = if ($cfg.PSObject.Properties['reply'] -and $cfg.reply) { $cfg.reply } else { [pscustomobject]@{} }
            Set-ChatqProp $rp 'hours' ([double]$ch['ReplyHours'])
            Set-ChatqProp $cfg 'reply' $rp
            $changed = $true
        }
        if ($maxMode) {
            $rp = if ($cfg.PSObject.Properties['reply'] -and $cfg.reply) { $cfg.reply } else { [pscustomobject]@{} }
            Set-ChatqProp $rp 'maxMode' $maxMode
            Set-ChatqProp $cfg 'reply' $rp
            $changed = $true
            & $say $(if ($maxMode -eq $script:ChatqKeepMode) { "a reply runs a job in the chat's own mode" } else { "a reply runs a job in $maxMode at most" }) 'Green'
        }
        if ($null -ne $page) {
            $rp = if ($cfg.PSObject.Properties['reply'] -and $cfg.reply) { $cfg.reply } else { [pscustomobject]@{} }
            $wasPage = (Get-ChatqReplyConfig $cfg).Page
            if ($page) { Set-ChatqProp $rp 'page' $page }
            elseif ($rp.PSObject.Properties['page']) { $rp.PSObject.Properties.Remove('page') }
            Set-ChatqProp $cfg 'reply' $rp
            $changed = $true
            $nowPage = if ($page) { $page } else { $script:ChatqReplyPage }
            & $say "the reply page: $nowPage" 'Green'
            # the phone keeps its key with the page it paired on: a page on
            # another origin has none, so the phone pairs again there
            $origin = { param($u) $x = $null; if ([Uri]::TryCreate([string]$u, [UriKind]::Absolute, [ref]$x)) { $x.GetLeftPart([UriPartial]::Authority).ToLowerInvariant() } else { '' } }
            $rcp = Get-ChatqReplyConfig $cfg
            if ($rcp.Paired -and (& $origin $wasPage) -ne (& $origin $nowPage)) {
                & $say 'a page on another site has no key for the phone - pair it again there (chatnotify -Pair)' 'Yellow'
            }
        }
        if (Set-ChatqDownChanges $cfg $downCh $say) { $changed = $true }
        # Replies switched on or off: where polling got to is reset either way,
        # so nothing sent to the topic while they were off is ever run. Off also
        # shuts the window and forgets every alert out there (see
        # Reset-ChatqReplyCursor); on again leaves the window shut until the
        # next alert that can be answered opens it.
        $flipped = $false
        if ($reply) {
            $rp = if ($cfg.PSObject.Properties['reply'] -and $cfg.reply) { $cfg.reply } else { [pscustomobject]@{} }
            $was = [bool]($rp.PSObject.Properties['on'] -and $rp.on -eq $true)
            $nowOn = $reply -ne 'off'
            Set-ChatqProp $rp 'on' $nowOn
            Set-ChatqProp $cfg 'reply' $rp
            $changed = $true
            $flipped = $was -ne $nowOn
            $rc = Get-ChatqReplyConfig $cfg
            if ($reply -eq 'on') {
                if ($rc.Paired) { & $say "replies from the phone on $d tap an alert, type the next prompt $d it goes sealed through ntfy.sh" 'Green' }
                else {
                    & $say 'replies from the phone on - no phone is paired yet' 'Green'
                    $needsPair = -not $rc.PairUntil
                }
                if (-not (Test-ChatqPhoneChannel $cfg)) { & $say 'a reply needs an alert to tap - set up Join first (chatnotify -Setup, or -ApiKey)' 'Yellow' 'reply-no-channel' }
            }
            elseif ($reply -eq 'off') { & $say 'replies from the phone off - the phone stays paired, the alerts out there stop working; -Reply on picks it up again' 'DarkGray' }
        }
        if (Set-ChatqNotifyExtras $cfg $extras $msgs) { $changed = $true }
        if ($permitCh.Any) {
            foreach ($m in @(Set-ChatqPermitChanges $cfg $permitCh)) { & $say $m.Text $m.Color $m.Code }
            $changed = $true
        }
        if ($changed) { & $save }
    }
    finally { Unlock-ChatqConfig }
    Complete-ChatqNotifyExtras $extras $msgs
    if ($askCh.Any) {
        foreach ($m in @(Set-ChatqAskChanges $askCh)) { & $say $m.Text $m.Color $m.Code }
        $cfg = Get-ChatqConfig
        $changed = $true
    }
    if ($null -ne $permitCh.Chats -or $null -ne $permitCh.In) {
        if ($null -ne $permitCh.Chats) { foreach ($m in @(Set-ChatqPermitChats $permitCh.Chats)) { & $say $m.Text $m.Color $m.Code } }
        foreach ($m in @(Sync-ChatqPermitCliHooks)) { & $say $m.Text $m.Color $m.Code }
        $cfg = Get-ChatqConfig
        $changed = $true
    }
    if ($reply -in 'on', 'off' -and ($flipped -or $reply -eq 'off')) {
        try { Reset-ChatqReplyCursor -Close:($reply -eq 'off') }
        catch { & $say "could not reset data/replies.json: $($_.Exception.Message)" 'Yellow' }
    }
    # listening all the time begins, or ends, with the setting that says so
    if ($changed) { Update-ChatqReplyStanding $downCh $cfg }
    if ($reply -eq 'renew') {
        $pr = Start-ChatqReplyPairing
        if ($pr.Error) { & $say "pairing: $($pr.Error)" 'Yellow' }
        else {
            $then = if ($pr.Trusted) { 'then Pair - it went through Join alone, so that pairs it' } else { 'then confirm its code here (chatnotify -Confirm <code>)' }
            & $say "pairing alert sent $d tap it on the phone by $($pr.Until.ToString('HH:mm')), $then $d the phone's pairing with this PC stops working now; its pairings with other PCs stay" 'Green' }
        $cfg = Get-ChatqConfig
    }
    return (& $out $null)
}

#endregion

#region phone: pairing -----------------------------------------------------------

function Get-ChatqPairLink {
    # The pairing push's link: where to post, the pairing's id and the public
    # key. The one link that carries the topic - which is no secret on its
    # own: without the phone's key nothing posted there does anything.
    # -JoinOnly: j=1, the page's word that the PC pairs by itself (a guess
    # that only changes the page's wording - the PC trusts what was sent).
    # s is the relay (reply.relay) when there is one: the page talks to it for
    # everything; the PC's own poll and sends stay on Server.
    param($Rc, [string]$PairId, [byte[]]$Modulus, [byte[]]$Exponent, [switch]$JoinOnly)
    $h = [string][Environment]::MachineName
    if ($h.Length -gt 30) { $h = $h.Substring(0, 30) }
    $s = if ($Rc.PSObject.Properties['Relay'] -and $Rc.Relay) { $Rc.Relay } else { $Rc.Server }
    $q = [ordered]@{
        v = '2'; m = 'pair'; s = $s; t = $Rc.Topic; a = $PairId
        n = (ConvertTo-ChatqB64Url $Modulus); x = (ConvertTo-ChatqB64Url $Exponent); h = $h
    }
    if ($JoinOnly) { $q['j'] = '1' }
    return $Rc.Page + '#' + (($q.GetEnumerator() | ForEach-Object { $_.Key + '=' + (ConvertTo-ChatqUriPart $_.Value) }) -join '&')
}

# Deferred: DEFERRED.md "A reply with no tap in the browser"
function Start-ChatqReplyPairing {
    <#
    Pair a phone, afresh: a new RSA key pair, a new reply topic (so nothing
    aimed at the old one is read again), and this PC's old key removed at
    once, so the phone's pairing with this PC - or whoever held its key -
    stops working now. A phone paired with other PCs keeps those pairings:
    the page holds one per PC, and only this PC's is replaced. Then the pairing push goes out through the phone channels; a tap on
    it lets that phone pick its own key and send it back sealed to the public
    key. The watcher listens 15 minutes for the answer, and each answer
    waits as a candidate until one is confirmed by its code (see
    Confirm-ChatqPairCandidate). Used by the setup window's helper, and by
    chatnotify -Pair (and -Reply renew, and -Reply on with nothing paired),
    each only where chatqd's `pair` does not do it (Start-ChatqPairing,
    native/SPEC.md "The pair verb"). Returns
    @{ Error; Sent; Until; Trusted }; any Error means no pairing alert is
    out. Trusted: reply.trustJoin is on and the link went through Join
    alone, so the first answer pairs with no code (reply.pairing.joinOnly,
    Confirm-ChatqTrustedPairing).

    -Qr: no push - the link is made into a QR code for the phone's camera
    (New-ChatqQrCode), returned as Qr beside Link, and Shown is true where
    Sent would be. It is never Join-only, whatever reply.trustJoin says: a
    screen is seen by more than the phone, so the code always decides
    (reply.pairing.qr marks it, for the status line). The watcher is
    started here, as an alert would have.
    #>
    param([switch]$Quick, [switch]$Qr)
    Set-StrictMode -Off
    $fail = { param($e, $c) [pscustomobject]@{ Error = $e; Code = $c; Sent = $false; Shown = $false; Until = $null; Trusted = $false } }
    $cfg = Get-ChatqConfig
    # Refused before anything changes: a push that cannot carry the link -
    # ntfy over plain http drops it - arrives as a notification that opens
    # nothing, while the phone paired before would already be cut off.
    if (-not (Test-ChatqLinkChannel $cfg -NoPush)) {
        return (& $fail 'no phone channel can carry the pairing link - set up Join, ntfy on an https server, or a command given the link (chatnotify -CommandLinks on)' 'no-link-channel')
    }
    $joinPlan = [bool](-not $Qr -and (Get-ChatqReplyConfig $cfg).TrustJoin -and ((@(Get-ChatqPairChannels $cfg)) -join ',') -ceq 'join')
    try {
        $rsa = New-ChatqRsa 2048
        try { $kp = $rsa.ExportParameters($true) } finally { $rsa.Dispose() }
    }
    catch { return (& $fail "could not make a key pair: $($_.Exception.Message)" 'keypair') }
    $b64 = { param($x) [Convert]::ToBase64String($x) }
    $priv = [ordered]@{
        Modulus = & $b64 $kp.Modulus; Exponent = & $b64 $kp.Exponent; D = & $b64 $kp.D; P = & $b64 $kp.P; Q = & $b64 $kp.Q
        DP = & $b64 $kp.DP; DQ = & $b64 $kp.DQ; InverseQ = & $b64 $kp.InverseQ
    } | ConvertTo-Json -Compress
    $pairId = New-ChatqRandomName 10
    $until = (Get-Date).AddMinutes(15)
    # data/replies.json first, and config.json only once that worked: a
    # pairing nobody would listen for is worse than none. Every link out
    # there is dead now, and where polling got to in the old topic means
    # nothing in the new one. The window is the pairing's 15 minutes, not
    # what the old alerts had left: none of them can be answered any more,
    # and the "paired" push that ends a pairing opens a full one.
    $reset = {
        param($st)
        $st.alerts = @{}
        $st.refused = @{}
        $st.pairCandidates = @()
        $st.lastId = $null
        $st.since = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 60
        $st.openUntil = $until.ToUniversalTime().ToString('o')
    }
    try { $null = Use-ChatqReplyState $reset }
    catch {
        # A file that is there but cannot be read - NULs after a power cut -
        # would otherwise wedge replies for good. A new topic and a new key
        # make every nonce and alert in it meaningless, so here, and only
        # here, it is put aside and a fresh one written.
        $why = $_.Exception.Message
        $bad = "$($script:ChatqReplyPath).bad"
        $moved = $false
        if ((Test-Path -LiteralPath $script:ChatqReplyPath) -and $why -like '*could not be read*') {
            try { Move-Item -LiteralPath $script:ChatqReplyPath -Destination $bad -Force; $moved = $true } catch { $why = $_.Exception.Message }
        }
        if (-not $moved) { return (& $fail "data/replies.json could not be reset - $why" 'replies-reset') }
        Write-ChatqReplyLog "pairing: data/replies.json could not be read - put aside as replies.json.bad"
        try { $null = Use-ChatqReplyState $reset }
        catch { return (& $fail "data/replies.json could not be written - $($_.Exception.Message)" 'replies-write') }
    }
    # read again under config.json's lock (Lock-ChatqConfig): what the setup
    # window or chatnotify saved since the check above stays
    try {
        Lock-ChatqConfig
        try {
            $cfg = Get-ChatqConfig
            $rp = if ($cfg.PSObject.Properties['reply'] -and $cfg.reply) { $cfg.reply } else { [pscustomobject]@{} }
            foreach ($k in 'key', 'phone', 'pairedAt', 'pairedRelay') { if ($rp.PSObject.Properties[$k]) { $rp.PSObject.Properties.Remove($k) } }
            Set-ChatqProp $rp 'topic' ([pscustomobject](Protect-ChatqSecret ('chatq-' + (New-ChatqRandomName 24))))
            $pobj = [pscustomobject]@{ id = $pairId; key = [pscustomobject](Protect-ChatqSecret $priv); expires = $until.ToUniversalTime().ToString('o') }
            # the relay this pairing's link carries, for reply.pairedRelay
            Set-ChatqProp $pobj 'relay' ([string](ConvertTo-ChatqRelayUrl $rp.relay))
            if ($Qr) { Set-ChatqProp $pobj 'qr' $true }
            Set-ChatqProp $rp 'pairing' $pobj
            Set-ChatqProp $rp 'on' $true
            Set-ChatqProp $cfg 'reply' $rp
            # a pairing afresh: the old phone's push goes with its key
            $null = Clear-ChatqPushSubs $cfg
            Save-ChatqConfig $cfg
        }
        finally { Unlock-ChatqConfig }
    }
    catch { return (& $fail "could not save config.json: $($_.Exception.Message)" 'config-save') }
    $rc = Get-ChatqReplyConfig (Get-ChatqConfig)
    $link = Get-ChatqPairLink $rc $pairId $kp.Modulus $kp.Exponent -JoinOnly:$joinPlan
    Write-ChatqReplyLog "pairing started (until $($until.ToString('HH:mm')))"
    $sent = $false
    $qrErr = $null
    if ($Qr) {
        $qrCode = $null
        try { $qrCode = New-ChatqQrCode $link }
        catch { $qrErr = "could not make the QR code: $($_.Exception.Message)" }
        if ($qrCode) {
            Write-ChatqReplyLog "pairing link shown as a QR code (version $($qrCode.Version))"
            # no alert is sent, so nothing else starts the watcher that reads the answer
            # (a failed start must not lose the code: the old key is gone already,
            # and chatqd or a later watcher still picks the pairing up)
            try { if ($env:CHATQ_WATCHER -ne '1' -and -not (Test-ChatqWatcherAlive)) { [void](Start-ChatqWatcherProcess) } } catch {}
            return [pscustomobject]@{ Error = $null; Sent = $false; Shown = $true; Until = $until; Trusted = $false; Link = $link; Qr = $qrCode; Code = $null }
        }
    }
    else { $sent = Send-ChatqAlert 'pair' 'tap to let this phone answer chatq alerts - within 15 min' 2 -Loud -PairLink $link -Quick:$Quick }
    if ($sent) {
        # what pairs at once is what the push was tried on, not the guess
        # behind j=1. The mark is written under the lock, only for this
        # pairing and only while the switch is still on.
        $trusted = $joinPlan -and ((@($script:ChatqLastPairVia)) -join ',') -ceq 'join'
        if ($trusted) {
            $marked = $false
            try {
                Lock-ChatqConfig
                try {
                    $c3 = Get-ChatqConfig
                    $r3 = if ($c3.PSObject.Properties['reply']) { $c3.reply } else { $null }
                    if ($r3 -and $r3.pairing -and [string]$r3.pairing.id -ceq $pairId -and $r3.PSObject.Properties['trustJoin'] -and $r3.trustJoin -eq $true) {
                        Set-ChatqProp $r3.pairing 'joinOnly' $true
                        Save-ChatqConfig $c3
                        $marked = $true
                    }
                }
                finally { Unlock-ChatqConfig }
            }
            catch { Write-ChatqReplyLog "pairing: could not mark it Join-only - $($_.Exception.Message)" }
            if (-not $marked) { $trusted = $false; Write-ChatqReplyLog 'pairing: not marked Join-only - the code flow stays' }
        }
        if ($trusted) {
            Write-ChatqReplyLog 'pairing alert went through Join alone - the first answer pairs (reply.trustJoin)'
            # an answer that came while Join was still retrying: with
            # chatqd a batch with no candidate never wakes PowerShell. The
            # pairing push's report stays for the caller.
            $rep = $script:ChatqAlertReport
            $null = Confirm-ChatqTrustedPairing
            $script:ChatqAlertReport = $rep
        }
        return [pscustomobject]@{ Error = $null; Code = $null; Sent = $true; Shown = $false; Until = $until; Trusted = $trusted }
    }
    $err = if ($qrErr) { $qrErr } elseif ($script:ChatqLastAlertError) { [string]$script:ChatqLastAlertError } else { 'the pairing alert was not sent' }
    # No push, no pairing: nothing is left waiting for a tap on an alert
    # that never came. The old key stays gone - pairing was asked for
    # because it should stop working, and that holds whatever the network did.
    try {
        Lock-ChatqConfig
        try {
            $c2 = Get-ChatqConfig
            if ($c2.PSObject.Properties['reply'] -and $c2.reply -and $c2.reply.pairing -and [string]$c2.reply.pairing.id -ceq $pairId) {
                $c2.reply.PSObject.Properties.Remove('pairing')
                Save-ChatqConfig $c2
            }
        }
        finally { Unlock-ChatqConfig }
    }
    catch {}
    Write-ChatqReplyLog $(if ($Qr) { "pairing QR code not made - $err" } else { "pairing alert not sent - $err" })
    return [pscustomobject]@{ Error = $err; Code = $(if ($qrErr) { 'qr' } else { 'not-sent' }); Sent = $false; Shown = $false; Until = $null; Trusted = $false }
}

function Test-ChatqLinkChannel {
    # Can any phone channel carry a link a tap opens? Join always can; ntfy
    # only over https (Send-ChatqNtfy leaves the link out otherwise); your
    # command when it is given the link (Test-ChatqCommandLinks); Web Push
    # can too, but not the pairing link (-NoPush): pairing drops its phones.
    param($Cfg, [switch]$NoPush)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    if (-not $NoPush -and (Test-ChatqPushReady $Cfg)) { return $true }
    if ($Cfg.PSObject.Properties['join'] -and $Cfg.join -and $Cfg.join.apiKey -and $Cfg.join.device) { return $true }
    if (Test-ChatqCommandLinks $Cfg) { return $true }
    if ($Cfg.PSObject.Properties['ntfy'] -and $Cfg.ntfy -and $Cfg.ntfy.topic) {
        $server = if ($Cfg.ntfy.server) { [string]$Cfg.ntfy.server } else { 'https://ntfy.sh' }
        return ($server -match '^https://')
    }
    return $false
}

function Get-ChatqPairChannels {
    # Which channels a pairing push's link will go through, by the rules
    # Send-ChatqAlert's loop applies: 'join', 'ntfy' (not over plain http),
    # 'command' (Test-ChatqCommandLinks). A guess for the page's j=1; what
    # pairs at once is what Send-ChatqAlert recorded ($script:ChatqLastPairVia).
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $via = @()
    if ($Cfg.PSObject.Properties['join'] -and $Cfg.join) { $via += 'join' }
    if ($Cfg.PSObject.Properties['ntfy'] -and $Cfg.ntfy -and -not ($Cfg.ntfy.server -and ([string]$Cfg.ntfy.server) -notmatch '^https://')) { $via += 'ntfy' }
    if (Test-ChatqCommandLinks $Cfg) { $via += 'command' }
    return $via
}

function Test-ChatqPhoneChannel {
    # Is any phone channel set up at all: Join, ntfy, Web Push, or your command when
    # it carries the reply link and so goes where they go (Send-ChatqAlert)
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    return [bool](($Cfg.PSObject.Properties['join'] -and $Cfg.join) -or ($Cfg.PSObject.Properties['ntfy'] -and $Cfg.ntfy) -or (Test-ChatqPushReady $Cfg) -or (Test-ChatqCommandLinks $Cfg))
}

function Get-ChatqPairKey {
    # the open pairing's private key (the JSON Unprotect-ChatqPairMessage
    # takes), or $null: no pairing open, or DPAPI cannot open it here
    param($Rc)
    if (-not $Rc.PairId) { return $null }
    $cfg = Get-ChatqConfig
    $rp = if ($cfg.PSObject.Properties['reply']) { $cfg.reply } else { $null }
    if (-not ($rp -and $rp.pairing -and [string]$rp.pairing.id -ceq $Rc.PairId -and $rp.pairing.key)) { return $null }
    return (Unprotect-ChatqSecret $rp.pairing.key)
}

function Receive-ChatqPairing {
    <#
    The phone's answer to a pairing push - or anyone's: the public key it is
    sealed to went out in a push others may read. So it pairs nothing. One
    for the pairing that is waiting (its id, unexpired), sent in the last 20
    minutes and holding a 32-byte key becomes a candidate in replies.json,
    with its code; the phone shows the same code, and the user confirms the
    one that matches (Confirm-ChatqPairCandidate). No push goes out and
    nothing changes in config.json. The same key sent twice is one
    candidate; five at most per pairing, a sixth refused (the five waiting
    stay, so a flood after the real phone's answer cannot evict it; junk
    sent BEFORE it fills the five and it is refused, logged at the PC). -Opened is
    what Unprotect-ChatqPairMessage made of it already. Returns $null,
    'unsaved' when replies.json could not be written (the message is left
    to come back on the next poll; also $null for a sixth answer, refused),
    or @{ Act = 'pair'; Code; Label }.
    #>
    param($Rc, [string]$Id, [string]$Message, $Opened)
    $tag = "$($Rc.Topic)|$Id"
    $mark = {
        try { $null = Use-ChatqReplyState { param($st) $st.lastId = $Id; $st.lastPolledAt = Get-ChatqStamp } $Rc.Hours; $script:ChatqReplyHandled[$tag] = $true }
        catch { Write-ChatqReplyLog "could not save where polling got to: $($_.Exception.Message)"; 'unsaved' }
    }
    $v = $Opened
    if (-not $v) {
        $keyJson = Get-ChatqPairKey $Rc
        if ($Rc.PairId -and -not $keyJson) { Write-ChatqReplyJunk 'pairing' "pairing $Id refused - the pairing key cannot be read here"; return (& $mark) }
        $v = Unprotect-ChatqPairMessage $Message $keyJson $Rc.PairId
    }
    if (-not $v.Ok) { Write-ChatqReplyJunk 'pairing' "pairing $Id refused - $($v.Error)"; return (& $mark) }
    $pl = $v.Payload
    $d = ConvertFrom-ChatqB64Url ([string]$pl.d)
    $ts = $pl.ts -as [double]
    $age = if ($null -ne $ts) { ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - $ts) / 1000 } else { $null }
    $fail = if ($null -eq $d -or $d.Length -ne 32) { 'the key is not 32 bytes' }
    elseif ($null -eq $age) { 'no time in it' }
    # -as, not a cast: an age past [int] (a ts of 1e300) threw, and the
    # message was never marked - it is refused with no number, as chatqd does
    elseif ($age -gt 1200) { "sent $($age -as [int]) s ago" }
    elseif ($age -lt -1200) { "$((-$age) -as [int]) s ahead" }
    if ($fail) { Write-ChatqReplyJunk 'pairing answer' "pairing $Id refused - $fail"; return (& $mark) }
    # a label for status lines: no control or format characters (a bidi
    # override would make a stranger's label read as yours), 40 at most
    $label = ([string]$pl.label) -replace '[\p{Cc}\p{Cf}]', ''
    $label = $label.Trim()
    $label = Limit-ChatqText $label 40
    if (-not $label) { $label = 'a phone' }
    $code = Get-ChatqPairCode $d -Spaced
    $dText = ConvertTo-ChatqB64Url $d
    $cand = @{
        id = (New-ChatqRandomName 6); pid = $Rc.PairId; d = (Protect-ChatqSecret $dText); label = $label; code = $code
        at = (Get-ChatqStamp); expires = $Rc.PairUntil.ToUniversalTime().ToString('o')
    }
    $pairId = $Rc.PairId
    try {
        $added = Use-ChatqReplyState {
            param($st)
            $st.lastId = $Id
            $st.lastPolledAt = Get-ChatqStamp
            $mine = @($st.pairCandidates | Where-Object { $_ -and [string]$_.pid -ceq $pairId })
            # the same key again - the page's answer posted twice, or copied
            # off the topic and posted again - is not a second candidate:
            # two with one code could never be told apart
            $again = @($mine | Where-Object { $_.code -eq $code -and (Unprotect-ChatqSecret $_.d) -ceq $dText })
            if ($again.Count) { return $false }
            # five wait, and a sixth is refused, not let in over the oldest:
            # five junk answers after the real phone's would evict it. The
            # ones already waiting stay for the user to confirm or for a
            # new pairing to clear. The cost: junk BEFORE the real answer
            # fills the five and the real one is refused (logged below)
            if ($mine.Count -ge 5) { return 'full' }
            $st.pairCandidates = @(@($mine) + @($cand))
            return $true
        } $Rc.Hours
    }
    catch {
        Write-ChatqReplyLog "pairing $Id not taken - the reply state could not be saved: $($_.Exception.Message)"
        return 'unsaved'
    }
    $script:ChatqReplyHandled[$tag] = $true
    if ('full' -ceq $added) { Write-ChatqReplyLog "pairing answer from $label, code $code, refused - five answers are already waiting to be confirmed (chatnotify -Pair starts a new pairing)"; return $null }
    if ($added) { Write-ChatqReplyLog "pairing answer from $label, code $code" }
    else { Write-ChatqReplyLog "pairing answer from $label again, code $code - already waiting to be confirmed" }
    return [pscustomobject]@{ Act = 'pair'; Code = $code; Label = $label; Feedback = $null; Job = $null }
}

function Get-ChatqPairCandidates {
    <#
    The answers to the pairing that is waiting, oldest first, as
    @(@{ Id; Label; Code; Digits; At }) - Code as shown ("123 456"), Digits
    without the space. None once the pairing has ended or run out. Cheap and
    never throws: the setup dialog asks every second or two.
    #>
    param($Cfg)
    try {
        if (-not $Cfg) { $Cfg = Get-ChatqConfig }
        $rp = if ($Cfg.PSObject.Properties['reply']) { $Cfg.reply } else { $null }
        if (-not ($rp -and $rp.pairing -and $rp.pairing.id)) { return @() }
        $x = ConvertTo-ChatqDate $rp.pairing.expires
        if (-not ($x -and $x -gt (Get-Date))) { return @() }
        $pairId = [string]$rp.pairing.id
        $st = Get-ChatqReplyState
        return @(foreach ($c in @($st.pairCandidates)) {
                if (-not $c -or [string]$c.pid -cne $pairId) { continue }
                [pscustomobject]@{
                    Id = [string]$c.id; Label = [string]$c.label; Code = [string]$c.code
                    Digits = ([string]$c.code) -replace '\D', ''; At = (ConvertTo-ChatqDate $c.at)
                }
            })
    }
    catch { return @() }
}

function Confirm-ChatqPairCandidate {
    <#
    Pair the phone whose answer has this code (-Code, six digits, spaces and
    the like ignored) or this candidate id (-Id): exactly one answer to the
    pairing still waiting must match. Its key goes into config.json first -
    if that save fails nothing else changes - then the pairing, its
    candidates, every alert and where polling got to are dropped in
    replies.json, and a push says it worked (itself an alert with a link, so
    "Send a test reply" can follow at once). Returns @{ Error; Label; Sent }.
    #>
    param([string]$Code, [string]$Id, [switch]$Quick)
    Set-StrictMode -Off
    $fail = { param($e, $c) [pscustomobject]@{ Error = $e; Code = $c; Label = $null; Sent = $false } }
    $digits = ([string]$Code) -replace '\D', ''
    if (-not $Id -and $digits.Length -ne 6) { return (& $fail 'the code is six digits, as the phone shows it' 'bad-code') }
    $cfg = Get-ChatqConfig
    $rp = if ($cfg.PSObject.Properties['reply']) { $cfg.reply } else { $null }
    $pairing = if ($rp) { $rp.pairing } else { $null }
    $x = if ($pairing) { ConvertTo-ChatqDate $pairing.expires } else { $null }
    if (-not ($pairing -and $pairing.id -and $x -and $x -gt (Get-Date))) { return (& $fail 'no pairing is waiting - chatnotify -Pair starts one' 'no-pairing') }
    $pairId = [string]$pairing.id
    $st = $null
    try { $st = Get-ChatqReplyState } catch { return (& $fail "data/replies.json could not be read - $($_.Exception.Message)" 'replies-read') }
    $mine = @(@($st.pairCandidates) | Where-Object { $_ -and [string]$_.pid -ceq $pairId })
    $hits = @(if ($Id) { $mine | Where-Object { [string]$_.id -ceq $Id } } else { $mine | Where-Object { (([string]$_.code) -replace '\D', '') -eq $digits } })
    if (-not $hits.Count) {
        $what = if ($Id) { "no answer $Id" } else { "no answer with the code $($digits.Substring(0, 3)) $($digits.Substring(3))" }
        return (& $fail "$what to this pairing - $(if ($mine.Count) { "$($mine.Count) waiting, none with it" } else { 'none has come in yet' })" 'no-answer')
    }
    # two with one code: one of them is not the phone in your hand, and
    # which cannot be told - so neither
    if ($hits.Count -gt 1) { return (& $fail "$($hits.Count) answers have that code - pair again (chatnotify -Pair)" 'same-code') }
    $c = $hits[0]
    $dText = Unprotect-ChatqSecret $c.d
    $d = if ($dText) { ConvertFrom-ChatqB64Url $dText } else { $null }
    if ($null -eq $d -or $d.Length -ne 32) { return (& $fail 'that answer''s key cannot be read here - pair again' 'key-unreadable') }
    $label = [string]$c.label
    # config.json read again, changed and saved under its lock
    # (Lock-ChatqConfig): a Save in the setup dialog landing in the same
    # instant waits, then reads the file with the key in it - it no longer
    # puts back the one it read before, key-less. The pairing must still be
    # this one: another started meanwhile has candidates of its own.
    $gone = $false
    try {
        Lock-ChatqConfig
        try {
            $cfg = Get-ChatqConfig
            $rp = if ($cfg.PSObject.Properties['reply']) { $cfg.reply } else { $null }
            if (-not ($rp -and $rp.pairing -and [string]$rp.pairing.id -ceq $pairId)) { $gone = $true }
            else {
                Set-ChatqProp $rp 'key' ([pscustomobject](Protect-ChatqSecret $dText))
                Set-ChatqProp $rp 'phone' $label
                Set-ChatqProp $rp 'pairedAt' (Get-ChatqStamp)
                if ($rp.pairing.PSObject.Properties['relay']) { Set-ChatqProp $rp 'pairedRelay' ([string]$rp.pairing.relay) }
                elseif ($rp.PSObject.Properties['pairedRelay']) { $rp.PSObject.Properties.Remove('pairedRelay') }
                $rp.PSObject.Properties.Remove('pairing')
                Save-ChatqConfig $cfg
            }
        }
        finally { Unlock-ChatqConfig }
    }
    catch { return (& $fail "config.json could not be saved - $($_.Exception.Message)" 'config-save') }
    if ($gone) { return (& $fail 'that pairing was replaced meanwhile - confirm the code the new one shows' 'replaced') }
    # Every link from before is dead (it was sealed for no key at all), and
    # polling starts over a minute back. A save that fails here leaves the
    # phone paired all the same: the candidates belong to a pairing that is
    # gone, and the alerts' links were never answerable.
    try {
        $null = Use-ChatqReplyState {
            param($s)
            $s.pairCandidates = @()
            $s.alerts = @{}
            $s.refused = @{}
            $s.lastId = $null
            $s.since = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 60
        }
    }
    catch { Write-ChatqReplyLog "paired, but data/replies.json was not reset: $($_.Exception.Message)" }
    # reply.listen always: the new phone's board is listened for from now
    $null = Start-ChatqReplyStanding
    Write-ChatqReplyLog "paired with $label, code $($c.code)"
    $sent = Send-ChatqAlert 'reply' "paired - $label. Tap an alert to answer it." 1 -Loud -Quick:$Quick
    return [pscustomobject]@{ Error = $null; Code = $null; Label = $label; Sent = [bool]$sent }
}

function Confirm-ChatqTrustedPairing {
    <#
    reply.trustJoin: the pairing alert went through Join alone
    (Get-ChatqReplyConfig PairTrusted), so its first answer - the oldest
    candidate - is paired with no code, through Confirm-ChatqPairCandidate:
    the key, the reset, the standing and the "paired" push are as for a
    code. If that fails the pairing drops back to the code flow. Returns
    $null when nothing is trusted or nothing is waiting, else Confirm's
    result. Never throws; -Quick as for Confirm-ChatqPairCandidate.
    #>
    param([switch]$Quick)
    try {
        $cfg = Get-ChatqConfig
        $rc = Get-ChatqReplyConfig $cfg
        if (-not $rc.PairTrusted) { return $null }
        $first = @(Get-ChatqPairCandidates $cfg)[0]
        if (-not $first) { return $null }
        Write-ChatqReplyLog "pairing answer from $($first.Label) taken at once - the pairing alert went through Join alone"
        $cr = Confirm-ChatqPairCandidate -Id $first.Id -Quick:$Quick
        if ($cr.Error) {
            Write-ChatqReplyLog "pairing answer from $($first.Label) not taken at once - $($cr.Error); confirm its code instead (chatnotify -Confirm $($first.Digits))"
            try {
                Lock-ChatqConfig
                try {
                    $c2 = Get-ChatqConfig
                    $r2 = if ($c2.PSObject.Properties['reply']) { $c2.reply } else { $null }
                    if ($r2 -and $r2.pairing -and [string]$r2.pairing.id -ceq $rc.PairId -and $r2.pairing.PSObject.Properties['joinOnly']) {
                        $r2.pairing.PSObject.Properties.Remove('joinOnly')
                        Save-ChatqConfig $c2
                    }
                }
                finally { Unlock-ChatqConfig }
            }
            catch {}
        }
        return $cr
    }
    catch {
        try { Write-ChatqReplyLog "trusted pairing failed - $($_.Exception.Message)" } catch {}
        return $null
    }
}

# Forget and Cancel (chatnotify -Forget, -CancelPair; the setup window's ops
# forget and cancel). Lock order, as Set-ChatqNotifyConfig and
# Start-ChatqReplyPairing keep it: config.json's lock (Lock-ChatqConfig) is
# taken, read, edited, saved and released first; only then replies.json
# (Use-ChatqReplyState), only then any reset. No two locks are ever held at
# once, and nothing that resets, sends or waits runs inside config.json's.

function Stop-ChatqReplyPairing {
    <#
    Cancel the pairing that waits: reply.pairing goes from config.json, so
    its link and QR code stop working now, and its candidates from
    replies.json - and the reply window shut when no phone is paired
    (nothing can be answered: the old key went when the pairing started).
    A phone that is paired stays. Never throws. Returns @{ Error; Code; Was },
    Was true when a pairing was waiting. The replies.json half is done even
    with no pairing in config.json: a run that ended between the two saves
    left it undone, and only asking again finishes it.
    #>
    Set-StrictMode -Off
    $res = { param($e, $c, $w) [pscustomobject]@{ Error = $e; Code = $c; Was = $w } }
    $was = $false
    $paired = $false
    try {
        Lock-ChatqConfig
        try {
            $cfg = Get-ChatqConfig
            $rp = if ($cfg.PSObject.Properties['reply']) { $cfg.reply } else { $null }
            $paired = [bool]($rp -and $rp.PSObject.Properties['key'])
            if ($rp -and $rp.PSObject.Properties['pairing']) {
                $x = if ($rp.pairing) { ConvertTo-ChatqDate $rp.pairing.expires } else { $null }
                $was = [bool]($rp.pairing -and $rp.pairing.id -and $x -and $x -gt (Get-Date))
                $rp.PSObject.Properties.Remove('pairing')
                Save-ChatqConfig $cfg
            }
        }
        finally { Unlock-ChatqConfig }
    }
    catch { return (& $res "could not save config.json: $($_.Exception.Message)" 'config-save' $false) }
    try {
        $null = Use-ChatqReplyState {
            param($s)
            $s.pairCandidates = @()
            if (-not $paired) { $s.openUntil = $null }
        }
    }
    catch { return (& $res "data/replies.json could not be written - $($_.Exception.Message)" 'replies-write' $was) }
    if ($was) { Write-ChatqReplyLog 'pairing cancelled' }
    return (& $res $null $null $was)
}

function Remove-ChatqReplyPhone {
    <#
    Forget the phone: reply.key, reply.phone, reply.pairedAt,
    reply.pairedRelay and any reply.pairing go from config.json - this PC stops taking replies from it
    - while reply.on and the topic stay. Then the reply window is shut and
    every alert out there forgotten (Reset-ChatqReplyCursor -Close, which
    also ends listening all the time: with no phone there is nothing to hear;
    reply.listen stays as set, and Confirm-ChatqPairCandidate starts it again
    for the next phone). Never throws. Returns @{ Error; Code; Was }, Was
    true when a phone was paired. The replies.json half is done even with
    nothing left to remove from config.json: a run that ended between the
    two saves left it undone, and only asking again finishes it.
    #>
    Set-StrictMode -Off
    $res = { param($e, $c, $w) [pscustomobject]@{ Error = $e; Code = $c; Was = $w } }
    $was = $false
    $removed = $false
    try {
        Lock-ChatqConfig
        try {
            $cfg = Get-ChatqConfig
            $rp = if ($cfg.PSObject.Properties['reply']) { $cfg.reply } else { $null }
            if ($rp) {
                $was = [bool]$rp.PSObject.Properties['key']
                foreach ($k in 'key', 'phone', 'pairedAt', 'pairedRelay', 'pairing') {
                    if ($rp.PSObject.Properties[$k]) { $rp.PSObject.Properties.Remove($k); $removed = $true }
                }
                if (Clear-ChatqPushSubs $cfg) { $removed = $true }
                if ($removed) { Save-ChatqConfig $cfg }
            }
        }
        finally { Unlock-ChatqConfig }
    }
    catch { return (& $res "could not save config.json: $($_.Exception.Message)" 'config-save' $false) }
    # the answers waiting on a pairing hold the phones' protected keys:
    # Reset-ChatqReplyCursor leaves them, so they go here, as Cancel does
    try {
        $null = Use-ChatqReplyState { param($s) $s.pairCandidates = @() }
        Reset-ChatqReplyCursor -Close
    }
    catch { return (& $res "data/replies.json could not be written - $($_.Exception.Message)" 'replies-write' $was) }
    if ($was) { Write-ChatqReplyLog 'phone forgotten' }
    return (& $res $null $null $was)
}

#endregion

#region phone: the pairing link as a QR code --------------------------------------
# chatnotify -Pair -Qr: the pairing link of Get-ChatqPairLink, drawn in the
# console for the phone's camera instead of sent as a push. A QR encoder of
# our own, since nothing may be downloaded and no Rust crate for it is in the
# tree: byte mode, error correction L (a screen takes no print damage), the
# versions 1 to 20 (858 bytes), a quiet zone of 4. Held to a known encoder's
# symbols bit for bit by tests/fixtures/qr-vector.json (make-qr-vector.py).

# per version 1..20, index 0 unused: error correction codewords per block,
# blocks, all codewords - the data ones are what is left (ISO 18004, level L)
$script:ChatqQrEcc = @(0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28)
$script:ChatqQrBlocks = @(0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8)
$script:ChatqQrRaw = @(0, 26, 44, 70, 100, 134, 172, 196, 242, 292, 346, 404, 466, 532, 581, 655, 733, 815, 901, 991, 1085)
# the centres of the alignment patterns, as the standard's table has them
$script:ChatqQrAlign = @('', '', '6 18', '6 22', '6 26', '6 30', '6 34', '6 22 38', '6 24 42', '6 26 46', '6 28 50', '6 30 54', '6 32 58', '6 34 62',
    '6 26 46 66', '6 26 48 70', '6 26 50 74', '6 30 54 78', '6 30 56 82', '6 30 58 86', '6 34 62 90')
$script:ChatqQrMaxVersion = 20
$script:ChatqQrMaxBytes = 858
# GF(256) with the polynomial 0x11D, for the Reed-Solomon codes
$script:ChatqQrExp = New-Object 'int[]' 512
$script:ChatqQrLog = New-Object 'int[]' 256
$qrX = 1
for ($qrI = 0; $qrI -lt 255; $qrI++) {
    $script:ChatqQrExp[$qrI] = $qrX
    $script:ChatqQrLog[$qrX] = $qrI
    $qrX = $qrX -shl 1
    if ($qrX -band 0x100) { $qrX = $qrX -bxor 0x11D }
}
for ($qrI = 255; $qrI -lt 512; $qrI++) { $script:ChatqQrExp[$qrI] = $script:ChatqQrExp[$qrI - 255] }
Remove-Variable qrX, qrI

# the console seam of Test-ChatqQrConsole (tests): a scriptblock that gives
# @{ Redirected; Width; Height; Wide }, in place of the real console
$script:ChatqQrConsoleSeam = $null

function Get-ChatqQrVersion {
    # The smallest version, 1 to 20, that holds this many bytes at error
    # correction L; 0 when none does.
    param([int]$Length)
    for ($v = 1; $v -le $script:ChatqQrMaxVersion; $v++) {
        $data = $script:ChatqQrRaw[$v] - $script:ChatqQrEcc[$v] * $script:ChatqQrBlocks[$v]
        $count = if ($v -le 9) { 8 } else { 16 }
        if ($Length -le [math]::Floor(($data * 8 - 4 - $count) / 8)) { return $v }
    }
    return 0
}

function Get-ChatqQrPenalty {
    # The ISO 18004 mask penalty of a symbol (-Modules: row by row, 1 dark),
    # format bits drawn: N1 3 per run of 5 or more, plus 1 for each module
    # past 5; N2 3 per 2x2 block of one colour; N3 40 per 10111010000 or
    # 00001011101 in a row or a column - inside the symbol, nothing assumed
    # beyond its edge; N4 10 per 5 points of dark's share off 50%.
    param([byte[]]$Modules, [int]$Size)
    Set-StrictMode -Off
    $n = $Size
    $np = $n + 1
    $rowc = New-Object 'char[]' ($n * $np)
    $colc = New-Object 'char[]' ($n * $np)
    $dark = 0
    $p = 0
    for ($y = 0; $y -lt $n; $y++) {
        $rowc[$y * $np + $n] = '|'
        $colc[$y * $np + $n] = '|'
        $yn = $y * $n
        for ($x = 0; $x -lt $n; $x++) {
            $v = $Modules[$yn + $x]
            $dark += $v
            $ch = [char](48 + $v)
            $rowc[$y * $np + $x] = $ch
            $colc[$x * $np + $y] = $ch
            if ($x -lt $n - 1 -and $y -lt $n - 1 -and $Modules[$yn + $x + 1] -eq $v -and $Modules[$yn + $n + $x] -eq $v -and $Modules[$yn + $n + $x + 1] -eq $v) { $p += 3 }
        }
    }
    $s = [string]::new($rowc) + [string]::new($colc)
    foreach ($m in [regex]::Matches($s, '0{5,}|1{5,}')) { $p += $m.Length - 2 }
    $p += 40 * [regex]::Matches($s, '(?=10111010000|00001011101)').Count
    $total = $n * $n
    $p += 10 * [int][math]::Floor([math]::Abs($dark * 20 - $total * 10) / $total)
    return $p
}

function New-ChatqQrCode {
    <#
    The text as a QR code: UTF-8 bytes, byte mode, error correction L, the
    smallest version that holds it. Returns @{ Version; Mask; Size; Modules }
    - Modules row by row, a byte per module, 1 dark. -Mask 0..7 forces a
    mask (the test vectors); otherwise the one with the lowest penalty
    (Get-ChatqQrPenalty), the lowest number on a tie. Throws when the text
    is more than 858 bytes.
    #>
    param([string]$Text, [int]$Mask = -1)
    Set-StrictMode -Off
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($Text)
    $ver = Get-ChatqQrVersion $bytes.Length
    if (-not $ver) { throw "too long for a QR code: $($bytes.Length) bytes, $($script:ChatqQrMaxBytes) at most" }
    $exp = $script:ChatqQrExp
    $log = $script:ChatqQrLog
    $size = $ver * 4 + 17
    $eccLen = $script:ChatqQrEcc[$ver]
    $numBlocks = $script:ChatqQrBlocks[$ver]
    $raw = $script:ChatqQrRaw[$ver]
    $dataCw = $raw - $eccLen * $numBlocks

    # the data: mode 0100, the count, the bytes, up to four zeros, padding
    $data = New-Object 'byte[]' $dataCw
    $capBits = $dataCw * 8
    $pos = 0
    $put = {
        param([int]$Val, [int]$Bits)
        for ($i = $Bits - 1; $i -ge 0; $i--) {
            if (($Val -shr $i) -band 1) { $data[$pos -shr 3] = [byte]($data[$pos -shr 3] -bor (0x80 -shr ($pos -band 7))) }
            $pos++
        }
    }
    . $put 4 4
    . $put $bytes.Length $(if ($ver -le 9) { 8 } else { 16 })
    foreach ($b in $bytes) { . $put $b 8 }
    $pos += [math]::Min(4, $capBits - $pos)
    $pos = ($pos + 7) -band (-8)
    for ($pad = 0xEC; $pos -lt $capBits; $pos += 8) {
        $data[$pos -shr 3] = [byte]$pad
        $pad = $pad -bxor (0xEC -bxor 0x11)
    }

    # Reed-Solomon over each block, the blocks interleaved
    $divisor = New-Object 'int[]' $eccLen
    $divisor[$eccLen - 1] = 1
    $root = 1
    for ($i = 0; $i -lt $eccLen; $i++) {
        for ($j = 0; $j -lt $eccLen; $j++) {
            $d = $divisor[$j]
            $divisor[$j] = if ($d) { $exp[$log[$d] + $log[$root]] } else { 0 }
            if ($j + 1 -lt $eccLen) { $divisor[$j] = $divisor[$j] -bxor $divisor[$j + 1] }
        }
        $root = $exp[$log[$root] + 1]
    }
    $numShort = $numBlocks - $raw % $numBlocks
    $shortLen = [int][math]::Floor($raw / $numBlocks)
    $blocks = New-Object 'object[]' $numBlocks
    $k = 0
    for ($i = 0; $i -lt $numBlocks; $i++) {
        $datLen = $shortLen - $eccLen + $(if ($i -lt $numShort) { 0 } else { 1 })
        $rem = New-Object 'int[]' $eccLen
        for ($j = 0; $j -lt $datLen; $j++) {
            $factor = $data[$k + $j] -bxor $rem[0]
            for ($t = 0; $t -lt $eccLen - 1; $t++) { $rem[$t] = $rem[$t + 1] }
            $rem[$eccLen - 1] = 0
            if ($factor) {
                $lf = $log[$factor]
                for ($t = 0; $t -lt $eccLen; $t++) {
                    $dv = $divisor[$t]
                    if ($dv) { $rem[$t] = $rem[$t] -bxor $exp[$log[$dv] + $lf] }
                }
            }
        }
        $blocks[$i] = @{ Data = $k; Len = $datLen; Ecc = $rem }
        $k += $datLen
    }
    $all = New-Object 'byte[]' $raw
    $o = 0
    for ($i = 0; $i -lt $shortLen - $eccLen + 1; $i++) {
        for ($j = 0; $j -lt $numBlocks; $j++) {
            $blk = $blocks[$j]
            if ($i -lt $blk.Len) { $all[$o++] = $data[$blk.Data + $i] }
        }
    }
    for ($i = 0; $i -lt $eccLen; $i++) {
        for ($j = 0; $j -lt $numBlocks; $j++) { $all[$o++] = [byte]$blocks[$j].Ecc[$i] }
    }

    # the function patterns, then the codewords in their zigzag
    $mod = New-Object 'byte[]' ($size * $size)
    $fn = New-Object 'byte[]' ($size * $size)
    $setF = {
        param([int]$X, [int]$Y, [int]$V)
        $mod[$Y * $size + $X] = [byte]$V
        $fn[$Y * $size + $X] = 1
    }
    for ($i = 0; $i -lt $size; $i++) {
        & $setF 6 $i (1 - ($i % 2))
        & $setF $i 6 (1 - ($i % 2))
    }
    foreach ($c in @(@(3, 3), @(($size - 4), 3), @(3, ($size - 4)))) {
        for ($dy = -4; $dy -le 4; $dy++) {
            for ($dx = -4; $dx -le 4; $dx++) {
                $dist = [math]::Max([math]::Abs($dx), [math]::Abs($dy))
                $xx = $c[0] + $dx; $yy = $c[1] + $dy
                if ($xx -ge 0 -and $xx -lt $size -and $yy -ge 0 -and $yy -lt $size) { & $setF $xx $yy $(if ($dist -ne 2 -and $dist -ne 4) { 1 } else { 0 }) }
            }
        }
    }
    $al = @($script:ChatqQrAlign[$ver] -split ' ' | Where-Object { $_ } | ForEach-Object { [int]$_ })
    for ($a = 0; $a -lt $al.Count; $a++) {
        for ($b = 0; $b -lt $al.Count; $b++) {
            if (($a -eq 0 -and $b -eq 0) -or ($a -eq 0 -and $b -eq $al.Count - 1) -or ($a -eq $al.Count - 1 -and $b -eq 0)) { continue }
            for ($dy = -2; $dy -le 2; $dy++) {
                for ($dx = -2; $dx -le 2; $dx++) {
                    & $setF ($al[$a] + $dx) ($al[$b] + $dy) $(if ([math]::Max([math]::Abs($dx), [math]::Abs($dy)) -ne 1) { 1 } else { 0 })
                }
            }
        }
    }
    # the format bits' places (drawn per mask below) and the version info
    for ($i = 0; $i -lt 9; $i++) { $fn[$i * $size + 8] = 1; $fn[8 * $size + $i] = 1 }
    for ($i = 0; $i -lt 8; $i++) { $fn[8 * $size + $size - 1 - $i] = 1; $fn[($size - 1 - $i) * $size + 8] = 1 }
    if ($ver -ge 7) {
        $vr = $ver
        for ($i = 0; $i -lt 12; $i++) { $vr = ($vr -shl 1) -bxor (($vr -shr 11) * 0x1F25) }
        $vbits = ($ver -shl 12) -bor $vr
        for ($i = 0; $i -lt 18; $i++) {
            $bit = ($vbits -shr $i) -band 1
            & $setF ($size - 11 + $i % 3) ([int][math]::Floor($i / 3)) $bit
            & $setF ([int][math]::Floor($i / 3)) ($size - 11 + $i % 3) $bit
        }
    }
    $i = 0
    for ($right = $size - 1; $right -ge 1; $right -= 2) {
        if ($right -eq 6) { $right = 5 }
        $upward = (($right + 1) -band 2) -eq 0
        for ($vert = 0; $vert -lt $size; $vert++) {
            for ($j = 0; $j -lt 2; $j++) {
                $x = $right - $j
                $y = if ($upward) { $size - 1 - $vert } else { $vert }
                if (-not $fn[$y * $size + $x] -and $i -lt $raw * 8) {
                    $mod[$y * $size + $x] = [byte](($all[$i -shr 3] -shr (7 - ($i -band 7))) -band 1)
                    $i++
                }
            }
        }
    }

    # one mask applied, its format bits drawn: a new symbol
    $draw = {
        param([int]$M)
        $out = $mod.Clone()
        for ($y = 0; $y -lt $size; $y++) {
            $yn = $y * $size
            for ($x = 0; $x -lt $size; $x++) {
                if ($fn[$yn + $x]) { continue }
                $inv = switch ($M) {
                    0 { ($x + $y) % 2 -eq 0 }
                    1 { $y % 2 -eq 0 }
                    2 { $x % 3 -eq 0 }
                    3 { ($x + $y) % 3 -eq 0 }
                    4 { ([math]::Floor($x / 3) + [math]::Floor($y / 2)) % 2 -eq 0 }
                    5 { ($x * $y) % 2 + ($x * $y) % 3 -eq 0 }
                    6 { (($x * $y) % 2 + ($x * $y) % 3) % 2 -eq 0 }
                    default { (($x + $y) % 2 + ($x * $y) % 3) % 2 -eq 0 }
                }
                if ($inv) { $out[$yn + $x] = [byte]($out[$yn + $x] -bxor 1) }
            }
        }
        # level L is 01, then the mask; BCH(15,5), 0x537; masked with 0x5412
        $fd = (1 -shl 3) -bor $M
        $fr = $fd
        for ($t = 0; $t -lt 10; $t++) { $fr = ($fr -shl 1) -bxor (($fr -shr 9) * 0x537) }
        $fb = (($fd -shl 10) -bor $fr) -bxor 0x5412
        $bitAt = { param($n) ($fb -shr $n) -band 1 }
        for ($t = 0; $t -le 5; $t++) { $out[$t * $size + 8] = [byte](& $bitAt $t) }
        $out[7 * $size + 8] = [byte](& $bitAt 6)
        $out[8 * $size + 8] = [byte](& $bitAt 7)
        $out[8 * $size + 7] = [byte](& $bitAt 8)
        for ($t = 9; $t -lt 15; $t++) { $out[8 * $size + 14 - $t] = [byte](& $bitAt $t) }
        for ($t = 0; $t -lt 8; $t++) { $out[8 * $size + $size - 1 - $t] = [byte](& $bitAt $t) }
        for ($t = 8; $t -lt 15; $t++) { $out[($size - 15 + $t) * $size + 8] = [byte](& $bitAt $t) }
        $out[($size - 8) * $size + 8] = 1
        , $out
    }
    if ($Mask -ge 0 -and $Mask -le 7) { $best = $Mask; $symbol = & $draw $Mask }
    else {
        $best = 0; $bestPen = [int]::MaxValue; $symbol = $null
        foreach ($m in 0..7) {
            $cand = & $draw $m
            $pen = Get-ChatqQrPenalty $cand $size
            if ($pen -lt $bestPen) { $bestPen = $pen; $best = $m; $symbol = $cand }
        }
    }
    return @{ Version = $ver; Mask = $best; Size = $size; Modules = [byte[]]$symbol }
}

function Format-ChatqQrLines {
    # The symbol as console lines, two module rows to a line: a space where
    # both are light, the upper half block where only the top is dark, the
    # lower where only the bottom is, the full block where both are. -Quiet
    # light modules border it. Nothing but ASCII in this file: the glyphs are
    # written by their code points.
    param($Code, [int]$Quiet = 4)
    $size = $Code.Size
    $total = $size + 2 * $Quiet
    $glyph = @(' ', [string][char]0x2580, [string][char]0x2584, [string][char]0x2588)
    $dark = {
        param($Y, $X)
        $r = $Y - $Quiet; $c = $X - $Quiet
        if ($r -lt 0 -or $r -ge $size -or $c -lt 0 -or $c -ge $size) { return 0 }
        return [int]$Code.Modules[$r * $size + $c]
    }
    $lines = New-Object 'string[]' ([int][math]::Ceiling($total / 2))
    for ($l = 0; $l -lt $lines.Count; $l++) {
        $sb = [System.Text.StringBuilder]::new($total)
        for ($x = 0; $x -lt $total; $x++) {
            $top = & $dark (2 * $l) $x
            $bottom = if (2 * $l + 1 -lt $total) { & $dark (2 * $l + 1) $x } else { 0 }
            [void]$sb.Append($glyph[$top + 2 * $bottom])
        }
        $lines[$l] = $sb.ToString()
    }
    return , $lines
}

function Get-ChatqPairQrPlan {
    # What a pairing QR code would take, before anything changes: the real
    # link's exact length (stand-ins of the same length for the topic, the
    # pairing id and the key, with the real server, page and host name), the
    # version it needs - 0 when none does - and the console columns and rows
    # it fills with its two-space indent.
    param($Cfg)
    $rc = Get-ChatqReplyConfig $Cfg
    $stand = [pscustomobject]@{ Server = $rc.Server; Relay = $rc.Relay; Topic = 'chatq-' + ('a' * 24); Page = $rc.Page }
    $link = Get-ChatqPairLink $stand ('a' * 10) (New-Object 'byte[]' 256) ([byte[]](1, 0, 1))
    $len = [System.Text.Encoding]::UTF8.GetByteCount($link)
    $ver = Get-ChatqQrVersion $len
    $size = if ($ver) { $ver * 4 + 17 } else { 0 }
    return @{ Length = $len; Version = $ver; Cols = $(if ($ver) { 2 + $size + 8 } else { 0 }); Rows = $(if ($ver) { [int][math]::Ceiling(($size + 8) / 2) } else { 0 }) }
}

function Test-ChatqQrConsole {
    <#
    Can this console show the code so a camera reads it? @{ Ok; Why; Short }.
    A console window it is - ConsoleHost or the VS Code host, output not
    redirected - at least Cols + 1 wide (a wrapped line cannot be mended
    after the fact), and one that draws the half block one column wide:
    a Korean, Chinese or Japanese console font draws it two, and the code
    would be stretched. That is asked of the console itself: the glyph
    written, the cursor read, the line erased. Short: fewer than Rows + 4
    lines in the window - the code is drawn anyway, with a line to zoom out.
    $script:ChatqQrConsoleSeam (tests) answers for the console.
    #>
    param([int]$Cols, [int]$Rows)
    Set-StrictMode -Off
    $no = { param($why) @{ Ok = $false; Why = $why; Short = $false } }
    $redirected = $false; $width = 0; $height = 0; $wide = $false
    if ($null -ne $script:ChatqQrConsoleSeam) {
        $s = & $script:ChatqQrConsoleSeam
        $redirected = [bool]$s.Redirected; $width = [int]$s.Width; $height = [int]$s.Height; $wide = [bool]$s.Wide
    }
    else {
        if ($Host.Name -ne 'ConsoleHost' -and $Host.Name -ne 'Visual Studio Code Host') { $redirected = $true }
        else {
            try {
                $redirected = [Console]::IsOutputRedirected
                if (-not $redirected) {
                    $width = [Console]::WindowWidth; $height = [Console]::WindowHeight
                    if ($width -ge $Cols + 1) {
                        if ([Console]::CursorLeft -ne 0) { Write-Host '' }
                        $left = [Console]::CursorLeft
                        Write-Host ([string][char]0x2580) -NoNewline
                        $wide = (([Console]::CursorLeft - $left) -ne 1)
                        Write-Host "`r  `r" -NoNewline
                    }
                }
            }
            catch { $redirected = $true }
        }
    }
    if ($redirected) { return (& $no '-Qr draws the code in a console window, and this output is not one - run it in a terminal, or chatnotify -Pair for the pairing alert') }
    if ($wide) { return (& $no 'this console draws block characters two columns wide (a Korean, Chinese or Japanese console font), so the code would not scan - run it in Windows Terminal, or chatnotify -Pair for the pairing alert') }
    if ($width -lt $Cols + 1) { return (& $no "the code needs $($Cols + 1) columns and the window has $width - widen it or zoom out (Ctrl+minus), then run it again") }
    return @{ Ok = $true; Why = $null; Short = [bool]($height -lt $Rows + 4); Height = $height }
}

function Write-ChatqQrCode {
    # The lines, indented by two plain spaces, black on white whatever the
    # theme: the colours are explicit so a dark theme does not turn the code
    # into its negative, and the white fills the quiet zone too.
    param([string[]]$Lines)
    foreach ($l in $Lines) {
        Write-Host '  ' -NoNewline
        Write-Host $l -ForegroundColor Black -BackgroundColor White
    }
}

#endregion

#region phone: the reply registry ------------------------------------------------
# data/replies.json: every alert that can be answered, what it was about, the
# nonces already used, and where polling got to. Its own file, not state.json
# - the watcher rewrites that one whole. The watcher and a shell sending an
# alert both change it, always through Use-ChatqReplyState.

function Get-ChatqReplyState {
    # As hashtables, dates as UTC strings whichever PowerShell read them -
    # pwsh 7 hands ISO strings back as [datetime]. A missing file is a fresh
    # state; one that is there but cannot be read throws, so that nothing
    # ever saves a fresh state over it and wipes the nonces already used.
    $s = @{ openUntil = $null; since = $null; lastId = $null; lastPolledAt = $null; lastReplyAt = $null; alerts = @{}; seen = @{}; refused = @{}; pairCandidates = @() }
    Initialize-ChatqBoardState $s
    if (-not (Test-Path -LiteralPath $script:ChatqReplyPath)) { return $s }
    $j = $null
    $err = $null
    for ($try = 1; $try -le 3; $try++) {
        try {
            $raw = [System.IO.File]::ReadAllText($script:ChatqReplyPath, (New-Object System.Text.UTF8Encoding $false))
            if (-not $raw.Trim()) { return $s }
            $j = $raw | ConvertFrom-Json
            $err = $null
            break
        }
        catch [System.IO.FileNotFoundException] { return $s }
        catch { $err = $_.Exception.Message; Start-Sleep -Milliseconds 100 }
    }
    if ($err -or -not $j) { throw "data/replies.json could not be read: $err" }
    $iso = { param($v) $x = ConvertTo-ChatqDate $v; if ($x) { $x.ToUniversalTime().ToString('o') } else { $null } }
    $s.openUntil = & $iso $j.openUntil
    $s.lastPolledAt = & $iso $j.lastPolledAt
    $s.lastReplyAt = & $iso $j.lastReplyAt
    if ($j.since -as [int64]) { $s.since = [int64]$j.since }
    if ($j.lastId) { $s.lastId = [string]$j.lastId }
    if ($j.alerts) {
        foreach ($p in $j.alerts.PSObject.Properties) {
            $a = $p.Value
            if (-not $a) { continue }
            # a seq or a use count that is no number reads as one not
            # there ($null, 0): an [int] that threw would stop every reply
            $e = @{
                at = & $iso $a.at; expires = & $iso $a.expires; event = [string]$a.event
                jobId = $(if ($a.jobId) { [string]$a.jobId } else { $null }); seq = $(if ($a.seq) { $a.seq -as [int] } else { $null })
                sessionId = $(if ($a.sessionId) { [string]$a.sessionId } else { $null }); provider = $(if ($a.provider) { [string]$a.provider } else { $null })
                title = $(if ($a.title) { [string]$a.title } else { $null }); uses = [int]($a.uses -as [int])
                path = $(if ($a.path) { [string]$a.path } else { $null }); cwd = $(if ($a.cwd) { [string]$a.cwd } else { $null })
            }
            # home only when the entry says: $null there is the default
            # config dir, which is not the same as not knowing
            if ($a.PSObject.Properties['home']) { $e['home'] = $(if ($a.home) { [string]$a.home } else { $null }) }
            # about a chat you run yourself, not a chatq job (Update-ChatqLiveAlerts)
            if ($a.PSObject.Properties['live'] -and $a.live -eq $true) { $e['live'] = $true }
            # a usage alert's kind: a soon one can be answered with Send now
            if ($a.PSObject.Properties['usage'] -and $a.usage) { $e['usage'] = [string]$a.usage }
            # a permission request's: what an answer must match (src/permit.ps1)
            if ($a.PSObject.Properties['permit'] -and $a.permit) { $e['permit'] = ConvertFrom-ChatqPermitEntry $a.permit }
            # the job and the moment the alert showed (Get-ChatqMovedOn)
            if ($a.PSObject.Properties['mark'] -and $a.mark) { $e['mark'] = [string]$a.mark }
            if ($a.PSObject.Properties['seen'] -and $a.seen) { $e['seen'] = & $iso $a.seen }
            if ($a.PSObject.Properties['len'] -and $null -ne ($a.len -as [int64])) { $e['len'] = [int64]$a.len }
            $s.alerts[$p.Name] = $e
        }
    }
    if ($j.seen) { foreach ($p in $j.seen.PSObject.Properties) { $s.seen[$p.Name] = & $iso $p.Value } }
    if ($j.refused) { foreach ($p in $j.refused.PSObject.Properties) { $s.refused[$p.Name] = & $iso $p.Value } }
    # the answers to a pairing, waiting for their code to be confirmed
    if ($j.pairCandidates) {
        $s.pairCandidates = @(foreach ($c in @($j.pairCandidates)) {
                if (-not ($c -and $c.id -and $c.pid -and $c.d)) { continue }
                @{
                    id = [string]$c.id; pid = [string]$c.pid; d = $c.d; label = [string]$c.label; code = [string]$c.code
                    at = & $iso $c.at; expires = & $iso $c.expires
                }
            })
    }
    # the PC -> phone channel's own fields (src/phone-down.ps1)
    Read-ChatqBoardState $s $j
    return $s
}

function Save-ChatqReplyState {
    # Pruned on every write: alerts past their expiry, refusals older than
    # the hour that rate-limits them, pairing answers past their pairing's
    # expiry, and never more than 200 alerts, the oldest going first. A
    # spent nonce goes only once nothing could take its message again: older
    # than any alert still out (a reply comes after its alert), and older
    # than twice the timestamp window - a phone clock ahead by the whole
    # window stretches it that far. -Hours is reply.hours, as the timestamp
    # check uses it. Throws when it cannot save. Only Use-ChatqReplyState
    # calls it, holding the lock.
    param($State, [double]$Hours = 12)
    $now = (Get-Date).ToUniversalTime()
    $alerts = [ordered]@{}
    $live = @($State.alerts.GetEnumerator() | Where-Object {
            $x = ConvertTo-ChatqDate $_.Value.expires
            $x -and $x.ToUniversalTime() -gt $now
        } | Sort-Object { [string]$_.Value.at } | Select-Object -Last 200)
    foreach ($e in $live) {
        $a = $e.Value
        $o = [ordered]@{
            at = $a.at; expires = $a.expires; event = $a.event; jobId = $a.jobId; seq = $a.seq
            sessionId = $a.sessionId; provider = $a.provider; title = $a.title; uses = [int]$a.uses; path = $a.path; cwd = $a.cwd
        }
        if ($a.ContainsKey('home')) { $o['home'] = $a['home'] }
        if ($a.ContainsKey('live') -and $a['live']) { $o['live'] = $true }
        if ($a.ContainsKey('usage') -and $a['usage']) { $o['usage'] = [string]$a['usage'] }
        if ($a.ContainsKey('permit') -and $a['permit']) { $o['permit'] = ConvertTo-ChatqPermitEntry $a['permit'] }
        if ($a.ContainsKey('mark') -and $a['mark']) { $o['mark'] = [string]$a['mark'] }
        if ($a.ContainsKey('seen') -and $a['seen']) { $o['seen'] = $a['seen'] }
        if ($a.ContainsKey('len') -and $null -ne $a['len']) { $o['len'] = [int64]$a['len'] }
        $alerts[$e.Key] = $o
    }
    $seen = [ordered]@{}
    $cut = $now.AddSeconds(-2 * ($Hours * 3600 + 600))
    foreach ($e in $live) {
        $x = ConvertTo-ChatqDate $e.Value.at
        if ($x -and $x.ToUniversalTime().AddMinutes(-10) -lt $cut) { $cut = $x.ToUniversalTime().AddMinutes(-10) }
    }
    foreach ($e in $State.seen.GetEnumerator()) {
        $x = ConvertTo-ChatqDate $e.Value
        if ($x -and $x.ToUniversalTime() -gt $cut) { $seen[$e.Key] = $e.Value }
    }
    $refused = [ordered]@{}
    if ($State.refused) {
        foreach ($e in $State.refused.GetEnumerator()) {
            $x = ConvertTo-ChatqDate $e.Value
            if ($x -and $x.ToUniversalTime() -gt $now.AddHours(-1)) { $refused[$e.Key] = $e.Value }
        }
    }
    $cands = @(foreach ($c in @($State.pairCandidates)) {
            if (-not $c) { continue }
            $x = ConvertTo-ChatqDate $c.expires
            if (-not ($x -and $x.ToUniversalTime() -gt $now)) { continue }
            [ordered]@{ id = $c.id; pid = $c.pid; d = $c.d; label = $c.label; code = $c.code; at = $c.at; expires = $c.expires }
        })
    # the PC -> phone channel's own, pruned (src/phone-down.ps1)
    $bs = Get-ChatqBoardState $State $now
    Save-ChatqJson $script:ChatqReplyPath ([ordered]@{
            openUntil = $State.openUntil; since = $State.since; lastId = $State.lastId
            lastPolledAt = $State.lastPolledAt; lastReplyAt = $State.lastReplyAt; alerts = $alerts; seen = $seen; refused = $refused
            pairCandidates = $cands
            picks = $bs.Picks; standing = $bs.Standing; compose = $bs.Compose; down = $bs.Down; downSent = $bs.DownSent; composeRefusedAt = $bs.RefusedAt; hotUntil = $bs.HotUntil
        })
}

function Use-ChatqReplyState {
    <#
    Every change to data/replies.json goes through here. The watcher and a
    shell - or the setup dialog - both write it, and two plain read-then-save
    writers would let one put back what the other just recorded: a spent
    nonce, where polling got to, a use counted. Then one reply runs twice.
    So data/replies.lock is held with no sharing from the read to the save
    (waiting up to 3 s for it). The block gets the state as a hashtable,
    changes it in place, and what it outputs is returned. Throws when the
    lock cannot be had, the file cannot be read or the save fails: the
    caller decides what that means, and never acts as if it had been saved.
    Nothing that sends or waits on the network belongs inside the block.
    #>
    # odd names on purpose: the block runs in a scope below this one and sees
    # these, and would see them instead of its caller's variables of the
    # same name
    param([scriptblock]$ReplyStateBlock, [double]$ReplyStateHours = 0)
    # reply.hours as configured when the caller does not say: pruning with
    # any other number drops nonces the timestamp check would still let by
    if ($ReplyStateHours -le 0) { $ReplyStateHours = Get-ChatqReplyHours }
    $replyStateLock = Open-ChatqLock $script:ChatqReplyLockPath
    if (-not $replyStateLock) { throw 'data/replies.lock is held by another process' }
    try {
        $replyStateNow = Get-ChatqReplyState
        $replyStateLastId = $replyStateNow.lastId
        $replyStateOut = & $ReplyStateBlock $replyStateNow
        # lastId is where ntfy.sh is asked from: the relay's ids mean nothing there
        if (Test-ChatqKeptId $replyStateNow.lastId) { $replyStateNow.lastId = $replyStateLastId }
        Save-ChatqReplyState $replyStateNow $ReplyStateHours
        return $replyStateOut
    }
    finally { $replyStateLock.Dispose() }
}

function Get-ChatqReplyHours {
    # reply.hours, or 12 - read without opening any secret, for every save
    param($Cfg)
    try {
        if (-not $Cfg) { $Cfg = Get-ChatqConfig }
        $rp = if ($Cfg.PSObject.Properties['reply']) { $Cfg.reply } else { $null }
        if ($rp -and $rp.PSObject.Properties['hours'] -and ($rp.hours -as [double]) -gt 0) { return [double]$rp.hours }
    }
    catch {}
    return 12
}

function Reset-ChatqReplyCursor {
    # Replies switched on or off: polling starts over a minute back, never
    # from where it got to - what was sent while they were off is not run.
    # -Close (off) shuts the window too, so no watcher keeps listening, and
    # forgets the alerts: an answer to one of them that is read later - the
    # replies back on and a window open again - is told the alert expired,
    # and is never run hours after you switched replies off. The refusals
    # already said stay on record, so that is one push per alert every 10
    # minutes at most.
    param([switch]$Close)
    $null = Use-ChatqReplyState {
        param($st)
        $st.lastId = $null
        $st.since = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 60
        if ($Close) { $st.openUntil = $null; $st.alerts = @{} }
        # off stops listening all the time as well
        if ($Close) { $st.standing = $false }
    }
}

function Close-ChatqReplyWindow {
    # chatqrun -Stop: the watcher is to stop listening too, and stay stopped
    # - a new shell, or one leaving watcher, starts one only while the window
    # is open. The next alert that can be answered opens it again. Never
    # throws; no file, no window, nothing written. Listening all the time
    # (reply.listen always) stops too, until the next shell or overlay start.
    if (-not (Test-Path -LiteralPath $script:ChatqReplyPath)) { return $true }
    try { $null = Use-ChatqReplyState { param($st) $st.openUntil = $null; $st.standing = $false }; return $true }
    catch { return $false }
}

function Get-ChatqReplyLink {
    # The page, told which alert this is and what it is about - nothing
    # secret: the key is on the phone, the topic too. i= tells the page which
    # of the pairings it holds sent this alert (Get-ChatqPickTag): trusted by
    # nobody, it only chooses among keys already on the phone, and is left
    # out when there is no key to make it from. x=1 marks an alert
    # about no chat, where the page offers no prompt box; j=live one about a
    # chat you run yourself, where it offers Send and Status. -TitleChars 0
    # leaves the chat's title out, for a Join URL that will not fit otherwise.
    # w=1 marks a usage alert about a reset coming, where the page offers
    # Send now - trusted by nobody: the watcher goes by the registry.
    # -Card: a permission request's sealed card, as r= (src/permit.ps1) -
    # sealed for the phone, so nothing on the way can read it.
    # -Full: the whole answer went to the down topic (Send-ChatqReplyText):
    # f=1, and o= the alert's time in unix seconds, which tells the page how
    # far back to look for it.
    # -Status: the alert's footer (Get-ChatqAlertFooter), as s= - usage and
    # the chats at work, shown under the title
    # The title is the page's big heading, so it gets the board's 60
    # characters (Format-ChatTitle), marked when cut; Get-ChatqJoinUrl drops
    # c= whole when the URL would not fit.
    param($Rc, [string]$Aid, [string]$Event, $Job, [int]$TitleChars = 60,
        [string]$UsageKind, [string]$Card, [switch]$Full, [int64]$At = 0, [string]$Status)
    $t = if ($Job -and $Job.title) { [string]$Job.title } else { '' }
    $t = Limit-ChatqText $t $TitleChars -Ellipsis
    $pick = Get-ChatqPickTag $Rc.Master $Aid
    $q = [ordered]@{ v = '2'; a = $Aid }
    if ($pick) { $q['i'] = $pick }
    $q['e'] = $Event
    $q += [ordered]@{
        n = $(if ($Job -and $Job.seq) { [string]$Job.seq } else { '' }); c = $t
        p = $(if ($Job -and $Job.provider) { [string]$Job.provider } else { '' })
        j = $(if ($Job -and $Job.state) { [string]$Job.state } else { '' })
    }
    if (-not ($Job -and $Job.sessionId)) { $q['x'] = '1' }
    if ($UsageKind -eq 'soon') { $q['w'] = '1' }
    if ($Card) { $q['r'] = $Card }
    if ($Full) { $q['f'] = '1'; if ($At -gt 0) { $q['o'] = [string]$At } }
    if ($Status) { $q['s'] = $Status }
    return $Rc.Page + '#' + (($q.GetEnumerator() | ForEach-Object { $_.Key + '=' + (ConvertTo-ChatqUriPart $_.Value) }) -join '&')
}

function New-ChatqReplyAlert {
    <#
    One alert that can be answered: a fresh id in the registry, with what it
    is about, and the link to put in it. $null when replies are off or no
    phone is paired - and when the registry cannot be written, since a link
    whose alert is not registered could only ever say "expired". -Permit
    and -Card: a permission request's (src/permit.ps1) - the card's
    plaintext, sealed here for the phone under this alert's own id.
    -UsageKind: a usage alert's kind, kept in the entry (usage).
    What the phone is shown is kept too, for Get-ChatqMovedOn: the job as it
    is now (mark, Get-ChatqJobMark), and -SeenAt, when the alert's words are
    older than the alert - one the outbox held (seen).
    #>
    param([string]$Event, $Job, $Rc, [string]$UsageKind,
        $Permit, [string]$Card, $SeenAt, [string]$Status)
    if (-not $Rc) { $Rc = Get-ChatqReplyConfig }
    if (-not $Rc.Links) { return $null }
    $aid = New-ChatqRandomName 10
    $now = (Get-Date).ToUniversalTime()
    $e = @{
        at = $now.ToString('o'); expires = $now.AddHours($Rc.Hours).ToString('o'); event = $Event
        jobId = $(if ($Job -and $Job.id) { [string]$Job.id } else { $null })
        seq = $(if ($Job -and $Job.seq) { [int]$Job.seq } else { $null })
        sessionId = $(if ($Job -and $Job.sessionId) { [string]$Job.sessionId } else { $null })
        provider = $(if ($Job -and $Job.provider) { [string]$Job.provider } else { $null })
        title = $(if ($Job -and $Job.title) { [string]$Job.title } else { $null })
        path = $(if ($Job -and $Job.path) { [string]$Job.path } else { $null })
        cwd = $(if ($Job -and $Job.cwd) { [string]$Job.cwd } else { $null })
        uses = 0
    }
    # the chat's config dir, for a prompt sent after its job is gone
    if ($Job -and $Job.sessionId) { $e['home'] = $(if ($Job.home) { [string]$Job.home } else { $null }) }
    # a chat you run yourself: no job to retry, skip or stop (Invoke-ChatqReply)
    if (Get-ChatField $Job 'live') { $e['live'] = $true }
    $mark = Get-ChatqJobMark $Job
    if ($mark) { $e['mark'] = $mark }
    $seen = ConvertTo-ChatqDate $SeenAt
    if ($seen -and $seen.ToUniversalTime() -lt $now) { $e['seen'] = $seen.ToUniversalTime().ToString('o') }
    # the transcript's length now: what is written after it is the chat going
    # on. Not for words older than the push - the file grew since them.
    elseif ($e.path) { try { $fi = [System.IO.FileInfo]::new([string]$e.path); if ($fi.Exists) { $e['len'] = [int64]$fi.Length } } catch {} }
    # which usage alert: Invoke-ChatqReplyWake goes by this, never by the link
    if ($UsageKind) { $e['usage'] = $UsageKind }
    if ($Permit) { $e['permit'] = $Permit }
    $sealed = if ($Card) { Protect-ChatqPermitCard -Master $Rc.Master -Aid $aid -Card $Card } else { '' }
    try { $null = Use-ChatqReplyState { param($st) $st.alerts[$aid] = $e } $Rc.Hours }
    catch { return $null }
    # UsageKind, Card and Status kept with it: a link made again after the
    # whole answer went (Update-ChatqReplyFull) keeps its w=, r= and s=
    [pscustomobject]@{ Aid = $aid; Link = (Get-ChatqReplyLink $Rc $aid $Event $Job -UsageKind $UsageKind -Card $sealed -Status $Status); UsageKind = $UsageKind; Card = $sealed; Status = $Status }
}

function Open-ChatqReplyWindow {
    # An alert that can be answered went out: the watcher listens until it
    # expires - or longer, when an earlier one is out longer still (a smaller
    # reply.hours set since must not cut an older link off). A window that
    # had shut starts polling a minute back, not from whatever the topic
    # still holds from before. Throws when the state cannot be saved.
    param($Rc)
    if (-not $Rc) { $Rc = Get-ChatqReplyConfig }
    $hours = $Rc.Hours
    $null = Use-ChatqReplyState {
        param($st)
        $now = Get-Date
        $until = ConvertTo-ChatqDate $st.openUntil
        if (-not $until -or $until -le $now) {
            $st.since = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 60
            $st.lastId = $null
        }
        $want = $now.AddHours($hours)
        if (-not $until -or $until -lt $want) { $st.openUntil = $want.ToUniversalTime().ToString('o') }
    } $hours
}

function Test-ChatqReplyOpen {
    # Is the watcher to keep listening? Replies on, a phone paired or a
    # pairing waiting for one, and an alert out that can still be answered.
    # Cheap - asked on every pass of the watcher's loop - so the secrets are
    # only looked for, not opened.
    param($Cfg)
    try {
        if (-not $Cfg) { $Cfg = Get-ChatqConfig }
        $rp = if ($Cfg.PSObject.Properties['reply']) { $Cfg.reply } else { $null }
        if (-not ($rp -and $rp.on -eq $true -and $rp.topic)) { return $false }
        if (-not $rp.key) {
            $x = if ($rp.pairing) { ConvertTo-ChatqDate $rp.pairing.expires } else { $null }
            if (-not ($x -and $x -gt (Get-Date))) { return $false }
        }
        $st = Read-ChatqJson $script:ChatqReplyPath
        $u = if ($st) { ConvertTo-ChatqDate $st.openUntil } else { $null }
        # or listening all the time: reply.listen always, a phone paired, and
        # no stop since the shell or the overlay last started it
        if ($rp.key -and [string](Get-ChatField $rp 'listen') -eq 'always' -and $st -and (Get-ChatField $st 'standing') -eq $true) { return $true }
        return [bool]($u -and $u -gt (Get-Date))
    }
    catch { return $false }
}

# Deferred: DEFERRED.md "The reply page on an origin of its own by default"
function Get-ChatqPhoneStatusText {
    # One line for chatnotify and the setup dialog: off, not paired, waiting
    # for the phone to answer a pairing, or paired - which phone, since when,
    # how long the watcher keeps listening and when a reply last came in.
    param($Cfg)
    $rc = Get-ChatqReplyConfig $Cfg
    if (-not $rc.Wanted) { return 'off' }
    $fmt = {
        param($x)
        if ($x.Date -eq (Get-Date).Date) { $x.ToString('HH:mm') } else { $x.ToString('ddd HH:mm', [System.Globalization.CultureInfo]::InvariantCulture) }
    }
    if ($rc.PairUntil) {
        $n = @(Get-ChatqPairCandidates $Cfg).Count
        $more = if ($n) { " - $n answer$(if ($n -ne 1) { 's' }) to confirm by code" } else { '' }
        if ($rc.PairTrusted) { $more = ' - the first answer pairs (Join alone carried it)' }
        $do = if ($rc.PairQr) { 'scan the QR code' } else { 'tap the pairing alert' }
        return "waiting for the phone - $do (until $(& $fmt $rc.PairUntil))$more"
    }
    if (-not $rc.Paired) { return 'not paired' }
    $parts = @('paired')
    if ($rc.Phone) { $parts += $rc.Phone }
    if ($rc.PairedAt) { $parts += "since $(& $fmt $rc.PairedAt)" }
    $st = try { Get-ChatqReplyState } catch { $null }
    if ($st) {
        $u = ConvertTo-ChatqDate $st.openUntil
        if ($u -and $u -gt (Get-Date)) { $parts += "listening until $(& $fmt $u)" }
        $l = ConvertTo-ChatqDate $st.lastReplyAt
        if ($l) { $parts += "last reply $(& $fmt $l)" }
    }
    # listening all the time, and whether whole answers go (src/phone-board.ps1)
    $parts += @(Get-ChatqBoardStatusParts $rc $st)
    return ($parts -join ' - ')
}

function Get-ChatqPairHint {
    # The line for a PC that can reach a phone but is paired with none: its
    # alerts then carry no reply link, so a tap opens nothing. Shown by
    # chatnotify status and -Test, and after a first way to the phone is set.
    # It asks for a link channel, not Test-ChatqPhoneChannel: ntfy over http
    # carries no link and pairing is refused there, so -Pair is no advice. No
    # hint while a pairing waits (it is on the way) or after replies were
    # turned off by hand (a choice, not a gap). $null when none is due.
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    if (-not (Test-ChatqLinkChannel $Cfg)) { return $null }
    $rc = Get-ChatqReplyConfig $Cfg
    if ($rc.Paired -or $rc.PairUntil) { return $null }
    if ($rc.Chosen -and -not $rc.Wanted) { return $null }
    return 'taps on alerts open nothing until the phone is paired - chatnotify -Pair'
}

#endregion

#region phone: polling and acting ------------------------------------------------

function Write-ChatqReplyLog {
    # The watcher's log and a log of its own, which is what to read when a
    # reply seemed to go nowhere. One line each, whatever the text holds:
    # an error message with a line break must not pass for a second entry.
    param([string]$Text)
    $Text = $Text -replace '[\r\n]+', ' '
    Write-ChatqWatchLog "phone: $Text"
    try {
        Add-ChatqLogLine 'replies.log' $Text
    }
    catch {}
}

function Get-ChatqReplyFeed {
    # ntfy's poll: the messages since a point, one JSON object per line.
    # @{ Text; Error }, never a throw.
    param([string]$Url, [int]$TimeoutSec = 8)
    try {
        if ($script:ChatqReplyPollSeam) { return [pscustomobject]@{ Text = [string](& $script:ChatqReplyPollSeam $Url); Error = $null } }   # tests
        Enable-ChatqTls12
        $r = Invoke-WebRequest -Uri $Url -Method Get -TimeoutSec $TimeoutSec -UseBasicParsing
        $text = (New-Object System.Text.UTF8Encoding $false).GetString($r.RawContentStream.ToArray())
        return [pscustomobject]@{ Text = $text; Error = $null }
    }
    catch { return [pscustomobject]@{ Text = ''; Error = $_.Exception.Message } }
}

function Get-ChatqKeptReplies {
    # What the relay kept of the phone's messages, in ntfy's lines; '' for no
    # relay the phone uses, and for one that failed: ntfy.sh is asked too, and
    # the relay sends there what no PC has asked it for within the hour. One
    # that failed is not asked again for a minute, one with no such route (an
    # older worker.js, no store) for 10.
    param($Rc, [int]$TimeoutSec = 8)
    if (-not $Rc.Keep) { return '' }
    $now = Get-Date
    if ($script:ChatqReplyKeptRest -and $now -lt $script:ChatqReplyKeptRest) { return '' }
    $f = Get-ChatqReplyFeed "$($Rc.Keep)/$($Rc.Topic)/up?since=$($script:ChatqReplyKeptId)" $TimeoutSec
    $script:ChatqReplyKeptRest = $null
    if (-not $f.Error) { return [string]$f.Text }
    $old = $f.Error -match '\b404\b'
    $script:ChatqReplyKeptRest = $now.AddMinutes($(if ($old) { 10 } else { 1 }))
    if (-not $old -and (-not $script:ChatqReplyKeptErrAt -or ($now - $script:ChatqReplyKeptErrAt).TotalMinutes -ge 10)) {
        $script:ChatqReplyKeptErrAt = $now
        Write-ChatqReplyLog "the relay could not be asked for replies: $($f.Error)"
    }
    return ''
}

function Step-ChatqKeptId {
    # After a poll: the relay is asked on from the last of its messages with
    # every one before it recorded. One left for later is asked for again
    param([string]$Topic, [string]$Text)
    foreach ($line in ($Text -split "`n")) {
        $id = try { [string]($line | ConvertFrom-Json).id } catch { '' }
        if (-not (Test-ChatqKeptId $id)) { continue }
        if (-not $script:ChatqReplyHandled.ContainsKey("$Topic|$id")) { return }
        $script:ChatqReplyKeptId = $id
    }
}

function Write-ChatqReplyJunk {
    # A refused message anyone could have posted - the topic is no secret
    # to whoever saw a pairing push. Logged once per stage every 5 minutes,
    # with how many went unlogged since, so a flood fills no log.
    param([string]$Stage, [string]$Text)
    $j = $script:ChatqReplyJunkLog[$Stage]
    if ($j -and ((Get-Date) - $j.At).TotalMinutes -lt 5) { $j.Count++; return }
    $more = if ($j -and $j.Count) { " (and $($j.Count) more at this stage since $($j.At.ToString('HH:mm')))" } else { '' }
    $script:ChatqReplyJunkLog[$Stage] = @{ At = Get-Date; Count = 0 }
    Write-ChatqReplyLog "$Text$more"
}

function Test-ChatqReplyMessage {
    <#
    A first look at one message, before anything is saved or counted:
    @{ Junk; Stage; Error; Reply; Pair }. Junk is what anyone could have
    posted - not a chatq message, a MAC that does not check out, a pairing
    answer for no pairing or one that does not decrypt. Otherwise Reply
    (Unprotect-ChatqReplyMessage's answer, a MAC that checked out) or Pair
    (Unprotect-ChatqPairMessage's) is what Receive-ChatqReply goes on with.
    -PairKey: Get-ChatqPairKey's answer, asked once per poll.
    #>
    param($Rc, [string]$Message, $PairKey)
    $r = [pscustomobject]@{ Junk = $false; Stage = $null; Error = $null; Reply = $null; Pair = $null }
    # the phone about no alert - its board, a chat, a new one (src/phone-board.ps1)
    if (([string]$Message).TrimStart().StartsWith('chatq3c.', [StringComparison]::Ordinal)) { return (Test-ChatqComposeMessage $Rc $Message) }
    if (([string]$Message).TrimStart().StartsWith('chatq2p.', [StringComparison]::Ordinal)) {
        if ($Rc.PairId -and -not $PairKey) { $r.Junk = $true; $r.Stage = 'pairing'; $r.Error = 'the pairing key cannot be read here'; return $r }
        $p = Unprotect-ChatqPairMessage $Message $PairKey $Rc.PairId
        if (-not $p.Ok) { $r.Junk = $true; $r.Stage = 'pairing'; $r.Error = $p.Error; return $r }
        $r.Pair = $p
        return $r
    }
    $v = Unprotect-ChatqReplyMessage $Message $Rc.Master
    if (-not $v.Ok -and $v.Stage -ne 'decrypt') { $r.Junk = $true; $r.Stage = $v.Stage; $r.Error = $v.Error; return $r }
    $r.Reply = $v
    return $r
}

# Deferred: DEFERRED.md "The phone board answers in seconds, not at once"
function Invoke-ChatqReplyPoll {
    <#
    Fetch what reached the reply topic since last time - what the relay kept
    of it first, then ntfy.sh's - and act on it. Only
    with replies on, a window open and the last poll 15 s back (-MinSeconds);
    -Force skips the window and the wait. Every message is looked at first
    (Test-ChatqReplyMessage) and junk is passed over without counting:
    -MaxMessages caps only the messages that check out, so a flood of junk
    cannot hold a real "stop" back. The rest wait for the next poll. -Quick
    is for a poll inside a run, where every push it answers with gets one
    short try. A message whose record could not be saved ends the poll
    there: nothing after it moves polling on, so it comes back next time.
    -Text is the body chatqd fetched (native/SPEC.md 3.7), taken where the
    fetch's would be, so the rest runs as it would on a fetch of its own.
    Returns how many messages were acted on, an [int] and nothing else: the
    watcher redraws the board only when that is not 0. Never throws - a
    phone reply is not worth a watcher.
    #>
    param([switch]$Force, [int]$TimeoutSec = 8, [int]$MinSeconds = 15, [int]$MaxMessages = 10, [switch]$Quick, [string]$Text)
    Set-StrictMode -Off
    try {
        # the cheap checks first: this is asked every few seconds
        if (-not $Force -and $script:ChatqReplyPolledAt -and ((Get-Date) - $script:ChatqReplyPolledAt).TotalSeconds -lt $MinSeconds) { return 0 }
        $cfg = Get-ChatqConfig
        if (-not $Force -and -not (Test-ChatqReplyOpen $cfg)) { return 0 }
        $rc = Get-ChatqReplyConfig $cfg
        if (-not $rc.On) { return 0 }
        $script:ChatqReplyPolledAt = Get-Date
        $st = Get-ChatqReplyState
        $since = if ($st.lastId) { $st.lastId } elseif ($st.since) { [string]$st.since } else { [string]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 60) }
        $url = "$($rc.Server)/$($rc.Topic)/json?poll=1&since=$([Uri]::EscapeDataString($since))"
        $kept = ''
        $feed = if ($PSBoundParameters.ContainsKey('Text')) { [pscustomobject]@{ Text = $Text; Error = $null } }
        else {
            $kept = Get-ChatqKeptReplies $rc $TimeoutSec
            Get-ChatqReplyFeed $url $TimeoutSec
        }
        # the relay's go first, so that lastId ends on one of ntfy.sh's
        if ($kept) { $feed = [pscustomobject]@{ Text = "$kept`n$($feed.Text)"; Error = $null } }
        if ($feed.Error) {
            # a laptop offline for an hour would otherwise log 240 lines
            if (-not $script:ChatqReplyErrAt -or ((Get-Date) - $script:ChatqReplyErrAt).TotalMinutes -ge 10) {
                $script:ChatqReplyErrAt = Get-Date
                Write-ChatqReplyLog "poll failed: $($feed.Error)"
            }
            return 0
        }
        $pairKey = Get-ChatqPairKey $rc
        $acted = 0
        # junk since the last message that was saved: passed over in one
        # save at the end, not a lock and a rewrite each
        $junkId = $null
        $junkTags = [System.Collections.Generic.List[string]]::new()
        $unsaved = $false
        $pairIn = $false
        foreach ($line in @(([string]$feed.Text) -split "`n")) {
            $line = $line.Trim()
            if (-not $line) { continue }
            $m = try { $line | ConvertFrom-Json } catch { $null }
            if (-not $m -or $m.event -ne 'message') { continue }
            # The id is the server's word, checked before anything else is
            # done with it: it goes into the log and into the next poll's
            # URL. One that is not ntfy's shape is skipped, never used.
            $id = [string]$m.id
            if ($id -cnotmatch '^[A-Za-z0-9]{1,40}$') {
                if (-not $script:ChatqReplyBadIdAt -or ((Get-Date) - $script:ChatqReplyBadIdAt).TotalMinutes -ge 10) {
                    $script:ChatqReplyBadIdAt = Get-Date
                    Write-ChatqReplyLog 'a message whose id is not ntfy''s shape - skipped'
                }
                continue
            }
            $tag = "$($rc.Topic)|$id"
            if ($script:ChatqReplyHandled.ContainsKey($tag)) { $junkId = $id; continue }
            $c = Test-ChatqReplyMessage $rc ([string]$m.message) $pairKey
            if ($c.Junk) {
                $what = if ($c.Stage -eq 'pairing') { "pairing $id refused - $($c.Error)" } else { "reply $id refused - $($c.Stage): $($c.Error)" }
                Write-ChatqReplyJunk $c.Stage $what
                $junkId = $id
                $junkTags.Add($tag)
                continue
            }
            # the rest waits for the next poll: lastId stays before it
            if ($acted -ge $MaxMessages) { break }
            $acted++
            $r = $null
            try { $r = Receive-ChatqReply $rc $id ([string]$m.message) -Quick:$Quick -Checked $c }
            catch {
                # after its record was saved, as good as done; before, it
                # comes back next poll - either way nothing after it now
                Write-ChatqReplyLog "reply ${id}: error $($_.Exception.Message)"
                $unsaved = $true
                break
            }
            if ($r -is [string] -and $r -eq 'unsaved') { $acted--; $unsaved = $true; break }
            if ($r -and $r.PSObject.Properties['Act'] -and $r.Act -eq 'pair') { $pairIn = $true }
            # its save moved polling past the junk before it too
            foreach ($t in $junkTags) { $script:ChatqReplyHandled[$t] = $true }
            $junkTags.Clear()
            $junkId = $null
        }
        if ($junkId -and -not $unsaved) {
            try {
                $null = Use-ChatqReplyState { param($s) $s.lastId = $junkId; $s.lastPolledAt = Get-ChatqStamp } $rc.Hours
                foreach ($t in $junkTags) { $script:ChatqReplyHandled[$t] = $true }
                $script:ChatqReplySavedAt = Get-Date
            }
            catch { Write-ChatqReplyLog "could not save where polling got to: $($_.Exception.Message)" }
        }
        # when polling got nowhere, the time of it is written only now and
        # then: a window stays open for hours, and nothing reads it but you
        elseif (-not $acted -and (-not $script:ChatqReplySavedAt -or ((Get-Date) - $script:ChatqReplySavedAt).TotalMinutes -ge 5)) {
            $script:ChatqReplySavedAt = Get-Date
            try { $null = Use-ChatqReplyState { param($s) $s.lastPolledAt = Get-ChatqStamp } $rc.Hours } catch {}
        }
        if ($kept) { Step-ChatqKeptId $rc.Topic $kept }
        # after the loop, not inside Receive-ChatqPairing: a later message
        # of the batch would be judged with a $rc that is stale by then
        if ($pairIn) { $null = Confirm-ChatqTrustedPairing -Quick:$Quick }
        return [int]$acted
    }
    catch {
        Write-ChatqReplyLog "poll error: $($_.Exception.Message)"
        return 0
    }
}

function Receive-ChatqReply {
    <#
    One message off the topic. In this order: a pairing answer goes to
    Receive-ChatqPairing; anything else must be a sealed reply whose MAC
    checks out under the phone's key as it is now - junk is logged (rate
    limited) and passed over. Then its nonce: one seen before - by this
    process, or in the file - is dropped without a word, however many times
    it is posted. Then what the message uses up - its nonce, a use of its
    alert, how far polling got - is saved, and only once that save worked
    is anything done: a failed save returns 'unsaved' and leaves the
    message to come back on the next poll and be judged again, never done
    twice. Last the checks that refuse: sealed within its act's age
    (ChatqReplyActAge, and reply.hours at most) by the phone's clock, the
    alert known and unexpired, fewer than 20 uses. A refusal is
    said to the phone only when the MAC checked out, and with no new link;
    one a replay could earn (too old, unreadable) at most once per alert
    every 10 minutes: a replayed old message cannot make pushes, alerts or
    a longer window out of nothing. -Checked is
    Test-ChatqReplyMessage's answer, when the poll has it already.
    #>
    param($Rc, [string]$Id, [string]$Message, [switch]$Quick, $Checked)
    if ($Id -cnotmatch '^[A-Za-z0-9]{1,40}$') { return $null }
    $tag = "$($Rc.Topic)|$Id"
    if ($script:ChatqReplyHandled.ContainsKey($tag)) { return $null }
    $c = if ($Checked) { $Checked } else { Test-ChatqReplyMessage $Rc $Message (Get-ChatqPairKey $Rc) }
    if ($c.Pair -or ($c.Junk -and $c.Stage -eq 'pairing')) { return (Receive-ChatqPairing $Rc $Id $Message -Opened $(if ($c.Pair) { $c.Pair } else { [pscustomobject]@{ Ok = $false; Error = $c.Error } })) }
    if (-not $c.Junk -and $c.PSObject.Properties['Compose'] -and $c.Compose) { return (Receive-ChatqCompose $Rc $Id $Message -Checked $c -Quick:$Quick) }
    if ($c.Junk) {
        # junk, or forged: nobody is answered, and polling moves past it
        Write-ChatqReplyJunk $c.Stage "reply $Id refused - $($c.Stage): $($c.Error)"
        try {
            $null = Use-ChatqReplyState { param($st) $st.lastId = $Id; $st.lastPolledAt = Get-ChatqStamp } $Rc.Hours
            $script:ChatqReplyHandled[$tag] = $true
        }
        catch { Write-ChatqReplyLog "could not save where polling got to: $($_.Exception.Message)"; return 'unsaved' }
        return $null
    }
    $v = $c.Reply
    $aid = $v.Aid
    $pl = $v.Payload
    $nonce = if ($v.Ok) { [string]$pl.nonce } else { '' }
    if ($nonce -and $script:ChatqReplySeen.ContainsKey($nonce)) {
        # a replay: nothing to do, only polling to move past it
        $script:ChatqReplyHandled[$tag] = $true
        try { $null = Use-ChatqReplyState { param($st) $st.lastId = $Id } $Rc.Hours } catch {}
        return $null
    }
    $hours = $Rc.Hours
    $actAge = if ($v.Ok -and $script:ChatqReplyActAge.ContainsKey([string]$pl.act)) { $script:ChatqReplyActAge[[string]$pl.act] } else { $script:ChatqReplyActAgeDefault }
    $maxAge = [Math]::Min($hours * 3600 + 600, $actAge)
    try {
        $rec = Use-ChatqReplyState {
            param($st)
            $st.lastId = $Id
            $st.lastPolledAt = Get-ChatqStamp
            $seen = [bool]($nonce -and $st.seen.ContainsKey($nonce))
            if ($nonce -and -not $seen) { $st.seen[$nonce] = Get-ChatqStamp }
            $e = $st.alerts[$aid]
            $uses = if ($e) { [int]$e.uses } else { 0 }
            if ($e -and -not $seen) { $e.uses = $uses + 1 }
            $fail = $null
            $say = $null
            if ($seen) { $fail = 'seen before' }
            elseif (-not $v.Ok -or -not $nonce) {
                $fail = if ($v.Ok) { 'no nonce' } else { "$($v.Stage): $($v.Error)" }
                $say = 'a reply came in that could not be read - nothing done'
            }
            else {
                $ts = $pl.ts -as [double]
                $age = if ($null -ne $ts) { ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - $ts) / 1000 } else { $null }
                $exp = if ($e) { ConvertTo-ChatqDate $e.expires } else { $null }
                if ($null -eq $age -or [Math]::Abs($age) -gt $maxAge) {
                    $fail = if ($null -eq $age) { 'no time in it' } elseif ($age -ge 0) { "too old: sent $([int]$age) s ago" } else { "too old: $([int](-$age)) s ahead" }
                    $say = "that reply is too old, or the phone's clock is off - nothing done"
                }
                elseif (-not $exp -or $exp -lt (Get-Date)) { $fail = 'expired'; $say = 'that alert expired - reply to a newer one' }
                elseif ($uses -ge 20) { $fail = 'used up'; $say = 'that alert was answered 20 times already - reply to a newer one' }
                else { $st.lastReplyAt = Get-ChatqStamp }
            }
            # one refusal per alert every 10 minutes, decided here where the
            # last one is on record - but only for too old and unreadable,
            # the ones a replay can earn. Expired and used up need a fresh
            # time under the MAC and a nonce not in 'seen', which keeps a
            # nonce longer than any act's age, so each is a message the
            # phone just sent, told once: a second real reply is not lost
            if ($say -and $fail -notin 'expired', 'used up') {
                $last = ConvertTo-ChatqDate $st.refused[$aid]
                if ($last -and ((Get-Date) - $last).TotalMinutes -lt 10) { $say = $null }
                else { $st.refused[$aid] = Get-ChatqStamp }
            }
            [pscustomobject]@{ Fail = $fail; Say = $say; Entry = $(if ($e) { $e.Clone() } else { $null }) }
        } $hours
    }
    catch {
        Write-ChatqReplyLog "reply $Id not acted on - the reply state could not be saved: $($_.Exception.Message)"
        return 'unsaved'
    }
    $script:ChatqReplyHandled[$tag] = $true
    if ($nonce) { $script:ChatqReplySeen[$nonce] = $true }
    if ($rec.Fail) {
        Write-ChatqReplyLog "reply $Id refused - $($rec.Fail)"
        if ($rec.Say) { [void](Send-ChatqAlert 'reply' $rec.Say 1 -Loud -NoReply -Quick:$Quick) }
        return $null
    }
    $entry = $rec.Entry
    Write-ChatqReplyLog "reply $Id to $($entry.event)$(if ($entry.seq) { " #$($entry.seq)" }): $($pl.act)"
    return (Invoke-ChatqReply $pl $entry $aid -Rc $Rc -Quick:$Quick -Raw $Message)
}

function Get-ChatqJobMark {
    # A job as an alert or a board handle showed it, in one string: how many
    # times it ran, its state, when it last ended - as epoch ms, which the
    # JSON of replies.json keeps as it is, where pwsh 7 would read an ISO
    # string back as a date. $null for no job, or a chat's stand-in for one.
    param($Job)
    if (-not $Job -or -not (Get-ChatField $Job 'id')) { return $null }
    $end = ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate (Get-ChatField $Job 'endedAt'))
    return "$([int](Get-ChatField $Job 'attempts'))|$([string](Get-ChatField $Job 'state'))|$end"
}

function Get-ChatqJobRuns {
    # When a job's runs went on, from its history: @(from, to) in epoch ms,
    # a run still going to -Now. What a run writes into its chat - its
    # prompt, "continue" - is that job's own, not the chat going on.
    param($Job, [int64]$Now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds())
    $h = @(Get-ChatField $Job 'history' | Where-Object { $_ })
    $runs = [System.Collections.Generic.List[object]]::new()
    for ($i = 0; $i -lt $h.Count; $i++) {
        if ([string](Get-ChatField $h[$i] 'state') -ne 'running') { continue }
        $from = ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate (Get-ChatField $h[$i] 'at'))
        if (-not $from) { continue }
        $to = if ($i + 1 -lt $h.Count) { ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate (Get-ChatField $h[$i + 1] 'at')) } else { $null }
        $runs.Add(@([int64]$from, [int64]$(if ($to) { $to } else { $Now })))
    }
    return , $runs.ToArray()
}

function Get-ChatqLineRecord {
    <#
    What one transcript line says for Get-ChatqTypedAfter: @{ At; Dated;
    Typed; Human }. At: the record's own time, epoch ms - the one right
    after its uuid, never one inside it. Dated: a user or assistant record,
    whose time says how far back a reader has come. Typed: something went
    into the chat - a prompt or a slash command, a person's or a job's
    (claude -p), or a prompt a person queued while Claude worked (a
    queued_command attachment); never a tool result, a side chat's record,
    Claude Code's own meta or compaction summary, or a background task's
    notice. Human: Claude Code's origin says a person typed it. -Long: only
    the line's first and last few KB are here - a prompt with a pasted
    image is one line of megabytes - so its fields are read, not its text:
    Claude Code writes type, isSidechain and a tool result's own type before
    the message, isMeta, promptSource, origin and the time after it.
    -Provider codex: a Codex rollout's line instead. Every record there
    leads with its own time and is written in order, so each dated one says
    how far back a reader has come; Typed is a user message (a response_item,
    never a compacted record's copies of old ones) that Read-CodexPrompt
    takes for a prompt - not the AGENTS.md preamble, the environment block
    or the IDE's wrapper around nothing. Codex writes no origin, so Human is
    never set: a prompt inside a job's run is that job's own.
    #>
    param([string]$Line, [switch]$Long, [string]$Provider)
    $r = [pscustomobject]@{ At = $null; Dated = $false; Typed = $false; Human = $false }
    if ($Provider -eq 'codex') {
        $m = [regex]::Match($Line, '^\{"timestamp":"([^"]+)"')
        if (-not $m.Success) { return $r }
        $r.At = ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate $m.Groups[1].Value)
        if ($null -eq $r.At) { return $r }
        $r.Dated = $true
        if (-not $Line.Contains('"type":"response_item"') -or -not $Line.Contains('"role":"user"')) { return $r }
        if (-not $Long) { $r.Typed = [bool](Read-CodexPrompt $Line); return $r }
        # -Long: the text's start says enough, wherever here it is - the
        # preamble, an environment block (<, or that escaped) or the
        # IDE's wrapper with no request in what is here are Codex's own; no
        # text here at all is no prompt either, as Read-CodexPrompt has it
        $m = [regex]::Match($Line, '"type":"input_text","text":"((?:[^"\\]|\\.){0,40})')
        if (-not $m.Success) { return $r }
        $t = $m.Groups[1].Value -replace '^(?:\s|\\[nrt])+', ''
        $r.Typed = if ($t.StartsWith('# Context from my IDE')) { $Line.Contains('## My request for Codex:') }
        else { -not ($t.StartsWith('# AGENTS.md') -or $t.StartsWith('<') -or $t.StartsWith([char]92 + 'u003c')) }
        return $r
    }
    $user = $Line.Contains('"type":"user"')
    $queued = -not $user -and $Line.Contains('"type":"attachment"') -and $Line.Contains('"queued_command"')
    if (-not $user -and -not $queued -and -not $Line.Contains('"type":"assistant"')) { return $r }
    $m = [regex]::Match($Line, '"uuid":"[^"]*","timestamp":"([^"]+)"')
    if (-not $m.Success) { $m = [regex]::Match($Line, '"timestamp":"([^"]+)"') }
    if ($m.Success) { $r.At = ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate $m.Groups[1].Value) }
    if ($null -eq $r.At) { return $r }
    $r.Dated = -not $queued
    $r.Human = $Line.Contains('"origin":{"kind":"human"')
    if ($queued) { $r.Typed = $r.Human -and $Line.Contains('"commandMode":"prompt"'); return $r }
    if (-not $user) { return $r }
    foreach ($no in '"isSidechain":true', '"isCompactSummary":true', '"isMeta":true', '"promptSource":"system"', '"tool_result"') { if ($Line.Contains($no)) { return $r } }
    $r.Typed = if ($Long) { $true } else { [bool]((Read-ClaudePrompt $Line) -or (Read-ClaudeSlashCommand $Line)) }
    return $r
}

function Get-ChatqTypedAfter {
    <#
    The newest prompt typed into a Claude transcript after -After (epoch
    ms), as Get-ChatqLineRecord has it - or into a Codex rollout, with
    -Provider codex. -From, the file's length when the
    phone was shown the chat: only what was written since is read - a
    transcript is only ever appended to - so a long turn after the prompt,
    or a compaction that writes old records again (their own old times,
    which -After leaves out), hides nothing. Without -From (an alert or a
    job from before lengths were kept, one the outbox held) it reads back
    from the end until the first user or assistant record from -After or
    before; there, records written again out of order can end it early.
    -Skip: time windows, @(from, to) in epoch ms, whose prompts are a job's
    own (Get-ChatqJobRuns) - unless a person typed it, then it counts.
    @{ At; Reached; Done }: At $null for none; Done $false when -Budget ran
    out first - more was written than it reads - and Reached then the
    oldest time read, going back.
    #>
    param([string]$Path, [int64]$After, [object[]]$Skip = @(), $From = $null, [int64]$Budget = $script:ChatOverlayScanBudget, [string]$Provider)
    $out = [pscustomobject]@{ At = $null; Reached = $null; Done = $false }
    if (-not $Budget) { $Budget = 16MB }
    try { $fs = Open-ChatRead $Path } catch { $out.Done = $true; return $out }
    $keep = 262144
    $utf8 = [System.Text.Encoding]::UTF8
    $count = {
        param($rec)
        if (-not $rec.Typed -or $rec.At -le $After) { return $false }
        if (-not $rec.Human) { foreach ($w in @($Skip)) { if ($w -and $rec.At -ge [int64]$w[0] -and $rec.At -le [int64]$w[1]) { return $false } } }
        return $true
    }
    try {
        $len = $fs.Length
        if ($null -ne $From -and "$From" -ne '' -and [int64]$From -ge 0 -and [int64]$From -le $len) {
            $from = [int64]$From
            if ($len - $from -gt $Budget) { return $out }
            # a byte before, to know whether -From is the start of a line
            $at = [Math]::Max([int64]0, $from - 1)
            $n = [int]($len - $at)
            $buf = [byte[]]::new($n)
            [void]$fs.Seek($at, [System.IO.SeekOrigin]::Begin)
            $got = 0
            while ($got -lt $n) { $r = $fs.Read($buf, $got, $n - $got); if ($r -le 0) { break }; $got += $r }
            $s = 0
            if ($from -gt 0) {
                # a line being written as the length was taken began before it
                if ($buf[0] -eq 10) { $s = 1 }
                else { $s = [Array]::IndexOf($buf, [byte]10, 0, $got); $s = if ($s -lt 0) { $got } else { $s + 1 } }
            }
            while ($s -lt $got) {
                $e = [Array]::IndexOf($buf, [byte]10, $s, $got - $s)
                if ($e -lt 0) { $e = $got }
                $ll = $e - $s
                if ($ll -gt 0) {
                    $rec = if ($ll -gt $keep) { Get-ChatqLineRecord ($utf8.GetString($buf, $s, 8192) + $utf8.GetString($buf, $e - 8192, 8192)) -Long -Provider $Provider }
                    else { Get-ChatqLineRecord $utf8.GetString($buf, $s, $ll) -Provider $Provider }
                    if ((& $count $rec) -and (-not $out.At -or $rec.At -gt $out.At)) { $out.At = [int64]$rec.At }
                }
                $s = $e + 1
            }
            $out.Done = $true
            return $out
        }
        $pos = $len
        $carry = $null      # the start of the block after: the rest of the line this one ends in
        $long = $false      # inside a line too long to keep
        $block = 262144
        $read = 0
        while ($pos -gt 0) {
            if ($read -ge $Budget) { return $out }
            $n = [int][Math]::Min($block, $pos)
            $pos -= $n
            $block = 1048576
            $buf = [byte[]]::new($n)
            [void]$fs.Seek($pos, [System.IO.SeekOrigin]::Begin)
            $got = 0
            while ($got -lt $n) { $r = $fs.Read($buf, $got, $n - $got); if ($r -le 0) { break }; $got += $r }
            $read += $got
            $atStart = $pos -le 0
            $end = $n
            $tail = $carry
            if ($long) {
                # this block ends inside the long line: drop that part
                $last = [Array]::LastIndexOf($buf, [byte]10)
                if ($last -lt 0) { continue }
                $end = $last + 1
                $tail = $null
                $long = $false
            }
            $first = if ($atStart) { -1 } else { [Array]::IndexOf($buf, [byte]10, 0, $end) }
            $tailLen = if ($tail) { $tail.Length } else { 0 }
            if (-not $atStart -and $first -lt 0) {
                # the whole block is the middle of one line
                if ($end + $tailLen -gt $keep) { $long = $true; $carry = $null; continue }
                $joined = [byte[]]::new($end + $tailLen)
                [Array]::Copy($buf, 0, $joined, 0, $end)
                if ($tailLen) { [Array]::Copy($tail, 0, $joined, $end, $tailLen) }
                $carry = $joined
                continue
            }
            $start = if ($atStart) { 0 } else { $first + 1 }
            if (-not $atStart) {
                if ($first -gt $keep) { $long = $true; $carry = $null }
                else { $carry = [byte[]]::new($first); [Array]::Copy($buf, 0, $carry, 0, $first) }
            }
            $bytes = [byte[]]::new($end - $start + $tailLen)
            [Array]::Copy($buf, $start, $bytes, 0, $end - $start)
            if ($tailLen) { [Array]::Copy($tail, 0, $bytes, $end - $start, $tailLen) }
            $lines = $utf8.GetString($bytes).Split([char]10)
            for ($i = $lines.Count - 1; $i -ge 0; $i--) {
                $l = $lines[$i]
                if (-not $l -or $l.Length -gt $keep) { continue }
                $rec = Get-ChatqLineRecord $l -Provider $Provider
                if ($null -eq $rec.At) { continue }
                if ($rec.Dated) {
                    $out.Reached = [int64]$rec.At
                    if ($rec.At -le $After) { $out.Done = $true; return $out }
                }
                if (& $count $rec) { $out.At = [int64]$rec.At; $out.Done = $true; return $out }
            }
        }
        $out.Done = $true
    }
    finally { $fs.Dispose() }
    return $out
}

# Deferred: DEFERRED.md "The board's handle moves on with a board the chat view was not drawn from"
function Get-ChatqMovedOn {
    <#
    Whether a chat, or the job an act from the phone is about, went on at
    the PC after the phone was shown it - by an alert, or a board's handle,
    at -Since - so the act would land on something the phone never saw.
    @{ Why; TypedAt }, Why $null when it did not, else:
      job       the job is not as it was (-Mark, Get-ChatqJobMark's words
                then): run again after it ended, requeued, ended again,
                closed. The watcher going on by itself is not that: a run
                started, or put back in the queue by a limit, a 529 or a
                network drop, ends nothing - the end the phone saw stands.
                -Loose, for a prompt, which waits for the job anyway: a job
                queued or running then that has run to an end since is not
                either - unless it stopped on a question the phone was never
                shown
      answered  the job waits on input, and its chat was typed into after it
                stopped, as Test-ChatqJobAnswered has it - the caller closes
                it, as the overlay's pass would (Close-ChatqAnsweredJobs)
      typed     a prompt went into the chat after -Since: typed at the PC,
                or another job's. The job's own runs (Get-ChatqJobRuns), and
                those of the phone's own jobs in that chat (rule phone,
                -SessionId), are not the chat going on - unless a person
                typed into it meanwhile; a prompt typed before one started
                is. More written since than can be read is taken as gone on.
    -SinceLen: the transcript's length at -Since, and the job's endLen at
    its end - only what was written after is read (Get-ChatqTypedAfter).
    -JobOnly reads no transcript: skip, stop and now send nothing into the
    chat. A Claude chat's transcript or a Codex chat's rollout is read
    (Get-ChatqLineRecord -Provider); another tool's, or one not found, says
    nothing.
    TypedAt, epoch ms: the newest prompt after the job's end, when that
    matters - a prompt's mode (Invoke-ChatqReply), a job waiting on input -
    else after -Since.
    #>
    param($Job, [string]$Mark, $Since, $SinceLen, [string]$Path, [string]$Provider, [string]$SessionId, [switch]$Loose, [switch]$JobOnly)
    $r = [pscustomobject]@{ Why = $null; TypedAt = $null }
    $state = [string](Get-ChatField $Job 'state')
    $endMs = if ($Job) { ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate (Get-ChatField $Job 'endedAt')) } else { $null }
    if ($Job -and $Mark -and (Get-ChatqJobMark $Job) -cne $Mark) {
        $was = @($Mark -split '\|')
        $wasState = if ($was.Count -ge 2) { $was[1] } else { '' }
        $wasEnd = if ($was.Count -ge 3) { $was[2] } else { '' }
        $byItself = $wasState -in 'queued', 'running' -and $state -in 'queued', 'running' -and "$endMs" -eq $wasEnd
        $ranOn = $Loose -and $wasState -in 'queued', 'running' -and $state -in 'done', 'failed'
        if (-not ($byItself -or $ranOn)) { $r.Why = 'job'; return $r }
    }
    if ($JobOnly -or ($Provider -and $Provider -notin 'claude', 'codex')) { return $r }
    $prov = if ($Provider) { $Provider } else { [string](Get-ChatField $Job 'provider') }
    if (-not $Path -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { return $r }
    $from = ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate $Since)
    $runs = [System.Collections.Generic.List[object]]::new()
    if ($Job) { $runs.AddRange([object[]](Get-ChatqJobRuns $Job)) }
    $sid = if ($SessionId) { $SessionId } else { [string](Get-ChatField $Job 'sessionId') }
    if ($sid) {
        foreach ($pj in @(Get-ChatqJobs | Where-Object { [string]$_.sessionId -eq $sid -and [string](Get-ChatField $_ 'rule') -eq 'phone' -and (-not $Job -or [string]$_.id -ne [string]$Job.id) })) {
            $runs.AddRange([object[]](Get-ChatqJobRuns $pj))
        }
    }
    $skip = $runs.ToArray()
    if ($endMs -and ($Loose -or $state -eq 'needs-input')) {
        $te = Get-ChatqTypedAfter -Path $Path -After $endMs -Skip $skip -From (Get-ChatField $Job 'endLen') -Provider $prov
        $r.TypedAt = $te.At
        if ($state -eq 'needs-input' -and $te.At) { $r.Why = 'answered'; return $r }
    }
    if (-not $from) { return $r }
    $t = Get-ChatqTypedAfter -Path $Path -After $from -Skip $skip -From $SinceLen -Provider $prov
    if (-not $r.TypedAt) { $r.TypedAt = $t.At }
    if ($t.At) { $r.Why = 'typed' }
    elseif (-not $t.Done -and ($null -eq $t.Reached -or $t.Reached -gt $from)) { $r.Why = 'typed' }
    return $r
}

function Get-ChatqModeRank {
    # where a Claude permission mode stands on the ladder; none is 'default',
    # as a run with none goes, and one not on it is above everything
    param([string]$Mode)
    if (-not $Mode) { $Mode = 'default' }
    # keep, as a cap: above everything, an unknown mode too
    if ($Mode -ceq $script:ChatqKeepMode) { return 1000 }
    for ($i = 0; $i -lt $script:ChatqModeLadder.Count; $i++) { if ($script:ChatqModeLadder[$i] -ceq $Mode) { return $i } }
    return 99
}

function Limit-ChatqPhoneMode {
    # the mode a job made or requeued by a reply runs in: $Mode when it is
    # within the cap - always, under keep - else the cap itself. No cap
    # given is keep. Copilot CLI has no flag for most caps, and a job given
    # one is refused: there a capped mode is plan under a plan cap, else
    # default. @{ Mode; Capped }
    param([string]$Mode, [string]$Cap, [string]$Provider)
    if (-not $Cap) { $Cap = $script:ChatqKeepMode }
    if ((Get-ChatqModeRank $Mode) -gt (Get-ChatqModeRank $Cap)) {
        if ($Provider -eq 'copilotcli' -and $Cap -cne 'plan') { $Cap = 'default' }
        return [pscustomobject]@{ Mode = $Cap; Capped = $true }
    }
    return [pscustomobject]@{ Mode = $Mode; Capped = $false }
}

function Test-ChatqPhoneSandbox {
    # may a Codex job from the phone keep this sandbox? Under keep (no cap
    # given is keep), any; under a cap, read-only and workspace-write only
    # (the rest run workspace-write)
    param([string]$Sandbox, [string]$Cap)
    return (-not $Sandbox -or -not $Cap -or $Cap -ceq $script:ChatqKeepMode -or $Sandbox -in $script:ChatqSafeSandboxes)
}

function Reset-ChatqPhoneJob {
    <#
    retry or allow from the phone, on a job the caller found in a state the
    act takes - an alert's reply (Invoke-ChatqReply) and the board's
    (Invoke-ChatqJobAct) alike: queued again, never above -Cap. Returns
    @{ Error; Say }.
    #>
    param([string]$Act, $Job, [string]$Cap)
    if ($Act -eq 'allow') {
        $eff = if ($Job.mode) { [string]$Job.mode } else { [string]$Job.modeAtQueue }
        # up to acceptEdits when below it - default, plan, manual, none -
        # and whatever it was, never above the cap
        $want = if ((Get-ChatqModeRank $eff) -lt (Get-ChatqModeRank 'acceptEdits')) { 'acceptEdits' } else { $eff }
        $lim = Limit-ChatqPhoneMode $want $Cap
        $r = if ($lim.Mode -ceq $eff) { Reset-ChatqJob $Job } else { Reset-ChatqJob $Job $lim.Mode }
        if ($r.Error) { return [pscustomobject]@{ Error = $r.Error; Say = $null } }
        return [pscustomobject]@{ Error = $null; Say = "#$($Job.seq) queued again in $($lim.Mode) ($(if ($r.Landed) { 'continue' } else { 'full prompt' }))$(if ($lim.Capped) { " - the phone's limit" })" }
    }
    $note = ''
    $m = ''
    if ($Job.provider -eq 'codex') {
        # the sandbox it runs in - its own pick, else its chat's - and
        # the cap set as its pick, its chat's left as it is on the job;
        # the run then leaves the chat in workspace-write (spike S11),
        # so the answer says so when that is not the chat's own
        if (-not (Test-ChatqPhoneSandbox (Get-ChatqCodexRunSandbox $Job).Sandbox $Cap)) {
            $m = 'workspace-write'
            $note = " - runs in workspace-write, the phone's limit"
            if (Get-ChatqCodexStickSay (ConvertTo-ChatqCodexSandbox ([string]$Job.sandbox)).Sandbox $m) { $note += ' - and the chat keeps it for later jobs' }
        }
    }
    else {
        $lim = Limit-ChatqPhoneMode $(if ($Job.mode) { [string]$Job.mode } else { [string]$Job.modeAtQueue }) $Cap $Job.provider
        if ($lim.Capped) { $m = $lim.Mode; $note = " - runs in $($lim.Mode), the phone's limit" }
    }
    $r = Reset-ChatqJob $Job $m
    if ($r.Error) { return [pscustomobject]@{ Error = $r.Error; Say = $null } }
    return [pscustomobject]@{ Error = $null; Say = "#$($Job.seq) queued again ($(if ($r.Landed) { 'continue' } else { 'full prompt' }))$note" }
}

# Deferred: DEFERRED.md "Answering the reset ask from the phone"
# Deferred: DEFERRED.md "A reply refused as moved on loses its text"
function Invoke-ChatqReply {
    <#
    One verified reply, done: what the phone asked for, then a push saying
    how it went - itself an alert with a fresh link, so the answer can be
    answered. Nothing in the message picks a permission mode: a prompt goes
    in its old job's mode or the chat's own, brought down to reply.maxMode
    once one is set (unset, keep: as it is). Under a cap a Codex job never
    keeps a sandbox wider than workspace-write. Text from the phone is sent as it is: its
    links pull no files from data/queue (-NoLinks). Returns @{ Act;
    Feedback; Job }, $null for an unknown act.
    An alert about a chat you run yourself (the entry says live) has no job
    behind it: a prompt is queued for that chat as for any other, and the
    status is given, but retry, allow, skip and stop are refused - and the
    push that says so is about that chat still, so it can be answered. A
    prompt to one still waiting on a prompt at the PC is queued all the
    same, and the push says it goes only once that is answered there.
    permit and refuse answer a permission request (Invoke-ChatqPermitReply);
    -Raw is the message as the phone posted it, which the bridge opens again.
    A prompt, retry, allow, skip or stop about a chat or a job that went on
    at the PC since the alert showed it - typed into, run or queued again,
    answered there (Get-ChatqMovedOn) - does nothing: the push says what
    happened, about the chat and the job as they are now, and its link takes
    the answer if it still stands. A job found answered is closed, as the
    overlay would close it.
    #>
    param($Payload, $Entry, [string]$Aid, $Rc, [switch]$Quick,
        [string]$Raw)
    if (-not $Rc) { $Rc = Get-ChatqReplyConfig }
    $cap = if ($Rc.MaxMode) { $Rc.MaxMode } else { $script:ChatqKeepMode }
    $act = [string]$Payload.act
    $text = [string]$Payload.text
    $job = if ($Entry.jobId) { Find-ChatqJob ([string]$Entry.jobId) -Exact } else { $null }
    $about = $job
    $n = if ($job) { "#$($job.seq)" } elseif ($Entry.seq) { "#$($Entry.seq)" } else { 'that job' }
    $say = $null
    # a prompt queued: its push only confirms it, so it carries no link
    $queued = $false
    $live = [bool](Get-ChatField $Entry 'live')
    # A prompt lets its job run on (-Loose); skip and stop send nothing into
    # the chat, so only their job counts (-JobOnly). The chat's transcript is
    # found as the prompt would find it, when the alert's path is gone.
    $moved = $null
    if ($act -in 'prompt', 'retry', 'allow', 'skip', 'stop' -and ($act -eq 'prompt' -or -not $live)) {
        $mvPath = if ($job -and $job.path) { [string]$job.path } else { [string]$Entry.path }
        if ($Entry.sessionId -and -not ($mvPath -and (Test-Path -LiteralPath $mvPath -PathType Leaf))) {
            $mvRow = Get-ChatqRowById -Id $Entry.sessionId -Provider $Entry.provider -Path $mvPath -Cwd $Entry.cwd
            if ($mvRow) { $mvPath = [string]$mvRow.Path }
        }
        $mvSince = if (Get-ChatField $Entry 'seen') { Get-ChatField $Entry 'seen' } else { $Entry.at }
        $mvProvider = if ($job) { [string]$job.provider } else { [string]$Entry.provider }
        $moved = Get-ChatqMovedOn -Job $job -Mark ([string](Get-ChatField $Entry 'mark')) -Since $mvSince -SinceLen (Get-ChatField $Entry 'len') -Path $mvPath -Provider $mvProvider -SessionId ([string]$Entry.sessionId) -Loose:($act -eq 'prompt') -JobOnly:($act -in 'skip', 'stop')
    }
    $pick = if ($moved -and $moved.Why) { 'moved-on' } elseif ($live -and $act -in 'retry', 'allow', 'skip', 'stop') { 'live-refused' } else { $act }
    switch -Exact ($pick) {
        'moved-on' {
            $tail = if ($act -eq 'prompt') { 'nothing queued; answer this push if it still stands' } else { "nothing to $act" }
            $name = if ($job -and $job.title) { [string]$job.title } elseif ($Entry.title) { [string]$Entry.title } else { 'that chat' }
            if ($moved.Why -eq 'answered') {
                $cur = Find-ChatqJob ([string]$job.id) -Exact
                if ($cur -and $cur.state -eq 'needs-input') {
                    Complete-ChatqJob $cur 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'answered in the chat' }) 'answered in the chat'
                    $about = $cur
                }
                $say = "#$($job.seq) was answered in the chat at the PC and is closed - $tail"
            }
            elseif ($moved.Why -eq 'job') { $say = "#$($job.seq) is $($job.state) now, not as that alert saw it - $tail" }
            else { $say = "$name moved on at the PC since that alert - $tail" }
        }
        'live-refused' { $say = "that chat is one you run yourself, not a chatq job - nothing to $act; send it a prompt instead" }
        'prompt' {
            if (-not $Entry.sessionId) { $say = 'that alert is not about a chat - nothing queued'; break }
            $path = if ($job) { $job.path } else { $Entry.path }
            $cwd = if ($job) { $job.cwd } else { $Entry.cwd }
            $row = Get-ChatqRowById -Id $Entry.sessionId -Provider $Entry.provider -Path $path -Cwd $cwd
            if (-not $row) { $say = "that chat is gone - nothing queued"; break }
            # made as the board's send makes one (New-ChatqPhoneJob): the text
            # checked, a Codex sandbox no wider than workspace-write, rule
            # phone, links left as text. The old job's mode only if it had one
            # of its own - never one the message names - and never above the
            # cap. Nor above the chat's own, once a prompt went into it after
            # that job ended: one typed at the PC carries the mode it went in
            # (a chatq run most often none), so a chat put in plan there is
            # not edited from the phone in the job's mode. A job closed as
            # answered in its chat had one; its end is the closing's, after
            # that prompt, so it is not by time.
            $jEnd = if ($job) { ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate $job.endedAt) } else { $null }
            $answeredThere = $job -and [string](Get-ChatField (Get-ChatField $job 'result') 'reason') -eq 'answered in the chat'
            $typedAfter = $moved -and $moved.TypedAt -and $jEnd -and [int64]$moved.TypedAt -gt [int64]$jEnd
            $how = @{ Row = $row; Text = $text; Cap = $cap; Noun = 'reply'; Mode = $(if ($job -and $job.mode) { [string]$job.mode } else { '' }); OwnIfLower = [bool]($typedAfter -or $answeredThere) }
            # The chat lives under its own config dir, whichever one this
            # watcher happened to be started with - the default one ($null)
            # included. From the old job, else from the alert.
            if ($job) { $how['JobHome'] = $job.home }
            elseif ($Entry.ContainsKey('home')) { $how['JobHome'] = $Entry['home'] }
            $made = New-ChatqPhoneJob @how
            if ($made.Error) { $say = $made.Error; break }
            $note = $made.Note
            $new = $made.Job
            if ($job -and $job.state -eq 'needs-input') {
                Complete-ChatqJob $job 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = "answered from the phone with #$($new.seq)" }) 'answered from the phone'
            }
            $about = $new
            $queued = $true
            $say = "queued #$($new.seq) for $($new.title)$note"
            # a chat you run yourself, still on a permission prompt or a
            # question: the text cannot answer that, and the job waits (defer)
            # until someone at the PC does - so the push says it now, not at 2 h
            if ($live) {
                $held = $false
                try { $held = [bool]@(Get-ChatqLiveSessions $new.home -RegistryOnly | Where-Object { $_.SessionId -eq $new.sessionId -and $_.Status -eq 'waiting' }) }
                catch {}
                if ($held) {
                    $say = "queued #$($new.seq) - it goes once $($new.title) is free: it waits on a prompt at the PC$note"
                    if (Set-ChatqBehindAsk $new) { $say = "queued #$($new.seq) as a new prompt, not as the answer - once the question is answered at the PC, it asks before sending$note" }
                }
            }
        }
        'retry' {
            if (-not $job) { $say = "$n is gone - nothing to retry"; break }
            if ($job.state -notin 'failed', 'needs-input') { $say = "#$($job.seq) is $($job.state) - nothing to retry"; break }
            $r = Reset-ChatqPhoneJob 'retry' $job $cap
            if ($r.Error) { $say = $r.Error; break }
            $say = $r.Say
        }
        'allow' {
            if (-not $job) { $say = "$n is gone - nothing to allow"; break }
            if ($job.provider -ne 'claude') { $say = 'allow is Claude only - use retry'; break }
            if ($job.state -ne 'needs-input') { $say = "#$($job.seq) is $($job.state) - allow is for a job that needs input"; break }
            $r = Reset-ChatqPhoneJob 'allow' $job $cap
            if ($r.Error) { $say = $r.Error; break }
            $say = $r.Say
        }
        'skip' {
            if (-not $job) { $say = "$n is gone - nothing to skip"; break }
            if ($job.state -eq 'running') { $say = "#$($job.seq) is running - use stop"; break }
            if ($job.state -notin 'queued', 'failed', 'needs-input') { $say = "#$($job.seq) is $($job.state) - nothing to skip"; break }
            Complete-ChatqJob $job 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'skipped from the phone' }) 'skipped from the phone'
            $say = "#$($job.seq) skipped"
            # auto-continue's: its marker stays, so this cut-off is not queued again
            if (Get-ChatField $job 'auto') { $say = Get-ChatqAutoSkipText $job }
        }
        'stop' {
            if (-not $job -or $job.state -ne 'running') { $say = "$n is $(if ($job) { $job.state } else { 'gone' }) - nothing to stop"; break }
            $r = Stop-ChatqJobRun $job
            $say = switch ($r) {
                'cancelling' { "#$($job.seq) stopping" }
                'failed' { "#$($job.seq) marked failed - its watcher was already gone" }
                default { "#$($job.seq) had already ended" }
            }
        }
        'status' { $say = Get-ChatqPhoneStatusReport }
        # Send now, on a usage alert about a reset coming (src/phone-extras.ps1)
        'wake' { $say = Invoke-ChatqReplyWake $Entry }
        'permit' { $say = Invoke-ChatqPermitReply $act $Payload $Entry $Aid $Raw }
        'refuse' { $say = Invoke-ChatqPermitReply $act $Payload $Entry $Aid $Raw }
        # an answer to the question a chat you run yourself waits on, for
        # chatq's hook to hand to Claude (src/ask.ps1); the chat's transcript
        # is the alert's own, never one a request names
        'answer' {
            $tp = [string]$Entry.path
            if (-not ($tp -and (Test-Path -LiteralPath $tp -PathType Leaf))) { $tp = Get-ChatqAskTranscript ([string]$Entry.sessionId) ([string]$Entry.cwd) $Entry.home }
            $say = (Invoke-ChatqAskReply $Payload ([string]$Entry.sessionId) $tp $Raw 'alert' $Rc ([string]$Entry.title)).Say
        }
        # the whole answer again, on the down topic - no push: the page is
        # open and waiting for it (src/phone-board.ps1)
        'read' { return (Invoke-ChatqReadAct $Entry $Aid -Rc $Rc) }
        'ping' {
            $ts = $Payload.ts -as [double]
            $secs = if ($null -ne $ts) { [int][Math]::Round(([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - $ts) / 1000) } else { '?' }
            $say = "reply reached $([Environment]::MachineName) after $secs s"
        }
        default {
            Write-ChatqReplyLog "unknown act - ignored"
            return $null
        }
    }
    Write-ChatqReplyLog "-> $say"
    # nothing queued for a chat you run yourself, or for one that moved on
    # with its job gone: the answer is about that chat still, so its link
    # can take the prompt that was meant. A prompt queued gets no link: the
    # push only confirms what the page, still open, just sent
    $pushAbout = if (-not $about -and ($live -or ($pick -eq 'moved-on' -and $Entry.sessionId))) { ConvertTo-ChatqLiveJob $Entry } else { $about }
    [void](Send-ChatqAlert 'reply' $say 1 -Loud -Job $pushAbout -NoReply:$queued -Quick:$Quick)
    return [pscustomobject]@{ Act = $act; Feedback = $say; Job = $about }
}

function Format-ChatqTimeLeft {
    # 3d4h, 2h10m, 25m: the time until $Until, up to the next minute;
    # $null when there is no such time or it has passed
    param($Until, [datetime]$Now = (Get-Date))
    if (-not $Until -or $Until -le $Now) { return $null }
    $t = [TimeSpan]::FromMinutes([Math]::Ceiling(($Until - $Now).TotalMinutes))
    if ($t.Days) { return "$($t.Days)d$($t.Hours)h" }
    if ($t.Hours) { return "$($t.Hours)h$($t.Minutes)m" }
    return "$($t.Minutes)m"
}

function Get-ChatqPhoneStatusReport {
    # The status line, one line per open job and the usage, short enough for
    # a notification (~700 characters)
    $d = $script:ChatqDot
    $jobs = @(Get-ChatqJobs)
    # a job you answered in the chat since is no longer "needs you", overlay
    # running or not (Sync-ChatqAnsweredJobs)
    if (@(Sync-ChatqAnsweredJobs $jobs)) { $jobs = @(Get-ChatqJobs) }
    $blocks = Get-ChatqBlocks
    $eta = Get-ChatqEta $jobs $blocks
    $lines = @(Get-ChatqStatusLine $jobs $blocks)
    foreach ($j in @($jobs | Where-Object { $_.state -in 'queued', 'running', 'needs-input', 'failed' })) {
        $t = [string]$j.title
        $t = Format-ChatqAutoTitle $t 30
        $s = switch ($j.state) { 'queued' { $eta[$j.id] } 'needs-input' { 'needs you' } default { $j.state } }
        if ($j.state -eq 'running') { $s += Get-ChatqPermitWaitText $j }
        $lines += "#$($j.seq) $t $d $s"
    }
    # each window with the time left until it resets, kept short for the
    # notification: when the figure was read only once it is 10 minutes old
    $now = Get-Date
    $use = @(Get-ChatqUsage | ForEach-Object {
            # a window the status line calls limited reads so here too, as
            # chatqlist has it, not a percent from before the limit
            Format-ChatqUsageEntry $_ @(Get-ChatqLimitedLabels $blocks $_.Provider) $now
        })
    if ($use) { $lines += $use -join " $d " }
    # the whole of it, status line and all, cut to 700 - never between the
    # two halves of an emoji in a title
    $text = $lines -join "`n"
    if ($text.Length -gt 700) {
        $n = 699
        if ([char]::IsHighSurrogate($text[$n - 1])) { $n-- }
        $text = $text.Substring(0, $n) + $script:ChatqEllipsis
    }
    return $text
}

#endregion

#region phone: chats you run yourself ------------------------------------------
# The watcher alerts about what it runs, and nothing else: a chat driven in
# VS Code or a terminal never passes through chatq, so the phone never heard
# that one of those waited on you or finished - a Join set up and never a
# push. The overlay reads every open chat's state each pass anyway, and
# tells the phone from there (Update-ChatqLiveAlerts): only while you are
# known to be away, and never from the overlay's own thread - an alert is
# written to data/outbox and a hidden process sends it (Send-ChatqOutbox),
# as Send-ChatqAlert sends any.

function Test-ChatqLiveAlertsOn {
    # config liveAlerts: on unless set to false
    param($Cfg)
    return (-not ($Cfg -and $Cfg.PSObject.Properties['liveAlerts'] -and $Cfg.liveAlerts -eq $false))
}

function Get-ChatqLiveAlertStatusText {
    # One line for chatnotify and the setup dialog: whether the chats you run
    # yourself reach the phone, and what stands in the way when nothing can
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    if (-not (Test-ChatqLiveAlertsOn $Cfg)) { return 'off - only what chatq runs reaches the phone' }
    # phoneWhilePresent makes Test-ChatqPhoneAway true whatever quietMinutes is
    $wp = Test-ChatqPhoneWhilePresent $Cfg
    $qm = Get-ChatqQuietMinutes $Cfg
    if ($qm -le 0 -and -not $wp) { return 'on, but quiet minutes is 0 - you never count as away, so none go' }
    if (-not $script:ChatqIsWindows) { return 'on - but only the Windows overlay sends them' }
    # An overlay on older code is no longer a case to name here: it restarts
    # on what is on disk within a minute or so (Test-ChatOverlayCodeChanged).
    $run = if (-not (Test-ChatqLockHeld $script:ChatOverlayLockPath)) { ' - the overlay is not running, so none go now (cyberdeck)' } else { '' }
    $when = if ($wp) { 'even while you use this PC' } else { "while you are away $qm min" }
    return "on - waiting on you or finished, $when$run"
}

function ConvertTo-ChatqLiveJob {
    # What a live alert says about its chat, in a job's shape: Send-ChatqAlert,
    # the reply link and the registry take it as they take a job. State
    # 'live' is the link's j=live; no id, no seq, nothing to requeue. The
    # chat's provider is the fields' own (a Codex or Antigravity rollout's
    # alert is read as that provider's talk), Claude's when they name none.
    param($Fields)
    $f = { param($n) $v = Get-ChatField $Fields $n; if ($v) { [string]$v } else { $null } }
    $prov = & $f 'provider'
    [pscustomobject]@{
        id = $null; seq = $null; sessionId = (& $f 'sessionId'); provider = $(if ($prov) { $prov } else { 'claude' }); title = (& $f 'title')
        path = (& $f 'path'); cwd = (& $f 'cwd'); home = (& $f 'home'); state = 'live'; live = $true
    }
}

function Get-ChatqLiveAlertConfig {
    # config.json for a pass of the overlay: looked at every 10 s at most, and
    # read again only once its write time moved. Kept in $Ctx.PhoneCfg.
    param($Ctx, [datetime]$Now)
    $pc = Get-ChatField $Ctx 'PhoneCfg'
    if ($pc -and [Math]::Abs(($Now - $pc.At).TotalSeconds) -lt 10) { return $pc.Cfg }
    $stamp = 0L
    try { if (Test-Path -LiteralPath $script:ChatqConfigPath) { $stamp = [System.IO.File]::GetLastWriteTimeUtc($script:ChatqConfigPath).Ticks } } catch {}
    if (-not $pc -or $pc.Stamp -ne $stamp) { $pc = @{ Stamp = $stamp; Cfg = (Get-ChatqConfig) } }
    $pc.At = $Now
    $Ctx.PhoneCfg = $pc
    return $pc.Cfg
}

function Get-ChatqLiveWaitWhat {
    # What a waiting chat waits for, in a few words: the registry's own
    # waitingFor, and the tool its transcript's last tool call names. $null
    # when neither says.
    param([object[]]$Entries, [string]$Path)
    $wf = $null
    foreach ($e in @($Entries)) {
        $w = Get-ChatField $e 'WaitingFor'
        if ($w -is [string] -and $w.Trim()) { $wf = $w.Trim(); break }
    }
    $tool = $null
    if ($Path) {
        $t = Read-ChatqTail $Path 262144
        if ($t) {
            $m = [regex]::Matches($t, '"type":"tool_use","id":"[^"]*","name":"([^"]+)"')
            if ($m.Count) { $tool = $m[$m.Count - 1].Groups[1].Value }
        }
    }
    if ($tool -eq 'AskUserQuestion') { $tool = 'a question' }
    elseif ($tool -eq 'ExitPlanMode') { $tool = 'the plan' }
    if ($wf -and $tool) { return "$wf ($tool)" }
    if ($wf) { return $wf }
    return $tool
}

function Get-ChatqLiveAlertText {
    # The words of a live alert. needs input: the chat, what it waits for,
    # its folder. done: the chat and the end of the reply, "asks:" before it
    # when it ends on a question - as the watcher's own done alert has it; a
    # turn the limit or a 529 cut off says that instead.
    # -Auto: auto-continue's state for the chat (Get-ChatqAutoState): a
    # continue it queued is said, else why it will not continue it
    param([string]$Event, [string]$Title, [string]$Cwd, [string]$Path, [object[]]$Entries, $Auto)
    $d = $script:ChatqDot
    if ($Event -eq 'needs input') {
        $what = Get-ChatqLiveWaitWhat $Entries $Path
        $t = "$Title $d waiting on you$(if ($what) { ": $what" })"
        $proj = if ($Cwd) { Split-Path ([string]$Cwd).TrimEnd('\', '/') -Leaf } else { '' }
        if ($proj) { $t += " $d $proj" }
        return $t
    }
    $turn = if ($Path) { Get-ChatqLastTurn $Path } else { $null }
    if ($turn -and $turn.Limit -and $Auto -and $Auto.State -in 'armed', 'due') { return "$Title $d stopped by the usage limit $d auto-continues $($Auto.At)" }
    if ($turn -and $turn.Limit) { return "$Title $d stopped by the usage limit$(if ($turn.ResetsAt) { " until $($turn.ResetsAt.ToString('HH:mm'))" })$(if ($Auto -and $Auto.Tag) { " $d $($Auto.Tag)" })" }
    if ($turn -and $turn.Overloaded) { return "$Title $d stopped - Claude was overloaded$(if ($Auto -and $Auto.State -in 'armed', 'due') { " $d auto-continues $($Auto.At)" })" }
    $x = ''
    if ($turn -and $turn.Type -eq 'assistant' -and $turn.Text) {
        $ex = Get-ChatqExcerpt ([string]$turn.Text) 200
        if ($ex) { $x = " $d $(if (Test-ChatqAsks ([string]$turn.Text)) { 'asks: ' })`"$ex`"" }
    }
    return "$Title $d finished$x"
}

function Test-ChatqSideTranscript {
    # a side chat's transcript says so on its first line
    param([string]$Path)
    $c = Read-ChatChunk $Path 4096
    if (-not $c -or -not $c.Head) { return $false }
    $nl = $c.Head.IndexOf("`n")
    $first = if ($nl -ge 0) { $c.Head.Substring(0, $nl) } else { $c.Head }
    return ($first -like '*"isSidechain":true*')
}

function Get-ChatqWatchedSessions {
    # The chats the watcher is running a job in right now, by session id: its
    # running jobs - the overlay's list of them when $Ctx has one - and the
    # jobs state.json names: its `runs`, or `current` where the file has no
    # runs (a watcher before the set)
    param($Ctx)
    $out = @{}
    $jobs = if ($Ctx -is [System.Collections.IDictionary] -and $Ctx.Contains('Jobs')) {
        @(foreach ($w in @($Ctx['Jobs'])) { $j = Get-ChatField $w 'Job'; if ($j) { $j } elseif ($w) { $w } })
    }
    else { @(Get-ChatqJobs) }
    foreach ($j in $jobs) { if ($j -and [string]$j.state -eq 'running' -and $j.sessionId) { $out[[string]$j.sessionId] = $true } }
    try {
        $st = Get-ChatqState
        $ids = @(Get-ChatField $st 'runs')
        if (-not $ids) { $ids = @(Get-ChatField $st 'current') }
        foreach ($cur in $ids) {
            $cur = [string]$cur
            if (-not $cur) { continue }
            $cj = @($jobs | Where-Object { $_ -and $_.id -eq $cur })[0]
            if (-not $cj) { $cj = Find-ChatqJob $cur -Exact }
            if ($cj -and $cj.sessionId) { $out[[string]$cj.sessionId] = $true }
        }
    }
    catch {}
    return $out
}

# Deferred: DEFERRED.md "Live alerts without the Windows overlay"
function Update-ChatqLiveAlerts {
    <#
    The phone told about the chats you run yourself, from each pass of the
    overlay's collector (Invoke-ChatOverlayCycle, the Windows host's only:
    $Ctx.WantPhone) and its -Live registry entries. Two events, the names
    phoneEvents filters by:
      needs input  a chat waiting on you for 20 s - a prompt answered at
                   once never alerts - priority 2
      done         a chat that went from busy to idle and stayed 5 s,
                   priority 1 - not one you stopped (Test-ChatStoppedByHand)
    A done waits while the chat's background work is out (-Background, what
    Update-ChatOverlayBackground gave; Test-ChatqLiveWorkOut), unless the
    turn needs you (Test-ChatqLiveNeedsYou), and counts from that work's end.
    A done whose turn the usage limit ended goes as limited instead
    (Send-ChatqLiveAlertFor): priority 0 with auto-continue's continue
    queued (Get-ChatqLiveAutoJob), else 1 - the done's own gates and
    3 minutes' memory apply.
    Only while you are known to be away (Test-ChatqUserAway): nothing at all
    otherwise, not the toast nor alerts.log - the overlay shows it. A done
    waits for that as long as it can still be news: away is known
    quietMinutes after the last input at most, so one that finished while
    nobody touched the PC is sent then, and one older than that is dropped.
    A needs input waits as long as the chat does. Which window is in front
    counts for nothing: the overlay's blue-dot rule (Test-ChatOverlayInFront)
    means you are looking at it, which holds only while input is recent - and
    then the away gate has already sent nothing, whichever window it was.
    Once away, nobody looks at the window in front; and one Code.exe owns
    every VS Code window, so that rule would silence every VS Code chat for
    good whenever VS Code was left in front. Never about a chat the watcher
    is running a job in, a registry entry that is not interactive or a side
    chat; once per chat and event every 3 minutes at most.
    Its own memory, in $Ctx.PhoneSeen by session id - state, since when, and
    when each event last went - never $Ctx.LastStatus or $Ctx.Unread. The
    first pass only notes what every chat is doing, so an overlay restarted
    with chats already waiting sends nothing; a chat counts only once a
    change has been seen, and a session gone is forgotten - except that the
    first pass after the gate was off (a phone channel and liveAlerts) arms a
    chat found waiting, and the 3 minutes' memory outlives the gate. A due
    event skipped at the PC is logged once per wait. Cheap when idle:
    config.json looked at every 10 s at most (Get-ChatqLiveAlertConfig), and
    nothing more when liveAlerts is off or no phone channel is set. Sending
    is Send-ChatqLiveAlert's. -Now is for the tests. Never throws.
    #>
    param($Ctx, [object[]]$Live, [datetime]$Now = (Get-Date), [hashtable]$Background = @{})
    try {
        $cfg = Get-ChatqLiveAlertConfig $Ctx $Now
        $phones = Test-ChatqPhoneChannel $cfg
        # off: forgotten, so that on again starts from a first pass - quiet,
        # except that a chat found waiting then is armed (PhoneGateWasOff;
        # an overlay restart starts with it unset, so its first pass stays
        # quiet). Each chat's Last and ToldAt are kept aside in PhoneLast: a
        # gate that flaps must not let a chat that alerted a minute ago alert
        # again. Only the first off pass keeps them; later ones have no seen.
        if (-not $phones -or -not (Test-ChatqLiveAlertsOn $cfg)) {
            $was = Get-ChatField $Ctx 'PhoneSeen'
            if ($was) {
                $keep = @{}
                foreach ($k in @($was.Keys)) { $keep[$k] = @{ Last = $was[$k].Last; ToldAt = $was[$k].ToldAt } }
                $Ctx.PhoneLast = $keep
            }
            $Ctx.PhoneSeen = $null
            $Ctx.PhoneGateWasOff = $true
            return
        }
        $rank = @{ waiting = 0; busy = 1; idle = 2 }
        $states = @{}
        $mine = @{}
        foreach ($e in @($Live)) {
            if (-not $e) { continue }
            $sid = [string](Get-ChatField $e 'SessionId')
            if (-not $sid) { continue }
            # a claude -p - chatq's own runs, a phone reply, anyone's script
            # - is no chat someone types in: told by a kind that is not
            # interactive, or by an SDK's entrypoint, as Claude Code 2.1.283
            # registers one interactive (S38 item 5)
            $kind = [string](Get-ChatField $e 'Kind')
            if ($kind -and $kind -ne 'interactive') { continue }
            if ([string](Get-ChatField $e 'Entrypoint') -cin $script:ChatSdkEntrypoints) { continue }
            $s = [string](Get-ChatField $e 'Status')
            $st = if ($s -in 'waiting', 'busy') { $s } else { 'idle' }
            # a chat open in two windows is at the more urgent of the two
            if (-not $states.ContainsKey($sid) -or $rank[$st] -lt $rank[$states[$sid]]) { $states[$sid] = $st }
            if (-not $mine.ContainsKey($sid)) { $mine[$sid] = [System.Collections.Generic.List[object]]::new() }
            $mine[$sid].Add($e)
        }
        $seen = Get-ChatField $Ctx 'PhoneSeen'
        $first = $null -eq $seen
        $wasOff = $false
        $kept = $null
        if ($first) {
            $seen = @{}; $Ctx.PhoneSeen = $seen
            # the gate came on again: a chat already waiting is armed, and
            # the 3-minute memory comes back; both used up by this pass
            $wasOff = [bool](Get-ChatField $Ctx 'PhoneGateWasOff')
            $kept = Get-ChatField $Ctx 'PhoneLast'
            $Ctx.PhoneGateWasOff = $false
            $Ctx.PhoneLast = $null
        }
        foreach ($sid in @($states.Keys)) {
            $m = $seen[$sid]
            if (-not $m) {
                $armed = $wasOff -and $states[$sid] -eq 'waiting'
                $seen[$sid] = @{ State = $states[$sid]; Since = $Now; From = $null; Armed = $armed; Settled = $false; Last = @{}; ToldAt = $null; Holds = $null }
                if ($kept -and $kept[$sid]) { $seen[$sid].Last = $kept[$sid].Last; $seen[$sid].ToldAt = $kept[$sid].ToldAt }
                continue
            }
            if ($m.State -ne $states[$sid]) { $m.From = $m.State; $m.State = $states[$sid]; $m.Since = $Now; $m.Armed = $true; $m.Settled = $false; $m.Holds = $null }
        }
        foreach ($k in @($seen.Keys)) { if (-not $states.ContainsKey($k)) { $seen.Remove($k) } }
        if ($first) {
            # the idle clock read once now: its first read compiles C# (5.1
            # starts csc), which on this thread stalls the panel a second or
            # more - as the overlay starts, not at the first finished turn
            $null = Get-ChatqIdleSeconds
            return
        }

        $quiet = Get-ChatqQuietMinutes $cfg
        $away = $null
        $watched = $null
        foreach ($sid in @($states.Keys)) {
            $m = $seen[$sid]
            if (-not $m.Armed -or $m.Settled) { continue }
            # a permission prompt held for the phone: its hook's push says it
            # (native/SPEC.md 5.5.9). The 20 s count from the request's end, so
            # a wait that outlives it is still told; the chat reads as waiting
            # for some seconds after the answer
            if ($m.State -eq 'waiting' -and (Test-ChatqPermitLiveWaits $sid $Now)) { $m.Since = $Now; continue }
            $held = ($Now - $m.Since).TotalSeconds
            # its background work is still out: the chat goes on when that
            # reports back, so it is not done yet. The wait counts from the
            # work's end - Since moves with each pass - and the 5 s after it
            # are time for the chat to wake. Holds: the turn read once per
            # idle spell
            if ($m.State -eq 'idle' -and $m.From -eq 'busy' -and ($m.Holds -or ($null -eq $m.Holds -and $held -ge 5)) -and
                -not (Get-ChatqLiveAutoJob $Ctx $sid) -and (Test-ChatqLiveWorkOut $Background[$sid] $Now)) {
                if ($null -eq $m.Holds) {
                    $m.Holds = -not (Test-ChatqLiveNeedsYou $Ctx $sid)
                    if ($m.Holds) { Write-ChatOverlayLog "phone: no done alert for $sid yet - its background work still runs" -Always }
                }
                if ($m.Holds) { $m.Since = $Now; continue }
            }
            $ev = $null
            if ($m.State -eq 'waiting' -and $held -ge 20) { $ev = 'needs input' }
            elseif ($m.State -eq 'idle' -and $m.From -eq 'busy' -and $held -ge 5) {
                # news for quietMinutes, or while the 3 minutes since the last
                # one about this chat hold it back, should they end later
                $news = [double]$quiet * 60
                foreach ($e in 'done', 'limited') {
                    if ($m.Last[$e]) { $news = [Math]::Max($news, ($m.Last[$e] - $m.Since).TotalSeconds + 180) }
                }
                if ($held -gt $news + 30) { $m.Settled = $true; continue }
                $ev = 'done'
            }
            if (-not $ev) { continue }
            # a turn the limit cut off that auto-continue queued "continue"
            # for: limited, about that job - Don't continue on the page - in
            # place of done (src/auto-continue.ps1)
            $autoJob = if ($ev -eq 'done') { Get-ChatqLiveAutoJob $Ctx $sid } else { $null }
            if ($autoJob) { $ev = 'limited' }
            if (-not (Test-ChatqPhoneEvent $cfg $ev)) { $m.Settled = $true; continue }
            # a turn you stopped yourself did not finish, and you know it -
            # read once, as its done comes due, at the PC or not: by the time
            # you leave, a /cost or /model typed after the Stop is the last
            # message, and the Stop no longer shows
            if ($ev -eq 'done' -and $m.HandRead -ne $m.Since) {
                $m.HandRead = $m.Since
                if (Test-ChatqLiveStoppedByHand $Ctx $sid $mine[$sid].ToArray()) {
                    $m.Settled = $true; Write-ChatOverlayLog "phone: no done alert for $sid - you stopped it"; continue
                }
            }
            if ($null -eq $away) { $away = Test-ChatqPhoneAway $cfg }
            # at the PC: nothing goes and nothing is settled - you see it there
            # or you do not, and away later can still send it while it is news
            # (said once per chat, event and wait: ToldAt is the Since it was
            # said for; -Always, since Write-ChatOverlayLog's own five minutes
            # would drop a new wait's line that the Rust port logs)
            if (-not $away) {
                if ($m.ToldAt -ne $m.Since) {
                    $m.ToldAt = $m.Since
                    Write-ChatOverlayLog "phone: no $ev alert for $sid yet - you are at the PC" -Always
                }
                continue
            }
            # the last one of these about this chat too recent: it waits
            $last = $m.Last[$ev]
            if ($last -and [Math]::Abs(($Now - $last).TotalMinutes) -lt 3) { continue }
            if ($null -eq $watched) { $watched = Get-ChatqWatchedSessions $Ctx }
            if ($watched[$sid]) { $m.Settled = $true; Write-ChatOverlayLog "phone: no $ev alert for $sid - the watcher is running a job in it"; continue }
            # the side-chat check, the title and the words, the outbox
            $null = Send-ChatqLiveAlertFor $Ctx $sid $ev $mine[$sid].ToArray() $autoJob $m $Now
        }
    }
    catch {
        try { Write-ChatOverlayLog "phone: $($_.Exception.Message)" } catch {}
    }
}

function Test-ChatqLiveWorkOut {
    # A chat's background work is still out (one of Update-ChatOverlayBackground's
    # answers): a workflow or an agent for as long as it runs; shells alone 20
    # minutes from the oldest one's start at most, as a queued run waits on
    # them (Resolve-ChatqLiveAction) - a dev server never ends
    param($Bg, [datetime]$Now)
    if (-not $Bg -or $Bg.Count -le 0) { return $false }
    if ($Bg.Count -gt $Bg.Shells) { return $true }
    if ($null -eq $Bg.Since) { return $false }
    return $Now -lt [DateTimeOffset]::FromUnixTimeMilliseconds([long]$Bg.Since).LocalDateTime.AddMinutes($script:ChatqShellWaitMinutes)
}

function Test-ChatqLiveNeedsYou {
    # The chat's turn ended on a question, or the usage limit or an overload
    # ended it: its alert waits for no background work. Nor does a turn you
    # stopped: that is told by its last message (Test-ChatStoppedByHand),
    # which a /cost typed during the wait would replace. Read from the
    # transcript the pass found
    param($Ctx, [string]$Sid)
    $texts = Get-ChatField $Ctx 'Text'
    $tx = if ($texts) { $texts[$Sid] } else { $null }
    if (-not $tx -or -not $tx.Path) { return $false }
    $lt = Get-ChatqLastTurn ([string]$tx.Path)
    return [bool]($lt -and ($lt.Limit -or $lt.Overloaded -or (Test-ChatStoppedByHand $lt) -or (Test-ChatqAsks ([string]$lt.Text))))
}

function Test-ChatqLiveStoppedByHand {
    # A turn you stopped yourself (Test-ChatStoppedByHand), read from the
    # chat's transcript: the pass's text for it, else found under its
    # config dir by the first of $Entries' folder (Update-ChatqLiveAlerts;
    # the Rust host's live-alert step, Invoke-ChatOverlayActStep)
    param($Ctx, [string]$Sid, [object[]]$Entries)
    $texts = Get-ChatField $Ctx 'Text'
    $tx = if ($texts) { $texts[$Sid] } else { $null }
    $hp = if ($tx -and $tx.Path) { [string]$tx.Path } else {
        $hd = [string](Get-ChatField $Ctx 'ClaudeHome'); if (-not $hd) { $hd = $script:ChatClaudeHome }
        Find-ChatOverlayTranscript $hd ([string](Get-ChatField @($Entries)[0] 'Cwd')) $Sid
    }
    return [bool]($hp -and (Test-ChatStoppedByHand (Get-ChatqLastTurn $hp)))
}

function Send-ChatqLiveAlertFor {
    <#
    One live alert past its gates (Update-ChatqLiveAlerts; the Rust host's
    live-alert step, Invoke-ChatOverlayActStep): 'side' for a side chat,
    nothing sent; else its title and words worked out, the alert handed to
    the outbox (Send-ChatqLiveAlert) and logged: 'sent'. $Entries are the
    chat's registry entries, $AutoJob auto-continue's job for a limited.
    A done whose turn the usage limit ended is sent as limited, job or not -
    unless phoneEvents leaves limited out, then it stays a done.
    $Seen, the chat's memory in $Ctx.PhoneSeen when given, is settled at
    the side check and once the title is known, and its Last[$Event] set
    to $Now then - where Update-ChatqLiveAlerts always set them.
    The overlay's host does the same itself (phonesteps::live_alert,
    native/overlay/collect/src/phonesteps.rs).
    #>
    param($Ctx, [string]$Sid, [string]$Event, [object[]]$Entries, $AutoJob, [hashtable]$Seen, [datetime]$Now = (Get-Date))
    $sid = $Sid
    $ev = $Event
    $autoJob = $AutoJob
    $e0 = @($Entries)[0]
    $cwd = [string](Get-ChatField $e0 'Cwd')
    $cfgDir = [string](Get-ChatField $Ctx 'ClaudeHome')
    if (-not $cfgDir) { $cfgDir = $script:ChatClaudeHome }
    # the title as the chat's row has it: what the pass read, else the
    # transcript's own records, else the registry's name for it. A
    # phone-made chat Claude has not titled yet goes by the neutral
    # title its jobs hold (Get-ChatqHeldTitle), never its prompt's
    # first line: the alert's text crosses the push service.
    $tx = $null
    $texts = Get-ChatField $Ctx 'Text'
    if ($texts) { $tx = $texts[$sid] }
    $path = if ($tx -and $tx.Path) { [string]$tx.Path } else { Find-ChatOverlayTranscript $cfgDir $cwd $sid }
    if ($path -and (Test-ChatqSideTranscript $path)) { if ($Seen) { $Seen.Settled = $true }; return 'side' }
    $title = $null
    if ($tx) { foreach ($c in @($tx.CustomTitle, $tx.Sidecar, $tx.AiTitle)) { if ($c) { $title = [string]$c; break } } }
    if (-not $title -and -not ($tx -and $tx.First) -and $path) {
        $r = Find-ChatTailRecords $path -Budget 1048576
        $title = if ($r.CustomTitle) { $r.CustomTitle } elseif ($r.AiTitle) { $r.AiTitle } else { $null }
    }
    if (-not $title) { $title = Get-ChatqHeldTitle ([pscustomobject]@{ Provider = 'claude'; Id = $sid; Titled = $null }) }
    if (-not $title -and $tx -and $tx.First) { $title = [string]$tx.First }
    if (-not $title) { $title = [string](Get-ChatField $e0 'Name') }
    $title = if ($title) { Format-ChatTitle $title 60 } else { 'a chat' }
    # the chat's config dir, $null for the default one - a prompt sent
    # back to it is queued under that dir (Invoke-ChatqReply)
    $default = Join-Path $HOME '.claude'
    $jobHome = if ([string]::Equals($cfgDir.TrimEnd('\', '/'), $default.TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)) { $null } else { $cfgDir }
    if ($Seen) { $Seen.Settled = $true; $Seen.Last[$ev] = $Now }
    # A turn the usage limit ended did not finish: it alerts as the limit it
    # is, with a continue queued or not (a done's check mark and green would
    # say the work was done). After the memory above, which the gates keep
    # on the event they chose. Only when phoneEvents lets limited through: the
    # gates ran on done, and a list holding done but not limited would
    # otherwise swallow, at Send-ChatqAlert's own phone check, an alert that
    # went out as done before - the turn then stays a done for that phone.
    if ($ev -eq 'done' -and $path -and (Test-ChatqPhoneEvent (Get-ChatqLiveAlertConfig $Ctx $Now) 'limited')) { $lt = Get-ChatqLastTurn $path; if ($lt -and $lt.Limit) { $ev = 'limited' } }
    $autoSt = $(if (Get-ChatField $Ctx 'AutoStates') { $Ctx.AutoStates[$sid] } else { $null })
    # priority 0 only for a limited with a continue waiting - nothing to do
    # but see it; with none queued you are the one who must act, as for a done
    $alert = [ordered]@{
        event = $ev; text = (Get-ChatqLiveAlertText $ev $title $cwd $path @($Entries) -Auto $autoSt); priority = $(if ($ev -eq 'needs input') { 2 } elseif ($ev -eq 'limited' -and $autoJob) { 0 } else { 1 })
        sessionId = $sid; title = $title; cwd = $cwd; path = $path; home = $jobHome
    }
    if ($autoJob) { $alert['jobId'] = [string]$autoJob.id }
    $null = Send-ChatqLiveAlert $alert
    Write-ChatOverlayLog "phone: $ev alert for $sid ($title) handed to the outbox" -Always
    return 'sent'
}

# Deferred: DEFERRED.md "Answering the reset ask from the phone"
function Send-ChatqResetAskAlert {
    <#
    The reset ask on the phone (Invoke-ChatOverlayCycle, for the cut-offs
    it announced - the limit's, and a VS Code window's restart's, worded
    by Format-ChatqAskHead): one alert, event limited, about several chats and so
    about no one session - the reply page offers Status alone, as for any
    alert about no chat. Answering is at the PC. The gates are
    Update-ChatqLiveAlerts' own: a phone channel set, liveAlerts on,
    phoneEvents letting limited through, and you away. Returns 'wait' while
    you are at the PC (the caller keeps the keys and asks again), 'off' when
    it is not to go or could not, 'sent' once handed to the outbox. Never
    throws. The overlay's host does this itself (phonesteps::ask_phone,
    native/overlay/collect/src/phonesteps.rs).
    #>
    param($Ctx, $Ask, [string[]]$Keys, [datetime]$Now = (Get-Date))
    try {
        if (-not $Ask -or -not @($Keys).Count) { return 'off' }
        $cfg = Get-ChatqLiveAlertConfig $Ctx $Now
        $phones = Test-ChatqPhoneChannel $cfg
        if (-not $phones -or -not (Test-ChatqLiveAlertsOn $cfg) -or -not (Test-ChatqPhoneEvent $cfg 'limited')) { return 'off' }
        if (-not (Test-ChatqPhoneAway $cfg)) { return 'wait' }
        $n = [int]$Ask.Count
        $chats = "$n chat$(if ($n -ne 1) { 's' })"
        # event limited for chats a VS Code window's restart cut off too: the
        # same ask, and phoneEvents has no word of its own for it
        $alert = [ordered]@{
            event = 'limited'; priority = 0
            text = "$(Format-ChatqAskHead $Ask $Now) $($script:ChatqDot) $(Format-ChatqAskCount $Ask) can continue - answer on the PC"
            sessionId = $null; title = $null; cwd = $null; path = $null; home = $null
        }
        $null = Send-ChatqLiveAlert $alert
        Write-ChatOverlayLog "phone: reset alert for $chats handed to the outbox" -Always
        return 'sent'
    }
    catch {
        try { Write-ChatOverlayLog "phone: reset alert: $($_.Exception.Message)" } catch {}
        return 'off'
    }
}

function Send-ChatqLiveAlert {
    <#
    One live alert on its way: written to data/outbox/<random>.json - the
    event, the text, the priority and the chat - and one hidden process
    started to send it (Start-ChatqOutboxSender), unless one runs already:
    its lock held means it looks at the folder again before it leaves. The
    overlay's window thread waits on nothing the network does. Returns the
    file's path. $script:ChatqLiveSendSeam (tests) gets the alert in place
    of the process. The overlay's host writes the same file
    (chatq_core::outbox::write, native/crates/chatq-core/src/outbox.rs).
    #>
    param($Alert)
    $g = { param($n) Get-ChatField $Alert $n }
    $o = [ordered]@{
        v = 1; at = (Get-ChatqStamp); event = [string](& $g 'event'); text = [string](& $g 'text'); priority = [int](& $g 'priority')
        sessionId = [string](& $g 'sessionId'); title = [string](& $g 'title'); cwd = [string](& $g 'cwd'); path = [string](& $g 'path')
        home = $(if (& $g 'home') { [string](& $g 'home') } else { $null })
    }
    # the chat's provider when the alert names one (ConvertTo-ChatqLiveJob)
    if (& $g 'provider') { $o['provider'] = [string](& $g 'provider') }
    # the job it is about, when there is one: auto-continue's limited alert
    if (& $g 'jobId') { $o['jobId'] = [string](& $g 'jobId') }
    # a usage heads-up's kind (Update-ChatqUsageAlerts): about no chat at all
    if (& $g 'kind') { $o['kind'] = [string](& $g 'kind') }
    New-ChatqDir $script:ChatqOutboxDir
    $f = Join-Path $script:ChatqOutboxDir ((New-ChatqRandomName 16) + '.json')
    Save-ChatqJson $f $o
    if ($script:ChatqLiveSendSeam) { $null = & $script:ChatqLiveSendSeam ([pscustomobject]$o); return $f }   # tests
    if (-not (Test-ChatqLockHeld $script:ChatqOutboxLockPath)) { $null = Start-ChatqOutboxSender }
    return $f
}

# Deferred: DEFERRED.md "Live alerts without the Windows overlay"
# Deferred: DEFERRED.md "The Windows PowerShell path built in eight places"
function Get-ChatqOutboxLaunch {
    <#
    How the outbox's sender starts: @{ Exe; Args; Command }. Windows
    PowerShell on Windows - every Windows has it - and the PowerShell this
    runs in elsewhere; hidden, no profile, -ExecutionPolicy Bypass for that
    process alone. It dot-sources the script with CHATQ_OVERLAY set, which
    binds no keys and starts no watcher on load, then drops that and
    PSExecutionPolicyPreference - a watcher Send-ChatqAlert starts to listen
    for a reply must not inherit either - and runs Send-ChatqOutbox. The
    provider homes go along, as for the console's launch, and from pwsh 7 the
    module path is Windows PowerShell's own again: the process inherits
    pwsh's, which lists pwsh's modules ahead of Windows PowerShell's, and the
    first cmdlet from one of those - ConvertTo-SecureString, which every saved
    secret goes through - fails to load there. A failure to load lands in
    data/logs/outbox.log. The overlay's host encodes the same command
    (launch::ps_outbox_command, native/crates/chatq-core/src/launch.rs),
    for where its own sender, chatqd outbox, is not the one.
    #>
    param([string]$Path = $script:ChatqScriptPath)
    $q = { param($s) "'" + [System.Management.Automation.Language.CodeGeneration]::EscapeSingleQuotedStringContent([string]$s) + "'" }
    $win = [bool]$script:ChatqIsWindows
    $exe = if ($win) { Join-Path $(if ($env:SystemRoot) { $env:SystemRoot } else { 'C:\Windows' }) 'System32\WindowsPowerShell\v1.0\powershell.exe' } else { (Get-Process -Id $PID).Path }
    $pre = ''
    if ($win -and $PSVersionTable.PSEdition -eq 'Core') {
        $pre = "`$env:PSModulePath = [Environment]::GetFolderPath('MyDocuments') + '\WindowsPowerShell\Modules;' + `$env:ProgramFiles + '\WindowsPowerShell\Modules;' + " +
        "`$PSHOME + '\Modules;' + [Environment]::GetEnvironmentVariable('PSModulePath', 'Machine'); "
    }
    $pre += '$env:CHATQ_OVERLAY=''1''; '
    foreach ($n in 'CLAUDE_CONFIG_DIR', 'CODEX_HOME', 'CHATQ_CLAUDE', 'CHATQ_CODEX', 'CHATQ_GH') {
        $v = [Environment]::GetEnvironmentVariable($n)
        if ($v) { $pre += "`$env:$n=$(& $q $v); " }
    }
    $log = Join-Path $script:ChatqLogDir 'outbox.log'
    $drop = "Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference', 'env:CHATQ_OVERLAY' -EA SilentlyContinue"
    $cmd = $pre + "try { . $(& $q $Path); $drop; `$null = Send-ChatqOutbox } catch { try { [void][IO.Directory]::CreateDirectory($(& $q $script:ChatqLogDir)); " +
    "[IO.File]::AppendAllText($(& $q $log), (Get-Date).ToString('o') + '  the sender failed: ' + `$_.Exception.Message + [char]10) } catch {} }"
    $enc = [Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes($cmd))
    $argv = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass')
    # pwsh off Windows has no window to hide, and says so
    if ($win) { $argv += @('-WindowStyle', 'Hidden') }
    $argv += @('-EncodedCommand', $enc)
    return [pscustomobject]@{ Exe = $exe; Args = $argv; Command = $cmd }
}

function Start-ChatqOutboxSender {
    # the hidden process Get-ChatqOutboxLaunch describes; $false when it
    # could not be started, which the log says. The overlay's host starts it
    # itself (outbox::kick, native/overlay/collect/src/outbox.rs)
    $l = Get-ChatqOutboxLaunch
    $sp = @{ FilePath = $l.Exe; ArgumentList = $l.Args }
    if ($script:ChatqIsWindows) { $sp['WindowStyle'] = 'Hidden' }
    try { $null = Start-Process @sp; return $true }
    catch { Write-ChatqOutboxLog "the sender could not be started: $($_.Exception.Message)"; return $false }
}

function Write-ChatqOutboxLog {
    # data/logs/outbox.log, rolled at 1 MB: what the sender did with each alert
    param([string]$Text)
    try {
        Add-ChatqLogLine 'outbox.log' ($Text -replace '[\r\n]+', ' ')
    }
    catch {}
}

function Send-ChatqOutboxFile {
    # One alert off the outbox: sent through Send-ChatqAlert as about its
    # chat (ConvertTo-ChatqLiveJob), or dropped unsent when it is older than
    # -MaxAgeMinutes or no alert at all; deleted either way. $true when sent.
    # chatqd outbox does the same (native/crates/chatq-send/src/outbox.rs)
    param([string]$Path, [int]$MaxAgeMinutes = 30)
    $name = Split-Path $Path -Leaf
    $a = Read-ChatqJson $Path
    $sent = $false
    if (-not $a -or -not (Get-ChatField $a 'event')) { Write-ChatqOutboxLog "${name}: not an alert - dropped" }
    else {
        $at = ConvertTo-ChatqDate (Get-ChatField $a 'at')
        if (-not $at) { $at = try { [System.IO.File]::GetLastWriteTime($Path) } catch { Get-Date } }
        $age = ((Get-Date) - $at).TotalMinutes
        if ($age -gt $MaxAgeMinutes) { Write-ChatqOutboxLog "${name}: $($a.event) dropped unsent - $([int]$age) min old" }
        else {
            # an alert about no chat - a usage heads-up - goes with no job,
            # so its link is jobless (x=1); one with a job goes about that
            # job while it still waits - the link then takes a skip - else
            # about the chat you run yourself
            $about = if (Get-ChatField $a 'sessionId') { ConvertTo-ChatqLiveJob $a } else { $null }
            $jid = [string](Get-ChatField $a 'jobId')
            if ($jid) { $fj = Find-ChatqJob $jid -Exact; if ($fj -and $fj.state -eq 'queued') { $about = $fj } }
            # A VS Code task's (Update-ChatqTaskAlerts): no chat, but a name -
            # the alert is titled with it and wears the task's mark
            # (Get-ChatqAlertLook), and its kind is no usage kind
            $isTask = [string](Get-ChatField $a 'kind') -eq 'task'
            if ($isTask) { $about = [pscustomobject]@{ title = [string](Get-ChatField $a 'title'); task = $true } }
            # its words are as old as the file: an answer is judged from then
            $ok = Send-ChatqAlert ([string]$a.event) ([string]$a.text) ([int]$a.priority) -Job $about -UsageKind $(if ($isTask) { '' } else { [string](Get-ChatField $a 'kind') }) -SeenAt $at
            $sent = $true
            Write-ChatqOutboxLog "${name}: $($a.event) $(if ($ok) { 'sent' } else { 'not sent' }) - $(@($script:ChatqAlertReport) -join ', ')"
        }
    }
    Remove-Item -LiteralPath $Path -Force -EA SilentlyContinue
    return $sent
}

function Send-ChatqOutbox {
    <#
    The sender: every alert in data/outbox, oldest first, each deleted once
    it went (Send-ChatqOutboxFile), holding data/outbox.lock with no sharing
    all the while - an overlay that finds it held only writes its file. The
    folder is listed again until it is empty, and once more after the lock
    is let go: a file written just before that, by an overlay that still saw
    the lock held, is taken too (the lock again, or left to the sender that
    has it by then). A sender that cannot have the lock leaves at once.
    Returns how many were sent. Its Rust twin is send_all
    (native/crates/chatq-send/src/outbox.rs).
    #>
    param([int]$MaxAgeMinutes = 30)
    # quiet hours over with alerts held: the summary first - the overlay
    # starts this sender for that alone (Update-ChatqHeldKick)
    try { if (Test-ChatqHeldWaiting) { $null = Send-ChatqHeldSummary } } catch {}
    $done = @{}
    $n = 0
    $list = {
        @(Get-ChildItem -LiteralPath $script:ChatqOutboxDir -Filter *.json -File -EA SilentlyContinue |
                Where-Object { $_.Name -like '*.json' -and -not $done.ContainsKey($_.Name) } | Sort-Object LastWriteTimeUtc, Name)
    }
    while ($true) {
        $lock = $null
        for ($try = 0; $try -lt 5 -and -not $lock; $try++) {
            try { New-ChatqDir $script:ChatqData; $lock = [System.IO.File]::Open($script:ChatqOutboxLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
            catch { Start-Sleep -Milliseconds 40 }
        }
        if (-not $lock) { return $n }
        try {
            while ($true) {
                $files = & $list
                if (-not $files.Count) { break }
                foreach ($f in $files) {
                    # once each, whatever happens: a file that cannot be deleted
                    # is not sent again and again
                    $done[$f.Name] = $true
                    try { if (Send-ChatqOutboxFile $f.FullName $MaxAgeMinutes) { $n++ } }
                    catch { Write-ChatqOutboxLog "$($f.Name): $($_.Exception.Message)" }
                }
            }
        }
        finally { $lock.Dispose() }
        if (-not (& $list).Count) { return $n }
    }
}

#endregion

#region phone: Join devices -----------------------------------------------------

function Get-ChatqJoinDevicesUrl {
    param([string]$ApiKey)
    return 'https://joinjoaomgcd.appspot.com/_ah/api/registration/v1/listDevices?apikey=' + [Uri]::EscapeDataString(([string]$ApiKey).Trim())
}

function ConvertFrom-ChatqJoinDevices {
    <#
    Join's listDevices answer as @{ Error; Devices = @(@{ Id; Name; Type;
    Model }) }, with Join's own groups after the devices - the setup dialog
    fetches the JSON itself, off its window's thread, and reads it here.
    #>
    param([string]$Json)
    $groups = @(
        [pscustomobject]@{ Id = 'group.phone'; Name = 'all phones'; Type = 'group'; Model = $null }
        [pscustomobject]@{ Id = 'group.android'; Name = 'all Android'; Type = 'group'; Model = $null }
        [pscustomobject]@{ Id = 'group.all'; Name = 'every device'; Type = 'group'; Model = $null }
    )
    $err = $null
    $code = $null
    $list = @()
    try {
        $o = $Json | ConvertFrom-Json
        if (-not $o) { $err = 'Join sent back nothing'; $code = 'join-error' }
        elseif ($o.userAuthError) { $err = 'Join refused the API key'; $code = 'join-refused' }
        elseif (-not $o.success) { $err = if ($o.errorMessage) { [string]$o.errorMessage } else { 'Join did not list the devices' }; $code = 'join-error' }
        else {
            $list = @(foreach ($r in @($o.records)) {
                    if ($r -and $r.deviceId) { [pscustomobject]@{ Id = [string]$r.deviceId; Name = [string]$r.deviceName; Type = $r.deviceType; Model = [string]$r.model } }
                })
        }
    }
    catch { $err = 'Join sent back something that is not JSON'; $code = 'join-error' }
    [pscustomobject]@{ Error = $err; Code = $code; Devices = @($list) + $groups }
}

function Get-ChatqJoinDevices {
    # the devices on a Join account, for chatnotify -Devices; never throws
    param([string]$ApiKey)
    if (-not ([string]$ApiKey).Trim()) { $r = ConvertFrom-ChatqJoinDevices '{"success":true,"records":[]}'; $r.Error = 'no Join API key'; $r.Code = 'no-key'; return $r }
    $url = Get-ChatqJoinDevicesUrl $ApiKey
    try {
        $json = if ($script:ChatqJoinDevicesSeam) { [string](& $script:ChatqJoinDevicesSeam $url) }   # tests
        else {
            Enable-ChatqTls12
            $w = Invoke-WebRequest -Uri $url -Method Get -TimeoutSec 15 -UseBasicParsing
            (New-Object System.Text.UTF8Encoding $false).GetString($w.RawContentStream.ToArray())
        }
    }
    catch {
        $r = ConvertFrom-ChatqJoinDevices '{"success":true,"records":[]}'
        $r.Error = "could not reach Join: $($_.Exception.Message)"
        $x = $_.Exception
        $r.Code = 'join-unreachable'
        while ($x) {
            if ($x -is [System.Net.WebException] -and $x.Status -eq [System.Net.WebExceptionStatus]::Timeout) { $r.Code = 'join-timeout'; break }
            if ($x -is [System.TimeoutException] -or $x -is [System.Threading.Tasks.TaskCanceledException]) { $r.Code = 'join-timeout'; break }
            $x = $x.InnerException
        }
        return $r
    }
    return (ConvertFrom-ChatqJoinDevices $json)
}

#endregion
