# tests/vectors/held-files.ps1: native/vectors/held-files.json, what quiet hours
# leave in data/: Test-ChatqHoldAlert and
# Add-ChatqHeldAlert (src/phone-extras.ps1) write data/held.jsonl, and
# Send-ChatqHeldSummary claims it as held-<random>.sending, sends one
# summary and deletes the claim or puts its lines back in front. What another
# reader takes from them is the files: the watcher, the overlay and PowerShell
# read held.jsonl, and a claim older than 10 minutes belongs to nobody. The
# summary's own text and the hold's report lines are what a person reads, and
# are Rust unit tests (chatq-send/src/held/tests.rs).
# native/crates/chatq-send/tests/held_files_vectors.rs checks chatq_send::held
# against it.
#
# Send-ChatqAlert is a stub in the Expect scope (the sender's own half is
# not under test here): it answers what the case says, sets ChatqLastAlertError to
# it, and records the event and priority it was asked for, whether the summary
# flag was up and which held files existed while it ran. It may also write
# held lines of its own (an alert held while the summary went) or hold
# data/held.lock for the rest of the call.
#
# Each file is answered by name (ordinal order): its lines, parsed where they
# are JSON, whether it ends in a line feed and whether it holds a CR, and for
# a claim its age in minutes. A line is read back rather than compared as
# text because 5.1 escapes ' < > & in ConvertTo-Json and pwsh 7 does not.
# The clock is 2026-10-15T14:00:00Z (23:00 KST), inside the window
# 22:00-07:00 unless a case says otherwise.

function New-NvHeldConfig {
    # config.json with quiet hours from 22:00 to 07:00; $Set's fields over
    # those, a $null value drops; -Off for none at all
    param([System.Collections.IDictionary]$Set, [switch]$Off)
    if ($Off) { return [ordered]@{} }
    $q = [ordered]@{ from = '22:00'; to = '07:00' }
    if ($Set) {
        foreach ($k in @($Set.Keys)) {
            if ($null -eq $Set[$k]) { $q.Remove($k) } else { $q[$k] = $Set[$k] }
        }
    }
    return [ordered]@{ quietHours = $q }
}

function New-NvHeldLine {
    # one line of held.jsonl as Add-ChatqHeldAlert writes it, by hand: the
    # fields in its order, the text kept to plain ASCII
    param([string]$At, [string]$EventName, [string]$Text, $Seq = $null, [int]$Priority = 0)
    $s = if ($null -eq $Seq) { 'null' } else { [string]$Seq }
    return ('{"at":"' + $At + '","event":"' + $EventName + '","text":"' + $Text + '","priority":' + $Priority + ',"seq":' + $s + ',"title":null,"until":"2026-10-15T22:00:00.0000000Z"}')
}

function New-NvHeldCase {
    # one case: KST, now 14:00Z (23:00), $More's keys over those
    param([string]$Name, [string]$Op, [System.Collections.IDictionary]$More)
    $in = [ordered]@{ op = $Op; utcOffsetMinutes = 540; now = '2026-10-15T14:00:00Z'; config = (New-NvHeldConfig) }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return [ordered]@{ name = $Name; input = $in }
}

function Get-NvHeldFiles {
    # every held* file in data/ but the lock, by ordinal name: its lines
    # (JSON read back, or the line as it is), final line feed, any CR, and a
    # claim's age in whole minutes
    param([string]$Data)
    $names = [System.Collections.Generic.List[string]]::new()
    foreach ($f in @(Get-ChildItem -LiteralPath $Data -File -Force)) {
        if ($f.Name -like 'held*' -and $f.Name -ne 'held.lock') { $names.Add($f.Name) }
    }
    $arr = $names.ToArray()
    [Array]::Sort($arr, [StringComparer]::Ordinal)
    $out = [ordered]@{}
    foreach ($n in $arr) {
        $p = Join-Path $Data $n
        $text = [IO.File]::ReadAllText($p, $script:NvUtf8)
        $segs = @($text -split "`n")
        if ($text.EndsWith("`n")) { $segs = @($segs[0..($segs.Count - 2)]) }
        $lines = foreach ($l in $segs) {
            $o = $l
            try { $o = Read-NvJson $l } catch {}
            $o
        }
        $age = $null
        if ($n -like '*.sending') { $age = [int][math]::Round(((Get-Date) - (Get-Item -LiteralPath $p).LastWriteTime).TotalMinutes) }
        $out[$n] = [ordered]@{ lines = @($lines); finalLf = $text.EndsWith("`n"); cr = $text.Contains("`r"); ageMinutes = $age }
    }
    return $out
}

Register-NvVector -Name 'held-files' -About ('What quiet hours leave in data/: Test-ChatqHoldAlert and Add-ChatqHeldAlert (src/phone-extras.ps1) ' +
    'over a config.json and data/held.jsonl (held: its lines, or heldText: its text), and Send-ChatqHeldSummary with Send-ChatqAlert stubbed ' +
    '(send {ok, error, during, lockDuring}: what it answers, ChatqLastAlertError, held lines it writes while it runs, and whether it holds ' +
    'data/held.lock for the rest of the call). Each case is KST at now (23:00, inside 22:00-07:00 unless said). op hold: the answer ' +
    '{held, report, lastError, files}. op summary: {returned, sent [{event, priority, sending, claims, held}], triedAt none|now|unchanged, ' +
    'files}, with claims [{name, lines, ageMinutes}] left in data/, random (hex, the claim name''s 8 bytes), triedAgoMinutes, sending (the ' +
    'flag already up), force, lockHeld (data/held.lock taken before the call). files: every held* file but the lock by ordinal name, ' +
    '{lines (JSON read back), finalLf, cr, ageMinutes (claims only)}. The summary text and the hold''s report lines are Rust unit tests.') -Cases {
    $ko = "$([char]0xD55C)$([char]0xAE00)"
    $emoji = "$([char]0xD83D)$([char]0xDE00)"
    $job = [ordered]@{ id = 'j-0001'; seq = 3; title = 'fix the build'; provider = 'claude' }
    $hold = {
        param([string]$Name, [string]$EventKind, $Job, $More)
        $m = [ordered]@{ event = $EventKind; text = 'build finished'; priority = 0; job = $Job; loud = $false; seed = $true }
        if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }
        New-NvHeldCase $Name 'hold' $m
    }
    $l1 = New-NvHeldLine '2026-10-15T10:00:00.0000000Z' 'done' 'first' 1
    $l2 = New-NvHeldLine '2026-10-15T11:00:00.0000000Z' 'needs input' 'second' 2

    # --- Test-ChatqHoldAlert: what is held
    & $hold 'a done alert in quiet hours is held: its line, the report, the error' 'done' $job $null
    & $hold 'it is held until the end of the window, 07:00 the next day' 'done' $job ([ordered]@{ now = '2026-10-15T14:00:00Z' })
    & $hold 'in the early morning the window ends the same day' 'done' $job ([ordered]@{ now = '2026-10-14T20:30:00Z' })
    & $hold 'a window within a day: held until its end' 'done' $job ([ordered]@{ now = '2026-10-15T01:00:00Z'; config = (New-NvHeldConfig ([ordered]@{ from = '09:00'; to = '17:00' })) })
    & $hold 'at the very start of the window' 'done' $job ([ordered]@{ now = '2026-10-15T13:00:00Z' })
    & $hold 'at the very end of the window it is over' 'done' $job ([ordered]@{ now = '2026-10-14T22:00:00Z' })
    & $hold 'an empty report takes no line: the alert is held all the same' 'done' $job ([ordered]@{ seed = $false })
    & $hold 'a failed alert is urgent: not held' 'failed' $job $null
    & $hold 'an event in capitals is as urgent' 'FAILED' $job $null
    & $hold 'urgent chosen: needs input goes, done is held' 'needs input' $job ([ordered]@{ config = (New-NvHeldConfig ([ordered]@{ urgent = @('needs input') })) })
    & $hold 'urgent chosen: a failed one is held now' 'failed' $job ([ordered]@{ config = (New-NvHeldConfig ([ordered]@{ urgent = @('needs input') })) })
    & $hold 'an empty urgent list holds a failed alert' 'failed' $job ([ordered]@{ config = (New-NvHeldConfig ([ordered]@{ urgent = @() })) })
    & $hold 'urgent as one word' 'done' $job ([ordered]@{ config = (New-NvHeldConfig ([ordered]@{ urgent = 'done' })) })
    & $hold 'a loud alert is not held' 'done' $job ([ordered]@{ loud = $true })
    & $hold 'outside the window: not held' 'done' $job ([ordered]@{ now = '2026-10-15T00:00:00Z' })
    & $hold 'no quiet hours' 'done' $job ([ordered]@{ config = (New-NvHeldConfig -Off) })
    & $hold 'a window whose from and to are the same is off' 'done' $job ([ordered]@{ config = (New-NvHeldConfig ([ordered]@{ to = '22:00' })) })
    & $hold 'a time that is not HH:mm is off' 'done' $job ([ordered]@{ config = (New-NvHeldConfig ([ordered]@{ from = '10pm' })) })
    foreach ($ev in 'summary', 'test', 'reply', 'pair', 'Test') {
        & $hold "the event $ev always goes" $ev $job $null
    }

    # --- Add-ChatqHeldAlert: the line
    & $hold 'no job: no number, no title' 'done' $null $null
    & $hold 'a job with no seq and no title' 'done' ([ordered]@{ id = 'j-0002' }) $null
    & $hold 'a seq of 0 is none' 'done' ([ordered]@{ seq = 0; title = 't' }) $null
    & $hold 'a seq written as text' 'done' ([ordered]@{ seq = '7' }) $null
    & $hold 'a seq of 2.5 rounds to even' 'done' ([ordered]@{ seq = 2.5 }) $null
    & $hold 'a seq of 3.5 rounds to even' 'done' ([ordered]@{ seq = 3.5 }) $null
    & $hold 'a seq that is no number cannot be held: sent instead' 'done' ([ordered]@{ seq = 'abc' }) $null
    & $hold 'a title in Hangul and an emoji' 'done' ([ordered]@{ seq = 1; title = "$ko $emoji" }) $null
    & $hold 'a priority of 1' 'done' $job ([ordered]@{ priority = 1 })
    & $hold 'the text squeezed to single spaces and trimmed' 'done' $job ([ordered]@{ text = "  a   b`tc`r`nd  " })
    & $hold 'the marks 5.1 escapes in JSON' 'done' $job ([ordered]@{ text = 'it''s <b> & "q" \ done' })
    & $hold 'a text in Hangul and an emoji' 'done' $job ([ordered]@{ text = "$ko $emoji" })
    & $hold 'a text of 300 characters is kept whole' 'done' $job ([ordered]@{ text = ('x' * 300) })
    & $hold 'a text of 301 characters is cut to 300, no ellipsis' 'done' $job ([ordered]@{ text = ('x' * 301) })
    & $hold 'a cut inside an emoji drops it' 'done' $job ([ordered]@{ text = (('x' * 299) + $emoji + 'y') })
    & $hold 'a cut after an emoji keeps it' 'done' $job ([ordered]@{ text = (('x' * 298) + $emoji + 'y') })
    & $hold 'no text' 'done' $job ([ordered]@{ text = '' })

    # --- Add-ChatqHeldAlert: the file
    & $hold 'a line is added after the held ones' 'done' $job ([ordered]@{ held = @($l1, $l2) })
    & $hold 'a held file of 199 lines gets a 200th' 'done' $job ([ordered]@{ held = @(foreach ($n in 1..199) { New-NvHeldLine '2026-10-15T10:00:00.0000000Z' 'done' "n$n" $n }) })
    & $hold 'a held file of 200 lines loses its first' 'done' $job ([ordered]@{ held = @(foreach ($n in 1..200) { New-NvHeldLine '2026-10-15T10:00:00.0000000Z' 'done' "n$n" $n }) })
    & $hold 'blank lines and CRLF in the file are written back as LF' 'done' $job ([ordered]@{ heldText = ($l1 + "`r`n`r`n   `r`n" + $l2 + "`r`n") })
    & $hold 'a file with no final line feed' 'done' $job ([ordered]@{ heldText = $l1 })
    & $hold 'a byte order mark is dropped' 'done' $job ([ordered]@{ heldText = (([string][char]0xFEFF) + $l1 + "`n") })
    & $hold 'a line that is not JSON stays where it is' 'done' $job ([ordered]@{ heldText = ("not json`n" + $l1 + "`n") })
    & $hold 'an empty file' 'done' $job ([ordered]@{ heldText = '' })
    & $hold 'data/held.lock held by another process: not held, sent instead' 'done' $job ([ordered]@{ lockHeld = $true; held = @($l1) })
    & $hold 'a held alert that cannot be written, with an empty report' 'done' ([ordered]@{ seq = 'abc' }) ([ordered]@{ seed = $false })

    # --- Send-ChatqHeldSummary
    $sum = {
        param([string]$Name, $More)
        $m = [ordered]@{ held = @($l1, $l2); random = '00010203040506ff'; send = [ordered]@{ ok = $true; error = $null } }
        if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }
        New-NvHeldCase $Name 'summary' $m
    }
    $out = [ordered]@{ now = '2026-10-15T00:00:00Z' }
    $mine = { param($More) $m = [ordered]@{ now = '2026-10-15T00:00:00Z' }; foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] }; $m }
    $fail = [ordered]@{ ok = $false; error = 'ntfy.sh did not take it' }
    & $sum 'nothing held: nothing sent' (& $mine ([ordered]@{ held = $null }))
    & $sum 'what was held is sent once the window is over: the claim is deleted' $out
    & $sum 'the claim is named from the random bytes, letters of a-z2-7' (& $mine ([ordered]@{ random = 'ffffffffffffffff' }))
    & $sum 'a push that failed puts its lines back and waits' (& $mine ([ordered]@{ send = $fail }))
    & $sum 'a failed push with no words is a failure too' (& $mine ([ordered]@{ send = [ordered]@{ ok = $false; error = $null } }))
    & $sum 'a failed push: what was held while it went comes after' (& $mine ([ordered]@{ send = [ordered]@{ ok = $false; error = 'HTTP 500'; during = @((New-NvHeldLine '2026-10-15T12:00:00.0000000Z' 'done' 'late' 9)) } }))
    & $sum 'shown at the PC: it went' (& $mine ([ordered]@{ send = [ordered]@{ ok = $false; error = 'you are at the PC, so the phone was left alone' } }))
    & $sum 'shown at the PC, the words in capitals' (& $mine ([ordered]@{ send = [ordered]@{ ok = $false; error = 'You Are At The PC, So The Phone Was Left Alone' } }))
    & $sum 'no phone channel: it went' (& $mine ([ordered]@{ send = [ordered]@{ ok = $false; error = 'no phone channel set up' } }))
    & $sum 'other words do not count as shown' (& $mine ([ordered]@{ send = [ordered]@{ ok = $false; error = 'no phone channel set up, really' } }))
    & $sum 'a failed push earlier was tried again' (& $mine ([ordered]@{ triedAgoMinutes = 6 }))
    & $sum 'a failed push 2 minutes ago waits' (& $mine ([ordered]@{ triedAgoMinutes = 2 }))
    & $sum 'a failed push 2 minutes ago, forced' (& $mine ([ordered]@{ triedAgoMinutes = 2; force = $true }))
    & $sum 'a failed push 2 minutes ago, forced, fails again' (& $mine ([ordered]@{ triedAgoMinutes = 2; force = $true; send = $fail }))
    & $sum 'still inside quiet hours: nothing is sent' ([ordered]@{ })
    & $sum 'quiet hours off: sent' (& $mine ([ordered]@{ config = (New-NvHeldConfig -Off) }))
    & $sum 'a summary already being sent: left alone' (& $mine ([ordered]@{ sending = $true }))
    & $sum 'data/held.lock held: nothing claimed, nothing sent' (& $mine ([ordered]@{ lockHeld = $true }))
    & $sum 'lines with no event are skipped: a file of those is dropped, no try' (& $mine ([ordered]@{ held = @('{"at":"x"}', 'not json', '{"event":""}') }))
    & $sum 'a file of blank lines is dropped, no try' (& $mine ([ordered]@{ heldText = "`n  `n" }))
    & $sum 'a held file that is empty is dropped' (& $mine ([ordered]@{ heldText = '' }))
    & $sum 'a claim of 5 minutes is not stale: left alone beside the held file' (& $mine ([ordered]@{ claims = @([ordered]@{ name = 'held-aaaaaaaa.sending'; lines = @($l1); ageMinutes = 5 }) }))
    & $sum 'a claim of 9 minutes alone is not waiting' (& $mine ([ordered]@{ held = $null; claims = @([ordered]@{ name = 'held-aaaaaaaa.sending'; lines = @($l1); ageMinutes = 9 }) }))
    & $sum 'a stale claim comes back in front, then all is claimed and sent' (& $mine ([ordered]@{ held = @($l2); claims = @([ordered]@{ name = 'held-aaaaaaaa.sending'; lines = @($l1); ageMinutes = 11 }) }))
    & $sum 'a stale claim comes back in front; the push fails' (& $mine ([ordered]@{ held = @($l2); send = $fail; claims = @([ordered]@{ name = 'held-aaaaaaaa.sending'; lines = @($l1); ageMinutes = 11 }) }))
    & $sum 'a stale claim alone is waiting' (& $mine ([ordered]@{ held = $null; send = $fail; claims = @([ordered]@{ name = 'held-aaaaaaaa.sending'; lines = @($l1); ageMinutes = 30 }) }))
    & $sum 'two stale claims, each put in front in turn' (& $mine ([ordered]@{ held = @((New-NvHeldLine '2026-10-15T12:00:00.0000000Z' 'done' 'rest' 7)); send = $fail; claims = @([ordered]@{ name = 'held-aaaaaaaa.sending'; lines = @($l1); ageMinutes = 11 }, [ordered]@{ name = 'held-bbbbbbbb.sending'; lines = @($l2); ageMinutes = 12 }) }))
    & $sum 'a stale claim with blank lines comes back without them' (& $mine ([ordered]@{ held = @($l2); send = $fail; claims = @([ordered]@{ name = 'held-aaaaaaaa.sending'; text = ($l1 + "`r`n`r`n"); ageMinutes = 11 }) }))
    & $sum 'a file that is not a claim by name is left alone' (& $mine ([ordered]@{ claims = @([ordered]@{ name = 'held-titles.json'; lines = @('{}'); ageMinutes = 60 }) }))
    & $sum 'the claim stays where the held lock is taken while the push goes' (& $mine ([ordered]@{ send = [ordered]@{ ok = $false; error = 'HTTP 500'; lockDuring = $true } }))
    & $sum 'the push went and the lock is taken meanwhile: the claim is still deleted' (& $mine ([ordered]@{ send = [ordered]@{ ok = $true; error = $null; lockDuring = $true } }))
} -Expect {
    param($In, $Name)
    $hfData = Enter-NvData $Name
    [IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson $In.config -Compress), $script:NvUtf8)
    if (Get-NvHas $In 'heldText') { [IO.File]::WriteAllText($script:ChatqHeldPath, [string]$In.heldText, $script:NvUtf8) }
    elseif ((Get-NvHas $In 'held') -and $null -ne $In.held) { [IO.File]::WriteAllText($script:ChatqHeldPath, ((@($In.held) -join "`n") + "`n"), $script:NvUtf8) }
    $hfSave = @{ Report = $script:ChatqAlertReport; Err = $script:ChatqLastAlertError; Tried = $script:ChatqSummaryTriedAt; Sending = $script:ChatqSendingSummary }
    $hfLock = $null
    # tool code asks New-ChatqRandomBytes and Send-ChatqAlert: these, in this
    # scope, are found before the tool's
    $hfRandom = if (Get-NvHas $In 'random') { ConvertFrom-NvHex ([string]$In.random) } else { [byte[]]@() }
    function New-ChatqRandomBytes { param([int]$Count) return , ([byte[]]$hfRandom[0..($Count - 1)]) }
    # Open-ChatqLock waits up to 3 s by Get-Date, which a case's clock holds
    # still: this one tries once, which is what a lock still held after the
    # 3 s comes to
    function Open-ChatqLock {
        param([string]$Path)
        try { return [System.IO.File]::Open($Path, 'OpenOrCreate', 'ReadWrite', 'None') } catch { return $null }
    }
    $hfSent = [System.Collections.Generic.List[object]]::new()
    $hfLockBox = @{ H = $null }
    function Send-ChatqAlert {
        param([string]$AlertEvent, [string]$Text, [int]$Priority)
        $names = @(Get-ChildItem -LiteralPath $script:ChatqData -Filter 'held-*.sending' -File | ForEach-Object { $_.Name })
        $hfSent.Add([ordered]@{ event = $AlertEvent; priority = $Priority; sending = [bool]$script:ChatqSendingSummary; claims = $names; held = [bool](Test-Path -LiteralPath $script:ChatqHeldPath) })
        if ($hfSend -and (Get-NvHas $hfSend 'during') -and $hfSend.during) {
            [IO.File]::AppendAllText($script:ChatqHeldPath, ((@($hfSend.during) -join "`n") + "`n"), $script:NvUtf8)
        }
        if ($hfSend -and (Get-NvHas $hfSend 'lockDuring') -and $hfSend.lockDuring) {
            $hfLockBox.H = [IO.File]::Open($script:ChatqHeldLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
        }
        $script:ChatqLastAlertError = $(if ($hfSend -and $hfSend.error) { [string]$hfSend.error } else { $null })
        return [bool]($hfSend -and $hfSend.ok)
    }
    $hfSend = if (Get-NvHas $In 'send') { $In.send } else { $null }
    $hfAns = [ordered]@{}
    try {
        Use-NvTimeZone 'Korea Standard Time' {
            Use-NvCulture 'en-US' {
                Use-NvClock ([string]$In.now) {
                    if (Get-NvHas $In 'claims') {
                        foreach ($c in @($In.claims)) {
                            $cp = Join-Path $script:ChatqData ([string]$c.name)
                            $ct = if (Get-NvHas $c 'text') { [string]$c.text } else { (@($c.lines) -join "`n") + "`n" }
                            [IO.File]::WriteAllText($cp, $ct, $script:NvUtf8)
                            [IO.File]::SetLastWriteTime($cp, (Get-Date).AddMinutes(-[int]$c.ageMinutes))
                        }
                    }
                    if ((Get-NvHas $In 'lockHeld') -and $In.lockHeld) {
                        $hfLock = [IO.File]::Open($script:ChatqHeldLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
                    }
                    $script:ChatqLastAlertError = $null
                    $script:ChatqSendingSummary = [bool]((Get-NvHas $In 'sending') -and $In.sending)
                    $hfTried = $null
                    if ((Get-NvHas $In 'triedAgoMinutes') -and $null -ne $In.triedAgoMinutes) { $hfTried = (Get-Date).AddMinutes(-[int]$In.triedAgoMinutes) }
                    $script:ChatqSummaryTriedAt = $hfTried
                    switch ([string]$In.op) {
                        'hold' {
                            # an empty list is false in an if: the function adds its
                            # line only to a report that holds one already
                            $hfReport = [System.Collections.Generic.List[string]]::new()
                            if ($In.seed) { $hfReport.Add('seed') }
                            $script:ChatqAlertReport = $hfReport
                            $hfCfg = Get-ChatqConfig
                            $hfJob = if ($null -ne $In.job) { $In.job.PSObject.Copy() } else { $null }
                            $hfR = Test-ChatqHoldAlert $hfCfg ([string]$In.event) ([string]$In.text) ([int]$In.priority) $hfJob -Loud:([bool]$In.loud)
                            $hfAns['held'] = [bool]$hfR
                            $hfAns['report'] = @($hfReport)
                            $hfAns['lastError'] = if ($script:ChatqLastAlertError) { [string]$script:ChatqLastAlertError } else { $null }
                        }
                        'summary' {
                            $hfR = if ((Get-NvHas $In 'force') -and $In.force) { Send-ChatqHeldSummary -Force } else { Send-ChatqHeldSummary }
                            $hfAns['returned'] = [bool]$hfR
                            $hfAns['sent'] = @($hfSent)
                            $hfAns['triedAt'] = if ($null -eq $script:ChatqSummaryTriedAt) { 'none' } elseif ($script:ChatqSummaryTriedAt -eq (Get-Date)) { 'now' } elseif ($null -ne $hfTried -and $script:ChatqSummaryTriedAt -eq $hfTried) { 'unchanged' } else { 'other' }
                        }
                        default { throw "no such op: $($In.op)" }
                    }
                    # the claim's age is read at this clock, inside the block
                    $hfAns['files'] = Get-NvHeldFiles $hfData
                }
            }
        }
    }
    finally {
        if ($hfLock) { $hfLock.Dispose() }
        if ($hfLockBox.H) { $hfLockBox.H.Dispose() }
        $script:ChatqAlertReport = $hfSave.Report
        $script:ChatqLastAlertError = $hfSave.Err
        $script:ChatqSummaryTriedAt = $hfSave.Tried
        $script:ChatqSendingSummary = $hfSave.Sending
    }
    return $hfAns
}
