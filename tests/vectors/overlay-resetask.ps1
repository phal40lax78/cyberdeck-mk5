# tests/vectors/overlay-resetask.ps1: native/vectors/overlay-resetask.json, the
# reset ask (native/overlay/collect/src/ask.rs): which chats the limit, or a
# window's restart, cut off can be offered a continue now, and the header.ask
# the overlay cycle makes of it. Read by native/overlay/collect/tests/resetask.rs.
# Two kinds of case, each in a zone (input.zone: its Windows id, and the
# offsets the Rust runner reads it by):
#
# - ask: Get-ChatqResetAsk over input.cuts ({id, title, why, at, resetsAt,
#   limitUuid, cause}; UTC stamps or null), input.held (session ids),
#   input.asked (cut keys), input.jobs ({sessionId, state}), input.limited
#   and input.restartOnly, at input.now. The answer is null, or the
#   header.ask Invoke-ChatOverlayCycle makes of it, but for its deadline:
#   {count, resetsAt (epoch ms or null), keys, restart, cause, titles, left}.
# - deadline: which deadline header.ask takes where PowerShell's host also
#   made an ask (the shadow's rule, native/SPEC.md 3.10): input.ps ({keys,
#   restart, deadline}, or null) and input.ask ({keys, restart}, or null)
#   are compared by their exact keys and restart count; the answer is
#   {deadline: "ps" | "own"}, whose deadline the shadow shows.
#
# Times are UTC stamps. Zone Korea Standard Time unless a case says.

function Get-NvResetaskKst { [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 } }
function Get-NvResetaskPacific { [ordered]@{ id = 'Pacific Standard Time'; change = '2026-11-01T09:00:00Z'; before = -420; after = -480 } }

function ConvertTo-NvResetaskLocal($Stamp) {
    if ($null -eq $Stamp -or $Stamp -eq '') { return $null }
    return [datetime]::Parse([string]$Stamp, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function ConvertTo-NvResetaskCut($C) {
    return [pscustomobject]@{ Id = [string]$C.id; Title = [string]$C.title; Why = [string]$C.why; At = (ConvertTo-NvResetaskLocal $C.at)
        ResetsAt = (ConvertTo-NvResetaskLocal $C.resetsAt); LimitUuid = [string]$C.limitUuid; Cause = [string]$C.cause }
}

function ConvertTo-NvResetaskSet($List) {
    $h = @{}
    foreach ($k in @($List)) { if ($null -ne $k) { $h[[string]$k] = $true } }
    return $h
}

function Invoke-NvResetaskAsk($In) {
    $cuts = @(foreach ($c in @($In.cuts)) { if ($null -eq $c) { $null } else { ConvertTo-NvResetaskCut $c } })
    $jobs = @(foreach ($j in @($In.jobs)) { [pscustomobject]@{ sessionId = [string]$j.sessionId; state = [string]$j.state } })
    $now = ConvertTo-NvResetaskLocal $In.now
    $held = ConvertTo-NvResetaskSet $In.held
    $asked = ConvertTo-NvResetaskSet $In.asked
    $lim = [bool]$In.limited
    if ([bool]$In.restartOnly) { $a = Get-ChatqResetAsk -CutOff $cuts -Held $held -Asked $asked -Jobs $jobs -Limited $lim -Now $now -RestartOnly }
    else { $a = Get-ChatqResetAsk -CutOff $cuts -Held $held -Asked $asked -Jobs $jobs -Limited $lim -Now $now }
    if (-not $a) { return $null }
    return [ordered]@{
        count = [int]$a.Count
        resetsAt = $(if ($a.ResetsAt) { [int64](ConvertTo-ChatOverlayMs $a.ResetsAt) } else { $null })
        keys = @($a.Keys | ForEach-Object { [string]$_ })
        restart = [int]$a.Restart
        cause = [string]$a.Cause
        titles = @($a.Items | Select-Object -First 5 | ForEach-Object { Format-ChatTitle ([string]$_.Title) 60 })
        left = @($a.Left | ForEach-Object { "$(Format-ChatTitle ([string]$_.Title) 60) - open in a terminal; its own claude continues it" })
    }
}

function Invoke-NvResetaskDeadline($In) {
    # the shadow's rule: PowerShell's deadline where its ask has this ask's
    # keys (case and order) and restart count, else the shadow's own
    if ($null -eq $In.ps -or $null -eq $In.ask) { return [ordered]@{ deadline = 'own' } }
    $a = [string[]]@($In.ps.keys)
    $b = [string[]]@($In.ask.keys)
    $same = ($a.Count -eq $b.Count) -and ([int]$In.ps.restart -eq [int]$In.ask.restart)
    if ($same) { for ($i = 0; $i -lt $a.Count; $i++) { if ($a[$i] -cne $b[$i]) { $same = $false } } }
    return [ordered]@{ deadline = $(if ($same) { 'ps' } else { 'own' }) }
}

Register-NvVector -Name 'overlay-resetask' -About "The reset ask: Get-ChatqResetAsk over scripted cut-offs, held chats, answered keys and jobs, and the header.ask the overlay cycle makes of it; the deadline the shadow shows; times are UTC, the zone Korea Standard Time unless a case says" -Cases {
    $kst = Get-NvResetaskKst
    $pac = Get-NvResetaskPacific
    $now = '2026-10-20T03:00:00Z'
    # a limit cut-off: cut off at 01:00, its reset at 02:00 (an hour behind now)
    $lim = { param($id = 'sid1', $at = '2026-10-20T01:00:00Z', $reset = '2026-10-20T02:00:00Z', $uuid = 'u1', $title = 'a chat')
        [ordered]@{ id = $id; title = $title; why = 'limit'; at = $at; resetsAt = $reset; limitUuid = $uuid; cause = '' } }
    $rst = { param($id = 'sid2', $at = '2026-10-20T02:30:00Z', $cause = 'oom', $uuid = 'r2', $title = 'a restarted chat')
        [ordered]@{ id = $id; title = $title; why = 'restart'; at = $at; resetsAt = $null; limitUuid = $uuid; cause = $cause } }
    $A = { param($n, $o = @{})
        $i = [ordered]@{ kind = 'ask'; zone = $kst; now = $now; cuts = @(& $lim); held = @(); asked = @(); jobs = @(); limited = $false; restartOnly = $false }
        foreach ($k in @($o.Keys | Sort-Object)) { $i[$k] = $o[$k] }
        [ordered]@{ name = "ask $n"; input = $i } }
    $D = { param($n, $ps, $ask)
        [ordered]@{ name = "deadline $n"; input = [ordered]@{ kind = 'deadline'; ps = $ps; ask = $ask } } }

    # --- the limit's chats: the reset and the five minutes ------------------
    & $A 'one limit chat, its reset an hour behind'
    & $A 'the reset exactly five minutes behind' @{ cuts = @(& $lim 'sid1' '2026-10-20T01:00:00Z' '2026-10-20T02:55:00Z') }
    & $A 'the reset a second short of five minutes' @{ cuts = @(& $lim 'sid1' '2026-10-20T01:00:00Z' '2026-10-20T02:55:01Z') }
    & $A 'the reset ahead' @{ cuts = @(& $lim 'sid1' '2026-10-20T01:00:00Z' '2026-10-20T04:00:00Z') }
    & $A 'the reset exactly twelve hours behind' @{ cuts = @(& $lim 'sid1' '2026-10-19T14:00:00Z' '2026-10-19T15:00:00Z') }
    & $A 'the reset a second inside twelve hours' @{ cuts = @(& $lim 'sid1' '2026-10-19T14:00:00Z' '2026-10-19T15:00:01Z') }
    & $A 'the reset a day behind' @{ cuts = @(& $lim 'sid1' '2026-10-18T14:00:00Z' '2026-10-18T15:00:00Z') }
    & $A 'a limit with no reset' @{ cuts = @(& $lim 'sid1' '2026-10-20T01:00:00Z' $null) }
    & $A 'a limit with no cut-off time but a reset' @{ cuts = @(& $lim 'sid1' $null '2026-10-20T02:00:00Z') }
    & $A 'a limit with no cut-off time, no uuid' @{ cuts = @(& $lim 'sid1' $null '2026-10-20T02:00:00Z' '') }
    & $A 'a limit, no uuid: the time names it' @{ cuts = @(& $lim 'sid1' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' '') }
    & $A 'a limit, why in capitals' @{ cuts = @([ordered]@{ id = 'sid1'; title = 't'; why = 'LIMIT'; at = '2026-10-20T01:00:00Z'; resetsAt = '2026-10-20T02:00:00Z'; limitUuid = 'u1'; cause = '' }) }
    & $A 'a 529 is no limit' @{ cuts = @([ordered]@{ id = 'sid1'; title = 't'; why = 'overloaded'; at = '2026-10-20T01:00:00Z'; resetsAt = '2026-10-20T02:00:00Z'; limitUuid = 'u1'; cause = '' }) }
    & $A 'no id' @{ cuts = @(& $lim '') }
    & $A 'no cut-offs' @{ cuts = @() }
    & $A 'a null among the cut-offs' @{ cuts = @($null, (& $lim)) }
    & $A 'two limits, the later cut-off first' @{ cuts = @((& $lim 'sidA' '2026-10-20T00:30:00Z' '2026-10-20T01:30:00Z' 'uA' 'old one'), (& $lim 'sidB' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'uB' 'new one')) }
    & $A 'two limits, the later reset is the ask''s' @{ cuts = @((& $lim 'sidA' '2026-10-20T01:30:00Z' '2026-10-20T01:40:00Z' 'uA'), (& $lim 'sidB' '2026-10-20T01:00:00Z' '2026-10-20T02:20:00Z' 'uB')) }
    & $A 'two limits, one reset not yet' @{ cuts = @((& $lim 'sidA' '2026-10-20T01:30:00Z' '2026-10-20T02:00:00Z' 'uA'), (& $lim 'sidB' '2026-10-20T01:00:00Z' '2026-10-20T04:00:00Z' 'uB')) }
    & $A 'two limits cut off at the same time' @{ cuts = @((& $lim 'sidA' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'uA'), (& $lim 'sidB' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'uB')) }
    & $A 'three limits cut off at the same time, in the order given' @{ cuts = @((& $lim 'sidC' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'uC'), (& $lim 'sidA' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'uA'), (& $lim 'sidB' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'uB')) }
    & $A 'a limit with no cut-off time sorts last' @{ cuts = @((& $lim 'sidA' $null '2026-10-20T02:00:00Z' 'uA'), (& $lim 'sidB' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'uB')) }

    # --- twenty chats at once (Windows PowerShell sorts them its own way) ----
    $many = @(foreach ($n in 1..20) { & $lim ('sid{0:D2}' -f $n) ('2026-10-20T01:{0:D2}:00Z' -f ($n % 4)) '2026-10-20T02:00:00Z' ('u{0:D2}' -f $n) ('chat {0}' -f $n) })
    & $A 'twenty limit chats, four cut-off times' @{ cuts = $many }
    $same = @(foreach ($n in 1..20) { & $lim ('sid{0:D2}' -f $n) '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' ('u{0:D2}' -f $n) ('chat {0}' -f $n) })
    & $A 'twenty limit chats cut off at once' @{ cuts = $same }
    $seven = @(foreach ($n in 1..7) { & $lim ('sid{0}' -f $n) ('2026-10-20T01:0{0}:00Z' -f (8 - $n)) '2026-10-20T02:00:00Z' ('u{0}' -f $n) ('chat {0}' -f $n) })
    & $A 'seven chats: five titles' @{ cuts = $seven }

    # --- the restart's chats ------------------------------------------------
    & $A 'a restart alone' @{ cuts = @(& $rst) }
    & $A 'a restart is no reset: resetsAt null' @{ cuts = @(& $rst 'sid2' '2026-10-20T02:59:00Z' 'crash') }
    & $A 'a restart just inside twelve hours' @{ cuts = @(& $rst 'sid2' '2026-10-19T15:00:01Z') }
    & $A 'a restart exactly twelve hours old' @{ cuts = @(& $rst 'sid2' '2026-10-19T15:00:00Z') }
    & $A 'a restart older than twelve hours' @{ cuts = @(& $rst 'sid2' '2026-10-19T10:00:00Z') }
    & $A 'a restart with no time' @{ cuts = @(& $rst 'sid2' $null) }
    & $A 'a restart in the future' @{ cuts = @(& $rst 'sid2' '2026-10-20T05:00:00Z') }
    & $A 'a restart, why in capitals' @{ cuts = @([ordered]@{ id = 'sid2'; title = 't'; why = 'RESTART'; at = '2026-10-20T02:30:00Z'; resetsAt = $null; limitUuid = 'r2'; cause = 'oom' }) }
    & $A 'a restart and a limit: the newer cut-off first' @{ cuts = @((& $lim), (& $rst 'sid2' '2026-10-20T02:30:00Z' 'oom')) }
    & $A 'a restart and a limit: the limit is newer' @{ cuts = @((& $rst 'sid2' '2026-10-20T00:30:00Z' 'oom'), (& $lim)) }
    & $A 'a restart, no uuid: the time names it' @{ cuts = @(& $rst 'sid2' '2026-10-20T02:30:00Z' 'oom' '') }
    & $A 'a restart, no uuid, no time' @{ cuts = @(& $rst 'sid2' $null 'oom' '') }
    & $A 'restart only: the limit''s chats are out' @{ cuts = @((& $lim), (& $rst)); restartOnly = $true }
    & $A 'restart only, no restarts' @{ cuts = @(& $lim); restartOnly = $true }

    # --- the cause ----------------------------------------------------------
    & $A 'cause: every restart oom' @{ cuts = @((& $rst 'sidA' '2026-10-20T02:30:00Z' 'oom' 'rA'), (& $rst 'sidB' '2026-10-20T02:20:00Z' 'oom' 'rB')) }
    & $A 'cause: oom and crash' @{ cuts = @((& $rst 'sidA' '2026-10-20T02:30:00Z' 'oom' 'rA'), (& $rst 'sidB' '2026-10-20T02:20:00Z' 'crash' 'rB')) }
    & $A 'cause: every restart a crash' @{ cuts = @((& $rst 'sidA' '2026-10-20T02:30:00Z' 'crash' 'rA'), (& $rst 'sidB' '2026-10-20T02:20:00Z' 'crash' 'rB')) }
    & $A 'cause: a restart with none' @{ cuts = @((& $rst 'sidA' '2026-10-20T02:30:00Z' 'oom' 'rA'), (& $rst 'sidB' '2026-10-20T02:20:00Z' '' 'rB')) }
    & $A 'cause: one it does not know' @{ cuts = @((& $rst 'sidA' '2026-10-20T02:30:00Z' 'crash' 'rA'), (& $rst 'sidB' '2026-10-20T02:20:00Z' 'reboot' 'rB')) }
    & $A 'cause: in capitals' @{ cuts = @((& $rst 'sidA' '2026-10-20T02:30:00Z' 'OOM' 'rA'), (& $rst 'sidB' '2026-10-20T02:20:00Z' 'Crash' 'rB')) }
    & $A 'cause: a limit chat among them says nothing' @{ cuts = @((& $lim), (& $rst 'sidA' '2026-10-20T02:30:00Z' 'crash' 'rA')) }
    & $A 'cause: none of the restarts in' @{ cuts = @((& $lim), (& $rst 'sidA' '2026-10-19T02:30:00Z' 'crash' 'rA')) }

    # --- the limit of the usage ---------------------------------------------
    & $A 'the usage at its limit: nothing' @{ limited = $true }
    & $A 'the usage at its limit: nothing, restarts too' @{ limited = $true; cuts = @((& $lim), (& $rst)) }

    # --- a job, a held chat, an answer --------------------------------------
    & $A 'a queued job for the chat' @{ jobs = @([ordered]@{ sessionId = 'sid1'; state = 'queued' }) }
    & $A 'a running job for the chat' @{ jobs = @([ordered]@{ sessionId = 'sid1'; state = 'running' }) }
    & $A 'a finished job for the chat' @{ jobs = @([ordered]@{ sessionId = 'sid1'; state = 'done' }) }
    & $A 'a waiting job for the chat' @{ jobs = @([ordered]@{ sessionId = 'sid1'; state = 'needs-input' }) }
    & $A 'a queued job for another chat' @{ jobs = @([ordered]@{ sessionId = 'sid9'; state = 'queued' }) }
    & $A 'a queued job with no session' @{ jobs = @([ordered]@{ sessionId = ''; state = 'queued' }) }
    & $A 'a queued job, the session id in capitals' @{ jobs = @([ordered]@{ sessionId = 'SID1'; state = 'queued' }) }
    & $A 'a queued job for a restart' @{ cuts = @(& $rst); jobs = @([ordered]@{ sessionId = 'sid2'; state = 'queued' }) }
    & $A 'the chat answered' @{ asked = @('sid1_u1') }
    & $A 'the chat answered, the key in capitals' @{ asked = @('SID1_U1') }
    & $A 'another chat answered' @{ asked = @('sid9_u9') }
    & $A 'a restart answered' @{ cuts = @(& $rst); asked = @('sid2_r2') }
    & $A 'the chat held in a terminal' @{ held = @('sid1') }
    & $A 'the chat held, the id in capitals' @{ held = @('SID1') }
    & $A 'a held chat among others' @{ cuts = @((& $lim 'sidA' '2026-10-20T01:30:00Z' '2026-10-20T02:00:00Z' 'uA' 'free'), (& $lim 'sidB' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'uB' 'held')); held = @('sidB') }
    & $A 'a held chat with a long title' @{ held = @('sid1'); cuts = @(& $lim 'sid1' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'u1' ('word ' * 30)) }
    & $A 'a held chat that is answered is not named' @{ held = @('sid1'); asked = @('sid1_u1') }
    & $A 'a held chat that is busy is not named' @{ held = @('sid1'); jobs = @([ordered]@{ sessionId = 'sid1'; state = 'running' }) }
    & $A 'a held restart' @{ cuts = @((& $rst), (& $lim)); held = @('sid2') }
    & $A 'a held chat with no title' @{ held = @('sid1'); cuts = @(& $lim 'sid1' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'u1' '') }
    & $A 'a title with runs of spaces and a long tail' @{ cuts = @(& $lim 'sid1' '2026-10-20T01:00:00Z' '2026-10-20T02:00:00Z' 'u1' ("a   b`t c " + ('x' * 80))) }

    # --- the zone ------------------------------------------------------------
    & $A 'across the fall-back change: the reset five minutes behind' @{ zone = $pac; now = '2026-11-01T09:30:00Z'; cuts = @(& $lim 'sid1' '2026-11-01T08:00:00Z' '2026-11-01T09:25:00Z') }
    & $A 'across the fall-back change: a second short' @{ zone = $pac; now = '2026-11-01T09:30:00Z'; cuts = @(& $lim 'sid1' '2026-11-01T08:00:00Z' '2026-11-01T09:25:01Z') }
    & $A 'across the fall-back change: twelve hours of wall time' @{ zone = $pac; now = '2026-11-01T14:00:00Z'; cuts = @(& $lim 'sid1' '2026-11-01T01:00:00Z' '2026-11-01T02:00:00Z') }
    & $A 'across the fall-back change: a restart on the wall' @{ zone = $pac; now = '2026-11-01T14:00:00Z'; cuts = @(& $rst 'sid2' '2026-11-01T02:30:00Z') }

    # --- the deadline ---------------------------------------------------------
    $k1 = [ordered]@{ keys = @('sid1_u1'); restart = 0 }
    & $D 'no ask of either' $null $null
    & $D 'only the shadow''s ask' $null $k1
    & $D 'only PowerShell''s ask' ([ordered]@{ keys = @('sid1_u1'); restart = 0; deadline = 5 }) $null
    & $D 'the same keys' ([ordered]@{ keys = @('sid1_u1'); restart = 0; deadline = 5 }) $k1
    & $D 'the same keys, a restart in each' ([ordered]@{ keys = @('sid2_r2', 'sid1_u1'); restart = 1; deadline = 5 }) ([ordered]@{ keys = @('sid2_r2', 'sid1_u1'); restart = 1 })
    & $D 'the keys in another order' ([ordered]@{ keys = @('a_1', 'b_2'); restart = 0; deadline = 5 }) ([ordered]@{ keys = @('b_2', 'a_1'); restart = 0 })
    & $D 'the keys in another case' ([ordered]@{ keys = @('SID1_U1'); restart = 0; deadline = 5 }) $k1
    & $D 'one more key' ([ordered]@{ keys = @('sid1_u1', 'b_2'); restart = 0; deadline = 5 }) $k1
    & $D 'one key less' ([ordered]@{ keys = @(); restart = 0; deadline = 5 }) $k1
    & $D 'another restart count' ([ordered]@{ keys = @('sid1_u1'); restart = 1; deadline = 5 }) $k1
} -Expect {
    param($In, $Name)
    if ([string]$In.kind -eq 'deadline') { return (Invoke-NvResetaskDeadline $In) }
    Use-NvTimeZone ([string]$In.zone.id) { return (Invoke-NvResetaskAsk $In) }
}
