# tests/vectors/device-acts.ps1: native/vectors/device-acts.json, the desk
# device's `act` (docs/desk-device-spec.md 8.4): the snap the link last sent
# and a list of acts from the device in, for each act the line appended to
# data/overlay-cmd (or none) and the `ack` the link answers with out.
#
# There is no PowerShell function for the device's acts: the PC's side is Rust
# (native/overlay/src/device/act.rs, which runs these cases) and the device's
# is C. So the Expect block here is an independent reading of the spec's table
# (8.4), written without looking at the Rust; the host's own grammar for the
# lines (what verbs.rs's verb_arg takes) is written here as regular
# expressions from its rules: a row key is [0-9A-Za-z_.:-]{1,400}, the words of
# ask-go and ask-leave are 1 to 8,000 of [A-Za-z0-9_,-], a snooze takes 1h, 4h
# or tomorrow, a reload-answer takes reload or later, an auto-chip takes
# continue or dont.
#
# A case is {snap, acts}. `snap` is the part of the last snap sent that an act
# is checked against: rows[{k, acts}], ask (null or {keys}), reload[{k}], [stale]
# (false when absent), and [skins], the ids the last cfg listed. Each
# act is {ms, act:{n, verb, key, arg}, [repeat, step]}: `ms` is the epoch ms it
# arrives at; with `repeat` it comes that many times, `step` ms apart, its `n`
# going up by one each time. The answer is a list with one {line, ack} per act
# (repeats too): `line` is "<stamp> <words>\n" (stamp yyyy-MM-ddTHH:mm:ss.ffffffZ
# from ms) or null, `ack` is {t, n, ok, say}; an act with no integer `n` is
# ignored, with both null. open, card and card-end are done by the link itself:
# line null, ack ok, and `here` naming the verb (the key is there only then).
# card-end is taken before the rate check and is not counted. The rate is 30 acts in 60,000 ms: the 31st is told
# "Too many taps. Wait a moment." and a refusal for the rate is not counted
# (a flood gets its 30 a minute back).

function Get-NvDeviceActsAck([long]$N, [bool]$Ok, [string]$Say) {
    return [ordered]@{ t = 'ack'; n = $N; ok = $Ok; say = $Say }
}

function Test-NvDeviceActsGrammar([string]$Verb, [string]$Words) {
    $key = '[0-9A-Za-z_.:-]{1,400}'
    switch ($Verb) {
        'read' { return ($Words -cmatch "\A$key\z") }
        'unread' { return ($Words -cmatch "\A$key\z") }
        'snooze' { return ($Words -cmatch "\A$key (1h|4h|tomorrow)\z") }
        'auto-chip' { return ($Words -cmatch "\A$key (dont|continue)\z") }
        'reload-answer' { return ($Words -cmatch "\A$key (reload|later)\z") }
        'ask-go' { return ($Words -cmatch '\A[A-Za-z0-9_,-]{1,8000}\z') }
        'ask-leave' { return ($Words -cmatch '\A[A-Za-z0-9_,-]{1,8000}\z') }
        'archive' { return ($Words -cmatch "\A$key\z") }
        'delete' { return ($Words -cmatch "\A$key\z") }
        'skin' { return ($Words -cmatch "\A$key\z") }
        # what the link does itself has no line, its key the same grammar
        'open' { return ($Words -cmatch "\A$key\z") }
        'card' { return ($Words -cmatch "\A$key\z") }
        default { return $false }
    }
}

function Get-NvDeviceActsLine($Snap, $Act) {
    # the line's words after the stamp, {here = verb} for what the link does
    # itself, or $null: refused
    $verb = [string]$Act.verb
    $key = if ($Act.key -is [string]) { [string]$Act.key } else { '' }
    $arg = if ($Act.arg -is [string]) { [string]$Act.arg } else { '' }
    $offered = $false
    $listed = $false
    foreach ($r in @($Snap.rows)) {
        if ([string]$r.k -cne $key) { continue }
        $listed = $true
        if (@($r.acts) -ccontains $verb) { $offered = $true }
    }
    $stale = (Get-NvHas $Snap 'stale') -and [bool]$Snap.stale
    $hostVerb = $null
    $words = $null
    switch -CaseSensitive ($verb) {
        'read' { if ($offered) { $hostVerb = 'read'; $words = $key } }
        'unread' { if ($offered) { $hostVerb = 'unread'; $words = $key } }
        'snooze' { if ($offered) { $hostVerb = 'snooze'; $words = "$key $arg" } }
        'continue' { if ($offered) { $hostVerb = 'auto-chip'; $words = "$key continue" } }
        'dont' { if ($offered) { $hostVerb = 'auto-chip'; $words = "$key dont" } }
        'ask-go' { if ($Snap.ask -is [pscustomobject]) { $hostVerb = 'ask-go'; $words = (@($Snap.ask.keys) -join ',') } }
        'ask-leave' { if ($Snap.ask -is [pscustomobject]) { $hostVerb = 'ask-leave'; $words = (@($Snap.ask.keys) -join ',') } }
        'reload' {
            $has = $false
            foreach ($r in @($Snap.reload)) { if ([string]$r.k -ceq $key) { $has = $true } }
            if ($has) { $hostVerb = 'reload-answer'; $words = "$key $arg" }
        }
        'archive' { if ($offered) { $hostVerb = 'archive'; $words = $key } }
        'delete' { if ($offered) { $hostVerb = 'delete'; $words = $key } }
        'skin' { if (-not $stale -and (Get-NvHas $Snap 'skins') -and (@($Snap.skins) -ccontains $arg)) { $hostVerb = 'skin'; $words = $arg } }
        'usage-ask' { if (-not $stale) { return 'refresh' } }
        'open' { if ($offered -and (Test-NvDeviceActsGrammar 'open' $key)) { return @{ here = 'open' } } }
        'card' { if ($listed -and (Test-NvDeviceActsGrammar 'card' $key)) { return @{ here = 'card' } } }
    }
    if ($null -eq $hostVerb -or -not (Test-NvDeviceActsGrammar $hostVerb $words)) { return $null }
    return "$hostVerb $words"
}

function Get-NvDeviceActsAnswer($In) {
    $accepted = New-Object System.Collections.Generic.List[long]
    $out = New-Object System.Collections.Generic.List[object]
    foreach ($spec in @($In.acts)) {
        $times = if (Get-NvHas $spec 'repeat') { [int]$spec.repeat } else { 1 }
        $step = if (Get-NvHas $spec 'step') { [long]$spec.step } else { 0 }
        for ($i = 0; $i -lt $times; $i++) {
            $ms = [long]$spec.ms + $i * $step
            $n = $spec.act.n
            if (-not ($n -is [int] -or $n -is [long])) { $out.Add([ordered]@{ line = $null; ack = $null }); continue }
            $n = [long]$n + $(if (Get-NvHas $spec 'repeat') { $i } else { 0 })
            if ([string]$spec.act.verb -ceq 'card-end') {
                $out.Add([ordered]@{ line = $null; ack = (Get-NvDeviceActsAck $n $true ''); here = 'card-end' })
                continue
            }
            # the window: acts less than 60,000 ms old
            $inside = New-Object System.Collections.Generic.List[long]
            foreach ($t in $accepted) { if (($ms - $t) -lt 60000) { $inside.Add($t) } }
            $accepted = $inside
            if ($accepted.Count -ge 30) {
                $out.Add([ordered]@{ line = $null; ack = (Get-NvDeviceActsAck $n $false 'Too many taps. Wait a moment.') })
                continue
            }
            $accepted.Add($ms)
            $line = Get-NvDeviceActsLine $In.snap $spec.act
            if ($null -eq $line) {
                $out.Add([ordered]@{ line = $null; ack = (Get-NvDeviceActsAck $n $false 'That list is out of date.') })
                continue
            }
            if ($line -is [hashtable]) {
                $out.Add([ordered]@{ line = $null; ack = (Get-NvDeviceActsAck $n $true ''); here = $line.here })
                continue
            }
            $stamp = [DateTimeOffset]::FromUnixTimeMilliseconds($ms).UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss.ffffff'Z'", [Globalization.CultureInfo]::InvariantCulture)
            $out.Add([ordered]@{ line = "$stamp $line`n"; ack = (Get-NvDeviceActsAck $n $true '') })
        }
    }
    return , $out.ToArray()
}

function New-NvDeviceActsSnap($Ask) {
    $rows = @(
        [ordered]@{ k = 's:ses1'; acts = @('read', 'snooze') }
        [ordered]@{ k = 's:ses2'; acts = @('unread', 'snooze') }
        [ordered]@{ k = 's:ses3'; acts = @('continue', 'read', 'snooze') }
        [ordered]@{ k = 's:ses4'; acts = @('dont', 'unread') }
        [ordered]@{ k = 'j:job1'; acts = @() }
        [ordered]@{ k = 's:ses5'; acts = @('unread', 'snooze', 'open', 'archive', 'delete') }
    )
    return [ordered]@{ rows = $rows; ask = $Ask; reload = @([ordered]@{ k = '4321:r1' }); skins = @('default', 'ink-2') }
}

function New-NvDeviceActsAct([int]$N, [string]$Verb, $Key, $Arg) {
    $a = [ordered]@{ t = 'act'; n = $N; verb = $Verb }
    if ($null -ne $Key) { $a['key'] = $Key }
    if ($null -ne $Arg) { $a['arg'] = $Arg }
    return $a
}

Register-NvVector -Name 'device-acts' -About 'The desk device''s act (docs/desk-device-spec.md 8.4), made by an independent reading of the spec''s table, since the PC''s side is Rust and the device''s is C: the snap last sent and the device''s acts in; for each, the line appended to overlay-cmd (a verb the snap offered, through the host''s grammar) or none, and the ack. Each verb offered, each snooze argument, the ask''s keys joined by commas, a reload''s key, a key with a line feed, archive, delete, skin, usage-ask, open, card and card-end, a stale snap, a verb not offered, an unknown verb, a message with no integer n, and the rate of 30 acts a minute.' -Cases {
    $ask = [ordered]@{ keys = @('a_ua', 'b_ub') }
    $snap = New-NvDeviceActsSnap $ask
    $one = { param($Name, $Snap, $Act, [long]$Ms = 1765843200123) [ordered]@{ name = $Name; input = [ordered]@{ snap = $Snap; acts = @([ordered]@{ ms = $Ms; act = $Act }) } } }
    & $one 'read: offered' $snap (New-NvDeviceActsAct 1 'read' 's:ses1' $null)
    & $one 'unread: offered' $snap (New-NvDeviceActsAct 2 'unread' 's:ses2' $null)
    & $one 'continue is the host''s auto-chip continue' $snap (New-NvDeviceActsAct 3 'continue' 's:ses3' $null)
    & $one 'dont is the host''s auto-chip dont' $snap (New-NvDeviceActsAct 4 'dont' 's:ses4' $null)
    & $one 'read with an argument ignores it' $snap (New-NvDeviceActsAct 5 'read' 's:ses1' '1h')
    [ordered]@{ name = 'snooze: each argument'; input = [ordered]@{ snap = $snap; acts = @(
                [ordered]@{ ms = 1000; act = (New-NvDeviceActsAct 1 'snooze' 's:ses1' '1h') }
                [ordered]@{ ms = 2000; act = (New-NvDeviceActsAct 2 'snooze' 's:ses1' '4h') }
                [ordered]@{ ms = 3000; act = (New-NvDeviceActsAct 3 'snooze' 's:ses2' 'tomorrow') }
            ) } }
    & $one 'snooze: 2h is outside the grammar' $snap (New-NvDeviceActsAct 6 'snooze' 's:ses1' '2h')
    & $one 'snooze: no argument' $snap (New-NvDeviceActsAct 7 'snooze' 's:ses1' $null)
    & $one 'snooze: a row that does not offer it' $snap (New-NvDeviceActsAct 8 'snooze' 's:ses4' '1h')
    [ordered]@{ name = 'ask: go and leave name the ask''s keys joined by commas'; input = [ordered]@{ snap = $snap; acts = @(
                [ordered]@{ ms = 1000; act = (New-NvDeviceActsAct 1 'ask-go' $null $null) }
                [ordered]@{ ms = 2000; act = (New-NvDeviceActsAct 2 'ask-leave' $null $null) }
            ) } }
    & $one 'ask: go with no ask' (New-NvDeviceActsSnap $null) (New-NvDeviceActsAct 9 'ask-go' $null $null)
    & $one 'ask: a key outside the grammar' (New-NvDeviceActsSnap ([ordered]@{ keys = @('a_ua', 'b ub') })) (New-NvDeviceActsAct 10 'ask-go' $null $null)
    [ordered]@{ name = 'reload: reload and later'; input = [ordered]@{ snap = $snap; acts = @(
                [ordered]@{ ms = 1000; act = (New-NvDeviceActsAct 1 'reload' '4321:r1' 'reload') }
                [ordered]@{ ms = 2000; act = (New-NvDeviceActsAct 2 'reload' '4321:r1' 'later') }
            ) } }
    & $one 'reload: another answer' $snap (New-NvDeviceActsAct 11 'reload' '4321:r1' 'never')
    & $one 'reload: a key that is not in the list' $snap (New-NvDeviceActsAct 12 'reload' '9999:r9' 'later')
    $lf = New-NvDeviceActsSnap $null
    $lf.rows = @([ordered]@{ k = "s:bad`nkey"; acts = @('read') })
    & $one 'a key with a line feed that the snap offered' $lf (New-NvDeviceActsAct 13 'read' "s:bad`nkey" $null)
    & $one 'a verb the row does not offer' $snap (New-NvDeviceActsAct 14 'unread' 's:ses1' $null)
    & $one 'a row the snap did not list' $snap (New-NvDeviceActsAct 15 'read' 's:other' $null)
    & $one 'an unknown verb' $snap (New-NvDeviceActsAct 16 'rename' 's:ses1' $null)
    # --- archive, delete
    & $one 'archive: offered' $snap (New-NvDeviceActsAct 20 'archive' 's:ses5' $null)
    & $one 'delete: offered' $snap (New-NvDeviceActsAct 21 'delete' 's:ses5' $null)
    & $one 'archive: a row that does not offer it' $snap (New-NvDeviceActsAct 22 'archive' 's:ses1' $null)
    & $one 'delete: a row that does not offer it' $snap (New-NvDeviceActsAct 23 'delete' 'j:job1' $null)
    $bad = New-NvDeviceActsSnap $null
    $bad.rows = @([ordered]@{ k = 's:bad key'; acts = @('open', 'archive', 'delete') })
    [ordered]@{ name = 'a key outside the grammar that the snap offered: archive, delete, open, card'; input = [ordered]@{ snap = $bad; acts = @(
                [ordered]@{ ms = 1000; act = (New-NvDeviceActsAct 1 'archive' 's:bad key' $null) }
                [ordered]@{ ms = 2000; act = (New-NvDeviceActsAct 2 'delete' 's:bad key' $null) }
                [ordered]@{ ms = 3000; act = (New-NvDeviceActsAct 3 'open' 's:bad key' $null) }
                [ordered]@{ ms = 4000; act = (New-NvDeviceActsAct 4 'card' 's:bad key' $null) }
            ) } }
    # --- skin, usage-ask
    $old = New-NvDeviceActsSnap $null
    $old['stale'] = $true
    $old.rows = @()
    $old.reload = @()
    $fresh = New-NvDeviceActsSnap $null
    $fresh['stale'] = $false
    & $one 'skin: a listed id' $snap (New-NvDeviceActsAct 24 'skin' $null 'ink-2')
    & $one 'skin: stale false, a key ignored' $fresh (New-NvDeviceActsAct 25 'skin' 's:ses1' 'default')
    & $one 'skin: an id the cfg did not list' $snap (New-NvDeviceActsAct 26 'skin' $null 'ink-3')
    & $one 'skin: no argument' $snap (New-NvDeviceActsAct 27 'skin' $null $null)
    $none = New-NvDeviceActsSnap $null
    $none.Remove('skins')
    & $one 'skin: a cfg with no skins' $none (New-NvDeviceActsAct 28 'skin' $null 'default')
    $odd = New-NvDeviceActsSnap $null
    $odd.skins = @('two words')
    & $one 'skin: a listed id outside the grammar' $odd (New-NvDeviceActsAct 29 'skin' $null 'two words')
    & $one 'skin: a stale snap' $old (New-NvDeviceActsAct 30 'skin' $null 'ink-2')
    & $one 'usage-ask: the line is the bare word refresh' $snap (New-NvDeviceActsAct 31 'usage-ask' $null $null)
    & $one 'usage-ask: a stale snap' $old (New-NvDeviceActsAct 32 'usage-ask' $null $null)
    # --- what the link does itself
    & $one 'open: offered' $snap (New-NvDeviceActsAct 33 'open' 's:ses5' $null)
    & $one 'open: a row that does not offer it' $snap (New-NvDeviceActsAct 34 'open' 's:ses1' $null)
    & $one 'open: a stale snap has no rows' $old (New-NvDeviceActsAct 35 'open' 's:ses5' $null)
    & $one 'card: a listed row' $snap (New-NvDeviceActsAct 36 'card' 's:ses1' $null)
    & $one 'card: a row with no acts' $snap (New-NvDeviceActsAct 37 'card' 'j:job1' $null)
    & $one 'card: a row the snap did not list' $snap (New-NvDeviceActsAct 38 'card' 's:other' $null)
    & $one 'card: a stale snap has no rows' $old (New-NvDeviceActsAct 39 'card' 's:ses1' $null)
    & $one 'card-end: taken' $snap (New-NvDeviceActsAct 40 'card-end' $null $null)
    & $one 'card-end: a stale snap' $old (New-NvDeviceActsAct 41 'card-end' $null $null)
    [ordered]@{ name = 'rate: card-end is taken past the limit'; input = [ordered]@{ snap = $snap; acts = @(
                [ordered]@{ ms = 0; repeat = 30; step = 100; act = (New-NvDeviceActsAct 1 'card' 's:ses1' $null) }
                [ordered]@{ ms = 3100; act = (New-NvDeviceActsAct 100 'open' 's:ses5' $null) }
                [ordered]@{ ms = 3200; act = (New-NvDeviceActsAct 101 'card-end' $null $null) }
                [ordered]@{ ms = 3300; act = (New-NvDeviceActsAct 102 'card' 's:ses1' $null) }
            ) } }
    [ordered]@{ name = 'rate: card-end is not counted'; input = [ordered]@{ snap = $snap; acts = @(
                [ordered]@{ ms = 0; repeat = 40; step = 10; act = (New-NvDeviceActsAct 1 'card-end' $null $null) }
                [ordered]@{ ms = 1000; repeat = 31; step = 10; act = (New-NvDeviceActsAct 100 'read' 's:ses1' $null) }
            ) } }
    [ordered]@{ name = 'no integer n is ignored'; input = [ordered]@{ snap = $snap; acts = @(
                [ordered]@{ ms = 1000; act = [ordered]@{ t = 'act'; verb = 'read'; key = 's:ses1' } }
                [ordered]@{ ms = 2000; act = [ordered]@{ t = 'act'; n = '1'; verb = 'read'; key = 's:ses1' } }
                [ordered]@{ ms = 3000; act = [ordered]@{ t = 'act'; n = 1.5; verb = 'read'; key = 's:ses1' } }
                [ordered]@{ ms = 4000; act = (New-NvDeviceActsAct 1 'read' 's:ses1' $null) }
            ) } }
    [ordered]@{ name = 'rate: 30 in 58 s, the 31st refused, one more a minute after the first'; input = [ordered]@{ snap = $snap; acts = @(
                [ordered]@{ ms = 0; repeat = 30; step = 2000; act = (New-NvDeviceActsAct 1 'read' 's:ses1' $null) }
                [ordered]@{ ms = 59000; act = (New-NvDeviceActsAct 100 'read' 's:ses1' $null) }
                [ordered]@{ ms = 60001; act = (New-NvDeviceActsAct 101 'read' 's:ses1' $null) }
                [ordered]@{ ms = 60002; act = (New-NvDeviceActsAct 102 'read' 's:ses1' $null) }
            ) } }
    [ordered]@{ name = 'rate: refused acts count too'; input = [ordered]@{ snap = $snap; acts = @(
                [ordered]@{ ms = 0; repeat = 30; step = 100; act = (New-NvDeviceActsAct 1 'delete' 's:ses1' $null) }
                [ordered]@{ ms = 3100; act = (New-NvDeviceActsAct 100 'read' 's:ses1' $null) }
            ) } }
} -Expect {
    param($In, $Name)
    return , (Get-NvDeviceActsAnswer $In)
}
