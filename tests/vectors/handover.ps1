# tests/vectors/handover.ps1: native/vectors/handover.json.
# The handover:
# Test-ChatqHandoverOn and Invoke-ChatqHandover (src/watcher.ps1), with
# Read-ChatRunAck (src/chatrm.ps1) run for real over the case's data/run-ack.
# Read by native/crates/chatq-core/tests/handover_vectors.rs, which gives
# chatq_core::handover the same inputs. input.kind:
#
#   on        Test-ChatqHandoverOn over input.cfg (an object; its `handover` is
#             input.value where input.has) with ChatHandoverOff = input.off.
#             The answer is [bool] of what it outputs, as the caller's -and
#             takes it.
#   handover  Invoke-ChatqHandover over input.job {id, sessionId, home},
#             input.live (the act's Live: entries {Pid, SessionId, Kind}),
#             input.run {hostPids, oldProcess, away}, the waits input.waits
#             {ack, leave, pollMs} and a clock that starts at input.t0 and only
#             moves when Start-Sleep does. Stood in for, each recorded with the
#             clock's milliseconds since the start: Write-ChatRunState (answers
#             hid-1), Get-ChatParentProcess (input.parents: entry pid -> {pid,
#             name, start} or null), Get-ChatqStillThere (input.stays: pids that
#             never leave; input.leaves: pid -> the millisecond it leaves; any
#             other pid is gone), Add-ChatIdleEnded, Get-ChatqLiveSessions
#             (answers input.live2), Resolve-ChatqLiveAction (answers
#             input.action2 {action, beside}), Write-ChatqWatchLog and
#             Start-Sleep. The windows' answers are files the clock writes:
#             input.acks, each {host, atMs, id ('@id' is the handover's own),
#             answer, why (the ack's reason: working, a chat that began a turn),
#             bom, raw (the file's text in place of the JSON of id and
#             answer), rawHex}; one at a negative atMs is there before the call,
#             one at 0 comes with the run-state write. input.throws names the
#             call that throws (parent, stillThere, liveSessions). The answer is
#             {threw, result, beside, closed, act {action, beside, why}, live
#             (the pids of the entries it gives back, or null), run {handoverId,
#             tabClosed}, calls, clockMs}.

$script:NvHoT0 = '2026-10-15T03:00:00.0000000Z'
$script:NvHoMs = 0

function Set-NvHoClock([double]$Ms) {
    $script:NvHoMs = $Ms
    $t = [datetime]::Parse($script:NvHoT0, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    Set-NvClock ($t.AddMilliseconds($Ms).ToString('o'))
}

function New-NvHoEntry([int]$Pid1, [string]$Sid = '6a6a6a6a-6a6a-4a6a-8a6a-6a6a6a6a6a6a', $Kind = 'interactive') {
    return [ordered]@{ Pid = $Pid1; SessionId = $Sid; Kind = $Kind }
}

function Write-NvHoDue($In, $Written) {
    # the acks the clock has reached and not yet written
    $dir = $script:ChatRunAckDir
    $null = New-Item -ItemType Directory -Path $dir -Force
    for ($i = 0; $i -lt @($In.acks).Count; $i++) {
        $a = @($In.acks)[$i]
        if ($Written.Contains($i) -or [double]$a.atMs -gt $script:NvHoMs) { continue }
        [void]$Written.Add($i)
        if ($a.rawHex) { $bytes = ConvertFrom-NvHex ([string]$a.rawHex) }
        else {
            if ($null -ne $a.raw) { $text = [string]$a.raw }
            else {
                $o = [ordered]@{}
                if ($null -ne $a.id) { $o['id'] = $(if ([string]$a.id -ceq '@id') { 'hid-1' } else { [string]$a.id }) }
                if ($null -ne $a.answer) { $o['answer'] = $a.answer }
                if ($null -ne $a.why) { $o['why'] = $a.why }
                $o['at'] = '2026-10-15T03:00:00.0000000Z'
                $text = ConvertTo-NvJson $o -Compress
            }
            $bytes = (New-Object System.Text.UTF8Encoding ([bool]$a.bom)).GetPreamble() + $script:NvUtf8.GetBytes($text)
        }
        [IO.File]::WriteAllBytes((Join-Path $dir "$([int]$a.host).json"), $bytes)
    }
}

function Invoke-NvHoOn($In, [string]$Case) {
    $hoWas = $script:ChatHandoverOff
    $script:ChatHandoverOff = [bool]$In.off
    try {
        $cfg = [ordered]@{ other = 1 }
        if ($In.has) { $cfg['handover'] = $In.value }
        $got = [bool](Test-ChatqHandoverOn ([pscustomobject]$cfg))
    }
    finally { $script:ChatHandoverOff = $hoWas }
    return [ordered]@{ on = $got }
}

function Invoke-NvHoHandover($In, [string]$Case) {
    $hoCalls = [System.Collections.Generic.List[object]]::new()
    $hoWritten = New-Object 'System.Collections.Generic.HashSet[int]'
    function Add-NvHoCall($Call) { $Call['at'] = [int]$script:NvHoMs; $hoCalls.Add($Call) }
    function Get-ChatParentProcess {
        param($Entry, $Procs)
        Add-NvHoCall ([ordered]@{ call = 'Get-ChatParentProcess'; pid = [int]$Entry.Pid })
        if ([string]$In.throws -eq 'parent') { throw 'the process table cannot be read' }
        $pp = $In.parents.PSObject.Properties[[string][int]$Entry.Pid]
        if (-not $pp -or $null -eq $pp.Value) { return $null }
        $st = if ($pp.Value.start) { [datetime]::Parse([string]$pp.Value.start, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind) } else { $null }
        return @{ Pid = [int]$pp.Value.pid; Name = [string]$pp.Value.name; StartTime = $st }
    }
    function Write-ChatRunState {
        param($Job, [string]$Phase, [hashtable]$Run = @{})
        Add-NvHoCall ([ordered]@{ call = 'Write-ChatRunState'; phase = $Phase; jobId = [string]$Job.id; hostPids = [int[]]@($Run.HostPids | Where-Object { $_ }); oldProcess = $Run.OldProcess; away = $Run.Away; beside = $Run.Beside })
        Write-NvHoDue $In $hoWritten
        return 'hid-1'
    }
    function Get-ChatqStillThere {
        param($ConfigHome, $SessionId, $Pids)
        Add-NvHoCall ([ordered]@{ call = 'Get-ChatqStillThere'; home = $ConfigHome; sid = [string]$SessionId; pids = [int[]]@($Pids) })
        if ([string]$In.throws -eq 'stillThere') { throw 'the process table cannot be read' }
        $left = $In.leaves
        return @($Pids | Where-Object {
                $k = [string][int]$_
                (@($In.stays | ForEach-Object { [string][int]$_ }) -contains $k) -or
                ($left.PSObject.Properties[$k] -and [double]$left.PSObject.Properties[$k].Value -gt $script:NvHoMs)
            })
    }
    function Add-ChatIdleEnded {
        param([string]$SessionId, [int]$HostPid, $HostStart)
        Add-NvHoCall ([ordered]@{ call = 'Add-ChatIdleEnded'; sid = $SessionId; hostPid = $HostPid; hostStart = $(if ($null -ne $HostStart) { ([datetime]$HostStart).ToUniversalTime().ToString('o') } else { $null }) })
    }
    function Get-ChatqLiveSessions {
        param($ConfigHome, [switch]$RegistryOnly)
        Add-NvHoCall ([ordered]@{ call = 'Get-ChatqLiveSessions'; home = $ConfigHome; registryOnly = [bool]$RegistryOnly })
        if ([string]$In.throws -eq 'liveSessions') { throw 'the registry cannot be read' }
        return @($In.live2 | ForEach-Object { [pscustomobject]@{ Pid = [int]$_.Pid; SessionId = [string]$_.SessionId; Kind = [string]$_.Kind } })
    }
    function Resolve-ChatqLiveAction {
        param($Job, $Live)
        Add-NvHoCall ([ordered]@{ call = 'Resolve-ChatqLiveAction'; jobId = [string]$Job.id; live = [int[]]@($Live | ForEach-Object { [int]$_.Pid }) })
        return @{ Action = [string]$In.action2.action; Beside = $(if ($In.action2.beside) { [string]$In.action2.beside } else { $null }); Live = $Live }
    }
    function Write-ChatqWatchLog {
        param([string]$Text)
        Add-NvHoCall ([ordered]@{ call = 'Write-ChatqWatchLog'; text = $Text })
    }
    function Start-Sleep {
        param([int]$Milliseconds)
        Add-NvHoCall ([ordered]@{ call = 'Start-Sleep'; ms = $Milliseconds })
        Set-NvHoClock ($script:NvHoMs + $Milliseconds)
        Write-NvHoDue $In $hoWritten
    }
    $null = Enter-NvData $Case
    $hoWasCfg = @($script:ChatHandoverAckSeconds, $script:ChatHandoverLeaveSeconds, $script:ChatHandoverPollMs)
    try {
        $script:ChatHandoverAckSeconds = [double]$In.waits.ack
        $script:ChatHandoverLeaveSeconds = [double]$In.waits.leave
        $script:ChatHandoverPollMs = [int]$In.waits.pollMs
        $hoJob = [pscustomobject]@{ id = [string]$In.job.id; seq = 7; sessionId = $In.job.sessionId; home = $In.job.home }
        $hoLive = @($In.live | ForEach-Object { [pscustomobject]@{ Pid = [int]$_.Pid; SessionId = [string]$_.SessionId; Kind = [string]$_.Kind } })
        $hoRun = @{ HostPids = [int[]]@($In.run.hostPids | ForEach-Object { [int]$_ }); OldProcess = [string]$In.run.oldProcess; Away = $In.run.away; Beside = $null; HandoverId = $null; TabClosed = $false }
        # an answer already there, from an earlier handover
        $null = New-Item -ItemType Directory -Path $script:ChatRunAckDir -Force
        $hoStaleWritten = New-Object 'System.Collections.Generic.HashSet[int]'
        $script:NvHoMs = -1
        Write-NvHoDue $In $hoStaleWritten
        # those are written; the call writes the rest as the clock reaches them
        for ($i = 0; $i -lt @($In.acks).Count; $i++) { if ([double]@($In.acks)[$i].atMs -lt 0) { [void]$hoWritten.Add($i) } }
        $script:NvHoMs = 0
        $script:NvHoThrew = $false
        $script:NvHoGot = $null
        Use-NvTimeZone 'Korea Standard Time' {
            Use-NvClock $script:NvHoT0 {
                try { $script:NvHoGot = Invoke-ChatqHandover $hoJob @{ Live = $hoLive } $hoRun }
                catch { $script:NvHoThrew = $true }
            }
        }
    }
    finally {
        $script:ChatHandoverAckSeconds = $hoWasCfg[0]; $script:ChatHandoverLeaveSeconds = $hoWasCfg[1]; $script:ChatHandoverPollMs = $hoWasCfg[2]
    }
    $hoGot = $script:NvHoGot
    $hoThrew = $script:NvHoThrew
    $hoAct = $null
    if ($hoGot -and $hoGot.Act) { $hoAct = [ordered]@{ action = [string]$hoGot.Act.Action; beside = $hoGot.Act.Beside; why = $hoGot.Act.Why } }
    # the pids of the entries given back: a variable, so a list of one stays one
    $hoLiveOut = $null
    if ($hoGot -and $null -ne $hoGot.Live) { $hoLiveOut = [int[]]@($hoGot.Live | ForEach-Object { [int]$_.Pid }) }
    return [ordered]@{
        threw = $hoThrew
        result = $(if ($hoGot) { [string]$hoGot.Result } else { $null })
        beside = $(if ($hoGot) { $hoGot.Beside } else { $null })
        closed = $(if ($hoGot) { [bool]$hoGot.Closed } else { $false })
        act = $hoAct
        live = $hoLiveOut
        run = [ordered]@{ handoverId = $hoRun.HandoverId; tabClosed = [bool]$hoRun.TabClosed }
        calls = @($hoCalls)
        clockMs = [int]$script:NvHoMs
    }
}

Register-NvVector -Name 'handover' -About 'The handover (src/watcher.ps1): a queued run takes the place of the tab a window shows the chat in. input.kind: on (Test-ChatqHandoverOn over a config with handover = value where has, ChatHandoverOff = off) -> {on}; handover (Invoke-ChatqHandover over job, live (the act''s Live), run {hostPids, oldProcess, away}, waits {ack, leave, pollMs}, the windows'' answers as files the clock writes (acks), and a clock only Start-Sleep moves; Write-ChatRunState, Get-ChatParentProcess (parents), Get-ChatqStillThere (stays, leaves), Add-ChatIdleEnded, Get-ChatqLiveSessions (live2), Resolve-ChatqLiveAction (action2), Write-ChatqWatchLog and Start-Sleep stood in for and recorded; Read-ChatRunAck real) -> {threw, result, beside, closed, act, live, run, calls, clockMs}. The generator''s head says the rest. Rust: handover' -Cases {
    # --- Test-ChatqHandoverOn ---------------------------------------------------
    function New-NvHoOnCase([string]$Name, $Value, [bool]$Has = $true, [bool]$Off = $false) {
        [ordered]@{ name = "on: $Name"; input = [ordered]@{ kind = 'on'; has = $Has; value = $Value; off = $Off } }
    }
    New-NvHoOnCase 'no handover key' $null $false
    New-NvHoOnCase 'true' $true
    New-NvHoOnCase 'false' $false
    New-NvHoOnCase 'null' $null
    New-NvHoOnCase '0' 0
    New-NvHoOnCase '1' 1
    New-NvHoOnCase '0.0' 0.0
    New-NvHoOnCase '2.5' 2.5
    New-NvHoOnCase 'the text false' 'false'
    New-NvHoOnCase 'the text False' 'False'
    New-NvHoOnCase 'the text FALSE' 'FALSE'
    New-NvHoOnCase 'the text true' 'true'
    New-NvHoOnCase 'the text 0' '0'
    New-NvHoOnCase 'the text no' 'no'
    New-NvHoOnCase 'an empty text' ''
    New-NvHoOnCase 'an empty list' @()
    New-NvHoOnCase 'a list of false' @($false)
    New-NvHoOnCase 'a list of true' @($true)
    New-NvHoOnCase 'a list of 0' @(0)
    New-NvHoOnCase 'a list of 1' @(1)
    New-NvHoOnCase 'a list of an empty text' @('')
    New-NvHoOnCase 'a list of null' @($null)
    New-NvHoOnCase 'a list of false and true' @($false, $true)
    New-NvHoOnCase 'a list of two falses' @($false, $false)
    New-NvHoOnCase 'a list of two texts' @('a', 'b')
    New-NvHoOnCase 'a list of an empty text and false' @('', $false)
    New-NvHoOnCase 'a list of false and a text' @($false, 'x')
    New-NvHoOnCase 'a list of false and null' @($false, $null)
    New-NvHoOnCase 'a list of 0 and 1' @(0, 1)
    New-NvHoOnCase 'a list of the text False and 0' @('False', 0)
    New-NvHoOnCase 'an object' ([ordered]@{ a = 1 })
    New-NvHoOnCase 'an empty object' ([ordered]@{})
    New-NvHoOnCase 'true, off by the seam' $true $true $true
    New-NvHoOnCase 'no key, off by the seam' $null $false $true
    New-NvHoOnCase 'false, off by the seam' $false $true $true
    # --- Invoke-ChatqHandover ---------------------------------------------------
    $sid = '6a6a6a6a-6a6a-4a6a-8a6a-6a6a6a6a6a6a'
    function New-NvHoCase([string]$Name, [hashtable]$More = @{}) {
        $in = [ordered]@{
            kind = 'handover'
            job = [ordered]@{ id = '20261015-120000-ab12'; sessionId = $sid; home = $null }
            live = @((New-NvHoEntry 2101))
            run = [ordered]@{ hostPids = @(4242); oldProcess = 'live'; away = $true }
            waits = [ordered]@{ ack = 3; leave = 15; pollMs = 250 }
            acks = @()
            parents = [ordered]@{ '2101' = [ordered]@{ pid = 4242; name = 'Code'; start = '2026-10-15T01:00:00.0000000Z' } }
            stays = @(); leaves = [ordered]@{}
            live2 = @(); action2 = [ordered]@{ action = 'run'; beside = $null }
            throws = $null
        }
        foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] }
        [ordered]@{ name = "handover: $Name"; input = $in }
    }
    function New-NvHoAck([int]$Host1, [double]$At, $Answer, $Id = '@id', $More = @{}) {
        $a = [ordered]@{ host = $Host1; atMs = $At; id = $Id; answer = $Answer; why = $null; bom = $false; raw = $null; rawHex = $null }
        foreach ($k in @($More.Keys)) { $a[$k] = $More[$k] }
        return $a
    }
    $left1 = [ordered]@{ '2101' = 1000 }
    New-NvHoCase 'the tab closes at once, its process leaves in 1 s' @{ acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1 }
    New-NvHoCase 'the tab closes, its process already gone' @{ acks = @((New-NvHoAck 4242 0 'closing')) }
    New-NvHoCase 'the answer comes after 700 ms' @{ acks = @((New-NvHoAck 4242 700 'closing')); leaves = [ordered]@{ '2101' = 1900 } }
    New-NvHoCase 'the process leaves at 1250 ms: 1.3 s' @{ acks = @((New-NvHoAck 4242 0 'closing')); leaves = [ordered]@{ '2101' = 1250 } }
    New-NvHoCase 'the process leaves at 1350 ms' @{ acks = @((New-NvHoAck 4242 0 'closing')); leaves = [ordered]@{ '2101' = 1350 } }
    New-NvHoCase 'the process leaves at 1050 ms' @{ acks = @((New-NvHoAck 4242 0 'closing')); leaves = [ordered]@{ '2101' = 1050 } }
    New-NvHoCase 'the process leaves at 1149 ms' @{ acks = @((New-NvHoAck 4242 0 'closing')); leaves = [ordered]@{ '2101' = 1149 } }
    New-NvHoCase 'the window answers in capitals' @{ acks = @((New-NvHoAck 4242 0 'CLOSING')); leaves = $left1 }
    New-NvHoCase 'a host start that is none' @{ acks = @((New-NvHoAck 4242 0 'closing')); parents = [ordered]@{ '2101' = [ordered]@{ pid = 4242; name = 'Code'; start = $null } } }
    New-NvHoCase 'the tab in use' @{ acks = @((New-NvHoAck 4242 0 'in-use')) }
    New-NvHoCase 'the tab in use, in capitals' @{ acks = @((New-NvHoAck 4242 0 'In-Use')) }
    New-NvHoCase 'the chat works: in use, why working, waits for the turn' @{ acks = @((New-NvHoAck 4242 0 'in-use' '@id' @{ why = 'working' })) }
    New-NvHoCase 'the chat works, the why in capitals' @{ acks = @((New-NvHoAck 4242 0 'in-use' '@id' @{ why = 'WORKING' })) }
    New-NvHoCase 'in use with a why of its own the watcher does not know: the tab' @{ acks = @((New-NvHoAck 4242 0 'in-use' '@id' @{ why = 'front' })) }
    New-NvHoCase 'the tab in use, why an empty text' @{ acks = @((New-NvHoAck 4242 0 'in-use' '@id' @{ why = '' })) }
    New-NvHoCase 'unsure, why working: not a wait, judged again' @{ acks = @((New-NvHoAck 4242 0 'unsure' '@id' @{ why = 'working' })); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoCase 'unsure, the chat idle: beside it, unsure' @{ acks = @((New-NvHoAck 4242 0 'unsure')); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoCase 'unsure, the liveIdle stop: beside it, unsure' @{ acks = @((New-NvHoAck 4242 0 'unsure')); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'stop'; beside = $null } }
    New-NvHoCase 'unsure, a background command out: beside it, background' @{ acks = @((New-NvHoAck 4242 0 'unsure')); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = 'background' } }
    New-NvHoCase 'unsure, the chat busy by now: waits' @{ acks = @((New-NvHoAck 4242 0 'unsure')); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'defer'; beside = $null } }
    New-NvHoCase 'unsure, a deferral with a background command' @{ acks = @((New-NvHoAck 4242 0 'unsure')); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'defer'; beside = 'background' } }
    New-NvHoCase 'unsure, nothing holds the chat now' @{ acks = @((New-NvHoAck 4242 0 'unsure')); live2 = @(); action2 = [ordered]@{ action = 'run'; beside = $null } }
    New-NvHoCase 'an answer that is not a word of the protocol' @{ acks = @((New-NvHoAck 4242 0 'maybe')); action2 = [ordered]@{ action = 'warn'; beside = $null }; live2 = @((New-NvHoEntry 2101)) }
    New-NvHoCase 'no window answers: 3 s, then judged again, free' @{ action2 = [ordered]@{ action = 'run'; beside = $null } }
    New-NvHoCase 'no window answers: judged again, idle' @{ live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoCase 'no window answers: judged again, busy' @{ live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'defer'; beside = $null } }
    New-NvHoCase 'the answer comes at the last moment (2750 ms)' @{ acks = @((New-NvHoAck 4242 2750 'unsure')); action2 = [ordered]@{ action = 'warn'; beside = $null }; live2 = @((New-NvHoEntry 2101)) }
    New-NvHoCase 'the answer comes too late (3000 ms)' @{ acks = @((New-NvHoAck 4242 3000 'closing')); live2 = @(); action2 = [ordered]@{ action = 'run'; beside = $null } }
    New-NvHoCase 'a wait of 1 s, 100 ms apart, as the handover section sets it' @{ waits = [ordered]@{ ack = 1; leave = 1; pollMs = 100 }; action2 = [ordered]@{ action = 'run'; beside = $null } }
    New-NvHoCase 'a wait of 0 s' @{ waits = [ordered]@{ ack = 0; leave = 1; pollMs = 100 }; acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1 }
    New-NvHoCase 'a wait of 0 s, no answer there' @{ waits = [ordered]@{ ack = 0; leave = 1; pollMs = 100 }; action2 = [ordered]@{ action = 'run'; beside = $null } }
    New-NvHoCase 'closing, the process stays 15 s: timed out, beside' @{ acks = @((New-NvHoAck 4242 0 'closing')); stays = @(2101); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoCase 'closing, the process stays, a leave of 1 s' @{ waits = [ordered]@{ ack = 1; leave = 1; pollMs = 100 }; acks = @((New-NvHoAck 4242 0 'closing')); stays = @(2101); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoCase 'closing, the process stays 1.5 s: the leave in the line' @{ waits = [ordered]@{ ack = 1; leave = 1.5; pollMs = 100 }; acks = @((New-NvHoAck 4242 0 'closing')); stays = @(2101); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoCase 'closing, the process stays, then nothing holds it' @{ waits = [ordered]@{ ack = 1; leave = 1; pollMs = 100 }; acks = @((New-NvHoAck 4242 0 'closing')); stays = @(2101); live2 = @(); action2 = [ordered]@{ action = 'run'; beside = $null } }
    New-NvHoCase 'closing, the process stays, then a background command' @{ waits = [ordered]@{ ack = 1; leave = 1; pollMs = 100 }; acks = @((New-NvHoAck 4242 0 'closing')); stays = @(2101); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = 'background' } }
    New-NvHoCase 'closing, the process stays, then busy' @{ waits = [ordered]@{ ack = 1; leave = 1; pollMs = 100 }; acks = @((New-NvHoAck 4242 0 'closing')); stays = @(2101); live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'defer'; beside = $null } }
    # two windows
    $two = @{ live = @((New-NvHoEntry 2101), (New-NvHoEntry 2102)); run = [ordered]@{ hostPids = @(4242, 5151); oldProcess = 'live'; away = $false }
        parents = [ordered]@{ '2101' = [ordered]@{ pid = 4242; name = 'Code'; start = '2026-10-15T01:00:00.0000000Z' }; '2102' = [ordered]@{ pid = 5151; name = 'Code - Insiders'; start = '2026-10-15T01:30:00.5000000Z' } } }
    function New-NvHoTwo([string]$Name, [hashtable]$More) { $m = @{}; foreach ($k in @($two.Keys)) { $m[$k] = $two[$k] }; foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] }; New-NvHoCase $Name $m }
    New-NvHoTwo 'two windows both close' @{ acks = @((New-NvHoAck 4242 0 'closing'), (New-NvHoAck 5151 300 'closing')); leaves = [ordered]@{ '2101' = 500; '2102' = 900 } }
    New-NvHoTwo 'two windows, one closing and one in use' @{ acks = @((New-NvHoAck 4242 0 'closing'), (New-NvHoAck 5151 0 'in-use')); leaves = $left1 }
    New-NvHoTwo 'two windows, both in use for a turn' @{ acks = @((New-NvHoAck 4242 0 'in-use' '@id' @{ why = 'working' }), (New-NvHoAck 5151 100 'in-use' '@id' @{ why = 'working' })) }
    New-NvHoTwo 'two windows, one in use for a turn and one for its tab: the tab' @{ acks = @((New-NvHoAck 4242 0 'in-use' '@id' @{ why = 'working' }), (New-NvHoAck 5151 100 'in-use')) }
    New-NvHoTwo 'two windows, one closing and one unsure: judged again' @{ acks = @((New-NvHoAck 4242 0 'closing'), (New-NvHoAck 5151 0 'unsure')); leaves = $left1; live2 = @((New-NvHoEntry 2102)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoTwo 'two windows, one closing and one silent: 3 s, judged again' @{ acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1; live2 = @((New-NvHoEntry 2102)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoTwo 'two windows close, one process stays: only the other noted' @{ acks = @((New-NvHoAck 4242 0 'closing'), (New-NvHoAck 5151 0 'closing')); leaves = [ordered]@{ '2101' = 400 }; stays = @(2102); live2 = @((New-NvHoEntry 2102)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoTwo 'two windows close, both processes stay' @{ acks = @((New-NvHoAck 4242 0 'closing'), (New-NvHoAck 5151 0 'closing')); stays = @(2101, 2102); live2 = @((New-NvHoEntry 2101), (New-NvHoEntry 2102)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoTwo 'two windows, neither answers' @{ live2 = @((New-NvHoEntry 2101), (New-NvHoEntry 2102)); action2 = [ordered]@{ action = 'defer'; beside = $null } }
    New-NvHoTwo 'two windows, answers 200 ms apart' @{ acks = @((New-NvHoAck 4242 200 'closing'), (New-NvHoAck 5151 600 'closing')); leaves = [ordered]@{ '2101' = 100; '2102' = 5000 } }
    New-NvHoTwo 'one window of two, the other has no process' @{ run = [ordered]@{ hostPids = @(4242, 5151); oldProcess = 'live'; away = $true }; acks = @((New-NvHoAck 4242 0 'closing'), (New-NvHoAck 5151 0 'closing')); live = @((New-NvHoEntry 2101)); leaves = $left1 }
    # the entries
    New-NvHoCase 'two processes of the chat under one window' @{ live = @((New-NvHoEntry 2101), (New-NvHoEntry 2103)); parents = [ordered]@{ '2101' = [ordered]@{ pid = 4242; name = 'Code'; start = '2026-10-15T01:00:00.0000000Z' }; '2103' = [ordered]@{ pid = 4242; name = 'Code'; start = '2026-10-15T01:00:00.0000000Z' } }; acks = @((New-NvHoAck 4242 0 'closing')); leaves = [ordered]@{ '2101' = 300; '2103' = 800 } }
    New-NvHoCase 'a process of another chat and a print run are not the window''s' @{ live = @((New-NvHoEntry 2101), (New-NvHoEntry 2104 'other-chat'), (New-NvHoEntry 2105 $sid 'print'), (New-NvHoEntry 2106 $sid 'Interactive'), (New-NvHoEntry 2107 $sid '')); parents = [ordered]@{ '2101' = [ordered]@{ pid = 4242; name = 'Code'; start = $null }; '2104' = [ordered]@{ pid = 4242; name = 'Code'; start = $null }; '2105' = [ordered]@{ pid = 4242; name = 'Code'; start = $null }; '2106' = [ordered]@{ pid = 4242; name = 'Code'; start = $null }; '2107' = [ordered]@{ pid = 4242; name = 'Code'; start = $null } }; acks = @((New-NvHoAck 4242 0 'closing')); stays = @(2104, 2105) }
    New-NvHoCase 'the session id in capitals still matches' @{ live = @((New-NvHoEntry 2101 $sid.ToUpper())); acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1 }
    New-NvHoCase 'the window of the process cannot be told: all the chat''s processes asked after' @{ parents = [ordered]@{ '2101' = $null }; acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1 }
    New-NvHoCase 'the window of the process cannot be told, the process stays' @{ parents = [ordered]@{ '2101' = $null }; acks = @((New-NvHoAck 4242 0 'closing')); stays = @(2101); waits = [ordered]@{ ack = 1; leave = 1; pollMs = 100 }; live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoCase 'the process under another window than the one that answered' @{ parents = [ordered]@{ '2101' = [ordered]@{ pid = 9999; name = 'Code'; start = $null } }; acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1 }
    New-NvHoCase 'no process of the chat in the act' @{ live = @(); acks = @((New-NvHoAck 4242 0 'closing')) }
    New-NvHoCase 'a parent with pid 0' @{ parents = [ordered]@{ '2101' = [ordered]@{ pid = 0; name = 'Code'; start = $null } }; acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1 }
    # the hosts
    New-NvHoCase 'no windows' @{ run = [ordered]@{ hostPids = @(); oldProcess = 'live'; away = $true }; action2 = [ordered]@{ action = 'run'; beside = $null } }
    New-NvHoCase 'host pids of zero are none' @{ run = [ordered]@{ hostPids = @(0, 4242, 0); oldProcess = 'live'; away = $null }; acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1 }
    New-NvHoCase 'the same window twice' @{ run = [ordered]@{ hostPids = @(4242, 4242); oldProcess = 'live'; away = $true }; acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1 }
    New-NvHoCase 'the same window twice, in use' @{ run = [ordered]@{ hostPids = @(4242, 4242); oldProcess = 'live'; away = $true }; acks = @((New-NvHoAck 4242 0 'in-use')) }
    # the job
    New-NvHoCase 'a home and a short session id' @{ job = [ordered]@{ id = 'j2'; sessionId = 'abc'; home = 'C:\Users\a\.claude2' }; live = @((New-NvHoEntry 2101 'abc')); acks = @((New-NvHoAck 4242 0 'unsure')); live2 = @((New-NvHoEntry 2101 'abc')); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    New-NvHoCase 'a home, the tab closing' @{ job = [ordered]@{ id = 'j2'; sessionId = $sid; home = 'C:\Users\a\.claude2' }; acks = @((New-NvHoAck 4242 0 'closing')); leaves = $left1 }
    New-NvHoCase 'no session id' @{ job = [ordered]@{ id = 'j2'; sessionId = $null; home = $null }; live = @((New-NvHoEntry 2101 '')); acks = @((New-NvHoAck 4242 0 'unsure')); action2 = [ordered]@{ action = 'run'; beside = $null } }
    New-NvHoCase 'a session id of Hangul' @{ job = [ordered]@{ id = 'j2'; sessionId = (U '\ud55c\uae00\ud55c\uae00\ud55c\uae00\ud55c\uae00\ud55c'); home = $null }; live = @(); acks = @((New-NvHoAck 4242 0 'in-use')) }
    # the answer files
    $unsureWarn = @{ live2 = @((New-NvHoEntry 2101)); action2 = [ordered]@{ action = 'warn'; beside = $null } }
    function New-NvHoAckCase([string]$Name, $Acks) { $m = @{ acks = @($Acks) }; foreach ($k in @($unsureWarn.Keys)) { $m[$k] = $unsureWarn[$k] }; New-NvHoCase $Name $m }
    New-NvHoAckCase 'an answer with a BOM' @((New-NvHoAck 4242 0 'in-use' '@id' @{ bom = $true }))
    New-NvHoAckCase 'an answer for another handover' @((New-NvHoAck 4242 0 'in-use' 'hid-0'))
    New-NvHoAckCase 'an answer with the id in capitals' @((New-NvHoAck 4242 0 'in-use' 'HID-1'))
    New-NvHoAckCase 'an answer with no id' @((New-NvHoAck 4242 0 'in-use' $null))
    New-NvHoAckCase 'an answer with a numeric id' @((New-NvHoAck 4242 0 'in-use' 1))
    New-NvHoAckCase 'an answer with no answer' @((New-NvHoAck 4242 0 $null))
    New-NvHoAckCase 'an empty answer' @((New-NvHoAck 4242 0 ''))
    New-NvHoAckCase 'an answer of false' @((New-NvHoAck 4242 0 $false))
    New-NvHoAckCase 'an answer of true' @((New-NvHoAck 4242 0 $true))
    New-NvHoAckCase 'an answer of 0' @((New-NvHoAck 4242 0 0))
    New-NvHoAckCase 'an answer of 5' @((New-NvHoAck 4242 0 5))
    New-NvHoAckCase 'an answer that is a list of one word' @((New-NvHoAck 4242 0 @('in-use')))
    New-NvHoAckCase 'an answer of a word and spaces' @((New-NvHoAck 4242 0 ' in-use '))
    New-NvHoAckCase 'a file that is not JSON' @((New-NvHoAck 4242 0 $null '@id' @{ raw = 'closing' }))
    New-NvHoAckCase 'an empty file' @((New-NvHoAck 4242 0 $null '@id' @{ raw = '' }))
    New-NvHoAckCase 'a file that is null' @((New-NvHoAck 4242 0 $null '@id' @{ raw = 'null' }))
    New-NvHoAckCase 'a file that is an empty list' @((New-NvHoAck 4242 0 $null '@id' @{ raw = '[]' }))
    New-NvHoAckCase 'a file that is a number' @((New-NvHoAck 4242 0 $null '@id' @{ raw = '5' }))
    New-NvHoAckCase 'a file that is text' @((New-NvHoAck 4242 0 $null '@id' @{ raw = '"in-use"' }))
    New-NvHoAckCase 'a file with an object before its end' @((New-NvHoAck 4242 0 $null '@id' @{ raw = '{"id":"hid-1","answer":"in-use"' }))
    New-NvHoAckCase 'a file with the keys in capitals' @((New-NvHoAck 4242 0 $null '@id' @{ raw = '{"ID":"hid-1","ANSWER":"in-use"}' }))
    New-NvHoAckCase 'a file with a stray byte in another field' @((New-NvHoAck 4242 0 $null '@id' @{ rawHex = (ConvertTo-NvHex ($script:NvUtf8.GetBytes('{"id":"hid-1","x":"'))) + 'ff' + (ConvertTo-NvHex ($script:NvUtf8.GetBytes('","answer":"in-use"}'))) }))
    New-NvHoAckCase 'a file with a double BOM' @((New-NvHoAck 4242 0 $null '@id' @{ bom = $true; raw = ([string][char]0xFEFF) + '{"id":"hid-1","answer":"in-use"}' }))
    New-NvHoAckCase 'a file with the answer twice' @((New-NvHoAck 4242 0 $null '@id' @{ raw = '{"id":"hid-1","answer":"unsure","answer":"in-use"}' }))
    New-NvHoAckCase 'a file with the answer of the extension host that wrote it before' @((New-NvHoAck 4242 -1 'in-use'))
    New-NvHoAckCase 'an old answer with the id of this one is removed first' @((New-NvHoAck 4242 -1 'in-use' '@id'), (New-NvHoAck 4242 600 'unsure'))
    New-NvHoAckCase 'an answer of a window that was not asked' @((New-NvHoAck 7777 0 'in-use'))
    New-NvHoAckCase 'a wrong id, then the right one' @((New-NvHoAck 4242 0 'in-use' 'hid-0'), (New-NvHoAck 4242 500 'unsure'))
    New-NvHoAckCase 'an answer written twice: the first is kept' @((New-NvHoAck 4242 0 'unsure'), (New-NvHoAck 4242 500 'in-use'))
    # a throw
    New-NvHoCase 'the process of an entry cannot be read' @{ throws = 'parent'; acks = @((New-NvHoAck 4242 0 'closing')) }
    New-NvHoCase 'the process table cannot be read while the tab closes' @{ throws = 'stillThere'; acks = @((New-NvHoAck 4242 0 'closing')) }
    New-NvHoCase 'the registry cannot be read for the second look' @{ throws = 'liveSessions'; acks = @((New-NvHoAck 4242 0 'unsure')) }
    New-NvHoCase 'the registry cannot be read, no window answers' @{ throws = 'liveSessions' }
    New-NvHoCase 'the process table cannot be read, one window of two closing' @{ throws = 'stillThere'; run = [ordered]@{ hostPids = @(4242, 5151); oldProcess = 'live'; away = $true }; acks = @((New-NvHoAck 4242 0 'closing'), (New-NvHoAck 5151 0 'unsure')) }
}-Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'on' { return (Invoke-NvHoOn $In $Name) }
        'handover' { return (Invoke-NvHoHandover $In $Name) }
        default { throw "handover: no kind '$($In.kind)'" }
    }
}
