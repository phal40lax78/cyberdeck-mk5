# tests/sections/alert-channels.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'alert channels'
$topic = 'chatq-test-topic-7f3a'
# chatnotify -Ntfy and -ApiKey offer to pair the phone where the shell can ask:
# never here, or the run would wait on Read-Host
$acAsk = $script:ChatqAskSeam
$script:ChatqAskSeam = $false
$said = (chatnotify -Ntfy $topic 6>&1 | Out-String -Width 400)
$script:ChatqAskSeam = $acAsk
Check 'ntfy is saved, and the topic is never printed whole' ((Get-ChatqConfig).ntfy.topic -and $said -notlike "*$topic*" -and $said -like '*cha...*') $said
Check 'a first ntfy topic with no phone paired, in a shell that cannot ask: the line saying how to pair, once' (([regex]::Matches($said, [regex]::Escape('taps on alerts open nothing until the phone is paired - chatnotify -Pair'))).Count -eq 1) $said
$script:ChatqIdleSeam = 30
$n0 = $script:Ntfys.Count; $t0 = $script:Toasts.Count
$sent = Send-ChatqAlert 'done' 'at the desk' 1
Check 'at the PC: the toast shows, the phone stays quiet' ($script:Toasts.Count -eq $t0 + 1 -and $script:Ntfys.Count -eq $n0 -and -not $sent)
$cvUi = Join-Path $script:ChatqData 'overlay-ui.json'
$cvNow = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
[System.IO.File]::WriteAllText($cvUi, "{`"hud`":true,`"at`":$cvNow}")
$t1 = $script:Toasts.Count
$null = Send-ChatqAlert 'done' 'character view up' 1
$cvSkip = $script:Toasts.Count -eq $t1 -and ($script:ChatqAlertReport -contains 'toast: character view')
[System.IO.File]::WriteAllText($cvUi, "{`"hud`":true,`"at`":$($cvNow - 30000)}")
$null = Send-ChatqAlert 'done' 'character view gone stale' 1
$cvStale = $script:Toasts.Count -eq $t1 + 1
[System.IO.File]::WriteAllText($cvUi, "{`"hud`":false,`"at`":$cvNow}")
$null = Send-ChatqAlert 'done' 'panel view' 1
$cvPanel = $script:Toasts.Count -eq $t1 + 2
Remove-Item -LiteralPath $cvUi -Force
Check 'Character view up: no toast; a stale file or panel view: the toast' ($cvSkip -and $cvStale -and $cvPanel) "skip $cvSkip stale $cvStale panel $cvPanel"
chatnotify -Test *> $null
Check 'chatnotify -Test reaches the phone anyway' ($script:Ntfys.Count -eq $n0 + 1)
$script:ChatqIdleSeam = 99999
$txt = "done $([char]0xC644)$([char]0xB8CC) a & b %PATH%"
$sent = Send-ChatqAlert 'done' $txt 2
$nb = $script:Ntfys[$script:Ntfys.Count - 1].Body | ConvertFrom-Json
Check 'away: ntfy gets JSON - the title, Hangul intact, priority 5' ($sent -and $nb.topic -eq $topic -and $nb.title -eq "$([char]::ConvertFromUtf32(0x2705)) Mk.5 $([char]0xB7) done" -and $nb.message -eq $txt -and $nb.priority -eq 5) ($script:Ntfys[$script:Ntfys.Count - 1].Body)
$aj = [pscustomobject]@{ id = 'a'; seq = 4; sessionId = $null; provider = 'claude'; title = "Release  $([char]0xB178)$([char]0xD2B8)"; state = 'x' }
$null = Send-ChatqAlert 'limited' "$($aj.title) $([char]0xB7) continues at 14:00" 0 -Job $aj
$nb = $script:Ntfys[$script:Ntfys.Count - 1].Body | ConvertFrom-Json
$lk = Get-ChatqAlertLook 'reply' 'new chat queued as #4' $aj
$lu = Get-ChatqAlertLook 'unknown' "$('a' * 90) $([char]0xB7) x" ([pscustomobject]@{ title = ('a' * 90) })
Check "about a chat: its name in the title after the event's mark, the event leading the words, the name not said twice - and never named where the text did not name it" ($nb.title -eq "$([char]0x23F8)$([char]0xFE0F) Release $([char]0xB178)$([char]0xD2B8)" -and
    $nb.message -eq "limited $([char]0xB7) continues at 14:00" -and $lk.Title -eq "$([char]::ConvertFromUtf32(0x1F4AC)) Mk.5 $([char]0xB7) reply" -and $lk.Body -eq 'new chat queued as #4' -and
    $lu.Title -eq (('a' * 59) + [char]0x2026) -and $lu.Body -eq "unknown $([char]0xB7) x") "$($nb.title) | $($nb.message) | $($lk.Title) $($lk.Body) | $($lu.Title)"
# what became of a watcher's alert, on outbox.log; one sent elsewhere writes none
$arLog = Join-Path $script:ChatqLogDir 'outbox.log'
$arRead = { if (Test-Path -LiteralPath $arLog) { @([System.IO.File]::ReadAllLines($arLog, $utf8)) } else { @() } }
$arWas = $env:CHATQ_WATCHER
try {
    $env:CHATQ_WATCHER = $null
    $ar0 = @(& $arRead).Count
    $null = Send-ChatqAlert 'done' 'from a shell' 1
    $ar1 = @(& $arRead).Count
    $env:CHATQ_WATCHER = '1'
    $null = Send-ChatqAlert 'done' "$($aj.title) $([char]0xB7) from the watcher" 1 -Job $aj
    $script:ChatqIdleSeam = 30
    $null = Send-ChatqAlert 'done' "$($aj.title) $([char]0xB7) at the desk" 1 -Job $aj
}
finally { $env:CHATQ_WATCHER = $arWas; $script:ChatqIdleSeam = 99999 }
$arNew = @(@(& $arRead) | Select-Object -Skip $ar1)
Check 'a watcher''s alert leaves its result on outbox.log, sent or left off the phone; one sent from a shell leaves none' ($ar1 -eq $ar0 -and $arNew.Count -eq 2 -and
    $arNew[0] -like '*  done "*Release *" sent - toast: shown, ntfy: sent' -and
    $arNew[1] -like '*  done "*Release *" not sent - toast: shown, phone: skipped - you are at the PC') ($arNew -join ' / ')
$hookOut = Join-Path $sb 'hook.txt'
chatnotify -Command ("Set-Content -LiteralPath '$hookOut' -Encoding UTF8 -Value (`$env:CHATQ_EVENT + '|' + `$env:CHATQ_TEXT + '|' + `$env:CHATQ_PRESENT)") *> $null
$null = Send-ChatqAlert 'needs input' $txt 2
$hk = if (Test-Path -LiteralPath $hookOut) { [System.IO.File]::ReadAllText($hookOut, $utf8).Trim() } else { '' }
Check 'the command gets the alert in its environment, & and %PATH% as they are' ($hk -eq "needs input|$txt|0") $hk
$script:ChatqHookTimeoutSec = 2
chatnotify -Command 'Start-Sleep -Seconds 30' *> $null
# stopped, not waited out: under 20 s. The stop comes on the runner's 5 s
# look, and a busy machine's kill and clean-up add to that; a stop that did
# nothing comes back after the runner's 15 s wait for the exit and 5 s for
# its stderr - 25 s at the least
$t1 = Get-Date
$null = Send-ChatqAlert 'test' 'slow hook' 0
Check 'a command that hangs is stopped' ((@($script:ChatqAlertReport) -join ' ') -like '*stopped after 2 s*' -and ((Get-Date) - $t1).TotalSeconds -lt 20) (@($script:ChatqAlertReport) -join ' ')
$script:ChatqHookTimeoutSec = $null
# the Join page shows a whole push URL, and pasting it is the obvious move
$script:ChatqAskSeam = $false
chatnotify -ApiKey 'https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?apikey=deadbeefcafe1234&deviceId=abc123' *> $null
$script:ChatqAskSeam = $acAsk
$jn = (Get-ChatqConfig).join
Check 'a pasted Join URL gives up its key and device' ((Unprotect-ChatqSecret $jn.apiKey) -eq 'deadbeefcafe1234' -and $jn.device -eq 'abc123') "$($jn.device)"
# up to 5 devices, as -Device a, b or one comma string; a group goes alone
chatnotify -Device ('a' * 32), ('2' * 32), ('A' * 32) *> $null
$dl = (Get-ChatqConfig).join.device
$d6 = Set-ChatqNotifyConfig @{ Device = (1..6 | ForEach-Object { ([string]$_) * 32 }) -join ',' }
$dg = Set-ChatqNotifyConfig @{ Device = @('group.phone', ('3' * 32)) }
$dp = Set-ChatqNotifyConfig @{ ApiKey = "https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?apikey=deadbeefcafe1234&deviceIds=$((1..6 | ForEach-Object { ([string]$_) * 32 }) -join '%2C')" }
Check 'chatnotify -Device takes a list of up to 5, once each in any case; a sixth - typed or in a pasted URL - and a group in a list change nothing' ($dl -eq "$('a' * 32),$('2' * 32)" -and
    $d6.Error -eq 'too many devices' -and $dg.Error -eq 'group in a device list' -and $dp.Error -eq 'too many devices' -and (Get-ChatqConfig).join.device -eq $dl) "$dl | $($d6.Error) | $($dg.Error) | $($dp.Error)"
# pasted bare, PowerShell takes its & before chatnotify runs: Enter quotes it
$bareUrl = 'https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?apikey=dead&deviceId=abc'
$q1 = Get-ChatQuotedUrlLine "chatnotify $bareUrl"
$q2 = Get-ChatQuotedUrlLine "chatnotify '$bareUrl'"
$q3 = Get-ChatQuotedUrlLine "chatfind $bareUrl"
$q4 = Get-ChatQuotedUrlLine "chatqnotify -ApiKey $bareUrl -Test"
Check 'Enter quotes a bare Join URL on chatnotify lines only' ($q1 -eq "chatnotify '$bareUrl'" -and $q2 -eq "chatnotify '$bareUrl'" -and $q3 -eq "chatfind $bareUrl" -and $q4 -eq "chatqnotify -ApiKey '$bareUrl' -Test") "$q1 | $q2 | $q3 | $q4"
chatnotify -Off *> $null
Check 'chatnotify -Off clears the phone and the command' (-not (Get-ChatqConfig).PSObject.Properties['ntfy'] -and -not (Get-ChatqConfig).PSObject.Properties['command'])
# chatqnotify is the old name, and a profile or a habit may still type it
$newSaid = (chatnotify 6>&1 | Out-String -Width 400)
$oldSaid = (chatqnotify 6>&1 | Out-String -Width 400)
Check 'chatqnotify still works, and says what chatnotify says' ($newSaid.Trim() -and $oldSaid -eq $newSaid) $oldSaid
$oldCmd = Get-Command chatqnotify -EA SilentlyContinue
Check 'Get-Command chatqnotify is the alias of chatnotify' ($oldCmd -and $oldCmd.CommandType -eq 'Alias' -and $oldCmd.ResolvedCommand.Name -eq 'chatnotify') "$($oldCmd.CommandType) $($oldCmd.Definition)"
$oldHelp = Get-Help chatqnotify -EA SilentlyContinue
Check 'Get-Help chatqnotify finds the help of chatnotify' ($oldHelp -and $oldHelp.Name -eq 'chatnotify' -and "$($oldHelp.Synopsis)" -like 'Phone alerts through Join*') "$($oldHelp.Name) $($oldHelp.Synopsis)"
$script:ChatqIdleSeam = $null
$idle = try { Get-ChatqIdleSeconds } catch { 'threw' }
$script:ChatqIdleSeam = 99999
Check 'the idle clock reads without an error' ($null -eq $idle -or ($idle -is [double] -and $idle -ge 0)) "$idle"
# away is what lets a window reload by itself, so it is known, never assumed
$script:ChatqIdleSeam = 30
$awayAt = Test-ChatqUserAway $null
$script:ChatqIdleSeam = 99999
$awayGone = Test-ChatqUserAway $null
$awayZero = Test-ChatqUserAway ([pscustomobject]@{ quietMinutes = 0 })
$origIdle = ${function:Get-ChatqIdleSeconds}
${function:Get-ChatqIdleSeconds} = { $null }
$awayBlind = Test-ChatqUserAway $null
${function:Get-ChatqIdleSeconds} = $origIdle
Check 'away only when known: not at the PC, not with quietMinutes 0, not on a clock that cannot be read' (-not $awayAt -and -not $awayZero -and $awayGone -and -not $awayBlind) "$awayAt $awayZero $awayGone $awayBlind"
# phoneWhilePresent opens the phone gates at the PC, never the reload's
$script:ChatqIdleSeam = 30
$pwp = [pscustomobject]@{ quietMinutes = 1; phoneWhilePresent = $true }
$pwpAway = Test-ChatqUserAway $pwp
$pwpPhone = Test-ChatqPhoneAway $pwp
$pwpPresent = Test-ChatqUserPresent $pwp
$pwpOff = Test-ChatqPhoneAway ([pscustomobject]@{ quietMinutes = 1 })
$script:ChatqIdleSeam = 99999
Check 'phoneWhilePresent: the phone is sent to at the PC, a reload still waits for away' (-not $pwpAway -and $pwpPhone -and -not $pwpPresent -and -not $pwpOff) "$pwpAway $pwpPhone $pwpPresent $pwpOff"
# the phone alert's footer: usage turned to what is left, and the queue
$ftUsage = ${function:Get-ChatqUsage}
$ftCounts = ${function:Get-ChatqChatCounts}
$ftBlocksFn = ${function:Get-ChatqBlocks}
$ftSeam = $script:ChatqFooterSeam
$script:ChatqFooterSeam = $null
try {
    # Codex at 0% everywhere is not in use: left out
    $ftBlocks = @{}
    ${function:Get-ChatqBlocks} = { $ftBlocks }
    $ftWin = { param($l, $p, $m) [pscustomobject]@{ Label = $l; Text = "$l $p%"; ResetsAt = $(if ($m) { (Get-Date).AddMinutes($m - 0.5) }) } }
    ${function:Get-ChatqUsage} = { @([pscustomobject]@{ Provider = 'Claude'; AsOf = '12:00'; AsOfAt = (Get-Date).AddMinutes(-$ftAge)
                Windows = @((& $ftWin '5h' 42 130), (& $ftWin 'week' 18 4590), (& $ftWin 'Opus week' 5 0)) },
            [pscustomobject]@{ Provider = 'Codex'; AsOf = '12:00'; AsOfAt = (Get-Date); Windows = @((& $ftWin '5h' 0 25), (& $ftWin 'week' 0 0)) }) }
    ${function:Get-ChatqChatCounts} = { [pscustomobject]@{ busy = 1; waiting = 1 } }
    $ftAge = 2
    $ftBoth = Get-ChatqAlertFooter
    # as Status has it: limited for a window the queue waits out, a provider
    # at 0% from before it too, and when an old figure was read
    $ftAge = 11
    $ftBlocks = @{ claude = [pscustomobject]@{ Until = (Get-Date).AddDays(3); Type = 'weekly_all' }; codex = [pscustomobject]@{ Until = (Get-Date).AddMinutes(25); Type = 'five_hour' } }
    $ftHeld = Get-ChatqAlertFooter
    ${function:Get-ChatqUsage} = { throw 'no usage' }
    ${function:Get-ChatqChatCounts} = { [pscustomobject]@{ busy = 0; waiting = 0 } }
    $ftNone = Get-ChatqAlertFooter
}
finally { ${function:Get-ChatqUsage} = $ftUsage; ${function:Get-ChatqChatCounts} = $ftCounts; ${function:Get-ChatqBlocks} = $ftBlocksFn; $script:ChatqFooterSeam = $ftSeam }
$ftWant = "Claude 5h 42% (2h10m), week 18% (3d4h), Opus week 5% $($script:ChatqDot) 1 working, 1 waiting"
Check 'the phone alert footer: how much of each window is used, the time left until it resets, and the chats at work; a provider at 0% and usage unread are left out' ($ftBoth -eq $ftWant -and $ftNone -eq '0 working') "[$ftBoth] [$ftNone]"
Check 'the phone alert footer: limited for a window the queue waits out, and when a figure 10 minutes old was read, as Status says them' (
    $ftHeld -eq "Claude 5h 42% (2h10m), week limited (3d4h), Opus week 5%, as of 12:00 $($script:ChatqDot) Codex 5h limited (25m), week 0% $($script:ChatqDot) 1 working, 1 waiting") "[$ftHeld]"
# The footer's chats are the overlay's: its snapshot's counts while fresh,
# else the registry with each chat's background work - a chat idle to Claude
# with a background shell running is working, as on the panel (the push once
# said 1 working where the panel showed 3)
$ftPath = $script:ChatOverlayPath
$ftFns = @{}
foreach ($n in 'Read-ChatqSessionRegistry', 'Test-ChatqSessionAlive', 'Update-ChatOverlayText', 'Update-ChatOverlayBackground') { $ftFns[$n] = (Get-Item "function:$n").ScriptBlock }
try {
    $script:ChatOverlayPath = Join-Path $sb 'footer-overlay.json'
    $ftNowMs = [DateTimeOffset]::new((Get-Date)).ToUnixTimeMilliseconds()
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (@{ schema = 1; at = $ftNowMs; counts = @{ busy = 3; waiting = 2 } } | ConvertTo-Json -Compress))
    $ftSnap = Get-ChatqChatCounts
    # a: busy; b: busy in one window, waiting in another - waiting; c: idle
    # to Claude with a background shell - working; d: busy but a print run;
    # e: idle
    ${function:Read-ChatqSessionRegistry} = {
        @([pscustomobject]@{ SessionId = 'a'; Status = 'busy'; Kind = 'interactive'; Pid = 1 },
            [pscustomobject]@{ SessionId = 'b'; Status = 'busy'; Kind = 'interactive'; Pid = 2 },
            [pscustomobject]@{ SessionId = 'b'; Status = 'waiting'; Kind = 'interactive'; Pid = 3 },
            [pscustomobject]@{ SessionId = 'c'; Status = 'idle'; Kind = 'interactive'; Pid = 4 },
            [pscustomobject]@{ SessionId = 'd'; Status = 'busy'; Kind = 'print'; Pid = 5 },
            [pscustomobject]@{ SessionId = 'e'; Status = 'idle'; Kind = 'interactive'; Pid = 6 })
    }
    ${function:Test-ChatqSessionAlive} = { $true }
    ${function:Update-ChatOverlayText} = { }
    ${function:Update-ChatOverlayBackground} = { @{ c = [pscustomobject]@{ Count = 1; Workflows = 0; Agents = 0; Shells = 1 } } }
    # the snapshot 5 minutes old: the overlay is not running
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (@{ schema = 1; at = $ftNowMs - 300000; counts = @{ busy = 3; waiting = 2 } } | ConvertTo-Json -Compress))
    $ftScan = Get-ChatqChatCounts
}
finally {
    foreach ($n in $ftFns.Keys) { Set-Item "function:$n" $ftFns[$n] }
    Remove-Item -LiteralPath $script:ChatOverlayPath -EA SilentlyContinue
    $script:ChatOverlayPath = $ftPath
}
Check 'the footer counts chats as the overlay does: its fresh snapshot, else background work counts as working' ($ftSnap.busy -eq 3 -and $ftSnap.waiting -eq 2 -and $ftScan.busy -eq 2 -and $ftScan.waiting -eq 1) "snap $($ftSnap.busy)/$($ftSnap.waiting) scan $($ftScan.busy)/$($ftScan.waiting)"
# ... and on the reply page too, as s=, kept when the link is made again
$ftLink = Get-ChatqReplyLink ([pscustomobject]@{ Page = 'https://x.test/reply.html' }) 'abcdefghij' 'done' $null -Status $ftWant
Check 'the reply link carries the footer as s=' ($ftLink -match '&s=([^&]+)$' -and [Uri]::UnescapeDataString($Matches[1]) -eq $ftWant) $ftLink
# the title is the page's heading: whole up to 60 characters, marked when cut
$tlRc = [pscustomobject]@{ Page = 'https://x.test/reply.html' }
$tlShort = Get-ChatqReplyLink $tlRc 'abcdefghij' 'done' ([pscustomobject]@{ title = 'Pushface command hrm convention'; seq = 3 })
$tlLong = Get-ChatqReplyLink $tlRc 'abcdefghij' 'done' ([pscustomobject]@{ title = ('x' * 70); seq = 3 })
$tlC = { param($l) if ($l -match '[#&]c=([^&]*)') { [Uri]::UnescapeDataString($Matches[1]) } }
Check 'the reply link carries the whole title up to 60 characters, a longer one cut with an ellipsis' ((& $tlC $tlShort) -ceq 'Pushface command hrm convention' -and
    (& $tlC $tlLong) -ceq (('x' * 59) + $script:ChatqEllipsis)) "$(& $tlC $tlShort) | $(& $tlC $tlLong)"
# no key to make the pick tag from (a Rc with only a page): the link has no i=
# and is what it was before several PCs could share a phone, byte for byte
Check 'a link made with no key has no i=, and is as it always was' ($tlShort -ceq 'https://x.test/reply.html#v=2&a=abcdefghij&e=done&n=3&c=Pushface%20command%20hrm%20convention&p=&j=&x=1' -and
    $tlShort -notmatch '[#&]i=' -and $tlLong -notmatch '[#&]i=' -and $ftLink -notmatch '[#&]i=') "$tlShort | $ftLink"
# ... and with one, i= sits right after a= and the rest is unchanged
$tlKeyed = Get-ChatqReplyLink ([pscustomobject]@{ Page = 'https://x.test/reply.html'; Master = [byte[]](1..32) }) 'abcdefghij' 'done' ([pscustomobject]@{ title = 'Pushface command hrm convention'; seq = 3 })
$tlTag = Get-ChatqPickTag ([byte[]](1..32)) 'abcdefghij'
Check 'a link made with a key has i= right after a=, the rest as without it' ($tlTag -cmatch '^[a-z2-7]{8}$' -and $tlKeyed -ceq $tlShort.Replace('&a=abcdefghij&', "&a=abcdefghij&i=$tlTag&")) $tlKeyed
