# tests/vectors/state.ps1: native/vectors/state.json - data/state.json, the
# run state a watcher hands over: Save-ChatqWatchState and
# Restore-ChatqWatchState (src/watcher.ps1). Rust:
# native/crates/chatq-core/tests/state_vectors.rs.
#
# A save case is a run state $W, its lanes as lists in order. The answer is
# the file Save-ChatqWatchState writes - its fields in their order, which is
# the contract, pid as 'PID', and blocked, outage and authAlerted sorted,
# since PowerShell's hashtables keep no order - and what
# Restore-ChatqWatchState makes of that file at the same moment.
#
# A restore case is the text of a file: what state.rs writes for a state
# (the input carries the state, and the Rust runner checks it writes exactly
# that text), or a text by hand. The answer is what Restore-ChatqWatchState
# makes of it. A restored $W is shown one way in both: its lanes sorted, and
# each time as UTC 'o'. Times with no zone appear only in the full
# yyyy-MM-ddTHH:mm:ss form, which each edition reads its own way.
#
# A w case is a run state as a helper step sends it (`w`, SPEC 3.6) and a list
# of changes the watcher makes to it - $W.blocked[$lane] = $null, a set, the
# -Now wake's clear. The answer is `w` as ConvertTo-ChatqStepW writes it
# after them (the pairs of blocked, outage, lastAllowed and authAlerted, each
# map's pairs and each entry's fields sorted, since a hashtable keeps no
# order), and the file Save-ChatqWatchState writes then. A cleared lane keeps
# its pair, null or false, and its first spelling; the file skips it.
# Rust: WatchState::from_w, set_*, clear_*, to_w, to_json.

function ConvertFrom-NvStateStamp([string]$S) {
    # a stamp as the watcher holds one: local time
    return [datetime]::Parse($S, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function New-NvStateRun($S) {
    # $W as a watcher holds the state a case describes
    $w = New-ChatqWatchState
    $w.startedAt = $S.startedAt
    $w.current = $S.current
    $w.next = $S.next
    $w.handoff = $S.handoff
    $w.listening = $S.listening
    foreach ($b in @($S.blocked)) {
        $e = [pscustomobject]@{ Until = (ConvertFrom-NvStateStamp $b.until); Type = $b.type; Source = $b.source }
        if (Get-NvHas $b 'at') { $e | Add-Member -NotePropertyName At -NotePropertyValue (ConvertFrom-NvStateStamp $b.at) }
        $w.blocked[[string]$b.lane] = $e
    }
    foreach ($o in @($S.outage)) {
        $w.outage[[string]$o.lane] = @{
            Since = (ConvertFrom-NvStateStamp $o.since); NextCheck = (ConvertFrom-NvStateStamp $o.next)
            LastProbe = (ConvertFrom-NvStateStamp $o.lastProbe); Status = $o.status; Attempts = [int]$o.attempts
            Alerted = [bool]$o.alerted; Reminded = [bool]$o.reminded; AutoJob = $o.autoJob
        }
    }
    foreach ($a in @($S.authAlerted)) { $w.authAlerted[[string]$a.lane] = [bool]$a.on }
    return $w
}

function ConvertTo-NvStateSorted($V) {
    # a JSON object as a hashtable, every level down: ConvertTo-NvJson
    # writes a hashtable's keys sorted
    if ($null -ne $V -and $V.GetType().FullName -eq 'System.Management.Automation.PSCustomObject') {
        $h = @{}
        foreach ($p in $V.PSObject.Properties) { $h[$p.Name] = ConvertTo-NvStateSorted $p.Value }
        return $h
    }
    if ($V -is [System.Array]) { return , @(foreach ($x in $V) { ConvertTo-NvStateSorted $x }) }
    return $V
}

function ConvertTo-NvStateFile($F) {
    # the file Save-ChatqWatchState wrote, read back: its fields in their
    # order, pid (this process's) as 'PID', the rest sorted
    $out = [ordered]@{}
    foreach ($p in $F.PSObject.Properties) {
        $v = $p.Value
        if ($p.Name -ceq 'pid') {
            if ([string]$v -ne [string]$PID) { throw "state.json's pid is $v, not $PID" }
            $v = 'PID'
        }
        elseif ($p.Name -ceq 'blocked' -or $p.Name -ceq 'outage') { $v = ConvertTo-NvStateSorted $v }
        elseif ($p.Name -ceq 'authAlerted' -and $v -is [System.Array]) {
            # sorted, and a list still when it holds one lane
            $a = [string[]]$v
            [Array]::Sort($a, [StringComparer]::Ordinal)
            $v = $a
        }
        $out[$p.Name] = $v
    }
    return $out
}

function Get-NvStateView($Ok, $W) {
    # what a restore left in $W: the lanes sorted, times as UTC 'o'
    $blocked = @{}
    foreach ($k in @($W.blocked.Keys)) {
        $b = $W.blocked[$k]
        $e = [ordered]@{ until = $b.Until.ToUniversalTime().ToString('o'); type = $b.Type; source = $b.Source }
        $at = $b.PSObject.Properties['At']
        if ($at -and $null -ne $at.Value) { $e['at'] = $at.Value.ToUniversalTime().ToString('o') }
        $blocked[$k] = $e
    }
    $outage = @{}
    foreach ($k in @($W.outage.Keys)) {
        $o = $W.outage[$k]
        $outage[$k] = [ordered]@{
            since = $o.Since.ToUniversalTime().ToString('o'); next = $o.NextCheck.ToUniversalTime().ToString('o')
            lastProbe = $o.LastProbe.ToUniversalTime().ToString('o'); status = $o.Status; attempts = $o.Attempts
            alerted = $o.Alerted; reminded = $o.Reminded; autoJob = $o.AutoJob
        }
    }
    $auth = [string[]]@(foreach ($k in @($W.authAlerted.Keys)) { if ($W.authAlerted[$k]) { $k } })
    [Array]::Sort($auth, [StringComparer]::Ordinal)
    return [ordered]@{ restored = [bool]$Ok; blocked = $blocked; outage = $outage; authAlerted = $auth }
}

# --- the text state.rs writes: serde_json's to_string_pretty -----------------
function Format-NvStateString([string]$S) {
    $b = New-Object System.Text.StringBuilder ($S.Length + 2)
    [void]$b.Append('"')
    foreach ($ch in $S.ToCharArray()) {
        $c = [int]$ch
        if ($c -eq 0x22) { [void]$b.Append('\"') }
        elseif ($c -eq 0x5C) { [void]$b.Append('\\') }
        elseif ($c -eq 0x08) { [void]$b.Append('\b') }
        elseif ($c -eq 0x0C) { [void]$b.Append('\f') }
        elseif ($c -eq 0x0A) { [void]$b.Append('\n') }
        elseif ($c -eq 0x0D) { [void]$b.Append('\r') }
        elseif ($c -eq 0x09) { [void]$b.Append('\t') }
        elseif ($c -lt 0x20) { [void]$b.Append('\u').Append($c.ToString('x4')) }
        else { [void]$b.Append($ch) }
    }
    [void]$b.Append('"')
    return $b.ToString()
}

function Format-NvStatePretty($V, [string]$Pad) {
    if ($null -eq $V) { return 'null' }
    if ($V -is [bool]) { if ($V) { return 'true' } else { return 'false' } }
    if ($V -is [string]) { return (Format-NvStateString $V) }
    if ($V -is [int] -or $V -is [long]) { return $V.ToString($script:NvInv) }
    $inner = $Pad + '  '
    if ($V -is [System.Collections.IDictionary]) {
        if ($V.Count -eq 0) { return '{}' }
        $parts = foreach ($k in @($V.Keys)) { $inner + (Format-NvStateString $k) + ': ' + (Format-NvStatePretty $V[$k] $inner) }
        return "{`n" + (@($parts) -join ",`n") + "`n" + $Pad + '}'
    }
    $items = @($V)
    if ($items.Count -eq 0) { return '[]' }
    $parts = foreach ($x in $items) { $inner + (Format-NvStatePretty $x $inner) }
    return "[`n" + (@($parts) -join ",`n") + "`n" + $Pad + ']'
}

function Format-NvStateFile($S, [string]$Version, [string]$Heartbeat) {
    # WatchState::to_json(4242, $Version, $Heartbeat) for the state $S
    # describes, as chatqd writes it
    $blocked = [ordered]@{}
    foreach ($b in @($S.blocked)) {
        $e = [ordered]@{ until = $b.until; type = $b.type; source = $b.source }
        if ($b.Contains('at')) { $e['at'] = $b.at }
        $blocked[$b.lane] = $e
    }
    $outage = [ordered]@{}
    foreach ($o in @($S.outage)) {
        $outage[$o.lane] = [ordered]@{
            since = $o.since; next = $o.next; lastProbe = $o.lastProbe; status = $o.status; attempts = $o.attempts
            alerted = $o.alerted; reminded = $o.reminded; autoJob = $o.autoJob
        }
    }
    $auth = @(foreach ($a in @($S.authAlerted)) { if ($a.on) { $a.lane } })
    # the set of runs: what the state gives, else its current job alone, as Save-ChatqWatchState has it;
    # `current` is the state's when the set has it, else the set's last, else null
    $runs = @(if ($S.Contains('runs')) { $S.runs } elseif ($S.current) { [string]$S.current })
    $cur = if ($S.current -and ($runs -contains [string]$S.current)) { $S.current } elseif ($runs.Count) { $runs[$runs.Count - 1] } else { $null }
    $slots = if ($S.Contains('slots')) { [int]$S.slots } else { 1 }
    $f = [ordered]@{
        pid = 4242; version = $Version; startedAt = $S.startedAt; heartbeat = $Heartbeat; current = $cur; runs = $runs; slots = $slots; next = $S.next
        blocked = $blocked; outage = $outage; authAlerted = $auth; handoff = $S.handoff; listening = $S.listening
    }
    return (Format-NvStatePretty $f '')
}

# --- w cases: the pairs of a step's `w` ----------------------------------------
function New-NvStatePair([string]$K, $V) { return [ordered]@{ k = $K; v = $V } }

function New-NvStateWBlocked([string]$Until, $Type, $Source, [string]$At) {
    # a blocked entry as Restore-ChatqWatchState builds it, `w`'s way
    $e = [ordered]@{ _type = 'psobject'; Until = $Until; Type = $Type; Source = $Source }
    if ($At) { $e['At'] = $At }
    return $e
}

function New-NvStateWOutage([string]$Since, [string]$Next, [string]$LastProbe, $Status, [int]$Attempts, [bool]$Alerted, [bool]$Reminded, $AutoJob) {
    return [ordered]@{
        _type = 'hashtable'; Since = $Since; Attempts = $Attempts; Status = $Status; Alerted = $Alerted; Reminded = $Reminded
        LastProbe = $LastProbe; NextCheck = $Next; AutoJob = $AutoJob
    }
}

function New-NvStateW($Blocked = @(), $Outage = @(), $Auth = @(), $LastAllowed = @()) {
    # `w` but its caches, which every case leaves empty
    return [ordered]@{
        blocked = @($Blocked); outage = @($Outage); lastAllowed = @($LastAllowed); probeFails = @(); scannedAt = @(); authAlerted = @($Auth)
        current = $null; next = $null; startedAt = '2026-10-15T00:00:00.0000000Z'; handoff = $true; listening = $false
    }
}

function New-NvStateOp([string]$Op, [string]$Lane, [string]$Until, [string]$Since) {
    # a change to $W: block or outage sets the lane, auth sets its flag, a
    # clear-* writes $null (false for auth), wake is the -Now clear
    $o = [ordered]@{ op = $Op }
    if ($Op -ne 'wake') { $o['lane'] = $Lane }
    if ($Op -eq 'block') { $o['until'] = $Until; $o['type'] = 'session'; $o['source'] = 'probe' }
    if ($Op -eq 'outage') {
        $o['since'] = $Since; $o['next'] = $Until; $o['lastProbe'] = $Since; $o['status'] = 'major_outage'; $o['attempts'] = 1
        $o['alerted'] = $false; $o['reminded'] = $false; $o['autoJob'] = $null
    }
    return $o
}

function New-NvStateWCase([string]$Name, $W, $Ops, [string]$Zone = 'Korea Standard Time', [int]$Offset = 540,
    [string]$Now = '2026-10-15T01:00:00Z') {
    $in = [ordered]@{ kind = 'w'; zone = $Zone; utcOffsetMinutes = $Offset; now = $Now; version = '9.8.7'; w = $W; ops = @($Ops) }
    return [ordered]@{ name = $Name; input = $in }
}

function Get-NvStateWView($Enc) {
    # the pairs of `w`'s maps, by key, each entry's fields in the writer's order
    $out = [ordered]@{}
    foreach ($m in 'blocked', 'outage', 'lastAllowed', 'authAlerted') {
        $by = @{}
        foreach ($p in @($Enc[$m])) { $by[[string]$p.k] = $p.v }
        $names = [string[]]@($by.Keys)
        [Array]::Sort($names, [StringComparer]::Ordinal)
        $out[$m] = @(foreach ($n in $names) {
                $v = $by[$n]
                if ($v -is [System.Collections.IDictionary]) { $h = @{}; foreach ($f in @($v.Keys)) { $h[[string]$f] = $v[$f] }; $v = $h }
                [ordered]@{ k = $n; v = $v }
            })
    }
    return $out
}

function Invoke-NvStateW($In) {
    # $In.w decoded as the watcher takes a step's, the changes made, then
    # `w` encoded and the state saved
    $wj = [ordered]@{}
    foreach ($p in $In.w.PSObject.Properties) { $wj[$p.Name] = $p.Value }
    $caches = [ordered]@{}
    foreach ($n in $script:ChatqStepCaches.Keys) { $caches[$n] = if ($script:ChatqStepCaches[$n] -eq 'date') { $null } else { , @() } }
    $wj['caches'] = [pscustomobject]$caches
    $d = ConvertFrom-ChatqStepW ([pscustomobject]$wj)
    $W = $d.W
    foreach ($op in @($In.ops)) {
        $lane = [string]$op.lane
        switch ([string]$op.op) {
            'block' { $W.blocked[$lane] = [pscustomobject]@{ Until = (ConvertFrom-NvStateStamp $op.until); Type = $op.type; Source = $op.source } }
            'outage' {
                $W.outage[$lane] = @{
                    Since = (ConvertFrom-NvStateStamp $op.since); NextCheck = (ConvertFrom-NvStateStamp $op.next)
                    LastProbe = (ConvertFrom-NvStateStamp $op.lastProbe); Status = $op.status; Attempts = [int]$op.attempts
                    Alerted = [bool]$op.alerted; Reminded = [bool]$op.reminded; AutoJob = $op.autoJob
                }
            }
            'auth' { $W.authAlerted[$lane] = $true }
            'clear-blocked' { $W.blocked[$lane] = $null }
            'clear-outage' { $W.outage[$lane] = $null }
            'clear-auth' { $W.authAlerted[$lane] = $false }
            'wake' { $W.blocked = @{}; $W.lastAllowed = @{}; $W.outage = @{} }
            default { throw "no op '$($op.op)'" }
        }
    }
    # the encode reads the shared caches from the script's variables
    $was = @{}
    foreach ($n in $script:ChatqStepCaches.Keys) { $was[$n] = (Get-Variable -Name $n -Scope Script).Value }
    try {
        foreach ($n in $script:ChatqStepCaches.Keys) { Set-Variable -Name $n -Scope Script -Value $d.Caches[$n] }
        $enc = ConvertTo-ChatqStepW $W
    }
    finally { foreach ($n in $script:ChatqStepCaches.Keys) { Set-Variable -Name $n -Scope Script -Value $was[$n] } }
    $null = Save-ChatqWatchState $W
    $file = Read-NvJson ([IO.File]::ReadAllText($script:ChatqStatePath, $script:NvUtf8))
    return [ordered]@{ w = (Get-NvStateWView $enc); file = (ConvertTo-NvStateFile $file) }
}

# --- cases ---------------------------------------------------------------------
function New-NvStateBlocked([string]$Lane, [string]$Until, $Type, $Source, [string]$At) {
    $b = [ordered]@{ lane = $Lane; until = $Until; type = $Type; source = $Source }
    if ($At) { $b['at'] = $At }
    return $b
}

function New-NvStateOutage([string]$Lane, [string]$Since, [string]$Next, [string]$LastProbe, $Status, [int]$Attempts,
    [bool]$Alerted, [bool]$Reminded, $AutoJob) {
    return [ordered]@{
        lane = $Lane; since = $Since; next = $Next; lastProbe = $LastProbe; status = $Status; attempts = $Attempts
        alerted = $Alerted; reminded = $Reminded; autoJob = $AutoJob
    }
}

function New-NvStateAuth([string]$Lane, [bool]$On) { return [ordered]@{ lane = $Lane; on = $On } }

function New-NvState {
    # -Runs and -Slots: the set and N a chatqd that holds several runs writes; left out, PowerShell's own
    # (the current job alone, one slot), which the save cases and the restore cases of old have
    param($Blocked = @(), $Outage = @(), $Auth = @(), [bool]$Handoff = $true, [bool]$Listening = $false,
        $Current = $null, $Next = $null, [string]$StartedAt = '2026-10-15T00:00:00.0000000Z', $Runs = $null, $Slots = $null)
    $s = [ordered]@{
        startedAt = $StartedAt; current = $Current; next = $Next; handoff = $Handoff; listening = $Listening
        blocked = @($Blocked); outage = @($Outage); authAlerted = @($Auth)
    }
    if ($null -ne $Runs) { $s['runs'] = @($Runs) }
    if ($null -ne $Slots) { $s['slots'] = [int]$Slots }
    return $s
}

function New-NvStateSave([string]$Name, $State, [string]$Zone = 'Korea Standard Time', [int]$Offset = 540,
    [string]$Now = '2026-10-15T01:00:00Z') {
    $in = [ordered]@{ kind = 'save'; zone = $Zone; utcOffsetMinutes = $Offset; now = $Now; version = '9.8.7'; state = $State }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvStateRestore([string]$Name, $Text, [string]$Zone = 'Korea Standard Time', [int]$Offset = 540,
    [string]$Now = '2026-10-15T01:00:00Z') {
    # $Text: a file's text, or $null for no file
    $in = [ordered]@{ kind = 'restore'; zone = $Zone; utcOffsetMinutes = $Offset; now = $Now; text = $Text }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvStateRestoreOf([string]$Name, $State, [string]$Zone = 'Korea Standard Time', [int]$Offset = 540) {
    # the file state.rs writes for $State, a minute before the restore
    $hb = '2026-10-15T00:59:00.0000000Z'
    $in = [ordered]@{
        kind = 'restore'; zone = $Zone; utcOffsetMinutes = $Offset; now = '2026-10-15T01:00:00Z'; version = '9.8.7'
        heartbeat = $hb; state = $State; text = (Format-NvStateFile $State '9.8.7' $hb)
    }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvStateText([string]$Name, $File, [string]$Zone = 'Korea Standard Time', [int]$Offset = 540,
    [string]$Now = '2026-10-15T01:00:00Z') {
    # a file by hand, from a dictionary
    return (New-NvStateRestore $Name (ConvertTo-NvJson $File -Compress) $Zone $Offset $Now)
}

function New-NvStateUntil($Until) {
    return [ordered]@{ until = $Until; type = 'session'; source = 'probe' }
}

Register-NvVector -Name 'state' -About 'data/state.json across a handoff: Save-ChatqWatchState (src/watcher.ps1) writes pid, version, startedAt, heartbeat, current, runs, slots, next, blocked, outage, authAlerted, handoff, listening in that order, and Restore-ChatqWatchState reads it back only after a handoff: a limit already over, or an outage with no since, is dropped. Save cases: the file (pid as PID; blocked, outage and authAlerted sorted) and its restore; restore cases: the text state.rs writes (for a set of runs and N too: current is the one the state names when a run has it, else the last run, else null), or one by hand, and what the restore makes of it. w cases: the w of a helper step with null and false pairs, through changes the watcher makes (a set, a clear, the -Now wake): the pairs ConvertTo-ChatqStepW writes after them, and the file. Rust: state::WatchState::to_json, restore_in, from_w, to_w, the set_* and clear_* methods' -Cases {
    $blocked = @(
        (New-NvStateBlocked 'claude' '2026-10-15T03:00:00.0000000Z' 'session' 'probe' '2026-10-15T00:30:00.0000000Z'),
        (New-NvStateBlocked 'codex|acct\.codex-b' '2026-10-15T05:30:00.1234567Z' 'weekly' 'transcript'))
    $outage = @(
        (New-NvStateOutage 'claude' '2026-10-15T00:40:00.0000000Z' '2026-10-15T01:10:00.0000000Z' '2026-10-15T00:55:00.0000000Z' 'major_outage' 3 $true $false $null),
        (New-NvStateOutage 'codex' '2026-10-15T00:50:00.0000000Z' '2026-10-15T01:05:00.0000000Z' '2026-10-15T00:50:00.0000000Z' $null 1 $false $true 'j7'))
    $auth = @((New-NvStateAuth 'claude' $true), (New-NvStateAuth 'codex' $false), (New-NvStateAuth 'codex|acct\.codex-b' $true))
    $full = New-NvState -Blocked $blocked -Outage $outage -Auth $auth -Current 'j1' -Next '2026-10-15T01:20:00.0000000Z'

    # text that has to be escaped, or not, in both writers
    $q = [string][char]0x22
    $lane1 = 'claude|home\' + [char]0x00E9 + 'l' + [char]0x00E8 + 've\.claude'
    $lane2 = 'codex|' + $q + 'quoted' + $q + ' ' + [char]0x4E2D + [char]0x6587
    $lane3 = "tab`tlane"
    $odd1 = 'x' + [char]0x0001 + [char]0x0008 + [char]0x000C + [char]0x001F + [char]0x007F + "`t`r`n" + 'y'
    $odd2 = 'emoji ' + [char]::ConvertFromUtf32(0x1F600) + ' ' + [char]0x2028 + [char]0x00A0 + '/<>&' + "'"
    $esc = New-NvState -Blocked @(
        (New-NvStateBlocked $lane1 '2026-10-15T03:00:00.0000000Z' $odd1 $odd2),
        (New-NvStateBlocked $lane3 '2026-10-15T04:00:00.0000000Z' $q '\')) -Outage @(
        (New-NvStateOutage $lane2 '2026-10-15T00:40:00.0000000Z' '2026-10-15T01:10:00.0000000Z' '2026-10-15T00:55:00.0000000Z' $odd2 2 $true $true $odd1)) -Auth @(
        (New-NvStateAuth $lane2 $true), (New-NvStateAuth $lane1 $true)) -Current $odd2 -Next $odd1 -StartedAt $odd1

    New-NvStateSave 'save-full' $full
    New-NvStateSave 'save-empty' (New-NvState -Handoff $false)
    New-NvStateSave 'save-handoff-empty' (New-NvState)
    New-NvStateSave 'save-listening' (New-NvState -Listening $true -Auth @((New-NvStateAuth 'claude' $false)))
    New-NvStateSave 'save-one-alerted' (New-NvState -Auth @((New-NvStateAuth 'codex' $true), (New-NvStateAuth 'claude' $false)))
    # until against now (01:00Z): gone, now itself (gone too), a tick after
    New-NvStateSave 'save-past-until' (New-NvState -Blocked @(
            (New-NvStateBlocked 'a' '2026-10-15T00:59:59.9999999Z' 'session' 'probe'),
            (New-NvStateBlocked 'b' '2026-10-15T01:00:00.0000000Z' 'session' 'probe'),
            (New-NvStateBlocked 'c' '2026-10-15T01:00:00.0000001Z' 'session' 'probe')))
    # offset 0 by a zone that is not 'UTC': for that id .NET hands back
    # TimeZoneInfo.Utc itself, which as the local zone makes pwsh 7's
    # ToUniversalTime keep Kind Local (so 'o' writes +00:00), as no real
    # machine's local zone does
    New-NvStateSave 'save-zero-offset' $full -Zone 'Greenwich Standard Time' -Offset 0
    New-NvStateSave 'save-negative-zone' $full -Zone 'SA Pacific Standard Time' -Offset -300
    New-NvStateSave 'save-escapes' $esc

    New-NvStateRestoreOf 'rust-full' $full
    New-NvStateRestoreOf 'rust-handoff-false' (New-NvState -Handoff $false -Blocked $blocked)
    New-NvStateRestoreOf 'rust-empty' (New-NvState)
    New-NvStateRestoreOf 'rust-escapes' $esc
    New-NvStateRestoreOf 'rust-negative-zone' $full -Zone 'SA Pacific Standard Time' -Offset -300
    # the set of runs: current is the state's when a run has it, else the last run, else null
    New-NvStateRestoreOf 'rust-runs-current-in-set' (New-NvState -Current 'j2' -Runs @('j1', 'j2', 'j3') -Slots 4 -Next '2026-10-15T01:20:00.0000000Z')
    New-NvStateRestoreOf 'rust-runs-current-not-in-set' (New-NvState -Current 'gone' -Runs @('j1', 'j2') -Slots 2)
    New-NvStateRestoreOf 'rust-runs-no-current' (New-NvState -Runs @('j1') -Slots 8)
    New-NvStateRestoreOf 'rust-runs-current-in-set-in-another-case' (New-NvState -Current 'J2' -Runs @('j1', 'j2') -Slots 3)
    New-NvStateRestoreOf 'rust-runs-empty-clears-current' (New-NvState -Current 'j1' -Runs @() -Slots 4)
    New-NvStateRestoreOf 'rust-runs-escapes' (New-NvState -Current $odd2 -Runs @($odd1, $odd2) -Slots 5)

    # handoff as if ($s.handoff) sees it
    New-NvStateText 'handoff-text-false' ([ordered]@{ handoff = 'false'; authAlerted = @('claude') })
    New-NvStateText 'handoff-zero' ([ordered]@{ handoff = 0; authAlerted = @('claude') })
    New-NvStateText 'handoff-empty-list' ([ordered]@{ handoff = @(); authAlerted = @('claude') })
    New-NvStateText 'handoff-list-one' ([ordered]@{ handoff = @(1); authAlerted = @('claude') })
    New-NvStateText 'handoff-list-zero' ([ordered]@{ handoff = @(0); authAlerted = @('claude') })
    New-NvStateText 'handoff-object' ([ordered]@{ handoff = [ordered]@{}; authAlerted = @('claude') })
    New-NvStateText 'handoff-missing' ([ordered]@{ authAlerted = @('claude') })
    New-NvStateText 'not-objects' ([ordered]@{ handoff = $true; blocked = 'x'; outage = 5 })

    # until, against now (01:00Z)
    New-NvStateText 'until-shapes' ([ordered]@{ handoff = $true; blocked = [ordered]@{
                a = (New-NvStateUntil '2026-10-15T03:00:00Z'); b = (New-NvStateUntil '2026-10-15T12:00:00+09:00')
                c = (New-NvStateUntil ''); d = [ordered]@{ type = 'session'; source = 'probe' }
                e = (New-NvStateUntil 5); f = (New-NvStateUntil $true); g = (New-NvStateUntil '2026-10-15T00:59:59Z')
                h = (New-NvStateUntil '2026-10-15T01:00:00Z'); i = (New-NvStateUntil 'not a date'); j = $null; k = 'x'
                l = (New-NvStateUntil '2026-10-15T01:00:00.0000001Z'); m = (New-NvStateUntil '2026-10-15T03:00:00.5Z')
                n = [ordered]@{ UNTIL = '2026-10-15T03:00:00Z'; type = 'session'; source = 'probe' }
                o = (New-NvStateUntil ([ordered]@{})); p = (New-NvStateUntil '2026-10-15T03:00:00.1234567-02:30')
            }
        })
    $at = [ordered]@{}
    $ats = [ordered]@{ b = $null; c = ''; d = 'not a date'; e = '2026-10-15T00:30:00Z'; f = '2026-10-15T09:30:00+09:00'; g = 5; i = '2026-10-16T00:00:00Z' }
    $at['a'] = New-NvStateUntil '2026-10-15T03:00:00Z'
    foreach ($k in $ats.Keys) { $e = New-NvStateUntil '2026-10-15T03:00:00Z'; $e['at'] = $ats[$k]; $at[$k] = $e }
    $at['h'] = [ordered]@{ until = '2026-10-15T03:00:00Z'; type = 'session'; source = 'probe'; At = '2026-10-15T00:20:00Z' }
    $at['j'] = [ordered]@{ until = '2026-10-15T00:30:00Z'; type = 'session'; source = 'probe'; at = '2026-10-15T00:20:00Z' }
    New-NvStateText 'at-shapes' ([ordered]@{ handoff = $true; blocked = $at })
    New-NvStateText 'type-shapes' ([ordered]@{ handoff = $true; blocked = [ordered]@{
                a = [ordered]@{ until = '2026-10-15T03:00:00Z' }
                b = [ordered]@{ until = '2026-10-15T03:00:00Z'; type = $null; source = $null }
                c = [ordered]@{ until = '2026-10-15T03:00:00Z'; type = 5; source = $true }
                d = [ordered]@{ until = '2026-10-15T03:00:00Z'; type = @('a', 'b'); source = [ordered]@{ x = 1 } }
                e = [ordered]@{ until = '2026-10-15T03:00:00Z'; type = ''; source = @() }
                f = [ordered]@{ until = '2026-10-15T03:00:00Z'; Type = 'session'; SOURCE = 'probe' }
            }
        })

    # an outage: since or nothing; next now and lastProbe since when unread
    $since = '2026-10-15T00:40:00Z'
    New-NvStateText 'outage-shapes' ([ordered]@{ handoff = $true; outage = [ordered]@{
                a = [ordered]@{ next = '2026-10-15T01:10:00Z' }; b = [ordered]@{ since = '' }; c = [ordered]@{ since = 'not a date' }
                d = [ordered]@{ since = $since }
                e = [ordered]@{
                    since = $since; next = '2026-10-15T10:10:00+09:00'; lastProbe = '2026-10-15T00:55:00Z'; status = 'major_outage'
                    attempts = 2; alerted = $true; reminded = $true; autoJob = 'j1'
                }
                f = [ordered]@{ since = $since; next = 'x'; lastProbe = '' }
                g = [ordered]@{ since = 5 }; h = $null; i = 'x'
                j = [ordered]@{ SINCE = $since; Next = '2026-10-15T01:30:00Z'; LASTPROBE = '2026-10-15T00:45:00Z' }
            }
        })
    # n to q no number, read as 0 since 1.3.8, where the [int] threw
    $attempts = [ordered]@{ a = '-'; b = $null; c = '3'; d = 2.5; e = 3.5; f = $true; g = '0x10'; h = -2; i = ' 7 '; j = ''; k = $false; l = '2.5'; m = '+5'; n = 'abc'; o = 99999999999; p = '99999999999'; q = [ordered]@{ x = 1 } }
    $outage = [ordered]@{}
    foreach ($k in $attempts.Keys) {
        $o = [ordered]@{ since = $since }
        if ($attempts[$k] -isnot [string] -or $attempts[$k] -cne '-') { $o['attempts'] = $attempts[$k] }
        $outage[$k] = $o
    }
    New-NvStateText 'attempts-shapes' ([ordered]@{ handoff = $true; outage = $outage })
    New-NvStateText 'flag-shapes' ([ordered]@{ handoff = $true; outage = [ordered]@{
                a = [ordered]@{ since = $since; alerted = 'false'; reminded = '0' }
                b = [ordered]@{ since = $since; alerted = 0; reminded = @() }
                c = [ordered]@{ since = $since; alerted = $null; reminded = 1 }
                d = [ordered]@{ since = $since; alerted = [ordered]@{}; reminded = '' }
                e = [ordered]@{ since = $since; alerted = @(0); reminded = @(1) }
            }
        })
    $jobs = [ordered]@{ a = '-'; b = $null; c = 'j1'; d = 5; e = $true; f = $false; g = @('a', 'b'); h = @(); i = ''; j = @('a', $null, 'b'); k = @($null) }
    $outage = [ordered]@{}
    foreach ($k in $jobs.Keys) {
        $o = [ordered]@{ since = $since }
        if ($jobs[$k] -isnot [string] -or $jobs[$k] -cne '-') { $o['autoJob'] = $jobs[$k] }
        $outage[$k] = $o
    }
    New-NvStateText 'autojob-shapes' ([ordered]@{ handoff = $true; outage = $outage })

    # authAlerted as foreach (@($s.authAlerted)) and [string] see it
    New-NvStateText 'auth-string' ([ordered]@{ handoff = $true; authAlerted = 'claude' })
    New-NvStateText 'auth-case-twice' ([ordered]@{ handoff = $true; authAlerted = @('claude', 'Claude') })
    New-NvStateText 'auth-falsy' ([ordered]@{ handoff = $true; authAlerted = @(0, '', $null, $false, 'codex') })
    New-NvStateText 'auth-number' ([ordered]@{ handoff = $true; authAlerted = @(5) })
    New-NvStateText 'auth-nested' ([ordered]@{ handoff = $true; authAlerted = @(, @('a', 'b')) })
    New-NvStateText 'auth-true' ([ordered]@{ handoff = $true; authAlerted = @($true) })

    # files that are no state
    New-NvStateRestore 'top-level-string' '"handoff"'
    New-NvStateRestore 'empty-file' ''
    New-NvStateRestore 'blank-file' "  `r`n"
    New-NvStateRestore 'broken-json' '{"handoff":true,'
    New-NvStateRestore 'no-file' $null
    New-NvStateRestore 'bom-file' ([string][char]0xFEFF + '{"handoff":true,"authAlerted":["claude"]}')

    # a time with no zone: UTC to 5.1, this zone's wall clock to pwsh 7
    New-NvStateText 'zoneless' ([ordered]@{ handoff = $true
            blocked = [ordered]@{ a = [ordered]@{ until = '2026-10-15T10:00:00'; type = 'session'; source = 'probe'; at = '2026-10-15T09:00:00' } }
            outage = [ordered]@{ b = [ordered]@{ since = '2026-10-15T09:00:00'; next = '2026-10-15T09:30:00'; lastProbe = '2026-10-15T09:10:00' } }
        }) -Now '2026-10-15T00:30:00Z'
    New-NvStateText 'offsets-negative-zone' ([ordered]@{ handoff = $true
            blocked = [ordered]@{ a = (New-NvStateUntil '2026-10-14T22:00:00-05:00') }
            outage = [ordered]@{ b = [ordered]@{ since = '2026-10-15T09:40:00+09:00' } }
        }) -Zone 'SA Pacific Standard Time' -Offset -300

    # a step's `w` with a lane cleared (a null pair, a false flag): PowerShell never removes the pair, so it
    # keeps its first spelling through every later write, and state.json has no line for it
    $wBlocked = New-NvStateWBlocked '2026-10-15T03:00:00.0000000Z' 'session' 'probe' '2026-10-15T00:30:00.0000000Z'
    $wBlocked2 = New-NvStateWBlocked '2026-10-15T05:30:00.1234567Z' 'weekly' 'transcript' $null
    $wOutage = New-NvStateWOutage '2026-10-15T00:40:00.0000000Z' '2026-10-15T01:10:00.0000000Z' '2026-10-15T00:55:00.0000000Z' 'major_outage' 3 $true $false $null
    $wOutage2 = New-NvStateWOutage '2026-10-15T00:50:00.0000000Z' '2026-10-15T01:05:00.0000000Z' '2026-10-15T00:50:00.0000000Z' $null 1 $false $true 'j7'
    $wNulls = New-NvStateW -Blocked @((New-NvStatePair 'Claude' $null), (New-NvStatePair 'codex' $wBlocked)) -Outage @(
        (New-NvStatePair 'Claude' $null), (New-NvStatePair 'codex' $wOutage)) -Auth @(
        (New-NvStatePair 'Claude' $false), (New-NvStatePair 'codex' $true)) -LastAllowed @(
        (New-NvStatePair 'Claude' $null), (New-NvStatePair 'codex' '2026-10-15T00:50:00.0000000Z'))
    $wLive = New-NvStateW -Blocked @((New-NvStatePair 'Claude' $wBlocked), (New-NvStatePair 'codex|acct\.codex-b' $wBlocked2)) -Outage @(
        (New-NvStatePair 'Claude' $wOutage), (New-NvStatePair 'codex' $wOutage2)) -Auth @(
        (New-NvStatePair 'Claude' $true), (New-NvStatePair 'codex' $false)) -LastAllowed @((New-NvStatePair 'Claude' '2026-10-15T00:50:00.0000000Z'))
    $until = '2026-10-15T04:00:00.0000000Z'
    $since = '2026-10-15T00:45:00.0000000Z'
    New-NvStateWCase 'w-null-pairs-untouched' $wNulls @()
    New-NvStateWCase 'w-null-pairs-kept-through-a-change-to-another-lane' $wNulls @(
        (New-NvStateOp 'block' 'gemini' $until), (New-NvStateOp 'outage' 'gemini' $until $since), (New-NvStateOp 'auth' 'gemini'))
    New-NvStateWCase 'w-clear-leaves-the-pair-in-its-spelling' $wLive @(
        (New-NvStateOp 'clear-blocked' 'claude'), (New-NvStateOp 'clear-outage' 'CLAUDE'), (New-NvStateOp 'clear-auth' 'claude'))
    New-NvStateWCase 'w-clear-of-the-other-lanes' $wLive @(
        (New-NvStateOp 'clear-blocked' 'codex|ACCT\.codex-b'), (New-NvStateOp 'clear-outage' 'codex'), (New-NvStateOp 'clear-auth' 'codex'))
    New-NvStateWCase 'w-clear-on-a-lane-with-no-pair-makes-one' (New-NvStateW) @(
        (New-NvStateOp 'clear-blocked' 'claude'), (New-NvStateOp 'clear-auth' 'claude'), (New-NvStateOp 'clear-outage' 'codex'))
    New-NvStateWCase 'w-clear-twice-in-two-cases' $wNulls @(
        (New-NvStateOp 'clear-blocked' 'claude'), (New-NvStateOp 'clear-blocked' 'CLAUDE'), (New-NvStateOp 'clear-auth' 'claude'))
    New-NvStateWCase 'w-set-after-clear-keeps-the-first-spelling' $wNulls @(
        (New-NvStateOp 'block' 'claude' $until), (New-NvStateOp 'outage' 'CLAUDE' $until $since), (New-NvStateOp 'auth' 'claude'))
    New-NvStateWCase 'w-set-clear-set-clear-keeps-the-first-spelling' (New-NvStateW) @(
        (New-NvStateOp 'block' 'Claude' $until), (New-NvStateOp 'clear-blocked' 'claude'), (New-NvStateOp 'block' 'CLAUDE' $until),
        (New-NvStateOp 'clear-blocked' 'claude'), (New-NvStateOp 'auth' 'Claude'), (New-NvStateOp 'clear-auth' 'claude'),
        (New-NvStateOp 'auth' 'CLAUDE'), (New-NvStateOp 'clear-auth' 'claude'))
    New-NvStateWCase 'w-wake-empties-blocked-outage-and-lastallowed' $wNulls @((New-NvStateOp 'wake'))
    New-NvStateWCase 'w-wake-after-a-clear' $wLive @((New-NvStateOp 'clear-blocked' 'claude'), (New-NvStateOp 'clear-auth' 'claude'), (New-NvStateOp 'wake'))
    New-NvStateWCase 'w-negative-zone' $wNulls @((New-NvStateOp 'block' 'gemini' $until), (New-NvStateOp 'clear-blocked' 'codex')) -Zone 'SA Pacific Standard Time' -Offset -300
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    $wasVersion = $script:ChatVersion
    try {
        if ([string]$In.kind -eq 'w') {
            $script:ChatVersion = [string]$In.version
            return (Use-NvCulture 'en-US' {
                    Use-NvTimeZone ([string]$In.zone) {
                        Use-NvClock ([string]$In.now) { Invoke-NvStateW $In }
                    }
                })
        }
        if ([string]$In.kind -eq 'save') {
            $script:ChatVersion = [string]$In.version
            return (Use-NvCulture 'en-US' {
                    Use-NvTimeZone ([string]$In.zone) {
                        Use-NvClock ([string]$In.now) {
                            $null = Save-ChatqWatchState (New-NvStateRun $In.state)
                            $file = Read-NvJson ([IO.File]::ReadAllText($script:ChatqStatePath, $script:NvUtf8))
                            $back = New-ChatqWatchState
                            $ok = Restore-ChatqWatchState $back
                            [ordered]@{ file = (ConvertTo-NvStateFile $file); restored = (Get-NvStateView $ok $back) }
                        }
                    }
                })
        }
        if ($null -ne $In.text) { [IO.File]::WriteAllText($script:ChatqStatePath, [string]$In.text, $script:NvUtf8) }
        return (Use-NvCulture 'en-US' {
                Use-NvTimeZone ([string]$In.zone) {
                    Use-NvClock ([string]$In.now) {
                        $back = New-ChatqWatchState
                        $ok = Restore-ChatqWatchState $back
                        Get-NvStateView $ok $back
                    }
                }
            })
    }
    finally { $script:ChatVersion = $wasVersion }
}
