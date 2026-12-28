# Cyberdeck Mk.5, src/alerts.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region config and alerts -----------------------------------------------------

function Get-ChatqConfig {
    $c = Read-ChatqJson $script:ChatqConfigPath
    if (-not $c) { $c = [pscustomobject]@{} }
    return $c
}

<#
One lock, data/config.lock, around every read-change-save of config.json,
as Use-ChatqReplyState holds data/replies.lock: chatnotify, the setup
window, a pairing confirmed from the phone, the overlay's settings, the
ask and auto-continue switches each read the file, change their part and
save the whole. Two of them at once - a pairing confirmed while the setup
window saved - and the one saving last put back what the other had just
changed: the key a phone was paired with, gone. Taken, the file is read
again under it, so each writes over what the other saved, not what it read
before. No caller takes it inside itself today - Set-ChatqNotifyConfig
lets go before Set-ChatqAskChanges takes it - but one that did would not
wait 3 s on its own handle and fail: taken again it only counts, and lets
go with the outer one. Up to 3 s of tries, each wait a random length; then it throws. Never
held across anything that sends or waits on the network.
#>
$script:ChatqConfigLockDepth = 0
$script:ChatqConfigLockHandle = $null

function Lock-ChatqConfig {
    if ($script:ChatqConfigLockDepth -gt 0 -and $script:ChatqConfigLockHandle) { $script:ChatqConfigLockDepth++; return }
    $h = Open-ChatqLock $script:ChatqConfigLockPath
    if (-not $h) { throw 'data/config.lock is held by another process' }
    $script:ChatqConfigLockHandle = $h
    $script:ChatqConfigLockDepth = 1
}

function Unlock-ChatqConfig {
    if ($script:ChatqConfigLockDepth -le 0) { return }
    $script:ChatqConfigLockDepth--
    if ($script:ChatqConfigLockDepth -gt 0) { return }
    if ($script:ChatqConfigLockHandle) { $script:ChatqConfigLockHandle.Dispose() }
    $script:ChatqConfigLockHandle = $null
}

function Save-ChatqConfig {
    # config.json saved whole; off Windows it holds the keys unprotected, so
    # the owner's alone, as every save of it keeps it. The caller holds
    # Lock-ChatqConfig and read what it changes under it.
    param($Cfg)
    Save-ChatqJson $script:ChatqConfigPath $Cfg
    if (-not $script:ChatqIsWindows) { try { & chmod 600 $script:ChatqConfigPath } catch {} }
}

function Set-ChatqProp {
    # ConvertFrom-Json objects only take assignment to properties they have
    param($Object, [string]$Name, $Value)
    if ($Object.PSObject.Properties[$Name]) { $Object.$Name = $Value }
    else { $Object | Add-Member -NotePropertyName $Name -NotePropertyValue $Value -Force }
}

function Protect-ChatqSecret {
    # DPAPI on Windows: only this user on this machine can read it back, which
    # is exactly who the watcher runs as. Elsewhere there is no DPAPI, so it is
    # stored as given and the file is made owner-only.
    param([string]$Plain)
    if ($script:ChatqIsWindows) {
        $ss = ConvertTo-SecureString $Plain -AsPlainText -Force
        return @{ value = (ConvertFrom-SecureString $ss); protected = $true }
    }
    return @{ value = $Plain; protected = $false }
}

function Unprotect-ChatqSecret {
    param($Secret)
    if (-not $Secret -or -not $Secret.value) { return $null }
    if (-not $Secret.protected) { return [string]$Secret.value }
    try {
        $ss = ConvertTo-SecureString ([string]$Secret.value)
        $b = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($ss)
        try { return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($b) }
        finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($b) }
    }
    catch { return $null }
}

function Get-ChatqJoinUrl {
    # Join's push API is one GET. Hangul is nine bytes per syllable once
    # escaped, so the text is trimmed until the whole URL fits. -Url is the
    # reply link a tap opens; -NotificationId makes a later alert replace
    # this one on the phone. When even 20 characters of text do not fit, the
    # icon goes, then the chat's title inside the reply link (its c=).
    # -Say and -Language: a line the phone reads aloud (Get-ChatqJoinSay),
    # after the text in the query; dropped whole once the text is down to 20
    # characters, before the icon - spoken words matter less than a
    # notification that can be read.
    param([string]$Key, [string]$Device, [string]$Title, [string]$Text, [int]$Priority,
        [string]$Url, [string]$NotificationId, [string]$Icon, [switch]$DismissOnTouch,
        [string]$Say, [string]$Language)
    $base = 'https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?'
    # -Device is one target or a comma list of them (up to 5, held to that
    # by Set-ChatqNotifyConfig): ids and groups go as deviceId - deviceIds
    # for more than one - and names as deviceNames, both comma lists to Join
    $parts = @(([string]$Device -split ',') | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    $ids = @($parts | Where-Object { $_ -match '^[0-9a-fA-F]{32}$' -or $_ -match '^group\.' })
    $names = @($parts | Where-Object { $_ -notin $ids })
    $to = [ordered]@{}
    if ($ids.Count -eq 1) { $to['deviceId'] = $ids[0] } elseif ($ids.Count) { $to['deviceIds'] = $ids -join ',' }
    if ($names.Count) { $to['deviceNames'] = $names -join ',' }
    $t = [string]$Text
    $link = $Url
    $spoken = [string]$Say
    while ($true) {
        $q = [ordered]@{ apikey = $Key }
        foreach ($k in $to.Keys) { $q[$k] = $to[$k] }
        $q['title'] = $Title; $q['text'] = $t; $q['priority'] = $Priority; $q['group'] = 'chatq'
        $at = @($q.Keys).IndexOf('text') + 1
        if ($spoken) { $q.Insert($at, 'say', $spoken); if ($Language) { $q.Insert($at + 1, 'language', $Language) } }
        if ($link) { $q['url'] = $link }
        if ($Icon) { $q['icon'] = $Icon }
        if ($NotificationId) { $q['notificationId'] = $NotificationId }
        if ($DismissOnTouch) { $q['dismissOnTouch'] = 'true' }
        $url = $base + (($q.GetEnumerator() | ForEach-Object { $_.Key + '=' + (ConvertTo-ChatqUriPart ([string]$_.Value)) }) -join '&')
        if ($url.Length -le 1900) { return $url }
        if ($t.Length -gt 20) {
            # never between the two halves of an emoji
            $cut = [int]($t.Length * 0.85)
            if ([char]::IsHighSurrogate($t[$cut - 1])) { $cut-- }
            $t = $t.Substring(0, $cut).TrimEnd() + $script:ChatqEllipsis
            continue
        }
        if ($spoken) { $spoken = ''; continue }
        if ($Icon) { $Icon = ''; continue }
        if ($link -and $link -match '[#&]c=[^&]') { $link = $link -replace '([#&]c=)[^&]*', '$1'; continue }
        return $url
    }
}

# each event's mark, ahead of its alert's title: what happened, at a glance
$script:ChatqAlertMark = @{
    'done' = 0x2705; 'needs input' = 0x2753; 'failed' = 0x274C; 'started' = 0x25B6; 'limited' = 0x23F8
    'overloaded' = 0x26A0; 'waiting' = 0x23F3; 'permission' = 0x1F510; 'usage' = 0x1F4CA
    'reply' = 0x1F4AC; 'test' = 0x1F514; 'pair' = 0x1F517; 'summary' = 0x1F319
    # a VS Code task that finished (Get-ChatqAlertLook picks it by the job's
    # task flag); a failed one keeps failed's: a failure looks the same everywhere
    'task' = 0x1F3C1
}

function Get-ChatqAlertLook {
    <#
    An alert's title and words as the toast, the phone and your command get
    them, @{ Title; Body; ToastBody }. A text that leads with its chat's
    name, as most do, gives the name to the title, after the event's mark,
    and leads with the event instead: "<check> Release notes" over "done
    <dot> 4m <dot> 2 turns". Any other is "<mark> Mk.5 <dot> <event>"
    over the text as it is - a usage alert, or a reply that names no chat on
    purpose (a new chat's sealed title, src/phone-board.ps1): the name goes
    only where the text already put it. alerts.log keeps the text as it came.
    A VS Code task's alert (the job's task flag, src/phone-extras.ps1) is
    titled with the task's name and its own mark, a finish flag for done and
    the cross for failed: "<flag> Try" over "finished, 2m 14s <dot> folder" -
    the words say what happened, so no event word leads them.
    #>
    param([string]$Event, [string]$Text, $Job, [string]$ToastText)
    $task = [bool](Get-ChatField $Job 'task')
    $mark = ''
    $markKey = if ($task -and $Event -eq 'done') { 'task' } else { $Event }
    if ($script:ChatqAlertMark.ContainsKey($markKey)) {
        $cp = $script:ChatqAlertMark[$markKey]
        $mark = [char]::ConvertFromUtf32($cp)
        # text-style by default, these three: VS16 asks for the emoji
        if ($cp -in 0x25B6, 0x23F8, 0x26A0) { $mark += [char]0xFE0F }
        $mark += ' '
    }
    $raw = [string](Get-ChatField $Job 'title')
    $name = Limit-ChatqText (($raw -replace '\s+', ' ').Trim()) 60 -Ellipsis
    $lead = "$raw $($script:ChatqDot) "
    if (-not $name -or -not $Text.StartsWith($lead, [StringComparison]::Ordinal)) {
        return [pscustomobject]@{ Title = "${mark}Mk.5 $($script:ChatqDot) $Event"; Body = $Text; ToastBody = $ToastText }
    }
    $body = {
        param([string]$s)
        if ($s.StartsWith($lead, [StringComparison]::Ordinal)) { $s = $s.Substring($lead.Length) }
        if ($task) { return $s }
        if ($s) { "$Event $($script:ChatqDot) $s" } else { $Event }
    }
    return [pscustomobject]@{ Title = "$mark$name"; Body = (& $body $Text); ToastBody = $(if ($ToastText) { & $body $ToastText } else { $ToastText }) }
}

function Format-ChatqWorktreeSay {
    # A job that ran in a worktree of its own (chatq -New -Worktree) says
    # where its work is at its end: " - branch chatq/12-x" on the done, failed
    # and needs-input alerts, once the worktree is made; nothing before, and
    # for any other event. Here, not in src/queue.ps1, so the parts that
    # send alerts all have it. Pure.
    param([string]$Event, $Job)
    if ($Event -notin 'done', 'failed', 'needs input') { return '' }
    $b = [string](Get-ChatField (Get-ChatField $Job 'worktree') 'branch')
    if (-not $b) { return '' }
    return " $($script:ChatqDot) branch $b"
}

# the most an ntfy publish may be: its JSON body is read up to twice the
# server's message limit (4096 by default); also where the tests move it
$script:ChatqNtfyMaxBytes = 8000

function Test-ChatqPhoneButtons {
    # Buttons on ntfy's notification (chatnotify -Buttons): on unless config.json
    # phoneButtons is false.
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    return -not ($Cfg.PSObject.Properties['phoneButtons'] -and $Cfg.phoneButtons -eq $false)
}

function Get-ChatqAlertButtons {
    # The buttons ntfy's notification shows for an alert, as @{ Act; Label },
    # left to right. Each is an act the reply page itself offers for the same
    # link (buttonsFor in docs/reply.html; tests/fixtures/alert-buttons.json
    # holds both to it), and opens that page with do=<act>: the page only
    # marks that choice; picking it and tapping Send there is the answer. Pure.
    param([string]$Event, $Job, [string]$UsageKind, [switch]$Card)
    $e = ($Event -replace '[-_\s]+', ' ').Trim().ToLower()
    $b = { param($a, $l) [pscustomobject]@{ Act = $a; Label = $l } }
    if ($e -eq 'permission') { if ($Card) { return @((& $b 'permit' 'Allow once'), (& $b 'refuse' 'Deny')) }; return @() }
    # about no chat (the same rule as the link's x=1)
    if (-not ($Job -and $Job.sessionId)) { if ($e -eq 'usage' -and $UsageKind -eq 'soon') { return @(& $b 'wake' 'Send now') }; return @() }
    $state = [string](Get-ChatField $Job 'state')
    if ($state -eq 'live') { return @() }
    switch ($e) {
        'needs input' { $r = @(& $b 'retry' 'Continue'); if (([string]$Job.provider).Trim().ToLower() -eq 'claude') { $r += & $b 'allow' 'Allow edits' }; return @($r + (& $b 'skip' 'Skip')) }
        'failed' { return @((& $b 'retry' 'Retry'), (& $b 'skip' 'Skip')) }
        'limited' { if ($state -eq 'queued') { return @(& $b 'skip' "Don't continue") } }
    }
    return @()
}

function Write-ChatqAlertResult {
    # What became of an alert the watcher sent, onto outbox.log, where the
    # outbox's sender says it of its own: only in the watcher and what it
    # starts ($env:CHATQ_WATCHER). Called on every way out of Send-ChatqAlert
    # but "no phone channel set up".
    param([string]$Event, [string]$Title, [bool]$Sent)
    if ($env:CHATQ_WATCHER -ne '1') { return }
    $said = @($script:ChatqAlertReport)
    # a hold for quiet hours goes into a report that holds a line already
    # (Test-ChatqHoldAlert): with the toast off it said nothing
    $why = $script:ChatqLastAlertError
    if (-not $Sent -and $why -and -not @($said | Where-Object { $_ -like 'phone: *' -or $_ -eq $why }).Count) { $said += "phone: $why" }
    Write-ChatqOutboxLog ("$Event `"$Title`" $(if ($Sent) { 'sent' } else { 'not sent' }) - $($said -join ', ')" -replace '\s+', ' ')
}

function Send-ChatqAlert {
    <#
    Every alert goes to logs/alerts.log, then to whichever channels are set up:
      toast    the desktop, on by default - free, local, nothing leaves the PC
      command  your own PowerShell, with the alert in $env:CHATQ_* (chatnotify -Command);
               with commandLinks on (chatnotify -CommandLinks on) it is a phone
               channel too: it runs where Join and ntfy go, past the same
               gates, and gets the reply link as $env:CHATQ_LINK - an alert
               stopped short of the phone runs it all the same, with no link
      join     the phone, through Join (joaomgcd)
      ntfy     the phone, through ntfy
      push     the phone's browser, by Web Push, turned on from the reply
               page; chatqd encrypts and sends it (Send-ChatqPush)
    The phone channels stay quiet while you are at the PC - keyboard or
    mouse used in the last quietMinutes (5) - since the toast says it there.
    -Loud (chatnotify -Test) goes through regardless. The title is the
    chat's name after the event's mark and the words lead with the event,
    or it is "<mark> Mk.5 <dot> <event>" (Get-ChatqAlertLook), so a
    Tasker profile finds "needs input" and "failed" in one or the other. What the text carries
    (chat title, an excerpt of the reply) passes through the push service's
    servers.
    config phoneEvents holds some events back from the phone (not 'test',
    'reply' or 'pair'). With replies on and a phone paired (chatnotify
    -Pair) each phone alert carries a link to answer it from the phone - see
    src/phone.ps1 - and a window opens in which the watcher listens for the
    answer. -Job is the job the alert is about: the link says which chat to
    answer, and Join shows alerts about one chat as one notification.
      -Quick     each phone channel tried once, 8 s at most, and no command
                 unless it carries the link, then held to 8 s as well: for
                 a push sent from inside a run, which waits on it
      -NoReply   no link, nothing registered, no window: a refusal
      -PairLink  the link is this one, the pairing push's, and nothing is
                 registered; never through ntfy over http, which drops it
      -UsageKind a usage alert's kind (threshold, soon, reset), kept with it
                 in the registry: a soon one's link offers Send now
      -SeenAt    when what the alert says was so, if before now (the outbox
                 holds alerts a while): an answer to it is judged against
                 that moment, not the push's (Get-ChatqMovedOn)
    Quiet hours (src/phone-extras.ps1) come after presence: in the window,
    the phone's alert is held for the summary unless urgent or -Loud, and
    what goes then is never read aloud. Held alerts waiting once the window
    is over go first, as the summary, ahead of this one - but not ahead of a
    -Quick one: the summary is an ordinary alert, its command and its three
    tries each, and a run waits on a -Quick push. The watcher's loop, the
    outbox or the next ordinary alert sends it then.
      -Card, -Permit, -Tag, -ToastText  a permission request (src/permit.ps1):
                 its card, sealed for the phone under the alert's id as it
                 goes into the link; what an answer must match, in the
                 registry; Join's notification id; the toast's words. The
                 alert's id is kept in $script:ChatqLastAlertAid
    A permission request goes -Loud: past presence and past quiet hours,
    since a run waits on it and a held one could only expire unanswered;
    -Quick keeps it from being read aloud.
    #>
    param([string]$Event, [string]$Text, [int]$Priority = 0, [switch]$Loud, $Job,
        [switch]$Quick, [switch]$NoReply, [string]$PairLink,
        [string]$UsageKind, [string]$Card, $Permit, [string]$Tag, [string]$ToastText, $SeenAt)
    $Text += Format-ChatqWorktreeSay $Event $Job
    if (-not $Quick -and -not $script:ChatqSendingSummary -and (Test-ChatqHeldWaiting)) { $null = Send-ChatqHeldSummary }
    $look = Get-ChatqAlertLook $Event $Text $Job $ToastText
    $title = $look.Title
    $script:ChatqAlertReport = [System.Collections.Generic.List[string]]::new()
    $script:ChatqLastAlertAid = $null
    $script:ChatqLastPairVia = @()
    try {
        New-ChatqDir $script:ChatqLogDir
        $line = "{0}`t{1}`t{2}" -f (Get-Date).ToString('o'), $Event, ($Text -replace '\s+', ' ')
        $alertLog = Join-Path $script:ChatqLogDir 'alerts.log'
        # rolled to alerts.log.1 past 1 MB, as Add-ChatqLogLine rolls the rest
        if ((Test-Path -LiteralPath $alertLog) -and (Get-Item -LiteralPath $alertLog).Length -gt 1MB) { Move-Item -LiteralPath $alertLog -Destination "$alertLog.1" -Force }
        [System.IO.File]::AppendAllText($alertLog, $line + "`n", (New-Object System.Text.UTF8Encoding $false))
    }
    catch {}
    $cfg = Get-ChatqConfig
    $present = Test-ChatqUserPresent $cfg
    $toastOn = -not ($cfg.PSObject.Properties['toast'] -and $cfg.toast -eq $false)
    if ($toastOn -and (Test-ChatqCharacterView)) { $toastOn = $false; $script:ChatqAlertReport.Add('toast: character view') }
    if ($toastOn) {
        try { Show-ChatqToast $title $(if ($ToastText) { $look.ToastBody } else { $look.Body }); $script:ChatqAlertReport.Add('toast: shown') }
        catch { $script:ChatqAlertReport.Add("toast: $($_.Exception.Message)") }
    }
    # your command runs on every alert, as it always has; one that carries
    # the reply link waits for the link, and runs below with the phones -
    # or, when the alert stops short of the phone, on the way out, linkless
    $cmdLinks = Test-ChatqCommandLinks $cfg
    $runCmd = {
        $e = Invoke-ChatqAlertCommand $cfg $Event $title $look.Body $Priority $present
        if ($e) { $script:ChatqAlertReport.Add($e) }
        elseif ($cfg.PSObject.Properties['command'] -and $cfg.command) { $script:ChatqAlertReport.Add('command: ran') }
    }
    if (-not $Quick -and -not $cmdLinks) { & $runCmd }
    $short = { if ($cmdLinks -and -not $Quick) { & $runCmd } }

    $phones = @()
    if ($cfg.PSObject.Properties['join'] -and $cfg.join) { $phones += 'join' }
    if ($cfg.PSObject.Properties['ntfy'] -and $cfg.ntfy) { $phones += 'ntfy' }
    # never the pairing push: pairing drops the subscriptions
    if (-not $PairLink -and (Test-ChatqPushReady $cfg)) { $phones += 'push' }
    if ($cmdLinks) { $phones += 'command' }
    if (-not $phones) { $script:ChatqLastAlertError = 'no phone channel set up'; return $false }
    if (-not (Test-ChatqPhoneEvent $cfg $Event)) {
        $script:ChatqAlertReport.Add("phone: skipped - $Event is not among the phone's events")
        $script:ChatqLastAlertError = "the phone gets no '$Event' alerts (chatnotify -Events)"
        & $short
        Write-ChatqAlertResult $Event $title $false
        return $false
    }
    if ($present -and -not $Loud) {
        $script:ChatqAlertReport.Add('phone: skipped - you are at the PC')
        $script:ChatqLastAlertError = 'you are at the PC, so the phone was left alone'
        & $short
        Write-ChatqAlertResult $Event $title $false
        return $false
    }
    if (Test-ChatqHoldAlert $cfg $Event $Text $Priority $Job -Loud:$Loud) { & $short; Write-ChatqAlertResult $Event $title $false; return $false }
    $quietIn = Test-ChatqQuietIn $cfg
    # usage and the chats at work, read as it goes (the outbox can hold an
    # alert a while): the push's last line and the page's s=. Not on the
    # answers, pairing or permission pushes, which are about something else
    $foot = $null
    if ($Event -notin 'reply', 'pair', 'permission' -and -not $PairLink -and -not $Card) { $foot = Get-ChatqAlertFooter }
    # an answerable alert: registered before it goes, so a reply that comes
    # back at once finds it
    $rc = $null
    $reply = $null
    if ($PairLink) { $reply = [pscustomobject]@{ Aid = $null; Link = $PairLink } }
    elseif (-not $NoReply) {
        try {
            $rc = Get-ChatqReplyConfig $cfg
            if ($rc.Links) { $reply = New-ChatqReplyAlert -Event $Event -Job $Job -Rc $rc -UsageKind $UsageKind -Permit $Permit -Card $Card -SeenAt $SeenAt -Status $foot }
            # the whole answer to the down topic ahead of the push, and the
            # link made again to say so (src/phone-down.ps1)
            if ($reply) { Update-ChatqReplyFull $rc $reply $Event $Job }
        }
        catch { $reply = $null }
    }
    if ($reply -and $reply.Aid) { $script:ChatqLastAlertAid = $reply.Aid }
    # A permission request is nothing without its entry and its card: the
    # push would open nothing, for a request its sender then declines as
    # not sent. So it does not go at all, and the decline says why.
    if (($Permit -or $Card) -and -not ($reply -and $reply.Aid)) {
        $script:ChatqAlertReport.Add('phone: skipped - the permission request could not be registered')
        $script:ChatqLastAlertError = 'the permission request could not be registered'
        & $short
        Write-ChatqAlertResult $Event $title $false
        return $false
    }
    $sent = $false
    $script:ChatqLastAlertError = $null
    $phoneText = if ($foot) { "$($look.Body)`n$foot" } else { $look.Body }
    foreach ($ch in $phones) {
        # the pairing push is nothing without its link, which ntfy over
        # plain http leaves out: through there it would count as sent and
        # open nothing on the phone
        if ($PairLink -and $ch -eq 'ntfy' -and $cfg.ntfy.server -and ([string]$cfg.ntfy.server) -notmatch '^https://') {
            $script:ChatqAlertReport.Add('ntfy: skipped - not https, so the pairing link cannot go that way')
            if (-not $sent -and -not $script:ChatqLastAlertError) { $script:ChatqLastAlertError = 'ntfy: not https - the pairing link cannot go that way' }
            continue
        }
        # tried, not only sent: a send that timed out may still have published
        if ($PairLink) { $script:ChatqLastPairVia += $ch }
        # Deferred: DEFERRED.md "Buttons on Join's notification" (Join gets no buttons)
        $err = if ($ch -eq 'join') { Send-ChatqJoin $cfg $title $phoneText $Priority -Reply $reply -Job $Job -Quick:$Quick -Event $Event -NoSay:$quietIn -Tag $Tag }
        elseif ($ch -eq 'push') { Send-ChatqPush $cfg $title $phoneText -Reply $reply -Job $Job -Tag $Tag -Event $Event -Quiet:$quietIn -Loud:$Loud -Quick:$Quick }
        elseif ($ch -eq 'command') {
            # CHATQ_TEXT the toast's words, as on every other run of it; a
            # clean exit is the command's word that it sent the alert on
            $ce = Invoke-ChatqAlertCommand $cfg $Event $title $look.Body $Priority $present -Link $(if ($reply) { $reply.Link } else { '' }) -Quick:$Quick
            if ($ce) { $ce -replace '^command: ', '' } else { $null }
        }
        else {
            # Buttons only open the reply page with an answer marked (do=):
            # the page holds the phone's key and the tap there is the answer.
            # None for the pairing push or -NoReply ($reply.Aid is empty).
            $btn = if ($reply -and $reply.Aid -and (Test-ChatqPhoneButtons $cfg)) { @(Get-ChatqAlertButtons $Event $Job $UsageKind -Card:([bool]$Card)) } else { @() }
            Send-ChatqNtfy $cfg $title $phoneText $Priority -Click $(if ($reply) { $reply.Link } else { '' }) -Buttons $btn -Quick:$Quick
        }
        if ($err) { $script:ChatqAlertReport.Add("${ch}: $err"); $script:ChatqLastAlertError = "${ch}: $err" }
        else { $script:ChatqAlertReport.Add("${ch}: sent"); $sent = $true }
    }
    if ($sent -and $reply) {
        # Listen for the answer. A watcher that is running does that from
        # its next pass; with none running, one is started just to listen.
        # The window is written before the watcher's lock is looked at, and
        # a watcher on its way out looks at the window after letting go of
        # the lock, so one of the two always sees the other.
        try {
            if (-not $PairLink) { Open-ChatqReplyWindow $rc }
            if ($env:CHATQ_WATCHER -ne '1' -and -not (Test-ChatqWatcherAlive)) { [void](Start-ChatqWatcherProcess) }
        }
        catch {}
    }
    Write-ChatqAlertResult $Event $title $sent
    return $sent
}

function Test-ChatqPushEndpoint {
    # The host of an endpoint a push may go to, else $null (pushconf.rs
    # endpoint_host): https, no user info, the default port, and a push
    # service of the browsers chatq knows.
    param([string]$Url)
    if (-not $Url -or $Url.Length -gt 2048 -or $Url -cnotmatch '^[\x21-\x5b\x5d-\x7e]+$') { return $null }
    if (-not $Url.StartsWith('https://', [System.StringComparison]::Ordinal)) { return $null }
    $authority = ($Url.Substring(8) -split '[/?#]', 2)[0]
    if ($authority.Contains('@')) { return $null }
    $parts = $authority -split ':', 2
    if ($parts.Count -eq 2 -and $parts[1] -cne '443') { return $null }
    $name = $parts[0].ToLowerInvariant()
    if ($name -cnotmatch '^[a-z0-9.-]+$') { return $null }
    if ($name -in 'fcm.googleapis.com', 'updates.push.services.mozilla.com' -or
        $name -cmatch '^.+(\.push\.services\.mozilla\.com|\.push\.apple\.com|\.notify\.windows\.com)$') { return $name }
    return $null
}

function Get-ChatqPushSubs {
    # the phones push goes to (config push.subs, written by chatqd)
    param($Cfg)
    Set-StrictMode -Off
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    if (-not ($Cfg.PSObject.Properties['push'] -and $Cfg.push)) { return }
    @($Cfg.push.subs) | Where-Object { $_ -and (Test-ChatqPushEndpoint ([string]$_.endpoint)) }
}

function Test-ChatqPushReady {
    # push is on, has its key and a phone to send to (pushconf.rs ready)
    param($Cfg)
    Set-StrictMode -Off
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    if (-not ($Cfg.PSObject.Properties['push'] -and $Cfg.push)) { return $false }
    return [bool]($Cfg.push.on -eq $true -and $Cfg.push.key -and $Cfg.push.key.value -and @(Get-ChatqPushSubs $Cfg).Count)
}

function Clear-ChatqPushSubs {
    # Forget every phone push goes to, in $Cfg - the caller holds the config
    # lock and saves. The key stays. True when there was anything to forget.
    param($Cfg)
    Set-StrictMode -Off
    if (-not ($Cfg.PSObject.Properties['push'] -and $Cfg.push)) { return $false }
    $had = [bool]($Cfg.push.on -eq $true -or $Cfg.push.PSObject.Properties['subs'])
    if ($Cfg.push.PSObject.Properties['subs']) { $Cfg.push.PSObject.Properties.Remove('subs') }
    if ($had) { Set-ChatqProp $Cfg.push 'on' $false }
    return $had
}

function Send-ChatqPush {
    # The alert to the phone's browser (Web Push, native/SPEC.md 2.13). Only
    # chatqd encrypts, so the finished alert goes to `chatqd push` on stdin,
    # as UTF-8 bytes: a pipe in Windows PowerShell would lose Hangul. $null
    # when sent, else what went wrong. -Reply, -Job, -Tag: the link, and what
    # a later push replaces, tagged as Send-ChatqJoin tags it.
    param($Cfg, [string]$Title, [string]$Text, $Reply, $Job, [string]$Tag, [string]$Event,
        [switch]$Quiet, [switch]$Loud, [switch]$Quick)
    Set-StrictMode -Off
    $nid = $Tag
    if (-not $nid) {
        $perChat = -not ($Cfg.PSObject.Properties['join'] -and $Cfg.join -and $Cfg.join.perChat -eq $false)
        if ($perChat -and $Job -and $Job.sessionId) { $nid = 'chatq-' + ([string]$Job.sessionId).Substring(0, [Math]::Min(12, ([string]$Job.sessionId).Length)) }
        elseif ($Reply -and $Reply.Aid) { $nid = 'chatq-' + $Reply.Aid }
    }
    $json = [ordered]@{
        title = $Title; text = $Text; url = $(if ($Reply) { [string]$Reply.Link } else { '' }); tag = [string]$nid
        event = $Event; quiet = [bool]$Quiet; loud = [bool]$Loud; quick = [bool]$Quick
    } | ConvertTo-Json -Compress
    if ($script:ChatqPushSeam) { return (& $script:ChatqPushSeam $json) }   # tests
    $exe = Get-ChatqNativeStablePath
    if (-not (Test-ChatqNativeRunnable $exe)) { $exe = Get-ChatqNativePath }
    if (-not (Test-ChatqNativeRunnable $exe)) { return 'needs the native program (native\stage.ps1)' }
    $p = $null
    try {
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $exe
        $psi.Arguments = 'push --root "{0}"' -f ([string]$script:ChatRoot).TrimEnd('\')
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardInput = $true
        $psi.RedirectStandardOutput = $true
        $psi.StandardOutputEncoding = New-Object System.Text.UTF8Encoding $false
        $p = [System.Diagnostics.Process]::Start($psi)
        $out = $p.StandardOutput.ReadToEndAsync()
        $bytes = (New-Object System.Text.UTF8Encoding $false).GetBytes($json)
        $p.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
        $p.StandardInput.BaseStream.Close()
        if (-not $p.WaitForExit($(if ($Quick) { 40000 } else { 300000 }))) { $p.Kill(); return 'chatqd push did not end' }
        $said = ([string]$out.Result).Trim()
        if ($p.ExitCode -eq 0) { return $null }
        if ($said) { return $said }
        return "chatqd push ended with $($p.ExitCode)"
    }
    catch { return $_.Exception.Message }
    finally { if ($p) { $p.Dispose() } }
}

# Deferred: DEFERRED.md "Alerts by Web Push in place of Join"
function Send-ChatqJoin {
    # $null when sent, else what went wrong. -Reply: New-ChatqReplyAlert's
    # answer, whose link a tap on the notification opens. -Quick: one try.
    # -Event: which alert, for the line read aloud when join.say names it -
    # never with -Quick (a push from inside a run) or -NoSay (quiet hours).
    # -Tag: the notification id to use, for a push of its own (a permission
    # request is not replaced by the chat's next alert)
    param($Cfg, [string]$Title, [string]$Text, [int]$Priority, $Reply, $Job, [switch]$Quick,
        [string]$Event, [switch]$NoSay, [string]$Tag)
    $key = Unprotect-ChatqSecret $Cfg.join.apiKey
    if (-not $key -or -not $Cfg.join.device) { return 'no key or device set' }
    # icon: chatq's own unless join.icon says otherwise ('' for none)
    $icon = if ($Cfg.join.PSObject.Properties['icon']) { [string]$Cfg.join.icon } else { $script:ChatqJoinIcon }
    # perChat (on unless false): "done" replaces "started" for the same chat
    # instead of piling up under it
    $perChat = -not ($Cfg.join.PSObject.Properties['perChat'] -and $Cfg.join.perChat -eq $false)
    $nid = if ($perChat -and $Job -and $Job.sessionId) { 'chatq-' + ([string]$Job.sessionId).Substring(0, [Math]::Min(12, ([string]$Job.sessionId).Length)) } else { '' }
    if ($Tag) { $nid = $Tag }
    $link = if ($Reply) { [string]$Reply.Link } else { '' }
    $spoken = if ($Event -and -not $Quick -and -not $NoSay) { Get-ChatqJoinSay $Cfg $Event $Job $Text } else { $null }
    $url = Get-ChatqJoinUrl $key $Cfg.join.device $Title $Text $Priority -Url $link -NotificationId $nid -Icon $icon -DismissOnTouch:([bool]$link) -Say $(if ($spoken) { $spoken.Say } else { '' }) -Language $(if ($spoken) { $spoken.Language } else { '' })
    if ($script:ChatqJoinSeam) { return (& $script:ChatqJoinSeam $url) }   # tests
    Enable-ChatqTls12
    $last = $null
    $tries = if ($Quick) { 1 } else { 3 }
    for ($try = 1; $try -le $tries; $try++) {
        try {
            $r = Invoke-RestMethod -Uri $url -Method Get -TimeoutSec $(if ($Quick) { 8 } else { 20 }) -UseBasicParsing
            if ($r.success) { return $null }
            return [string]$r.errorMessage
        }
        catch { $last = $_.Exception.Message; if ($try -lt $tries) { Start-Sleep -Seconds (2 * $try) } }
    }
    return $last
}

function Send-ChatqNtfy {
    # Published as JSON to the server root rather than with Title/Priority
    # headers: .NET Framework will not put Hangul - or a title's emoji and
    # middle dot - into a header. $null when sent, else the error.
    # -Click: the reply link, opened by a tap on the notification - only over
    # https: the pairing push's link names the reply topic, and a server
    # reached in the clear would show it to the whole network. -Quick: one
    # try. -Buttons: @{ Act; Label } (Get-ChatqAlertButtons) as ntfy 'view'
    # actions, each the -Click link with &do=<act> - the page marks that
    # answer and the tap there sends it, sealed by the phone. Never an 'http'
    # action: the ntfy app sends a fixed body it cannot sign at tap time, so
    # whatever it held would answer for the phone to whoever reads the topic.
    # Only with a click (https). A push past ChatqNtfyMaxBytes goes without.
    param($Cfg, [string]$Title, [string]$Text, [int]$Priority, [string]$Click, [object[]]$Buttons, [switch]$Quick)
    $topic = Unprotect-ChatqSecret $Cfg.ntfy.topic
    if (-not $topic) { return 'no topic set' }
    $server = if ($Cfg.ntfy.server) { ([string]$Cfg.ntfy.server).TrimEnd('/') } else { 'https://ntfy.sh' }
    $msg = [ordered]@{
        topic = $topic; title = $Title; message = $Text; tags = @('robot')
        # chatq's 0/1/2 onto ntfy's default/high/urgent
        priority = @(3, 4, 5)[[Math]::Min(2, [Math]::Max(0, $Priority))]
    }
    if ($Click -and $server -match '^https://') { $msg['click'] = $Click }
    $body = $msg | ConvertTo-Json -Compress
    $utf8 = New-Object System.Text.UTF8Encoding $false
    # (not @($Buttons).Count: @($null) is one element)
    $Buttons = @($Buttons | Where-Object { $_ })
    # (a link without a fragment would take &do= into the page's path)
    if ($msg.Contains('click') -and $Click.Contains('#') -and $Buttons.Count) {
        $withActions = [ordered]@{}
        foreach ($k in $msg.Keys) { $withActions[$k] = $msg[$k] }
        $withActions['actions'] = @(foreach ($x in $Buttons) { [ordered]@{ action = 'view'; label = $x.Label; url = "$Click&do=$($x.Act)"; clear = $true } })
        $b2 = $withActions | ConvertTo-Json -Compress -Depth 4
        # ntfy reads a JSON publish up to twice its message size limit (8192
        # bytes on a default server); one past that is refused whole
        if ($utf8.GetByteCount($b2) -le $script:ChatqNtfyMaxBytes) { $body = $b2 }
        elseif ($script:ChatqAlertReport) { $script:ChatqAlertReport.Add("ntfy: buttons left out - the push would pass $($script:ChatqNtfyMaxBytes) bytes") }
    }
    $bytes = $utf8.GetBytes($body)
    $headers = @{}
    $tok = if ($Cfg.ntfy.PSObject.Properties['token']) { Unprotect-ChatqSecret $Cfg.ntfy.token } else { $null }
    if ($tok) { $headers['Authorization'] = "Bearer $tok" }
    if ($script:ChatqNtfySeam) { & $script:ChatqNtfySeam $server $body $headers; return $null }   # tests
    Enable-ChatqTls12
    $last = $null
    $tries = if ($Quick) { 1 } else { 3 }
    for ($try = 1; $try -le $tries; $try++) {
        try {
            $null = Invoke-RestMethod -Uri $server -Method Post -Body $bytes -ContentType 'application/json; charset=utf-8' `
                -Headers $headers -TimeoutSec $(if ($Quick) { 8 } else { 20 }) -UseBasicParsing
            return $null
        }
        catch { $last = $_.Exception.Message; if ($try -lt $tries) { Start-Sleep -Seconds (2 * $try) } }
    }
    return $last
}

function Enable-ChatqTls12 {
    if ([Net.ServicePointManager]::SecurityProtocol -notmatch 'Tls12') {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }
}

function Test-ChatqCommandLinks {
    # Your command is set and carries the reply link (chatnotify -CommandLinks
    # on): a phone channel then, as Join and ntfy over https are. Off unless
    # asked for - the link goes wherever the command sends it, and chatq
    # cannot tell whether that is private.
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    return [bool]($Cfg.PSObject.Properties['command'] -and $Cfg.command -and $Cfg.PSObject.Properties['commandLinks'] -and $Cfg.commandLinks -eq $true)
}

function Invoke-ChatqAlertCommand {
    # Your own PowerShell per alert - Pushover, Telegram, a Tasker webhook. The
    # alert goes in as $env:CHATQ_EVENT/TITLE/TEXT/PRIORITY/JOB/PRESENT and the
    # command runs as -EncodedCommand, so no chat title ever lands on a command
    # line where cmd's %VAR% expansion or a stray & could make it code.
    # -Link: the reply link, as CHATQ_LINK - '' when there is none, and only
    # ever given with commandLinks on (Test-ChatqCommandLinks). Capped at 30
    # s; -Quick, a push a run waits on, at 8. $null when it ran cleanly, else
    # what went wrong.
    param($Cfg, [string]$Event, [string]$Title, [string]$Text, [int]$Priority, [bool]$Present, [string]$Link, [switch]$Quick)
    if (-not ($Cfg.PSObject.Properties['command'] -and $Cfg.command)) { return $null }
    $exe = (Get-Process -Id $PID).Path
    $enc = [Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes([string]$Cfg.command))
    $env2 = @{
        CHATQ_EVENT = $Event; CHATQ_TITLE = $Title; CHATQ_TEXT = $Text; CHATQ_PRIORITY = "$Priority"
        CHATQ_JOB = [string]$script:ChatqAlertJob; CHATQ_PRESENT = $(if ($Present) { '1' } else { '0' })
        CHATQ_LINK = $Link
    }
    # quiet hours hold the phone's alerts, not your command: it is told, and
    # a Pushover or Telegram command can hold itself
    $env2['CHATQ_QUIET'] = $(if (Test-ChatqQuietIn $Cfg) { '1' } else { '0' })
    $limit = if ($script:ChatqHookTimeoutSec) { $script:ChatqHookTimeoutSec } else { 30 }
    if ($Quick -and $limit -gt 8) { $limit = 8 }
    try {
        $p = Invoke-ChatqProcess -Exe $exe -ArgList @('-NoProfile', '-NonInteractive', '-EncodedCommand', $enc) `
            -StdIn '' -SetEnv $env2 -TimeoutSec $limit
        if ($p.Stopped) { return "command: stopped after $limit s" }
        if ($p.ExitCode) { return "command: exit $($p.ExitCode)" }
        return $null
    }
    catch { return "command: $($_.Exception.Message)" }
}

function Test-ChatqCharacterView {
    # The overlay's Character view is up: its overlay-ui.json says hud and
    # was written in the last 10 s (it writes every 2 s; an older one is a
    # panel gone). That view shows no Windows popups (App::show_balloon).
    if ($script:ChatqCharacterViewSeam) { return [bool](& $script:ChatqCharacterViewSeam) }   # tests
    $u = Read-ChatqJson (Join-Path $script:ChatqData 'overlay-ui.json')
    if (-not $u -or -not $u.PSObject.Properties['hud'] -or $u.hud -ne $true) { return $false }
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    return ($now - [int64]$u.at) -lt 10000
}

function Show-ChatqToast {
    # A desktop notification. Windows PowerShell 5.1 reaches WinRT in-process;
    # pwsh 7 dropped the WinRT projection, so from there the same few lines run
    # in powershell.exe, which every Windows has. It shows under Windows
    # PowerShell's own registered app id - a toast from an unregistered id is
    # silently dropped.
    param([string]$Title, [string]$Text)
    if ($script:ChatqToastSeam) { & $script:ChatqToastSeam $Title $Text; return }   # tests
    $t = [string]$Text
    if ($t.Length -gt 300) { $t = $t.Substring(0, 299) + $script:ChatqEllipsis }
    if ($script:ChatqIsWindows) {
        $x = { param($s) [System.Security.SecurityElement]::Escape([string]$s) }
        $xml = "<toast><visual><binding template=`"ToastGeneric`"><text>$(& $x $Title)</text><text>$(& $x $t)</text></binding></visual></toast>"
        $code = @'
[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
[void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]
$d = New-Object Windows.Data.Xml.Dom.XmlDocument
$d.LoadXml($xml)
$n = New-Object Windows.UI.Notifications.ToastNotification $d
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show($n)
'@
        if ($PSVersionTable.PSEdition -ne 'Core') { & ([scriptblock]::Create($code)); return }
        # the curly quotes too: PowerShell ends a '...' string on any of the
        # four, and a reply's excerpt is full of them
        $full = "`$xml = '" + [System.Management.Automation.Language.CodeGeneration]::EscapeSingleQuotedStringContent($xml) + "'`n" + $code
        $enc = [Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes($full))
        Start-Process -FilePath 'powershell.exe' -WindowStyle Hidden -ArgumentList @('-NoProfile', '-NonInteractive', '-EncodedCommand', $enc) | Out-Null
        return
    }
    if ($script:ChatIsMac) {
        $q = { param($s) ([string]$s).Replace('\', '\\').Replace('"', '\"') }
        & osascript -e "display notification `"$(& $q $t)`" with title `"$(& $q $Title)`"" 2>$null
        return
    }
    if (Get-Command notify-send -EA SilentlyContinue) { & notify-send $Title $t 2>$null }
}

function Get-ChatqIdleSeconds {
    # Seconds since the last keyboard or mouse input in this login session, or
    # $null when that cannot be told. GetLastInputInfo answers for the whole
    # session, so the hidden watcher asks it as well as any shell could.
    if ($null -ne $script:ChatqIdleSeam) { return $script:ChatqIdleSeam }   # tests
    try {
        if ($script:ChatqIsWindows) {
            if (-not ('ChatqIdle' -as [type])) {
                # the subtraction in C#, unsigned: 5.1's [Environment]::TickCount
                # is a signed int that goes negative after 24.9 days of uptime
                Invoke-ChatCompile { Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ChatqIdle {
    [StructLayout(LayoutKind.Sequential)] struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);
    public static double Seconds() {
        LASTINPUTINFO li = new LASTINPUTINFO();
        li.cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO));
        if (!GetLastInputInfo(ref li)) { return -1; }
        return unchecked((uint)Environment.TickCount - li.dwTime) / 1000.0;
    }
}
'@
                }
            }
            $s = [ChatqIdle]::Seconds()
            if ($s -ge 0) { return $s }
            return $null
        }
        if ($script:ChatIsMac) {
            $l = @(& ioreg -c IOHIDSystem 2>$null) | Where-Object { $_ -match 'HIDIdleTime' } | Select-Object -First 1
            if ($l -and $l -match '=\s*(\d+)') { return [double]$Matches[1] / 1e9 }
        }
    }
    catch {}
    return $null
}

function Test-ChatqUserPresent {
    # at the PC now? config quietMinutes (default 5); 0 turns the check off
    param($Cfg)
    if (Test-ChatqPhoneWhilePresent $Cfg) { return $false }
    $m = Get-ChatqQuietMinutes $Cfg
    if ($m -le 0) { return $false }
    $s = Get-ChatqIdleSeconds
    return ($null -ne $s -and $s -lt $m * 60)
}

function Test-ChatqPhoneWhilePresent {
    # config phoneWhilePresent: the phone is sent to at the PC too - being at
    # the PC is not watching the job. Phone gates only: Test-ChatqUserAway,
    # which lets a window reload, ignores it
    param($Cfg)
    return [bool]($Cfg -and $Cfg.PSObject.Properties['phoneWhilePresent'] -and $Cfg.phoneWhilePresent)
}

function Test-ChatqPhoneAway {
    # away as far as the phone is concerned (Update-ChatqLiveAlerts,
    # Send-ChatqResetAskAlert): away, or phoneWhilePresent on
    param($Cfg)
    if (Test-ChatqPhoneWhilePresent $Cfg) { return $true }
    return [bool](Test-ChatqUserAway $Cfg)
}

function Get-ChatqQuietMinutes {
    # config quietMinutes, 5 when unset; 0 turns presence off
    param($Cfg)
    if ($Cfg -and $Cfg.PSObject.Properties['quietMinutes']) { return [double]$Cfg.quietMinutes }
    return 5
}

# Deferred: DEFERRED.md "Live alerts without the Windows overlay"
function Test-ChatqUserAway {
    # Nobody at the PC for quietMinutes - known, not assumed. The reverse of
    # present for the phone's sake, except where it counts: an idle clock that
    # cannot be read, or quietMinutes 0, never reads as away, because away is
    # what lets a window reload under someone's hands. Only this PC's own
    # keyboard and mouse count - a chat driven from the phone is caught by the
    # transcripts instead (see Invoke-ChatqJob).
    param($Cfg)
    $m = Get-ChatqQuietMinutes $Cfg
    if ($m -le 0) { return $false }
    $s = Get-ChatqIdleSeconds
    return ($null -ne $s -and $s -ge $m * 60)
}

#endregion

#region status: the list and the board ----------------------------------------

function Get-ChatqState {
    $s = Read-ChatqJson $script:ChatqStatePath
    if (-not $s) { $s = [pscustomobject]@{} }
    return $s
}

function Get-ChatqSlots {
    # The N the watcher runs with: state.json's slots, a whole number 1 to 999,
    # which is no limit (board::NO_CAP in Rust). 1 where the file has none - this watcher runs
    # one job - so every words of one running job stays what it was.
    $n = (Get-ChatqState).PSObject.Properties['slots']
    if ($n -and ($n.Value -is [int] -or $n.Value -is [long])) { return [int][Math]::Min(999, [Math]::Max(1, [long]$n.Value)) }
    return 1
}

function Format-ChatqGoWords {
    # How $Queued jobs of $Chats different chats go when the watcher runs
    # $Slots at once, one per chat: 'one at a time' where one goes at a time
    # (N = 1's words), 'k at once' where all of them can, 'k at a time' where
    # more are queued than k, k the smaller of the slots and the chats
    # (board::go_words). Pure.
    param([int]$Slots, [int]$Queued, [int]$Chats)
    $k = [Math]::Min([Math]::Max($Slots, 1), [Math]::Max($Chats, 1))
    if ($k -eq 1) { return 'one at a time' }
    if ($Queued -gt $k) { return "$k at a time" }
    return "$k at once"
}

function Get-ChatqChatKey {
    # A job's chat: its lane and sessionId, case-blind; $null for a job with
    # no session, which shares no chat. Jobs of one chat never run side by
    # side (board::chat_key). Pure.
    param($Job)
    $sid = [string](Get-ChatField $Job 'sessionId')
    if (-not $sid) { return $null }
    return "$(Get-ChatqLane $Job)`n$sid".ToLowerInvariant()
}

function Get-ChatqBehind {
    # The job one in $Chain waits behind when it comes next: the one $Slots
    # places ahead of it, or its chat's latest, whichever is later in the
    # chain; $null while a slot is free and its chat has none ahead. With one
    # slot that is the last in the chain: the old chain of 'after #n'
    # (board::behind). Pure.
    param([object[]]$Chain, [int]$Slots, $Chat)
    $at = @($Chain).Count - [Math]::Max($Slots, 1)
    if ($Chat) {
        for ($i = @($Chain).Count - 1; $i -ge 0; $i--) {
            if ($i -le $at) { break }
            if ([string](Get-ChatqChatKey $Chain[$i]) -ceq [string]$Chat) { $at = $i; break }
        }
    }
    if ($at -ge 0) { return $Chain[$at] }
    return $null
}

# Test-ChatqLockHeld is in shell.ps1: a lazy shell asks it before the tool
# loads.

function Test-ChatqWatcherAlive {
    return (Test-ChatqLockHeld $script:ChatqLockPath)
}

function Get-ChatqBlocks {
    # When each lane is free again, keyed like the watcher keys it: its own
    # view while it runs - limits and overloads both - a fresh scan otherwise.
    # A watcher only listening for phone replies runs nothing and so learns
    # nothing about limits: its saved view would be hours stale, so that is
    # scanned too.
    param([switch]$Scan)
    $out = @{}
    $s = Get-ChatqState
    if (-not $Scan -and -not $s.listening -and (Test-ChatqWatcherAlive)) {
        if ($s.blocked) {
            foreach ($p in $s.blocked.PSObject.Properties) {
                $u = ConvertTo-ChatqDate $p.Value.until
                if ($u -and $u -gt (Get-Date)) { $out[$p.Name] = [pscustomobject]@{ Until = $u; Type = $p.Value.type; Source = $p.Value.source } }
            }
        }
        if ($s.outage) {
            foreach ($p in $s.outage.PSObject.Properties) {
                # a Codex or Antigravity lane's outage waits on no page, only on its backoff
                $src = if ($p.Name -like 'claude*') { 'status.claude.com' } else { 'backoff' }
                $out[$p.Name] = [pscustomobject]@{
                    Until = ConvertTo-ChatqDate $p.Value.next; Type = 'overloaded'; Status = $p.Value.status
                    Since = ConvertTo-ChatqDate $p.Value.since; Source = $src
                }
            }
        }
        return $out
    }
    $lanes = @{ claude = $null; codex = $null }
    foreach ($j in @(Get-ChatqJobs | Where-Object { $_.state -eq 'queued' -and $_.home })) { $lanes[(Get-ChatqLane $j)] = $j.home }
    foreach ($lane in @($lanes.Keys)) {
        # an agy job has no home, so it seeds no lane here: its block is the
        # overlay's figure (Get-ChatqAgyBlock), and reaches a caller through the
        # watcher's state above, not this scan
        # nor is a Copilot CLI one's ever Claude's: its limit is only what a
        # run of it said
        if ($lane -like 'antigravity*' -or $lane -like 'copilotcli*') { continue }
        $b = if ($lane -like 'codex*') { Get-ChatqCodexBlock $lanes[$lane] } else { Get-ChatqClaudeBlock $lanes[$lane] }
        if ($b) { $out[$lane] = $b }
    }
    return $out
}

function Get-ChatqLimitedLabels {
    # The window labels ('5h', 'week') the blocks (Get-ChatqBlocks) hold
    # limited for a provider, on any of its lanes. Only the window that is
    # blocked: a weekly limit says nothing about the 5 h one, and an overload
    # or a logged-out account is not a usage limit at all. Pure.
    param([hashtable]$Blocks, [string]$Provider)
    if (-not $Blocks) { return }
    $lane = $Provider.ToLowerInvariant()
    $kinds = @($Blocks.Keys | Where-Object { $_ -eq $lane -or $_ -like "$lane|*" } |
            Where-Object { $Blocks[$_].Until } | ForEach-Object { [string]$Blocks[$_].Type })
    if (@($kinds | Where-Object { $_ -in 'five_hour', 'session' }).Count) { '5h' }
    if (@($kinds | Where-Object { $_ -in 'seven_day', 'weekly', 'weekly_all' }).Count) { 'week' }
}

function Format-ChatqDeferWhy {
    # What a job put off waits for, where its next look's time says too
    # little (Set-ChatqJobDeferred): a background command its chat's own
    # process started - an agent, a workflow or a shell - since when; or you
    # leaving the chat's tab, which the handover found in use. $null for busy
    # and auto-continue's vscode hold, whose next look's time says it; a word
    # this version does not know is said with the word itself (chatq-core's
    # WhyHeld). The one maker of these words: the lists and the job's history read
    # them here (Get-ChatqEta), the overlay's rows, the console and the
    # phone through Format-ChatOverlayDeferral. Pure.
    param($Job, [datetime]$Now = (Get-Date))
    switch ([string](Get-ChatField $Job 'deferWhy')) {
        'background' {
            $s = ConvertTo-ChatqDate (Get-ChatField $Job 'deferSince')
            if (-not $s) { return 'waits for a background command' }
            return "waits for a background command (since $(Format-ChatOverlayWhen $s $Now))"
        }
        'in-use' { return 'waits for you to leave its tab' }
        'turn' { return "waits for its chat's turn to end" }
        { $_ -in '', 'busy', 'vscode' } { return $null }
        default {
            $held = Get-ChatProviderHeld "$_"
            if ($held) { return $held.Said }
            return "waits for a reason this version does not know: $_"
        }
    }
    return $null
}

function Format-ChatqSpareWhy {
    # What a job for spare quota waits for (Get-ChatqSpareHold's answer), in
    # the words the sends column shows. The one maker of these words; the
    # watcher's board says them from Rust (board.rs spare_words). Pure.
    param($Hold, [datetime]$Now = (Get-Date))
    $at = Format-ChatqClockTime $Hold.Until $Now
    switch ([string]$Hold.Kind) {
        'starts' { return "waits for spare quota, from $at" }
        'full' { return "waits for spare quota - the 5h window is used up until $at" }
        'no-window' { return 'waits for spare quota - no 5h window is open' }
        default { return 'waits for spare quota - no fresh usage figure' }
    }
}

function Get-ChatqEta {
    # "sends" per queued job, the way the watcher picks: a job with a wait of
    # its own sends when that wait ends; one free now waits only behind the
    # run in progress and the free jobs queued before it - never behind a job
    # that is itself waiting, which the watcher skips. The watcher runs one
    # job at a time, so of the jobs whose waits end in the same minute - the
    # chats one limit cut off, all free at its reset - only the first sends
    # then, and each of the rest after the one before it.
    # -SendAt: filled with the [datetime] each job sends at, for the jobs
    # whose words are that clock time - none tied behind another, none
    # waiting on words. The overlay's row clocks count down to it. Never -At:
    # names are case-blind, and a typed $At would be the loop's $at.
    # -Slots: the N the watcher runs with, state.json's when not given (1 =
    # everything above). With N the runs hold N places: a free job waits for
    # 'next' while a place is free and no job of its chat is ahead, else
    # 'after #n' of the later of the job N places ahead and its chat's last
    # (Get-ChatqBehind); of the jobs due at one time the first N say the time
    # (and get SendAt), the rest 'after #n' by the same rule (board::eta).
    # -Reserve: each lane's usage reserve hold (Get-ChatqReserveHolds), the
    # time a job not sent now waits for and "keeps 20% of 5h" for its words;
    # read as the watcher reads it when not given.
    # -Spare: each job for spare quota's wait (Get-ChatqSpareHolds), by job
    # id: the time it waits for, and its own words (Format-ChatqSpareWhy)
    # when that is the last it waits for.
    param([object[]]$Jobs, [hashtable]$Blocks, [hashtable]$SendAt, [hashtable]$Reserve, [hashtable]$Spare, [int]$Slots)
    $eta = @{}
    $now = Get-Date
    if ($Slots -lt 1) { $Slots = Get-ChatqSlots }
    if ($null -eq $Reserve) { $Reserve = Get-ChatqReserveHolds @($Jobs | Where-Object { $_.state -eq 'queued' }) $now }
    if ($null -eq $Spare) { $Spare = Get-ChatqSpareHolds @($Jobs | Where-Object { $_.state -eq 'queued' }) $now }
    # what holds the places: the runs, then each free job after them; at 1 the
    # first run alone, as it was
    $chain = New-Object System.Collections.ArrayList
    foreach ($r in @($Jobs | Where-Object { $_.state -eq 'running' } | Select-Object -First $(if ($Slots -gt 1) { [int]::MaxValue } else { 1 }))) { [void]$chain.Add($r) }
    $tied = @{}
    foreach ($j in @($Jobs | Where-Object { $_.state -in 'queued', 'running' })) {
        if ($j.state -eq 'running') { $eta[$j.id] = 'running'; continue }
        $lane = Get-ChatqLane $j
        $b = $Blocks[$lane]
        $times = @()
        $why = $null
        if ($b -and $b.Type -eq 'overloaded') { $why = 'overloaded' }
        elseif ($b -and $b.Until) { $times += $b.Until.AddMinutes(1) }
        $nb = ConvertTo-ChatqDate $j.notBefore
        if ($nb) { $times += $nb }
        $du = ConvertTo-ChatqDate $j.deferUntil
        # auto-continue's hold for a chat open in a VS Code panel is no busy
        # chat, nor is a background command or a tab someone is in
        # (Format-ChatqDeferWhy), whose words stand in for the next look's time
        $words = $null
        if ($du -and $du -gt $now) {
            $times += $du
            $words = Format-ChatqDeferWhy $j $now
            if (-not $why) { $why = if ((Get-ChatField $j 'deferWhy') -eq 'vscode') { 'open in VS Code' } elseif ($words) { $words } else { 'chat busy' } }
        }
        $ra = ConvertTo-ChatqDate $j.retryAt
        if ($ra -and $ra -gt $now) { $times += $ra; if (-not $why) { $why = 'retry' } }
        $rv = if (-not (Get-ChatField $j 'sendNow')) { $Reserve[$lane] }
        if ($rv -and $rv.Until -gt $now) { $times += $rv.Until }
        # a job for spare quota waits for its own last minutes
        $sp = if (-not (Get-ChatField $j 'sendNow')) { $Spare[[string]$j.id] }
        if ($sp -and $sp.Until -gt $now) { $times += $sp.Until }
        $at = $times | Where-Object { $_ -gt $now } | Sort-Object -Descending | Select-Object -First 1
        # the reserve's words only when it is what the job waits for last
        if ($rv -and $at -eq $rv.Until -and $why -ne 'overloaded') { $why = $rv.Why }
        $spareSays = if ($sp -and $at -eq $sp.Until -and $why -ne 'overloaded') { Format-ChatqSpareWhy $sp $now }
        $eta[$j.id] = if ($why -eq 'overloaded') { "when $(Format-ChatqProvider $lane) is back" }
        elseif ($spareSays) { $spareSays }
        elseif ($words -and $why -eq $words -and $at -eq $du) { $words }
        elseif ($at) {
            $s = Format-ChatqClockTime $at $now
            if (-not $tied.ContainsKey($s)) { $tied[$s] = New-Object System.Collections.ArrayList }
            $before = Get-ChatqBehind $tied[$s].ToArray() $Slots (Get-ChatqChatKey $j)
            [void]$tied[$s].Add($j)
            if ($before) { $s = "after #$($before.seq)" }
            elseif ($null -ne $SendAt) { $SendAt[$j.id] = $at }
            if ($why) { "$s ($why)" } else { $s }
        }
        elseif ($ahead = Get-ChatqBehind $chain.ToArray() $Slots (Get-ChatqChatKey $j)) { "after #$($ahead.seq)" }
        else { 'next' }
        if (-not $at -and -not $why) { [void]$chain.Add($j) }
    }
    return $eta
}

function Get-ChatqPromptStats {
    param([string]$Text)
    $first = @($Text -split '\r?\n' | Where-Object { $_.Trim() })[0]
    $lines = @($Text -split '\r?\n').Count
    [pscustomobject]@{ First = if ($first) { $first.Trim() } else { '' }; Chars = $Text.Length; Lines = $lines }
}

function Get-ChatqWidth {
    $w = 0
    try { $w = $Host.UI.RawUI.WindowSize.Width } catch {}
    if (-not $w -or $w -lt 40) { $w = 100 }
    return $w
}

function Get-ChatqStatusLine {
    param([object[]]$Jobs, [hashtable]$Blocks, [int]$Slots = (Get-ChatqSlots))
    $q = @($Jobs | Where-Object { $_.state -eq 'queued' }).Count
    $parts = @("$q queued")
    $run = @($Jobs | Where-Object { $_.state -eq 'running' })
    # every run going at N > 1 (`running #9 #11`); at 1 the first alone, as it always said
    if ($run) { $parts += 'running ' + (@($run | Select-Object -First $(if ($Slots -gt 1) { $run.Count } else { 1 }) | ForEach-Object { "#$($_.seq)" }) -join ' ') }
    foreach ($lane in @($Blocks.Keys | Sort-Object)) {
        $b = $Blocks[$lane]
        $name = Format-ChatqLane $lane
        if ($b.Type -eq 'overloaded') {
            $st = if ($b.Status) { ", status.claude.com: $($b.Status -replace '_', ' ')" } else { '' }
            $since = if ($b.Since) { " since $($b.Since.ToString('HH:mm'))" } else { '' }
            $parts += "$name overloaded$since$st - retrying"
            continue
        }
        if (-not $b.Until) { continue }
        if ($b.Type -eq 'login needed') {
            # what the CLI said; a watcher from before it was kept says 'probe'
            $said = if ($b.Source -and $b.Source -ne 'probe') { $b.Source } else { 'login refused' }
            $parts += "$name $said - log in or check the subscription, chatq looks again every 15 min"
            continue
        }
        $parts += "$name limited until $(Format-ChatqClockTime $b.Until) ($($b.Type))"
    }
    $parts += if (Test-ChatqWatcherAlive) { 'watcher running' } else { 'watcher stopped' }
    return 'chatq ' + $script:ChatqDot + ' ' + ($parts -join " $($script:ChatqDot) ")
}

function Get-ChatqUsagePace {
    # When a window runs out, if it keeps the pace it has had since it
    # opened (the average, like ccusage's block burn rate - there is no
    # sample history): the local time, or $null when that is after the
    # reset, there is too little to go on, or the window is full. -AsOf is
    # when the figure was read, not now: an old figure must not invent pace.
    param([string]$Label, [double]$Percent, $ResetsAt, [datetime]$AsOf, [switch]$Limited, [datetime]$Now = (Get-Date))
    # by the percent as it is shown: 99.6 reads 100%, which has run out
    $shown = [Math]::Round($Percent)
    if ($Limited -or $shown -lt 10 -or $shown -ge 100 -or -not $ResetsAt -or $ResetsAt -le $Now) { return $null }
    # a month's length is not known here, nor any other label's: no pace
    if ($Label -ne '5h' -and $Label -ne 'week' -and $Label -notlike '* week') { return $null }
    $len = if ($Label -eq '5h') { [TimeSpan]::FromHours(5) } else { [TimeSpan]::FromDays(7) }
    $elapsed = $AsOf - ($ResetsAt - $len)
    # under 5% of the window gone (15 min of a 5h, 8.4 h of a week) an early
    # burst would turn a week red; pace.rs has the same floor
    if ($elapsed.Ticks -lt $len.Ticks / 20) { return $null }
    $out = $AsOf.AddTicks([long]($elapsed.Ticks * (100 - $Percent) / $Percent))
    # one already past would be a figure the real state has moved on from
    if ($out -lt $ResetsAt -and $out -gt $Now) { return $out }
    return $null
}

function Test-ChatqUsageStale {
    # a usage figure read 10 minutes ago or more: the one rule for chatqlist,
    # the phone's Status and its board. The overlay has its own, by how often
    # it asks (ConvertTo-ChatOverlayUsage)
    param($At, [datetime]$Now = (Get-Date))
    return [bool]($At -and ($Now - $At).TotalMinutes -ge 10)
}

function Format-ChatqUsageEntry {
    # One provider's usage (Get-ChatqUsage) as the phone's Status and the
    # alert footer both say it, so the two agree: each window with the time
    # left until it resets, limited for a window in $Held
    # (Get-ChatqLimitedLabels) and not a percent from before the limit, and
    # when the figure was read only once it is 10 minutes old. footer.rs's
    # Footer.entry is its twin. Pure.
    param($Usage, [string[]]$Held, [datetime]$Now = (Get-Date))
    $parts = @(foreach ($w in @($Usage.Windows)) {
            $text = if ($w.Label -in $Held) { "$($w.Label) limited" } else { $w.Text }
            $left = Format-ChatqTimeLeft $w.ResetsAt $Now
            if ($left) { "$text ($left)" } else { $text }
        })
    $old = Test-ChatqUsageStale $Usage.AsOfAt $Now
    return "$($Usage.Provider) $($parts -join ', ')$(if ($old) { ", as of $($Usage.AsOf)" })"
}

function Get-ChatqUsage {
    # How much of each window is used. Claude's comes from the utilisation it
    # caches in .claude.json, Codex's from the newest rollout's rate_limits -
    # each replaced by the overlay's live answer where that is newer - and
    # Copilot's and Antigravity's are the overlay's answer alone: neither
    # tool keeps a figure to read. All are only as fresh as their last
    # fetch, so each says when that was. For
    # chatqlist, the phone's Status and board and the alert footer, not for
    # Write-ChatqBoard: that board is rewritten on every watcher pass, and
    # re-reading the file each time is not worth a number nobody looks at there.
    # Codex's is -CodexHome's: by default the home chatq lists Codex chats
    # from, the overlay's too - not $env:CODEX_HOME as it reads now, which a
    # shell can point at another account after chatq loaded.
    # Each entry also has Windows: the numbers behind each part (Text is the
    # part itself, less when a full one resets), for the pace chatqlist adds
    # (Get-ChatqUsagePace) and the board (Get-ChatqBoardScan).
    param([string]$CodexHome = $script:ChatCodexHome)
    $out = [System.Collections.Generic.List[object]]::new()
    $label = { param($d) if ($d.Date -eq (Get-Date).Date) { $d.ToString('HH:mm') } else { $d.ToString('ddd HH:mm', [System.Globalization.CultureInfo]::InvariantCulture) } }
    # One rule from a window to its text, for all four sources; footer.rs is
    # its twin. A reset that has passed reads 0%, as the overlay has it
    # (ConvertTo-ChatOverlayUsage): a figure can be days old, and its 83%
    # long gone. A full window says when it resets.
    $shape = {
        param($Windows)
        $parts = [System.Collections.Generic.List[string]]::new()
        $wins = [System.Collections.Generic.List[object]]::new()
        foreach ($w in @($Windows)) {
            if (-not $w) { continue }
            $passed = [bool]($w.ResetsAt -and $w.ResetsAt -le (Get-Date))
            $pct = if ($passed) { 0.0 } else { [double]$w.Percent }
            $limited = $pct -ge 100 -or (-not $passed -and (Get-ChatField $w 'Limited'))
            $text = "$($w.Label) $([int][Math]::Round($pct))%"
            $sev = if ($passed) { '' } else { [string](Get-ChatField $w 'Severity') }
            $wins.Add([pscustomobject]@{ Text = $text; Label = [string]$w.Label; Percent = $pct; ResetsAt = $w.ResetsAt; Limited = [bool]$limited; Severity = $sev })
            if ($pct -ge 100 -and $w.ResetsAt) { $text += ", resets $(& $label $w.ResetsAt)" }
            $parts.Add($text)
        }
        [pscustomobject]@{ Parts = $parts.ToArray(); Windows = $wins.ToArray() }
    }
    # the overlay's windows (header.usage[] of its snapshot) as $shape takes them
    $fromLive = {
        param($Entry)
        foreach ($w in @(Get-ChatField $Entry 'windows')) {
            if (-not $w -or -not (Get-ChatField $w 'label')) { continue }
            $ms = Get-ChatField $w 'resetsAt'
            $rs = if ($ms) { [System.DateTimeOffset]::FromUnixTimeMilliseconds([int64]$ms).LocalDateTime } else { $null }
            [pscustomobject]@{ Label = [string]$w.label; Percent = $w.percent; ResetsAt = $rs; Severity = (Get-ChatField $w 'severity'); Limited = (Get-ChatField $w 'limited') }
        }
    }
    try {
        $path = if ($env:CLAUDE_CONFIG_DIR) { Join-Path $env:CLAUDE_CONFIG_DIR '.claude.json' } else { Join-Path $HOME '.claude.json' }
        $c = Read-ChatqClaudeUsageCache $path
        if ($c) {
            $s = & $shape $c.Windows
            if ($s.Parts) { $out.Add([pscustomobject]@{ Provider = 'Claude'; Parts = $s.Parts; Windows = $s.Windows; AsOf = & $label $c.At; AsOfAt = $c.At }) }
        }
    }
    catch {}
    # That cache moves only when Claude Code itself asks. The overlay asks
    # the usage endpoint every few minutes and keeps the answer in its
    # snapshot, so the newer of the two is shown: the phone's status once
    # read the cache 35 minutes old, 37% of the 5 h window where the overlay
    # already had 62%.
    try {
        $lu = @(Read-ChatqOverlayUsage | Where-Object { $_.provider -eq 'Claude' -and $_.source -eq 'live' -and $_.at })[0]
        $s = & $shape (& $fromLive $lu)
        if ($s.Parts) {
            $at = [System.DateTimeOffset]::FromUnixTimeMilliseconds([int64]$lu.at).LocalDateTime
            $live = [pscustomobject]@{ Provider = 'Claude'; Parts = $s.Parts; Windows = $s.Windows; AsOf = & $label $at; AsOfAt = $at }
            $old = @($out | Where-Object { $_.Provider -eq 'Claude' })[0]
            if (-not $old) { $out.Insert(0, $live) }
            elseif ($at -gt $old.AsOfAt) { $out[$out.IndexOf($old)] = $live }
        }
    }
    catch {}
    try {
        # the newest snapshot, read as the overlay and the limit check read it
        $cs = Find-ChatqCodexLimitSnapshot -HomeDir (Get-ChatqHomeDir 'codex' $CodexHome)
        if ($cs) {
            $s = & $shape $cs.Limits
            $at = $cs.At
            if ($s.Parts) { $out.Add([pscustomobject]@{ Provider = 'Codex'; Parts = $s.Parts; Windows = $s.Windows; AsOf = if ($at) { & $label $at } else { $null }; AsOfAt = $at }) }
        }
    }
    catch {}
    # The overlay asks codex app-server for the account's figure every few
    # minutes (Update-ChatOverlayUsage); the rollout moves only when a turn
    # runs. The newer wins, as with Claude's - but only when the overlay
    # asked under this home: it is a process of its own, with the
    # CODEX_HOME of the shell that started it, and another account's figure
    # under this one's name would be a wrong number, not an old one. The
    # figure names its home; one that names none is never taken.
    try {
        $mine = [string](Get-ChatqHomeDir 'codex' $CodexHome)
        $lu = @(Read-ChatqOverlayUsage | Where-Object { $_.provider -eq 'Codex' -and $_.source -eq 'live' -and $_.at })[0]
        $theirs = if ($lu) { [string](Get-ChatField $lu 'home') } else { '' }
        if ($mine -and $theirs -and (Get-ChatqFolderKey $mine) -eq (Get-ChatqFolderKey $theirs)) {
            $s = & $shape (& $fromLive $lu)
            if ($s.Parts) {
                $at = [System.DateTimeOffset]::FromUnixTimeMilliseconds([int64]$lu.at).LocalDateTime
                $live = [pscustomobject]@{ Provider = 'Codex'; Parts = $s.Parts; Windows = $s.Windows; AsOf = & $label $at; AsOfAt = $at }
                $old = @($out | Where-Object { $_.Provider -eq 'Codex' })[0]
                if (-not $old) { $out.Add($live) }
                elseif (-not $old.AsOfAt -or $at -gt $old.AsOfAt) { $out[$out.IndexOf($old)] = $live }
            }
        }
    }
    catch {}
    # in the panel's order
    foreach ($p in 'Copilot', 'Antigravity') {
        try {
            $lu = @(Read-ChatqOverlayUsage | Where-Object { $_.provider -eq $p -and $_.source -eq 'live' -and $_.at })[0]
            $s = & $shape (& $fromLive $lu)
            if ($s.Parts) {
                $at = [System.DateTimeOffset]::FromUnixTimeMilliseconds([int64]$lu.at).LocalDateTime
                $out.Add([pscustomobject]@{ Provider = $p; Parts = $s.Parts; Windows = $s.Windows; AsOf = & $label $at; AsOfAt = $at })
            }
        }
        catch {}
    }
    return $out.ToArray()
}

# Deferred: DEFERRED.md "A `claude -p` that is not chatq's"
function Get-ChatqAlertFooter {
    # The phone alert's last line: how much of each usage window is used
    # (Format-ChatqUsageEntry, as Status has it), and how many chats are
    # at work - "Claude 5h 42% (2h10m), week 18% (3d4h) $ChatqDot 3 working,
    # 1 waiting". footer.rs is its twin. A provider at 0% everywhere, no
    # limit held on it, is not in use and left out.
    # Chats are counted as the overlay counts them (Get-ChatqChatCounts), so
    # the push and the panel agree. A part that cannot be read is left out;
    # $null when neither can. Never throws.
    if ($script:ChatqFooterSeam) { return (& $script:ChatqFooterSeam) }   # tests
    $d = " $($script:ChatqDot) "
    $parts = [System.Collections.Generic.List[string]]::new()
    try {
        $blocks = try { Get-ChatqBlocks } catch { $null }
        foreach ($u in @(Get-ChatqUsage)) {
            $held = @(Get-ChatqLimitedLabels $blocks $u.Provider)
            # a provider not in use - every window at 0% - is left out, so
            # only what you run shows, Claude or Codex alike
            if (-not @(@($u.Windows) | Where-Object { $_.Label -in $held -or $_.Text -notmatch ' 0%$' })) { continue }
            $parts.Add((Format-ChatqUsageEntry $u $held))
        }
    }
    catch {}
    try {
        $c = Get-ChatqChatCounts
        if ($c) {
            $w = [int]$c.busy
            $n = [int]$c.waiting
            $parts.Add($(if ($n) { "$w working, $n waiting" } else { "$w working" }))
        }
    }
    catch {}
    if (-not $parts.Count) { return $null }
    return ($parts -join $d)
}

function Get-ChatqChatCounts {
    # How many open chats are working and waiting, as the overlay's header
    # has them: its snapshot's counts while it keeps data/overlay.json fresh
    # (within 2 minutes, as the phone board reads it), else the same rows
    # built from the registry and each chat's background work. Not Claude's registry status
    # alone: a chat idle to Claude with a workflow, background agent or
    # background shell still at work is working to the overlay - the push
    # once said 1 working where the panel showed 3. @{ busy; waiting }, or
    # $null when neither can be read.
    param([datetime]$Now = (Get-Date))
    try {
        $s = Read-ChatqJson $script:ChatOverlayPath
        $at = if ($s -and [int](Get-ChatField $s 'schema') -eq 1 -and (Get-ChatField $s 'at')) { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$s.at).LocalDateTime } else { $null }
        $c = if ($s) { Get-ChatField $s 'counts' } else { $null }
        if ($at -and $c -and [Math]::Abs(($Now - $at).TotalMinutes) -lt 2) {
            return [pscustomobject]@{ busy = [int](Get-ChatField $c 'busy'); waiting = [int](Get-ChatField $c 'waiting') }
        }
    }
    catch {}
    # Get-ChatqBoardScan's way, less what only the board needs - the cut-off
    # look, the queue, the Recent list - which took it 20 s on a busy machine
    try {
        $ctx = New-ChatOverlayContext
        $entries = @(Read-ChatqSessionRegistry (Join-Path $ctx.ClaudeHome 'sessions') @{})
        $alive = @($entries | Where-Object { $_.SessionId -and (Test-ChatqSessionAlive $_) })
        $live = @($alive | Where-Object { -not $_.Kind -or $_.Kind -eq 'interactive' })
        foreach ($e in $live) { try { Update-ChatOverlayText $ctx $e } catch {} }
        $bg = try { Update-ChatOverlayBackground @{} $live $alive $ctx.Text $null -Whole } catch { @{} }
        $rows = @(Get-ChatOverlayRows -Sessions $live -Texts $ctx.Text -Jobs @() -Now $Now -Unread @{} -Background $bg)
        $chats = @($rows | Where-Object { $_ -and $_.kind -eq 'session' } | ForEach-Object { [string]$_.chat })
        return [pscustomobject]@{ busy = @($chats | Where-Object { $_ -eq 'busy' }).Count; waiting = @($chats | Where-Object { $_ -eq 'waiting' }).Count }
    }
    catch { return $null }
}

function Format-ChatqEvery {
    # a repeating job's schedule (the job's every) in words: 'repeats every
    # 2h', 'repeats weekdays 09:00'
    param([string]$Text)
    "repeats $(if ($Text -match '^\d') { "every $Text" } else { $Text })"
}

function Get-ChatqServiceStatus {
    <#
    The service-incident badge as the overlay host last wrote it: header.service
    in data/overlay.json (service.rs, Poll::value) - chatqlist's status line and
    chatdoctor's read it here, and neither asks a network (the Rust host does
    that, on Windows only). Its fields: on, checkedAt (epoch ms), why, and
    providers [{provider, page, label, at (epoch ms), status, worst,
    components, incidents [{name, status, impact, link, since (epoch ms)}]}];
    a provider's reading counts for 600 s after its at, as there. State, in the
    order it is decided:
      notwatched  no overlay runs, or the one that does writes no header.service
      off         overlay.serviceStatus is off (on: false)
      unreadable  on, but no reading is fresh and the host said why (Why), or
                  the last asking is over 10 minutes ago
      unread      on, nothing fresh and nothing to say why (not asked yet, or
                  the host dropped its readings)
      ok          every counted component operational (Why is still set when
                  the other provider's page failed: the host keeps its fresh
                  reading and says why of the one it could not read)
      incident    Items: one per provider whose status is not operational -
                  Provider, Component (the host's label), Status, Tone (error,
                  warn, or dim for a maintenance), Title and Since (the first
                  incident's), Link, Line (the words) and Text (Line and the
                  link, what chatqlist prints).
    CheckedAt is when the host last asked, as a local time or $null.
    #>
    param([datetime]$Now = (Get-Date))
    Set-StrictMode -Off
    $nowMs = [DateTimeOffset]::new($Now).ToUnixTimeMilliseconds()
    $res = [pscustomobject]@{ State = 'notwatched'; CheckedAt = $null; Why = $null; Items = @() }
    if (-not (Test-ChatOverlayAlive)) { return $res }
    $s = Read-ChatqJson $script:ChatOverlayPath
    $svc = Get-ChatField (Get-ChatField $s 'header') 'service'
    # missing, null or empty: an overlay that does not check
    if ($null -eq $svc -or -not @($svc.PSObject.Properties).Count) { return $res }
    # epoch milliseconds as the host writes them; null or anything else is $null
    $ms = { param($v) if ($v -is [ValueType] -and $v -isnot [bool]) { try { [int64]$v } catch { $null } } else { $null } }
    $local = { param($m) [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$m).LocalDateTime }
    $checked = & $ms (Get-ChatField $svc 'checkedAt')
    if ($null -ne $checked) { $res.CheckedAt = & $local $checked }
    $why = [string](Get-ChatField $svc 'why')
    if ($why) { $res.Why = $why }
    if ((Get-ChatField $svc 'on') -eq $false) { $res.State = 'off'; return $res }
    $rank = @{ operational = 0; under_maintenance = 1; degraded_performance = 2; partial_outage = 3; major_outage = 4 }
    $fresh = @(@(Get-ChatField $svc 'providers') | Where-Object {
            $at = & $ms (Get-ChatField $_ 'at')
            # service.rs fresh(): not from the future (a clock set back), not over 600 s
            $null -ne $at -and $at -le $nowMs -and ($nowMs - $at) -le 600000
        })
    if (-not $fresh.Count) {
        if ($why) { $res.State = 'unreadable' }
        elseif ($null -ne $checked -and ($nowMs - $checked) -gt 600000) { $res.State = 'unreadable'; $res.Why = 'the last reading is over 10 minutes old' }
        else { $res.State = 'unread' }   # asked lately (or never) and nothing shown: the host dropped its readings
        return $res
    }
    $items = @()
    foreach ($p in $fresh) {
        # the host's own pick of the worst counted component: its status, and
        # its label as the name (Claude Code, Codex CLI)
        $word = [string](Get-ChatField $p 'status')
        if (-not $rank.ContainsKey($word) -or $rank[$word] -eq 0) { continue }
        $tone = switch ($word) { 'major_outage' { 'error' } 'under_maintenance' { 'dim' } default { 'warn' } }
        $inc = @(@(Get-ChatField $p 'incidents') | Where-Object { $_ -and [string](Get-ChatField $_ 'name') }) | Select-Object -First 1
        $page = [string](Get-ChatField $p 'page')
        $link = if ($inc -and ([string](Get-ChatField $inc 'link')) -match '^https://') { [string]$inc.link } else { $page }
        $since = if ($inc) { & $ms (Get-ChatField $inc 'since') } else { $null }
        $provider = [string](Get-ChatField $p 'provider')
        $name = [string](Get-ChatField $p 'label')
        if (-not $name) { $name = [string](Get-ChatField $p 'worst') }
        if (-not $name) { $name = $provider }
        $line = "${name}: $($word -replace '_', ' ')"
        if ($inc) { $line += " - $([string]$inc.name)" }
        if ($null -ne $since) { $line += " (since $((& $local $since).ToString('HH:mm')))" }
        $text = if ($link) { "$line $($script:ChatqDot) $link" } else { $line }
        $items += [pscustomobject]@{
            Provider = $provider; Component = $name; Status = $word; Tone = $tone; Line = $line
            Title = if ($inc) { [string]$inc.name } else { $null }
            Since = if ($null -ne $since) { & $local $since } else { $null }; Link = $link; Text = $text
        }
    }
    $res.Items = @($items)
    $res.State = if ($items.Count) { 'incident' } else { 'ok' }
    return $res
}

function Write-ChatqList {
    param([switch]$All)
    $jobs = @(Get-ChatqJobs)
    # a job waiting on you in a chat you went on in yourself: skipped, as the
    # overlay would, so the list does not call it waiting (Sync-ChatqAnsweredJobs)
    if (@(Sync-ChatqAnsweredJobs $jobs)) { $jobs = @(Get-ChatqJobs) }
    $blocks = Get-ChatqBlocks
    $eta = Get-ChatqEta $jobs $blocks
    $width = Get-ChatqWidth
    Write-Host ''
    Write-Host (' ' + (Get-ChatqStatusLine $jobs $blocks)) -ForegroundColor DarkGray
    # The percentages come from each tool's own cache, which is refreshed only
    # when that tool runs. Two ways it then misleads, both of them here today:
    # a lane limited right now cannot be at 0% of its 5 h window - the reading
    # simply predates the limit - and an old reading is not news at all.
    $use = @(Get-ChatqUsage | ForEach-Object {
            $u = $_
            $parts = @($u.Parts)
            foreach ($l in @(Get-ChatqLimitedLabels $blocks $u.Provider)) {
                $parts = @($parts | ForEach-Object { if ($_ -like "$l *") { "$l limited" } else { $_ } })
            }
            $old = Test-ChatqUsageStale $u.AsOfAt
            $pace = @{}
            # at the pace so far, a window that runs out before its reset
            # says when; keyed by the part's text, so a window shown as
            # limited above has none. Not from a stale figure.
            if (-not $old -and $u.AsOfAt -and $u.PSObject.Properties['Windows']) {
                foreach ($w in @($u.Windows)) {
                    $ro = Get-ChatqUsagePace -Label $w.Label -Percent $w.Percent -ResetsAt $w.ResetsAt -AsOf $u.AsOfAt -Limited:$w.Limited
                    if ($ro) { $pace[$w.Text] = " - runs out ~$(Format-ChatqClockTime $ro)" }
                }
            }
            # the time left until each resets; Parts and Windows are in the
            # same order
            $wins = @($u.Windows)
            $i = 0
            $parts = @(foreach ($p in $parts) {
                    $left = Format-ChatqTimeLeft $(if ($i -lt $wins.Count -and $wins[$i]) { $wins[$i].ResetsAt })
                    $i++
                    "$p$(if ($left) { " ($left)" })$($pace[$p])"
                })
            $a = if ($u.AsOf) { " (as of $($u.AsOf)$(if ($old) { ' - stale' }))" } else { '' }
            "$($u.Provider) $($parts -join " $($script:ChatqDot) ")$a"
        })
    if ($use) { Write-Host ('  usage  ' + ($use -join "  $($script:ChatqDot)  ")) -ForegroundColor DarkGray }
    # a provider's status page that names a component chatq runs as not
    # operational, as the overlay's badge has it (Get-ChatqServiceStatus):
    # nothing when all is well, or the overlay does not run or is not asking
    $svc = try { Get-ChatqServiceStatus } catch { $null }
    if ($svc -and $svc.State -eq 'incident') {
        foreach ($it in $svc.Items) {
            $col = switch ($it.Tone) { 'error' { 'Red' } 'dim' { 'DarkGray' } default { 'Yellow' } }
            Write-Host ('  status  ' + $it.Text) -ForegroundColor $col
        }
    }
    # the chats the limit cut off that nothing is queued for, and what
    # auto-continue does about them (src/auto-continue.ps1)
    $cut = @(Get-ChatqCutOffChats $jobs)
    Write-ChatqAutoLine $jobs $cut

    $open = @($jobs | Where-Object { $_.state -in 'queued', 'running', 'needs-input', 'failed' })
    if ($open) {
        $sendW = 16
        $numW = 4
        $rest = [Math]::Max(30, $width - $numW - $sendW - 6)
        $chatW = [int]($rest * 0.42)
        $promptW = $rest - $chatW
        Write-Host ('  ' + (Format-ChatCell '#' $numW) + (Format-ChatCell 'chat' $chatW) + ' ' +
            (Format-ChatCell 'prompt' $promptW) + ' ' + 'sends') -ForegroundColor DarkGray
        foreach ($j in $open) {
            $text = if ($j.kind -eq 'continue') { if (Get-ChatField $j 'auto') { 'continue (auto)' } else { 'continue' } } else { [string](Read-ChatqPrompt $j) }
            $ps = Get-ChatqPromptStats $text
            $when = ConvertTo-ChatqDate $j.chatWhen
            $age = if ($when) { " ($(Get-ChatAge $when))" } else { '' }
            $state = switch ($j.state) {
                'queued' { $eta[$j.id] }
                'running' {
                    $s = ConvertTo-ChatqDate $j.startedAt
                    $a = if ($s) { Get-ChatAge $s } else { 'now' }
                    if ($a -eq 'now') { 'running' } else { "running $a" }
                }
                'needs-input' { 'needs you' }
                'failed' { 'failed' }
            }
            # a run waiting on the phone to allow a call (src/permit.ps1)
            if ($j.state -eq 'running') { $state += Get-ChatqPermitWaitText $j }
            $color = switch ($j.state) { 'needs-input' { 'Yellow' } 'failed' { 'Red' } 'running' { 'Green' } default { 'Gray' } }
            Write-Host ('  ' + (Format-ChatCell "$($j.seq)" $numW)) -NoNewline
            Write-Host ((Format-ChatCell "$($j.title)$age" $chatW) + ' ') -NoNewline -ForegroundColor Cyan
            Write-Host ((Format-ChatCell $ps.First $promptW) + ' ') -NoNewline
            Write-Host $state -ForegroundColor $color
            $pad = ' ' * (2 + $numW + $chatW + 1)
            $long = $ps.Lines -gt 1 -or (Get-ChatCells $ps.First) -gt $promptW
            $nf = @(Get-ChatqAttachments $j).Count
            $ev = [string](Get-ChatField $j 'every')
            # chatq -New -Worktree: its branch once made, else that it will be
            $wtj = Get-ChatField $j 'worktree'
            $wtb = [string](Get-ChatField $wtj 'branch')
            if ($long -or $nf -or $ev -or $wtj) {
                $bits = @()
                if ($long) { $bits += '{0:N0} chars {1} {2} lines' -f $ps.Chars, $script:ChatqDot, $ps.Lines }
                if ($nf) { $bits += "+$nf file$(if ($nf -ne 1) { 's' })" }
                if ($ev) { $bits += Format-ChatqEvery $ev }
                if ($wtj) { $bits += $(if ($wtb) { "branch $wtb" } else { 'in a new worktree' }) }
                Write-Host ($pad + [char]0x21B3 + ' ' + ($bits -join " $($script:ChatqDot) ")) -ForegroundColor DarkGray
            }
            if ($j.state -in 'needs-input', 'failed' -and $j.result.reason) {
                Write-Host ($pad + (Format-ChatCell ([string]$j.result.reason) $promptW -NoPad)) -ForegroundColor DarkGray
            }
        }
    }
    else {
        Write-Host '  nothing queued' -ForegroundColor DarkGray
    }

    if ($cut) {
        $autoSt = Get-ChatqAutoListStates $cut $jobs
        $names = ($cut | Select-Object -First 4 | ForEach-Object {
                $w = if ($_.Why -eq 'overloaded') { '529' } else { 'limit' }
                "$($_.Title) ($w $(if ($_.At) { $_.At.ToString('HH:mm') })$(Get-ChatqAutoListTag $autoSt[[string]$_.Id]))"
            }) -join ', '
        Write-Host "  cut off, nothing queued:  $names" -ForegroundColor Yellow
        Write-Host "    chatq '<title>' -Continue  queues a continue for one" -ForegroundColor DarkGray
    }

    $since = if ($All) { [datetime]::MinValue } else { (Get-Date).AddHours(-24) }
    $done = @($jobs | Where-Object { $_.state -in 'done', 'skipped' -and (ConvertTo-ChatqDate $_.endedAt) -gt $since })
    foreach ($j in $done) {
        $end = ConvertTo-ChatqDate $j.endedAt
        $mark = if ($j.state -eq 'skipped') { '-' } else { [string][char]0x2713 }
        $x = if ($j.result.excerpt) { " $($script:ChatqDot) `"$($j.result.excerpt)`"" } elseif ($j.result.reason) { " $($script:ChatqDot) $($j.result.reason)" } else { '' }
        $wtd = [string](Get-ChatField (Get-ChatField $j 'worktree') 'branch')
        $line = "  $mark #$($j.seq) $($j.title)$(if ($wtd) { " $($script:ChatqDot) branch $wtd" })$x"
        Write-Host ((Format-ChatCell $line ($width - 8) -NoPad) + '  ' + $end.ToString('HH:mm')) -ForegroundColor DarkGray
    }
    Write-Host "  chatq <n> opens prompt n $($script:ChatqDot) chatqlist -Board = live board in VS Code $($script:ChatqDot) chatqlog <n> = what a run did" -ForegroundColor DarkGray
    Write-Host ''
}

function Get-ChatqFence {
    # a code fence longer than any backtick run inside the prompt
    param([string]$Text)
    $max = 2
    foreach ($m in [regex]::Matches($Text, '`+')) { if ($m.Length -gt $max) { $max = $m.Length } }
    return ('`' * ($max + 1))
}

function Write-ChatqBoard {
    # data/queue.md - open it once in VS Code with Ctrl+Shift+V and the preview
    # follows every change the watcher writes. Long prompts fold away.
    try {
        $jobs = @(Get-ChatqJobs)
        $blocks = Get-ChatqBlocks
        $eta = Get-ChatqEta $jobs $blocks
        # a pipe as an entity, not \| - text that already holds \| (grep
        # alternation) would otherwise end up \\| and split the cell
        $e = { param($s) ([string]$s -replace '\|', '&#124;' -replace '[\r\n]+', ' ') }
        $sb = [System.Text.StringBuilder]::new()
        [void]$sb.AppendLine('# chatq')
        [void]$sb.AppendLine()
        [void]$sb.AppendLine((Get-ChatqStatusLine $jobs $blocks) + " $($script:ChatqDot) updated $((Get-Date).ToString('HH:mm:ss'))")
        [void]$sb.AppendLine()
        $open = @($jobs | Where-Object { $_.state -in 'queued', 'running', 'needs-input', 'failed' })
        $recent = @($jobs | Where-Object { $_.state -in 'done', 'skipped' -and (ConvertTo-ChatqDate $_.endedAt) -gt (Get-Date).AddDays(-2) })
        if ($open -or $recent) {
            [void]$sb.AppendLine('| # | chat | state | sends | prompt |')
            [void]$sb.AppendLine('|---|------|-------|-------|--------|')
            foreach ($j in @($open) + @($recent)) {
                $text = if ($j.kind -eq 'continue') { if (Get-ChatField $j 'auto') { 'continue (auto)' } else { 'continue' } } else { [string](Read-ChatqPrompt $j) }
                $ps = Get-ChatqPromptStats $text
                $first = if ($ps.First.Length -gt 60) { $ps.First.Substring(0, 60) + $script:ChatqEllipsis } else { $ps.First }
                $sends = if ($j.state -eq 'queued') { $eta[$j.id] } else { '' }
                if ($j.state -eq 'running') { $sends = (Get-ChatqPermitWaitText $j) -replace "^ $([regex]::Escape($script:ChatqDot)) ", '' }
                [void]$sb.AppendLine("| $($j.seq) | $(& $e $j.title) | $($j.state) | $(& $e $sends) | $(& $e $first) ($('{0:N0}' -f $ps.Chars) chars) |")
            }
            [void]$sb.AppendLine()
            foreach ($j in @($open) + @($recent)) {
                $text = if ($j.kind -eq 'continue') { $script:ChatqContinueText } else { [string](Read-ChatqPrompt $j) }
                $ps = Get-ChatqPromptStats $text
                $mode = if ($j.mode) { $j.mode } else { $j.modeAtQueue }
                [void]$sb.AppendLine("## #$($j.seq) $($script:ChatqDot) $(& $e $j.title)")
                [void]$sb.AppendLine()
                [void]$sb.AppendLine("$($j.provider) $($script:ChatqDot) $mode $($script:ChatqDot) ``$($j.cwd)`` $($script:ChatqDot) $($j.state) $($script:ChatqDot) picked by $($j.rule)")
                [void]$sb.AppendLine()
                if ($j.result -and ($j.result.reason -or $j.result.excerpt)) {
                    if ($j.result.reason) { [void]$sb.AppendLine("> **$($j.result.kind)** $(& $e $j.result.reason)") }
                    if ($j.result.excerpt) { [void]$sb.AppendLine("> $(& $e $j.result.excerpt)") }
                    [void]$sb.AppendLine()
                    [void]$sb.AppendLine("[run log](logs/$($j.id).jsonl)")
                    [void]$sb.AppendLine()
                }
                $f = Get-ChatqFence $text
                $sum = [System.Net.WebUtility]::HtmlEncode($(if ($ps.First.Length -gt 80) { $ps.First.Substring(0, 80) + $script:ChatqEllipsis } else { $ps.First }))
                [void]$sb.AppendLine("<details><summary>$sum $($script:ChatqDot) $('{0:N0}' -f $ps.Chars) chars</summary>")
                [void]$sb.AppendLine()
                [void]$sb.AppendLine("$f" + 'text')
                [void]$sb.AppendLine($text)
                [void]$sb.AppendLine($f)
                [void]$sb.AppendLine()
                [void]$sb.AppendLine('</details>')
                [void]$sb.AppendLine()
            }
        }
        else {
            [void]$sb.AppendLine('_nothing queued_')
        }
        Save-ChatqText $script:ChatqBoardPath $sb.ToString()
    }
    catch {}
}

#endregion
