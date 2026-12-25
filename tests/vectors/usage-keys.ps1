# tests/vectors/usage-keys.ps1: native/vectors/usage-keys.json, the keys the
# usage alerts leave in data/usage-alerts.json:
# Use-ChatqUsageAlertState's claim (the key with a UTC stamp, only when
# it is not there, the file pruned on every save), Send-ChatqUsageSoon for the
# lanes it finds due, and Send-ChatqUsageReset. The overlay and PowerShell
# read the file, and a key it holds is what keeps an alert from going twice.
# What a person reads - the alerts' text and the watcher log lines - is a Rust
# unit test (chatq-send/src/usage/tests.rs), so Send-ChatqAlert is a stub
# here that records the event, the priority and the usage kind it was asked
# for, and the text is not answered - but for a soon case with slots (the N
# the watcher runs with, 1 where it has none), whose words say how the jobs go
# and are answered as text.
# native/crates/chatq-send/tests/usage_keys_vectors.rs checks
# chatq_send::usage against it; the soon op also runs chatq-core's
# gates::usage_soon, which decides the lanes, as chatqd's loop does.
#
# Open-ChatqLock waits up to 3 s by Get-Date, which a case's clock holds
# still, so the stub here tries once: what a lock still held after the 3 s
# comes to.

function Get-NvUsageMin {
    # a stamp as whole minutes since 1970: what names one reset in a key
    param([string]$At)
    $s = [DateTimeOffset]::Parse($At, $script:NvInv, [System.Globalization.DateTimeStyles]::AssumeUniversal).ToUnixTimeSeconds()
    return [string][int64][math]::Floor($s / 60)
}

function New-NvUsageConfig {
    # config.json with a usage block of $Set's fields (a $null value drops),
    # or none
    param([System.Collections.IDictionary]$Set)
    if ($null -eq $Set) { return [ordered]@{} }
    $u = [ordered]@{}
    foreach ($k in @($Set.Keys)) { if ($null -ne $Set[$k]) { $u[$k] = $Set[$k] } }
    return [ordered]@{ usage = $u }
}

function New-NvUsageCase {
    # one case: KST, now 12:00Z, $More's keys over those
    param([string]$Name, [string]$Op, [System.Collections.IDictionary]$More)
    $in = [ordered]@{ op = $Op; utcOffsetMinutes = 540; now = '2026-10-15T12:00:00Z'; config = (New-NvUsageConfig $null) }
    if ($More) { foreach ($k in @($More.Keys)) { $in[$k] = $More[$k] } }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvUsageJob {
    # a job as the queue holds it, the fields the alerts read
    param([string]$Provider = 'claude', [string]$State = 'queued', $NotBefore = $null, $AccountHome = $null, [int]$Seq = 4, [string]$SessionId)
    $j = [ordered]@{ id = "j-$Seq"; seq = $Seq; state = $State; provider = $Provider; notBefore = $NotBefore; home = $AccountHome }
    if ($SessionId) { $j['sessionId'] = $SessionId }
    return $j
}

function Get-NvUsageFile {
    # data/usage-alerts.json as the answer: parsed, or its text where it does
    # not parse; null where there is none
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $text = [IO.File]::ReadAllText($Path, $script:NvUtf8)
    try { return (Read-NvJson $text) } catch { return [ordered]@{ raw = $text } }
}

Register-NvVector -Name 'usage-keys' -About ('The keys the usage alerts leave in data/usage-alerts.json: Use-ChatqUsageAlertState''s claim (op claim: ' +
    'the key, with the file as it was in file {json|text}), Send-ChatqUsageSoon (op soon: blocked [{lane, until, at, type}], queued jobs, ' +
    'usageSent the keys this process has recorded, soonTriedAgoMinutes, slots (a case that has it answers each sent alert''s text too)) and Send-ChatqUsageReset (op reset: job, was {until, type}, jobs ' +
    'the queue as read then), with Send-ChatqAlert stubbed. lockHeld takes data/usage-alerts.lock before the call. Each case is KST at ' +
    'now (12:00Z) over a config.json (usage block). claim answers {go (null when it threw), error (the lock''s words, else failed), ' +
    'file}; soon {sent [{event, priority, usageKind}], usageSent (the keys, ordinal case-blind order), triedAt none|now|unchanged, file}; ' +
    'reset {returned, sent, file}. file is usage-alerts.json parsed: the pruned, sorted state. The texts and log lines are Rust unit tests.') -Cases {
    $min = { param([string]$At) Get-NvUsageMin $At }
    $kfile = { param($Map) [ordered]@{ json = $Map } }

    # --- the claim and the save
    $cl = { param([string]$Name, [string]$Key, $More) $m = [ordered]@{ key = $Key }; if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }; New-NvUsageCase $Name 'claim' $m }
    $k1 = 's|claude|' + (& $min '2026-10-15T12:30:00Z')
    $k2 = 's|codex|' + (& $min '2026-10-15T13:00:00Z')
    $k3 = 'r|claude|' + (& $min '2026-10-15T11:00:00Z')
    & $cl 'a key is claimed once: the file made with it' $k1 $null
    & $cl 'the key stamped with the clock in UTC' $k1 ([ordered]@{ now = '2026-10-15T21:30:15.5Z' })
    & $cl 'a key already there is not claimed; the file is saved as it was' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ $k1 = '2026-10-15T11:00:00.0000000Z' })) })
    & $cl 'a key there in capitals is the same key' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ ($k1.ToUpper()) = '2026-10-15T11:00:00.0000000Z' })) })
    & $cl 'another key there: both are kept, the older first' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ $k2 = '2026-10-15T10:00:00.0000000Z' })) })
    & $cl 'keys come out by time sent, then by key' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ $k2 = '2026-10-15T11:00:00.0000000Z'; $k3 = '2026-10-15T09:00:00.0000000Z'; ('s|claude|' + (& $min '2026-10-15T13:30:00Z')) = '2026-10-15T11:00:00.0000000Z' })) })
    & $cl 'a stamp written with an offset is read and saved in UTC' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ $k2 = '2026-10-15T20:00:00+09:00' })) })
    & $cl 'a stamp with no zone is read as this PC''s time' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ $k2 = '2026-10-15T20:00:00' })) })
    & $cl 'a value that is no time leaves its key out' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ $k2 = 'soon'; $k3 = $null })) })
    & $cl 'a value that is a number leaves its key out' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ $k2 = 1760529600 })) })
    & $cl 'a file that is not JSON is as none' $k1 ([ordered]@{ file = [ordered]@{ text = '{not json' } })
    & $cl 'an empty file is as none' $k1 ([ordered]@{ file = [ordered]@{ text = '' } })
    & $cl 'a file of blanks is as none' $k1 ([ordered]@{ file = [ordered]@{ text = "  `n " } })
    & $cl 'a file that is a list is as none, but a list of one on pwsh 7' $k1 ([ordered]@{ file = [ordered]@{ text = ('[{"' + $k2 + '":"2026-10-15T11:00:00.0000000Z"}]') } })
    & $cl 'a file that is a number is as none' $k1 ([ordered]@{ file = [ordered]@{ text = '5' } })
    & $cl 'a key whose reset passed 25 hours ago is dropped on the save' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ ('r|claude|' + (& $min '2026-10-14T11:00:00Z')) = '2026-10-14T10:00:00.0000000Z' })) })
    & $cl 'a key whose reset passed 23 hours ago is kept' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ ('r|claude|' + (& $min '2026-10-14T13:00:00Z')) = '2026-10-14T10:00:00.0000000Z' })) })
    & $cl 'a 5-hour window with no reset time: dropped 5 hours after' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ 't|Claude||5h|90|x' = '2026-10-15T06:00:00.0000000Z'; 't|Codex||5h|90|x' = '2026-10-15T08:00:00.0000000Z' })) })
    & $cl 'a 5-hour window of an account: its label is the third from the end' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ 't|Claude|C:\acct|5h|90|x' = '2026-10-15T06:00:00.0000000Z'; 't|Claude|C:\acct|5h|75|x' = '2026-10-15T09:00:00.0000000Z' })) })
    & $cl 'any other window with no reset time lives 7 days' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ 't|Claude||week|90|x' = '2026-10-09T13:00:00.0000000Z'; 't|Claude||week|75|x' = '2026-10-08T11:00:00.0000000Z'; 't|Codex||Opus week|90|x' = '2026-10-10T11:00:00.0000000Z' })) })
    & $cl 'an x key whose label cannot be told is a week' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ 'x' = '2026-10-10T11:00:00.0000000Z'; 'a|5h|x' = '2026-10-10T11:00:00.0000000Z'; 'a|5h|x2|x' = '2026-10-15T01:00:00.0000000Z' })) })
    & $cl 'the x of a threshold key is tried in capitals too' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ 'T|Claude||5H|90|X' = '2026-10-15T06:00:00.0000000Z' })) })
    & $cl 'a key that ends in neither is kept for good' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ 'other' = '2026-01-01T00:00:00.0000000Z'; 'ends|' = '2026-01-01T00:00:00.0000000Z'; 'a|12ab' = '2026-01-01T00:00:00.0000000Z' })) })
    & $cl 'a key that is a reset in minutes is judged by it, whatever it is called' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ '100' = '2026-10-15T06:00:00.0000000Z'; 'whatever|0' = '2026-10-15T06:00:00.0000000Z' })) })
    & $cl 'a key whose reset is out of range makes the save throw: nothing is claimed' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ 's|claude|99999999999999' = '2026-10-15T11:00:00.0000000Z' })) })
    & $cl 'a key that is a very long number makes the save throw too' $k1 ([ordered]@{ file = (& $kfile ([ordered]@{ 's|claude|99999999999999999999999999' = '2026-10-15T11:00:00.0000000Z' })) })
    $many = [ordered]@{}
    foreach ($n in 1..205) { $many[('s|claude|' + (& $min '2026-10-16T12:00:00Z') + '.' + $n)] = ([datetime]::Parse('2026-10-15T00:00:00Z', $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).AddMinutes($n).ToUniversalTime().ToString('o')) }
    & $cl '205 keys and one more: 200 kept, the oldest going' $k1 ([ordered]@{ file = (& $kfile $many) })
    & $cl 'data/usage-alerts.lock held by another process: an error, the file as it was' $k1 ([ordered]@{ lockHeld = $true; file = (& $kfile ([ordered]@{ $k2 = '2026-10-15T11:00:00.0000000Z' })) })
    & $cl 'the lock held and no file: none made' $k1 ([ordered]@{ lockHeld = $true })

    # --- Send-ChatqUsageSoon
    $so = { param([string]$Name, $Blocked, $Queued, $More) $m = [ordered]@{ blocked = @($Blocked); queued = @($Queued); usageSent = @() }; if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }; New-NvUsageCase $Name 'soon' $m }
    $blk = { param([string]$Lane = 'claude', [string]$Until = '2026-10-15T12:08:00Z', $At = '2026-10-15T11:00:00Z', $Type = 'usage limit') [ordered]@{ lane = $Lane; until = $Until; at = $At; type = $Type } }
    $b8 = & $blk
    $key8 = 's|claude|' + (& $min '2026-10-15T12:08:00Z')
    $one = New-NvUsageJob
    $two = @((New-NvUsageJob), (New-NvUsageJob -Seq 5))
    & $so 'a lane 8 minutes from its reset with a job queued: one alert, its key claimed' $b8 $one $null
    & $so 'two jobs queued: still one alert' $b8 $two $null
    & $so 'a reset exactly at the lead (10 minutes) is due' (& $blk 'claude' '2026-10-15T12:10:00Z') $one $null
    & $so 'a reset 11 minutes away is not due yet' (& $blk 'claude' '2026-10-15T12:11:00Z') $one $null
    & $so 'a reset 20 minutes away: nothing yet' (& $blk 'claude' '2026-10-15T12:20:00Z') $one $null
    & $so 'a wait of exactly 30 minutes counts' (& $blk 'claude' '2026-10-15T12:08:00Z' '2026-10-15T11:38:00Z') $one $null
    & $so 'a wait of 29 minutes is a guess: no alert' (& $blk 'claude' '2026-10-15T12:08:00Z' '2026-10-15T11:39:00Z') $one $null
    & $so 'a block with no time it began: no alert' (& $blk 'claude' '2026-10-15T12:08:00Z' $null) $one $null
    & $so 'a block that ended: no alert' (& $blk 'claude' '2026-10-15T11:59:00Z') $one $null
    & $so 'a block that ends this minute: no alert' (& $blk 'claude' '2026-10-15T12:00:00Z') $one $null
    & $so 'a probe that failed is no limit' (& $blk 'claude' '2026-10-15T12:08:00Z' '2026-10-15T11:00:00Z' 'probe failed') $one $null
    & $so 'a login needed is no limit' (& $blk 'claude' '2026-10-15T12:08:00Z' '2026-10-15T11:00:00Z' 'login needed') $one $null
    & $so 'an overload is no limit, in capitals too' (& $blk 'claude' '2026-10-15T12:08:00Z' '2026-10-15T11:00:00Z' 'Overloaded') $one $null
    & $so 'a block with no type is a limit' (& $blk 'claude' '2026-10-15T12:08:00Z' '2026-10-15T11:00:00Z' $null) $one $null
    & $so 'a job held past the reset by its own time is not counted: no alert' $b8 (New-NvUsageJob -NotBefore '2026-10-15T13:00:00Z') $null
    & $so 'a job held until before the reset is counted' $b8 (New-NvUsageJob -NotBefore '2026-10-15T12:05:00Z') $null
    & $so 'one of two jobs held past the reset: the alert goes for the other' $b8 @((New-NvUsageJob -NotBefore '2026-10-15T13:00:00Z'), (New-NvUsageJob -Seq 5)) $null
    & $so 'a job of another provider is not in the lane' $b8 (New-NvUsageJob -Provider 'codex') $null
    & $so 'a job running is not queued' $b8 (New-NvUsageJob -State 'running') $null
    & $so 'no job queued: no alert' $b8 @() $null
    & $so 'a provider in capitals is the same lane' $b8 (New-NvUsageJob -Provider 'Claude') $null
    & $so 'an account''s lane: its key names the account' (& $blk 'claude|C:\acct') (New-NvUsageJob -AccountHome 'C:\acct') $null
    & $so 'an account''s lane is not the provider''s own' (& $blk 'claude|C:\acct') (New-NvUsageJob) $null
    & $so 'a codex lane' (& $blk 'codex') (New-NvUsageJob -Provider 'codex') $null
    & $so 'the key already in the file: marked sent, no alert, the file saved' $b8 $one ([ordered]@{ file = (& $kfile ([ordered]@{ $key8 = '2026-10-15T11:50:00.0000000Z' })) })
    & $so 'the key already in the file in capitals' $b8 $one ([ordered]@{ file = (& $kfile ([ordered]@{ ($key8.ToUpper()) = '2026-10-15T11:50:00.0000000Z' })) })
    & $so 'the key in the file with a value that is no time is not there' $b8 $one ([ordered]@{ file = (& $kfile ([ordered]@{ $key8 = 'sent' })) })
    & $so 'the key already sent by this process: left alone, the file untouched' $b8 $one ([ordered]@{ usageSent = @($key8) })
    & $so 'the key sent by this process in capitals' $b8 $one ([ordered]@{ usageSent = @($key8.ToUpper()) })
    & $so 'another reset''s key sent: this one still goes' $b8 $one ([ordered]@{ usageSent = @('s|claude|1') })
    & $so 'a failed try 2 minutes ago holds the lane' $b8 $one ([ordered]@{ soonTriedAgoMinutes = 2 })
    & $so 'a failed try 6 minutes ago is over' $b8 $one ([ordered]@{ soonTriedAgoMinutes = 6 })
    & $so 'a claim that cannot be had: no alert, the key not marked sent, a try noted' $b8 $one ([ordered]@{ lockHeld = $true })
    & $so 'a claim that cannot be had keeps the file as it was' $b8 $one ([ordered]@{ lockHeld = $true; file = (& $kfile ([ordered]@{ 's|codex|1' = '2026-10-15T11:50:00.0000000Z' })) })
    & $so 'soon: a file that is not JSON is as none' $b8 $one ([ordered]@{ file = [ordered]@{ text = '{not json' } })
    & $so 'the save prunes what is old as it claims' $b8 $one ([ordered]@{ file = (& $kfile ([ordered]@{ ('r|claude|' + (& $min '2026-10-14T11:00:00Z')) = '2026-10-14T10:00:00.0000000Z'; 't|Claude||5h|90|x' = '2026-10-15T01:00:00.0000000Z' })) })
    & $so 'reset alerts off: nothing' $b8 $one ([ordered]@{ config = (New-NvUsageConfig ([ordered]@{ reset = $false })) })
    & $so 'reset as the text false is not off' $b8 $one ([ordered]@{ config = (New-NvUsageConfig ([ordered]@{ reset = 'false' })) })
    # N jobs side by side: how they go, said in the text
    $chats = { param([int]$N, [string[]]$Sessions) @(1..$N | ForEach-Object { if ($Sessions) { New-NvUsageJob -Seq (3 + $_) -SessionId $Sessions[$_ - 1] } else { New-NvUsageJob -Seq (3 + $_) } }) }
    & $so 'slots 1: two queued, one at a time' $b8 $two ([ordered]@{ slots = 1 })
    & $so 'slots 3: three queued of three chats, three at once' $b8 (& $chats 3 @('a', 'b', 'c')) ([ordered]@{ slots = 3 })
    & $so 'slots 3: five queued of five chats, three at a time' $b8 (& $chats 5 @('a', 'b', 'c', 'd', 'e')) ([ordered]@{ slots = 3 })
    & $so 'slots 3: two queued of one chat, one at a time' $b8 (& $chats 2 @('a', 'A')) ([ordered]@{ slots = 3 })
    & $so 'slots 3: three queued of two chats, two at once' $b8 (& $chats 3 @('a', 'b', 'B')) ([ordered]@{ slots = 3 })
    & $so 'slots 2: two with no session are two chats, two at once' $b8 $two ([ordered]@{ slots = 2 })
    & $so 'slots 3: one queued, it goes then' $b8 $one ([ordered]@{ slots = 3 })
    & $so 'slots 8: three of three chats, three at once' $b8 (& $chats 3 @('a', 'b', 'c')) ([ordered]@{ slots = 8 })
    & $so 'soonMinutes 0: nothing' $b8 $one ([ordered]@{ config = (New-NvUsageConfig ([ordered]@{ soonMinutes = 0 })) })
    & $so 'soonMinutes 20 with a reset 15 away: due' (& $blk 'claude' '2026-10-15T12:15:00Z') $one ([ordered]@{ config = (New-NvUsageConfig ([ordered]@{ soonMinutes = 20 })) })
    & $so 'soonMinutes 5 with a reset 8 away: not yet' $b8 $one ([ordered]@{ config = (New-NvUsageConfig ([ordered]@{ soonMinutes = 5 })) })
    & $so 'soonMinutes 121 is no setting: 10' (& $blk 'claude' '2026-10-15T12:15:00Z') $one ([ordered]@{ config = (New-NvUsageConfig ([ordered]@{ soonMinutes = 121 })) })
    & $so 'soonMinutes as text' $b8 $one ([ordered]@{ config = (New-NvUsageConfig ([ordered]@{ soonMinutes = 'ten' })) })
    & $so 'two lanes, one due and one far: one alert' @($b8, (& $blk 'codex' '2026-10-15T12:30:00Z')) @((New-NvUsageJob), (New-NvUsageJob -Provider 'codex' -Seq 6)) $null

    # --- Send-ChatqUsageReset
    $re = { param([string]$Name, $Job, $Was, $Jobs, $More) $m = [ordered]@{ job = $Job; was = $Was; jobs = @($Jobs) }; if ($More) { foreach ($k in @($More.Keys)) { $m[$k] = $More[$k] } }; New-NvUsageCase $Name 'reset' $m }
    $was = [ordered]@{ until = '2026-10-15T11:50:00Z'; type = 'usage limit' }
    $rkey = 'r|claude|' + (& $min '2026-10-15T11:50:00Z')
    $q2 = @((New-NvUsageJob), (New-NvUsageJob -Seq 5))
    & $re 'a lane that was limited, two queued: the reset alert, its key claimed' (New-NvUsageJob) $was $q2 $null
    & $re 'three queued: still one alert' (New-NvUsageJob) $was @((New-NvUsageJob), (New-NvUsageJob -Seq 5), (New-NvUsageJob -Seq 6)) $null
    & $re 'one queued: the started alert says it' (New-NvUsageJob) $was @((New-NvUsageJob)) $null
    & $re 'none queued' (New-NvUsageJob) $was @() $null
    & $re 'a job running and one queued is one' (New-NvUsageJob) $was @((New-NvUsageJob), (New-NvUsageJob -State 'running' -Seq 5)) $null
    & $re 'two queued in another lane do not count' (New-NvUsageJob) $was @((New-NvUsageJob), (New-NvUsageJob -Provider 'codex' -Seq 5), (New-NvUsageJob -Provider 'codex' -Seq 6)) $null
    & $re 'reset: a provider in capitals is the same lane' (New-NvUsageJob) $was @((New-NvUsageJob), (New-NvUsageJob -Provider 'CLAUDE' -Seq 5)) $null
    & $re 'an account''s lane: two queued in it, its key names it' (New-NvUsageJob -AccountHome 'C:\acct') $was @((New-NvUsageJob -AccountHome 'C:\acct'), (New-NvUsageJob -AccountHome 'C:\acct' -Seq 5), (New-NvUsageJob -Seq 6)) $null
    & $re 'an account''s lane with one queued in it' (New-NvUsageJob -AccountHome 'C:\acct') $was @((New-NvUsageJob -AccountHome 'C:\acct'), (New-NvUsageJob -Seq 5), (New-NvUsageJob -Seq 6)) $null
    & $re 'reset: a codex lane' (New-NvUsageJob -Provider 'codex') ([ordered]@{ until = '2026-10-15T11:50:00Z'; type = 'usage limit' }) @((New-NvUsageJob -Provider 'codex'), (New-NvUsageJob -Provider 'codex' -Seq 5)) $null
    & $re 'reset: a block with no type is a limit' (New-NvUsageJob) ([ordered]@{ until = '2026-10-15T11:50:00Z'; type = $null }) $q2 $null
    & $re 'reset: a probe that failed is no limit' (New-NvUsageJob) ([ordered]@{ until = '2026-10-15T11:50:00Z'; type = 'probe failed' }) $q2 $null
    & $re 'reset: a login needed is no limit' (New-NvUsageJob) ([ordered]@{ until = '2026-10-15T11:50:00Z'; type = 'login needed' }) $q2 $null
    & $re 'reset: an overload is no limit, in capitals too' (New-NvUsageJob) ([ordered]@{ until = '2026-10-15T11:50:00Z'; type = 'OVERLOADED' }) $q2 $null
    & $re 'a block with no end is no limit' (New-NvUsageJob) ([ordered]@{ until = $null; type = 'usage limit' }) $q2 $null
    & $re 'no block at all' (New-NvUsageJob) $null $q2 $null
    & $re 'reset: reset alerts off' (New-NvUsageJob) $was $q2 ([ordered]@{ config = (New-NvUsageConfig ([ordered]@{ reset = $false })) })
    & $re 'reset alerts off by another setting left on' (New-NvUsageJob) $was $q2 ([ordered]@{ config = (New-NvUsageConfig ([ordered]@{ alerts = $false })) })
    & $re 'reset: the key already in the file: no alert, the file saved' (New-NvUsageJob) $was $q2 ([ordered]@{ file = (& $kfile ([ordered]@{ $rkey = '2026-10-15T11:55:00.0000000Z' })) })
    & $re 'reset: the key in the file in capitals' (New-NvUsageJob) $was $q2 ([ordered]@{ file = (& $kfile ([ordered]@{ ($rkey.ToUpper()) = '2026-10-15T11:55:00.0000000Z' })) })
    & $re 'another reset''s key in the file: this one goes' (New-NvUsageJob) $was $q2 ([ordered]@{ file = (& $kfile ([ordered]@{ 'r|claude|1' = '2026-10-15T11:55:00.0000000Z'; ('s|claude|' + (& $min '2026-10-15T11:50:00Z')) = '2026-10-15T11:55:00.0000000Z' })) })
    & $re 'reset: a claim that cannot be had: no alert' (New-NvUsageJob) $was $q2 ([ordered]@{ lockHeld = $true })
    & $re 'a reset more than a day ago: the key is pruned as it is claimed' (New-NvUsageJob) ([ordered]@{ until = '2026-10-14T10:00:00Z'; type = 'usage limit' }) $q2 $null
    & $re 'a block that ends in the future' (New-NvUsageJob) ([ordered]@{ until = '2026-10-15T12:30:00Z'; type = 'usage limit' }) $q2 $null
    & $re 'a block''s end with seconds is cut to the minute in the key' (New-NvUsageJob) ([ordered]@{ until = '2026-10-15T11:50:59Z'; type = 'usage limit' }) $q2 $null
} -Expect {
    param($In, $Name)
    $ukData = Enter-NvData $Name
    [IO.File]::WriteAllText($script:ChatqConfigPath, (ConvertTo-NvJson $In.config -Compress), $script:NvUtf8)
    if ((Get-NvHas $In 'file') -and $null -ne $In.file) {
        # as text: an empty one is no bytes, which WriteAllBytes does not take
        $ukText = if (Get-NvHas $In.file 'text') { [string]$In.file.text } else { ConvertTo-NvJson $In.file.json -Compress }
        [IO.File]::WriteAllText($script:ChatqUsageAlertPath, $ukText, $script:NvUtf8)
    }
    $ukSave = @{ Sent = $script:ChatqUsageSent; Tried = $script:ChatqSoonTriedAt }
    $ukLock = $null
    # tool code asks Open-ChatqLock, Send-ChatqAlert, Write-ChatqWatchLog and
    # Get-ChatqJobs: these, in this scope, are found before the tool's
    function Open-ChatqLock {
        param([string]$Path)
        try { return [System.IO.File]::Open($Path, 'OpenOrCreate', 'ReadWrite', 'None') } catch { return $null }
    }
    $ukAsked = [System.Collections.Generic.List[object]]::new()
    $ukWithText = (Get-NvHas $In 'slots')
    function Send-ChatqAlert {
        param([string]$AlertEvent, [string]$Text, [int]$Priority, [string]$UsageKind)
        $e = [ordered]@{ event = $AlertEvent; priority = $Priority; usageKind = $UsageKind }
        if ($ukWithText) { $e['text'] = $Text }
        $ukAsked.Add($e)
        return $true
    }
    function Write-ChatqWatchLog { param([string]$Text) }
    $ukJobs = if (Get-NvHas $In 'jobs') { @($In.jobs | ForEach-Object { $_.PSObject.Copy() }) } else { @() }
    function Get-ChatqJobs { return $ukJobs }
    $ukAns = [ordered]@{}
    try {
        Use-NvTimeZone 'Korea Standard Time' {
            Use-NvCulture 'en-US' {
                Use-NvClock ([string]$In.now) {
                    if ((Get-NvHas $In 'lockHeld') -and $In.lockHeld) {
                        $ukLock = [IO.File]::Open($script:ChatqUsageAlertLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
                    }
                    $ukDate = { param($s) [datetime]::Parse([string]$s, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime() }
                    switch ([string]$In.op) {
                        'claim' {
                            $ukKey = [string]$In.key
                            $ukStamp = (Get-Date).ToUniversalTime().ToString('o')
                            try {
                                $ukGo = Use-ChatqUsageAlertState { param($st) if ($st.ContainsKey($ukKey)) { $false } else { $st[$ukKey] = $ukStamp; $true } } (Get-Date)
                                $ukErr = $null
                            }
                            catch {
                                $ukGo = $null
                                $ukErr = if ($_.Exception.Message -like 'data/*held by another process') { $_.Exception.Message } else { 'failed' }
                            }
                            $ukAns['go'] = $(if ($null -eq $ukGo) { $null } else { [bool]$ukGo })
                            $ukAns['error'] = $ukErr
                        }
                        'soon' {
                            $script:ChatqUsageSent = @{}
                            foreach ($k in @($In.usageSent)) { $script:ChatqUsageSent[[string]$k] = $true }
                            $ukTried = $null
                            if ((Get-NvHas $In 'soonTriedAgoMinutes') -and $null -ne $In.soonTriedAgoMinutes) { $ukTried = (Get-Date).AddMinutes(-[int]$In.soonTriedAgoMinutes) }
                            $script:ChatqSoonTriedAt = $ukTried
                            $ukW = @{ blocked = @{} }
                            foreach ($b in @($In.blocked)) {
                                $ukB = [pscustomobject]@{ Until = (& $ukDate $b.until); Type = $(if ($null -ne $b.type) { [string]$b.type } else { $null }); Source = 'probe' }
                                if ($null -ne $b.at) { $ukB | Add-Member -NotePropertyName At -NotePropertyValue (& $ukDate $b.at) -Force }
                                $ukW.blocked[[string]$b.lane] = $ukB
                            }
                            $ukQueued = @($In.queued | ForEach-Object { $_.PSObject.Copy() })
                            $null = Send-ChatqUsageSoon $ukW $ukQueued -Slots $(if (Get-NvHas $In 'slots') { [int]$In.slots } else { 1 })
                            $ukAns['sent'] = @($ukAsked)
                            $ukKeys = @($script:ChatqUsageSent.Keys | ForEach-Object { [string]$_ })
                            [Array]::Sort($ukKeys, [StringComparer]::OrdinalIgnoreCase)
                            $ukAns['usageSent'] = $ukKeys
                            $ukAns['triedAt'] = if ($null -eq $script:ChatqSoonTriedAt) { 'none' } elseif ($script:ChatqSoonTriedAt -eq (Get-Date)) { 'now' } elseif ($null -ne $ukTried -and $script:ChatqSoonTriedAt -eq $ukTried) { 'unchanged' } else { 'other' }
                        }
                        'reset' {
                            $ukWas = if ($null -eq $In.was) { $null } else { [pscustomobject]@{ Until = $(if ($null -ne $In.was.until) { & $ukDate $In.was.until } else { $null }); Type = $(if ($null -ne $In.was.type) { [string]$In.was.type } else { $null }) } }
                            $ukJob = $In.job.PSObject.Copy()
                            $ukAns['returned'] = [bool](Send-ChatqUsageReset @{} $ukJob $ukWas)
                            $ukAns['sent'] = @($ukAsked)
                        }
                        default { throw "no such op: $($In.op)" }
                    }
                    $ukAns['file'] = Get-NvUsageFile $script:ChatqUsageAlertPath
                }
            }
        }
    }
    finally {
        if ($ukLock) { $ukLock.Dispose() }
        $script:ChatqUsageSent = $ukSave.Sent
        $script:ChatqSoonTriedAt = $ukSave.Tried
    }
    return $ukAns
}
