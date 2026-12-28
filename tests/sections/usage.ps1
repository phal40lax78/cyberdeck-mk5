# tests/sections/usage.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'usage'
# Read here again, not left as sandbox.ps1 set them when the whole run began:
# the stand-in replies' resets are ahead of these, and a run that got here
# hours on found its 5 hour window already reset.
$now = [DateTimeOffset]::UtcNow
$cxReset = '"resets_at":' + $future
$future = $now.AddHours(2).ToUnixTimeSeconds()
# the sandbox's Codex rollout holds the old one: moved on with the rest, its
# time on disk left as it was
$cxWritten = (Get-Item -LiteralPath $cxPath).LastWriteTime
[System.IO.File]::WriteAllText($cxPath, [System.IO.File]::ReadAllText($cxPath, $utf8).Replace($cxReset, '"resets_at":' + $future), $utf8)
(Get-Item -LiteralPath $cxPath).LastWriteTime = $cxWritten
$fetched = [DateTimeOffset]::Now.AddMinutes(-20).ToUnixTimeMilliseconds()
$cj = '{"numStartups":3,"cachedUsageUtilization":{"fetchedAtMs":' + $fetched + ',"utilization":{"limits":[' +
'{"kind":"session","percent":83,"resets_at":"' + $now.AddHours(2).ToString('o') + '","scope":null},' +
'{"kind":"weekly_all","percent":41,"resets_at":"' + $now.AddDays(3).ToString('o') + '","scope":null},' +
'{"kind":"weekly_scoped","percent":0,"resets_at":null,"scope":{"model":{"display_name":"Fable"}}}]}},"other":1}'
[System.IO.File]::WriteAllText((Join-Path $claudeHome '.claude.json'), $cj, $utf8)
$u = @(Get-ChatqUsage)
$ucl = @($u | Where-Object { $_.Provider -eq 'Claude' })[0]
$ucx = @($u | Where-Object { $_.Provider -eq 'Codex' })[0]
Check 'Claude''s usage from its own cache, with how old it is' ($ucl -and ($ucl.Parts -join ',') -eq '5h 83%,week 41%' -and $ucl.AsOf) "$($ucl.Parts -join ',') $($ucl.AsOf)"
# The endpoint's resets_at jitters around the reset: 12:59:59.855 read
# 21:59 in Seoul on one fetch and 22:00 on the next
$jit = @(ConvertFrom-ChatqUtilization ('{"limits":[{"kind":"session","percent":10,"resets_at":"2026-10-06T12:59:59.855638+00:00"},' +
        '{"kind":"weekly_all","percent":5,"resets_at":"2026-10-11T17:00:00.462+00:00"}]}' | ConvertFrom-Json))
$jitU = @($jit | ForEach-Object { $_.ResetsAt.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffffff') })
$half = (ConvertTo-ChatqResetDate '2026-10-06T12:59:29.999+00:00').ToUniversalTime().ToString('HH:mm:ss.fff')
Check 'Claude''s usage: a reset a moment either side of the minute is that minute, never the one before' (
    ($jitU -join ',') -eq '2026-10-06T13:00:00.0000000,2026-10-11T17:00:00.0000000' -and $half -eq '12:59:00.000' -and
    $jit[0].ResetsAt.Kind -eq [System.DateTimeKind]::Local -and $null -eq (ConvertTo-ChatqResetDate $null)) "$($jitU -join ',') / $half"
Check 'Codex''s from the newest rollout that has any' ($ucx -and $ucx.Parts[0] -like '5h 100%, resets *' -and $ucx.Parts[1] -eq 'week 12%') "$($ucx.Parts -join ',')"
# One reader for Codex's rate_limits (Read-ChatqCodexLimitSnapshot), where
# three copies matched the compact '"rate_limits":{' alone: spaced JSON as
# well, newest first, past a half-written last line and a snapshot with no
# window, and never a mention quoted inside a reply
$cxT = { param($ago) $now.AddMinutes(-$ago).ToString('o') }
$cxSpaced = '{"timestamp": "' + (& $cxT 30) + '", "type": "event_msg", "payload": {"type": "token_count", "rate_limits": {"limit_id": "codex", "primary": {"used_percent": 42.0, "window_minutes": 300, "resets_at": ' + $future + '}, "secondary": null, "plan_type": "plus", "rate_limit_reached_type": null}}}'
$snSp = Read-ChatqCodexLimitSnapshot ($cxSpaced + "`n")
Check 'codex limits: spaced JSON is read as compact is - its window, plan and record time' (
    $snSp -and @($snSp.Limits).Count -eq 1 -and $snSp.Limits[0].Label -eq '5h' -and $snSp.Limits[0].Type -eq 'five_hour' -and $snSp.Limits[0].Percent -eq 42 -and
    $snSp.PlanType -eq 'plus' -and $null -eq $snSp.Reached -and $snSp.At -and [Math]::Abs(($snSp.At - $now.AddMinutes(-30).LocalDateTime).TotalSeconds) -lt 2) "$($snSp | ConvertTo-Json -Depth 4 -Compress)"
$cxGood = '{"timestamp":"' + (& $cxT 20) + '","type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_percent":7.0,"window_minutes":10080,"resets_at":' + $future + '},"secondary":null,"plan_type":"free","rate_limit_reached_type":"rate_limit_reached"}}}'
$cxMention = '{"timestamp":"' + (& $cxT 15) + '","type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"it reads \"rate_limits\":{\"primary\":{\"used_percent\":99}} from the tail"}]}}'
$cxEmpty = '{"timestamp":"' + (& $cxT 10) + '","type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":null,"secondary":null,"plan_type":"free"}}}'
$cxTorn = '{"timestamp":"' + (& $cxT 5) + '","type":"event_msg","payload":{"type":"token_count","rate_limits":{"limit_id":"codex","primary":{"used_perc'
$snMix = Read-ChatqCodexLimitSnapshot (@($cxGood, $cxMention, $cxEmpty, $cxTorn) -join "`n")
Check 'codex limits: the newest readable snapshot with a window - past a torn last line, one with none and a quoted mention' (
    $snMix -and @($snMix.Limits).Count -eq 1 -and $snMix.Limits[0].Label -eq 'week' -and $snMix.Limits[0].Type -eq 'weekly' -and $snMix.Limits[0].Percent -eq 7 -and
    $snMix.PlanType -eq 'free' -and $snMix.Reached -eq 'rate_limit_reached' -and [Math]::Abs(($snMix.At - $now.AddMinutes(-20).LocalDateTime).TotalSeconds) -lt 2) "$($snMix | ConvertTo-Json -Depth 4 -Compress)"
Check 'codex limits: none in a reply''s quoted mention, a windowless snapshot or nothing' (
    $null -eq (Read-ChatqCodexLimitSnapshot $cxMention) -and $null -eq (Read-ChatqCodexLimitSnapshot $cxEmpty) -and $null -eq (Read-ChatqCodexLimitSnapshot '')) ''
# and its three readers agree: once the overlay went on to an older rollout
# where chatqlist and the limit check stopped at a snapshot with no window
$cxSpHome = Join-Path $sb 'codex-spaced'
$cxSpDir = Join-Path $cxSpHome 'sessions\2026\09\21'
$null = New-Item -ItemType Directory -Path $cxSpDir -Force
$cxOld = Join-Path $cxSpDir 'rollout-2026-09-21T08-00-00-01900000-0000-7000-8000-0000000000a1.jsonl'
$cxNew = Join-Path $cxSpDir 'rollout-2026-09-21T09-00-00-01900000-0000-7000-8000-0000000000a2.jsonl'
$cxFull = '{"timestamp": "' + (& $cxT 40) + '", "type": "event_msg", "payload": {"type": "token_count", "rate_limits": {"limit_id": "codex", "primary": {"used_percent": 100.0, "window_minutes": 300, "resets_at": ' + $future +
'}, "secondary": {"used_percent": 12.0, "window_minutes": 10080, "resets_at": ' + $now.AddDays(3).ToUnixTimeSeconds() + '}, "plan_type": "plus"}}}'
[System.IO.File]::WriteAllText($cxOld, $cxFull + "`n", $utf8)
(Get-Item -LiteralPath $cxOld).LastWriteTime = (Get-Date).AddMinutes(-40)
# a newer thread cut off before its first reply has no snapshot at all:
# the block still comes from the one before it
$cxBare = Join-Path $cxSpDir 'rollout-2026-09-21T10-00-00-01900000-0000-7000-8000-0000000000a3.jsonl'
[System.IO.File]::WriteAllText($cxBare, '{"timestamp":"' + (& $cxT 5) + '","type":"session_meta","payload":{"id":"01900000-0000-7000-8000-0000000000a3"}}' + "`n", $utf8)
(Get-Item -LiteralPath $cxBare).LastWriteTime = (Get-Date).AddMinutes(-5)
$xBare = Get-ChatqCodexBlock $cxSpHome
# but a newer snapshot with no window is the account's newest word: the old
# full window blocks nothing, though it is still what usage shows
[System.IO.File]::WriteAllText($cxNew, $cxEmpty + "`n", $utf8)
(Get-Item -LiteralPath $cxNew).LastWriteTime = (Get-Date).AddMinutes(-10)
$xSp = Get-ChatqCodexBlock $cxSpHome
$ovSp = Read-ChatqCodexUsage @(Get-ChildItem -LiteralPath $cxSpDir -Filter *.jsonl -File | Sort-Object LastWriteTime -Descending)
$uSp = @(@(Get-ChatqUsage -CodexHome $cxSpHome) | Where-Object { $_.Provider -eq 'Codex' })[0]
# One home per reader (F4): Get-ChatqUsage and the overlay read the home
# chatq lists Codex chats from, or the one handed to them - never a
# CODEX_HOME the shell set after chatq loaded
$cxHomeWas = $env:CODEX_HOME
try {
    $env:CODEX_HOME = $cxSpHome
    $uEnv = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Codex' })[0]
}
finally { $env:CODEX_HOME = $cxHomeWas }
$ovHomeCtx = New-ChatOverlayContext -CodexHome $cxSpHome
# Codex only: nothing here may ask the Claude usage endpoint or gh
$ovHomeCtx.Config.liveUsage = $false
$ovHomeCtx.Config.copilotUsage = $false
$ovHome = @(@(Update-ChatOverlayUsage $ovHomeCtx $false) | Where-Object { $_.provider -eq 'Codex' })[0]
$ovDefCtx = New-ChatOverlayContext
Check 'codex usage: a home of its own - -CodexHome is read, a CODEX_HOME set after loading is not, and the overlay context keeps its own' (
    $uEnv -and $uEnv.Parts[0] -like '5h 100%, resets *' -and $uEnv.Parts[1] -eq 'week 12%' -and $uEnv.AsOfAt -ne $uSp.AsOfAt -and
    $ovHomeCtx.CodexHome -eq $cxSpHome -and $ovDefCtx.CodexHome -eq $script:ChatCodexHome -and
    $ovHome -and (@($ovHome.windows | ForEach-Object label) -join ',') -eq '5h,week' -and [Math]::Abs($ovHome.at - (ConvertTo-ChatOverlayMs $xBare.At)) -lt 1000) (
    "env: $($uEnv.Parts -join ',') $($uEnv.AsOfAt) / -CodexHome: $($uSp.AsOfAt) / ctx: $($ovHomeCtx.CodexHome) $(@($ovHome.windows | ForEach-Object label) -join ',')")
Remove-Item -LiteralPath $cxSpHome -Recurse -Force -EA SilentlyContinue
Check 'codex limits: the limit check, the overlay and chatqlist read one spaced snapshot, past a newer rollout with none' (
    $xBare -and $xBare.Type -eq 'five_hour' -and [Math]::Abs(($xBare.Until - [DateTimeOffset]::FromUnixTimeSeconds($future).LocalDateTime).TotalSeconds) -lt 2 -and $xBare.At -and
    $ovSp -and (@($ovSp.Windows | ForEach-Object Label) -join ',') -eq '5h,week' -and [Math]::Abs(($ovSp.At - $xBare.At).TotalSeconds) -lt 1 -and
    $uSp -and $uSp.Parts[0] -like '5h 100%, resets *' -and $uSp.Parts[1] -eq 'week 12%') "$($xBare.Type) / $(@($ovSp.Windows | ForEach-Object Label) -join ',') / $($uSp.Parts -join ',')"
Check 'codex limits: a newer snapshot with no window lifts the block an older full one would set - usage still shows the older figure' (
    $null -eq $xSp -and $uSp -and $uSp.Parts[0] -like '5h 100%, resets *') "block: $($xSp | ConvertTo-Json -Compress) / usage: $($uSp.Parts -join ',')"
# The overlay's own live figure, when newer than that cache: the phone's
# status read the cache 35 minutes old while the overlay had 62%
$ovWas = Read-TestFile $script:ChatOverlayPath
$ovSnap = { param($minsAgo) '{"header":{"usage":[{"provider":"Claude","source":"live","at":' + [DateTimeOffset]::Now.AddMinutes(-$minsAgo).ToUnixTimeMilliseconds() +
    ',"windows":[{"label":"5h","percent":62},{"label":"week","percent":22}]},{"provider":"Copilot","source":"live","at":1,"windows":[]}]}}' }
[System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $ovSnap 2), $utf8)
$ulive = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Claude' })
[System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $ovSnap 40), $utf8)
$uold = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Claude' })
[System.IO.File]::WriteAllText($script:ChatOverlayPath, '{"header":{"usage":[]}}', $utf8)
$unone = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Claude' })
Restore-TestFile $script:ChatOverlayPath $ovWas
Check 'Claude''s usage: the overlay''s live figure where it is newer than the cache, the cache where it is older or there is none - one Claude line either way' (
    $ulive.Count -eq 1 -and ($ulive[0].Parts -join ',') -eq '5h 62%,week 22%' -and ($ulive[0].AsOfAt -gt $ucl.AsOfAt) -and
    $uold.Count -eq 1 -and ($uold[0].Parts -join ',') -eq '5h 83%,week 41%' -and
    $unone.Count -eq 1 -and ($unone[0].Parts -join ',') -eq '5h 83%,week 41%') "$($ulive[0].Parts -join ',') / $($uold[0].Parts -join ',') / $($unone[0].Parts -join ',')"
# Copilot's and Antigravity's: the overlay's answer alone, an old one with
# when it was read, one with no window left out
$ovWas = Read-TestFile $script:ChatOverlayPath
$uoMs = { param($min) [DateTimeOffset]::Now.AddMinutes($min).ToUnixTimeMilliseconds() }
try {
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, ('{"header":{"usage":[{"provider":"Copilot","source":"live","at":' + (& $uoMs -2) + ',"windows":[{"label":"chat","percent":0},{"label":"code","percent":7}]},' +
        '{"provider":"Antigravity","source":"live","at":' + (& $uoMs -40) + ',"windows":[{"label":"week","percent":12,"resetsAt":' + (& $uoMs 129.5) + '}]}]}}'), $utf8)
    $uoAll = @(Get-ChatqUsage)
    $uoShown = (Write-ChatqList 6>&1 | Out-String -Width 400)
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, '{"header":{"usage":[{"provider":"Copilot","source":"live","at":1,"windows":[]}]}}', $utf8)
    $uoNone = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -in 'Copilot', 'Antigravity' })
}
finally { Restore-TestFile $script:ChatOverlayPath $ovWas }
$uoEnd = @($uoAll | Select-Object -Last 2)
Check 'Copilot''s and Antigravity''s usage: the overlay''s answer, after Claude and Codex, in chatqlist too; one with no window left out' (
    (@($uoEnd | ForEach-Object { "$($_.Provider) $($_.Parts -join ',')" }) -join '|') -eq 'Copilot chat 0%,code 7%|Antigravity week 12%' -and
    $uoShown -like '*Copilot chat 0% * code 7% (as of *Antigravity week 12% (2h*m) (as of * - stale)*' -and $uoNone.Count -eq 0) (
    @($uoShown -split "`n" | Where-Object { $_ -like '*usage*' }) -join '')
# Codex's the same way, from codex app-server's answer the overlay keeps -
# but only for the home the overlay asked under, which the figure names: the
# overlay is a process of its own, with its launcher's CODEX_HOME
$cxMyHome = Get-ChatqHomeDir 'codex' $script:ChatCodexHome
$cxLiveSnap = { param($minsAgo, $home2) '{"header":{"usage":[{"provider":"Codex","source":"live","at":' + [DateTimeOffset]::Now.AddMinutes(-$minsAgo).ToUnixTimeMilliseconds() +
    $(if ($home2) { ',"home":' + (ConvertTo-Json ([string]$home2)) } else { '' }) +
    ',"plan":"free","windows":[{"label":"month","percent":100,"resetsAt":' + [DateTimeOffset]::Now.AddDays(9).ToUnixTimeMilliseconds() + '},{"label":"week","percent":3,"resetsAt":' +
    [DateTimeOffset]::Now.AddMinutes(-1).ToUnixTimeMilliseconds() + '}]}]}}' }
$cxOther = Join-Path $sb 'codex-other-home'
$null = New-Item -ItemType Directory -Path $cxOther -Force
try {
    # the home written another way - its case and a slash at the end - is the same one
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $cxLiveSnap 1 ($cxMyHome.ToUpperInvariant() + '\')), $utf8)
    $uxLive = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Codex' })
    $uxOther = @(@(Get-ChatqUsage -CodexHome $cxOther) | Where-Object { $_.Provider -eq 'Codex' })
    # an overlay started under another home, read by a caller that names
    # none: the caller's own home, not the overlay's account
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $cxLiveSnap 1 $cxOther), $utf8)
    $uxTheirs = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Codex' })
    # and a figure that names no home - an older overlay's - is never taken
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $cxLiveSnap 1 $null), $utf8)
    $uxNoHome = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Codex' })
    $ageMins = [Math]::Max(1, [int]((Get-Date) - $ucx.AsOfAt).TotalMinutes + 60)
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $cxLiveSnap $ageMins $cxMyHome), $utf8)
    $uxOld = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Codex' })
}
finally {
    Restore-TestFile $script:ChatOverlayPath $ovWas
    Remove-Item -LiteralPath $cxOther -Recurse -Force -EA SilentlyContinue
}
Check 'Codex''s usage: the overlay''s live answer where it is newer than the rollout - a full window with its reset, one reset since at 0% - never for another home' (
    $uxLive.Count -eq 1 -and $uxLive[0].Parts[0] -like 'month 100%, resets *' -and $uxLive[0].Parts[1] -eq 'week 0%' -and $uxLive[0].AsOfAt -gt $ucx.AsOfAt -and
    $uxOther.Count -eq 0 -and
    $uxOld.Count -eq 1 -and ($uxOld[0].Parts -join ',') -eq ($ucx.Parts -join ',')) "$($uxLive[0].Parts -join ',') / $($uxOther.Count) / $($uxOld[0].Parts -join ',')"
Check 'Codex''s usage: an overlay''s live answer asked under another home, or naming none, is not taken by a caller that names no home' (
    $uxTheirs.Count -eq 1 -and ($uxTheirs[0].Parts -join ',') -eq ($ucx.Parts -join ',') -and
    $uxNoHome.Count -eq 1 -and ($uxNoHome[0].Parts -join ',') -eq ($ucx.Parts -join ',')) "$($uxTheirs[0].Parts -join ',') / $($uxNoHome[0].Parts -join ',')"
$shown = (Write-ChatqList 6>&1 | Out-String -Width 400)
Check 'chatqlist shows it' ($shown -like '*usage  Claude 5h 83%*') ''
# Both caches refresh only when their own tool runs, so the numbers can be
# older than what the status line above them says - and a lane limited right
# now cannot be at 83% of a window it has spent.
$was = Get-ChatqState
Save-ChatqJson $script:ChatqStatePath ([ordered]@{
        pid = $PID; blocked = @{ claude = @{ until = (Get-Date).AddHours(1).ToUniversalTime().ToString('o'); type = 'five_hour'; source = 'transcript' } }; outage = @{}
    })
$shown = Lock-Queue { Write-ChatqList 6>&1 | Out-String -Width 400 }
Check 'a limited account reads 5h limited, never a percent from before it' ($shown -like '*Claude 5h limited*' -and $shown -notlike '*5h 83%*') (@($shown -split "`n" | Where-Object { $_ -like '*usage*' }) -join '')
# and only the window that is blocked: a week gone says nothing about the 5 h
Save-ChatqJson $script:ChatqStatePath ([ordered]@{
        pid = $PID; blocked = @{ claude = @{ until = (Get-Date).AddDays(2).ToUniversalTime().ToString('o'); type = 'weekly_all'; source = 'transcript' } }; outage = @{}
    })
$shown = Lock-Queue { Write-ChatqList 6>&1 | Out-String -Width 400 }
Check 'a weekly limit leaves the 5 h figure alone' ($shown -like '*Claude 5h 83%*' -and $shown -like '*week limited*') (@($shown -split "`n" | Where-Object { $_ -like '*usage*' }) -join '')
Save-ChatqJson $script:ChatqStatePath $was
# Pace: when a window runs out at the average pace since it opened, if
# that is before its reset. Fixed times throughout, never the clock.
$pt = [datetime]'2026-10-06T12:00:00'
$pRun = Get-ChatqUsagePace -Label '5h' -Percent 60 -ResetsAt $pt.AddHours(3) -AsOf $pt -Now $pt
$pLate = Get-ChatqUsagePace -Label '5h' -Percent 20 -ResetsAt $pt.AddHours(3) -AsOf $pt -Now $pt
$pLow = Get-ChatqUsagePace -Label '5h' -Percent 5 -ResetsAt $pt.AddHours(3) -AsOf $pt -Now $pt
$pEarly = Get-ChatqUsagePace -Label '5h' -Percent 60 -ResetsAt $pt.AddMinutes(290) -AsOf $pt -Now $pt
$pLim = Get-ChatqUsagePace -Label '5h' -Percent 60 -ResetsAt $pt.AddHours(3) -AsOf $pt -Now $pt -Limited
$pFull = Get-ChatqUsagePace -Label '5h' -Percent 100 -ResetsAt $pt.AddHours(3) -AsOf $pt -Now $pt
$pNearly = Get-ChatqUsagePace -Label '5h' -Percent 99.6 -ResetsAt $pt.AddHours(3) -AsOf $pt -Now $pt
$pTen = Get-ChatqUsagePace -Label '5h' -Percent 9.6 -ResetsAt $pt.AddMinutes(280) -AsOf $pt -Now $pt
$pGone = Get-ChatqUsagePace -Label '5h' -Percent 60 -ResetsAt $pt.AddMinutes(-1) -AsOf $pt.AddHours(-1) -Now $pt
$pPast = Get-ChatqUsagePace -Label '5h' -Percent 60 -ResetsAt $pt.AddHours(3) -AsOf $pt.AddHours(-1) -Now $pt
$pWeek = Get-ChatqUsagePace -Label 'week' -Percent 75 -ResetsAt $pt.AddDays(3) -AsOf $pt -Now $pt
$pModel = Get-ChatqUsagePace -Label 'Opus week' -Percent 25 -ResetsAt $pt.AddDays(3) -AsOf $pt -Now $pt
# Codex's month is not a week: taken as one, its last days overstate the pace
$pMonth = Get-ChatqUsagePace -Label 'month' -Percent 75 -ResetsAt $pt.AddDays(3) -AsOf $pt -Now $pt
Check 'usage pace: none for a window whose length is not known (a month)' ($null -eq $pMonth) "$pMonth"
Check 'usage pace: 60% of the 5 h window after 2 h, 3 h left - out at 1 h 20 min, before the reset' (
    $pRun -and $pRun -eq $pt.AddMinutes(80)) "$pRun"
Check 'usage pace: none after the reset, under 10%, in the first 15 min, limited, full, reset already, or already past' (
    $null -eq $pLate -and $null -eq $pLow -and $null -eq $pEarly -and $null -eq $pLim -and $null -eq $pFull -and $null -eq $pGone -and $null -eq $pPast) (
    @($pLate, $pLow, $pEarly, $pLim, $pFull, $pGone, $pPast) -join ' / ')
Check 'usage pace: the percent counts as it is shown - none for 99.6, which reads 100%; one for 9.6, which reads 10%' (
    $null -eq $pNearly -and $pTen) "$pNearly / $pTen"
Check 'usage pace: a week window is 7 days, a model''s week too - 75% after 4 of 7 days runs out 32 h on; 25% does not' (
    $pWeek -and $pWeek -eq $pt.AddHours(32) -and $null -eq $pModel) "$pWeek / $pModel"
$pFresh = Get-ChatqUsagePace -Label 'week' -Percent 40 -ResetsAt $pt.AddDays(7).AddHours(-8) -AsOf $pt -Now $pt
$pPastFloor = Get-ChatqUsagePace -Label 'week' -Percent 40 -ResetsAt $pt.AddDays(7).AddHours(-9) -AsOf $pt -Now $pt
Check 'usage pace: none under 5% of a week gone (8 h), one past it (9 h, out 13.5 h on)' (
    $null -eq $pFresh -and $pPastFloor -and $pPastFloor -eq $pt.AddHours(13.5)) "$pFresh / $pPastFloor"
# chatqlist: a fast window says when, a slow one beside it nothing. The reset
# is on a whole minute, as the cache is read, so the clock time is exact.
# The clock is read here, not taken from $now (set when the section began):
# a figure 10 minutes old is "stale" and gets no pace (Write-ChatqList), and
# a slow run - CI's - ages $now past that.
$pNow = [DateTimeOffset]::Now
$pReset = [DateTimeOffset]::new($pNow.Year, $pNow.Month, $pNow.Day, $pNow.Hour, $pNow.Minute, 0, $pNow.Offset).AddHours(3)
$pFetched = $pReset.AddHours(-3).ToUnixTimeMilliseconds()
$pcj = '{"numStartups":3,"cachedUsageUtilization":{"fetchedAtMs":' + $pFetched + ',"utilization":{"limits":[' +
'{"kind":"session","percent":60,"resets_at":"' + $pReset.ToString('o') + '","scope":null},' +
'{"kind":"weekly_all","percent":18,"resets_at":"' + $pReset.AddDays(3).ToString('o') + '","scope":null}]}},"other":1}'
[System.IO.File]::WriteAllText((Join-Path $claudeHome '.claude.json'), $pcj, $utf8)
$pShown = (Write-ChatqList 6>&1 | Out-String -Width 400)
$pExp = Format-ChatqClockTime $pReset.LocalDateTime.AddMinutes(-100)
Check 'chatqlist: each window with the time left until it resets; one that runs out before that says when, one that does not says nothing' (
    $pShown -like "*Claude 5h 60% (?h*m) - runs out ~$pExp $($script:ChatqDot) week 18% (3d?h) (as of *" -and $pShown -notlike '*week 18% (3d?h) - runs out*') (
    @($pShown -split "`n" | Where-Object { $_ -like '*usage*' }) -join '')
[System.IO.File]::WriteAllText((Join-Path $claudeHome '.claude.json'),
    $cj.Replace("$fetched", [string]([DateTimeOffset]::Now.AddHours(-3).ToUnixTimeMilliseconds())), $utf8)
$shown = (Write-ChatqList 6>&1 | Out-String -Width 400)
Check 'a reading hours old is marked stale' ($shown -match 'as of [^)]+ - stale') (@($shown -split "`n" | Where-Object { $_ -like '*usage*' }) -join '')
# One reader and one rule from a window to its text, for the cache and the
# overlay's live figure alike (Get-ChatqUsage). Resets on a whole minute, as
# the cache is read, so the clock in the text is exact.
$cjWas = Read-TestFile (Join-Path $claudeHome '.claude.json')
$ovWas = Read-TestFile $script:ChatOverlayPath
$uAhead = [DateTimeOffset]::new($pReset.Ticks, $pReset.Offset)
$uGone = $uAhead.AddHours(-4)
$uAt = $uAhead.LocalDateTime
$uClock = if ($uAt.Date -eq (Get-Date).Date) { $uAt.ToString('HH:mm') } else { $uAt.ToString('ddd HH:mm', [System.Globalization.CultureInfo]::InvariantCulture) }
$uCache = { param($utilization)
    [System.IO.File]::WriteAllText((Join-Path $claudeHome '.claude.json'),
        ('{"cachedUsageUtilization":{"fetchedAtMs":' + [DateTimeOffset]::Now.AddMinutes(-30).ToUnixTimeMilliseconds() + ',"utilization":' + $utilization + '}}'), $utf8)
    @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Claude' })[0]
}
try {
    Remove-Item -LiteralPath $script:ChatOverlayPath -Force -EA SilentlyContinue
    $uOld = & $uCache ('{"five_hour":{"utilization":30,"resets_at":"' + $uAhead.ToString('o') + '"},"seven_day":{"utilization":7,"resets_at":"' + $uAhead.AddDays(3).ToString('o') + '"}}')
    $uScoped = & $uCache ('{"limits":[{"kind":"session","percent":12},{"kind":"weekly_scoped","percent":50,"scope":{"model":{"display_name":null}}},' +
        '{"kind":"weekly_scoped","percent":60,"scope":{"model":null}},{"kind":"weekly_scoped","percent":4,"scope":{"model":{"display_name":"Opus"}}}]}')
    $uFull = & $uCache ('{"limits":[{"kind":"session","percent":100,"resets_at":"' + $uAhead.ToString('o') + '","severity":"critical"},' +
        '{"kind":"weekly_all","percent":99.6,"resets_at":"' + $uAhead.ToString('o') + '","severity":"warning"},' +
        '{"kind":"weekly_scoped","percent":90,"resets_at":"' + $uGone.ToString('o') + '","severity":"critical","scope":{"model":{"display_name":"Opus"}}}]}')
    # the overlay's live figure, newer than that cache
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, ('{"header":{"usage":[{"provider":"Claude","source":"live","at":' + [DateTimeOffset]::Now.AddMinutes(-2).ToUnixTimeMilliseconds() +
        ',"windows":[{"label":"5h","percent":100,"limited":true,"severity":"critical","resetsAt":' + $uGone.ToUnixTimeMilliseconds() + '},' +
        '{"label":"week","percent":100,"severity":"critical","resetsAt":' + $uAhead.ToUnixTimeMilliseconds() + '},' +
        '{"label":"Opus week","percent":40,"limited":true,"severity":"warning","resetsAt":' + $uAhead.ToUnixTimeMilliseconds() + '}]}]}}'), $utf8)
    $uLiveFull = @(@(Get-ChatqUsage) | Where-Object { $_.Provider -eq 'Claude' })[0]
}
finally {
    Restore-TestFile $script:ChatOverlayPath $ovWas
    Restore-TestFile (Join-Path $claudeHome '.claude.json') $cjWas
}
Check 'Claude''s usage: a cache with no limits list is read by its five_hour and seven_day fields' (($uOld.Parts -join ',') -eq '5h 30%,week 7%') "$($uOld.Parts -join ',')"
Check 'Claude''s usage: a model''s weekly limit that names no model is left out, as on the panel' (($uScoped.Parts -join ',') -eq '5h 12%,Opus week 4%') "$($uScoped.Parts -join ',')"
$uFullW = @($uFull.Windows)
Check 'Claude''s usage from the cache: a full window says when it resets, one only rounding to 100 does not and is not limited, one past its reset reads 0% with no colour' (
    ($uFull.Parts -join '|') -eq "5h 100%, resets $uClock|week 100%|Opus week 0%" -and
    (@($uFullW | ForEach-Object Text) -join '|') -eq '5h 100%|week 100%|Opus week 0%' -and
    (@($uFullW | ForEach-Object { "$($_.Limited) $($_.Severity)" }) -join '|') -eq 'True critical|False warning|False ') (
    "$($uFull.Parts -join '|') / $(@($uFullW | ForEach-Object { "$($_.Limited) $($_.Severity)" }) -join '|')")
$uLiveW = @($uLiveFull.Windows)
Check 'Claude''s usage live: past its reset a window reads 0%, not limited; a full one says when it resets; the overlay''s limited flag stands' (
    ($uLiveFull.Parts -join '|') -eq "5h 0%|week 100%, resets $uClock|Opus week 40%" -and
    (@($uLiveW | ForEach-Object { "$($_.Percent) $($_.Limited) $($_.Severity)" }) -join '|') -eq '0 False |100 True critical|40 True warning') (
    "$($uLiveFull.Parts -join '|') / $(@($uLiveW | ForEach-Object { "$($_.Percent) $($_.Limited) $($_.Severity)" }) -join '|')")
# the panel's figure: a window that ended takes the server's colour with it
$uNow = Get-Date
$uEnded = [pscustomobject]@{ At = $uNow.AddMinutes(-1); Windows = @([pscustomobject]@{ Label = '5h'; Percent = 100; ResetsAt = $uNow.AddMinutes(-1); Severity = 'critical' }) }
$uBlock = @{ claude = [pscustomobject]@{ Until = $uNow.AddHours(1); Type = 'five_hour' } }
$uEndedW = @(foreach ($a in @(@('cache', @{}), @('live', $uBlock), @('cache', $uBlock))) { @((ConvertTo-ChatOverlayUsage 'Claude' $a[0] $uEnded $uNow '' $a[1]).windows)[0] })
Check 'a window past its reset is normal, not the server''s old critical - unless the watcher holds it limited' (
    (@($uEndedW | ForEach-Object { "$($_.percent) $($_.severity) $($_.limited)" }) -join '|') -eq '0 normal False|0 normal False|0 critical True') (
    "$(@($uEndedW | ForEach-Object { "$($_.percent) $($_.severity) $($_.limited)" }) -join '|')")

# The usage reserve (src/queue.ps1 Get-ChatqReserveHold): a window used past
# 100 minus its reserve holds a job back until it resets, a minute after.
# Fixed times, never the clock.
$rn = [datetime]'2026-10-06T12:00:00'
$rnMs = { param($d) [DateTimeOffset]::new($d).ToUnixTimeMilliseconds() }
$rnWin = { param($label, $pct, $resets) [pscustomobject]@{ label = $label; percent = $pct; resetsAt = $(if ($null -ne $resets) { & $rnMs $resets } else { $null }); limited = ($pct -ge 100) } }
$rnUse = { param($wins, $agoMin = 2, $stale = $false, $homeDir = $null, $prov = 'Claude')
    [pscustomobject]@{ provider = $prov; source = 'live'; at = (& $rnMs $rn.AddMinutes(-$agoMin)); stale = $stale; home = $homeDir; windows = @($wins) } }
$rnR = @{ '5h' = 20; week = 15 }
$r5 = $rn.AddHours(3)
$rw = $rn.AddDays(3)
$hRun = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 85 $r5), (& $rnWin 'week' 10 $rw))) -Reserve $rnR -Provider 'claude' -Now $rn
Check 'usage reserve: a 5 h window past the line holds until its reset and a minute - and says why' (
    $hRun -and $hRun.Until -eq $r5.AddSeconds(60) -and $hRun.Why -eq 'keeps 20% of 5h') "$($hRun.Until) $($hRun.Why)"
$hAt = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 80 $r5))) -Reserve $rnR -Provider 'claude' -Now $rn
$hUnder = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 79 $r5), (& $rnWin 'week' 84 $rw))) -Reserve $rnR -Provider 'claude' -Now $rn
Check 'usage reserve: the line itself holds (reserve 20 = 80% used), one percent under does not' ($hAt -and -not $hUnder) "$hAt / $hUnder"
$hWeek = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 10 $r5), (& $rnWin 'week' 85 $rw))) -Reserve $rnR -Provider 'claude' -Now $rn
$hBoth = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $r5), (& $rnWin 'week' 90 $rw))) -Reserve $rnR -Provider 'claude' -Now $rn
Check 'usage reserve: the weekly window holds too, and with both held the later reset wins' (
    $hWeek.Until -eq $rw.AddSeconds(60) -and $hWeek.Why -eq 'keeps 15% of week' -and $hBoth.Until -eq $rw.AddSeconds(60) -and $hBoth.Why -eq 'keeps 15% of week') "$($hWeek.Why) / $($hBoth.Why)"
$hOnly5 = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 10 $r5), (& $rnWin 'week' 99 $rw))) -Reserve @{ '5h' = 20 } -Provider 'claude' -Now $rn
$hNoCfg = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 99 $r5))) -Reserve $null -Provider 'claude' -Now $rn
Check 'usage reserve: a window with no reserve of its own holds nothing, nor does no reserve at all' (-not $hOnly5 -and -not $hNoCfg) "$hOnly5 / $hNoCfg"
$hModel = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 10 $r5), (& $rnWin 'Opus week' 99 $rw))) -Reserve $rnR -Provider 'claude' -Now $rn
Check 'usage reserve: a model''s own week limit holds up no other model' (-not $hModel) "$hModel"
$hStale = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $r5)) 2 $true) -Reserve $rnR -Provider 'claude' -Now $rn
$hOld = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $r5)) 31) -Reserve $rnR -Provider 'claude' -Now $rn
$hFresh = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $r5)) 29) -Reserve $rnR -Provider 'claude' -Now $rn
$hNone = Get-ChatqReserveHold -Usage @() -Reserve $rnR -Provider 'claude' -Now $rn
$hOther = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $r5))) -Reserve $rnR -Provider 'codex' -Now $rn
Check 'usage reserve: no hold on a stale figure, one over 30 minutes old, none at all or another provider''s' (
    -not $hStale -and -not $hOld -and $hFresh -and -not $hNone -and -not $hOther) "$hStale / $hOld / $hFresh / $hNone / $hOther"
$hPast = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $rn.AddMinutes(-1)))) -Reserve $rnR -Provider 'claude' -Now $rn
$hNull = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $null))) -Reserve $rnR -Provider 'claude' -Now $rn
Check 'usage reserve: a window whose reset and a minute are past, or whose reset is unknown, holds nothing' (-not $hPast -and -not $hNull) "$hPast / $hNull"
# the minute after a reset holds with no state: the figure still reads high
$hNow = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $rn))) -Reserve $rnR -Provider 'claude' -Now $rn
$hAgo30 = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $rn.AddSeconds(-30)))) -Reserve $rnR -Provider 'claude' -Now $rn
Check 'usage reserve: a reset this moment or 30 s ago still holds, until its reset and a minute' (
    $hNow -and $hNow.Until -eq $rn.AddSeconds(60) -and $hAgo30 -and $hAgo30.Until -eq $rn.AddSeconds(30)) "$($hNow.Until) / $($hAgo30.Until)"
$rnHome = Join-Path $sb 'reserve-home'
$hHomeNone = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $r5))) -Reserve $rnR -Provider 'claude' -JobHome $rnHome -Now $rn
$hHomeOther = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $r5)) 2 $false (Join-Path $sb 'reserve-other')) -Reserve $rnR -Provider 'claude' -JobHome $rnHome -Now $rn
$hHomeSame = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $r5)) 2 $false ($rnHome.ToUpperInvariant() + '\')) -Reserve $rnR -Provider 'claude' -JobHome $rnHome -Now $rn
$hHomeFree = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin '5h' 95 $r5)) 2 $false (Join-Path $sb 'reserve-other')) -Reserve $rnR -Provider 'claude' -Now $rn
Check 'usage reserve: a lane naming a home is held only by a figure asked under that home - none named, another, the same written another way, and a lane with no home' (
    -not $hHomeNone -and -not $hHomeOther -and $hHomeSame -and $hHomeFree) "$hHomeNone / $hHomeOther / $hHomeSame / $hHomeFree"

# Antigravity's usage, asked of agy itself (Start-ChatqAgyUsageFetch): the
# reader, the pass through the seam, and what a failure may say. Fixed times
# where a reset is read, never the clock.
$agFix = [System.IO.File]::ReadAllText((Join-Path (Join-Path $here 'fixtures') 'usage\agy-usage.json'), $utf8)
$agW = @(ConvertFrom-ChatqAgyUsage ($agFix | ConvertFrom-Json))
$agBadStatus = @(ConvertFrom-ChatqAgyUsage ($agFix.Replace('"status":"SUCCESS"', '"status":"ERROR"') | ConvertFrom-Json))
$agNoWeek = @(ConvertFrom-ChatqAgyUsage ($agFix.Replace('"window":"weekly"', '"window":"daily"') | ConvertFrom-Json))
Check 'agy usage: the weekly bucket is one week window - 100 minus what is left, its reset to the minute - and a status that is not SUCCESS or a bucket that is not weekly gives none' (
    $agW.Count -eq 1 -and $agW[0].Label -eq 'week' -and [Math]::Abs($agW[0].Percent - 9.2718) -lt 0.001 -and $agW[0].Severity -eq '' -and
    $agW[0].ResetsAt -eq (ConvertTo-ChatqResetDate '2026-12-24T08:12:24Z') -and -not $agBadStatus.Count -and -not $agNoWeek.Count) "$($agW | ConvertTo-Json -Compress) / $($agBadStatus.Count) / $($agNoWeek.Count)"

$agSeamWas = $script:ChatOverlayAgyUsageSeam
$agExeWas = $env:CHATQ_ANTIGRAVITY
$agLog = Join-Path $script:ChatqLogDir 'overlay.log'
$script:agAsked = 0
$agWeek = { @([pscustomobject]@{ Label = 'week'; Percent = 9.27; ResetsAt = (Get-Date).AddDays(3); Severity = '' }) }
$agNew = {
    $c = New-ChatOverlayContext
    # agy only: nothing here may ask the Claude usage endpoint, gh or codex
    $c.Config.liveUsage = $false
    $c.Config.copilotUsage = $false
    $c.Config.codexUsage = $false
    $c
}
$agOf = { param($c) @(@(Update-ChatOverlayUsage $c $false -WaitMs 15000) | Where-Object { $_.provider -eq 'Antigravity' })[0] }
try {
    $script:ChatOverlayAgyUsageSeam = { $script:agAsked++; @{ Ok = $true; Windows = (& $agWeek) } }
    $ag1 = & $agNew
    $ag1U = & $agOf $ag1
    $ag1St = Get-ChatOverlayUsageStatus $ag1U $false $null $null (Get-Date)
    Check 'agy usage live: the answer shows as Antigravity''s week, live, with no plan and no home - and the pass leaves no ask out' (
        $ag1U -and $ag1U.source -eq 'live' -and @($ag1U.windows).Count -eq 1 -and @($ag1U.windows)[0].label -eq 'week' -and @($ag1U.windows)[0].percent -eq 9 -and
        $null -eq $ag1U.home -and $null -eq $ag1U.plan -and -not $ag1U.why -and $ag1St -match '^\d\d:\d\d$' -and $null -eq $ag1.AgyFetch -and $script:agAsked -eq 1) "$($ag1U | ConvertTo-Json -Depth 4 -Compress) $ag1St $script:agAsked"
    # not asked again within 3 x usageSeconds
    $null = & $agOf $ag1
    $agMid = $script:agAsked
    $ag1.AgyTriedAt = (Get-Date).AddSeconds( - (3 * $ag1.Config.usageSeconds + 5))
    $null = & $agOf $ag1
    Check 'agy usage live: not asked again within 3 x usageSeconds, asked once they are past' ($agMid -eq 1 -and $script:agAsked -eq 2) "$agMid $script:agAsked"

    # any failure: its fixed words said and logged, 2 then 4 minutes
    $script:ChatOverlayAgyUsageSeam = { @{ Ok = $false; Status = 0; Why = 'agy exited 1'; Quiet = $false } }
    $ag2 = & $agNew
    $ag2U = & $agOf $ag2
    $ag2H1 = ($ag2.AgyHoldUntil - (Get-Date)).TotalSeconds
    $ag2.AgyHoldUntil = (Get-Date).AddSeconds(-1)
    $ag2.AgyTriedAt = $null
    $null = & $agOf $ag2
    $ag2H2 = ($ag2.AgyHoldUntil - (Get-Date)).TotalSeconds
    $ag2Logged = (Test-Path -LiteralPath $agLog) -and (Select-String -LiteralPath $agLog -SimpleMatch 'antigravity usage: agy exited 1' -Quiet)
    Check 'agy usage live: a failure is logged in fixed words, kept as the reason, and waits 2 then 4 minutes - no entry while there is no earlier answer' (
        -not $ag2U -and $ag2.AgyWhy -eq 'agy exited 1' -and $ag2.AgyFails -eq 2 -and $ag2H1 -gt 118 -and $ag2H1 -le 120 -and $ag2H2 -gt 238 -and $ag2H2 -le 240 -and $ag2Logged) "$($ag2.AgyWhy) $($ag2.AgyFails) $ag2H1 $ag2H2 $ag2Logged"
    # the refresh button lifts that wait
    $ag2.AgyTriedAt = (Get-Date).AddMinutes(-1)
    Request-ChatOverlayUsageRefresh $ag2
    Check 'agy usage live: the refresh button clears the wait and asks on the next pass' ($ag2.AgyHoldUntil -eq [datetime]::MinValue -and $null -eq $ag2.AgyTriedAt) "$($ag2.AgyHoldUntil) $($ag2.AgyTriedAt)"

    # a failure after an answer: the last answer stays, the reason beside it
    $script:ChatOverlayAgyUsageSeam = { @{ Ok = $true; Windows = (& $agWeek) } }
    $ag3 = & $agNew
    $null = & $agOf $ag3
    $script:ChatOverlayAgyUsageSeam = { @{ Ok = $false; Status = 0; Why = 'agy gave no answer in 20 s'; Quiet = $false } }
    $ag3.AgyTriedAt = $null
    $ag3U = & $agOf $ag3
    $ag3St = Get-ChatOverlayUsageStatus $ag3U $false $null $ag3.AgyHoldUntil (Get-Date)
    Check 'agy usage live: a failure after an answer keeps that answer, says why, and says when it retries' (
        $ag3U -and $ag3U.source -eq 'live' -and @($ag3U.windows)[0].percent -eq 9 -and $ag3U.why -eq 'agy gave no answer in 20 s' -and $ag3St -match '^\d\d:\d\d, retry \d\d:\d\d$') "$($ag3U.why) $ag3St"

    # no agy at all: nothing logged, nothing said, no entry, 30 minutes
    $script:ChatOverlayAgyUsageSeam = { @{ Ok = $false; Status = 0; Why = 'no agy CLI'; Quiet = $true } }
    $ag4 = & $agNew
    $ag4U = & $agOf $ag4
    $ag4H = ($ag4.AgyHoldUntil - (Get-Date)).TotalMinutes
    $ag4Quiet = -not (Test-Path -LiteralPath $agLog) -or -not (Select-String -LiteralPath $agLog -SimpleMatch 'no agy CLI' -Quiet)
    Check 'agy usage live: no agy is quiet - no entry, no reason, nothing logged - and waits 30 minutes' (
        -not $ag4U -and -not $ag4.AgyWhy -and $ag4Quiet -and $ag4H -gt 29 -and $ag4H -le 30) "$($ag4U | ConvertTo-Json -Compress) $($ag4.AgyWhy) $ag4Quiet $ag4H"

    # -AntigravityUsage off: never asked, an earlier answer not shown, an ask that is out ended
    $script:ChatOverlayAgyUsageSeam = { $script:agAsked++; @{ Ok = $true; Windows = (& $agWeek) } }
    $ag5 = & $agNew
    $ag5.Config.antigravityUsage = $false
    $ag5.AgyLive = [pscustomobject]@{ Windows = (& $agWeek); At = Get-Date }
    $agKill = [pscustomobject]@{ Killed = 0; Disposed = 0 }
    $agKill | Add-Member -MemberType ScriptMethod -Name Kill -Value { $this.Killed++ }
    $agKill | Add-Member -MemberType ScriptMethod -Name Dispose -Value { $this.Disposed++ }
    $ag5.AgyFetch = @{ Proc = $agKill }
    $agBefore = $script:agAsked
    # Stop-ChatqTree takes a real pid down with taskkill; the stand-in has none, so it is ended by its Kill
    $agStopWas = ${function:Stop-ChatqTree}
    ${function:Stop-ChatqTree} = { param($Process) $Process.Kill() }
    try { $ag5Out = @(@(Update-ChatOverlayUsage $ag5 $false) | Where-Object { $_.provider -eq 'Antigravity' }) }
    finally { ${function:Stop-ChatqTree} = $agStopWas }
    Check 'agy usage live off: never asked, an earlier answer not shown, and an ask that was out is killed and let go' (
        $script:agAsked -eq $agBefore -and -not $ag5Out.Count -and $null -eq $ag5.AgyFetch -and $agKill.Killed -eq 1 -and $agKill.Disposed -eq 1) "$script:agAsked $($ag5Out.Count) $($agKill.Killed) $($agKill.Disposed)"

    # agy's own text is never kept: a reply that carries a name and an email
    # in the fields the reader never reads, and a failing run's stderr, through
    # the real process path (a stand-in agy), end up in neither the log, the
    # reason nor the entry
    $script:ChatOverlayAgyUsageSeam = $null
    $agDir = Join-Path $sb 'agy-usage-fake'
    $null = New-Item -ItemType Directory -Path $agDir -Force
    $agMark = 'ZZMARK@example.com'
    $agMake = { param($out, $err, $exit)
        [System.IO.File]::WriteAllText((Join-Path $agDir 'out.txt'), $out, $utf8)
        [System.IO.File]::WriteAllText((Join-Path $agDir 'err.txt'), $err, $utf8)
        $f = Join-Path $agDir 'agy.cmd'
        [System.IO.File]::WriteAllText($f, ("@echo off`r`ntype `"%~dp0out.txt`"`r`ntype `"%~dp0err.txt`" 1>&2`r`nexit /b $exit`r`n"), [System.Text.Encoding]::ASCII)
        $f
    }
    $agReply = '{"status":"SUCCESS","response":"' + $agMark + '","command":{"data":{"groups":[{"name":"' + $agMark + '","description":"' + $agMark + '","buckets":[{"id":"w","name":"' + $agMark +
    '","window":"weekly","remaining_fraction":0.5,"reset_time":"' + [DateTime]::UtcNow.AddDays(3).ToString('yyyy-MM-ddTHH:mm:ssZ') + '","conversation_id":"' + $agMark + '"}]}]}}}'
    $env:CHATQ_ANTIGRAVITY = & $agMake $agReply ("signed in as $agMark`r`n") 0
    $ag6 = & $agNew
    $ag6U = & $agOf $ag6
    $env:CHATQ_ANTIGRAVITY = & $agMake ($agMark + "`r`n") ("error for $agMark`r`n") 1
    $ag7 = & $agNew
    $ag7U = & $agOf $ag7
    $agLogText = if (Test-Path -LiteralPath $agLog) { [System.IO.File]::ReadAllText($agLog, $utf8) } else { '' }
    $agAll = (($ag6U, $ag7U, $ag6.AgyWhy, $ag7.AgyWhy) | ConvertTo-Json -Depth 6 -Compress) + $agLogText
    Check 'agy usage: through a real process the figure is read, a failure says "agy exited 1", and no name or email of agy''s - stdout, stderr or its other fields - reaches the log, the reason or the entry' (
        $ag6U -and $ag6U.source -eq 'live' -and @($ag6U.windows)[0].label -eq 'week' -and @($ag6U.windows)[0].percent -eq 50 -and -not $ag6U.why -and
        -not $ag7U -and $ag7.AgyWhy -eq 'agy exited 1' -and $agLogText.Contains('antigravity usage: agy exited 1') -and -not $agAll.Contains('ZZMARK')) "$($ag6U | ConvertTo-Json -Depth 4 -Compress) / $($ag7.AgyWhy) / marker: $($agAll.Contains('ZZMARK'))"

    # an agy that reads its stdin first still answers at once: its stdin is
    # its own and closed, never the shell's console - inherited, it waited on
    # the console for good and held the caller's output pipe open (a shell's
    # cyberdeck -Print, the StrictMode probe in find-delete)
    $env:CHATQ_ANTIGRAVITY = & $agMake $agReply '' 0
    $agCmd = [System.IO.File]::ReadAllText($env:CHATQ_ANTIGRAVITY).Replace("@echo off`r`n", "@echo off`r`nset /p agIn=`r`n")
    [System.IO.File]::WriteAllText($env:CHATQ_ANTIGRAVITY, $agCmd, [System.Text.Encoding]::ASCII)
    $agSw = [System.Diagnostics.Stopwatch]::StartNew()
    $agF = Start-ChatqAgyUsageFetch
    $agRedir = $agF.Proc -and $agF.Proc.StartInfo.RedirectStandardInput
    $agD = $null
    while (-not $agD -and $agSw.Elapsed.TotalSeconds -lt 10) { $agD = Complete-ChatqAgyUsageFetch $agF -WaitMs 200 }
    if (-not $agD -and $agF.Proc) { try { Stop-ChatqTree $agF.Proc } catch {} }
    Check 'agy usage: agy gets a stdin of its own, closed - one that reads it first answers within 10 s, not waiting on the console' (
        $agRedir -and $agD -and $agD.Ok) "redirected $agRedir, $(if ($agD) { $agD | ConvertTo-Json -Depth 4 -Compress } else { 'no answer' }) in $([int]$agSw.Elapsed.TotalSeconds) s"
}
finally {
    $script:ChatOverlayAgyUsageSeam = $agSeamWas
    if ($null -eq $agExeWas) { Remove-Item env:CHATQ_ANTIGRAVITY -EA SilentlyContinue } else { $env:CHATQ_ANTIGRAVITY = $agExeWas }
    Remove-Item -LiteralPath (Join-Path $sb 'agy-usage-fake') -Recurse -Force -EA SilentlyContinue
}
# the reserve holds an Antigravity job on its week window, as any provider's
$agRn = [datetime]'2026-10-06T12:00:00'
$agHoldAt = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin 'week' 85 $agRn.AddDays(3))) 2 $false $null 'Antigravity') -Reserve @{ week = 15 } -Provider 'antigravity' -Now $agRn
$agHoldUnder = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin 'week' 84 $agRn.AddDays(3))) 2 $false $null 'Antigravity') -Reserve @{ week = 15 } -Provider 'antigravity' -Now $agRn
$agHoldOther = Get-ChatqReserveHold -Usage @(& $rnUse @((& $rnWin 'week' 99 $agRn.AddDays(3))) 2 $false $null 'Antigravity') -Reserve @{ week = 15 } -Provider 'claude' -Now $agRn
Check 'usage reserve: an Antigravity job is held on its week window at the line - till its reset and a minute - one percent under does not, and no other provider is held by it' (
    $agHoldAt -and $agHoldAt.Until -eq $agRn.AddDays(3).AddSeconds(60) -and $agHoldAt.Why -eq 'keeps 15% of week' -and -not $agHoldUnder -and -not $agHoldOther) "$($agHoldAt.Why) / $agHoldUnder / $agHoldOther"

# the setting: config.json's usage.reserve, as read and as chatq -Reserve writes it
$rcWas = Read-TestFile $script:ChatqConfigPath
$rcP = { param($t) $x = ConvertTo-ChatqReserve $t; if ($x) { "$($x['5h'])/$($x['week'])" } else { 'null' } }
Check 'chatq -Reserve: 5h=20,week=15 as written, a % after a number, one window alone, spaces for commas' (
    (& $rcP '5h=20,week=15') -eq '20/15' -and (& $rcP '5h=20%, week=15%') -eq '20/15' -and (& $rcP 'week=5') -eq '/5' -and (& $rcP '5h=20 week=15') -eq '20/15') (
    "$(& $rcP '5h=20,week=15') $(& $rcP '5h=20%, week=15%') $(& $rcP 'week=5') $(& $rcP '5h=20 week=15')")
Check 'chatq -Reserve: nothing half taken - 0, 100, a window twice, an unknown one, no number or nothing at all' (
    (& $rcP '5h=0') -eq 'null' -and (& $rcP '5h=100') -eq 'null' -and (& $rcP 'week=1,week=2') -eq 'null' -and (& $rcP 'month=5') -eq 'null' -and
    (& $rcP '5h=') -eq 'null' -and (& $rcP '5h=20,x') -eq 'null' -and (& $rcP '') -eq 'null' -and (& $rcP 'off') -eq 'null') ''
try {
    $rcCfg = Get-ChatqConfig
    Set-ChatqProp $rcCfg 'usage' ([pscustomobject]@{ soonMinutes = 7 })
    Save-ChatqJson $script:ChatqConfigPath $rcCfg
    $rcSet = (chatq -Reserve '5h=20,week=15' 6>&1 | Out-String).Trim()
    $rcAfter = Get-ChatqConfig
    $rcRead = Get-ChatqReserve
    $rcOne = (chatq -Reserve 'week=5' 6>&1 | Out-String).Trim()
    $rcOneRead = Get-ChatqReserve
    $rcBad = (chatq -Reserve '5h=100' 6>&1 | Out-String).Trim()
    $rcBadRead = Get-ChatqReserve
    $rcBeside = (chatq -Reserve '5h=20' -Prompt 'x' 6>&1 | Out-String).Trim()
    $rcBesideRead = Get-ChatqReserve
    $rcOff = (chatq -Reserve off 6>&1 | Out-String).Trim()
    $rcOffCfg = Get-ChatqConfig
}
finally { Restore-TestFile $script:ChatqConfigPath $rcWas }
Check 'chatq -Reserve sets usage.reserve in config.json and says so, the rest of usage as it was' (
    $rcSet -eq 'reserve: keeps 20% of 5h and 15% of week free for you' -and $rcAfter.usage.reserve.'5h' -eq 20 -and $rcAfter.usage.reserve.week -eq 15 -and
    $rcAfter.usage.soonMinutes -eq 7 -and $rcRead['5h'] -eq 20 -and $rcRead['week'] -eq 15) "$rcSet | $($rcAfter | ConvertTo-Json -Depth 4 -Compress)"
Check 'chatq -Reserve again replaces it, one window alone says one' (
    $rcOne -eq 'reserve: keeps 5% of week free for you' -and $null -eq $rcOneRead['5h'] -and $rcOneRead['week'] -eq 5) "$rcOne"
Check 'chatq -Reserve refuses a bad value, or one beside a prompt, and changes nothing' (
    $rcBad -like '*nothing changed*' -and $rcBadRead['week'] -eq 5 -and $null -eq $rcBadRead['5h'] -and
    $rcBeside -like '*on its own*' -and $rcBesideRead['week'] -eq 5 -and $null -eq $rcBesideRead['5h']) "$rcBad | $rcBeside"
Check 'chatq -Reserve off clears it - the key gone, the rest of usage kept' (
    $rcOff -eq 'reserve: off' -and -not $rcOffCfg.usage.PSObject.Properties['reserve'] -and $rcOffCfg.usage.soonMinutes -eq 7) "$rcOff | $($rcOffCfg | ConvertTo-Json -Depth 4 -Compress)"
Check 'chatq -Reserve is in the cheat sheet' ((@(Write-ChatqCheatSheet 6>&1 | ForEach-Object { "$_" }) -join "`n") -like '*chatq -Reserve 5h=20,week=15|off*') ''

# A checkpoint before the limit (chatq -Checkpoint, src/queue.ps1): the value as
# parsed, which window is armed (pure, fixed times), and the command line -
# the plugin put in place before the setting is saved.
$ckP = { param($t) $x = ConvertTo-ChatqCheckpoint $t; if ($x) { "$x" } else { 'null' } }
Check 'chatq -Checkpoint: 50 to 99, a % after it taken' ((& $ckP '90') -eq '90' -and (& $ckP '90%') -eq '90' -and (& $ckP '50') -eq '50' -and (& $ckP '99') -eq '99' -and (& $ckP ' 75 ') -eq '75') ''
Check 'chatq -Checkpoint: nothing half taken - 49, 100, 9, a fraction, text, off, nothing' (
    (& $ckP '49') -eq 'null' -and (& $ckP '100') -eq 'null' -and (& $ckP '9') -eq 'null' -and (& $ckP '90.5') -eq 'null' -and (& $ckP 'x') -eq 'null' -and
    (& $ckP 'off') -eq 'null' -and (& $ckP '') -eq 'null' -and (& $ckP '5h=90') -eq 'null') ''
$caArm = { param($wins, $pct = 90, $ago = 2, $stale = $false) Get-ChatqCheckpointArm (Get-ChatqUsageFigure @(& $rnUse $wins $ago $stale) 'claude' '' $rn) $pct $rn }
$ca5 = & $caArm @((& $rnWin '5h' 91 $r5), (& $rnWin 'week' 10 $rw))
Check 'checkpoint arm: the 5h window at or past the percent is armed, its key "5h-<reset in minutes, to the nearest ten>", and carries its percent and reset' (
    $ca5 -and $ca5.Label -eq '5h' -and $ca5.Percent -eq 91 -and $ca5.Key -eq "5h-$([int64][Math]::Round((& $rnMs $r5) / 600000, [MidpointRounding]::AwayFromZero) * 10)" -and $ca5.ResetAt -eq $r5) "$($ca5 | ConvertTo-Json -Compress)"
# a reset read a fraction of a second either side of the minute is one window, one key
$caJit = foreach ($d in -0.9, 0.0, 0.9) {
    $w = [pscustomobject]@{ label = '5h'; percent = 91; resetsAt = ((& $rnMs $r5) + [int64]($d * 1000)); limited = $false }
    (Get-ChatqCheckpointArm (Get-ChatqUsageFigure @(& $rnUse @($w) 2 $false) 'claude' '' $rn) 90 $rn).Key
}
Check 'checkpoint arm: the reset jittering a second either side of the minute is the same key, so the chats told are not told again' (@($caJit | Select-Object -Unique).Count -eq 1 -and $caJit[0] -eq $ca5.Key) "$($caJit -join ' ')"
$caW = & $caArm @((& $rnWin '5h' 50 $r5), (& $rnWin 'week' 93 $rw))
$caHi = & $caArm @((& $rnWin '5h' 91 $r5), (& $rnWin 'week' 95 $rw))
$caTie = & $caArm @((& $rnWin 'week' 92 $rw), (& $rnWin '5h' 92 $r5))
Check 'checkpoint arm: the weekly window counts too, the higher percent wins, and a tie goes to the 5h window' (
    $caW.Label -eq 'week' -and $caHi.Label -eq 'week' -and $caHi.Percent -eq 95 -and $caTie.Label -eq '5h') "$($caW.Label) $($caHi.Label) $($caTie.Label)"
$caAt = & $caArm @((& $rnWin '5h' 90 $r5))
$caUnder = & $caArm @((& $rnWin '5h' 89 $r5), (& $rnWin 'week' 89 $rw))
$caLim = & $caArm @((& $rnWin '5h' 100 $r5), (& $rnWin 'week' 60 $rw))
$caLimWk = & $caArm @((& $rnWin '5h' 100 $r5), (& $rnWin 'week' 92 $rw))
Check 'checkpoint arm: the line itself arms, one under does not, and a window that is limited already is left to the one beside it' (
    $caAt -and -not $caUnder -and -not $caLim -and $caLimWk.Label -eq 'week') "$caAt / $caUnder / $caLim / $($caLimWk.Label)"
$caPast = & $caArm @((& $rnWin '5h' 95 $rn.AddMinutes(-1)))
$caNow = & $caArm @((& $rnWin '5h' 95 $rn))
$caNull = & $caArm @((& $rnWin '5h' 95 $null))
$caModel = & $caArm @((& $rnWin 'Opus week' 99 $rw))
Check 'checkpoint arm: a reset that is past, now or unknown, or a model''s own week, arms nothing' (-not $caPast -and -not $caNow -and -not $caNull -and -not $caModel) ''
$caStale = & $caArm @((& $rnWin '5h' 95 $r5)) 90 2 $true
$caOld = & $caArm @((& $rnWin '5h' 95 $r5)) 90 31
$caNone = Get-ChatqCheckpointArm $null 90 $rn
$caOther = Get-ChatqCheckpointArm (Get-ChatqUsageFigure @(& $rnUse @((& $rnWin '5h' 95 $r5)) 2 $false $null 'Codex') 'claude' '' $rn) 90 $rn
Check 'checkpoint arm: no figure, a stale one, one over 30 minutes old or another provider''s arms nothing' (-not $caStale -and -not $caOld -and -not $caNone -and -not $caOther) ''

# the note read back from a transcript (Get-ChatqCheckpointNote): the last one, not a side chat's, not an empty one,
# cut at 2000 characters, and none once a typed prompt came after it
$cnRec = { param($type, $text, $side = $false, $stamp = '2026-12-04T10:00:00.000Z')
    $m = if ($type -eq 'assistant') { [ordered]@{ role = 'assistant'; content = @([ordered]@{ type = 'text'; text = $text }) } } else { [ordered]@{ role = 'user'; content = $text } }
    [ordered]@{ type = $type; isSidechain = $side; timestamp = $stamp; message = $m } | ConvertTo-Json -Compress -Depth 6 }
$cnFile = { param($name, $lines) $p = Join-Path $sb "cn-$name.jsonl"; [System.IO.File]::WriteAllText($p, ($lines -join "`n") + "`n", $utf8); $p }
$cnMark = $script:ChatqCheckpointMark
$cnOne = Get-ChatqCheckpointNote (& $cnFile 'one' @((& $cnRec 'user' 'go'), (& $cnRec 'assistant' "$cnMark`nTask: a`nNext: b" $false '2026-12-04T11:30:00.000Z'), (& $cnRec 'assistant' 'back to work')))
Check 'checkpoint note: the text after the mark line, trimmed, with its timestamp' ($cnOne -and $cnOne.Text -ceq "Task: a`nNext: b" -and $cnOne.At -eq (ConvertTo-ChatqDate '2026-12-04T11:30:00.000Z')) "$($cnOne | ConvertTo-Json -Compress)"
$cnMany = Get-ChatqCheckpointNote (& $cnFile 'many' @((& $cnRec 'user' 'go'), (& $cnRec 'assistant' "$cnMark`nfirst"), (& $cnRec 'assistant' "$cnMark`nsecond")))
Check 'checkpoint note: of several, the last one wins' ($cnMany.Text -ceq 'second') "$($cnMany.Text)"
$cnSide = Get-ChatqCheckpointNote (& $cnFile 'side' @((& $cnRec 'user' 'go'), (& $cnRec 'assistant' "$cnMark`nreal"), (& $cnRec 'assistant' "$cnMark`na side chat's" $true)))
$cnSideOnly = Get-ChatqCheckpointNote (& $cnFile 'sideonly' @((& $cnRec 'user' 'go'), (& $cnRec 'assistant' "$cnMark`na side chat's" $true)))
Check 'checkpoint note: a side chat''s is ignored' ($cnSide.Text -ceq 'real' -and -not $cnSideOnly) "$($cnSide.Text) / $cnSideOnly"
$cnEmpty = Get-ChatqCheckpointNote (& $cnFile 'empty' @((& $cnRec 'user' 'go'), (& $cnRec 'assistant' "$cnMark`n  ")))
$cnMid = Get-ChatqCheckpointNote (& $cnFile 'mid' @((& $cnRec 'user' 'go'), (& $cnRec 'assistant' "see $cnMark in the middle")))
Check 'checkpoint note: an empty one, or the mark not at the start of the message, is none' (-not $cnEmpty -and -not $cnMid) ''
$cnLong = Get-ChatqCheckpointNote (& $cnFile 'long' @((& $cnRec 'user' 'go'), (& $cnRec 'assistant' "$cnMark`n$('x' * 3000)")))
Check 'checkpoint note: cut to 2000 characters, an ellipsis at the cut' ($cnLong.Text.Length -eq $script:ChatqCheckpointNoteMax -and $cnLong.Text.EndsWith($script:ChatqEllipsis)) "$($cnLong.Text.Length)"
$cnStale = Get-ChatqCheckpointNote (& $cnFile 'stale' @((& $cnRec 'assistant' "$cnMark`nold"), (& $cnRec 'user' 'new prompt'), (& $cnRec 'assistant' 'ok')))
$cnNone = Get-ChatqCheckpointNote (Join-Path $sb 'cn-nofile.jsonl')
Check 'checkpoint note: a typed prompt after it makes it stale; no file is none' (-not $cnStale -and -not $cnNone) ''
$cnCx = Get-ChatqContinuePrompt ([pscustomobject]@{ provider = 'codex'; path = (Join-Path $sb 'cn-one.jsonl') })
Check 'the continue prompt: Codex, and a Claude chat with no note, send the plain text and no note time' (
    $cnCx.Text -ceq $script:ChatqContinueText -and -not $cnCx.NoteAt -and (Get-ChatqContinuePrompt ([pscustomobject]@{ provider = 'claude'; path = (Join-Path $sb 'cn-nofile.jsonl') })).Text -ceq $script:ChatqContinueText) ''
# the setting is not asked: with the checkpoint off a note already written is quoted all the same
$cnClaude = Get-ChatqContinuePrompt ([pscustomobject]@{ provider = 'claude'; path = (Join-Path $sb 'cn-one.jsonl') })
Check 'the continue prompt: a Claude chat with a note quotes it, the setting off or not, and says when it was written' (
    -not (Get-ChatqCheckpoint) -and $cnClaude.NoteAt -and $cnClaude.Text -ceq "$($script:ChatqContinueText) The usage limit cut you off; this is the checkpoint note you wrote at $(Format-ChatqClockTime $cnClaude.NoteAt), before the cut-off:`n`nTask: a`nNext: b`n`nWork after the note may be half done - check the files and commands it names before you go on.") $cnClaude.Text
# a note with no timestamp: no "at HH:mm", the rest as it was, and no NoteAt for the watcher's log line
$cnNoAt = Get-ChatqContinuePrompt ([pscustomobject]@{ provider = 'claude'; path = (& $cnFile 'noat' @((& $cnRec 'user' 'go'), (& $cnRec 'assistant' "$cnMark`nTask: c" $false ''))) })
Check 'the continue prompt: a note with no timestamp has no "at" and no NoteAt, and is still quoted' (
    -not $cnNoAt.NoteAt -and $cnNoAt.Text -ceq "$($script:ChatqContinueText) The usage limit cut you off; this is the checkpoint note you wrote, before the cut-off:`n`nTask: c`n`nWork after the note may be half done - check the files and commands it names before you go on.") $cnNoAt.Text

$ckWas = Read-TestFile $script:ChatqConfigPath
$ckPlugWas = Test-Path -LiteralPath (Get-ChatqAskPluginDir)
$ckSeamWas = $script:ChatqAskCliSeam
$ckBashWas = $script:ChatqGitBashSeam
$ckWinWas = $script:ChatqIsWindows
$script:CkCli = [System.Collections.Generic.List[string]]::new()
$script:CkAtInstall = 'unset'
$script:CkFailLine = $null
$script:ChatqAskCliSeam = {
    param([string[]]$ArgList)
    $line = $ArgList -join ' '
    $script:CkCli.Add($line)
    if ($script:CkFailLine -and $line -like $script:CkFailLine) { return [pscustomobject]@{ Code = 1; Out = 'Error: no network' } }
    # what the setting was as the plugin went in
    if ($line -like 'plugin install*' -or $line -like 'plugin update*') { $script:CkAtInstall = "[$(Get-ChatqCheckpoint)]" }
    if ($line -in 'plugin list --json', 'plugin marketplace list --json') { return [pscustomobject]@{ Code = 0; Out = '[]' } }
    [pscustomobject]@{ Code = 0; Out = '' }
}
$script:ChatqGitBashSeam = $true
# the hooks' engine named, so the command does not depend on whether this run has a chatqd
$ckEngWas = $env:CHATQ_ENGINE_HOOKS
$env:CHATQ_ENGINE_HOOKS = 'ps'
try {
    $ckCfg = Get-ChatqConfig
    Set-ChatqProp $ckCfg 'usage' ([pscustomobject]@{ soonMinutes = 7 })
    Save-ChatqJson $script:ChatqConfigPath $ckCfg
    $ckDir = $script:ChatqCheckpointDir
    $ckGate = Join-Path $ckDir 'gate'
    $ckHooksPath = Join-Path (Get-ChatqAskPluginDir) 'chatq-ask\hooks\hooks.json'
    $ckOn = @(chatq -Checkpoint 90 6>&1 | ForEach-Object { "$_" })
    $ckAfter = Get-ChatqConfig
    $ckAtInstall = $script:CkAtInstall
    $ckCliOn = $script:CkCli -join ' | '
    $ckGateText = if (Test-Path -LiteralPath $ckGate) { [System.IO.File]::ReadAllText($ckGate) } else { $null }
    $ckHooks = Read-ChatqJson $ckHooksPath
    # refused, and nothing changes
    $script:CkCli.Clear()
    $ckBad = foreach ($b in '49', '100', 'x') { (chatq -Checkpoint $b 6>&1 | Out-String).Trim() }
    $ckBeside = (chatq -Checkpoint 80 -Prompt 'x' 6>&1 | Out-String).Trim()
    $script:ChatqGitBashSeam = $false
    $ckNoBash = (chatq -Checkpoint 80 6>&1 | Out-String -Width 1000).Trim()
    $script:ChatqGitBashSeam = $true
    $script:ChatqIsWindows = $false
    $ckNoWin = (chatq -Checkpoint 80 6>&1 | Out-String).Trim()
    $script:ChatqIsWindows = $ckWinWas
    $ckRefusedCfg = Get-ChatqCheckpoint
    $ckRefusedCli = $script:CkCli.Count
    # off, then on again with the plugin failing: it stays off, the gate not made
    $script:CkCli.Clear()
    $ckTold = Join-Path $ckDir 'told\5h-100\21111111-2222-4333-8444-555555555551'
    New-ChatqDir (Split-Path -Parent $ckTold); [System.IO.File]::WriteAllText($ckTold, '')
    $ckOff = (chatq -Checkpoint off 6>&1 | Out-String).Trim()
    $ckOffCfg = Get-ChatqConfig
    $ckOffGate = Test-Path -LiteralPath $ckGate
    $ckOffTold = Test-Path -LiteralPath $ckTold
    $ckOffHooks = Read-ChatqJson $ckHooksPath
    # off with the plugin failing: the setting and the gate gone, the hook said to be still in the plugin
    $null = chatq -Checkpoint 90 6>&1
    $script:CkFailLine = 'plugin install*'
    $ckOffFail = @(chatq -Checkpoint off 6>&1 | ForEach-Object { "$_".Trim() })
    $script:CkFailLine = $null
    $ckOffFailCfg = Get-ChatqCheckpoint
    $script:CkFailLine = 'plugin install*'
    $ckFail = (chatq -Checkpoint 90 *>&1 | Out-String).Trim()
    $script:CkFailLine = $null
    $ckFailCfg = Get-ChatqCheckpoint
    $ckFailGate = Test-Path -LiteralPath $ckGate
}
finally {
    [Environment]::SetEnvironmentVariable('CHATQ_ENGINE_HOOKS', $ckEngWas)
    $script:ChatqAskCliSeam = $ckSeamWas
    $script:ChatqGitBashSeam = $ckBashWas
    $script:ChatqIsWindows = $ckWinWas
    Restore-TestFile $script:ChatqConfigPath $ckWas
    Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
    if (-not $ckPlugWas) { Remove-Item -LiteralPath (Get-ChatqAskPluginDir) -Recurse -Force -EA SilentlyContinue }
}
Check 'chatq -Checkpoint 90 says what it does and where its hook is, and saves usage.checkpoint, the rest of usage as it was' (
    $ckOn[0].Trim() -eq 'checkpoint: at 90% of the 5h or weekly window, chats at work are asked for a handoff note, and the continue after the reset quotes it' -and
    $ckOn[1].Trim() -eq 'its hook is in the Claude Code plugin chatq-ask - new chats have it; reload a VS Code window for the chats open in it' -and
    $ckOn[2].Trim() -eq 'it reads the overlay''s usage figure - start cyberdeck, or no chat is asked' -and
    $ckAfter.usage.checkpoint -eq 90 -and $ckAfter.usage.soonMinutes -eq 7) ($ckOn -join ' | ')
Check 'the plugin goes in before the setting is saved, and the gate starts "0 -" with an LF' (
    $ckAtInstall -eq '[]' -and $ckCliOn -like '*plugin install chatq-ask@chatq-local --scope user' -and $ckGateText -ceq "0 -`n") "$ckAtInstall / $ckCliOn / $ckGateText"
$ckPost = @($ckHooks.hooks.PostToolUse)[0]
Check 'its hook: PostToolUse on every tool, 60 s, no status message, the bash gate in front of the launcher' (
    $ckPost.matcher -eq '*' -and [int]$ckPost.hooks[0].timeout -eq 60 -and -not $ckPost.hooks[0].PSObject.Properties['statusMessage'] -and
    ([string]$ckPost.hooks[0].command).StartsWith("g='") -and ([string]$ckPost.hooks[0].command).Contains("/checkpoint'; [ -f ""`$g/gate"" ] || exit 0;") -and
    ([string]$ckPost.hooks[0].command).Contains('powershell.exe" ') -and ([string]$ckPost.hooks[0].command).EndsWith('ask-hook.ps1" -Checkpoint -Session $s -Sub $a') -and
    $ckHooks.hooks.PermissionRequest[0].matcher -eq 'AskUserQuestion') ($ckHooks | ConvertTo-Json -Depth 6 -Compress)
# the same hook with the hooks' decision native (native/SPEC.md 5.5.3): chatqd checkpoint-hook goes before the
# launcher, the rest is the command as written above; the question hook beside it is the wrapper
$ckNvOld = @{ E = $env:CHATQ_ENGINE_HOOKS; C = $env:CHATQ_CHATQD }
$ckNvExe = Join-Path $sb 'ck-chatqd.exe'
[System.IO.File]::WriteAllText($ckNvExe, 'not a real binary')
try {
    $ckNv = & {
        function Invoke-ChatqNativePreflight { param($Exe, $Version) $null }
        $env:CHATQ_ENGINE_HOOKS = 'native'; $env:CHATQ_CHATQD = $ckNvExe
        Get-ChatqAskHooksBlock @{ Ask = $true; Checkpoint = $true; Any = $true }
    }
}
finally { [Environment]::SetEnvironmentVariable('CHATQ_ENGINE_HOOKS', $ckNvOld.E); [Environment]::SetEnvironmentVariable('CHATQ_CHATQD', $ckNvOld.C) }
$ckNvCmd = [string]$ckNv.PostToolUse[0].hooks[0].command
$ckNvX = "'" + $ckNvExe.Replace('\', '/').Replace("'", "'\''") + "'"
$ckNvPart = "[ -x $ckNvX ] && /usr/bin/timeout 5 $ckNvX checkpoint-hook --root '$(([string]$script:ChatRoot).Replace('\', '/'))' --session `$s --sub `$a 2>/dev/null && exit 0; "
Check 'its hook with the decision native: chatqd checkpoint-hook before the same PowerShell launcher, the question hook the wrapper' (
    $ckNvCmd.Contains($ckNvPart + 'exec "') -and $ckNvCmd.Replace($ckNvPart, '') -ceq [string]$ckPost.hooks[0].command -and $ckNv.PermissionRequest[0].hooks[0].command.StartsWith("[ -x '") -and
    $ckNv.PermissionRequest[0].hooks[0].command.Contains(' ask-hook --root ')) ($ckNv | ConvertTo-Json -Depth 6 -Compress)
Check 'a bad value, one beside another parameter, no Git Bash and not Windows: said, nothing changed, no claude run' (
    $ckBad[0] -eq '-Checkpoint takes 50 to 99 (the percent of a usage window) or off - nothing changed' -and $ckBad[1] -like '*50 to 99*nothing changed' -and $ckBad[2] -like '*50 to 99*nothing changed' -and
    $ckBeside -like '*run it on its own' -and $ckNoBash -like '*needs Git Bash, which Claude Code runs its hooks in, and none is found (CLAUDE_CODE_GIT_BASH_PATH is not set to a bash.exe, and no git on the PATH has bin\bash.exe in its install folder) - nothing changed' -and $ckNoWin -like '*Windows only*nothing changed' -and
    $ckRefusedCfg -eq 90 -and $ckRefusedCli -eq 0) "$($ckBad -join ' | ') / $ckBeside / $ckNoBash / $ckNoWin / $ckRefusedCfg / $ckRefusedCli"
Check 'chatq -Checkpoint off: the key gone and the rest of usage kept, the gate gone, the told markers kept (on again in the same window tells no one twice), the plugin updated without the hook' (
    $ckOff -eq 'checkpoint: off' -and -not $ckOffCfg.usage.PSObject.Properties['checkpoint'] -and $ckOffCfg.usage.soonMinutes -eq 7 -and -not $ckOffGate -and $ckOffTold -and
    -not $ckOffHooks.hooks.PSObject.Properties['PostToolUse'] -and $ckOffHooks.hooks.PermissionRequest) "$ckOff"
Check 'chatq -Checkpoint off with the plugin update failing: the setting off all the same, and it says the hook is still in the plugin and to run it again' (
    $ckOffFailCfg -eq $null -and $ckOffFail[0] -like 'the hook is still in the plugin chatq-ask - *run it again' -and $ckOffFail[-1] -eq 'checkpoint: off') ($ckOffFail -join ' | ')
Check 'an install that fails: "checkpoint stays off", the setting not saved, no gate' (
    $ckFail -eq 'checkpoint stays off - claude plugin install failed: Error: no network' -and -not $ckFailCfg -and -not $ckFailGate) "$ckFail / $ckFailCfg / $ckFailGate"
Check 'chatq -Checkpoint is in the cheat sheet and in the chat one' (
    (@(Write-ChatqCheatSheet 6>&1 | ForEach-Object { "$_" }) -join "`n") -like '*chatq -Checkpoint 90|off*' -and (@(chat 6>&1 | ForEach-Object { "$_" }) -join "`n") -like '*chatq -Checkpoint 90|off  near the usage limit*') ''

# the watcher's wait: one more time in Get-ChatqDueTime, never for a job sent now
$rdJob = { param($id, $prov = 'claude', $sendNow = $false) [pscustomobject]@{ id = $id; provider = $prov; home = $null; notBefore = $null; deferUntil = $null; retryAt = $null; sendNow = $sendNow } }
$Wr = New-ChatqWatchState
$rdNone = Get-ChatqDueTime $Wr (& $rdJob 'rd1') $rn
$Wr.reserve = @{ claude = @{ Until = $rn.AddHours(2); Why = 'keeps 20% of 5h' } }
$rdHeld = Get-ChatqDueTime $Wr (& $rdJob 'rd1') $rn
$rdSend = Get-ChatqDueTime $Wr (& $rdJob 'rd2' 'claude' $true) $rn
$rdCodex = Get-ChatqDueTime $Wr (& $rdJob 'rd3' 'codex') $rn
$rdPast = Get-ChatqDueTime $Wr (& $rdJob 'rd1') $rn.AddHours(3)
$Wr.blocked['claude'] = [pscustomobject]@{ Until = $rn.AddHours(4); Type = 'five_hour'; Source = 'test' }
$rdLimit = Get-ChatqDueTime $Wr (& $rdJob 'rd1') $rn
Check 'the reserve is a time in Get-ChatqDueTime: its lane''s, not a job sent now, not another lane, not once it is over, and the latest of the times wins' (
    $null -eq $rdNone -and $rdHeld -eq $rn.AddHours(2) -and $null -eq $rdSend -and $null -eq $rdCodex -and $null -eq $rdPast -and $rdLimit -eq $rn.AddHours(4).AddSeconds(60)) (
    "$rdNone / $rdHeld / $rdSend / $rdCodex / $rdPast / $rdLimit")

# what chatqlist says: the time and why, from the overlay's figure as the watcher reads it
$rlJob = New-TestJob 'card redesign' 'wait for the reserve'
$rlOvWas = Read-TestFile $script:ChatOverlayPath
$rlReset = [DateTimeOffset]::new($now.Year, $now.Month, $now.Day, $now.Hour, $now.Minute, 0, $now.Offset).AddHours(3)
# asked under the home the sandbox's jobs name: its chats live under one
$rlSnap = { param($minsAgo) '{"header":{"usage":[{"provider":"Claude","source":"live","stale":false,"at":' + [DateTimeOffset]::Now.AddMinutes(-$minsAgo).ToUnixTimeMilliseconds() +
    $(if ($rlJob.home) { ',"home":' + (ConvertTo-Json ([string]$rlJob.home)) } else { '' }) + ',"windows":[{"label":"5h","percent":85,"resetsAt":' + $rlReset.ToUnixTimeMilliseconds() + ',"limited":false},{"label":"week","percent":20,"resetsAt":' + $rlReset.AddDays(3).ToUnixTimeMilliseconds() + ',"limited":false}]}]}}' }
try {
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $rlSnap 1), $utf8)
    $rcCfg = Get-ChatqConfig
    Set-ChatqProp $rcCfg 'usage' ([pscustomobject]@{ reserve = [pscustomobject]@{ '5h' = 20 } })
    Save-ChatqJson $script:ChatqConfigPath $rcCfg
    $rlClock = Format-ChatqClockTime $rlReset.LocalDateTime.AddSeconds(60)
    $rlShown = (Write-ChatqList 6>&1 | Out-String -Width 400)
    $rlEta = (Get-ChatqEta @(Find-ChatqJob $rlJob.id) @{})[$rlJob.id]
    # the same figure 40 minutes old: the queue behaves as it did
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $rlSnap 40), $utf8)
    $rlOldEta = (Get-ChatqEta @(Find-ChatqJob $rlJob.id) @{})[$rlJob.id]
}
finally {
    Restore-TestFile $script:ChatOverlayPath $rlOvWas
    Restore-TestFile $script:ChatqConfigPath $rcWas
}
Check 'chatqlist: a job the reserve holds sends when its window resets, with the why beside' (
    $rlEta -eq "$rlClock (keeps 20% of 5h)" -and $rlShown -like "*$rlClock (keeps 20% of 5h)*") "$rlEta | $rlClock"
Check 'chatqlist: no why once the figure is older than 30 minutes' ($rlOldEta -notlike '*keeps*') "$rlOldEta"
$null = Remove-ChatqJob (Find-ChatqJob $rlJob.id) 'test'

# jobs for spare quota (chatq -WhenSpare, src/queue.ps1 Get-ChatqSpareHold): a
# Claude job runs only in the last N minutes of the 5 h window, while it has
# quota left. Fixed times, with the reserve tests' figure helpers above.
$spJob = { param($min = 30, $prov = 'claude', $homeDir = $null) [pscustomobject]@{ id = 'sp1'; provider = $prov; home = $homeDir; whenSpare = $min } }
$spR5 = $rn.AddMinutes(100)
$spN = $spR5.AddMinutes(-10)
# a figure read $ago minutes before $at, the Now it is asked at
$spUse = { param($pct, $resets = $spR5, $ago = 2, $stale = $false, $homeDir = $null, $at = $spN)
    @([pscustomobject]@{ provider = 'Claude'; source = 'live'; at = (& $rnMs $at.AddMinutes(-$ago)); stale = $stale; home = $homeDir; windows = @((& $rnWin '5h' $pct $resets)) }) }
Check 'spare quota: whenSpare is a whole number 5 to 120 - else not a spare job' (
    (Get-ChatqSpareMinutes (& $spJob 5)) -eq 5 -and (Get-ChatqSpareMinutes (& $spJob 120)) -eq 120 -and (Get-ChatqSpareMinutes (& $spJob 30)) -eq 30 -and
    $null -eq (Get-ChatqSpareMinutes (& $spJob 4)) -and $null -eq (Get-ChatqSpareMinutes (& $spJob 121)) -and $null -eq (Get-ChatqSpareMinutes (& $spJob 30.5)) -and
    $null -eq (Get-ChatqSpareMinutes (& $spJob '30')) -and $null -eq (Get-ChatqSpareMinutes (& $spJob $null)) -and $null -eq (Get-ChatqSpareMinutes ([pscustomobject]@{ id = 'x' }))) ''
$spFar = Get-ChatqSpareHold -Usage (& $spUse 40 $spR5 2 $false $null $rn) -Reserve $null -Job (& $spJob 30) -Now $rn
Check 'spare quota: before its last N minutes it waits for their start' (
    $spFar -and $spFar.Kind -eq 'starts' -and -not $spFar.Soft -and $spFar.Until -eq $spR5.AddMinutes(-30)) "$($spFar.Kind) $($spFar.Until)"
$spIn = Get-ChatqSpareHold -Usage (& $spUse 40 $spR5 2 $false $null $spR5.AddMinutes(-30)) -Reserve $null -Job (& $spJob 30) -Now $spR5.AddMinutes(-30)
$spIn2 = Get-ChatqSpareHold -Usage (& $spUse 40) -Reserve $null -Job (& $spJob 30) -Now $spR5.AddMinutes(-10)
$spBefore = Get-ChatqSpareHold -Usage (& $spUse 40 $spR5 2 $false $null $spR5.AddMinutes(-31)) -Reserve $null -Job (& $spJob 30) -Now $spR5.AddMinutes(-31)
Check 'spare quota: it runs from the minute they begin to the reset, not a minute sooner' ($null -eq $spIn -and $null -eq $spIn2 -and $spBefore.Kind -eq 'starts') "$spIn / $spIn2 / $($spBefore.Kind)"
$spFull = Get-ChatqSpareHold -Usage (& $spUse 100) -Reserve $null -Job (& $spJob 30) -Now $spR5.AddMinutes(-10)
$spNoRes = Get-ChatqSpareHold -Usage (& $spUse 99) -Reserve $null -Job (& $spJob 30) -Now $spR5.AddMinutes(-10)
$spRes = Get-ChatqSpareHold -Usage (& $spUse 80) -Reserve @{ '5h' = 20 } -Job (& $spJob 30) -Now $spR5.AddMinutes(-10)
$spResUnder = Get-ChatqSpareHold -Usage (& $spUse 79) -Reserve @{ '5h' = 20 } -Job (& $spJob 30) -Now $spR5.AddMinutes(-10)
$spResWeek = Get-ChatqSpareHold -Usage (& $spUse 99) -Reserve @{ week = 20 } -Job (& $spJob 30) -Now $spR5.AddMinutes(-10)
Check 'spare quota: a used-up window waits for its reset and a minute - the reserve''s share counts as used' (
    $spFull.Kind -eq 'full' -and -not $spFull.Soft -and $spFull.Until -eq $spR5.AddSeconds(60) -and $null -eq $spNoRes -and
    $spRes.Kind -eq 'full' -and $null -eq $spResUnder -and $null -eq $spResWeek) "$($spFull.Kind) $($spFull.Until) / $spNoRes / $($spRes.Kind) / $spResUnder / $spResWeek"
$spNone = Get-ChatqSpareHold -Usage @() -Reserve $null -Job (& $spJob 30) -Now $rn
$spStale = Get-ChatqSpareHold -Usage (& $spUse 10 $spR5 2 $true) -Reserve $null -Job (& $spJob 30) -Now $spR5.AddMinutes(-10)
$spOld = Get-ChatqSpareHold -Usage (& $spUse 10 $spR5 31) -Reserve $null -Job (& $spJob 30) -Now $spR5.AddMinutes(-10)
$spCodexFig = Get-ChatqSpareHold -Usage @(& $rnUse @((& $rnWin '5h' 10 $spR5)) 2 $false $null 'Codex') -Reserve $null -Job (& $spJob 30) -Now $spR5.AddMinutes(-10)
$spOtherHome = Get-ChatqSpareHold -Usage (& $spUse 10 $spR5 2 $false (Join-Path $sb 'spare-other')) -Reserve $null -Job (& $spJob 30 'claude' (Join-Path $sb 'spare-home')) -Now $spR5.AddMinutes(-10)
Check 'spare quota: with no fresh figure - none, stale, over 30 minutes old, another provider''s or home''s - it waits and looks again in 5 minutes, holding nothing awake' (
    ($spNone, $spStale, $spOld, $spCodexFig, $spOtherHome | Where-Object { $_ -and $_.Kind -eq 'no-figure' -and $_.Soft -and $_.Until -eq $spR5.AddMinutes(-5) }).Count -eq 4 -and
    $spNone.Until -eq $rn.AddMinutes(5)) "$($spNone.Kind) / $($spStale.Kind) / $($spOld.Kind) / $($spCodexFig.Kind) / $($spOtherHome.Kind)"
$spPast = Get-ChatqSpareHold -Usage (& $spUse 10 $rn.AddMinutes(-1) 2 $false $null $rn) -Reserve $null -Job (& $spJob 30) -Now $rn
$spNoReset = Get-ChatqSpareHold -Usage (& $spUse 10 $null 2 $false $null $rn) -Reserve $null -Job (& $spJob 30) -Now $rn
$spWeekOnly = Get-ChatqSpareHold -Usage @(& $rnUse @((& $rnWin 'week' 10 $rw)) 2) -Reserve $null -Job (& $spJob 30) -Now $rn
Check 'spare quota: a 5 h window already reset, with no reset time, or no 5 h window at all is no open window - it looks again in 5 minutes' (
    ($spPast, $spNoReset, $spWeekOnly | Where-Object { $_ -and $_.Kind -eq 'no-window' -and $_.Soft -and $_.Until -eq $rn.AddMinutes(5) }).Count -eq 3) "$($spPast.Kind) / $($spNoReset.Kind) / $($spWeekOnly.Kind)"
Check 'spare quota: a Codex job, or a job with no whenSpare, is never held' (
    $null -eq (Get-ChatqSpareHold -Usage @() -Reserve $null -Job (& $spJob 30 'codex') -Now $rn) -and
    $null -eq (Get-ChatqSpareHold -Usage @() -Reserve $null -Job ([pscustomobject]@{ id = 'x'; provider = 'claude' }) -Now $rn)) ''

# -WhenSpare [<minutes>]: the minutes from the line as typed, and the title without them
$spW = { param($t, $l, $off = 0) $x = Resolve-ChatqWhenSpare $t $l $off; "$($x.Minutes)|$(@($x.Target) -join ',')|$($x.Error)|$($x.Note)" }
Check 'chatq -WhenSpare: no number is 30, the title as it came' ((& $spW @('card redesign') 'chatq "card redesign" -Prompt x -WhenSpare') -eq '30|card redesign||') (& $spW @('card redesign') 'chatq "card redesign" -Prompt x -WhenSpare')
Check 'chatq -WhenSpare 45: the number after the switch is the minutes, last, first or in the middle of the title, and a title of one number is kept apart' (
    (& $spW @('card redesign', '45') 'chatq "card redesign" -WhenSpare 45 -Prompt x') -eq '45|card redesign||' -and
    (& $spW @('45', 'card redesign') 'chatq -WhenSpare 45 "card redesign"') -eq '45|card redesign||' -and
    (& $spW @('card', '45', 'redesign') 'chatq card -WhenSpare 45 redesign') -eq '45|card,redesign||' -and
    (& $spW @('45') 'chatq -WhenSpare 45 -Prompt x') -eq '45|||') (
    "$(& $spW @('card', '45', 'redesign') 'chatq card -WhenSpare 45 redesign') / $(& $spW @('45') 'chatq -WhenSpare 45 -Prompt x')")
Check 'chatq -WhenSpare: a number that is not right after the switch stays a word of the title, as does an earlier one' (
    (& $spW @('card redesign', '45') 'chatq "card redesign" 45 -WhenSpare') -eq '30|card redesign,45||' -and
    (& $spW @('card', '45', 'redesign', '45') 'chatq card 45 redesign -WhenSpare 45') -eq '45|card,45,redesign||' -and
    (& $spW @('card', '45') 'chatq card -Prompt 45 -WhenSpare 45') -eq '45|card||' -and
    (& $spW @('card redesign') '') -like '30|card redesign||*') (& $spW @('card', '45', 'redesign', '45') 'chatq card 45 redesign -WhenSpare 45')
Check 'chatq -WhenSpare: a shortened switch name reads its minutes too' (
    (& $spW @('card', '45') 'chatq card -WhenS 45 -Prompt x') -eq '45|card||' -and (& $spW @('card', '45') 'chatq card -whens 45') -eq '45|card||' -and
    (& $spW @('card', '45') 'chatq card -Wh 45') -like '30|card,45||*') (& $spW @('card', '45') 'chatq card -WhenS 45 -Prompt x')
Check 'chatq -WhenSpare: a number whose place in the title cannot be told is refused - never left in it - unless it is the last word' (
    (& $spW @('a b', '45') 'chatq $t -WhenSpare 45') -eq '45|a b||' -and
    (& $spW @('a', '45', 'more') 'chatq $t -WhenSpare 45 more') -like '45|a,45,more|*which word of the title*' -and
    (& $spW @('a', '45', 'more') 'chatq @a -WhenSpare 45 more') -like '45|a,45,more|*which word of the title*') (& $spW @('a', '45', 'more') 'chatq $t -WhenSpare 45 more')
Check 'chatq -WhenSpare: from a splat or a wrapper, with no -WhenSpare on the line, it is 30 and the note says so' (
    (& $spW @('card', '45') 'chatq card @opts') -like '30|card,45||-WhenSpare gave no minutes to read from this call - 30 used' -and
    (& $spW @('card') '& $wrapped @args') -like '30|card||*30 used') (& $spW @('card', '45') 'chatq card @opts')
Check 'chatq -WhenSpare: with two commands on the line it reads the one the shell says runs, and refuses without the place' (
    (& $spW @('b', '5') 'chatq a -WhenSpare 45; chatq b -WhenSpare 5' 24) -eq '5|b||' -and (& $spW @('a', '45') 'chatq a -WhenSpare 45; chatq b -WhenSpare 5' 1) -eq '45|a||' -and
    (& $spW @('b', '5') 'chatq a -WhenSpare 45; chatq b -WhenSpare 5') -like '30|b,5|*more than one command*') (& $spW @('b', '5') 'chatq a -WhenSpare 45; chatq b -WhenSpare 5' 24)
Check 'chatq -WhenSpare: 5 to 120 only, with the reason' (
    (& $spW @('a', '4') 'chatq a -WhenSpare 4') -like '4|a|-WhenSpare takes 5 to 120 minutes*' -and (& $spW @('a', '121') 'chatq a -WhenSpare 121') -like '121|a|-WhenSpare takes*' -and
    (& $spW @('a', '5') 'chatq a -WhenSpare 5') -eq '5|a||' -and (& $spW @('a', '120') 'chatq a -WhenSpare 120') -eq '120|a||') ''

# Get-ChatqSpareHolds: id -> hold, one read of the config and the overlay's figure
$spOvWas = Read-TestFile $script:ChatOverlayPath
$spCfgWas = Read-TestFile $script:ChatqConfigPath
$spNowLocal = Get-Date
$spReset = [DateTimeOffset]::new($spNowLocal.Year, $spNowLocal.Month, $spNowLocal.Day, $spNowLocal.Hour, $spNowLocal.Minute, 0, [DateTimeOffset]::Now.Offset).AddMinutes(100)
$spEtaJob = New-TestJob 'card redesign' 'wait for spare quota'
Set-ChatqProp $spEtaJob 'whenSpare' 30
Save-ChatqJob $spEtaJob
$spEtaJob = Find-ChatqJob $spEtaJob.id
# asked under the home the sandbox's jobs name, as the reserve's snapshot is
$spSnap = { param($minsAgo, $pct, $resetIn = 100) '{"header":{"usage":[{"provider":"Claude","source":"live","stale":false,"at":' + [DateTimeOffset]::Now.AddMinutes(-$minsAgo).ToUnixTimeMilliseconds() +
    $(if ($spEtaJob.home) { ',"home":' + (ConvertTo-Json ([string]$spEtaJob.home)) } else { '' }) +
    ',"windows":[{"label":"5h","percent":' + $pct + ',"resetsAt":' + $spReset.AddMinutes($resetIn - 100).ToUnixTimeMilliseconds() + ',"limited":false}]}]}}' }
try {
    $spCfg = Get-ChatqConfig
    Set-ChatqProp $spCfg 'usage' ([pscustomobject]@{ soonMinutes = 7 })
    Save-ChatqJson $script:ChatqConfigPath $spCfg
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $spSnap 1 40), $utf8)
    $spPlain = [pscustomobject]@{ id = 'sp-plain'; provider = 'claude'; home = $null }
    $spHolds = Get-ChatqSpareHolds @((& $spJob 30), $spPlain, [pscustomobject]@{ id = 'sp-cx'; provider = 'codex'; home = $null; whenSpare = 30 }) $spNowLocal
    Check 'spare quota: the holds are by job id, for the Claude spare jobs that wait' (
        $spHolds.Count -eq 1 -and $spHolds['sp1'].Kind -eq 'starts' -and $spHolds['sp1'].Until -eq $spReset.LocalDateTime.AddMinutes(-30)) "$($spHolds.Keys -join ',')"
    $spFrom = Format-ChatqClockTime $spReset.LocalDateTime.AddMinutes(-30)
    $spEta = (Get-ChatqEta @($spEtaJob) @{})[$spEtaJob.id]
    # a figure 40 minutes old is none: the job still waits, and says why
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $spSnap 40 40), $utf8)
    $spEtaOld = (Get-ChatqEta @($spEtaJob) @{})[$spEtaJob.id]
    # inside the last 30 minutes with quota left: no wait, the job is next
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $spSnap 1 40 20), $utf8)
    $spEtaIn = (Get-ChatqEta @($spEtaJob) @{})[$spEtaJob.id]
}
finally {
    Restore-TestFile $script:ChatOverlayPath $spOvWas
    Restore-TestFile $script:ChatqConfigPath $spCfgWas
}
Check 'chatqlist: a spare quota job says it waits, and from when' (
    $spEta -eq "waits for spare quota, from $spFrom") "$spEta | $spFrom"
Check 'chatqlist: with no fresh figure it says so' ($spEtaOld -eq 'waits for spare quota - no fresh usage figure') "$spEtaOld"
Check 'chatqlist: inside its last minutes it no longer says it waits' ($spEtaIn -notlike '*spare quota*') "$spEtaIn"
$null = Remove-ChatqJob (Find-ChatqJob $spEtaJob.id) 'test'
Check 'spare quota: the words for each wait' (
    (Format-ChatqSpareWhy @{ Kind = 'full'; Until = $rn.AddHours(2) } $rn) -like 'waits for spare quota - the 5h window is used up until *' -and
    (Format-ChatqSpareWhy @{ Kind = 'no-window'; Until = $rn } $rn) -eq 'waits for spare quota - no 5h window is open' -and
    (Format-ChatqSpareWhy @{ Kind = 'no-figure'; Until = $rn } $rn) -eq 'waits for spare quota - no fresh usage figure') ''

# the watcher's wait: one more time in Get-ChatqDueTime - never for a job sent now, none for a soft look
$Ws = New-ChatqWatchState
$spDueNone = Get-ChatqDueTime $Ws (& $rdJob 'sp1') $rn
$Ws.spare = @{ sp1 = @{ Until = $rn.AddMinutes(70); Kind = 'starts'; Soft = $false } }
$spDueHeld = Get-ChatqDueTime $Ws (& $rdJob 'sp1') $rn
$spDueSend = Get-ChatqDueTime $Ws (& $rdJob 'sp1' 'claude' $true) $rn
$spDueOther = Get-ChatqDueTime $Ws (& $rdJob 'sp2') $rn
$spDuePast = Get-ChatqDueTime $Ws (& $rdJob 'sp1') $rn.AddMinutes(71)
$Ws.reserve = @{ claude = @{ Until = $rn.AddMinutes(90); Why = 'keeps 20% of 5h' } }
$spDueLater = Get-ChatqDueTime $Ws (& $rdJob 'sp1') $rn
Check 'spare quota is a time in Get-ChatqDueTime: its job''s, not one sent now, not another job, not once it is over, the latest of the times wins' (
    $null -eq $spDueNone -and $spDueHeld -eq $rn.AddMinutes(70) -and $null -eq $spDueSend -and $null -eq $spDueOther -and $null -eq $spDuePast -and $spDueLater -eq $rn.AddMinutes(90)) (
    "$spDueNone / $spDueHeld / $spDueSend / $spDueOther / $spDuePast / $spDueLater")

# the watch loop's keep-awake: a spare job that only looks again (no figure, no open window) wakes
# the loop at its time and holds the machine awake for nothing; one with a real start does hold it.
# Only this job is seen, and every other call the loop makes is stubbed.
$slFns = 'Get-ChatqJobs', 'Restore-ChatqWatchState', 'Repair-ChatqInterrupted', 'Test-ChatqHeldWaiting', 'Test-ChatqReplyOpen', 'Invoke-ChatqWatchAutoScan', 'Clear-ChatqStrayFiles',
    'Update-ChatqBlock', 'Set-ChatqKeepAwake', 'Save-ChatqWatchState', 'Write-ChatqBoard', 'Write-ChatqWatchLog', 'Sync-ChatqAskHook', 'Invoke-ChatqReping', 'Get-ChatqReserveHolds',
    'Get-ChatqSpareHolds', 'Send-ChatqUsageSoon', 'Wait-ChatqUntil', 'Invoke-ChatqPick'
$slWas = @{}
foreach ($k in $slFns) { $slWas[$k] = (Get-Item "function:$k").ScriptBlock }
$slJob = New-TestJob 'card redesign' 'a spare job under the loop'
$script:slId = [string]$slJob.id
$script:slKeep = New-Object System.Collections.Generic.List[bool]
$script:slWaits = New-Object System.Collections.Generic.List[datetime]
$script:slPicks = 0
$slRun = {
    param($Hold)
    $script:slHold = $Hold
    $script:slKeep.Clear(); $script:slWaits.Clear(); $script:slPicks = 0
    Invoke-ChatqWatchLoop -Foreground *> $null
}
try {
    $slWasGet = $slWas['Get-ChatqJobs']
    Set-Item function:Get-ChatqJobs { @(& $slWasGet | Where-Object { $_.id -eq $script:slId }) }
    Set-Item function:Restore-ChatqWatchState { param($W) $false }
    Set-Item function:Repair-ChatqInterrupted { }
    Set-Item function:Test-ChatqHeldWaiting { $false }
    Set-Item function:Test-ChatqReplyOpen { param($Cfg) $false }
    Set-Item function:Invoke-ChatqWatchAutoScan { param($W) 0 }
    Set-Item function:Clear-ChatqStrayFiles { @() }
    Set-Item function:Update-ChatqBlock { param($W, $Job, [switch]$Force) }
    Set-Item function:Set-ChatqKeepAwake { param([bool]$On) $script:slKeep.Add($On) }
    Set-Item function:Save-ChatqWatchState { param($W) }
    Set-Item function:Write-ChatqBoard { }
    Set-Item function:Write-ChatqWatchLog { param([string]$Text) }
    Set-Item function:Sync-ChatqAskHook { $null }
    Set-Item function:Invoke-ChatqReping { $null }
    Set-Item function:Get-ChatqReserveHolds { param($Jobs, $Now) @{} }
    Set-Item function:Send-ChatqUsageSoon { param($W, $Queued) $null }
    Set-Item function:Invoke-ChatqPick { param($W, $Job) $script:slPicks++ }
    Set-Item function:Get-ChatqSpareHolds { param($Jobs, $Now) @{ $script:slId = $script:slHold } }
    # the loop leaves through its stop path on the next pass
    Set-Item function:Wait-ChatqUntil { param($At) $script:slWaits.Add($At); Set-Content -LiteralPath $script:ChatqStopPath -Value 'stop' -Encoding ASCII }
    $slSoon = (Get-Date).AddMinutes(5)
    & $slRun @{ Until = $slSoon; Kind = 'no-figure'; Soft = $true }
    $slSoftKeep = @($script:slKeep); $slSoftWaits = @($script:slWaits); $slSoftPicks = $script:slPicks
    $slStart = (Get-Date).AddMinutes(40)
    & $slRun @{ Until = $slStart; Kind = 'starts'; Soft = $false }
    $slHardKeep = @($script:slKeep); $slHardWaits = @($script:slWaits); $slHardPicks = $script:slPicks
    Remove-Item -LiteralPath $script:ChatqStopPath -Force -EA SilentlyContinue
}
finally {
    foreach ($k in $slWas.Keys) { Set-Item "function:$k" $slWas[$k] }
}
Check 'watch loop: a spare job that only looks again wakes the loop at that time, picks nothing, and holds the machine awake for nothing' (
    $slSoftPicks -eq 0 -and $slSoftWaits.Count -eq 1 -and $slSoftWaits[0] -eq $slSoon -and $slSoftKeep.Count -ge 1 -and @($slSoftKeep | Where-Object { $_ }).Count -eq 0) (
    "picks $slSoftPicks waits $($slSoftWaits -join ',') keep $($slSoftKeep -join ',')")
Check 'watch loop: a spare job that waits for its last minutes to begin holds the machine awake, and the loop wakes within its 15 minutes of looking' (
    $slHardPicks -eq 0 -and $slHardWaits.Count -eq 1 -and ($slHardWaits[0] - (Get-Date)).TotalMinutes -gt 13 -and ($slHardWaits[0] - (Get-Date)).TotalMinutes -le 15 -and
    @($slHardKeep | Where-Object { $_ }).Count -ge 1) "picks $slHardPicks waits $($slHardWaits -join ',') keep $($slHardKeep -join ',')"
$null = Remove-ChatqJob (Find-ChatqJob $slJob.id) 'test'

# chatq ... -WhenSpare as typed: the minutes on the job, the lines said, Codex and an open job refused
$spPass = Lock-Queue { chatq 'card redesign' -Prompt 'in the spare quota' -WhenSpare 45 6>&1 | Out-String -Width 300 }
$spMade = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare quota' })[0]
$spDefault = Lock-Queue { chatq 'card redesign' -Prompt 'in the spare default' -WhenSpare *> $null }
$spMadeDef = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare default' })[0]
Check 'chatq -WhenSpare 45 queues the job with whenSpare 45 and says when it runs' (
    $spMade -and $spMade.whenSpare -eq 45 -and $spPass -like '*runs only in the last 45 min of the 5h window, while it has quota left*') "$($spMade.whenSpare) | $spPass"
Check 'chatq -WhenSpare alone is 30 minutes, and the title keeps its words' ($spMadeDef -and $spMadeDef.whenSpare -eq 30 -and $spMadeDef.cwd -eq $projA) "$($spMadeDef.whenSpare) $($spMadeDef.cwd)"
# a shortened switch, a number in the middle of the title, and a splat (which has no line to read)
$null = Lock-Queue { chatq 'card redesign' -Prompt 'in the spare short' -WhenS 50 *> $null }
$spMadeShort = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare short' })[0]
$null = Lock-Queue { chatq card -WhenSpare 55 redesign -Prompt 'in the spare mid' *> $null }
$spMadeMid = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare mid' })[0]
$spOpts = @{ Prompt = 'in the spare splat'; WhenSpare = $true }
$spSplat = Lock-Queue { chatq 'card redesign' @spOpts 6>&1 | Out-String -Width 300 }
$spMadeSplat = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare splat' })[0]
Check 'chatq -WhenS 50 and a number in the middle of the title: the minutes on the job, the chat found by the words that are left' (
    $spMadeShort -and $spMadeShort.whenSpare -eq 50 -and $spMadeMid -and $spMadeMid.whenSpare -eq 55 -and $spMadeMid.cwd -eq $projA) "$($spMadeShort.whenSpare) / $($spMadeMid.whenSpare) $($spMadeMid.cwd)"
Check 'chatq @splat -WhenSpare: 30 minutes, and it says no minutes were read' (
    $spMadeSplat -and $spMadeSplat.whenSpare -eq 30 -and $spSplat -like '*gave no minutes to read from this call - 30 used*') "$($spMadeSplat.whenSpare) | $spSplat"
$spCount = @(Get-ChatqJobs).Count
$spBad = Lock-Queue { chatq 'card redesign' -Prompt 'in the spare bad' -WhenSpare 4 6>&1 | Out-String -Width 300 }
$spCodex = Lock-Queue { chatq 'Codex gitignore thread' -Prompt 'in the spare codex' -WhenSpare 30 6>&1 | Out-String -Width 300 }
$spOpen = Lock-Queue { chatq $spMade.seq -WhenSpare 6>&1 | Out-String -Width 300 }
Check 'chatq -WhenSpare outside 5 to 120, for a Codex chat, or beside a job number queues nothing and says why' (
    @(Get-ChatqJobs).Count -eq $spCount -and $spBad -like '*5 to 120 minutes*nothing queued*' -and $spCodex -like '*-WhenSpare is for a Claude chat*nothing queued*' -and
    $spOpen -like '*only opens one; nothing changed*') "$spBad | $spCodex | $spOpen"
Check 'chatq -WhenSpare is in the cheat sheet' ((@(Write-ChatqCheatSheet 6>&1 | ForEach-Object { "$_" }) -join "`n").Contains('-WhenSpare [30]')) ''
foreach ($spX in @($spMade, $spMadeDef, $spMadeShort, $spMadeMid, $spMadeSplat)) { if ($spX) { $null = Remove-ChatqJob (Find-ChatqJob $spX.id) 'test' } }

# chatusage: tokens per day and per project, from fake transcripts - a
# repeated message, a subagent's file, two days, two projects, a file and a
# record from before the window
$cuHome = Join-Path $sb 'usage-claude'
$cuRoot = Join-Path $cuHome 'projects'
$cuNoon = (Get-Date).Date.AddHours(12)
function New-UsageRecord([string]$Msg, [string]$Req, [datetime]$At, [string]$Cwd, [int[]]$Tok, [string]$Model = 'claude-opus-5', [switch]$Side) {
    ConvertTo-NodeJson ([ordered]@{ type = 'assistant'; isSidechain = [bool]$Side; requestId = $Req; timestamp = $At.ToUniversalTime().ToString('o'); cwd = $Cwd
            message = [ordered]@{ id = $Msg; model = $Model; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'x' })
                usage = [ordered]@{ input_tokens = $Tok[0]; output_tokens = $Tok[1]; cache_creation_input_tokens = $Tok[2]; cache_read_input_tokens = $Tok[3] } } })
}
function Write-UsageFile([string]$Proj, [string]$Rel, [string[]]$Lines, [datetime]$Written) {
    $p = Join-Path (Join-Path $cuRoot (Get-Slug $Proj)) $Rel
    $null = New-Item -ItemType Directory -Path (Split-Path $p -Parent) -Force
    [System.IO.File]::WriteAllText($p, ($Lines -join "`n") + "`n", $utf8)
    (Get-Item -LiteralPath $p).LastWriteTime = $Written
}
$cuUser = ConvertTo-NodeJson ([ordered]@{ type = 'user'; timestamp = $cuNoon.ToUniversalTime().ToString('o'); cwd = $projA; message = [ordered]@{ role = 'user'; content = '"usage" of the "assistant"' } })
$cuDup = New-UsageRecord 'msg_1' 'req_1' $cuNoon $projA 100, 50, 1000, 2000
Write-UsageFile $projA 'chat1.jsonl' @(
    $cuUser, $cuDup, $cuDup,
    (New-UsageRecord 'msg_2' 'req_2' $cuNoon.AddMinutes(5) $projA 10, 5, 0, 0),
    (New-UsageRecord 'msg_3' 'req_3' $cuNoon.AddDays(-1) $projA 200, 100, 0, 5000),
    (New-UsageRecord 'msg_x' 'req_x' $cuNoon $projA 0, 0, 0, 0 '<synthetic>'),
    (New-UsageRecord 'msg_7' 'req_7' $cuNoon.AddDays(-10) $projA 9000, 9000, 9000, 9000)) (Get-Date)
Write-UsageFile $projA 'chat1\subagents\agent-1.jsonl' @(
    (New-UsageRecord 'msg_4' 'req_4' $cuNoon.AddMinutes(9) $projA 1, 2, 3, 4 -Side)) (Get-Date)
Write-UsageFile $projA 'old.jsonl' @((New-UsageRecord 'msg_6' 'req_6' $cuNoon.AddDays(-20) $projA 800000, 1, 1, 1)) (Get-Date).AddDays(-20)
Write-UsageFile $projM 'chat2.jsonl' @((New-UsageRecord 'msg_5' 'req_5' $cuNoon.AddMinutes(1) $projM 1000, 500, 0, 0)) (Get-Date)
$cuDay = @(Get-ChatUsageHistory -Days 7 -Cwd $projA -Root $cuRoot)
$cuToday = $cuDay | Where-Object { $_.Key -eq $cuNoon.ToString('yyyy-MM-dd') }
$cuYest = $cuDay | Where-Object { $_.Key -eq $cuNoon.AddDays(-1).ToString('yyyy-MM-dd') }
Check 'chatusage: two days, this project only, oldest first' ($cuDay.Count -eq 2 -and $cuDay[0].Key -eq $cuYest.Key) ($cuDay | Out-String)
Check 'chatusage: today adds the repeat once, the subagent in, the notice out' (
    $cuToday.Input -eq 111 -and $cuToday.Output -eq 57 -and $cuToday.CacheWrite -eq 1003 -and $cuToday.CacheRead -eq 2004 -and $cuToday.Turns -eq 3) ($cuToday | Out-String)
Check 'chatusage: yesterday' ($cuYest.Input -eq 200 -and $cuYest.Output -eq 100 -and $cuYest.CacheWrite -eq 0 -and $cuYest.CacheRead -eq 5000 -and $cuYest.Turns -eq 1) ($cuYest | Out-String)
$cuWide = @(Get-ChatUsageHistory -Days 30 -Cwd $projA -Root $cuRoot)
Check 'chatusage: a longer window takes the older day in, and its old file' (
    $cuWide.Count -eq 4 -and (($cuWide | Measure-Object Input -Sum).Sum -eq 809311)) (($cuWide | Out-String))
$cuAll = @(Get-ChatUsageHistory -Days 7 -AllProjects -Cwd $projA -Root $cuRoot)
Check 'chatusage: -AllProjects adds the other project' (($cuAll | Where-Object { $_.Key -eq $cuToday.Key }).Input -eq 1111) ($cuAll | Out-String)
$cuProj = @(Get-ChatUsageHistory -Days 7 -ByProject -AllProjects -Cwd $projA -Root $cuRoot)
Check 'chatusage: -ByProject names the folders, the larger first' (
    $cuProj.Count -eq 2 -and $cuProj[0].Key -eq 'projA' -and $cuProj[0].Input -eq 311 -and $cuProj[0].CacheRead -eq 7004 -and $cuProj[0].Turns -eq 4 -and
    $cuProj[1].Key -eq 'projA-Mobile' -and $cuProj[1].Output -eq 500 -and $cuProj[1].Turns -eq 1) ($cuProj | Out-String)
$cuElse = @(Get-ChatUsageHistory -Days 7 -ByProject -Cwd (Join-Path $work 'nowhere') -Root $cuRoot)
Check 'chatusage: a folder no tool knows gets every project' ($cuElse.Count -eq 2) ($cuElse | Out-String)
Check 'chatusage: nothing under a missing root' (@(Get-ChatUsageHistory -Root (Join-Path $sb 'no-such-usage')).Count -eq 0)
Check 'chatusage: counts read compact' (
    (Format-ChatUsageCount 950) -eq '950' -and (Format-ChatUsageCount 12300) -eq '12.3k' -and (Format-ChatUsageCount 123456) -eq '123k' -and
    (Format-ChatUsageCount 4100000) -eq '4.1M' -and (Format-ChatUsageCount 999999) -eq '1.0M' -and (Format-ChatUsageCount 0) -eq '0')
$cuHomeWas = $script:ChatClaudeHome
try {
    $script:ChatClaudeHome = $cuHome
    $cuOut = (chatusage -Days 7 6>&1 | Out-String -Width 200)
    $cuCodex = (chatusage -Provider codex 6>&1 | Out-String -Width 200)
    $cuNone = (chatusage -Days 7 -Provider claude -AllProjects 6>&1 | Out-String -Width 200)
}
finally { $script:ChatClaudeHome = $cuHomeWas }
Check 'chatusage: prints a line per day and a total, in compact counts' (
    $cuOut -match [regex]::Escape($cuNoon.ToString('yyyy-MM-dd')) -and $cuOut -match 'total\s+311\s+157\s+1\.0k\s+7\.0k\s+4' -and $cuOut -match 'no cost') $cuOut
Check 'chatusage: -Provider codex says it has no figures' ($cuCodex -like '*not read*' -and $cuCodex -notlike '*total*') $cuCodex
Check 'chatusage: -AllProjects total takes both projects' ($cuNone -match 'total\s+1\.3k') $cuNone
Remove-Item -LiteralPath $cuHome -Recurse -Force -EA SilentlyContinue

# chatusage: a file last written before the window is not opened even when
# it holds a record inside it; a tool input with keys that differ only by
# case (5.1's parser throws on it) still counts; -Days 1 is today only
$cuHome = Join-Path $sb 'usage-claude2'
$cuRoot = Join-Path $cuHome 'projects'
$projU = Join-Path $work 'projU'
Write-UsageFile $projU 'stale.jsonl' @((New-UsageRecord 'msg_s' 'req_s' $cuNoon $projU 700000, 1, 1, 1)) (Get-Date).AddDays(-20)
$cuCase = (New-UsageRecord 'msg_c' 'req_c' $cuNoon.AddMinutes(2) $projU 30, 40, 50, 60).Replace('"content":', '"zz":{"a":1,"A":2},"content":')
Write-UsageFile $projU 'fresh.jsonl' @(
    $cuCase,
    (New-UsageRecord 'msg_y' 'req_y' $cuNoon.AddDays(-1) $projU 5, 5, 5, 5)) (Get-Date)
$cuStale = @(Get-ChatUsageHistory -Days 7 -Cwd $projU -Root $cuRoot)
Check 'chatusage: a file written before the window is not opened' (
    (($cuStale | Measure-Object Input -Sum).Sum -eq 35) -and $cuStale.Count -eq 2) ($cuStale | Out-String)
Check 'chatusage: a tool input keyed a and A still counts' (
    ($cuStale | Where-Object { $_.Key -eq $cuNoon.ToString('yyyy-MM-dd') }).CacheRead -eq 60) ($cuStale | Out-String)
$cuOne = @(Get-ChatUsageHistory -Days 1 -Cwd $projU -Root $cuRoot)
Check 'chatusage: -Days 1 is today only' ($cuOne.Count -eq 1 -and $cuOne[0].Input -eq 30) ($cuOne | Out-String)
Remove-Item -LiteralPath $cuHome -Recurse -Force -EA SilentlyContinue

# chatcache: when each chat's prompt cache runs out, from fake transcripts and
# the clock seam. One project with a chat for each case, a sibling project
# whose slug has this one's as a prefix, and the time moved with
# $script:ChatqClockSeam. Replies are given by minutes before $ccNow.
$ccHome = Join-Path $sb 'cache-claude'
$ccProj = Join-Path $work 'projCc'
$ccOther = Join-Path $work 'projCcOther'
foreach ($d in $ccProj, $ccOther) { $null = New-Item -ItemType Directory -Path $d -Force }
$ccNow = Get-Date
function New-CacheReply([datetime]$At, [int]$Read, [int]$Made, [int]$H1 = 0, [string]$Cwd, [switch]$Side, [string]$Model = 'claude-opus-5') {
    ConvertTo-NodeJson ([ordered]@{ type = 'assistant'; isSidechain = [bool]$Side; requestId = "req_$([guid]::NewGuid().ToString('N'))"; timestamp = $At.ToUniversalTime().ToString('o'); cwd = $Cwd
            message = [ordered]@{ id = "msg_$([guid]::NewGuid().ToString('N'))"; model = $Model; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'x' })
                usage = [ordered]@{ input_tokens = 6; output_tokens = 40; cache_creation_input_tokens = $Made; cache_read_input_tokens = $Read
                    cache_creation = [ordered]@{ ephemeral_5m_input_tokens = ($Made - $H1); ephemeral_1h_input_tokens = $H1 } } } })
}
function New-CacheChat([string]$Proj, [string]$Id, [string]$Title, [string[]]$Replies, [datetime]$Written, [int]$PadBytes = 0, [switch]$Crlf) {
    $dir = Join-Path (Join-Path $ccHome 'projects') (Get-Slug $Proj)
    $null = New-Item -ItemType Directory -Path $dir -Force
    $p = Join-Path $dir "$Id.jsonl"
    $lines = [System.Collections.Generic.List[string]]::new()
    $lines.Add((ConvertTo-NodeJson ([ordered]@{ type = 'user'; isSidechain = $false; timestamp = $Written.AddHours(-1).ToUniversalTime().ToString('o'); cwd = $Proj; sessionId = $Id
                    message = [ordered]@{ role = 'user'; content = "ask for $Title" } })))
    if ($PadBytes) {
        $lines.Add((ConvertTo-NodeJson ([ordered]@{ type = 'user'; isSidechain = $false; timestamp = $Written.AddHours(-1).ToUniversalTime().ToString('o'); sessionId = $Id
                        message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; content = ('y' * $PadBytes) }) } })))
    }
    # each reply's request sent by a tool result at the reply's own time,
    # unless the case gives the user record before it itself
    $prev = ''
    foreach ($r in $Replies) {
        if ($r.StartsWith('{"type":"assistant"') -and -not $prev.StartsWith('{"type":"user"')) {
            $lines.Add((ConvertTo-NodeJson ([ordered]@{ type = 'user'; isSidechain = $r.Contains('"isSidechain":true'); timestamp = [regex]::Match($r, '"timestamp":"([^"]*)"').Groups[1].Value; sessionId = $Id
                            message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; content = 'ok' }) } })))
        }
        $lines.Add($r)
        $prev = $r
    }
    $lines.Add((ConvertTo-NodeJson ([ordered]@{ type = 'ai-title'; aiTitle = $Title; sessionId = $Id })))
    $nl = if ($Crlf) { "`r`n" } else { "`n" }
    [System.IO.File]::WriteAllText($p, ($lines -join $nl) + $nl, $utf8)
    (Get-Item -LiteralPath $p).LastWriteTime = $Written
}
function Set-CacheSession([int]$ProcId, [string]$Id, [string]$Status, [string]$Cwd) {
    $d = Join-Path $ccHome 'sessions'
    $null = New-Item -ItemType Directory -Path $d -Force
    [System.IO.File]::WriteAllText((Join-Path $d "$ProcId.json"), ([ordered]@{ pid = $ProcId; sessionId = $Id; cwd = $Cwd; status = $Status; kind = 'interactive'; startedAt = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() } | ConvertTo-Json -Compress), $utf8)
}
$ccAgo = { param($m) $ccNow.AddMinutes(-$m) }
$ccId = { param($n) ('cc{0:000000}-0000-4000-8000-{0:000000000000}' -f $n) }
# A: 5 min cache, 3 min ago: 2 min left, 100k cached
New-CacheChat $ccProj (& $ccId 1) 'Cache A five minute' @((New-CacheReply (& $ccAgo 3) 98000 2000 0 $ccProj)) (& $ccAgo 3)
# B: 18 min ago it only read, but an earlier reply wrote the 1 h cache: 1 h, 42 min left
New-CacheChat $ccProj (& $ccId 2) 'Cache B kept one hour' @((New-CacheReply (& $ccAgo 40) 10000 40000 40000 $ccProj), (New-CacheReply (& $ccAgo 18) 50000 0 0 $ccProj)) (& $ccAgo 18)
# C: the last reply wrote the 1 h cache: 50 min left
New-CacheChat $ccProj (& $ccId 3) 'Cache C wrote one hour' @((New-CacheReply (& $ccAgo 10) 20000 3000 3000 $ccProj)) (& $ccAgo 10)
# D: 5 min cache, 9 min ago: cold, 7k that a resume sends again
New-CacheChat $ccProj (& $ccId 4) 'Cache D cold' @((New-CacheReply (& $ccAgo 9) 6000 1000 0 $ccProj)) (& $ccAgo 9)
# E: 3 hours ago: cold, and not opened
New-CacheChat $ccProj (& $ccId 5) 'Cache E long cold' @((New-CacheReply (& $ccAgo 180) 6000 1000 0 $ccProj)) (& $ccAgo 180)
# F: 12 min ago on the 5 min cache - cold, but a session at work now: busy
New-CacheChat $ccProj (& $ccId 6) 'Cache F at work' @((New-CacheReply (& $ccAgo 12) 30000 500 0 $ccProj)) (& $ccAgo 12)
# G: a real reply 4 min ago, then a subagent's and a limit notice after it: neither counts
New-CacheChat $ccProj (& $ccId 7) 'Cache G notices after' @(
    (New-CacheReply (& $ccAgo 4) 70000 500 0 $ccProj),
    (New-CacheReply (& $ccAgo 2) 999000 1000 1000 $ccProj -Side),
    (New-CacheReply (& $ccAgo 1) 0 0 0 $ccProj -Model '<synthetic>')) (& $ccAgo 1)
# H: a reply that cached nothing is no cache to run out
New-CacheChat $ccProj (& $ccId 8) 'Cache H nothing cached' @((New-CacheReply (& $ccAgo 1) 0 0 0 $ccProj)) (& $ccAgo 1)
# I: more than a day ago: not listed at all
New-CacheChat $ccProj (& $ccId 9) 'Cache I a day gone' @((New-CacheReply (& $ccAgo 1800) 6000 1000 0 $ccProj)) (& $ccAgo 1800)
# K: a tool input keyed a and A (5.1's parser throws on it): read off the text
New-CacheChat $ccProj (& $ccId 10) 'Cache K keys a and A' @((New-CacheReply (& $ccAgo 2) 60000 800 0 $ccProj).Replace('"content":', '"zz":{"a":1,"A":2},"content":')) (& $ccAgo 2)
# L: a long record before the reply, so the tail read starts inside one
New-CacheChat $ccProj (& $ccId 11) 'Cache L long file' @((New-CacheReply (& $ccAgo 1) 80000 100 0 $ccProj)) (& $ccAgo 1) -PadBytes 700000
# M: the 1 h cache written 30 min ago, then 25 replies that only read it (a long run of
# tool calls): the last 20 replies hold no write, the chat is still on the 1 h cache
New-CacheChat $ccProj (& $ccId 13) 'Cache M long read run' @(
    (New-CacheReply (& $ccAgo 30) 10000 40000 40000 $ccProj)
    foreach ($i in 0..24) { New-CacheReply (& $ccAgo (29 - $i * 0.5)) 60000 0 0 $ccProj }) (& $ccAgo 17)
# N: at work, but nothing of its reply is in the transcript yet
New-CacheChat $ccProj (& $ccId 14) 'Cache N no reply yet' @() (& $ccAgo 2)
# O: the 5 min cache, its reply exactly 5 min ago: out at this very second, so cold
New-CacheChat $ccProj (& $ccId 15) 'Cache O on the second' @((New-CacheReply (& $ccAgo 5) 4000 1000 0 $ccProj)) (& $ccAgo 5)
# P: the 5 min cache, 59 min ago: cold, but opened for what a resume sends again
New-CacheChat $ccProj (& $ccId 16) 'Cache P nearly an hour' @((New-CacheReply (& $ccAgo 59) 8000 2000 0 $ccProj)) (& $ccAgo 59)
# Q: written with CRLF line ends, and a tool input keyed a and A: read off the text with a \r on each line
New-CacheChat $ccProj (& $ccId 17) 'Cache Q crlf lines' @((New-CacheReply (& $ccAgo 2) 40000 500 500 $ccProj).Replace('"content":', '"zz":{"a":1,"A":2},"content":')) (& $ccAgo 2) -Crlf
# R: a long answer - its request sent 3 min ago, the reply written 1 min ago: the
# 5 min cache counts from the request, 2 min left, not 4
New-CacheChat $ccProj (& $ccId 18) 'Cache R long answer' @(
    (ConvertTo-NodeJson ([ordered]@{ type = 'user'; isSidechain = $false; timestamp = (& $ccAgo 3).ToUniversalTime().ToString('o'); sessionId = (& $ccId 18)
            message = [ordered]@{ role = 'user'; content = 'write it all out' } })),
    (New-CacheReply (& $ccAgo 1) 30000 2000 0 $ccProj)) (& $ccAgo 1)
# the sibling project
New-CacheChat $ccOther (& $ccId 12) 'Cache other project' @((New-CacheReply (& $ccAgo 2) 9000 100 0 $ccOther)) (& $ccAgo 2)

$ccHomeWas = $script:ChatClaudeHome
$ccAliveWas = $script:ChatqAliveSeam
$ccSelWas = ${function:Select-ChatInProject}
try {
    $script:ChatClaudeHome = $ccHome
    $script:ChatqClockSeam = $ccNow
    # the real session registry: F and N at work, A waiting on its user, and D's
    # file naming a process that is gone (the alive seam says only 4801-4803 run)
    $script:ChatqAliveSeam = { param($e) $e.Pid -in 4801, 4802, 4803 }
    Set-CacheSession 4801 (& $ccId 6) 'busy' $ccProj
    Set-CacheSession 4802 (& $ccId 1) 'waiting' $ccProj
    Set-CacheSession 4803 (& $ccId 14) 'busy' $ccProj
    Set-CacheSession 4899 (& $ccId 4) 'busy' $ccProj
    $ccSt = @(Get-ChatCacheState -Cwd $ccProj)
    $ccStAll = @(Get-ChatCacheState -Cwd $ccProj -AllProjects -Live @())
    $ccStHour = @(Get-ChatCacheState -Cwd $ccProj -Hours 1 -Live @())
    $script:ChatqClockSeam = $ccNow.AddMinutes(3)
    $ccLater = @(Get-ChatCacheState -Cwd $ccProj -Live @())
    $script:ChatqClockSeam = $ccNow
    # a row whose When is no date: left out, the rest still listed
    ${function:Select-ChatInProject} = {
        param([object[]]$Rows, [switch]$AllProjects, [string]$Cwd)
        @(& $ccSelWas $Rows -AllProjects:$AllProjects -Cwd $Cwd) + [pscustomobject]@{ Provider = 'claude'; Id = 'bad'; Title = 'Cache bad when'; Group = ''; Path = ''; When = 'not a date'; Hidden = $false }
    }
    $ccStBad = try { @(Get-ChatCacheState -Cwd $ccProj -Live @()) } catch { $_ }
    ${function:Select-ChatInProject} = $ccSelWas
    Push-Location -LiteralPath $ccProj
    try {
        $ccOut = (chatcache 6>&1 | Out-String -Width 200)
        $ccOutAll = (chatcache -AllProjects 6>&1 | Out-String -Width 200)
        $ccCodex = (chatcache -Provider codex 6>&1 | Out-String -Width 200)
    }
    finally { Pop-Location }
    Remove-Item -LiteralPath (Join-Path $ccHome 'sessions') -Recurse -Force -EA SilentlyContinue
    $script:ChatqClockSeam = $ccNow.AddMinutes(60)
    Push-Location -LiteralPath $ccProj
    try { $ccOutCold = (chatcache 6>&1 | Out-String -Width 200) }
    finally { Pop-Location }
}
finally {
    ${function:Select-ChatInProject} = $ccSelWas
    $script:ChatqAliveSeam = $ccAliveWas
    $script:ChatqClockSeam = $null
    $script:ChatClaudeHome = $ccHomeWas
}
$ccBy = { param($rows, $n) @($rows | Where-Object { $_.Id -eq (& $ccId $n) })[0] }
$ccA = & $ccBy $ccSt 1; $ccB = & $ccBy $ccSt 2; $ccC = & $ccBy $ccSt 3; $ccD = & $ccBy $ccSt 4; $ccE = & $ccBy $ccSt 5
$ccF = & $ccBy $ccSt 6; $ccG = & $ccBy $ccSt 7; $ccH = & $ccBy $ccSt 8; $ccK = & $ccBy $ccSt 10; $ccL = & $ccBy $ccSt 11
Check 'chatcache: a 5 min cache 3 min after its reply is warm with 2 min left, and the 100k it holds' (
    $ccA.State -eq 'warm' -and $ccA.CacheKind -eq '5m' -and [Math]::Abs($ccA.Remaining.TotalSeconds - 120) -lt 1 -and $ccA.CachedTokens -eq 100000 -and
    $ccA.Ttl.TotalMinutes -eq 5 -and [Math]::Abs(($ccA.ExpiresAt - $ccNow.AddMinutes(2)).TotalSeconds) -lt 1) ($ccA | Out-String)
Check 'chatcache: a chat whose recent replies wrote the 1 h cache keeps that TTL when the last only read - 42 min left' (
    $ccB.State -eq 'warm' -and $ccB.CacheKind -eq '1h' -and [Math]::Abs($ccB.Remaining.TotalSeconds - 2520) -lt 1 -and $ccB.CachedTokens -eq 50000) ($ccB | Out-String)
Check 'chatcache: a last reply that wrote the 1 h cache is 1 h - 50 min left' (
    $ccC.State -eq 'warm' -and $ccC.CacheKind -eq '1h' -and [Math]::Abs($ccC.Remaining.TotalSeconds - 3000) -lt 1 -and $ccC.CachedTokens -eq 23000) ($ccC | Out-String)
Check 'chatcache: past its TTL is cold with what a resume sends again; over an hour is cold unopened' (
    $ccD.State -eq 'cold' -and $ccD.CachedTokens -eq 7000 -and $ccD.Remaining -eq [TimeSpan]::Zero -and $ccE.State -eq 'cold' -and $null -eq $ccE.CachedTokens) "$($ccD | Out-String) $($ccE | Out-String)"
Check 'chatcache: a chat at work is busy, though its cache would be cold; a session that waits on you is not' (
    $ccF.State -eq 'busy' -and $ccF.CachedTokens -eq 30500 -and $ccA.State -eq 'warm') ($ccF | Out-String)
Check 'chatcache: a subagent''s reply and a limit notice after the last real reply are not read' (
    $ccG.State -eq 'warm' -and $ccG.CacheKind -eq '5m' -and $ccG.CachedTokens -eq 70500 -and [Math]::Abs($ccG.Remaining.TotalSeconds - 60) -lt 1) ($ccG | Out-String)
Check 'chatcache: a reply that cached nothing is cold; a chat over a day old is not listed' (
    $ccH.State -eq 'cold' -and $ccH.CachedTokens -eq 0 -and $null -eq (& $ccBy $ccSt 9)) "$($ccH | Out-String)"
Check 'chatcache: a tool input keyed a and A, and a reply behind a long record, are read all the same' (
    $ccK.State -eq 'warm' -and $ccK.CachedTokens -eq 60800 -and $ccL.State -eq 'warm' -and $ccL.CachedTokens -eq 80100 -and [Math]::Abs($ccL.Remaining.TotalSeconds - 240) -lt 1) "$($ccK | Out-String) $($ccL | Out-String)"
$ccM = & $ccBy $ccSt 13; $ccN = & $ccBy $ccSt 14; $ccO = & $ccBy $ccSt 15; $ccP = & $ccBy $ccSt 16; $ccQ = & $ccBy $ccSt 17; $ccR = & $ccBy $ccSt 18
Check 'chatcache: 25 replies that only read, after a 1 h write, keep the chat on the 1 h cache - 43 min left' (
    $ccM.State -eq 'warm' -and $ccM.CacheKind -eq '1h' -and $ccM.CachedTokens -eq 60000 -and [Math]::Abs($ccM.Remaining.TotalSeconds - 2580) -lt 1) ($ccM | Out-String)
Check 'chatcache: a CRLF transcript read off the text is read all the same' (
    $ccQ.State -eq 'warm' -and $ccQ.CacheKind -eq '1h' -and $ccQ.CachedTokens -eq 40500 -and [Math]::Abs($ccQ.Remaining.TotalSeconds - 3480) -lt 1) ($ccQ | Out-String)
Check 'chatcache: a long answer counts from its request - sent 3 min ago, written 1 min ago, 2 min left, not 4' (
    $ccR.State -eq 'warm' -and $ccR.CacheKind -eq '5m' -and [Math]::Abs($ccR.Remaining.TotalSeconds - 120) -lt 1 -and $ccR.CachedTokens -eq 32000 -and
    [Math]::Abs(($ccR.LastAt - $ccNow.AddMinutes(-1)).TotalSeconds) -lt 1) ($ccR | Out-String)
Check 'chatcache: a reply exactly its TTL old is cold; one 59 min old is opened for its size, one past an hour is not' (
    $ccO.State -eq 'cold' -and $ccO.Remaining -eq [TimeSpan]::Zero -and $ccO.CachedTokens -eq 5000 -and
    $ccP.State -eq 'cold' -and $ccP.CachedTokens -eq 10000 -and $null -eq $ccE.CachedTokens) "$($ccO | Out-String) $($ccP | Out-String)"
Check 'chatcache: a chat at work with no reply in its transcript is busy with no size and no cache kind' (
    $ccN.State -eq 'busy' -and $null -eq $ccN.CachedTokens -and $null -eq $ccN.CacheKind -and $ccN.Remaining -eq [TimeSpan]::Zero) ($ccN | Out-String)
Check 'chatcache: the session registry is read for real - a dead process''s busy entry and a waiting one do not make a chat busy' (
    $ccD.State -eq 'cold' -and $ccA.State -eq 'warm' -and $ccF.State -eq 'busy') ''
Check 'chatcache: -Hours narrows the list, and a row with no date is left out without stopping it' (
    $null -ne (& $ccBy $ccStHour 16) -and $null -eq (& $ccBy $ccStHour 5) -and $ccStBad -isnot [System.Management.Automation.ErrorRecord] -and
    @($ccStBad).Count -eq 16 -and @($ccStBad | Where-Object { $_.Title -like '*bad when' }).Count -eq 0) "$(@($ccStBad).Count) $($ccStBad | Out-String)"
$ccOrder = (@($ccSt | ForEach-Object { $_.Title.Substring(6, 1) }) -join ',')
Check 'chatcache: busy first, warm by time left, then cold newest first - this project only' (
    $ccOrder -eq 'F,N,G,A,R,K,L,B,M,C,Q,H,O,D,P,E' -and @($ccSt | Where-Object { $_.Title -like '*other project' }).Count -eq 0 -and @($ccStAll | Where-Object { $_.Title -like '*other project' }).Count -eq 1) $ccOrder
$ccLaterWarm = (@($ccLater | Where-Object { $_.State -eq 'warm' } | ForEach-Object { $_.Title.Substring(6, 1) }) -join ',')
Check 'chatcache: three minutes on, the 5 min caches are cold (K runs out that very second) and the later ones still warm' (
    $ccLaterWarm -eq 'L,B,M,C,Q' -and @($ccLater | Where-Object { $_.State -eq 'cold' }).Count -eq 11) $ccLaterWarm
Check 'chatcache: lists the warm ones with time left, cache and size, the one at work as that, and counts the cold' (
    $ccOut -like '*Codex is not covered*' -and $ccOut -like '*at work now (5m cache)*Cache F at work*' -and $ccOut -like '*warm 1m left (5m cache)*Cache G*' -and
    $ccOut -like '*warm 2m left (5m cache)*100k*Cache A*' -and $ccOut -like '*warm 42m left (1h cache)*50.0k*Cache B*' -and $ccOut -like '*warm 50m left (1h cache)*Cache C*' -and
    $ccOut.IndexOf('Cache F') -lt $ccOut.IndexOf('Cache G') -and $ccOut.IndexOf('Cache G') -lt $ccOut.IndexOf('Cache A') -and $ccOut.IndexOf('Cache A') -lt $ccOut.IndexOf('Cache B') -and
    $ccOut -match 'at work now\s+\?\s+Cache N no reply yet' -and $ccOut -like '*warm 43m left (1h cache)*60.0k*Cache M*' -and
    $ccOut -match '(?m)^  5 cold - a resume sends the whole prompt again\s*$' -and $ccOut -notlike '*Cache D*' -and $ccOut -notlike '*other project*') $ccOut
Check 'chatcache -AllProjects adds the other project' ($ccOutAll -like '*Cache other project*' -and $ccOutAll -like '*projCcOther*') $ccOutAll
Check 'chatcache -Provider codex says it is not covered and lists nothing' ($ccCodex -like '*Codex is not covered*' -and $ccCodex -notlike '*warm*' -and $ccCodex -notlike '*cold*') $ccCodex
Check 'chatcache: an hour on, nothing is warm and every chat counts as cold' (
    $ccOutCold -like '*no chat has a warm cache*' -and $ccOutCold -match '(?m)^  16 cold - ') $ccOutCold
Check 'chatcache is on the cheat sheet, has help, and the lazy shell has a stand-in for it' (
    (chat *>&1 | Out-String -Width 300).Contains('chatcache [-AllProjects]') -and (Get-Help chatcache).Synopsis -like 'Which chats*prompt cache*' -and 'chatcache' -in $script:ChatShellCommands) ''
Remove-Item -LiteralPath $ccHome -Recurse -Force -EA SilentlyContinue

# chatchanges: the files each turn of a chat changed, from fake transcripts -
# an edit that failed, a Write that made a file, a MultiEdit, a prompt with a
# reminder beside it, a command's echo that is no turn, a notebook, a path
# outside the project, one file under two spellings, a subagent's edit, a
# call written twice, and a record 5.1's parser throws on
Section 'chatchanges'
$tcProj = Join-Path $work 'projTc'
$null = New-Item -ItemType Directory -Path $tcProj -Force
$tcId = '18181818-1818-4181-8181-181818181818'
$tcBase = (Get-Date).ToUniversalTime().AddHours(-3)
$tcAt = { param([int]$Min) $tcBase.AddMinutes($Min).ToString('o') }
$tcSid = $tcId
function New-TcUser($Content, [int]$Min) {
    ConvertTo-NodeJson ([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = $Content }
            uuid = [guid]::NewGuid().ToString(); timestamp = (& $tcAt $Min); cwd = $tcProj; sessionId = $tcSid })
}
function New-TcCall([string]$Id, [string]$Name, $In, [int]$Min, [switch]$Side) {
    ConvertTo-NodeJson ([ordered]@{ parentUuid = $null; isSidechain = [bool]$Side; type = 'assistant'
            message = [ordered]@{ model = 'claude-opus-5'; id = "msg_$Id"; type = 'message'; role = 'assistant'
                content = @([ordered]@{ type = 'tool_use'; id = $Id; name = $Name; input = $In }) }
            uuid = [guid]::NewGuid().ToString(); timestamp = (& $tcAt $Min); cwd = $tcProj; sessionId = $tcSid })
}
function New-TcResult([string]$Id, [string]$Text, [int]$Min, [switch]$Err) {
    $b = [ordered]@{ tool_use_id = $Id; type = 'tool_result'; content = $Text }
    if ($Err) { $b.is_error = $true }
    ConvertTo-NodeJson ([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = @($b) }
            uuid = [guid]::NewGuid().ToString(); timestamp = (& $tcAt $Min); cwd = $tcProj; sessionId = $tcSid })
}
$tcA = Join-Path $tcProj 'src\a.ps1'
$tcB = Join-Path $tcProj 'src\b.ps1'
$tcC = Join-Path $tcProj 'src\c.ps1'
$tcNew = Join-Path $tcProj 'docs\new.md'
$tcNb = Join-Path $tcProj 'nb\x.ipynb'
$tcOut = 'C:/Users/someone/plans/p.md'
$tcFlip = if ($tcProj[0] -cmatch '[A-Z]') { $tcProj.Substring(0, 1).ToLower() + $tcProj.Substring(1) } else { $tcProj.Substring(0, 1).ToUpper() + $tcProj.Substring(1) }
$tcNew2 = ($tcFlip -replace '\\', '/') + '/docs/new2.md'
$tcNew2Same = Join-Path $tcProj 'docs\new2.md'
$tcCase = (New-TcCall 'toolu_c1' 'Edit' ([ordered]@{ file_path = $tcB; old_string = 'x'; new_string = 'y' }) 33).Replace('"content":', '"zz":{"a":1,"A":2},"content":')
$tcEdit3 = New-TcCall 'toolu_30' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'q'; new_string = 'r' }) 21
$tcLines = @(
    (New-TcCall 'toolu_00' 'Read' ([ordered]@{ file_path = $tcA }) 0),
    (New-TcUser "add the parser`nand its second line, which is not shown" 1),
    (New-TcCall 'toolu_10' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'a'; new_string = 'b' }) 2),
    (New-TcResult 'toolu_10' 'The file has been updated successfully.' 2),
    (New-TcCall 'toolu_11' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'zzz'; new_string = 'b' }) 3),
    (New-TcResult 'toolu_11' 'String to replace not found in file.' 3 -Err),
    (New-TcCall 'toolu_12' 'Write' ([ordered]@{ file_path = $tcNew; content = 'hello' }) 4),
    (New-TcResult 'toolu_12' 'File created successfully at: docs/new.md' 4),
    (New-TcCall 'toolu_13' 'MultiEdit' ([ordered]@{ file_path = $tcB; edits = @([ordered]@{ old_string = '1'; new_string = '2' }, [ordered]@{ old_string = '3'; new_string = '4' }, [ordered]@{ old_string = '5'; new_string = '6' }) }) 5),
    (New-TcResult 'toolu_13' 'Applied 3 edits.' 5),
    (New-TcUser 'what does it do?' 10),
    (New-TcCall 'toolu_20' 'Read' ([ordered]@{ file_path = $tcB }) 11),
    (New-TcUser @([ordered]@{ type = 'text'; text = 'fix the rest' }, [ordered]@{ type = 'text'; text = '<system-reminder>a hook said so</system-reminder>' }) 20),
    $tcEdit3, $tcEdit3,
    (New-TcResult 'toolu_30' 'The file has been updated successfully.' 21),
    (New-TcCall 'toolu_31' 'Write' ([ordered]@{ file_path = $tcC; content = 'again' }) 22),
    (New-TcResult 'toolu_31' 'The file /x/src/c.ps1 has been updated successfully.' 22),
    (New-TcCall 'toolu_32' 'NotebookEdit' ([ordered]@{ notebook_path = $tcNb; new_source = 's'; cell_id = 'c1' }) 23),
    (New-TcCall 'toolu_33' 'Edit' ([ordered]@{ file_path = $tcOut; old_string = 'a'; new_string = 'b' }) 24),
    (New-TcCall 'toolu_34' 'Bash' ([ordered]@{ command = 'sed -i s/a/b/ src/a.ps1' }) 25),
    (New-TcUser '<command-name>/model</command-name><command-args>opus</command-args>' 28),
    (New-TcUser 'ship it' 30),
    (New-TcCall 'toolu_40' 'Write' ([ordered]@{ file_path = $tcNew2; content = 'n' }) 31),
    (New-TcResult 'toolu_40' 'File created successfully at: docs/new2.md' 31),
    (New-TcCall 'toolu_41' 'Edit' ([ordered]@{ file_path = $tcNew2Same; old_string = 'n'; new_string = 'm' }) 32),
    $tcCase,
    (ConvertTo-NodeJson ([ordered]@{ type = 'ai-title'; aiTitle = 'Changes ledger'; sessionId = $tcSid }))
)
$tcPath = Join-Path (Join-Path (Join-Path $claudeHome 'projects') (Get-Slug $tcProj)) "$tcId.jsonl"
$null = New-Item -ItemType Directory -Path (Split-Path $tcPath -Parent) -Force
[System.IO.File]::WriteAllText($tcPath, ($tcLines -join "`n") + "`n", $utf8)
# the subagent's own transcript: an edit of a.ps1 in the third turn, and one
# before the first prompt, which no turn owns
$tcSub = Join-Path (Join-Path (Split-Path $tcPath -Parent) $tcId) 'subagents\workflows\wf_1\agent-a1.jsonl'
$null = New-Item -ItemType Directory -Path (Split-Path $tcSub -Parent) -Force
[System.IO.File]::WriteAllText($tcSub, ((
            (New-TcCall 'toolu_s0' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'e'; new_string = 'f' }) -5 -Side),
            (New-TcCall 'toolu_s1' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'g'; new_string = 'h' }) 26 -Side)) -join "`n") + "`n", $utf8)
[System.IO.File]::WriteAllText((Join-Path (Split-Path $tcSub -Parent) 'journal.jsonl'), '{"event":"x","name":"Edit"}' + "`n", $utf8)

$tc = @(Get-ChatTurnChanges -Path $tcPath)
Check 'chatchanges: only the turns that changed files, numbered among all, and a command''s echo is no turn' (
    $tc.Count -eq 3 -and ($tc.Turn -join ',') -eq '1,3,4') ($tc | Out-String)
Check 'chatchanges: a turn''s header is the first line of the prompt, and its time' (
    $tc[0].Prompt -eq 'add the parser' -and $tc[2].Prompt -eq 'ship it' -and
    [Math]::Abs(($tc[0].At - $tcBase.ToLocalTime().AddMinutes(1)).TotalSeconds) -lt 2) "$($tc[0].Prompt) / $($tc[0].At)"
$tcF1 = @($tc[0].Files)
Check 'chatchanges: turn one - a refused edit is not counted, Write created a file, MultiEdit counts its edits, in first-edit order' (
    ($tcF1.Path -join ',') -eq 'src/a.ps1,docs/new.md,src/b.ps1' -and $tcF1[0].Edits -eq 1 -and -not $tcF1[0].Created -and
    $tcF1[1].Edits -eq 1 -and $tcF1[1].Created -and $tcF1[2].Edits -eq 3 -and $tc[0].Edits -eq 5) ($tcF1 | Out-String)
$tcF3 = @($tc[1].Files)
Check 'chatchanges: turn three - a prompt with a reminder beside it, a call written twice counts once, the subagent''s edit is in and marked' (
    ($tcF3.Path -join ',') -eq "src/a.ps1,src/c.ps1,nb/x.ipynb,$tcOut" -and $tcF3[0].Edits -eq 2 -and $tcF3[0].ByAgent -eq 1 -and
    -not $tcF3[1].Created -and $tcF3[1].Edits -eq 1 -and $tcF3[2].Edits -eq 1 -and $tcF3[3].FullPath -eq $tcOut.Replace('/', '\') -and $tc[1].Edits -eq 5) ($tcF3 | Out-String)
$tcF4 = @($tc[2].Files)
Check 'chatchanges: one file under two spellings of its path is one - created, then edited - and a record 5.1 cannot parse still counts' (
    ($tcF4.Path -join ',') -eq 'docs/new2.md,src/b.ps1' -and $tcF4[0].Created -and $tcF4[0].Edits -eq 2 -and $tcF4[1].Edits -eq 1) ($tcF4 | Out-String)
$tcLast = @(Get-ChatTurnChanges -Path $tcPath -Turns 2)
$tcSince = @(Get-ChatTurnChanges -Path $tcPath -Since $tcBase.ToLocalTime().AddMinutes(15))
$tcNoAg = @(Get-ChatTurnChanges -Path $tcPath -NoAgents)
$tcElse = @(Get-ChatTurnChanges -Path $tcPath -Root (Join-Path $work 'elsewhere'))
Check 'chatchanges: -Turns keeps the last ones, -Since those from then, -NoAgents leaves the subagent out, another -Root makes paths whole' (
    ($tcLast.Turn -join ',') -eq '3,4' -and ($tcSince.Turn -join ',') -eq '3,4' -and
    $tcNoAg[1].Files[0].Edits -eq 1 -and $tcNoAg[1].Files[0].ByAgent -eq 0 -and $tcElse[0].Files[0].Path -eq ($tcA.Replace('\', '/'))) "$($tcLast.Turn -join ',') / $($tcSince.Turn -join ',')"
Check 'chatchanges: a transcript that is not there gives nothing' (@(Get-ChatTurnChanges -Path (Join-Path $sb 'no-such-chat.jsonl') -Root $tcProj).Count -eq 0)

$tcWas = $PWD.Path
try {
    Set-Location -LiteralPath $tcProj
    $tcOut1 = (chatchanges 6>&1 | Out-String -Width 200)
    $tcOut2 = (chatchanges 'Changes ledger' -Turns 1 6>&1 | Out-String -Width 200)
    $tcOut3 = (chatchanges 'Changes ledger' -Since 10m 6>&1 | Out-String -Width 200)
    $tcOut4 = (chatchanges 'Changes ledger' -Since 12h 6>&1 | Out-String -Width 200)
    $tcOut5 = (chatchanges -Since soon 6>&1 | Out-String -Width 200)
    $tcOut6 = (chatchanges 'Codex gitignore thread' 6>&1 | Out-String -Width 200)
    $tcTabOut = @((TabExpansion2 -inputScript 'chatchanges Chang' -cursorColumn 17).CompletionMatches | ForEach-Object CompletionText)
}
finally { Set-Location -LiteralPath $tcWas }
$tcDot = [regex]::Escape($script:ChatqDot)
Check 'chatchanges: with no target, the newest Claude chat of this project - its turns, each file with its count' (
    $tcOut1 -match "(?m)^  Changes ledger  $tcDot  3 turns with file changes\s*$" -and
    $tcOut1 -match '(?m)^  \d\d-\d\d \d\d:\d\d  add the parser\s*$' -and $tcOut1 -match '(?m)^  \d\d-\d\d \d\d:\d\d  ship it\s*$' -and
    $tcOut1 -match '(?m)^      src/a\.ps1 +1 edit\s*$' -and $tcOut1 -match '(?m)^      docs/new\.md +created\s*$' -and $tcOut1 -match '(?m)^      src/b\.ps1 +3 edits\s*$') $tcOut1
Check 'chatchanges: a subagent''s edit is marked, a created file that was edited again says both' (
    $tcOut1 -match '(?m)^      src/a\.ps1 +2 edits \(1 by subagent\)\s*$' -and $tcOut1 -match '(?m)^      docs/new2\.md +created, 1 edit\s*$') $tcOut1
Check 'chatchanges: the turns are oldest first, newest last' (
    $tcOut1.IndexOf('add the parser') -lt $tcOut1.IndexOf('fix the rest') -and $tcOut1.IndexOf('fix the rest') -lt $tcOut1.IndexOf('ship it')) $tcOut1
Check 'chatchanges -Turns 1 shows the newest turn and says how many are left' (
    $tcOut2 -match "  $tcDot  1 turn with" -and $tcOut2 -like '*ship it*' -and $tcOut2 -notlike '*add the parser*' -and $tcOut2 -match '(?m)^  \+ 2 earlier turns changed files') $tcOut2
Check 'chatchanges -Since says so when nothing changed in that time, and takes every turn since a long one' (
    $tcOut3 -like '*0 turns with file changes*' -and $tcOut3 -like '*no file changes recorded in that time*' -and $tcOut4 -like '*3 turns with file changes*') "$tcOut3 / $tcOut4"
Check 'chatchanges refuses a -Since it cannot read, in one line' ($tcOut5 -match "^\s*-Since 'soon': use 1d, 12h, 90m or a time like 09:00\s*$") $tcOut5
Check 'chatchanges: a Codex chat says it is not read yet' ($tcOut6 -like '*Codex chats not yet*') $tcOut6
Check 'chatchanges is on the cheat sheet, has help, completes a title, and the lazy shell has a stand-in for it' (
    (chat *>&1 | Out-String -Width 300).Contains('chatchanges ["title"]') -and (Get-Help chatchanges).Synopsis -like 'The files each turn*' -and
    ($tcTabOut -join ',') -like "*Changes ledger*" -and 'chatchanges' -in $script:ChatShellCommands) ($tcTabOut -join ',')
$tcOut7 = ''
try {
    Set-Location -LiteralPath $tcProj
    $tcOut7 = (chatchanges 'Changes ledger' -Since 12h -Turns 2 6>&1 | Out-String -Width 200)
}
finally { Set-Location -LiteralPath $tcWas }
Check 'chatchanges -Since with -Turns keeps the count, and says how many earlier turns are left' (
    $tcOut7 -match "  $tcDot  2 turns with" -and $tcOut7 -notlike '*add the parser*' -and $tcOut7 -match '(?m)^  \+ 1 earlier turn changed files') $tcOut7

# a second chat: calls that failed (a Write, a MultiEdit), calls and results
# 5.1's parser cannot read (keys that differ only by case), two calls in one
# record, an edit before the first prompt and one after the last, and a turn
# that goes on past the -Since asked for
$tcId2 = '19191919-1919-4191-9191-191919191919'
$tcCk = '"zz":{"a":1,"A":2},"content":'
function Add-TcCk([string]$Json) { $Json.Replace('"content":', $tcCk) }
$tcNew3 = Join-Path $tcProj 'docs\new3.md'
$tcTwo = ConvertTo-NodeJson ([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'
        message = [ordered]@{ role = 'assistant'; content = @(
                [ordered]@{ type = 'tool_use'; id = 'toolu_d1'; name = 'Edit'; input = [ordered]@{ file_path = $tcA; old_string = 'a'; new_string = 'b' } },
                [ordered]@{ type = 'tool_use'; id = 'toolu_d2'; name = 'Edit'; input = [ordered]@{ file_path = $tcB; old_string = 'a'; new_string = 'b' } }) }
        uuid = [guid]::NewGuid().ToString(); timestamp = (& $tcAt 13); cwd = $tcProj; sessionId = $tcSid })
$tcMulti = { param($n) [ordered]@{ file_path = $tcB; edits = @(1..$n | ForEach-Object { [ordered]@{ old_string = "o$_"; new_string = "n$_" } }) } }
$tcLines2 = @(
    (New-TcCall 'toolu_e0' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'a'; new_string = 'b' }) -2),
    (New-TcUser 'first try' 1),
    (New-TcCall 'toolu_f1' 'Write' ([ordered]@{ file_path = $tcNew3; content = 'x' }) 2),
    (New-TcResult 'toolu_f1' 'Permission denied' 2 -Err),
    (New-TcCall 'toolu_f2' 'MultiEdit' (& $tcMulti 3) 3),
    (New-TcResult 'toolu_f2' 'String not found' 3 -Err),
    (New-TcUser 'second try' 10),
    (Add-TcCk (New-TcCall 'toolu_g1' 'Write' ([ordered]@{ file_path = $tcNew3; content = 'x' }) 11)),
    (Add-TcCk (New-TcResult 'toolu_g1' 'File created successfully at: docs/new3.md' 11)),
    (Add-TcCk (New-TcCall 'toolu_g2' 'MultiEdit' (& $tcMulti 4) 12)),
    (Add-TcCk (New-TcCall 'toolu_g3' 'MultiEdit' ([ordered]@{ file_path = $tcC; edits = @([ordered]@{ old_string = 'p'; new_string = 'q' }, [ordered]@{ old_string = 'r'; new_string = 's' }) }) 12)),
    (Add-TcCk (New-TcResult 'toolu_g3' 'Edit failed' 12 -Err)),
    $tcTwo,
    (Add-TcCk (New-TcUser 'third try' 20)),
    (Add-TcCk (New-TcCall 'toolu_h1' 'Edit' ([ordered]@{ file_path = $tcC; old_string = 'a'; new_string = 'b' }) 21))
)
$tcPath2 = Join-Path (Split-Path $tcPath -Parent) "$tcId2.jsonl"
[System.IO.File]::WriteAllText($tcPath2, ($tcLines2 -join "`n") + "`n", $utf8)
$tc2 = @(Get-ChatTurnChanges -Path $tcPath2)
Check 'chatchanges: a Write and a MultiEdit that failed are not changes, and a call before the first prompt is in no turn' (
    ($tc2.Turn -join ',') -eq '2,3' -and @($tc2[0].Files | Where-Object { $_.Path -eq 'src/a.ps1' }).Edits -eq 1) ($tc2 | Out-String)
$tcG = @($tc2[0].Files)
Check 'chatchanges: unparsable lines are read by text - the call, its created result, MultiEdit''s edits, a failed one left out, two calls in one record' (
    ($tcG.Path -join ',') -eq 'docs/new3.md,src/b.ps1,src/a.ps1' -and $tcG[0].Created -and $tcG[0].Edits -eq 1 -and
    $tcG[1].Edits -eq 5 -and $tcG[2].Edits -eq 1 -and $tc2[0].Edits -eq 7) ($tcG | Out-String)
Check 'chatchanges: a prompt on a line that cannot be parsed is still a turn, and an edit after the last prompt is its own' (
    $tc2[1].Prompt -eq 'third try' -and ($tc2[1].Files.Path -join ',') -eq 'src/c.ps1') ($tc2 | Out-String)
# -Since between two edits of a turn that began before it: that turn is kept,
# with the edits made since
$tcMid = @(Get-ChatTurnChanges -Path $tcPath2 -Since $tcBase.ToLocalTime().AddMinutes(12.5))
Check 'chatchanges -Since: a turn that began earlier but went on past it is listed with only the edits since' (
    ($tcMid.Turn -join ',') -eq '2,3' -and ($tcMid[0].Files.Path -join ',') -eq 'src/a.ps1,src/b.ps1' -and $tcMid[0].Files[1].Edits -eq 1 -and $tcMid[0].Edits -eq 2) ($tcMid | Out-String)

# a third: a paste of over 2 MB (5.1's parser stops there) as the first prompt
# - its cwd lies past the first 64 KB - then a big Write and a big MultiEdit
$tcId3 = '1a1a1a1a-1a1a-41a1-a1a1-1a1a1a1a1a1a'
$tcBigText = 'x' * 2300000
$tcBlk = 'y' * 200000
$tcNew4 = Join-Path $tcProj 'docs\new4.md'
$tcLines3 = @(
    (New-TcUser 'PLACEHOLDER' 1).Replace('PLACEHOLDER', "big paste\n$tcBigText"),
    (New-TcCall 'toolu_k1' 'Write' ([ordered]@{ file_path = $tcNew4; content = 'PLACEHOLDER' }) 2).Replace('PLACEHOLDER', $tcBigText),
    (New-TcResult 'toolu_k1' 'File created successfully at: docs/new4.md' 2),
    (New-TcCall 'toolu_k2' 'MultiEdit' ([ordered]@{ file_path = $tcB; edits = @(1..12 | ForEach-Object { [ordered]@{ old_string = "o$_"; new_string = 'PLACEHOLDER' } }) }) 3).Replace('PLACEHOLDER', $tcBlk)
)
$tcPath3 = Join-Path (Split-Path $tcPath -Parent) "$tcId3.jsonl"
[System.IO.File]::WriteAllText($tcPath3, ($tcLines3 -join "`n") + "`n", $utf8)
$tcRoot3 = Get-ChatTurnRoot $tcPath3
$tc3 = @(Get-ChatTurnChanges -Path $tcPath3)
Check 'chatchanges: a cwd past the first 64 KB is found, so paths still come out relative' (
    $tcRoot3 -ieq $tcProj -and ($tc3.Files.Path -join ',') -eq 'docs/new4.md,src/b.ps1') "$tcRoot3 / $($tc3.Files.Path -join ',')"
Check 'chatchanges: a prompt over 2 MB is still a turn, and a big MultiEdit still counts every edit' (
    $tc3.Count -eq 1 -and $tc3[0].Prompt -eq 'big paste' -and $tc3[0].Files[0].Created -and $tc3[0].Files[1].Edits -eq 12) ($tc3 | Out-String)

Remove-Item -LiteralPath $tcPath -Force -EA SilentlyContinue
Remove-Item -LiteralPath $tcPath2 -Force -EA SilentlyContinue
Remove-Item -LiteralPath $tcPath3 -Force -EA SilentlyContinue
Remove-Item -LiteralPath (Join-Path (Split-Path $tcPath -Parent) $tcId) -Recurse -Force -EA SilentlyContinue
