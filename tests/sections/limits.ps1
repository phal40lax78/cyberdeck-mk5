# tests/sections/limits.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'limits'
$b = Get-ChatqClaudeBlock $claudeHome
Check 'future reset found, past one ignored' ($b -and [Math]::Abs(($b.Until - [DateTimeOffset]::FromUnixTimeSeconds($future).LocalDateTime).TotalSeconds) -lt 2) $b
Check 'the record''s own time comes with it' ($b -and $b.At -and $b.At -lt (Get-Date)) $b.At
$x = Get-ChatqCodexBlock $codexHome
Check 'codex full window found' ($x -and $x.Type -eq 'five_hour') $x
$d = ConvertFrom-ChatqLimitText 'try again at Sep 21st, 2026 8:37 AM.'
Check 'codex prose reset time parsed' ($d -eq [datetime]'2026-09-21 08:37') $d
$cut = @(Get-ChatqCutOffChats @())
Check 'cut-off chats listed' (@($cut | Where-Object { $_.Id -eq $idFw }).Count -eq 1) ($cut | ForEach-Object Title)
# the chat the limit just stopped is the one most likely to be missing from the
# index, and a uuid is not what "chatq '<title>' -Continue" below asks for
Remove-ChatIndexRow $pFw
$row = @(Get-ChatqCutOffChats @() | Where-Object { $_.Id -eq $idFw })[0]
Check 'one missing from the index still shows its title' ($row -and $row.Title -eq 'Parser rewrite and plugin unification') "$($row.Title)"
$null = Sync-ChatIndex
# the title is read from the transcript: the index, loaded for it, would stay
# parsed for the overlay's life
$script:ChatIndexCache = $null; $script:ChatIndexStamp = $null
$row = @(Get-ChatqCutOffChats @() | Where-Object { $_.Id -eq $idFw })[0]
Check 'and with the chat in the index, the cut-off scan leaves the index unread' ($row.Title -eq 'Parser rewrite and plugin unification' -and $null -eq $script:ChatIndexStamp) "$($row.Title) / $($script:ChatIndexStamp)"

# Antigravity: agy leaves no transcript with a limit in it, so a bucket at 0% is
# the figure the overlay asked of `agy usage` (overlay.json header.usage[]),
# read by Get-ChatqAgyBlock. Written to a file of its own, with the sandbox's
# put back after.
$agOvWas = Read-TestFile $script:ChatOverlayPath
$agNow = Get-Date
$agMs = { param($d) [DateTimeOffset]::new($d).ToUnixTimeMilliseconds() }
$agReset = $agNow.AddDays(3)
$agEntry = { param($pct, $reset = $agReset, $label = 'week', $ago = 2, $stale = $false)
    [pscustomobject]@{ provider = 'Antigravity'; source = 'live'; stale = $stale; at = (& $agMs $agNow.AddMinutes(-$ago))
        windows = @([pscustomobject]@{ label = $label; percent = $pct; resetsAt = $(if ($reset) { & $agMs $reset }); limited = ($pct -ge 100) }) } }
$agFile = { param($e) [System.IO.File]::WriteAllText($script:ChatOverlayPath, ([ordered]@{ schema = 1; at = (& $agMs $agNow); header = [ordered]@{ usage = @($e) } } | ConvertTo-Json -Depth 8 -Compress), $utf8) }
$agJob = [pscustomobject]@{ id = 'ag-block'; seq = 9001; provider = 'antigravity'; home = $null; notBefore = $null; deferUntil = $null; retryAt = $null; sendNow = $false; model = $null }
try {
    $agFull = Get-ChatqAgyBlock @(& $agEntry 100) $agNow
    $agLess = Get-ChatqAgyBlock @(& $agEntry 99.9) $agNow
    # 0.3% left: the overlay rounds the percent to 100 and leaves limited false
    $agRound = & $agEntry 100
    $agRound.windows[0].limited = $false
    $agRounded = Get-ChatqAgyBlock @($agRound) $agNow
    $agPast = Get-ChatqAgyBlock @(& $agEntry 100 $agNow.AddMinutes(-1)) $agNow
    $agNoReset = Get-ChatqAgyBlock @(& $agEntry 100 $null) $agNow
    $agStale = Get-ChatqAgyBlock @(& $agEntry 100 $agReset 'week' 2 $true) $agNow
    $agOld = Get-ChatqAgyBlock @(& $agEntry 100 $agReset 'week' 31) $agNow
    $agFresh = Get-ChatqAgyBlock @(& $agEntry 100 $agReset 'week' 29) $agNow
    $agOther = Get-ChatqAgyBlock @(& $agEntry 100 $agReset '5h') $agNow
    $agNone = Get-ChatqAgyBlock @() $agNow
    $agNotAgy = Get-ChatqAgyBlock @([pscustomobject]@{ provider = 'Codex'; source = 'live'; stale = $false; at = (& $agMs $agNow); windows = @([pscustomobject]@{ label = 'week'; percent = 100; resetsAt = (& $agMs $agReset) }) }) $agNow
    $agTwo = & $agEntry 100
    $agTwo.windows = @([pscustomobject]@{ label = 'week'; percent = 100; resetsAt = (& $agMs $agNow.AddDays(1)); limited = $true }, [pscustomobject]@{ label = 'week'; percent = 100; resetsAt = (& $agMs $agReset); limited = $true }, [pscustomobject]@{ label = 'week'; percent = 20; resetsAt = (& $agMs $agNow.AddDays(9)); limited = $false })
    $agLatest = Get-ChatqAgyBlock @($agTwo) $agNow
    Check 'antigravity: a weekly bucket at 0% remaining is a block - until its reset, weekly, from the usage figure, with the figure''s own time' (
        $agFull -and [Math]::Abs(($agFull.Until - $agReset).TotalSeconds) -lt 1 -and $agFull.Type -eq 'weekly' -and $agFull.Source -eq 'usage' -and
        [Math]::Abs(($agFull.At - $agNow.AddMinutes(-2)).TotalSeconds) -lt 1) "$($agFull | ConvertTo-Json -Compress)"
    Check 'antigravity: no block for a bucket under 100% (or rounded to 100 with some left), a reset already passed or unknown, a stale figure, one over 30 minutes old, another window, another provider or no figure; 29 minutes old still counts' (
        -not $agLess -and -not $agRounded -and -not $agPast -and -not $agNoReset -and -not $agStale -and -not $agOld -and $agFresh -and -not $agOther -and -not $agNone -and -not $agNotAgy) (
        "$agLess / $agPast / $agNoReset / $agStale / $agOld / $agFresh / $agOther / $agNone / $agNotAgy")
    Check 'antigravity: of several full weekly windows the latest reset wins' ($agLatest -and [Math]::Abs(($agLatest.Until - $agReset).TotalSeconds) -lt 1) "$($agLatest | ConvertTo-Json -Compress)"

    # the watcher: Update-ChatqBlock reads the overlay's figure for an agy job, never Claude's transcripts
    $Wa = New-ChatqWatchState
    & $agFile (& $agEntry 100)
    Update-ChatqBlock $Wa $agJob -Force
    $agBlocked = $Wa.blocked['antigravity']
    $agDue = Get-ChatqDueTime $Wa $agJob $agNow
    $agScanned = [bool]$Wa.scannedAt['antigravity']
    Check 'antigravity: Update-ChatqBlock puts the lane in $W.blocked as weekly, and the job waits until its reset and a minute' (
        $agBlocked -and $agBlocked.Type -eq 'weekly' -and [Math]::Abs(($agBlocked.Until - $agReset).TotalSeconds) -lt 1 -and $agScanned -and
        $agDue -and [Math]::Abs(($agDue - $agReset.AddSeconds(60)).TotalSeconds) -lt 1) "$($agBlocked | ConvertTo-Json -Compress) / $agDue"
    # an allowed probe after the figure: the record is history, as for any lane
    $Wh2 = New-ChatqWatchState
    $Wh2.lastAllowed['antigravity'] = Get-Date
    Update-ChatqBlock $Wh2 $agJob -Force
    Check 'antigravity: a figure written before an allowed probe is history, not a wall' ($null -eq $Wh2.blocked['antigravity']) "$($Wh2.blocked['antigravity'] | ConvertTo-Json -Compress)"
    # no figure, a stale one, one over 30 minutes old, one under 100%: no block (and Claude's own limit, in this sandbox, is not read for it)
    $agNoBlock = foreach ($e in @($null, (& $agEntry 100 $agReset 'week' 2 $true), (& $agEntry 100 $agReset 'week' 45), (& $agEntry 60))) {
        if ($e) { & $agFile $e } else { Remove-Item -LiteralPath $script:ChatOverlayPath -Force -EA SilentlyContinue }
        $Wn = New-ChatqWatchState
        Update-ChatqBlock $Wn $agJob -Force
        [bool]$Wn.blocked['antigravity']
    }
    Check 'antigravity: no block with no overlay file, a stale figure, one over 30 minutes old or one under 100%' (@($agNoBlock | Where-Object { $_ }).Count -eq 0 -and @($agNoBlock).Count -eq 4) "$($agNoBlock -join ',')"
    # a reset already passed: no new block, and one held is lifted by the next allowed probe
    & $agFile (& $agEntry 100 $agNow.AddMinutes(-5))
    $Wp = New-ChatqWatchState
    $Wp.blocked['antigravity'] = [pscustomobject]@{ Until = $agNow.AddMinutes(-4); Type = 'weekly'; Source = 'usage'; At = $agNow.AddDays(-1) }
    Update-ChatqBlock $Wp $agJob -Force
    $agSame = $Wp.blocked['antigravity'].Until -eq $agNow.AddMinutes(-4)
    $agCleared = Confirm-ChatqAllowed $Wp $agJob
    Check 'antigravity: after the reset no block is made, and Confirm-ChatqAllowed clears the old one (the probe allows an agy job)' (
        $agSame -and $agCleared -eq $true -and $null -eq $Wp.blocked['antigravity']) "$agSame / $agCleared / $($Wp.blocked['antigravity'])"
}
finally { Restore-TestFile $script:ChatOverlayPath $agOvWas }

# the reserve covers agy's weekly bucket with no code of its own: the week window, the provider matched case-blind
$agRsv = @{ week = 15 }
$agHold = Get-ChatqReserveHold -Usage @(& $agEntry 85) -Reserve $agRsv -Provider 'antigravity' -JobHome '' -Now $agNow
$agBelow = Get-ChatqReserveHold -Usage @(& $agEntry 84) -Reserve $agRsv -Provider 'antigravity' -JobHome '' -Now $agNow
$agFive = Get-ChatqReserveHold -Usage @(& $agEntry 85) -Reserve @{ '5h' = 20 } -Provider 'antigravity' -JobHome '' -Now $agNow
$agClaude = Get-ChatqReserveHold -Usage @(& $agEntry 85) -Reserve $agRsv -Provider 'claude' -JobHome '' -Now $agNow
Check 'antigravity: usage.reserve.week holds an agy job at or past 100 minus it, until the reset and a minute; not under it, not for a 5h-only reserve, not a Claude job' (
    $agHold -and [Math]::Abs(($agHold.Until - $agReset.AddSeconds(60)).TotalSeconds) -lt 1 -and $agHold.Why -eq 'keeps 15% of week' -and -not $agBelow -and -not $agFive -and -not $agClaude) "$($agHold | ConvertTo-Json -Compress) / $agBelow / $agFive / $agClaude"
