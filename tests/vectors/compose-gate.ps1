# What Receive-ChatqCompose takes and what it refuses, per act: the age, the
# hour's count by class, the handle's kind and the chat or job it must name.
# The act itself is stubbed. Loaded by tests\vectors.ps1.

function Get-NvTakeStamp([int]$Minutes) {
    return ([datetime]::SpecifyKind([datetime]'2026-10-15T12:00:00', 'Utc')).AddMinutes($Minutes).ToString('o')
}

function Get-NvTakePick([string]$Kind, $More) {
    $p = [ordered]@{ kind = $Kind; sessionId = 's-1234567-89'; provider = 'claude'; path = 'C:/nv/s.jsonl'; cwd = 'C:/nv'; home = $null; title = 'start the build'; at = (Get-NvTakeStamp -60); expires = (Get-NvTakeStamp 600) }
    if ($Kind -eq 'job') { $p['jobId'] = '20261015-100000-ab12'; $p['seq'] = 4 }
    if ($More) { foreach ($k in @($More.Keys)) { $p[$k] = $More[$k] } }
    return $p
}

function New-NvTakeCase([string]$Name, [string]$Act, $More) {
    # input: act, handle, shortId, n, tsAge, on, pick (the handle's record),
    # alert (one by the id abcdefghij), hour ([minutes ago, act, how many])
    $in = [ordered]@{ act = $Act; handle = 'abcdef'; shortId = 's-123456'; n = 4; tsAge = 30; on = $true; pick = $null; alert = $null; hour = @() }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return ([ordered]@{ name = $Name; input = $in })
}

function Invoke-NvTake($In) {
    $null = Enter-NvData 'compose-gate'
    $In = Read-NvJson (ConvertTo-NvJson $In -Compress)
    $wasHandled = $script:ChatqReplyHandled
    $wasSeen = $script:ChatqReplySeen
    try {
        $script:ChatqReplyHandled = @{}
        $script:ChatqReplySeen = @{}
        # these shadow the tool's own for what is called from here
        function Send-ChatqAlert { return $true }
        function Send-ChatqDown { return [pscustomobject]@{ Ok = $true; Spent = $false } }
        function Invoke-ChatqCompose {
            param($Rc, $Cid, $Act, $Payload, $Pick, $Raw, $NoAck, [switch]$Quick)
            $script:NvTakeRan = $true
            return [pscustomobject]@{ Act = $Act; Ok = $true }
        }
        $state = [ordered]@{ lastId = 'MsG0'; alerts = [ordered]@{}; seen = [ordered]@{}; picks = [ordered]@{}; compose = @() }
        if ($In.pick) { $state.picks['abcdef'] = $In.pick }
        if ($In.alert) { $state.alerts['abcdefghij'] = $In.alert }
        $state.compose = @(foreach ($h in @($In.hour)) {
                if (-not $h) { continue }
                for ($i = 0; $i -lt [int]$h[2]; $i++) { [ordered]@{ at = (Get-NvTakeStamp (-[int]$h[0])); act = [string]$h[1] } }
            })
        New-ChatqDir (Split-Path -Parent $script:ChatqReplyPath)
        [System.IO.File]::WriteAllText($script:ChatqReplyPath, (ConvertTo-NvJson $state), $script:NvUtf8)
        $script:NvTakeRan = $false

        $payload = [ordered]@{ v = 3; act = [string]$In.act; nonce = 'n-1' }
        $payload['ts'] = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - [int64]$In.tsAge * 1000
        $payload['h'] = $In.handle
        $payload['id'] = $In.shortId
        if ($null -ne $In.n) { $payload['n'] = $In.n }
        $checked = [pscustomobject]@{ Compose = [pscustomobject]@{ Ok = $true; Cid = 'klmnopqrst'; Payload = [pscustomobject]$payload; Stage = $null; Error = $null } }
        $rc = [pscustomobject]@{ Topic = 'nv-topic'; Hours = [double]12; MaxMode = $null; NewMode = $null; Compose = [bool]$In.on; DownPerDay = 150; Keep = $null }
        $null = Receive-ChatqCompose $rc 'MsG1' 'sealed-as-posted' -Checked $checked

        $saved = Read-NvJson ([System.IO.File]::ReadAllText($script:ChatqReplyPath))
        $taken = [bool]$script:NvTakeRan
        $count = $null
        # a refusal is answered down and counted, which is PowerShell's alone
        if ($taken -and $saved.down) { $count = [ordered]@{ full = [int]$saved.down.full; other = [int]$saved.down.other } }
        return ([ordered]@{ taken = $taken; count = $count })
    }
    finally {
        $script:ChatqReplyHandled = $wasHandled
        $script:ChatqReplySeen = $wasSeen
        Exit-NvData
    }
}

Register-NvVector -Name 'compose-gate' -About ('What Receive-ChatqCompose (src/phone-board.ps1) takes, per act, at ' +
    '2026-10-15T12:00:00Z: act, handle, shortId, n, tsAge (seconds since sealed, taken off the real clock), on (reply.compose), ' +
    'pick (the handle''s record; null: none), alert (one by the id abcdefghij) and hour ([minutes ago, act, how many]). ' +
    'The answer: whether it was saved as taken, and then what it spent of the day''s down messages. Rust: replystate') -Cases {
    # the act, the age it may be, the class's limit, the handle it names
    $rows = @(
        @('board', 600, 120, $null), @('list', 600, 30, $null), @('status', 600, 30, $null), @('push', 600, 20, $null),
        @('read', 600, 20, 'chat'), @('earlier', 600, 60, 'chat'), @('send', 3600, 20, 'chat'), @('continue', 3600, 20, 'chat'),
        @('new', 3600, 5, 'folder'), @('now', 3600, 20, 'job'), @('skip', 3600, 20, 'job'), @('stop', 3600, 20, 'job'),
        @('retry', 3600, 20, 'job'), @('allow', 3600, 20, 'job'), @('answer', 3600, 20, 'chat'), @('open', 600, 30, 'chat'),
        @('seen', 600, 30, 'chat'), @('unseen', 600, 30, 'chat'), @('archive', 600, 10, 'chat'), @('delete', 600, 10, 'chat')
    )
    foreach ($r in $rows) {
        $act, $age, $limit, $kind = $r
        $pick = if ($kind) { Get-NvTakePick $kind } else { $null }
        New-NvTakeCase "$act" $act ([ordered]@{ pick = $pick })
        New-NvTakeCase "$act in capitals" $act.ToUpperInvariant() ([ordered]@{ pick = $pick })
        New-NvTakeCase "$act just young enough" $act ([ordered]@{ pick = $pick; tsAge = $age - 10 })
        New-NvTakeCase "$act too old" $act ([ordered]@{ pick = $pick; tsAge = $age + 10 })
        New-NvTakeCase "$act, the hour's last" $act ([ordered]@{ pick = $pick; hour = @(, @(10, $act, ($limit - 1))) })
        New-NvTakeCase "$act, the hour full" $act ([ordered]@{ pick = $pick; hour = @(, @(10, $act, $limit)) })
        New-NvTakeCase "$act with compose off" $act ([ordered]@{ pick = $pick; on = $false })
        New-NvTakeCase "$act naming neither chat nor job" $act ([ordered]@{ pick = $pick; shortId = 'other'; n = 5 })
        New-NvTakeCase "$act with no seq in it" $act ([ordered]@{ pick = $pick; n = $null })
        if ($kind) {
            $other = if ($kind -eq 'chat') { 'job' } else { 'chat' }
            New-NvTakeCase "$act by another kind of handle" $act ([ordered]@{ pick = (Get-NvTakePick $other) })
            New-NvTakeCase "$act by an expired handle" $act ([ordered]@{ pick = (Get-NvTakePick $kind ([ordered]@{ expires = (Get-NvTakeStamp -1) })) })
        }
    }
    New-NvTakeCase 'an act nobody has' 'pair' ([ordered]@{ pick = (Get-NvTakePick 'chat') })
    New-NvTakeCase 'stop of a job handle with no seq' 'stop' ([ordered]@{ pick = (Get-NvTakePick 'job' ([ordered]@{ seq = 0 })); n = 0 })
    # earlier takes an alert's own id for a handle
    $alert = [ordered]@{ at = (Get-NvTakeStamp -60); expires = (Get-NvTakeStamp 60); event = 'done'; uses = 0; sessionId = 's-1'; provider = 'claude'; title = 'start the build' }
    New-NvTakeCase 'earlier by an alert' 'earlier' ([ordered]@{ handle = 'abcdefghij'; alert = $alert })
    New-NvTakeCase 'read by an alert' 'read' ([ordered]@{ handle = 'abcdefghij'; alert = $alert })
    $gone = [ordered]@{}; foreach ($k in $alert.Keys) { $gone[$k] = $alert[$k] }
    $gone['expires'] = (Get-NvTakeStamp -1)
    New-NvTakeCase 'earlier by an expired alert' 'earlier' ([ordered]@{ handle = 'abcdefghij'; alert = $gone })
    $bare = [ordered]@{}; foreach ($k in $alert.Keys) { $bare[$k] = $alert[$k] }
    $bare.Remove('sessionId')
    New-NvTakeCase 'earlier by an alert of no chat' 'earlier' ([ordered]@{ handle = 'abcdefghij'; alert = $bare })
    New-NvTakeCase 'earlier by an alert unknown' 'earlier' ([ordered]@{ handle = 'zzzzzzzzzz'; alert = $alert })
    New-NvTakeCase 'changes counted by class' 'stop' ([ordered]@{ pick = (Get-NvTakePick 'job'); hour = @(@(10, 'send', 10), @(10, 'Answer', 10)) })
    New-NvTakeCase 'a push entry counts against no change' 'send' ([ordered]@{ pick = (Get-NvTakePick 'chat'); hour = @(@(10, 'send', 19), @(10, 'push', 9)) })
    New-NvTakeCase 'a full hour an hour ago' 'archive' ([ordered]@{ pick = (Get-NvTakePick 'chat'); hour = @(, @(61, 'delete', 10)) })
} -Expect {
    param($In, $Name)
    Use-NvTimeZone 'Korea Standard Time' {
        Use-NvCulture 'en-US' {
            Use-NvClock '2026-10-15T12:00:00Z' { $script:NvTakeAnswer = Invoke-NvTake $In }
        }
    }
    return $script:NvTakeAnswer
}
