# tests/vectors/overlay-registry.ps1: native/vectors/overlay-registry.json,
# what runs as the overlay's pass sees it - the Rust collector's registry
# area (native/overlay/collect/src/registry.rs). Three kinds of case:
#
# - read: Read-ChatqSessionRegistry over a sessions folder, pass by pass
#   with one cache: each pass writes, rewrites or deletes files (bytes, write
#   time, Hidden/System), then answers the entries - every field, raw ones as
#   read (a pwsh 7 [datetime] as {date: 'o'}) - or error where it threw, and
#   the file names the cache keeps.
# - alive: Test-ChatqSessionAlive of the one entry a registry file makes,
#   over a pid-keyed table of one fake process (its StartTime a FILETIME in
#   the case's zone, or a getter that throws), {SELF} in the file being this
#   machine's name.
# - whatruns: Invoke-ChatOverlayCycle's own "what runs" block and its $held
#   loop, cut from the function's text and run pass by pass on one context:
#   the alive seam a pid set, or none and Get-Process answering the case's
#   processes. Each pass answers whether it threw, whether liveness was
#   refreshed, and $entries, $alive, $live and $order as pids, $held sorted.

$script:NvOverlayRegistryT0 = 638900000000000000

function Get-NvOverlayRegistryFt([string]$At, [long]$Plus = 0) {
    # an instant's FILETIME (UTC ticks since 1601), and so many ticks on
    return ([DateTimeOffset]::Parse($At, $script:NvInv).UtcTicks - 504911232000000000 + $Plus)
}

function Get-NvOverlayRegistryMs([string]$At, [long]$Plus = 0) {
    return ([DateTimeOffset]::Parse($At, $script:NvInv).ToUnixTimeMilliseconds() + $Plus)
}

function New-NvOverlayRegistryFile([string]$Name, $Fields, [long]$Ticks, $Extra) {
    # one file op: the JSON text of $Fields (or $Fields itself when a string)
    $op = [ordered]@{ name = $Name }
    if ($Fields -is [string]) { $op['text'] = $Fields } else { $op['text'] = (ConvertTo-NvJson $Fields -Compress) }
    $op['ticks'] = $Ticks
    if ($Extra) { foreach ($k in $Extra.Keys) { $op[$k] = $Extra[$k] } }
    return $op
}

function Set-NvOverlayRegistryFiles([string]$Dir, $Files) {
    foreach ($f in @($Files)) {
        if (-not $f) { continue }
        $p = Join-Path $Dir ([string]$f.name)
        if ((Get-NvHas $f 'delete') -and $f.delete) { Remove-Item -LiteralPath $p -Force; continue }
        if (Test-Path -LiteralPath $p) { [IO.File]::SetAttributes($p, [IO.FileAttributes]::Normal) }
        # assigned, not an if's output: an empty array would come out $null
        if (Get-NvHas $f 'hex') { $bytes = ConvertFrom-NvHex ([string]$f.hex) } else { $bytes = $script:NvUtf8.GetBytes([string]$f.text) }
        [IO.File]::WriteAllBytes($p, $bytes)
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::new([long]$f.ticks, [DateTimeKind]::Utc))
        $attr = 0
        if ((Get-NvHas $f 'hidden') -and $f.hidden) { $attr = $attr -bor [int][IO.FileAttributes]::Hidden }
        if ((Get-NvHas $f 'system') -and $f.system) { $attr = $attr -bor [int][IO.FileAttributes]::System }
        if ($attr) { [IO.File]::SetAttributes($p, [IO.FileAttributes]$attr) }
    }
}

function ConvertTo-NvOverlayRegistryRaw($V) {
    # a raw field as read: pwsh 7's [datetime] as its 'o' text
    if ($V -is [datetime]) { return [ordered]@{ date = $V.ToString('o', $script:NvInv) } }
    if ($V -is [array]) { return , $V }
    return $V
}

function ConvertTo-NvOverlayRegistryEntry($E) {
    $r = [ordered]@{}
    foreach ($k in 'Pid', 'SessionId', 'Cwd', 'Status', 'WaitingFor', 'Name', 'Kind', 'ProcStart', 'StartedAt', 'UpdatedAt', 'StatusUpdatedAt', 'PidDomain', 'Entrypoint', 'Version') {
        $n = $k.Substring(0, 1).ToLowerInvariant() + $k.Substring(1)
        $r[$n] = ConvertTo-NvOverlayRegistryRaw $E.$k
    }
    # there only for a status word not known
    if ($E.PSObject.Properties['StatusWord']) { $r['statusWord'] = $E.StatusWord }
    return $r
}

function New-NvOverlayRegistryProc($Spec) {
    # a Get-Process object: Id, ProcessName, and StartTime a getter from the
    # FILETIME, in the zone in force - or one that throws, as an elevated or
    # other user's process does
    $o = [pscustomobject]@{ Id = [int]$Spec.pid; ProcessName = [string]$Spec.name }
    $sb = if ([string]$Spec.start -eq 'throws') { { throw 'Access is denied' } } else { [scriptblock]::Create("[datetime]::FromFileTime($([long]$Spec.start))") }
    $o | Add-Member -MemberType ScriptProperty -Name StartTime -Value $sb
    return $o
}

function Get-NvOverlayRegistryBlock {
    # the cycle's "what runs" block and its $held loop, as the function has them
    $text = (Get-Command Invoke-ChatOverlayCycle).Definition
    $a = [regex]::Match($text, '(?s)\$entries = @\(\)\s*\r?\n.*?Descending = \$true \}\)')
    $b = [regex]::Match($text, '(?s)\$held = @\{\}\s*\r?\n\s*foreach \(\$e in \$entries\) \{.*?\$held\[\$sid\] = \$true \}\s*\r?\n\s*\}')
    if (-not $a.Success -or -not $b.Success) { throw 'the what-runs block of Invoke-ChatOverlayCycle is not where this generator looks' }
    return [scriptblock]::Create($a.Value + "`n" + $b.Value)
}

function Get-NvOverlayRegistryPids($List) {
    return , @(@($List) | Where-Object { $_ } | ForEach-Object { [int]$_.Pid })
}

Register-NvVector -Name 'overlay-registry' -About "What runs, as the overlay's pass reads it: Read-ChatqSessionRegistry pass by pass over one cache (entries with every field, or error; the files the cache keeps), Test-ChatqSessionAlive of one entry over a fake process, and Invoke-ChatOverlayCycle's what-runs block and held loop pass by pass (refresh, entries, alive, live, order, held)" -Cases {
    $t = $script:NvOverlayRegistryT0
    $at = '2026-10-15T03:00:00Z'
    $ms = Get-NvOverlayRegistryMs $at
    $ft = Get-NvOverlayRegistryFt $at
    $full = [ordered]@{ pid = 123; sessionId = 'sid-1'; cwd = 'D:\work\proj'; status = 'busy'; waitingFor = $null; name = 'my chat'; kind = 'interactive'
        procStart = [string]$ft; startedAt = $ms; updatedAt = ($ms + 5000); statusUpdatedAt = ($ms + 4000); pidDomain = 'win32:HOST'; entrypoint = 'claude-vscode'; version = '2.1.283'
        messagingSocketPath = '\\.\pipe\claude-123'; extra = 'x' }
    $read = { param($n, $passes) [ordered]@{ name = "read $n"; input = [ordered]@{ kind = 'read'; passes = @($passes) } } }
    $pass = { param($files) [ordered]@{ files = @($files) } }
    $f = { param($name, $fields, [long]$ticks, $extra) New-NvOverlayRegistryFile $name $fields $ticks $extra }

    # --- read ----------------------------------------------------------------
    & $read 'every field, the rest left' @(& $pass @((& $f '123.json' $full ($t + 1))))
    & $read 'only <digits>.json' @(& $pass @(
            (& $f '12.0f3a.key' '{"pid":12,"sessionId":"key"}' ($t + 1)),
            (& $f '12a.json' '{"pid":13,"sessionId":"a"}' ($t + 2)),
            (& $f 'x.json' '{"pid":14,"sessionId":"x"}' ($t + 3)),
            (& $f '15.JSON' '{"pid":15,"sessionId":"upper"}' ($t + 4)),
            (& $f '17.json.bak' '{"pid":17,"sessionId":"bak"}' ($t + 6)),
            (& $f '18.json' '{"pid":18,"sessionId":"plain"}' ($t + 7)),
            (& $f '1.json' '{"pid":1,"sessionId":"one"}' ($t + 8)),
            (& $f '100.json' '{"pid":100,"sessionId":"hundred"}' ($t + 9))))
    # alone: pwsh 7's Get-ChildItem sorts a folder by the culture, which
    # ranks other digits by their value; for ASCII digits that is the file
    # system's own order
    & $read 'other digits are digits' @(& $pass @((& $f (U '\u0661\u0666.json') '{"pid":16,"sessionId":"arabic digits"}' ($t + 5))))
    # .NET's \d tests one UTF-16 unit, so a digit past the BMP is none
    & $read 'digits past the BMP are not digits' @(& $pass @((& $f (U '\ud835\udfcf.json') '{"pid":19,"sessionId":"bold one"}' ($t + 5))))
    & $read 'hidden and system files are not listed' @(& $pass @(
            (& $f '21.json' '{"pid":21,"sessionId":"h"}' ($t + 1) ([ordered]@{ hidden = $true })),
            (& $f '22.json' '{"pid":22,"sessionId":"s"}' ($t + 2) ([ordered]@{ system = $true })),
            (& $f '23.json' '{"pid":23,"sessionId":"n"}' ($t + 3))))
    & $read 'encodings' @(& $pass @(
            ([ordered]@{ name = '31.json'; hex = (ConvertTo-NvHex ([byte[]](@(0xEF, 0xBB, 0xBF) + $script:NvUtf8.GetBytes('{"pid":31,"name":"bom"}')))); ticks = ($t + 1) }),
            ([ordered]@{ name = '32.json'; hex = (ConvertTo-NvHex ([byte[]](@(0xFF, 0xFE) + [Text.Encoding]::Unicode.GetBytes('{"pid":32,"name":"utf-16"}')))); ticks = ($t + 2) }),
            ([ordered]@{ name = '33.json'; hex = (ConvertTo-NvHex ([byte[]]($script:NvUtf8.GetBytes('{"pid":33,"name":"a') + @(0xFF) + $script:NvUtf8.GetBytes('b"}')))); ticks = ($t + 3) }),
            (& $f '34.json' '' ($t + 4)),
            (& $f '35.json' '{"pid":35,' ($t + 5)),
            (& $f '36.json' ('{"pid":36,"name":"' + '\u00e9\uD55C' + '"}') ($t + 6))))
    & $read 'a bad rewrite keeps the last good copy' @(
        (& $pass @((& $f '41.json' '{"pid":41,"sessionId":"good","status":"idle"}' ($t + 1)))),
        (& $pass @((& $f '41.json' '{"pid":41,"sessionId":"good","sta' ($t + 2)))),
        (& $pass @((& $f '41.json' '{"pid":41,"sessionId":"good","st' ($t + 3)))),
        (& $pass @((& $f '41.json' '{"pid":41,"sessionId":"good","status":"busy"}' ($t + 4)))))
    & $read 'a file with the same length and time is not read again' @(
        (& $pass @((& $f '42.json' '{"pid":42,"status":"idle"}' ($t + 1)))),
        (& $pass @((& $f '42.json' '{"pid":42,"status":"busy"}' ($t + 1)))),
        (& $pass @((& $f '42.json' '{"pid":42,"status":"busy"}' ($t + 2)))))
    & $read 'pids that are skipped or kept' @(& $pass @(
            (& $f '51.json' '{"pid":0,"sessionId":"zero"}' ($t + 1)),
            (& $f '52.json' '{"pid":"0","sessionId":"string zero"}' ($t + 2)),
            (& $f '53.json' '{"pid":"12","sessionId":"string"}' ($t + 3)),
            (& $f '54.json' '{"pid":12.5,"sessionId":"half even down"}' ($t + 4)),
            (& $f '55.json' '{"pid":13.5,"sessionId":"half even up"}' ($t + 5)),
            (& $f '56.json' '{"sessionId":"no pid"}' ($t + 6)),
            (& $f '57.json' '{"pid":false,"sessionId":"false"}' ($t + 7)),
            (& $f '58.json' '{"pid":true,"sessionId":"true"}' ($t + 8)),
            (& $f '59.json' '{"pid":[],"sessionId":"empty list"}' ($t + 9)),
            (& $f '60.json' '{"pid":[0],"sessionId":"list of zero"}' ($t + 10)),
            (& $f '61.json' '{"pid":"","sessionId":"empty"}' ($t + 11)),
            (& $f '62.json' '{"PID":62,"sessionid":"names in another case","CWD":"C:\\x"}' ($t + 12)),
            (& $f '63.json' '{"pid":" 63 ","sessionId":"spaced"}' ($t + 13)),
            (& $f '64.json' '{"pid":null,"sessionId":"null"}' ($t + 14)),
            (& $f '65.json' '0' ($t + 15)),
            (& $f '66.json' '"text"' ($t + 16)),
            (& $f '67.json' 'null' ($t + 17)),
            (& $f '68.json' '{}' ($t + 18)),
            (& $f '69.json' '{"pid":-5,"sessionId":"negative"}' ($t + 19))))
    foreach ($bad in @(@('a word', '"abc"'), @('a list of two', '[1,2]'), @('past an int', '3000000000'), @('an exponent past an int', '3e9'), @('an object', '{"a":1}'), @('a list of one', '[7]'))) {
        & $read "a pid that does not cast throws it all away: $($bad[0])" @(& $pass @(
                (& $f '71.json' '{"pid":71,"sessionId":"before"}' ($t + 1)),
                (& $f '72.json' ('{"pid":' + $bad[1] + ',"sessionId":"bad"}') ($t + 2)),
                (& $f '73.json' '{"pid":73,"sessionId":"after"}' ($t + 3))))
    }
    & $read 'a top-level list' @(& $pass @(
            (& $f '81.json' '[{"pid":81,"sessionId":"one item","status":"busy"}]' ($t + 1)),
            (& $f '82.json' '[5,{"pid":82,"sessionId":"a scalar beside"}]' ($t + 2)),
            (& $f '83.json' '[]' ($t + 3)),
            (& $f '84.json' '[[{"pid":84,"sessionId":"nested"}]]' ($t + 4)),
            (& $f '85.json' '[{"other":1}]' ($t + 5))))
    foreach ($bad in @(@('two pids', '[{"pid":84},{"pid":85}]'), @('a pid and none', '[{"pid":86},{"other":1}]'), @('no pids', '[{"other":1},{"other":2}]'))) {
        & $read "a top-level list throws: $($bad[0])" @(& $pass @((& $f '86.json' $bad[1] ($t + 1))))
    }
    & $read 'names twice' @(& $pass @(
            (& $f '91.json' '{"pid":91,"sessionId":"a","SessionId":"b"}' ($t + 1)),
            (& $f '92.json' '{"pid":92,"sessionId":"a","sessionId":"b"}' ($t + 2))))
    & $read 'values of every kind' @(& $pass @(
            (& $f '93.json' ('{"pid":93,"sessionId":"s","waitingFor":{"tool":"Bash","n":2},"procStart":134346197461820071,"startedAt":"1760497200000","updatedAt":1760497200000.5,"statusUpdatedAt":1500.25,"name":7,"kind":null,"cwd":true,"version":[1,2],"status":"WAITING"}') ($t + 1)),
            (& $f '94.json' ('{"pid":94,"sessionId":"t","waitingFor":"a question","startedAt":-1,"updatedAt":0,"statusUpdatedAt":"","entrypoint":"sdk-ts","pidDomain":"darwin:mac"}') ($t + 2))))
    & $read 'status words' @(& $pass @(
            (& $f '96.json' '{"pid":96,"sessionId":"shell","status":"shell","version":"2.1.358"}' ($t + 1)),
            (& $f '97.json' '{"pid":97,"sessionId":"new","status":"compacting","version":"2.1.400"}' ($t + 2)),
            (& $f '98.json' '{"pid":98,"sessionId":"case","status":"Busy"}' ($t + 3)),
            (& $f '99.json' '{"pid":99,"sessionId":"empty","status":""}' ($t + 4)),
            (& $f '100.json' '{"pid":100,"sessionId":"number","status":5}' ($t + 5))))
    & $read 'ISO stamps' @(& $pass @(
            (& $f '95.json' ('{"pid":95,"sessionId":"iso","name":"2026-10-15T03:00:00Z","cwd":"2026-10-15T03:00:00","startedAt":"2026-10-15T03:00:00.123Z","updatedAt":"2026-10-15T12:00:00+09:00","procStart":"2026-10-15T03:00:00","statusUpdatedAt":"/Date(1760497200000)/"}') ($t + 1))))
    $s = { param($status, $sua, $sid) ConvertTo-NvJson ([ordered]@{ pid = 101; sessionId = $(if ($sid) { $sid } else { 'one' }); status = $status; statusUpdatedAt = $sua }) -Compress }
    & $read 'statusUpdatedAt carries while the status holds' @(
        (& $pass @((& $f '101.json' (& $s 'busy' 100) ($t + 1)))),
        (& $pass @((& $f '101.json' (& $s 'busy' 200) ($t + 2)))),
        (& $pass @((& $f '101.json' (& $s 'Busy' 300) ($t + 3)))),
        (& $pass @((& $f '101.json' (& $s 'idle' 400) ($t + 4)))),
        (& $pass @((& $f '101.json' (& $s 'idle' 500 'ONE') ($t + 5)))),
        (& $pass @((& $f '101.json' (& $s 'idle' 600 'two') ($t + 6)))),
        (& $pass @((& $f '101.json' (& $s 'idle' 0 'two') ($t + 7)))),
        (& $pass @((& $f '101.json' (& $s 'idle' 800 'two') ($t + 8)))),
        (& $pass @((& $f '101.json' '{"pid":101,"sessionId":"two","status":"idle"}' ($t + 9)))),
        (& $pass @((& $f '101.json' (& $s 'idle' 1000 'two') ($t + 10)))))
    & $read 'a file deleted and back carries nothing' @(
        (& $pass @((& $f '111.json' (& $s 'busy' 100) ($t + 1)))),
        (& $pass @([ordered]@{ name = '111.json'; delete = $true })),
        (& $pass @((& $f '111.json' (& $s 'busy' 300) ($t + 3)))))
    & $read 'a pass that throws prunes nothing' @(
        (& $pass @((& $f '121.json' '{"pid":121,"sessionId":"a"}' ($t + 1)), (& $f '122.json' '{"pid":122,"sessionId":"b"}' ($t + 2)))),
        (& $pass @([ordered]@{ name = '122.json'; delete = $true }, (& $f '123.json' '{"pid":"abc","sessionId":"c"}' ($t + 3)))),
        (& $pass @((& $f '123.json' '{"pid":123,"sessionId":"c"}' ($t + 4)))))

    # --- alive ---------------------------------------------------------------
    $utc = [ordered]@{ zone = 'UTC'; offsets = [ordered]@{ before = 0; after = 0; at = $null } }
    $pst = [ordered]@{ zone = 'Pacific Standard Time'; offsets = [ordered]@{ before = -420; after = -480; at = '2026-11-01T09:00:00Z' } }
    $alive = {
        param($n, $fields, $proc, $z)
        if (-not $z) { $z = $utc }
        $in = [ordered]@{ kind = 'alive'; zone = $z.zone; offsets = $z.offsets; file = $(if ($fields -is [string]) { $fields } else { ConvertTo-NvJson $fields -Compress }); proc = $proc }
        [ordered]@{ name = "alive $n"; input = $in }
    }
    $e = { param($extra) $o = [ordered]@{ pid = 4321; sessionId = 's' }; if ($extra) { foreach ($k in $extra.Keys) { $o[$k] = $extra[$k] } }; $o }
    $p = { param($start, $name, $procPid) [ordered]@{ pid = $(if ($procPid) { $procPid } else { 4321 }); name = $(if ($name) { $name } else { 'claude' }); start = $start } }
    foreach ($d in @(0, 29999999, -29999999, 30000000, -30000000, 30000001, -30000001)) {
        & $alive "procStart off by $d ticks" (& $e ([ordered]@{ procStart = [string]($ft + $d) })) (& $p $ft)
    }
    & $alive 'procStart of 16 digits says nothing' (& $e ([ordered]@{ procStart = '1234567890123456' })) (& $p $ft)
    & $alive 'procStart of 17 digits far off' (& $e ([ordered]@{ procStart = '10000000000000000' })) (& $p $ft)
    & $alive 'procStart past a long passes' (& $e ([ordered]@{ procStart = '99999999999999999999' })) (& $p $ft)
    & $alive 'procStart in Arabic digits passes' (& $e ([ordered]@{ procStart = (U ('\u0661' * 17)) })) (& $p $ft)
    & $alive 'procStart as a double says nothing' (& $e ([ordered]@{ procStart = '1.3E+17' })) (& $p $ft)
    & $alive 'procStart as a macOS date says nothing' (& $e ([ordered]@{ procStart = '2026-10-15T03:00:00.000Z' })) (& $p ($ft + 36000000000))
    & $alive 'procStart as a number, an hour off' '{"pid":4321,"sessionId":"s","procStart":134346197461820071}' (& $p (134346197461820071 + 36000000000))
    & $alive 'procStart as a number, equal' '{"pid":4321,"sessionId":"s","procStart":134346197461820071}' (& $p 134346197461820071)
    & $alive 'procStart with a final LF, off' ('{"pid":4321,"sessionId":"s","procStart":"' + ($ft + 40000000) + '\n"}') (& $p $ft)
    & $alive 'procStart with a final CR, off' ('{"pid":4321,"sessionId":"s","procStart":"' + ($ft + 40000000) + '\r"}') (& $p $ft)
    foreach ($d in @(@('9.999 s', 99990000), @('10 s', 100000000), @('10.0001 s', 100001000), @('an hour before', -36000000000))) {
        & $alive "started $($d[0]) after startedAt" (& $e ([ordered]@{ startedAt = $ms })) (& $p ($ft + $d[1]))
    }
    $late = & $p ($ft + 36000000000)
    & $alive 'startedAt 0 says nothing' (& $e ([ordered]@{ startedAt = 0 })) $late
    & $alive 'startedAt empty says nothing' (& $e ([ordered]@{ startedAt = '' })) $late
    # [int64]'  ': 0 (1970) on pwsh 7, a throw (the catch) on 5.1
    & $alive 'startedAt as white space' (& $e ([ordered]@{ startedAt = '  ' })) $late
    & $alive 'startedAt as a string of ms' (& $e ([ordered]@{ startedAt = [string]$ms })) $late
    & $alive 'startedAt past a date passes' (& $e ([ordered]@{ startedAt = 300000000000000 })) $late
    & $alive 'startedAt as a word passes' (& $e ([ordered]@{ startedAt = 'soon' })) $late
    & $alive 'startedAt true is 1970' (& $e ([ordered]@{ startedAt = $true })) $late
    & $alive 'startedAt as an ISO stamp passes' (& $e ([ordered]@{ startedAt = '2026-10-15T03:00:00Z' })) $late
    & $alive 'startedAt as a fraction' ('{"pid":4321,"sessionId":"s","startedAt":' + $ms + '.5}') (& $p ($ft + 100005000))
    & $alive 'no startedAt' (& $e $null) $late
    & $alive 'a start that cannot be read passes both' (& $e ([ordered]@{ procStart = '10000000000000000'; startedAt = 1 })) (& $p 'throws')
    foreach ($dm in @(@('this machine', 'win32:{SELF}'), @('this machine in another case', 'WIN32:{self}'), @('another machine', 'win32:ELSEWHERE'),
            @('no machine', 'win32:'), @('this machine and a final LF', "win32:{SELF}`n"), @('another and a final LF', "win32:ELSEWHERE`n"),
            @('this machine and two LFs', "win32:{SELF}`n`n"), @('darwin', 'darwin:mac'), @('empty', ''))) {
        & $alive "pidDomain $($dm[0])" (& $e ([ordered]@{ pidDomain = $dm[1] })) (& $p $ft)
    }
    foreach ($nm in 'claude', 'Claude', 'CLAUDE-dev', 'node', 'nodejs', 'xnode', 'Code', 'cla') {
        & $alive "a process named $nm" (& $e $null) (& $p $ft $nm)
    }
    & $alive 'no process' (& $e $null) $null
    & $alive 'a process of another pid' (& $e $null) (& $p $ft 'claude' 999)
    & $alive 'pid 0' '{"pid":"0","sessionId":"s"}' (& $p $ft 'claude' 0)
    & $alive 'Pacific: started 3 s before startedAt, across the fall-back' (& $e ([ordered]@{ startedAt = (Get-NvOverlayRegistryMs '2026-11-01T09:00:01Z') })) (& $p (Get-NvOverlayRegistryFt '2026-11-01T08:59:58Z')) $pst
    & $alive 'UTC: the same' (& $e ([ordered]@{ startedAt = (Get-NvOverlayRegistryMs '2026-11-01T09:00:01Z') })) (& $p (Get-NvOverlayRegistryFt '2026-11-01T08:59:58Z'))
    & $alive 'Pacific: started 7 s after startedAt, across the fall-back' (& $e ([ordered]@{ startedAt = (Get-NvOverlayRegistryMs '2026-11-01T08:59:58Z') })) (& $p (Get-NvOverlayRegistryFt '2026-11-01T09:00:05Z')) $pst
    $seamIn = [ordered]@{ kind = 'alive'; zone = 'UTC'; offsets = $utc.offsets; file = '{"pid":"0","sessionId":"s"}'; proc = $null; seam = $true }
    [ordered]@{ name = 'alive the seam answers first, pid 0 too'; input = $seamIn }

    # --- whatruns ------------------------------------------------------------
    $wr = {
        param($n, $passes, $procs, $z)
        if (-not $z) { $z = $utc }
        [ordered]@{ name = "whatruns $n"; input = [ordered]@{ kind = 'whatruns'; zone = $z.zone; offsets = $z.offsets; procs = @($procs); passes = @($passes) } }
    }
    $wp = { param($now, $files, $aliveSet) $o = [ordered]@{ now = $now; files = @($files) }; if ($null -ne $aliveSet) { $o['alive'] = @($aliveSet) }; $o }
    $reg = {
        param([int]$id, $sid, $kind, $ep, $status, $upd, [long]$ticks)
        $o = [ordered]@{ pid = $id; sessionId = $sid; status = $status }
        if ($null -ne $kind) { $o['kind'] = $kind }
        if ($null -ne $ep) { $o['entrypoint'] = $ep }
        if ($null -ne $upd) { $o['updatedAt'] = $upd }
        New-NvOverlayRegistryFile "$id.json" $o $ticks $null
    }
    $all = @(
        (& $reg 101 's1' 'interactive' 'claude-vscode' 'idle' 100 ($t + 1)),
        (& $reg 102 's2' 'Interactive' 'CLAUDE-VSCODE' 'waiting' 50 ($t + 2)),
        (& $reg 103 's3' 'print' 'sdk-cli' 'busy' 70 ($t + 3)),
        (& $reg 104 's4' '' '' 'idle' '5000' ($t + 4)),
        (& $reg 105 's5' 'interactive' 'SDK-CLI' 'idle' 'abc' ($t + 5)),
        (& $reg 106 's6' 'interactive' 'cli' 'idle' $null ($t + 6)),
        (& $reg 107 '' 'interactive' 'cli' 'idle' 1 ($t + 7)),
        (& $reg 108 's7' 'interactive' 'cli' 'busy' 1 ($t + 8)),
        (& $reg 109 's1' 'interactive' 'claude-vscode' 'Busy' 10 ($t + 9)),
        (& $reg 110 's8' $null $null 'idle' -3 ($t + 10)))
    & $wr 'alive, live, order and held' @(& $wp '2026-10-15T03:00:00Z' $all @(101, 102, 103, 104, 105, 106, 107, 109, 110))
    & $wr 'ties keep the registry order' @(& $wp '2026-10-15T03:00:00Z' @(
            (& $reg 201 'a' $null $null 'idle' 5 ($t + 1)), (& $reg 202 'b' $null $null 'idle' 5 ($t + 2)),
            (& $reg 203 'c' $null $null 'busy' 5 ($t + 3)), (& $reg 204 'd' $null $null 'idle' 5 ($t + 4)),
            (& $reg 205 'e' $null $null 'waiting' 5 ($t + 5)), (& $reg 206 'f' $null $null 'idle' 0 ($t + 6)),
            (& $reg 207 'g' $null $null 'idle' $null ($t + 7))) @(201, 202, 203, 204, 205, 206, 207))
    & $wr 'liveness every 10 s, or when the set moves' @(
        (& $wp '2026-10-15T03:00:00Z' @((& $reg 301 'a' $null $null 'idle' 1 ($t + 1)), (& $reg 302 'b' $null $null 'idle' 2 ($t + 2))) @(301)),
        (& $wp '2026-10-15T03:00:09.999Z' @() @(301, 302)),
        (& $wp '2026-10-15T03:00:10Z' @() @(301, 302)),
        (& $wp '2026-10-15T03:00:12Z' @((& $reg 303 'c' $null $null 'idle' 3 ($t + 3))) @(301, 302, 303)),
        (& $wp '2026-10-15T03:00:13Z' @((& $reg 303 'c' $null $null 'busy' 3 ($t + 4))) @()),
        (& $wp '2026-10-15T03:00:14Z' @([ordered]@{ name = '302.json'; delete = $true }) @()),
        (& $wp '2026-10-15T03:00:15Z' @((& $reg 302 'b' $null $null 'idle' 2 ($t + 5))) @(302)))
    & $wr 'the clock gone back waits for itself' @(
        (& $wp '2026-11-01T08:59:55Z' @((& $reg 401 'a' $null $null 'idle' 1 ($t + 1))) @(401)),
        (& $wp '2026-11-01T09:00:10Z' @() @()),
        (& $wp '2026-11-01T09:59:00Z' @() @()),
        (& $wp '2026-11-01T10:00:06Z' @() @())) @() $pst
    & $wr 'a registry that throws' @(
        (& $wp '2026-10-15T03:00:00Z' @((& $reg 501 'a' $null $null 'idle' 1 ($t + 1))) @(501, 502)),
        (& $wp '2026-10-15T03:00:01Z' @((New-NvOverlayRegistryFile '502.json' '{"pid":"x","sessionId":"b"}' ($t + 2) $null)) @(501, 502)),
        (& $wp '2026-10-15T03:00:02Z' @((New-NvOverlayRegistryFile '502.json' '{"pid":502,"sessionId":"b"}' ($t + 3) $null)) @(501, 502)))
    $pf = { param([int]$id, $sid, $extra, [long]$ticks) $o = [ordered]@{ pid = $id; sessionId = $sid; status = 'idle' }; foreach ($k in $extra.Keys) { $o[$k] = $extra[$k] }; New-NvOverlayRegistryFile "$id.json" $o $ticks $null }
    $procs = @(
        [ordered]@{ pid = 601; parent = 1; name = 'claude'; start = $ft },
        [ordered]@{ pid = 602; parent = 1; name = 'node'; start = ($ft + 10000000) },
        [ordered]@{ pid = 603; parent = 1; name = 'Code'; start = $ft },
        [ordered]@{ pid = 604; parent = 1; name = 'Claude'; start = 'throws' },
        [ordered]@{ pid = 605; parent = 1; name = 'claude'; start = ($ft + 36000000000) },
        [ordered]@{ pid = 607; parent = 1; name = 'NODE'; start = ($ft + 40000000) })
    & $wr 'the processes, by name and start' @(
        (& $wp '2026-10-15T03:00:00Z' @(
                (& $pf 601 'a' ([ordered]@{ procStart = [string]$ft; startedAt = $ms }) ($t + 1)),
                (& $pf 602 'b' ([ordered]@{ startedAt = $ms }) ($t + 2)),
                (& $pf 603 'c' ([ordered]@{ startedAt = $ms }) ($t + 3)),
                (& $pf 604 'd' ([ordered]@{ procStart = '10000000000000000'; startedAt = $ms }) ($t + 4)),
                (& $pf 605 'e' ([ordered]@{ startedAt = $ms }) ($t + 5)),
                (& $pf 606 'f' ([ordered]@{ startedAt = $ms }) ($t + 6)),
                (& $pf 607 'g' ([ordered]@{ procStart = [string]$ft }) ($t + 7))) $null)) $procs
} -Expect {
    param($In, $Name)
    $ErrorActionPreference = 'Continue'
    $data = Enter-NvData $Name
    $dir = Join-Path $data 'sessions'
    $null = New-Item -ItemType Directory -Path $dir -Force
    $wasSeam = $script:ChatqAliveSeam
    try {
        switch ([string]$In.kind) {
            'read' {
                $cache = @{}
                # Korea's zone: pwsh 7 reads a stamp with an offset as local
                # time, so the answer is the zone's (registry.rs's KST)
                return , @(Use-NvTimeZone 'Korea Standard Time' {
                        foreach ($p in @($In.passes)) {
                            Set-NvOverlayRegistryFiles $dir $p.files
                            $got = $null; $err = $false
                            try { $got = @(Read-ChatqSessionRegistry $dir $cache) } catch { $err = $true }
                            $kept = [string[]]@($cache.Keys | ForEach-Object { Split-Path $_ -Leaf })
                            [Array]::Sort($kept, [StringComparer]::Ordinal)
                            [ordered]@{ error = $err; entries = @(@($got) | Where-Object { $_ } | ForEach-Object { ConvertTo-NvOverlayRegistryEntry $_ }); cached = @($kept) }
                        }
                    })
            }
            'alive' {
                $self = [Environment]::MachineName
                $text = ([string]$In.file) -creplace '\{SELF\}', $self -creplace '\{self\}', $self.ToLowerInvariant()
                return (Use-NvTimeZone ([string]$In.zone) {
                        [IO.File]::WriteAllBytes((Join-Path $dir '1.json'), $script:NvUtf8.GetBytes($text))
                        $e = @(Read-ChatqSessionRegistry $dir)[0]
                        $procs = @{}
                        if ($In.proc) { $procs[[int]$In.proc.pid] = New-NvOverlayRegistryProc $In.proc }
                        $script:ChatqAliveSeam = if ((Get-NvHas $In 'seam') -and $In.seam) { { $true } } else { $null }
                        [bool](Test-ChatqSessionAlive $e $procs)
                    })
            }
            'whatruns' {
                $block = Get-NvOverlayRegistryBlock
                return , @(Use-NvTimeZone ([string]$In.zone) {
                        $fakes = @(@($In.procs) | Where-Object { $_ } | ForEach-Object { New-NvOverlayRegistryProc $_ })
                        function Get-Process {
                            [CmdletBinding()] param([string[]]$Name)
                            foreach ($q in $fakes) { if (@($Name | Where-Object { $q.ProcessName -like $_ }).Count) { $q } }
                        }
                        $Ctx = @{ Registry = @{}; Alive = @{}; PidSig = $null; AliveAt = [datetime]::MinValue; ClaudeHome = $data }
                        foreach ($p in @($In.passes)) {
                            Set-NvOverlayRegistryFiles $dir $p.files
                            if (Get-NvHas $p 'alive') {
                                $set = @(@($p.alive) | ForEach-Object { [int]$_ })
                                $script:ChatqAliveSeam = { param($x) $set -contains [int]$x.Pid }.GetNewClosure()
                            }
                            else { $script:ChatqAliveSeam = $null }
                            $now = [datetime]::Parse([string]$p.now, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
                            $err = $null
                            $before = $Ctx.Alive
                            # Sort-Object reports a key that does not convert,
                            # and sorts on
                            . $block 2>$null
                            $heldIds = [string[]]@($held.Keys)
                            [Array]::Sort($heldIds, [StringComparer]::Ordinal)
                            [ordered]@{
                                error = [bool]($err -and ([string]$err).StartsWith('sessions: '))
                                refreshed = -not [object]::ReferenceEquals($before, $Ctx.Alive)
                                entries = (Get-NvOverlayRegistryPids $entries)
                                alive = (Get-NvOverlayRegistryPids $alive)
                                live = (Get-NvOverlayRegistryPids $live)
                                order = (Get-NvOverlayRegistryPids $order)
                                held = @($heldIds)
                            }
                        }
                    })
            }
            default { throw "no such kind: $($In.kind)" }
        }
    }
    finally { $script:ChatqAliveSeam = $wasSeam }
}
