# tests/vectors/overlay-autochat.ps1: native/vectors/overlay-autochat.json,
# the console-auto step the Rust host would run itself (native/overlay/collect/
# src/autochat.rs; the Slint console's per-chat auto-continue chips, always,
# never and default): the act-step's `console-auto` op (Invoke-ChatOverlayActStep
# in src/overlay-host.ps1) as the console sends it its args, which is
# Invoke-ChatOverlayConsoleAuto: Set-ChatqAutoChat by 'the console' - the chat's
# entry in data/auto-continue.json written under Update-ChatqAutoState's lock
# (always also drops the chat's streak, default drops the entry), never also
# taking away the continues auto-continue queued for it (Get-ChatqAutoJobs,
# Remove-ChatqJob) - and its messages said, trimmed and joined with ' - '. The
# runner is native/overlay/collect/tests/autochat.rs.
#
# An input is one call, in a data/ of the case's own. The clock is pinned at
# input.now, in the zone input.zone ({id: its Windows id, utcOffsetMinutes}):
# the `at` an entry is written with (Get-ChatqStamp) and the jobs.log lines'
# times.
# - config: the text of config.json (none: no file), whose autoContinue the
#   default's words name;
# - state: the text of data/auto-continue.json (none: no file);
# - queue: files {name, text} left in data/queue, the job files (<id>.json)
#   and the prompts they name; queueFile: the text of a file that stands where
#   the queue folder would;
# - lock: the host holds data/auto-continue.lock, opened with no sharing, while
#   the step runs; hold: a file of data/ (queue/<id>.json, auto-continue.json)
#   the host holds open, read-shared and not delete-shared (an open without
#   FileShare.Delete), as the generator opens it;
# - step: the host sends this case to the step, as native/overlay/collect/src/
#   autochat.rs needs_step says: the answer is the step's own, and the runner
#   checks the host's choice, not its answer;
# - args: {id, title, value}, as the console's auto chip sends them.
#
# The answer is {answer, state, data, queue, jobs, prompts, jobsLog}:
# - answer: the step's {done, say, request}: say the one said event {kind, text,
#   tone}, request {id, value, removed} where it was done, else null;
# - state: data/auto-continue.json after, its JSON read back with its keys
#   sorted ordinally (its text where it is none), null for no file;
# - data: the names in data/ after, sorted ordinally (the case's own files and
#   what the step made);
# - queue: every name in data/queue after; jobs: the .json files read back, by
#   name, their keys sorted ordinally; prompts: the other files, their text;
#   jobsLog: jobs.log cut at each line feed, the stamp taken off the front.
# A state file in use through the write's tries is said in the operating
# system's words, which .NET's and Rust's give differently: the generator and
# the runner both make the text after `auto-continue: ` `<in use>`.

$script:NvAcNow = '2026-10-19T03:00:00.0000000Z'

function Get-NvAcId([int]$N) { '{0:x2}{0:x2}{0:x2}{0:x2}-0c0c-40c0-80c0-0c0c0c0c{0:x4}' -f $N }
function Get-NvAcJobId([int]$N) { '20261019-1200{0:d2}-ac{0:d2}' -f $N }

function New-NvAcJob([int]$N, [string]$State = 'queued', [string]$Sid = '', [string]$Title = 'Fix the build', [bool]$Auto = $true, [string]$Id = '') {
    # <Id>.json and the prompt it names: a job another process left in the
    # queue, created at 01:<N>; an auto job is one auto-continue queued
    if (-not $Id) { $Id = Get-NvAcJobId $N }
    if (-not $Sid) { $Sid = Get-NvAcId $N }
    $o = [ordered]@{
        id = $Id; seq = $N; kind = 'continue'; state = $State; provider = 'claude'; sessionId = $Sid
        title = $Title; createdAt = ('2026-10-19T01:{0:d2}:00.0000000Z' -f $N); promptFile = "$Id.md"
        rule = $(if ($Auto) { 'auto' } else { 'continue' }); home = $null
    }
    if ($Auto) { $o['auto'] = $true; $o['cutUuid'] = "u-$N" }
    [ordered]@{ name = "$Id.json"; text = (ConvertTo-NvJson $o -Compress) }
    [ordered]@{ name = "$Id.md"; text = 'Continue from where you left off.' }
}

function New-NvAcState($Chats = $null, $Streak = $null, [hashtable]$More = $null) {
    # the text of an auto-continue.json: Chats and Streak {id = value} in order
    $o = [ordered]@{ v = 1; since = $null; noticed = $false; told = $false; chats = $(if ($Chats) { $Chats } else { [ordered]@{} }); streak = $(if ($Streak) { $Streak } else { [ordered]@{} }) }
    if ($More) { foreach ($k in $More.Keys) { $o[$k] = $More[$k] } }
    return (ConvertTo-NvJson $o -Compress)
}

function New-NvAcEntry([string]$Auto, [string]$Title = 'Fix the build') { [ordered]@{ auto = $Auto; at = 'earlier'; title = $Title } }

function New-NvAcCase([string]$Name, [string]$Id, [string]$Value, $F = $null, [string]$Title = 'Fix the build') {
    if (-not $F) { $F = [ordered]@{} }
    $z = [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 }
    $i = [ordered]@{ zone = $z; now = $script:NvAcNow }
    foreach ($k in 'config', 'state', 'queueFile', 'lock', 'hold', 'step') { if ($F.Contains($k)) { $i[$k] = $F[$k] } }
    if ($F.Contains('queue')) { $i['queue'] = @($F['queue']) }
    $i['args'] = [ordered]@{ id = $Id; title = $Title; value = $Value }
    [ordered]@{ name = $Name; input = $i }
}

# --- the step, under the seams -------------------------------------------------

function ConvertTo-NvAcNorm($V) {
    # a value read back: an object's keys sorted ordinally
    if ($null -eq $V) { return $null }
    $pairs = $null
    if ($V -is [System.Management.Automation.PSCustomObject]) { $pairs = @($V.PSObject.Properties | ForEach-Object { , @($_.Name, $_.Value) }) }
    elseif ($V -is [System.Collections.IDictionary]) { $pairs = @($V.PSBase.Keys | ForEach-Object { , @([string]$_, $V[$_]) }) }
    if ($null -ne $pairs) {
        $names = [string[]]@($pairs | ForEach-Object { $_[0] })
        [Array]::Sort($names, [StringComparer]::Ordinal)
        $o = [ordered]@{}
        foreach ($n in $names) { $o[$n] = ConvertTo-NvAcNorm (@($pairs | Where-Object { $_[0] -ceq $n })[0][1]) }
        return $o
    }
    if ($V -is [string]) { return $V }
    if ($V -is [System.Collections.IEnumerable]) { return , @(foreach ($x in $V) { , (ConvertTo-NvAcNorm $x) }) }
    return $V
}

function Read-NvAcJsonOrText([string]$Path) {
    $text = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($Path))
    if (-not $text.Trim()) { return $text }
    try { return (ConvertTo-NvAcNorm (Read-NvJson $text)) }
    catch { return $text }
}

function Get-NvAcNames([string]$Dir, [switch]$Files) {
    # a folder's names, sorted ordinally: its files, or with folders too
    $names = [string[]]@(if (Test-Path -LiteralPath $Dir -PathType Container) { Get-ChildItem -LiteralPath $Dir -Force -File:$Files | ForEach-Object { $_.Name } })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    return $names
}

function Set-NvAcFiles($In, [string]$Data) {
    $u8 = $script:NvUtf8
    if (Get-NvHas $In 'config') { [IO.File]::WriteAllBytes($script:ChatqConfigPath, $u8.GetBytes([string]$In.config)) }
    if (Get-NvHas $In 'state') { [IO.File]::WriteAllBytes($script:ChatqAutoPath, $u8.GetBytes([string]$In.state)) }
    if (Get-NvHas $In 'queueFile') { [IO.File]::WriteAllBytes($script:ChatqQueueDir, $u8.GetBytes([string]$In.queueFile)) }
    foreach ($f in @(if (Get-NvHas $In 'queue') { $In.queue })) {
        $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
        [IO.File]::WriteAllBytes((Join-Path $script:ChatqQueueDir ([string]$f.name)), $u8.GetBytes([string]$f.text))
    }
}

# the step in a function of its own; what the host holds is let go as it answers
function Invoke-NvAcRun($In, [string]$Data) {
    # the clock is pinned, so a wait that ends by the clock (Open-ChatqLock's 3 s)
    # would never end: a sleep moves the clock on instead of waiting - in a case
    # of the lock held only, where nothing is stamped (the reads and writes
    # that retry sleep on a clock a pinned `at` must not feel)
    function Start-Sleep {
        param([int]$Milliseconds = 0, [int]$Seconds = 0)
        if (Get-NvHas $In 'lock') { $script:NvClock = $script:NvClock.AddMilliseconds($Milliseconds + 1000 * $Seconds) }
    }
    $A = Read-NvJson (ConvertTo-NvJson $In.args -Compress)
    $held = [System.Collections.Generic.List[object]]::new()
    try {
        if (Get-NvHas $In 'lock') { $held.Add([IO.File]::Open($script:ChatqAutoLockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)) }
        if (Get-NvHas $In 'hold') { $held.Add([IO.File]::Open((Join-Path $Data ([string]$In.hold)), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)) }
        return (Invoke-ChatOverlayActStep 'console-auto' $A)
    }
    finally { foreach ($h in $held) { $h.Dispose() } }
}

Register-NvVector -Name 'overlay-autochat' -About "the console-auto step the Rust host would run itself (native/overlay/collect/src/autochat.rs): Invoke-ChatOverlayActStep's console-auto op, so Invoke-ChatOverlayConsoleAuto - Set-ChatqAutoChat by 'the console' (a chat's always, never or default in data/auto-continue.json under Update-ChatqAutoState's lock, never removing the continues auto-continue queued for it through Remove-ChatqJob), its messages trimmed and joined - as the step's {done, say, request}, the state file after, and the jobs, prompts and jobs.log lines left; the input is one call over a data folder" -Cases {
    $s1, $s2, $s3 = (Get-NvAcId 1), (Get-NvAcId 2), (Get-NvAcId 3)
    $mk = { param($n, $id, $v, $f, $t = 'Fix the build') New-NvAcCase $n $id $v $f $t }
    $on = ConvertTo-NvJson ([ordered]@{ autoContinue = 'on' }) -Compress
    $ask = ConvertTo-NvJson ([ordered]@{ autoContinue = 'ask' }) -Compress
    $off = ConvertTo-NvJson ([ordered]@{ autoContinue = 'off' }) -Compress
    $never1 = New-NvAcState ([ordered]@{ $s1 = (New-NvAcEntry 'never') })
    $another = [ordered]@{ $s2 = (New-NvAcEntry 'always' 'Other chat'); $s3 = (New-NvAcEntry 'never' 'Third chat') }
    $mix = [ordered]@{ $s1 = (New-NvAcEntry 'never'); $s2 = (New-NvAcEntry 'always' 'Other chat') }
    $stk = [ordered]@{ $s1 = [ordered]@{ n = 2; uuid = 'u-9' }; $s2 = [ordered]@{ n = 1; uuid = $null }; $s3 = 2 }

    # --- default: the entry goes, the switch's mode is said -------------------------------
    & $mk 'default: drops the chat''s entry, the switch is on' $s1 'default' ([ordered]@{ config = $on; state = $never1 })
    & $mk 'default: the switch is ask' $s1 'default' ([ordered]@{ config = $ask; state = $never1 })
    & $mk 'default: the switch is off' $s1 'default' ([ordered]@{ config = $off; state = $never1 })
    & $mk 'default: no config.json, the switch reads ask' $s1 'default' ([ordered]@{ state = $never1 })
    & $mk 'default: no entry and no state file writes the file' $s1 'default' ([ordered]@{ config = $on })
    & $mk 'default: the other chats'' entries stay' $s1 'default' ([ordered]@{ config = $on; state = (New-NvAcState $mix) })
    & $mk 'default: the id in another case drops the entry' $s1.ToUpperInvariant() 'default' ([ordered]@{ config = $on; state = $never1 })
    & $mk 'default: its streak stays' $s1 'default' ([ordered]@{ config = $on; state = (New-NvAcState $mix $stk) })
    & $mk 'default: an auto job queued for it stays' $s1 'default' ([ordered]@{ config = $on; state = $never1; queue = @(New-NvAcJob 1 -Sid $s1) })

    # --- always: the entry written, the streak started over --------------------------------
    & $mk 'always: no state file' $s1 'always' ([ordered]@{ config = $on })
    & $mk 'always: replaces never, its streak goes, the others stay' $s1 'always' ([ordered]@{ config = $on; state = (New-NvAcState $mix $stk) })
    & $mk 'always: a bare number streak of the chat goes' $s3 'always' ([ordered]@{ state = (New-NvAcState $null $stk) }) 'Third chat'
    & $mk 'always: the id in another case keeps the entry''s spelling' $s1.ToUpperInvariant() 'always' ([ordered]@{ state = (New-NvAcState ([ordered]@{ $s1 = (New-NvAcEntry 'never') })) })
    & $mk 'always: since, noticed and told stay' $s1 'always' ([ordered]@{ state = (New-NvAcState $another $null @{ since = '2026-10-18T05:00:00.0000000Z'; noticed = $true; told = $true }) })
    & $mk 'always: an entry that says neither always nor never is not kept' $s1 'always' ([ordered]@{ state = (New-NvAcState ([ordered]@{ $s2 = [ordered]@{ auto = 'maybe'; at = 'earlier'; title = 'Odd' }; $s3 = (New-NvAcEntry 'never' 'Third chat') })) })
    & $mk 'always: the title with a quote and spaces' $s1 'always' ([ordered]@{}) '  Fix the "build"  '
    & $mk 'always: an empty title' $s1 'always' ([ordered]@{}) ''
    & $mk 'always: a Korean title' $s1 'always' ([ordered]@{}) ((U '\uD55C\uAE00') + ' 3')
    & $mk 'always: an auto job queued for it stays' $s1 'always' ([ordered]@{ queue = @(New-NvAcJob 1 -Sid $s1) })

    # --- never: the entry written, the continues auto-continue queued taken away ------------
    & $mk 'never: no state file and no job' $s1 'never' ([ordered]@{})
    & $mk 'never: its auto job is removed and said' $s1 'never' ([ordered]@{ state = (New-NvAcState $another); queue = @(New-NvAcJob 1 -Sid $s1) })
    # the chat's two auto jobs go, in the queue's order; a job you queued, another
    # chat's auto job, one running and one done stay
    & $mk 'never: two auto jobs go, the others stay' $s1 'never' ([ordered]@{ queue = @(New-NvAcJob 1 -Sid $s1; New-NvAcJob 2 -Sid $s1; New-NvAcJob 3 -Sid $s1 -Auto $false; New-NvAcJob 4 -Sid $s2; New-NvAcJob 5 'running' -Sid $s1; New-NvAcJob 6 'done' -Sid $s1) })
    & $mk 'never: a job you queued stays' $s1 'never' ([ordered]@{ queue = @(New-NvAcJob 1 -Sid $s1 -Auto $false) })
    & $mk 'never: the chat''s job by its session id in another case' $s1.ToUpperInvariant() 'never' ([ordered]@{ queue = @(New-NvAcJob 1 -Sid $s1) })
    & $mk 'never: its streak stays' $s1 'never' ([ordered]@{ state = (New-NvAcState $mix $stk) })
    & $mk 'never: replaces always' $s2 'never' ([ordered]@{ state = (New-NvAcState $mix) }) 'Other chat'
    & $mk 'never: the job file is in use, so it stays and is not said' $s1 'never' ([ordered]@{ queue = @(New-NvAcJob 1 -Sid $s1); hold = "queue/$(Get-NvAcJobId 1).json" })
    $twin = @(New-NvAcJob 1 -Sid $s1)
    & $mk 'never: an id in two job files is no one job, so neither goes' $s1 'never' ([ordered]@{ queue = @($twin[0], $twin[1], [ordered]@{ name = "$(Get-NvAcJobId 1)-copy.json"; text = $twin[0].text }) })
    & $mk 'never: a jobs.log line says who removed it' $s1 'never' ([ordered]@{ queue = @(New-NvAcJob 1 -Sid $s1 -Title 'Fix: the build') })
    & $mk 'never: the title with a quote' $s1 'never' ([ordered]@{ queue = @(New-NvAcJob 1 -Sid $s1) }) 'Fix ''the'' build'

    # --- not asked, or not set --------------------------------------------------------------
    & $mk 'refused: no chat picked' '' 'never' ([ordered]@{ state = $never1; queue = @(New-NvAcJob 1 -Sid $s1) })
    & $mk 'refused: no such choice, another case' $s1 'Never' ([ordered]@{ state = $never1 })
    & $mk 'refused: no such choice, a word' $s1 'maybe' ([ordered]@{})
    & $mk 'refused: no value' $s1 '' ([ordered]@{})

    # --- the state file that is not as expected, the lock, a file in use -------------------
    & $mk 'state: a file that is no json is written over' $s1 'always' ([ordered]@{ state = 'this is not json {' })
    & $mk 'state: an empty file is written over' $s1 'never' ([ordered]@{ state = ''; queue = @(New-NvAcJob 1 -Sid $s1) })
    & $mk 'state: an object with none of its parts' $s1 'always' ([ordered]@{ state = '{}' })
    & $mk 'state: a list of two entries is no entry' $s1 'always' ([ordered]@{ state = '[1,2]' })
    & $mk 'state: held open, nothing is written and no job is removed' $s1 'never' ([ordered]@{ state = $never1; queue = @(New-NvAcJob 1 -Sid $s1); hold = 'auto-continue.json' })
    & $mk 'lock: held, nothing is written' $s1 'always' ([ordered]@{ state = $never1; lock = $true })
    & $mk 'lock: held, never removes no job' $s1 'never' ([ordered]@{ queue = @(New-NvAcJob 1 -Sid $s1); lock = $true })

    # --- what the host leaves to the step (needs_step) --------------------------------------
    & $mk 'step: a streak that will not cast' $s1 'always' ([ordered]@{ step = $true; state = (New-NvAcState $null ([ordered]@{ $s2 = [ordered]@{ n = 'many'; uuid = $null } })) })
    & $mk 'step: a state file read as repaired (a lone surrogate escape)' $s1 'always' ([ordered]@{ step = $true; state = '{"v":1,"chats":{"' + $s2 + '":{"auto":"never","at":"earlier","title":"x\ud800"}},"streak":{}}' })
    & $mk 'step: never, the queue is a file where the folder would be' $s1 'never' ([ordered]@{ step = $true; queueFile = 'not a folder' })
    & $mk 'native: always, the queue is a file where the folder would be' $s1 'always' ([ordered]@{ queueFile = 'not a folder' })
}  -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone.id) {
            Use-NvClock ([string]$In.now) {
                Set-NvAcFiles $In $data
                $script:ChatqAutoCache = $null
                $r = Invoke-NvAcRun $In $data
                $o = [ordered]@{}
                $say = @(foreach ($e in @($r.say)) {
                        $x = [ordered]@{}
                        foreach ($k in $e.PSBase.Keys) { $x[[string]$k] = $e[$k] }
                        if ($x['text'] -is [string] -and ([string]$x['text']).StartsWith('auto-continue: ') -and ([string]$x['text']) -match 'being used by another process') { $x['text'] = 'auto-continue: <in use>' }
                        $x
                    })
                $o['answer'] = [ordered]@{ done = [bool]$r.done; say = $say; request = $r.request }
                $o['state'] = $(if (Test-Path -LiteralPath $script:ChatqAutoPath -PathType Leaf) { Read-NvAcJsonOrText $script:ChatqAutoPath } else { $null })
                $o['data'] = [string[]]@(Get-NvAcNames $script:ChatqData)
                $o['queue'] = [string[]]@(Get-NvAcNames $script:ChatqQueueDir)
                $jobs = [ordered]@{}
                $prompts = [ordered]@{}
                foreach ($n in (Get-NvAcNames $script:ChatqQueueDir -Files)) {
                    $p = Join-Path $script:ChatqQueueDir $n
                    if ($n.EndsWith('.json', [StringComparison]::Ordinal)) { $jobs[$n] = Read-NvAcJsonOrText $p }
                    else { $prompts[$n] = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($p)) }
                }
                $o['jobs'] = $jobs
                $o['prompts'] = $prompts
                $lp = Join-Path $script:ChatqLogDir 'jobs.log'
                $o['jobsLog'] = @(if (Test-Path -LiteralPath $lp) {
                        $parts = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($lp)).Split("`n")
                        foreach ($line in $parts) { if ($line) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') } }
                    })
                $o
            }
        }
    }
}
