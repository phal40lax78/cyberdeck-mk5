# tests/vectors/jobs-update.ps1: native/vectors/jobs-update.json - a job file
# updated in place, as the console's job buttons update it: Save-ChatqJob
# -Existing (src/queue.ps1) over the job found by its id (Get-ChatqJobsById,
# as Set-ChatqJobRunAs and Remove-ChatqJob find it), Set-ChatqJobFirst, and
# Stop-ChatqJobRun (src/commands.ps1) with Test-ChatqWatcherAlive
# (src/alerts.ps1) and Complete-ChatqJob (src/watcher.ps1), and the prompt
# save of Invoke-ChatOverlayConsoleJob (src/overlay-host.ps1). Rust:
# chatq-core's jobs::update_job and jobedit::{set_first, stop_run,
# save_prompt}, read by native/crates/chatq-core/tests/jobs_update_vectors.rs.
#
# An input is a call: the data/ it starts with - files {path, text | hex},
# a path under data/ with "/" between its names (the folders on the way are
# made), its content as UTF-8 text or as bytes in hex; hold, paths of files
# the call finds open in another process with no sharing, for the whole call:
# data/watcher.lock held is a watcher alive (Test-ChatqWatcherAlive) - then
# op and id, and what the op takes. The clock is input.now, which Get-ChatqStamp
# and the jobs.log lines read.
# - op save: Save-ChatqJob -Existing of the job as its file has it, after
#   `set` ([{name, value}], Set-ChatqProp each, in order), and only while its
#   state is onlyIfState (Set-ChatqJobRunAs' own check; none given, always);
#   removeMeanwhile, a path under data/ removed after the edit and before
#   the save, as a job removed by another shell is. A twin id is refused.
# - op first: Find-ChatqJob -Exact, then Set-ChatqJobFirst.
# - op cancel: Find-ChatqJob -Exact, then Stop-ChatqJobRun.
# - op prompt: Invoke-ChatOverlayConsoleJob's `save` of `text`.
#
# The answer is {result, files, log}. result: save saved, gone (no file holds
# the job, or it was removed meanwhile), twin or declined; first saved or
# gone (none found: gone, or an id in two files); cancel cancelling, failed,
# not running or gone; prompt saved, refused (the job is not queued) or gone.
# files is every file of data/ afterwards but logs/jobs.log and the lock
# files: a .json read back as JSON (its text where it does not read), any
# other as text; by path, sorted ordinally. log
# is jobs.log's lines with the stamp (a time and two spaces) cut off.
#
# What the vector leaves out: a number JSON cannot hold (`NaN`), which 5.1
# writes back bare and Rust as text (native/SPEC.md 8; a unit test of
# chatq-core's jobs holds it); a file that lists other
# jobs, which Rust never writes (the same section); and a job file removed
# between Find-ChatqJob and Set-ChatqJobFirst or Complete-ChatqJob, which
# PowerShell makes again (they save without -Existing) and Rust does not.

$script:NvJobsUpdateNow = '2026-10-19T20:30:15.2500001Z'
$script:NvJobsUpdateId = '20261019-203015-0c0c'

function New-NvJobsUpdateJob {
    # a job as a PowerShell watcher leaves it in its file
    param([string]$Id = $script:NvJobsUpdateId, [string]$State = 'queued', $Seq = 4, [string]$Title = 'Fix the build', [string]$PromptFile = '#4 Fix the build.md')
    $at = '2026-10-19T11:00:00.1234567Z'
    $j = [ordered]@{
        v = 1; id = $Id; seq = $Seq; provider = 'claude'; sessionId = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b0b'
        title = $Title; group = 'proj'; path = $null; cwd = 'proj'; home = $null; kind = 'prompt'; promptFile = $PromptFile
        mode = $null; modeAtQueue = 'default'; model = $null; runModel = $null; first = $null; state = $State
        attempts = 0; retryAs = 'full'; autoContinue = $false; createdAt = $at; startedAt = $null; endedAt = $null
        runnerPid = $null; result = $null; sendNow = $false
        history = @([ordered]@{ at = $at; state = 'queued'; why = 'added' })
    }
    if ($State -eq 'running') {
        $j['startedAt'] = '2026-10-19T12:00:00.7654321Z'
        $j['runnerPid'] = 4242
        $j['attempts'] = 1
        $j['history'] = @($j['history'][0], [ordered]@{ at = '2026-10-19T12:00:00.7654321Z'; state = 'running'; why = 'started' })
    }
    return $j
}

function Edit-NvJobsUpdateJob($Job, $With) {
    # a copy of the job with these properties set: the keys it has in place, the others at the end
    $o = [ordered]@{}
    foreach ($k in $Job.Keys) { $o[$k] = $Job[$k] }
    foreach ($k in $With.Keys) { $o[$k] = $With[$k] }
    return $o
}

function New-NvJobsUpdateFile([string]$Path, [string]$Text) {
    return [ordered]@{ path = $Path; text = $Text }
}

function New-NvJobsUpdateHexFile([string]$Path, [string]$Hex) {
    return [ordered]@{ path = $Path; hex = $Hex }
}

function New-NvJobsUpdateJobFile([string]$Name, $Data) {
    return (New-NvJobsUpdateFile "queue/$Name" (ConvertTo-NvJson $Data -Compress))
}

function Get-NvJobsUpdateStock {
    # the files of a job: its job file and its prompt, which holds the head
    # the queue writes
    param([string]$State = 'queued', [string]$Id = $script:NvJobsUpdateId, [switch]$NoPrompt, [string]$Prompt = "<!-- chatq: prompt for 'Fix the build'. -->`n`nFix it.")
    $out = @(New-NvJobsUpdateJobFile "$Id.json" (New-NvJobsUpdateJob -Id $Id -State $State))
    if (-not $NoPrompt) { $out += , (New-NvJobsUpdateFile 'queue/#4 Fix the build.md' $Prompt) }
    return $out
}

function New-NvJobsUpdateCase {
    param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Op, $Files = @(), [string]$Id = $script:NvJobsUpdateId,
        $Extra, [string[]]$Hold)
    $in = [ordered]@{ now = $script:NvJobsUpdateNow; op = $Op; id = $Id; files = @($Files) }
    if ($Hold) { $in['hold'] = @($Hold) }
    if ($Extra) { foreach ($k in @($Extra.Keys)) { $in[$k] = $Extra[$k] } }
    return [ordered]@{ name = $Name; input = $in }
}

function Get-NvJobsUpdateAnswer {
    # the op, run against the data/ the case made; its result word
    param($In, [string]$Data)
    $id = [string]$In.id
    switch ([string]$In.op) {
        'save' {
            $same = @(Get-ChatqJobsById $id)
            if ($same.Count -gt 1) { return 'twin' }
            if (-not $same.Count) { return 'gone' }
            $j = $same[0]
            if ((Get-NvHas $In 'onlyIfState') -and $j.state -ne [string]$In.onlyIfState) { return 'declined' }
            foreach ($s in @($In.set)) { Set-ChatqProp $j ([string]$s.name) $s.value }
            if (Get-NvHas $In 'removeMeanwhile') { Remove-Item -LiteralPath (Join-Path $Data ([string]$In.removeMeanwhile).Replace('/', [IO.Path]::DirectorySeparatorChar)) -Force }
            if (Save-ChatqJob $j -Existing) { return 'saved' }
            return 'gone'
        }
        'first' {
            $j = Find-ChatqJob $id -Exact
            if (-not $j) { return 'gone' }
            $null = Set-ChatqJobFirst $j
            return 'saved'
        }
        'cancel' {
            $j = Find-ChatqJob $id -Exact
            if (-not $j) { return 'gone' }
            return [string](Stop-ChatqJobRun $j)
        }
        'prompt' {
            $r = Invoke-ChatOverlayConsoleJob ([pscustomobject]@{ id = $id; act = 'save'; value = ''; text = [string]$In.text })
            if ($r.Done) { return 'saved' }
            if ($r.Text -ceq 'that job is gone') { return 'gone' }
            return 'refused'
        }
    }
    throw "no op $($In.op)"
}

Register-NvVector -Name 'jobs-update' -About 'a job file updated in place, as the console''s job buttons do it: Save-ChatqJob -Existing over the job found by its id (Get-ChatqJobsById; the twin refusal, a job removed meanwhile left gone, a state check), Set-ChatqJobFirst, Stop-ChatqJobRun (a cancel file where Test-ChatqWatcherAlive says a watcher holds data/watcher.lock, else Complete-ChatqJob failed, cancelled), and Invoke-ChatOverlayConsoleJob''s prompt save (the queue''s head kept). input: now, files {path under data/, text | hex}, hold (paths held open with no sharing for the call: watcher.lock held is a watcher alive), op save|first|cancel|prompt, id, and for save set [{name, value}], onlyIfState, removeMeanwhile; for prompt text. expect: {result; files: every file of data/ but logs/jobs.log and the locks, a .json read back, by path; log: jobs.log''s lines, the stamp cut off}. Rust: jobs::update_job, jobedit::set_first, jobedit::stop_run, jobedit::save_prompt' -Cases {
    $id = $script:NvJobsUpdateId
    $id2 = '20261019-203016-0c0d'
    $hangul = -join @([char]0xD55C, [char]0xAE00)
    $run = New-NvJobsUpdateJob -State 'running'
    $lock = @(New-NvJobsUpdateFile 'watcher.lock' '')
    $mk = { param($n, $op, $files, $extra, $hold) New-NvJobsUpdateCase -Name $n -Op $op -Files $files -Extra $extra -Hold $hold }
    $sv = { param($set, $more) $e = [ordered]@{ set = @($set) }; if ($more) { foreach ($k in @($more.Keys)) { $e[$k] = $more[$k] } }; $e }
    $set1 = [ordered]@{ name = 'mode'; value = 'plan' }

    # --- save: Save-ChatqJob -Existing over the job found by its id -------------------
    & $mk 'save: a queued job is saved with its edit' 'save' (Get-NvJobsUpdateStock) (& $sv @($set1)) $null
    & $mk 'save: an edit that sets nothing writes the job as it was' 'save' (Get-NvJobsUpdateStock) (& $sv @()) $null
    & $mk 'save: a property it has not is added at the end' 'save' (Get-NvJobsUpdateStock) (& $sv @([ordered]@{ name = 'deferWhy'; value = 'busy' })) $null
    & $mk 'save: a property found in another case keeps its spelling' 'save' (Get-NvJobsUpdateStock) (& $sv @([ordered]@{ name = 'MODE'; value = 'plan' })) $null
    & $mk 'save: a value set to null' 'save' (Get-NvJobsUpdateStock) (& $sv @([ordered]@{ name = 'modeAtQueue'; value = $null })) $null
    & $mk 'save: edits in order, the last of a name wins' 'save' (Get-NvJobsUpdateStock) (& $sv @($set1, [ordered]@{ name = 'model'; value = 'opus' }, [ordered]@{ name = 'mode'; value = 'acceptEdits' })) $null
    & $mk 'save: a list of one stays a list' 'save' (Get-NvJobsUpdateStock) (& $sv @([ordered]@{ name = 'tags'; value = @('one') })) $null
    & $mk 'save: numbers, bools and an object' 'save' (Get-NvJobsUpdateStock) (& $sv @([ordered]@{ name = 'attempts'; value = 3 }, [ordered]@{ name = 'network'; value = $true }, [ordered]@{ name = 'extra'; value = [ordered]@{ a = 1; b = @(1, 2) } })) $null
    & $mk 'save: a Korean title and text with markup characters' 'save' (Get-NvJobsUpdateStock) (& $sv @([ordered]@{ name = 'title'; value = "$hangul <a> & 'b'" })) $null
    & $mk 'save: the job''s other fields are kept as they are' 'save' (@(New-NvJobsUpdateJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'queued'; title = 'T'; note = 'x'; nested = [ordered]@{ deep = @(1, [ordered]@{ k = $null }) }; history = @([ordered]@{ at = '2026-10-19T11:00:00.1234567Z'; state = 'queued'; why = 'added' }) }))) (& $sv @($set1)) $null
    & $mk 'save: a queued job, onlyIfState queued' 'save' (Get-NvJobsUpdateStock) (& $sv @($set1) ([ordered]@{ onlyIfState = 'queued' })) $null
    & $mk 'save: the state in another case is the state' 'save' (Get-NvJobsUpdateStock -State 'Queued') (& $sv @($set1) ([ordered]@{ onlyIfState = 'queued' })) $null
    & $mk 'save: a running job is declined, its file as it was' 'save' (Get-NvJobsUpdateStock -State 'running') (& $sv @($set1) ([ordered]@{ onlyIfState = 'queued' })) $null
    & $mk 'save: a done job is declined' 'save' (Get-NvJobsUpdateStock -State 'done') (& $sv @($set1) ([ordered]@{ onlyIfState = 'queued' })) $null
    & $mk 'save: a running job with no check is saved' 'save' (Get-NvJobsUpdateStock -State 'running') (& $sv @($set1)) $null
    New-NvJobsUpdateCase -Name 'save: the id asked for in upper case finds the job' -Op 'save' -Files (Get-NvJobsUpdateStock) -Id $id.ToUpperInvariant() -Extra (& $sv @($set1))

    # the job's own file, whatever it is named
    & $mk 'save: a job file named otherwise' 'save' (@(New-NvJobsUpdateJobFile 'misnamed.json' (New-NvJobsUpdateJob)) + @(New-NvJobsUpdateFile 'queue/#4 Fix the build.md' 'x')) (& $sv @($set1)) $null
    & $mk 'save: the id''s own name holds another job' 'save' @((New-NvJobsUpdateJobFile "$id.json" (New-NvJobsUpdateJob -Id $id2 -Title 'the other')), (New-NvJobsUpdateJobFile 'mine.json' (New-NvJobsUpdateJob))) (& $sv @($set1)) $null
    & $mk 'save: another job with a like id is no twin' 'save' (@(Get-NvJobsUpdateStock) + @(New-NvJobsUpdateJobFile "$id-2.json" (New-NvJobsUpdateJob -Id "$id-2"))) (& $sv @($set1)) $null
    & $mk 'save: a file that is no job is let be' 'save' (@(Get-NvJobsUpdateStock) + @((New-NvJobsUpdateFile 'queue/broken.json' '{"id":"x"'), (New-NvJobsUpdateFile 'queue/note.txt' 'x'))) (& $sv @($set1)) $null

    # twins: an id two job files hold is no one job
    $twin = New-NvJobsUpdateJobFile 'copy of the job.json' (New-NvJobsUpdateJob)
    & $mk 'save: two job files hold the id' 'save' (@(Get-NvJobsUpdateStock) + @($twin)) (& $sv @($set1)) $null
    & $mk 'save: three job files hold the id' 'save' (@(Get-NvJobsUpdateStock) + @($twin, (New-NvJobsUpdateJobFile 'another copy.json' (New-NvJobsUpdateJob)))) (& $sv @($set1)) $null
    & $mk 'save: two job files hold the id in two cases' 'save' (@(Get-NvJobsUpdateStock) + @(New-NvJobsUpdateJobFile 'upper.json' (New-NvJobsUpdateJob -Id $id.ToUpperInvariant()))) (& $sv @($set1)) $null
    & $mk 'save: a twin, one of them running, the check not asked' 'save' (@(Get-NvJobsUpdateStock -State 'running') + @($twin)) (& $sv @($set1) ([ordered]@{ onlyIfState = 'queued' })) $null

    # a job that is gone, or goes meanwhile
    & $mk 'save: no job file at all' 'save' @() (& $sv @($set1)) $null
    & $mk 'save: another job''s file only' 'save' (Get-NvJobsUpdateStock -Id $id2) (& $sv @($set1)) $null
    & $mk 'save: removed meanwhile is not made again' 'save' (Get-NvJobsUpdateStock) (& $sv @($set1) ([ordered]@{ removeMeanwhile = "queue/$id.json" })) $null
    & $mk 'save: removed meanwhile, a job file named otherwise' 'save' @((New-NvJobsUpdateJobFile 'misnamed.json' (New-NvJobsUpdateJob))) (& $sv @($set1) ([ordered]@{ removeMeanwhile = 'queue/misnamed.json' })) $null

    # the files that read repaired or as a list of the one job (SPEC 2.2)
    $bom = 'efbbbf' + (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes((ConvertTo-NvJson (New-NvJobsUpdateJob) -Compress))))
    & $mk 'save: a file with a BOM is written without it' 'save' @((New-NvJobsUpdateHexFile "queue/$id.json" $bom)) (& $sv @($set1)) $null
    & $mk 'save: a file that is a job with a lone surrogate escape' 'save' @((New-NvJobsUpdateFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"state":"queued","title":"a \ud800 b","history":[]}'))) (& $sv @($set1)) $null
    $badHex = (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes(('{"id":"' + $id + '","seq":4,"state":"queued","title":"a')))) + 'ff' + (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes('b","history":[]}')))
    & $mk 'save: a file with a byte that is no UTF-8' 'save' @((New-NvJobsUpdateHexFile "queue/$id.json" $badHex)) (& $sv @($set1)) $null
    & $mk 'save: a file that is a list of one job' 'save' @((New-NvJobsUpdateFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvJobsUpdateJob) -Compress) + ']'))) (& $sv @($set1)) $null
    & $mk 'save: a file that is a list of one job, the check declines' 'save' @((New-NvJobsUpdateFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvJobsUpdateJob -State 'running') -Compress) + ']'))) (& $sv @($set1) ([ordered]@{ onlyIfState = 'queued' })) $null

    # --- first: Set-ChatqJobFirst ------------------------------------------------------
    & $mk 'first: a queued job is put first' 'first' (Get-NvJobsUpdateStock) $null $null
    & $mk 'first: the stamp of one already first is the new one' 'first' @((New-NvJobsUpdateJobFile "$id.json" (Edit-NvJobsUpdateJob (New-NvJobsUpdateJob) @{ first = '2026-10-19T10:00:00.7654321Z' }))) $null $null
    & $mk 'first: a done job is stamped as well' 'first' (Get-NvJobsUpdateStock -State 'done') $null $null
    & $mk 'first: a running job is stamped as well' 'first' (Get-NvJobsUpdateStock -State 'running') $null $null
    & $mk 'first: a job with no first property gets it at the end' 'first' @((New-NvJobsUpdateJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'queued'; title = 'T'; history = @() }))) $null $null
    & $mk 'first: the property in another case keeps its spelling' 'first' @((New-NvJobsUpdateJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'queued'; title = 'T'; First = $null }))) $null $null
    & $mk 'first: a job file named otherwise' 'first' @((New-NvJobsUpdateJobFile 'misnamed.json' (New-NvJobsUpdateJob))) $null $null
    & $mk 'first: the other jobs'' files are not touched' 'first' (@(Get-NvJobsUpdateStock) + @(Get-NvJobsUpdateStock -Id $id2)) $null $null
    & $mk 'first: two job files hold the id' 'first' (@(Get-NvJobsUpdateStock) + @($twin)) $null $null
    & $mk 'first: no job' 'first' @() $null $null
    & $mk 'first: a file with a BOM is written without it' 'first' @((New-NvJobsUpdateHexFile "queue/$id.json" $bom)) $null $null
    & $mk 'first: a file with a lone surrogate escape' 'first' @((New-NvJobsUpdateFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"state":"queued","title":"a \ud800 b","history":[]}'))) $null $null
    & $mk 'first: a file that is a list of one job' 'first' @((New-NvJobsUpdateFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvJobsUpdateJob) -Compress) + ']'))) $null $null

    # --- cancel: Stop-ChatqJobRun ------------------------------------------------------
    $runFiles = Get-NvJobsUpdateStock -State 'running'
    & $mk 'cancel: a watcher is alive, the cancel file is left for it' 'cancel' (@($runFiles) + $lock) $null @('watcher.lock')
    & $mk 'cancel: a watcher is alive, a cancel file is there already' 'cancel' (@($runFiles) + $lock + @(New-NvJobsUpdateFile "queue/$id.cancel" 'old')) $null @('watcher.lock')
    & $mk 'cancel: a watcher is alive, the job file is not touched' 'cancel' (@(Get-NvJobsUpdateStock -State 'running') + $lock + @(New-NvJobsUpdateFile 'queue/#9 other.md' 'x')) $null @('watcher.lock')
    & $mk 'cancel: no watcher, the lock file is not held' 'cancel' (@($runFiles) + $lock) $null $null
    & $mk 'cancel: no watcher, no lock file' 'cancel' $runFiles $null $null
    & $mk 'cancel: no watcher, the job is marked failed' 'cancel' @((New-NvJobsUpdateJobFile "$id.json" (Edit-NvJobsUpdateJob $run @{ title = "$hangul $([char]0xB7) job" }))) $null $null
    & $mk 'cancel: no watcher, a job file named otherwise' 'cancel' @((New-NvJobsUpdateJobFile 'misnamed.json' $run), (New-NvJobsUpdateFile 'queue/#4 Fix the build.md' 'x')) $null $null
    & $mk 'cancel: no watcher, a runner pid and a result are replaced' 'cancel' @((New-NvJobsUpdateJobFile "$id.json" (Edit-NvJobsUpdateJob $run ([ordered]@{ result = [ordered]@{ kind = "done"; text = "old" }; endLen = 5 })))) $null $null
    & $mk 'cancel: no watcher, the state in another case is running' 'cancel' @((New-NvJobsUpdateJobFile "$id.json" (Edit-NvJobsUpdateJob $run @{ state = "Running" }))) $null $null
    & $mk 'cancel: no watcher, a job naming a chat file that is not there' 'cancel' @((New-NvJobsUpdateJobFile "$id.json" (Edit-NvJobsUpdateJob $run @{ path = 'no/such/chat.jsonl' }))) $null $null
    & $mk 'cancel: no watcher, a repeating job has no next copy' 'cancel' @((New-NvJobsUpdateJobFile "$id.json" (Edit-NvJobsUpdateJob $run @{ every = 'daily 09:00' }))) $null $null
    & $mk 'cancel: no watcher, the other jobs'' files are not touched' 'cancel' (@($runFiles) + @(Get-NvJobsUpdateStock -Id $id2)) $null $null
    foreach ($s in 'queued', 'done', 'failed', 'needs-input', 'skipped', 'cancelling') {
        & $mk "cancel: a $s job is not running, a watcher alive" 'cancel' (@(Get-NvJobsUpdateStock -State $s) + $lock) $null @('watcher.lock')
        & $mk "cancel: a $s job is not running, no watcher" 'cancel' (Get-NvJobsUpdateStock -State $s) $null $null
    }
    & $mk 'cancel: two job files hold the id' 'cancel' (@($runFiles) + @($twin)) $null $null
    & $mk 'cancel: no job' 'cancel' @() $null $null
    & $mk 'cancel: no watcher, a file with a lone surrogate escape' 'cancel' @((New-NvJobsUpdateFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"state":"running","title":"a \ud800 b","history":[{"at":"2026-10-19T11:00:00.1234567Z","state":"queued","why":"added"}]}'))) $null $null
    & $mk 'cancel: no watcher, a file that is a list of one job' 'cancel' @((New-NvJobsUpdateFile "queue/$id.json" ('[' + (ConvertTo-NvJson $run -Compress) + ']'))) $null $null
    $badRun = (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes(('{"id":"' + $id + '","seq":4,"state":"running","title":"a')))) + 'ff' + (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes('b","history":[]}')))
    & $mk 'cancel: a watcher alive, a file with a byte that is no UTF-8 is no matter' 'cancel' (@((New-NvJobsUpdateHexFile "queue/$id.json" $badRun)) + $lock) $null @('watcher.lock')

    # --- prompt: the queue's head kept ---------------------------------------------------
    $tx = { param($t) [ordered]@{ text = $t } }
    & $mk 'prompt: the head the queue wrote is kept' 'prompt' (Get-NvJobsUpdateStock) (& $tx 'Fix it better.') $null
    & $mk 'prompt: a prompt with no head is replaced whole' 'prompt' (Get-NvJobsUpdateStock -Prompt 'old words') (& $tx 'new words') $null
    & $mk 'prompt: the head and the white space after it are kept' 'prompt' (Get-NvJobsUpdateStock -Prompt "  `n<!--chatq:x`ny-->  `r`n`tFix it.") (& $tx 'new') $null
    & $mk 'prompt: the head ends at its first close' 'prompt' (Get-NvJobsUpdateStock -Prompt "<!-- chatq: a --> b --> c") (& $tx 'new') $null
    & $mk 'prompt: a head that is never closed is no head' 'prompt' (Get-NvJobsUpdateStock -Prompt "<!-- chatq: a`n`nFix it.") (& $tx 'new') $null
    & $mk 'prompt: another comment is no head' 'prompt' (Get-NvJobsUpdateStock -Prompt "<!-- note: a -->`nFix it.") (& $tx 'new') $null
    & $mk 'prompt: a head that comes later is no head' 'prompt' (Get-NvJobsUpdateStock -Prompt "Fix it.`n<!-- chatq: a -->") (& $tx 'new') $null
    & $mk 'prompt: empty text leaves the head alone' 'prompt' (Get-NvJobsUpdateStock) (& $tx '') $null
    & $mk 'prompt: Korean text and line breaks' 'prompt' (Get-NvJobsUpdateStock) (& $tx "$hangul`r`n`r`n$hangul") $null
    & $mk 'prompt: text with a close of its own' 'prompt' (Get-NvJobsUpdateStock) (& $tx 'a --> b <!-- chatq: c -->') $null
    & $mk 'prompt: a prompt file with a BOM is read past it' 'prompt' @((New-NvJobsUpdateJobFile "$id.json" (New-NvJobsUpdateJob)), (New-NvJobsUpdateHexFile 'queue/#4 Fix the build.md' ('efbbbf' + (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes("<!-- chatq: a -->`nold")))))) (& $tx 'new') $null
    & $mk 'prompt: a prompt file that is not there is made' 'prompt' (Get-NvJobsUpdateStock -NoPrompt) (& $tx 'new') $null
    & $mk 'prompt: the state in another case is queued' 'prompt' (Get-NvJobsUpdateStock -State 'QUEUED') (& $tx 'new') $null
    foreach ($s in 'running', 'done', 'failed', 'needs-input', 'skipped') {
        & $mk "prompt: a $s job is refused" 'prompt' (Get-NvJobsUpdateStock -State $s) (& $tx 'new') $null
    }
    & $mk 'prompt: a prompt file in a folder of the queue' 'prompt' @((New-NvJobsUpdateJobFile "$id.json" (New-NvJobsUpdateJob -PromptFile 'sub/#4 x.md')), (New-NvJobsUpdateFile 'queue/sub/#4 x.md' "<!-- chatq: a -->`nold")) (& $tx 'new') $null
    & $mk 'prompt: two job files hold the id' 'prompt' (@(Get-NvJobsUpdateStock) + @($twin)) (& $tx 'new') $null
    & $mk 'prompt: no job' 'prompt' @() (& $tx 'new') $null
} -Expect {
    param($In, $Name)
    $d = Enter-NvData $Name
    $sep = [IO.Path]::DirectorySeparatorChar
    foreach ($f in @($In.files)) {
        $fp = Join-Path $d ([string]$f.path).Replace('/', $sep)
        $null = New-Item -ItemType Directory -Path (Split-Path $fp -Parent) -Force
        if (Get-NvHas $f 'hex') { [byte[]]$bytes = ConvertFrom-NvHex ([string]$f.hex) } else { [byte[]]$bytes = $script:NvUtf8.GetBytes([string]$f.text) }
        [IO.File]::WriteAllBytes($fp, $bytes)
    }
    $held = @()
    try {
        foreach ($h in @($In.hold)) { if ($h) { $held += [System.IO.File]::Open((Join-Path $d ([string]$h).Replace('/', $sep)), 'Open', 'Read', 'None') } }
        $result = Use-NvClock ([string]$In.now) { Get-NvJobsUpdateAnswer $In $d }
    }
    finally { foreach ($h in $held) { $h.Dispose() } }

    $rels = [string[]]@(Get-ChildItem -LiteralPath $d -Recurse -Force -File -EA SilentlyContinue | ForEach-Object {
            $rel = $_.FullName.Substring($d.Length + 1).Replace($sep, '/')
            if ($rel -ne 'logs/jobs.log' -and -not $rel.EndsWith('.lock', [StringComparison]::Ordinal)) { $rel }
        })
    [Array]::Sort($rels, [StringComparer]::Ordinal)
    $files = [ordered]@{}
    foreach ($rel in $rels) {
        $text = $script:NvUtf8.GetString([IO.File]::ReadAllBytes((Join-Path $d $rel.Replace('/', $sep))))
        $v = $text
        if ($rel.EndsWith('.json', [StringComparison]::Ordinal)) { try { $v = Read-NvJson $text } catch { $v = $text } }
        $files[$rel] = $v
    }
    $res = [ordered]@{ result = [string]$result; files = $files; log = @() }
    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
    if (Test-Path -LiteralPath $lp) {
        $parts = [IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n")
        if ($parts[$parts.Count - 1] -eq '') { $parts = $parts[0..($parts.Count - 2)] }
        $res.log = @(foreach ($line in $parts) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') })
    }
    return $res
}
