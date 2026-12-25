# tests/vectors/run-state.ps1: native/vectors/run-state.json.
# The run-state file and the
# writes a start makes to its job: Write-ChatRunState (src/chatrm.ps1),
# Get-ChatqAwayAtEnd, Set-ChatqJobDeferred, Undo-ChatqJobStart and
# Stop-ChatqCancelledStart (src/watcher.ps1). Read by
# native/crates/chatq-core/tests/run_state_vectors.rs, which gives
# chatq_core::runstate the same inputs. input.kind:
#
#   state   the real Write-ChatRunState over input.job (as the start holds it,
#           or, with input.read, as Find-ChatqJob reads it from its file
#           input.jobFile, the job's own <id>.json where null: pwsh 7 holds its
#           stamps as [datetime]), input.phase, input.run (hostPids,
#           oldProcess, away, beside, handoverId) and input.runnerPid, at
#           input.now. The answer is the file's text, the data folder %D% and
#           every GUID %ID%, and whether the id it returned is the one the
#           file holds.
#   files   the same Write-ChatRunState over a data/ that starts with input.files
#           (name -> text, in run-states/) and input.slot (text, null for none,
#           as data/run-state). The answer is every file run-states/ then holds
#           (name -> text, the data folder %D% and every GUID %ID%) and the slot.
#   read    the real Read-ChatRunState over the same seed: -JobId input.jobId,
#           or with none, every job's. The answer is the ids of what it gives, in
#           its order.
#   away    the real Get-ChatqAwayAtEnd over input.atStart, with
#           Test-ChatqUserAway stood in for: input.away is true, false or
#           throws. The answer is the value.
#   defer   the real Set-ChatqJobDeferred over input.job, input.act (why,
#           since, note, shellOnly) at input.now. Stood in for: Complete-
#           ChatqJob (input.completed), Set-ChatqJobState and Save-ChatqJob
#           (input.kept), Send-ChatqAlert and Write-ChatqWatchLog; their calls
#           are the answer's calls, in order, with the job after, what the
#           function returned and whether it threw (the message is not compared).
#   undo    the real Undo-ChatqJobStart over input.running, with the was
#           Invoke-ChatqJob builds from input.before. The answer is the job after.
#   cancel  the real Stop-ChatqCancelledStart over input.running (the cancel
#           file there or not, was from input.before or none), with Complete-
#           ChatqJob, Write-ChatqWatchLog, Save-ChatqWatchState and
#           Write-ChatqBoard stood in for. The answer is what it returned, the
#           calls, the job after, whether the cancel file is gone and W's current.
#
# The world: the zone Korea Standard Time (+9), the clock at input.now, an
# empty data/ of the case's own. A job's `title` is never a bare ISO stamp:
# pwsh 7 would read it as a [datetime] (DEFERRED.md "Dates past the shapes the
# vectors pin").

$script:NvRsZone = 'Korea Standard Time'
$script:NvRsNow = '2026-10-15T03:00:00.0000000Z'
$script:NvRsGuid = '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}'

function Get-NvRsStamp([double]$Seconds = 0) {
    # the case's clock, $Seconds on: a UTC 'o' stamp
    $t = [datetime]::Parse($script:NvRsNow, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    return $t.AddTicks([long]($Seconds * 10000000)).ToString('o')
}

function Test-NvRsData([string]$Data) {
    if ($Data -match "['\u2018\u2019\u201a\u201b]") { throw "the run-state vector needs a data folder with no single quote: $Data" }
}

function Hide-NvRsText([string]$Text, [string]$Data) {
    # the data folder, as the JSON text holds it, and every GUID out of a text
    $j = (ConvertTo-Json -InputObject $Data)
    $t = $Text.Replace($j.Substring(1, $j.Length - 2), '%D%')
    return [regex]::Replace($t, $script:NvRsGuid, '%ID%')
}

function New-NvRsJob($More) {
    # a job as the watcher holds one that is about to run
    $j = [ordered]@{
        id = '20261015-120000-ab12'; seq = 7; kind = 'prompt'; provider = 'claude'; title = 'Fix the build'
        sessionId = 's1'; cwd = 'C:\work\proj'; home = $null; state = 'running'; startedAt = '2026-10-15T02:59:00.0000000Z'
        attempts = 1; retryAs = $null; ultracode = $null; effort = $null
    }
    if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
    return $j
}

function New-NvRsRun($More) {
    $r = [ordered]@{ hostPids = @(); oldProcess = 'none'; away = $null; beside = $null; handoverId = $null }
    if ($More) { foreach ($k in @($More.Keys)) { $r[$k] = $More[$k] } }
    return $r
}

function Invoke-NvRsState($In, [string]$Case) {
    $null = Enter-NvData $Case
    $rsData = $script:ChatqData
    Test-NvRsData $rsData
    if ($In.read) {
        $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
        $rsFile = if ($In.jobFile) { [string]$In.jobFile } else { "$($In.job.id).json" }
        [IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir $rsFile), (ConvertTo-NvJson $In.job), $script:NvUtf8)
        $rsJob = Find-ChatqJob ([string]$In.job.id) -Exact
    }
    else { $rsJob = $In.job }
    $rsRun = @{
        HostPids = [int[]]@($In.run.hostPids | ForEach-Object { [int]$_ }); OldProcess = $In.run.oldProcess; Away = $In.run.away
        Beside = $In.run.beside; HandoverId = $In.run.handoverId; TabClosed = $false
    }
    $rsWas = $script:ChatqRunnerPid
    $script:ChatqRunnerPid = [int]$In.runnerPid
    try {
        Use-NvTimeZone $script:NvRsZone { Use-NvClock ([string]$In.now) { $script:NvRsId = Write-ChatRunState $rsJob ([string]$In.phase) $rsRun } }
    }
    finally { $script:ChatqRunnerPid = $rsWas }
    $rsBytes = [IO.File]::ReadAllBytes($script:ChatRunStatePath)
    $rsText = $script:NvUtf8.GetString($rsBytes)
    $rsFileId = if ($rsText -match '"id":"([^"]*)"') { $Matches[1] } else { $null }
    return [ordered]@{
        text = (Hide-NvRsText $rsText $rsData)
        bom = ($rsBytes.Length -ge 3 -and $rsBytes[0] -eq 0xEF -and $rsBytes[1] -eq 0xBB -and $rsBytes[2] -eq 0xBF)
        idIsGuid = ([string]$script:NvRsId -match "^$($script:NvRsGuid)$")
        idReturned = ($rsFileId -ceq [string]$script:NvRsId)
    }
}

function Set-NvRsSeed($In) {
    # what a files or read case starts with
    if ($In.files) {
        $null = New-Item -ItemType Directory -Path $script:ChatRunStatesDir -Force
        foreach ($p in $In.files.PSObject.Properties) { [IO.File]::WriteAllText((Join-Path $script:ChatRunStatesDir $p.Name), [string]$p.Value, $script:NvUtf8) }
    }
    if ($null -ne $In.slot) { [IO.File]::WriteAllText($script:ChatRunStatePath, [string]$In.slot, $script:NvUtf8) }
}

function Invoke-NvRsFiles($In, [string]$Case) {
    $null = Enter-NvData $Case
    $rsData = $script:ChatqData
    Test-NvRsData $rsData
    Set-NvRsSeed $In
    $rsRun = @{
        HostPids = [int[]]@($In.run.hostPids | ForEach-Object { [int]$_ }); OldProcess = $In.run.oldProcess; Away = $In.run.away
        Beside = $In.run.beside; HandoverId = $In.run.handoverId; TabClosed = $false
    }
    $rsWas = $script:ChatqRunnerPid
    $script:ChatqRunnerPid = [int]$In.runnerPid
    try {
        Use-NvTimeZone $script:NvRsZone { Use-NvClock ([string]$In.now) { $null = Write-ChatRunState $In.job ([string]$In.phase) $rsRun } }
    }
    finally { $script:ChatqRunnerPid = $rsWas }
    $rsNames = @(Get-ChildItem -LiteralPath $script:ChatRunStatesDir -File | ForEach-Object { $_.Name })
    [Array]::Sort($rsNames, [System.StringComparer]::OrdinalIgnoreCase)
    $rsFiles = [ordered]@{}
    foreach ($n in $rsNames) { $rsFiles[$n] = (Hide-NvRsText ($script:NvUtf8.GetString([IO.File]::ReadAllBytes((Join-Path $script:ChatRunStatesDir $n)))) $rsData) }
    $rsSlot = Hide-NvRsText ($script:NvUtf8.GetString([IO.File]::ReadAllBytes($script:ChatRunStatePath))) $rsData
    return [ordered]@{ files = $rsFiles; slot = $rsSlot }
}

function Invoke-NvRsRead($In, [string]$Case) {
    $null = Enter-NvData $Case
    Set-NvRsSeed $In
    if ($In.jobId) { $rsGot = @(Read-ChatRunState -JobId ([string]$In.jobId) | Where-Object { $null -ne $_ }) }
    else { $rsGot = @(Read-ChatRunState) }
    return [ordered]@{ ids = [string[]]@($rsGot | ForEach-Object { [string]$_.id }) }
}

function Invoke-NvRsAway($In, [string]$Case) {
    $null = Enter-NvData $Case
    $rsAnswer = [string]$In.away
    function Test-ChatqUserAway { param($Cfg) if ($rsAnswer -eq 'throws') { throw 'the idle clock cannot be read' }; return ($rsAnswer -eq 'true') }
    $rsGot = Get-ChatqAwayAtEnd $In.atStart
    return [ordered]@{ value = $rsGot }
}

function Copy-NvRsJob($Job) {
    # the function under test changes its job, and the case's input is what
    # the file holds: it gets a copy
    $o = [ordered]@{}
    foreach ($p in $Job.PSObject.Properties) { $o[$p.Name] = $p.Value }
    return [pscustomobject]$o
}

function Get-NvRsJobView($Job) {
    # the job as an ordered table, for the answer
    $o = [ordered]@{}
    foreach ($p in $Job.PSObject.Properties) { $o[$p.Name] = $p.Value }
    return $o
}

function Invoke-NvRsDefer($In, [string]$Case) {
    $rsCalls = [System.Collections.Generic.List[object]]::new()
    function Complete-ChatqJob {
        param($Job, [string]$State, $Result, [string]$Why, [switch]$Existing)
        $rsCalls.Add([ordered]@{ call = 'Complete-ChatqJob'; state = $State; result = [ordered]@{ kind = [string]$Result.kind; reason = [string]$Result.reason }; why = $Why; existing = [bool]$Existing })
        return [bool]$In.completed
    }
    function Set-ChatqJobState {
        param($Job, [string]$State, [string]$Why, [switch]$Existing)
        $rsCalls.Add([ordered]@{ call = 'Set-ChatqJobState'; state = $State; why = $Why; existing = [bool]$Existing })
        return [bool]$In.kept
    }
    function Save-ChatqJob {
        param($Job, [switch]$Existing)
        $rsCalls.Add([ordered]@{ call = 'Save-ChatqJob'; existing = [bool]$Existing })
        return [bool]$In.kept
    }
    function Send-ChatqAlert {
        param([string]$AlertEvent, [string]$Text, [int]$Priority = 0, $Job)
        $rsCalls.Add([ordered]@{ call = 'Send-ChatqAlert'; event = $AlertEvent; text = $Text; priority = $Priority })
    }
    function Write-ChatqWatchLog {
        param([string]$Text)
        $rsCalls.Add([ordered]@{ call = 'Write-ChatqWatchLog'; text = $Text })
    }
    $null = Enter-NvData $Case
    $rsJob = (Copy-NvRsJob $In.job)
    $rsSince = if ($In.act.since) { [datetime]::Parse([string]$In.act.since, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime() } else { $null }
    $rsAct = @{ Why = $In.act.why; Since = $rsSince; Note = $In.act.note; ShellOnly = [bool]$In.act.shellOnly }
    $script:NvRsGave = $null
    $script:NvRsThrew = $false
    Use-NvTimeZone $script:NvRsZone {
        Use-NvClock ([string]$In.now) {
            try { $script:NvRsGave = Set-ChatqJobDeferred $rsJob $rsAct (Get-Date) }
            catch { $script:NvRsThrew = $true }
        }
    }
    return [ordered]@{ returned = $script:NvRsGave; threw = $script:NvRsThrew; calls = @($rsCalls); job = (Get-NvRsJobView $rsJob) }
}

function Get-NvRsWas($Before) {
    # Invoke-ChatqJob's $was, from the job as it stood before the start
    return @{
        StartedAt = $Before.startedAt; Attempts = [int]$Before.attempts; DeferredSince = $Before.deferredSince
        DeferWhy = (Get-ChatField $Before 'deferWhy'); DeferSince = (Get-ChatField $Before 'deferSince')
        DeferNote = (Get-ChatField $Before 'deferNote'); DeferTries = (Get-ChatField $Before 'deferTries')
    }
}

function Invoke-NvRsUndo($In, [string]$Case) {
    $null = Enter-NvData $Case
    $rsJob = (Copy-NvRsJob $In.running)
    Undo-ChatqJobStart $rsJob (Get-NvRsWas $In.before)
    return [ordered]@{ job = (Get-NvRsJobView $rsJob) }
}

function Invoke-NvRsCancel($In, [string]$Case) {
    $rsCalls = [System.Collections.Generic.List[object]]::new()
    function Complete-ChatqJob {
        param($Job, [string]$State, $Result, [string]$Why, [switch]$Existing)
        $rsCalls.Add([ordered]@{ call = 'Complete-ChatqJob'; state = $State; result = [ordered]@{ kind = [string]$Result.kind; reason = [string]$Result.reason }; why = $Why; existing = [bool]$Existing })
    }
    function Write-ChatqWatchLog {
        param([string]$Text)
        $rsCalls.Add([ordered]@{ call = 'Write-ChatqWatchLog'; text = $Text })
    }
    function Save-ChatqWatchState { param($W) $rsCalls.Add([ordered]@{ call = 'Save-ChatqWatchState' }) }
    function Write-ChatqBoard { $rsCalls.Add([ordered]@{ call = 'Write-ChatqBoard' }) }
    $null = Enter-NvData $Case
    $rsCancel = Join-Path $script:ChatqData 'j1.cancel'
    if ($In.cancelFile) {
        $null = New-Item -ItemType Directory -Path $script:ChatqData -Force
        [IO.File]::WriteAllText($rsCancel, '', $script:NvUtf8)
    }
    $rsJob = (Copy-NvRsJob $In.running)
    $rsW = @{ current = 'j1' }
    $rsWas = if ($In.before) { Get-NvRsWas $In.before } else { $null }
    $rsGot = Stop-ChatqCancelledStart $rsW $rsJob $rsCancel $rsWas
    return [ordered]@{
        cancelled = [bool]$rsGot; cancelFileGone = (-not (Test-Path -LiteralPath $rsCancel)); wCurrent = $rsW.current
        calls = @($rsCalls); job = (Get-NvRsJobView $rsJob)
    }
}

Register-NvVector -Name 'run-state' -About 'The run-state file and the writes a start makes to its job (src/chatrm.ps1, src/watcher.ps1). input.kind: state (Write-ChatRunState of job, read (the job as Find-ChatqJob reads it from jobFile, or as the start holds it), phase, run {hostPids, oldProcess, away, beside, handoverId}, runnerPid, now) -> {text (the file; the data folder %D%, every GUID %ID%), bom, idIsGuid, idReturned}; away (Get-ChatqAwayAtEnd of atStart, Test-ChatqUserAway answering away: true, false or throws) -> {value}; defer (Set-ChatqJobDeferred of job, act {why, since, note, shellOnly}, now; Complete-ChatqJob (completed), Set-ChatqJobState and Save-ChatqJob (kept), Send-ChatqAlert and Write-ChatqWatchLog stood in for) -> {returned, threw, calls, job}; undo (Undo-ChatqJobStart of running, with the was built from before) -> {job}; cancel (Stop-ChatqCancelledStart of running, cancelFile, before or none; Complete-ChatqJob, Write-ChatqWatchLog, Save-ChatqWatchState, Write-ChatqBoard stood in for) -> {cancelled, cancelFileGone, wCurrent, calls, job}. The zone is Korea Standard Time. files (Write-ChatRunState over a data/ that starts with files (name -> text in run-states/) and slot) -> {files (name -> text), slot}; read (Read-ChatRunState of jobId, or every job''s, over the same seed) -> {ids}. Rust: runstate' -Cases {
    # --- Write-ChatRunState ----------------------------------------------------
    $now = $script:NvRsNow
    function New-NvRsStateCase([string]$Name, $Job, $Run, [string]$Phase = 'running', [bool]$Read = $false, $JobFile = $null, [int]$Pid1 = 4321) {
        [ordered]@{ name = "state: $Name"; input = [ordered]@{ kind = 'state'; job = $Job; read = $Read; jobFile = $JobFile; phase = $Phase; run = $Run; runnerPid = $Pid1; now = $now } }
    }
    New-NvRsStateCase 'a prompt running' (New-NvRsJob) (New-NvRsRun)
    New-NvRsStateCase 'a prompt running, not away' (New-NvRsJob) (New-NvRsRun @{ away = $false })
    New-NvRsStateCase 'a prompt running, away' (New-NvRsJob) (New-NvRsRun @{ away = $true })
    New-NvRsStateCase 'the handover, windows asked' (New-NvRsJob) (New-NvRsRun @{ hostPids = @(4242, 0, 77); oldProcess = 'live'; away = $true }) 'handover'
    New-NvRsStateCase 'the handover keeps its own id whatever the run holds' (New-NvRsJob) (New-NvRsRun @{ hostPids = @(4242); oldProcess = 'live'; handoverId = 'hid-old' }) 'handover'
    New-NvRsStateCase 'running with the handover id the start made' (New-NvRsJob) (New-NvRsRun @{ hostPids = @(4242); oldProcess = 'live'; handoverId = 'hid-1'; beside = 'background' })
    New-NvRsStateCase 'ended with the tab closed' (New-NvRsJob @{ state = 'done' }) (New-NvRsRun @{ hostPids = @(4242); oldProcess = 'live'; handoverId = 'hid-1'; away = $false }) 'ended'
    New-NvRsStateCase 'ended with no handover id' (New-NvRsJob @{ state = 'failed' }) (New-NvRsRun @{ hostPids = @(4242); oldProcess = 'live'; away = $true; beside = 'timed-out' }) 'ended'
    New-NvRsStateCase 'a beside that is empty text' (New-NvRsJob) (New-NvRsRun @{ beside = '' })
    New-NvRsStateCase 'no old process' (New-NvRsJob) (New-NvRsRun @{ oldProcess = $null })
    New-NvRsStateCase 'an empty old process' (New-NvRsJob) (New-NvRsRun @{ oldProcess = '' })
    New-NvRsStateCase 'an old process that is ended' (New-NvRsJob) (New-NvRsRun @{ oldProcess = 'ended' })
    New-NvRsStateCase 'host pids, one' (New-NvRsJob) (New-NvRsRun @{ hostPids = @(99) })
    New-NvRsStateCase 'host pids, none but zeros' (New-NvRsJob) (New-NvRsRun @{ hostPids = @(0, 0) })
    New-NvRsStateCase 'a continue' (New-NvRsJob @{ kind = 'continue' }) (New-NvRsRun)
    New-NvRsStateCase 'a continue in capitals' (New-NvRsJob @{ kind = 'CONTINUE' }) (New-NvRsRun)
    New-NvRsStateCase 'a prompt sent again as a continue' (New-NvRsJob @{ retryAs = 'continue' }) (New-NvRsRun)
    New-NvRsStateCase 'retryAs in capitals' (New-NvRsJob @{ retryAs = 'Continue' }) (New-NvRsRun)
    New-NvRsStateCase 'retryAs that is not continue' (New-NvRsJob @{ retryAs = 'prompt' }) (New-NvRsRun)
    New-NvRsStateCase 'a codex job' (New-NvRsJob @{ provider = 'codex'; sessionId = 'c9' }) (New-NvRsRun)
    New-NvRsStateCase 'no session yet' (New-NvRsJob @{ sessionId = $null }) (New-NvRsRun)
    New-NvRsStateCase 'an empty session' (New-NvRsJob @{ sessionId = '' }) (New-NvRsRun)
    New-NvRsStateCase 'a home' (New-NvRsJob @{ home = 'C:\Users\a\.claude2' }) (New-NvRsRun)
    New-NvRsStateCase 'an empty home' (New-NvRsJob @{ home = '' }) (New-NvRsRun)
    New-NvRsStateCase 'ultracode and an effort' (New-NvRsJob @{ ultracode = $true; effort = 'high' }) (New-NvRsRun)
    New-NvRsStateCase 'ultracode as text' (New-NvRsJob @{ ultracode = 'yes' }) (New-NvRsRun)
    New-NvRsStateCase 'ultracode false and an empty effort' (New-NvRsJob @{ ultracode = $false; effort = '' }) (New-NvRsRun)
    New-NvRsStateCase 'a title with markup, quotes and a tab' (New-NvRsJob @{ title = "Fix <b>it</b> & 'that' `"now`"`tok" }) (New-NvRsRun)
    New-NvRsStateCase 'a title with Hangul and an emoji' (New-NvRsJob @{ title = (U '\ud55c\uae00 \ud83d\ude00 \u2028 \u0085 end') }) (New-NvRsRun)
    New-NvRsStateCase 'a title with a newline and a backslash' (New-NvRsJob @{ title = "line one`nline two \ done" }) (New-NvRsRun)
    New-NvRsStateCase 'a cwd with Hangul' (New-NvRsJob @{ cwd = (U 'C:\\\uc791\uc5c5\\proj') }) (New-NvRsRun)
    New-NvRsStateCase 'a seq as text' (New-NvRsJob @{ seq = '7' }) (New-NvRsRun)
    New-NvRsStateCase 'a large seq' (New-NvRsJob @{ seq = 123456 }) (New-NvRsRun)
    New-NvRsStateCase 'no start yet' (New-NvRsJob @{ startedAt = $null }) (New-NvRsRun)
    New-NvRsStateCase 'a pid of 1' (New-NvRsJob) (New-NvRsRun) 'running' $false $null 1
    New-NvRsStateCase 'a pid past 16 bits' (New-NvRsJob) (New-NvRsRun) 'running' $false $null 4000000
    foreach ($s in '2026-10-15T02:59:00.0000000Z', '2026-10-15T02:59:00.4500000Z', '2026-10-15T02:59:00.1234567Z', '2026-10-15T02:59:00.1200000Z', '2026-10-15T11:59:00.5000000+09:00', '2026-10-15T11:59:00.1234567+09:00', '2026-10-15T02:59:00Z', '2026-10-15T02:59:00.5Z') {
        New-NvRsStateCase "startedAt $s, held" (New-NvRsJob @{ startedAt = $s }) (New-NvRsRun)
        New-NvRsStateCase "startedAt $s, read" (New-NvRsJob @{ startedAt = $s }) (New-NvRsRun) 'ended' $true
    }
    New-NvRsStateCase 'a job read from a file of another name' (New-NvRsJob) (New-NvRsRun) 'ended' $true 'copy-of-job.json'
    New-NvRsStateCase 'a job held with no file of its name' (New-NvRsJob) (New-NvRsRun) 'running' $false 'copy-of-job.json'
    New-NvRsStateCase 'a read job whose start is null' (New-NvRsJob @{ startedAt = $null }) (New-NvRsRun) 'ended' $true
    # --- the job's own file, and the slot ---------------------------------------
    function New-NvRsSeedText([string]$JobId, [string]$Phase, $Ago, [string]$Id) {
        # a run-state as an earlier write left it: $Ago seconds before the clock
        $at = if ($null -eq $Ago) { '' } else { ',"at":"' + (Get-NvRsStamp (-$Ago)) + '"' }
        return '{"id":"' + $Id + '","phase":"' + $Phase + '","jobId":"' + $JobId + '"' + $at + '}'
    }
    function New-NvRsFilesCase([string]$Name, $Files, $Slot = $null, [string]$Phase = 'running', $Job = $null) {
        if (-not $Job) { $Job = New-NvRsJob }
        [ordered]@{ name = "files: $Name"; input = [ordered]@{ kind = 'files'; job = $Job; phase = $Phase; run = (New-NvRsRun); runnerPid = 4321; now = $now; files = $Files; slot = $Slot } }
    }
    $day = 86400
    New-NvRsFilesCase 'a write makes the job''s file and the slot' $null
    New-NvRsFilesCase 'the handover writes both' $null $null 'handover'
    New-NvRsFilesCase 'an end writes both' $null $null 'ended' (New-NvRsJob @{ state = 'done' })
    New-NvRsFilesCase 'another job''s file stays, and the slot is this write''s' ([ordered]@{ 'other-job.json' = (New-NvRsSeedText 'other-job' 'running' 30 'o1') }) (New-NvRsSeedText 'other-job' 'running' 30 'o1')
    New-NvRsFilesCase 'the job''s own file is replaced' ([ordered]@{ '20261015-120000-ab12.json' = (New-NvRsSeedText '20261015-120000-ab12' 'handover' 30 'h1') }) (New-NvRsSeedText '20261015-120000-ab12' 'handover' 30 'h1')
    New-NvRsFilesCase 'a slot of another job from before the folder' $null (New-NvRsSeedText 'older-job' 'running' 30 'o1')
    New-NvRsFilesCase 'an ended file a minute old stays' ([ordered]@{ 'ended-new.json' = (New-NvRsSeedText 'ended-new' 'ended' 60 'e1') })
    New-NvRsFilesCase 'an ended file just under a day old stays' ([ordered]@{ 'ended-near.json' = (New-NvRsSeedText 'ended-near' 'ended' ($day - 1) 'e1') })
    New-NvRsFilesCase 'an ended file exactly a day old stays' ([ordered]@{ 'ended-edge.json' = (New-NvRsSeedText 'ended-edge' 'ended' $day 'e1') })
    New-NvRsFilesCase 'an ended file just over a day old goes' ([ordered]@{ 'ended-over.json' = (New-NvRsSeedText 'ended-over' 'ended' ($day + 1) 'e1') })
    New-NvRsFilesCase 'an ended file in capitals goes too' ([ordered]@{ 'ended-caps.json' = (New-NvRsSeedText 'ended-caps' 'ENDED' (3 * $day) 'e1') })
    New-NvRsFilesCase 'a running file days old stays' ([ordered]@{ 'running-old.json' = (New-NvRsSeedText 'running-old' 'running' (5 * $day) 'r1') })
    New-NvRsFilesCase 'a handover file days old stays' ([ordered]@{ 'handover-old.json' = (New-NvRsSeedText 'handover-old' 'handover' (5 * $day) 'h1') })
    New-NvRsFilesCase 'an ended file with no time stays' ([ordered]@{ 'ended-none.json' = (New-NvRsSeedText 'ended-none' 'ended' $null 'e1') })
    New-NvRsFilesCase 'a file that is no JSON stays' ([ordered]@{ 'torn.json' = '{' })
    New-NvRsFilesCase 'a file that is a list of one reads as its item, and goes' ([ordered]@{ 'list.json' = ('[' + (New-NvRsSeedText 'list' 'ended' (5 * $day) 'e1') + ']') })
    New-NvRsFilesCase 'a file that is a list of two is no run-state, and stays' ([ordered]@{ 'list.json' = ('[' + (New-NvRsSeedText 'list' 'ended' (5 * $day) 'e1') + ',' + (New-NvRsSeedText 'list2' 'ended' (5 * $day) 'e2') + ']') })
    New-NvRsFilesCase 'a file that is not a .json stays' ([ordered]@{ 'ended-old.json.tmp' = (New-NvRsSeedText 'ended-old' 'ended' (5 * $day) 'e1') })
    New-NvRsFilesCase 'an old ended file with a BOM goes' ([ordered]@{ 'ended-bom.json' = ([string][char]0xFEFF + (New-NvRsSeedText 'ended-bom' 'ended' (5 * $day) 'e1')) })
    New-NvRsFilesCase 'the job''s own old end is replaced, not pruned after' ([ordered]@{ '20261015-120000-ab12.json' = (New-NvRsSeedText '20261015-120000-ab12' 'ended' (5 * $day) 'e1') })
    New-NvRsFilesCase 'several go, several stay' ([ordered]@{
            'a-old.json' = (New-NvRsSeedText 'a-old' 'ended' (2 * $day) 'e1'); 'b-new.json' = (New-NvRsSeedText 'b-new' 'ended' 600 'e2')
            'c-old.json' = (New-NvRsSeedText 'c-old' 'ended' (9 * $day) 'e3'); 'd-run.json' = (New-NvRsSeedText 'd-run' 'running' (9 * $day) 'r4')
        })
    # --- Read-ChatRunState ------------------------------------------------------
    function New-NvRsReadCase([string]$Name, $Files, $Slot = $null, $JobId = $null) {
        [ordered]@{ name = "read: $Name"; input = [ordered]@{ kind = 'read'; jobId = $JobId; files = $Files; slot = $Slot } }
    }
    New-NvRsReadCase 'none at all' $null
    New-NvRsReadCase 'none at all, a job' $null $null 'a'
    New-NvRsReadCase 'the slot alone' $null (New-NvRsSeedText 'a' 'running' 10 's1')
    New-NvRsReadCase 'files by name' ([ordered]@{ 'c.json' = (New-NvRsSeedText 'c' 'running' 10 'c1'); 'a.json' = (New-NvRsSeedText 'a' 'ended' 30 'a1'); 'b.json' = (New-NvRsSeedText 'b' 'running' 20 'b1') })
    New-NvRsReadCase 'names sort blind to case' ([ordered]@{ 'b.json' = (New-NvRsSeedText 'b' 'running' 10 'b1'); 'A.json' = (New-NvRsSeedText 'A' 'running' 10 'a1'); 'C.json' = (New-NvRsSeedText 'C' 'running' 10 'c1') })
    New-NvRsReadCase 'a slot of a job with no file is one more' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'running' 20 'a1') }) (New-NvRsSeedText 'z' 'running' 10 's1')
    New-NvRsReadCase 'a slot as late as its file: the file' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'running' 20 'a1') }) (New-NvRsSeedText 'a' 'running' 20 's1')
    New-NvRsReadCase 'a slot later than its file: the slot' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'running' 20 'a1') }) (New-NvRsSeedText 'a' 'ended' 10 's1')
    New-NvRsReadCase 'a slot earlier than its file: the file' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'ended' 10 'a1') }) (New-NvRsSeedText 'a' 'running' 20 's1')
    New-NvRsReadCase 'a slot with no time against a file with one: the file' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'running' 20 'a1') }) (New-NvRsSeedText 'a' 'ended' $null 's1')
    New-NvRsReadCase 'a slot with a time against a file with none: the slot' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'running' $null 'a1') }) (New-NvRsSeedText 'a' 'ended' 10 's1')
    New-NvRsReadCase 'a slot with a job in capitals is its job''s' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'running' 20 'a1') }) (New-NvRsSeedText 'A' 'ended' 10 's1')
    New-NvRsReadCase 'files that do not read are left out' ([ordered]@{ 'a.json' = '{'; 'b.json' = ('[' + (New-NvRsSeedText 'b' 'running' 10 'b1') + ',' + (New-NvRsSeedText 'c' 'running' 10 'c1') + ']'); 'c.json' = 'null'; 'd.json' = (New-NvRsSeedText 'd' 'running' 10 'd1'); 'e.json.tmp' = (New-NvRsSeedText 'e' 'running' 10 'e1') })
    New-NvRsReadCase 'a file with a BOM' ([ordered]@{ 'a.json' = ([string][char]0xFEFF + (New-NvRsSeedText 'a' 'running' 10 'a1')) })
    New-NvRsReadCase 'a slot that does not read' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'running' 10 'a1') }) '{'
    New-NvRsReadCase 'a job''s file' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'running' 20 'a1'); 'b.json' = (New-NvRsSeedText 'b' 'running' 10 'b1') }) (New-NvRsSeedText 'b' 'running' 10 'b1') 'a'
    New-NvRsReadCase 'a job''s file over a slot that names it' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'ended' 20 'a1') }) (New-NvRsSeedText 'a' 'running' 10 's1') 'a'
    New-NvRsReadCase 'a job with no file: the slot that names it' ([ordered]@{ 'b.json' = (New-NvRsSeedText 'b' 'running' 20 'b1') }) (New-NvRsSeedText 'a' 'running' 10 's1') 'a'
    New-NvRsReadCase 'a job with no file: the slot names another' ([ordered]@{ 'b.json' = (New-NvRsSeedText 'b' 'running' 20 'b1') }) (New-NvRsSeedText 'b' 'running' 10 's1') 'a'
    New-NvRsReadCase 'a job with no file and no slot' ([ordered]@{ 'b.json' = (New-NvRsSeedText 'b' 'running' 20 'b1') }) $null 'a'
    New-NvRsReadCase 'a job in capitals' ([ordered]@{ 'a.json' = (New-NvRsSeedText 'a' 'running' 20 'a1') }) (New-NvRsSeedText 'a' 'running' 10 's1') 'A'
    New-NvRsReadCase 'a job''s file that does not read: the slot that names it' ([ordered]@{ 'a.json' = '{' }) (New-NvRsSeedText 'a' 'running' 10 's1') 'a'
    # --- Get-ChatqAwayAtEnd ----------------------------------------------------
    foreach ($start in $null, $true, $false) {
        foreach ($answer in 'true', 'false', 'throws') {
            $startName = if ($null -eq $start) { 'unjudged' } else { "away $start" }
            [ordered]@{ name = "away: $startName at the start, the clock says $answer"; input = [ordered]@{ kind = 'away'; atStart = $start; away = $answer } }
        }
    }
    # --- Set-ChatqJobDeferred --------------------------------------------------
    function New-NvRsDeferJob($More) {
        $j = [ordered]@{
            id = '20261015-120000-ab12'; seq = 7; title = 'Fix the build'; state = 'queued'; history = @()
            deferWhy = $null; deferSince = $null; deferNote = $null; deferTries = $null; deferredSince = $null
            busyAlerted = $null; sendNow = $null; deferUntil = $null
        }
        if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
        return $j
    }
    function New-NvRsDeferCase([string]$Name, $Job, $Act = $null, [bool]$Completed = $true, [bool]$Kept = $true) {
        $a = [ordered]@{ why = $null; since = $null; note = $null; shellOnly = $false }
        if ($Act) { foreach ($k in @($Act.Keys)) { $a[$k] = $Act[$k] } }
        [ordered]@{ name = "defer: $Name"; input = [ordered]@{ kind = 'defer'; job = $Job; act = $a; now = $now; completed = $Completed; kept = $Kept } }
    }
    $hr = 3600
    New-NvRsDeferCase 'a busy chat, first look' (New-NvRsDeferJob)
    New-NvRsDeferCase 'a busy chat, first look, kept lost' (New-NvRsDeferJob) $null $true $false
    New-NvRsDeferCase 'a busy chat, again: saved, not moved' (New-NvRsDeferJob @{ deferWhy = 'busy'; deferTries = 1; deferredSince = (Get-NvRsStamp -600) })
    New-NvRsDeferCase 'a busy chat, again, kept lost' (New-NvRsDeferJob @{ deferWhy = 'busy'; deferTries = 1; deferredSince = (Get-NvRsStamp -600) }) $null $true $false
    New-NvRsDeferCase 'a busy chat, again, no reason kept' (New-NvRsDeferJob @{ deferTries = 4; deferredSince = (Get-NvRsStamp -600) })
    New-NvRsDeferCase 'a busy chat that was running: moved' (New-NvRsDeferJob @{ state = 'running'; deferredSince = (Get-NvRsStamp -60) })
    New-NvRsDeferCase 'a state in capitals reads as queued' (New-NvRsDeferJob @{ state = 'Queued'; deferWhy = 'busy'; deferredSince = (Get-NvRsStamp -60) })
    New-NvRsDeferCase 'tries as text' (New-NvRsDeferJob @{ deferWhy = 'busy'; deferTries = '2'; deferredSince = (Get-NvRsStamp -60) })
    New-NvRsDeferCase 'a reason in capitals is the same wait' (New-NvRsDeferJob @{ deferWhy = 'BUSY'; deferTries = 1; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'busy' }
    New-NvRsDeferCase 'an empty reason is busy' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = '' }
    New-NvRsDeferCase 'a different wait starts over' (New-NvRsDeferJob @{ deferWhy = 'busy'; deferTries = 5; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'vscode' }
    New-NvRsDeferCase 'auto-continue''s hold, again' (New-NvRsDeferJob @{ deferWhy = 'vscode'; deferTries = 2; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'vscode' }
    New-NvRsDeferCase 'a background command, with its note' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = 'background'; since = (Get-NvRsStamp -1800); note = 'npm run dev' }
    New-NvRsDeferCase 'a background command, no note' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = 'background'; since = (Get-NvRsStamp -1800) }
    New-NvRsDeferCase 'a background command, no start' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = 'background' }
    New-NvRsDeferCase 'a background command begun days ago' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = 'background'; since = (Get-NvRsStamp (-3 * 86400)); note = 'agent' }
    New-NvRsDeferCase 'a background command in capitals, again' (New-NvRsDeferJob @{ deferWhy = 'background'; deferTries = 1; deferSince = (Get-NvRsStamp -1800); deferredSince = (Get-NvRsStamp -60) }) @{ why = 'BACKGROUND'; since = (Get-NvRsStamp -1800) }
    New-NvRsDeferCase 'a note, a busy chat' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ note = 'a note' }
    foreach ($t in 0, 1, 2, 3, 6) {
        New-NvRsDeferCase "a tab in use, after $t looks" (New-NvRsDeferJob @{ deferWhy = 'in-use'; deferTries = $t; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'in-use' }
    }
    foreach ($t in 0, 1, 2, 3, 6) {
        New-NvRsDeferCase "its chat in a turn, after $t looks" (New-NvRsDeferJob @{ deferWhy = 'turn'; deferTries = $t; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'turn' }
    }
    New-NvRsDeferCase 'its chat in a turn, after a tab in use: starts over' (New-NvRsDeferJob @{ deferWhy = 'in-use'; deferTries = 3; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'turn' }
    New-NvRsDeferCase 'its chat in a turn, sent as Next: still the minute' (New-NvRsDeferJob @{ sendNow = $true; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'turn' }
    New-NvRsDeferCase 'its chat in a turn for 3 h' (New-NvRsDeferJob @{ deferWhy = 'turn'; deferTries = 1; deferredSince = (Get-NvRsStamp (-3 * $hr)) }) @{ why = 'turn' }
    New-NvRsDeferCase 'its chat in a turn for 30 h: given up' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-30 * $hr)) }) @{ why = 'turn' }
    foreach ($t in 0, 1, 2, 3, 6) {
        New-NvRsDeferCase "VS Code's Codex extension holds it, after $t looks" (New-NvRsDeferJob @{ deferWhy = 'codex-held'; deferTries = $t; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'codex-held' }
    }
    New-NvRsDeferCase 'held by the Codex extension, the first time' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = 'codex-held' }
    New-NvRsDeferCase 'held by the Codex extension, sent as Next: still the minute' (New-NvRsDeferJob @{ sendNow = $true; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'codex-held' }
    New-NvRsDeferCase 'held by the Codex extension for 3 h: the word' (New-NvRsDeferJob @{ deferWhy = 'codex-held'; deferTries = 1; deferredSince = (Get-NvRsStamp (-3 * $hr)) }) @{ why = 'codex-held' }
    New-NvRsDeferCase 'held by the Codex extension for 30 h: given up' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-30 * $hr)) }) @{ why = 'codex-held' }
    New-NvRsDeferCase 'held by the Codex extension, in capitals' (New-NvRsDeferJob @{ deferWhy = 'codex-held'; deferTries = 1; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'Codex-Held' }
    foreach ($t in 0, 1, 2, 3, 6) {
        New-NvRsDeferCase "an open Antigravity session holds it, after $t looks" (New-NvRsDeferJob @{ deferWhy = 'antigravity-held'; deferTries = $t; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'antigravity-held' }
    }
    New-NvRsDeferCase 'held by an Antigravity session, the first time' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = 'antigravity-held' }
    New-NvRsDeferCase 'held by an Antigravity session, after the Codex extension: starts over' (New-NvRsDeferJob @{ deferWhy = 'codex-held'; deferTries = 3; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'antigravity-held' }
    New-NvRsDeferCase 'held by an Antigravity session, sent as Next: still the minute' (New-NvRsDeferJob @{ sendNow = $true; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'antigravity-held' }
    New-NvRsDeferCase 'held by an Antigravity session for 3 h: the word' (New-NvRsDeferJob @{ deferWhy = 'antigravity-held'; deferTries = 1; deferredSince = (Get-NvRsStamp (-3 * $hr)) }) @{ why = 'antigravity-held' }
    New-NvRsDeferCase 'held by an Antigravity session for 23 h: still waiting' (New-NvRsDeferJob @{ deferWhy = 'antigravity-held'; deferTries = 1; deferredSince = (Get-NvRsStamp (-23 * $hr)) }) @{ why = 'antigravity-held' }
    New-NvRsDeferCase 'held by an Antigravity session for 24 h: given up' (New-NvRsDeferJob @{ deferWhy = 'antigravity-held'; deferTries = 1; deferredSince = (Get-NvRsStamp (-24 * $hr)) }) @{ why = 'antigravity-held' }
    New-NvRsDeferCase 'held by an Antigravity session for 30 h: given up' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-30 * $hr)) }) @{ why = 'antigravity-held' }
    New-NvRsDeferCase 'held by an Antigravity session, in capitals' (New-NvRsDeferJob @{ deferWhy = 'antigravity-held'; deferTries = 1; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'Antigravity-Held' }
    New-NvRsDeferCase 'a tab in use, the first time' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = 'in-use' }
    New-NvRsDeferCase 'a tab in use, sent as Next' (New-NvRsDeferJob @{ deferWhy = 'in-use'; deferTries = 1; sendNow = $true; deferredSince = (Get-NvRsStamp -60) }) @{ why = 'in-use' }
    New-NvRsDeferCase 'sent as Next' (New-NvRsDeferJob @{ sendNow = $true; deferredSince = (Get-NvRsStamp -60) })
    New-NvRsDeferCase 'sendNow false' (New-NvRsDeferJob @{ sendNow = $false; deferredSince = (Get-NvRsStamp -60) })
    New-NvRsDeferCase 'sendNow as text' (New-NvRsDeferJob @{ sendNow = 'yes'; deferredSince = (Get-NvRsStamp -60) })
    # a wait on shells alone: bounded, and never counted
    foreach ($ago in 300, 900, 1080, 1198, 1199.5, 1200, 1500) {
        New-NvRsDeferCase "shells alone begun $ago s ago" (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = 'background'; since = (Get-NvRsStamp (-$ago)); note = 'dev server'; shellOnly = $true }
    }
    New-NvRsDeferCase 'shells alone, no start' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp -60) }) @{ why = 'background'; shellOnly = $true }
    New-NvRsDeferCase 'shells alone never set deferredSince' (New-NvRsDeferJob) @{ why = 'background'; since = (Get-NvRsStamp -60); shellOnly = $true }
    New-NvRsDeferCase 'shells alone past 24 h are not given up' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-30 * $hr)) }) @{ why = 'background'; since = (Get-NvRsStamp -60); shellOnly = $true }
    New-NvRsDeferCase 'shells alone past 2 h do not alert' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-3 * $hr)) }) @{ why = 'background'; since = (Get-NvRsStamp -60); shellOnly = $true }
    # the 2 h word and the 24 h end
    New-NvRsDeferCase 'busy for 2 h: the word' (New-NvRsDeferJob @{ deferWhy = 'busy'; deferTries = 3; deferredSince = (Get-NvRsStamp (-2 * $hr)) })
    New-NvRsDeferCase 'busy for just under 2 h' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-2 * $hr + 1)) })
    New-NvRsDeferCase 'busy for 3 h, already said' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-3 * $hr)); busyAlerted = $true })
    New-NvRsDeferCase 'busy for 3 h, said as text' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-3 * $hr)); busyAlerted = 'yes' })
    New-NvRsDeferCase 'busy for 3 h, word, kept lost' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-3 * $hr)) }) $null $true $false
    New-NvRsDeferCase 'a background command for 3 h: the word with what it waits for' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-3 * $hr)) }) @{ why = 'background'; since = (Get-NvRsStamp (-3 * $hr)); note = 'npm run dev' }
    New-NvRsDeferCase 'a background command for 3 h, no note' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-3 * $hr)) }) @{ why = 'background'; since = (Get-NvRsStamp (-3 * $hr)) }
    New-NvRsDeferCase 'a tab in use for 3 h' (New-NvRsDeferJob @{ deferWhy = 'in-use'; deferTries = 1; deferredSince = (Get-NvRsStamp (-3 * $hr)) }) @{ why = 'in-use' }
    New-NvRsDeferCase 'just under 24 h' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-24 * $hr + 1)) })
    New-NvRsDeferCase 'busy for 24 h: given up' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-24 * $hr)) })
    New-NvRsDeferCase 'busy for 24 h, the end not made (the job went)' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-24 * $hr)) }) $null $false
    New-NvRsDeferCase 'a background command for 30 h: given up' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-30 * $hr)) }) @{ why = 'background'; since = (Get-NvRsStamp (-30 * $hr)); note = 'x' }
    New-NvRsDeferCase 'a background command in capitals for 30 h' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-30 * $hr)) }) @{ why = 'Background'; since = (Get-NvRsStamp (-30 * $hr)) }
    New-NvRsDeferCase 'a tab in use for 30 h: given up' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-30 * $hr)) }) @{ why = 'in-use' }
    New-NvRsDeferCase 'auto-continue''s hold for 30 h: given up as busy' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-30 * $hr)) }) @{ why = 'vscode' }
    New-NvRsDeferCase 'a reason in capitals for 30 h' (New-NvRsDeferJob @{ deferredSince = (Get-NvRsStamp (-30 * $hr)) }) @{ why = 'BUSY' }
    New-NvRsDeferCase 'a deferredSince that names no time' (New-NvRsDeferJob @{ deferredSince = 'not a date' })
    New-NvRsDeferCase 'a deferredSince that is empty text is set' (New-NvRsDeferJob @{ deferredSince = '' })
    New-NvRsDeferCase 'a job with none of the defer fields' ([ordered]@{ id = 'j9'; seq = 9; title = 'Bare'; state = 'queued'; history = @() })
    New-NvRsDeferCase 'a title with markup' (New-NvRsDeferJob @{ title = 'A <b> & ''c'''; deferredSince = (Get-NvRsStamp (-3 * $hr)) })
    # --- Undo-ChatqJobStart ----------------------------------------------------
    function New-NvRsUndoCase([string]$Name, $Before, $Running) {
        [ordered]@{ name = "undo: $Name"; input = [ordered]@{ kind = 'undo'; before = $Before; running = $Running } }
    }
    function New-NvRsBefore($More) {
        $j = [ordered]@{
            id = '20261015-120000-ab12'; seq = 7; title = 'Fix the build'; state = 'queued'; startedAt = $null; attempts = 0
            deferredSince = $null; deferWhy = $null; deferSince = $null; deferNote = $null; deferTries = $null
            runnerPid = $null; ultracode = $null; effort = $null; history = @()
        }
        if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
        return $j
    }
    function New-NvRsRunning($Before, $More) {
        # what the start leaves: Invoke-ChatqJob's own sets
        $j = [ordered]@{}
        foreach ($k in @($Before.Keys)) { $j[$k] = $Before[$k] }
        $j['startedAt'] = '2026-10-15T03:00:00.0000000Z'; $j['attempts'] = [int]$Before['attempts'] + 1; $j['runnerPid'] = 4321
        $j['deferUntil'] = $null; $j['deferredSince'] = $null; $j['retryAt'] = $null
        foreach ($f in 'deferWhy', 'deferSince', 'deferNote', 'deferTries') { $j[$f] = $null }
        $j['ultracode'] = $true; $j['effort'] = 'high'; $j['state'] = 'running'
        if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
        return $j
    }
    $b = New-NvRsBefore
    New-NvRsUndoCase 'a first start taken back' $b (New-NvRsRunning $b)
    $b = New-NvRsBefore @{ startedAt = '2026-10-15T01:00:00.0000000Z'; attempts = 2 }
    New-NvRsUndoCase 'a third start taken back' $b (New-NvRsRunning $b)
    $b = New-NvRsBefore @{ deferredSince = (Get-NvRsStamp (-3 * $hr)); deferWhy = 'in-use'; deferSince = (Get-NvRsStamp -1800); deferNote = 'a note'; deferTries = 2; startedAt = '2026-10-15T01:00:00.0000000Z'; attempts = 1 }
    New-NvRsUndoCase 'what it waited for put back' $b (New-NvRsRunning $b)
    $b = New-NvRsBefore @{ deferWhy = 'background'; deferTries = '3'; attempts = '2' }
    New-NvRsUndoCase 'tries and attempts as text' $b (New-NvRsRunning $b)
    $b = New-NvRsBefore
    New-NvRsUndoCase 'a job with none of the fields the start adds' $b ([ordered]@{ id = '20261015-120000-ab12'; seq = 7; title = 'Fix the build'; state = 'running'; startedAt = '2026-10-15T03:00:00.0000000Z'; attempts = 1; history = @() })
    New-NvRsUndoCase 'a job that took the carry' $b (New-NvRsRunning $b @{ ultracode = $true; effort = 'max'; permitWaiting = 'x' })
    # --- Stop-ChatqCancelledStart ----------------------------------------------
    function New-NvRsCancelCase([string]$Name, $Before, $Running, [bool]$File = $true, [bool]$WithWas = $true) {
        $in = [ordered]@{ kind = 'cancel'; before = $(if ($WithWas) { $Before } else { $null }); running = $Running; cancelFile = $File }
        [ordered]@{ name = "cancel: $Name"; input = $in }
    }
    $b = New-NvRsBefore
    New-NvRsCancelCase 'a first start cancelled' $b (New-NvRsRunning $b)
    $b = New-NvRsBefore @{ startedAt = '2026-10-15T01:00:00.0000000Z'; attempts = 2 }
    New-NvRsCancelCase 'a later start cancelled: the start before' $b (New-NvRsRunning $b)
    New-NvRsCancelCase 'no was' $b (New-NvRsRunning $b) $true $false
    New-NvRsCancelCase 'no cancel file' $b (New-NvRsRunning $b) $false
    New-NvRsCancelCase 'no cancel file, no was' $b (New-NvRsRunning $b) $false $false
    $b = New-NvRsBefore @{ seq = 12; title = 'A <b> title' }
    New-NvRsCancelCase 'the carry cleared' $b (New-NvRsRunning $b @{ ultracode = $true; effort = 'max' })
}-Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'state' { return (Invoke-NvRsState $In $Name) }
        'files' { return (Invoke-NvRsFiles $In $Name) }
        'read' { return (Invoke-NvRsRead $In $Name) }
        'away' { return (Invoke-NvRsAway $In $Name) }
        'defer' { return (Invoke-NvRsDefer $In $Name) }
        'undo' { return (Invoke-NvRsUndo $In $Name) }
        'cancel' { return (Invoke-NvRsCancel $In $Name) }
        default { throw "run-state: no kind '$($In.kind)'" }
    }
}
