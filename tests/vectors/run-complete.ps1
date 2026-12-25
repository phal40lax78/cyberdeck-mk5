# tests/vectors/run-complete.ps1: native/vectors/run-complete.json.
# The post-run
# of a run: Complete-ChatqJobRun (src/watcher.ps1), the real function, over a
# plan and a world the case scripts, and the `finally` of Invoke-ChatqJob that
# follows it (Write-ChatqRunEnded). Read by
# native/crates/chatq-core/tests/run_complete_vectors.rs, which gives
# chatq_core::runpost::finish the same inputs.
#
# First the retry policy: the outcome's switch, its job fields, its
# alerts and lines, the auto-continue hand-off. Then the rest of the
# function: the outcome read, the cancel file, the permit run's close and its
# start failure, the late window, the new chat's path and title, what the run
# took (tookSay), the chat listed again, shown fresh or its reload offered, the
# worktree line and the history entry the run took leaves.
#
# Stood in for (answer the case's, call recorded in order with what it was
# given): Get-ChatqRunOutcome, Close-ChatqPermitRun, Update-ChatqNewChatPath,
# Update-ChatqHeldTitle, Write-ChatqPermitLog, Get-ChatqLiveSessions,
# Get-ChatqEntryStart (not recorded: it only reads an entry), Get-ChatqRunTook,
# Repair-ChatListed, Get-ChatqIdleSeconds, Show-ChatFresh, Write-ChatReloadRequest,
# Get-ChatqWorktreeStatus, Write-ChatqJobLog, Test-ChatqPromptLanded,
# Get-ChatqLastTurn, Get-ChatqConfig, Complete-ChatqJob (with its `every` flag:
# Add-ChatqRepeat is inside it), Set-ChatqJobState, Step-ChatqAutoStreak,
# Get-ChatqClaudeBlock, Get-ChatqCodexBlock, Get-ChatqClaudeStatus,
# Write-ChatqWatchLog, Save-ChatqWatchState, Write-ChatqBoard,
# Write-ChatqRunEnded and Send-ChatqAlert (into the alerts, not the calls).
# Each that changes the job in memory does so as the function does
# (Complete-ChatqJob and Set-ChatqJobState) or as the case's answer says.
# Run for real: Get-ChatqLane, Update-ChatqBlock, Enter-ChatqOutage,
# Send-ChatqOutageReminder, Block-ChatqLogin, Get-ChatqMaxRetries,
# Get-ChatqAutoStopText, Get-ChatAge, Format-ChatqProvider, Format-ChatqLane,
# Complete-ChatqPermitStartFailure, Save-ChatqJson, Clear-ChatqPermitFailure,
# Confirm-ChatqRunCarry, Format-ChatqWorktreeWork, Get-ChatqQuietMinutes,
# Test-ChatqUserAway and every Test-Path and Remove-Item over the case's own
# data/ (input.files makes them).
#
# The job is written once by the native post-run,
# where PowerShell saves it in each of Complete-ChatqJob,
# Set-ChatqJobState and the tookSay entry. Those saves are what the stood-in
# functions do not do, so no write is in the answer: the Rust runner holds the
# one write to the job the answer gives.
#
# input:
#   job          the job as the run leaves it (runnerPid 4321 set)
#   out          the outcome (Get-ChatqRunOutcome's): kind, reason, excerpt, asks,
#                denied, turns, durationMs, costUsd, model, resetsAt, limitType,
#                assistant, detail, and note/youDenied/hookDenied/permitFailed
#                where it has them
#   launch       out (the launch's refusal is the outcome: the default), run
#                (Get-ChatqRunOutcome answers it) or throws (it throws)
#   cancelled    false, 'file' (a cancel file, removed by the function) or 'stop'
#                (-Stop: the run's ByStop)
#   permit       null, or {dir, runId}: the run had the phone's bridge
#   fresh, stale, wasLive, sendsContinue, prompt, runLen, runStart, run
#                what the plan kept (Ps): run is {hostPids, oldProcess, away,
#                beside, handoverId, tabClosed}
#   files        what the case's data/ holds: {path, dir} or {path, text}
#   culture      en-US or fi-FI; the zone is always Korea Standard Time
#   w            W's seed: {blocked, outage, lastAllowed, probeFails, scannedAt,
#                authAlerted}, each a list of {k, v}
#   ans          every scripted answer: landed, lastTurn (null, 'throws' or
#                {resetsAt}), config, block (null, 'throws' or {until, type}),
#                page (the status page's word), step ({stopped, line}),
#                chatPath ({path, group} or null), heldTitle ({title} or null),
#                live (the registry's entries {Pid, SessionId, Kind, Entrypoint,
#                Start} or 'throws'), listed (Repair-ChatListed's word or
#                'throws'), took ({ultracode, effort} or null), idle (seconds or
#                null), show (null, 'throws' or {OldProcess}), worktree
#                ({changes, commits, error})
#
# %D% in a string is the case's data folder, %DJ% the same as JSON text holds it
# inside a string. The answer is {outcome (done, threw), calls, alerts, job, out,
# w, timeSep, cancelFileGone, permitFailure}: calls and alerts as
# run-start.json's, job and out as the objects they are after, W's maps as pairs
# by key (lane.json's view, with scannedAt), permitFailure the contents of
# data/permit/bridge-failed.json or null. The clock is 2026-10-15T03:00:00Z.

$script:NvRcZone = 'Korea Standard Time'
$script:NvRcNow = '2026-10-15T03:00:00.0000000Z'
$script:NvRcId = '20261015-120000-ab12'

function Get-NvRcStamp([double]$Seconds = 0) {
    $t = [datetime]::Parse($script:NvRcNow, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    return $t.AddTicks([long]($Seconds * 10000000)).ToString('o')
}

function ConvertTo-NvRcLocal($Stamp) {
    if ($null -eq $Stamp) { return $null }
    return [datetime]::Parse([string]$Stamp, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function ConvertTo-NvRcStamp($When) {
    # a time as the answer gives it: UTC round-trip, or $null (Kind set by
    # hand: pwsh 7's ToUniversalTime keeps Kind Local in the zone UTC)
    if ($null -eq $When) { return $null }
    return [datetime]::SpecifyKind(([datetime]$When).ToUniversalTime(), [System.DateTimeKind]::Utc).ToString('o')
}

function Get-NvRcView($Obj) {
    # an object as an ordered table, for the answer
    if ($null -eq $Obj) { return $null }
    $o = [ordered]@{}
    foreach ($p in $Obj.PSObject.Properties) { $o[$p.Name] = $p.Value }
    return $o
}

function Copy-NvRcObject($Obj) {
    # a case's object as a pscustomobject the function may change
    if ($null -eq $Obj) { return $null }
    $o = [ordered]@{}
    foreach ($p in $Obj.PSObject.Properties) { $o[$p.Name] = $p.Value }
    return [pscustomobject]$o
}

function New-NvRcW2($Seed) {
    # W as the watcher holds it, from a case's seed
    $W = New-ChatqWatchState
    if ($null -eq $Seed) { return $W }
    foreach ($e in @($Seed.blocked)) {
        $v = $e.v
        if ($null -ne $v) {
            $b = [pscustomobject]@{ Until = (ConvertTo-NvRcLocal $v.Until); Type = $v.Type; Source = $v.Source }
            if (Get-NvHas $v 'At') { $b | Add-Member -NotePropertyName At -NotePropertyValue (ConvertTo-NvRcLocal $v.At) -Force }
            $v = $b
        }
        $W.blocked[[string]$e.k] = $v
    }
    foreach ($e in @($Seed.outage)) {
        $v = $e.v
        if ($null -ne $v) {
            $v = @{
                Since = (ConvertTo-NvRcLocal $v.Since); Attempts = [int]$v.Attempts; Status = $v.Status; Alerted = [bool]$v.Alerted; Reminded = [bool]$v.Reminded
                LastProbe = (ConvertTo-NvRcLocal $v.LastProbe); NextCheck = (ConvertTo-NvRcLocal $v.NextCheck); AutoJob = $v.AutoJob
            }
        }
        $W.outage[[string]$e.k] = $v
    }
    foreach ($e in @($Seed.lastAllowed)) { $W.lastAllowed[[string]$e.k] = ConvertTo-NvRcLocal $e.v }
    foreach ($e in @($Seed.scannedAt)) { $W.scannedAt[[string]$e.k] = ConvertTo-NvRcLocal $e.v }
    foreach ($e in @($Seed.probeFails)) { $W.probeFails[[string]$e.k] = $(if ($null -eq $e.v) { $null } else { [int]$e.v }) }
    foreach ($e in @($Seed.authAlerted)) { $W.authAlerted[[string]$e.k] = $(if ($null -eq $e.v) { $null } else { [bool]$e.v }) }
    return $W
}

function Get-NvRcWView($W) {
    # W's six maps, each as pairs by key, in the spelling the key has
    $view = [ordered]@{}
    foreach ($m in 'blocked', 'outage', 'lastAllowed', 'probeFails', 'scannedAt', 'authAlerted') {
        $keys = [string[]]@($W[$m].Keys)
        [Array]::Sort($keys, [StringComparer]::Ordinal)
        $view[$m] = @(foreach ($k in $keys) {
                $v = $W[$m][$k]
                if ($m -eq 'blocked' -and $null -ne $v) {
                    $b = [ordered]@{ Until = (ConvertTo-NvRcStamp $v.Until); Type = $v.Type; Source = $v.Source }
                    if ($v.PSObject.Properties['At']) { $b['At'] = ConvertTo-NvRcStamp $v.At }
                    $v = $b
                }
                elseif ($m -eq 'outage' -and $null -ne $v) {
                    $v = [ordered]@{
                        Since = (ConvertTo-NvRcStamp $v.Since); Attempts = [int]$v.Attempts; Status = $v.Status; Alerted = [bool]$v.Alerted; Reminded = [bool]$v.Reminded
                        LastProbe = (ConvertTo-NvRcStamp $v.LastProbe); NextCheck = (ConvertTo-NvRcStamp $v.NextCheck); AutoJob = $v.AutoJob
                    }
                }
                elseif ($m -eq 'lastAllowed' -or $m -eq 'scannedAt') { $v = ConvertTo-NvRcStamp $v }
                [ordered]@{ k = $k; v = $v }
            })
    }
    return $view
}

function Expand-NvRcData($In, [string]$Data) {
    # the input with its data folder in: %D% as a JSON string holds it, %DJ%
    # as the JSON text inside such a string does
    $t = ConvertTo-NvJson $In -Compress
    $j = ConvertTo-NvJson $Data -Compress
    $esc = $j.Substring(1, $j.Length - 2)
    $t = $t.Replace('%DJ%', $esc.Replace('\', '\\')).Replace('%D%', $esc)
    return (Read-NvJson ('{"v":' + $t + '}')).v
}

function Hide-NvRcData($Answer, [string]$Data) {
    $t = ConvertTo-NvJson $Answer -Compress
    $j = ConvertTo-NvJson $Data -Compress
    $t = $t.Replace($j.Substring(1, $j.Length - 2), '%D%')
    return (Read-NvJson ('{"v":' + $t + '}')).v
}

function Get-NvRcRunView($Run) {
    # the run's start record, as run-start.json's Write-ChatqRunEnded call has it
    return [ordered]@{
        hostPids = [int[]]@($Run.HostPids); oldProcess = [string]$Run.OldProcess; away = $Run.Away
        beside = $Run.Beside; handoverId = $Run.HandoverId; tabClosed = [bool]$Run.TabClosed
    }
}

function Invoke-NvRcComplete($In, [string]$Case) {
    $rcData = Enter-NvData $Case
    if ($rcData -match "['\u2018\u2019\u201a\u201b]") { throw "the run-complete vector needs a data folder with no single quote: $rcData" }
    $In = Expand-NvRcData $In $rcData
    $rcA = $In.ans
    $rcCalls = [System.Collections.Generic.List[object]]::new()
    $rcAlerts = [System.Collections.Generic.List[object]]::new()
    function Add-NvRcCall($Call) { $rcCalls.Add($Call) }

    function Get-ChatqRunOutcome {
        param($Job, $Launch, $St, $Proc, $Permit)
        Add-NvRcCall ([ordered]@{ call = 'Get-ChatqRunOutcome'; jobId = [string]$Job.id })
        if ([string]$In.launch -eq 'throws') { throw 'the run''s end cannot be read' }
        return $out
    }
    function Close-ChatqPermitRun {
        param($Job, $Run)
        Add-NvRcCall ([ordered]@{ call = 'Close-ChatqPermitRun'; jobId = [string]$Job.id; runId = [string]$Run.RunId })
        if (Get-ChatField $Job 'permitWaiting') { Set-ChatqProp $Job 'permitWaiting' $null }
        return [pscustomobject]@{ Refused = @(); NoAnswer = @() }
    }
    function Update-ChatqNewChatPath {
        param($Job)
        Add-NvRcCall ([ordered]@{ call = 'Update-ChatqNewChatPath'; jobId = [string]$Job.id })
        if ($null -ne $rcA.chatPath) {
            Set-ChatqProp $Job 'path' $rcA.chatPath.path
            Set-ChatqProp $Job 'group' $rcA.chatPath.group
        }
    }
    function Update-ChatqHeldTitle {
        param($Job)
        Add-NvRcCall ([ordered]@{ call = 'Update-ChatqHeldTitle'; jobId = [string]$Job.id })
        if ($null -ne $rcA.heldTitle) {
            Set-ChatqProp $Job 'title' $rcA.heldTitle.title
            Set-ChatqProp $Job 'titleHeld' $false
        }
    }
    function Write-ChatqPermitLog {
        param([string]$Text)
        Add-NvRcCall ([ordered]@{ call = 'Write-ChatqPermitLog'; text = $Text })
    }
    function Get-ChatqLiveSessions {
        param($ConfigDir, [switch]$RegistryOnly)
        Add-NvRcCall ([ordered]@{ call = 'Get-ChatqLiveSessions'; home = [string]$ConfigDir; registryOnly = [bool]$RegistryOnly })
        if ($rcA.live -is [string] -and $rcA.live -eq 'throws') { throw 'the registry cannot be read' }
        foreach ($e in @($rcA.live)) {
            [pscustomobject]@{ Pid = [int]$e.Pid; SessionId = $e.SessionId; Kind = $e.Kind; Entrypoint = $e.Entrypoint; Start = $e.Start }
        }
    }
    # only reads what the entry says; the call is no part of the contract
    function Get-ChatqEntryStart {
        param($Entry)
        return (ConvertTo-NvRcLocal $Entry.Start)
    }
    function Get-ChatqRunTook {
        param([string]$Path, $From)
        Add-NvRcCall ([ordered]@{ call = 'Get-ChatqRunTook'; path = $Path; from = [long]$From })
        if ($null -eq $rcA.took) { return $null }
        return [pscustomobject]@{ Ultracode = $rcA.took.ultracode; Effort = $rcA.took.effort }
    }
    function Repair-ChatListed {
        param([string]$Path, [string]$SessionId, $Live)
        Add-NvRcCall ([ordered]@{ call = 'Repair-ChatListed'; path = $Path; sessionId = $SessionId; live = [string[]]@(@($Live) | ForEach-Object { [string]$_.SessionId }) })
        if ([string]$rcA.listed -eq 'throws') { throw 'the chat cannot be listed' }
        return [string]$rcA.listed
    }
    function Get-ChatqIdleSeconds {
        Add-NvRcCall ([ordered]@{ call = 'Get-ChatqIdleSeconds' })
        return $rcA.idle
    }
    function Show-ChatFresh {
        param([string]$Via, [string]$SessionId, [string]$Cwd, [string]$Title, [string]$ConfigDir, [string]$Transcript, [int]$Seconds, [bool]$Away, [switch]$Auto, [int[]]$HandoverPids, [string]$JobId)
        Add-NvRcCall ([ordered]@{
                call = 'Show-ChatFresh'; via = $Via; sessionId = $SessionId; cwd = $Cwd; title = $Title; configDir = $ConfigDir; transcript = $Transcript
                seconds = $Seconds; away = $Away; auto = [bool]$Auto; handoverPids = [int[]]@(@($HandoverPids) | Where-Object { $null -ne $_ }); jobId = $JobId
            })
        if ($rcA.show -is [string] -and $rcA.show -eq 'throws') { throw 'the window cannot be asked' }
        if ($null -eq $rcA.show) { return }
        return [pscustomobject]@{ OldProcess = $rcA.show.OldProcess }
    }
    function Write-ChatReloadRequest {
        param([string]$Title, [string]$Cwd, [string]$Kind)
        Add-NvRcCall ([ordered]@{ call = 'Write-ChatReloadRequest'; title = $Title; cwd = $Cwd; kind = $Kind })
    }
    function Get-ChatqWorktreeStatus {
        param($Entry)
        Add-NvRcCall ([ordered]@{ call = 'Get-ChatqWorktreeStatus'; path = [string]$Entry.path; branch = [string]$Entry.branch })
        return @{ Exists = $true; Changes = [int]$rcA.worktree.changes; Ignored = 0; Commits = [int]$rcA.worktree.commits; Tip = $null; Error = $rcA.worktree.error }
    }
    function Write-ChatqJobLog {
        param([string]$Text)
        Add-NvRcCall ([ordered]@{ call = 'Write-ChatqJobLog'; text = $Text })
    }
    function Write-ChatqRunEnded {
        param($Job, [hashtable]$Run)
        Add-NvRcCall ([ordered]@{ call = 'Write-ChatqRunEnded'; jobId = [string]$Job.id; state = [string]$Job.state; run = (Get-NvRcRunView $Run) })
    }
    function Test-ChatqPromptLanded {
        param($Path, $Prompt, $Since, $Provider)
        Add-NvRcCall ([ordered]@{ call = 'Test-ChatqPromptLanded'; path = [string]$Path; prompt = [string]$Prompt; since = [string]$Since; provider = [string]$Provider })
        return [bool]$rcA.landed
    }
    function Get-ChatqLastTurn {
        param($Path)
        Add-NvRcCall ([ordered]@{ call = 'Get-ChatqLastTurn'; path = [string]$Path })
        if ($rcA.lastTurn -is [string] -and $rcA.lastTurn -eq 'throws') { throw 'the transcript cannot be read' }
        if ($null -eq $rcA.lastTurn) { return $null }
        return [pscustomobject]@{ ResetsAt = (ConvertTo-NvRcLocal $rcA.lastTurn.resetsAt) }
    }
    function Get-ChatqConfig {
        Add-NvRcCall ([ordered]@{ call = 'Get-ChatqConfig' })
        return $rcA.config
    }
    function Complete-ChatqJob {
        param($Job, [string]$State, $Result, [string]$Why, [switch]$Existing)
        Add-NvRcCall ([ordered]@{ call = 'Complete-ChatqJob'; state = $State; result = (Get-NvRcView $Result); why = $Why; existing = [bool]$Existing; every = [bool](Get-ChatField $Job 'every') })
        Set-ChatqProp $Job 'result' $Result
        Set-ChatqProp $Job 'endedAt' (Get-ChatqStamp)
        Set-ChatqProp $Job 'endLen' $null
        Set-ChatqProp $Job 'runnerPid' $null
        $Job.state = $State
        $Job.history = @(@($Job.history) + [pscustomobject]@{ at = (Get-ChatqStamp); state = $State; why = $Why })
        if ($Existing) { return $true }
    }
    function Set-ChatqJobState {
        param($Job, [string]$State, [string]$Why, [switch]$Existing)
        Add-NvRcCall ([ordered]@{ call = 'Set-ChatqJobState'; state = $State; why = $Why; existing = [bool]$Existing })
        $Job.state = $State
        $Job.history = @(@($Job.history) + [pscustomobject]@{ at = (Get-ChatqStamp); state = $State; why = $Why })
        if ($Existing) { return $true }
    }
    # the one write the native post-run makes: tookSay's -Existing save is no
    # call of the contract (the move above it is, as a call of its own)
    function Save-ChatqJob { param($Job, [switch]$Existing) return $true }
    function Step-ChatqAutoStreak {
        param($Job)
        Add-NvRcCall ([ordered]@{ call = 'Step-ChatqAutoStreak'; jobId = [string]$Job.id; state = [string]$Job.state })
        if ($rcA.step.stopped) {
            Write-ChatqWatchLog ([string]$rcA.step.line)
            return $true
        }
        return $false
    }
    function Get-NvRcBlock([string]$Name, [string]$ConfigDir) {
        Add-NvRcCall ([ordered]@{ call = $Name; home = $ConfigDir })
        $b = $rcA.block
        if ($b -is [string] -and $b -eq 'throws') { throw 'the files cannot be read' }
        if ($null -eq $b) { return $null }
        return [pscustomobject]@{ Until = (ConvertTo-NvRcLocal $b.until); Type = $b.type; Source = 'transcript'; At = $null }
    }
    function Get-ChatqClaudeBlock { param([string]$ConfigDir) return (Get-NvRcBlock 'Get-ChatqClaudeBlock' $ConfigDir) }
    function Get-ChatqCodexBlock { param([string]$ConfigDir) return (Get-NvRcBlock 'Get-ChatqCodexBlock' $ConfigDir) }
    function Get-ChatqClaudeStatus {
        Add-NvRcCall ([ordered]@{ call = 'Get-ChatqClaudeStatus' })
        return $rcA.page
    }
    function Write-ChatqWatchLog {
        param([string]$Text)
        Add-NvRcCall ([ordered]@{ call = 'Write-ChatqWatchLog'; text = $Text })
    }
    function Save-ChatqWatchState { param($W) Add-NvRcCall ([ordered]@{ call = 'Save-ChatqWatchState' }) }
    function Write-ChatqBoard { Add-NvRcCall ([ordered]@{ call = 'Write-ChatqBoard' }) }
    function Send-ChatqAlert {
        param([string]$AlertEvent, [string]$Text, [int]$Priority = 0, [switch]$Loud, $Job)
        $rcAlerts.Add([ordered]@{ event = $AlertEvent; text = $Text; priority = $Priority; loud = [bool]$Loud })
        return $true
    }
    # Get-ChatAge's own body with its [datetime]::Now the pinned clock, which
    # no vector can set (as overlay-rows does)
    $rcAgeDef = (Get-Command Get-ChatAge -CommandType Function).Definition
    if (-not $rcAgeDef.Contains('[datetime]::Now')) { throw 'Get-ChatAge reads no [datetime]::Now' }
    Set-Item -Path function:local:Get-ChatAge -Value ([scriptblock]::Create($rcAgeDef.Replace('[datetime]::Now', '(Get-Date)')))

    $job = Copy-NvRcObject $In.job
    $out = Copy-NvRcObject $In.out
    $cancel = Join-Path $script:ChatqQueueDir "$($script:NvRcId).cancel"
    $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
    foreach ($f in @($In.files)) {
        if ($f.dir) { $null = New-Item -ItemType Directory -Path ([string]$f.path) -Force }
        else {
            $null = New-Item -ItemType Directory -Path (Split-Path -Parent ([string]$f.path)) -Force
            [IO.File]::WriteAllText([string]$f.path, [string]$f.text, $script:NvUtf8)
        }
    }
    if ([string]$In.cancelled -eq 'file') { [IO.File]::WriteAllText($cancel, '', $script:NvUtf8) }
    $W = New-NvRcW2 $(if (Get-NvHas $In 'w') { $In.w } else { $null })
    $rcRun = @{
        HostPids = [int[]]@($In.run.hostPids); OldProcess = [string]$In.run.oldProcess; Away = $In.run.away
        Beside = $In.run.beside; HandoverId = $In.run.handoverId; TabClosed = [bool]$In.run.tabClosed
    }
    # the job as the start found it (Start-ChatqJobRun's $was), only in a case that has one
    $rcWas = $null
    if (Get-NvHas $In 'was') {
        $rcWas = @{ StartedAt = $In.was.startedAt; Attempts = [int]$In.was.attempts; DeferredSince = $In.was.deferredSince
            DeferWhy = $In.was.deferWhy; DeferSince = $In.was.deferSince; DeferNote = $In.was.deferNote; DeferTries = $In.was.deferTries }
    }
    $ran = @{ ByStop = ([string]$In.cancelled -eq 'stop'); St = $null; Proc = $null }
    $script:NvRcThrew = $false
    Use-NvCulture ([string]$In.culture) {
        Use-NvTimeZone $script:NvRcZone {
            Use-NvClock $script:NvRcNow {
                $plan = [pscustomobject]@{
                    Job = $job; Lane = (Get-ChatqLane $job); Cancel = $cancel
                    Permit = $(if ($null -ne $In.permit) { [pscustomobject]@{ Dir = [string]$In.permit.dir; RunId = [string]$In.permit.runId } } else { $null })
                    Launch = [pscustomobject]@{ Out = $(if ([string]$In.launch -eq 'out') { $out } else { $null }) }
                    Ps = [pscustomobject]@{
                        SendsContinue = [bool]$In.sendsContinue; Fresh = [bool]$In.fresh; WasLive = [bool]$In.wasLive; Stale = [bool]$In.stale
                        Run = $rcRun; RunStart = (ConvertTo-NvRcLocal $In.runStart); RunLen = $In.runLen; Prompt = [string]$In.prompt
                        Was = $rcWas
                    }
                }
                # Invoke-ChatqJob's second half and its finally
                try {
                    try { Complete-ChatqJobRun $W $plan $ran }
                    finally { Write-ChatqRunEnded $plan.Job $plan.Ps.Run }
                }
                catch { $script:NvRcThrew = $true }
            }
        }
    }
    $timeSep = Use-NvCulture ([string]$In.culture) { ([datetime]'2000-01-01T10:20:00').ToString('HH:mm').Substring(2, 1) }
    $rcFail = $script:ChatqPermitFailPath
    $rcFailure = $(if (Test-Path -LiteralPath $rcFail) { Read-NvJson ([IO.File]::ReadAllText($rcFail, $script:NvUtf8)) } else { $null })
    $rcAnswer = [ordered]@{
        outcome = $(if ($script:NvRcThrew) { 'threw' } else { 'done' }); calls = @($rcCalls); alerts = @($rcAlerts)
        job = (Get-NvRcView $job); out = $(if ([string]$In.launch -eq 'throws') { $null } else { Get-NvRcView $out }); w = (Get-NvRcWView $W); timeSep = $timeSep
        cancelFileGone = (-not (Test-Path -LiteralPath $cancel)); permitFailure = $rcFailure
    }
    return (Hide-NvRcData $rcAnswer $rcData)
}

function Get-NvRcKeys($Table) {
    # a case's overrides in a key order of their own: a hashtable's is not the same
    # in both PowerShells, and the input is written as it is walked
    $keys = [string[]]@($Table.Keys)
    [Array]::Sort($keys, [StringComparer]::Ordinal)
    return ,$keys
}

function New-NvRcJob($More) {
    $j = [ordered]@{
        id = $script:NvRcId; seq = 7; kind = 'prompt'; provider = 'claude'; title = 'Fix the build'; state = 'running'
        sessionId = $null; cwd = 'C:\work'; path = 'C:\proj\chat.jsonl'; group = 'proj'; home = $null
        attempts = 1; history = @(); startedAt = (Get-NvRcStamp -300); runnerPid = 4321; noProgress = 0; netRetries = 0
    }
    if ($More) { foreach ($k in (Get-NvRcKeys $More)) { $j[$k] = $More[$k] } }
    return $j
}

function New-NvRcOut($More) {
    $o = [ordered]@{
        kind = 'done'; reason = $null; excerpt = 'All done'; asks = $false; denied = @(); turns = 3; durationMs = 1000
        costUsd = 0.1; model = 'opus'; resetsAt = $null; limitType = $null; assistant = 2; detail = $null
    }
    if ($More) { foreach ($k in (Get-NvRcKeys $More)) { $o[$k] = $More[$k] } }
    return $o
}

function New-NvRcAns($More) {
    $a = [ordered]@{
        landed = $true; lastTurn = $null; config = [ordered]@{ other = 1 }; block = $null; page = $null
        step = [ordered]@{ stopped = $false; line = $null }
        chatPath = $null; heldTitle = $null; live = @(); listed = 'listed'; took = $null; idle = $null; show = $null
        worktree = [ordered]@{ changes = 0; commits = 0; error = $null }
    }
    if ($More) { foreach ($k in (Get-NvRcKeys $More)) { $a[$k] = $More[$k] } }
    return $a
}

function New-NvRcCase([string]$Name, $Job = $null, $Out = $null, $Ans = $null, $More = $null) {
    # Job, Out, Ans: fields over the defaults; More: any other input key
    $in = [ordered]@{
        job = (New-NvRcJob $Job); out = (New-NvRcOut $Out); launch = 'out'; cancelled = $false; permit = $null; files = @()
        fresh = $false; stale = $false; wasLive = $false; sendsContinue = $false; runLen = $null; runStart = (Get-NvRcStamp -300)
        run = [ordered]@{ hostPids = @(); oldProcess = 'none'; away = $null; beside = $null; handoverId = $null; tabClosed = $false }
        prompt = 'Do the thing'; culture = 'en-US'; ans = (New-NvRcAns $Ans)
    }
    if ($More) { foreach ($k in (Get-NvRcKeys $More)) { $in[$k] = $More[$k] } }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvRcP($Key, $Value) { return [ordered]@{ k = $Key; v = $Value } }

function New-NvRcW($Blocked = @(), $Outage = @(), $LastAllowed = @(), $ProbeFails = @(), $ScannedAt = @(), $Auth = @()) {
    return [ordered]@{ blocked = @($Blocked); outage = @($Outage); lastAllowed = @($LastAllowed); probeFails = @($ProbeFails); scannedAt = @($ScannedAt); authAlerted = @($Auth) }
}

function New-NvRcBlocked([double]$Until, $Type = 'five_hour', $Source = 'probe', $At = $null) {
    $b = [ordered]@{ Until = (Get-NvRcStamp $Until); Type = $Type; Source = $Source }
    if ($null -ne $At) { $b['At'] = (Get-NvRcStamp $At) }
    return $b
}

function New-NvRcOutage([double]$Since, [double]$Next, [int]$Attempts = 1, $Status = $null, [bool]$Alerted = $true, [bool]$Reminded = $false) {
    return [ordered]@{
        Since = (Get-NvRcStamp $Since); Attempts = $Attempts; Status = $Status; Alerted = $Alerted; Reminded = $Reminded
        LastProbe = (Get-NvRcStamp $Since); NextCheck = (Get-NvRcStamp $Next); AutoJob = $null
    }
}

Register-NvVector -Name 'run-complete' -About 'The post-run of a run: Complete-ChatqJobRun (src/watcher.ps1) over a plan and a world the case scripts, and the Write-ChatqRunEnded that ends Invoke-ChatqJob. It pins the retry policy and the auto-continue hand-off, and the rest: the outcome read, the cancel file, the permit run and its start failure, the late window, the new chat path and held title, what the run took, the chat listed again, shown fresh or its reload offered, the worktree line. input: job, out (the outcome), launch (out, run, throws), cancelled (false, file, stop), permit ({dir, runId} or null), fresh, stale, wasLive, sendsContinue, runLen, runStart, run ({hostPids, oldProcess, away, beside, handoverId, tabClosed}), prompt, files ({path, dir} or {path, text} of the case''s data/; %D% is it), culture (en-US or fi-FI), w (blocked, outage, lastAllowed, probeFails, scannedAt, authAlerted: lists of {k, v}), ans (landed, lastTurn, config, block, page, step, chatPath, heldTitle, live, listed, took, idle, show, worktree: each leaf stood in for, its call recorded in order with what it was given; Get-ChatqLane, Update-ChatqBlock, Enter-ChatqOutage, Block-ChatqLogin, Get-ChatqMaxRetries, Get-ChatqAutoStopText, Get-ChatAge, Complete-ChatqPermitStartFailure, Confirm-ChatqRunCarry and Test-ChatqUserAway run for real) -> {outcome (done, threw), calls, alerts, job, out, w, timeSep, cancelFileGone, permitFailure}. The zone is Korea Standard Time, the clock 2026-10-15T03:00:00Z. Rust: runpost::finish' -Cases {
    $hr = 3600
    $day = 86400
    $limitOut = { param($More) $o = [ordered]@{ kind = 'limited'; reason = 'usage limit'; limitType = 'five_hour'; assistant = 0; resetsAt = (Get-NvRcStamp (2 * 3600)) }; if ($More) { foreach ($k in (Get-NvRcKeys $More)) { $o[$k] = $More[$k] } }; $o }
    # --- done -------------------------------------------------------------------
    New-NvRcCase 'done: how long, the turns and the reply' @{} @{ kind = 'done' }
    New-NvRcCase 'done with no turns and no reply' @{} @{ turns = $null; excerpt = '' }
    New-NvRcCase 'done with 0 turns' @{} @{ turns = 0 }
    New-NvRcCase 'done that ended on a question' @{} @{ asks = $true }
    New-NvRcCase 'done with a note, a hook and denials' @{} @{ note = 'cut off as the run ended: npm run dev'; hookDenied = @('Bash'); youDenied = @('Edit', 'Write') }
    New-NvRcCase 'done with one denial as a name' @{} @{ youDenied = 'Edit' }
    New-NvRcCase 'done with an empty list of denials' @{} @{ youDenied = @(); hookDenied = @() }
    New-NvRcCase 'done in 10 seconds is under a minute' @{ startedAt = (Get-NvRcStamp -10) }
    New-NvRcCase 'done in a minute' @{ startedAt = (Get-NvRcStamp -60) }
    New-NvRcCase 'done in 59 minutes' @{ startedAt = (Get-NvRcStamp -3599) }
    New-NvRcCase 'done in an hour' @{ startedAt = (Get-NvRcStamp -3600) }
    New-NvRcCase 'done in 2 hours' @{ startedAt = (Get-NvRcStamp (-2 * $hr - 5)) }
    New-NvRcCase 'done in 3 days' @{ startedAt = (Get-NvRcStamp (-3 * $day)) }
    New-NvRcCase 'done in 45 days' @{ startedAt = (Get-NvRcStamp (-45 * $day)) }
    New-NvRcCase 'done in 400 days' @{ startedAt = (Get-NvRcStamp (-400 * $day)) }
    New-NvRcCase 'done with no start: no duration' @{ startedAt = $null }
    New-NvRcCase 'done with a start that names no time' @{ startedAt = 'garbage' }
    New-NvRcCase 'done with a start in the future' @{ startedAt = (Get-NvRcStamp 60) }
    New-NvRcCase 'done in capitals goes the same' @{} @{ kind = 'DONE' }
    New-NvRcCase 'done, a title with markup' @{ title = 'A <b> & ''c''' }
    New-NvRcCase 'done, a title of Hangul' @{ title = (U '\uc791\uc5c5 \uc644\ub8cc') }
    New-NvRcCase 'done under a cancel file: still done, the window must reload' @{} @{} $null @{ cancelled = 'file'; wasLive = $true }
    New-NvRcCase 'done under a stop: still done' @{} @{} $null @{ cancelled = 'stop' }
    New-NvRcCase 'a limit with a window is not shown it' @{} @{ kind = 'limited'; reason = 'usage limit'; resetsAt = (Get-NvRcStamp 7200); assistant = 1 } $null @{ wasLive = $true }
    # --- needs-input ------------------------------------------------------------
    New-NvRcCase 'needs input: the reason and the reply' @{} @{ kind = 'needs-input'; reason = 'stopped at the turn limit'; asks = $true }
    New-NvRcCase 'needs input with a note, no reply' @{} @{ kind = 'needs-input'; reason = 'waiting for you'; excerpt = ''; note = 'cut off: agent' }
    New-NvRcCase 'needs input with a note and a reply' @{} @{ kind = 'needs-input'; reason = 'waiting for you'; note = 'cut off: agent' }
    New-NvRcCase 'needs input under a cancel file in a window: reload' @{} @{ kind = 'needs-input'; reason = 'stopped at the turn limit' } $null @{ cancelled = 'file'; wasLive = $true }
    New-NvRcCase 'needs input under a stop' @{} @{ kind = 'needs-input'; reason = 'stopped at the turn limit' } $null @{ cancelled = 'stop' }
    New-NvRcCase 'needs input with no reason' @{} @{ kind = 'needs-input'; reason = $null }
    # --- failed and the rest ----------------------------------------------------
    New-NvRcCase 'failed: the reason' @{} @{ kind = 'failed'; reason = 'exit code 1' }
    New-NvRcCase 'failed with no reason' @{} @{ kind = 'failed'; reason = $null }
    New-NvRcCase 'failed under a cancel file: cancelled, no alert' @{} @{ kind = 'failed'; reason = 'exit code 1' } $null @{ cancelled = 'file' }
    New-NvRcCase 'failed under a stop: cancelled, no alert' @{} @{ kind = 'failed'; reason = 'timeout' } $null @{ cancelled = 'stop' }
    New-NvRcCase 'a kind nobody knows is failed' @{} @{ kind = 'weird'; reason = 'what' }
    New-NvRcCase 'no kind is failed' @{} @{ kind = $null; reason = 'what' }
    New-NvRcCase 'a run that did not break resets its count' @{ noProgress = 3; netRetries = 2 } @{ kind = 'failed'; reason = 'exit code 1' }
    New-NvRcCase 'a cancelled run leaves the count' @{ noProgress = 3; netRetries = 2 } @{ kind = 'failed'; reason = 'exit code 1' } $null @{ cancelled = 'stop' }
    # --- limited ----------------------------------------------------------------
    New-NvRcCase 'limited: the reset, the prompt landed' @{} (& $limitOut @{}) $null @{ w = (New-NvRcW) }
    New-NvRcCase 'limited: the prompt did not land' @{} (& $limitOut @{}) @{ landed = $false }
    New-NvRcCase 'limited: the prompt landed and was a continue' @{} (& $limitOut @{}) $null @{ sendsContinue = $true }
    New-NvRcCase 'limited: replies came before it broke' @{ noProgress = 3 } (& $limitOut @{ assistant = 4 })
    New-NvRcCase 'limited: no reply, the count goes on' @{ noProgress = 2 } (& $limitOut @{ assistant = 0 })
    New-NvRcCase 'limited: no reply, the count as text' @{ noProgress = '2' } (& $limitOut @{ assistant = 0 })
    New-NvRcCase 'limited: no reply, no count yet' @{ noProgress = $null } (& $limitOut @{ assistant = 0 })
    New-NvRcCase 'limited: the cap is met: given up' @{ noProgress = 4 } (& $limitOut @{ assistant = 0 })
    New-NvRcCase 'limited: the cap is met, an auto job that stops' @{ noProgress = 4; auto = $true } (& $limitOut @{ assistant = 0 }) @{ step = [ordered]@{ stopped = $true; line = 'auto-continue stopped for sid-1: 2 in a row failed' } }
    New-NvRcCase 'limited: the cap is met, an auto job that goes on' @{ noProgress = 4; auto = $true } (& $limitOut @{ assistant = 0 })
    New-NvRcCase 'limited: the cap from config, 2' @{ noProgress = 1 } (& $limitOut @{ assistant = 0 }) @{ config = [ordered]@{ maxRetries = 2 } }
    New-NvRcCase 'limited: the cap from config, 2, not yet' @{ noProgress = 0 } (& $limitOut @{ assistant = 0 }) @{ config = [ordered]@{ maxRetries = 2 } }
    New-NvRcCase 'limited: a cap of 0 is the default' @{ noProgress = 3 } (& $limitOut @{ assistant = 0 }) @{ config = [ordered]@{ maxRetries = 0 } }
    New-NvRcCase 'limited: a cap of text is cast' @{ noProgress = 2 } (& $limitOut @{ assistant = 0 }) @{ config = [ordered]@{ maxRetries = '3' } }
    New-NvRcCase 'limited: a cap that will not cast: thrown' @{ noProgress = 2 } (& $limitOut @{ assistant = 0 }) @{ config = [ordered]@{ maxRetries = 'many' } }
    New-NvRcCase 'limited: a count that will not cast: thrown' @{ noProgress = 'x' } (& $limitOut @{ assistant = 0 })
    New-NvRcCase 'limited: a reply count that will not cast: thrown' @{} (& $limitOut @{ assistant = 'x' })
    New-NvRcCase 'limited: a blank count, an edition''s own' @{ noProgress = ' ' } (& $limitOut @{ assistant = 0 })
    New-NvRcCase 'limited: the type is kept' @{} (& $limitOut @{ limitType = 'seven_day' })
    New-NvRcCase 'limited: no type' @{} (& $limitOut @{ limitType = $null })
    New-NvRcCase 'limited: the lane held a later limit, now this one' @{} (& $limitOut @{}) $null @{ w = (New-NvRcW @(New-NvRcP 'claude' (New-NvRcBlocked 9000 'five_hour' 'probe' -600))) }
    New-NvRcCase 'limited: lastAllowed cleared for the lane and its models' @{} (& $limitOut @{}) $null @{ w = (New-NvRcW -LastAllowed @((New-NvRcP 'claude' (Get-NvRcStamp -60)), (New-NvRcP 'claude|opus' (Get-NvRcStamp -60)), (New-NvRcP 'CLAUDE|Sonnet' (Get-NvRcStamp -60)), (New-NvRcP 'claude2|x' (Get-NvRcStamp -60)), (New-NvRcP 'codex' (Get-NvRcStamp -60)))) }
    New-NvRcCase 'limited: a lane of its own home' @{ home = 'C:\Users\a\.claude2' } (& $limitOut @{}) $null @{ w = (New-NvRcW -LastAllowed @((New-NvRcP 'claude|C:\Users\a\.claude2' (Get-NvRcStamp -60)), (New-NvRcP 'claude|C:\Users\a\.claude2|opus' (Get-NvRcStamp -60)), (New-NvRcP 'claude' (Get-NvRcStamp -60)), (New-NvRcP 'claude|C:\Users\a\.claude3|opus' (Get-NvRcStamp -60)))) }
    New-NvRcCase 'limited: a lastAllowed already null' @{} (& $limitOut @{}) $null @{ w = (New-NvRcW -LastAllowed @((New-NvRcP 'claude|opus' $null))) }
    New-NvRcCase 'limited: the reset is past: 15 minutes' @{} (& $limitOut @{ resetsAt = (Get-NvRcStamp -60) })
    New-NvRcCase 'limited: the reset is now: 15 minutes' @{} (& $limitOut @{ resetsAt = (Get-NvRcStamp 0) })
    New-NvRcCase 'limited: the reset is in 5 hours, in fi-FI' @{} (& $limitOut @{ resetsAt = (Get-NvRcStamp (5 * $hr + 1800)) }) $null @{ culture = 'fi-FI' }
    New-NvRcCase 'limited: the reset names no time: the last turn' @{} (& $limitOut @{ resetsAt = 'soon' }) @{ lastTurn = [ordered]@{ resetsAt = (Get-NvRcStamp (3 * $hr)) } }
    New-NvRcCase 'limited: no reset: the last turn''s' @{} (& $limitOut @{ resetsAt = $null }) @{ lastTurn = [ordered]@{ resetsAt = (Get-NvRcStamp (3 * $hr)) } }
    New-NvRcCase 'limited: no reset, the last turn has none: the files' @{} (& $limitOut @{ resetsAt = $null }) @{ lastTurn = [ordered]@{ resetsAt = $null }; block = [ordered]@{ until = (Get-NvRcStamp (4 * $hr)); type = 'five_hour' } }
    New-NvRcCase 'limited: no reset, no last turn: the files' @{} (& $limitOut @{ resetsAt = $null }) @{ block = [ordered]@{ until = (Get-NvRcStamp (4 * $hr)); type = 'five_hour' } }
    New-NvRcCase 'limited: the files say nothing: 15 minutes' @{} (& $limitOut @{ resetsAt = $null }) @{ block = $null }
    New-NvRcCase 'limited: the files say a time past: 15 minutes' @{} (& $limitOut @{ resetsAt = $null }) @{ block = [ordered]@{ until = (Get-NvRcStamp -600); type = 'five_hour' } }
    New-NvRcCase 'limited: the files are older than the limit the lane holds' @{} (& $limitOut @{ resetsAt = $null }) @{ block = [ordered]@{ until = (Get-NvRcStamp (2 * $hr)); type = 'five_hour' } } @{ w = (New-NvRcW @(New-NvRcP 'claude' (New-NvRcBlocked (3 * $hr)))) }
    New-NvRcCase 'limited: the files are newer than the limit the lane holds' @{} (& $limitOut @{ resetsAt = $null }) @{ block = [ordered]@{ until = (Get-NvRcStamp (4 * $hr)); type = 'five_hour' } } @{ w = (New-NvRcW @(New-NvRcP 'claude' (New-NvRcBlocked (3 * $hr)))) }
    New-NvRcCase 'limited: the files say nothing, the lane holds a limit' @{} (& $limitOut @{ resetsAt = $null }) @{ block = $null } @{ w = (New-NvRcW @(New-NvRcP 'claude' (New-NvRcBlocked (3 * $hr)))) }
    New-NvRcCase 'limited: the files say nothing, the lane''s limit is past' @{} (& $limitOut @{ resetsAt = $null }) @{ block = $null } @{ w = (New-NvRcW @(New-NvRcP 'claude' (New-NvRcBlocked -600))) }
    New-NvRcCase 'limited: the lane''s limit entry was cleared' @{} (& $limitOut @{ resetsAt = $null }) @{ block = $null } @{ w = (New-NvRcW @(New-NvRcP 'claude' $null)) }
    New-NvRcCase 'limited: a lane key in another case keeps its spelling' @{} (& $limitOut @{}) $null @{ w = (New-NvRcW @(New-NvRcP 'Claude' (New-NvRcBlocked 100))) }
    New-NvRcCase 'limited: the scan stamps the lane, and not another' @{} (& $limitOut @{ resetsAt = $null }) @{ block = [ordered]@{ until = (Get-NvRcStamp (4 * $hr)); type = 'five_hour' } } @{ w = (New-NvRcW -ScannedAt @((New-NvRcP 'claude' (Get-NvRcStamp -60)), (New-NvRcP 'codex' (Get-NvRcStamp -60)))) }
    New-NvRcCase 'limited: a reset needs no scan' @{} (& $limitOut @{}) $null @{ w = (New-NvRcW -ScannedAt @((New-NvRcP 'claude' (Get-NvRcStamp -60)))) }
    New-NvRcCase 'limited: the last turn cannot be read: thrown' @{} (& $limitOut @{ resetsAt = $null }) @{ lastTurn = 'throws' }
    New-NvRcCase 'limited: the files cannot be read: thrown' @{} (& $limitOut @{ resetsAt = $null }) @{ block = 'throws' }
    New-NvRcCase 'limited: a codex job asks no last turn, reads its files' @{ provider = 'codex' } (& $limitOut @{ resetsAt = $null }) @{ block = [ordered]@{ until = (Get-NvRcStamp (4 * $hr)); type = 'weekly' } }
    New-NvRcCase 'limited: a codex job of a home' @{ provider = 'codex'; home = 'C:\Users\a\.codex2' } (& $limitOut @{ resetsAt = $null }) @{ block = $null }
    New-NvRcCase 'limited: a provider in capitals is claude' @{ provider = 'Claude' } (& $limitOut @{ resetsAt = $null }) @{ lastTurn = [ordered]@{ resetsAt = (Get-NvRcStamp (3 * $hr)) } }
    New-NvRcCase 'limited: an auto job is continued, not asked again' @{ auto = $true } (& $limitOut @{})
    New-NvRcCase 'limited: an auto job that sent a continue' @{ auto = $true; autoContinue = $true; retryAs = 'continue' } (& $limitOut @{}) $null @{ sendsContinue = $true }
    New-NvRcCase 'limited: cancelled by a stop' @{ noProgress = 3 } (& $limitOut @{}) $null @{ cancelled = 'stop' }
    New-NvRcCase 'limited: cancelled by a cancel file' @{} (& $limitOut @{}) $null @{ cancelled = 'file' }
    New-NvRcCase 'limited: a title with markup, the alert' @{ title = 'A <b> & ''c''' } (& $limitOut @{})
    # --- overloaded -------------------------------------------------------------
    $over = @{ kind = 'overloaded'; reason = 'API Error: 529'; assistant = 0 }
    New-NvRcCase 'overloaded: Claude, the page says nothing' @{} $over @{ page = $null }
    New-NvRcCase 'overloaded: Claude, the page says major outage' @{} $over @{ page = 'major_outage' }
    New-NvRcCase 'overloaded: Claude, the page says nothing but empty' @{} $over @{ page = '' }
    New-NvRcCase 'overloaded: Codex waits for Codex' @{ provider = 'codex' } $over $null
    New-NvRcCase 'overloaded: Codex of a home' @{ provider = 'codex'; home = 'C:\Users\a\.codex2' } $over
    New-NvRcCase 'overloaded: a lane of a home' @{ home = 'C:\Users\a\.claude2' } $over @{ page = 'degraded_performance' }
    New-NvRcCase 'overloaded: the outage was entered, no second alert' @{} $over @{ page = 'major_outage' } @{ w = (New-NvRcW -Outage @(New-NvRcP 'claude' (New-NvRcOutage -120 -60 2 'major_outage' $true))) }
    New-NvRcCase 'overloaded: the fifth try' @{} $over @{ page = 'major_outage' } @{ w = (New-NvRcW -Outage @(New-NvRcP 'claude' (New-NvRcOutage -120 -60 4 'major_outage' $true))) }
    New-NvRcCase 'overloaded: past 6 hours, the reminder' @{} $over @{ page = 'major_outage' } @{ w = (New-NvRcW -Outage @(New-NvRcP 'claude' (New-NvRcOutage (-7 * $hr) -60 3 'major_outage' $true))) }
    New-NvRcCase 'overloaded: past 6 hours, reminded already' @{} $over @{ page = 'major_outage' } @{ w = (New-NvRcW -Outage @(New-NvRcP 'claude' (New-NvRcOutage (-7 * $hr) -60 3 'major_outage' $true $true))) }
    New-NvRcCase 'overloaded: Codex past 6 hours' @{ provider = 'codex' } $over $null @{ w = (New-NvRcW -Outage @(New-NvRcP 'codex' (New-NvRcOutage (-7 * $hr) -60 3 $null $true))) }
    New-NvRcCase 'overloaded: in fi-FI' @{} $over @{ page = 'major_outage' } @{ culture = 'fi-FI' }
    New-NvRcCase 'overloaded: no reason' @{} @{ kind = 'overloaded'; reason = $null; assistant = 0 } @{ page = $null }
    New-NvRcCase 'overloaded: the cap is met: given up' @{ noProgress = 4 } $over
    New-NvRcCase 'overloaded: cancelled by a stop' @{} $over $null @{ cancelled = 'stop' }
    New-NvRcCase 'overloaded: cancelled by a cancel file' @{} $over $null @{ cancelled = 'file' }
    New-NvRcCase 'overloaded: the prompt landed' @{} $over @{ landed = $true }
    New-NvRcCase 'overloaded: the prompt did not land' @{} $over @{ landed = $false }
    # --- held -------------------------------------------------------------------
    # was: what the start changed (Start-ChatqJobRun's $was); the job stands as the start left it
    $heldOut = @{ kind = 'held'; reason = "VS Code's Codex extension has this chat open"; assistant = 0 }
    $heldWas = { param($Why = $null, $Tries = $null, $Since = $null) [ordered]@{ startedAt = (Get-NvRcStamp -3600); attempts = 1; deferredSince = $Since; deferWhy = $Why; deferSince = $null; deferNote = $null; deferTries = $Tries } }
    $heldJob = @{ provider = 'codex'; attempts = 2; noProgress = 1; netRetries = 2; history = @([ordered]@{ at = (Get-NvRcStamp -300); state = 'running'; why = 'started' }) }
    New-NvRcCase 'held: back in the queue, a minute on, the alert once' $heldJob $heldOut $null @{ was = (& $heldWas) }
    New-NvRcCase 'held: the hold goes on, no alert, two minutes' ($heldJob + @{ deferWhy = 'codex-held'; deferTries = 1 }) $heldOut $null @{ was = (& $heldWas 'codex-held' 1 (Get-NvRcStamp -120)) }
    New-NvRcCase 'held: the third look, five minutes' ($heldJob + @{ deferWhy = 'codex-held'; deferTries = 2 }) $heldOut $null @{ was = (& $heldWas 'codex-held' 2 (Get-NvRcStamp -300)) }
    New-NvRcCase 'held: after another wait, the alert' $heldJob $heldOut $null @{ was = (& $heldWas 'in-use' 3 (Get-NvRcStamp -300)) }
    New-NvRcCase 'held: a prompt that never landed stays itself' ($heldJob + @{ retryAs = 'continue'; autoContinue = $true }) $heldOut @{ landed = $true } @{ was = (& $heldWas) }
    New-NvRcCase 'held: 24 hours on, given up' $heldJob $heldOut $null @{ was = (& $heldWas 'codex-held' 9 (Get-NvRcStamp (-25 * $hr))) }
    New-NvRcCase 'held: 24 hours of another wait, given up with no hold alert' $heldJob $heldOut $null @{ was = (& $heldWas 'in-use' 3 (Get-NvRcStamp (-25 * $hr))) }
    New-NvRcCase 'held: cancelled by a stop' $heldJob $heldOut $null @{ cancelled = 'stop'; was = (& $heldWas) }
    New-NvRcCase 'held: cancelled by a cancel file' $heldJob $heldOut $null @{ cancelled = 'file'; was = (& $heldWas) }
    New-NvRcCase 'held: in a window, not shown fresh' $heldJob $heldOut $null @{ wasLive = $true; was = (& $heldWas) }
    New-NvRcCase 'held: an auto job takes no hand-off' ($heldJob + @{ auto = $true }) $heldOut $null @{ was = (& $heldWas) }
    # --- network ----------------------------------------------------------------
    $net = @{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 0 }
    New-NvRcCase 'network: the first drop, back in a minute' @{} $net
    New-NvRcCase 'network: the second, in 2' @{ netRetries = 1 } $net
    New-NvRcCase 'network: the third, in 5' @{ netRetries = 2 } $net
    New-NvRcCase 'network: the fourth is given up' @{ netRetries = 3 } $net
    New-NvRcCase 'network: a count as text' @{ netRetries = '2' } $net
    New-NvRcCase 'network: a count of -1 reads its index from the end' @{ netRetries = -1 } $net
    New-NvRcCase 'network: a count of -3' @{ netRetries = -3 } $net
    New-NvRcCase 'network: a count of -4 is out of the table: no wait' @{ netRetries = -4 } $net
    New-NvRcCase 'network: no count' @{ netRetries = $null } $net
    New-NvRcCase 'network: a count that will not cast: thrown' @{ netRetries = 'x' } $net
    New-NvRcCase 'network: the time of the retry, in fi-FI' @{ netRetries = 1 } $net $null @{ culture = 'fi-FI' }
    New-NvRcCase 'network: the retry is in the evening' @{} $net $null @{ culture = 'en-US' }
    New-NvRcCase 'network: the prompt did not land' @{} $net @{ landed = $false }
    New-NvRcCase 'network: an auto job asks no more' @{ auto = $true; autoContinue = $true } $net
    New-NvRcCase 'network: replies came before it broke' @{ noProgress = 4 } (@{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 3 })
    New-NvRcCase 'network: the cap of no reply is met first' @{ noProgress = 4 } $net
    New-NvRcCase 'network: the cap is met by an auto job, stop' @{ noProgress = 4; auto = $true } $net @{ step = [ordered]@{ stopped = $true; line = 'auto-continue stopped for sid-9: 2 in a row failed' } }
    New-NvRcCase 'network: cancelled by a stop' @{ netRetries = 2 } $net $null @{ cancelled = 'stop' }
    New-NvRcCase 'network: cancelled by a cancel file' @{ netRetries = 2 } $net $null @{ cancelled = 'file' }
    New-NvRcCase 'network: no reason, given up' @{ netRetries = 3 } @{ kind = 'network'; reason = $null; assistant = 1 }
    # --- auth -------------------------------------------------------------------
    $auth = @{ kind = 'auth'; reason = 'login refused: expired'; detail = 'invalid x-api-key'; assistant = 0 }
    New-NvRcCase 'auth: the lane waits, one alert' @{} $auth
    New-NvRcCase 'auth: no detail' @{} @{ kind = 'auth'; reason = 'login refused: expired'; detail = $null; assistant = 0 }
    New-NvRcCase 'auth: no reason' @{} @{ kind = 'auth'; reason = $null; detail = $null; assistant = 0 }
    New-NvRcCase 'auth: told already, no second alert' @{} $auth $null @{ w = (New-NvRcW -Auth @(New-NvRcP 'claude' $true)) }
    New-NvRcCase 'auth: told before and cleared: told again' @{} $auth $null @{ w = (New-NvRcW -Auth @(New-NvRcP 'claude' $false)) }
    New-NvRcCase 'auth: Codex' @{ provider = 'codex' } $auth
    New-NvRcCase 'auth: a lane of a home' @{ home = 'C:\Users\a\.claude2' } $auth $null @{ w = (New-NvRcW -LastAllowed @((New-NvRcP 'claude|C:\Users\a\.claude2' (Get-NvRcStamp -60)))) }
    New-NvRcCase 'auth: a limit the lane held is replaced' @{} $auth $null @{ w = (New-NvRcW @(New-NvRcP 'claude' (New-NvRcBlocked 5000 'five_hour' 'probe' -100)) -LastAllowed @((New-NvRcP 'claude' (Get-NvRcStamp -60)))) }
    New-NvRcCase 'auth: the cap is met: given up' @{ noProgress = 4 } $auth
    New-NvRcCase 'auth: the prompt landed' @{} $auth @{ landed = $true }
    New-NvRcCase 'auth: cancelled by a stop' @{} $auth $null @{ cancelled = 'stop' }
    New-NvRcCase 'auth: cancelled by a cancel file' @{} $auth $null @{ cancelled = 'file' }
    New-NvRcCase 'auth: in fi-FI' @{} $auth $null @{ culture = 'fi-FI' }
    # --- Copilot CLI: no probe holds a retry back -------------------------------
    $cli = @{ provider = 'copilotcli'; noProgress = 4 }
    $cliTold = @{ w = (New-NvRcW -Auth @(New-NvRcP 'copilotcli' $true)) }
    New-NvRcCase 'copilotcli, limited: the count is left, the login alert cleared' $cli (& $limitOut @{ resetsAt = $null; limitType = 'rate_limit' }) $null $cliTold
    foreach ($n in 0, 1, 3, 4, 9) {
        New-NvRcCase "copilotcli, limited: after $n in a row, a longer wait, said once" @{ provider = 'copilotcli'; limitTries = $n } (& $limitOut @{ resetsAt = $null; assistant = 0 })
    }
    New-NvRcCase 'copilotcli, limited: replies came, the wait starts over' @{ provider = 'copilotcli'; limitTries = 3 } (& $limitOut @{ resetsAt = $null; assistant = 2 })
    New-NvRcCase 'copilotcli, limited: a reset it gives is kept' @{ provider = 'copilotcli'; limitTries = 3 } (& $limitOut @{ assistant = 0 })
    New-NvRcCase 'copilotcli, done: the limited runs are forgotten' @{ provider = 'copilotcli'; limitTries = 3 } @{ kind = 'done' }
    New-NvRcCase 'copilotcli, auth: the count is left, one alert' $cli $auth
    New-NvRcCase 'copilotcli, auth: told already, no second alert' $cli $auth $null $cliTold
    New-NvRcCase 'copilotcli, done: the login alert cleared' @{ provider = 'copilotcli' } @{ kind = 'done' } $null $cliTold
    New-NvRcCase 'copilotcli, a network drop still counts' $cli @{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 0 }
    # --- the auto-continue hand-off ---------------------------------------------
    New-NvRcCase 'an auto job that finished steps its streak' @{ auto = $true } @{ kind = 'done' }
    New-NvRcCase 'an auto job that failed steps its streak' @{ auto = $true } @{ kind = 'failed'; reason = 'exit code 1' }
    New-NvRcCase 'an auto job that failed the second time: the stop text' @{ auto = $true } @{ kind = 'failed'; reason = 'exit code 1' } @{ step = [ordered]@{ stopped = $true; line = 'auto-continue stopped for sid-1: 2 in a row failed' } }
    New-NvRcCase 'an auto job that finished is never stopped by it' @{ auto = $true } @{ kind = 'done' } @{ step = [ordered]@{ stopped = $true; line = 'auto-continue stopped for sid-1: 2 in a row failed' } }
    New-NvRcCase 'an auto job that needs input steps nothing' @{ auto = $true } @{ kind = 'needs-input'; reason = 'stopped at the turn limit' }
    New-NvRcCase 'an auto job that was cancelled steps nothing' @{ auto = $true } @{ kind = 'failed'; reason = 'timeout' } $null @{ cancelled = 'stop' }
    New-NvRcCase 'an auto job cancelled by a file steps nothing' @{ auto = $true } @{ kind = 'done' } $null @{ cancelled = 'file' }
    New-NvRcCase 'an auto job sent back to the queue steps nothing' @{ auto = $true } (& $limitOut @{})
    New-NvRcCase 'a job that is not auto steps nothing' @{ auto = $false } @{ kind = 'failed'; reason = 'exit code 1' }
    New-NvRcCase 'an auto job of 0 steps nothing' @{ auto = 0 } @{ kind = 'failed'; reason = 'exit code 1' }
    New-NvRcCase 'an auto job that gave up on a network drop' @{ auto = $true; netRetries = 3 } @{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 1 }
    New-NvRcCase 'an auto job that gave up on a network drop, at the cap' @{ auto = $true; netRetries = 3 } @{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 1 } @{ step = [ordered]@{ stopped = $true; line = 'auto-continue stopped for sid-1: 2 in a row failed' } }
    New-NvRcCase 'an auto job''s title in the stop text' @{ auto = $true; title = 'A <b> & ''c''' } @{ kind = 'failed'; reason = 'exit code 1' } @{ step = [ordered]@{ stopped = $true; line = 'auto-continue stopped for sid-1: 2 in a row failed' } }
    # =============================================================================
    # the rest of the function
    # =============================================================================
    $chatFile = @{ path = '%D%\proj\chat.jsonl'; text = '' }
    $sid = 'sid-1'
    $claudeJob = @{ sessionId = $sid; path = '%D%\proj\chat.jsonl' }
    $window = [ordered]@{ Pid = 11; SessionId = $sid; Kind = 'interactive'; Entrypoint = 'claude-vscode'; Start = (Get-NvRcStamp -100) }
    $runStart = (Get-NvRcStamp -300)
    # --- the outcome read ---------------------------------------------------------
    New-NvRcCase 'outcome: read from the run at its end' @{} @{ kind = 'done' } $null @{ launch = 'run' }
    New-NvRcCase 'outcome: read from the run, a limit' @{} (& $limitOut @{}) $null @{ launch = 'run' }
    New-NvRcCase 'outcome: read from the run, it throws' @{} @{} $null @{ launch = 'throws' }
    New-NvRcCase 'outcome: a launch refusal is the outcome' @{} @{ kind = 'failed'; reason = 'no CLI' } $null @{ launch = 'out' }
    # --- the cancel file ----------------------------------------------------------
    New-NvRcCase 'cancel file: removed' @{} @{ kind = 'failed'; reason = 'exit code 1' } $null @{ cancelled = 'file' }
    New-NvRcCase 'cancel file: none, none removed' @{} @{ kind = 'failed'; reason = 'exit code 1' }
    # --- the permit run -----------------------------------------------------------
    $permit = @{ dir = '%D%\permit\20261015-120000-ab12'; runId = 'run-1' }
    $permitDir = @{ path = '%D%\permit\20261015-120000-ab12'; dir = $true }
    $failFile = @{ path = '%D%\permit\bridge-failed.json'; text = '{"at":"x"}' }
    $bridgeOut = @{ kind = 'failed'; reason = 'exit 1: MCP tool mcp__chatqpermit__decide (passed via --permission-prompt-tool) not found'; permitFailed = $true }
    New-NvRcCase 'permit: closed, the bridge came up' @{ permitWaiting = 'rid-1' } @{ kind = 'done' } $null @{ permit = $permit; files = @($permitDir, $failFile) }
    New-NvRcCase 'permit: closed, nothing was waiting' @{ permitWaiting = $null } @{ kind = 'done' } $null @{ permit = $permit; files = @($permitDir) }
    New-NvRcCase 'permit: waiting is false, left alone' @{ permitWaiting = $false } @{ kind = 'done' } $null @{ permit = $permit; files = @($permitDir) }
    New-NvRcCase 'permit: the folder is gone: not closed' @{ permitWaiting = 'rid-1' } @{ kind = 'done' } $null @{ permit = $permit; files = @($failFile) }
    New-NvRcCase 'permit: a failure file is cleared when the bridge came up' @{} @{ kind = 'failed'; reason = 'exit code 1' } $null @{ permit = $permit; files = @($permitDir, $failFile) }
    New-NvRcCase 'permit: no permit run leaves the failure file' @{} @{ kind = 'done' } $null @{ files = @($failFile) }
    New-NvRcCase 'permit: cancelled, the bridge failed: the outcome is the policy''s' @{} $bridgeOut $null @{ permit = $permit; files = @($permitDir); cancelled = 'file' }
    New-NvRcCase 'permit: stopped, the bridge failed: the outcome is the policy''s' @{} $bridgeOut $null @{ permit = $permit; files = @($permitDir); cancelled = 'stop' }
    New-NvRcCase 'permit: no permit run, permitFailed is no matter' @{} $bridgeOut
    New-NvRcCase 'permit: bridge failed, the prompt landed: a continue' $claudeJob $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, the prompt did not land' $claudeJob $bridgeOut @{ landed = $false } @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, a continue already' (@{ kind = 'continue' } + $claudeJob) $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, retryAs continue already' (@{ retryAs = 'continue' } + $claudeJob) $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, no transcript yet: landed is not asked' @{ path = $null } $bridgeOut $null @{ permit = $permit; files = @($permitDir) }
    New-NvRcCase 'permit: bridge failed, a new chat found by its id' @{ path = $null; sessionId = $sid } $bridgeOut @{ chatPath = [ordered]@{ path = '%D%\proj\chat.jsonl'; group = 'proj' } } @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, an auto job is not stepped' (@{ auto = $true; autoContinue = $true } + $claudeJob) $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, a count of tries is left as it was' (@{ noProgress = 3; netRetries = 2 } + $claudeJob) $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, permitWaiting goes null twice over' (@{ permitWaiting = 'rid-1' } + $claudeJob) $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, the reason''s white space is squeezed' $claudeJob @{ kind = 'failed'; reason = "exit 1:`r`n  chatqpermit `t not   found`n"; permitFailed = $true } $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, no reason' $claudeJob @{ kind = 'failed'; reason = $null; permitFailed = $true } $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, 300 characters are kept' $claudeJob @{ kind = 'failed'; reason = ('x' * 300); permitFailed = $true } $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, 301 characters are cut with an ellipsis' $claudeJob @{ kind = 'failed'; reason = ('y' * 301); permitFailed = $true } $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, the cut comes after the squeeze' $claudeJob @{ kind = 'failed'; reason = (('z  ' * 200) + 'end'); permitFailed = $true } $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, a reason of Hangul over 300' $claudeJob @{ kind = 'failed'; reason = ((U '\uc791') * 310); permitFailed = $true } $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, the job''s seq as text' (@{ seq = '12' } + $claudeJob) $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: bridge failed, W is saved' $claudeJob $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile); w = (New-NvRcW @(New-NvRcP 'claude' (New-NvRcBlocked 3000))) }
    New-NvRcCase 'permit: bridge failed, the last failure is replaced' $claudeJob $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile, $failFile) }
    New-NvRcCase 'permit: bridge failed, with a window and a stale view: no show' (@{ } + $claudeJob) $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile); wasLive = $true; stale = $true }
    New-NvRcCase 'permit: bridge failed, a Codex job' (@{ provider = 'codex'; path = '%D%\proj\chat.jsonl' }) $bridgeOut $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    New-NvRcCase 'permit: another failure than the bridge is the policy''s' $claudeJob @{ kind = 'failed'; reason = 'exit code 1' } $null @{ permit = $permit; files = @($permitDir, $chatFile) }
    # --- the late window ----------------------------------------------------------
    New-NvRcCase 'late window: opened during the run' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @($window); show = [ordered]@{ OldProcess = 'ended' } }
    New-NvRcCase 'late window: opened, no answer of the window' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @($window) }
    New-NvRcCase 'late window: opened exactly as the run did' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = $sid; Kind = 'interactive'; Entrypoint = 'claude-vscode'; Start = $runStart })) }
    New-NvRcCase 'late window: opened before the run' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = $sid; Kind = 'interactive'; Entrypoint = 'claude-vscode'; Start = (Get-NvRcStamp -400) })) }
    New-NvRcCase 'late window: of another chat' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = 'sid-2'; Kind = 'interactive'; Entrypoint = 'claude-vscode'; Start = (Get-NvRcStamp -100) })) }
    New-NvRcCase 'late window: the id in capitals' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = 'SID-1'; Kind = 'interactive'; Entrypoint = 'claude-vscode'; Start = (Get-NvRcStamp -100) })) }
    New-NvRcCase 'late window: a print session is no window' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = $sid; Kind = 'print'; Entrypoint = 'claude-vscode'; Start = (Get-NvRcStamp -100) })) }
    New-NvRcCase 'late window: no kind counts as interactive' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = $sid; Kind = $null; Entrypoint = 'claude-vscode'; Start = (Get-NvRcStamp -100) })) }
    New-NvRcCase 'late window: an SDK''s sdk-cli is no window' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = $sid; Kind = 'interactive'; Entrypoint = 'sdk-cli'; Start = (Get-NvRcStamp -100) })) }
    New-NvRcCase 'late window: an SDK''s sdk-ts is no window' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = $sid; Kind = 'interactive'; Entrypoint = 'sdk-ts'; Start = (Get-NvRcStamp -100) })) }
    New-NvRcCase 'late window: sdk-py is no window' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = $sid; Kind = 'interactive'; Entrypoint = 'sdk-py'; Start = (Get-NvRcStamp -100) })) }
    New-NvRcCase 'late window: SDK-CLI in capitals is a window (a case-sensitive list)' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = $sid; Kind = 'interactive'; Entrypoint = 'SDK-CLI'; Start = (Get-NvRcStamp -100) })) }
    New-NvRcCase 'late window: no entrypoint is a window' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(, ([ordered]@{ Pid = 11; SessionId = $sid; Kind = 'interactive'; Entrypoint = $null; Start = (Get-NvRcStamp -100) })) }
    New-NvRcCase 'late window: the registry holds two, one is late' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @(([ordered]@{ Pid = 11; SessionId = $sid; Kind = 'interactive'; Entrypoint = 'claude-vscode'; Start = (Get-NvRcStamp -500) }), $window) }
    New-NvRcCase 'late window: the registry holds nothing' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @() }
    New-NvRcCase 'late window: the registry cannot be read: thrown' @{ sessionId = $sid } @{ kind = 'done' } @{ live = 'throws' }
    New-NvRcCase 'late window: not asked of a chat with no session id' @{ sessionId = $null } @{ kind = 'done' } @{ live = @($window) }
    New-NvRcCase 'late window: not asked of a Codex chat' @{ sessionId = $sid; provider = 'codex' } @{ kind = 'done' } @{ live = @($window) }
    New-NvRcCase 'late window: a provider in capitals is Claude' @{ sessionId = $sid; provider = 'Claude' } @{ kind = 'done' } @{ live = @($window) }
    New-NvRcCase 'late window: not asked where the window was known' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @($window) } @{ wasLive = $true }
    New-NvRcCase 'late window: not asked where the chat was shown fresh' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @($window) } @{ fresh = $true }
    New-NvRcCase 'late window: not asked of a cancelled run' @{ sessionId = $sid } @{ kind = 'failed'; reason = 'exit code 1' } @{ live = @($window) } @{ cancelled = 'stop' }
    New-NvRcCase 'late window: not asked under a cancel file' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @($window) } @{ cancelled = 'file' }
    New-NvRcCase 'late window: the outcome is marked stale' @{ sessionId = $sid } @{ kind = 'failed'; reason = 'exit code 1' } @{ live = @($window) }
    New-NvRcCase 'late window: a limit goes back, the window is not shown' @{ sessionId = $sid } (& $limitOut @{}) @{ live = @($window) }
    New-NvRcCase 'late window: the done alert asks for a reload' @{ sessionId = $sid } @{ kind = 'done' } @{ live = @($window); show = [ordered]@{ OldProcess = 'live' } }
    # --- stale from the start -----------------------------------------------------
    New-NvRcCase 'stale: the outcome is marked' @{} @{ kind = 'done' } $null @{ stale = $true }
    New-NvRcCase 'stale: a failed outcome is marked' @{} @{ kind = 'failed'; reason = 'exit code 1' } $null @{ stale = $true }
    New-NvRcCase 'stale: a window held it, shown' @{} @{ kind = 'done' } @{ show = [ordered]@{ OldProcess = 'ended' } } @{ stale = $true; wasLive = $true }
    # --- the new chat's path and title --------------------------------------------
    New-NvRcCase 'new chat: the path found is kept' @{ path = $null } @{ kind = 'done' } @{ chatPath = [ordered]@{ path = 'C:\found\chat.jsonl'; group = 'found' } }
    New-NvRcCase 'new chat: the held title gives way, the alert names it' @{ title = 'phone chat 14:02'; titleHeld = $true } @{ kind = 'done' } @{ heldTitle = [ordered]@{ title = 'Claude''s own title' } }
    New-NvRcCase 'new chat: the held title, a failed run' @{ title = 'phone chat 14:02'; titleHeld = $true } @{ kind = 'failed'; reason = 'exit code 1' } @{ heldTitle = [ordered]@{ title = 'A <b> & ''c''' } }
    New-NvRcCase 'new chat: the path and the title together' @{ path = $null; title = 'phone chat 09:10'; titleHeld = $true } @{ kind = 'needs-input'; reason = 'waiting for you' } @{ chatPath = [ordered]@{ path = 'C:\found\chat.jsonl'; group = 'found' }; heldTitle = [ordered]@{ title = 'Named' } }
    # --- what the run took --------------------------------------------------------
    $took = { param($u, $e) [ordered]@{ ultracode = $u; effort = $e } }
    New-NvRcCase 'took: ultracode was not taken' @{ ultracode = $true; path = '%D%\proj\chat.jsonl' } @{ kind = 'done' } @{ took = (& $took $false $null) } @{ runLen = 1000 }
    New-NvRcCase 'took: effort was lower' @{ effort = 'max'; path = '%D%\proj\chat.jsonl' } @{ kind = 'done' } @{ took = (& $took $null 'high') } @{ runLen = 1000 }
    New-NvRcCase 'took: both differ' @{ ultracode = $true; effort = 'xhigh' } @{ kind = 'done' } @{ took = (& $took $false 'medium') } @{ runLen = 0 }
    New-NvRcCase 'took: nothing differs' @{ ultracode = $true; effort = 'max' } @{ kind = 'done' } @{ took = (& $took $true 'max') } @{ runLen = 10 }
    New-NvRcCase 'took: ultracode is taken, effort is not asked' @{ ultracode = $true } @{ kind = 'done' } @{ took = (& $took $true 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: the job had no ultracode' @{ ultracode = $null } @{ kind = 'done' } @{ took = (& $took $false $null) } @{ runLen = 10 }
    New-NvRcCase 'took: the records do not say' @{ ultracode = $true; effort = 'max' } @{ kind = 'done' } @{ took = $null } @{ runLen = 10 }
    New-NvRcCase 'took: the records say nothing of either' @{ ultracode = $true; effort = 'max' } @{ kind = 'done' } @{ took = (& $took $null $null) } @{ runLen = 10 }
    New-NvRcCase 'took: the job had no effort' @{ effort = $null } @{ kind = 'done' } @{ took = (& $took $null 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: effort differs by case only' @{ effort = 'High' } @{ kind = 'done' } @{ took = (& $took $null 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: no run length, never asked' @{ ultracode = $true } @{ kind = 'done' } @{ took = (& $took $false $null) } @{ runLen = $null }
    New-NvRcCase 'took: a stop, never asked' @{ ultracode = $true } @{ kind = 'failed'; reason = 'timeout' } @{ took = (& $took $false $null) } @{ runLen = 10; cancelled = 'stop' }
    New-NvRcCase 'took: a cancel file, never asked' @{ ultracode = $true } @{ kind = 'done' } @{ took = (& $took $false $null) } @{ runLen = 10; cancelled = 'file' }
    New-NvRcCase 'took: a needs-input entry carries it' @{ effort = 'max' } @{ kind = 'needs-input'; reason = 'waiting for you' } @{ took = (& $took $null 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: a failed entry carries it' @{ effort = 'max' } @{ kind = 'failed'; reason = 'exit code 1' } @{ took = (& $took $null 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: a limit goes back, the queued entry carries it' @{ effort = 'max' } (& $limitOut @{}) @{ took = (& $took $null 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: a network retry carries it' @{ effort = 'max' } @{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 0 } @{ took = (& $took $null 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: a login that waits carries it' @{ effort = 'max' } @{ kind = 'auth'; reason = 'login refused: expired'; detail = $null; assistant = 0 } @{ took = (& $took $null 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: a job given up on leaves its history alone' @{ effort = 'max'; noProgress = 4 } (& $limitOut @{ assistant = 0 }) @{ took = (& $took $null 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: an auto job that finished' @{ effort = 'max'; auto = $true } @{ kind = 'done' } @{ took = (& $took $null 'high') } @{ runLen = 10 }
    New-NvRcCase 'took: a repeating job' @{ effort = 'max'; every = '1d' } @{ kind = 'done' } @{ took = (& $took $null 'high') } @{ runLen = 10 }
    # --- listed again -------------------------------------------------------------
    New-NvRcCase 'relist: listed again, the line' $claudeJob @{ kind = 'done' } @{ listed = 'relisted' }
    New-NvRcCase 'relist: already listed' $claudeJob @{ kind = 'done' } @{ listed = 'listed' }
    New-NvRcCase 'relist: unlistable' $claudeJob @{ kind = 'done' } @{ listed = 'unlistable' }
    New-NvRcCase 'relist: held' $claudeJob @{ kind = 'done' } @{ listed = 'held' }
    New-NvRcCase 'relist: unknown' $claudeJob @{ kind = 'done' } @{ listed = 'unknown' }
    New-NvRcCase 'relist: the word in capitals is the same' $claudeJob @{ kind = 'done' } @{ listed = 'RELISTED' }
    New-NvRcCase 'relist: the live sessions are the ones given' $claudeJob @{ kind = 'done' } @{ listed = 'listed'; live = @(([ordered]@{ Pid = 5; SessionId = 'other-1'; Kind = 'interactive'; Entrypoint = 'cli'; Start = (Get-NvRcStamp -900) }), ([ordered]@{ Pid = 6; SessionId = 'other-2'; Kind = 'print'; Entrypoint = 'cli'; Start = (Get-NvRcStamp -900) })) }
    New-NvRcCase 'relist: the registry cannot be read: thrown' $claudeJob @{ kind = 'done' } @{ live = 'throws' } @{ wasLive = $true }
    New-NvRcCase 'relist: the repair throws' $claudeJob @{ kind = 'done' } @{ listed = 'throws' }
    New-NvRcCase 'relist: after a limit' $claudeJob (& $limitOut @{}) @{ listed = 'relisted' }
    New-NvRcCase 'relist: after a failed run' $claudeJob @{ kind = 'failed'; reason = 'exit code 1' } @{ listed = 'relisted' }
    New-NvRcCase 'relist: after a stop' $claudeJob @{ kind = 'failed'; reason = 'timeout' } @{ listed = 'relisted' } @{ cancelled = 'stop' }
    New-NvRcCase 'relist: after a cancel file' $claudeJob @{ kind = 'done' } @{ listed = 'relisted' } @{ cancelled = 'file' }
    New-NvRcCase 'relist: a Codex chat is not' @{ provider = 'codex'; sessionId = $sid; path = '%D%\proj\chat.jsonl' } @{ kind = 'done' } @{ listed = 'relisted' }
    New-NvRcCase 'relist: a chat with no path is not' @{ sessionId = $sid; path = $null } @{ kind = 'done' } @{ listed = 'relisted' }
    New-NvRcCase 'relist: a chat with no session id is not' @{ sessionId = $null; path = '%D%\proj\chat.jsonl' } @{ kind = 'done' } @{ listed = 'relisted' }
    New-NvRcCase 'relist: the path found by id is the one given' @{ sessionId = $sid; path = $null } @{ kind = 'done' } @{ chatPath = [ordered]@{ path = 'C:\found\chat.jsonl'; group = 'found' }; listed = 'relisted' }
    New-NvRcCase 'relist: the job''s home is passed' (@{ home = 'C:\Users\a\.claude2' } + $claudeJob) @{ kind = 'done' } @{ listed = 'relisted' }
    # --- shown fresh --------------------------------------------------------------
    $shownCase = { param($Name, $Show, $Job = @{}, $Out = @{ kind = 'done' }, $Ans = @{}, $More = @{})
        $a = @{ show = $Show }
        foreach ($k in (Get-NvRcKeys $Ans)) { $a[$k] = $Ans[$k] }
        $m = @{ wasLive = $true }
        foreach ($k in (Get-NvRcKeys $More)) { $m[$k] = $More[$k] }
        New-NvRcCase $Name $Job $Out $a $m }
    & $shownCase 'show: the old process ended' ([ordered]@{ OldProcess = 'ended' })
    & $shownCase 'show: the old process was none' ([ordered]@{ OldProcess = 'none' })
    & $shownCase 'show: the old process is live' ([ordered]@{ OldProcess = 'live' })
    & $shownCase 'show: the chat is open in a terminal' ([ordered]@{ OldProcess = 'other' })
    & $shownCase 'show: a word nobody knows' ([ordered]@{ OldProcess = 'what' })
    & $shownCase 'show: no word' ([ordered]@{ OldProcess = $null })
    & $shownCase 'show: an empty word' ([ordered]@{ OldProcess = '' })
    & $shownCase 'show: no answer' $null
    & $shownCase 'show: the word in capitals' ([ordered]@{ OldProcess = 'ENDED' })
    & $shownCase 'show: it throws' 'throws'
    & $shownCase 'show: a needs-input run' ([ordered]@{ OldProcess = 'live' }) @{} @{ kind = 'needs-input'; reason = 'waiting for you' }
    & $shownCase 'show: a failed run' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'failed'; reason = 'exit code 1' }
    & $shownCase 'show: a network drop that goes back is shown' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 0 }
    & $shownCase 'show: a login that waits is shown' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'auth'; reason = 'login refused: expired'; detail = $null; assistant = 0 }
    & $shownCase 'show: a limit is not shown' ([ordered]@{ OldProcess = 'ended' }) @{} (& $limitOut @{})
    & $shownCase 'show: an overload is not shown' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'overloaded'; reason = 'API Error: 529'; assistant = 0 } @{ page = $null }
    & $shownCase 'show: a limit in capitals is not shown' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'LIMITED'; reason = 'usage limit'; limitType = 'five_hour'; assistant = 0; resetsAt = (Get-NvRcStamp 7200) }
    & $shownCase 'show: a stop shows it all the same' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'failed'; reason = 'timeout' } @{} @{ cancelled = 'stop' }
    & $shownCase 'show: a cancel file does not' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'failed'; reason = 'exit code 1' } @{} @{ cancelled = 'file' }
    & $shownCase 'show: a stop on a limit does not' ([ordered]@{ OldProcess = 'ended' }) @{} (& $limitOut @{}) @{} @{ cancelled = 'stop' }
    & $shownCase 'show: the job''s fields are the ones given' ([ordered]@{ OldProcess = 'ended' }) @{ sessionId = $sid; home = 'C:\Users\a\.claude2'; cwd = 'C:\work\a b'; title = 'A <b> & ''c'''; path = '%D%\proj\chat.jsonl' }
    & $shownCase 'show: an auto job' ([ordered]@{ OldProcess = 'ended' }) @{ auto = $true }
    & $shownCase 'show: an auto job that is 0' ([ordered]@{ OldProcess = 'ended' }) @{ auto = 0 }
    & $shownCase 'show: the default quiet time, 5 minutes' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ other = 1 } }
    & $shownCase 'show: quiet 10 minutes, idle for 700 s: away' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 10 }; idle = 700 }
    & $shownCase 'show: quiet 10 minutes, idle for 500 s: present' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 10 }; idle = 500 }
    & $shownCase 'show: idle for exactly the quiet time: away' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 5 }; idle = 300 }
    & $shownCase 'show: idle just under the quiet time: present' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 5 }; idle = 299.5 }
    & $shownCase 'show: the idle clock cannot be read: present' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 5 }; idle = $null }
    & $shownCase 'show: quiet 0 turns presence off, idle is not asked' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 0 }; idle = 9999 }
    & $shownCase 'show: quiet below 0 is off, 60 seconds' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = -5 }; idle = 9999 }
    & $shownCase 'show: quiet 0.5 minutes is 60 seconds' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 0.5 }; idle = 40 }
    & $shownCase 'show: quiet 2.5 minutes is 150 seconds' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 2.5 }; idle = 160 }
    & $shownCase 'show: quiet 1.01 minutes rounds to 61' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 1.01 }; idle = 10 }
    & $shownCase 'show: quiet 1.025 minutes' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 1.025 }; idle = 10 }
    & $shownCase 'show: quiet as text' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = '7' }; idle = 500 }
    & $shownCase 'show: quiet that will not cast: thrown' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 'soon' } }
    & $shownCase 'show: quiet too large for the seconds: thrown' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = 1e12 } }
    & $shownCase 'show: quiet is null: 0, presence off' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{ config = [ordered]@{ quietMinutes = $null } }
    & $shownCase 'show: a handover asks its windows' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{} @{ run = [ordered]@{ hostPids = @(111, 222); oldProcess = 'live'; away = $true; beside = $null; handoverId = 'hid-1'; tabClosed = $true } }
    & $shownCase 'show: no handover asks none, though the run knew windows' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{} @{ run = [ordered]@{ hostPids = @(111, 222); oldProcess = 'live'; away = $false; beside = 'background'; handoverId = $null; tabClosed = $false } }
    & $shownCase 'show: a handover with no windows' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'done' } @{} @{ run = [ordered]@{ hostPids = @(); oldProcess = 'none'; away = $null; beside = $null; handoverId = 'hid-2'; tabClosed = $false } }
    & $shownCase 'show: the run''s start record is written as it was' ([ordered]@{ OldProcess = 'ended' }) @{} @{ kind = 'failed'; reason = 'boom' } @{} @{ run = [ordered]@{ hostPids = @(7); oldProcess = 'live'; away = $false; beside = 'background'; handoverId = 'hid-3'; tabClosed = $true } }
    # --- a new chat offered -------------------------------------------------------
    $newJob = @{ kind = 'new'; path = '%D%\proj\chat.jsonl'; cwd = 'C:\work\new chat' }
    New-NvRcCase 'offer: a new chat that finished' $newJob @{ kind = 'done' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: a new chat that needs input' $newJob @{ kind = 'needs-input'; reason = 'waiting for you' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: a new chat that failed' $newJob @{ kind = 'failed'; reason = 'exit code 1' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: a new chat, a title with markup' (@{ title = 'A <b> & ''c''' } + $newJob) @{ kind = 'done' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: a new chat, the kind in capitals' (@{ kind = 'NEW' } + @{ path = '%D%\proj\chat.jsonl' }) @{ kind = 'done' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: offered already' (@{ newOffered = $true } + $newJob) @{ kind = 'done' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: newOffered is false' (@{ newOffered = $false } + $newJob) @{ kind = 'done' } $null @{ files = @($chatFile) }
    # the reload is for a VS Code window's Claude list: not for an agy chat, whose transcript path the run adopted
    New-NvRcCase 'offer: a new Antigravity chat that finished is not offered' (@{ provider = 'antigravity' } + $newJob) @{ kind = 'done' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: a limit goes back, the continue is no longer fresh' $newJob (& $limitOut @{}) $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: an overload goes back' $newJob @{ kind = 'overloaded'; reason = 'API Error: 529'; assistant = 0 } @{ page = $null } @{ files = @($chatFile) }
    New-NvRcCase 'offer: a network drop goes back' $newJob @{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 0 } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: a login that waits' $newJob @{ kind = 'auth'; reason = 'login refused: expired'; detail = $null; assistant = 0 } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: a network drop given up on is not offered' (@{ netRetries = 3 } + $newJob) @{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 1 } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: the transcript is not there' @{ kind = 'new'; path = '%D%\proj\chat.jsonl' } @{ kind = 'done' }
    New-NvRcCase 'offer: no transcript path' @{ kind = 'new'; path = $null } @{ kind = 'done' }
    New-NvRcCase 'offer: the path found by id is there' @{ kind = 'new'; path = $null } @{ kind = 'done' } @{ chatPath = [ordered]@{ path = '%D%\proj\chat.jsonl'; group = 'proj' } } @{ files = @($chatFile) }
    New-NvRcCase 'offer: the path is a folder: it exists' @{ kind = 'new'; path = '%D%\proj' } @{ kind = 'done' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: a stop is no offer' $newJob @{ kind = 'failed'; reason = 'timeout' } $null @{ files = @($chatFile); cancelled = 'stop' }
    New-NvRcCase 'offer: a cancel file is no offer' $newJob @{ kind = 'done' } $null @{ files = @($chatFile); cancelled = 'file' }
    New-NvRcCase 'offer: a window held it, shown instead' $newJob @{ kind = 'done' } @{ show = [ordered]@{ OldProcess = 'ended' } } @{ files = @($chatFile); wasLive = $true }
    New-NvRcCase 'offer: a window and a limit: neither' $newJob (& $limitOut @{}) $null @{ files = @($chatFile); wasLive = $true }
    New-NvRcCase 'offer: a window and a cancel file: neither' $newJob @{ kind = 'done' } $null @{ files = @($chatFile); wasLive = $true; cancelled = 'file' }
    New-NvRcCase 'offer: a continue is no new chat' @{ kind = 'continue'; path = '%D%\proj\chat.jsonl' } @{ kind = 'done' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: an auto job' (@{ auto = $true } + $newJob) @{ kind = 'done' } $null @{ files = @($chatFile) }
    New-NvRcCase 'offer: a permit run that came up' $newJob @{ kind = 'done' } $null @{ files = @($chatFile, $permitDir); permit = $permit }
    # --- the worktree line --------------------------------------------------------
    $wt = [ordered]@{ branch = 'chatq/7-fix'; path = '%D%\wt\7'; repo = '%D%\repo'; base = 'main' }
    New-NvRcCase 'worktree: a finished job, commits and changes' @{ worktree = $wt } @{ kind = 'done' } @{ worktree = [ordered]@{ changes = 3; commits = 2; error = $null } }
    New-NvRcCase 'worktree: no commits, clean' @{ worktree = $wt } @{ kind = 'done' } @{ worktree = [ordered]@{ changes = 0; commits = 0; error = $null } }
    New-NvRcCase 'worktree: one commit, one change' @{ worktree = $wt } @{ kind = 'done' } @{ worktree = [ordered]@{ changes = 1; commits = 1; error = $null } }
    New-NvRcCase 'worktree: a title with markup' (@{ worktree = $wt; title = 'A <b> & ''c''' }) @{ kind = 'done' } @{ worktree = [ordered]@{ changes = 1; commits = 3; error = $null } }
    New-NvRcCase 'worktree: a failed job' @{ worktree = $wt } @{ kind = 'failed'; reason = 'exit code 1' } @{ worktree = [ordered]@{ changes = 2; commits = 0; error = $null } }
    New-NvRcCase 'worktree: a cancelled job is failed, and said' @{ worktree = $wt } @{ kind = 'failed'; reason = 'exit code 1' } @{ worktree = [ordered]@{ changes = 2; commits = 0; error = $null } } @{ cancelled = 'stop' }
    New-NvRcCase 'worktree: a job that needs input' @{ worktree = $wt } @{ kind = 'needs-input'; reason = 'waiting for you' } @{ worktree = [ordered]@{ changes = 0; commits = 4; error = $null } }
    New-NvRcCase 'worktree: a job that goes back in the queue says nothing' @{ worktree = $wt } (& $limitOut @{}) @{ worktree = [ordered]@{ changes = 0; commits = 4; error = $null } }
    New-NvRcCase 'worktree: a network drop that goes back says nothing' @{ worktree = $wt } @{ kind = 'network'; reason = 'network: ECONNRESET'; assistant = 0 } @{ worktree = [ordered]@{ changes = 0; commits = 4; error = $null } }
    New-NvRcCase 'worktree: given up is not asked' @{ worktree = $wt; noProgress = 4 } (& $limitOut @{ assistant = 0 }) @{ worktree = [ordered]@{ changes = 0; commits = 4; error = $null } }
    New-NvRcCase 'worktree: the status errs: no line' @{ worktree = $wt } @{ kind = 'done' } @{ worktree = [ordered]@{ changes = 0; commits = 0; error = 'branch chatq/7-fix is gone' } }
    New-NvRcCase 'worktree: an empty error is no error' @{ worktree = $wt } @{ kind = 'done' } @{ worktree = [ordered]@{ changes = 0; commits = 1; error = '' } }
    New-NvRcCase 'worktree: no branch made yet' @{ worktree = [ordered]@{ from = 'C:\repo'; repo = 'C:\repo'; sub = '' } } @{ kind = 'done' }
    New-NvRcCase 'worktree: an empty branch' @{ worktree = [ordered]@{ branch = ''; path = '%D%\wt\7' } } @{ kind = 'done' }
    New-NvRcCase 'worktree: none at all' @{} @{ kind = 'done' }
    New-NvRcCase 'worktree: null' @{ worktree = $null } @{ kind = 'done' }
    New-NvRcCase 'worktree: the hand-off stops an auto job after its line' @{ worktree = $wt; auto = $true } @{ kind = 'failed'; reason = 'exit code 1' } @{ worktree = [ordered]@{ changes = 1; commits = 1; error = $null }; step = [ordered]@{ stopped = $true; line = 'auto-continue stopped for sid-1: 2 in a row failed' } }
    New-NvRcCase 'worktree: a line, then a history entry of what the run took' @{ worktree = $wt; effort = 'max' } @{ kind = 'done' } @{ worktree = [ordered]@{ changes = 1; commits = 1; error = $null }; took = (& $took $null 'high') } @{ runLen = 10 }
    # --- the whole of it at once --------------------------------------------------
    New-NvRcCase 'all: a window, a stale chat, a new chat, a worktree, what it took' (@{ kind = 'new'; effort = 'max'; ultracode = $true; worktree = $wt; title = 'phone chat 14:02'; titleHeld = $true; auto = $true } + $claudeJob) @{ kind = 'done' } @{ heldTitle = [ordered]@{ title = 'Named' }; took = (& $took $false 'high'); listed = 'relisted'; show = [ordered]@{ OldProcess = 'live' }; worktree = [ordered]@{ changes = 2; commits = 3; error = $null }; live = @($window) } @{ runLen = 10; files = @($chatFile) }
}-Expect {
    param($In, $Name)
    return (Invoke-NvRcComplete $In $Name)
}
