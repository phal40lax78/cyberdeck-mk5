# tests/vectors/lane.ps1: native/vectors/lane.json.
# The lane's gate, as the watcher runs it before a job: the real
# Confirm-ChatqAllowed (src/watcher.ps1) with Enter-ChatqOutage,
# Test-ChatqOutageOver, Send-ChatqOutageReminder and Block-ChatqLogin as it
# calls them, over scripted stand-ins for everything outside the gate:
#
#   Invoke-ChatqProbe              pops a scripted answer (or throws), moves the
#                                  clock on by the pass's probeSeconds
#   Get-ChatqClaudeBlock / Codex   pop a scripted {until} / none / throw
#   Get-ChatqClaudeStatus          pops {status, seconds}; the clock moves on
#                                  by its seconds after the page was read
#   Write-ChatqWatchLog, Send-ChatqAlert, Complete-ChatqJob (answers the
#   case's saved), Send-ChatqUsageReset, Clear-ChatqAutoOutage and
#   Enter-ChatqAutoOutage (no-ops that record a call)
#                                  record their calls
#
# Get-Date is frozen inside a pass (Use-NvClock), so only a stand-in that moves
# it can pin the order of a `now` against a call: that is what probeSeconds and
# the status seconds are for.
#
# A case's input is {kind: confirm, job, [saved], [w], passes}. A pass is {at,
# [job], probe, [probeSeconds], [block], [status]}: the clock the pass starts
# at, the job it is for (the case's when none), and the three scripts, popped
# in call order. A probe answer is the fields of PowerShell's own object (an
# absent Refused or NoTurn is absent, as the "no CLI" answer has none), with
# Until a stamp, or {throw}. W is {blocked, outage, lastAllowed, probeFails,
# authAlerted}, each a list of {k, v} in key order: a pair keeps the spelling
# it was first written with, null pairs and false pairs included, and
# Confirm-ChatqAllowed's own writes are compared as that map.
#
# The answer is the case run under each of UTC, India and SA Pacific (no DST)
# with each of en-US and fi-FI: {zone, utcOffsetMinutes, culture, timeSep,
# passes}, a pass {result, threw, calls, w}. calls is the stand-ins' record in
# call order, each a line: `probe claude`, `block codex <home>`, `status`,
# `log <text>`, `alert <event> <priority> <text>`, `complete <state> <why>
# <kind>: <reason>`, `usage-reset <until|type|source|at, or - for none>`,
# `clear-auto`, `enter-auto`.
#
# Two smaller sets share the file: status (Get-ChatqClaudeStatus on seam files)
# and autogate: the real Clear-ChatqAutoOutage, then Enter-ChatqAutoOutage, over
# a data/ of the case's own. Its input is {kind: autogate, job, queued, [chat],
# [marker], [w]}: chat is the lines of the job's transcript (none: its path
# names no file), marker the text of its cut-off's marker, and queued says
# whether the job has a file in data/queue. The answer is {clear, enter, log,
# w}: what each returned, the watcher log's lines and W after.

$script:NvLaneT0 = '2026-10-15T09:00:00.0000000Z'
$script:NvLaneZones = @(
    @{ Id = 'UTC'; Off = 0 },
    @{ Id = 'India Standard Time'; Off = 330 },
    @{ Id = 'SA Pacific Standard Time'; Off = -300 }
)
$script:NvLaneCultures = @('en-US', 'fi-FI')

function Get-NvLaneStamp {
    # $Seconds after (or, negative, before) the base stamp, UTC round-trip
    param([string]$Base, [double]$Seconds)
    $t = [datetime]::Parse($Base, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    return [datetime]::SpecifyKind($t.ToUniversalTime(), [System.DateTimeKind]::Utc).AddTicks([long]($Seconds * 10000000)).ToString('o')
}

function Get-NvLaneAt([double]$Seconds) { return (Get-NvLaneStamp $script:NvLaneT0 $Seconds) }

function ConvertTo-NvLaneStamp($When) {
    # a time as the answer gives it: UTC round-trip, or $null. Kind is set by
    # hand (pwsh 7's ToUniversalTime keeps Kind Local in the zone UTC)
    if ($null -eq $When) { return $null }
    return [datetime]::SpecifyKind(([datetime]$When).ToUniversalTime(), [System.DateTimeKind]::Utc).ToString('o')
}

function ConvertFrom-NvLaneStamp($Text) {
    if ($null -eq $Text) { return $null }
    return [datetime]::Parse($Text, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

# --- the inputs --------------------------------------------------------------
function New-NvLaneJob {
    param($Provider = 'claude', [string]$JobHome = '', [string]$Model = '', [string]$RunModel = '', [int]$Seq = 7, [switch]$Auto)
    $j = [ordered]@{ id = "j$Seq"; seq = $Seq; title = "chat $Seq"; provider = $Provider }
    if ($JobHome) { $j['home'] = $JobHome }
    if ($Model) { $j['model'] = $Model }
    if ($RunModel) { $j['runModel'] = $RunModel }
    if ($Auto) { $j['auto'] = $true; $j['sessionId'] = 'sess-1'; $j['cutUuid'] = 'cut-1' }
    return $j
}

function New-NvLaneProbe {
    # an Invoke-ChatqProbe answer in the shape that branch of it makes
    param([string]$Kind, $Until = $null, $Type = $null, $Why = $null, $Detail = $null)
    $a = [ordered]@{ Allowed = $false; Limited = $false; Overloaded = $false; Auth = $false }
    switch ($Kind) {
        'allowed' { $a['Allowed'] = $true; $a['Until'] = $Until; $a['Type'] = $Type; $a['Error'] = $null; $a['Detail'] = $Detail }
        'limited' { $a['Limited'] = $true; $a['Until'] = $Until; $a['Type'] = $Type; $a['Error'] = $null; $a['Detail'] = $Detail }
        'overloaded' { $a['Overloaded'] = $true; $a['Until'] = $null; $a['Type'] = $null; $a['Error'] = $null; $a['Detail'] = $Detail }
        'auth' { $a['Auth'] = $true; $a['Until'] = $null; $a['Type'] = $null; $a['Error'] = $Why; $a['Detail'] = $Detail }
        'failed' { $a['Until'] = $null; $a['Type'] = $null; $a['Error'] = $Why; $a['Detail'] = $Detail }
        # no CLI: no Refused, no NoTurn
        'nocli' { $a['Error'] = $Why; $a['Until'] = $null; $a['Type'] = $null; $a['Detail'] = $null }
        'refused' { $a['Refused'] = $true; $a['Error'] = $Why; $a['Until'] = $null; $a['Type'] = $null; $a['Detail'] = $null }
        # Get-ChatqCodexLiveLimit's: asked of the account, no turn spent
        'live' { $a['Limited'] = $true; $a['Refused'] = $false; $a['Until'] = $Until; $a['Type'] = $Type; $a['Error'] = $null; $a['Detail'] = $Detail; $a['NoTurn'] = $true }
        default { throw "no probe kind '$Kind'" }
    }
    return $a
}

function New-NvLaneThrow([string]$Text = 'it threw') { return [ordered]@{ throw = $Text } }
function New-NvLaneStatus($Status, [double]$Seconds = 0) { return [ordered]@{ status = $Status; seconds = $Seconds } }
function New-NvLaneBlockAnswer([double]$Seconds, $Type = 'five_hour') { return [ordered]@{ until = (Get-NvLaneAt $Seconds); type = $Type } }

function New-NvLanePass {
    # one pass: the clock it starts at (seconds from the base), the scripts
    param([double]$At = 0, [object[]]$Probe = @(), [double]$ProbeSeconds = 0, [object[]]$Block = @(), [object[]]$Status = @(), $Job = $null)
    $p = [ordered]@{ at = (Get-NvLaneAt $At) }
    if ($null -ne $Job) { $p['job'] = $Job }
    $p['probe'] = @($Probe)
    if ($ProbeSeconds) { $p['probeSeconds'] = $ProbeSeconds }
    if ($Block.Count) { $p['block'] = @($Block) }
    if ($Status.Count) { $p['status'] = @($Status) }
    return $p
}

function New-NvLaneBlock {
    # a blocked entry as Confirm-ChatqAllowed (or Update-ChatqBlock) writes it
    param([double]$Until, $Type = 'five_hour', $Source = 'probe', $At = $null)
    $b = [ordered]@{ Until = (Get-NvLaneAt $Until); Type = $Type; Source = $Source }
    if ($null -ne $At) { $b['At'] = (Get-NvLaneAt $At) }
    return $b
}

function New-NvLaneOutage {
    # an outage entry: Enter-ChatqOutage's (no Reminded: -Reminded $null) or
    # Enter-ChatqAutoOutage's (Reminded false and an AutoJob)
    param([double]$Since, [double]$Next, [double]$LastProbe = [double]::NaN, $Status = $null, [int]$Attempts = 1, [bool]$Alerted = $true, $Reminded = $false, $AutoJob = $null)
    if ([double]::IsNaN($LastProbe)) { $LastProbe = $Since }
    return [ordered]@{
        Since = (Get-NvLaneAt $Since); Attempts = $Attempts; Status = $Status; Alerted = $Alerted; Reminded = [bool]$Reminded
        LastProbe = (Get-NvLaneAt $LastProbe); NextCheck = (Get-NvLaneAt $Next); AutoJob = $AutoJob
    }
}

function New-NvLanePair($Key, $Value) { return [ordered]@{ k = $Key; v = $Value } }

function New-NvLaneW {
    # W's maps as the lists of pairs the case seeds
    param($Blocked = @(), $Outage = @(), $LastAllowed = @(), $ProbeFails = @(), $Auth = @())
    return [ordered]@{ blocked = @($Blocked); outage = @($Outage); lastAllowed = @($LastAllowed); probeFails = @($ProbeFails); authAlerted = @($Auth) }
}

function New-NvLaneCase {
    param([string]$Name, $Job, [object[]]$Passes, $W = $null, [switch]$Saved)
    $in = [ordered]@{ kind = 'confirm'; job = $Job }
    if ($Saved) { $in['saved'] = $true }
    if ($null -ne $W) { $in['w'] = $W }
    $in['passes'] = @($Passes)
    return [ordered]@{ name = $Name; input = $in }
}

# --- the answer --------------------------------------------------------------
function Get-NvLaneNext($Script, [string]$What) {
    # the next scripted answer of a list, in call order
    if ($Script.Count -eq 0) { throw "the $What script ran out: the code called it once more than the case says" }
    return , $Script.Dequeue()
}

function Move-NvLaneClock([double]$Seconds) {
    if ($Seconds) { Set-NvClock (ConvertTo-NvLaneStamp ((Get-Date).AddTicks([long]($Seconds * 10000000)))) }
}

function ConvertTo-NvLaneProbe($A) {
    $o = [ordered]@{}
    foreach ($p in $A.PSObject.Properties) {
        $v = $p.Value
        if ($p.Name -ceq 'Until') { $v = ConvertFrom-NvLaneStamp $v }
        $o[$p.Name] = $v
    }
    return [pscustomobject]$o
}

function New-NvLaneW2 {
    # W as the watcher holds it, from a case's seed
    param($Seed)
    $W = New-ChatqWatchState
    if ($null -eq $Seed) { return $W }
    foreach ($e in @($Seed.blocked)) {
        $v = $e.v
        if ($null -ne $v) {
            $b = [pscustomobject]@{ Until = (ConvertFrom-NvLaneStamp $v.Until); Type = $v.Type; Source = $v.Source }
            if (Get-NvHas $v 'At') { $b | Add-Member -NotePropertyName At -NotePropertyValue (ConvertFrom-NvLaneStamp $v.At) -Force }
            $v = $b
        }
        $W.blocked[[string]$e.k] = $v
    }
    foreach ($e in @($Seed.outage)) {
        $v = $e.v
        if ($null -ne $v) {
            $v = @{
                Since = (ConvertFrom-NvLaneStamp $v.Since); Attempts = [int]$v.Attempts; Status = $v.Status; Alerted = [bool]$v.Alerted; Reminded = [bool]$v.Reminded
                LastProbe = (ConvertFrom-NvLaneStamp $v.LastProbe); NextCheck = (ConvertFrom-NvLaneStamp $v.NextCheck); AutoJob = $v.AutoJob
            }
        }
        $W.outage[[string]$e.k] = $v
    }
    foreach ($e in @($Seed.lastAllowed)) { $W.lastAllowed[[string]$e.k] = ConvertFrom-NvLaneStamp $e.v }
    foreach ($e in @($Seed.probeFails)) { $W.probeFails[[string]$e.k] = $(if ($null -eq $e.v) { $null } else { [int]$e.v }) }
    foreach ($e in @($Seed.authAlerted)) { $W.authAlerted[[string]$e.k] = $(if ($null -eq $e.v) { $null } else { [bool]$e.v }) }
    return $W
}

function Get-NvLaneWView {
    # W's five maps, each as pairs by key, in the spelling the key has
    param($W)
    $view = [ordered]@{}
    foreach ($m in 'blocked', 'outage', 'lastAllowed', 'probeFails', 'authAlerted') {
        $keys = [string[]]@($W[$m].Keys)
        [Array]::Sort($keys, [StringComparer]::Ordinal)
        $view[$m] = @(foreach ($k in $keys) {
                $v = $W[$m][$k]
                if ($m -eq 'blocked' -and $null -ne $v) {
                    $b = [ordered]@{ Until = (ConvertTo-NvLaneStamp $v.Until); Type = $v.Type; Source = $v.Source }
                    if ($v.PSObject.Properties['At']) { $b['At'] = ConvertTo-NvLaneStamp $v.At }
                    $v = $b
                }
                elseif ($m -eq 'outage' -and $null -ne $v) {
                    $v = [ordered]@{
                        Since = (ConvertTo-NvLaneStamp $v.Since); Attempts = [int]$v.Attempts; Status = $v.Status; Alerted = [bool]$v.Alerted; Reminded = [bool]$v.Reminded
                        LastProbe = (ConvertTo-NvLaneStamp $v.LastProbe); NextCheck = (ConvertTo-NvLaneStamp $v.NextCheck); AutoJob = $v.AutoJob
                    }
                }
                elseif ($m -eq 'lastAllowed') { $v = ConvertTo-NvLaneStamp $v }
                [ordered]@{ k = $k; v = $v }
            })
    }
    return $view
}

function Invoke-NvLaneVariant {
    # the case's passes, in order, on one W, under one zone and culture
    param($In, [string]$Zone, [int]$Off, [string]$Culture)
    $laneRun = @{
        Calls = (New-Object System.Collections.Generic.List[string]); Probe = $null; Block = $null; Status = $null
        ProbeSeconds = 0.0; Saved = [bool](Get-NvHas $In 'saved' -and $In.saved)
    }

    function Invoke-ChatqProbe {
        param([string]$Provider, $Job, [switch]$NoModel)
        $laneRun.Calls.Add("probe $Provider")
        $a = Get-NvLaneNext $laneRun.Probe 'probe'
        Move-NvLaneClock $laneRun.ProbeSeconds
        if ($a.PSObject.Properties['throw']) { throw [string]$a.throw }
        return (ConvertTo-NvLaneProbe $a)
    }
    function Get-NvLaneBlockReader([string]$Provider, [string]$ConfigDir) {
        $laneRun.Calls.Add("block $Provider $ConfigDir")
        $a = Get-NvLaneNext $laneRun.Block 'block'
        if ($a.PSObject.Properties['throw']) { throw [string]$a.throw }
        if ($a.PSObject.Properties['none']) { return $null }
        return [pscustomobject]@{ Until = (ConvertFrom-NvLaneStamp $a.until); Type = $a.type; Source = 'transcript' }
    }
    function Get-ChatqClaudeBlock { param([string]$ConfigDir) return (Get-NvLaneBlockReader 'claude' $ConfigDir) }
    function Get-ChatqCodexBlock { param([string]$ConfigDir) return (Get-NvLaneBlockReader 'codex' $ConfigDir) }
    function Get-ChatqClaudeStatus {
        $laneRun.Calls.Add('status')
        $a = Get-NvLaneNext $laneRun.Status 'status'
        Move-NvLaneClock ([double]$a.seconds)
        if ($a.PSObject.Properties['throw']) { throw [string]$a.throw }
        return $a.status
    }
    function Write-ChatqWatchLog { param([string]$Text) $laneRun.Calls.Add("log $Text") }
    function Send-ChatqAlert { param([string]$Event, [string]$Text, [int]$Priority = 0, $Job) $laneRun.Calls.Add("alert $Event $Priority $Text"); return $true }
    function Complete-ChatqJob {
        param($Job, [string]$State, $Result, [string]$Why, [switch]$Existing)
        if (-not $Existing) { throw 'Confirm-ChatqAllowed no longer completes a job with -Existing' }
        $laneRun.Calls.Add("complete $State $Why $($Result.kind): $($Result.reason)")
        return $laneRun.Saved
    }
    function Send-ChatqUsageReset {
        param($W, $Job, $Was, [datetime]$Now = (Get-Date))
        $laneRun.Calls.Add("usage-reset $(if ($null -eq $Was) { '-' } else { "$(ConvertTo-NvLaneStamp $Was.Until)|$($Was.Type)|$($Was.Source)|$(if ($Was.PSObject.Properties['At']) { ConvertTo-NvLaneStamp $Was.At } else { '-' })" })")
        return $false
    }
    function Clear-ChatqAutoOutage { param($W, $Job) $laneRun.Calls.Add('clear-auto'); return $false }
    function Enter-ChatqAutoOutage { param($W, $Job) $laneRun.Calls.Add('enter-auto'); return $false }

    $out = [ordered]@{ zone = $Zone; utcOffsetMinutes = $Off; culture = $Culture; timeSep = $null; passes = $null }
    $W = New-NvLaneW2 $(if (Get-NvHas $In 'w') { $In.w } else { $null })
    $passes = New-Object System.Collections.Generic.List[object]
    foreach ($p in @($In.passes)) {
        $job = if (Get-NvHas $p 'job') { $p.job } else { $In.job }
        foreach ($k in 'Probe', 'Block', 'Status') {
            $q = New-Object 'System.Collections.Generic.Queue[object]'
            $list = if (Get-NvHas $p $k.ToLower()) { @($p.($k.ToLower())) } else { @() }
            foreach ($x in $list) { $q.Enqueue($x) }
            $laneRun[$k] = $q
        }
        $laneRun.ProbeSeconds = $(if (Get-NvHas $p 'probeSeconds') { [double]$p.probeSeconds } else { 0.0 })
        $laneRun.Calls.Clear()
        $box = @{ res = $null; threw = $false }
        Use-NvClock ([string]$p.at) {
            $outAll = @()
            try {
                $outAll = @(Confirm-ChatqAllowed $W ([pscustomobject]$job))
                if ($outAll.Count -ne 1) { throw "Confirm-ChatqAllowed answered $($outAll.Count) values, not one" }
            }
            catch {
                if ($_.Exception.Message -like '*script ran out*' -or $_.Exception.Message -like '*answered * values*' -or $_.Exception.Message -like '*no longer completes*') { throw }
                $box.threw = $true
            }
            if (-not $box.threw) { $box.res = [bool]$outAll[0] }
        }
        $passes.Add([ordered]@{ result = $box.res; threw = $box.threw; calls = @($laneRun.Calls.ToArray()); w = (Get-NvLaneWView $W) })
    }
    $out['timeSep'] = ([datetime]'2000-01-01T10:20:00').ToString('HH:mm').Substring(2, 1)
    $out['passes'] = @($passes.ToArray())
    return $out
}

function Get-NvLaneConfirm($In) {
    $all = New-Object System.Collections.Generic.List[object]
    foreach ($z in $script:NvLaneZones) {
        foreach ($c in $script:NvLaneCultures) {
            $v = Use-NvCulture $c { Use-NvTimeZone $z.Id { Invoke-NvLaneVariant $In $z.Id $z.Off $c } }
            $all.Add($v)
        }
    }
    return $all.ToArray()
}

# --- status: Get-ChatqClaudeStatus on seam files -------------------------------
function Get-NvLaneStatusAnswer($In, [string]$Name) {
    $dir = Enter-NvData $Name
    $was = $script:ChatqStatusUrl
    try {
        $path = Join-Path $dir 'status.json'
        if (Get-NvHas $In 'file') {
            $bytes = $script:NvUtf8.GetBytes([string]$In.file)
            if ($In.bom) { $bytes = [byte[]]@(0xEF, 0xBB, 0xBF) + $bytes }
            [IO.File]::WriteAllBytes($path, $bytes)
        }
        $script:ChatqStatusUrl = $path
        $r = Get-ChatqClaudeStatus
        return [ordered]@{ status = $(if ($null -eq $r) { $null } else { [string]$r }) }
    }
    finally { $script:ChatqStatusUrl = $was }
}

# --- autogate ----------------------------------------------------------------
function Get-NvLaneAutogate($In, [string]$Name) {
    $dir = Enter-NvData $Name
    $laneAuto = @{ Log = (New-Object System.Collections.Generic.List[string]) }
    function Write-ChatqWatchLog { param([string]$Text) $laneAuto.Log.Add($Text) }
    # a copy: the path added below must not reach the case's input
    $job = $In.job.PSObject.Copy()
    $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir, $script:ChatqQueueDir -Force
    $chat = Join-Path $dir 'chat.jsonl'
    if (Get-NvHas $In 'chat') { [IO.File]::WriteAllText($chat, ((@($In.chat) -join "`n") + "`n"), $script:NvUtf8) }
    $job | Add-Member -NotePropertyName path -NotePropertyValue $chat -Force
    $key = "$([string]$job.sessionId)_$([string]$job.cutUuid)"
    if (Get-NvHas $In 'marker') {
        [IO.File]::WriteAllText((Join-Path $script:ChatqAutoDir "$key.json"), (ConvertTo-NvJson $In.marker), $script:NvUtf8)
    }
    if ($In.queued) {
        $q = [ordered]@{ id = [string]$job.id; seq = [int]$job.seq; state = 'queued'; kind = 'prompt'; title = [string]$job.title; createdAt = '2026-10-15T08:00:00.0000000Z'; provider = [string]$job.provider; auto = $true; sessionId = [string]$job.sessionId; cutUuid = [string]$job.cutUuid; path = $chat }
        [IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir "$($job.id).json"), (ConvertTo-NvJson $q), $script:NvUtf8)
    }
    return (Use-NvCulture 'en-US' {
            Use-NvTimeZone 'UTC' {
                Use-NvClock $script:NvLaneT0 {
                    $W = New-NvLaneW2 $(if (Get-NvHas $In 'w') { $In.w } else { $null })
                    $c = [bool](Clear-ChatqAutoOutage $W $job)
                    $e = [bool](Enter-ChatqAutoOutage $W $job)
                    [ordered]@{ clear = $c; enter = $e; log = @($laneAuto.Log.ToArray()); w = (Get-NvLaneWView $W) }
                }
            }
        })
}

Register-NvVector -Name 'lane' -About 'Confirm-ChatqAllowed (src/watcher.ps1), the lane''s gate before a job, with Enter-ChatqOutage, Test-ChatqOutageOver, Send-ChatqOutageReminder and Block-ChatqLogin as it calls them, over scripted stand-ins: Invoke-ChatqProbe, Get-ChatqClaudeBlock, Get-ChatqCodexBlock and Get-ChatqClaudeStatus pop their scripts (the probe and the page move the clock on by the seconds the case gives); the log, the alerts, Complete-ChatqJob, Send-ChatqUsageReset and the two auto-outage calls record theirs. kind confirm: a list of passes that carry W (pairs by key, null and false pairs kept in their spelling), each answered {result, threw, calls, w}, under UTC, India and SA Pacific with en-US and fi-FI. kind status: Get-ChatqClaudeStatus on a seam file. kind autogate: the real Clear-ChatqAutoOutage, then Enter-ChatqAutoOutage, over a queue, a marker and a transcript of the case''s own, answered {clear, enter, log, w}.' -Cases {
    $cl = New-NvLaneJob
    $cx = New-NvLaneJob -Provider 'codex' -Seq 8
    $dot = $script:ChatqDot
    $allowed = New-NvLaneProbe 'allowed'
    function T([double]$S) { Get-NvLaneAt $S }
    $pairs = { param($k, $v) New-NvLanePair $k $v }

    # --- reuse ---
    New-NvLaneCase 'reuse: allowed 2 min 59 s ago' $cl @((New-NvLanePass 0)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|' (T -179))))
    New-NvLaneCase 'reuse: allowed 2 min 59.9 s ago' $cl @((New-NvLanePass 0)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|' (T -179.9))))
    New-NvLaneCase 'reuse: allowed 3 min ago asks again' $cl @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|' (T -180))))
    New-NvLaneCase 'reuse: another model asks again' (New-NvLaneJob -Model 'opus') @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|haiku' (T -60))))
    New-NvLaneCase 'reuse: the same model' (New-NvLaneJob -Model 'opus') @((New-NvLanePass 0)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|opus' (T -60))))
    New-NvLaneCase 'reuse: the key is the case-blind lane and model' (New-NvLaneJob -Provider 'Claude' -Model 'Opus') @((New-NvLanePass 0)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|opus' (T -60))))
    New-NvLaneCase 'reuse: a runModel decides the key' (New-NvLaneJob -Model 'sonnet' -RunModel 'haiku') @((New-NvLanePass 0)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|haiku' (T -60))))
    New-NvLaneCase 'reuse: the chat model is not the key when a runModel is' (New-NvLaneJob -Model 'sonnet' -RunModel 'haiku') @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|sonnet' (T -60))))
    New-NvLaneCase 'reuse: the lane alone is not the key' $cl @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude' (T -60))))
    New-NvLaneCase 'reuse: a lane with a home' (New-NvLaneJob -JobHome 'work' -Model 'opus') @((New-NvLanePass 0)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|work|opus' (T -60))))
    New-NvLaneCase 'reuse: an outage present asks the outage first' $cl @((New-NvLanePass 0)) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude|' (T -60))) -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage -300 60 -Status 'major_outage' -Reminded $null))))

    # --- allowed ---
    New-NvLaneCase 'allowed: a fresh lane makes the null and false pairs' $cl @((New-NvLanePass 0 -Probe $allowed))
    New-NvLaneCase 'allowed: a codex lane with a home' (New-NvLaneJob -Provider 'codex' -JobHome 'acct-b' -Seq 9) @((New-NvLanePass 0 -Probe $allowed))
    New-NvLaneCase 'allowed: a probe of 40 s' $cl @((New-NvLanePass 0 -Probe $allowed -ProbeSeconds 40))
    New-NvLaneCase 'allowed: after a limit' $cl @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Blocked @((New-NvLanePair 'claude' (New-NvLaneBlock 600 'five_hour' 'probe' -300))) -LastAllowed @((New-NvLanePair 'claude' $null)) -ProbeFails @((New-NvLanePair 'claude' 2)))
    New-NvLaneCase 'allowed: after a limit with no type and no At' $cl @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Blocked @((New-NvLanePair 'claude' (New-NvLaneBlock 600 $null 'transcript'))))
    New-NvLaneCase 'allowed: after a login block' $cl @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Blocked @((New-NvLanePair 'claude' (New-NvLaneBlock 900 'login needed' 'login refused: expired'))) -Auth @((New-NvLanePair 'claude' $true)))
    New-NvLaneCase 'allowed: Copilot CLI''s, never asked, keeps the login alert' (New-NvLaneJob -Provider 'copilotcli' -Seq 10) @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Blocked @((New-NvLanePair 'copilotcli' (New-NvLaneBlock 900 'login needed' 'login refused'))) -Auth @((New-NvLanePair 'copilotcli' $true)))
    foreach ($mins in 0.5, 1.5, 2.5, 3.5, 4.5, 59.5) {
        New-NvLaneCase "allowed: back after an outage of $mins min" $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus 'operational'))) (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage (-60 * $mins) -10 -Status 'major_outage' -Reminded $null))))
    }
    New-NvLaneCase 'allowed: back after an outage, the probe and the page slow' $cl @((New-NvLanePass 0 -Probe $allowed -ProbeSeconds 40 -Status (New-NvLaneStatus 'operational' 35))) (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage -150 -10 -Status 'major_outage' -Reminded $null))))
    New-NvLaneCase 'allowed: after an outage of a codex lane' $cx @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Outage @((New-NvLanePair 'codex' (New-NvLaneOutage -400 -10 -Reminded $null))))
    New-NvLaneCase 'allowed: the usage reset is given the block it ended' $cl @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Blocked @((New-NvLanePair 'claude' (New-NvLaneBlock -30 'seven_day' 'transcript' -3600))))

    # --- refused ---
    $refusal = New-NvLaneProbe 'refused' -Why 'claude.cmd runs through cmd.exe, which cannot be handed a quote - not sent: "x"'
    New-NvLaneCase 'refused: the job was saved' (New-NvLaneJob -RunModel 'x"y') @((New-NvLanePass 0 -Probe $refusal)) -Saved
    New-NvLaneCase 'refused: the job was removed meanwhile' (New-NvLaneJob -RunModel 'x"y') @((New-NvLanePass 0 -Probe $refusal))
    New-NvLaneCase 'refused: the lane is not blocked or backed off' $cl @((New-NvLanePass 0 -Probe $refusal)) (New-NvLaneW -ProbeFails @((New-NvLanePair 'claude' 2)))

    # --- overloaded ---
    $over = New-NvLaneProbe 'overloaded'
    foreach ($page in @(@('none', $null), @('empty', ''), @('major_outage', 'major_outage'), @('operational', 'operational'), @('under maintenance', 'under_maintenance'))) {
        New-NvLaneCase "overloaded: claude, the page says $($page[0])" $cl @((New-NvLanePass 0 -Probe $over -Status (New-NvLaneStatus $page[1] 3)))
    }
    New-NvLaneCase 'overloaded: a codex lane reads no page' $cx @((New-NvLanePass 0 -Probe $over))
    New-NvLaneCase 'overloaded: a claude lane with a home' (New-NvLaneJob -JobHome 'work') @((New-NvLanePass 0 -Probe $over -Status (New-NvLaneStatus 'partial_outage')))
    # the second to the seventh hit inside one outage: 1, 2, 5, 10, then every 15 minutes
    $steps = 0, 60, 180, 480, 1080, 1980, 2880
    $hits = @(foreach ($s in $steps) {
            if ($s -eq 0) { New-NvLanePass $s -Probe $over -Status (New-NvLaneStatus 'major_outage') }
            else { New-NvLanePass $s -Probe $over -Status (New-NvLaneStatus 'operational'), (New-NvLaneStatus 'major_outage') }
        })
    New-NvLaneCase 'overloaded: seven hits in one outage' $cl $hits
    $hitsX = @(foreach ($s in $steps) { New-NvLanePass $s -Probe $over })
    New-NvLaneCase 'overloaded: seven hits in one codex outage' $cx $hitsX
    New-NvLaneCase 'overloaded: a hit while the entry has its auto job' $cl @((New-NvLanePass 0 -Probe $over -Status (New-NvLaneStatus 'operational'), (New-NvLaneStatus 'major_outage'))) (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob 'j7'))))

    # --- the outage's own checks ---
    $oldOut = { param($next, $last, $status, $since = -600, $rem = $null, $att = 1) New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage $since $next $last $status -Attempts $att -Reminded $rem))) }
    New-NvLaneCase 'outage: before next_check, no page read' $cl @((New-NvLanePass 0)) (& $oldOut 30 -60 'major_outage')
    New-NvLaneCase 'outage: at next_check the page is read' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage'))) (& $oldOut 0 -60 'major_outage')
    New-NvLaneCase 'outage: a tick before next_check' $cl @((New-NvLanePass 0)) (& $oldOut 0.0000001 -60 'major_outage')
    New-NvLaneCase 'outage: the page changed, the entry waits a minute' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'partial_outage'))) (& $oldOut -5 -60 'major_outage')
    New-NvLaneCase 'outage: the page was not read before, now it is' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage'))) (& $oldOut -5 -60 $null)
    New-NvLaneCase 'outage: the page cannot be read now, it was before' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus $null))) (& $oldOut -5 -60 'major_outage')
    New-NvLaneCase 'outage: no answer twice is no change' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus $null))) (& $oldOut -5 -60 $null)
    New-NvLaneCase 'outage: an empty status is not none' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus ''))) (& $oldOut -5 -60 $null)
    New-NvLaneCase 'outage: none is not an empty status' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus $null))) (& $oldOut -5 -60 '')
    New-NvLaneCase 'outage: the page in other letters is no change' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'MAJOR_OUTAGE'))) (& $oldOut -5 -60 'major_outage')
    New-NvLaneCase 'outage: operational ends it, then the probe' $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus 'operational'))) (& $oldOut -5 -60 'major_outage')
    New-NvLaneCase 'outage: operational in other letters' $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus 'Operational'))) (& $oldOut -5 -60 'major_outage')
    New-NvLaneCase 'outage: 15 min since the last probe, the page still down' $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus 'major_outage'))) (& $oldOut -5 -900 'major_outage')
    New-NvLaneCase 'outage: a second short of 15 min' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage'))) (& $oldOut -5 -899 'major_outage')
    New-NvLaneCase 'outage: 15 min counted from before the page was read' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage' 30))) (& $oldOut -5 -890 'major_outage')
    New-NvLaneCase 'outage: the 60 s recheck over three passes' $cl @(
        (New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage')), (New-NvLanePass 30), (New-NvLanePass 60 -Status (New-NvLaneStatus 'major_outage')),
        (New-NvLanePass 120 -Probe $allowed -Status (New-NvLaneStatus 'operational'))) (& $oldOut -5 -60 'major_outage')
    New-NvLaneCase 'outage: a page read that takes 20 s sets the recheck from before it' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage' 20)), (New-NvLanePass 59), (New-NvLanePass 60 -Status (New-NvLaneStatus 'major_outage'))) (& $oldOut -5 -60 'major_outage')
    New-NvLaneCase 'outage: a codex lane is over at next_check, no page' $cx @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Outage @((New-NvLanePair 'codex' (New-NvLaneOutage -600 0 -Reminded $null))))
    New-NvLaneCase 'outage: a codex lane before next_check' $cx @((New-NvLanePass 0)) (New-NvLaneW -Outage @((New-NvLanePair 'codex' (New-NvLaneOutage -600 60 -Reminded $null))))

    # the six-hour reminder
    $six = 6 * 3600
    New-NvLaneCase 'reminder: 5 h 59 min 59.9 s: not yet' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage'))) (& $oldOut -5 -60 'major_outage' (-$six + 0.1))
    New-NvLaneCase 'reminder: six hours exactly' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage'))) (& $oldOut -5 -60 'major_outage' (-$six))
    New-NvLaneCase 'reminder: sent once over two passes' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage')), (New-NvLanePass 60 -Status (New-NvLaneStatus 'major_outage'))) (& $oldOut -5 -60 'major_outage' (-$six - 3600))
    New-NvLaneCase 'reminder: already sent' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage'))) (& $oldOut -5 -60 'major_outage' (-$six - 3600) $true)
    New-NvLaneCase 'reminder: the page read is what takes it past six hours' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage' 30))) (& $oldOut -5 -60 'major_outage' (-$six + 10))
    New-NvLaneCase 'reminder: the page is not read, the entry has no status' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus $null))) (& $oldOut -5 -60 $null (-$six - 60))
    New-NvLaneCase 'reminder: a codex lane, no page' $cx @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Outage @((New-NvLanePair 'codex' (New-NvLaneOutage (-$six - 600) 0 -Reminded $null))))
    New-NvLaneCase 'reminder: a codex lane still down' $cx @((New-NvLanePass 0 -Probe $over)) (New-NvLaneW -Outage @((New-NvLanePair 'codex' (New-NvLaneOutage (-$six - 600) 0 -Reminded $null))))
    New-NvLaneCase 'reminder, then an allowed probe' $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus 'operational'))) (& $oldOut -5 -60 'major_outage' (-$six - 600))
    New-NvLaneCase 'reminder, then an auth block' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'auth' -Why 'login refused: expired' -Detail 'OAuth token has expired') -Status (New-NvLaneStatus 'operational'))) (& $oldOut -5 -60 'major_outage' (-$six - 600))
    New-NvLaneCase 'reminder, then the third probe failure' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'failed' -Why 'network: ECONNRESET') -Status (New-NvLaneStatus 'operational'))) (New-NvLaneW -ProbeFails @((New-NvLanePair 'claude' 2)) -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage (-$six - 600) -5 -60 'major_outage' -Reminded $null))))
    New-NvLaneCase 'reminder, then a hit again' $cl @((New-NvLanePass 0 -Probe $over -Status (New-NvLaneStatus 'operational'), (New-NvLaneStatus 'major_outage'))) (& $oldOut -5 -60 'major_outage' (-$six - 600))

    # --- an outage the watcher did not see itself ---
    $autoOut = { param($last, $status = $null, $next = 0) New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage 0 $next $last $status -Attempts 0 -Reminded $false -AutoJob 'j7'))) }
    New-NvLaneCase 'auto outage: the page says operational' $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus 'operational'))) (& $autoOut -60)
    New-NvLaneCase 'auto outage: 15 min from the 529' $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus 'major_outage'))) (& $autoOut -900)
    New-NvLaneCase 'auto outage: held while the page says it is down' $cl @((New-NvLanePass 0 -Status (New-NvLaneStatus 'major_outage'))) (& $autoOut -300)
    New-NvLaneCase 'auto outage: a probe that meets a 529 drops the auto job, no alert' $cl @((New-NvLanePass 0 -Probe $over -Status (New-NvLaneStatus 'major_outage'), (New-NvLaneStatus 'major_outage'))) (& $autoOut -1200)
    New-NvLaneCase 'auto outage: the page unread, 15 min over' $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus $null))) (& $autoOut -900)
    New-NvLaneCase 'auto outage: ended, then the next pass reuses the probe' $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus 'operational')), (New-NvLanePass 120)) (& $autoOut -60)
    # as Invoke-ChatqJob's 'overloaded' case writes it, through Enter-ChatqOutage with the run's reason
    New-NvLaneCase 'a run''s 529: the native gate ends it with operational' $cl @((New-NvLanePass 0 -Probe $allowed -Status (New-NvLaneStatus 'operational'))) (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage -120 -60 -60 'major_outage' -Reminded $null))))
    New-NvLaneCase 'a run''s 529: the lane waits the backoff' $cl @((New-NvLanePass 0)) (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage -30 30 -30 'major_outage' -Reminded $null))))

    # --- auth ---
    $auth = New-NvLaneProbe 'auth' -Why 'login refused: OAuth token has expired' -Detail 'API Error: 401 OAuth token has expired'
    New-NvLaneCase 'auth: with a reason and detail' $cl @((New-NvLanePass 0 -Probe $auth))
    New-NvLaneCase 'auth: no reason, no detail' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'auth')))
    New-NvLaneCase 'auth: an empty reason and detail' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'auth' -Why '' -Detail '')))
    New-NvLaneCase 'auth: a detail with no reason' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'auth' -Detail 'forbidden')))
    New-NvLaneCase 'auth: the second time sends no second alert' $cl @((New-NvLanePass 0 -Probe $auth), (New-NvLanePass 900 -Probe $auth))
    New-NvLaneCase 'auth: after an allowed probe it alerts again' $cl @((New-NvLanePass 0 -Probe $auth), (New-NvLanePass 900 -Probe $allowed), (New-NvLanePass 1200 -Probe $auth), (New-NvLanePass 2400 -Probe $allowed))
    New-NvLaneCase 'auth: a codex lane with a home' (New-NvLaneJob -Provider 'codex' -JobHome 'acct-b' -Seq 9) @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'auth' -Why 'login refused: not signed in' -Detail 'refresh token expired')))
    New-NvLaneCase 'auth: a claude lane with a home' (New-NvLaneJob -JobHome 'work') @((New-NvLanePass 0 -Probe $auth))
    New-NvLaneCase 'auth: the flag was already set' $cl @((New-NvLanePass 0 -Probe $auth)) (New-NvLaneW -Auth @((New-NvLanePair 'claude' $true)))
    New-NvLaneCase 'auth: the flag set for another lane' $cl @((New-NvLanePass 0 -Probe $auth)) (New-NvLaneW -Auth @((New-NvLanePair 'codex' $true)))

    # --- limited ---
    $lim = { param($until, $type = 'five_hour', $detail = $null) New-NvLaneProbe 'limited' -Until (T $until) -Type $type -Detail $detail }
    New-NvLaneCase 'limited: with an until' $cl @((New-NvLanePass 0 -Probe (& $lim 10800)))
    New-NvLaneCase 'limited: an until with a null type' $cl @((New-NvLanePass 0 -Probe (& $lim 10800 $null)))
    New-NvLaneCase 'limited: a weekly type' $cl @((New-NvLanePass 0 -Probe (& $lim 100000 'seven_day')))
    New-NvLaneCase 'limited: no until, the block reader is ahead' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block (New-NvLaneBlockAnswer 7200)))
    New-NvLaneCase 'limited: no until, the block reader is behind' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block (New-NvLaneBlockAnswer -3600)))
    New-NvLaneCase 'limited: no until, the block reader says now' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block (New-NvLaneBlockAnswer 0)))
    New-NvLaneCase 'limited: no until, no block: 15 min' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block ([ordered]@{ none = $true })))
    New-NvLaneCase 'limited: no until, no block: 15 min, codex' $cx @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block ([ordered]@{ none = $true })))
    New-NvLaneCase 'limited: no until, a codex block ahead, with a home' (New-NvLaneJob -Provider 'codex' -JobHome 'acct-b' -Seq 9) @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block (New-NvLaneBlockAnswer 3600 'weekly')))
    New-NvLaneCase 'limited: no until, a claude block, with a home' (New-NvLaneJob -JobHome 'work') @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block (New-NvLaneBlockAnswer 3600 'seven_day')))
    New-NvLaneCase 'limited: a past until, no block read' $cl @((New-NvLanePass 0 -Probe (& $lim -3600)))
    New-NvLaneCase 'limited: an until equal to now' $cl @((New-NvLanePass 0 -Probe (& $lim 0)))
    New-NvLaneCase 'limited: an until the probe itself outlasted' $cl @((New-NvLanePass 0 -Probe (& $lim 30) -ProbeSeconds 40))
    New-NvLaneCase 'limited: the 15 min fallback counts from after the block read' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -ProbeSeconds 25 -Block (New-NvLaneBlockAnswer -60)))
    New-NvLaneCase 'limited: no turn spent says so' $cx @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'live' -Until (T 5400) -Type 'five_hour' -Detail 'account/rateLimits/read: 5h window at 100%')))
    New-NvLaneCase 'limited: no turn spent, no until' $cx @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'live' -Type 'usage_limit_reached' -Detail 'account/rateLimits/read: usage_limit_reached') -Block ([ordered]@{ none = $true })))
    New-NvLaneCase 'limited: the block reader throws' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block (New-NvLaneThrow 'Cannot convert value')))
    New-NvLaneCase 'limited: a lane with a block already, replaced' $cl @((New-NvLanePass 0 -Probe (& $lim 7200))) (New-NvLaneW -Blocked @((New-NvLanePair 'claude' (New-NvLaneBlock 60 'session' 'transcript' -600))) -LastAllowed @((New-NvLanePair 'claude' (T -3600)), (New-NvLanePair 'claude|' (T -3600))))
    New-NvLaneCase 'limited: lastAllowed of the lane is nulled, the key stays' $cl @((New-NvLanePass 0 -Probe (& $lim 7200))) (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude' (T -3600)), (New-NvLanePair 'claude|' (T -200))))

    # --- a probe that failed: network, a login, a CLI that will not start ---
    $fail = New-NvLaneProbe 'failed' -Why 'network: ECONNRESET'
    $failPasses = @(foreach ($n in 1..7) { New-NvLanePass (3600 * $n) -Probe $fail })
    New-NvLaneCase 'probe-fail: seven in a row, the alert on the third, the cap at six' $cl $failPasses
    New-NvLaneCase 'probe-fail: seven in a row on a codex lane' $cx $failPasses
    New-NvLaneCase 'probe-fail: a null error' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'failed')))
    New-NvLaneCase 'probe-fail: no CLI' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'nocli' -Why 'no claude CLI found')))
    New-NvLaneCase 'probe-fail: no CLI, the third time' $cl @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'nocli' -Why 'no claude CLI found'))) (New-NvLaneW -ProbeFails @((New-NvLanePair 'claude' 2)))
    New-NvLaneCase 'probe-fail: the count was set in other letters' $cl @((New-NvLanePass 0 -Probe $fail)) (New-NvLaneW -ProbeFails @((New-NvLanePair 'Claude' 2)))
    New-NvLaneCase 'probe-fail: another lane''s count' $cl @((New-NvLanePass 0 -Probe $fail)) (New-NvLaneW -ProbeFails @((New-NvLanePair 'codex' 5)))
    New-NvLaneCase 'probe-fail: then allowed resets the count' $cl @((New-NvLanePass 0 -Probe $fail), (New-NvLanePass 3600 -Probe $allowed), (New-NvLanePass 7200 -Probe $fail))
    New-NvLaneCase 'probe-fail: a probe of 50 s moves the block' $cl @((New-NvLanePass 0 -Probe $fail -ProbeSeconds 50))

    # --- throws ---
    New-NvLaneCase 'throws: the probe throws before any write' $cl @((New-NvLanePass 0 -Probe (New-NvLaneThrow 'cannot start')))
    New-NvLaneCase 'throws: the probe throws after a clear lane was seeded' $cl @((New-NvLanePass 0 -Probe (New-NvLaneThrow 'cannot start'))) (New-NvLaneW -Blocked @((New-NvLanePair 'claude' $null)) -Auth @((New-NvLanePair 'claude' $false)))
    New-NvLaneCase 'throws: after an outage recheck wrote the status' $cl @((New-NvLanePass 0 -Probe (New-NvLaneThrow 'cannot start') -Status (New-NvLaneStatus 'operational' 12))) (& $oldOut -5 -60 'major_outage')
    New-NvLaneCase 'throws: after the reminder was sent' $cl @((New-NvLanePass 0 -Probe (New-NvLaneThrow 'cannot start') -Status (New-NvLaneStatus 'operational'))) (& $oldOut -5 -60 'major_outage' (-$six - 60))
    New-NvLaneCase 'throws: a pass after a throw goes on from W' $cl @((New-NvLanePass 0 -Probe (New-NvLaneThrow 'cannot start')), (New-NvLanePass 60 -Probe $allowed))
    New-NvLaneCase 'throws: the probe takes 40 s, then throws' $cl @((New-NvLanePass 0 -Probe (New-NvLaneThrow 'cannot start') -ProbeSeconds 40), (New-NvLanePass 100 -Probe $allowed))

    # --- a null provider ---
    $nul = New-NvLaneJob -Provider $null
    $nulHome = New-NvLaneJob -Provider $null -JobHome 'work'
    foreach ($j in @(@('', $nul), @(', with a home', $nulHome))) {
        New-NvLaneCase "null provider$($j[0]): overloaded" $j[1] @((New-NvLanePass 0 -Probe $over))
        New-NvLaneCase "null provider$($j[0]): the backoff alone, then the reminder" $j[1] @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Outage @((New-NvLanePair $(if ($j[1].Contains('home')) { '|work' } else { '' }) (New-NvLaneOutage (-$six - 600) 0 -Reminded $null))))
        New-NvLaneCase "null provider$($j[0]): auth" $j[1] @((New-NvLanePass 0 -Probe $auth))
        New-NvLaneCase "null provider$($j[0]): limited reads the claude block" $j[1] @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block (New-NvLaneBlockAnswer 3600)))
        New-NvLaneCase "null provider$($j[0]): the third probe failure" $j[1] @((New-NvLanePass 0 -Probe $fail)) (New-NvLaneW -ProbeFails @((New-NvLanePair $(if ($j[1].Contains('home')) { '|work' } else { '' }) 2)))
        New-NvLaneCase "null provider$($j[0]): allowed" $j[1] @((New-NvLanePass 0 -Probe $allowed))
    }

    # --- lanes ---
    New-NvLaneCase 'lanes: Claude is the claude lane, case-blind' (New-NvLaneJob -Provider 'Claude') @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Blocked @((New-NvLanePair 'claude' (New-NvLaneBlock 600))))
    New-NvLaneCase 'lanes: a Claude job reads the page and is called Claude' (New-NvLaneJob -Provider 'Claude') @((New-NvLanePass 0 -Probe $over -Status (New-NvLaneStatus 'major_outage')))
    New-NvLaneCase 'lanes: CODEX takes the codex block reader' (New-NvLaneJob -Provider 'CODEX' -Seq 8) @((New-NvLanePass 0 -Probe (New-NvLaneProbe 'limited') -Block (New-NvLaneBlockAnswer 3600)))
    New-NvLaneCase 'lanes: a home is a lane of its own' (New-NvLaneJob -JobHome 'work') @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Blocked @((New-NvLanePair 'claude' (New-NvLaneBlock 600))) -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage -600 600 -Reminded $null))))
    New-NvLaneCase 'lanes: a home in other letters' (New-NvLaneJob -JobHome 'WORK') @((New-NvLanePass 0 -Probe $allowed)) (New-NvLaneW -Blocked @((New-NvLanePair 'claude|work' (New-NvLaneBlock 600))))
    New-NvLaneCase 'lanes: the key keeps its first spelling' (New-NvLaneJob -Provider 'Claude') @(
        (New-NvLanePass 0 -Probe (& $lim 3600)), (New-NvLanePass 600 -Probe $allowed),
        (New-NvLanePass 1200 -Probe (& $lim 4800) -Job (New-NvLaneJob -Provider 'claude')), (New-NvLanePass 1800 -Probe $over -Status (New-NvLaneStatus 'major_outage') -Job (New-NvLaneJob -Provider 'CLAUDE')))
    New-NvLaneCase 'lanes: two lanes in one W' $cl @((New-NvLanePass 0 -Probe $allowed), (New-NvLanePass 60 -Probe (& $lim 3600) -Job $cx), (New-NvLanePass 120 -Job $cl))

    # --- status: Get-ChatqClaudeStatus on seam files ---
    function S($Name, $File, [switch]$Bom, [switch]$Missing) {
        $in = [ordered]@{ kind = 'status' }
        if (-not $Missing) { $in['file'] = $File; $in['bom'] = [bool]$Bom }
        [ordered]@{ name = "status: $Name"; input = $in }
    }
    $comp = { param($n, $s) $o = '{"name":"' + $n + '"'; if ($null -ne $s) { $o += ',"status":"' + $s + '"' }; $o + '}' }
    $doc = { param($c) '{"page":{"id":"x"},"components":[' + ($c -join ',') + ']}' }
    S 'Claude Code present' (& $doc @((& $comp 'Claude Code' 'operational')))
    S 'Claude Code among others' (& $doc @((& $comp 'claude.ai' 'major_outage'), (& $comp 'Claude Code' 'degraded_performance'), (& $comp 'Claude API (api.anthropic.com)' 'operational')))
    S 'Claude Code after a Claude API' (& $doc @((& $comp 'Claude API (api.anthropic.com)' 'major_outage'), (& $comp 'Claude Code' 'operational')))
    S 'two Claude Code components, the first' (& $doc @((& $comp 'Claude Code' 'partial_outage'), (& $comp 'Claude Code' 'operational')))
    S 'only Claude API (x)' (& $doc @((& $comp 'claude.ai' 'operational'), (& $comp 'Claude API (api.anthropic.com)' 'under_maintenance')))
    S 'two Claude API components, the first' (& $doc @((& $comp 'Claude API (a)' 'partial_outage'), (& $comp 'Claude API (b)' 'operational')))
    S 'Claude API with nothing after it is not Claude API*' (& $doc @((& $comp 'Claude APIs' 'operational')))
    S 'neither' (& $doc @((& $comp 'claude.ai' 'operational'), (& $comp 'Console' 'major_outage')))
    S 'no components' '{"components":[]}'
    S 'components is not a list' '{"components":{"name":"Claude Code","status":"operational"}}'
    S 'no components key' '{"page":{}}'
    S 'a missing status is an empty string' (& $doc @((& $comp 'Claude Code' $null)))
    S 'a null status is an empty string' '{"components":[{"name":"Claude Code","status":null}]}'
    S 'a status that is not a string' '{"components":[{"name":"Claude Code","status":3}]}'
    S 'mixed case Claude Code' (& $doc @((& $comp 'claude CODE' 'operational')))
    S 'mixed case Claude API' (& $doc @((& $comp 'CLAUDE api (x)' 'major_outage')))
    S 'a BOM' (& $doc @((& $comp 'Claude Code' 'operational'))) -Bom
    S 'a file that does not parse' 'this is not json'
    S 'an empty file' ''
    S 'a trailing comma, which only pwsh 7 reads' '{"components":[{"name":"Claude Code","status":"operational"},]}'
    S 'a trailing comma in an object' '{"components":[{"name":"Claude Code","status":"operational",}]}'
    S 'a comment, which only pwsh 7 reads' ("{`"components`":[{`"name`":`"Claude Code`",`"status`":`"operational`"}]} // done")
    S 'a top-level list' '[{"name":"Claude Code","status":"operational"}]'
    S 'a missing file' $null -Missing

    # --- autogate ---
    function G($Name, $Job, $Marker, [string]$Cut = 'overloaded', $W = $null, [switch]$Queued, [switch]$NoMarker) {
        # the chat after a 529, still there or moved on since, by $Cut
        $uuid = [string]$Job['cutUuid']
        $said = { param($id, $more, $text) '{"type":"assistant","uuid":"' + $id + '","timestamp":"2026-10-15T08:55:00.000Z",' + $more + '"message":{"role":"assistant","content":[{"type":"text","text":"' + $text + '"}]}}' }
        $err = { param($id) & $said $id '"isApiErrorMessage":true,"apiErrorStatus":529,' 'API Error: 529 overloaded' }
        $ask = '{"type":"user","timestamp":"2026-10-15T08:50:00.000Z","message":{"role":"user","content":"fix it"}}'
        $chat = switch ($Cut) {
            'overloaded' { , @($ask, (& $err $uuid)) }
            'limit' { , @($ask, (& $said $uuid '"error":"rate_limit","quotaLimits":{"resetsAt":1792058400},' 'limit')) }
            'none' { , @($ask, (& $err $uuid), $ask, (& $said 'r-1' '' 'done')) }
            'again' { , @($ask, (& $err $uuid), $ask, (& $err 'cut-2')) }
            'gone' { $null }
            default { throw "no cut '$Cut'" }
        }
        $in = [ordered]@{ kind = 'autogate'; job = $Job; queued = [bool]$Queued }
        if ($null -ne $chat) { $in['chat'] = @($chat) }
        if (-not $NoMarker) { $in['marker'] = $Marker }
        if ($null -ne $W) { $in['w'] = $W }
        [ordered]@{ name = "autogate: $Name"; input = $in }
    }
    $au = New-NvLaneJob -Auto
    $mk = [ordered]@{ why = 'overloaded'; cutAt = (T -300) }
    G 'enter: a 529 marker for an auto job' $au $mk
    G 'enter: no marker file' $au $null -NoMarker
    G 'enter: a marker of a limit, not a 529' $au ([ordered]@{ why = 'limit'; cutAt = (T -300); resetsAt = (T 3600) })
    G 'enter: a marker with no cutAt' $au ([ordered]@{ why = 'overloaded' })
    G 'enter: the chat moved on' $au $mk -Cut 'none'
    G 'enter: the chat was cut off again since' $au $mk -Cut 'again'
    G 'enter: the chat''s last turn is a limit' $au $mk -Cut 'limit'
    G 'enter: the transcript is gone' $au $mk -Cut 'gone'
    G 'enter: a 529 on the day before' $au ([ordered]@{ why = 'overloaded'; cutAt = (T -39600) })
    G 'enter: a marker''s why in other letters' $au ([ordered]@{ why = 'Overloaded'; cutAt = (T -300) })
    G 'enter: a cutAt that is no date' $au ([ordered]@{ why = 'overloaded'; cutAt = 'soon' })
    G 'enter: not an auto job' (New-NvLaneJob) $mk
    G 'enter: a codex auto job' (New-NvLaneJob -Provider 'codex' -Auto) $mk
    G 'enter: a null provider' (New-NvLaneJob -Provider $null -Auto) $mk
    G 'enter: provider in other letters' (New-NvLaneJob -Provider 'Claude' -Auto) $mk
    G 'enter: an auto job with a home' (New-NvLaneJob -JobHome 'work' -Auto) $mk
    G 'enter: a probe said allowed after the 529' $au $mk -W (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude' (T -100))))
    G 'enter: a probe said allowed before the 529' $au $mk -W (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude' (T -900))))
    G 'enter: allowed at the cut-off itself' $au $mk -W (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude' (T -300))))
    G 'enter: a null lastAllowed pair' $au $mk -W (New-NvLaneW -LastAllowed @((New-NvLanePair 'claude' $null)))
    G 'enter: the lane is in an outage already' $au $mk -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage -60 0 -Reminded $null))))
    G 'enter: the lane''s outage is a cleared pair' $au $mk -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' $null)))
    G 'enter: another lane''s outage' $au $mk -W (New-NvLaneW -Outage @((New-NvLanePair 'codex' (New-NvLaneOutage -60 0 -Reminded $null))))
    G 'enter: a session id with an underscore has no marker path' ([ordered]@{ id = 'j7'; seq = 7; title = 'chat 7'; provider = 'claude'; auto = $true; sessionId = 'sess_1'; cutUuid = 'cut-1' }) $mk
    G 'enter: a cut uuid with a space has no marker path' ([ordered]@{ id = 'j7'; seq = 7; title = 'chat 7'; provider = 'claude'; auto = $true; sessionId = 'sess-1'; cutUuid = 'cut 1' }) $mk
    G 'enter: no session id' ([ordered]@{ id = 'j7'; seq = 7; title = 'chat 7'; provider = 'claude'; auto = $true; cutUuid = 'cut-1' }) $mk
    G 'enter: no cut uuid' ([ordered]@{ id = 'j7'; seq = 7; title = 'chat 7'; provider = 'claude'; auto = $true; sessionId = 'sess-1' }) $mk
    G 'enter: a key of capitals and digits' ([ordered]@{ id = 'j7'; seq = 7; title = 'chat 7'; provider = 'claude'; auto = $true; sessionId = 'ABC-123'; cutUuid = 'Z9-z' }) $mk
    G 'enter: auto as the string true' ([ordered]@{ id = 'j7'; seq = 7; title = 'chat 7'; provider = 'claude'; auto = 'true'; sessionId = 'sess-1'; cutUuid = 'cut-1' }) $mk
    G 'enter: auto as 0' ([ordered]@{ id = 'j7'; seq = 7; title = 'chat 7'; provider = 'claude'; auto = 0; sessionId = 'sess-1'; cutUuid = 'cut-1' }) $mk
    G 'clear: an auto job''s outage, its job still queued and the 529 still the last turn' $au $mk -Queued -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob 'j7'))))
    G 'clear: its job is gone' $au $mk -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob 'j7'))))
    G 'clear: its job queued, the chat moved on' $au $mk -Queued -Cut 'none' -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob 'j7'))))
    G 'clear: its job queued, the chat at a limit now' $au $mk -Queued -Cut 'limit' -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob 'j7'))))
    G 'clear: the outage is another job''s' $au $mk -Queued -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob 'j9'))))
    G 'clear: an outage with no auto job' $au $mk -Queued -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage -60 0 -Reminded $null))))
    G 'clear: an outage with an empty auto job' $au $mk -Queued -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob ''))))
    G 'clear: no marker, the auto outage goes' $au $null -NoMarker -W (New-NvLaneW -Outage @((New-NvLanePair 'claude' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob 'j7'))))
    G 'clear: a lane with a home' (New-NvLaneJob -JobHome 'work' -Auto) $mk -W (New-NvLaneW -Outage @((New-NvLanePair 'claude|work' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob 'j7'))))
    G 'clear: the lane in other letters' $au $mk -W (New-NvLaneW -Outage @((New-NvLanePair 'CLAUDE' (New-NvLaneOutage 0 0 -60 -Attempts 0 -AutoJob 'j7'))))
} -Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'confirm' { return , @(Get-NvLaneConfirm $In) }
        'status' { return (Get-NvLaneStatusAnswer $In $Name) }
        'autogate' { return (Get-NvLaneAutogate $In $Name) }
        default { throw "no lane kind '$($In.kind)'" }
    }
}
