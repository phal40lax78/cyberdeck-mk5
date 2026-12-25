# tests/vectors/device-cards.ps1: native/vectors/device-cards.json, the desk
# device's `cards` (docs/desk-device-spec.md 8.3), made by a PowerShell reading
# of the spec, since the PC's side is Rust (native/overlay/src/device/cards.rs):
# the request, sent and job files in, the message out. The excerpt, the digest
# and an ask's questions are the tool's own functions; the choosing, the
# cutting and the order are written here.
#
# A case is {now (epoch ms), jobs: [{id, job}], permit: [{job, rid, req, sent}],
# ask: [{rid, req, held}], rows}. `held` says whether the ask's hook holds its
# lock file; `rows` are the overlay file's.

function Get-NvDevCut($Text, [int]$Max, [string]$Keep = '') {
    # $Max scalars, control characters out first, an ellipsis where cut
    $all = New-Object System.Collections.Generic.List[string]
    $s = [string]$Text
    for ($i = 0; $i -lt $s.Length; $i++) {
        $c = $s[$i]
        if ([char]::IsHighSurrogate($c) -and $i + 1 -lt $s.Length) { $all.Add($s.Substring($i, 2)); $i++; continue }
        if ([char]::IsControl($c) -and $Keep.IndexOf($c) -lt 0) { continue }
        $all.Add([string]$c)
    }
    if ($all.Count -le $Max) { return ($all -join '') }
    return (($all.GetRange(0, $Max - 1) -join '') + [char]0x2026)
}

function Get-NvDevUntil($V) {
    $d = if ($V -is [DateTime]) { $V } elseif ($V) { [DateTime]::Parse([string]$V, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::RoundtripKind) } else { return $null }
    return [long]($d.ToUniversalTime() - (New-Object DateTime 1970, 1, 1, 0, 0, 0, ([DateTimeKind]::Utc))).TotalMilliseconds
}

function Test-NvDevName($S) { return ([string]$S -cmatch '^[A-Za-z0-9_-]{1,64}\z') }

function Get-NvDeviceCards($In) {
    $now = [long]$In.now
    $cards = New-Object System.Collections.Generic.List[object]
    foreach ($p in @($In.permit)) {
        if (-not $p) { continue }
        $req = $p.req; $sent = $p.sent; $rid = [string]$p.rid
        if (-not (Test-NvDevName $rid) -or [string]$req.rid -cne $rid) { continue }
        if ($req.answer -or $req.withdrawn -or $req.timedOut) { continue }
        if (-not $sent -or $sent.declined -or -not (Test-NvDevName $sent.aid)) { continue }
        $until = Get-NvDevUntil $sent.until
        if ($null -eq $until -or $until -le $now) { continue }
        $job = @($In.jobs | Where-Object { [string]$_.id -ceq [string]$p.job })[0]
        if (-not $job) { continue }
        $job = $job.job
        if ([string]$job.state -cne 'running' -or -not $req.run -or [string]$job.runId -cne [string]$req.run) { continue }
        $tool = [string]$req.tool; $raw = [string]$req.inputRaw
        $h = Get-ChatqPermitDigest $rid $tool $raw
        if ([string]$req.digest -cne $h) { continue }
        $inObj = try { $raw | ConvertFrom-Json } catch { $null }
        $ex = Get-ChatqPermitExcerpt $tool $inObj ([string]$job.cwd)
        $plain = ([string]$ex.What).Replace("`r`n", "`n").Replace("`t", ' ')
        $what = Get-NvDevCut $plain 600 "`n"
        $folder = @(([string]$job.cwd).TrimEnd('\', '/') -split '[\\/]')[-1]
        $named = Get-NvDevCut $tool 64
        $body = [ordered]@{
            rid = $rid; job = [string]$p.job; aid = [string]$sent.aid; tool = $named
            what = $what; about = (Get-NvDevCut $ex.Detail 120); folder = (Get-NvDevCut $folder 40)
            chat = (Get-NvDevCut $job.title 64); n = [long]$job.seq; h = $h; until = $until
            part = [bool]($ex.Hidden -or $what -cne $plain -or $named -cne $tool); btn = [bool]($req.deviceKey -is [bool] -and $req.deviceKey)
        }
        $cards.Add(@{ permit = $true; rid = $rid; until = $until; body = $body })
    }
    foreach ($a in @($In.ask)) {
        if (-not $a) { continue }
        $req = $a.req; $rid = [string]$a.rid
        $until = Get-NvDevUntil $req.until
        if ($null -eq $until -or $until -le $now) { continue }
        if (-not (Test-NvDevName $rid) -or [string]$req.rid -cne $rid -or -not (Test-NvDevName $req.qh)) { continue }
        if ([string]$req.state -cne 'open' -or $req.lock -ne $true -or -not $a.held) { continue }
        $all = @(Get-ChatqAskQuestionsOf ([string]$req.questionsRaw))
        if (-not $all.Count) { continue }
        $cutOff = $all.Count -gt 4 -or @($all | Where-Object { @($_.o).Count -gt 4 }).Count -gt 0
        $q = @(foreach ($one in @($all | Select-Object -First 4)) {
                $o = @(foreach ($opt in @($one.o | Select-Object -First 4)) { [ordered]@{ l = (Get-NvDevCut $opt.l 120); d = (Get-NvDevCut $opt.d 240 "`n") } })
                [ordered]@{ head = (Get-NvDevCut $one.h 60); text = (Get-NvDevCut $one.t 600 "`n"); multi = [bool]$one.m; o = $o }
            })
        $session = [string]$req.session
        $row = if ($session) { @($In.rows | Where-Object { [string]$_.sessionId -ceq $session })[0] }
        $body = [ordered]@{
            rid = $rid; qh = [string]$req.qh; sid8 = $session.Substring(0, [Math]::Min(8, $session.Length)); until = $until
            btn = [bool]($req.deviceKey -is [bool] -and $req.deviceKey -and -not $cutOff)
            chat = $(if ($row) { Get-NvDevCut $row.title 64 } else { '' }); why = (Get-NvDevCut $req.badAnswer 120); q = $q
        }
        $cards.Add(@{ permit = $false; rid = $rid; until = $until; body = $body })
    }
    $sorted = @($cards | Sort-Object @{ Expression = { $_.until } }, @{ Expression = { $_.rid } })
    return [ordered]@{
        t = 'cards'
        permit = @($sorted | Where-Object { $_.permit } | ForEach-Object { $_.body })
        ask = @($sorted | Where-Object { -not $_.permit } | ForEach-Object { $_.body })
    }
}

function New-NvDevPermit([string]$Rid, [string]$Tool = 'Bash', [string]$InputRaw = '{"command":"npm test","description":"run the unit tests"}', [hashtable]$Req = @{}, $Sent = @{}, [string]$Job = '20261216-101500-4f0c') {
    $r = [ordered]@{ v = 1; rid = $Rid; run = 'runrunrun2'; tool = $Tool; inputRaw = $InputRaw; digest = (Get-ChatqPermitDigest $Rid $Tool $InputRaw); until = '2026-12-16T11:00:00.0000000Z'; deviceKey = $true }
    foreach ($k in $Req.Keys) { $r[$k] = $Req[$k] }
    $s = $null
    if ($null -ne $Sent) {
        $s = [ordered]@{ v = 1; rid = $Rid; aid = 'klmnopqrst'; until = '2026-12-16T11:00:00.0000000Z' }
        foreach ($k in $Sent.Keys) { $s[$k] = $Sent[$k] }
    }
    return [ordered]@{ job = $Job; rid = $Rid; req = $r; sent = $s }
}

function New-NvDevJob([string]$Id = '20261216-101500-4f0c', [hashtable]$Set = @{}) {
    $j = [ordered]@{ id = $Id; seq = 12; title = 'Fix the login redirect'; cwd = 'C:\work\web-app'; state = 'running'; runId = 'runrunrun2' }
    foreach ($k in $Set.Keys) { $j[$k] = $Set[$k] }
    return [ordered]@{ id = $Id; job = $j }
}

function New-NvDevAsk([string]$Rid = 'uvwxyz2345', [hashtable]$Req = @{}, [bool]$Held = $true, [string]$Questions) {
    if (-not $Questions) { $Questions = '[{"header":"Branch","question":"Which branch?","multiSelect":false,"options":[{"label":"main","description":"the default"},{"label":"release"}]}]' }
    $r = [ordered]@{ v = 1; rid = $Rid; qh = 'qhqhqhqhqhqhqhqhqhqhqh'; state = 'open'; lock = $true; deviceKey = $true; session = '4f0c2a11-1111-2222-3333-444455556666'; until = '2026-12-16T12:00:00.0000000Z'; questionsRaw = $Questions }
    foreach ($k in $Req.Keys) { $r[$k] = $Req[$k] }
    return [ordered]@{ rid = $Rid; req = $r; held = $Held }
}

function New-NvDevCardsCase([string]$Name, $Permit = @(), $Ask = @(), $Jobs = $null, $Rows = $null) {
    if ($null -eq $Jobs) { $Jobs = @(New-NvDevJob) }
    if ($null -eq $Rows) { $Rows = @([ordered]@{ sessionId = '4f0c2a11-1111-2222-3333-444455556666'; title = 'Fix the login redirect' }) }
    return [ordered]@{ name = $Name; input = [ordered]@{ now = 1797415200000; jobs = @($Jobs); permit = @($Permit); ask = @($Ask); rows = @($Rows) } }
}

Register-NvVector -Name 'device-cards' -About 'The desk device''s cards message (docs/desk-device-spec.md 8.3): the permit requests with their sent and job files, and the ask requests, in; the message out. What is no card (no sent.json, declined, a digest that differs, a job not running the run, answered, withdrawn, timed out, past until, a dead hook), btn from deviceKey true alone, part, the caps and the order.' -Cases {
    $nl = '\n'
    $pair = [string][char]0xD83D + [char]0xDE00
    New-NvDevCardsCase 'nothing'
    New-NvDevCardsCase 'a permit and an ask' @(New-NvDevPermit 'abcdefghij') @(New-NvDevAsk)
    New-NvDevCardsCase 'permit: no sent.json' @(New-NvDevPermit 'abcdefghij' -Sent $null)
    New-NvDevCardsCase 'permit: declined' @(New-NvDevPermit 'abcdefghij' -Sent @{ declined = 'cap' })
    New-NvDevCardsCase 'permit: the digest differs' @(New-NvDevPermit 'abcdefghij' -Req @{ digest = 'AAAAAAAAAAAAAAAAAAAAAA' })
    New-NvDevCardsCase 'permit: the job waits' @(New-NvDevPermit 'abcdefghij') -Jobs @(New-NvDevJob -Set @{ state = 'waiting' })
    New-NvDevCardsCase 'permit: the job runs another run' @(New-NvDevPermit 'abcdefghij') -Jobs @(New-NvDevJob -Set @{ runId = 'otherother' })
    New-NvDevCardsCase 'permit: no job file' @(New-NvDevPermit 'abcdefghij') -Jobs @()
    New-NvDevCardsCase 'permit: answered' @(New-NvDevPermit 'abcdefghij' -Req @{ answer = 'allowed' })
    New-NvDevCardsCase 'permit: withdrawn' @(New-NvDevPermit 'abcdefghij' -Req @{ withdrawn = $true })
    New-NvDevCardsCase 'permit: timed out' @(New-NvDevPermit 'abcdefghij' -Req @{ timedOut = $true })
    New-NvDevCardsCase 'permit: past until' @(New-NvDevPermit 'abcdefghij' -Sent @{ until = '2026-12-16T09:00:00.0000000Z' })
    New-NvDevCardsCase 'permit: the file says another rid' @(New-NvDevPermit 'abcdefghij' -Req @{ rid = '..\..\x' })
    New-NvDevCardsCase 'permit: an aid with a path in it' @(New-NvDevPermit 'abcdefghij' -Sent @{ aid = '..\x' })
    New-NvDevCardsCase 'permit: no deviceKey' @(New-NvDevPermit 'abcdefghij' -Req @{ deviceKey = $null })
    New-NvDevCardsCase 'permit: deviceKey as a word' @(New-NvDevPermit 'abcdefghij' -Req @{ deviceKey = 'true' })
    New-NvDevCardsCase 'permit: nine lines are part' @(New-NvDevPermit 'abcdefghij' 'Bash' ('{"command":"' + ((1..9 | ForEach-Object { "l$_" }) -join $nl) + '"}'))
    New-NvDevCardsCase 'permit: a tool name the device holds whole' @(New-NvDevPermit 'abcdefghij' ('mcp__' + ('t' * 59)) '{"fileId":"abc"}')
    New-NvDevCardsCase 'permit: a tool name that is cut is part' @(New-NvDevPermit 'abcdefghij' ('mcp__' + ('t' * 60)) '{"fileId":"abc"}')
    New-NvDevCardsCase 'permit: tabs and CRLF are not part' @(New-NvDevPermit 'abcdefghij' 'Bash' '{"command":"a\tb\r\nc"}')
    New-NvDevCardsCase 'permit: a control character left out is part' @(New-NvDevPermit 'abcdefghij' 'Bash' '{"command":"a\u001b[2Kb\rc"}')
    New-NvDevCardsCase 'permit: a path past the cap' @(New-NvDevPermit 'abcdefghij' 'Edit' ('{"file_path":"D:/' + ('deep/' * 140) + 'a","old_string":"x","new_string":"y"}'))
    New-NvDevCardsCase 'permit: a pair at the cap, a long title and folder' @(New-NvDevPermit 'abcdefghij' 'Edit' ('{"file_path":"' + ('p' * 598) + $pair + 'tail","old_string":"x","new_string":"y"}')) -Jobs @(New-NvDevJob -Set @{ title = ('t' * 70); cwd = ('C:\w\' + ('f' * 50) + '\') })
    New-NvDevCardsCase 'permit: a short write is whole' @(New-NvDevPermit 'abcdefghij' 'Write' ('{"file_path":"Q:/nv/a.txt","content":"' + ('a' * 200) + '"}'))
    New-NvDevCardsCase 'permit: a write past what is shown is part' @(New-NvDevPermit 'abcdefghij' 'Write' ('{"file_path":"Q:/nv/a.txt","content":"' + ('a' * 200) + 'b"}'))
    New-NvDevCardsCase 'permit: an edit past what is shown is part' @(New-NvDevPermit 'abcdefghij' 'Edit' ('{"file_path":"Q:/nv/a.txt","old_string":"x","new_string":"' + ('a' * 201) + '"}'))
    New-NvDevCardsCase 'permit: a second edit is part' @(New-NvDevPermit 'abcdefghij' 'MultiEdit' '{"file_path":"Q:/nv/a.txt","edits":[{"old_string":"x","new_string":"y"},{"old_string":"z","new_string":"w"}]}')
    New-NvDevCardsCase 'permit: one edit in a list is whole' @(New-NvDevPermit 'abcdefghij' 'MultiEdit' '{"file_path":"Q:/nv/a.txt","edits":[{"old_string":"x","new_string":"y"}]}')
    New-NvDevCardsCase 'permit: a notebook cell''s new source is part' @(New-NvDevPermit 'abcdefghij' 'NotebookEdit' '{"notebook_path":"Q:/nv/a.ipynb","cell_id":"c1","new_source":"print(1)"}')
    New-NvDevCardsCase 'the nearest until first' @(
        (New-NvDevPermit 'ccccccccca' -Sent @{ until = '2026-12-16T11:30:00.0000000Z' })
        (New-NvDevPermit 'bbbbbbbbbb' -Sent @{ until = '2026-12-16T10:30:00.0000000Z' } -Job 'job2')
    ) @(
        (New-NvDevAsk 'zzzzzzzzzz' -Req @{ until = '2026-12-16T13:00:00.0000000Z' })
        (New-NvDevAsk 'yyyyyyyyyy' -Req @{ until = '2026-12-16T12:00:00.0000000Z' })
    ) -Jobs @((New-NvDevJob), (New-NvDevJob 'job2'))
    New-NvDevCardsCase 'ask: a hook that died' -Ask @(New-NvDevAsk -Held $false)
    New-NvDevCardsCase 'ask: no lock field' -Ask @(New-NvDevAsk -Req @{ lock = $null })
    New-NvDevCardsCase 'ask: declined' -Ask @(New-NvDevAsk -Req @{ state = 'declined' })
    New-NvDevCardsCase 'ask: answered' -Ask @(New-NvDevAsk -Req @{ state = 'answered' })
    New-NvDevCardsCase 'ask: past until' -Ask @(New-NvDevAsk -Req @{ until = '2026-12-16T09:00:00.0000000Z' })
    New-NvDevCardsCase 'ask: no deviceKey' -Ask @(New-NvDevAsk -Req @{ deviceKey = $false })
    New-NvDevCardsCase 'ask: why, a chat not listed' -Ask @(New-NvDevAsk -Req @{ badAnswer = 'the answer was not sealed with this key' }) -Rows @()
    New-NvDevCardsCase 'ask: several choices, long texts' -Ask @(New-NvDevAsk -Questions ('[{"header":"' + ('h' * 70) + '","question":"' + ('q' * 700) + $nl + '","multiSelect":true,"options":[{"label":"' + ('l' * 130) + '","description":"' + ('d' * 260) + '"}]}]'))
    New-NvDevCardsCase 'ask: a question with no options' -Ask @(New-NvDevAsk -Questions '[{"question":"Name it?"}]')
    New-NvDevCardsCase 'ask: five questions get no buttons' -Ask @(New-NvDevAsk -Questions ('[' + ((1..5 | ForEach-Object { '{"question":"q' + $_ + '","options":[{"label":"a"}]}' }) -join ',') + ']'))
    New-NvDevCardsCase 'ask: five options get no buttons' -Ask @(New-NvDevAsk -Questions ('[{"question":"q","options":[' + ((1..5 | ForEach-Object { '{"label":"o' + $_ + '"}' }) -join ',') + ']}]'))
    New-NvDevCardsCase 'ask: no questions to read' -Ask @(New-NvDevAsk -Questions '[{')
} -Expect {
    param($In, $Name)
    return (Get-NvDeviceCards $In)
}
