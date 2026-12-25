# tests/vectors/reping.ps1: native/vectors/reping.json, the second ping for a
# needs-input nobody answered (chatq-core's reping::run, read by
# native/crates/chatq-core/tests/reping_vectors.rs): Invoke-ChatqReping
# (src/watcher.ps1), over a data/ of the case's own.
#
# An input is {mins, passes, jobs, [chats]}. {D} in a text stands for the
# case's folder, its backslashes doubled as the JSON holds them.
# - mins: config.json's repingMinutes, 15 to 720.
# - passes: the clock of each call, UTC stamps, over the same folder; the zone
#   is Korea's, UTC+9.
# - jobs: job files {name, text} in data/queue.
# - chats: transcripts {name, lines, mtime} in {D}, the lines joined by a line
#   feed with a final one.
#
# The answer is a list, one {next, pings, log, repingAt} a pass:
# - next: the time the next one falls due, a UTC stamp, or null.
# - pings: each Send-ChatqAlert, {event, text, priority, job}, job its id.
# - log: the watcher log's lines.
# - repingAt: what each job file holds after, by its file's name: null for none.

$script:NvRepNow = '2026-10-19T03:00:00.0000000Z'

function Get-NvRepAt([double]$Minutes) {
    # $Minutes after (negative: before) the clock, a UTC stamp
    $t = [datetime]::Parse($script:NvRepNow, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    return $t.AddTicks([long]($Minutes * 600000000)).ToString('o')
}

function New-NvRepJob([int]$N = 1, [double]$Ended = -30, $More = $null, [string]$State = 'needs-input') {
    $o = [ordered]@{
        id = "j$N"; seq = $N; kind = 'prompt'; state = $State; provider = 'claude'; sessionId = "sess-$N"; title = "Job $N"
        createdAt = (Get-NvRepAt ($Ended - 60)); endedAt = (Get-NvRepAt $Ended); path = '{D}\chat.jsonl'
        result = [ordered]@{ kind = 'needs-input'; reason = 'asks which one' }
    }
    if ($More) { foreach ($k in @($More.Keys)) { if ($null -eq $More[$k]) { $o.Remove($k) } else { $o[$k] = $More[$k] } } }
    [ordered]@{ name = "j$N.json"; text = (ConvertTo-NvJson $o -Compress) }
}

function New-NvRepChat([double]$Mtime, [double]$Typed, [string]$Text = 'go on') {
    # a transcript written at $Mtime, its last prompt typed at $Typed
    $at = [datetime]::Parse((Get-NvRepAt $Typed), $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", $script:NvInv)
    [ordered]@{ name = 'chat.jsonl'; mtime = (Get-NvRepAt $Mtime); lines = @(
            ('{"type":"user","timestamp":"' + $at + '","message":{"role":"user","content":"' + $Text + '"}}'),
            ('{"type":"assistant","timestamp":"' + $at + '","message":{"role":"assistant","content":[{"type":"text","text":"ok"}]}}'))
    }
}

function New-NvRepCase([string]$Name, $Jobs, [int]$Mins = 30, [double[]]$Passes = @(0), $Chats = $null) {
    $i = [ordered]@{ mins = $Mins; passes = @($Passes | ForEach-Object { Get-NvRepAt $_ }); jobs = @($Jobs) }
    if ($null -ne $Chats) { $i['chats'] = @($Chats) }
    [ordered]@{ name = $Name; input = $i }
}

Register-NvVector -Name 'reping' -About 'Invoke-ChatqReping (src/watcher.ps1): the reminders of the jobs parked on needs-input. An input is {mins, passes, jobs, [chats]}, {D} the case''s folder: the setting, the clock of each call, the job files and the transcripts. The answer is one {next, pings, log, repingAt} a pass: the time the next falls due, the alerts, the watcher log''s lines and what each job file holds after. The zone is UTC+9.' -Cases {
    $sent = { param([double[]]$At) @{ repingAt = @($At | ForEach-Object { Get-NvRepAt $_ }) } }

    # --- when ---
    New-NvRepCase 'when: due now' (New-NvRepJob)
    New-NvRepCase 'when: a second early' (New-NvRepJob 1 (-30 + 1 / 60))
    New-NvRepCase 'when: three hours late' (New-NvRepJob 1 -210)
    New-NvRepCase 'when: past three hours late' (New-NvRepJob 1 (-210 - 1 / 60))
    New-NvRepCase 'when: 720 minutes' (New-NvRepJob 1 -721) -Mins 720
    New-NvRepCase 'when: no job' @()
    New-NvRepCase 'when: no endedAt' (New-NvRepJob 1 -30 @{ endedAt = $null })
    New-NvRepCase 'when: an endedAt that is no date' (New-NvRepJob 1 -30 @{ endedAt = 'soon' })
    New-NvRepCase 'when: endedAt with an offset' (New-NvRepJob 1 -30 @{ endedAt = '2026-10-19T11:30:00+09:00' })
    foreach ($s in 'queued', 'running', 'done', 'failed', 'skipped', 'Needs-Input') { New-NvRepCase "when: a $s job" (New-NvRepJob 1 -30 $null $s) }

    # --- how many ---
    New-NvRepCase 'twice, then never again' (New-NvRepJob) -Passes 0, 10, 30, 60, 90
    New-NvRepCase 'one sent, the second due' (New-NvRepJob 1 -70 (& $sent -35))
    New-NvRepCase 'one sent, the second to come' (New-NvRepJob 1 -70 (& $sent -10))
    New-NvRepCase 'two sent' (New-NvRepJob 1 -70 (& $sent -35, -5))
    New-NvRepCase 'two sent for an earlier stop' (New-NvRepJob 1 -30 (& $sent -200, -100))
    New-NvRepCase 'one sent for an earlier stop, one for this' (New-NvRepJob 1 -70 (& $sent -200, -31))
    New-NvRepCase 'the stamps out of order' (New-NvRepJob 1 -70 (& $sent -31, -200))
    New-NvRepCase 'one stamp, not in a list' (New-NvRepJob 1 -70 @{ repingAt = (Get-NvRepAt -35) })
    New-NvRepCase 'a stamp that is no date' (New-NvRepJob 1 -30 @{ repingAt = @('soon') })
    New-NvRepCase 'a stamp at the end itself' (New-NvRepJob 1 -30 (& $sent -30))
    New-NvRepCase 'an empty list of stamps' (New-NvRepJob 1 -30 @{ repingAt = @() })

    # --- answered ---
    New-NvRepCase 'answered: a queued job of the same chat' @((New-NvRepJob), (New-NvRepJob 2 -10 @{ sessionId = 'sess-1'; createdAt = (Get-NvRepAt -10) } 'queued'))
    New-NvRepCase 'answered: a running job of the same chat, in other letters' @((New-NvRepJob), (New-NvRepJob 2 -10 @{ sessionId = 'SESS-1'; createdAt = (Get-NvRepAt -10) } 'running'))
    New-NvRepCase 'not answered: the queued job is older' @((New-NvRepJob), (New-NvRepJob 2 -10 @{ sessionId = 'sess-1'; createdAt = (Get-NvRepAt -40) } 'queued'))
    New-NvRepCase 'not answered: the later job is done' @((New-NvRepJob), (New-NvRepJob 2 -10 @{ sessionId = 'sess-1'; createdAt = (Get-NvRepAt -10) } 'done'))
    New-NvRepCase 'not answered: a queued job of another chat' @((New-NvRepJob), (New-NvRepJob 2 -10 @{ createdAt = (Get-NvRepAt -10) } 'queued'))
    New-NvRepCase 'not answered: neither job has a session' @((New-NvRepJob 1 -30 @{ sessionId = $null }), (New-NvRepJob 2 -10 @{ sessionId = $null; createdAt = (Get-NvRepAt -10) } 'queued'))
    New-NvRepCase 'answered: typed into since' (New-NvRepJob) -Chats (New-NvRepChat -5 -6)
    New-NvRepCase 'not answered: typed into before it stopped' (New-NvRepJob) -Chats (New-NvRepChat -5 -40)
    New-NvRepCase 'not answered: typed at the end itself' (New-NvRepJob) -Chats (New-NvRepChat -5 -30)
    New-NvRepCase 'answered: a slash command since' (New-NvRepJob) -Chats (New-NvRepChat -5 -6 '<command-name>/compact</command-name>\n<command-message>compact</command-message>\n<command-args></command-args>')
    New-NvRepCase 'not answered: a transcript not written since' (New-NvRepJob) -Chats (New-NvRepChat -31 -6)
    New-NvRepCase 'not answered: a codex chat is not read' (New-NvRepJob 1 -30 @{ provider = 'codex' }) -Chats (New-NvRepChat -5 -6)
    New-NvRepCase 'not answered: no path' (New-NvRepJob 1 -30 @{ path = $null }) -Chats (New-NvRepChat -5 -6)

    # --- what it says ---
    New-NvRepCase 'says: no reason' (New-NvRepJob 1 -30 @{ result = [ordered]@{ kind = 'needs-input' } })
    New-NvRepCase 'says: no result' (New-NvRepJob 1 -30 @{ result = $null })
    New-NvRepCase 'says: no title' (New-NvRepJob 1 -30 @{ title = $null })
    New-NvRepCase 'says: the last one' (New-NvRepJob 1 -70 (& $sent -35))
    New-NvRepCase 'says: Korean text' (New-NvRepJob 1 -30 @{ title = (U '\uBE4C\uB4DC'); result = [ordered]@{ kind = 'needs-input'; reason = (U '\uC5B4\uB290 \uAC83?') } })

    # --- several ---
    New-NvRepCase 'several: one due, two to come' @((New-NvRepJob 1 -30), (New-NvRepJob 2 -10), (New-NvRepJob 3 -20))
    New-NvRepCase 'several: two due' @((New-NvRepJob 2 -40), (New-NvRepJob 1 -30))
    New-NvRepCase 'several: one written as a list, one not' @(
        [ordered]@{ name = 'j1.json'; text = '[' + (New-NvRepJob 1).text + ']' }, (New-NvRepJob 2 -40))
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData $Name
    $repRun = @{ Pings = $null; Log = $null }
    function Send-ChatqAlert {
        param([string]$Event, [string]$Text, [int]$Priority = 0, $Job, [switch]$Loud, [switch]$Quick)
        if ($Loud -or $Quick) { throw 'a reminder is neither loud nor quick' }
        $repRun.Pings.Add([ordered]@{ event = $Event; text = $Text; priority = $Priority; job = [string]$Job.id })
        return $true
    }
    function Write-ChatqWatchLog { param([string]$Text) $repRun.Log.Add($Text) }
    $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
    [IO.File]::WriteAllText($script:ChatqConfigPath, ('{"repingMinutes":' + [int]$In.mins + '}'), $script:NvUtf8)
    foreach ($j in @($In.jobs)) {
        [IO.File]::WriteAllText((Join-Path $script:ChatqQueueDir $j.name), ([string]$j.text).Replace('{D}', $dir.Replace('\', '\\')), $script:NvUtf8)
    }
    if (Get-NvHas $In 'chats') {
        foreach ($c in @($In.chats)) {
            $p = Join-Path $dir $c.name
            [IO.File]::WriteAllText($p, ((@($c.lines) -join "`n") + "`n"), $script:NvUtf8)
            [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$c.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
        }
    }
    $all = New-Object System.Collections.Generic.List[object]
    Use-NvTimeZone 'Korea Standard Time' {
        foreach ($at in @($In.passes)) {
            $repRun.Pings = New-Object System.Collections.Generic.List[object]
            $repRun.Log = New-Object System.Collections.Generic.List[string]
            Use-NvClock ([string]$at) {
                $next = Invoke-ChatqReping
                $after = [ordered]@{}
                foreach ($j in @($In.jobs)) {
                    $o = @(Read-NvJson ([IO.File]::ReadAllText((Join-Path $script:ChatqQueueDir $j.name), $script:NvUtf8)))[0]
                    # not through $(): a list of one must stay a list
                    $after[[string]$j.name] = $null
                    if (Get-NvHas $o 'repingAt') { $after[[string]$j.name] = $o.repingAt }
                }
                $all.Add([ordered]@{
                        next = $(if ($null -ne $next) { ([datetime]$next).ToUniversalTime().ToString('o') } else { $null })
                        pings = @($repRun.Pings.ToArray()); log = @($repRun.Log.ToArray()); repingAt = $after
                    })
            }
        }
    }
    return , $all.ToArray()
}
