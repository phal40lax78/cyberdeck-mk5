# tests/vectors/overlay-chip.ps1: native/vectors/overlay-chip.json, the chip's
# open as the Rust overlay runs it itself (native/overlay/collect/src/chip.rs):
# Show-ChatFresh -Via chip (src/live-chats.ps1) over a case's registry,
# transcript, jobs and run state. The runner is
# native/overlay/collect/tests/chip.rs. One kind of input:
#
# - show: the whole call. input.sid, cwd ({D} is the case's data/; make: the
#   folder is made or not), title, registry (the live sessions: pid, sid,
#   status, kind, entrypoint, startedAt in epoch ms), parents (what
#   $script:ChatParentSeam answers by the entry's pid: {pid, name, start} or
#   null), transcript (null: none; else file, text and mtime, under
#   home/projects/p/), jobs (id, seq, state, sessionId, title, home), runState
#   (the text of data/run-state, null for none; a case may add runStates,
#   the texts of data/run-states/<name>), exact (whether a window's
#   title is on the folder: ChatWindowTitlesSeam answers a title on its leaf,
#   or none) and code (ok, no-code or code-failed: what ChatCodeSeam answers).
#   The answer is {exit, request, log, code}: the exit code; data/open-request
#   parsed, its id and at masked, its paths as <D>/x and its keys in file
#   order under <order> (null when none was written); watcher.log's lines
#   without their stamp, a show (chip) line cut at ' in ' (the time and the
#   laps follow); and the folder code -n was given, as <D>/x, or null.
#
# An exit of 30 is answered by the Rust open too, with the same log line: it
# finds the chat by the index as PowerShell does (overlay-text's findpath
# cases). Every registry entry is alive, the clock is pinned and the zone is
# Korea Standard Time.

$script:NvOpenChipNow = '2026-10-15T05:00:00.000Z'
$script:NvOpenChipSid = 'aaaaaaaa-0000-4000-8000-000000000001'
$script:NvOpenChipCalls = $null
$script:NvOpenChipCodeMode = 'ok'

function Get-NvOpenChipMs([string]$At) {
    return ([DateTimeOffset]::Parse($At, $script:NvInv)).ToUnixTimeMilliseconds()
}

function New-NvOpenChipCase([string]$Name, $Over = $null) {
    $in = [ordered]@{ kind = 'show'; sid = $script:NvOpenChipSid; cwd = '{D}\proj'; make = $true; title = 'a chat'
        registry = @(); parents = [ordered]@{}
        transcript = [ordered]@{ file = $script:NvOpenChipSid; text = (Get-NvOpenChipUserLine); mtime = '2026-10-15T03:00:00.000Z' }
        jobs = @(); runState = $null; exact = $true; code = 'ok'
    }
    if ($Over) { foreach ($k in $Over.Keys) { $in[$k] = $Over[$k] } }
    return [ordered]@{ name = "show $Name"; input = $in }
}

function Get-NvOpenChipUserLine([string]$Extra = '') {
    return '{"type":"user","message":{"role":"user","content":"hello"},"timestamp":"2026-10-15T01:00:00.000Z","sessionId":"' + $script:NvOpenChipSid + '"' + $Extra + "}`n"
}

function New-NvOpenChipEntry([int]$EntryPid, [string]$Status = 'idle', [string]$Kind = 'interactive', [string]$Ep = 'claude-vscode') {
    return [ordered]@{ pid = $EntryPid; sid = $script:NvOpenChipSid; status = $Status; kind = $Kind; entrypoint = $Ep; startedAt = (Get-NvOpenChipMs '2026-10-15T02:00:00.000Z') }
}

function New-NvOpenChipParent([int]$ParentPid, [string]$Name = 'Code') {
    return [ordered]@{ pid = $ParentPid; name = $Name; start = $null }
}

function New-NvOpenChipJob([string]$Id, [int]$Seq, [string]$State = 'running', [string]$Title = '', [string]$JobHome = '') {
    $j = [ordered]@{ id = $Id; seq = $Seq; state = $State; sessionId = $script:NvOpenChipSid }
    if ($Title) { $j['title'] = $Title }
    if ($JobHome) { $j['home'] = $JobHome }
    return $j
}

# a tool result line as Claude Code writes it, for work sent to the background
function New-NvOpenChipBgLine([string]$At) {
    $wf = [ordered]@{ status = 'async_launched'; taskId = 'w1'; taskType = 'local_workflow'; workflowName = 'review'; runId = 'wf_run-1' }
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'
                message = [ordered]@{ role = 'user'; content = @([ordered]@{ tool_use_id = 'toolu_bg'; type = 'tool_result'; content = 'launched' }) }
                toolUseResult = $wf; timestamp = $At; sessionId = $script:NvOpenChipSid; entrypoint = 'claude-vscode' }) -Compress) + "`n"
}

function New-NvOpenChipBgNote {
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'
                content = "<task-notification>`n<task-id>w1</task-id>`n<status>completed</status>`n</task-notification>" }; timestamp = '2026-10-15T02:55:00.000Z' }) -Compress) + "`n"
}

# --- the fixture ---------------------------------------------------------------

function Set-NvOpenChipFiles($In, [string]$Dir, [string]$Cwd) {
    $u8 = $script:NvUtf8
    $ch = Join-Path $Dir 'home'
    $null = New-Item -ItemType Directory -Path (Join-Path $ch 'projects') -Force
    if ($In.make) { $null = New-Item -ItemType Directory -Path $Cwd -Force }
    if ($null -ne $In.transcript) {
        $p = Join-Path $ch ('projects\p\' + [string]$In.transcript.file + '.jsonl')
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        [IO.File]::WriteAllBytes($p, $u8.GetBytes([string]$In.transcript.text))
        [IO.File]::SetLastWriteTimeUtc($p, ([datetime]::Parse([string]$In.transcript.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)).ToUniversalTime())
    }
    foreach ($e in @($In.registry)) {
        $d = Join-Path $ch 'sessions'
        $null = New-Item -ItemType Directory -Path $d -Force
        $o = [ordered]@{ pid = [int]$e.pid; sessionId = [string]$e.sid; cwd = $Cwd; status = [string]$e.status; kind = [string]$e.kind; entrypoint = [string]$e.entrypoint; startedAt = [int64]$e.startedAt }
        [IO.File]::WriteAllBytes((Join-Path $d "$([int]$e.pid).json"), $u8.GetBytes((ConvertTo-NvJson $o -Compress)))
    }
    foreach ($j in @($In.jobs)) {
        $d = Join-Path $Dir 'queue'
        $null = New-Item -ItemType Directory -Path $d -Force
        $o = [ordered]@{ id = [string]$j.id; seq = [int]$j.seq; kind = 'prompt'; state = [string]$j.state; sessionId = [string]$j.sessionId; createdAt = '2026-10-15T04:00:00.000Z' }
        if (Get-NvHas $j 'title') { $o['title'] = [string]$j.title }
        if (Get-NvHas $j 'home') { $o['home'] = [string]$j.home }
        [IO.File]::WriteAllBytes((Join-Path $d "$([string]$j.id).json"), $u8.GetBytes((ConvertTo-NvJson $o -Compress)))
    }
    if ($null -ne $In.runState) { [IO.File]::WriteAllBytes((Join-Path $Dir 'run-state'), $u8.GetBytes([string]$In.runState)) }
    if (Get-NvHas $In 'runStates') {
        $d = Join-Path $Dir 'run-states'
        $null = New-Item -ItemType Directory -Path $d -Force
        foreach ($n in @($In.runStates.PSObject.Properties.Name)) { [IO.File]::WriteAllBytes((Join-Path $d $n), $u8.GetBytes([string]$In.runStates.$n)) }
    }
}

# --- the answer ----------------------------------------------------------------

function ConvertTo-NvOpenChipNorm($V, [string]$Dir) {
    # a value with every path made <D>/x, slashes forward
    if ($null -eq $V) { return $null }
    if ($V -is [string]) {
        $s = $V
        if ($s.StartsWith($Dir, [StringComparison]::OrdinalIgnoreCase)) { $s = '<D>' + $s.Substring($Dir.Length) }
        return $s.Replace('\', '/')
    }
    if ($V -is [System.Collections.IDictionary]) {
        $o = [ordered]@{}
        foreach ($k in @($V.PSBase.Keys)) { $o[[string]$k] = ConvertTo-NvOpenChipNorm $V[$k] $Dir }
        return $o
    }
    if ($V -is [System.Management.Automation.PSCustomObject]) {
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[$p.Name] = ConvertTo-NvOpenChipNorm $p.Value $Dir }
        return $o
    }
    if ($V -is [System.Collections.IEnumerable]) { return , @(foreach ($x in $V) { , (ConvertTo-NvOpenChipNorm $x $Dir) }) }
    return $V
}

function Get-NvOpenChipRequest([string]$Dir) {
    $p = Join-Path $Dir 'open-request'
    if (-not (Test-Path -LiteralPath $p)) { return $null }
    $o = Read-NvJson ([IO.File]::ReadAllText($p))
    $guid = '^[0-9a-f]{8}-([0-9a-f]{4}-){3}[0-9a-f]{12}$'
    $stamp = '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{7}(Z|[+-]\d\d:\d\d)$'
    $keys = [ordered]@{}
    foreach ($k in $o.PSObject.Properties) {
        $v = $k.Value
        if ($k.Name -eq 'id') { $keys['id'] = $(if ([string]$v -match $guid) { '<id>' } else { $v }) }
        elseif ($k.Name -eq 'at') { $keys['at'] = $(if ([string]$v -match $stamp) { '<at>' } else { $v }) }
        elseif ($k.Name -eq 'hostPids') { $keys['hostPids'] = [object[]]@(foreach ($x in @($v)) { [int]$x }) }
        else { $keys[$k.Name] = $v }
    }
    $keys['<order>'] = [object[]]@($o.PSObject.Properties | ForEach-Object { $_.Name })
    return ConvertTo-NvOpenChipNorm $keys $Dir
}

function Get-NvOpenChipLog([string]$Dir) {
    $p = Join-Path $Dir 'logs\watcher.log'
    if (-not (Test-Path -LiteralPath $p)) { return , [object[]]@() }
    return , [object[]]@(foreach ($l in [IO.File]::ReadAllText($p).Split("`n")) {
            if (-not $l) { continue }
            # the stamp, then two spaces
            $t = $l -replace '^\S+  ', ''
            if ($t.StartsWith('show (chip) ')) { $i = $t.IndexOf(' in '); if ($i -ge 0) { $t = $t.Substring(0, $i) } }
            $t
        })
}

# the call under one case's rig, in a function of its own so that the seams it
# sets are put back whatever happens
function Invoke-NvOpenChipShow($In, [string]$Dir, [string]$Cwd) {
    $wasAlive = $script:ChatqAliveSeam
    $wasParent = $script:ChatParentSeam
    $wasTitles = $script:ChatWindowTitlesSeam
    $wasCode = $script:ChatCodeSeam
    try {
        $answers = @{}
        foreach ($pp in $In.parents.PSObject.Properties) {
            $answers[[int]$pp.Name] = if ($null -eq $pp.Value) { $null } else {
                @{ Pid = [int]$pp.Value.pid; Name = [string]$pp.Value.name; StartTime = $(if ($null -eq $pp.Value.start) { $null } else { [datetime]::FromFileTime([long]$pp.Value.start) }) }
            }
        }
        $script:ChatqAliveSeam = { param($Entry) $true }
        $script:ChatParentSeam = { param($e) $answers[[int]$e.Pid] }.GetNewClosure()
        $leaf = [IO.Path]::GetFileName($Cwd.TrimEnd('\', '/'))
        $title = if ($In.exact) { "notes.md - $leaf - Visual Studio Code" } else { $null }
        $script:ChatWindowTitlesSeam = { if ($title) { @($title) } else { @() } }.GetNewClosure()
        $script:NvOpenChipCalls = [System.Collections.Generic.List[string]]::new()
        $script:NvOpenChipCodeMode = [string]$In.code
        $script:ChatCodeSeam = {
            param($f)
            $script:NvOpenChipCalls.Add($f)
            [pscustomobject]@{ Ok = ($script:NvOpenChipCodeMode -eq 'ok'); Code = $script:NvOpenChipCodeMode; Why = $null; Slow = $false }
        }
        $r = Show-ChatFresh -SessionId ([string]$In.sid) -Cwd $Cwd -Title ([string]$In.title) -ConfigDir (Join-Path $Dir 'home') -Via chip
        return [ordered]@{
            exit = [int]$r.ExitCode
            request = (Get-NvOpenChipRequest $Dir)
            log = (Get-NvOpenChipLog $Dir)
            code = $(if ($script:NvOpenChipCalls.Count) { ConvertTo-NvOpenChipNorm $script:NvOpenChipCalls[0] $Dir } else { $null })
        }
    }
    finally {
        $script:ChatqAliveSeam = $wasAlive
        $script:ChatParentSeam = $wasParent
        $script:ChatWindowTitlesSeam = $wasTitles
        $script:ChatCodeSeam = $wasCode
    }
}

Register-NvVector -Name 'overlay-chip' -About 'The chip''s open as the Rust overlay runs it itself: Show-ChatFresh -Via chip (src/live-chats.ps1) over a chat''s registry, transcript, jobs and run state - its exit code, the open or watch request it writes, the show (chip) line it logs and the folder it hands to code -n' -Cases {
    $ko = U '\uD55C\uAE00'
    $sid = $script:NvOpenChipSid
    $win = New-NvOpenChipEntry 4000001
    $win2 = New-NvOpenChipEntry 4000003
    $pw = [ordered]@{ '4000001' = (New-NvOpenChipParent 4000101) }
    $pw2 = [ordered]@{ '4000001' = (New-NvOpenChipParent 4000101); '4000003' = (New-NvOpenChipParent 4000103 'Code - Insiders') }
    $sdkHead = '{"type":"user","entrypoint":"sdk-cli","sessionId":"' + $sid + '"}' + "`n"
    $file = { param($Text, $Mtime = '2026-10-15T03:00:00.000Z') [ordered]@{ file = $sid; text = $Text; mtime = $Mtime } }
    $run = [ordered]@{ jobId = 'j1'; phase = 'running'; hostPids = @(4000101) }
    $rs = { param($o) ConvertTo-NvJson $o -Compress }
    $job = New-NvOpenChipJob 'j1' 3
    $mc = { param($n, $o = $null) New-NvOpenChipCase $n $o }

    # --- the id and the folder: bad, and not logged ---------------------------
    & $mc 'a bad id' ([ordered]@{ sid = 'not-a-sid' })
    & $mc 'an id that is one hex digit short' ([ordered]@{ sid = 'aaaaaaaa-0000-4000-8000-00000000001' })
    & $mc 'a folder that is not there' ([ordered]@{ cwd = '{D}\nope'; make = $false })
    & $mc 'no folder' ([ordered]@{ cwd = ''; make = $false })

    # --- no transcript: 30 ------------------------------------------------------
    & $mc 'no transcript' ([ordered]@{ transcript = $null })
    & $mc 'no transcript, a window holding it' ([ordered]@{ transcript = $null; registry = @($win); parents = $pw })

    # --- an open ---------------------------------------------------------------
    & $mc 'no live entry' ([ordered]@{})
    & $mc 'an entry of another chat' ([ordered]@{ registry = @([ordered]@{ pid = 4000005; sid = 'bbbbbbbb-0000-4000-8000-000000000002'; status = 'busy'; kind = 'interactive'; entrypoint = 'claude-vscode'; startedAt = (Get-NvOpenChipMs '2026-10-15T02:00:00.000Z') }) })
    & $mc 'idle in a window, exact' ([ordered]@{ registry = @($win); parents = $pw })
    & $mc 'idle in a window, not exact' ([ordered]@{ registry = @($win); parents = $pw; exact = $false })
    & $mc 'idle in two windows, exact' ([ordered]@{ registry = @($win, $win2); parents = $pw2 })
    & $mc 'idle in a window, the id in capitals' ([ordered]@{ sid = $sid.ToUpperInvariant(); registry = @($win); parents = $pw })
    & $mc 'idle in a window, a title in Korean with quotes' ([ordered]@{ title = ("it's " + $ko + ' "q" \'); registry = @($win); parents = $pw })
    & $mc 'idle in a window, no title' ([ordered]@{ title = ''; registry = @($win); parents = $pw })
    & $mc 'a folder with spaces' ([ordered]@{ cwd = '{D}\my proj'; registry = @($win); parents = $pw })
    & $mc 'a folder with a slash at its end' ([ordered]@{ cwd = '{D}\proj\'; registry = @($win); parents = $pw })
    & $mc 'a window whose parent is no one''s' ([ordered]@{ registry = @($win); parents = [ordered]@{ '4000001' = $null } })

    # --- held ------------------------------------------------------------------
    & $mc 'held busy' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'busy')); parents = $pw })
    & $mc 'held waiting, in capitals' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'Waiting')); parents = $pw })
    & $mc 'held busy, not exact' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'busy')); parents = $pw; exact = $false })
    & $mc 'held busy, no code' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'busy')); parents = $pw; code = 'no-code' })
    & $mc 'held busy, code failed' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'busy')); parents = $pw; code = 'code-failed' })
    & $mc 'held by a background workflow' ([ordered]@{ registry = @($win); parents = $pw; transcript = (& $file ((Get-NvOpenChipUserLine) + (New-NvOpenChipBgLine '2026-10-15T02:30:00.000Z'))) })
    & $mc 'a background workflow that ended' ([ordered]@{ registry = @($win); parents = $pw; transcript = (& $file ((Get-NvOpenChipUserLine) + (New-NvOpenChipBgLine '2026-10-15T02:30:00.000Z') + (New-NvOpenChipBgNote))) })

    # --- a terminal's ----------------------------------------------------------
    & $mc 'a terminal' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'idle' 'interactive' 'cli')); parents = $pw })
    & $mc 'a terminal under a shell' ([ordered]@{ registry = @($win); parents = [ordered]@{ '4000001' = (New-NvOpenChipParent 4000101 'pwsh') } })
    & $mc 'a terminal and a window' ([ordered]@{ registry = @($win, $win2); parents = [ordered]@{ '4000001' = (New-NvOpenChipParent 4000101); '4000003' = (New-NvOpenChipParent 4000103 'bash') } })

    # --- print mode ------------------------------------------------------------
    & $mc 'print mode by its entrypoint' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'idle' 'interactive' 'sdk-cli')); parents = $pw })
    & $mc 'print mode by its kind' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'idle' 'print' 'sdk-cli')); parents = $pw })
    & $mc 'a kind that is not interactive' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'idle' 'bg' '')); parents = $pw })

    # --- a queued prompt going into it: the watch ----------------------------------
    & $mc 'a watch with the run''s windows' ([ordered]@{ registry = @($win); parents = $pw; jobs = @($job); runState = (& $rs $run) })
    & $mc 'a watch while another job holds the slot: the run''s own file' ([ordered]@{ registry = @($win); parents = $pw; jobs = @($job); runStates = [ordered]@{ 'j1.json' = (& $rs $run) }; runState = (& $rs ([ordered]@{ jobId = 'j9'; phase = 'running'; hostPids = @(4000999) })) })
    & $mc 'a watch whose own file is no object: the slot that names the run' ([ordered]@{ registry = @($win); parents = $pw; jobs = @($job); runStates = [ordered]@{ 'j1.json' = '[1]' }; runState = (& $rs $run) })
    & $mc 'a watch with a stale run state' ([ordered]@{ registry = @($win); parents = $pw; jobs = @($job); runState = (& $rs ([ordered]@{ jobId = 'j0'; phase = 'running'; hostPids = @(4000101) })) })
    & $mc 'a watch with a run state that is done' ([ordered]@{ jobs = @($job); runState = (& $rs ([ordered]@{ jobId = 'j1'; phase = 'done'; hostPids = @(4000101) })) })
    & $mc 'a watch with no run state' ([ordered]@{ jobs = @($job) })
    & $mc 'a watch with a run state that is broken' ([ordered]@{ jobs = @($job); runState = '{"jobId":' })
    & $mc 'a watch, not exact' ([ordered]@{ jobs = @($job); runState = (& $rs $run); exact = $false })
    & $mc 'a watch, no code' ([ordered]@{ jobs = @($job); runState = (& $rs $run); code = 'no-code' })
    & $mc 'a watch, code failed' ([ordered]@{ jobs = @($job); runState = (& $rs $run); code = 'code-failed' })
    & $mc 'a watch, the job''s title when there is none' ([ordered]@{ title = ''; jobs = @((New-NvOpenChipJob 'j1' 3 'running' 'the job''s title' 'C:\home')); runState = (& $rs $run) })
    & $mc 'a watch, the title given wins' ([ordered]@{ jobs = @((New-NvOpenChipJob 'j1' 3 'running' 'the job''s title')); runState = (& $rs $run) })
    & $mc 'a job that is only queued is no watch' ([ordered]@{ registry = @($win); parents = $pw; jobs = @((New-NvOpenChipJob 'j1' 3 'queued')) })
    & $mc 'a job in capitals, running' ([ordered]@{ jobs = @((New-NvOpenChipJob 'j1' 3 'Running')); runState = (& $rs $run) })
    & $mc 'a watch on a chat in print mode' ([ordered]@{ registry = @((New-NvOpenChipEntry 4000001 'idle' 'interactive' 'sdk-cli')); parents = $pw; jobs = @($job); runState = (& $rs $run) })
    & $mc 'a watch on an unlisted head is no unlisted' ([ordered]@{ transcript = (& $file $sdkHead); jobs = @($job); runState = (& $rs $run) })
    & $mc 'a watch, the id in capitals and a seq' ([ordered]@{ sid = $sid.ToUpperInvariant(); jobs = @($job); runState = (& $rs $run) })

    # --- a chat Claude Code never lists ------------------------------------------
    $unl = & $file $sdkHead
    & $mc 'an unlisted head' ([ordered]@{ transcript = $unl })
    & $mc 'an unlisted head in a window, exact' ([ordered]@{ transcript = $unl; registry = @($win); parents = $pw })
    & $mc 'an unlisted head, not raised' ([ordered]@{ transcript = $unl; registry = @($win); parents = $pw; exact = $false })
    & $mc 'an unlisted head, no code' ([ordered]@{ transcript = $unl; code = 'no-code' })
    & $mc 'an unlisted head, code failed' ([ordered]@{ transcript = $unl; code = 'code-failed' })
    & $mc 'an unlisted head, held' ([ordered]@{ transcript = $unl; registry = @((New-NvOpenChipEntry 4000001 'busy')); parents = $pw })
    & $mc 'an unlisted head, held, code failed' ([ordered]@{ transcript = $unl; registry = @((New-NvOpenChipEntry 4000001 'busy')); parents = $pw; code = 'code-failed' })
    & $mc 'an unlisted head, held, not raised' ([ordered]@{ transcript = $unl; registry = @((New-NvOpenChipEntry 4000001 'busy')); parents = $pw; exact = $false })
    & $mc 'an unlisted head, a terminal''s' ([ordered]@{ transcript = $unl; registry = @((New-NvOpenChipEntry 4000001 'idle' 'interactive' 'cli')); parents = $pw })
    & $mc 'a head that names a window' ([ordered]@{ transcript = (& $file ('{"type":"user","entrypoint":"claude-vscode","sessionId":"' + $sid + '"}' + "`n")) })
    & $mc 'an empty transcript' ([ordered]@{ transcript = (& $file '') })

    # --- code -n -------------------------------------------------------------------
    & $mc 'no code command' ([ordered]@{ code = 'no-code' })
    & $mc 'code failed' ([ordered]@{ code = 'code-failed' })
    & $mc 'no code, in a window' ([ordered]@{ registry = @($win); parents = $pw; code = 'no-code' })
    & $mc 'code failed, in a window' ([ordered]@{ registry = @($win); parents = $pw; code = 'code-failed' })
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData $Name
    $cwd = ([string]$In.cwd).Replace('{D}', $dir)
    Set-NvOpenChipFiles $In $dir $cwd
    # the answer goes out in a holder: a list would be unrolled on its way
    $held = Use-NvTimeZone 'Korea Standard Time' {
        Use-NvClock $script:NvOpenChipNow {
            @{ v = (Invoke-NvOpenChipShow $In $dir $cwd) }
        }
    }
    return , $held.v
}
