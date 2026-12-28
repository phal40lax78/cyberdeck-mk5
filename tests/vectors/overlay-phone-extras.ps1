# tests/vectors/overlay-phone-extras.ps1: the usage heads-ups, the VS Code
# tasks' alerts and the held summary's kick, as the Rust host does them itself
# (native/overlay/collect/src/phonesteps.rs). The generator for
# native/vectors/overlay-phone-extras.json; the runner is
# native/overlay/collect/tests/phone_extras.rs.
#
# Every case is the whole step, Invoke-ChatOverlayActStep phone-extras, over a
# data/ of its own made from the input: `config` config.json's text, `usage`
# the snapshot's header.usage, `claudeHome` the account it was read for
# (<default> is $HOME\.claude, the usual
# one), `jobs` the queue's, `files` any other by its
# path under data/. `locks` are held with no sharing while the step runs;
# `hold` are opened so that they read and cannot be deleted. The clock is
# pinned and the zone UTC. data/usage-alerts.lock held is not a case: its 3 s
# of tries count on the clock, which is pinned; a Rust test has it.
#
# An answer is the step's done, the outbox's files (by their text, since a
# file's name is random), data/usage-alerts.json, the task files left, how
# many senders were started and the overlay log lines. The .NET text of a
# failure is cut from its line (<why>): the host words it its own way.

$script:NvExNow = '2026-10-15T05:00:00.000Z'
$script:NvExMs = [long]1792040400000

function New-NvExCase([string]$Name, $Fields) {
    $i = [ordered]@{ config = '{"ntfy":{"topic":"t"}}'; usage = @(); claudeHome = '<default>'; jobs = @(); files = @(); locks = @(); hold = @() }
    foreach ($k in $Fields.Keys) { $i[$k] = $Fields[$k] }
    [ordered]@{ name = $Name; input = $i }
}

function Get-NvExWindow([string]$Label, $Percent, $ResetsAt = 1792047600000, [bool]$Limited = $false) {
    [ordered]@{ label = $Label; percent = $Percent; resetsAt = $ResetsAt; limited = $Limited }
}

function Get-NvExUsage([object[]]$Windows, [string]$Provider = 'Claude', [long]$At = $script:NvExMs, [bool]$Stale = $false) {
    [ordered]@{ provider = $Provider; stale = $Stale; at = $At; windows = @($Windows) }
}

function Get-NvExTask([string]$File, [string]$Text) { [ordered]@{ path = "task-alerts/$File"; text = $Text } }

# a task as the extension writes it, endedAt `Ago` seconds before the clock
function Get-NvExRan([string]$Name, [int]$Seconds = 134, [int]$Exit = 0, [int]$Ago = 1, [string]$Folder = 'app') {
    ConvertTo-NvJson ([ordered]@{ kind = 'task'; name = $Name; seconds = $Seconds; exitCode = $Exit; endedAt = $script:NvExMs - 1000L * $Ago; folder = $Folder }) -Compress
}

function Invoke-NvExRun($In, [string]$Dir) {
    $script:NvExLog = [System.Collections.Generic.List[object]]::new()
    $script:NvExStarts = 0
    function Write-ChatOverlayLog {
        param([string]$Text, [switch]$Always)
        if ($Text -match '^(phone: (usage heads-up|VS Code task alerts): )') { $Text = $Matches[1] + '<why>' }
        [void]$script:NvExLog.Add([ordered]@{ text = $Text; always = [bool]$Always })
    }
    function Start-ChatqOutboxSender { $script:NvExStarts++; return $true }
    $open = [System.Collections.Generic.List[object]]::new()
    $done = $false
    try {
        foreach ($l in @($In.locks)) { $open.Add([IO.File]::Open((Join-Path $Dir ([string]$l)), 'OpenOrCreate', 'ReadWrite', 'None')) }
        foreach ($h in @($In.hold)) { $open.Add([IO.File]::Open((Join-Path $Dir ([string]$h)), 'Open', 'Read', 'Read')) }
        $who = [string]$In.claudeHome
        if ($who.StartsWith('<default>')) { $who = (Join-Path $HOME '.claude') + $who.Substring(9) }
        Use-NvTimeZone 'UTC' {
            Use-NvClock $script:NvExNow {
                $a = [pscustomobject]@{ usage = @($In.usage); claudeHome = $who }
                $script:NvExDone = [bool](Invoke-ChatOverlayActStep 'phone-extras' $a).done
            }
        }
        $done = $script:NvExDone
    }
    finally { foreach ($o in $open) { $o.Dispose() } }
    return $done
}

Register-NvVector -Name 'overlay-phone-extras' -About 'Invoke-ChatOverlayActStep phone-extras (src/overlay-host.ps1): Update-ChatqUsageAlerts, Update-ChatqTaskAlerts and Update-ChatqHeldKick (src/phone-extras.ps1) over a data folder of the case''s own, the clock 2026-10-15T05:00Z and the zone UTC. outbox: the files written, by text; state: data/usage-alerts.json; left: the files still in data/task-alerts; starts: senders started; log: overlay log lines' -Cases {
    $five = Get-NvExWindow '5h' 91
    $u = @(Get-NvExUsage @($five))
    $at = '{"ntfy":{"topic":"t"},"usage":{"at":"75,90"}}'
    New-NvExCase 'a window over 90' @{ usage = $u }
    New-NvExCase 'under the threshold' @{ usage = @(Get-NvExUsage @(Get-NvExWindow '5h' 89)) }
    New-NvExCase '75 and 90 crossed at once' @{ config = $at; usage = $u }
    New-NvExCase 'the second claimed by the watcher' @{ config = $at; usage = @(Get-NvExUsage @($five, (Get-NvExWindow 'week' 80 1792300000000))); files = @([ordered]@{ path = 'usage-alerts.json'; text = '{"t|Claude||week|75|29871666":"2026-10-15T04:00:00.0000000Z"}' }) }
    New-NvExCase 'one already sent in another case of letters' @{ usage = $u; files = @([ordered]@{ path = 'usage-alerts.json'; text = '{"T|claude||5H|90|29867460":"2026-10-15T04:00:00.0000000Z"}' }) }
    New-NvExCase 'stale' @{ usage = @(Get-NvExUsage @($five) 'Claude' $script:NvExMs $true) }
    New-NvExCase 'read 31 minutes ago' @{ usage = @(Get-NvExUsage @($five) 'Claude' ($script:NvExMs - 31 * 60000)) }
    New-NvExCase '89.5 is 90' @{ usage = @(Get-NvExUsage @(Get-NvExWindow '5h' 89.5)) }
    New-NvExCase '99.5 is 100' @{ usage = @(Get-NvExUsage @(Get-NvExWindow '5h' 99.5)) }
    New-NvExCase '100' @{ usage = @(Get-NvExUsage @(Get-NvExWindow '5h' 100)) }
    New-NvExCase 'limited' @{ usage = @(Get-NvExUsage @(Get-NvExWindow '5h' 95 1792047600000 $true)) }
    New-NvExCase 'no reset time' @{ usage = @(Get-NvExUsage @(Get-NvExWindow 'week' 95 $null)) }
    New-NvExCase 'a reset another day' @{ usage = @(Get-NvExUsage @(Get-NvExWindow 'Opus week' 95 1792300000000)) }
    New-NvExCase 'a window it does not count' @{ usage = @(Get-NvExUsage @(Get-NvExWindow 'month' 95)) }
    New-NvExCase 'the default account spelled out' @{ usage = $u; claudeHome = '<default>\' }
    New-NvExCase 'another account' @{ usage = $u; claudeHome = 'C:\nv\other-claude' }
    New-NvExCase 'another account, Codex has none' @{ usage = @(Get-NvExUsage @($five) 'Codex'); claudeHome = 'C:\nv\other-claude' }
    New-NvExCase 'Antigravity' @{ usage = @(Get-NvExUsage @($five) 'Antigravity') }
    New-NvExCase 'Copilot is not counted' @{ usage = @(Get-NvExUsage @($five) 'Copilot') }
    New-NvExCase 'two queued' @{ usage = $u; jobs = @(
            [ordered]@{ id = 'j1'; seq = 1; state = 'queued'; provider = 'claude'; kind = 'prompt'; title = 'a'; createdAt = '2026-10-15T04:00:00.000Z' }
            [ordered]@{ id = 'j2'; seq = 2; state = 'queued'; provider = 'claude'; kind = 'prompt'; title = 'b'; createdAt = '2026-10-15T04:00:00.000Z' }
            [ordered]@{ id = 'j3'; seq = 3; state = 'queued'; provider = 'codex'; kind = 'prompt'; title = 'c'; createdAt = '2026-10-15T04:00:00.000Z' }
            [ordered]@{ id = 'j4'; seq = 4; state = 'done'; provider = 'claude'; kind = 'prompt'; title = 'd'; createdAt = '2026-10-15T04:00:00.000Z' }) }
    New-NvExCase 'heads-ups off' @{ config = '{"ntfy":{"topic":"t"},"usage":{"alerts":false}}'; usage = $u }
    New-NvExCase 'toast off, usage let through' @{ config = '{"ntfy":{"topic":"t"},"toast":false,"phoneEvents":["usage"]}'; usage = $u }
    New-NvExCase 'toast off, usage not let through' @{ config = '{"ntfy":{"topic":"t"},"toast":false,"phoneEvents":["done"]}'; usage = $u }
    New-NvExCase 'no channel, the toast' @{ config = '{}'; usage = $u }
    New-NvExCase 'no channel and no toast' @{ config = '{"toast":false}'; usage = $u }
    New-NvExCase 'the sender holds its lock' @{ usage = $u; locks = @('outbox.lock') }
    New-NvExCase 'usage-alerts.json is no JSON' @{ usage = $u; files = @([ordered]@{ path = 'usage-alerts.json'; text = '{"t|' }) }
    New-NvExCase 'a reset out of range' @{ usage = @(Get-NvExUsage @(Get-NvExWindow '5h' 95 1e18)) }

    New-NvExCase 'a task that finished' @{ files = @(Get-NvExTask 'a.json' (Get-NvExRan 'Try')) }
    New-NvExCase 'a task that failed' @{ files = @(Get-NvExTask 'a.json' (Get-NvExRan 'Package' 41 7)) }
    New-NvExCase 'a task with no folder' @{ files = @(Get-NvExTask 'a.json' '{"kind":"task","name":"Try","seconds":3700,"exitCode":0,"endedAt":1792040399000}') }
    New-NvExCase 'a task with white space' @{ files = @(Get-NvExTask 'a.json' '{"Kind":"TASK","Name":" Try  \n it ","Seconds":61,"ExitCode":0,"EndedAt":1792040399000,"Folder":"  my\tapp "}') }
    New-NvExCase 'a task with a whole number with a point' @{ files = @(Get-NvExTask 'a.json' '{"kind":"task","name":"Try","seconds":134.0,"exitCode":0,"endedAt":1792040399000}') }
    New-NvExCase 'a task with a fraction' @{ files = @(Get-NvExTask 'a.json' '{"kind":"task","name":"Try","seconds":134.5,"exitCode":0,"endedAt":1792040399000}') }
    New-NvExCase 'a task under minSeconds' @{ files = @(Get-NvExTask 'a.json' (Get-NvExRan 'Try' 29)) }
    New-NvExCase 'minSeconds as digits' @{ config = '{"ntfy":{"topic":"t"},"tasks":{"minSeconds":"200"}}'; files = @(Get-NvExTask 'a.json' (Get-NvExRan 'Try')) }
    New-NvExCase 'task alerts off' @{ config = '{"ntfy":{"topic":"t"},"tasks":{"alerts":false}}'; files = @(Get-NvExTask 'a.json' (Get-NvExRan 'Try')) }
    New-NvExCase 'an old task' @{ files = @(Get-NvExTask 'a.json' (Get-NvExRan 'Try' 134 0 1860)) }
    New-NvExCase 'a task with no name' @{ files = @(Get-NvExTask 'a.json' '{"kind":"task","name":"","seconds":134,"exitCode":0,"endedAt":1792040399000}') }
    New-NvExCase 'a task file that holds a list' @{ files = @(Get-NvExTask 'a.json' ('[' + (Get-NvExRan 'Try') + ']')) }
    New-NvExCase 'a task file that holds a list of two' @{ files = @(Get-NvExTask 'a.json' ('[' + (Get-NvExRan 'Try') + ',1]')) }
    New-NvExCase 'a task file that is no JSON' @{ files = @(Get-NvExTask 'a.json' '{"kind":') }
    New-NvExCase 'a tmp left alone' @{ files = @((Get-NvExTask 'a.json.tmp' '{'), (Get-NvExTask 'b.json' (Get-NvExRan 'Try'))) }
    New-NvExCase 'a file that will not delete' @{ files = @((Get-NvExTask 'a.json' (Get-NvExRan 'Held')), (Get-NvExTask 'b.json' (Get-NvExRan 'Try'))); hold = @('task-alerts/a.json') }
    New-NvExCase 'tasks in ordinal order' @{ files = @((Get-NvExTask 'a.json' (Get-NvExRan 'Second')), (Get-NvExTask 'B.json' (Get-NvExRan 'First'))) }

    $held = [ordered]@{ path = 'held.jsonl'; text = "{}`n" }
    New-NvExCase 'something held' @{ files = @($held) }
    New-NvExCase 'held in quiet hours' @{ config = '{"ntfy":{"topic":"t"},"quietHours":{"from":"04:00","to":"06:00"}}'; files = @($held) }
    New-NvExCase 'held while the sender runs' @{ files = @($held); locks = @('outbox.lock') }
    New-NvExCase 'all three at once' @{ usage = $u; files = @($held, (Get-NvExTask 'a.json' (Get-NvExRan 'Try'))) }
} -Expect {
    param($In, $Name)
    $dir = Enter-NvData $Name
    $u8 = $script:NvUtf8
    [IO.File]::WriteAllBytes((Join-Path $dir 'config.json'), $u8.GetBytes([string]$In.config))
    foreach ($j in @($In.jobs)) {
        $qd = Join-Path $dir 'queue'
        $null = New-Item -ItemType Directory -Path $qd -Force
        [IO.File]::WriteAllBytes((Join-Path $qd "$([string]$j.id).json"), $u8.GetBytes((ConvertTo-NvJson $j -Compress)))
    }
    foreach ($f in @($In.files)) {
        $p = Join-Path $dir ([string]$f.path).Replace('/', '\')
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        [IO.File]::WriteAllBytes($p, $u8.GetBytes([string]$f.text))
    }
    $done = Invoke-NvExRun $In $dir
    $od = Join-Path $dir 'outbox'
    $out = @(if (Test-Path -LiteralPath $od) {
            foreach ($f in @(Get-ChildItem -LiteralPath $od -File)) {
                if ($f.Name -cnotmatch '^[a-z2-7]{16}\.json$') { throw "an outbox file named $($f.Name)" }
                Read-NvJson ([IO.File]::ReadAllText($f.FullName, $u8))
            }
        })
    # by text, ordinally; a text twice would be two entries all the same
    $by = New-Object 'System.Collections.Generic.SortedDictionary[string,object]' ([StringComparer]::Ordinal)
    foreach ($o in $out) { $by.Add([string]$o.text, $o) }
    $rows = @(foreach ($v in $by.Values) { $v })
    $state = $null
    $sp = Join-Path $dir 'usage-alerts.json'
    if (Test-Path -LiteralPath $sp) {
        $text = [IO.File]::ReadAllText($sp, $u8)
        try { $state = Read-NvJson $text } catch { $state = $text }
    }
    $td = Join-Path $dir 'task-alerts'
    $left = @(if (Test-Path -LiteralPath $td) { Get-ChildItem -LiteralPath $td -File | ForEach-Object { $_.Name } })
    [ordered]@{ done = $done; outbox = @($rows); state = $state; left = @($left | Sort-Object); starts = $script:NvExStarts; log = @($script:NvExLog) }
}
