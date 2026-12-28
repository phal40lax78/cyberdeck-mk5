# Cyberdeck Mk.5, src/phone-board.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region phone: the board and any chat, from the phone ---------------------------
# The paired phone opens the reply page from a bookmark - no alert - and gets
# the overlay's board on it: usage, the chats waiting, working, cut off and
# idle, the queue and the recent ones.
# It asks for it, and for everything it does there, with a sealed
# message of its own to the reply topic: "chatq3c." + cid, keyed from the
# phone's key D and the message's own id (Unprotect-ChatqComposeMessage), and
# bound to no alert. The PC answers on the down topic (Send-ChatqDown), under
# the request's cid, so the page asks ntfy.sh for exactly its answer.
#
# Nothing the phone sends names a session, a job or a folder: the board hands
# out handles - six random letters, kept in replies.json picks for
# reply.hours - and every act names one. A handle is bound to its kind (a
# chat takes send, read, continue, open, seen, unseen, archive and delete; a
# job now, skip, stop, retry and allow; a folder new), and a send and the last
# five also carry the first 8 of the session id, a job act the job's number,
# so a handle that came to mean something else is refused, not acted on. Every job made or requeued here runs within
# reply.maxMode, as a reply's does; a new chat in reply.newMode, capped too.
#
# The order is Receive-ChatqReply's: a nonce seen before is dropped without a
# word; then what the message uses up - its nonce, how far polling got, the
# act counted for the hour - is saved, and only then is anything done. A
# refusal is answered (the MAC checked out, so it is the phone) at most once
# a minute. Nothing is sent or waited on inside the replies lock.

# per act: how old a message may be (seconds), what it counts against in an
# hour, and the kind of handle it names
$script:ChatqComposeActs = @{
    board = @{ Age = 600; Class = 'board'; Kind = $null }
    list = @{ Age = 600; Class = 'look'; Kind = $null }
    status = @{ Age = 600; Class = 'look'; Kind = $null }
    # Web Push from the page (native/SPEC.md 2.13): chatqd's, answered here
    # only to say so
    push = @{ Age = 600; Class = 'push'; Kind = $null }
    read = @{ Age = 600; Class = 'read'; Kind = 'chat' }
    # a page of the talk before the last answer: its own class, so paging a long chat does not use up read's
    earlier = @{ Age = 600; Class = 'earlier'; Kind = 'chat' }
    send = @{ Age = 3600; Class = 'change'; Kind = 'chat' }
    continue = @{ Age = 3600; Class = 'change'; Kind = 'chat' }
    new = @{ Age = 3600; Class = 'change'; Kind = 'folder' }
    now = @{ Age = 3600; Class = 'change'; Kind = 'job' }
    skip = @{ Age = 3600; Class = 'change'; Kind = 'job' }
    stop = @{ Age = 3600; Class = 'change'; Kind = 'job' }
    retry = @{ Age = 3600; Class = 'change'; Kind = 'job' }
    allow = @{ Age = 3600; Class = 'change'; Kind = 'job' }
    # an answer to the question a chat waits on (src/ask.ps1)
    answer = @{ Age = 3600; Class = 'change'; Kind = 'chat' }
    # the chat itself, as the overlay's chip and the desk device have it. 10
    # minutes and no more: one that waited out a sleep of the PC is not done
    # an hour later, when nobody has it in mind. seen and unseen are the
    # overlay's read and unread: read is the last answer here
    open = @{ Age = 600; Class = 'mark'; Kind = 'chat' }
    seen = @{ Age = 600; Class = 'mark'; Kind = 'chat' }
    unseen = @{ Age = 600; Class = 'mark'; Kind = 'chat' }
    archive = @{ Age = 600; Class = 'remove'; Kind = 'chat' }
    delete = @{ Age = 600; Class = 'remove'; Kind = 'chat' }
}
# how many of each in the last hour: a board is asked every 30 s while the
# page is up, a list or a status now and then; what changes the queue, and
# new chats above all, far less - and what takes a chat away least but those
$script:ChatqComposeLimits = @{ board = 120; look = 30; read = 20; earlier = 60; change = 20; new = 5; mark = 30; remove = 10; push = 20 }
# the acts whose outcome only the page that asked waits for: refused, they are
# not pushed as well. A mark or an open that did not happen loses nothing
$script:ChatqComposeQuiet = @('board', 'list', 'status', 'read', 'earlier', 'open', 'seen', 'unseen', 'push')
# the last board built, and when (At, Body): a board asked again within 10 s
# is sent as it was. A scan's rows are kept 40 s (Scan, ScanAt) and built on
# again, with the queue and each row's jobs read afresh
# (Get-ChatqPhoneBoardAnswer)
$script:ChatqBoardCache = $null
# the scan's cut-off look by transcript, kept between boards
$script:ChatqBoardCutCache = @{}
# a chat's folder and mode as the list read them, by path and write time
$script:ChatqPhoneMetaCache = @{}
# when the phone's 429 count last toasted (Write-ChatqPhoneLimited)
$script:ChatqPhoneLimitedAt = $null

#region settings

function Get-ChatqDownChanges {
    <#
    Set-ChatqNotifyConfig's keys for the PC -> phone channel, checked before
    anything is saved: FullText (on/off/bool), FullMax (2000 to 200000),
    Compose (on/off/bool), NewMode (a mode on the ladder), Listen (alerts or
    always), Tunnel (this PC's VS Code Remote Tunnel name, or off - '' in
    the result), Relay (the address the phone's page talks to, or off - ''
    in the result). @{ Error; Full; FullMax; Compose; NewMode; Listen;
    Tunnel; Relay } - a key not given is $null. -Say is the caller's way to
    say a line.
    #>
    param([hashtable]$Ch, $Say)
    $r = @{ Error = $null; Full = $null; FullMax = $null; Compose = $null; NewMode = $null; Listen = $null; Tunnel = $null; Relay = $null }
    $given = { param($k) $Ch.ContainsKey($k) -and $null -ne $Ch[$k] -and '' -ne $Ch[$k] }
    if (& $given 'FullText') {
        $r.Full = ConvertFrom-ChatqOnOff $Ch['FullText']
        if ($null -eq $r.Full) { & $Say "-FullText takes on or off, not '$($Ch['FullText'])'" 'Yellow'; $r.Error = 'bad full text value'; return $r }
    }
    if (& $given 'FullMax') {
        $n = $Ch['FullMax'] -as [int]
        if ($null -eq $n -or $n -lt 2000 -or $n -gt 200000) { & $Say "the whole answer's length: a whole number from 2000 to 200000, not '$($Ch['FullMax'])'" 'Yellow'; $r.Error = 'bad full max'; return $r }
        $r.FullMax = $n
    }
    if (& $given 'Compose') {
        $r.Compose = ConvertFrom-ChatqOnOff $Ch['Compose']
        if ($null -eq $r.Compose) { & $Say "-Compose takes on or off, not '$($Ch['Compose'])'" 'Yellow'; $r.Error = 'bad compose value'; return $r }
    }
    if (& $given 'NewMode') {
        $want = ([string]$Ch['NewMode']).Trim()
        $r.NewMode = @($script:ChatqModeLadder | Where-Object { $_ -ceq $want })[0]
        if (-not $r.NewMode) { & $Say "a new chat's mode is one of: $($script:ChatqModeLadder -join ', ')" 'Yellow'; $r.Error = 'bad new mode'; return $r }
    }
    if (& $given 'Listen') {
        $l = ([string]$Ch['Listen']).Trim().ToLower()
        if ($l -notin 'alerts', 'always') { & $Say "-Listen takes alerts or always, not '$($Ch['Listen'])'" 'Yellow'; $r.Error = 'bad listen value'; return $r }
        $r.Listen = $l
    }
    if (& $given 'Tunnel') {
        $t = ([string]$Ch['Tunnel']).Trim()
        if ($t -eq 'off') { $r.Tunnel = '' }
        elseif ($t -cmatch $script:ChatqTunnelNameRx) { $r.Tunnel = $t }
        else { & $Say "-Tunnel takes the tunnel's name as code tunnel says it (letters, digits, - and _), or off - not '$t'" 'Yellow'; $r.Error = 'bad tunnel name'; return $r }
    }
    if (& $given 'Relay') {
        $u = ([string]$Ch['Relay']).Trim()
        if ($u -eq 'off') { $r.Relay = '' }
        else {
            $r.Relay = ConvertTo-ChatqRelayUrl $u
            if (-not $r.Relay) { & $Say "-Relay takes an https address with no user, ? or # in it, or off - not '$u'" 'Yellow'; $r.Error = 'bad relay'; return $r }
        }
    }
    return $r
}

function Set-ChatqDownChanges {
    # what Get-ChatqDownChanges let through, into config.json's reply block
    # (not saved here); $true when anything changed
    param($Cfg, $D, $Say)
    if (-not $D) { return $false }
    $any = $false
    $rp = if ($Cfg.PSObject.Properties['reply'] -and $Cfg.reply) { $Cfg.reply } else { [pscustomobject]@{} }
    $cap = (Get-ChatqReplyConfig $Cfg).MaxMode
    if ($null -ne $D.Full) {
        Set-ChatqProp $rp 'full' ([bool]$D.Full); $any = $true
        $via = if ((Get-ChatqReplyConfig $Cfg).Keep) { 'kept by the relay' } else { 'through ntfy.sh' }
        & $Say $(if ($D.Full) { "the whole answer goes to the phone with done, needs input, failed and limited - sealed, $via" } else { 'whole answers off - the phone gets the alert''s excerpt only' }) 'Green'
    }
    if ($null -ne $D.FullMax) { Set-ChatqProp $rp 'fullMax' ([int]$D.FullMax); $any = $true; & $Say "a whole answer is $($D.FullMax) characters at most - the end is kept" 'Green' }
    if ($null -ne $D.Compose) {
        Set-ChatqProp $rp 'compose' ([bool]$D.Compose); $any = $true
        $in = if ($cap -ceq $script:ChatqKeepMode) { "in the chat's own mode" } else { "in $cap at most" }
        & $Say $(if ($D.Compose) { "the phone's board can queue to any chat, act on the queue and start new chats - $in" } else { 'the phone takes no chats but its alerts''' }) 'Green'
    }
    if ($D.NewMode) {
        Set-ChatqProp $rp 'newMode' $D.NewMode; $any = $true
        $lim = Limit-ChatqPhoneMode $D.NewMode $cap
        & $Say "a chat started from the phone runs in $($lim.Mode)$(if ($lim.Capped) { " - $($D.NewMode) is above the phone's limit" })" 'Green'
    }
    if ($D.Listen) {
        Set-ChatqProp $rp 'listen' $D.Listen; $any = $true
        if ($D.Listen -eq 'always') { & $Say 'listening all the time while a phone is paired - a hidden PowerShell stays running and asks ntfy.sh every 20 s' 'Green' }
        else { & $Say 'listening only while an alert is out' 'Green' }
    }
    if ($null -ne $D.Tunnel) {
        if ($D.Tunnel) {
            Set-ChatqProp $rp 'tunnel' ([string]$D.Tunnel); $any = $true
            & $Say "the phone's board links to https://vscode.dev/tunnel/$($D.Tunnel) - the name goes sealed, with the board only; chatq does not start the tunnel" 'Green'
        }
        else {
            if ($rp.PSObject.Properties['tunnel']) { $rp.PSObject.Properties.Remove('tunnel'); $any = $true }
            & $Say 'the phone''s board has no link to VS Code' 'Green'
        }
    }
    if ($null -ne $D.Relay) {
        $rcWas = Get-ChatqReplyConfig $Cfg
        $was = [string]$rcWas.Relay
        # a pairing made before its relay was noted: note the one it had, so
        # nothing is kept where this phone does not look (Get-ChatqReplyConfig)
        if ($rcWas.Paired -and $was -cne [string]$D.Relay -and -not $rp.PSObject.Properties['pairedRelay']) { Set-ChatqProp $rp 'pairedRelay' $was; $any = $true }
        if ($D.Relay) { Set-ChatqProp $rp 'relay' ([string]$D.Relay); $any = $true; & $Say "the phone talks to the relay $($D.Relay), not ntfy.sh - and what the PC sends the phone is kept there" 'Green' }
        else {
            if ($rp.PSObject.Properties['relay']) { $rp.PSObject.Properties.Remove('relay'); $any = $true }
            & $Say 'the phone talks to ntfy.sh itself' 'Green'
        }
        # the address travels in the pairing link, so a paired phone has the one
        # its pairing carried (reply.pairedRelay, noted above if it was not):
        # changed back to that one, there is nothing to pair again for
        if ($was -cne [string]$D.Relay -and $rcWas.Paired -and [string](ConvertTo-ChatqRelayUrl $rp.pairedRelay) -cne [string]$D.Relay) { & $Say 'the phone uses it from its next pairing: pair again' 'Yellow' }
    }
    if ($any) { Set-ChatqProp $Cfg 'reply' $rp }
    return $any
}

function Update-ChatqReplyStanding {
    # After a save - chatnotify, the setup window: listening all the time
    # begins (-Listen always), with a watcher started to do it when none
    # runs, or ends (-Listen alerts), so the setting holds from now, not from
    # the next shell.
    param($D, $Cfg)
    try {
        if (-not $D -or -not $D.Listen) { return }
        if ($D.Listen -ne 'always') { $null = Stop-ChatqReplyStanding; return }
        if ((Start-ChatqReplyStanding $Cfg) -and $env:CHATQ_WATCHER -ne '1' -and -not (Test-ChatqWatcherAlive)) { $null = Start-ChatqWatcherProcess }
    }
    catch {}
}

function Get-ChatqBoardStatusParts {
    # Get-ChatqPhoneStatusText's words for this channel: listening all the
    # time, and whether whole answers go
    param($Rc, $State)
    $out = @()
    if ($Rc.Listen -eq 'always') {
        $out += if ($State -and $State.standing) { 'listening all the time' } else { 'listens all the time from the next shell (a stop ended it)' }
    }
    $out += if ($Rc.Full) { 'whole answers on' } else { 'whole answers off' }
    return $out
}

function Write-ChatqBoardNotifyStatus {
    # chatnotify's lines for this channel, under the replies line
    param($Cfg)
    $rc = Get-ChatqReplyConfig $Cfg
    if (-not $rc.Wanted) { return }
    $d = $script:ChatqDot
    $parts = @("whole answers $(if ($rc.Full) { 'on' } else { 'off' })", "board and new chats $(if ($rc.Compose) { 'on' } else { 'off' })",
        "listen $(if ($rc.Listen -eq 'always') { 'always' } else { 'while an alert is out' })")
    if ($rc.Tunnel) { $parts += "VS Code tunnel $($rc.Tunnel)" }
    if ($rc.Relay) { $parts += "relay $($rc.Relay)" }
    Write-Host "    $($parts -join " $d ")" -ForegroundColor DarkGray
    if ($rc.Compose -and $rc.Listen -ne 'always') { Write-Host '    the board reaches the PC only while an alert is out - chatnotify -Listen always for any time' -ForegroundColor DarkGray }
}

#endregion

#region the phone's messages

function Test-ChatqComposeMessage {
    # Test-ChatqReplyMessage's answer for a "chatq3c." message: junk until
    # its MAC checks out under the phone's key, then Compose - what
    # Unprotect-ChatqComposeMessage made of it - for Receive-ChatqCompose
    param($Rc, [string]$Message)
    $r = [pscustomobject]@{ Junk = $false; Stage = $null; Error = $null; Reply = $null; Pair = $null; Compose = $null }
    $v = Unprotect-ChatqComposeMessage $Message $Rc.Master
    if (-not $v.Ok -and $v.Stage -ne 'decrypt') { $r.Junk = $true; $r.Stage = $v.Stage; $r.Error = $v.Error; return $r }
    $r.Compose = $v
    return $r
}

# Deferred: DEFERRED.md "The board's handle moves on with a board the chat view was not drawn from"
function Receive-ChatqCompose {
    <#
    One message from the phone about no alert, its MAC checked already
    (-Checked). In Receive-ChatqReply's order: a nonce this process or the
    file has seen is dropped in silence; then one Use-ChatqReplyState block
    records it - where polling got to, the nonce spent, the act counted for
    the hour, a message's worth of the day's down budget, the next 2
    minutes of faster polling (hotUntil) - and decides whether it is
    refused: compose off, sent too long ago (10 minutes for a look, 30 for
    a change), too many this hour, a handle unknown or of the wrong kind.
    A save that fails is 'unsaved': nothing done, the message comes back.
    A refusal is said to the phone on the down topic, at most once a minute,
    and a refused change pushed as well, with no link: the ack reaches only
    a page still open, and none goes once the day's down budget is used.
    The rest goes to Invoke-ChatqCompose. Returns its answer, $null, or
    'unsaved'.
    #>
    param($Rc, [string]$Id, [string]$Message, $Checked, [switch]$Quick)
    $tag = "$($Rc.Topic)|$Id"
    $v = $Checked.Compose
    $pl = $v.Payload
    $nonce = if ($v.Ok) { [string]$pl.nonce } else { '' }
    if ($nonce -and $script:ChatqReplySeen.ContainsKey($nonce)) {
        $script:ChatqReplyHandled[$tag] = $true
        try { $null = Use-ChatqReplyState { param($st) $st.lastId = $Id } $Rc.Hours } catch {}
        return $null
    }
    $composeAct = if ($v.Ok) { [string]$pl.act } else { '' }
    $composeSpec = $script:ChatqComposeActs[$composeAct]
    $composeRc = $Rc
    try {
        $rec = Use-ChatqReplyState {
            param($st)
            $now = Get-Date
            $st.lastId = $Id
            $st.lastPolledAt = Get-ChatqStamp
            $seen = [bool]($nonce -and $st.seen.ContainsKey($nonce))
            if ($nonce -and -not $seen) { $st.seen[$nonce] = Get-ChatqStamp }
            $fail = $null
            $say = $null
            $pick = $null
            if ($seen) { $fail = 'seen before' }
            elseif (-not $v.Ok -or -not $nonce) {
                $fail = if ($v.Ok) { 'no nonce' } else { "$($v.Stage): $($v.Error)" }
                $say = 'a message came in that could not be read - nothing done'
            }
            elseif (-not $composeSpec) { $fail = "unknown act"; $say = "this PC does not know '$composeAct' - the page is newer than chatq here" }
            elseif (-not $composeRc.Compose -and $composeAct -notin 'status', 'push') { $fail = 'compose off'; $say = 'the PC does not take chats from the phone - chatnotify -Compose on' }
            else {
                $ts = $pl.ts -as [double]
                $age = if ($null -ne $ts) { ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - $ts) / 1000 } else { $null }
                $hour = @(@($st.compose) | Where-Object { $_ -and $_.at -and (ConvertTo-ChatqDate $_.at) -gt $now.AddHours(-1) })
                $class = $composeSpec.Class
                $used = @($hour | Where-Object { $script:ChatqComposeActs[[string]$_.act] -and $script:ChatqComposeActs[[string]$_.act].Class -eq $class }).Count
                $newUsed = @($hour | Where-Object { [string]$_.act -eq 'new' }).Count
                if ($null -eq $age -or [Math]::Abs($age) -gt $composeSpec.Age) {
                    $fail = if ($null -eq $age) { 'no time in it' } else { "sent $([int]$age) s ago" }
                    $say = "that was sent too long ago, or the phone's clock is off - nothing done"
                }
                elseif ($used -ge $script:ChatqComposeLimits[$class] -or ($composeAct -eq 'new' -and $newUsed -ge $script:ChatqComposeLimits['new'])) {
                    $fail = "too many ($class)"
                    $say = 'too many from the phone this hour - nothing done'
                }
                elseif ($composeAct -eq 'earlier' -and ([string]$pl.h) -cmatch '^[a-z2-7]{10}$') {
                    # The alert page pages back by its own alert's id (a board
                    # handle is 6 letters): the chat is the alert's entry's. No
                    # use of the alert is spent - a page answers nothing of it,
                    # and its 20 are the answers'.
                    $h = [string]$pl.h
                    $al = $st.alerts[$h]
                    $ax = if ($al) { ConvertTo-ChatqDate $al.expires } else { $null }
                    if (-not $al -or -not $ax -or $ax -lt $now -or -not $al.sessionId) {
                        $fail = "alert $h unknown or expired"
                        $say = 'that alert expired - open the chat from the board'
                    }
                    else {
                        $pick = @{ kind = 'chat'; sessionId = $al.sessionId; provider = $al.provider; path = $al.path; cwd = $al.cwd; home = $al.home; alert = $h }
                        if ($null -ne $al.len) { $pick['len'] = $al.len }
                    }
                }
                elseif ($composeSpec.Kind) {
                    $h = [string]$pl.h
                    $p = if ($h -cmatch '^[a-z2-7]{6}$') { $st.picks[$h] } else { $null }
                    $x = if ($p) { ConvertTo-ChatqDate $p.expires } else { $null }
                    $idOk = switch ($composeAct) {
                        { $_ -in 'send', 'answer', 'open', 'seen', 'unseen', 'archive', 'delete' } { [bool]($p -and $p.sessionId -and ([string]$pl.id) -ceq ([string]$p.sessionId).Substring(0, [Math]::Min(8, ([string]$p.sessionId).Length))) }
                        { $_ -in 'now', 'skip', 'stop', 'retry', 'allow' } { [bool]($p -and $p.seq -and ($pl.n -as [int]) -eq [int]$p.seq) }
                        default { $true }
                    }
                    if (-not $p -or -not $x -or $x -lt $now -or [string]$p.kind -ne $composeSpec.Kind -or -not $idOk) {
                        $fail = "handle $h unknown, expired or not a $($composeSpec.Kind)"
                        $say = 'that list is out of date - refresh it'
                    }
                    else { $pick = $p.Clone() }
                }
            }
            # the answer's share of ntfy.sh's day: a whole answer's for read.
            # With a relay none is taken here: a message it keeps spends
            # nothing, and one it will not is counted as it goes to ntfy.sh
            # (Send-ChatqComposeDown)
            $budget = $false
            if (-not $fail -or $say) {
                $spend = if (-not $fail -and $composeAct -in 'read', 'earlier') { 'full' } else { 'other' }
                $budget = [bool]$composeRc.Keep -or (Add-ChatqDownSpent $st $spend ([int]$composeRc.DownPerDay) $now)
            }
            if (-not $fail) {
                $st.compose = @(@($st.compose) + @(@{ at = (Get-ChatqStamp); act = $composeAct }))
                $st.hotUntil = $now.AddMinutes(2).ToUniversalTime().ToString('o')
            }
            # one refusal a minute, decided here where the last is on record
            if ($say) {
                $last = ConvertTo-ChatqDate $st.composeRefusedAt
                if ($last -and ($now - $last).TotalSeconds -lt 60) { $say = $null }
                else { $st.composeRefusedAt = Get-ChatqStamp }
            }
            [pscustomobject]@{ Fail = $fail; Say = $say; Pick = $pick; Budget = $budget }
        } $Rc.Hours
    }
    catch {
        Write-ChatqReplyLog "compose $Id not acted on - the reply state could not be saved: $($_.Exception.Message)"
        return 'unsaved'
    }
    $script:ChatqReplyHandled[$tag] = $true
    if ($nonce) { $script:ChatqReplySeen[$nonce] = $true }
    if ($rec.Fail -ne 'seen before' -and $v.Ok) { Write-ChatqPhoneLimited ($pl.rl -as [int]) }
    $cid = [string]$v.Cid
    if ($rec.Fail) {
        # a handle out of date: the board the page asks for next is built
        # afresh, not sent again from memory with the same handles
        if ([string]$rec.Fail -like 'handle *') { $script:ChatqBoardCache = $null }
        if ($rec.Fail -ne 'seen before') { Write-ChatqReplyLog "compose $Id refused - $composeAct - $($rec.Fail)" }
        if ($rec.Say -and $rec.Budget) { $null = Send-ChatqComposeAck $Rc $cid $composeAct $false $rec.Say }
        # a change refused is pushed too, as an alert reply's refusal is: the
        # page may be closed by now, or the day's budget used. A look is not -
        # the page that asked waits for its answer. One unreadable, or an act
        # this PC does not know, may have been a change. $rec.Say is set once
        # a minute at most, so the push keeps the refusal's rate limit.
        if ($rec.Say -and $composeAct -notin $script:ChatqComposeQuiet) { [void](Send-ChatqAlert 'reply' $rec.Say 1 -Loud -NoReply -Quick:$Quick) }
        return $null
    }
    Write-ChatqReplyLog "compose $Id - $composeAct$(if ($pl.h) { " $($pl.h)" })"
    if (-not $rec.Budget) {
        Write-ChatqReplyLog "compose $Id - no answer: the day's down messages are used (reply.downPerDay)"
        if ($composeAct -in 'board', 'list', 'status', 'read', 'earlier') { return [pscustomobject]@{ Act = $composeAct; Ok = $false; Say = 'the day''s budget is used'; Job = $null } }
    }
    return (Invoke-ChatqCompose $pl $rec.Pick -Cid $cid -Rc $Rc -Quick:$Quick -NoAck:(-not $rec.Budget) -Raw $Message)
}

function Write-ChatqPhoneLimited {
    <#
    The phone's report of its sends ntfy.sh refused with 429 since its last
    one (a compose payload's rl, docs/reply.html postPatient): the PC never
    sees those, as only the phone talks to its relay. A line in replies.log
    each time; a toast at most once a day - this process's day, not kept
    across a restart.
    #>
    param([int]$Count)
    if ($Count -le 0) { return }
    $Count = [Math]::Min($Count, 999)
    Write-ChatqReplyLog "the phone was rate limited by ntfy.sh $Count time(s) since its last report - it waits a minute and sends again"
    $now = Get-Date
    if ($script:ChatqPhoneLimitedAt -and ($now - $script:ChatqPhoneLimitedAt).TotalHours -lt 24) { return }
    $script:ChatqPhoneLimitedAt = $now
    Show-ChatqToast 'Phone replies rate limited' "ntfy.sh refused the phone's sends $Count time(s) since its last report. The page sends again after a minute; replies.log has each report."
}

function Send-ChatqComposeDown {
    # one message answering the phone, on the down topic. With a relay nothing
    # was counted when the request came in: it counts as -Kind only if it has
    # to go through ntfy.sh (Send-ChatqDown), and a day already used is logged
    # as Receive-ChatqCompose logs it without one
    param($Rc, [string]$Cid, $Body, [string]$Kind)
    $r = Send-ChatqDown $Rc $Cid $Body -Count $Kind
    if ($r.Spent) { Write-ChatqReplyLog "compose $Cid - no answer: the day's down messages are used (reply.downPerDay)" }
    return $r
}

function Send-ChatqComposeAck {
    # the PC's word on an act, on the down topic under the request's cid
    param($Rc, [string]$Cid, [string]$Act, [bool]$Ok, [string]$Say, [int]$Seq = 0)
    $body = [ordered]@{ v = 3; kind = 'ack'; ref = $Cid; ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); act = $Act; ok = $Ok; say = $Say }
    if ($Seq) { $body['seq'] = $Seq }
    $r = Send-ChatqComposeDown $Rc $Cid $body 'other'
    return [bool]$r.Ok
}

# Deferred: DEFERRED.md "What the phone board does not do, by design"
function Invoke-ChatqCompose {
    <#
    One act from the phone's board, after Receive-ChatqCompose let it
    through. -Pick is the handle's record, a copy. Answers on the down topic
    under -Cid: the board, the list, the status, a chat's last answer, or an
    ack - and, for anything that changed the queue, the usual reply push as
    well, which reaches a phone whose page was closed and whose link answers
    the job; a change refused is pushed too, with no link, so it is said
    with the page closed or under -NoAck. -NoAck: the day's budget is used, so nothing goes on the down
    topic. Returns @{ Act; Ok; Say; Job }. A send or continue into a chat
    that took a prompt since the board showed it (the handle's at,
    Get-ChatqMovedOn) is refused as out of date, as a job act on a job that
    changed is (Invoke-ChatqJobAct): the page asks for the board again and
    keeps the text. -Raw: the message as the phone posted it, which an
    answer's hook opens again (src/ask.ps1).
    #>
    param($Payload, $Pick, [string]$Cid, $Rc, [switch]$Quick, [switch]$NoAck, [string]$Raw)
    $act = [string]$Payload.act
    $cap = if ($Rc.MaxMode) { $Rc.MaxMode } else { $script:ChatqKeepMode }
    $ok = $false
    $say = $null
    # the push's words, when they must say less than the sealed ack's
    $push = $null
    $job = $null
    $seq = 0
    switch -Exact ($act) {
        'board' {
            $b = Get-ChatqPhoneBoardAnswer $Rc $Cid
            if (-not $b.Body) { $say = $b.Error; break }
            $r = Send-ChatqComposeDown $Rc $Cid $b.Body 'other'
            return [pscustomobject]@{ Act = $act; Ok = [bool]$r.Ok; Say = $(if ($r.Ok) { 'board sent' } else { $r.Error }); Job = $null }
        }
        'list' {
            $b = Get-ChatqPhoneListAnswer $Rc $Cid -Quick:$Quick
            if (-not $b.Body) { $say = $b.Error; break }
            $r = Send-ChatqComposeDown $Rc $Cid $b.Body 'other'
            return [pscustomobject]@{ Act = $act; Ok = [bool]$r.Ok; Say = $(if ($r.Ok) { 'list sent' } else { $r.Error }); Job = $null }
        }
        'status' { $ok = $true; $say = Get-ChatqPhoneStatusReport }
        'push' {
            $body = [ordered]@{ v = 3; kind = 'push'; ref = $Cid; ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); on = $false; why = 'needs the native program' }
            if (-not $NoAck) { $null = Send-ChatqComposeDown $Rc $Cid $body 'other' }
            return [pscustomobject]@{ Act = 'push'; Ok = $false; Say = 'needs the native program'; Job = $null }
        }
        'read' {
            # whole answers off means none on the phone, asked for by a
            # board's handle as much as sent with an alert
            if (-not $Rc.Full) { $say = 'whole answers are off on the PC - chatnotify -FullText on'; break }
            $row = Get-ChatqRowById -Id $Pick.sessionId -Provider $Pick.provider -Path $Pick.path -Cwd $Pick.cwd
            if (-not $row) { $say = 'that chat is gone'; break }
            # the moment and the length the answer is read at, before it is
            # read: a prompt written while it goes is one the phone did not see
            $readAt = Get-ChatqStamp
            $readLen = try { [int64][System.IO.FileInfo]::new([string]$row.Path).Length } catch { $null }
            # -From: where earlier messages go on from; -SkipSummary: a compaction's
            # summary is no prompt, so the answer starts at the one typed
            $turn = Get-ChatqTurnText ([string]$row.Path) $Rc.FullMax -From -SkipSummary -Provider ([string]$row.Provider)
            if (-not $turn -or -not @($turn.Parts).Count) { $say = 'that chat has no answer yet'; break }
            $body = [ordered]@{
                v = 3; kind = 'reply'; ref = $Cid; ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); event = ''
                title = (Format-ChatTitle ([string]$row.Title) 60); at = $(if ($turn.At) { $turn.At.ToUniversalTime().ToString('o') } else { $null }); cut = [int]$turn.Cut; parts = @($turn.Parts); from = [int64]$turn.From
            }
            if ($NoAck) { return [pscustomobject]@{ Act = $act; Ok = $false; Say = 'the day''s budget is used'; Job = $null } }
            $r = Send-ChatqComposeDown $Rc $Cid $body 'full'
            # the chat as the phone has it now: a send is judged from this
            # answer on, as from a board drawn now (Get-ChatqMovedOn)
            if ($r.Ok) {
                $readH = [string]$Payload.h
                $readPath = [string]$row.Path
                try {
                    $null = Use-ChatqReplyState {
                        param($st)
                        $rp = $st.picks[$readH]
                        if ($rp) {
                            $rp['at'] = $readAt
                            # the length only for the file the handle means
                            if ($null -ne $readLen -and (-not $rp['path'] -or [string]$rp['path'] -eq $readPath)) { $rp['len'] = $readLen }
                            else { $rp.Remove('len') }
                        }
                    } $Rc.Hours
                }
                catch {}
            }
            return [pscustomobject]@{ Act = $act; Ok = [bool]$r.Ok; Say = $(if ($r.Ok) { 'answer sent' } else { $r.Error }); Job = $null }
        }
        'earlier' {
            # a page of the talk before what the phone has: from the offset it
            # holds, a line start of the transcript. Whole answers off means
            # none here either - each page is one of the day's whole answers
            if (-not $Rc.Full) { $say = 'whole answers are off on the PC - chatnotify -FullText on'; break }
            $row = Get-ChatqRowById -Id $Pick.sessionId -Provider $Pick.provider -Path $Pick.path -Cwd $Pick.cwd
            if (-not $row) { $say = 'that chat is gone'; break }
            # a from that is no whole number, or no line start of this file as
            # it is now (a chat that began again), is a page that cannot be read
            $before = $null
            $fromAt = $Payload.from
            if ($fromAt -is [int] -or $fromAt -is [long] -or $fromAt -is [double] -or $fromAt -is [decimal]) {
                if ($fromAt -eq [Math]::Floor([double]$fromAt) -and [Math]::Abs([double]$fromAt) -lt 9e15) { $before = [int64]$fromAt }
            }
            $page = $null
            if ($before -eq -1 -and $Pick.alert) {
                # the alert page's first page: it ends where the turn the alert
                # showed began, read as the transcript was when the alert went
                # (the entry's len; none for words older than the push, which
                # reads the file as it is). Not -SkipSummary: the alert's own
                # answer starts after a mid-turn summary, so this page ends there.
                $turn = Get-ChatqTurnText ([string]$row.Path) $Rc.FullMax -From -End ([int64]$Pick.len) -Provider ([string]$row.Provider)
                if ($turn) {
                    $turnAt = [int64]$turn.From
                    # the alert's turn is the chat's first: nothing above it
                    $page = if ($turnAt -eq 0) { [pscustomobject]@{ Parts = @(); Cut = 0; From = [int64]0; Top = $true } }
                    else { Get-ChatqEarlierText ([string]$row.Path) $turnAt $Rc.FullMax -Provider ([string]$row.Provider) }
                }
            }
            elseif ($null -ne $before) { $page = Get-ChatqEarlierText ([string]$row.Path) $before $Rc.FullMax -Provider ([string]$row.Provider) }
            if (-not $page) { $say = 'that chat''s transcript changed - open it again'; break }
            $body = [ordered]@{
                v = 3; kind = 'earlier'; ref = $Cid; ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
                from = [int64]$page.From; top = [bool]$page.Top; cut = [int]$page.Cut; parts = @($page.Parts)
            }
            if ($NoAck) { return [pscustomobject]@{ Act = $act; Ok = $false; Say = 'the day''s budget is used'; Job = $null } }
            # the pick's at and len stay as the read left them: a page of old
            # talk is no new look at the chat, so a send is judged as before
            $r = Send-ChatqComposeDown $Rc $Cid $body 'full'
            return [pscustomobject]@{ Act = $act; Ok = [bool]$r.Ok; Say = $(if ($r.Ok) { 'earlier messages sent' } else { $r.Error }); Job = $null }
        }
        'send' {
            $row = Get-ChatqRowById -Id $Pick.sessionId -Provider $Pick.provider -Path $Pick.path -Cwd $Pick.cwd
            if (-not $row) { $say = 'that chat is gone - nothing queued'; break }
            # a prompt went into the chat since the board showed it: the text
            # was written for a chat that is not there any more, so the page
            # asks for the board again ("out of date") and keeps the text
            $mv = Get-ChatqMovedOn -Since (Get-ChatField $Pick 'at') -SinceLen (Get-ChatField $Pick 'len') -Path ([string]$row.Path) -Provider ([string]$row.Provider) -SessionId ([string]$row.Id)
            if ($mv.Why) { $say = 'that chat moved on at the PC - the list is out of date, refresh it'; break }
            $how = @{ Row = $row; Text = [string]$Payload.text; Cap = $cap }
            if ($Pick.ContainsKey('home')) { $how['JobHome'] = $Pick['home'] }
            $made = New-ChatqPhoneJob @how
            if ($made.Error) { $say = $made.Error; break }
            $job = $made.Job
            $ok = $true
            $seq = [int]$job.seq
            $say = "queued #$($job.seq) for $($job.title)$($made.Note)"
            # what it goes after, or waits on: a job of the chat's that needs
            # input is left alone - nothing says this answers it
            $others = @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $job.sessionId -and $_.id -ne $job.id })
            $ni = @($others | Where-Object { $_.state -eq 'needs-input' })[0]
            $run = @($others | Where-Object { $_.state -eq 'running' })[0]
            $held = $false
            if ($row.Provider -eq 'claude') {
                try { $held = [bool]@(Get-ChatqLiveSessions $job.home -RegistryOnly | Where-Object { $_.SessionId -eq $job.sessionId -and $_.Status -eq 'waiting' }) } catch {}
            }
            if ($held) {
                $say = "queued #$($job.seq) - it goes once $($job.title) is free: it waits on a prompt at the PC$($made.Note)"
                if (Set-ChatqBehindAsk $job) { $say = "queued #$($job.seq) as a new prompt, not as the answer - once the question is answered at the PC, it asks before sending$($made.Note)" }
            }
            elseif ($run) { $say += " - it goes after #$($run.seq), running now" }
            if ($ni) { $say += " - #$($ni.seq) still needs input" }
        }
        'new' {
            $made = New-ChatqPhoneNewChat -Cwd $Pick.cwd -Name ([string]$Payload.name) -Text ([string]$Payload.text) -Rc $Rc
            if ($made.Error) {
                $say = $made.Error
                # refused, it is pushed too (below); New-ChatqJob's own words
                # can name the folder, which the push never carries
                $push = if ($say -like 'nothing queued:*') { 'no new chat queued - the folder could not be used' } else { $say }
                break
            }
            $job = $made.Job
            $ok = $true
            $seq = [int]$job.seq
            $leaf = Split-Path ([string]$job.cwd).TrimEnd('\', '/') -Leaf
            $how = " - runs in $($made.Mode)$(if ($made.Capped) { ', the phone''s limit' })"
            $say = "new chat `"$($job.title)`" queued as #$($job.seq) in $leaf$how"
            # The push is not sealed: Join logs its GETs, and an ntfy alert
            # topic may be read by others. A title the phone typed, or the
            # prompt's first line standing in for one, came up sealed and
            # stays that way - the sealed ack carries it, the push does not.
            $push = "new chat queued as #$($job.seq)$how"
        }
        'continue' {
            $row = Get-ChatqRowById -Id $Pick.sessionId -Provider $Pick.provider -Path $Pick.path -Cwd $Pick.cwd
            if (-not $row) { $say = 'that chat is gone - nothing queued'; break }
            # continued at the PC since the board showed it cut off: said
            # now, not queued and then dropped as already continued
            $mv = Get-ChatqMovedOn -Since (Get-ChatField $Pick 'at') -SinceLen (Get-ChatField $Pick 'len') -Path ([string]$row.Path) -Provider ([string]$row.Provider) -SessionId ([string]$row.Id)
            if ($mv.Why) { $say = 'that chat moved on at the PC - the list is out of date, refresh it'; break }
            $busy = @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $row.Id -and $_.state -in 'queued', 'running' })[0]
            if ($busy) { $say = "#$($busy.seq) is $($busy.state) for that chat already - nothing queued"; break }
            $how = @{ Row = $row; Text = ''; Cap = $cap; Kind = 'continue' }
            if ($Pick.ContainsKey('home')) { $how['JobHome'] = $Pick['home'] }
            $made = New-ChatqPhoneJob @how
            if ($made.Error) { $say = $made.Error; break }
            $job = $made.Job
            $ok = $true
            $seq = [int]$job.seq
            $say = "continue queued as #$($job.seq) for $($job.title) - it goes when the limit resets$($made.Note)"
            # the cut-off answered, as the ask's own answers mark it: the
            # automatic mode and the reset ask read this job - skipped later
            # from the phone - as declined, never as a cut-off nobody touched
            try {
                $lt = if ($row.Provider -eq 'claude' -and $row.Path) { Get-ChatqLastTurn ([string]$row.Path) } else { $null }
                if ($lt -and ($lt.Limit -or $lt.Overloaded)) {
                    $cut = [pscustomobject]@{ Id = [string]$row.Id; LimitUuid = $lt.Uuid; At = $lt.At; ResetsAt = $lt.ResetsAt }
                    $key = Get-ChatqCutKey $cut
                    if ($key) { $null = Save-ChatqAskAnswer -Keys @($key) -Answer continue -Source phone -Seqs @{ $key = @([int]$job.seq) } -Extra (Get-ChatqAskExtra @($cut) @($key)) }
                }
            }
            catch { Write-ChatqReplyLog "continue #$($job.seq): its cut-off not marked - $($_.Exception.Message)" }
        }
        # an answer to the question the chat waits on, for chatq's hook to
        # hand to Claude (src/ask.ps1): the chat's transcript found from the
        # handle's chat, never from a request. The ack says it; no push when
        # it goes - the page is open, and Test-ChatqAskLanded pushes if it did
        # not land - but a refusal is pushed, as any change's is (below)
        'answer' {
            $tp = [string]$Pick.path
            if (-not ($tp -and (Test-Path -LiteralPath $tp -PathType Leaf))) { $tp = Get-ChatqAskTranscript ([string]$Pick.sessionId) ([string]$Pick.cwd) $Pick['home'] }
            $ar = Invoke-ChatqAskReply $Payload ([string]$Pick.sessionId) $tp $Raw 'board' $Rc ([string]$Pick.title)
            $ok = [bool]$ar.Ok
            $say = $ar.Say
        }
        { $_ -in 'open', 'seen', 'unseen', 'archive', 'delete' } {
            $r = Invoke-ChatqPhoneChatAct $act $Pick
            $ok = $r.Ok
            $say = $r.Say
        }
        default {
            $r = Invoke-ChatqJobAct $act $Pick -Cap $cap
            $ok = $r.Ok
            $say = $r.Say
            $job = $r.Job
            if ($job) { $seq = [int]$job.seq }
        }
    }
    Write-ChatqReplyLog "-> $say"
    # the queue changed: the page asks for its board again as it goes back,
    # often within the 10 s a board is sent again unbuilt. So it does after
    # an act on what moved on since: that board is built afresh, its
    # handles made again for the chats and jobs as they are now.
    if (($ok -and $act -ne 'status') -or (-not $ok -and "$say" -like '*out of date*')) { $script:ChatqBoardCache = $null }
    if (-not $NoAck) { $null = Send-ChatqComposeAck $Rc $Cid $act $ok $say $seq }
    # a change to the queue gets the usual push too: about the job, so its
    # link answers it. A job queued (send, new, continue) gets no link: the
    # push only confirms what the board page, still open, just sent. A chat archived
    # or deleted is pushed with none either: nothing is left to answer
    if ($ok -and $act -ne 'answer' -and $act -notin $script:ChatqComposeQuiet) { [void](Send-ChatqAlert 'reply' $(if ($push) { $push } else { $say }) 1 -Loud -Job $job -NoReply:($act -in 'send', 'new', 'continue', 'archive', 'delete') -Quick:$Quick) }
    # a change refused is pushed as well, with no link, as a refusal goes:
    # the ack reaches only a page still open, and none goes under -NoAck, so
    # a send typed and the phone locked was refused unheard. A look is not:
    # the page that asked is waiting for it.
    if (-not $ok -and $act -notin $script:ChatqComposeQuiet) { [void](Send-ChatqAlert 'reply' $(if ($push) { $push } else { $say }) 1 -Loud -Job $job -NoReply -Quick:$Quick) }
    return [pscustomobject]@{ Act = $act; Ok = $ok; Say = $say; Job = $job }
}

function Read-ChatqFreshOverlay {
    # the running overlay's snapshot, or $null when it is not running: written
    # within 2 minutes
    param([datetime]$Now = (Get-Date))
    $s = Read-ChatqJson $script:ChatOverlayPath
    $at = if ($s -and [int](Get-ChatField $s 'schema') -eq 1 -and (Get-ChatField $s 'at')) { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$s.at).LocalDateTime } else { $null }
    if ($at -and [Math]::Abs(($Now - $at).TotalMinutes) -lt 2) { return $s }
    return $null
}

function Get-ChatqJustGone {
    # the ids of the chats archived or deleted in the last 2 minutes, from the
    # tombstones (Add-ChatTombstone): a file, since under chatqd each poll
    # that holds an act is a PowerShell of its own. One brought back has none.
    param([datetime]$Now = (Get-Date))
    $ids = @{}
    if (-not [System.IO.File]::Exists($script:ChatTombPath)) { return $ids }
    foreach ($line in @(Get-Content -LiteralPath $script:ChatTombPath -EA SilentlyContinue)) {
        $at, $path = $line -split "`t", 2
        $when = ConvertTo-ChatqDate $at
        if ($path -and $when -and [Math]::Abs(($Now - $when).TotalSeconds) -lt 120) { $ids[[System.IO.Path]::GetFileNameWithoutExtension($path)] = $true }
    }
    return $ids
}

function Test-ChatqRowMarkable {
    # whether an overlay row's unread dot can be marked by hand, as the native
    # panel's row_markable has it: a session's, but for a chat in a turn with
    # no dot, whose mark the overlay clears on its next pass. One busy with
    # background work alone has ended its turn. Pure.
    param($Row)
    return ([string](Get-ChatField $Row 'kind') -eq 'session' -and
        ([string](Get-ChatField $Row 'status') -ne 'busy' -or [bool](Get-ChatField $Row 'unread') -or [bool](Get-ChatField $Row 'background')))
}

function Test-ChatqJobHolds {
    # whether a job keeps its chat from an archive or a delete, as
    # Test-ChatJobsHold (src/chatrm.ps1) has it: a queued auto-continue does
    # not, it goes with the chat. Pure.
    param($Job)
    return ([string]$Job.state -eq 'running' -or ([string]$Job.state -eq 'queued' -and -not (Get-ChatField $Job 'auto')))
}

function Get-ChatqPhoneChatActs {
    <#
    What the page may offer for one Claude chat beside its messages, by the
    desk device's rules (native/overlay/src/device/snap.rs, acts): seen or
    unseen by its dot (-New, $null for a chat with none to mark, or no
    overlay to mark it), open, archive and delete. Fewer than the device's
    where the PC would only refuse: no open for a chat in a terminal, which
    Show-ChatFresh turns away, and no archive or delete with a prompt queued
    or running in it (-Held). The acts check for themselves again. Pure.
    #>
    param([string]$SessionId, [string]$Cwd, [string]$Status, [string]$Where, [bool]$Held, $New = $null)
    if ($null -ne $New) { if ($New) { 'seen' } else { 'unseen' } }
    if ($Cwd -and $Where -ne 'terminal' -and $SessionId -match '^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$') { 'open' }
    if (-not $Held -and $Status -notin 'busy', 'waiting' -and $Where -notin 'terminal', 'run') { 'archive'; 'delete' }
}

function Invoke-ChatqPhoneChatAct {
    <#
    open, seen, unseen, archive or delete on the chat a board's handle names.
    Nothing here runs a prompt, so reply.maxMode has no say in it.
    open is the overlay's own open (Show-ChatFresh, -Via chip), done here and
    waited for, so the phone hears how it went. seen and unseen are a line for
    the running overlay, which alone keeps the dots. archive and delete are
    the overlay's too (Remove-ChatSessionById, which asks the registry again:
    a chat at work, in a terminal or with a prompt queued is kept, and why is
    said) - and only on the chat as the board showed it: one typed into since
    is out of date, as for a send. Returns @{ Ok; Say }.
    #>
    param([string]$Act, $Pick)
    $say = { param($o, $t) [pscustomobject]@{ Ok = $o; Say = $t } }
    $sid = [string]$Pick.sessionId
    if ($Pick.provider -and [string]$Pick.provider -ne 'claude') { return (& $say $false "$Act is for Claude chats only") }
    if ($Act -in 'seen', 'unseen') {
        $snap = Read-ChatqFreshOverlay
        if (-not $snap) { return (& $say $false 'the overlay is not running at the PC - it keeps the unread dots, so nothing was marked') }
        $row = @($snap.rows | Where-Object { $_ -and [string](Get-ChatField $_ 'kind') -eq 'session' -and [string](Get-ChatField $_ 'sessionId') -eq $sid })[0]
        if (-not $row) { return (& $say $false 'that chat is not open at the PC any more - the list is out of date, refresh it') }
        if ($Act -eq 'unseen' -and -not (Test-ChatqRowMarkable $row)) { return (& $say $false 'that chat is working - its dot comes when the turn ends') }
        Send-ChatOverlayCommand "$(if ($Act -eq 'seen') { 'read' } else { 'unread' }) $([string](Get-ChatField $row 'key'))"
        return (& $say $true $(if ($Act -eq 'seen') { 'marked read at the PC' } else { 'marked unread at the PC' }))
    }
    $chat = Get-ChatqRowById -Id $sid -Provider claude -Path $Pick.path -Cwd $Pick.cwd
    # the index may still have a row whose file is gone (Get-ChatqRowById)
    if (-not $chat -or -not (Test-Path -LiteralPath ([string]$chat.Path))) { return (& $say $false 'that chat is gone') }
    $dir = if ($Pick['home']) { [string]$Pick['home'] } else { $script:ChatClaudeHome }
    if ($Act -eq 'open') {
        $r = try { Show-ChatFresh -SessionId $sid -Cwd ([string]$Pick.cwd) -Title ([string]$Pick.title) -ConfigDir $dir -Transcript ([string]$chat.Path) -Via chip } catch { $null }
        if (-not $r) { return (& $say $false 'could not open it - data/logs/watcher.log at the PC may say why') }
        $code = [int]$r.ExitCode
        # asked for, if not all the way to the front, is opened: the words say
        # which. With no code command, or one that failed, it may not be
        return (& $say ($code -in 0, 10, 16, 21, 25, 26) $(if ($code) { Get-ChatOverlayOpenBalloon $code } else { 'opened at the PC' }))
    }
    $mv = Get-ChatqMovedOn -Since (Get-ChatField $Pick 'at') -SinceLen (Get-ChatField $Pick 'len') -Path ([string]$chat.Path) -Provider claude -SessionId $sid
    if ($mv.Why) { return (& $say $false 'that chat moved on at the PC - the list is out of date, refresh it') }
    $arc = $Act -eq 'archive'
    try {
        $live = @(Get-ChatqLiveSessions $dir -RegistryOnly)
        # an idle chat's workflow, agent or shell dies with it, and the registry
        # says nothing of them. The overlay's rows do, and the PC's own chip
        # goes by those; Older chats, or a board from before the work began,
        # do not have it
        $own = @($live | Where-Object { [string]$_.SessionId -eq $sid -and (-not $_.Kind -or $_.Kind -eq 'interactive') })
        $bg = if ($own.Count) { Update-ChatOverlayBackground @{} $own $live @{ $sid = @{ Path = [string]$chat.Path } } $null -Whole } else { @{} }
        if ($bg[$sid]) { return (& $say $false "that chat still has work running in the background - $Act it once that ends") }
        $r = Remove-ChatSessionById -SessionId $sid -Cwd ([string]$Pick.cwd) -Title ([string]$Pick.title) -ConfigDir $dir -Live $live -Archive:$arc
    }
    catch {
        Write-ChatqReplyLog "$($Act): $($_.Exception.Message)"
        return (& $say $false "that chat could not be $(if ($arc) { 'archived' } else { 'deleted' }) - replies.log at the PC says why")
    }
    return (& $say ([bool]$r.Done) ([string]$r.Say))
}

# Deferred: DEFERRED.md "What the phone board does not do, by design"
function Invoke-ChatqJobAct {
    <#
    now, skip, stop, retry or allow on a job the board named, as the alert
    replies do them (Invoke-ChatqReply) and within the same cap. now is
    chatqrun <n> -Now for that job: to the front of its lane, and the
    watcher told to stop waiting - it probes first, so nothing is sent while
    a limit still holds. Returns @{ Ok; Say; Job }.
    Only on the job as the board showed it (the handle's mark): one run,
    queued, ended or closed since is refused, and the page asks for the
    board again ("out of date"). retry and allow send into the chat, so its
    transcript is read too: typed into since the board, refused; answered
    while the job waited, the job closed as the overlay would close it.
    No -Cap given is keep.
    #>
    param([string]$Act, $Pick, [string]$Cap = $script:ChatqKeepMode)
    $job = Find-ChatqJob ([string]$Pick.jobId) -Exact
    # the job the handle was made for, or none: never another under its id
    if ($job -and $Pick.seq -and [int]$job.seq -ne [int]$Pick.seq) { $job = $null }
    $n = "#$($Pick.seq)"
    $fail = { param($t) [pscustomobject]@{ Ok = $false; Say = $t; Job = $job } }
    if (-not $job) { return (& $fail "$n is gone - nothing to $Act") }
    $mv = Get-ChatqMovedOn -Job $job -Mark ([string](Get-ChatField $Pick 'mark')) -Since (Get-ChatField $Pick 'at') -SinceLen (Get-ChatField $Pick 'len') -Path ([string]$job.path) -Provider ([string]$job.provider) -JobOnly:($Act -in 'now', 'skip', 'stop')
    switch ($mv.Why) {
        'job' { return (& $fail "#$($job.seq) is $($job.state) now - the list is out of date, refresh it") }
        'answered' {
            $cur = Find-ChatqJob ([string]$job.id) -Exact
            if ($cur -and $cur.state -eq 'needs-input') { Complete-ChatqJob $cur 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'answered in the chat' }) 'answered in the chat' }
            return (& $fail "#$($job.seq) was answered in the chat at the PC and is closed - the list is out of date, refresh it")
        }
        'typed' { return (& $fail "the chat of #$($job.seq) moved on at the PC - the list is out of date, refresh it") }
    }
    switch -Exact ($Act) {
        'now' {
            if ($job.state -ne 'queued') { return (& $fail "#$($job.seq) is $($job.state) - send now is for a queued job") }
            Set-ChatqJobFirst $job
            # the watcher that read this is the one told; nothing waits for it
            Send-ChatqWake 'now'
            if ($env:CHATQ_WATCHER -ne '1' -and -not (Test-ChatqWatcherAlive)) { try { $null = Start-ChatqWatcherProcess } catch {} }
            return [pscustomobject]@{ Ok = $true; Say = "#$($job.seq) goes next - a probe first, so nothing is sent while the limit still holds"; Job = $job }
        }
        'skip' {
            if ($job.state -eq 'running') { return (& $fail "#$($job.seq) is running - use stop") }
            if ($job.state -notin 'queued', 'failed', 'needs-input') { return (& $fail "#$($job.seq) is $($job.state) - nothing to skip") }
            Complete-ChatqJob $job 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'skipped from the phone' }) 'skipped from the phone'
            return [pscustomobject]@{ Ok = $true; Say = "#$($job.seq) skipped"; Job = $job }
        }
        'stop' {
            if ($job.state -ne 'running') { return (& $fail "#$($job.seq) is $($job.state) - nothing to stop") }
            $r = Stop-ChatqJobRun $job
            $say = switch ($r) {
                'cancelling' { "#$($job.seq) stopping" }
                'failed' { "#$($job.seq) marked failed - its watcher was already gone" }
                default { "#$($job.seq) had already ended" }
            }
            return [pscustomobject]@{ Ok = ($r -ne 'not running'); Say = $say; Job = $job }
        }
        'retry' {
            if ($job.state -notin 'failed', 'needs-input') { return (& $fail "#$($job.seq) is $($job.state) - nothing to retry") }
            $r = Reset-ChatqPhoneJob 'retry' $job $Cap
            if ($r.Error) { return (& $fail $r.Error) }
            return [pscustomobject]@{ Ok = $true; Say = $r.Say; Job = $job }
        }
        'allow' {
            if ($job.provider -ne 'claude') { return (& $fail 'allow is Claude only - use retry') }
            if ($job.state -ne 'needs-input') { return (& $fail "#$($job.seq) is $($job.state) - allow is for a job that needs input") }
            $r = Reset-ChatqPhoneJob 'allow' $job $Cap
            if ($r.Error) { return (& $fail $r.Error) }
            return [pscustomobject]@{ Ok = $true; Say = $r.Say; Job = $job }
        }
    }
    return (& $fail "nothing to $Act")
}

function New-ChatqPhoneJob {
    <#
    A job for a chat from the phone - the board's send and continue, and an
    alert reply's prompt (Invoke-ChatqReply): the text checked (not empty,
    8000 characters at most; -Noun says what it was, message or reply), the
    chat's own mode brought down to -Cap (keep, the default: as it is) -
    under a cap a Codex chat's sandbox never wider than workspace-write
    (Test-ChatqPhoneSandbox) - and queued as rule phone with its links
    left as text (-NoLinks). -Mode: the mode to start from in place of the
    chat's own - a reply's old job's, when it had one of its own; -OwnIfLower
    then lets the chat's own win when it ranks lower, as it does once a
    prompt was typed into the chat after that job. -JobHome: the chat's
    config dir, $null for the default one; left out, the environment's.
    -Kind continue: the words Claude Code itself sends after a limit, no
    text. Returns @{ Error; Job; Note } - Note the words about the mode, for
    the answer.
    #>
    param($Row, [string]$Text, [string]$Cap = $script:ChatqKeepMode, $JobHome, [ValidateSet('prompt', 'continue')][string]$Kind = 'prompt',
        [string]$Mode, [switch]$OwnIfLower, [ValidateSet('message', 'reply')][string]$Noun = 'message')
    $fail = { param($t) [pscustomobject]@{ Error = $t; Job = $null; Note = '' } }
    if ($Kind -eq 'prompt') {
        if (-not $Text.Trim()) { return (& $fail "an empty $Noun - nothing queued") }
        if ($Text.Length -gt 8000) { return (& $fail "that $Noun is $($Text.Length) characters, 8000 at most - nothing queued") }
        # The same words for the same chat while the first is still to run
        # or running: a second tap, each sealed afresh, so no nonce tells
        # them apart. Queued, it ran once the first had finished - into a
        # chat that had moved on since.
        $same = @(Get-ChatqJobs | Where-Object {
                $_.state -in 'queued', 'running' -and [string]$_.sessionId -eq [string]$Row.Id -and [string]$_.provider -eq [string]$Row.Provider -and
                $_.kind -ne 'continue' -and (Read-ChatqPrompt $_) -ceq $Text.Trim()
            }) | Select-Object -First 1
        if ($same) { return (& $fail "the same $Noun is already queued as #$($same.seq) - nothing queued") }
    }
    $info = Get-ChatqJobInfo $Row
    if ($info.Error) { return (& $fail "nothing queued: $($info.Error)") }
    $note = ''
    # never a mode the message names: -Mode, else the chat's own
    $jm = $Mode
    if ($Row.Provider -eq 'codex') {
        # -Mode is a sandbox word here - an old job's own pick; anything
        # else (a Claude mode an older chatq stored) is none. The sandbox
        # it runs in is that, else the chat's own; under a cap one wider
        # than workspace-write is capped as the job's pick, and the chat's
        # stays as it is on the job (Get-ChatqCodexRunSandbox). The run
        # then leaves the chat in workspace-write (spike S11), so the
        # answer says so when the chat's own was wider.
        if ($jm -cnotin $script:ChatqCodexSandboxes) { $jm = '' }
        $own = [string]$info.Sandbox
        if ($jm -and $OwnIfLower -and (Get-ChatqCodexSandboxRank $own) -lt (Get-ChatqCodexSandboxRank $jm)) {
            $jm = $own
            $note = " - runs in $jm, the chat's own at the PC"
        }
        if (-not (Test-ChatqPhoneSandbox $(if ($jm) { $jm } else { $own }) $Cap)) {
            $jm = 'workspace-write'
            $note = " - runs in workspace-write, the phone's limit"
            if (Get-ChatqCodexStickSay $own $jm) { $note += ' - and the chat keeps it for later jobs' }
        }
    }
    else {
        if ($jm -and $OwnIfLower -and (Get-ChatqModeRank ([string]$info.Mode)) -lt (Get-ChatqModeRank $jm)) {
            $jm = [string]$info.Mode
            $note = " - runs in $jm, the chat's own at the PC"
        }
        $lim = Limit-ChatqPhoneMode $(if ($jm) { $jm } else { [string]$info.Mode }) $Cap $Row.Provider
        if ($lim.Capped) { $jm = $lim.Mode; $note = " - runs in $($lim.Mode), the phone's limit" }
    }
    $how = @{ Row = $Row; Info = $info; Prompt = $Text; Kind = $Kind; Rule = 'phone'; Mode = $jm; NoLinks = $true }
    if ($PSBoundParameters.ContainsKey('JobHome')) { $how['JobHome'] = $JobHome }
    $r = New-ChatqJob @how
    if ($r.Error) { return (& $fail "nothing queued: $($r.Error)") }
    return [pscustomobject]@{ Error = $null; Job = $r.Job; Note = $note }
}

function New-ChatqPhoneNewChat {
    <#
    A new chat from the phone, in a folder its board or list offered - never
    a path the phone typed: the folder must still be there. -Name is the
    title (control and format characters out, 60 at most), else a neutral
    'phone chat 14:02' - not the text's first line, since every alert about
    the job carries its title through the push service - held until Claude
    titles the chat (Update-ChatqHeldTitle). It runs in reply.newMode
    brought down to reply.maxMode, in the default config dir, as the
    console's new chat. Returns @{ Error; Job; Mode; Capped }.
    #>
    param([string]$Cwd, [string]$Name, [string]$Text, $Rc)
    $fail = { param($t) [pscustomobject]@{ Error = $t; Job = $null; Mode = $null; Capped = $false } }
    # one on another machine is not asked (Test-ChatOverlayFolder): a share
    # asleep would hold the watcher's tick
    if (-not $Cwd -or -not (Test-ChatOverlayFolder $Cwd)) { return (& $fail 'that folder is gone - nothing queued') }
    if (-not $Text.Trim()) { return (& $fail 'an empty message - nothing queued') }
    if ($Text.Length -gt 8000) { return (& $fail "that message is $($Text.Length) characters, 8000 at most - nothing queued") }
    $title = (([string]$Name) -replace '[\p{Cc}\p{Cf}]', ' ').Trim()
    $title = (Limit-ChatqText $title 60).TrimEnd()
    $cap = if ($Rc.MaxMode) { $Rc.MaxMode } else { $script:ChatqKeepMode }
    $lim = Limit-ChatqPhoneMode $(if ($Rc.NewMode) { $Rc.NewMode } else { 'default' }) $cap
    $how = @{ Kind = 'new'; Cwd = $Cwd; Prompt = $Text; Mode = $lim.Mode; Rule = 'phone'; NoLinks = $true; JobHome = $null }
    if ($title) { $how['Title'] = $title }
    else { $how['Title'] = "phone chat $((Get-Date).ToString('HH:mm'))"; $how['Set'] = @{ titleHeld = $true } }
    $r = New-ChatqJob @how
    if ($r.Error) { return (& $fail "nothing queued: $($r.Error)") }
    return [pscustomobject]@{ Error = $null; Job = $r.Job; Mode = $lim.Mode; Capped = [bool]$lim.Capped }
}

function Invoke-ChatqReadAct {
    <#
    An alert's act read: its chat's whole answer once more on the down topic
    (Send-ChatqReplyText -Again) - a job's, from its log, else the chat's
    transcript. Not counted against the day's whole answers twice for one
    alert (with a relay, each one that has to go through ntfy.sh is); sent
    again within 3 hours only when the first went as an attachment, which
    ntfy.sh keeps 3 hours, or was kept by the relay - with a relay, whatever
    the first did, as an ack saying otherwise would hide it there. No push:
    the page is open and waiting. What went wrong is an ack under the alert's id, so the page
    can say it. Returns @{ Act; Feedback; Job }.
    #>
    param($Entry, [string]$Aid, $Rc)
    $job = if ($Entry.jobId) { Find-ChatqJob ([string]$Entry.jobId) -Exact } else { $null }
    if (-not $job -and $Entry.sessionId) {
        $job = ConvertTo-ChatqLiveJob $Entry
        if ($Entry.provider) { $job.provider = [string]$Entry.provider }
    }
    $sent = [bool](Send-ChatqReplyText $Rc $Aid ([string]$Entry.event) $job -Again)
    $say = if ($sent) { 'the whole answer sent again' } elseif ($script:ChatqReplyTextWhy) { $script:ChatqReplyTextWhy } else { 'the whole answer could not be sent' }
    Write-ChatqReplyLog "-> read: $say"
    # with a relay the ack counts itself, and only on its way to ntfy.sh
    if (-not $sent -and ($Rc.Keep -or (Add-ChatqDownCount $Rc 'other'))) { $null = Send-ChatqComposeAck $Rc $Aid 'read' $false $say }
    return [pscustomobject]@{ Act = 'read'; Feedback = $say; Job = $null }
}

#endregion

#region handles

function Get-ChatqFolderKey {
    # one folder, however it was written: d:/x and D:\x\ are the same one
    param([string]$Path)
    $p = ([string]$Path).Trim()
    try { $p = [System.IO.Path]::GetFullPath($p) } catch {}
    return $p.TrimEnd('\', '/').ToLowerInvariant()
}

function Get-ChatqPickKey {
    # what a handle stands for, one string: a chat, a job or a folder
    param($Pick)
    switch ([string](Get-ChatField $Pick 'kind')) {
        'chat' { return "chat|$(Get-ChatField $Pick 'sessionId')" }
        'job' { return "job|$(Get-ChatField $Pick 'jobId')" }
        'folder' { return "folder|$(Get-ChatqFolderKey ([string](Get-ChatField $Pick 'cwd')))" }
    }
    return $null
}

# Deferred: DEFERRED.md "The board's handle moves on with a board the chat view was not drawn from"
function Register-ChatqPicks {
    <#
    Handles for what a board or a list names, in one Use-ChatqReplyState
    block: -Items are @{ Key; Pick }, Pick a hashtable (kind, sessionId,
    provider, path, cwd, home, title, jobId, seq, mark). A chat, job or
    folder that has a handle still good keeps it - its expiry moved on - so
    a page that asks every 30 s does not fill the 300 with the same chats,
    and a chat view left open keeps working. Its at moves on too, and a
    job's mark is the job's now: what the phone was last shown, which an act
    is checked against (Get-ChatqMovedOn). Returns key -> handle; throws
    when replies.json cannot be saved.
    #>
    param($Rc, [object[]]$Items)
    $pickItems = @($Items)
    $pickHours = if ($Rc -and $Rc.Hours) { [double]$Rc.Hours } else { 12 }
    # A Claude chat's transcript length as the board is built (len): what is
    # written after it the phone has not seen. Its path from the handle, else
    # where Claude Code puts it for that folder - no search, before the lock.
    foreach ($it in $pickItems) {
        $pk = if ($it) { $it.Pick } else { $null }
        if (-not $pk -or [string]$pk['kind'] -notin 'chat', 'job' -or [string]$pk['provider'] -notin '', 'claude') { continue }
        $pp = [string]$pk['path']
        if (-not $pp -and $pk['sessionId'] -and $pk['cwd']) {
            $ph = if ($pk['home']) { [string]$pk['home'] } else { $script:ChatClaudeHome }
            $pp = Join-Path (Join-Path (Join-Path $ph 'projects') (Get-ChatSlug ([string]$pk['cwd']))) "$($pk['sessionId']).jsonl"
        }
        if ($pp) { try { $fi = [System.IO.FileInfo]::new($pp); if ($fi.Exists) { $pk['len'] = [int64]$fi.Length } } catch {} }
    }
    return (Use-ChatqReplyState {
            param($st)
            $now = Get-Date
            $until = $now.AddHours($pickHours).ToUniversalTime().ToString('o')
            $byKey = @{}
            foreach ($e in @($st.picks.GetEnumerator())) {
                $x = ConvertTo-ChatqDate $e.Value.expires
                if (-not $x -or $x -lt $now) { continue }
                $k = Get-ChatqPickKey $e.Value
                if ($k) { $byKey[$k] = $e.Key }
            }
            $map = @{}
            foreach ($it in $pickItems) {
                if (-not $it -or -not $it.Key -or $map.ContainsKey($it.Key)) { continue }
                $h = $byKey[$it.Key]
                if (-not $h) { do { $h = New-ChatqRandomName 6 } while ($st.picks.ContainsKey($h)) }
                $p = @{}
                foreach ($k in $it.Pick.Keys) { $p[$k] = $it.Pick[$k] }
                $p['at'] = Get-ChatqStamp
                $p['expires'] = $until
                $st.picks[$h] = $p
                $map[$it.Key] = $h
            }
            $map
        } $pickHours)
}

function Set-ChatqBoardHandles {
    # the handles in place of the keys a board or list was built with
    param($Body, [hashtable]$Map)
    foreach ($section in 'open', 'cut', 'queue', 'recent', 'chats', 'folders') {
        if (-not $Body.Contains($section)) { continue }
        foreach ($row in @($Body[$section])) {
            if (-not $row) { continue }
            if ($row.Contains('h')) { $row['h'] = [string]$Map[[string]$row['h']] }
            if ($row.Contains('jobs')) { foreach ($j in @($row['jobs'])) { if ($j) { $j['h'] = [string]$Map[[string]$j['h']] } } }
        }
    }
}

#endregion

#region the board

function ConvertTo-ChatqIso {
    # epoch ms, a date or an ISO string as UTC ISO; $null for none
    param($Value)
    if ($null -eq $Value -or '' -eq $Value) { return $null }
    try {
        if ($Value -is [datetime]) { return $Value.ToUniversalTime().ToString('o') }
        $ms = $Value -as [int64]
        if ($null -ne $ms -and "$Value" -match '^\d{10,}$') { return [DateTimeOffset]::FromUnixTimeMilliseconds($ms).UtcDateTime.ToString('o') }
        $d = ConvertTo-ChatqDate $Value
        if ($d) { return $d.ToUniversalTime().ToString('o') }
    }
    catch {}
    return $null
}

function Get-ChatqBoardLine {
    # one line of text, whitespace folded, cut to -Max without splitting an emoji
    param([string]$Text, [int]$Max)
    # a cast to text first: with no line -replace gives an empty array, which has no Trim
    $t = ([string]((([string]$Text) -split "`n" | Where-Object { $_.Trim() } | Select-Object -First 1) -replace '\s+', ' ')).Trim()
    return (Limit-ChatqText $t $Max -Ellipsis)
}

# Deferred: DEFERRED.md "Background work on the overlay: what it leaves out"
# Deferred: DEFERRED.md "Codex chats on the phone board"
# Deferred: DEFERRED.md "Row tiles on macOS, in -Print and on the phone's board"
function ConvertTo-ChatqPhoneBoard {
    <#
    The board the phone draws, from what the overlay computes: -Snap is
    data/overlay.json as the overlay wrote it (rows, recent, header.usage),
    or the same built by a scan (Get-ChatqBoardScan). -Jobs and -Eta are the
    queue as chatqlist reads it. Pure, for the tests. Returns @{ Body;
    Items } - Body the board with a key in every h, Items what each key
    stands for, for Register-ChatqPicks.
      open    chats open in VS Code or a terminal: waiting, working or idle,
              the newest prompt, the blue new-turn dot, the jobs riding on it.
              Its acts, and a cut-off's and a Recent one's: what the page may
              do with the chat itself (Get-ChatqPhoneChatActs)
      cut     chats the limit or a 529 stopped: the overlay's own words, the
              reset when the scan knows it, a continue queued for it
      windows VS Code windows on a folder (the snapshot's ui.windows) that no
              open or cut row is in: { n: the folder's name, g: its key }, so
              the page heads the project with no rows. Every open and cut
              row says g, its folder's key (\ as /, no trailing slash, lower
              case), '' with no cwd.
      dirs    each such key's folder as it is on this PC ({ g: path }, / for
              \, no trailing slash, its own case), for the page's Open in
              VS Code on a project and a chat (tunnelFolderUrl in
              docs/reply.html): g is lower case, and a path in another case
              is another workspace to VS Code.
      queue   jobs queued, running, needing input, and failed in the last
              12 hours, with "sends" as chatqlist has it - or what the
              watcher holds one back for (Format-ChatOverlayDeferral)
      recent  the overlay's Recent list
      folders where a new chat can start: the board's chats' folders, the
              console's, the queue's - 15 at most
    Titles 60 characters, prompts 120. -Home is the chats' config dir,
    $null for the default one. -CutInfo: session id -> reset time. -Asks:
    session id -> the question a waiting chat asks (Get-ChatqAskView), put
    on its open row as ask, and said in its what (src/ask.ps1).
    A row whose chat's mode was read (its row's mode: an open chat's from
    Update-ChatOverlayText, a cut-off's or a Recent one's from
    Add-ChatqBoardModes) says it as the list does: m brought down to -Cap,
    mc when it was, known. None is said for one not read: the page then
    says the cap. A cut row with an auto-continue state (the row's auto,
    Get-ChatqAutoState) has its words in full as al; d is the row's own
    short words, the overlay's, as ever. A queue row's m is what its job
    runs in - for a Codex job its sandbox (Get-ChatqCodexRunSandbox) -
    brought down to -Cap as a Retry from the phone brings it, mc when it
    was: the page says it when the board has no row of the job's chat, as
    for a Codex chat it never has.
    #>
    param($Snap, [object[]]$Jobs, [hashtable]$Eta, [string]$From = 'overlay', [datetime]$Now = (Get-Date), $HomeDir, [hashtable]$CutInfo, [string[]]$Folders,
        [hashtable]$Asks, [string]$Cap = $script:ChatqKeepMode)
    $items = [System.Collections.Generic.List[object]]::new()
    $known = @{}
    # what the page may do with a row's chat (acts); an overlay's dot alone can
    # be marked, a scan has none
    $actsOf = {
        param($r, $row)
        $new = if ($From -eq 'overlay' -and (Test-ChatqRowMarkable $r)) { [bool](Get-ChatField $r 'unread') } else { $null }
        $held = [bool]@($boardJobs | Where-Object { [string]$_.sessionId -eq [string](Get-ChatField $r 'sessionId') -and (Test-ChatqJobHolds $_) }).Count
        $row['acts'] = @(Get-ChatqPhoneChatActs -SessionId ([string](Get-ChatField $r 'sessionId')) -Cwd ([string](Get-ChatField $r 'cwd')) -Status ([string](Get-ChatField $r 'status')) `
                -Where ([string](Get-ChatField $r 'where')) -Held $held -New $new)
    }
    $key = {
        param([string]$k, [hashtable]$pick)
        if (-not $known.ContainsKey($k)) { $known[$k] = $true; $items.Add(@{ Key = $k; Pick = $pick }) }
        $k
    }
    $cutoff12 = $Now.AddHours(-12)
    $boardJobs = @(@($Jobs) | Where-Object {
            $_ -and ($_.state -in 'queued', 'running', 'needs-input' -or ($_.state -eq 'failed' -and (ConvertTo-ChatqDate $_.endedAt) -gt $cutoff12))
        })
    # the job as the board shows it goes with its handle (mark): an act on
    # one that changed since is refused (Invoke-ChatqJobAct)
    $jobKey = {
        param($j)
        & $key "job|$($j.id)" @{ kind = 'job'; jobId = [string]$j.id; seq = [int]$j.seq; sessionId = [string]$j.sessionId; title = [string]$j.title; mark = (Get-ChatqJobMark $j); path = [string]$j.path }
    }
    $sendsOf = {
        param($j)
        switch ([string]$j.state) {
            # held back by the watcher for a reason of its own: that reason,
            # in the panel's words, which the page shows as they are
            'queued' { $e = Format-ChatOverlayDeferral $j $Now; if (-not $e -and $Eta) { $e = [string]$Eta[$j.id] }; if ($e) { $e } else { 'next' } }
            'running' { 'running now' }
            'needs-input' { 'needs you' }
            default { [string]$j.state }
        }
    }
    $jobsOf = {
        param([string]$sid)
        @(foreach ($j in $boardJobs) {
                if ($sid -and [string]$j.sessionId -eq $sid) { [ordered]@{ h = (& $jobKey $j); n = [int]$j.seq; s = [string]$j.state; e = (& $sendsOf $j); k = [string]$j.kind } }
            })
    }
    $chatKey = {
        param([string]$sid, [string]$cwd, [string]$title, [string]$path)
        $p = @{ kind = 'chat'; sessionId = $sid; provider = 'claude'; cwd = $cwd; title = $title; home = $HomeDir }
        if ($path) { $p['path'] = $path }
        & $key "chat|$sid" $p
    }
    $modeOf = {
        param($r, $row)
        $m = [string](Get-ChatField $r 'mode')
        if (-not $m) { return }
        $lim = Limit-ChatqPhoneMode $m $Cap
        $row['m'] = [string]$lim.Mode; $row['mc'] = [bool]$lim.Capped; $row['known'] = $true
    }
    # the folder as the page groups by it (g): the overlay's own folder key
    # (Get-ChatFolderKey), not Get-ChatqFolderKey's, which asks the file
    # system's full path and says \ ; '' for a row with no folder
    $groupKey = {
        param([string]$p)
        Get-ChatFolderKey $p
    }
    # the folder itself by that key (dirs), the first one seen for it
    $dirs = [ordered]@{}
    $dirOf = {
        param([string]$g, [string]$p)
        $d = $p.Trim().TrimEnd('\', '/') -replace '\\', '/'
        if ($g -and $d -and -not $dirs.Contains($g)) { $dirs[$g] = $d }
    }
    $more = 0
    $open = [System.Collections.Generic.List[object]]::new()
    $cut = [System.Collections.Generic.List[object]]::new()
    foreach ($r in @($Snap.rows)) {
        if (-not $r) { continue }
        $kind = [string](Get-ChatField $r 'kind')
        $chat = [string](Get-ChatField $r 'chat')
        $sid = [string](Get-ChatField $r 'sessionId')
        if (-not $sid -or $kind -eq 'job') { continue }
        $title = Format-ChatTitle ([string](Get-ChatField $r 'title')) 60
        $cwd = [string](Get-ChatField $r 'cwd')
        $since = Get-ChatField $r 'since'
        if ($chat -eq 'cutoff' -or [string](Get-ChatField $r 'status') -eq 'cutoff') {
            if ($cut.Count -ge 10) { $more++; continue }
            $detail = [string](Get-ChatField $r 'detail')
            $reset = if ($CutInfo -and $CutInfo[$sid]) { ConvertTo-ChatqIso $CutInfo[$sid] } else { $null }
            # the cut-off's own why where auto-continue's state carries it -
            # its words, "#12 auto - 529" say, need not start with 529
            $au = Get-ChatField $r 'auto'
            $cw = if ($au) { [string](Get-ChatField $au 'cutWhy') } else { '' }
            $crow = [ordered]@{
                h = (& $chatKey $sid $cwd ([string](Get-ChatField $r 'title')) ([string](Get-ChatField $r 'path'))); id8 = $sid.Substring(0, [Math]::Min(8, $sid.Length)); t = $title
                f = [string](Get-ChatField $r 'project'); g = (& $groupKey $cwd); where = [string](Get-ChatField $r 'where'); why = $(if ($cw -eq 'overloaded' -or (-not $cw -and $detail -like '529*')) { 'overloaded' } else { 'limit' })
                d = $detail; reset = $reset; age = (ConvertTo-ChatqIso $since); jobs = @(& $jobsOf $sid)
            }
            # what auto-continue does with it, in full, as the overlay's
            # tooltip and -Print say it
            if ($au -and [string](Get-ChatField $au 'long')) { $crow['al'] = [string](Get-ChatField $au 'long') }
            & $modeOf $r $crow
            & $actsOf $r $crow
            & $dirOf $crow['g'] $cwd
            $cut.Add($crow)
            continue
        }
        if ($kind -ne 'session' -or $chat -notin 'waiting', 'busy', 'idle') { continue }
        # a Codex or Antigravity job's chat the overlay lists as its watch tab (a
        # tab row): the phone has no view of one (DEFERRED.md "Codex chats on the
        # phone board"); left in, it would show as a Claude chat
        if ([string](Get-ChatField $r 'provider') -in 'codex', 'antigravity', 'copilotcli') { continue }
        if ($open.Count -ge 25) { $more++; continue }
        # a question it waits on: waiting, whatever the registry says while
        # chatq's hook holds the question
        $ask = if ($Asks) { $Asks[$sid] } else { $null }
        if ($ask) { $chat = 'waiting' }
        $row = [ordered]@{
            h = (& $chatKey $sid $cwd ([string](Get-ChatField $r 'title')) $null); id8 = $sid.Substring(0, [Math]::Min(8, $sid.Length)); t = $title
            f = [string](Get-ChatField $r 'project'); g = (& $groupKey $cwd); where = [string](Get-ChatField $r 'where'); state = $chat
            what = $(if ($ask) { Get-ChatqAskWhat $ask } elseif ($chat -eq 'waiting') { [string](Get-ChatField $r 'detail') } else { '' })
            prompt = (Get-ChatqBoardLine ([string](Get-ChatField $r 'prompt')) 120); new = [bool](Get-ChatField $r 'unread')
            age = (ConvertTo-ChatqIso $since); jobs = @(& $jobsOf $sid)
        }
        # gone quiet (the overlay's quiet block): since when, a chat at work only,
        # or one a queued run is in
        $quiet = Get-ChatField $r 'quiet'
        if ($quiet -and -not $ask -and ($chat -eq 'busy' -or [string](Get-ChatField $r 'status') -eq 'running')) { $row['quiet'] = ConvertTo-ChatqIso (Get-ChatField $quiet 'since') }
        # the question it waits on, every option with its description
        if ($ask) { $row['ask'] = $ask }
        & $modeOf $r $row
        & $actsOf $r $row
        & $dirOf $row['g'] $cwd
        $open.Add($row)
    }
    $queue = [System.Collections.Generic.List[object]]::new()
    foreach ($j in $boardJobs) {
        if ($queue.Count -ge 30) { $more++; continue }
        # what the job itself runs in, for a chat view the board has no row
        # of its chat for - a Codex job's always: its sandbox. Brought down
        # to -Cap as the view's Retry brings it (Invoke-ChatqJobAct), mc
        # when it was, so the chip never names one the phone will not run.
        $qm = if ($j.provider -eq 'codex') { (Get-ChatqCodexRunSandbox $j).Sandbox } elseif ($j.mode) { [string]$j.mode } elseif ($j.modeAtQueue) { [string]$j.modeAtQueue } else { 'default' }
        $qc = $false
        if ($j.provider -eq 'codex') { if (-not (Test-ChatqPhoneSandbox $qm $Cap)) { $qm = 'workspace-write'; $qc = $true } }
        else { $ql = Limit-ChatqPhoneMode $qm $Cap $j.provider; $qm = [string]$ql.Mode; $qc = [bool]$ql.Capped }
        $qrow = [ordered]@{
            h = (& $jobKey $j); n = [int]$j.seq; t = (Format-ChatTitle ([string]$j.title) 60); s = [string]$j.state; e = (& $sendsOf $j)
            k = [string]$j.kind; p = [string]$j.provider; f = $(if ($j.cwd) { Split-Path ([string]$j.cwd).TrimEnd('\', '/') -Leaf } else { '' })
            id8 = $(if ($j.sessionId) { ([string]$j.sessionId).Substring(0, [Math]::Min(8, ([string]$j.sessionId).Length)) } else { '' })
            m = $qm; mc = $qc
        }
        # a run with a row of its own that has gone quiet (kind job, never an
        # open row here): since when
        $jr = @($Snap.rows | Where-Object { [string](Get-ChatField $_ 'key') -eq "j:$($j.id)" }) | Select-Object -First 1
        $quiet = if ($jr) { Get-ChatField $jr 'quiet' }
        if ($quiet) { $qrow['quiet'] = ConvertTo-ChatqIso (Get-ChatField $quiet 'since') }
        $queue.Add($qrow)
    }
    $recent = [System.Collections.Generic.List[object]]::new()
    foreach ($r in @($Snap.recent)) {
        if (-not $r) { continue }
        $sid = [string](Get-ChatField $r 'sessionId')
        if (-not $sid) { continue }
        if ($recent.Count -ge 15) { $more++; continue }
        $rrow = [ordered]@{
            h = (& $chatKey $sid ([string](Get-ChatField $r 'cwd')) ([string](Get-ChatField $r 'title')) $null); id8 = $sid.Substring(0, [Math]::Min(8, $sid.Length))
            t = (Format-ChatTitle ([string](Get-ChatField $r 'title')) 60); f = [string](Get-ChatField $r 'project'); age = (ConvertTo-ChatqIso (Get-ChatField $r 'since'))
        }
        & $modeOf $r $rrow
        & $actsOf $r $rrow
        $recent.Add($rrow)
    }
    # where a new chat can start: folders chatq already knows, never one the
    # phone names
    $fold = [System.Collections.Generic.List[object]]::new()
    $seenF = @{}
    # a VS Code task's row is no chat: its folder is not offered for one
    $cands = @(@($Snap.rows | Where-Object { [string](Get-ChatField $_ 'kind') -ne 'task' } | ForEach-Object { Get-ChatField $_ 'cwd' }) + @($Snap.recent | ForEach-Object { Get-ChatField $_ 'cwd' }) + @($Folders) + @($boardJobs | ForEach-Object { $_.cwd }))
    foreach ($c in $cands) {
        $c = ([string]$c).TrimEnd('\', '/')
        if (-not $c -or $fold.Count -ge 15) { continue }
        $k = Get-ChatqFolderKey $c
        if ($seenF[$k]) { continue }
        $seenF[$k] = $true
        $leaf = Split-Path $c -Leaf
        if (-not $leaf) { $leaf = $c }
        $fold.Add([ordered]@{ h = (& $key "folder|$k" @{ kind = 'folder'; cwd = $c; title = $leaf }); n = $leaf; w = $(Split-Path $c -Parent) })
    }
    $usage = @(foreach ($u in @($Snap.header.usage)) {
            if (-not $u) { continue }
            $at = Get-ChatField $u 'at'
            # by the figure's own time, not the overlay's looser stale
            $old = if ($at) { Test-ChatqUsageStale ([DateTimeOffset]::FromUnixTimeMilliseconds([long]$at).LocalDateTime) $Now } else { [bool](Get-ChatField $u 'stale') }
            [ordered]@{
                p = [string]$u.provider
                parts = @(foreach ($w in @($u.windows)) {
                        if ($w) { [ordered]@{ w = [string]$w.label; pct = [int]$w.percent; reset = (ConvertTo-ChatqIso (Get-ChatField $w 'resetsAt')); limited = [bool](Get-ChatField $w 'limited'); sev = [string](Get-ChatField $w 'severity') } }
                    })
                asof = (ConvertTo-ChatqIso $at); stale = $old; st = [string](Get-ChatField $u 'status')
            }
        })
    # a VS Code window on a folder none of the open or cut-off chats is in:
    # the project, name only, for the page to head with no rows
    $rowG = @{}
    foreach ($x in @($open) + @($cut)) { if ($x -and $x['g']) { $rowG[[string]$x['g']] = $true } }
    $wins = [System.Collections.Generic.List[object]]::new()
    foreach ($w in @(Get-ChatField (Get-ChatField $Snap 'ui') 'windows')) {
        if (-not $w) { continue }
        $wc = ([string](Get-ChatField $w 'cwd')).Trim().TrimEnd('\', '/')
        $wg = & $groupKey $wc
        if (-not $wg -or $rowG[$wg]) { continue }
        $rowG[$wg] = $true
        $wn = Split-Path $wc -Leaf
        $wins.Add([ordered]@{ n = $(if ($wn) { $wn } else { $wc }); g = $wg })
        & $dirOf $wg $wc
    }
    $body = [ordered]@{
        v = 3; kind = 'board'; ref = ''; ts = 0; host = ''; cap = ''; newMode = ''; listen = ''; until = $null; compose = $true; from = $From; left = 0
        usage = @($usage); open = @($open.ToArray()); cut = @($cut.ToArray()); windows = @($wins.ToArray()); dirs = $dirs; queue = @($queue.ToArray()); recent = @($recent.ToArray()); folders = @($fold.ToArray()); more = $more
    }
    return [pscustomobject]@{ Body = $body; Items = $items.ToArray() }
}

# Deferred: DEFERRED.md "A `claude -p` that is not chatq's"
# Deferred: DEFERRED.md "Listening all the time off Windows"
function Get-ChatqBoardScan {
    <#
    The overlay's rows with no overlay running, or its snapshot older than 2
    minutes: the registry of open chats and the VS Code tabs with no process
    (Read-ChatOpenTabs), each one's title and newest prompt
    (Update-ChatOverlayText), the chats cut off in the last 12 hours with
    auto-continue's state for each (Get-ChatqAutoRowStates), the queue and
    the Recent list, turned into rows by the overlay's own
    Get-ChatOverlayRows - and usage from the tools' own caches
    (Get-ChatqUsage), shaped as the overlay shapes a figure it did not ask
    live, never the usage endpoint. Bounded reads only; the
    same shape as data/overlay.json, plus CutInfo (session id -> reset).
    #>
    param([datetime]$Now = (Get-Date))
    $ctx = New-ChatOverlayContext
    $ctx.RecentWhole = $true
    # kept between boards too, so a status's time survives a rewrite of the
    # registry that did not change it (Read-ChatqSessionRegistry)
    if ($null -eq $script:ChatqBoardRegCache) { $script:ChatqBoardRegCache = @{} }
    $entries = @(try { Read-ChatqSessionRegistry (Join-Path $ctx.ClaudeHome 'sessions') $script:ChatqBoardRegCache } catch { @() })
    $alive = @($entries | Where-Object { $_.SessionId -and (Test-ChatqSessionAlive $_) })
    $live = @($alive | Where-Object { -not $_.Kind -or $_.Kind -eq 'interactive' })
    foreach ($e in $live) { try { Update-ChatOverlayText $ctx $e } catch {} }
    # a tab a window's reload brought back: open, with no process yet - a
    # row as the overlay's pass makes one, never one of $live
    $tabs = @(try { Read-ChatOpenTabs } catch { @() })
    foreach ($tb in $tabs) { try { Update-ChatOverlayText $ctx $tb } catch {} }
    # an idle chat's workflows, background agents and shells, each transcript
    # read on from where the last board left it
    if ($null -eq $script:ChatqBoardBgCache) { $script:ChatqBoardBgCache = @{} }
    $bg = try { Update-ChatOverlayBackground $script:ChatqBoardBgCache $live $alive $ctx.Text $null -Whole } catch { @{} }
    $jobs = @(Get-ChatqJobs | Where-Object { $_.state -in 'queued', 'running', 'needs-input' })
    $blocks = try { Get-ChatqBlocks } catch { @{} }
    $eta = if ($jobs) { Get-ChatqEta $jobs $blocks } else { @{} }
    $wrapped = @($jobs | ForEach-Object { [pscustomobject]@{ Job = $_; First = $(if ($_.kind -eq 'continue') { 'continue' } else { (Get-ChatqPromptStats ([string](Read-ChatqPrompt $_))).First }) } })
    $working = @($live | Where-Object { $_.Status -in 'busy', 'waiting' } | ForEach-Object { [string]$_.SessionId })
    # the cut-off look kept between boards, as the watcher's own scan keeps
    # its $W.CutCache: a transcript not written since is not read again
    if ($null -eq $script:ChatqBoardCutCache) { $script:ChatqBoardCutCache = @{} }
    $cutRows = @(try { Get-ChatqCutOffChats @() -Hours 12 -Skip $working -Cache $script:ChatqBoardCutCache } catch { @() })
    $cutInfo = @{}
    foreach ($c in $cutRows) { if ($c.ResetsAt) { $cutInfo[[string]$c.Id] = $c.ResetsAt } }
    # what auto-continue does with each, as the overlay's pass works it out
    # (Update-ChatOverlayAuto) but queueing nothing: every job, since a
    # marker's job that ended says failed or declined, and the markers only
    # when the automatic mode has anything to do
    $auto = @{}
    try {
        $acfg = Get-ChatqAutoConfig
        $want = Test-ChatqAutoWanted $acfg
        $every = if ($want) { @(Get-ChatqJobs) } else { $jobs }
        $marks = if ($want) { Get-ChatqAutoMarkers } else { $null }
        $auto = Get-ChatqAutoRowStates -CutOff $cutRows -Jobs $every -Live $alive -Config $acfg -Markers $marks -Now $Now -Eta $eta
    }
    catch {}
    $rows = @(Get-ChatOverlayRows -Sessions $live -Texts $ctx.Text -Jobs $wrapped -Eta $eta -Now $Now -CutOff $cutRows -Unread @{} -Auto $auto -Background $bg -Tabs $tabs)
    try { Update-ChatOverlayRecent $ctx (@($live | ForEach-Object { [string]$_.SessionId }) + @($rows | ForEach-Object { [string]$_.sessionId })) $Now } catch {}
    $usage = @(foreach ($u in @(try { Get-ChatqUsage } catch { @() })) {
            # a rollout record can carry no time: $Now stands in for the
            # converter's own stale, set aside for the board's below
            $e = ConvertTo-ChatOverlayUsage $u.Provider 'cache' ([pscustomobject]@{ Windows = $u.Windows; At = $(if ($u.AsOfAt) { $u.AsOfAt } else { $Now }) }) $Now '' $blocks
            $e.at = ConvertTo-ChatOverlayMs $u.AsOfAt
            $e.stale = Test-ChatqUsageStale $u.AsOfAt $Now
            $e.status = $(if ($u.AsOf) { "as of $($u.AsOf)" } else { '' })
            $e
        })
    # the windows open on a folder, a chat or none (Read-ChatOpenWindows), as
    # the overlay's snapshot says them in ui.windows
    $windows = @(try { Read-ChatOpenWindows } catch { @() })
    return [pscustomobject]@{ rows = $rows; recent = @($ctx.Recent); header = [pscustomobject]@{ usage = $usage }; ui = @{ windows = $windows }; CutInfo = $cutInfo }
}

function Add-ChatqBoardModes {
    <#
    The mode of each chat the board shows that the overlay has none for -
    a cut-off no window holds, a Recent one - as the list reads it
    (Get-ChatqPhoneChatMeta: the transcript's ends, cached by path and
    write time; a cut-off or closed chat's transcript seldom moves), put
    on its row as mode. An open chat's is the overlay's
    (Update-ChatOverlayText) and not read here: its transcript moves all
    the time. As many as the board shows: 10 cut off, 15 Recent.
    #>
    param($Snap)
    $root = Join-Path $script:ChatClaudeHome 'projects'
    $n = @{ cut = 0; recent = 0 }
    foreach ($r in @(@($Snap.rows) + @($Snap.recent))) {
        if (-not $r) { continue }
        $sid = [string](Get-ChatField $r 'sessionId')
        $kind = [string](Get-ChatField $r 'kind')
        $part = if ($kind -eq 'recent') { 'recent' } elseif ([string](Get-ChatField $r 'status') -eq 'cutoff') { 'cut' } else { '' }
        if (-not $sid -or -not $part) { continue }
        $n[$part]++
        if ($n[$part] -gt $(if ($part -eq 'cut') { 10 } else { 15 }) -or (Get-ChatField $r 'mode') -or $kind -eq 'session') { continue }
        try {
            $p = [string](Get-ChatField $r 'path')
            $cwd = [string](Get-ChatField $r 'cwd')
            if (-not $p -and $cwd) { $p = Join-Path (Join-Path $root (Get-ChatSlug $cwd)) "$sid.jsonl" }
            if (-not $p) { continue }
            $fi = [System.IO.FileInfo]::new($p)
            if (-not $fi.Exists) { continue }
            $m = (Get-ChatqPhoneChatMeta ([pscustomobject]@{ Path = $p; Mtime = $fi.LastWriteTimeUtc.Ticks; Provider = 'claude' })).Mode
            if ($m) { Set-ChatqProp $r 'mode' ([string]$m) }
        }
        catch {}
    }
}

function Get-ChatqPhoneBoard {
    <#
    The board as it is now: from data/overlay.json while the overlay keeps
    it fresh (written within 2 minutes), else from a scan, which the page
    says ("from" scan: the overlay is not running - some rows may be
    missing). The queue always from the jobs themselves. -Kept: a scan
    made before (Get-ChatqPhoneBoardAnswer keeps one 40 s), taken in place
    of a new one - its chats' rows, with the queue and each row's jobs read
    now. Returns ConvertTo-ChatqPhoneBoard's @{ Body; Items }, plus Scan:
    the scan it was built from, $null for the overlay's snapshot.
    #>
    param([datetime]$Now = (Get-Date), [switch]$Scan, $Kept)
    $snap = $null
    $from = 'scan'
    $cutInfo = @{}
    $scanned = $null
    if (-not $Scan) {
        $snap = Read-ChatqFreshOverlay $Now
        if ($snap) { $from = 'overlay' }
    }
    if (-not $snap) {
        $scanned = if ($Kept) { $Kept } else { Get-ChatqBoardScan $Now }
        $snap = $scanned
        $cutInfo = $snap.CutInfo
    }
    # a chat just archived or deleted is off the board at once: the overlay
    # lists it until its next pass, under Recent up to a minute more, and its
    # tab a few seconds while it closes
    $gone = Get-ChatqJustGone $Now
    if ($gone.Count) {
        foreach ($part in 'rows', 'recent') {
            $snap.$part = @($snap.$part | Where-Object { $_ -and -not $gone.ContainsKey([string](Get-ChatField $_ 'sessionId')) })
        }
    }
    # the mode of a cut-off no window holds, and of a Recent chat, for the
    # chat view's chip
    try { Add-ChatqBoardModes $snap } catch {}
    $jobs = @(Get-ChatqJobs)
    $blocks = try { Get-ChatqBlocks } catch { @{} }
    $eta = Get-ChatqEta $jobs $blocks
    $default = Join-Path $HOME '.claude'
    $homeDir = if ([string]::Equals(([string]$script:ChatClaudeHome).TrimEnd('\', '/'), $default.TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)) { $null } else { $script:ChatClaudeHome }
    $folders = @()
    try {
        $cs = Read-ChatqJson $script:ChatConsoleStatePath
        if ($cs -and $cs.PSObject.Properties['folders']) { $folders = @($cs.folders | Where-Object { $_ -and (Test-ChatOverlayFolder ([string]$_)) } | ForEach-Object { [string]$_ }) }
    }
    catch {}
    # a waiting chat's question, from its own transcript - found from its
    # folder and id, as a handle's is (src/ask.ps1)
    # - and one the hook holds a question for, whatever the registry says of
    # it while the hook runs
    $asks = @{}
    $askCfg = Get-ChatqConfig
    $askRc = Get-ChatqReplyConfig $askCfg
    # data/ask tidied now and then - a watcher listening all the time lives
    # for days - and read once for the whole board
    if (-not $script:ChatqAskTidiedAt -or ((Get-Date) - $script:ChatqAskTidiedAt).TotalSeconds -ge 60) {
        $script:ChatqAskTidiedAt = Get-Date
        try { Remove-ChatqAskLeftovers } catch {}
    }
    $askReqs = @(try { Get-ChatqAskRequests } catch { @() })
    $held = @{}
    foreach ($q in $askReqs) { if ([string]$q.state -eq 'open' -and (ConvertTo-ChatqDate $q.until) -gt (Get-Date)) { $held[[string]$q.session] = $true } }
    foreach ($r in @($snap.rows)) {
        if (-not $r -or [string](Get-ChatField $r 'kind') -ne 'session') { continue }
        $sid = [string](Get-ChatField $r 'sessionId')
        $chat = [string](Get-ChatField $r 'chat')
        if (-not $sid -or $asks.ContainsKey($sid) -or -not ($chat -eq 'waiting' -or ($chat -eq 'busy' -and $held[$sid]))) { continue }
        try {
            $v = Get-ChatqAskView $sid (Get-ChatqAskTranscript $sid ([string](Get-ChatField $r 'cwd')) $homeDir) $askRc $askCfg $askReqs
            if ($v) { $asks[$sid] = $v }
        }
        catch {}
    }
    $cap = if ($askRc.MaxMode) { [string]$askRc.MaxMode } else { $script:ChatqKeepMode }
    $b = ConvertTo-ChatqPhoneBoard -Snap $snap -Jobs $jobs -Eta $eta -From $from -Now $Now -HomeDir $homeDir -CutInfo $cutInfo -Folders $folders -Asks $asks -Cap $cap
    # a folder gone since is not offered; one on another machine is not
    # asked (Test-ChatOverlayFolder), a share asleep would hold the watcher
    $gone = @{}
    foreach ($it in @($b.Items)) { if ($it.Pick.kind -eq 'folder' -and -not (Test-ChatOverlayFolder ([string]$it.Pick.cwd))) { $gone[$it.Key] = $true } }
    $items = @($b.Items)
    if ($gone.Count) {
        $b.Body['folders'] = @(@($b.Body['folders']) | Where-Object { -not $gone[[string]$_.h] })
        $items = @($items | Where-Object { -not $gone[$_.Key] })
    }
    return [pscustomobject]@{ Body = $b.Body; Items = $items; Scan = $scanned }
}

function Get-ChatqPhoneLook {
    # The Panel view's theme, so the phone's page can look like it: t the
    # overlay's theme word; under vscode, what extension/theme.js last wrote of
    # VS Code's theme - k light or dark, h for high contrast, c the colours,
    # read as native/overlay/src/vstheme.rs `build` reads them. Only hex
    # colours go: the page puts them in its style. A theme file it cannot use
    # leaves t alone. $null: no look could be made, and the board goes without.
    try {
        $look = [ordered]@{ t = [string](Get-ChatOverlayConfig).theme }
        if ($look.t -cne 'vscode') { return $look }
        try {
            $f = [System.IO.FileInfo]::new((Join-Path $script:ChatqData 'vscode-theme.json'))
            # the size first: this runs on every board, and theme.js writes under 1 KB
            if (-not $f.Exists -or $f.Length -gt 64KB) { return $look }
            $text = [System.IO.File]::ReadAllText($f.FullName)
            # pwsh unrolls a one-element array into the object in it
            if (-not $text.TrimStart().StartsWith('{')) { return $look }
            $j = $text | ConvertFrom-Json -ErrorAction Stop
            $kind = [string](Get-ChatField $j 'kind')
            $look['k'] = $(if ($kind -clike '*light') { 'light' } else { 'dark' })
            if ($kind -clike 'hc*') { $look['h'] = $true }
            $colors = Get-ChatField $j 'colors'
            $c = [ordered]@{}
            foreach ($n in 'background', 'foreground', 'surface', 'border', 'accent', 'contrastBorder', 'input') {
                $v = Get-ChatField $colors $n
                # \z, not $: .NET's $ lets a last newline by
                if ($v -is [string] -and $v -match '^#([0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})\z') { $c[$n] = $v }
            }
            # no ground or no text is no theme to draw: the page's own of k
            if ($c.Contains('background') -and $c.Contains('foreground')) { $look['c'] = $c }
        }
        catch {}
        return $look
    }
    catch { return $null }
}

function Complete-ChatqDownHeader {
    # what every board and list says about the PC: its name, the phone's
    # mode cap, a new chat's mode, whether it listens all the time or until
    # when, and how many messages today's budget has left - and, only when
    # reply.tunnel is set, the VS Code Remote Tunnel's address for the page's
    # Open in VS Code link. It goes here alone, sealed: a push's text is
    # readable to Join and ntfy. And the Panel view's theme (look), for the
    # page to match.
    param($Body, $Rc, [string]$Cid)
    $st = try { Get-ChatqReplyState } catch { $null }
    $h = [string][Environment]::MachineName
    if ($h.Length -gt 30) { $h = $h.Substring(0, 30) }
    $Body['ref'] = $Cid
    $Body['ts'] = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $Body['host'] = $h
    # no cap given is keep, as Get-ChatqReplyConfig reads an unset one
    $cap = if ($Rc.MaxMode) { [string]$Rc.MaxMode } else { $script:ChatqKeepMode }
    $Body['cap'] = $cap
    $Body['newMode'] = [string](Limit-ChatqPhoneMode $Rc.NewMode $cap).Mode
    $Body['listen'] = $(if ($Rc.Listen -eq 'always' -and $st -and $st.standing) { 'always' } else { 'alerts' })
    $u = if ($st) { ConvertTo-ChatqDate $st.openUntil } else { $null }
    $Body['until'] = $(if ($u -and $u -gt (Get-Date)) { $u.ToUniversalTime().ToString('o') } else { $null })
    $Body['compose'] = [bool]$Rc.Compose
    $Body['left'] = [int](Get-ChatqDownLeft $Rc $st)
    # the address whole: docs/reply.html holds none of its own (tunnelUrl
    # there checks this one). Taken off a board kept from before
    # (Get-ChatqPhoneBoardAnswer's 10 s) once -Tunnel off is saved.
    if ($Rc.Tunnel) { $Body['tunnel'] = "https://vscode.dev/tunnel/$($Rc.Tunnel)" } else { $Body.Remove('tunnel') }
    # made afresh each time: a board kept from before may have another theme
    $look = Get-ChatqPhoneLook
    if ($look) { $Body['look'] = $look } else { $Body.Remove('look') }
}

function Get-ChatqPhoneBoardAnswer {
    <#
    The board for one request: built, its handles minted into replies.json
    (Register-ChatqPicks, a lock block of its own, outside the one that
    recorded the request), and its header filled in. One asked again within
    10 s is the last one sent again, handles and all, not built anew - the
    page refreshes every 30 s, and a double tap should cost nothing. A scan
    (no overlay running) is kept 40 s beside it and built on again: the
    scan reads every live chat and the registry, inside a run's tick too,
    and the page's refresh would otherwise never find one kept - but the
    queue, and the jobs on each chat's row, are read afresh every time, so
    a job that starts or ends shows at the next ask. An act that changes
    the queue drops both (Invoke-ChatqCompose). Returns @{ Body; Error }.
    #>
    param($Rc, [string]$Cid)
    $now = Get-Date
    $c = $script:ChatqBoardCache
    if ($c -and $c.Body -and [Math]::Abs(($now - $c.At).TotalSeconds) -lt 10) {
        Complete-ChatqDownHeader $c.Body $Rc $Cid
        return [pscustomobject]@{ Body = $c.Body; Error = $null; Cached = $true }
    }
    $kept = if ($c -and $c.Scan -and $c.ScanAt -and [Math]::Abs(($now - $c.ScanAt).TotalSeconds) -lt 40) { $c.Scan } else { $null }
    try {
        $b = Get-ChatqPhoneBoard $now -Kept $kept
        $map = Register-ChatqPicks $Rc $b.Items
        Set-ChatqBoardHandles $b.Body $map
    }
    catch {
        Write-ChatqReplyLog "board not built: $($_.Exception.Message)"
        return [pscustomobject]@{ Body = $null; Error = 'the PC could not build its board'; Cached = $false }
    }
    Complete-ChatqDownHeader $b.Body $Rc $Cid
    $scan = Get-ChatField $b 'Scan'
    $scanAt = if (-not $scan) { $null } elseif ($kept) { $c.ScanAt } else { $now }
    $script:ChatqBoardCache = @{ At = $now; Body = $b.Body; Scan = $scan; ScanAt = $scanAt }
    return [pscustomobject]@{ Body = $b.Body; Error = $null; Cached = $false }
}

#endregion

#region the list (the chats and folders, not as the overlay has them)

# Deferred: DEFERRED.md "Codex chats on the phone board"
function Get-ChatqPhoneChatMeta {
    # A chat's folder and mode for the list, from a bounded read: the
    # transcript's first and last 256 KB, never the 64 MB walk the queue's
    # own mode lookup makes. Cached by path and write time.
    param($Row)
    $key = "$($Row.Path)|$($Row.Mtime)"
    $hit = $script:ChatqPhoneMetaCache[$key]
    if ($hit) { return $hit }
    $cwd = $null
    $mode = $null
    try {
        if ($Row.Provider -eq 'codex') {
            $m = Get-ChatqCodexMeta $Row.Path
            $cwd = $m.Cwd
            # as a job for it would run: a word codex does not take is workspace-write
            $mode = (ConvertTo-ChatqCodexSandbox ([string]$m.Sandbox)).Sandbox
        }
        elseif ($Row.Provider -in 'antigravity', 'copilotcli') {
            # its folder is in agy's summaries, or Copilot's workspace.yaml, not
            # its transcript; a job for it runs as its CLI starts one
            # (Get-ChatqJobInfo)
            $i = Get-ChatqJobInfo $Row
            $cwd = $i.Cwd
            $mode = $i.Mode
        }
        else {
            $c = Read-ChatChunk $Row.Path 262144
            if ($c) {
                $text = $c.Head + "`n" + $c.Tail
                $cwd = Get-ChatCwds $text | Select-Object -Last 1
                $mode = Get-ChatLastMode $(if ($c.Tail) { $c.Tail } else { $c.Head })
            }
        }
    }
    catch {}
    $r = [pscustomobject]@{ Cwd = $cwd; Mode = $mode }
    if ($script:ChatqPhoneMetaCache.Count -gt 500) { $script:ChatqPhoneMetaCache = @{} }
    $script:ChatqPhoneMetaCache[$key] = $r
    return $r
}

function Get-ChatqPhoneList {
    <#
    Chats and folders for the phone's list: the index's 30 newest Claude,
    Codex and Antigravity chats (synced first, but not with -Quick, inside a run: a Claude
    row whose file is gone is found again by its id), plus every
    chat open in VS Code or a terminal not among them; each with its folder,
    the mode a job for it would run in once capped, whether it is open and
    how, and its jobs. Folders chatq already knows, 15 at most. Returns
    @{ Body; Items } as the board does.
    #>
    param($Rc, [switch]$Quick)
    if (-not $Quick) { try { $null = Sync-ChatIndex -Provider claude, codex, antigravity, copilotcli } catch {} }
    $cap = if ($Rc.MaxMode) { $Rc.MaxMode } else { $script:ChatqKeepMode }
    $all = @(Get-ChatIndex | Where-Object { $_.Id -and -not ($_.Hidden -eq $true -or [string]$_.Hidden -eq 'True') -and $_.Provider -in 'claude', 'codex', 'antigravity', 'copilotcli' })
    # newest by when each was last at work (the index's When), not by its
    # file's write time: opening a chat writes to it with nothing said
    $whenOf = { param($r) $w = ConvertTo-ChatqDate (Get-ChatField $r 'When'); if ($w) { $w } else { [datetime]::new([int64]$r.Mtime, [System.DateTimeKind]::Utc).ToLocalTime() } }
    $rows = @($all | Sort-Object { & $whenOf $_ } -Descending | Select-Object -First 30)
    # a Claude chat's transcript moves when its project folder is renamed,
    # and the index keeps the old path until it is synced, which -Quick does
    # not do: only a row whose file is gone is looked for again, so the list
    # has its folder and mode and the pick its path (Get-ChatqRowById)
    $rows = @(foreach ($r in $rows) {
            if ($r.Provider -ne 'claude' -or ($r.Path -and (Test-Path -LiteralPath $r.Path))) { $r; continue }
            $n = try { Get-ChatqRowById -Id ([string]$r.Id) -Provider claude } catch { $null }
            if ($n) { $n } else { $r }
        })
    $live =@(try { Get-ChatqLiveSessions $script:ChatClaudeHome -RegistryOnly | Where-Object { -not $_.Kind -or $_.Kind -eq 'interactive' } } catch { @() })
    $state = @{}
    $term = @{}
    foreach ($e in $live) {
        if (-not $e.SessionId) { continue }
        $state[[string]$e.SessionId] = if ($e.Status -in 'waiting', 'busy') { [string]$e.Status } else { 'idle' }
        $ep = [string](Get-ChatField $e 'Entrypoint')
        if ($ep -and $ep -ne 'claude-vscode') { $term[[string]$e.SessionId] = $true }
    }
    $ids = @{}
    foreach ($r in $rows) { $ids[[string]$r.Id] = $true }
    foreach ($sid in @($state.Keys)) {
        if ($ids[$sid]) { continue }
        $r = try { Get-ChatqRowById -Id $sid -Provider claude } catch { $null }
        if ($r) { $rows += $r; $ids[$sid] = $true }
    }
    $jobs = @(Get-ChatqJobs)
    $default = Join-Path $HOME '.claude'
    $homeDir = if ([string]::Equals(([string]$script:ChatClaudeHome).TrimEnd('\', '/'), $default.TrimEnd('\', '/'), [StringComparison]::OrdinalIgnoreCase)) { $null } else { $script:ChatClaudeHome }
    $items = [System.Collections.Generic.List[object]]::new()
    $chats = [System.Collections.Generic.List[object]]::new()
    $cwds = [System.Collections.Generic.List[string]]::new()
    foreach ($r in $rows) {
        $sid = [string]$r.Id
        $meta = Get-ChatqPhoneChatMeta $r
        if ($meta.Cwd) { $cwds.Add([string]$meta.Cwd) }
        $m = $cap
        $mc = $false
        if ($r.Provider -eq 'codex') { $m = if ($meta.Mode -and -not (Test-ChatqPhoneSandbox $meta.Mode $cap)) { $mc = $true; 'workspace-write' } elseif ($meta.Mode) { $meta.Mode } else { 'workspace-write' } }
        elseif ($meta.Mode) { $lim = Limit-ChatqPhoneMode $meta.Mode $cap $r.Provider; $m = $lim.Mode; $mc = [bool]$lim.Capped }
        $k = "chat|$sid"
        $pick = @{ kind = 'chat'; sessionId = $sid; provider = [string]$r.Provider; path = [string]$r.Path; cwd = [string]$meta.Cwd; title = [string]$r.Title }
        if ($r.Provider -eq 'claude') { $pick['home'] = $homeDir }
        $items.Add(@{ Key = $k; Pick = $pick })
        $mine = @($jobs | Where-Object { $_.sessionId -eq $sid })
        $ni = @($mine | Where-Object { $_.state -eq 'needs-input' })[0]
        $when = try { (& $whenOf $r).ToUniversalTime().ToString('o') } catch { $null }
        $chats.Add([ordered]@{
                h = $k; id = $sid.Substring(0, [Math]::Min(8, $sid.Length)); p = [string]$r.Provider; t = (Format-ChatTitle ([string]$r.Title) 60)
                f = $(if ($meta.Cwd) { Split-Path ([string]$meta.Cwd).TrimEnd('\', '/') -Leaf } else { '' }); w = $(if ($meta.Cwd) { Split-Path ([string]$meta.Cwd).TrimEnd('\', '/') -Parent } else { '' })
                m = $m; mc = $mc; known = [bool]$meta.Mode; a = $when; live = $(if ($state.ContainsKey($sid)) { $state[$sid] } else { '' })
                q = @($mine | Where-Object { $_.state -eq 'queued' }).Count; ni = $(if ($ni) { [int]$ni.seq } else { 0 })
                acts = @(if ($r.Provider -eq 'claude') {
                        Get-ChatqPhoneChatActs -SessionId $sid -Cwd ([string]$meta.Cwd) -Status ([string]$state[$sid]) -Where $(if ($term[$sid]) { 'terminal' } else { '' }) -Held ([bool]@($mine | Where-Object { Test-ChatqJobHolds $_ }).Count)
                    })
            })
    }
    try {
        $cs = Read-ChatqJson $script:ChatConsoleStatePath
        if ($cs -and $cs.PSObject.Properties['folders']) { foreach ($f in @($cs.folders)) { if ($f) { $cwds.Add([string]$f) } } }
    }
    catch {}
    foreach ($j in $jobs) { if ($j.cwd) { $cwds.Add([string]$j.cwd) } }
    $folders = [System.Collections.Generic.List[object]]::new()
    $seenF = @{}
    foreach ($c in $cwds) {
        $c = $c.TrimEnd('\', '/')
        if (-not $c -or $folders.Count -ge 15) { continue }
        $fk = Get-ChatqFolderKey $c
        # a folder from a transcript can be a share, asleep: not asked
        if ($seenF[$fk] -or -not (Test-ChatOverlayFolder $c)) { continue }
        $seenF[$fk] = $true
        $leaf = Split-Path $c -Leaf
        $items.Add(@{ Key = "folder|$fk"; Pick = @{ kind = 'folder'; cwd = $c; title = $leaf } })
        $folders.Add([ordered]@{ h = "folder|$fk"; n = $leaf; w = (Split-Path $c -Parent) })
    }
    $total = $all.Count
    $body = [ordered]@{
        v = 3; kind = 'list'; ref = ''; ts = 0; host = ''; cap = ''; newMode = ''; listen = ''; until = $null; compose = $true; left = 0
        chats = @($chats.ToArray()); folders = @($folders.ToArray()); more = [Math]::Max(0, $total - $chats.Count)
    }
    return [pscustomobject]@{ Body = $body; Items = $items.ToArray() }
}

function Get-ChatqPhoneListAnswer {
    # the list for one request, its handles minted, its header filled in
    param($Rc, [string]$Cid, [switch]$Quick)
    try {
        $b = Get-ChatqPhoneList $Rc -Quick:$Quick
        $map = Register-ChatqPicks $Rc $b.Items
        Set-ChatqBoardHandles $b.Body $map
    }
    catch {
        Write-ChatqReplyLog "list not built: $($_.Exception.Message)"
        return [pscustomobject]@{ Body = $null; Error = 'the PC could not list its chats' }
    }
    Complete-ChatqDownHeader $b.Body $Rc $Cid
    return [pscustomobject]@{ Body = $b.Body; Error = $null }
}

#endregion

#region the setup window's part (the native window's save op: Get-ChatqPhoneSetupChangeSet)

function Add-ChatqBoardChangeSet {
    # What a save hands Set-ChatqNotifyConfig for the three boxes of the
    # setup window's Replies, the tunnel's name and the relay: only what differs
    # from the file. $F the boxes now, $W what the file had (full, compose,
    # listen - always or not - tunnel and relay), added to $C
    param($F, $W, [hashtable]$C)
    if ([bool]$F.full -ne [bool]$W.full) { $C.FullText = [bool]$F.full }
    if ([bool]$F.compose -ne [bool]$W.compose) { $C.Compose = [bool]$F.compose }
    if ([bool]$F.listen -ne [bool]$W.listen) { $C.Listen = $(if ($F.listen) { 'always' } else { 'alerts' }) }
    # emptied is off; a name that is not one is refused at Save, with the rest
    $tn = ([string]$F.tunnel).Trim()
    if ($tn -cne [string]$W.tunnel) { $C.Tunnel = $(if ($tn) { $tn } else { 'off' }) }
    # the same, for the relay; one that is not an https address is refused at Save
    $rl = ([string]$F.relay).Trim().TrimEnd('/')
    if ($rl -cne [string]$W.relay) { $C.Relay = $(if ($rl) { $rl } else { 'off' }) }
}

#endregion

#endregion
