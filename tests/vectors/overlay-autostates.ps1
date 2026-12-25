# tests/vectors/overlay-autostates.ps1: native/vectors/overlay-autostates.json,
# auto-continue's states for the overlay rows (native/overlay/collect/src/autostate.rs):
# what Get-ChatqAutoRowStates says of each cut-off chat, the config it reads,
# and the overlay pass's cadence. The scan that queues stays in PowerShell, so
# no case queues anything. Six kinds of case, each in a zone (input.zone: its
# Windows id, and the offsets the Rust runner reads it by); read by
# native/overlay/collect/tests/autostates.rs:
#
# - states: Get-ChatqAutoRowStates over input.cuts ({id, why, at, resetsAt,
#   limitUuid, cause}; UTC stamps), input.jobs (the job files as they are),
#   input.live ({sessionId, kind, entrypoint}), input.eta (job id -> its
#   text), input.cfg ({mode, since, chats {sid: {auto}}, streak {sid: {n,
#   uuid}}}) and input.markers (key -> body, or null for none read), at
#   input.now. The answer: each kept chat's state by session id.
# - config: Get-ChatqAutoConfig -Fresh over input.files (config.json and
#   data/auto-continue.json: {json|text, [mtime]}, null for no file).
# - held: Test-ChatqAutoHeldElsewhere of input.sid over input.live.
# - time: Format-ChatqAutoTime of input.when at input.now.
# - markers: Update-ChatOverlayAutoMarkers over input.files (marks, queue),
#   input.cuts and the open jobs input.jobs: the marker keys and the ended
#   jobs it keeps.
# - pass: Update-ChatOverlayAuto (no -Scan) over input.passes sharing one
#   context and one config cache, input.files written before the first pass
#   and a pass's own files before it. A pass at its now, look (the cut-off
#   look ran: Ctx.CutAt is Now), live, eta, jobs (the open ones), cuts (kept
#   from the pass before where absent). Per pass the states, the marker keys
#   (null where none is read), the ended jobs' ids and the error a throw gives.
#
# Times are UTC stamps; answers hold epoch ms. Zone Korea Standard Time unless
# a case says.

function Get-NvAutostatesKst { [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 } }
function Get-NvAutostatesPacific { [ordered]@{ id = 'Pacific Standard Time'; change = '2026-11-01T09:00:00Z'; before = -420; after = -480 } }

function ConvertTo-NvAutostatesLocal($Stamp) {
    if ($null -eq $Stamp -or $Stamp -eq '') { return $null }
    return [datetime]::Parse([string]$Stamp, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function Get-NvAutostatesErr([string]$Message) {
    if ($Message -match '^Cannot convert') { return 'cast' }
    return $Message
}

function ConvertTo-NvAutostatesCut($C) {
    return [pscustomobject]@{ Id = [string]$C.id; Title = ''; Why = [string]$C.why; At = (ConvertTo-NvAutostatesLocal $C.at)
        ResetsAt = (ConvertTo-NvAutostatesLocal $C.resetsAt); LimitUuid = [string]$C.limitUuid; Cause = [string]$C.cause }
}

function ConvertTo-NvAutostatesLive($L) {
    return @(foreach ($e in @($L)) {
            if ($e) { [pscustomobject]@{ SessionId = [string]$e.sessionId; Kind = [string]$e.kind; Entrypoint = [string]$e.entrypoint } }
        })
}

function ConvertTo-NvAutostatesEta($E) {
    $h = @{}
    if ($E) { foreach ($p in $E.PSObject.Properties) { $h[[string]$p.Name] = [string]$p.Value } }
    return $h
}

function ConvertTo-NvAutostatesConfig($C) {
    $chats = @{}
    if ($C.chats) { foreach ($p in $C.chats.PSObject.Properties) { $chats[$p.Name] = [pscustomobject]@{ auto = [string]$p.Value.auto } } }
    $streak = @{}
    if ($C.streak) { foreach ($p in $C.streak.PSObject.Properties) { $streak[$p.Name] = [pscustomobject]@{ n = [int]$p.Value.n; uuid = $(if ($p.Value.uuid) { [string]$p.Value.uuid } else { $null }) } } }
    return [pscustomobject]@{ Mode = [string]$C.mode; On = ([string]$C.mode -eq 'on'); Since = (ConvertTo-NvAutostatesLocal $C.since); Chats = $chats; Streak = $streak }
}

function ConvertTo-NvAutostatesMarkers($M) {
    if ($null -eq $M) { return $null }
    $h = @{}
    foreach ($p in $M.PSObject.Properties) { $h[[string]$p.Name] = $p.Value }
    return $h
}

function ConvertTo-NvAutostatesStates($States) {
    $o = [ordered]@{}
    $keys = [string[]]@($States.Keys)
    [Array]::Sort($keys, [StringComparer]::Ordinal)
    foreach ($k in $keys) {
        $s = $States[$k]
        $o[$k] = [ordered]@{ state = [string]$s.State; words = [string]$s.Words; long = [string]$s.Long; tag = [string]$s.Tag; why = [string]$s.Why; at = [string]$s.At
            seq = $(if ($null -ne $s.Seq) { [int]$s.Seq } else { $null }); jobId = $(if ($null -ne $s.JobId) { [string]$s.JobId } else { $null }) }
    }
    return $o
}

function Write-NvAutostatesFile([string]$Path, $Spec) {
    if ($null -eq $Spec) { if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath $Path -Force }; return }
    $null = New-Item -ItemType Directory -Path (Split-Path $Path -Parent) -Force
    $text = if ($Spec.PSObject.Properties['text']) { [string]$Spec.text } else { ConvertTo-NvJson $Spec.json -Compress }
    [IO.File]::WriteAllBytes($Path, $script:NvUtf8.GetBytes($text))
    $m = if ($Spec.PSObject.Properties['mtime']) { [string]$Spec.mtime } else { '2026-10-19T00:00:00Z' }
    [IO.File]::SetLastWriteTimeUtc($Path, [datetime]::Parse($m, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
}

function Write-NvAutostatesFiles($Files) {
    if (-not $Files) { return }
    if ($Files.PSObject.Properties['config']) { Write-NvAutostatesFile $script:ChatqConfigPath $Files.config }
    if ($Files.PSObject.Properties['auto']) { Write-NvAutostatesFile $script:ChatqAutoPath $Files.auto }
    foreach ($m in @($Files.marks)) {
        if ($null -eq $m) { continue }
        $p = Join-Path $script:ChatqAutoDir ([string]$m.name)
        if ($m.PSObject.Properties['delete'] -and $m.delete) { if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }; continue }
        Write-NvAutostatesFile $p $m
    }
    foreach ($j in @($Files.queue)) {
        if ($null -eq $j) { continue }
        Write-NvAutostatesFile (Join-Path $script:ChatqQueueDir "$([string]$j.json.id).json") $j
    }
}

function Invoke-NvAutostatesConfig($In, [string]$Name) {
    $null = Enter-NvData $Name
    $script:ChatqAutoCache = $null
    Write-NvAutostatesFiles $In.files
    try { $c = Get-ChatqAutoConfig -Fresh }
    catch { return [ordered]@{ error = (Get-NvAutostatesErr $_.Exception.Message) } }
    $chats = [ordered]@{}
    foreach ($k in ([string[]]@($c.Chats.Keys) | Sort-Object { $_ } )) { $chats[$k] = [ordered]@{ auto = [string]$c.Chats[$k].auto; at = [string]$c.Chats[$k].at; title = [string]$c.Chats[$k].title } }
    $streak = [ordered]@{}
    foreach ($k in ([string[]]@($c.Streak.Keys) | Sort-Object { $_ } )) {
        $u = $c.Streak[$k].uuid
        $streak[$k] = [ordered]@{ n = [int]$c.Streak[$k].n; uuid = $(if ($u) { [string]$u } else { $null }) }
    }
    return [ordered]@{ error = $null; mode = [string]$c.Mode; on = [bool]$c.On; sinceMs = $(if ($c.Since) { [int64](ConvertTo-ChatOverlayMs $c.Since) } else { $null })
        chats = $chats; streak = $streak; noticed = [bool]$c.Noticed; told = [bool]$c.Told; exists = [bool]$c.Exists; wanted = [bool](Test-ChatqAutoWanted $c) }
}

function Invoke-NvAutostatesMarkers($In, [string]$Name) {
    $null = Enter-NvData $Name
    Write-NvAutostatesFiles $In.files
    $ctx = [pscustomobject]@{ CutOff = @(foreach ($c in @($In.cuts)) { ConvertTo-NvAutostatesCut $c }); AutoMarkers = $null; AutoEnded = @()
        Jobs = @(foreach ($j in @($In.jobs)) { if ($j) { [pscustomobject]@{ Job = $j; First = '' } } }) }
    Use-NvClock ([string]$In.now) { Update-ChatOverlayAutoMarkers $ctx }
    $keys = [string[]]@($ctx.AutoMarkers.Keys)
    [Array]::Sort($keys, [StringComparer]::Ordinal)
    $ended = [string[]]@(foreach ($x in @($ctx.AutoEnded)) { [string]$x.id })
    [Array]::Sort($ended, [StringComparer]::Ordinal)
    return [ordered]@{ markers = @($keys); ended = @($ended) }
}

function Invoke-NvAutostatesPass($In, [string]$Name) {
    $null = Enter-NvData $Name
    $script:ChatqAutoCache = $null
    Write-NvAutostatesFiles $In.files
    $cuts = @(foreach ($c in @($In.cuts)) { ConvertTo-NvAutostatesCut $c })
    $ctx = [pscustomobject]@{ AutoOn = $false; AutoMarkers = $null; AutoEnded = @(); AutoStates = @{}; CutOff = $cuts; Jobs = @(); CutAt = $null }
    $out = New-Object System.Collections.Generic.List[object]
    foreach ($p in @($In.passes)) {
        Write-NvAutostatesFiles $p.files
        if ($p.PSObject.Properties['cuts']) { $ctx.CutOff = @(foreach ($c in @($p.cuts)) { ConvertTo-NvAutostatesCut $c }) }
        $ctx.Jobs = @(foreach ($j in @($p.jobs)) { if ($j) { [pscustomobject]@{ Job = $j; First = '' } } })
        $now = ConvertTo-NvAutostatesLocal $p.now
        $ctx.CutAt = if ($p.look) { $now } else { $now.AddMinutes(-1) }
        $live = ConvertTo-NvAutostatesLive $p.live
        $eta = ConvertTo-NvAutostatesEta $p.eta
        $err = $null
        $script:OverlayAutostatesCtx = $ctx
        $script:OverlayAutostatesArgs = @{ Live = $live; Now = $now; Eta = $eta }
        try { Use-NvClock ([string]$p.now) { $a = $script:OverlayAutostatesArgs; $null = Update-ChatOverlayAuto -Ctx $script:OverlayAutostatesCtx @a } }
        catch { $err = Get-NvAutostatesErr $_.Exception.Message }
        $keys = $null
        $markers = $null
        if ($null -ne $ctx.AutoMarkers) {
            $keys = [string[]]@($ctx.AutoMarkers.Keys)
            [Array]::Sort($keys, [StringComparer]::Ordinal)
            $markers = @($keys)
        }
        $ended = [string[]]@(foreach ($x in @($ctx.AutoEnded)) { if ($x) { [string]$x.id } })
        [Array]::Sort($ended, [StringComparer]::Ordinal)
        [void]$out.Add([ordered]@{ states = (ConvertTo-NvAutostatesStates $ctx.AutoStates); markers = $markers; ended = @($ended); error = $err })
    }
    return [ordered]@{ passes = $out.ToArray() }
}

Register-NvVector -Name 'overlay-autostates' -About "Auto-continue's states for the overlay rows: Get-ChatqAutoRowStates over scripted cut-offs, jobs, live entries, config and markers; Get-ChatqAutoConfig, Test-ChatqAutoHeldElsewhere, Format-ChatqAutoTime, Update-ChatOverlayAutoMarkers and Update-ChatOverlayAuto's cadence; times are UTC, the zone Korea Standard Time unless a case says" -Cases {
    $kst = Get-NvAutostatesKst
    $pac = Get-NvAutostatesPacific
    $now = '2026-10-20T01:00:00Z'
    # a cut-off: the limit, 10 minutes ago, resetting at 10:30 local
    $cutf = { param($id = 'sid1', $why = 'limit', $at = '2026-10-20T00:50:00Z', $reset = '2026-10-20T01:30:00Z', $uuid = 'u1', $cause = '')
        [ordered]@{ id = $id; why = $why; at = $at; resetsAt = $reset; limitUuid = $uuid; cause = $cause } }
    $cfgf = { param($mode = 'on', $more = @{})
        $c = [ordered]@{ mode = $mode; since = '2026-10-19T00:00:00Z'; chats = [ordered]@{}; streak = [ordered]@{} }
        foreach ($k in @($more.Keys | Sort-Object)) { $c[$k] = $more[$k] }
        $c }
    $jobf = { param($id, $seq, $state, $auto = $true, $sid = 'sid1', $more = @{})
        $j = [ordered]@{ id = $id; seq = $seq; sessionId = $sid; state = $state }
        if ($auto) { $j['auto'] = $true }
        foreach ($k in @($more.Keys | Sort-Object)) { $j[$k] = $more[$k] }
        $j }
    $livef = { param($sid = 'sid1', $kind = 'interactive', $ep = 'claude-vscode') [ordered]@{ sessionId = $sid; kind = $kind; entrypoint = $ep } }
    $S = { param($n, $o = @{})
        $i = [ordered]@{ kind = 'states'; zone = $kst; now = $now; cuts = @(& $cutf); jobs = @(); live = @(); eta = [ordered]@{}; cfg = (& $cfgf); markers = $null }
        foreach ($k in @($o.Keys | Sort-Object)) { $i[$k] = $o[$k] }
        [ordered]@{ name = "states $n"; input = $i } }
    $mk = { param($more = @{}) $m = [ordered]@{ at = '2026-10-20T00:55:00Z'; sessionId = 'sid1'; resetsAt = '2026-10-20T01:30:00Z' }; foreach ($k in @($more.Keys | Sort-Object)) { $m[$k] = $more[$k] }; $m }
    $limitCut = @(& $cutf)
    $ovCut = @(& $cutf 'sid1' 'overloaded' '2026-10-20T00:50:00Z' $null 'u1')

    # --- a restart ----------------------------------------------------------
    foreach ($c in 'oom', 'crash', '', 'OOM') {
        & $S "a restart, cause '$c'" @{ cuts = @(& $cutf 'sid1' 'restart' '2026-10-20T00:50:00Z' $null '' $c) }
    }
    & $S 'a restart is no state in the row when the switch is off' @{ cuts = @(& $cutf 'sid1' 'restart' '2026-10-20T00:50:00Z' $null '' 'oom'); cfg = (& $cfgf 'off') }
    & $S 'a restart beats a queued continue' @{ cuts = @(& $cutf 'sid1' 'restart' '2026-10-20T00:50:00Z' $null '' 'crash'); jobs = @((& $jobf 'j1' 4 'queued')) }
    & $S 'a restart, why in capitals' @{ cuts = @(& $cutf 'sid1' 'RESTART' '2026-10-20T00:50:00Z' $null '' 'oom') }

    # --- a continue queued for it -------------------------------------------
    & $S 'a running continue' @{ jobs = @((& $jobf 'j1' 7 'running')) }
    & $S 'a queued continue, the reset ahead, no time given' @{ jobs = @((& $jobf 'j1' 4 'queued')) }
    & $S 'a queued continue, eta next' @{ jobs = @((& $jobf 'j1' 4 'queued')); eta = [ordered]@{ j1 = 'next' } }
    & $S 'a queued continue, eta a time before the reset' @{ jobs = @((& $jobf 'j1' 4 'queued')); eta = [ordered]@{ j1 = '10:05' } }
    & $S 'a queued continue behind a job that is not queued' @{ jobs = @((& $jobf 'j1' 4 'queued')); eta = [ordered]@{ j1 = 'after #3' } }
    & $S 'a queued continue behind a job that waits for a time' @{ jobs = @((& $jobf 'j1' 4 'queued'), (& $jobf 'j3' 3 'queued' $false)); eta = [ordered]@{ j1 = 'after #3'; j3 = '10:31' } }
    & $S 'a queued continue behind a job that waits for a weekday time' @{ jobs = @((& $jobf 'j1' 4 'queued'), (& $jobf 'j3' 3 'queued' $false)); eta = [ordered]@{ j1 = 'after #3'; j3 = 'Tue 10:31 (note)' } }
    & $S 'a queued continue behind a job that waits for the next' @{ jobs = @((& $jobf 'j1' 4 'queued'), (& $jobf 'j3' 3 'queued' $false)); eta = [ordered]@{ j1 = 'after #3'; j3 = 'next' } }
    & $S 'a queue of jobs behind each other, two deep' @{ jobs = @((& $jobf 'j1' 4 'queued'), (& $jobf 'j3' 3 'queued' $false), (& $jobf 'j2' 2 'queued' $false)); eta = [ordered]@{ j1 = 'after #3'; j3 = 'after #2'; j2 = '10:40' } }
    & $S 'a queue that chases its own tail' @{ jobs = @((& $jobf 'j1' 4 'queued'), (& $jobf 'j3' 3 'queued' $false)); eta = [ordered]@{ j1 = 'after #3'; j3 = 'after #4' } }
    & $S 'a queued continue, the reset passed' @{ jobs = @((& $jobf 'j1' 4 'queued')); cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:30:00Z' '2026-10-20T00:45:00Z') }
    & $S 'a queued continue, the reset passed, a time and a note' @{ jobs = @((& $jobf 'j1' 4 'queued')); eta = [ordered]@{ j1 = '10:45 (waits for the lock)' }; cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:30:00Z' '2026-10-20T00:45:00Z') }
    & $S 'a queued continue, the reset passed, after another' @{ jobs = @((& $jobf 'j1' 4 'queued')); eta = [ordered]@{ j1 = 'after #3' }; cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:30:00Z' '2026-10-20T00:45:00Z') }
    & $S 'a queued continue, a note on the reset ahead' @{ jobs = @((& $jobf 'j1' 4 'queued')); eta = [ordered]@{ j1 = '10:05 (probe)' } }
    & $S 'a queued continue of a limit with no cut-off time' @{ jobs = @((& $jobf 'j1' 4 'queued')); cuts = @(& $cutf 'sid1' 'limit' $null '2026-10-20T01:30:00Z') }
    & $S 'a queued 529, no time' @{ cuts = $ovCut; jobs = @((& $jobf 'j1' 5 'queued')) }
    & $S 'a queued 529, eta next' @{ cuts = $ovCut; jobs = @((& $jobf 'j1' 5 'queued')); eta = [ordered]@{ j1 = 'next' } }
    & $S 'a queued 529, a time' @{ cuts = $ovCut; jobs = @((& $jobf 'j1' 5 'queued')); eta = [ordered]@{ j1 = '10:20' } }
    & $S 'a queued 529, a time and a note' @{ cuts = $ovCut; jobs = @((& $jobf 'j1' 5 'queued')); eta = [ordered]@{ j1 = '10:20 (probe)' } }
    & $S 'a queued 529, behind a job' @{ cuts = $ovCut; jobs = @((& $jobf 'j1' 5 'queued')); eta = [ordered]@{ j1 = 'after #4' } }
    & $S 'a queued 529, when Claude is back' @{ cuts = $ovCut; jobs = @((& $jobf 'j1' 5 'queued')); eta = [ordered]@{ j1 = 'when Claude is back' } }
    & $S 'a running 529 continue' @{ cuts = $ovCut; jobs = @((& $jobf 'j1' 5 'running')) }
    & $S 'a 529 with the switch off and a queued continue' @{ cuts = $ovCut; jobs = @((& $jobf 'j1' 5 'queued')); cfg = (& $cfgf 'off') }
    & $S 'a continue that is not auto-continue''s' @{ jobs = @((& $jobf 'j1' 4 'queued' $false)) }
    & $S 'a continue of another chat' @{ jobs = @((& $jobf 'j1' 4 'queued' $true 'sid2')) }
    & $S 'a continue that is done' @{ jobs = @((& $jobf 'j1' 4 'done')) }
    & $S 'a continue that failed, no marker' @{ jobs = @((& $jobf 'j1' 4 'failed')) }
    & $S 'a queued continue, state and chat in capitals' @{ jobs = @((& $jobf 'j1' 4 'QUEUED' $true 'SID1')) }
    & $S 'two continues: the first is the one' @{ jobs = @((& $jobf 'j1' 4 'queued'), (& $jobf 'j2' 5 'running')) }
    & $S 'a queued continue beats never' @{ jobs = @((& $jobf 'j1' 4 'queued')); cfg = (& $cfgf 'on' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'never' } } }) }
    & $S 'a queued continue with the switch off' @{ jobs = @((& $jobf 'j1' 4 'queued')); cfg = (& $cfgf 'off') }

    # --- never, off ---------------------------------------------------------
    & $S 'a chat set to never' @{ cfg = (& $cfgf 'on' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'never' } } }) }
    & $S 'never in capitals is not never' @{ cfg = (& $cfgf 'on' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'NEVER' } } }) }
    & $S 'the switch off' @{ cfg = (& $cfgf 'off') }
    & $S 'the switch on ask' @{ cfg = (& $cfgf 'ask') }
    & $S 'the switch off, the limit over' @{ cfg = (& $cfgf 'off'); cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:30:00Z' '2026-10-20T00:45:00Z') }
    & $S 'the switch off, no reset recorded' @{ cfg = (& $cfgf 'off'); cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:30:00Z' $null) }
    & $S 'the switch off, the reset tomorrow' @{ cfg = (& $cfgf 'off'); cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:30:00Z' '2026-10-21T00:30:00Z') }
    & $S 'the switch off, a 529' @{ cfg = (& $cfgf 'off'); cuts = $ovCut }
    & $S 'the switch on ask, a 529' @{ cfg = (& $cfgf 'ask'); cuts = $ovCut }
    & $S 'the switch off, a restart' @{ cfg = (& $cfgf 'off'); cuts = @(& $cutf 'sid1' 'restart' '2026-10-20T00:50:00Z' $null '' 'oom') }
    & $S 'the switch off, held by a terminal' @{ cfg = (& $cfgf 'off'); live = @((& $livef 'sid1' 'interactive' 'cli')) }
    & $S 'the switch off, a panel of VS Code holds it' @{ cfg = (& $cfgf 'off'); live = @((& $livef)) }
    & $S 'the switch off and another chat always: this one is off' @{ cfg = (& $cfgf 'off' @{ chats = [ordered]@{ sid2 = [ordered]@{ auto = 'always' } } }) }
    & $S 'the switch off and another chat always: a 529 is overloaded' @{ cfg = (& $cfgf 'ask' @{ chats = [ordered]@{ sid2 = [ordered]@{ auto = 'always' } } }); cuts = $ovCut }
    & $S 'the switch off and this chat always' @{ cfg = (& $cfgf 'off' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'always' } } }) }
    & $S 'a chat always, a 529' @{ cfg = (& $cfgf 'off' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'always' } } }); cuts = $ovCut }
    & $S 'never, the switch off: the idle rows have no never' @{ cfg = (& $cfgf 'off' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'never' } } }) }
    & $S 'never with another chat always' @{ cfg = (& $cfgf 'off' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'never' }; sid2 = [ordered]@{ auto = 'always' } } }) }

    # --- held elsewhere -----------------------------------------------------
    & $S 'a terminal holds it' @{ live = @((& $livef 'sid1' 'interactive' 'cli')) }
    & $S 'a background session holds it' @{ live = @((& $livef 'sid1' 'bg' 'claude-vscode')) }
    & $S 'a claude -p holds it' @{ live = @((& $livef 'sid1' 'print' '')) }
    & $S 'a panel of VS Code does not hold it' @{ live = @((& $livef)) }
    & $S 'a panel with no kind does not hold it' @{ live = @((& $livef 'sid1' '' 'claude-vscode')) }
    & $S 'a process with no entrypoint holds it' @{ live = @((& $livef 'sid1' 'interactive' '')) }
    & $S 'a terminal of another chat' @{ live = @((& $livef 'sid2' 'interactive' 'cli')) }
    & $S 'a terminal and a panel' @{ live = @((& $livef 'sid1' 'interactive' 'claude-vscode'), (& $livef 'sid1' 'interactive' 'cli')) }
    & $S 'a terminal, the chat in capitals' @{ live = @((& $livef 'SID1' 'interactive' 'cli')) }
    & $S 'a terminal, a restart: still a restart' @{ cuts = @(& $cutf 'sid1' 'restart' '2026-10-20T00:50:00Z' $null '' 'oom'); live = @((& $livef 'sid1' 'interactive' 'cli')) }
    & $S 'a terminal and a queued continue' @{ jobs = @((& $jobf 'j1' 4 'queued')); live = @((& $livef 'sid1' 'interactive' 'cli')) }
    & $S 'a terminal and never' @{ live = @((& $livef 'sid1' 'interactive' 'cli')); cfg = (& $cfgf 'on' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'never' } } }) }

    # --- the streak ---------------------------------------------------------
    & $S 'two failures in a row, no cut-off named' @{ cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid1 = [ordered]@{ n = 2; uuid = $null } } }) }
    & $S 'two failures, this cut-off' @{ cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid1 = [ordered]@{ n = 2; uuid = 'u1' } } }) }
    & $S 'two failures, another cut-off' @{ cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid1 = [ordered]@{ n = 2; uuid = 'u0' } } }) }
    & $S 'two failures, this cut-off, the uuid in capitals' @{ cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid1 = [ordered]@{ n = 2; uuid = 'U1' } } }) }
    & $S 'one failure' @{ cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid1 = [ordered]@{ n = 1; uuid = $null } } }) }
    & $S 'three failures' @{ cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid1 = [ordered]@{ n = 3; uuid = $null } } }) }
    & $S 'two failures of another chat' @{ cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid2 = [ordered]@{ n = 2; uuid = $null } } }) }
    & $S 'two failures, the cut-off named by its time' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:50:00Z' '2026-10-20T01:30:00Z' ''); cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid1 = [ordered]@{ n = 2; uuid = '639121122000000000' } } }) }
    & $S 'two failures and a marker: the streak comes first' @{ cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid1 = [ordered]@{ n = 2; uuid = $null } } }); markers = [ordered]@{ sid1_u1 = (& $mk) } }
    & $S 'two failures and a queued continue: the continue comes first' @{ cfg = (& $cfgf 'on' @{ streak = [ordered]@{ sid1 = [ordered]@{ n = 2; uuid = $null } } }); jobs = @((& $jobf 'j1' 4 'queued')) }

    # --- the markers --------------------------------------------------------
    & $S 'a marker that failed to queue' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ error = 'the queue is locked' }) } }
    & $S 'a marker whose job failed' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ jobId = 'j1' }) }; jobs = @((& $jobf 'j1' 4 'failed' $true 'sid1' @{ result = [ordered]@{ reason = 'no session' } })) }
    & $S 'a marker whose job failed, no reason' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ jobId = 'j1' }) }; jobs = @((& $jobf 'j1' 4 'failed')) }
    & $S 'a marker whose job needs input' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ jobId = 'j1' }) }; jobs = @((& $jobf 'j1' 4 'needs-input')) }
    & $S 'a marker whose job is done' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ jobId = 'j1' }) }; jobs = @((& $jobf 'j1' 4 'done')) }
    & $S 'a marker whose job is not there' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ jobId = 'j1' }) } }
    & $S 'a marker named by seq, the job failed' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ seq = @(4) }) }; jobs = @((& $jobf 'j1' 4 'failed' $false)) }
    & $S 'a marker named by seqs, one failed' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ seq = @(3, 4) }) }; jobs = @((& $jobf 'j0' 3 'done' $false), (& $jobf 'j1' 4 'failed' $false)) }
    & $S 'a marker named by one seq, not a list' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ seq = 4 }) }; jobs = @((& $jobf 'j1' 4 'needs-input' $false)) }
    & $S 'a marker named by seq, another chat''s job' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ seq = @(4) }) }; jobs = @((& $jobf 'j1' 4 'failed' $false 'sid2')) }
    & $S 'a marker answered leave' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ answer = 'leave' }) } }
    & $S 'a marker answered leave in capitals' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ answer = 'LEAVE' }) } }
    & $S 'a marker answered continue' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ answer = 'continue'; seq = @(4) }) } }
    & $S 'a marker whose continue was removed' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ jobId = 'j1' }) } }
    & $S 'a marker whose continue was removed, a 529' @{ cuts = $ovCut; markers = [ordered]@{ sid1_u1 = (& $mk @{ jobId = 'j1' }) } }
    & $S 'a marker with a body of nothing' @{ markers = [ordered]@{ sid1_u1 = [ordered]@{} } }
    & $S 'a marker made before its job' @{ markers = [ordered]@{ sid1_u1 = [ordered]@{ at = $null } } }
    & $S 'a marker for the cut-off named by its time' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:50:00Z' '2026-10-20T01:30:00Z' ''); markers = [ordered]@{ sid1_639121122000000000 = (& $mk @{ jobId = 'j1' }) } }
    & $S 'a marker of the same reset under another uuid' @{ markers = [ordered]@{ sid1_u0 = (& $mk @{ jobId = 'j1' }) } }
    & $S 'a marker of a reset 59 s apart' @{ markers = [ordered]@{ sid1_u0 = (& $mk @{ jobId = 'j1'; resetsAt = '2026-10-20T01:30:59Z' }) } }
    & $S 'a marker of a reset 60 s apart' @{ markers = [ordered]@{ sid1_u0 = (& $mk @{ jobId = 'j1'; resetsAt = '2026-10-20T01:31:00Z' }) } }
    & $S 'a marker of a reset 61 s apart' @{ markers = [ordered]@{ sid1_u0 = (& $mk @{ jobId = 'j1'; resetsAt = '2026-10-20T01:31:01Z' }) } }
    & $S 'a marker of a reset 61 s before' @{ markers = [ordered]@{ sid1_u0 = (& $mk @{ jobId = 'j1'; resetsAt = '2026-10-20T01:28:59Z' }) } }
    & $S 'a marker of the same reset, its job failed' @{ markers = [ordered]@{ sid1_u0 = (& $mk @{ jobId = 'j1' }) }; jobs = @((& $jobf 'j1' 4 'failed')) }
    & $S 'a marker of the same reset, its error' @{ markers = [ordered]@{ sid1_u0 = (& $mk @{ error = 'x' }) } }
    & $S 'a marker of the same reset, another chat' @{ markers = [ordered]@{ sid2_u0 = (& $mk @{ sessionId = 'sid2' }) } }
    & $S 'a marker of the same reset, the chat from its key' @{ markers = [ordered]@{ sid1_u0 = [ordered]@{ resetsAt = '2026-10-20T01:30:00Z'; jobId = 'j1' } } }
    & $S 'a marker of the same reset, a chat from its key in capitals' @{ markers = [ordered]@{ SID1_u0 = [ordered]@{ resetsAt = '2026-10-20T01:30:00Z'; jobId = 'j1' } } }
    & $S 'a marker with no reset of its own' @{ markers = [ordered]@{ sid1_u0 = [ordered]@{ sessionId = 'sid1'; jobId = 'j1' } } }
    & $S 'a marker with a reset that is no time' @{ markers = [ordered]@{ sid1_u0 = [ordered]@{ sessionId = 'sid1'; resetsAt = 'soon'; jobId = 'j1' } } }
    & $S 'a marker of a 529: no reset to hold it by' @{ cuts = $ovCut; markers = [ordered]@{ sid1_u0 = (& $mk @{ jobId = 'j1' }) } }
    & $S 'the cut-off''s own marker wins over a sibling that failed' @{ markers = [ordered]@{ sid1_u1 = (& $mk @{ answer = 'leave' }); sid1_u0 = (& $mk @{ error = 'x' }) } }
    & $S 'markers read, none for this chat' @{ markers = [ordered]@{} }
    & $S 'a marker of another chat only' @{ markers = [ordered]@{ sid2_u1 = (& $mk @{ sessionId = 'sid2' }) } }
    & $S 'markers not read at all (the switch on)' @{ markers = $null }
    & $S 'markers given while the switch is off are not read' @{ cfg = (& $cfgf 'off'); markers = [ordered]@{ sid1_u1 = (& $mk @{ answer = 'leave' }) } }

    # --- far, late, ready ---------------------------------------------------
    & $S 'a limit with the switch on: ready' @{}
    & $S 'a 529 with the switch on: ready' @{ cuts = $ovCut }
    & $S 'this chat always, the switch off: ready' @{ cfg = (& $cfgf 'off' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'always' } } }) }
    & $S 'always in capitals is not always' @{ cfg = (& $cfgf 'off' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'ALWAYS' } } }) }
    & $S 'no cut-off time recorded' @{ cuts = @(& $cutf 'sid1' 'limit' $null '2026-10-20T01:30:00Z') }
    & $S 'no cut-off time recorded, a 529' @{ cuts = @(& $cutf 'sid1' 'overloaded' $null $null) }
    & $S 'no uuid and no time' @{ cuts = @(& $cutf 'sid1' 'limit' $null '2026-10-20T01:30:00Z' '') }
    & $S 'no uuid: the time stands in' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:50:00Z' '2026-10-20T01:30:00Z' '') }
    & $S 'an id that would not make a file name' @{ cuts = @(& $cutf 'a b' 'limit') }
    & $S 'a uuid that would not make a file name' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:50:00Z' '2026-10-20T01:30:00Z' 'u_1') }
    & $S 'no reset time recorded' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:50:00Z' $null) }
    & $S 'cut off before auto-continue was on' @{ cfg = (& $cfgf 'on' @{ since = '2026-10-20T00:55:00Z' }) }
    & $S 'cut off at the time auto-continue was turned on' @{ cfg = (& $cfgf 'on' @{ since = '2026-10-20T00:50:00Z' }) }
    & $S 'no time auto-continue was turned on: now stands in' @{ cfg = (& $cfgf 'on' @{ since = $null }) }
    & $S 'cut off just under 12 h ago' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-19T13:00:01Z' '2026-10-19T13:30:00Z'); cfg = (& $cfgf 'on' @{ since = '2026-10-18T00:00:00Z' }) }
    & $S 'cut off exactly 12 h ago' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-19T13:00:00Z' '2026-10-19T13:30:00Z'); cfg = (& $cfgf 'on' @{ since = '2026-10-18T00:00:00Z' }) }
    & $S 'cut off over 12 h ago' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-19T12:59:59Z' '2026-10-19T13:30:00Z'); cfg = (& $cfgf 'on' @{ since = '2026-10-18T00:00:00Z' }) }
    & $S 'a reset 24 h after the cut-off' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:50:00Z' '2026-10-21T00:50:00Z') }
    & $S 'a reset over 24 h after the cut-off' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:50:00Z' '2026-10-21T00:50:01Z') }
    & $S 'a 529 over 12 h ago' @{ cuts = @(& $cutf 'sid1' 'overloaded' '2026-10-19T12:00:00Z' $null); cfg = (& $cfgf 'on' @{ since = '2026-10-18T00:00:00Z' }) }
    & $S 'first seen 30 minutes after the reset' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:00:00Z' '2026-10-20T00:30:00Z') }
    & $S 'first seen 31 minutes after the reset' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-19T23:59:00Z' '2026-10-20T00:29:00Z') }
    & $S 'first seen 5 minutes after the reset' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T00:00:00Z' '2026-10-20T00:55:00Z') }
    & $S 'a 529 cut off 30 minutes ago' @{ cuts = @(& $cutf 'sid1' 'overloaded' '2026-10-20T00:30:00Z' $null) }
    & $S 'a 529 cut off 31 minutes ago' @{ cuts = @(& $cutf 'sid1' 'overloaded' '2026-10-20T00:29:00Z' $null) }
    & $S 'another 5xx is a 529 too' @{ cuts = @(& $cutf 'sid1' 'server' '2026-10-20T00:50:00Z' $null) }
    & $S 'a limit whose why is in capitals' @{ cuts = @(& $cutf 'sid1' 'LIMIT') }
    & $S 'a reset tomorrow: the weekday in the words' @{ cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T14:50:00Z' '2026-10-20T15:30:00Z'); now = '2026-10-20T15:00:00Z'; cfg = (& $cfgf 'off') }
    & $S 'a queued continue past midnight: the weekday' @{ jobs = @((& $jobf 'j1' 4 'queued')); cuts = @(& $cutf 'sid1' 'limit' '2026-10-20T14:20:00Z' '2026-10-20T15:30:00Z'); now = '2026-10-20T14:30:00Z' }

    # --- several chats, and chats that are none -----------------------------
    & $S 'two chats, two states' @{ cuts = @((& $cutf 'sid1'), (& $cutf 'sid2' 'limit' '2026-10-20T00:50:00Z' '2026-10-20T01:30:00Z' 'u2')); cfg = (& $cfgf 'on' @{ chats = [ordered]@{ sid2 = [ordered]@{ auto = 'never' } } }) }
    & $S 'a 529 and a limit with the switch off' @{ cuts = @((& $cutf 'sid1'), (& $cutf 'sid2' 'overloaded' '2026-10-20T00:50:00Z' $null 'u2')); cfg = (& $cfgf 'off') }
    & $S 'a cut-off with no id' @{ cuts = @((& $cutf ''), (& $cutf 'sid2')) }
    & $S 'the same chat twice: the last one is kept' @{ cuts = @((& $cutf 'sid1' 'limit' '2026-10-20T00:50:00Z' '2026-10-20T01:30:00Z' 'u1'), (& $cutf 'sid1' 'limit' '2026-10-20T00:40:00Z' '2026-10-20T01:20:00Z' 'u2')) }
    & $S 'no cut-off' @{ cuts = @() }
    & $S 'chats in capitals' @{ cuts = @(& $cutf 'SID1'); cfg = (& $cfgf 'on' @{ chats = [ordered]@{ sid1 = [ordered]@{ auto = 'never' } } }) }

    # --- another zone -------------------------------------------------------
    & $S 'Pacific, a reset ahead in daylight time' @{ zone = $pac; now = '2026-10-30T20:00:00Z'; cuts = @(& $cutf 'sid1' 'limit' '2026-10-30T19:50:00Z' '2026-10-30T21:00:00Z'); cfg = (& $cfgf 'on' @{ since = '2026-10-30T00:00:00Z' }); jobs = @((& $jobf 'j1' 4 'queued')) }
    & $S 'Pacific, the clock goes back between the cut-off and the reset' @{ zone = $pac; now = '2026-11-01T08:30:00Z'; cuts = @(& $cutf 'sid1' 'limit' '2026-11-01T08:20:00Z' '2026-11-01T09:30:00Z'); cfg = (& $cfgf 'off') }
    & $S 'Pacific, a queued continue after the clock went back' @{ zone = $pac; now = '2026-11-01T09:10:00Z'; cuts = @(& $cutf 'sid1' 'limit' '2026-11-01T08:20:00Z' '2026-11-01T09:30:00Z'); cfg = (& $cfgf 'on' @{ since = '2026-10-31T00:00:00Z' }); jobs = @((& $jobf 'j1' 4 'queued')) }

    # --- Get-ChatqAutoConfig ------------------------------------------------
    $cf = { param($n, $files) [ordered]@{ name = "config $n"; input = [ordered]@{ kind = 'config'; zone = $kst; files = $files } } }
    $fc = { param($json) [ordered]@{ json = $json } }
    $ft = { param($text) [ordered]@{ text = $text } }
    & $cf 'no files' ([ordered]@{})
    & $cf 'config on, no state file' ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'on' })) })
    foreach ($v in $true, $false, 'ask', 'off', 'OFF', ' On ', 'false', 'False', 'true', 'maybe', 1, 0, $null, '') {
        & $cf "autoContinue $(ConvertTo-NvJson $v -Compress)" ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = $v })) })
    }
    & $cf 'config that is not json' ([ordered]@{ config = (& $ft 'not json') })
    & $cf 'config with no autoContinue' ([ordered]@{ config = (& $fc ([ordered]@{ recent = 2 })) })
    & $cf 'a state file with since' ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'on' })); auto = (& $fc ([ordered]@{ since = '2026-10-19T03:00:00Z' })) })
    & $cf 'a since with an offset' ([ordered]@{ auto = (& $fc ([ordered]@{ since = '2026-10-19T12:00:00+09:00' })) })
    & $cf 'a since that is no time' ([ordered]@{ auto = (& $fc ([ordered]@{ since = 'yesterday' })) })
    & $cf 'a since that is a number' ([ordered]@{ auto = (& $fc ([ordered]@{ since = 5 })) })
    & $cf 'a since of nothing' ([ordered]@{ auto = (& $fc ([ordered]@{ since = $null })) })
    & $cf 'chats set to always and never' ([ordered]@{ auto = (& $fc ([ordered]@{ chats = [ordered]@{ a = [ordered]@{ auto = 'always'; at = '10:00'; title = 'T' }; b = [ordered]@{ auto = 'never' }; c = [ordered]@{ auto = 'default' } } })) })
    & $cf 'chats in capitals' ([ordered]@{ auto = (& $fc ([ordered]@{ chats = [ordered]@{ a = [ordered]@{ auto = 'ALWAYS' }; b = [ordered]@{ auto = 'Never' } } })) })
    & $cf 'a chat that is no object' ([ordered]@{ auto = (& $fc ([ordered]@{ chats = [ordered]@{ a = 'always'; b = 5; c = $null } })) })
    & $cf 'a chat''s at and title that are numbers' ([ordered]@{ auto = (& $fc ([ordered]@{ chats = [ordered]@{ a = [ordered]@{ auto = 'never'; at = 5; title = 7 } } })) })
    & $cf 'chats that are none' ([ordered]@{ auto = (& $fc ([ordered]@{ chats = 'x' })) })
    & $cf 'a chat always: wanted with the switch off' ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'off' })); auto = (& $fc ([ordered]@{ chats = [ordered]@{ a = [ordered]@{ auto = 'always' } } })) })
    & $cf 'a chat never: nothing wanted' ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'ask' })); auto = (& $fc ([ordered]@{ chats = [ordered]@{ a = [ordered]@{ auto = 'never' } } })) })
    & $cf 'streak shapes' ([ordered]@{ auto = (& $fc ([ordered]@{ streak = [ordered]@{ a = 2; b = [ordered]@{ n = 1; uuid = 'u' }; c = $true; d = $null; e = [ordered]@{ n = '3' }; f = [ordered]@{}; g = [ordered]@{ n = 2; uuid = '' } } })) })
    & $cf 'a streak that rounds' ([ordered]@{ auto = (& $fc ([ordered]@{ streak = [ordered]@{ a = 2.5; b = [ordered]@{ n = 3.5 }; c = 0.5 } })) })
    & $cf 'a streak that is text' ([ordered]@{ auto = (& $fc ([ordered]@{ streak = [ordered]@{ a = [ordered]@{ n = 'abc' } } })) })
    & $cf 'a streak that is a bare text' ([ordered]@{ auto = (& $fc ([ordered]@{ streak = [ordered]@{ a = 'abc' } })) })
    & $cf 'a streak that is none' ([ordered]@{ auto = (& $fc ([ordered]@{ streak = $null })) })
    & $cf 'noticed and told' ([ordered]@{ auto = (& $fc ([ordered]@{ noticed = $true; told = 1 })) })
    & $cf 'noticed and told that are text' ([ordered]@{ auto = (& $fc ([ordered]@{ noticed = 'false'; told = '' })) })
    & $cf 'noticed and told that are zero' ([ordered]@{ auto = (& $fc ([ordered]@{ noticed = 0; told = 0 })) })
    & $cf 'a state file that is not json' ([ordered]@{ auto = (& $ft '{ not json') })
    & $cf 'a state file that is empty' ([ordered]@{ auto = (& $ft '') })
    & $cf 'a state file that is a number' ([ordered]@{ auto = (& $ft '5') })
    & $cf 'a state file that is a list' ([ordered]@{ auto = (& $ft '[1, 2]') })
    & $cf 'a state file that is an empty object' ([ordered]@{ auto = (& $fc ([ordered]@{})) })
    & $cf 'keys in capitals' ([ordered]@{ auto = (& $fc ([ordered]@{ Chats = [ordered]@{ a = [ordered]@{ auto = 'never' } }; SINCE = '2026-10-19T03:00:00Z' })) })

    # --- Test-ChatqAutoHeldElsewhere ----------------------------------------
    $hf = { param($n, $sid, $live) [ordered]@{ name = "held $n"; input = [ordered]@{ kind = 'held'; zone = $kst; sid = $sid; live = $live } } }
    & $hf 'no process' 'sid1' @()
    & $hf 'a terminal' 'sid1' @((& $livef 'sid1' 'interactive' 'cli'))
    & $hf 'a panel' 'sid1' @((& $livef))
    & $hf 'a panel in capitals' 'sid1' @((& $livef 'sid1' 'INTERACTIVE' 'CLAUDE-VSCODE'))
    & $hf 'a panel with no kind' 'sid1' @((& $livef 'sid1' '' 'claude-vscode'))
    & $hf 'no entrypoint' 'sid1' @((& $livef 'sid1' '' ''))
    & $hf 'a background session in VS Code' 'sid1' @((& $livef 'sid1' 'bg' 'claude-vscode'))
    & $hf 'another chat' 'sid1' @((& $livef 'sid2' 'interactive' 'cli'))
    & $hf 'the chat in capitals' 'SID1' @((& $livef 'sid1' 'interactive' 'cli'))
    & $hf 'a panel and a terminal' 'sid1' @((& $livef), (& $livef 'sid1' 'bg' 'cli'))

    # --- Format-ChatqAutoTime -----------------------------------------------
    $tf = { param($n, $when, $at = $now, $zone = $kst) [ordered]@{ name = "time $n"; input = [ordered]@{ kind = 'time'; zone = $zone; now = $at; when = $when } } }
    & $tf 'today' '2026-10-20T04:01:00Z'
    & $tf 'another day' '2026-10-21T04:01:00Z'
    & $tf 'a day before' '2026-10-19T04:01:00Z'
    & $tf 'a week on' '2026-10-27T04:01:00Z'
    & $tf 'none' $null
    & $tf 'the same local day across midnight in UTC' '2026-10-20T14:59:00Z'
    & $tf 'just past local midnight' '2026-10-20T15:00:00Z'
    & $tf 'Pacific, the clock went back' '2026-11-01T09:30:00Z' '2026-11-01T08:30:00Z' $pac

    # --- Update-ChatOverlayAutoMarkers --------------------------------------
    $kf = { param($n, $files, $cuts = @((& $cutf)), $jobs = @())
        [ordered]@{ name = "markers $n"; input = [ordered]@{ kind = 'markers'; zone = $kst; now = $now; files = $files; cuts = $cuts; jobs = $jobs } } }
    $mf = { param($name, $body = (& $mk)) [ordered]@{ name = $name; json = $body } }
    $qf = { param($job) [ordered]@{ json = $job } }
    & $kf 'no auto folder' ([ordered]@{})
    & $kf 'a marker of the chat cut off' ([ordered]@{ marks = @((& $mf 'sid1_u1.json')) })
    & $kf 'a marker of another chat' ([ordered]@{ marks = @((& $mf 'sid2_u1.json')) })
    & $kf 'every marker of the chat, not only its own cut-off''s' ([ordered]@{ marks = @((& $mf 'sid1_u1.json'), (& $mf 'sid1_u0.json'), (& $mf 'sid2_u1.json')) })
    & $kf 'a key in capitals' ([ordered]@{ marks = @((& $mf 'SID1_u1.json')) })
    & $kf 'a marker that is not json' ([ordered]@{ marks = @([ordered]@{ name = 'sid1_u1.json'; text = '{ not json' }) })
    & $kf 'a marker that is empty' ([ordered]@{ marks = @([ordered]@{ name = 'sid1_u1.json'; text = '' }) })
    & $kf 'other extensions' ([ordered]@{ marks = @((& $mf 'sid1_u1.txt'), (& $mf 'sid1_u2.json.bak'), (& $mf 'sid1_u3.shown')) })
    & $kf 'a key with no underscore' ([ordered]@{ marks = @((& $mf 'sid1.json')) })
    & $kf 'a jobId whose job ended: its file in the queue' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ jobId = 'j1' }))); queue = @((& $qf (& $jobf 'j1' 4 'failed'))) })
    & $kf 'a jobId whose job is still open: not read' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ jobId = 'j1' }))); queue = @((& $qf (& $jobf 'j1' 4 'queued'))) }) @((& $cutf)) @((& $jobf 'j1' 4 'queued'))
    & $kf 'a jobId whose file is gone' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ jobId = 'j9' }))) })
    & $kf 'a jobId whose file is not json' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ jobId = 'j1' }))); queue = @([ordered]@{ json = [ordered]@{ id = 'j1' }; text = 'x' }) })
    & $kf 'a seq list: the chat''s jobs of those numbers' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ seq = @(3, 4) }))); queue = @((& $qf (& $jobf 'j3' 3 'done' $false)), (& $qf (& $jobf 'j4' 4 'failed' $false)), (& $qf (& $jobf 'j5' 5 'failed' $false)), (& $qf (& $jobf 'j6' 4 'failed' $false 'sid2'))) })
    & $kf 'a seq list: an open job is not an ended one' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ seq = @(3, 4) }))); queue = @((& $qf (& $jobf 'j3' 3 'done' $false)), (& $qf (& $jobf 'j4' 4 'queued' $false))) }) @((& $cutf)) @((& $jobf 'j4' 4 'queued' $false))
    & $kf 'a seq that is one number' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ seq = 3 }))); queue = @((& $qf (& $jobf 'j3' 3 'done' $false))) })
    & $kf 'a seq list with a null' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ seq = @($null, 3) }))); queue = @((& $qf (& $jobf 'j3' 3 'done' $false))) })
    & $kf 'a seq list that is empty' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ seq = @() }))); queue = @((& $qf (& $jobf 'j3' 3 'done' $false))) })
    & $kf 'a jobId and a seq list: the jobId is the one' ([ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ jobId = 'j3'; seq = @(4) }))); queue = @((& $qf (& $jobf 'j3' 3 'done' $false)), (& $qf (& $jobf 'j4' 4 'failed' $false))) })
    & $kf 'two chats cut off' ([ordered]@{ marks = @((& $mf 'sid1_u1.json'), (& $mf 'sid2_u1.json'), (& $mf 'sid3_u1.json')) }) @((& $cutf), (& $cutf 'sid2'))
    & $kf 'no chat cut off' ([ordered]@{ marks = @((& $mf 'sid1_u1.json')) }) @()

    # --- Update-ChatOverlayAuto: the cadence --------------------------------
    $pf = { param($n, $files, $passes, $cuts = @((& $cutf)))
        [ordered]@{ name = "pass $n"; input = [ordered]@{ kind = 'pass'; zone = $kst; files = $files; cuts = $cuts; passes = $passes } } }
    $pp = { param($at = $now, $look = $true, $more = @{})
        $p = [ordered]@{ now = $at; look = $look }
        foreach ($k in @($more.Keys | Sort-Object)) { $p[$k] = $more[$k] }
        $p }
    $on = [ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'on' })); auto = (& $fc ([ordered]@{ since = '2026-10-19T00:00:00Z' })) }
    $onWith = { param($m) [ordered]@{ config = $on.config; auto = $on.auto; marks = $m } }
    & $pf 'the switch off: idle states, no marker read' ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'off' })); marks = @((& $mf 'sid1_u1.json')) }) @((& $pp))
    & $pf 'the switch on ask: idle states' ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'ask' })) }) @((& $pp))
    & $pf 'the switch on, a look: markers read' (& $onWith @((& $mf 'sid1_u1.json' (& $mk @{ answer = 'leave' })))) @((& $pp))
    & $pf 'the switch on, no look, none read yet: read' (& $onWith @((& $mf 'sid1_u1.json' (& $mk @{ answer = 'leave' })))) @((& $pp $now $false))
    & $pf 'a marker made after the look is not seen until the next look' (& $onWith @()) @(
        (& $pp),
        (& $pp '2026-10-20T01:00:02Z' $false @{ files = [ordered]@{ marks = @((& $mf 'sid1_u1.json' (& $mk @{ answer = 'leave' }))) } }),
        (& $pp '2026-10-20T01:01:00Z' $true))
    & $pf 'a marker removed after the look stays until the next look' (& $onWith @((& $mf 'sid1_u1.json' (& $mk @{ answer = 'leave' })))) @(
        (& $pp),
        (& $pp '2026-10-20T01:00:02Z' $false @{ files = [ordered]@{ marks = @([ordered]@{ name = 'sid1_u1.json'; delete = $true }) } }),
        (& $pp '2026-10-20T01:01:00Z' $true))
    & $pf 'an ended job a marker names is read with the markers' (& $onWith @((& $mf 'sid1_u1.json' (& $mk @{ jobId = 'j1' })))) @((& $pp))
    & $pf 'an ended job read at the look is kept for the passes between' ([ordered]@{ config = $on.config; auto = $on.auto; marks = @((& $mf 'sid1_u1.json' (& $mk @{ jobId = 'j1' }))); queue = @((& $qf (& $jobf 'j1' 4 'failed' $true 'sid1' @{ result = [ordered]@{ reason = 'no session' } }))) }) @(
        (& $pp),
        (& $pp '2026-10-20T01:00:02Z' $false),
        (& $pp '2026-10-20T01:00:04Z' $false))
    & $pf 'the switch turned off: idle, then on again reads the markers at once' (& $onWith @((& $mf 'sid1_u1.json' (& $mk @{ answer = 'leave' })))) @(
        (& $pp),
        (& $pp '2026-10-20T01:00:02Z' $false @{ files = [ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'off'; pad = 1 }) ); auto = $null } }),
        (& $pp '2026-10-20T01:00:04Z' $false @{ files = [ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'on'; pad = 1 }) ) } }))
    & $pf 'a config changed between passes is read again' ([ordered]@{ config = [ordered]@{ json = [ordered]@{ autoContinue = 'off' }; mtime = '2026-10-19T00:00:00Z' } }) @(
        (& $pp),
        (& $pp '2026-10-20T01:00:02Z' $false @{ files = [ordered]@{ config = [ordered]@{ json = [ordered]@{ autoContinue = 'ask' }; mtime = '2026-10-20T00:59:00Z' } } }),
        (& $pp '2026-10-20T01:00:04Z' $false @{ files = [ordered]@{ config = [ordered]@{ json = [ordered]@{ autoContinue = 'on' }; mtime = '2026-10-20T01:00:00Z' } } }))
    & $pf 'a chat set to always while the switch is off' ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'off' })); auto = (& $fc ([ordered]@{ since = '2026-10-19T00:00:00Z'; chats = [ordered]@{ sid1 = [ordered]@{ auto = 'always' } } })) }) @((& $pp))
    & $pf 'the open jobs carry the continue' (& $onWith @()) @((& $pp $now $true @{ jobs = @((& $jobf 'j1' 4 'queued')); eta = [ordered]@{ j1 = '10:05' } }))
    & $pf 'a continue that leaves the open jobs' (& $onWith @()) @(
        (& $pp $now $true @{ jobs = @((& $jobf 'j1' 4 'running')) }),
        (& $pp '2026-10-20T01:00:02Z' $false @{ jobs = @() }))
    & $pf 'the chat cut off no more: no state' (& $onWith @((& $mf 'sid1_u1.json' (& $mk @{ answer = 'leave' })))) @(
        (& $pp),
        (& $pp '2026-10-20T01:00:02Z' $false @{ cuts = @() }),
        (& $pp '2026-10-20T01:01:00Z' $true @{ cuts = @() }))
    & $pf 'a config that throws: the states stay, the error is said' ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'on' })); auto = (& $fc ([ordered]@{ since = '2026-10-19T00:00:00Z' })) }) @(
        (& $pp),
        (& $pp '2026-10-20T01:00:02Z' $false @{ files = [ordered]@{ auto = (& $fc ([ordered]@{ streak = [ordered]@{ sid1 = [ordered]@{ n = 'abc' } } })) } }),
        (& $pp '2026-10-20T01:00:04Z' $false @{ files = [ordered]@{ auto = (& $fc ([ordered]@{ since = '2026-10-19T00:00:00Z'; pad = 'x' })) } }))
    & $pf 'a streak that stops it' ([ordered]@{ config = (& $fc ([ordered]@{ autoContinue = 'on' })); auto = (& $fc ([ordered]@{ since = '2026-10-19T00:00:00Z'; streak = [ordered]@{ sid1 = [ordered]@{ n = 2; uuid = 'u1' } } })) }) @((& $pp))
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    Use-NvTimeZone ([string]$In.zone.id) {
        if ($kind -eq 'config') { return (Invoke-NvAutostatesConfig $In $Name) }
        if ($kind -eq 'markers') { return (Invoke-NvAutostatesMarkers $In $Name) }
        if ($kind -eq 'pass') { return (Invoke-NvAutostatesPass $In $Name) }
        if ($kind -eq 'held') {
            return [ordered]@{ held = [bool](Test-ChatqAutoHeldElsewhere ([string]$In.sid) (ConvertTo-NvAutostatesLive $In.live)) }
        }
        if ($kind -eq 'time') {
            $when = ConvertTo-NvAutostatesLocal $In.when
            $text = if ($null -eq $when) { Format-ChatqAutoTime $null (ConvertTo-NvAutostatesLocal $In.now) } else { Format-ChatqAutoTime $when (ConvertTo-NvAutostatesLocal $In.now) }
            return [ordered]@{ text = [string]$text }
        }
        # states
        $cuts = @(foreach ($c in @($In.cuts)) { ConvertTo-NvAutostatesCut $c })
        $states = Get-ChatqAutoRowStates -CutOff $cuts -Jobs @($In.jobs) -Live (ConvertTo-NvAutostatesLive $In.live) -Config (ConvertTo-NvAutostatesConfig $In.cfg) -Markers (ConvertTo-NvAutostatesMarkers $In.markers) -Now (ConvertTo-NvAutostatesLocal $In.now) -Eta (ConvertTo-NvAutostatesEta $In.eta)
        return [ordered]@{ states = (ConvertTo-NvAutostatesStates $states) }
    }
}
