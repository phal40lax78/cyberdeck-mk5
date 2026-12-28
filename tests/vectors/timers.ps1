# tests/vectors/timers.ps1: native/vectors/timers.json (native/SPEC.md 6.1).
# Which of the watcher loop's timers fire on which pass. The real
# Invoke-ChatqWatchLoop (src/watcher.ps1) runs, with every action it takes
# stubbed by a recorder: the answer is the list of recorders that fired, pass
# by pass, in the order the loop called them.
#
# The clock is scripted. Test-ChatqHeldWaiting is the loop's first call of a
# pass, so its stub marks the pass: it moves the clock to that pass's time
# (Set-NvClock) and opens a new list for the pass. Waits do not wait - the
# stub only records how long the loop asked for - and the marker writes
# data/stop on the last scripted pass, so the loop leaves through its own
# stop path. A pass more than the script throws rather than spin.
#
# Pinned here: auto scan at the start then every 5 minutes, stray sweep at
# the start then every 6 hours, a lane's limits re-read at most every 10
# minutes, an answer from the phone checked 20 s on, the board and the state
# written at most every 30 s while listening (and whenever a poll did
# something), the default 15 minute wait, the wait capped at the poll
# interval while listening, keep-awake only for a job or a soon alert due
# within 6 hours (not on the wait's end, which the 15 minutes cap) or a job
# waiting for its own -At however far off,
# and the two ways the loop ends (SPEC 2.10).
#
# The in-run tick (heartbeat every 60 s, the permission gate, the in-run
# poll, ask -Quick, the stop and cancel files) is the $onTick of
# Invoke-ChatqJobProcess. Its rows (input.kind 'inrun') run that function
# for real with Invoke-ChatqProcess stubbed to call the tick on a scripted
# clock, every action the tick takes recorded, as the loop's are above. The
# gate's own triggers are permit-gate.json's: here Update-ChatqPermitRequests
# only says whether a request is open.

function New-NvTimersCase {
    # one case: the scripted pass times in seconds from the start, the rest
    # of its input after them
    param([string]$Name, [int[]]$Passes, [System.Collections.IDictionary]$More)
    $in = [ordered]@{ start = '2026-10-15T09:00:00.0000000Z'; utcOffsetMinutes = 0; pollSeconds = 20; passes = $Passes }
    if ($More) { foreach ($k in $More.Keys) { $in[$k] = $More[$k] } }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvTimersJob {
    # a queued job as data/queue holds it, oldest first by its number
    param([int]$Seq, [string]$Provider = 'claude', [string]$Dir = '', [string]$NotBefore = '', [string]$DeferUntil = '')
    $j = [ordered]@{ id = "j$Seq"; seq = $Seq; state = 'queued'; kind = 'prompt'; title = "chat $Seq"; createdAt = "2026-10-15T08:0${Seq}:00.0000000Z"; provider = $Provider }
    if ($Dir) { $j['home'] = $Dir }
    if ($NotBefore) { $j['notBefore'] = $NotBefore }
    # a wait the user did not set: no -At, so the 6 hour rule decides
    if ($DeferUntil) { $j['deferUntil'] = $DeferUntil }
    return $j
}

function Get-NvTimersStamp {
    # a pass time: the start plus so many seconds, as a UTC round-trip stamp
    # for Set-NvClock. Kind is set by hand: in the zone UTC, pwsh 7's
    # ToUniversalTime keeps Kind Local and 'o' would end +00:00 there
    param([string]$Start, [int]$Seconds)
    $t = [datetime]::Parse($Start, [System.Globalization.CultureInfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::RoundtripKind)
    return [datetime]::SpecifyKind($t.ToUniversalTime(), [System.DateTimeKind]::Utc).AddSeconds($Seconds).ToString('o')
}

function Get-NvTimersWhen {
    # the same instant as local time, for a stub that hands the loop a time
    param([string]$Start, [int]$Seconds)
    return [datetime]::Parse((Get-NvTimersStamp $Start $Seconds), [System.Globalization.CultureInfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function Get-NvTimersInts {
    # a case's list of pass numbers, empty when it has none
    param($In, [string]$Field)
    if (-not $In.PSObject.Properties[$Field]) { return @() }
    return @(foreach ($v in @($In.$Field)) { [int]$v })
}

function Get-NvTimersList {
    # a case's list, empty when it has none
    param($In, [string]$Field)
    if (-not $In.PSObject.Properties[$Field]) { return @() }
    return @($In.$Field)
}

function Invoke-NvTimersInRun {
    # input: start, ticks (seconds from the start), permit (the plan has a
    # permit run), askingTicks (ticks, counted from 1, at which the permit
    # function says a request is open), hotTicks (the ticks at which the
    # reply poll seconds say hot, 10, else 30), asks (an answer to a question
    # is waiting: the ask-landed check is made every tick), stopTick and
    # cancelTick (the tick from which data/stop or the cancel file is there),
    # and, where a case has them, lineTicks and heartbeatTicks (the ticks just
    # before which the CLI said a line of progress, or tool_progress).
    # Answer: the tick's recorders in order, and whether it ended the run.
    param($In, [string]$Case)
    $null = Enter-NvData $Case
    $tmSentWas = $script:ChatqAskSent
    try {
        Use-NvTimeZone 'UTC' {
            Use-NvClock ([string]$In.start) {
                $tm = @{
                    Tick = 0
                    Zero = (Get-Date)
                    Stamps = @(foreach ($s in @($In.ticks)) { Get-NvTimersStamp ([string]$In.start) ([int]$s) })
                    Asking = (Get-NvTimersInts $In 'askingTicks')
                    Hot = (Get-NvTimersInts $In 'hotTicks')
                    Cur = (New-Object System.Collections.Generic.List[string])
                    Recs = (New-Object System.Collections.Generic.List[object])
                }
                function Save-ChatqWatchState { param($W) $tm.Cur.Add('state') }
                function Update-ChatqPermitRequests { param($Job, $Run) $tm.Cur.Add('permit'); return ($tm.Asking -contains $tm.Tick) }
                function Get-ChatqReplyPollSeconds { param([switch]$InRun) if ($tm.Hot -contains $tm.Tick) { return 10 } return 30 }
                function Invoke-ChatqReplyPoll {
                    param([switch]$Force, [int]$TimeoutSec = 8, [int]$MinSeconds = 15, [int]$MaxMessages = 10, [switch]$Quick)
                    $tm.Cur.Add("poll $MinSeconds")
                    return 0
                }
                function Test-ChatqAskLanded { param([switch]$Quick) $tm.Cur.Add('ask') }
                function Send-ChatqRunQuiet { param($Plan) $tm.Cur.Add('quiet') }
                function Invoke-ChatqProcess {
                    param($Exe, $ArgList, $WorkDir, $StdIn, $LogPath, $SetEnv, $TimeoutSec, $OnTick, $OnLine)
                    foreach ($stamp in $tm.Stamps) {
                        $tm.Tick++
                        Set-NvClock $stamp
                        $tm.Cur = New-Object System.Collections.Generic.List[string]
                        if ($null -ne $In.stopTick -and $tm.Tick -ge [int]$In.stopTick) { Set-Content -LiteralPath $script:ChatqStopPath -Value 'stop' -Encoding ASCII }
                        if ($null -ne $In.cancelTick -and $tm.Tick -ge [int]$In.cancelTick) { Set-Content -LiteralPath $plan.Cancel -Value 'cancel' -Encoding ASCII }
                        if ((Get-NvTimersInts $In 'lineTicks') -contains $tm.Tick) { & $OnLine '{"type":"user"}' }
                        if ((Get-NvTimersInts $In 'heartbeatTicks') -contains $tm.Tick) { & $OnLine '{"type":"tool_progress","heartbeat":true}' }
                        $end = [bool](& $OnTick)
                        $tm.Recs.Add([ordered]@{ at = [int][Math]::Round(((Get-Date) - $tm.Zero).TotalSeconds); fired = @($tm.Cur.ToArray()); end = $end })
                        if ($end) { break }
                    }
                    return [pscustomobject]@{ ExitCode = 0 }
                }
                $script:ChatqAskSent = @{}
                if ($In.asks) { $script:ChatqAskSent['r1'] = @{ Rid = 'r1'; At = (Get-Date); ToolUseId = 'tu1'; Answers = @{}; Transcript = 'chat.jsonl'; SessionId = 's1'; Title = $null } }
                $plan = [pscustomobject]@{
                    Launch = [pscustomobject]@{ Out = $null; Exe = 'claude.exe'; Args = @(); StdIn = ''; LogPath = (Join-Path $script:ChatqData 'run.jsonl'); SetEnv = @{}; OwnSet = $null; Provider = 'claude' }
                    Job = [pscustomobject]@{ id = 'j1'; seq = 1; cwd = '' }
                    Permit = $(if ($In.permit) { [pscustomobject]@{ St = $null } } else { $null })
                    Cancel = (Join-Path $script:ChatqData 'cancel-j1')
                }
                $null = New-Item -ItemType Directory -Path $script:ChatqData -Force
                $null = Invoke-ChatqJobProcess ([pscustomobject]@{}) $plan
                $script:nvTimersInRun = [ordered]@{ ticks = @($tm.Recs.ToArray()) }
            }
        }
    }
    finally { $script:ChatqAskSent = $tmSentWas }
    return $script:nvTimersInRun
}

function New-NvTimersInRun {
    param([string]$Name, [int[]]$Ticks, [System.Collections.IDictionary]$More)
    $in = [ordered]@{ kind = 'inrun'; start = '2026-10-15T09:00:00.0000000Z'; utcOffsetMinutes = 0; ticks = $Ticks; permit = $false; askingTicks = @(); hotTicks = @(); asks = $false; stopTick = $null; cancelTick = $null }
    if ($More) { foreach ($k in $More.Keys) { $in[$k] = $More[$k] } }
    return [ordered]@{ name = "in-run: $Name"; input = $in }
}

Register-NvVector -Name 'timers' -About 'Invoke-ChatqWatchLoop (src/watcher.ps1) on a scripted clock: which of its timers fire on which pass. Every action the loop takes is stubbed by a recorder, so each pass answers with the recorders that fired in order - auto scan (5 min), stray sweep (6 h), a lane''s block rescan (10 min per lane), the ask-landed check (20 s), the board and state writes (at most every 30 s while listening), keep-awake, the run, and how long each wait asked for. The pass marker is the Test-ChatqHeldWaiting stub, which moves the clock and writes data/stop on the last scripted pass. A case with input.kind inrun is the run''s tick instead (the $onTick of Invoke-ChatqJobProcess, called on a scripted clock by a stub of Invoke-ChatqProcess): input {ticks (seconds from start), permit, askingTicks, hotTicks (counted from 1), asks, stopTick, cancelTick, lineTicks and heartbeatTicks where it has them (the ticks just before which the CLI said a line of progress, or tool_progress)} -> {ticks: [{at, fired, end}]}, the recorders state, permit, poll <min seconds>, ask and quiet (45 min with no progress) in the order the tick calls them, and whether it ended the run.' -Cases {
    $later = '2026-10-15T21:00:00.0000000Z'
    $hold = @(New-NvTimersJob 1 'claude' '' $later)

    New-NvTimersCase 'pass 1 runs the auto scan and the stray sweep' @(0, 120) ([ordered]@{ jobs = $hold })
    New-NvTimersCase 'the auto scan every 5 minutes' @(0, 240, 300, 301, 600) ([ordered]@{ jobs = $hold })
    New-NvTimersCase 'the stray sweep every 6 hours' @(0, 21599, 21600, 43200) ([ordered]@{ jobs = @(New-NvTimersJob 1 'claude' '' '2026-10-16T21:00:00.0000000Z') })
    New-NvTimersCase 'a sweep that took something says so' @(0) ([ordered]@{ jobs = $hold; strayFiles = @('one.png', 'two.png') })
    New-NvTimersCase 'a lane is re-read at most every 10 minutes' @(0, 300, 600, 900) ([ordered]@{
            jobs = @((New-NvTimersJob 1 'claude' '' $later), (New-NvTimersJob 2 'claude' 'work' $later), (New-NvTimersJob 3 'claude' '' $later))
        })
    New-NvTimersCase 'a codex lane is read on its own' @(0, 660) ([ordered]@{
            jobs = @((New-NvTimersJob 1 'codex' '' $later), (New-NvTimersJob 2 'claude' '' $later))
        })
    New-NvTimersCase 'the wait ends at the nearest due time' @(0) ([ordered]@{ jobs = @(New-NvTimersJob 1 'claude' '' '2026-10-15T09:05:00.0000000Z') })
    New-NvTimersCase 'a soon alert shortens the wait' @(0) ([ordered]@{ jobs = @(New-NvTimersJob 1 'claude' '' '2026-10-15T09:05:00.0000000Z'); soonSeconds = 200 })
    # keep-awake on the due time, not the wait's 15 minute end: within 6
    # hours, or a job waiting for its own -At however far off
    $far = New-NvTimersJob 1 'claude' '' '' $later
    New-NvTimersCase 'a wait 6 hours out holds the machine awake' @(0) ([ordered]@{ jobs = @(New-NvTimersJob 1 'claude' '' '' '2026-10-15T15:00:00.0000000Z') })
    New-NvTimersCase 'a wait 7 hours out lets it sleep' @(0) ([ordered]@{ jobs = @(New-NvTimersJob 1 'claude' '' '' '2026-10-15T16:00:00.0000000Z') })
    New-NvTimersCase 'an -At 7 hours out holds it awake' @(0) ([ordered]@{ jobs = @(New-NvTimersJob 1 'claude' '' '2026-10-15T16:00:00.0000000Z') })
    New-NvTimersCase 'an -At a later wait passes lets it sleep' @(0) ([ordered]@{ jobs = @(New-NvTimersJob 1 'claude' '' '2026-10-15T10:00:00.0000000Z' '2026-10-15T16:00:00.0000000Z') })
    New-NvTimersCase 'a soon alert within 6 hours holds it awake' @(0) ([ordered]@{ jobs = @($far); soonSeconds = 18000 })
    New-NvTimersCase 'the soonest of two jobs decides' @(0) ([ordered]@{
            # the soonest first: a loop keeping the last job's time says off
            jobs = @((New-NvTimersJob 1 'codex' '' '' '2026-10-15T14:00:00.0000000Z'), (New-NvTimersJob 2 'claude' '' '' $later))
        })
    New-NvTimersCase 'the board at most every 30 s while listening' @(0, 20, 40, 75) ([ordered]@{ jobs = $hold; openPasses = @(1, 2, 3, 4) })
    New-NvTimersCase 'a poll that did something writes the board' @(0, 10, 20) ([ordered]@{ jobs = $hold; openPasses = @(1, 2, 3); polledPasses = @(2) })
    New-NvTimersCase 'a due time sooner than the poll interval' @(0) ([ordered]@{ jobs = @(New-NvTimersJob 1 'claude' '' '2026-10-15T09:00:10.0000000Z'); openPasses = @(1) })
    New-NvTimersCase 'nothing queued, only listening' @(0, 20, 40) ([ordered]@{ openPasses = @(1, 2, 3); polledPasses = @(2) })
    New-NvTimersCase 'the queue empties and the watcher stops' @(0) ([ordered]@{})
    New-NvTimersCase 'the held summary goes out every pass' @(0, 10) ([ordered]@{ jobs = $hold; held = $true })
    New-NvTimersCase 'an answer from the phone lands 20 s on' @(0, 10, 25, 30) ([ordered]@{
            jobs = $hold; asks = @([ordered]@{ rid = 'r1'; ageSeconds = 0; title = 'a chat' }, [ordered]@{ rid = 'r2'; ageSeconds = 15 })
        })
    New-NvTimersCase 'a job picked runs, and that pass does not wait' @(0, 5) ([ordered]@{
            jobs = @((New-NvTimersJob 1 'claude'), (New-NvTimersJob 2 'codex' '' $later))
        })
    New-NvTimersCase 'the window closing is logged once' @(0, 10, 20) ([ordered]@{ jobs = $hold; openPasses = @(1) })
    # --- the run's tick (kind inrun) ------------------------------------------
    New-NvTimersInRun 'a quiet run: the heartbeat every 60 s, a poll every 30 s' @(5, 10, 25, 30, 35, 55, 60, 65, 90, 95, 120, 125)
    New-NvTimersInRun 'a plan with a permit asks its function every tick' @(5, 30, 35, 60, 65) ([ordered]@{ permit = $true })
    New-NvTimersInRun 'a request open polls every 5 s' @(5, 10, 15, 20, 25, 30, 35, 40, 45) ([ordered]@{ permit = $true; askingTicks = @(2, 3, 4, 5, 6, 7) })
    New-NvTimersInRun 'a request that closes goes back to the poll it was on' @(5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 60, 70) ([ordered]@{ permit = $true; askingTicks = @(2, 3, 4) })
    New-NvTimersInRun 'the phone asked for the board: every 10 s' @(5, 10, 30, 35, 40, 45, 50, 55, 60, 65, 70) ([ordered]@{ hotTicks = @(3, 4, 5, 6, 7, 8, 9) })
    New-NvTimersInRun 'a tick that comes late' @(5, 50, 52, 61, 62, 100, 130, 131) ([ordered]@{ permit = $true })
    New-NvTimersInRun 'an answer waiting is looked at every tick' @(5, 10, 15, 20) ([ordered]@{ asks = $true })
    New-NvTimersInRun 'data/stop ends the run at its tick' @(5, 10, 15, 20, 25) ([ordered]@{ permit = $true; stopTick = 3 })
    New-NvTimersInRun 'the cancel file ends the run at its tick' @(5, 10, 15, 20, 25) ([ordered]@{ cancelTick = 2 })
    New-NvTimersInRun 'the heartbeat is the first tick 60 s on' @(59, 60, 61, 119, 120) ([ordered]@{})
    New-NvTimersInRun 'no progress for 45 min is said once, and the run goes on' @(2699, 2700, 2705, 5400, 90000)
    New-NvTimersInRun 'a line of progress starts the 45 min again' @(2695, 2700, 5390, 5395, 5400, 5405, 8105) ([ordered]@{ lineTicks = @(1, 6) })
    New-NvTimersInRun 'the lines that say a tool still runs are no progress' @(30, 1500, 2700, 2730) ([ordered]@{ heartbeatTicks = @(1, 2, 3, 4) })
    New-NvTimersInRun 'a request open is no quiet run' @(5, 2700, 2705, 5400, 5405) ([ordered]@{ permit = $true; askingTicks = @(2, 3) })
    New-NvTimersInRun 'a run that ends at its tick is not said to go on' @(2700) ([ordered]@{ cancelTick = 1 })
} -Expect {
    param($In, $Name)
    if ([string]$In.kind -eq 'inrun') { return (Invoke-NvTimersInRun $In $Name) }
    $null = Enter-NvData $Name
    $tmSentWas = $script:ChatqAskSent
    $tmForeWas = $script:ChatqForeground
    $tmAlertWas = $script:ChatqAlertJob
    try {
        Use-NvCulture 'en-US' {
            Use-NvTimeZone 'UTC' {
                Use-NvClock ([string]$In.start) {
                    $tmOff = [System.TimeZoneInfo]::Local.GetUtcOffset((Get-Date)).TotalMinutes
                    if ($tmOff -ne [int]$In.utcOffsetMinutes) { throw "the zone is $tmOff minutes from UTC, not $($In.utcOffsetMinutes)" }
                    $tm = @{
                        Pass        = 0
                        Zero        = (Get-Date)
                        Stamps      = @(foreach ($s in @($In.passes)) { Get-NvTimersStamp ([string]$In.start) ([int]$s) })
                        Held        = [bool]$In.held
                        Open        = (Get-NvTimersInts $In 'openPasses')
                        Polled      = (Get-NvTimersInts $In 'polledPasses')
                        PollSeconds = [int]$In.pollSeconds
                        Stray       = (Get-NvTimersList $In 'strayFiles')
                        SoonAt      = $(if ($In.PSObject.Properties['soonSeconds']) { Get-NvTimersWhen ([string]$In.start) ([int]$In.soonSeconds) } else { $null })
                        Recs        = (New-Object System.Collections.Generic.List[object])
                        Before      = (New-Object System.Collections.Generic.List[string])
                        After       = (New-Object System.Collections.Generic.List[string])
                    }
                    $tm.Cur = $tm.Before

                    # the pass marker: the loop calls this once a pass, before
                    # anything else of its own
                    function Test-ChatqHeldWaiting {
                        $tm.Pass++
                        if ($tm.Pass -gt $tm.Stamps.Count) { throw "the loop went round $($tm.Pass) times, $($tm.Stamps.Count) scripted" }
                        Set-NvClock ([string]$tm.Stamps[$tm.Pass - 1])
                        $tm.Cur = New-Object System.Collections.Generic.List[string]
                        $tm.Recs.Add([ordered]@{ at = [int][Math]::Round(((Get-Date) - $tm.Zero).TotalSeconds); fired = $tm.Cur })
                        # the last scripted pass is the last one: the loop sees
                        # data/stop at the top of the next
                        if ($tm.Pass -eq $tm.Stamps.Count) { Set-Content -LiteralPath $script:ChatqStopPath -Value 'stop' -Encoding ASCII }
                        return $tm.Held
                    }
                    # the loop's start, before the first pass
                    function Restore-ChatqWatchState { param($W) return $false }
                    function Repair-ChatqInterrupted { $tm.Cur.Add('repair') }
                    # the question hook's install at the start: no timer, and
                    # chatqd's runs inside its own repair - nothing to record
                    function Sync-ChatqAskHook { return $null }
                    # what each pass may do
                    function Send-ChatqHeldSummary { $tm.Cur.Add('held summary'); return $true }
                    function Test-ChatqReplyOpen { param($Cfg) return ($tm.Open -contains $tm.Pass) }
                    function Get-ChatqReplyPollSeconds { param([switch]$InRun) return $tm.PollSeconds }
                    function Invoke-ChatqReplyPoll {
                        param([switch]$Force, [int]$TimeoutSec = 8, [int]$MinSeconds = 15, [int]$MaxMessages = 10, [switch]$Quick)
                        $tm.Cur.Add("poll $MinSeconds")
                        if ($tm.Polled -contains $tm.Pass) { return 1 }
                        return 0
                    }
                    # the ask-landed check runs for real; what it reads of the
                    # transcript does not
                    function Get-ChatqAskResult { param([string]$Path, [string]$ToolUseId) return [pscustomobject]@{ Found = $true; Answers = $null } }
                    function Write-ChatqReplyLog { param([string]$Text) $tm.Cur.Add("reply log: $Text") }
                    function Invoke-ChatqWatchAutoScan { param($W) $tm.Cur.Add('auto'); return 0 }
                    function Clear-ChatqStrayFiles { $tm.Cur.Add('stray'); return @($tm.Stray) }
                    function Get-ChatqClaudeBlock { param($Where) $tm.Cur.Add("block claude$(if ($Where) { "|$Where" })"); return $null }
                    function Get-ChatqCodexBlock { param($Where) $tm.Cur.Add("block codex$(if ($Where) { "|$Where" })"); return $null }
                    function Set-ChatqKeepAwake { param([bool]$On) $tm.Cur.Add("awake $(if ($On) { 'on' } else { 'off' })") }
                    function Save-ChatqWatchState { param($W) $tm.Cur.Add('state') }
                    function Write-ChatqBoard { $tm.Cur.Add('board') }
                    function Send-ChatqUsageSoon { param($W, $Queued) $tm.Cur.Add('soon'); return $tm.SoonAt }
                    function Confirm-ChatqAllowed { param($W, $Job) return $true }
                    function Invoke-ChatqJob {
                        param($W, $Job)
                        $tm.Cur.Add("run #$($Job.seq)")
                        $null = Set-ChatqProp $Job 'state' 'done'
                        $null = Save-ChatqJob $Job -Existing
                    }
                    function Wait-ChatqUntil { param([datetime]$When) $tm.Cur.Add("wait $([int][Math]::Round(($When - (Get-Date)).TotalSeconds))") }
                    function Start-ChatqWatcherProcess { $tm.Cur.Add('respawn'); return $true }
                    function Write-ChatqWatchLog {
                        param([string]$Text)
                        # this watcher's own pid and version are not a vector's
                        if ($Text -match '^watcher \d+ (started|stopped)') { return }
                        # the stop is the way out: what follows it is the exit
                        if ($Text -eq 'stop requested') { $tm.Cur = $tm.After }
                        $tm.Cur.Add("log: $Text")
                        if ($Text -eq 'queue empty') { $tm.Cur = $tm.After }
                    }

                    $script:ChatqAskSent = @{}
                    foreach ($a in @(Get-NvTimersList $In 'asks')) {
                        $tmRid = [string]$a.rid
                        $script:ChatqAskSent[$tmRid] = @{
                            Rid = $tmRid; At = (Get-Date).AddSeconds(-[int]$a.ageSeconds); ToolUseId = 'tu1'
                            Answers = @{}; Transcript = 'chat.jsonl'; SessionId = 's1'
                            Title = $(if ($a.PSObject.Properties['title']) { [string]$a.title } else { $null })
                        }
                    }
                    $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
                    foreach ($tmJob in @(Get-NvTimersList $In 'jobs')) {
                        [System.IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir "$($tmJob.id).json"), (ConvertTo-NvJson $tmJob), (New-Object System.Text.UTF8Encoding $false))
                    }
                    Invoke-ChatqWatchLoop
                    return [ordered]@{
                        before = @($tm.Before.ToArray())
                        passes = @(foreach ($r in $tm.Recs) { [ordered]@{ at = $r.at; fired = @($r.fired.ToArray()) } })
                        after  = @($tm.After.ToArray())
                    }
                }
            }
        }
    }
    finally {
        $script:ChatqAskSent = $tmSentWas
        $script:ChatqForeground = $tmForeWas
        $script:ChatqAlertJob = $tmAlertWas
    }
}
