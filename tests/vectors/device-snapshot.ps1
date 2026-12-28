# tests/vectors/device-snapshot.ps1: native/vectors/device-snapshot.json, the
# desk device's `snap` (docs/desk-device-spec.md 8.1): data/overlay.json in,
# the device's snapshot out; and the link's reading side (op `reads`): which
# reads of the file send a `snap`.
#
# There is no PowerShell function for the device's snapshot: the PC's side is
# Rust (native/overlay/src/device/snap.rs, which runs these cases) and the
# device's is C. So the Expect block here is an independent reading of the
# spec's field map (8.1), written without looking at the Rust: a mistake in
# one is a mismatch with the other. The only thing it takes from the host is
# which `auto` states give a row the continue or the don't action (the chip's
# table, src/overlay-data.ps1's Get-ChatOverlayChipActions, which the Rust
# keeps in model::chip_actions).
#
# Cases are {op, ...}:
#   build {file, [stale], [mood]}  -> the `snap` (stale defaults to false and
#                                     mood to "idle", the link's M1 constant)
#   reads {reads:[{ms, file | text | missing, [bom]}]}
#                                  -> {snaps:[snap | null, ...]}: one answer per
#                                     read of overlay.json, at `ms` after the
#                                     link's start; a read that sends nothing is
#                                     null. `text` is the file's bytes as text
#                                     (not JSON, a wrong schema), `missing` is
#                                     no file, `bom` puts a UTF-8 BOM before
#                                     `file`.
#
# Texts with a non-ASCII or control character are built from code points: this
# file is ASCII.

function Get-NvDeviceSnapProp($Obj, [string]$Name) {
    if ($null -eq $Obj) { return $null }
    $p = $Obj.PSObject.Properties[$Name]
    if ($null -eq $p) { return $null }
    return $p.Value
}

function Get-NvDeviceSnapItems($Obj, [string]$Name) {
    # the objects of a list field; anything else in it is not an item
    $v = Get-NvDeviceSnapProp $Obj $Name
    $out = New-Object System.Collections.Generic.List[object]
    if ($null -ne $v) { foreach ($x in @($v)) { if ($x -is [pscustomobject]) { $out.Add($x) } } }
    return , $out.ToArray()
}

function Get-NvDeviceSnapText($Value) {
    if ($null -eq $Value) { return '' }
    return [string]$Value
}

function Get-NvDeviceSnapScalars([string]$Text) {
    # the Unicode scalars of a text, each as a string: a surrogate pair is one
    $out = New-Object System.Collections.Generic.List[string]
    for ($i = 0; $i -lt $Text.Length; $i++) {
        if ([char]::IsHighSurrogate($Text[$i]) -and ($i + 1) -lt $Text.Length -and [char]::IsLowSurrogate($Text[$i + 1])) {
            $out.Add($Text.Substring($i, 2))
            $i++
        }
        else { $out.Add([string]$Text[$i]) }
    }
    return , $out.ToArray()
}

function Format-NvDeviceSnapCut($Value, [int]$Max) {
    # control characters dropped, then more than $Max scalars keep the first
    # $Max - 1 and an ellipsis
    $scalars = Get-NvDeviceSnapScalars (Get-NvDeviceSnapText $Value)
    $kept = @($scalars | Where-Object { -not ($_.Length -eq 1 -and [char]::IsControl($_[0])) })
    if ($kept.Count -le $Max) { return (-join $kept) }
    return ((-join $kept[0..($Max - 2)]) + [string][char]0x2026)
}

function Get-NvDeviceSnapMs($Obj, [string]$Name) {
    # an epoch-ms field: the number, else null
    $v = Get-NvDeviceSnapProp $Obj $Name
    if ($v -is [int] -or $v -is [long] -or $v -is [double] -or $v -is [decimal]) { return [long]$v }
    return $null
}

function Test-NvDeviceSnapTrue($Value) {
    return [bool]$Value
}

function Get-NvDeviceSnapSign($Row) {
    $status = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'status')
    if ($status -in 'waiting', 'needs-input') { return 'need' }
    if ($status -eq 'cutoff') { return 'cut' }
    if ($status -in 'busy', 'running') { return 'work' }
    if (Test-NvDeviceSnapTrue (Get-NvDeviceSnapProp $Row 'unread')) { return 'unread' }
    if ($status -eq 'queued') { return 'queue' }
    return 'done'
}

function Get-NvDeviceSnapMark($Row) {
    if ((Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'kind')) -ne 'session') { return '' }
    switch (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'where')) {
        'vscode' { return 'panel' }
        'terminal' { return 'term' }
        'run' { return 'run' }
        default { return '' }
    }
}

function Get-NvDeviceSnapClockMs($Row, [string]$Name) {
    # a time the clock counts: 0 is no time
    $v = Get-NvDeviceSnapMs $Row $Name
    if ($null -eq $v -or $v -eq 0) { return $null }
    return $v
}

function Get-NvDeviceSnapClock($Row) {
    $status = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'status')
    $from = Get-NvDeviceSnapClockMs $Row 'since'
    $to = $null
    if ($status -eq 'queued') {
        $from = $null
        $to = Get-NvDeviceSnapClockMs $Row 'sendAt'
    }
    elseif ($status -eq 'cutoff') { $to = Get-NvDeviceSnapClockMs $Row 'resetsAt' }
    return [ordered]@{ from = $from; to = $to }
}

function Get-NvDeviceSnapExp($Provider, $Windows, [long]$At) {
    # the experience line: the reset it counts to and the window's length, ms
    $five = 18000000L
    $seven = 604800000L
    $fiveWindow = $null
    $weekWindow = $null
    foreach ($x in @($Windows)) {
        $label = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $x 'label')
        if ($label -eq '5h' -and $null -eq $fiveWindow) { $fiveWindow = $x }
        if ($label -eq 'week' -and $null -eq $weekWindow) { $weekWindow = $x }
    }
    $fiveReset = Get-NvDeviceSnapMs $fiveWindow 'resetsAt'
    $weekReset = Get-NvDeviceSnapMs $weekWindow 'resetsAt'
    $name = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Provider 'provider')
    if ($name -in 'claude', 'codex' -or $null -ne $fiveWindow) {
        if ($null -ne $fiveReset -and $fiveReset -gt $At) { return [ordered]@{ reset = $fiveReset; len = $five } }
        if ($null -ne $weekReset -and $weekReset -gt $At -and ($weekReset - $At) -le $five) { return [ordered]@{ reset = $weekReset; len = $five } }
        return $null
    }
    if ($null -ne $weekReset -and $weekReset -gt $At) { return [ordered]@{ reset = $weekReset; len = $seven } }
    return $null
}

function Get-NvDeviceSnapBack($Windows, [long]$At) {
    # the place of the window whose reset is said: of those at their limit the
    # one that is back last, else the 5h one, each only with its reset ahead
    $place = $null
    $last = $At
    $five = $null
    $i = 0
    foreach ($x in @($Windows)) {
        $reset = Get-NvDeviceSnapMs $x 'resetsAt'
        if ($null -ne $reset -and $reset -gt $At) {
            if ((Test-NvDeviceSnapTrue (Get-NvDeviceSnapProp $x 'limited')) -and $reset -gt $last) { $place = $i; $last = $reset }
            if ($null -eq $five -and (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $x 'label')) -eq '5h') { $five = $i }
        }
        $i++
    }
    if ($null -ne $place) { return $place }
    return $five
}

function Get-NvDeviceSnapSay($Ask, [long]$At) {
    # the ask in one sentence: why the chats were cut off, and how many. The
    # vectors' zone is UTC, so they are the same on every machine
    $count = [long](Get-NvDeviceSnapProp $Ask 'count')
    $restart = [long](Get-NvDeviceSnapProp $Ask 'restart')
    $why = 'limit over'
    $over = Get-NvDeviceSnapMs $Ask 'resetsAt'
    if ($over) {
        $t = [DateTimeOffset]::FromUnixTimeMilliseconds($over).UtcDateTime
        $form = $(if ($t.Date -eq [DateTimeOffset]::FromUnixTimeMilliseconds($At).UtcDateTime.Date) { 'HH:mm' } else { 'ddd HH:mm' })
        $why = "limit over at $($t.ToString($form, [Globalization.CultureInfo]::InvariantCulture))"
    }
    $who = 'it'
    if ($restart -gt 0) {
        $went = switch (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Ask 'cause')) {
            'oom' { 'VS Code ran out of memory' }
            'crash' { 'VS Code crashed' }
            default { 'VS Code restarted' }
        }
        if ($restart -ge $count) { $why = $went } else { $why = "$why, and $went"; $who = 'they' }
    }
    $chats = $(if ($count -eq 1) { 'chat' } else { 'chats' })
    return Format-NvDeviceSnapCut "$why $([char]0xB7) $count $chats $who cut off can continue" 120
}

function Test-NvDeviceSnapOpenable($Row) {
    $id = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'sessionId')
    if ($id -notmatch '\A[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\z') { return $false }
    if ((Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'cwd')) -eq '') { return $false }
    $provider = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'provider')
    if ($provider -eq 'claude') { return $true }
    return ($provider -in 'codex', 'antigravity' -and (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'watchJob')) -ne '')
}

function Test-NvDeviceSnapDeletable($Row) {
    if ((Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'kind')) -ne 'session') { return $true }
    if ((Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'provider')) -notin 'claude', '') { return $false }
    if ((Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'status')) -in 'busy', 'waiting') { return $false }
    return ((Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'where')) -notin 'terminal', 'run')
}

function Get-NvDeviceSnapActs($Row) {
    $acts = New-Object System.Collections.Generic.List[string]
    $auto = Get-NvDeviceSnapProp $Row 'auto'
    if ($null -ne $auto) {
        $state = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $auto 'state')
        if ($state -in 'armed', 'due') { $acts.Add('dont') }
        elseif ($state -in 'off', 'never', 'declined', 'failed', 'stopped', 'far', 'late', 'ready') { $acts.Add('continue') }
    }
    $kind = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'kind')
    $status = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'status')
    # a dot on show is always taken off; one is put on but in a turn, which
    # background work alone is not
    if ($kind -eq 'session' -and ($status -ne 'busy' -or (Test-NvDeviceSnapTrue (Get-NvDeviceSnapProp $Row 'unread')) -or
            $null -ne (Get-NvDeviceSnapProp $Row 'background'))) {
        if (Test-NvDeviceSnapTrue (Get-NvDeviceSnapProp $Row 'unread')) { $acts.Add('read') } else { $acts.Add('unread') }
    }
    if ($kind -ne 'job' -and (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'sessionId')) -ne '') { $acts.Add('snooze') }
    if (Test-NvDeviceSnapOpenable $Row) { $acts.Add('open') }
    $deletable = Test-NvDeviceSnapDeletable $Row
    if ($deletable -and $kind -ne 'job' -and
        (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'provider')) -eq 'claude' -and
        (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'sessionId')) -ne '') { $acts.Add('archive') }
    if ($deletable) { $acts.Add('delete') }
    return , $acts.ToArray()
}

function New-NvDeviceSnapRow($Row) {
    $out = [ordered]@{
        k     = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $Row 'key')
        kind  = Format-NvDeviceSnapCut (Get-NvDeviceSnapProp $Row 'kind') 16
        st    = Format-NvDeviceSnapCut (Get-NvDeviceSnapProp $Row 'status') 16
        t     = Format-NvDeviceSnapCut (Get-NvDeviceSnapProp $Row 'title') 64
        f     = Format-NvDeviceSnapCut (Get-NvDeviceSnapProp $Row 'project') 24
        d     = Format-NvDeviceSnapCut (Get-NvDeviceSnapProp $Row 'detail') 80
        since = Get-NvDeviceSnapMs $Row 'since'
        new   = Test-NvDeviceSnapTrue (Get-NvDeviceSnapProp $Row 'unread')
        sg    = Get-NvDeviceSnapSign $Row
        mk    = Get-NvDeviceSnapMark $Row
        ck    = Get-NvDeviceSnapClock $Row
        acts  = Get-NvDeviceSnapActs $Row
    }
    # a row gone quiet (the host says so with a `quiet` block) is marked
    if ($null -ne (Get-NvDeviceSnapProp $Row 'quiet')) { $out.q = 1 }
    return $out
}

function New-NvDeviceSnap($File, [bool]$Stale, [string]$Mood) {
    $header = Get-NvDeviceSnapProp $File 'header'
    $counts = Get-NvDeviceSnapProp $File 'counts'
    $num = { param($Name) $v = Get-NvDeviceSnapProp $counts $Name; if ($null -eq $v) { 0 } else { [long]$v } }

    $at = [long](Get-NvDeviceSnapProp $File 'at')
    $usage = New-Object System.Collections.Generic.List[object]
    # (a list from Get-NvDeviceSnapItems is assigned before it is piped or
    # wrapped: its one-item wrapper is undone by the assignment alone)
    $providers = Get-NvDeviceSnapItems $header 'usage'
    # those in use: a row open for one, or spent within 5 h of the file's at
    $inUse = Get-NvDeviceSnapItems $File 'rows'
    $inUse = @($inUse | ForEach-Object { (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $_ 'provider')).ToLowerInvariant() })
    $shown = @($providers | Where-Object {
            $spent = Get-NvDeviceSnapProp $_ 'spentAt'
            (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $_ 'provider')).ToLowerInvariant() -in $inUse -or ($null -ne $spent -and $at - [long]$spent -le 18000000)
        })
    foreach ($u in @($shown | Select-Object -First 3)) {
        $windows = Get-NvDeviceSnapItems $u 'windows'
        $w = New-Object System.Collections.Generic.List[object]
        foreach ($x in @($windows | Select-Object -First 3)) {
            $sev = (Get-NvDeviceSnapText (Get-NvDeviceSnapProp $x 'severity')).ToLowerInvariant()
            $w.Add([ordered]@{
                    l     = Format-NvDeviceSnapCut (Get-NvDeviceSnapProp $x 'label') 12
                    pct   = [long](Get-NvDeviceSnapProp $x 'percent')
                    reset = Get-NvDeviceSnapMs $x 'resetsAt'
                    sev   = $(if ($sev -in 'warning', 'critical') { $sev } else { 'normal' })
                    lim   = Test-NvDeviceSnapTrue (Get-NvDeviceSnapProp $x 'limited')
                })
        }
        $usage.Add([ordered]@{
                p   = Format-NvDeviceSnapCut ((Get-NvDeviceSnapText (Get-NvDeviceSnapProp $u 'provider')).ToLowerInvariant()) 16
                old  = Test-NvDeviceSnapTrue (Get-NvDeviceSnapProp $u 'stale')
                asof = Get-NvDeviceSnapMs $u 'at'
                exp  = Get-NvDeviceSnapExp $u $windows $at
                back = Get-NvDeviceSnapBack @($windows | Select-Object -First 3) $at
                w    = $w.ToArray()
            })
    }

    $rows = New-Object System.Collections.Generic.List[object]
    $all = Get-NvDeviceSnapItems $File 'rows'
    $more = 0  # only a full frame leaves rows out, which no case here reaches
    if (-not $Stale) {
        # by sign, the file's order within one (a pass per sign: 5.1's sort is
        # not stable); recent rows are neither sent nor counted
        $sorted = New-Object System.Collections.Generic.List[object]
        foreach ($sign in 'need', 'cut', 'work', 'unread', 'queue', 'done') {
            foreach ($r in $all) {
                if ((Get-NvDeviceSnapText (Get-NvDeviceSnapProp $r 'kind')) -eq 'recent') { continue }
                if ((Get-NvDeviceSnapSign $r) -eq $sign) { $sorted.Add($r) }
            }
        }
        foreach ($r in $sorted.ToArray()) { $rows.Add((New-NvDeviceSnapRow $r)) }
    }

    # the ask: null when there is none or it names no chat
    $ask = $null
    $a = Get-NvDeviceSnapProp $header 'ask'
    if (-not $Stale -and $a -is [pscustomobject]) {
        $keys = @(@(Get-NvDeviceSnapProp $a 'keys') | Where-Object { $_ -is [string] -and $_ -ne '' })
        if ($keys.Count -gt 0) {
            $titles = @(@(Get-NvDeviceSnapProp $a 'titles') | Where-Object { $_ -is [string] } | Select-Object -First 5 | ForEach-Object { Format-NvDeviceSnapCut $_ 40 })
            $ask = [ordered]@{
                keys     = $keys
                count    = [long](Get-NvDeviceSnapProp $a 'count')
                say      = Get-NvDeviceSnapSay $a $at
                titles   = $titles
                resetsAt = Get-NvDeviceSnapMs $a 'resetsAt'
            }
            $dl = Get-NvDeviceSnapMs $a 'deadline'
            if ($null -ne $dl -and $dl -gt 0) { $ask['deadline'] = $dl }
        }
    }

    # a reload ask with no window pid or no id has no key to answer by
    $reload = New-Object System.Collections.Generic.List[object]
    if (-not $Stale) {
        $asks = Get-NvDeviceSnapItems $header 'reload'
        foreach ($r in $asks) {
            $pid0 = Get-NvDeviceSnapProp $r 'pid'
            $id = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $r 'id')
            if ($null -eq $pid0 -or [long]$pid0 -eq 0 -or $id -eq '') { continue }
            # the first alone, for the 30 s Character view's box stands
            $seen = Get-NvDeviceSnapProp $r 'seenAt'
            if ($null -eq $seen -or [long](Get-NvDeviceSnapProp $File 'at') - [long]$seen -ge 30000) { break }
            $reload.Add([ordered]@{
                    k      = "$([long]$pid0):$id"
                    text   = Format-NvDeviceSnapCut (Get-NvDeviceSnapProp $r 'text') 120
                    state  = Format-NvDeviceSnapCut (Get-NvDeviceSnapProp $r 'state') 16
                    window = Format-NvDeviceSnapCut (Get-NvDeviceSnapProp $r 'window') 40
                    seen   = [long]$seen
                })
            break
        }
    }

    # Character view's status boxes but the reload's: memory, service, alert
    $said = @{ LEAK = @(); STATUS = @(); WATCHER = @() }
    $alertWord = ''
    $outage = $false
    $given = Get-NvDeviceSnapItems $header 'notes'
    foreach ($n in $given) {
        $kind = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $n 'kind')
        $tone = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $n 'tone')
        $text = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $n 'text')
        if ($kind -eq 'service') {
            $said.STATUS += $text
            if ($tone -eq 'error') { $outage = $true }
        }
        elseif ($kind -eq 'memory') { }
        elseif ($kind -eq 'leak') { $said.LEAK += $text }
        elseif ($text -like 'usage:*') { }
        elseif ($text -like '*watcher stopped*') { $said.WATCHER += $text; if ($alertWord -eq '') { $alertWord = 'WATCHER' } }
        elseif ($text -like 'next queued prompt:*') { }
        elseif ($tone -eq 'error') { $said.WATCHER += $text; if ($alertWord -eq '') { $alertWord = 'ERROR' } }
    }
    if ($said.LEAK.Count -eq 0) {
        $leaks = Get-NvDeviceSnapItems $header 'leaks'
        foreach ($x in $leaks) { $said.LEAK += Get-NvDeviceSnapText (Get-NvDeviceSnapProp $x 'name') }
    }
    $notes = New-Object System.Collections.Generic.List[object]
    $note = {
        param($Word, $Lines, $Red, $Fig, $Lit, $BoxRed)
        $notes.Add([ordered]@{
                w    = $Word
                t    = Format-NvDeviceSnapCut ((@($Lines) -join "`n") -replace "`n", ', ') 60
                tone = $(if ($Red) { 'error' } else { 'dim' })
                fig  = $Fig
                lit  = [long]$Lit
                red  = [bool]$BoxRed
            })
    }
    $used = Get-NvDeviceSnapProp $header 'memoryPct'
    $memory = @()
    $fig = 'LEAK'
    if ($null -ne $used -and [math]::Floor($used) -gt 85) { $memory += "$([math]::Floor($used))% used"; $fig = "$([math]::Floor($used))%" }
    $lit = $(if ($null -eq $used) { 0 } else { [math]::Max(0, [math]::Min(100, [math]::Floor($used))) })
    $full = $null -ne $used -and [math]::Floor($used) -gt 90
    if ($said.LEAK.Count) { & $note 'LEAK' ($memory + $said.LEAK) $true $fig $lit $full }
    elseif ($memory.Count) { & $note 'MEMORY' $memory $full $fig $lit $full }
    if ($said.STATUS.Count) { & $note 'STATUS' $said.STATUS $outage '' 100 $outage }
    if ($said.WATCHER.Count) { & $note $alertWord $said.WATCHER $true '' 100 $true }

    $watcher = Get-NvDeviceSnapText (Get-NvDeviceSnapProp $header 'watcher')
    return [ordered]@{
        t       = 'snap'
        at      = $at
        stale   = $Stale
        counts  = [ordered]@{
            waiting    = & $num 'waiting'
            busy       = & $num 'busy'
            idle       = & $num 'idle'
            running    = & $num 'running'
            queued     = & $num 'queued'
            needsInput = & $num 'needsInput'
            cutOff     = & $num 'cutOff'
            unread     = & $num 'unread'
        }
        mood    = $Mood
        usage   = $usage.ToArray()
        rows    = $rows.ToArray()
        more    = [long]$more
        ask     = $ask
        reload  = $reload.ToArray()
        notes   = $notes.ToArray()
        watcher = $(if ($watcher -in 'running', 'stopped', 'none') { $watcher } else { '' })
    }
}

function Get-NvDeviceSnapReads($In) {
    # the link's reading side, from the spec (3, 8.1): a file that cannot be
    # read, is not JSON or has another schema is no new snapshot and the last
    # good one stays; 20 s with no new `at` is stale; a snap goes out when it
    # differs from the last one sent, not counting `at`.
    $good = $null
    $at = $null
    $freshMs = 0
    $sent = $null
    $snaps = New-Object System.Collections.Generic.List[object]
    foreach ($r in @($In.reads)) {
        $ms = [long]$r.ms
        $file = $null
        if (Get-NvHas $r 'file') { $file = $r.file }
        elseif (Get-NvHas $r 'text') {
            try { $o = [string]$r.text | ConvertFrom-Json } catch { $o = $null }
            if ($o -is [pscustomobject]) { $file = $o }
        }
        if ($null -ne $file -and (Get-NvDeviceSnapProp $file 'schema') -eq 1) {
            $now = [long](Get-NvDeviceSnapProp $file 'at')
            if ($null -eq $at -or $now -ne $at) { $at = $now; $freshMs = $ms }
            $good = $file
        }
        $out = $null
        if ($null -ne $good) {
            $snap = New-NvDeviceSnap $good (($ms - $freshMs) -gt 20000) 'idle'
            $bare = [ordered]@{}
            foreach ($k in $snap.Keys) { if ($k -ne 'at') { $bare[$k] = $snap[$k] } }
            $bareText = ConvertTo-NvJson $bare -Compress
            if ($bareText -cne $sent) { $sent = $bareText; $out = $snap }
        }
        $snaps.Add($out)
    }
    return [ordered]@{ snaps = $snaps.ToArray() }
}

function New-NvDeviceSnapFileIn($Rows, $Header, $Counts, [long]$At = 1765843200000) {
    return [ordered]@{ schema = 1; version = '1.6.15'; pid = 4242; at = $At; header = $Header; counts = $Counts; rows = @($Rows) }
}

function New-NvDeviceSnapRowIn($Over) {
    $r = [ordered]@{
        key       = 's:1'
        kind      = 'session'
        provider  = 'claude'
        status    = 'idle'
        title     = 'A chat'
        project   = 'proj'
        detail    = $null
        since     = 1765843100000
        sessionId = '4f0c2a11-1111-4222-8333-444455556666'
        unread    = $false
    }
    foreach ($k in $Over.Keys) { $r[$k] = $Over[$k] }
    return $r
}

function New-NvDeviceSnapHeaderIn($Over) {
    $h = [ordered]@{ usage = @(); ask = $null; reload = @(); notes = @(); watcher = 'running' }
    foreach ($k in $Over.Keys) { $h[$k] = $Over[$k] }
    return $h
}

function New-NvDeviceSnapCountsIn($Over) {
    $c = [ordered]@{ waiting = 0; busy = 0; idle = 0; running = 0; queued = 0; needsInput = 0; cutOff = 0; unread = 0; auto = 0 }
    foreach ($k in $Over.Keys) { $c[$k] = $Over[$k] }
    return $c
}

function New-NvDeviceSnapWindowIn($Label, $Pct, $Reset, $Sev, $Lim) {
    return [ordered]@{ label = $Label; percent = $Pct; resetsAt = $Reset; severity = $Sev; limited = $Lim }
}

function New-NvDeviceSnapAskIn($Keys, $Titles, $Deadline, $Restart = 0, $Cause = 'limit', $Reset = 1765850000000) {
    $a = [ordered]@{ count = @($Keys).Count; resetsAt = $Reset; keys = @($Keys); restart = $Restart; cause = $Cause; titles = @($Titles); left = '' }
    if ($null -ne $Deadline) { $a['deadline'] = $Deadline }
    return $a
}

function New-NvDeviceSnapReloadIn($Pid0, $Id, $Text, $Window, $Seen = 1765843190000) {
    return [ordered]@{ pid = $Pid0; window = $Window; id = $Id; state = 'ask'; say = 'update'; text = $Text; count = 1; seenAt = $Seen }
}

Register-NvVector -Name 'device-snapshot' -About 'The desk device''s snap (docs/desk-device-spec.md 8.1), made by an independent reading of the spec''s field map, since the PC''s side is Rust and the device''s is C: build is a schema-1 overlay.json to the snap (every rename, the caps, the cuts at 64/40/24/80/120/60 Unicode scalars, the rows'' order by sign with recent rows left out, each row''s sign, mark, clock and acts, each provider''s usage age and experience line, items left out, a stale file); reads is the link''s reading side over a list of reads of the file (a BOM, an unreadable file, another schema, the same content with a new at, a change, 20 s with no new at). Not the whole file: the device never gets its paths, pids or config.' -Cases {
    $uid = '4f0c2a11-1111-4222-8333-444455556666'
    $gone = [string][char]0xAC00      # a Hangul syllable
    $wide = [char]::ConvertFromUtf32(0x1F600)   # one scalar, two UTF-16 units

    # --- the renames: every field of 8.1's map, with fields the device must not get
    $r1 = New-NvDeviceSnapRowIn ([ordered]@{ key = "s:$uid"; status = 'waiting'; title = 'Fix the login redirect'; project = 'web-app'; detail = 'a question: Which branch?'; unread = $true; path = 'C:\w\web-app\x.jsonl'; pids = @(1234); cwd = 'C:\w\web-app'; where = 'vscode'; sessionId = $uid })
    $r2 = New-NvDeviceSnapRowIn ([ordered]@{ key = 'j:job-7'; kind = 'job'; status = 'running'; title = 'Nightly build'; project = 'ci'; since = $null; sessionId = '' })
    $r3 = New-NvDeviceSnapRowIn ([ordered]@{ key = 'c:9a8b7c6d'; kind = 'cutoff'; status = 'cutoff'; title = 'Old chat'; project = 'api'; since = 1765840000000; sessionId = 'sid-3'; auto = [ordered]@{ state = 'ready'; at = '' } })
    $usage = @(
        [ordered]@{ provider = 'Claude'; source = 'api'; at = 1765843190000; spentAt = 1765843190000; stale = $false; why = $null; windows = @((New-NvDeviceSnapWindowIn '5h' 42 1765850000000 'normal' $false), (New-NvDeviceSnapWindowIn 'week' 18 $null 'normal' $false)); plan = $null }
        [ordered]@{ provider = 'Codex'; source = 'files'; at = 1765843000000; spentAt = 1765843000000; stale = $true; why = $null; windows = @((New-NvDeviceSnapWindowIn '5h' 91 $null 'critical' $true)); plan = $null }
    )
    $h1 = New-NvDeviceSnapHeaderIn ([ordered]@{
            usage   = $usage
            ask     = New-NvDeviceSnapAskIn @('a_ua', 'b_ub') @('Fix the login redirect') 1765846800000
            reload  = @((New-NvDeviceSnapReloadIn 4321 'r1' 'Reload the window to finish the update' 'web-app'))
            notes   = @([ordered]@{ text = 'Claude: elevated errors'; tone = 'warn'; kind = 'service' })
            watcher = 'running'
        })
    [ordered]@{ name = 'build: every rename'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @($r1, $r2, $r3) $h1 (New-NvDeviceSnapCountsIn ([ordered]@{ waiting = 1; busy = 2; idle = 3; cutOff = 1; unread = 1 }))) } }
    [ordered]@{ name = 'build: a mood is passed through'; input = [ordered]@{ op = 'build'; mood = 'sad'; file = (New-NvDeviceSnapFileIn @($r1) (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{ waiting = 1 }))) } }
    [ordered]@{ name = 'build: nothing in the file'; input = [ordered]@{ op = 'build'; file = [ordered]@{ schema = 1; at = 7; rows = @() } } }

    # --- the caps
    $many = @(1..13 | ForEach-Object { New-NvDeviceSnapRowIn ([ordered]@{ key = "s:$_"; title = "Chat $_" }) })
    [ordered]@{ name = 'caps: 13 rows are all sent'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $many (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    $four = @('Claude', 'Codex', 'Antigravity', 'Fourth') | ForEach-Object {
        [ordered]@{ provider = $_; spentAt = 1765843190000; stale = $false; windows = @((New-NvDeviceSnapWindowIn '5h' 1 $null 'normal' $false), (New-NvDeviceSnapWindowIn 'week' 2 $null 'warning' $false), (New-NvDeviceSnapWindowIn 'month' 3 $null 'critical' $true), (New-NvDeviceSnapWindowIn 'fourth' 4 $null 'normal' $false)) }
    }
    [ordered]@{ name = 'caps: 3 providers of 3 windows'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ usage = @($four) })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    $titles6 = @(1..6 | ForEach-Object { "Chat $_" })
    $reloads4 = @(1..4 | ForEach-Object { New-NvDeviceSnapReloadIn (4320 + $_) "r$_" "Reload $_" 'w' })
    $notes4 = @(1..4 | ForEach-Object { [ordered]@{ text = "Note $_"; tone = 'error'; kind = 'service' } })
    [ordered]@{ name = 'caps: 5 ask titles, the first reload, notes of one word in one line'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ ask = (New-NvDeviceSnapAskIn @('a_ua', 'b_ub', 'c_uc', 'd_ud', 'e_ue', 'f_uf') $titles6 $null); reload = $reloads4; notes = $notes4 })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }

    # --- the cuts: scalars, not UTF-16 units; controls dropped first
    $tab = [string][char]9
    $row = New-NvDeviceSnapRowIn ([ordered]@{ key = 's:cut'; kind = 'session'; status = 'idle'
            title = ($gone * 70); project = ($gone * 30); detail = ('d' * 100) })
    $exact = New-NvDeviceSnapRowIn ([ordered]@{ key = 's:exact'; title = ('t' * 64); project = ('p' * 24); detail = ('d' * 80) })
    $over = New-NvDeviceSnapRowIn ([ordered]@{ key = 's:over'; title = ('t' * 65); project = ('p' * 25); detail = ('d' * 81) })
    $emoji = New-NvDeviceSnapRowIn ([ordered]@{ key = 's:wide'; title = ($wide * 70); project = ($wide * 24); detail = ($wide * 80) })
    $ctl = New-NvDeviceSnapRowIn ([ordered]@{ key = 's:ctl'; title = ('Fix' + [char]10 + 'the' + $tab + 'login' + [char]0x85 + [char]7 + ' redirect'); project = ("a`r`nb"); detail = '' })
    $hCut = New-NvDeviceSnapHeaderIn ([ordered]@{
            reload = @((New-NvDeviceSnapReloadIn 4321 'r1' ('x' * 130) ($wide * 50)))
            notes  = @([ordered]@{ text = ($gone * 70); tone = 'warn'; kind = 'service' })
            ask    = (New-NvDeviceSnapAskIn @('a_ua') @(($gone * 45)) $null)
        })
    [ordered]@{ name = 'cuts: Hangul at 64, 24, 80, 120, 60, an ask title at 40'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @($row, $exact, $over) $hCut (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    [ordered]@{ name = 'cuts: astral scalars count as one'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @($emoji) (New-NvDeviceSnapHeaderIn ([ordered]@{ reload = @((New-NvDeviceSnapReloadIn 4321 'r1' ($wide * 130) ($wide * 50))) })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    [ordered]@{ name = 'cuts: control characters are dropped'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @($ctl) (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }

    # --- acts
    $acts = @(
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:a'; unread = $true }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:b'; unread = $false }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:c'; status = 'busy'; unread = $true }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 'j:d'; kind = 'job'; status = 'running'; sessionId = $uid }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:e'; unread = $true; sessionId = '' }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:f'; status = 'cutoff'; auto = [ordered]@{ state = 'armed' } }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:g'; status = 'cutoff'; unread = $true; auto = [ordered]@{ state = 'ready' } }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 'c:h'; kind = 'cutoff'; status = 'cutoff'; auto = [ordered]@{ state = 'failed' } }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:i'; auto = [ordered]@{ state = 'sent' } }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:j'; status = 'cutoff'; auto = [ordered]@{ state = 'due' } }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:k'; status = 'waiting'; unread = $true }))
    )
    [ordered]@{ name = 'acts: each kind of row'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $acts (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }

    # --- the order: by sign, the file's order within one, before the cap
    $mk = { param($Key, $Status, [bool]$Unread = $false, $Kind = 'session') New-NvDeviceSnapRowIn ([ordered]@{ key = $Key; kind = $Kind; status = $Status; unread = $Unread }) }
    $mixed = @(
        (& $mk 's:done1' 'idle')
        (& $mk 's:done2' 'idle')
        (& $mk 's:queue1' 'queued')
        (& $mk 'r:old1' 'recent' $false 'recent')
        (& $mk 's:unread1' 'idle' $true)
        (& $mk 's:done3' 'idle')
        (& $mk 's:work1' 'busy' $true)
        (& $mk 's:done4' 'idle')
        (& $mk 'c:cut1' 'cutoff' $true 'cutoff')
        (& $mk 's:done5' 'idle')
        (& $mk 'r:old2' 'recent' $true 'recent')
        (& $mk 's:done6' 'idle')
        (& $mk 'j:queue2' 'queued' $false 'job')
        (& $mk 's:unread2' 'queued' $true)
        (& $mk 'j:work2' 'running' $false 'job')
        (& $mk 's:cut2' 'cutoff')
        (& $mk 'j:need1' 'Needs-Input' $false 'job')
        (& $mk 's:need2' 'waiting' $true)
    )
    [ordered]@{ name = 'order: every sign, more than 12 rows, the needs-you rows last in the file'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $mixed (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    $twelve = @(1..12 | ForEach-Object { & $mk "s:$_" 'idle' })
    $late = @($twelve) + @((& $mk 'j:late' 'needs-input' $false 'job'))
    [ordered]@{ name = 'order: a needs-you row last in the file comes first'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $late (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    $recent = @((& $mk 'r:1' 'recent' $false 'recent')) + @($twelve) + @((& $mk 'r:2' 'recent' $false 'recent'), (& $mk 'r:3' 'recent' $false 'recent'))
    [ordered]@{ name = 'order: recent rows are neither sent nor counted'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $recent (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }

    # --- the mark
    $marks = @(
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:vs'; where = 'vscode' }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:term'; where = 'terminal' }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:run'; where = 'run' }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:empty'; where = '' }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:other'; where = 'desktop' }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:none' }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 'j:vs'; kind = 'job'; status = 'running'; where = 'vscode' }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 'c:term'; kind = 'cutoff'; status = 'cutoff'; where = 'terminal' }))
    )
    [ordered]@{ name = 'mark: each where'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $marks (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }

    # --- quiet
    $quiets = @(
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:quiet'; status = 'busy'; quiet = [ordered]@{ since = 1765843000000; call = 'Bash cargo test'; at = 1765842900000 } }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:busy'; status = 'busy' }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 'j:quiet'; kind = 'job'; status = 'running'; quiet = [ordered]@{ since = 1765843000000; call = ''; at = $null } }))
    )
    [ordered]@{ name = 'quiet: a row gone quiet is marked, its sign the same'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $quiets (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }

    # --- the clock
    $t1 = 1765843100000
    $t2 = 1765850000000
    $clocks = @(
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 'j:queued'; kind = 'job'; status = 'queued'; since = $t1; sendAt = $t2; resetsAt = 1765860000000 }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 'j:nosend'; kind = 'job'; status = 'queued'; since = $t1 }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 'j:send0'; kind = 'job'; status = 'queued'; since = $null; sendAt = 0 }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 'c:cut'; kind = 'cutoff'; status = 'cutoff'; since = $t1; resetsAt = $t2; sendAt = 1765860000000 }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:opencut'; status = 'cutoff'; since = $t1; resetsAt = $t2 }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:cut0'; status = 'cutoff'; since = 0; resetsAt = 0 }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:plain'; since = $t1; sendAt = $t2; resetsAt = $t2 }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:zero'; since = 0 }))
        (New-NvDeviceSnapRowIn ([ordered]@{ key = 's:null'; since = $null }))
    )
    [ordered]@{ name = 'clock: queued, cutoff, plain, zero'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $clocks (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }

    # --- open, archive, delete
    $may = { param($Key, $Over) $o = [ordered]@{ key = $Key; cwd = 'C:\w\proj' }; foreach ($k in $Over.Keys) { $o[$k] = $Over[$k] }; New-NvDeviceSnapRowIn $o }
    $open = @(
        (& $may 's:claude' ([ordered]@{}))
        (& $may 's:upper' ([ordered]@{ sessionId = $uid.ToUpperInvariant() }))
        (& $may 's:notguid' ([ordered]@{ sessionId = 'sid-3' }))
        (& $may 's:nocwd' ([ordered]@{ cwd = '' }))
        (& $may 's:noid' ([ordered]@{ sessionId = '' }))
        (& $may 's:codex' ([ordered]@{ provider = 'codex' }))
        (& $may 's:codexjob' ([ordered]@{ provider = 'codex'; watchJob = 'job-7' }))
        (& $may 's:agy' ([ordered]@{ provider = 'antigravity' }))
        (& $may 's:agyjob' ([ordered]@{ provider = 'antigravity'; watchJob = 'job-8' }))
        (& $may 's:noprov' ([ordered]@{ provider = '' }))
        (& $may 's:busy' ([ordered]@{ status = 'busy' }))
    )
    [ordered]@{ name = 'acts: open, and what each provider may'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $open (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    $gone2 = @(
        (& $may 's:term' ([ordered]@{ where = 'terminal' }))
        (& $may 's:run' ([ordered]@{ where = 'run' }))
        (& $may 's:panel' ([ordered]@{ where = 'vscode' }))
        (& $may 's:busy' ([ordered]@{ status = 'busy' }))
        (& $may 's:waiting' ([ordered]@{ status = 'waiting' }))
        (& $may 's:cutoff' ([ordered]@{ status = 'cutoff' }))
        (& $may 's:empty' ([ordered]@{ provider = ''; where = 'vscode' }))
        (& $may 'c:claude' ([ordered]@{ kind = 'cutoff'; status = 'cutoff' }))
        (& $may 'c:noid' ([ordered]@{ kind = 'cutoff'; status = 'cutoff'; sessionId = '' }))
        (& $may 'j:claude' ([ordered]@{ kind = 'job'; status = 'running' }))
        (& $may 'j:queued' ([ordered]@{ kind = 'job'; status = 'queued'; sessionId = '' }))
        (& $may 'j:codex' ([ordered]@{ kind = 'job'; provider = 'codex'; status = 'needs-input' }))
    )
    [ordered]@{ name = 'acts: archive and delete'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn $gone2 (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }

    # --- usage: its age and the experience line; "now" is the file's at
    $now = 1765843200000
    $hour = 3600000
    $u = { param($Provider, $Windows) [ordered]@{ provider = $Provider; at = 1765843190000; spentAt = 1765843190000; stale = $false; windows = @($Windows) } }
    $w = { param($Label, $Reset) New-NvDeviceSnapWindowIn $Label 10 $Reset 'normal' $false }
    $expCase = { param($Name, $Providers) [ordered]@{ name = $Name; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ usage = @($Providers) })) (New-NvDeviceSnapCountsIn ([ordered]@{})) $now) } } }
    & $expCase 'exp: a 5h window ahead, antigravity on the week' @(
        (& $u 'claude' @((& $w '5h' ($now + 5 * $hour)), (& $w 'week' ($now + 2 * $hour))))
        (& $u 'codex' @((& $w '5H' ($now + 1)), (& $w 'Week' ($now + 100 * $hour))))
        (& $u 'antigravity' @((& $w 'week' ($now + 100 * $hour))))
    )
    & $expCase 'exp: a 5h window passed or missing, the week within 5 hours' @(
        (& $u 'claude' @((& $w '5h' ($now - $hour)), (& $w 'week' ($now + 2 * $hour))))
        (& $u 'codex' @((& $w 'Week' ($now + 5 * $hour))))
        (& $u 'claude' @((& $w '5h' $null), (& $w 'week' ($now + $hour))))
    )
    & $expCase 'exp: the week further off is no line' @(
        (& $u 'claude' @((& $w 'week' ($now + 5 * $hour + 1))))
        (& $u 'codex' @((& $w '5h' ($now - 1)), (& $w 'week' ($now + 100 * $hour))))
        (& $u 'claude' @((& $w '5h' $null)))
    )
    & $expCase 'exp: a reset equal to at does not count' @(
        (& $u 'claude' @((& $w '5h' $now), (& $w 'week' ($now + $hour))))
        (& $u 'codex' @((& $w '5h' $now), (& $w 'week' $now)))
        (& $u 'antigravity' @((& $w 'week' $now)))
    )
    & $expCase 'exp: another provider with a 5h window, and no windows' @(
        (& $u 'antigravity' @((& $w '5h' ($now + $hour)), (& $w 'week' ($now + 100 * $hour))))
        (& $u 'antigravity' @((& $w '5h' ($now - $hour)), (& $w 'week' ($now + 100 * $hour))))
        ([ordered]@{ provider = 'claude'; spentAt = 1765843190000; stale = $true; windows = @() })
    )

    # --- usage: the reset that is said
    $lim = { param($Label, $Reset) New-NvDeviceSnapWindowIn $Label 100 $Reset 'critical' $true }
    & $expCase 'back: both at their limit is the later, whichever comes first' @(
        (& $u 'claude' @((& $lim '5h' ($now + $hour)), (& $lim 'week' ($now + 50 * $hour))))
        (& $u 'codex' @((& $lim '5h' ($now + 4 * $hour)), (& $lim 'week' ($now + 2 * $hour))))
        (& $u 'antigravity' @((& $lim 'week' ($now + 50 * $hour))))
    )
    & $expCase 'back: one at its limit, before the 5h' @(
        (& $u 'claude' @((& $w '5h' ($now + $hour)), (& $lim 'week' ($now + 50 * $hour))))
        (& $u 'codex' @((& $w 'week' ($now + 50 * $hour)), (& $w '5H' ($now + $hour))))
        (& $u 'antigravity' @((& $w 'week' ($now + 50 * $hour))))
    )
    & $expCase 'back: a limit with no reset ahead does not count' @(
        (& $u 'claude' @((& $w '5h' ($now + $hour)), (& $lim 'week' $null)))
        (& $u 'codex' @((& $lim '5h' $now), (& $w 'week' ($now + 50 * $hour))))
        (& $u 'copilot' @((& $w 'premium' ($now + $hour)), (& $w 'chat' ($now + $hour)), (& $w 'code' $null), (& $lim 'week' ($now + $hour))))
    )

    # --- left out
    $hDrop = New-NvDeviceSnapHeaderIn ([ordered]@{
            reload = @((New-NvDeviceSnapReloadIn 0 'r0' 'no window pid' 'w'), (New-NvDeviceSnapReloadIn 4321 '' 'no id' 'w'), (New-NvDeviceSnapReloadIn 4322 'r2' 'kept' 'w'))
            notes  = @(
                [ordered]@{ text = 'the ask'; tone = 'warn'; kind = 'ask' }
                [ordered]@{ text = 'the reload'; tone = 'warn'; kind = 'reload' }
                [ordered]@{ text = 'usage: Claude 5h 91%'; tone = 'error'; kind = '' }
                [ordered]@{ text = 'next queued prompt: 14:30'; tone = 'dim'; kind = '' }
                [ordered]@{ text = 'plain'; tone = 'warn'; kind = '' }
                [ordered]@{ text = 'memory'; tone = 'error'; kind = 'memory' }
            )
        })
    [ordered]@{ name = 'left out: a reload with no pid or id, the ask''s and reload''s notes'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() $hDrop (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    foreach ($t in @(@('29.999 s', 1765843170001), @('30 s', 1765843170000), @('no time', $null))) {
        [ordered]@{ name = "reload: seen $($t[0]) ago"; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ reload = @((New-NvDeviceSnapReloadIn 4321 'r1' 'why' 'w' $t[1]), (New-NvDeviceSnapReloadIn 4322 'r2' 'the next' 'w')) })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    }
    # --- the notes: Character view's status boxes
    $box = {
        param([string]$Name, $Header)
        [ordered]@{ name = $Name; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn $Header) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    }
    & $box 'notes: memory at 85 is none' ([ordered]@{ memoryPct = 85 })
    & $box 'notes: memory at 90 is not red' ([ordered]@{ memoryPct = 90 })
    & $box 'notes: memory at 91 is red' ([ordered]@{ memoryPct = 91 })
    & $box 'notes: a leak under the limit, by its name' ([ordered]@{ memoryPct = 40; leaks = @([ordered]@{ name = 'node' }) })
    & $box 'notes: a leak, an outage, the watcher and an error' ([ordered]@{ memoryPct = 92; notes = @(
                [ordered]@{ text = 'chat watcher stopped'; tone = 'warn'; kind = '' }
                [ordered]@{ text = 'queue.json is broken'; tone = 'error'; kind = '' }
                [ordered]@{ text = 'Claude: major outage'; tone = 'error'; kind = 'service' }
                [ordered]@{ text = 'node grew 3 GB in 12 min'; tone = 'warn'; kind = 'leak' }
            ) })
    [ordered]@{ name = 'ask: none'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    [ordered]@{ name = 'ask: no keys is no ask'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ ask = (New-NvDeviceSnapAskIn @() @() $null) })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    [ordered]@{ name = 'ask: a deadline of 0 is left out'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ ask = (New-NvDeviceSnapAskIn @('a_ua') @('One') 0) })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    $say = { param($Name, $Ask) [ordered]@{ name = $Name; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ ask = $Ask })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } } }
    & $say 'ask: a restart cut them all off' (New-NvDeviceSnapAskIn @('a_ua', 'b_ub') @('One', 'Two') $null 2 'restart' $null)
    & $say 'ask: a crash cut one off' (New-NvDeviceSnapAskIn @('a_ua') @('One') $null 1 'crash' $null)
    & $say 'ask: a limit, and no memory left' (New-NvDeviceSnapAskIn @('a_ua', 'b_ub', 'c_uc') @('One') $null 1 'oom')
    & $say 'ask: a limit over on another day' (New-NvDeviceSnapAskIn @('a_ua', 'b_ub') @('One') $null 0 'limit' 1765700000000)
    & $say 'ask: when the limit was over is not known' (New-NvDeviceSnapAskIn @('a_ua', 'b_ub') @('One') $null 0 'limit' $null)
    [ordered]@{ name = 'watcher: stopped'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ watcher = 'stopped' })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    [ordered]@{ name = 'watcher: an unknown value is empty'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ watcher = 'starting' })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }
    [ordered]@{ name = 'usage: only a provider in use'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @((New-NvDeviceSnapRowIn ([ordered]@{}))) (New-NvDeviceSnapHeaderIn ([ordered]@{ usage = @(
                            ([ordered]@{ provider = 'Claude'; spentAt = $null; windows = @() })
                            ([ordered]@{ provider = 'Codex'; spentAt = ($now - 18000001); windows = @() })
                            ([ordered]@{ provider = 'Copilot'; spentAt = $null; windows = @() })
                            ([ordered]@{ provider = 'Antigravity'; spentAt = ($now - 18000000); windows = @() })) })) (New-NvDeviceSnapCountsIn ([ordered]@{})) $now) } }
    [ordered]@{ name = 'usage: an unknown severity is normal'; input = [ordered]@{ op = 'build'; file = (New-NvDeviceSnapFileIn @() (New-NvDeviceSnapHeaderIn ([ordered]@{ usage = @([ordered]@{ provider = 'CLAUDE'; spentAt = 1765843190000; stale = $false; windows = @((New-NvDeviceSnapWindowIn 'a-long-window-label' 5 $null 'severe' $false)) }) })) (New-NvDeviceSnapCountsIn ([ordered]@{}))) } }

    # --- stale: no rows, no ask, no reload; counts, usage and notes stay
    [ordered]@{ name = 'stale: no list to tap'; input = [ordered]@{ op = 'build'; stale = $true; file = (New-NvDeviceSnapFileIn @($r1, $r2, $r3) $h1 (New-NvDeviceSnapCountsIn ([ordered]@{ waiting = 1; busy = 2; unread = 1 }))) } }

    # --- reads
    $g = { param($At, $Title) New-NvDeviceSnapFileIn @((New-NvDeviceSnapRowIn ([ordered]@{ key = 's:1'; title = $Title; unread = $true }))) (New-NvDeviceSnapHeaderIn ([ordered]@{})) (New-NvDeviceSnapCountsIn ([ordered]@{ waiting = 1 })) $At }
    [ordered]@{ name = 'reads: nothing good yet sends nothing'; input = [ordered]@{ op = 'reads'; reads = @(
                [ordered]@{ ms = 0; missing = $true }
                [ordered]@{ ms = 100; text = 'not json' }
                [ordered]@{ ms = 200; text = '{"schema":2,"at":1,"rows":[]}' }
                [ordered]@{ ms = 300; text = '{"at":1,"rows":[]}' }
                [ordered]@{ ms = 400; text = '[1]' }
            ) } }
    [ordered]@{ name = 'reads: a change sends, a new at alone does not, 20 s with none is stale'; input = [ordered]@{ op = 'reads'; reads = @(
                [ordered]@{ ms = 0; missing = $true }
                [ordered]@{ ms = 300; bom = $true; file = (& $g 1 'First') }
                [ordered]@{ ms = 1300; file = (& $g 2 'First') }
                [ordered]@{ ms = 2300; file = (& $g 3 'Changed') }
                [ordered]@{ ms = 3300; text = 'half a fi' }
                [ordered]@{ ms = 22300; text = 'half a fi' }
                [ordered]@{ ms = 22301; text = 'half a fi' }
                [ordered]@{ ms = 22302; missing = $true }
                [ordered]@{ ms = 23000; file = (& $g 4 'Changed') }
                [ordered]@{ ms = 24000; file = (& $g 4 'Changed') }
            ) } }
    [ordered]@{ name = 'reads: a good file after a wrong schema'; input = [ordered]@{ op = 'reads'; reads = @(
                [ordered]@{ ms = 0; file = (& $g 5 'Early') }
                [ordered]@{ ms = 1000; text = '{"schema":2,"at":6,"rows":[]}' }
                [ordered]@{ ms = 2000; file = (& $g 5 'Early') }
                [ordered]@{ ms = 3000; file = (& $g 6 'Later') }
            ) } }
} -Expect {
    param($In, $Name)
    switch ([string]$In.op) {
        'build' {
            $stale = (Get-NvHas $In 'stale') -and [bool]$In.stale
            $mood = if (Get-NvHas $In 'mood') { [string]$In.mood } else { 'idle' }
            return (New-NvDeviceSnap $In.file $stale $mood)
        }
        'reads' { return (Get-NvDeviceSnapReads $In) }
        default { throw "no such op: $($In.op)" }
    }
}
