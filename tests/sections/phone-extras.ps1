# tests/sections/phone-extras.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.
#
# The phone's four smaller features (src/phone-extras.ps1):
# usage heads-ups and Send now, quiet hours and
# their summary, the line Join reads aloud, and the setup window's controls
# for them. The page's text= prefill is tests/reply-page-check.js's. Join
# pushes land in a seam of this section's, the clock quiet hours read is
# moved by $script:ChatqClockSeam, and nothing reaches a network or a real
# watcher. Everything changed is put back at the end.

Section 'phone extras'
$xCfgWas = Read-TestFile $script:ChatqConfigPath
$xWas = @{ Join = $script:ChatqJoinSeam; Idle = $script:ChatqIdleSeam; Send = $script:ChatqLiveSendSeam; Spawn = $script:ChatqSpawn; Poll = $script:ChatqReplyPollSeam
    Jobs = ${function:Get-ChatqJobs}; Probe = ${function:Invoke-ChatqProbe}; Summary = ${function:Send-ChatqHeldSummary}; Fg = $script:ChatqForeground }
$script:ChatqIdleSeam = 99999
$script:ChatqForeground = $false
$script:ChatqSpawn = { $true }
$script:XJoins = [System.Collections.Generic.List[string]]::new()
$script:XJoinErr = $null
$script:ChatqJoinSeam = { param($u) $script:XJoins.Add($u); $script:XJoinErr }
$script:XSent = [System.Collections.Generic.List[object]]::new()
$script:ChatqLiveSendSeam = { param($a) $script:XSent.Add($a) }
$xLast = { if ($script:XJoins.Count) { Get-JoinPush $script:XJoins[$script:XJoins.Count - 1] } else { [pscustomobject]@{ Url = ''; Q = @{}; F = @{} } } }
$xClean = {
    foreach ($p in $script:ChatqUsageAlertPath, $script:ChatqHeldPath, $script:ChatqReplyPath, $script:ChatqWakePath) { Remove-Item -LiteralPath $p -Force -EA SilentlyContinue }
    Remove-Item -Path (Join-Path $script:ChatqData 'held-*.sending') -Force -EA SilentlyContinue
}
& $xClean
$script:ChatqUsageSent = @{}; $script:ChatqPhoneWakeAt = $null; $script:ChatqSummaryTriedAt = $null; $script:ChatqSoonTriedAt = $null; $script:ChatqClockSeam = $null
# Join set up, and a phone paired as the page would have it: a key in
# config.json and replies on, so alerts carry links
$null = Set-ChatqNotifyConfig @{ ApiKey = '0123456789abcdef0123456789abcdef'; Device = 'group.phone'; Events = 'all' }
$xD = New-ChatqRandomBytes 32
$xc = Get-ChatqConfig
Set-ChatqProp $xc 'reply' ([pscustomobject]@{ on = $true; topic = [pscustomobject](Protect-ChatqSecret 'chatq-extrastopicextrastopic'); key = [pscustomobject](Protect-ChatqSecret (ConvertTo-ChatqB64Url $xD)) })
Save-ChatqJson $script:ChatqConfigPath $xc
Check 'extras: a phone paired for these checks, and usage is a phone event' ((Get-ChatqReplyConfig).Links -and $script:ChatqPhoneEvents -contains 'usage' -and
    (Test-ChatqPhoneEvent (Get-ChatqConfig) 'summary')) ($script:ChatqPhoneEvents -join ',')

# --- usage heads-ups: the config ------------------------------------------------
$xT = @(
    ((ConvertTo-ChatqUsageThresholds '75,90') -join ','), ((ConvertTo-ChatqUsageThresholds @(90, '75')) -join ','), ((ConvertTo-ChatqUsageThresholds ' 90 ') -join ',')
)
$xTBad = @('0', '100', 'x', '1,2,3,4', '', '9.5', '-5' | Where-Object { $null -ne (ConvertTo-ChatqUsageThresholds $_) })
Check 'usage thresholds: one to three whole percents from 1 to 99, ascending; anything else none' (($xT -join ' ') -eq '75,90 75,90 90' -and -not $xTBad.Count) "$($xT -join ' ') / bad let by: $($xTBad -join ',')"
$xuc = Get-ChatqUsageAlertConfig ([pscustomobject]@{})
$xucBad = Get-ChatqUsageAlertConfig ([pscustomobject]@{ usage = [pscustomobject]@{ alerts = 'yes'; at = @(0, 150); reset = $false; soonMinutes = 'x' } })
Check 'usage config: no block is every default; bad values fall back to theirs' ($xuc.Alerts -and ($xuc.At -join ',') -eq '90' -and $xuc.Reset -and $xuc.SoonMinutes -eq 10 -and
    $xucBad.Alerts -and ($xucBad.At -join ',') -eq '90' -and -not $xucBad.Reset -and $xucBad.SoonMinutes -eq 10) "$($xucBad | ConvertTo-Json -Compress)"
$xocNone = Get-ChatOverlayConfig ([pscustomobject]@{})
$xocTwo = Get-ChatOverlayConfig ([pscustomobject]@{ usage = [pscustomobject]@{ at = '90, 60' } })
$xocBad = Get-ChatOverlayConfig ([pscustomobject]@{ usage = [pscustomobject]@{ at = @(0, 150) } })
$xocJson = ($xocTwo, $xocNone | ForEach-Object { ($_ | ConvertTo-Json -Compress) -replace '^.*("usageAt":[^}]*)\}$', '$1' }) -join ' '
Check 'the overlay config carries usage.at as a list (usageAt, last): the character''s u75/u90 lines follow it, 90 by default or when bad' ((@($xocNone.usageAt) -join ',') -eq '90' -and
    (@($xocTwo.usageAt) -join ',') -eq '60,90' -and (@($xocBad.usageAt) -join ',') -eq '90' -and @($xocTwo.PSObject.Properties.Name)[-1] -eq 'usageAt' -and
    $xocJson -eq '"usageAt":[60,90] "usageAt":[90]') $xocJson
$xr = Set-ChatqNotifyConfig @{ UsageAt = '75,90' }
$xSaved =@((Get-ChatqConfig).usage.at) -join ','
$xBadSaves = foreach ($v in '0', '100', 'x', '75,80,85,90') {
    $was = [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8)
    $b = Set-ChatqNotifyConfig @{ UsageAt = $v }
    if (-not $b.Error -or [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8) -ne $was -or -not (@($b.Messages | Where-Object { $_.Text -eq 'usage thresholds: up to three whole percents from 1 to 99' }).Count)) { $v }
}
Check 'Set-ChatqNotifyConfig UsageAt: 75,90 saved as [75, 90] and said; 0, 100, x or four values refused with nothing saved' ($xSaved -eq '75,90' -and
    -not $xr.Error -and @($xr.Messages | Where-Object { $_.Text -eq 'usage heads-ups at 75%, 90% of a 5-hour or weekly window' }).Count -and -not @($xBadSaves).Count) "$xSaved / $(@($xBadSaves) -join ',') / $(($xr.Messages | ForEach-Object Text) -join ' | ')"
$xr2 = Set-ChatqNotifyConfig @{ UsageAlerts = 'off'; UsageReset = 'off' }
$xr3 = Set-ChatqNotifyConfig @{ UsageAlerts = 'on'; UsageReset = 'on'; UsageAt = '90' }
Check 'UsageAlerts and UsageReset: off and on again, each said' (@($xr2.Messages | ForEach-Object Text) -contains 'usage heads-ups off' -and @($xr2.Messages | ForEach-Object Text) -contains 'resets: no alerts' -and
    @($xr3.Messages | ForEach-Object Text) -contains 'resets: an alert 10 min before one with prompts queued, and when it happens' -and (Get-ChatqUsageAlertConfig (Get-ChatqConfig)).Alerts) (($xr2.Messages + $xr3.Messages | ForEach-Object Text) -join ' | ')

# --- usage heads-ups: the overlay's thresholds -----------------------------------
$xNow = Get-Date
$xReset1 = $xNow.AddHours(2)
$xUse = {
    param([int]$P, [datetime]$Reset, [string]$Label = '5h', [string]$Prov = 'Claude', [double]$AgoMin = 1, [switch]$Stale, [switch]$Limited, [switch]$NoReset)
    , @([pscustomobject]@{ provider = $Prov; source = 'live'; at = (& $raMs $xNow.AddMinutes(-$AgoMin)); stale = [bool]$Stale; status = $null
            windows = @([pscustomobject]@{ label = $Label; percent = $P; resetsAt = $(if ($NoReset) { $null } else { & $raMs $Reset }); severity = 'normal'; limited = [bool]$Limited }) })
}
$xCtx = { @{ ClaudeHome = $claudeHome } }
$xRun = {
    # one overlay pass's threshold look, with a context of its own; the alerts it handed on
    param($Usage, [object[]]$Jobs = @(), $Ctx = $null)
    if (-not $Ctx) { $Ctx = & $xCtx }
    $n0 = $script:XSent.Count
    Update-ChatqUsageAlerts $Ctx $Usage $Jobs $xNow
    , @($script:XSent | Select-Object -Skip $n0)
}
$u89 = & $xRun (& $xUse 89 $xReset1)
$u90 = & $xRun (& $xUse 90 $xReset1) @([pscustomobject]@{ state = 'queued'; provider = 'claude' }, [pscustomobject]@{ state = 'queued'; provider = 'codex' })
$u91 = & $xRun (& $xUse 91 $xReset1)
$xWant = "Claude 5h at 90% $([char]0xB7) resets $(Format-ChatqClockTime $xReset1 $xNow) $([char]0xB7) 1 queued"
Check 'usage heads-up: 89% nothing; 90% one usage alert - kind threshold, priority 0, reset time, and the queue for that provider; 91% nothing more' ($u89.Count -eq 0 -and
    $u90.Count -eq 1 -and $u90[0].event -eq 'usage' -and $u90[0].kind -eq 'threshold' -and $u90[0].priority -eq 0 -and $u90[0].text -eq $xWant -and -not $u90[0].sessionId -and
    $u91.Count -eq 0) "$($u89.Count)/$($u90.Count)/$($u91.Count): $($u90[0].text) vs $xWant"
$null = Set-ChatqNotifyConfig @{ UsageAt = '75, 90' }
$xReset2 = $xNow.AddHours(3)
$u95 = & $xRun (& $xUse 95 $xReset2)
$xKeys = @((Get-ChatqUsageAlertState).Keys | Where-Object { $_ -like "t|Claude|*|5h|*|$(Get-ChatqEpochMinutes $xReset2)" } | Sort-Object)
Check 'two thresholds crossed at once: one alert saying 95%, and both recorded' ($u95.Count -eq 1 -and $u95[0].text -like 'Claude 5h at 95%*' -and $xKeys.Count -eq 2) "$($u95.Count) / $($xKeys -join ' ')"
$uNew = & $xRun (& $xUse 90 $xNow.AddHours(4))
Check 'a new window (a new resetsAt) at 90%: one more' ($uNew.Count -eq 1) "$($uNew.Count)"
$xNone = @(
    (& $xRun (& $xUse 96 $xNow.AddHours(5) -Stale)).Count
    (& $xRun (& $xUse 96 $xNow.AddHours(5) -AgoMin 31)).Count
    (& $xRun (& $xUse 96 $xNow.AddHours(5) -Limited)).Count
    (& $xRun (& $xUse 100 $xNow.AddHours(5))).Count
    (& $xRun (& $xUse 96 $xNow.AddHours(5) -Prov 'Copilot' -Label 'premium')).Count
    (& $xRun (& $xUse 96 $xNow.AddHours(5) -Label 'month')).Count
)
Check 'no heads-up for a stale figure, one 31 minutes old, a limited window, 100%, Copilot or a month' (($xNone -join ',') -eq '0,0,0,0,0,0') ($xNone -join ',')
$uWeek = & $xRun (& $xUse 91 $xNow.AddDays(3) -Label 'Fable week' -Prov 'Codex')
$uX = & $xRun (& $xUse 92 $xNow -NoReset -Label 'week')
$uX2 = & $xRun (& $xUse 93 $xNow -NoReset -Label 'week')
Check 'one model''s week and Codex count; a window with no reset time goes once' ($uWeek.Count -eq 1 -and $uWeek[0].text -like 'Codex Fable week at 91%*' -and
    $uX.Count -eq 1 -and $uX[0].text -eq 'Claude week at 92%' -and $uX2.Count -eq 0) "$($uWeek.Count) $($uX.Count) $($uX2.Count) $($uX[0].text)"
$uAgy = & $xRun (& $xUse 91 $xNow.AddDays(3) -Label 'week' -Prov 'Antigravity') @([pscustomobject]@{ state = 'queued'; provider = 'antigravity' })
Check 'Antigravity''s week counts, with its own queue' ($uAgy.Count -eq 1 -and $uAgy[0].text -like 'Antigravity week at 91% * 1 queued') "$($uAgy.Count) $($uAgy[0].text)"
$null = Set-ChatqNotifyConfig @{ UsageAlerts = 'off' }
New-ChatqDir $script:ChatqData
$xLk = [System.IO.File]::Open($script:ChatqUsageAlertLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { $t0 = Get-Date; $uOff = & $xRun (& $xUse 97 $xNow.AddHours(6)); $tOff = ((Get-Date) - $t0).TotalSeconds }
finally { $xLk.Dispose() }
$null = Set-ChatqNotifyConfig @{ UsageAlerts = 'on' }
Check 'usage.alerts off: nothing, and the lock is not even asked for' ($uOff.Count -eq 0 -and $tOff -lt 2) "$($uOff.Count) in $tOff s"
$xc2 = & $xCtx
$null = & $xRun (& $xUse 97 $xNow.AddHours(7)) @() $xc2
$xLk = [System.IO.File]::Open($script:ChatqUsageAlertLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { $t0 = Get-Date; $uMem = & $xRun (& $xUse 97 $xNow.AddHours(7)) @() $xc2; $tMem = ((Get-Date) - $t0).TotalSeconds }
finally { $xLk.Dispose() }
Check 'a figure that stays over its threshold does not take the lock again on the next pass' ($uMem.Count -eq 0 -and $tMem -lt 2) "$($uMem.Count) in $tMem s"

# --- the dedup file ---------------------------------------------------------------
$xLk = [System.IO.File]::Open($script:ChatqUsageAlertLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { $threw = try { $null = Use-ChatqUsageAlertState { param($st) $st['k'] = 'x' }; $false } catch { $_.Exception.Message -like '*usage-alerts.lock is held*' } }
finally { $xLk.Dispose() }
$xOldReset = Get-ChatqEpochMinutes $xNow.AddDays(-2)
$xFreshReset = Get-ChatqEpochMinutes $xNow.AddHours(1)
$xSt = [ordered]@{
    "t|Claude||5h|90|$xOldReset" = $xNow.AddDays(-2).ToUniversalTime().ToString('o')
    't|Claude||5h|90|x' = $xNow.AddHours(-6).ToUniversalTime().ToString('o')
    't|Claude||week|90|x' = $xNow.AddHours(-6).ToUniversalTime().ToString('o')
    "s|claude|$xFreshReset" = $xNow.ToUniversalTime().ToString('o')
}
Save-ChatqJson $script:ChatqUsageAlertPath $xSt
$null = Use-ChatqUsageAlertState { param($st) } $xNow
$xAfter = Get-ChatqUsageAlertState
$xMany = [ordered]@{}
for ($i = 0; $i -lt 250; $i++) { $xMany["s|lane$i|$xFreshReset"] = $xNow.AddMinutes(-250 + $i).ToUniversalTime().ToString('o') }
Save-ChatqJson $script:ChatqUsageAlertPath $xMany
$null = Use-ChatqUsageAlertState { param($st) } $xNow
$xAfterMany = Get-ChatqUsageAlertState
Check 'the dedup file: a held lock throws; a reset a day gone and a 5h key with no reset 6 h old are pruned, a week one kept; 250 keys -> the newest 200' ($threw -and
    -not $xAfter.ContainsKey("t|Claude||5h|90|$xOldReset") -and -not $xAfter.ContainsKey('t|Claude||5h|90|x') -and $xAfter.ContainsKey('t|Claude||week|90|x') -and
    $xAfter.ContainsKey("s|claude|$xFreshReset") -and $xAfterMany.Count -eq 200 -and -not $xAfterMany.ContainsKey("s|lane0|$xFreshReset") -and $xAfterMany.ContainsKey("s|lane249|$xFreshReset")) "threw $threw, $(@($xAfter.Keys) -join ' '), $($xAfterMany.Count)"
Remove-Item -LiteralPath $script:ChatqUsageAlertPath -Force -EA SilentlyContinue

# --- the watcher: soon, and reset -------------------------------------------------
$xBlock = { param([double]$UntilMin, [double]$SinceMin, [string]$Type = 'five_hour') [pscustomobject]@{ Until = $xNow.AddMinutes($UntilMin); Type = $Type; Source = 'run'; At = $xNow.AddMinutes(-$SinceMin) } }
$xQ = { param([int]$N, [string]$Prov = 'claude') , @(1..$N | ForEach-Object { [pscustomobject]@{ id = "xq$_"; seq = 40 + $_; state = 'queued'; provider = $Prov; home = $null; notBefore = $null } }) }
$xSoon = {
    param($Block, [object[]]$Queued)
    $W = New-ChatqWatchState
    $W.blocked['claude'] = $Block
    $n0 = $script:XJoins.Count
    $next = Send-ChatqUsageSoon $W $Queued $xNow
    [pscustomobject]@{ Next = $next; Joins = @($script:XJoins | Select-Object -Skip $n0) }
}
$s1 = & $xSoon (& $xBlock 9 120) (& $xQ 2)
$s1j = if ($s1.Joins.Count) { Get-JoinPush $s1.Joins[0] } else { $null }
$s1e = if ($s1j) { (Get-ChatqReplyState).alerts[$s1j.F['a']] } else { $null }
Check 'soon: a lane blocked 2 h, the reset 9 min off, 2 queued - one usage alert, jobless with w=1, and the registry says soon' ($s1.Joins.Count -eq 1 -and
    $s1j.Q['title'] -eq "$([char]::ConvertFromUtf32(0x1F4CA)) Mk.5 $([char]0xB7) usage" -and $s1j.Q['text'] -eq "Claude resets $(Format-ChatqClockTime $xNow.AddMinutes(9) $xNow) $([char]0xB7) 2 queued $([char]0xB7) they go then, one at a time" -and
    $s1j.F['x'] -eq '1' -and $s1j.F['w'] -eq '1' -and $s1j.F['e'] -eq 'usage' -and $s1e -and $s1e['usage'] -eq 'soon' -and $s1j.Q['priority'] -eq '0') "$($s1.Joins.Count) $($s1j.Url)"
$xSoonAid = if ($s1j) { $s1j.F['a'] } else { $null }
$s2 = & $xSoon (& $xBlock 9 120) (& $xQ 2)
$s3 = & $xSoon (& $xBlock 8 20) (& $xQ 2)
$s4 = & $xSoon (& $xBlock 8 7) (& $xQ 2)
$s5 = & $xSoon (& $xBlock 8.5 120) @()
$s6 = & $xSoon (& $xBlock 8.4 120 'probe failed') (& $xQ 2)
$xHeld = & $xQ 1; $xHeld[0].notBefore = $xNow.AddHours(1).ToUniversalTime().ToString('o')
$s7 = & $xSoon (& $xBlock 8.3 120) $xHeld
Check 'no soon alert twice for one reset, nor for a wait of 20 min, the 15-min guess, nothing queued, a failed probe, or a job held past the reset by its own -At' (
    $s2.Joins.Count + $s3.Joins.Count + $s4.Joins.Count + $s5.Joins.Count + $s6.Joins.Count + $s7.Joins.Count -eq 0) "$($s2.Joins.Count)$($s3.Joins.Count)$($s4.Joins.Count)$($s5.Joins.Count)$($s6.Joins.Count)$($s7.Joins.Count)"
# N jobs side by side (state.json's slots): how they go, by chats - none queued of a
# session is a chat of its own, two of one are one
$xSoonN = {
    param($Block, [object[]]$Queued, [int]$Slots)
    $W = New-ChatqWatchState
    $W.blocked['claude'] = $Block
    $n0 = $script:XJoins.Count
    $null = Send-ChatqUsageSoon $W $Queued $xNow -Slots $Slots
    $j = @($script:XJoins | Select-Object -Skip $n0) | Select-Object -First 1
    if ($j) { (Get-JoinPush $j).Q['text'] -replace '^.*\u00B7 ', '' } else { $null }
}
$xSess = { param([string[]]$Sids) , @(1..$Sids.Count | ForEach-Object { [pscustomobject]@{ id = "xs$_"; seq = 60 + $_; state = 'queued'; provider = 'claude'; home = $null; notBefore = $null; sessionId = $Sids[$_ - 1] } }) }
$sn1 = & $xSoonN (& $xBlock 1 120) (& $xSess 'a', 'b', 'c') 3
$sn2 = & $xSoonN (& $xBlock 2 120) (& $xSess 'a', 'b', 'c', 'd', 'e') 3
$sn3 = & $xSoonN (& $xBlock 3 120) (& $xSess 'a', 'A') 3
$sn4 = & $xSoonN (& $xBlock 4 120) (& $xQ 2) 2
$sn5 = & $xSoonN (& $xBlock 5 120) (& $xSess 'a') 3
$sn6 = & $xSoonN (& $xBlock 10 120) (& $xSess 'a', 'b') 1
Check 'soon with slots: 3 chats at 3 are 3 at once, 5 at 3 are 3 at a time, one chat twice is one at a time, two with no session at 2 are 2 at once, one job goes then, one slot is one at a time' (
    $sn1 -eq 'they go then, 3 at once' -and $sn2 -eq 'they go then, 3 at a time' -and $sn3 -eq 'they go then, one at a time' -and $sn4 -eq 'they go then, 2 at once' -and
    $sn5 -eq 'it goes then' -and $sn6 -eq 'they go then, one at a time') "$sn1 | $sn2 | $sn3 | $sn4 | $sn5 | $sn6"
$s8 = & $xSoon (& $xBlock 60 180) (& $xQ 1)
Check 'a reset an hour off: nothing yet, and the loop is told to wake 10 min before it' ($s8.Joins.Count -eq 0 -and $s8.Next -and [Math]::Abs(($s8.Next - $xNow.AddMinutes(50)).TotalSeconds) -lt 1) "$($s8.Next)"
$null = Set-ChatqNotifyConfig @{ UsageReset = 'off' }
$s9 = & $xSoon (& $xBlock 7 120) (& $xQ 2)
$null = Set-ChatqNotifyConfig @{ UsageReset = 'on' }
Check 'usage.reset off: no soon alert' ($s9.Joins.Count -eq 0)
# a record that cannot be taken (the lock held) is tried again 5 minutes later, not on every pass
$script:ChatqSoonTriedAt = $null
$xLk = [System.IO.File]::Open($script:ChatqUsageAlertLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { $s10 = & $xSoon (& $xBlock 6 120) (& $xQ 2) }
finally { $xLk.Dispose() }
$s10t = $script:ChatqSoonTriedAt
$s11 = & $xSoon (& $xBlock 6 120) (& $xQ 2)
$script:ChatqSoonTriedAt = $xNow.AddMinutes(-5)
$s12 = & $xSoon (& $xBlock 6 120) (& $xQ 2)
$script:ChatqSoonTriedAt = $null
Check 'soon: a lock held fails the try and sends nothing; the next pass inside 5 min tries nothing, wakes the loop for their end; at 5 min it goes' ($s10.Joins.Count -eq 0 -and
    $s10t -and [Math]::Abs(($s10t - $xNow).TotalSeconds) -lt 1 -and $s11.Joins.Count -eq 0 -and $s11.Next -and [Math]::Abs(($s11.Next - $xNow.AddMinutes(5)).TotalSeconds) -lt 1 -and
    $s12.Joins.Count -eq 1) "$($s10.Joins.Count) $s10t $($s11.Joins.Count) $($s11.Next) $($s12.Joins.Count)"
# a block's start survives a watcher handing over
$Wh = New-ChatqWatchState
$Wh.blocked['claude'] = & $xBlock 90 120
$Wh.handoff = $true
$xStateWas = Read-TestFile $script:ChatqStatePath
Save-ChatqWatchState $Wh
$Wr = New-ChatqWatchState
$null = Restore-ChatqWatchState $Wr
Restore-TestFile $script:ChatqStatePath $xStateWas
Check 'when a lane was blocked is saved and restored with the block' ($Wr.blocked['claude'] -and $Wr.blocked['claude'].At -and
    [Math]::Abs(($Wr.blocked['claude'].At - $xNow.AddMinutes(-120)).TotalSeconds) -lt 2) "$($Wr.blocked['claude'] | ConvertTo-Json -Compress)"

$script:XJobs = @()
${function:Get-ChatqJobs} = { $script:XJobs }
try {
    $xJob = [pscustomobject]@{ id = 'xq1'; seq = 12; state = 'queued'; provider = 'claude'; home = $null }
    $script:XJobs = & $xQ 3
    $n0 = $script:XJoins.Count
    $r1 = Send-ChatqUsageReset $null $xJob (& $xBlock -1 200) $xNow
    $rj = & $xLast
    $r2 = Send-ChatqUsageReset $null $xJob (& $xBlock -1 200) $xNow
    $script:XJobs = & $xQ 1
    $r3 = Send-ChatqUsageReset $null $xJob (& $xBlock -2 200) $xNow
    $script:XJobs = & $xQ 3
    $r4 = Send-ChatqUsageReset $null $xJob (& $xBlock -3 200 'probe failed') $xNow
    $r5 = Send-ChatqUsageReset $null $xJob $null $xNow
    Check 'reset: a five_hour limit gone with 3 queued - one alert, priority 1, jobless, no Send now; the same reset again, 1 queued, a failed probe or no block: none' ($r1 -and
        -not $r2 -and -not $r3 -and -not $r4 -and -not $r5 -and $script:XJoins.Count -eq $n0 + 1 -and
        $rj.Q['text'] -eq "Claude limit reset $([char]0xB7) 3 queued $([char]0xB7) sending #12 now" -and $rj.Q['priority'] -eq '1' -and $rj.F['x'] -eq '1' -and -not $rj.F.ContainsKey('w')) "$r1 $r2 $r3 $r4 $r5 $($rj.Url)"
    # through Confirm-ChatqAllowed: the probe says allowed over a limit
    ${function:Invoke-ChatqProbe} = { param($p, $j) [pscustomobject]@{ Allowed = $true; Limited = $false; Overloaded = $false; Auth = $false; Error = $null } }
    $Wc = New-ChatqWatchState
    $Wc.blocked['claude'] = & $xBlock -5 200
    $n0 = $script:XJoins.Count
    $ok = Confirm-ChatqAllowed $Wc $xJob
    $cj = & $xLast
    Check 'Confirm-ChatqAllowed over a limit that reset: allowed, and the reset alert goes before the job runs' ($ok -and -not $Wc.blocked['claude'] -and
        $script:XJoins.Count -eq $n0 + 1 -and $cj.Q['text'] -like 'Claude limit reset*sending #12 now') "$ok $($cj.Q['text'])"
}
finally { ${function:Get-ChatqJobs} = $xWas.Jobs; ${function:Invoke-ChatqProbe} = $xWas.Probe }

# --- Send now ----------------------------------------------------------------------
Remove-Item -LiteralPath $script:ChatqWakePath -Force -EA SilentlyContinue
${function:Get-ChatqJobs} = { $script:XJobs }
try {
    $script:XJobs = & $xQ 3
    $script:ChatqPhoneWakeAt = $null
    $xRc = Get-ChatqReplyConfig
    $xWake = { param($Entry) (Invoke-ChatqReply ([pscustomobject]@{ v = 1; act = 'wake'; text = ''; nonce = 'n'; ts = 1 }) $Entry 'aaaaaaaaaa' -Rc $xRc).Feedback }
    $w1 = & $xWake @{ event = 'usage'; usage = 'soon' }
    $wakeFile = if (Test-Path -LiteralPath $script:ChatqWakePath) { (Get-Content -LiteralPath $script:ChatqWakePath -Raw).Trim() } else { '' }
    $w2 = & $xWake @{ event = 'usage'; usage = 'soon' }
    $script:ChatqPhoneWakeAt = (Get-Date).AddMinutes(-3)
    $script:XJobs = @()
    $w3 = & $xWake @{ event = 'usage'; usage = 'soon' }
    $w4 = & $xWake @{ event = 'usage'; usage = 'threshold' }
    $w5 = & $xWake @{ event = 'done'; jobId = 'xq1'; seq = 1 }
    Check 'Send now on a soon alert: the wake file says now, and the answer says a probe goes first' ($wakeFile -eq 'now' -and
        $w1 -eq 'trying the queue now - 3 queued; a probe goes first, so nothing is sent while the limit still holds') "$wakeFile / $w1"
    Check 'Send now twice in 2 min: the second only says the first is under way; nothing queued: says so' ($w2 -eq 'asked 1 min ago - the watcher is on it' -and
        $w3 -eq 'nothing queued - nothing to send') "$w2 / $w3"
    Check 'Send now on a threshold alert, or a done one: refused' ($w4 -eq 'Send now is for a usage alert about a reset - nothing done' -and $w5 -eq $w4) "$w4 / $w5"
    # the whole way: the soon alert's own link, a sealed wake from the page
    $script:ChatqPhoneWakeAt = $null
    $script:XJobs = & $xQ 2
    Remove-Item -LiteralPath $script:ChatqWakePath -Force -EA SilentlyContinue
    $script:ChatqReplySeen = @{}; $script:ChatqReplyHandled = @{}
    $xm = Protect-ChatqReplyMessage -Key (ConvertTo-ChatqB64Url $xD) -Aid $xSoonAid -Act wake
    $script:ChatqReplyPollSeam = { param($u) ([ordered]@{ id = 'xwake1'; time = 1; event = 'message'; topic = 't'; message = $script:XWakeMsg } | ConvertTo-Json -Compress) }
    $script:XWakeMsg = $xm
    $n0 = $script:XJoins.Count
    $acted = Invoke-ChatqReplyPoll -Force
    $wj = & $xLast
    $wakeFile2 = if (Test-Path -LiteralPath $script:ChatqWakePath) { (Get-Content -LiteralPath $script:ChatqWakePath -Raw).Trim() } else { '' }
    Check 'a sealed wake answering the soon alert: the watcher is woken and the phone told, the reply push about no chat' ($acted -eq 1 -and $wakeFile2 -eq 'now' -and
        $wj.Q['title'] -eq "$([char]::ConvertFromUtf32(0x1F4AC)) Mk.5 $([char]0xB7) reply" -and $wj.Q['text'] -like 'trying the queue now - 2 queued*' -and $wj.F['x'] -eq '1') "$acted $wakeFile2 $($wj.Q['text'])"
}
finally { ${function:Get-ChatqJobs} = $xWas.Jobs; $script:ChatqReplyPollSeam = $xWas.Poll; Remove-Item -LiteralPath $script:ChatqWakePath -Force -EA SilentlyContinue }
# a threshold heads-up out of the outbox: jobless, no Send now, the registry says threshold
$xOb = Join-Path $script:ChatqOutboxDir 'xusage.json'
New-ChatqDir $script:ChatqOutboxDir
Save-ChatqJson $xOb ([ordered]@{ v = 1; at = (Get-ChatqStamp); event = 'usage'; text = 'Claude 5h at 90%'; priority = 0; sessionId = ''; title = ''; cwd = ''; path = ''; home = $null; kind = 'threshold' })
$n0 = $script:XJoins.Count
$null = Send-ChatqOutboxFile $xOb
$oj = & $xLast
$oe = (Get-ChatqReplyState).alerts[$oj.F['a']]
Check 'a threshold heads-up from the outbox: a usage push, jobless (x=1), no w, the registry entry says threshold' ($script:XJoins.Count -eq $n0 + 1 -and
    $oj.Q['title'] -eq "$([char]::ConvertFromUtf32(0x1F4CA)) Mk.5 $([char]0xB7) usage" -and $oj.F['x'] -eq '1' -and -not $oj.F.ContainsKey('w') -and $oe -and $oe['usage'] -eq 'threshold' -and -not $oe['live']) $oj.Url

# --- VS Code tasks: the config, the words, and the files the extension leaves ---------
$xtc0 = Get-ChatqTaskAlertConfig ([pscustomobject]@{})
$xtcSet = Get-ChatqTaskAlertConfig ([pscustomobject]@{ tasks = [pscustomobject]@{ alerts = $false; minSeconds = 90 } })
$xtcDigits = Get-ChatqTaskAlertConfig ([pscustomobject]@{ tasks = [pscustomobject]@{ alerts = $true; minSeconds = '0' } })
$xtcBad = Get-ChatqTaskAlertConfig ([pscustomobject]@{ tasks = [pscustomobject]@{ alerts = 'no'; minSeconds = 86401 } })
$xtcBad2 = Get-ChatqTaskAlertConfig ([pscustomobject]@{ tasks = [pscustomobject]@{ minSeconds = 'x' } })
$xtcNull = Get-ChatqTaskAlertConfig $null
Check 'task alerts config: no block, a null one or a bad value is on and 30 s; alerts counts only as a bool; minSeconds 0 to 86400, a number or digits' ($xtc0.Alerts -and $xtc0.MinSeconds -eq 30 -and
    -not $xtcSet.Alerts -and $xtcSet.MinSeconds -eq 90 -and $xtcDigits.Alerts -and $xtcDigits.MinSeconds -eq 0 -and
    $xtcBad.Alerts -and $xtcBad.MinSeconds -eq 30 -and $xtcBad2.MinSeconds -eq 30 -and $xtcNull.Alerts -and $xtcNull.MinSeconds -eq 30) "$($xtc0 | ConvertTo-Json -Compress) $($xtcSet | ConvertTo-Json -Compress) $($xtcBad | ConvertTo-Json -Compress)"
$xtsGood = @(0, 30, 86400, ' 45 ', '007' | ForEach-Object { ConvertTo-ChatqTaskSeconds $_ }) -join ','
$xtsBad = @(-1, 86401, 'x', 1.5, '', $null, '123456', $true | Where-Object { $null -ne (ConvertTo-ChatqTaskSeconds $_) })
Check 'ConvertTo-ChatqTaskSeconds: 0, 30, 86400 and digits text are numbers; -1, 86401, x, 1.5, nothing and a bool are none' ($xtsGood -eq '0,30,86400,45,7' -and -not $xtsBad.Count) "$xtsGood / let by: $($xtsBad -join ',')"
Check 'Format-ChatqTaskTime: 41s, 2m 14s, 1h 5m' ((Format-ChatqTaskTime 41) -eq '41s' -and (Format-ChatqTaskTime 134) -eq '2m 14s' -and (Format-ChatqTaskTime 3900) -eq '1h 5m' -and (Format-ChatqTaskTime 0) -eq '0s' -and (Format-ChatqTaskTime 3600) -eq '1h 0m') "$(Format-ChatqTaskTime 134) / $(Format-ChatqTaskTime 3900)"
$xtd = [string][char]0xB7
$xtDone = Format-ChatqTaskAlertText ([pscustomobject]@{ name = 'Try'; folder = 'Mk5'; exitCode = 0; seconds = 134 })
$xtFail = Format-ChatqTaskAlertText ([pscustomobject]@{ name = 'Package'; folder = 'Mk5'; exitCode = 1; seconds = 41 })
$xtNoDir = Format-ChatqTaskAlertText ([pscustomobject]@{ name = 'Try'; folder = ''; exitCode = 0; seconds = 3900 })
Check 'task alert text: done "<name> - finished, <time> - <folder>", failed with its exit code, and no folder no tail - the name leads, as a chat''s title does' ($xtDone -eq "Try $xtd finished, 2m 14s $xtd Mk5" -and
    $xtFail -eq "Package $xtd failed, exit 1, 41s $xtd Mk5" -and $xtNoDir -eq "Try $xtd finished, 1h 5m") "$xtDone | $xtFail | $xtNoDir"
# the look: the title is the task's name behind its own mark, the body the rest - no event word, no check
$xtLkD = Get-ChatqAlertLook 'done' $xtDone ([pscustomobject]@{ title = 'Try'; task = $true })
$xtLkF = Get-ChatqAlertLook 'failed' $xtFail ([pscustomobject]@{ title = 'Package'; task = $true })
$xtLkC = Get-ChatqAlertLook 'done' "Try $xtd finished, 2m 14s" ([pscustomobject]@{ title = 'Try' })
Check 'a task alert''s look: the finish flag and the name, the words without an event word; a failed one the cross; a chat''s done keeps the check' ($xtLkD.Title -eq "$([char]::ConvertFromUtf32(0x1F3C1)) Try" -and $xtLkD.Body -eq "finished, 2m 14s $xtd Mk5" -and
    $xtLkF.Title -eq "$([char]0x274C) Package" -and $xtLkF.Body -eq "failed, exit 1, 41s $xtd Mk5" -and
    $xtLkC.Title -eq "$([char]0x2705) Try" -and $xtLkC.Body -eq "done $xtd finished, 2m 14s") "$($xtLkD | ConvertTo-Json -Compress) $($xtLkF | ConvertTo-Json -Compress) $($xtLkC | ConvertTo-Json -Compress)"
# Update-ChatqTaskAlerts, over a spool of this section's own
$xtDirWas = $script:ChatqTaskAlertDir
$script:ChatqTaskAlertDir = Join-Path $script:ChatqData 'xtask-alerts'
Remove-Item -LiteralPath $script:ChatqTaskAlertDir -Recurse -Force -EA SilentlyContinue
New-ChatqDir $script:ChatqTaskAlertDir
$xtNowMs = [DateTimeOffset]::new($xNow).ToUnixTimeMilliseconds()
$xtPut = {
    param([string]$Name, [int]$Seconds, [int]$Exit, [string]$Task = 'Package', [int64]$AgoMs = 1000, [string]$Raw = '')
    $body = if ($Raw) { $Raw } else { (@{ v = 1; kind = 'task'; name = $Task; folder = 'Mk5'; exitCode = $Exit; seconds = $Seconds; startedAt = $xtNowMs - $AgoMs - $Seconds * 1000; endedAt = $xtNowMs - $AgoMs; pid = 1 } | ConvertTo-Json -Compress) }
    [System.IO.File]::WriteAllText((Join-Path $script:ChatqTaskAlertDir $Name), $body, (New-Object System.Text.UTF8Encoding $false))
}
$xtRun = {
    $n0 = $script:XSent.Count
    Update-ChatqTaskAlerts @{} $xNow
    , @($script:XSent | Select-Object -Skip $n0)
}
$xtLeft = { @(Get-ChildItem -LiteralPath $script:ChatqTaskAlertDir -File | ForEach-Object Name) -join ',' }
$null = Set-ChatqNotifyConfig @{ TaskAlerts = 'on'; TaskMinSeconds = '30' }
& $xtPut '1765987200000-4312-2.json' 41 1 'Package'
& $xtPut '1765987100000-4312-1.json' 134 0 'Try'
& $xtPut '1765987300000-9999-1.json.tmp' 99 0 'Half'
$xt1 = & $xtRun
Check 'task alerts: two files go oldest name first - done for exit 0, failed for the other, priority 1, about no chat - and are gone after; a .tmp is left alone' ($xt1.Count -eq 2 -and
    $xt1[0].event -eq 'done' -and $xt1[0].text -eq "Try $xtd finished, 2m 14s $xtd Mk5" -and $xt1[1].event -eq 'failed' -and $xt1[1].text -eq "Package $xtd failed, exit 1, 41s $xtd Mk5" -and
    $xt1[0].priority -eq 1 -and -not $xt1[0].sessionId -and $xt1[0].kind -eq 'task' -and $xt1[0].title -eq 'Try' -and $xt1[1].title -eq 'Package' -and (& $xtLeft) -eq '1765987300000-9999-1.json.tmp') "$($xt1.Count): $(($xt1 | ForEach-Object text) -join ' | ') / left $(& $xtLeft)"
Get-ChildItem -LiteralPath $script:ChatqTaskAlertDir -File | Remove-Item -Force
& $xtPut 'a-1.json' 29 0
& $xtPut 'a-2.json' 30 0
$xt2 = & $xtRun
Check 'task alerts: under tasks.minSeconds nothing goes and the file is gone; at it, it goes' ($xt2.Count -eq 1 -and $xt2[0].text -like "Package $xtd finished, 30s*" -and -not (& $xtLeft)) "$($xt2.Count) / $(& $xtLeft)"
$null = Set-ChatqNotifyConfig @{ TaskMinSeconds = '60' }
& $xtPut 'b-1.json' 59 0
& $xtPut 'b-2.json' 60 0
$xt3 = & $xtRun
$null = Set-ChatqNotifyConfig @{ TaskMinSeconds = '0' }
& $xtPut 'b-3.json' 0 0
$xt3b = & $xtRun
Check 'task alerts: a changed tasks.minSeconds applies to the next pass at once (60: 59 s no, 60 s yes; 0: a 0 s task goes)' ($xt3.Count -eq 1 -and $xt3[0].text -like "Package $xtd finished, 1m 0s*" -and $xt3b.Count -eq 1 -and $xt3b[0].text -like "Package $xtd finished, 0s*") "$($xt3.Count) $($xt3b.Count)"
$null = Set-ChatqNotifyConfig @{ TaskAlerts = 'off'; TaskMinSeconds = '30' }
& $xtPut 'c-1.json' 600 0
$xt4 = & $xtRun
Check 'task alerts: tasks.alerts off - the file is gone, nothing sent; turned on again it sends nothing old' ($xt4.Count -eq 0 -and -not (& $xtLeft) -and ((& $xtRun).Count -eq 0)) "$($xt4.Count) / $(& $xtLeft)"
$null = Set-ChatqNotifyConfig @{ TaskAlerts = 'on' }
$xtLog = Join-Path $script:ChatqLogDir 'overlay.log'
& $xtPut 'd-1.json' 100 0 'Stale' (31 * 60000)
& $xtPut 'd-2.json' 100 0 'Edge' (29 * 60000)
$xt5 = & $xtRun
$xtLogText = if (Test-Path -LiteralPath $xtLog) { [System.IO.File]::ReadAllText($xtLog) } else { '' }
Check 'task alerts: one over 30 min old is dropped and logged with its words, one under it goes' ($xt5.Count -eq 1 -and $xt5[0].text -like "Edge $xtd finished*" -and -not (& $xtLeft) -and
    $xtLogText -like "*a VS Code task's alert over 30 min old - dropped - Stale $xtd finished, 1m 40s*" -and $xtLogText -like "*VS Code task handed to the outbox - Edge $xtd finished*") "$($xt5.Count) / $(& $xtLeft)"
& $xtPut 'e-1.json' 0 0 -Raw '{ not json'
& $xtPut 'e-2.json' 0 0 -Raw '{"v":1,"kind":"other","name":"X","exitCode":0,"seconds":50,"endedAt":1}'
& $xtPut 'e-3.json' 0 0 -Raw (@{ v = 1; kind = 'task'; name = ''; exitCode = 0; seconds = 50; endedAt = $xtNowMs } | ConvertTo-Json -Compress)
& $xtPut 'e-4.json' 0 0 -Raw (@{ v = 1; kind = 'task'; name = 'X'; exitCode = 'x'; seconds = 50; endedAt = $xtNowMs } | ConvertTo-Json -Compress)
& $xtPut 'e-5.json' 0 0 -Raw (@{ v = 1; kind = 'task'; name = 'X'; exitCode = 0; seconds = -5; endedAt = $xtNowMs } | ConvertTo-Json -Compress)
& $xtPut 'e-6.json' 0 0 -Raw ' '
$xt6 = & $xtRun
$xtLogText = [System.IO.File]::ReadAllText($xtLog)
Check 'task alerts: a file that is not JSON, not a task, or short of a name, an exit code, seconds - dropped and logged, nothing sent' ($xt6.Count -eq 0 -and -not (& $xtLeft) -and
    ([regex]::Matches($xtLogText, "a VS Code task's file did not read - dropped \(e-\d\.json\)")).Count -ge 6) "$($xt6.Count) / $(& $xtLeft)"
# a file one pass took is not taken by a second: the delete is the claim
& $xtPut 'f-1.json' 100 0
$xtHold = [System.IO.File]::Open((Join-Path $script:ChatqTaskAlertDir 'f-1.json'), 'Open', 'Read', 'None')
try { $xt7 = & $xtRun } finally { $xtHold.Dispose() }
Check 'task alerts: a file that cannot be deleted (another pass has it) is skipped, never sent' ($xt7.Count -eq 0) "$($xt7.Count)"
Remove-Item -LiteralPath $script:ChatqTaskAlertDir -Recurse -Force -EA SilentlyContinue
$xt8 = & $xtRun
Check 'task alerts: no folder is nothing, and never throws' ($xt8.Count -eq 0) "$($xt8.Count)"
# the pass hook: Update-ChatqPhoneExtras takes the spool too
New-ChatqDir $script:ChatqTaskAlertDir
& $xtPut 'g-1.json' 100 0 'Hooked'
$n0 = $script:XSent.Count
Update-ChatqPhoneExtras @{ ClaudeHome = $claudeHome } @() @() $xNow
Check 'task alerts: the overlay pass (Update-ChatqPhoneExtras) sends a waiting file' ($script:XSent.Count -eq $n0 + 1 -and $script:XSent[$n0].text -like "Hooked $xtd finished*") "$($script:XSent.Count - $n0)"
# through the outbox to the push: a done about no chat, jobless (x=1)
$xtOb = Join-Path $script:ChatqOutboxDir 'xtask.json'
New-ChatqDir $script:ChatqOutboxDir
Save-ChatqJson $xtOb ([ordered]@{ v = 1; at = (Get-ChatqStamp); event = 'failed'; text = "Package failed, exit 1, 41s $xtd Mk5"; priority = 1; sessionId = ''; title = ''; cwd = ''; path = ''; home = $null })
$n0 = $script:XJoins.Count
$null = Send-ChatqOutboxFile $xtOb
$xtj = & $xLast
Check 'a task alert out of the outbox: a push with its words, jobless (x=1)' ($script:XJoins.Count -eq $n0 + 1 -and $xtj.F['x'] -eq '1' -and $xtj.Q['text'] -like 'Package failed, exit 1, 41s*') $xtj.Url
# the same through the outbox as Update-ChatqTaskAlerts writes it (kind task, the name as its title): the push is titled with
# the task and its own mark, its words lead with what happened, the link is jobless with the name for its heading, and the
# registry's entry takes no usage kind from "task"
Save-ChatqJson $xtOb ([ordered]@{ v = 1; at = (Get-ChatqStamp); event = 'done'; text = "Try $xtd finished, 2m 14s $xtd Mk5"; priority = 1; sessionId = ''; title = 'Try'; cwd = ''; path = ''; home = $null; kind = 'task' })
$n0 = $script:XJoins.Count
$null = Send-ChatqOutboxFile $xtOb
$xtk = & $xLast
$xtke = (Get-ChatqReplyState).alerts[$xtk.F['a']]
Check 'a task alert out of the outbox: titled with the task and the finish flag, the words after its name, jobless (x=1) with the name as the page''s heading, no usage kind in its registry entry' ($script:XJoins.Count -eq $n0 + 1 -and
    $xtk.Q['title'] -eq "$([char]::ConvertFromUtf32(0x1F3C1)) Try" -and $xtk.Q['text'] -like "finished, 2m 14s*" -and $xtk.F['x'] -eq '1' -and $xtk.F['c'] -eq 'Try' -and $xtk.F['e'] -eq 'done' -and
    $xtke -and -not $xtke['usage'] -and -not $xtke['sessionId']) $xtk.Url
Remove-Item -LiteralPath $script:ChatqTaskAlertDir -Recurse -Force -EA SilentlyContinue
$script:ChatqTaskAlertDir = $xtDirWas
# chatnotify's switches
$xtr = Set-ChatqNotifyConfig @{ TaskAlerts = 'off' }
$xtSavedOff = (Get-ChatqConfig).tasks.alerts
$xtr2 = Set-ChatqNotifyConfig @{ TaskMinSeconds = '60'; TaskAlerts = 'on' }
$xtSaved = (Get-ChatqConfig).tasks
$xtBadSaves = foreach ($v in '-1', '86401', 'x', '1.5') {
    $was = [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8)
    $b = Set-ChatqNotifyConfig @{ TaskMinSeconds = $v }
    if (-not $b.Error -or [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8) -ne $was -or -not (@($b.Messages | Where-Object { $_.Text -like '-TaskMinSeconds takes a whole number of seconds from 0 to 86400*' }).Count)) { $v }
}
$xtBadOnOff = Set-ChatqNotifyConfig @{ TaskAlerts = 'maybe' }
Check 'Set-ChatqNotifyConfig TaskAlerts / TaskMinSeconds: off saved as false and said; 60 and on saved and said; a bad number or switch saves nothing' (-not $xtr.Error -and $xtSavedOff -eq $false -and
    @($xtr.Messages | ForEach-Object Text) -contains 'VS Code task alerts off' -and -not $xtr2.Error -and $xtSaved.alerts -eq $true -and $xtSaved.minSeconds -eq 60 -and
    @($xtr2.Messages | ForEach-Object Text) -contains 'VS Code task alerts on: a task that ran 60 s or more' -and -not @($xtBadSaves).Count -and $xtBadOnOff.Error) "$(($xtr.Messages + $xtr2.Messages | ForEach-Object Text) -join ' | ') / bad let by: $(@($xtBadSaves) -join ',')"
$xtst = (chatnotify 6>&1 | Out-String -Width 400)
$null = Set-ChatqNotifyConfig @{ TaskAlerts = 'off' }
$xtst2 = (chatnotify 6>&1 | Out-String -Width 400)
$null = Set-ChatqNotifyConfig @{ TaskAlerts = 'on'; TaskMinSeconds = '30' }
Check 'chatnotify: a tasks line - over N s, or off' ($xtst -like '*tasks    over 60 s (the overlay sends)*' -and $xtst2 -like '*tasks    off*') $xtst2

# --- quiet hours ----------------------------------------------------------------------
$xDay = (Get-Date).Date
$xQh = { param($f, $t) Get-ChatqQuietHours ([pscustomobject]@{ quietHours = [pscustomobject]@{ from = $f; to = $t } }) }
$qo = & $xQh '23:00' '07:00'
$xIn = @(foreach ($h in '22:59', '23:00', '03:00', '06:59', '07:00') { (Test-ChatqQuietNow $qo $xDay.Add([TimeSpan]::Parse($h))).In })
$u2300 = (Test-ChatqQuietNow $qo $xDay.AddHours(23)).Until
$u0300 = (Test-ChatqQuietNow $qo $xDay.AddHours(3)).Until
$qd = & $xQh '09:00' '12:00'
$xInD = @(foreach ($h in '08:59', '09:00', '11:59', '12:00') { (Test-ChatqQuietNow $qd $xDay.Add([TimeSpan]::Parse($h))).In })
Check 'quiet now: 23:00-07:00 in at 23:00, 03:00, 06:59, out at 22:59 and 07:00, until the right 07:00 either side of midnight; 09:00-12:00 the same by day' (
    ($xIn -join ',') -eq 'False,True,True,True,False' -and $u2300 -eq $xDay.AddDays(1).AddHours(7) -and $u0300 -eq $xDay.AddHours(7) -and
    ($xInD -join ',') -eq 'False,True,True,False' -and $qo.Text -eq '23:00-07:00' -and ($qo.Urgent -join ',') -eq 'failed') "$($xIn -join ',') / $u2300 / $u0300 / $($xInD -join ',')"
$xOff = @((& $xQh '07:00' '07:00'), (& $xQh '7' '9'), (& $xQh '25:00' '01:00'), (Get-ChatqQuietHours ([pscustomobject]@{})), (Get-ChatqQuietHours ([pscustomobject]@{ quietHours = [pscustomobject]@{ from = '00:00' } })))
$xNoUrgent = Get-ChatqQuietHours ([pscustomobject]@{ quietHours = [pscustomobject]@{ from = '00:00'; to = '07:00'; urgent = @() } })
Check 'quiet hours read as off for 07:00-07:00, 7-9, 25:00, none, or half a window - never a crash; urgent [] is none' (-not @($xOff | Where-Object { $_ }).Count -and
    $xNoUrgent -and @($xNoUrgent.Urgent).Count -eq 0) "$(@($xOff | Where-Object { $_ }).Count)"
$qBad = foreach ($v in '7-9', '24:00-07:00', '07:00-07:00', 'night') {
    $was = [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8)
    $b = Set-ChatqNotifyConfig @{ QuietHours = $v }
    if (-not $b.Error -or [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8) -ne $was) { $v }
}
$qBadMsg = @((Set-ChatqNotifyConfig @{ QuietHours = '07:00-07:00' }).Messages | ForEach-Object Text) + @((Set-ChatqNotifyConfig @{ Urgent = 'bogus' }).Messages | ForEach-Object Text)
$qr = Set-ChatqNotifyConfig @{ QuietHours = '0:00-07:00' }
$qc = (Get-ChatqConfig).quietHours
Check 'Set-ChatqNotifyConfig QuietHours: bad values refused with nothing saved, and said; 0:00-07:00 saved as 00:00-07:00, and said' (-not @($qBad).Count -and
    $qBadMsg -contains 'quiet hours: from and to cannot be the same time' -and ($qBadMsg -join '|') -like "*no event 'bogus' - these are: none, *" -and
    $qc.from -eq '00:00' -and $qc.to -eq '07:00' -and
    @($qr.Messages | ForEach-Object Text) -contains "quiet hours 00:00-07:00 (this PC's clock) $([char]0xB7) failed still comes through $([char]0xB7) the rest in one summary at 07:00") "$(@($qBad) -join ',') / $($qBadMsg -join ' | ') / $(($qr.Messages | ForEach-Object Text) -join ' | ')"

$xHook = Join-Path $sb 'quiet-hook.txt'
$null = Set-ChatqNotifyConfig @{ Command = "Set-Content -LiteralPath '$xHook' -Value `$env:CHATQ_QUIET" }
$script:ChatqClockSeam = $xDay.AddHours(12)
$null = Send-ChatqAlert 'test' 'noon' 0 -Loud
$qOut = if (Test-Path -LiteralPath $xHook) { (Get-Content -LiteralPath $xHook -Raw).Trim() } else { '' }
$null = Set-ChatqNotifyConfig @{ Command = '' }
$script:ChatqClockSeam = $xDay.AddHours(3)
$xJobP = [pscustomobject]@{ id = 'xp'; seq = 14; sessionId = $null; provider = 'claude'; title = 'Parser rewrite'; state = 'done' }
$n0 = $script:XJoins.Count
$a0 = @((Get-ChatqReplyState).alerts.Keys).Count
$hDone = Send-ChatqAlert 'done' "Parser rewrite $([char]0xB7) 3m $([char]0xB7) finished" 1 -Job $xJobP
$hRep = @($script:ChatqAlertReport) -join ' | '
$hErr = $script:ChatqLastAlertError
$hLines = @(Get-ChatqHeldItems $script:ChatqHeldPath)
Check 'quiet hours, 03:00: a done is held - no push, one line in held.jsonl, $false, and why - and no reply alert registered' (-not $hDone -and $script:XJoins.Count -eq $n0 -and
    $hLines.Count -eq 1 -and $hLines[0].event -eq 'done' -and $hLines[0].seq -eq 14 -and $hLines[0].title -eq 'Parser rewrite' -and
    $hRep -like '*phone: held - quiet hours until 07:00*' -and $hErr -eq 'quiet hours - held until 07:00' -and @((Get-ChatqReplyState).alerts.Keys).Count -eq $a0) "$hDone $hRep / $hErr / $($hLines.Count)"
$hFail = Send-ChatqAlert 'failed' 'Parser rewrite - boom' 2 -Job $xJobP
$hTest = Send-ChatqAlert 'test' 'a test' 1 -Loud
$script:ChatqIdleSeam = 10
$t0 = $script:Toasts.Count
$hHere = Send-ChatqAlert 'done' 'at the desk' 1
$tHere = $script:Toasts.Count - $t0
$script:ChatqIdleSeam = 99999
$null = Set-ChatqNotifyConfig @{ Events = 'done, failed' }
$hNot = Send-ChatqAlert 'started' 'not a phone event' 0
$null = Set-ChatqNotifyConfig @{ Events = 'all' }
Check 'quiet hours: failed (urgent) and a -Loud test go; at the PC the toast alone; an event the phone never gets - none held for any' ($hFail -and $hTest -and
    -not $hHere -and $tHere -eq 1 -and -not $hNot -and @(Get-ChatqHeldItems $script:ChatqHeldPath).Count -eq 1 -and
    $script:XJoins.Count -eq $n0 + 2) "$hFail $hTest $hHere $hNot held $(@(Get-ChatqHeldItems $script:ChatqHeldPath).Count) joins $($script:XJoins.Count - $n0)"
$null = Set-ChatqNotifyConfig @{ Command = "Set-Content -LiteralPath '$xHook' -Value `$env:CHATQ_QUIET" }
$null = Send-ChatqAlert 'waiting' 'busy' 0
$qIn = if (Test-Path -LiteralPath $xHook) { (Get-Content -LiteralPath $xHook -Raw).Trim() } else { '' }
$null = Set-ChatqNotifyConfig @{ Command = '' }
Check 'your command runs in quiet hours all the same, told CHATQ_QUIET=1 - and 0 outside them' ($qIn -eq '1' -and $qOut -eq '0') "$qIn / $qOut"

# the summary: at 07:01 the next alert sends it first
$script:ChatqClockSeam = $xDay.AddHours(7).AddMinutes(1)
$held0 = @(Get-ChatqHeldItems $script:ChatqHeldPath).Count
$n0 = $script:XJoins.Count
$sAfter = Send-ChatqAlert 'done' 'after the night' 1
$sj = @($script:XJoins | Select-Object -Skip $n0 | ForEach-Object { Get-JoinPush $_ })
Check 'after quiet hours the next alert sends the summary first - held 00:00-07:00: 1 done, 1 waiting, one line each - then itself; the file is gone' ($held0 -eq 2 -and $sAfter -and
    $sj.Count -eq 2 -and $sj[0].Q['title'] -eq "$([char]::ConvertFromUtf32(0x1F319)) Mk.5 $([char]0xB7) summary" -and $sj[0].Q['text'] -like 'held 00:00-07:00: 1 done, 1 waiting*' -and
    $sj[0].Q['text'] -like "*03:00 done $([char]0xB7) #14 Parser rewrite*" -and $sj[0].Q['priority'] -eq '1' -and $sj[0].F['x'] -eq '1' -and
    $sj[1].Q['title'] -eq "$([char]::ConvertFromUtf32(0x2705)) Mk.5 $([char]0xB7) done" -and -not (Test-Path -LiteralPath $script:ChatqHeldPath) -and
    -not @(Get-ChildItem -LiteralPath $script:ChatqData -Filter 'held-*.sending' -File).Count) "$held0 $($sj.Count) $(@($sj | ForEach-Object { $_.Q['title'] + ': ' + $_.Q['text'] }) -join ' || ')"
# 210 held: 200 kept, a summary of 700 characters at most, the rest counted
$script:ChatqClockSeam = $xDay.AddHours(3)
for ($i = 0; $i -lt 210; $i++) { $null = Add-ChatqHeldAlert 'done' "chat number $i finished a long piece of work and said a good deal about it" 1 $null $xDay.AddHours(7) }
$manyItems = @(Get-ChatqHeldItems $script:ChatqHeldPath)
$script:ChatqClockSeam = $xDay.AddHours(8)
$mt = Get-ChatqHeldSummaryText $manyItems (Get-ChatqQuietHours (Get-ChatqConfig)) $xDay.AddHours(8)
$mOld = Get-ChatqHeldSummaryText @([pscustomobject]@{ at = $xDay.AddDays(-2).ToUniversalTime().ToString('o'); event = 'done'; text = 'old'; seq = $null }) $null $xDay.AddHours(8)
$n0 = $script:XJoins.Count
$sOk = Send-ChatqHeldSummary
$mj = & $xLast
Check 'held: 200 kept of 210; the summary 700 characters at most, whole lines, and "and N more" - sent as one push' ($manyItems.Count -eq 200 -and $sOk -and $script:XJoins.Count -eq $n0 + 1 -and
    $mt.Length -le 700 -and $mt -like 'held 00:00-07:00: 200 done*' -and $mt -match "$([char]0x2026) and \d+ more \(data/logs/alerts\.log\)$" -and
    $mj.Q['title'] -eq "$([char]::ConvertFromUtf32(0x1F319)) Mk.5 $([char]0xB7) summary" -and $mj.Q['text'] -like 'held 00:00-07:00: 200 done*' -and -not (Test-Path -LiteralPath $script:ChatqHeldPath)) "$($manyItems.Count) $($mt.Length) $($mt.Substring([Math]::Max(0, $mt.Length - 60)))"
Check 'a held alert over a day old is marked (yesterday); with quiet hours off since, the head says in quiet hours' ($mOld -like "held in quiet hours: 1 done`n* (yesterday) done $([char]0xB7) old") $mOld
# a damaged held.jsonl: a line that is not JSON is skipped, one whose 'at' does not read stays (--:--, first)
$hBadPath = Join-Path $sb 'held-damaged.jsonl'
[System.IO.File]::WriteAllText($hBadPath, ('{"at":"2026-01-02T03:00:00.0000000Z","event":"done","text":"good"}', 'not json', '{"at":"never","event":"failed","text":"odd time"}', '{"event":"waiting","text":"no time"}', '') -join "`n", $utf8)
$hBad = try { @(Get-ChatqHeldItems $hBadPath) } catch { $null }
$hBadText = if ($hBad) { Get-ChatqHeldSummaryText $hBad $null (Get-Date) } else { '' }
Check 'held: a line that is not JSON is skipped, an at that does not read (or none) does not stop the list - kept, first, as --:--' ($hBad -and $hBad.Count -eq 3 -and
    $hBad[0].text -eq 'odd time' -and $hBad[1].text -eq 'no time' -and $hBad[2].text -eq 'good' -and $hBadText -like "*`n--:-- failed*`n--:-- waiting*") "$(@($hBad).Count) / $hBadText"
# a push that fails: the lines back, and no second try within 5 minutes
$script:ChatqClockSeam = $xDay.AddHours(3)
$null = Add-ChatqHeldAlert 'done' 'one' 1 $null $null
$null = Add-ChatqHeldAlert 'done' 'two' 1 $null $null
$script:ChatqClockSeam = $xDay.AddHours(8)
$script:XJoinErr = 'join is down'
$n0 = $script:XJoins.Count
$fOk = Send-ChatqHeldSummary
$fBack = @(Get-ChatqHeldItems $script:ChatqHeldPath).Count
$fAgain = Send-ChatqHeldSummary
$fCalls = $script:XJoins.Count - $n0
$script:XJoinErr = $null
$fForce = Send-ChatqHeldSummary -Force
Check 'a summary that did not go: its lines back in held.jsonl, not tried again within 5 min, sent once asked again' (-not $fOk -and $fBack -eq 2 -and -not $fAgain -and $fCalls -eq 1 -and
    $fForce -and -not (Test-Path -LiteralPath $script:ChatqHeldPath)) "$fOk $fBack $fAgain $fCalls $fForce"
# a claim a dead sender left: taken back after 10 minutes
$xDead = Join-Path $script:ChatqData 'held-deadsend.sending'
$script:ChatqClockSeam = $xDay.AddHours(3)
$null = Add-ChatqHeldAlert 'done' 'left behind' 1 $null $null
Move-Item -LiteralPath $script:ChatqHeldPath -Destination $xDead
(Get-Item -LiteralPath $xDead).LastWriteTime = (Get-Date).AddMinutes(-11)
$script:ChatqClockSeam = $xDay.AddHours(8)
$n0 = $script:XJoins.Count
$dOk = Send-ChatqHeldSummary -Force
$dj = & $xLast
Check 'a .sending file 11 minutes old - a sender that died - is taken back and sent' ($dOk -and -not (Test-Path -LiteralPath $xDead) -and $dj.Q['text'] -like '*left behind*') "$dOk $($dj.Q['text'])"
# the rename is the claim: a second sender in the middle of the first finds nothing
$script:ChatqClockSeam = $xDay.AddHours(3)
$null = Add-ChatqHeldAlert 'done' 'claimed once' 1 $null $null
$script:ChatqClockSeam = $xDay.AddHours(8)
$script:XInner = $null
$script:ChatqJoinSeam = {
    param($u)
    $script:XJoins.Add($u)
    if ($null -eq $script:XInner) {
        $script:ChatqSendingSummary = $false
        $script:XInner = [pscustomobject]@{ Sent = (Send-ChatqHeldSummary -Force); Held = (Test-Path -LiteralPath $script:ChatqHeldPath) }
        $script:ChatqSendingSummary = $true
    }
    $null
}
$n0 = $script:XJoins.Count
$cOk = Send-ChatqHeldSummary -Force
$script:ChatqJoinSeam = { param($u) $script:XJoins.Add($u); $script:XJoinErr }
Check 'two senders: the second, while the first is sending, finds nothing to claim - one summary' ($cOk -and $script:XInner -and -not $script:XInner.Sent -and -not $script:XInner.Held -and
    $script:XJoins.Count -eq $n0 + 1) "$cOk $($script:XInner | ConvertTo-Json -Compress) $($script:XJoins.Count - $n0)"
# the hold cannot be written (its lock held): the alert is sent instead
$script:ChatqClockSeam = $xDay.AddHours(3)
$xLk = [System.IO.File]::Open($script:ChatqHeldLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
$n0 = $script:XJoins.Count
try { $wOk = Send-ChatqAlert 'done' 'could not hold' 1; $wRep = @($script:ChatqAlertReport) -join ' | ' }
finally { $xLk.Dispose() }
Check 'a hold that cannot be written: the alert is sent, and the report says so' ($wOk -and $script:XJoins.Count -eq $n0 + 1 -and $wRep -like '*phone: could not hold (quiet hours) - sent*') $wRep
# -QuietHours off with alerts held: the summary goes at once, from chatnotify
$null = Add-ChatqHeldAlert 'done' 'held at off' 1 $null $null
$n0 = $script:XJoins.Count
$offSaid = (chatnotify -QuietHours off 6>&1 | Out-String -Width 400)
$oj2 = & $xLast
Check '-QuietHours off with alerts held: saved off, and the summary goes at once' (-not (Get-ChatqConfig).PSObject.Properties['quietHours'] -and $script:XJoins.Count -eq $n0 + 1 -and
    $oj2.Q['title'] -eq "$([char]::ConvertFromUtf32(0x1F319)) Mk.5 $([char]0xB7) summary" -and $offSaid -like '*quiet hours off*' -and $offSaid -like '*went as one summary*') $offSaid
$ur = Set-ChatqNotifyConfig @{ QuietHours = '00:00-07:00'; Urgent = 'none' }
$ur2 = Set-ChatqNotifyConfig @{ Urgent = @('failed', 'needs-input') }
Check '-Urgent none saves [] (nothing comes through); failed, needs-input saves both' (@((Get-ChatqConfig).quietHours.urgent).Count -eq 2 -and
    @($ur.Messages | ForEach-Object Text) -like '*nothing comes through*' -and (@((Get-ChatqConfig).quietHours.urgent) -join ',') -eq 'failed,needs input') (($ur.Messages + $ur2.Messages | ForEach-Object Text) -join ' | ')
# the watcher's pass and the outbox's sender each look, once, when something is held
$script:XSumCalls = 0
${function:Send-ChatqHeldSummary} = { param([switch]$Force) $script:XSumCalls++; $false }
try {
    $null = Close-ChatqReplyWindow
    Remove-Item -LiteralPath $script:ChatqStopPath -Force -EA SilentlyContinue
    # the threshold checks above left their files there, each an alert of its own
    Remove-Item -Path (Join-Path $script:ChatqOutboxDir '*') -Force -EA SilentlyContinue
    Save-ChatqText $script:ChatqHeldPath '{"at":"2026-01-01T00:00:00Z","event":"done","text":"x"}'
    Invoke-ChatqWatchLoop -Foreground *> $null
    $wA = $script:XSumCalls
    $null = Send-ChatqOutbox
    $wB = $script:XSumCalls
    Remove-Item -LiteralPath $script:ChatqHeldPath -Force
    Invoke-ChatqWatchLoop -Foreground *> $null
    $null = Send-ChatqOutbox
    $wC = $script:XSumCalls
}
finally { ${function:Send-ChatqHeldSummary} = $xWas.Summary; $script:ChatqForeground = $false }
Check 'the watcher''s pass and the outbox''s sender send the summary when something is held, and do not look when nothing is' ($wA -ge 1 -and $wB -eq $wA + 1 -and $wC -eq $wB) "$wA $wB $wC"
# the overlay: once a minute, with the window over and something held, the sender is started
$script:XKicks = 0
$script:ChatqHeldKickSeam = { $script:XKicks++ }
$script:ChatqClockSeam = $xDay.AddHours(8)
Save-ChatqText $script:ChatqHeldPath '{"at":"2026-01-01T00:00:00Z","event":"done","text":"x"}'
$kc = @{ ClaudeHome = $claudeHome }
Update-ChatqHeldKick $kc $xNow
Update-ChatqHeldKick $kc $xNow.AddSeconds(30)
Update-ChatqHeldKick $kc $xNow.AddSeconds(61)
$k1 = $script:XKicks
$script:ChatqClockSeam = $xDay.AddHours(3)
Update-ChatqHeldKick $kc $xNow.AddSeconds(130)
$k2 = $script:XKicks
Remove-Item -LiteralPath $script:ChatqHeldPath -Force
$script:ChatqClockSeam = $xDay.AddHours(8)
Update-ChatqHeldKick $kc $xNow.AddSeconds(200)
$script:ChatqHeldKickSeam = $null
Check 'the overlay starts the sender for the summary once a minute at most, not inside the window, not with nothing held' ($k1 -eq 2 -and $k2 -eq 2 -and $script:XKicks -eq 2) "$k1 $k2 $($script:XKicks)"

# --- voice -------------------------------------------------------------------------------
$script:ChatqClockSeam = $xDay.AddHours(12)
$vNoJoin = $null
$vCfgMid = [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8)
$null = Set-ChatqNotifyConfig @{ RemoveJoin = $true }
$vNoJoin = Set-ChatqNotifyConfig @{ Say = 'needs input' }
[System.IO.File]::WriteAllText($script:ChatqConfigPath, $vCfgMid, $utf8)
$vUnknown = Set-ChatqNotifyConfig @{ Say = 'bogus' }
$null = Set-ChatqNotifyConfig @{ Events = 'done, failed' }
$vWarn = Set-ChatqNotifyConfig @{ Say = @('needs input', 'failed') }
$null = Set-ChatqNotifyConfig @{ Events = 'all' }
Check 'Say: refused with no Join, or for an unknown name; an event the phone does not get is saved with a warning, and the speaker is named' (
    $vNoJoin.Error -and @($vNoJoin.Messages | ForEach-Object Text) -contains "reading aloud is Join's - set up Join first (chatnotify -Setup, or -ApiKey)" -and
    $vUnknown.Error -and (@((Get-ChatqConfig).join.say) -join ',') -eq 'needs input,failed' -and
    @($vWarn.Messages | ForEach-Object Text) -contains "needs input is not among the phone's events - it is never read aloud until it is (-Events)" -and
    @($vWarn.Messages | ForEach-Object Text) -contains "Join speaks through the phone's speaker as well as headphones" -and
    @($vWarn.Messages | ForEach-Object Text) -contains 'read aloud on the phone: needs input, failed (language: auto - Korean for a Hangul title)') (($vWarn.Messages | ForEach-Object Text) -join ' | ')
$null = Set-ChatqNotifyConfig @{ Say = 'needs input' }
$vSay = { param($Ev, $Title, [string]$Text = 'x') $j = [pscustomobject]@{ id = 'v'; seq = 3; sessionId = $null; provider = 'claude'; title = $Title; state = 'x' }; $null = Send-ChatqAlert $Ev $Text 1 -Job $j; & $xLast }
$v1 = & $vSay 'needs input' 'Parser rewrite'
$v2 = & $vSay 'done' 'Parser rewrite'
Check 'voice: join.say needs input - its push says "Parser rewrite needs input" in en, after the text; a done says nothing' ($v1.Q['say'] -eq 'Parser rewrite needs input' -and
    $v1.Q['language'] -eq 'en' -and $v1.Url -match '&text=[^&]*&say=[^&]*&language=en&priority=' -and -not $v2.Q.ContainsKey('say')) $v1.Url
$vHan = U '\uD55C\uAE00 \uCC44\uD305'
$v3 = & $vSay 'needs input' $vHan
$null = Set-ChatqNotifyConfig @{ SayLanguage = 'en' }
$v4 = & $vSay 'needs input' $vHan
$null = Set-ChatqNotifyConfig @{ SayLanguage = 'de-DE' }
$v5 = & $vSay 'needs input' 'Build'
$vc = Get-ChatqConfig; Set-ChatqProp $vc.join 'sayLanguage' 'x y'; Save-ChatqJson $script:ChatqConfigPath $vc
$v6 = & $vSay 'needs input' $vHan
$vBadLang = Set-ChatqNotifyConfig @{ SayLanguage = 'x y' }
$null = Set-ChatqNotifyConfig @{ SayLanguage = 'auto' }
Check 'voice: a Hangul title in Korean, ko; sayLanguage en forces English; de-DE sent as it is with English words; a stored "x y" reads as auto and is refused as a flag' (
    $v3.Q['say'] -eq ($vHan + ' ' + (U '\uC785\uB825\uC744 \uAE30\uB2E4\uB9BD\uB2C8\uB2E4')) -and $v3.Q['language'] -eq 'ko' -and
    $v4.Q['say'] -eq "$vHan needs input" -and $v4.Q['language'] -eq 'en' -and $v5.Q['say'] -eq 'Build needs input' -and $v5.Q['language'] -eq 'de-DE' -and
    $v6.Q['language'] -eq 'ko' -and $vBadLang.Error -and -not (Get-ChatqConfig).join.PSObject.Properties['sayLanguage']) "$($v3.Q['say']) $($v3.Q['language']) / $($v4.Q['language']) / $($v5.Q['language']) / $($v6.Q['language'])"
$v7 = & $vSay 'needs input' ('abcdefghij' * 9)
$vk = Get-ChatqSayText 'usage' $null 'Claude 5h at 91% - resets 13:00' (Get-ChatqConfig)
$vr = Get-ChatqSayText 'usage' $null 'Codex limit reset - 2 queued' (Get-ChatqConfig)
$vt = Get-ChatqSayText 'test' $null 'x' (Get-ChatqConfig)
$vo = Get-ChatqSayText 'overloaded' ([pscustomobject]@{ provider = 'claude'; title = 'z' }) 'x' (Get-ChatqConfig)
$vn = Get-ChatqSayText 'needs input' $null 'x' (Get-ChatqConfig)
Check 'voice: a 90-character title spoken as its first 40; usage its percent or its reset; test, overloaded, and a chat with no title' ($v7.Q['say'] -eq (('abcdefghij' * 4) + ' needs input') -and
    $vk.Say -eq 'Claude usage at 91 percent' -and $vr.Say -eq 'Codex limit reset' -and $vt.Say -eq 'chatq test' -and $vo.Say -eq 'Claude is overloaded' -and
    $vn.Say -eq 'a chat needs input' -and $v7.Q['say'].Length -le 100) "$($v7.Q['say']) / $($vk.Say) / $($vr.Say) / $($vn.Say)"
# never: quiet hours (even an urgent one), -Quick, reply, pair, summary
$null = Set-ChatqNotifyConfig @{ Say = @('needs input', 'failed', 'test', 'done'); QuietHours = '00:00-07:00' }
$script:ChatqClockSeam = $xDay.AddHours(3)
$n1 = & $vSay 'failed' 'Night'
$script:ChatqClockSeam = $xDay.AddHours(12)
$null = Send-ChatqAlert 'needs input' 'quick' 1 -Quick -Job ([pscustomobject]@{ title = 'Quick' }); $n2 = & $xLast
$null = Send-ChatqAlert 'reply' 'answer' 1 -Loud; $n3 = & $xLast
$n4 = Get-ChatqJoinSay (Get-ChatqConfig) 'summary' $null 'x'
$n5 = Get-ChatqJoinSay (Get-ChatqConfig) 'pair' $null 'x'
$n6 = & $vSay 'test' $null
Check 'never read aloud: an urgent alert in quiet hours, a -Quick push, a reply, the pairing push, the summary; a test is, when chosen' (-not $n1.Q.ContainsKey('say') -and
    $n1.Q['title'] -eq "$([char]0x274C) Mk.5 $([char]0xB7) failed" -and -not $n2.Q.ContainsKey('say') -and -not $n3.Q.ContainsKey('say') -and -not $n4 -and -not $n5 -and $n6.Q['say'] -eq 'chatq test') "$($n1.Url) / $($n6.Q['say'])"
$null = Set-ChatqNotifyConfig @{ QuietHours = 'off' }
# the URL budget: the text trimmed first, then say dropped, the icon after that
$icon = $script:ChatqJoinIcon
$b0 = (Get-ChatqJoinUrl 'k' 'group.phone' 't' 'short' 1 -Icon $icon).Length
$bKey = 'k' * (1900 - $b0 - 30 + 1)
$bu1 = Get-ChatqJoinUrl $bKey 'group.phone' 't' 'short' 1 -Icon $icon -Say ('x' * 60) -Language 'en'
$b1 = (Get-ChatqJoinUrl 'k' 'group.phone' 't' ('y' * 200) 1 -Icon $icon -Say 'spoken' -Language 'en').Length
$bKey2 = 'k' * (1900 - $b1 + 40)
$bu2 = Get-ChatqJoinUrl $bKey2 'group.phone' 't' ('y' * 200) 1 -Icon $icon -Say 'spoken' -Language 'en'
Check 'a Join URL over budget: the text is trimmed first; with the text at 20 still over, say goes whole before the icon' ($bu1.Length -le 1900 -and $bu1 -notlike '*&say=*' -and
    $bu1 -notlike '*language=*' -and $bu1 -like '*icon=*' -and $bu2.Length -le 1900 -and $bu2 -like '*&say=spoken&language=en*' -and $bu2 -notlike "*$('y' * 200)*") "$($bu1.Length) $($bu2.Length)"
$vNone = Set-ChatqNotifyConfig @{ Say = 'none' }
Check 'Say none: nothing read aloud, the key gone' (-not (Get-ChatqConfig).join.PSObject.Properties['say'] -and @($vNone.Messages | ForEach-Object Text) -contains 'nothing is read aloud on the phone')

# --- chatnotify's status lines, read wide enough never to wrap -----------------------
$null = Set-ChatqNotifyConfig @{ QuietHours = '00:00-07:00'; Say = @('needs input', 'failed'); Events = 'done, failed, needs input'; UsageAt = '90'; Urgent = 'failed' }
$script:ChatqClockSeam = $xDay.AddHours(3)
$st = (chatnotify 6>&1 | Out-String -Width 400)
$script:ChatqClockSeam = $xDay.AddHours(12)
$null = Set-ChatqNotifyConfig @{ Events = 'all' }
Check 'chatnotify: usage, quiet (now until 07:00, held) and voice lines, and usage not among the phone''s events said' ($st -like "*usage    at 90% (the overlay checks)*resets on*" -and
    $st -like "*quiet    00:00-07:00 $([char]0xB7) failed comes through $([char]0xB7) now until 07:00 $([char]0xB7) 0 held*" -and $st -like "*voice    needs input, failed $([char]0xB7) language auto*" -and
    $st -like "*usage heads-ups are on, but 'usage' is not among the phone's events*") $st

# --- reping: a needs input nobody answered, said again twice at most ------------------------
# Invoke-ChatqReping's -Now is the clock; the jobs are files in the queue
# folder, so what it records on one is read back from disk as a restart would
$null = Set-ChatqNotifyConfig @{ QuietHours = 'off'; Events = 'all'; Reping = 'off' }
$xRpBad = foreach ($v in '14', '721', 'x', '1.5', '0') {
    $was = [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8)
    $b = Set-ChatqNotifyConfig @{ Reping = $v }
    if (-not $b.Error -or [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8) -ne $was) { $v }
}
$null = Set-ChatqNotifyConfig @{ Reping = '30' }
$xRpSet = (Get-ChatqConfig).repingMinutes
$null = Set-ChatqNotifyConfig @{ Reping = '15' }
$xRpLo = Get-ChatqRepingMinutes (Get-ChatqConfig)
$null = Set-ChatqNotifyConfig @{ Reping = 'off' }
$xRpOff = Get-ChatqRepingMinutes (Get-ChatqConfig)
Check 'chatnotify -Reping: 15 to 720 saved as repingMinutes, off removes it; 14, 721, x, 1.5 and 0 refused with nothing saved' ($xRpSet -eq 30 -and $xRpLo -eq 15 -and $xRpOff -eq 0 -and
    -not (Get-ChatqConfig).PSObject.Properties['repingMinutes'] -and -not @($xRpBad).Count) "$xRpSet $xRpLo $xRpOff / let by: $(@($xRpBad) -join ',')"
New-ChatqDir $script:ChatqQueueDir
# earlier sections' jobs (a needs-input among them) set aside, so each pass
# sees only this block's; put back at its end
$xRpAside = Join-Path $script:ChatqData 'reping-aside'
New-ChatqDir $xRpAside
Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter '*.json' -File | Move-Item -Destination $xRpAside -Force
$xRpBase = Get-Date
$xRpJob = {
    param([string]$Tag, [string]$State = 'needs-input', $Ended = $xRpBase, $Pinged = $null)
    $o = [ordered]@{ id = "20260101-000000-$Tag"; seq = 900 + [int]($Tag -replace '\D', ''); title = "Reping $Tag"; state = $State; provider = 'claude'
        createdAt = $xRpBase.AddHours(-2).ToUniversalTime().ToString('o'); endedAt = $Ended.ToUniversalTime().ToString('o')
        result = [ordered]@{ kind = 'needs-input'; reason = 'asks which branch' }; history = @() }
    if ($Pinged) { $o['repingAt'] = @($Pinged | ForEach-Object { $_.ToUniversalTime().ToString('o') }) }
    $p = Join-Path $script:ChatqQueueDir "20260101-000000-$Tag.json"
    Save-ChatqJson $p $o
    $p
}
$xRpRun = {
    # one pass at +Min minutes: what it sent, and when it says the next is due
    param([double]$Min)
    $n0 = $script:XJoins.Count
    $next = Invoke-ChatqReping -Now $xRpBase.AddMinutes($Min)
    [pscustomobject]@{ Next = $next; Pushes = @($script:XJoins | Select-Object -Skip $n0 | ForEach-Object { Get-JoinPush $_ }) }
}
$xRpRead = { param([string]$Path) $r = Read-ChatqJson $Path; @(@($r.repingAt) | Where-Object { $_ }).Count }
$xRpPaths = [System.Collections.Generic.List[string]]::new()
$xRpA = & $xRpJob 'rpa1'
$xRpPaths.Add($xRpA)
$rpOff = & $xRpRun 600
Check 'reping off: nothing sent however long a job waits, and no next time to stay up for' ($rpOff.Pushes.Count -eq 0 -and $null -eq $rpOff.Next -and (& $xRpRead $xRpA) -eq 0) "$($rpOff.Pushes.Count) $($rpOff.Next)"
$null = Set-ChatqNotifyConfig @{ Reping = '30' }
$rp0 = & $xRpRun 29
Check 'reping 30: at 29 minutes nothing, and the next is due at 30 - what keeps the watcher up' ($rp0.Pushes.Count -eq 0 -and $rp0.Next -and [Math]::Abs(($rp0.Next - $xRpBase.AddMinutes(30)).TotalSeconds) -lt 2 -and (& $xRpRead $xRpA) -eq 0) "$($rp0.Pushes.Count) $($rp0.Next)"
$rp1 = & $xRpRun 31
$xRpText1 = if ($rp1.Pushes.Count) { [string]$rp1.Pushes[0].Q['text'] } else { '' }
$xRpTitle1 = if ($rp1.Pushes.Count) { [string]$rp1.Pushes[0].Q['title'] } else { '' }
Check 'reping: at 31 minutes one needs input alert about the chat - still waiting on you, the reason, no "last"; recorded on the job; the next due 30 minutes on' ($rp1.Pushes.Count -eq 1 -and
    $xRpText1 -like '*still waiting on you*asks which branch*' -and $xRpText1 -notlike '*last reminder*' -and $xRpTitle1 -like '*Reping rpa1*' -and $rp1.Pushes[0].F['e'] -eq 'needs input' -and
    (& $xRpRead $xRpA) -eq 1 -and $rp1.Next -and [Math]::Abs(($rp1.Next - $xRpBase.AddMinutes(61)).TotalSeconds) -lt 2) "$($rp1.Pushes.Count) $xRpTitle1 | $xRpText1 | $($rp1.Next)"
$rp1b = & $xRpRun 32
Check 'reping: the same pass again, as after a restart (the record is on the job) - nothing twice' ($rp1b.Pushes.Count -eq 0 -and (& $xRpRead $xRpA) -eq 1) "$($rp1b.Pushes.Count)"
$rp2 = & $xRpRun 62
$xRpText2 = if ($rp2.Pushes.Count) { [string]$rp2.Pushes[0].Q['text'] } else { '' }
Check 'reping: 30 minutes after the first, a last one that says so, and no next time' ($rp2.Pushes.Count -eq 1 -and $xRpText2 -like '*still waiting on you*last reminder*' -and (& $xRpRead $xRpA) -eq 2 -and $null -eq $rp2.Next) "$($rp2.Pushes.Count) $xRpText2 | $($rp2.Next)"
$rp3 = & $xRpRun 400
Check 'reping: never more than two extra' ($rp3.Pushes.Count -eq 0 -and $null -eq $rp3.Next -and (& $xRpRead $xRpA) -eq 2) "$($rp3.Pushes.Count) $($rp3.Next)"
# answered, skipped, removed, run again: no more
$xRpB = & $xRpJob 'rpb2'; $xRpPaths.Add($xRpB)
$xRpC = & $xRpJob 'rpc3'; $xRpPaths.Add($xRpC)
$xRpD = & $xRpJob 'rpd4'; $xRpPaths.Add($xRpD)
$xRpE = & $xRpJob 'rpe5'; $xRpPaths.Add($xRpE)
$xRpF = & $xRpJob 'rpf6' 'needs-input' $xRpBase @($xRpBase.AddHours(-4), $xRpBase.AddHours(-3)); $xRpPaths.Add($xRpF)
foreach ($pp in $xRpA) { Remove-Item -LiteralPath $pp -Force }
foreach ($pair in @(@($xRpC, 'queued'), @($xRpD, 'skipped'), @($xRpE, 'running'))) {
    $o = Read-ChatqJson $pair[0]; $o.state = $pair[1]; Save-ChatqJson $pair[0] $o
}
Remove-Item -LiteralPath $xRpB -Force
$rp4 = & $xRpRun 31
$xRpIds = @($rp4.Pushes | ForEach-Object { [string]$_.Q['title'] })
Check 'reping: a job queued, skipped, running or removed is left alone; one that stopped again after earlier reminders (its endedAt is newer) is pinged afresh - only that one' ($rp4.Pushes.Count -eq 1 -and "$xRpIds" -like '*rpf6*' -and
    (& $xRpRead $xRpC) -eq 0 -and (& $xRpRead $xRpD) -eq 0 -and (& $xRpRead $xRpE) -eq 0 -and (& $xRpRead $xRpF) -eq 1) "$($rp4.Pushes.Count) $xRpIds"
# one that sat for days (the setting just turned on) is not pinged; one answered from the phone,
# its reply queued behind another job, is not either
$xRpG = & $xRpJob 'rpg7' 'needs-input' $xRpBase.AddHours(-30); $xRpPaths.Add($xRpG)
$xRpH = & $xRpJob 'rph8'; $xRpPaths.Add($xRpH)
$xRpI = & $xRpJob 'rpi9' 'queued'; $xRpPaths.Add($xRpI)
$xRpSid = 'abcd0000-0000-4000-8000-0000000000aa'
foreach ($pair in @(@($xRpH, $null), @($xRpI, $xRpBase.AddMinutes(1)))) {
    $o = Read-ChatqJson $pair[0]; Set-ChatqProp $o 'sessionId' $xRpSid
    if ($pair[1]) { Set-ChatqProp $o 'createdAt' $pair[1].ToUniversalTime().ToString('o') }
    Save-ChatqJson $pair[0] $o
}
$rp5 = & $xRpRun 31
Check 'reping: a needs input that stopped 30 hours ago is not pinged; one with a job queued on its chat since it stopped is not either' ($rp5.Pushes.Count -eq 0 -and (& $xRpRead $xRpG) -eq 0 -and (& $xRpRead $xRpH) -eq 0) "$($rp5.Pushes.Count) $($rp5.Next)"
# the loop's two branches (a pass runs the live loop elsewhere: tests/live/real-watch-b.ps1)
$xRpLoop = (Get-Command Invoke-ChatqWatchLoop).Definition
Check 'reping: the watch loop asks once a pass, stays up for a next time before ''queue empty'' and caps its wait at it' ($xRpLoop -match '\$repingAt = try \{ Invoke-ChatqReping \} catch \{ \$null \}' -and
    $xRpLoop -match '(?s)if \(\$repingAt\) \{.*?Wait-ChatqUntil \$wr\s+continue\s+\}\s+Write-ChatqWatchLog ''queue empty''' -and
    $xRpLoop -match '\$repingAt -and \$repingAt -lt \$wakeAt\) \{ \$wakeAt = \$repingAt \}') 'loop text'
# the clock seam is the default clock
$script:ChatqClockSeam = $xRpBase.AddMinutes(100)
$n0 = $script:XJoins.Count
$rpSeam = Invoke-ChatqReping
$script:ChatqClockSeam = $null
Check 'reping: with no -Now the clock is Get-ChatqNow''s - the seam at 100 minutes sends the last one' (($script:XJoins.Count - $n0) -eq 1 -and (& $xRpRead $xRpF) -eq 2 -and $null -eq $rpSeam) "$($script:XJoins.Count - $n0) $rpSeam"
foreach ($pp in $xRpPaths) { Remove-Item -LiteralPath $pp -Force -EA SilentlyContinue }
Get-ChildItem -LiteralPath $xRpAside -Filter '*.json' -File | Move-Item -Destination $script:ChatqQueueDir -Force
Remove-Item -LiteralPath $xRpAside -Recurse -Force -EA SilentlyContinue
$null = Set-ChatqNotifyConfig @{ Reping = 'off' }

# --- put it all back -------------------------------------------------------------------------
& $xClean
Restore-TestFile $script:ChatqConfigPath $xCfgWas
Remove-Item -LiteralPath $xHook -Force -EA SilentlyContinue
Remove-Item -Path (Join-Path $script:ChatqOutboxDir '*') -Force -EA SilentlyContinue
$script:ChatqJoinSeam = $xWas.Join
$script:ChatqIdleSeam = $xWas.Idle
$script:ChatqLiveSendSeam = $xWas.Send
$script:ChatqSpawn = $xWas.Spawn
$script:ChatqReplyPollSeam = $xWas.Poll
$script:ChatqForeground = $xWas.Fg
$script:ChatqClockSeam = $null
$script:ChatqHeldKickSeam = $null
$script:ChatqUsageSent = @{}; $script:ChatqPhoneWakeAt = $null; $script:ChatqSummaryTriedAt = $null; $script:ChatqSendingSummary = $false
$script:ChatqReplySeen = @{}; $script:ChatqReplyHandled = @{}; $script:ChatqReplyPolledAt = $null
