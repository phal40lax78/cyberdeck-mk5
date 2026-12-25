# tests/vectors/auto-streak.ps1: native/vectors/auto-streak.json.
# The auto-continue streak a
# run's end steps: Step-ChatqAutoStreak and Get-ChatqAutoStopText
# (src/auto-continue.ps1), over data/auto-continue.json. Read by
# native/crates/chatq-core/tests/auto_streak_vectors.rs, which gives
# chatq_core::autostreak the same inputs. input.kind:
#
#   streak  the real Step-ChatqAutoStreak over input.job, with data/auto-
#           continue.json holding input.auto and data/config.json holding
#           input.config (null: no file). Get-ChatqLastTurn is stood in for by
#           input.last (none: no turn, throws, or a turn {limit, overloaded,
#           uuid, at}: its reader is the overlay's and has its own vector,
#           overlay-cutoff.json) and Write-ChatqWatchLog is recorded; Get-ChatqCutKey,
#           Get-ChatqAutoConfig, Update-ChatqAutoState and the lock are real.
#           input.hold holds data/auto-continue.lock open, so the step waits
#           its 3 s out. The answer is what it returned, the calls in order,
#           whether the file's text changed, and the file read back (never
#           as text: 5.1 and pwsh 7 space ConvertTo-Json differently) with the
#           order of its chats' and streak's names.
#   text    the real Get-ChatqAutoStopText over input.job.
#
# The world: the zone Korea Standard Time (+9), no clock (Open-ChatqLock's
# 3 s are the real clock's, which a held lock needs).

$script:NvAsZone = 'Korea Standard Time'

function New-NvAsJob($More, [string[]]$Drop = @()) {
    # an auto job that failed, as the run's end holds it
    $j = [ordered]@{
        id = '20261015-120000-ab12'; seq = 7; kind = 'continue'; title = 'Fix the build'; sessionId = 's1'
        auto = $true; state = 'failed'; path = 'C:\chats\s1.jsonl'; cutUuid = 'cut-1'
    }
    if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
    foreach ($k in $Drop) { $j.Remove($k) }
    return $j
}

function New-NvAsLast([string]$Kind = 'turn', [bool]$Limit = $true, [bool]$Over = $false, $Uuid = 'u-9', $At = $null) {
    return [ordered]@{ kind = $Kind; limit = $Limit; overloaded = $Over; uuid = $Uuid; at = $At }
}

function New-NvAsFile($Streak, $Chats = '{}', $Since = 'null', $Noticed = 'false', $Told = 'false') {
    # data/auto-continue.json as the tools write it, from the parts' JSON text
    return "{`"v`":1,`"since`":$Since,`"noticed`":$Noticed,`"told`":$Told,`"chats`":$Chats,`"streak`":$Streak}"
}

function ConvertTo-NvAsPlain($V) {
    # a value Read-NvJson gave as the same value in ordered dictionaries and lists
    if ($null -eq $V) { return $null }
    if ($V -is [System.Management.Automation.PSCustomObject]) {
        $o = [ordered]@{}
        foreach ($p in $V.PSObject.Properties) { $o[$p.Name] = ConvertTo-NvAsPlain $p.Value }
        return $o
    }
    if ($V -is [array]) { return , @($V | ForEach-Object { ConvertTo-NvAsPlain $_ }) }
    return $V
}

function Invoke-NvAsStreak($In, [string]$Case) {
    $asCalls = [System.Collections.Generic.List[object]]::new()
    function Get-ChatqLastTurn {
        param([string]$Path)
        $asCalls.Add([ordered]@{ call = 'Get-ChatqLastTurn'; path = $Path })
        if ($In.last.kind -eq 'throws') { throw 'the transcript cannot be read' }
        if ($In.last.kind -eq 'none') { return $null }
        return [pscustomobject]@{
            Uuid = $In.last.uuid; Limit = [bool]$In.last.limit; Overloaded = [bool]$In.last.overloaded
            At = $(if ($In.last.at) { ConvertTo-ChatqDate ([string]$In.last.at) } else { $null })
        }
    }
    function Write-ChatqWatchLog {
        param([string]$Text)
        $asCalls.Add([ordered]@{ call = 'Write-ChatqWatchLog'; text = $Text })
    }
    $null = Enter-NvData $Case
    $script:ChatqAutoCache = $null
    $asData = $script:ChatqData
    $asEnc = $script:NvUtf8
    if ($null -ne $In.config) { [IO.File]::WriteAllText($script:ChatqConfigPath, [string]$In.config, $asEnc) }
    if ($null -ne $In.auto) { [IO.File]::WriteAllText($script:ChatqAutoPath, [string]$In.auto, $asEnc) }
    $asBefore = if (Test-Path -LiteralPath $script:ChatqAutoPath) { [IO.File]::ReadAllText($script:ChatqAutoPath, $asEnc) } else { $null }
    $asHold = $null
    if ($In.hold) { $asHold = [System.IO.File]::Open($script:ChatqAutoLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
    $script:NvAsGot = $null
    try {
        Use-NvTimeZone $script:NvAsZone { $script:NvAsGot = Step-ChatqAutoStreak $In.job }
    }
    finally { if ($asHold) { $asHold.Dispose() } }
    $asAfter = if (Test-Path -LiteralPath $script:ChatqAutoPath) { [IO.File]::ReadAllText($script:ChatqAutoPath, $asEnc) } else { $null }
    $asFile = $null
    $asChats = @()
    $asStreak = @()
    if ($null -ne $asAfter) {
        $asFile = ConvertTo-NvAsPlain (Read-NvJson $asAfter)
        if ($asFile -is [System.Collections.IDictionary]) {
            if ($asFile['chats'] -is [System.Collections.IDictionary]) { $asChats = @($asFile['chats'].Keys | ForEach-Object { [string]$_ }) }
            if ($asFile['streak'] -is [System.Collections.IDictionary]) { $asStreak = @($asFile['streak'].Keys | ForEach-Object { [string]$_ }) }
        }
    }
    return [ordered]@{
        returned = [bool]$script:NvAsGot; calls = @($asCalls); written = ($asAfter -cne $asBefore)
        file = $asFile; chatNames = @($asChats); streakNames = @($asStreak)
    }
}

Register-NvVector -Name 'auto-streak' -About 'The auto-continue streak a run''s end steps (src/auto-continue.ps1). input.kind: streak (Step-ChatqAutoStreak of job, over data/auto-continue.json holding auto and data/config.json holding config, null for no file; Get-ChatqLastTurn stood in for by last {kind none, throws or turn, limit, overloaded, uuid, at}, Write-ChatqWatchLog recorded; hold keeps data/auto-continue.lock open) -> {returned, calls, written (the file''s text changed), file (read back, as plain values), chatNames, streakNames (in the file''s order)}; text (Get-ChatqAutoStopText of job) -> {value}. The zone is Korea Standard Time. Rust: autostreak' -Cases {
    function New-NvAsCase([string]$Name, $Job, $Auto = $null, $Last = $null, $Config = $null, [bool]$Hold = $false) {
        if (-not $Last) { $Last = New-NvAsLast }
        [ordered]@{ name = "streak: $Name"; input = [ordered]@{ kind = 'streak'; job = $Job; auto = $Auto; config = $Config; last = $Last; hold = $Hold } }
    }
    $s1 = New-NvAsFile '{"s1":{"n":1,"uuid":"cut-1"}}'
    # --- which jobs step it ------------------------------------------------------
    New-NvAsCase 'a job that is not auto' (New-NvAsJob @{ auto = $false }) $s1
    New-NvAsCase 'a job with no auto field' (New-NvAsJob $null @('auto')) $s1
    New-NvAsCase 'auto as null' (New-NvAsJob @{ auto = $null }) $s1
    New-NvAsCase 'auto as empty text' (New-NvAsJob @{ auto = '' }) $s1
    New-NvAsCase 'auto as zero' (New-NvAsJob @{ auto = 0 }) $s1
    New-NvAsCase 'auto as text counts' (New-NvAsJob @{ auto = 'yes' }) $s1
    New-NvAsCase 'auto as the text false counts' (New-NvAsJob @{ auto = 'false' }) $s1
    New-NvAsCase 'auto as 1 counts' (New-NvAsJob @{ auto = 1 }) $s1
    New-NvAsCase 'no session' (New-NvAsJob @{ sessionId = $null }) $s1
    New-NvAsCase 'an empty session' (New-NvAsJob @{ sessionId = '' }) $s1
    New-NvAsCase 'no session field' (New-NvAsJob $null @('sessionId')) $s1
    foreach ($st in 'queued', 'running', 'needs-input', 'cancelled', 'waiting', '') {
        New-NvAsCase "state '$st' does nothing" (New-NvAsJob @{ state = $st }) $s1
    }
    New-NvAsCase 'no state' (New-NvAsJob $null @('state')) $s1
    # --- done clears the streak --------------------------------------------------
    New-NvAsCase 'done, a streak to clear' (New-NvAsJob @{ state = 'done' }) $s1
    New-NvAsCase 'done in capitals' (New-NvAsJob @{ state = 'DONE' }) $s1
    New-NvAsCase 'done, no file' (New-NvAsJob @{ state = 'done' })
    New-NvAsCase 'done, no streak for the chat: not written' (New-NvAsJob @{ state = 'done' }) (New-NvAsFile '{"other":{"n":2,"uuid":"x"}}')
    New-NvAsCase 'done, the file as a person laid it out: not written' (New-NvAsJob @{ state = 'done' }) "{`n  `"streak`": {},`n  `"v`": 1`n}"
    New-NvAsCase 'done clears one of three and keeps the rest of the file' (New-NvAsJob @{ state = 'done'; sessionId = 'b' }) (New-NvAsFile '{"c":{"n":1,"uuid":"x"},"b":{"n":2,"uuid":"y"},"a":{"n":1,"uuid":null}}' '{"k":{"auto":"always","at":"yesterday","title":"Keep me"},"j":{"auto":"never","at":"","title":""}}' '"2026-10-14T00:00:00.0000000Z"' 'true' 'true')
    New-NvAsCase 'done, the chat in another case' (New-NvAsJob @{ state = 'done'; sessionId = 'S1' }) $s1
    New-NvAsCase 'done, a bare number streak' (New-NvAsJob @{ state = 'done' }) (New-NvAsFile '{"s1":2}')
    New-NvAsCase 'done, a streak that will not cast: nothing happens' (New-NvAsJob @{ state = 'done' }) (New-NvAsFile '{"s1":{"n":"abc","uuid":"x"}}')
    New-NvAsCase 'done, held lock' (New-NvAsJob @{ state = 'done' }) $s1 $null $null $true
    # --- failed starts or counts the streak --------------------------------------
    New-NvAsCase 'a first failure, no file' (New-NvAsJob)
    New-NvAsCase 'a first failure, the file is not JSON' (New-NvAsJob) 'not json at all'
    New-NvAsCase 'a first failure, an empty file' (New-NvAsJob) ''
    New-NvAsCase 'a first failure, an empty object' (New-NvAsJob) '{}'
    New-NvAsCase 'a first failure, a list for a file' (New-NvAsJob) '[1,2]'
    New-NvAsCase 'a second failure for the same cut-off stops it' (New-NvAsJob) $s1
    New-NvAsCase 'a third failure still says stopped' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":2,"uuid":"cut-1"}}')
    New-NvAsCase 'a failure for another cut-off starts over' (New-NvAsJob @{ cutUuid = 'cut-2' }) $s1 (New-NvAsLast 'none')
    New-NvAsCase 'a failure after the streak was 5 for another cut-off' (New-NvAsJob @{ cutUuid = 'cut-2' }) (New-NvAsFile '{"s1":{"n":5,"uuid":"cut-1"}}') (New-NvAsLast 'none')
    New-NvAsCase 'the cut-off in other case counts the same' (New-NvAsJob @{ cutUuid = 'CUT-1' }) $s1 (New-NvAsLast 'none')
    New-NvAsCase 'a streak with no uuid counts on' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":1,"uuid":null}}')
    New-NvAsCase 'a bare number streak counts on' (New-NvAsJob) (New-NvAsFile '{"s1":1}')
    New-NvAsCase 'a bare number streak of 0 counts on to 1' (New-NvAsJob) (New-NvAsFile '{"s1":0}')
    New-NvAsCase 'a streak with no n' (New-NvAsJob) (New-NvAsFile '{"s1":{"uuid":"cut-1"}}')
    New-NvAsCase 'a streak of the text' (New-NvAsJob) (New-NvAsFile '{"s1":"text"}')
    New-NvAsCase 'a streak of true' (New-NvAsJob) (New-NvAsFile '{"s1":true}')
    New-NvAsCase 'a streak of false' (New-NvAsJob) (New-NvAsFile '{"s1":false}')
    New-NvAsCase 'a streak of null is none' (New-NvAsJob) (New-NvAsFile '{"s1":null}')
    New-NvAsCase 'a streak of empty text is none' (New-NvAsJob) (New-NvAsFile '{"s1":""}')
    New-NvAsCase 'n as text' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":"1","uuid":"cut-1"}}')
    New-NvAsCase 'n as a fraction rounds' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":0.5,"uuid":"cut-1"}}')
    New-NvAsCase 'n as 1.5 rounds to 2' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":1.5,"uuid":"cut-1"}}')
    New-NvAsCase 'n as 2.5 rounds to 2' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":2.5,"uuid":"cut-1"}}')
    New-NvAsCase 'n as text that is no number: the file is left' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":"abc","uuid":"cut-1"}}')
    New-NvAsCase 'n as a list: the file is left' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":[1],"uuid":"cut-1"}}')
    New-NvAsCase 'n past an int: the file is left' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":99999999999,"uuid":"cut-1"}}')
    New-NvAsCase 'n as an empty list is 0' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":[],"uuid":"cut-1"}}')
    New-NvAsCase 'n as a list of two: the file is left' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":[1,2],"uuid":"cut-1"}}')
    New-NvAsCase 'a uuid as a list of one' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":1,"uuid":["cut-1"]}}')
    New-NvAsCase 'a streak that is an empty object' (New-NvAsJob) (New-NvAsFile '{"s1":{}}')
    New-NvAsCase 'a streak that is an empty list is none' (New-NvAsJob) (New-NvAsFile '{"s1":[]}')
    New-NvAsCase 'the streak of the file a number' (New-NvAsJob) '{"streak":5}'
    New-NvAsCase 'n negative' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":-3,"uuid":"cut-1"}}')
    New-NvAsCase 'another chat''s bad streak stops the read too' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":1,"uuid":"cut-1"},"s2":{"n":"abc"}}')
    New-NvAsCase 'a uuid that is a number' (New-NvAsJob @{ cutUuid = '7' }) (New-NvAsFile '{"s1":{"n":1,"uuid":7}}')
    New-NvAsCase 'the streak key in capitals' (New-NvAsJob) (New-NvAsFile '{"S1":{"n":1,"uuid":"cut-1"}}')
    # --- what the chat is left on ------------------------------------------------
    New-NvAsCase 'the limit turn names the cut-off' (New-NvAsJob) $null (New-NvAsLast 'turn' $true $false 'u-9')
    New-NvAsCase 'the 529 turn names it too' (New-NvAsJob) $null (New-NvAsLast 'turn' $false $true 'u-529')
    New-NvAsCase 'a turn that is neither leaves the job''s cut-off' (New-NvAsJob) $null (New-NvAsLast 'turn' $false $false 'u-9')
    New-NvAsCase 'no turn leaves the job''s cut-off' (New-NvAsJob) $null (New-NvAsLast 'none')
    New-NvAsCase 'a turn that throws leaves the job''s cut-off' (New-NvAsJob) $null (New-NvAsLast 'throws')
    New-NvAsCase 'no path: no turn is looked for' (New-NvAsJob @{ path = $null }) $null (New-NvAsLast 'turn' $true $false 'u-9')
    New-NvAsCase 'an empty path' (New-NvAsJob @{ path = '' }) $null (New-NvAsLast 'turn' $true $false 'u-9')
    New-NvAsCase 'no path field' (New-NvAsJob $null @('path')) $null (New-NvAsLast 'turn' $true $false 'u-9')
    New-NvAsCase 'a path with Hangul' (New-NvAsJob @{ path = (U 'C:\\\ucc44\ud305\\s1.jsonl') }) $null (New-NvAsLast 'turn' $true $false 'u-9')
    New-NvAsCase 'no cutUuid and no turn: the cut-off is none' (New-NvAsJob $null @('cutUuid')) $null (New-NvAsLast 'none')
    New-NvAsCase 'an empty cutUuid and a turn' (New-NvAsJob @{ cutUuid = '' }) $null (New-NvAsLast 'turn' $true $false 'u-9')
    New-NvAsCase 'the limit turn has no uuid: its time stands in' (New-NvAsJob) $null (New-NvAsLast 'turn' $true $false '' '2026-10-15T01:02:03.1234567Z')
    New-NvAsCase 'its time with an offset' (New-NvAsJob) $null (New-NvAsLast 'turn' $true $false '' '2026-10-15T10:02:03.5+09:00')
    New-NvAsCase 'no uuid and no time: the job''s cut-off' (New-NvAsJob) $null (New-NvAsLast 'turn' $true $false '' $null)
    New-NvAsCase 'a null uuid' (New-NvAsJob) $null (New-NvAsLast 'turn' $true $false $null '2026-10-15T01:02:03.0000000Z')
    New-NvAsCase 'a uuid that makes no file name' (New-NvAsJob) $null (New-NvAsLast 'turn' $true $false 'a b' '2026-10-15T01:02:03.0000000Z')
    New-NvAsCase 'a uuid with an underscore' (New-NvAsJob) $null (New-NvAsLast 'turn' $true $false 'a_b')
    New-NvAsCase 'a uuid in capitals' (New-NvAsJob) $null (New-NvAsLast 'turn' $true $false 'U-9-ABC')
    New-NvAsCase 'a uuid with a Hangul letter' (New-NvAsJob) $null (New-NvAsLast 'turn' $true $false (U 'u-\ud55c'))
    New-NvAsCase 'a session with an underscore makes no key' (New-NvAsJob @{ sessionId = 'a_b' }) $null (New-NvAsLast 'turn' $true $false 'u-9')
    New-NvAsCase 'a session with a space makes no key' (New-NvAsJob @{ sessionId = 'a b' }) $null (New-NvAsLast 'turn' $true $false 'u-9')
    New-NvAsCase 'a session id of a uuid' (New-NvAsJob @{ sessionId = '0f8fad5b-d9cb-469f-a165-70867728950e' }) $null (New-NvAsLast 'turn' $true $false '6b29fc40-ca47-1067-b31d-00dd010662da')
    New-NvAsCase 'the chat was left on a new cut-off and fails again' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":1,"uuid":"u-9"}}') (New-NvAsLast 'turn' $true $false 'u-9')
    New-NvAsCase 'the job''s cut-off is not the one the streak is on, the turn is' (New-NvAsJob @{ cutUuid = 'cut-0' }) (New-NvAsFile '{"s1":{"n":1,"uuid":"u-9"}}') (New-NvAsLast 'turn' $true $false 'u-9')
    # --- the log line: eight characters of the chat ------------------------------
    New-NvAsCase 'a short session id in the line' (New-NvAsJob @{ sessionId = 'abc' }) (New-NvAsFile '{"abc":{"n":1,"uuid":"cut-1"}}')
    New-NvAsCase 'a session id of exactly eight' (New-NvAsJob @{ sessionId = 'abcdefgh' }) (New-NvAsFile '{"abcdefgh":{"n":1,"uuid":"cut-1"}}')
    New-NvAsCase 'a long session id in the line' (New-NvAsJob @{ sessionId = '0f8fad5b-d9cb-469f-a165-70867728950e' }) (New-NvAsFile '{"0f8fad5b-d9cb-469f-a165-70867728950e":{"n":1,"uuid":"cut-1"}}')
    New-NvAsCase 'a session id as a number' (New-NvAsJob @{ sessionId = 123456789 }) (New-NvAsFile '{"123456789":{"n":1,"uuid":"cut-1"}}')
    # --- the rest of the file is written back as it reads ------------------------
    $chats = '{"k":{"auto":"always","at":"yesterday","title":"Keep me"},"J":{"auto":"Never","at":"x","title":"Hangul ' + (U '\ud55c\uae00') + '"},"m":{"auto":"maybe","at":"","title":"dropped"},"n":{"auto":"always"},"o":null,"p":"text"}'
    New-NvAsCase 'chats are kept, sorted, and those that are neither always nor never go' (New-NvAsJob) (New-NvAsFile '{"s1":{"n":1,"uuid":"cut-1"}}' $chats '"2026-10-14T00:00:00.0000000Z"' 'true' 'true')
    New-NvAsCase 'streak names sorted without regard to case' (New-NvAsJob @{ sessionId = 'b' }) (New-NvAsFile '{"c":{"n":1,"uuid":"x"},"B":{"n":1,"uuid":"cut-1"},"a":{"n":3,"uuid":"y"},"A2":{"n":1,"uuid":null},"10":2,"9":1}')
    foreach ($since in '"2026-10-14T00:00:00.0000000Z"', '"2026-10-14T09:00:00+09:00"', '"2026-10-14T09:00:00"', '"2026-10-14"', '"2026-10-14T00:00:00.1234567Z"', '"not a date"', '""', '12345', 'null', 'true', '["2026-10-14T00:00:00Z"]') {
        New-NvAsCase "since $since" (New-NvAsJob) (New-NvAsFile '{"s1":{"n":1,"uuid":"cut-1"}}' '{}' $since)
    }
    foreach ($flag in '"yes"', '"false"', '""', '0', '1', '[]', '[0]', '{}', 'null') {
        New-NvAsCase "noticed and told as $flag" (New-NvAsJob) (New-NvAsFile '{}' '{}' 'null' $flag $flag)
    }
    New-NvAsCase 'a file with other keys: they are not kept' (New-NvAsJob) '{"v":2,"extra":{"a":1},"streak":{"s1":{"n":1,"uuid":"cut-1"}},"noticed":true}'
    New-NvAsCase 'a file with comments and a trailing comma' (New-NvAsJob) "{`n  // a note`n  `"streak`": {`"s1`": {`"n`": 1, `"uuid`": `"cut-1`"},},`n}"
    New-NvAsCase 'a file with a BOM' (New-NvAsJob) ([string][char]0xFEFF + $s1)
    New-NvAsCase 'a title with Hangul in a chat survives' (New-NvAsJob) (New-NvAsFile '{}' ('{"k":{"auto":"always","at":"","title":"' + (U '\ud55c\uae00 \ud83d\ude00') + '"}}'))
    # --- config.json -------------------------------------------------------------
    New-NvAsCase 'config.json with the switch on' (New-NvAsJob) $s1 $null '{"autoContinue":"on"}'
    New-NvAsCase 'config.json that is not JSON' (New-NvAsJob) $s1 $null 'not json'
    New-NvAsCase 'config.json with an empty list for the switch' (New-NvAsJob) $s1 $null '{"autoContinue":[]}'
    New-NvAsCase 'config.json with an empty list for the switch, done' (New-NvAsJob @{ state = 'done' }) $s1 $null '{"autoContinue":[]}'
    New-NvAsCase 'config.json with a list of one for the switch' (New-NvAsJob) $s1 $null '{"autoContinue":["on"]}'
    New-NvAsCase 'config.json with a list of two for the switch' (New-NvAsJob) $s1 $null '{"autoContinue":["on","off"]}'
    New-NvAsCase 'config.json with an object for the switch' (New-NvAsJob) $s1 $null '{"autoContinue":{"a":1}}'
    New-NvAsCase 'config.json with null for the switch' (New-NvAsJob) $s1 $null '{"autoContinue":null}'
    New-NvAsCase 'config.json that is an empty list' (New-NvAsJob) $s1 $null '[]'
    # --- the lock ----------------------------------------------------------------
    New-NvAsCase 'the lock held: the step gives up and the file is left' (New-NvAsJob) $s1 $null $null $true
    # --- the text ----------------------------------------------------------------
    function New-NvAsText([string]$Name, $Job) {
        [ordered]@{ name = "text: $Name"; input = [ordered]@{ kind = 'text'; job = $Job } }
    }
    New-NvAsText 'a title' (New-NvAsJob)
    New-NvAsText 'no title' (New-NvAsJob $null @('title'))
    New-NvAsText 'a null title' (New-NvAsJob @{ title = $null })
    New-NvAsText 'an empty title' (New-NvAsJob @{ title = '' })
    New-NvAsText 'a number for a title' (New-NvAsJob @{ title = 7 })
    New-NvAsText 'a title with markup and quotes' (New-NvAsJob @{ title = 'Fix <b>it</b> & "that" ''now''' })
    New-NvAsText 'a title with Hangul and an emoji' (New-NvAsJob @{ title = (U '\ud55c\uae00 \ud83d\ude00') })
    New-NvAsText 'a title with a newline' (New-NvAsJob @{ title = "one`ntwo" })
}-Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'streak' { return (Invoke-NvAsStreak $In $Name) }
        'text' { return [ordered]@{ value = (Get-ChatqAutoStopText $In.job) } }
        default { throw "auto-streak: no kind '$($In.kind)'" }
    }
}
