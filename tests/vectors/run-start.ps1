# tests/vectors/run-start.ps1: native/vectors/run-start.json.
# The pre-run of a run:
# Start-ChatqJobRun (src/watcher.ps1), the real function, over a job and a
# world the case scripts. Read by native/crates/chatq-core/tests/run_start_vectors.rs,
# which gives chatq_core::runpre::plan the same inputs.
#
# Every function the start calls that has its own vector, or that touches a
# file or a process of this PC, is stood in for: its answer is the case's
# (input.ans) and its call is recorded, in order, with what it was given.
# Stood in for: Find-ChatqJob, Update-ChatqNewChatPath, Update-ChatqHeldTitle,
# Get-ChatqLastTurn, Read-ChatChunk, Reset-ChatqLostWorktree,
# Initialize-ChatqWorktree, Get-ChatShowHold, Get-ChatqLiveSessions,
# Test-ChatqAutoTerminal, Get-ChatqAutoHold, Resolve-ChatqLiveAction,
# Stop-ChatIdleProcess, Read-ChatqPrompt, Get-ChatqContinuePrompt,
# Sync-ChatqAttachments, Get-ChatqAttachments, Get-ChatqRunCarry,
# Get-ChatqConfig, Test-ChatqUserAway, Invoke-ChatqHandover, Test-ChatqAgyPresence
# (the lock it is given is recorded; Get-ChatqAgyLockPath runs for real), Complete-ChatqJob
# (recorded with whether the job is an `every` one: Add-ChatqRepeat is inside
# it), Set-ChatqJobState, Save-ChatqJob, Write-ChatqWatchLog,
# Save-ChatqWatchState, Write-ChatqBoard, Write-ChatRunState,
# Write-ChatqRunEnded, Test-ChatqPermitReady, New-ChatqPermitRun,
# New-ChatqRunLaunch, Send-ChatqAlert (into the alerts, not the calls) and
# Get-ChatqRunnerPid. Each that changes the job in memory (a path, a title, a
# state, the history) does so as the case's `set` says, or as the function
# does. Run for real: Get-ChatqLane, Test-ChatqFreshChat, Format-ChatqRunCarry,
# Format-ChatqUltracodeHeld, Get-ChatqPermitMode, Test-ChatqHandoverOn,
# Get-ChatqPromptStats, Get-ChatCwds, Get-ChatSlug, Set-ChatqJobDeferred,
# Undo-ChatqJobStart, Stop-ChatqCancelledStart, and every Test-Path over the
# case's own data/ (input.files makes them).
#
# input:
#   jobId        the id Start-ChatqJobRun is handed
#   job          what Find-ChatqJob answers the first time (null: no such job);
#                `again` is its state the second time ('gone': no job)
#   files        what the case's data/ holds: {path, dir} or {path, text}
#   staleCancel  a cancel file left behind by a crashed run
#   cancelAt     where a cancel appears: handover, stop (the idle stop) or away
#   handoverOff  $script:ChatHandoverOff
#   agyHome      $script:ChatAgyHome, where an Antigravity job's path is not a
#                brain\<id>\.system_generated\logs\transcript.jsonl (optional)
#   ans          every scripted answer; the generator's New-NvRpCase lists them
#
# %D% in a string is the case's data folder; %DJ% is it as JSON text holds it
# inside a string (a transcript chunk). The answer is
# {outcome (go, nogo, threw), calls, alerts, job (as the first Find-ChatqJob
# gave it, after), current (W's), cancelFileGone, plan}, the data folder %D%.
# plan, for a start that goes: the plan's own fields, its Ps (Kept) field by
# field, the launch as {out, stdin}, the permit as {runId, waitMinutes,
# timeoutMs}, the cancel path as its leaf.
#
# The world: Korea Standard Time, the clock at 2026-10-15T03:00:00Z. Get-
# ChatqLiveSessions is asked without -RegistryOnly here: the native
# start never asks `claude agents --json`, the one difference, and the
# stand-in records no switch.

$script:NvRpZone = 'Korea Standard Time'
$script:NvRpNow = '2026-10-15T03:00:00.0000000Z'
$script:NvRpSid = '6a6a6a6a-6a6a-4a6a-8a6a-6a6a6a6a6a6a'
$script:NvRpId = '20261015-120000-ab12'

function ConvertTo-NvRpLocal($Stamp) {
    # a stamp as the local DateTime a tool function takes
    if (-not $Stamp) { return $null }
    return [datetime]::Parse([string]$Stamp, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function Expand-NvRpData($In, [string]$Data) {
    # the input with its data folder in: %D% as a JSON string holds it, %DJ%
    # as the JSON text inside such a string does
    $t = ConvertTo-NvJson $In -Compress
    $j = ConvertTo-NvJson $Data -Compress
    $esc = $j.Substring(1, $j.Length - 2)
    $t = $t.Replace('%DJ%', $esc.Replace('\', '\\')).Replace('%D%', $esc)
    return (Read-NvJson ('{"v":' + $t + '}')).v
}

function Hide-NvRpData($Answer, [string]$Data) {
    $t = ConvertTo-NvJson $Answer -Compress
    $j = ConvertTo-NvJson $Data -Compress
    $t = $t.Replace($j.Substring(1, $j.Length - 2), '%D%')
    return (Read-NvJson ('{"v":' + $t + '}')).v
}

function Copy-NvRpJob($Job) {
    # Find-ChatqJob reads a new object from the file each time
    if ($null -eq $Job) { return $null }
    $o = [ordered]@{}
    foreach ($p in $Job.PSObject.Properties) { $o[$p.Name] = $p.Value }
    return [pscustomobject]$o
}

function Get-NvRpView($Obj) {
    # an object as an ordered table, for the answer
    if ($null -eq $Obj) { return $null }
    $o = [ordered]@{}
    foreach ($p in $Obj.PSObject.Properties) { $o[$p.Name] = $p.Value }
    return $o
}

function Get-NvRpPids($List) {
    # , keeps a list of none a list: a function's output is unrolled
    return , [int[]]@(@($List) | Where-Object { $null -ne $_ } | ForEach-Object { [int]$_.Pid })
}

function Get-NvRpRunView($Run) {
    return [ordered]@{
        hostPids = [int[]]@($Run.HostPids); oldProcess = [string]$Run.OldProcess; away = $Run.Away
        beside = $Run.Beside; handoverId = $Run.HandoverId; tabClosed = [bool]$Run.TabClosed
    }
}

function Write-NvRpCancel {
    $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
    [IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir "$($script:NvRpId).cancel"), '', $script:NvUtf8)
}

function Invoke-NvRpStart($In, [string]$Case) {
    $rpData = Enter-NvData $Case
    if ($rpData -match "['\u2018\u2019\u201a\u201b]") { throw "the run-start vector needs a data folder with no single quote: $rpData" }
    $In = Expand-NvRpData $In $rpData
    $rpA = $In.ans
    $rpCalls = [System.Collections.Generic.List[object]]::new()
    $rpAlerts = [System.Collections.Generic.List[object]]::new()
    $rpSeen = @{ Finds = 0; Job = $null }
    function Add-NvRpCall($Call) { $rpCalls.Add($Call) }
    function Set-NvRpFields($Job, $Set) {
        if ($null -eq $Set) { return }
        foreach ($p in $Set.PSObject.Properties) { Set-ChatqProp $Job $p.Name $p.Value }
    }
    function Get-NvRpEntries($List) {
        return @($List | ForEach-Object { [pscustomobject]@{ Pid = [int]$_.Pid; SessionId = [string]$_.SessionId; Kind = [string]$_.Kind } })
    }
    function Get-NvRpJudged($J) {
        return [pscustomobject]@{ OldProcess = [string]$J.old; Stopped = [int[]]@($J.stopped | ForEach-Object { [int]$_ }); HostPids = [int[]]@($J.hostPids | ForEach-Object { [int]$_ }); Terminal = [bool]$J.terminal }
    }
    function Find-ChatqJob {
        param([string]$Ref, [object[]]$Jobs, [switch]$Exact)
        Add-NvRpCall ([ordered]@{ call = 'Find-ChatqJob'; ref = $Ref; exact = [bool]$Exact })
        $rpSeen.Finds++
        if ($rpSeen.Finds -eq 1) {
            $rpSeen.Job = Copy-NvRpJob $In.job
            return $rpSeen.Job
        }
        if ($null -eq $In.job -or [string]$In.again -eq 'gone') { return $null }
        $j = Copy-NvRpJob $In.job
        $j.state = [string]$In.again
        return $j
    }
    function Update-ChatqNewChatPath {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'Update-ChatqNewChatPath'; jobId = [string]$Job.id })
        Set-NvRpFields $Job $rpA.newPath
    }
    function Update-ChatqHeldTitle {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'Update-ChatqHeldTitle'; jobId = [string]$Job.id })
        Set-NvRpFields $Job $rpA.heldTitle
    }
    function Get-ChatqLastTurn {
        param($Path)
        Add-NvRpCall ([ordered]@{ call = 'Get-ChatqLastTurn'; path = [string]$Path })
        if ($rpA.lastTurnThrows) { throw 'the transcript cannot be read' }
        if ($null -eq $rpA.lastTurn) { return $null }
        return [pscustomobject]@{ Limit = [bool]$rpA.lastTurn.limit; Overloaded = [bool]$rpA.lastTurn.overloaded; Uuid = [string]$rpA.lastTurn.uuid }
    }
    function Read-ChatChunk {
        param($Path, $Size)
        Add-NvRpCall ([ordered]@{ call = 'Read-ChatChunk'; path = [string]$Path; size = [int64]$Size })
        if ($null -eq $rpA.chunk) { return $null }
        return [pscustomobject]@{ Head = [string]$rpA.chunk.head; Tail = [string]$rpA.chunk.tail; Split = [bool]$rpA.chunk.split }
    }
    function Reset-ChatqLostWorktree {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'Reset-ChatqLostWorktree'; jobId = [string]$Job.id })
        if ($rpA.resetWt.throws) { throw 'the worktree cannot be reset' }
        Set-NvRpFields $Job $rpA.resetWt.set
        return [bool]$rpA.resetWt.reset
    }
    function Initialize-ChatqWorktree {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'Initialize-ChatqWorktree'; jobId = [string]$Job.id })
        if ($rpA.initWt.throws) { throw 'the worktree cannot be made' }
        Set-NvRpFields $Job $rpA.initWt.set
        return [pscustomobject]@{ Error = $rpA.initWt.error; Made = [bool]$rpA.initWt.made; Branch = $rpA.initWt.branch; Path = $rpA.initWt.path }
    }
    function Get-ChatShowHold {
        param($Sid, $Now)
        Add-NvRpCall ([ordered]@{ call = 'Get-ChatShowHold'; sid = [string]$Sid })
        return (ConvertTo-NvRpLocal $rpA.showHold)
    }
    function Get-ChatqLiveSessions {
        param($ConfigHome, [switch]$RegistryOnly)
        Add-NvRpCall ([ordered]@{ call = 'Get-ChatqLiveSessions'; home = [string]$ConfigHome })
        if ($rpA.liveThrows) { throw 'the registry cannot be read' }
        return (Get-NvRpEntries $rpA.live)
    }
    function Test-ChatqAutoTerminal {
        param($Job, $Live)
        Add-NvRpCall ([ordered]@{ call = 'Test-ChatqAutoTerminal'; jobId = [string]$Job.id; live = (Get-NvRpPids $Live) })
        return [bool]$rpA.autoTerminal
    }
    function Get-ChatqAutoHold {
        param($Job, $Live, $Now)
        Add-NvRpCall ([ordered]@{ call = 'Get-ChatqAutoHold'; jobId = [string]$Job.id; live = (Get-NvRpPids $Live) })
        return (ConvertTo-NvRpLocal $rpA.autoHold)
    }
    function Resolve-ChatqLiveAction {
        param($Job, $Live)
        Add-NvRpCall ([ordered]@{ call = 'Resolve-ChatqLiveAction'; jobId = [string]$Job.id; live = (Get-NvRpPids $Live) })
        $a = $rpA.action
        $r = @{ Action = [string]$a.action; Live = (Get-NvRpEntries $a.live); Beside = $(if ($a.beside) { 'background' } else { $null }) }
        if ($a.background) {
            $r['Why'] = 'background'; $r['Since'] = (ConvertTo-NvRpLocal $a.background.since)
            $r['Note'] = $a.background.note; $r['ShellOnly'] = [bool]$a.background.shellOnly
        }
        return $r
    }
    function Stop-ChatIdleProcess {
        param($SessionId, $Transcript, $ConfigDir, $Live, [switch]$JudgeOnly)
        Add-NvRpCall ([ordered]@{ call = 'Stop-ChatIdleProcess'; judgeOnly = [bool]$JudgeOnly; sid = [string]$SessionId; transcript = [string]$Transcript; home = [string]$ConfigDir; live = (Get-NvRpPids $Live) })
        if ($JudgeOnly) {
            if ($rpA.judgeThrows) { throw 'the process table cannot be read' }
            return (Get-NvRpJudged $rpA.judge)
        }
        if ($rpA.stopThrows) { throw 'the process cannot be ended' }
        if ([string]$In.cancelAt -eq 'stop') { Write-NvRpCancel }
        return (Get-NvRpJudged $rpA.stop)
    }
    function Read-ChatqPrompt {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'Read-ChatqPrompt'; jobId = [string]$Job.id })
        return $rpA.prompt
    }
    function Get-ChatqContinuePrompt {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'Get-ChatqContinuePrompt'; jobId = [string]$Job.id })
        return [pscustomobject]@{ Text = [string]$rpA.cont.text; NoteAt = (ConvertTo-NvRpLocal $rpA.cont.noteAt) }
    }
    function Sync-ChatqAttachments {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'Sync-ChatqAttachments'; jobId = [string]$Job.id })
        return @($rpA.syncFailed)
    }
    function Get-ChatqAttachments {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'Get-ChatqAttachments'; jobId = [string]$Job.id })
        return @($rpA.attachments)
    }
    function Get-ChatqRunCarry {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'Get-ChatqRunCarry'; jobId = [string]$Job.id })
        $c = $rpA.carry
        return [pscustomobject]@{ Ultracode = [bool]$c.ultracode; Effort = $c.effort; UltracodeHeld = $c.held; HeldBy = $c.heldBy; RuleIn = $c.ruleIn }
    }
    function Get-ChatqConfig {
        Add-NvRpCall ([ordered]@{ call = 'Get-ChatqConfig' })
        return $rpA.config
    }
    function Test-ChatqUserAway {
        param($Cfg)
        Add-NvRpCall ([ordered]@{ call = 'Test-ChatqUserAway' })
        if ([string]$rpA.away -eq 'throws') { throw 'the idle clock cannot be read' }
        if ([string]$In.cancelAt -eq 'away') { Write-NvRpCancel }
        return [bool]$rpA.away
    }
    function Invoke-ChatqHandover {
        param($Job, $Act, $Run)
        Add-NvRpCall ([ordered]@{ call = 'Invoke-ChatqHandover'; jobId = [string]$Job.id; action = [string]$Act.Action; live = (Get-NvRpPids $Act.Live); hostPids = [int[]]@($Run.HostPids) })
        $h = $rpA.handover
        if ($h.throws) { throw 'the window cannot be asked' }
        if ($h.run) {
            if ($null -ne $h.run.handoverId) { $Run.HandoverId = [string]$h.run.handoverId }
            if ($h.run.tabClosed) { $Run.TabClosed = $true }
        }
        if ([string]$In.cancelAt -eq 'handover') { Write-NvRpCancel }
        switch ([string]$h.result) {
            'in-use' { return @{ Result = 'in-use'; Act = @{ Action = 'defer'; Why = 'in-use' }; Closed = $false } }
            'turn' { return @{ Result = 'in-use'; Act = @{ Action = 'defer'; Why = 'turn' }; Closed = $false } }
            'defer' {
                $d = @{ Action = 'defer'; Live = (Get-NvRpEntries $h.live) }
                if ($h.background) {
                    $d['Why'] = 'background'; $d['Since'] = (ConvertTo-NvRpLocal $h.background.since)
                    $d['Note'] = $h.background.note; $d['ShellOnly'] = [bool]$h.background.shellOnly
                }
                return @{ Result = 'defer'; Act = $d; Live = (Get-NvRpEntries $h.live); Closed = $false }
            }
            'left' {
                $r = @{ Result = 'left'; Closed = $true }
                if ($null -ne $h.live) { $r['Live'] = (Get-NvRpEntries $h.live) }
                return $r
            }
            default { return @{ Result = 'beside'; Beside = [string]$h.beside; Live = (Get-NvRpEntries $h.live); Closed = $false } }
        }
    }
    function Complete-ChatqJob {
        param($Job, [string]$State, $Result, [string]$Why, [switch]$Existing)
        Add-NvRpCall ([ordered]@{ call = 'Complete-ChatqJob'; state = $State; result = (Get-NvRpView $Result); why = $Why; existing = [bool]$Existing; every = [bool](Get-ChatField $Job 'every') })
        $Job.state = $State
        return [bool]$rpA.completed
    }
    function Set-ChatqJobState {
        param($Job, [string]$State, [string]$Why, [switch]$Existing)
        Add-NvRpCall ([ordered]@{ call = 'Set-ChatqJobState'; state = $State; why = $Why; existing = [bool]$Existing })
        $Job.state = $State
        $Job.history = @(@($Job.history) + [pscustomobject]@{ at = (Get-ChatqStamp); state = $State; why = $Why })
        if ($Existing) { return [bool]$rpA.moved }
    }
    function Save-ChatqJob {
        param($Job, [switch]$Existing)
        Add-NvRpCall ([ordered]@{ call = 'Save-ChatqJob'; existing = [bool]$Existing })
        if ($Existing) { return [bool]$rpA.saved }
    }
    function Write-ChatqWatchLog {
        param([string]$Text)
        Add-NvRpCall ([ordered]@{ call = 'Write-ChatqWatchLog'; text = $Text })
    }
    function Save-ChatqWatchState { param($W) Add-NvRpCall ([ordered]@{ call = 'Save-ChatqWatchState' }) }
    function Write-ChatqBoard { Add-NvRpCall ([ordered]@{ call = 'Write-ChatqBoard' }) }
    function Write-ChatRunState {
        param($Job, [string]$Phase, [hashtable]$Run = @{})
        Add-NvRpCall ([ordered]@{ call = 'Write-ChatRunState'; phase = $Phase; jobId = [string]$Job.id; hostPids = [int[]]@($Run.HostPids | Where-Object { $_ }); oldProcess = [string]$Run.OldProcess; away = $Run.Away; beside = $Run.Beside })
        return 'hid-1'
    }
    function Write-ChatqRunEnded {
        param($Job, [hashtable]$Run)
        Add-NvRpCall ([ordered]@{ call = 'Write-ChatqRunEnded'; jobId = [string]$Job.id; state = [string]$Job.state; run = (Get-NvRpRunView $Run) })
    }
    function Test-ChatqPermitReady {
        param($Config, $Job)
        Add-NvRpCall ([ordered]@{ call = 'Test-ChatqPermitReady'; jobId = [string]$Job.id })
        if ([string]$rpA.permitReady -eq 'throws') { throw 'the permit settings cannot be read' }
        return [pscustomobject]@{ Ok = [bool]$rpA.permitReady }
    }
    function New-ChatqPermitRun {
        param($Job)
        Add-NvRpCall ([ordered]@{ call = 'New-ChatqPermitRun'; jobId = [string]$Job.id })
        if ($rpA.permitNewThrows) { throw 'the permit folder cannot be made' }
        Set-ChatqProp $Job 'permitRunId' ([string]$rpA.permitRun.runId)
        return [pscustomobject]@{ RunId = [string]$rpA.permitRun.runId; WaitMinutes = [int]$rpA.permitRun.waitMinutes; TimeoutMs = [int64]$rpA.permitRun.timeoutMs }
    }
    function New-ChatqRunLaunch {
        param($Job, $Prompt, $Files, $Permit, $Carry)
        Add-NvRpCall ([ordered]@{ call = 'New-ChatqRunLaunch'; jobId = [string]$Job.id; prompt = [string]$Prompt; files = [string[]]@($Files); permit = $(if ($Permit) { [string]$Permit.RunId } else { $null }); ultracode = [bool]$Carry.Ultracode; effort = $Carry.Effort })
        if ($rpA.launchThrows) { throw 'the launch cannot be made' }
        return [pscustomobject]@{ Out = $(if ($rpA.launch.out) { [pscustomobject]@{ kind = 'failed'; reason = 'no CLI' } } else { $null }); StdIn = [string]$rpA.launch.stdin }
    }
    function Send-ChatqAlert {
        param([string]$AlertEvent, [string]$Text, [int]$Priority = 0, [switch]$Loud, $Job)
        $rpAlerts.Add([ordered]@{ event = $AlertEvent; text = $Text; priority = $Priority; loud = [bool]$Loud })
    }
    function Get-ChatqRunnerPid { return [int]$rpA.runnerPid }
    function Test-ChatqAgyPresence {
        param([string]$Lock)
        Add-NvRpCall ([ordered]@{ call = 'Test-ChatqAgyPresence'; lock = $Lock })
        # free where a case says nothing: only the cases of an Antigravity job read it
        if (Get-NvHas $rpA 'agyPresence') { return [string]$rpA.agyPresence }
        return 'free'
    }
    function Get-ChatAgyHub {
        param([string]$AgyHome, $StartOf)
        # a call is recorded only for a case that scripts the answer: the older
        # cases read an antigravity path with a leaf of their own, and no hub runs
        if (-not (Get-NvHas $rpA 'agyHub')) { return $null }
        Add-NvRpCall ([ordered]@{ call = 'Get-ChatAgyHub'; home = $AgyHome })
        return [pscustomobject]@{ Port = [int]$rpA.agyHub.port; Pid = 1; File = 'hub.json' }
    }

    # the case's data/
    $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
    foreach ($f in @($In.files)) {
        if ($f.dir) { $null = New-Item -ItemType Directory -Path ([string]$f.path) -Force }
        else {
            $null = New-Item -ItemType Directory -Path (Split-Path -Parent ([string]$f.path)) -Force
            [IO.File]::WriteAllText([string]$f.path, [string]$f.text, $script:NvUtf8)
        }
    }
    if ($In.staleCancel) { Write-NvRpCancel }
    $rpW = @{ current = $null }
    $rpWasOff = $script:ChatHandoverOff
    $script:ChatHandoverOff = [bool]$In.handoverOff
    $script:NvRpGot = $null
    $script:NvRpThrew = $false
    $rpWasHome = $script:ChatAgyHome
    if (Get-NvHas $In 'agyHome') { $script:ChatAgyHome = [string]$In.agyHome }
    try {
        Use-NvTimeZone $script:NvRpZone {
            Use-NvClock $script:NvRpNow {
                try { $script:NvRpGot = Start-ChatqJobRun $rpW ([pscustomobject]@{ id = [string]$In.jobId }) }
                catch { $script:NvRpThrew = $true }
            }
        }
    }
    finally { $script:ChatHandoverOff = $rpWasOff; $script:ChatAgyHome = $rpWasHome }
    $rpGot = $script:NvRpGot
    $rpPlan = $null
    if ($rpGot) {
        $ps = $rpGot.Ps
        $rpPlan = [ordered]@{
            id = [string]$rpGot.Id; seq = [string]$rpGot.Seq; title = [string]$rpGot.Title; provider = ([string]$rpGot.Provider).ToLowerInvariant(); lane = [string]$rpGot.Lane
            launch = [ordered]@{ out = [bool]$rpGot.Launch.Out; stdin = [string]$rpGot.Launch.StdIn }
            permit = $(if ($rpGot.Permit) { [ordered]@{ runId = [string]$rpGot.Permit.RunId; waitMinutes = [int]$rpGot.Permit.WaitMinutes; timeoutMs = [int64]$rpGot.Permit.TimeoutMs } } else { $null })
            cancel = (Split-Path -Leaf ([string]$rpGot.Cancel))
            started = [ordered]@{ keepOut = [string]$rpGot.Started.KeepOut; what = [string]$rpGot.Started.What }
            kept = [ordered]@{
                sendsContinue = [bool]$ps.SendsContinue; fresh = [bool]$ps.Fresh
                act = [ordered]@{ action = [string]$ps.Act.Action; beside = $ps.Act.Beside }
                wasLive = [bool]$ps.WasLive; stale = [bool]$ps.Stale; run = (Get-NvRpRunView $ps.Run)
                runStart = $ps.RunStart.ToUniversalTime().ToString('o'); runLen = $ps.RunLen; prompt = [string]$ps.Prompt
                carry = [ordered]@{ ultracode = [bool]$ps.Carry.Ultracode; effort = $ps.Carry.Effort; held = $ps.Carry.UltracodeHeld; heldBy = $ps.Carry.HeldBy; ruleIn = $ps.Carry.RuleIn }
            }
        }
    }
    $rpOutcome = if ($script:NvRpThrew) { 'threw' } elseif ($rpGot) { 'go' } else { 'nogo' }
    $rpAnswer = [ordered]@{
        outcome = $rpOutcome; calls = @($rpCalls); alerts = @($rpAlerts)
        # the job a throw left half-changed is nobody's: nothing reads it
        job = $(if ($script:NvRpThrew) { $null } else { Get-NvRpView $rpSeen.Job }); current = $rpW.current
        cancelFileGone = (-not (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir "$($script:NvRpId).cancel")))
        plan = $rpPlan
    }
    return (Hide-NvRpData $rpAnswer $rpData)
}

function New-NvRpJob($More) {
    $j = [ordered]@{
        id = $script:NvRpId; seq = 7; kind = 'prompt'; provider = 'claude'; title = 'Fix the build'; state = 'queued'
        sessionId = $script:NvRpSid; cwd = '%D%\work'; path = '%D%\proj\chat.jsonl'; group = 'proj'; home = $null
        attempts = 0; history = @(); startedAt = $null; deferUntil = $null; deferredSince = $null; retryAt = $null
        deferWhy = $null; deferSince = $null; deferNote = $null; deferTries = $null; ultracode = $null; effort = $null; runnerPid = $null
    }
    if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
    return $j
}

function New-NvRpAns($More) {
    $a = [ordered]@{
        newPath = $null; heldTitle = $null
        lastTurn = [ordered]@{ limit = $true; overloaded = $false; uuid = 'u-last' }; lastTurnThrows = $false
        chunk = $null; resetWt = [ordered]@{ reset = $false; set = $null; throws = $false }
        initWt = [ordered]@{ error = $null; made = $true; branch = 'chatq/7-fix'; path = '%D%\wt'; set = $null; throws = $false }
        showHold = $null; live = @(); liveThrows = $false; autoTerminal = $false; autoHold = $null
        action = [ordered]@{ action = 'run'; beside = $false; background = $null; live = @() }
        judge = [ordered]@{ old = 'live'; hostPids = @(4242); stopped = @(); terminal = $false }; judgeThrows = $false
        stop = [ordered]@{ old = 'ended'; hostPids = @(4242); stopped = @(2101); terminal = $false }; stopThrows = $false
        prompt = 'Do the thing'; cont = [ordered]@{ text = 'continue'; noteAt = $null }
        syncFailed = @(); attachments = @()
        carry = [ordered]@{ ultracode = $false; effort = $null; held = $null; heldBy = $null; ruleIn = $null }
        config = [ordered]@{ other = 1 }; away = $false
        handover = [ordered]@{ result = 'left'; beside = $null; live = $null; background = $null; run = $null; throws = $false }
        saved = $true; moved = $true; completed = $true
        permitReady = $false; permitRun = [ordered]@{ runId = 'rid-1'; waitMinutes = 10; timeoutMs = 780000 }; permitNewThrows = $false
        launch = [ordered]@{ stdin = 'Do the thing'; out = $false }; launchThrows = $false; runnerPid = 4321
    }
    if ($More) { foreach ($k in @($More.Keys)) { $a[$k] = $More[$k] } }
    return $a
}

function New-NvRpCase([string]$Name, $Job = $null, $Ans = $null, $More = $null) {
    # Job: fields over the default job ($null for a job that is not there);
    # Ans: answers over the default ones; More: any other input key
    $files = @(
        [ordered]@{ path = '%D%\work'; dir = $true }
        [ordered]@{ path = '%D%\proj'; dir = $true }
        [ordered]@{ path = '%D%\proj\chat.jsonl'; text = '{"cwd":"x"}' }
    )
    $in = [ordered]@{
        jobId = $script:NvRpId; job = $(if ($Job -is [string]) { $null } else { New-NvRpJob $Job }); again = 'queued'
        files = $files; staleCancel = $false; cancelAt = $null; handoverOff = $false; ans = (New-NvRpAns $Ans)
    }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvRpEntry([int]$Pid1, $Sid = $script:NvRpSid, $Kind = 'interactive') {
    return [ordered]@{ Pid = $Pid1; SessionId = $Sid; Kind = $Kind }
}

function Get-NvRpStamp([double]$Seconds = 0) {
    $t = [datetime]::Parse($script:NvRpNow, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    return $t.AddTicks([long]($Seconds * 10000000)).ToString('o')
}

Register-NvVector -Name 'run-start' -About 'The pre-run of a run: Start-ChatqJobRun (src/watcher.ps1) over a job and a world the case scripts. input: jobId, job (what Find-ChatqJob answers first; null for none), again (its state the second time, or gone), files (the case''s data/: {path, dir} or {path, text}), staleCancel, cancelAt (handover, stop, away), handoverOff, agyHome (optional: the Antigravity home a job whose path is no brain transcript has its lock under), ans (every scripted answer, agyPresence among them where a case has one: free, held or unsure: the leaves stood in for, each recorded in order with what it was given; Get-ChatqLane, Test-ChatqFreshChat, Set-ChatqJobDeferred, Undo-ChatqJobStart, Stop-ChatqCancelledStart and the carry''s words run for real); %D% is the data folder, %DJ% as JSON text holds it -> {outcome (go, nogo, threw), calls, alerts, job, current, cancelFileGone, plan {id, seq, title, provider, lane, launch {out, stdin}, permit {runId, waitMinutes, timeoutMs}, cancel, started {keepOut, what}, kept {sendsContinue, fresh, act, wasLive, stale, run, runStart, runLen, prompt, carry}}}. The zone is Korea Standard Time, the clock 2026-10-15T03:00:00Z. Rust: runpre' -Cases {
    $hr = 3600
    $e1 = New-NvRpEntry 2101
    # --- the job as it is now ---------------------------------------------------
    New-NvRpCase 'a plain prompt goes' @{} $null
    New-NvRpCase 'no such job' 'none' $null
    New-NvRpCase 'a job that is running is not started' @{ state = 'running' }
    New-NvRpCase 'a job that is done is not started' @{ state = 'done' }
    New-NvRpCase 'a state in capitals is queued' @{ state = 'Queued' }
    # --- a chat that is gone ----------------------------------------------------
    $noChat = @(@{ path = '%D%\work'; dir = $true })
    New-NvRpCase 'the chat is gone, an auto job: skipped, no alert' @{ auto = $true } $null @{ files = $noChat }
    New-NvRpCase 'the chat is gone, an auto job that is gone meanwhile' @{ auto = $true } @{ completed = $false } @{ files = $noChat }
    New-NvRpCase 'the chat is gone: failed, an alert' @{} $null @{ files = $noChat }
    New-NvRpCase 'the chat is gone, the job gone meanwhile: no alert' @{} @{ completed = $false } @{ files = $noChat }
    New-NvRpCase 'the chat is gone, an every job' @{ every = '1h' } $null @{ files = $noChat }
    New-NvRpCase 'no transcript path at all' @{ path = $null }
    New-NvRpCase 'a continue into a chat that is gone' @{ kind = 'continue' } $null @{ files = $noChat }
    New-NvRpCase 'a title with markup in the chat gone alert' @{ title = 'A <b> & ''c''' } $null @{ files = $noChat }
    # --- the chat has moved on --------------------------------------------------
    New-NvRpCase 'a continue into a chat stopped at its limit goes' @{ kind = 'continue' } @{ lastTurn = [ordered]@{ limit = $true; overloaded = $false; uuid = 'u1' } }
    New-NvRpCase 'a continue into a chat stopped by a 529 goes' @{ kind = 'continue' } @{ lastTurn = [ordered]@{ limit = $false; overloaded = $true; uuid = 'u1' } }
    New-NvRpCase 'a continue into a chat that went on: skipped' @{ kind = 'continue' } @{ lastTurn = [ordered]@{ limit = $false; overloaded = $false; uuid = 'u1' } }
    New-NvRpCase 'a continue in capitals into a chat that went on' @{ kind = 'CONTINUE' } @{ lastTurn = [ordered]@{ limit = $false; overloaded = $false; uuid = 'u1' } }
    New-NvRpCase 'a continue into a chat that went on, the job gone meanwhile' @{ kind = 'continue' } @{ completed = $false; lastTurn = [ordered]@{ limit = $false; overloaded = $false; uuid = 'u1' } }
    New-NvRpCase 'a continue with no last turn goes' @{ kind = 'continue' } @{ lastTurn = $null }
    New-NvRpCase 'a prompt into a chat that went on goes' @{} @{ lastTurn = [ordered]@{ limit = $false; overloaded = $false; uuid = 'u1' } }
    New-NvRpCase 'a requeue as a continue, the chat went on, by auto-continue: skipped' ([ordered]@{ retryAs = 'continue'; autoContinue = $true }) @{ lastTurn = [ordered]@{ limit = $false; overloaded = $false; uuid = 'u1' } }
    New-NvRpCase 'a requeue as a continue you asked for goes' @{ retryAs = 'continue' } @{ lastTurn = [ordered]@{ limit = $false; overloaded = $false; uuid = 'u1' } }
    New-NvRpCase 'a requeue as a continue in capitals' ([ordered]@{ retryAs = 'Continue'; autoContinue = 'yes' }) @{ lastTurn = [ordered]@{ limit = $false; overloaded = $false; uuid = 'u1' } }
    New-NvRpCase 'the last turn cannot be read: thrown, no ended' @{} @{ lastTurnThrows = $true }
    # the restart's cut-off
    New-NvRpCase 'a restart continue, the chat went on after it: skipped' @{ kind = 'continue'; restartUuid = 'u-old' } @{ lastTurn = [ordered]@{ limit = $true; overloaded = $false; uuid = 'u-new' } }
    New-NvRpCase 'a restart continue, the chat is where it was left' @{ kind = 'continue'; restartUuid = 'u-old' } @{ lastTurn = [ordered]@{ limit = $true; overloaded = $false; uuid = 'U-OLD' } }
    New-NvRpCase 'a restart continue, after its first try' @{ kind = 'continue'; restartUuid = 'u-old'; attempts = 1 } @{ lastTurn = [ordered]@{ limit = $true; overloaded = $false; uuid = 'u-new' } }
    New-NvRpCase 'a restart continue, attempts as text 0' @{ kind = 'continue'; restartUuid = 'u-old'; attempts = '0' } @{ lastTurn = [ordered]@{ limit = $true; overloaded = $false; uuid = 'u-new' } }
    New-NvRpCase 'a restart continue, no uuid in the last turn' @{ kind = 'continue'; restartUuid = 'u-old' } @{ lastTurn = [ordered]@{ limit = $true; overloaded = $false; uuid = '' } }
    New-NvRpCase 'a restart continue, no last turn' @{ kind = 'continue'; restartUuid = 'u-old' } @{ lastTurn = $null }
    New-NvRpCase 'a restart continue, the job gone meanwhile' @{ kind = 'continue'; restartUuid = 'u-old' } @{ completed = $false; lastTurn = [ordered]@{ limit = $true; overloaded = $false; uuid = 'u-new' } }
    New-NvRpCase 'a restart uuid on a prompt: the same check' @{ restartUuid = 'u-old' } @{ lastTurn = [ordered]@{ limit = $false; overloaded = $false; uuid = 'u-new' } }
    # --- a codex job and a new chat ---------------------------------------------
    New-NvRpCase 'a codex job asks no chat of Claude' @{ provider = 'codex'; path = $null } $null @{ files = $noChat }
    New-NvRpCase 'a codex job, capitals' @{ provider = 'Codex'; path = $null } @{ launch = [ordered]@{ stdin = 'A codex prompt'; out = $false } } @{ files = $noChat }
    New-NvRpCase 'a provider in capitals is claude' @{ provider = 'Claude' }
    New-NvRpCase 'a new chat, nothing made yet' @{ kind = 'new'; sessionId = $null } $null @{ files = $noChat }
    New-NvRpCase 'a new chat whose path the chat now has' @{ kind = 'new'; path = '%D%\none\chat.jsonl' } @{ newPath = [ordered]@{ path = '%D%\proj\chat.jsonl'; group = 'proj' } } @{ files = @(@{ path = '%D%\work'; dir = $true }, @{ path = '%D%\proj\chat.jsonl'; text = 'x' }) }
    New-NvRpCase 'a new chat that is to be continued, its transcript gone' @{ kind = 'new'; retryAs = 'continue'; path = '%D%\none\chat.jsonl' } $null @{ files = $noChat }
    New-NvRpCase 'a new chat, a held title' @{ kind = 'new'; title = 'Old' } @{ heldTitle = [ordered]@{ title = 'The held title'; titleHeld = $true } } @{ files = $noChat }
    # --- the worktree of a new chat ---------------------------------------------
    $newWt = @{ kind = 'new'; worktree = $true; cwd = '%D%\wt'; path = '%D%\wt\chat.jsonl' }
    New-NvRpCase 'a new chat in a worktree, made' $newWt @{ initWt = [ordered]@{ error = $null; made = $true; branch = 'chatq/7-fix'; path = '%D%\wt'; set = $null; throws = $false } } @{ files = @(@{ path = '%D%\wt'; dir = $true }) }
    New-NvRpCase 'a new chat in a worktree, reused' $newWt @{ initWt = [ordered]@{ error = $null; made = $false; branch = 'chatq/7-fix'; path = '%D%\wt'; set = $null; throws = $false } } @{ files = @(@{ path = '%D%\wt'; dir = $true }) }
    New-NvRpCase 'a new chat in a worktree whose folder was gone: taken back, made again' $newWt @{ resetWt = [ordered]@{ reset = $true; set = [ordered]@{ cwd = '%D%\work' }; throws = $false } } @{ files = @(@{ path = '%D%\work'; dir = $true }) }
    New-NvRpCase 'a worktree that cannot be made: failed, an alert' $newWt @{ initWt = [ordered]@{ error = 'not a git folder'; made = $false; branch = $null; path = $null; set = $null; throws = $false } } @{ files = @(@{ path = '%D%\wt'; dir = $true }) }
    New-NvRpCase 'a worktree that cannot be made, the job gone meanwhile' $newWt @{ completed = $false; initWt = [ordered]@{ error = 'not a git folder'; made = $false; branch = $null; path = $null; set = $null; throws = $false } } @{ files = @(@{ path = '%D%\wt'; dir = $true }) }
    New-NvRpCase 'a worktree that throws: no ended before the save' $newWt @{ initWt = [ordered]@{ error = $null; made = $false; branch = $null; path = $null; set = $null; throws = $true } } @{ files = @(@{ path = '%D%\wt'; dir = $true }) }
    New-NvRpCase 'a worktree reset that throws' $newWt @{ resetWt = [ordered]@{ reset = $false; set = $null; throws = $true } } @{ files = @(@{ path = '%D%\wt'; dir = $true }) }
    New-NvRpCase 'a worktree job that is not new asks nothing of it' @{ worktree = $true }
    New-NvRpCase 'the worktree made takes its folder for the job' $newWt @{ initWt = [ordered]@{ error = $null; made = $true; branch = 'chatq/7-fix'; path = '%D%\wt'; set = [ordered]@{ group = 'wt' }; throws = $false } } @{ files = @(@{ path = '%D%\wt'; dir = $true }) }
    # --- the folder is gone -----------------------------------------------------
    $noWork = @(@{ path = '%D%\proj'; dir = $true }, @{ path = '%D%\proj\chat.jsonl'; text = 'x' })
    New-NvRpCase 'the folder is gone: failed, a loud alert' @{} $null @{ files = $noWork }
    New-NvRpCase 'the folder is gone, the job gone meanwhile' @{} @{ completed = $false } @{ files = $noWork }
    New-NvRpCase 'no folder in the job' @{ cwd = $null } $null @{ files = $noWork }
    New-NvRpCase 'an empty folder in the job' @{ cwd = '' } $null @{ files = $noWork }
    New-NvRpCase 'the folder is gone, no chunk to read' @{} @{ chunk = $null } @{ files = $noWork }
    New-NvRpCase 'the folder is gone, the chat works in another that is there' @{} @{ chunk = [ordered]@{ head = '{"cwd":"%DJ%\\moved"}'; tail = ''; split = $false } } @{ files = @(@{ path = '%D%\proj'; dir = $true }, @{ path = '%D%\proj\chat.jsonl'; text = 'x' }, @{ path = '%D%\moved'; dir = $true }) }
    New-NvRpCase 'the folder is gone, the cwd it names is gone too' @{} @{ chunk = [ordered]@{ head = '{"cwd":"%DJ%\\nowhere"}'; tail = ''; split = $false } } @{ files = $noWork }
    New-NvRpCase 'the folder is gone, the chat names the job''s own folder only' @{} @{ chunk = [ordered]@{ head = '{"cwd":"%DJ%\\work"}'; tail = ''; split = $false } } @{ files = $noWork }
    New-NvRpCase 'the folder is gone, two moves: the one of the chat''s own slug' @{ path = '%D%\proj\chat.jsonl' } @{ chunk = [ordered]@{ head = '{"cwd":"%DJ%\\other"}'; tail = '{"cwd":"%DJ%\\proj"}'; split = $true } } @{ files = @(@{ path = '%D%\proj'; dir = $true }, @{ path = '%D%\proj\chat.jsonl'; text = 'x' }, @{ path = '%D%\other'; dir = $true }) }
    New-NvRpCase 'the folder is gone, two moves, none of the slug: the last' @{} @{ chunk = [ordered]@{ head = '{"cwd":"%DJ%\\one"}'; tail = '{"cwd":"%DJ%\\two"}'; split = $true } } @{ files = @(@{ path = '%D%\proj'; dir = $true }, @{ path = '%D%\proj\chat.jsonl'; text = 'x' }, @{ path = '%D%\one'; dir = $true }, @{ path = '%D%\two'; dir = $true }) }
    New-NvRpCase 'the folder is gone, a codex job with no transcript' @{ provider = 'codex'; path = $null } $null @{ files = @(@{ path = '%D%\proj'; dir = $true }) }
    New-NvRpCase 'the folder is gone, an every job' @{ every = '1h' } $null @{ files = $noWork }
    New-NvRpCase 'the folder is gone, a title with markup' @{ title = 'A <b> & ''c''' } $null @{ files = $noWork }
    New-NvRpCase 'the folder is gone, a folder of Hangul' @{ cwd = '%D%\' + (U '\uc791\uc5c5') } $null @{ files = $noWork }
    # --- a window shows the chat ------------------------------------------------
    New-NvRpCase 'a window is showing the chat: held back' @{} @{ showHold = (Get-NvRpStamp 30) }
    New-NvRpCase 'a window is showing the chat, what it waited for is cleared' @{ deferWhy = 'busy'; deferSince = (Get-NvRpStamp -600); deferNote = 'x'; deferTries = 2 } @{ showHold = (Get-NvRpStamp 30) }
    New-NvRpCase 'a window is showing the chat, the job gone meanwhile' @{} @{ saved = $false; showHold = (Get-NvRpStamp 30) }
    New-NvRpCase 'a window shows a new chat: nothing to hold' @{ kind = 'new'; sessionId = $null } @{ showHold = (Get-NvRpStamp 30) } @{ files = $noChat }
    New-NvRpCase 'a codex job is never held for a window' @{ provider = 'codex'; path = $null } @{ showHold = (Get-NvRpStamp 30) } @{ files = $noChat }
    # --- auto-continue's own checks ---------------------------------------------
    New-NvRpCase 'a terminal took the chat since: skipped' @{ auto = $true } @{ autoTerminal = $true; live = @($e1) }
    New-NvRpCase 'a terminal took the chat, the job gone meanwhile' @{ auto = $true } @{ autoTerminal = $true; completed = $false }
    New-NvRpCase 'auto-continue waits for the panel' @{ auto = $true } @{ autoHold = (Get-NvRpStamp 300); live = @($e1) }
    New-NvRpCase 'auto-continue waits, the job gone meanwhile' @{ auto = $true } @{ autoHold = (Get-NvRpStamp 300); saved = $false }
    New-NvRpCase 'the registry cannot be read: thrown' @{} @{ liveThrows = $true }
    New-NvRpCase 'a chat of a home of its own' @{ home = 'C:\Users\a\.claude2' } @{ live = @($e1) }
    # --- a chat in use ----------------------------------------------------------
    $busy = [ordered]@{ action = 'defer'; beside = $false; background = $null; live = @($e1) }
    New-NvRpCase 'a busy chat: queued again' @{} @{ action = $busy; live = @($e1) }
    New-NvRpCase 'a busy chat, again: saved, not moved' @{ deferWhy = 'busy'; deferTries = 1; deferredSince = (Get-NvRpStamp -600); state = 'queued' } @{ action = $busy; live = @($e1) }
    New-NvRpCase 'a busy chat, the job gone meanwhile' @{} @{ action = $busy; moved = $false; live = @($e1) }
    New-NvRpCase 'a busy chat for 3 h: the word' @{ deferWhy = 'busy'; deferTries = 3; deferredSince = (Get-NvRpStamp (-3 * $hr)) } @{ action = $busy; live = @($e1) }
    New-NvRpCase 'a busy chat for 24 h: given up, an alert' @{ deferWhy = 'busy'; deferTries = 3; deferredSince = (Get-NvRpStamp (-24 * $hr)) } @{ action = $busy; live = @($e1) }
    New-NvRpCase 'a busy chat for 24 h, an every job' @{ every = '1h'; deferredSince = (Get-NvRpStamp (-24 * $hr)) } @{ action = $busy; live = @($e1) }
    New-NvRpCase 'a busy chat for 24 h, the job gone meanwhile' @{ deferredSince = (Get-NvRpStamp (-24 * $hr)) } @{ action = $busy; completed = $false; live = @($e1) }
    New-NvRpCase 'a busy chat, a deferredSince that names no time: thrown' @{ deferredSince = 'not a date' } @{ action = $busy; live = @($e1) }
    New-NvRpCase 'a background command out' @{} @{ action = [ordered]@{ action = 'defer'; beside = $false; background = [ordered]@{ since = (Get-NvRpStamp -1800); note = 'npm run dev'; shellOnly = $false }; live = @($e1) }; live = @($e1) }
    New-NvRpCase 'a background shell alone out' @{ deferredSince = (Get-NvRpStamp -60) } @{ action = [ordered]@{ action = 'defer'; beside = $false; background = [ordered]@{ since = (Get-NvRpStamp -900); note = 'dev server'; shellOnly = $true }; live = @($e1) }; live = @($e1) }
    New-NvRpCase 'a background shell alone past its 20 minutes' @{ deferredSince = (Get-NvRpStamp -60) } @{ action = [ordered]@{ action = 'defer'; beside = $false; background = [ordered]@{ since = (Get-NvRpStamp -1300); note = 'dev server'; shellOnly = $true }; live = @($e1) }; live = @($e1) }
    New-NvRpCase 'the idle stop judged held: waits as busy' @{} @{ action = [ordered]@{ action = 'stop'; beside = $false; background = $null; live = @($e1) }; judge = [ordered]@{ old = 'held'; hostPids = @(4242); stopped = @(); terminal = $false }; live = @($e1) }
    New-NvRpCase 'a warn judged held: waits as busy' @{} @{ action = [ordered]@{ action = 'warn'; beside = $false; background = $null; live = @($e1) }; judge = [ordered]@{ old = 'held'; hostPids = @(4242); stopped = @(); terminal = $false }; live = @($e1) }
    New-NvRpCase 'a judge that throws' @{} @{ action = [ordered]@{ action = 'warn'; beside = $false; background = $null; live = @($e1) }; judgeThrows = $true; live = @($e1) }
    # --- removed or asked behind ------------------------------------------------
    New-NvRpCase 'removed while the checks ran' @{} $null @{ again = 'gone' }
    New-NvRpCase 'taken over while the checks ran' @{} $null @{ again = 'running' }
    New-NvRpCase 'a prompt sent behind a question: needs input' @{ behindAsk = $true }
    New-NvRpCase 'a prompt sent behind a question, the job gone meanwhile' @{ behindAsk = $true } @{ completed = $false }
    New-NvRpCase 'a behindAsk of false is none' @{ behindAsk = $false }
    # --- the prompt -------------------------------------------------------------
    New-NvRpCase 'no prompt: failed' @{} @{ prompt = $null }
    New-NvRpCase 'an empty prompt: failed' @{} @{ prompt = '' }
    New-NvRpCase 'a prompt of 0 is a prompt' @{} @{ prompt = '0'; launch = [ordered]@{ stdin = '0'; out = $false } }
    New-NvRpCase 'attachments it could not take in' @{} @{ syncFailed = @('a.png', 'b c.png'); attachments = @('C:\q\x.png'); launch = [ordered]@{ stdin = "Do the thing`n`nFiles: x.png"; out = $false } }
    New-NvRpCase 'attachments that went in' @{} @{ attachments = @('C:\q\x.png', 'C:\q\y.txt') }
    New-NvRpCase 'a continue goes alone' @{ kind = 'continue' } @{ cont = [ordered]@{ text = 'continue'; noteAt = $null }; launch = [ordered]@{ stdin = 'continue'; out = $false }; attachments = @('C:\q\x.png'); syncFailed = @('a.png') }
    New-NvRpCase 'a continue quoting its note' @{ kind = 'continue' } @{ cont = [ordered]@{ text = "continue`n`nYour note: x"; noteAt = (Get-NvRpStamp (-2 * $hr)) }; launch = [ordered]@{ stdin = "continue`n`nYour note: x"; out = $false } }
    New-NvRpCase 'an auto-continue says so' @{ kind = 'continue'; auto = $true } @{ cont = [ordered]@{ text = 'continue'; noteAt = $null } }
    New-NvRpCase 'a continue with no text: failed' @{ kind = 'continue' } @{ cont = [ordered]@{ text = ''; noteAt = $null } }
    New-NvRpCase 'a requeue as a continue goes alone' @{ retryAs = 'continue' } @{ cont = [ordered]@{ text = 'continue'; noteAt = $null } }
    New-NvRpCase 'the first line of a prompt of blank lines' @{} @{ prompt = "`n`n"; launch = [ordered]@{ stdin = "`n`nFiles: x.png`nsecond"; out = $false } }
    New-NvRpCase 'a long first line is cut at 80' @{} @{ launch = [ordered]@{ stdin = ('word ' * 40) + "`nsecond line"; out = $false } }
    New-NvRpCase 'a first line of exactly 80' @{} @{ launch = [ordered]@{ stdin = ('x' * 80) + "`nsecond"; out = $false } }
    New-NvRpCase 'a first line of 81' @{} @{ launch = [ordered]@{ stdin = ('x' * 81) + "`nsecond"; out = $false } }
    New-NvRpCase 'a first line of Hangul past 80' @{} @{ launch = [ordered]@{ stdin = ((U '\ud55c\uae00') * 45) + "`nsecond"; out = $false } }
    New-NvRpCase 'a first line with spaces around' @{} @{ launch = [ordered]@{ stdin = "   padded line   `nsecond"; out = $false } }
    # --- the start's own save ---------------------------------------------------
    New-NvRpCase 'removed as it was about to run' @{} @{ saved = $false }
    New-NvRpCase 'attempts as text count on' @{ attempts = '2' }
    New-NvRpCase 'attempts of 3 that was deferred: what it waited for is cleared' @{ attempts = 3; deferWhy = 'busy'; deferSince = (Get-NvRpStamp -600); deferNote = 'x'; deferTries = 2; deferUntil = (Get-NvRpStamp 60); deferredSince = (Get-NvRpStamp -900); retryAt = (Get-NvRpStamp 30); startedAt = (Get-NvRpStamp -3000) }
    New-NvRpCase 'a stale cancel left by a crashed run is removed' @{} $null @{ staleCancel = $true }
    New-NvRpCase 'a job of a home: its lane' @{ home = 'C:\Users\a\.claude2' } @{ live = @() }
    New-NvRpCase 'a seq as text' @{ seq = '12' }
    New-NvRpCase 'a title with markup' @{ title = 'A <b> & ''c''' }
    # --- the carry --------------------------------------------------------------
    New-NvRpCase 'ultracode and an effort carried' @{} @{ carry = [ordered]@{ ultracode = $true; effort = 'high'; held = $null; heldBy = $null; ruleIn = $null } }
    New-NvRpCase 'ultracode carried alone' @{} @{ carry = [ordered]@{ ultracode = $true; effort = $null; held = $null; heldBy = $null; ruleIn = $null } }
    New-NvRpCase 'an effort carried alone' @{} @{ carry = [ordered]@{ ultracode = $false; effort = 'max'; held = $null; heldBy = $null; ruleIn = $null } }
    New-NvRpCase 'an empty effort is none' @{} @{ carry = [ordered]@{ ultracode = $false; effort = ''; held = $null; heldBy = $null; ruleIn = $null } }
    New-NvRpCase 'ultracode held by a mode that asks' @{} @{ carry = [ordered]@{ ultracode = $false; effort = $null; held = 'default'; heldBy = 'default'; ruleIn = $null } }
    New-NvRpCase 'ultracode held by plan mode' @{} @{ carry = [ordered]@{ ultracode = $false; effort = $null; held = 'plan'; heldBy = 'plan'; ruleIn = $null } }
    New-NvRpCase 'ultracode held by a deny rule' @{} @{ carry = [ordered]@{ ultracode = $false; effort = 'high'; held = 'acceptEdits'; heldBy = 'deny'; ruleIn = 'project' } }
    New-NvRpCase 'ultracode held by an ask rule' @{} @{ carry = [ordered]@{ ultracode = $false; effort = $null; held = 'acceptEdits'; heldBy = 'ask'; ruleIn = 'user' } }
    New-NvRpCase 'ultracode carried by an allow rule' @{ mode = 'default' } @{ carry = [ordered]@{ ultracode = $true; effort = $null; held = $null; heldBy = 'allow'; ruleIn = 'local' } }
    New-NvRpCase 'ultracode carried, the transcript''s length kept' @{} @{ carry = [ordered]@{ ultracode = $true; effort = 'high'; held = $null; heldBy = $null; ruleIn = $null } } @{ files = @(@{ path = '%D%\work'; dir = $true }, @{ path = '%D%\proj\chat.jsonl'; text = ('abcdefghij' * 100) }) }
    New-NvRpCase 'ultracode carried, no transcript to measure' @{ kind = 'new'; sessionId = $null } @{ carry = [ordered]@{ ultracode = $true; effort = 'high'; held = $null; heldBy = $null; ruleIn = $null } } @{ files = $noChat }
    New-NvRpCase 'no carry, no length' @{} @{ carry = [ordered]@{ ultracode = $false; effort = $null; held = $null; heldBy = $null; ruleIn = $null } } @{ files = @(@{ path = '%D%\work'; dir = $true }, @{ path = '%D%\proj\chat.jsonl'; text = ('abcdefghij' * 100) }) }
    # --- the permission bridge --------------------------------------------------
    New-NvRpCase 'a permit run made' @{} @{ permitReady = $true }
    New-NvRpCase 'a permit run, the phone asked for 5 minutes' @{} @{ permitReady = $true; permitRun = [ordered]@{ runId = 'rid-9'; waitMinutes = 5; timeoutMs = 480000 } }
    New-NvRpCase 'the permit settings cannot be read: runs without' @{} @{ permitReady = 'throws' }
    New-NvRpCase 'the permit run cannot be made: runs without' @{} @{ permitReady = $true; permitNewThrows = $true }
    New-NvRpCase 'a codex job with a permit' @{ provider = 'codex'; path = $null } @{ permitReady = $true } @{ files = $noChat }
    # --- the launch -------------------------------------------------------------
    New-NvRpCase 'a launch the run is refused: the plan still goes' @{} @{ launch = [ordered]@{ stdin = 'Do the thing'; out = $true } }
    New-NvRpCase 'a launch that throws: ended' @{} @{ launchThrows = $true }
    New-NvRpCase 'a launch that throws after a permit run' @{} @{ permitReady = $true; launchThrows = $true }
    New-NvRpCase 'a runner pid of 1' @{} @{ runnerPid = 1 }
    # --- the idle chat's process, judged and left or ended ----------------------
    $warn = [ordered]@{ action = 'warn'; beside = $false; background = $null; live = @($e1) }
    $stop = [ordered]@{ action = 'stop'; beside = $false; background = $null; live = @($e1) }
    $hostsOn = [ordered]@{ other = 1; handover = $true }
    $closed = [ordered]@{ result = 'left'; beside = $null; live = $null; background = $null; run = [ordered]@{ handoverId = 'hid-1'; tabClosed = $true }; throws = $false }
    New-NvRpCase 'a warn, no handover asked: stale, beside unsure' @{} @{ action = $warn; live = @($e1); config = [ordered]@{ handover = $false } }
    New-NvRpCase 'a warn, handover off by the seam' @{} @{ action = $warn; live = @($e1); config = $hostsOn } @{ handoverOff = $true }
    New-NvRpCase 'a warn, no windows to ask' @{} @{ action = $warn; live = @($e1); config = $hostsOn; judge = [ordered]@{ old = 'live'; hostPids = @(); stopped = @(); terminal = $false } }
    New-NvRpCase 'a warn over a terminal''s claude' @{} @{ action = $warn; live = @($e1); config = $hostsOn; judge = [ordered]@{ old = 'other'; hostPids = @(4242); stopped = @(); terminal = $true } }
    New-NvRpCase 'a warn over a terminal''s claude with no window' @{} @{ action = $warn; live = @($e1); config = $hostsOn; judge = [ordered]@{ old = 'other'; hostPids = @(); stopped = @(); terminal = $true } }
    New-NvRpCase 'a warn, the window closes its tab: left' @{} @{ action = $warn; live = @($e1); config = $hostsOn; handover = $closed }
    New-NvRpCase 'a warn, the window closes its tab, nothing left to ask' @{} @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'left'; beside = $null; live = @(); background = $null; run = [ordered]@{ handoverId = 'hid-1'; tabClosed = $true }; throws = $false } }
    New-NvRpCase 'a warn, the tab is in use: put back, waits' @{ attempts = 2; startedAt = (Get-NvRpStamp -3000); deferWhy = 'busy'; deferSince = (Get-NvRpStamp -600); deferTries = 1; deferredSince = (Get-NvRpStamp -600) } @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'in-use'; beside = $null; live = $null; background = $null; run = $null; throws = $false } }
    New-NvRpCase 'a warn, the tab in use for 24 h: given up' @{ deferredSince = (Get-NvRpStamp (-24 * $hr)) } @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'in-use'; beside = $null; live = $null; background = $null; run = $null; throws = $false } }
    New-NvRpCase 'a warn, its chat began a turn: put back, waits for the turn' @{ attempts = 2; startedAt = (Get-NvRpStamp -3000); deferWhy = 'busy'; deferSince = (Get-NvRpStamp -600); deferTries = 1; deferredSince = (Get-NvRpStamp -600) } @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'turn'; beside = $null; live = $null; background = $null; run = $null; throws = $false } }
    New-NvRpCase 'a warn, its chat in a turn for 24 h: given up' @{ deferredSince = (Get-NvRpStamp (-24 * $hr)) } @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'turn'; beside = $null; live = $null; background = $null; run = $null; throws = $false } }
    New-NvRpCase 'a warn, the chat busy by the handover: waits as busy' @{ deferredSince = (Get-NvRpStamp -60) } @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'defer'; beside = $null; live = @($e1); background = $null; run = $null; throws = $false } }
    New-NvRpCase 'a warn, a background command by the handover: waits for it' @{ deferredSince = (Get-NvRpStamp -60) } @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'defer'; beside = $null; live = @($e1); background = [ordered]@{ since = (Get-NvRpStamp -1800); note = 'agent'; shellOnly = $false }; run = $null; throws = $false } }
    New-NvRpCase 'a warn, beside the tab: timed out' @{} @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'beside'; beside = 'timed-out'; live = @($e1); background = $null; run = $null; throws = $false } }
    New-NvRpCase 'a warn, beside the tab: unsure' @{} @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'beside'; beside = 'unsure'; live = @($e1); background = $null; run = [ordered]@{ handoverId = 'hid-1'; tabClosed = $false }; throws = $false } }
    New-NvRpCase 'a warn, the handover throws: ended' @{} @{ action = $warn; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'left'; beside = $null; live = $null; background = $null; run = $null; throws = $true } }
    New-NvRpCase 'a warn, cancelled while the windows were asked' @{ attempts = 1; startedAt = (Get-NvRpStamp -3000) } @{ action = $warn; live = @($e1); config = $hostsOn; handover = $closed } @{ cancelAt = 'handover' }
    New-NvRpCase 'a warn beside a background command: no handover' @{} @{ action = [ordered]@{ action = 'warn'; beside = $true; background = $null; live = @($e1) }; live = @($e1); config = $hostsOn }
    # the idle stop
    New-NvRpCase 'a stop after the handover left the chat: nothing to stop' @{} @{ action = $stop; live = @($e1); config = $hostsOn; handover = $closed }
    New-NvRpCase 'a stop, no handover asked: its process ended' @{} @{ action = $stop; live = @($e1); config = [ordered]@{ handover = $false } }
    New-NvRpCase 'a stop, two processes ended' @{} @{ action = $stop; live = @($e1); config = [ordered]@{ handover = $false }; stop = [ordered]@{ old = 'ended'; hostPids = @(4242); stopped = @(2101, 2102); terminal = $false } }
    New-NvRpCase 'a stop that found the chat held: put back, waits' @{ attempts = 1; startedAt = (Get-NvRpStamp -3000) } @{ action = $stop; live = @($e1); config = [ordered]@{ handover = $false }; stop = [ordered]@{ old = 'held'; hostPids = @(4242); stopped = @(); terminal = $false } }
    New-NvRpCase 'a stop that found nothing there: beside cleared' @{} @{ action = $stop; live = @($e1); config = [ordered]@{ handover = $false }; stop = [ordered]@{ old = 'none'; hostPids = @(4242); stopped = @(); terminal = $false } }
    New-NvRpCase 'a stop that left a terminal''s claude' @{} @{ action = $stop; live = @($e1); config = [ordered]@{ handover = $false }; stop = [ordered]@{ old = 'other'; hostPids = @(4242); stopped = @(); terminal = $true } }
    New-NvRpCase 'a stop that could not end a process' @{} @{ action = $stop; live = @($e1); config = [ordered]@{ handover = $false }; stop = [ordered]@{ old = 'kept'; hostPids = @(4242); stopped = @(); terminal = $false } }
    New-NvRpCase 'a stop that throws: ended' @{} @{ action = $stop; live = @($e1); config = [ordered]@{ handover = $false }; stopThrows = $true }
    New-NvRpCase 'a stop, cancelled while it ran' @{ attempts = 1; startedAt = (Get-NvRpStamp -3000) } @{ action = $stop; live = @($e1); config = [ordered]@{ handover = $false } } @{ cancelAt = 'stop' }
    New-NvRpCase 'a warn beside a background command, a prompt from the phone: says it did not wait' @{ rule = 'phone' } @{ action = [ordered]@{ action = 'warn'; beside = $true; background = $null; live = @($e1) }; live = @($e1); config = $hostsOn }
    New-NvRpCase 'a stop beside a background command: left alone' @{} @{ action = [ordered]@{ action = 'stop'; beside = $true; background = $null; live = @($e1) }; live = @($e1); config = $hostsOn }
    New-NvRpCase 'a stop after the tab closed, the chat still there: nothing more to stop' @{} @{ action = $stop; live = @($e1); config = $hostsOn; handover = [ordered]@{ result = 'beside'; beside = 'timed-out'; live = @($e1); background = $null; run = $null; throws = $false } }
    New-NvRpCase 'a run, cancelled at the last moment' @{ attempts = 4; startedAt = (Get-NvRpStamp -3000); ultracode = $true; effort = 'high' } @{ carry = [ordered]@{ ultracode = $true; effort = 'high'; held = $null; heldBy = $null; ruleIn = $null } } @{ cancelAt = 'away' }
    New-NvRpCase 'a cancelled start of an every job' @{ every = '1h' } $null @{ cancelAt = 'away' }
    New-NvRpCase 'the idle clock cannot be read: ended' @{} @{ away = 'throws' }
    New-NvRpCase 'the user is away' @{} @{ away = $true }
    # the words for the window, by the process that is left
    New-NvRpCase 'the words of a warn over VS Code''s process' @{} @{ action = $warn; live = @($e1); config = [ordered]@{ handover = $false } }
    New-NvRpCase 'the words of a warn over a terminal' @{} @{ action = $warn; live = @($e1); config = [ordered]@{ handover = $false }; judge = [ordered]@{ old = 'other'; hostPids = @(); stopped = @(); terminal = $true } }
    New-NvRpCase 'the words after a stop that left a terminal''s claude, with the carry' @{} @{ action = $stop; live = @($e1); config = [ordered]@{ handover = $false }; stop = [ordered]@{ old = 'other'; hostPids = @(4242); stopped = @(); terminal = $true }; carry = [ordered]@{ ultracode = $true; effort = 'high'; held = $null; heldBy = $null; ruleIn = $null } }
    # --- an Antigravity job: an open session holds the chat -----------------------
    # The lock is <home>\presence\<id>.lock, the home found from the job's own
    # brain\<id>\.system_generated\logs\transcript.jsonl; the stand-in for
    # Test-ChatqAgyPresence answers what a case's ans.agyPresence says (free
    # where it says nothing), and records the lock it was given.
    $agyTr = { param($id) "%D%\agy\brain\$id\.system_generated\logs\transcript.jsonl" }
    $agyChat = & $agyTr $script:NvRpSid
    $agyFiles = @(@{ path = '%D%\work'; dir = $true }, @{ path = $agyChat; text = '{}' })
    $agyJob = @{ provider = 'antigravity'; path = $agyChat }
    $held = @{ agyPresence = 'held' }
    New-NvRpCase 'an antigravity job, the chat free: it goes' $agyJob $null @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, the lock free by its answer' $agyJob @{ agyPresence = 'free' } @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, the provider in capitals, is looked at' (@{ provider = 'Antigravity'; path = $agyChat }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held: put off, said once' $agyJob $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held, it waited for something else before: said once' (@{ provider = 'antigravity'; path = $agyChat; deferWhy = 'busy'; deferTries = 2; deferredSince = (Get-NvRpStamp -600) }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held again: put off, not said again' (@{ provider = 'antigravity'; path = $agyChat; deferWhy = 'antigravity-held'; deferTries = 1; deferredSince = (Get-NvRpStamp -300); state = 'queued' }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held a third time: 5 minutes' (@{ provider = 'antigravity'; path = $agyChat; deferWhy = 'antigravity-held'; deferTries = 2; deferredSince = (Get-NvRpStamp -900); state = 'queued' }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held a sixth time: still 5 minutes' (@{ provider = 'antigravity'; path = $agyChat; deferWhy = 'antigravity-held'; deferTries = 5; deferredSince = (Get-NvRpStamp -3000); state = 'queued' }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held for 3 h: the word' (@{ provider = 'antigravity'; path = $agyChat; deferWhy = 'antigravity-held'; deferTries = 9; deferredSince = (Get-NvRpStamp (-3 * $hr)) }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held for 24 h: given up, no waiting alert' (@{ provider = 'antigravity'; path = $agyChat; deferWhy = 'antigravity-held'; deferTries = 9; deferredSince = (Get-NvRpStamp (-24 * $hr)) }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held, 24 h counted from an earlier wait: given up, no waiting alert' (@{ provider = 'antigravity'; path = $agyChat; deferredSince = (Get-NvRpStamp (-24 * $hr)) }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held for 24 h, the job gone meanwhile' (@{ provider = 'antigravity'; path = $agyChat; deferWhy = 'antigravity-held'; deferTries = 9; deferredSince = (Get-NvRpStamp (-24 * $hr)) }) @{ agyPresence = 'held'; completed = $false } @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held, the job gone meanwhile: said, not saved' $agyJob @{ agyPresence = 'held'; moved = $false } @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held, a continue' (@{ provider = 'antigravity'; path = $agyChat; kind = 'continue' }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, the lock cannot be told: it goes' $agyJob @{ agyPresence = 'unsure' } @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, an answer that is none of the three goes' $agyJob @{ agyPresence = 'maybe' } @{ files = $agyFiles }
    # the sentence the history and jobs.log carry ('<words>, as the chat had it'): the chat's model, and nothing on a -Model of the job's
    New-NvRpCase 'an antigravity job, the model its chat had is said' ([ordered]@{ provider = 'antigravity'; path = $agyChat; model = 'gemini-3.5-pro' }) $null @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, a model of the job: not said as the chat''s' ([ordered]@{ provider = 'antigravity'; path = $agyChat; model = 'gemini-3.5-pro'; runModel = 'gemini-3.5-flash' }) $null @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, the chat found by its id in the path, not the job''s' (@{ provider = 'antigravity'; path = (& $agyTr 'conv-from-the-path') }) $held @{ files = @(@{ path = '%D%\work'; dir = $true }) }
    New-NvRpCase 'an antigravity job whose path is no brain transcript: the lock under the home read' (@{ provider = 'antigravity' }) $held @{ files = $agyFiles; agyHome = '%D%\agyhome' }
    New-NvRpCase 'an antigravity job, a transcript.jsonl outside .system_generated\logs: the home read' (@{ provider = 'antigravity'; path = '%D%\agy\brain\x\transcript.jsonl' }) $held @{ files = $agyFiles; agyHome = '%D%\agyhome' }
    New-NvRpCase 'an antigravity job, logs but no .system_generated: the home read' (@{ provider = 'antigravity'; path = '%D%\agy\brain\x\other\logs\transcript.jsonl' }) $held @{ files = $agyFiles; agyHome = '%D%\agyhome' }
    New-NvRpCase 'an antigravity job, no brain folder above it: the home read' (@{ provider = 'antigravity'; path = '%D%\agy\chats\x\.system_generated\logs\transcript.jsonl' }) $held @{ files = $agyFiles; agyHome = '%D%\agyhome' }
    New-NvRpCase 'an antigravity job with no path: the home read' (@{ provider = 'antigravity'; path = $null }) $held @{ files = $agyFiles; agyHome = '%D%\agyhome' }
    New-NvRpCase 'an antigravity job, a busy chat of the host is asked before the lock' (@{ provider = 'antigravity'; path = $agyChat }) @{ agyPresence = 'held'; action = $busy; live = @($e1) } @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, the folder gone: failed before the lock is looked at' $agyJob $held @{ files = @(@{ path = $agyChat; text = '{}' }) }
    New-NvRpCase 'an antigravity job, a new chat: no lock to look at' (@{ provider = 'antigravity'; kind = 'new'; sessionId = $null; path = $null }) $held @{ files = $noChat }
    # a new chat has no id until agy's init line gives one: fresh is an empty
    # sessionId, whatever the path says
    New-NvRpCase 'an antigravity job, a new chat with an empty id: no lock to look at' (@{ provider = 'antigravity'; kind = 'new'; sessionId = ''; path = $null }) $held @{ files = $noChat }
    New-NvRpCase 'an antigravity job, a new chat whose id was adopted: resumed, the lock looked at' (@{ provider = 'antigravity'; kind = 'new'; path = $agyChat }) $held @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, a new chat whose id was adopted, no transcript yet: resumed, the lock looked at' (@{ provider = 'antigravity'; kind = 'new'; path = $agyChat }) $held @{ files = $noChat }
    New-NvRpCase 'an antigravity job, a new chat whose id was adopted, the lock free: it goes' (@{ provider = 'antigravity'; kind = 'new'; path = $agyChat }) @{ agyPresence = 'free' } @{ files = $noChat }
    New-NvRpCase 'an antigravity job, a new chat with a transcript but no id: still fresh' (@{ provider = 'antigravity'; kind = 'new'; sessionId = $null; path = $agyChat }) $held @{ files = $agyFiles }
    # a chat of the sidebar's store, while its hub runs, goes through the hub: the lock is not looked at
    $hubUp = [ordered]@{ agyPresence = 'held'; agyHub = [ordered]@{ port = 49152 } }
    New-NvRpCase 'an antigravity job, held, its hub runs: it goes, the lock not looked at' $agyJob $hubUp @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held, its hub runs, a continue' (@{ provider = 'antigravity'; path = $agyChat; kind = 'continue' }) $hubUp @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, held for 24 h, its hub runs: it goes' (@{ provider = 'antigravity'; path = $agyChat; deferWhy = 'antigravity-held'; deferTries = 9; deferredSince = (Get-NvRpStamp (-24 * $hr)) }) $hubUp @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, the CLI''s own store, a hub answer is never asked for: the lock held' (@{ provider = 'antigravity'; path = '%D%\antigravity-cli\brain\conv\.system_generated\logs\transcript.jsonl' }) $hubUp @{ files = @(@{ path = '%D%\work'; dir = $true }, @{ path = '%D%\antigravity-cli\brain\conv\.system_generated\logs\transcript.jsonl'; text = '{}' }) }
    New-NvRpCase 'a claude job is never looked at for a lock' @{} $held
    New-NvRpCase 'a codex job is never looked at for a lock' @{ provider = 'codex'; path = $null } $held @{ files = $noChat }
    # what the started alert says of a prompt that rides in argv, with nothing on stdin
    New-NvRpCase 'an antigravity job, the prompt in the argv: the started alert reads it' $agyJob @{ prompt = "Fix the build`nsecond line"; launch = [ordered]@{ stdin = ''; out = $false } } @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, a long first line in the argv' $agyJob @{ prompt = ('word ' * 40); launch = [ordered]@{ stdin = ''; out = $false } } @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, a continue in the argv' (@{ provider = 'antigravity'; path = $agyChat; kind = 'continue' }) @{ launch = [ordered]@{ stdin = ''; out = $false } } @{ files = $agyFiles }
    New-NvRpCase 'an antigravity job, a launch that refuses' $agyJob @{ launch = [ordered]@{ stdin = ''; out = $true } } @{ files = $agyFiles }
    New-NvRpCase 'a claude job with an empty stdin reads its prompt as well' @{} @{ prompt = 'Fix it'; launch = [ordered]@{ stdin = ''; out = $false } }
}-Expect {
    param($In, $Name)
    return (Invoke-NvRpStart $In $Name)
}
