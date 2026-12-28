# tests/vectors/overlay-ask-answer.ps1: native/vectors/overlay-ask-answer.json,
# the reset ask's continue as the ask-answer step does it, before the Rust host
# runs it itself: Invoke-ChatOverlayActStep 'ask-answer' (src/overlay-host.ps1)
# with answer continue - the ask rebuilt, the timer's seconds line,
# Complete-ChatqResetAsk (Invoke-ChatqContinueChats, the data/auto markers, the
# words), the balloon and Wait-ChatOverlayAskWatcher. leave is
# overlay-actions'; the name ask-answer is the phone's sealed answer.
#
# An input is one call over a data/ of the case's own, as
# overlay-lookqueue-step.ps1's (whose fixture helpers this uses), {D}, {d} and
# {G} the same: zone, now, mkdirs, files, queue, markers as there, and
# - config, state: the text of data/config.json (overlay.askAutoSeconds, the
#   timer's seconds) and data/state.json (slots, for the said words).
# - watcher: what the watcher is like where one is asked for (default up):
#     up         data/watcher.lock held from the start; asked, alive
#     started    none; the request spawns one, which takes the lock
#     restarted  asked as alive but gone (on its way out); the one started
#                again by the wait takes the lock
#     failed     the request spawns one that never takes the lock
#     lost       asked as alive but gone, and the one started again never comes
#   The clock moves only by the wait's own sleeps.
# - args: the step's {answer, keys, source, ask}; claudeHome ({D}\claude) is
#   added here. ask is Ask::to_step_json's {count, resetsAt, items, keys,
#   restart, cause, left}, or null.
#
# The answer is {result, log, watcher, restarts, jobs, prompts, jobsLog,
# markers}: the step's {done, say, request} (say's balloons, their keys sorted
# ordinally), the overlay log lines {text, always}, the wake of each
# Request-ChatqWatcher call, how many watchers the wait started again, and the
# rest as overlay-lookqueue-step's.

function New-NvAskGoAsk($Rows, $Keys = $null) {
    # the reset ask over $Rows as the host sends it; a key is <id>_<uuid>
    $rows1 = @($Rows)
    if ($null -eq $Keys) { $Keys = @($rows1 | ForEach-Object { "$($_.id)_$($_.limitUuid)" }) }
    $resets = @($rows1 | Where-Object { $_.resetsAt } | ForEach-Object { $_.resetsAt })
    [ordered]@{
        count = $rows1.Count; resetsAt = $(if ($resets.Count) { $resets[0] } else { $null }); items = $rows1; keys = @($Keys)
        restart = @($rows1 | Where-Object { $_.why -eq 'restart' }).Count; cause = ''; left = @()
    }
}

function New-NvAskGoCase([string]$Name, $Rows, $F = $null) {
    # one continue of every chat of $Rows from mac, each with its transcript
    # unless -F says otherwise (files, keys, source, ask, and the fixture's)
    if ($null -eq $F) { $F = [ordered]@{} }
    $i = [ordered]@{ zone = [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 }; now = $script:NvLookNow }
    foreach ($k in 'config', 'state') { if ($F.Contains($k)) { $i[$k] = $F[$k] } }
    $i['mkdirs'] = $(if ($F.Contains('mkdirs')) { @($F['mkdirs']) } else { @('proj') })
    foreach ($k in 'files', 'queue', 'markers') { if ($F.Contains($k)) { $i[$k] = @($F[$k]) } }
    if ($F.Contains('watcher')) { $i['watcher'] = $F['watcher'] }
    $ask = if ($F.Contains('ask')) { $F['ask'] } else { New-NvAskGoAsk $Rows }
    $keys = if ($F.Contains('keys')) { @($F['keys']) } else { @($ask.keys) }
    $i['args'] = [ordered]@{
        answer = 'continue'; keys = $keys; source = $(if ($F.Contains('source')) { $F['source'] } else { 'mac' }); ask = $ask
    }
    [ordered]@{ name = $Name; input = $i }
}

# the step in a function of its own, so that the functions it defines are the
# tool's callees' to find
function Invoke-NvAskGoRun($In, [string]$Data, [string]$ChatHome) {
    $script:NvAskGoLog = [System.Collections.Generic.List[object]]::new()
    $script:NvAskGoWake = [System.Collections.Generic.List[string]]::new()
    $script:NvAskGoRestarts = 0
    $script:NvAskGoLock = $null
    $script:NvAskGoMode = if (Get-NvHas $In 'watcher') { [string]$In.watcher } else { 'up' }
    $script:NvAskGoClaudeBlockFn = Get-Command Get-ChatqClaudeBlock -CommandType Function
    $script:NvAskGoCodexBlockFn = Get-Command Get-ChatqCodexBlock -CommandType Function
    $script:ChatqAutoCache = $null
    $script:ChatqAutoSaid = @{}
    # the block readers kept off the real ~/.claude and ~/.codex, as
    # overlay-lookqueue-step's are
    function Get-ChatqClaudeBlock {
        param([string]$ConfigDir)
        & $script:NvAskGoClaudeBlockFn -ConfigDir $(if ($ConfigDir) { $ConfigDir } else { $ChatHome })
    }
    function Get-ChatqCodexBlock {
        param([string]$ConfigDir)
        & $script:NvAskGoCodexBlockFn -ConfigDir $(if ($ConfigDir) { $ConfigDir } else { Join-Path $Data 'codex' })
    }
    function Write-ChatOverlayLog {
        param([string]$Text, [switch]$Always)
        [void]$script:NvAskGoLog.Add([ordered]@{ text = $Text; always = [bool]$Always })
    }
    function Request-ChatqWatcher {
        param([string]$Wake = 'poke')
        [void]$script:NvAskGoWake.Add($Wake)
        $m = $script:NvAskGoMode
        if ($m -eq 'started') { $script:NvAskGoLock = [IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
        $alive = $m -in 'up', 'restarted', 'lost'
        return [pscustomobject]@{ Alive = $alive; Spawned = -not $alive; Respawned = $false; At = (Get-Date) }
    }
    function Start-ChatqWatcherProcess {
        $script:NvAskGoRestarts++
        if ($script:NvAskGoMode -eq 'restarted') { $script:NvAskGoLock = [IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
        return $true
    }
    function Start-Sleep {
        param([int]$Milliseconds = 0, [int]$Seconds = 0)
        Set-NvClock ($script:NvClock.AddMilliseconds($Milliseconds + 1000 * $Seconds).ToUniversalTime().ToString('o'))
    }
    $A = Read-NvJson (Expand-NvLookText (ConvertTo-NvJson $In.args -Compress) $Data -Json)
    $A | Add-Member -NotePropertyName claudeHome -NotePropertyValue $ChatHome
    try {
        if ($script:NvAskGoMode -eq 'up') { $script:NvAskGoLock = [IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
        return (Invoke-ChatOverlayActStep 'ask-answer' $A)
    }
    finally {
        if ($script:NvAskGoLock) { $script:NvAskGoLock.Dispose(); $script:NvAskGoLock = $null }
    }
}

Register-NvVector -Name 'overlay-ask-answer' -About "the reset ask's continue as the ask-answer step does it (Invoke-ChatOverlayActStep 'ask-answer', answer continue: Complete-ChatqResetAsk, Invoke-ChatqContinueChats, Save-ChatqAskAnswer, Wait-ChatOverlayAskWatcher), as the step's {done, say, request}, the overlay log lines, the watcher's calls, and the jobs, prompts, jobs.log lines and data/auto markers they leave; the input is one call over a data folder, {D}, {d} and {G} standing for it and the slug of its proj folder" -Cases {
    $c1, $c2, $c3 = (New-NvLookChat 1), (New-NvLookChat 2 'Review the diff'), (New-NvLookChat 3 'Rebuild the cache')
    $r1 = New-NvLookLimitRow 1
    $r2 = New-NvLookLimitRow 2 'Review the diff'
    $r3 = New-NvLookLimitRow 3 'Rebuild the cache'
    $i1 = Get-NvLookId 1
    $i2 = Get-NvLookId 2
    $k1 = "${i1}_u-1"
    $k2 = "${i2}_u-2"
    $other = 'zzzzzzzz-0000-4000-8000-000000000009_lim-9'
    $cfg = '{"overlay":{"askAutoSeconds":20}}'
    $hangul = U '\uD55C\uAE00'
    $job = { param($id, $seq, $st, $sid, $kind = 'prompt') New-NvLookJob $id $seq $st $kind $sid }
    $one = [ordered]@{ files = @($c1) }
    $two = [ordered]@{ files = @($c1, $c2) }
    $with = { param($base, $more)
        $f = [ordered]@{}
        foreach ($k in @($base.PSBase.Keys)) { $f[$k] = $base[$k] }
        foreach ($k in @($more.PSBase.Keys)) { $f[$k] = $more[$k] }
        $f
    }

    # --- the basics ------------------------------------------------------------
    New-NvAskGoCase 'one chat queued, from mac' @($r1) $one
    New-NvAskGoCase 'one chat queued, from the timer: the seconds line' @($r1) (& $with $one ([ordered]@{ config = $cfg; source = 'timer' }))
    New-NvAskGoCase 'from the timer with no config.json: 0 seconds' @($r1) (& $with $one ([ordered]@{ source = 'timer' }))
    New-NvAskGoCase 'an empty source is overlay' @($r1) (& $with $one ([ordered]@{ source = '' }))
    New-NvAskGoCase 'two chats, the watcher poked once' @($r1, $r2) $two
    New-NvAskGoCase 'three chats, one slot' @($r1, $r2, $r3) ([ordered]@{ files = @($c1, $c2, $c3) })
    New-NvAskGoCase 'three chats, three slots: at once' @($r1, $r2, $r3) ([ordered]@{ files = @($c1, $c2, $c3); state = '{"slots":3}' })
    New-NvAskGoCase 'three chats, two slots: at a time' @($r1, $r2, $r3) ([ordered]@{ files = @($c1, $c2, $c3); state = '{"slots":2}' })
    New-NvAskGoCase 'a Korean title' @((New-NvLookLimitRow 1 $hangul)) ([ordered]@{ files = @((New-NvLookChat 1 $hangul)) })

    # --- picking -----------------------------------------------------------------
    New-NvAskGoCase 'keys: one of two' @($r1, $r2) (& $with $two ([ordered]@{ keys = @($k2) }))
    New-NvAskGoCase 'keys: in capitals' @($r1, $r2) (& $with $two ([ordered]@{ keys = @($k1.ToUpper(), $k2.ToUpper()) }))
    New-NvAskGoCase 'keys: one twice queues one' @($r1) (& $with $one ([ordered]@{ keys = @($k1, $k1) }))
    New-NvAskGoCase 'keys: one the ask has beside one it does not' @($r1) (& $with $one ([ordered]@{ keys = @($other, $k1) }))
    New-NvAskGoCase 'stale: a key the ask does not have' @($r1) (& $with $one ([ordered]@{ keys = @($other) }))
    New-NvAskGoCase 'stale: a bare chat id is no key' @($r1) (& $with $one ([ordered]@{ keys = @($i1) }))
    New-NvAskGoCase 'stale: no keys' @($r1) (& $with $one ([ordered]@{ keys = @() }))
    New-NvAskGoCase 'stale: an empty key and a null one' @($r1) (& $with $one ([ordered]@{ keys = @('', $null) }))
    New-NvAskGoCase 'stale: no ask' @($r1) (& $with $one ([ordered]@{ ask = $null; keys = @($k1) }))
    New-NvAskGoCase 'stale: from the timer, no seconds line' @($r1) (& $with $one ([ordered]@{ config = $cfg; source = 'timer'; keys = @($other) }))
    New-NvAskGoCase 'the timer with one key of two matching: the seconds line' @($r1, $r2) (& $with $two ([ordered]@{ config = $cfg; source = 'timer'; keys = @($other, $k2.ToUpper()) }))

    # --- kinds -------------------------------------------------------------------
    $cr1 = New-NvLookCrashRow 1 'Fix the build' 'oom' 'h4242' $true @((New-NvLookTask 'workflow' 'wf-1' 'build the docs'), (New-NvLookTask 'agent' 'ag-2' ''))
    $cr2 = New-NvLookCrashRow 2 'Review the diff' 'oom' '11111111-2222-4333-8444-555555555555' $false
    New-NvAskGoCase 'restart alone, mid-turn with tasks' @($cr1) $one
    New-NvAskGoCase 'restarts alone, two' @($cr1, $cr2) $two
    New-NvAskGoCase 'a restart beside a limit chat' @($cr1, $r2) $two
    New-NvAskGoCase 'an overloaded chat has no reset' @((New-NvLookOverloadedRow 1)) $one

    # --- chats that have a job already ----------------------------------------------
    $q1 = & $job 'j-q' 4 'queued' $i1
    $many = @((& $job 'j-run' 2 'running' $i1), (& $job 'j-q1' 4 'queued' $i1), (& $job 'j-q2' 7 'queued' $i1 'continue'), (& $job 'j-done' 1 'done' $i1), (& $job 'j-in' 3 'needs-input' $i1))
    New-NvAskGoCase 'had: one queued job, the watcher not asked' @($r1) ([ordered]@{ queue = @($q1) })
    New-NvAskGoCase 'had: queued and running jobs, all their seqs' @($r1) ([ordered]@{ queue = $many })
    New-NvAskGoCase 'had: beside a chat queued now' @($r1, $r2) (& $with $two ([ordered]@{ queue = $many }))
    New-NvAskGoCase 'had: two chats' @($r1, $r2) ([ordered]@{ queue = @($q1, (& $job 'j-o' 5 'running' $i2)) })
    New-NvAskGoCase 'had: two rows of one chat, the second had' @($r1, (New-NvLookLimitRow 1 'Fix the build' '2026-10-19T02:05:00.0000000Z' '2026-10-19T04:00:00.0000000Z' 'u-9')) $one
    New-NvAskGoCase 'had: a job done or needing input is no job' @($r1) (& $with $one ([ordered]@{ queue = @((& $job 'j-done' 1 'done' $i1), (& $job 'j-in' 3 'needs-input' $i1)) }))

    # --- failures ----------------------------------------------------------------
    New-NvAskGoCase 'fails: the chat is not found, no marker' @($r1)
    New-NvAskGoCase 'fails: all of two' @($r1, $r2)
    New-NvAskGoCase 'fails: the folder is gone' @($r1) (& $with $one ([ordered]@{ mkdirs = @() }))
    New-NvAskGoCase 'fails: the first queued, the second not found' @($r1, $r2) $one
    New-NvAskGoCase 'fails: the first not found, the second queued' @($r1, $r2) ([ordered]@{ files = @($c2) })
    New-NvAskGoCase 'fails: one not found beside one had' @($r1, $r2) ([ordered]@{ queue = @($q1) })

    # --- markers -------------------------------------------------------------------
    New-NvAskGoCase 'marker: one already there is left as it was' @($r1, $r2) (& $with $two ([ordered]@{ markers = @((New-NvLookMarker "$k1.json" '{"answer":"leave","source":"overlay","seq":[]}')) }))
    New-NvAskGoCase 'marker: a key that makes no file name is not marked' @((New-NvLookLimitRow 1 'Fix the build' '2026-10-19T02:00:00.0000000Z' '2026-10-19T04:00:00.0000000Z' 'a_b'), $r2) $two

    # --- the watcher ----------------------------------------------------------------
    foreach ($w in 'up', 'started', 'restarted', 'failed', 'lost') {
        New-NvAskGoCase "watcher: $w" @($r1) (& $with $one ([ordered]@{ watcher = $w }))
    }
    New-NvAskGoCase 'watcher: failed, not asked where nothing is queued' @($r1) ([ordered]@{ queue = @($q1); watcher = 'failed' })

    # --- a mixed ask, part of it ---------------------------------------------------
    New-NvAskGoCase 'keys: only the restart of a mixed ask' @($cr1, $r2) (& $with $two ([ordered]@{ keys = @("${i1}_h4242") }))
    New-NvAskGoCase 'had: a restart queued beside a limit chat that had one' @($cr1, $r2) (& $with $two ([ordered]@{ queue = @((& $job 'j-o' 5 'queued' $i2)) }))

    # --- the chat as it is now -------------------------------------------------------
    # the job takes the chat's title of now, a failure the one the ask had
    New-NvAskGoCase 'a title changed since the ask, beside a missing chat' @($r1, $r2) ([ordered]@{ files = @((New-NvLookChat 1 'Fix the build again')) })

    # --- long words ------------------------------------------------------------------
    $long = 'Refactor the whole authentication module and then the billing module, part '
    New-NvAskGoCase 'fails: words past 250 characters, cut in the balloon alone' @(
        (New-NvLookLimitRow 1 "${long}one"), (New-NvLookLimitRow 2 "${long}two"), (New-NvLookLimitRow 3 "${long}three"))

    # --- old markers: the step's read of data/auto prunes it -------------------------
    $old = '2026-10-01T00:00:00Z'
    $oldMarks = @(
        (New-NvLookMarker 'gone_u-1.json' '{"answer":"leave","source":"overlay","seq":[]}' $old),
        (New-NvLookMarker 'gone_u-2.shown' '' $old),
        (New-NvLookMarker 'weird name.JSON' '{}' $old),
        (New-NvLookMarker 'gone_u-3.txt' 'kept' $old),
        (New-NvLookMarker 'kept_u-4.shown' ''))
    New-NvAskGoCase 'prune: an old marker of this key is written anew, other old ones go' @($r1) (& $with $one ([ordered]@{ markers = @((New-NvLookMarker "$k1.json" '{"answer":"leave","source":"overlay","seq":[]}' $old)) + $oldMarks }))
    New-NvAskGoCase 'prune: on a stale answer too' @($r1) (& $with $one ([ordered]@{ markers = $oldMarks; keys = @($other) }))

    # --- slots against what was queued ------------------------------------------------
    New-NvAskGoCase 'two chats, five slots' @($r1, $r2) (& $with $two ([ordered]@{ state = '{"slots":5}' }))
    New-NvAskGoCase 'three chats, three slots, one had one' @($r1, $r2, $r3) ([ordered]@{ files = @($c1, $c2, $c3); state = '{"slots":3}'; queue = @($q1) })

    # --- a session id's case -----------------------------------------------------------
    New-NvAskGoCase 'had: a job whose session id is in capitals' @($r1) ([ordered]@{ queue = @((& $job 'j-cap' 4 'queued' $i1.ToUpper()), (& $job 'j-low' 6 'running' $i1)) })
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    $chatHome = Join-Path $data 'claude'
    $wasHome = $script:ChatClaudeHome
    $wasConfig = $env:CLAUDE_CONFIG_DIR
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone.id) {
            Use-NvClock ([string]$In.now) {
                Set-NvLookFiles $In $data
                if (Get-NvHas $In 'state') { [IO.File]::WriteAllBytes($script:ChatqStatePath, $script:NvUtf8.GetBytes([string]$In.state)) }
                $script:ChatIndexStamp = $null
                $script:ChatIndexCache = $null
                $script:ChatClaudeHome = $chatHome
                $env:CLAUDE_CONFIG_DIR = $chatHome
                try {
                    $r = Invoke-NvAskGoRun $In $data $chatHome
                    $o = [ordered]@{}
                    $o['result'] = [ordered]@{
                        done = [bool]$r.done
                        say = @(foreach ($e in @($r.say)) { ConvertTo-NvLookNorm $e $data })
                        request = [ordered]@{ stale = [bool]$r.request.stale; queued = [int]$r.request.queued; watcher = [string]$r.request.watcher }
                    }
                    $o['log'] = @($script:NvAskGoLog | ForEach-Object { [ordered]@{ text = (Convert-NvLookBack $_.text $data); always = [bool]$_.always } })
                    $o['watcher'] = [string[]]@($script:NvAskGoWake)
                    $o['restarts'] = [int]$script:NvAskGoRestarts
                    $jobs = [ordered]@{}
                    $prompts = [ordered]@{}
                    foreach ($n in (Get-NvLookFiles $script:ChatqQueueDir $data)) {
                        $p = Join-Path $script:ChatqQueueDir $n
                        if ($n.EndsWith('.json', [StringComparison]::Ordinal)) { $jobs[$n] = Read-NvLookJsonOrText $p $data }
                        else { $prompts[$n] = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($p)) }
                    }
                    $o['jobs'] = $jobs
                    $o['prompts'] = $prompts
                    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
                    $o['jobsLog'] = @(if (Test-Path -LiteralPath $lp) {
                            $parts = $script:NvUtf8.GetString([IO.File]::ReadAllBytes($lp)).Split("`n")
                            foreach ($line in $parts) { if ($line) { Convert-NvLookBack ([regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '')) $data } }
                        })
                    $markers = [ordered]@{}
                    foreach ($n in (Get-NvLookFiles $script:ChatqAutoDir $data)) {
                        $markers[$n] = Read-NvLookJsonOrText (Join-Path $script:ChatqAutoDir $n) $data
                    }
                    $o['markers'] = $markers
                    $o
                }
                finally {
                    $script:ChatClaudeHome = $wasHome
                    $env:CLAUDE_CONFIG_DIR = $wasConfig
                }
            }
        }
    }
}
