# tests/vectors/overlay-livealerts.ps1: native/vectors/overlay-livealerts.json,
# the live alerts' candidates: Update-ChatqLiveAlerts (src/phone.ps1) over
# scripted passes, in a data/ of the case's own (Enter-NvData), as
# native/overlay/collect/src/alerts.rs ports it up to the alert it hands
# on. Read by native/overlay/collect/tests/livealerts.rs.
#
# input.config is data/config.json, written before the first pass, a
# pass's config writing it again; state the current job in state.json.
# A pass at atSec gives the live entries, idle the seconds since input
# (through $script:ChatqIdleSeam), auto each chat's auto-continue state and
# job id, jobs the pass's jobs, background what each chat still has out
# (count, shells, and sinceSec, the oldest start, as atSec counts).
# input.replies is each chat's last reply, written as its transcript, as
# your own record where it is Claude's note of a stop.
# Send-ChatqLiveAlert and Write-ChatOverlayLog
# are this generator's: each pass's answer is the alerts handed on (event,
# session id, job id), by session id, and the lines logged in ordinal
# order (-Always ones too: the Rust port logs them all, and the at-the-PC
# line and the background one are), a cast's message cut to its first sentence (the rest is
# .NET's own words). No other transcript is found (ClaudeHome is an empty folder), so
# the stopped-by-hand and side-chat checks, the Rust host's act lane, pass.

$script:OverlayLiveAlertsBase = '2026-03-01T00:00:00Z'

function Invoke-NvOverlayLiveAlerts($In, [string]$Name) {
    $data = Enter-NvData $Name
    $base = [DateTimeOffset]::Parse($script:OverlayLiveAlertsBase, $script:NvInv)
    $wasI = $script:ChatqIdleSeam
    $script:OverlayLiveAlertsSent = [System.Collections.Generic.List[object]]::new()
    $script:OverlayLiveAlertsLog = [System.Collections.Generic.List[string]]::new()
    # what the pass hands on, answered here: found before the tool's in this scope
    function Send-ChatqLiveAlert { param($Alert) $script:OverlayLiveAlertsSent.Add($Alert); return $true }
    function Write-ChatOverlayLog {
        param([string]$Message, [switch]$Always)
        # an -Always line is the alert step's own (Send-ChatqLiveAlertFor,
        # PowerShell's in the Rust host too), except the at-the-PC skip and
        # the wait on background work
        if (-not $Always -or $Message -match '^phone: no .+ alert for .+ yet - (you are at the PC|its background work still runs)$') {
            $script:OverlayLiveAlertsLog.Add(($Message -replace '^(phone: Cannot convert value .*? to type "[^"]+"\.) .*$', '$1'))
        }
    }
    try {
        # its write time the pass's, a second before the first: two writes in
        # one tick of the file system's clock would leave it as it was
        $put = {
            param($c, $sec)
            [IO.File]::WriteAllText($script:ChatqConfigPath, ($c | ConvertTo-Json -Depth 5), $script:NvUtf8)
            [IO.File]::SetLastWriteTimeUtc($script:ChatqConfigPath, $base.AddSeconds($sec).UtcDateTime)
        }
        & $put $In.config -1
        if ($In.state -is [string]) { [IO.File]::WriteAllText($script:ChatqStatePath, ([ordered]@{ current = [string]$In.state } | ConvertTo-Json), $script:NvUtf8) }
        elseif ($In.state) {
            # a file with a set of runs: [ordered]@{ current = ...; runs = @(...) } as written
            $sf = [ordered]@{ current = $In.state.current; runs = @($In.state.runs | Where-Object { $null -ne $_ }) }
            [IO.File]::WriteAllText($script:ChatqStatePath, ($sf | ConvertTo-Json), $script:NvUtf8)
        }
        $claude = Join-Path $data 'claude'
        $null = New-Item -ItemType Directory -Path $claude -Force
        $ctx = @{ ClaudeHome = $claude; Text = @{}; Jobs = @(); AutoStates = @{} }
        if (Get-NvHas $In 'replies') {
            foreach ($pr in @($In.replies.PSObject.Properties)) {
                $tp = Join-Path $data "$($pr.Name).jsonl"
                $by = if ([string]$pr.Value -like '`[Request interrupted*') { 'user' } else { 'assistant' }
                [IO.File]::WriteAllText($tp, (([ordered]@{ type = $by; uuid = 'u1'; timestamp = $script:OverlayLiveAlertsBase; message = [ordered]@{ role = $by; stop_reason = 'end_turn'; content = @([ordered]@{ type = 'text'; text = [string]$pr.Value }) } } | ConvertTo-Json -Depth 6 -Compress) + "`n"), $script:NvUtf8)
                $ctx.Text[$pr.Name] = @{ Path = $tp }
            }
        }
        $out = [System.Collections.Generic.List[object]]::new()
        foreach ($p in @($In.passes)) {
            if (Get-NvHas $p 'config') { & $put $p.config ([double]$p.atSec) }
            $script:ChatqIdleSeam = [double]$p.idle
            $ctx.Jobs = @(foreach ($j in @($p.jobs)) { if ($j) { @{ Job = [pscustomobject]@{ id = [string]$j.id; state = [string]$j.state; sessionId = [string]$j.sessionId }; First = '' } } })
            $ctx.AutoStates = @{}
            if ($p.auto) {
                foreach ($pr in @($p.auto.PSObject.Properties)) {
                    $job = if ($pr.Value.jobId) { [pscustomobject]@{ id = [string]$pr.Value.jobId } } else { $null }
                    $ctx.AutoStates[$pr.Name] = @{ State = [string]$pr.Value.state; Job = $job; JobId = $pr.Value.jobId }
                }
            }
            $live = @(foreach ($e in @($p.live)) {
                    if ($e) { [pscustomobject]@{ SessionId = [string]$e.sessionId; Status = [string]$e.status; Cwd = 'D:\w'; Kind = [string]$e.kind; Entrypoint = [string]$e.entrypoint; Name = '' } }
                })
            $script:OverlayLiveAlertsSent.Clear()
            $script:OverlayLiveAlertsLog.Clear()
            $bg = @{}
            if (Get-NvHas $p 'background') {
                foreach ($pr in @($p.background.PSObject.Properties)) {
                    $bg[$pr.Name] = [pscustomobject]@{ Count = [int]$pr.Value.count; Shells = [int]$pr.Value.shells; Since = $(if ($null -ne $pr.Value.sinceSec) { $base.AddSeconds([double]$pr.Value.sinceSec).ToUnixTimeMilliseconds() } else { $null }) }
                }
            }
            Update-ChatqLiveAlerts $ctx $live $base.AddSeconds([double]$p.atSec).LocalDateTime -Background $bg
            $sent = @($script:OverlayLiveAlertsSent | Sort-Object { [string]$_.sessionId } -Culture '' | ForEach-Object {
                    [ordered]@{ event = [string]$_.event; sessionId = [string]$_.sessionId; jobId = $(if ($_.Contains('jobId')) { [string]$_.jobId } else { $null }) }
                })
            # the lines in ordinal order: the chats' is a hashtable's
            $logs = [string[]]@($script:OverlayLiveAlertsLog)
            [Array]::Sort($logs, [StringComparer]::Ordinal)
            $out.Add([ordered]@{ alerts = $sent; logs = @($logs) })
        }
        return , $out.ToArray()
    }
    finally {
        $script:ChatqIdleSeam = $wasI
    }
}

Register-NvVector -Name 'overlay-livealerts' -About "Update-ChatqLiveAlerts (src/phone.ps1) over scripted passes: each pass's alerts handed on and what it logged; times are seconds after $($script:OverlayLiveAlertsBase), in Korea Standard Time" -Cases {
    $E = { param($sid, $st, $kind = 'interactive', $ep = 'claude-vscode') [ordered]@{ sessionId = $sid; status = $st; kind = $kind; entrypoint = $ep } }
    # the extra keys sorted: a hashtable's order is each edition's own
    $P = { param($at, $live, $idle = 1000, $more = @{}) $o = [ordered]@{ atSec = $at; idle = $idle; live = @($live) }; foreach ($k in @($more.Keys | Sort-Object)) { $o[$k] = $more[$k] }; $o }
    $ntfy = [ordered]@{ ntfy = 'topic' }

    [ordered]@{ name = 'the first pass only notes; waiting 20 s is needs input, busy to idle held 5 s done; each once'; input = [ordered]@{ config = $ntfy; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'idle'), (& $E 'w' 'waiting'))),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'waiting'), (& $E 'w' 'waiting'))),
                (& $P 5 @((& $E 'a' 'idle'), (& $E 'b' 'waiting'), (& $E 'w' 'waiting'))),
                (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'waiting'), (& $E 'w' 'waiting'))),
                (& $P 20 @((& $E 'a' 'idle'), (& $E 'b' 'waiting'), (& $E 'w' 'waiting'))),
                (& $P 21 @((& $E 'a' 'idle'), (& $E 'b' 'waiting'), (& $E 'w' 'waiting'))),
                (& $P 60 @((& $E 'a' 'idle'), (& $E 'b' 'waiting'), (& $E 'w' 'waiting')))) }
    }
    [ordered]@{ name = 'at the PC nothing goes and nothing settles; away later sends it while news; a done past quietMinutes plus 30 s settled'; input = [ordered]@{ config = [ordered]@{ ntfy = 'topic'; quietMinutes = 1 }; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'c' 'busy')) 0),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'c' 'busy')) 0),
                (& $P 10 @((& $E 'a' 'idle'), (& $E 'c' 'busy')) 59.9),
                (& $P 50 @((& $E 'a' 'idle'), (& $E 'c' 'busy')) 60),
                (& $P 60 @((& $E 'a' 'idle'), (& $E 'c' 'idle')) 0),
                (& $P 150 @((& $E 'a' 'idle'), (& $E 'c' 'idle')) 0),
                (& $P 151 @((& $E 'a' 'idle'), (& $E 'c' 'idle')) 0),
                (& $P 152 @((& $E 'a' 'idle'), (& $E 'c' 'idle')) 1000)) }
    }
    [ordered]@{ name = 'a done held back by the 3 minutes is sent as they end, though quietMinutes is shorter; one with no 3 minutes left to wait is news for quietMinutes alone'; input = [ordered]@{ config = [ordered]@{ ntfy = 'topic'; quietMinutes = 1; phoneWhilePresent = $true }; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'busy')) 0),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 7 @((& $E 'a' 'busy'), (& $E 'b' 'busy')) 0),
                (& $P 67 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 72 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 160 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 185 @((& $E 'a' 'idle'), (& $E 'b' 'busy')) 0),
                (& $P 186 @((& $E 'a' 'idle'), (& $E 'b' 'busy')) 0),
                (& $P 190 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 281 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0)) }
    }
    [ordered]@{ name = 'a done held back by the 3 minutes and first looked at 30 s after they end is settled'; input = [ordered]@{ config = [ordered]@{ ntfy = 'topic'; quietMinutes = 1; phoneWhilePresent = $true }; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'idle')) 0),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 7 @((& $E 'a' 'busy'), (& $E 'b' 'idle')) 0),
                (& $P 67 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 72 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 217 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0),
                (& $P 218 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 0)) }
    }
    [ordered]@{ name = 'phoneEvents lets done alone through, the rest settled; 3 minutes between two of one event; phoneWhilePresent is away'; input = [ordered]@{ config = [ordered]@{ ntfy = 'topic'; phoneEvents = @('DONE'); phoneWhilePresent = $true }; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'idle')) 0),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'waiting')) 0),
                (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'waiting')) 0),
                (& $P 7 @((& $E 'a' 'busy'), (& $E 'b' 'waiting')) 0),
                (& $P 8 @((& $E 'a' 'idle'), (& $E 'b' 'waiting')) 0),
                (& $P 13 @((& $E 'a' 'idle'), (& $E 'b' 'waiting')) 0),
                (& $P 185 @((& $E 'a' 'idle'), (& $E 'b' 'waiting')) 0),
                (& $P 186 @((& $E 'a' 'idle'), (& $E 'b' 'waiting')) 0)) }
    }
    [ordered]@{ name = 'limited where auto-continue is armed or due with a job; with none, or another state, done'; input = [ordered]@{ config = $ntfy; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'busy'), (& $E 'c' 'busy'), (& $E 'd' 'busy'))),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle'), (& $E 'd' 'idle'))),
                (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle'), (& $E 'd' 'idle')) 1000 @{
                        auto = [ordered]@{ a = [ordered]@{ state = 'armed'; jobId = 'j1' }; b = [ordered]@{ state = 'DUE'; jobId = 'j2' }; c = [ordered]@{ state = 'due'; jobId = '' }; d = [ordered]@{ state = 'ask'; jobId = 'j4' } }
                    })) }
    }
    [ordered]@{ name = 'a chat the watcher runs a job in, or state.json''s current job is in: settled, logged'; input = [ordered]@{ config = $ntfy; state = 'J2'; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'busy'), (& $E 'c' 'busy'))),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle'))),
                (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle')) 1000 @{
                        jobs = @([ordered]@{ id = 'J1'; state = 'running'; sessionId = 'a' }, [ordered]@{ id = 'j2'; state = 'queued'; sessionId = 'b' }, [ordered]@{ id = 'J3'; state = 'queued'; sessionId = 'c' })
                    }),
                (& $P 7 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle')))) }
    }
    # state.json's runs: every job in it, else current where it has none
    $runsPasses = {
        @((& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'busy'), (& $E 'c' 'busy'), (& $E 'd' 'busy'))),
            (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle'), (& $E 'd' 'idle'))),
            (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle'), (& $E 'd' 'idle')) 1000 @{
                    jobs = @([ordered]@{ id = 'J1'; state = 'queued'; sessionId = 'a' }, [ordered]@{ id = 'j2'; state = 'queued'; sessionId = 'b' }, [ordered]@{ id = 'J3'; state = 'queued'; sessionId = 'c' }, [ordered]@{ id = 'J4'; state = 'done'; sessionId = 'd' })
                }))
    }
    [ordered]@{ name = 'state.json''s runs: the chat of each job in the set settled, current or not; a job of the set the queue lacks, nothing'; input = [ordered]@{ config = $ntfy; state = [ordered]@{ current = 'J3'; runs = @('J2', 'J3', 'J9') }; passes = (& $runsPasses) } }
    [ordered]@{ name = 'state.json''s runs: a current that is in no run of the set counts for nothing'; input = [ordered]@{ config = $ntfy; state = [ordered]@{ current = 'J1'; runs = @('J2') }; passes = (& $runsPasses) } }
    [ordered]@{ name = 'state.json with no runs in it: current, as a watcher before the set wrote it'; input = [ordered]@{ config = $ntfy; state = [ordered]@{ current = 'J2'; runs = @() }; passes = (& $runsPasses) } }
    [ordered]@{ name = 'off with liveAlerts false or no channel, forgotten; config.json looked at every 10 s; on again starts quiet'; input = [ordered]@{ config = $ntfy; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'busy'))),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'busy')) 1000 @{ config = [ordered]@{ ntfy = 'topic'; liveAlerts = 'false' } }),
                (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'busy'))),
                (& $P 10 @((& $E 'a' 'idle'), (& $E 'b' 'idle'))),
                (& $P 11 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 1000 @{ config = [ordered]@{ join = [ordered]@{ key = 'k' } } }),
                (& $P 20 @((& $E 'a' 'idle'), (& $E 'b' 'idle'))),
                (& $P 21 @((& $E 'a' 'busy'), (& $E 'b' 'idle'))),
                (& $P 22 @((& $E 'a' 'idle'), (& $E 'b' 'idle'))),
                (& $P 27 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 1000 @{ config = [ordered]@{ command = 'x'; commandLinks = $false } }),
                (& $P 30 @((& $E 'a' 'busy'), (& $E 'b' 'idle'))),
                (& $P 31 @((& $E 'a' 'idle'), (& $E 'b' 'idle'))),
                (& $P 36 @((& $E 'a' 'idle'), (& $E 'b' 'idle')))) }
    }
    [ordered]@{ name = 'print runs and SDK entrypoints left out; a chat in two windows at its more urgent; states and ids in any case'; input = [ordered]@{ config = $ntfy; passes = @(
                (& $P 0 @((& $E 'p' 'busy' 'print'), (& $E 's' 'busy' 'interactive' 'sdk-cli'), (& $E 'u' 'busy' 'interactive' 'SDK-CLI'), (& $E 'x' 'BUSY' ''), (& $E 'two' 'idle'), (& $E 'two' 'busy'))),
                (& $P 1 @((& $E 'p' 'idle' 'print'), (& $E 's' 'idle' 'interactive' 'sdk-cli'), (& $E 'u' 'idle' 'interactive' 'SDK-CLI'), (& $E 'X' 'Idle' ''), (& $E 'two' 'idle'), (& $E 'TWO' 'waiting'))),
                (& $P 6 @((& $E 'p' 'idle' 'print'), (& $E 's' 'idle' 'interactive' 'sdk-cli'), (& $E 'u' 'idle' 'interactive' 'SDK-CLI'), (& $E 'x' 'gone?' ''), (& $E 'two' 'idle'), (& $E 'two' 'Waiting'))),
                (& $P 21 @((& $E 'x' 'idle' ''), (& $E 'two' 'waiting')))) }
    }
    # 8.1: the gate turning on arms a chat already waiting
    $off = [ordered]@{ ntfy = 'topic'; liveAlerts = 'false' }
    [ordered]@{ name = 'gate on after off arms a waiting chat; a busy and an idle one stay unarmed; the armed wait still needs 20 s and away, the at-the-PC skip logged once'; input = [ordered]@{ config = $off; passes = @(
                (& $P 0 @((& $E 'w' 'waiting'), (& $E 'b' 'busy'), (& $E 'i' 'idle'))),
                (& $P 10 @((& $E 'w' 'waiting'), (& $E 'b' 'busy'), (& $E 'i' 'idle')) 1000 @{ config = $ntfy }),
                (& $P 29 @((& $E 'w' 'waiting'), (& $E 'b' 'busy'), (& $E 'i' 'idle'))),
                (& $P 30 @((& $E 'w' 'waiting'), (& $E 'b' 'busy'), (& $E 'i' 'idle')) 0),
                (& $P 31 @((& $E 'w' 'waiting'), (& $E 'b' 'busy'), (& $E 'i' 'idle')) 0),
                (& $P 32 @((& $E 'w' 'waiting'), (& $E 'b' 'busy'), (& $E 'i' 'idle'))),
                (& $P 90 @((& $E 'w' 'waiting'), (& $E 'b' 'busy'), (& $E 'i' 'idle')))) }
    }
    [ordered]@{ name = 'the same after a restart (the gate on from the first pass) does not arm a waiting chat'; input = [ordered]@{ config = $ntfy; passes = @(
                (& $P 0 @(, (& $E 'w' 'waiting'))),
                (& $P 10 @(, (& $E 'w' 'waiting'))),
                (& $P 30 @(, (& $E 'w' 'waiting'))),
                (& $P 90 @(, (& $E 'w' 'waiting')))) }
    }
    [ordered]@{ name = 'a busy chat at turn-on is not armed; it arms itself on its next change'; input = [ordered]@{ config = $off; passes = @(
                (& $P 0 @(, (& $E 'b' 'busy'))),
                (& $P 10 @(, (& $E 'b' 'busy')) 1000 @{ config = $ntfy }),
                (& $P 30 @(, (& $E 'b' 'busy'))),
                (& $P 31 @(, (& $E 'b' 'waiting'))),
                (& $P 50 @(, (& $E 'b' 'waiting'))),
                (& $P 51 @(, (& $E 'b' 'waiting')))) }
    }
    [ordered]@{ name = 'an off and on flap within 3 minutes does not alert twice: the memory outlives the gate'; input = [ordered]@{ config = $ntfy; passes = @(
                (& $P 0 @(, (& $E 'w' 'busy'))),
                (& $P 1 @(, (& $E 'w' 'waiting'))),
                (& $P 21 @(, (& $E 'w' 'waiting'))),
                (& $P 32 @(, (& $E 'w' 'waiting')) 1000 @{ config = $off }),
                (& $P 43 @(, (& $E 'w' 'waiting')) 1000 @{ config = $ntfy }),
                (& $P 64 @(, (& $E 'w' 'waiting'))),
                (& $P 100 @(, (& $E 'w' 'waiting'))),
                (& $P 202 @(, (& $E 'w' 'waiting')))) }
    }
    # 8.2: the at-the-PC skip logged once per wait
    [ordered]@{ name = 'at the PC logs once per wait; a new wait logs again'; input = [ordered]@{ config = $ntfy; passes = @(
                (& $P 0 @(, (& $E 'w' 'idle'))),
                (& $P 1 @(, (& $E 'w' 'waiting')) 0),
                (& $P 21 @(, (& $E 'w' 'waiting')) 0),
                (& $P 22 @(, (& $E 'w' 'waiting')) 0),
                (& $P 23 @(, (& $E 'w' 'idle')) 0),
                (& $P 24 @(, (& $E 'w' 'waiting')) 0),
                (& $P 44 @(, (& $E 'w' 'waiting')) 0),
                (& $P 45 @(, (& $E 'w' 'waiting')) 1000)) }
    }
    # a done waits for the chat's background work
    $B = { param($count, $shells, $since) [ordered]@{ count = $count; shells = $shells; sinceSec = $since } }
    [ordered]@{ name = 'background work out holds done, logged once; it goes 5 s after the work ends; a chat that wakes for it goes after that turn'; input = [ordered]@{ config = $ntfy; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'busy'))),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 1000 @{ background = [ordered]@{ a = (& $B 1 1 0); b = (& $B 2 1 0) } }),
                (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 1000 @{ background = [ordered]@{ a = (& $B 1 1 0); b = (& $B 2 1 0) } }),
                (& $P 7 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 1000 @{ background = [ordered]@{ a = (& $B 1 1 0); b = (& $B 2 1 0) } }),
                (& $P 600 @((& $E 'a' 'idle'), (& $E 'b' 'idle')) 1000 @{ background = [ordered]@{ a = (& $B 1 1 0); b = (& $B 2 1 0) } }),
                (& $P 604 @((& $E 'a' 'idle'), (& $E 'b' 'idle'))),
                (& $P 605 @((& $E 'a' 'idle'), (& $E 'b' 'busy'))),
                (& $P 620 @((& $E 'a' 'idle'), (& $E 'b' 'idle'))),
                (& $P 625 @((& $E 'a' 'idle'), (& $E 'b' 'idle')))) }
    }
    [ordered]@{ name = 'shells alone hold done 20 minutes from the oldest start, a workflow or an agent past it; a shell with no start known does not'; input = [ordered]@{ config = $ntfy; passes = @(
                (& $P 0 @((& $E 'a' 'busy'), (& $E 'b' 'busy'), (& $E 'c' 'busy'))),
                (& $P 1 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle')) 1000 @{ background = [ordered]@{ a = (& $B 1 1 0); b = (& $B 1 0 0); c = (& $B 1 1 $null) } }),
                (& $P 6 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle')) 1000 @{ background = [ordered]@{ a = (& $B 1 1 0); b = (& $B 1 0 0); c = (& $B 1 1 $null) } }),
                (& $P 1199 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle')) 1000 @{ background = [ordered]@{ a = (& $B 1 1 0); b = (& $B 1 0 0) } }),
                (& $P 1200 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle')) 1000 @{ background = [ordered]@{ a = (& $B 1 1 0); b = (& $B 1 0 0) } }),
                (& $P 1204 @((& $E 'a' 'idle'), (& $E 'b' 'idle'), (& $E 'c' 'idle')) 1000 @{ background = [ordered]@{ a = (& $B 1 1 0); b = (& $B 1 0 0) } })) }
    }
    [ordered]@{ name = 'a turn that ends on a question, or that auto-continue goes on with, waits for no background work; needs input neither'; input = [ordered]@{ config = $ntfy; replies = [ordered]@{ q = 'Built. Ship it?'; s = 'Build started.' }; passes = @(
                (& $P 0 @((& $E 'q' 'busy'), (& $E 's' 'busy'), (& $E 'l' 'busy'), (& $E 'w' 'busy'))),
                (& $P 1 @((& $E 'q' 'idle'), (& $E 's' 'idle'), (& $E 'l' 'idle'), (& $E 'w' 'waiting')) 1000 @{ background = [ordered]@{ q = (& $B 1 0 0); s = (& $B 1 0 0); l = (& $B 1 0 0); w = (& $B 1 0 0) } }),
                (& $P 21 @((& $E 'q' 'idle'), (& $E 's' 'idle'), (& $E 'l' 'idle'), (& $E 'w' 'waiting')) 1000 @{ auto = [ordered]@{ l = [ordered]@{ state = 'armed'; jobId = 'j1' } }; background = [ordered]@{ q = (& $B 1 0 0); s = (& $B 1 0 0); l = (& $B 1 0 0); w = (& $B 1 0 0) } })) }
    }
    # the candidate alone is the vector's: the stop itself is each engine's
    # own check, so the event is left out by phoneEvents here
    [ordered]@{ name = 'a turn you stopped waits for no background work either'; input = [ordered]@{ config = [ordered]@{ ntfy = 'topic'; phoneEvents = @('needs input') }; replies = [ordered]@{ h = '[Request interrupted by user]' }; passes = @(
                (& $P 0 @(, (& $E 'h' 'busy'))),
                (& $P 1 @(, (& $E 'h' 'idle')) 1000 @{ background = [ordered]@{ h = (& $B 1 0 0) } }),
                (& $P 6 @(, (& $E 'h' 'idle')) 1000 @{ background = [ordered]@{ h = (& $B 1 0 0) } })) }
    }
    [ordered]@{ name = 'held past quietMinutes, at the PC: still news once the work ends'; input = [ordered]@{ config = [ordered]@{ ntfy = 'topic'; quietMinutes = 1 }; passes = @(
                (& $P 0 @(, (& $E 'a' 'busy')) 0),
                (& $P 1 @(, (& $E 'a' 'idle')) 0 @{ background = [ordered]@{ a = (& $B 1 0 0) } }),
                (& $P 6 @(, (& $E 'a' 'idle')) 0 @{ background = [ordered]@{ a = (& $B 1 0 0) } }),
                (& $P 300 @(, (& $E 'a' 'idle')) 0 @{ background = [ordered]@{ a = (& $B 1 0 0) } }),
                (& $P 306 @(, (& $E 'a' 'idle')) 0),
                (& $P 360 @(, (& $E 'a' 'idle')) 1000)) }
    }
    [ordered]@{ name = 'a quietMinutes that is no number: logged each pass, nothing sent'; input = [ordered]@{ config = [ordered]@{ ntfy = 'topic'; quietMinutes = 'abc'; phoneWhilePresent = $true }; passes = @(
                (& $P 0 @((& $E 'a' 'busy'))),
                (& $P 1 @((& $E 'a' 'idle'))),
                (& $P 6 @((& $E 'a' 'idle')))) }
    }
} -Expect {
    param($In, $Name)
    Use-NvTimeZone 'Korea Standard Time' { $script:OverlayLiveAlertsOut = Invoke-NvOverlayLiveAlerts $In $Name }
    $r = $script:OverlayLiveAlertsOut
    $script:OverlayLiveAlertsOut = $null
    return , @($r)
}
